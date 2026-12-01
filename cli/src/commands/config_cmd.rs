use clap::Subcommand;
use serde_json::json;

use crate::config::{config_path, read_config, write_config, Settings, DEFAULT_DATABASE, DEFAULT_HOST};
use crate::error::Result;
use crate::fail;
use crate::output::{fields, print, print_json};

#[derive(Subcommand)]
pub enum ConfigCmd {
    /// Show which server and database the CLI uses, and where each setting comes from
    Show,
    /// Save a setting in the config file
    #[command(after_help = "Examples:\n  parts config set host ws://localhost:3000\n  parts config set database parts-catalog")]
    Set {
        /// host or database
        key: String,
        value: String,
    },
    /// Remove a setting from the config file (back to the default)
    Unset {
        /// host or database
        key: String,
    },
}

enum Key {
    Host,
    Database,
}

fn key(name: &str) -> Result<Key> {
    match name {
        "host" => Ok(Key::Host),
        "database" | "db" => Ok(Key::Database),
        _ => fail!("Unknown setting \"{name}\". Settings: host, database"),
    }
}

pub fn run(json: bool, settings: &Settings, cmd: Option<ConfigCmd>) -> Result<i32> {
    match cmd.unwrap_or(ConfigCmd::Show) {
        ConfigCmd::Show => {
            let has_token = read_config()?.tokens.contains_key(&settings.host);
            let path = config_path().display().to_string();
            if json {
                print_json(&json!({
                    "host": settings.host, "database": settings.database,
                    "sources": {"host": settings.host_source, "database": settings.database_source},
                    "config_file": path, "has_token": has_token,
                }));
            } else {
                print(&fields(&[
                    ("Host", format!("{}  (from {})", settings.host, settings.host_source)),
                    ("Database", format!("{}  (from {})", settings.database, settings.database_source)),
                    ("Config file", path),
                    ("Identity", if has_token { "saved token for this host" } else { "none yet (issued on first connect)" }.into()),
                ]));
            }
        }
        ConfigCmd::Set { key: name, value } => {
            let value = value.trim().to_string();
            if value.is_empty() {
                fail!("Value cannot be empty (use `parts config unset` to go back to the default)");
            }
            let mut config = read_config()?;
            let label = match key(&name)? {
                Key::Host => {
                    if !["ws://", "wss://", "http://", "https://"].iter().any(|p| value.starts_with(p)) {
                        fail!("Host must start with ws://, wss://, http:// or https://");
                    }
                    config.host = Some(value.clone());
                    "host"
                }
                Key::Database => {
                    config.database = Some(value.clone());
                    "database"
                }
            };
            write_config(&config)?;
            if json {
                print_json(&json!({ label: value }));
            } else {
                print(&format!("Saved {label} = {value} in {}", config_path().display()));
            }
        }
        ConfigCmd::Unset { key: name } => {
            let mut config = read_config()?;
            let (label, default) = match key(&name)? {
                Key::Host => {
                    config.host = None;
                    ("host", DEFAULT_HOST)
                }
                Key::Database => {
                    config.database = None;
                    ("database", DEFAULT_DATABASE)
                }
            };
            write_config(&config)?;
            if json {
                print_json(&json!({ label: default }));
            } else {
                print(&format!("Removed {label}; the default is {default}"));
            }
        }
    }
    Ok(0)
}
