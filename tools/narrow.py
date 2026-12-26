"""Runs of shots folded into one tile, the row of filters, a random day: python narrow.py <vrgallery.exe> <pictures folder> [<a copy of a library>]

On a library of its own. With a copy of a real one it also holds the runs against the Python app's rule. Needs aiohttp.
"""
import asyncio
import json
import os
import shutil
import sqlite3
import struct
import sys
import tempfile
import time
import zlib
from datetime import datetime

import python_app  # noqa: F401 -- vrgallery
from page import READY, SEEN, check, finish, window

EXE, OUT = (os.path.abspath(a) for a in sys.argv[1:3])
REAL = os.path.abspath(sys.argv[3]) if len(sys.argv) > 3 else None
TOP = tempfile.mkdtemp(prefix="vrg-narrow-")
LIB, PICS, LOGS = (os.path.join(TOP, d) for d in ("lib", "pics", "logs"))

# day, minute, second: single shots, a run of five, one of fourteen (twelve and two), two that are no run yet
SHOTS = [("2026-08-01", m, 0) for m in range(6)] + [("2026-08-02", 0, 0), ("2026-08-02", 5, 0)] + [("2026-08-02", 10, s) for s in range(0, 50, 10)] + \
        [("2026-08-02", 20, 0), ("2026-08-02", 20, 20), ("2026-08-02", 30, 0)] + [("2026-07-09", 40 + s // 60, s % 60) for s in range(0, 280, 20)]


def png(path, a, b):
    w, h = 480, 270
    row = b"\0" + bytes(a) * (w // 2) + bytes(b) * (w // 2)
    chunk = lambda k, d: struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(row * h, 1)) + chunk(b"IEND", b""))


def library():
    for d in (LIB, PICS, LOGS):
        os.makedirs(d)
    from vrgallery import paths
    paths.set_appdir(LIB)
    from vrgallery.db import Database
    db = Database(os.path.join(LIB, "vrgallery.db"))
    items = []
    for i, (day, m, s) in enumerate(SHOTS):
        p = os.path.join(PICS, f"VRChat_{day}_12-{m:02d}-{s:02d}.000_480x270.png")
        png(p, (30 + i * 6, 120, 210 - i * 5), (210 - i * 6, 50 + i * 5, 90))
        st = os.stat(p)
        items.append(dict(path=p, folder=PICS, filename=os.path.basename(p), taken_at=f"{day}T12:{m:02d}:{s:02d}.000", day=day, filesize=st.st_size, mtime=st.st_mtime))
    db.upsert_photos(items)
    for pid in range(1, len(SHOTS) + 1):
        db.set_deep(pid, 480, 270, 100.0, None)
        db.set_meta_photo(pid, {"world_id": "wrld_a", "world_name": "The Test World", "source": "vrcx", "players": [("Sable", "usr_1")]})
    db.close()
    c = sqlite3.connect(os.path.join(LIB, "vrgallery.db"))
    c.execute("UPDATE photos SET instance_type='friends+' WHERE day='2026-08-01'")
    c.execute("UPDATE photos SET instance_type='public' WHERE day<>'2026-08-01'")
    c.execute("UPDATE photos SET rating=4 WHERE id IN (1, 2, 9)")
    for start, end, world in (("2026-08-02T11:50:00", "2026-08-02T12:20:00", "The Test World"), ("2026-08-02T12:20:00", "2026-08-02T14:05:00", "Somewhere Else")):
        c.execute("INSERT INTO sessions (log_file, start_at, end_at, world_id, world_name, instance_type) VALUES ('output_log_test.txt', ?, ?, ?, ?, 'friends+')", (start, end, "wrld_" + world[:4], world))
    c.commit(), c.close()
    with open(os.path.join(LIB, "config.json"), "w", encoding="utf-8") as f:
        json.dump({"folders": [PICS], "self_names": ["Me"], "onboarded": True}, f)


def python_rule(rows, by_day):
    """GridModel._run_end, on (day, seconds)."""
    out, i = [], 0
    while i < len(rows):
        j = i + 1
        while j < len(rows) and j - i < 12 and rows[j][0] == rows[i][0]:
            a, b = rows[j - 1][1], rows[j][1]
            if a is None or b is None or abs(b - a) > 30.0:
                break
            j += 1
        if j - i >= 3:
            out.append([i, j - i])
        i = j
    return out


FILTER = "document.querySelector('#narrows [data-f={}]')"


async def pick(page, field, value):
    """What a hand does in a list or a date box."""
    await page.js(f"(e => {{ e.value = {json.dumps(value)}; e.dispatchEvent(new Event('change', {{ bubbles: true }})); }})({FILTER.format(field)})")


async def main():
    t0 = time.monotonic()
    library()
    async with window(EXE, ["--data-dir", LIB, "--logs", LOGS, "--no-index"], OUT, 9352) as page:
        await page.until(READY)
        n = len(SHOTS)
        await page.js("level('all')")
        check("all of them: nothing is folded", await page.js("grid.sections[0].m === grid.rows.ids.length && !document.querySelector('.tile.run')") and await page.js("grid.rows.ids.length") == n)
        await page.js("level('days')")
        await page.until(SEEN)
        cells = await page.js("grid.sections.map(s => [s.day, s.n, s.m])")
        check("by the day a run is one tile", cells == [["2026-08-02", 10, 6], ["2026-08-01", 6, 6], ["2026-07-09", 14, 3]], str(cells))
        check("with its count on it", await page.js("[...document.querySelectorAll('.tile.run .s')].map(e => +e.dataset.n).sort()") == [12, 5])
        check("it shows the last one taken", await page.js("(t => t.src.includes('/t/' + grid.rows.ids[t.index] + '?'))(document.querySelector('.tile.run'))") and await page.js("grid.rows.ids[document.querySelector('.tile.run').index]") in (13, 30))
        same = "grid.sections.every(s => Array.from({ length: s.m }, (_, k) => grid.cell(s, k)).every((i, k) => grid.slot(s, i) === k && grid.lead(i) === i)) && grid.rows.ids.every((_, i) => { const a = grid.lead(i); return a <= i && i < a + grid.folded(a); })"
        check("every photo has a tile, every tile a photo", await page.js(same))
        await page.picture("1-folded")

        # the keyboard walks over tiles
        await page.js("grid.select(0)")
        seen = [0]
        for _ in range(14):
            await page.key("ArrowRight")
            seen.append(await page.js("grid.at"))
        await page.key("ArrowLeft")
        check("the arrows go from tile to tile", seen == [0, 1, 2, 3, 8, 9, 10, 11, 12, 13, 14, 15, 16, 28, 29] and await page.js("grid.at") == 28, str(seen))

        # a click on the tile opens the viewer at the photo it shows, and all are there to page through
        tile = "[...document.querySelectorAll('.tile.run')].find(t => t.style.display !== 'none' && grid.rows.ids[t.index] === 13)"
        await page.click(tile)
        check("a click opens the photo it shows", await page.until("!viewer.closed() && viewer.id === 13") is not None)
        await page.key("ArrowRight")
        check("and the others follow", await page.until("viewer.id === 12") is not None)
        await page.key("Escape")
        await page.until("viewer.closed()")
        await page.until("document.querySelector('#view').hidden")

        # selecting it is selecting all of it
        await page.js("grid.clear()")
        await page.js("grid.toggle(3)")
        check("chosen as a whole", await page.js("grid.sel.size") == 5 and await page.js("document.querySelectorAll('.tile.sel').length") == 1)
        await page.js("grid.pivot = 2; grid.reach(3)")
        check("Shift takes all of it too", await page.js("grid.sel.size") == 6)
        await page.key("Escape")
        await page.js("grid.point(3)")
        check("and so do the keys", await page.js("act.ids()") == [13, 12, 11, 10, 9])

        await page.click(tile + ".querySelector('.s')")
        check("the badge lays it out", await page.until("grid.sections[0].m === 10 && document.querySelectorAll('.tile.run.open').length === 1") is not None and await page.js("viewer.closed()"))
        await page.picture("2-open")
        await page.click("document.querySelector('.tile.run.open .s')")
        check("and folds it again", await page.until("grid.sections[0].m === 6") is not None)
        await page.js("$('sort').click()")
        check("oldest first: still the last one taken", await page.until("grid.rows.ids[0] === 17") is not None and await page.js(f"[...document.querySelectorAll('.tile.run')].every(t => grid.face(t.index) === t.index + grid.folded(t.index) - 1 && t.src.includes('/t/' + grid.rows.ids[grid.face(t.index)] + '?')) && {same}"))
        await page.js("$('sort').click()")
        await page.until("grid.rows.ids[0] !== 17")
        await page.js("grid.drop([13, 12])")
        check("a run that lost some counts again", await page.js("grid.sections[0].m === 6 && grid.runs.get(3) === 3"))
        await page.js("grid.drop([11])")
        check("and two are no run", await page.js("grid.sections[0].m === 7 && !grid.runs.has(3)"))
        await page.js("load(false)")
        await page.until("grid.rows.ids.length === " + str(n))

        # the row of filters
        count = lambda k: page.until(f"grid.rows.ids.length === {k}", 4)
        await page.click("$('narrow')")
        check("the filters open", await page.until("!$('narrows').hidden && !$('chips').hidden && $('said').textContent === '30 photos'") is not None)
        check("no videos, nothing to choose there", await page.js(FILTER.format("media") + ".parentNode.hidden"))
        await page.picture("3-filters")
        await pick(page, "instance_type", "friends+")
        check("by instance", await count(6) is not None)
        await pick(page, "min_rating", "4")
        check("and by rating", await count(2) is not None and await page.js("$('said').textContent") == "2 photos")
        await page.click("$('narrow-off')")
        check("Clear brings all back, the row stays", await count(n) is not None and await page.js("!$('narrows').hidden && $('narrow-off').hidden"))
        await pick(page, "date_from", "0002-08-02")
        await asyncio.sleep(.2)
        check("a year half typed changes nothing", await page.js("!filter.date_from"))
        await pick(page, "date_from", "2026-08-01")
        await pick(page, "date_to", "2026-08-01")
        check("from a day to a day", await count(6) is not None)
        await page.js("(e => { e.value = 'nobody'; e.oninput({ target: e }); })($('search'))")
        check("together with the search", await count(0) is not None and await page.js("!$('narrows').hidden && !$('empty').hidden"))
        await page.js("(e => { e.value = ''; e.oninput({ target: e }); })($('search'))")
        await count(6)
        await page.js("side('stats')")
        await page.until("pages.now")
        await page.js("go({ date_from: '2026-07-01', date_to: '2026-07-31', label: 'July 2026' })")
        check("a month opened from a page starts clean", await count(14) is not None and await page.js("$('narrows').hidden && filter.instance_type === undefined"))
        await page.click("$('narrow')")
        await page.until("!$('narrows').hidden")
        check("its own days are not up for change", await page.js(FILTER.format("date_from") + ".parentNode.hidden && " + FILTER.format("date_to") + ".parentNode.hidden && !" + FILTER.format("min_rating") + ".parentNode.hidden"))
        await pick(page, "min_rating", "5")
        await count(0)
        await page.click("$('narrow')")
        check("closing the row takes the filters with it", await count(14) is not None and await page.js("filter.date_from === '2026-07-01' && $('narrows').hidden"))

        # the years: a page of cards, each month by its best photo
        names = "[...document.querySelectorAll('#levels button')].map(b => b.textContent + (b.classList.contains('on') ? '*' : '')).join()"
        await page.js("go({}, true)")
        await count(n)
        await page.click("document.querySelector('#levels button')")
        check("Years is a page of its own, and still Photos", await page.until("pages.now?.kind === 'years' && document.querySelectorAll('.deck.months .card').length === 3") is not None
              and await page.js(names) == "Years*,Months,Days,All" and await page.js("document.querySelector('#nav button.on span').textContent") == "Photos", await page.js(names))
        cards = await page.js("[...document.querySelectorAll('.deck.months .card')].map(c => [c.querySelector('b').textContent, c.querySelector('.txt span').textContent, +c.querySelector('img').src.split('/t/')[1].split('?')[0]])")
        check("the best photo of each, and none twice", cards == [["All of 2026", f"{n} photos", 9], ["August", "16 photos", 2], ["July", "14 photos", 30]], str(cards))
        await page.until("[...document.querySelectorAll('.deck.months img')].every(i => i.classList.contains('in'))")
        await page.picture("7-years")
        await page.key("a", ctrl=True)
        await page.key("Delete")
        check("nothing unseen can be chosen or deleted there", await page.js("!grid.sel.size && !document.querySelector('dialog[open]')"))
        await page.click("document.querySelectorAll('.deck.months .card')[2]")
        check("a month opens by the day", await count(14) is not None and await page.js("grid.level") == "days" and await page.js("$('said').textContent.startsWith('July 2026')"))
        await page.click("document.querySelectorAll('#levels button')[3]")
        check("which can be changed for it alone", await page.until("grid.level === 'all'") is not None and await page.js("localStorage.years") == "1" and await page.js(names) == "Years,Months,Days,All*")
        await page.key("Escape")
        check("and the way back is to the years", await page.until("pages.now?.kind === 'years'") is not None)
        await page.click("document.querySelector('.deck.months .card')")
        check("a year opens by the month", await count(n) is not None and await page.js("grid.level") == "months")
        await page.js("side('stats')")
        await page.until("pages.now?.kind === 'stats'")
        await page.click("document.querySelectorAll('#nav button')[1]")
        check("Photos comes back as it was left", await page.until("pages.now?.kind === 'years'") is not None)
        await page.js("location.reload()")
        await asyncio.sleep(.5)
        check("also after a start", await page.until("typeof pages === 'object' && pages.now?.kind === 'years' && document.querySelectorAll('.deck.months .card').length === 3") is not None)
        await page.click("document.querySelectorAll('#levels button')[2]")
        check("Days leads out of them", await count(n) is not None and await page.js(names) == "Years,Months,Days*,All" and not await page.js("localStorage.years"))

        # where you were, on every page
        said = "['em', 'b', 'small span'].map(q => document.querySelector('#pill ' + q).textContent)"
        await page.until("!$('pill').hidden")
        words = await page.js(said)
        check("where you were last, and for how long", words[:2] == ["Last in VRChat", "Somewhere Else"] and words[2].endswith("2h 15m in-world · 10 photos"), str(words))
        check("the same as on Home", await page.js("side('home').then(() => document.querySelector('.sit h3').textContent)") == "Somewhere Else")
        await page.js("side('stats')")
        await page.until("pages.now?.kind === 'stats'")
        await page.click("$('pill')")
        check("a click on it opens Home", await page.until("pages.now?.kind === 'home'") is not None)
        fits = []
        for skin in ("modern", "cyber"):
            await page.js(f"skins.wear('{skin}'); go({{}}, true)")
            for w in (840, 1000, 1240, 1241, 1280, 1600):
                await page.call("Emulation.setDeviceMetricsOverride", width=w, height=700, deviceScaleFactor=1, mobile=False)
                await asyncio.sleep(.1)
                fits.append(await page.js("$('w-close').getBoundingClientRect().right <= innerWidth && $('title').scrollWidth <= $('title').clientWidth && document.querySelector('.search').offsetWidth >= 60"))
        await page.call("Emulation.clearDeviceMetricsOverride")
        await page.js("skins.wear('modern')")
        check("the head of the window holds it all, however wide", all(fits), str(fits) if not all(fits) else "")

        # any day
        await page.js("side('home')")
        await page.until("pages.el.querySelector('.some')")
        await page.picture("4-home")
        await page.click("pages.el.querySelector('.some')")
        check("a random day", await page.until("!pages.now && ['2026-08-01', '2026-08-02', '2026-07-09'].includes(filter.day)") is not None)
        for skin in ("cyber", "win95"):
            await page.js(f"skins.wear('{skin}'); go({{}}, true).then(() => $('narrow').click())")
            await page.until("!$('narrows').hidden && " + SEEN)
            await asyncio.sleep(.4)
            check(f"the filters fit in {skin}", await page.js("[...$('narrows').children].filter(e => !e.hidden).every(e => { const r = e.getBoundingClientRect(); return r.width && r.right <= innerWidth && r.bottom <= $('body').getBoundingClientRect().top + 1; })"))
            await page.picture(f"5-{skin}")
            await page.js("side('home')")
            await page.until("pages.el.querySelector('.some')")
            await page.picture(f"6-home-{skin}")

    if REAL:
        async with window(EXE, ["--data-dir", REAL, "--no-index"], OUT, 9353) as page:
            await page.until(READY)
            c = sqlite3.connect(f"file:{os.path.join(REAL, 'vrgallery.db')}?mode=ro", uri=True)
            taken = dict(c.execute("SELECT id, taken_at FROM photos"))
            c.close()
            got = await page.js("invoke('query', { filter: { sort_asc: false } }).then(r => ({ ids: r.ids, days: r.days, runs: r.runs }))")
            days = [d for d, k in got["days"] for _ in range(k)]
            rows = [(d, datetime.fromisoformat(taken[i]).timestamp() if taken.get(i) else None) for d, i in zip(days, got["ids"])]
            want = python_rule(rows, True)
            check("the same runs as the Python app", got["runs"] == want and len(want) > 20, f"{len(want)} runs, {sum(k for _, k in want)} photos")

    shutil.rmtree(TOP, ignore_errors=True)
    finish(t0)


asyncio.run(main())
