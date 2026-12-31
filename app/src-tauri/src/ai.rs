//! What an AI may ask for (MCP): that the content of files be saved in the vault. The AI starts `george-safe-bridge mcp`,
//! which passes its calls on to here, one JSON line there and one back.
//!
//! Security:
//! - the AI gives only the places of the files, and gets back only whether they were saved: never what is in them, and
//!   nothing about what the vault holds;
//! - it can only add: there is no call that reads, changes or deletes an entry;
//! - nothing is saved, and no original is deleted, until the user says so in the editor window.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use vault_core::model::CustomField;
use vault_core::{keys, Entry, Vault};
use zeroize::Zeroizing;

use crate::commands::with_vault;
use crate::state::{persist, AppState};

/// The longest that one call waits: AI programs give up on a call after a while.
const LONGEST: Duration = Duration::from_secs(50);
/// A question nobody has answered for this long is dropped when the next one comes.
const OLD: Duration = Duration::from_secs(60 * 60);
const MAX_FILES: usize = 10;
const MAX_ASKS: usize = 10;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AskFile {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Waiting,
    Declined,
    /// Saved, and the user is asked about the original files
    Saved,
    Deleted,
    Kept,
}

struct Ask {
    id: String,
    client: String,
    title: String,
    files: Vec<AskFile>,
    state: State,
    /// The saved entry
    entry: String,
    at: Instant,
}

static ASKS: Mutex<Vec<Ask>> = Mutex::new(Vec::new());
static ANSWERED: Condvar = Condvar::new();
static SERVER: Mutex<Option<tauri::async_runtime::JoinHandle<()>>> = Mutex::new(None);

type Res<T> = Result<T, String>;

// ---------------------------------------------------------------------------
// What the AI asks for (its answers are in English, they are for a program)
// ---------------------------------------------------------------------------

/// Characters that could make a text look like another one on the screen.
fn odd(c: char) -> bool {
    c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

fn tidy(s: &str, longest: usize) -> String {
    s.chars().filter(|c| !odd(*c)).take(longest).collect::<String>().trim().to_string()
}

/// A plain file on this computer. A network path is not even looked at: Windows would sign in to that computer.
fn look(path: &str) -> Res<AskFile> {
    let b = path.as_bytes();
    let whole = if cfg!(windows) { b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/') && !path[2..].contains(':') } else { path.starts_with('/') };
    if !whole || path.chars().any(odd) {
        return Err(format!("Give the full path of a file on this computer: {path}"));
    }
    let p = PathBuf::from(path);
    let m = std::fs::symlink_metadata(&p).map_err(|e| format!("{path}: {e}"))?;
    if !m.is_file() {
        return Err(format!("{path}: not a plain file"));
    }
    if m.len() == 0 {
        return Err(format!("{path}: the file is empty"));
    }
    if m.len() > keys::MAX_FILE as u64 {
        return Err(format!("{path}: the file is too large, {} KB at most", keys::MAX_FILE / 1024));
    }
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    Ok(AskFile { path: p, name, size: m.len() })
}

/// Puts the question before the user. The same one asked again is not a new one.
fn request(client: &str, args: &Value) -> Res<(String, bool)> {
    let title = tidy(args["title"].as_str().unwrap_or_default(), 100);
    if title.is_empty() {
        return Err("title is missing: the name of the new entry".into());
    }
    let paths: Vec<&str> = args["paths"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    if paths.is_empty() || paths.len() > MAX_FILES {
        return Err(format!("paths: 1 to {MAX_FILES} files"));
    }
    let mut files: Vec<AskFile> = Vec::new();
    for p in paths {
        let f = look(p)?;
        if files.iter().any(|x| x.name == f.name) {
            return Err(format!("Two of the files have the same name: {}. Ask for them separately.", f.name));
        }
        files.push(f);
    }
    let client = match tidy(client, 60) {
        c if c.is_empty() => "?".into(),
        c => c,
    };
    let mut asks = ASKS.lock();
    asks.retain(|a| a.at.elapsed() < OLD);
    if let Some(a) = asks.iter().find(|a| a.state == State::Waiting && a.client == client && a.title == title && a.files == files) {
        return Ok((a.id.clone(), false));
    }
    if asks.iter().filter(|a| a.state == State::Waiting).count() >= MAX_ASKS {
        return Err("Too many requests are waiting for the user already.".into());
    }
    let id = Entry::new("").id;
    asks.push(Ask { id: id.clone(), client, title, files, state: State::Waiting, entry: String::new(), at: Instant::now() });
    Ok((id, true))
}

/// Waits for the user's answer, and tells it.
fn answer(id: &str, longest: Duration, locked: impl Fn() -> bool) -> Res<Value> {
    let until = Instant::now() + longest;
    let mut asks = ASKS.lock();
    loop {
        let state = asks.iter().find(|a| a.id == id).map(|a| a.state).ok_or("There is no such request (any more).")?;
        let originals = match state {
            State::Waiting if ANSWERED.wait_until(&mut asks, until).timed_out() => {
                drop(asks);
                let why = if locked() { "Perecix Safe is locked. The user has to unlock it, then decide in its window." } else { "The user has not decided yet, in the window of Perecix Safe." };
                return Ok(json!({ "state": "waiting", "request": id, "why": why, "next": "wait_for_save" }));
            }
            State::Waiting => continue,
            State::Declined => return Ok(json!({ "state": "declined", "why": "The user does not want to save this. Do not ask again unless they tell you to." })),
            State::Saved => "Perecix Safe is asking the user whether to delete them. Do not delete them yourself.",
            State::Deleted => "The user has had them deleted.",
            State::Kept => "They are where they were.",
        };
        return Ok(json!({ "state": "saved", "request": id, "original_files": originals }));
    }
}

fn call(app: &AppHandle, client: &str, tool: &str, args: &Value) -> Res<Value> {
    let st = app.state::<AppState>();
    if !st.settings.lock().ai_enabled {
        return Err("The user has switched off the AI connection in Perecix Safe.".into());
    }
    let locked = || !st.is_unlocked();
    match tool {
        "save_files" => {
            if !st.vault_path.exists() {
                return Err("Perecix Safe has no vault yet. The user has to create one first.".into());
            }
            let (id, new) = request(client, args)?;
            if new {
                crate::windows::open_editor(app, None);
                let _ = app.emit("ai-ask", ());
            }
            answer(&id, LONGEST, locked)
        }
        "wait_for_save" => answer(args["request"].as_str().unwrap_or_default(), LONGEST, locked),
        _ => Err(format!("Unknown tool: {tool}")),
    }
}

// ---------------------------------------------------------------------------
// The channel
// ---------------------------------------------------------------------------

/// At the app's start and when the setting changes.
pub fn apply(app: &AppHandle) {
    let enabled = app.state::<AppState>().settings.lock().ai_enabled;
    let mut srv = SERVER.lock();
    if !enabled {
        if let Some(h) = srv.take() {
            h.abort();
        }
        ASKS.lock().clear();
        ANSWERED.notify_all();
        let _ = app.emit("ai-ask", ());
    } else if srv.is_none() {
        let app = app.clone();
        *srv = Some(tauri::async_runtime::spawn(async move {
            let at = crate::bridge::endpoint(&app, "perecix-safe-mcp", "mcp.sock");
            // A trial never listens in the place of the user's own app.
            #[cfg(feature = "drive")]
            let at = std::env::var("PERECIX_SAFE_CHANNEL").map(Into::into).unwrap_or(at);
            if let Err(e) = crate::bridge::serve(at, move |c| one(app.clone(), c)).await {
                log::error!("the channel of the AIs has stopped: {e}");
            }
        }));
    }
}

/// One call: a line there, a line back.
async fn one<S: AsyncRead + AsyncWrite + Send + Unpin + 'static>(app: AppHandle, stream: S) {
    let mut both = BufReader::new(stream);
    let mut line = String::new();
    // Longer than this is not a call, and one that says nothing does not hold a place.
    let read = tokio::time::timeout(Duration::from_secs(10), (&mut both).take(100_000).read_line(&mut line)).await;
    if !matches!(read, Ok(Ok(n)) if n > 0) {
        return;
    }
    let done = tauri::async_runtime::spawn_blocking(move || {
        let m: Value = serde_json::from_str(&line).map_err(|_| "not a call".to_string())?;
        call(&app, m["client"].as_str().unwrap_or_default(), m["tool"].as_str().unwrap_or_default(), &m["args"])
    })
    .await;
    let out = match done {
        Ok(Ok(v)) => json!({ "value": v }),
        Ok(Err(e)) => json!({ "error": e }),
        Err(_) => json!({ "error": "Perecix Safe had an error." }),
    };
    let _ = both.get_mut().write_all(format!("{out}\n").as_bytes()).await;
    let _ = both.get_mut().flush().await;
    // It is read before the channel is closed.
    let _ = tokio::time::timeout(Duration::from_secs(5), both.read_u8()).await;
}

// ---------------------------------------------------------------------------
// What the user decides, in the editor window
// ---------------------------------------------------------------------------

/// The program an AI has to start, with `mcp` after it.
#[tauri::command]
pub fn ai_command() -> String {
    crate::bridge::bridge_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
}

#[derive(Serialize)]
pub struct AskView {
    id: String,
    client: String,
    title: String,
    files: Vec<AskFile>,
    /// Saved already: the question is about the original files
    saved: bool,
}

/// The first question that waits for the user.
#[tauri::command]
pub fn ai_ask() -> Option<AskView> {
    let asks = ASKS.lock();
    let a = asks.iter().find(|a| matches!(a.state, State::Waiting | State::Saved))?;
    Some(AskView { id: a.id.clone(), client: a.client.clone(), title: a.title.clone(), files: a.files.clone(), saved: a.state == State::Saved })
}

fn asked(id: &str, state: State) -> Res<(Vec<AskFile>, String)> {
    let asks = ASKS.lock();
    let a = asks.iter().find(|a| a.id == id && a.state == state).ok_or(tr!("Ez a kérés már nem él.", "This request is no longer open."))?;
    Ok((a.files.clone(), a.entry.clone()))
}

fn answered(app: &AppHandle, id: &str, f: impl FnOnce(&mut Ask)) {
    if let Some(a) = ASKS.lock().iter_mut().find(|a| a.id == id) {
        f(a);
    }
    ANSWERED.notify_all();
    let _ = app.emit("ai-ask", ());
}

fn read(path: &Path) -> std::io::Result<Zeroizing<Vec<u8>>> {
    // Room for the largest one at once: a growing buffer would leave copies behind.
    let mut b = Zeroizing::new(Vec::with_capacity(keys::MAX_FILE + 2));
    std::fs::File::open(path)?.take(keys::MAX_FILE as u64 + 1).read_to_end(&mut b)?;
    Ok(b)
}

fn entry(title: &str, files: &[AskFile]) -> Res<Entry> {
    let title = title.trim();
    if title.is_empty() {
        return Err(tr!("A megnevezés kötelező.", "A name is required.").into());
    }
    let mut fields = Vec::new();
    for f in files {
        let bytes = read(&f.path).map_err(|e| format!("{}: {e}", f.name))?;
        if bytes.is_empty() {
            return Err(trf!("{}: a fájl üres.", "{}: the file is empty.", f.name));
        }
        fields.push(CustomField { name: f.name.clone(), value: keys::encode_file(&f.name, &bytes), hidden: true });
    }
    let mut e = Entry::new(title);
    e.kind = keys::KIND.into();
    e.custom_fields = keys::normalize(fields).map_err(|e| e.to_string())?;
    Ok(e)
}

#[tauri::command]
pub async fn ai_save(app: AppHandle, id: String, title: String) -> Res<()> {
    let st = app.state::<AppState>();
    let (files, _) = asked(&id, State::Waiting)?;
    let e = entry(&title, &files)?;
    let saved = e.id.clone();
    with_vault(&st, |v| {
        keys::check_total(&v.data, &e).map_err(|e| e.to_string())?;
        v.data.upsert(e);
        Ok(())
    })?;
    if let Err(e) = persist(&app) {
        // It is not on the disk, so it must not look as if it were saved.
        let _ = with_vault(&st, |v| {
            v.data.entries.retain(|x| x.id != saved);
            Ok(())
        });
        return Err(e);
    }
    answered(&app, &id, |a| {
        a.state = State::Saved;
        a.title = title.trim().into();
        a.entry = saved;
    });
    Ok(())
}

#[tauri::command]
pub fn ai_decline(app: AppHandle, id: String) {
    answered(&app, &id, |a| {
        if a.state == State::Waiting {
            a.state = State::Declined;
        }
    });
}

/// Deletes the files whose every byte is in the entry, as it was read back from the vault's file on the disk.
fn delete_originals(files: &[AskFile], kept: &Entry) -> Res<()> {
    let mut left = Vec::new();
    for f in files {
        let done = match read(&f.path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
            Ok(b) if kept.custom_fields.iter().any(|x| keys::parse_file(&x.value).is_some_and(|k| *k.bytes == *b)) => std::fs::remove_file(&f.path).map_err(|e| e.to_string()),
            Ok(_) => Err(tr!("a fájl a mentés óta megváltozott", "the file has changed since it was saved").to_string()),
        };
        if let Err(e) = done {
            left.push(format!("{}: {e}", f.name));
        }
    }
    if left.is_empty() { Ok(()) } else { Err(trf!("Nem törlődött: {}", "Not deleted: {}", left.join("; "))) }
}

#[tauri::command]
pub async fn ai_originals(app: AppHandle, id: String, delete: bool) -> Res<()> {
    let st = app.state::<AppState>();
    let (files, saved) = asked(&id, State::Saved)?;
    if delete {
        let key = with_vault(&st, |v| Ok(v.export_key()))?;
        let bytes = std::fs::read(&st.vault_path).map_err(|e| e.to_string())?;
        let disk = Vault::open_with_key(&bytes, &key).map_err(|e| e.to_string())?;
        let kept = disk.data.get(&saved).ok_or(tr!("A bejegyzés már nincs a széfben, ezért a fájlok maradnak.", "The entry is no longer in the vault, so the files stay."))?;
        delete_originals(&files, kept)?;
    }
    answered(&app, &id, |a| a.state = if delete { State::Deleted } else { State::Kept });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("perecix-safe-ai-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn only_a_plain_file_of_this_computer() {
        let d = folder("look");
        let f = d.join("sample.key");
        std::fs::write(&f, "made up").unwrap();
        assert_eq!(look(f.to_str().unwrap()).unwrap(), AskFile { path: f.clone(), name: "sample.key".into(), size: 7 });
        std::fs::write(d.join("empty"), "").unwrap();
        std::fs::write(d.join("large"), vec![1; keys::MAX_FILE + 1]).unwrap();
        for bad in [d.clone(), d.join("missing"), d.join("empty"), d.join("large")] {
            assert!(look(bad.to_str().unwrap()).is_err(), "{bad:?}");
        }
        for bad in ["", "sample.key", r"\\computer\share\a.key", "//computer/share/a.key", r"\\?\C:\a.key", r"\\.\pipe\a", "C:a.key", "C:\\a.key:hidden"] {
            if cfg!(windows) || !bad.starts_with('/') {
                assert!(look(bad).unwrap_err().starts_with("Give the full path"), "{bad}");
            }
        }
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_question_and_its_answer() {
        let d = folder("ask");
        let f = d.join("a.key");
        std::fs::write(&f, "made up").unwrap();
        let args = json!({ "title": "Sample\u{202e} key\n", "paths": [f.to_str().unwrap()] });
        let (id, new) = request("Some AI", &args).unwrap();
        assert!(new);
        assert_eq!(request("Some AI", &args).unwrap(), (id.clone(), false));
        assert_eq!(ASKS.lock().iter().find(|a| a.id == id).unwrap().title, "Sample key");
        assert!(request("Some AI", &json!({ "title": "x", "paths": [] })).is_err());
        assert!(request("Some AI", &json!({ "title": " ", "paths": [f.to_str().unwrap()] })).is_err());
        let state = |s| {
            ASKS.lock().iter_mut().find(|a| a.id == id).unwrap().state = s;
            answer(&id, Duration::ZERO, || true).unwrap()["state"].clone()
        };
        assert_eq!([state(State::Waiting), state(State::Declined), state(State::Saved), state(State::Kept)], ["waiting", "declined", "saved", "saved"]);
        assert!(answer("nothing", Duration::ZERO, || false).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn only_what_is_saved_is_deleted() {
        let d = folder("delete");
        let binary: Vec<u8> = (0..=255).collect();
        std::fs::write(d.join("a.key"), &binary).unwrap();
        std::fs::write(d.join("b.txt"), "made up\r\n").unwrap();
        let files: Vec<AskFile> = ["a.key", "b.txt"].iter().map(|n| look(d.join(n).to_str().unwrap()).unwrap()).collect();
        let e = entry(" Sample ", &files).unwrap();
        assert!(e.title == "Sample" && e.is_keys() && !e.on_tab && e.custom_fields.iter().all(|f| f.hidden));
        assert_eq!(*keys::parse_file(&e.custom_fields[0].value).unwrap().bytes, binary);
        std::fs::write(d.join("b.txt"), "changed since").unwrap();
        assert!(delete_originals(&files, &e).unwrap_err().contains("b.txt"));
        assert!(!d.join("a.key").exists() && d.join("b.txt").exists());
        std::fs::write(d.join("b.txt"), "made up\r\n").unwrap();
        delete_originals(&files, &e).unwrap();
        assert!(!d.join("b.txt").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
}
