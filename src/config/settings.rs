//! Persisted user configuration.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackdropMode {
    /// Opaque native window.
    None,
    /// Windows 11 Mica.
    Mica,
    /// Windows 11 Mica Alt (tabbed backdrop).
    MicaAlt,
    /// Legacy acrylic blur.
    Acrylic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeMode,
    pub backdrop: BackdropMode,
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub show_tray_icon: bool,
    pub tracking_enabled: bool,
    pub poll_interval_ms: u64,
    pub window_refresh_secs: u64,
    pub session_grace_secs: u64,
    pub idle_threshold_secs: u64,
    pub data_retention_days: u32,
    pub exclude_system_apps: bool,
    /// Lower-case executable names (e.g. `spotify.exe`) or raw app ids.
    pub excluded_apps: Vec<String>,
    /// Merge helper/child processes into the owning application.
    pub group_child_processes: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            backdrop: BackdropMode::Mica,
            start_with_windows: false,
            start_minimized: false,
            show_tray_icon: true,
            tracking_enabled: true,
            poll_interval_ms: 1000,
            window_refresh_secs: 3,
            session_grace_secs: 120,
            idle_threshold_secs: 300,
            data_retention_days: 0,
            exclude_system_apps: true,
            excluded_apps: Vec::new(),
            group_child_processes: true,
        }
    }
}

impl Settings {
    pub fn poll_interval(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.poll_interval_ms.clamp(250, 10_000))
    }

    pub fn window_refresh(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.window_refresh_secs.clamp(1, 60))
    }

    pub fn load_or_default(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Settings>(&text) {
                Ok(mut settings) => {
                    settings.sanitize();
                    settings
                }
                Err(err) => {
                    log::warn!("Invalid settings file ({}), using defaults", err);
                    Settings::default()
                }
            },
            Err(_) => Settings::default(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text =
            serde_json::to_string_pretty(self).map_err(|e| std::io::Error::other(e.to_string()))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text)?;
        fs::rename(tmp, path)
    }

    fn sanitize(&mut self) {
        self.poll_interval_ms = self.poll_interval_ms.clamp(250, 10_000);
        self.window_refresh_secs = self.window_refresh_secs.clamp(1, 60);
        self.session_grace_secs = self.session_grace_secs.clamp(10, 3600);
        self.idle_threshold_secs = self.idle_threshold_secs.clamp(30, 7200);
        self.excluded_apps = self
            .excluded_apps
            .iter()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
    }

    pub fn is_excluded(&self, app_id: &str, exe_name: Option<&str>) -> bool {
        let app_id = app_id.to_lowercase();
        if let Some(exe) = exe_name {
            let exe = exe.to_lowercase();
            if self.excluded_apps.iter().any(|e| e == &exe) {
                return true;
            }
        }
        self.excluded_apps.iter().any(|e| e == &app_id)
    }
}

/// `%APPDATA%\Chronos`, or `CHRONOS_DATA_DIR` for portable/testing setups.
pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("CHRONOS_DATA_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("Chronos")
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

pub fn database_path() -> PathBuf {
    data_dir().join("chronos.db")
}

pub fn log_path() -> PathBuf {
    data_dir().join("chronos.log")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusions_are_case_insensitive() {
        let mut s = Settings::default();
        s.excluded_apps = vec!["steam.exe".into()];
        assert!(s.is_excluded(r"c:\games\steam.exe", Some("Steam.exe")));
        assert!(!s.is_excluded(r"c:\games\other.exe", Some("other.exe")));
    }

    #[test]
    fn sanitize_clamps_values() {
        let mut s = Settings::default();
        s.poll_interval_ms = 1;
        s.excluded_apps = vec!["  Foo.EXE ".into(), "".into()];
        s.sanitize();
        assert_eq!(s.poll_interval_ms, 250);
        assert_eq!(s.excluded_apps, vec!["foo.exe".to_string()]);
    }
}
