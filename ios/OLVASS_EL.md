# VR Gallery iPhone-app (natív, .ipa)

A telefonos weboldal natív utódja: ugyanahhoz a **Phone access** kiszolgálóhoz csatlakozik, amit a
PC-s VR Gallery futtat (Settings > Phone access, 8772-es port). A PC-n nem kell mást átállítani.

## Mit tud
- **Fülek:** Home (legutóbbi kép, számok, „On This Day”, világok, emberek, véletlen nap), Photos
  (All / Favorites / Months, keresés), Worlds, People, Albums.
- **Rács:** napok szerint, ragadós napfejlécekkel; **csippentéssel** változik a sorhossz (2–6),
  mint a Fotók appban. **Select**: több kép megosztása / kedvencnek jelölése / albumba / Lomtárba.
  Hosszan nyomva natív menü (Share, Save to Photos, Favorite, Add to Album, Recycle Bin).
- **Néző:** a koppintott képből nyílik és oda zsugorodik vissza (iOS 18+), lapozás, csípés és
  dupla koppintás a nagyításhoz (UIKit), nagyításkor betölti az **eredeti** felbontást, lefelé
  húzva bezár, egy koppintás elrejti a gombokat, diavetítés, videók lejátszása.
- **Részletek:** világ és emberek (koppintva az ő képeik), avatar, instance, méret, fájl;
  értékelés csillagokkal.
- **Megosztás** (Discord, Üzenetek, AirDrop…) telefonméretben vagy eredetiben, **mentés a
  Fotókba** eredetiben (a PNG PNG marad).
- **Módosítás** (kedvenc, értékelés, album, Lomtár) csak ha a PC-n be van pipálva az
  „Allow changes from the phone”. A törlés mindig csak a PC Lomtárába tesz.
- **Liquid Glass** iOS 26-on (valódi `glassEffect`; a fülsáv, a navigációs sávok, menük és lapok
  a rendszeréi), régebbin homályos anyag. Közös üveg-segéd a Focallal (`UI/Glass.swift`).

## Párosítás
Az appban **Scan QR code** → a PC-n Settings > Phone access kártyájában lévő QR-kód (vagy a
„Copy link”-kel másolt link beillesztése). A kulcs a telefonon marad; a PC-n a **New link** minden
régi telefont kizár, ilyenkor az app újra a párosító képernyőt mutatja.

## Fordítás
Windowson nem fordítható. A `.github/workflows/ios.yml` a GitHub egyik macOS-gépén (Xcode 26)
generálja a projektet (`ios/project.yml`, XcodeGen) és aláíratlan `VRGallery.ipa`-t épít
(artifact: **VRGallery-ipa**); a LiveContainer telepítéskor aláírja. iOS 15 a minimum.
Az app-ikon: `python ios/tools/make_ios_icon.py` (a PC-s app saját jeléből, `vrgallery/icons.py`).
