import ctypes, json, os, pathlib, subprocess, sys, threading, time, tkinter
from ctypes import c_void_p, c_double, c_uint32, c_size_t
from PIL import Image
if os.environ.get("GITHUB_ACTIONS") != "true": sys.exit("only on GitHub's machines")
class Point(ctypes.Structure): _fields_ = [("x", c_double), ("y", c_double)]
class Rect(ctypes.Structure): _fields_ = [("x", c_double), ("y", c_double), ("w", c_double), ("h", c_double)]
cg = ctypes.CDLL("/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices")
cf = ctypes.CDLL("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation")
def f(lib, name, res, *args): x = getattr(lib, name); x.restype, x.argtypes = res, args; return x
event = f(cg, "CGEventCreateMouseEvent", c_void_p, c_void_p, c_uint32, Point, c_uint32); post = f(cg, "CGEventPost", None, c_uint32, c_void_p)
grab = f(cg, "CGWindowListCreateImage", c_void_p, Rect, c_uint32, c_uint32, c_uint32)
iw, ih, ib = (f(cg, "CGImageGet" + n, c_size_t, c_void_p) for n in ("Width", "Height", "BytesPerRow"))
prov = f(cg, "CGImageGetDataProvider", c_void_p, c_void_p); data = f(cg, "CGDataProviderCopyData", c_void_p, c_void_p)
ptr = f(cf, "CFDataGetBytePtr", c_void_p, c_void_p); size = f(cf, "CFDataGetLength", c_size_t, c_void_p); free = f(cf, "CFRelease", None, c_void_p)
def mouse(x, y, what=5): e = event(None, what, Point(x, y), 0); post(0, e); free(e)
TABS = pathlib.Path.home() / "Library/Application Support/Perecix/tabs"
out = pathlib.Path(sys.argv[1]); out.mkdir(exist_ok=True)
me = json.loads((TABS / "safe.json").read_text()); left, top, wide, tall = me["area"]; long, short = me["long"], me["short"]
root = tkinter.Tk(); root.overrideredirect(True); root.geometry(f"400x{round(tall)}+{round(left + wide - 400)}+{round(top)}"); root.configure(bg="white"); root.attributes("-topmost", False); root.update(); root.lift(); root.update()
start = round((tall - long) * me["ratio"]); R = Rect(left + wide - 80, top + start - 60, 80, 300)
def shots(until, into):
    while not until.is_set():
        i = grab(R, 1, 0, 16)
        if not i: continue
        d = data(prov(i)); into.append((time.perf_counter(), iw(i), ih(i), ib(i), ctypes.string_at(ptr(d), size(d)))); free(d); free(i)
bad = 0
for run in range(6):
    start = round((tall - long) * json.loads((TABS / "safe.json").read_text())["ratio"])
    x, y, way = left + wide - 6, top + start + long * .7, 60 if run % 2 == 0 else -60
    mouse(left + 200, y); root.update(); time.sleep(.6)
    until, seen = threading.Event(), []; t = threading.Thread(target=shots, args=(until, seen)); t.start(); time.sleep(.1)
    mouse(x, y); time.sleep(.03); t0 = time.perf_counter(); mouse(x, y, 1); time.sleep(.05)
    for i in range(1, 31): mouse(x, y + way * i / 30, 6); time.sleep(.012)
    time.sleep(.3); up = time.perf_counter() - t0; mouse(x, y + way, 2); time.sleep(.7); until.set(); t.join()
    frames = [f for i, f in enumerate(seen) if i == 0 or f[4] != seen[i - 1][4]]
    dark = []
    for _, w, h, b, raw in frames:
        k = w / 80; dark.append(round(sum(raw[r * b + c * 4 + 1] < 110 for r in range(h) for c in range(round(w - 26 * k), w)) / k / k))
    print(f"run {run}: {len(seen)} looks, {len(frames)} pictures, up at {up:.3f}, {frames[0][1]}x{frames[0][2]}")
    print("  ", " ".join(f"{(f[0] - t0) * 1000:.0f}:{d}" for f, d in zip(frames, dark))); bad += sum(d < 1100 for d in dark)
    pics = [Image.frombuffer("RGB", (w, h), raw, "raw", "BGRX", b, 1) for _, w, h, b, raw in frames[:50]]
    strip = Image.new("RGB", (sum(p.width + 4 for p in pics), pics[0].height), "red"); at = 0
    for p in pics: strip.paste(p, (at, 0)); at += p.width + 4
    strip.save(out / f"run-{run}.png")
print("pictures where the tab is not whole:", bad)
