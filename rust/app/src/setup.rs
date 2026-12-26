//! The settings page.

use crate::{edit::hwnd, http, me, shell, window, Gallery};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, State};
use std::{path::Path, time::Duration};
use vrg_core::{index, log, scan, settings::usual_folder, write::Answer, Settings};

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
        "tray": s.close_to_tray, "hidden": s.start_minimized, "autostart": shell::autostart(), "check_updates": s.check_updates, "version": env!("CARGO_PKG_VERSION"),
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

/// What the first page tells: where photos and logs were found.
#[tauri::command(async)]
pub fn welcome(g: State<Gallery>) -> Value {
    let folder = Settings::load(&g.dir).folders.into_iter().next().unwrap_or_else(usual_folder);
    let (count, more, error) = match scan::count(&folder, Duration::from_secs(1)) {
        Ok((n, more)) => (n, more, String::new()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (0, false, String::new()),
        Err(e) => (0, false, e.to_string()),
    };
    let vrcx = std::env::var_os("APPDATA").is_some_and(|d| Path::new(&d).join("VRCX").is_dir());
    json!({"folder": folder, "there": folder.is_dir(), "count": count, "more": more, "error": error, "logs": log::find(&g.logs).len(), "log_dir": g.logs, "vrcx": vrcx})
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
