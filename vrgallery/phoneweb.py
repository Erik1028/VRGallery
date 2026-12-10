"""Browse the library from a phone on the same Wi-Fi (Settings > Phone access).

A small web server on the home network that a phone's browser opens from a QR
code, off unless switched on. It is READ-ONLY by default -- the phone can look,
open the full image and download it. A second switch in Settings lets it change
things too: favorites, ratings, albums, and moving photos to the Recycle Bin
(never deleting them outright). Those requests are handed to the window, which
does them with its own actions on its own thread; see POST /api/act.

Who may look: whoever holds the link's key. The QR code carries it once
(?k=...); the server answers with a cookie holding it and a redirect to a clean
address, so the phone remembers and the key is not left on screen. "New link"
in Settings makes a new key, and every phone that had the old one is locked
out at its next request. Thirty wrong keys from one address in ten minutes and
that address is refused for the rest of them.

What is served is what the app shows: photos that are present (not missing,
not in the Recycle Bin). Names -- worlds, players -- come from VRChat's logs,
so the page never builds HTML out of them: everything is set as text.
"""
import gzip
import io
import json
import mimetypes
import os
import secrets
import socket
import threading
import time
from collections import OrderedDict
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, quote, urlparse

DEFAULT_PORT = 8772          # 8770 is Lumos's, 8771 the local API's
COOKIE = "vrg_phone"
VIEW_PX = 1600               # the long edge of what the viewer loads: a phone screen, sharp
PAGE_MAX = 240
ZIP_MAX = 200                # photos in one ZIP download
FAIL_LIMIT, FAIL_WINDOW = 30, 600.0
ACTS = ("fav", "rate", "album_add", "album_new", "album_remove", "recycle")
ACT_MAX_IDS = 500


def new_token():
    return secrets.token_urlsafe(18)


def lan_ip():
    """This PC's address on the home network. Connecting a UDP socket sends
    nothing; it only makes Windows pick the interface a packet would leave by."""
    try:
        s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        try:
            s.connect(("10.255.255.255", 1))
            ip = s.getsockname()[0]
        finally:
            s.close()
        if ip and not ip.startswith("127."):
            return ip
    except OSError:
        pass
    try:
        return socket.gethostbyname(socket.gethostname())
    except OSError:
        return "127.0.0.1"


class _Handler(BaseHTTPRequestHandler):
    server_version = "VRGallery"
    sys_version = ""
    protocol_version = "HTTP/1.1"

    def log_message(self, *_a):
        pass

    # ------------------------------------------------------------ plumbing
    def _head(self, code, ctype, length, extra=()):
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(length))
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Referrer-Policy", "no-referrer")
        for k, v in extra:
            self.send_header(k, v)
        self.end_headers()

    def _bytes(self, code, body, ctype, extra=(), squeeze=False):
        if squeeze and len(body) > 1024 and "gzip" in (self.headers.get("Accept-Encoding") or ""):
            # the page is 60 KB of text and a list page 15 KB: a fifth of it on the air
            body = gzip.compress(body, 5)
            extra = tuple(extra) + (("Content-Encoding", "gzip"), ("Vary", "Accept-Encoding"))
        self._head(code, ctype, len(body), extra)
        if self.command != "HEAD":
            try:
                self.wfile.write(body)
            except OSError:
                pass

    def _json(self, payload, code=200):
        self._bytes(code, json.dumps(payload, separators=(",", ":")).encode("utf-8"),
                    "application/json; charset=utf-8", (("Cache-Control", "no-store"),), squeeze=True)

    def _refuse(self, code=403):
        body = (_REFUSED_HTML if code == 403 else _BUSY_HTML).encode("utf-8")
        self._bytes(code, body, "text/html; charset=utf-8", (("Cache-Control", "no-store"),))

    def _key_ok(self, got):
        want = self.server.token
        try:
            return bool(want) and secrets.compare_digest(str(got).encode("utf-8"),
                                                         str(want).encode("utf-8"))
        except (UnicodeError, TypeError):
            return False

    def _cookie_key(self):
        """The key the phone holds: the browser's cookie, or -- from the iPhone
        app, which keeps it in its own storage -- an Authorization header."""
        auth = self.headers.get("Authorization") or ""
        if auth[:7].lower() == "bearer ":
            return auth[7:].strip()
        for part in (self.headers.get("Cookie") or "").split(";"):
            name, _, value = part.strip().partition("=")
            if name == COOKIE:
                return value
        return ""

    def _blocked(self):
        ip = self.client_address[0]
        with self.server.lock:
            n, t0 = self.server.fails.get(ip, (0, 0.0))
            if time.monotonic() - t0 > FAIL_WINDOW:
                self.server.fails.pop(ip, None)
                return False
            return n >= FAIL_LIMIT

    def _failed(self):
        ip = self.client_address[0]
        with self.server.lock:
            n, t0 = self.server.fails.get(ip, (0, time.monotonic()))
            self.server.fails[ip] = (n + 1, t0)

    # ------------------------------------------------------------ routes
    def do_HEAD(self):
        self.do_GET()

    def do_GET(self):
        u = urlparse(self.path)
        if u.path in ("/favicon.ico", "/icon.png", "/manifest.webmanifest"):
            # asked for without the cookie (a home-screen shortcut fetches them
            # on its own) and they show nothing but the app's mark: no strike
            return self._public(u.path)
        if self._blocked():
            return self._refuse(429)
        q = parse_qs(u.query)
        if "k" in q:
            if not self._key_ok(q["k"][0]):
                self._failed()
                return self._refuse()
            # the key goes into a cookie, and the address bar is cleaned of it
            self._bytes(302, b"", "text/plain", (
                ("Location", "/"),
                ("Set-Cookie", f"{COOKIE}={self.server.token}; Path=/; Max-Age=31536000; "
                               "HttpOnly; SameSite=Strict"),
                ("Cache-Control", "no-store")))
            return
        if not self._key_ok(self._cookie_key()):
            self._failed()
            return self._refuse()
        try:
            return self._route(u.path, q)
        except (BrokenPipeError, ConnectionResetError):
            return None
        except Exception:
            return self._json({"error": "failed"}, 500)

    def _public(self, path):
        srv = self.server
        if path == "/icon.png" and srv.icon_png:
            return self._bytes(200, srv.icon_png, "image/png", (("Cache-Control", "max-age=86400"),))
        if path == "/manifest.webmanifest":
            t = srv.theme()
            body = json.dumps({
                "name": srv.app_name, "short_name": srv.app_name, "start_url": "/",
                "display": "standalone", "background_color": t.get("c_bg", "#000000"),
                "theme_color": t.get("c_bg", "#000000"),
                "icons": [{"src": "/icon.png", "sizes": "192x192", "type": "image/png"}],
            }).encode("utf-8")
            return self._bytes(200, body, "application/manifest+json")
        return self._bytes(204, b"", "image/x-icon")

    def do_POST(self):
        """The phone changing something. Read-only unless Settings allows it;
        the key as always, and a header of our own that a form on some other
        web page cannot add (with the SameSite cookie: no cross-site request
        gets through). The work itself is the window's."""
        u = urlparse(self.path)
        try:
            n = int(self.headers.get("Content-Length") or 0)
        except ValueError:
            n = -1
        if n < 0 or n > 65536:
            self.close_connection = True
            return self._json({"error": "too large"}, 413)
        raw = self.rfile.read(n) if n else b""
        if self._blocked():
            return self._refuse(429)
        if not self._key_ok(self._cookie_key()):
            self._failed()
            return self._refuse()
        if u.path != "/api/act":
            return self._json({"error": "unknown"}, 404)
        if self.headers.get("X-VRG") != "1":
            return self._json({"error": "refused"}, 403)
        origin = self.headers.get("Origin")
        if origin and urlparse(origin).netloc != (self.headers.get("Host") or ""):
            return self._json({"error": "refused"}, 403)
        if not self.server.can_edit():
            return self._json({"error": "Changes from the phone are off. Turn them on in "
                                        "VR Gallery > Settings > Phone access."}, 403)
        try:
            data = json.loads(raw.decode("utf-8") or "{}")
        except (ValueError, UnicodeError):
            return self._json({"error": "bad request"}, 400)
        if not isinstance(data, dict) or data.get("do") not in ACTS:
            return self._json({"error": "bad request"}, 400)
        ids = data.get("ids") or []
        if not isinstance(ids, list) or len(ids) > ACT_MAX_IDS or \
                not all(isinstance(i, int) and not isinstance(i, bool) and i > 0 for i in ids):
            return self._json({"error": "bad request"}, 400)
        try:
            out = self.server.act(data["do"], data)
        except Exception:
            out = {"ok": False, "error": "failed"}
        return self._json(out or {"ok": False}, 200 if (out or {}).get("ok") else 409)

    def _route(self, path, q):
        srv = self.server
        if path == "/":
            return self._bytes(200, page_html(srv.theme()).encode("utf-8"),
                               "text/html; charset=utf-8", (("Cache-Control", "no-store"),), squeeze=True)
        if path == "/api/info":
            total, _size, favs = srv.db.counts()
            return self._json({"photos": total, "favorites": favs, "name": srv.app_name,
                               "edit": bool(srv.can_edit())})
        if path == "/api/photos":
            return self._json(self._photos(q))
        if path == "/api/home":
            return self._json(self._home())
        if path == "/api/worlds":
            rows = srv.db.worlds_summary()
            return self._json([{"id": r["world_id"], "name": r["name"] or "Unknown world",
                                "n": r["cnt"], "cover": r["cover_id"], "last": r["last"] or ""}
                               for r in rows])
        if path == "/api/people":
            rows = srv.db.people_summary(srv.self_names())
            return self._json([{"name": r["name"], "n": r["cnt"], "cover": r["cover_id"],
                                "last": r["last"] or ""} for r in rows[:400]])
        if path == "/api/albums":
            return self._json([{"id": r["id"], "name": r["name"], "n": r["cnt"],
                                "cover": r["cover_id"]} for r in srv.db.albums()])
        if path == "/api/months":
            return self._json([{"k": r["k"], "n": r["c"], "cover": r["cover_id"]}
                               for r in srv.db.period_summary("month")])
        if path == "/z":
            return self._zip(q)
        parts = path.strip("/").split("/")
        if len(parts) == 3 and parts[0] == "api" and parts[1] == "photo" and parts[2].isdigit():
            return self._detail(int(parts[2]))
        if len(parts) == 2 and parts[0] in ("t", "v", "o") and parts[1].isdigit():
            row = self._row(int(parts[1]))
            if row is None:
                return self._json({"error": "no such photo"}, 404)
            if parts[0] == "t":
                return self._thumb(row)
            if parts[0] == "v":
                return self._view(row, "dl" in q)
            return self._original(row, "dl" in q)
        return self._json({"error": "unknown"}, 404)

    # ------------------------------------------------------------ data
    def _row(self, pid):
        """A photo that is present, or None: missing and recycled ones are not
        served even by id."""
        row, _players = self.server.db.photo(pid)
        if row is None or row["missing"]:
            return None
        return row

    def _photos(self, q):
        from .db import PhotoFilter
        f = PhotoFilter()
        def arg(name):
            return (q.get(name) or [""])[0].strip()
        kind = arg("f") or "all"
        if kind == "fav":
            f.favorites = True
        elif kind == "world":                    # the first version's spelling
            f.world_id = arg("world")
            if not f.world_id:
                return {"items": [], "total": 0}
        f.world_id = f.world_id or arg("world")
        f.person = arg("person")
        f.text = arg("q")[:80]
        f.day = arg("day")
        month = arg("month")
        if len(month) == 7 and month[4] == "-":
            f.date_from, f.date_to = month + "-01", month + "-31"
        if arg("album").isdigit():
            f.album_id = int(arg("album"))
        try:
            off = max(0, int((q.get("offset") or ["0"])[0]))
            lim = max(1, min(PAGE_MAX, int((q.get("limit") or ["120"])[0])))
        except ValueError:
            off, lim = 0, 120
        rows = self.server.db.query_photos(f)
        items = []
        for r in rows[off:off + lim]:
            w, h = r["width"] or 0, r["height"] or 0
            items.append({"id": r["id"], "t": r["taken_at"] or "", "d": r["day"] or "",
                          "w": r["world_name"] or "", "f": bool(r["favorite"]),
                          "v": bool(r["is_video"]), "r": round(w / h, 4) if w and h else 0})
        return {"items": items, "total": len(rows)}

    def _detail(self, pid):
        row, players = self.server.db.photo(pid)
        if row is None or row["missing"]:
            return self._json({"error": "no such photo"}, 404)
        return self._json({
            "id": pid, "t": row["taken_at"] or "", "w": row["world_name"] or "",
            "f": bool(row["favorite"]), "rating": row["rating"] or 0,
            "people": [n for n, _uid in players][:40],
            "file": os.path.basename(row["path"]), "size": row["filesize"] or 0,
            "wh": [row["width"] or 0, row["height"] or 0], "v": bool(row["is_video"]),
            "world_id": row["world_id"] or "", "instance": row["instance_type"] or "",
            "avatar": row["avatar_name"] or "",
            "albums": [a for a, in self.server.db.albums_of(pid)],
        })

    def _home(self):
        """The phone's front page, in one answer."""
        import datetime as _dt
        from .db import PhotoFilter
        db = self.server.db
        total, size, favs = db.counts()
        worlds = db.worlds_summary()
        recent = sorted(worlds, key=lambda r: r["last"] or "", reverse=True)[:10]
        photos = db.query_photos(PhotoFilter(media="photo"))
        latest = photos[0] if photos else None
        today = _dt.date.today()
        mmdd = today.strftime("%m-%d")
        on_this_day = []
        for m in db.memories(mmdd, today.year):
            day = f"{m['y']}-{mmdd}"
            rows = db.query_photos(PhotoFilter(day=day, media="photo"))
            on_this_day.append({"day": day, "years": today.year - int(m["y"]), "n": m["cnt"],
                                "cover": rows[0]["id"] if rows else None})
        people = db.people_summary(self.server.self_names())[:12]
        rnd = db.random_rich_day()
        return {
            "photos": total, "bytes": size, "favorites": favs, "days": db.distinct_days(),
            "worlds": len(worlds),
            "latest": {"id": latest["id"], "t": latest["taken_at"] or "",
                       "w": latest["world_name"] or "", "world": latest["world_id"] or ""}
            if latest else None,
            "recent": [{"id": r["world_id"], "name": r["name"] or "Unknown world", "n": r["cnt"],
                        "cover": r["cover_id"], "last": r["last"] or ""} for r in recent],
            "on_this_day": on_this_day,
            "people": [{"name": r["name"], "n": r["cnt"], "cover": r["cover_id"]} for r in people],
            "random_day": rnd["day"] if rnd else "",
        }

    def _zip(self, q):
        """Several photos in one download: phone-sized JPEGs, or the originals
        as they are. Streamed -- nothing is gathered in memory or on disk."""
        import zipfile
        ids = [int(x) for x in (q.get("ids") or [""])[0].split(",") if x.isdigit()][:ZIP_MAX]
        rows = [r for r in (self._row(i) for i in ids) if r is not None]
        if not rows:
            return self._json({"error": "nothing to send"}, 404)
        phone = (q.get("size") or ["phone"])[0] != "orig"
        self.send_response(200)
        self.send_header("Content-Type", "application/zip")
        self.send_header("Content-Disposition", 'attachment; filename="VRChat photos.zip"')
        self.send_header("Cache-Control", "no-store")
        self.send_header("Connection", "close")       # no length known: the end is the close
        self.end_headers()
        self.close_connection = True
        if self.command == "HEAD":
            return None
        used = set()
        try:
            with zipfile.ZipFile(self.wfile, "w", zipfile.ZIP_STORED) as zf:
                for r in rows:
                    name = os.path.basename(r["path"])
                    if phone and not r["is_video"]:
                        name = os.path.splitext(name)[0] + ".jpg"
                    stem, ext = os.path.splitext(name)
                    n = 2
                    while name.lower() in used:
                        name = f"{stem} ({n}){ext}"
                        n += 1
                    used.add(name.lower())
                    if phone and not r["is_video"]:
                        data = _jpeg(r["path"], VIEW_PX, 86)
                        if data is not None:
                            zf.writestr(name, data)
                    elif os.path.exists(r["path"]):
                        zf.write(r["path"], arcname=name)
        except OSError:
            pass                                        # the phone hung up
        return None

    def _thumb(self, row):
        from . import imaging
        if row["is_video"]:
            return self._json({"error": "a recording has no picture"}, 404)
        tp = imaging.thumb_path(imaging.thumb_key(row["path"], row["mtime"] or 0,
                                                  row["filesize"] or 0))
        try:
            with open(tp, "rb") as fh:
                body = fh.read()
        except OSError:
            # not made yet: one in memory, kept a while, nothing written --
            # this server never changes the library
            body = self._remembered(("t",) + _key(row), lambda: _jpeg(row["path"], imaging.THUMB_PX, 80), 240)
            if body is None:
                return self._json({"error": "unreadable"}, 404)
        return self._bytes(200, body, "image/jpeg", (("Cache-Control", "private, max-age=86400"),))

    def _view(self, row, download=False):
        if row["is_video"]:
            return self._json({"error": "a recording has no picture"}, 404)
        body = self._remembered(("v",) + _key(row), lambda: _jpeg(row["path"], VIEW_PX, 84), 48)
        if body is None:
            return self._json({"error": "unreadable"}, 404)
        extra = [("Cache-Control", "private, max-age=86400")]
        if download:
            name = os.path.splitext(os.path.basename(row["path"]))[0] + ".jpg"
            extra.append(("Content-Disposition", "attachment; filename*=UTF-8''" + quote(name)))
        return self._bytes(200, body, "image/jpeg", extra)

    def _remembered(self, key, make, keep):
        """Bytes kept in memory by key (the newest `keep` of their kind)."""
        srv = self.server
        with srv.lock:
            body = srv.views.get(key)
            if body is not None:
                srv.views.move_to_end(key)
                return body
        body = make()
        if body is not None:
            with srv.lock:
                srv.views[key] = body
                kind = [k for k in srv.views if k[0] == key[0]]
                for k in kind[:max(0, len(kind) - keep)]:
                    srv.views.pop(k, None)
        return body

    def _original(self, row, download):
        path = row["path"]
        try:
            size = os.path.getsize(path)
            fh = open(path, "rb")
        except OSError:
            return self._json({"error": "the file is not there"}, 404)
        with fh:
            ctype = mimetypes.guess_type(path)[0] or "application/octet-stream"
            name = os.path.basename(path)
            disp = ("attachment" if download else "inline") + "; filename*=UTF-8''" + quote(name)
            start, end, code = 0, size - 1, 200
            rng = self.headers.get("Range") or ""
            if rng.startswith("bytes=") and "," not in rng:    # one range: a video seeking
                a, _, b = rng[6:].partition("-")
                try:
                    if a:
                        start = int(a)
                        end = min(size - 1, int(b)) if b else size - 1
                    elif b:
                        start = max(0, size - int(b))
                    if start > end or start >= size:
                        return self._bytes(416, b"", "text/plain",
                                           (("Content-Range", f"bytes */{size}"),))
                    code = 206
                except ValueError:
                    start, end, code = 0, size - 1, 200
            extra = [("Content-Disposition", disp), ("Accept-Ranges", "bytes"),
                     ("Cache-Control", "private, max-age=3600")]
            if code == 206:
                extra.append(("Content-Range", f"bytes {start}-{end}/{size}"))
            self._head(code, ctype, end - start + 1, extra)
            if self.command == "HEAD":
                return None
            fh.seek(start)
            left = end - start + 1
            while left > 0:
                chunk = fh.read(min(262144, left))
                if not chunk:
                    break
                try:
                    self.wfile.write(chunk)
                except OSError:
                    break
                left -= len(chunk)
        return None


def _key(row):
    return (row["path"], row["mtime"], row["filesize"])


def _jpeg(path, px, quality):
    """The photo fitted inside px x px, upright, as JPEG bytes -- or None.

    Measured on a 4K PNG: 150 ms to decode, then 110 ms for LANCZOS straight
    down to 1600 -- most of the wait for the viewer's picture. Halving with a
    box filter first while the picture is still twice the size costs ~10 ms
    and leaves LANCZOS a quarter of the pixels; at 1600 px nobody can tell.
    """
    try:
        from PIL import Image, ImageOps
        with Image.open(path) as im:
            im.draft("RGB", (px, px))                  # a JPEG source decodes small at once
            im = ImageOps.exif_transpose(im)
            while max(im.size) >= 2 * px:
                im = im.reduce(2)
            im = im.convert("RGB")
            im.thumbnail((px, px), Image.LANCZOS)
            out = io.BytesIO()
            im.save(out, "JPEG", quality=quality)
        return out.getvalue()
    except Exception:
        return None


class PhoneServer:
    """The server, started and stopped by the window to match the config."""

    def __init__(self, db, theme, app_name="VR Gallery", self_names=None, icon_png=b"",
                 can_edit=None, act=None):
        self.db = db
        self._can_edit = can_edit or (lambda: False)
        self._act = act or (lambda kind, data: {"ok": False, "error": "not here"})
        self._theme = theme
        self.app_name = app_name
        self._self_names = self_names or (lambda: ())
        self.icon_png = icon_png
        self._server = None
        self._thread = None
        self.port = None
        self.token = ""
        self.error = ""

    @property
    def running(self):
        return self._server is not None

    def start(self, port=DEFAULT_PORT, token="", host="0.0.0.0"):
        self.stop()
        self.error = ""
        try:
            srv = ThreadingHTTPServer((host, int(port)), _Handler)
        except OSError as e:
            self.error = f"Port {port} is taken ({e.errno})."
            return False
        srv.daemon_threads = True
        srv.token = token
        srv.db = self.db
        srv.theme = self._theme
        srv.app_name = self.app_name
        srv.self_names = self._self_names
        srv.icon_png = self.icon_png
        srv.can_edit = self._can_edit
        srv.act = self._act
        srv.lock = threading.Lock()
        srv.fails = {}
        srv.views = OrderedDict()
        self._server = srv
        self.port = srv.server_address[1]
        self.token = token
        self._thread = threading.Thread(target=srv.serve_forever, kwargs={"poll_interval": 0.4},
                                        name="vrgallery-phone", daemon=True)
        self._thread.start()
        return True

    def stop(self):
        if self._server is not None:
            try:
                self._server.shutdown()
                self._server.server_close()
            except Exception:
                pass
        if self._thread is not None:
            self._thread.join(timeout=2.0)
        self._server = None
        self._thread = None
        self.port = None

    def address(self):
        return f"http://{lan_ip()}:{self.port}" if self.running else ""

    def link(self):
        """The address with the key: what the QR code holds."""
        return f"{self.address()}/?k={self.token}" if self.running else ""


# ---------------------------------------------------------------- the page

_REFUSED_HTML = """<!doctype html><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>VR Gallery</title>
<body style="background:#0d0f15;color:#e9ecf5;font:16px system-ui,sans-serif;padding:32px">
<h2>This link does not open the gallery</h2>
<p style="color:#98a2b8">It is old or mistyped. In VR Gallery on your PC, open
Settings &rsaquo; Phone access and scan the QR code again.</p></body>"""

_BUSY_HTML = """<!doctype html><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>VR Gallery</title>
<body style="background:#0d0f15;color:#e9ecf5;font:16px system-ui,sans-serif;padding:32px">
<h2>Too many wrong links</h2>
<p style="color:#98a2b8">Try again in ten minutes.</p></body>"""


def page_html(theme):
    """The phone's whole app: one page, its own CSS and script, no outside
    resources. `theme` is the desktop look's colours, so the phone matches."""
    from .phonepage import PAGE
    t = dict(theme)
    css_vars = ";".join(f"--{k}:{v}" for k, v in t.items() if k.startswith("c_"))
    cls = "cyber" if t.get("cyber") else "modern"
    return (PAGE.replace("/*VARS*/", css_vars).replace("__LOOK__", cls)
            .replace("__NAME__", _text(t.get("name", "VR Gallery")))
            .replace("__BG__", _text(t.get("c_bg", "#0d0f15"))))


def _text(s):
    """Text for the template's few fixed slots, escaped all the same."""
    return (str(s).replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
            .replace('"', "&quot;"))
