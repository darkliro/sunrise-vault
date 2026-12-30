use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

use serde::Serialize;
use serde::de::DeserializeOwned;
use sunrise_plugin_sdk::actor::MessageSink;
use sunrise_plugin_sdk::folia::{FoliaOwner, FoliaTaskId};
use sunrise_plugin_sdk::prelude::{
    ApiVersion, ArgSpec, ArgumentType, CommandActor, CommandResult, CommandSpec, EventPriority,
    PlayerQuitEvent, Plugin, PluginContext, PluginMeta, SdkError, SdkResult, ServerContext,
};

use crate::config;
use crate::economy::{Economy, EconomyResponse, EconomySnapshot};
use crate::memory::{
    ChangeHook, ChatSnapshot, MemoryChat, MemoryEconomy, MemoryPermission, PermissionSnapshot,
};
use crate::permission::Permission;
use crate::registry::VaultRegistry;
use crate::types::{PlayerRef, ServicePriority};

const BALANCES_FILE: &str = "vault_balances.json";
const PERMISSIONS_FILE: &str = "vault_permissions.json";
const CHAT_FILE: &str = "vault_chat.json";
const AUTOSAVE_PERIOD_TICKS: u64 = 1200;

struct PersistenceState {
    generation: u64,
    dirty: bool,
}

struct VaultPersistence {
    data_dir: PathBuf,
    economy: Weak<MemoryEconomy>,
    permission: Weak<MemoryPermission>,
    chat: Weak<MemoryChat>,
    state: Mutex<PersistenceState>,
    save_lock: Mutex<()>,
}

impl VaultPersistence {
    fn new(
        data_dir: PathBuf,
        economy: Weak<MemoryEconomy>,
        permission: Weak<MemoryPermission>,
        chat: Weak<MemoryChat>,
    ) -> Self {
        Self {
            data_dir,
            economy,
            permission,
            chat,
            state: Mutex::new(PersistenceState {
                generation: 0,
                dirty: false,
            }),
            save_lock: Mutex::new(()),
        }
    }

    fn mark_dirty(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.generation = state.generation.wrapping_add(1);
        state.dirty = true;
    }

    fn save_if_dirty(&self) -> SdkResult<()> {
        let (Some(economy), Some(permission), Some(chat)) = (
            self.economy.upgrade(),
            self.permission.upgrade(),
            self.chat.upgrade(),
        ) else {
            return Ok(());
        };
        let _guard = self.save_lock.lock().unwrap_or_else(|e| e.into_inner());
        let generation = {
            let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if !state.dirty {
                return Ok(());
            }
            state.generation
        };
        let balances = economy.snapshot();
        let permissions = permission.snapshot();
        let chat_snapshot = chat.snapshot();
        let result = (|| {
            fs::create_dir_all(&self.data_dir)
                .map_err(|err| persistence_error("create", &self.data_dir, err))?;
            write_json(&self.data_dir.join(BALANCES_FILE), &balances)?;
            write_json(&self.data_dir.join(PERMISSIONS_FILE), &permissions)?;
            write_json(&self.data_dir.join(CHAT_FILE), &chat_snapshot)
        })();
        if result.is_ok() {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.generation == generation {
                state.dirty = false;
            }
        }
        result
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> SdkResult<()> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|err| persistence_error("serialize", path, err))?;
    let mut temp_name = path.as_os_str().to_os_string();
    temp_name.push(".tmp");
    let temp_path = PathBuf::from(temp_name);
    let mut file =
        File::create(&temp_path).map_err(|err| persistence_error("write", &temp_path, err))?;
    file.write_all(&bytes)
        .map_err(|err| persistence_error("write", &temp_path, err))?;
    file.sync_all()
        .map_err(|err| persistence_error("sync", &temp_path, err))?;
    drop(file);
    fs::rename(&temp_path, path).map_err(|err| persistence_error("rename", path, err))?;
    if let Some(parent) = path.parent()
        && let Ok(dir) = File::open(parent)
    {
        let _ = dir.sync_all();
    }
    Ok(())
}

fn read_json<T: DeserializeOwned>(data_dir: &Path, file: &str) -> SdkResult<Option<T>> {
    let path = data_dir.join(file);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(persistence_error("read", &path, err)),
    };
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|err| SdkError::ParseError(format!("invalid {}: {err}", path.display())))
}

/// `sunrise-plugin-sdk` host binding for the Vault service registry.
pub struct VaultPlugin {
    meta: PluginMeta,
    registry: Arc<VaultRegistry>,
    economy: Arc<MemoryEconomy>,
    permission: Arc<MemoryPermission>,
    chat: Arc<MemoryChat>,
    install_defaults: bool,
    persistence: Option<Arc<VaultPersistence>>,
    autosave_owner: Option<FoliaOwner>,
    autosave_task: Option<FoliaTaskId>,
}

impl VaultPlugin {
    pub const NAME: &'static str = "sunrise-vault";

    /// Vault backed by its own registry and the built-in in-memory providers.
    pub fn new() -> Self {
        let permission = Arc::new(MemoryPermission::new());
        let permission_dyn: Arc<dyn Permission> = permission.clone();
        Self {
            meta: PluginMeta::new(Self::NAME, env!("CARGO_PKG_VERSION"))
                .with_api_version(ApiVersion::new(8, 0)),
            registry: Arc::new(VaultRegistry::new()),
            economy: Arc::new(MemoryEconomy::new()),
            permission,
            chat: Arc::new(MemoryChat::with_permission(permission_dyn)),
            install_defaults: true,
            persistence: None,
            autosave_owner: None,
            autosave_task: None,
        }
    }

    /// Vault over a host-owned registry; the host decides which providers exist.
    pub fn with_registry(registry: Arc<VaultRegistry>) -> Self {
        let permission = Arc::new(MemoryPermission::new());
        let permission_dyn: Arc<dyn Permission> = permission.clone();
        Self {
            meta: PluginMeta::new(Self::NAME, env!("CARGO_PKG_VERSION"))
                .with_api_version(ApiVersion::new(8, 0)),
            registry,
            economy: Arc::new(MemoryEconomy::new()),
            permission,
            chat: Arc::new(MemoryChat::with_permission(permission_dyn)),
            install_defaults: false,
            persistence: None,
            autosave_owner: None,
            autosave_task: None,
        }
    }

    pub fn registry(&self) -> Arc<VaultRegistry> {
        Arc::clone(&self.registry)
    }

    fn install_default_providers(&self) {
        // Re-enable after a failed boot must not duplicate providers.
        self.registry.unregister_all_for_plugin(Self::NAME);
        let economy: Arc<dyn Economy> = self.economy.clone();
        self.registry
            .register_economy(Self::NAME, ServicePriority::Normal, economy);
        let permission: Arc<dyn Permission> = self.permission.clone();
        self.registry.register_permission(
            Self::NAME,
            ServicePriority::Normal,
            Arc::clone(&permission),
        );
        self.registry.register_chat(
            Self::NAME,
            ServicePriority::Normal,
            Arc::clone(&self.chat) as Arc<dyn crate::chat::Chat>,
        );
    }

    fn load_state(&self, data_dir: &Path) -> SdkResult<()> {
        if let Some(snapshot) = read_json::<EconomySnapshot>(data_dir, BALANCES_FILE)? {
            self.economy.restore(snapshot);
        }
        if let Some(snapshot) = read_json::<PermissionSnapshot>(data_dir, PERMISSIONS_FILE)? {
            self.permission.restore(snapshot);
        }
        if let Some(snapshot) = read_json::<ChatSnapshot>(data_dir, CHAT_FILE)? {
            self.chat.restore(snapshot);
        }
        Ok(())
    }
}

fn persistence_error(action: &str, path: &Path, err: impl std::fmt::Display) -> SdkError {
    SdkError::PluginError(format!(
        "failed to {action} vault state at {}: {err}",
        path.display()
    ))
}

impl Default for VaultPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for VaultPlugin {
    fn meta(&self) -> &PluginMeta {
        &self.meta
    }

    fn on_enable(&mut self, ctx: &mut PluginContext<'_>) -> SdkResult<()> {
        if self.install_defaults {
            let data_dir = ctx.data_dir();
            let config = config::load_or_create(&data_dir)?;
            let economy = Arc::new(MemoryEconomy::with_options(
                config.currency_singular.clone(),
                config.currency_plural.clone(),
                config.fractional_digits,
            ));
            economy.set_enabled(config.economy_enabled);
            self.economy = economy;
            self.install_default_providers();
            self.load_state(&data_dir)?;
            let persistence = Arc::new(VaultPersistence::new(
                data_dir,
                Arc::downgrade(&self.economy),
                Arc::downgrade(&self.permission),
                Arc::downgrade(&self.chat),
            ));
            let hook: ChangeHook = {
                let persistence = Arc::clone(&persistence);
                Arc::new(move || {
                    persistence.mark_dirty();
                    let _ = persistence.save_if_dirty();
                })
            };
            self.economy.set_on_change(Some(Arc::clone(&hook)));
            self.permission.set_on_change(Some(Arc::clone(&hook)));
            self.chat.set_on_change(Some(hook));

            let owner = ctx.folia_owner();
            let autosave = Arc::clone(&persistence);
            let scheduled = {
                let scheduler = ctx.server().global_scheduler_mut();
                scheduler.run_at_fixed_rate(
                    &owner,
                    AUTOSAVE_PERIOD_TICKS,
                    AUTOSAVE_PERIOD_TICKS,
                    Box::new(move |server, _handle| {
                        if let Err(err) = autosave.save_if_dirty() {
                            server
                                .logger()
                                .warn(VaultPlugin::NAME, &format!("vault autosave failed: {err}"));
                        }
                    }),
                )
            };
            match scheduled {
                Ok(id) => {
                    self.autosave_owner = Some(owner);
                    self.autosave_task = Some(id);
                }
                Err(err) => {
                    ctx.logger().warn(
                        VaultPlugin::NAME,
                        &format!("vault periodic autosave unavailable: {err}"),
                    );
                }
            }

            let quit_persistence = Arc::clone(&persistence);
            ctx.subscribe::<PlayerQuitEvent>(EventPriority::Monitor, move |_event, server| {
                if let Err(err) = quit_persistence.save_if_dirty() {
                    server
                        .logger()
                        .warn(VaultPlugin::NAME, &format!("vault quit save failed: {err}"));
                }
            });
            self.persistence = Some(persistence);
        }
        ctx.register_service(Arc::clone(&self.registry))?;

        let registry = Arc::clone(&self.registry);
        register_vault_commands(ctx, registry)
    }

    fn on_disable(&mut self, ctx: &mut PluginContext<'_>) -> SdkResult<()> {
        if let (Some(owner), Some(task)) = (self.autosave_owner.take(), self.autosave_task.take())
            && let Err(err) = ctx.server().global_scheduler_mut().cancel(&owner, task)
        {
            ctx.logger().warn(
                VaultPlugin::NAME,
                &format!("vault autosave task cancellation failed: {err}"),
            );
        }
        let saved = if self.install_defaults {
            self.economy.set_on_change(None);
            self.permission.set_on_change(None);
            self.chat.set_on_change(None);
            match self.persistence.take() {
                Some(persistence) => persistence.save_if_dirty(),
                None => Ok(()),
            }
        } else {
            Ok(())
        };
        self.registry.unregister_all_for_plugin(Self::NAME);
        saved
    }
}

fn status_line(registry: &VaultRegistry) -> String {
    let economy = registry
        .economy()
        .map_or_else(|| "none".to_owned(), |provider| provider.name().to_owned());
    let permission = registry
        .permission()
        .map_or_else(|| "none".to_owned(), |provider| provider.name().to_owned());
    let chat = registry
        .chat()
        .map_or_else(|| "none".to_owned(), |provider| provider.name().to_owned());
    format!(
        "{} {}: economy={economy} permission={permission} chat={chat}",
        VaultPlugin::NAME,
        env!("CARGO_PKG_VERSION"),
    )
}

fn register_vault_commands(
    ctx: &mut PluginContext<'_>,
    registry: Arc<VaultRegistry>,
) -> SdkResult<()> {
    let status_registry = Arc::clone(&registry);
    ctx.register_command(
        CommandSpec::new("vault")
            .alias("vaultapi")
            .description("Show sunrise-vault provider status and discovery information")
            .usage("/vault [status|providers|economy|permission|chat]")
            .arg(ArgSpec::optional("action").with_suggestions([
                "status",
                "providers",
                "economy",
                "permission",
                "chat",
            ])),
        Box::new(move |command, _server, sink| {
            let action = command
                .args
                .first()
                .map(|arg| arg.to_ascii_lowercase())
                .unwrap_or_else(|| "status".to_owned());
            match action.as_str() {
                "" | "status" => {
                    let line = status_line(&status_registry);
                    sink.send_message(&line);
                    CommandResult::Ok(Some(line))
                }
                "providers" => {
                    let lines = provider_lines(&status_registry);
                    for line in &lines {
                        sink.send_message(line);
                    }
                    CommandResult::Ok(None)
                }
                "economy" => discovery_line(
                    "economy",
                    &status_registry.economy(),
                    |economy| {
                        format!(
                            "{} (currency={}/{}, fractional_digits={})",
                            economy.name(),
                            economy.currency_name_singular(),
                            economy.currency_name_plural(),
                            economy.fractional_digits()
                        )
                    },
                    sink,
                ),
                "permission" => discovery_line(
                    "permission",
                    &status_registry.permission(),
                    |permission| {
                        format!(
                            "{} (super_perms={}, groups={})",
                            permission.name(),
                            permission.has_super_perms_compat(),
                            permission.has_group_support()
                        )
                    },
                    sink,
                ),
                "chat" => discovery_line(
                    "chat",
                    &status_registry.chat(),
                    |chat| chat.name().to_owned(),
                    sink,
                ),
                other => {
                    sink.send_message(&format!("Unknown vault action '{other}'."));
                    CommandResult::Usage(
                        "/vault [status|providers|economy|permission|chat]".to_owned(),
                    )
                }
            }
        }),
    )?;

    let bal_registry = Arc::clone(&registry);
    ctx.register_command(
        CommandSpec::new("bal")
            .alias("balance")
            .description("Show an economy balance")
            .usage("/bal [player]")
            .arg(ArgSpec::optional("player")),
        Box::new(move |command, server, sink| {
            let economy = match bal_registry.economy() {
                Some(economy) => economy,
                None => {
                    sink.send_message("No economy provider is available.");
                    return CommandResult::Error("no economy provider".to_owned());
                }
            };
            let target = if let Some(name) = command.args.first() {
                if server.player_by_name(name).is_none()
                    && !command
                        .actor
                        .has_permission(server.permissions(), "sunrise.vault.bal.other")
                {
                    sink.send_message("Missing permission 'sunrise.vault.bal.other'.");
                    return CommandResult::Denied("sunrise.vault.bal.other".to_owned());
                }
                match resolve_target(server, name) {
                    Some(target) => target,
                    None => {
                        sink.send_message(&format!("Unknown player '{name}'."));
                        return CommandResult::Error("unknown player".to_owned());
                    }
                }
            } else if let Some(actor) = actor_player_ref(command.actor) {
                actor
            } else {
                sink.send_message("Console must provide a player name.");
                return CommandResult::Usage("/bal <player>".to_owned());
            };
            let balance = economy.get_balance(&target, None);
            let name = target.name.as_deref().unwrap_or("player");
            let message = format!("{} has {}", name, format_balance(&economy, balance));
            sink.send_message(&message);
            CommandResult::Ok(Some(message))
        }),
    )?;

    let pay_registry = Arc::clone(&registry);
    ctx.register_command(
        CommandSpec::new("pay")
            .description("Transfer money to another player")
            .usage("/pay <player> <amount>")
            .arg(ArgSpec::required("player"))
            .arg(ArgSpec::required("amount").with_type(ArgumentType::Double {
                min: 0.0,
                max: 1.0e18,
            })),
        Box::new(move |command, server, sink| {
            let Some(sender) = actor_player_ref(command.actor) else {
                sink.send_message("Only players can use /pay.");
                return CommandResult::Error("player required".to_owned());
            };
            if !command
                .actor
                .has_permission(server.permissions(), "sunrise.vault.pay")
            {
                sink.send_message("Missing permission 'sunrise.vault.pay'.");
                return CommandResult::Denied("sunrise.vault.pay".to_owned());
            }
            let Some(economy) = pay_registry.economy() else {
                sink.send_message("No economy provider is available.");
                return CommandResult::Error("no economy provider".to_owned());
            };
            let (Some(target_name), Some(amount_raw)) = (command.args.first(), command.args.get(1))
            else {
                return CommandResult::Usage("/pay <player> <amount>".to_owned());
            };
            let Ok(amount) = amount_raw.parse::<f64>() else {
                sink.send_message("Amount must be a number.");
                return CommandResult::Error("invalid amount".to_owned());
            };
            if !amount.is_finite() || amount <= 0.0 {
                sink.send_message("Amount must be a positive finite number.");
                return CommandResult::Error("invalid amount".to_owned());
            }
            let Some(target) = resolve_target(server, target_name) else {
                sink.send_message(&format!("Unknown player '{target_name}'."));
                return CommandResult::Error("unknown player".to_owned());
            };
            if target.uuid == sender.uuid {
                sink.send_message("You cannot pay yourself.");
                return CommandResult::Error("same player".to_owned());
            }
            if !economy.has_account(&target, None) {
                economy.create_player_account(&target, None);
            }
            let withdrawal = economy.withdraw_player(&sender, None, amount);
            if !withdrawal.transaction_success() {
                sink.send_message(&format!(
                    "Payment failed: {}",
                    withdrawal
                        .error_message
                        .as_deref()
                        .unwrap_or("withdrawal failed")
                ));
                return CommandResult::Error("withdrawal failed".to_owned());
            }
            let deposit = economy.deposit_player(&target, None, amount);
            if !deposit.transaction_success() {
                let _ = economy.deposit_player(&sender, None, amount);
                sink.send_message(&format!(
                    "Payment failed and was rolled back: {}",
                    deposit.error_message.as_deref().unwrap_or("deposit failed")
                ));
                return CommandResult::Error("deposit failed".to_owned());
            }
            let message = format!(
                "Paid {} to {} (balance {})",
                format_balance(&economy, amount),
                target_name,
                format_balance(&economy, deposit.balance)
            );
            sink.send_message(&message);
            CommandResult::Ok(Some(message))
        }),
    )?;

    let eco_registry = Arc::clone(&registry);
    ctx.register_command(
        CommandSpec::new("eco")
            .description("Economy administration")
            .usage("/eco <give|take|set|reset|status> [player] [amount]")
            .arg(
                ArgSpec::optional("action")
                    .with_suggestions(["give", "take", "set", "reset", "status"]),
            )
            .arg(ArgSpec::optional("player"))
            .arg(ArgSpec::optional("amount").with_type(ArgumentType::GreedyString)),
        Box::new(move |command, server, sink| {
            if !command
                .actor
                .has_permission(server.permissions(), "sunrise.vault.eco")
            {
                sink.send_message("Missing permission 'sunrise.vault.eco'.");
                return CommandResult::Denied("sunrise.vault.eco".to_owned());
            }
            let Some(economy) = eco_registry.economy() else {
                sink.send_message("No economy provider is available.");
                return CommandResult::Error("no economy provider".to_owned());
            };
            let action = command
                .args
                .first()
                .map(|arg| arg.to_ascii_lowercase())
                .unwrap_or_else(|| "status".to_owned());
            match action.as_str() {
                "" | "status" => {
                    let message = format!(
                        "Economy provider {} enabled={} currency={}/{} fractional_digits={}",
                        economy.name(),
                        economy.is_enabled(),
                        economy.currency_name_singular(),
                        economy.currency_name_plural(),
                        economy.fractional_digits()
                    );
                    sink.send_message(&message);
                    CommandResult::Ok(Some(message))
                }
                "give" | "take" | "set" | "reset" => {
                    let Some(player_name) = command.args.get(1) else {
                        return CommandResult::Usage(
                            "/eco <give|take|set|reset> <player> [amount]".to_owned(),
                        );
                    };
                    let Some(target) = resolve_target(server, player_name) else {
                        sink.send_message(&format!("Unknown player '{player_name}'."));
                        return CommandResult::Error("unknown player".to_owned());
                    };
                    if !economy.has_account(&target, None) {
                        economy.create_player_account(&target, None);
                    }
                    if action == "reset" {
                        let current = economy.get_balance(&target, None);
                        let response = if current > 0.0 {
                            economy.withdraw_player(&target, None, current)
                        } else {
                            EconomyResponse::success(0.0, current)
                        };
                        if response.transaction_success() {
                            let message = format!(
                                "Reset balance of {player_name} to {}",
                                format_balance(&economy, 0.0)
                            );
                            sink.send_message(&message);
                            return CommandResult::Ok(Some(message));
                        }
                        sink.send_message(&format!(
                            "Reset failed: {}",
                            response.error_message.as_deref().unwrap_or("failed")
                        ));
                        return CommandResult::Error("reset failed".to_owned());
                    }
                    let Some(amount_raw) = command.args.get(2) else {
                        return CommandResult::Usage(
                            "/eco <give|take|set> <player> <amount>".to_owned(),
                        );
                    };
                    let Ok(amount) = amount_raw.parse::<f64>() else {
                        sink.send_message("Amount must be a number.");
                        return CommandResult::Error("invalid amount".to_owned());
                    };
                    if !amount.is_finite() || amount < 0.0 {
                        sink.send_message("Amount must be a non-negative finite number.");
                        return CommandResult::Error("invalid amount".to_owned());
                    }
                    let response = match action.as_str() {
                        "give" => economy.deposit_player(&target, None, amount),
                        "take" => economy.withdraw_player(&target, None, amount),
                        "set" => {
                            let current = economy.get_balance(&target, None);
                            if amount >= current {
                                economy.deposit_player(&target, None, amount - current)
                            } else {
                                economy.withdraw_player(&target, None, current - amount)
                            }
                        }
                        _ => unreachable!(),
                    };
                    if !response.transaction_success() {
                        sink.send_message(&format!(
                            "Economy operation failed: {}",
                            response.error_message.as_deref().unwrap_or("failed")
                        ));
                        return CommandResult::Error("economy operation failed".to_owned());
                    }
                    let message = format!(
                        "{action} {amount} -> {player_name} (balance {})",
                        format_balance(&economy, response.balance)
                    );
                    sink.send_message(&message);
                    CommandResult::Ok(Some(message))
                }
                other => {
                    sink.send_message(&format!("Unknown eco action '{other}'."));
                    CommandResult::Usage(
                        "/eco <give|take|set|reset|status> [player] [amount]".to_owned(),
                    )
                }
            }
        }),
    )
}

fn actor_player_ref(actor: &CommandActor) -> Option<PlayerRef> {
    let reference = actor.player_ref()?;
    Some(PlayerRef::new(
        uuid_from_player_id(reference.id),
        reference.name.as_str(),
    ))
}

fn uuid_from_player_id(id: sunrise_plugin_sdk::identity::PlayerId) -> uuid::Uuid {
    uuid::Uuid::from_u128(id.as_u128())
}

fn resolve_target(server: &mut dyn ServerContext, name: &str) -> Option<PlayerRef> {
    if let Some(id) = server.player_by_name(name) {
        return Some(PlayerRef::new(uuid_from_player_id(id), name));
    }
    if let Some(offline) = server.offline_player_by_name(name) {
        return Some(PlayerRef::new(
            uuid_from_player_id(offline.id()),
            offline.name().unwrap_or(name),
        ));
    }
    let uuid = uuid::Uuid::parse_str(name).ok()?;
    Some(PlayerRef::by_uuid(uuid))
}

fn format_balance(economy: &Arc<dyn Economy>, amount: f64) -> String {
    let formatted = economy.format(amount);
    if formatted.trim().is_empty() {
        format!("{amount:.2}")
    } else {
        formatted
    }
}

fn discovery_line<T: ?Sized>(
    kind: &str,
    provider: &Option<Arc<T>>,
    describe: impl FnOnce(&T) -> String,
    sink: &mut dyn MessageSink,
) -> CommandResult {
    let line = match provider {
        Some(provider) => format!("Active {kind}: {}", describe(provider.as_ref())),
        None => format!("Active {kind}: none"),
    };
    sink.send_message(&line);
    CommandResult::Ok(Some(line))
}

fn provider_lines(registry: &VaultRegistry) -> Vec<String> {
    let mut lines = Vec::new();
    for provider in registry.economy_providers() {
        lines.push(format!(
            "economy plugin={} priority={:?} enabled={} name={}",
            provider.plugin,
            provider.priority,
            provider.provider.is_enabled(),
            provider.provider.name()
        ));
    }
    for provider in registry.permission_providers() {
        lines.push(format!(
            "permission plugin={} priority={:?} enabled={} name={}",
            provider.plugin,
            provider.priority,
            provider.provider.is_enabled(),
            provider.provider.name()
        ));
    }
    for provider in registry.chat_providers() {
        lines.push(format!(
            "chat plugin={} priority={:?} enabled={} name={}",
            provider.plugin,
            provider.priority,
            provider.provider.is_enabled(),
            provider.provider.name()
        ));
    }
    if lines.is_empty() {
        lines.push("No providers registered.".to_owned());
    }
    lines
}
