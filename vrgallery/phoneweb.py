"""Browse the library from a phone on the same Wi-Fi (Settings > Phone access).

A small web server on the home network that a phone's browser opens from a QR
code. It is READ-ONLY -- the phone can look, open the full image and download
it; nothing here changes, moves or deletes anything -- and it is off unless
switched on.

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
FAIL_LIMIT, FAIL_WINDOW = 30, 600.0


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

    def _bytes(self, code, body, ctype, extra=()):
        self._head(code, ctype, len(body), extra)
        if self.command != "HEAD":
            try:
                self.wfile.write(body)
            except OSError:
                pass

    def _json(self, payload, code=200):
        self._bytes(code, json.dumps(payload).encode("utf-8"),
                    "application/json; charset=utf-8", (("Cache-Control", "no-store"),))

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
        if u.path == "/favicon.ico":                 # asked for by every browser: no strike
            return self._bytes(204, b"", "image/x-icon")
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

    def _route(self, path, q):
        srv = self.server
        if path == "/":
            return self._bytes(200, page_html(srv.theme()).encode("utf-8"),
                               "text/html; charset=utf-8", (("Cache-Control", "no-store"),))
        if path == "/api/info":
            total, _size, favs = srv.db.counts()
            return self._json({"photos": total, "favorites": favs, "name": srv.app_name})
        if path == "/api/photos":
            return self._json(self._photos(q))
        if path == "/api/worlds":
            rows = srv.db.worlds_summary()
            return self._json([{"id": r["world_id"], "name": r["name"] or "Unknown world",
                                "n": r["cnt"], "cover": r["cover_id"]} for r in rows])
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
                return self._view(row)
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
        kind = (q.get("f") or ["all"])[0]
        if kind == "fav":
            f.favorites = True
        elif kind == "world":
            f.world_id = (q.get("world") or [""])[0]
            if not f.world_id:
                return {"items": [], "total": 0}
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
        })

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
            # not made yet: one in memory for this answer, nothing written --
            # this server never changes the library
            body = _jpeg(row["path"], imaging.THUMB_PX, 80)
            if body is None:
                return self._json({"error": "unreadable"}, 404)
        return self._bytes(200, body, "image/jpeg", (("Cache-Control", "private, max-age=86400"),))

    def _view(self, row):
        if row["is_video"]:
            return self._json({"error": "a recording has no picture"}, 404)
        srv = self.server
        key = (row["path"], row["mtime"], row["filesize"])
        with srv.lock:
            body = srv.views.get(key)
            if body is not None:
                srv.views.move_to_end(key)
        if body is None:
            body = _jpeg(row["path"], VIEW_PX, 86)
            if body is None:
                return self._json({"error": "unreadable"}, 404)
            with srv.lock:
                srv.views[key] = body
                while len(srv.views) > 16:
                    srv.views.popitem(last=False)
        return self._bytes(200, body, "image/jpeg", (("Cache-Control", "private, max-age=86400"),))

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


def _jpeg(path, px, quality):
    """The photo fitted inside px x px, upright, as JPEG bytes -- or None."""
    try:
        from PIL import Image, ImageOps
        with Image.open(path) as im:
            im = ImageOps.exif_transpose(im).convert("RGB")
            im.thumbnail((px, px), Image.LANCZOS)
            out = io.BytesIO()
            im.save(out, "JPEG", quality=quality, optimize=True)
        return out.getvalue()
    except Exception:
        return None


class PhoneServer:
    """The server, started and stopped by the window to match the config."""

    def __init__(self, db, theme, app_name="VR Gallery"):
        self.db = db
        self._theme = theme
        self.app_name = app_name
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
    t = dict(theme)
    css_vars = ";".join(f"--{k}:{v}" for k, v in t.items() if k.startswith("c_"))
    cls = "cyber" if t.get("cyber") else "modern"
    return (_PAGE.replace("/*VARS*/", css_vars).replace("__LOOK__", cls)
            .replace("__NAME__", t.get("name", "VR Gallery")))


_PAGE = r"""<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<meta name="theme-color" content="#0b0a0c">
<title>__NAME__</title>
<style>
:root{/*VARS*/}
*{box-sizing:border-box;-webkit-tap-highlight-color:transparent}
html,body{margin:0;background:var(--c_bg);color:var(--c_text);font:15px system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
body.cyber{font-stretch:condensed;background:
  linear-gradient(rgba(255,255,255,.025) 1px,transparent 1px) 0 0/32px 32px,
  linear-gradient(90deg,rgba(255,255,255,.025) 1px,transparent 1px) 0 0/32px 32px,
  radial-gradient(circle at 95% -5%,rgba(125,232,238,.10),transparent 55%),var(--c_bg)}
header{position:sticky;top:0;z-index:5;background:var(--c_bg);padding:calc(10px + env(safe-area-inset-top)) 14px 0;border-bottom:1px solid var(--c_border)}
.top{display:flex;align-items:baseline;gap:10px}
h1{font-size:21px;margin:0;font-weight:700}
.sub{color:var(--c_dim);font-size:12px}
.cyber .sub{font-family:ui-monospace,Consolas,monospace;font-size:11px}
nav{display:flex;gap:4px;margin:10px 0 0;overflow-x:auto}
nav button{flex:none;background:none;border:0;color:var(--c_dim);font:inherit;font-weight:600;padding:9px 12px;border-bottom:3px solid transparent}
nav button.on{color:var(--c_text);border-bottom-color:var(--c_accent)}
.back{display:none;align-items:center;gap:8px;padding:10px 14px;color:var(--c_dim)}
.back.show{display:flex}
.back b{color:var(--c_text)}
main{padding:6px 6px 40px}
.day{display:flex;align-items:center;gap:8px;margin:16px 6px 7px;font-weight:700;font-size:14px}
.day i{flex:1;height:1px;background:var(--c_border)}
.day span.n{color:var(--c_dim);font-weight:500;font-size:12px}
.cyber .day b{background:var(--c_tag);color:var(--c_ink);font:700 11px ui-monospace,Consolas,monospace;padding:3px 16px 3px 6px;
  clip-path:polygon(0 0,100% 0,calc(100% - 7px) 100%,0 100%);text-transform:uppercase}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(108px,1fr));gap:3px}
.tile{position:relative;aspect-ratio:1;border:0;padding:0;background:var(--c_surface2);overflow:hidden;border-radius:6px}
.cyber .tile{border-radius:0;clip-path:polygon(4px 0,100% 0,100% calc(100% - 9px),calc(100% - 9px) 100%,0 100%,0 4px)}
.tile img{width:100%;height:100%;object-fit:cover;display:block}
.tile .st{position:absolute;right:5px;top:3px;color:var(--c_star);font-size:14px;text-shadow:0 1px 3px #000}
.tile .vd{position:absolute;inset:0;display:grid;place-items:center;color:var(--c_dim);font-size:12px}
.worlds{display:grid;grid-template-columns:repeat(auto-fill,minmax(160px,1fr));gap:8px;padding:8px 4px}
.world{border:0;padding:0;background:var(--c_surface);color:var(--c_text);text-align:left;border-radius:10px;overflow:hidden;font:inherit}
.cyber .world{border-radius:0;outline:1px solid var(--c_edge);clip-path:polygon(5px 0,100% 0,100% calc(100% - 11px),calc(100% - 11px) 100%,0 100%,0 5px)}
.world img{width:100%;aspect-ratio:16/9;object-fit:cover;display:block;background:var(--c_surface2)}
.world div{padding:7px 9px 9px}
.world b{display:block;font-size:13px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.world span{color:var(--c_dim);font-size:12px}
.more{height:60px}
.empty{color:var(--c_dim);text-align:center;padding:60px 20px}
#viewer{position:fixed;inset:0;z-index:20;background:#000;display:none;flex-direction:column}
#viewer.open{display:flex}
#stage{flex:1;display:grid;place-items:center;overflow:hidden;touch-action:pan-y pinch-zoom}
#stage img,#stage video{max-width:100%;max-height:100%;object-fit:contain}
.bar{display:flex;align-items:center;gap:6px;padding:10px 12px;background:rgba(0,0,0,.6);color:#fff}
.bar.top{padding-top:calc(10px + env(safe-area-inset-top))}
.bar.bottom{padding-bottom:calc(12px + env(safe-area-inset-bottom));flex-wrap:wrap}
.bar .info{flex:1;min-width:0}
.bar .info b{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.bar .info span{color:#bbb;font-size:12px}
.btn{background:rgba(255,255,255,.12);color:#fff;border:0;padding:9px 13px;border-radius:9px;font:inherit;font-weight:600;text-decoration:none}
.cyber .btn{border-radius:0;background:var(--c_accent);color:var(--c_ink)}
.cyber .btn.ghost{background:rgba(255,255,255,.08);color:#fff;outline:1px solid var(--c_edge)}
.people{width:100%;color:#bbb;font-size:12px;margin-top:6px}
</style></head>
<body class="__LOOK__">
<header>
  <div class="top"><h1>__NAME__</h1><span class="sub" id="sub"></span></div>
  <nav><button data-tab="all" class="on">Photos</button><button data-tab="fav">Favorites</button><button data-tab="worlds">Worlds</button></nav>
</header>
<div class="back" id="back">&lsaquo; <span>Worlds</span> / <b id="backname"></b></div>
<main id="main"></main>
<div id="viewer">
  <div class="bar top"><button class="btn ghost" id="close">&times;</button>
    <div class="info"><b id="vw"></b><span id="vt"></span></div><span id="vn" class="sub"></span></div>
  <div id="stage"></div>
  <div class="bar bottom"><a class="btn ghost" id="full" target="_blank" rel="noopener">Full size</a>
    <a class="btn" id="dl">Download</a><div class="people" id="vp"></div></div>
</div>
<script>
"use strict";
const $ = s => document.querySelector(s);
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
const S = {tab: "all", world: "", wname: "", items: [], total: 0, loading: false, done: false, lastDay: "", grid: null, gen: 0};
const MONTHS = ["January","February","March","April","May","June","July","August","September","October","November","December"];
const DAYS = ["Sunday","Monday","Tuesday","Wednesday","Thursday","Friday","Saturday"];
function dayLabel(d) { if (!d) return "Undated"; const x = new Date(d + "T12:00:00"); return DAYS[x.getDay()] + " · " + MONTHS[x.getMonth()] + " " + x.getDate() + ", " + x.getFullYear(); }
function timeLabel(t) { return t && t.length >= 16 ? t.slice(11, 16) : ""; }
async function get(url) { const r = await fetch(url, {credentials: "same-origin"}); if (r.status === 403) { location.reload(); throw new Error("gone"); } return r.json(); }

fetch("/api/info").then(r => r.json()).then(i => { $("#sub").textContent = i.photos.toLocaleString() + " photos"; }).catch(() => {});

function reset() {
  S.items = []; S.total = 0; S.done = false; S.lastDay = ""; S.grid = null; S.gen++;
  const m = $("#main"); m.textContent = "";
  $("#back").classList.toggle("show", S.tab === "world");
  $("#backname").textContent = S.wname;
}
function show(tab, world, wname) {
  S.tab = tab; S.world = world || ""; S.wname = wname || "";
  document.querySelectorAll("nav button").forEach(b => b.classList.toggle("on", b.dataset.tab === (tab === "world" ? "worlds" : tab)));
  reset(); window.scrollTo(0, 0);
  if (tab === "worlds") return loadWorlds();
  more();
}
async function loadWorlds() {
  const gen = S.gen, list = await get("/api/worlds");
  if (gen !== S.gen) return;
  const box = el("div", "worlds");
  for (const w of list) {
    const b = el("button", "world");
    const img = el("img"); img.loading = "lazy"; img.alt = ""; if (w.cover) img.src = "/t/" + w.cover;
    const d = el("div"); d.append(el("b", null, w.name), el("span", null, w.n + (w.n === 1 ? " photo" : " photos")));
    b.append(img, d); b.onclick = () => show("world", w.id, w.name);
    box.append(b);
  }
  $("#main").append(list.length ? box : el("div", "empty", "No worlds yet."));
}
async function more() {
  if (S.loading || S.done) return;
  S.loading = true; const gen = S.gen;
  try {
    const q = "/api/photos?f=" + (S.tab === "world" ? "world&world=" + encodeURIComponent(S.world) : S.tab) + "&offset=" + S.items.length + "&limit=120";
    const page = await get(q);
    if (gen !== S.gen) return;
    S.total = page.total;
    const m = $("#main");
    for (const it of page.items) {
      if (it.d !== S.lastDay || !S.grid) {
        S.lastDay = it.d;
        const h = el("div", "day"); h.append(el("b", null, dayLabel(it.d)), el("i"));
        m.append(h); S.grid = el("div", "grid"); m.append(S.grid);
      }
      const i = S.items.length; S.items.push(it);
      const b = el("button", "tile");
      if (it.v) b.append(el("div", "vd", "▶ video"));
      else { const img = el("img"); img.loading = "lazy"; img.alt = ""; img.src = "/t/" + it.id; b.append(img); }
      if (it.f) b.append(el("span", "st", "★"));
      b.onclick = () => openViewer(i, true);
      S.grid.append(b);
    }
    if (S.items.length >= S.total) { S.done = true; if (!S.total) m.append(el("div", "empty", S.tab === "fav" ? "No favorites yet." : "No photos yet.")); }
    else { sentinel(); }
  } finally { S.loading = false; }
}
let io = null;
function sentinel() {
  const s = el("div", "more"); $("#main").append(s);
  if (io) io.disconnect();
  io = new IntersectionObserver(es => { if (es.some(e => e.isIntersecting)) { s.remove(); more(); } }, {rootMargin: "800px"});
  io.observe(s);
}

// ---------- the viewer ----------
let cur = -1;
function openViewer(i, push) {
  cur = i; const it = S.items[i]; if (!it) return;
  const st = $("#stage"); st.textContent = "";
  if (it.v) {
    const v = el("video"); v.controls = true; v.playsInline = true; v.preload = "metadata"; v.src = "/o/" + it.id; st.append(v);
  } else {
    const img = el("img"); img.alt = ""; img.src = "/t/" + it.id; st.append(img);   // the thumbnail at once...
    const full = new Image(); full.onload = () => { if (cur === i) img.src = full.src; }; full.src = "/v/" + it.id;   // ...then sharp
    for (const d of [1, -1]) { const n = S.items[i + d]; if (n && !n.v) new Image().src = "/v/" + n.id; }
  }
  $("#vw").textContent = it.w || "Unknown world";
  $("#vt").textContent = dayLabel(it.d) + (timeLabel(it.t) ? " · " + timeLabel(it.t) : "");
  $("#vn").textContent = (i + 1) + " / " + S.total;
  $("#full").href = "/o/" + it.id; $("#dl").href = "/o/" + it.id + "?dl=1";
  $("#vp").textContent = "";
  get("/api/photo/" + it.id).then(d => { if (cur === i && d.people && d.people.length) $("#vp").textContent = "With " + d.people.join(", "); }).catch(() => {});
  $("#viewer").classList.add("open");
  if (push) history.pushState({v: 1}, "");
  if (i >= S.items.length - 6) more();
}
function closeViewer() { $("#viewer").classList.remove("open"); $("#stage").textContent = ""; cur = -1; }
function step(d) { const n = cur + d; if (n >= 0 && n < S.items.length) openViewer(n, false); }
$("#close").onclick = () => history.back();
window.addEventListener("popstate", () => { if (cur >= 0) closeViewer(); });
let x0 = null, y0 = null;
$("#stage").addEventListener("touchstart", e => { if (e.touches.length === 1) { x0 = e.touches[0].clientX; y0 = e.touches[0].clientY; } else x0 = null; }, {passive: true});
$("#stage").addEventListener("touchend", e => {
  if (x0 == null) return; const t = e.changedTouches[0], dx = t.clientX - x0, dy = t.clientY - y0; x0 = null;
  if (Math.abs(dx) > 60 && Math.abs(dx) > Math.abs(dy) * 1.5) step(dx < 0 ? 1 : -1);
  else if (dy > 120 && Math.abs(dy) > Math.abs(dx) * 1.5) history.back();
}, {passive: true});
document.addEventListener("keydown", e => { if (cur < 0) return; if (e.key === "ArrowRight") step(1); else if (e.key === "ArrowLeft") step(-1); else if (e.key === "Escape") history.back(); });
document.querySelectorAll("nav button").forEach(b => b.onclick = () => show(b.dataset.tab));
$("#back").onclick = () => show("worlds");
show("all");
</script></body></html>
"""
