"""Reads the edge of the screen as fast as it can while the tab is dragged; writes what was seen as strips of pictures."""
import ctypes, json, os, pathlib, sys, threading, time, tkinter
from ctypes import wintypes
from PIL import Image
if os.environ.get("GITHUB_ACTIONS") != "true": sys.exit("only on GitHub's machines")
u, g = ctypes.windll.user32, ctypes.windll.gdi32
ctypes.windll.shcore.SetProcessDpiAwareness(2); ctypes.windll.winmm.timeBeginPeriod(1)
for f in (u.GetDC, g.CreateCompatibleDC, g.CreateDIBSection, g.SelectObject): f.restype = ctypes.c_void_p
g.CreateCompatibleDC.argtypes = [ctypes.c_void_p]; g.SelectObject.argtypes = [ctypes.c_void_p] * 2
g.CreateDIBSection.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint]
g.BitBlt.argtypes = [ctypes.c_void_p] + [ctypes.c_int] * 4 + [ctypes.c_void_p] + [ctypes.c_int] * 2 + [ctypes.c_uint]
TABS = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Perecix" / "tabs"
out = pathlib.Path(sys.argv[1]); out.mkdir(exist_ok=True)
me = json.loads((TABS / "safe.json").read_text()); left, top, wide, tall = map(round, me["area"])
long, short = me["long"], me["short"]
root = tkinter.Tk(); root.overrideredirect(True); root.geometry(f"{wide}x{tall}+{left}+{top}"); root.configure(bg="white"); root.update()
start = round((tall - long) * me["ratio"]); W, H, X, Y = 80, 300, left + wide - 80, top + start - 60
def shots(until, into):
    screen = u.GetDC(None); dc = g.CreateCompatibleDC(screen); head = (ctypes.c_uint32 * 10)(40, W, 2**32 - H, 1 | 32 << 16); bits = ctypes.c_void_p()
    bmp = g.CreateDIBSection(dc, head, 0, ctypes.byref(bits), None, 0); g.SelectObject(dc, bmp)
    while not until.is_set():
        g.BitBlt(dc, 0, 0, W, H, screen, X, Y, 0xCC0020); into.append((time.perf_counter(), ctypes.string_at(bits, W * H * 4)))
def mouse(x, y, what=None):
    u.SetCursorPos(round(x), round(y))
    if what: u.mouse_event(2 if what == "down" else 4, 0, 0, 0, 0)
bad = 0
for run in range(6):
    start = round((tall - long) * json.loads((TABS / "safe.json").read_text())["ratio"])
    x, y, way = left + wide - 6, top + start + long * .7, 60 if run % 2 == 0 else -60
    mouse(left + 200, y); root.update(); time.sleep(.6)
    until, seen = threading.Event(), []; t = threading.Thread(target=shots, args=(until, seen)); t.start(); marks = []
    mouse(x, y); mouse(x, y, "down"); marks.append(("down", time.perf_counter())); time.sleep(.05)
    for i in range(1, 31): mouse(x, y + way * i / 30); time.sleep(.012)
    time.sleep(.3); mouse(x, y + way, "up"); marks.append(("up", time.perf_counter())); time.sleep(.7); until.set(); t.join()
    # Only the pictures that are not the same as the one before.
    frames = [f for i, f in enumerate(seen) if i == 0 or f[1] != seen[i - 1][1]]
    t0 = marks[0][1]; dark = []
    for at, raw in frames:
        px = raw[1::4]; dark.append(sum(px[r * W + c] < 110 for r in range(H) for c in range(W - 26, W)))
    print(f"run {run}: {len(seen)} looks, {len(frames)} pictures, up at {marks[1][1] - t0:.3f}")
    print("  ", " ".join(f"{(f[0] - t0) * 1000:.0f}:{d}" for f, d in zip(frames, dark)))
    low = [i for i, d in enumerate(dark) if d < 1100]; bad += len(low)
    strip = Image.new("RGB", ((W + 4) * min(len(frames), 60), H), "red")
    for i, (_, raw) in enumerate(frames[:60]): strip.paste(Image.frombuffer("RGB", (W, H), raw, "raw", "BGRX", 0, 1), (i * (W + 4), 0))
    strip.save(out / f"run-{run}.png")
print("pictures where the tab is not whole:", bad)
