#!/usr/bin/env bash
# Role: CI boot smoke test — boots kernel.img in QEMU, waits for the boot marker, runs the scripted selftest, captures log + screenshot.
# Usage: tools/qemu-smoke.sh kernel.img OUT_DIR   (exit 0 only if "KITEOS BOOT OK" and "SELFTEST PASS" were printed)
set -uo pipefail
KERNEL="${1:?usage: qemu-smoke.sh kernel.img out-dir}"
OUT="${2:?usage: qemu-smoke.sh kernel.img out-dir}"
mkdir -p "$OUT"
LOG="$OUT/boot.log"
PIPE="$OUT/serial"
MON="$OUT/mon.sock"
rm -f "$PIPE.in" "$PIPE.out" "$MON" "$LOG"
mkfifo "$PIPE.in" "$PIPE.out"

qemu-system-aarch64 \
  -M virt -cpu cortex-a72 -m 512M \
  -kernel "$KERNEL" \
  -device ramfb -device virtio-tablet-device -device virtio-keyboard-device \
  -device virtio-net-device,netdev=n0 -netdev user,id=n0 \
  -display none -monitor "unix:$MON,server,nowait" \
  -serial "pipe:$PIPE" -no-reboot &
QPID=$!

# keep the FIFO open for writing for the whole session
exec 7<>"$PIPE.in"
cat "$PIPE.out" > "$LOG" &
CPID=$!

wait_for() { # marker seconds
  local end=$((SECONDS + $2))
  while [ $SECONDS -lt $end ]; do
    grep -q "$1" "$LOG" 2>/dev/null && return 0
    kill -0 $QPID 2>/dev/null || return 1
    sleep 1
  done
  return 1
}

STATUS=0
if wait_for "KITEOS BOOT OK" 120; then
  echo "boot marker seen"
  python3 - "$MON" "$OUT/screen.ppm" <<'PY' || true
import socket, sys, time
s = socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); time.sleep(0.5)
s.send(("screendump %s\n" % sys.argv[2]).encode()); time.sleep(1.5)
PY
  echo "selftest poweroff" >&7
  if wait_for "SELFTEST PASS" 240; then echo "selftest passed"; else echo "selftest did not pass"; STATUS=1; fi
else
  echo "boot marker NOT seen"; STATUS=1
fi

sleep 2
kill $QPID 2>/dev/null; kill $CPID 2>/dev/null; exec 7>&-
[ -f "$OUT/screen.ppm" ] && (convert "$OUT/screen.ppm" "$OUT/screen.png" 2>/dev/null || true)
rm -f "$PIPE.in" "$PIPE.out" "$MON"
echo "---- boot log (tail) ----"; tail -n 40 "$LOG"
exit $STATUS
