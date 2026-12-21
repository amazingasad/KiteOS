# Changelog

Update this file and the README (feature list, screenshots, limitations) with every OS change.

## Unreleased
- CI fixes: KiteRunner Compose layout compile error (BoxWithConstraints scope); QEMU selftest made lighter and given a longer timeout (TCG is slow). First CI run showed the kernel boots in QEMU (ramfb, virtio-input, virtio-net, shell up).

## 1.0.0
- Initial release: AArch64 kernel (QEMU virt), portable `kite-core` OS, shell with gesture language, KiteScript runtime,
  browser engine, apps (Settings, Browser, Gallery, Media, 2048, Chess, Ludo, Cards), ROM packager + recovery installer + Magisk module,
  KiteRunner Android app, four CI workflows.
