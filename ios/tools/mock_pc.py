"""A stand-in for VR Gallery's Phone access server (vrgallery/phoneweb.py on the PC), for the
simulator job in .github/workflows/ios.yml: the same endpoints and JSON shapes, the same bearer
key check, over an invented library with drawn pictures -- no real photos, names or worlds.

    python ios/tools/mock_pc.py [--port 8772] [--key simkey]
"""
import argparse
import io
import json
import math
import random
import threading
from datetime import date, timedelta
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

from PIL import Image, ImageDraw, ImageFilter

WORLDS = [("wrld_harbor", "Neon Harbor"), ("wrld_cabin", "Snowy Cabin"), ("wrld_rooftop", "Rooftop Lounge"),
          ("wrld_meadow", "Sunset Meadow"), ("wrld_arcade", "Pixel Arcade"), ("wrld_lake", "Moonlit Lake")]
PEOPLE = ["Nova", "Kestrel", "Juniper", "Orbit", "Maple", "Quill", "Ember", "Sora"]
PALETTES = {"wrld_harbor": ((20, 24, 70), (230, 60, 160)), "wrld_cabin": ((170, 200, 235), (245, 248, 255)),
            "wrld_rooftop": ((40, 20, 60), (255, 150, 80)), "wrld_meadow": ((255, 170, 90), (90, 60, 140)),
            "wrld_arcade": ((10, 10, 30), (60, 220, 200)), "wrld_lake": ((8, 14, 40), (70, 110, 190))}

rng = random.Random(7)
today = date.today()
PHOTOS = []
pid = 1000
for back in (0, 1, 3, 6, 9, 14, 30, 45, 365, 730):
    d = today - timedelta(days=back)
    wid, wname = WORLDS[back % len(WORLDS)]
    for k in range(rng.randint(3, 9)):
        pid += 1
        hh, mm = 19 + k // 4, (k * 7) % 60
        PHOTOS.append({
            "id": pid, "t": f"{d.isoformat()}T{hh:02d}:{mm:02d}:00", "d": d.isoformat(), "w": wname,
            "world_id": wid, "f": rng.random() < 0.15, "v": False, "r": 16 / 9, "rating": rng.choice([0, 0, 3, 4, 5]),
            "people": rng.sample(PEOPLE, rng.randint(1, 4)), "seed": pid,
        })
PHOTOS.sort(key=lambda p: p["t"], reverse=True)
ALBUMS = {1: {"name": "Best of the year", "ids": [p["id"] for p in PHOTOS[::5]]},
          2: {"name": "Snow trip", "ids": [p["id"] for p in PHOTOS if p["world_id"] == "wrld_cabin"]}}
LOCK = threading.Lock()
CACHE = {}


def draw(p, w=1920, h=1080):
    """A made-up VRChat screenshot: a sky in the world's colours, hills, a glow, figures."""
    top, bottom = PALETTES[p["world_id"]]
    r = random.Random(p["seed"])
    small = Image.new("RGB", (2, 2))
    small.putpixel((0, 0), top); small.putpixel((1, 0), top)
    small.putpixel((0, 1), bottom); small.putpixel((1, 1), bottom)
    img = small.resize((w, h), Image.BICUBIC)
    d = ImageDraw.Draw(img, "RGBA")
    cx, cy = r.randint(w // 5, 4 * w // 5), r.randint(h // 6, h // 2)
    for rad in range(260, 40, -30):
        d.ellipse([cx - rad, cy - rad, cx + rad, cy + rad], fill=(255, 240, 210, 18))
    for layer in range(3):
        base = h * (0.62 + 0.11 * layer)
        phase = r.random() * 6
        pts = [(0, h)] + [(x, base + 40 * math.sin(x / (180 + 60 * layer) + phase)) for x in range(0, w + 40, 40)] + [(w, h)]
        shade = tuple(int(c * (0.45 - 0.12 * layer)) for c in bottom)
        d.polygon(pts, fill=shade + (255,))
    for i in range(len(p["people"])):
        x = w * (0.25 + 0.17 * i) + r.randint(-40, 40)
        y = h * 0.72
        col = tuple(r.randint(120, 255) for _ in range(3))
        d.ellipse([x - 70, y - 260, x + 70, y - 120], fill=col + (255,))
        d.rounded_rectangle([x - 95, y - 120, x + 95, y + 140], 60, fill=tuple(int(c * 0.7) for c in col) + (255,))
        d.ellipse([x - 38, y - 215, x - 12, y - 189], fill=(20, 20, 30, 255))
        d.ellipse([x + 12, y - 215, x + 38, y - 189], fill=(20, 20, 30, 255))
    return img.filter(ImageFilter.GaussianBlur(0.6))


def picture(p, kind):
    key = (p["id"], kind)
    with LOCK:
        if key in CACHE:
            return CACHE[key]
    img = draw(p)
    out = io.BytesIO()
    if kind == "o":
        img.save(out, "PNG")
    else:
        img.thumbnail((512, 512) if kind == "t" else (1600, 1600), Image.LANCZOS)
        img.save(out, "JPEG", quality=85)
    body = out.getvalue()
    with LOCK:
        CACHE[key] = body
    return body


def item(p):
    return {k: p[k] for k in ("id", "t", "d", "w", "f", "v", "r")}


def visible():
    return [p for p in PHOTOS if not p.get("gone")]


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, fmt, *args):
        # one line per request, so the job's log shows what the app asked for
        print(self.command, self.path.split("?")[0], args[1] if len(args) > 1 else "", flush=True)

    def send(self, code, body, ctype="application/json"):
        if isinstance(body, (dict, list)):
            body = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def authed(self):
        return (self.headers.get("Authorization") or "") == "Bearer " + self.server.key

    def do_GET(self):
        u = urlparse(self.path)
        q = {k: v[0] for k, v in parse_qs(u.query).items()}
        if not self.authed():
            return self.send(403, b"<h2>refused</h2>", "text/html")
        parts = u.path.strip("/").split("/")
        photos = visible()
        if u.path == "/api/info":
            return self.send(200, {"photos": len(photos), "favorites": sum(p["f"] for p in photos),
                                   "name": "VR Gallery", "edit": True})
        if u.path == "/api/photos":
            sel = photos
            if q.get("f") == "fav":
                sel = [p for p in sel if p["f"]]
            if q.get("world"):
                sel = [p for p in sel if p["world_id"] == q["world"]]
            if q.get("person"):
                sel = [p for p in sel if q["person"] in p["people"]]
            if q.get("album"):
                ids = set(ALBUMS.get(int(q["album"]), {}).get("ids", []))
                sel = [p for p in sel if p["id"] in ids]
            if q.get("month"):
                sel = [p for p in sel if p["d"].startswith(q["month"])]
            if q.get("day"):
                sel = [p for p in sel if p["d"] == q["day"]]
            if q.get("q"):
                t = q["q"].lower()
                sel = [p for p in sel if t in p["w"].lower() or any(t in n.lower() for n in p["people"])]
            off, lim = int(q.get("offset", 0)), int(q.get("limit", 120))
            return self.send(200, {"items": [item(p) for p in sel[off:off + lim]], "total": len(sel)})
        if u.path == "/api/worlds":
            return self.send(200, self.worlds(photos))
        if u.path == "/api/people":
            out = []
            for n in PEOPLE:
                mine = [p for p in photos if n in p["people"]]
                if mine:
                    out.append({"name": n, "n": len(mine), "cover": mine[0]["id"], "last": mine[0]["t"]})
            return self.send(200, sorted(out, key=lambda x: -x["n"]))
        if u.path == "/api/albums":
            return self.send(200, [{"id": aid, "name": a["name"], "n": len(a["ids"]), "cover": a["ids"][0] if a["ids"] else None}
                                   for aid, a in ALBUMS.items()])
        if u.path == "/api/months":
            months = {}
            for p in photos:
                months.setdefault(p["d"][:7], []).append(p)
            return self.send(200, [{"k": k, "n": len(v), "cover": v[0]["id"]} for k, v in sorted(months.items(), reverse=True)])
        if u.path == "/api/home":
            mmdd = today.strftime("%m-%d")
            otd = [p for p in photos if p["d"][5:] == mmdd and p["d"] != today.isoformat()]
            return self.send(200, {
                "photos": len(photos), "bytes": len(photos) * 7_800_000, "favorites": sum(p["f"] for p in photos),
                "days": len({p["d"] for p in photos}), "worlds": len({p["world_id"] for p in photos}),
                "latest": {"id": photos[0]["id"], "t": photos[0]["t"], "w": photos[0]["w"], "world": photos[0]["world_id"]},
                "recent": self.worlds(photos)[:6],
                "on_this_day": [{"day": d, "years": today.year - int(d[:4]), "n": sum(1 for p in otd if p["d"] == d),
                                 "cover": next(p["id"] for p in otd if p["d"] == d)} for d in sorted({p["d"] for p in otd}, reverse=True)],
                "people": [{"name": n, "n": sum(1 for p in photos if n in p["people"]),
                            "cover": next((p["id"] for p in photos if n in p["people"]), None)} for n in PEOPLE[:6]],
                "random_day": photos[len(photos) // 2]["d"],
            })
        if len(parts) == 3 and parts[:2] == ["api", "photo"]:
            p = next((x for x in photos if x["id"] == int(parts[2])), None)
            if not p:
                return self.send(404, {"error": "no such photo"})
            return self.send(200, {"id": p["id"], "t": p["t"], "w": p["w"], "f": p["f"], "rating": p["rating"],
                                   "people": p["people"], "file": f"VRChat_{p['t'].replace(':', '-')}.000_1920x1080.png",
                                   "size": 7_800_000, "wh": [1920, 1080], "v": False, "world_id": p["world_id"],
                                   "instance": "friends+", "avatar": "Sim Otter", "albums": []})
        if len(parts) == 2 and parts[0] in ("t", "v", "o") and parts[1].isdigit():
            p = next((x for x in photos if x["id"] == int(parts[1])), None)
            if not p:
                return self.send(404, {"error": "no such photo"})
            return self.send(200, picture(p, parts[0]), "image/png" if parts[0] == "o" else "image/jpeg")
        return self.send(404, {"error": "unknown"})

    def worlds(self, photos):
        out = []
        for wid, name in WORLDS:
            mine = [p for p in photos if p["world_id"] == wid]
            if mine:
                out.append({"id": wid, "name": name, "n": len(mine), "cover": mine[0]["id"], "last": mine[0]["t"]})
        return sorted(out, key=lambda x: x["last"], reverse=True)

    def do_POST(self):
        n = int(self.headers.get("Content-Length") or 0)
        data = json.loads(self.rfile.read(n) or b"{}")
        if not self.authed() or self.headers.get("X-VRG") != "1":
            return self.send(403, {"error": "refused"})
        ids = set(data.get("ids") or [])
        if data.get("do") == "fav":
            for p in PHOTOS:
                if p["id"] in ids:
                    p["f"] = bool(data.get("on"))
            return self.send(200, {"ok": True})
        if data.get("do") == "recycle":
            for p in PHOTOS:
                if p["id"] in ids:
                    p["gone"] = True
            return self.send(200, {"ok": True, "removed": sorted(ids)})
        return self.send(200, {"ok": True})


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, default=8772)
    ap.add_argument("--key", default="simkey")
    a = ap.parse_args()
    srv = ThreadingHTTPServer(("127.0.0.1", a.port), Handler)
    srv.key = a.key
    print(f"mock VR Gallery on 127.0.0.1:{a.port} with {len(PHOTOS)} photos", flush=True)
    srv.serve_forever()


if __name__ == "__main__":
    main()
