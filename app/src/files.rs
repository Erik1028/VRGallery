//! Photos leaving the app: the Recycle Bin and back, dragging out, the clipboard.

use std::{
    ffi::c_void,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HANDLE, HWND},
        System::{
            Com::IDataObject,
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData},
            Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
            Ole::{IDropSource, CF_DIB, CF_HDROP, DROPEFFECT_COPY},
        },
        UI::Shell::{
            BHID_DataObject, Common::ITEMIDLIST, ILCreateFromPathW, ILFree, SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SHFileOperationW,
            FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW,
        },
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE},
    },
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Paths one after the other, each closed with a zero and one more at the end.
fn wide_list(paths: &[String]) -> Vec<u16> {
    paths.iter().flat_map(|p| wide(p)).chain([0]).collect()
}

fn delete(paths: &[String], flags: u32) -> Result<(), String> {
    let list = wide_list(paths);
    let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(list.as_ptr()), fFlags: flags as u16, ..Default::default() };
    let code = unsafe { SHFileOperationW(&mut op) };
    if op.fAnyOperationsAborted.as_bool() {
        Err("cancelled".into())
    } else if code != 0 {
        Err(format!("Windows refused it ({code})"))
    } else {
        Ok(())
    }
}

/// Where photos go when they are recycled. `Folder` is for tests: nothing reaches the real bin.
pub enum Bin {
    Windows,
    Folder(PathBuf),
}

impl Bin {
    /// Hands back the paths that are really gone from their place, and what went wrong if any stayed.
    /// WANTNUKEWARNING: where there is no bin (a network drive) Windows asks before deleting for good.
    pub fn recycle(&self, paths: &[String]) -> (Vec<String>, String) {
        let here: Vec<String> = paths.iter().filter(|p| Path::new(p).is_file()).cloned().collect();
        if here.is_empty() {
            return (Vec::new(), "The files are not there any more.".into());
        }
        let done = match self {
            Bin::Windows => delete(&here, (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_SILENT).0),
            Bin::Folder(dir) => here.iter().try_for_each(|p| std::fs::rename(p, dir.join(plain(p))).map_err(|e| e.to_string())),
        };
        // the disk has the last word
        let (gone, stayed): (Vec<_>, Vec<_>) = here.into_iter().partition(|p| !Path::new(p).exists());
        (gone, if stayed.is_empty() { String::new() } else { done.err().unwrap_or_else(|| "some files are in use".into()) })
    }

    /// The paths that are back where they were.
    pub fn restore(&self, paths: &[String]) -> Vec<String> {
        let away: Vec<&String> = paths.iter().filter(|p| !Path::new(p).exists()).collect();
        match self {
            _ if away.is_empty() => {}
            Bin::Windows => undelete(&away),
            Bin::Folder(dir) => away.iter().for_each(|p| drop(std::fs::rename(dir.join(plain(p)), p))),
        }
        paths.iter().filter(|p| Path::new(p).exists()).cloned().collect()
    }
}

fn plain(path: &str) -> String {
    path.replace(['\\', '/', ':'], "_")
}

/// Only a shell verb brings a file back, and its name is in the language of Windows. After winutil.py.
const RESTORE: &str = r#"param([string]$ListFile)
$ErrorActionPreference = 'SilentlyContinue'
$names = @('undelete','restore','visszaállítás','wiederherstellen','restaurer','ripristina','restaurar','herstellen','przywróć','obnovit','återställ','gendan','palauta','geri yükle')
$targets = @{}
foreach ($line in [System.IO.File]::ReadAllLines($ListFile, [System.Text.Encoding]::UTF8)) { if ($line) { $targets[$line.ToLowerInvariant()] = $true } }
$bin = (New-Object -ComObject Shell.Application).Namespace(10)
if ($bin -eq $null) { exit 0 }
foreach ($item in @($bin.Items())) {
  $folder = $bin.GetDetailsOf($item, 1)
  if (-not $folder) { continue }
  # the name as shown may lack its extension; the file in the bin keeps it
  $full = Join-Path $folder $item.Name
  $ext = [System.IO.Path]::GetExtension($item.Path)
  if (-not $targets.ContainsKey($full.ToLowerInvariant())) { $full += $ext }
  if (-not $targets.ContainsKey($full.ToLowerInvariant())) { continue }
  if (Test-Path -LiteralPath $full) { continue }
  $done = $false
  foreach ($v in @($item.Verbs())) {
    if ($names -contains ($v.Name -replace '&','').Trim().ToLowerInvariant()) { $v.DoIt(); $done = $true; break }
  }
  if (-not $done) { $item.InvokeVerb('undelete') }
}
"#;

fn undelete(paths: &[&String]) {
    let dir = std::env::temp_dir().join(format!("vrgallery-restore-{}", std::process::id()));
    let (list, script) = (dir.join("targets.txt"), dir.join("restore.ps1"));
    let lines: Vec<&str> = paths.iter().map(|p| p.as_str()).collect();
    // PowerShell 5 reads a script without the mark as ANSI, and the verbs above have accents
    let ready = std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&list, lines.join("\n")))
        .and_then(|()| std::fs::write(&script, format!("\u{feff}{RESTORE}")));
    if ready.is_ok() {
        const NO_WINDOW: u32 = 0x0800_0000;
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let _ = Command::new(format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe"))
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .arg("-ListFile")
            .arg(&list)
            .creation_flags(NO_WINDOW)
            .output();
    }
    let _ = std::fs::remove_dir_all(dir);
}

pub fn open_bin() {
    let _ = Command::new("explorer.exe").arg("shell:RecycleBinFolder").spawn();
}

/// What Explorer itself would carry for these files.
fn carry(paths: &[String]) -> windows::core::Result<IDataObject> {
    unsafe {
        let lists: Vec<*const ITEMIDLIST> = paths.iter().map(|p| ILCreateFromPathW(PCWSTR(wide(p).as_ptr())).cast_const()).filter(|l| !l.is_null()).collect();
        let items = SHCreateShellItemArrayFromIDLists(&lists);
        for l in lists {
            ILFree(Some(l));
        }
        items?.BindToHandler(None, &BHID_DataObject)
    }
}

/// Runs until the mouse button is let go; has to be on the window's own thread. COPY and nothing
/// else: a move would take the originals out of the VRChat folder.
pub fn drag(window: HWND, paths: &[String]) {
    if let Ok(data) = carry(paths) {
        let _ = unsafe { SHDoDragDrop(Some(window), &data, None::<&IDropSource>, DROPEFFECT_COPY) };
    }
}

/// Everything on the clipboard is replaced by these formats.
fn put(window: isize, formats: &[(u32, Vec<u8>)]) -> Result<(), String> {
    // the clipboard belongs to a window; with ours closed to the tray, to one nobody sees
    let hidden = if window == 0 { unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) }.ok() } else { None };
    let done = put_for(hidden.map_or(window, |h| h.0 as isize), formats);
    if let Some(h) = hidden {
        let _ = unsafe { DestroyWindow(h) };
    }
    done
}

fn put_for(window: isize, formats: &[(u32, Vec<u8>)]) -> Result<(), String> {
    let say = |e: windows::core::Error| format!("The clipboard could not be used: {}", e.message());
    unsafe {
        // another program may hold it for a moment
        let mut open = OpenClipboard(Some(HWND(window as *mut c_void)));
        for _ in 0..20 {
            if open.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
            open = OpenClipboard(Some(HWND(window as *mut c_void)));
        }
        open.map_err(say)?;
        let all = || -> windows::core::Result<()> {
            EmptyClipboard()?;
            for (format, bytes) in formats {
                let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(mem).cast::<u8>(), bytes.len());
                let _ = GlobalUnlock(mem);
                // from here on the memory belongs to Windows
                SetClipboardData(*format, Some(HANDLE(mem.0)))?;
            }
            Ok(())
        };
        let done = all();
        let _ = CloseClipboard();
        done.map_err(say)
    }
}

/// One photo as a picture, for pasting into a chat. -> its size
pub fn copy_picture(window: isize, path: &str, max: u32) -> Result<(u32, u32), String> {
    let mut img = image::ImageReader::open(path).and_then(|r| r.with_guessed_format()).map_err(|e| e.to_string())?.decode().map_err(|e| format!("The picture could not be read: {e}"))?;
    if max > 0 && img.width().max(img.height()) > max {
        img = img.resize(max, max, image::imageops::FilterType::CatmullRom);
    }
    let img = img.to_rgb8();
    let mut png = Vec::new();
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    img.write_with_encoder(PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Sub)).map_err(|e| e.to_string())?;
    let kind = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    put(window, &[(kind, png), (u32::from(CF_DIB.0), dib(&img))])?;
    Ok(img.dimensions())
}

/// Several photos as files, for pasting into a folder or a chat.
pub fn copy_files(window: isize, paths: &[String]) -> Result<(), String> {
    // DROPFILES: where the list starts, a point, "not client area", "wide characters"
    let mut b: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
    b.extend(wide_list(paths).iter().flat_map(|c| c.to_le_bytes()));
    put(window, &[(u32::from(CF_HDROP.0), b)])
}

/// The oldest picture format every program takes: rows from the bottom up, blue first.
fn dib(img: &image::RgbImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let row = (w as usize * 3).div_ceil(4) * 4;
    let mut out = Vec::with_capacity(40 + row * h as usize);
    for v in [40, w, h, 1 | 24 << 16, 0, (row * h as usize) as u32, 0, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    for y in (0..h as usize).rev() {
        let line = &img.as_raw()[y * w as usize * 3..(y + 1) * w as usize * 3];
        out.extend(line.chunks_exact(3).flat_map(|c| [c[2], c[1], c[0]]));
        out.resize(40 + row * (h as usize - y), 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::{
        Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL},
        Ole::OleInitialize,
    };

    fn two_files(tag: &str) -> (PathBuf, Vec<String>) {
        let dir = std::env::temp_dir().join(format!("vrg-files-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let paths = ["one", "kettő"].map(|n| {
            std::fs::create_dir_all(dir.join(n)).unwrap();
            let f = dir.join(n).join("kép 1.png");
            std::fs::write(&f, n).unwrap();
            f.to_string_lossy().into_owned()
        });
        (dir, paths.to_vec())
    }

    #[test]
    fn windows_deletes_exactly_the_files_named() {
        let (dir, paths) = two_files("del");
        // without ALLOWUNDO, so a test leaves nothing in the real Recycle Bin
        delete(&paths[..1], (FOF_NOCONFIRMATION | FOF_SILENT).0).unwrap();
        assert_eq!(paths.iter().map(|p| Path::new(p).exists()).collect::<Vec<_>>(), [false, true]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_bin_gives_back_what_it_took() {
        let (dir, paths) = two_files("bin");
        let bin = Bin::Folder(dir.clone());
        let more = [paths.clone(), vec![r"C:\no\such.png".into()]].concat();
        assert_eq!(bin.recycle(&more), (paths.clone(), String::new()));
        assert_eq!(bin.restore(&more), paths);
        assert_eq!(std::fs::read_to_string(&paths[1]).unwrap(), "kettő");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_drag_carries_real_files_from_any_folder() {
        let (dir, paths) = two_files("drag");
        unsafe { OleInitialize(None).unwrap() };
        let want = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let data = carry(&paths).unwrap();
        let got = unsafe { data.GetData(&want).unwrap() };
        let bytes = unsafe {
            let mem = got.u.hGlobal;
            let n = windows::Win32::System::Memory::GlobalSize(mem);
            std::slice::from_raw_parts(GlobalLock(mem).cast::<u8>(), n).to_vec()
        };
        let list: Vec<u16> = bytes[20..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let names: Vec<String> = list.split(|&c| c == 0).take_while(|s| !s.is_empty()).map(String::from_utf16_lossy).collect();
        // the same files; a short name on the way there (RUNNER~1) comes back in full
        let real = |l: &[String]| l.iter().map(|p| std::fs::canonicalize(p).unwrap()).collect::<Vec<_>>();
        assert_eq!(real(&names), real(&paths));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_picture_for_old_programs() {
        let img = image::RgbImage::from_fn(3, 2, |x, y| image::Rgb([x as u8, y as u8, 9]));
        let d = dib(&img);
        assert_eq!(d.len(), 40 + 12 * 2);
        assert_eq!(&d[40..52], [9, 1, 0, 9, 1, 1, 9, 1, 2, 0, 0, 0], "the bottom row comes first");
    }
}
