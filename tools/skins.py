"""The looks beside the modern one, in the real window: python skins.py <vrgallery.exe> <library folder> <pictures folder> [cyber|win95]

Goes through the pages in each, checks what can be checked, and keeps pictures to look at.
The look is only put on in the page: the settings stay as they are (edit.py changes them). Needs aiohttp and Pillow.
"""
import asyncio
import json
import os
import sys
import time

from PIL import Image

from page import READY, SEEN, check, finish, window

EXE, LIB, OUT = (os.path.abspath(a) for a in sys.argv[1:4])
SKINS = sys.argv[4:] or ["cyber", "win95"]
PICS = "[...pages.el.querySelectorAll('img')].filter(i => { const r = i.getBoundingClientRect(); return r.bottom > 64 && r.top < innerHeight && r.width; }).every(i => i.complete && i.naturalWidth)"
# what sticks out of the window or of its own box
OUTSIDE = """[...document.querySelectorAll('header > *, #side *, #foot > *, #selbar > *, #bar > *, .win button')].filter(e => { const r = e.getBoundingClientRect(); return r.width && (r.right > innerWidth + 1 || r.left < -1 || r.bottom > innerHeight + 200); })
  .map(e => (e.id || e.className || e.tagName) + ' ' + Math.round(e.getBoundingClientRect().right)).slice(0, 5)"""


async def main():
    t0 = time.monotonic()
    async with window(EXE, ["--data-dir", LIB, "--no-index"], OUT, 9350 + (SKINS == ["win95"])) as page:
        await page.until(READY)
        for skin in SKINS:
            old = skin == "win95"

            async def picture(name):
                await asyncio.sleep(.25)
                await page.picture(f"{skin}-{name}")

            await page.js(f"info.skin = '{skin}'; skins.wear('{skin}'); ['--a', '--b', '--on'].forEach(k => document.documentElement.style.removeProperty(k)); document.documentElement.dataset.palette = ''; go({{}}, true)")
            check(f"{skin}: its style sheet is on, alone", await page.until("[...document.querySelectorAll('link[data-skin]')].filter(l => l.media === 'all').map(l => l.dataset.skin).join() === '%s' && getComputedStyle(document.documentElement).getPropertyValue('--bg').trim() === '%s'" % (skin, "#c0c0c0" if old else "#0b0a0c")) is not None)
            if old:
                check("its font is made", await page.until("[...document.fonts].filter(f => f.family.startsWith('W95') && f.status === 'loaded').length === 3") is not None, await page.js("[...document.fonts].map(f => f.family + ' ' + f.weight + ' ' + f.status).join()"))
                check("the icons are pixels", await page.js("document.querySelector('#i-photos rect') === null && document.querySelector('#i-photos path').getAttribute('fill') === '#000'"))
            else:
                check("the icons are lines", await page.js("!!document.querySelector('#i-photos rect')"))
            await page.js("grid.setSize(195); level('all')")
            await page.until(SEEN)
            await picture("1-photos")
            if old:
                im = Image.open(os.path.join(OUT, f"{skin}-1-photos.png")).convert("RGB")
                box = await page.js("(() => { const r = document.getElementById('total').getBoundingClientRect(); return [r.left + 5, r.top + 3, r.left + 150, r.bottom - 3].map(Math.round); })()")
                seen = {c for _, c in im.crop(box).getcolors(4096) or [(0, None)] * 99}
                check("the type is not smoothed", seen == {(0, 0, 0), (192, 192, 192)}, f"{len(seen)} colors in the status bar")
                await page.click("document.querySelector('#mbar button:nth-child(3)')")
                check("the menu bar opens a menu", await page.js("pop.shown && document.querySelectorAll('#menu button').length") == 7)
                await picture("2-menu")
                b = await page.js("(() => { const r = document.querySelector('#mbar button:nth-child(2)').getBoundingClientRect(); return [r.left + 5, r.top + 5]; })()")
                await page.mouse("Moved", *b)
                check("and the next one under the pointer", await page.until("document.querySelector('#mbar .on')?.textContent === 'Edit' && pop.shown", 2) is not None)
                await page.click("document.querySelector('#mbar button:nth-child(2)')")
                await asyncio.sleep(.1)
                check("a click on it again closes it", await page.js("!pop.shown && !document.querySelector('#mbar .on')"))
                await page.click("document.querySelector('.cap')")
                check("a branch of the tree closes", await page.js("document.getElementById('browse').getBoundingClientRect().height") == 0)
                await page.click("document.querySelector('.cap')")
            await page.js("level('days'); grid.scroll.scrollTop = 300")
            await page.until(SEEN)
            await page.js("(() => { const seen = [...grid.live.values()].filter(t => { const r = t.getBoundingClientRect(); return r.top > 140 && r.bottom < innerHeight - 90; }).map(t => t.index).sort((a, b) => a - b); for (const i of seen.slice(0, 3)) grid.toggle(i); })()")
            await page.until(SEEN)
            await page.until("!document.getElementById('selbar').hidden")
            t = await page.js("(() => { const r = [...grid.live.values()].find(t => { const r = t.getBoundingClientRect(); return r.top > 200 && r.top < 500 && r.left > 500; }).getBoundingClientRect(); return [r.left + 60, r.top + 50]; })()")
            await page.mouse("Moved", *t)
            await picture("3-days")
            tick = await page.js("(() => { const r = [...document.querySelectorAll('.tile.sel .c')].find(e => e.getBoundingClientRect().top > 140).getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom].map(Math.round); })()")
            box = Image.open(os.path.join(OUT, f"{skin}-3-days.png")).convert("L").crop(tick)
            check("a chosen photo has its tick", len({p // 86 for p in box.crop((3, 3, box.width - 3, box.height - 3)).getdata()}) > 1, f"{box.width} px")
            await page.js("act.menu(grid.selected(), 420, 180)")
            await page.until("pop.shown")
            await picture("4-context")
            await page.js("pop.close(); grid.clear()")
            stick = await page.js(OUTSIDE)
            check("nothing sticks out of the window", not stick, str(stick or ""))
            for n, kind in enumerate(["home", "worlds", "moments", "stats", "settings"]):
                await page.js(f"side('{kind}')")
                ok = await page.until(f"pages.now?.kind === '{kind}' && pages.el.children.length && !pages.el.querySelector('.none') && {PICS}")
                wide = await page.js("pages.el.scrollWidth - pages.el.clientWidth")
                cut = await page.js("[...pages.el.querySelectorAll('.btn, .seg button, h2 span, .tabs button')].filter(b => b.offsetParent && b.scrollWidth > b.clientWidth + 1).map(b => b.textContent).slice(0, 4)")
                await asyncio.sleep(.35)
                check(f"{kind}", ok is not None and wide <= 0 and not cut, f"{wide} px too wide, cut off: {cut}" if wide > 0 or cut else "")
                await picture(f"{5 + n}-{kind}")
            if old:
                await page.click("[...document.querySelectorAll('.tabs button')].find(b => b.textContent === 'Copies')")
                shown = await page.js("[...document.querySelectorAll('.leaf section')].filter(s => !s.hidden).map(s => s.querySelector('h2').textContent).join()")
                check("a tab shows its own settings", shown == "Backup,Headset", shown)
                every = await page.js("[...document.querySelectorAll('.leaf h2')].map(h => h.textContent).filter(t => !skins.TABS.some(([, l]) => l.includes(t))).join()")
                check("and every setting is on a tab", every == "", every)
                await picture("9b-tab")
            name = await page.js("(async () => (await invoke('page', { kind: 'people', arg: '' })).data[0].name)()")
            await page.js(f"side('people'); pages.go('person', {json.dumps(name)})")
            await page.until(f"pages.now?.kind === 'person' && pages.el.querySelector('.who') && {PICS}")
            check("the title is right once it has settled", await page.until("$('title').textContent === pages.title()", 2) is not None)
            await picture("10-person")
            await page.js("go({}, true)")
            await page.until(SEEN)
            i = await page.js("grid.rows.flags.findIndex((f, i) => i > 2 && !(f & 2))")
            await page.js(f"viewer.open({i})")
            await page.until("!viewer.closed() && viewer.full.style.visibility !== 'hidden' && viewer.full.naturalWidth > 0")
            check("a photo fits its place", await page.js("(() => { const s = viewer.stage.getBoundingClientRect(), p = viewer.full.getBoundingClientRect(), b = $('bar').getBoundingClientRect(), i = $('info').getBoundingClientRect(); return p.width > 300 && p.left >= s.left - 1 && p.right <= s.right + 3 && p.bottom <= s.bottom + 3 && s.right <= i.left + 4 && b.right <= innerWidth; })()"))
            await picture("11-photo")
            await page.js("void act.recycle([viewer.id])")
            await page.until("document.querySelector('dialog[open]')")
            await picture("12-question")
            await page.key("Escape")
            await page.until("!document.querySelector('dialog[open]')")
            await page.js("viewer.close(); job({ title: 'Backing up', part: .43, done: 880, of: 2044, left: 200 }); say('3 photos added to favorites.', { undo() {} })")
            await picture("13-job")
            await page.js("job(null); document.getElementById('toasts').replaceChildren()")
        await page.js("skins.wear('modern')")
        check("and back to modern", await page.js("!!document.querySelector('#i-photos rect') && document.getElementById('mbar').hidden && [...document.querySelectorAll('link[data-skin]')].every(l => l.media === 'not all')"))
    finish(t0)


asyncio.run(main())
