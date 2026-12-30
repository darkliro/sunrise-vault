#![forbid(unsafe_code)]

pub mod bridge;
pub mod chat;
pub mod config;
pub mod economy;
pub mod memory;
pub mod permission;
pub mod registry;
pub mod sdk_plugin;
pub mod types;

pub use bridge::{
    SUNRISE_ESSENTIALS_PLUGIN, SUNRISE_PERMISSIONS_PLUGIN, VaultBridge,
    register_sunrise_essentials_economy, register_sunrise_permissions,
    register_sunrise_permissions_split, unregister_sunrise_essentials,
    unregister_sunrise_permissions,
};
pub use chat::Chat;
pub use config::{CONFIG_FILE, VaultConfig};
pub use economy::{Economy, EconomyResponse, ResponseType};
pub use memory::{MemoryChat, MemoryEconomy, MemoryPermission};
pub use permission::Permission;
pub use registry::{RegisteredProvider, VaultRegistry};
pub use sdk_plugin::VaultPlugin;
pub use types::{PlayerRef, ServicePriority};

pub mod prelude {
    pub use crate::bridge::{
        SUNRISE_ESSENTIALS_PLUGIN, SUNRISE_PERMISSIONS_PLUGIN, VaultBridge,
        register_sunrise_essentials_economy, register_sunrise_permissions,
        register_sunrise_permissions_split, unregister_sunrise_essentials,
        unregister_sunrise_permissions,
    };
    pub use crate::chat::Chat;
    pub use crate::economy::{Economy, EconomyResponse, ResponseType};
    pub use crate::memory::{MemoryChat, MemoryEconomy, MemoryPermission};
    pub use crate::permission::Permission;
    pub use crate::registry::{RegisteredProvider, VaultRegistry};
    pub use crate::sdk_plugin::VaultPlugin;
    pub use crate::types::{PlayerRef, ServicePriority};
}
