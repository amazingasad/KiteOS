// Gallery: albums from /home/Pictures and /media/photos, thumbnail grid, pinch-zoom/pan viewer, EXIF panel, delete, save to Files.
var ROOTS = [['/home/Pictures', 'Pictures'], ['/media/photos', 'Photos']];
var confirmDel = false;
var albums = [];     // {name, files:[{path,name}]}
var albumIdx = 0;
var view = 'grid';
var cur = 0;
var zoom = 1, ox = 0, oy = 0;
var lastDx = 0, lastDy = 0;
var showInfo = false;
var showBars = true;
var infoCache = {};

function isImg(n) { var l = n.toLowerCase(); return l.endsWith('.jpg') || l.endsWith('.jpeg') || l.endsWith('.png') || l.endsWith('.bmp'); }

function scan() {
  albums = [];
  var all = [];
  for (var r = 0; r < ROOTS.length; r++) {
    var ROOT = ROOTS[r][0];
    var top = kite.fs.list(ROOT);
    var loose = [];
    for (var i = 0; i < top.length; i++) {
      var n = top[i];
      if (n.endsWith('/')) {
        var name = n.substring(0, n.length - 1);
        var files = [];
        var l = kite.fs.list(ROOT + '/' + name);
        for (var j = 0; j < l.length; j++) if (isImg(l[j])) files.push({ path: ROOT + '/' + name + '/' + l[j], name: l[j] });
        if (files.length) { albums.push({ name: name, files: files }); all = all.concat(files); }
      } else if (isImg(n)) loose.push({ path: ROOT + '/' + n, name: n });
    }
    if (loose.length) { albums.push({ name: ROOTS[r][1], files: loose }); all = all.concat(loose); }
  }
  albums.unshift({ name: 'All photos', files: all });
  if (albumIdx >= albums.length) albumIdx = 0;
}

function onStart(a) { kite.fs.mkdir('/home/Pictures'); scan(); if (a && a.open) openPath(a.open); }
function onNewArgs(a) { if (a && a.open) { scan(); openPath(a.open); kite.invalidate(); } }
function openPath(p) {
  albumIdx = 0;
  var fl = files();
  for (var i = 0; i < fl.length; i++) if (fl[i].path == p) { openViewer(i); return; }
  // not in an album (e.g. a download): show it on its own
  albums[0].files.unshift({ path: p, name: p.substring(p.lastIndexOf('/') + 1) });
  openViewer(0);
}
function canDelete(p) { return p.indexOf('/home/') == 0; }
function doDelete() {
  var f = files()[cur];
  kite.fs.remove(f.path);
  delete infoCache[f.path];
  confirmDel = false;
  scan();
  var n = files().length;
  if (n == 0) view = 'grid'; else cur = Math.min(cur, n - 1);
  resetZoom();
  kite.toast('Photo deleted');
  kite.invalidate();
}
function saveToFiles() {
  var f = files()[cur];
  kite.fs.mkdir('/home/Pictures/Saved');
  var dst = '/home/Pictures/Saved/' + f.name, k = 2;
  while (kite.fs.exists(dst)) { dst = '/home/Pictures/Saved/' + k + '_' + f.name; k++; }
  var r = kite.fs.copy(f.path, dst);
  kite.toast(r.ok ? 'Saved to Pictures/Saved' : r.error);
  if (r.ok) scan();
  kite.invalidate();
}
function onResume() { scan(); kite.invalidate(); }
function files() { return albums.length ? albums[albumIdx].files : []; }

function info(path) {
  if (!infoCache[path]) infoCache[path] = kite.image.info(path) || { w: 1, h: 1 };
  return infoCache[path];
}

function openViewer(i) { cur = i; view = 'viewer'; resetZoom(); showInfo = false; showBars = true; kite.invalidate(); }
function resetZoom() { zoom = 1; ox = 0; oy = 0; }
function onBack() {
  if (confirmDel) { confirmDel = false; kite.invalidate(); return true; }
  if (showInfo) { showInfo = false; kite.invalidate(); return true; }
  if (view == 'viewer') { view = 'grid'; kite.invalidate(); return true; }
  return false;
}
function step(d) {
  var n = files().length;
  if (n == 0) return;
  cur = (cur + d + n) % n; resetZoom(); kite.invalidate();
}

// ---- grid ----------------------------------------------------------------------
function thumbOps(f, size) {
  var inf = info(f.path);
  var s = Math.max(size / inf.w, size / inf.h);
  var w = inf.w * s, h = inf.h * s;
  return [['clip', 0, 0, size, size], ['image', f.path, (size - w) / 2, (size - h) / 2, w, h, 0], ['unclip']];
}

function gridView() {
  var fl = files();
  var cols = kite.size.w > 420 ? 4 : 3;
  var size = Math.floor((kite.size.w - 24 - (cols - 1) * 6) / cols);
  var rows = [];
  for (var i = 0; i < fl.length; i += cols) {
    var cells = [];
    for (var j = i; j < Math.min(fl.length, i + cols); j++) {
      (function (j) {
        cells.push({ type: 'canvas', w: size, h: size, radius: 12, ops: thumbOps(fl[j], size), onTap: function () { openViewer(j); } });
      })(j);
    }
    rows.push({ type: 'row', gap: 6, children: cells });
  }
  var chips = [];
  for (var a = 0; a < albums.length; a++) {
    (function (a) {
      chips.push({ type: 'button', variant: a == albumIdx ? 'primary' : 'normal', text: albums[a].name + ' ' + albums[a].files.length, onTap: function () { albumIdx = a; kite.invalidate(); } });
    })(a);
  }
  return { type: 'column', children: [
    { type: 'row', align: 'center', padding: [6, 14, 0, 14], children: [{ type: 'spacer', flex: 1 }, { type: 'text', text: fl.length + ' photos', size: 10.5, color: 'subtext' }] },
    { type: 'scroll', dir: 'h', id: 'albums', h: 44, padding: [4, 12], gap: 6, children: chips },
    fl.length == 0 ? { type: 'text', text: 'No photos yet. Put images in /home/Pictures.', color: 'subtext', padding: 16 } :
    { type: 'scroll', id: 'grid-' + albumIdx, flex: 1, padding: [6, 12, 12, 12], gap: 6, children: rows }
  ] };
}

// ---- viewer --------------------------------------------------------------------
function fitSize(inf, W, H) {
  var s = Math.min(W / inf.w, H / inf.h);
  return { w: inf.w * s, h: inf.h * s };
}
function clampPan(W, H, fw, fh) {
  var mx = Math.max(0, (fw * zoom - W) / 2), my = Math.max(0, (fh * zoom - H) / 2);
  ox = Math.max(-mx, Math.min(mx, ox)); oy = Math.max(-my, Math.min(my, oy));
}
function viewerOps(W, H) {
  var f = files()[cur];
  var inf = info(f.path);
  var fit = fitSize(inf, W, H);
  var w = fit.w * zoom, h = fit.h * zoom;
  return [['rect', 0, 0, W, H, 0, '#05060F'], ['clip', 0, 0, W, H], ['image', f.path, (W - w) / 2 + ox, (H - h) / 2 + oy, w, h, 0], ['unclip']];
}
function onPinchView(e) {
  var W = kite.size.w, H = kite.size.h - 0;
  var f = files()[cur];
  var fit = fitSize(info(f.path), W, H);
  var nz = Math.max(1, Math.min(8, zoom * e.dscale));
  var k = nz / zoom;
  // keep the pinch focus fixed on screen
  var fx = e.lx - W / 2, fy = e.ly - H / 2;
  ox = (ox - fx) * k + fx; oy = (oy - fy) * k + fy;
  zoom = nz;
  if (zoom <= 1.001) { ox = 0; oy = 0; }
  clampPan(W, H, fit.w, fit.h);
  kite.invalidate();
}
function onPanView(e) {
  var W = kite.size.w, H = kite.size.h;
  if (e.phase == 'start') { lastDx = 0; lastDy = 0; return; }
  if (e.phase == 'move') {
    var inc = { x: e.dx - lastDx, y: e.dy - lastDy };
    lastDx = e.dx; lastDy = e.dy;
    if (zoom > 1.01) {
      ox += inc.x; oy += inc.y;
      var fit = fitSize(info(files()[cur].path), W, H);
      clampPan(W, H, fit.w, fit.h);
      kite.invalidate();
    }
    return;
  }
  if (zoom <= 1.01 && Math.abs(lastDx) > 50 && Math.abs(lastDx) > Math.abs(lastDy)) step(lastDx < 0 ? 1 : -1);
}

function exifRows(path) {
  var inf = info(path);
  var rows = [['Size', inf.w + ' x ' + inf.h], ['File', Math.round(inf.bytes / 1024) + ' KB']];
  var x = inf.exif;
  if (x) {
    if (x.make || x.model) rows.push(['Camera', (x.make + ' ' + x.model).trim()]);
    if (x.datetime) rows.push(['Taken', x.datetime]);
    if (x.exposure) rows.push(['Exposure', x.exposure]);
    if (x.fnumber) rows.push(['Aperture', x.fnumber]);
    if (x.iso) rows.push(['ISO', '' + x.iso]);
    if (x.focal) rows.push(['Focal length', x.focal]);
    if (x.lat != null) rows.push(['Location', x.lat.toFixed(4) + ', ' + x.lon.toFixed(4)]);
  } else rows.push(['EXIF', 'none']);
  return rows;
}

function viewerView() {
  var f = files()[cur];
  var W = kite.size.w, H = kite.size.h;
  var kids = [{ type: 'canvas', w: W, h: H, ops: viewerOps(W, H), onPinch: onPinchView, onPan: onPanView, onTap: function () { showBars = !showBars; kite.invalidate(); } }];
  var layers = [{ type: 'column', children: kids }];
  if (showBars) {
    layers.push({ type: 'column', children: [
      { type: 'row', align: 'center', gap: 6, padding: 8, bg: '#05060FAA', children: [
        { type: 'button', variant: 'ghost', text: '<', onTap: function () { view = 'grid'; kite.invalidate(); } },
        { type: 'text', text: f.name + '  (' + (cur + 1) + '/' + files().length + ')', size: 12, flex: 1 },
        { type: 'text', text: zoom > 1.01 ? zoom.toFixed(1) + 'x' : '', size: 11, color: 'accent' },
        { type: 'button', variant: 'ghost', text: 'Info', onTap: function () { showInfo = !showInfo; kite.invalidate(); } }
      ] },
      { type: 'spacer', flex: 1 },
      { type: 'row', justify: 'center', gap: 8, padding: 8, bg: '#05060FAA', children: [
        { type: 'button', text: '<', onTap: function () { step(-1); } },
        { type: 'button', text: 'Fit', onTap: function () { resetZoom(); kite.invalidate(); } },
        { type: 'button', text: '2x', onTap: function () { zoom = 2; ox = 0; oy = 0; kite.invalidate(); } },
        canDelete(f.path) ? { type: 'button', text: 'Delete', onTap: function () { confirmDel = true; kite.invalidate(); } } : { type: 'button', text: 'Save', onTap: saveToFiles },
        { type: 'button', text: '>', onTap: function () { step(1); } }
      ] }
    ] });
  }
  if (showInfo) {
    var rows = exifRows(f.path);
    var lines = [];
    for (var i = 0; i < rows.length; i++) lines.push({ type: 'row', gap: 8, children: [{ type: 'text', text: rows[i][0], size: 11, color: 'subtext', w: 90 }, { type: 'text', text: rows[i][1], size: 11, flex: 1 }] });
    layers.push({ type: 'column', justify: 'end', padding: 12, children: [{ type: 'card', padding: 12, gap: 4, children: [{ type: 'text', text: 'Details', bold: true, size: 14 }].concat(lines) }] });
  }
  if (confirmDel) layers.push({ type: 'column', justify: 'center', padding: 24, bg: '#000000AA', children: [{ type: 'card', padding: 16, gap: 10, children: [
    { type: 'text', text: 'Delete this photo?', bold: true, size: 16 },
    { type: 'text', text: f.name, size: 12, color: 'subtext' },
    { type: 'row', gap: 8, justify: 'end', children: [{ type: 'button', text: 'Cancel', onTap: function () { confirmDel = false; kite.invalidate(); } }, { type: 'button', variant: 'primary', text: 'Delete', onTap: doDelete }] }
  ] }] });
  return { type: 'stack', children: layers };
}

function onAction() { kite.launch('files', { path: '/home/Downloads' }); }
function render() {
  if (view == 'viewer' && files().length) { kite.chrome({ hide: true }); return viewerView(); }
  kite.chrome({ title: 'Gallery', soft: ['Back', 'VIEW', 'Import'], action: 'plus' });
  return gridView();
}
