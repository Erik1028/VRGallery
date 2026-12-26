"""Send, save and show photos in the real window: python share.py <vrgallery.exe> <pictures folder>

Discord is a little server here, the frame's folder and the exports are in a throwaway library
(edit.py makes it), and the desktop is left alone. Needs aiohttp and Pillow.
"""
import asyncio
import ctypes
import hashlib
import io
import json
import os
import re
import shutil
import socket
import time

import aiohttp
from aiohttp import web
from PIL import Image

import edit
from edit import EXE, LIB, LOGS, OUT, PICS, TOP, BIN, sql
import python_app  # noqa: F401 -- vrgallery
from page import READY, check, finish, window

FRAME, EXPORTS = os.path.join(TOP, "frame"), os.path.join(LIB, "exports")
KEY = "k" * 24
got, answer = [], [200]


async def hook(r):
    m = await r.multipart()
    parts = {}
    async for p in m:
        parts[p.name] = (p.filename, p.headers.get("Content-Type"), bytes(await p.read()))
    got.append((r.path_qs, r.headers.get("User-Agent"), parts))
    return web.Response(status=answer[0], text="{}")


def config(**change):
    f = os.path.join(LIB, "config.json")
    with open(f, encoding="utf-8") as h:
        c = json.load(h)
    if change:
        c.update(change)
        with open(f, "w", encoding="utf-8") as h:
            json.dump(c, h)
    return c


def desktop():
    b = ctypes.create_unicode_buffer(600)
    ctypes.windll.user32.SystemParametersInfoW(0x73, 600, b, 0)
    return b.value


def digest():
    h = hashlib.sha1()
    for f in sorted(os.listdir(PICS)):
        if f.endswith(".png"):
            with open(os.path.join(PICS, f), "rb") as x:
                h.update(f.encode() + x.read())
    return h.hexdigest()


async def main():
    os.makedirs(OUT, exist_ok=True)
    edit.library()
    t0 = time.monotonic()
    import sqlite3
    db = sqlite3.connect(os.path.join(LIB, "vrgallery.db"))
    db.execute("UPDATE photos SET instance_type='public', world_name='*Cat* @everyone & <Dogs> 猫' WHERE id>=20")
    db.execute("UPDATE photos SET instance_type='friends' WHERE id=22")
    db.execute("UPDATE photos SET is_video=1 WHERE id=23")
    db.commit()
    db.close()
    app = web.Application(client_max_size=64 << 20)
    app.router.add_post("/api/webhooks/{x:.*}", hook)
    server = web.AppRunner(app)
    await server.setup()
    site = web.TCPSite(server, "127.0.0.1", 0)
    await site.start()
    url = f"http://127.0.0.1:{site._server.sockets[0].getsockname()[1]}/api/webhooks/1/SECRET"
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    config(api_enabled=True, api_port=port, api_token=KEY, close_to_tray=False)
    was, before, wallpaper = digest(), sql("SELECT * FROM photos ORDER BY id"), desktop()

    async with window(EXE, ["--data-dir", LIB, "--full", "--no-index", "--bin", BIN, "--logs", LOGS], OUT, 9348) as page:
        await page.until(READY)
        # every message since the last clear, also the ones that have gone again
        await page.js("window.said = []; new MutationObserver(l => l.forEach(m => m.addedNodes.forEach(n => said.push(n.textContent)))).observe(document.getElementById('toasts'), { childList: true })")
        clear = lambda: page.js("document.getElementById('toasts').replaceChildren(); said = []")

        async def toast(text):
            ms = await page.until(f"said.some(t => t.includes({json.dumps(text)}))", 8)
            if ms is None:
                print("      said instead:", await page.js("said"))
            return ms

        item = lambda text: page.click(f"[...document.querySelectorAll('#menu button')].find(b => b.textContent.includes({json.dumps(text)}))")

        async def show(i):
            await page.js(f"viewer.open(grid.rows.ids.indexOf({i}))")
            await page.until(f"viewer.photo && viewer.photo.id === {i} && !viewer.closed()")

        async def send(text):
            await clear()
            await page.click("document.getElementById('v-send')")
            await item(text)

        async def until(f, s=8):
            end = time.monotonic() + s
            while time.monotonic() < end:
                if f():
                    return True
                await asyncio.sleep(.05)
            return False

        async def settled(**c):
            config(**c)
            await page.until("invoke('settings').then(s => " + " && ".join(f"JSON.stringify({ {'webhook_url': 's.webhook', 'share_captioned': 's.share_captioned', 'slideshow_secs': 's.slideshow_secs'}[k]}) === {json.dumps(json.dumps(v))}" for k, v in c.items()) + ")")

        print("   -- Discord")
        await show(20)
        await send("Send to Discord")
        check("without a channel it says where to set one up", await toast("Set up your Discord channel") is not None and not got)
        await page.js("viewer.close(), side('settings')")
        await page.until("document.querySelector('[data-k=webhook_url]')")
        fill = lambda k, v: page.js(f"(() => {{ const i = document.querySelector('[data-k={k}]'); i.focus(); i.value = {json.dumps(v)}; i.dispatchEvent(new Event('change')); }})()")
        await clear()
        await fill("webhook_url", "discord.com/x")
        check("an address that is none is refused", await toast("starts with https://") is not None and not config().get("webhook_url"))
        await page.until("document.querySelector('[data-k=webhook_url]')?.value === ''")
        await fill("webhook_url", " https://127.0.0.1:9/api/webhooks/1/x ")
        check("the settings keep a real one", await until(lambda: config().get("webhook_url") == "https://127.0.0.1:9/api/webhooks/1/x"))
        check("and hide it", await page.js("document.querySelector('[data-k=webhook_url]').type") == "password")
        await settled(webhook_url=url)
        await page.click("[...document.querySelectorAll('nav button')].find(b => b.children[1].textContent === 'Photos')")
        await page.until("grid.rows.ids.length === 24")

        await show(20)
        await send("Send to Discord")
        check("a photo is sent", await toast("Sent to Discord.") is not None and len(got) == 1, len(got))
        path, agent, parts = got[-1]
        note, (name, kind, data) = json.loads(parts["payload_json"][2]), parts["files[0]"]
        src = sql("SELECT path FROM photos WHERE id=20")[0][0]
        check("the file as it is", name == os.path.basename(src) and kind == "image/png" and data == open(src, "rb").read(), f"{len(data)} bytes, {agent}")
        check("with the world and the time, calling nobody", note == {"content": "**\\*Cat\\* \\@everyone & \\<Dogs\\> 猫** · 2026-08-04 12:19", "allowed_mentions": {"parse": []}}, note["content"])
        await page.picture("40-viewer")
        await settled(share_captioned=True)
        await send("Send to Discord")
        await toast("Sent to Discord.")
        with Image.open(io.BytesIO(got[-1][2]["files[0]"][2])) as im:
            check("with a caption when that is on", len(got) == 2 and im.format == "JPEG" and im.size == (960, 540 + 96) and got[-1][2]["files[0]"][0].endswith(".jpg"), im.size)

        await show(22)
        await send("Send to Discord")
        await page.until("document.querySelector('dialog')")
        text = await page.js("document.querySelector('dialog').textContent")
        await page.picture("41-private")
        await page.key("Escape")
        await asyncio.sleep(.4)
        check("a photo from a Friends instance is asked about first", "Friends instance" in text and len(got) == 2, text)
        await show(20)
        for code, words in ((404, "does not know this webhook"), (413, "too large"), (429, "short break"), (500, "did not take it (500)")):
            answer[0] = code
            await send("Send to Discord")
            said = await toast(words)
            check(f"{code} is explained", said is not None and "SECRET" not in str(await page.js("said")))
        answer[0] = 200

        print("   -- pictures to keep")
        n = lambda end: sorted(f for f in os.listdir(EXPORTS) if f.endswith(end)) if os.path.isdir(EXPORTS) else []
        await send("Save with a caption")
        check("a captioned copy", await toast("Saved with its caption.") is not None and n(".jpg") == ["_Cat_ @everyone & _Dogs_ 猫 2026-08-04_12-19-00 card.jpg"], n(".jpg"))
        await send("Save with a caption")
        await toast("Saved with its caption.")
        check("a second one does not replace it", len(n("card (2).jpg")) == 1)
        from vrgallery import export
        export.captioned_card(src, "*Cat*", "2026-08-04T12:19:00", ["Sable", "Willow"], os.path.join(TOP, "old.jpg"))
        with Image.open(os.path.join(TOP, "old.jpg")) as a, Image.open(os.path.join(EXPORTS, n("card.jpg")[0])) as b:
            check("the size the Python app makes", a.size == b.size, b.size)
            old, new = a.convert("RGB").crop((0, 0, 960, 530)), b.convert("RGB").crop((0, 0, 960, 530))
            from PIL import ImageChops, ImageStat
            off = max(ImageStat.Stat(ImageChops.difference(old, new)).mean)
            check("and the same photo in it", off < 1.5, f"{off:.2f} of 255")
        await send("Put it on the desktop")
        await toast("on your desktop")
        with Image.open(os.path.join(LIB, "wallpaper.jpg")) as im:
            check("a picture for the desktop, which a test leaves alone", im.size == (960, 540) and desktop() == wallpaper)

        await page.js("viewer.close(); grid.clear(); grid.sel = new Set([1, 2, 3, 23]); grid.picked()")
        await page.js("act.menu(grid.selected(), 300, 200)")
        await page.until("pop.shown")
        await page.picture("42-menu")
        await clear()
        await item("Make a contact sheet")
        await toast("Contact sheet saved, with 3 of the 4")
        with Image.open(os.path.join(EXPORTS, n("sheet.jpg")[0])) as im:
            check("a contact sheet, without the recording", im.size[0] > 1000 and im.size[1] < 700, f"{im.size}, {n('sheet.jpg')[0]}")
        await page.js("side('moments')")
        await page.until("document.querySelector('#page article')")
        await clear()
        await page.click("[...document.querySelectorAll('#page article button')].find(b => b.textContent === 'Contact sheet')")
        check("one of a moment", await toast("Contact sheet saved") is not None and len(n("sheet.jpg")) == 2, n("sheet.jpg"))
        await page.js("side('stats')")
        await page.until("[...document.querySelectorAll('#page .btn')].some(b => b.textContent === '2026 in one picture')")
        await page.picture("43-stats")
        await clear()
        await page.click("[...document.querySelectorAll('#page .btn')].find(b => b.textContent === '2026 in one picture')")
        check("a year in one picture", await toast("Your 2026 is saved.") is not None and os.path.exists(os.path.join(EXPORTS, "VR Gallery 2026.jpg")))

        print("   -- the frame")
        await page.click("[...document.querySelectorAll('nav button')].find(b => b.children[1].textContent === 'Photos')")
        await page.until("grid.rows.ids.length === 24")
        await show(20)
        await send("Send to the frame")
        check("without a folder it says so", await toast("Choose a folder for the frame") is not None)
        await page.js(f"invoke('set', {{ key: 'frame_dir', value: {json.dumps(FRAME)} }})")
        await page.js("viewer.close(), side('settings')")
        await page.until("document.querySelector('[data-k=frame_publish_cmd]')")
        await fill("frame_publish_cmd", "copy frame.jpg online.jpg && copy frame.json online.json")
        await until(lambda: config().get("frame_publish_cmd"))
        await page.until("document.querySelector('[data-k=frame_publish_cmd]')?.value.startsWith('copy')")
        await page.js("[...document.querySelectorAll('#page h2')].find(h => h.textContent === 'Discord').scrollIntoView()")
        await page.picture("44-settings")
        await page.click("[...document.querySelectorAll('nav button')].find(b => b.children[1].textContent === 'Photos')")
        await page.until("grid.rows.ids.length === 24")
        await show(20)
        await send("Send to the frame")
        await page.until("document.querySelector('dialog')")
        check("it asks first", "Everyone who visits the world" in await page.js("document.querySelector('dialog').textContent") and not os.path.exists(FRAME))
        await page.key("Enter")
        check("the picture is there and the command has run", await toast("The frame has its new picture.") is not None and sorted(os.listdir(FRAME)) == ["frame.jpg", "frame.json", "online.jpg", "online.json"], os.listdir(FRAME))
        with open(os.path.join(FRAME, "frame.json"), encoding="utf-8") as f:
            about = json.load(f)
        check("with what the world's script reads", about["world"].endswith("猫") and about["people"] == ["Sable", "Willow"] and about["taken_at"].startswith("2026-08-04T12:19") and about["source"] == os.path.basename(src) and set(about) == {"world", "taken_at", "people", "published_at", "source"})

        print("   -- XMP files")
        side = lambda i: os.path.splitext(sql("SELECT path FROM photos WHERE id=?", i)[0][0])[0] + ".xmp"
        with open(side(2), "w", encoding="utf-8") as f:
            f.write('<x:xmpmeta x:xmptk="Adobe XMP Core 5.6">my crop</x:xmpmeta>')
        await page.js("viewer.close(); act.xmp([1, 2, 20]), 1")
        await page.until("document.querySelector('dialog')")
        text = await page.js("document.querySelector('dialog').textContent")
        check("it says what it will do", "beside 3 photos" in text and "1 already has one from another program" in text and not os.path.exists(side(1)), text)
        await page.key("Enter")
        check("they are written", await toast("3 XMP files written.") is not None and all(os.path.exists(side(i)) for i in (1, 2, 20)))
        baks = [f for f in os.listdir(PICS) if ".xmp.bak-" in f]
        check("the other program's is kept", len(baks) == 1 and "my crop" in open(os.path.join(PICS, baks[0]), encoding="utf-8").read(), baks)
        ours = open(side(20), encoding="utf-8").read()
        copy = os.path.join(TOP, "same.png")
        shutil.copy(src, copy)
        export.xmp_sidecar(copy, "*Cat* @everyone & <Dogs> 猫", "2026-08-04T12:19:00.000", ["Sable", "Willow"], "", "public")
        theirs = open(os.path.join(TOP, "same.xmp"), encoding="utf-8").read()
        plain = lambda s: re.sub(r'x:xmptk="[^"]*"', "", s).split()
        check("the words the Python app writes", plain(ours) == plain(theirs))

        print("   -- slideshow")
        await settled(slideshow_secs=2)
        await page.js("grid.clear(); document.getElementById('scroll').focus()")
        order = await page.js("grid.rows.ids")
        still = [i for i in order if i != 23]
        await page.js("grid.at = 0")
        await page.click("document.getElementById('play')")
        now = "show.on && show.photos[show.at].id"
        check("it starts, without the recording", await page.until("show.on && document.querySelector('#show img.in')") is not None and await page.js("show.photos.map(p => p.id)") == still)
        await page.until("document.querySelector('#show p').textContent")
        await asyncio.sleep(.5)
        await page.picture("45-slideshow")
        check("with the world and the day", "猫" in await page.js("document.querySelector('#show p').textContent"), await page.js("document.querySelector('#show p').textContent"))
        ms = await page.until(f"{now} === {still[1]}", 5)
        check("and goes on by itself", ms is not None, f"{ms} ms")
        await page.key(" ")
        await asyncio.sleep(2.6)
        check("Space stops it there", await page.js(now) == still[1] and await page.js("document.querySelector('#show em').textContent") == "Paused")
        await page.key("ArrowRight")
        await page.until(f"{now} === {still[2]}")
        await page.key("ArrowLeft")
        await page.key("ArrowLeft")
        await page.key("ArrowLeft")
        check("the arrows turn it, round the ends too", await page.until(f"{now} === {still[-1]}") is not None)
        await page.key("Escape")
        check("Esc ends it", await page.until("!show.on && document.getElementById('show').hidden && !document.fullscreenElement") is not None and await page.js("viewer.closed()"))
        await show(still[4])
        await page.click("document.getElementById('v-play')")
        await page.until(f"{now} === {still[4]}")
        await page.key("ArrowRight")
        await page.until(f"{now} === {still[5]}")
        await page.key("Escape")
        check("from a large photo, and back to the one it got to", await page.until(f"!show.on && !viewer.closed() && viewer.id === {still[5]}") is not None)

        await page.js("viewer.close()")
        await asyncio.sleep(5.2)                 # by now the page has forgotten the last click
        small = await page.js("[innerWidth, innerHeight]")
        await page.call("Runtime.evaluate", expression="called('slides'), 1", userGesture=False)
        check("from the tray it fills the screen too", await page.until("show.on && innerWidth === screen.width && innerHeight === screen.height") is not None, await page.js("[innerWidth, innerHeight, screen.width, screen.height]"))
        await page.key("Escape")
        check("and lets go of it", await page.until(f"!show.on && innerWidth === {small[0]} && innerHeight === {small[1]}") is not None, small)

        print("   -- a key on a stream dock")
        async with aiohttp.ClientSession() as http:
            async def press(what):
                async with http.post(f"http://127.0.0.1:{port}/latest/{what}?token={KEY}") as r:
                    return r.status
            had = len(got)
            check("the newest goes to Discord", await press("discord") == 202 and await until(lambda: len(got) == had + 1), len(got) - had)
            db = sqlite3.connect(os.path.join(LIB, "vrgallery.db"))
            db.execute("UPDATE photos SET instance_type='invite' WHERE id=24")
            db.commit()
            db.close()
            await page.until("invoke('photo', { id: 24 }).then(p => p.instance === 'invite')")
            check("one from an Invite instance is asked about in the window", await press("discord") == 202 and await page.until("document.querySelector('dialog')?.textContent.includes('Invite instance')") is not None and len(got) == had + 1)
            await page.key("Enter")
            check("and goes after a yes", await until(lambda: len(got) == had + 2))
            await settled(webhook_url="")
            check("without a channel it says so", await press("discord") == 409)
        # number 23 only says it is a recording: there is no picture of it
        page.errors = [e for e in page.errors if "/t/23?" not in e]

    after = [tuple(r) for r in sql("SELECT * FROM photos ORDER BY id")]
    row = lambda l: [r for r in l if r[0] != 24]
    check("the photos and the library are as they were", digest() == was and row(after) == row(before))
    left = [f for d in (LIB, EXPORTS, FRAME, PICS) for f in os.listdir(d) if f.endswith((".part", ".tmp"))]
    check("nothing half written is left", not left, left)
    for f in n(".jpg"):
        shutil.copy(os.path.join(EXPORTS, f), os.path.join(OUT, "export-" + f))
    await server.cleanup()
    shutil.rmtree(TOP, ignore_errors=True)
    finish(t0)


if __name__ == "__main__":
    asyncio.run(main())
