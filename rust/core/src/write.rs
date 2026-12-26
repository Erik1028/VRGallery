//! Changes to the library: favorites, ratings, albums, names in the frame, what went to the
//! Recycle Bin. The Python app may have the same database open; each change is one short
//! transaction, so the two take turns. Before the first change of a day the whole database is
//! copied to backups/, and when that copy cannot be made nothing is changed at all.

use crate::library::DB_NAME;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::Duration,
};

/// How many days of copies stay.
const KEEP: usize = 14;

pub type Answer<T> = Result<T, String>;

pub struct Writer {
    dir: PathBuf,
    /// The day of the last copy; also keeps this app to one change at a time.
    copied: Mutex<String>,
}

pub fn now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn says(e: rusqlite::Error) -> String {
    match e.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => "The library is busy. Nothing was changed, try again.".into(),
        _ => format!("Nothing was changed: {e}"),
    }
}

/// `vrgallery-2026-12-26.db`: one of ours, and nothing else in that folder is touched.
pub(crate) fn is_copy(name: &str) -> bool {
    name.strip_prefix("vrgallery-").and_then(|n| n.strip_suffix(".db")).is_some_and(|d| {
        d.len() == 10 && d.bytes().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == b'-' } else { c.is_ascii_digit() })
    })
}

/// The database as it is this moment, in a file that was not there, and looked over.
fn copy_whole(db: &Connection, to: &Path) -> Result<(), String> {
    db.execute("VACUUM INTO ?1", [to.to_string_lossy()]).map_err(|e| e.to_string())?;
    let ok = Connection::open_with_flags(to, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .and_then(|c| c.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)))
        .map_err(|e| e.to_string())?;
    if ok != "ok" {
        let _ = fs::remove_file(to);
        return Err(ok);
    }
    Ok(())
}

pub(crate) fn copy_first(dir: &Path, db: &Connection, day: &str) -> Answer<()> {
    let fail = |e: String| format!("The library could not be backed up, so nothing was changed: {e}");
    let to = dir.join("backups");
    let file = to.join(format!("vrgallery-{day}.db"));
    if file.is_file() {
        return Ok(());
    }
    fs::create_dir_all(&to).map_err(|e| fail(e.to_string()))?;
    let part = to.join(format!("vrgallery-{day}.{}.part", std::process::id()));
    let _ = fs::remove_file(&part);
    copy_whole(db, &part).map_err(fail)?;
    crate::named(&part, &file).map_err(|e| fail(e.to_string()))?;
    let mut ours: Vec<String> = fs::read_dir(&to)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_copy(n))
        .collect();
    ours.sort();
    for old in ours.iter().rev().skip(KEEP) {
        let _ = fs::remove_file(to.join(old));
    }
    Ok(())
}

/// One name in the frame: a box in fractions of the picture.
pub type Frame = [f64; 4];

impl Writer {
    pub fn new(dir: &Path) -> Self {
        Writer { dir: dir.to_owned(), copied: Mutex::default() }
    }

    fn open(&self) -> Answer<Connection> {
        // never creates: a library that is not there must not turn into an empty one
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(self.dir.join(DB_NAME), flags).map_err(says)?;
        db.busy_timeout(Duration::from_secs(5)).map_err(says)?;
        db.execute_batch("PRAGMA synchronous=NORMAL").map_err(says)?;
        Ok(db)
    }

    pub fn copy_to(&self, file: &Path) -> Answer<()> {
        copy_whole(&self.open()?, file).map_err(|e| format!("The library could not be copied: {e}"))
    }

    /// All of it or none of it.
    pub fn change<T>(&self, f: impl FnOnce(&Transaction) -> rusqlite::Result<T>) -> Answer<T> {
        let mut copied = self.copied.lock().unwrap_or_else(PoisonError::into_inner);
        let mut db = self.open()?;
        let today = now()[..10].to_owned();
        if *copied != today {
            copy_first(&self.dir, &db, &today)?;
            *copied = today;
        }
        let t = db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(says)?;
        let out = f(&t).map_err(says)?;
        t.commit().map_err(says)?;
        Ok(out)
    }

    /// Looking at the library as it is this moment, for what a change depends on.
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Answer<T> {
        f(&self.open()?).map_err(says)
    }

    fn each(&self, sql: &str, ids: &[i64], value: impl rusqlite::ToSql) -> Answer<()> {
        self.change(|t| {
            let mut q = t.prepare(sql)?;
            for id in ids {
                q.execute(params![value, id])?;
            }
            Ok(())
        })
    }

    pub fn favorite(&self, ids: &[i64], on: bool) -> Answer<()> {
        self.each("UPDATE photos SET favorite=?1 WHERE id=?2", ids, i64::from(on))
    }

    pub fn rate(&self, ids: &[i64], stars: u8) -> Answer<()> {
        self.each("UPDATE photos SET rating=?1 WHERE id=?2", ids, i64::from(stars.min(5)))
    }

    /// They went to the Recycle Bin: `deleted_at` tells that apart from a file that just vanished.
    pub fn recycled(&self, ids: &[i64]) -> Answer<()> {
        self.each("UPDATE photos SET missing=1, deleted_at=?1 WHERE id=?2", ids, now())
    }

    pub fn restored(&self, ids: &[i64]) -> Answer<()> {
        self.each("UPDATE photos SET missing=0, deleted_at=?1 WHERE id=?2", ids, None::<String>)
    }

    /// The same photo in another file: everything known about it stays.
    pub fn moved(&self, id: i64, path: &str, size: u64, mtime: f64) -> Answer<()> {
        let name = Path::new(path).file_name().unwrap_or_default().to_string_lossy();
        self.change(|t| t.execute("UPDATE photos SET path=?1, filename=?2, filesize=?3, mtime=?4 WHERE id=?5", params![path, name, size as i64, mtime, id]).map(drop))
    }

    /// The new album's id, or the id of the one already called that.
    pub fn album_new(&self, name: &str) -> Answer<i64> {
        let name = album_name(name)?;
        self.change(|t| {
            let have = t.query_row("SELECT id FROM albums WHERE name=?1", [&name], |r| r.get(0)).optional()?;
            if let Some(id) = have {
                return Ok(id);
            }
            t.execute("INSERT INTO albums(name, created_at) VALUES(?1,?2)", params![name, now()])?;
            Ok(t.last_insert_rowid())
        })
    }

    /// What the album is called this moment; None when it is gone.
    pub fn album_name(&self, id: i64) -> Answer<Option<String>> {
        self.read(|db| db.query_row("SELECT name FROM albums WHERE id=?1", [id], |r| r.get(0)).optional())
    }

    pub fn album_rename(&self, id: i64, name: &str) -> Answer<()> {
        let name = album_name(name)?;
        let free = self.change(|t| {
            let other: Option<i64> = t.query_row("SELECT id FROM albums WHERE name=?1 AND id<>?2", params![name, id], |r| r.get(0)).optional()?;
            if other.is_none() {
                t.execute("UPDATE albums SET name=?1 WHERE id=?2", params![name, id])?;
            }
            Ok(other.is_none())
        })?;
        if free { Ok(()) } else { Err(format!("There is already an album called {name}.")) }
    }

    /// Only the album: the photos stay. Hands back what was in it, for an undo.
    pub fn album_delete(&self, id: i64) -> Answer<Vec<i64>> {
        self.change(|t| {
            let had = t.prepare("SELECT photo_id FROM album_photos WHERE album_id=?1")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            t.execute("DELETE FROM album_photos WHERE album_id=?1", [id])?;
            t.execute("DELETE FROM albums WHERE id=?1", [id])?;
            Ok(had)
        })
    }

    pub fn album_add(&self, album: i64, ids: &[i64]) -> Answer<()> {
        let at = now();
        self.each("INSERT OR IGNORE INTO album_photos(album_id, photo_id, added_at) SELECT id, ?2, ?1 FROM albums WHERE id=ALBUM".replace("ALBUM", &album.to_string()).as_str(), ids, at)
    }

    pub fn album_remove(&self, album: i64, ids: &[i64]) -> Answer<()> {
        self.each("DELETE FROM album_photos WHERE album_id=?1 AND photo_id=?2", ids, album)
    }

    /// Placing a name again moves its box. `sig` is None when it has to be worked out later.
    pub fn tag(&self, photo: i64, name: &str, [x, y, w, h]: Frame, sig: Option<&[u8]>) -> Answer<()> {
        let name = name.trim();
        if name.is_empty() || ![x, y, w, h].iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err("That is not a box with a name.".into());
        }
        self.change(|t| {
            t.execute(
                "INSERT INTO photo_tags(photo_id, name, x, y, w, h, created_at, sig) VALUES(?1,?2,?3,?4,?5,?6,?7,?8) \
                 ON CONFLICT(photo_id, name) DO UPDATE SET x=?3, y=?4, w=?5, h=?6, sig=?8",
                params![photo, name, x, y, w, h, now(), sig],
            )?;
            Ok(())
        })
    }

    pub fn untag(&self, photo: i64, name: &str) -> Answer<()> {
        self.change(|t| t.execute("DELETE FROM photo_tags WHERE photo_id=?1 AND name=?2", params![photo, name]).map(drop))
    }

    /// The stored colour fingerprints, by name.
    pub fn signatures(&self) -> Answer<HashMap<String, Vec<Vec<u8>>>> {
        self.read(|db| {
            let mut out: HashMap<String, Vec<Vec<u8>>> = HashMap::new();
            let mut q = db.prepare("SELECT name, sig FROM photo_tags WHERE sig IS NOT NULL AND length(sig) > 0")?;
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? {
                out.entry(r.get(0)?).or_default().push(r.get(1)?);
            }
            Ok(out)
        })
    }
}

fn album_name(name: &str) -> Answer<String> {
    let name: String = name.trim().chars().take(80).collect();
    if name.is_empty() { Err("The album needs a name.".into()) } else { Ok(name) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{tests::sample, Library};

    #[test]
    fn changes_what_was_asked_and_nothing_else() {
        let dir = sample("write");
        let w = Writer::new(&dir);
        w.favorite(&[2, 3], true).unwrap();
        w.rate(&[2], 9).unwrap();
        let lib = Library::load(&dir).unwrap();
        let of = |id| lib.photo(id).map(|p| (p.favorite, p.rating)).unwrap();
        assert_eq!((of(1), of(2), of(3)), ((true, 4), (true, 5), (true, 0)));

        // the copy is from before the first change, whole, and made once
        let copies: Vec<_> = fs::read_dir(dir.join("backups")).unwrap().map(|e| e.unwrap().path()).collect();
        assert_eq!(copies.len(), 1);
        let c = Connection::open(&copies[0]).unwrap();
        let old: (i64, i64) = c.query_row("SELECT favorite, (SELECT COUNT(*) FROM photos) FROM photos WHERE id=2", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(old, (0, 4));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn albums_come_and_go_without_the_photos() {
        let dir = sample("albums");
        let w = Writer::new(&dir);
        let id = w.album_new("  Trips ").unwrap();
        assert_eq!(w.album_new("Trips").unwrap(), id);
        assert!(w.album_new("  ").is_err());
        w.album_add(id, &[1, 2, 2]).unwrap();
        w.album_add(999, &[1]).unwrap();
        assert_eq!(Library::load(&dir).unwrap().photo(1).unwrap().albums, [id], "no album 999 to be in");
        w.album_remove(id, &[2]).unwrap();
        assert!(w.album_rename(id, "zoo").unwrap_err().contains("already"));
        w.album_rename(id, "Travel").unwrap();
        assert_eq!(w.album_delete(id).unwrap(), [1]);
        let lib = Library::load(&dir).unwrap();
        assert_eq!((lib.albums.len(), lib.visible().count()), (2, 3));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_bin_and_back_keeps_everything_known() {
        let dir = sample("bin");
        let w = Writer::new(&dir);
        w.recycled(&[1]).unwrap();
        let lib = Library::load(&dir).unwrap();
        let gone = |lib: &Library| lib.query(&crate::Filter { deleted: true, ..Default::default() }).iter().map(|p| p.id).collect::<Vec<_>>();
        // 4 is missing too, but nobody recycled it
        assert_eq!((gone(&lib), lib.visible().count()), (vec![1], 2));
        w.restored(&[1]).unwrap();
        let lib = Library::load(&dir).unwrap();
        assert!(gone(&lib).is_empty() && lib.photo(1).unwrap().favorite);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_name_has_one_box_per_photo() {
        let dir = sample("tags");
        let w = Writer::new(&dir);
        w.tag(1, "Sable", [0.1, 0.2, 0.3, 0.4], Some(&[1, 2, 3])).unwrap();
        w.tag(1, "Sable", [0.5, 0.2, 0.3, 0.4], None).unwrap();
        assert!(w.tag(1, "Sable", [1.5, 0.2, 0.3, 0.4], None).is_err());
        let lib = Library::load(&dir).unwrap();
        assert_eq!(lib.photo(1).unwrap().frames, [[0.5, 0.2, 0.3, 0.4]]);
        assert!(w.signatures().unwrap().is_empty(), "a moved box has no fingerprint until it is worked out again");
        w.untag(1, "Sable").unwrap();
        assert!(Library::load(&dir).unwrap().photo(1).unwrap().tags.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn no_copy_no_change() {
        let dir = sample("nocopy");
        fs::write(dir.join("backups"), "a file where the folder should be").unwrap();
        assert!(Writer::new(&dir).favorite(&[2], true).unwrap_err().contains("nothing was changed"));
        assert!(!Library::load(&dir).unwrap().photo(2).unwrap().favorite);
        let empty = std::env::temp_dir().join(format!("vrg-core-none-{}", std::process::id()));
        fs::create_dir_all(&empty).unwrap();
        assert!(Writer::new(&empty).favorite(&[2], true).is_err());
        assert_eq!(fs::read_dir(&empty).unwrap().count(), 0, "no empty library was made");
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(empty));
    }

    #[test]
    fn waits_its_turn_while_the_other_app_writes() {
        let dir = sample("turns");
        let other = Connection::open(dir.join(DB_NAME)).unwrap();
        other.execute_batch("BEGIN IMMEDIATE; UPDATE photos SET rating=3 WHERE id=3;").unwrap();
        let d = dir.clone();
        let mine = std::thread::spawn(move || Writer::new(&d).favorite(&[2], true));
        std::thread::sleep(Duration::from_millis(300));
        other.execute_batch("COMMIT;").unwrap();
        mine.join().unwrap().unwrap();
        let lib = Library::load(&dir).unwrap();
        assert_eq!((lib.photo(3).unwrap().rating, lib.photo(2).unwrap().favorite), (3, true));
        drop(other);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn only_our_own_old_copies_are_cleared() {
        assert!(is_copy("vrgallery-2026-12-26.db"));
        for other in ["vrgallery.db", "vrgallery-2026-12-26.db.old", "vrgallery-before-move.db", "vrgallery-2026-1226x.db"] {
            assert!(!is_copy(other), "{other}");
        }
    }
}
