//! Long copies, one at a time and behind the window: the backup, the iPod, the headset.

use crate::{shell, Gallery};
use serde_json::{json, Value};
use std::{
    cell::Cell,
    collections::HashSet,
    io,
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, Ordering}, PoisonError},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, State};
use vrg_core::{
    backup,
    headset::{self, Adb, Device, Shot},
    ipod, write::{now, Answer}, Photo,
};

/// What the corner of the window shows; Null when nothing runs.
#[derive(Default)]
pub struct Job {
    now: std::sync::Mutex<Value>,
    stop: AtomicBool,
}

impl Job {
    pub fn now(&self) -> Value {
        self.now.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn runs(&self) -> bool {
        !self.now().is_null()
    }

    fn set(&self, app: &AppHandle, v: Value) {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner) = v.clone();
        let _ = app.emit("job", v);
    }
}

struct Steps<'a> {
    app: &'a AppHandle,
    title: &'static str,
    from: Instant,
    said: Cell<Option<Instant>>,
    /// Files, bytes.
    of: Cell<(usize, u64)>,
    done: Cell<(usize, u64)>,
}

impl Steps<'_> {
    fn begin(&self, files: usize, bytes: u64) {
        self.of.set((files, bytes));
        self.say();
    }

    /// -> whether to go on
    fn more(&self, files: usize, bytes: u64) -> bool {
        let (f, b) = self.done.get();
        self.done.set((f + files, b + bytes));
        if self.said.get().is_none_or(|t| t.elapsed() > Duration::from_millis(200)) {
            self.say();
        }
        !self.stopped()
    }

    fn stopped(&self) -> bool {
        self.app.state::<Gallery>().job.stop.load(Ordering::Relaxed)
    }

    fn say(&self) {
        self.said.set(Some(Instant::now()));
        let ((n, b), (of, most), t) = (self.done.get(), self.of.get(), self.from.elapsed().as_secs_f64());
        let part = if most > 0 { b as f64 / most as f64 } else { n as f64 / of.max(1) as f64 }.min(1.0);
        // the first seconds say little about the rest
        let left = if t > 4.0 && part > 0.02 { json!((t / part - t).round()) } else { Value::Null };
        self.app.state::<Gallery>().job.set(self.app, json!({"title": self.title, "done": n, "of": of, "part": part, "left": left}));
    }
}

/// Does it on a thread of its own and says how it went: (text, whether something is wrong).
fn start(app: AppHandle, title: &'static str, work: impl FnOnce(&Gallery, &Steps) -> Answer<(String, bool)> + Send + 'static) -> Answer<()> {
    let first = json!({"title": title, "done": 0, "of": 0, "part": 0, "left": null});
    {
        let g = app.state::<Gallery>();
        let mut now = g.job.now.lock().unwrap_or_else(PoisonError::into_inner);
        if !now.is_null() {
            return Err("One copy at a time: wait for the one that runs, or stop it.".into());
        }
        *now = first.clone();
        g.job.stop.store(false, Ordering::Relaxed);
    }
    let _ = app.emit("job", first);
    std::thread::spawn(move || {
        /// Whatever happens, the next one can start.
        struct End<'a>(&'a AppHandle);
        impl Drop for End<'_> {
            fn drop(&mut self) {
                let g = self.0.state::<Gallery>();
                g.job.set(self.0, Value::Null);
                // the window was closed meanwhile, and only this kept the app
                if !g.plain && self.0.get_webview_window("main").is_none() && !g.settings.read().unwrap().close_to_tray {
                    self.0.exit(0);
                }
            }
        }
        shell::stay_awake();
        let g = app.state::<Gallery>();
        let end = End(&app);
        let steps = Steps { app: &app, title, from: Instant::now(), said: Cell::default(), of: Cell::default(), done: Cell::default() };
        let (text, bad) = work(&g, &steps).unwrap_or_else(|e| (e, true));
        let _ = app.emit("say", json!({"text": text, "bad": bad}));
        drop(end);
    });
    Ok(())
}

#[tauri::command]
pub fn stop_job(g: State<Gallery>) {
    g.job.stop.store(true, Ordering::Relaxed);
}

fn many(n: usize) -> String {
    if n == 1 { "1 photo".into() } else { format!("{n} photos") }
}

/// How a copy went, file by file.
#[derive(Default)]
struct Tally {
    done: usize,
    bytes: u64,
    bad: usize,
    /// The first thing that went wrong, or what ended it.
    why: String,
    over: bool,
}

impl Tally {
    /// -> whether there is a point in going on. `there`: the drive it all goes to still answers.
    fn count(&mut self, name: &str, bytes: u64, r: io::Result<()>, there: impl Fn() -> bool) -> bool {
        match r {
            Ok(()) => {
                self.done += 1;
                self.bytes += bytes;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return false,
            Err(e) if e.kind() == io::ErrorKind::StorageFull => (self.why, self.over) = ("The drive is full.".into(), true),
            Err(_) if !there() => (self.why, self.over) = ("The drive is not there any more.".into(), true),
            Err(e) => {
                self.bad += 1;
                if self.why.is_empty() {
                    self.why = format!("{name}: {e}");
                }
            }
        }
        !self.over
    }

    fn tell(&self, did: &str, stopped: bool) -> (String, bool) {
        let mut l = vec![format!("{}{did}", many(self.done))];
        if self.bad > 0 {
            l.push(format!(", {} could not be", self.bad));
        }
        if stopped && !self.over {
            l.push(", then stopped".into());
        }
        l.push(".".into());
        if !self.why.is_empty() {
            l.push(format!(" {}", self.why));
        }
        (l.concat(), self.over || self.bad > 0)
    }
}

/* ---- the backup */

/// What a backup to there would do.
#[tauri::command(async)]
pub fn backup_plan(g: State<Gallery>, to: String) -> Answer<Value> {
    let (to, folders) = (PathBuf::from(to), g.settings.read().unwrap().folders.clone());
    if let Some(p) = backup::problem(&to, &folders) {
        return Err(p);
    }
    let lib = g.lib();
    let p = backup::plan(lib.photos.iter(), &to);
    Ok(json!({"count": p.todo.len(), "bytes": p.bytes, "there": p.there, "gone": p.gone, "free": shell::free(&to), "same_drive": backup::same_drive(&to, &folders)}))
}

/// Asked apart from the other settings: a drive may take its time to wake up.
#[tauri::command(async)]
pub fn backup_last(to: String) -> Option<(String, usize)> {
    backup::last(Path::new(&to))
}

#[tauri::command(async)]
pub fn backup_run(app: AppHandle, to: String) -> Answer<()> {
    start(app, "Backing up", move |g, steps| {
        let (to, s) = (PathBuf::from(to), g.settings.read().unwrap().clone());
        if let Some(p) = backup::problem(&to, &s.folders) {
            return Err(p);
        }
        let plan = backup::plan(g.lib().photos.iter(), &to);
        steps.begin(plan.todo.len(), plan.bytes);
        let mut t = Tally::default();
        for c in &plan.todo {
            let r = backup::copy(c, s.backup_check, &mut |n| steps.more(0, n));
            let name = c.from.file_name().unwrap_or_default().to_string_lossy();
            if !t.count(&name, c.bytes, r, || to.is_dir()) || !steps.more(1, 0) {
                break;
            }
        }
        let day = now()[..10].to_owned();
        if !t.over {
            if let Err(e) = backup::library(&g.edit, &to, &day) {
                t.why = format!("But {e}");
                t.over = true;
            }
        }
        backup::note(&to, &now(), t.done, t.bad, t.bytes);
        if plan.todo.is_empty() && !t.over {
            return Ok(("The library is backed up. The photos were already.".into(), false));
        }
        Ok(t.tell(" backed up", steps.stopped()))
    })
}

/* ---- the iPod */

/// iPods in disk mode, by their drive.
#[tauri::command(async)]
pub fn ipods(g: State<Gallery>) -> Vec<PathBuf> {
    match (&g.ipod, g.elsewhere) {
        (Some(d), _) => vec![d.clone()],
        // a test must never find the real one
        (None, true) => Vec::new(),
        _ => shell::drives().into_iter().filter(|d| ipod::is_one(d)).collect(),
    }
}

#[tauri::command(async)]
pub fn to_ipod(app: AppHandle, ids: Vec<i64>, drive: PathBuf) -> Answer<()> {
    if !drive.is_dir() {
        return Err("The iPod is not there any more.".into());
    }
    start(app, "Sending to the iPod", move |g, steps| {
        let lib = g.lib();
        let photos: Vec<&Photo> = ids.iter().filter_map(|&i| lib.photo(i)).filter(|p| !p.missing && !p.video).collect();
        if photos.is_empty() {
            return Err("Only photos go to the iPod, not recordings.".into());
        }
        let root = ipod::root(&drive);
        let mut known = ipod::known(&root);
        let new: Vec<&&Photo> = photos.iter().filter(|p| known.insert(ipod::name(p).to_lowercase())).collect();
        let there = photos.len() - new.len();
        if new.is_empty() {
            return Ok((if there == 1 { "It is on the iPod already.".into() } else { format!("All {there} are on the iPod already.") }, false));
        }
        steps.begin(new.len(), 0);
        let mut t = Tally::default();
        for p in new {
            let r = ipod::small(&g.thumbs, p).map_err(io::Error::other).and_then(|jpg| ipod::put(&root, p, &jpg));
            if !t.count(&p.name, 0, r, || drive.is_dir()) || !steps.more(1, 0) {
                break;
            }
        }
        let (text, bad) = t.tell(" sent to the iPod", steps.stopped());
        let there = match there {
            0 => String::new(),
            1 => " 1 was there already.".into(),
            n => format!(" {n} were there already."),
        };
        Ok((format!("{text}{there}{}", if t.over { "" } else { " Eject it before you unplug it." }), bad))
    })
}

/* ---- the headset */

fn adb(g: &Gallery) -> Answer<Adb> {
    if let Some(a) = Adb::there() {
        return Ok(a);
    }
    let none = "no adb";
    // tests only talk to a server of their own
    let exe = if g.elsewhere { None } else { headset::program(&g.settings.read().unwrap().adb) }.ok_or(none)?;
    shell::run_hidden(&exe, &["start-server"], Duration::from_secs(20));
    Adb::there().ok_or_else(|| format!("{} did not start.", exe.display()))
}

/// The first headset with photos on it, and those the library never had.
fn look(g: &Gallery) -> Answer<(Adb, Device, Vec<Shot>, usize)> {
    let says = |e: io::Error| format!("The headset did not answer: {e}");
    let a = adb(g)?;
    let mut l = headset::choose(a.devices().map_err(says)?)?;
    let mut shots = Vec::new();
    let mut at = 0;
    for (i, d) in l.iter().enumerate() {
        shots = a.shots(d).map_err(says)?;
        if !shots.is_empty() {
            at = i;
            break;
        }
    }
    let lib = g.lib();
    // also the ones that were converted to JPG since, and the ones thrown away here
    let known: HashSet<String> = lib.photos.iter().map(|p| headset::stem(&p.name)).collect();
    let all = shots.len();
    shots.retain(|s| !known.contains(&headset::stem(&s.name)));
    let old = all - shots.len();
    Ok((a, l.swap_remove(at), shots, old))
}

fn first_folder(g: &Gallery) -> Answer<PathBuf> {
    let f = g.settings.read().unwrap().folders.first().cloned().ok_or("Add a photo folder first.")?;
    if f.is_dir() { Ok(f) } else { Err(format!("{} is not there at the moment.", f.display())) }
}

#[tauri::command(async)]
pub fn headset_look(g: State<Gallery>) -> Answer<Value> {
    let to = first_folder(&g)?;
    let (_, d, shots, old) = look(&g)?;
    Ok(json!({"model": d.model, "count": shots.len(), "old": old, "bytes": shots.iter().map(|s| s.bytes).sum::<u64>(), "to": to}))
}

#[tauri::command(async)]
pub fn headset_run(app: AppHandle) -> Answer<()> {
    start(app, "Copying from the headset", |g, steps| {
        let to = first_folder(g)?;
        let (a, d, shots, _) = look(g)?;
        steps.begin(shots.len(), shots.iter().map(|s| s.bytes).sum());
        let mut t = Tally::default();
        for s in &shots {
            let r = a.pull(&d, s, &to.join(s.month()), &mut |n| steps.more(0, n)).map(drop);
            if !t.count(&s.name, s.bytes, r, || to.is_dir()) || !steps.more(1, 0) {
                break;
            }
        }
        g.changed(true);
        Ok(t.tell(" copied from the headset", steps.stopped()))
    })
}
