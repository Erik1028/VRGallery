//! Is there a newer version? One question to GitHub a day, with nothing in it about the library or
//! this PC, and it can be switched off. Getting the new one is left to the person: this opens its page.

use crate::{shell, web, Gallery};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

const API: &str = "https://api.github.com/repos/Erik1028/VRGallery/releases/latest";
const PAGE: &str = "https://github.com/Erik1028/VRGallery/releases/latest";
const OURS: &str = env!("CARGO_PKG_VERSION");

/// 3.1.0-rc1 comes before 3.1.0, and what follows a + says nothing.
fn parts(version: &str) -> Option<([u32; 4], bool)> {
    let v = version.trim().trim_start_matches(['v', 'V']);
    let v = v.split('+').next()?;
    let (numbers, rest) = v.split_once('-').map_or((v, false), |(n, _)| (n, true));
    let mut out = [0; 4];
    for (i, n) in numbers.split('.').enumerate() {
        *out.get_mut(i)? = n.parse().ok()?;
    }
    Some((out, !rest))
}

fn newer(there: &str, here: &str) -> bool {
    matches!((parts(there), parts(here)), (Some(a), Some(b)) if a > b)
}

/// -> the newer version's number, or "" when this is the newest.
fn ask(at: &str) -> Result<String, String> {
    let no = |why: &str| format!("GitHub could not be asked: {why}.");
    match web::get(at).map_err(|e| no(&e))? {
        (200, b) => {
            let v: Value = serde_json::from_slice(&b).map_err(|_| no("it gave no proper answer"))?;
            let tag = v["tag_name"].as_str().filter(|t| parts(t).is_some()).ok_or_else(|| no("it gave no proper answer"))?;
            Ok(if newer(tag, OURS) { tag.trim_start_matches('v').to_owned() } else { String::new() })
        }
        (404, _) => Ok(String::new()), // nothing published yet
        (status, _) => Err(no(&format!("it answered {status}"))),
    }
}

fn look(app: &AppHandle) -> Result<String, String> {
    let g = app.state::<Gallery>();
    let new = ask(g.releases.as_deref().unwrap_or(API))?;
    let mut known = g.update.lock().unwrap();
    if *known != new {
        known.clone_from(&new);
        let _ = app.emit("library", ());
    }
    Ok(new)
}

#[tauri::command(async)]
pub fn check_updates(app: AppHandle) -> Result<Value, String> {
    look(&app).map(|new| json!({"new": new, "here": OURS}))
}

#[tauri::command]
pub fn open_release(g: State<Gallery>) {
    if !g.elsewhere {
        shell::open_page(PAGE);
    }
}

/// Once a day while it runs. Without internet it says nothing, and asks again in an hour.
pub fn run(app: AppHandle) {
    let mut wait = Duration::from_secs(if app.state::<Gallery>().releases.is_some() { 0 } else { 10 });
    let mut from = Instant::now();
    loop {
        if from.elapsed() >= wait && app.state::<Gallery>().settings.read().unwrap().check_updates {
            wait = Duration::from_secs(if look(&app).is_ok() { 24 } else { 1 } * 3600);
            from = Instant::now();
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::newer;

    #[test]
    fn versions() {
        for (a, b) in [("v3.0.1", "3.0.0"), ("3.10.0", "3.9.9"), ("4", "3.9"), ("v3.1.0", "3.1.0-rc1"), ("3.0.0.1", "3.0.0")] {
            assert!(newer(a, b) && !newer(b, a), "{a} {b}");
        }
        for (a, b) in [("3.0", "3.0.0"), ("3.0.0+7", "3.0.0"), ("nightly", "3.0.0"), ("", "3.0.0"), ("3.0.0.0.1", "3.0.0"), ("3.1.0-rc1", "3.1.0")] {
            assert!(!newer(a, b), "{a} {b}");
        }
    }
}
