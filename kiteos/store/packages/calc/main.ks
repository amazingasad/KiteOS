// Calculator: classic immediate-execution model.
var disp = '0', acc = null, op = null, fresh = true, expr = '';
function num() { return parseFloat(disp); }
function show(v) {
  if (!isFinite(v)) return 'Error';
  var s = String(Math.round(v * 1e10) / 1e10);
  return s.length > 12 ? v.toExponential(5) : s;
}
function apply() {
  if (acc == null || op == null) return;
  var b = num(), r = acc;
  if (op == '+') r = acc + b; else if (op == '-') r = acc - b; else if (op == '*') r = acc * b; else if (op == '/') r = b == 0 ? NaN : acc / b;
  disp = show(r); acc = isNaN(r) ? null : r;
}
function press(k) {
  if (disp == 'Error' && k != 'C') return;
  if (k >= '0' && k <= '9') {
    if (fresh) { disp = k; fresh = false; } else if (disp.length < 12) disp = disp == '0' ? k : disp + k;
  } else if (k == '.') {
    if (fresh) { disp = '0.'; fresh = false; } else if (disp.indexOf('.') < 0) disp += '.';
  } else if (k == 'C') { disp = '0'; acc = null; op = null; fresh = true; expr = ''; }
  else if (k == '+/-') { if (disp != '0') disp = disp.charAt(0) == '-' ? disp.substring(1) : '-' + disp; }
  else if (k == '%') { disp = show(num() / 100); fresh = true; }
  else if (k == '=') { apply(); expr = ''; op = null; acc = null; fresh = true; }
  else { if (op != null && !fresh) apply(); acc = num(); op = k; fresh = true; expr = show(acc) + ' ' + (k == '*' ? 'x' : k) ; }
  kite.invalidate();
}
function key(label, k, kind) {
  return { type: 'button', variant: kind == 'op' ? 'primary' : kind == 'fn' ? 'ghost' : 'normal', text: label, flex: 1, h: 56, onTap: function () { press(k); } };
}
function render() {
  var rows = [['C', '+/-', '%', '/'], ['7', '8', '9', '*'], ['4', '5', '6', '-'], ['1', '2', '3', '+'], ['0', '.', '=']];
  var labels = { '*': 'x', '/': '/' };
  var kids = [];
  for (var r = 0; r < rows.length; r++) {
    var cells = [];
    for (var c = 0; c < rows[r].length; c++) {
      var k = rows[r][c];
      cells.push(key(labels[k] || k, k, '+-*/='.indexOf(k) >= 0 ? 'op' : (k == 'C' || k == '+/-' || k == '%') ? 'fn' : 'num'));
    }
    kids.push({ type: 'row', gap: 8, children: cells });
  }
  return { type: 'column', padding: 12, gap: 8, children: [
    { type: 'column', flex: 1, justify: 'end', align: 'end', padding: [8, 8, 12, 8], children: [
      { type: 'text', text: expr, size: 14, color: 'subtext' },
      { type: 'text', text: disp, size: 46, bold: true }
    ] }
  ].concat(kids) };
}
