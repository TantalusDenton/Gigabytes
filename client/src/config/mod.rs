use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// API server URL
    #[serde(default = "default_api_url")]
    pub api_url: String,

    /// Mount path for the virtual drive
    #[serde(default = "default_mount_path")]
    pub mount_path: String,

    /// Local cache directory
    #[serde(default = "default_cache_path")]
    pub cache_path: String,

    /// Maximum cache size in bytes (default: 10GB)
    #[serde(default = "default_cache_size")]
    pub max_cache_size: u64,

    /// Auto-mount on startup
    #[serde(default = "default_auto_mount")]
    pub auto_mount: bool,

    /// Show notifications
    #[serde(default = "default_notifications")]
    pub notifications: bool,

    /// Start minimized to tray
    #[serde(default)]
    pub start_minimized: bool,

    /// Log level (debug, info, warn, error)
    #[serde(default = "default_log_level")]
    pub log_level: String,
}

fn default_api_url() -> String {
    "https://api.gigabytes.app".to_string()
}

fn default_mount_path() -> String {
    #[cfg(target_os = "linux")]
    {
        dirs::home_dir()
            .map(|h| h.join("Gigabytes").to_string_lossy().to_string())
            .unwrap_or_else(|| "/mnt/gigabytes".to_string())
    }
    #[cfg(target_os = "windows")]
    {
        "G:".to_string()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        "/mnt/gigabytes".to_string()
    }
}

fn default_cache_path() -> String {
    get_data_dir()
        .join("cache")
        .to_string_lossy()
        .to_string()
}

fn default_cache_size() -> u64 {
    10 * 1024 * 1024 * 1024 // 10GB
}

fn default_auto_mount() -> bool {
    true
}

fn default_notifications() -> bool {
    true
}

fn default_log_level() -> String {
    "info".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Config {
            api_url: default_api_url(),
            mount_path: default_mount_path(),
            cache_path: default_cache_path(),
            max_cache_size: default_cache_size(),
            auto_mount: default_auto_mount(),
            notifications: default_notifications(),
            start_minimized: false,
            log_level: default_log_level(),
        }
    }
}

impl Config {
    pub fn load() -> Result<Self> {
        let config_path = get_config_path();

        if config_path.exists() {
            let content = fs::read_to_string(&config_path)
                .with_context(|| format!("Failed to read config from {:?}", config_path))?;
            let config: Config = toml::from_str(&content)
                .with_context(|| "Failed to parse config file")?;
            Ok(config)
        } else {
            // Create default config
            let config = Config::default();
            config.save()?;
            Ok(config)
        }
    }

    pub fn save(&self) -> Result<()> {
        let config_path = get_config_path();

        // Ensure parent directory exists
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create config directory {:?}", parent))?;
        }

        let content = toml::to_string_pretty(self)
            .with_context(|| "Failed to serialize config")?;
        fs::write(&config_path, content)
            .with_context(|| format!("Failed to write config to {:?}", config_path))?;

        Ok(())
    }
}

pub fn get_project_dirs() -> ProjectDirs {
    ProjectDirs::from("app", "gigabytes", "Gigabytes")
        .expect("Failed to determine project directories")
}

pub fn get_config_dir() -> PathBuf {
    get_project_dirs().config_dir().to_path_buf()
}

pub fn get_data_dir() -> PathBuf {
    get_project_dirs().data_dir().to_path_buf()
}

pub fn get_config_path() -> PathBuf {
    get_config_dir().join("config.toml")
}

pub fn get_log_path() -> PathBuf {
    get_data_dir().join("gigabytes.log")
}

pub fn open_settings() -> Result<()> {
    let config_path = get_config_path();

    // Ensure config exists
    if !config_path.exists() {
        Config::default().save()?;
    }

    // Open with default editor
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&config_path)
            .spawn()
            .with_context(|| "Failed to open config file")?;
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("notepad")
            .arg(&config_path)
            .spawn()
            .with_context(|| "Failed to open config file")?;
    }

    println!("Config file: {:?}", config_path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert_eq!(config.api_url, "https://api.gigabytes.app");
        assert!(config.auto_mount);
    }

    #[test]
    fn test_config_serialization() {
        let config = Config::default();
        let toml_str = toml::to_string_pretty(&config).unwrap();
        let parsed: Config = toml::from_str(&toml_str).unwrap();
        assert_eq!(config.api_url, parsed.api_url);
    }
}
