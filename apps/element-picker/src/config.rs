//! Settings, read from `%APPDATA%\element-picker\config.json` when it exists.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// The hotkey that starts a pick, such as `Ctrl+Shift+C`.
    pub hotkey: String,
    /// `system` (the default: dark unless Windows is set to light), `dark` or `light`.
    pub theme: String,
    /// Seconds before a pick stops by itself (1 to 120).
    pub timeout_s: u32,
    /// Let picks into the Windows clipboard history (Win+V). They are never
    /// offered to the cloud clipboard.
    pub clipboard_history: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            hotkey: crate::hotkey::DEFAULT.into(),
            theme: "system".into(),
            timeout_s: crate::cli::DEFAULT_TIMEOUT_S,
            clipboard_history: false,
        }
    }
}

impl Config {
    pub fn path() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("element-picker").join("config.json"))
    }

    /// The settings file, or the defaults (with the reason) when it is
    /// missing or cannot be read.
    pub fn load() -> (Config, Option<String>) {
        let Some(path) = Self::path() else {
            return (Config::default(), None);
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => match Self::from_json(&text) {
                Ok(c) => (c, None),
                Err(e) => (Config::default(), Some(format!("config.json: {e}; using the defaults"))),
            },
            Err(_) => (Config::default(), None),
        }
    }

    pub fn from_json(text: &str) -> Result<Config, String> {
        let mut c: Config = serde_json::from_str(text).map_err(|e| e.to_string())?;
        c.timeout_s = c.timeout_s.clamp(1, crate::cli::MAX_TIMEOUT_S);
        Ok(c)
    }

    /// Writes the defaults if there is no settings file yet; returns its path.
    pub fn ensure_file() -> Option<PathBuf> {
        let path = Self::path()?;
        if !path.exists() {
            std::fs::create_dir_all(path.parent()?).ok()?;
            let text = serde_json::to_string_pretty(&Config::default()).ok()?;
            std::fs::write(&path, text + "\n").ok()?;
        }
        Some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_partial_files() {
        let c = Config::from_json(r#"{ "hotkey": "Ctrl+Alt+P" }"#).unwrap();
        assert_eq!(c.hotkey, "Ctrl+Alt+P");
        assert_eq!(c.theme, "system");
        assert_eq!(Config::from_json(r#"{ "timeout_s": 999 }"#).unwrap().timeout_s, 120);
        assert!(Config::from_json(r#"{ "hotkeys": "x" }"#).is_err());
    }
}
