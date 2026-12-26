//! Keeping the library up to date with the disk and VRChat's logs: scanner.py. One pass takes in new
//! files, reads what the logs gained, matches photos to sessions, and looks into new pictures.
//! Only differences are written, so a pass with no news leaves the database alone.

use crate::{
    library::{Library, Settings, DB_NAME},
    log::{self, Matcher, Reader},
    meta, scan, sig,
    thumbs::{self, Look},
    write::{Answer, Writer},
};
use rusqlite::{params, Connection, OptionalExtension};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{atomic::{AtomicUsize, Ordering}, mpsc},
    time::{Duration, SystemTime},
};

/// imaging.META_VERSION
const META_VERSION: &str = "2";

/// The Python app holds its lock file open for as long as it runs. While it does, it is the one that
/// indexes, and we only read along.
pub fn other_app(dir: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARING_VIOLATION: i32 = 32;
    let lock = dir.join("vrgallery.lock");
    // gone when it quit; left behind but not held when it crashed
    lock.exists() && fs::OpenOptions::new().write(true).share_mode(7).open(lock).is_err_and(|e| e.raw_os_error() == Some(SHARING_VIOLATION))
}

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub new: usize,
    /// Something was written.
    pub changed: bool,
    /// A file was too young to be read: look again soon.
    pub again: bool,
}

pub struct Indexer<'a> {
    dir: PathBuf,
    logs: PathBuf,
    edit: &'a Writer,
    /// The log still growing, read up to where it was.
    live: Option<Reader>,
    /// Once per start: thumbnails that are missing, instances that were lost.
    mended: bool,
    /// Pictures that could not be read, at that size: not again until the next start.
    bad: HashSet<(i64, u64)>,
}

type Say<'s> = &'s (dyn Fn(&str, usize, usize) + Sync);

/// Below everything else on this PC: games come first.
fn step_back() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }
    const BACKGROUND_BEGIN: i32 = 0x0001_0000;
    unsafe { SetThreadPriority(GetCurrentThread(), BACKGROUND_BEGIN) };
}

impl<'a> Indexer<'a> {
    pub fn new(dir: &Path, logs: &Path, edit: &'a Writer) -> Self {
        Indexer { dir: dir.to_owned(), logs: logs.to_owned(), edit, live: None, mended: false, bad: HashSet::new() }
    }

    fn read<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Answer<T> {
        self.edit.read(f)
    }

    pub fn pass(&mut self, settings: &Settings, look: &scan::Scan, say: Say) -> Answer<Report> {
        let mut out = Report::default();
        if !self.dir.join(DB_NAME).is_file() {
            return Ok(out);
        }
        let lib = Library::load(&self.dir)?;
        self.files(&lib, look, &mut out)?;
        let logs = self.logs(&mut out, say)?;
        if out.new > 0 || logs || !self.mended {
            self.sessions(settings, &mut out)?;
        }
        if !self.mended {
            self.old_stories(&mut out, say)?;
        }
        self.pictures(&mut out, say)?;
        self.faces(&mut out, say)?;
        self.mended = true;
        Ok(out)
    }

    /// New, changed, gone and returned files.
    fn files(&mut self, lib: &Library, look: &scan::Scan, out: &mut Report) -> Answer<()> {
        let known: HashMap<String, &crate::Photo> = lib.photos.iter().map(|p| (p.path.to_lowercase(), p)).collect();
        let here: HashSet<String> = look.files.iter().map(|f| f.path.to_lowercase()).collect();
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs_f64();
        let (mut put, mut flip) = (Vec::new(), Vec::new());
        for f in &look.files {
            let old = known.get(&f.path.to_lowercase());
            if old.is_some_and(|p| p.size == f.size && (p.mtime - f.mtime).abs() < 1.0) {
                continue;
            }
            if (0.0..2.0).contains(&(now - f.mtime)) {
                out.again = true; // VRChat may still be writing it
                continue;
            }
            if !Path::new(&f.path).is_file() {
                continue; // recycled since that look
            }
            out.new += usize::from(old.is_none());
            // the path as the library has it, whatever the case on disk
            put.push((old.map_or(f.path.as_str(), |p| p.path.as_str()), f));
        }
        for (low, p) in &known {
            let under = look.roots.iter().any(|r| low.strip_prefix(r.as_str()).is_some_and(|x| x.starts_with(['\\', '/'])));
            // the look may be older than what was just recycled or brought back: ask the disk again
            if under && here.contains(low) == p.missing && Path::new(&p.path).is_file() == p.missing {
                flip.push((p.id, !p.missing));
            }
        }
        if put.is_empty() && flip.is_empty() {
            return Ok(());
        }
        out.changed = true;
        self.edit.change(|t| {
            let mut q = t.prepare(
                "INSERT INTO photos(path, folder, filename, taken_at, day, filesize, mtime, is_video) VALUES(?1,?2,?3,?4,?5,?6,?7,?8) \
                 ON CONFLICT(path) DO UPDATE SET filesize=?6, mtime=?7, taken_at=?4, day=?5, is_video=?8, missing=0, deleted_at=NULL, scanned=0",
            )?;
            for (path, f) in &put {
                let p = Path::new(path);
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                let taken = meta::shot_time(&name).unwrap_or_else(|| meta::local_time(f.mtime));
                let folder = p.parent().unwrap_or(p).to_string_lossy();
                q.execute(params![path, folder, name, taken, &taken[..10], f.size as i64, f.mtime, i64::from(scan::is_video(&name))])?;
            }
            let mut q = t.prepare("UPDATE photos SET missing=?1, deleted_at=CASE WHEN ?1 THEN deleted_at END WHERE id=?2")?;
            for (id, missing) in &flip {
                q.execute(params![i64::from(*missing), id])?;
            }
            Ok(())
        })
    }

    /// Sessions out of every log that changed. -> whether there was anything new
    fn logs(&mut self, out: &mut Report, say: Say) -> Answer<bool> {
        let (state, version) = self.read(|db| {
            let mut state = HashMap::new();
            let mut q = db.prepare("SELECT file, size FROM logs")?;
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? {
                state.insert(r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?.unwrap_or(-1));
            }
            Ok((state, get_meta(db, "log_parser_version")?))
        })?;
        let again = version.as_deref() != Some(log::VERSION);
        let files = log::find(&self.logs);
        let mut me = BTreeSet::new();
        let mut any = false;
        for (i, path) in files.iter().enumerate() {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let Ok(m) = fs::metadata(path) else { continue };
            if !again && state.get(&name) == Some(&(m.len() as i64)) {
                continue;
            }
            say("Reading VRChat's logs", i + 1, files.len());
            let mut r = self.live.take_if(|r| r.path == *path).unwrap_or_else(|| Reader::new(path));
            if r.read_on().is_err() {
                continue;
            }
            let log = r.so_far();
            let at = m.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).unwrap_or_default().as_secs_f64();
            self.keep_log(&name, m.len(), at, &log)?;
            me.extend(log.me);
            any = true;
            if i + 1 == files.len() {
                self.live = Some(r);
            }
        }
        if again {
            self.edit.change(|t| set_meta(t, "log_parser_version", log::VERSION))?;
        }
        let known = self.read(own_names)?;
        if !me.is_subset(&known) {
            let all: Vec<_> = me.union(&known).collect();
            self.edit.change(|t| set_meta(t, OWN_NAMES, &serde_json::json!(all).to_string()))?;
        }
        out.changed |= any;
        Ok(any)
    }

    fn keep_log(&self, name: &str, size: u64, mtime: f64, log: &log::Log) -> Answer<()> {
        self.edit.change(|t| {
            t.execute("DELETE FROM session_players WHERE session_id IN (SELECT id FROM sessions WHERE log_file=?1)", [name])?;
            t.execute("DELETE FROM sessions WHERE log_file=?1", [name])?;
            t.execute("DELETE FROM avatar_events WHERE log_file=?1", [name])?;
            let mut q = t.prepare("INSERT OR IGNORE INTO avatar_events(log_file, at, player, avatar) VALUES(?1,?2,?3,?4)")?;
            for (at, who, avatar) in &log.avatars {
                q.execute(params![name, at, who, avatar])?;
            }
            let mut s = t.prepare("INSERT INTO sessions(log_file, world_id, world_name, start_at, end_at, instance_type, region) VALUES(?1,?2,?3,?4,?5,?6,?7)")?;
            let mut p = t.prepare("INSERT INTO session_players(session_id, name, user_id, join_at, leave_at) VALUES(?1,?2,?3,?4,?5)")?;
            for x in &log.sessions {
                s.execute(params![name, x.world_id, x.world, x.start, x.end, x.instance, x.region])?;
                let id = t.last_insert_rowid();
                for y in &x.players {
                    p.execute(params![id, y.name, y.user, y.join, y.leave])?;
                }
            }
            t.execute("INSERT INTO logs(file, size, mtime) VALUES(?1,?2,?3) ON CONFLICT(file) DO UPDATE SET size=?2, mtime=?3", params![name, size as i64, mtime])?;
            Ok(())
        })
    }

    /// Photos meet sessions. What a photo's own file says about the world, the people and the instance
    /// stays; the session and the avatar only the logs know.
    fn sessions(&self, settings: &Settings, out: &mut Report) -> Answer<()> {
        let (sessions, avatars, photos, people) = self.read(|db| {
            let mut sessions = Vec::new();
            let mut at = HashMap::new();
            let mut q = db.prepare("SELECT id, world_id, world_name, start_at, end_at, instance_type, region FROM sessions WHERE start_at IS NOT NULL ORDER BY start_at")?;
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? {
                let s = |i| r.get::<_, Option<String>>(i).map(Option::unwrap_or_default);
                at.insert(r.get::<_, i64>(0)?, sessions.len());
                sessions.push(log::Session { id: r.get(0)?, file: String::new(), world_id: s(1)?, world: s(2)?, start: s(3)?, end: s(4)?, instance: s(5)?, region: s(6)?, players: Vec::new() });
            }
            let mut q = db.prepare("SELECT session_id, name, user_id, join_at, leave_at FROM session_players WHERE join_at IS NOT NULL ORDER BY rowid")?;
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? {
                if let Some(&i) = at.get(&r.get::<_, i64>(0)?) {
                    sessions[i].players.push(log::Stay { name: r.get(1)?, user: r.get(2)?, join: r.get(3)?, leave: r.get(4)? });
                }
            }
            let mut avatars = Vec::new();
            let mut me = own_names(db)?;
            me.extend(settings.self_names.iter().cloned());
            let mut q = db.prepare("SELECT at, avatar FROM avatar_events WHERE player=?1")?;
            for n in &me {
                avatars.extend(q.query_map([n], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<(String, String)>>>()?);
            }
            let mut photos = Vec::new();
            let mut q = db.prepare("SELECT id, taken_at, COALESCE(meta_source,'none'), session_id, avatar_name, COALESCE(instance_type,''), COALESCE(region,''), world_id, world_name \
                                    FROM photos WHERE missing=0 AND taken_at IS NOT NULL")?;
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? {
                photos.push(Known {
                    id: r.get(0)?, taken: r.get(1)?, source: r.get(2)?,
                    now: Place { session: r.get(3)?, avatar: r.get(4)?, instance: r.get(5)?, region: r.get(6)?, world_id: r.get(7)?, world: r.get(8)? },
                });
            }
            let mut people: HashMap<i64, Vec<String>> = HashMap::new();
            let mut q = db.prepare("SELECT photo_id, name FROM photo_players WHERE photo_id IN (SELECT id FROM photos WHERE meta_source IS NULL OR meta_source IN ('none','log')) ORDER BY name")?;
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? {
                people.entry(r.get(0)?).or_default().push(r.get(1)?);
            }
            Ok((sessions, avatars, photos, people))
        })?;
        let m = Matcher::new(sessions, avatars);
        let own = |s: &str| s == "vrcx" || s == "vrchat";
        let mut todo = Vec::new();
        for p in &photos {
            let Some(t) = log::millis(&p.taken) else { continue };
            let hit = m.at(t);
            let mut want = p.now.clone();
            want.session = hit.as_ref().map(|x| x.0.id);
            if m.knows_avatars() {
                want.avatar = hit.as_ref().and_then(|_| m.avatar(t)).map(str::to_owned);
            }
            let (mut source, mut who) = (p.source.as_str(), None);
            if own(source) {
                if let Some((s, _)) = hit.as_ref().filter(|(s, _)| want.instance.is_empty() && !s.instance.is_empty()) {
                    (want.instance, want.region) = (s.instance.clone(), s.region.clone());
                }
            } else {
                let s = hit.as_ref().map(|x| x.0);
                source = if s.is_some() { "log" } else { "none" };
                (want.instance, want.region) = s.map(|s| (s.instance.clone(), s.region.clone())).unwrap_or_default();
                (want.world_id, want.world) = (s.map(|s| s.world_id.clone()), s.map(|s| s.world.clone()));
                let there = hit.map(|x| x.1).unwrap_or_default();
                let mut names: Vec<&str> = there.iter().map(|x| x.0).collect();
                names.sort_unstable();
                if people.get(&p.id).map(Vec::as_slice).unwrap_or_default() != names {
                    who = Some(there);
                }
            }
            if want != p.now || source != p.source || who.is_some() {
                todo.push((p.id, want, source, who));
            }
        }
        if todo.is_empty() {
            return Ok(());
        }
        out.changed = true;
        self.edit.change(|t| {
            let mut q = t.prepare("UPDATE photos SET session_id=?2, avatar_name=?3, instance_type=?4, region=?5, world_id=?6, world_name=?7, meta_source=?8 WHERE id=?1")?;
            for (id, w, source, who) in &todo {
                q.execute(params![id, w.session, w.avatar, w.instance, w.region, w.world_id, w.world, source])?;
                if let Some(who) = who {
                    let l: Vec<(&str, Option<&str>)> = who.clone();
                    set_people(t, *id, l.into_iter())?;
                }
            }
            Ok(())
        })
    }

    /// Photos whose file knows more than the library: the instance used to get lost whenever VRChat had
    /// already deleted the log, and an older parser read less.
    fn old_stories(&self, out: &mut Report, say: Say) -> Answer<()> {
        let (all, todo) = self.read(|db| {
            let all = get_meta(db, "photo_meta_version")?.as_deref() != Some(META_VERSION);
            let sql = if all { "SELECT id, path FROM photos WHERE missing=0 AND is_video=0 AND scanned=1" } else {
                "SELECT id, path FROM photos WHERE missing=0 AND is_video=0 AND meta_source IN ('vrcx','vrchat') AND COALESCE(instance_type,'')=''"
            };
            let l: Vec<(i64, String)> = db.prepare(sql)?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            Ok((all, l))
        })?;
        let mut found = Vec::new();
        for (i, (id, path)) in todo.iter().enumerate() {
            if i % 100 == 0 {
                say("Reading what photos say about themselves", i, todo.len());
            }
            let m = meta::read(Path::new(path));
            if m.source != "none" && (all || !m.instance.is_empty()) {
                found.push((*id, m));
            }
        }
        if found.is_empty() && !all {
            return Ok(());
        }
        out.changed = true;
        self.edit.change(|t| {
            for (id, m) in &found {
                if all { keep_story(t, *id, m)? } else { t.execute("UPDATE photos SET instance_type=?1, region=?2 WHERE id=?3", params![m.instance, m.region, id]).map(drop)? }
            }
            set_meta(t, "photo_meta_version", META_VERSION)
        })
    }

    /// New pictures get looked into: size, thumbnail, brightness, a fingerprint for finding doubles, and
    /// their own story. The newest first.
    fn pictures(&mut self, out: &mut Report, say: Say) -> Answer<()> {
        let mended = self.mended;
        let mut todo: Vec<(i64, String, u64, f64, bool)> = self.read(|db| {
            let sql = format!("SELECT id, path, filesize, mtime, scanned FROM photos WHERE missing=0 AND is_video=0 {} ORDER BY taken_at DESC", if mended { "AND scanned=0" } else { "" });
            let l = db.prepare(&sql)?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u64, r.get::<_, Option<f64>>(3)?.unwrap_or(0.0), r.get::<_, i64>(4)? != 0)))?.collect::<rusqlite::Result<_>>()?;
            Ok(l)
        })?;
        let folder = self.dir.join("thumbs");
        let file = |path: &str, mtime: f64, size: u64| folder.join(thumbs::key(path, mtime, size) + ".jpg");
        todo.retain(|(id, path, size, mtime, scanned)| !self.bad.contains(&(*id, *size)) && (!scanned || !file(path, *mtime, *size).is_file()));
        if todo.is_empty() {
            return Ok(());
        }
        out.changed = true;
        let _ = fs::create_dir_all(&folder);
        let next = AtomicUsize::new(0);
        let (tx, rx) = mpsc::sync_channel::<((i64, u64), Option<Look>, meta::Meta)>(32);
        let (edit, bad) = (self.edit, &mut self.bad);
        std::thread::scope(|s| {
            for _ in 0..3 {
                let (tx, next, todo, file) = (tx.clone(), &next, &todo, &file);
                s.spawn(move || {
                    step_back();
                    while let Some((id, path, size, mtime, _)) = todo.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let p = Path::new(path);
                        // a picture that makes a decoder panic costs that picture, not the pass
                        let look = std::panic::catch_unwind(|| thumbs::look(p)).ok().and_then(Result::ok);
                        let look = look.filter(|l| thumbs::keep(&file(path, *mtime, *size), &l.jpeg).is_ok());
                        if tx.send(((*id, *size), look, meta::read(p))).is_err() {
                            return;
                        }
                    }
                });
            }
            drop(tx);
            let mut done = 0;
            while let Ok(first) = rx.recv() {
                let mut some = vec![first];
                while let Ok(x) = rx.recv_timeout(Duration::from_millis(60)) {
                    some.push(x);
                    if some.len() >= 24 {
                        break;
                    }
                }
                done += some.len();
                say("Looking at new photos", done, todo.len());
                edit.change(|t| {
                    for ((id, _), look, story) in &some {
                        let (w, h) = look.as_ref().map_or((0, 0), |l| (l.width, l.height));
                        t.execute("UPDATE photos SET width=?1, height=?2, luma=?3, dhash=?4, scanned=1 WHERE id=?5", params![w, h, look.as_ref().map(|l| l.luma), look.as_ref().map(|l| &l.dhash), id])?;
                        if story.source != "none" {
                            keep_story(t, *id, story)?;
                        }
                    }
                    Ok(())
                })?;
                bad.extend(some.iter().filter(|x| x.1.is_none()).map(|x| x.0));
            }
            Ok(())
        })
    }

    /// Colour fingerprints of boxes that have none yet.
    fn faces(&self, out: &mut Report, say: Say) -> Answer<()> {
        let todo: Vec<(i64, String, [f64; 4], String)> = self.read(|db| {
            let l = db.prepare("SELECT t.photo_id, t.name, t.x, t.y, COALESCE(t.w,0), COALESCE(t.h,0), p.path FROM photo_tags t JOIN photos p ON p.id=t.photo_id WHERE t.sig IS NULL AND p.missing=0 ORDER BY t.photo_id LIMIT 500")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, [r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?], r.get(6)?)))?.collect::<rusqlite::Result<_>>()?;
            Ok(l)
        })?;
        if todo.is_empty() {
            return Ok(());
        }
        out.changed = true;
        let mut last = (0, None);
        let mut done = Vec::new();
        for (i, (id, name, frame, path)) in todo.iter().enumerate() {
            say("Learning the names in your photos", i, todo.len());
            if last.0 != *id {
                last = (*id, image::ImageReader::open(path).ok().and_then(|r| r.with_guessed_format().ok()?.decode().ok()).map(|i| i.to_rgb8()));
            }
            // one that cannot be made is stored empty, or every pass would try again
            done.push((last.1.as_ref().and_then(|img| sig::signature(img, *frame)).unwrap_or_default(), id, name));
        }
        self.edit.change(|t| {
            let mut q = t.prepare("UPDATE photo_tags SET sig=?1 WHERE photo_id=?2 AND name=?3")?;
            for d in &done {
                q.execute(params![d.0, d.1, d.2])?;
            }
            Ok(())
        })
    }
}

#[derive(Clone, PartialEq)]
struct Place {
    session: Option<i64>,
    avatar: Option<String>,
    instance: String,
    region: String,
    world_id: Option<String>,
    world: Option<String>,
}

struct Known {
    id: i64,
    taken: String,
    source: String,
    now: Place,
}

fn some(s: &str) -> Option<&str> {
    (!s.is_empty()).then_some(s)
}

/// Database.set_meta_photo
fn keep_story(t: &Connection, id: i64, m: &meta::Meta) -> rusqlite::Result<()> {
    t.execute(
        "UPDATE photos SET world_id=?1, world_name=?2, meta_source=?3, author_name=?4, author_id=?5 WHERE id=?6",
        params![some(&m.world_id), some(&m.world), m.source, some(&m.author), some(&m.author_id), id],
    )?;
    if !m.instance.is_empty() {
        t.execute("UPDATE photos SET instance_type=?1, region=?2 WHERE id=?3", params![m.instance, m.region, id])?;
    }
    set_people(t, id, m.players.iter().zip(&m.users).map(|(n, u)| (n.as_str(), some(u))))
}

fn set_people<'p>(t: &Connection, id: i64, people: impl Iterator<Item = (&'p str, Option<&'p str>)>) -> rusqlite::Result<()> {
    t.execute("DELETE FROM photo_players WHERE photo_id=?1", [id])?;
    let mut q = t.prepare_cached("INSERT OR IGNORE INTO photo_players(photo_id, name, user_id) VALUES(?1,?2,?3)")?;
    for (name, user) in people {
        q.execute(params![id, name, user])?;
    }
    Ok(())
}

/// Everyone who logged in on this PC, as far as the logs told; the settings have only the ones the
/// Python app wrote there.
pub const OWN_NAMES: &str = "own_names";

fn own_names(db: &Connection) -> rusqlite::Result<BTreeSet<String>> {
    // (Library reads the same)
    Ok(get_meta(db, OWN_NAMES)?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default())
}

fn get_meta(db: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    db.query_row("SELECT value FROM meta WHERE key=?1", [key], |r| r.get(0)).optional()
}

fn set_meta(t: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    t.execute("INSERT INTO meta(key, value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", [key, value]).map(drop)
}
