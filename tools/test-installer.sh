#!/usr/bin/env bash
# Role: exercises the recovery installer (update-binary) against a fake partition — good ZIP installs, tampered ZIP is rejected.
# Usage: tools/test-installer.sh path/to/kiteos.zip
set -euo pipefail
ZIP="$(readlink -f "${1:?usage: test-installer.sh kiteos.zip}")"
W="$(mktemp -d)"
trap 'rm -rf "$W"' EXIT
head -c 20000 /dev/zero > "$W/fakeboot"
export KITEOS_ALLOW_ANY_ARCH=1 KITEOS_DATA="$W/data" KITEOS_TMP="$W/tmp" KITEOS_BOOT="$W/fakeboot"
BIN="$W/update-binary"
unzip -p "$ZIP" META-INF/com/google/android/update-binary > "$BIN"
sh "$BIN" 3 1 "$ZIP"
[ -f "$W/data/system.kfs" ] || { echo "FAIL: payload not installed"; exit 1; }
echo "OK: good ZIP installed"
# tamper: flip a byte inside system.kfs, re-zip
mkdir "$W/x" && (cd "$W/x" && unzip -q "$ZIP" && printf 'X' | dd of=kiteos/system.kfs bs=1 seek=100 conv=notrunc 2>/dev/null && zip -q -r "$W/bad.zip" META-INF kiteos)
rm -rf "$W/data2"
if KITEOS_DATA="$W/data2" sh "$BIN" 3 1 "$W/bad.zip"; then echo "FAIL: tampered ZIP was accepted"; exit 1; fi
[ ! -e "$W/data2/system.kfs" ] || { echo "FAIL: tampered payload written"; exit 1; }
echo "OK: tampered ZIP rejected, nothing written"
