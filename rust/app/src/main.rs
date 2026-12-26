#![windows_subsystem = "windows"]
//! VR Gallery in Rust, stage 1: the photo grid and the viewer, reading the library the Python
//! app keeps. The window is one web page (ui/); pictures reach it through the vrg: scheme.
//!
//!   --data-dir DIR    another library (a copy, for testing)
//!   --bench FILE      scroll through the grid, write the frame times to FILE, and quit

mod serve;
mod shell;

use serde::Serialize;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, State};
use vrg_core::{library, scan, thumbs::Thumbs, Filter, Library, Photo, Settings};

pub struct Gallery {
    dir: PathBuf,
    bench: Option<PathBuf>,
    pub thumbs: Thumbs,
    lib: RwLock<Arc<Library>>,
    settings: RwLock<Settings>,
    /// "" while loading, "ok", or what went wrong.
    status: Mutex<String>,
}

impl Gallery {
    pub fn lib(&self) -> Arc<Library> {
        self.lib.read().unwrap().clone()
    }
}

/// Keeps the picture in memory equal to the database plus the disk, and tells the window.
fn watch(app: AppHandle) {
    let g = app.state::<Gallery>();
    let mut fresh = scan::Fresh::default();
    let mut found = scan::Scan::default();
    let (mut base, mut seen) = (Library::default(), None);
    let mut walked: Option<Instant> = None;
    loop {
        let now = library::stamp(&g.dir);
        let mut dirty = false;
        if seen.as_ref() != Some(&now) {
            match Library::load(&g.dir) {
                Ok(lib) => {
                    base = lib;
                    *g.status.lock().unwrap() = "ok".into();
                    seen = Some(now);
                    dirty = true;
                }
                // busy or damaged for the moment: what is on screen stays, and we look again
                Err(e) if seen.is_none() => {
                    *g.status.lock().unwrap() = e;
                    let _ = app.emit("library", ());
                }
                Err(_) => {}
            }
        }
        let settings = Settings::load(&g.dir);
        if settings != *g.settings.read().unwrap() {
            *g.settings.write().unwrap() = settings; // another accent, another folder
            walked = None;
            let _ = app.emit("library", ());
        }
        // the database alone first, so the window fills at once; then the folders
        if dirty {
            show(&app, &base, &mut fresh, &found);
        }
        if seen.is_some() && walked.is_none_or(|t| t.elapsed() > Duration::from_secs(10)) {
            let folders = g.settings.read().unwrap().folders.clone();
            let look = scan::walk(&folders);
            walked = Some(Instant::now());
            if look != found {
                found = look;
                show(&app, &base, &mut fresh, &found);
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn show(app: &AppHandle, base: &Library, fresh: &mut scan::Fresh, found: &scan::Scan) {
    let g = app.state::<Gallery>();
    let mut lib = base.clone();
    fresh.apply(&mut lib, found);
    if g.lib().fingerprint() != lib.fingerprint() || lib.photos.is_empty() {
        *g.lib.write().unwrap() = Arc::new(lib);
        let _ = app.emit("library", ());
    }
}

#[tauri::command]
fn boot(g: State<Gallery>) -> Value {
    let (lib, s) = (g.lib(), g.settings.read().unwrap().clone());
    let count = |f: fn(&Photo) -> bool| lib.visible().filter(|p| f(p)).count();
    let albums: Vec<Value> = lib
        .albums
        .iter()
        .map(|a| json!({"id": a.id, "name": a.name, "count": lib.visible().filter(|p| p.albums.contains(&a.id)).count()}))
        .collect();
    json!({
        "status": *g.status.lock().unwrap(),
        "version": env!("CARGO_PKG_VERSION"),
        "accent": s.accent,
        "palette": s.palette,
        "thumb_px": s.thumb_px,
        "sort_desc": s.sort_desc,
        "self_names": s.self_names,
        "photos": count(|_| true),
        "favorites": count(|p| p.favorite),
        "videos": count(|p| p.video),
        "new": count(|p| p.id < 0),
        "bytes": lib.visible().map(|p| p.size).sum::<u64>(),
        "albums": albums,
        "bench": g.bench.is_some(),
    })
}

/// The photos in order, in columns: the grid needs no more than this until one is opened.
#[derive(Serialize)]
struct Rows {
    ids: Vec<i64>,
    /// changes when the file does, so an old thumbnail is never shown for it
    v: Vec<u32>,
    /// 1 favorite, 2 video, 4 not in the library yet
    flags: Vec<u8>,
    rating: Vec<u8>,
    /// runs of the same day: [day, how many]
    days: Vec<(String, u32)>,
}

// async: a search never holds up the window
#[tauri::command(async)]
fn query(g: State<Gallery>, filter: Filter) -> Rows {
    let lib = g.lib();
    let found = lib.query(&filter);
    let mut days: Vec<(String, u32)> = Vec::new();
    for p in &found {
        match days.last_mut() {
            Some((d, n)) if *d == p.day => *n += 1,
            _ => days.push((p.day.clone(), 1)),
        }
    }
    Rows {
        ids: found.iter().map(|p| p.id).collect(),
        v: found.iter().map(|p| (p.mtime as u64 ^ p.size) as u32).collect(),
        flags: found.iter().map(|p| u8::from(p.favorite) | u8::from(p.video) << 1 | u8::from(p.id < 0) << 2).collect(),
        rating: found.iter().map(|p| p.rating).collect(),
        days,
    }
}

#[tauri::command]
fn photo(g: State<Gallery>, id: i64) -> Option<Value> {
    let lib = g.lib();
    let p = lib.photo(id)?;
    let names = |ids: &[u32]| {
        let mut l: Vec<&str> = ids.iter().map(|&n| lib.names[n as usize].as_str()).collect();
        l.sort_unstable();
        l
    };
    let albums: Vec<_> = lib.albums.iter().filter(|a| p.albums.contains(&a.id)).map(|a| json!({"id": a.id, "name": a.name})).collect();
    Some(json!({
        "id": p.id, "name": p.name, "taken": p.taken, "day": p.day, "width": p.width, "height": p.height,
        "size": p.size, "world_id": p.world_id, "world": p.world, "source": p.source, "favorite": p.favorite,
        "rating": p.rating, "avatar": p.avatar, "session": p.session, "instance": p.instance, "region": p.region,
        "video": p.video, "author": p.author, "players": names(&p.players), "tags": names(&p.tags), "albums": albums,
        "fresh": p.id < 0,
    }))
}

/// Show the file in Explorer.
#[tauri::command]
fn reveal(g: State<Gallery>, id: i64) {
    if let Some(p) = g.lib().photo(id) {
        shell::reveal(&p.path);
    }
}

#[tauri::command]
fn open_world(g: State<Gallery>, id: i64) {
    if let Some(p) = g.lib().photo(id) {
        shell::open_world(&p.world_id);
    }
}

#[tauri::command]
fn bench_done(app: AppHandle, g: State<Gallery>, report: Value) {
    if let Some(file) = &g.bench {
        let _ = std::fs::write(file, serde_json::to_vec_pretty(&report).unwrap_or_default());
        app.exit(0);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let dir = value("--data-dir").unwrap_or_else(library::default_dir);
    let Some(_only_one) = shell::only_one(&dir) else { return };

    let settings = Settings::load(&dir);
    let gallery = Gallery {
        thumbs: Thumbs::new(&dir),
        bench: value("--bench"),
        lib: Default::default(),
        settings: RwLock::new(settings),
        status: Mutex::default(),
        dir,
    };
    let (small, large) = (serve::Pool::new(6), serve::Pool::new(3));
    tauri::Builder::default()
        .manage(gallery)
        .register_asynchronous_uri_scheme_protocol("vrg", move |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let pool = if request.uri().path().starts_with("/t/") { &small } else { &large };
            pool.run(move || responder.respond(serve::answer(&app.state::<Gallery>(), &request)));
        })
        .invoke_handler(tauri::generate_handler![boot, query, photo, reveal, open_world, bench_done])
        .setup(|app| {
            let handle = app.handle().clone();
            std::thread::spawn(move || watch(handle));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("VR Gallery could not start");
}
