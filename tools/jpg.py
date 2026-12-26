"""PNG to JPG here and with Pillow, on copies of real photos: python jpg.py <library folder> <vrg-cli.exe>"""
import io
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time

from PIL import Image, ImageChops, ImageStat

LIB, CLI = (os.path.abspath(a) for a in sys.argv[1:3])
db = sqlite3.connect(f"file:{os.path.join(LIB, 'vrgallery.db')}?mode=ro", uri=True)
rows = [p for p, in db.execute("SELECT path FROM photos WHERE missing=0 AND path LIKE '%.png' ORDER BY id") if os.path.exists(p)]
rows = rows[:: max(1, len(rows) // 12)][:12]
off = lambda a, b: (sum(x * x for x in ImageStat.Stat(ImageChops.difference(a, b)).rms) / 3) ** .5
tmp, bad, sums = tempfile.mkdtemp(prefix="vrg-jpg-"), 0, [0, 0, 0]
try:
    for i, src in enumerate(rows):
        png = shutil.copy2(src, os.path.join(tmp, f"{i}.png"))
        size, ms, path = subprocess.run([CLI, LIB, "jpg", png, "92"], capture_output=True, text=True, encoding="utf-8", check=True).stdout.strip().split(" ", 2)
        want = Image.open(png).convert("RGB")
        t, buf = time.monotonic(), io.BytesIO()
        want.save(buf, "JPEG", quality=92, optimize=True)
        took = (time.monotonic() - t) * 1000
        ours, theirs = Image.open(path).convert("RGB"), Image.open(io.BytesIO(buf.getvalue())).convert("RGB")
        a, b = off(want, ours), off(want, theirs)
        ok = ours.size == want.size and a < b * 1.25 + .3 and int(size) < len(buf.getvalue()) * 1.15 and abs(os.path.getmtime(path) - os.path.getmtime(png)) < .01 and os.path.exists(png)
        bad += not ok
        sums = [sums[0] + os.path.getsize(png), sums[1] + int(size), sums[2] + len(buf.getvalue())]
        print(("ok   " if ok else "FAIL ") + f"{want.size[0]}x{want.size[1]}  {os.path.getsize(png) / 1e6:5.1f} MB -> {int(size) / 1e6:.2f} (Pillow {len(buf.getvalue()) / 1e6:.2f})  error {a:.2f} (Pillow {b:.2f})  {ms} ms with reading (Pillow only writing {took:.0f})")
finally:
    shutil.rmtree(tmp, ignore_errors=True)
print(f"{sums[1] / sums[0]:.0%} of the PNGs, Pillow {sums[2] / sums[0]:.0%}; {bad} bad")
sys.exit(bool(bad))
