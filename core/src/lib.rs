//! VR Gallery's library, without a window.
//!
//! Reading works on a private copy of the database, so it never holds up the Python app or
//! leaves files behind. Only write.rs changes the library, and only after backing it up;
//! index.rs keeps it up to date through that.

pub mod backup;
pub mod convert;
pub mod create;
pub mod export;
pub mod headset;
pub mod index;
pub mod ipod;
pub mod library;
pub mod log;
pub mod meta;
pub mod pages;
pub mod query;
pub mod scan;
pub mod settings;
pub mod sig;
pub mod thumbs;
pub mod write;

/// A finished file gets its name. A virus scanner may hold a new file for a moment, and Windows
/// then says no: that passes.
pub fn named(part: impl AsRef<std::path::Path>, to: impl AsRef<std::path::Path>) -> std::io::Result<()> {
    const DENIED: i32 = 5;
    const IN_USE: i32 = 32;
    let mut wait = 20;
    loop {
        match std::fs::rename(&part, &to) {
            Err(e) if wait < 1000 && matches!(e.raw_os_error(), Some(DENIED | IN_USE)) => std::thread::sleep(std::time::Duration::from_millis(wait)),
            r => return r,
        }
        wait *= 2;
    }
}

pub use library::{Album, Library, Photo};
pub use pages::Pages;
pub use query::Filter;
pub use settings::Settings;
pub use write::Writer;

#[cfg(test)]
mod tests {
    use std::{fs, os::windows::fs::OpenOptionsExt, time::Duration};

    #[test]
    fn a_file_someone_holds_for_a_moment_gets_its_name() {
        let dir = std::env::temp_dir().join(format!("vrg-named-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.part"), dir.join("a"));
        fs::write(&a, "x").unwrap();
        const READ_ONLY_SHARE: u32 = 1;
        let held = fs::OpenOptions::new().read(true).share_mode(READ_ONLY_SHARE).open(&a).unwrap();
        assert!(fs::rename(&a, &b).is_err());
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        super::named(&a, &b).unwrap();
        t.join().unwrap();
        assert!(b.is_file() && super::named(&a, &b).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
