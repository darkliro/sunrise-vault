use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

use serde::de::DeserializeOwned;
use serde::Serialize;
use sunrise_plugin_sdk::folia::{FoliaOwner, FoliaTaskId};
use sunrise_plugin_sdk::prelude::{
    ApiVersion, CommandResult, CommandSpec, EventPriority, PlayerQuitEvent, Plugin, PluginContext,
    PluginMeta, SdkError, SdkResult,
};

use crate::economy::{Economy, EconomySnapshot};
use crate::memory::{
    ChatSnapshot, ChangeHook, MemoryChat, MemoryEconomy, MemoryPermission, PermissionSnapshot,
};
use crate::permission::Permission;
use crate::registry::VaultRegistry;
use crate::types::ServicePriority;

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
            self.install_default_providers();
            let data_dir = ctx.data_dir();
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
                    server.logger().warn(
                        VaultPlugin::NAME,
                        &format!("vault quit save failed: {err}"),
                    );
                }
            });
            self.persistence = Some(persistence);
        }
        ctx.register_service(Arc::clone(&self.registry))?;

        let registry = Arc::clone(&self.registry);
        ctx.register_command(
            CommandSpec::new("vault")
                .alias("vaultapi")
                .description("Show sunrise-vault provider status")
                .usage("/vault"),
            Box::new(move |_command, _server, _sink| {
                CommandResult::Ok(Some(status_line(&registry)))
            }),
        )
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
