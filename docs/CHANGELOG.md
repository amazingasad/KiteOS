# Changelog

Update this file and the README (feature list, screenshots, limitations) with every OS change.

## Unreleased (v2.1 in progress)
- Full-screen shell: safe-area insets (cutout/notch, side cutouts in landscape, bottom bar), host-reported density (`kite_set_density`) and a Settings display-size scale (`ui_scale`, 60-200 %). No fixed aspect ratio: the OS lays out for whatever display it is given.
- Crisp rendering: the 5x8 bitmap font is replaced by a vector stroke font ("Kite Sans", exact distance-field anti-aliasing). Apps now render at physical resolution (`Surface::k` logical-to-pixel scale) instead of being up-scaled from a logical-size bitmap, so text, icons and shapes stay sharp at any density.
- New apps: **Files** (own storage tree under /home, folders, create/rename/move/copy/delete, details + hex inspector, open-with hooks), **Installer** (.kapp sideloader: manifest/permission review, progress, update/downgrade logic, transactional install with rollback, uninstall with or without data), **Store** (storefront with featured/categories/search/updates/details over a pluggable catalog adapter; ships a local sample feed, any server returning the same JSON can be plugged in via Settings).
- New OS APIs: `kite.fs.mkdir/removeAll/copy/move/stat/walk/usage/peek`, `kite.pkg.inspect/install/uninstall` (needs the `install` permission), `kite.system.apps()` now reports `system`, `icon`, `color`. Installed apps live in `/data/.apps/<id>/`. `.kapp` = ZIP of `manifest.json` + entry + assets; the ROM carries sample packages in `/store/pkg/`.
- 25 new vector icons (folder, file, trash, download, edit, copy, move, bag, calc, clock, save, list, shuffle, repeat, more, bookmark, tabs, share, shield, ...).
- KiteRunner: no more Passport frame. The OS runs edge-to-edge at the phone's native pixel size (or a 75 % / 50 % render scale, or fixed profiles: Phone HD+/FHD+, Compact, Tablet, Square), immersive system bars, cutout insets passed to the OS, hardware keyboard bridge, FPS overlay, rotate; controls live behind a small handle in the bottom safe area.
- New app: **Music** (scans /home/Music and /media/music, queue, playlists, shuffle/repeat, seek, volume, now-playing + mini player, playback continues in the background, state restored on relaunch). Apps get an `onDestroy` hook.
- Gallery: opens photos handed over by other apps, delete with confirmation, Save to Files for read-only system photos.
- Settings: display size stepper, Storage page, Browser data page (history/cookies/site data/permissions), Store catalog URL page; About shows version and density.
- Version bumped to 2.1.0 (`VERSION`, `OS_VERSION`, Gradle `kiteVersion`).
- Fix: KiteRunner now accepts re-compressed (DEFLATE) ROM ZIPs and ZIPs that wrap the ROM ZIP (the GitHub Actions artifact download), instead of "only stored entries are supported".
- Fix: KiteRunner crashed when picking a ROM because libkitejni.so depended on a build-machine path; the engine now has a proper SONAME. Import errors are shown instead of crashing.
- Releases: ci-release now publishes ROM ZIPs, Magisk module and APKs to GitHub Releases on every push to main (rolling `latest`) and on `v*` tags.
- CI fixes: KiteRunner Compose layout compile error (BoxWithConstraints scope); QEMU selftest made lighter and given a longer timeout (TCG is slow). First CI run showed the kernel boots in QEMU (ramfb, virtio-input, virtio-net, shell up).

## 1.0.0
- Initial release: AArch64 kernel (QEMU virt), portable `kite-core` OS, shell with gesture language, KiteScript runtime,
  browser engine, apps (Settings, Browser, Gallery, Media, 2048, Chess, Ludo, Cards), ROM packager + recovery installer + Magisk module,
  KiteRunner Android app, four CI workflows.
