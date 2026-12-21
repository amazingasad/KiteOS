#!/system/bin/sh
# Magisk installer hook: place the KiteOS payload where KiteRunner and the helper expect it.
SKIPUNZIP=0
ui_print "- KiteOS payload module"
DEST=/data/adb/kiteos
mkdir -p "$DEST" || abort "cannot create $DEST"
cp -f "$MODPATH/payload/system.kfs" "$DEST/system.kfs" || abort "copy failed"
[ -f "$MODPATH/payload/boot.img" ] && cp -f "$MODPATH/payload/boot.img" "$DEST/boot.img"
if command -v sha256sum >/dev/null 2>&1; then
  (cd "$DEST" && echo "$(cut -d' ' -f1 "$MODPATH/payload/SHA256")  system.kfs" | sha256sum -c >/dev/null 2>&1) || abort "checksum mismatch"
fi
set_perm_recursive "$MODPATH/system/bin" 0 0 0755 0755
ui_print "- installed to $DEST"
ui_print "- open KiteRunner and choose 'Use installed image'"
