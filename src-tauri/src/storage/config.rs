use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;
use url::Url;
use uuid::Uuid;

pub const DEFAULT_BASSAPS_SERVER_URL: &str = "http://hsr.bassaps.com:21000";
pub const DEFAULT_LOCAL_SERVER_URL: &str = "http://127.0.0.1:21000";
pub const DEFAULT_PROXY_PORT: u16 = 8080;
pub const DEFAULT_SRTOOLS_RELAY_PORT: u16 = 21080;
pub const CURRENT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("invalid server url: {0}")]
    InvalidServerUrl(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ServerPreset {
    #[default]
    Bassaps,
    Local,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AppLanguage {
    #[default]
    Ja,
    En,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherConfig {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub game_exe_path: Option<String>,
    #[serde(default)]
    pub server_preset: ServerPreset,
    #[serde(default)]
    pub custom_server_url: String,
    #[serde(default = "default_local_server_url")]
    pub local_server_url: String,
    #[serde(default = "default_proxy_port")]
    pub proxy_port: u16,
    #[serde(default = "default_srtools_relay_port")]
    pub srtools_relay_port: u16,
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default)]
    pub language: AppLanguage,
    #[serde(default)]
    pub sidebar_collapsed: bool,
    #[serde(default)]
    pub send_launcher_token_to_custom_server: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "generate_device_id")]
    pub device_id: String,
}

fn default_schema_version() -> u32 {
    CURRENT_SCHEMA_VERSION
}

fn default_local_server_url() -> String {
    DEFAULT_LOCAL_SERVER_URL.to_string()
}

fn default_proxy_port() -> u16 {
    DEFAULT_PROXY_PORT
}

fn default_srtools_relay_port() -> u16 {
    DEFAULT_SRTOOLS_RELAY_PORT
}

fn default_true() -> bool {
    true
}

fn generate_device_id() -> String {
    Uuid::new_v4().to_string()
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            game_exe_path: None,
            server_preset: ServerPreset::Bassaps,
            custom_server_url: String::new(),
            local_server_url: DEFAULT_LOCAL_SERVER_URL.to_string(),
            proxy_port: DEFAULT_PROXY_PORT,
            srtools_relay_port: DEFAULT_SRTOOLS_RELAY_PORT,
            theme: ThemeMode::System,
            language: AppLanguage::Ja,
            sidebar_collapsed: false,
            send_launcher_token_to_custom_server: false,
            auto_check_updates: true,
            device_id: generate_device_id(),
        }
    }
}

impl LauncherConfig {
    pub fn resolve_server_base_url(&self) -> String {
        match self.server_preset {
            ServerPreset::Bassaps => DEFAULT_BASSAPS_SERVER_URL.to_string(),
            ServerPreset::Local => validate_and_normalize_server_url(&self.local_server_url)
                .unwrap_or_else(|_| DEFAULT_LOCAL_SERVER_URL.to_string()),
            ServerPreset::Custom => {
                if self.custom_server_url.trim().is_empty() {
                    DEFAULT_BASSAPS_SERVER_URL.to_string()
                } else {
                    validate_and_normalize_server_url(&self.custom_server_url)
                        .unwrap_or_else(|_| DEFAULT_BASSAPS_SERVER_URL.to_string())
                }
            }
        }
    }

    pub fn sanitized(mut self) -> Result<Self, ConfigError> {
        self.schema_version = CURRENT_SCHEMA_VERSION;
        if self.device_id.trim().is_empty() {
            self.device_id = generate_device_id();
        }
        if let Some(path) = self.game_exe_path.as_mut() {
            let trimmed = path.trim().to_string();
            if trimmed.is_empty() {
                self.game_exe_path = None;
            } else {
                *path = trimmed;
            }
        }
        if !self.custom_server_url.trim().is_empty() {
            self.custom_server_url = validate_and_normalize_server_url(&self.custom_server_url)?;
        } else {
            self.custom_server_url.clear();
        }
        self.local_server_url = if self.local_server_url.trim().is_empty() {
            DEFAULT_LOCAL_SERVER_URL.to_string()
        } else {
            validate_and_normalize_server_url(&self.local_server_url)?
        };
        Ok(self)
    }
}

pub fn validate_and_normalize_server_url(raw: &str) -> Result<String, ConfigError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ConfigError::InvalidServerUrl(
            "URL cannot be empty".to_string(),
        ));
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(ConfigError::InvalidServerUrl(
            "URL must not contain whitespace or control characters".to_string(),
        ));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|e| ConfigError::InvalidServerUrl(format!("failed to parse URL: {e}")))?;

    match parsed.scheme() {
        "http" | "https" => {}
        scheme => {
            return Err(ConfigError::InvalidServerUrl(format!(
                "unsupported scheme: {scheme}"
            )));
        }
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ConfigError::InvalidServerUrl(
            "credentials in URL are not allowed".to_string(),
        ));
    }
    if parsed.host_str().is_none() {
        return Err(ConfigError::InvalidServerUrl(
            "URL must include a host".to_string(),
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(ConfigError::InvalidServerUrl(
            "query and fragment are not allowed in server base URL".to_string(),
        ));
    }

    let mut normalized = parsed.to_string();
    while normalized.ends_with('/') {
        normalized.pop();
    }
    Ok(normalized)
}

pub fn app_data_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("BASSAPS")
        .join("Launcher")
}

pub fn config_file_path(base_dir: &Path) -> PathBuf {
    base_dir.join("config.json")
}

pub fn load_config_from(base_dir: &Path) -> LauncherConfig {
    let path = config_file_path(base_dir);
    let Ok(raw) = fs::read_to_string(&path) else {
        return LauncherConfig::default();
    };
    match serde_json::from_str::<LauncherConfig>(&raw) {
        Ok(cfg) => cfg.sanitized().unwrap_or_default(),
        Err(err) => {
            tracing::warn!("Failed to parse config at {:?}: {}", path, err);
            LauncherConfig::default()
        }
    }
}

pub fn save_config_atomic(base_dir: &Path, config: &LauncherConfig) -> Result<(), ConfigError> {
    fs::create_dir_all(base_dir)?;
    let target = config_file_path(base_dir);
    let tmp = base_dir.join(format!("config.json.tmp.{}", Uuid::new_v4()));
    let bytes = serde_json::to_vec_pretty(config)?;
    fs::write(&tmp, bytes)?;

    if target.exists() {
        // On Windows fs::rename fails if destination exists on older semantics; remove+rename fallback.
        if fs::rename(&tmp, &target).is_err() {
            let backup = base_dir.join(format!("config.json.bak.{}", Uuid::new_v4()));
            let _ = fs::rename(&target, &backup);
            match fs::rename(&tmp, &target) {
                Ok(()) => {
                    let _ = fs::remove_file(&backup);
                }
                Err(e) => {
                    let _ = fs::rename(&backup, &target);
                    let _ = fs::remove_file(&tmp);
                    return Err(ConfigError::Io(e));
                }
            }
        }
    } else {
        fs::rename(&tmp, &target)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn validates_and_normalizes_server_urls() {
        assert_eq!(
            validate_and_normalize_server_url("http://hsr.bassaps.com:21000/").unwrap(),
            "http://hsr.bassaps.com:21000"
        );
        assert_eq!(
            validate_and_normalize_server_url("https://example.com///").unwrap(),
            "https://example.com"
        );
        assert!(validate_and_normalize_server_url("javascript:alert(1)").is_err());
        assert!(validate_and_normalize_server_url("http://user:pass@host:21000").is_err());
        assert!(validate_and_normalize_server_url("http://hsr.bassaps.com:21000?a=1").is_err());
        assert!(validate_and_normalize_server_url("http://hsr.bassaps.com:21000#frag").is_err());
    }

    #[test]
    fn resolves_server_preset_with_fallback() {
        let mut cfg = LauncherConfig::default();
        assert_eq!(cfg.resolve_server_base_url(), DEFAULT_BASSAPS_SERVER_URL);

        cfg.server_preset = ServerPreset::Custom;
        cfg.custom_server_url = String::new();
        assert_eq!(cfg.resolve_server_base_url(), DEFAULT_BASSAPS_SERVER_URL);

        cfg.custom_server_url = "https://custom.example:8443/".to_string();
        assert_eq!(cfg.resolve_server_base_url(), "https://custom.example:8443");

        cfg.server_preset = ServerPreset::Local;
        assert_eq!(cfg.resolve_server_base_url(), DEFAULT_LOCAL_SERVER_URL);
    }

    #[test]
    fn atomic_save_and_reload_roundtrip() {
        let dir = tempdir().unwrap();
        let cfg = LauncherConfig {
            game_exe_path: Some(r"C:\Games\StarRail\StarRail.exe".to_string()),
            server_preset: ServerPreset::Custom,
            custom_server_url: "http://127.0.0.1:22000/".to_string(),
            proxy_port: 8888,
            theme: ThemeMode::Dark,
            language: AppLanguage::En,
            ..LauncherConfig::default()
        }
        .sanitized()
        .unwrap();

        save_config_atomic(dir.path(), &cfg).unwrap();
        let loaded = load_config_from(dir.path());
        assert_eq!(loaded.game_exe_path, cfg.game_exe_path);
        assert_eq!(loaded.custom_server_url, "http://127.0.0.1:22000");
        assert_eq!(loaded.proxy_port, 8888);
        assert_eq!(loaded.theme, ThemeMode::Dark);
        assert_eq!(loaded.language, AppLanguage::En);
    }
}
