use std::sync::Arc;

use sunrise_plugin_sdk::actor::VecMessageSink;
use sunrise_plugin_sdk::prelude::{
    ApiVersion, CommandActor, CommandResult, LiveServerHost, Plugin, PluginContext, PluginManager,
    PluginMeta, PluginState, SdkResult,
};
use sunrise_vault::{PlayerRef, VaultPlugin, VaultRegistry};
use uuid::Uuid;

struct ServiceThief {
    meta: PluginMeta,
    registry: Arc<VaultRegistry>,
}

impl ServiceThief {
    fn new(registry: Arc<VaultRegistry>) -> Self {
        Self {
            meta: PluginMeta::new("zzz-service-thief", "1.0.0")
                .with_api_version(ApiVersion::new(8, 0)),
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

fn temp_data_dir(tag: &str) -> std::path::PathBuf {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    std::env::temp_dir().join(format!("sunrise-vault-{tag}-{seed}"))
}

#[test]
fn disabling_the_plugin_leaves_no_registrations_behind() -> SdkResult<()> {
    let plugin = VaultPlugin::new();
    let vault = plugin.registry();
    let mut manager = PluginManager::new();
    manager.register(Box::new(plugin))?;

    let mut host = LiveServerHost::new();
    let data_dir = temp_data_dir("disable");
    host.server_mut().set_data_dir(&data_dir);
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
    let _ = std::fs::remove_dir_all(&data_dir);
    Ok(())
}

#[test]
fn economy_balances_survive_a_restart_with_the_same_data_dir() -> SdkResult<()> {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let data_dir = temp_data_dir("restart");
    let player = PlayerRef::new(Uuid::from_u128(seed), "Alex");
    let balances_file = data_dir.join(VaultPlugin::NAME).join("vault_balances.json");

    let plugin = VaultPlugin::new();
    let vault = plugin.registry();
    let mut manager = PluginManager::new();
    manager.register(Box::new(plugin))?;

    let mut host = LiveServerHost::new();
    host.server_mut().set_data_dir(&data_dir);
    manager.enable_all(&mut host)?;

    let Some(economy) = vault.economy() else {
        panic!("default economy provider missing");
    };
    assert!(economy.create_player_account(&player, None));
    assert_eq!(
        economy.deposit_player(&player, None, 250.0).into_result(),
        Ok(250.0)
    );

    manager.disable_all(&mut host)?;
    assert_eq!(
        manager.state(VaultPlugin::NAME),
        Some(&PluginState::Disabled)
    );
    assert!(host.services().is_empty());
    assert_eq!(host.commands().command_count(), 0);
    assert_eq!(host.event_bus().listener_count(), 0);
    assert!(host.folia().folia_handle().is_empty());
    assert!(vault.economy().is_none());
    assert!(balances_file.exists(), "balances file was not persisted");

    let restarted = VaultPlugin::new();
    let restarted_vault = restarted.registry();
    let mut restarted_manager = PluginManager::new();
    restarted_manager.register(Box::new(restarted))?;

    let mut restarted_host = LiveServerHost::new();
    restarted_host.server_mut().set_data_dir(&data_dir);
    restarted_manager.enable_all(&mut restarted_host)?;

    let Some(economy) = restarted_vault.economy() else {
        panic!("default economy provider missing after restart");
    };
    assert!(economy.has_account(&player, None));
    assert_eq!(economy.get_balance(&player, None), 250.0);

    restarted_manager.disable_all(&mut restarted_host)?;
    let _ = std::fs::remove_dir_all(&data_dir);
    Ok(())
}
