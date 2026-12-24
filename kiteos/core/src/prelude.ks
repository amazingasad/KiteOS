// KiteOS app chrome (KaiOS Smart Touch style, flat/Metro): solid header with left-aligned title, optional tab strip and
// a softkey bar that only appears when the app has real actions (generic Back / SELECT / Next Tab are implied by gestures and the D-pad). Every app gets it automatically; apps describe it from render():
//   kite.chrome({ title, soft: ['Back','SELECT','Next Tab'], tabs: [..], tab: 0, action: 'plus', hide: false })
// Hooks an app may define: onSoftkey('left'|'center'|'right') -> true if handled, onTab(i), onAction().
var __ch = null;
kite.chrome = function (o) { __ch = o; };

var __prevh = 96;
var __GENERIC = { 'Back': 1, 'Next Tab': 1, 'SELECT': 1, 'Close': 1, 'Home': 1, 'OPEN': 1, 'VIEW': 1, 'DETAILS': 1, 'PLAY': 0 };
// Softkey labels that carry a real action; null when the bar would be empty.
function __softs(c) {
  if (!c || !c.soft) return null;
  var out = [], any = false;
  for (var i = 0; i < 3; i++) {
    var t = c.soft[i] || '';
    if (__GENERIC[t] == 1) t = '';
    if (t) any = true;
    out.push(t);
  }
  return any ? out : null;
}
function __chh(c) {
  if (!c || c.hide) return 0;
  return 52 + (__softs(c) ? 44 : 0) + ((c.tabs && c.tabs.length) ? 40 : 0);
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
  var right = c.action ?
    { type: 'row', w: 44, h: 44, align: 'center', justify: 'center', onTap: function () { if (typeof onAction == 'function') onAction(); }, children: [
      { type: 'icon', name: c.action, size: 26, color: 'white' }
    ] } : { type: 'spacer', w: 4 };
  kids.push({ type: 'row', align: 'center', h: 52, padding: [0, 8, 0, 18], gap: 8, bg: T.title0, children: [
    { type: 'text', text: title, size: 20, bold: true, color: 'white', flex: 1, wrap: false },
    right
  ] });
  if (c.tabs && c.tabs.length) {
    var tabs = [];
    for (var i = 0; i < c.tabs.length; i++) {
      (function (k) {
        var on = k == (c.tab || 0);
        tabs.push({ type: 'column', flex: 1, align: 'center', bg: on ? T.title0 : T.bar, onTap: function () { __tabTo(k); }, children: [
          { type: 'text', text: c.tabs[k], size: 11.5, bold: true, wrap: false, color: on ? 'white' : 'subtext', padding: [13, 1, 13, 1], textAlign: 'center' }
        ] });
      })(i);
    }
    kids.push({ type: 'row', h: 40, bg: T.bar, children: tabs });
  }
  if (v && typeof v == 'object' && !v.flex) v.flex = 1;
  kids.push(v);
  var s = __softs(c);
  if (s) {
    kids.push({ type: 'row', align: 'center', h: 44, bg: T.bar, padding: [0, 18, 0, 18], children: [
      { type: 'text', text: s[0], size: 13, bold: true, flex: 1, onTap: function () { __soft('left'); } },
      { type: 'text', text: s[1], size: 13, bold: true, flex: 1, textAlign: 'center', color: 'accent2', onTap: function () { __soft('center'); } },
      { type: 'text', text: s[2], size: 13, bold: true, flex: 1, textAlign: 'right', onTap: function () { __soft('right'); } }
    ] });
  }
  return { type: 'column', bg: 'bg', children: kids };
}
