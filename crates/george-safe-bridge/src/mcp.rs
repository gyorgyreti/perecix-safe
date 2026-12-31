//! For AI programs: the Model Context Protocol on the standard input and output, the one without a handshake (2026-07-28)
//! and the older ones that begin with `initialize`. Every call is passed on to the running app, which asks the user.

use std::io::{self, BufRead, BufReader, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

const NOW: &str = "2026-07-28";
const OLDER: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const INSTRUCTIONS: &str = "Perecix Safe is the user's password manager. You can have files with a secret in them (keys, tokens, certificates) saved into it: give their paths to save_files, and the app reads them itself. Never open, print or copy such a file. The user approves it in the app's own window. You can't read, change or delete anything in it.";

fn tools() -> Value {
    let tool = |name: &str, title: &str, text: &str, props: Value, required: &[&str], changes: bool| {
        json!({
            "name": name, "title": title, "description": text,
            "inputSchema": { "type": "object", "properties": props, "required": required, "additionalProperties": false },
            "annotations": { "readOnlyHint": !changes, "destructiveHint": false, "openWorldHint": false },
        })
    };
    json!([
        tool("save_files", "Save files into the vault", "Asks the user to save the content of one or more files of this computer into Perecix Safe, as one new entry. Give only the paths: the app reads the files itself, so do not open them. The user decides in the app's window, after unlocking it if it is locked. It waits for that for at most 50 seconds; if the state is still waiting, tell the user, then call wait_for_save. After saving, the app itself offers the user to delete the original files: do not delete them.",
            json!({
                "paths": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 10, "description": "The full paths of the files that belong together, 256 KB each at most" },
                "title": { "type": "string", "maxLength": 100, "description": "The name of the new entry, in the user's language. The user can change it." },
            }), &["paths", "title"], true),
        tool("wait_for_save", "Wait for the user's decision", "Waits for at most 50 seconds for the user to decide about a save_files request, then tells how it stands. Call it again while the state is waiting.",
            json!({ "request": { "type": "string", "description": "From save_files" } }), &["request"], false),
    ])
}

fn error(code: i64, message: &str) -> Value {
    json!({ "code": code, "message": message })
}

/// Passes a call on: the name of the AI program, the tool, its arguments.
type Backend = dyn Fn(&str, &str, &Value) -> Result<Value, String> + Send + Sync;

#[derive(Default)]
struct Server {
    /// From the handshake of the older versions
    client: Mutex<String>,
}

impl Server {
    /// The answer to one message; `None` if it needs none.
    fn answer(&self, m: &Value, app: &Backend) -> Option<Value> {
        let id = m.get("id").filter(|i| i.is_string() || i.is_number());
        let Some(method) = m["method"].as_str() else {
            // An answer to something we have never asked, or nothing we know.
            return id.filter(|_| m.get("result").is_none() && m.get("error").is_none()).map(|i| json!({ "jsonrpc": "2.0", "id": i, "error": error(-32600, "Invalid request") }));
        };
        let id = id?;
        Some(match self.one(method, &m["params"], app) {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
        })
    }

    fn one(&self, method: &str, p: &Value, app: &Backend) -> Result<Value, Value> {
        let me = json!({ "name": "perecix-safe", "title": "Perecix Safe", "version": env!("CARGO_PKG_VERSION") });
        if method == "initialize" {
            let asked = p["protocolVersion"].as_str().unwrap_or_default();
            *self.client.lock().unwrap() = p["clientInfo"]["name"].as_str().unwrap_or_default().into();
            let version = if OLDER.contains(&asked) { asked } else { OLDER[0] };
            return Ok(json!({ "protocolVersion": version, "capabilities": { "tools": {} }, "serverInfo": me, "instructions": INSTRUCTIONS }));
        }
        let meta = &p["_meta"];
        let version = meta.get("io.modelcontextprotocol/protocolVersion").and_then(Value::as_str);
        if let Some(v) = version.filter(|v| *v != NOW) {
            let mut e = error(-32022, "Unsupported protocol version");
            e["data"] = json!({ "supported": [NOW], "requested": v });
            return Err(e);
        }
        if version.is_some() && !meta["io.modelcontextprotocol/clientCapabilities"].is_object() {
            return Err(error(-32602, "_meta needs io.modelcontextprotocol/clientCapabilities"));
        }
        let mut r = match method {
            "server/discover" if version.is_none() => return Err(error(-32602, "_meta needs io.modelcontextprotocol/protocolVersion")),
            "server/discover" => json!({ "supportedVersions": [NOW], "capabilities": { "tools": {} }, "instructions": INSTRUCTIONS, "ttlMs": 3_600_000, "cacheScope": "public" }),
            "ping" if version.is_none() => json!({}),
            "tools/list" => json!({ "tools": tools(), "ttlMs": 3_600_000, "cacheScope": "public" }),
            "tools/call" => {
                let name = p["name"].as_str().unwrap_or_default();
                if !tools().as_array().is_some_and(|t| t.iter().any(|t| t["name"] == name)) {
                    return Err(error(-32602, &format!("Unknown tool: {name}")));
                }
                let client = meta["io.modelcontextprotocol/clientInfo"]["name"].as_str().map(String::from).unwrap_or_else(|| self.client.lock().unwrap().clone());
                let done = app(&client, name, p.get("arguments").unwrap_or(&json!({})));
                let failed = done.is_err();
                let text = done.map_or_else(|e| e, |v| v.to_string());
                json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
            }
            _ => return Err(error(-32601, &format!("Method not found: {method}"))),
        };
        if version.is_some() {
            r["resultType"] = "complete".into();
            r["_meta"] = json!({ "io.modelcontextprotocol/serverInfo": me });
        }
        Ok(r)
    }
}

/// One JSON line to the app, one back.
fn pass_on(client: &str, tool: &str, args: &Value) -> Result<Value, String> {
    const BUSY: i32 = 231; // Windows: the app is just making the next end of the pipe
    let mut tries = 0;
    let (r, mut w) = loop {
        match crate::conn::connect("perecix-safe-mcp", "mcp.sock") {
            Ok(c) => break c,
            Err(e) if cfg!(windows) && e.raw_os_error() == Some(BUSY) && tries < 100 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => return Err("Perecix Safe is not running, or its AI connection is off. Ask the user to start it, and to turn that on under Settings › AIs (MCP).".into()),
        }
    };
    let gone = |_| "Perecix Safe did not answer.".to_string();
    w.write_all(format!("{}\n", json!({ "client": client, "tool": tool, "args": args })).as_bytes()).and_then(|()| w.flush()).map_err(gone)?;
    let mut line = String::new();
    BufReader::new(r).read_line(&mut line).map_err(gone)?;
    let v: Value = serde_json::from_str(&line).map_err(|_| "Perecix Safe did not answer.".to_string())?;
    match v["error"].as_str() {
        Some(e) => Err(e.into()),
        None => Ok(v["value"].clone()),
    }
}

fn say(v: &Value) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{v}").and_then(|()| out.flush());
}

pub fn run() {
    let server = Arc::new(Server::default());
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(m) = serde_json::from_str::<Value>(&line) else {
            say(&json!({ "jsonrpc": "2.0", "id": null, "error": error(-32700, "Parse error") }));
            continue;
        };
        if m["method"] == "tools/call" {
            // One may wait for the user while the others are answered.
            let server = server.clone();
            std::thread::spawn(move || server.answer(&m, &pass_on).iter().for_each(say));
        } else {
            server.answer(&m, &pass_on).iter().for_each(say);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(s: &Server, method: &str, params: Value) -> Value {
        let echo = |client: &str, tool: &str, args: &Value| if tool == "wait_for_save" { Err("no".into()) } else { Ok(json!([client, tool, args])) };
        s.answer(&json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }), &echo).unwrap()
    }
    fn meta(version: &str) -> Value {
        json!({ "io.modelcontextprotocol/protocolVersion": version, "io.modelcontextprotocol/clientInfo": { "name": "New", "version": "1" }, "io.modelcontextprotocol/clientCapabilities": {} })
    }

    #[test]
    fn the_older_protocol() {
        let s = Server::default();
        let r = ask(&s, "initialize", json!({ "protocolVersion": "2025-06-18", "clientInfo": { "name": "Old", "version": "1" }, "capabilities": {} }));
        assert_eq!((&r["result"]["protocolVersion"], &r["result"]["capabilities"]), (&json!("2025-06-18"), &json!({ "tools": {} })));
        assert!(s.answer(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), &pass_on).is_none());
        assert_eq!(ask(&s, "ping", json!({}))["result"], json!({}));
        let r = ask(&s, "tools/call", json!({ "name": "save_files", "arguments": { "title": "a" } }));
        let text: Value = serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!((text, r["result"].get("resultType")), (json!(["Old", "save_files", { "title": "a" }]), None));
        assert_eq!(ask(&s, "initialize", json!({ "protocolVersion": "1999-01-01" }))["result"]["protocolVersion"], OLDER[0]);
    }

    #[test]
    fn the_present_one() {
        let s = Server::default();
        let r = ask(&s, "server/discover", json!({ "_meta": meta(NOW) }));
        assert_eq!((&r["result"]["resultType"], &r["result"]["supportedVersions"]), (&json!("complete"), &json!([NOW])));
        assert_eq!(ask(&s, "server/discover", json!({ "_meta": meta("1900-01-01") }))["error"]["code"], -32022);
        assert_eq!(ask(&s, "tools/list", json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": NOW } }))["error"]["code"], -32602);
        assert_eq!(ask(&s, "tools/list", json!({ "_meta": meta(NOW) }))["result"]["tools"].as_array().unwrap().len(), 2);
        assert_eq!(ask(&s, "tools/call", json!({ "_meta": meta(NOW), "name": "wait_for_save" }))["result"]["isError"], true);
    }

    #[test]
    fn nothing_else_can_be_asked() {
        let s = Server::default();
        assert_eq!(ask(&s, "resources/list", json!({}))["error"]["code"], -32601);
        for tool in ["fill", "copy", "search", "get_entry"] {
            assert_eq!(ask(&s, "tools/call", json!({ "name": tool }))["error"]["code"], -32602);
        }
        assert_eq!(s.answer(&json!({ "id": 3 }), &pass_on).unwrap()["error"]["code"], -32600);
    }
}
