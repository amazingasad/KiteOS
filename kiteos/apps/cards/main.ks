// Cards: Klondike solitaire (draw 1) and a High-Low streak game.
var mode = 'solitaire';
var stock = [], waste = [], found = [[], [], [], []], tab = [[], [], [], [], [], [], []];
var sel = null;
var moves = 0;
var undoStack = [];
var won = false;
var RANKS = ['', 'A', '2', '3', '4', '5', '6', '7', '8', '9', '10', 'J', 'Q', 'K'];
var SUITC = ['#E5484D', '#1B1D2E', '#E5484D', '#1B1D2E']; // hearts spades diamonds clubs order: 0 H,1 S,2 D,3 C
// high-low
var hlDeck = [], hlCur = null, hlStreak = 0, hlBest = 0, hlMsg = 'Will the next card be higher or lower?', hlOver = false;
var hlHistory = [];

function onStart() { hlBest = kite.storage.get('hlbest', 0); deal(); hlNew(); }

function shuffle(a) {
  for (var i = a.length - 1; i > 0; i--) { var j = Math.floor(Math.random() * (i + 1)); var t = a[i]; a[i] = a[j]; a[j] = t; }
  return a;
}
function deck() {
  var d = [];
  for (var s = 0; s < 4; s++) for (var r = 1; r <= 13; r++) d.push({ r: r, s: s, up: false });
  return shuffle(d);
}
function snapshot() { return JSON.stringify({ stock: stock, waste: waste, found: found, tab: tab, moves: moves }); }
function pushUndo() { undoStack.push(snapshot()); if (undoStack.length > 60) undoStack.shift(); }
function undo() {
  if (undoStack.length == 0) return;
  var o = JSON.parse(undoStack.pop());
  stock = o.stock; waste = o.waste; found = o.found; tab = o.tab; moves = o.moves; sel = null; won = false;
  kite.invalidate();
}

function deal() {
  var d = deck();
  stock = []; waste = []; found = [[], [], [], []]; tab = [[], [], [], [], [], [], []];
  for (var c = 0; c < 7; c++) for (var k = 0; k <= c; k++) { var card = d.pop(); card.up = (k == c); tab[c].push(card); }
  stock = d; sel = null; moves = 0; undoStack = []; won = false;
  kite.invalidate();
}

function red(c) { return c.s == 0 || c.s == 2; }
function canTab(card, col) {
  var t = tab[col];
  if (t.length == 0) return card.r == 13;
  var top = t[t.length - 1];
  return top.up && red(top) != red(card) && top.r == card.r + 1;
}
function canFound(card, f) {
  var p = found[f];
  if (p.length == 0) return card.r == 1 && card.s == f;
  return p[p.length - 1].r == card.r - 1 && card.s == f;
}
function checkWin() {
  var n = 0;
  for (var i = 0; i < 4; i++) n += found[i].length;
  if (n == 52) { won = true; kite.audio.tone(784, 250, 0.4); }
}

function selCards() {
  if (!sel) return [];
  if (sel.src == 'waste') return [waste[waste.length - 1]];
  if (sel.src == 'found') return [found[sel.col][found[sel.col].length - 1]];
  return tab[sel.col].slice(sel.idx);
}
function takeSel() {
  var cards = selCards();
  if (sel.src == 'waste') waste.pop();
  else if (sel.src == 'found') found[sel.col].pop();
  else {
    tab[sel.col].splice(sel.idx, cards.length);
    var t = tab[sel.col];
    if (t.length > 0) t[t.length - 1].up = true;
  }
  return cards;
}

function autoFound(card) { for (var f = 0; f < 4; f++) if (canFound(card, f)) return f; return -1; }

// geometry
function geo() {
  var W = kite.size.w - 8;
  var cw = Math.floor((W - 6 * 4) / 7);
  return { cw: cw, ch: Math.floor(cw * 1.4), gap: 4, x0: 4, y0: 4, ty: Math.floor(cw * 1.4) + 14, W: W };
}

function tapSol(e) {
  var g = geo();
  var x = e.lx, y = e.ly;
  var col = Math.floor((x - g.x0) / (g.cw + g.gap));
  if (col < 0 || col > 6) return;
  if (y < g.ty - 6) {
    // top row: stock(0) waste(1) foundations(3..6)
    if (col == 0) {
      pushUndo();
      if (stock.length > 0) { var c = stock.pop(); c.up = true; waste.push(c); moves++; }
      else if (waste.length > 0) { while (waste.length > 0) { var w = waste.pop(); w.up = false; stock.push(w); } }
      sel = null; kite.invalidate(); return;
    }
    if (col == 1) { if (waste.length == 0) return; if (sel && sel.src == 'waste') { tryAuto(); return; } sel = { src: 'waste' }; kite.invalidate(); return; }
    if (col >= 3) {
      var f = col - 3;
      if (sel) {
        var cards = selCards();
        if (cards.length == 1 && canFound(cards[0], f)) { pushUndo(); takeSel(); found[f].push(cards[0]); moves++; sel = null; checkWin(); kite.invalidate(); return; }
        sel = null; kite.invalidate(); return;
      }
      if (found[f].length > 0) { sel = { src: 'found', col: f }; kite.invalidate(); }
    }
    return;
  }
  // tableau
  var t = tab[col];
  var hitIdx = -1;
  var step = Math.min(Math.floor(g.ch * 0.32), Math.floor((kite.size.h - g.ty - g.ch - 70) / Math.max(1, 12)) + 8);
  for (var i = t.length - 1; i >= 0; i--) {
    var top = g.ty + i * (t[i].up ? step : Math.floor(step * 0.55));
    var yy = g.ty;
    var acc = 0;
    // recompute stacked offset
  }
  var yAcc = g.ty, tops = [];
  for (var j = 0; j < t.length; j++) { tops.push(yAcc); yAcc += t[j].up ? step : Math.floor(step * 0.55); }
  for (var k = t.length - 1; k >= 0; k--) {
    var h = (k == t.length - 1) ? g.ch : step;
    if (y >= tops[k] && y < tops[k] + h) { hitIdx = k; break; }
  }
  if (sel) {
    var cards2 = selCards();
    if (cards2.length > 0 && !(sel.src == 'tab' && sel.col == col) && canTab(cards2[0], col)) {
      pushUndo(); var mv = takeSel();
      for (var m = 0; m < mv.length; m++) tab[col].push(mv[m]);
      moves++; sel = null; kite.invalidate(); return;
    }
    if (sel.src == 'tab' && sel.col == col && hitIdx == sel.idx) { tryAuto(); return; }
    sel = null;
  }
  if (hitIdx >= 0 && t[hitIdx].up) sel = { src: 'tab', col: col, idx: hitIdx };
  else if (hitIdx >= 0 && hitIdx == t.length - 1) { pushUndo(); t[hitIdx].up = true; moves++; }
  else if (t.length == 0) sel = null;
  kite.invalidate();
}
function tryAuto() {
  var cards = selCards();
  if (cards.length == 1) {
    var f = autoFound(cards[0]);
    if (f >= 0) { pushUndo(); takeSel(); found[f].push(cards[0]); moves++; sel = null; checkWin(); kite.invalidate(); return; }
  }
  sel = null; kite.invalidate();
}

// ---- drawing -----------------------------------------------------------------
function suit(ops, s, cx, cy, r, col) {
  if (s == 0) { // heart
    ops.push(['circle', cx - r * 0.5, cy - r * 0.25, r * 0.55, col]);
    ops.push(['circle', cx + r * 0.5, cy - r * 0.25, r * 0.55, col]);
    ops.push(['poly', [cx - r * 1.02, cy - r * 0.05, cx + r * 1.02, cy - r * 0.05, cx, cy + r * 1.0], col]);
  } else if (s == 2) { // diamond
    ops.push(['poly', [cx, cy - r, cx + r * 0.75, cy, cx, cy + r, cx - r * 0.75, cy], col]);
  } else if (s == 1) { // spade
    ops.push(['circle', cx - r * 0.5, cy + r * 0.1, r * 0.55, col]);
    ops.push(['circle', cx + r * 0.5, cy + r * 0.1, r * 0.55, col]);
    ops.push(['poly', [cx - r * 1.02, cy - r * 0.1, cx + r * 1.02, cy - r * 0.1, cx, cy - r * 1.0], col]);
    ops.push(['poly', [cx, cy, cx + r * 0.35, cy + r * 1.0, cx - r * 0.35, cy + r * 1.0], col]);
  } else { // club
    ops.push(['circle', cx, cy - r * 0.5, r * 0.5, col]);
    ops.push(['circle', cx - r * 0.5, cy + r * 0.2, r * 0.5, col]);
    ops.push(['circle', cx + r * 0.5, cy + r * 0.2, r * 0.5, col]);
    ops.push(['poly', [cx, cy, cx + r * 0.3, cy + r * 1.0, cx - r * 0.3, cy + r * 1.0], col]);
  }
}
function drawCard(ops, card, x, y, cw, ch, selected, full) {
  if (!card.up) {
    ops.push(['rect', x, y, cw, ch, cw * 0.12, '#3E4AA8']);
    ops.push(['rect', x + 3, y + 3, cw - 6, ch - 6, cw * 0.08, '#5E6AD2']);
    ops.push(['icon', 'kite', x + cw / 2, y + ch / 2, cw * 0.4, '#FFFFFF66']);
    return;
  }
  var col = SUITC[card.s];
  ops.push(['rect', x, y, cw, ch, cw * 0.12, selected ? '#FFE9A8' : '#FBFBFF']);
  ops.push(['stroke', x, y, cw, ch, cw * 0.12, selected ? 2.5 : 1, selected ? '#FF9F43' : '#B8BCE0']);
  ops.push(['text', RANKS[card.r], x + 4, y + 3, cw * 0.28, col]);
  suit(ops, card.s, x + cw - cw * 0.2, y + cw * 0.2, cw * 0.11, col);
  if (full) suit(ops, card.s, x + cw / 2, y + ch * 0.62, cw * 0.26, col);
}
function slot(ops, x, y, cw, ch, label) {
  ops.push(['stroke', x, y, cw, ch, cw * 0.12, 1.5, '#8A90C8']);
  if (label) ops.push(['text', label, x + cw / 2, y + ch / 2 - 5, 10, '#8A90C8', 'center']);
}

function solOps(Wd, Ht) {
  var g = geo();
  var ops = [['rect', 0, 0, Wd, Ht, 14, '#1F7A5A']];
  var X = function (c) { return g.x0 + c * (g.cw + g.gap); };
  if (stock.length) drawCard(ops, { up: false }, X(0), g.y0, g.cw, g.ch, false, false);
  else slot(ops, X(0), g.y0, g.cw, g.ch, 'redeal');
  if (waste.length) drawCard(ops, waste[waste.length - 1], X(1), g.y0, g.cw, g.ch, sel && sel.src == 'waste', true);
  else slot(ops, X(1), g.y0, g.cw, g.ch, '');
  for (var f = 0; f < 4; f++) {
    var p = found[f];
    if (p.length) drawCard(ops, p[p.length - 1], X(3 + f), g.y0, g.cw, g.ch, sel && sel.src == 'found' && sel.col == f, true);
    else { slot(ops, X(3 + f), g.y0, g.cw, g.ch, ''); suit(ops, f, X(3 + f) + g.cw / 2, g.y0 + g.ch / 2, g.cw * 0.2, '#FFFFFF44'); }
  }
  var step = Math.min(Math.floor(g.ch * 0.32), Math.floor((kite.size.h - g.ty - g.ch - 70) / Math.max(1, 12)) + 8);
  for (var c = 0; c < 7; c++) {
    var t = tab[c];
    if (t.length == 0) { slot(ops, X(c), g.ty, g.cw, g.ch, ''); continue; }
    var y = g.ty;
    for (var i = 0; i < t.length; i++) {
      var isSel = sel && sel.src == 'tab' && sel.col == c && i >= sel.idx;
      drawCard(ops, t[i], X(c), y, g.cw, g.ch, isSel, i == t.length - 1 || !t[i].up ? true : false);
      y += t[i].up ? step : Math.floor(step * 0.55);
    }
  }
  return ops;
}

// ---- high-low ----------------------------------------------------------------
function hlNew() {
  hlDeck = deck(); hlStreak = 0; hlOver = false; hlHistory = [];
  hlCur = hlDeck.pop(); hlCur.up = true;
  hlMsg = 'Will the next card be higher or lower?';
}
function hlGuess(higher) {
  if (hlOver) return;
  if (hlDeck.length == 0) { hlDeck = deck(); }
  var nx = hlDeck.pop(); nx.up = true;
  hlHistory.push(hlCur);
  if (hlHistory.length > 5) hlHistory.shift();
  var ok = nx.r == hlCur.r ? true : (higher ? nx.r > hlCur.r : nx.r < hlCur.r);
  var tie = nx.r == hlCur.r;
  hlCur = nx;
  if (ok) {
    hlStreak++;
    hlMsg = tie ? 'Same rank - counts as a win. Streak ' + hlStreak : 'Correct! Streak ' + hlStreak;
    kite.audio.tone(600 + hlStreak * 20, 70, 0.25);
    if (hlStreak > hlBest) { hlBest = hlStreak; kite.storage.set('hlbest', hlBest); }
  } else { hlOver = true; hlMsg = 'Wrong - game over at streak ' + hlStreak; kite.audio.tone(180, 200, 0.3); }
  kite.invalidate();
}
function hlView() {
  var cw = 96, ch = 134;
  var ops = [];
  drawCard(ops, hlCur, 0, 0, cw, ch, false, true);
  var small = [];
  for (var i = 0; i < hlHistory.length; i++) drawCard(small, hlHistory[i], i * 34, 0, 30, 42, false, false);
  return { type: 'column', align: 'center', gap: 10, padding: 14, children: [
    { type: 'text', text: hlMsg, size: 13, textAlign: 'center' },
    { type: 'canvas', w: cw, h: ch, ops: ops },
    { type: 'row', gap: 12, children: [
      { type: 'button', variant: 'primary', text: 'Higher', disabled: hlOver, onTap: function () { hlGuess(true); } },
      { type: 'button', variant: 'primary', text: 'Lower', disabled: hlOver, onTap: function () { hlGuess(false); } }
    ] },
    { type: 'row', gap: 10, align: 'center', children: [
      { type: 'text', text: 'Streak ' + hlStreak, size: 15, bold: true }, { type: 'text', text: 'Best ' + hlBest, color: 'subtext' },
      { type: 'button', text: 'New', onTap: function () { hlNew(); kite.invalidate(); } }
    ] },
    { type: 'canvas', w: Math.max(40, hlHistory.length * 34), h: 44, ops: small }
  ] };
}

function onSoftkey(k) { if (k == 'center') { deal(); return true; } if (k == 'right') { undo(); return true; } return false; }
function render() {
  kite.chrome({ title: mode == 'solitaire' ? 'Solitaire' : 'High-Low', soft: ['Back', 'DEAL', 'Undo'] });
  var tabs = { type: 'row', gap: 6, align: 'center', padding: [6, 8, 4, 8], children: [
    { type: 'button', variant: mode == 'solitaire' ? 'primary' : 'ghost', text: 'Solitaire', onTap: function () { mode = 'solitaire'; kite.invalidate(); } },
    { type: 'button', variant: mode == 'highlow' ? 'primary' : 'ghost', text: 'High-Low', onTap: function () { mode = 'highlow'; kite.invalidate(); } },
    { type: 'spacer', flex: 1 }
  ] };
  if (mode == 'solitaire') {
    tabs.children.push({ type: 'text', text: moves + ' moves', size: 10, color: 'subtext' });
    tabs.children.push({ type: 'button', variant: 'ghost', text: 'Undo', onTap: undo });
    tabs.children.push({ type: 'button', variant: 'ghost', text: 'Deal', onTap: deal });
    var Wd = kite.size.w - 8, Ht = kite.size.h - 52;
    var body = { type: 'row', justify: 'center', children: [{ type: 'canvas', w: Wd, h: Ht, ops: solOps(Wd, Ht), onTap: tapSol }] };
    var base = { type: 'column', children: [tabs, body] };
    if (won) return { type: 'stack', children: [base, { type: 'column', justify: 'center', align: 'center', gap: 10, bg: '#0A0C1CCC', children: [
      { type: 'text', text: 'You won!', size: 28, bold: true, color: 'accent' }, { type: 'text', text: moves + ' moves', color: 'subtext' },
      { type: 'button', variant: 'primary', text: 'Deal again', onTap: deal }] }] };
    return base;
  }
  return { type: 'column', children: [tabs, hlView()] };
}
