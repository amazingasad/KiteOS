# KiteOS + KiteRunner — Architecture (Section 1)

## 1. One OS, two ways to run it

The OS is written once, in a portable `no_std` Rust crate (`kite-core`). The flashable ROM and KiteRunner differ only in
the **HAL backend** under it, so the thing you emulate is the thing you flash.

```
                       ┌────────────────────────── kite-core (Rust, no_std + alloc, zero third-party crates) ──────────────────────────┐
                       │  System shell: launcher · status bar · shade · quick settings · lock · switcher · on-screen keyboard          │
                       │  Gestures (edge/corner/2-finger) · spring animation · vector compositor (gfx) · font · icons · theme          │
                       │  App runtime: manifest + KiteScript interpreter + declarative UI + kite.* API                                  │
                       │  Built-in apps (KiteScript): Settings · Browser · Gallery · Media · 2048 · Chess · Ludo · Cards               │
                       │  Services: KFS1 filesystem + VFS overlay · TCP/IP + HTTP · audio mixer · PNG/BMP/JPEG+EXIF · web engine       │
                       └────────────────────────────────────────────┬──────────────────────────────────────────────────────────────┘
                                                                    │  trait Hal  (display, input, time, audio, storage, net, power)
                     ┌──────────────────────────────────────────────┴───────────────────────────┐
        HwHal (kiteos/kernel)                                                         VirtualHal (kite-core/hal.rs)
        AArch64 bare-metal kernel                                                     used by kiteos/runner-lib (cdylib)
        boot.S · MMU · heap · scheduler · PL011                                       frame → Bitmap, touch ← MotionEvent,
        ramfb/simple-FB · virtio-input/net · PSCI                                     audio → AudioTrack, storage → files,
                     │                                                                HTTP(S) → host, logs → console
                     ▼                                                                         ▼
   kernel.img + system.kfs  ──►  ROM ZIP  ◄── same ZIP ──►  KiteRunner (Kotlin/Compose + JNI shim + libkiteos_native.so)
   (QEMU virt, or flashed to a rooted ARM64 device)                                 (rooted Android phone, userspace "port as native library")
```

### ROM ZIP ⇄ KiteRunner

`kiteos-<v>.zip` contains `kiteos/system.kfs` (the OS image) and, for full ROMs, `kernel.img`/`boot.img`. KiteRunner reads the
**same ZIP**, verifies `rom.json` + SHA-256, parses `system.kfs` and boots it on `VirtualHal`. The kernel in the ZIP is ignored by
KiteRunner; the OS above the HAL is byte-identical. See `rom/ROM-SPEC.md`.

## 2. Execution strategy for KiteRunner (and why)

Chosen: **(c) userspace port of KiteOS as a native library** (the Rust `kite-core` compiled to `libkiteos_native.so` through
`cargo-ndk`), driven by Kotlin via a tiny C JNI shim.

* Full speed: native code, no VM/JIT layer between OS and GPU-less software renderer; 60 fps target on mid-range ARM64.
* Fully implementable and testable in CI (the same crate runs headless in unit tests).
* Root is used where it adds value (read ROMs from protected paths, stage the payload to `/data/adb/kiteos`) but the runner does not depend on a chroot, kernel modules or QEMU on the phone.
* Rejected: (a)/(b) a bytecode VM/JIT — the OS is not bytecode, so we would be inventing an ISA only to interpret it slower; (d) chroot+virtual display — Android lacks the kernel pieces to boot a bare-metal AArch64 kernel, and a chroot would still need a userspace port.
* No fallback needed: the primary path is complete. The bare-metal kernel is exercised separately in QEMU (ci-qemu).

## 3. Tech stack and justification

| Layer | Choice | Why |
|---|---|---|
| Kernel + OS | **Rust** (`no_std`, edition 2021) | Memory safety without a runtime; one codebase for kernel, Android lib and tests; first-class AArch64 bare-metal target. C would duplicate the OS for the Android port. |
| Boot | Linux-*Image*-format header + hand-written AArch64 asm | QEMU `-kernel` and many boot loaders accept it; no dependency on Linux code (only a 64-byte header convention). Android `boot.img` wrapper is a container format only. |
| Memory | First-fit coalescing heap + DMA page region | Simple, auditable; heap backs `alloc`. |
| Scheduler | Cooperative round-robin with asm context switch | Deterministic on QEMU; tasks: ui, input, heartbeat, console. |
| FS | **KFS1** read-only CRC archive + writable VFS overlay | Own design; trivially embeddable in the ROM and persisted as one blob by hosts. |
| Display | CPU 2D vector rasteriser (AA rounded rects, circles, paths, gradients, shadows) | No Skia/Cairo. "Hardware-accelerated" is honest only where a GPU path exists; see risks. |
| Gestures/animation | Edge/corner recogniser + critically-tunable springs | Interruptible: every transition is a spring with velocity hand-off. |
| App runtime | **KiteScript** (JS-subset tree-walking interpreter) + declarative UI tree | KaiOS-like easy apps; written from scratch. |
| Net | Own Ethernet→ARP→IPv4→UDP/DHCP/DNS→TCP + HTTP/1.1 client | Required by spec; HTTPS is host-assisted on the virtual backend. |
| Android app | Kotlin + Jetpack Compose, Gradle 8, AGP 8.7, SurfaceView | Native host UI; SurfaceView for fastest software blit. |
| JNI | ~200-line C shim (CMake, NDK) | Uses the official `jni.h`; keeps Rust free of JNI crates. |
| CI | GitHub Actions, ubuntu-latest, rustup, sdkmanager, Gradle wrapper | CI-only as required; caches for cargo, SDK, Gradle. |

## 4. Visual identity — "Soft Geometry"

Rounded super-ellipse cards, three large translucent geometric forms (rounded square, circle, pill) as a wallpaper that
**parallaxes** against the home pages, soft layered shadows for depth, gentle two-stop gradients on icons, a single warm
accent (kite orange `#F2A33A`) on a deep indigo ground. Why: it is calm on a small square display, cheap to render with a
vector fill (no textures), and the layering carries the physical metaphor of the gesture language (cards you throw aside).
All motion is spring physics (`anim.rs`), interruptible, velocity-preserving.

## 5. Gesture language

| Gesture | Action |
|---|---|
| Left edge → in | Back (with indicator bubble) |
| Right edge → scrub | App switcher (card carousel; tap = open, swipe card up = close, side peek) |
| Bottom edge ↑ | Home (app shrinks to its icon) |
| Top edge ↓ | Notification shade (+ quick settings, brightness/volume) |
| Two-finger swipe ↓ | Shade with quick settings expanded |
| Corners (diagonal) | App-defined `onCorner`; defaults: TL screenshot, TR lock, BL flip to other app, BR toggle theme |
| Passport keyboard | On-screen keys; swipe left = backspace, right = space, up = shift, down = hide |

N9-style flow: the switcher is a continuous horizontal ribbon of live previews (home is card 0).

## 6. Repository tree

```
kite/
├─ Cargo.toml  VERSION  .gitignore
├─ kiteos/
│  ├─ core/            kite-core: gfx, font, icons, anim, input, ui, theme, fs, hal, net, image, media, chess, web/, script/, runtime, shell
│  │  └─ tests/        script, net, engine, web, shell (headless end-to-end)
│  ├─ apps/<id>/       manifest.json + main.ks  (settings 2048 chess ludo cards gallery media browser)
│  ├─ kernel/          AArch64 kernel (own cargo project, target aarch64-unknown-none)
│  ├─ runner-lib/      libkiteos_native.so + C ABI for KiteRunner
│  └─ romtool/         kfs / rom / magisk / bootimg / inspect / verify + installer templates
├─ kiterunner/         Android Gradle project (app/, cpp/ JNI shim, Compose UI)
├─ rom/                assets/, build-rom.sh, ROM-SPEC.md
├─ tools/              qemu-run, qemu-smoke, flash-adb, gen-keystore, sign-apk, ci-trigger, test-installer
├─ .github/workflows/  ci-kiteos, ci-kiterunner, ci-release, ci-qemu
└─ docs/               ARCHITECTURE, BUILD-GUIDE, FLASH-GUIDE, DEV-GUIDE, RUNNER-GUIDE, BROWSER, INDEX
```

## 7. Risks and mitigations

| Risk | Mitigation |
|---|---|
| A bare-metal kernel cannot drive an arbitrary phone's panel/touch/modem. | Honest scope: QEMU virt + simple-framebuffer devices work; real phones need a per-device HAL (`hal_hw.rs`). KiteRunner is the universal way to run KiteOS on any rooted phone. |
| Flashing a boot partition can brick a device. | Installer verifies SHA-256, auto-detects the boot partition, backs it up, verifies with `cmp`; Magisk variant stages the payload and requires `I_UNDERSTAND=yes` to flash. Test on a spare device. |
| Kernel and Android lib cannot be built in the authoring sandbox. | CI (`ci-kiteos`, `ci-qemu`, `ci-kiterunner`) is the first real build; core logic is covered by 40+ host tests and a headless shell test; the kernel is type-checked and its asm assembled. Expect to fix small target-specific issues on the first CI run. |
| No native HTTPS. | Virtual backend uses host-assisted HTTP(S); bare metal supports `http://` over virtio-net. |
| CPU-only rendering. | Apps render at logical resolution and are upscaled; redraw only when dirty. GPU path is a future HAL extension. |
| Progressive JPEG / video codecs. | Baseline JPEG only; video is KMV1 (own simple format). Documented. |
| Release key loss. | `tools/gen-keystore.sh` + secrets; CI falls back to a flagged ephemeral key. |

## 8. KiteScript (apps)

Supported: `var/let/const`, functions, closures, arrows, template strings, `for`/`for-of`/`for-in`, `switch`, `try/catch`, `new`,
`typeof`, `delete`, `?.`, `??`, object spread, Array/String/Math/JSON/Object methods, timers.
Not supported: destructuring, classes, regex literals, `Date` constructor methods, modules.

## 9. Browser support (exact)

HTML: html/head/body, h1-h6, p, div, span, a, ul/ol/li, br, hr, pre, b/i/em/strong/u/code, img, table-lite, form, input (text, checkbox, radio, submit),
textarea, select/option, button, label. CSS: tag/class/id/descendant/child selectors, cascade+specificity, colour, font-size/weight, margin/padding,
border, border-radius, background, width/height, display block/inline/flex-lite (row/column, gap, flex-grow, justify/align), text-align.
JS: KiteScript subset with `document.getElementById/querySelector`, `textContent/innerHTML/value`, `addEventListener('click')`, `setTimeout/setInterval`, `alert`, `location.href`.
Images: PNG, BMP, baseline JPEG. Forms: GET and POST. Not supported: scripts using regex/classes, CSS grid, animations, iframes, cookies, WebSockets, HTTPS on bare metal.
