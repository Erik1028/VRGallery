"""Hold the Rust indexer against the Python app's: python rust/tools/index.py <library folder> [vrg-cli.exe] [photos]

Two libraries are made from nothing in a temporary folder, one by each side, from the same newest
photos (150, or the number given) and the same VRChat logs, and every table is compared. Then the
Rust indexer runs over a copy of the whole library, which must only gain. Nothing is written to the
photos, the logs or the library given.
"""
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, ROOT)
bad = 0


def check(what, ok, more=""):
    global bad
    bad += not ok
    print(("ok    " if ok else "FAIL  ") + what + (f"  {more}" if more else ""), flush=True)


def quietly():
    import ctypes
    ctypes.windll.kernel32.SetPriorityClass(ctypes.c_void_p(-1), 0x40)      # idle


def deep(job):
    pid, path, key, box = job
    from vrgallery import imaging, paths
    paths.set_appdir(box)
    try:
        return pid, imaging.deep_scan(path, key)
    except Exception:
        return pid, None


def python_side(box, pool):
    """What the Python app does with a new library, without its window."""
    from vrgallery import imaging, paths, scanner
    from vrgallery.config import Config
    from vrgallery.db import Database
    paths.set_appdir(box)
    os.makedirs(paths.THUMB_DIR)
    db, cfg = Database(), Config()

    class Signal:
        def emit(self, *a):
            pass

    class Bridge:
        def __getattr__(self, name):
            return Signal()
    worker = scanner.IndexWorker(db, cfg, Bridge())
    worker._run()
    jobs = [(r["id"], r["path"], imaging.thumb_key(r["path"], r["mtime"], r["filesize"]), box) for r in db.unscanned()]
    for pid, r in pool.map(deep, jobs, chunksize=4):
        db.set_deep(pid, *((r["width"], r["height"], r["luma"], r["dhash"]) if r else (0, 0, None, None)))
        if r and r["vrcx"]:
            db.set_meta_photo(pid, r["vrcx"])
    db.close()


def rows(box, sql):
    db = sqlite3.connect(os.path.join(box, "vrgallery.db"))
    try:
        return db.execute(sql).fetchall()
    finally:
        db.close()


def rust_side(box):
    r = subprocess.run([cli, box, "index", logs], capture_output=True, text=True, encoding="utf-8", creationflags=0x4000)
    print("      " + "\n      ".join((r.stderr + r.stdout).strip().splitlines()))
    if r.returncode:
        sys.exit("vrg-cli index failed")
    return r.stdout.splitlines()


SESSIONS = "SELECT log_file, world_id, world_name, start_at, end_at, instance_type, region FROM sessions ORDER BY 1, 4, 2"
STAYS = "SELECT s.log_file, s.start_at, p.name, p.user_id, p.join_at, p.leave_at FROM session_players p JOIN sessions s ON s.id=p.session_id ORDER BY 1, 2, 3, 5, 6"
AVATARS = "SELECT log_file, at, player, avatar FROM avatar_events ORDER BY 1, 2, 3, 4"
PEOPLE = "SELECT p.path, x.name, x.user_id FROM photo_players x JOIN photos p ON p.id=x.photo_id ORDER BY 1, 2"
PLAIN = "p.path, p.folder, p.filename, p.taken_at, p.day, p.filesize, p.mtime, p.is_video, p.missing, p.width, p.height, p.scanned, p.world_id, p.world_name, p.meta_source, p.avatar_name, p.author_name, p.author_id, s.log_file, s.start_at"
PHOTOS = f"SELECT {PLAIN} FROM photos p LEFT JOIN sessions s ON s.id=p.session_id ORDER BY 1"

if __name__ == "__main__":
    src = os.path.abspath(sys.argv[1])
    cli = os.path.abspath(sys.argv[2]) if len(sys.argv) > 2 else os.path.join(ROOT, "rust", "target", "release", "vrg-cli.exe")
    many = int(sys.argv[3]) if len(sys.argv) > 3 else 150
    top = tempfile.mkdtemp(prefix="vrg-index-")
    pics, logs, py, rs, whole = (os.path.join(top, d) for d in ("pics", "logs", "py", "rs", "whole"))
    pool = ProcessPoolExecutor(6, initializer=quietly)
    try:
        for d in (pics, logs, py, rs, whole):
            os.makedirs(d)
        # the logs hold still while both sides read them: links would grow with the game
        real = os.path.join(os.path.expanduser("~"), "AppData", "LocalLow", "VRChat", "VRChat")
        for n in os.listdir(real):
            if n.startswith("output_log"):
                shutil.copy2(os.path.join(real, n), logs)
        shutil.copy2(os.path.join(src, "config.json"), whole)
        for name in ("vrgallery.db", "vrgallery.db-wal"):
            if os.path.exists(os.path.join(src, name)):
                shutil.copy2(os.path.join(src, name), whole)
        for (p,) in rows(whole, f"SELECT path FROM photos WHERE missing=0 ORDER BY taken_at DESC LIMIT {many}"):
            if os.path.isfile(p):
                shutil.copy2(p, pics)
        # and some that no name, no log and no reader helps with
        with open(os.path.join(pics, "broken.png"), "wb") as f:
            f.write(b"\x89PNG\r\n\x1a\n not really")
        with open(os.path.join(pics, "Clip 1.MP4"), "wb") as f:
            f.write(b"a video, as far as the name says")
        for n in ("broken.png", "Clip 1.MP4"):
            os.utime(os.path.join(pics, n), (1.76e9, 1.76e9))
        with open(os.path.join(src, "config.json"), encoding="utf-8") as f:
            me = json.load(f).get("self_names", [])
        for d in (py, rs):
            with open(os.path.join(d, "config.json"), "w", encoding="utf-8") as f:
                json.dump({"folders": [pics], "self_names": me, "onboarded": True}, f)
        from vrgallery import vrclog, paths
        paths.vrchat_log_dir = lambda: logs
        paths.set_appdir(rs)
        from vrgallery.db import Database
        Database().close()

        t = time.monotonic()
        with ThreadPoolExecutor(1) as side:         # both at once: this is about what they find
            rust = side.submit(rust_side, rs)
            python_side(py, pool)
            print(f"      Python: {time.monotonic() - t:.0f} s")
            said = rust.result()
        check("a second pass finds nothing to do", "changed: false" in said[-1], said[-1])

        for what, sql in (("photos", PHOTOS), ("sessions", SESSIONS), ("who was there and when", STAYS), ("avatar changes", AVATARS), ("people per photo", PEOPLE)):
            a, b = rows(py, sql), rows(rs, sql)
            odd = [(x, y) for x, y in zip(a, b) if x != y]
            check(f"the same {what}", a == b, f"{len(a)}" if a == b else f"{len(a)} and {len(b)}, {len(odd)} differ, first: {odd[:1]}")
        look = "SELECT path, luma, dhash, instance_type, region FROM photos ORDER BY path"
        a, b = rows(py, look), rows(rs, look)
        both = [(x, y) for x, y in zip(a, b) if x[2] and y[2]]
        bits = sorted(bin(int(x[2], 16) ^ int(y[2], 16)).count("1") for x, y in both)
        light = sorted(abs(x[1] - y[1]) for x, y in both)
        check("brightness as Python has it", light[-1] < 1.5, f"worst {light[-1]:.2f} of 255")
        check("the fingerprints for doubles too", bits[len(bits) * 95 // 100] <= 2 and bits[-1] <= 5, f"of 64 bits, median {bits[len(bits) // 2]}, 95% {bits[len(bits) * 95 // 100]}, worst {bits[-1]}")
        less = [(x, y) for x, y in zip(a, b) if x[3] and x[3:] != y[3:]]
        check("every instance Python knows, and more", not less, f"Python {sum(bool(x[3]) for x in a)}, Rust {sum(bool(x[3]) for x in b)} {less[:1] or ''}")
        jpg = lambda d: sorted(os.listdir(os.path.join(d, "thumbs")))
        check("the same thumbnail files", jpg(py) == jpg(rs), str(len(jpg(rs))))

        print("      the whole library:")
        os.makedirs(os.path.join(whole, "thumbs"))
        for n in os.listdir(os.path.join(src, "thumbs")):       # only that they are there counts here
            open(os.path.join(whole, "thumbs", n), "wb").close()
        keep = "SELECT id, path, favorite, rating, taken_at, world_id, world_name, missing, deleted_at, avatar_name, author_name FROM photos ORDER BY id"
        others = ("SELECT * FROM albums ORDER BY 1", "SELECT * FROM album_photos ORDER BY 1, 2", "SELECT photo_id, name, x, y, w, h FROM photo_tags ORDER BY 1, 2")
        was, had, inst = {r[0]: r for r in rows(whole, keep)}, [rows(whole, q) for q in others], dict(rows(whole, "SELECT id, instance_type FROM photos"))
        said = rust_side(whole)
        now = {r[0]: r for r in rows(whole, keep)}
        # what was empty may be known now: Pillow cannot open two of these files at all
        odd = [(r, now.get(i)) for i, r in was.items() if i not in now or any(a not in (None, "", b) for a, b in zip(r, now[i]))]
        more = sum(now[i] != r for i, r in was.items() if i in now)
        check("what was there is still there", not odd, f"{len(odd)} differ, first {odd[:2]}" if odd else f"{len(was)} photos, {len(now) - len(was)} new, {more} know more")
        check("albums and names in the frame untouched", [rows(whole, q) for q in others] == had, " ".join(str(len(x)) for x in had))
        after = dict(rows(whole, "SELECT id, instance_type FROM photos"))
        lost = [i for i in inst if inst[i] and after[i] != inst[i]]
        check("no instance lost", not lost, f"{sum(bool(v) for v in inst.values())} before, {sum(bool(v) for v in after.values())} now")
        check("and a second pass finds nothing to do", "changed: false" in said[-1], said[-1])
        check("with a copy from before", len(os.listdir(os.path.join(whole, "backups"))) == 1)
    finally:
        pool.shutdown()
        shutil.rmtree(top, ignore_errors=True)
    print("all good" if not bad else f"{bad} FAILED")
    sys.exit(bool(bad))
