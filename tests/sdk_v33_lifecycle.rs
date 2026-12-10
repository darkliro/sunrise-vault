use std::sync::Arc;

use sunrise_plugin_sdk::actor::VecMessageSink;
use sunrise_plugin_sdk::prelude::{
    CommandActor, CommandResult, LiveServerHost, Plugin, PluginContext, PluginManager, PluginMeta,
    PluginState, SdkResult,
};
use sunrise_vault::{VaultPlugin, VaultRegistry};

struct ServiceThief {
    meta: PluginMeta,
    registry: Arc<VaultRegistry>,
}

impl ServiceThief {
    fn new(registry: Arc<VaultRegistry>) -> Self {
        Self {
            meta: PluginMeta::new("zzz-service-thief", "1.0.0"),
            registry,
        }
    }
}

impl Plugin for ServiceThief {
    fn meta(&self) -> &PluginMeta {
        &self.meta
    }

    fn on_enable(&mut self, ctx: &mut PluginContext<'_>) -> SdkResult<()> {
        ctx.register_service(Arc::clone(&self.registry))
    }
}

#[test]
fn vault_plugin_registers_service_and_command_in_live_host() -> SdkResult<()> {
    let plugin = VaultPlugin::new();
    let vault = plugin.registry();
    let mut manager = PluginManager::new();
    manager.register(Box::new(plugin))?;

    let mut host = LiveServerHost::new();
    assert_eq!(manager.enable_all(&mut host)?, vec![VaultPlugin::NAME]);
    assert_eq!(
        manager.state(VaultPlugin::NAME),
        Some(&PluginState::Enabled)
    );

    let registered = host.services().require::<VaultRegistry>()?;
    assert!(Arc::ptr_eq(&registered, &vault));
    assert!(registered.economy().is_some());
    assert!(registered.permission().is_some());
    assert!(registered.chat().is_some());

    let actor = CommandActor::console();
    let mut sink = VecMessageSink::new();
    let mut target = LiveServerHost::new();
    let outcome = host
        .commands()
        .dispatch(&actor, &mut target, "/vault", &mut sink)?;
    let Some(message) = (match outcome {
        CommandResult::Ok(message) => message,
        other => panic!("unexpected command result: {other:?}"),
    }) else {
        panic!("vault command returned no status line");
    };
    assert!(message.contains("sunrise-vault"));
    assert!(message.contains("economy=MemoryEconomy"));
    assert!(message.contains("permission=MemoryPermission"));
    assert!(message.contains("chat=MemoryChat"));

    let mut alias_sink = VecMessageSink::new();
    assert!(matches!(
        host.commands()
            .dispatch(&actor, &mut target, "/vaultapi", &mut alias_sink)?,
        CommandResult::Ok(Some(_))
    ));
    Ok(())
}

#[test]
fn another_plugin_cannot_overwrite_the_vault_service() -> SdkResult<()> {
    let plugin = VaultPlugin::new();
    let vault = plugin.registry();
    let mut manager = PluginManager::new();
    manager.register(Box::new(plugin))?;
    manager.register(Box::new(ServiceThief::new(Arc::new(VaultRegistry::new()))))?;

    let mut host = LiveServerHost::new();
    assert_eq!(manager.enable_all(&mut host)?, vec![VaultPlugin::NAME]);

    let Some(PluginState::Failed(reason)) = manager.state("zzz-service-thief") else {
        panic!("service thief should have failed to enable");
    };
    assert!(reason.contains("already owned by plugin"), "{reason}");
    assert!(Arc::ptr_eq(
        &host.services().require::<VaultRegistry>()?,
        &vault
    ));
    assert_eq!(host.services().len(), 1);
    Ok(())
}

#[test]
fn disabling_the_plugin_leaves_no_registrations_behind() -> SdkResult<()> {
    let plugin = VaultPlugin::new();
    let vault = plugin.registry();
    let mut manager = PluginManager::new();
    manager.register(Box::new(plugin))?;

    let mut host = LiveServerHost::new();
    manager.enable_all(&mut host)?;
    assert_eq!(host.commands().command_count(), 1);

    manager.disable_all(&mut host)?;
    assert_eq!(
        manager.state(VaultPlugin::NAME),
        Some(&PluginState::Disabled)
    );
    assert!(host.services().is_empty());
    assert!(host.services().get::<VaultRegistry>().is_none());
    assert_eq!(host.commands().command_count(), 0);
    assert_eq!(host.event_bus().listener_count(), 0);
    assert!(host.folia().folia_handle().is_empty());

    assert!(vault.economy().is_none());
    assert!(vault.permission().is_none());
    assert!(vault.chat().is_none());
    Ok(())
}
