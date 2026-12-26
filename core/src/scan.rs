//! What is on disk right now, laid over what the library knows.
//!
//! Photos taken since the Python app last indexed show up here with a negative id and what
//! their own file tells; files that are gone drop out. All of it in memory only.

use crate::{
    library::{Library, Photo},
    meta,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, UNIX_EPOCH},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub path: String,
    pub size: u64,
    pub mtime: f64,
}

/// One look at the folders. `roots` are the ones that were really there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scan {
    pub files: Vec<Found>,
    pub roots: Vec<String>,
}

fn ext(name: &str) -> String {
    name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default()
}

pub fn is_video(name: &str) -> bool {
    matches!(ext(name).as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi")
}

fn is_media(name: &str) -> bool {
    is_video(name) || matches!(ext(name).as_str(), "png" | "jpg" | "jpeg" | "webp")
}

/// About how many photos and videos are in there; true: there are more, it stopped counting.
pub fn count(folder: &Path, most: Duration) -> std::io::Result<(usize, bool)> {
    let from = Instant::now();
    let (mut n, mut todo) = (0, vec![folder.to_owned()]);
    fs::read_dir(folder)?;
    while let Some(dir) = todo.pop() {
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(k) if k.is_dir() => todo.push(e.path()),
                Ok(k) if k.is_file() && is_media(&e.file_name().to_string_lossy()) => n += 1,
                _ => {}
            }
        }
        if from.elapsed() > most && !todo.is_empty() {
            return Ok((n, true));
        }
    }
    Ok((n, false))
}

pub fn walk(folders: &[PathBuf]) -> Scan {
    let mut out = Scan::default();
    for root in folders {
        // a folder that is not there (a drive unplugged) says nothing about its photos
        if fs::read_dir(root).is_err() {
            continue;
        }
        out.roots.push(root.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase());
        let mut todo = vec![root.clone()];
        while let Some(dir) = todo.pop() {
            let Ok(entries) = fs::read_dir(&dir) else { continue };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let Ok(kind) = e.file_type() else { continue };
                if kind.is_dir() {
                    if !name.starts_with('.') && !name.eq_ignore_ascii_case("ipod photo cache") {
                        todo.push(e.path());
                    }
                } else if kind.is_file() && is_media(&name) {
                    let Ok(m) = e.metadata() else { continue };
                    let at = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
                    out.files.push(Found {
                        path: e.path().to_string_lossy().into_owned(),
                        size: m.len(),
                        mtime: at.map_or(0.0, |d| d.as_secs_f64()),
                    });
                }
            }
        }
    }
    out.files.sort_by(|a, b| a.path.cmp(&b.path));
    out.files.dedup_by(|a, b| a.path == b.path);
    out
}

/// Photos the library has not indexed yet, kept so each file is only read once.
#[derive(Default)]
pub struct Fresh {
    seen: HashMap<String, (Found, i64, meta::Meta)>,
    last_id: i64,
}

impl Fresh {
    /// Lay the scan over a freshly loaded library.
    pub fn apply(&mut self, lib: &mut Library, scan: &Scan) {
        let mut here: HashMap<String, &Found> = scan.files.iter().map(|f| (f.path.to_lowercase(), f)).collect();
        for p in &mut lib.photos {
            let low = p.path.to_lowercase();
            match here.remove(&low) {
                Some(f) => {
                    p.missing = false;
                    if p.size != f.size || (p.mtime - f.mtime).abs() >= 1.0 {
                        (p.size, p.mtime) = (f.size, f.mtime);
                    }
                }
                None if scan.roots.iter().any(|r| low.strip_prefix(r.as_str()).is_some_and(|x| x.starts_with(['\\', '/']))) => {
                    p.missing = true;
                }
                None => {}
            }
        }
        self.seen.retain(|low, _| here.contains_key(low));
        for (low, f) in here {
            if self.seen.get(&low).is_none_or(|(old, ..)| old != f) {
                let id = self.seen.get(&low).map(|x| x.1).unwrap_or_else(|| {
                    self.last_id -= 1;
                    self.last_id
                });
                self.seen.insert(low.clone(), (f.clone(), id, meta::read(Path::new(&f.path))));
            }
            let (f, id, m) = &self.seen[&low];
            let name = f.path.rsplit(['\\', '/']).next().unwrap_or_default().to_owned();
            let taken = meta::shot_time(&name).unwrap_or_else(|| meta::local_time(f.mtime));
            let players = m.players.iter().map(|n| lib.name_id(n)).collect();
            lib.photos.push(Photo {
                id: *id,
                path: f.path.clone(),
                video: is_video(&name),
                name,
                day: taken[..10].to_owned(),
                taken,
                width: m.width,
                height: m.height,
                size: f.size,
                mtime: f.mtime,
                world_id: m.world_id.clone(),
                world: m.world.clone(),
                source: m.source.to_owned(),
                instance: m.instance.clone(),
                region: m.region.clone(),
                author: m.author.clone(),
                players,
                ..Default::default()
            });
        }
        lib.sort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(id: i64, path: &Path, missing: bool) -> Photo {
        Photo { id, path: path.to_string_lossy().into_owned(), missing, taken: "2020".into(), ..Default::default() }
    }

    #[test]
    fn disk_over_library() {
        let root = std::env::temp_dir().join(format!("vrg-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["2026-08", ".hidden", "iPod Photo Cache"] {
            fs::create_dir_all(root.join(d)).unwrap();
            fs::write(root.join(d).join("VRChat_2026-08-21_18-52-08.986_1x1.png"), "x").unwrap();
        }
        fs::write(root.join("old.PNG"), "xyz").unwrap();
        fs::write(root.join("notes.txt"), "no").unwrap();

        let scan = walk(&[root.clone(), root.join("not there")]);
        assert_eq!(scan.files.len(), 2, "{scan:?}");
        assert_eq!(scan.roots.len(), 1);

        let load = || {
            let mut lib = Library::default();
            lib.photos = vec![
                photo(1, &root.join("old.PNG"), true),               // came back
                photo(2, &root.join("deleted.png"), false),          // gone
                photo(3, Path::new(r"Q:\unplugged\a.png"), false),   // nobody looked there
                photo(4, Path::new(&format!("{}-other/a.png", root.display())), false), // only starts the same
            ];
            lib
        };
        let mut fresh = Fresh::default();
        let mut lib = load();
        fresh.apply(&mut lib, &scan);
        let shown: Vec<i64> = lib.visible().map(|p| p.id).collect();
        assert_eq!(shown, [1, 3, 4, -1]);
        assert_eq!(lib.photo(-1).unwrap().taken, "2026-08-21T18:52:08.986");
        assert_eq!(lib.photo(1).unwrap().size, 3);

        // the same photo keeps its number on the next look, and leaves with its file
        let mut lib = load();
        fresh.apply(&mut lib, &scan);
        assert!(lib.photo(-1).is_some());
        fs::remove_file(root.join("2026-08").join("VRChat_2026-08-21_18-52-08.986_1x1.png")).unwrap();
        let mut lib = load();
        fresh.apply(&mut lib, &walk(&[root.clone()]));
        assert!(lib.photo(-1).is_none());
        let _ = fs::remove_dir_all(root);
    }
}
