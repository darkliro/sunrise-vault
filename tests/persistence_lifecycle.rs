use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use sunrise_plugin_sdk::prelude::{LiveServerHost, PluginManager, PluginState, SdkResult};
use sunrise_vault::{PlayerRef, VaultPlugin, VaultRegistry};
use uuid::Uuid;

static NEXT_TAG: AtomicU64 = AtomicU64::new(1);

fn temp_data_dir(tag: &str) -> std::path::PathBuf {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let suffix = NEXT_TAG.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("sunrise-vault-{tag}-{seed}-{suffix}"))
}

fn start(
    data_dir: &std::path::Path,
) -> SdkResult<(PluginManager, LiveServerHost, Arc<VaultRegistry>)> {
    let plugin = VaultPlugin::new();
    let vault = plugin.registry();
    let mut manager = PluginManager::new();
    manager.register(Box::new(plugin))?;
    let mut host = LiveServerHost::new();
    host.server_mut().set_data_dir(data_dir);
    manager.enable_all(&mut host)?;
    assert_eq!(
        manager.state(VaultPlugin::NAME),
        Some(&PluginState::Enabled)
    );
    Ok((manager, host, vault))
}

fn seed_state(vault: &VaultRegistry, player: &PlayerRef) {
    let economy = vault.economy().expect("default economy provider missing");
    assert!(economy.create_player_account(player, None));
    assert_eq!(
        economy.deposit_player(player, None, 125.5).into_result(),
        Ok(125.5)
    );

    let permission = vault
        .permission()
        .expect("default permission provider missing");
    assert!(permission.group_add(None, "vip", "sunrise.fly"));
    assert!(permission.player_add(None, player, "sunrise.admin"));
    assert!(permission.player_add_group(None, player, "vip"));
    assert!(permission.player_add_group(Some("world"), player, "builder"));

    let chat = vault.chat().expect("default chat provider missing");
    chat.set_group_prefix(None, "vip", "[VIP] ");
    chat.set_group_suffix(None, "vip", "!");
    chat.set_player_prefix(None, player, "* ");
    chat.set_player_suffix(Some("world"), player, " ~");
    chat.set_player_info_string(None, player, "title", "Legend");
    chat.set_group_info_integer(None, "vip", "weight", 99);
}

fn assert_state(vault: &VaultRegistry, player: &PlayerRef) {
    let economy = vault.economy().expect("default economy provider missing");
    assert!(economy.has_account(player, None));
    assert_eq!(economy.get_balance(player, None), 125.5);

    let permission = vault
        .permission()
        .expect("default permission provider missing");
    assert!(permission.player_has(None, player, "sunrise.admin"));
    assert!(permission.player_has(None, player, "sunrise.fly"));
    assert!(permission.group_has(None, "vip", "sunrise.fly"));
    assert!(permission.player_in_group(None, player, "vip"));
    assert!(permission.player_in_group(Some("world"), player, "builder"));
    assert_eq!(
        permission.get_player_groups(None, player),
        vec!["vip".to_owned()]
    );
    assert_eq!(
        permission.get_groups(),
        vec!["builder".to_owned(), "vip".to_owned()]
    );

    let chat = vault.chat().expect("default chat provider missing");
    assert_eq!(
        chat.get_group_prefix(None, "vip").as_deref(),
        Some("[VIP] ")
    );
    assert_eq!(chat.get_group_suffix(None, "vip").as_deref(), Some("!"));
    assert_eq!(chat.get_player_prefix(None, player).as_deref(), Some("* "));
    assert_eq!(
        chat.get_player_suffix(Some("world"), player).as_deref(),
        Some(" ~")
    );
    assert_eq!(
        chat.get_player_info_string(None, player, "title", "none"),
        "Legend"
    );
    assert_eq!(chat.get_group_info_integer(None, "vip", "weight", 1), 99);
}

#[test]
fn balances_permissions_and_chat_survive_disable_restart_and_reload() -> SdkResult<()> {
    let data_dir = temp_data_dir("disable-restart");
    let player = PlayerRef::new(Uuid::from_u128(42), "Alex");
    let (mut manager, mut host, vault) = start(&data_dir)?;
    seed_state(&vault, &player);

    manager.disable_all(&mut host)?;
    assert!(
        data_dir
            .join(VaultPlugin::NAME)
            .join("vault_balances.json")
            .exists()
    );
    assert!(
        data_dir
            .join(VaultPlugin::NAME)
            .join("vault_permissions.json")
            .exists()
    );
    assert!(
        data_dir
            .join(VaultPlugin::NAME)
            .join("vault_chat.json")
            .exists()
    );
    let _ = (&manager, &host);

    let (mut restarted_manager, mut restarted_host, restarted_vault) = start(&data_dir)?;
    assert_state(&restarted_vault, &player);

    restarted_manager.reload_plugin(VaultPlugin::NAME, &mut restarted_host)?;
    assert_state(&restarted_vault, &player);

    restarted_manager.disable_all(&mut restarted_host)?;
    let _ = std::fs::remove_dir_all(&data_dir);
    Ok(())
}

#[test]
fn crash_simulated_reload_without_on_disable_preserves_state() -> SdkResult<()> {
    let data_dir = temp_data_dir("crash");
    let player = PlayerRef::new(Uuid::from_u128(77), "Crash");
    {
        let (_manager, _host, vault) = start(&data_dir)?;
        seed_state(&vault, &player);
        // Dropping the manager and host simulates a crash: no on_disable/save hook runs.
        let _ = (&_manager, &_host);
    }

    let (mut manager, mut host, vault) = start(&data_dir)?;
    assert_state(&vault, &player);
    manager.disable_all(&mut host)?;
    let _ = std::fs::remove_dir_all(&data_dir);
    Ok(())
}
