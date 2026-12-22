// Clock: stopwatch with laps + countdown timer.
var tab = 'stopwatch';
var swRun = false, swStart = 0, swAcc = 0, laps = [];
var tmSet = 300, tmRun = false, tmEnd = 0, tmLeft = 300, ring = false;
function onStart() { kite.every(100, tick); }
function tick() {
  if (tmRun) {
    tmLeft = Math.max(0, Math.ceil((tmEnd - kite.now()) / 1000));
    if (tmLeft <= 0) { tmRun = false; ring = true; kite.audio.tone(880, 400, 0.6); kite.vibrate(200); kite.notify('Clock', 'Timer finished'); }
  }
  if (swRun || tmRun || ring) kite.invalidate();
}
function swMs() { return swAcc + (swRun ? kite.now() - swStart : 0); }
function f(ms) {
  var t = Math.floor(ms / 10), cs = t % 100, s = Math.floor(t / 100) % 60, m = Math.floor(t / 6000);
  return (m < 10 ? '0' : '') + m + ':' + (s < 10 ? '0' : '') + s + '.' + (cs < 10 ? '0' : '') + cs;
}
function mmss(s) { var m = Math.floor(s / 60), r = s % 60; return (m < 10 ? '0' : '') + m + ':' + (r < 10 ? '0' : '') + r; }
function tabs() {
  return { type: 'row', gap: 6, padding: [10, 12, 6, 12], children: [
    { type: 'button', variant: tab == 'stopwatch' ? 'primary' : 'normal', text: 'Stopwatch', flex: 1, onTap: function () { tab = 'stopwatch'; kite.invalidate(); } },
    { type: 'button', variant: tab == 'timer' ? 'primary' : 'normal', text: 'Timer', flex: 1, onTap: function () { tab = 'timer'; kite.invalidate(); } }
  ] };
}
function stopwatch() {
  var lr = [];
  for (var i = laps.length - 1; i >= 0; i--) lr.push({ type: 'row', gap: 8, padding: 4, children: [{ type: 'text', text: 'Lap ' + (i + 1), size: 12, color: 'subtext', flex: 1 }, { type: 'text', text: f(laps[i]), size: 13 }] });
  return { type: 'column', flex: 1, children: [
    { type: 'column', align: 'center', padding: 24, children: [{ type: 'text', text: f(swMs()), size: 44, bold: true }] },
    { type: 'row', gap: 10, justify: 'center', children: [
      { type: 'button', text: swRun ? 'Lap' : 'Reset', onTap: function () { if (swRun) laps.push(swMs()); else { swAcc = 0; laps = []; } kite.invalidate(); } },
      { type: 'button', variant: 'primary', text: swRun ? 'Stop' : 'Start', onTap: function () { if (swRun) { swAcc = swMs(); swRun = false; } else { swStart = kite.now(); swRun = true; } kite.invalidate(); } }
    ] },
    { type: 'scroll', flex: 1, padding: 12, children: lr }
  ] };
}
function timer() {
  var adj = [['-1m', -60], ['-10s', -10], ['+10s', 10], ['+1m', 60]], chips = [];
  for (var i = 0; i < adj.length; i++) (function (a) { chips.push({ type: 'button', text: a[0], onTap: function () { if (!tmRun) { tmSet = Math.max(10, tmSet + a[1]); tmLeft = tmSet; kite.invalidate(); } } }); })(adj[i]);
  return { type: 'column', flex: 1, children: [
    { type: 'column', align: 'center', padding: 24, gap: 6, children: [{ type: 'text', text: mmss(tmRun ? tmLeft : tmSet), size: 52, bold: true, color: ring ? 'danger' : 'text' }, { type: 'progress', value: tmRun ? 1 - tmLeft / tmSet : 0, h: 6, w: 220 }] },
    { type: 'row', gap: 6, justify: 'center', children: chips },
    { type: 'row', gap: 10, justify: 'center', padding: 16, children: [
      { type: 'button', text: 'Reset', onTap: function () { tmRun = false; ring = false; tmLeft = tmSet; kite.invalidate(); } },
      { type: 'button', variant: 'primary', text: tmRun ? 'Pause' : ring ? 'Dismiss' : 'Start', onTap: function () { if (ring) { ring = false; tmLeft = tmSet; } else if (tmRun) { tmRun = false; tmSet = tmLeft; } else { tmEnd = kite.now() + tmSet * 1000; tmLeft = tmSet; tmRun = true; } kite.invalidate(); } }
    ] }
  ] };
}
function render() { return { type: 'column', children: [tabs(), tab == 'stopwatch' ? stopwatch() : timer()] }; }
