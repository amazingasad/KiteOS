#!/usr/bin/env bash
# Role: run the KiteOS kernel interactively in QEMU (virt machine, ramfb display, virtio touch/keyboard/net).
# Usage: tools/qemu-run.sh path/to/kernel.img [headless]
set -euo pipefail
KERNEL="${1:?usage: qemu-run.sh kernel.img [headless]}"
MODE="${2:-gui}"
DISPLAY_ARGS=(-display sdl)
[ "$MODE" = "headless" ] && DISPLAY_ARGS=(-display none)
exec qemu-system-aarch64 \
  -M virt -cpu cortex-a72 -m 512M \
  -kernel "$KERNEL" \
  -device ramfb \
  -device virtio-tablet-device \
  -device virtio-keyboard-device \
  -device virtio-net-device,netdev=n0 -netdev user,id=n0 \
  "${DISPLAY_ARGS[@]}" \
  -serial mon:stdio
