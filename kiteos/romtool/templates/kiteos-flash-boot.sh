#!/system/bin/sh
# kiteos-flash-boot: explicit, opt-in flashing of the KiteOS boot image (root).
#   kiteos-flash-boot <boot-partition-or-file>   e.g. /dev/block/by-name/boot_b
# A backup of the current content is written first. Requires I_UNDERSTAND=yes.
IMG=/data/adb/kiteos/boot.img
TARGET=$1
[ "$I_UNDERSTAND" = "yes" ] || { echo "Flashing a boot partition can make a device unbootable."; echo "Re-run with I_UNDERSTAND=yes to continue."; exit 2; }
[ -f "$IMG" ] || { echo "no boot image installed (this payload is userland-only)"; exit 1; }
[ -n "$TARGET" ] || { echo "usage: kiteos-flash-boot <partition>"; exit 1; }
BK=/data/adb/kiteos/backup-$(date +%Y%m%d-%H%M%S).img
dd if="$TARGET" of="$BK" bs=1048576 2>/dev/null && [ -s "$BK" ] || { echo "backup failed"; exit 1; }
dd if="$IMG" of="$TARGET" bs=1048576 conv=notrunc 2>/dev/null || { echo "flash failed; backup at $BK"; exit 1; }
echo "flashed. restore with: dd if=$BK of=$TARGET"
