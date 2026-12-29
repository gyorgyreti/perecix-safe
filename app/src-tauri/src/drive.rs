//! For tests only (feature `drive`): commands on the standard input, one JSON in each line, answers on the output.
//! `{"window": "tab", "js": "..."}`, `{"windows": true}`, `{"pointer": [x, y, button is down]}` for the tab at the edge,
//! `{"menu": "panel"}` for what is chosen in the tray icon's menu.

use std::io::BufRead;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

/// Such an app never sees the user's own vault: without a folder of its own it does not start.
pub fn folder() -> std::path::PathBuf {
    std::env::var_os("PERECIX_SAFE_DATA").expect("PERECIX_SAFE_DATA: the folder of this trial").into()
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            println!("DRIVE {}", one(&app, &v));
        }
        app.exit(0);
    });
}

fn one(app: &AppHandle, v: &Value) -> Value {
    #[cfg(target_os = "macos")]
    if v["pair_sheet"] == true {
        let (tx, rx) = std::sync::mpsc::channel();
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            let _ = tx.send(accept_pair_sheet(&a));
        });
        return json!(rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap_or(false));
    }
    if v["windows"] == true {
        return app
            .webview_windows()
            .iter()
            .map(|(l, w)| {
                let (p, s) = (w.outer_position().unwrap_or_default(), w.outer_size().unwrap_or_default());
                (l.clone(), json!({ "visible": w.is_visible().unwrap_or(false), "at": [p.x, p.y, s.width, s.height] }))
            })
            .collect::<serde_json::Map<_, _>>()
            .into();
    }
    if let Some(p) = v["pointer"].as_array() {
        let at = |i: usize| p.get(i).and_then(Value::as_f64).unwrap_or(0.0);
        *perecix_tabs::window::POINTER.lock().unwrap() = Some((at(0), at(1), p.get(2) == Some(&Value::Bool(true))));
        return Value::Null;
    }
    let (tx, rx) = std::sync::mpsc::channel::<Value>();
    if let Some(id) = v["menu"].as_str() {
        let (a, id) = (app.clone(), id.to_string());
        let _ = app.run_on_main_thread(move || {
            crate::on_menu(&a, &id);
            let _ = tx.send(Value::Null);
        });
    } else if let (Some(js), Some(w)) = (v["js"].as_str(), v["window"].as_str().and_then(|l| app.get_webview_window(l))) {
        let _ = w.eval_with_callback(js, move |r| {
            let _ = tx.send(serde_json::from_str(&r).unwrap_or(Value::Null));
        });
    }
    rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap_or(json!({ "error": "no answer" }))
}

// Only this drive process's editor sheet, never a system-wide keystroke.
#[cfg(target_os = "macos")]
fn accept_pair_sheet(app: &AppHandle) -> bool {
    use objc2::{class, msg_send, runtime::AnyObject};
    use objc2_foundation::NSString;
    type Obj = *mut AnyObject;

    fn find(view: Obj, title: &str, button: bool) -> Obj {
        // AppKit owns the view hierarchy throughout this main-thread callback.
        unsafe {
            let class = if button { class!(NSButton) } else { class!(NSTextField) };
            let matches: bool = msg_send![view, isKindOfClass: class];
            if matches {
                let text: Obj = if button { msg_send![view, title] } else { msg_send![view, stringValue] };
                let equal: bool = msg_send![text, isEqualToString: &*NSString::from_str(title)];
                if equal { return view; }
            }
            let children: Obj = msg_send![view, subviews];
            let count: usize = msg_send![children, count];
            for index in 0..count {
                let child: Obj = msg_send![children, objectAtIndex: index];
                let found = find(child, title, button);
                if !found.is_null() { return found; }
            }
            std::ptr::null_mut()
        }
    }

    let Some(editor) = app.get_webview_window(crate::windows::EDITOR) else { return false };
    let Ok(window) = editor.ns_window() else { return false };
    unsafe {
        let sheet: Obj = msg_send![window as Obj, attachedSheet];
        if sheet.is_null() { return false; }
        let root: Obj = msg_send![sheet, contentView];
        if find(root, "Pair browser extension", false).is_null() { return false; }
        let allow = find(root, "Allow", true);
        if allow.is_null() { return false; }
        let _: () = msg_send![allow, performClick: std::ptr::null_mut::<AnyObject>()];
        true
    }
}
