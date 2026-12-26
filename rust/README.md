# VR Gallery in Rust

The rewrite of the Python app, meant to replace it. Until then the two share one library and
can run side by side: this one edits it, and indexes new photos and VRChat's logs when the
Python app is not open.

- `core/` the library without a window: reading, searching, scanning, indexing, thumbnails,
  writing (`write.rs`, after a checked daily copy in `<library>/backups`), the pages' figures (`pages.rs`)
- `app/` the window (Tauri 2 + WebView2); the page is `app/ui`, pictures come through `vrg:`

The database is read from a copy in a temporary folder; only `Writer` opens the real one.

Build: `tools/gentle.py . cargo build --release` (idle priority, memory cap), or
`--profile quick` while working. App flags: `--data-dir DIR`, `--no-index`, `--bin DIR`,
`--logs DIR`, `--bench FILE` (frame times).

Checks, all on a COPY of a library, never on the real one:

- `cargo test --profile quick`
- `tools/parity.py`, `tools/index.py`, `tools/pages.py`: the same questions, photos, logs and
  figures as the Python app
- `tools/jpg.py`: PNG to JPG against Pillow, on copies of real photos
- `tools/look.py`, `tools/walk.py`, `tools/edit.py`: the real window with real clicks (the first two not at
  the same time on one library: a second window on it only brings the first to the front) (looking
  only, every page, editing on a throwaway library)

`config.json` is shared too, but the Python app writes its own copy of it back, so settings can only
be changed here while it is closed. The page shows only what this app already uses.

Done: grid, viewer, editing, indexing, pages, clean up, converting to JPG, settings. To do: phone
access, tray, API, the Cyber and Windows 95 looks, iPod, sharing, backup, the installer.
