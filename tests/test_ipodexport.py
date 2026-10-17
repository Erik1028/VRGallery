"""Photos onto an iPod running Encore OS (vrgallery/ipodexport.py)."""
import os

import pytest

pytest.importorskip("PIL")
from PIL import Image

from vrgallery import ipodexport


class Item:
    def __init__(self, path, taken_at):
        self.path, self.taken_at = path, taken_at


def _photo(tmp_path, name, size=(3840, 2160)):
    p = tmp_path / name
    Image.new("RGB", size, (40, 120, 200)).save(p)
    return str(p)


def test_a_photo_is_shrunk_to_the_ipods_screen_into_a_month_album(tmp_path):
    ipod = tmp_path / "ipod"
    ipod.mkdir()
    src = _photo(tmp_path, "VRChat_2026-10-12_21-05-00.000_3840x2160.png")
    copied, skipped, failed = ipodexport.send([Item(src, "2026-10-12T21:05:00")], str(ipod))
    assert (copied, skipped, failed) == (1, 0, 0)
    out = ipod / "Photos" / "VRChat 2026-10" / "VRChat_2026-10-12_21-05-00.000_3840x2160.jpg"
    with Image.open(out) as im:
        assert im.format == "JPEG"
        assert im.size == (320, 180), "not fitted to 320 x 240 with its aspect kept"
        assert not im.info.get("progressive"), "Encore OS wants a plain baseline JPEG"


def test_nothing_on_the_ipod_is_overwritten(tmp_path):
    ipod = tmp_path / "ipod"
    ipod.mkdir()
    src = _photo(tmp_path, "a.png", (800, 600))
    item = Item(src, "2026-09-01T10:00:00")
    ipodexport.send([item], str(ipod))
    dst = ipod / "Photos" / "VRChat 2026-09" / "a.jpg"
    os.utime(dst, (1, 1))
    assert ipodexport.send([item], str(ipod)) == (0, 1, 0)
    assert os.path.getmtime(dst) == 1


def test_the_folder_encore_os_already_reads_is_used(tmp_path):
    """Its own order: /Fotók before /Photos."""
    ipod = tmp_path / "ipod"
    (ipod / "Fotók").mkdir(parents=True)
    (ipod / "Photos").mkdir()
    assert ipodexport.photo_root(str(ipod)) == str(ipod / "Fotók")


def test_a_broken_file_is_counted_not_left_half_written(tmp_path):
    ipod = tmp_path / "ipod"
    ipod.mkdir()
    bad = tmp_path / "bad.png"
    bad.write_bytes(b"not an image")
    assert ipodexport.send([Item(str(bad), "2026-10-01")], str(ipod)) == (0, 0, 1)
    album = ipod / "Photos" / "VRChat 2026-10"
    assert not any(p.suffix == ".part" for p in album.iterdir())
