use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sunrise_plugin_sdk::error::{SdkError, SdkResult};

pub const CONFIG_FILE: &str = "config.json";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultConfig {
    pub currency_singular: String,
    pub currency_plural: String,
    pub fractional_digits: i32,
    pub economy_enabled: bool,
    pub permission_enabled: bool,
    pub chat_enabled: bool,
}

impl Default for VaultConfig {
    fn default() -> Self {
        Self {
            currency_singular: "Dollar".to_owned(),
            currency_plural: "Dollars".to_owned(),
            fractional_digits: 2,
            economy_enabled: true,
            permission_enabled: true,
            chat_enabled: true,
        }
    }
}

impl VaultConfig {
    pub fn validate(&mut self) -> SdkResult<()> {
        self.currency_singular = self.currency_singular.trim().to_owned();
        self.currency_plural = self.currency_plural.trim().to_owned();
        if self.currency_singular.is_empty() {
            return Err(SdkError::ConfigError(
                "currency_singular must not be empty".to_owned(),
            ));
        }
        if self.currency_plural.is_empty() {
            self.currency_plural = self.currency_singular.clone();
        }
        if !(0..=8).contains(&self.fractional_digits) {
            return Err(SdkError::ConfigError(
                "fractional_digits must be between 0 and 8".to_owned(),
            ));
        }
        Ok(())
    }
}

pub fn config_path(data_dir: &Path) -> PathBuf {
    data_dir.join(CONFIG_FILE)
}

/// Loads `config.json` from the plugin data directory, writing validated defaults on first run.
pub fn load_or_create(data_dir: &Path) -> SdkResult<VaultConfig> {
    let path = config_path(data_dir);
    if path.exists() {
        let bytes = fs::read(&path).map_err(|err| {
            SdkError::ConfigError(format!("could not read {}: {err}", path.display()))
        })?;
        let mut config: VaultConfig = serde_json::from_slice(&bytes)
            .map_err(|err| SdkError::ConfigError(format!("invalid {}: {err}", path.display())))?;
        config.validate()?;
        Ok(config)
    } else {
        let config = VaultConfig::default();
        write_atomic(&path, &config)?;
        Ok(config)
    }
}

pub fn write_atomic(path: &Path, config: &VaultConfig) -> SdkResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            SdkError::ConfigError(format!("could not create {}: {err}", parent.display()))
        })?;
    }
    let bytes = serde_json::to_vec_pretty(config)
        .map_err(|err| SdkError::ConfigError(format!("could not serialize config: {err}")))?;
    let mut temp_name = path.as_os_str().to_os_string();
    temp_name.push(format!(
        ".tmp-{}-{}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let temp_path = PathBuf::from(temp_name);
    let mut file = File::create(&temp_path).map_err(|err| {
        SdkError::ConfigError(format!("could not write {}: {err}", temp_path.display()))
    })?;
    file.write_all(&bytes).map_err(|err| {
        SdkError::ConfigError(format!("could not write {}: {err}", temp_path.display()))
    })?;
    file.sync_all().map_err(|err| {
        SdkError::ConfigError(format!("could not sync {}: {err}", temp_path.display()))
    })?;
    drop(file);
    fs::rename(&temp_path, path).map_err(|err| {
        SdkError::ConfigError(format!("could not replace {}: {err}", path.display()))
    })?;
    if let Some(parent) = path.parent()
        && let Ok(dir) = File::open(parent)
    {
        let _ = dir.sync_all();
    }
    Ok(())
}
