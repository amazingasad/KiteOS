# Developer guide — adding a KiteOS app

An app is a folder in `kiteos/apps/<id>/` with two files. CI packs every folder into `system.kfs` automatically (`romtool kfs` validates the manifest).

## manifest.json
```json
{ "id": "hello", "name": "Hello", "icon": "star", "color": "#6C7BFF",
  "entry": "main.ks", "version": "1.0", "description": "My first app",
  "permissions": ["settings"] }
```
Permissions: `net, web, fs, audio, media, settings, power, background`. Icons: see `kiteos/core/src/icons.rs` (gear, image, music, globe, chess, dice, cards, tiles, star, info, …).

## main.ks
```js
let count = 0;
function render() {
  return { type: 'column', padding: 16, gap: 12, align: 'center', children: [
    { type: 'text', text: 'Taps: ' + count, size: 24 },
    { type: 'button', text: 'Tap me', variant: 'primary', onTap: () => { count++; kite.invalidate(); } },
  ]};
}
function onBack() { kite.exit(); }
```
Hooks: `render()`, `onStart(args)`, `onTick(dt)` (call `kite.invalidate()` to redraw), `onKey({key})`, `onBack()`, `onCorner(name)`, `onResume`, `onPause`, `onNewArgs`.

UI nodes: `column row stack text button icon image spacer scroll input toggle slider progress canvas card web`. Props: `padding gap flex align justify w h radius bg opacity variant id`.
Callbacks: `onTap onChange onSubmit onPan onPinch onLong onDown`. Canvas ops: `rect rect_g stroke circle ring line text icon image poly shadow clip unclip`.

`kite.*` API: `storage`, `fs`, `http`, `audio`, `video`, `image.info`, `notify`, `toast`, `vibrate`, `setTimeout/setInterval`, `launch`, `system.*`, `web.*`, `chess.*`.
Full language support list: ARCHITECTURE.md §8.

## Test it
1. Headless: add the app id to `APPS` in `kiteos/core/tests/shell_tests.rs`, run `cargo test -p kite-core --test shell_tests` (screenshots land in `build/shots/`).
2. CI: push; `ci-kiteos` builds the ROM, `ci-qemu` boots it; load the ZIP in KiteRunner.

## Add a HAL backend / device
Implement `trait Hal` (`kiteos/core/src/hal.rs`). `kiteos/kernel/src/hal_hw.rs` is the reference for hardware, `VirtualHal` for hosts.
