# KiteOS + KiteRunner

KiteOS is a from-scratch mobile OS (Rust, no Linux/Android/Skia/Cairo/WebKit, zero third-party crates) with a gesture-driven
"Soft Geometry" UI, a KaiOS-style scripting app model, a custom browser engine and built-in apps and games.
**KiteRunner** is an Android app (Kotlin + Compose) that loads the same ROM ZIP and runs the OS full-screen on any Android phone (native resolution, safe-area insets, selectable device profiles).
Everything builds on GitHub Actions — no local tooling needed.

| You want to… | Read |
|---|---|
| Understand the design, stack, risks | `docs/ARCHITECTURE.md` |
| Build ROM + APKs in CI | `docs/BUILD-GUIDE.md` |
| Flash a rooted ARM64 device | `docs/FLASH-GUIDE.md` |
| Write a KiteOS app | `docs/DEV-GUIDE.md` |
| Use KiteRunner | `docs/RUNNER-GUIDE.md` |
| Rendering + browser engine notes | `docs/BROWSER.md` |
| Plug in an app-store server | `docs/STORE-API.md` |
| See every file | `docs/INDEX.md` |

## Build status
Version: see [`VERSION`](VERSION) · history: [`docs/CHANGELOG.md`](docs/CHANGELOG.md).
Releases: every push to `main` refreshes the [`latest` pre-release](../../releases) (ROM ZIPs, Magisk module, APKs); a `v*` tag makes a versioned release.
Workflows: `ci-kiteos` (ROM), `ci-kiterunner` (APKs), `ci-qemu` (kernel smoke test), `ci-release` (publishes; reuses the other three).

## Quick start
```bash
gh repo clone amazingasad/KiteOS && cd KiteOS
gh workflow run ci-kiteos.yml -f version=1.0.0 && gh workflow run ci-kiterunner.yml -f version=1.0.0
gh run download <run-id> --dir dist     # kiteos-1.0.0.zip, kiterunner-1.0.0-{debug,release}.apk
```
Install the APK, pick the ROM ZIP in KiteRunner, tap Boot.

## Screenshots

Rendered headlessly by the real OS code (`kiteos/core/tests/shell_tests.rs`, `phone_gallery_screenshots`): a 1080x2400 full-screen phone at 2.75x density with a camera cutout.

| Home | Notification shade | App switcher | Settings |
|---|---|---|---|
| ![Home](docs/images/home.png) | ![Shade](docs/images/shade.png) | ![Switcher](docs/images/switcher.png) | ![Settings](docs/images/settings.png) |

| Browser | Files | Store | Music |
|---|---|---|---|
| ![Browser](docs/images/browser.png) | ![Files](docs/images/files.png) | ![Store](docs/images/store.png) | ![Music](docs/images/music.png) |

| Gallery | Media | Installer |
|---|---|---|
| ![Gallery](docs/images/gallery.png) | ![Media](docs/images/media.png) | ![Installer](docs/images/installer.png) |

| 2048 | Chess | Ludo | Cards |
|---|---|---|---|
| ![2048](docs/images/2048.png) | ![Chess](docs/images/chess.png) | ![Ludo](docs/images/ludo.png) | ![Cards](docs/images/cards.png) |

| Calculator | Snake Classic | KaiBlocks | Clock & Notes | All Apps | N9 back |
|---|---|---|---|---|---|
| ![Calculator](docs/images/calculator.png) | ![Snake](docs/images/snake.png) | ![Blocks](docs/images/blocks.png) | ![Clock & Notes](docs/images/clocknotes.png) | ![Drawer](docs/images/drawer.png) | ![N9 back](docs/images/n9back.png) |

## What is in the box (v2.1)
Kernel (AArch64, QEMU virt) · HAL (hardware + virtual) · memory manager · cooperative scheduler · KFS1 filesystem ·
2D vector compositor with a vector font (crisp at any density) · gesture recogniser + spring animation · virtio input/net · audio mixer · TCP/IP + HTTP client ·
KiteScript interpreter (with Promises and async/await) + declarative UI · shell (KaiOS-4.0-style big-screen home with clock, search pill, widget cards and dock, bottom system bar, All Apps drawer, volume HUD, shade, quick settings, lock screen, BlackBerry-style recents, keyboard) ·
**gestures**: Nokia N9 edge-swipe back with spring resistance, BlackBerry Classic recents tile grid (right-edge swipe or slow bottom-edge pull; swipe a tile up to close, Clear All, arrow-key cycling), **D-pad / keyboard navigation** everywhere (focus ring, Left/Right switches tabs, Enter activates, softkey bars) ·
**full-screen layout** driven by host size, density and safe-area insets.

Apps: **Browser** (tabs, search bar, history, bookmarks, downloads, permission prompts, site data; HTML5 subset with CSS variables, grid and flexbox, `fetch`, async/await, localStorage, cookies),
**Files** (own storage tree: create/rename/move/copy/delete, inspector), **Gallery** (albums, viewer, zoom, delete/save to Files), **Music** (queue, playlists, background playback),
**Installer** (sideload `.kapp` packages with permission review and rollback), **Store** (catalog-driven storefront, pluggable server adapter), **Settings** (tabbed: Network, Display, Sound, Gestures, Security, System, Storage),
Media (audio + video), **Calculator** (precedence parser), **Clock & Notes** (world clock, stopwatch, timer, notes), **Snake Classic**, **KaiBlocks**, 2048, Chess, Ludo, Cards.

**KiteRunner** runs the same ROM ZIP edge-to-edge on any Android phone: native or scaled resolution, device profiles, rotate, FPS overlay with per-frame timings (OS / copy / present), hardware keyboard, snapshots, and file transfer in/out of the OS.

Typeface: Open Sans (SIL Open Font License 1.1, `kiteos/core/src/fonts/OFL-OpenSans.txt`). Icons follow the KaiOS action-icon guide (solid fills, 32x32 grid). Styling follows KaiOS Smart Touch / Metro: flat tiles, no gradients or shadows.

## Honest limitations
* **Real phones:** a generic bare-metal kernel cannot drive an arbitrary phone's display, touch or radios. The flashable ROM installs the payload and a boot image, and boots on QEMU `virt` and simple-framebuffer devices; other hardware needs a per-device HAL port (`kiteos/kernel/src/hal_hw.rs`). KiteRunner is the way to run KiteOS on any rooted phone today.
* **Verification status:** the portable core, shell, apps (headless run + screenshots), ROM packager and the native engine's C ABI are tested on a host (`cargo test --workspace`). The aarch64 kernel, the Android JNI library and the Compose app are only built and exercised in CI; the new KiteRunner features (profiles, file transfer) have not been confirmed on a physical phone by the author.
* **Browser is not Chrome:** it is a from-scratch engine with a documented subset (`docs/BROWSER.md`). No ES modules, classes, destructuring or regex literals; no IndexedDB, WebGL, `<canvas>`, `<video>`/`<audio>` elements, iframes or WebSockets. `await` is not supported inside `switch` cases.
* **HTTPS** works only inside KiteRunner (the phone does the TLS); the bare-metal kernel speaks HTTP.
* Baseline JPEG only, rendering is CPU-based (vector text and physical-resolution apps keep it sharp, but there is no GPU path), kernel scheduler is cooperative, audio is not wired on the bare-metal target, QEMU keeps user data in RAM only. Music plays WAV files.

## Layout
`kiteos/` OS · `kiterunner/` Android app · `rom/` packaging · `tools/` scripts · `.github/workflows/` CI · `docs/` guides.
