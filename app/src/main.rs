#![windows_subsystem = "windows"]
//! VR Gallery in Rust, on the library the Python app keeps. The window is one web page (ui/);
//! pictures reach it through the vrg: scheme.
//!
//!   --data-dir DIR    another library (a copy, for testing)
//!   --bench FILE      scroll through the grid, write the frame times to FILE, and quit
//!   --bin DIR         recycled photos go to this folder instead of the Recycle Bin (for testing)
//!   --ipod DIR        an iPod is there (for testing)
//!   --logs DIR        VRChat's logs are here (for testing)
//!   --no-index        leave the library as it is (for testing)
//!   --tray            start in the tray, without the window
//!   --releases URL    ask this address for new versions (for testing)
//!   --full            with --data-dir: the tray, the phone and the API too, but only for this PC

mod copying;
mod draw;
mod edit;
mod files;
mod http;
mod phone;
mod pixels;
mod serve;
mod services;
mod setup;
mod share;
mod shell;
mod updates;
mod web;
mod window;

use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{mpsc, Arc, Mutex, PoisonError, RwLock},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use vrg_core::{
    create,
    index::{self, Indexer},
    library, log, scan,
    pages::Card,
    thumbs::Thumbs,
    write, Filter, Library, Pages, Photo, Settings, Writer,
};

pub struct Gallery {
    pub dir: PathBuf,
    logs: PathBuf,
    bench: Option<PathBuf>,
    /// Only a window: no tray icon, nothing for the phone, and closing it is the end.
    pub plain: bool,
    /// A library given by hand, as tests do: what belongs to the real one is left alone.
    pub elsewhere: bool,
    pub ipod: Option<PathBuf>,
    pub releases: Option<String>,
    /// The number of a newer version, if there is one.
    pub update: Mutex<String>,
    pub job: copying::Job,
    /// Where the next window opens.
    pub first: Mutex<String>,
    pub services: services::Services,
    pub thumbs: Thumbs,
    pub edit: Writer,
    pub bin: files::Bin,
    /// Tells `watch` to look now; true: at the folders too.
    wake: mpsc::Sender<bool>,
    lib: RwLock<Arc<Library>>,
    /// New photos had a number of our own until they were indexed: that one -> the library's.
    became: Mutex<HashMap<i64, i64>>,
    pub settings: RwLock<Settings>,
    /// "" while loading, "ok", or what went wrong.
    status: Mutex<String>,
    /// What the indexer is at, for the corner of the window.
    busy: Mutex<String>,
    /// Recycled, but the library does not say so yet.
    pub unnoted: Mutex<Vec<i64>>,
    /// Held while files change places, so the indexer does not take one for new half way.
    pub moving: Mutex<()>,
}

impl Gallery {
    pub fn lib(&self) -> Arc<Library> {
        self.lib.read().unwrap().clone()
    }

    pub fn busy(&self, app: &AppHandle, text: &str) {
        let mut now = self.busy.lock().unwrap();
        if *now != text {
            *now = text.to_owned();
            let _ = app.emit("busy", text);
        }
    }

    /// We just changed the library, or (`files`) what is on disk.
    pub fn changed(&self, files: bool) {
        let _ = self.wake.send(files);
    }
}

/// Keeps the picture in memory equal to the database plus the disk, and tells the window.
fn watch(app: AppHandle, wake: mpsc::Receiver<bool>, looks: mpsc::Sender<scan::Scan>) {
    let g = app.state::<Gallery>();
    let mut fresh = scan::Fresh::default();
    let mut found = scan::Scan::default();
    let (mut base, mut seen) = (Library::default(), None);
    let mut walked: Option<Instant> = None;
    while let Err(e) = create::ready(&g.dir) {
        *g.status.lock().unwrap() = e;
        let _ = app.emit("library", ());
        let _ = wake.recv_timeout(Duration::from_secs(2));
    }
    loop {
        edit::note_later(&g);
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
        // the database alone first, so the window fills at once; then the folders -- unless we just
        // moved files ourselves, when the last look at the folders is known to be wrong
        if dirty && !(walked.is_none() && !found.roots.is_empty()) {
            show(&app, &base, &mut fresh, &found);
        }
        // before the first question is answered nothing is read, neither photos nor logs
        let asked = g.settings.read().unwrap().onboarded || !base.photos.is_empty();
        if asked && seen.is_some() && walked.is_none_or(|t| t.elapsed() > Duration::from_secs(4)) {
            let folders = g.settings.read().unwrap().folders.clone();
            let look = scan::walk(&folders);
            if walked.is_none() || look != found {
                let _ = looks.send(look.clone());
            }
            walked = Some(Instant::now());
            if look != found || dirty {
                found = look;
                show(&app, &base, &mut fresh, &found);
            }
        }
        let mut files = wake.recv_timeout(Duration::from_secs(2)).unwrap_or(false);
        while let Ok(f) = wake.try_recv() {
            files |= f;
        }
        if files {
            walked = None;
        }
    }
}

fn show(app: &AppHandle, base: &Library, fresh: &mut scan::Fresh, found: &scan::Scan) {
    let g = app.state::<Gallery>();
    let mut lib = base.clone();
    fresh.apply(&mut lib, found);
    let old = g.lib();
    let mut became = g.became.lock().unwrap();
    if old.photos.iter().any(|p| p.id < 0) {
        let now: HashMap<&str, i64> = lib.photos.iter().filter(|p| p.id > 0).map(|p| (p.path.as_str(), p.id)).collect();
        became.extend(old.photos.iter().filter(|p| p.id < 0).filter_map(|p| Some((p.id, *now.get(p.path.as_str())?))));
    }
    lib.also(&became);
    drop(became);
    if g.lib().fingerprint() != lib.fingerprint() || lib.photos.is_empty() {
        *g.lib.write().unwrap() = Arc::new(lib);
        let _ = app.emit("library", ());
    }
}

/// Brings the library up to date, unless the Python app is open and does it.
fn keep_up(app: AppHandle, looks: mpsc::Receiver<scan::Scan>) {
    let g = app.state::<Gallery>();
    let mut indexer = Indexer::new(&g.dir, &g.logs, &g.edit);
    let (mut look, mut due) = (None, false);
    // the logs grow all the time while VRChat runs; for the evening on the home page once a minute is enough
    let sizes = || log::find(&g.logs).iter().map(|p| p.metadata().map_or(0, |m| m.len())).collect::<Vec<_>>();
    let (mut logs, mut looked) = (sizes(), Instant::now());
    loop {
        match looks.recv_timeout(Duration::from_secs(3)) {
            Ok(l) => (look, due) = (Some(l), true),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        while let Ok(l) = looks.try_recv() {
            look = Some(l);
        }
        if looked.elapsed() > Duration::from_secs(if shell::game_open() { 60 } else { 300 }) {
            looked = Instant::now();
            let now = sizes();
            due |= now != logs;
            logs = now;
        }
        let _still = g.moving.lock().unwrap_or_else(PoisonError::into_inner);
        if index::other_app(&g.dir) {
            g.busy(&app, "The old VR Gallery is open and adds new photos");
            continue;
        }
        let Some(look) = look.as_ref().filter(|_| due) else {
            g.busy(&app, "");
            continue;
        };
        let said = Mutex::new(None::<Instant>);
        let settings = g.settings.read().unwrap().clone();
        let done = indexer.pass(&settings, look, &|what, i, n| {
            let mut said = said.lock().unwrap();
            if i == n || said.is_none_or(|t| t.elapsed() > Duration::from_millis(200)) {
                *said = Some(Instant::now());
                g.busy(&app, &if n > 1 { format!("{what} · {i} of {n}") } else { what.to_owned() });
                g.changed(false);
            }
        });
        match done {
            Ok(r) => {
                due = r.again;
                g.busy(&app, "");
                if r.changed {
                    g.changed(false);
                }
            }
            // busy or a full disk: what was done stays done, and the rest is tried again
            Err(e) => g.busy(&app, &e),
        }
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
    let me_now = me(&g, &lib);
    let pages = Pages::new(&lib, &me_now);
    let (worlds, people, avatars) = (pages.worlds().len(), pages.people().len(), pages.avatars().len());
    json!({
        "status": *g.status.lock().unwrap(),
        "busy": *g.busy.lock().unwrap(),
        "job": g.job.now(),
        "version": env!("CARGO_PKG_VERSION"),
        "accent": s.accent,
        "palette": s.palette,
        "skin": s.skin,
        "thumb_px": s.thumb_px,
        "sort_desc": s.sort_desc,
        "self_names": me(&g, &lib),
        "worlds": worlds, "people": people, "avatars": avatars,
        "photos": count(|_| true),
        "favorites": count(|p| p.favorite),
        "videos": count(|p| p.video),
        "new": count(|p| p.id < 0),
        "deleted": lib.photos.iter().filter(|p| p.in_bin()).count(),
        "bytes": lib.visible().map(|p| p.size).sum::<u64>(),
        "albums": albums,
        "bench": g.bench.is_some(),
        "welcome": !s.onboarded && lib.photos.is_empty(),
        "update": *g.update.lock().unwrap(),
        "latest": lib.visible().last().map(|p| p.id),
        "go": std::mem::take(&mut *g.first.lock().unwrap()),
    })
}

/// Every name the owner of the library goes by: from the settings and from the logs.
pub fn me(g: &Gallery, lib: &Library) -> Vec<String> {
    let mut l = g.settings.read().unwrap().self_names.clone();
    l.extend(lib.own.iter().filter(|n| !l.contains(n)).cloned().collect::<Vec<_>>());
    l
}

fn version(p: &Photo) -> u32 {
    (p.mtime as u64 ^ p.size) as u32
}

/// Whether a session is the one going on: VRChat runs, and its newest log is the one it came from.
fn being_written(g: &Gallery) -> impl Fn(&str) -> bool {
    let newest = log::find(&g.logs).pop().and_then(|f| Some(f.file_name()?.to_string_lossy().into_owned()));
    let open = shell::game_open();
    move |file| open && newest.as_deref() == Some(file)
}

/// Where you are in VRChat or last were, for the head of every page: what the card on Home says, in short.
#[tauri::command(async)]
fn whereabouts(g: State<Gallery>) -> Value {
    let lib = g.lib();
    let me = me(&g, &lib);
    let sitting = Pages::new(&lib, &me).sitting(&write::now(), being_written(&g));
    json!(sitting.map(|s| json!({
        "file": s.file, "start": s.start, "end": s.end, "minutes": s.minutes, "instance": s.instance, "photos": s.ids.len(),
        "world": if s.file.is_empty() { s.worlds.first().map(|w| w.1.clone()).unwrap_or_default() } else { s.world },
    })))
}

/// What one page shows, and the version of every photo on it (part of a thumbnail's address).
#[tauri::command(async)]
fn page(g: State<Gallery>, kind: String, arg: String) -> Value {
    let lib = g.lib();
    let me = me(&g, &lib);
    let p = Pages::new(&lib, &me);
    let mut on = Vec::new();
    let cards = |l: Vec<Card>, on: &mut Vec<i64>| {
        on.extend(l.iter().map(|c| c.cover));
        json!(l)
    };
    let data = match kind.as_str() {
        "worlds" => cards(p.worlds(), &mut on),
        "people" => cards(p.people(), &mut on),
        "avatars" => cards(p.avatars(), &mut on),
        "moments" => {
            let l = p.moments();
            on.extend(l.iter().flat_map(|m| &m.ids));
            json!(l)
        }
        "sessions" => {
            let l = p.visits();
            on.extend(l.iter().flat_map(|m| &m.ids));
            json!(l)
        }
        "years" => {
            let l = p.years();
            on.extend(l.iter().flat_map(|y| y.months.iter().chain([y])).map(|p| p.cover));
            json!(l)
        }
        "stats" => json!(p.stats(&arg)),
        "person" => {
            let x = p.person(&arg);
            on.extend(x.iter().map(|x| x.cover));
            json!(x)
        }
        "home" => {
            let h = p.home(&write::now(), being_written(&g));
            on.extend(h.lately.iter().map(|c| c.cover).chain(h.memories.iter().map(|m| m.cover)));
            on.extend(h.sitting.iter().flat_map(|s| &s.ids));
            json!(h)
        }
        _ => Value::Null,
    };
    let v: HashMap<i64, u32> = on.into_iter().filter_map(|i| lib.photo(i)).map(|p| (p.id, version(p))).collect();
    json!({"data": data, "v": v})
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
    /// shots taken seconds apart: [the first one's place, how many]
    runs: Vec<(u32, u32)>,
    /// ids that are others now
    became: Vec<(i64, i64)>,
    /// on the cleanup page: what each run is, instead of days
    groups: Vec<Value>,
}

impl Rows {
    fn of(g: &Gallery, found: &[&Photo]) -> Self {
        Rows {
            ids: found.iter().map(|p| p.id).collect(),
            v: found.iter().map(|p| version(p)).collect(),
            flags: found.iter().map(|p| u8::from(p.favorite) | u8::from(p.video) << 1 | u8::from(p.id < 0) << 2).collect(),
            rating: found.iter().map(|p| p.rating).collect(),
            days: Vec::new(),
            runs: Vec::new(),
            became: g.became.lock().unwrap().iter().map(|(a, b)| (*a, *b)).collect(),
            groups: Vec::new(),
        }
    }
}

#[tauri::command(async)]
fn cleanup(g: State<Gallery>, what: String) -> Rows {
    let lib = g.lib();
    let groups = Pages::new(&lib, &[]).cleanup(&what);
    let found: Vec<&Photo> = groups.iter().flat_map(|g| &g.ids).filter_map(|&i| lib.photo(i)).collect();
    let mut rows = Rows::of(&g, &found);
    rows.groups = groups.iter().map(|g| json!({"kind": g.kind, "n": g.ids.len(), "taken": g.taken, "bytes": g.bytes, "spare": g.spare})).collect();
    rows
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
    Rows { days, runs: vrg_core::query::runs(&found), ..Rows::of(&g, &found) }
}

/// Some day with enough photos on it, "" when there is none.
#[tauri::command]
fn random_day(g: State<Gallery>) -> String {
    let lib = g.lib();
    let days = Pages::new(&lib, &[]).rich_days();
    let mut dice = [0u8; 4];
    let _ = getrandom::fill(&mut dice);
    days.get(u32::from_le_bytes(dice) as usize % days.len().max(1)).map_or_else(String::new, |d| (*d).to_owned())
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
        "video": p.video, "author": p.author, "players": names(&p.players), "albums": albums, "deleted": p.deleted,
        "tags": p.tags.iter().zip(&p.frames).map(|(&n, f)| json!({"name": lib.names[n as usize], "frame": f})).collect::<Vec<_>>(),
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
    let Some(called) = shell::only_one(&dir) else { return };
    if tauri::webview_version().is_err() {
        // part of Windows 11, and of most Windows 10
        if shell::ask("VR Gallery draws its window with Microsoft Edge WebView2, and this PC does not have it.\n\nOpen Microsoft's page to get it? Start VR Gallery again afterwards.") {
            shell::open_page("https://go.microsoft.com/fwlink/p/?LinkId=2124703");
        }
        return;
    }
    let is = |name: &str| args.iter().any(|a| a == name);
    let elsewhere = is("--data-dir");

    let plain = is("--bench") || (elsewhere && !is("--full"));
    let settings = Settings::load(&dir);
    let hidden = !plain && (is("--tray") || settings.start_minimized);
    let (wake, woken) = mpsc::channel();
    let gallery = Gallery {
        thumbs: Thumbs::new(&dir),
        edit: Writer::new(&dir),
        bin: value("--bin").map_or(files::Bin::Windows, files::Bin::Folder),
        logs: value("--logs").unwrap_or_else(log::folder),
        wake,
        bench: value("--bench"),
        plain,
        elsewhere,
        ipod: value("--ipod"),
        releases: value("--releases").map(|u| u.to_string_lossy().into_owned()),
        update: Mutex::default(),
        job: copying::Job::default(),
        first: Mutex::default(),
        services: services::Services::new(plain, elsewhere),
        lib: Default::default(),
        settings: RwLock::new(settings),
        became: Mutex::default(),
        status: Mutex::default(),
        busy: Mutex::default(),
        moving: Mutex::default(),
        unnoted: Mutex::default(),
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
        .invoke_handler(tauri::generate_handler![
            boot, query, random_day, page, whereabouts, cleanup, photo, reveal, open_world, bench_done, edit::about, edit::favorite, edit::rate, edit::album_new, edit::album_add,
            edit::album_remove, edit::album_rename, edit::album_delete, edit::recycle, edit::restore, edit::open_bin, edit::drag, edit::copy,
            edit::who, edit::tag, edit::untag, edit::convert, setup::settings, setup::welcome, setup::set, updates::check_updates, updates::open_release, setup::new_key, setup::pick_folder, setup::open_folder, pixels::pixel_font,
            share::show_export, share::card, share::sheet, share::poster, share::discord, share::wallpaper, share::frame, share::sidecars,
            copying::stop_job, copying::backup_plan, copying::backup_last, copying::backup_run, copying::ipods, copying::to_ipod, copying::headset_look, copying::headset_run
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            called.each(move |call| match call {
                shell::Call::Show => window::show(&handle, ""),
                shell::Call::Quit => window::leave(&handle),
            });
            let g = app.state::<Gallery>();
            if !plain && !elsewhere {
                shell::drop_dead_autostart();
            }
            if g.releases.is_some() || !(plain || elsewhere) {
                let handle = app.handle().clone();
                std::thread::spawn(move || updates::run(handle));
            }
            let tray = !plain && window::tray(app.handle()).inspect_err(|e| eprintln!("no tray icon: {e}")).is_ok();
            if !(hidden && tray) {
                window::show(app.handle(), "");
            }
            let handle = app.handle().clone();
            std::thread::spawn(move || services::run(handle));
            let handle = app.handle().clone();
            let (looks, looked) = mpsc::channel();
            std::thread::spawn(move || watch(handle, woken, looks));
            let handle = app.handle().clone();
            if !std::env::args().any(|a| a == "--no-index") {
                std::thread::spawn(move || keep_up(handle, looked));
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("VR Gallery could not start")
        .run(|app, e| {
            // the last window closed; Quit in the tray menu comes with a code
            if let RunEvent::ExitRequested { api, code: None, .. } = e {
                let g = app.state::<Gallery>();
                let stay = !g.plain && app.tray_by_id("main").is_some() && (g.settings.read().unwrap().close_to_tray || g.job.runs());
                if stay {
                    api.prevent_exit();
                }
            }
        });
}
