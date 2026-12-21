#!/usr/bin/env bash
# Role: create a release keystore for KiteRunner and print the four GitHub Secrets (values) to store.
# Usage: tools/gen-keystore.sh [alias]   (writes kiterunner-release.jks next to the script's cwd)
set -euo pipefail
ALIAS="${1:-kiterunner}"
STOREPASS="$(openssl rand -hex 12)"
KEYPASS="$STOREPASS"
keytool -genkeypair -v -keystore kiterunner-release.jks -storetype PKCS12 \
  -alias "$ALIAS" -keyalg RSA -keysize 4096 -validity 36500 \
  -storepass "$STOREPASS" -keypass "$KEYPASS" \
  -dname "CN=KiteRunner, O=KiteOS, C=BD"
echo
echo "Add these GitHub repository secrets (Settings > Secrets and variables > Actions):"
echo "  KITE_KEYSTORE_BASE64   = $(base64 -w0 kiterunner-release.jks)"
echo "  KITE_KEYSTORE_PASSWORD = $STOREPASS"
echo "  KITE_KEY_ALIAS         = $ALIAS"
echo "  KITE_KEY_PASSWORD      = $KEYPASS"
echo
echo "KEEP kiterunner-release.jks safe: updates must be signed with the same key."
