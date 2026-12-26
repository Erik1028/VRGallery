"""Drive the real window and look at it: python look.py <vrgallery.exe> <copy of a library> <pictures folder>

Needs aiohttp. Uses the DevTools port, which only this script's environment switches on.
About half a minute. Use a COPY of a library folder (database, config.json, thumbs).
"""
import asyncio
import base64
import json
import os
import subprocess
import sys
import time

import aiohttp

sys.stdout.reconfigure(encoding="utf-8")
EXE, LIB, OUT = (os.path.abspath(a) for a in sys.argv[1:4])
PORT = 9344
fails = []


def check(name, ok, extra=""):
    print(("ok    " if ok else "FAIL  ") + name + (f"   {extra}" if extra != "" else ""), flush=True)
    if not ok:
        fails.append(name)


def listing(d):
    return sorted((os.path.relpath(os.path.join(r, f), d), os.path.getsize(os.path.join(r, f)), os.path.getmtime(os.path.join(r, f)))
                  for r, _, fs in os.walk(d) for f in fs)


class Page:
    def __init__(self, ws):
        self.ws, self.n, self.errors = ws, 0, []

    async def call(self, method, **p):
        self.n += 1
        me = self.n
        await self.ws.send_json({"id": me, "method": method, "params": p})
        while True:
            d = json.loads((await self.ws.receive(timeout=30)).data)
            if d.get("method") == "Runtime.exceptionThrown":
                self.errors.append(d["params"]["exceptionDetails"].get("exception", {}).get("description", "?")[:300])
            if d.get("method") == "Log.entryAdded" and d["params"]["entry"]["level"] == "error":
                self.errors.append(d["params"]["entry"]["text"][:200] + " " + d["params"]["entry"].get("url", ""))
            if d.get("id") == me:
                return d.get("result", d)

    async def js(self, e):
        r = await self.call("Runtime.evaluate", expression=e, awaitPromise=True, returnByValue=True, userGesture=True)
        if "exceptionDetails" in r:
            self.errors.append("in the test: " + e[:60] + " -> " + r["exceptionDetails"].get("exception", {}).get("description", "?")[:300])
            return None
        return r["result"].get("value")

    async def until(self, e, s=10):
        t = time.monotonic()
        while time.monotonic() - t < s:
            if await self.js(e):
                return round((time.monotonic() - t) * 1000)
            await asyncio.sleep(.05)
        return None

    async def key(self, k):
        code = {" ": "Space"}.get(k, k)
        for kind in ("keyDown", "keyUp"):
            await self.call("Input.dispatchKeyEvent", type=kind, key=k, code=code)

    async def picture(self, name):
        r = await self.call("Page.captureScreenshot", format="png")
        with open(os.path.join(OUT, name + ".png"), "wb") as f:
            f.write(base64.b64decode(r["data"]))


SEEN = """(() => { const t = [...grid.live.values()].filter(t => { const r = t.getBoundingClientRect(); return r.bottom > 70 && r.top < innerHeight; });
  return t.length && t.every(t => t.img.classList.contains('in') || t.classList.contains('vid')); })()"""


async def main():
    os.makedirs(OUT, exist_ok=True)
    before = listing(LIB)
    env = dict(os.environ, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=f"--remote-debugging-port={PORT}")
    t0 = time.monotonic()
    app = subprocess.Popen([EXE, "--data-dir", LIB], env=env)
    try:
        async with aiohttp.ClientSession() as http:
            page = None
            while not page and time.monotonic() - t0 < 25:
                try:
                    tabs = await (await http.get(f"http://127.0.0.1:{PORT}/json")).json()
                    tabs = [t for t in tabs if t["type"] == "page"]
                    if tabs:
                        page = Page(await http.ws_connect(tabs[0]["webSocketDebuggerUrl"], max_msg_size=0))
                except (aiohttp.ClientError, OSError):
                    pass
                await asyncio.sleep(.1)
            if not page:
                sys.exit(f"FAIL  no window on port {PORT}; the app {'runs' if app.poll() is None else 'ended with ' + str(app.returncode)}")
            for d in ("Runtime", "Log", "Page"):
                await page.call(d + ".enable")
            check("the library opens", await page.until("typeof info === 'object' && info && info.status === 'ok' && grid.rows.ids.length > 0") is not None,
                  await page.js("typeof info === 'object' && info && (info.status + ', ' + info.photos + ' photos, ' + info.new + ' new, ready after ' + Math.round(window.readyAt || 0) + ' ms')"))
            await page.js("go({}); grid.setSize(195); level('all')")
            check("thumbnails fill the window", await page.until(SEEN) is not None)
            await page.picture("1-all")

            await page.js("grid.scroll.scrollTop = grid.total * .45")
            ms = await page.until(SEEN)
            check("after a jump to the middle too", ms is not None, f"{ms} ms")
            tiles = await page.js("document.querySelectorAll('.tile').length")
            check("only the tiles near the screen exist", tiles < 200, f"{tiles} for {await page.js('grid.rows.ids.length')} photos")
            top = await page.js("(() => { const i = grid.indexAt(grid.scroll.scrollTop); return grid.rows.ids[i]; })()")
            await page.js("grid.setSize(300)")
            check("resizing stays at the same photo", top == await page.js("(() => { const s = grid.scroll.scrollTop, i = grid.rows.ids.indexOf(%d), y = grid.place(i).y; return Math.abs(y - s) <= grid.step ? %d : grid.rows.ids[grid.indexAt(s)]; })()" % (top, top)))
            await page.js("grid.setSize(195); level('days'); grid.scroll.scrollTop = 0")
            await page.until(SEEN)
            await page.picture("2-days")
            overlap = await page.js("""(() => { let bad = 0; for (let s = 1; s < grid.sections.length; s++) if (grid.sections[s].y < grid.sections[s-1].end) bad++;
                const n = grid.sections.reduce((a, s) => a + s.n, 0); return bad + '/' + (n - grid.rows.ids.length); })()""")
            check("days follow each other and hold every photo", overlap == "0/0", overlap)

            await page.js("level('all'); grid.scroll.scrollTop = 0")
            await page.until(SEEN)
            shown = "viewer.full.style.visibility !== 'hidden' && viewer.full.complete && viewer.full.naturalWidth > 0"
            i = await page.js("grid.rows.flags.findIndex((f, i) => i > 2 && !(f & 2))")
            await page.js(f"grid.select({i}); viewer.open({i})")
            ms = await page.until(f"!viewer.closed() && viewer.index === {i} && {shown}")
            check("a photo opens sharp", ms is not None, f"{ms} ms, " + str(await page.js("viewer.full.naturalWidth + 'x' + viewer.full.naturalHeight")))
            await asyncio.sleep(.3)
            await page.picture("3-photo")
            await page.key("ArrowRight")
            ms = await page.until(f"viewer.index === {i + 1} && ({shown} || !!viewer.video)")
            check("the next one", ms is not None, f"{ms} ms")
            fit = await page.js("viewer.z / viewer.fit")
            await page.js("viewer.zoomAt(viewer.fit * 3, 400, 300)")
            check("zooms", round(fit, 2) == 1 and round(await page.js("viewer.z / viewer.fit"), 1) == 3.0)
            await page.key("Escape")
            check("Esc goes back to the grid, on that photo", await page.js(f"viewer.closed() && grid.at === {i + 1} && !!grid.live.get({i + 1})"))

            who = await page.js("(async () => { for (const id of grid.rows.ids.slice(0, 80)) { const p = await invoke('photo', { id }); if (p.world && p.players.length > 1) return [p.players[0], p.world]; } })()")
            if who:
                await page.js("go({ person: %s, label: %s })" % (json.dumps(who[0]), json.dumps(who[0])))
                await page.until("grid.rows.ids.length && grid.rows.ids.length < info.photos")
                n = await page.js("grid.rows.ids.length")
                check("a person's photos", 0 < n < await page.js("info.photos"), f"{n}")
                await page.js("go({}); $('search').value = %s; $('search').oninput({ target: $('search') })" % json.dumps(who[1][:12]))
                await asyncio.sleep(.5)
                await page.until(SEEN)
                check("searching for a world", 0 < await page.js("grid.rows.ids.length") < await page.js("info.photos"), await page.js("$('chips').textContent"))
                await page.picture("4-search")
            v = await page.js("(async () => { filter = {}; await load(false); return grid.rows.flags.findIndex(f => f & 2); })()")
            if v is not None and v >= 0:
                await page.js(f"viewer.open({v})")
                ms = await page.until("viewer.video && viewer.video.readyState >= 2 && viewer.video.currentTime > .2", 8)
                check("a video plays", ms is not None, f"{ms} ms")
                seek = await page.js("(async () => { const v = viewer.video, to = v.duration * .7; v.currentTime = to; await new Promise(r => { v.onseeked = r; setTimeout(r, 4000); }); return !v.seeking && Math.abs(v.currentTime - to) < 2; })()")
                check("and seeks", seek is True)
                await page.js("viewer.close()")
            errors = [e for e in page.errors if "favicon" not in e]
            check("no errors in the page", not errors, str(errors[:4]) if errors else "")
            await page.ws.send_json({"id": 0, "method": "Runtime.evaluate", "params": {"expression": "win.close()"}})
            for _ in range(60):
                if app.poll() is not None:
                    break
                await asyncio.sleep(.1)
            check("closing the window ends the app", app.poll() is not None)
    finally:
        if app.poll() is None:
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(app.pid)], capture_output=True)
    check("the library's folder is exactly as it was", before == listing(LIB))
    print(f"{time.monotonic() - t0:.0f} s, " + (f"{len(fails)} failed" if fails else "all good"))
    sys.exit(1 if fails else 0)


asyncio.run(main())
