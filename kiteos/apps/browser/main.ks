// Browser: address bar + KiteOS web engine view. Local pages: kite:///apps/browser/home.html
var page = 0;
var addr = '';
var editing = false;
var title = '';
var bookmarks = [];
var HOME = 'kite:///apps/browser/home.html';

function onStart(args) {
  page = kite.web.create();
  bookmarks = kite.storage.get('bookmarks', []);
  var url = (args && args.url) ? args.url : kite.storage.get('last', HOME);
  addr = url;
  kite.web.navigate(page, url);
}
function onNewArgs(args) { if (args && args.url) { addr = args.url; kite.web.navigate(page, args.url); } }

function onBack() {
  var i = kite.web.info(page);
  if (editing) { editing = false; kite.invalidate(); return true; }
  if (i && i.canBack) { kite.web.back(page); return true; }
  return false;
}

function go(text) {
  editing = false;
  var t = text.trim();
  if (t == '') return;
  if (t.indexOf('.') < 0 && t.indexOf(':') < 0 && t.indexOf('/') < 0) t = 'kite:///apps/browser/home.html';
  addr = t;
  kite.web.navigate(page, t);
  kite.invalidate();
}

var lastUrl = '';
function onTick(dt) {
  var i = kite.web.info(page);
  if (i && i.url != lastUrl) {
    lastUrl = i.url;
    if (!editing) addr = i.url == 'about:blank' ? '' : i.url;
    if (i.url.indexOf('http') == 0 || i.url.indexOf('kite') == 0) kite.storage.set('last', i.url);
    kite.invalidate();
  }
  if (i && i.title != title) { title = i.title; kite.invalidate(); }
  if (i && i.loading) kite.invalidate();
}

function isMarked(u) { for (var i = 0; i < bookmarks.length; i++) if (bookmarks[i].url == u) return i; return -1; }
function toggleMark() {
  var i = kite.web.info(page);
  if (!i) return;
  var k = isMarked(i.url);
  if (k >= 0) bookmarks.splice(k, 1); else bookmarks.push({ url: i.url, title: i.title || i.url });
  kite.storage.set('bookmarks', bookmarks);
  kite.toast(k >= 0 ? 'Bookmark removed' : 'Bookmarked');
  kite.invalidate();
}

function render() {
  var i = kite.web.info(page) || { canBack: false, canForward: false, loading: false, url: '', scroll: 0, docHeight: 1 };
  var marked = isMarked(i.url) >= 0;
  var bar = { type: 'row', gap: 4, align: 'center', padding: [6, 6, 4, 6], children: [
    { type: 'button', variant: 'ghost', text: '<', disabled: !i.canBack, onTap: function () { kite.web.back(page); } },
    { type: 'button', variant: 'ghost', text: '>', disabled: !i.canForward, onTap: function () { kite.web.forward(page); } },
    { type: 'input', id: 'addr', flex: 1, value: addr, placeholder: 'Search or enter address',
      onChange: function (t) { addr = t; editing = true; kite.invalidate(); }, onSubmit: function (t) { go(t); } },
    { type: 'button', variant: 'ghost', text: i.loading ? 'x' : 'o', onTap: function () { if (i.loading) kite.web.stop(page); else kite.web.reload(page); } },
    { type: 'button', variant: marked ? 'primary' : 'ghost', text: '*', onTap: toggleMark }
  ] };
  var prog = { type: 'progress', value: i.loading ? 0.6 : 0, h: 3 };
  var kids = [bar, prog, { type: 'web', page: page, flex: 1, radius: 0 }];
  if (editing && bookmarks.length) {
    var rows = [];
    for (var b = 0; b < bookmarks.length; b++) {
      (function (bm) {
        rows.push({ type: 'row', gap: 8, align: 'center', padding: 8, onTap: function () { go(bm.url); }, children: [
          { type: 'icon', name: 'star', size: 14, color: 'accent' }, { type: 'column', flex: 1, children: [
            { type: 'text', text: bm.title.substring(0, 36), size: 12 }, { type: 'text', text: bm.url.substring(0, 44), size: 9, color: 'subtext' }] }] });
      })(bookmarks[b]);
    }
    return { type: 'stack', children: [{ type: 'column', children: kids },
      { type: 'column', children: [{ type: 'spacer', h: 48 }, { type: 'card', padding: 4, children: rows }] }] };
  }
  return { type: 'column', children: kids };
}
