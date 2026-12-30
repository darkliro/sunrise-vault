use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::chat::Chat;
use crate::economy::{AccountBalance, BankSnapshot, Economy, EconomyResponse, EconomySnapshot};
use crate::permission::Permission;
use crate::types::PlayerRef;

#[derive(Debug, Default)]
struct BankAccount {
    balance: f64,
    owner: Uuid,
    members: HashSet<Uuid>,
}

#[derive(Debug, Default)]
struct EconomyState {
    accounts: HashMap<(Option<String>, Uuid), f64>,
    banks: HashMap<String, BankAccount>,
}

pub type ChangeHook = Arc<dyn Fn() + Send + Sync>;

pub struct MemoryEconomy {
    name: String,
    enabled: AtomicBool,
    currency_singular: String,
    currency_plural: String,
    fractional_digits: i32,
    state: RwLock<EconomyState>,
    on_change: RwLock<Option<ChangeHook>>,
}

impl std::fmt::Debug for MemoryEconomy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryEconomy")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl Default for MemoryEconomy {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryEconomy {
    pub fn new() -> Self {
        Self {
            name: "MemoryEconomy".to_string(),
            enabled: AtomicBool::new(true),
            currency_singular: "Dollar".to_string(),
            currency_plural: "Dollars".to_string(),
            fractional_digits: 2,
            state: RwLock::new(EconomyState::default()),
            on_change: RwLock::new(None),
        }
    }

    pub fn with_currency(singular: impl Into<String>, plural: impl Into<String>) -> Self {
        Self {
            currency_singular: singular.into(),
            currency_plural: plural.into(),
            ..Self::new()
        }
    }

    pub fn with_options(
        singular: impl Into<String>,
        plural: impl Into<String>,
        fractional_digits: i32,
    ) -> Self {
        Self {
            currency_singular: singular.into(),
            currency_plural: plural.into(),
            fractional_digits,
            ..Self::new()
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn set_on_change(&self, hook: Option<ChangeHook>) {
        *self.on_change.write().unwrap_or_else(|e| e.into_inner()) = hook;
    }

    fn notify_change(&self) {
        let hook = self
            .on_change
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(hook) = hook {
            hook();
        }
    }

    pub fn add_bank_member(&self, name: &str, player: &PlayerRef) -> bool {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        let Some(bank) = state.banks.get_mut(name) else {
            return false;
        };
        if bank.owner == player.uuid {
            return false;
        }
        let changed = bank.members.insert(player.uuid);
        drop(state);
        if changed {
            self.notify_change();
        }
        changed
    }

    pub fn snapshot(&self) -> EconomySnapshot {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        EconomySnapshot {
            accounts: state
                .accounts
                .iter()
                .map(|((world, player), balance)| AccountBalance {
                    world: world.clone(),
                    player: *player,
                    balance: *balance,
                })
                .collect(),
            banks: state
                .banks
                .iter()
                .map(|(name, bank)| BankSnapshot {
                    name: name.clone(),
                    balance: bank.balance,
                    owner: bank.owner,
                    members: bank.members.iter().copied().collect(),
                })
                .collect(),
        }
    }

    pub fn restore(&self, snapshot: EconomySnapshot) {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.accounts = snapshot
            .accounts
            .into_iter()
            .map(|account| ((account.world, account.player), account.balance))
            .collect();
        state.banks = snapshot
            .banks
            .into_iter()
            .map(|bank| {
                (
                    bank.name,
                    BankAccount {
                        balance: bank.balance,
                        owner: bank.owner,
                        members: bank.members.into_iter().collect(),
                    },
                )
            })
            .collect();
    }
}

impl Economy for MemoryEconomy {
    fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn has_bank_support(&self) -> bool {
        true
    }

    fn fractional_digits(&self) -> i32 {
        self.fractional_digits
    }

    fn format(&self, amount: f64) -> String {
        let precision = self.fractional_digits.max(0) as usize;
        let unit = if (amount - 1.0).abs() < f64::EPSILON {
            &self.currency_singular
        } else {
            &self.currency_plural
        };
        format!("{amount:.precision$} {unit}")
    }

    fn currency_name_plural(&self) -> &str {
        &self.currency_plural
    }

    fn currency_name_singular(&self) -> &str {
        &self.currency_singular
    }

    fn has_account(&self, player: &PlayerRef, world: Option<&str>) -> bool {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .accounts
            .contains_key(&(world.map(str::to_owned), player.uuid))
    }

    fn create_player_account(&self, player: &PlayerRef, world: Option<&str>) -> bool {
        let changed = {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            let key = (world.map(str::to_owned), player.uuid);
            if let std::collections::hash_map::Entry::Vacant(entry) = state.accounts.entry(key) {
                entry.insert(0.0);
                true
            } else {
                false
            }
        };
        if changed {
            self.notify_change();
        }
        changed
    }

    fn get_balance(&self, player: &PlayerRef, world: Option<&str>) -> f64 {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .accounts
            .get(&(world.map(str::to_owned), player.uuid))
            .copied()
            .unwrap_or(0.0)
    }

    fn withdraw_player(
        &self,
        player: &PlayerRef,
        world: Option<&str>,
        amount: f64,
    ) -> EconomyResponse {
        let response = {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            let key = (world.map(str::to_owned), player.uuid);
            let current = state.accounts.get(&key).copied().unwrap_or(0.0);
            if !amount.is_finite() || amount < 0.0 {
                return EconomyResponse::failure(
                    amount,
                    current,
                    "Cannot withdraw negative or non-finite amount",
                );
            }
            let Some(balance) = state.accounts.get_mut(&key) else {
                return EconomyResponse::failure(amount, 0.0, "Account does not exist");
            };
            if *balance < amount {
                return EconomyResponse::failure(amount, *balance, "Insufficient funds");
            }
            *balance -= amount;
            EconomyResponse::success(amount, *balance)
        };
        self.notify_change();
        response
    }

    fn deposit_player(
        &self,
        player: &PlayerRef,
        world: Option<&str>,
        amount: f64,
    ) -> EconomyResponse {
        let response = {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            let key = (world.map(str::to_owned), player.uuid);
            let current = state.accounts.get(&key).copied().unwrap_or(0.0);
            if !amount.is_finite() || amount < 0.0 {
                return EconomyResponse::failure(
                    amount,
                    current,
                    "Cannot deposit negative or non-finite amount",
                );
            }
            let Some(balance) = state.accounts.get_mut(&key) else {
                return EconomyResponse::failure(amount, 0.0, "Account does not exist");
            };
            *balance += amount;
            EconomyResponse::success(amount, *balance)
        };
        self.notify_change();
        response
    }

    fn create_bank(&self, name: &str, player: &PlayerRef) -> EconomyResponse {
        let response = {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            if state.banks.contains_key(name) {
                let balance = state.banks[name].balance;
                return EconomyResponse::failure(0.0, balance, "Bank already exists");
            }
            state.banks.insert(
                name.to_owned(),
                BankAccount {
                    balance: 0.0,
                    owner: player.uuid,
                    members: HashSet::new(),
                },
            );
            EconomyResponse::success(0.0, 0.0)
        };
        self.notify_change();
        response
    }

    fn delete_bank(&self, name: &str) -> EconomyResponse {
        let response = {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            match state.banks.remove(name) {
                Some(bank) => EconomyResponse::success(0.0, bank.balance),
                None => return EconomyResponse::failure(0.0, 0.0, "Bank does not exist"),
            }
        };
        self.notify_change();
        response
    }

    fn bank_balance(&self, name: &str) -> EconomyResponse {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        match state.banks.get(name) {
            Some(bank) => EconomyResponse::success(0.0, bank.balance),
            None => EconomyResponse::failure(0.0, 0.0, "Bank does not exist"),
        }
    }

    fn bank_has(&self, name: &str, amount: f64) -> EconomyResponse {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let Some(bank) = state.banks.get(name) else {
            return EconomyResponse::failure(amount, 0.0, "Bank does not exist");
        };
        if !amount.is_finite() || amount < 0.0 {
            return EconomyResponse::failure(
                amount,
                bank.balance,
                "Cannot check negative or non-finite amount",
            );
        }
        if bank.balance >= amount {
            EconomyResponse::success(amount, bank.balance)
        } else {
            EconomyResponse::failure(amount, bank.balance, "Insufficient bank funds")
        }
    }

    fn bank_withdraw(&self, name: &str, amount: f64) -> EconomyResponse {
        let response = {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            let Some(bank) = state.banks.get_mut(name) else {
                return EconomyResponse::failure(amount, 0.0, "Bank does not exist");
            };
            if !amount.is_finite() || amount < 0.0 {
                return EconomyResponse::failure(
                    amount,
                    bank.balance,
                    "Cannot withdraw negative or non-finite amount",
                );
            }
            if bank.balance < amount {
                return EconomyResponse::failure(amount, bank.balance, "Insufficient bank funds");
            }
            bank.balance -= amount;
            EconomyResponse::success(amount, bank.balance)
        };
        self.notify_change();
        response
    }

    fn bank_deposit(&self, name: &str, amount: f64) -> EconomyResponse {
        let response = {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            let Some(bank) = state.banks.get_mut(name) else {
                return EconomyResponse::failure(amount, 0.0, "Bank does not exist");
            };
            if !amount.is_finite() || amount < 0.0 {
                return EconomyResponse::failure(
                    amount,
                    bank.balance,
                    "Cannot deposit negative or non-finite amount",
                );
            }
            bank.balance += amount;
            EconomyResponse::success(amount, bank.balance)
        };
        self.notify_change();
        response
    }

    fn is_bank_owner(&self, name: &str, player: &PlayerRef) -> EconomyResponse {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let Some(bank) = state.banks.get(name) else {
            return EconomyResponse::failure(0.0, 0.0, "Bank does not exist");
        };
        if bank.owner == player.uuid {
            EconomyResponse::success(0.0, bank.balance)
        } else {
            EconomyResponse::failure(0.0, bank.balance, "Player is not the bank owner")
        }
    }

    fn is_bank_member(&self, name: &str, player: &PlayerRef) -> EconomyResponse {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let Some(bank) = state.banks.get(name) else {
            return EconomyResponse::failure(0.0, 0.0, "Bank does not exist");
        };
        if bank.owner == player.uuid || bank.members.contains(&player.uuid) {
            EconomyResponse::success(0.0, bank.balance)
        } else {
            EconomyResponse::failure(0.0, bank.balance, "Player is not a bank member")
        }
    }

    fn get_banks(&self) -> Vec<String> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let mut banks: Vec<String> = state.banks.keys().cloned().collect();
        banks.sort();
        banks
    }
}

#[derive(Debug, Default)]
struct PermissionState {
    player_perms: HashMap<(Option<String>, Uuid), HashSet<String>>,
    transient_perms: HashMap<(Option<String>, Uuid), HashSet<String>>,
    group_perms: HashMap<(Option<String>, String), HashSet<String>>,
    player_groups: HashMap<(Option<String>, Uuid), Vec<String>>,
    groups: HashSet<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PermissionSnapshot {
    #[serde(default)]
    pub player_perms: Vec<(Option<String>, Uuid, String)>,
    #[serde(default)]
    pub group_perms: Vec<(Option<String>, String, String)>,
    #[serde(default)]
    pub player_groups: Vec<(Option<String>, Uuid, Vec<String>)>,
    #[serde(default)]
    pub groups: Vec<String>,
}

pub struct MemoryPermission {
    name: String,
    enabled: AtomicBool,
    state: RwLock<PermissionState>,
    on_change: RwLock<Option<ChangeHook>>,
}

impl std::fmt::Debug for MemoryPermission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryPermission")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl Default for MemoryPermission {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryPermission {
    pub fn new() -> Self {
        Self {
            name: "MemoryPermission".to_string(),
            enabled: AtomicBool::new(true),
            state: RwLock::new(PermissionState::default()),
            on_change: RwLock::new(None),
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn set_on_change(&self, hook: Option<ChangeHook>) {
        *self.on_change.write().unwrap_or_else(|e| e.into_inner()) = hook;
    }

    fn notify_change(&self) {
        let hook = self
            .on_change
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(hook) = hook {
            hook();
        }
    }

    pub fn snapshot(&self) -> PermissionSnapshot {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let mut player_perms: Vec<_> = state
            .player_perms
            .iter()
            .flat_map(|((world, player), perms)| {
                perms
                    .iter()
                    .map(|perm| (world.clone(), *player, perm.clone()))
            })
            .collect();
        player_perms.sort();
        let mut group_perms: Vec<_> = state
            .group_perms
            .iter()
            .flat_map(|((world, group), perms)| {
                perms
                    .iter()
                    .map(|perm| (world.clone(), group.clone(), perm.clone()))
            })
            .collect();
        group_perms.sort();
        let mut player_groups: Vec<_> = state
            .player_groups
            .iter()
            .map(|((world, player), groups)| (world.clone(), *player, groups.clone()))
            .collect();
        player_groups.sort_by(|a, b| (a.0.as_ref(), a.1).cmp(&(b.0.as_ref(), b.1)));
        let mut groups: Vec<_> = state.groups.iter().cloned().collect();
        groups.sort();
        PermissionSnapshot {
            player_perms,
            group_perms,
            player_groups,
            groups,
        }
    }

    pub fn restore(&self, snapshot: PermissionSnapshot) {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.transient_perms.clear();
        let mut player_perms: HashMap<_, HashSet<String>> = HashMap::new();
        for (world, player, perm) in snapshot.player_perms {
            player_perms
                .entry((world, player))
                .or_default()
                .insert(perm);
        }
        let mut group_perms: HashMap<_, HashSet<String>> = HashMap::new();
        for (world, group, perm) in snapshot.group_perms {
            group_perms.entry((world, group)).or_default().insert(perm);
        }
        let player_groups = snapshot
            .player_groups
            .into_iter()
            .map(|(world, player, groups)| ((world, player), groups))
            .collect();
        state.player_perms = player_perms;
        state.group_perms = group_perms;
        state.player_groups = player_groups;
        state.groups = snapshot.groups.into_iter().collect();
    }
}

impl Permission for MemoryPermission {
    fn name(&self) -> &str {
        &self.name
    }

    fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    fn has_super_perms_compat(&self) -> bool {
        true
    }

    fn has_group_support(&self) -> bool {
        true
    }

    fn player_has(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let world_key = world.map(str::to_owned);
        let key = (world_key.clone(), player.uuid);
        if state
            .player_perms
            .get(&key)
            .is_some_and(|perms| perms.contains(permission))
        {
            return true;
        }
        if state
            .transient_perms
            .get(&key)
            .is_some_and(|perms| perms.contains(permission))
        {
            return true;
        }
        state.player_groups.get(&key).is_some_and(|groups| {
            groups.iter().any(|group| {
                state
                    .group_perms
                    .get(&(world_key.clone(), group.clone()))
                    .is_some_and(|perms| perms.contains(permission))
            })
        })
    }

    fn player_add(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool {
        let changed = {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state
                .player_perms
                .entry((world.map(str::to_owned), player.uuid))
                .or_default()
                .insert(permission.to_owned())
        };
        if changed {
            self.notify_change();
        }
        changed
    }

    fn player_remove(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool {
        let changed = {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state
                .player_perms
                .get_mut(&(world.map(str::to_owned), player.uuid))
                .is_some_and(|perms| perms.remove(permission))
        };
        if changed {
            self.notify_change();
        }
        changed
    }

    fn player_add_transient(
        &self,
        world: Option<&str>,
        player: &PlayerRef,
        permission: &str,
    ) -> bool {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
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
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state
            .transient_perms
            .get_mut(&(world.map(str::to_owned), player.uuid))
            .is_some_and(|perms| perms.remove(permission))
    }

    fn group_has(&self, world: Option<&str>, group: &str, permission: &str) -> bool {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .group_perms
            .get(&(world.map(str::to_owned), group.to_owned()))
            .is_some_and(|perms| perms.contains(permission))
    }

    fn group_add(&self, world: Option<&str>, group: &str, permission: &str) -> bool {
        let (changed, added_group) = {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            let added_group = state.groups.insert(group.to_owned());
            let changed = state
                .group_perms
                .entry((world.map(str::to_owned), group.to_owned()))
                .or_default()
                .insert(permission.to_owned());
            (changed, added_group)
        };
        if changed || added_group {
            self.notify_change();
        }
        changed
    }

    fn group_remove(&self, world: Option<&str>, group: &str, permission: &str) -> bool {
        let changed = {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state
                .group_perms
                .get_mut(&(world.map(str::to_owned), group.to_owned()))
                .is_some_and(|perms| perms.remove(permission))
        };
        if changed {
            self.notify_change();
        }
        changed
    }

    fn player_in_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .player_groups
            .get(&(world.map(str::to_owned), player.uuid))
            .is_some_and(|groups| groups.iter().any(|g| g == group))
    }

    fn player_add_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool {
        let (added, added_group) = {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            let added_group = state.groups.insert(group.to_owned());
            let entry = state
                .player_groups
                .entry((world.map(str::to_owned), player.uuid))
                .or_default();
            if entry.iter().any(|g| g == group) {
                (false, added_group)
            } else {
                entry.push(group.to_owned());
                (true, added_group)
            }
        };
        if added || added_group {
            self.notify_change();
        }
        added
    }

    fn player_remove_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool {
        let removed = {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            let Some(groups) = state
                .player_groups
                .get_mut(&(world.map(str::to_owned), player.uuid))
            else {
                return false;
            };
            let before = groups.len();
            groups.retain(|g| g != group);
            groups.len() < before
        };
        if removed {
            self.notify_change();
        }
        removed
    }

    fn get_player_groups(&self, world: Option<&str>, player: &PlayerRef) -> Vec<String> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .player_groups
            .get(&(world.map(str::to_owned), player.uuid))
            .cloned()
            .unwrap_or_default()
    }

    fn get_primary_group(&self, world: Option<&str>, player: &PlayerRef) -> Option<String> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .player_groups
            .get(&(world.map(str::to_owned), player.uuid))
            .and_then(|groups| groups.first().cloned())
    }

    fn get_groups(&self) -> Vec<String> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let mut groups: Vec<String> = state.groups.iter().cloned().collect();
        groups.sort();
        groups
    }
}

#[derive(Debug, Default)]
struct ChatState {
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

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ChatSnapshot {
    #[serde(default)]
    pub player_prefix: Vec<(Option<String>, Uuid, String)>,
    #[serde(default)]
    pub player_suffix: Vec<(Option<String>, Uuid, String)>,
    #[serde(default)]
    pub group_prefix: Vec<(Option<String>, String, String)>,
    #[serde(default)]
    pub group_suffix: Vec<(Option<String>, String, String)>,
    #[serde(default)]
    pub player_int: Vec<(Option<String>, Uuid, String, i32)>,
    #[serde(default)]
    pub group_int: Vec<(Option<String>, String, String, i32)>,
    #[serde(default)]
    pub player_double: Vec<(Option<String>, Uuid, String, f64)>,
    #[serde(default)]
    pub group_double: Vec<(Option<String>, String, String, f64)>,
    #[serde(default)]
    pub player_bool: Vec<(Option<String>, Uuid, String, bool)>,
    #[serde(default)]
    pub group_bool: Vec<(Option<String>, String, String, bool)>,
    #[serde(default)]
    pub player_string: Vec<(Option<String>, Uuid, String, String)>,
    #[serde(default)]
    pub group_string: Vec<(Option<String>, String, String, String)>,
}

pub struct MemoryChat {
    name: String,
    enabled: AtomicBool,
    permission: Option<Arc<dyn Permission>>,
    state: RwLock<ChatState>,
    on_change: RwLock<Option<ChangeHook>>,
}

impl std::fmt::Debug for MemoryChat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryChat")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl Default for MemoryChat {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryChat {
    pub fn new() -> Self {
        Self {
            name: "MemoryChat".to_string(),
            enabled: AtomicBool::new(true),
            permission: None,
            state: RwLock::new(ChatState::default()),
            on_change: RwLock::new(None),
        }
    }

    pub fn with_permission(permission: Arc<dyn Permission>) -> Self {
        Self {
            permission: Some(permission),
            ..Self::new()
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn set_on_change(&self, hook: Option<ChangeHook>) {
        *self.on_change.write().unwrap_or_else(|e| e.into_inner()) = hook;
    }

    fn notify_change(&self) {
        let hook = self
            .on_change
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(hook) = hook {
            hook();
        }
    }

    pub fn snapshot(&self) -> ChatSnapshot {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        ChatSnapshot {
            player_prefix: state
                .player_prefix
                .iter()
                .map(|((world, player), value)| (world.clone(), *player, value.clone()))
                .collect(),
            player_suffix: state
                .player_suffix
                .iter()
                .map(|((world, player), value)| (world.clone(), *player, value.clone()))
                .collect(),
            group_prefix: state
                .group_prefix
                .iter()
                .map(|((world, group), value)| (world.clone(), group.clone(), value.clone()))
                .collect(),
            group_suffix: state
                .group_suffix
                .iter()
                .map(|((world, group), value)| (world.clone(), group.clone(), value.clone()))
                .collect(),
            player_int: state
                .player_int
                .iter()
                .map(|((world, player, node), value)| {
                    (world.clone(), *player, node.clone(), *value)
                })
                .collect(),
            group_int: state
                .group_int
                .iter()
                .map(|((world, group, node), value)| {
                    (world.clone(), group.clone(), node.clone(), *value)
                })
                .collect(),
            player_double: state
                .player_double
                .iter()
                .map(|((world, player, node), value)| {
                    (world.clone(), *player, node.clone(), *value)
                })
                .collect(),
            group_double: state
                .group_double
                .iter()
                .map(|((world, group, node), value)| {
                    (world.clone(), group.clone(), node.clone(), *value)
                })
                .collect(),
            player_bool: state
                .player_bool
                .iter()
                .map(|((world, player, node), value)| {
                    (world.clone(), *player, node.clone(), *value)
                })
                .collect(),
            group_bool: state
                .group_bool
                .iter()
                .map(|((world, group, node), value)| {
                    (world.clone(), group.clone(), node.clone(), *value)
                })
                .collect(),
            player_string: state
                .player_string
                .iter()
                .map(|((world, player, node), value)| {
                    (world.clone(), *player, node.clone(), value.clone())
                })
                .collect(),
            group_string: state
                .group_string
                .iter()
                .map(|((world, group, node), value)| {
                    (world.clone(), group.clone(), node.clone(), value.clone())
                })
                .collect(),
        }
    }

    pub fn restore(&self, snapshot: ChatSnapshot) {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.player_prefix = snapshot
            .player_prefix
            .into_iter()
            .map(|(world, player, value)| ((world, player), value))
            .collect();
        state.player_suffix = snapshot
            .player_suffix
            .into_iter()
            .map(|(world, player, value)| ((world, player), value))
            .collect();
        state.group_prefix = snapshot
            .group_prefix
            .into_iter()
            .map(|(world, group, value)| ((world, group), value))
            .collect();
        state.group_suffix = snapshot
            .group_suffix
            .into_iter()
            .map(|(world, group, value)| ((world, group), value))
            .collect();
        state.player_int = snapshot
            .player_int
            .into_iter()
            .map(|(world, player, node, value)| ((world, player, node), value))
            .collect();
        state.group_int = snapshot
            .group_int
            .into_iter()
            .map(|(world, group, node, value)| ((world, group, node), value))
            .collect();
        state.player_double = snapshot
            .player_double
            .into_iter()
            .map(|(world, player, node, value)| ((world, player, node), value))
            .collect();
        state.group_double = snapshot
            .group_double
            .into_iter()
            .map(|(world, group, node, value)| ((world, group, node), value))
            .collect();
        state.player_bool = snapshot
            .player_bool
            .into_iter()
            .map(|(world, player, node, value)| ((world, player, node), value))
            .collect();
        state.group_bool = snapshot
            .group_bool
            .into_iter()
            .map(|(world, group, node, value)| ((world, group, node), value))
            .collect();
        state.player_string = snapshot
            .player_string
            .into_iter()
            .map(|(world, player, node, value)| ((world, player, node), value))
            .collect();
        state.group_string = snapshot
            .group_string
            .into_iter()
            .map(|(world, group, node, value)| ((world, group, node), value))
            .collect();
    }
}

impl Chat for MemoryChat {
    fn name(&self) -> &str {
        &self.name
    }

    fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    fn permission(&self) -> Option<&dyn Permission> {
        self.permission.as_deref()
    }

    fn get_player_prefix(&self, world: Option<&str>, player: &PlayerRef) -> Option<String> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .player_prefix
            .get(&(world.map(str::to_owned), player.uuid))
            .cloned()
    }

    fn set_player_prefix(&self, world: Option<&str>, player: &PlayerRef, prefix: &str) {
        {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state
                .player_prefix
                .insert((world.map(str::to_owned), player.uuid), prefix.to_owned());
        }
        self.notify_change();
    }

    fn get_player_suffix(&self, world: Option<&str>, player: &PlayerRef) -> Option<String> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .player_suffix
            .get(&(world.map(str::to_owned), player.uuid))
            .cloned()
    }

    fn set_player_suffix(&self, world: Option<&str>, player: &PlayerRef, suffix: &str) {
        {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state
                .player_suffix
                .insert((world.map(str::to_owned), player.uuid), suffix.to_owned());
        }
        self.notify_change();
    }

    fn get_group_prefix(&self, world: Option<&str>, group: &str) -> Option<String> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .group_prefix
            .get(&(world.map(str::to_owned), group.to_owned()))
            .cloned()
    }

    fn set_group_prefix(&self, world: Option<&str>, group: &str, prefix: &str) {
        {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state.group_prefix.insert(
                (world.map(str::to_owned), group.to_owned()),
                prefix.to_owned(),
            );
        }
        self.notify_change();
    }

    fn get_group_suffix(&self, world: Option<&str>, group: &str) -> Option<String> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .group_suffix
            .get(&(world.map(str::to_owned), group.to_owned()))
            .cloned()
    }

    fn set_group_suffix(&self, world: Option<&str>, group: &str, suffix: &str) {
        {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state.group_suffix.insert(
                (world.map(str::to_owned), group.to_owned()),
                suffix.to_owned(),
            );
        }
        self.notify_change();
    }

    fn get_player_info_integer(
        &self,
        world: Option<&str>,
        player: &PlayerRef,
        node: &str,
        default_value: i32,
    ) -> i32 {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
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
        {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state.player_int.insert(
                (world.map(str::to_owned), player.uuid, node.to_owned()),
                value,
            );
        }
        self.notify_change();
    }

    fn get_group_info_integer(
        &self,
        world: Option<&str>,
        group: &str,
        node: &str,
        default_value: i32,
    ) -> i32 {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .group_int
            .get(&(world.map(str::to_owned), group.to_owned(), node.to_owned()))
            .copied()
            .unwrap_or(default_value)
    }

    fn set_group_info_integer(&self, world: Option<&str>, group: &str, node: &str, value: i32) {
        {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state.group_int.insert(
                (world.map(str::to_owned), group.to_owned(), node.to_owned()),
                value,
            );
        }
        self.notify_change();
    }

    fn get_player_info_double(
        &self,
        world: Option<&str>,
        player: &PlayerRef,
        node: &str,
        default_value: f64,
    ) -> f64 {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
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
        {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state.player_double.insert(
                (world.map(str::to_owned), player.uuid, node.to_owned()),
                value,
            );
        }
        self.notify_change();
    }

    fn get_group_info_double(
        &self,
        world: Option<&str>,
        group: &str,
        node: &str,
        default_value: f64,
    ) -> f64 {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .group_double
            .get(&(world.map(str::to_owned), group.to_owned(), node.to_owned()))
            .copied()
            .unwrap_or(default_value)
    }

    fn set_group_info_double(&self, world: Option<&str>, group: &str, node: &str, value: f64) {
        {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state.group_double.insert(
                (world.map(str::to_owned), group.to_owned(), node.to_owned()),
                value,
            );
        }
        self.notify_change();
    }

    fn get_player_info_boolean(
        &self,
        world: Option<&str>,
        player: &PlayerRef,
        node: &str,
        default_value: bool,
    ) -> bool {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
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
        {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state.player_bool.insert(
                (world.map(str::to_owned), player.uuid, node.to_owned()),
                value,
            );
        }
        self.notify_change();
    }

    fn get_group_info_boolean(
        &self,
        world: Option<&str>,
        group: &str,
        node: &str,
        default_value: bool,
    ) -> bool {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .group_bool
            .get(&(world.map(str::to_owned), group.to_owned(), node.to_owned()))
            .copied()
            .unwrap_or(default_value)
    }

    fn set_group_info_boolean(&self, world: Option<&str>, group: &str, node: &str, value: bool) {
        {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state.group_bool.insert(
                (world.map(str::to_owned), group.to_owned(), node.to_owned()),
                value,
            );
        }
        self.notify_change();
    }

    fn get_player_info_string(
        &self,
        world: Option<&str>,
        player: &PlayerRef,
        node: &str,
        default_value: &str,
    ) -> String {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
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
        {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state.player_string.insert(
                (world.map(str::to_owned), player.uuid, node.to_owned()),
                value.to_owned(),
            );
        }
        self.notify_change();
    }

    fn get_group_info_string(
        &self,
        world: Option<&str>,
        group: &str,
        node: &str,
        default_value: &str,
    ) -> String {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .group_string
            .get(&(world.map(str::to_owned), group.to_owned(), node.to_owned()))
            .cloned()
            .unwrap_or_else(|| default_value.to_owned())
    }

    fn set_group_info_string(&self, world: Option<&str>, group: &str, node: &str, value: &str) {
        {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            state.group_string.insert(
                (world.map(str::to_owned), group.to_owned(), node.to_owned()),
                value.to_owned(),
            );
        }
        self.notify_change();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;

    use uuid::Uuid;

    use super::{MemoryChat, MemoryEconomy, MemoryPermission};
    use crate::chat::Chat;
    use crate::economy::{Economy, ResponseType};
    use crate::permission::Permission;
    use crate::types::PlayerRef;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn memory_providers_are_send_and_sync() {
        assert_send_sync::<MemoryEconomy>();
        assert_send_sync::<MemoryPermission>();
        assert_send_sync::<MemoryChat>();
    }

    #[test]
    fn memory_economy_accounts_worlds_and_negative_rejection() {
        let eco = MemoryEconomy::new();
        let alice = PlayerRef::new(Uuid::from_u128(1), "Alice");

        assert!(eco.is_enabled());
        assert_eq!(eco.name(), "MemoryEconomy");
        assert!(eco.has_bank_support());
        assert_eq!(eco.fractional_digits(), 2);
        assert_eq!(eco.currency_name_singular(), "Dollar");
        assert_eq!(eco.currency_name_plural(), "Dollars");
        assert_eq!(eco.format(1.0), "1.00 Dollar");
        assert_eq!(eco.format(25.5), "25.50 Dollars");

        assert!(!eco.has_account(&alice, None));
        assert_eq!(eco.get_balance(&alice, None), 0.0);
        assert_eq!(
            eco.deposit_player(&alice, None, 10.0).response_type,
            ResponseType::Failure
        );

        assert!(eco.create_player_account(&alice, None));
        assert!(!eco.create_player_account(&alice, None));
        assert!(eco.has_account(&alice, None));
        assert!(!eco.has_account(&alice, Some("nether")));

        assert!(eco.create_player_account(&alice, Some("nether")));
        assert_eq!(
            eco.deposit_player(&alice, None, 100.0).into_result(),
            Ok(100.0)
        );
        assert_eq!(
            eco.deposit_player(&alice, Some("nether"), 40.0)
                .into_result(),
            Ok(40.0)
        );
        assert_eq!(eco.get_balance(&alice, None), 100.0);
        assert_eq!(eco.get_balance(&alice, Some("nether")), 40.0);

        assert!(eco.has(&alice, None, 100.0));
        assert!(!eco.has(&alice, None, 100.01));

        assert_eq!(
            eco.withdraw_player(&alice, None, 35.0).into_result(),
            Ok(65.0)
        );
        assert_eq!(
            eco.withdraw_player(&alice, None, 70.0).response_type,
            ResponseType::Failure
        );
        assert_eq!(eco.get_balance(&alice, None), 65.0);

        assert_eq!(
            eco.deposit_player(&alice, None, -5.0).response_type,
            ResponseType::Failure
        );
        assert_eq!(
            eco.withdraw_player(&alice, None, -5.0).response_type,
            ResponseType::Failure
        );
        assert_eq!(
            eco.deposit_player(&alice, None, f64::NAN).response_type,
            ResponseType::Failure
        );
        assert_eq!(
            eco.withdraw_player(&alice, None, f64::INFINITY)
                .response_type,
            ResponseType::Failure
        );

        eco.set_enabled(false);
        assert!(!eco.is_enabled());
    }

    #[test]
    fn memory_economy_banks_and_concurrency() {
        let eco = Arc::new(MemoryEconomy::with_currency("Coin", "Coins"));
        let owner = PlayerRef::new(Uuid::from_u128(10), "Owner");
        let member = PlayerRef::new(Uuid::from_u128(11), "Member");
        let outsider = PlayerRef::new(Uuid::from_u128(12), "Outsider");

        assert!(eco.create_bank("guild", &owner).transaction_success());
        assert!(!eco.create_bank("guild", &owner).transaction_success());
        assert!(eco.create_bank("alpha", &owner).transaction_success());
        assert_eq!(
            eco.get_banks(),
            vec!["alpha".to_owned(), "guild".to_owned()]
        );

        assert!(eco.is_bank_owner("guild", &owner).transaction_success());
        assert!(!eco.is_bank_owner("guild", &member).transaction_success());
        assert!(eco.is_bank_member("guild", &owner).transaction_success());
        assert!(!eco.is_bank_member("guild", &member).transaction_success());

        assert!(eco.add_bank_member("guild", &member));
        assert!(eco.is_bank_member("guild", &member).transaction_success());
        assert!(!eco.is_bank_member("guild", &outsider).transaction_success());

        assert_eq!(eco.bank_deposit("guild", 500.0).into_result(), Ok(500.0));
        assert!(eco.bank_has("guild", 500.0).transaction_success());
        assert!(!eco.bank_has("guild", 500.01).transaction_success());
        assert_eq!(eco.bank_withdraw("guild", 125.0).into_result(), Ok(375.0));
        assert_eq!(eco.bank_balance("guild").into_result(), Ok(375.0));
        assert!(!eco.bank_deposit("guild", -10.0).transaction_success());
        assert!(!eco.bank_withdraw("guild", -10.0).transaction_success());

        let mut handles = Vec::new();
        for _ in 0..8 {
            let eco_ref = Arc::clone(&eco);
            handles.push(thread::spawn(move || {
                for _ in 0..50 {
                    assert!(eco_ref.bank_deposit("guild", 1.0).transaction_success());
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(eco.bank_balance("guild").into_result(), Ok(775.0));

        assert_eq!(eco.delete_bank("guild").into_result(), Ok(775.0));
        assert!(!eco.bank_balance("guild").transaction_success());
    }

    #[test]
    fn memory_permission_persistent_transient_and_groups() {
        let perm = MemoryPermission::new();
        let player = PlayerRef::new(Uuid::from_u128(20), "Steve");

        assert!(perm.is_enabled());
        assert_eq!(perm.name(), "MemoryPermission");
        assert!(perm.has_super_perms_compat());
        assert!(perm.has_group_support());

        assert!(perm.player_add(None, &player, "sunrise.build"));
        assert!(!perm.player_add(None, &player, "sunrise.build"));
        assert!(perm.player_has(None, &player, "sunrise.build"));
        assert!(!perm.player_has(Some("nether"), &player, "sunrise.build"));
        assert!(perm.player_remove(None, &player, "sunrise.build"));
        assert!(!perm.player_has(None, &player, "sunrise.build"));

        assert!(perm.player_add_transient(Some("world"), &player, "sunrise.fly"));
        assert!(perm.player_has(Some("world"), &player, "sunrise.fly"));
        assert!(perm.player_remove_transient(Some("world"), &player, "sunrise.fly"));
        assert!(!perm.player_has(Some("world"), &player, "sunrise.fly"));

        assert!(perm.group_add(None, "admin", "sunrise.ban"));
        assert!(perm.group_has(None, "admin", "sunrise.ban"));
        assert!(!perm.player_has(None, &player, "sunrise.ban"));

        assert!(perm.player_add_group(None, &player, "admin"));
        assert!(!perm.player_add_group(None, &player, "admin"));
        assert!(perm.player_add_group(None, &player, "builder"));
        assert!(perm.player_in_group(None, &player, "admin"));
        assert!(perm.player_has(None, &player, "sunrise.ban"));
        assert_eq!(
            perm.get_player_groups(None, &player),
            vec!["admin".to_owned(), "builder".to_owned()]
        );
        assert_eq!(
            perm.get_primary_group(None, &player),
            Some("admin".to_owned())
        );
        assert_eq!(
            perm.get_groups(),
            vec!["admin".to_owned(), "builder".to_owned()]
        );

        assert!(perm.player_remove_group(None, &player, "admin"));
        assert!(!perm.player_has(None, &player, "sunrise.ban"));
        assert_eq!(
            perm.get_primary_group(None, &player),
            Some("builder".to_owned())
        );

        assert!(perm.group_remove(None, "admin", "sunrise.ban"));
        assert!(!perm.group_has(None, "admin", "sunrise.ban"));

        perm.set_enabled(false);
        assert!(!perm.is_enabled());
    }

    #[test]
    fn memory_chat_prefixes_info_nodes_and_permission_delegation() {
        let perm = Arc::new(MemoryPermission::new());
        let player = PlayerRef::new(Uuid::from_u128(30), "Alex");
        perm.player_add_group(Some("world"), &player, "vip");
        perm.player_add_group(Some("world"), &player, "default");

        let chat_no_perm = MemoryChat::new();
        assert!(chat_no_perm.permission().is_none());
        assert!(!chat_no_perm.player_in_group(Some("world"), &player, "vip"));
        assert!(
            chat_no_perm
                .get_player_groups(Some("world"), &player)
                .is_empty()
        );
        assert_eq!(chat_no_perm.get_primary_group(Some("world"), &player), None);
        assert!(chat_no_perm.get_groups().is_empty());

        let chat = MemoryChat::with_permission(perm);
        assert!(chat.is_enabled());
        assert_eq!(chat.name(), "MemoryChat");
        assert!(chat.permission().is_some());
        assert!(chat.player_in_group(Some("world"), &player, "vip"));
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
            vec!["default".to_owned(), "vip".to_owned()]
        );

        chat.set_player_prefix(None, &player, "[VIP] ");
        chat.set_player_suffix(Some("nether"), &player, " *");
        assert_eq!(
            chat.get_player_prefix(None, &player).as_deref(),
            Some("[VIP] ")
        );
        assert_eq!(chat.get_player_prefix(Some("nether"), &player), None);
        assert_eq!(
            chat.get_player_suffix(Some("nether"), &player).as_deref(),
            Some(" *")
        );

        chat.set_group_prefix(None, "vip", "[G-VIP] ");
        chat.set_group_suffix(None, "vip", " +");
        assert_eq!(
            chat.get_group_prefix(None, "vip").as_deref(),
            Some("[G-VIP] ")
        );
        assert_eq!(chat.get_group_suffix(None, "vip").as_deref(), Some(" +"));

        assert_eq!(chat.get_player_info_integer(None, &player, "rank", 5), 5);
        chat.set_player_info_integer(None, &player, "rank", 10);
        assert_eq!(chat.get_player_info_integer(None, &player, "rank", 5), 10);

        assert_eq!(chat.get_group_info_integer(None, "vip", "weight", 1), 1);
        chat.set_group_info_integer(None, "vip", "weight", 99);
        assert_eq!(chat.get_group_info_integer(None, "vip", "weight", 1), 99);

        assert_eq!(chat.get_player_info_double(None, &player, "mult", 1.0), 1.0);
        chat.set_player_info_double(None, &player, "mult", 2.5);
        assert_eq!(chat.get_player_info_double(None, &player, "mult", 1.0), 2.5);

        assert_eq!(chat.get_group_info_double(None, "vip", "bonus", 0.25), 0.25);
        chat.set_group_info_double(None, "vip", "bonus", 1.5);
        assert_eq!(chat.get_group_info_double(None, "vip", "bonus", 0.25), 1.5);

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
        chat.set_player_info_string(None, &player, "title", "Legend");
        assert_eq!(
            chat.get_player_info_string(None, &player, "title", "none"),
            "Legend"
        );

        assert_eq!(chat.get_group_info_string(None, "vip", "badge", ""), "");
        chat.set_group_info_string(None, "vip", "badge", "gold");
        assert_eq!(chat.get_group_info_string(None, "vip", "badge", ""), "gold");

        chat.set_enabled(false);
        assert!(!chat.is_enabled());
    }
}
