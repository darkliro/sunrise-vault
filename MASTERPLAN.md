# `sunrise-vault` Implementation Masterplan

## 1. Target Crate Layout

```text
sunrise-vault/
├── Cargo.toml
├── PARITY_AUDIT.md
├── MASTERPLAN.md
└── src/
    ├── lib.rs          # Crate root, module exports, prelude
    ├── types.rs        # PlayerRef, ServicePriority
    ├── economy.rs      # Economy trait, EconomyResponse, ResponseType
    ├── permission.rs   # Permission trait
    ├── chat.rs         # Chat trait
    ├── registry.rs     # VaultRegistry, RegisteredProvider<T>
    └── memory.rs       # In-memory reference providers (MemoryEconomy, MemoryPermission, MemoryChat)
```

### `Cargo.toml` Specification
- `name = "sunrise-vault"`
- `version = "0.1.0"`
- `edition = "2024"`
- `rust-version = "1.95"`
- `license = "PolyForm-Shield-1.0.0"`
- `description = "A lightweight VaultAPI-parity service registry and trait suite (Economy, Permission, Chat) for Sunrise servers"`
- Dependencies (minimal, zero heavy engine deps):
  - `serde = { version = "1", features = ["derive"] }`
  - `uuid = { version = "1", features = ["serde"] }`

---

## 2. Core Trait & Type Contracts

### `src/types.rs`
```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayerRef {
    pub uuid: Uuid,
    pub name: Option<String>,
}

impl PlayerRef {
    pub fn new(uuid: Uuid, name: impl Into<String>) -> Self;
    pub fn by_uuid(uuid: Uuid) -> Self;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ServicePriority {
    Lowest = 0,
    Low = 1,
    #[default]
    Normal = 2,
    High = 3,
    Highest = 4,
}
```

### `src/economy.rs`
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ResponseType {
    Success = 1,
    Failure = 2,
    NotImplemented = 3,
}

impl ResponseType {
    pub const fn id(self) -> u8 { self as u8 }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EconomyResponse {
    pub amount: f64,
    pub balance: f64,
    pub response_type: ResponseType,
    pub error_message: Option<String>,
}

impl EconomyResponse {
    pub fn success(amount: f64, balance: f64) -> Self;
    pub fn failure(amount: f64, balance: f64, error_message: impl Into<String>) -> Self;
    pub fn not_implemented() -> Self;
    pub fn transaction_success(&self) -> bool;
    pub fn into_result(self) -> Result<f64, String>;
}

pub trait Economy: Send + Sync {
    fn is_enabled(&self) -> bool;
    fn name(&self) -> &str;
    fn has_bank_support(&self) -> bool { false }
    fn fractional_digits(&self) -> i32 { -1 }
    fn format(&self, amount: f64) -> String;
    fn currency_name_plural(&self) -> &str { "" }
    fn currency_name_singular(&self) -> &str { "" }

    fn has_account(&self, player: &PlayerRef, world: Option<&str>) -> bool;
    fn create_player_account(&self, player: &PlayerRef, world: Option<&str>) -> bool;
    fn get_balance(&self, player: &PlayerRef, world: Option<&str>) -> f64;
    fn has(&self, player: &PlayerRef, world: Option<&str>, amount: f64) -> bool {
        self.get_balance(player, world) >= amount
    }
    fn withdraw_player(&self, player: &PlayerRef, world: Option<&str>, amount: f64) -> EconomyResponse;
    fn deposit_player(&self, player: &PlayerRef, world: Option<&str>, amount: f64) -> EconomyResponse;

    fn create_bank(&self, _name: &str, _player: &PlayerRef) -> EconomyResponse { EconomyResponse::not_implemented() }
    fn delete_bank(&self, _name: &str) -> EconomyResponse { EconomyResponse::not_implemented() }
    fn bank_balance(&self, _name: &str) -> EconomyResponse { EconomyResponse::not_implemented() }
    fn bank_has(&self, _name: &str, _amount: f64) -> EconomyResponse { EconomyResponse::not_implemented() }
    fn bank_withdraw(&self, _name: &str, _amount: f64) -> EconomyResponse { EconomyResponse::not_implemented() }
    fn bank_deposit(&self, _name: &str, _amount: f64) -> EconomyResponse { EconomyResponse::not_implemented() }
    fn is_bank_owner(&self, _name: &str, _player: &PlayerRef) -> EconomyResponse { EconomyResponse::not_implemented() }
    fn is_bank_member(&self, _name: &str, _player: &PlayerRef) -> EconomyResponse { EconomyResponse::not_implemented() }
    fn get_banks(&self) -> Vec<String> { Vec::new() }
}
```

### `src/permission.rs`
```rust
pub trait Permission: Send + Sync {
    fn name(&self) -> &str;
    fn is_enabled(&self) -> bool;
    fn has_super_perms_compat(&self) -> bool { false }
    fn has_group_support(&self) -> bool { false }

    fn player_has(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool;
    fn player_add(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool;
    fn player_remove(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool;
    fn player_add_transient(&self, _world: Option<&str>, _player: &PlayerRef, _permission: &str) -> bool { false }
    fn player_remove_transient(&self, _world: Option<&str>, _player: &PlayerRef, _permission: &str) -> bool { false }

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
```

### `src/chat.rs`
```rust
pub trait Chat: Send + Sync {
    fn name(&self) -> &str;
    fn is_enabled(&self) -> bool;
    fn permission(&self) -> Option<&dyn Permission> { None }

    fn get_player_prefix(&self, world: Option<&str>, player: &PlayerRef) -> Option<String>;
    fn set_player_prefix(&self, world: Option<&str>, player: &PlayerRef, prefix: &str);
    fn get_player_suffix(&self, world: Option<&str>, player: &PlayerRef) -> Option<String>;
    fn set_player_suffix(&self, world: Option<&str>, player: &PlayerRef, suffix: &str);

    fn get_group_prefix(&self, world: Option<&str>, group: &str) -> Option<String>;
    fn set_group_prefix(&self, world: Option<&str>, group: &str, prefix: &str);
    fn get_group_suffix(&self, world: Option<&str>, group: &str) -> Option<String>;
    fn set_group_suffix(&self, world: Option<&str>, group: &str, suffix: &str);

    fn get_player_info_integer(&self, world: Option<&str>, player: &PlayerRef, node: &str, default_value: i32) -> i32;
    fn set_player_info_integer(&self, world: Option<&str>, player: &PlayerRef, node: &str, value: i32);
    fn get_group_info_integer(&self, world: Option<&str>, group: &str, node: &str, default_value: i32) -> i32;
    fn set_group_info_integer(&self, world: Option<&str>, group: &str, node: &str, value: i32);

    fn get_player_info_double(&self, world: Option<&str>, player: &PlayerRef, node: &str, default_value: f64) -> f64;
    fn set_player_info_double(&self, world: Option<&str>, player: &PlayerRef, node: &str, value: f64);
    fn get_group_info_double(&self, world: Option<&str>, group: &str, node: &str, default_value: f64) -> f64;
    fn set_group_info_double(&self, world: Option<&str>, group: &str, node: &str, value: f64);

    fn get_player_info_boolean(&self, world: Option<&str>, player: &PlayerRef, node: &str, default_value: bool) -> bool;
    fn set_player_info_boolean(&self, world: Option<&str>, player: &PlayerRef, node: &str, value: bool);
    fn get_group_info_boolean(&self, world: Option<&str>, group: &str, node: &str, default_value: bool) -> bool;
    fn set_group_info_boolean(&self, world: Option<&str>, group: &str, node: &str, value: bool);

    fn get_player_info_string(&self, world: Option<&str>, player: &PlayerRef, node: &str, default_value: &str) -> String;
    fn set_player_info_string(&self, world: Option<&str>, player: &PlayerRef, node: &str, value: &str);
    fn get_group_info_string(&self, world: Option<&str>, group: &str, node: &str, default_value: &str) -> String;
    fn set_group_info_string(&self, world: Option<&str>, group: &str, node: &str, value: &str);

    // Group delegation helpers (defaulting through self.permission())
    fn player_in_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool;
    fn get_player_groups(&self, world: Option<&str>, player: &PlayerRef) -> Vec<String>;
    fn get_primary_group(&self, world: Option<&str>, player: &PlayerRef) -> Option<String>;
    fn get_groups(&self) -> Vec<String>;
}
```

### `src/registry.rs`
```rust
#[derive(Clone)]
pub struct RegisteredProvider<T: ?Sized> {
    pub plugin: String,
    pub priority: ServicePriority,
    pub provider: Arc<T>,
}

#[derive(Default)]
pub struct VaultRegistry { /* RwLock<RegistryState> */ }

impl VaultRegistry {
    pub fn new() -> Self;

    pub fn register_economy(&self, plugin: impl Into<String>, priority: ServicePriority, provider: Arc<dyn Economy>);
    pub fn unregister_economy(&self, plugin: &str) -> usize;
    pub fn economy(&self) -> Option<Arc<dyn Economy>>;
    pub fn economy_providers(&self) -> Vec<RegisteredProvider<dyn Economy>>;

    pub fn register_permission(&self, plugin: impl Into<String>, priority: ServicePriority, provider: Arc<dyn Permission>);
    pub fn unregister_permission(&self, plugin: &str) -> usize;
    pub fn permission(&self) -> Option<Arc<dyn Permission>>;
    pub fn permission_providers(&self) -> Vec<RegisteredProvider<dyn Permission>>;

    pub fn register_chat(&self, plugin: impl Into<String>, priority: ServicePriority, provider: Arc<dyn Chat>);
    pub fn unregister_chat(&self, plugin: &str) -> usize;
    pub fn chat(&self) -> Option<Arc<dyn Chat>>;
    pub fn chat_providers(&self) -> Vec<RegisteredProvider<dyn Chat>>;

    pub fn unregister_all_for_plugin(&self, plugin: &str) -> usize;
}
```
Resolution rule: `economy()`, `permission()`, and `chat()` return the highest-`ServicePriority` provider where `is_enabled() == true`; on equal priority, the most recently registered provider wins.

---

## 3. Parallel Implementation Slices (Disjoint File Ownership)

### Wave 0 (Seam — serial, tiny)
| Slice | Kind | Owned Files | Scope | Verification |
|---|---|---|---|---|
| **S0: Crate Seam & Core Types** | `mechanical` | `Cargo.toml`, `src/lib.rs`, `src/types.rs` | Create `Cargo.toml` (`serde` + `uuid`), `src/types.rs` (`PlayerRef`, `ServicePriority`), and `src/lib.rs` declaring modules and re-exports (initially `types`, then uncomment/wire modules as waves land, or stub empty module files if desired). | `CARGO_TARGET_DIR=/srv/build/t3-target/vault cargo check` |

### Wave 1 (Core Traits — 3 parallel lanes)
| Slice | Kind | Owned Files | Scope | Verification |
|---|---|---|---|---|
| **S1: Economy Trait & Response** | `judgment` | `src/economy.rs` | Implement `ResponseType`, `EconomyResponse` (constructors, `transaction_success`, `into_result`, serde tests), and `Economy` trait with default bank methods + unit tests. | `CARGO_TARGET_DIR=/srv/build/t3-target/vault cargo test economy` |
| **S2: Permission Trait** | `judgment` | `src/permission.rs` | Implement `Permission` trait (player/group/world/transient permissions & group membership) + trait-object safety and default-method unit tests. | `CARGO_TARGET_DIR=/srv/build/t3-target/vault cargo test permission` |
| **S3: Chat Trait** | `judgment` | `src/chat.rs` | Implement `Chat` trait (prefix/suffix, 4 typed info-node families for player & group, `permission()` delegation helpers) + unit tests. | `CARGO_TARGET_DIR=/srv/build/t3-target/vault cargo test chat` |

### Wave 2 (Registry & Reference Providers — 2 parallel lanes)
| Slice | Kind | Owned Files | Scope | Verification |
|---|---|---|---|---|
| **S4: Service Registry** | `judgment` | `src/registry.rs` | Implement thread-safe `VaultRegistry` and `RegisteredProvider<T>` with priority ordering, enabled-provider filtering, tie-breaking, and plugin unregistration + concurrency & priority unit tests. | `CARGO_TARGET_DIR=/srv/build/t3-target/vault cargo test registry` |
| **S5: In-Memory Reference Providers** | `judgment` | `src/memory.rs` | Implement thread-safe `MemoryEconomy` (accounts, world-scoped balances, banks, negative-amount rejection), `MemoryPermission` (persistent + transient nodes, groups, primary group), and `MemoryChat` (prefixes/suffixes, typed info nodes, optional `Arc<dyn Permission>` delegation) + comprehensive unit tests. | `CARGO_TARGET_DIR=/srv/build/t3-target/vault cargo test memory` |

### Final Verification
```bash
CARGO_TARGET_DIR=/srv/build/t3-target/vault cargo test
CARGO_TARGET_DIR=/srv/build/t3-target/vault cargo clippy --all-targets -- -D warnings
```
