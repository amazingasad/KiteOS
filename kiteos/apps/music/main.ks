// Music: scans /home/Music and /media/music for WAV files; queue, playlists, shuffle/repeat, seek, background playback.
var tab = 'library';          // library | queue | playlists | playlist | now
var lib = [];                 // {path,title,folder}
var queue = [];               // paths
var qi = -1;
var voice = -1, playing = false, pos = 0, dur = 0, loaded = '';
var shuffle = false, repeat = 'off';   // off | all | one
var vol = 0.9;
var playlists = {};           // name -> [paths]
var plName = '';
var menu = null;              // track action sheet {path}
var newPl = null;             // name being typed
var pendingSeek = 0;
var lastSave = 0;

function nice(n) { var i = n.lastIndexOf('.'); return (i > 0 ? n.substring(0, i) : n).split('_').join(' '); }
function base(p) { return p.substring(p.lastIndexOf('/') + 1); }
function fmt(ms) { var s = Math.floor(ms / 1000), m = Math.floor(s / 60); s = s % 60; return m + ':' + (s < 10 ? '0' : '') + s; }
function title(p) { return nice(base(p)); }

function scan() {
  lib = [];
  var roots = ['/home/Music', '/media/music'];
  for (var r = 0; r < roots.length; r++) {
    var f = kite.fs.walk(roots[r]);
    for (var i = 0; i < f.length; i++) if (f[i].toLowerCase().endsWith('.wav')) {
      var d = f[i].substring(0, f[i].lastIndexOf('/'));
      lib.push({ path: f[i], title: title(f[i]), folder: d.substring(d.lastIndexOf('/') + 1) });
    }
  }
  lib.sort(function (a, b) { return a.title.toLowerCase() < b.title.toLowerCase() ? -1 : 1; });
}
function exists(p) { return kite.fs.exists(p); }

function save() {
  kite.storage.set('music_state', JSON.stringify({ queue: queue, qi: qi, pos: pos, shuffle: shuffle, repeat: repeat, vol: vol, playlists: playlists, playing: playing }));
}
function restore() {
  var t = kite.storage.get('music_state');
  if (!t) return;
  try {
    var s = JSON.parse(t);
    queue = (s.queue || []).filter(exists); qi = queue.length ? Math.min(s.qi, queue.length - 1) : -1;
    pendingSeek = s.pos || 0; pos = pendingSeek; shuffle = !!s.shuffle; repeat = s.repeat || 'off'; vol = s.vol || 0.9; playlists = s.playlists || {};
    if (qi >= 0) { loaded = ''; dur = kite.audio.duration(queue[qi]) || 0; }
  } catch (e) {}
}

function onStart(a) {
  kite.fs.mkdir('/home/Music');
  scan(); restore();
  kite.every(400, tick);
  if (a && a.play) playPath(a.play);
}
function onNewArgs(a) { if (a && a.play) { playPath(a.play); kite.invalidate(); } }
function onResume() { scan(); kite.invalidate(); }
function onDestroy() { if (voice >= 0) kite.audio.stop(voice); voice = -1; save(); }

function startVoice(seekTo) {
  if (voice >= 0) kite.audio.stop(voice);
  voice = -1;
  if (qi < 0 || qi >= queue.length) return;
  var p = queue[qi];
  voice = kite.audio.play(p, { volume: vol, loop: repeat == 'one' });
  loaded = p; dur = kite.audio.duration(p) || 0;
  if (seekTo > 0) kite.audio.seek(voice, seekTo);
  pos = seekTo; playing = true; pendingSeek = 0;
}
function playIndex(i) {
  if (!queue.length) return;
  qi = (i + queue.length) % queue.length;
  startVoice(0); save(); kite.invalidate();
}
function playPath(p) {
  var i = queue.indexOf(p);
  if (i < 0) {
    // queue = every track in the same folder, starting at p
    var d = p.substring(0, p.lastIndexOf('/')), q = [];
    for (var k = 0; k < lib.length; k++) if (lib[k].path.indexOf(d + '/') == 0) q.push(lib[k].path);
    if (q.indexOf(p) < 0) q.push(p);
    queue = q; i = q.indexOf(p);
  }
  playIndex(i);
}
function playList(paths, startAt) {
  if (!paths.length) return;
  queue = paths.slice(0);
  var i = shuffle ? Math.floor(kite.rand() * queue.length) : (startAt || 0);
  playIndex(i);
}
function toggle() {
  if (qi < 0) { if (lib.length) playList(lib.map(function (t) { return t.path; }), 0); return; }
  if (voice < 0 || loaded != queue[qi]) { startVoice(pendingSeek || pos); }
  else { playing = !playing; kite.audio.pause(voice, !playing); }
  save(); kite.invalidate();
}
function next(auto) {
  if (!queue.length) return;
  if (auto && repeat == 'one') { playIndex(qi); return; }
  var n = shuffle ? Math.floor(kite.rand() * queue.length) : qi + 1;
  if (!shuffle && n >= queue.length) { if (repeat == 'all' || !auto) n = 0; else { playing = false; voice = -1; pos = 0; save(); kite.invalidate(); return; } }
  playIndex(n);
}
function prev() { if (pos > 3000) { startVoice(0); kite.invalidate(); } else playIndex(shuffle ? qi : qi - 1); }
function seekTo(ms) { pos = ms; if (voice >= 0 && loaded == queue[qi]) kite.audio.seek(voice, ms); else pendingSeek = ms; kite.invalidate(); }

function tick() {
  if (voice >= 0) {
    var inf = kite.audio.info(voice);
    if (inf) {
      pos = inf.pos; dur = inf.duration || dur; playing = inf.playing;
      if (playing && repeat != 'one' && dur > 0 && pos >= dur - 40) { next(true); return; }   // track finished
    } else if (playing) { next(true); return; }
    if (tab == 'now' || playing) kite.invalidate();
    if (kite.now() - lastSave > 3000) { lastSave = kite.now(); save(); }
  }
}

function onBack() {
  if (menu) { menu = null; kite.invalidate(); return true; }
  if (newPl !== null) { newPl = null; kite.invalidate(); return true; }
  if (tab == 'now') { tab = 'library'; kite.invalidate(); return true; }
  if (tab == 'playlist') { tab = 'playlists'; kite.invalidate(); return true; }
  return false;
}

// ---- views ----------------------------------------------------------------------
function art(size) {
  return { type: 'stack', w: size, h: size, children: [
    { type: 'card', shadow: true, radius: size * 0.22, padding: 0, w: size, h: size, gradient: ['#B06BFF', '#6C7BFF'], children: [] },
    { type: 'icon', name: 'music', size: size * 0.5, color: 'white' }
  ] };
}
function trackRow(path, i, ctx) {
  var cur = qi >= 0 && queue[qi] == path && ctx != 'lib';
  var isNow = loaded == path && playing;
  return { type: 'row', gap: 12, align: 'center', padding: [6, 8, 6, 8], radius: 12, bg: cur ? '#B06BFF22' : 'none',
    onTap: function () { if (ctx == 'queue') playIndex(i); else if (ctx == 'playlist') playList(playlists[plName], i); else playPath(path); },
    onLongPress: function () { menu = { path: path, ctx: ctx, i: i }; kite.vibrate(12); kite.invalidate(); },
    children: [
      { type: 'stack', w: 38, h: 38, children: [{ type: 'card', shadow: false, radius: 12, padding: 0, w: 38, h: 38, bg: 'raised', children: [] }, { type: 'icon', name: isNow ? 'volume' : 'music', size: 18, color: isNow ? 'accent' : 'subtext' }] },
      { type: 'column', flex: 1, gap: 1, children: [{ type: 'text', text: title(path), size: 14 }, { type: 'text', text: path.indexOf('/media/') == 0 ? 'Sample music' : path.substring(0, path.lastIndexOf('/')), size: 10, color: 'subtext' }] },
      { type: 'icon', name: 'more', size: 16, color: 'subtext' }
    ] };
}

function miniPlayer() {
  if (qi < 0) return { type: 'spacer', h: 0 };
  return { type: 'row', gap: 10, align: 'center', padding: 8, bg: 'raised', onTap: function () { tab = 'now'; kite.invalidate(); }, children: [
    art(36),
    { type: 'column', flex: 1, children: [{ type: 'text', text: title(queue[qi]), size: 13 }, { type: 'progress', value: dur ? pos / dur : 0, h: 3 }] },
    { type: 'button', variant: 'ghost', text: playing ? '||' : '>', onTap: toggle }
  ] };
}

var MTABS = ['library', 'queue', 'playlists'];
function tabsBar() { return { type: 'spacer', h: 0 }; }
function head(t, right) { return { type: 'spacer', h: 0 }; }
function onTab(i) { tab = MTABS[i]; kite.invalidate(); }
function musicChrome() {
  if (tab == 'now') kite.chrome({ title: 'Now Playing', soft: ['Back', playing ? 'PAUSE' : 'PLAY', 'Queue'] });
  else kite.chrome({ title: tab == 'playlist' ? plName : 'Music Player', tabs: tab == 'playlist' ? null : ['Library', 'Queue ' + queue.length, 'Playlists'], tab: tab == 'queue' ? 1 : tab == 'playlists' ? 2 : 0, soft: ['Back', qi >= 0 ? (playing ? 'PAUSE' : 'PLAY') : 'SELECT', qi >= 0 ? 'Now' : 'Next Tab'] });
}
function onSoftkey(k) {
  if (k == 'center' && qi >= 0) { toggle(); return true; }
  if (k == 'right' && qi >= 0) { tab = tab == 'now' ? 'queue' : 'now'; kite.invalidate(); return true; }
  return false;
}
function libraryList() {
  var rows = [];
  if (!lib.length) return [{ type: 'column', align: 'center', gap: 6, padding: 30, children: [{ type: 'icon', name: 'music', size: 40, color: 'subtext' }, { type: 'text', text: 'No music found. Put .wav files in /home/Music.', color: 'subtext', textAlign: 'center' }, { type: 'button', text: 'Open Files', onTap: function () { kite.launch('files', { path: '/home/Music' }); } }] }];
  rows.push({ type: 'row', gap: 6, children: [
    { type: 'button', variant: 'primary', text: 'Play all', onTap: function () { playList(lib.map(function (t) { return t.path; }), 0); } },
    { type: 'button', text: 'Shuffle all', onTap: function () { shuffle = true; playList(lib.map(function (t) { return t.path; }), 0); } }
  ] });
  for (var i = 0; i < lib.length; i++) rows.push(trackRow(lib[i].path, i, 'lib'));
  return rows;
}
function queueList() {
  var rows = [];
  if (!queue.length) return [{ type: 'text', text: 'The queue is empty. Long-press a track to add it.', color: 'subtext', padding: 16 }];
  rows.push({ type: 'row', gap: 6, children: [{ type: 'button', text: 'Clear queue', onTap: function () { if (voice >= 0) kite.audio.stop(voice); voice = -1; playing = false; queue = []; qi = -1; save(); kite.invalidate(); } }] });
  for (var i = 0; i < queue.length; i++) rows.push(trackRow(queue[i], i, 'queue'));
  return rows;
}
function playlistsList() {
  var rows = [], names = Object.keys(playlists);
  rows.push({ type: 'row', gap: 6, children: [{ type: 'button', variant: 'primary', text: '+ New playlist', onTap: function () { newPl = ''; kite.invalidate(); } }] });
  for (var i = 0; i < names.length; i++) (function (n) {
    rows.push({ type: 'row', gap: 12, align: 'center', padding: 10, radius: 14, bg: 'raised', onTap: function () { plName = n; tab = 'playlist'; kite.invalidate(); }, children: [
      { type: 'icon', name: 'list', size: 20, color: 'accent' }, { type: 'text', text: n, size: 15, flex: 1 }, { type: 'text', text: playlists[n].length + ' tracks', size: 11, color: 'subtext' }, { type: 'icon', name: 'chev_right', size: 14, color: 'subtext' }] });
  })(names[i]);
  if (!names.length) rows.push({ type: 'text', text: 'No playlists yet.', color: 'subtext', padding: 8 });
  return rows;
}
function playlistView() {
  var l = playlists[plName] || [], rows = [];
  rows.push({ type: 'row', gap: 6, children: [
    { type: 'button', variant: 'primary', text: 'Play', onTap: function () { playList(l, 0); } },
    { type: 'button', text: 'Delete playlist', onTap: function () { delete playlists[plName]; tab = 'playlists'; save(); kite.invalidate(); } }
  ] });
  for (var i = 0; i < l.length; i++) rows.push(trackRow(l[i], i, 'playlist'));
  if (!l.length) rows.push({ type: 'text', text: 'Empty. Long-press tracks in the library to add them.', color: 'subtext', padding: 12 });
  return rows;
}

function nowPlaying() {
  var p = qi >= 0 ? queue[qi] : null;
  var ctl = function (ic, on, on2) { return { type: 'button', variant: 'ghost', text: ic, onTap: on }; };
  return { type: 'column', align: 'center', padding: [10, 18, 16, 18], gap: 12, children: [
    { type: 'row', align: 'center', children: [{ type: 'button', variant: 'ghost', text: '<', onTap: function () { tab = 'library'; kite.invalidate(); } }, { type: 'text', text: 'Now playing', size: 14, color: 'subtext', flex: 1, textAlign: 'center' }, { type: 'spacer', w: 40 }] },
    { type: 'spacer', flex: 1 },
    art(Math.min(kite.size.w - 80, kite.size.h * 0.35)),
    { type: 'column', align: 'center', gap: 2, children: [{ type: 'text', text: p ? title(p) : 'Nothing playing', size: 20, bold: true, textAlign: 'center' }, { type: 'text', text: p ? (p.indexOf('/media/') == 0 ? 'Sample music' : 'My music') : '', size: 12, color: 'subtext' }] },
    { type: 'column', gap: 2, children: [
      { type: 'slider', min: 0, max: Math.max(1, dur), value: Math.min(pos, dur), h: 28, onChange: function (v) { seekTo(v); } },
      { type: 'row', children: [{ type: 'text', text: fmt(pos), size: 11, color: 'subtext', flex: 1 }, { type: 'text', text: fmt(dur), size: 11, color: 'subtext' }] }
    ] },
    { type: 'row', gap: 6, justify: 'center', align: 'center', children: [
      { type: 'button', variant: shuffle ? 'primary' : 'ghost', text: 'Shuf', onTap: function () { shuffle = !shuffle; save(); kite.invalidate(); } },
      { type: 'button', variant: 'normal', text: '|<', onTap: prev },
      { type: 'button', variant: 'primary', text: playing ? 'Pause' : 'Play', onTap: toggle },
      { type: 'button', variant: 'normal', text: '>|', onTap: function () { next(false); } },
      { type: 'button', variant: repeat != 'off' ? 'primary' : 'ghost', text: repeat == 'one' ? 'Rep 1' : repeat == 'all' ? 'Rep' : 'Rep', onTap: function () { repeat = repeat == 'off' ? 'all' : repeat == 'all' ? 'one' : 'off'; if (voice >= 0) { /* loop flag applies on next start */ } save(); kite.invalidate(); } }
    ] },
    { type: 'row', gap: 8, align: 'center', children: [{ type: 'icon', name: 'volume', size: 16, color: 'subtext' }, { type: 'column', flex: 1, children: [{ type: 'slider', min: 0, max: 1, value: vol, h: 24, onChange: function (v) { vol = v; if (voice >= 0) kite.audio.volume(voice, v); } }] }] },
    { type: 'spacer', flex: 1 }
  ] };
}

function sheet() {
  var p = menu.path, btns = [
    { type: 'button', variant: 'primary', text: 'Play now', onTap: function () { menu = null; playPath(p); } },
    { type: 'button', text: 'Play next', onTap: function () { var at = qi + 1; queue.splice(at, 0, p); menu = null; save(); kite.toast('Playing next'); kite.invalidate(); } },
    { type: 'button', text: 'Add to queue', onTap: function () { queue.push(p); menu = null; save(); kite.toast('Added to queue'); kite.invalidate(); } }
  ];
  var names = Object.keys(playlists);
  for (var i = 0; i < names.length; i++) (function (n) { btns.push({ type: 'button', text: 'Add to "' + n + '"', onTap: function () { if (playlists[n].indexOf(p) < 0) playlists[n].push(p); menu = null; save(); kite.toast('Added to ' + n); kite.invalidate(); } }); })(names[i]);
  if (menu.ctx == 'queue') btns.push({ type: 'button', text: 'Remove from queue', onTap: function () { queue.splice(menu.i, 1); if (menu.i < qi) qi--; else if (menu.i == qi) { if (voice >= 0) kite.audio.stop(voice); voice = -1; playing = false; qi = queue.length ? Math.min(qi, queue.length - 1) : -1; } menu = null; save(); kite.invalidate(); } });
  if (menu.ctx == 'playlist') btns.push({ type: 'button', text: 'Remove from playlist', onTap: function () { playlists[plName].splice(menu.i, 1); menu = null; save(); kite.invalidate(); } });
  btns.push({ type: 'button', variant: 'ghost', text: 'Cancel', onTap: function () { menu = null; kite.invalidate(); } });
  return { type: 'column', justify: 'end', padding: 12, bg: '#000000AA', children: [{ type: 'card', padding: 14, gap: 8, children: [{ type: 'text', text: title(p), bold: true, size: 15 }].concat(btns) }] };
}
function newPlDialog() {
  return { type: 'column', justify: 'center', padding: 24, bg: '#000000AA', children: [{ type: 'card', padding: 16, gap: 10, children: [
    { type: 'text', text: 'New playlist', bold: true, size: 16 },
    { type: 'input', id: 'plname', value: newPl, placeholder: 'Playlist name', onChange: function (v) { newPl = v; }, onSubmit: function (v) { newPl = v; makePl(); } },
    { type: 'row', gap: 8, justify: 'end', children: [{ type: 'button', text: 'Cancel', onTap: function () { newPl = null; kite.invalidate(); } }, { type: 'button', variant: 'primary', text: 'Create', onTap: makePl }] }
  ] }] };
}
function makePl() { var n = (newPl || '').trim(); if (!n) { kite.toast('Enter a name'); return; } if (!playlists[n]) playlists[n] = []; newPl = null; save(); kite.invalidate(); }

function render() {
  musicChrome();
  var main;
  if (tab == 'now') main = nowPlaying();
  else {
    var rows = tab == 'library' ? libraryList() : tab == 'queue' ? queueList() : tab == 'playlist' ? playlistView() : playlistsList();
    main = { type: 'column', children: [head(tab == 'playlist' ? plName : 'Music', qi >= 0 ? { type: 'button', variant: 'ghost', text: 'Now', onTap: function () { tab = 'now'; kite.invalidate(); } } : null), tabsBar(), { type: 'scroll', id: 'm-' + tab + plName, flex: 1, padding: [4, 12, 12, 12], gap: 4, children: rows }, miniPlayer()] };
  }
  if (menu) return { type: 'stack', children: [main, sheet()] };
  if (newPl !== null) return { type: 'stack', children: [main, newPlDialog()] };
  return main;
}
