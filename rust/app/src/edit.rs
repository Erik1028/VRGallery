//! What the window can change. Every command answers with an error to show, or with what it did.

use crate::{files, Gallery};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::{path::Path, sync::PoisonError};
use tauri::{AppHandle, Manager, State};
use vrg_core::{convert, index, sig, write::Answer, Photo};

/// Photos on disk that the library has not indexed yet have nothing to write to.
pub fn known(g: &Gallery, ids: &[i64]) -> Answer<Vec<i64>> {
    let lib = g.lib();
    let l: Vec<i64> = ids.iter().filter_map(|&i| lib.photo(i)).map(|p| p.id).filter(|&i| i > 0).collect();
    if l.is_empty() { Err("This photo is still being added to the library. Try again in a moment.".into()) } else { Ok(l) }
}

fn paths(g: &Gallery, ids: &[i64]) -> Vec<(i64, String)> {
    let lib = g.lib();
    ids.iter().filter_map(|&i| lib.photo(i)).map(|p| (p.id, p.path.clone())).collect()
}

pub fn hwnd(app: &AppHandle) -> isize {
    app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize)
}

fn is_png(p: &Photo) -> bool {
    !p.missing && p.name.to_lowercase().ends_with(".png")
}

/// What a menu or a question needs to know about a selection.
#[tauri::command]
pub fn about(g: State<Gallery>, ids: Vec<i64>) -> Value {
    let lib = g.lib();
    let l: Vec<&Photo> = ids.iter().filter_map(|&i| lib.photo(i)).collect();
    json!({
        "count": l.len(),
        "bytes": l.iter().map(|p| p.size).sum::<u64>(),
        "pngs": l.iter().filter(|p| is_png(p)).count(),
        "png_bytes": l.iter().filter(|p| is_png(p)).map(|p| p.size).sum::<u64>(),
        "all_favorite": l.iter().all(|p| p.favorite),
        "rating": l.first().map(|p| p.rating).filter(|r| l.iter().all(|p| p.rating == *r)),
        "albums": lib.albums.iter().filter(|a| l.iter().all(|p| p.albums.contains(&a.id))).map(|a| a.id).collect::<Vec<_>>(),
    })
}

#[tauri::command(async)]
pub fn favorite(g: State<Gallery>, ids: Vec<i64>, on: bool) -> Answer<()> {
    g.edit.favorite(&known(&g, &ids)?, on)?;
    g.changed(false);
    Ok(())
}

#[tauri::command(async)]
pub fn rate(g: State<Gallery>, ids: Vec<i64>, stars: u8) -> Answer<()> {
    g.edit.rate(&known(&g, &ids)?, stars)?;
    g.changed(false);
    Ok(())
}

#[tauri::command(async)]
pub fn album_new(g: State<Gallery>, name: String, ids: Vec<i64>) -> Answer<i64> {
    let album = g.edit.album_new(&name)?;
    if !ids.is_empty() {
        g.edit.album_add(album, &known(&g, &ids)?)?;
    }
    g.changed(false);
    Ok(album)
}

#[tauri::command(async)]
pub fn album_add(g: State<Gallery>, album: i64, ids: Vec<i64>) -> Answer<()> {
    g.edit.album_add(album, &known(&g, &ids)?)?;
    g.changed(false);
    Ok(())
}

#[tauri::command(async)]
pub fn album_remove(g: State<Gallery>, album: i64, ids: Vec<i64>) -> Answer<()> {
    g.edit.album_remove(album, &known(&g, &ids)?)?;
    g.changed(false);
    Ok(())
}

#[tauri::command(async)]
pub fn album_rename(g: State<Gallery>, album: i64, name: String) -> Answer<()> {
    g.edit.album_rename(album, &name)?;
    g.changed(false);
    Ok(())
}

/// -> the photos that were in it
#[tauri::command(async)]
pub fn album_delete(g: State<Gallery>, album: i64) -> Answer<Vec<i64>> {
    let had = g.edit.album_delete(album)?;
    g.changed(false);
    Ok(had)
}

#[tauri::command(async)]
pub fn recycle(g: State<Gallery>, ids: Vec<i64>) -> Answer<Value> {
    let (done, error) = to_bin(&g, &ids);
    g.changed(true);
    Ok(json!({"done": done, "error": error}))
}

/// -> the photos that went, and what kept the others
pub fn to_bin(g: &Gallery, ids: &[i64]) -> (Vec<i64>, String) {
    let all = paths(g, ids);
    let (gone, error) = g.bin.recycle(&all.iter().map(|x| x.1.clone()).collect::<Vec<_>>());
    let gone: HashSet<String> = gone.into_iter().collect();
    let done: Vec<i64> = all.iter().filter(|x| gone.contains(&x.1)).map(|x| x.0).collect();
    if let Ok(ids) = known(g, &done) {
        // the files are in the bin already: a note that cannot be written now is written later
        if g.edit.recycled(&ids).is_err() {
            g.unnoted.lock().unwrap_or_else(PoisonError::into_inner).extend(ids);
        }
    }
    (done, error)
}

/// What the database would not take when it happened: these were recycled.
pub fn note_later(g: &Gallery) {
    let mut late = g.unnoted.lock().unwrap_or_else(PoisonError::into_inner);
    if late.is_empty() {
        return;
    }
    let away: Vec<i64> = paths(g, &late).into_iter().filter(|x| !Path::new(&x.1).exists()).map(|x| x.0).collect();
    if away.is_empty() || g.edit.recycled(&away).is_ok() {
        late.clear();
    }
}

#[tauri::command(async)]
pub fn restore(g: State<Gallery>, ids: Vec<i64>) -> Answer<Value> {
    let all = paths(&g, &ids);
    let back: HashSet<String> = g.bin.restore(&all.iter().map(|x| x.1.clone()).collect::<Vec<_>>()).into_iter().collect();
    let done: Vec<i64> = all.iter().filter(|x| back.contains(&x.1)).map(|x| x.0).collect();
    if let Ok(ids) = known(&g, &done) {
        g.edit.restored(&ids)?;
    }
    g.changed(true);
    Ok(json!({"done": done, "missing": all.len() - done.len()}))
}

/// PNGs become JPGs, one after the other. The library follows first and the original is recycled last,
/// so whatever stops this half way, no photo loses its stars or its file.
#[tauri::command(async)]
pub fn convert(app: AppHandle, g: State<Gallery>, ids: Vec<i64>) -> Answer<Value> {
    if index::other_app(&g.dir) {
        return Err("Close the old VR Gallery first: it could take the new files for new photos.".into());
    }
    let ids = known(&g, &ids)?;
    let _still = g.moving.lock().unwrap_or_else(PoisonError::into_inner);
    let lib = g.lib();
    let l: Vec<&Photo> = ids.iter().filter_map(|&i| lib.photo(i)).filter(|p| is_png(p)).collect();
    let quality = g.settings.read().unwrap().jpeg_quality;
    let (mut done, mut saved, mut errors) = (0, 0i64, Vec::new());
    for (i, p) in l.iter().enumerate() {
        g.busy(&app, &format!("Converting to JPG · {} of {}", i + 1, l.len()));
        match one(&g, p, quality) {
            Ok(size) => (done, saved) = (done + 1, saved + p.size as i64 - size as i64),
            Err(e) => errors.push(format!("{}: {e}", p.name)),
        }
    }
    g.busy(&app, "");
    g.changed(true);
    Ok(json!({"done": done, "saved": saved, "errors": errors}))
}

/// -> the size of the JPG
fn one(g: &Gallery, p: &Photo, quality: u8) -> Answer<u64> {
    let new = convert::to_jpg(Path::new(&p.path), quality)?;
    let undo = |e: String| {
        let _ = std::fs::remove_file(&new.path);
        e
    };
    convert::move_thumb(&g.dir, p, &new);
    g.edit.moved(p.id, &new.path.to_string_lossy(), new.size, new.mtime).map_err(undo)?;
    let (gone, e) = g.bin.recycle(&[p.path.clone()]);
    if gone.is_empty() {
        // the original stays, so the photo stays with it; the copy goes only when the library is back
        g.edit.moved(p.id, &p.path, p.size, p.mtime)?;
        return Err(undo(e));
    }
    Ok(new.size)
}

#[tauri::command]
pub fn open_bin() {
    files::open_bin();
}

/// Only files that are still there; the drag itself has to run on the window's thread.
#[tauri::command(async)]
pub fn drag(app: AppHandle, g: State<Gallery>, ids: Vec<i64>) {
    let l: Vec<String> = paths(&g, &ids).into_iter().map(|x| x.1).filter(|p| std::path::Path::new(p).is_file()).collect();
    if l.is_empty() {
        return;
    }
    let window = hwnd(&app);
    let _ = app.run_on_main_thread(move || files::drag(windows::Win32::Foundation::HWND(window as *mut _), &l));
}

/// One photo goes as a picture, several as files. -> what to say about it
#[tauri::command(async)]
pub fn copy(app: AppHandle, g: State<Gallery>, ids: Vec<i64>) -> Answer<String> {
    copy_now(&app, &g, &ids)
}

pub fn copy_now(app: &AppHandle, g: &Gallery, ids: &[i64]) -> Answer<String> {
    let lib = g.lib();
    let l: Vec<&Photo> = ids.iter().filter_map(|&i| lib.photo(i)).filter(|p| !p.missing).collect();
    match l.as_slice() {
        [] => Err("There is nothing to copy.".into()),
        [p] if !p.video => {
            let max = g.settings.read().unwrap().copy_px;
            let (w, h) = files::copy_picture(hwnd(app), &p.path, max)?;
            Ok(format!("Photo copied to the clipboard ({w}×{h})."))
        }
        l => {
            files::copy_files(hwnd(app), &l.iter().map(|p| p.path.clone()).collect::<Vec<_>>())?;
            Ok(if l.len() == 1 { "Video copied to the clipboard.".into() } else { format!("{} files copied to the clipboard.", l.len()) })
        }
    }
}

fn signature(g: &Gallery, id: i64, frame: [f64; 4]) -> Option<Vec<u8>> {
    let path = g.lib().photo(id).filter(|p| !p.video)?.path.clone();
    let img = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    sig::signature(&img.to_rgb8(), frame)
}

/// Who might be in a box just drawn: the people known to have been there, then those tagged most.
#[tauri::command(async)]
pub fn who(g: State<Gallery>, id: i64, frame: [f64; 4]) -> Value {
    let lib = g.lib();
    let Some(p) = lib.photo(id) else { return json!({"there": [], "often": [], "guess": null}) };
    let name = |n: &u32| lib.names[*n as usize].as_str();
    let mut there: Vec<&str> = p.players.iter().filter(|n| !p.tags.contains(n)).map(name).collect();
    there.sort_unstable();
    let mut count = std::collections::HashMap::<&str, usize>::new();
    for t in lib.photos.iter().flat_map(|p| &p.tags).filter(|n| !p.tags.contains(n) && !p.players.contains(n)) {
        *count.entry(name(t)).or_default() += 1;
    }
    let mut often: Vec<(&str, usize)> = count.into_iter().collect();
    often.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let often: Vec<&str> = often.into_iter().take(24).map(|x| x.0).collect();
    let stored = g.edit.signatures().unwrap_or_default();
    let among = if there.is_empty() { &often } else { &there };
    let sig = signature(&g, id, frame);
    let guess = sig.as_deref().and_then(|s| {
        let known = among.iter().filter_map(|n| stored.get(*n).map(|l| (*n, l)));
        sig::suggest(s, known).filter(|x| x.1).map(|x| x.0)
    });
    json!({"there": there, "often": often, "guess": guess})
}

#[tauri::command(async)]
pub fn tag(g: State<Gallery>, id: i64, name: String, frame: [f64; 4]) -> Answer<()> {
    let id = known(&g, &[id])?[0];
    g.edit.tag(id, &name, frame, signature(&g, id, frame).as_deref())?;
    g.changed(false);
    Ok(())
}

#[tauri::command(async)]
pub fn untag(g: State<Gallery>, id: i64, name: String) -> Answer<()> {
    g.edit.untag(known(&g, &[id])?[0], &name)?;
    g.changed(false);
    Ok(())
}
