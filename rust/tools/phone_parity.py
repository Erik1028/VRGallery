"""Hold the phone's answers against the Python app's: python rust/tools/phone_parity.py <vrgallery.exe> <copy of a library>

Both serve copies of the same library, for this PC only, and every kind of address is asked of both.
Nothing is written to the library given, and no photo is touched. About half a minute.
"""
import hashlib
import http.client
import io
import json
import os
import random
import shutil
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
import zipfile
from urllib.parse import quote

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(os.path.dirname(HERE)))
sys.stdout.reconfigure(encoding="utf-8")
EXE, LIB = (os.path.abspath(a) for a in sys.argv[1:3])
KEY = "a-key-for-testing-only-0123"
bad = 0


def check(what, ok, more=""):
    global bad
    bad += not ok
    print(("ok    " if ok else "FAIL  ") + what + (f"  {more}" if more != "" else ""), flush=True)


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class Side:
    def __init__(self, port):
        self.port, self.c = port, None

    def ask(self, path, method="GET", **headers):
        for again in (True, False):
            try:
                self.c = self.c or http.client.HTTPConnection("127.0.0.1", self.port, timeout=60)
                self.c.request(method, path, headers={"Cookie": "vrg_phone=" + KEY, **{k.replace("_", "-"): v for k, v in headers.items()}})
                r = self.c.getresponse()
                b = r.read()
                if r.getheader("Connection") == "close":
                    self.c = None
                return r, b
            except (http.client.HTTPException, OSError):
                self.c = None
                if not again:
                    raise

    def json(self, path):
        return json.loads(self.ask(path)[1])


def copy_of(top, name):
    d = os.path.join(top, name)
    os.makedirs(os.path.join(d, "thumbs"))
    for f in ("vrgallery.db", "vrgallery.db-wal"):
        if os.path.exists(os.path.join(LIB, f)):
            shutil.copy2(os.path.join(LIB, f), d)
    return d


def main():
    t0, top = time.monotonic(), tempfile.mkdtemp(prefix="vrg-phone-")
    from PIL import Image, ImageChops, ImageStat
    from vrgallery import paths, phoneweb
    from vrgallery.db import Database
    with open(os.path.join(LIB, "config.json"), encoding="utf-8") as f:
        cfg = json.load(f)
    port = free_port()
    ours, theirs = copy_of(top, "ours"), copy_of(top, "theirs")
    # a few thumbnails that are on the disk; the others are made as they are asked for
    db = sqlite3.connect(os.path.join(theirs, "vrgallery.db"))
    rows = db.execute("SELECT id, path, is_video, missing FROM photos").fetchall()
    db.close()
    with open(os.path.join(ours, "config.json"), "w", encoding="utf-8") as f:
        json.dump({"folders": cfg["folders"], "self_names": cfg["self_names"], "accent": cfg["accent"], "palette": cfg["palette"], "phone_enabled": True, "phone_port": port, "phone_token": KEY}, f)
    app = subprocess.Popen([EXE, "--data-dir", ours, "--full", "--tray", "--no-index", "--bin", os.path.join(top, "bin")])
    paths.set_appdir(theirs)
    pdb = Database(os.path.join(theirs, "vrgallery.db"))
    # the Python app takes a world's latest name from photos that are gone, too
    pdb._conn.execute("DELETE FROM photos WHERE missing=1")
    pdb._conn.commit()
    srv = phoneweb.PhoneServer(pdb, lambda: {"name": "VR Gallery"}, self_names=lambda: cfg["self_names"])
    try:
        assert srv.start(0, KEY, host="127.0.0.1"), srv.error
        a, b = Side(srv.port), Side(port)
        while time.monotonic() - t0 < 20:
            try:
                if b.json("/api/info")["photos"]:
                    break
            except OSError:
                pass
            time.sleep(.1)
        time.sleep(1)       # the folders are looked at after the database
        here = [r for r in rows if not r[3] and os.path.exists(r[1])]
        gone = [r[0] for r in rows if not r[3] and not os.path.exists(r[1])]
        if gone:
            print(f"      {len(gone)} photos of this copy are no longer on the disk: the Rust side leaves them out, so numbers may differ")

        x, y = a.json("/api/info"), b.json("/api/info")
        check("info", x == y, f"{x} {y}" if x != y else x)
        worlds, people = a.json("/api/worlds"), a.json("/api/people")
        albums, months = a.json("/api/albums"), a.json("/api/months")
        day = a.json("/api/photos?limit=1")["items"][0]["d"]
        wrong, n, ms = [], 0, []
        asks = ["", "f=fav", "f=world", f"f=world&world={worlds[0]['id']}", f"world={worlds[3]['id']}&offset=5&limit=7", "limit=500", "limit=0", "offset=99999", "offset=x", "offset=-3",
                f"day={day}", f"month={months[1]['k']}", "month=2026-99", "album=x", "album=12345", "q=" + quote("the "), "q=%C3%A1", "q=" + "x" * 90, "f=fav&q=a", "q=+++"]
        asks += [f"person={quote(p['name'])}" for p in people[:3]] + [f"album={x['id']}" for x in albums[:3]]
        for q in asks:
            x = a.json("/api/photos?" + q)
            t = time.perf_counter()
            y = b.json("/api/photos?" + q)
            ms.append((time.perf_counter() - t) * 1000)
            n += len(x["items"])
            if x != y:
                wrong.append((q, x["total"], y["total"]))
        check(f"{len(asks)} lists of photos ({n} rows)", not wrong, wrong[:4] or f"{sum(ms) / len(ms):.1f} ms each")

        by = lambda l, *k: sorted((tuple(x[i] for i in k) for x in l), key=str)
        for name, x, k in (("worlds", worlds, ("id", "name", "n", "cover", "last")), ("people", people, ("name", "n", "cover", "last")), ("albums", albums, ("id", "name", "n", "cover")), ("months", months, ("k", "n", "cover"))):
            y = b.json("/api/" + name)
            if name == "people" and len(x) == 400:          # the last places may be shared
                x, y = ([p for p in l if p["n"] > l[-1]["n"]] for l in (x, y))
            d = [p for p in zip(by(x, *k), by(y, *k)) if p[0] != p[1]]
            check(f"{name} ({len(x)})", len(x) == len(y) and not d, d[:2] or "")
        x, y = a.json("/api/home"), b.json("/api/home")
        d = {k: (x[k], y.get(k)) for k in x if k not in ("random_day", "people") and x[k] != y.get(k)}
        check("the front page", not d and [p["n"] for p in x["people"]] == [p["n"] for p in y["people"]] and len(b.json("/api/photos?day=" + y["random_day"])["items"]) >= 5, str(d)[:300] if d else "")

        pick = random.Random(5).sample(here, 60)
        d = [r[0] for r in pick if a.json(f"/api/photo/{r[0]}") != b.json(f"/api/photo/{r[0]}")]
        check("60 photos' details", not d, d[:5] or "")

        still = [r for r in pick if not r[2]]
        apart = lambda i, j: max(ImageStat.Stat(ImageChops.difference(i, j)).mean) if i.size == j.size else 999

        def pictures(kind, l, px):
            """Each held against the photo itself, sharply made smaller: ours may not be further off than theirs."""
            far, sizes = [], [0, 0]
            for r in l:
                (p, x), (q, y) = a.ask(f"/{kind}/{r[0]}"), b.ask(f"/{kind}/{r[0]}")
                i, j = Image.open(io.BytesIO(x)).convert("RGB"), Image.open(io.BytesIO(y)).convert("RGB")
                sizes[0] += len(x)
                sizes[1] += len(y)
                exact = Image.open(r[1]).convert("RGB")
                exact.thumbnail((px, px), Image.LANCZOS)
                off = apart(i, exact), apart(j, exact)
                if off[1] > off[0] * 1.15 + .3 or p.getheader("Content-Type") != q.getheader("Content-Type"):
                    far.append((r[0], i.size, j.size, off))
            check(f"{len(l)} pictures from /{kind}/", not far, far[:3] or f"{sizes[0] // len(l) // 1024} KB and {sizes[1] // len(l) // 1024} KB each")
        pictures("t", still[:8], 512)
        pictures("v", still[:6], 1600)
        took = []
        for s in (a, b):
            t = time.perf_counter()
            for r in still[7:13]:
                s.ask(f"/v/{r[0]}")
            took.append((time.perf_counter() - t) / 6 * 1000)
        print(f"      a new photo for the phone's screen takes {took[0]:.0f} ms there and {took[1]:.0f} ms here")

        same, r = [], still[0][0]
        for path, h in ((f"/o/{r}", {}), (f"/o/{r}", {"Range": "bytes=10-99"}), (f"/o/{r}", {"Range": "bytes=-50"}), (f"/o/{r}", {"Range": "bytes=999999999-"}), (f"/o/{r}?dl=1", {}), (f"/v/{r}?dl=1", {}),
                        ("/o/999999", {}), ("/o/x", {}), ("/nothing", {}), ("/z?ids=", {}), ("/z?ids=999999", {})):
            (p, x), (q, y) = a.ask(path, **h), b.ask(path, **h)
            heads = [[z.status] + [z.getheader(n) for n in ("Content-Range", "Content-Disposition", "Content-Type")] for z in (p, q)]
            if heads[0][0] > 400:
                heads = [z[:1] for z in heads]
            if heads[0] != heads[1] or ("/o/" in path and p.status < 300 and x != y):
                same.append((path, h, heads))
        check("originals, ranges, downloads, and what is not there", not same, same[:3] or "")

        ids = ",".join(str(r[0]) for r in still[:3])
        z = [zipfile.ZipFile(io.BytesIO(s.ask(f"/z?size=orig&ids={ids}")[1])) for s in (a, b)]
        check("a ZIP of originals", z[0].namelist() == z[1].namelist() and len(z[1].namelist()) == 3 and all(hashlib.md5(z[0].read(n)).digest() == hashlib.md5(z[1].read(n)).digest() for n in z[0].namelist()) and z[1].testzip() is None)
        z = [zipfile.ZipFile(io.BytesIO(s.ask(f"/z?ids={ids},{ids}")[1])) for s in (a, b)]
        check("a ZIP for the phone, names twice", z[0].namelist() == z[1].namelist() and len(z[1].namelist()) == 6 and z[1].testzip() is None and max(Image.open(z[1].open(z[1].namelist()[0])).size) == 1600, z[1].namelist()[3:4])
        (_, x), (_, y) = a.ask("/"), b.ask("/")
        cut = lambda s: s.split(b"</style>", 1)[1]
        check("the page itself", cut(x) == cut(y) and b"__" not in y[:3000], f"{len(y)} bytes")
    finally:
        app.kill()
        app.wait()
        srv.stop()
        pdb.close()
        shutil.rmtree(top, ignore_errors=True)
    print(f"{time.monotonic() - t0:.0f} s, " + (f"{bad} failed" if bad else "all good"))
    sys.exit(1 if bad else 0)


main()
