# MilkBowl/VaultAPI Parity Audit for `sunrise-vault`

- **Upstream Oracle**: `MilkBowl/VaultAPI` (`/tmp/upstream-vault-api`, 5 Java source files under `net.milkbowl.vault`)
- **Target Crate**: `sunrise-vault` (`/home/dark/projets/sunrise-vault`)
- **Design Goal**: 100% behavioral and API-surface parity with VaultAPI 1.7, adapted to idiomatic, thread-safe, zero-heavy-dependency Rust (`serde` + `uuid` only).

---

## 1. Cross-Cutting Rust Adaptations

| VaultAPI (Java / Bukkit) | `sunrise-vault` (Rust) | Rationale |
|---|---|---|
| `org.bukkit.OfflinePlayer` / `Player` | `PlayerRef { pub uuid: Uuid, pub name: Option<String> }` | Decouples `sunrise-vault` from heavy server/world crates; UUID is primary identity (VaultAPI 1.4+), optional name supports legacy lookups and display. |
| `String playerName` (`@Deprecated` since 1.4) | Omitted from core traits; callers pass `&PlayerRef` | Eliminates 50+ deprecated string-overload duplicates while preserving full functionality. |
| `org.bukkit.World` overloads (`World world`) | Unified into `world: Option<&str>` | `None` = global scope, `Some("world")` = world-scoped. Eliminates `World` vs `String` overload duplication and avoids coupling to `sunrise-world`. |
| `CommandSender` overloads | Omitted from `Permission` trait | Server/command layer resolves `CommandSender` to `PlayerRef` or console (always-allow) before calling `Permission`. |
| `String[]` / `List<String>` | `Vec<String>` | Idiomatic owned collection return in Rust. |
| `double` | `f64` | Exact 64-bit IEEE-754 parity with Java `double`. |
| `int` | `i32` | Exact 32-bit signed integer parity with Java `int`. |
| `null` error message / prefix / group | `Option<String>` | Eliminates null-pointer ambiguity. |
| `org.bukkit.plugin.ServicesManager` | `VaultRegistry` + `ServicePriority` + `Arc<dyn Trait + Send + Sync>` | First-class, thread-safe provider registry built into `sunrise-vault` so Sunrise plugins do not need Bukkit's service manager. |

---

## 2. `EconomyResponse` (`economy/EconomyResponse.java`)

| Upstream Member | Parity Status | Rust Representation | Notes |
|---|---|---|---|
| `ResponseType.SUCCESS(1)` | 1:1 | `ResponseType::Success` (`id() -> 1`) | `#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]` |
| `ResponseType.FAILURE(2)` | 1:1 | `ResponseType::Failure` (`id() -> 2`) | |
| `ResponseType.NOT_IMPLEMENTED(3)` | 1:1 | `ResponseType::NotImplemented` (`id() -> 3`) | |
| `double amount` | 1:1 | `pub amount: f64` | Amount modified by the operation |
| `double balance` | 1:1 | `pub balance: f64` | Resulting account balance |
| `ResponseType type` | 1:1 | `pub response_type: ResponseType` | Renamed from `type` (Rust keyword) |
| `String errorMessage` | Adapted | `pub error_message: Option<String>` | `None` on success, `Some(msg)` on failure |
| `boolean transactionSuccess()` | 1:1 | `pub fn transaction_success(&self) -> bool` | Returns `self.response_type == ResponseType::Success` |
| *(Rust convenience)* | Addition | `EconomyResponse::success`, `failure`, `not_implemented`, `into_result` | Ergonomic constructors + `Result<f64, String>` bridge |

---

## 3. `Economy` & `AbstractEconomy` (`economy/Economy.java`, `AbstractEconomy.java`)

`AbstractEconomy` in upstream only exists to bridge `OfflinePlayer` overloads to deprecated `String playerName` methods. Because `sunrise-vault` uses `&PlayerRef` natively, `AbstractEconomy` is unnecessary; default bank methods live directly on the `Economy` trait.

| Upstream Method(s) | Parity Status | Rust Method on `Economy` | Notes |
|---|---|---|---|
| `isEnabled()` | 1:1 | `fn is_enabled(&self) -> bool` | |
| `getName()` | 1:1 | `fn name(&self) -> &str` | |
| `hasBankSupport()` | 1:1 | `fn has_bank_support(&self) -> bool` | Default `false` |
| `fractionalDigits()` | 1:1 | `fn fractional_digits(&self) -> i32` | `-1` = no rounding |
| `format(double)` | 1:1 | `fn format(&self, amount: f64) -> String` | |
| `currencyNamePlural()` | 1:1 | `fn currency_name_plural(&self) -> &str` | Empty string if unsupported |
| `currencyNameSingular()` | 1:1 | `fn currency_name_singular(&self) -> &str` | Empty string if unsupported |
| `hasAccount(OfflinePlayer)` + `hasAccount(OfflinePlayer, String)` | 1:1 (unified) | `fn has_account(&self, player: &PlayerRef, world: Option<&str>) -> bool` | Deprecated `String` overloads omitted |
| `getBalance(OfflinePlayer)` + `getBalance(OfflinePlayer, String)` | 1:1 (unified) | `fn get_balance(&self, player: &PlayerRef, world: Option<&str>) -> f64` | Deprecated `String` overloads omitted |
| `has(OfflinePlayer, double)` + `has(OfflinePlayer, String, double)` | 1:1 (unified) | `fn has(&self, player: &PlayerRef, world: Option<&str>, amount: f64) -> bool` | Default: `self.get_balance(player, world) >= amount` |
| `withdrawPlayer(OfflinePlayer, double)` + world variant | 1:1 (unified) | `fn withdraw_player(&self, player: &PlayerRef, world: Option<&str>, amount: f64) -> EconomyResponse` | Reject negative amounts |
| `depositPlayer(OfflinePlayer, double)` + world variant | 1:1 (unified) | `fn deposit_player(&self, player: &PlayerRef, world: Option<&str>, amount: f64) -> EconomyResponse` | Reject negative amounts |
| `createPlayerAccount(OfflinePlayer)` + world variant | 1:1 (unified) | `fn create_player_account(&self, player: &PlayerRef, world: Option<&str>) -> bool` | Deprecated `String` overloads omitted |
| `createBank(String, OfflinePlayer)` | 1:1 | `fn create_bank(&self, name: &str, player: &PlayerRef) -> EconomyResponse` | Default: `NotImplemented` |
| `deleteBank(String)` | 1:1 | `fn delete_bank(&self, name: &str) -> EconomyResponse` | Default: `NotImplemented` |
| `bankBalance(String)` | 1:1 | `fn bank_balance(&self, name: &str) -> EconomyResponse` | Default: `NotImplemented` |
| `bankHas(String, double)` | 1:1 | `fn bank_has(&self, name: &str, amount: f64) -> EconomyResponse` | Default: `NotImplemented` |
| `bankWithdraw(String, double)` | 1:1 | `fn bank_withdraw(&self, name: &str, amount: f64) -> EconomyResponse` | Default: `NotImplemented` |
| `bankDeposit(String, double)` | 1:1 | `fn bank_deposit(&self, name: &str, amount: f64) -> EconomyResponse` | Default: `NotImplemented` |
| `isBankOwner(String, OfflinePlayer)` | 1:1 | `fn is_bank_owner(&self, name: &str, player: &PlayerRef) -> EconomyResponse` | Default: `NotImplemented` |
| `isBankMember(String, OfflinePlayer)` | 1:1 | `fn is_bank_member(&self, name: &str, player: &PlayerRef) -> EconomyResponse` | Default: `NotImplemented` |
| `getBanks()` | 1:1 | `fn get_banks(&self) -> Vec<String>` | Default: `Vec::new()` |

---

## 4. `Permission` (`permission/Permission.java`)

Upstream `Permission` has 72 methods, the vast majority being `String`/`World`/`Player`/`OfflinePlayer` overloads of 18 core operations. Transient permissions in upstream attach to Bukkit `PermissionAttachment` (non-persistent, session-scoped); in `sunrise-vault` they are explicit trait methods with default `false` (unsupported) so providers that support transient nodes can implement them cleanly.

| Upstream Operation | Parity Status | Rust Method on `Permission` | Notes |
|---|---|---|---|
| `getName()` | 1:1 | `fn name(&self) -> &str` | |
| `isEnabled()` | 1:1 | `fn is_enabled(&self) -> bool` | |
| `hasSuperPermsCompat()` | 1:1 | `fn has_super_perms_compat(&self) -> bool` | |
| `hasGroupSupport()` | 1:1 | `fn has_group_support(&self) -> bool` | |
| `playerHas` / `has` | 1:1 (unified) | `fn player_has(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool` | `has(...)` aliases collapsed |
| `playerAdd` | 1:1 (unified) | `fn player_add(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool` | Persistent node |
| `playerRemove` | 1:1 (unified) | `fn player_remove(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool` | Persistent node |
| `playerAddTransient` | 1:1 (unified) | `fn player_add_transient(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool` | Session-only; default `false` |
| `playerRemoveTransient` | 1:1 (unified) | `fn player_remove_transient(&self, world: Option<&str>, player: &PlayerRef, permission: &str) -> bool` | Session-only; default `false` |
| `groupHas` | 1:1 (unified) | `fn group_has(&self, world: Option<&str>, group: &str, permission: &str) -> bool` | |
| `groupAdd` | 1:1 (unified) | `fn group_add(&self, world: Option<&str>, group: &str, permission: &str) -> bool` | |
| `groupRemove` | 1:1 (unified) | `fn group_remove(&self, world: Option<&str>, group: &str, permission: &str) -> bool` | |
| `playerInGroup` | 1:1 (unified) | `fn player_in_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool` | |
| `playerAddGroup` | 1:1 (unified) | `fn player_add_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool` | |
| `playerRemoveGroup` | 1:1 (unified) | `fn player_remove_group(&self, world: Option<&str>, player: &PlayerRef, group: &str) -> bool` | |
| `getPlayerGroups` | 1:1 (unified) | `fn get_player_groups(&self, world: Option<&str>, player: &PlayerRef) -> Vec<String>` | |
| `getPrimaryGroup` | 1:1 (unified) | `fn get_primary_group(&self, world: Option<&str>, player: &PlayerRef) -> Option<String>` | `None` if no primary group |
| `getGroups` | 1:1 | `fn get_groups(&self) -> Vec<String>` | All known groups |

---

## 5. `Chat` (`chat/Chat.java`)

Upstream `Chat` has 104 methods: prefix/suffix for player & group, 4 typed info-node families (`Integer`, `Double`, `Boolean`, `String`) for player & group, plus 4 group-query methods delegated to an internal `Permission` reference.

| Upstream Operation | Parity Status | Rust Method on `Chat` | Notes |
|---|---|---|---|
| `getName()` | 1:1 | `fn name(&self) -> &str` | |
| `isEnabled()` | 1:1 | `fn is_enabled(&self) -> bool` | |
| `getPlayerPrefix` / `setPlayerPrefix` | 1:1 (unified) | `fn get_player_prefix(&self, world: Option<&str>, player: &PlayerRef) -> Option<String>` / `fn set_player_prefix(&self, world: Option<&str>, player: &PlayerRef, prefix: &str)` | |
| `getPlayerSuffix` / `setPlayerSuffix` | 1:1 (unified) | `fn get_player_suffix(&self, world: Option<&str>, player: &PlayerRef) -> Option<String>` / `fn set_player_suffix(&self, world: Option<&str>, player: &PlayerRef, suffix: &str)` | |
| `getGroupPrefix` / `setGroupPrefix` | 1:1 (unified) | `fn get_group_prefix(&self, world: Option<&str>, group: &str) -> Option<String>` / `fn set_group_prefix(&self, world: Option<&str>, group: &str, prefix: &str)` | |
| `getGroupSuffix` / `setGroupSuffix` | 1:1 (unified) | `fn get_group_suffix(&self, world: Option<&str>, group: &str) -> Option<String>` / `fn set_group_suffix(&self, world: Option<&str>, group: &str, suffix: &str)` | |
| `getPlayerInfoInteger` / `setPlayerInfoInteger` | 1:1 (unified) | `fn get_player_info_integer(&self, world: Option<&str>, player: &PlayerRef, node: &str, default_value: i32) -> i32` / `set_player_info_integer` | |
| `getGroupInfoInteger` / `setGroupInfoInteger` | 1:1 (unified) | `fn get_group_info_integer(&self, world: Option<&str>, group: &str, node: &str, default_value: i32) -> i32` / `set_group_info_integer` | |
| `getPlayerInfoDouble` / `setPlayerInfoDouble` | 1:1 (unified) | `fn get_player_info_double(&self, world: Option<&str>, player: &PlayerRef, node: &str, default_value: f64) -> f64` / `set_player_info_double` | |
| `getGroupInfoDouble` / `setGroupInfoDouble` | 1:1 (unified) | `fn get_group_info_double(&self, world: Option<&str>, group: &str, node: &str, default_value: f64) -> f64` / `set_group_info_double` | |
| `getPlayerInfoBoolean` / `setPlayerInfoBoolean` | 1:1 (unified) | `fn get_player_info_boolean(&self, world: Option<&str>, player: &PlayerRef, node: &str, default_value: bool) -> bool` / `set_player_info_boolean` | |
| `getGroupInfoBoolean` / `setGroupInfoBoolean` | 1:1 (unified) | `fn get_group_info_boolean(&self, world: Option<&str>, group: &str, node: &str, default_value: bool) -> bool` / `set_group_info_boolean` | |
| `getPlayerInfoString` / `setPlayerInfoString` | 1:1 (unified) | `fn get_player_info_string(&self, world: Option<&str>, player: &PlayerRef, node: &str, default_value: &str) -> String` / `set_player_info_string` | |
| `getGroupInfoString` / `setGroupInfoString` | 1:1 (unified) | `fn get_group_info_string(&self, world: Option<&str>, group: &str, node: &str, default_value: &str) -> String` / `set_group_info_string` | |
| `playerInGroup`, `getPlayerGroups`, `getPrimaryGroup`, `getGroups` | Adapted | Default methods on `Chat` delegating to `fn permission(&self) -> Option<&dyn Permission>` | Matches `Chat(Permission perms)` without forcing a mandatory `Permission` field |

---

## 6. Provider Registration & Service Priority (`ServicesManager` Equivalent)

Vault itself relies on Bukkit's `org.bukkit.plugin.ServicesManager` (`ServicePriority`: `Lowest`, `Low`, `Normal`, `High`, `Highest`). `sunrise-vault` provides a self-contained, thread-safe `VaultRegistry`:

- `ServicePriority`: `Lowest = 0`, `Low = 1`, `Normal = 2` (default), `High = 3`, `Highest = 4`.
- `RegisteredProvider<T: ?Sized>`: holds `plugin: String`, `priority: ServicePriority`, `provider: Arc<T>`.
- `VaultRegistry`: backed by `std::sync::RwLock`, supports:
  - Registering multiple providers per service (`Economy`, `Permission`, `Chat`) with plugin name and `ServicePriority`.
  - Resolving the active provider: highest `ServicePriority` among enabled providers (`is_enabled() == true`), with deterministic tie-breaking (most recently registered wins on equal priority).
  - Listing all registered providers in priority order.
  - Unregistering by plugin name (per-service or across all services).
