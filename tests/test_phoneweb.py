"""The phone's web gallery (vrgallery/phoneweb.py): who gets in, what it serves,
and that it serves nothing it should not."""
import http.client
import json
import os

import pytest

pytest.importorskip("PIL")
from PIL import Image

from vrgallery import paths, phoneweb


@pytest.fixture()
def lib(tmp_path):
    paths.set_appdir(str(tmp_path / "lib"))
    paths.ensure_dirs()
    from vrgallery.db import Database
    db = Database()
    shots = tmp_path / "photos"
    shots.mkdir()
    rows = []
    for i, size in enumerate([(3840, 2160), (1920, 1080), (800, 600)]):
        p = shots / f"VRChat_2026-11-0{i + 1}_20-00-00.000.png"
        Image.new("RGB", size, (40 * i, 90, 160)).save(p)
        rows.append({"path": str(p), "folder": str(shots), "filename": p.name,
                     "taken_at": f"2026-11-0{i + 1}T20:00:00", "day": f"2026-11-0{i + 1}",
                     "filesize": p.stat().st_size, "mtime": p.stat().st_mtime})
    db.upsert_photos(rows)
    ids = [r["id"] for r in db.query_photos(__import__("vrgallery.db", fromlist=["PhotoFilter"]).PhotoFilter(sort_desc=False))]
    with db._lock:
        db._conn.execute("UPDATE photos SET width=3840, height=2160, world_id='wrld_a', "
                         "world_name='<img src=x onerror=alert(1)>' WHERE id=?", (ids[0],))
        db._conn.commit()
    db.set_favorite([ids[1]], True)
    srv = phoneweb.PhoneServer(db, lambda: {"name": "VR Gallery", "cyber": True, "c_bg": "#000"})
    assert srv.start(0, "s3cret-key", host="127.0.0.1")
    yield srv, db, ids
    srv.stop()
    db.close()


def _get(srv, path, cookie=None, headers=None, method="GET"):
    c = http.client.HTTPConnection("127.0.0.1", srv.port, timeout=10)
    h = dict(headers or {})
    if cookie:
        h["Cookie"] = f"{phoneweb.COOKIE}={cookie}"
    c.request(method, path, headers=h)
    r = c.getresponse()
    body = r.read()
    c.close()
    return r, body


def test_without_the_key_nothing_is_served(lib):
    srv, _db, ids = lib
    for path in ("/", "/api/photos", f"/t/{ids[0]}", f"/o/{ids[0]}"):
        r, _ = _get(srv, path)
        assert r.status == 403, path
    r, _ = _get(srv, "/api/photos", cookie="wrong")
    assert r.status == 403
    r, _ = _get(srv, "/?k=wrong")
    assert r.status == 403


def test_the_qr_link_sets_a_cookie_and_cleans_the_address(lib):
    srv, _db, _ids = lib
    r, _ = _get(srv, "/?k=s3cret-key")
    assert r.status == 302 and r.getheader("Location") == "/"
    sc = r.getheader("Set-Cookie")
    assert f"{phoneweb.COOKIE}=s3cret-key" in sc and "HttpOnly" in sc and "SameSite=Strict" in sc
    r, body = _get(srv, "/", cookie="s3cret-key")
    assert r.status == 200 and b"<html" in body
    assert b"s3cret-key" not in body, "the key must not be written into the page"
    assert r.getheader("Referrer-Policy") == "no-referrer"


def test_the_page_never_builds_html_from_names():
    """World and player names come from VRChat's logs: text only."""
    html = phoneweb.page_html({"name": "VR Gallery"})
    assert "innerHTML" not in html and "insertAdjacentHTML" not in html


def test_photos_favorites_and_worlds_are_listed(lib):
    srv, _db, ids = lib
    _r, body = _get(srv, "/api/photos?f=all", cookie="s3cret-key")
    page = json.loads(body)
    assert page["total"] == 3 and [it["id"] for it in page["items"]] == ids[::-1]
    _r, body = _get(srv, "/api/photos?f=fav", cookie="s3cret-key")
    assert [it["id"] for it in json.loads(body)["items"]] == [ids[1]]
    _r, body = _get(srv, "/api/worlds", cookie="s3cret-key")
    worlds = json.loads(body)
    assert worlds[0]["id"] == "wrld_a" and worlds[0]["name"] == "<img src=x onerror=alert(1)>"
    _r, body = _get(srv, "/api/photos?f=world&world=wrld_a&offset=0&limit=5", cookie="s3cret-key")
    assert [it["id"] for it in json.loads(body)["items"]] == [ids[0]]


def test_a_thumbnail_is_made_in_memory_and_nothing_is_written(lib):
    srv, _db, ids = lib
    before = set(os.listdir(paths.THUMB_DIR))
    r, body = _get(srv, f"/t/{ids[0]}", cookie="s3cret-key")
    assert r.status == 200 and r.getheader("Content-Type") == "image/jpeg" and body[:2] == b"\xff\xd8"
    assert set(os.listdir(paths.THUMB_DIR)) == before, "the phone server wrote into the library"


def test_the_viewer_gets_a_phone_sized_picture(lib):
    srv, _db, ids = lib
    import io
    r, body = _get(srv, f"/v/{ids[0]}", cookie="s3cret-key")
    assert r.status == 200
    with Image.open(io.BytesIO(body)) as im:
        assert im.format == "JPEG" and max(im.size) == phoneweb.VIEW_PX


def test_the_original_can_be_read_in_ranges(lib):
    srv, db, ids = lib
    path = db.photo(ids[2])[0]["path"]
    r, body = _get(srv, f"/o/{ids[2]}", cookie="s3cret-key", headers={"Range": "bytes=0-9"})
    assert r.status == 206 and len(body) == 10
    assert r.getheader("Content-Range") == f"bytes 0-9/{os.path.getsize(path)}"
    with open(path, "rb") as fh:
        assert body == fh.read(10)
    r, _ = _get(srv, f"/o/{ids[2]}?dl=1", cookie="s3cret-key", method="HEAD")
    assert r.getheader("Content-Disposition").startswith("attachment")


def test_a_photo_that_is_gone_is_not_served_even_by_id(lib):
    srv, db, ids = lib
    db.mark_recycled([ids[0]], "2026-11-07T10:00:00")
    for path in (f"/t/{ids[0]}", f"/v/{ids[0]}", f"/o/{ids[0]}", f"/api/photo/{ids[0]}"):
        r, _ = _get(srv, path, cookie="s3cret-key")
        assert r.status == 404, path


def test_it_is_read_only(lib):
    srv, _db, ids = lib
    for method in ("POST", "PUT", "DELETE"):
        r, _ = _get(srv, f"/api/photo/{ids[0]}", cookie="s3cret-key", method=method)
        assert r.status in (405, 501), method


def test_a_new_link_locks_the_old_phones_out(lib):
    srv, db, _ids = lib
    srv.start(srv.port, "fresh-key", host="127.0.0.1")
    r, _ = _get(srv, "/api/info", cookie="s3cret-key")
    assert r.status == 403
    r, _ = _get(srv, "/api/info", cookie="fresh-key")
    assert r.status == 200


def test_guessing_gets_an_address_refused(lib):
    srv, _db, _ids = lib
    for i in range(phoneweb.FAIL_LIMIT):
        _get(srv, f"/?k=guess{i}")
    r, _ = _get(srv, "/api/info", cookie="s3cret-key")
    assert r.status == 429, "even the right key waits once an address has guessed this much"


def test_the_front_page_and_the_lists_behind_the_tabs(lib):
    srv, db, ids = lib
    _r, body = _get(srv, "/api/home", cookie="s3cret-key")
    home = json.loads(body)
    assert home["photos"] == 3 and home["favorites"] == 1 and home["worlds"] == 1
    assert home["latest"]["id"] == ids[2]
    assert home["recent"][0]["id"] == "wrld_a"
    for path in ("/api/people", "/api/albums", "/api/months"):
        r, body = _get(srv, path, cookie="s3cret-key")
        assert r.status == 200 and isinstance(json.loads(body), list), path
    _r, body = _get(srv, "/api/months", cookie="s3cret-key")
    assert [m["k"] for m in json.loads(body)] == ["2026-11"]


def test_search_and_month_and_day_filters(lib):
    srv, _db, ids = lib
    def ids_for(q):
        return [it["id"] for it in json.loads(_get(srv, "/api/photos?" + q, cookie="s3cret-key")[1])["items"]]
    assert ids_for("q=onerror") == [ids[0]], "search finds the world name"
    assert ids_for("month=2026-11") == ids[::-1]
    assert ids_for("month=2026-10") == []
    assert ids_for("day=2026-11-02") == [ids[1]]


def test_several_photos_download_as_one_zip(lib):
    srv, db, ids = lib
    import io
    import zipfile
    r, body = _get(srv, f"/z?size=phone&ids={ids[0]},{ids[2]}", cookie="s3cret-key")
    assert r.status == 200 and r.getheader("Content-Type") == "application/zip"
    with zipfile.ZipFile(io.BytesIO(body)) as zf:
        names = sorted(zf.namelist())
        assert len(names) == 2 and all(n.endswith(".jpg") for n in names)
    r, body = _get(srv, f"/z?size=orig&ids={ids[2]}", cookie="s3cret-key")
    with zipfile.ZipFile(io.BytesIO(body)) as zf:
        with open(db.photo(ids[2])[0]["path"], "rb") as fh:
            assert zf.read(zf.namelist()[0]) == fh.read(), "the original is sent as it is"
    r, _ = _get(srv, f"/z?ids={ids[0]}")
    assert r.status == 403, "no ZIP without the key"


def test_the_phone_size_copy_downloads_as_a_jpeg(lib):
    srv, _db, ids = lib
    r, _ = _get(srv, f"/v/{ids[0]}?dl=1", cookie="s3cret-key")
    assert r.getheader("Content-Disposition").startswith("attachment") and ".jpg" in r.getheader("Content-Disposition")


def test_only_the_icon_and_manifest_are_open_and_they_hold_no_key(lib):
    srv, _db, _ids = lib
    r, body = _get(srv, "/manifest.webmanifest")
    assert r.status == 200 and json.loads(body)["start_url"] == "/" and b"s3cret" not in body
    r, _ = _get(srv, "/icon.png")
    assert r.status in (200, 204)
    for _ in range(phoneweb.FAIL_LIMIT + 2):     # a home-screen shortcut asking: no strikes
        _get(srv, "/manifest.webmanifest")
    r, _ = _get(srv, "/api/info", cookie="s3cret-key")
    assert r.status == 200


def test_the_page_offers_liquid_glass_and_builds_no_html_from_data():
    from vrgallery import phonepage
    assert "glass" in phonepage.PAGE and "backdrop-filter" in phonepage.PAGE
    assert "innerHTML" not in phonepage.PAGE and "insertAdjacentHTML" not in phonepage.PAGE
    assert "outerHTML" not in phonepage.PAGE and "document.write" not in phonepage.PAGE
