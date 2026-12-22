// Settings: one scrolling page per section, simple stack navigation.
var stack = ['main'];
var pinDraft = '';
var pinStage = 0;
var pinFirst = '';
var pinMsg = '';
var logView = false;

function S(k, d) { return kite.system.get(k, d); }
function N(k, d) { return parseFloat(kite.system.get(k, String(d))); }

function top() { return stack[stack.length - 1]; }
function go(p) { stack.push(p); kite.invalidate(); }
function pop() { if (stack.length > 1) { stack.pop(); kite.invalidate(); return true; } return false; }
function onBack() { return pop(); }

function header(title) {
  return { type: 'row', gap: 8, align: 'center', padding: [10, 12, 6, 12], children: [
    stack.length > 1 ? { type: 'button', variant: 'ghost', text: '<', onTap: function () { pop(); } } : { type: 'icon', name: 'gear', size: 22, color: 'accent' },
    { type: 'text', text: title, size: 22, bold: true, flex: 1 }
  ] };
}

function item(icon, title, sub, onTap, right) {
  var kids = [
    { type: 'stack', w: 34, h: 34, children: [
      { type: 'card', shadow: false, radius: 11, padding: 0, w: 34, h: 34, bg: 'raised', children: [] },
      { type: 'icon', name: icon, size: 18, color: 'accent' }
    ] },
    { type: 'column', flex: 1, gap: 2, children: [
      { type: 'text', text: title, size: 14 },
      sub ? { type: 'text', text: sub, size: 11, color: 'subtext' } : { type: 'spacer', h: 0 }
    ] }
  ];
  if (right) kids.push(right);
  return { type: 'row', gap: 12, align: 'center', padding: [8, 4, 8, 4], onTap: onTap, children: kids };
}

function sw(key, def) {
  var on = S(key, def) == '1';
  return { type: 'toggle', value: on, onChange: function (v) { kite.system.set(key, v ? '1' : '0'); kite.invalidate(); } };
}

function slider(key, def) {
  return { type: 'slider', min: 0, max: 100, value: N(key, def), h: 28, onChange: function (v) { kite.system.set(key, String(Math.round(v))); kite.invalidate(); } };
}

function section(label, kids) {
  return { type: 'column', gap: 4, children: [
    { type: 'text', text: label, size: 11, color: 'subtext' },
    { type: 'card', padding: 8, children: kids }
  ] };
}

function mainPage() {
  var net = kite.system.net();
  return [
    section('Device', [
      item('moon', 'Display', (S('theme', 'dark') == 'dark' ? 'Dark theme' : 'Light theme') + ', size ' + Math.round(N('ui_scale', 100)) + '%', function () { go('display'); }),
      item('volume', 'Sound', 'Volume ' + Math.round(N('volume', 70)) + '%' + (S('mute', '0') == '1' ? ' (muted)' : ''), function () { go('sound'); }),
      item('wifi', 'Network', net.online ? ('Online' + (net.ip ? ' ' + net.ip : ' via host')) : 'Offline', function () { go('network'); }),
      item('globe', 'Browser data', 'History, cookies and site storage', function () { go('browserdata'); }),
      item('lock', 'Security', S('pin', '') ? 'PIN enabled' : 'No PIN', function () { go('security'); })
    ]),
    section('System', [
      item('save', 'Storage', storageSummary(), function () { go('storage'); }),
      item('grid', 'Apps', kite.system.apps().length + ' installed', function () { go('apps'); }),
      item('bag', 'Store', S('store_catalog', '') ? 'Custom catalog' : 'Sample feed', function () { go('store'); }),
      item('bell', 'Date and time', 'UTC' + (N('tz', 360) >= 0 ? '+' : '') + (N('tz', 360) / 60), function () { go('time'); }),
      item('info', 'About KiteOS', 'Version ' + kite.system.info().version, function () { go('about'); })
    ])
  ];
}

function displayPage() {
  var wp = N('wallpaper', 0);
  var chips = [];
  for (var i = 0; i < 3; i++) {
    (function (i) {
      chips.push({ type: 'button', variant: wp == i ? 'primary' : 'normal', text: 'Wallpaper ' + (i + 1), onTap: function () { kite.system.set('wallpaper', String(i)); kite.invalidate(); } });
    })(i);
  }
  return [
    section('Theme', [
      { type: 'row', align: 'center', padding: 6, children: [{ type: 'text', text: 'Dark theme', flex: 1 }, sw2('theme', 'dark', 'light')] }
    ]),
    section('Display size', [
      { type: 'row', align: 'center', gap: 10, padding: 8, children: [
        { type: 'button', text: '-', onTap: function () { kite.system.set('ui_scale', String(Math.max(60, Math.round(N('ui_scale', 100)) - 10))); kite.invalidate(); } },
        { type: 'column', flex: 1, align: 'center', children: [{ type: 'text', text: Math.round(N('ui_scale', 100)) + '%', size: 20, bold: true }, { type: 'text', text: 'Density ' + kite.dp.toFixed(2) + 'x   ' + kite.system.info().width + ' x ' + kite.system.info().height + ' px', size: 10, color: 'subtext' }] },
        { type: 'button', text: '+', onTap: function () { kite.system.set('ui_scale', String(Math.min(200, Math.round(N('ui_scale', 100)) + 10))); kite.invalidate(); } }
      ] },
      { type: 'row', padding: 4, children: [{ type: 'button', variant: 'ghost', text: 'Reset to 100%', onTap: function () { kite.system.set('ui_scale', '100'); kite.invalidate(); } }] }
    ]),
    section('Brightness', [{ type: 'row', align: 'center', gap: 8, padding: 6, children: [{ type: 'icon', name: 'sun', size: 18 }, { type: 'column', flex: 1, children: [slider('brightness', 80)] }] }]),
    section('Wallpaper', [{ type: 'row', gap: 6, padding: 4, children: chips }])
  ];
}
function sw2(key, onv, offv) {
  return { type: 'toggle', value: S(key, onv) == onv, onChange: function (v) { kite.system.set(key, v ? onv : offv); kite.invalidate(); } };
}

function soundPage() {
  return [
    section('Volume', [{ type: 'row', align: 'center', gap: 8, padding: 6, children: [{ type: 'icon', name: 'volume', size: 18 }, { type: 'column', flex: 1, children: [slider('volume', 70)] }] }]),
    section('Mode', [{ type: 'row', align: 'center', padding: 6, children: [{ type: 'text', text: 'Mute', flex: 1 }, sw('mute', '0')] }]),
    { type: 'button', text: 'Play test tone', onTap: function () { kite.audio.tone(660, 300, 0.5); } }
  ];
}

function networkPage() {
  var net = kite.system.net();
  return [
    section('Wi-Fi', [{ type: 'row', align: 'center', padding: 6, children: [{ type: 'text', text: 'Wi-Fi', flex: 1 }, sw('wifi', '1')] }]),
    section('Status', [
      { type: 'text', text: net.online ? 'Connected' : 'Not connected', padding: 6 },
      { type: 'text', text: net.ip ? 'IP address ' + net.ip : 'Using host network bridge when available', size: 11, color: 'subtext', padding: 6 }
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

function render() {
  var p = top();
  var titles = { main: 'Settings', display: 'Display', sound: 'Sound', network: 'Network', security: 'Security', browserdata: 'Browser data', storage: 'Storage', store: 'Store', apps: 'Apps', time: 'Date and time', about: 'About' };
  var pages = { main: mainPage, display: displayPage, sound: soundPage, network: networkPage, security: securityPage, browserdata: browserDataPage, storage: storagePage, store: storePage, apps: appsPage, time: timePage, about: aboutPage };
  return { type: 'column', children: [
    header(titles[p]),
    { type: 'scroll', id: 'scroll-' + p, flex: 1, padding: [4, 12, 16, 12], gap: 12, children: pages[p]() }
  ] };
}
