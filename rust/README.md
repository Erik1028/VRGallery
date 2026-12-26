# VR Gallery in Rust (stage 1, in progress)

The photo grid and the viewer, reading the library the Python app keeps. It runs next to
the Python app and never writes: the database is copied to a temporary folder and the copy
is opened, photos the library has not indexed yet are read from disk and kept in memory.

- `core/` the library without a window: reading, searching, scanning, thumbnails
- `app/` the window (Tauri 2 + WebView2); the page is `app/ui`, pictures come through `vrg:`
- `tools/parity.py <library folder>` asks the Rust core and the Python app the same questions
- `tools/gentle.py . cargo build --release` builds at idle priority under a memory cap

Run: `cargo test --release -p vrg-core`, then `cargo build --release`; the app is
`target/release/vrgallery.exe` (`--data-dir DIR` for a copy, `--bench FILE` for frame times).

Later stages: 2 Home, albums, tagging, deleting, phone access; 3 the Cyber and Windows 95
looks, iPod, sharing, the installer.
