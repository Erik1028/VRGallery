"""Installs, updates, breaks and uninstalls in a throwaway folder: python setup.py <VRGallerySetup.exe> [<an older VRGallerySetup.exe>]

Shortcuts and Settings > Apps are left alone (--no-shortcuts --no-register), so the copy you use is not touched. With an
older installer (2.24.0, the last one in Python, or a later one) it also updates over that. Windows open on a desktop of their own.

--full also does one install the way a person gets it, with shortcuts and the line in Settings > Apps, and refuses where
VR Gallery is already installed or has a shortcut: for a PC of its own, as GitHub's are.
"""
import os
import shutil
import subprocess
import sys
import tempfile
import time
import winreg

import aside
from page import check, finish

ARGS = [a for a in sys.argv[1:] if a != "--full"]
SETUP, OLD = os.path.abspath(ARGS[0]), os.path.abspath(ARGS[1]) if len(ARGS) > 1 else None
KEY = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\VRGallery"
APP, UN = "VRGallery.exe", "Uninstall VR Gallery.exe"
QUIET = ["--quiet", "--no-shortcuts", "--no-register"]


def run(exe, *opts, most=90):
    p = aside.Popen([exe, *opts], env=dict(os.environ))
    t = time.monotonic()
    while p.poll() is None and time.monotonic() - t < most:
        time.sleep(.05)
    return p.poll()


def until(f, s=15):
    t = time.monotonic()
    while time.monotonic() - t < s:
        if f():
            return True
        time.sleep(.1)
    return False


def registered():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY) as k:
            return {n: winreg.QueryValueEx(k, n)[0] for n in ("DisplayName", "DisplayVersion", "UninstallString", "InstallLocation", "EstimatedSize")}
    except OSError:
        return None


def full(top):
    links = [os.path.join(os.environ["USERPROFILE"], "Desktop", "VR Gallery.lnk"), os.path.join(os.environ["APPDATA"], r"Microsoft\Windows\Start Menu\Programs", "VR Gallery.lnk")]
    if registered() or any(map(os.path.exists, links)):
        return check("--full is for a PC without VR Gallery", False)
    real = os.path.join(top, "Real one")
    check("full install: both shortcuts", run(SETUP, "--quiet", "--dir", real) == 0 and all(map(os.path.exists, links)))
    k = registered() or {}
    check("full install: Settings > Apps has it", k.get("DisplayName") == "VR Gallery" and k.get("EstimatedSize", 0) > 5000 and os.path.exists(k.get("UninstallString", "").strip('"')), k.get("DisplayVersion"))
    run(os.path.join(real, UN), "--quiet")
    check("full uninstall: folder, shortcuts and the line are gone", until(lambda: not os.path.exists(real) and not registered() and not any(map(os.path.exists, links))))


def main():
    t0 = time.monotonic()
    top = tempfile.mkdtemp(prefix="vrg-setup-")
    d, lib, profile = (os.path.join(top, x) for x in ("VRGallery", "library", "profile"))
    here = lambda *n: os.path.exists(os.path.join(d, *n))
    names = lambda: sorted(os.listdir(d))
    try:
        check("installs", run(SETUP, *QUIET, "--dir", d) == 0 and names() == [UN, APP], str(names()))
        with open(os.path.join(d, "mine.txt"), "w") as f:
            f.write("keep me")

        # an update while it runs: it is asked to close, and does so by itself
        app = aside.Popen([os.path.join(d, APP), "--data-dir", lib], env=dict(os.environ, WEBVIEW2_USER_DATA_FOLDER=profile))
        check("the installed app starts, and makes a library", until(lambda: os.path.exists(os.path.join(lib, "vrgallery.db")) and os.path.isdir(profile)))
        time.sleep(1.5)
        code = run(SETUP, *QUIET, "--dir", d, "--library", lib)
        check("updates over itself while it runs", code == 0 and names() == [UN, APP, "mine.txt"], str(names()))
        check("the app closed itself, nobody ended it", app.poll() == 0, str(app.poll()))

        # somebody holds the file: the update fails, and what was there stays
        size = os.path.getsize(os.path.join(d, APP))
        import ctypes
        k = ctypes.WinDLL("kernel32")
        k.CreateFileW.restype = ctypes.c_void_p
        h = k.CreateFileW(os.path.join(d, APP), 0x80000000, 1, None, 3, 0, None)
        code = run(SETUP, *QUIET, "--dir", d)
        k.CloseHandle(ctypes.c_void_p(h))
        check("a file in use makes the update fail", code == 1)
        check("and the version before is whole", names() == [UN, APP, "mine.txt"] and os.path.getsize(os.path.join(d, APP)) == size, str(names()))

        # not into a library
        for n in ("vrgallery.db", "vrchronicle.db"):
            x = os.path.join(top, "with " + n)
            os.makedirs(x)
            open(os.path.join(x, n), "w").close()
            check(f"a folder with {n} is refused", run(SETUP, *QUIET, "--dir", x) == 1 and os.listdir(x) == [n])

        run(os.path.join(d, UN), *QUIET)
        check("uninstalls what it installed, and keeps your file", until(lambda: names() == ["mine.txt"]), str(names()))

        if OLD:
            check("the older one in the same place", run(OLD, *QUIET, "--dir", d) == 0 and here(APP) and here("_internal", "base_library.zip") == (os.path.getsize(OLD) > 30e6))     # only the Python one has parts
            check("the update takes its place, parts and all", run(SETUP, *QUIET, "--dir", d) == 0 and names() == [UN, APP, "mine.txt"], str(names()))
            run(os.path.join(d, UN), *QUIET)
            until(lambda: names() == ["mine.txt"])
            # somebody else's folder of that name
            run(SETUP, *QUIET, "--dir", d)
            os.makedirs(os.path.join(d, "_internal"))
            run(SETUP, *QUIET, "--dir", d)
            check("a folder of that name that is not ours stays", here("_internal"))
        if "--full" in sys.argv:
            full(top)
    finally:
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(app.pid)], capture_output=True) if app.poll() is None else None
        for _ in range(30):
            shutil.rmtree(top, ignore_errors=True)
            if not os.path.exists(top):
                break
            time.sleep(.2)
        for n in os.listdir(tempfile.gettempdir()):
            if n.startswith("VRGallery-uninstall-") and n.endswith(".exe"):
                try:
                    os.remove(os.path.join(tempfile.gettempdir(), n))
                except OSError:
                    pass
    finish(t0)


main()
