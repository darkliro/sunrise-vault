# sunrise-vault

A clean-room, VaultAPI-compatible service registry and trait suite for [Sunrise](https://github.com/sunrise-org/sunrise) servers.

This is a clean-room implementation compatible with [MilkBowl/Vault](https://github.com/MilkBowl/VaultAPI) (VaultAPI 1.7): it defines the `Economy`, `Permission` and `Chat` provider traits that used to live behind Bukkit's `ServicesManager`, plus a thread-safe registry that picks one winning provider per service by priority. It contains zero upstream Java code and, apart from the SDK, has no engine dependencies — just `serde`, `serde_json` and `uuid` — so any plugin can depend on it without pulling in the server.

## What it does

- **`VaultRegistry`** — priority-ordered, `RwLock`-backed registry for economy, permission and chat providers. Entries are keyed by the owning plugin, so a plugin can unregister everything it published in one call.
- **Provider traits** — `Economy` (balances, accounts, banks, `EconomyResponse` with Vault's `ResponseType` ids 1/2/3), `Permission` (player/group nodes, groups, superperms compatibility) and `Chat` (player/group info nodes typed as string/int/double/bool).
- **`PlayerRef`** — UUID-first player identity with an optional name, replacing `OfflinePlayer`/`Player`.
- **`VaultBridge`** — helpers that publish the first-party `sunrise-permissions` (permission + chat) and `sunrise-essentials` (economy) providers under their canonical plugin names.
- **In-memory providers** — `MemoryEconomy`, `MemoryPermission` and `MemoryChat` for tests and development servers.

Public API details and the VaultAPI compatibility mapping are documented in [`PARITY_AUDIT.md`](PARITY_AUDIT.md).

## sunrise-plugin-sdk integration

Built against [`sunrise-plugin-sdk`](https://github.com/darkliro/sunrise-plugin-sdk) v8.2.0.

| Item | Value |
|---|---|
| `Plugin` struct | `VaultPlugin` |
| Declared API version | `ApiVersion::new(8, 0)` |
| Registered service | `Arc<VaultRegistry>` (`ctx.register_service`) |
| `soft_depends` | none |
| Command | `/vault` (alias `/vaultapi`) |

`Cargo.toml` pins `sunrise-plugin-sdk` to the Git tag `v8.1.2`; `Cargo.lock` pins the same revision, and the plugin advertises API 8.0.

Other plugins look the registry up through the service registry:

```rust
let registry = server.services().require::<VaultRegistry>()?;
```

`VaultPlugin::new()` installs the in-memory defaults and persists their balances. `VaultPlugin::with_registry(registry)` attaches to a host-owned registry and leaves provider selection entirely to the host.

## Commands

| Command | Aliases | Permission | Description |
|---|---|---|---|
| `/vault [status\|providers\|economy\|permission\|chat]` | `/vaultapi` | — | Active provider summary and provider discovery |
| `/bal [player]` | `/balance` | `sunrise.vault.bal.other` for another player | Show a balance |
| `/pay <player> <amount>` | — | `sunrise.vault.pay` | Transfer money with rollback on failure |
| `/eco <give\|take\|set\|reset\|status>` | — | `sunrise.vault.eco` | Economy administration |

`config.json` in the plugin data directory configures currency names, fractional digits and provider enablement; defaults are written atomically on first enable.

## Persistence

When the plugin owns the defaults, it persists all default provider state under `<data_dir>/`:

- `vault_balances.json` — `EconomySnapshot` of accounts and banks.
- `vault_permissions.json` — `PermissionSnapshot` of player/group permissions, groups and memberships.
- `vault_chat.json` — `ChatSnapshot` of player/group prefixes, suffixes and info nodes.

Every balance, permission and chat mutation marks shared state dirty and immediately writes all three snapshots atomically using a fsynced temp file plus rename, so balances survive a crash without `on_disable`. Dirty tracking bounds redundant I/O: `PlayerQuitEvent` flushes any still-dirty state, and a periodic Folia `GlobalRegionScheduler::run_at_fixed_rate` task retries saves every 1200 ticks if a write failed. On enable the snapshots are restored; a missing file is not an error. With `VaultPlugin::with_registry`, the host owns provider lifecycle and nothing is written.

## Folia

A periodic global-region scheduler task retries dirty persistence every 1200 ticks and is cancelled when the plugin is disabled. If the host does not expose the scheduler, the plugin logs a warning and relies on immediate mutation saves and `PlayerQuitEvent`. Registry reads and writes are guarded internally, so lookups are safe from any thread or region.

## Usage

```rust
use std::sync::Arc;
use sunrise_vault::prelude::*;
use uuid::Uuid;

// Publish an economy provider under your plugin name.
let registry = VaultRegistry::new();
registry.register_economy("my-plugin", ServicePriority::High, Arc::new(MemoryEconomy::new()));

// Consumers resolve the highest-priority provider.
let player = PlayerRef::new(Uuid::nil(), "Steve");
if let Some(economy) = registry.economy() {
    let response = economy.deposit_player(&player, None, 100.0);
    assert!(response.transaction_success());
}
```

## Building

Requires Rust 1.95 and edition 2024. `sunrise-plugin-sdk` is fetched from GitHub at tag `v8.1.2`; no local sibling checkout is required.

## Testing

```sh
cargo test --locked
```

## License

PolyForm Shield License 1.0.0, as declared in `Cargo.toml`. This is a source-available license, not an OSI open-source license.
