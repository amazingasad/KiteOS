#!/usr/bin/env bash
# Role: local/CI driver that turns kiteos/apps + rom/assets (+ optional kernel) into the flashable ROM, userland ROM and Magisk module.
# Usage: rom/build-rom.sh VERSION [path/to/kernel.img]   -> dist/kiteos-VERSION.zip, dist/kiteos-VERSION-userland.zip, dist/kiteos-magisk-VERSION.zip
set -euo pipefail
V="${1:?usage: build-rom.sh VERSION [kernel.img]}"
KERNEL="${2:-}"
cd "$(dirname "$0")/.."
cargo build --release -p romtool
RT=target/release/romtool
mkdir -p build dist
$RT kfs --apps kiteos/apps --assets rom/assets --out build/system.kfs
if [ -n "$KERNEL" ]; then
  $RT rom --version "$V" --kfs build/system.kfs --kernel "$KERNEL" --out "dist/kiteos-$V.zip"
  $RT bootimg --kernel "$KERNEL" --out build/boot.img
  $RT magisk --version "$V" --kfs build/system.kfs --bootimg build/boot.img --out "dist/kiteos-magisk-$V.zip"
fi
$RT rom --version "$V" --kfs build/system.kfs --out "dist/kiteos-$V-userland.zip"
[ -n "$KERNEL" ] || $RT magisk --version "$V" --kfs build/system.kfs --out "dist/kiteos-magisk-$V.zip"
for z in dist/kiteos-"$V".zip dist/kiteos-"$V"-userland.zip; do [ -f "$z" ] && $RT verify "$z"; done
ls -l dist
