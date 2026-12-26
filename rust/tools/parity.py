"""Hold the Rust core against the Python app on a copy of a real library.

    python rust/tools/parity.py <library folder> [vrg-cli.exe]

Copies the database (never opens the original), asks both sides the same few hundred
questions, and compares the photo ids in order. Then the thumbnails' file names and what
each photo's own metadata says. Under a minute.
"""
import json
import os
import random
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, ROOT)
src = os.path.abspath(sys.argv[1])
cli = sys.argv[2] if len(sys.argv) > 2 else os.path.join(ROOT, "rust", "target", "release", "vrg-cli.exe")
box = tempfile.mkdtemp(prefix="vrg-parity-")
bad = 0


def check(what, ok, more=""):
    global bad
    bad += not ok
    print(("ok    " if ok else "FAIL  ") + what + (f"  {more}" if more else ""), flush=True)


def run(what, text=None, folder=None):
    r = subprocess.run([cli, folder or box, what], input=text, capture_output=True, text=True, encoding="utf-8")
    if r.returncode:
        sys.exit(f"vrg-cli {what}: {r.stderr}")
    print("      " + r.stderr.strip().replace("\n", " | "))
    return r.stdout.splitlines()


try:
    for name in ("vrgallery.db", "vrgallery.db-wal"):
        if os.path.exists(os.path.join(src, name)):
            shutil.copy2(os.path.join(src, name), box)
    from vrgallery import imaging, paths
    paths.set_appdir(box)
    from vrgallery.db import Database, PhotoFilter
    db = Database()
    one = lambda sql: [r[0] for r in db._conn.execute(sql) if r[0]]
    worlds, names = one("SELECT DISTINCT world_id FROM photos"), one("SELECT DISTINCT name FROM photo_players")
    tagged, days = one("SELECT DISTINCT name FROM photo_tags"), one("SELECT DISTINCT day FROM photos")
    avatars, sessions = one("SELECT DISTINCT avatar_name FROM photos"), one("SELECT DISTINCT session_id FROM photos")
    titles, albums = one("SELECT DISTINCT world_name FROM photos"), one("SELECT id FROM albums")
    rnd = random.Random(7)
    some = lambda l, n: rnd.sample(l, min(n, len(l)))
    ask = [{}, {"sort_asc": True}, {"favorites": True}, {"media": "video"}, {"media": "photo"}, {"person": "nobody at all"}]
    ask += [{"world_id": w} for w in some(worlds, 40)] + [{"person": n} for n in some(names, 60) + some(tagged, 40)]
    ask += [{"day": d} for d in some(days, 20)] + [{"avatar": a} for a in some(avatars, 20)]
    ask += [{"session_id": s} for s in some(sessions, 20)] + [{"album_id": a} for a in albums]
    ask += [{"min_rating": n} for n in range(1, 6)]
    ask += [{"instance_type": t} for t in ("public", "friends", "friends+", "invite", "invite+", "group", "group+", "group-members")]
    ask += [{"date_from": a, "date_to": b} for a, b in zip(some(days, 20), some(days, 20))]
    for t in some(titles, 40) + some(names, 40):
        i = rnd.randrange(len(t))
        ask.append({"text": rnd.choice((t, t.upper(), t.lower(), t[i:i + 3]))})
    ask += [{"text": t} for t in ("%", "_", "\\", "a", ".png", "2026-08", "zzzz", "é", "Á", "'", '"')]
    ask += [{"text": "a", "favorites": True, "sort_asc": True}, {"text": "the", "media": "photo", "min_rating": 1}]
    ask = [a for a in ask if a.get("text", "x").strip()]

    got = [json.loads(x) for x in run("queries", "\n".join(json.dumps(a) for a in ask) + "\n")]
    wrong = []
    for a, ids in zip(ask, got):
        f = PhotoFilter(**{k: v for k, v in a.items() if k != "sort_asc"}, sort_desc=not a.get("sort_asc"))
        if [r["id"] for r in db.query_photos(f)] != ids:
            wrong.append(a)
    check(f"{len(ask)} questions, the same photos in the same order", len(got) == len(ask) and not wrong, str(wrong[:3]) if wrong else "")
    check("...and they were real questions", sum(bool(x) for x in got) > len(ask) * 0.6, f"{sum(bool(x) for x in got)} had photos")

    have = sum(os.path.exists(os.path.join(src, "thumbs", imaging.thumb_key(r["path"], r["mtime"], r["filesize"]) + ".jpg"))
               for r in db._conn.execute("SELECT path, mtime, filesize FROM photos WHERE missing=0 AND is_video=0"))
    line = run("thumbs", folder=src)[0]
    check("the same thumbnails are found", line.startswith(f"{have} found"), f"Rust: {line}; Python: {have}")

    wrong, n = [], 0
    path = {r["id"]: (r["path"], r["filename"]) for r in db._conn.execute("SELECT id, path, filename FROM photos")}
    for row in map(json.loads, run("meta")):
        pid, source, wid, world, inst, region, author, players, _w, _h, taken = row
        m, t = imaging.read_meta(path[pid][0]), imaging.parse_shot_time(path[pid][1])
        n += m is not None
        m = m or {"source": "none", "world_id": "", "world_name": "", "instance_type": "", "region": "", "author_name": "", "players": []}
        want = [m["source"], m["world_id"] or "", m["world_name"] or "", m["instance_type"], m["region"], m["author_name"] or "", [p[0] for p in m["players"]]]
        if want != [source, wid, world, inst, region, author, players] or (t and t.isoformat(timespec="milliseconds")) != taken:
            wrong.append((pid, want, row))
    check(f"every photo's own metadata reads the same ({n} had some)", n > 0 and not wrong, str(wrong[:2]) if wrong else "")
    db.close()
finally:
    shutil.rmtree(box, ignore_errors=True)
sys.exit(1 if bad else 0)
