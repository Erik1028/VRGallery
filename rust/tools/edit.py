"""Change things in the real window with real clicks and keys, and look in the database: python edit.py <vrgallery.exe> <pictures folder>

And a photo taken while it is open finds its world in the log. Works on a little library of its own, made with the Python app's database code, in a temporary
folder; "recycled" photos go to a folder there and never to the Recycle Bin. Needs aiohttp.
"""
import asyncio
import ctypes
import json
import os
import shutil
import sqlite3
import struct
import sys
import tempfile
import time
import zlib

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
from page import READY, SEEN, check, finish, window

EXE, OUT = (os.path.abspath(a) for a in sys.argv[1:3])
TOP = tempfile.mkdtemp(prefix="vrg-edit-")
LIB, PICS, BIN, LOGS = (os.path.join(TOP, d) for d in ("lib", "pics", "bin", "logs"))


def png(path, left, right):
    w, h = 960, 540
    row = b"\0" + bytes(left) * (w // 2) + bytes(right) * (w // 2)
    chunk = lambda k, d: struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(row * h, 1)) + chunk(b"IEND", b""))


def library():
    for d in (LIB, PICS, BIN, LOGS):
        os.makedirs(d)
    from vrgallery import paths
    paths.set_appdir(LIB)
    from vrgallery.db import Database
    db = Database(os.path.join(LIB, "vrgallery.db"))
    items = []
    for i in range(24):
        day, name = f"2026-08-{1 + i // 6:02d}", f"VRChat_2026-08-{1 + i // 6:02d}_12-{i:02d}-00.000_960x540.png"
        p = os.path.join(PICS, name)
        png(p, (40 + i * 8, 120, 200 - i * 6), (220 - i * 7, 60 + i * 5, 90))
        st = os.stat(p)
        items.append(dict(path=p, folder=PICS, filename=name, taken_at=f"{day}T12:{i:02d}:00.000", day=day, filesize=st.st_size, mtime=st.st_mtime))
    db.upsert_photos(items)
    for pid in range(1, 25):
        db.set_deep(pid, 960, 540, 100.0, None)
        db.set_meta_photo(pid, {"world_id": "wrld_a", "world_name": "The Test World", "source": "vrcx", "players": [("Sable", "usr_1"), ("Willow", "usr_2")]})
    db.close()
    with open(os.path.join(LIB, "config.json"), "w", encoding="utf-8") as f:
        json.dump({"folders": [PICS], "self_names": ["Me"], "onboarded": True}, f)


LOG = """\
2026.08.05 19:00:00 Debug      -  User Authenticated: Me (usr_0a)
2026.08.05 19:00:10 Debug      -  [Behaviour] Entering Room: Log World
2026.08.05 19:00:11 Debug      -  [Behaviour] Joining wrld_10:1~hidden(usr_0a)~region(eu)
2026.08.05 19:00:20 Debug      -  [Behaviour] OnPlayerJoined Me (usr_0a)
2026.08.05 19:00:21 Debug      -  [Behaviour] Switching Me to avatar Fox
2026.08.05 19:00:30 Debug      -  [Behaviour] OnPlayerJoined Árvíz (usr_0b)
2026.08.05 19:59:00 Debug      -  [Behaviour] OnPlayerLeft Árvíz (usr_0b)
"""


class OldApp:
    """Holds the lock file as Qt's QLockFile does while the Python app runs."""
    path = os.path.join(LIB, "vrgallery.lock")

    def __enter__(self):
        k = ctypes.WinDLL("kernel32", use_last_error=True)
        k.CreateFileW.restype = ctypes.c_void_p
        self.h = ctypes.c_void_p(k.CreateFileW(self.path, 0xC0000000, 1, None, 1, 0x80, None))
        assert self.h.value != ctypes.c_void_p(-1).value, ctypes.get_last_error()
        self.close = lambda: k.CloseHandle(self.h)

    def __exit__(self, *a):
        self.close()
        os.remove(self.path)


def sql(q, *a):
    db = sqlite3.connect(os.path.join(LIB, "vrgallery.db"))
    try:
        return db.execute(q, a).fetchall()
    finally:
        db.close()


async def main():
    library()
    t0 = time.monotonic()
    tile = "grid.live.get({})".format
    async with window(EXE, ["--data-dir", LIB, "--bin", BIN, "--logs", LOGS], OUT, 9345) as page:
        async def becomes(name, q, want, *a, patience=3):
            for _ in range(patience * 20):
                got = sql(q, *a)
                if got == want:
                    break
                await asyncio.sleep(.05)
            check(name, got == want, "" if got == want else f"{got} and not {want}")

        await page.until(READY)
        await page.js("localStorage.sort = 'desc'; go({}); grid.setSize(195); level('days')")
        await page.until(SEEN)
        # newest first: tile 0 is photo 24, tile 1 is 23 ...
        await page.click(tile(0), ctrl=True)
        await page.click(tile(3), shift=True)
        check("Ctrl and Shift select", await page.js("grid.selected()") == [21, 22, 23, 24], str(await page.js("grid.selected()")))
        await page.click(tile(1))
        check("a plain click then only selects", await page.js("viewer.closed() && grid.selected().join()") == "21,22,24")
        await page.until("document.querySelector('#selbar b').textContent.includes('·')")
        await page.picture("5-selection")
        await page.key("f")
        await becomes("F makes them favorites", "SELECT id FROM photos WHERE favorite=1 ORDER BY id", [(21,), (22,), (24,)])
        check("the sidebar follows", await page.until("info.favorites === 3") is not None)
        await page.key("4")
        await becomes("4 gives four stars", "SELECT id, rating FROM photos WHERE rating>0 ORDER BY id", [(21, 4), (22, 4), (24, 4)])
        check("the selection stays through it", await page.js("grid.sel.size") == 3)
        check("the database was backed up first", os.listdir(os.path.join(LIB, "backups")) == [time.strftime("vrgallery-%Y-%m-%d.db")])

        await page.click("document.querySelector('#selbar button[title^=\"Add to album\"]')")
        await page.until("pop.shown")
        await page.click("[...document.querySelectorAll('#menu button')].at(-1)")
        await page.until("document.querySelector('dialog input')")
        await page.call("Input.insertText", text="Őszi képek")
        await page.key("Enter")
        await becomes("a new album with them", "SELECT a.name, COUNT(*) FROM albums a JOIN album_photos ap ON ap.album_id=a.id GROUP BY a.id", [("Őszi képek", 3)])
        await page.until("info.albums.length === 1")
        await page.key("Escape")
        check("Esc clears the selection", await page.js("grid.sel.size") == 0 and await page.js("document.getElementById('selbar').hidden"))

        check("what fails is not taken for done", await page.js("run('album_rename', { album: 999999, name: '' }).then(x => x === undefined)"))
        await page.js("document.getElementById('toasts').replaceChildren()")
        await page.click(tile(5), button="right")
        await page.until("pop.shown")
        await page.picture("6-menu")
        check("the menu knows the photo", "The Test World" in await page.js("pop.el.textContent"))
        await page.key("Escape")
        await page.click(tile(5) + ".querySelector('.f')")
        await becomes("the heart on a tile", "SELECT favorite FROM photos WHERE id=19", [(1,)])

        # the bin and back
        await page.click(tile(0), ctrl=True)
        await page.click(tile(1), ctrl=True)
        await page.key("Delete")
        await page.until("document.querySelector('dialog')")
        await page.picture("7-question")
        await page.key("Escape")
        await asyncio.sleep(.3)
        check("Esc in the question changes nothing", len(os.listdir(BIN)) == 0 and await page.js("grid.sel.size") == 2)
        await page.key("Delete")
        await page.until("document.querySelector('dialog')")
        await page.key("Enter")
        await becomes("Del and Enter move them to the bin", "SELECT id, missing, deleted_at IS NOT NULL FROM photos WHERE missing=1 ORDER BY id", [(23, 1, 1), (24, 1, 1)])
        check("the files went", len(os.listdir(BIN)) == 2 and len(os.listdir(PICS)) == 22)
        await page.until("info.deleted === 2")
        check("the grid closes up", await page.js("grid.rows.ids.length") == 22 and await page.js("grid.rows.days.map(d => d[1]).join()") == "4,6,6,6")
        await asyncio.sleep(2.5)
        check("and they do not come back by themselves", await page.js("grid.rows.ids.length") == 22)
        await page.js("go({ deleted: true })")
        check("Recently deleted has both, with pictures", await page.until("grid.pickOnly && grid.rows.ids.length === 2 && " + SEEN) is not None)
        await page.click(tile(0))
        check("there a click selects", await page.js("viewer.closed() && grid.sel.size") == 1)
        await page.picture("8-deleted")
        await page.js("go({})")
        await page.until("[...document.querySelectorAll('.toast button')].some(b => b.textContent === 'Undo')")
        await page.click("[...document.querySelectorAll('.toast button')].find(b => b.textContent === 'Undo')")
        await becomes("Undo brings them back", "SELECT COUNT(*), SUM(missing), SUM(favorite) FROM photos", [(24, 0, 4)])
        check("the files too", len(os.listdir(BIN)) == 0 and await page.until("grid.rows.ids.length === 24") is not None)

        # one photo, large
        await page.js("grid.clear()")
        await page.click(tile(2))
        await page.until("!viewer.closed() && viewer.full.complete && viewer.full.naturalWidth > 0")
        await page.key("t")
        check("T starts naming", await page.js("viewer.naming"))
        r = await page.js("(() => { const r = viewer.boxes.getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()")
        at = lambda fx, fy: (r[0] + r[2] * fx, r[1] + r[3] * fy)

        async def draw(a, b):
            await page.mouse("Moved", *at(*a))
            await page.mouse("Pressed", *at(*a))
            for k in range(1, 6):
                await page.mouse("Moved", *at(a[0] + (b[0] - a[0]) * k / 5, a[1] + (b[1] - a[1]) * k / 5))
            await page.mouse("Released", *at(*b))
        await draw((.2, .3), (.4, .7))
        await page.until("pop.shown")
        check("it asks who, people who were there first", "Sable" in await page.js("pop.el.querySelector('button').textContent"), await page.js("pop.el.textContent"))
        await page.picture("9-naming")
        await page.click("pop.el.querySelector('button')")
        await becomes("the name is kept", "SELECT photo_id, name, round(x,2), round(y,2), round(w,2), round(h,2), length(sig) FROM photo_tags", [(22, "Sable", .2, .3, .2, .4, 192)])
        await page.until("viewer.photo.tags.length === 1")
        await draw((.6, .3), (.8, .7))
        await page.until("pop.shown")
        await page.key("Escape")
        await asyncio.sleep(.3)
        check("Esc at the question drops the box", await page.js("viewer.boxes.children.length") == 1 and len(sql("SELECT 1 FROM photo_tags")) == 1)
        await page.key("Escape")
        check("Esc again ends naming, not the viewer", await page.js("!viewer.naming && !viewer.closed()"))
        await page.click(at(.3, .5))
        await page.until("pop.shown")
        await page.click("[...pop.el.querySelectorAll('button')].at(-1)")
        await becomes("a click on the name can remove it", "SELECT COUNT(*) FROM photo_tags", [(0,)])
        await page.key("2")
        await becomes("2 on a large photo", "SELECT rating FROM photos WHERE id=22", [(2,)])
        check("the panel follows", await page.until("viewer.info.querySelectorAll('.rate .on').length === 2") is not None)
        await page.key("Delete")
        await page.until("document.querySelector('dialog')")
        await page.key("Enter")
        check("after Del the next photo is there", await page.until("!viewer.closed() && viewer.id === 21") is not None)
        await page.key("Escape")

        # albums
        await page.click("document.querySelector('#albums button')", button="right")
        await page.until("pop.shown")
        await page.click("pop.el.querySelector('.danger')")
        await page.until("document.querySelector('dialog')")
        await page.key("Enter")
        await becomes("an album can be deleted", "SELECT (SELECT COUNT(*) FROM albums), (SELECT COUNT(*) FROM album_photos), (SELECT COUNT(*) FROM photos)", [(0, 0, 24)])
        await page.click("[...document.querySelectorAll('.toast button')].at(-1)")
        await becomes("and undone", "SELECT a.name, COUNT(*) FROM albums a JOIN album_photos ap ON ap.album_id=a.id GROUP BY a.id", [("Őszi képek", 3)])

        # a photo is taken while the old app is open, and then it closes
        await page.js("go({})")
        new = os.path.join(PICS, "VRChat_2026-08-05_19-30-00.000_960x540.png")
        with OldApp():
            with open(os.path.join(LOGS, "output_log_2026-08-05_19-00-00.txt"), "w", encoding="utf-8") as f:
                f.write(LOG)
            png(new, (250, 200, 40), (60, 60, 60))
            check("a new photo shows by itself", await page.until("grid.rows.ids[0] < 0") is not None)
            await page.click(tile(0))
            await page.until("!viewer.closed() && viewer.photo.fresh")
            check("while the old app is open it is the one that indexes", await page.until("document.getElementById('busy').textContent.includes('old VR Gallery')") is not None
                  and sql("SELECT COUNT(*) FROM photos") == [(24,)])
            await page.picture("10-new")
        await becomes("then this one does: world, instance and avatar from the log", "SELECT world_name, instance_type, region, avatar_name, meta_source, width, scanned FROM photos WHERE id>24",
                      [("Log World", "friends+", "eu", "Fox", "log", 960, 1)], patience=8)
        check("and who was there", sql("SELECT name FROM photo_players WHERE photo_id>24 ORDER BY name") == [("Me",), ("Árvíz",)])
        check("the photo on screen stays there and gets its number", await page.until("viewer.id === 25 && viewer.photo.world === 'Log World'") is not None and not await page.js("viewer.closed()"))
        await page.key("f")
        await becomes("F works on it at once", "SELECT favorite FROM photos WHERE id=25", [(1,)])
        check("every photo has its thumbnail file", await page.until("document.getElementById('busy').hidden") is not None and len(os.listdir(os.path.join(LIB, "thumbs"))) == 25, str(len(os.listdir(os.path.join(LIB, "thumbs")))))
        os.remove(new)
        await becomes("deleted in Explorer: gone, but not to the bin", "SELECT missing, deleted_at FROM photos WHERE id=25", [(1, None)], patience=10)
        check("and from the window", await page.until("viewer.closed() && !grid.rows.ids.includes(25)") is not None)

        # settings: locked while the old app is open
        await page.key("Escape")
        await page.click("document.querySelector('#more button')")
        await page.until("pages.now?.kind === 'settings' && pages.data")
        config = lambda: json.load(open(os.path.join(LIB, "config.json"), encoding="utf-8"))
        with OldApp():
            check("the settings are locked while the old app is open", await page.until("pages.el.querySelector('.note') && pages.el.querySelector('.dots button').disabled") is not None)
            check("and Rust refuses too", "old VR Gallery" in str(await page.js("invoke('set', { key: 'accent', value: 'mint' }).catch(e => e)")) and config().get("accent") is None)
            check("so does converting", "old VR Gallery" in str(await page.js("invoke('convert', { ids: [1] }).catch(e => e)")))
        check("and open up when it closes", await page.until("!pages.el.querySelector('.note')") is not None)
        await page.click("pages.el.querySelector('.dots [title=Amber]')")
        check("another accent, at once", await page.until("getComputedStyle(document.documentElement).getPropertyValue('--a') === '#ffb04a'", 3) is not None and config()["accent"] == "amber")
        await page.click("pages.el.querySelector('.dots [title=Ember]')")
        check("another theme", await page.until("document.documentElement.dataset.palette === 'ember'", 3) is not None)
        check("the rest of the file is as it was, and a copy is kept", config()["onboarded"] is True and json.load(open(os.path.join(LIB, "backups", time.strftime("config-%Y-%m-%d.json")), encoding="utf-8")).get("accent") is None)
        await page.picture("11-settings")

        # the looks: a click, and it is there; no new start
        style = "[...pages.el.querySelectorAll('.seg button, .seg label')].find(b => b.textContent.trim() === '%s')"
        for name, skin, sheet, ground in [("Cyber", "cyber", "cyber.css", None), ("Windows 95", "win95", "win95.css", "rgb(192, 192, 192)")]:
            await page.click(style % name)
            on = await page.until(f"document.documentElement.dataset.skin === '{skin}' && [...document.querySelectorAll('link[data-skin]')].every(l => (l.media === 'all') === l.href.endsWith('{sheet}'))", 3)
            check(f"{name}, at once", on is not None and config()["skin"] == skin and (not ground or await page.until(f"getComputedStyle(document.body).backgroundColor === '{ground}'", 2) is not None))
            check("with only what it can change", await page.until("pages.data?.skin === '%s' && !pages.el.querySelector('.dots')" % skin, 3) is not None)
        await page.click(style % "Modern")
        check("and Modern again, in the colors from before", await page.until("document.documentElement.dataset.skin === 'modern' && document.documentElement.dataset.palette === 'ember' && getComputedStyle(document.documentElement).getPropertyValue('--a') === '#ffb04a' && pages.data?.skin === 'modern' && pages.el.querySelector('.dots')", 3) is not None and config()["skin"] == "modern")
        more = os.path.join(TOP, "more")
        os.makedirs(more)
        png(os.path.join(more, "VRChat_2026-08-06_10-00-00.000_960x540.png"), (10, 200, 200), (200, 10, 200))
        await page.js(f"pages.addFolder({json.dumps(more)})")
        await becomes("photos of another folder come in", "SELECT COUNT(*) FROM photos WHERE folder=? AND scanned=1", [(1,)], more, patience=8)
        check("and it is on the list", await page.until("pages.el.querySelectorAll('.set .icon').length === 2") is not None)
        await page.js("(() => { const i = pages.el.querySelector('[data-k=self_names]'); i.focus(); i.value = 'Me, Ő'; i.dispatchEvent(new Event('change')); })()")
        check("names", await page.until("info.self_names.includes('Ő')") is not None and config()["self_names"] == ["Me", "Ő"], str(config()["self_names"]))

        # PNG to JPG
        await page.click("[...document.querySelectorAll('nav button')].find(b => b.children[1].textContent === 'Photos')")
        await page.until("grid.rows.ids.length === 24 && " + SEEN)
        before = sql("SELECT id, favorite, rating, taken_at, world_name FROM photos WHERE id IN (20,21)")
        size = sql("SELECT SUM(filesize) FROM photos WHERE id IN (20,21)")[0][0]
        pngs = [os.path.basename(p) for p, in sql("SELECT path FROM photos WHERE id IN (20,21)")]
        await page.js("grid.clear(); grid.sel = new Set([20, 21]); grid.picked()")
        await page.js("act.convert(grid.selected()), 1")
        await page.until("document.querySelector('dialog')")
        await page.picture("12-convert")
        await page.key("Enter")
        await becomes("two PNGs become JPGs", "SELECT COUNT(*) FROM photos WHERE id IN (20,21) AND path LIKE '%.jpg' AND filename LIKE 'VRChat%.jpg' AND missing=0", [(2,)], patience=8)
        check("with everything known about them", sql("SELECT id, favorite, rating, taken_at, world_name FROM photos WHERE id IN (20,21)") == before, str(before[0]))
        files = sql("SELECT path, filesize, mtime FROM photos WHERE id IN (20,21)")
        check("the library knows the new files", all(os.path.getsize(p) == s and abs(os.path.getmtime(p) - m) < .01 for p, s, m in files))
        check("the originals are in the bin", all(any(b.endswith(p) for b in os.listdir(BIN)) and not os.path.exists(os.path.join(PICS, p)) for p in pngs) and len(pngs) == 2, f"{size // 1024} -> {sum(f[1] for f in files) // 1024} KB")
        await page.until("!grid.sel.size && document.querySelector('.toast')?.textContent.includes('converted')")
        await asyncio.sleep(5)
        check("and nothing came in twice", sql("SELECT COUNT(*) FROM photos") == [(26,)] and await page.js("grid.rows.ids.length") == 24, str(sql("SELECT COUNT(*) FROM photos")))

    # it opens in its look: known before the first line of the page runs
    saved = config()
    with open(os.path.join(LIB, "config.json"), "w", encoding="utf-8") as f:
        json.dump(dict(saved, skin="win95"), f)
    async with window(EXE, ["--data-dir", LIB, "--bin", BIN, "--logs", LOGS], OUT, 9341) as page:
        await page.until(READY)
        check("it opens in its look", await page.js("window.SKIN === 'win95' && document.documentElement.dataset.skin === 'win95' && !document.getElementById('mbar').hidden"))
        check("the library is as it was left", await page.js("grid.rows.ids.length") == 24)

    # the Python app opens it afterwards as if nothing happened
    from vrgallery.db import Database, PhotoFilter
    db = Database(os.path.join(LIB, "vrgallery.db"))
    check("the Python app reads it back", len(db.query_photos(PhotoFilter())) == 24 and [a["cnt"] for a in db.albums()] == [3]
          and len(db.recently_deleted()) == 1 and db._conn.execute("PRAGMA integrity_check").fetchone()[0] == "ok")
    db.close()
    shutil.rmtree(TOP, ignore_errors=True)
    finish(t0)


if __name__ == "__main__":
    asyncio.run(main())
