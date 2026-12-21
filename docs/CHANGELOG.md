# Changelog

Update this file and the README (feature list, screenshots, limitations) with every OS change.

## Unreleased
- Fix: KiteRunner now accepts re-compressed (DEFLATE) ROM ZIPs and ZIPs that wrap the ROM ZIP (the GitHub Actions artifact download), instead of "only stored entries are supported".
- Fix: KiteRunner crashed when picking a ROM because libkitejni.so depended on a build-machine path; the engine now has a proper SONAME. Import errors are shown instead of crashing.
- Releases: ci-release now publishes ROM ZIPs, Magisk module and APKs to GitHub Releases on every push to main (rolling `latest`) and on `v*` tags.
- CI fixes: KiteRunner Compose layout compile error (BoxWithConstraints scope); QEMU selftest made lighter and given a longer timeout (TCG is slow). First CI run showed the kernel boots in QEMU (ramfb, virtio-input, virtio-net, shell up).

## 1.0.0
- Initial release: AArch64 kernel (QEMU virt), portable `kite-core` OS, shell with gesture language, KiteScript runtime,
  browser engine, apps (Settings, Browser, Gallery, Media, 2048, Chess, Ludo, Cards), ROM packager + recovery installer + Magisk module,
  KiteRunner Android app, four CI workflows.
