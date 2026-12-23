// Chess: human plays White against the native alpha-beta engine (kite.chess.*).
var fen = '';
var hist = [];
var board = [];
var sel = -1;
var legal = [];
var last = null;
var status = 'ongoing';
var thinking = false;
var level = 2;
var flipped = false;
var humanWhite = true;
var message = '';
var promoPending = null;

function onStart() {
  level = kite.storage.get('level', 2);
  newGame();
}

function newGame() {
  fen = kite.chess.start();
  hist = [];
  last = null; sel = -1; legal = [];
  thinking = false; message = ''; promoPending = null;
  refresh();
  if (!humanWhite) aiMove();
}

function parseFen(f) {
  var b = [];
  var rows = f.split(' ')[0].split('/');
  for (var r = 0; r < 8; r++) {
    var row = rows[r];
    for (var i = 0; i < row.length; i++) {
      var ch = row.charAt(i);
      if (ch >= '1' && ch <= '8') { var n = parseInt(ch); for (var k = 0; k < n; k++) b.push(''); }
      else b.push(ch);
    }
  }
  return b; // index 0 = a8
}

function refresh() {
  board = parseFen(fen);
  status = kite.chess.status(fen);
  legal = kite.chess.moves(fen);
  var turnWhite = fen.split(' ')[1] == 'w';
  if (status == 'checkmate') message = (turnWhite ? 'Black' : 'White') + ' wins by checkmate';
  else if (status == 'stalemate') message = 'Stalemate';
  else if (status == 'draw') message = 'Draw';
  else if (status == 'check') message = (turnWhite ? 'White' : 'Black') + ' is in check';
  else message = (turnWhite ? 'White' : 'Black') + ' to move';
  kite.invalidate();
}

function sqName(i) { return 'abcdefgh'.charAt(i % 8) + (8 - Math.floor(i / 8)); }
function sqIndex(name) { return (8 - parseInt(name.charAt(1))) * 8 + 'abcdefgh'.indexOf(name.charAt(0)); }
function isOver() { return status == 'checkmate' || status == 'stalemate' || status == 'draw'; }
function myTurn() { return (fen.split(' ')[1] == 'w') == humanWhite; }

function movesFrom(i) {
  var out = [];
  var n = sqName(i);
  for (var k = 0; k < legal.length; k++) if (legal[k].substring(0, 2) == n) out.push(legal[k]);
  return out;
}

function apply(uci) {
  var nf = kite.chess.move(fen, uci);
  if (!nf) return false;
  hist.push({ fen: fen, last: last });
  fen = nf;
  last = [sqIndex(uci.substring(0, 2)), sqIndex(uci.substring(2, 4))];
  sel = -1;
  refresh();
  kite.audio.tone(isOver() ? 330 : 520, 60, 0.25);
  return true;
}

function aiMove() {
  if (isOver()) return;
  thinking = true; kite.invalidate();
  setTimeout(function () {
    var r = kite.chess.best(fen, level);
    thinking = false;
    if (r) apply(r.move); else kite.invalidate();
  }, 60);
}

function tapBoard(e) {
  if (thinking || isOver() || !myTurn() || promoPending) return;
  var S = boardSize();
  var c = Math.floor(e.lx / (S / 8)), r = Math.floor(e.ly / (S / 8));
  if (c < 0 || c > 7 || r < 0 || r > 7) return;
  if (flipped) { c = 7 - c; r = 7 - r; }
  var i = r * 8 + c;
  var p = board[i];
  var mine = p != '' && ((p == p.toUpperCase()) == humanWhite);
  if (sel >= 0) {
    var cand = [];
    var from = sqName(sel), to = sqName(i);
    for (var k = 0; k < legal.length; k++) if (legal[k].substring(0, 4) == from + to) cand.push(legal[k]);
    if (cand.length == 1) { apply(cand[0]); if (!isOver()) aiMove(); return; }
    if (cand.length > 1) { promoPending = from + to; kite.invalidate(); return; }
  }
  if (mine) sel = i; else sel = -1;
  kite.invalidate();
}

function promote(ch) {
  var m = promoPending + ch;
  promoPending = null;
  apply(m);
  if (!isOver()) aiMove();
}

function undo() {
  if (thinking || hist.length == 0) return;
  var n = hist.length >= 2 ? 2 : 1;
  for (var k = 0; k < n; k++) { var h = hist.pop(); fen = h.fen; last = h.last; }
  sel = -1; promoPending = null;
  refresh();
}

function boardSize() { return Math.min(kite.size.w - 16, kite.size.h - 96); }

// ---- piece drawing (vector) -------------------------------------------------
function piece(ops, t, cx, cy, s, white) {
  var fill = white ? '#F6F1E4' : '#1B1D2E';
  var edge = white ? '#2A2D45' : '#C8CCF0';
  var u = s / 100;
  var L = function (name, pts) { ops.push(['poly', pts, fill]); };
  var base = function () {
    ops.push(['rect', cx - 30 * u, cy + 28 * u, 60 * u, 9 * u, 4 * u, fill]);
    ops.push(['stroke', cx - 30 * u, cy + 28 * u, 60 * u, 9 * u, 4 * u, 1.2, edge]);
  };
  var tl = t.toLowerCase();
  if (tl == 'p') {
    ops.push(['circle', cx, cy - 16 * u, 13 * u, fill]);
    ops.push(['ring', cx, cy - 16 * u, 13 * u, 1.3, edge]);
    ops.push(['poly', [cx - 10 * u, cy - 4 * u, cx + 10 * u, cy - 4 * u, cx + 20 * u, cy + 28 * u, cx - 20 * u, cy + 28 * u], fill]);
    base();
  } else if (tl == 'r') {
    ops.push(['rect', cx - 22 * u, cy - 30 * u, 44 * u, 16 * u, 3 * u, fill]);
    ops.push(['rect', cx - 16 * u, cy - 16 * u, 32 * u, 44 * u, 2 * u, fill]);
    ops.push(['rect', cx - 7 * u, cy - 30 * u, 14 * u, 7 * u, 0, edge]);
    base();
  } else if (tl == 'n') {
    ops.push(['poly', [cx - 24 * u, cy + 28 * u, cx - 16 * u, cy - 4 * u, cx - 28 * u, cy - 6 * u, cx - 6 * u, cy - 36 * u, cx + 14 * u, cy - 34 * u, cx + 26 * u, cy - 6 * u, cx + 24 * u, cy + 28 * u], fill]);
    ops.push(['circle', cx + 4 * u, cy - 20 * u, 3.5 * u, edge]);
    base();
  } else if (tl == 'b') {
    ops.push(['circle', cx, cy - 26 * u, 6 * u, fill]);
    ops.push(['poly', [cx, cy - 22 * u, cx + 18 * u, cy + 2 * u, cx + 22 * u, cy + 28 * u, cx - 22 * u, cy + 28 * u, cx - 18 * u, cy + 2 * u], fill]);
    ops.push(['line', cx + 2 * u, cy - 16 * u, cx + 10 * u, cy - 6 * u, 2.5 * u, edge]);
    base();
  } else if (tl == 'q') {
    ops.push(['poly', [cx - 28 * u, cy - 22 * u, cx - 14 * u, cy - 4 * u, cx, cy - 30 * u, cx + 14 * u, cy - 4 * u, cx + 28 * u, cy - 22 * u, cx + 22 * u, cy + 28 * u, cx - 22 * u, cy + 28 * u], fill]);
    ops.push(['circle', cx - 28 * u, cy - 24 * u, 4 * u, fill]);
    ops.push(['circle', cx, cy - 32 * u, 4.5 * u, fill]);
    ops.push(['circle', cx + 28 * u, cy - 24 * u, 4 * u, fill]);
    base();
  } else if (tl == 'k') {
    ops.push(['rect', cx - 3 * u, cy - 40 * u, 6 * u, 20 * u, 2 * u, fill]);
    ops.push(['rect', cx - 10 * u, cy - 34 * u, 20 * u, 6 * u, 2 * u, fill]);
    ops.push(['poly', [cx - 24 * u, cy - 14 * u, cx + 24 * u, cy - 14 * u, cx + 22 * u, cy + 28 * u, cx - 22 * u, cy + 28 * u], fill]);
    ops.push(['line', cx - 24 * u, cy - 14 * u, cx + 24 * u, cy - 14 * u, 1.3, edge]);
    base();
  }
}

function boardOps(S) {
  var q = S / 8;
  var ops = [];
  var light = '#D9DCFF', dark = '#6F7DFF';
  var th = kite.theme;
  var sa = '#FFB34788';
  for (var r = 0; r < 8; r++) for (var c = 0; c < 8; c++) {
    var vr = flipped ? 7 - r : r, vc = flipped ? 7 - c : c;
    var i = vr * 8 + vc;
    var isDark = (r + c) % 2 == 1;
    ops.push(['rect', c * q, r * q, q, q, 0, isDark ? dark : light]);
    if (last && (last[0] == i || last[1] == i)) ops.push(['rect', c * q, r * q, q, q, 0, '#FFE06688']);
    if (sel == i) ops.push(['rect', c * q, r * q, q, q, 0, sa]);
  }
  for (var r = 0; r < 8; r++) for (var c = 0; c < 8; c++) {
    var vr = flipped ? 7 - r : r, vc = flipped ? 7 - c : c;
    var i = vr * 8 + vc;
    if (board[i] != '') {
      var p = board[i];
      piece(ops, p, c * q + q / 2, r * q + q / 2 + q * 0.04, q * 0.9, p == p.toUpperCase());
    }
  }
  if (sel >= 0) {
    var mv = movesFrom(sel);
    for (var k = 0; k < mv.length; k++) {
      var t = sqIndex(mv[k].substring(2, 4));
      var tr = Math.floor(t / 8), tc = t % 8;
      var dr = flipped ? 7 - tr : tr, dc = flipped ? 7 - tc : tc;
      if (board[t] != '') ops.push(['ring', dc * q + q / 2, dr * q + q / 2, q * 0.45, 3, '#FF7A59']);
      else ops.push(['circle', dc * q + q / 2, dr * q + q / 2, q * 0.13, '#1B1D2E88']);
    }
  }
  for (var f = 0; f < 8; f++) {
    var fc = flipped ? 7 - f : f;
    ops.push(['text', 'abcdefgh'.charAt(fc), f * q + q - 8, S - 10, 8, '#1B1D2E99']);
    ops.push(['text', '' + (flipped ? f + 1 : 8 - f), 3, f * q + 3, 8, '#1B1D2E99']);
  }
  return ops;
}

function onSoftkey(k) { if (k == 'center') { humanWhite = true; newGame(); return true; } if (k == 'right') { undo(); return true; } return false; }
function render() {
  kite.chrome({ title: 'Chess', soft: ['Back', 'NEW GAME', 'Undo'] });
  var S = boardSize();
  var kids = [
    { type: 'row', align: 'center', gap: 6, padding: [8, 10, 2, 10], children: [
      { type: 'text', text: message + (thinking ? ' (thinking...)' : ''), size: 13, flex: 1, color: isOver() ? 'accent' : 'text' },
      { type: 'button', variant: 'ghost', text: 'Lv ' + level, onTap: function () { level = level % 4 + 1; kite.storage.set('level', level); kite.invalidate(); } },
      { type: 'button', variant: 'ghost', text: 'Flip', onTap: function () { flipped = !flipped; kite.invalidate(); } }
    ] },
    { type: 'row', justify: 'center', children: [{ type: 'canvas', w: S, h: S, radius: 10, ops: boardOps(S), onTap: tapBoard }] },
    { type: 'row', justify: 'center', gap: 8, padding: 8, children: [
      { type: 'button', text: 'Undo', onTap: undo },
      { type: 'button', variant: 'primary', text: 'New game', onTap: function () { humanWhite = true; newGame(); } },
      { type: 'button', text: 'Play Black', onTap: function () { humanWhite = false; flipped = true; newGame(); } }
    ] }
  ];
  var base = { type: 'column', children: kids };
  if (promoPending) {
    var white = fen.split(' ')[1] == 'w';
    var opts = ['q', 'r', 'b', 'n'];
    var btns = [];
    for (var i = 0; i < 4; i++) {
      (function (ch) {
        var ops = [];
        piece(ops, white ? ch.toUpperCase() : ch, 26, 26, 46, white);
        btns.push({ type: 'canvas', w: 52, h: 52, radius: 14, bg: '#6F7DFF', ops: ops, onTap: function () { promote(ch); } });
      })(opts[i]);
    }
    return { type: 'stack', children: [base, { type: 'column', justify: 'center', align: 'center', gap: 10, bg: '#0A0C1CCC', children: [
      { type: 'text', text: 'Promote to', size: 18, bold: true }, { type: 'row', gap: 8, children: btns }] }] };
  }
  return base;
}
