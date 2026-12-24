// Calculator: expression entry with precedence (* / before + -), percent, backspace and D-pad/keyboard input.
var expr = '';
var shown = '0';
var last = '';
var err = false;

function isOp(c) { return c == '+' || c == '-' || c == '*' || c == '/'; }
function fmt(v) {
  if (!isFinite(v)) return 'Error';
  var s = String(Math.round(v * 1e10) / 1e10);
  return s.length > 14 ? v.toExponential(6) : s;
}
// Recursive descent: expr := term (('+'|'-') term)* ; term := unary (('*'|'/') unary)* ; unary := '-' unary | atom '%'*
function evaluate(src) {
  var i = 0;
  function peek() { return src.charAt(i); }
  function atom() {
    var s = i;
    while ((peek() >= '0' && peek() <= '9') || peek() == '.') i++;
    if (s == i) throw 'syntax';
    var v = parseFloat(src.substring(s, i));
    while (peek() == '%') { v = v / 100; i++; }
    return v;
  }
  function unary() { if (peek() == '-') { i++; return -unary(); } return atom(); }
  function term() {
    var v = unary();
    while (peek() == '*' || peek() == '/') { var o = peek(); i++; var r = unary(); v = o == '*' ? v * r : v / r; }
    return v;
  }
  function sum() {
    var v = term();
    while (peek() == '+' || peek() == '-') { var o = peek(); i++; var r = term(); v = o == '+' ? v + r : v - r; }
    return v;
  }
  var out = sum();
  if (i < src.length) throw 'syntax';
  return out;
}
function pretty(e) { return e.split('*').join(' x ').split('/').join(' / ').split('+').join(' + ').split('-').join(' - '); }

function press(k) {
  if (err && k != 'C') { expr = ''; err = false; }
  if (k == 'C') { expr = ''; shown = '0'; last = ''; err = false; }
  else if (k == 'B') { expr = expr.substring(0, expr.length - 1); shown = expr ? pretty(expr) : '0'; }
  else if (k == '=') {
    if (!expr) return;
    var e = expr;
    while (e && isOp(e.charAt(e.length - 1))) e = e.substring(0, e.length - 1);
    try {
      var v = evaluate(e);
      last = pretty(e) + ' =';
      shown = fmt(v);
      err = shown == 'Error';
      expr = err ? '' : shown;
      if (expr.indexOf('e') >= 0) expr = '';
    } catch (x) { shown = 'Error'; last = ''; err = true; expr = ''; }
  } else {
    if (isOp(k)) {
      if (!expr && k != '-') expr = '0';
      if (expr && isOp(expr.charAt(expr.length - 1))) expr = expr.substring(0, expr.length - 1);
    }
    if (k == '00' && !expr) k = '0';
    if (expr.length < 40) expr += k;
    shown = pretty(expr);
  }
  kite.invalidate();
}

function onKey(e) {
  var k = e.key;
  if ((k >= '0' && k <= '9') || k == '.' || k == '%') { press(k); return true; }
  if (k == '+' || k == '-' || k == '*' || k == '/') { press(k); return true; }
  if (k == 'x') { press('*'); return true; }
  if (k == 'Backspace') { press('B'); return true; }
  if (k == 'Escape' || k == 'c' || k == 'C') { press('C'); return true; }
  if (k == '=') { press('='); return true; }
  return false;
}
function onSoftkey(k) {
  if (k == 'center') { press('='); return true; }
  if (k == 'right') { press('C'); return true; }
  return false;
}

function btn(label, key, kind) {
  var bg = kind == 'op' ? 'accent' : kind == 'eq' ? '#F97316' : kind == 'fn' ? 'raised' : 'surface';
  var col = kind == 'op' || kind == 'eq' ? 'white' : 'text';
  return { type: 'row', flex: 1, align: 'center', justify: 'center', radius: 18, bg: bg, onTap: function () { press(key); }, children: [
    { type: 'text', text: label, size: 22, bold: true, color: col }
  ] };
}
function render() {
  kite.chrome({ title: 'Calculator', soft: ['Back', 'EQUALS', 'Clear'] });
  var rows = [
    [['C', 'C', 'fn'], ['DEL', 'B', 'fn'], ['/', '/', 'op'], ['x', '*', 'op']],
    [['7', '7'], ['8', '8'], ['9', '9'], ['-', '-', 'op']],
    [['4', '4'], ['5', '5'], ['6', '6'], ['+', '+', 'op']],
    [['1', '1'], ['2', '2'], ['3', '3'], ['=', '=', 'eq']],
    [['0', '0'], ['.', '.'], ['00', '00'], ['%', '%', 'fn']]
  ];
  var grid = [];
  for (var r = 0; r < rows.length; r++) {
    var cells = [];
    for (var c = 0; c < rows[r].length; c++) cells.push(btn(rows[r][c][0], rows[r][c][1], rows[r][c][2]));
    grid.push({ type: 'row', flex: 1, gap: 8, align: 'stretch', children: cells });
  }
  var big = shown.length > 12 ? 30 : shown.length > 9 ? 38 : 48;
  return { type: 'column', children: [
    { type: 'column', align: 'end', justify: 'end', padding: [10, 18, 10, 18], h: Math.max(90, kite.size.h * 0.22), gap: 4, children: [
      { type: 'text', text: last, size: 13, color: 'subtext', textAlign: 'right' },
      { type: 'text', text: shown, size: big, bold: true, textAlign: 'right' }
    ] },
    { type: 'column', flex: 1, gap: 8, padding: [4, 12, 12, 12], children: grid }
  ] };
}
