// Installer (sideloader): inspects a .kapp, shows manifest checks + permissions, installs with progress, reports rollback/errors.
var path = '';
var info = null;      // kite.pkg.inspect result
var stage = 'idle';   // idle | review | working | done | failed | list
var progress = 0;
var result = null;
var timer = 0;
var confirmRemove = null;
var allowDowngrade = false;

function onStart(a) { handle(a); if (stage == 'idle') stage = 'list'; }
function onNewArgs(a) { handle(a); kite.invalidate(); }
function handle(a) {
  if (a && a.path) {
    path = a.path;
    info = kite.pkg.inspect(path);
    stage = info.ok ? 'review' : 'failed';
    result = info.ok ? null : { error: info.error };
    allowDowngrade = false;
  }
}

function fmt(n) { return n < 1024 ? n + ' B' : n < 1048576 ? (n / 1024).toFixed(1) + ' KB' : (n / 1048576).toFixed(1) + ' MB'; }
function onBack() {
  if (confirmRemove) { confirmRemove = null; kite.invalidate(); return true; }
  if (stage == 'working') return true;
  if (stage == 'review' || stage == 'failed' || stage == 'done') { stage = 'list'; kite.invalidate(); return true; }
  return false;
}

function start() {
  stage = 'working'; progress = 0;
  var steps = ['Checking manifest', 'Verifying files', 'Writing files', 'Registering app'];
  timer = kite.every(60, function () {
    progress += 0.07;
    if (progress >= 1) {
      kite.cancel(timer);
      result = kite.pkg.install(path, allowDowngrade);
      if (result.ok) { stage = 'done'; kite.notify('Installer', (result.updated ? 'Updated ' : 'Installed ') + info.name + ' ' + result.version); }
      else stage = 'failed';
    }
    kite.invalidate();
  });
  kite.invalidate();
}

function header(t, back) {
  return { type: 'row', align: 'center', gap: 8, padding: [10, 12, 6, 12], children: [
    back ? { type: 'button', variant: 'ghost', text: '<', onTap: function () { onBack(); } } : { type: 'icon', name: 'download', size: 22, color: 'accent' },
    { type: 'text', text: t, size: 22, bold: true, flex: 1 }
  ] };
}

function appIcon(color, icon) {
  return { type: 'stack', w: 64, h: 64, children: [
    { type: 'card', shadow: true, radius: 20, padding: 0, w: 64, h: 64, bg: color, children: [] },
    { type: 'icon', name: icon, size: 34, color: 'white' }
  ] };
}

function review() {
  var perms = [];
  for (var i = 0; i < info.permissions.length; i++) perms.push({ type: 'row', gap: 8, align: 'center', children: [{ type: 'icon', name: 'shield', size: 16, color: info.permissions[i].name == 'install' || info.permissions[i].name == 'power' ? 'danger' : 'accent' }, { type: 'text', text: info.permissions[i].label, size: 13, flex: 1 }] });
  if (!perms.length) perms.push({ type: 'text', text: 'No special permissions', size: 13, color: 'subtext' });
  var verb = info.isUpdate ? 'Update to ' + info.version : info.isSame ? 'Reinstall ' + info.version : info.isDowngrade ? 'Downgrade to ' + info.version : 'Install';
  var checks = [
    ['Manifest is valid', true],
    ['Entry script parses', true],
    [info.files + ' files, ' + fmt(info.bytes) + ' unpacked', true],
    [info.installed ? 'Installed version ' + info.installedVersion : 'Not installed yet', true]
  ];
  var ck = [];
  for (var c = 0; c < checks.length; c++) ck.push({ type: 'row', gap: 8, align: 'center', children: [{ type: 'icon', name: 'check', size: 14, color: 'ok' }, { type: 'text', text: checks[c][0], size: 12, color: 'subtext', flex: 1 }] });
  var actions = [{ type: 'button', text: 'Cancel', onTap: function () { stage = 'list'; kite.invalidate(); } }];
  if (info.isDowngrade && !allowDowngrade) actions.push({ type: 'button', text: 'Allow downgrade', onTap: function () { allowDowngrade = true; kite.invalidate(); } });
  else actions.push({ type: 'button', variant: 'primary', text: verb, onTap: start });
  return { type: 'column', children: [header('Install app', true), { type: 'scroll', flex: 1, padding: [6, 12, 12, 12], gap: 10, children: [
    { type: 'row', gap: 14, align: 'center', children: [appIcon(info.color, info.icon), { type: 'column', flex: 1, gap: 2, children: [
      { type: 'text', text: info.name, size: 20, bold: true },
      { type: 'text', text: 'Version ' + info.version + '   ' + fmt(info.bytes), size: 12, color: 'subtext' },
      { type: 'text', text: info.id, size: 11, color: 'subtext' }
    ] }] },
    info.description ? { type: 'text', text: info.description, size: 13 } : { type: 'spacer', h: 0 },
    info.isDowngrade ? { type: 'card', padding: 10, bg: '#E5484D33', children: [{ type: 'text', text: 'This package is older than the installed version ' + info.installedVersion + '.', size: 12 }] } : { type: 'spacer', h: 0 },
    { type: 'card', padding: 12, gap: 8, children: [{ type: 'text', text: 'This app can', size: 11, color: 'subtext' }].concat(perms) },
    { type: 'card', padding: 12, gap: 6, children: [{ type: 'text', text: 'Checks', size: 11, color: 'subtext' }].concat(ck) },
    { type: 'row', gap: 8, justify: 'end', children: actions }
  ] }] };
}

function working() {
  var labels = ['Checking manifest', 'Verifying files', 'Writing files', 'Registering app'];
  var at = Math.min(3, Math.floor(progress * 4));
  return { type: 'column', align: 'center', justify: 'center', gap: 14, padding: 30, children: [
    appIcon(info.color, info.icon),
    { type: 'text', text: (info.installed ? 'Updating ' : 'Installing ') + info.name, size: 18, bold: true },
    { type: 'progress', value: Math.min(1, progress), h: 8, w: 220 },
    { type: 'text', text: labels[at] + '…', size: 12, color: 'subtext' }
  ] };
}

function done() {
  return { type: 'column', align: 'center', justify: 'center', gap: 12, padding: 30, children: [
    { type: 'icon', name: 'check', size: 56, color: 'ok' },
    { type: 'text', text: (result.updated ? 'Updated ' : 'Installed ') + info.name, size: 20, bold: true },
    { type: 'text', text: 'Version ' + result.version + (result.previous ? ' (was ' + result.previous + ')' : ''), size: 12, color: 'subtext' },
    { type: 'row', gap: 8, children: [
      { type: 'button', text: 'Done', onTap: function () { stage = 'list'; kite.invalidate(); } },
      { type: 'button', variant: 'primary', text: 'Open', onTap: function () { kite.launch(result.id); } }
    ] }
  ] };
}

function failed() {
  return { type: 'column', children: [header('Cannot install', true), { type: 'column', flex: 1, align: 'center', justify: 'center', gap: 12, padding: 28, children: [
    { type: 'icon', name: 'close', size: 52, color: 'danger' },
    { type: 'text', text: result && result.error ? result.error : 'Installation failed', size: 14, textAlign: 'center' },
    { type: 'text', text: 'Nothing was changed on your device.', size: 11, color: 'subtext' },
    { type: 'button', text: 'Back', onTap: function () { stage = 'list'; kite.invalidate(); } }
  ] }] };
}

function list() {
  var apps = kite.system.apps(), rows = [];
  for (var i = 0; i < apps.length; i++) {
    (function (a) {
      rows.push({ type: 'row', gap: 12, align: 'center', padding: [8, 4, 8, 4], children: [
        { type: 'stack', w: 38, h: 38, children: [{ type: 'card', shadow: false, radius: 12, padding: 0, w: 38, h: 38, bg: a.color, children: [] }, { type: 'icon', name: a.icon, size: 20, color: 'white' }] },
        { type: 'column', flex: 1, gap: 1, children: [{ type: 'text', text: a.name, size: 14 }, { type: 'text', text: 'v' + a.version + (a.system ? '  built-in' : '  installed'), size: 11, color: 'subtext' }] },
        a.system ? { type: 'spacer', w: 0 } : { type: 'button', variant: 'ghost', text: 'Remove', onTap: function () { confirmRemove = a; kite.invalidate(); } }
      ] });
    })(apps[i]);
  }
  var main = { type: 'column', children: [header('Apps', false), { type: 'scroll', flex: 1, padding: [4, 12, 12, 12], gap: 6, children: [
    { type: 'card', padding: 12, gap: 4, children: [
      { type: 'text', text: 'Install from a file', size: 14, bold: true },
      { type: 'text', text: 'Open a .kapp package from Files, or get apps from the Store.', size: 12, color: 'subtext' },
      { type: 'row', gap: 8, children: [{ type: 'button', text: 'Open Files', onTap: function () { kite.launch('files', { path: '/home/Downloads' }); } }, { type: 'button', variant: 'primary', text: 'Open Store', onTap: function () { kite.launch('store'); } }] }
    ] },
    { type: 'card', padding: 8, children: rows }
  ] }] };
  if (!confirmRemove) return main;
  return { type: 'stack', children: [main, { type: 'column', justify: 'center', padding: 24, bg: '#000000AA', children: [{ type: 'card', padding: 16, gap: 10, children: [
    { type: 'text', text: 'Remove ' + confirmRemove.name + '?', bold: true, size: 16 },
    { type: 'text', text: 'The app is deleted. Its saved data is kept unless you choose to erase it.', size: 12, color: 'subtext' },
    { type: 'row', gap: 6, justify: 'end', children: [
      { type: 'button', text: 'Cancel', onTap: function () { confirmRemove = null; kite.invalidate(); } },
      { type: 'button', text: 'Remove, keep data', onTap: function () { var r = kite.pkg.uninstall(confirmRemove.id, true); kite.toast(r.ok ? 'Removed' : r.error); confirmRemove = null; kite.invalidate(); } },
      { type: 'button', variant: 'primary', text: 'Erase', onTap: function () { var r = kite.pkg.uninstall(confirmRemove.id, false); kite.toast(r.ok ? 'Removed' : r.error); confirmRemove = null; kite.invalidate(); } }
    ] }
  ] }] }] };
}

function render() {
  if (stage == 'review') return review();
  if (stage == 'working') return working();
  if (stage == 'done') return done();
  if (stage == 'failed') return failed();
  return list();
}
