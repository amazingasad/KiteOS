# KiteRunner user guide

KiteRunner runs the KiteOS ROM ZIP inside an Android app (root assumed but optional for core use).

1. Install `kiterunner-<v>-release.apk` (or debug). Allow "install unknown apps".
2. **Choose KiteOS ZIP…** and pick `kiteos-<v>.zip` or `kiteos-<v>-userland.zip`. The app verifies the manifest, SHA-256 and filesystem and shows version/kind/apps.
   *Open from path (root)…* reads a file the app cannot access directly via `su`.
3. **Boot**. KiteOS fills the whole screen (edge-to-edge, camera cutout and system bars respected, immersive mode). Gestures start at the screen edges: top = shade, bottom = home, right = app switcher, left = back. A hardware keyboard works. Open the **device menu** with the small handle at the bottom of the screen.
4. Device menu: pick a **display profile** (Native, 75 % / 50 % render scale for speed, Phone HD+/FHD+, Compact, Tablet, Square), **Rotate**, **FPS** overlay, **Log**, **Send file to OS** (any Android file lands in KiteOS Files > Downloads, 32 MiB max) and **Export from OS** (type a KiteOS path such as `/home/Downloads/x.png`, then choose where to save it on Android). Switching profile reboots at the new size and keeps your data.
   Controls: **Pause/Resume**, **Reboot** (keeps data), **Snapshots** (user-data save/restore), **Screenshot** (saved under `Android/data/dev.kiteos.runner/files/KiteOS/`), **Lock**, **Log** (console), **Wipe data**, **Power off**.
5. Network: KiteOS web requests use the phone's connection (HTTP and HTTPS).
6. **Stage to /data (root)** copies the system image to `/data/adb/kiteos/system.kfs` for the Magisk/boot flow.

Performance tips: keep the screen on (the app does), close other heavy apps; the FPS counter shows presented frames per second.
Data lives in app storage per ROM; uninstalling the app deletes it — take a snapshot first and copy it out if needed.
