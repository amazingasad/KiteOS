#!/usr/bin/env bash
# Role: (re)sign and verify an APK with apksigner — for manual signing outside CI.
# Usage: KEYSTORE=ks.jks KS_PASS=... KEY_ALIAS=... KEY_PASS=... tools/sign-apk.sh in.apk out.apk
set -euo pipefail
IN="${1:?in.apk}"; OUT="${2:?out.apk}"
APKSIGNER="$(ls "${ANDROID_HOME:-$HOME/android-sdk}"/build-tools/*/apksigner | sort -V | tail -1)"
"$APKSIGNER" sign --ks "${KEYSTORE:?}" --ks-pass "pass:${KS_PASS:?}" --ks-key-alias "${KEY_ALIAS:?}" --key-pass "pass:${KEY_PASS:?}" --out "$OUT" "$IN"
"$APKSIGNER" verify --print-certs "$OUT"
