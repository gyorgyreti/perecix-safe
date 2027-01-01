//! Other programs of this computer may read a value from the vault, if the user has connected them. One JSON line there and one
//! back for each question; the whole of it is described in the README ("Connecting an app").
//!
//! Security:
//! - only from this computer (a named pipe that refuses the network, a socket only the user can open). While it is turned off,
//!   the only answer is that it is off; Perecix Scripts may ask the user to connect it, and that turns it on;
//! - who asks is told by the operating system at every question (`caller`), never by the one who asks;
//! - an app that no ordinary program can get into may read what the user has allowed it; about any other one the user is asked
//!   at every reading, or for the time they choose;
//! - a locked vault gives out nothing, and what was allowed for a time ends when it is locked;
//! - what may be read, and what was, is kept sealed with the vault's key (`vault_core::access`).

use std::time::{Duration, Instant};

use caller::Channel;
use parking_lot::{Condvar, Mutex};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
#[cfg(feature = "drive")]
use vault_core::access::Level;
use vault_core::access::{self, Access, Caller, Script, Use, Verdict, Why};
use vault_core::{now_ms, Entry, Vault};
use zeroize::Zeroizing;

use crate::state::AppState;

/// One question waits this long for the user, then the program has to ask again.
const WAIT: Duration = Duration::from_millis(400);
/// Nobody has asked again for this long: the program is gone, and the question with it.
const GONE: Duration = Duration::from_secs(10);
/// An app that was refused can't put the same window before the user again and again.
const QUIET: Duration = Duration::from_secs(10 * 60);
/// A program may go on using what it has read while the vault is locked, but not longer than this.
const LONGEST_COPY: Duration = Duration::from_secs(24 * 60 * 60);
const MOST_ASKS: usize = 5;
const MOST_COPIES: usize = 200;

type Res<T> = Result<T, String>;
/// A word for the program that asked, and a text for people.
type Bad = (&'static str, String);

#[derive(Clone, PartialEq)]
struct Want {
    who: Caller,
    script: Option<Script>,
    entry: String,
    field: String,
}

struct Ask {
    id: String,
    want: Want,
    why: Why,
    title: String,
    fields: Vec<String>,
    declined: bool,
    seen: Instant,
}

/// Allowed by the user for a time, of an app that is asked about otherwise.
struct Pass {
    app: String,
    entry: String,
    field: String,
    until: Option<Instant>,
    once: bool,
}

/// Something that was read, and which the program may use again while the vault is locked.
struct Copy {
    ticket: String,
    want: Want,
    title: String,
    hash: [u8; 32],
    until: Instant,
    /// When the vault was locked it was still allowed, and the value was still the same.
    good: bool,
}

#[derive(Default)]
struct Now {
    asks: Vec<Ask>,
    passes: Vec<Pass>,
    copies: Vec<Copy>,
    refused: Vec<(String, Instant)>,
    /// Used while the vault was locked: into the list at the next chance.
    late: Vec<Use>,
}

static NOW: Mutex<Now> = Mutex::new(Now { asks: Vec::new(), passes: Vec::new(), copies: Vec::new(), refused: Vec::new(), late: Vec::new() });
static ANSWERED: Condvar = Condvar::new();
static SERVER: Mutex<Option<tauri::async_runtime::JoinHandle<()>>> = Mutex::new(None);

// ---------------------------------------------------------------------------
// What is kept
// ---------------------------------------------------------------------------

fn file(st: &AppState) -> std::path::PathBuf {
    st.data_dir.join("access.sealed")
}

/// What was sealed with another key can't be read any more: the user is asked again about everything.
pub fn load(st: &AppState, v: &Vault) -> Access {
    std::fs::read(file(st)).ok().and_then(|b| Access::open(v, &b).map_err(|e| log::warn!("the permissions of the apps can't be read: {e}")).ok()).unwrap_or_default()
}

pub fn save(st: &AppState, v: &Vault, a: &Access) -> Res<()> {
    let b = a.seal(v).map_err(|e| e.to_string())?;
    crate::store::write_atomic(&file(st), &b, false).map_err(|e| trf!("Mentés sikertelen: {e}", "Saving failed: {e}"))
}

/// Under the lock of the vault, so there is only one at a time.
fn change<T>(app: &AppHandle, f: impl FnOnce(&Vault, &mut Access) -> Res<T>) -> Res<T> {
    let st = app.state::<AppState>();
    let g = st.vault.lock();
    let v = g.as_ref().ok_or(tr!("A széf zárolva van.", "The vault is locked."))?;
    let mut a = load(&st, v);
    a.uses.append(&mut NOW.lock().late);
    let out = f(v, &mut a)?;
    save(&st, v, &a)?;
    Ok(out)
}

fn hash(v: &str) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(v.as_bytes()).into()
}

/// Right before the vault is locked: which copies may be used until it is unlocked again.
pub fn before_lock(st: &AppState, v: &Vault) {
    let a = load(st, v);
    let mut now = NOW.lock();
    now.passes.clear();
    now.copies.retain(|c| c.until > Instant::now());
    for c in &mut now.copies {
        let w = &c.want;
        let same = v.data.active().find(|e| e.id == w.entry).and_then(|e| access::value(e, &w.field)).is_some_and(|v| hash(&v) == c.hash);
        c.good = same && matches!(a.decide(&w.who, w.script.as_ref(), &w.entry, &w.field, now_ms()), Verdict::Allowed(_));
    }
}

// ---------------------------------------------------------------------------
// What a program asks
// ---------------------------------------------------------------------------

fn tidy(s: &str, longest: usize) -> String {
    let odd = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
    s.chars().filter(|c| !odd(*c)).take(longest).collect::<String>().trim().to_string()
}

fn script(who: &Caller, m: &Value) -> Result<Option<Script>, Bad> {
    if !who.scripts {
        return Ok(None);
    }
    let get = |k: &str| tidy(m["script"][k].as_str().unwrap_or_default(), 100);
    let s = Script { id: get("id"), name: get("name"), hash: get("hash") };
    if s.id.is_empty() || s.name.is_empty() || s.hash.len() != 64 {
        return Err(("bad-question", "Which script asks is missing.".into()));
    }
    Ok(Some(s))
}

fn locked(who: &Caller, script: Option<&Script>, m: &Value) -> Value {
    let mut now = NOW.lock();
    let ticket = m["copy"].as_str().unwrap_or_default();
    let mine = now.copies.iter().find(|c| !ticket.is_empty() && c.ticket == ticket && c.good && c.until > Instant::now() && c.want.who == *who && c.want.script.as_ref() == script);
    let used = mine.map(|c| Use { at: now_ms(), app: who.name.clone(), script: script.map(|s| s.name.clone()).unwrap_or_default(), entry: c.title.clone(), field: c.want.field.clone() });
    let copy = used.is_some();
    now.late.extend(used);
    json!({ "state": "waiting", "why": "locked", "copy": copy })
}

fn answer(app: &AppHandle, who: Caller, m: &Value) -> Result<Value, Bad> {
    let st = app.state::<AppState>();
    if !st.vault_path.exists() {
        return Err(("no-vault", "There is no vault yet.".into()));
    }
    let (on, wanted) = (st.settings.lock().apps_enabled, m["want"].as_str().unwrap_or_default());
    // The user may turn it on from Perecix Scripts too, by connecting it. Any other app can't even ask.
    if !on && !(who.scripts && wanted == "connect") {
        return Err(("off", "The user has turned this off in Perecix Safe.".into()));
    }
    if m["v"] != 1 {
        return Err(("version", "This Perecix Safe knows only version 1 of the questions.".into()));
    }
    if caller::runs_anything(&who.path) {
        return Err(("not-an-app", format!("{} runs whatever it is given, so it can't be connected.", who.name)));
    }
    // These two are about the app itself, not about one of its scripts.
    let script = if matches!(wanted, "status" | "connect") { None } else { script(&who, m)? };
    if !st.is_unlocked() {
        let r = locked(&who, script.as_ref(), m);
        if r["copy"] != true && m["show"] == true {
            crate::windows::open_editor(app, None);
            let _ = app.emit("apps-waits", script.map_or(who.name, |s| s.name));
        }
        return Ok(r);
    }
    match wanted {
        "status" => status(&st, &who),
        "connect" => connect(app, who, on, m["show"] == true),
        "value" => value(app, who, script, m),
        // Which fields it could read now without a question. Nothing is asked and nothing is shown.
        "allowed" => {
            let g = st.vault.lock();
            let v = g.as_ref().ok_or(("locked", String::new()))?;
            let a = load(&st, v);
            let e = access::find(&v.data, m["entry"].as_str().unwrap_or_default()).ok();
            let ok = |e: &Entry, f: &String| matches!(a.decide(&who, script.as_ref(), &e.id, f, now_ms()), Verdict::Allowed(_));
            let fields: Vec<String> = e.map(|e| access::fields(e).into_iter().filter(|f| ok(e, f)).collect()).unwrap_or_default();
            // The only key of an entry can be asked for as its password too.
            let only = e.and_then(access::only_key).filter(|f| fields.contains(f)).map(|_| "password");
            Ok(json!({ "state": "allowed", "fields": fields.iter().map(|f| f.strip_prefix("custom:").unwrap_or(f)).chain(only).collect::<Vec<_>>() }))
        }
        _ => Err(("bad-question", "want: value, allowed, status or connect".into())),
    }
}

fn weaker(who: &Caller) -> Bad {
    ("changed", format!("{} runs with fewer rights than when it was connected, so it gets nothing.", who.name))
}

/// Whether the app that asks is connected, and what it may read. About other apps it learns nothing.
fn status(st: &AppState, who: &Caller) -> Result<Value, Bad> {
    let g = st.vault.lock();
    let v = g.as_ref().ok_or(("locked", String::new()))?;
    let a = load(st, v);
    let Some(me) = a.app(&who.key) else { return Ok(json!({ "state": "status", "connected": false, "expired": false })) };
    if who.level < me.level {
        return Err(weaker(who));
    }
    let now = now_ms();
    let may = |g: &&access::Grant| g.app == who.key && (g.expires == 0 || g.expires > now);
    let title = |id: &str| v.data.active().find(|e| e.id == id).map(|e| e.title.clone());
    let reads: Vec<Value> = a
        .grants
        .iter()
        .filter(may)
        .filter_map(|g| Some(json!({ "script": g.script.as_ref().map(|s| &s.name), "entry": title(&g.entry)?, "fields": g.fields.iter().map(|f| f.strip_prefix("custom:").unwrap_or(f)).collect::<Vec<_>>(), "expires": g.expires, "last_used": g.last_used })))
        .collect();
    let expired = me.expires != 0 && me.expires <= now;
    Ok(json!({ "state": "status", "connected": !expired, "expired": expired, "expires": me.expires, "reads": reads }))
}

/// Asks the user to connect the app, before it wants to read anything. `again`: they have just pressed a button for it.
fn connect(app: &AppHandle, who: Caller, on: bool, again: bool) -> Result<Value, Bad> {
    let st = app.state::<AppState>();
    let verdict = {
        let g = st.vault.lock();
        let Some(v) = g.as_ref() else { return Ok(json!({ "state": "waiting", "why": "locked", "copy": false })) };
        load(&st, v).decide(&who, None, "", "", now_ms())
    };
    match verdict {
        Verdict::Weaker => return Err(weaker(&who)),
        Verdict::Ask(Why::Connect) => {}
        _ if on => return Ok(json!({ "state": "connected" })),
        _ => {}
    }
    // Scripts can't send this, only the button in Perecix Scripts, so it may be asked again at once after a no.
    if again && who.scripts {
        let mut now = NOW.lock();
        now.refused.retain(|r| r.0 != who.key);
        now.asks.retain(|a| !(a.declined && a.why == Why::Connect && a.want.who.key == who.key));
    }
    ask(app, Want { who, script: None, entry: String::new(), field: String::new() }, Why::Connect, String::new(), Vec::new())
}

fn value(app: &AppHandle, who: Caller, script: Option<Script>, m: &Value) -> Result<Value, Bad> {
    let st = app.state::<AppState>();
    let (name, wanted) = (tidy(m["entry"].as_str().unwrap_or_default(), 300), m["field"].as_str().unwrap_or("password"));
    let (want, why, title, fields) = {
        let g = st.vault.lock();
        let Some(v) = g.as_ref() else { return Ok(json!({ "state": "waiting", "why": "locked", "copy": false })) };
        let mut a = load(&st, v);
        // An app that is not connected learns nothing about what there is in the vault.
        let known = a.app(&who.key).is_some();
        let found = access::find(&v.data, &name).map_err(|w| {
            let t = if w == "no-entry" { "There is no such entry in Perecix Safe" } else { "Perecix Safe has more than one entry with this name" };
            (w, format!("{t}: {name}"))
        });
        let found = found.and_then(|e| access::field(e, wanted).map(|f| (e, f)).ok_or_else(|| {
            if e.is_keys() && wanted.trim() == "password" && e.custom_fields.iter().any(|f| !f.value.is_empty()) {
                return ("which-key", format!("This entry of Perecix Safe has more than one key in it, so the name of the key is needed too: {name}"));
            }
            ("no-field", format!("This entry has no {}: {name}", tidy(wanted, 60)))
        }));
        let (e, field) = match found {
            Ok(x) => (Some(x.0), x.1),
            Err(b) if known => return Err(b),
            Err(_) => (None, String::new()),
        };
        let want = Want { who, script, entry: e.map(|e| e.id.clone()).unwrap_or_default(), field };
        let (who, s) = (&want.who, want.script.as_ref());
        let verdict = a.decide(who, s, &want.entry, &want.field, now_ms());
        let passed = verdict == Verdict::Ask(Why::Every) && pass(&want);
        match (verdict, e) {
            (Verdict::Weaker, _) => return Err(weaker(who)),
            (v2, Some(e)) if passed || matches!(v2, Verdict::Allowed(_)) => {
                let out = access::value(e, &want.field).ok_or(("no-text", format!("This is not a text: {name}, {wanted}")))?;
                a.uses.append(&mut NOW.lock().late);
                a.used(who, s, e, &want.field, now_ms());
                // What can't be written into the list is not given out.
                save(&st, v, &a).map_err(|e| ("error", e))?;
                let days = a.ends_soon(who, s, &e.id, now_ms());
                let ticket = if passed || want.field == "code" { None } else { Some(copy(&want, &e.title, &out)) };
                drop(g);
                let _ = app.emit("apps-changed", ());
                return Ok(json!({ "state": "value", "value": out.as_str(), "days": days, "copy": ticket }));
            }
            (Verdict::Ask(why), _) => {
                let fields = e.map(access::fields).unwrap_or_default();
                (want, why, e.map(|e| e.title.clone()).unwrap_or(name), fields)
            }
            _ => return Err(("no-entry", String::new())),
        }
    };
    ask(app, want, why, title, fields)
}

/// Whether the user has allowed it for a time.
fn pass(w: &Want) -> bool {
    let mut now = NOW.lock();
    now.passes.retain(|p| p.until.is_none_or(|u| u > Instant::now()));
    let Some(i) = now.passes.iter().position(|p| p.app == w.who.key && p.entry == w.entry && p.field == w.field) else { return false };
    if now.passes[i].once {
        now.passes.remove(i);
    }
    true
}

fn copy(w: &Want, title: &str, v: &str) -> String {
    let ticket = Entry::new("").id;
    let mut now = NOW.lock();
    now.copies.retain(|c| c.until > Instant::now() && c.want != *w);
    if now.copies.len() >= MOST_COPIES {
        now.copies.remove(0);
    }
    now.copies.push(Copy { ticket: ticket.clone(), want: w.clone(), title: title.into(), hash: hash(v), until: Instant::now() + LONGEST_COPY, good: false });
    ticket
}

/// Puts the question before the user, or looks what they have said. The program asks again until there is an answer.
fn ask(app: &AppHandle, want: Want, why: Why, title: String, fields: Vec<String>) -> Result<Value, Bad> {
    let mut now = NOW.lock();
    let same = |a: &Ask| a.why == why && if why == Why::Connect { a.want.who.key == want.who.key } else { a.want == want };
    let declined = || Ok(json!({ "state": "declined" }));
    now.refused.retain(|r| r.1.elapsed() < QUIET);
    if why == Why::Connect && now.refused.iter().any(|r| r.0 == want.who.key) {
        return declined();
    }
    let full = now.asks.len() >= MOST_ASKS;
    let new = match now.asks.iter_mut().find(|a| same(a)) {
        Some(a) if a.declined => {
            let id = a.id.clone();
            now.asks.retain(|a| a.id != id);
            return declined();
        }
        Some(a) => {
            a.seen = Instant::now();
            false
        }
        None if full => return Err(("busy", "Too many questions are waiting for the user already.".into())),
        None => {
            now.asks.push(Ask { id: Entry::new("").id, want, why, title, fields, declined: false, seen: Instant::now() });
            true
        }
    };
    if new {
        drop(now);
        crate::windows::open_editor(app, None);
        let _ = app.emit("apps-ask", ());
        forget_gone(app.clone());
        now = NOW.lock();
    }
    ANSWERED.wait_for(&mut now, WAIT);
    Ok(json!({ "state": "waiting", "why": if why == Why::Connect { "connect" } else { "allow" } }))
}

/// A question that nobody waits for any more goes away from the screen too.
fn forget_gone(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        let (left, gone) = {
            let mut now = NOW.lock();
            let before = now.asks.len();
            now.asks.retain(|a| a.seen.elapsed() < GONE);
            (now.asks.len(), before != now.asks.len())
        };
        if gone {
            let _ = app.emit("apps-ask", ());
        }
        if left == 0 {
            return;
        }
    });
}

// ---------------------------------------------------------------------------
// The channel
// ---------------------------------------------------------------------------

/// At the app's start and when the setting changes.
pub fn apply(app: &AppHandle) {
    let enabled = app.state::<AppState>().settings.lock().apps_enabled;
    let mut srv = SERVER.lock();
    if !enabled {
        {
            let mut now = NOW.lock();
            now.asks.clear();
            now.passes.clear();
            now.copies.clear();
        }
        ANSWERED.notify_all();
        let _ = app.emit("apps-ask", ());
    }
    // It listens while it is turned off too, to say so.
    if srv.is_none() {
        let app = app.clone();
        *srv = Some(tauri::async_runtime::spawn(async move {
            let at = crate::bridge::endpoint(&app, "perecix-safe-apps", "apps.sock");
            // A trial never listens in the place of the user's own app.
            #[cfg(feature = "drive")]
            let at = std::env::var("PERECIX_SAFE_APPS").map(Into::into).unwrap_or(at);
            if let Err(e) = crate::bridge::serve(at, move |c| one(app.clone(), channel(&c), c)).await {
                log::error!("the channel of the apps has stopped: {e}");
            }
        }));
    }
}

/// As a number: a handle itself can't go over to another thread.
#[cfg(windows)]
fn channel(c: &impl std::os::windows::io::AsRawHandle) -> isize {
    c.as_raw_handle() as isize
}
#[cfg(unix)]
fn channel(c: &impl std::os::fd::AsRawFd) -> isize {
    c.as_raw_fd() as isize
}

fn who(channel: isize) -> Res<Caller> {
    #[cfg_attr(not(feature = "drive"), allow(unused_mut))]
    let mut c = caller::of(channel as Channel)?;
    // A trial can't run as administrator, or signed: a file says what to take it for. (`app/test/apps.py`; the check itself is
    // tried apart, `crates/caller`.)
    #[cfg(feature = "drive")]
    if let Some(what) = std::env::var_os("PERECIX_SAFE_CALLER").and_then(|f| std::fs::read_to_string(f).ok()).filter(|w| !w.is_empty()) {
        // The trial itself, not the interpreter it is written in.
        c.path = "/trial/sample".into();
        c.name = "Sample app".into();
        if what == "scripts" {
            (c.key, c.name, c.level, c.scripts) = ("trial:scripts".into(), "Perecix Scripts".into(), Level::Admin, true);
        }
    }
    Ok(c)
}

/// One question: a line there, a line back.
async fn one<S: AsyncRead + AsyncWrite + Send + Unpin + 'static>(app: AppHandle, channel: isize, stream: S) {
    let mut both = BufReader::new(stream);
    let mut line = String::new();
    let read = tokio::time::timeout(Duration::from_secs(10), (&mut both).take(20_000).read_line(&mut line)).await;
    if !matches!(read, Ok(Ok(n)) if n > 0) {
        return;
    }
    // The channel stays open until the end of this function, so its number is still its own.
    let done = tauri::async_runtime::spawn_blocking(move || {
        let who = who(channel).map_err(|e| ("unknown", format!("Perecix Safe can't tell which program asks: {e}")))?;
        let m: Value = serde_json::from_str(&line).map_err(|_| ("bad-question", "Not one line of JSON.".to_string()))?;
        answer(&app, who, &m)
    })
    .await;
    let out = match done {
        Ok(Ok(v)) => v,
        Ok(Err((code, text))) => json!({ "state": "error", "code": code, "text": text }),
        Err(_) => json!({ "state": "error", "code": "error", "text": "Perecix Safe had an error." }),
    };
    let out = Zeroizing::new(format!("{out}\n"));
    let _ = both.get_mut().write_all(out.as_bytes()).await;
    let _ = both.get_mut().flush().await;
    // It is read before the channel is closed.
    let _ = tokio::time::timeout(Duration::from_secs(5), both.read_u8()).await;
}

// ---------------------------------------------------------------------------
// What the user decides, in the editor window
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct AskView {
    id: String,
    who: Caller,
    script: String,
    why: Why,
    title: String,
    field: String,
    /// Every field of the entry that has something in it, and those allowed until now.
    fields: Vec<String>,
    had: Vec<String>,
    /// The entry is of the type Keys.
    keys: bool,
    /// This is turned off in the settings: connecting turns it on.
    off: bool,
}

/// The first question that waits for the user.
#[tauri::command]
pub fn apps_ask(app: AppHandle) -> Option<AskView> {
    let st = app.state::<AppState>();
    let g = st.vault.lock();
    let a = load(&st, g.as_ref()?);
    let now = NOW.lock();
    let q = now.asks.iter().find(|a| !a.declined)?;
    let w = &q.want;
    let had = a.grant(&w.who.key, w.script.as_ref(), &w.entry).map(|g| g.fields.clone()).unwrap_or_default();
    let keys = g.as_ref()?.data.active().any(|e| e.id == w.entry && e.is_keys());
    let off = !st.settings.lock().apps_enabled;
    // Before it is connected, what it asks for is not told to be there or not.
    Some(AskView { id: q.id.clone(), who: w.who.clone(), script: w.script.as_ref().map(|s| s.name.clone()).unwrap_or_default(), why: q.why, title: q.title.clone(), field: w.field.clone(), fields: q.fields.clone(), had, keys, off })
}

/// Where quick unlock is on, allowing needs the fingerprint, the face or the PIN too: another program could press the button.
fn really_the_user(app: &AppHandle) -> Res<()> {
    let st = app.state::<AppState>();
    let on = crate::biometric::load(&st.data_dir).is_some_and(|f| crate::biometric::blocked_reason(&f, now_ms()).is_none());
    if !on {
        return Ok(());
    }
    let key = crate::biometric::retrieve(&st.data_dir)?;
    let g = st.vault.lock();
    let v = g.as_ref().ok_or(tr!("A széf zárolva van.", "The vault is locked."))?;
    if *key == *v.export_key() { Ok(()) } else { Err(tr!("Az azonosítás nem sikerült.", "You could not be identified.").into()) }
}

/// `days`: of a connection or a lasting permission, 0 if it does not end. `minutes`: of an app that is asked about at every
/// reading, 0: only now, -1: until the vault is locked.
#[tauri::command]
pub async fn apps_allow(app: AppHandle, id: String, fields: Vec<String>, days: u32, minutes: i32) -> Res<()> {
    let gone = || tr!("Ez a kérés már nem él.", "This request is no longer open.").to_string();
    let get = |id: &str| NOW.lock().asks.iter().find(|a| a.id == id && !a.declined).map(|a| (a.want.clone(), a.why, a.fields.clone()));
    let (w, why, there) = get(&id).ok_or_else(gone)?;
    if days > 3660 || minutes > 24 * 60 {
        return Err(tr!("Hibás idő.", "Wrong time.").into());
    }
    if why != Why::Connect {
        let a = app.clone();
        tauri::async_runtime::spawn_blocking(move || really_the_user(&a)).await.map_err(|e| e.to_string())??;
        // It may have been given up meanwhile.
        get(&id).ok_or_else(gone)?;
    }
    match why {
        Why::Connect => {
            change(&app, |_, a| {
                a.connect(&w.who, days, now_ms());
                Ok(())
            })?;
            let st = app.state::<AppState>();
            if !std::mem::replace(&mut st.settings.lock().apps_enabled, true) {
                st.save_settings();
                let _ = app.emit("settings-changed", ());
            }
        }
        Why::Every => {
            let until = (minutes > 0).then(|| Instant::now() + Duration::from_secs(minutes as u64 * 60));
            // Not after it has been locked meanwhile.
            let st = app.state::<AppState>();
            let g = st.vault.lock();
            g.as_ref().ok_or(tr!("A széf zárolva van.", "The vault is locked."))?;
            NOW.lock().passes.push(Pass { app: w.who.key.clone(), entry: w.entry.clone(), field: w.field.clone(), until, once: minutes == 0 });
        }
        _ => {
            let fields: Vec<String> = there.into_iter().filter(|f| fields.contains(f)).collect();
            if !fields.contains(&w.field) {
                return Err(tr!("Amit kért, annak benne kell lennie.", "What it has asked for has to be among them.").into());
            }
            change(&app, |_, a| {
                a.allow(&w.who.key, w.script.clone(), &w.entry, fields, days, now_ms());
                Ok(())
            })?;
        }
    }
    NOW.lock().asks.retain(|a| a.id != id);
    ANSWERED.notify_all();
    let _ = app.emit("apps-ask", ());
    let _ = app.emit("apps-changed", ());
    Ok(())
}

#[tauri::command]
pub fn apps_decline(app: AppHandle, id: String) {
    {
        let mut now = NOW.lock();
        let mut app = None;
        if let Some(a) = now.asks.iter_mut().find(|a| a.id == id) {
            a.declined = true;
            app = (a.why == Why::Connect).then(|| a.want.who.key.clone());
        }
        now.refused.extend(app.map(|k| (k, Instant::now())));
    }
    ANSWERED.notify_all();
    let _ = app.emit("apps-ask", ());
}

#[derive(Serialize)]
pub struct PassView {
    app: String,
    entry: String,
    field: String,
    /// Seconds; none: until the vault is locked
    left: Option<u64>,
}

#[derive(Serialize)]
pub struct AppsView {
    #[serde(flatten)]
    access: Access,
    /// The names of the entries in the permissions
    titles: std::collections::BTreeMap<String, String>,
    passes: Vec<PassView>,
}

#[tauri::command]
pub fn apps_list(app: AppHandle) -> Res<AppsView> {
    let (titles, mut access) = change(&app, |v, a| Ok((v.data.active().map(|e| (e.id.clone(), e.title.clone())).collect::<std::collections::BTreeMap<_, _>>(), a.clone())))?;
    access.uses.reverse();
    let used = |id: &str| access.grants.iter().any(|g| g.entry == id);
    let now = NOW.lock();
    let passes: Vec<PassView> = now
        .passes
        .iter()
        .filter(|p| !p.once && p.until.is_none_or(|u| u > Instant::now()))
        .map(|p| PassView { app: p.app.clone(), entry: p.entry.clone(), field: p.field.clone(), left: p.until.map(|u| u.saturating_duration_since(Instant::now()).as_secs()) })
        .collect();
    let titles = titles.into_iter().filter(|(id, _)| used(id) || passes.iter().any(|p| p.entry == *id)).collect();
    Ok(AppsView { access, titles, passes })
}

/// `grant`: the permission; without it the whole app. What was allowed for a time ends too.
#[tauri::command]
pub fn apps_revoke(app: AppHandle, key: String, grant: Option<String>) -> Res<()> {
    change(&app, |_, a| {
        match &grant {
            Some(g) => a.revoke(g),
            None => a.disconnect(&key),
        }
        Ok(())
    })?;
    {
        let mut now = NOW.lock();
        now.passes.retain(|p| p.app != key);
        now.copies.retain(|c| c.want.who.key != key);
        if grant.is_none() {
            now.asks.retain(|a| a.want.who.key != key);
        }
    }
    let _ = app.emit("apps-ask", ());
    let _ = app.emit("apps-changed", ());
    Ok(())
}
