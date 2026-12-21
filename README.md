# KiteOS + KiteRunner

KiteOS is a from-scratch mobile OS (Rust, no Linux/Android/Skia/Cairo/WebKit, zero third-party crates) with a gesture-driven
"Soft Geometry" UI, a KaiOS-style scripting app model, a custom browser engine and built-in apps and games.
**KiteRunner** is an Android app (Kotlin + Compose) that loads the same ROM ZIP and runs the OS on a virtual Passport-style device.
Everything builds on GitHub Actions — no local tooling needed.

| You want to… | Read |
|---|---|
| Understand the design, stack, risks | `docs/ARCHITECTURE.md` |
| Build ROM + APKs in CI | `docs/BUILD-GUIDE.md` |
| Flash a rooted ARM64 device | `docs/FLASH-GUIDE.md` |
| Write a KiteOS app | `docs/DEV-GUIDE.md` |
| Use KiteRunner | `docs/RUNNER-GUIDE.md` |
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

Rendered headlessly by the real OS code (`kiteos/core/tests/shell_tests.rs`, 720×720 "Passport" display).

| Home | Notification shade | App switcher |
|---|---|---|
| ![Home](docs/images/home.png) | ![Shade](docs/images/shade.png) | ![Switcher](docs/images/switcher.png) |

| Settings | Browser | Gallery | Media |
|---|---|---|---|
| ![Settings](docs/images/settings.png) | ![Browser](docs/images/browser.png) | ![Gallery](docs/images/gallery.png) | ![Media](docs/images/media.png) |

| 2048 | Chess | Ludo | Cards |
|---|---|---|---|
| ![2048](docs/images/2048.png) | ![Chess](docs/images/chess.png) | ![Ludo](docs/images/ludo.png) | ![Cards](docs/images/cards.png) |

## What is in the box
Kernel (AArch64, QEMU virt) · HAL (hardware + virtual) · memory manager · cooperative scheduler · KFS1 filesystem ·
2D vector compositor · gesture recogniser + spring animation · virtio input/net · audio mixer · TCP/IP + HTTP client ·
KiteScript interpreter + declarative UI · shell (launcher, status bar, shade, quick settings, lock screen, switcher, keyboard) ·
apps: Settings, Browser, Gallery, Media (audio+video), 2048, Chess (minimax), Ludo (4 players + bots), Cards (Solitaire + High-Low).

## Honest limitations
* **Real phones:** a generic bare-metal kernel cannot drive an arbitrary phone's display, touch or radios. The flashable ROM installs the payload and a boot image, and boots on QEMU `virt` and simple-framebuffer devices; other hardware needs a per-device HAL port (`kiteos/kernel/src/hal_hw.rs`). KiteRunner is the way to run KiteOS on any rooted phone today.
* **Verification status:** the portable core, shell, apps (headless run + screenshots), ROM packager, recovery installer (fake partition) and the native engine's C ABI are tested on a host. The aarch64 kernel, the Android JNI library, the Compose app and the QEMU smoke test were written without those toolchains available and have not been built yet: CI is their first build, so expect to fix small issues on the first run.
* No native HTTPS (host-assisted on KiteRunner), baseline JPEG only, no progressive JPEG, ZIP entries are stored uncompressed, rendering is CPU-based, kernel scheduler is cooperative, audio is not wired on the bare-metal target, QEMU keeps user data in RAM only.
* Browser: documented subset only (ARCHITECTURE.md §9).

## Layout
`kiteos/` OS · `kiterunner/` Android app · `rom/` packaging · `tools/` scripts · `.github/workflows/` CI · `docs/` guides.
