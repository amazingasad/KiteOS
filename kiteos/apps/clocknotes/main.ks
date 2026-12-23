// Clock & Notes: tabs Clock / Stopwatch / Timer / Notes (touch and D-pad).
var TABS = ['Clock', 'Stopwatch', 'Timer', 'Notes'];
var tab = 0;
var swRun = false, swStart = 0, swAcc = 0, laps = [];
var tmSet = 300, tmRun = false, tmEnd = 0, tmLeft = 300, ring = false;
var notes = [], cur = -1;
var ZONES = [['Local', 0], ['UTC', 0], ['Dhaka', 6], ['London', 0], ['New York', -5], ['Tokyo', 9]];
function onStart() { var s = kite.storage.get('notes', null); notes = s ? JSON.parse(s) : []; kite.every(100, tick); }
function save() { kite.storage.set('notes', JSON.stringify(notes)); }
function tick() {
  if (tmRun) {
    tmLeft = Math.max(0, Math.ceil((tmEnd - kite.now()) / 1000));
    if (tmLeft <= 0) { tmRun = false; ring = true; kite.audio.tone(880, 400, 0.6); kite.vibrate(200); }
  }
  if (tab == 0 || swRun || tmRun || ring) kite.invalidate();
}
function p2(n) { return (n < 10 ? '0' : '') + n; }
function swMs() { return swAcc + (swRun ? kite.now() - swStart : 0); }
function f(ms) { var t = Math.floor(ms / 10); return p2(Math.floor(t / 6000)) + ':' + p2(Math.floor(t / 100) % 60) + '.' + p2(t % 100); }
function mmss(s) { return p2(Math.floor(s / 60)) + ':' + p2(s % 60); }
function title(n) { var l = n.text.split('\n')[0].trim(); return l ? l.substring(0, 40) : 'Empty note'; }
function onTab(i) { if (cur >= 0) return; tab = i; kite.invalidate(); }
function onAction() { if (tab == 3) { notes.unshift({ text: '', t: kite.unix() }); cur = 0; save(); kite.invalidate(); } }
function onBack() {
  if (cur >= 0) { if (notes[cur] && !notes[cur].text.trim()) notes.splice(cur, 1); cur = -1; save(); kite.invalidate(); return true; }
  return false;
}
function swToggle() { if (swRun) { swAcc = swMs(); swRun = false; } else { swStart = kite.now(); swRun = true; } kite.invalidate(); }
function tmToggle() {
  if (ring) { ring = false; tmLeft = tmSet; }
  else if (tmRun) { tmRun = false; tmSet = tmLeft; }
  else { tmEnd = kite.now() + tmSet * 1000; tmLeft = tmSet; tmRun = true; }
  kite.invalidate();
}
function onSoftkey(k) {
  if (cur >= 0) { if (k == 'left') { onBack(); return true; } if (k == 'right') { notes.splice(cur, 1); cur = -1; save(); kite.invalidate(); return true; } return false; }
  if (k == 'center') { if (tab == 1) swToggle(); else if (tab == 2) tmToggle(); else if (tab == 3) onAction(); return true; }
  if (k == 'right') {
    if (tab == 1) { if (swRun) laps.push(swMs()); else { swAcc = 0; laps = []; } kite.invalidate(); return true; }
    if (tab == 2) { tmRun = false; ring = false; tmLeft = tmSet; kite.invalidate(); return true; }
  }
  return false;
}
function clockTab() {
  var u = kite.unix(), rows = [];
  var off = kite.tzOffset ? kite.tzOffset() : 0;
  for (var i = 1; i < ZONES.length; i++) {
    var t = Math.floor(u + ZONES[i][1] * 3600) % 86400;
    rows.push({ type: 'row', align: 'center', padding: [12, 18, 12, 18], bg: 'surface', children: [
      { type: 'text', text: ZONES[i][0], size: 15, flex: 1 },
      { type: 'text', text: p2(Math.floor(t / 3600)) + ':' + p2(Math.floor(t / 60) % 60), size: 20, bold: true }
    ] });
  }
  var lt = Math.floor(u + off * 60) % 86400;
  return { type: 'column', flex: 1, children: [
    { type: 'column', align: 'center', padding: [28, 0, 24, 0], gap: 4, children: [
      { type: 'text', text: p2(Math.floor(lt / 3600)) + ':' + p2(Math.floor(lt / 60) % 60) + ':' + p2(lt % 60), size: 54, bold: true },
      { type: 'text', text: 'Local time', size: 12, color: 'subtext' }
    ] },
    { type: 'scroll', flex: 1, gap: 2, children: rows }
  ] };
}
function swTab() {
  var lr = [];
  for (var i = laps.length - 1; i >= 0; i--) lr.push({ type: 'row', padding: [8, 18, 8, 18], children: [{ type: 'text', text: 'Lap ' + (i + 1), size: 13, color: 'subtext', flex: 1 }, { type: 'text', text: f(laps[i]), size: 14 }] });
  return { type: 'column', flex: 1, children: [
    { type: 'column', align: 'center', padding: 28, children: [{ type: 'text', text: f(swMs()), size: 48, bold: true }] },
    { type: 'row', gap: 10, justify: 'center', children: [
      { type: 'button', text: swRun ? 'Lap' : 'Reset', onTap: function () { onSoftkey('right'); } },
      { type: 'button', variant: 'primary', text: swRun ? 'Stop' : 'Start', onTap: swToggle }
    ] },
    { type: 'scroll', flex: 1, padding: 8, children: lr }
  ] };
}
function tmTab() {
  var adj = [['-1m', -60], ['-10s', -10], ['+10s', 10], ['+1m', 60]], chips = [];
  for (var i = 0; i < adj.length; i++) (function (a) { chips.push({ type: 'button', text: a[0], onTap: function () { if (!tmRun) { tmSet = Math.max(10, tmSet + a[1]); tmLeft = tmSet; kite.invalidate(); } } }); })(adj[i]);
  return { type: 'column', flex: 1, children: [
    { type: 'column', align: 'center', padding: 28, gap: 8, children: [
      { type: 'text', text: mmss(tmRun ? tmLeft : tmSet), size: 56, bold: true, color: ring ? 'danger' : 'text' },
      { type: 'progress', value: tmRun ? 1 - tmLeft / tmSet : 0, h: 6, w: 220 }
    ] },
    { type: 'row', gap: 6, justify: 'center', children: chips },
    { type: 'row', gap: 10, justify: 'center', padding: 16, children: [
      { type: 'button', text: 'Reset', onTap: function () { onSoftkey('right'); } },
      { type: 'button', variant: 'primary', text: tmRun ? 'Pause' : ring ? 'Dismiss' : 'Start', onTap: tmToggle }
    ] }
  ] };
}
function notesTab() {
  var rows = [];
  for (var i = 0; i < notes.length; i++) (function (i) {
    rows.push({ type: 'column', padding: [12, 18, 12, 18], gap: 2, bg: 'surface', onTap: function () { cur = i; kite.invalidate(); }, children: [
      { type: 'text', text: title(notes[i]), size: 14 },
      { type: 'text', text: notes[i].text.length + ' characters', size: 11, color: 'subtext' }
    ] });
  })(i);
  if (!rows.length) rows.push({ type: 'text', text: 'No notes yet. Press + to write one.', color: 'subtext', padding: 20 });
  return { type: 'scroll', flex: 1, gap: 2, children: rows };
}
function render() {
  if (cur >= 0) {
    kite.chrome({ title: 'Note', soft: ['Back', '', 'Delete'] });
    return { type: 'column', children: [{ type: 'input', id: 'editor', flex: 1, padding: 14, value: notes[cur].text, placeholder: 'Write something…', onChange: function (v) { notes[cur].text = v; notes[cur].t = kite.unix(); save(); } }] };
  }
  var c = ['', '', ''];
  if (tab == 1) c = ['Back', swRun ? 'STOP' : 'START', swRun ? 'Lap' : 'Reset'];
  else if (tab == 2) c = ['Back', tmRun ? 'PAUSE' : 'START', 'Reset'];
  else if (tab == 3) c = ['Back', 'NEW', ''];
  else c = ['Back', '', 'Next Tab'];
  kite.chrome({ title: 'Clock & Notes', tabs: TABS, tab: tab, action: tab == 3 ? 'plus' : undefined, soft: c });
  return { type: 'column', children: [tab == 0 ? clockTab() : tab == 1 ? swTab() : tab == 2 ? tmTab() : notesTab()] };
}
