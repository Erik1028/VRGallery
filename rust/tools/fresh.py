"""The first start on a PC that never had VR Gallery, and what others may ask of the app: python fresh.py <vrgallery.exe> <pictures folder>

Nothing is read before the first page is answered; then photos and logs come in, and the Python app can open the library
that was made. A newer version is announced by a GitHub of the test's own, and the installer's call ends the app.
All of it in a temporary folder. Needs aiohttp.
"""
import asyncio
import ctypes
import json
import os
import shutil
import sqlite3
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
from page import SEEN, check, finish, window

EXE, OUT = (os.path.abspath(a) for a in sys.argv[1:3])
TOP = tempfile.mkdtemp(prefix="vrg-fresh-")
LIB, PICS, LOGS = (os.path.join(TOP, d) for d in ("lib", "pics", "logs"))
NEWEST = {"tag_name": "v9.1.0"}
asked = []


class GitHub(BaseHTTPRequestHandler):
    def do_GET(self):
        asked.append((self.path, dict(self.headers)))
        b = json.dumps(dict(NEWEST, body="x" * 9000)).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def log_message(self, *a):
        pass


def photos():
    from PIL import Image
    os.makedirs(PICS), os.makedirs(LOGS)
    for i in range(6):
        Image.new("RGB", (960, 540), (40 * i, 120, 200 - 30 * i)).save(os.path.join(PICS, f"VRChat_2026-08-05_19-0{i + 1}-00.000_960x540.png"))
    with open(os.path.join(LOGS, "output_log_2026-08-05_19-00-00.txt"), "w", encoding="utf-8") as f:
        f.write("2026.08.05 19:00:00 Debug      -  User Authenticated: Me (usr_0a)\n2026.08.05 19:00:10 Debug      -  [Behaviour] Entering Room: First World\n"
                "2026.08.05 19:00:11 Debug      -  [Behaviour] Joining wrld_10:1~hidden(usr_0a)~region(eu)\n2026.08.05 19:00:12 Debug      -  [Behaviour] OnPlayerJoined Sable (usr_0b)\n"
                "2026.08.05 19:30:00 Debug      -  [Behaviour] OnLeftRoom\n")
    old = time.time() - 3600
    for d in (PICS, LOGS):
        for n in os.listdir(d):
            os.utime(os.path.join(d, n), (old, old))


def sql(q, *a):
    c = sqlite3.connect(os.path.join(LIB, "vrgallery.db"), timeout=5)
    try:
        return c.execute(q, a).fetchall()
    finally:
        c.close()


def config():
    return json.load(open(os.path.join(LIB, "config.json"), encoding="utf-8"))


async def main():
    t0 = time.monotonic()
    photos()
    server = HTTPServer(("127.0.0.1", 0), GitHub)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    releases = f"http://127.0.0.1:{server.server_port}/latest"

    async with window(EXE, ["--data-dir", LIB, "--logs", LOGS, "--releases", releases], OUT, 9351) as page:
        check("a PC without a library starts with the first page", await page.until("typeof pages === 'object' && typeof info === 'object' && info && pages.now?.kind === 'welcome' && pages.el.querySelector('.hello .btn.main')") is not None)
        check("it says how many logs it found", "1 in " in await page.js("pages.el.textContent"))
        await page.picture("1-welcome")
        for skin in ("cyber", "win95"):
            await page.js(f"skins.wear('{skin}')")
            await asyncio.sleep(.5)
            check(f"it fits in {skin}", await page.js("pages.el.scrollWidth <= pages.el.clientWidth && [...pages.el.querySelectorAll('.btn')].every(b => b.scrollWidth <= b.clientWidth + 1)"))
            await page.picture(f"1-welcome-{skin}")
        await page.js("skins.wear('modern')")
        for k in ("Escape", "a", "f"):
            await page.key(k)
        hidden = await page.js("[...document.querySelectorAll('#lists, #more, .search')].every(e => getComputedStyle(e).visibility === 'hidden')")
        await asyncio.sleep(2.5)
        check("and there is nowhere else to go", hidden and await page.js("pages.now?.kind === 'welcome'"))
        check("nothing was read before the answer", sql("SELECT (SELECT COUNT(*) FROM photos), (SELECT COUNT(*) FROM logs), (SELECT COUNT(*) FROM sessions)") == [(0, 0, 0)] and not os.listdir(os.path.join(LIB, "thumbs")))

        await page.js(f"invoke('set', {{ key: 'folders', value: [{json.dumps(PICS)}] }})")
        check("another folder, and what is in it", await page.until("pages.el.querySelector('.found.ok p')?.textContent === '6 photos in it.'", 8) is not None)
        await page.click("pages.el.querySelector('.hello .btn.main')")
        check("then the photos", await page.until("!pages.now && grid.rows.ids.length === 6 && " + SEEN) is not None)
        for _ in range(80):
            if sql("SELECT COUNT(*) FROM photos WHERE scanned=1 AND world_name='First World'") == [(6,)]:
                break
            await asyncio.sleep(.1)
        check("with the world and the people from the logs", sql("SELECT COUNT(*) FROM photos WHERE scanned=1 AND world_name='First World' AND region='eu'") == [(6,)] and ("Sable",) in sql("SELECT DISTINCT name FROM photo_players"))
        check("it is remembered", config() == {"folders": [PICS], "onboarded": True}, str(config()))

        check("a newer version is told about", await page.until("!$('news').hidden && $('news').textContent === '9.1.0 is out'", 5) is not None)
        check("GitHub learns nothing but the version", len(asked) == 1 and asked[0][1].get("User-Agent", "").startswith("VRGallery/") and set(asked[0][1]) <= {"User-Agent", "Host", "Connection"}, str(asked[:1]))
        await page.picture("2-news")
        await page.js("side('settings')")
        await page.until("pages.el.querySelector('.set')")
        card = "[...pages.el.querySelectorAll('.card-s')].find(c => c.querySelector('h2').textContent === 'Updates')"
        check("in the settings too", "9.1.0 is out." in await page.js(card + ".textContent"))
        await page.js(card + ".scrollIntoView()")
        await page.picture("3-updates")
        NEWEST["tag_name"] = await page.js("info.version")
        await page.js("run('check_updates').then(() => refresh(true))")
        check("and gone when this is the newest", await page.until("$('news').hidden && " + card + ".textContent.includes('Look now')") is not None)
        await page.click(f"[...({card}).querySelectorAll('.set')].at(-1).querySelector('button, input')")
        for _ in range(30):
            if config().get("check_updates") is False:
                break
            await asyncio.sleep(.1)
        check("it can be switched off", config().get("check_updates") is False)

        # the same library again, with the Python app
        from vrgallery import paths
        paths.set_appdir(LIB)
        from vrgallery.db import Database, PhotoFilter
        shape = lambda: {t: {c[1:3] for c in sql(f"PRAGMA table_info({t})")} for t, in sql("SELECT name FROM sqlite_master WHERE type='table'")}
        before, indexes = shape(), sorted(sql("SELECT name FROM sqlite_master WHERE type='index'"))
        db = Database(os.path.join(LIB, "vrgallery.db"))
        check("the Python app finds nothing to add", len(db.query_photos(PhotoFilter())) == 6 and shape() == before and sorted(sql("SELECT name FROM sqlite_master WHERE type='index'")) == indexes)
        db.close()

        # what the installer does before it puts another version in place
        k = ctypes.WinDLL("kernel32", use_last_error=True)
        k.OpenEventW.restype = ctypes.c_void_p
        name = "VRGalleryRustQuit" + LIB.lower().replace("\\", "_").replace("/", "_").replace(":", "_")
        e = k.OpenEventW(2, 0, name)
        check("the installer can ask it to close", bool(e) and k.SetEvent(ctypes.c_void_p(e)))
        for _ in range(50):
            if page.app.poll() is not None:
                break
            await asyncio.sleep(.1)
        check("and it does", page.app.poll() == 0, str(page.app.poll()))
        page.gone = True

    server.shutdown()
    shutil.rmtree(TOP, ignore_errors=True)
    finish(t0)


asyncio.run(main())
