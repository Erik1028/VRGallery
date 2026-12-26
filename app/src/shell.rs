//! The few things asked of Windows itself.

use std::{
    ffi::c_void,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use windows::{
    core::{w, PCWSTR},
    Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ},
};

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(security: *const c_void, owner: i32, name: *const u16) -> *mut c_void;
    fn GetLastError() -> u32;
    fn CreateEventW(security: *const c_void, manual: i32, set: i32, name: *const u16) -> *mut c_void;
    fn SetEvent(event: *mut c_void) -> i32;
    fn WaitForMultipleObjects(n: u32, what: *const *mut c_void, all: i32, ms: u32) -> u32;
    fn GetLogicalDrives() -> u32;
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetDiskFreeSpaceExW(dir: *const u16, ours: *mut u64, all: *mut u64, free: *mut u64) -> i32;
    fn SetThreadExecutionState(what: u32) -> u32;
}
#[link(name = "user32")]
extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
    fn AllowSetForegroundWindow(process: u32) -> i32;
    fn SystemParametersInfoW(what: u32, number: u32, data: *const c_void, how: u32) -> i32;
    fn MessageBoxW(window: *mut c_void, text: *const u16, title: *const u16, how: u32) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(window: *mut c_void, what: u32, value: *const c_void, size: u32) -> i32;
}

/// Square corners on a window, or whatever Windows gives it. Windows 10 knows no others and says no.
pub fn square(window: isize, on: bool) {
    const CORNERS: u32 = 33;
    let how: u32 = on.into(); // DWMWCP_DEFAULT, DWMWCP_DONOTROUND
    unsafe { DwmSetWindowAttribute(window as *mut c_void, CORNERS, (&raw const how).cast(), 4) };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Is VRChat's window there?
pub fn game_open() -> bool {
    unsafe { !FindWindowW(wide("UnityWndClass").as_ptr(), wide("VRChat").as_ptr()).is_null() }
}

pub enum Call {
    /// The app was started again.
    Show,
    /// The installer wants to put another version in its place.
    Quit,
}

/// How others reach the app that runs.
pub struct Called([isize; 2]);

impl Called {
    pub fn each(self, f: impl Fn(Call) + Send + 'static) {
        std::thread::spawn(move || loop {
            const FOREVER: u32 = u32::MAX;
            match unsafe { WaitForMultipleObjects(2, self.0.as_ptr().cast(), 0, FOREVER) } {
                0 => f(Call::Show),
                1 => f(Call::Quit),
                _ => return,
            }
        });
    }
}

/// One app per library; a second start calls the first one, and is None. The names it goes by are
/// Windows' to keep for as long as the app runs.
pub fn only_one(dir: &Path) -> Option<Called> {
    let name: String = dir.to_string_lossy().to_lowercase().replace(['\\', '/', ':'], "_");
    unsafe {
        CreateMutexW(std::ptr::null(), 0, wide(&format!("VRGalleryRust{name}")).as_ptr());
        const ALREADY_EXISTS: u32 = 183;
        let first = GetLastError() != ALREADY_EXISTS;
        let call = CreateEventW(std::ptr::null(), 0, 0, wide(&format!("VRGalleryRustShow{name}")).as_ptr());
        if first {
            // installer/Setup.cs knows this name
            let quit = CreateEventW(std::ptr::null(), 0, 0, wide(&format!("VRGalleryRustQuit{name}")).as_ptr());
            return Some(Called([call as isize, quit as isize]));
        }
        // the one started by a click may come to the front, and passes that on
        const ANYONE: u32 = u32::MAX;
        AllowSetForegroundWindow(ANYONE);
        SetEvent(call);
    }
    None
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// The Python app's name there too: an update in its place goes on starting with Windows.
const RUN_AS: &str = "VR Gallery";
/// What this app was called there before.
const RAN_AS: [&str; 2] = ["VRChronicle", "VR Gallery (Rust preview)"];

/// The program one of the lines starts.
fn started(key: PCWSTR, name: &str) -> Option<PathBuf> {
    let (name, mut line, mut size) = (wide(name), [0u16; 2048], 4096u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, Some(line.as_mut_ptr().cast()), Some(&mut size)) }.ok().ok()?;
    let line = String::from_utf16_lossy(&line[..(size as usize / 2).saturating_sub(1)]);
    let line = line.trim();
    Some(match line.strip_prefix('"') {
        Some(l) => l.split('"').next()?.into(),
        None => line.split(" --").next()?.into(),
    })
}

fn forget(key: PCWSTR, name: &str) -> windows::core::Result<()> {
    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, PCWSTR(wide(name).as_ptr())) }.ok()
}

fn this() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Does Windows start it?
pub fn autostart() -> bool {
    started(RUN, RUN_AS).is_some_and(|p| same(&p, &this()))
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let done = if on {
        let (name, line) = (wide(RUN_AS), wide(&format!("\"{}\" --tray", this().display())));
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, PCWSTR(name.as_ptr()), REG_SZ.0, Some(line.as_ptr().cast()), line.len() as u32 * 2) }.ok()
    } else if autostart() {
        forget(RUN, RUN_AS)
    } else {
        return Ok(());
    };
    done.map_err(|e| format!("Windows did not take it: {}", e.message()))
}

/// Lines from an earlier name of the app that start nothing any more.
pub fn drop_dead_autostart() {
    dead(RUN);
}

fn dead(key: PCWSTR) {
    for name in RAN_AS {
        // on a drive that is not there it may be back tomorrow
        if started(key, name).is_some_and(|p| p.is_absolute() && !p.exists() && p.ancestors().last().is_some_and(Path::exists)) {
            let _ = forget(key, name);
        }
    }
}

/// A question before there is a window. -> yes
pub fn ask(text: &str) -> bool {
    const YES_NO: u32 = 4;
    const WARNING: u32 = 0x30;
    const YES: i32 = 6;
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide("VR Gallery").as_ptr(), YES_NO | WARNING) == YES }
}

pub fn set_wallpaper(file: &Path) -> bool {
    const SET_WALLPAPER: u32 = 0x14;
    const KEEP_AND_TELL: u32 = 3;
    unsafe { SystemParametersInfoW(SET_WALLPAPER, 0, wide(&file.to_string_lossy()).as_ptr().cast(), KEEP_AND_TELL) != 0 }
}

/// The PC does not fall asleep while this thread works.
pub fn stay_awake() {
    const FROM_NOW_ON: u32 = 0x8000_0000;
    const SYSTEM: u32 = 1;
    unsafe { SetThreadExecutionState(FROM_NOW_ON | SYSTEM) };
}

pub fn free(dir: &Path) -> Option<u64> {
    let mut n = 0;
    let none = std::ptr::null_mut();
    (unsafe { GetDiskFreeSpaceExW(wide(&dir.to_string_lossy()).as_ptr(), &mut n, none, none) } != 0).then_some(n)
}

/// Disks other than Windows' own; an empty DVD drive is not asked anything.
pub fn drives() -> Vec<PathBuf> {
    const DISKS: [u32; 2] = [2, 3];
    let own = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).to_uppercase();
    let there = unsafe { GetLogicalDrives() };
    let l = (0..26u8).filter(|i| there >> i & 1 == 1).map(|i| format!("{}:", char::from(b'A' + i))).filter(|d| *d != own);
    l.map(|d| d + "\\").filter(|d| DISKS.contains(&unsafe { GetDriveTypeW(wide(d).as_ptr()) })).map(PathBuf::from).collect()
}

/// Without a window, and not for longer than that.
pub fn run_hidden(exe: &Path, args: &[&str], most: Duration) {
    const HIDDEN: u32 = 0x0800_0000;
    let Ok(mut c) = Command::new(exe).args(args).creation_flags(HIDDEN).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return };
    let from = Instant::now();
    while c.try_wait().is_ok_and(|x| x.is_none()) {
        if from.elapsed() > most {
            let _ = c.kill();
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub fn reveal(path: &str) {
    // Explorer reads its own command line: the quotes go around the path, not the argument
    if !path.contains('"') {
        let _ = Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
    }
}

pub fn open_folder(dir: &Path) {
    let _ = Command::new("explorer.exe").arg(dir).spawn();
}

pub fn pick_folder(window: isize) -> Option<String> {
    use windows::Win32::{
        Foundation::HWND,
        System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
        UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH},
    };
    let ask = || unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        d.Show(Some(HWND(window as *mut _)))?;
        let name = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = name.to_string();
        CoTaskMemFree(Some(name.0 as *const _));
        windows::core::Result::Ok(path.ok())
    };
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let path = ask().ok().flatten();
        CoUninitialize();
        path
    }
}

/// The world's page on vrchat.com. The id comes out of a file, so only the expected shape passes.
pub fn open_world(id: &str) {
    if is_world(id) {
        open_page(&format!("https://vrchat.com/home/world/{id}"));
    }
}

/// In the browser. Only for addresses of our own making.
pub fn open_page(url: &str) {
    let _ = Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn();
}

fn is_world(id: &str) -> bool {
    id.strip_prefix("wrld_").is_some_and(|x| !x.is_empty() && x.len() <= 64 && x.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
}

#[cfg(test)]
mod tests {
    #[test]
    fn drives_and_programs() {
        let l = super::drives();
        assert!(l.iter().all(|d| d.to_string_lossy().len() == 3 && d.to_string_lossy() != "C:\\"), "{l:?}");
        assert!(super::free(&std::env::temp_dir()).is_some_and(|n| n > 0) && super::free("Q:\\none".as_ref()).is_none());
        let t = std::time::Instant::now();
        super::run_hidden("C:\\Windows\\System32\\ping.exe".as_ref(), &["-n", "30", "127.0.0.1"], std::time::Duration::from_millis(200));
        assert!((200..5000).contains(&t.elapsed().as_millis()));
    }

    #[test]
    fn dead_lines_go_and_others_stay() {
        use super::*;
        use windows::Win32::System::Registry::RegDeleteTreeW;
        let own = wide(&format!("Software\\VRGalleryTest-{}", std::process::id()));
        let key = PCWSTR(own.as_ptr());
        let put = |name: &str, line: &str| {
            let (name, line) = (wide(name), wide(line));
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, PCWSTR(name.as_ptr()), REG_SZ.0, Some(line.as_ptr().cast()), line.len() as u32 * 2) }.ok().unwrap();
        };
        put("VRChronicle", "\"C:\\no such\\VRChronicle.exe\" --tray");
        put("VR Gallery (Rust preview)", "C:\\Windows\\explorer.exe --tray");
        put("VR Gallery", "\"C:\\no such\\VRGallery.exe\" --tray");
        put("Other", "\"C:\\no such\\Other.exe\"");
        dead(key);
        let left = ["VRChronicle", "VR Gallery (Rust preview)", "VR Gallery", "Other"].map(|n| started(key, n));
        assert_eq!(left, [None, Some("C:\\Windows\\explorer.exe".into()), Some("C:\\no such\\VRGallery.exe".into()), Some("C:\\no such\\Other.exe".into())]);
        put("VRChronicle", "\"?:\\gone\\VRChronicle.exe\"");
        dead(key);
        assert!(started(key, "VRChronicle").is_some(), "its drive is not there");
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key) }.ok().unwrap();
    }

    #[test]
    fn only_world_ids_are_opened() {
        assert!(super::is_world("wrld_4cf554b4-430c-4f8f-b53e-1f294eed230b"));
        for bad in ["", "wrld_", "usr_4cf554b4", "wrld_1&calc", "wrld_1/../x", "wrld_1\" x"] {
            assert!(!super::is_world(bad), "{bad}");
        }
    }
}
