use std::sync::Arc;

use crate::chat::Chat;
use crate::economy::Economy;
use crate::permission::Permission;
use crate::registry::VaultRegistry;
use crate::types::ServicePriority;

pub const SUNRISE_PERMISSIONS_PLUGIN: &str = "sunrise-permissions";
pub const SUNRISE_ESSENTIALS_PLUGIN: &str = "sunrise-essentials";

#[derive(Debug, Clone, Copy)]
pub struct VaultBridge<'a> {
    registry: &'a VaultRegistry,
}

impl<'a> VaultBridge<'a> {
    pub fn new(registry: &'a VaultRegistry) -> Self {
        Self { registry }
    }

    pub fn registry(&self) -> &'a VaultRegistry {
        self.registry
    }

    pub fn register_permissions<P>(&self, priority: ServicePriority, provider: Arc<P>)
    where
        P: Permission + Chat + 'static,
    {
        register_sunrise_permissions(self.registry, priority, provider);
    }

    pub fn register_permissions_split(
        &self,
        priority: ServicePriority,
        permission: Arc<dyn Permission>,
        chat: Arc<dyn Chat>,
    ) {
        register_sunrise_permissions_split(self.registry, priority, permission, chat);
    }

    pub fn register_essentials_economy(
        &self,
        priority: ServicePriority,
        economy: Arc<dyn Economy>,
    ) {
        register_sunrise_essentials_economy(self.registry, priority, economy);
    }

    pub fn unregister_permissions(&self) -> usize {
        unregister_sunrise_permissions(self.registry)
    }

    pub fn unregister_essentials(&self) -> usize {
        unregister_sunrise_essentials(self.registry)
    }
}

pub fn register_sunrise_permissions<P>(
    registry: &VaultRegistry,
    priority: ServicePriority,
    provider: Arc<P>,
) where
    P: Permission + Chat + 'static,
{
    let permission: Arc<dyn Permission> = Arc::clone(&provider) as Arc<dyn Permission>;
    let chat: Arc<dyn Chat> = provider as Arc<dyn Chat>;
    register_sunrise_permissions_split(registry, priority, permission, chat);
}

pub fn register_sunrise_permissions_split(
    registry: &VaultRegistry,
    priority: ServicePriority,
    permission: Arc<dyn Permission>,
    chat: Arc<dyn Chat>,
) {
    registry.register_permission(SUNRISE_PERMISSIONS_PLUGIN, priority, permission);
    registry.register_chat(SUNRISE_PERMISSIONS_PLUGIN, priority, chat);
}

pub fn register_sunrise_essentials_economy(
    registry: &VaultRegistry,
    priority: ServicePriority,
    economy: Arc<dyn Economy>,
) {
    registry.register_economy(SUNRISE_ESSENTIALS_PLUGIN, priority, economy);
}

pub fn unregister_sunrise_permissions(registry: &VaultRegistry) -> usize {
    registry.unregister_all_for_plugin(SUNRISE_PERMISSIONS_PLUGIN)
}

pub fn unregister_sunrise_essentials(registry: &VaultRegistry) -> usize {
    registry.unregister_all_for_plugin(SUNRISE_ESSENTIALS_PLUGIN)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::chat::Chat;
    use crate::memory::{MemoryChat, MemoryEconomy, MemoryPermission};
    use crate::permission::Permission;
    use crate::registry::VaultRegistry;
    use crate::types::{PlayerRef, ServicePriority};

    use super::{SUNRISE_ESSENTIALS_PLUGIN, SUNRISE_PERMISSIONS_PLUGIN, VaultBridge};

    struct CombinedPermissionsProvider {
        permission: MemoryPermission,
        chat: MemoryChat,
    }

    impl CombinedPermissionsProvider {
        fn new() -> Self {
            Self {
                permission: MemoryPermission::new(),
                chat: MemoryChat::new(),
            }
        }
    }

    impl Permission for CombinedPermissionsProvider {
        fn name(&self) -> &str {
            self.permission.name()
        }

        fn is_enabled(&self) -> bool {
            self.permission.is_enabled()
        }

        fn has_super_perms_compat(&self) -> bool {
            self.permission.has_super_perms_compat()
        }

        fn has_group_support(&self) -> bool {
            self.permission.has_group_support()
        }

        fn player_has(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool {
            self.permission.player_has(world, player, permission)
        }

        fn player_add(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool {
            self.permission.player_add(world, player, permission)
        }

        fn player_remove(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool {
            self.permission.player_remove(world, player, permission)
        }

        fn group_has(&self, world: Option<&str>, group: &str, permission: &str) -> bool {
            self.permission.group_has(world, group, permission)
        }

        fn group_add(&self, world: Option<&str>, group: &str, permission: &str) -> bool {
            self.permission.group_add(world, group, permission)
        }

        fn group_remove(&self, world: Option<&str>, group: &str, permission: &str) -> bool {
            self.permission.group_remove(world, group, permission)
        }

        fn player_in_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool {
            self.permission.player_in_group(world, player, group)
        }

        fn player_add_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool {
            self.permission.player_add_group(world, player, group)
        }

        fn player_remove_group(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            group: &str,
        ) -> bool {
            self.permission.player_remove_group(world, player, group)
        }

        fn get_player_groups(&self, world: Option<&str>, player: &PlayerRef) -> Vec<String> {
            self.permission.get_player_groups(world, player)
        }

        fn get_primary_group(&self, world: Option<&str>, player: &PlayerRef) -> Option<String> {
            self.permission.get_primary_group(world, player)
        }

        fn get_groups(&self) -> Vec<String> {
            self.permission.get_groups()
        }
    }

    impl Chat for CombinedPermissionsProvider {
        fn name(&self) -> &str {
            self.chat.name()
        }

        fn is_enabled(&self) -> bool {
            self.chat.is_enabled()
        }

        fn get_player_prefix(&self, world: Option<&str>, player: &PlayerRef) -> Option<String> {
            self.chat.get_player_prefix(world, player)
        }

        fn set_player_prefix(&self, world: Option<&str>, player: &PlayerRef, prefix: &str) {
            self.chat.set_player_prefix(world, player, prefix);
        }

        fn get_player_suffix(&self, world: Option<&str>, player: &PlayerRef) -> Option<String> {
            self.chat.get_player_suffix(world, player)
        }

        fn set_player_suffix(&self, world: Option<&str>, player: &PlayerRef, suffix: &str) {
            self.chat.set_player_suffix(world, player, suffix);
        }

        fn get_group_prefix(&self, world: Option<&str>, group: &str) -> Option<String> {
            self.chat.get_group_prefix(world, group)
        }

        fn set_group_prefix(&self, world: Option<&str>, group: &str, prefix: &str) {
            self.chat.set_group_prefix(world, group, prefix);
        }

        fn get_group_suffix(&self, world: Option<&str>, group: &str) -> Option<String> {
            self.chat.get_group_suffix(world, group)
        }

        fn set_group_suffix(&self, world: Option<&str>, group: &str, suffix: &str) {
            self.chat.set_group_suffix(world, group, suffix);
        }

        fn get_player_info_integer(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            default_value: i32,
        ) -> i32 {
            self.chat
                .get_player_info_integer(world, player, node, default_value)
        }

        fn set_player_info_integer(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            value: i32,
        ) {
            self.chat
                .set_player_info_integer(world, player, node, value);
        }

        fn get_group_info_integer(
            &self,
            world: Option<&str>,
            group: &str,
            node: &str,
            default_value: i32,
        ) -> i32 {
            self.chat
                .get_group_info_integer(world, group, node, default_value)
        }

        fn set_group_info_integer(&self, world: Option<&str>, group: &str, node: &str, value: i32) {
            self.chat.set_group_info_integer(world, group, node, value);
        }

        fn get_player_info_double(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            default_value: f64,
        ) -> f64 {
            self.chat
                .get_player_info_double(world, player, node, default_value)
        }

        fn set_player_info_double(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            value: f64,
        ) {
            self.chat.set_player_info_double(world, player, node, value);
        }

        fn get_group_info_double(
            &self,
            world: Option<&str>,
            group: &str,
            node: &str,
            default_value: f64,
        ) -> f64 {
            self.chat
                .get_group_info_double(world, group, node, default_value)
        }

        fn set_group_info_double(&self, world: Option<&str>, group: &str, node: &str, value: f64) {
            self.chat.set_group_info_double(world, group, node, value);
        }

        fn get_player_info_boolean(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            default_value: bool,
        ) -> bool {
            self.chat
                .get_player_info_boolean(world, player, node, default_value)
        }

        fn set_player_info_boolean(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            value: bool,
        ) {
            self.chat
                .set_player_info_boolean(world, player, node, value);
        }

        fn get_group_info_boolean(
            &self,
            world: Option<&str>,
            group: &str,
            node: &str,
            default_value: bool,
        ) -> bool {
            self.chat
                .get_group_info_boolean(world, group, node, default_value)
        }

        fn set_group_info_boolean(
            &self,
            world: Option<&str>,
            group: &str,
            node: &str,
            value: bool,
        ) {
            self.chat.set_group_info_boolean(world, group, node, value);
        }

        fn get_player_info_string(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            default_value: &str,
        ) -> String {
            self.chat
                .get_player_info_string(world, player, node, default_value)
        }

        fn set_player_info_string(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            value: &str,
        ) {
            self.chat.set_player_info_string(world, player, node, value);
        }

        fn get_group_info_string(
            &self,
            world: Option<&str>,
            group: &str,
            node: &str,
            default_value: &str,
        ) -> String {
            self.chat
                .get_group_info_string(world, group, node, default_value)
        }

        fn set_group_info_string(&self, world: Option<&str>, group: &str, node: &str, value: &str) {
            self.chat.set_group_info_string(world, group, node, value);
        }
    }

    #[test]
    fn bridge_registers_and_unregisters_combined_permissions_and_essentials() {
        let registry = VaultRegistry::new();
        let bridge = VaultBridge::new(&registry);

        let perms = Arc::new(CombinedPermissionsProvider::new());
        let econ = Arc::new(MemoryEconomy::new());

        bridge.register_permissions(ServicePriority::Normal, perms);
        bridge.register_essentials_economy(ServicePriority::Normal, econ);

        assert_eq!(
            registry.permission_providers()[0].plugin,
            SUNRISE_PERMISSIONS_PLUGIN
        );
        assert_eq!(
            registry.chat_providers()[0].plugin,
            SUNRISE_PERMISSIONS_PLUGIN
        );
        assert_eq!(
            registry.economy_providers()[0].plugin,
            SUNRISE_ESSENTIALS_PLUGIN
        );
        assert_eq!(registry.permission().unwrap().name(), "MemoryPermission");
        assert_eq!(registry.chat().unwrap().name(), "MemoryChat");
        assert_eq!(registry.economy().unwrap().name(), "MemoryEconomy");

        assert_eq!(bridge.unregister_permissions(), 2);
        assert!(registry.permission().is_none());
        assert!(registry.chat().is_none());
        assert!(registry.economy().is_some());

        assert_eq!(bridge.unregister_essentials(), 1);
        assert!(registry.economy().is_none());
    }
}
