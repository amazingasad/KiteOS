// KaiBlocks: 10x20 falling-block puzzle. Swipe/D-pad/keys; Up or tap rotates, center softkey = rotate.
var W = 10, H = 20;
var SHAPES = {
  I: [[0,1],[1,1],[2,1],[3,1]], O: [[1,0],[2,0],[1,1],[2,1]], T: [[1,0],[0,1],[1,1],[2,1]],
  S: [[1,0],[2,0],[0,1],[1,1]], Z: [[0,0],[1,0],[1,1],[2,1]], J: [[0,0],[0,1],[1,1],[2,1]], L: [[2,0],[0,1],[1,1],[2,1]]
};
var COLS = { I: '#22D3EE', O: '#FACC15', T: '#A855F7', S: '#4ADE80', Z: '#EF4444', J: '#3B82F6', L: '#F97316' };
var NAMES = ['I', 'O', 'T', 'S', 'Z', 'J', 'L'];
var grid, cur, next, score, lines, level, best, state, acc, dragX = 0, dragY = 0, bag = [];
function onStart() { best = kite.storage.get('best', 0); reset(); }
function pick() {
  if (!bag.length) { bag = NAMES.slice(); for (var i = bag.length - 1; i > 0; i--) { var j = Math.floor(Math.random() * (i + 1)); var t = bag[i]; bag[i] = bag[j]; bag[j] = t; } }
  return bag.pop();
}
function reset() {
  grid = []; for (var y = 0; y < H; y++) { var r = []; for (var x = 0; x < W; x++) r.push(null); grid.push(r); }
  score = 0; lines = 0; level = 1; acc = 0; state = 'ready'; next = pick(); spawn();
}
function cells(p) {
  var out = [], c = SHAPES[p.t], n = p.t == 'I' ? 4 : p.t == 'O' ? 4 : 3;
  for (var i = 0; i < 4; i++) {
    var x = c[i][0], y = c[i][1];
    if (p.t != 'O') for (var r = 0; r < p.r; r++) { var nx = (n - 1) - y, ny = x; x = nx; y = ny; }
    out.push([p.x + x, p.y + y]);
  }
  return out;
}
function fits(p) {
  var cs = cells(p);
  for (var i = 0; i < 4; i++) { var x = cs[i][0], y = cs[i][1]; if (x < 0 || x >= W || y >= H) return false; if (y >= 0 && grid[y][x]) return false; }
  return true;
}
function spawn() {
  cur = { t: next, r: 0, x: 3, y: -1 }; next = pick();
  if (!fits(cur)) { state = 'over'; if (score > best) { best = score; kite.storage.set('best', best); } kite.vibrate(60); }
}
function tryMove(dx, dy, dr) {
  var p = { t: cur.t, r: (cur.r + dr) % 4, x: cur.x + dx, y: cur.y + dy };
  if (fits(p)) { cur = p; return true; }
  if (dr) { var kicks = [1, -1, 2, -2]; for (var i = 0; i < 4; i++) { p.x = cur.x + kicks[i]; if (fits(p)) { cur = p; return true; } } }
  return false;
}
function lock() {
  var cs = cells(cur);
  for (var i = 0; i < 4; i++) if (cs[i][1] >= 0) grid[cs[i][1]][cs[i][0]] = cur.t;
  var n = 0;
  for (var y = H - 1; y >= 0; y--) {
    var full = true; for (var x = 0; x < W; x++) if (!grid[y][x]) { full = false; break; }
    if (full) { grid.splice(y, 1); var r = []; for (var k = 0; k < W; k++) r.push(null); grid.unshift(r); n++; y++; }
  }
  if (n) { lines += n; score += [0, 100, 300, 500, 800][n] * level; level = 1 + Math.floor(lines / 10); kite.audio.tone(660 + n * 120, 90, 0.3); kite.vibrate(10); }
  spawn();
}
function drop() { if (!tryMove(0, 1, 0)) lock(); }
function hard() { var d = 0; while (tryMove(0, 1, 0)) d++; score += d * 2; lock(); }
function act(a) {
  if (state == 'over') return;
  if (state == 'ready') state = 'run';
  if (state == 'paused') return;
  if (a == 'L') tryMove(-1, 0, 0); else if (a == 'R') tryMove(1, 0, 0);
  else if (a == 'D') { drop(); score += 1; } else if (a == 'U') tryMove(0, 0, 1); else if (a == 'H') hard();
  kite.invalidate();
}
function onTick(dt) {
  if (state != 'run') return;
  acc += dt;
  var iv = Math.max(0.07, 0.8 - (level - 1) * 0.07), ch = false;
  while (acc >= iv) { acc -= iv; drop(); ch = true; if (state != 'run') break; }
  if (ch) kite.invalidate();
}
function onKey(e) {
  var k = e.key;
  if (k == 'ArrowLeft' || k == 'a') { act('L'); return true; }
  if (k == 'ArrowRight' || k == 'd') { act('R'); return true; }
  if (k == 'ArrowDown' || k == 's') { act('D'); return true; }
  if (k == 'ArrowUp' || k == 'w') { act('U'); return true; }
  if (k == ' ') { act('H'); return true; }
  return false;
}
function onSoftkey(k) {
  if (k == 'center') { if (state == 'over') { reset(); state = 'run'; } else if (state == 'paused') state = 'run'; else if (state == 'ready') state = 'run'; else act('U'); kite.invalidate(); return true; }
  if (k == 'right') { reset(); kite.invalidate(); return true; }
  return false;
}
var accX = 0;
function onPan(e) {
  if (e.phase == 'start') { dragX = 0; dragY = 0; accX = 0; return; }
  if (e.phase == 'move') {
    var cw = 28;
    while (e.dx - accX > cw) { accX += cw; act('R'); }
    while (accX - e.dx > cw) { accX -= cw; act('L'); }
    dragY = e.dy; dragX = e.dx;
  } else {
    if (dragY > 90 && Math.abs(dragY) > Math.abs(dragX)) act('H');
    else if (Math.abs(dragX) < 8 && Math.abs(dragY) < 8) act('U');
    dragX = 0; dragY = 0; accX = 0;
  }
}
function block(ops, x, y, c, col) { ops.push(['rect', x + 1, y + 1, c - 2, c - 2, c * 0.18, col]); }
function boardOps(S, c) {
  var ops = [['rect', 0, 0, S, S * 2, 12, '#1A1640']];
  for (var gx = 1; gx < W; gx++) ops.push(['rect', gx * c, 0, 1, H * c, 0, '#14FFFFFF']);
  for (var gy = 1; gy < H; gy++) ops.push(['rect', 0, gy * c, W * c, 1, 0, '#14FFFFFF']);
  for (var y = 0; y < H; y++) for (var x = 0; x < W; x++) if (grid[y][x]) block(ops, x * c, y * c, c, COLS[grid[y][x]]);
  if (state != 'over' && cur) {
    var g = { t: cur.t, r: cur.r, x: cur.x, y: cur.y };
    while (true) { var q = { t: g.t, r: g.r, x: g.x, y: g.y + 1 }; if (fits(q)) g = q; else break; }
    var gc = cells(g); for (var i = 0; i < 4; i++) if (gc[i][1] >= 0) ops.push(['rect', gc[i][0] * c + 2, gc[i][1] * c + 2, c - 4, c - 4, c * 0.18, '#33FFFFFF']);
    var cc = cells(cur); for (var j = 0; j < 4; j++) if (cc[j][1] >= 0) block(ops, cc[j][0] * c, cc[j][1] * c, c, COLS[cur.t]);
  }
  if (state != 'run') {
    ops.push(['rect', 0, 0, W * c, H * c, 12, '#99000000']);
    ops.push(['text', state == 'over' ? 'Game over' : state == 'paused' ? 'Paused' : 'Press START', W * c / 2, H * c / 2 - 12, 22, '#FFFFFF', 'center']);
  }
  return ops;
}
function pad(icon, a) { return { type: 'row', w: 60, h: 46, radius: 14, bg: 'raised', align: 'center', justify: 'center', onTap: function () { act(a); }, children: [{ type: 'icon', name: icon, size: 22 }] }; }
function render() {
  kite.chrome({ title: 'KaiBlocks', soft: ['Back', state == 'over' ? 'RESTART' : state == 'run' ? 'ROTATE' : 'START', 'Reset'] });
  var avail = kite.size.h - 120;
  var c = Math.floor(Math.min((kite.size.w - 24) / W, avail / H));
  var BW = c * W, BH = c * H;
  return { type: 'column', children: [
    { type: 'row', align: 'center', padding: [8, 16, 4, 16], children: [
      { type: 'text', text: 'Score: ' + score, size: 14, bold: true, flex: 1 },
      { type: 'text', text: 'Lines ' + lines + '  Level: ' + level, size: 14, bold: true }
    ] },
    { type: 'row', justify: 'center', children: [{ type: 'canvas', w: BW, h: BH, ops: boardOps(BW, c), onPan: onPan }] },
    { type: 'row', gap: 6, justify: 'center', padding: 6, children: [pad('back', 'L'), pad('down', 'D'), pad('forward', 'R'), pad('refresh', 'U')] }
  ] };
}
