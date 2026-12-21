#!/usr/bin/env bash
# Role: push a KiteOS ROM / Magisk module to a rooted device over adb and print (or run) the install step.
# Usage: tools/flash-adb.sh kiteos-X.zip [--recovery | --magisk]
set -euo pipefail
ZIP="${1:?usage: flash-adb.sh file.zip [--recovery|--magisk]}"
MODE="${2:-}"
adb wait-for-device
adb push "$ZIP" /sdcard/Download/
NAME="$(basename "$ZIP")"
case "$MODE" in
  --recovery)
    echo "Rebooting to recovery. In TWRP: Install -> Download -> $NAME -> swipe to confirm."
    adb reboot recovery ;;
  --magisk)
    adb shell su -c "magisk --install-module /sdcard/Download/$NAME"
    echo "Module installed; reboot to activate (adb reboot)." ;;
  *)
    echo "Pushed to /sdcard/Download/$NAME"
    echo "Flash with TWRP (see docs/FLASH-GUIDE.md) or use --magisk for the module variant." ;;
esac
