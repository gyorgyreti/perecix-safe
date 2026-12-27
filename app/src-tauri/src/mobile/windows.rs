//! Android has a single window (the editor); the floating padlock and its panel (panel.rs) take over the
//! place of the tab and the panel.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const EDITOR: &str = "editor";

pub fn open_editor(app: &AppHandle, route: Option<&str>) {
    let url = match route {
        Some(r) => format!("index.html#editor/{r}"),
        None => "index.html#editor".to_string(),
    };
    if let Some(w) = app.get_webview_window(EDITOR) {
        if let Some(r) = route {
            let _ = tauri::Emitter::emit(&w, "navigate", r.to_string());
        }
        return;
    }
    let _ = WebviewWindowBuilder::new(app, EDITOR, WebviewUrl::App(url.into())).build();
}

/// Gives the window to a screen that Android has opened by itself.
#[cfg(target_os = "android")]
pub fn attach_editor(app: &AppHandle, activity_id: i32) {
    if let Err(e) = WebviewWindowBuilder::new(app, EDITOR, WebviewUrl::App("index.html#editor".into())).activity_id(activity_id).build() {
        log::error!("the window can't be opened again: {e}");
    }
}

pub fn apply_capture_protection(_app: &AppHandle) {}
