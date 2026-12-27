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
