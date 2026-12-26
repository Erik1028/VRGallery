"""Walk through the pages in the real window: python walk.py <vrgallery.exe> <library folder> <pictures folder>

Opens every page from the sidebar with real clicks, goes somewhere from each and back again.
Changes nothing (--no-index). Needs aiohttp.
"""
import asyncio
import os
import sys
import time

from page import READY, SEEN, check, finish, window

EXE, LIB, OUT = (os.path.abspath(a) for a in sys.argv[1:4])
PICS = "[...pages.el.querySelectorAll('img')].filter(i => { const r = i.getBoundingClientRect(); return r.bottom > 64 && r.top < innerHeight && r.width; }).every(i => i.complete && i.naturalWidth)"


async def main():
    t0 = time.monotonic()
    async with window(EXE, ["--data-dir", LIB, "--no-index"], OUT, 9346) as page:
        await page.until(READY)
        side = lambda name: f"[...document.querySelectorAll('nav button')].find(b => b.children[1].textContent === '{name}')"

        async def opens(name, kind, picture=None):
            await page.click(side(name))
            ok = await page.until(f"pages.now?.kind === '{kind}' && pages.el.children.length && !pages.el.querySelector('.none') && {PICS}")
            title = await page.js("document.getElementById('title').textContent + '|' + document.querySelector('nav button.on').children[1].textContent")
            wide = await page.js("pages.el.scrollWidth - pages.el.clientWidth")
            check(f"{name} opens, with its pictures", ok is not None and title == f"{name}|{name}" and wide <= 0, f"{title}, {await page.js('pages.el.scrollHeight')} px" + (f", {wide} px too wide" if wide > 0 else ""))
            if picture:
                await asyncio.sleep(.3)
                await page.picture(picture)

        await opens("Home", "home", "20-home")
        await page.js("pages.el.scrollTop = 1e6")
        await page.until(PICS)
        await asyncio.sleep(.3)
        await page.picture("21-home-end")

        await opens("Worlds", "worlds", "22-worlds")
        n = await page.js("pages.data.length")
        check("the sidebar counts them", await page.js("info.worlds") == n, str(n))
        first = await page.js("[pages.data[0].name, pages.data[0].count]")
        await page.click("pages.el.querySelector('.card')")
        check("a world opens its photos", await page.until(f"!pages.now && grid.rows.ids.length === {first[1]} && {SEEN}") is not None, f"{first}")
        check("with a way back", await page.js("!document.getElementById('back').hidden"))
        await page.key("Escape")
        check("Esc goes back to the worlds", await page.until("pages.now?.kind === 'worlds' && !pages.el.hidden") is not None)

        await opens("People", "people", "23-people")
        await page.js("document.getElementById('search').focus()")
        name = await page.js("pages.data[3].name")
        await page.call("Input.insertText", text=name)
        check("typing finds a person", await page.until(f"pages.el.querySelectorAll('.card').length < {await page.js('pages.data.length')}") is not None, name)
        await page.click("pages.el.querySelector('.card')")
        check("one person", await page.until(f"pages.now?.kind === 'person' && pages.el.querySelector('.who') && {PICS}") is not None)
        await asyncio.sleep(.3)
        await page.picture("24-person")
        await page.click("pages.el.querySelector('.who .btn')")
        check("all their photos", await page.until("!pages.now && grid.rows.ids.length > 0 && filter.person") is not None)
        await page.click("document.getElementById('back')")
        await page.until("pages.now?.kind === 'person'")
        await page.click("document.getElementById('back')")
        check("back, and back again, to the same search", await page.until(f"pages.now?.kind === 'people' && document.getElementById('search').value === '{name}' && pages.el.querySelectorAll('.card').length < 9") is not None)

        await opens("Avatars", "avatars")
        await opens("Moments", "moments", "25-moments")
        await page.click("pages.el.querySelector('.strip button:nth-child(2)')")
        check("a photo of a moment opens large, among the others", await page.until("!viewer.closed() && grid.rows.ids.length === filter.ids.length && viewer.id === grid.rows.ids[viewer.index]") is not None, await page.js("viewer.pos.textContent"))
        await page.key("Escape")
        await page.until("viewer.closed()")
        await page.key("Escape")
        await page.until("pages.now?.kind === 'moments'")
        await opens("Sessions", "sessions", "26-sessions")
        await opens("Statistics", "stats", "27-stats")
        await page.js("pages.el.scrollTop = 1e6")
        await asyncio.sleep(.2)
        await page.picture("28-stats-end")
        await page.js("pages.el.scrollTop = 0")
        await page.click("pages.el.querySelector('.sorts button:nth-child(2)')")
        check("one year of it", await page.until("pages.now.arg === info_year()".replace("info_year()", "pages.data.years[0]") + " && pages.data.photos < info.photos") is not None)

        await page.click(side("Clean up"))
        check("doubles, in groups", await page.until(f"filter.clean === 'doubles' && grid.rows.raw && grid.sections.length === grid.rows.groups.length && {SEEN}") is not None, f"{await page.js('grid.sections.length')} groups")
        await page.click("document.getElementById('best')")
        check("everything but the best is selected", await page.js("grid.sel.size === grid.rows.ids.length - grid.rows.groups.length && !grid.sel.has(grid.rows.ids[0])"), str(await page.js("grid.sel.size")))
        await asyncio.sleep(.2)
        await page.picture("29-cleanup")
        for k in ("bursts", "dark", "large"):
            await page.click(f"document.querySelector('#cleans [data-c={k}]')")
            check(k, await page.until(f"filter.clean === '{k}' && grid.rows.raw && grid.sel.size === 0 && document.querySelector('#cleans .on').dataset.c === '{k}'") is not None, f"{await page.js('grid.rows.ids.length')} photos")
        await page.js("document.getElementById('best').click()")
        check("select all of the large ones", await page.js("grid.sel.size === grid.rows.ids.length && document.getElementById('best').textContent === 'Select all'"))
        await opens("Settings", "settings", "30-settings")
        await page.click(side("Photos"))
        check("and home to the photos", await page.until(f"grid.rows.ids.length === info.photos && !grid.rows.raw && document.getElementById('back').hidden && {SEEN}") is not None)
        ms = await page.js("(async () => { const t = performance.now(); for (const k of ['home', 'worlds', 'people', 'moments', 'sessions', 'stats']) await pages.open(k); return Math.round((performance.now() - t) / 6); })()")
        check("a page takes a blink", ms < 150, f"{ms} ms on average")
    finish(t0)


asyncio.run(main())
