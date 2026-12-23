// 2048 with sliding / merging / spawn animations. Swipe on the board or use the arrow keys.
var N = 4;
var tiles = [];
var nextId = 1;
var score = 0;
var best = 0;
var over = false;
var won = false;
var keepGoing = false;
var anim = 1;       // 0..1 slide progress
var spawnT = 1;     // 0..1 pop-in progress
var dragX = 0;
var dragY = 0;
var COL = {
  0: '#2B3060', 2: '#5E6AD2', 4: '#6F7DFF', 8: '#8A6BFF', 16: '#B06BFF', 32: '#E06BCF', 64: '#FF6B9A',
  128: '#FF8A5B', 256: '#FF9F43', 512: '#FFB347', 1024: '#FFC857', 2048: '#FFE066'
};

function onStart() {
  best = kite.storage.get('best', 0);
  var saved = kite.storage.get('game', null);
  if (saved && saved.tiles) {
    tiles = saved.tiles; score = saved.score; nextId = saved.nextId; over = !!saved.over; won = !!saved.won; keepGoing = !!saved.keep;
    for (var i = 0; i < tiles.length; i++) { tiles[i].pr = tiles[i].r; tiles[i].pc = tiles[i].c; tiles[i].merged = false; }
  } else newGame();
}

function save() {
  kite.storage.set('game', { tiles: tiles, score: score, nextId: nextId, over: over, won: won, keep: keepGoing });
  if (score > best) { best = score; kite.storage.set('best', best); }
}

function at(r, c) {
  for (var i = 0; i < tiles.length; i++) if (tiles[i].r == r && tiles[i].c == c) return tiles[i];
  return null;
}

function spawn() {
  var free = [];
  for (var r = 0; r < N; r++) for (var c = 0; c < N; c++) if (!at(r, c)) free.push([r, c]);
  if (free.length == 0) return;
  var p = free[Math.floor(Math.random() * free.length)];
  tiles.push({ id: nextId++, v: Math.random() < 0.9 ? 2 : 4, r: p[0], c: p[1], pr: p[0], pc: p[1], born: true, merged: false });
}

function newGame() {
  tiles = []; score = 0; over = false; won = false; keepGoing = false;
  spawn(); spawn();
  anim = 1; spawnT = 0;
  save();
  kite.invalidate();
}

function canMove() {
  if (tiles.length < N * N) return true;
  for (var r = 0; r < N; r++) for (var c = 0; c < N; c++) {
    var t = at(r, c);
    var rt = at(r, c + 1), dt = at(r + 1, c);
    if (rt && rt.v == t.v) return true;
    if (dt && dt.v == t.v) return true;
  }
  return false;
}

// dir: 0 left, 1 right, 2 up, 3 down
function move(dir) {
  if (over) return;
  var moved = false;
  var removed = [];
  for (var i = 0; i < tiles.length; i++) { tiles[i].pr = tiles[i].r; tiles[i].pc = tiles[i].c; tiles[i].born = false; tiles[i].merged = false; }
  for (var line = 0; line < N; line++) {
    var cells = [];
    for (var k = 0; k < N; k++) {
      var r = (dir < 2) ? line : (dir == 2 ? k : N - 1 - k);
      var c = (dir >= 2) ? line : (dir == 0 ? k : N - 1 - k);
      cells.push([r, c]);
    }
    var target = 0;
    var last = null;
    for (var k = 0; k < N; k++) {
      var t = at(cells[k][0], cells[k][1]);
      if (!t) continue;
      if (last && last.v == t.v && !last.merged) {
        last.v *= 2; last.merged = true; score += last.v;
        t.r = last.r; t.c = last.c; t.dead = true;
        removed.push(t);
        moved = true;
        if (last.v == 2048 && !won) { won = true; }
      } else {
        var nr = cells[target][0], nc = cells[target][1];
        if (nr != t.r || nc != t.c) moved = true;
        t.r = nr; t.c = nc;
        last = t;
        target++;
      }
    }
  }
  if (!moved) return;
  anim = 0;
  setTimeout(function () {
    var live = [];
    for (var i = 0; i < tiles.length; i++) if (!tiles[i].dead) live.push(tiles[i]);
    tiles = live;
  }, 130);
  spawn();
  spawnT = 0;
  if (!canMove()) over = true;
  save();
  kite.vibrate(6);
  kite.invalidate();
}

function onTick(dt) {
  var changed = false;
  if (anim < 1) { anim = Math.min(1, anim + dt / 0.12); changed = true; }
  if (spawnT < 1) { spawnT = Math.min(1, spawnT + dt / 0.2); changed = true; }
  if (changed) kite.invalidate();
}

function onKey(e) {
  var k = e.key;
  if (k == 'ArrowLeft' || k == 'a') { move(0); return true; }
  if (k == 'ArrowRight' || k == 'd') { move(1); return true; }
  if (k == 'ArrowUp' || k == 'w') { move(2); return true; }
  if (k == 'ArrowDown' || k == 's') { move(3); return true; }
  return false;
}

function onPan(e) {
  if (e.phase == 'start') { dragX = 0; dragY = 0; }
  else if (e.phase == 'move') { dragX = e.dx; dragY = e.dy; }
  else {
    var ax = Math.abs(dragX), ay = Math.abs(dragY);
    if (Math.max(ax, ay) > 22) {
      if (ax > ay) move(dragX < 0 ? 0 : 1); else move(dragY < 0 ? 2 : 3);
    }
    dragX = 0; dragY = 0;
  }
}

function ease(t) { return 1 - (1 - t) * (1 - t) * (1 - t); }

function boardOps(S) {
  var gap = S * 0.025;
  var cell = (S - gap * (N + 1)) / N;
  var ops = [['rect', 0, 0, S, S, S * 0.04, 'raised']];
  for (var r = 0; r < N; r++) for (var c = 0; c < N; c++)
    ops.push(['rect', gap + c * (cell + gap), gap + r * (cell + gap), cell, cell, cell * 0.14, '#1A1D3E55']);
  var e = ease(anim);
  var list = tiles.slice().sort(function (a, b) { return (a.dead ? 0 : 1) - (b.dead ? 0 : 1); });
  for (var i = 0; i < list.length; i++) {
    var t = list[i];
    var x = (t.pc + (t.c - t.pc) * e) * (cell + gap) + gap;
    var y = (t.pr + (t.r - t.pr) * e) * (cell + gap) + gap;
    var sc = 1;
    if (t.born) sc = ease(spawnT);
    else if (t.merged && anim >= 1) sc = 1;
    else if (t.merged) sc = 1 + 0.12 * Math.sin(anim * 3.14159);
    var w = cell * sc, off = (cell - w) / 2;
    var col = COL[t.v] || '#FFE066';
    ops.push(['rect', x + off, y + off, w, w, cell * 0.14, col]);
    var s = '' + t.v;
    var fs = (s.length <= 2 ? 0.42 : (s.length == 3 ? 0.34 : 0.27)) * cell * sc;
    ops.push(['text', s, x + cell / 2, y + cell / 2 - fs / 2, fs, t.v <= 4 ? '#EEF0FF' : '#2A1008', 'center']);
  }
  return ops;
}

function scoreBox(label, v) {
  return { type: 'card', padding: [6, 12], radius: 14, shadow: false, children: [
    { type: 'text', text: label, size: 9, color: 'subtext' },
    { type: 'text', text: '' + v, size: 16, bold: true }
  ] };
}

function onSoftkey(k) { if (k == 'center') { newGame(); return true; } return false; }
function render() {
  kite.chrome({ title: '2048 Tile', soft: ['Back', 'NEW GAME', ''] });
  var w = kite.size.w, h = kite.size.h;
  var S = Math.min(w - 24, h - 96);
  var kids = [
    { type: 'row', gap: 8, align: 'center', padding: [10, 12, 4, 12], children: [
      scoreBox('SCORE', score), { type: 'spacer', flex: 1 }, scoreBox('BEST', Math.max(best, score))
    ] },
    { type: 'row', justify: 'center', padding: [4, 0, 0, 0], children: [
      { type: 'canvas', w: S, h: S, ops: boardOps(S), onPan: onPan }
    ] },
    { type: 'text', text: 'Swipe to move. Merge equal tiles.', size: 11, color: 'subtext', textAlign: 'center', padding: 8 }
  ];
  var base = { type: 'column', children: kids };
  if (over || (won && !keepGoing)) {
    return { type: 'stack', children: [base, { type: 'column', justify: 'center', align: 'center', gap: 10, bg: '#0A0C1CCC', children: [
      { type: 'text', text: over ? 'Game over' : 'You made 2048!', size: 26, bold: true },
      { type: 'text', text: 'Score ' + score, color: 'subtext' },
      { type: 'row', gap: 8, children: [
        won && !over ? { type: 'button', text: 'Keep going', onTap: function () { keepGoing = true; save(); kite.invalidate(); } } : { type: 'spacer', w: 0 },
        { type: 'button', variant: 'primary', text: 'New game', onTap: newGame }
      ] }
    ] }] };
  }
  return base;
}
