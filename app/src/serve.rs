//! Pictures for the page: vrg://localhost/t/<id> is a thumbnail, /f/<id> the file itself.

use crate::Gallery;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    sync::{Arc, Condvar, Mutex},
};
use tauri::http::{header, Request, Response, StatusCode};
use vrg_core::Photo;

type Job = Box<dyn FnOnce() + Send>;

/// A few threads, NEWEST request first: after a fast scroll the photos on screen now matter,
/// not the ones that flew past.
pub struct Pool(Arc<(Mutex<Vec<Job>>, Condvar)>);

impl Pool {
    pub fn new(threads: usize) -> Self {
        let shared: Arc<(Mutex<Vec<Job>>, Condvar)> = Arc::default();
        for _ in 0..threads {
            let q = shared.clone();
            std::thread::spawn(move || loop {
                let job = {
                    let mut jobs = q.0.lock().unwrap();
                    loop {
                        match jobs.pop() {
                            Some(j) => break j,
                            None => jobs = q.1.wait(jobs).unwrap(),
                        }
                    }
                };
                // a picture that makes a decoder panic costs that picture, not the thread
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            });
        }
        Pool(shared)
    }

    pub fn run(&self, job: impl FnOnce() + Send + 'static) {
        self.0 .0.lock().unwrap().push(Box::new(job));
        self.0 .1.notify_one();
    }
}

/// Files are handed over in pieces of at most this when the page asks for a range (videos).
const PIECE: u64 = 2 << 20;

pub fn mime(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        Some("avi") => "video/x-msvideo",
        _ => "video/mp4",
    }
}

fn nothing(code: StatusCode) -> Response<Vec<u8>> {
    let mut r = Response::new(Vec::new());
    *r.status_mut() = code;
    r
}

pub fn answer(g: &Gallery, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let lib = g.lib();
    let path = request.uri().path();
    let photo = |id: &str| id.parse().ok().and_then(|id: i64| lib.photo(id)).filter(|p| !p.missing);
    // a photo in the Recycle Bin still has its thumbnail
    let binned = |id: &str| id.parse().ok().and_then(|id: i64| lib.photo(id)).filter(|p| p.in_bin());
    if let Some(p) = path.strip_prefix("/t/").and_then(|id| photo(id).or_else(|| binned(id))) {
        return match g.thumbs.get(p) {
            Some(jpeg) => Response::builder()
                .header(header::CONTENT_TYPE, "image/jpeg")
                .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
                .body(jpeg.to_vec())
                .unwrap_or_else(|_| nothing(StatusCode::INTERNAL_SERVER_ERROR)),
            None => nothing(StatusCode::NOT_FOUND),
        };
    }
    if let Some(p) = path.strip_prefix("/f/").and_then(photo) {
        let range = request.headers().get(header::RANGE).and_then(|v| v.to_str().ok());
        return file(p, range).unwrap_or_else(|_| nothing(StatusCode::NOT_FOUND));
    }
    nothing(StatusCode::NOT_FOUND)
}

fn file(p: &Photo, range: Option<&str>) -> std::io::Result<Response<Vec<u8>>> {
    let mut f = File::open(&p.path)?;
    let len = f.metadata()?.len();
    let head = Response::builder().header(header::CONTENT_TYPE, mime(&p.name)).header(header::ACCEPT_RANGES, "bytes");
    let (from, to) = match range {
        None if !p.video => (0, len),
        // a video without a range: start it off, the player asks on from there
        None => (0, len.min(PIECE)),
        Some(r) => match span(r, len) {
            Some((a, b)) => (a, b.min(a + PIECE)),
            None => {
                let mut r = nothing(StatusCode::RANGE_NOT_SATISFIABLE);
                if let Ok(v) = format!("bytes */{len}").parse() {
                    r.headers_mut().insert(header::CONTENT_RANGE, v);
                }
                return Ok(r);
            }
        },
    };
    let mut body = Vec::with_capacity((to - from) as usize);
    f.seek(SeekFrom::Start(from))?;
    f.take(to - from).read_to_end(&mut body)?;
    let head = if from == 0 && to == len && range.is_none() {
        head.header(header::CACHE_CONTROL, "max-age=3600")
    } else {
        head.status(StatusCode::PARTIAL_CONTENT).header(header::CONTENT_RANGE, format!("bytes {from}-{}/{len}", to.max(1) - 1))
    };
    head.body(body).map_err(std::io::Error::other)
}

/// "bytes=5-9" of a file `len` long -> (5, 10)
pub fn span(range: &str, len: u64) -> Option<(u64, u64)> {
    let (a, b) = range.strip_prefix("bytes=")?.split(',').next()?.trim().split_once('-')?;
    let (from, to) = match (a.parse::<u64>().ok(), b.parse::<u64>().ok()) {
        (Some(a), Some(b)) => (a, b.saturating_add(1).min(len)),
        (Some(a), None) if b.is_empty() => (a, len),
        (None, Some(n)) if a.is_empty() => (len.saturating_sub(n), len),
        _ => return None,
    };
    (from < to).then_some((from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(span("bytes=0-", 100), Some((0, 100)));
        assert_eq!(span("bytes=5-9", 100), Some((5, 10)));
        assert_eq!(span("bytes=90-900", 100), Some((90, 100)));
        assert_eq!(span("bytes=-10", 100), Some((90, 100)));
        assert_eq!(span("bytes=100-", 100), None);
        assert_eq!(span("bytes=9-5", 100), None);
        assert_eq!(span("bytes=x-5", 100), None);
        assert_eq!(span("items=0-5", 100), None);
        assert_eq!(span("bytes=0-", 0), None);
    }

    #[test]
    fn a_video_comes_in_pieces_and_a_photo_whole() {
        let f = std::env::temp_dir().join(format!("vrg-serve-{}.mp4", std::process::id()));
        std::fs::write(&f, vec![7u8; 5 << 20]).unwrap();
        let mut p = Photo { path: f.to_string_lossy().into_owned(), name: "a.mp4".into(), video: true, ..Default::default() };
        let r = file(&p, Some("bytes=1048576-")).unwrap();
        assert_eq!((r.status(), r.body().len()), (StatusCode::PARTIAL_CONTENT, 2 << 20));
        assert_eq!(r.headers()[header::CONTENT_RANGE], "bytes 1048576-3145727/5242880");
        (p.video, p.name) = (false, "a.png".into());
        let r = file(&p, None).unwrap();
        assert_eq!((r.status(), r.body().len()), (StatusCode::OK, 5 << 20));
        let _ = std::fs::remove_file(f);
    }

    #[test]
    fn the_newest_job_goes_first() {
        let pool = Pool::new(1);
        let (tx, rx) = std::sync::mpsc::channel();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        pool.run(move || wait.recv().unwrap());
        std::thread::sleep(std::time::Duration::from_millis(50));
        for i in 0..3 {
            let tx = tx.clone();
            pool.run(move || tx.send(i).unwrap());
        }
        go.send(()).unwrap();
        assert_eq!([rx.recv().unwrap(), rx.recv().unwrap(), rx.recv().unwrap()], [2, 1, 0]);
    }
}
