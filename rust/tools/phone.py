"""The tray, the phone and the API of the running app: python phone.py <vrgallery.exe> <pictures folder>

On a little library of its own (edit.py makes it), for this PC only, on ports nobody uses. "Recycled"
photos go to a folder in it. Who gets in, what a phone may change, and that the app lives on in the
tray without its window. Needs aiohttp; reads the QR code off the screen when there is cv2. About half a minute.
"""
import asyncio
import contextlib
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time

import aiohttp

import aside
import edit
from edit import BIN, EXE, LIB, LOGS, PICS, TOP, sql
from page import READY, Page, check, fails, finish

OUT, DEBUG = os.path.abspath(sys.argv[2]), 9347
KEY = "a-key-for-testing-only-0123"


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


PHONE, API = free_port(), free_port()


def config():
    with open(os.path.join(LIB, "config.json"), encoding="utf-8") as f:
        return json.load(f)


async def main():
    os.makedirs(OUT, exist_ok=True)
    edit.library()
    db = config()
    db.update(phone_enabled=True, phone_port=PHONE, phone_token=KEY, api_enabled=True, api_port=API, close_to_tray=True)
    with open(os.path.join(LIB, "config.json"), "w", encoding="utf-8") as f:
        json.dump(db, f)
    t0, profile = time.monotonic(), tempfile.mkdtemp(prefix="vrg-profile-")
    env = dict(os.environ, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=f"--remote-debugging-port={DEBUG}", WEBVIEW2_USER_DATA_FOLDER=profile)
    args = [EXE, "--data-dir", LIB, "--full", "--bin", BIN, "--logs", LOGS]
    app = aside.Popen([*args, "--tray"], env=env)
    try:
        async with aiohttp.ClientSession(cookie_jar=aiohttp.DummyCookieJar()) as http:
            async def ask(path, method="GET", key=KEY, port=PHONE, body=None, **h):
                h = {k.replace("_", "-"): v for k, v in h.items()}
                if key:
                    h["Cookie"] = "vrg_phone=" + key
                async with http.request(method, f"http://127.0.0.1:{port}{path}", headers=h, data=body, allow_redirects=False) as r:
                    b = await r.read()
                    with contextlib.suppress(ValueError):
                        b = json.loads(b)
                    return r, b

            async def act(do, key=KEY, **data):
                r, b = await ask("/api/act", "POST", key, body=json.dumps({"do": do, **data}), X_VRG="1")
                return r.status, b

            async def until(f, s=8):
                end = time.monotonic() + s
                while time.monotonic() < end:
                    with contextlib.suppress(aiohttp.ClientError, OSError):
                        if x := await f():
                            return x
                    await asyncio.sleep(.05)

            async def tab():
                async with http.get(f"http://127.0.0.1:{DEBUG}/json") as r:
                    return next((t for t in await r.json() if t["type"] == "page"), None)

            async def page():
                t = await until(tab, 15)
                if not t:
                    sys.exit("FAIL  no window")
                p = Page(await http.ws_connect(t["webSocketDebuggerUrl"], max_msg_size=0), OUT)
                for d in ("Runtime", "Log", "Page"):
                    await p.call(d + ".enable")
                await p.until(READY)
                return p

            async def shut():
                with contextlib.suppress(aiohttp.ClientError, OSError):
                    return not await tab()
                return True

            async def full():
                return (await ask("/api/info"))[1].get("photos") == 24
            check("started in the tray, the phone is answered", await until(full) is not None)
            check("and there is no window", await shut())

            print("   -- who gets in")
            codes = [(await ask(p, key=k))[0].status for p in ("/", "/api/photos", "/t/1", "/o/1", "/z?ids=1") for k in (None, "wrong")]
            check("nothing without the key", set(codes) == {403}, codes)
            r, _ = await ask("/?k=" + KEY, key=None)
            c = r.headers.get("Set-Cookie", "")
            check("the link gives a cookie and a clean address", r.status == 302 and r.headers["Location"] == "/" and f"vrg_phone={KEY}" in c and "HttpOnly" in c and "SameSite=Strict" in c)
            r, b = await ask("/")
            check("the page comes without the key in it", r.status == 200 and KEY.encode() not in b and r.headers["Referrer-Policy"] == "no-referrer")
            r, b = await ask("/api/info", key=None, Authorization="Bearer " + KEY)
            check("the iPhone app's header opens too", r.status == 200 and b["photos"] == 24)
            check("the icon and the manifest are open", (await ask("/icon.png", key=None))[0].status == 200 and (await ask("/manifest.webmanifest", key=None))[0].status == 200)
            check("nothing but reading and /api/act", [(await ask("/api/photo/1", m))[0].status for m in ("PUT", "DELETE", "POST")] == [501, 501, 404])
            check("the API wants its own token", (await ask("/status", port=API))[0].status == 403 and (await ask("/status?token=" + KEY, port=API))[0].status == 403)
            mine = config()
            token = mine.get("api_token", "")
            check("which it made by itself, and changed nothing else", len(token) == 24 and {**db, "api_token": token} == mine)

            print("   -- what a phone may change")
            s, b = await act("fav", ids=[1], on=True)
            check("nothing while the switch is off", s == 403 and "off" in b["error"] and sql("SELECT favorite FROM photos WHERE id=1") == [(0,)])

            r, b = await ask("/latest/open?token=" + token, "POST", port=API)
            check("the API opens the newest photo", r.status == 202 and b == {"ok": True, "queued": "open"})
            p = await page()
            check("in a window made for it", await p.until("!viewer.closed()") is not None and await p.js("grid.rows.ids[viewer.index]") == 24)
            await p.js("viewer.close(); side('settings')")
            await p.until("document.querySelector('.scan svg')")
            await p.js("document.querySelector('.scan').scrollIntoView({block: 'center'})")
            await asyncio.sleep(.4)
            await p.picture("phone-settings")
            link = await p.js("document.querySelector('.scan .field').value")
            try:
                import cv2
                read = cv2.QRCodeDetector().detectAndDecode(cv2.imread(os.path.join(OUT, "phone-settings.png")))[0]
                check("the code on the screen is the link", read == link and link.endswith("/?k=" + KEY), "" if read == link else read)
            except ImportError:
                print("      no cv2: the code was not read")
            await p.js("document.querySelector('[data-k=api_enabled]').scrollIntoView({block: 'center'})")
            await asyncio.sleep(.2)
            await p.picture("phone-settings-2")

            async def flip(key, on):
                await p.js(f"document.querySelector('[data-k={key}]').scrollIntoView({{block: 'center'}})")
                await p.click(f"document.querySelector('[data-k={key}]')")
                return await p.until(f"document.querySelector('[data-k={key}]').classList.contains('on') === {json.dumps(on)}")
            await flip("phone_allow_changes", True)
            check("a click on the switch lets it", config()["phone_allow_changes"] is True and (await ask("/api/info"))[1]["edit"] is True)

            s, b = await act("fav", ids=[1, 2], on=True)
            check("favorites", s == 200 and b == {"ok": True, "on": True} and sql("SELECT id FROM photos WHERE favorite=1") == [(1,), (2,)])
            await act("rate", ids=[3], stars=9)
            check("stars, five at most", sql("SELECT rating FROM photos WHERE id=3") == [(5,)])
            s, b = await act("album_new", ids=[4, 5], name="  From the phone  ")
            album = b.get("album")
            check("a new album", s == 200 and b["name"] == "From the phone" and sql("SELECT photo_id FROM album_photos WHERE album_id=? ORDER BY 1", album) == [(4,), (5,)])
            check("the window says so", await p.until("[...document.querySelectorAll('.toast')].some(t => t.textContent.includes('From your phone: 2 photos added to From the phone'))") is not None)
            await act("album_add", ids=[6], album=album)
            await act("album_remove", ids=[4], album=album)
            check("photos in and out of it", sql("SELECT photo_id FROM album_photos WHERE album_id=? ORDER BY 1", album) == [(5,), (6,)])
            s, b = await act("album_add", ids=[6], album=999)
            check("an album that is gone", s == 409 and not b["ok"])
            s, b = await act("recycle", ids=[7, 8])
            check("to the bin", s == 200 and sorted(b["removed"]) == [7, 8] and len(os.listdir(BIN)) == 2 and len(os.listdir(PICS)) == 22 and sql("SELECT COUNT(*) FROM photos WHERE missing=1 AND deleted_at != ''") == [(2,)], f"{s} {b} {len(os.listdir(BIN))} {len(os.listdir(PICS))}")

            async def away():
                return (await ask("/t/7"))[0].status == 404 and (await ask("/api/info"))[1]["photos"] == 22
            check("and gone for the phone", await until(away) is not None)
            codes = []
            for body in ('{"do": "format_c"}', '{"do": "fav", "ids": ["1"]}', '{"do": "fav", "ids": [true]}', '{"do": "fav", "ids": [-1]}', json.dumps({"do": "fav", "ids": list(range(1, 600))}), "not json"):
                codes.append((await ask("/api/act", "POST", body=body, X_VRG="1"))[0].status)
            check("nonsense is refused", set(codes) == {400}, codes)
            fav = json.dumps({"do": "fav", "ids": [9], "on": True})
            codes = [(await ask("/api/act", "POST", body=fav))[0].status, (await ask("/api/act", "POST", body=fav, X_VRG="1", Origin="http://evil.example"))[0].status, (await ask("/api/act", "POST", None, body=fav, X_VRG="1"))[0].status]
            check("and so is another page, or no key", codes == [403] * 3 and sql("SELECT favorite FROM photos WHERE id=9") == [(0,)], codes)
            check("the phone's own page is not", (await ask("/api/act", "POST", body=fav, X_VRG="1", Origin=f"http://127.0.0.1:{PHONE}"))[0].status == 200)

            print("   -- the switches and the links")
            check("off", await flip("phone_enabled", False) is not None and not await answers(PHONE))
            check("and on again", await flip("phone_enabled", True) is not None and await until(lambda: answers(PHONE)) is not None)
            await p.js("[...document.querySelectorAll('.scan .btn')].find(b => b.textContent === 'New link').click()")
            await p.until("document.querySelector('dialog .btn.main')")
            await p.click("document.querySelector('dialog .btn.main')")
            await p.until(f"document.querySelector('.scan .field') && document.querySelector('.scan .field').value !== {json.dumps(link)}")
            new = config()["phone_token"]
            check("a new link locks the old one out", new != KEY and len(new) == 24 and (await ask("/api/info"))[0].status == 403 and (await ask("/api/info", key=new))[0].status == 200)
            with edit.OldApp():
                async def closed():
                    return not await answers(PHONE) and not await answers(API)
                check("both doors close for the old app", await until(closed) is not None)
            check("and open after it", await until(lambda: answers(PHONE)) is not None and await until(lambda: answers(API)) is not None)

            print("   -- the tray")
            errors = [e for e in p.errors if "favicon" not in e]
            check("no errors in the page", not errors, errors[:3] or "")
            await p.ws.send_json({"id": 0, "method": "Runtime.evaluate", "params": {"expression": "win.close()"}})
            check("closing the window leaves the app", await until(shut) and app.poll() is None and (await ask("/api/info", key=new))[0].status == 200)
            await asyncio.sleep(.5)
            place = json.load(open(os.path.join(LIB, "window-rust.json")))
            check("which remembers where it was", len(place) == 5 and place[2] >= 760 and place[4] is False, place)
            again = subprocess.run(args, env=env, timeout=20)
            p = await page()
            check("a second start brings a window, not a second app", again.returncode == 0 and app.poll() is None and await p.js("info.photos") == 22)
            await asyncio.sleep(.3)
            await p.ws.send_json({"id": 0, "method": "Runtime.evaluate", "params": {"expression": "win.close()"}})
            await until(shut)
            place2 = json.load(open(os.path.join(LIB, "window-rust.json")))
            check("in the same place", place2 == place, place2 if place2 != place else "")

            print("   -- a database that takes nothing")
            import sqlite3
            busy = sqlite3.connect(os.path.join(LIB, "vrgallery.db"), isolation_level=None)
            busy.execute("BEGIN IMMEDIATE")
            s, b = await act("recycle", key=new, ids=[12, 13])
            busy.execute("ROLLBACK")
            busy.close()

            async def noted():
                return sql("SELECT COUNT(*) FROM photos WHERE id IN (12,13) AND missing=1 AND deleted_at != ''") == [(2,)]
            check("photos recycled meanwhile are among the deleted ones as soon as it does", s == 200 and sorted(b["removed"]) == [12, 13] and await until(noted) is not None, f"{s} {b}")

            print("   -- guessing")
            old = [(await ask("/t/1"))[0].status for _ in range(40)]
            check("a phone with the old link is not guessing", set(old) == {403} and (await ask("/api/info", key=new))[0].status == 200)
            for i in range(31):
                r, _ = await ask(f"/?k=guess{i}", key=None)
            check("thirty wrong keys and an address waits", r.status == 429 and (await ask("/api/info", key=new))[0].status == 429)
    finally:
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(app.pid)], capture_output=True)
        for d in (profile, TOP):
            for _ in range(20):
                shutil.rmtree(d, ignore_errors=True)
                if not os.path.exists(d):
                    break
                await asyncio.sleep(.2)
    finish(t0)


async def answers(port):
    with contextlib.suppress(OSError):
        _, w = await asyncio.wait_for(asyncio.open_connection("127.0.0.1", port), 1)
        w.close()
        return True
    return False


if __name__ == "__main__":
    asyncio.run(main())
