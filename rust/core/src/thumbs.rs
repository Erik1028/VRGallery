//! Thumbnails: the ones the Python app already made, or one made here and kept in memory.

use crate::library::Photo;
use image::{codecs::jpeg::JpegEncoder, DynamicImage, ImageDecoder, ImageReader};
use sha1::{Digest, Sha1};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub const THUMB_PX: u32 = 512;
/// How much of our own making to remember (about 1500 thumbnails).
const KEEP_BYTES: usize = 64 << 20;

/// imaging.thumb_key: the file name of a photo's thumbnail.
pub fn key(path: &str, mtime: f64, size: u64) -> String {
    let id = format!("{}|{}|{size}", path.to_lowercase(), mtime as i64);
    Sha1::digest(id.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Default)]
struct Made {
    jpegs: HashMap<String, Arc<Vec<u8>>>,
    order: std::collections::VecDeque<String>,
    bytes: usize,
}

pub struct Thumbs {
    dir: PathBuf,
    made: Mutex<Made>,
}

impl Thumbs {
    pub fn new(library_dir: &Path) -> Self {
        Thumbs { dir: library_dir.join("thumbs"), made: Mutex::default() }
    }

    pub fn on_disk(&self, p: &Photo) -> PathBuf {
        self.dir.join(key(&p.path, p.mtime, p.size) + ".jpg")
    }

    /// A JPEG, or None for a video or a picture that cannot be read.
    pub fn get(&self, p: &Photo) -> Option<Arc<Vec<u8>>> {
        if let Some(b) = fs::read(self.on_disk(p)).ok().filter(|b| b.len() > 4) {
            return Some(Arc::new(b));
        }
        if p.video {
            return None;
        }
        let k = key(&p.path, p.mtime, p.size);
        if let Some(b) = self.made.lock().unwrap().jpegs.get(&k) {
            return Some(b.clone());
        }
        let jpeg = Arc::new(make(Path::new(&p.path)).ok()?);
        let mut m = self.made.lock().unwrap();
        if m.jpegs.insert(k.clone(), jpeg.clone()).is_none() {
            m.bytes += jpeg.len();
            m.order.push_back(k);
        }
        while m.bytes > KEEP_BYTES {
            let Some(old) = m.order.pop_front() else { break };
            m.bytes -= m.jpegs.remove(&old).map_or(0, |b| b.len());
        }
        Some(jpeg)
    }
}

pub fn make(path: &Path) -> image::ImageResult<Vec<u8>> {
    let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    let turn = decoder.orientation()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(turn);
    let small = if img.width().max(img.height()) > THUMB_PX { img.thumbnail(THUMB_PX, THUMB_PX) } else { img };
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 85).encode_image(&small.to_rgb8())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_file_name_as_python() {
        // hashlib.sha1(r"c:\p\Á b.png|1700000000|123".lower().encode()).hexdigest()
        assert_eq!(key(r"C:\p\Á b.png", 1700000000.98, 123), PYTHON_KEY);
    }
    const PYTHON_KEY: &str = "0670b2d46f601a01a52b1aab1714e594305422cd";

    #[test]
    fn makes_one_and_remembers_it() {
        let dir = std::env::temp_dir().join(format!("vrg-thumb-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.png");
        image::RgbaImage::from_pixel(1600, 900, image::Rgba([200, 30, 30, 128])).save(&file).unwrap();
        let mut p = Photo { path: file.to_string_lossy().into_owned(), size: 1, ..Default::default() };
        let t = Thumbs::new(&dir);
        let jpeg = t.get(&p).unwrap();
        let back = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((back.width(), back.height()), (512, 288));
        assert!(!dir.join("thumbs").exists(), "it must not write into the library");
        fs::remove_file(&file).unwrap();
        assert!(t.get(&p).is_some(), "remembered");
        p.size = 2;
        assert!(t.get(&p).is_none(), "another file by the same name");
        let _ = fs::remove_dir_all(dir);
    }
}
