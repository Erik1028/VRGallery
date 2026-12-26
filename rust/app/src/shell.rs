//! The few things asked of Windows itself.

use std::{ffi::c_void, os::windows::process::CommandExt, path::Path, process::Command};

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(security: *const c_void, owner: i32, name: *const u16) -> *mut c_void;
    fn GetLastError() -> u32;
}
#[link(name = "user32")]
extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
    fn ShowWindow(window: *mut c_void, how: i32) -> i32;
    fn SetForegroundWindow(window: *mut c_void) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Is VRChat's window there?
pub fn game_open() -> bool {
    unsafe { !FindWindowW(wide("UnityWndClass").as_ptr(), wide("VRChat").as_ptr()).is_null() }
}

/// Held for as long as the app runs.
pub struct OnlyOne(#[allow(dead_code)] *mut c_void);

/// One window per library; a second start brings the first one to the front.
pub fn only_one(dir: &Path) -> Option<OnlyOne> {
    let name: String = dir.to_string_lossy().to_lowercase().replace(['\\', '/', ':'], "_");
    unsafe {
        let m = CreateMutexW(std::ptr::null(), 0, wide(&format!("VRGalleryRust{name}")).as_ptr());
        const ALREADY_EXISTS: u32 = 183;
        if GetLastError() != ALREADY_EXISTS {
            return Some(OnlyOne(m));
        }
        let w = FindWindowW(std::ptr::null(), wide("VR Gallery (Rust preview)").as_ptr());
        if !w.is_null() {
            const RESTORE: i32 = 9;
            ShowWindow(w, RESTORE);
            SetForegroundWindow(w);
        }
    }
    None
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
        let url = format!("https://vrchat.com/home/world/{id}");
        let _ = Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", &url]).spawn();
    }
}

fn is_world(id: &str) -> bool {
    id.strip_prefix("wrld_").is_some_and(|x| !x.is_empty() && x.len() <= 64 && x.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_world_ids_are_opened() {
        assert!(super::is_world("wrld_4cf554b4-430c-4f8f-b53e-1f294eed230b"));
        for bad in ["", "wrld_", "usr_4cf554b4", "wrld_1&calc", "wrld_1/../x", "wrld_1\" x"] {
            assert!(!super::is_world(bad), "{bad}");
        }
    }
}
