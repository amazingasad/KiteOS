// Settings: KaiOS style tabbed settings (Network, Display, Sound, Gestures, Security, System, Storage).
// Tabs are switched by touch or Left/Right on a D-pad; sub pages (Apps, Store, About...) stack on top.
var TABS = ['Network', 'Display', 'Sound', 'Gestures', 'Security', 'System', 'Storage'];
var tab = 0;
var stack = [];
var pinDraft = '';
var pinStage = 0;
var pinFirst = '';
var pinMsg = '';
var logView = false;

function S(k, d) { return kite.system.get(k, d); }
function N(k, d) { return parseFloat(kite.system.get(k, String(d))); }

function top() { return stack.length ? stack[stack.length - 1] : 'tab'; }
function go(p) { stack.push(p); kite.invalidate(); }
function pop() { if (stack.length) { stack.pop(); kite.invalidate(); return true; } return false; }
function onBack() { return pop(); }
function onTab(i) { tab = i; stack = []; kite.invalidate(); }
function setTabByName(n) {
  for (var i = 0; i < TABS.length; i++) if (TABS[i].toLowerCase() == String(n).toLowerCase()) tab = i;
  stack = [];
}
function onStart(a) { if (a && a.tab) setTabByName(a.tab); }
function onNewArgs(a) { if (a && a.tab) { setTabByName(a.tab); kite.invalidate(); } }

function divider() { return { type: 'card', shadow: false, h: 1, bg: 'raised', padding: 0, children: [] }; }

function item(icon, title, sub, onTap, right) {
  var kids = [
    { type: 'column', flex: 1, gap: 2, children: [
      { type: 'text', text: title, size: 13.5, bold: true },
      sub ? { type: 'text', text: sub, size: 10.5, color: 'subtext' } : { type: 'spacer', h: 0 }
    ] }
  ];
  kids.push(right ? right : (onTap ? { type: 'icon', name: 'chev_right', size: 16, color: 'subtext' } : { type: 'spacer', w: 0 }));
  return { type: 'column', children: [
    { type: 'row', gap: 12, align: 'center', padding: [11, 16, 11, 16], bg: 'surface', onTap: onTap, children: kids },
    divider()
  ] };
}

function sw(key, def) {
  var on = S(key, def) == '1';
  return { type: 'toggle', value: on, onChange: function (v) { kite.system.set(key, v ? '1' : '0'); kite.invalidate(); } };
}
function toggleRow(title, sub, key, def) {
  return item('', title, sub, function () { kite.system.set(key, S(key, def) == '1' ? '0' : '1'); kite.invalidate(); }, sw(key, def));
}
function slider(key, def) {
  return { type: 'slider', min: 0, max: 100, value: N(key, def), h: 28, onChange: function (v) { kite.system.set(key, String(Math.round(v))); kite.invalidate(); } };
}
function sliderRow(title, valueText, key, def, min, max) {
  return { type: 'column', children: [
    { type: 'column', bg: 'surface', gap: 4, padding: [10, 16, 8, 16], children: [
      { type: 'row', align: 'center', children: [{ type: 'text', text: title, size: 13.5, bold: true, flex: 1 }, { type: 'text', text: valueText, size: 12.5, bold: true, color: 'accent' }] },
      { type: 'slider', min: min, max: max, value: N(key, def), h: 28, onChange: function (v) { kite.system.set(key, String(Math.round(v * 10) / 10)); kite.invalidate(); } }
    ] },
    divider()
  ] };
}

function section(label, kids) {
  var out = [{ type: 'row', bg: 'raised', padding: [7, 16, 7, 16], children: [{ type: 'text', text: label, size: 10.5, bold: true, color: 'subtext' }] }];
  for (var i = 0; i < kids.length; i++) out.push(kids[i]);
  return { type: 'column', children: out };
}

function displayPage() {
  var wp = N('wallpaper', 0);
  var chips = [];
  for (var i = 0; i < 3; i++) {
    (function (i) {
      chips.push({ type: 'button', variant: wp == i ? 'primary' : 'normal', text: 'Wallpaper ' + (i + 1), onTap: function () { kite.system.set('wallpaper', String(i)); kite.invalidate(); } });
    })(i);
  }
  var inf = kite.system.info();
  return [
    section('Appearance', [
      item('', 'Dark theme', S('theme', 'dark') == 'dark' ? 'On' : 'Off', function () { kite.system.set('theme', S('theme', 'dark') == 'dark' ? 'light' : 'dark'); kite.invalidate(); }, sw2('theme', 'dark', 'light')),
      sliderRow('Display size', Math.round(N('ui_scale', 100)) + '%', 'ui_scale', 100, 60, 200),
      sliderRow('Brightness', Math.round(N('brightness', 80)) + '%', 'brightness', 80, 0, 100)
    ]),
    section('Wallpaper', [{ type: 'row', gap: 8, padding: [10, 16, 10, 16], bg: 'surface', children: chips }]),
    section('Screen', [
      item('', 'Density', kite.dp.toFixed(2) + 'x', null),
      item('', 'Resolution', inf.width + ' x ' + inf.height + ' px', null)
    ])
  ];
}
function sw2(key, onv, offv) {
  return { type: 'toggle', value: S(key, onv) == onv, onChange: function (v) { kite.system.set(key, v ? onv : offv); kite.invalidate(); } };
}

function soundPage() {
  return [
    section('Ringtones & Notifications', [
      sliderRow('Volume', Math.round(N('volume', 70) / 100 * 15) + '/15', 'volume', 70, 0, 100),
      toggleRow('Mute', 'Silence all sounds', 'mute', '0')
    ]),
    section('Test', [{ type: 'row', padding: [10, 16, 10, 16], bg: 'surface', children: [{ type: 'button', variant: 'primary', text: 'Play test tone', onTap: function () { kite.audio.tone(660, 300, 0.5); } }] }])
  ];
}

function networkPage() {
  var net = kite.system.net();
  return [
    section('Wi-Fi', [toggleRow('Wi-Fi', net.online ? 'Connected' : 'Not connected', 'wifi', '1')]),
    section('Status', [
      item('', 'Connection', net.online ? 'Online' : 'Offline', null),
      item('', 'IP address', net.ip ? net.ip : 'Using the host network bridge when available', null)
    ])
  ];
}

function securityPage() {
  var has = S('pin', '') != '';
  var out = [];
  if (pinStage == 0) {
    out.push(section('Screen lock PIN', [
      { type: 'text', text: has ? 'A PIN is required to unlock.' : 'No PIN set.', padding: 6 },
      { type: 'row', gap: 8, padding: 6, children: [
        { type: 'button', variant: 'primary', text: has ? 'Change PIN' : 'Set PIN', onTap: function () { pinStage = 1; pinDraft = ''; pinMsg = ''; kite.invalidate(); } },
        has ? { type: 'button', text: 'Remove', onTap: function () { kite.system.set('pin', ''); kite.toast('PIN removed'); kite.invalidate(); } } : { type: 'spacer', w: 0 }
      ] }
    ]));
    out.push(section('At startup', [{ type: 'row', align: 'center', padding: 6, children: [{ type: 'text', text: 'Lock on boot', flex: 1 }, sw('lock_boot', '1')] }]));
  } else {
    out.push(section(pinStage == 1 ? 'Enter a new 4-digit PIN' : 'Repeat the PIN', [
      { type: 'input', placeholder: '4 digits', value: pinDraft, onChange: function (t) { pinDraft = digits(t).substring(0, 4); kite.invalidate(); }, onSubmit: function (t) { submitPin(); } },
      { type: 'text', text: pinMsg, color: 'danger', size: 11, padding: 4 },
      { type: 'row', gap: 8, padding: 6, children: [
        { type: 'button', variant: 'primary', text: 'Next', onTap: function () { submitPin(); } },
        { type: 'button', text: 'Cancel', onTap: function () { pinStage = 0; kite.invalidate(); } }
      ] }
    ]));
  }
  return out;
}
function digits(t) {
  var o = '';
  for (var i = 0; i < t.length; i++) { var c = t.charAt(i); if (c >= '0' && c <= '9') o += c; }
  return o;
}
function submitPin() {
  if (pinDraft.length != 4) { pinMsg = 'PIN must be 4 digits'; kite.invalidate(); return; }
  if (pinStage == 1) { pinFirst = pinDraft; pinDraft = ''; pinStage = 2; pinMsg = ''; }
  else if (pinDraft == pinFirst) { kite.system.set('pin', pinDraft); pinStage = 0; pinDraft = ''; kite.toast('PIN saved'); }
  else { pinMsg = 'PINs do not match'; pinStage = 1; pinDraft = ''; }
  kite.invalidate();
}

function appsPage() {
  var apps = kite.system.apps();
  var info = kite.system.info();
  var out = [];
  var kids = [];
  for (var i = 0; i < apps.length; i++) {
    (function (a) {
      kids.push(item('grid', a.name, 'v' + a.version + '  ' + a.permissions.join(', '), function () { kite.launch(a.id); }));
    })(apps[i]);
  }
  out.push(section('Installed (' + info.running + ' running)', kids));
  return out;
}

function timePage() {
  var tz = N('tz', 360);
  return [
    section('Time zone', [
      { type: 'row', align: 'center', gap: 10, padding: 8, children: [
        { type: 'button', text: '-', onTap: function () { kite.system.set('tz', String(Math.max(-720, tz - 60))); kite.invalidate(); } },
        { type: 'text', flex: 1, textAlign: 'center', size: 18, text: 'UTC' + (tz >= 0 ? '+' : '') + (tz / 60) },
        { type: 'button', text: '+', onTap: function () { kite.system.set('tz', String(Math.min(840, tz + 60))); kite.invalidate(); } }
      ] }
    ])
  ];
}

function fmtB(n) { return n < 1024 ? n + ' B' : n < 1048576 ? (n / 1024).toFixed(1) + ' KB' : (n / 1048576).toFixed(1) + ' MB'; }
function storageSummary() { var u = kite.fs.usage(); return fmtB(u.used) + ' of ' + fmtB(u.quota) + ' used'; }
function storagePage() {
  var u = kite.fs.usage(), rows = [], dirs = [['Documents', '/home/Documents'], ['Downloads', '/home/Downloads'], ['Pictures', '/home/Pictures'], ['Music', '/home/Music'], ['Videos', '/home/Videos'], ['App data', '/data']];
  for (var i = 0; i < dirs.length; i++) (function (d) {
    var st = kite.fs.stat(d[1]);
    rows.push({ type: 'row', align: 'center', padding: [6, 4, 6, 4], gap: 8, children: [{ type: 'text', text: d[0], flex: 1, size: 13 }, { type: 'text', text: fmtB(st.size), size: 12, color: 'subtext' }] });
  })(dirs[i]);
  return [
    section('Internal storage', [
      { type: 'text', text: fmtB(u.used) + ' of ' + fmtB(u.quota), size: 16, bold: true, padding: [6, 6, 2, 6] },
      { type: 'progress', value: u.quota ? u.used / u.quota : 0, h: 8 }
    ]),
    section('Breakdown', rows),
    { type: 'button', variant: 'primary', text: 'Open Files', onTap: function () { kite.launch('files'); } }
  ];
}
function browserDataPage() {
  var hs = kite.fs.stat('/data/browser'), parts = [['History', '/data/browser/history.json'], ['Bookmarks', '/data/browser/bookmarks.json'], ['Cookies', '/data/browser/cookies.json'], ['Site storage', '/data/browser/sites']];
  var rows = [];
  for (var i = 0; i < parts.length; i++) { var st = kite.fs.stat(parts[i][1]); rows.push({ type: 'row', padding: [6, 4, 6, 4], children: [{ type: 'text', text: parts[i][0], flex: 1, size: 13 }, { type: 'text', text: st.exists ? fmtB(st.size) : 'empty', size: 12, color: 'subtext' }] }); }
  function clear(paths, what) { return function () { for (var k = 0; k < paths.length; k++) kite.fs.removeAll(paths[k]); kite.toast(what + ' cleared'); kite.invalidate(); }; }
  return [
    section('Stored by the browser', rows),
    section('Clear', [
      { type: 'row', gap: 6, padding: 6, children: [{ type: 'button', text: 'History', onTap: clear(['/data/browser/history.json'], 'History') }, { type: 'button', text: 'Cookies', onTap: clear(['/data/browser/cookies.json'], 'Cookies') }] },
      { type: 'row', gap: 6, padding: 6, children: [{ type: 'button', text: 'Site storage', onTap: clear(['/data/browser/sites'], 'Site storage') }, { type: 'button', variant: 'primary', text: 'Everything', onTap: clear(['/data/browser/history.json', '/data/browser/cookies.json', '/data/browser/sites', '/data/browser/permissions.json'], 'Browser data') }] }
    ]),
    { type: 'text', text: 'Bookmarks and downloads are kept.', size: 11, color: 'subtext', padding: 4 }
  ];
}
var catDraft = null;
function storePage() {
  if (catDraft === null) catDraft = S('store_catalog', '');
  return [
    section('Catalog source', [
      { type: 'text', text: S('store_catalog', '') ? 'Using a custom catalog' : 'Using the built-in sample feed', size: 13, padding: 6 },
      { type: 'input', id: 'cat', value: catDraft, placeholder: 'https://example.com/catalog.json', onChange: function (v) { catDraft = v; }, onSubmit: function (v) { catDraft = v; kite.system.set('store_catalog', v.trim()); kite.toast('Catalog saved'); kite.invalidate(); } },
      { type: 'row', gap: 8, padding: 6, children: [
        { type: 'button', variant: 'primary', text: 'Use this URL', onTap: function () { kite.system.set('store_catalog', (catDraft || '').trim()); kite.toast('Catalog saved'); kite.invalidate(); } },
        { type: 'button', text: 'Sample feed', onTap: function () { catDraft = ''; kite.system.set('store_catalog', ''); kite.invalidate(); } }
      ] }
    ]),
    { type: 'text', text: 'A server only has to return the catalog JSON (schema 1). See docs/STORE-API.md.', size: 11, color: 'subtext', padding: 4 }
  ];
}

function aboutPage() {
  var i = kite.system.info();
  var b = kite.system.battery();
  var kids = [
    { type: 'text', text: 'KiteOS ' + i.version, size: 16, bold: true, padding: 6 },
    { type: 'text', text: 'Display backend: ' + i.hal, size: 12, color: 'subtext', padding: 4 },
    { type: 'text', text: 'Built-in files: ' + kite.system.storage().systemFiles + '   Apps: ' + kite.system.apps().length, size: 12, color: 'subtext', padding: 4 },
    { type: 'text', text: 'Pixel density ' + kite.dp.toFixed(2) + 'x', size: 12, color: 'subtext', padding: 4 },
    { type: 'text', text: 'Screen ' + i.width + ' x ' + i.height, size: 12, color: 'subtext', padding: 4 },
    { type: 'text', text: 'Battery ' + b.level + '%' + (b.charging ? ' (charging)' : ''), size: 12, color: 'subtext', padding: 4 },
    { type: 'row', padding: 6, gap: 8, children: [
      { type: 'button', text: logView ? 'Hide log' : 'System log', onTap: function () { logView = !logView; kite.invalidate(); } },
      { type: 'button', text: 'Screenshot', onTap: function () { kite.system.screenshot(); } }
    ] }
  ];
  var out = [section('About', kids)];
  if (logView) {
    var lines = kite.system.logs();
    var t = [];
    for (var j = Math.max(0, lines.length - 14); j < lines.length; j++) t.push({ type: 'text', text: lines[j].substring(0, 52), size: 9, color: 'subtext' });
    out.push(section('Log', t));
  }
  out.push({ type: 'button', variant: 'primary', text: 'Restart KiteOS', onTap: function () { kite.system.power(true); } });
  return out;
}

function systemPage() {
  return [
    section('Device', [
      item('', 'Apps', kite.system.apps().length + ' installed', function () { go('apps'); }),
      item('', 'Store catalog', S('store_catalog', '') ? 'Custom catalog' : 'Sample feed', function () { go('store'); }),
      item('', 'Browser data', 'History, cookies and site storage', function () { go('browserdata'); }),
      item('', 'Date and time', 'UTC' + (N('tz', 360) >= 0 ? '+' : '') + (N('tz', 360) / 60), function () { go('time'); }),
      item('', 'About KiteOS', 'Version ' + kite.system.info().version, function () { go('about'); })
    ])
  ];
}

function gesturesPage() {
  var n = kite.system.info().running;
  return [
    section('Nokia N9 Back Navigation', [
      toggleRow('Edge-swipe back', 'Pull inward from the left or right edge, with spring resistance', 'n9_back', '1'),
      sliderRow('Edge trigger width', (Math.round(N('edge_w', 6.5) * 10) / 10) + '%', 'edge_w', 6.5, 3, 15),
      sliderRow('Spring stiffness', String(Math.round(N('edge_spring', 340))), 'edge_spring', 340, 120, 600)
    ]),
    section('BlackBerry Classic Multitasking', [
      toggleRow('Bottom-edge recents pull', 'Swipe up from the bottom bar to tile the active apps', 'bb_pull', '1'),
      toggleRow('D-pad focus wrap-around', 'Cycle focus cleanly through menus and grids', 'focus_wrap', '1'),
      item('', 'Preview recent apps switcher', n + ' active card' + (n == 1 ? '' : 's') + ' in stack', function () { kite.system.recents(); })
    ])
  ];
}

function netExtra() {
  var net = kite.system.net();
  return section('Dual-SIM', [
    item('', 'SIM 1', S('sim1', '1') == '1' ? 'Enabled' : 'Disabled', null, sw('sim1', '1')),
    item('', 'SIM 2', S('sim2', '1') == '1' ? 'Enabled' : 'Disabled', null, sw('sim2', '1')),
    item('', 'Host bridge', net.online ? 'Using the Android network when hosted by KiteRunner' : 'Offline', null)
  ]);
}

function tabPage() {
  if (tab == 0) return [networkPage()[0], networkPage()[1], netExtra()];
  if (tab == 1) return displayPage();
  if (tab == 2) return soundPage();
  if (tab == 3) return gesturesPage();
  if (tab == 4) return securityPage();
  if (tab == 5) return systemPage();
  return storagePage();
}

function render() {
  var p = top();
  var titles = { display: 'Display', sound: 'Sound', network: 'Network', security: 'Security', browserdata: 'Browser data', storage: 'Storage', store: 'Store catalog', apps: 'Apps', time: 'Date and time', about: 'About KiteOS' };
  var pages = { apps: appsPage, store: storePage, browserdata: browserDataPage, time: timePage, about: aboutPage };
  if (p == 'tab') {
    kite.chrome({ title: 'Settings', tabs: TABS, tab: tab, soft: ['Back', 'SELECT', 'Next Tab'] });
    return { type: 'scroll', id: 'scroll-' + tab, flex: 1, bg: 'bg', gap: 0, children: tabPage() };
  }
  kite.chrome({ title: titles[p] || 'Settings', soft: ['Back', 'SELECT', ''] });
  return { type: 'scroll', id: 'scroll-' + p, flex: 1, bg: 'bg', gap: 0, children: pages[p]() };
}
