use crate::types::PlayerRef;

pub trait Permission: Send + Sync {
    fn name(&self) -> &str;
    fn is_enabled(&self) -> bool;
    fn has_super_perms_compat(&self) -> bool {
        false
    }
    fn has_group_support(&self) -> bool {
        false
    }

    fn player_has(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool;
    fn player_add(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool;
    fn player_remove(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool;
    fn player_add_transient(
        &self,
        _world: Option<&str>,
        _player: &PlayerRef,
        _permission: &str,
    ) -> bool {
        false
    }
    fn player_remove_transient(
        &self,
        _world: Option<&str>,
        _player: &PlayerRef,
        _permission: &str,
    ) -> bool {
        false
    }

    fn group_has(&self, world: Option<&str>, group: &str, permission: &str) -> bool;
    fn group_add(&self, world: Option<&str>, group: &str, permission: &str) -> bool;
    fn group_remove(&self, world: Option<&str>, group: &str, permission: &str) -> bool;

    fn player_in_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool;
    fn player_add_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool;
    fn player_remove_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool;
    fn get_player_groups(&self, world: Option<&str>, player: &PlayerRef) -> Vec<String>;
    fn get_primary_group(&self, world: Option<&str>, player: &PlayerRef) -> Option<String>;
    fn get_groups(&self) -> Vec<String>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};
    use std::sync::{Arc, RwLock};
    use uuid::Uuid;

    struct MinimalPermission;

    impl Permission for MinimalPermission {
        fn name(&self) -> &str {
            "MinimalPermission"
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

        fn player_in_group(&self, _world: Option<&str>, _player: &PlayerRef, _group: &str) -> bool {
            false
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
            Vec::new()
        }

        fn get_primary_group(&self, _world: Option<&str>, _player: &PlayerRef) -> Option<String> {
            None
        }

        fn get_groups(&self) -> Vec<String> {
            Vec::new()
        }
    }

    #[derive(Default)]
    struct MockState {
        player_perms: HashMap<(Option<String>, Uuid), HashSet<String>>,
        transient_perms: HashMap<(Option<String>, Uuid), HashSet<String>>,
        group_perms: HashMap<(Option<String>, String), HashSet<String>>,
        player_groups: HashMap<(Option<String>, Uuid), Vec<String>>,
        groups: HashSet<String>,
    }

    #[derive(Default)]
    struct MockPermission {
        state: RwLock<MockState>,
    }

    impl Permission for MockPermission {
        fn name(&self) -> &str {
            "MockPermission"
        }

        fn is_enabled(&self) -> bool {
            true
        }

        fn has_super_perms_compat(&self) -> bool {
            true
        }

        fn has_group_support(&self) -> bool {
            true
        }

        fn player_has(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool {
            let state = self.state.read().unwrap();
            let key = (world.map(str::to_owned), player.uuid);
            state
                .player_perms
                .get(&key)
                .is_some_and(|set| set.contains(permission))
                || state
                    .transient_perms
                    .get(&key)
                    .is_some_and(|set| set.contains(permission))
        }

        fn player_add(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool {
            let mut state = self.state.write().unwrap();
            state
                .player_perms
                .entry((world.map(str::to_owned), player.uuid))
                .or_default()
                .insert(permission.to_owned())
        }

        fn player_remove(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool {
            let mut state = self.state.write().unwrap();
            state
                .player_perms
                .get_mut(&(world.map(str::to_owned), player.uuid))
                .is_some_and(|set| set.remove(permission))
        }

        fn player_add_transient(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            permission: &str,
        ) -> bool {
            let mut state = self.state.write().unwrap();
            state
                .transient_perms
                .entry((world.map(str::to_owned), player.uuid))
                .or_default()
                .insert(permission.to_owned())
        }

        fn player_remove_transient(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            permission: &str,
        ) -> bool {
            let mut state = self.state.write().unwrap();
            state
                .transient_perms
                .get_mut(&(world.map(str::to_owned), player.uuid))
                .is_some_and(|set| set.remove(permission))
        }

        fn group_has(&self, world: Option<&str>, group: &str, permission: &str) -> bool {
            let state = self.state.read().unwrap();
            state
                .group_perms
                .get(&(world.map(str::to_owned), group.to_owned()))
                .is_some_and(|set| set.contains(permission))
        }

        fn group_add(&self, world: Option<&str>, group: &str, permission: &str) -> bool {
            let mut state = self.state.write().unwrap();
            state.groups.insert(group.to_owned());
            state
                .group_perms
                .entry((world.map(str::to_owned), group.to_owned()))
                .or_default()
                .insert(permission.to_owned())
        }

        fn group_remove(&self, world: Option<&str>, group: &str, permission: &str) -> bool {
            let mut state = self.state.write().unwrap();
            state
                .group_perms
                .get_mut(&(world.map(str::to_owned), group.to_owned()))
                .is_some_and(|set| set.remove(permission))
        }

        fn player_in_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool {
            let state = self.state.read().unwrap();
            state
                .player_groups
                .get(&(world.map(str::to_owned), player.uuid))
                .is_some_and(|groups| groups.iter().any(|g| g == group))
        }

        fn player_add_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool {
            let mut state = self.state.write().unwrap();
            state.groups.insert(group.to_owned());
            let entry = state
                .player_groups
                .entry((world.map(str::to_owned), player.uuid))
                .or_default();
            if entry.iter().any(|g| g == group) {
                return false;
            }
            entry.push(group.to_owned());
            true
        }

        fn player_remove_group(
            &self,
            world: Option<&str>,
            player: &PlayerRef,
            group: &str,
        ) -> bool {
            let mut state = self.state.write().unwrap();
            let Some(groups) = state
                .player_groups
                .get_mut(&(world.map(str::to_owned), player.uuid))
            else {
                return false;
            };
            let before = groups.len();
            groups.retain(|g| g != group);
            groups.len() < before
        }

        fn get_player_groups(&self, world: Option<&str>, player: &PlayerRef) -> Vec<String> {
            let state = self.state.read().unwrap();
            state
                .player_groups
                .get(&(world.map(str::to_owned), player.uuid))
                .cloned()
                .unwrap_or_default()
        }

        fn get_primary_group(&self, world: Option<&str>, player: &PlayerRef) -> Option<String> {
            let state = self.state.read().unwrap();
            state
                .player_groups
                .get(&(world.map(str::to_owned), player.uuid))
                .and_then(|groups| groups.first().cloned())
        }

        fn get_groups(&self) -> Vec<String> {
            let state = self.state.read().unwrap();
            let mut groups: Vec<String> = state.groups.iter().cloned().collect();
            groups.sort();
            groups
        }
    }

    fn assert_send_sync<T: Send + Sync + ?Sized>() {}

    #[test]
    fn permission_trait_object_is_send_sync() {
        assert_send_sync::<dyn Permission>();
        let provider: Arc<dyn Permission> = Arc::new(MinimalPermission);
        assert_eq!(provider.name(), "MinimalPermission");
        assert!(provider.is_enabled());
    }

    #[test]
    fn permission_default_methods_return_false() {
        let provider: &dyn Permission = &MinimalPermission;
        let player = PlayerRef::new(Uuid::from_u128(1), "Alex");

        assert!(!provider.has_super_perms_compat());
        assert!(!provider.has_group_support());
        assert!(!provider.player_add_transient(None, &player, "sunrise.fly"));
        assert!(!provider.player_remove_transient(None, &player, "sunrise.fly"));
        assert!(!provider.player_add_transient(Some("world"), &player, "sunrise.fly"));
        assert!(!provider.player_remove_transient(Some("world"), &player, "sunrise.fly"));
    }

    #[test]
    fn permission_player_group_and_transient_flow() {
        let provider: Arc<dyn Permission> = Arc::new(MockPermission::default());
        let player = PlayerRef::new(Uuid::from_u128(2), "Steve");

        assert!(provider.has_super_perms_compat());
        assert!(provider.has_group_support());

        assert!(provider.player_add(None, &player, "sunrise.build"));
        assert!(provider.player_has(None, &player, "sunrise.build"));
        assert!(!provider.player_has(Some("nether"), &player, "sunrise.build"));
        assert!(provider.player_remove(None, &player, "sunrise.build"));
        assert!(!provider.player_has(None, &player, "sunrise.build"));

        assert!(provider.player_add_transient(Some("world"), &player, "sunrise.temp"));
        assert!(provider.player_has(Some("world"), &player, "sunrise.temp"));
        assert!(provider.player_remove_transient(Some("world"), &player, "sunrise.temp"));
        assert!(!provider.player_has(Some("world"), &player, "sunrise.temp"));

        assert!(provider.group_add(None, "admin", "sunrise.*"));
        assert!(provider.group_has(None, "admin", "sunrise.*"));
        assert!(provider.group_remove(None, "admin", "sunrise.*"));
        assert!(!provider.group_has(None, "admin", "sunrise.*"));

        assert!(provider.player_add_group(None, &player, "admin"));
        assert!(provider.player_add_group(None, &player, "builder"));
        assert!(provider.player_in_group(None, &player, "admin"));
        assert_eq!(
            provider.get_player_groups(None, &player),
            vec!["admin".to_owned(), "builder".to_owned()]
        );
        assert_eq!(
            provider.get_primary_group(None, &player),
            Some("admin".to_owned())
        );
        assert_eq!(
            provider.get_groups(),
            vec!["admin".to_owned(), "builder".to_owned()]
        );

        assert!(provider.player_remove_group(None, &player, "admin"));
        assert!(!provider.player_in_group(None, &player, "admin"));
        assert_eq!(
            provider.get_primary_group(None, &player),
            Some("builder".to_owned())
        );
    }
}
