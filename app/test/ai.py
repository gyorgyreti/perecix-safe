"""What an AI can have saved, tried on the real app and the real bridge, with made-up files and a vault of its own, beside the
user's own running one.

cargo build -p george-safe --features drive,tauri/custom-protocol   (after npm run bridge && npm run build)
python3 app/test/ai.py target/debug/george-safe
"""
import json, os, pathlib, subprocess, sys, tempfile, threading, uuid

import drive

EXE = pathlib.Path(sys.argv[1]).resolve()
BRIDGE = EXE.with_name("george-safe-bridge")
BRIDGE_FILE = BRIDGE.with_suffix(".exe" if sys.platform == "win32" else "")
WIN = sys.platform == "win32"
SETTINGS = {"version": 5, "language": "en", "ai_enabled": True, "autolock_minutes": 0, "lock_on_screen_lock": False}
KEY, WORD = bytes(range(256)) * 8, b"made up, not a real one\r\n"


class Ai:
    """An AI program: speaks MCP with the bridge."""

    def __init__(self):
        self.p = subprocess.Popen([str(BRIDGE), "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
        self.n, self.heard = 0, ""
        r = self.ask("initialize", protocolVersion="2025-06-18", capabilities={}, clientInfo={"name": "sample-ai", "version": "1"})
        assert r["serverInfo"]["name"] == "perecix-safe", r

    def ask(self, method, **params):
        self.n += 1
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params}) + "\n")
        self.p.stdin.flush()
        line = self.p.stdout.readline()
        self.heard += line
        r = json.loads(line)
        assert r["id"] == self.n, r
        return r.get("result") or r

    def call(self, tool, **args):
        """What the tool says, and whether it is an error."""
        r = self.ask("tools/call", name=tool, arguments=args)
        return (r["content"][0]["text"], True) if r["isError"] else (json.loads(r["content"][0]["text"]), False)

    def later(self, tool, **args):
        got = []
        t = threading.Thread(target=lambda: got.append(self.call(tool, **args)), daemon=True)
        t.start()
        return lambda: (t.join(20), got[0])[1]


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        tmp = pathlib.Path(tmp).resolve()
        data, files = tmp / "data", tmp / "files"
        data.mkdir(), files.mkdir()
        (data / "settings.json").write_text(json.dumps(SETTINGS))
        key, word = files / "sample-update.key", files / "word.txt"
        key.write_bytes(KEY), word.write_bytes(WORD)
        os.environ["PERECIX_SAFE_CHANNEL"] = rf"\\.\pipe\perecix-safe-trial-{uuid.uuid4().hex}" if WIN else str(tmp / "ai.sock")
        drive.EXE = str(EXE)
        app, ai = drive.App(data), Ai()
        check = lambda name: print("ok:", name)
        page = lambda code: app.js("editor", code)
        shown = lambda text: app.until(text, lambda: text in (page("document.body.innerText") or ""))
        gone = lambda: app.until("no question", lambda: page("!document.querySelector('dialog')"))
        press = lambda text: app.until(f"the button {text}", lambda: page(f"(b => !!b && !b.disabled && (b.click(), true))([...document.querySelectorAll('button')].find(b => b.textContent.trim() === {json.dumps(text)}))"))
        type_in = lambda where, text: page(f"(i => {{ i.value = {json.dumps(text)}; i.dispatchEvent(new Event('input', {{ bubbles: true }})); return 1; }})(document.querySelector({json.dumps(where)}))")
        both = {"paths": [str(key), str(word)], "title": "Sample signing key"}

        try:
            app.until("a page", lambda: app.ask(windows=True).get("tab") and app.js("tab", "!!document.querySelector('.tab')"))
            assert [t["name"] for t in ai.ask("tools/list")["tools"]] == ["save_files", "wait_for_save"]
            said, bad = app.until("the channel", lambda: (lambda r: None if "not running" in str(r[0]) else r)(ai.call("save_files", **both)))
            assert bad and "no vault" in said, said
            app.call("create_vault", password=drive.PASSWORD)
            for wrong in [str(files), str(files / "missing"), "word.txt", r"\\localhost\share\a.key"]:
                said, bad = ai.call("save_files", title="x", paths=[wrong])
                assert bad, (wrong, said)
            assert app.call("ai_ask") is None
            check("only a plain file of this computer can be asked for")

            answer = ai.later("save_files", **both)
            shown("An AI wants to save files in the vault")
            assert all(t in page("document.querySelector('dialog').innerText") for t in ["sample-ai", str(key), str(word)])
            assert app.call("counts")["keys"] == 0
            type_in("dialog input", "Sample key, renamed"), press("Save in the vault")
            said, bad = answer()
            assert not bad and said["state"] == "saved" and "renamed" not in str(said), said
            shown("Delete the original files?")
            assert page("document.activeElement.textContent.trim()") == "Keep them"
            one, = app.call("list_entries", view="keys", query="")
            assert (one["title"], one["key_names"], one["on_tab"]) == ("Sample key, renamed", [key.name, word.name], False), one
            check("it is saved only when the user says so, under the name the user gives")

            word.write_bytes(b"changed since")
            press("Delete the originals"), shown("the file has changed since it was saved")
            assert not key.exists() and word.exists()
            word.write_bytes(WORD)
            press("Delete the originals"), gone()
            assert not word.exists()
            said, _ = ai.call("wait_for_save", request=said["request"])
            assert "deleted" in said["original_files"], said
            check("an original is deleted only if the vault holds the very same bytes")

            key.write_bytes(KEY)
            app.call("lock")
            before = (data / "vault.gsafe").read_bytes()
            answer = ai.later("save_files", paths=[str(key)], title="Second")
            shown("After unlocking you can decide about it"), shown("Second")
            assert (data / "vault.gsafe").read_bytes() == before
            app.call("unlock", password=drive.PASSWORD)  # typed in the window, quick unlock might be offered first
            shown("An AI wants to save a file in the vault"), press("Decline")
            said, bad = answer()
            assert not bad and said["state"] == "declined", said
            gone()
            assert key.exists() and app.call("counts")["keys"] == 1
            check("a locked vault waits for the user, and a declined file stays out of it")

            answer = ai.later("save_files", paths=[str(key)], title="Third")
            shown("An AI wants to save a file in the vault"), press("Save in the vault")
            assert answer()[0]["state"] == "saved"
            press("Keep it"), gone()
            assert key.read_bytes() == KEY
            check("the original stays if the user keeps it")

            press("Settings"), press("AIs (MCP)"), shown("Message for the AI")
            told = page("[...document.querySelectorAll('button')].find(b => b.textContent.trim() === 'Message for the AI').title")
            assert f"Program: {app.call('ai_command')}\n" in told and app.call("ai_command").lower() == str(BRIDGE_FILE).lower(), told
            check("the message for the AI names the bridge, so the AI can add it without a command")

            assert all(t not in ai.heard for t in ["made up", "bWFkZSB1c", "AAECAwQF", "renamed"]), "the AI has got something it should not"
            app.call("set_settings", settings={**app.call("get_settings"), "ai_enabled": False})
            said, bad = ai.call("save_files", **both)
            assert bad, said
            check("the AI gets nothing of what is saved, and the connection can be switched off")
            app.p.stdin.close()
            assert app.p.wait(15) == 0
        finally:
            ai.p.kill(), app.p.kill()


if __name__ == "__main__":
    main()
