// Snake Classic: 16x16 board, swipe / D-pad / arrow keys, speeds up as you grow.
var N = 16;
var snake = [], dir = 1, queue = [], food = null, score = 0, best = 0, state = 'ready', acc = 0;
var dx = 0, dy = 0;
function onStart() { var b = kite.storage.get('best'); best = b ? parseInt(b) : 0; reset(); }
function reset() {
  snake = [[5, 8], [4, 8], [3, 8]]; dir = 1; queue = []; score = 0; acc = 0; state = 'ready';
  placeFood();
}
function placeFood() {
  for (var t = 0; t < 400; t++) {
    var x = Math.floor(Math.random() * N), y = Math.floor(Math.random() * N), ok = true;
    for (var i = 0; i < snake.length; i++) if (snake[i][0] == x && snake[i][1] == y) { ok = false; break; }
    if (ok) { food = [x, y]; return; }
  }
  food = null;
}
function turn(d) {
  var cur = queue.length ? queue[queue.length - 1] : dir;
  if (state == 'ready' && queue.length == 0 && d != (dir + 2) % 4) { dir = d; state = 'run'; kite.invalidate(); return; }
  if (d == cur || (d + 2) % 4 == cur) return;
  if (queue.length < 3) queue.push(d);
  if (state == 'ready') state = 'run';
  kite.invalidate();
}
function step() {
  if (queue.length) dir = queue.shift();
  var h = snake[0], nx = h[0] + (dir == 1 ? 1 : dir == 3 ? -1 : 0), ny = h[1] + (dir == 2 ? 1 : dir == 0 ? -1 : 0);
  var grow = food && nx == food[0] && ny == food[1];
  var body = grow ? snake.length : snake.length - 1;
  var dead = nx < 0 || ny < 0 || nx >= N || ny >= N;
  for (var i = 0; i < body && !dead; i++) if (snake[i][0] == nx && snake[i][1] == ny) dead = true;
  if (dead) {
    state = 'over';
    if (score > best) { best = score; kite.storage.set('best', String(best)); }
    kite.vibrate(60); kite.audio.tone(180, 250, 0.4);
    return;
  }
  snake.unshift([nx, ny]);
  if (grow) { score += 10; placeFood(); kite.audio.tone(720, 50, 0.3); } else snake.pop();
}
function onTick(dt) {
  if (state != 'run') return;
  acc += dt;
  var iv = Math.max(0.07, 0.16 - snake.length * 0.0018);
  var moved = false;
  while (acc >= iv) { acc -= iv; step(); moved = true; if (state != 'run') break; }
  if (moved) kite.invalidate();
}
function onKey(e) {
  var k = e.key;
  if (k == 'ArrowUp' || k == 'w') { turn(0); return true; }
  if (k == 'ArrowRight' || k == 'd') { turn(1); return true; }
  if (k == 'ArrowDown' || k == 's') { turn(2); return true; }
  if (k == 'ArrowLeft' || k == 'a') { turn(3); return true; }
  return false;
}
function onSoftkey(k) {
  if (k == 'center') {
    if (state == 'over') reset();
    else if (state == 'run') state = 'paused';
    else state = 'run';
    kite.invalidate();
    return true;
  }
  return false;
}
function onPan(e) {
  if (e.phase == 'start') { dx = 0; dy = 0; }
  else if (e.phase == 'move') { dx = e.dx; dy = e.dy; if (Math.max(Math.abs(dx), Math.abs(dy)) > 24) { if (Math.abs(dx) > Math.abs(dy)) turn(dx > 0 ? 1 : 3); else turn(dy > 0 ? 2 : 0); dx = 0; dy = 0; } }
}
function boardOps(S) {
  var c = S / N, ops = [['rect', 0, 0, S, S, 14, '#16301F']];
  for (var y = 0; y < N; y++) for (var x = 0; x < N; x++) if ((x + y) % 2 == 0) ops.push(['rect', x * c, y * c, c, c, 0, '#1B3A26']);
  if (food) ops.push(['circle', food[0] * c + c / 2, food[1] * c + c / 2, c * 0.38, '#EF4444']);
  for (var i = snake.length - 1; i >= 0; i--) ops.push(['rect', snake[i][0] * c + 1, snake[i][1] * c + 1, c - 2, c - 2, c * 0.28, i == 0 ? '#4ADE80' : '#22C55E']);
  if (state != 'run') {
    ops.push(['rect', 0, 0, S, S, 14, '#99000000']);
    ops.push(['text', state == 'over' ? 'Game over' : state == 'paused' ? 'Paused' : 'Swipe to start', S / 2, S / 2 - 14, 26, '#FFFFFF', 'center']);
  }
  return ops;
}
function pad(label, d) {
  return { type: 'row', w: 64, h: 52, radius: 16, bg: 'raised', align: 'center', justify: 'center', onTap: function () { turn(d); }, children: [{ type: 'icon', name: label, size: 24 }] };
}
function render() {
  kite.chrome({ title: 'Snake Classic', soft: ['Back', state == 'run' ? 'PAUSE' : state == 'over' ? 'RESTART' : 'START', ''] });
  var S = Math.min(kite.size.w - 24, kite.size.h - 190);
  return { type: 'column', children: [
    { type: 'row', align: 'center', padding: [10, 16, 4, 16], children: [
      { type: 'text', text: 'Score: ' + score, size: 15, bold: true, flex: 1 }, { type: 'text', text: 'Best: ' + best, size: 15, bold: true }
    ] },
    { type: 'row', justify: 'center', children: [{ type: 'canvas', w: S, h: S, ops: boardOps(S), onPan: onPan, onTap: function () { onSoftkey('center'); } }] },
    { type: 'column', align: 'center', gap: 6, padding: 8, children: [
      pad('up', 0),
      { type: 'row', gap: 6, children: [pad('back', 3), pad('down', 2), pad('forward', 1)] }
    ] }
  ] };
}
