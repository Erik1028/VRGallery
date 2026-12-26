//! Photos for an iPod Video running Encore OS. It reads them from the first of these folders its
//! disk has, every folder in there is an album, and its screen is 320 x 240.

use crate::{thumbs, thumbs::Thumbs, Photo};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

const SCREEN: (u32, u32) = (320, 240);
const QUALITY: u8 = 90;
/// In the order Encore OS looks for them.
const ROOTS: [&str; 5] = ["Fotók", "Fotok", "Photos", "Pictures", "Képek"];

/// An iPod in disk mode.
pub fn is_one(drive: &Path) -> bool {
    drive.join(".rockbox").is_dir() || drive.join("iPod_Control").is_dir()
}

pub fn root(drive: &Path) -> PathBuf {
    ROOTS.iter().map(|r| drive.join(r)).find(|p| p.is_dir()).unwrap_or_else(|| drive.join("Photos"))
}

/// Every photo there, whatever album it was moved to.
pub fn known(root: &Path) -> HashSet<String> {
    let (mut out, mut todo) = (HashSet::new(), vec![root.to_owned()]);
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                todo.push(e.path());
            } else {
                out.insert(e.file_name().to_string_lossy().to_lowercase());
            }
        }
    }
    out
}

pub fn name(p: &Photo) -> String {
    format!("{}.jpg", p.name.rsplit_once('.').map_or(p.name.as_str(), |x| x.0))
}

pub fn album(p: &Photo) -> String {
    p.taken.get(..7).map_or("VRChat".into(), |m| format!("VRChat {m}"))
}

/// The photo in the iPod's size. The thumbnail has more than enough for that screen.
pub fn small(thumbs: &Thumbs, p: &Photo) -> Result<Vec<u8>, String> {
    let from = thumbs.get(p).ok_or("it cannot be read")?;
    let img = image::load_from_memory(&from).map_err(|e| e.to_string())?.to_rgb8();
    let (w, h) = (f64::from(img.width()), f64::from(img.height()));
    let scale = (f64::from(SCREEN.0) / w).min(f64::from(SCREEN.1) / h);
    let img = if scale < 1.0 { thumbs::resized(&img, ((w * scale).round() as u32).max(1), ((h * scale).round() as u32).max(1))? } else { img };
    thumbs::jpg(&img, QUALITY)
}

pub fn put(root: &Path, p: &Photo, jpg: &[u8]) -> io::Result<()> {
    let dir = root.join(album(p));
    fs::create_dir_all(&dir)?;
    let to = dir.join(name(p));
    let part = to.with_extension("part");
    fs::write(&part, jpg).and_then(|()| crate::named(&part, &to)).inspect_err(|_| drop(fs::remove_file(&part)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_known_wherever_it_is() {
        let top = std::env::temp_dir().join(format!("vrg-ipod-{}", std::process::id()));
        fs::create_dir_all(top.join(".rockbox")).unwrap();
        assert!(is_one(&top) && !is_one(&top.join(".rockbox")));
        assert_eq!(root(&top), top.join("Photos"));
        for d in ["Photos/Best", "Fotók"] {
            fs::create_dir_all(top.join(d)).unwrap();
        }
        assert_eq!(root(&top), top.join("Fotók"), "the one Encore OS reads");
        fs::write(top.join("Photos/Best/A.jpg"), "x").unwrap();
        assert!(known(&top.join("Photos")).contains("a.jpg"));
        let mut p = Photo { path: top.join("A.b.png").to_string_lossy().into_owned(), name: "A.b.png".into(), taken: "2026-10-12T21:05:00".into(), ..Photo::default() };
        image::RgbImage::new(1080, 1920).save(&p.path).unwrap();
        let jpg = small(&Thumbs::new(&top), &p).unwrap();
        let img = image::load_from_memory(&jpg).unwrap();
        assert_eq!((img.width(), img.height()), (135, 240));
        assert!(!jpg.windows(2).any(|w| w == [0xff, 0xc2]), "not a progressive one");
        put(&root(&top), &p, &jpg).unwrap();
        assert!(top.join("Fotók/VRChat 2026-10/A.b.jpg").is_file());
        p.taken.clear();
        assert_eq!(album(&p), "VRChat");
        fs::remove_dir_all(top).unwrap();
    }
}
