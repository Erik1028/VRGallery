"""Drive the real window and look at it: python look.py <vrgallery.exe> <copy of a library> <pictures folder>

Needs aiohttp. Uses the DevTools port, which only this script's environment switches on.
About half a minute. Use a COPY of a library folder (database, config.json, thumbs).
"""
import asyncio
import json
import os
import sys
import time

from page import READY, SEEN, check, finish, window

EXE, LIB, OUT = (os.path.abspath(a) for a in sys.argv[1:4])


def listing(d):
    return sorted((os.path.relpath(os.path.join(r, f), d), os.path.getsize(os.path.join(r, f)), os.path.getmtime(os.path.join(r, f)))
                  for r, _, fs in os.walk(d) for f in fs)


async def main():
    before, t0 = listing(LIB), time.monotonic()
    async with window(EXE, ["--data-dir", LIB, "--no-index"], OUT, 9344) as page:
        check("the library opens", await page.until(READY) is not None,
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
    check("the library's folder is exactly as it was", before == listing(LIB))
    finish(t0)


asyncio.run(main())
