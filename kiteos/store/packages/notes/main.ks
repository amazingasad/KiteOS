// Notes: list + editor, stored with kite.storage.
var notes = [];
var cur = -1;
function onStart() { var s = kite.storage.get('notes'); notes = s ? JSON.parse(s) : []; }
function save() { kite.storage.set('notes', JSON.stringify(notes)); }
function onBack() { if (cur >= 0) { if (notes[cur] && !notes[cur].text.trim()) notes.splice(cur, 1); cur = -1; save(); kite.invalidate(); return true; } return false; }
function title(n) { var l = n.text.split('\n')[0].trim(); return l ? l.substring(0, 40) : 'Empty note'; }
function render() {
  if (cur >= 0) {
    return { type: 'column', children: [
      { type: 'row', align: 'center', gap: 8, padding: [10, 12, 6, 12], children: [
        { type: 'button', variant: 'ghost', text: '<', onTap: onBack },
        { type: 'text', text: 'Note', size: 20, bold: true, flex: 1 },
        { type: 'button', variant: 'ghost', text: 'Delete', onTap: function () { notes.splice(cur, 1); cur = -1; save(); kite.invalidate(); } }
      ] },
      { type: 'input', id: 'editor', flex: 1, padding: 12, value: notes[cur].text, placeholder: 'Write something…', onChange: function (v) { notes[cur].text = v; notes[cur].t = kite.unix(); save(); } }
    ] };
  }
  var rows = [];
  for (var i = 0; i < notes.length; i++) {
    (function (i) {
      rows.push({ type: 'card', padding: 12, gap: 2, onTap: function () { cur = i; kite.invalidate(); }, children: [
        { type: 'text', text: title(notes[i]), size: 14 },
        { type: 'text', text: notes[i].text.length + ' characters', size: 11, color: 'subtext' }
      ] });
    })(i);
  }
  if (!rows.length) rows.push({ type: 'text', text: 'No notes yet. Tap + to write one.', color: 'subtext', padding: 16 });
  return { type: 'column', children: [
    { type: 'row', align: 'center', padding: [10, 12, 6, 12], children: [{ type: 'text', text: 'Notes', size: 22, bold: true, flex: 1 }, { type: 'button', variant: 'primary', text: '+ New', onTap: function () { notes.unshift({ text: '', t: kite.unix() }); cur = 0; kite.invalidate(); } }] },
    { type: 'scroll', flex: 1, padding: [4, 12, 12, 12], gap: 8, children: rows }
  ] };
}
