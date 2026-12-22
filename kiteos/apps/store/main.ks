// Store: storefront UI over a pluggable catalog adapter.
//
// Adapter contract (schema 1) — a catalog is JSON:
//   { schema:1, name, featured:[id], categories:[{id,name,icon}],
//     apps:[{ id, name, version, category, summary, description, icon, color, permissions:[...], package }] }
// `package` is "@pkg/<id>.kapp" (shipped inside the ROM), an absolute http(s) URL, or a path relative to the catalog URL.
// Pointing Settings -> Store -> Catalog URL at any server that returns this JSON turns this into a live store.
var source = '';          // '' = built-in sample feed, otherwise a URL
var catalog = null;
var loadError = '';
var loading = false;
var tab = 'featured';     // featured | categories | updates | detail
var cat = '';
var query = '';
var detail = null;
var busy = null;          // {id, text, pct}
var searching = false;

var Adapters = {
  local: {
    label: 'Built-in sample feed',
    load: function (done) {
      var t = kite.fs.read('/store/catalog.json');
      if (!t) return done(null, 'Sample catalog is missing from this ROM');
      try { done(JSON.parse(t), ''); } catch (e) { done(null, 'Catalog is not valid JSON'); }
    },
    fetchPackage: function (app, done) {
      var p = app.package.indexOf('@pkg/') == 0 ? '/store/pkg/' + app.package.substring(5) : app.package;
      done(p, '');
    }
  },
  http: {
    label: 'Remote catalog',
    load: function (done) {
      kite.http.get(source, function (r) {
        if (r.ok && r.text) {
          try { var c = JSON.parse(r.text); kite.storage.set('catalog_cache', r.text); return done(c, ''); } catch (e) { return done(null, 'The server did not return a valid catalog'); }
        }
        var cached = kite.storage.get('catalog_cache');
        if (cached) { try { return done(JSON.parse(cached), 'offline'); } catch (e) {} }
        done(null, r.error ? 'Cannot reach the store: ' + r.error : 'The store server answered ' + r.status);
      });
    },
    fetchPackage: function (app, done) {
      var u = app.package;
      if (u.indexOf('http') != 0) u = source.substring(0, source.lastIndexOf('/') + 1) + u;
      var dst = '/home/Downloads/' + app.id + '-' + app.version + '.kapp';
      kite.http.request({ url: u, save: dst }, function (r) { done(r.ok && r.saved ? dst : null, r.ok ? (r.saved ? '' : 'Could not save the download') : (r.error || 'Download failed (' + r.status + ')')); });
    }
  }
};
function adapter() { return source ? Adapters.http : Adapters.local; }

function onStart() { kite.fs.mkdir('/home/Downloads'); reload(); }
function onResume() { var s = kite.system.get('store_catalog', ''); if (s != source) reload(); else kite.invalidate(); }
function reload() {
  source = kite.system.get('store_catalog', '');
  loading = true; loadError = ''; kite.invalidate();
  adapter().load(function (c, err) { loading = false; catalog = c; loadError = err; kite.invalidate(); });
}
function installed() { var m = {}, a = kite.system.apps(); for (var i = 0; i < a.length; i++) m[a[i].id] = a[i]; return m; }
function vcmp(a, b) { var x = a.split('.'), y = b.split('.'); for (var i = 0; i < Math.max(x.length, y.length); i++) { var p = parseInt(x[i] || '0'), q = parseInt(y[i] || '0'); if (p != q) return p < q ? -1 : 1; } return 0; }
function byId(id) { if (!catalog) return null; for (var i = 0; i < catalog.apps.length; i++) if (catalog.apps[i].id == id) return catalog.apps[i]; return null; }
function stateOf(a) {
  var m = installed()[a.id];
  if (!m) return 'get';
  if (m.system) return 'builtin';
  return vcmp(m.version, a.version) < 0 ? 'update' : 'open';
}

function install(a) {
  if (busy) return;
  busy = { id: a.id, text: 'Downloading…' }; kite.invalidate();
  adapter().fetchPackage(a, function (path, err) {
    if (!path) { busy = null; kite.toast(err || 'Download failed'); kite.invalidate(); return; }
    busy.text = 'Checking package…'; kite.invalidate();
    var info = kite.pkg.inspect(path);
    if (!info.ok) { busy = null; kite.toast(info.error); kite.invalidate(); return; }
    // the package must not ask for more than the store listing promised
    var promised = a.permissions || [], extra = [];
    for (var i = 0; i < info.permissions.length; i++) if (promised.indexOf(info.permissions[i].name) < 0) extra.push(info.permissions[i].name);
    if (info.id != a.id || extra.length) { busy = null; kite.toast('Package does not match its listing — review it in Installer'); kite.launch('installer', { path: path }); kite.invalidate(); return; }
    busy.text = 'Installing…'; kite.invalidate();
    var r = kite.pkg.install(path);
    busy = null;
    kite.toast(r.ok ? (r.updated ? 'Updated ' : 'Installed ') + a.name : r.error);
    kite.invalidate();
  });
}

function onBack() {
  if (busy) return true;
  if (tab == 'detail') { tab = detailFrom; detail = null; kite.invalidate(); return true; }
  if (searching || query) { searching = false; query = ''; kite.invalidate(); return true; }
  if (tab == 'categories' && cat) { cat = ''; kite.invalidate(); return true; }
  return false;
}
var detailFrom = 'featured';
function openDetail(a) { detailFrom = tab == 'detail' ? detailFrom : tab; detail = a; tab = 'detail'; kite.invalidate(); }

function badge(a, big) {
  var s = big ? 72 : 46;
  return { type: 'stack', w: s, h: s, children: [{ type: 'card', shadow: big, radius: s * 0.3, padding: 0, w: s, h: s, bg: a.color || '#FF7A59', children: [] }, { type: 'icon', name: a.icon || 'bag', size: s * 0.52, color: 'white' }] };
}
function actionBtn(a) {
  var st = stateOf(a);
  if (busy && busy.id == a.id) return { type: 'button', disabled: true, text: busy.text };
  if (st == 'get') return { type: 'button', variant: 'primary', text: 'Get', onTap: function () { install(a); } };
  if (st == 'update') return { type: 'button', variant: 'primary', text: 'Update', onTap: function () { install(a); } };
  if (st == 'builtin') return { type: 'text', text: 'Built-in', size: 11, color: 'subtext' };
  return { type: 'button', text: 'Open', onTap: function () { kite.launch(a.id); } };
}
function appRow(a) {
  return { type: 'row', gap: 12, align: 'center', padding: [8, 4, 8, 4], onTap: function () { openDetail(a); }, children: [
    badge(a, false),
    { type: 'column', flex: 1, gap: 1, children: [{ type: 'text', text: a.name, size: 14 }, { type: 'text', text: a.summary || '', size: 11, color: 'subtext' }, { type: 'text', text: 'v' + a.version, size: 10, color: 'subtext' }] },
    actionBtn(a)
  ] };
}

function matches(a) {
  var q = query.toLowerCase();
  return !q || a.name.toLowerCase().indexOf(q) >= 0 || (a.summary || '').toLowerCase().indexOf(q) >= 0 || (a.category || '').toLowerCase().indexOf(q) >= 0;
}

function tabsBar() {
  var ups = updates().length;
  var t = [['featured', 'Featured'], ['categories', 'Categories'], ['updates', ups ? 'Updates (' + ups + ')' : 'Updates']], b = [];
  for (var i = 0; i < t.length; i++) (function (x) { b.push({ type: 'button', variant: tab == x[0] ? 'primary' : 'normal', text: x[1], flex: 1, onTap: function () { tab = x[0]; cat = ''; query = ''; searching = false; kite.invalidate(); } }); })(t[i]);
  return { type: 'row', gap: 6, padding: [2, 12, 6, 12], children: b };
}
function updates() { var o = []; if (!catalog) return o; for (var i = 0; i < catalog.apps.length; i++) if (stateOf(catalog.apps[i]) == 'update') o.push(catalog.apps[i]); return o; }

function header() {
  return { type: 'row', align: 'center', gap: 8, padding: [10, 12, 6, 12], children: [
    { type: 'icon', name: 'bag', size: 22, color: 'accent' },
    { type: 'column', flex: 1, children: [{ type: 'text', text: 'Store', size: 22, bold: true }, { type: 'text', text: catalog ? catalog.name + (loadError == 'offline' ? ' (offline copy)' : '') : adapter().label, size: 10, color: 'subtext' }] },
    { type: 'button', variant: 'ghost', text: 'Refresh', onTap: reload }
  ] };
}
function searchBox() {
  return { type: 'row', padding: [0, 12, 6, 12], children: [{ type: 'input', id: 'q', flex: 1, value: query, placeholder: 'Search apps', onChange: function (v) { query = v; kite.invalidate(); } }] };
}

function list() {
  var rows = [], src = catalog.apps;
  if (query) { for (var i = 0; i < src.length; i++) if (matches(src[i])) rows.push(appRow(src[i])); if (!rows.length) rows.push({ type: 'text', text: 'No apps match "' + query + '"', color: 'subtext', padding: 16 }); return rows; }
  if (tab == 'featured') {
    var f = catalog.featured || [];
    rows.push({ type: 'text', text: 'Featured', size: 11, color: 'subtext' });
    for (var j = 0; j < f.length; j++) { var a = byId(f[j]); if (a) rows.push(appRow(a)); }
    rows.push({ type: 'text', text: 'All apps', size: 11, color: 'subtext' });
    for (var k = 0; k < src.length; k++) rows.push(appRow(src[k]));
  } else if (tab == 'categories') {
    if (!cat) {
      var cs = catalog.categories || [];
      for (var c = 0; c < cs.length; c++) (function (x) {
        var n = 0; for (var q = 0; q < src.length; q++) if (src[q].category == x.id) n++;
        rows.push({ type: 'row', gap: 12, align: 'center', padding: 10, radius: 14, bg: 'raised', onTap: function () { cat = x.id; kite.invalidate(); }, children: [{ type: 'icon', name: x.icon || 'grid', size: 22, color: 'accent' }, { type: 'text', text: x.name, size: 15, flex: 1 }, { type: 'text', text: n + ' apps', size: 11, color: 'subtext' }, { type: 'icon', name: 'chev_right', size: 14, color: 'subtext' }] });
      })(cs[c]);
    } else {
      for (var m = 0; m < src.length; m++) if (src[m].category == cat) rows.push(appRow(src[m]));
    }
  } else {
    var u = updates();
    if (!u.length) rows.push({ type: 'column', align: 'center', gap: 6, padding: 30, children: [{ type: 'icon', name: 'check', size: 40, color: 'ok' }, { type: 'text', text: 'Everything is up to date', color: 'subtext' }] });
    for (var n2 = 0; n2 < u.length; n2++) rows.push(appRow(u[n2]));
  }
  return rows;
}

function detailView() {
  var a = detail, m = installed()[a.id], perms = [], pl = a.permissions || [];
  var labels = { net: 'Use the network', web: 'Show web pages', fs: 'Read and write your files', audio: 'Play sound', media: 'Access photos, music and video', settings: 'Change system settings', power: 'Lock, restart and power off', background: 'Keep running in the background', install: 'Install and remove apps' };
  for (var i = 0; i < pl.length; i++) perms.push({ type: 'row', gap: 8, align: 'center', children: [{ type: 'icon', name: 'shield', size: 15, color: 'accent' }, { type: 'text', text: labels[pl[i]] || pl[i], size: 12, flex: 1 }] });
  if (!perms.length) perms.push({ type: 'text', text: 'No special permissions', size: 12, color: 'subtext' });
  var st = stateOf(a);
  var kids = [
    { type: 'row', gap: 14, align: 'center', children: [badge(a, true), { type: 'column', flex: 1, gap: 4, children: [{ type: 'text', text: a.name, size: 20, bold: true }, { type: 'text', text: a.summary || '', size: 12, color: 'subtext' }, { type: 'row', children: [actionBtn(a)] }] }] },
    { type: 'row', gap: 16, children: [{ type: 'column', gap: 0, children: [{ type: 'text', text: 'Version', size: 10, color: 'subtext' }, { type: 'text', text: a.version, size: 13 }] }, { type: 'column', gap: 0, children: [{ type: 'text', text: 'Installed', size: 10, color: 'subtext' }, { type: 'text', text: m ? m.version : 'No', size: 13 }] }, { type: 'column', gap: 0, children: [{ type: 'text', text: 'Category', size: 10, color: 'subtext' }, { type: 'text', text: a.category || '-', size: 13 }] }] },
    { type: 'text', text: a.description || '', size: 13 },
    { type: 'card', padding: 12, gap: 8, children: [{ type: 'text', text: 'Permissions', size: 11, color: 'subtext' }].concat(perms) }
  ];
  if (st == 'open' || st == 'update') kids.push({ type: 'button', text: 'Uninstall', onTap: function () { var r = kite.pkg.uninstall(a.id, true); kite.toast(r.ok ? 'Uninstalled ' + a.name : r.error); kite.invalidate(); } });
  return { type: 'column', children: [
    { type: 'row', align: 'center', padding: [10, 12, 6, 12], children: [{ type: 'button', variant: 'ghost', text: '<', onTap: onBack }, { type: 'text', text: 'Details', size: 18, bold: true, flex: 1 }] },
    { type: 'scroll', flex: 1, padding: [6, 12, 12, 12], gap: 12, children: kids }
  ] };
}

function render() {
  if (loading && !catalog) return { type: 'column', children: [header(), { type: 'column', flex: 1, align: 'center', justify: 'center', gap: 8, children: [{ type: 'progress', value: 0.4, h: 6, w: 160 }, { type: 'text', text: 'Loading catalog…', color: 'subtext' }] }] };
  if (!catalog) return { type: 'column', children: [header(), { type: 'column', flex: 1, align: 'center', justify: 'center', gap: 10, padding: 24, children: [
    { type: 'icon', name: 'wifi', size: 44, color: 'subtext' },
    { type: 'text', text: 'Store unavailable', size: 18, bold: true },
    { type: 'text', text: loadError, size: 12, color: 'subtext', textAlign: 'center' },
    { type: 'row', gap: 8, children: [{ type: 'button', variant: 'primary', text: 'Try again', onTap: reload }, source ? { type: 'button', text: 'Use sample feed', onTap: function () { kite.system.set('store_catalog', ''); reload(); } } : { type: 'spacer', w: 0 }] }
  ] }] };
  if (tab == 'detail' && detail) return detailView();
  return { type: 'column', children: [header(), searchBox(), tabsBar(), { type: 'scroll', id: 'store-' + tab + cat, flex: 1, padding: [4, 12, 12, 12], gap: 4, children: list() }] };
}
