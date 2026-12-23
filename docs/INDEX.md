# Final file INDEX

Generated from the repository (roles come from each file's header). `Feeds` = the build artifact the file ends up in.

| Path | Role | Feeds |
|---|---|---|
| `.gitignore` | ignore rules | documentation / build config |
| `Cargo.lock` | locked dependency graph (workspace crates only) | documentation / build config |
| `Cargo.toml` | Cargo/build manifest | documentation / build config |
| `README.md` | documentation | documentation / build config |
| `VERSION` | release version | documentation / build config |
| `.github/workflows/ci-kiteos.yml` | builds + tests KiteOS (core, apps, aarch64 kernel), packages the flashable ROM ZIP, userland ZIP and Magisk module. | CI orchestration |
| `.github/workflows/ci-kiterunner.yml` | builds KiteRunner debug + signed release APKs on ubuntu-latest using only Android command-line tools and the Gradle wrapper. | CI orchestration |
| `.github/workflows/ci-qemu.yml` | boots the KiteOS kernel in QEMU (aarch64 virt), runs the scripted selftest, uploads the boot log and a framebuffer screenshot. | CI orchestration |
| `.github/workflows/ci-release.yml` | on a v* tag, builds ROM + APKs by reusing the other workflows and attaches every artifact to a GitHub Release. | CI orchestration |
| `docs/ARCHITECTURE.md` | documentation | documentation / build config |
| `docs/BUILD-GUIDE.md` | documentation | documentation / build config |
| `docs/DEV-GUIDE.md` | documentation | documentation / build config |
| `docs/FLASH-GUIDE.md` | documentation | documentation / build config |
| `docs/RUNNER-GUIDE.md` | documentation | documentation / build config |
| `kiteos/apps/2048/main.ks` | KiteOS app script (KiteScript) | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/2048/manifest.json` | KiteOS app manifest | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/browser/about.html` | browser demo page | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/browser/home.html` | browser demo page | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/browser/main.ks` | KiteOS app script (KiteScript) | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/browser/manifest.json` | KiteOS app manifest | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/browser/test.html` | browser demo page | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/cards/main.ks` | KiteOS app script (KiteScript) | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/cards/manifest.json` | KiteOS app manifest | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/chess/main.ks` | KiteOS app script (KiteScript) | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/chess/manifest.json` | KiteOS app manifest | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/gallery/main.ks` | KiteOS app script (KiteScript) | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/gallery/manifest.json` | KiteOS app manifest | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/ludo/main.ks` | KiteOS app script (KiteScript) | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/ludo/manifest.json` | KiteOS app manifest | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/media/main.ks` | KiteOS app script (KiteScript) | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/media/manifest.json` | KiteOS app manifest | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/settings/main.ks` | KiteOS app script (KiteScript) | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/settings/manifest.json` | KiteOS app manifest | ROM ZIPs + KiteRunner APK |
| `kiteos/core/Cargo.toml` | Cargo/build manifest | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/anim.rs` | Spring physics. Every KiteOS motion is a Spring: interruptible, velocity-preserving. | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/chess.rs` | Chess engine: legal move generation (castling, en passant, promotion), FEN I/O and an | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/font.rs` | 5x8 bitmap glyph source (ASCII 0x20..0x7E). Column-major, bit0 = top row. | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/fs.rs` | KiteFS: the KiteOS filesystem. | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/gfx.rs` | KiteOS 2D vector renderer. Anti-aliased rounded rects, circles, polygons, | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/hal.rs` | Hardware Abstraction Layer. One trait, two backends: | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/icons.rs` | Vector icon set drawn from primitives (no font / image assets). | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/image.rs` | Image decoding (written from scratch): PNG (all colour types, 1-16 bit, non-interlaced and | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/input.rs` | Raw input events and the gesture recognizer that turns them into the | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/lib.rs` | KiteOS core: everything above the HAL. `no_std` + `alloc`, zero dependencies. | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/math.rs` | no_std float math (f32 for graphics, f64 for the script VM). No libm dependency. | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/media.rs` | Audio subsystem + media containers. | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/net.rs` | KiteNet: a from-scratch TCP/IP stack — Ethernet II, ARP, IPv4, ICMP echo, UDP, DHCP client, | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/runtime.rs` | KiteOS app runtime: manifest, one script interpreter per app, the `kite.*` native API, | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/shell.rs` | KiteOS system shell + compositor. One `System` owns the HAL, the running apps and every piece | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/theme.rs` | "Soft Geometry" — the KiteOS design language. | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/ui.rs` | Declarative UI engine. Apps return a tree of plain script objects: | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/script/builtins.rs` | Global objects and built-in methods for KiteScript. | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/script/interp.rs` | Tree-walking evaluator for KiteScript. | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/script/json.rs` | JSON for KiteScript values (used by manifests, settings storage and JSON.parse). | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/script/lexer.rs` | KiteScript lexer. Produces a flat token vector with newline-before flags | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/script/mod.rs` | KiteScript: the JavaScript-like language KiteOS apps (and the browser's | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/script/parser.rs` | KiteScript parser: ES5/ES6-subset → AST. | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/web/css.rs` | CSS parser + cascade for the KiteOS browser. Supports type/class/id/universal/attribute selectors, | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/web/dom.rs` | DOM + forgiving HTML parser for the KiteOS browser. | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/web/layout.rs` | Browser layout engine: block flow, inline line-breaking, flexbox-lite, lists, form controls, images. | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/web/mod.rs` | KiteOS browser engine: HTML5-subset parser, CSS cascade, flow/inline/flex layout, painter, | ROM ZIPs + KiteRunner APK |
| `kiteos/core/tests/dyn.txt` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/dyn.z` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/engine_tests.rs` | host test suite (cargo test; run in CI)| CI only (not shipped)|
| `kiteos/core/tests/net_tests.rs` | host test suite (cargo test; run in CI)| CI only (not shipped)|
| `kiteos/core/tests/script_tests.rs` | host test suite (cargo test; run in CI)| CI only (not shipped)|
| `kiteos/core/tests/shell_tests.rs` | host test suite (cargo test; run in CI)| CI only (not shipped)|
| `kiteos/core/tests/web_tests.rs` | host test suite (cargo test; run in CI)| CI only (not shipped)|
| `kiteos/core/tests/fixtures/gray.jpg` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/fixtures/gray.png` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/fixtures/gray.ref.png` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/fixtures/pal.png` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/fixtures/photo420.jpg` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/fixtures/photo420.ref.png` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/fixtures/photo422.jpg` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/fixtures/photo422.ref.png` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/fixtures/photo444.jpg` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/fixtures/photo444.ref.png` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/fixtures/prog.jpg` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/fixtures/rgb.png` | test fixture| CI only (not shipped)|
| `kiteos/core/tests/fixtures/rgba.png` | test fixture| CI only (not shipped)|
| `kiteos/kernel/Cargo.lock` | locked dependency graph (workspace crates only) | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/Cargo.toml` | Cargo/build manifest | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/build.rs` | tell the linker to use kernel/link.ld and tolerate our own mem* routines. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/link.ld` | memory layout of the KiteOS kernel image (loaded at 0x40080000 on QEMU virt). | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/.cargo/config.toml` | Cargo/build manifest | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/src/arch.rs` | AArch64 primitives (timer regs, barriers, PSCI) plus hand-written asm: context switch, mem* routines. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/src/boot.rs` | boot code — Linux-Image header (QEMU -kernel), EL2->EL1 drop, FPU, vectors, bss, identity MMU, jump to kmain. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/src/fwcfg.rs` | QEMU fw_cfg (MMIO) driver and ramfb framebuffer setup — the "simple framebuffer" display path. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/src/hal_hw.rs` | the "real hardware" HAL backend — ramfb/simple framebuffer, virtio-input/net, generic timer, PSCI power. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/src/main.rs` | kernel entry (kmain), task set-up (ui / input / heartbeat / console), panic + exception handlers. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/src/mem.rs` | memory manager — first-fit coalescing heap (global allocator) + bump DMA/page region for devices. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/src/sched.rs` | cooperative round-robin scheduler — kernel tasks with private stacks and an asm context switch. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/src/selftest.rs` | scripted boot smoke test — drives the real shell with injected touches and prints PASS/FAIL markers for CI. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/src/timer.rs` | time sources — ARM generic timer (monotonic), PL031 RTC (wall clock), selftest clock skew. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/src/uart.rs` | PL011 UART driver (console, boot log, command channel) and kprint!/kprintln! macros. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/src/vinput.rs` | virtio-input driver — tablet (absolute touch) and keyboard events into the kernel input queue. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/src/virtio.rs` | virtio-mmio transport (legacy v1 and modern v2) and split-virtqueue implementation. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/kernel/src/vnet.rs` | virtio-net driver — raw Ethernet frames for the kite-core TCP/IP stack. | kiteos-<v>.zip (kernel.img), QEMU smoke test |
| `kiteos/romtool/Cargo.toml` | Cargo/build manifest | all ROM ZIPs / Magisk module |
| `kiteos/romtool/src/assets.rs` | Procedurally generated demo media (music, video) so the ROM ships with content and no binary blobs. | all ROM ZIPs / Magisk module |
| `kiteos/romtool/src/main.rs` | romtool: builds KiteOS release artifacts (std, no external crates). | all ROM ZIPs / Magisk module |
| `kiteos/romtool/src/sha256.rs` | SHA-256 (FIPS 180-4), written from scratch. | all ROM ZIPs / Magisk module |
| `kiteos/romtool/src/zipw.rs` | Minimal ZIP writer/reader (stored entries only), written from scratch. | all ROM ZIPs / Magisk module |
| `kiteos/romtool/templates/kiteos-flash-boot.sh` | shell script | all ROM ZIPs / Magisk module |
| `kiteos/romtool/templates/magisk-customize.sh` | shell script | all ROM ZIPs / Magisk module |
| `kiteos/romtool/templates/update-binary.sh` | shell script | all ROM ZIPs / Magisk module |
| `kiteos/runner-lib/Cargo.toml` | Cargo/build manifest | KiteRunner APK (libkiteos_native.so) |
| `kiteos/runner-lib/src/lib.rs` | KiteRunner native engine — loads a KiteOS ROM ZIP and runs the shared `kite-core` OS on the virtual HAL (C ABI for the JNI shim). | KiteRunner APK (libkiteos_native.so) |
| `kiteos/runner-lib/tests/rom_boot.rs` | host test suite (cargo test; run in CI)| CI only (not shipped)|
| `kiterunner/build.gradle.kts` | root Gradle build — pins plugin versions for the whole project. | KiteRunner APK |
| `kiterunner/gradle.properties` | Gradle/Android build properties (CI-friendly: bigger heap, caching on). | KiteRunner APK |
| `kiterunner/gradlew` | Gradle wrapper script | KiteRunner APK |
| `kiterunner/gradlew.bat` | Gradle wrapper (Windows) | KiteRunner APK |
| `kiterunner/settings.gradle.kts` | Gradle settings for the KiteRunner Android project (single :app module). | KiteRunner APK |
| `kiterunner/app/build.gradle.kts` | KiteRunner app module — Compose UI, CMake JNI shim, cargo-ndk build of the Rust engine, CI-friendly signing. | KiteRunner APK |
| `kiterunner/app/proguard-rules.pro` | R8 rules — keep the JNI entry points (called from C by name). | KiteRunner APK |
| `kiterunner/app/src/main/AndroidManifest.xml` | app manifest — one activity, internet for host-assisted HTTP, vibrate for haptics. --> | KiteRunner APK |
| `kiterunner/app/src/main/cpp/CMakeLists.txt` | builds the JNI shim (libkitejni.so) that links the Rust engine (libkiteos_native.so from jniLibs). | KiteRunner APK |
| `kiterunner/app/src/main/cpp/kitejni.c` | JNI shim — maps dev.kiteos.runner.NativeBridge methods onto the Rust engine's C ABI (kite_*). | KiteRunner APK |
| `kiterunner/app/src/main/java/dev/kiteos/runner/Engine.kt` | the virtual device — engine thread driving the Rust OS at vsync, wiring display, audio, haptics, network, storage to Android. | KiteRunner APK |
| `kiterunner/app/src/main/java/dev/kiteos/runner/MainActivity.kt` | single activity — hosts the Compose UI and the view-model that owns the virtual device. | KiteRunner APK |
| `kiterunner/app/src/main/java/dev/kiteos/runner/NativeBridge.kt` | Kotlin face of the JNI shim (libkitejni.so -> Rust engine libkiteos_native.so). | KiteRunner APK |
| `kiterunner/app/src/main/java/dev/kiteos/runner/RomStore.kt` | on-device library — imported ROM ZIPs, per-ROM user data, snapshots; root-assisted file access and staging. | KiteRunner APK |
| `kiterunner/app/src/main/java/dev/kiteos/runner/RunnerViewModel.kt` | host controller state — ROM library, boot/pause/reset/snapshot actions, console log, touch mapping to the virtual display. | KiteRunner APK |
| `kiterunner/app/src/main/java/dev/kiteos/runner/Ui.kt` | Jetpack Compose UI — ROM library screen, Passport-style device skin with working keyboard, host controls, log console. | KiteRunner APK |
| `kiterunner/app/src/main/res/drawable/ic_launcher_fg.xml` | launcher icon foreground — the KiteOS kite (soft geometry diamond). --> | KiteRunner APK |
| `kiterunner/app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml` | adaptive launcher icon. --> | KiteRunner APK |
| `kiterunner/app/src/main/res/values/colors.xml` | launcher background colour. --> | KiteRunner APK |
| `kiterunner/app/src/main/res/values/strings.xml` | app strings. --> | KiteRunner APK |
| `kiterunner/app/src/main/res/values/themes.xml` | base window theme (dark, edge-to-edge friendly). --> | KiteRunner APK |
| `kiterunner/gradle/wrapper/gradle-wrapper.jar` | Gradle wrapper | KiteRunner APK |
| `kiterunner/gradle/wrapper/gradle-wrapper.properties` | Gradle properties | KiteRunner APK |
| `rom/ROM-SPEC.md` | the contract between `romtool` (producer), the recovery installer, the Magisk module and KiteRunner (consumers). | ROM ZIPs |
| `rom/build-rom.sh` | local/CI driver that turns kiteos/apps + rom/assets (+ optional kernel) into the flashable ROM, userland ROM and Magisk module. | ROM ZIPs |
| `rom/assets/photos/City/dusk_blocks.jpg` | sample photo (EXIF) for Gallery | ROM ZIPs + KiteRunner APK |
| `rom/assets/photos/City/night_towers.jpg` | sample photo (EXIF) for Gallery | ROM ZIPs + KiteRunner APK |
| `rom/assets/photos/Nature/alpine_morning.jpg` | sample photo (EXIF) for Gallery | ROM ZIPs + KiteRunner APK |
| `rom/assets/photos/Nature/green_valley.jpg` | sample photo (EXIF) for Gallery | ROM ZIPs + KiteRunner APK |
| `rom/assets/photos/Nature/portrait_orient6.jpg` | sample photo (EXIF) for Gallery | ROM ZIPs + KiteRunner APK |
| `rom/assets/photos/Nature/violet_ridge.jpg` | sample photo (EXIF) for Gallery | ROM ZIPs + KiteRunner APK |
| `tools/ci-trigger.sh` | trigger a CI workflow with the GitHub CLI, wait for it, and download its artifacts. | CI / manual workflows |
| `tools/flash-adb.sh` | push a KiteOS ROM / Magisk module to a rooted device over adb and print (or run) the install step. | CI / manual workflows |
| `tools/gen-keystore.sh` | create a release keystore for KiteRunner and print the four GitHub Secrets (values) to store. | CI / manual workflows |
| `tools/qemu-run.sh` | run the KiteOS kernel interactively in QEMU (virt machine, ramfb display, virtio touch/keyboard/net). | CI / manual workflows |
| `tools/qemu-smoke.sh` | CI boot smoke test — boots kernel.img in QEMU, waits for the boot marker, runs the scripted selftest, captures log + screenshot. | CI / manual workflows |
| `tools/sign-apk.sh` | (re)sign and verify an APK with apksigner — for manual signing outside CI. | CI / manual workflows |
| `tools/test-installer.sh` | exercises the recovery installer (update-binary) against a fake partition — good ZIP installs, tampered ZIP is rejected. | CI / manual workflows |
| `docs/BROWSER.md` | rendering and browser-engine notes (DPI, vector text, supported HTML/CSS/JS subset) | documentation / build config |
| `docs/STORE-API.md` | App Store catalog adapter contract and .kapp package format | documentation / build config |
| `kiteos/apps/browser/data.json` | sample JSON for the engine demo `fetch()` | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/browser/demo.html` | browser engine demo page (grid, variables, fetch, async, storage) | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/browser/search.html` | local search-results page used by the address bar | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/files/main.ks` | Files app: own storage tree (KiteScript) | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/files/manifest.json` | KiteOS app manifest | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/installer/main.ks` | Installer app: .kapp sideloader (KiteScript) | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/installer/manifest.json` | KiteOS app manifest | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/music/main.ks` | Music app: queue, playlists, background playback (KiteScript) | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/music/manifest.json` | KiteOS app manifest | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/store/main.ks` | Store app: catalog adapters + storefront (KiteScript) | ROM ZIPs + KiteRunner APK |
| `kiteos/apps/store/manifest.json` | KiteOS app manifest | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/pkg.rs` | package manager: .kapp ZIP reader, manifest checks, transactional install/uninstall | ROM ZIPs + KiteRunner APK |
| `kiteos/core/src/script/promise.rs` | Promises, microtask queue and async/await frame machine | ROM ZIPs + KiteRunner APK |
| `kiteos/runner-lib/build.rs` | build script for the native runner library | KiteRunner APK |
| `kiteos/store/catalog.json` | sample App Store feed shipped in the ROM at /store/catalog.json | ROM ZIPs |
| `kiteos/store/packages/calc/main.ks` | sample store package source: calc | ROM ZIPs (packed to /store/pkg/calc.kapp) |
| `kiteos/store/packages/calc/manifest.json` | sample store package manifest: calc | ROM ZIPs |
| `kiteos/store/packages/clock/main.ks` | sample store package source: clock | ROM ZIPs (packed to /store/pkg/clock.kapp) |
| `kiteos/store/packages/clock/manifest.json` | sample store package manifest: clock | ROM ZIPs |
| `kiteos/store/packages/notes/main.ks` | sample store package source: notes | ROM ZIPs (packed to /store/pkg/notes.kapp) |
| `kiteos/store/packages/notes/manifest.json` | sample store package manifest: notes | ROM ZIPs |
