//! The library in memory: every photo, who was there, the albums.

use crate::log::{Session, Stay};
use rusqlite::{types::ValueRef, Connection, OptionalExtension, Row};
use std::{
    collections::HashMap,
    fs,
    hash::{Hash, Hasher},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, SystemTime},
};

pub const DB_NAME: &str = "vrgallery.db";

/// Where the Python app keeps the library.
pub fn default_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("VRGallery")
}

/// The part of config.json this app follows. Never written back.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub folders: Vec<PathBuf>,
    pub self_names: Vec<String>,
    pub accent: String,
    pub palette: String,
    pub thumb_px: u32,
    pub sort_desc: bool,
    /// Copying one photo: at most this many pixels a side; 0 leaves it as it is.
    pub copy_px: u32,
}

impl Settings {
    pub fn load(dir: &Path) -> Self {
        let v: serde_json::Value = fs::read(dir.join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let list = |k: &str| -> Vec<String> {
            let items = v[k].as_array().map(Vec::as_slice).unwrap_or_default();
            items.iter().filter_map(|x| x.as_str()).filter(|s| !s.is_empty()).map(str::to_owned).collect()
        };
        let mut folders: Vec<PathBuf> = list("folders").into_iter().map(PathBuf::from).collect();
        if folders.is_empty() {
            let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
            folders.extend(Some(home.join("Pictures").join("VRChat")).filter(|p| p.is_dir()));
        }
        Settings {
            folders,
            self_names: list("self_names"),
            accent: v["accent"].as_str().unwrap_or("vrblue").to_owned(),
            palette: v["palette"].as_str().unwrap_or("midnight").to_owned(),
            thumb_px: v["thumb_px"].as_u64().unwrap_or(176).clamp(100, 480) as u32,
            sort_desc: v["sort_desc"].as_bool().unwrap_or(true),
            copy_px: if v["copy_mode"] == "original" { 0 } else { v["copy_max_px"].as_u64().unwrap_or(2560).clamp(64, 16384) as u32 },
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Photo {
    /// The database's id; negative for a file on disk the library has not indexed yet.
    pub id: i64,
    pub path: String,
    pub name: String,
    pub taken: String,
    pub day: String,
    pub width: u32,
    pub height: u32,
    pub size: u64,
    pub mtime: f64,
    pub world_id: String,
    pub world: String,
    pub source: String,
    pub favorite: bool,
    pub rating: u8,
    pub avatar: String,
    pub session: i64,
    pub instance: String,
    pub region: String,
    pub video: bool,
    pub author: String,
    /// Indexes into Library::names.
    pub players: Vec<u32>,
    pub tags: Vec<u32>,
    /// Where each of `tags` is: x, y, width, height in fractions of the picture.
    pub frames: Vec<[f64; 4]>,
    pub albums: Vec<i64>,
    pub missing: bool,
    /// When the app put it in the Recycle Bin.
    pub deleted: String,
    /// Average brightness, 0 to 255, and the fingerprint for finding doubles; None until looked into.
    pub luma: Option<f64>,
    pub dhash: Option<u64>,
}

impl Photo {
    pub fn in_bin(&self) -> bool {
        self.missing && !self.deleted.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Album {
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Default)]
pub struct Library {
    /// Oldest first, by (taken, id).
    pub photos: Vec<Photo>,
    pub albums: Vec<Album>,
    pub names: Vec<String>,
    /// From VRChat's logs.
    pub sessions: Vec<Session>,
    /// Avatar changes: (when, who, avatar).
    pub worn: Vec<(String, String, String)>,
    /// User id -> the name the latest photo has them under.
    pub known_as: HashMap<String, u32>,
    /// Who logged in on this PC.
    pub own: Vec<String>,
    name_ids: HashMap<String, u32>,
    by_id: HashMap<i64, usize>,
}

impl Library {
    /// Read the library in `dir`. The folder itself is only ever copied from.
    pub fn load(dir: &Path) -> Result<Self, String> {
        if !dir.join(DB_NAME).is_file() {
            return Err(format!("There is no VR Gallery library in {}", dir.display()));
        }
        let mut last = String::new();
        for _ in 0..6 {
            // copied while the app was writing? then the stamp moved, or the check says so
            let before = stamp(dir);
            let copy = Snapshot::of(dir).map_err(|e| format!("The library could not be read: {e}"))?;
            if stamp(dir) == before {
                match copy.read() {
                    Ok(lib) => return Ok(lib),
                    Err(e) => last = e,
                }
            }
            drop(copy);
            std::thread::sleep(Duration::from_millis(80));
        }
        Err(if last.is_empty() { "The library is busy, try again in a moment.".into() } else { last })
    }

    pub fn photo(&self, id: i64) -> Option<&Photo> {
        self.by_id.get(&id).map(|&i| &self.photos[i])
    }

    /// Photos that can be asked for by an earlier number too (until the next `sort`).
    pub fn also(&mut self, became: &HashMap<i64, i64>) {
        for (was, now) in became {
            if let Some(&i) = self.by_id.get(now) {
                self.by_id.insert(*was, i);
            }
        }
    }

    pub fn name_id(&mut self, name: &str) -> u32 {
        if let Some(&i) = self.name_ids.get(name) {
            return i;
        }
        let i = self.names.len() as u32;
        self.names.push(name.to_owned());
        self.name_ids.insert(name.to_owned(), i);
        i
    }

    pub fn find_name(&self, name: &str) -> Option<u32> {
        self.name_ids.get(name).copied()
    }

    /// After photos were added or dropped: the order and the id index.
    pub fn sort(&mut self) {
        self.photos.sort_by(|a, b| a.taken.cmp(&b.taken).then(a.id.cmp(&b.id)));
        self.by_id = self.photos.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
    }

    pub fn visible(&self) -> impl Iterator<Item = &Photo> {
        self.photos.iter().filter(|p| !p.missing)
    }

    /// Changes when anything the window shows does.
    pub fn fingerprint(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for p in self.visible() {
            (p.id, p.favorite, p.rating, p.size, p.mtime as i64, &p.world, &p.avatar).hash(&mut h);
            (&p.instance, &p.players, &p.tags, &p.albums).hash(&mut h);
            p.frames.iter().flatten().for_each(|v| v.to_bits().hash(&mut h));
        }
        for p in self.photos.iter().filter(|p| p.in_bin()) {
            (p.id, &p.deleted).hash(&mut h);
        }
        for a in &self.albums {
            (a.id, &a.name).hash(&mut h);
        }
        h.finish()
    }
}

/// What the database looks like from outside: enough to notice any commit or checkpoint.
#[derive(PartialEq, Clone, Debug)]
pub struct Stamp(Vec<(u64, Option<SystemTime>, Vec<u8>)>);

pub fn stamp(dir: &Path) -> Stamp {
    // the start of each file holds SQLite's own change counter (database) and salt (log)
    let one = |name: String| {
        let Ok(mut f) = fs::File::open(dir.join(name)) else { return (0, None, Vec::new()) };
        let (len, at) = f.metadata().map_or((0, None), |m| (m.len(), m.modified().ok()));
        let mut head = Vec::new();
        let _ = f.seek(SeekFrom::Start(0));
        let _ = f.take(100).read_to_end(&mut head);
        (len, at, head)
    };
    Stamp(vec![one(DB_NAME.into()), one(format!("{DB_NAME}-wal"))])
}

/// A private copy of the database, gone again when dropped.
struct Snapshot(PathBuf);

impl Snapshot {
    fn of(dir: &Path) -> std::io::Result<Self> {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let to = std::env::temp_dir().join(format!("vrgallery-read-{}-{n}", std::process::id()));
        fs::create_dir_all(&to)?;
        let copy = Snapshot(to);
        fs::copy(dir.join(DB_NAME), copy.0.join(DB_NAME))?;
        let wal = format!("{DB_NAME}-wal");
        if fs::metadata(dir.join(&wal)).is_ok_and(|m| m.len() > 0) {
            fs::copy(dir.join(&wal), copy.0.join(&wal))?;
        }
        Ok(copy)
    }

    fn read(&self) -> Result<Library, String> {
        let db = Connection::open(self.0.join(DB_NAME)).map_err(|e| e.to_string())?;
        let ok: String = db.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        if ok != "ok" {
            return Err(format!("The library's copy is damaged: {ok}"));
        }
        read(&db).map_err(|e| format!("The library could not be read ({e}). Open it once with VR Gallery 2.24 or newer."))
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(r: &Row, i: usize) -> rusqlite::Result<String> {
    Ok(match r.get_ref(i)? {
        ValueRef::Text(b) => String::from_utf8_lossy(b).into_owned(),
        _ => String::new(),
    })
}

fn int(r: &Row, i: usize) -> rusqlite::Result<i64> {
    Ok(match r.get_ref(i)? {
        ValueRef::Integer(n) => n,
        ValueRef::Real(x) => x as i64,
        _ => 0,
    })
}

fn read(db: &Connection) -> rusqlite::Result<Library> {
    let mut lib = Library::default();
    let mut q = db.prepare(
        "SELECT id, path, filename, taken_at, day, width, height, filesize, mtime, world_id, world_name, \
         meta_source, favorite, rating, avatar_name, session_id, instance_type, region, is_video, \
         author_name, missing, deleted_at, luma, dhash FROM photos",
    )?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        lib.photos.push(Photo {
            id: int(r, 0)?,
            path: text(r, 1)?,
            name: text(r, 2)?,
            taken: text(r, 3)?,
            day: text(r, 4)?,
            width: int(r, 5)?.max(0) as u32,
            height: int(r, 6)?.max(0) as u32,
            size: int(r, 7)?.max(0) as u64,
            mtime: r.get::<_, Option<f64>>(8)?.unwrap_or(0.0),
            world_id: text(r, 9)?,
            world: text(r, 10)?,
            source: text(r, 11)?,
            favorite: int(r, 12)? == 1,
            rating: int(r, 13)?.clamp(0, 5) as u8,
            avatar: text(r, 14)?,
            session: int(r, 15)?,
            instance: text(r, 16)?,
            region: text(r, 17)?,
            video: int(r, 18)? == 1,
            author: text(r, 19)?,
            missing: int(r, 20)? != 0,
            deleted: text(r, 21)?,
            luma: r.get::<_, Option<f64>>(22).unwrap_or(None),
            dhash: u64::from_str_radix(&text(r, 23)?, 16).ok(),
            ..Default::default()
        });
    }
    lib.sort();

    let mut seen: HashMap<String, String> = HashMap::new();
    for (sql, tags) in [
        ("SELECT photo_id, name, user_id FROM photo_players ORDER BY rowid", false),
        ("SELECT photo_id, name, x, y, w, h FROM photo_tags ORDER BY id", true),
    ] {
        let mut q = db.prepare(sql)?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let (pid, name) = (int(r, 0)?, text(r, 1)?);
            if let Some(&i) = lib.by_id.get(&pid) {
                let n = lib.name_id(&name);
                let p = &mut lib.photos[i];
                if tags {
                    let mut frame = [0.0; 4];
                    for (k, v) in frame.iter_mut().enumerate() {
                        *v = r.get::<_, Option<f64>>(k + 2)?.unwrap_or(0.0);
                    }
                    p.tags.push(n);
                    p.frames.push(frame);
                } else {
                    p.players.push(n);
                    let user = text(r, 2)?;
                    if !user.is_empty() && !p.missing {
                        let latest = seen.entry(user.clone()).or_default();
                        if p.taken >= *latest {
                            latest.clone_from(&p.taken);
                            lib.known_as.insert(user, n);
                        }
                    }
                }
            }
        }
    }
    let mut q = db.prepare("SELECT id, name FROM albums ORDER BY name COLLATE NOCASE")?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        lib.albums.push(Album { id: int(r, 0)?, name: text(r, 1)? });
    }
    let mut q = db.prepare("SELECT photo_id, album_id FROM album_photos")?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        if let Some(&i) = lib.by_id.get(&int(r, 0)?) {
            let album = int(r, 1)?;
            lib.photos[i].albums.push(album);
        }
    }

    let some = |r: &Row, i: usize| text(r, i).map(|t| Some(t).filter(|t| !t.is_empty()));
    let mut at = HashMap::new();
    let mut q = db.prepare("SELECT id, log_file, world_id, world_name, start_at, COALESCE(end_at, start_at), instance_type, region FROM sessions WHERE start_at IS NOT NULL ORDER BY start_at")?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        at.insert(int(r, 0)?, lib.sessions.len());
        lib.sessions.push(Session {
            id: int(r, 0)?,
            file: text(r, 1)?,
            world_id: text(r, 2)?,
            world: text(r, 3)?,
            start: text(r, 4)?,
            end: text(r, 5)?,
            instance: text(r, 6)?,
            region: text(r, 7)?,
            players: Vec::new(),
        });
    }
    let mut q = db.prepare("SELECT session_id, name, user_id, join_at, leave_at FROM session_players ORDER BY rowid")?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        if let Some(&i) = at.get(&int(r, 0)?) {
            let name = text(r, 1)?;
            lib.name_id(&name);
            lib.sessions[i].players.push(Stay { name, user: some(r, 2)?, join: text(r, 3)?, leave: some(r, 4)? });
        }
    }
    let mut q = db.prepare("SELECT at, player, avatar FROM avatar_events ORDER BY at")?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        lib.worn.push((text(r, 0)?, text(r, 1)?, text(r, 2)?));
    }
    let own: Option<String> = db.query_row("SELECT value FROM meta WHERE key=?1", [crate::index::OWN_NAMES], |r| r.get(0)).optional()?;
    lib.own = own.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
    Ok(lib)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small library on disk, made with the Python app's own table layout.
    pub fn sample(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vrg-core-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Connection::open(dir.join(DB_NAME)).unwrap();
        db.execute_batch(
            r#"
            PRAGMA journal_mode=WAL;
            CREATE TABLE photos(id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, folder TEXT, filename TEXT,
              taken_at TEXT, day TEXT, width INTEGER, height INTEGER, filesize INTEGER, mtime REAL, world_id TEXT,
              world_name TEXT, meta_source TEXT, favorite INTEGER, luma REAL, dhash TEXT, scanned INTEGER,
              missing INTEGER DEFAULT 0, avatar_name TEXT, session_id INTEGER, instance_type TEXT, region TEXT,
              rating INTEGER DEFAULT 0, is_video INTEGER DEFAULT 0, deleted_at TEXT, author_name TEXT, author_id TEXT);
            CREATE TABLE photo_players(photo_id INTEGER, name TEXT, user_id TEXT, PRIMARY KEY(photo_id, name));
            CREATE TABLE photo_tags(id INTEGER PRIMARY KEY, photo_id INTEGER, name TEXT, x REAL, y REAL, w REAL, h REAL,
              created_at TEXT, sig BLOB);
            CREATE UNIQUE INDEX idx_tags_uniq ON photo_tags(photo_id, name);
            CREATE TABLE albums(id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL, created_at TEXT);
            CREATE TABLE album_photos(album_id INTEGER, photo_id INTEGER, added_at TEXT, PRIMARY KEY(album_id, photo_id));
            CREATE TABLE sessions(id INTEGER PRIMARY KEY, log_file TEXT, world_id TEXT, world_name TEXT, start_at TEXT, end_at TEXT, instance_type TEXT, region TEXT);
            CREATE TABLE session_players(session_id INTEGER, name TEXT, user_id TEXT, join_at TEXT, leave_at TEXT);
            CREATE TABLE avatar_events(log_file TEXT, at TEXT, player TEXT, avatar TEXT);
            CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT);
            INSERT INTO photos(id, path, filename, taken_at, day, mtime, filesize, world_id, world_name, favorite,
              avatar_name, session_id, instance_type, rating, is_video, missing) VALUES
             (1,'C:\p\a.png','a.png','2026-08-01T10:00:00.000','2026-08-01',5,10,'wrld_1','The Black Cat',1,'Fox',7,'friends+',4,0,0),
             (2,'C:\p\b_50%.png','b_50%.png','2026-08-02T10:00:00.000','2026-08-02',5,10,'wrld_2','Midnight 100',0,NULL,NULL,NULL,0,0,0),
             (3,'C:\p\c.mp4','c.mp4','2026-08-02T11:00:00.000','2026-08-02',5,10,NULL,NULL,0,NULL,NULL,'',0,1,0),
             (4,'C:\p\gone.png','gone.png','2026-08-03T10:00:00.000','2026-08-03',5,10,'wrld_1','The Black Cat',1,NULL,NULL,NULL,5,0,1);
            INSERT INTO photo_players VALUES (1,'Sable','usr_1'),(1,'Árvíz','usr_2'),(2,'Sable','usr_1');
            INSERT INTO photo_tags(photo_id, name, x, y) VALUES (3,'Willow',0.1,0.1);
            INSERT INTO albums(id, name) VALUES (1,'zoo'),(2,'Best');
            INSERT INTO album_photos VALUES (2,2,''),(2,4,'');
            "#,
        )
        .unwrap();
        dir
    }

    fn listing(dir: &Path) -> Vec<(String, u64)> {
        let mut l: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap())
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.metadata().unwrap().len()))
            .collect();
        l.sort();
        l
    }

    #[test]
    fn reads_everything_and_leaves_no_trace_in_the_folder() {
        let dir = sample("read");
        let before = listing(&dir);
        let lib = Library::load(&dir).unwrap();
        assert_eq!(before, listing(&dir), "the library's folder changed");
        assert_eq!(lib.visible().map(|p| p.id).collect::<Vec<_>>(), [1, 2, 3]);
        let p = lib.photo(1).unwrap();
        assert_eq!((p.world.as_str(), p.favorite, p.rating, p.avatar.as_str()), ("The Black Cat", true, 4, "Fox"));
        assert_eq!(p.players.iter().map(|&n| lib.names[n as usize].as_str()).collect::<Vec<_>>(), ["Sable", "Árvíz"]);
        assert_eq!(lib.albums.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Best", "zoo"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn sees_what_is_still_only_in_the_write_ahead_log() {
        let dir = sample("wal");
        // the Python app, open and writing: its commits sit in the -wal file
        let db = Connection::open(dir.join(DB_NAME)).unwrap();
        let before = stamp(&dir);
        db.execute_batch("PRAGMA wal_autocheckpoint=0; UPDATE photos SET favorite=1 WHERE id=2;").unwrap();
        assert_ne!(before, stamp(&dir), "a commit must be noticed");
        assert!(Library::load(&dir).unwrap().photo(2).unwrap().favorite);
        drop(db);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn says_so_when_there_is_no_library() {
        let nowhere = std::env::temp_dir().join("vrg-no-such-folder");
        assert!(Library::load(&nowhere).err().unwrap().contains("no VR Gallery library"));
        assert!(!nowhere.exists());
    }
}
