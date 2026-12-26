"""What the pages show, Rust against the Python app: python tools/pages.py <library folder> [vrg-cli.exe]

Copies the database and never opens the original.
"""
import datetime
import json
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
import python_app  # noqa: E402, F401 -- vrgallery
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
bad = 0


def check(what, a, b):
    global bad
    bad += a != b
    more = ""
    if a != b:
        odd = [(x, y) for x, y in zip(a, b) if x != y] if isinstance(a, (list, tuple)) else [(a, b)]
        more = f"Python {len(a) if hasattr(a, '__len__') else a}, Rust {len(b) if hasattr(b, '__len__') else b}; {str(odd[:1])[:600]}"
    elif isinstance(a, (list, tuple)):
        more = str(len(a))
    print(("ok    " if a == b else "FAIL  ") + what + (f"  {more}" if more else ""), flush=True)


src = os.path.abspath(sys.argv[1])
cli = os.path.abspath(sys.argv[2]) if len(sys.argv) > 2 else os.path.join(ROOT, "target", "release", "vrg-cli.exe")
box = tempfile.mkdtemp(prefix="vrg-pages-")
try:
    for name in ("vrgallery.db", "vrgallery.db-wal", "config.json"):
        if os.path.exists(os.path.join(src, name)):
            shutil.copy2(os.path.join(src, name), box)
    from vrgallery import moments, paths
    paths.set_appdir(box)
    from vrgallery.config import Config
    from vrgallery.db import Database
    from vrgallery.pages import CleanupPage
    db, me = Database(), Config().self_names
    # the Python app takes a world's latest name from photos that are gone, too
    db._conn.execute("DELETE FROM photos WHERE missing=1")
    db._conn.commit()
    sizes = dict(db._conn.execute("SELECT id, filesize FROM photos").fetchall())
    now = datetime.datetime.now().replace(microsecond=0)
    r = subprocess.run([cli, box, "pages", now.isoformat()], capture_output=True, text=True, encoding="utf-8")
    if r.returncode:
        sys.exit(r.stderr)
    print("      " + r.stderr.strip().replace("\n", " | "))
    us = json.loads(r.stdout)

    card = lambda c: (c["key"], c["name"], c["count"], c["last"], c["cover"])
    check("worlds", sorted((r["world_id"], r["name"] or r["world_id"], r["cnt"], r["last"], r["cover_id"] or 0) for r in db.worlds_summary()), sorted(map(card, us["worlds"])))
    check("people", sorted((r["name"], r["name"], r["cnt"], r["last"], r["cover_id"] or 0) for r in db.people_summary(me)), sorted(map(card, us["people"])))
    check("avatars", sorted((r["name"], r["name"], r["cnt"], r["last"], r["cover_id"] or 0) for r in db.avatars_summary()), sorted(map(card, us["avatars"])))
    check("most first", [r["cnt"] for r in db.people_summary(me)], [c["count"] for c in us["people"]])
    # who comes first among people in equally many photos is anybody's choice
    title = lambda t: t if not t.startswith("With ") else "With people"
    check("moments", [(m["ids"], m["start"], m["end"], m["world"], len(m["people"]), title(m["title"].rpartition(" · ")[0])) for m in moments.detect(db.moment_rows(), db.players_by_photo(me))],
          [(m["ids"], m["start"], m["end"], m["world"], len(m["people"]), title(m["title"])) for m in us["moments"]])
    check("sessions", [(s["id"], s["world_name"], s["start_at"], s["end_at"], s["instance_type"], s["cnt"], s["bytes"], sorted(db.session_people(s["id"], me))) for s in db.sessions_with_photos(9999)],
          [(s["id"], s["world"], s["start"], s["end"], s["instance"], s["count"], s["bytes"], sorted(s["people"])) for s in us["visits"]])

    for k, year in enumerate([""] + [str(y) for y in db.years()]):
        a, b = db.stats(me, year), us["stats"][k]
        two = lambda l, n="name": sorted((r["c"], r[n]) for r in l if r["c"] > l[-1]["c"])      # the last places may be shared
        ours = lambda l: sorted((c["count"], c["name"]) for c in l if c["count"] > l[-1]["count"])
        check(f"statistics {year or 'of everything'}",
              (a["total"], a["bytes"], a["worlds"], a["people"], a["sessions"], tuple(a["busiest"]), [tuple(m) for m in a["months"]], two(a["top_worlds"]), two(a["top_people"]), two(a["top_avatars"]) if a["top_avatars"] else [],
               {int(h["h"]): h["c"] for h in a["hours"]}, sorted((r["c"], r["instance_type"]) for r in db.instance_summary(year)), sorted((r["c"], r["region"]) for r in db.region_summary(year))),
              (b["photos"], b["bytes"], b["worlds"], b["people"], b["sessions"], tuple(b["busiest"]), [tuple(m[:2]) for m in b["months"]], ours(b["top_worlds"]), ours(b["top_people"]), ours(b["top_avatars"]) if b["top_avatars"] else [],
               {h: c for h, c in enumerate(b["hours"]) if c}, sorted((c, n) for n, c in b["instances"]), sorted((c, n) for n, c in b["regions"])))
    from vrgallery import yearreview
    check("the best of each year", [[r["id"] for r in yearreview._pick_variety(db.year_best_candidates(y), 9)] for y in map(int, us["stats"][0]["years"])], us["best"])
    # the month the year's own photo is from shows its second best here
    covers = {p["key"]: p["cover"] for y in us["years"] for p in [y] + y["months"]}
    for level in ("year", "month"):
        rows = db.period_summary(level)
        mine = [p for y in us["years"] for p in ([y] if level == "year" else y["months"])]
        check(f"every {level}", [(r["k"], r["c"], r["b"]) for r in rows], [(p["key"], p["count"], p["bytes"]) for p in mine])
        check(f"and its best photo ({level})", [r["cover_id"] for r in rows if level == "year" or r["cover_id"] != covers[r["k"][:4]]], [p["cover"] for p, r in zip(mine, rows) if level == "year" or r["cover_id"] != covers[r["k"][:4]]])
    f = db.storage_forecast()
    check("bytes per month and in PNGs", ([tuple(m) for m in f["months"]], (f["png_count"], f["png_bytes"])), ([(m[0], m[2], m[1]) for m in us["stats"][0]["months"]], tuple(us["stats"][0]["png"])))

    a, b = [], []
    for p in us["persons"]:
        s = db.person_stats(p["name"], me)
        x, fs = s["basic"], s["first_session"]
        a.append((x["photos"], x["first_at"], x["last_at"], x["sessions"], x["worlds"], [tuple(m) for m in s["months"]], [r["c"] for r in s["worlds"]], [r["c"] for r in s["together"]], tuple(fs) if fs else None))
        b.append((p["photos"], p["first"], p["last"], p["sessions"], p["worlds"], [tuple(m) for m in p["months"]], [c["count"] for c in p["top_worlds"]], [c[1] for c in p["together"]], tuple(p["met"]) if p["met"] else None))
    check("25 people in detail", a, b)

    h = us["home"]
    s, z = db.last_sitting(me), h["sitting"]
    check("the last sitting", (s["start"].isoformat(), s["end"].isoformat(), round(s["mins"], 3), s["world_name"], s["instance_type"], [(w[0], w[1], round(w[2], 3)) for w in s["worlds"]], s["people_total"], s["photo_ids"], s["avatar"] or "",
                               sorted((round(d["minutes"], 3), d["name"], d["present"], d["photo_name"] or "") for d in s["people"])),
          (z["start"], z["end"], round(z["minutes"], 3), z["world"], z["instance"], [(w[0], w[1], round(w[2], 3)) for w in z["worlds"]], z["people_total"], z["ids"], z["avatar"],
           sorted((round(d["minutes"], 3), d["name"], d["present"], d["photo_name"]) for d in z["people"])))
    check("figures", (db.counts()[0], db.counts()[1], db.distinct_days()), (h["photos"], h["bytes"], h["days"]))
    check("on this day", [(int(r["y"]), r["cnt"]) for r in db.memories(now.strftime("%m-%d"), now.year)][:5], [(int(m["day"][:4]), m["count"]) for m in h["memories"]])
    check("lately", [r["last_day"] for r in db.recent_worlds(6)], [c["last"][:10] for c in h["lately"]])
    away = []
    for r in db.people_last_seen(me, 8):
        last, first = (datetime.date.fromisoformat(r[k][:10]) for k in ("last_at", "first_at"))
        if (now.date() - last).days >= 90 and (last - first).days >= 30:
            away.append(((now.date() - last).days, (last - first).days, r["c"]))
    check("not seen in a while", (len(away), sorted((g[0] for g in away), reverse=True)[:6]), (h["drifted_total"], [d["gone"] for d in h["drifted"]]))

    dark, bursts, doubles, large = us["clean"]
    ids = lambda rows: sorted(r["id"] for r in rows)
    check("dark photos", ids(db.black_photos()), sorted(i for g in dark for i in g["ids"]))
    check("large files", [r["filesize"] for r in db.largest(200) if r["filesize"] >= 4 << 20], [sizes[i] for g in large for i in g["ids"]])
    runs, cur, prev = [], [], None
    for r in db.photos_time_ordered():
        t = datetime.datetime.fromisoformat(r["taken_at"])
        if prev and (t - prev).total_seconds() <= 2.5:
            cur.append(r["id"])
        else:
            runs.append(cur)
            cur = [r["id"]]
        prev = t
    check("bursts", [g for g in runs + [cur] if len(g) >= 3], [g["ids"] for g in bursts])

    class Page:
        main = type("M", (), {"db": db})
        DUPE_DISTANCE, DUPE_LUMA_DELTA = CleanupPage.DUPE_DISTANCE, CleanupPage.DUPE_LUMA_DELTA
    check("doubles, the one to keep first", [[r["id"] for r in g] for g in CleanupPage._duplicate_groups(Page())], [g["ids"] for g in doubles])
    db.close()
finally:
    shutil.rmtree(box, ignore_errors=True)
print("all good" if not bad else f"{bad} FAILED")
sys.exit(bool(bad))
