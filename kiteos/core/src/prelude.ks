// KiteOS app chrome (KaiOS 4.0 style): purple title bar with back circle, optional tab strip and
// a three-slot softkey bar. Every app gets it automatically; apps describe it from render():
//   kite.chrome({ title, soft: ['Back','SELECT','Next Tab'], tabs: [..], tab: 0, action: 'plus', hide: false })
// Hooks an app may define: onSoftkey('left'|'center'|'right') -> true if handled, onTab(i), onAction().
var __ch = null;
kite.chrome = function (o) { __ch = o; };

var __prevh = 96;
function __chh(c) {
  if (!c || c.hide) return 0;
  return 54 + (c.soft ? 42 : 0) + ((c.tabs && c.tabs.length) ? 38 : 0);
}
// kite.size is the content area (surface minus title bar, tabs and softkey bar); kite.full is the whole surface.
function __frame() {
  var v = null, c = {};
  for (var pass = 0; pass < 2; pass++) {
    kite.size.w = kite.full.w;
    kite.size.h = kite.full.h - __prevh;
    __ch = null;
    v = render();
    c = __ch || {};
    var h = __chh(c);
    if (h == __prevh) break;
    __prevh = h;
  }
  if (c.hide) return v;
  return __wrap(v, c);
}

function __soft(which) {
  var c = __ch || {};
  if (typeof onSoftkey == 'function') { if (onSoftkey(which)) return; }
  if (which == 'left') {
    var s = c.soft ? c.soft[0] : 'Back';
    if (s == 'Back' || s == 'Close' || s == 'Cancel' || s == 'Home') kite.emit('back');
  } else if (which == 'center') {
    kite.emit('select');
  } else if (which == 'right' && c.tabs && c.tabs.length) {
    __tab(1);
  }
}

function __tab(d) {
  var c = __ch || {};
  if (!c.tabs || !c.tabs.length) return false;
  var n = c.tabs.length;
  var i = ((c.tab || 0) + d + n) % n;
  if (typeof onTab == 'function') onTab(i);
  kite.invalidate();
  return true;
}
function __tabTo(i) { if (typeof onTab == 'function') onTab(i); kite.invalidate(); }

function __wrap(v, c) {
  var T = kite.theme;
  var kids = [];
  var title = c.title || __appname;
  var left = (c.back === false) ? { type: 'spacer', w: 38 } :
    { type: 'row', w: 38, h: 38, radius: 19, bg: '#9467EE', align: 'center', justify: 'center', onTap: function () { kite.emit('back'); }, children: [
      { type: 'icon', name: 'back', size: 22, color: 'white' }
    ] };
  var right = c.action ?
    { type: 'row', w: 38, h: 38, radius: 19, bg: '#9467EE', align: 'center', justify: 'center', onTap: function () { if (typeof onAction == 'function') onAction(); }, children: [
      { type: 'icon', name: c.action, size: 22, color: 'white' }
    ] } : { type: 'spacer', w: 38 };
  kids.push({ type: 'row', align: 'center', h: 54, padding: [0, 12, 0, 12], gap: 8, gradient: [T.title0, T.title1], children: [
    left,
    { type: 'text', text: title, size: 19, bold: true, color: 'white', flex: 1, textAlign: 'center' },
    right
  ] });
  if (c.tabs && c.tabs.length) {
    var tabs = [];
    for (var i = 0; i < c.tabs.length; i++) {
      (function (k) {
        var on = k == (c.tab || 0);
        tabs.push({ type: 'column', flex: 1, align: 'center', onTap: function () { __tabTo(k); }, children: [
          { type: 'text', text: c.tabs[k], size: 10.5, bold: on, wrap: false, color: on ? 'accent' : 'subtext', padding: [12, 1, 9, 1], textAlign: 'center' },
          { type: 'card', shadow: false, radius: 2, h: 3, w: 'fill', bg: on ? 'accent' : 'none', padding: 0, children: [] }
        ] });
      })(i);
    }
    kids.push({ type: 'row', bg: 'surface', children: tabs });
  }
  if (v && typeof v == 'object' && !v.flex) v.flex = 1;
  kids.push(v);
  if (c.soft) {
    var s = c.soft;
    kids.push({ type: 'row', align: 'center', h: 42, bg: T.bar, padding: [0, 14, 0, 14], children: [
      { type: 'text', text: s[0] || '', size: 12, bold: true, flex: 1, onTap: function () { __soft('left'); } },
      { type: 'text', text: s[1] || '', size: 12, bold: true, flex: 1, textAlign: 'center', color: 'accent', onTap: function () { __soft('center'); } },
      { type: 'text', text: s[2] || '', size: 12, bold: true, flex: 1, textAlign: 'right', onTap: function () { __soft('right'); } }
    ] });
  }
  return { type: 'column', bg: 'bg', children: kids };
}
