use std::sync::Arc;

use sunrise_plugin_sdk::prelude::{
    CommandResult, CommandSpec, Plugin, PluginContext, PluginMeta, SdkResult,
};

use crate::memory::{MemoryChat, MemoryEconomy, MemoryPermission};
use crate::permission::Permission;
use crate::registry::VaultRegistry;
use crate::types::ServicePriority;

/// `sunrise-plugin-sdk` v3.3.0 host binding for the Vault service registry.
pub struct VaultPlugin {
    meta: PluginMeta,
    registry: Arc<VaultRegistry>,
    install_defaults: bool,
}

impl VaultPlugin {
    pub const NAME: &'static str = "sunrise-vault";

    /// Vault backed by its own registry and the built-in in-memory providers.
    pub fn new() -> Self {
        Self {
            meta: PluginMeta::new(Self::NAME, env!("CARGO_PKG_VERSION")),
            registry: Arc::new(VaultRegistry::new()),
            install_defaults: true,
        }
    }

    /// Vault over a host-owned registry; the host decides which providers exist.
    pub fn with_registry(registry: Arc<VaultRegistry>) -> Self {
        Self {
            meta: PluginMeta::new(Self::NAME, env!("CARGO_PKG_VERSION")),
            registry,
            install_defaults: false,
        }
    }

    pub fn registry(&self) -> Arc<VaultRegistry> {
        Arc::clone(&self.registry)
    }

    fn install_default_providers(&self) {
        // Re-enable after a failed boot must not duplicate providers.
        self.registry.unregister_all_for_plugin(Self::NAME);
        self.registry.register_economy(
            Self::NAME,
            ServicePriority::Normal,
            Arc::new(MemoryEconomy::new()),
        );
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

    fn on_disable(&mut self, _ctx: &mut PluginContext<'_>) -> SdkResult<()> {
        self.registry.unregister_all_for_plugin(Self::NAME);
        Ok(())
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
