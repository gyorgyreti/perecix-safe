"""Reading from the vault by other apps, tried on the real app with a vault of its own, beside the user's own running one.
Which program asks is told by a file here; the check of that itself is tried apart (crates/caller/examples/who.rs).

cargo build -p george-safe --features drive,tauri/custom-protocol   (after npm run bridge && npm run build)
python3 app/test/apps.py target/debug/george-safe
"""
import json, os, pathlib, socket, sys, tempfile, threading, time, uuid

import drive

WIN = sys.platform == "win32"
SETTINGS = {"version": 5, "language": "en", "apps_enabled": True, "autolock_minutes": 0, "lock_on_screen_lock": False}
SECRET, OTHER = "made-up \"tokén\" 1", "made-up 2"
SCRIPT = {"id": "sample-script", "name": "Sample script", "hash": "a" * 64}


def ask(at, **m):
    """One line there, one line back."""
    line = (json.dumps({"v": 1, **m}) + "\n").encode()
    if WIN:
        for _ in range(100):
            try:
                with open(at, "r+b", buffering=0) as f:
                    f.write(line)
                    got = b""
                    while not got.endswith(b"\n"):
                        got += f.read(65536)
                    return json.loads(got)
            except OSError as e:
                if getattr(e, "winerror", None) != 231 and e.errno != 22:
                    raise
                time.sleep(0.05)
        raise TimeoutError(at)
    with socket.socket(socket.AF_UNIX) as s:
        s.connect(at)
        s.sendall(line)
        return json.loads(s.makefile("rb").readline())


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        tmp = pathlib.Path(tmp).resolve()
        data, caller = tmp / "data", tmp / "caller.txt"
        data.mkdir(), caller.write_text("")
        (data / "settings.json").write_text(json.dumps(SETTINGS))
        at = rf"\\.\pipe\perecix-safe-apps-trial-{uuid.uuid4().hex}" if WIN else str(tmp / "apps.sock")
        os.environ |= {"PERECIX_SAFE_APPS": at, "PERECIX_SAFE_CALLER": str(caller), "PERECIX_SAFE_CHANNEL": at + "-ai"}
        drive.EXE = str(pathlib.Path(sys.argv[1]).resolve())
        app = drive.App(data)
        check = lambda name: print("ok:", name, flush=True)
        page = lambda code: app.js("editor", code)
        shown = lambda text: app.until(text, lambda: text in (page("document.body.innerText") or ""))
        gone = lambda: app.until("no question", lambda: page("!document.querySelector('dialog')"))
        press = lambda text: app.until(f"the button {text}", lambda: page(f"(b => !!b && !b.disabled && (b.click(), true))([...document.querySelectorAll('button')].find(b => b.textContent.trim() === {json.dumps(text)}))"))
        choose = lambda v: page(f"(i => {{ i.value = [...i.options][{v}].value; i.dispatchEvent(new Event('change', {{ bubbles: true }})); return 1; }})(document.querySelector('dialog select'))")
        there = lambda: at.rsplit("\\", 1)[-1] in os.listdir("\\\\.\\pipe\\") if WIN else os.path.exists(at)
        value = lambda entry="Sample token", field="password", script=SCRIPT, **m: ask(at, want="value", entry=entry, field=field, script=script, **m)

        def later(**m):
            """Asks again and again, as a program does, until there is an answer."""
            got = []

            def run():
                end = time.time() + 30
                while time.time() < end:
                    r = value(**m)
                    if r["state"] != "waiting":
                        return got.append(r)
                    time.sleep(0.1)
            t = threading.Thread(target=run, daemon=True)
            t.start()
            return lambda: (t.join(35), got[0])[1]

        try:
            app.until("a page", lambda: app.ask(windows=True).get("tab") and app.js("tab", "!!document.querySelector('.tab')"))
            app.until("the channel", there)
            app.call("create_vault", password=drive.PASSWORD)
            add = lambda **e: app.call("save_entry", input={"entry": {**drive.ENTRY, **e}})
            first = add(title="Sample token", username="sample", password=SECRET)
            add(title="Twice", password="x"), add(title="twice ", password="y")

            assert value()["code"] == "not-an-app"
            assert app.call("apps_ask") is None
            check("an interpreter, which runs whatever it is given, is refused without a question")

            # An ordinary app: every reading is asked about
            caller.write_text("weak")
            r = value(entry="There is no such thing", script=None)
            assert r == {"state": "waiting", "why": "connect"}, r
            shown("Connect this app: Sample app?")
            press("Decline"), gone()
            assert value(script=None)["state"] == "declined"
            assert value(script=None)["state"] == "declined" and app.call("apps_ask") is None
            check("an app that is not connected learns nothing, and a refused one can't ask again and again")

            app.call("set_settings", settings={**app.call("get_settings"), "apps_enabled": False})
            time.sleep(1)
            assert value(script=None)["code"] == "off" and ask(at, want="status")["code"] == "off" and ask(at, want="connect", show=True)["code"] == "off"
            assert app.call("apps_ask") is None
            check("it can be switched off, and then an app can't even ask to be connected")

            # Only Perecix Scripts can, from a button of its own
            caller.write_text("scripts")
            connect = lambda **m: ask(at, want="connect", **m)
            assert ask(at, want="status")["code"] == "off" and value()["code"] == "off"
            assert connect(show=True) == {"state": "waiting", "why": "connect"}
            shown("Connect this app: Perecix Scripts?"), shown("This also turns on Settings"), press("Decline"), gone()
            assert connect()["state"] == "declined" and connect()["state"] == "declined" and app.call("get_settings")["apps_enabled"] is False
            assert connect(show=True)["state"] == "waiting", "the button was pressed again"
            shown("Connect this app: Perecix Scripts?"), press("Connect"), gone()
            assert connect()["state"] == "connected" and app.call("get_settings")["apps_enabled"] is True
            r = ask(at, want="status")
            assert r["connected"] is True and r["reads"] == [] and r["expires"] == 0, r
            app.call("lock")
            assert ask(at, want="status")["why"] == "locked"
            app.call("unlock", password=drive.PASSWORD)
            app.call("apps_revoke", key=app.call("apps_list")["apps"][0]["key"])
            assert ask(at, want="status")["connected"] is False
            caller.write_text("weak")
            check("Perecix Scripts is connected by a button of its own, and that turns it on")
            app.call("set_settings", settings={**app.call("get_settings"), "apps_enabled": False})
            app.p.stdin.close()
            assert app.p.wait(15) == 0

            # Again, so the refusal is forgotten
            (data / "settings.json").write_text(json.dumps({**json.loads((data / "settings.json").read_text()), "apps_enabled": True}))
            app = drive.App(data)
            app.until("a page", lambda: app.ask(windows=True).get("tab") and app.js("tab", "!!document.querySelector('.tab')"))
            app.call("unlock", password=drive.PASSWORD)
            answer = later(script=None)
            shown("Connect this app: Sample app?"), press("Connect")
            shown("Sample app: may it read from the vault?")
            assert page("document.activeElement.textContent.trim()") == "Decline"
            press("Allow")
            r = answer()
            assert (r["state"], r["value"], r["copy"]) == ("value", SECRET, None), r
            gone()
            answer = later(script=None)
            shown("Sample app: may it read from the vault?"), choose(1), shown("If the vault is locked meanwhile"), press("Allow")
            assert answer()["value"] == SECRET
            gone()
            assert value(script=None)["value"] == SECRET, "for 15 minutes"
            assert value(script=None, field="username")["state"] == "waiting", "only that field"
            shown("Sample app: may it read from the vault?"), press("Decline"), gone()
            assert value(script=None, field="username")["state"] == "declined"
            assert app.call("apps_list")["passes"][0]["left"] > 800
            app.call("lock"), app.call("unlock", password=drive.PASSWORD)
            assert value(script=None)["state"] == "waiting"
            shown("Sample app: may it read from the vault?"), press("Decline"), gone()
            assert value(script=None)["state"] == "declined"
            check("an ordinary app is asked about at every reading, or for the chosen time, which ends when the vault is locked")

            # Perecix Scripts: each script, each entry, each field
            caller.write_text("scripts")
            assert ask(at, want="value", entry="Sample token", field="password")["code"] == "bad-question"
            answer = later()
            shown("Connect this app: Perecix Scripts?"), press("Connect")
            shown("Sample script: may it read from the vault?"), press("Allow")
            r = answer()
            ticket = r["copy"]
            assert r["value"] == SECRET and ticket and r["days"] is None, r
            gone()
            assert value()["value"] == SECRET and ask(at, want="allowed", entry="sample TOKEN", script=SCRIPT)["fields"] == ["password"]
            r = ask(at, want="status")["reads"]
            assert [(x["script"], x["entry"], x["fields"]) for x in r] == [("Sample script", "Sample token", ["password"])], r
            assert value(entry="Missing")["code"] == "no-entry" and value(entry="Twice")["code"] == "two-entries" and value(field="nothing")["code"] == "no-field"
            answer = later(field="username")
            shown("Until now it could read only another field"), press("Allow")
            assert answer()["value"] == "sample"
            gone()
            assert value()["value"] == SECRET, "the old field too"
            key = {"name": "API token", "value": "made-up key 1", "hidden": True}
            one = add(title="Sample key", kind="keys", username="", password="", custom_fields=[key])
            answer = later(entry="Sample key")
            shown("API token (key)"), press("Allow")
            assert answer()["value"] == key["value"]
            gone()
            assert value(entry="Sample key", field="api token")["value"] == key["value"]
            assert ask(at, want="allowed", entry="Sample key", script=SCRIPT)["fields"] == ["API token", "password"]
            app.call("save_entry", input={"entry": {**app.call("get_entry_for_edit", id=one), "custom_fields": [key, {**key, "name": "Other"}]}})
            assert value(entry="Sample key")["code"] == "which-key" and value(entry="Sample key", field="API token")["value"] == key["value"]
            app.call("apps_revoke", key="trial:scripts", grant=next(g["id"] for g in app.call("apps_list")["grants"] if g["entry"] == one))
            check("the only key of an entry is read as its password, and one of more by its name")
            changed = {**SCRIPT, "hash": "b" * 64}
            answer = later(script=changed)
            shown("The script has changed since you allowed it"), press("Decline")
            assert answer()["state"] == "declined"
            gone()
            check("a script reads what it was allowed; another field or a changed script is asked about")

            # Locked: nothing but a word about the copy
            r = value()
            ticket = r["copy"]
            app.call("lock")
            r = value(copy=ticket)
            assert r == {"state": "waiting", "why": "locked", "copy": True}, r
            assert value(copy=ticket, script=changed)["copy"] is False and value(copy="x")["copy"] is False and value()["copy"] is False
            value(show=True)
            shown("This is waiting for you to unlock the vault"), shown("Sample script")
            app.call("unlock", password=drive.PASSWORD)
            app.call("save_entry", input={"entry": {**app.call("get_entry_for_edit", id=first), "password": OTHER}})
            app.call("lock")
            assert value(copy=ticket)["copy"] is False, "the password has changed"
            app.call("unlock", password=drive.PASSWORD)
            r = value()
            assert r["value"] == OTHER
            app.call("lock")
            assert value(copy=r["copy"])["copy"] is True
            app.call("unlock", password=drive.PASSWORD)
            check("a locked vault gives out nothing, only tells whether what was read before is still allowed and the same")

            app.call("change_password", old=drive.PASSWORD, new=drive.PASSWORD + "2")
            assert value()["value"] == OTHER
            seen = app.call("apps_list")
            assert {a["name"] for a in seen["apps"]} == {"Sample app", "Perecix Scripts"} and seen["uses"][0]["script"] == "Sample script" and seen["grants"][0]["uses"] > 3, seen
            assert SECRET not in json.dumps(seen, ensure_ascii=False) and OTHER not in json.dumps(seen)
            sealed = (data / "access.sealed").read_bytes()
            assert b"Sample" not in sealed and OTHER.encode() not in sealed
            press("Settings"), press("Apps"), shown("What was read?"), shown("Sample script → Sample token"), shown("expires on")
            press("Revoke")
            app.until("revoked", lambda: not app.call("apps_list")["grants"])
            assert value()["state"] == "waiting"
            shown("Sample script: may it read from the vault?"), press("Decline"), gone()
            assert value()["state"] == "declined"
            check("the permissions outlive a new master password, are sealed, listed, and can be revoked")

            # The pages load again by themselves, so nobody is there to get the answer.
            settings = {**app.call("get_settings"), "language": "hu"}
            app.js("tab", f"(window.__TAURI_INTERNALS__.invoke('set_settings', {json.dumps({'settings': settings})}), 1)")
            press("Beállítások"), press("Alkalmazások"), shown("Erősen ellenőrizhető"), shown("Gyengén ellenőrizhető"), shown("jelszó")
            check("it speaks Hungarian too")

            (data / "access.sealed").write_bytes(sealed[:-1] + bytes([sealed[-1] ^ 1]))
            assert value()["why"] == "connect"
            check("a permission that somebody has written into the file does not count")
            app.p.stdin.close()
            assert app.p.wait(15) == 0
        finally:
            app.p.kill()


if __name__ == "__main__":
    main()
