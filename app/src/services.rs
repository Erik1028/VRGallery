//! The two doors into the app: the phone's (phone.rs) and, for tools on this PC, httpapi.py's little
//! API: GET /status, POST /latest/open, /latest/copy, /latest/discord and /latest/index, each with ?token=.
//! Both open and close to match the settings, and stay shut while the old app is open: it has them.

use crate::{
    edit,
    http::{self, same, Body, Reply, Request, Server},
    phone::{self, Phone},
    share, window, Gallery,
};
use serde_json::{json, Value};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use vrg_core::{export, index, Settings};

#[derive(Default)]
struct Door {
    server: Option<Server>,
    port: u16,
    error: String,
    tried: Option<Instant>,
}

impl Door {
    fn follow(&mut self, port: Option<u16>, open: impl FnOnce(u16) -> std::io::Result<Server>) {
        let Some(port) = port else { return *self = Door::default() };
        if self.port == port && (self.server.is_some() || self.tried.is_some_and(|t| t.elapsed() < Duration::from_secs(10))) {
            return;
        }
        *self = Door { port, tried: Some(Instant::now()), ..Default::default() };
        match open(port) {
            Ok(s) => self.server = Some(s),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => self.error = format!("Port {port} is taken by another program."),
            Err(e) => self.error = format!("Port {port} could not be opened: {e}"),
        }
    }
}

pub struct Services {
    /// None: this run opens no doors (--plain).
    ip: Option<IpAddr>,
    doors: Mutex<(Door, Door)>,
}

impl Services {
    pub fn new(plain: bool, local: bool) -> Self {
        let ip = if local { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED };
        Services { ip: (!plain).then_some(ip.into()), doors: Mutex::default() }
    }

    /// Open or close them, whichever the settings say now.
    pub fn follow(&self, app: &AppHandle) {
        let Some(ip) = self.ip else { return };
        let g = app.state::<Gallery>();
        let mut doors = self.doors.lock().unwrap_or_else(PoisonError::into_inner);
        if index::other_app(&g.dir) {
            return *doors = Default::default();
        }
        let mut s = g.settings.read().unwrap().clone();
        for (lacks, key) in [(s.phone_enabled && s.phone_token.is_empty(), "phone_token"), (s.api_enabled && s.api_token.is_empty(), "api_token")] {
            if lacks && Settings::change(&g.dir, key, &json!(http::new_key())).is_ok() {
                s = Settings::load(&g.dir);
                *g.settings.write().unwrap() = s.clone();
            }
        }
        doors.0.follow(s.phone_enabled.then_some(s.phone_port), |port| {
            let phone = Phone::new(app);
            Server::start(ip, port, move |r| phone.answer(r))
        });
        doors.1.follow(s.api_enabled.then_some(s.api_port), |port| {
            let app = app.clone();
            Server::start(Ipv4Addr::LOCALHOST.into(), port, move |r| api(&app, r))
        });
    }

    /// For the settings page. The links hold the keys, so they are only there when they open something.
    pub fn about(&self, s: &Settings) -> Value {
        let doors = self.doors.lock().unwrap_or_else(PoisonError::into_inner);
        let port = |d: &Door| d.server.as_ref().map(|s| s.port);
        let phone = port(&doors.0).map(|port| {
            let at = format!("http://{}:{port}", phone::address().unwrap_or(Ipv4Addr::LOCALHOST.into()));
            let link = format!("{at}/?k={}", s.phone_token);
            json!({"address": at, "qr": qr(&link), "link": link})
        });
        let api = port(&doors.1).map(|port| json!({"address": format!("http://127.0.0.1:{port}/latest/open"), "link": format!("http://127.0.0.1:{port}/latest/open?token={}", s.api_token)}));
        json!({
            "phone": {"on": s.phone_enabled, "edit": s.phone_edit, "open": phone, "error": doors.0.error},
            "api": {"on": s.api_enabled, "port": s.api_port, "open": api, "error": doors.1.error},
        })
    }
}

/// A QR code as the outline of an SVG: how many squares a side, and the black ones, run by run.
fn qr(text: &str) -> Value {
    let Ok(q) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium) else { return Value::Null };
    let n = q.size();
    let mut d = String::new();
    for y in 0..n {
        let mut x = 0;
        while x < n {
            let from = x;
            while x < n && q.get_module(x, y) {
                x += 1;
            }
            if x > from {
                d.push_str(&format!("M{from} {y}h{}v1h-{}z", x - from, x - from));
            }
            x += 1;
        }
    }
    json!({"n": n, "d": d})
}

fn api(app: &AppHandle, r: &Request) -> Reply {
    let g = app.state::<Gallery>();
    let say = |code, v: Value| Reply::new(code, "application/json; charset=utf-8", Body::Bytes(v.to_string().into_bytes())).with("Cache-Control", "no-store");
    let token = g.settings.read().unwrap().api_token.clone();
    if token.is_empty() || !same(r.arg("token"), &token) {
        return say(403, json!({"error": "bad token"}));
    }
    let lib = g.lib();
    let latest = lib.visible().last();
    if r.method != "POST" {
        if r.path != "/" && r.path != "/status" {
            return say(404, json!({"error": "unknown endpoint"}));
        }
        return say(200, json!({
            "app": "VR Gallery", "version": env!("CARGO_PKG_VERSION"), "photos": lib.visible().count(), "favorites": lib.visible().filter(|p| p.favorite).count(),
            "bytes": lib.visible().map(|p| p.size).sum::<u64>(),
            "latest": latest.map(|p| json!({"file": p.name, "world": if p.world.is_empty() { None } else { Some(&p.world) }, "taken_at": p.taken})),
        }));
    }
    let what = r.path.trim_matches('/').rsplit('/').next().unwrap_or("").to_lowercase();
    match (what.as_str(), latest) {
        ("index", _) => g.changed(true),
        ("open" | "copy" | "discord", None) => return say(409, json!({"error": "there is no photo yet"})),
        ("open", _) => window::show(app, "newest"),
        ("copy", Some(p)) => {
            // answered at once: a key on a stream dock does not wait for a 4K photo
            let (app, id) = (app.clone(), p.id);
            std::thread::spawn(move || {
                let done = edit::copy_now(&app, &app.state::<Gallery>(), &[id]);
                let _ = app.emit("say", done.unwrap_or_else(|e| e));
            });
        }
        ("discord", _) if g.settings.read().unwrap().webhook.is_empty() => return say(409, json!({"error": "no Discord webhook in Settings"})),
        // taken where not everybody could come in: that is asked about first, in the window
        ("discord", Some(p)) if export::private(&p.instance) => window::show(app, "discord"),
        ("discord", Some(p)) => {
            let (app, id) = (app.clone(), p.id);
            std::thread::spawn(move || {
                let done = share::discord_now(&app.state::<Gallery>(), id);
                let _ = app.emit("say", done.unwrap_or_else(|e| e));
            });
        }
        _ => return say(404, json!({"error": "unknown command", "accepts": ["index", "open", "copy", "discord"]})),
    }
    say(202, json!({"ok": true, "queued": what}))
}

/// Keeps an eye on the old app and on settings changed from outside.
pub fn run(app: AppHandle) {
    loop {
        app.state::<Gallery>().services.follow(&app);
        std::thread::sleep(Duration::from_secs(1));
    }
}
