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
- Browser v2 (app): tabs (up to 8) with a tab switcher, address/search bar with bookmark+history suggestions, back/forward/reload/stop, bookmarks, history, downloads list, per-site info (cookies, storage, saved permissions, clear site data), permission prompts (notifications, location, camera/microphone), offline and error pages. Downloads of non-page responses are saved to /home/Downloads and open in Gallery, Music, Installer or Files.
- Web engine: CSS custom properties with `var()`, `:root`, CSS Grid (`grid-template-columns` with px/%/fr/auto/repeat/minmax auto-fit, gaps, `grid-column` spans), `flex-wrap`/`flex-flow`, author styling of buttons, page background propagated to the canvas, `location.search/hash/origin`, `URLSearchParams`, `encodeURIComponent` family.
- Page JavaScript: real Promises (then/catch/finally, all/allSettled/race/any), microtask queue, `async`/`await` (functions, arrows, methods; await inside blocks, loops and try/catch), `fetch()` with same-origin/CORS checks and Response (`text/json/arrayBuffer/headers`), `localStorage` persisted per origin under /data/browser/sites with a 5 MB quota, isolated `sessionStorage`, cookie jar (`Set-Cookie`, `document.cookie`, stored in /data/browser/cookies.json), `Notification`, `navigator.geolocation`, `navigator.mediaDevices`.
- Known engine limits: HTTPS only when hosted by KiteRunner (bare metal is HTTP only), no ES modules/classes/destructuring/regex literals, no IndexedDB, WebGL or `<canvas>`/`<video>` elements yet; `await` inside `switch` cases is not supported.
- KiteRunner: **Send file to OS** (any Android file into KiteOS Downloads, 32 MiB max) and **Export from OS** (any KiteOS file to an Android document) from the device menu; new native ABI `kite_push_file`, `kite_file_size`, `kite_read_file`.
- Docs: new `docs/BROWSER.md` (rendering + browser engine notes), `docs/STORE-API.md` (catalog adapter contract), README screenshots re-taken on a full-screen 1080x2400 phone.
- Fix: KiteRunner now accepts re-compressed (DEFLATE) ROM ZIPs and ZIPs that wrap the ROM ZIP (the GitHub Actions artifact download), instead of "only stored entries are supported".
- Fix: KiteRunner crashed when picking a ROM because libkitejni.so depended on a build-machine path; the engine now has a proper SONAME. Import errors are shown instead of crashing.
- Releases: ci-release now publishes ROM ZIPs, Magisk module and APKs to GitHub Releases on every push to main (rolling `latest`) and on `v*` tags.
- CI fixes: KiteRunner Compose layout compile error (BoxWithConstraints scope); QEMU selftest made lighter and given a longer timeout (TCG is slow). First CI run showed the kernel boots in QEMU (ramfb, virtio-input, virtio-net, shell up).

## 1.0.0
- Initial release: AArch64 kernel (QEMU virt), portable `kite-core` OS, shell with gesture language, KiteScript runtime,
  browser engine, apps (Settings, Browser, Gallery, Media, 2048, Chess, Ludo, Cards), ROM packager + recovery installer + Magisk module,
  KiteRunner Android app, four CI workflows.
