# Rendering and browser engine notes (v2.1)

## 1. Why v1 looked soft, and what changed

| Bottleneck | v1 | v2.1 |
|---|---|---|
| App surfaces | rendered at a *logical* size, then up-scaled to the display (bilinear blur) | apps render at **physical resolution**: `Surface::k` is the logical-to-pixel scale applied inside every primitive (`fill_rect`, `rrect`, `text`, `blit_scaled`, ...) so shapes and text are rasterised once, at final size |
| Text | 5x8 bitmap font scaled up | **Kite Sans**, a vector stroke font; each glyph is a set of capsules/arcs rasterised with an exact distance-field coverage at any size and DPI |
| Icons | bitmap | vector paths drawn on the same pixel grid (`icons.rs`, 60+ icons) |
| Display model | fixed 720x720 Passport frame | whatever the host reports: size, **density** (`kite_set_density`), **safe-area insets** (`kite_set_insets`: cutout, status/gesture bars) and a user display-size scale (60-200 %) |
| Animation | redraw on every tick | redraw only when dirty; gestures are velocity-tracked springs with cancellation; the host presents finished frames (KiteRunner draws them onto a `SurfaceView`) |

There is no GPU path: everything is CPU-rasterised in Rust and presented by the HAL. "GPU-composited" transforms (translate/opacity of a finished layer) are done by blitting cached layers, which is what keeps the shell at display rate; a GPU HAL is future work.

## 2. How the browser plugs into the shell

```
Browser app (KiteScript, apps/browser/main.ks)
   |  kite.web.create/navigate/back/forward/reload/stop/info/takeDownloads/permRequests/answerPerm
   v
runtime.rs  (Slot per tab: history, jobs, downloads, permission queue)
   |  http via the OS network stack or the KiteRunner host (HTTPS)   |  /data/browser/{cookies,permissions}.json, sites/<origin>.json
   v
web::Page   (parse -> CSS cascade -> layout -> paint, JS on the KiteScript interpreter)
   |  paints into the app surface through the `web` UI node
```
Each tab is one `Page`. The app owns tabs, history, bookmarks and the download list (`/data/browser/*.json`); the runtime owns cookies, per-origin storage and permissions so that every page, not only the Browser app, is isolated the same way.

## 3. Supported subset (exact)

**HTML**: document structure, headings, paragraphs, lists, tables (lite), links, images (PNG, BMP, baseline JPEG), forms (GET/POST) with text/checkbox/radio/submit/textarea/select/button, `label`, `pre`, `hr`, semantic containers (`header/nav/main/section/article/footer` lay out as blocks).

**CSS**: type/class/id/attribute/descendant/child selectors, `:root`, `:first-child`, `:last-child`, specificity and `!important`; **custom properties** with `var(--x, fallback)` (inherited, usable in any declaration, nested); colours (hex, rgb(a), names); font size/weight/style, text-align, line-height; margin/padding/border/radius/background; width/height/max-width/min-height; `display: block | inline | inline-block | flex | grid | none`; flexbox (direction, `flex-wrap`, gap, grow, justify, align-items); **grid** (`grid-template-columns` with px, %, fr, auto, `repeat(n, ...)`, `repeat(auto-fit|auto-fill, minmax(min, 1fr))`, `gap`/`row-gap`/`column-gap`, `grid-column: span n` and `1 / -1`); opacity, visibility, `white-space`.

**JavaScript** (KiteScript, ES2015-ES2020 subset): `let/const`, closures, arrow functions, template strings, spread, optional chaining, `??`, `for-of/for-in`, `try/catch/finally`, **Promises** (`then/catch/finally`, `Promise.all/allSettled/race/any/resolve/reject`), a microtask queue, **`async`/`await`** (functions, arrows, methods; `await` works inside blocks, loops and try/catch, but not inside `switch` case bodies), `fetch()`, `queueMicrotask`, `setTimeout/setInterval`, JSON, Math, `encodeURIComponent` family, `URLSearchParams`.
Not supported: ES modules (`import`/`export`), classes, destructuring, generators, regex literals, `Date` instance methods, Proxy.

**Web APIs**: DOM-lite (`getElementById`, `querySelector(All)`, `createElement`, `appendChild`, `textContent/innerHTML/value`, classList, dataset, style, events), `location` (`href/search/hash/origin`), **`localStorage`** (persisted per origin, 5 MB quota), **`sessionStorage`** (per tab, cleared when the origin changes), **cookies** (`Set-Cookie`, `document.cookie`; one jar keyed by host), `fetch` with CORS (cross-origin responses need `Access-Control-Allow-Origin`), `Notification`, `navigator.geolocation`, `navigator.mediaDevices.getUserMedia` (these three raise the permission prompt; there is no GPS, camera or microphone to return data from, so they report "unavailable" after the prompt).
Not supported: IndexedDB, WebGL, `<canvas>`, `<video>`/`<audio>` elements (use the Media and Music apps; downloaded files open there), WebSockets, service workers, iframes.

**Network**: HTTP/1.1 (redirects, chunked). HTTPS works when KiteOS runs in KiteRunner (the host phone performs the request); the bare-metal kernel has no TLS.

## 4. Browser app features

Tabs (max 8) and tab switcher, address/search bar with bookmark and history suggestions, back/forward/reload/stop, bookmarks, history (300 entries), downloads, per-site panel (cookies, storage size, saved permissions, "clear site data"), permission prompts with "remember my choice", offline and error pages with "Try again".
Responses the engine cannot display (non-text, or `Content-Disposition: attachment`) are saved to `/home/Downloads/<name>` (numbered if the name exists), logged in the Downloads list and shown in Files > Downloads. Tapping a download opens it in Gallery, Music, Installer (`.kapp`) or Files.
Settings > Browser data clears history, cookies, site data and permissions (bookmarks are kept).

## Host-assisted HTTP(S) wire format (KiteRunner)
The OS never speaks TLS itself. Plain GETs without headers are handed to the host as the bare URL; everything else is wrapped:

    KREQ\nMETHOD\nURL\nHeader: value\n...\n\nbody

The host (KiteRunner `Engine.fetch`) performs the request, follows redirects, and answers with:

    KRES\nstatus\nfinal-url\nContent-Type: ...\nSet-Cookie: ...\n\nbody

If a host replies with a bare body (older runners) the OS falls back to status 200 and a guessed content type.
