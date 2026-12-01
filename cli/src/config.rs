//! Settings: which server and database to use, and the identity token for each server.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{CliError, Result};
use crate::output::warn;

pub const DEFAULT_HOST: &str = "wss://maincloud.spacetimedb.com";
pub const DEFAULT_DATABASE: &str = "parts-catalog";
pub const ENV_HOST: &str = "PARTS_CATALOG_HOST";
pub const ENV_DATABASE: &str = "PARTS_CATALOG_DB";

/// Stored in `<config dir>/parts-catalog/config.json`.
#[derive(Default, Serialize, Deserialize)]
pub struct ConfigFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub database: Option<String>,
    /// Auth token per host. A token is only valid on the server that issued it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tokens: BTreeMap<String, String>,
}

pub struct Settings {
    pub host: String,
    pub database: String,
    pub host_source: &'static str,
    pub database_source: &'static str,
}

/// `$XDG_CONFIG_HOME` or `~/.config` (`%APPDATA%` on Windows), plus `parts-catalog/config.json`.
pub fn config_path() -> PathBuf {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = env("XDG_CONFIG_HOME")
        .or_else(|| if cfg!(windows) { env("APPDATA") } else { None })
        .or_else(|| std::env::home_dir().map(|h| h.join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("parts-catalog").join("config.json")
}

pub fn read_config() -> Result<ConfigFile> {
    let path = config_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(ConfigFile::default()),
        Err(e) => return Err(CliError::new(format!("Cannot read {}: {e}", path.display()))),
    };
    serde_json::from_str(&text).map_err(|e| CliError::new(format!("Config file {} is not valid: {e}", path.display())))
}

pub fn write_config(config: &ConfigFile) -> Result<()> {
    let path = config_path();
    let fail = |e: std::io::Error| CliError::new(format!("Cannot write {}: {e}", path.display()));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let text = serde_json::to_string_pretty(config).unwrap_or_default() + "\n";
    std::fs::write(&path, text).map_err(fail)?;
    // Owner-only: the file holds identity tokens.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Precedence: command-line flag, then environment variable, then config file, then default.
pub fn resolve_settings(host_flag: Option<String>, db_flag: Option<String>) -> Result<Settings> {
    let file = read_config()?;
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let pick = |flag: Option<String>, env_key: &str, stored: Option<String>, default: &str| match (flag, env(env_key), stored) {
        (Some(v), _, _) => (v, "flag"),
        (None, Some(v), _) => (v, "env"),
        (None, None, Some(v)) => (v, "config"),
        _ => (default.to_string(), "default"),
    };
    let (host, host_source) = pick(host_flag, ENV_HOST, file.host, DEFAULT_HOST);
    let (database, database_source) = pick(db_flag, ENV_DATABASE, file.database, DEFAULT_DATABASE);
    Ok(Settings { host, database, host_source, database_source })
}

pub fn load_token(host: &str) -> Option<String> {
    read_config().ok()?.tokens.get(host).cloned()
}

/// Saves (or with `None`, forgets) the token for `host`. Failure to save is not fatal.
pub fn save_token(host: &str, token: Option<&str>) {
    let res = read_config().and_then(|mut config| {
        match token {
            Some(t) => config.tokens.insert(host.to_string(), t.to_string()),
            None => config.tokens.remove(host),
        };
        write_config(&config)
    });
    if let Err(e) = res {
        warn(&format!("could not save identity token: {e}"));
    }
}
