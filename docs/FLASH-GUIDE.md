# Flash guide — rooted ARM64 device

**Read first.** KiteOS is a from-scratch OS. A flashable ZIP can install the payload and a boot image, but a generic kernel does not
include drivers for your phone's specific display, touch and modem; unsupported hardware will not light up. The supported targets
today are QEMU `virt` and devices exposing a simple framebuffer. To use KiteOS on an ordinary phone, use **KiteRunner** (RUNNER-GUIDE.md).
Flashing can brick a device; keep a backup and a known-good recovery.

## Option A — TWRP / custom recovery (full ROM `kiteos-<v>.zip`)
```bash
adb push kiteos-1.0.0.zip /sdcard/Download/
adb reboot recovery
```
In recovery: **Install → Download → kiteos-1.0.0.zip → swipe**. The installer:
1. refuses non-ARM64 devices, 2. verifies `SHA256SUMS`, 3. installs `system.kfs` to `/data/kiteos`,
4. detects the boot partition (`/dev/block/by-name/boot[_a|_b]`), 5. backs it up to `/data/kiteos/backup/boot-<time>.img`,
6. flashes `boot.img` with `dd`, 7. verifies with `cmp`. To revert: flash the backup image back to the boot partition.

`tools/flash-adb.sh kiteos-1.0.0.zip --recovery` does the push + reboot.

## Option B — Magisk module (`kiteos-magisk-<v>.zip`)
```bash
adb push kiteos-magisk-1.0.0.zip /sdcard/Download/
adb shell su -c "magisk --install-module /sdcard/Download/kiteos-magisk-1.0.0.zip"
adb reboot
```
Or Magisk app → Modules → Install from storage. The module stages `/data/adb/kiteos/system.kfs`. Flashing the boot image is a separate, explicit step:
```bash
adb shell su -c "I_UNDERSTAND=yes /data/adb/modules/kiteos/system/bin/kiteos-flash-boot"
```

## Option C — userland ROM
`kiteos-<v>-userland.zip` has no kernel: it is for KiteRunner and for the installer's payload step only.

## Try the kernel first in QEMU
```bash
tools/qemu-run.sh kernel.img          # window
tools/qemu-run.sh kernel.img headless
# serial console commands: help | selftest | touch d|m|u X Y | launch ID | shot | tasks | poweroff
```
