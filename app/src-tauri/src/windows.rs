//! The editor window, and hiding the windows from screenshots. (The tab and its panel: tab.rs.)

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::state::AppState;

pub const EDITOR: &str = "editor";

pub fn open_editor(app: &AppHandle, route: Option<&str>) {
    if let Some(w) = app.get_webview_window(EDITOR) {
        let was_closed = !w.is_visible().unwrap_or(true) || w.is_minimized().unwrap_or(false);
        let _ = w.unminimize();
        let _ = w.show();
        to_front(&w);
        if was_closed {
            let _ = w.emit("editor-opened", ());
        }
        if let Some(r) = route {
            let _ = w.emit("navigate", r.to_string());
        }
        return;
    }
    let url = format!("index.html#editor{}", route.map(|r| format!("/{r}")).unwrap_or_default());
    let protect = app.state::<AppState>().settings.lock().hide_from_capture;
    let built = WebviewWindowBuilder::new(app, EDITOR, WebviewUrl::App(url.into()))
        .title("Perecix Safe")
        .inner_size(1180.0, 760.0)
        .min_inner_size(820.0, 560.0)
        .center()
        .content_protected(protect)
        .build();
    if let Ok(w) = built {
        let w2 = w.clone();
        w.on_window_event(move |ev| {
            if let WindowEvent::CloseRequested { api, .. } = ev {
                // The app goes on running in the tray, only the window disappears.
                api.prevent_close();
                let _ = w2.hide();
            }
        });
        to_front(&w);
    }
}

fn to_front(w: &WebviewWindow) {
    let _ = w.set_focus();
    // macOS does not always let the app come forward (e.g. while a password field of another one is being typed into): the
    // window should be on top even then.
    #[cfg(target_os = "macos")]
    {
        let w2 = w.clone();
        let _ = w.run_on_main_thread(move || {
            if let Ok(p) = w2.ns_window() {
                let _: () = unsafe { objc2::msg_send![p as *mut objc2::runtime::AnyObject, orderFrontRegardless] };
            }
        });
    }
}

/// Turns the protection against screenshots and sharing on or off on every open window.
pub fn apply_capture_protection(app: &AppHandle) {
    let protect = app.state::<AppState>().settings.lock().hide_from_capture;
    for w in app.webview_windows().values() {
        let _ = w.set_content_protected(protect);
    }
}
