# VR Gallery: a VRChat photo album for Windows

A gallery that knows **which world** each photo was taken in and **who was there**,
because it reads the same logs VRChat throws away.

**[⬇ Download VRGallerySetup.exe](https://github.com/Erik1028/VRGallery/releases/latest/download/VRGallerySetup.exe)**
· 6 MB · Windows 10/11, 64-bit · [Website](https://erik1028.github.io/VRGallery/)

![Home: the last evening in VRChat, this day in earlier years, the worlds and people of late](docs/home.jpg)

> Every screenshot on this page comes from a stand-in library. Its structure is a real one (real worlds,
> real dates), but every display name and avatar name is made up, and the photos are fifteen of the
> author's own, picked to have nobody in them and repeated across the library.

## What it does

**Home.** Your last evening in VRChat: the worlds, how long, the photos you took and who was in the room.
Below it this day in earlier years, where you have been lately, and the people you photograph most. While
VRChat runs the card becomes *Right now*. A button takes you to a random day.

**Where you are, on every page.** A small panel at the top says which world you are in, for how long and with how
many photos so far; afterwards, where you were last. A click on it opens Home.

**Years, months, days, or all of it.** Years shows each month by its best photo: a favorite, else the one with the
most stars, else the newest.

![A year, with each month by its best photo](docs/years.jpg)

In the other three the rail on the right jumps through the years, and Ctrl+wheel changes the size of
the photos. By the day, shots taken seconds apart fold into one tile with their number on it. The row of
filters narrows any view down by date, kind of instance, stars, photos or videos.

![Photos by the day, with runs of shots folded into one tile](docs/days.jpg)

**The photo itself.** World, avatar, kind of instance and everyone who was there when it was taken. Click a name
to see every photo you share.

![A photo with its details](docs/viewer.jpg)

**Names in the frame.** Press **T** and draw a box around somebody's head. The people who were in that instance
come first, and an avatar you have named before often comes up with its name already picked.

![Naming somebody in a photo](docs/tag.jpg)

**Moments and sessions.** A run of photos taken in one sitting is a moment: keep it as an album, or as a contact
sheet. Sessions has a card for each visit to a world, with how long you stayed and who was there.

![Moments](docs/moments.jpg)

**People, worlds, avatars.** A person's page says when you first met, where you usually run into each other, and who
else is there.

![A person's page](docs/person.jpg)

**Statistics**, of all years or one, and a year in one picture to share.

![Statistics](docs/stats.jpg)

**Clean up.** Photos that are nearly the same, bursts, dark ones and the largest. They go to the **Recycle Bin**, after
asking, and *Recently deleted* puts them back. PNGs can become JPGs at about a tenth of the size.

**Three looks.** Modern, with two themes and five accent colors; Cyber; and Windows 95, with menus, a folder tree and
type of the time. They change at once.

| | |
|---|---|
| ![Cyber](docs/cyber.jpg) | ![Windows 95](docs/win95.png) |

And also:

- Search by world, person or file; favorites, stars from 1 to 5, albums; videos too
- Drag photos out to Explorer or Discord, or copy them
- Send to Discord, with a caption if you like. It warns before a photo from a private instance leaves your PC
- Your phone can browse the library over your home Wi-Fi, once you turn that on
- Backup to another drive, read back and compared; nothing there is ever deleted
- Photos taken on a Quest itself, copied over USB; photos for an iPod, in its size
- XMP files for Lightroom, Bridge and darktable; a slideshow; a photo as your desktop background
- A frame for your own VRChat world that shows the photo you send it: [`world/`](world/)
- An address on this PC that a stream dock key can call to send your newest photo to Discord

## Where it knows it from

1. **VRChat's logs** say which world you joined, who came and went, and which avatar you changed into. That is matched
   with the time of each photo. VRChat keeps only the last few logs, so VR Gallery keeps what they say in a
   library of its own: leave it in the tray, and no session is lost.
2. **VRCX**, if you use it with its screenshot helper, writes the world and the people into the photo itself.

## Your photos stay yours

Photos are only read. They are moved or changed when you ask for it, and deleting always means the Recycle Bin.
Nothing leaves your PC unless you send it. Once a day the app asks GitHub for the number of the newest version;
Settings has a switch for that.

The library is in `%LOCALAPPDATA%\VRGallery`, with a copy of the database from each of the last 14 days it changed.
Uninstalling leaves it there.

## Coming from version 2

Version 3 is the same app, written anew in Rust. Run the installer: it takes the place of version 2 and goes on with the
same library, albums, names and settings. It is a tenth of the size to download, and takes next to nothing while it waits in the tray.
The Python version lives on in this repository's history, and its last release is
[2.24.0](https://github.com/Erik1028/VRGallery/releases/tag/v2.24.0).

## Building it

With [Rust](https://rustup.rs) and the C++ build tools installed:

```powershell
cargo build --release
powershell -ExecutionPolicy Bypass -File installer\make.ps1
```

This makes `dist\VRGallerySetup.exe`, and `dist\VRGallery.exe`, the same app to run without installing.
[DEVELOPING.md](DEVELOPING.md) says how it is put together and tested.

## License

MIT, see [LICENSE](LICENSE). Not affiliated with or endorsed by VRChat Inc.
