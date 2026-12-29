"""Exercise the bundled extension against the macOS drive build, in a disposable home."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer

import drive


class Login(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b"""<form><input id="u" autocomplete="username">
            <input id="p" type="password" autocomplete="current-password">
            <button type="button">Sign in</button></form>""")


def check(home, server):
    os.environ.update(HOME=str(home), CFFIXED_USER_HOME=str(home), TMPDIR=str(home))
    support = home / "Library/Application Support"
    data = support / "George Safe"
    profile = support / "Google/Chrome"
    data.mkdir(parents=True)
    # The worker may have no physical input for hours. Drive the synthetic vault's
    # lock explicitly instead of inheriting the workstation's idle timer.
    (data / "settings.json").write_text(
        json.dumps(
            {
                "browser_enabled": True,
                "language": "en",
                "autolock_minutes": 0,
                "lock_on_screen_lock": False,
            }
        )
    )
    url = f"http://127.0.0.1:{server.server_port}/"
    root = Path(__file__).resolve().parents[2]
    version = json.loads((root / "app/package.json").read_bytes())["version"]
    # Stage only the two test executables and the same resource tree used by the installer.
    binary = Path(sys.argv[1]).resolve()
    exe = home / "MacOS/george-safe"
    exe.parent.mkdir()
    for name in ("george-safe", "george-safe-bridge"):
        shutil.copy2(binary / name, exe.parent / name)
    shutil.copytree(root / "extension", home / "Resources/extension")
    drive.EXE = str(exe)
    app = drive.App(data)
    try:
        app.until(
            "drive UI",
            lambda: (
                app.ask(windows=True).get("tab")
                and app.js("tab", "!!document.querySelector('.tab')")
            ),
            30,
        )
        app.until("private socket", lambda: (data / "bridge.sock").is_socket())
        host = profile / "NativeMessagingHosts/hu.gyorgyreti.georgesafe.json"
        assert Path(json.loads(host.read_bytes())["path"]).samefile(
            exe.parent / "george-safe-bridge"
        )
        extension = data / "chrome-extension"
        assert (
            json.loads((extension / "manifest.json").read_bytes())["version"] == version
        )
        app.call("create_vault", password=drive.PASSWORD)
        entry = dict(drive.ENTRY, urls=[url], url_modes=["exact"], autofill=True)
        app.call("save_entry", input={"entry": entry})
        app.call("lock")
        with subprocess.Popen(
            [
                "node",
                str(Path(__file__).with_suffix(".mjs")),
                str(profile),
                str(extension),
                version,
                url,
            ],
            stdout=subprocess.PIPE,
            stdin=subprocess.PIPE,
            text=True,
        ) as child:
            try:
                for line in child.stdout:
                    print(line.strip(), flush=True)
                    if line.strip() == "pair":
                        app.until("pairing sheet", lambda: app.ask(pair_sheet=True))
                    elif line.strip() == "unlock":
                        app.call("unlock", password=drive.PASSWORD)
                    elif line.strip() == "lock":
                        assert len(app.call("browser_info")["pairings"]) == 1
                        app.call("lock")
                if child.wait(10):
                    raise RuntimeError("Chrome extension test failed")
            finally:
                if child.poll() is None:
                    child.terminate()
    finally:
        app.p.stdin.close()
        try:
            app.p.wait(8)
        except subprocess.TimeoutExpired:
            app.p.kill()
            app.p.wait()


if __name__ == "__main__":
    if sys.platform != "darwin" or not __debug__:
        raise SystemExit("Requires macOS and enabled assertions")
    with (
        tempfile.TemporaryDirectory(dir="/tmp", prefix="safe-") as tmp,
        HTTPServer(("127.0.0.1", 0), Login) as server,
    ):
        threading.Thread(target=server.serve_forever, daemon=True).start()
        check(Path(tmp).resolve(), server)
