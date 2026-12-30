use std::sync::Arc;

use sunrise_plugin_sdk::actor::VecMessageSink;
use sunrise_plugin_sdk::identity::{PlayerId, PlayerRef as SdkPlayerRef};
use sunrise_plugin_sdk::live_host::LiveServerHost;
use sunrise_plugin_sdk::manager::{PluginManager, PluginState};
use sunrise_plugin_sdk::permission::AllowAll;
use sunrise_plugin_sdk::player::{MockOfflinePlayer, MockPlayer};
use sunrise_plugin_sdk::prelude::{CommandActor, CommandResult, SdkResult};
use sunrise_vault::{CONFIG_FILE, MemoryEconomy, PlayerRef, VaultPlugin, VaultRegistry};
use uuid::Uuid;

fn temp_dir(label: &str) -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    std::env::temp_dir().join(format!(
        "sunrise-vault-p4-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn dispatch(
    host: &mut LiveServerHost,
    actor: &CommandActor,
    line: &str,
) -> SdkResult<(CommandResult, Vec<String>)> {
    let dispatcher = std::mem::take(host.commands_mut());
    let mut sink = VecMessageSink::new();
    let result = dispatcher.dispatch(actor, host, line, &mut sink)?;
    *host.commands_mut() = dispatcher;
    Ok((result, sink.messages().to_vec()))
}

fn setup(dir: &std::path::Path) -> SdkResult<(PluginManager, LiveServerHost, Arc<VaultRegistry>)> {
    let plugin = VaultPlugin::new();
    let registry = plugin.registry();
    let mut manager = PluginManager::new();
    manager.register(Box::new(plugin))?;
    let mut host = LiveServerHost::new();
    host.server_mut().set_data_dir(dir);
    host.server_mut()
        .set_permission_provider(Box::new(AllowAll));
    manager.enable_all(&mut host)?;
    Ok((manager, host, registry))
}

#[test]
fn config_currency_loads_and_applies_to_default_economy() -> SdkResult<()> {
    let dir = temp_dir("config");
    let plugin_dir = dir.join(VaultPlugin::NAME);
    std::fs::create_dir_all(&plugin_dir).map_err(|err| {
        sunrise_plugin_sdk::error::SdkError::PluginError(format!("create dir: {err}"))
    })?;
    let config = r#"{
        "currency_singular": "Gem",
        "currency_plural": "Gems",
        "fractional_digits": 0,
        "economy_enabled": true,
        "permission_enabled": true,
        "chat_enabled": true
    }"#;
    std::fs::write(plugin_dir.join(CONFIG_FILE), config).map_err(|err| {
        sunrise_plugin_sdk::error::SdkError::PluginError(format!("write config: {err}"))
    })?;
    let (mut manager, mut host, registry) = setup(&dir)?;
    let economy = registry.economy().expect("economy registered");
    assert_eq!(economy.currency_name_singular(), "Gem");
    assert_eq!(economy.currency_name_plural(), "Gems");
    assert_eq!(economy.fractional_digits(), 0);
    assert_eq!(economy.format(5.0), "5 Gems");

    let console = CommandActor::console();
    let (result, messages) = dispatch(&mut host, &console, "/vault economy")?;
    assert!(matches!(result, CommandResult::Ok(Some(_))), "{result:?}");
    assert!(messages[0].contains("currency=Gem/Gems"), "{messages:?}");

    manager.disable_all(&mut host)?;
    assert_eq!(
        manager.state(VaultPlugin::NAME),
        Some(&PluginState::Disabled)
    );
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn bal_pay_and_eco_commands_operate_on_the_active_provider() -> SdkResult<()> {
    let dir = temp_dir("commands");
    let (mut manager, mut host, registry) = setup(&dir)?;
    let alex_id = PlayerId::new(0x1111);
    let bob_id = PlayerId::new(0x2222);
    host.server_mut().add_player(MockPlayer::new(
        alex_id,
        "Alex",
        sunrise_plugin_sdk::spatial::Location::at(
            sunrise_plugin_sdk::identity::WorldId::new("world")?,
            0.0,
            64.0,
            0.0,
        ),
    ));
    host.server_mut()
        .add_offline_player(MockOfflinePlayer::new(bob_id, Some("Bob".to_owned())));

    let console = CommandActor::console();
    let (result, messages) = dispatch(&mut host, &console, "/eco give Alex 100")?;
    assert!(matches!(result, CommandResult::Ok(Some(_))), "{result:?}");
    assert!(messages[0].contains("100"), "{messages:?}");

    let alex_actor = CommandActor::player(SdkPlayerRef::new(alex_id, "Alex"), None);
    let (result, messages) = dispatch(&mut host, &alex_actor, "/bal")?;
    assert!(matches!(result, CommandResult::Ok(Some(_))), "{result:?}");
    assert!(messages[0].contains("100"), "{messages:?}");

    let (result, messages) = dispatch(&mut host, &alex_actor, "/pay Bob 25")?;
    assert!(matches!(result, CommandResult::Ok(Some(_))), "{result:?}");
    assert!(messages[0].contains("Paid"), "{messages:?}");
    let economy = registry.economy().expect("economy");
    assert_eq!(
        economy.get_balance(&PlayerRef::by_uuid(Uuid::from_u128(0x1111)), None),
        75.0
    );
    assert_eq!(
        economy.get_balance(&PlayerRef::by_uuid(Uuid::from_u128(0x2222)), None),
        25.0
    );

    let (result, messages) = dispatch(&mut host, &console, "/bal Bob")?;
    assert!(matches!(result, CommandResult::Ok(Some(_))));
    assert!(messages[0].contains("25"), "{messages:?}");

    let (result, _) = dispatch(&mut host, &console, "/eco take Alex 200")?;
    assert!(matches!(result, CommandResult::Error(_)));
    let (result, _) = dispatch(&mut host, &console, "/eco reset Bob")?;
    assert!(matches!(result, CommandResult::Ok(Some(_))));
    assert_eq!(
        economy.get_balance(&PlayerRef::by_uuid(Uuid::from_u128(0x2222)), None),
        0.0
    );

    let (result, messages) = dispatch(&mut host, &console, "/vault providers")?;
    assert!(matches!(result, CommandResult::Ok(None)), "{result:?}");
    assert!(
        messages
            .iter()
            .any(|line| line.contains("economy plugin=sunrise-vault")),
        "{messages:?}"
    );

    manager.disable_all(&mut host)?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn currency_config_survives_restart_with_balances() -> SdkResult<()> {
    let dir = temp_dir("restart");
    {
        let (mut manager, mut host, registry) = setup(&dir)?;
        let console = CommandActor::console();
        let _ = dispatch(&mut host, &console, "/eco give Steve 42")?;
        assert_eq!(
            registry
                .economy()
                .expect("economy")
                .get_balance(&PlayerRef::new(Uuid::from_u128(0x3333), "Steve"), None),
            0.0
        );
        manager.disable_all(&mut host)?;
    }
    let (mut manager, mut host, registry) = setup(&dir)?;
    let economy: Arc<dyn sunrise_vault::Economy> = registry.economy().expect("economy");
    // The console command only resolved a player when one existed; seed directly then restart again.
    let steve = PlayerRef::new(Uuid::from_u128(0x3333), "Steve");
    assert!(economy.create_player_account(&steve, None));
    assert_eq!(
        economy.deposit_player(&steve, None, 42.0).into_result(),
        Ok(42.0)
    );
    manager.disable_all(&mut host)?;
    let (mut manager, mut host, registry) = setup(&dir)?;
    let economy = registry.economy().expect("economy");
    assert_eq!(economy.get_balance(&steve, None), 42.0);
    assert!(dir.join(VaultPlugin::NAME).join(CONFIG_FILE).exists());
    manager.disable_all(&mut host)?;
    let _ = std::fs::remove_dir_all(&dir);
    let _ = MemoryEconomy::new();
    Ok(())
}
