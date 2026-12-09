use std::cmp::Reverse;
use std::fmt;
use std::sync::{Arc, RwLock};

use crate::chat::Chat;
use crate::economy::Economy;
use crate::permission::Permission;
use crate::types::ServicePriority;

pub struct RegisteredProvider<T: ?Sized> {
    pub plugin: String,
    pub priority: ServicePriority,
    pub provider: Arc<T>,
}

impl<T: ?Sized> Clone for RegisteredProvider<T> {
    fn clone(&self) -> Self {
        Self {
            plugin: self.plugin.clone(),
            priority: self.priority,
            provider: Arc::clone(&self.provider),
        }
    }
}

impl<T: ?Sized> fmt::Debug for RegisteredProvider<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegisteredProvider")
            .field("plugin", &self.plugin)
            .field("priority", &self.priority)
            .finish_non_exhaustive()
    }
}

#[derive(Default)]
struct RegistryState {
    economy: Vec<RegisteredProvider<dyn Economy>>,
    permission: Vec<RegisteredProvider<dyn Permission>>,
    chat: Vec<RegisteredProvider<dyn Chat>>,
}

#[derive(Default)]
pub struct VaultRegistry {
    state: RwLock<RegistryState>,
}

impl fmt::Debug for VaultRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        f.debug_struct("VaultRegistry")
            .field("economy_count", &state.economy.len())
            .field("permission_count", &state.permission.len())
            .field("chat_count", &state.chat.len())
            .finish()
    }
}

impl VaultRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_economy(
        &self,
        plugin: impl Into<String>,
        priority: ServicePriority,
        provider: Arc<dyn Economy>,
    ) {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.economy.push(RegisteredProvider {
            plugin: plugin.into(),
            priority,
            provider,
        });
    }

    pub fn unregister_economy(&self, plugin: &str) -> usize {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        unregister_from(&mut state.economy, plugin)
    }

    pub fn economy(&self) -> Option<Arc<dyn Economy>> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        resolve_highest(&state.economy, |p| p.is_enabled())
    }

    pub fn economy_providers(&self) -> Vec<RegisteredProvider<dyn Economy>> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        list_by_precedence(&state.economy)
    }

    pub fn register_permission(
        &self,
        plugin: impl Into<String>,
        priority: ServicePriority,
        provider: Arc<dyn Permission>,
    ) {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.permission.push(RegisteredProvider {
            plugin: plugin.into(),
            priority,
            provider,
        });
    }

    pub fn unregister_permission(&self, plugin: &str) -> usize {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        unregister_from(&mut state.permission, plugin)
    }

    pub fn permission(&self) -> Option<Arc<dyn Permission>> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        resolve_highest(&state.permission, |p| p.is_enabled())
    }

    pub fn permission_providers(&self) -> Vec<RegisteredProvider<dyn Permission>> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        list_by_precedence(&state.permission)
    }

    pub fn register_chat(
        &self,
        plugin: impl Into<String>,
        priority: ServicePriority,
        provider: Arc<dyn Chat>,
    ) {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.chat.push(RegisteredProvider {
            plugin: plugin.into(),
            priority,
            provider,
        });
    }

    pub fn unregister_chat(&self, plugin: &str) -> usize {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        unregister_from(&mut state.chat, plugin)
    }

    pub fn chat(&self) -> Option<Arc<dyn Chat>> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        resolve_highest(&state.chat, |p| p.is_enabled())
    }

    pub fn chat_providers(&self) -> Vec<RegisteredProvider<dyn Chat>> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        list_by_precedence(&state.chat)
    }

    pub fn unregister_all_for_plugin(&self, plugin: &str) -> usize {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        unregister_from(&mut state.economy, plugin)
            + unregister_from(&mut state.permission, plugin)
            + unregister_from(&mut state.chat, plugin)
    }
}

fn unregister_from<T: ?Sized>(entries: &mut Vec<RegisteredProvider<T>>, plugin: &str) -> usize {
    let before = entries.len();
    entries.retain(|entry| entry.plugin != plugin);
    before - entries.len()
}

fn resolve_highest<T: ?Sized>(
    entries: &[RegisteredProvider<T>],
    is_enabled: impl Fn(&T) -> bool,
) -> Option<Arc<T>> {
    // Entries are stored in registration order, so max_by_key breaks ties in favor of the latest.
    entries
        .iter()
        .filter(|entry| is_enabled(&entry.provider))
        .max_by_key(|entry| entry.priority)
        .map(|entry| Arc::clone(&entry.provider))
}

fn list_by_precedence<T: ?Sized>(entries: &[RegisteredProvider<T>]) -> Vec<RegisteredProvider<T>> {
    let mut indexed: Vec<(usize, RegisteredProvider<T>)> =
        entries.iter().cloned().enumerate().collect();
    indexed.sort_by_key(|(idx, entry)| (Reverse(entry.priority), Reverse(*idx)));
    indexed.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Barrier};
    use std::thread;

    use crate::chat::Chat;
    use crate::economy::{Economy, EconomyResponse};
    use crate::permission::Permission;
    use crate::types::{PlayerRef, ServicePriority};

    use super::VaultRegistry;

    struct StubEconomy {
        name: String,
        enabled: AtomicBool,
    }

    impl StubEconomy {
        fn new(name: &str, enabled: bool) -> Arc<Self> {
            Arc::new(Self {
                name: name.to_string(),
                enabled: AtomicBool::new(enabled),
            })
        }

        fn set_enabled(&self, enabled: bool) {
            self.enabled.store(enabled, Ordering::SeqCst);
        }
    }

    impl Economy for StubEconomy {
        fn is_enabled(&self) -> bool {
            self.enabled.load(Ordering::SeqCst)
        }

        fn name(&self) -> &str {
            &self.name
        }

        fn format(&self, amount: f64) -> String {
            format!("{amount:.2}")
        }

        fn has_account(&self, _player: &PlayerRef, _world: Option<&str>) -> bool {
            false
        }

        fn create_player_account(&self, _player: &PlayerRef, _world: Option<&str>) -> bool {
            false
        }

        fn get_balance(&self, _player: &PlayerRef, _world: Option<&str>) -> f64 {
            0.0
        }

        fn withdraw_player(
            &self,
            _player: &PlayerRef,
            _world: Option<&str>,
            _amount: f64,
        ) -> EconomyResponse {
            EconomyResponse::not_implemented()
        }

        fn deposit_player(
            &self,
            _player: &PlayerRef,
            _world: Option<&str>,
            _amount: f64,
        ) -> EconomyResponse {
            EconomyResponse::not_implemented()
        }
    }

    struct StubPermission {
        name: String,
        enabled: AtomicBool,
    }

    impl StubPermission {
        fn new(name: &str, enabled: bool) -> Arc<Self> {
            Arc::new(Self {
                name: name.to_string(),
                enabled: AtomicBool::new(enabled),
            })
        }
    }

    impl Permission for StubPermission {
        fn name(&self) -> &str {
            &self.name
        }

        fn is_enabled(&self) -> bool {
            self.enabled.load(Ordering::SeqCst)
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

    struct StubChat {
        name: String,
        enabled: AtomicBool,
    }

    impl StubChat {
        fn new(name: &str, enabled: bool) -> Arc<Self> {
            Arc::new(Self {
                name: name.to_string(),
                enabled: AtomicBool::new(enabled),
            })
        }
    }

    impl Chat for StubChat {
        fn name(&self) -> &str {
            &self.name
        }

        fn is_enabled(&self) -> bool {
            self.enabled.load(Ordering::SeqCst)
        }

        fn get_player_prefix(&self, _world: Option<&str>, _player: &PlayerRef) -> Option<String> {
            None
        }

        fn set_player_prefix(&self, _world: Option<&str>, _player: &PlayerRef, _prefix: &str) {}

        fn get_player_suffix(&self, _world: Option<&str>, _player: &PlayerRef) -> Option<String> {
            None
        }

        fn set_player_suffix(&self, _world: Option<&str>, _player: &PlayerRef, _suffix: &str) {}

        fn get_group_prefix(&self, _world: Option<&str>, _group: &str) -> Option<String> {
            None
        }

        fn set_group_prefix(&self, _world: Option<&str>, _group: &str, _prefix: &str) {}

        fn get_group_suffix(&self, _world: Option<&str>, _group: &str) -> Option<String> {
            None
        }

        fn set_group_suffix(&self, _world: Option<&str>, _group: &str, _suffix: &str) {}

        fn get_player_info_integer(
            &self,
            _world: Option<&str>,
            _player: &PlayerRef,
            _node: &str,
            default_value: i32,
        ) -> i32 {
            default_value
        }

        fn set_player_info_integer(
            &self,
            _world: Option<&str>,
            _player: &PlayerRef,
            _node: &str,
            _value: i32,
        ) {
        }

        fn get_group_info_integer(
            &self,
            _world: Option<&str>,
            _group: &str,
            _node: &str,
            default_value: i32,
        ) -> i32 {
            default_value
        }

        fn set_group_info_integer(
            &self,
            _world: Option<&str>,
            _group: &str,
            _node: &str,
            _value: i32,
        ) {
        }

        fn get_player_info_double(
            &self,
            _world: Option<&str>,
            _player: &PlayerRef,
            _node: &str,
            default_value: f64,
        ) -> f64 {
            default_value
        }

        fn set_player_info_double(
            &self,
            _world: Option<&str>,
            _player: &PlayerRef,
            _node: &str,
            _value: f64,
        ) {
        }

        fn get_group_info_double(
            &self,
            _world: Option<&str>,
            _group: &str,
            _node: &str,
            default_value: f64,
        ) -> f64 {
            default_value
        }

        fn set_group_info_double(
            &self,
            _world: Option<&str>,
            _group: &str,
            _node: &str,
            _value: f64,
        ) {
        }

        fn get_player_info_boolean(
            &self,
            _world: Option<&str>,
            _player: &PlayerRef,
            _node: &str,
            default_value: bool,
        ) -> bool {
            default_value
        }

        fn set_player_info_boolean(
            &self,
            _world: Option<&str>,
            _player: &PlayerRef,
            _node: &str,
            _value: bool,
        ) {
        }

        fn get_group_info_boolean(
            &self,
            _world: Option<&str>,
            _group: &str,
            _node: &str,
            default_value: bool,
        ) -> bool {
            default_value
        }

        fn set_group_info_boolean(
            &self,
            _world: Option<&str>,
            _group: &str,
            _node: &str,
            _value: bool,
        ) {
        }

        fn get_player_info_string(
            &self,
            _world: Option<&str>,
            _player: &PlayerRef,
            _node: &str,
            default_value: &str,
        ) -> String {
            default_value.to_string()
        }

        fn set_player_info_string(
            &self,
            _world: Option<&str>,
            _player: &PlayerRef,
            _node: &str,
            _value: &str,
        ) {
        }

        fn get_group_info_string(
            &self,
            _world: Option<&str>,
            _group: &str,
            _node: &str,
            default_value: &str,
        ) -> String {
            default_value.to_string()
        }

        fn set_group_info_string(
            &self,
            _world: Option<&str>,
            _group: &str,
            _node: &str,
            _value: &str,
        ) {
        }
    }

    #[test]
    fn empty_registry_returns_none_and_empty_lists() {
        let registry = VaultRegistry::new();
        assert!(registry.economy().is_none());
        assert!(registry.permission().is_none());
        assert!(registry.chat().is_none());
        assert!(registry.economy_providers().is_empty());
        assert!(registry.permission_providers().is_empty());
        assert!(registry.chat_providers().is_empty());
    }

    #[test]
    fn highest_priority_enabled_provider_wins() {
        let registry = VaultRegistry::new();
        registry.register_economy(
            "p-normal",
            ServicePriority::Normal,
            StubEconomy::new("normal", true),
        );
        registry.register_economy(
            "p-highest",
            ServicePriority::Highest,
            StubEconomy::new("highest", true),
        );
        registry.register_economy("p-low", ServicePriority::Low, StubEconomy::new("low", true));
        registry.register_economy(
            "p-high",
            ServicePriority::High,
            StubEconomy::new("high", true),
        );

        assert_eq!(registry.economy().unwrap().name(), "highest");

        let names: Vec<String> = registry
            .economy_providers()
            .into_iter()
            .map(|p| p.provider.name().to_string())
            .collect();
        assert_eq!(names, vec!["highest", "high", "normal", "low"]);
    }

    #[test]
    fn equal_priority_most_recently_registered_wins() {
        let registry = VaultRegistry::new();
        registry.register_permission(
            "p1",
            ServicePriority::Normal,
            StubPermission::new("first", true),
        );
        registry.register_permission(
            "p2",
            ServicePriority::Normal,
            StubPermission::new("second", true),
        );
        registry.register_permission(
            "p3",
            ServicePriority::Normal,
            StubPermission::new("third", true),
        );

        assert_eq!(registry.permission().unwrap().name(), "third");

        let names: Vec<String> = registry
            .permission_providers()
            .into_iter()
            .map(|p| p.provider.name().to_string())
            .collect();
        assert_eq!(names, vec!["third", "second", "first"]);
    }

    #[test]
    fn disabled_providers_are_skipped_and_dynamic_toggle_updates_resolution() {
        let registry = VaultRegistry::new();
        let low = StubEconomy::new("low", true);
        let high = StubEconomy::new("high", false);
        registry.register_economy("p-low", ServicePriority::Low, low.clone());
        registry.register_economy("p-high", ServicePriority::High, high.clone());

        assert_eq!(registry.economy().unwrap().name(), "low");
        assert_eq!(registry.economy_providers().len(), 2);

        high.set_enabled(true);
        assert_eq!(registry.economy().unwrap().name(), "high");

        high.set_enabled(false);
        low.set_enabled(false);
        assert!(registry.economy().is_none());
    }

    #[test]
    fn unregister_by_service_and_all_for_plugin() {
        let registry = VaultRegistry::new();
        registry.register_economy(
            "alpha",
            ServicePriority::High,
            StubEconomy::new("alpha-eco-1", true),
        );
        registry.register_economy(
            "alpha",
            ServicePriority::Normal,
            StubEconomy::new("alpha-eco-2", true),
        );
        registry.register_economy(
            "beta",
            ServicePriority::Low,
            StubEconomy::new("beta-eco", true),
        );

        registry.register_permission(
            "alpha",
            ServicePriority::High,
            StubPermission::new("alpha-perm", true),
        );
        registry.register_permission(
            "beta",
            ServicePriority::Low,
            StubPermission::new("beta-perm", true),
        );

        registry.register_chat(
            "alpha",
            ServicePriority::High,
            StubChat::new("alpha-chat", true),
        );
        registry.register_chat(
            "beta",
            ServicePriority::Low,
            StubChat::new("beta-chat", true),
        );

        assert_eq!(registry.unregister_economy("missing"), 0);
        assert_eq!(registry.unregister_economy("alpha"), 2);
        assert_eq!(registry.economy().unwrap().name(), "beta-eco");

        assert_eq!(registry.unregister_all_for_plugin("alpha"), 2);
        assert_eq!(registry.permission().unwrap().name(), "beta-perm");
        assert_eq!(registry.chat().unwrap().name(), "beta-chat");

        assert_eq!(registry.unregister_all_for_plugin("beta"), 3);
        assert!(registry.economy().is_none());
        assert!(registry.permission().is_none());
        assert!(registry.chat().is_none());
    }

    #[test]
    fn concurrent_register_resolve_and_unregister() {
        let registry = Arc::new(VaultRegistry::new());
        registry.register_economy(
            "base",
            ServicePriority::Lowest,
            StubEconomy::new("base-eco", true),
        );
        registry.register_permission(
            "base",
            ServicePriority::Lowest,
            StubPermission::new("base-perm", true),
        );
        registry.register_chat(
            "base",
            ServicePriority::Lowest,
            StubChat::new("base-chat", true),
        );

        let threads = 8;
        let barrier = Arc::new(Barrier::new(threads));
        let mut handles = Vec::with_capacity(threads);

        for tid in 0..threads {
            let reg = Arc::clone(&registry);
            let bar = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                let plugin = format!("worker-{tid}");
                bar.wait();
                for iter in 0..50 {
                    let priority = match (tid + iter) % 4 {
                        0 => ServicePriority::Low,
                        1 => ServicePriority::Normal,
                        2 => ServicePriority::High,
                        _ => ServicePriority::Highest,
                    };
                    reg.register_economy(&plugin, priority, StubEconomy::new(&plugin, true));
                    reg.register_permission(&plugin, priority, StubPermission::new(&plugin, true));
                    reg.register_chat(&plugin, priority, StubChat::new(&plugin, true));

                    assert!(reg.economy().is_some());
                    assert!(reg.permission().is_some());
                    assert!(reg.chat().is_some());
                    assert!(!reg.economy_providers().is_empty());
                    assert!(!reg.permission_providers().is_empty());
                    assert!(!reg.chat_providers().is_empty());

                    let removed = reg.unregister_all_for_plugin(&plugin);
                    assert_eq!(removed, 3);
                }
            }));
        }

        for handle in handles {
            handle.join().expect("worker thread panicked");
        }

        assert_eq!(registry.economy().unwrap().name(), "base-eco");
        assert_eq!(registry.permission().unwrap().name(), "base-perm");
        assert_eq!(registry.chat().unwrap().name(), "base-chat");
        assert_eq!(registry.economy_providers().len(), 1);
        assert_eq!(registry.permission_providers().len(), 1);
        assert_eq!(registry.chat_providers().len(), 1);
    }
}
