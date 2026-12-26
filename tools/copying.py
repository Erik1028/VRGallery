"""The backup, the iPod and the headset in the real window: python copying.py <vrgallery.exe> <pictures folder>

All of it in a temporary folder: the backup drive and the iPod are folders there, and the headset
is a little adb server of our own on another port. Needs aiohttp and Pillow.
"""
import asyncio
import contextlib
import hashlib
import json
import os
import shutil
import sqlite3
import struct
import subprocess
import sys
import time

from PIL import Image

import edit
from edit import EXE, LIB, LOGS, OUT, PICS, TOP, BIN, OldApp, sql
import python_app  # noqa: F401 -- vrgallery
from page import READY, check, finish, window

SAFE, IPOD = os.path.join(TOP, "Másolat"), os.path.join(TOP, "ipod")


def tree(top):
    out = {}
    for d, _, files in os.walk(top):
        for f in files:
            with open(os.path.join(d, f), "rb") as h:
                out[os.path.relpath(os.path.join(d, f), top).replace("\\", "/")] = hashlib.sha1(h.read()).hexdigest()
    return out


class Headset:
    """adb's side of a conversation: devices, LIST and RECV, as in the sources' SYNC.TXT."""
    state, slow, asked, broken = "device", 0, [], set()

    def __init__(self):
        self.files = {}

    def put(self, path, data, at):
        self.files[path] = (data, at)

    async def talk(self, r, w):
        with contextlib.suppress(asyncio.IncompleteReadError, ConnectionError):
            while True:
                what = (await r.readexactly(int(await r.readexactly(4), 16))).decode()
                self.asked.append(what)
                w.write(b"OKAY")
                if what == "host:devices-l":
                    text = f"1WMHH000X00000 {self.state} product:seacliff model:Quest_Pro device:seacliff transport_id:1\n".encode() if self.state else b""
                    w.write(b"%04x" % len(text) + text)
                    break
                if what == "sync:":
                    await self.sync(r, w)
                    break
        with contextlib.suppress(ConnectionError):
            await w.drain()
        w.close()

    async def sync(self, r, w):
        while True:
            kind, n = struct.unpack("<4sI", await r.readexactly(8))
            path = (await r.readexactly(n)).decode()
            self.asked.append(f"{kind.decode()} {path}")
            if kind == b"LIST":
                seen = {}
                for f, (data, at) in self.files.items():
                    if f.startswith(path + "/"):
                        name, _, more = f[len(path) + 1:].partition("/")
                        seen[name] = (0o040771, 4096, at) if more else (0o100660, len(data), at)
                for name, (mode, size, at) in [(".", (0o040771, 4096, 0)), ("..", (0o040771, 4096, 0)), *seen.items()]:
                    b = name.encode()
                    w.write(struct.pack("<4sIIII", b"DENT", mode, size, at, len(b)) + b)
                w.write(struct.pack("<4sIIII", b"DONE", 0, 0, 0, 0))
            elif kind == b"RECV":
                data = self.files[path][0]
                if path in self.broken:
                    data = data[:len(data) // 2]
                for i in range(0, len(data), 65536):
                    w.write(struct.pack("<4sI", b"DATA", len(data[i:i + 65536])) + data[i:i + 65536])
                    await w.drain()
                    await asyncio.sleep(self.slow)
                w.write(struct.pack("<4sI", b"DONE", 0))
            await w.drain()


async def main():
    os.makedirs(OUT, exist_ok=True)
    edit.library()
    t0 = time.monotonic()
    for d in (SAFE, os.path.join(IPOD, ".rockbox"), os.path.join(IPOD, "Photos", "Best")):
        os.makedirs(d)
    # 24 is a recording, 23 was thrown away, 22 has a namesake in another folder
    db = sqlite3.connect(os.path.join(LIB, "vrgallery.db"))
    names = dict(db.execute("SELECT id, filename FROM photos"))
    other = os.path.join(PICS, "more")
    os.makedirs(other)
    edit.png(os.path.join(other, names[22]), (1, 2, 3), (4, 5, 6))
    db.execute("UPDATE photos SET is_video=1 WHERE id=24")
    db.execute("UPDATE photos SET missing=1, deleted_at='2026-08-05T10:00:00' WHERE id=23")
    db.execute("UPDATE photos SET favorite=1 WHERE id=5")
    db.commit()
    db.close()
    os.remove(os.path.join(PICS, names[23]))
    before = tree(PICS)

    quest = Headset()
    server = await asyncio.start_server(quest.talk, "127.0.0.1", 0)
    os.environ["ANDROID_ADB_SERVER_PORT"] = str(server.sockets[0].getsockname()[1])

    async with window(EXE, ["--data-dir", LIB, "--bin", BIN, "--logs", LOGS, "--ipod", IPOD], OUT, 9349) as page:
        await page.until(READY)
        await page.until("info.photos === 24")
        await page.js("window.said = []; new MutationObserver(l => l.forEach(m => m.addedNodes.forEach(n => said.push(n.textContent)))).observe(document.getElementById('toasts'), { childList: true })")
        await page.js("window.jobs = []; window.__TAURI__.event.listen('job', e => jobs.push(e.payload)); 1")
        clear = lambda: page.js("document.getElementById('toasts').replaceChildren(); said.length = 0; jobs.length = 0")

        async def toast(text, s=15):
            ok = await page.until(f"said.some(t => t.includes({json.dumps(text)}))", s) is not None
            if not ok:
                print("      said instead:", await page.js("said"))
            return ok

        async def press(what):
            await page.js(f"({what}).scrollIntoView({{ block: 'center' }})")
            await page.click(what)

        button = lambda text: press(f"[...document.querySelectorAll('#page button')].find(b => b.textContent.trim() === {json.dumps(text)})")
        asked = lambda: page.js("document.querySelector('dialog')?.textContent || ''")

        async def yes(what):
            await page.until("document.querySelector('dialog')")
            text = await asked()
            await page.click("document.querySelector('dialog .main')")
            await page.until("!document.querySelector('dialog')")
            return what in text or print("      asked instead:", text)

        async def rest():
            return await page.until("document.getElementById('job').hidden && invoke('boot').then(b => b.job === null)", 20)

        print("   -- the backup")
        await page.js("pages.open('settings')")
        await page.until("[...document.querySelectorAll('#page h2')].some(h => h.textContent === 'Backup')")
        check("no folder, no button for it", await page.js("![...document.querySelectorAll('#page button')].some(b => b.textContent === 'Back up now')"))
        for bad, why in ((PICS, "among your photos"), (other, "among your photos"), (os.path.join(TOP, "none"), "Is the drive connected?")):
            await clear()
            await page.js(f"run('set', {{ key: 'backup_dir', value: {json.dumps(bad)} }})")
            check(f"not to {os.path.basename(bad)}", await toast(why))
        await page.js(f"run('set', {{ key: 'backup_dir', value: {json.dumps(SAFE)} }}).then(() => pages.fill())")
        await page.until("[...document.querySelectorAll('#page button')].some(b => b.textContent === 'Back up now')")
        check("it says there was none yet", await page.until("document.getElementById('page').textContent.includes('No backup there yet.')") is not None)
        await clear()
        await button("Back up now")
        ok = await page.until("document.querySelector('dialog')")
        await page.picture("backup-1-question")
        check("it asks first, with the numbers", ok is not None and tree(SAFE) == {} and await yes("Back up 24 photos?"))
        check("and says how it went", await toast("24 photos backed up."))
        await rest()
        have = tree(SAFE)
        shots = {k: v for k, v in have.items() if k.startswith("2026-")}
        check("every photo is there, the same", sorted(shots.values()) == sorted(before.values()) and {k[:8] for k in shots} == {"2026-08/"}, len(shots))
        check("namesakes both", sum("~" in k for k in shots) == 1)
        copy = [k for k in have if k.startswith("VR Gallery library/")]
        lib = sqlite3.connect(os.path.join(SAFE, copy[0]))
        check("and the library", lib.execute("SELECT id FROM photos WHERE favorite=1").fetchall() == [(5,)] and copy == [time.strftime("VR Gallery library/vrgallery-%Y-%m-%d.db")], copy)
        lib.close()
        check("progress was told", await page.js("jobs.some(j => j && j.of === 24) && jobs.at(-1) === null"))
        check("when it was is in the settings", await page.until("document.getElementById('page').textContent.includes('Last backup: ')") is not None)
        # one changed, one new, with every copy checked
        edit.png(os.path.join(PICS, names[1]), (9, 9, 9), (99, 9, 9))
        await press("document.querySelector('[data-k=backup_verify_hash]')")
        await page.until("document.querySelector('[data-k=backup_verify_hash]').getAttribute('aria-checked') === 'true'")
        await clear()
        await button("Back up now")
        check("then only what changed", await yes("Back up 1 photo?") and await toast("1 photo backed up."))
        await rest()
        now = tree(SAFE)
        month = "2026-08/" + names[1]
        check("beside the older one", now[month] == have[month] and now[month.replace(".png", " (2).png")] == tree(PICS)[names[1]] and len([k for k in now if k.startswith("2026-")]) == 25)
        await clear()
        await button("Back up now")
        check("then nothing", await yes("All photos are backed up") and await toast("The library is backed up."))
        await rest()
        # the folder of the Python app's own backup goes on; it goes by the sizes in the database
        size = os.path.getsize(os.path.join(PICS, names[1]))
        for _ in range(100):
            if sql("SELECT COUNT(*) FROM photos WHERE missing=0") == [(24,)] and sql("SELECT filesize FROM photos WHERE id=1") == [(size,)]:
                break
            await asyncio.sleep(.1)
        py = os.path.join(TOP, "py")
        os.makedirs(py)
        from vrgallery import backup as old
        db = sqlite3.connect(os.path.join(LIB, "vrgallery.db"))
        db.row_factory = sqlite3.Row
        todo, _, _ = old.plan(db.execute("SELECT id, path, day, filesize FROM photos WHERE missing=0").fetchall(), py)
        db.close()
        done = old.run(todo, py)
        p = await page.js(f"invoke('backup_plan', {{ to: {json.dumps(py)} }})")
        check("a backup the old app made is known", p["there"] == done[0] == 24 and p["count"] == 0, f"{p} {len(todo)} {done}")
        check("photos as they were", {k: v for k, v in tree(PICS).items() if k != names[1]} == {k: v for k, v in before.items() if k != names[1]})
        await page.js("[...document.querySelectorAll('#page h2')].find(h => h.textContent === 'Backup').scrollIntoView()")
        await page.picture("backup-2-settings")

        print("   -- the iPod")
        with open(os.path.join(IPOD, "Photos", "Best", names[3].replace(".png", ".jpg")), "wb") as f:
            f.write(b"mine")
        await page.js("go({})")
        await page.until("grid.rows.ids.length === 24 && viewer.closed()")
        await clear()
        await page.js("act.ipod([1, 2, 3, 4, 24], 200, 200)")
        check("photos go there, not recordings", await toast("3 photos sent to the iPod. 1 was there already. Eject it"))
        await rest()
        there = tree(IPOD)
        want = {f"Photos/VRChat 2026-08/{names[i].replace('.png', '.jpg')}" for i in (1, 2, 4)}
        check("into an album for the month", set(there) == want | {f"Photos/Best/{names[3].replace('.png', '.jpg')}"}, sorted(there))
        with Image.open(os.path.join(IPOD, *sorted(want)[1].split("/"))) as im:
            check("in the size of its screen", im.size == (320, 180) and im.format == "JPEG" and not im.info.get("progressive"), im.size)
            left, right = im.convert("RGB").getpixel((40, 90)), im.convert("RGB").getpixel((280, 90))
            check("the same picture", all(abs(a - b) < 8 for a, b in zip(left + right, (48, 120, 194, 213, 65, 90))), (left, right))
        await clear()
        await page.js("act.ipod([1, 2, 3], 200, 200)")
        check("the second time nothing", await toast("All 3 are on the iPod already.") and tree(IPOD) == there)
        await rest()
        await page.js("viewer.open(5)")
        await page.until("viewer.photo && !viewer.closed()")
        await page.click("document.getElementById('v-send')")
        check("it is in the menu of a photo", await page.until("[...document.querySelectorAll('#menu button')].some(b => b.textContent === 'Send to iPod')") is not None)
        await page.picture("ipod-menu")
        await page.js("pop.close(); viewer.close()")

        print("   -- the headset")
        look = lambda: page.js("act.headset(), 1")
        await clear()
        quest.state = ""
        await look()
        check("none connected", await toast("No headset found."))
        await clear()
        quest.state = "unauthorized"
        await look()
        check("one that does not let us in", await toast("allow USB debugging"))
        quest.state = "device"
        await clear()
        await look()
        check("one without photos", await toast("No VRChat photos on the Quest Pro."))
        base = "/sdcard/Pictures/VRChat"
        shot = lambda n, m=9: f"VRChat_2026-{m:02d}-10_20-{n:02d}-00.000_1920x1080.png"
        for i in range(6):
            f = os.path.join(TOP, "shot.png")
            edit.png(f, (i * 30, 10, 10), (10, i * 30, 200))
            with open(f, "rb") as h:
                data = h.read() + os.urandom(300_000)
            quest.put(f"{base}/2026-{9 + i % 2:02d}/{shot(i, 9 + i % 2)}" if i < 5 else f"{base}/{shot(i)}", data, 1_789_000_000 + i)
        quest.put(f"{base}/{names[2]}", b"x" * 10, 1)
        quest.put(f"{base}/{names[23]}", b"x" * 10, 1)
        quest.put(f"{base}/..\\..\\evil.png", b"x" * 10, 1)
        quest.put(f"{base}/notes.txt", b"x" * 10, 1)
        quest.broken = {f"{base}/2026-09/{shot(2)}"}
        await clear()
        await look()
        await page.until("document.querySelector('dialog')")
        text = await asked()
        await page.picture("headset-question")
        check("it counts the new ones", "Copy 6 photos from the Quest Pro?" in text and "2 photos on it were here before" in text and PICS in text, text)
        check("nothing was copied yet", not any(a.startswith("RECV") for a in quest.asked))
        await clear()
        await yes("")
        check("and copies them", await toast("5 photos copied from the headset, 1 could not be.") and await page.js("said.at(-1).includes('not all of it came over')"))
        await rest()
        got = {k: v for k, v in tree(PICS).items() if k not in before}
        want = {f"2026-{9 + i % 2:02d}/{shot(i, 9 + i % 2)}" for i in (0, 1, 3, 4)} | {f"2026-09/{shot(5)}"}
        check("whole, into a folder for the month", set(got) == want, sorted(set(got) ^ want))
        check("byte for byte", all(got[k] == hashlib.sha1(next(d for p, (d, _) in quest.files.items() if p.endswith(k.split("/")[1]))).hexdigest() for k in want & set(got)))
        check("with the time they were taken", os.path.getmtime(os.path.join(PICS, "2026-09", shot(5))) == 1_789_000_005)
        check("the library has them", await page.until("info.photos === 29", 15) is not None)
        for _ in range(100):
            if sql("SELECT COUNT(*) FROM photos WHERE missing=0") == [(29,)]:
                break
            await asyncio.sleep(.1)
        check("in the database too", sql("SELECT COUNT(*) FROM photos WHERE missing=0") == [(29,)])

        print("   -- ending it")
        quest.broken, quest.slow = set(), .4
        await clear()
        await look()
        await page.until("document.querySelector('dialog')")
        check("the one that failed is offered again", await yes("Copy 1 photo from the Quest Pro?"))
        await page.until("!document.getElementById('job').hidden && document.querySelector('#job p').textContent.includes('of 1')")
        await page.picture("job")
        await page.js(f"run('to_ipod', {{ ids: [5], drive: {json.dumps(IPOD)} }})")
        check("only one at a time", await toast("One copy at a time"))
        await page.click("document.querySelector('#job button')")
        check("Stop stops it", await toast("0 photos copied from the headset, then stopped."))
        await rest()
        check("and leaves nothing half done", not any(k.endswith(".part") for t in (PICS, SAFE, IPOD) for k in tree(t)) and len(tree(PICS)) == len(before) + 5)
        # the drive goes away
        shutil.rmtree(SAFE)
        await page.js("pages.open('settings')")
        await page.until("[...document.querySelectorAll('#page button')].some(b => b.textContent === 'Back up now')")
        await clear()
        await button("Back up now")
        check("a drive that is not there", await toast("Is the drive connected?") and not os.path.exists(SAFE))
        check("and nothing is asked then", await page.js("!document.querySelector('dialog')"))
        with OldApp():
            await page.until("invoke('settings').then(s => s.locked)")
            await clear()
            os.makedirs(SAFE)
            await page.js(f"act.backup({json.dumps(SAFE)}), 1")
            check("a backup works beside the old app", await yes("Back up 29 photos?") and await toast("29 photos backed up."))
            await rest()
    server.close()
    await asyncio.sleep(.2)
    for _ in range(20):
        shutil.rmtree(TOP, ignore_errors=True)
        if not os.path.exists(TOP):
            break
        await asyncio.sleep(.2)
    finish(t0)


if __name__ == "__main__":
    asyncio.run(main())
