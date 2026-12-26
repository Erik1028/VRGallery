//! The window and the tray icon. Closing the window can leave the app in the tray; the window itself
//! is gone then, web view and all, and is made again when it is wanted.

use crate::{edit::hwnd, share, shell, Gallery};
use std::path::Path;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    utils::config::Color,
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

const PLACE: &str = "window-rust.json";

/// Bring the window up. `go`: where to in it ("", "home" or "newest").
pub fn show(app: &AppHandle, go: &str) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if !go.is_empty() {
            let _ = app.emit("go", go);
        }
        return;
    }
    *app.state::<Gallery>().first.lock().unwrap() = go.to_owned();
    let app = app.clone();
    // not on the thread that runs the windows: making one waits for it
    std::thread::spawn(move || {
        if let Err(e) = make(&app) {
            eprintln!("no window: {e}");
        }
    });
}

fn make(app: &AppHandle) -> tauri::Result<()> {
    let g = app.state::<Gallery>();
    let (skin, ground) = look(&g);
    // the page knows its look before its first line is drawn: it never opens in another one
    let w = WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
        .background_color(ground)
        .initialization_script(format!("window.SKIN = '{skin}';"))
        .visible(false)
        .build()?;
    dress(app);
    if !g.plain {
        put_back(&w, &g.dir);
        let (this, dir) = (w.clone(), g.dir.clone());
        w.on_window_event(move |e| {
            if let WindowEvent::CloseRequested { .. } = e {
                remember(&this, &dir);
            }
        });
    }
    w.show()?;
    w.set_focus()
}

/// The saved look, and the colour behind everything in it.
fn look(g: &Gallery) -> (String, Color) {
    let s = g.settings.read().unwrap();
    let ground = match (s.skin.as_str(), s.palette.as_str()) {
        ("cyber", _) => Color(0x0b, 0x0a, 0x0c, 255),
        ("win95", _) => Color(0xc0, 0xc0, 0xc0, 255),
        (_, "ember") => Color(0x14, 0x10, 0x10, 255),
        _ => Color(0x0d, 0x0f, 0x15, 255),
    };
    (s.skin.clone(), ground)
}

/// What a look changes about the window itself: Windows 11 rounds its corners, 1995 and the HUD do not.
pub fn dress(app: &AppHandle) {
    let (skin, ground) = look(&app.state::<Gallery>());
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_background_color(Some(ground));
    }
    shell::square(hwnd(app), skin != "modern");
}

/// Where the window was: [x, y, width, height, maximized], in pixels of the screen.
fn remember(w: &WebviewWindow, dir: &Path) {
    let (Ok(p), Ok(s), Ok(max), Ok(false)) = (w.outer_position(), w.inner_size(), w.is_maximized(), w.is_minimized()) else { return };
    let file = dir.join(PLACE);
    let mut place = (p.x, p.y, s.width, s.height, max);
    if max {
        // the size it goes back to is the one from before
        if let Some(old) = placed(&file) {
            place = (old.0, old.1, old.2, old.3, true);
        }
    }
    let _ = std::fs::write(file, serde_json::to_vec(&place).unwrap_or_default());
}

fn placed(file: &Path) -> Option<(i32, i32, u32, u32, bool)> {
    serde_json::from_slice(&std::fs::read(file).ok()?).ok()
}

fn put_back(w: &WebviewWindow, dir: &Path) {
    let Some((x, y, width, height, max)) = placed(&dir.join(PLACE)) else { return };
    // the monitor it was on may be off today: enough of the title bar has to be on one that is there
    let seen = w.available_monitors().unwrap_or_default().iter().any(|m| {
        let (p, s) = (m.position(), m.size());
        x + width as i32 - 120 > p.x && x + 120 < p.x + s.width as i32 && y >= p.y - 8 && y + 40 < p.y + s.height as i32
    });
    if seen && width >= 300 && height >= 200 {
        let _ = w.set_position(PhysicalPosition::new(x, y));
        let _ = w.set_size(PhysicalSize::new(width, height));
        // again: a monitor with another scale changes the size on the way
        let _ = w.set_position(PhysicalPosition::new(x, y));
        let _ = w.set_size(PhysicalSize::new(width, height));
    }
    if max {
        let _ = w.maximize();
    }
}

pub fn tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let (open, home, quit) = (item("open", "Open VR Gallery")?, item("home", "Home")?, item("quit", "Quit")?);
    let (slides, desktop) = (item("slides", "Slideshow of favorites")?, item("desktop", "Another favorite on the desktop")?);
    let line = || PredefinedMenuItem::separator(app);
    let menu = Menu::with_items(app, &[&open, &home, &line()?, &slides, &desktop, &line()?, &quit])?;
    let mut icon = TrayIconBuilder::with_id("main").tooltip("VR Gallery (Rust preview)").menu(&menu).show_menu_on_left_click(false);
    if let Some(i) = app.default_window_icon() {
        icon = icon.icon(i.clone());
    }
    icon.on_menu_event(|app, e| match e.id().as_ref() {
        "open" => show(app, ""),
        "home" => show(app, "home"),
        "slides" => show(app, "slides"),
        "desktop" => {
            let app = app.clone();
            std::thread::spawn(move || {
                if let Err(e) = share::any_wallpaper(&app.state::<Gallery>()) {
                    show(&app, "");
                    let _ = app.emit("say", e);
                }
            });
        }
        "quit" => {
            if let Some(w) = app.get_webview_window("main") {
                remember(&w, &app.state::<Gallery>().dir);
            }
            app.exit(0);
        }
        _ => {}
    })
    .on_tray_icon_event(|icon, e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            show(icon.app_handle(), "");
        }
    })
    .build(app)?;
    Ok(())
}
