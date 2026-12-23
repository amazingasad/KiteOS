# KiteOS ROM ZIP specification (format 1)

Role: the contract between `romtool` (producer), the recovery installer, the Magisk module and KiteRunner (consumers).

A KiteOS ROM is an ordinary ZIP (stored entries, reproducible timestamps) with this layout:

```
META-INF/com/google/android/update-binary   recovery installer (POSIX sh, TWRP convention)
META-INF/com/google/android/updater-script  "#MAGISK" marker line (convention only)
kiteos/rom.json                             manifest (below)
kiteos/system.kfs                           the OS image: KFS1 filesystem (kernel-independent)
kiteos/kernel.img                           raw AArch64 kernel (Linux-Image header) — full ROMs only
kiteos/boot.img                             Android boot-image v0 container around kernel.img — full ROMs only
kiteos/boot.cfg                             kernel command line used for boot.img
kiteos/SHA256SUMS                           sha256sum -c compatible, paths relative to kiteos/
```

## rom.json

| field | meaning |
|---|---|
| `name` | always `"KiteOS"` |
| `kind` | `"full"` (kernel + system) or `"userland"` (system only; runs in KiteRunner) |
| `version` | release version |
| `arch` | `"aarch64"` |
| `format` | `1` |
| `system` | `{path,size,sha256,crc32}` of `kiteos/system.kfs` |
| `kernel` / `bootimg` | `{path,size,sha256}` or `null` |
| `min_runner` | minimum KiteRunner version |
| `display` | `{width,height,layout}` — a default/hint only since v2.1: the OS adapts to whatever size, density and insets the host reports |

## KFS1 (system.kfs)

Flat, read-only, CRC-protected archive of `/apps/<id>/{manifest.json,main.ks}`, `/media/...` and `/system/...`.
At runtime the VFS overlays a writable layer (settings, app data, screenshots) that the host persists:
the kernel keeps it in RAM on QEMU, KiteRunner stores it per ROM and in snapshots.

## Consumers

* Recovery (`update-binary`): verifies `SHA256SUMS`, installs `system.kfs` to `/data/kiteos`, backs up and flashes `boot.img` (full ROMs).
* Magisk module (`kiteos-magisk-<v>.zip`): stages `system.kfs`; flashing the boot image is a separate, explicit command.
* KiteRunner: validates `rom.json`, recomputes the SHA-256 of `system.kfs`, parses KFS1, then boots the same `kite-core` OS in userspace.

## v2.1 additions (still format 1)

* `/store/catalog.json` and `/store/pkg/<id>.kapp` — the sample App Store feed and its packages (validated by `romtool`: the catalog version must match each package manifest).
* `/data/.apps/<id>/` — user-installed apps (writable layer, never in `system.kfs`); the package manager is the only writer.
* `.kapp` — app package ZIP, see `docs/STORE-API.md`.
* `/data/browser/` — cookies, permissions, history, bookmarks and `sites/<origin>.json` (localStorage) written by the Browser; `/home/{Documents,Downloads,Pictures,Music,Videos}` — user files shown by Files.
Older format-1 consumers keep working: nothing in `rom.json` changed.
