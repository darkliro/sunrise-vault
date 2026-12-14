use std::fs;
use std::path::Path;
use std::sync::Arc;

use sunrise_plugin_sdk::prelude::{
    ApiVersion, CommandResult, CommandSpec, Plugin, PluginContext, PluginMeta, SdkError, SdkResult,
};

use crate::economy::{Economy, EconomySnapshot};
use crate::memory::{MemoryChat, MemoryEconomy, MemoryPermission};
use crate::permission::Permission;
use crate::registry::VaultRegistry;
use crate::types::ServicePriority;

const BALANCES_FILE: &str = "vault_balances.json";

/// `sunrise-plugin-sdk` v5.0.0 host binding for the Vault service registry.
pub struct VaultPlugin {
    meta: PluginMeta,
    registry: Arc<VaultRegistry>,
    economy: Arc<MemoryEconomy>,
    install_defaults: bool,
}

impl VaultPlugin {
    pub const NAME: &'static str = "sunrise-vault";

    /// Vault backed by its own registry and the built-in in-memory providers.
    pub fn new() -> Self {
        Self {
            meta: PluginMeta::new(Self::NAME, env!("CARGO_PKG_VERSION"))
                .with_api_version(ApiVersion::new(5, 0)),
            registry: Arc::new(VaultRegistry::new()),
            economy: Arc::new(MemoryEconomy::new()),
            install_defaults: true,
        }
    }

    /// Vault over a host-owned registry; the host decides which providers exist.
    pub fn with_registry(registry: Arc<VaultRegistry>) -> Self {
        Self {
            meta: PluginMeta::new(Self::NAME, env!("CARGO_PKG_VERSION"))
                .with_api_version(ApiVersion::new(5, 0)),
            registry,
            economy: Arc::new(MemoryEconomy::new()),
            install_defaults: false,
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
        let permission: Arc<dyn Permission> = Arc::new(MemoryPermission::new());
        self.registry.register_permission(
            Self::NAME,
            ServicePriority::Normal,
            Arc::clone(&permission),
        );
        self.registry.register_chat(
            Self::NAME,
            ServicePriority::Normal,
            Arc::new(MemoryChat::with_permission(permission)),
        );
    }

    fn load_balances(&self, data_dir: &Path) -> SdkResult<()> {
        let path = data_dir.join(BALANCES_FILE);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(persistence_error("read", &path, err)),
        };
        let snapshot: EconomySnapshot = serde_json::from_slice(&bytes)
            .map_err(|err| SdkError::ParseError(format!("invalid {}: {err}", path.display())))?;
        self.economy.restore(snapshot);
        Ok(())
    }

    fn save_balances(&self, data_dir: &Path) -> SdkResult<()> {
        fs::create_dir_all(data_dir).map_err(|err| persistence_error("create", data_dir, err))?;
        let path = data_dir.join(BALANCES_FILE);
        let temp_path = data_dir.join(format!("{BALANCES_FILE}.tmp"));
        let bytes = serde_json::to_vec_pretty(&self.economy.snapshot())
            .map_err(|err| persistence_error("serialize", &path, err))?;
        fs::write(&temp_path, bytes).map_err(|err| persistence_error("write", &temp_path, err))?;
        fs::rename(&temp_path, &path).map_err(|err| persistence_error("rename", &path, err))
    }
}

fn persistence_error(action: &str, path: &Path, err: impl std::fmt::Display) -> SdkError {
    SdkError::PluginError(format!(
        "failed to {action} vault balances at {}: {err}",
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
            self.load_balances(&ctx.data_dir())?;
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
        let saved = if self.install_defaults {
            self.save_balances(&ctx.data_dir())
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
