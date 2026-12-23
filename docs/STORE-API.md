# App Store catalog adapter (schema 1)

The Store app talks to a *catalog adapter*. Two ship in the ROM (`apps/store/main.ks`):

* `Adapters.local` reads `/store/catalog.json` from the ROM (the "Sample feed"; packages in `/store/pkg/*.kapp`).
* `Adapters.http` fetches any URL returning the same JSON. Set it in Settings > Store (setting `store_catalog`).

## Catalog JSON

```json
{
  "schema": 1,
  "name": "My feed",
  "updated": "2026-12-22",
  "featured": ["notes"],
  "categories": [{ "id": "tools", "name": "Tools", "icon": "gear" }],
  "apps": [{
    "id": "notes", "name": "Notes", "version": "1.0.0", "category": "tools",
    "summary": "One line.", "description": "Longer text.",
    "icon": "edit", "color": "#F2A33A",
    "permissions": [],
    "package": "@pkg/notes.kapp"
  }]
}
```
`package` is `@pkg/<id>.kapp` (inside the ROM), an absolute `http(s)` URL, or a URL relative to the catalog.
`permissions` must match the package manifest: the Store refuses to install when the downloaded package asks for more than the listing promised.

## Package (`.kapp`)

A ZIP (stored or deflate) with `manifest.json`, the entry script and assets, optionally inside one wrapping folder. Limits: 300 files, 8 MiB.
Manifest: `id`, `name`, `version`, `entry`, `icon`, `color`, `description`, `permissions` (any of `net web fs audio media settings power background install`). Built-in ids are reserved.
Install is transactional (`/data/.apps/<id>`), downgrades are refused unless allowed, uninstall can keep or remove app data.

## Plugging in a server

Serve the JSON (and the `.kapp` files) over HTTP(S) with CORS not required (the Store uses the OS network stack, not page `fetch`), then enter the URL in Settings > Store. To replace the transport entirely, add an adapter object with `load(cb)` and `fetchPackage(app, cb)` next to `Adapters.local` / `Adapters.http` in `apps/store/main.ks`.
