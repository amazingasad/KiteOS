# Project rules

- **README must stay current.** Whenever the OS, apps, gestures, ROM format or KiteRunner change, update `README.md`
  (feature list, limitations, screenshots) and add an entry to `docs/CHANGELOG.md` in the same commit.
- **Screenshots:** regenerate with `cargo test -p kite-core --test shell_tests` (writes `build/shots/*.png`), optimise and copy the
  relevant ones to `docs/images/` (names used by the README: home, shade, switcher, settings, browser, gallery, media, 2048, chess, ludo, cards).
- Bump `VERSION` for releases.
- Do not add AI co-author trailers or "Generated with" lines to commits or PRs.
- Never base anything on Linux, Android, Skia, Cairo, WebKit or other existing kernels/UI frameworks; no third-party crates without asking the owner.
- Kernel (`kiteos/kernel`) and Android app are only built in CI; the OS core is tested on the host with `cargo test --workspace`.
