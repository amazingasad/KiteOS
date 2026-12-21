// Media player: WAV music with a playlist and KMV1 video with audio-clocked frame pacing.
var tab = 'music';
var music = [], videos = [];
var cur = -1, voice = -1, playing = false, pos = 0, dur = 0, loop = false;
var vid = null, vsrc = '', vaud = -1, vplaying = false, vclock = 0, vpos = 0, showCtl = true, ctlT = 0;
var level = [0, 0, 0, 0, 0, 0, 0, 0];
var seed = 1;

function nice(n) { var i = n.lastIndexOf('.'); return (i > 0 ? n.substring(0, i) : n).split('_').join(' '); }
function scan() {
  music = []; videos = [];
  var m = kite.fs.list('/media/music');
  for (var i = 0; i < m.length; i++) if (m[i].toLowerCase().endsWith('.wav')) music.push({ path: '/media/music/' + m[i], title: nice(m[i]) });
  var v = kite.fs.list('/media/video');
  for (var j = 0; j < v.length; j++) if (v[j].toLowerCase().endsWith('.kmv')) videos.push({ path: '/media/video/' + v[j], title: nice(v[j]) });
}
function onStart() { scan(); }

function fmt(ms) { var s = Math.floor(ms / 1000); var m = Math.floor(s / 60); s = s % 60; return m + ':' + (s < 10 ? '0' : '') + s; }

function playTrack(i) {
  if (voice >= 0) kite.audio.stop(voice);
  if (music.length == 0) return;
  cur = (i + music.length) % music.length;
  voice = kite.audio.play(music[cur].path, { loop: loop });
  dur = kite.audio.duration(music[cur].path) || 0;
  playing = true; pos = 0;
  kite.invalidate();
}
function toggle() {
  if (cur < 0) { playTrack(0); return; }
  playing = !playing;
  kite.audio.pause(voice, !playing);
  kite.invalidate();
}
function stopMusic() { if (voice >= 0) kite.audio.stop(voice); voice = -1; playing = false; }

function openVideo(i) {
  closeVideo();
  vid = kite.video.open(videos[i].path);
  vaud = kite.video.audio(vid.id);
  if (vaud === null) vaud = -1;
  vplaying = true; vclock = 0; vpos = 0; showCtl = true; ctlT = 2.5;
  kite.video.frame(vid.id, 0);
  stopMusic();
  kite.invalidate();
}
function closeVideo() {
  if (vid) { if (vaud >= 0) kite.audio.stop(vaud); kite.video.close(vid.id); }
  vid = null; vaud = -1; vplaying = false;
}
function vToggle() {
  vplaying = !vplaying;
  if (vaud >= 0) kite.audio.pause(vaud, !vplaying);
  showCtl = true; ctlT = 2.5; kite.invalidate();
}
function vSeek(ms) {
  vclock = Math.max(0, Math.min(vid.duration - 1, ms)); vpos = vclock;
  if (vaud >= 0) kite.audio.seek(vaud, vclock);
  kite.video.frame(vid.id, vclock);
  kite.invalidate();
}
function onBack() {
  if (vid) { closeVideo(); kite.invalidate(); return true; }
  return false;
}
function onPause() { if (vid && vplaying) vToggle(); }

function onTick(dt) {
  if (tab == 'music' && playing && voice >= 0) {
    var inf = kite.audio.info(voice);
    if (!inf) { if (music.length > 1 || loop) playTrack(cur + 1); else { playing = false; voice = -1; pos = 0; } }
    else {
      pos = inf.pos; dur = inf.duration;
      for (var i = 0; i < 8; i++) { seed = (seed * 1103515245 + 12345) % 2147483648; var r = (seed % 1000) / 1000; level[i] = level[i] * 0.7 + (0.25 + 0.75 * Math.abs(Math.sin(pos / 230 + i * 1.3))) * r * 0.3; }
    }
    kite.invalidate();
  }
  if (vid) {
    if (vplaying) {
      if (vaud >= 0) { var ai = kite.audio.info(vaud); vclock = ai ? ai.pos : vclock + dt * 1000; }
      else vclock += dt * 1000;
      if (vclock >= vid.duration) { vclock = vid.duration - 1; vplaying = false; showCtl = true; }
      vpos = vclock;
      kite.video.frame(vid.id, vclock);
    }
    if (ctlT > 0) { ctlT -= dt; if (ctlT <= 0 && vplaying) showCtl = false; }
    kite.invalidate();
  }
}

function seekBar(value, max, cb) {
  return { type: 'slider', min: 0, max: Math.max(1, max), value: value, h: 26, onChange: cb };
}

function visual() {
  var S = Math.min(kite.size.w - 40, 150);
  var ops = [['rect_g', 0, 0, S, S, S * 0.12, '#8A6BFF', '#FF6B9A']];
  for (var i = 0; i < 8; i++) {
    var h = Math.max(4, level[i] * S * 0.9);
    ops.push(['rect', S * 0.1 + i * S * 0.105, S * 0.85 - h, S * 0.07, h, 3, '#FFFFFFDD']);
  }
  return { type: 'canvas', w: S, h: S, ops: ops };
}

function musicView() {
  var rows = [];
  for (var i = 0; i < music.length; i++) {
    (function (i) {
      rows.push({ type: 'row', gap: 10, align: 'center', padding: [6, 8], onTap: function () { playTrack(i); }, children: [
        { type: 'icon', name: i == cur && playing ? 'volume' : 'music', size: 18, color: i == cur ? 'accent' : 'subtext' },
        { type: 'text', text: music[i].title, flex: 1, size: 13, color: i == cur ? 'accent' : 'text' }
      ] });
    })(i);
  }
  var now = cur >= 0 ? music[cur].title : 'Nothing playing';
  return { type: 'column', children: [
    { type: 'column', align: 'center', gap: 6, padding: [4, 12, 6, 12], children: [
      visual(),
      { type: 'text', text: now, size: 15, bold: true, textAlign: 'center' },
      seekBar(pos, dur, function (v) { if (voice >= 0) { kite.audio.seek(voice, v); pos = v; kite.invalidate(); } }),
      { type: 'row', children: [{ type: 'text', text: fmt(pos), size: 10, color: 'subtext', flex: 1 }, { type: 'text', text: fmt(dur), size: 10, color: 'subtext' }] },
      { type: 'row', gap: 10, align: 'center', justify: 'center', children: [
        { type: 'button', variant: 'ghost', text: loop ? 'Loop on' : 'Loop', onTap: function () { loop = !loop; kite.invalidate(); } },
        { type: 'button', text: '<<', onTap: function () { playTrack(cur - 1); } },
        { type: 'button', variant: 'primary', text: playing ? 'Pause' : 'Play', onTap: toggle },
        { type: 'button', text: '>>', onTap: function () { playTrack(cur + 1); } }
      ] }
    ] },
    { type: 'scroll', flex: 1, padding: [0, 12, 10, 12], children: rows.length ? rows : [{ type: 'text', text: 'No audio found in /media/music', color: 'subtext' }] }
  ] };
}

function videoPlayer() {
  var W = kite.size.w, H = kite.size.h;
  var s = Math.min(W / vid.w, (H - 4) / vid.h);
  var w = vid.w * s, h = vid.h * s;
  var ops = [['rect', 0, 0, W, H, 0, '#000000'], ['image', 'video:' + vid.id, (W - w) / 2, (H - h) / 2, w, h, 0]];
  var layers = [{ type: 'canvas', w: W, h: H, ops: ops, onTap: function () { showCtl = !showCtl; ctlT = 2.5; kite.invalidate(); } }];
  if (showCtl) layers.push({ type: 'column', children: [
    { type: 'row', align: 'center', padding: 8, bg: '#000000AA', children: [
      { type: 'button', variant: 'ghost', text: '<', onTap: function () { closeVideo(); kite.invalidate(); } },
      { type: 'text', text: 'Video  ' + vid.w + 'x' + vid.h + ' @' + vid.fps + 'fps', size: 11, flex: 1 }] },
    { type: 'spacer', flex: 1 },
    { type: 'column', padding: 8, gap: 4, bg: '#000000AA', children: [
      seekBar(vpos, vid.duration, function (v) { vSeek(v); }),
      { type: 'row', align: 'center', gap: 8, justify: 'center', children: [
        { type: 'text', text: fmt(vpos), size: 10 },
        { type: 'button', text: '-5s', onTap: function () { vSeek(vpos - 5000); } },
        { type: 'button', variant: 'primary', text: vplaying ? 'Pause' : 'Play', onTap: function () { if (!vplaying && vpos >= vid.duration - 50) vSeek(0); vToggle(); } },
        { type: 'button', text: '+5s', onTap: function () { vSeek(vpos + 5000); } },
        { type: 'text', text: fmt(vid.duration), size: 10 }
      ] }
    ] }
  ] });
  return { type: 'stack', children: layers };
}

function videoList() {
  var rows = [];
  for (var i = 0; i < videos.length; i++) {
    (function (i) {
      rows.push({ type: 'card', padding: 10, onTap: function () { openVideo(i); }, children: [
        { type: 'row', gap: 10, align: 'center', children: [{ type: 'icon', name: 'video', size: 22, color: 'accent' }, { type: 'text', text: videos[i].title, flex: 1 }, { type: 'icon', name: 'play', size: 16 }] }
      ] });
    })(i);
  }
  return { type: 'scroll', flex: 1, padding: 12, gap: 8, children: rows.length ? rows : [{ type: 'text', text: 'No video found in /media/video', color: 'subtext' }] };
}

function render() {
  if (vid) return videoPlayer();
  return { type: 'column', children: [
    { type: 'row', gap: 6, align: 'center', padding: [10, 12, 4, 12], children: [
      { type: 'text', text: 'Media', size: 22, bold: true, flex: 1 },
      { type: 'button', variant: tab == 'music' ? 'primary' : 'ghost', text: 'Music', onTap: function () { tab = 'music'; kite.invalidate(); } },
      { type: 'button', variant: tab == 'video' ? 'primary' : 'ghost', text: 'Video', onTap: function () { tab = 'video'; kite.invalidate(); } }
    ] },
    tab == 'music' ? musicView() : videoList()
  ] };
}
