# How VR Gallery is put together

Up to 2.24 VR Gallery was a Python app; it is in this repository's history, under the tag `v2.24.0`. The two share one
library and can run side by side: this one edits it, and indexes new photos and VRChat's logs when the
Python app is not open. The tests measure against it: `tools/python_app.py` takes it out of the history.

- `core/` the library without a window: reading, searching, scanning, indexing, thumbnails,
  writing (`write.rs`, after a checked daily copy in `<library>/backups`), the pages' figures (`pages.rs`)
- `app/` the window (Tauri 2 + WebView2); the page is `app/ui`, pictures come through `vrg:`
- `app/src/http.rs` a small web server for two doors (`services.rs`): the phone's (`phone.rs`, the page
  is `app/phone/page.html`, the same as the Python app's `phonepage.py`) and the API for this PC.
  Both use the Python app's ports and keys, so they stay shut while it is open
- `app/src/window.rs` the tray icon, and the window, which is made anew each time it is wanted: in the
  tray the app is 17 MB and a quarter of a percent of one core
- `core/src/create.rs` a library's first day: makes one, takes over a folder of the app's earlier names, adds what an
  older one lacks (after a copy). Nothing is read before the first page is answered (`onboarded`)
- `app/src/updates.rs` asks GitHub once a day for the newest version's number and shows its page; it installs nothing
- `installer/` `Setup.cs`, the one-file installer and uninstaller, for the C# compiler inside Windows

- `app/src/share.rs` everything that leaves: Discord (`web.rs`, Windows' own web client), captioned copies,
  contact sheets and the year in one picture (`draw.rs`, Direct2D), the desktop, the frame in the world,
  XMP files. What it makes to keep goes into `<library>/exports` and never replaces a file there

The database is read from a copy in a temporary folder; only `Writer` opens the real one.

Build: `tools/gentle.py . cargo build --release` (idle priority, memory cap), or
`--profile quick` while working. App flags: `--data-dir DIR`, `--no-index`, `--bin DIR`,
`--logs DIR`, `--bench FILE` (frame times), `--tray` (start without the window). With `--data-dir` there
is no tray icon, phone or API, so a test cannot open the real ones; `--full` brings them, for this PC only.

Release: `cargo build --release`, then `installer/make.ps1` -> `dist/VRGallerySetup.exe` (with the app inside) and
`dist/VRGallery.exe`, the same app to run without installing. The version is the one in `Cargo.toml`. An update asks the
running app to close through an event (`shell.rs`), moves the old files aside and brings them back if anything fails.
It also takes the place of the Python versions (`_internal` goes with them). The library is never touched.

Checks, all on a COPY of a library, never on the real one:

- `cargo test --profile quick`
- `tools/parity.py`, `tools/index.py`, `tools/pages.py`: the same questions, photos, logs and
  figures as the Python app
- `tools/phone_parity.py`: every address of the phone's server against the Python app's
- `tools/phone.py`: the tray, who gets in, what a phone may change, the API
- `tools/share.py`: sending, saving, the frame, XMP files and the slideshow, on a throwaway library with
  a Discord of its own
- `tools/copying.py`: the backup, the iPod and the headset, with folders for the drives and a little adb
  server for the headset
- `tools/fresh.py`: the first start, the news of a newer version (from a GitHub of its own), closing on the installer's word
- `tools/narrow.py`: runs of shots folded into one tile, the filters, the years, where you are, a random day
- `tools/setup.py`: installing, updating (over 2.24.0 too), a failed update, uninstalling, in a throwaway folder;
  `--full` with shortcuts and registry, only for a PC without VR Gallery
- `tools/skins.py`: the other looks, page by page, with pictures to look at
- `tools/jpg.py`: PNG to JPG against Pillow, on copies of real photos
- `tools/look.py`, `tools/walk.py`, `tools/edit.py`: the real window with real clicks (the first two not at
  the same time on one library: a second window on it only brings the first to the front) (looking
  only, every page, editing on a throwaway library)

The windows of these tests open on a desktop of their own (`tools/aside.py`), so they can run while the PC
is in use.

`config.json` is shared too, but the Python app writes its own copy of it back, so settings can only
be changed here while it is closed. The page shows only what this app already uses.

Done: grid, viewer, editing, indexing, pages, clean up, converting to JPG, settings, tray,
phone access, API, sharing, backup, iPod, headset import, the Cyber and Windows 95 looks, first start,
updates, the installer.

The looks: `app/ui/skins.js` puts one on, `cyber.css` and `win95.css` hold them, over `ui.css`. A change
shows at once; the window is told its look before the page runs, so it never opens in another one.
The type of 1995 is Microsoft Sans Serif off this PC, drawn by Windows without smoothing and made into a
font at run time (`app/src/pixels.rs`), a COLOUR font with one layer: plain letters the web view would
smooth, whatever it is told.

Long copies run one at a time behind the window (`app/src/copying.rs`). The backup keeps the Python app's
folders and names, so either can go on with the other's. The headset is asked through the adb server that
runs already, whatever its version; an `adb.exe` is only started when there is none.
