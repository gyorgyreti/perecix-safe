"""The tab of the real app tried from outside, with its own empty folder and vault, beside the user's own running one. The
pointer is not the real one either.

cargo build -p george-safe --features drive,tauri/custom-protocol
python3 app/test/drive.py target/debug/george-safe
"""
import json, os, pathlib, subprocess, sys, tempfile, threading, time

EXE = sys.argv[1] if __name__ == "__main__" else None
MAC = sys.platform == "darwin"
PASSWORD = "only for this trial"
# As 0.11.5 kept them, with everything about the tab that could be set then.
OLD = {"version": 5, "language": "en", "tab_edge": "left", "tab_monitor": "", "tab_ratio": 0.6, "tab_moved": 7, "tab_visible": True, "open_mode": "click", "open_delay_ms": 800,
       "close_delay_ms": 1500, "tab_color": "#1D4ED8", "tab_opacity": 0.2, "panel_width": 520, "font_size": 18,
       "autolock_minutes": 0, "lock_on_screen_lock": False}  # nobody may be at the computer
ENTRY = {"id": "", "title": "Sample", "username": "someone", "password": "not a real one", "urls": [""], "totp": "", "notes": "", "tags": [], "favorite": False, "on_tab": True, "color": "",
         "custom_fields": [], "expires": "", "created": 0, "modified": 0, "password_changed": 0, "deleted": 0, "history": [], "last_used": 0, "url_modes": [], "autofill": False, "autologin": False, "kind": ""}


class App:
    def __init__(self, folder):
        self.p = subprocess.Popen([EXE, "--autostart"], env={**os.environ, "PERECIX_SAFE_DATA": str(folder)}, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
        self.answers, self.lock = [], threading.Condition()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.p.stdout:
            if line.startswith("DRIVE "):
                with self.lock:
                    self.answers.append(json.loads(line[6:]))
                    self.lock.notify()
            else:
                print("app:", line, end="")

    def ask(self, **what):
        self.p.stdin.write(json.dumps(what) + "\n")
        self.p.stdin.flush()
        with self.lock:
            assert self.lock.wait_for(lambda: self.answers, 15), f"no answer: {what}"
            return self.answers.pop(0)

    def js(self, window, code):
        return self.ask(window=window, js=code)

    def call(self, command, **args):
        """One of the app's commands, as its pages call it."""
        self.js("tab", f"(window.done = null, window.__TAURI_INTERNALS__.invoke({json.dumps(command)}, {json.dumps(args)}).then((v) => (window.done = [v]), (e) => (window.done = [null, String(e)])), 1)")
        r = self.until(command, lambda: self.js("tab", "window.done"))
        assert len(r) == 1, (command, r[1])
        return r[0]

    def visible(self, name):
        return self.ask(windows=True).get(name, {}).get("visible", False)

    def where(self, name="tab"):
        """In the app's own units: points on a Mac, pixels on Windows. The tab itself: its window is larger."""
        k = self.js("tab", "devicePixelRatio")
        x, y, w, h = [n / (k if MAC else 1) for n in self.ask(windows=True)[name]["at"]]
        if name != "tab":
            return [x, y, w, h]
        r = self.js("tab", "(r => [r.x, r.y, r.width, r.height])(document.querySelector('.tab').getBoundingClientRect())")
        r = [n * (1 if MAC else k) for n in r]
        return [x + r[0], y + r[1], r[2], r[3]]

    def until(self, what, f, seconds=15):
        end = time.time() + seconds
        while time.time() < end:
            r = f()
            if r and not (isinstance(r, dict) and "error" in r):
                return r
            time.sleep(.05)
        raise AssertionError(f"never happened: {what}; windows: {self.ask(windows=True)}")


def hidden_from_pictures(pid):
    """How many of the app's windows are kept out of pictures of the screen (Windows only)."""
    import ctypes
    from ctypes import wintypes
    user, n = ctypes.windll.user32, 0

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def one(h, _):
        nonlocal n
        owner, how = wintypes.DWORD(), wintypes.DWORD()
        user.GetWindowThreadProcessId(h, ctypes.byref(owner))
        if owner.value == pid and user.GetWindowDisplayAffinity(h, ctypes.byref(how)):
            n += how.value != 0
        return True

    user.EnumWindows(one, 0)
    return n


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        folder = pathlib.Path(tmp)
        kept = lambda: json.loads((folder / "settings.json").read_text())
        (folder / "settings.json").write_text(json.dumps(OLD))
        app = App(folder)
        check = lambda name: print("ok:", name)
        page = lambda code: app.js("tab-panel", code)
        try:
            app.until("a page", lambda: app.ask(windows=True).get("tab") and app.js("tab", "!!document.querySelector('.tab.left')"))
            app.ask(pointer=[0, 0, False])
            app.until("the tab", lambda: app.visible("tab"))
            wish = json.loads((folder / "tabs" / "safe.json").read_text())
            left, top, wide, tall = wish["area"]
            app.until("it is all there", lambda: abs(app.where()[0] - left) < 0.1)
            x, y, w, h = app.where()
            assert abs(w - wish["short"]) < 2 and abs(h - wish["long"]) < 2 and abs(y - top - (tall - h) * 0.6) < 2, (app.where(), wish)
            app.until("its look", lambda: app.js("tab", "(s => [s.backgroundColor, s.opacity])(getComputedStyle(document.querySelector('.tab')))") == ["rgb(20, 20, 20)", "0.85"])
            check("after the update the tab is where it was, and looks like that of the other apps")

            away = lambda: app.ask(pointer=[left + wide / 2, top + 5, False])
            over = lambda: app.ask(pointer=[x + w / 2, y + h / 2, False])
            opened, closed = (lambda: app.visible("tab-panel")), (lambda: not app.visible("tab-panel"))
            over(), app.until("the panel", opened)
            time.sleep(.5)
            px, py, pw, ph = app.where("tab-panel")
            assert abs(px - x - w) < 2, (px, x + w)
            app.ask(pointer=[px + pw / 2, py + ph / 2, False])
            time.sleep(.5)
            assert opened()
            away(), app.until("the panel is gone", closed)
            check("the panel opens under the pointer, stays under it, and closes without it")

            app.call("create_vault", password=PASSWORD)
            app.call("save_entry", input={"entry": ENTRY})
            app.call("lock")
            over(), app.until("the panel", opened)
            app.until("the names", lambda: page("document.querySelector('.locked .title')?.textContent") == "Sample")
            shut = app.js("tab", "document.querySelector('.tab svg').innerHTML")
            page(f"(i => {{ i.focus(); window.kept = document.activeElement === i; i.value = {json.dumps(PASSWORD)}; i.dispatchEvent(new Event('input')); return 1; }})(document.querySelector('#mp'))")
            assert page("window.kept"), "the field of the password does not get the keyboard"
            app.until("the button", lambda: page("(b => !b.disabled && (b.click(), true))(document.querySelector('.unlock [type=submit]'))"))
            app.until("the list", lambda: page("document.querySelector('.row .title')?.textContent") == "Sample")
            app.until("the open lock on the tab", lambda: app.js("tab", "document.querySelector('.tab svg').innerHTML") != shut)
            card = app.until("its size", lambda: (lambda c, r: c if abs(r[3] / wish["short"] * 18 - 20 - c) < 2 else None)(page("document.querySelector('section').offsetHeight"), app.where("tab-panel")))
            assert card > 100, card
            check("unlocks on the panel, shows the list, and the tab shows the lock")

            pin = "document.querySelector('[aria-pressed]')"
            page(f"({pin}.click(), 1)"), app.until("pinned", lambda: app.call("panel_pinned"))
            away(), time.sleep(.6)
            assert opened(), "a pinned panel was closed"
            page(f"({pin}.click(), 1)"), app.until("the panel is gone", closed)
            check("the pinned panel stays")

            app.ask(menu="panel"), app.until("the panel", opened)
            time.sleep(.6)
            assert opened() and app.call("panel_pinned")
            app.ask(menu="panel"), app.until("the panel is gone", closed)
            assert not app.call("panel_pinned")
            time.sleep(.2)  # it has to see that the pointer is not on the tab
            check("opens from the menu, and stays")

            touch = lambda kind, x: f"(() => {{ const t = document.querySelector('.tab'); t.setPointerCapture = () => {{}}; t.dispatchEvent(new PointerEvent('{kind}', {{ screenX: {x}, screenY: 0, button: 0, pointerId: 1, bubbles: true }})); return 1; }})()"
            click = lambda: (app.js("tab", touch("pointerdown", 0)), app.js("tab", touch("pointerup", 0)))
            over(), app.until("the panel", opened)
            click(), app.until("the panel is gone", closed)
            time.sleep(.5)
            assert closed(), "it opened again under the same pointer"
            click(), app.until("the panel", opened)
            away(), app.until("the panel is gone", closed)
            check("a click closes and opens it")

            app.ask(pointer=[x + w / 2, y + h / 2, True])
            app.js("tab", touch("pointerdown", 0)), app.js("tab", touch("pointermove", 20))
            app.until("it is dragged", lambda: app.js("tab", "!!document.querySelector('.drag')"))
            app.ask(pointer=[left + wide - 3, top + tall / 2, True])
            app.until("it is at the right edge", lambda: app.js("tab", "!!document.querySelector('.tab.right')") and app.where()[0] > left + wide / 2)
            app.ask(pointer=[left + wide - 3, top + tall / 2, False])
            app.until("it is let go", lambda: abs(app.where()[0] + w - left - wide) < 2 and kept()["tab_edge"] == "right")
            assert kept()["tab_moved"] > 7 and "tab_color" not in kept()
            check("it is dragged to another edge, and its place is kept")

            app.ask(menu="tab"), app.until("the tab is hidden", lambda: not app.visible("tab"))
            assert kept()["tab_visible"] is False
            app.ask(menu="panel"), app.until("the panel", opened)
            time.sleep(.6)
            assert opened()
            app.ask(menu="panel"), app.until("the panel is gone", closed)
            app.call("set_settings", settings={**app.call("get_settings"), "tab_visible": True})
            app.until("the tab", lambda: app.visible("tab"))
            check("the tab can be hidden, and the panel opens without it too")

            if sys.platform == "win32":
                assert hidden_from_pictures(app.p.pid) == 0
                app.call("set_settings", settings={**app.call("get_settings"), "hide_from_capture": True})
                app.until("the windows are kept out of pictures", lambda: hidden_from_pictures(app.p.pid) >= 2)
                check("the windows can be kept out of pictures of the screen")
            app.p.stdin.close()
            assert app.p.wait(15) == 0
        finally:
            app.p.kill()


if __name__ == "__main__":
    main()
