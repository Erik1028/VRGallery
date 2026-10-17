"""Photos onto an iPod running Encore OS, Erik's own OS for the iPod Video 5G.

Encore OS (firmware/hal_ipod5g.c) reads its photos from the first of these
folders that exists at the root of the iPod's disk: /Fotók, /Fotok, /Photos,
/Pictures, /Képek. Every subfolder is an album; JPEG and PNG are understood
(stb_image). The screen is 320 x 240, so a 3840 x 2160 VRChat screenshot is
24 MB of pixels the iPod would decode only to throw almost all of it away.

So each photo is shrunk to fit 320 x 240 (aspect kept: 320 x 180 for 16:9),
saved as a plain baseline JPEG, and copied into an album per month --
"VRChat 2026-10" -- under that folder. Nothing on the iPod is ever
overwritten: a photo already there is skipped, so sending the same ones again
only adds what is missing.
"""
import ctypes
import os
import string

from PIL import Image, ImageOps

SCREEN = (320, 240)
QUALITY = 90
ROOTS = ("Fotók", "Fotok", "Photos", "Pictures", "Képek")   # Encore OS's order
NEW_ROOT = "Photos"


def find_ipods():
    """Drives that look like an iPod in disk mode: a .rockbox folder (Encore OS
    boots through Rockbox's bootloader) or iPod_Control. Never the system drive."""
    found = []
    try:
        mask = ctypes.windll.kernel32.GetLogicalDrives()
    except Exception:
        return found
    system = (os.environ.get("SystemDrive") or "C:").rstrip("\\").upper()
    for i, letter in enumerate(string.ascii_uppercase):
        if not mask & (1 << i) or (letter + ":") == system:
            continue
        root = letter + ":\\"
        try:
            if os.path.isdir(os.path.join(root, ".rockbox")) or \
                    os.path.isdir(os.path.join(root, "iPod_Control")):
                found.append(root)
        except OSError:
            continue
    return found


def photo_root(drive):
    """The folder Encore OS will read -- the existing one it would pick, or
    /Photos when there is none yet."""
    for name in ROOTS:
        p = os.path.join(drive, name)
        if os.path.isdir(p):
            return p
    return os.path.join(drive, NEW_ROOT)


def album_for(taken_at):
    """'2026-10-12T21:05:00' -> 'VRChat 2026-10'."""
    return "VRChat " + taken_at[:7] if taken_at and len(taken_at) >= 7 else "VRChat"


def shrink(src, dst):
    """One photo, fitted inside the iPod's screen, as a baseline JPEG."""
    with Image.open(src) as im:
        im = ImageOps.exif_transpose(im)
        im = im.convert("RGB")
        im.thumbnail(SCREEN, Image.LANCZOS)
        tmp = dst + ".part"
        im.save(tmp, "JPEG", quality=QUALITY, progressive=False, optimize=True)
    os.replace(tmp, dst)


def send(items, drive, progress=None):
    """Shrink and copy `items` (objects with .path and .taken_at) onto `drive`.
    -> (copied, already_there, failed)."""
    root = photo_root(drive)
    copied = skipped = failed = 0
    for n, it in enumerate(items, 1):
        folder = os.path.join(root, album_for(getattr(it, "taken_at", "") or ""))
        name = os.path.splitext(os.path.basename(it.path))[0] + ".jpg"
        dst = os.path.join(folder, name)
        try:
            if os.path.exists(dst):
                skipped += 1
            else:
                os.makedirs(folder, exist_ok=True)
                shrink(it.path, dst)
                copied += 1
        except Exception:
            failed += 1
            try:
                if os.path.exists(dst + ".part"):
                    os.remove(dst + ".part")
            except OSError:
                pass
        if progress is not None:
            progress(n, len(items))
    return copied, skipped, failed
