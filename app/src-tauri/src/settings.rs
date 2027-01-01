//! Settings of each computer (not synced): the tab's place, the panel's rows, locking.

use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LocalSettings {
    /// left | right | top | bottom
    pub tab_edge: String,
    /// The name of the monitor the tab is on
    pub tab_monitor: String,
    /// Place along the edge (0..1, the middle of the tab)
    pub tab_ratio: f64,
    /// When the user put it there (ms since 1970): the other Perecix apps' tabs make room for the one moved last
    pub tab_moved: u64,
    pub tab_visible: bool,
    pub show_username: bool,
    pub user_copy_button: bool,
    pub totp_button: bool,
    pub url_button: bool,
    pub autolock_minutes: u32,
    pub clipboard_seconds: u32,
    pub lock_on_screen_lock: bool,
    /// Hides the windows in screenshots and screen sharing (TeamViewer, Teams…); off by default
    pub hide_from_capture: bool,
    pub autostart: bool,
    /// light | dark | system
    pub theme: String,
    /// system | hu | en
    pub language: String,
    pub google_email: String,
    pub sync_enabled: bool,
    /// Chrome extension: the connection is allowed (registration and local channel)
    pub browser_enabled: bool,
    /// Popup at fields that can be filled in when they get the focus
    pub browser_inline_popup: bool,
    /// Starts the app without asking on a page set to fill automatically
    pub browser_launch_auto: bool,
    /// An AI may ask to have a file saved (MCP, see ai.rs); the user decides about every one
    pub ai_enabled: bool,
    /// Connected apps may read from the vault (see apps.rs)
    pub apps_enabled: bool,
    /// Version of the settings' format (for changing default values)
    pub version: u32,
}

pub const SETTINGS_VERSION: u32 = 5;

impl Default for LocalSettings {
    fn default() -> Self {
        Self {
            tab_edge: "right".into(),
            tab_monitor: String::new(),
            tab_ratio: 0.25,
            tab_moved: 0,
            tab_visible: true,
            show_username: true,
            user_copy_button: false,
            totp_button: true,
            url_button: false,
            autolock_minutes: 5,
            clipboard_seconds: 0,
            lock_on_screen_lock: true,
            hide_from_capture: false,
            autostart: false,
            theme: "light".into(),
            language: "system".into(),
            google_email: String::new(),
            sync_enabled: false,
            browser_enabled: false,
            browser_inline_popup: true,
            browser_launch_auto: false,
            ai_enabled: false,
            apps_enabled: false,
            version: SETTINGS_VERSION,
        }
    }
}

impl LocalSettings {
    /// `used_before`: this computer already has a vault (even if there is no settings file yet).
    pub fn load(path: &Path, used_before: bool) -> Self {
        let raw = std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
        // Before 0.8.0 the app knew only Hungarian: where it was already used it stays Hungarian, whatever
        // the system's language is. On a new install the system's language decides.
        let had_language = raw.as_ref().is_some_and(|v| v.get("language").is_some());
        let had_settings = raw.is_some();
        let mut s = raw.and_then(|v| serde_json::from_value::<Self>(v).ok()).map(|s| s.sanitized()).unwrap_or_default();
        if !had_language && (had_settings || used_before) {
            s.language = "hu".into();
        }
        s
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::store::write_atomic(path, &serde_json::to_vec_pretty(self).unwrap_or_default(), false)
    }

    pub fn sanitized(mut self) -> Self {
        // 0.2 → 0.2.1: the clipboard is not cleared by default (in place of the old default of 15 s).
        if self.version < 3 && self.clipboard_seconds == 15 {
            self.clipboard_seconds = 0;
        }
        self.version = SETTINGS_VERSION;
        if !["left", "right", "top", "bottom"].contains(&self.tab_edge.as_str()) {
            self.tab_edge = "right".into();
        }
        if !["light", "dark", "system"].contains(&self.theme.as_str()) {
            self.theme = "light".into();
        }
        if !["system", "hu", "en"].contains(&self.language.as_str()) {
            self.language = "system".into();
        }
        self.tab_ratio = if self.tab_ratio.is_finite() { self.tab_ratio.clamp(0.0, 1.0) } else { 0.25 };
        self.autolock_minutes = self.autolock_minutes.min(24 * 60);
        self.clipboard_seconds = self.clipboard_seconds.min(600);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(name: &str, content: Option<&str>, used_before: bool) -> LocalSettings {
        let path = std::env::temp_dir().join(format!("perecix-safe-test-{}-{name}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        if let Some(c) = content {
            std::fs::write(&path, c).unwrap();
        }
        let s = LocalSettings::load(&path, used_before);
        let _ = std::fs::remove_file(&path);
        s
    }

    #[test]
    fn existing_installs_stay_hungarian() {
        let s = load("old", Some(r#"{"version": 4, "autolock_minutes": 7, "theme": "dark"}"#), true);
        assert_eq!((s.language.as_str(), s.autolock_minutes, s.theme.as_str(), s.version), ("hu", 7, "dark", SETTINGS_VERSION));
        // There is a vault, but the app has never saved the settings yet.
        assert_eq!(load("vault-only", None, true).language, "hu");
    }

    /// The settings of 0.11.5 had the tab's look and timing too.
    #[test]
    fn the_tab_stays_where_it_was() {
        let old = r##"{"version": 5, "language": "en", "tab_edge": "left", "tab_monitor": "\\\\.\\DISPLAY2", "tab_ratio": 0.7, "tab_moved": 1790000000000, "tab_visible": false,
            "open_mode": "click", "open_delay_ms": 300, "close_delay_ms": 900, "tab_color": "#1D4ED8", "tab_opacity": 0.4, "panel_width": 480, "font_size": 18, "url_button": true}"##;
        let s = load("look", Some(old), true);
        assert_eq!((s.tab_edge.as_str(), s.tab_monitor.as_str(), s.tab_ratio, s.tab_moved, s.tab_visible, s.url_button), ("left", r"\\.\DISPLAY2", 0.7, 1790000000000, false, true));
    }

    #[test]
    fn new_installs_follow_the_system() {
        assert_eq!(load("new", None, false).language, "system");
        assert_eq!(load("chosen", Some(r#"{"version": 5, "language": "en"}"#), true).language, "en");
        assert_eq!(load("bad", Some(r#"{"version": 5, "language": "xx"}"#), true).language, "system");
    }
}
