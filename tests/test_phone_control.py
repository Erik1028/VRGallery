"""Changes asked for from the phone (Settings > Phone access, second box), done
by the window -- MainWindow.phone_act and the hand-off from the server thread.
The Recycle Bin itself is stubbed: a test must not put files in the real one."""
import os
import threading

import pytest

pytest.importorskip("PySide6")
from PySide6.QtWidgets import QApplication

from vrgallery import paths


@pytest.fixture(scope="module")
def app():
    return QApplication.instance() or QApplication([])


@pytest.fixture()
def win(app, tmp_path, monkeypatch):
    paths.set_appdir(str(tmp_path / "lib"))
    paths.ensure_dirs()
    from vrgallery.config import Config
    from vrgallery.db import Database
    from vrgallery.mainwindow import MainWindow
    cfg = Config()
    for k, v in (("onboarded", True), ("check_updates", False), ("api_enabled", False),
                 ("phone_enabled", False), ("phone_allow_changes", True)):
        cfg.set(k, v, save=False)
    db = Database()
    shots = tmp_path / "photos"
    shots.mkdir()
    rows = []
    for d in range(3):
        p = shots / f"VRChat_2026-11-0{d + 1}_10-00-00.000.png"
        p.write_bytes(b"png")
        rows.append({"path": str(p), "folder": str(shots), "filename": p.name,
                     "taken_at": f"2026-11-0{d + 1}T10:00:00", "day": f"2026-11-0{d + 1}",
                     "filesize": 3, "mtime": 1.0})
    db.upsert_photos(rows)
    w = MainWindow(app, cfg, db, auto_index=False)
    from vrgallery import winutil
    binned = []
    monkeypatch.setattr(winutil, "recycle", lambda ps: (binned.extend(ps), (list(ps), ""))[1])
    w.binned = binned
    yield w
    w._quitting = True
    w.close()
    app.processEvents()


def _ids(w):
    from vrgallery.db import PhotoFilter
    return [r["id"] for r in w.db.query_photos(PhotoFilter(sort_desc=False))]


def test_favorite_rate_and_albums(win):
    a, b, c = _ids(win)
    assert win.phone_act("fav", {"ids": [a, b], "on": True})["ok"]
    assert win.db.favorites_of([a, b, c]) == {a, b}
    assert win.phone_act("rate", {"ids": [c], "stars": 9})["ok"]
    assert win.db.photo(c)[0]["rating"] == 5, "clamped to five stars"
    out = win.phone_act("album_new", {"ids": [a, c], "name": "  From the phone  "})
    assert out["ok"] and out["name"] == "From the phone"
    assert [x for x, in win.db.albums_of(c)] == [out["album"]]
    assert win.phone_act("album_remove", {"ids": [c], "album": out["album"]})["ok"]
    assert win.db.albums_of(c) == []
    assert not win.phone_act("album_add", {"ids": [a], "album": 9999})["ok"], "a gone album"


def test_delete_is_the_recycle_bin_and_marks_only_what_went(win):
    a, b, _c = _ids(win)
    out = win.phone_act("recycle", {"ids": [a, b]})
    assert out["ok"] and sorted(out["removed"]) == sorted([a, b])
    assert len(win.binned) == 2, "the files went to the (stubbed) Recycle Bin"
    assert win.db.photo(a)[0]["missing"] == 1 and win.db.photo(a)[0]["deleted_at"]


def test_with_the_box_unticked_nothing_happens(win):
    a, _b, _c = _ids(win)
    win.cfg.set("phone_allow_changes", False, save=False)
    assert not win.phone_act("recycle", {"ids": [a]})["ok"]
    assert win.binned == [] and win.db.photo(a)[0]["missing"] == 0


def test_the_server_thread_waits_for_the_window(win, app):
    """phoneweb calls `act` on its own thread; the change runs on the GUI one."""
    a, _b, _c = _ids(win)
    act = win.phone._act
    got = {}
    t = threading.Thread(target=lambda: got.update(out=act("fav", {"ids": [a], "on": True})))
    t.start()
    for _ in range(200):
        app.processEvents()
        if not t.is_alive():
            break
        t.join(0.01)
    assert got.get("out", {}).get("ok") and win.db.favorites_of([a]) == {a}
