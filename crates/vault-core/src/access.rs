//! Which programs of this computer may read what from the vault: the apps the user has connected, what each of them (or one
//! script of it) may read and until when, and what was read. It belongs to one computer, so it is not in the vault, which is
//! synced; but it is sealed with a key made from the vault's own, so no other program can write a permission into it.
//!
//! Who the caller is comes from the operating system, never from what the caller says (the app's `caller.rs`).

use serde::{Deserialize, Serialize};

use crate::{Entry, Result, Vault, VaultData};

const LABEL: &str = "access";
const MOST_USES: usize = 500;
pub const DAY_MS: i64 = 86_400_000;
/// From this many days before its end the user is told about it.
pub const SOON_DAYS: i64 = 7;

/// How surely the system can tell that a program is what it seems, and that no other program acts through it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Its file or its running copy can be changed by any program of the user: every reading is asked about.
    #[default]
    Weak,
    /// macOS checks its signature, and keeps other programs out of it.
    Signed,
    /// Windows: only administrators can change its files, and it runs as one, so ordinary programs are kept out of it.
    Admin,
}

/// Who asks, as the system tells it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Caller {
    /// Its place, or who has signed it: a connection holds for this.
    pub key: String,
    pub name: String,
    pub path: String,
    pub level: Level,
    /// It is the real Perecix Scripts, so what it says about its scripts counts.
    pub scripts: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct App {
    pub key: String,
    pub name: String,
    pub path: String,
    pub level: Level,
    pub connected: i64,
    /// 0: it does not end
    pub expires: i64,
    pub last_used: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Script {
    pub id: String,
    pub name: String,
    /// Of its exact content: if a letter changes, it is another script.
    pub hash: String,
}

/// What may be read without asking.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grant {
    pub id: String,
    pub app: String,
    /// Only of Perecix Scripts
    pub script: Option<Script>,
    pub entry: String,
    /// `username`, `password`, `code`, or `custom:<name>`
    pub fields: Vec<String>,
    pub created: i64,
    pub expires: i64,
    pub last_used: i64,
    pub uses: u64,
}

/// Something was read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Use {
    pub at: i64,
    pub app: String,
    pub script: String,
    /// Its name then
    pub entry: String,
    pub field: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Access {
    pub apps: Vec<App>,
    pub grants: Vec<Grant>,
    pub uses: Vec<Use>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    /// The app is not connected (any more).
    Connect,
    New,
    /// The script is not what was allowed.
    Changed,
    Expired,
    /// Another field of the same entry
    Field,
    /// The app can't be checked well enough to read without a question.
    Every,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    /// By this permission
    Allowed(String),
    Ask(Why),
    /// It seemed stronger when it was connected: somebody may be using its name.
    Weaker,
}

fn over(expires: i64, now: i64) -> bool {
    expires != 0 && now >= expires
}

fn same_script(a: Option<&Script>, b: Option<&Script>) -> bool {
    a.map(|s| s.id.as_str()) == b.map(|s| s.id.as_str())
}

impl Access {
    pub fn app(&self, key: &str) -> Option<&App> {
        self.apps.iter().find(|a| a.key == key)
    }

    /// The one for this app, script (whatever is in it now) and entry.
    pub fn grant(&self, app: &str, script: Option<&Script>, entry: &str) -> Option<&Grant> {
        self.grants.iter().find(|g| g.app == app && g.entry == entry && same_script(g.script.as_ref(), script))
    }

    pub fn decide(&self, who: &Caller, script: Option<&Script>, entry: &str, field: &str, now: i64) -> Verdict {
        match self.app(&who.key) {
            None => return Verdict::Ask(Why::Connect),
            Some(a) if who.level < a.level => return Verdict::Weaker,
            Some(a) if over(a.expires, now) => return Verdict::Ask(Why::Connect),
            Some(_) => {}
        }
        if who.level == Level::Weak {
            return Verdict::Ask(Why::Every);
        }
        let Some(g) = self.grant(&who.key, script, entry) else { return Verdict::Ask(Why::New) };
        if g.script != script.cloned() && g.script.as_ref().map(|s| &s.hash) != script.map(|s| &s.hash) {
            Verdict::Ask(Why::Changed)
        } else if over(g.expires, now) {
            Verdict::Ask(Why::Expired)
        } else if !g.fields.iter().any(|f| f == field) {
            Verdict::Ask(Why::Field)
        } else {
            Verdict::Allowed(g.id.clone())
        }
    }

    pub fn connect(&mut self, who: &Caller, days: u32, now: i64) {
        self.apps.retain(|a| a.key != who.key);
        self.apps.push(App { key: who.key.clone(), name: who.name.clone(), path: who.path.clone(), level: who.level, connected: now, expires: end(days, now), last_used: 0 });
    }

    /// Everything it was allowed goes with it. What it has read stays in the list.
    pub fn disconnect(&mut self, key: &str) {
        self.apps.retain(|a| a.key != key);
        self.grants.retain(|g| g.app != key);
    }

    /// In place of what this app or script was allowed for this entry before.
    pub fn allow(&mut self, app: &str, script: Option<Script>, entry: &str, fields: Vec<String>, days: u32, now: i64) {
        self.grants.retain(|g| !(g.app == app && g.entry == entry && same_script(g.script.as_ref(), script.as_ref())));
        self.grants.push(Grant { id: Entry::new("").id, app: app.into(), script, entry: entry.into(), fields, created: now, expires: end(days, now), last_used: 0, uses: 0 });
    }

    pub fn revoke(&mut self, id: &str) {
        self.grants.retain(|g| g.id != id);
    }

    pub fn used(&mut self, who: &Caller, script: Option<&Script>, entry: &Entry, field: &str, now: i64) {
        if let Some(a) = self.apps.iter_mut().find(|a| a.key == who.key) {
            a.last_used = now;
        }
        if let Some(g) = self.grants.iter_mut().find(|g| g.app == who.key && g.entry == entry.id && same_script(g.script.as_ref(), script)) {
            g.last_used = now;
            g.uses += 1;
        }
        self.uses.push(Use { at: now, app: who.name.clone(), script: script.map(|s| s.name.clone()).unwrap_or_default(), entry: entry.title.clone(), field: field.into() });
        let much = self.uses.len().saturating_sub(MOST_USES);
        self.uses.drain(..much);
    }

    /// Days until the permission ends, if that is soon.
    pub fn ends_soon(&self, who: &Caller, script: Option<&Script>, entry: &str, now: i64) -> Option<i64> {
        let ends = [self.app(&who.key).map(|a| a.expires), self.grant(&who.key, script, entry).map(|g| g.expires)];
        ends.into_iter().flatten().filter(|e| *e != 0).map(|e| (e - now + DAY_MS - 1) / DAY_MS).filter(|d| *d <= SOON_DAYS).min()
    }

    pub fn seal(&self, v: &Vault) -> Result<Vec<u8>> {
        v.seal_beside(LABEL, &serde_json::to_vec(self).map_err(|e| crate::Error::Format(e.to_string()))?)
    }
    pub fn open(v: &Vault, bytes: &[u8]) -> Result<Self> {
        serde_json::from_slice(&v.open_beside(LABEL, bytes)?).map_err(|e| crate::Error::Format(e.to_string()))
    }
}

fn end(days: u32, now: i64) -> i64 {
    if days == 0 { 0 } else { now + i64::from(days) * DAY_MS }
}

/// The entry of this name. Two with the same name are not guessed about.
pub fn find<'a>(data: &'a VaultData, title: &str) -> std::result::Result<&'a Entry, &'static str> {
    let want = title.trim().to_lowercase();
    let mut all = data.active().filter(|e| e.title.trim().to_lowercase() == want);
    match (all.next(), all.next()) {
        (Some(e), None) => Ok(e),
        (None, _) => Err("no-entry"),
        _ => Err("two-entries"),
    }
}

/// The fields of an entry that have something in them.
pub fn fields(e: &Entry) -> Vec<String> {
    let own = [("username", &e.username), ("password", &e.password), ("code", &e.totp)];
    let own = own.into_iter().filter(|(_, v)| !v.trim().is_empty()).map(|(n, _)| n.to_string());
    own.chain(e.custom_fields.iter().filter(|f| !f.value.is_empty()).map(|f| format!("custom:{}", f.name))).collect()
}

/// The value of an entry of the type Keys that has only one: that is what is meant by its password.
pub fn only_key(e: &Entry) -> Option<String> {
    let mut all = e.custom_fields.iter().filter(|f| e.is_keys() && !f.value.is_empty());
    let first = all.next()?;
    if all.next().is_some() { None } else { Some(format!("custom:{}", first.name)) }
}

/// `password`, or the name of one of its own fields.
pub fn field(e: &Entry, name: &str) -> Option<String> {
    let all = fields(e);
    if e.is_keys() && name.trim() == "password" && !all.iter().any(|f| f == "password" || f.to_lowercase() == "custom:password") {
        return only_key(e);
    }
    let own = format!("custom:{}", name.trim());
    all.iter().find(|f| *f == name.trim()).or_else(|| all.iter().find(|f| f.to_lowercase() == own.to_lowercase())).cloned()
}

/// The value itself. Of a file only what is text.
pub fn value(e: &Entry, field: &str) -> Option<zeroize::Zeroizing<String>> {
    let v = match field {
        "username" => e.username.clone(),
        "password" => e.password.clone(),
        "code" => crate::totp::current(&e.totp).ok()?.code,
        f => {
            let v = &e.custom_fields.iter().find(|c| Some(c.name.as_str()) == f.strip_prefix("custom:"))?.value;
            match crate::keys::parse_file(v) {
                Some(k) => std::str::from_utf8(&k.bytes).ok()?.to_string(),
                None => v.clone(),
            }
        }
    };
    Some(zeroize::Zeroizing::new(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::KdfParams;
    use crate::CustomField;

    fn who(level: Level) -> Caller {
        Caller { key: "path:a".into(), name: "A".into(), path: "a".into(), level, scripts: false }
    }
    fn script(hash: &str) -> Script {
        Script { id: "s".into(), name: "S".into(), hash: hash.into() }
    }

    #[test]
    fn nothing_without_the_user() {
        let mut a = Access::default();
        let (w, s) = (who(Level::Admin), script("1"));
        let ask = |a: &Access, w: &Caller, s: &Script, f: &str, now| a.decide(w, Some(s), "e", f, now);
        assert_eq!(ask(&a, &w, &s, "password", 1), Verdict::Ask(Why::Connect));
        a.connect(&w, 0, 1);
        assert_eq!(ask(&a, &w, &s, "password", 1), Verdict::Ask(Why::New));
        a.allow(&w.key, Some(s.clone()), "e", vec!["password".into()], 30, 1);
        assert!(matches!(ask(&a, &w, &s, "password", 2), Verdict::Allowed(_)));
        assert_eq!(ask(&a, &w, &s, "username", 2), Verdict::Ask(Why::Field));
        assert_eq!(ask(&a, &w, &script("2"), "password", 2), Verdict::Ask(Why::Changed));
        assert_eq!(ask(&a, &w, &s, "password", 1 + 30 * DAY_MS), Verdict::Ask(Why::Expired));
        assert_eq!(a.decide(&w, Some(&s), "other", "password", 2), Verdict::Ask(Why::New));
        assert_eq!(a.decide(&w, None, "e", "password", 2), Verdict::Ask(Why::New), "the app itself is not its script");
        assert_eq!(a.decide(&w, Some(&Script { id: "t".into(), ..s.clone() }), "e", "password", 2), Verdict::Ask(Why::New));
        // Only its name changes: it is still the same content.
        assert!(matches!(ask(&a, &w, &Script { name: "New".into(), ..s.clone() }, "password", 2), Verdict::Allowed(_)));
        // The same file, but not as administrator: any program could be inside it.
        assert_eq!(ask(&a, &who(Level::Weak), &s, "password", 2), Verdict::Weaker);
        a.allow(&w.key, Some(script("2")), "e", vec!["password".into()], 0, 3);
        assert_eq!((a.grants.len(), ask(&a, &w, &s, "password", 4)), (1, Verdict::Ask(Why::Changed)));
        a.disconnect(&w.key);
        assert!(a.grants.is_empty() && ask(&a, &w, &script("2"), "password", 4) == Verdict::Ask(Why::Connect));
    }

    #[test]
    fn a_weak_one_is_always_asked_about() {
        let mut a = Access::default();
        let w = who(Level::Weak);
        a.connect(&w, 1, 0);
        a.allow(&w.key, None, "e", vec!["password".into()], 0, 0);
        assert_eq!(a.decide(&w, None, "e", "password", 1), Verdict::Ask(Why::Every));
        assert_eq!(a.decide(&w, None, "e", "password", DAY_MS), Verdict::Ask(Why::Connect), "its connection has ended");
    }

    #[test]
    fn what_was_read_and_what_ends() {
        let mut a = Access::default();
        let (w, e) = (who(Level::Admin), Entry { id: "e".into(), ..Entry::new("Sample") });
        a.connect(&w, 0, 0);
        a.allow(&w.key, None, "e", vec!["password".into()], 30, 0);
        for n in 0..MOST_USES as i64 + 5 {
            a.used(&w, None, &e, "password", n);
        }
        assert_eq!((a.uses.len(), a.uses[0].at, a.grants[0].uses, a.apps[0].last_used), (MOST_USES, 5, 505, 504));
        assert_eq!((a.ends_soon(&w, None, "e", 0), a.ends_soon(&w, None, "e", 28 * DAY_MS)), (None, Some(2)));
    }

    #[test]
    fn sealed_with_the_key_of_the_vault() {
        let mut v = Vault::create("only a test", KdfParams::insecure_for_tests()).unwrap();
        let other = Vault::create("only a test", KdfParams::insecure_for_tests()).unwrap();
        let mut a = Access::default();
        a.connect(&who(Level::Admin), 0, 5);
        let b = a.seal(&v).unwrap();
        assert_eq!(Access::open(&v, &b).unwrap(), a);
        assert!(Access::open(&other, &b).is_err());
        assert!(!String::from_utf8_lossy(&b).contains("path:a"));
        v.change_password("another test").unwrap();
        assert!(Access::open(&v, &b).is_err(), "the key of the vault is another one now");
    }

    #[test]
    fn entries_and_their_fields() {
        let mut d = VaultData::default();
        let mut e = Entry::new("Sample");
        (e.username, e.password) = ("someone".into(), "made up".into());
        e.custom_fields = vec![CustomField { name: "Token".into(), value: "xyz".into(), hidden: true }, CustomField { name: "f".into(), value: crate::keys::encode_file("f", &[0, 255]), hidden: true }];
        d.upsert(e.clone());
        let e = find(&d, " sample ").unwrap().clone();
        assert_eq!(fields(&e), ["username", "password", "custom:Token", "custom:f"]);
        let mut k = Entry { kind: crate::keys::KIND.into(), ..Entry::new("Keys") };
        let key = |n: &str, v: &str| CustomField { name: n.into(), value: v.into(), hidden: true };
        assert_eq!(field(&k, "password"), None);
        k.custom_fields = vec![key("API", "abc"), key("empty", "")];
        assert_eq!((field(&k, "password").as_deref(), field(&k, "api").as_deref(), field(&k, "username")), (Some("custom:API"), Some("custom:API"), None));
        k.custom_fields.push(key("Other", "def"));
        assert_eq!((field(&k, "password"), field(&k, "other").as_deref()), (None, Some("custom:Other")), "which one is not guessed");
        let get = |n: &str| value(&e, &field(&e, n)?).map(|v| v.to_string());
        assert_eq!((get("password").as_deref(), get("token").as_deref(), get("code"), get("f"), get("nothing")), (Some("made up"), Some("xyz"), None, None, None));
        assert_eq!(find(&d, "Other"), Err("no-entry"));
        d.upsert(Entry::new("SAMPLE"));
        assert_eq!(find(&d, "Sample"), Err("two-entries"));
    }
}
