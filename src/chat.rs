use crate::permission::Permission;
use crate::types::PlayerRef;

pub trait Chat: Send + Sync {
    fn name(&self) -> &str;
    fn is_enabled(&self) -> bool;
    fn permission(&self) -> Option<&dyn Permission> {
        None
    }

    fn get_player_prefix(&self, world: Option<&str>, player: &PlayerRef) -> Option<String>;
    fn set_player_prefix(&self, world: Option<&str>, player: &PlayerRef, prefix: &str);
    fn get_player_suffix(&self, world: Option<&str>, player: &PlayerRef) -> Option<String>;
    fn set_player_suffix(&self, world: Option<&str>, player: &PlayerRef, suffix: &str);

    fn get_group_prefix(&self, world: Option<&str>, group: &str) -> Option<String>;
    fn set_group_prefix(&self, world: Option<&str>, group: &str, prefix: &str);
    fn get_group_suffix(&self, world: Option<&str>, group: &str) -> Option<String>;
    fn set_group_suffix(&self, world: Option<&str>, group: &str, suffix: &str);

    fn get_player_info_integer(
        &self,
        world: Option<&str>,
        player: &PlayerRef,
        node: &str,
        default_value: i32,
    ) -> i32;
    fn set_player_info_integer(
        &self,
        world: Option<&str>,
        player: &PlayerRef,
        node: &str,
        value: i32,
    );
    fn get_group_info_integer(
        &self,
        world: Option<&str>,
        group: &str,
        node: &str,
        default_value: i32,
    ) -> i32;
    fn set_group_info_integer(&self, world: Option<&str>, group: &str, node: &str, value: i32);

    fn get_player_info_double(
        &self,
        world: Option<&str>,
        player: &PlayerRef,
        node: &str,
        default_value: f64,
    ) -> f64;
    fn set_player_info_double(
        &self,
        world: Option<&str>,
        player: &PlayerRef,
        node: &str,
        value: f64,
    );
    fn get_group_info_double(
        &self,
        world: Option<&str>,
        group: &str,
        node: &str,
        default_value: f64,
    ) -> f64;
    fn set_group_info_double(&self, world: Option<&str>, group: &str, node: &str, value: f64);

    fn get_player_info_boolean(
        &self,
        world: Option<&str>,
        player: &PlayerRef,
        node: &str,
        default_value: bool,
    ) -> bool;
    fn set_player_info_boolean(
        &self,
        world: Option<&str>,
        player: &PlayerRef,
        node: &str,
        value: bool,
    );
    fn get_group_info_boolean(
        &self,
        world: Option<&str>,
        group: &str,
        node: &str,
        default_value: bool,
    ) -> bool;
    fn set_group_info_boolean(&self, world: Option<&str>, group: &str, node: &str, value: bool);

    fn get_player_info_string(
        &self,
        world: Option<&str>,
        player: &PlayerRef,
        node: &str,
        default_value: &str,
    ) -> String;
    fn set_player_info_string(
        &self,
        world: Option<&str>,
        player: &PlayerRef,
        node: &str,
        value: &str,
    );
    fn get_group_info_string(
        &self,
        world: Option<&str>,
        group: &str,
        node: &str,
        default_value: &str,
    ) -> String;
    fn set_group_info_string(&self, world: Option<&str>, group: &str, node: &str, value: &str);

    fn player_in_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool {
        self.permission()
            .is_some_and(|perm| perm.player_in_group(world, player, group))
    }

    fn get_player_groups(&self, world: Option<&str>, player: &PlayerRef) -> Vec<String> {
        self.permission()
            .map(|perm| perm.get_player_groups(world, player))
            .unwrap_or_default()
    }

    fn get_primary_group(&self, world: Option<&str>, player: &PlayerRef) -> Option<String> {
        self.permission()
            .and_then(|perm| perm.get_primary_group(world, player))
    }

    fn get_groups(&self) -> Vec<String> {
        self.permission()
            .map(|perm| perm.get_groups())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, RwLock};

    use uuid::Uuid;

    use super::Chat;
    use crate::permission::Permission;
    use crate::types::PlayerRef;

    struct StubPermission {
        groups: Vec<String>,
        player_groups: Vec<String>,
    }

    impl Permission for StubPermission {
        fn name(&self) -> &str {
            "stub-perm"
        }

        fn is_enabled(&self) -> bool {
            true
        }

        fn player_has(&self, _world: Option<&str>, _player: &PlayerRef, _permission: &str) -> bool {
            false
        }

        fn player_add(&self, _world: Option<&str>, _player: &PlayerRef, _permission: &str) -> bool {
            false
        }

        fn player_remove(
            &self,
            _world: Option<&str>,
            _player: &PlayerRef,
            _permission: &str,
        ) -> bool {
            false
        }

        fn group_has(&self, _world: Option<&str>, _group: &str, _permission: &str) -> bool {
            false
        }

        fn group_add(&self, _world: Option<&str>, _group: &str, _permission: &str) -> bool {
            false
        }

        fn group_remove(&self, _world: Option<&str>, _group: &str, _permission: &str) -> bool {
            false
        }

        fn player_in_group(&self, _world: Option<&str>, _player: &PlayerRef, group: &str) -> bool {
            self.player_groups.iter().any(|g| g == group)
        }

        fn player_add_group(
            &self,
            _world: Option<&str>,
            _player: &PlayerRef,
            _group: &str,
        ) -> bool {
            false
        }

        fn player_remove_group(
            &self,
            _world: Option<&str>,
            _player: &PlayerRef,
            _group: &str,
        ) -> bool {
            false
        }

        fn get_player_groups(&self, _world: Option<&str>, _player: &PlayerRef) -> Vec<String> {
            self.player_groups.clone()
        }

        fn get_primary_group(&self, _world: Option<&str>, _player: &PlayerRef) -> Option<String> {
            self.player_groups.first().cloned()
        }

        fn get_groups(&self) -> Vec<String> {
            self.groups.clone()
        }
    }

    #[derive(Default)]
    struct StubChatState {
        player_prefix: HashMap<(Option<String>, Uuid), String>,
        player_suffix: HashMap<(Option<String>, Uuid), String>,
        group_prefix: HashMap<(Option<String>, String), String>,
        group_suffix: HashMap<(Option<String>, String), String>,
        player_int: HashMap<(Option<String>, Uuid, String), i32>,
        group_int: HashMap<(Option<String>, String, String), i32>,
        player_double: HashMap<(Option<String>, Uuid, String), f64>,
        group_double: HashMap<(Option<String>, String, String), f64>,
        player_bool: HashMap<(Option<String>, Uuid, String), bool>,
        group_bool: HashMap<(Option<String>, String, String), bool>,
        player_string: HashMap<(Option<String>, Uuid, String), String>,
        group_string: HashMap<(Option<String>, String, String), String>,
    }

    struct StubChat {
        perm: Option<StubPermission>,
        state: RwLock<StubChatState>,
    }

    impl StubChat {
        fn without_permission() -> Self {
            Self {
                perm: None,
                state: RwLock::new(StubChatState::default()),
            }
        }

        fn with_permission(perm: StubPermission) -> Self {
            Self {
                perm: Some(perm),
                state: RwLock::new(StubChatState::default()),
            }
        }
    }

    impl Chat for StubChat {
        fn name(&self) -> &str {
            "stub-chat"
        }

        fn is_enabled(&self) -> bool {
            true
        }

        fn permission(&self) -> Option<&dyn Permission> {
            self.perm.as_ref().map(|p| p as &dyn Permission)
        }

        fn get_player_prefix(&self, world: Option<&str>, player: &PlayerRef) -> Option<String> {
            self.state
                .read()
                .unwrap()
                .player_prefix
                .get(&(world.map(str::to_owned), player.uuid))
                .cloned()
        }

        fn set_player_prefix(&self, world: Option<&str>, player: &PlayerRef, prefix: &str) {
            self.state
                .write()
                .unwrap()
                .player_prefix
                .insert((world.map(str::to_owned), player.uuid), prefix.to_owned());
        }

        fn get_player_suffix(&self, world: Option<&str>, player: &PlayerRef) -> Option<String> {
            self.state
                .read()
                .unwrap()
                .player_suffix
                .get(&(world.map(str::to_owned), player.uuid))
                .cloned()
        }

        fn set_player_suffix(&self, world: Option<&str>, player: &PlayerRef, suffix: &str) {
            self.state
                .write()
                .unwrap()
                .player_suffix
                .insert((world.map(str::to_owned), player.uuid), suffix.to_owned());
        }

        fn get_group_prefix(&self, world: Option<&str>, group: &str) -> Option<String> {
            self.state
                .read()
                .unwrap()
                .group_prefix
                .get(&(world.map(str::to_owned), group.to_owned()))
                .cloned()
        }

        fn set_group_prefix(&self, world: Option<&str>, group: &str, prefix: &str) {
            self.state.write().unwrap().group_prefix.insert(
                (world.map(str::to_owned), group.to_owned()),
                prefix.to_owned(),
            );
        }

        fn get_group_suffix(&self, world: Option<&str>, group: &str) -> Option<String> {
            self.state
                .read()
                .unwrap()
                .group_suffix
                .get(&(world.map(str::to_owned), group.to_owned()))
                .cloned()
        }

        fn set_group_suffix(&self, world: Option<&str>, group: &str, suffix: &str) {
            self.state.write().unwrap().group_suffix.insert(
                (world.map(str::to_owned), group.to_owned()),
                suffix.to_owned(),
            );
        }

        fn get_player_info_integer(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            default_value: i32,
        ) -> i32 {
            self.state
                .read()
                .unwrap()
                .player_int
                .get(&(world.map(str::to_owned), player.uuid, node.to_owned()))
                .copied()
                .unwrap_or(default_value)
        }

        fn set_player_info_integer(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            value: i32,
        ) {
            self.state.write().unwrap().player_int.insert(
                (world.map(str::to_owned), player.uuid, node.to_owned()),
                value,
            );
        }

        fn get_group_info_integer(
            &self,
            world: Option<&str>,
            group: &str,
            node: &str,
            default_value: i32,
        ) -> i32 {
            self.state
                .read()
                .unwrap()
                .group_int
                .get(&(world.map(str::to_owned), group.to_owned(), node.to_owned()))
                .copied()
                .unwrap_or(default_value)
        }

        fn set_group_info_integer(&self, world: Option<&str>, group: &str, node: &str, value: i32) {
            self.state.write().unwrap().group_int.insert(
                (world.map(str::to_owned), group.to_owned(), node.to_owned()),
                value,
            );
        }

        fn get_player_info_double(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            default_value: f64,
        ) -> f64 {
            self.state
                .read()
                .unwrap()
                .player_double
                .get(&(world.map(str::to_owned), player.uuid, node.to_owned()))
                .copied()
                .unwrap_or(default_value)
        }

        fn set_player_info_double(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            value: f64,
        ) {
            self.state.write().unwrap().player_double.insert(
                (world.map(str::to_owned), player.uuid, node.to_owned()),
                value,
            );
        }

        fn get_group_info_double(
            &self,
            world: Option<&str>,
            group: &str,
            node: &str,
            default_value: f64,
        ) -> f64 {
            self.state
                .read()
                .unwrap()
                .group_double
                .get(&(world.map(str::to_owned), group.to_owned(), node.to_owned()))
                .copied()
                .unwrap_or(default_value)
        }

        fn set_group_info_double(&self, world: Option<&str>, group: &str, node: &str, value: f64) {
            self.state.write().unwrap().group_double.insert(
                (world.map(str::to_owned), group.to_owned(), node.to_owned()),
                value,
            );
        }

        fn get_player_info_boolean(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            default_value: bool,
        ) -> bool {
            self.state
                .read()
                .unwrap()
                .player_bool
                .get(&(world.map(str::to_owned), player.uuid, node.to_owned()))
                .copied()
                .unwrap_or(default_value)
        }

        fn set_player_info_boolean(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            value: bool,
        ) {
            self.state.write().unwrap().player_bool.insert(
                (world.map(str::to_owned), player.uuid, node.to_owned()),
                value,
            );
        }

        fn get_group_info_boolean(
            &self,
            world: Option<&str>,
            group: &str,
            node: &str,
            default_value: bool,
        ) -> bool {
            self.state
                .read()
                .unwrap()
                .group_bool
                .get(&(world.map(str::to_owned), group.to_owned(), node.to_owned()))
                .copied()
                .unwrap_or(default_value)
        }

        fn set_group_info_boolean(
            &self,
            world: Option<&str>,
            group: &str,
            node: &str,
            value: bool,
        ) {
            self.state.write().unwrap().group_bool.insert(
                (world.map(str::to_owned), group.to_owned(), node.to_owned()),
                value,
            );
        }

        fn get_player_info_string(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            default_value: &str,
        ) -> String {
            self.state
                .read()
                .unwrap()
                .player_string
                .get(&(world.map(str::to_owned), player.uuid, node.to_owned()))
                .cloned()
                .unwrap_or_else(|| default_value.to_owned())
        }

        fn set_player_info_string(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            node: &str,
            value: &str,
        ) {
            self.state.write().unwrap().player_string.insert(
                (world.map(str::to_owned), player.uuid, node.to_owned()),
                value.to_owned(),
            );
        }

        fn get_group_info_string(
            &self,
            world: Option<&str>,
            group: &str,
            node: &str,
            default_value: &str,
        ) -> String {
            self.state
                .read()
                .unwrap()
                .group_string
                .get(&(world.map(str::to_owned), group.to_owned(), node.to_owned()))
                .cloned()
                .unwrap_or_else(|| default_value.to_owned())
        }

        fn set_group_info_string(&self, world: Option<&str>, group: &str, node: &str, value: &str) {
            self.state.write().unwrap().group_string.insert(
                (world.map(str::to_owned), group.to_owned(), node.to_owned()),
                value.to_owned(),
            );
        }
    }

    #[test]
    fn chat_is_object_safe_and_send_sync() {
        fn assert_send_sync<T: Send + Sync + ?Sized>() {}
        assert_send_sync::<dyn Chat>();

        let chat: Arc<dyn Chat> = Arc::new(StubChat::without_permission());
        assert_eq!(chat.name(), "stub-chat");
        assert!(chat.is_enabled());
        assert!(chat.permission().is_none());
    }

    #[test]
    fn chat_default_group_delegation_without_permission() {
        let chat: Arc<dyn Chat> = Arc::new(StubChat::without_permission());
        let player = PlayerRef::new(Uuid::from_u128(1), "Steve");

        assert!(!chat.player_in_group(None, &player, "admin"));
        assert!(chat.get_player_groups(None, &player).is_empty());
        assert_eq!(chat.get_primary_group(None, &player), None);
        assert!(chat.get_groups().is_empty());
    }

    #[test]
    fn chat_default_group_delegation_with_permission() {
        let perm = StubPermission {
            groups: vec!["default".to_owned(), "vip".to_owned(), "admin".to_owned()],
            player_groups: vec!["vip".to_owned(), "default".to_owned()],
        };
        let chat: Arc<dyn Chat> = Arc::new(StubChat::with_permission(perm));
        let player = PlayerRef::new(Uuid::from_u128(2), "Alex");

        assert!(chat.permission().is_some());
        assert!(chat.player_in_group(Some("world"), &player, "vip"));
        assert!(!chat.player_in_group(Some("world"), &player, "admin"));
        assert_eq!(
            chat.get_player_groups(Some("world"), &player),
            vec!["vip".to_owned(), "default".to_owned()]
        );
        assert_eq!(
            chat.get_primary_group(Some("world"), &player),
            Some("vip".to_owned())
        );
        assert_eq!(
            chat.get_groups(),
            vec!["default".to_owned(), "vip".to_owned(), "admin".to_owned()]
        );
    }

    #[test]
    fn chat_prefixes_suffixes_and_typed_info_nodes() {
        let chat: Arc<dyn Chat> = Arc::new(StubChat::without_permission());
        let player = PlayerRef::new(Uuid::from_u128(3), "Notch");

        assert_eq!(chat.get_player_prefix(None, &player), None);
        chat.set_player_prefix(None, &player, "[Admin] ");
        assert_eq!(
            chat.get_player_prefix(None, &player).as_deref(),
            Some("[Admin] ")
        );

        assert_eq!(chat.get_player_suffix(Some("nether"), &player), None);
        chat.set_player_suffix(Some("nether"), &player, " *");
        assert_eq!(
            chat.get_player_suffix(Some("nether"), &player).as_deref(),
            Some(" *")
        );

        chat.set_group_prefix(None, "vip", "[VIP] ");
        assert_eq!(
            chat.get_group_prefix(None, "vip").as_deref(),
            Some("[VIP] ")
        );
        chat.set_group_suffix(None, "vip", " +");
        assert_eq!(chat.get_group_suffix(None, "vip").as_deref(), Some(" +"));

        assert_eq!(chat.get_player_info_integer(None, &player, "rank", 7), 7);
        chat.set_player_info_integer(None, &player, "rank", 42);
        assert_eq!(chat.get_player_info_integer(None, &player, "rank", 7), 42);

        assert_eq!(chat.get_group_info_integer(None, "vip", "weight", 1), 1);
        chat.set_group_info_integer(None, "vip", "weight", 10);
        assert_eq!(chat.get_group_info_integer(None, "vip", "weight", 1), 10);

        assert_eq!(
            chat.get_player_info_double(None, &player, "multiplier", 1.0),
            1.0
        );
        chat.set_player_info_double(None, &player, "multiplier", 2.5);
        assert_eq!(
            chat.get_player_info_double(None, &player, "multiplier", 1.0),
            2.5
        );

        assert_eq!(chat.get_group_info_double(None, "vip", "bonus", 0.5), 0.5);
        chat.set_group_info_double(None, "vip", "bonus", 1.75);
        assert_eq!(chat.get_group_info_double(None, "vip", "bonus", 0.5), 1.75);

        assert!(!chat.get_player_info_boolean(None, &player, "muted", false));
        chat.set_player_info_boolean(None, &player, "muted", true);
        assert!(chat.get_player_info_boolean(None, &player, "muted", false));

        assert!(chat.get_group_info_boolean(None, "vip", "color", true));
        chat.set_group_info_boolean(None, "vip", "color", false);
        assert!(!chat.get_group_info_boolean(None, "vip", "color", true));

        assert_eq!(
            chat.get_player_info_string(None, &player, "title", "none"),
            "none"
        );
        chat.set_player_info_string(None, &player, "title", "Founder");
        assert_eq!(
            chat.get_player_info_string(None, &player, "title", "none"),
            "Founder"
        );

        assert_eq!(chat.get_group_info_string(None, "vip", "badge", ""), "");
        chat.set_group_info_string(None, "vip", "badge", "gold");
        assert_eq!(chat.get_group_info_string(None, "vip", "badge", ""), "gold");
    }
}
