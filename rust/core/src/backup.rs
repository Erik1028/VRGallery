//! Copies of the photos on another drive. The folders and names are the Python app's, so a backup
//! it began goes on. Nothing there is ever deleted or replaced, except old copies of the database.

use crate::{write::Answer, Photo, Writer};
use sha1::{Digest, Sha1};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

const NOTES: &str = "vrgallery-backup.txt";
const LIBRARY: &str = "VR Gallery library";
/// How many days of the database stay there.
const KEEP: usize = 14;

#[derive(Debug, PartialEq)]
pub struct Copy {
    pub from: PathBuf,
    pub to: PathBuf,
    pub bytes: u64,
}

#[derive(Default)]
pub struct Plan {
    pub todo: Vec<Copy>,
    pub bytes: u64,
    /// Already there.
    pub there: usize,
    /// In the library, and not on disk at the moment.
    pub gone: usize,
}

/// Why photos cannot be backed up to that folder, if they cannot.
pub fn problem(to: &Path, folders: &[PathBuf]) -> Option<String> {
    let Ok(real) = fs::canonicalize(to).and_then(|r| fs::read_dir(&r).map(|_| r)) else {
        return Some(format!("{} is not there. Is the drive connected?", to.display()));
    };
    // the copies would be taken for new photos, and copied again
    let inside = folders.iter().filter_map(|f| fs::canonicalize(f).ok()).any(|f| real.starts_with(f));
    inside.then(|| "That folder is among your photos. Choose one somewhere else, best on another drive.".into())
}

/// On the drive one of the photo folders is on: no help when that drive fails.
pub fn same_drive(to: &Path, folders: &[PathBuf]) -> bool {
    let drive = |p: &Path| fs::canonicalize(p).ok().and_then(|p| p.components().next().map(|c| c.as_os_str().to_ascii_lowercase()));
    let of = drive(to);
    of.is_some() && folders.iter().any(|f| drive(f) == of)
}

fn numbered(name: &str, n: u32) -> String {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let dot = if ext.is_empty() { "" } else { "." };
    if n < 2 { name.to_owned() } else { format!("{stem} ({n}){dot}{ext}") }
}

/// What is missing there. A photo from another folder with the same name gets a mark from where it
/// is, and one that changed goes beside its older copy.
pub fn plan<'a>(photos: impl Iterator<Item = &'a Photo>, to: &Path) -> Plan {
    let mut l: Vec<(String, &Photo)> = photos.filter(|p| !p.missing).map(|p| (p.path.to_lowercase(), p)).collect();
    l.sort_by(|a, b| a.0.cmp(&b.0));
    let (mut out, mut claimed) = (Plan::default(), HashMap::<(String, String), String>::new());
    let mut have: HashMap<String, HashMap<String, u64>> = HashMap::new();
    for (low, p) in l {
        let Ok(bytes) = fs::metadata(&p.path).map(|m| m.len()) else {
            out.gone += 1;
            continue;
        };
        let month = p.day.get(..7).unwrap_or("unsorted");
        let there = have.entry(month.to_owned()).or_insert_with(|| {
            let l = fs::read_dir(to.join(month)).into_iter().flatten().flatten();
            l.filter_map(|e| Some((e.file_name().to_string_lossy().to_lowercase(), e.metadata().ok()?.len()))).collect()
        });
        let mut name = Path::new(&p.path).file_name().unwrap_or_default().to_string_lossy().into_owned();
        if claimed.entry((month.to_owned(), name.to_lowercase())).or_insert_with(|| low.clone()) != &low {
            let mark: String = Sha1::digest(low.as_bytes()).iter().take(4).map(|b| format!("{b:02x}")).collect();
            let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, ""));
            name = format!("{stem}~{mark}.{ext}");
        }
        let mut n = 1;
        let free = loop {
            let name = numbered(&name, n);
            match there.get(&name.to_lowercase()) {
                Some(size) if *size == bytes => break None,
                Some(_) => n += 1,
                None => break Some(name),
            }
        };
        let Some(name) = free else {
            out.there += 1;
            continue;
        };
        there.insert(name.to_lowercase(), bytes);
        out.bytes += bytes;
        out.todo.push(Copy { from: PathBuf::from(&p.path), to: to.join(month).join(name), bytes });
    }
    out
}

fn part_of(to: &Path) -> PathBuf {
    let mut p = to.as_os_str().to_owned();
    p.push(".part");
    p.into()
}

/// The file's own bytes as the drive has them, and not as Windows remembers them.
fn read_back(path: &Path) -> io::Result<[u8; 20]> {
    const NO_BUFFERING: u32 = 0x2000_0000;
    const ALIGN: usize = 4096;
    const CHUNK: usize = 1 << 20;
    // some network drives cannot
    let mut f = fs::OpenOptions::new().read(true).custom_flags(NO_BUFFERING).open(path).or_else(|_| fs::File::open(path))?;
    let mut space = vec![0u8; CHUNK + ALIGN];
    let at = space.as_ptr().align_offset(ALIGN);
    let mut h = Sha1::new();
    loop {
        match f.read(&mut space[at..at + CHUNK])? {
            0 => return Ok(h.finalize().into()),
            n => h.update(&space[at..at + n]),
        }
    }
}

/// Whole or not at all, and on the drive when this returns. `step` hears how many bytes went
/// over, and ends it by answering false. With `check` the copy is read back and compared.
pub fn copy(c: &Copy, check: bool, step: &mut dyn FnMut(u64) -> bool) -> io::Result<()> {
    if let Some(d) = c.to.parent() {
        fs::create_dir_all(d)?;
    }
    let part = part_of(&c.to);
    let done = (|| {
        let (mut from, mut to) = (fs::File::open(&c.from)?, fs::File::create(&part)?);
        let (mut buf, mut h, mut n) = (vec![0u8; 1 << 20], Sha1::new(), 0u64);
        loop {
            let got = from.read(&mut buf)?;
            if got == 0 {
                break;
            }
            to.write_all(&buf[..got])?;
            if check {
                h.update(&buf[..got]);
            }
            n += got as u64;
            if !step(got as u64) {
                return Err(io::ErrorKind::Interrupted.into());
            }
        }
        let about = from.metadata()?;
        if n != about.len() {
            return Err(io::Error::other("it changed while it was copied"));
        }
        let _ = to.set_modified(about.modified()?);
        // before it gets its name: after a power cut a file with the right name and size is whole
        to.sync_all()?;
        drop(to);
        if fs::metadata(&part)?.len() != n || (check && read_back(&part)? != <[u8; 20]>::from(h.finalize())) {
            return Err(io::Error::other("the copy is not the same"));
        }
        if c.to.exists() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        crate::named(&part, &c.to)
    })();
    done.inspect_err(|_| drop(fs::remove_file(&part)))
}

/// The database too: albums, favorites, ratings and names are in it and nowhere else.
pub fn library(w: &Writer, to: &Path, day: &str) -> Answer<()> {
    let says = |e: io::Error| format!("the library itself could not be copied: {e}");
    let dir = to.join(LIBRARY);
    fs::create_dir_all(&dir).map_err(says)?;
    let here = std::env::temp_dir().join(format!("vrgallery-backup-{}.db", std::process::id()));
    let _ = fs::remove_file(&here);
    let last = dir.join(format!("vrgallery-{day}.db"));
    let new = dir.join(format!("vrgallery-{day}.new"));
    let done = w.copy_to(&here).and_then(|()| {
        let _ = fs::remove_file(&new);
        copy(&Copy { from: here.clone(), to: new.clone(), bytes: 0 }, true, &mut |_| true).and_then(|()| crate::named(&new, &last)).map_err(says)
    });
    let _ = fs::remove_file(&here);
    done?;
    let ours = |n: &str| n.strip_prefix("vrgallery-20").and_then(|n| n.strip_suffix(".db")).is_some_and(|d| d.len() == 8);
    let mut l: Vec<String> = fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| ours(n)).collect();
    l.sort();
    for old in l.iter().rev().skip(KEEP) {
        let _ = fs::remove_file(dir.join(old));
    }
    Ok(())
}

/// The line the Python app writes after each backup.
pub fn note(to: &Path, now: &str, copied: usize, failed: usize, bytes: u64) {
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(to.join(NOTES)) {
        let _ = writeln!(f, "{}  copied={copied} failed={failed} bytes={bytes}", now[..19].replace('T', " "));
    }
}

/// When the last backup to there was, and how many photos could not be copied then.
pub fn last(to: &Path) -> Option<(String, usize)> {
    let text = fs::read_to_string(to.join(NOTES)).ok()?;
    let line = text.lines().map(str::trim).rfind(|l| !l.is_empty())?;
    let failed = line.split("failed=").nth(1).and_then(|x| x.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
    Some((line.get(..16)?.replace(' ', "T"), failed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(path: &Path, day: &str) -> Photo {
        Photo { path: path.to_string_lossy().into_owned(), day: day.into(), ..Photo::default() }
    }

    #[test]
    fn only_what_is_missing_and_nothing_is_replaced() {
        let top = std::env::temp_dir().join(format!("vrg-backup-{}", std::process::id()));
        let (a, b, to) = (top.join("a"), top.join("b"), top.join("to"));
        for d in [&a, &b, &to] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(a.join("One.png"), vec![7; 3 << 20]).unwrap();
        fs::write(b.join("one.png"), "another").unwrap();
        let l = [photo(&b.join("one.png"), "2026-08-01"), photo(&a.join("One.png"), "2026-08-02"), photo(&a.join("gone.png"), "2026-08-02")];
        let p = plan(l.iter(), &to);
        assert_eq!((p.todo.len(), p.there, p.gone, p.bytes), (2, 0, 1, (3 << 20) + 7));
        assert_eq!(p.todo[0].to, to.join("2026-08").join("One.png"));
        assert!(p.todo[1].to.to_string_lossy().contains("one~"));
        for c in &p.todo {
            copy(c, true, &mut |_| true).unwrap();
            assert_eq!(fs::read(&c.from).unwrap(), fs::read(&c.to).unwrap());
            assert_eq!(fs::metadata(&c.from).unwrap().modified().unwrap(), fs::metadata(&c.to).unwrap().modified().unwrap());
        }
        assert_eq!((plan(l.iter(), &to).todo.len(), plan(l.iter(), &to).there), (0, 2));

        // changed: beside the old one, and once only
        fs::write(a.join("One.png"), "edited").unwrap();
        let p = plan(l.iter(), &to);
        assert_eq!(p.todo.iter().map(|c| c.to.clone()).collect::<Vec<_>>(), [to.join("2026-08").join("One (2).png")]);
        copy(&p.todo[0], false, &mut |_| true).unwrap();
        assert_eq!(plan(l.iter(), &to).todo, []);
        assert_eq!(fs::metadata(to.join("2026-08").join("One.png")).unwrap().len(), 3 << 20);

        // stopped half way: nothing is left of it
        let c = Copy { from: a.join("One.png"), to: to.join("x").join("One.png"), bytes: 6 };
        assert_eq!(copy(&c, false, &mut |_| false).unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert_eq!(fs::read_dir(to.join("x")).unwrap().count(), 0);
        assert!(copy(&p.todo[0], false, &mut |_| true).is_err(), "a name that is taken");

        assert!(problem(&top.join("none"), &[a.clone()]).unwrap().contains("not there"));
        assert!(problem(&a, &[a.clone()]).is_some() && problem(&to, &[a.clone(), b]).is_none());
        assert!(same_drive(&to, &[a]));
        assert_eq!(last(&to), None);
        note(&to, "2026-12-26T12:34:56.000", 3, 1, 99);
        assert_eq!(last(&to), Some(("2026-12-26T12:34".into(), 1)));
        fs::remove_dir_all(top).unwrap();
    }
}
