//! The settings page.

use crate::{edit::hwnd, http, me, shell, window, Gallery};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, State};
use vrg_core::{index, write::Answer, Settings};

#[tauri::command(async)]
pub fn settings(g: State<Gallery>) -> Value {
    let s = g.settings.read().unwrap().clone();
    let (mut thumbs, mut bytes) = (0, 0);
    for e in std::fs::read_dir(g.dir.join("thumbs")).into_iter().flatten().flatten() {
        thumbs += 1;
        bytes += e.metadata().map_or(0, |m| m.len());
    }
    let folders: Vec<Value> = s.folders.iter().map(|f| json!({"path": f, "there": f.is_dir()})).collect();
    json!({
        "folders": folders, "names": me(&g, &g.lib()), "accent": s.accent, "palette": s.palette, "skin": s.skin,
        "jpeg_quality": s.jpeg_quality, "copy_mode": if s.copy_px == 0 { "original" } else { "jpeg" },
        "locked": index::other_app(&g.dir), "dir": g.dir, "thumbs": thumbs, "thumb_bytes": bytes,
        "tray": s.close_to_tray, "hidden": s.start_minimized, "autostart": shell::autostart(false), "old_autostart": shell::autostart(true),
        "doors": g.services.about(&s),
        "webhook": s.webhook, "share_captioned": s.share_captioned, "slideshow_secs": s.slideshow_secs,
        "frame": {"dir": s.frame_dir, "cmd": s.frame_cmd, "captioned": s.frame_captioned},
        "backup": {"dir": s.backup_dir, "check": s.backup_check},
        "db_bytes": std::fs::metadata(g.dir.join("vrgallery.db")).map_or(0, |m| m.len()),
    })
}

#[tauri::command(async)]
pub fn set(app: AppHandle, g: State<Gallery>, key: String, value: Value) -> Answer<()> {
    if key == "autostart" {
        return if g.plain { Err("Not while testing.".into()) } else { shell::set_autostart(value == true) };
    }
    Settings::change(&g.dir, &key, &value)?;
    if key.starts_with("phone_") || key.starts_with("api_") {
        *g.settings.write().unwrap() = Settings::load(&g.dir);
        g.services.follow(&app);
    }
    if key == "skin" {
        // at once: the watcher finds nothing new in the settings after this, so the page hears it from here
        *g.settings.write().unwrap() = Settings::load(&g.dir);
        window::dress(&app);
        let _ = app.emit("library", ());
    }
    g.changed(key == "folders");
    Ok(())
}

/// Another key for "phone" or "api": whoever has the old one is out.
#[tauri::command(async)]
pub fn new_key(app: AppHandle, g: State<Gallery>, door: String) -> Answer<()> {
    set(app, g, format!("{door}_token"), json!(http::new_key()))
}

/// Windows' own folder window. -> None when it was cancelled
#[tauri::command(async)]
pub fn pick_folder(app: AppHandle) -> Option<String> {
    let window = hwnd(&app);
    // it wants a thread of its own kind, and the ones commands run on are shared
    std::thread::spawn(move || shell::pick_folder(window)).join().ok().flatten()
}

#[tauri::command]
pub fn open_folder(g: State<Gallery>) {
    shell::open_folder(&g.dir);
}
