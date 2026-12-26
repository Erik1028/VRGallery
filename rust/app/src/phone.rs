//! The library in a phone's browser on the home Wi-Fi: phoneweb.py, with the same page and the same
//! answers, so phones and the iPhone app that know the old one go on working.
//!
//! Off unless switched on. Who may look is whoever holds the link's key: the QR code carries it once
//! (?k=...), and a cookie keeps it from then on. Read only, unless a second switch lets the phone
//! change things. Thirty different wrong keys in ten minutes, and an address waits for the rest of them.

use crate::{
    edit,
    http::{escaped, same, Body, Reply, Request},
    me, serve, Gallery,
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs::File,
    io::{self, Seek, SeekFrom, Write},
    net::IpAddr,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use vrg_core::{pages::Card, thumbs, write, Filter, Library, Pages, Photo, Settings};

const PAGE: &str = include_str!("../phone/page.html");
const ICON: &[u8] = include_bytes!("../icons/icon.png");
const COOKIE: &str = "vrg_phone";
const NAME: &str = "VR Gallery";
/// The long edge of what the viewer loads: a phone's screen, sharp.
const VIEW_PX: u32 = 1600;
const VIEWS: usize = 48;
const FAILS: u32 = 30;
const FAIL_TIME: Duration = Duration::from_secs(600);

/// An address on the home network. Connecting a UDP socket sends nothing; it only makes Windows
/// pick the interface a packet would leave by.
pub fn address() -> Option<IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("10.255.255.255:1").ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
}

pub struct Phone {
    app: AppHandle,
    /// How many wrong keys, since when, and the last one.
    fails: Mutex<HashMap<IpAddr, (u32, Instant, String)>>,
    views: Mutex<VecDeque<(String, Arc<Vec<u8>>)>>,
}

fn json_reply(code: u16, v: &Value) -> Reply {
    Reply::new(code, "application/json; charset=utf-8", Body::Bytes(v.to_string().into_bytes())).with("Cache-Control", "no-store")
}

fn error(code: u16, text: &str) -> Reply {
    json_reply(code, &json!({"error": text}))
}

fn html(code: u16, text: String) -> Reply {
    Reply::new(code, "text/html; charset=utf-8", Body::Bytes(text.into_bytes())).with("Cache-Control", "no-store")
}

fn refuse(title: &str, text: &str, code: u16) -> Reply {
    html(code, format!(
        "<!doctype html><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{NAME}</title>\
         <body style=\"background:#0d0f15;color:#e9ecf5;font:16px system-ui,sans-serif;padding:32px\"><h2>{title}</h2><p style=\"color:#98a2b8\">{text}</p></body>"
    ))
}

/// Text and lists are a fifth of their size on the air.
fn squeeze(r: &Request, mut reply: Reply) -> Reply {
    if let Body::Bytes(b) = &reply.body {
        if b.len() > 1024 && r.header("Accept-Encoding").contains("gzip") {
            let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(5));
            if let Ok(small) = z.write_all(b).and_then(|()| z.finish()) {
                reply.body = Body::Bytes(small);
                reply = reply.with("Content-Encoding", "gzip").with("Vary", "Accept-Encoding");
            }
        }
    }
    reply
}

/// The page's colours: the look picked in Settings.
fn theme(s: &Settings) -> Vec<(&'static str, &'static str)> {
    let accent = match s.accent.as_str() {
        "green" => "#34d97a",
        "mint" => "#3be0a0",
        "orchid" => "#c064ff",
        "amber" => "#ffb04a",
        _ => "#3d8bff",
    };
    let [bg, text, dim, surface, surface2, border, edge, accent, star] = if s.skin == "cyber" {
        ["#0b0a0c", "#efece2", "#9c978e", "#141216", "#1b191d", "#3b2d30", "#5c3033", "#7de8ee", "#f2e34b"]
    } else if s.palette == "ember" && s.skin != "win95" {
        ["#141010", "#f2ece4", "#b3a596", "#241c18", "#2d2420", "#3d312a", "#4d4037", accent, "#ffd166"]
    } else {
        ["#0d0f15", "#e9ecf5", "#98a2b8", "#161a26", "#1c2130", "#262c3d", "#303748", accent, "#ffd166"]
    };
    vec![
        ("c_bg", bg), ("c_text", text), ("c_dim", dim), ("c_surface", surface), ("c_surface2", surface2), ("c_border", border),
        ("c_edge", edge), ("c_accent", accent), ("c_star", star), ("c_tag", "#f2e34b"), ("c_ink", "#0b0a0c"),
    ]
}

fn page(s: &Settings) -> String {
    let t = theme(s);
    let vars: Vec<String> = t.iter().map(|(k, v)| format!("--{k}:{v}")).collect();
    PAGE.replace("/*VARS*/", &vars.join(";"))
        .replace("__LOOK__", if s.skin == "cyber" { "cyber" } else { "modern" })
        .replace("__NAME__", NAME)
        .replace("__BG__", t[0].1)
}

/// What the library knows for good: a photo not indexed yet has a number that will not stay.
fn settled(g: &Gallery) -> Arc<Library> {
    let lib = g.lib();
    if lib.photos.iter().all(|p| p.id > 0) {
        return lib;
    }
    let mut l = (*lib).clone();
    l.photos.retain(|p| p.id > 0);
    l.sort();
    Arc::new(l)
}

fn cover(id: i64) -> Value {
    if id > 0 { json!(id) } else { Value::Null }
}

impl Phone {
    pub fn new(app: &AppHandle) -> Self {
        Phone { app: app.clone(), fails: Mutex::default(), views: Mutex::default() }
    }

    fn blocked(&self, ip: IpAddr) -> bool {
        let mut f = self.fails.lock().unwrap_or_else(PoisonError::into_inner);
        f.retain(|_, x| x.1.elapsed() < FAIL_TIME);
        f.get(&ip).is_some_and(|x| x.0 >= FAILS)
    }

    /// Guessing takes a new key each time. A phone that still has the old link asks for fifty pictures
    /// with the same one, and must not be kept waiting when it scans the new code.
    fn failed(&self, ip: IpAddr, key: &str) -> Reply {
        let mut all = self.fails.lock().unwrap_or_else(PoisonError::into_inner);
        let f = all.entry(ip).or_insert((0, Instant::now(), String::new()));
        if !key.is_empty() && f.2 != key {
            f.0 += 1;
            f.2 = key.chars().take(64).collect();
        }
        drop(all);
        refuse("This link does not open the gallery", "It is old or mistyped. In VR Gallery on your PC, open Settings &rsaquo; Phone and scan the QR code again.", 403)
    }

    pub fn answer(&self, r: &Request) -> Reply {
        let g = self.app.state::<Gallery>();
        let s = g.settings.read().unwrap().clone();
        match r.path.as_str() {
            // a shortcut on the home screen asks for these without the cookie, and they show nothing
            "/icon.png" => return Reply::new(200, "image/png", Body::Bytes(ICON.to_vec())).with("Cache-Control", "max-age=86400"),
            "/favicon.ico" => return Reply::new(204, "image/x-icon", Body::Bytes(Vec::new())),
            "/manifest.webmanifest" => {
                let bg = theme(&s)[0].1;
                let m = json!({"name": NAME, "short_name": NAME, "start_url": "/", "display": "standalone", "background_color": bg, "theme_color": bg,
                    "icons": [{"src": "/icon.png", "sizes": "256x256", "type": "image/png"}]});
                return Reply::new(200, "application/manifest+json", Body::Bytes(m.to_string().into_bytes()));
            }
            _ => {}
        }
        let Some(ip) = r.ip else { return error(500, "failed") };
        if self.blocked(ip) {
            return refuse("Too many wrong links", "Try again in ten minutes.", 429);
        }
        // off, or a key not made yet: nobody gets in
        let fits = |key: &str| s.phone_enabled && !s.phone_token.is_empty() && same(key, &s.phone_token);
        if r.method != "POST" && r.has("k") {
            if !fits(r.arg("k")) {
                return self.failed(ip, r.arg("k"));
            }
            // the key goes into a cookie, and the address bar is cleaned of it
            return Reply::new(302, "text/plain", Body::Bytes(Vec::new()))
                .with("Location", "/")
                .with("Set-Cookie", format!("{COOKIE}={}; Path=/; Max-Age=31536000; HttpOnly; SameSite=Strict", s.phone_token))
                .with("Cache-Control", "no-store");
        }
        if !fits(held(r)) {
            return self.failed(ip, held(r));
        }
        if r.method == "POST" { self.act(&g, &s, r) } else { self.show(&g, &s, r) }
    }

    fn show(&self, g: &Gallery, s: &Settings, r: &Request) -> Reply {
        let lib = settled(g);
        let me = me(g, &lib);
        let p = Pages::new(&lib, &me);
        let small = |c: &Card, id: bool| {
            let mut v = json!({"name": if c.name == c.key && id { "Unknown world" } else { c.name.as_str() }, "n": c.count, "cover": cover(c.cover), "last": c.last});
            if id {
                v["id"] = json!(c.key);
            }
            v
        };
        let list = |v: Value| squeeze(r, json_reply(200, &v));
        match r.path.as_str() {
            "/" => return squeeze(r, html(200, page(s))),
            "/api/info" => {
                let (n, fav) = lib.visible().fold((0, 0), |a, p| (a.0 + 1, a.1 + usize::from(p.favorite)));
                return list(json!({"photos": n, "favorites": fav, "name": NAME, "edit": s.phone_edit}));
            }
            "/api/photos" => return list(photos(&lib, r)),
            "/api/home" => return list(home(&lib, &p, small)),
            "/api/worlds" => return list(p.worlds().iter().map(|c| small(c, true)).collect()),
            "/api/people" => return list(p.people().iter().take(400).map(|c| small(c, false)).collect()),
            "/api/albums" => {
                return list(lib.albums.iter().map(|a| {
                    let l: Vec<&Photo> = lib.visible().filter(|p| p.albums.contains(&a.id)).collect();
                    json!({"id": a.id, "name": a.name, "n": l.len(), "cover": l.iter().rev().find(|p| !p.video).map(|p| p.id)})
                }).collect())
            }
            "/api/months" => return list(months(&lib)),
            "/z" => return zip(&lib, r),
            _ => {}
        }
        // only photos that are there: not the missing ones, not the recycled ones, not even by number
        let find = |id: &str| id.parse().ok().filter(|_| id.bytes().all(|c| c.is_ascii_digit())).and_then(|id: i64| lib.photo(id)).filter(|p| !p.missing);
        if let Some(id) = r.path.strip_prefix("/api/photo/") {
            return find(id).map_or_else(|| error(404, "no such photo"), |p| list(detail(&lib, p)));
        }
        let Some((kind, id)) = r.path[1..].split_once('/').filter(|x| ["t", "v", "o"].contains(&x.0)) else { return error(404, "unknown") };
        let Some(p) = find(id) else { return error(404, "no such photo") };
        let down = |name: &str| format!("{}; filename*=UTF-8''{}", if r.has("dl") { "attachment" } else { "inline" }, escaped(name));
        if kind == "o" {
            return original(p, r, down(&p.name)).unwrap_or_else(|_| error(404, "the file is not there"));
        }
        if p.video {
            return error(404, "a recording has no picture");
        }
        let jpeg = if kind == "t" { g.thumbs.get(p) } else { self.view(p) };
        let Some(jpeg) = jpeg else { return error(404, "unreadable") };
        let reply = Reply::new(200, "image/jpeg", Body::Bytes(jpeg.to_vec())).with("Cache-Control", "private, max-age=86400");
        if kind == "v" && r.has("dl") { reply.with("Content-Disposition", down(&(stem(&p.name).to_owned() + ".jpg"))) } else { reply }
    }

    /// The photo at the size of a phone's screen; the last few stay in memory.
    fn view(&self, p: &Photo) -> Option<Arc<Vec<u8>>> {
        let key = thumbs::key(&p.path, p.mtime, p.size);
        let kept = || self.views.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(b) = kept().iter().find(|v| v.0 == key) {
            return Some(b.1.clone());
        }
        let jpeg = Arc::new(thumbs::fit(Path::new(&p.path), VIEW_PX, 84).ok()?);
        let mut v = kept();
        v.push_back((key, jpeg.clone()));
        if v.len() > VIEWS {
            v.pop_front();
        }
        Some(jpeg)
    }

    /// The phone changing something. A header of our own, which a form on some other web page cannot
    /// add, and no request that says it comes from another page.
    fn act(&self, g: &Gallery, s: &Settings, r: &Request) -> Reply {
        if r.path != "/api/act" {
            return error(404, "unknown");
        }
        let origin = r.header("Origin");
        if r.header("X-VRG") != "1" || (!origin.is_empty() && origin.split_once("://").is_none_or(|o| o.1 != r.header("Host"))) {
            return error(403, "refused");
        }
        if !s.phone_edit {
            return error(403, "Changes from the phone are off. Turn them on in VR Gallery > Settings > Phone.");
        }
        let data: Value = serde_json::from_slice(&r.body).unwrap_or_default();
        let none = Vec::new();
        let given = match &data["ids"] {
            Value::Null => &none,
            Value::Array(l) if l.len() <= 500 => l,
            _ => return error(400, "bad request"),
        };
        let Some(ids) = given.iter().map(|i| i.as_i64().filter(|i| *i > 0)).collect::<Option<Vec<i64>>>() else { return error(400, "bad request") };
        let what = data["do"].as_str().unwrap_or("");
        if !["fav", "rate", "album_add", "album_new", "album_remove", "recycle"].contains(&what) {
            return error(400, "bad request");
        }
        match self.change(g, what, &data, &ids) {
            Ok(mut v) => {
                v["ok"] = json!(true);
                json_reply(200, &v)
            }
            Err(e) => json_reply(409, &json!({"ok": false, "error": e})),
        }
    }

    fn change(&self, g: &Gallery, what: &str, data: &Value, ids: &[i64]) -> write::Answer<Value> {
        let say = |text: String| drop(self.app.emit("say", text));
        let n = |k: usize| if k == 1 { "1 photo".to_owned() } else { format!("{k} photos") };
        let known = if ids.is_empty() { Vec::new() } else { edit::known(g, ids)? };
        let album = || {
            // asked of the database: one made a moment ago is not in memory yet
            let id = data["album"].as_i64().unwrap_or(0);
            Ok::<_, String>((id, g.edit.album_name(id)?.ok_or("That album is gone.")?))
        };
        let mut out = json!({});
        match what {
            "fav" => {
                let on = data["on"].as_bool().unwrap_or(false);
                g.edit.favorite(&known, on)?;
                out["on"] = json!(on);
            }
            "rate" => g.edit.rate(&known, data["stars"].as_i64().unwrap_or(0).clamp(0, 5) as u8)?,
            "album_add" => {
                let (id, name) = album()?;
                g.edit.album_add(id, &known)?;
                say(format!("From your phone: {} added to {name}.", n(known.len())));
            }
            "album_remove" => {
                let (id, name) = album()?;
                g.edit.album_remove(id, &known)?;
                say(format!("From your phone: {} taken out of {name}.", n(known.len())));
            }
            "album_new" => {
                let name: String = data["name"].as_str().unwrap_or("").trim().chars().take(80).collect();
                if name.is_empty() {
                    return Err("The album needs a name.".into());
                }
                let id = g.edit.album_new(&name)?;
                g.edit.album_add(id, &known)?;
                say(format!("From your phone: {} added to {name}.", n(known.len())));
                out = json!({"album": id, "name": name});
            }
            _ => {
                // the phone asked its own question first; nobody is at this screen to answer another
                let (done, e) = edit::to_bin(g, &known);
                say(format!("From your phone: {} moved to the Recycle Bin.{}", n(done.len()), if e.is_empty() { String::new() } else { format!(" ({e})") }));
                if done.is_empty() && !known.is_empty() {
                    return Err(if e.is_empty() { "Nothing could be moved.".into() } else { e });
                }
                out = json!({"removed": done, "error": e});
            }
        }
        g.changed(what == "recycle");
        Ok(out)
    }
}

/// The key the phone holds: the browser's cookie, or the header the iPhone app sends.
fn held(r: &Request) -> &str {
    let auth = r.header("Authorization");
    if auth.get(..7).is_some_and(|b| b.eq_ignore_ascii_case("bearer ")) {
        return auth[7..].trim();
    }
    r.header("Cookie").split(';').filter_map(|c| c.trim().split_once('=')).find(|c| c.0 == COOKIE).map_or("", |c| c.1)
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |x| x.0)
}

fn photos(lib: &Library, r: &Request) -> Value {
    let arg = |n: &str| r.arg(n).trim().to_owned();
    let mut f = Filter {
        favorites: r.arg("f") == "fav",
        world_id: arg("world"),
        person: arg("person"),
        text: arg("q").chars().take(80).collect(),
        day: arg("day"),
        album_id: arg("album").parse().unwrap_or(0),
        ..Default::default()
    };
    if r.arg("f") == "world" && f.world_id.is_empty() {
        return json!({"items": [], "total": 0});
    }
    let month = arg("month");
    if month.len() == 7 && month.as_bytes()[4] == b'-' {
        (f.date_from, f.date_to) = (format!("{month}-01"), format!("{month}-31"));
    }
    let number = |n: &str, or: usize| if r.has(n) { r.arg(n).parse::<usize>().ok() } else { Some(or) };
    let (from, most) = match (number("offset", 0), number("limit", 120)) {
        (Some(a), Some(b)) => (a, b.clamp(1, 240)),
        _ => (0, 120),
    };
    let found = lib.query(&f);
    let items: Vec<Value> = found.iter().skip(from).take(most).map(|p| {
        let shape = if p.width > 0 && p.height > 0 { (f64::from(p.width) / f64::from(p.height) * 1e4).round() / 1e4 } else { 0.0 };
        json!({"id": p.id, "t": p.taken, "d": p.day, "w": p.world, "f": p.favorite, "v": p.video, "r": shape})
    }).collect();
    json!({"items": items, "total": found.len()})
}

fn detail(lib: &Library, p: &Photo) -> Value {
    let mut people: Vec<&str> = p.players.iter().map(|&n| lib.names[n as usize].as_str()).collect();
    people.sort_unstable();
    people.truncate(40);
    json!({
        "id": p.id, "t": p.taken, "w": p.world, "f": p.favorite, "rating": p.rating, "people": people, "file": p.name, "size": p.size,
        "wh": [p.width, p.height], "v": p.video, "world_id": p.world_id, "instance": p.instance, "avatar": p.avatar, "albums": p.albums,
    })
}

fn months(lib: &Library) -> Value {
    let mut l: Vec<(&str, usize, &Photo)> = Vec::new();
    for p in lib.visible().filter(|p| !p.video && p.day.len() == 10) {
        // a favorite stands for the month, else the best rated, else the newest
        let better = |a: &Photo, b: &Photo| (a.favorite, a.rating, &a.taken) >= (b.favorite, b.rating, &b.taken);
        match l.iter_mut().rev().find(|m| m.0 == &p.day[..7]) {
            Some(m) => {
                m.1 += 1;
                if better(p, m.2) {
                    m.2 = p;
                }
            }
            None => l.push((&p.day[..7], 1, p)),
        }
    }
    l.sort_by(|a, b| b.0.cmp(a.0));
    l.iter().map(|m| json!({"k": m.0, "n": m.1, "cover": m.2.id})).collect()
}

fn home(lib: &Library, p: &Pages, small: impl Fn(&Card, bool) -> Value) -> Value {
    let worlds = p.worlds();
    let mut recent: Vec<&Card> = worlds.iter().collect();
    recent.sort_by(|a, b| b.last.cmp(&a.last));
    let today = write::now();
    let (year, rest) = (today[..4].parse::<i32>().unwrap_or(0), &today[4..10]);
    let mut days: std::collections::BTreeMap<&str, Vec<&Photo>> = Default::default();
    for p in lib.visible().filter(|p| p.day.len() == 10) {
        days.entry(&p.day).or_default().push(p);
    }
    let same_day: Vec<Value> = days.iter().rev().filter(|(d, _)| &d[4..] == rest && ***d < today[..10]).map(|(d, l)| {
        json!({"day": d, "years": year - d[..4].parse().unwrap_or(year), "n": l.len(), "cover": l.iter().rev().find(|p| !p.video).map(|p| p.id)})
    }).collect();
    let rich: Vec<&&str> = days.iter().filter(|(_, l)| l.len() >= 5).map(|(d, _)| d).collect();
    let mut dice = [0u8; 4];
    let _ = getrandom::fill(&mut dice);
    let latest = lib.visible().filter(|p| !p.video).last();
    json!({
        "photos": lib.visible().count(), "bytes": lib.visible().map(|p| p.size).sum::<u64>(), "favorites": lib.visible().filter(|p| p.favorite).count(),
        "days": days.len(), "worlds": worlds.len(),
        "latest": latest.map(|p| json!({"id": p.id, "t": p.taken, "w": p.world, "world": p.world_id})),
        "recent": recent.iter().take(10).map(|c| small(c, true)).collect::<Vec<_>>(),
        "on_this_day": same_day,
        "people": p.people().iter().take(12).map(|c| small(c, false)).collect::<Vec<_>>(),
        "random_day": if rich.is_empty() { "" } else { rich[u32::from_le_bytes(dice) as usize % rich.len()] },
    })
}

fn original(p: &Photo, r: &Request, disposition: String) -> io::Result<Reply> {
    let mut f = File::open(&p.path)?;
    let len = f.metadata()?.len();
    let range = r.header("Range");
    let (from, to, code) = if range.starts_with("bytes=") && !range.contains(',') {
        match serve::span(range, len) {
            Some((a, b)) => (a, b, 206),
            None => return Ok(Reply::new(416, "text/plain", Body::Bytes(Vec::new())).with("Content-Range", format!("bytes */{len}"))),
        }
    } else {
        (0, len, 200)
    };
    f.seek(SeekFrom::Start(from))?;
    let reply = Reply::new(code, serve::mime(&p.name), Body::File(f, to - from))
        .with("Content-Disposition", disposition)
        .with("Accept-Ranges", "bytes")
        .with("Cache-Control", "private, max-age=3600");
    Ok(if code == 206 { reply.with("Content-Range", format!("bytes {from}-{}/{len}", to - 1)) } else { reply })
}

/// Several photos in one download: at a phone's size, or as they are. Written as it goes out, so
/// nothing is gathered in memory or on the disk.
fn zip(lib: &Library, r: &Request) -> Reply {
    let small = r.arg("size") != "orig";
    let l: Vec<Photo> = r.arg("ids").split(',').filter_map(|i| i.parse().ok()).take(200).filter_map(|i| lib.photo(i)).filter(|p| !p.missing).cloned().collect();
    if l.is_empty() {
        return error(404, "nothing to send");
    }
    let write = move |out: &mut dyn Write| -> io::Result<()> {
        let mut z = zip::ZipWriter::new_stream(io::BufWriter::with_capacity(1 << 18, out));
        let mut used = HashSet::new();
        for p in &l {
            let shrink = small && !p.video;
            let (base, ext) = p.name.rsplit_once('.').unwrap_or((&p.name, ""));
            let ext = if shrink { "jpg" } else { ext };
            let mut name = format!("{base}.{ext}");
            let mut n = 2;
            while !used.insert(name.to_lowercase()) {
                name = format!("{base} ({n}).{ext}");
                n += 1;
            }
            let how = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            if shrink {
                if let Ok(jpeg) = thumbs::fit(Path::new(&p.path), VIEW_PX, 86) {
                    z.start_file(name, how)?;
                    z.write_all(&jpeg)?;
                }
            } else if let Ok(mut f) = File::open(&p.path) {
                z.start_file(name, how.large_file(p.size > u64::from(u32::MAX) / 2))?;
                io::copy(&mut f, &mut z)?;
            }
        }
        z.finish()?.into_inner().flush()
    };
    Reply::new(200, "application/zip", Body::Stream(Box::new(write)))
        .with("Content-Disposition", "attachment; filename=\"VRChat photos.zip\"")
        .with("Cache-Control", "no-store")
}
