"""Driving the real window over DevTools, for look.py and edit.py. Needs aiohttp."""
import asyncio
import base64
import contextlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import winreg

import aiohttp

import aside

sys.stdout.reconfigure(encoding="utf-8")
fails = []


def check(name, ok, extra=""):
    print(("ok    " if ok else "FAIL  ") + name + (f"   {extra}" if extra != "" else ""), flush=True)
    if not ok:
        fails.append(name)
    return ok


def finish(t0):
    print(f"{time.monotonic() - t0:.0f} s, " + (f"{len(fails)} failed" if fails else "all good"))
    sys.exit(1 if fails else 0)


class Page:
    def __init__(self, ws, out):
        self.ws, self.out, self.n, self.errors, self.app, self.gone = ws, out, 0, [], None, False

    async def call(self, method, **p):
        self.n += 1
        me = self.n
        await self.ws.send_json({"id": me, "method": method, "params": p})
        while True:
            d = json.loads((await self.ws.receive(timeout=30)).data)
            if d.get("method") == "Runtime.exceptionThrown":
                x = d["params"]["exceptionDetails"]
                self.errors.append((x.get("exception", {}).get("description") or f"{x.get('text', '?')} {x.get('exception', {}).get('value', '')}")[:300])
            if d.get("method") == "Log.entryAdded" and d["params"]["entry"]["level"] == "error":
                self.errors.append(d["params"]["entry"]["text"][:200] + " " + d["params"]["entry"].get("url", ""))
            if d.get("id") == me:
                return d.get("result", d)

    async def js(self, e):
        r = await self.call("Runtime.evaluate", expression=e, awaitPromise=True, returnByValue=True, userGesture=True)
        if "exceptionDetails" in r:
            self.errors.append("in the test: " + e[:80] + " -> " + r["exceptionDetails"].get("exception", {}).get("description", "?")[:300])
            return None
        return r["result"].get("value")

    async def until(self, e, s=10):
        """-> how many ms it took, or None"""
        t = time.monotonic()
        while time.monotonic() - t < s:
            if await self.js(f"(async () => !!(await ({e})))()"):
                return round((time.monotonic() - t) * 1000)
            await asyncio.sleep(.05)
        print(f"      waited {s} s in vain for: {e[:90]}", flush=True)
        return None

    async def key(self, k, ctrl=False, shift=False):
        code = {" ": "Space"}.get(k, k)
        vk = {"Delete": 46, "Enter": 13, "Escape": 27}.get(k, ord(k.upper()) if len(k) == 1 else 0)
        mods = 2 * ctrl + 8 * shift
        text = {"Enter": "\r"}.get(k, k if len(k) == 1 and not ctrl else "")
        await self.call("Input.dispatchKeyEvent", type="keyDown", key=k, code=code, modifiers=mods, windowsVirtualKeyCode=vk, text=text)
        await self.call("Input.dispatchKeyEvent", type="keyUp", key=k, code=code, modifiers=mods, windowsVirtualKeyCode=vk)

    async def mouse(self, kind, x, y, button="left", ctrl=False, shift=False):
        await self.call("Input.dispatchMouseEvent", type="mouse" + kind, x=x, y=y, button="none" if kind == "Moved" else button,
                        buttons=0 if kind == "Released" else 1, clickCount=0 if kind == "Moved" else 1, modifiers=2 * ctrl + 8 * shift)

    async def click(self, what, **k):
        """what: a JavaScript expression for an element, or a point"""
        x, y = what if isinstance(what, tuple) else await self.js(
            f"(() => {{ const r = ({what}).getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; }})()")
        await self.mouse("Moved", x, y, **{a: b for a, b in k.items() if a != "button"})
        await self.mouse("Pressed", x, y, **k)
        await self.mouse("Released", x, y, **k)

    async def picture(self, name):
        r = await self.call("Page.captureScreenshot", format="png")
        with open(os.path.join(self.out, name + ".png"), "wb") as f:
            f.write(base64.b64decode(r["data"]))


async def why(http, port, out):
    """What there is instead of the window, for a PC nobody can look at."""
    try:
        print("      DevTools:", (await (await http.get(f"http://127.0.0.1:{port}/json")).text())[:300])
    except (aiohttp.ClientError, OSError) as e:
        print("      DevTools:", e)
    look = "Get-CimInstance Win32_Process -Filter \"name='msedgewebview2.exe' or name='VRGallery.exe'\" | Where-Object { $_.CommandLine -notmatch '--type=' } | ForEach-Object { '      ' + $_.ProcessId + ' ' + $_.CommandLine.Substring(0, [Math]::Min(700, $_.CommandLine.Length)) }"
    print(subprocess.run(["powershell", "-NoProfile", "-Command", look], capture_output=True, text=True, errors="replace").stdout)
    for title, kind, shown in aside.windows():
        print("      window:", repr(title), kind, "shown" if shown else "hidden")
    if aside.NAME == "Default":
        with contextlib.suppress(Exception):
            from PIL import ImageGrab
            ImageGrab.grab().save(os.path.join(out, "instead.png"))


@contextlib.asynccontextmanager
async def window(exe, args, out, port):
    """The app, started and connected to; closed again whatever happens."""
    os.makedirs(out, exist_ok=True)
    # a browser profile of its own: the real app's view settings stay as they are
    profile = tempfile.mkdtemp(prefix="vrg-profile-")
    env = dict(os.environ, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=f"--remote-debugging-port={port}", WEBVIEW2_USER_DATA_FOLDER=profile)
    if os.environ.get("GITHUB_ACTIONS"):
        # everything runs as an administrator there, and WebView2 then takes this from nowhere but the PC's own policy
        with winreg.CreateKeyEx(winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments", 0, winreg.KEY_SET_VALUE) as k:
            winreg.SetValueEx(k, os.path.basename(exe), 0, winreg.REG_SZ, f"--remote-debugging-port={port}")
    app, t0 = aside.Popen([exe, *args], env=env), time.monotonic()
    try:
        async with aiohttp.ClientSession() as http:
            page = None
            while not page and time.monotonic() - t0 < 60:
                with contextlib.suppress(aiohttp.ClientError, OSError):
                    tabs = await (await http.get(f"http://127.0.0.1:{port}/json")).json()
                    tabs = [t for t in tabs if t["type"] == "page"]
                    if tabs:
                        page = Page(await http.ws_connect(tabs[0]["webSocketDebuggerUrl"], max_msg_size=0), out)
                await asyncio.sleep(.1)
            if not page:
                await why(http, port, out)
                sys.exit(f"FAIL  no window on port {port}; the app {'runs' if app.poll() is None else 'ended with ' + str(app.returncode)}")
            page.app = app
            for d in ("Runtime", "Log", "Page"):
                await page.call(d + ".enable")
            yield page
            errors = [e for e in page.errors if "favicon" not in e]
            check("no errors in the page", not errors, str(errors[:4]) if errors else "")
            if not page.gone:
                await page.ws.send_json({"id": 0, "method": "Runtime.evaluate", "params": {"expression": "win.close()"}})
            for _ in range(60):
                if app.poll() is not None:
                    break
                await asyncio.sleep(.1)
            check("closing the window ends the app", app.poll() is not None)
    finally:
        if app.poll() is None:
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(app.pid)], capture_output=True)
        for _ in range(20):         # the browser lets go of its files a little later
            shutil.rmtree(profile, ignore_errors=True)
            if not os.path.exists(profile):
                break
            await asyncio.sleep(.2)


SEEN = """(() => { const t = [...grid.live.values()].filter(t => { const r = t.getBoundingClientRect(); return r.bottom > 70 && r.top < innerHeight; });
  return t.length && t.every(t => t.img.classList.contains('in') || t.classList.contains('vid')); })()"""
READY = "typeof info === 'object' && info && info.status === 'ok' && grid.rows.ids.length > 0"
