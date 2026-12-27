//! The tab at the edge of the screen, with the list of the passwords in its panel. The windows are made by `perecix-tabs`, the
//! same way in every Perecix app.

use std::sync::atomic::Ordering;

use perecix_tabs::window::{self, Host, Look, Part, Spot};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow};

use crate::state::AppState;

struct Tab;

impl Host for Tab {
    fn spot(&self, app: &AppHandle) -> Spot {
        let st = app.state::<AppState>();
        let s = st.settings.lock();
        Spot { visible: s.tab_visible, edge: s.tab_edge.clone(), monitor: s.tab_monitor.clone(), ratio: s.tab_ratio, moved: s.tab_moved }
    }
    fn keep(&self, app: &AppHandle, new: Spot) {
        let st = app.state::<AppState>();
        {
            let mut s = st.settings.lock();
            (s.tab_edge, s.tab_monitor, s.tab_ratio, s.tab_moved) = (new.edge, new.monitor, new.ratio, new.moved);
        }
        st.save_settings();
        let _ = app.emit("settings-changed", ());
    }
    fn page(&self, part: Part) -> WebviewUrl {
        let view = match part {
            Part::Tab => window::TAB,
            Part::Panel => window::PANEL,
        };
        WebviewUrl::App(format!("index.html#{view}").into())
    }
    fn title(&self, _: &AppHandle, part: Part) -> String {
        if part == Part::Tab { tr!("Perecix Safe fül", "Perecix Safe tab") } else { "Perecix Safe" }.into()
    }
    fn width(&self) -> f64 {
        344.0
    }
    fn made(&self, w: &WebviewWindow) {
        let _ = w.set_content_protected(w.state::<AppState>().settings.lock().hide_from_capture);
    }
    fn pinned(&self, app: &AppHandle) -> bool {
        app.state::<AppState>().is_pinned()
    }
    fn closed(&self, app: &AppHandle) {
        app.state::<AppState>().pinned.store(false, Ordering::Relaxed);
    }
}

pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let shared = if cfg!(feature = "drive") { None } else { perecix_tabs::folder() };
    let folder = shared.unwrap_or_else(|| app.state::<AppState>().data_dir.join("tabs"));
    window::start(app, folder, "safe", 0, Tab)
}

/// From the tray icon's menu: the panel, with the keyboard in it. It stays open until it is closed.
pub fn toggle_panel(app: &AppHandle) {
    if !window::panel_open(app) {
        app.state::<AppState>().pinned.store(true, Ordering::Relaxed);
    }
    window::toggle(app);
}

#[tauri::command]
pub fn tab_look(app: AppHandle) -> Look {
    window::look(&app)
}
#[tauri::command]
pub fn tab_drag_start(app: AppHandle) {
    window::drag_start(&app);
}
#[tauri::command]
pub fn tab_drag_end(app: AppHandle) {
    window::drag_end(&app);
}
#[tauri::command]
pub fn tab_toggle(app: AppHandle) {
    window::toggle(&app);
}
#[tauri::command]
pub fn tab_close(app: AppHandle) {
    window::hide_panel(&app);
}
#[tauri::command]
pub fn tab_height(app: AppHandle, h: f64) {
    window::panel_height(&app, h);
}
#[tauri::command]
pub fn panel_pin(st: State<AppState>, pinned: bool) {
    st.pinned.store(pinned, Ordering::Relaxed);
}
#[tauri::command]
pub fn panel_pinned(st: State<AppState>) -> bool {
    st.is_pinned()
}
