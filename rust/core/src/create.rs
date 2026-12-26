//! A library's first day, and its older ones: makes a new database, takes over the folder and the
//! database of the app's earlier names, and adds what an older database lacks. After db.py and paths.py.

use crate::{
    index,
    library::{default_dir, Snapshot, DB_NAME},
    write::{copy_first, now, Answer},
};
use rusqlite::{Connection, OpenFlags};
use std::{collections::HashSet, fs, path::Path, time::Duration};

const SCHEMA: &str = include_str!("schema.sql");
/// Folders in %LOCALAPPDATA% and databases from the names the app had before.
const FORMER: [&str; 2] = ["VRChronicle", "Aperture"];
const FORMER_DBS: [&str; 2] = ["vrchronicle.db", "aperture.db"];

/// There is a library in `dir` that this app can work with, or what is in the way.
pub fn ready(dir: &Path) -> Answer<()> {
    if index::other_app(dir) {
        return Ok(()); // the Python app is open, and has seen to it
    }
    if dir == default_dir() {
        move_in(dir)?;
    }
    fs::create_dir_all(dir.join("thumbs")).map_err(|e| format!("There is no place for the library: {e}"))?;
    old_name(dir)?;
    let file = dir.join(DB_NAME);
    let new = !file.is_file();
    if new {
        // not a first day: the file is lost, and an empty one in its place would look as if everything was
        if let Some(copy) = last_copy(dir) {
            return Err(format!(
                "The library ({DB_NAME}) is gone from {}. Its last copy is backups\\{copy}: copy it there under that name. To start with an empty library, move the backups folder away.",
                dir.display()
            ));
        }
    } else if in_order(dir) {
        return Ok(()); // the usual start does not touch it
    }
    let bad = |e: rusqlite::Error| format!("The library could not be opened: {e}");
    let create = if new { OpenFlags::SQLITE_OPEN_CREATE } else { OpenFlags::empty() };
    let mut db = Connection::open_with_flags(&file, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX | create).map_err(bad)?;
    db.busy_timeout(Duration::from_secs(5)).map_err(bad)?;
    let todo = lacks(&db).map_err(bad)?;
    if !todo.is_empty() {
        if !new {
            copy_first(dir, &db, &now()[..10])?;
        }
        let t = db.transaction().map_err(bad)?;
        for sql in &todo {
            t.execute_batch(sql).map_err(bad)?;
        }
        t.commit().map_err(bad)?;
    }
    db.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(())).map_err(bad)
}

/// Asked of a copy, as all reading is.
fn in_order(dir: &Path) -> bool {
    let Ok(copy) = Snapshot::of(dir) else { return false };
    let Ok(db) = Connection::open(copy.file()) else { return false };
    let wal = db.query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0)).is_ok_and(|m| m == "wal");
    wal && lacks(&db).is_ok_and(|l| l.is_empty())
}

/// The folder of an earlier name becomes this one's, when this one has none yet.
fn move_in(dir: &Path) -> Answer<()> {
    let Some(base) = dir.parent().filter(|_| !dir.exists()) else { return Ok(()) };
    match FORMER.iter().map(|n| base.join(n)).find(|d| FORMER_DBS.iter().any(|f| d.join(f).is_file())) {
        Some(old) => crate::named(&old, dir).map_err(|e| format!("Your library is still in {}, and it could not be moved: {e}. Close the old app and start this one again.", old.display())),
        None => Ok(()),
    }
}

/// The database was called after the app too.
fn old_name(dir: &Path) -> Answer<()> {
    if dir.join(DB_NAME).exists() {
        return Ok(());
    }
    let Some(old) = FORMER_DBS.iter().find(|f| dir.join(f).is_file()) else { return Ok(()) };
    // the database last: stopped half way, the next start goes on with the rest
    for end in ["-shm", "-wal", ""] {
        let from = dir.join(format!("{old}{end}"));
        if from.is_file() {
            crate::named(&from, dir.join(format!("{DB_NAME}{end}"))).map_err(|e| format!("{old} could not get its new name: {e}"))?;
        }
    }
    Ok(())
}

fn last_copy(dir: &Path) -> Option<String> {
    let l = fs::read_dir(dir.join("backups")).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned());
    l.filter(|n| crate::write::is_copy(n)).max()
}

/// What it takes to have every table, column and index: measured against a new library.
fn lacks(db: &Connection) -> rusqlite::Result<Vec<String>> {
    let model = Connection::open_in_memory()?;
    model.execute_batch(SCHEMA)?;
    let have: HashSet<String> = db.prepare("SELECT name FROM sqlite_master")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let columns = |db: &Connection, table: &str| -> rusqlite::Result<Vec<(String, String, Option<String>)>> {
        db.prepare(&format!("PRAGMA table_info({table})"))?.query_map([], |r| Ok((r.get(1)?, r.get(2)?, r.get(4)?)))?.collect()
    };
    let mut out = Vec::new();
    // tables before indexes, which may be on a column that is new too
    let mut all = model.prepare("SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY type DESC, rowid")?;
    let all = all.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
    for x in all {
        let (kind, name, sql) = x?;
        if !have.contains(&name) {
            out.push(sql);
        } else if kind == "table" {
            let there: HashSet<String> = columns(db, &name)?.into_iter().map(|c| c.0).collect();
            for (column, kind, or) in columns(&model, &name)? {
                if !there.contains(&column) {
                    out.push(format!("ALTER TABLE {name} ADD COLUMN {column} {kind}{}", or.map_or(String::new(), |d| format!(" DEFAULT {d}"))));
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Library;

    fn place(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("vrg-create-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_new_library() {
        let dir = place("new").join("lib");
        ready(&dir).unwrap();
        assert_eq!(Library::load(&dir).unwrap().photos.len(), 0);
        assert!(lacks(&Connection::open(dir.join(DB_NAME)).unwrap()).unwrap().is_empty() && !dir.join("backups").exists());
        let was = fs::metadata(dir.join(DB_NAME)).unwrap().modified().unwrap();
        fs::write(dir.join(format!("{DB_NAME}-wal")), "").unwrap();
        ready(&dir).unwrap();
        assert!(!dir.join("backups").exists() && fs::metadata(dir.join(DB_NAME)).unwrap().modified().unwrap() == was, "nothing to do the second time");
        assert!(dir.join(format!("{DB_NAME}-wal")).exists(), "and nothing was opened");

        // lost, not new
        fs::create_dir_all(dir.join("backups")).unwrap();
        fs::write(dir.join("backups/vrgallery-2026-12-24.db"), "x").unwrap();
        fs::remove_file(dir.join(DB_NAME)).unwrap();
        assert!(ready(&dir).unwrap_err().contains("vrgallery-2026-12-24.db") && !dir.join(DB_NAME).exists());
        fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn one_from_the_first_version() {
        let base = place("old");
        let old = base.join("VRChronicle");
        fs::create_dir_all(&old).unwrap();
        let db = Connection::open(old.join("vrchronicle.db")).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE photos(id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, folder TEXT, filename TEXT, taken_at TEXT, day TEXT, width INTEGER DEFAULT 0, height INTEGER DEFAULT 0,
               filesize INTEGER DEFAULT 0, mtime REAL DEFAULT 0, world_id TEXT, world_name TEXT, meta_source TEXT DEFAULT 'none', favorite INTEGER DEFAULT 0, luma REAL, dhash TEXT, scanned INTEGER DEFAULT 0, missing INTEGER DEFAULT 0);
             CREATE TABLE sessions(id INTEGER PRIMARY KEY, log_file TEXT, world_id TEXT, world_name TEXT, start_at TEXT, end_at TEXT);
             INSERT INTO photos(path, filename, taken_at, day, favorite) VALUES('Q:\\a.png', 'a.png', '2026-08-01T10:00:00.000', '2026-08-01', 1);",
        )
        .unwrap();
        drop(db);
        let dir = base.join("VRGallery");
        move_in(&dir).unwrap();
        ready(&dir).unwrap();
        assert!(!old.exists() && dir.join(DB_NAME).is_file() && !dir.join("vrchronicle.db").exists());
        let lib = Library::load(&dir).unwrap();
        assert!(lib.photos.len() == 1 && lib.photos[0].favorite && lib.photos[0].rating == 0);
        assert!(last_copy(&dir).is_some(), "as it was, before it is changed");
        // a second library of the old name stays where it is
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("vrchronicle.db"), "x").unwrap();
        move_in(&dir).unwrap();
        assert!(old.exists());
        fs::remove_dir_all(base).unwrap();
    }
}
