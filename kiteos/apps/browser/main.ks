// Browser v2: tabs, address/search bar, back/forward/reload, history, bookmarks, downloads (-> Files),
// permission prompts, site data controls. Pages are rendered by the OS web engine (kite.web.*).
var DIR = '/data/browser';
var HOME = 'kite:///apps/browser/home.html';
var MAX_TABS = 8;
var SEARCH = 'https://html.duckduckgo.com/html/?q=%s';

var tabs = [];          // {page, title, url, last}
var cur = 0;
var screen = 'web';     // web | tabs | bookmarks | history | downloads | site
var addr = '';
var editing = false;
var menu = false;
var bookmarks = [];
var history = [];
var downloads = [];
var prompt = null;      // active permission prompt {page, id, origin, name}
var remember = true;
var dlg = null;         // {type, ...}

// ------------------------------------------------------------------ persistence
function readJson(name, dflt) {
  var s = kite.fs.stat(DIR + '/' + name);
  if (!s.exists) return dflt;
  try { return JSON.parse(kite.fs.read(DIR + '/' + name)); } catch (e) { return dflt; }
}
function writeJson(name, v) { kite.fs.mkdir(DIR); kite.fs.write(DIR + '/' + name, JSON.stringify(v)); }
function saveBookmarks() { writeJson('bookmarks.json', bookmarks); }
function saveHistory() { writeJson('history.json', history); }
function saveDownloads() { writeJson('downloads.json', downloads); }

function onStart(args) {
  kite.fs.mkdir(DIR);
  bookmarks = readJson('bookmarks.json', null);
  if (bookmarks == null) {
    bookmarks = kite.storage.get('bookmarks', []);   // v1 bookmarks
    saveBookmarks();
  }
  history = readJson('history.json', []);
  downloads = readJson('downloads.json', []);
  var first = (args && args.url) ? args.url : kite.storage.get('last', HOME);
  newTab(first, true);
  if (args && args.focus == 'address') { addr = ''; editing = true; }
}
function onNewArgs(args) { if (args && args.focus == 'address') { addr = ''; editing = true; screen = 'web'; kite.invalidate(); } if (args && args.url) { newTab(args.url, false); screen = 'web'; kite.invalidate(); } }
function onDestroy() { for (var i = 0; i < tabs.length; i++) kite.web.destroy(tabs[i].page); }

// ------------------------------------------------------------------ tabs
function tab() { return tabs[cur]; }
function newTab(url, force) {
  if (tabs.length >= MAX_TABS) { kite.toast('Close a tab first (max ' + MAX_TABS + ')'); return; }
  var p = kite.web.create();
  tabs.push({ page: p, title: '', url: '', last: '' });
  cur = tabs.length - 1;
  navigateTo(url || HOME);
  screen = 'web';
  kite.invalidate();
}
function closeTab(i) {
  kite.web.destroy(tabs[i].page);
  tabs.splice(i, 1);
  if (tabs.length == 0) { newTab(HOME, true); return; }
  if (cur >= tabs.length) cur = tabs.length - 1;
  else if (i < cur) cur--;
  syncAddr();
  kite.invalidate();
}
function switchTab(i) { cur = i; screen = 'web'; editing = false; syncAddr(); kite.invalidate(); }
function syncAddr() { var t = tab(); addr = t && t.url != 'about:blank' && t.url != HOME ? t.url : ''; }

// ------------------------------------------------------------------ navigation
function searchUrl(q) {
  var tpl = kite.system.get('browser_search', SEARCH);
  if (!tpl || tpl.indexOf('%s') < 0 || tpl.indexOf('apps/browser/search.html') >= 0) tpl = SEARCH;   // old stub default
  return tpl.replace('%s', encodeURIComponent(q));
}
function looksLikeUrl(t) {
  if (t.indexOf(' ') >= 0) return false;
  if (t.indexOf('://') > 0 || t.indexOf('about:') == 0 || t.indexOf('data:') == 0) return true;
  if (t.indexOf('/') == 0) return true;
  if (t.indexOf('localhost') == 0) return true;
  var dot = t.indexOf('.');
  return dot > 0 && dot < t.length - 1;
}
function navigateTo(text) {
  var t = text.trim();
  if (t == '') return;
  var url = looksLikeUrl(t) ? t : searchUrl(t);
  kite.web.navigate(tab().page, url);
}
function go(text) {
  editing = false;
  navigateTo(text);
  kite.invalidate();
}
function openUrl(u) { screen = 'web'; menu = false; navigateTo(u); kite.invalidate(); }

function onBack() {
  if (dlg) { dlg = null; kite.invalidate(); return true; }
  if (prompt) { answer(false, false); return true; }
  if (menu) { menu = false; kite.invalidate(); return true; }
  if (screen != 'web') { screen = 'web'; kite.invalidate(); return true; }
  if (editing) { editing = false; syncAddr(); kite.invalidate(); return true; }
  var i = kite.web.info(tab().page);
  if (i && i.canBack) { kite.web.back(tab().page); return true; }
  if (tabs.length > 1) { closeTab(cur); return true; }
  return false;
}

// ------------------------------------------------------------------ bookkeeping
function isMarked(u) { for (var i = 0; i < bookmarks.length; i++) if (bookmarks[i].url == u) return i; return -1; }
function toggleMark() {
  var i = kite.web.info(tab().page);
  if (!i || i.url == 'about:blank') return;
  var k = isMarked(i.url);
  if (k >= 0) bookmarks.splice(k, 1); else bookmarks.unshift({ url: i.url, title: i.title || i.url });
  saveBookmarks();
  kite.toast(k >= 0 ? 'Bookmark removed' : 'Bookmarked');
  kite.invalidate();
}
function recordHistory(url, title) {
  if (url.indexOf('about:') == 0 || url.indexOf('kite:///apps/browser/') == 0 && title == '') return;
  if (history.length && history[0].url == url) { if (title) history[0].title = title; }
  else history.unshift({ url: url, title: title || url, t: kite.unix() });
  if (history.length > 300) history.length = 300;
  saveHistory();
}
function ext(n) { var i = n.lastIndexOf('.'); return i < 0 ? '' : n.substring(i + 1).toLowerCase(); }
function fmtSize(n) {
  if (n < 1024) return n + ' B';
  if (n < 1048576) return (n / 1024).toFixed(1) + ' KB';
  return (n / 1048576).toFixed(1) + ' MB';
}
function openDownload(d) {
  var e = ext(d.name);
  if (e == 'jpg' || e == 'jpeg' || e == 'png' || e == 'bmp') kite.launch('gallery', { open: d.path });
  else if (e == 'wav') kite.launch('music', { play: d.path });
  else if (e == 'kapp') kite.launch('installer', { path: d.path });
  else if (e == 'html' || e == 'htm') openUrl('file://' + d.path);
  else kite.launch('files', { path: d.path });
}

var lastTitleRec = '';
function onTick(dt) {
  for (var k = 0; k < tabs.length; k++) {
    var t = tabs[k], i = kite.web.info(t.page);
    if (!i) continue;
    var ds = i.downloads ? kite.web.takeDownloads(t.page) : [];
    for (var d = 0; d < ds.length; d++) { downloads.unshift({ name: ds[d].name, path: ds[d].path, size: ds[d].size, url: ds[d].url, t: kite.unix() }); }
    if (ds.length) { if (downloads.length > 100) downloads.length = 100; saveDownloads(); kite.invalidate(); }
    if (i.url != t.url || i.title != t.title) {
      var urlChanged = i.url != t.url;
      t.url = i.url; t.title = i.title;
      if (k == cur && !editing) addr = (i.url == 'about:blank' || i.url == HOME) ? '' : i.url;
      if (i.url.indexOf('http') == 0 || i.url.indexOf('kite') == 0) { if (k == cur) kite.storage.set('last', i.url); }
      if (!i.loading) recordHistory(i.url, i.title);
      kite.invalidate();
    }
    if (i.loading != t.loading) { t.loading = i.loading; if (!i.loading) recordHistory(i.url, i.title); kite.invalidate(); }
    if (i.loading && k == cur) kite.invalidate();
  }
  if (!prompt) {
    var t0 = tabs[cur], pr = t0 ? kite.web.permRequests(t0.page) : [];
    if (pr.length) { prompt = { page: t0.page, id: pr[0].id, origin: pr[0].origin, name: pr[0].name }; remember = true; kite.invalidate(); }
  }
}
function answer(ok, rem) {
  if (!prompt) return;
  kite.web.answerPerm(prompt.page, prompt.id, ok, rem);
  prompt = null;
  kite.invalidate();
}
function permText(n) {
  return n == 'geolocation' ? 'know your location' : n == 'notifications' ? 'show notifications' : n == 'camera' ? 'use your camera' : n == 'microphone' ? 'use your microphone' : 'use ' + n;
}
function permIcon(n) { return n == 'geolocation' ? 'pin' : n == 'notifications' ? 'bell' : n == 'camera' ? 'camera' : 'volume'; }

// ------------------------------------------------------------------ site data
function siteInfo() {
  var i = kite.web.info(tab().page);
  var origin = i ? i.origin : '';
  var perms = readJson('permissions.json', {});
  var cookies = readJson('cookies.json', {});
  var host = origin.indexOf('://') > 0 ? origin.split('://')[1].split(':')[0] : '';
  var ck = cookies[host] ? Object.keys(cookies[host]).length : 0;
  var safe = origin.split('://').join('_').split(':').join('_').split('/').join('_');
  var sp = DIR + '/sites/' + safe + '.json';
  var st = kite.fs.stat(sp);
  return { origin: origin, url: i ? i.url : '', perms: perms[origin] || {}, cookies: ck, storage: st.exists ? st.size : 0, host: host, file: sp };
}
function clearSite(s) {
  if (s.file) kite.fs.remove(s.file);
  if (s.host) { var c = readJson('cookies.json', {}); delete c[s.host]; writeJson('cookies.json', c); }
  var p = readJson('permissions.json', {}); delete p[s.origin]; writeJson('permissions.json', p);
  kite.toast('Site data cleared');
  kite.web.reload(tab().page);
}

// ------------------------------------------------------------------ UI pieces
function ib(icon, onTap, on, disabled, badge) {
  var kids = [{ type: 'icon', name: icon, size: 22, color: disabled ? 'subtext' : on ? 'accent' : 'text' }];
  if (badge != null) kids = [{ type: 'text', text: '' + badge, size: 12, bold: true, color: 'text' }];
  return { type: 'column', w: 48, h: 44, align: 'center', justify: 'center', radius: 6, onTap: disabled ? null : onTap, children: kids };
}
function pageHead(title, right) {
  var kids = [
    ib('back', function () { screen = 'web'; kite.invalidate(); }),
    { type: 'text', text: title, size: 18, bold: true, flex: 1 }
  ];
  if (right) kids.push(right);
  return { type: 'row', align: 'center', gap: 4, padding: [8, 8, 4, 8], children: kids };
}
function empty(msg) { return { type: 'column', flex: 1, align: 'center', justify: 'center', padding: 24, children: [{ type: 'text', text: msg, size: 13, color: 'subtext' }] }; }
function rowItem(icon, color, title, sub, onTap, onDel) {
  var kids = [
    { type: 'icon', name: icon, size: 20, color: color },
    { type: 'column', flex: 1, gap: 1, children: [
      { type: 'text', text: title, size: 14 }, { type: 'text', text: sub, size: 10, color: 'subtext' }] }
  ];
  if (onDel) kids.push(ib('close', onDel));
  return { type: 'row', gap: 10, align: 'center', padding: [6, 10, 6, 14], radius: 12, onTap: onTap, children: kids };
}
function clip(s, n) { return s.length > n ? s.substring(0, n - 1) + '…' : s; }

function topBar() {
  var t = tab(), i = kite.web.info(t.page) || { loading: false, url: '' };
  var secure = i.url.indexOf('kite:') == 0 || i.url.indexOf('file:') == 0;
  return { type: 'row', gap: 4, align: 'center', padding: [8, 10, 8, 10], bg: kite.theme.title0, children: [
    { type: 'icon', name: secure ? 'shield' : 'globe', size: 18, color: 'white' },
    { type: 'input', id: 'addr', flex: 1, value: addr, placeholder: 'Search or enter address',
      onChange: function (v) { addr = v; editing = true; kite.invalidate(); }, onSubmit: function (v) { go(v); } },
    ib(i.loading ? 'close' : 'refresh', function () { if (i.loading) kite.web.stop(t.page); else kite.web.reload(t.page); })
  ] };
}
function bottomBar() {
  var t = tab(), i = kite.web.info(t.page) || { canBack: false, canForward: false, url: '' };
  var marked = isMarked(i.url) >= 0;
  return { type: 'row', align: 'center', justify: 'between', padding: [2, 6, 2, 6], bg: kite.theme.bar, children: [
    ib('back', function () { kite.web.back(t.page); }, false, !i.canBack),
    ib('forward', function () { kite.web.forward(t.page); }, false, !i.canForward),
    ib(marked ? 'star' : 'bookmark', toggleMark, marked),
    ib('tabs', function () { screen = 'tabs'; kite.invalidate(); }, false, false, tabs.length),
    ib('more', function () { menu = true; kite.invalidate(); })
  ] };
}

function webScreen() {
  var kids = [topBar()];
  var i = kite.web.info(tab().page) || { loading: false };
  kids.push({ type: 'progress', value: i.loading ? 0.6 : 0, h: 3 });
  kids.push({ type: 'web', page: tab().page, flex: 1, radius: 0 });
  kids.push(bottomBar());
  if (editing && addr.trim() != '') {
    // suggestions from bookmarks and history
    var q = addr.toLowerCase(), rows = [], seen = {};
    var pool = bookmarks.map(function (b) { return { url: b.url, title: b.title, bm: true }; }).concat(history);
    for (var k = 0; k < pool.length && rows.length < 5; k++) {
      var p = pool[k];
      if (seen[p.url]) continue;
      if (p.url.toLowerCase().indexOf(q) >= 0 || (p.title || '').toLowerCase().indexOf(q) >= 0) {
        seen[p.url] = true;
        rows.push((function (pp) { return rowItem(pp.bm ? 'star' : 'clock', pp.bm ? 'accent' : 'subtext', clip(pp.title || pp.url, 34), clip(pp.url, 46), function () { go(pp.url); }); })(p));
      }
    }
    rows.push(rowItem('search', 'accent', 'Search for "' + clip(addr, 28) + '"', looksLikeUrl(addr) ? 'Go to address' : 'Search', function () { go(addr); }));
    return { type: 'stack', children: [{ type: 'column', children: kids }, { type: 'column', children: [{ type: 'spacer', h: 54 }, { type: 'card', padding: 4, children: rows }] }] };
  }
  return { type: 'column', children: kids };
}

function tabsScreen() {
  var cards = [];
  for (var i = 0; i < tabs.length; i++) {
    (function (n) {
      var t = tabs[n], on = n == cur;
      cards.push({ type: 'card', padding: 10, gap: 4, bg: on ? 'raised' : 'surface', onTap: function () { switchTab(n); }, children: [
        { type: 'row', align: 'center', gap: 6, children: [
          { type: 'icon', name: t.url.indexOf('kite:') == 0 ? 'kite' : 'globe', size: 16, color: on ? 'accent' : 'subtext' },
          { type: 'text', text: clip(t.title || 'New tab', 26), size: 14, bold: on, flex: 1 },
          ib('close', function () { closeTab(n); }) ] },
        { type: 'text', text: clip(t.url == 'about:blank' ? 'Blank page' : t.url, 40), size: 10, color: 'subtext' }
      ] });
    })(i);
  }
  return { type: 'column', children: [
    pageHead(tabs.length + (tabs.length == 1 ? ' tab' : ' tabs'), ib('plus', function () { newTab(HOME, true); })),
    { type: 'scroll', flex: 1, gap: 8, padding: [4, 12, 12, 12], children: cards }
  ] };
}
function bookmarksScreen() {
  var rows = bookmarks.map(function (b, n) {
    return rowItem('star', 'accent', clip(b.title || b.url, 36), clip(b.url, 46), function () { openUrl(b.url); }, function () { bookmarks.splice(n, 1); saveBookmarks(); kite.invalidate(); });
  });
  return { type: 'column', children: [pageHead('Bookmarks'), rows.length ? { type: 'scroll', flex: 1, gap: 2, padding: [4, 8], children: rows } : empty('No bookmarks yet. Tap the bookmark icon on a page.')] };
}
function dateOf(t) { var d = Math.floor((kite.unix() - t) / 86400); return d <= 0 ? 'Today' : d == 1 ? 'Yesterday' : d + ' days ago'; }
function historyScreen() {
  var rows = history.map(function (h, n) {
    return rowItem('clock', 'subtext', clip(h.title || h.url, 36), dateOf(h.t) + ' · ' + clip(h.url, 38), function () { openUrl(h.url); }, function () { history.splice(n, 1); saveHistory(); kite.invalidate(); });
  });
  var clear = ib('trash', function () { dlg = { type: 'clearhistory' }; kite.invalidate(); });
  return { type: 'column', children: [pageHead('History', rows.length ? clear : null), rows.length ? { type: 'scroll', flex: 1, gap: 2, padding: [4, 8], children: rows } : empty('Nothing here yet.')] };
}
function downloadsScreen() {
  var rows = downloads.map(function (d, n) {
    var ok = kite.fs.stat(d.path).exists;
    return rowItem('download', ok ? 'ok' : 'subtext', clip(d.name, 34), (ok ? fmtSize(d.size) : 'File removed') + ' · ' + dateOf(d.t), function () { if (ok) openDownload(d); else kite.toast('File no longer exists'); },
      function () { downloads.splice(n, 1); saveDownloads(); kite.invalidate(); });
  });
  var files = ib('folder', function () { kite.launch('files', { path: '/home/Downloads' }); });
  return { type: 'column', children: [pageHead('Downloads', files), rows.length ? { type: 'scroll', flex: 1, gap: 2, padding: [4, 8], children: rows } : empty('Files you download appear here and in Files > Downloads.')] };
}
function siteScreen() {
  var s = siteInfo();
  var perms = Object.keys(s.perms).map(function (k) {
    return rowItem(permIcon(k), s.perms[k] ? 'ok' : 'danger', k, s.perms[k] ? 'Allowed' : 'Blocked', null, function () {
      var all = readJson('permissions.json', {});
      if (all[s.origin]) delete all[s.origin][k];
      writeJson('permissions.json', all); kite.invalidate();
    });
  });
  var kids = [
    { type: 'card', padding: 12, gap: 4, children: [
      { type: 'text', text: s.origin == 'local' ? 'This device' : s.origin || 'No site', size: 15, bold: true },
      { type: 'text', text: s.origin.indexOf('http://') == 0 ? 'Connection is not encrypted (HTTP)' : s.origin == 'local' ? 'Local page from the OS' : '', size: 11, color: s.origin.indexOf('http://') == 0 ? 'danger' : 'ok' },
      { type: 'text', text: 'Cookies: ' + s.cookies + '   ·   Site storage: ' + fmtSize(s.storage), size: 11, color: 'subtext' }
    ] },
    { type: 'text', text: 'Permissions', size: 12, color: 'subtext', bold: true },
    perms.length ? { type: 'column', gap: 2, children: perms } : { type: 'text', text: 'No saved choices for this site.', size: 12, color: 'subtext' },
    { type: 'button', text: 'Clear cookies and site data', onTap: function () { clearSite(s); screen = 'web'; kite.invalidate(); } }
  ];
  return { type: 'column', children: [pageHead('Site info'), { type: 'scroll', flex: 1, gap: 10, padding: [6, 12, 12, 12], children: kids }] };
}

function menuSheet() {
  function item(icon, text, fn) { return rowItem(icon, 'accent', text, '', function () { menu = false; fn(); kite.invalidate(); }); }
  var rows = [
    item('plus', 'New tab', function () { newTab(HOME, true); }),
    item('bookmark', 'Bookmarks', function () { screen = 'bookmarks'; }),
    item('clock', 'History', function () { screen = 'history'; }),
    item('download', 'Downloads', function () { screen = 'downloads'; }),
    item('shield', 'Site info and permissions', function () { screen = 'site'; }),
    item('home', 'Home page', function () { navigateTo(HOME); }),
    item('gear', 'Browser settings', function () { kite.launch('settings', { page: 'browserdata' }); })
  ];
  return { type: 'column', justify: 'end', bg: '#000000AA', onTap: function () { menu = false; kite.invalidate(); }, children: [
    { type: 'card', padding: 8, gap: 0, children: rows }] };
}
function promptSheet() {
  var p = prompt;
  return { type: 'column', justify: 'end', bg: '#000000AA', children: [
    { type: 'card', padding: 16, gap: 10, children: [
      { type: 'row', gap: 10, align: 'center', children: [
        { type: 'icon', name: permIcon(p.name), size: 26, color: 'accent' },
        { type: 'column', flex: 1, children: [
          { type: 'text', text: p.origin == 'local' ? 'This page' : clip(p.origin.split('://').pop(), 30), size: 14, bold: true },
          { type: 'text', text: 'wants to ' + permText(p.name), size: 13, color: 'subtext' }] }] },
      { type: 'row', gap: 8, align: 'center', children: [
        { type: 'text', text: 'Remember my choice', size: 12, flex: 1 },
        { type: 'toggle', value: remember, onChange: function (v) { remember = v; kite.invalidate(); } }] },
      { type: 'row', gap: 8, justify: 'end', children: [
        { type: 'button', text: 'Block', onTap: function () { answer(false, remember); } },
        { type: 'button', variant: 'primary', text: 'Allow', onTap: function () { answer(true, remember); } }] }
    ] }] };
}
function dialog() {
  return { type: 'column', justify: 'center', padding: 24, bg: '#000000AA', children: [{ type: 'card', padding: 16, gap: 10, children: [
    { type: 'text', text: 'Clear browsing history?', bold: true, size: 16 },
    { type: 'row', gap: 8, justify: 'end', children: [
      { type: 'button', text: 'Cancel', onTap: function () { dlg = null; kite.invalidate(); } },
      { type: 'button', variant: 'primary', text: 'Clear', onTap: function () { history = []; saveHistory(); dlg = null; kite.invalidate(); } }] }] }] };
}

function render() {
  kite.chrome({ hide: true });
  var main = screen == 'tabs' ? tabsScreen() : screen == 'bookmarks' ? bookmarksScreen() : screen == 'history' ? historyScreen() :
    screen == 'downloads' ? downloadsScreen() : screen == 'site' ? siteScreen() : webScreen();
  var layers = [main];
  if (menu) layers.push(menuSheet());
  if (prompt) layers.push(promptSheet());
  if (dlg) layers.push(dialog());
  return layers.length > 1 ? { type: 'stack', children: layers } : main;
}
