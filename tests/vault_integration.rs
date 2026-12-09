use std::sync::Arc;

use sunrise_vault::prelude::*;
use uuid::Uuid;

fn test_player(id: u128, name: &str) -> PlayerRef {
    PlayerRef::new(Uuid::from_u128(id), name)
}

#[test]
fn end_to_end_bridge_economy_permissions_and_chat() {
    let registry = VaultRegistry::new();
    let bridge = VaultBridge::new(&registry);

    let economy = Arc::new(MemoryEconomy::with_currency("Coin", "Coins"));
    let permission = Arc::new(MemoryPermission::new());
    let chat = Arc::new(MemoryChat::with_permission(
        Arc::clone(&permission) as Arc<dyn Permission>
    ));

    bridge.register_essentials_economy(ServicePriority::Normal, economy);
    bridge.register_permissions_split(ServicePriority::Normal, permission, chat);

    let player = test_player(1, "Alice");

    let econ = registry.economy().expect("economy provider should resolve");
    assert!(econ.create_player_account(&player, None));
    assert!(econ.has_account(&player, None));
    let deposit = econ.deposit_player(&player, None, 250.0);
    assert!(deposit.transaction_success());
    assert_eq!(econ.get_balance(&player, None), 250.0);

    let withdraw = econ.withdraw_player(&player, None, 75.0);
    assert!(withdraw.transaction_success());
    assert_eq!(econ.get_balance(&player, None), 175.0);

    let invalid = econ.deposit_player(&player, None, -10.0);
    assert!(!invalid.transaction_success());

    let perms = registry
        .permission()
        .expect("permission provider should resolve");
    assert!(perms.group_add(None, "vip", "sunrise.fly"));
    assert!(perms.player_add_group(None, &player, "vip"));
    assert!(perms.player_in_group(None, &player, "vip"));
    assert!(perms.player_has(None, &player, "sunrise.fly"));

    let chat_svc = registry.chat().expect("chat provider should resolve");
    chat_svc.set_group_prefix(None, "vip", "[VIP] ");
    chat_svc.set_player_suffix(None, &player, " ★");
    assert_eq!(
        chat_svc.get_group_prefix(None, "vip").as_deref(),
        Some("[VIP] ")
    );
    assert_eq!(
        chat_svc.get_player_suffix(None, &player).as_deref(),
        Some(" ★")
    );
    assert_eq!(
        chat_svc.get_primary_group(None, &player).as_deref(),
        Some("vip")
    );
    assert!(chat_svc.player_in_group(None, &player, "vip"));
}

#[test]
fn bridge_priority_and_dynamic_fallback() {
    let registry = VaultRegistry::new();
    let bridge = VaultBridge::new(&registry);

    let essentials_econ = Arc::new(MemoryEconomy::with_currency("Dollar", "Dollars"));
    let override_econ = Arc::new(MemoryEconomy::with_currency("Gem", "Gems"));

    bridge.register_essentials_economy(
        ServicePriority::Normal,
        Arc::clone(&essentials_econ) as Arc<dyn Economy>,
    );
    registry.register_economy(
        "custom-econ",
        ServicePriority::High,
        Arc::clone(&override_econ) as Arc<dyn Economy>,
    );

    let active = registry.economy().unwrap();
    assert_eq!(active.currency_name_plural(), "Gems");

    override_econ.set_enabled(false);
    let fallback = registry.economy().unwrap();
    assert_eq!(fallback.currency_name_plural(), "Dollars");

    override_econ.set_enabled(true);
    assert_eq!(registry.economy().unwrap().currency_name_plural(), "Gems");

    assert_eq!(registry.unregister_all_for_plugin("custom-econ"), 1);
    assert_eq!(
        registry.economy().unwrap().currency_name_plural(),
        "Dollars"
    );

    assert_eq!(bridge.unregister_essentials(), 1);
    assert!(registry.economy().is_none());
}

#[test]
fn bridge_unregister_permissions_leaves_economy_intact() {
    let registry = VaultRegistry::new();

    let economy = Arc::new(MemoryEconomy::new());
    let permission = Arc::new(MemoryPermission::new());
    let chat = Arc::new(MemoryChat::new());

    register_sunrise_essentials_economy(&registry, ServicePriority::Normal, economy);
    register_sunrise_permissions_split(&registry, ServicePriority::Normal, permission, chat);

    assert_eq!(registry.economy_providers().len(), 1);
    assert_eq!(registry.permission_providers().len(), 1);
    assert_eq!(registry.chat_providers().len(), 1);
    assert_eq!(
        registry.permission_providers()[0].plugin,
        SUNRISE_PERMISSIONS_PLUGIN
    );
    assert_eq!(
        registry.economy_providers()[0].plugin,
        SUNRISE_ESSENTIALS_PLUGIN
    );

    assert_eq!(unregister_sunrise_permissions(&registry), 2);
    assert!(registry.permission().is_none());
    assert!(registry.chat().is_none());
    assert!(registry.economy().is_some());

    assert_eq!(unregister_sunrise_essentials(&registry), 1);
    assert!(registry.economy().is_none());
}
