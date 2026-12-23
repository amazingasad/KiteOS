// Files: the OS storage tree (/home). Folders, create/rename/move/copy/delete, details + hex inspector, open-with hooks.
var HOME = '/home';
var DEFAULTS = ['Documents', 'Downloads', 'Pictures', 'Music', 'Videos'];
var cwd = HOME;
var sel = {};            // name -> true
var selMode = false;
var clip = null;         // {op:'copy'|'cut', paths:[...]}
var dlg = null;          // active dialog
var textView = null;     // {path, text}
var detail = null;
var msg = '';

function onStart(a) {
  for (var i = 0; i < DEFAULTS.length; i++) kite.fs.mkdir(HOME + '/' + DEFAULTS[i]);
  if (a && a.path) goTo(a.path);
}
function onNewArgs(a) { if (a && a.path) { goTo(a.path); kite.invalidate(); } }

function goTo(p) {
  if (kite.fs.stat(p).isDir) cwd = p;
  else { var i = p.lastIndexOf('/'); cwd = i > 0 ? p.substring(0, i) : '/'; }
  sel = {}; selMode = false;
}
function writable(p) { return p == HOME || p.indexOf(HOME + '/') == 0; }
function base(p) { var i = p.lastIndexOf('/'); return p.substring(i + 1); }
function parent(p) { var i = p.lastIndexOf('/'); return i <= 0 ? '/' : p.substring(0, i); }
function join(d, n) { return d == '/' ? '/' + n : d + '/' + n; }
function ext(n) { var i = n.lastIndexOf('.'); return i < 0 ? '' : n.substring(i + 1).toLowerCase(); }
function size(n) {
  if (n < 1024) return n + ' B';
  if (n < 1048576) return (n / 1024).toFixed(1) + ' KB';
  return (n / 1048576).toFixed(1) + ' MB';
}
function kindOf(n) {
  var e = ext(n);
  if (e == 'jpg' || e == 'jpeg' || e == 'png' || e == 'bmp') return 'image';
  if (e == 'wav') return 'audio';
  if (e == 'kmv') return 'video';
  if (e == 'kapp') return 'package';
  if (e == 'html' || e == 'htm') return 'web';
  if (e == 'txt' || e == 'md' || e == 'json' || e == 'ks' || e == 'css' || e == 'js' || e == 'csv' || e == 'log') return 'text';
  return 'file';
}
function iconFor(n, dir) {
  if (dir) return 'folder';
  var k = kindOf(n);
  return k == 'image' ? 'image' : k == 'audio' ? 'music' : k == 'video' ? 'video' : k == 'package' ? 'bag' : k == 'web' ? 'globe' : k == 'text' ? 'text' : 'file';
}
function colorFor(n, dir) {
  if (dir) return '#F2A33A';
  var k = kindOf(n);
  return k == 'image' ? '#FF6B9A' : k == 'audio' ? '#B06BFF' : k == 'video' ? '#6C7BFF' : k == 'package' ? '#2FBF8F' : k == 'web' ? '#4DA3FF' : '#9AA0C8';
}

function entries() {
  var l = kite.fs.list(cwd), dirs = [], fl = [];
  for (var i = 0; i < l.length; i++) {
    var n = l[i];
    if (n.endsWith('/')) dirs.push(n.substring(0, n.length - 1)); else fl.push(n);
  }
  var cmp = function (a, b) { var x = a.toLowerCase(), y = b.toLowerCase(); return x < y ? -1 : x > y ? 1 : 0; };
  dirs.sort(cmp); fl.sort(cmp);
  var out = [];
  for (var d = 0; d < dirs.length; d++) out.push({ name: dirs[d], dir: true });
  for (var f = 0; f < fl.length; f++) out.push({ name: fl[f], dir: false });
  return out;
}
function selected() { var o = []; for (var k in sel) if (sel[k]) o.push(k); return o; }

// ---- actions --------------------------------------------------------------------
function open(e) {
  var p = join(cwd, e.name);
  if (e.dir) { cwd = p; sel = {}; selMode = false; kite.invalidate(); return; }
  var k = kindOf(e.name);
  if (k == 'image') kite.launch('gallery', { open: p });
  else if (k == 'audio') kite.launch('music', { play: p });
  else if (k == 'video') kite.launch('media', { play: p });
  else if (k == 'package') kite.launch('installer', { path: p });
  else if (k == 'web') kite.launch('browser', { url: 'kite://' + p });
  else showText(p);
}
function showText(p) {
  var st = kite.fs.stat(p);
  if (st.size > 200000) { detail = p; kite.invalidate(); return; }
  var t = kite.fs.read(p);
  if (t == null) { detail = p; kite.invalidate(); return; }
  textView = { path: p, text: t.length > 20000 ? t.substring(0, 20000) + '\n… (truncated)' : t };
  kite.invalidate();
}
function uniqueName(dir, name) {
  if (!kite.fs.exists(join(dir, name)) && !kite.fs.stat(join(dir, name)).isDir) return name;
  var e = ext(name), stem = e ? name.substring(0, name.length - e.length - 1) : name;
  for (var i = 2; i < 500; i++) {
    var c = stem + ' (' + i + ')' + (e ? '.' + e : '');
    if (!kite.fs.stat(join(dir, c)).exists) return c;
  }
  return name + '.' + kite.now();
}
function paste() {
  if (!clip || !writable(cwd)) return;
  var ok = 0, bad = '';
  for (var i = 0; i < clip.paths.length; i++) {
    var src = clip.paths[i], n = base(src);
    if (src == cwd || (cwd + '/').indexOf(src + '/') == 0) { bad = 'Cannot put a folder inside itself'; continue; }
    var dst = join(cwd, uniqueName(cwd, n));
    var r = clip.op == 'cut' ? kite.fs.move(src, dst) : kite.fs.copy(src, dst);
    if (r.ok) ok++; else bad = r.error;
  }
  msg = ok + (clip.op == 'cut' ? ' moved' : ' copied') + (bad ? ' — ' + bad : '');
  if (clip.op == 'cut') clip = null;
  sel = {}; selMode = false; kite.toast(msg); kite.invalidate();
}
function doDelete() {
  var l = selected(), n = 0;
  for (var i = 0; i < l.length; i++) n += kite.fs.removeAll(join(cwd, l[i])) > 0 ? 1 : 0;
  sel = {}; selMode = false; dlg = null; kite.toast(n + ' deleted'); kite.invalidate();
}
function doCreate(kind, name) {
  name = name.trim();
  if (!name || name.indexOf('/') >= 0) { kite.toast('Enter a valid name'); return; }
  var p = join(cwd, name);
  if (kite.fs.stat(p).exists) { kite.toast('That name already exists'); return; }
  if (kind == 'folder') kite.fs.mkdir(p); else kite.fs.write(p, '');
  dlg = null; kite.invalidate();
}
function doRename(old, name) {
  name = name.trim();
  if (!name || name.indexOf('/') >= 0) { kite.toast('Enter a valid name'); return; }
  if (name == old) { dlg = null; kite.invalidate(); return; }
  var dst = join(cwd, name);
  if (kite.fs.stat(dst).exists) { kite.toast('That name already exists'); return; }
  var r = kite.fs.move(join(cwd, old), dst);
  if (!r.ok) kite.toast(r.error);
  sel = {}; selMode = false; dlg = null; kite.invalidate();
}

function onBack() {
  if (dlg) { dlg = null; kite.invalidate(); return true; }
  if (textView) { textView = null; kite.invalidate(); return true; }
  if (detail) { detail = null; kite.invalidate(); return true; }
  if (selMode) { sel = {}; selMode = false; kite.invalidate(); return true; }
  if (cwd != HOME && cwd != '/') { cwd = parent(cwd); kite.invalidate(); return true; }
  return false;
}

// ---- views -----------------------------------------------------------------------
function crumbs() {
  var t = cwd == HOME ? 'Internal storage' : cwd.indexOf(HOME + '/') == 0 ? 'Internal storage' + cwd.substring(HOME.length) : cwd;
  return t.split('/').join(' / ');
}

function row(e) {
  var p = join(cwd, e.name), on = sel[e.name] == true;
  var sub = '';
  if (e.dir) { var s = kite.fs.stat(p); sub = s.count + (s.count == 1 ? ' item' : ' items'); }
  else sub = size(kite.fs.size(p) || 0);
  return { type: 'row', gap: 12, align: 'center', padding: [8, 12, 8, 12], radius: 12, bg: on ? '#F2A33A33' : 'none',
    onTap: function () { if (selMode) toggle(e.name); else open(e); },
    onLongPress: function () { selMode = true; toggle(e.name); kite.vibrate(12); },
    children: [
      { type: 'stack', w: 38, h: 38, children: [
        { type: 'card', shadow: false, radius: 12, padding: 0, w: 38, h: 38, bg: 'raised', children: [] },
        { type: 'icon', name: on ? 'check' : iconFor(e.name, e.dir), size: 20, color: on ? 'ok' : colorFor(e.name, e.dir) }
      ] },
      { type: 'column', flex: 1, gap: 1, children: [
        { type: 'text', text: e.name, size: 14 },
        { type: 'text', text: sub, size: 11, color: 'subtext' }
      ] },
      e.dir ? { type: 'icon', name: 'chev_right', size: 16, color: 'subtext' } : { type: 'spacer', w: 0 }
    ] };
}
function toggle(n) { sel[n] = !sel[n]; if (selected().length == 0) selMode = false; kite.invalidate(); }

function storageCard() {
  var u = kite.fs.usage();
  var pct = u.quota ? u.used / u.quota : 0;
  return { type: 'card', padding: 12, gap: 6, children: [
    { type: 'row', align: 'center', children: [{ type: 'text', text: 'Storage', bold: true, size: 14, flex: 1 }, { type: 'text', text: size(u.used) + ' of ' + size(u.quota), size: 11, color: 'subtext' }] },
    { type: 'progress', value: pct, h: 8 }
  ] };
}

function topBar() {
  if (selMode) {
    var n = selected().length, w = writable(cwd);
    var btns = [
      { type: 'button', variant: 'ghost', text: 'Copy', onTap: function () { clip = { op: 'copy', paths: selected().map(function (x) { return join(cwd, x); }) }; kite.toast('Copied ' + n); sel = {}; selMode = false; kite.invalidate(); } }
    ];
    if (w) {
      btns.push({ type: 'button', variant: 'ghost', text: 'Cut', onTap: function () { clip = { op: 'cut', paths: selected().map(function (x) { return join(cwd, x); }) }; kite.toast('Cut ' + n); sel = {}; selMode = false; kite.invalidate(); } });
      if (n == 1) btns.push({ type: 'button', variant: 'ghost', text: 'Rename', onTap: function () { var o = selected()[0]; dlg = { type: 'rename', old: o, value: o }; kite.invalidate(); } });
      btns.push({ type: 'button', variant: 'ghost', text: 'Delete', onTap: function () { dlg = { type: 'delete' }; kite.invalidate(); } });
    }
    if (n == 1) btns.push({ type: 'button', variant: 'ghost', text: 'Info', onTap: function () { detail = join(cwd, selected()[0]); kite.invalidate(); } });
    return { type: 'column', children: [
      { type: 'row', align: 'center', gap: 8, padding: [10, 12, 4, 12], children: [
        { type: 'button', variant: 'ghost', text: 'X', onTap: function () { sel = {}; selMode = false; kite.invalidate(); } },
        { type: 'text', text: n + ' selected', size: 18, bold: true, flex: 1 }
      ] },
      { type: 'scroll', dir: 'h', h: 44, padding: [2, 12], gap: 4, children: btns }
    ] };
  }
  return { type: 'row', align: 'center', gap: 8, padding: [8, 14, 6, 14], bg: 'raised', children: [
    { type: 'icon', name: 'folder', size: 16, color: 'accent' },
    { type: 'text', text: crumbs(), size: 10.5, color: 'subtext', flex: 1 }
  ] };
}

var ROOTS = [['Host Imports', '/home/Downloads'], ['Home', '/home'], ['Media', '/media'], ['System', '/apps']];
function rootIdx() {
  if (cwd.indexOf('/home/Downloads') == 0) return 0;
  if (cwd.indexOf('/media') == 0) return 2;
  if (cwd.indexOf('/apps') == 0 || cwd == '/' || cwd.indexOf('/system') == 0) return 3;
  return 1;
}
function onTab(i) { cwd = ROOTS[i][1]; sel = {}; selMode = false; kite.invalidate(); }
function onAction() { if (writable(cwd)) { dlg = { type: 'new' }; kite.invalidate(); } else kite.toast('This folder is read-only'); }
function onSoftkey(k) {
  if (k == 'right' && !textView && !detail) {
    var n = selected();
    if (n.length == 1 && !kite.fs.stat(join(cwd, n[0])).isDir) {
      kite.toast(kite.host.export(join(cwd, n[0])) ? 'Sent to the host device' : 'Host export is not available here');
    } else kite.toast('Long-press a file, then choose Export');
    return true;
  }
  return false;
}
function hostBanner() {
  return { type: 'column', gap: 8, padding: 12, radius: 14, bg: 'raised', children: [
    { type: 'text', text: 'Host Bridge: Android document picker / ADB to /home/Downloads', size: 12, bold: true, color: 'accent' },
    { type: 'text', text: 'Files you send from the host phone (KiteRunner menu: Send file to OS) or push with adb land here. Export sends the selected file back to the host.', size: 10.5, color: 'subtext' },
    { type: 'row', gap: 8, children: [
      { type: 'button', variant: 'primary', text: 'Import File', onTap: function () { kite.toast('In KiteRunner: menu > Send file to OS'); } },
      { type: 'button', text: 'Export', onTap: function () { onSoftkey('right'); } }
    ] }
  ] };
}

function browse() {
  var es = entries(), rows = [];
  if (cwd == HOME) {
    rows.push(storageCard());
    rows.push({ type: 'row', gap: 6, children: [
      { type: 'button', text: 'Sample media', onTap: function () { cwd = '/media'; kite.invalidate(); } },
      { type: 'button', text: 'Installed apps', onTap: function () { cwd = '/apps'; kite.invalidate(); } }
    ] });
  }
  if (cwd == '/home/Downloads') rows.unshift(hostBanner());
  for (var i = 0; i < es.length; i++) rows.push(row(es[i]));
  if (es.length == 0) rows.push({ type: 'column', align: 'center', gap: 6, padding: 30, children: [{ type: 'icon', name: 'folder', size: 40, color: 'subtext' }, { type: 'text', text: 'This folder is empty', color: 'subtext' }] });
  var kids = [topBar(), { type: 'scroll', id: 'list-' + cwd, flex: 1, padding: [4, 12, 12, 12], gap: 2, children: rows }];
  if (clip) {
    kids.push({ type: 'row', align: 'center', gap: 8, padding: 10, bg: 'raised', children: [
      { type: 'icon', name: clip.op == 'cut' ? 'move' : 'copy', size: 18, color: 'accent' },
      { type: 'text', text: clip.paths.length + (clip.op == 'cut' ? ' to move' : ' to copy'), flex: 1, size: 13 },
      { type: 'button', text: 'Cancel', onTap: function () { clip = null; kite.invalidate(); } },
      { type: 'button', variant: 'primary', disabled: !writable(cwd), text: 'Paste here', onTap: paste }
    ] });
  }
  return { type: 'column', children: kids };
}

function textScreen() {
  return { type: 'column', children: [
    { type: 'row', align: 'center', gap: 8, padding: [10, 12, 6, 12], children: [
      { type: 'button', variant: 'ghost', text: '<', onTap: function () { textView = null; kite.invalidate(); } },
      { type: 'text', text: base(textView.path), size: 16, bold: true, flex: 1 }
    ] },
    { type: 'scroll', flex: 1, padding: [4, 14, 14, 14], children: [{ type: 'text', text: textView.text || '(empty file)', size: 12 }] }
  ] };
}

function detailScreen() {
  var p = detail, st = kite.fs.stat(p), pk = st.isDir ? null : kite.fs.peek(p, 128);
  var rows = [['Name', base(p)], ['Location', parent(p)], ['Type', st.isDir ? 'Folder' : kindOf(base(p)) + (ext(base(p)) ? ' (.' + ext(base(p)) + ')' : '')], ['Size', size(st.size) + (st.isDir ? ' in ' + st.count + ' files' : '')]];
  var kids = [];
  for (var i = 0; i < rows.length; i++) kids.push({ type: 'row', gap: 8, children: [{ type: 'text', text: rows[i][0], size: 11, color: 'subtext', w: 70 }, { type: 'text', text: rows[i][1], size: 12, flex: 1 }] });
  var body = [{ type: 'card', padding: 12, gap: 6, children: kids }];
  if (pk) body.push({ type: 'card', padding: 12, gap: 4, children: [{ type: 'text', text: 'First bytes', size: 11, color: 'subtext' }, { type: 'text', text: pk.hex, size: 11 }, { type: 'text', text: pk.ascii, size: 11, color: 'accent' }] });
  if (!st.isDir && kindOf(base(p)) == 'text') body.push({ type: 'button', text: 'View as text', onTap: function () { detail = null; showText(p); } });
  return { type: 'column', children: [
    { type: 'row', align: 'center', gap: 8, padding: [10, 12, 6, 12], children: [{ type: 'button', variant: 'ghost', text: '<', onTap: function () { detail = null; kite.invalidate(); } }, { type: 'text', text: 'Details', size: 20, bold: true, flex: 1 }] },
    { type: 'scroll', flex: 1, padding: [4, 12, 12, 12], gap: 8, children: body }
  ] };
}

function dialog() {
  var body;
  if (dlg.type == 'new') {
    body = [
      { type: 'text', text: 'Create new', bold: true, size: 16 },
      { type: 'button', variant: 'primary', text: 'Folder', onTap: function () { dlg = { type: 'name', kind: 'folder', value: '' }; kite.invalidate(); } },
      { type: 'button', text: 'Text file', onTap: function () { dlg = { type: 'name', kind: 'file', value: '' }; kite.invalidate(); } },
      { type: 'button', variant: 'ghost', text: 'Cancel', onTap: function () { dlg = null; kite.invalidate(); } }
    ];
  } else if (dlg.type == 'name' || dlg.type == 'rename') {
    var isRen = dlg.type == 'rename';
    body = [
      { type: 'text', text: isRen ? 'Rename' : dlg.kind == 'folder' ? 'New folder' : 'New text file', bold: true, size: 16 },
      { type: 'input', id: 'nameinput', value: dlg.value, placeholder: dlg.kind == 'file' ? 'notes.txt' : 'Name', onChange: function (v) { dlg.value = v; }, onSubmit: function (v) { dlg.value = v; if (isRen) doRename(dlg.old, v); else doCreate(dlg.kind, v); } },
      { type: 'row', gap: 8, justify: 'end', children: [
        { type: 'button', text: 'Cancel', onTap: function () { dlg = null; kite.invalidate(); } },
        { type: 'button', variant: 'primary', text: isRen ? 'Rename' : 'Create', onTap: function () { if (isRen) doRename(dlg.old, dlg.value); else doCreate(dlg.kind, dlg.value); } }
      ] }
    ];
  } else {
    var n = selected().length;
    body = [
      { type: 'text', text: 'Delete ' + n + (n == 1 ? ' item?' : ' items?'), bold: true, size: 16 },
      { type: 'text', text: 'This cannot be undone.', size: 12, color: 'subtext' },
      { type: 'row', gap: 8, justify: 'end', children: [
        { type: 'button', text: 'Cancel', onTap: function () { dlg = null; kite.invalidate(); } },
        { type: 'button', variant: 'primary', text: 'Delete', onTap: doDelete }
      ] }
    ];
  }
  return { type: 'column', justify: 'center', padding: 24, bg: '#000000AA', children: [{ type: 'card', padding: 16, gap: 10, children: body }] };
}

function render() {
  if (textView || detail || selMode || dlg) kite.chrome({ title: textView ? base(textView.path) : detail ? 'Details' : selMode ? selected().length + ' selected' : 'File Manager', soft: ['Back', '', ''] });
  else kite.chrome({ title: 'File Manager', tabs: ROOTS.map(function (r) { return r[0]; }), tab: rootIdx(), soft: ['Back', 'OPEN', 'Export'], action: 'plus' });
  var main = textView ? textScreen() : detail ? detailScreen() : browse();
  return dlg ? { type: 'stack', children: [main, dialog()] } : main;
}
