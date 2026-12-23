// Ludo, 4 players (human or bot per seat). Roll 6 to leave base, capture by landing on a rival,
// stars and start squares are safe, exact roll needed to reach the centre.
var TRACK = [
  [1,6],[2,6],[3,6],[4,6],[5,6],[6,5],[6,4],[6,3],[6,2],[6,1],[6,0],[7,0],[8,0],
  [8,1],[8,2],[8,3],[8,4],[8,5],[9,6],[10,6],[11,6],[12,6],[13,6],[14,6],[14,7],[14,8],
  [13,8],[12,8],[11,8],[10,8],[9,8],[8,9],[8,10],[8,11],[8,12],[8,13],[8,14],[7,14],[6,14],
  [6,13],[6,12],[6,11],[6,10],[6,9],[5,8],[4,8],[3,8],[2,8],[1,8],[0,8],[0,7],[0,6]
];
var NAMES = ['Red', 'Green', 'Yellow', 'Blue'];
var COLS = ['#E5484D', '#30A46C', '#F5C84C', '#3E63DD'];
var LIGHT = ['#F7B7B9', '#A6E3C1', '#FBE9A8', '#B3C4F5'];
var BASEOFF = [[0, 0], [9, 0], [9, 9], [0, 9]];
var SLOTS = [[1.5, 1.5], [3.5, 1.5], [1.5, 3.5], [3.5, 3.5]];

var human = [true, false, false, false];
var pos = [];       // pos[color][token] = -1 base, 0..55 progress, 56 done
var turn = 0;
var phase = 'setup';
var dice = 1;
var rollT = 0;
var sixes = 0;
var msg = '';
var legalTok = [];
var mover = null;    // {c,t,pts,i,f}
var winner = [];
var botT = 0;
var lastCap = '';

function onStart() { phase = 'setup'; }

function startIdx(c) { return c * 13; }
function cell(c, p) {
  // continuous centre coordinates for colour c at progress p (p>=0)
  if (p <= 50) { var t = TRACK[(startIdx(c) + p) % 52]; return [t[0] + 0.5, t[1] + 0.5]; }
  var k = p - 51; // 0..5
  if (c == 0) return [1.5 + k, 7.5];
  if (c == 1) return [7.5, 1.5 + k];
  if (c == 2) return [13.5 - k, 7.5];
  return [7.5, 13.5 - k];
}
function trackIdx(c, p) { return (startIdx(c) + p) % 52; }
function isSafe(idx) { return idx % 13 == 0 || idx % 13 == 8; }
function tokenXY(c, t) {
  var p = pos[c][t];
  if (p < 0) return [SLOTS[t][0] + BASEOFF[c][0], SLOTS[t][1] + BASEOFF[c][1]];
  return cell(c, p);
}

function newGame() {
  pos = [];
  for (var c = 0; c < 4; c++) pos.push([-1, -1, -1, -1]);
  turn = 0; dice = 1; sixes = 0; winner = []; mover = null; lastCap = '';
  phase = 'roll';
  msg = NAMES[turn] + ' to roll';
  kite.invalidate();
}

function movable(c, d) {
  var out = [];
  for (var t = 0; t < 4; t++) {
    var p = pos[c][t];
    if (p == 56) continue;
    if (p < 0) { if (d == 6) out.push(t); }
    else if (p + d <= 56) out.push(t);
  }
  return out;
}

function capturable(c, p) {
  // would a token of colour c at progress p be hit by someone next turn? (rough danger score)
  if (p < 0 || p > 50) return 0;
  var idx = trackIdx(c, p);
  if (isSafe(idx)) return 0;
  var danger = 0;
  for (var o = 0; o < 4; o++) {
    if (o == c) continue;
    for (var t = 0; t < 4; t++) {
      var q = pos[o][t];
      if (q < 0 || q > 50) continue;
      var oi = trackIdx(o, q);
      var gap = (idx - oi + 52) % 52;
      if (gap >= 1 && gap <= 6) danger += 1;
    }
  }
  return danger;
}

function scoreMove(c, t, d) {
  var p = pos[c][t];
  var np = p < 0 ? 0 : p + d;
  var s = Math.random() * 3;
  if (np == 56) s += 100;
  if (p < 0) s += 35;
  if (np > 50 && np < 56) s += 22;
  if (np <= 50) {
    var idx = trackIdx(c, np);
    for (var o = 0; o < 4; o++) {
      if (o == c) continue;
      for (var u = 0; u < 4; u++) {
        var q = pos[o][u];
        if (q >= 0 && q <= 50 && trackIdx(o, q) == idx && !isSafe(idx)) s += 60 + q;
      }
    }
    if (isSafe(idx)) s += 12;
    s -= capturable(c, np) * 14;
    if (p >= 0) s += capturable(c, p) * 10; // running away from danger
  }
  s += np * 0.4;
  return s;
}

function rollDice() {
  if (phase != 'roll') return;
  phase = 'rolling'; rollT = 0.55;
  kite.audio.tone(300, 40, 0.2);
  kite.invalidate();
}

function afterRoll() {
  dice = 1 + Math.floor(Math.random() * 6);
  legalTok = movable(turn, dice);
  if (legalTok.length == 0) {
    msg = NAMES[turn] + ' rolled ' + dice + ' - no move';
    phase = 'pass'; botT = 0.9;
  } else if (!human[turn]) {
    var best = legalTok[0], bs = -1e9;
    for (var i = 0; i < legalTok.length; i++) { var sc = scoreMove(turn, legalTok[i], dice); if (sc > bs) { bs = sc; best = legalTok[i]; } }
    msg = NAMES[turn] + ' rolled ' + dice;
    startMove(turn, best, dice);
  } else if (legalTok.length == 1) {
    msg = 'You rolled ' + dice;
    startMove(turn, legalTok[0], dice);
  } else {
    phase = 'pick'; msg = NAMES[turn] + ': rolled ' + dice + ', pick a token';
  }
  kite.invalidate();
}

function startMove(c, t, d) {
  var p = pos[c][t];
  var pts = [];
  var from = p < 0 ? 0 : p + 1;
  var to = p < 0 ? 0 : p + d;
  if (p < 0) pts.push(cell(c, 0));
  else for (var q = from; q <= to; q++) pts.push(cell(c, q));
  var s = tokenXY(c, t);
  pts.unshift(s);
  mover = { c: c, t: t, pts: pts, f: 0, np: p < 0 ? 0 : p + d, d: d };
  phase = 'moving';
}

function finishMove() {
  var c = mover.c, t = mover.t, np = mover.np;
  pos[c][t] = np;
  var captured = false;
  if (np <= 50) {
    var idx = trackIdx(c, np);
    if (!isSafe(idx)) {
      for (var o = 0; o < 4; o++) {
        if (o == c) continue;
        for (var u = 0; u < 4; u++) {
          var q = pos[o][u];
          if (q >= 0 && q <= 50 && trackIdx(o, q) == idx) { pos[o][u] = -1; captured = true; lastCap = NAMES[c] + ' captured ' + NAMES[o]; kite.vibrate(25); kite.audio.tone(180, 120, 0.35); }
        }
      }
    }
  }
  var d = mover.d;
  mover = null;
  var done = 0;
  for (var k = 0; k < 4; k++) if (pos[c][k] == 56) done++;
  if (done == 4 && winner.indexOf(c) < 0) {
    winner.push(c);
    kite.audio.tone(880, 200, 0.4);
    if (winner.length >= 3) { phase = 'over'; msg = ''; kite.invalidate(); return; }
  }
  if (d == 6 || captured) { sixes = (d == 6) ? sixes + 1 : sixes; if (sixes >= 3) { sixes = 0; nextTurn(); return; } msg = NAMES[c] + ' rolls again'; phase = 'roll'; botT = 0.6; }
  else nextTurn();
  kite.invalidate();
}

function nextTurn() {
  sixes = 0;
  for (var i = 1; i <= 4; i++) {
    var c = (turn + i) % 4;
    if (winner.indexOf(c) < 0) { turn = c; break; }
  }
  phase = 'roll'; botT = 0.7;
  msg = NAMES[turn] + (human[turn] ? ', tap the dice' : ' is rolling');
}

function onTick(dt) {
  var ch = false;
  if (phase == 'rolling') {
    rollT -= dt; dice = 1 + Math.floor(Math.random() * 6); ch = true;
    if (rollT <= 0) afterRoll();
  } else if (phase == 'moving' && mover) {
    mover.f += dt * 9;
    ch = true;
    if (mover.f >= mover.pts.length - 1) finishMove();
  } else if (phase == 'pass') {
    botT -= dt;
    if (botT <= 0) { if (dice == 6 && false) {} nextTurn(); ch = true; }
  } else if (phase == 'roll' && !human[turn] && winner.indexOf(turn) < 0) {
    botT -= dt;
    if (botT <= 0) rollDice();
  }
  if (phase == 'pick') ch = true; // pulsing ring
  if (ch) kite.invalidate();
}

function boardSize() { return Math.min(kite.size.w - 10, kite.size.h - 84); }

function tapBoard(e) {
  if (phase != 'pick') return;
  var q = boardSize() / 15;
  var best = -1, bd = 1e9;
  for (var i = 0; i < legalTok.length; i++) {
    var xy = tokenXY(turn, legalTok[i]);
    var dx = xy[0] * q - e.lx, dy = xy[1] * q - e.ly;
    var dd = dx * dx + dy * dy;
    if (dd < bd) { bd = dd; best = legalTok[i]; }
  }
  if (best >= 0 && bd < q * q * 2.2) startMove(turn, best, dice);
  kite.invalidate();
}

function drawToken(ops, x, y, q, c, ring, stack) {
  ops.push(['circle', x, y + q * 0.06, q * 0.38, '#00000044']);
  ops.push(['circle', x, y, q * 0.38, '#FFFFFF']);
  ops.push(['circle', x, y, q * 0.3, COLS[c]]);
  ops.push(['circle', x - q * 0.08, y - q * 0.09, q * 0.09, '#FFFFFF88']);
  if (ring) ops.push(['ring', x, y, q * (0.46 + 0.05 * Math.sin(kite.now() / 120)), 2.5, '#FFFFFF']);
  if (stack > 1) ops.push(['text', '' + stack, x, y - q * 0.12, q * 0.34, '#FFFFFF', 'center']);
}

function boardOps(S) {
  var q = S / 15;
  var ops = [['rect', 0, 0, S, S, S * 0.03, '#F4F5FF']];
  // quadrants
  for (var c = 0; c < 4; c++) {
    var ox = BASEOFF[c][0] * q, oy = BASEOFF[c][1] * q;
    ops.push(['rect', ox, oy, q * 6, q * 6, q * 0.5, COLS[c]]);
    ops.push(['rect', ox + q * 0.9, oy + q * 0.9, q * 4.2, q * 4.2, q * 0.6, '#FFFFFFEE']);
    for (var t = 0; t < 4; t++) ops.push(['circle', (SLOTS[t][0] + BASEOFF[c][0]) * q, (SLOTS[t][1] + BASEOFF[c][1]) * q, q * 0.42, LIGHT[c]]);
  }
  // track
  for (var i = 0; i < 52; i++) {
    var t = TRACK[i];
    var col = '#FFFFFF';
    if (i % 13 == 0) col = COLS[i / 13];
    ops.push(['rect', t[0] * q + 0.5, t[1] * q + 0.5, q - 1, q - 1, q * 0.14, col]);
    ops.push(['stroke', t[0] * q + 0.5, t[1] * q + 0.5, q - 1, q - 1, q * 0.14, 0.8, '#C9CCE8']);
    if (i % 13 == 8) ops.push(['icon', 'star', (t[0] + 0.5) * q, (t[1] + 0.5) * q, q * 0.62, '#9AA0D0']);
  }
  // home columns
  for (var c2 = 0; c2 < 4; c2++) for (var k = 0; k < 5; k++) {
    var xy = cell(c2, 51 + k);
    ops.push(['rect', xy[0] * q - q / 2 + 0.5, xy[1] * q - q / 2 + 0.5, q - 1, q - 1, q * 0.14, COLS[c2]]);
  }
  // centre
  ops.push(['poly', [6 * q, 6 * q, 9 * q, 6 * q, 7.5 * q, 7.5 * q], COLS[1]]);
  ops.push(['poly', [9 * q, 6 * q, 9 * q, 9 * q, 7.5 * q, 7.5 * q], COLS[2]]);
  ops.push(['poly', [9 * q, 9 * q, 6 * q, 9 * q, 7.5 * q, 7.5 * q], COLS[3]]);
  ops.push(['poly', [6 * q, 9 * q, 6 * q, 6 * q, 7.5 * q, 7.5 * q], COLS[0]]);
  // tokens (group those on the same cell)
  var groups = {};
  for (var c3 = 0; c3 < 4; c3++) for (var t2 = 0; t2 < 4; t2++) {
    if (mover && mover.c == c3 && mover.t == t2) continue;
    var p = pos[c3][t2];
    var xy2 = tokenXY(c3, t2);
    var key = p < 0 ? 'b' + c3 + t2 : Math.round(xy2[0] * 2) + ',' + Math.round(xy2[1] * 2);
    if (!groups[key]) groups[key] = [];
    groups[key].push([c3, t2, xy2]);
  }
  var keys = Object.keys(groups);
  for (var g = 0; g < keys.length; g++) {
    var list = groups[keys[g]];
    var ring = false;
    if (phase == 'pick') for (var z = 0; z < list.length; z++) if (list[z][0] == turn && legalTok.indexOf(list[z][1]) >= 0) ring = true;
    var top = list[list.length - 1];
    drawToken(ops, top[2][0] * q, top[2][1] * q, q, top[0], ring, list.length);
  }
  if (mover) {
    var i0 = Math.min(Math.floor(mover.f), mover.pts.length - 2);
    var fr = mover.f - i0;
    var a = mover.pts[i0], b = mover.pts[i0 + 1];
    var x = a[0] + (b[0] - a[0]) * fr, y = a[1] + (b[1] - a[1]) * fr - Math.sin(fr * 3.14159) * 0.25;
    drawToken(ops, x * q, y * q, q * 1.1, mover.c, false, 1);
  }
  return ops;
}

function diceOps(size) {
  var ops = [['rect', 0, 0, size, size, size * 0.22, '#FFFFFF']];
  var pips = { 1: [[0.5, 0.5]], 2: [[0.28, 0.28], [0.72, 0.72]], 3: [[0.28, 0.28], [0.5, 0.5], [0.72, 0.72]], 4: [[0.28, 0.28], [0.72, 0.28], [0.28, 0.72], [0.72, 0.72]], 5: [[0.28, 0.28], [0.72, 0.28], [0.5, 0.5], [0.28, 0.72], [0.72, 0.72]], 6: [[0.28, 0.25], [0.72, 0.25], [0.28, 0.5], [0.72, 0.5], [0.28, 0.75], [0.72, 0.75]] };
  var p = pips[dice];
  for (var i = 0; i < p.length; i++) ops.push(['circle', p[i][0] * size, p[i][1] * size, size * 0.08, '#1B1D2E']);
  return ops;
}

function setupView() {
  var rows = [];
  for (var c = 0; c < 4; c++) {
    (function (c) {
      rows.push({ type: 'row', align: 'center', gap: 10, padding: 6, children: [
        { type: 'canvas', w: 22, h: 22, ops: [['circle', 11, 11, 10, COLS[c]]] },
        { type: 'text', text: NAMES[c], flex: 1, size: 15 },
        { type: 'button', variant: human[c] ? 'primary' : 'normal', text: human[c] ? 'Human' : 'Bot', onTap: function () { human[c] = !human[c]; kite.invalidate(); } }
      ] });
    })(c);
  }
  return { type: 'column', padding: 16, gap: 10, children: [
    { type: 'text', text: 'Choose who plays each colour.', color: 'subtext', size: 12 },
    { type: 'card', padding: 8, children: rows },
    { type: 'button', variant: 'primary', text: 'Start game', onTap: newGame }
  ] };
}

function onSoftkey(k) { if (k == 'right') { phase = 'setup'; kite.invalidate(); return true; } return false; }
function render() {
  kite.chrome({ title: 'Ludo', soft: ['Back', 'ROLL', 'Menu'] });
  if (phase == 'setup') return setupView();
  var S = boardSize();
  var tc = COLS[turn];
  var kids = [
    { type: 'row', align: 'center', gap: 8, padding: [6, 8, 2, 8], children: [
      { type: 'canvas', w: 12, h: 12, ops: [['circle', 6, 6, 6, tc]] },
      { type: 'text', text: phase == 'over' ? 'Game over' : (msg + (lastCap && phase != 'pick' ? '  - ' + lastCap : '')), size: 11, flex: 1 },
      { type: 'button', variant: 'ghost', text: 'Menu', onTap: function () { phase = 'setup'; kite.invalidate(); } }
    ] },
    { type: 'row', justify: 'center', children: [{ type: 'canvas', w: S, h: S, ops: boardOps(S), onTap: tapBoard }] }
  ];
  if (phase == 'roll' && human[turn]) {
    kids.push({ type: 'row', justify: 'center', padding: 2, children: [{ type: 'button', variant: 'primary', text: 'Roll dice', onTap: rollDice }] });
  } else {
    kids.push({ type: 'row', justify: 'center', padding: 2, children: [{ type: 'canvas', w: 30, h: 30, ops: diceOps(30) }] });
  }
  var base = { type: 'column', children: kids };
  if (phase == 'over') {
    var lines = [];
    for (var i = 0; i < winner.length; i++) lines.push({ type: 'text', text: (i + 1) + '. ' + NAMES[winner[i]], size: 18, color: i == 0 ? 'accent' : 'text' });
    return { type: 'stack', children: [base, { type: 'column', justify: 'center', align: 'center', gap: 8, bg: '#0A0C1CDD', children: [
      { type: 'text', text: 'Results', size: 26, bold: true }].concat(lines).concat([{ type: 'button', variant: 'primary', text: 'Play again', onTap: newGame }]) }] };
  }
  return base;
}
