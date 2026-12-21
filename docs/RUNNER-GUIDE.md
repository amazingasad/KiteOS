# KiteRunner user guide

KiteRunner runs the KiteOS ROM ZIP inside an Android app (root assumed but optional for core use).

1. Install `kiterunner-<v>-release.apk` (or debug). Allow "install unknown apps".
2. **Choose KiteOS ZIP…** and pick `kiteos-<v>.zip` or `kiteos-<v>-userland.zip`. The app verifies the manifest, SHA-256 and filesystem and shows version/kind/apps.
   *Open from path (root)…* reads a file the app cannot access directly via `su`.
3. **Boot**. The Passport-style body shows a square display, back/home/menu buttons and a working keyboard. Touch the screen edges (the bezel counts) for the gesture language.
4. Controls: **Pause/Resume**, **Reboot** (keeps data), **Snapshots** (user-data save/restore), **Screenshot** (saved under `Android/data/dev.kiteos.runner/files/KiteOS/`), **Lock**, **Log** (console), **Wipe data**, **Power off**.
5. Network: KiteOS web requests use the phone's connection (HTTP and HTTPS).
6. **Stage to /data (root)** copies the system image to `/data/adb/kiteos/system.kfs` for the Magisk/boot flow.

Performance tips: keep the screen on (the app does), close other heavy apps; the FPS counter shows presented frames per second.
Data lives in app storage per ROM; uninstalling the app deletes it — take a snapshot first and copy it out if needed.
