#!/sbin/sh
#################################################################
# KiteOS recovery installer (TWRP / OrangeFox / any recovery that runs update-binary)
#   $1 = recovery API version, $2 = output pipe fd, $3 = path to this ZIP
# Environment overrides (used for dry runs and tests):
#   KITEOS_DRYRUN=1     print what would be done, write nothing to partitions
#   KITEOS_DATA=<dir>   where to place the payload   (default /data/kiteos)
#   KITEOS_ALLOW_ANY_ARCH=1  skip the ARM64 check (tests only)
#   KITEOS_BOOT=<path>  boot partition / file to flash (default: auto-detect)
#################################################################
OUTFD=$2
ZIPFILE=$3
[ -z "$OUTFD" ] && OUTFD=1

ui_print() { echo "ui_print $1" >&$OUTFD; echo "ui_print" >&$OUTFD; }
abort() { ui_print "ERROR: $1"; ui_print "Nothing was changed."; exit 1; }

DATA=${KITEOS_DATA:-/data/kiteos}
TMP=${KITEOS_TMP:-/tmp/kiteos_install}
DRY=${KITEOS_DRYRUN:-0}

ui_print "======================================"
ui_print "   KiteOS installer"
ui_print "======================================"

ARCH=$(uname -m 2>/dev/null)
case "$ARCH" in
  aarch64|arm64|armv8*) ;;
  *) [ "$KITEOS_ALLOW_ANY_ARCH" = "1" ] || abort "this ROM is for ARM64 devices (found: $ARCH)";;
esac

rm -rf "$TMP"; mkdir -p "$TMP" || abort "cannot create $TMP"
unzip -o "$ZIPFILE" 'kiteos/*' -d "$TMP" >/dev/null 2>&1 || abort "cannot unpack the ZIP (is unzip available in this recovery?)"
SRC="$TMP/kiteos"
[ -f "$SRC/rom.json" ] || abort "kiteos/rom.json is missing"
[ -f "$SRC/system.kfs" ] || abort "kiteos/system.kfs is missing"

# ---- integrity ------------------------------------------------------------
if command -v sha256sum >/dev/null 2>&1; then
  ui_print "- verifying checksums"
  (cd "$SRC" && sha256sum -c SHA256SUMS >/dev/null 2>&1) || abort "checksum mismatch, the ZIP is damaged"
else
  ui_print "- sha256sum not available, skipping checksum verification"
fi

KIND=$(sed -n 's/.*"kind": *"\([a-z]*\)".*/\1/p' "$SRC/rom.json" | head -n1)
VER=$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$SRC/rom.json" | head -n1)
ui_print "- KiteOS $VER ($KIND)"

# ---- payload ----------------------------------------------------------------
ui_print "- installing system image to $DATA"
mkdir -p "$DATA/backup" || abort "cannot create $DATA"
cp -f "$SRC/system.kfs" "$DATA/system.kfs.new" || abort "copy failed"
mv -f "$DATA/system.kfs.new" "$DATA/system.kfs" || abort "move failed"
cp -f "$SRC/rom.json" "$DATA/rom.json"
chmod 600 "$DATA/system.kfs" 2>/dev/null

if [ "$KIND" != "full" ]; then
  ui_print "- userland-only ROM: no boot image flashed."
  ui_print "  Open KiteRunner to run it."
  ui_print "Done."
  exit 0
fi

# ---- boot image -------------------------------------------------------------
[ -f "$SRC/boot.img" ] || abort "boot.img is missing from a full ROM"
BOOT=$KITEOS_BOOT
if [ -z "$BOOT" ]; then
  SLOT=$(getprop ro.boot.slot_suffix 2>/dev/null)
  for c in "/dev/block/by-name/boot$SLOT" /dev/block/by-name/boot /dev/block/bootdevice/by-name/boot$SLOT /dev/block/bootdevice/by-name/boot; do
    [ -e "$c" ] && BOOT=$c && break
  done
fi
[ -n "$BOOT" ] || abort "boot partition not found. Set BOOT_PARTITION in kiteos/boot.cfg or flash boot.img manually."
ui_print "- boot target: $BOOT"

STAMP=$(date +%Y%m%d-%H%M%S 2>/dev/null)
BK="$DATA/backup/boot-$STAMP.img"
ui_print "- backing up current boot image to $BK"
dd if="$BOOT" of="$BK" bs=1048576 2>/dev/null || abort "backup failed, refusing to flash"
[ -s "$BK" ] || abort "backup is empty, refusing to flash"

if [ "$DRY" = "1" ]; then
  ui_print "- DRY RUN: would write boot.img to $BOOT"
  exit 0
fi

ui_print "- flashing boot image"
dd if="$SRC/boot.img" of="$BOOT" bs=1048576 conv=notrunc 2>/dev/null || abort "flash failed (restore with: dd if=$BK of=$BOOT)"
SZ=$(wc -c < "$SRC/boot.img")
cmp -n "$SZ" "$SRC/boot.img" "$BOOT" >/dev/null 2>&1 || abort "verification failed (restore with: dd if=$BK of=$BOOT)"
ui_print "- verified"
ui_print "To go back: flash $BK to the boot partition."
ui_print "Done. Reboot to start KiteOS."
exit 0
