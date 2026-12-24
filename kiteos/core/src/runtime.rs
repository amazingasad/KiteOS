//! KiteOS app runtime: manifest, one script interpreter per app, the `kite.*` native API,
//! declarative-UI rendering, input dispatch and the in-app web view driver.
//!
//! An app is a folder `/apps/<id>/` holding `manifest.json` + the entry script. The script defines
//! `render()` (returns a UI tree) and optional hooks: `onStart(args)`, `onTick(dt)`, `onKey(e)`,
//! `onBack()` (return true when handled), `onCorner(name)`, `onResume()`, `onPause()`.
use crate::fs::Vfs;
use crate::gfx::*;
use crate::image::{self, ImageCache};
use crate::input::{Gesture, Key};
use crate::math::*;
use crate::media::*;
use crate::net::HttpResponse;
use crate::script::{json, Interp, Value};
use crate::theme::Theme;
use crate::ui::*;
use crate::web::{FetchRes, Page};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

// ===================================================================== manifest
#[derive(Clone, Debug)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: Argb,
    pub entry: String,
    pub perms: Vec<String>,
    pub version: String,
    pub desc: String,
    pub hidden: bool,
    /// Folder the app lives in: `/apps/<id>` (built-in) or `/data/.apps/<id>` (installed).
    pub dir: String,
    pub system: bool,
}

impl Manifest {
    pub fn parse(src: &str) -> Result<Manifest, String> {
        let v = json::parse(src)?;
        let id = v.get_str("id").ok_or("manifest: missing id")?;
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-') {
            return Err(format!("manifest: bad id '{}'", id));
        }
        let name = v.get_str("name").ok_or("manifest: missing name")?;
        let entry = v.get_str("entry").unwrap_or_else(|| "main.ks".to_string());
        if entry.contains("..") {
            return Err("manifest: bad entry".to_string());
        }
        let color = v.get_str("color").and_then(|c| parse_hex(&c)).unwrap_or(0xFFFF_7A59);
        let perms = v.get("permissions").items().iter().map(|p| p.to_str()).collect();
        Ok(Manifest {
            id,
            name,
            icon: v.get_str("icon").unwrap_or_else(|| "app".to_string()),
            color,
            entry,
            perms,
            version: v.get_str("version").unwrap_or_else(|| "1.0".to_string()),
            desc: v.get_str("description").unwrap_or_default(),
            hidden: v.get_bool("hidden", false),
            dir: String::new(),
            system: true,
        })
    }
    pub fn has(&self, p: &str) -> bool {
        self.perms.iter().any(|x| x == p)
    }
}

// ===================================================================== shared system state
pub struct Notif {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub body: String,
    pub t: u64,
}

pub enum Req {
    Launch(String, String),
    Home,
    Exit(String),
    Power(bool),
    Vibrate(u32),
    Screenshot,
    Lock,
    Recents,
    HostExport(String, Vec<u8>),
}

pub struct HttpReq {
    pub id: u32,
    pub url: String,
    pub method: String,
    pub body: Vec<u8>,
    pub headers: Vec<(String, String)>,
}

pub struct Sys {
    pub vfs: Vfs,
    pub settings: BTreeMap<String, String>,
    pub settings_dirty: bool,
    pub notifs: Vec<Notif>,
    pub next_notif: u32,
    pub toasts: Vec<String>,
    pub reqs: Vec<Req>,
    pub mixer: Mixer,
    pub pcm_cache: BTreeMap<String, Rc<Pcm>>,
    pub http_queue: Vec<HttpReq>,
    pub http_done: Vec<(u32, Result<HttpResponse, String>)>,
    pub http_owner: BTreeMap<u32, String>,
    pub next_http: u32,
    pub net_up: bool,
    pub net_ip: String,
    pub battery: (u8, bool),
    pub now_ms: u64,
    pub unix: u64,
    pub apps: Vec<Manifest>,
    /// Bumped whenever the installed-app list changes (install/uninstall/update).
    pub apps_rev: u32,
    pub running: Vec<String>,
    pub hal_name: String,
    pub clipboard: String,
    pub logs: Vec<String>,
    pub size: (i32, i32),
}
pub type SysRef = Rc<RefCell<Sys>>;

impl Sys {
    pub fn new(vfs: Vfs) -> Sys {
        Sys {
            vfs,
            settings: BTreeMap::new(),
            settings_dirty: false,
            notifs: Vec::new(),
            next_notif: 1,
            toasts: Vec::new(),
            reqs: Vec::new(),
            mixer: Mixer::new(),
            pcm_cache: BTreeMap::new(),
            http_queue: Vec::new(),
            http_done: Vec::new(),
            http_owner: BTreeMap::new(),
            next_http: 1,
            net_up: false,
            net_ip: String::new(),
            battery: (100, false),
            now_ms: 0,
            unix: 0,
            apps: Vec::new(),
            apps_rev: 0,
            running: Vec::new(),
            hal_name: String::new(),
            clipboard: String::new(),
            logs: Vec::new(),
            size: (0, 0),
        }
    }
    /// Scan built-in (`/apps`) and installed (`/data/.apps`) applications.
    pub fn reload_apps(&mut self) {
        let mut out: Vec<Manifest> = Vec::new();
        for (base, system) in [("/apps", true), ("/data/.apps", false)] {
            for d in self.vfs.list(base) {
                let id = d.trim_end_matches('/').to_string();
                if !d.ends_with('/') {
                    continue;
                }
                let dir = format!("{}/{}", base, id);
                if let Some(t) = self.vfs.read_string(&format!("{}/manifest.json", dir)) {
                    match Manifest::parse(&t) {
                        Ok(mut m) => {
                            if out.iter().any(|o| o.id == m.id) {
                                self.logs.push(format!("app {}: duplicate id ignored", id));
                                continue;
                            }
                            m.dir = dir;
                            m.system = system;
                            out.push(m);
                        }
                        Err(e) => self.logs.push(format!("app {}: {}", id, e)),
                    }
                }
            }
        }
        let order = ["browser", "files", "gallery", "music", "media", "store", "settings", "2048", "chess", "ludo", "cards"];
        out.sort_by(|a, b| {
            let (pa, pb) = (order.iter().position(|o| *o == a.id).unwrap_or(99), order.iter().position(|o| *o == b.id).unwrap_or(99));
            pa.cmp(&pb).then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        self.apps = out;
        self.apps_rev += 1;
    }
    pub fn get(&self, k: &str, d: &str) -> String {
        self.settings.get(k).cloned().unwrap_or_else(|| d.to_string())
    }
    pub fn get_num(&self, k: &str, d: f32) -> f32 {
        self.settings.get(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(d)
    }
    pub fn set(&mut self, k: &str, v: &str) {
        if self.settings.get(k).map(|s| s.as_str()) != Some(v) {
            self.settings.insert(k.to_string(), v.to_string());
            self.settings_dirty = true;
        }
    }
    pub fn load_settings(&mut self) {
        if let Some(t) = self.vfs.read_string("/data/settings.json") {
            if let Ok(Value::Obj(o)) = json::parse(&t) {
                for (k, val) in o.borrow().iter() {
                    self.settings.insert(k.clone(), val.to_str());
                }
            }
        }
    }
    pub fn save_settings(&mut self) {
        let o = Value::new_obj();
        for (k, v) in &self.settings {
            o.borrow_mut().insert(k.clone(), Value::str(v));
        }
        if let Some(s) = json::stringify(&Value::Obj(o), true) {
            let _ = self.vfs.write("/data/settings.json", s.as_bytes());
        }
        self.settings_dirty = false;
    }
    pub fn notify(&mut self, app: &str, title: &str, body: &str) {
        let id = self.next_notif;
        self.next_notif += 1;
        let t = self.unix;
        self.notifs.push(Notif { id, app: app.to_string(), title: title.to_string(), body: body.to_string(), t });
        if self.notifs.len() > 40 {
            self.notifs.remove(0);
        }
    }
    pub fn app_name(&self, id: &str) -> String {
        self.apps.iter().find(|a| a.id == id).map(|a| a.name.clone()).unwrap_or_else(|| id.to_string())
    }
    pub fn load_pcm(&mut self, path: &str) -> Result<Rc<Pcm>, String> {
        if let Some(p) = self.pcm_cache.get(path) {
            return Ok(p.clone());
        }
        let d = self.vfs.read(path).ok_or_else(|| format!("no such file: {}", path))?;
        let p = Rc::new(decode_wav(&d)?);
        if self.pcm_cache.len() > 12 {
            self.pcm_cache.clear();
        }
        self.pcm_cache.insert(path.to_string(), p.clone());
        Ok(p)
    }
}

// ===================================================================== per-app shared state
struct Timer {
    id: u32,
    at: u64,
    every: Option<u64>,
    f: Value,
}

enum Job {
    Doc { push: bool },
    Res { url: String, img: bool },
    Fetch { fid: u32 },
}

struct Slot {
    page: Page,
    hist: Vec<String>,
    pos: usize,
    jobs: BTreeMap<u32, Job>,
    loading: bool,
    error: String,
    /// files the page saved into /home/Downloads (name, path, size, url), drained by `kite.web.takeDownloads`
    downloads: Vec<(String, String, usize, String)>,
    /// permission prompts waiting for the user: (id, origin, name)
    perms: Vec<(u32, String, String)>,
}

#[derive(Default)]
struct Shared {
    timers: Vec<Timer>,
    next_timer: u32,
    dirty: bool,
    exit: bool,
    pages: BTreeMap<u32, Slot>,
    next_page: u32,
    videos: BTreeMap<u32, Kmv>,
    next_vid: u32,
    http_cbs: BTreeMap<u32, (Value, Option<String>)>,
    pending_imgs: Vec<(String, Surface)>,
    now_ms: u64,
    lw: f32,
    lh: f32,
    cmds: Vec<(u32, u8, String, String)>,
    events: Vec<String>,
}
type ShRef = Rc<RefCell<Shared>>;

fn arg(a: &[Value], i: usize) -> Value {
    a.get(i).cloned().unwrap_or(Value::Undef)
}
fn s_arg(a: &[Value], i: usize) -> String {
    arg(a, i).to_str()
}
fn num(n: f64) -> Value {
    Value::Num(n)
}
fn bytes_text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).to_string()
}
fn guess_type(path: &str) -> &'static str {
    let p = path.to_ascii_lowercase();
    if p.ends_with(".html") || p.ends_with(".htm") {
        "text/html"
    } else if p.ends_with(".css") {
        "text/css"
    } else if p.ends_with(".png") || p.ends_with(".jpg") || p.ends_with(".jpeg") || p.ends_with(".bmp") {
        "image/*"
    } else {
        "text/plain"
    }
}
pub fn is_local_url(u: &str) -> bool {
    u.starts_with("file://") || u.starts_with("kite://")
}
fn local_path(u: &str) -> String {
    let p = u.trim_start_matches("file://").trim_start_matches("kite://");
    let p = p.split(['#', '?']).next().unwrap_or("");
    crate::fs::normalize(p)
}
pub fn err_page(url: &str, msg: &str) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let low = msg.to_ascii_lowercase();
    let (title, hint) = if low.contains("offline") || low.contains("network is down") || low.contains("no network") {
        ("You're offline", "Check Wi-Fi or mobile data, then try again.")
    } else if low.contains("not found") && !url.starts_with("http") {
        ("File not found", "This file was moved or deleted.")
    } else if low.contains("resolve") || low.contains("dns") || low.contains("lookup") {
        ("Server not found", "Check the address for typing mistakes.")
    } else if low.contains("timed out") || low.contains("timeout") {
        ("Connection timed out", "The server took too long to respond.")
    } else if low.contains("tls") || low.contains("https") || low.contains("certificate") {
        ("Secure connection failed", "HTTPS needs the host phone's network stack: run KiteOS inside KiteRunner, or try the http:// version of the site.")
    } else if low.contains("status") {
        ("The server returned an error", "The site is reachable but could not serve this page.")
    } else {
        ("Can't open this page", "Something went wrong while loading it.")
    };
    format!("<html><head><title>{t}</title><style>body{{margin:0;padding:28px 22px;background:#f6f7fb;color:#14172b;font-family:sans-serif}}h2{{margin:0 0 8px 0;font-size:22px}}.u{{color:#5c618f;font-size:13px;margin:6px 0 14px 0}}.m{{color:#8a8fb5;font-size:12px;margin-bottom:18px}}a{{display:inline-block;padding:10px 18px;background:#3e6bff;color:#ffffff;border-radius:18px}}</style></head><body><h2>{t}</h2><p>{h}</p><p class=\"u\">{u}</p><p class=\"m\">{m}</p><a href=\"{ur}\">Try again</a></body></html>", t = title, h = hint, u = esc(url), ur = esc(url), m = esc(msg))
}

fn fs_allowed(man: &Manifest, path: &str, write: bool) -> bool {
    let p = crate::fs::normalize(path);
    let own = format!("/data/{}/", man.id);
    if p.starts_with(&own) {
        return true;
    }
    if write && (p == "/data/.apps" || p.starts_with("/data/.apps/")) {
        return false; // only the package manager may touch installed apps
    }
    if !man.dir.is_empty() && p.starts_with(&format!("{}/", man.dir)) && !write {
        return true;
    }
    if !man.has("fs") {
        return !write && (p.starts_with("/media/") || p.starts_with("/apps/") || p.starts_with("/system/"));
    }
    if write {
        p.starts_with("/data/") || p.starts_with("/media/") || p.starts_with("/home/")
    } else {
        true
    }
}

// ===================================================================== App
pub struct App {
    pub man: Manifest,
    pub interp: Interp,
    sys: SysRef,
    sh: ShRef,
    pub th: Theme,
    root: Option<Node>,
    pub ui: UiState,
    imgs: ImageCache,
    wimgs: ImageCache,
    pub surf: Surface,
    pub dp: f32,
    pub dirty: bool,
    pub repaint: bool,
    has_tick: bool,
    pan_node: Option<u32>,
    pan_last: f32,
    pub last_err: String,
    pub started: bool,
    pub t: f32,
    last_tick_ms: u64,
    /// Set by the app chrome (back circle / Back softkey) and polled by the shell.
    pub back_req: bool,
}

impl App {
    pub fn launch(man: Manifest, sys: SysRef, th: Theme, lw: i32, lh: i32, dp: f32, args: &str) -> Result<App, String> {
        let src = {
            let s = sys.borrow();
            let path = format!("{}/{}", if man.dir.is_empty() { format!("/apps/{}", man.id) } else { man.dir.clone() }, man.entry);
            s.vfs.read_string(&path).ok_or_else(|| format!("cannot read {}", path))?
        };
        let sh: ShRef = Rc::new(RefCell::new(Shared { lw: lw as f32, lh: lh as f32, next_timer: 1, next_page: 1, next_vid: 1, ..Default::default() }));
        let mut imgs = ImageCache::new();
        let s2 = sys.clone();
        imgs.loader = Some(Rc::new(move |p: &str| s2.borrow().vfs.read(p)));
        let mut wimgs = ImageCache::new();
        wimgs.max_pixels = 12_000_000;
        let mut app = App {
            man,
            interp: Interp::new(),
            sys,
            sh,
            th,
            root: None,
            ui: UiState::default(),
            imgs,
            wimgs,
            surf: Surface::new_scaled(lw, lh, dp.max(0.5)),
            dp,
            dirty: true,
            repaint: true,
            has_tick: false,
            pan_node: None,
            pan_last: 0.0,
            last_err: String::new(),
            started: false,
            t: 0.0,
            last_tick_ms: 0,
            back_req: false,
        };
        app.install_api();
        app.interp.limit = 20_000_000;
        app.interp.now_ms = app.sys.borrow().now_ms;
        app.interp.begin_event();
        let nm = app.man.name.clone();
        app.interp.define_global("__appname", Value::string(nm));
        if let Err(e) = app.interp.run(include_str!("prelude.ks")) {
            return Err(format!("chrome prelude: {}", e));
        }
        if let Err(e) = app.interp.run(&src) {
            return Err(format!("{}: {}", app.man.id, e));
        }
        app.has_tick = app.interp.global("onTick").map(|f| f.is_callable()).unwrap_or(false);
        let a = json::parse(args).unwrap_or(Value::Undef);
        app.hook("onStart", &[a]);
        app.started = true;
        Ok(app)
    }

    pub fn log(&mut self, s: &str) {
        let line = format!("[{}] {}", self.man.id, s);
        self.sys.borrow_mut().logs.push(line);
    }

    fn fail(&mut self, e: Value) {
        let msg = format!("{}: {}", e.get("name").to_str(), e.get("message").to_str());
        self.last_err = msg.clone();
        self.log(&msg);
        let name = self.man.name.clone();
        self.sys.borrow_mut().toasts.push(format!("{} error: {}", name, e.get("message").to_str()));
    }

    /// Call a global hook if defined. Returns its value. Marks the UI dirty.
    pub fn hook(&mut self, name: &str, args: &[Value]) -> Value {
        let v = self.hook_quiet(name, args);
        self.dirty = true;
        v
    }
    /// Like `hook` but does not force a re-render (apps call `kite.invalidate()` themselves).
    fn hook_quiet(&mut self, name: &str, args: &[Value]) -> Value {
        self.interp.now_ms = self.sys.borrow().now_ms;
        self.interp.begin_event();
        let r = self.interp.call_global(name, args);
        self.flush_logs();
        match r {
            Some(Ok(v)) => v,
            Some(Err(e)) => {
                self.fail(e);
                self.dirty = true;
                Value::Undef
            }
            None => Value::Undef,
        }
    }
    fn call_cb(&mut self, f: &Value, args: &[Value]) -> Value {
        if !f.is_callable() {
            return Value::Undef;
        }
        self.interp.now_ms = self.sys.borrow().now_ms;
        self.interp.begin_event();
        let r = self.interp.call(f, &Value::Undef, args);
        self.flush_logs();
        self.dirty = true;
        match r {
            Ok(v) => v,
            Err(e) => {
                self.fail(e);
                Value::Undef
            }
        }
    }
    fn flush_logs(&mut self) {
        if !self.interp.logs.is_empty() {
            let id = self.man.id.clone();
            let mut s = self.sys.borrow_mut();
            for l in self.interp.logs.drain(..) {
                s.logs.push(format!("[{}] {}", id, l));
            }
            if s.logs.len() > 400 {
                let n = s.logs.len() - 400;
                s.logs.drain(0..n);
            }
        }
    }

    pub fn wants_exit(&self) -> bool {
        self.sh.borrow().exit
    }
    pub fn wants_keyboard(&self) -> bool {
        if self.ui.focus.is_some() {
            return true;
        }
        let sh = self.sh.borrow();
        sh.pages.values().any(|s| s.page.has_focus())
    }
    pub fn resize(&mut self, lw: i32, lh: i32) {
        let k = self.dp.max(0.5);
        if lw != self.surf.lw() as i32 || lh != self.surf.lh() as i32 || (self.surf.k - k).abs() > 0.001 {
            self.surf = Surface::new_scaled(lw, lh, k);
            if let Some(k) = self.interp.global("kite") {
                let sz = k.get("size");
                sz.set("w", Value::Num(lw as f64));
                sz.set("h", Value::Num(lh as f64));
                let fu = k.get("full");
                fu.set("w", Value::Num(lw as f64));
                fu.set("h", Value::Num(lh as f64));
            }
            let mut sh = self.sh.borrow_mut();
            sh.lw = lw as f32;
            sh.lh = lh as f32;
            drop(sh);
            self.dirty = true;
        }
    }
    pub fn set_theme(&mut self, th: Theme) {
        self.th = th;
        self.dirty = true;
    }
    fn drain_events(&mut self) {
        let ev: Vec<String> = core::mem::take(&mut self.sh.borrow_mut().events);
        for e in ev {
            if e == "back" {
                self.back_req = true;
            }
        }
    }
    pub fn back(&mut self) -> bool {
        self.hook("onBack", &[]).truthy()
    }
    pub fn corner(&mut self, name: &str) -> bool {
        self.hook("onCorner", &[Value::str(name)]).truthy()
    }
    pub fn lifecycle(&mut self, resumed: bool) {
        self.hook(if resumed { "onResume" } else { "onPause" }, &[]);
    }
    pub fn new_args(&mut self, args: &str) {
        let a = json::parse(args).unwrap_or(Value::Undef);
        self.hook("onNewArgs", &[a]);
    }

    // ----------------------------------------------------------------- frame update
    /// Advance timers/animations. Returns true if the surface changed and must be re-composited.
    pub fn update(&mut self, now_ms: u64, dt: f32, visible: bool) -> bool {
        self.t += dt;
        self.sh.borrow_mut().now_ms = now_ms;
        let due: Vec<Value> = {
            let mut sh = self.sh.borrow_mut();
            let mut due = Vec::new();
            let mut keep = Vec::new();
            for mut t in sh.timers.drain(..) {
                if t.at <= now_ms {
                    due.push(t.f.clone());
                    if let Some(e) = t.every {
                        t.at = now_ms + e.max(1);
                        keep.push(t);
                    }
                } else {
                    keep.push(t);
                }
            }
            sh.timers = keep;
            due
        };
        for f in due {
            self.call_cb(&f, &[]);
        }
        if self.has_tick && (visible || self.man.has("background")) {
            let step = if self.last_tick_ms == 0 { dt } else { (now_ms.saturating_sub(self.last_tick_ms)) as f32 / 1000.0 };
            self.last_tick_ms = now_ms;
            self.hook_quiet("onTick", &[num(minf(step, 0.1) as f64)]);
        }
        self.run_web_cmds();
        if self.pump_web(now_ms, dt) {
            self.repaint = true;
        }
        if self.sh.borrow().dirty {
            self.sh.borrow_mut().dirty = false;
            self.dirty = true;
        }
        self.drain_events();
        self.ui.update(dt);
        let animating = self.ui.animating();
        if !visible {
            return false;
        }
        let mut changed = false;
        if self.dirty || self.root.is_none() {
            self.rerender();
            changed = true;
        }
        if changed || self.repaint || animating || self.ui.focus.is_some() {
            self.paint();
            self.repaint = false;
            return true;
        }
        false
    }

    fn rerender(&mut self) {
        self.dirty = false;
        let pending: Vec<(String, Surface)> = core::mem::take(&mut self.sh.borrow_mut().pending_imgs);
        for (k, s) in pending {
            self.imgs.insert(&k, s);
        }
        self.interp.now_ms = self.sys.borrow().now_ms;
        self.interp.begin_event();
        let view = match self.interp.call_global("__frame", &[]) {
            Some(Ok(v)) => v,
            Some(Err(e)) => {
                self.fail(e);
                self.error_view()
            }
            None => self.error_view(),
        };
        self.flush_logs();
        if let Some(mut root) = build(&view, &self.th, 0, 0, 0) {
            layout(&mut root, 0.0, 0.0, self.surf.lw(), self.surf.lh(), &mut self.imgs);
            let mut rects = Vec::new();
            collect_web(&root, &mut rects);
            for (id, r) in rects {
                if let Some(s) = self.sh.borrow_mut().pages.get_mut(&id) {
                    s.page.resize(r.w, r.h);
                }
            }
            self.root = Some(root);
        }
    }
    fn error_view(&self) -> Value {
        let msg = if self.last_err.is_empty() { "this app defines no render()".to_string() } else { self.last_err.clone() };
        Value::obj_from(vec![
            ("type", Value::str("column")),
            ("padding", num(20.0)),
            ("gap", num(10.0)),
            ("children", Value::arr(vec![Value::obj_from(vec![("type", Value::str("text")), ("text", Value::str("App error")), ("size", num(22.0)), ("bold", Value::Bool(true)), ("color", Value::str("danger"))]), Value::obj_from(vec![("type", Value::str("text")), ("text", Value::string(msg)), ("color", Value::str("subtext"))])])),
        ])
    }

    pub fn paint(&mut self) {
        let (w, h) = (self.surf.lw(), self.surf.lh());
        let bgp = self.th.background(w, h);
        self.surf.rrect(0.0, 0.0, w, h, 0.0, bgp);
        let th = self.th;
        let sh = self.sh.clone();
        let t = self.t;
        let wimgs = &mut self.wimgs;
        let mut cb = |g: &mut Surface, id: u32, r: Rect, _a: f32| {
            let shb = sh.borrow();
            if let Some(s) = shb.pages.get(&id) {
                s.page.paint(g, r.x, r.y, &th, wimgs);
            }
        };
        if let Some(root) = &self.root {
            let mut ctx = PaintCtx { g: &mut self.surf, th: &th, imgs: &mut self.imgs, st: &mut self.ui, web_paint: Some(&mut cb), t };
            paint(root, &mut ctx, 0.0, 0.0, 1.0);
        }
        if self.ui.dpad {
            if let Some(id) = self.ui.dfocus {
                let list = self.visible_focusables();
                if let Some(f) = list.iter().find(|f| f.id == id) {
                    let vis = match &f.scroll {
                        Some((_, vp, _)) => f.r.y + f.r.h > vp.y && f.r.y < vp.y + vp.h,
                        None => true,
                    };
                    if vis {
                        let rad = if f.radius > 0.0 { f.radius + 2.0 } else { 8.0 };
                        self.surf.rrect_stroke(f.r.x + 1.0, f.r.y + 1.0, f.r.w - 2.0, f.r.h - 2.0, rad, 3.0, self.th.accent2);
                    }
                }
            }
        }
    }

    // ----------------------------------------------------------------- web driver
    fn pump_web(&mut self, now_ms: u64, dt: f32) -> bool {
        let ids: Vec<u32> = self.sh.borrow().pages.keys().cloned().collect();
        let mut changed = false;
        for id in ids {
            let (reqs, nav, alerts, ticked) = {
                let mut sh = self.sh.borrow_mut();
                let Some(s) = sh.pages.get_mut(&id) else { continue };
                let ticked = s.page.tick(now_ms, dt);
                let reqs = s.page.take_requests();
                let nav = s.page.take_js_nav();
                let alerts = s.page.alerts();
                (reqs, nav, alerts, ticked)
            };
            if ticked || !reqs.is_empty() {
                changed = true;
            }
            for a in alerts {
                self.sys.borrow_mut().toasts.push(a);
            }
            for (url, kind) in reqs {
                self.fetch_resource(id, &url, kind == 1);
            }
            // site data written by page scripts, fetch() calls and permission prompts
            let (store, cw, fetches, perms, purl) = {
                let mut sh = self.sh.borrow_mut();
                let Some(s) = sh.pages.get_mut(&id) else { continue };
                (s.page.take_storage(), s.page.take_cookie_writes(), s.page.take_fetches(), s.page.take_perm_requests(), s.page.url.clone())
            };
            if let Some((origin, data)) = store {
                if origin != "local" || purl.starts_with("kite:") || purl.starts_with("file:") {
                    self.site_save(&origin, &data);
                }
            }
            if !cw.is_empty() {
                self.absorb_cookies(&purl, &cw);
            }
            for f in fetches {
                self.start_fetch(id, f);
            }
            for (pid, name) in perms {
                let origin = crate::web::origin_of(&purl);
                match self.perm_lookup(&origin, &name) {
                    Some(g) => {
                        if let Some(s) = self.sh.borrow_mut().pages.get_mut(&id) {
                            s.page.provide_perm(pid, g);
                        }
                    }
                    None => {
                        if let Some(s) = self.sh.borrow_mut().pages.get_mut(&id) {
                            s.perms.push((pid, origin, name));
                        }
                    }
                }
                changed = true;
            }
            if let Some(n) = nav {
                self.navigate(id, &n.url, &n.method, n.body, true);
                changed = true;
            }
        }
        changed
    }

    fn start_fetch(&mut self, slot: u32, f: crate::web::FetchReq) {
        if is_local_url(&f.url) {
            let d = self.sys.borrow().vfs.read(&local_path(&f.url));
            let out = match d {
                Some(b) => Ok(FetchRes { status: 200, headers: vec![("content-type".to_string(), guess_type(&f.url).to_string())], body: b, url: f.url.clone() }),
                None => Ok(FetchRes { status: 404, headers: Vec::new(), body: Vec::new(), url: f.url.clone() }),
            };
            if let Some(s) = self.sh.borrow_mut().pages.get_mut(&slot) {
                s.page.provide_fetch(f.id, out);
            }
        } else if f.url.starts_with("http://") || f.url.starts_with("https://") {
            if !self.sys.borrow().net_up {
                if let Some(s) = self.sh.borrow_mut().pages.get_mut(&slot) {
                    s.page.provide_fetch(f.id, Err("offline".to_string()));
                }
                return;
            }
            let mut hdrs = f.headers.clone();
            if !hdrs.iter().any(|(k, _)| k.eq_ignore_ascii_case("cookie")) {
                if let Some(c) = self.cookie_header(&f.url) {
                    hdrs.push(("Cookie".to_string(), c));
                }
            }
            let id = self.queue_http(&f.url, &f.method, f.body.clone(), hdrs);
            if let Some(s) = self.sh.borrow_mut().pages.get_mut(&slot) {
                s.jobs.insert(id, Job::Fetch { fid: f.id });
            }
        } else if let Some(s) = self.sh.borrow_mut().pages.get_mut(&slot) {
            s.page.provide_fetch(f.id, Err("unsupported URL scheme".to_string()));
        }
    }

    fn fetch_resource(&mut self, slot: u32, url: &str, img: bool) {
        let base = self.sh.borrow().pages.get(&slot).map(|s| s.page.url.clone()).unwrap_or_default();
        let url = crate::net::resolve_url(&base, url);
        if is_local_url(&url) {
            let d = self.sys.borrow().vfs.read(&local_path(&url));
            self.finish_resource(slot, &url, img, d);
        } else if url.starts_with("http://") || url.starts_with("https://") {
            let id = self.queue_http(&url, "GET", Vec::new(), Vec::new());
            if let Some(s) = self.sh.borrow_mut().pages.get_mut(&slot) {
                s.jobs.insert(id, Job::Res { url: url.clone(), img });
            }
        } else {
            self.finish_resource(slot, &url, img, None);
        }
    }
    fn finish_resource(&mut self, slot: u32, url: &str, img: bool, data: Option<Vec<u8>>) {
        if img {
            let dec = data.and_then(|d| image::decode(&d, 2048).ok());
            let size = dec.as_ref().map(|s| (s.w as f32, s.h as f32));
            if let Some(s) = dec {
                self.wimgs.insert(url, s);
            }
            if let Some(s) = self.sh.borrow_mut().pages.get_mut(&slot) {
                s.page.provide_image(url, size);
            }
        } else if let Some(s) = self.sh.borrow_mut().pages.get_mut(&slot) {
            s.page.provide(url, data);
        }
        self.repaint = true;
    }
    fn queue_http(&mut self, url: &str, method: &str, body: Vec<u8>, headers: Vec<(String, String)>) -> u32 {
        let mut s = self.sys.borrow_mut();
        let id = s.next_http;
        s.next_http += 1;
        s.http_owner.insert(id, self.man.id.clone());
        s.http_queue.push(HttpReq { id, url: url.to_string(), method: method.to_string(), body, headers });
        id
    }

    // ------------------------------------------------------------ browser site data
    fn jar_load(&self) -> BTreeMap<String, BTreeMap<String, String>> {
        let mut out = BTreeMap::new();
        if let Some(d) = self.sys.borrow().vfs.read("/data/browser/cookies.json") {
            if let Ok(v) = json::parse(&bytes_text(&d)) {
                if let Value::Obj(o) = v {
                    for (host, c) in o.borrow().iter() {
                        let mut m = BTreeMap::new();
                        if let Value::Obj(co) = c {
                            for (k, v) in co.borrow().iter() {
                                m.insert(k.clone(), v.to_str());
                            }
                        }
                        out.insert(host.clone(), m);
                    }
                }
            }
        }
        out
    }
    fn jar_save(&self, jar: &BTreeMap<String, BTreeMap<String, String>>) {
        let o = Value::new_obj();
        for (h, c) in jar {
            let co = Value::new_obj();
            for (k, v) in c {
                co.borrow_mut().insert(k.clone(), Value::str(v));
            }
            o.borrow_mut().insert(h.clone(), Value::Obj(co));
        }
        if let Some(t) = json::stringify(&Value::Obj(o), false) {
            let mut sys = self.sys.borrow_mut();
            sys.vfs.mkdir("/data/browser");
            let _ = sys.vfs.write("/data/browser/cookies.json", t.as_bytes());
        }
    }
    fn cookie_header(&self, url: &str) -> Option<String> {
        let host = crate::web::host_of(url);
        let jar = self.jar_load();
        let c = jar.get(&host)?;
        if c.is_empty() {
            return None;
        }
        Some(c.iter().map(|(k, v)| format!("{}={}", k, v)).collect::<Vec<_>>().join("; "))
    }
    /// Apply raw `Set-Cookie` / `document.cookie = ...` strings for the host of `url`.
    fn absorb_cookies(&self, url: &str, raw: &[String]) {
        if raw.is_empty() {
            return;
        }
        let host = crate::web::host_of(url);
        if host.is_empty() {
            return;
        }
        let mut jar = self.jar_load();
        let e = jar.entry(host).or_default();
        for r in raw {
            let first = r.split(';').next().unwrap_or("");
            let lower = r.to_ascii_lowercase();
            if let Some((k, v)) = first.split_once('=') {
                if lower.contains("max-age=0") || lower.contains("max-age=-") || lower.contains("1970") {
                    e.remove(k.trim());
                } else {
                    e.insert(k.trim().to_string(), v.trim().to_string());
                }
            }
        }
        self.jar_save(&jar);
    }
    fn site_path(origin: &str) -> String {
        let safe: String = origin.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
        format!("/data/browser/sites/{}.json", safe)
    }
    fn site_load(&self, origin: &str) -> BTreeMap<String, String> {
        let mut m = BTreeMap::new();
        if origin == "about:blank" {
            return m;
        }
        if let Some(d) = self.sys.borrow().vfs.read(&Self::site_path(origin)) {
            if let Ok(Value::Obj(o)) = json::parse(&bytes_text(&d)) {
                for (k, v) in o.borrow().iter() {
                    m.insert(k.clone(), v.to_str());
                }
            }
        }
        m
    }
    fn site_save(&self, origin: &str, data: &BTreeMap<String, String>) {
        let o = Value::new_obj();
        for (k, v) in data {
            o.borrow_mut().insert(k.clone(), Value::str(v));
        }
        if let Some(t) = json::stringify(&Value::Obj(o), false) {
            let mut sys = self.sys.borrow_mut();
            sys.vfs.mkdir("/data/browser/sites");
            let _ = sys.vfs.write(&Self::site_path(origin), t.as_bytes());
        }
    }
    fn perm_lookup(&self, origin: &str, name: &str) -> Option<bool> {
        let d = self.sys.borrow().vfs.read("/data/browser/permissions.json")?;
        let v = json::parse(&bytes_text(&d)).ok()?;
        match v.get(origin).get(name) {
            Value::Bool(b) => Some(b),
            _ => None,
        }
    }
    fn unique_download_name(&self, name: &str) -> String {
        let clean: String = name.chars().map(|c| if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' || c == ' ' { c } else { '_' }).collect();
        let clean = if clean.trim_matches('.').is_empty() { "download".to_string() } else { clean };
        let sys = self.sys.borrow();
        let mut cand = format!("/home/Downloads/{}", clean);
        let mut n = 1;
        while sys.vfs.read(&cand).is_some() {
            let (stem, ext) = match clean.rfind('.') {
                Some(i) if i > 0 => (&clean[..i], &clean[i..]),
                _ => (clean.as_str(), ""),
            };
            cand = format!("/home/Downloads/{} ({}){}", stem, n, ext);
            n += 1;
        }
        cand
    }

    pub fn navigate(&mut self, slot: u32, url: &str, method: &str, body: Vec<u8>, push: bool) {
        let base = self.sh.borrow().pages.get(&slot).map(|s| s.page.url.clone()).unwrap_or_default();
        let url = if url.starts_with("about:") || url.starts_with("data:") { url.to_string() } else { crate::net::resolve_url(&base, url) };
        if let Some(s) = self.sh.borrow_mut().pages.get_mut(&slot) {
            s.error.clear();
        }
        if is_local_url(&url) {
            let d = self.sys.borrow().vfs.read(&local_path(&url));
            match d {
                Some(d) => {
                    if guess_type(&url) == "image/*" {
                        let html = format!("<html><body style=\"margin:0;background:#000\"><img src=\"{}\" style=\"width:100%\"></body></html>", url);
                        self.load_doc(slot, &url, &html, push);
                    } else {
                        self.load_doc(slot, &url, &bytes_text(&d), push);
                    }
                }
                None => {
                    let h = err_page(&url, "File not found");
                    self.load_doc(slot, &url, &h, push);
                }
            }
        } else if url == "about:blank" || url.is_empty() {
            self.load_doc(slot, "about:blank", "<html><body></body></html>", push);
        } else if url.starts_with("http://") || url.starts_with("https://") {
            if !valid_web_url(&url) {
                let h = err_page(&url, "Invalid address");
                self.load_doc(slot, &url, &h, push);
                return;
            }
            if !self.sys.borrow().net_up {
                let h = err_page(&url, "You're offline: no network connection");
                self.load_doc(slot, &url, &h, push);
                return;
            }
            let mut hdrs = if method == "POST" { vec![("Content-Type".to_string(), "application/x-www-form-urlencoded".to_string())] } else { Vec::new() };
            if let Some(c) = self.cookie_header(&url) {
                hdrs.push(("Cookie".to_string(), c));
            }
            let id = self.queue_http(&url, method, body, hdrs);
            if let Some(s) = self.sh.borrow_mut().pages.get_mut(&slot) {
                s.jobs.insert(id, Job::Doc { push });
                s.loading = true;
            }
        } else {
            let h = err_page(&url, "Unsupported address scheme");
            self.load_doc(slot, &url, &h, push);
        }
        self.repaint = true;
    }

    fn load_doc(&mut self, slot: u32, url: &str, html: &str, push: bool) {
        {
            let mut sh = self.sh.borrow_mut();
            let origin = crate::web::origin_of(url);
            let (local, cookies) = if url.starts_with("http") {
                drop(sh);
                let l = self.site_load(&origin);
                let c = self.jar_load().remove(&crate::web::host_of(url)).unwrap_or_default();
                sh = self.sh.borrow_mut();
                (l, c)
            } else if origin == "local" && !url.starts_with("about:") {
                drop(sh);
                let l = self.site_load("local");
                sh = self.sh.borrow_mut();
                (l, BTreeMap::new())
            } else {
                (BTreeMap::new(), BTreeMap::new())
            };
            if let Some(s) = sh.pages.get_mut(&slot) {
                s.page.load_with(url, html, local, cookies);
                s.loading = false;
                if push {
                    s.hist.truncate(s.pos + 1);
                    if s.hist.last().map(|u| u != url).unwrap_or(true) {
                        s.hist.push(url.to_string());
                    }
                    s.pos = s.hist.len().saturating_sub(1);
                }
            }
        }
        let mut n = ImageCache::new();
        n.max_pixels = 12_000_000;
        self.wimgs = n;
        self.dirty = true;
    }

    /// Route a finished host/network HTTP request back to whoever asked.
    pub fn on_http(&mut self, id: u32, res: Result<HttpResponse, String>) {
        let cb = self.sh.borrow_mut().http_cbs.remove(&id);
        if let Some((f, save)) = cb {
            let o = Value::new_obj();
            match &res {
                Ok(r) => {
                    let mut m = o.borrow_mut();
                    m.insert("ok".into(), Value::Bool(r.status >= 200 && r.status < 400));
                    m.insert("status".into(), num(r.status as f64));
                    m.insert("url".into(), Value::str(&r.url));
                    let h = Value::new_obj();
                    for (k, v) in &r.headers {
                        h.borrow_mut().insert(k.to_ascii_lowercase(), Value::str(v));
                    }
                    m.insert("headers".into(), Value::Obj(h));
                    m.insert("size".into(), num(r.body.len() as f64));
                    drop(m);
                    if let Some(path) = save {
                        let ok = self.sys.borrow_mut().vfs.write(&path, &r.body).is_ok();
                        o.borrow_mut().insert("saved".into(), Value::Bool(ok));
                    } else {
                        o.borrow_mut().insert("text".into(), Value::string(bytes_text(&r.body)));
                    }
                }
                Err(e) => {
                    let mut m = o.borrow_mut();
                    m.insert("ok".into(), Value::Bool(false));
                    m.insert("status".into(), num(0.0));
                    m.insert("error".into(), Value::str(e));
                }
            }
            self.call_cb(&f, &[Value::Obj(o)]);
            return;
        }
        let slot = self.sh.borrow().pages.iter().find(|(_, s)| s.jobs.contains_key(&id)).map(|(k, _)| *k);
        let Some(slot) = slot else { return };
        let job = self.sh.borrow_mut().pages.get_mut(&slot).and_then(|s| s.jobs.remove(&id));
        match job {
            Some(Job::Fetch { fid }) => {
                let url = self.sh.borrow().pages.get(&slot).map(|s| s.page.url.clone()).unwrap_or_default();
                let out = match res {
                    Ok(r) => {
                        let sc: Vec<String> = r.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie")).map(|(_, v)| v.clone()).collect();
                        self.absorb_cookies(&r.url, &sc);
                        Ok(FetchRes { status: r.status, headers: r.headers.clone(), body: r.body.clone(), url: r.url.clone() })
                    }
                    Err(e) => Err(e),
                };
                let _ = url;
                if let Some(s) = self.sh.borrow_mut().pages.get_mut(&slot) {
                    s.page.provide_fetch(fid, out);
                }
                self.repaint = true;
            }
            Some(Job::Doc { push }) => match res {
                Ok(r) => {
                    let sc: Vec<String> = r.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie")).map(|(_, v)| v.clone()).collect();
                    self.absorb_cookies(&r.url, &sc);
                    let ct = r.header("content-type").unwrap_or("").to_ascii_lowercase();
                    let disp = r.header("content-disposition").unwrap_or("").to_string();
                    let ct_main = ct.split(';').next().unwrap_or("").trim().to_string();
                    let is_page = ct_main.is_empty() || ct_main.starts_with("text/") || ct_main.contains("html") || ct_main.contains("xml") || ct_main.starts_with("image/") || ct_main == "application/json";
                    let attachment = disp.to_ascii_lowercase().contains("attachment");
                    if r.status < 400 && (attachment || !is_page) {
                        // not something the engine can show: save it into the OS Downloads folder
                        let mut name = String::new();
                        if let Some(i) = disp.to_ascii_lowercase().find("filename=") {
                            name = disp[i + 9..].trim().trim_matches(|c| c == '"' || c == '\'' || c == ';').to_string();
                        }
                        if name.is_empty() {
                            let path = r.url.split(|c| c == '?' || c == '#').next().unwrap_or("");
                            name = path.rsplit('/').next().unwrap_or("").to_string();
                        }
                        let path = self.unique_download_name(&name);
                        let ok = {
                            let mut sys = self.sys.borrow_mut();
                            sys.vfs.mkdir("/home/Downloads");
                            sys.vfs.write(&path, &r.body).is_ok()
                        };
                        let nm = path.rsplit('/').next().unwrap_or("").to_string();
                        if let Some(s) = self.sh.borrow_mut().pages.get_mut(&slot) {
                            s.loading = false;
                            if ok {
                                s.downloads.push((nm.clone(), path.clone(), r.body.len(), r.url.clone()));
                            } else {
                                s.error = "Could not save the download (storage full?)".to_string();
                            }
                        }
                        if ok {
                            self.sys.borrow_mut().toasts.push(format!("Downloaded {}", nm));
                        }
                        self.repaint = true;
                        return;
                    }
                    let html = if ct.starts_with("image/") {
                        format!("<html><body style=\"margin:0;background:#000\"><img src=\"{}\" style=\"width:100%\"></body></html>", r.url)
                    } else if r.status >= 400 {
                        let body = bytes_text(&r.body);
                        if body.trim().is_empty() {
                            err_page(&r.url, &format!("Server returned status {}", r.status))
                        } else {
                            body
                        }
                    } else if ct.starts_with("text/plain") {
                        format!("<html><body><pre>{}</pre></body></html>", bytes_text(&r.body).replace('&', "&amp;").replace('<', "&lt;"))
                    } else {
                        bytes_text(&r.body)
                    };
                    let u = if r.url.is_empty() { "about:blank".to_string() } else { r.url.clone() };
                    self.load_doc(slot, &u, &html, push);
                }
                Err(e) => {
                    let u = self.sh.borrow().pages.get(&slot).map(|s| s.page.url.clone()).unwrap_or_default();
                    let h = err_page(&u, &e);
                    if let Some(s) = self.sh.borrow_mut().pages.get_mut(&slot) {
                        s.error = e.clone();
                    }
                    self.load_doc(slot, &u, &h, false);
                }
            },
            Some(Job::Res { url, img }) => {
                let data = res.ok().filter(|r| r.status < 400).map(|r| r.body);
                self.finish_resource(slot, &url, img, data);
            }
            None => {}
        }
    }

    // ----------------------------------------------------------------- input
    fn interactive(n: &Node) -> bool {
        match n.kind {
            Kind::Button | Kind::Toggle | Kind::Slider | Kind::Input | Kind::Web => true,
            _ => n.on_tap.is_callable() || n.on_long.is_callable() || n.on_down.is_callable(),
        }
    }
    fn pannable(n: &Node) -> bool {
        match n.kind {
            Kind::Slider | Kind::Web => true,
            Kind::Scroll => n.content > (if n.dir_h { n.r.w } else { n.r.h }) + 0.5,
            _ => n.on_pan.is_callable() || n.on_pinch.is_callable(),
        }
    }
    fn node_info(&self, x: f32, y: f32, pred: &dyn Fn(&Node) -> bool) -> Option<(u32, Kind, Rect)> {
        let root = self.root.as_ref()?;
        hit(root, &self.ui, x, y, pred).map(|n| (n.id, n.kind, n.r))
    }
    fn with_node<R>(&self, id: u32, f: impl FnOnce(&Node) -> R) -> Option<R> {
        self.root.as_ref().and_then(|r| find(r, id)).map(f)
    }
    fn pt(x: f32, y: f32, r: &Rect) -> Value {
        Value::obj_from(vec![("x", num(x as f64)), ("y", num(y as f64)), ("lx", num((x - r.x) as f64)), ("ly", num((y - r.y) as f64)), ("w", num(r.w as f64)), ("h", num(r.h as f64))])
    }

    /// Content gesture in app-local logical coordinates.
    pub fn on_gesture(&mut self, g: &Gesture) {
        if self.root.is_none() {
            return;
        }
        match *g {
            Gesture::Down { x, y } => {
                self.ui.dpad = false;
                let hitn = self.node_info(x, y, &Self::interactive);
                if let Some(root) = &self.root {
                    if let Some(sc) = hit(root, &self.ui, x, y, &|n: &Node| n.kind == Kind::Scroll).map(|n| n.id) {
                        if let Some(s) = self.ui.scroll.get_mut(&sc) {
                            s.vel = 0.0;
                        }
                    }
                }
                if let Some((id, kind, r)) = hitn {
                    self.ui.pressed = Some(id);
                    let f = self.with_node(id, |n| n.on_down.clone()).unwrap_or(Value::Undef);
                    if f.is_callable() {
                        self.call_cb(&f, &[Self::pt(x, y, &r)]);
                    }
                    if kind == Kind::Slider {
                        self.slider_set(id, x);
                        self.ui.slider_drag = Some(id);
                    }
                }
                self.repaint = true;
            }
            Gesture::Up => {
                self.ui.pressed = None;
                self.ui.slider_drag = None;
                self.repaint = true;
            }
            Gesture::Tap { x, y } | Gesture::DoubleTap { x, y } => {
                self.ui.pressed = None;
                self.ui.slider_drag = None;
                match self.node_info(x, y, &Self::interactive) {
                    None => {
                        self.ui.focus = None;
                    }
                    Some((id, kind, r)) => self.tap_node(id, kind, r, x, y),
                }
                self.repaint = true;
            }
            Gesture::LongPress { x, y } => {
                self.ui.pressed = None;
                if let Some((id, _, r)) = self.node_info(x, y, &|n: &Node| n.on_long.is_callable()) {
                    let f = self.with_node(id, |n| n.on_long.clone()).unwrap_or(Value::Undef);
                    self.call_cb(&f, &[Self::pt(x, y, &r)]);
                }
                self.repaint = true;
            }
            Gesture::PanBegin { x, y } => {
                self.ui.pressed = None;
                self.pan_node = self.node_info(x, y, &Self::pannable).map(|(id, _, _)| id);
                if let Some(id) = self.pan_node {
                    self.pan_event(id, "start", x, y, 0.0, 0.0, 0.0, 0.0);
                }
            }
            Gesture::Pan { x, y, dx, dy, vx, vy } => {
                if let Some(id) = self.pan_node {
                    self.pan_event(id, "move", x, y, dx, dy, vx, vy);
                }
            }
            Gesture::PanEnd { x, y, vx, vy } => {
                if let Some(id) = self.pan_node.take() {
                    self.pan_event(id, "end", x, y, 0.0, 0.0, vx, vy);
                }
                self.ui.slider_drag = None;
            }
            Gesture::Pinch { cx, cy, scale, dscale, .. } => {
                if let Some((id, _, r)) = self.node_info(cx, cy, &|n: &Node| n.on_pinch.is_callable()) {
                    let f = self.with_node(id, |n| n.on_pinch.clone()).unwrap_or(Value::Undef);
                    let o = Self::pt(cx, cy, &r);
                    o.set("scale", num(scale as f64));
                    o.set("dscale", num(dscale as f64));
                    self.call_cb(&f, &[o]);
                }
            }
            _ => {}
        }
    }

    fn slider_set(&mut self, id: u32, x: f32) {
        let Some((r, min, max, cb)) = self.with_node(id, |n| (n.r, n.min, n.max, n.on_change.clone())) else { return };
        let f = clampf((x - r.x) / maxf(r.w, 1.0), 0.0, 1.0);
        let v = min + (max - min) * f;
        if cb.is_callable() {
            self.call_cb(&cb, &[num(v as f64)]);
        }
    }

    fn tap_node(&mut self, id: u32, kind: Kind, r: Rect, x: f32, y: f32) {
        let Some((tap, change, disabled, value, page_id)) = self.with_node(id, |n| (n.on_tap.clone(), n.on_change.clone(), n.disabled, n.value, n.web)) else { return };
        if disabled {
            return;
        }
        if kind != Kind::Input {
            self.ui.focus = None;
        }
        match kind {
            Kind::Toggle => {
                if change.is_callable() {
                    self.call_cb(&change, &[Value::Bool(value < 0.5)]);
                } else if tap.is_callable() {
                    self.call_cb(&tap, &[Self::pt(x, y, &r)]);
                }
            }
            Kind::Slider => self.slider_set(id, x),
            Kind::Input => {
                self.ui.focus = Some(id);
                self.ui.caret_t = 0.0;
            }
            Kind::Web => {
                let res = {
                    let mut sh = self.sh.borrow_mut();
                    sh.pages.get_mut(&page_id).map(|s| s.page.tap(x - r.x, y - r.y))
                };
                if let Some(res) = res {
                    if let Some(n) = res.nav {
                        self.navigate(page_id, &n.url, &n.method, n.body, true);
                    }
                }
            }
            _ => {
                if tap.is_callable() {
                    self.call_cb(&tap, &[Self::pt(x, y, &r)]);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pan_event(&mut self, id: u32, phase: &str, x: f32, y: f32, dx: f32, dy: f32, vx: f32, vy: f32) {
        let Some((kind, r, horiz, cb, page_id, max)) = self.with_node(id, |n| (n.kind, n.r, n.dir_h, n.on_pan.clone(), n.web, maxf(0.0, n.content - if n.dir_h { n.r.w } else { n.r.h }))) else { return };
        match kind {
            Kind::Scroll => {
                let s = self.ui.scroll.entry(id).or_insert(Scroll { pos: 0.0, vel: 0.0, dragging: true, max });
                s.max = max;
                let (cur, v) = if horiz { (dx, vx) } else { (dy, vy) };
                match phase {
                    "start" => {
                        s.dragging = true;
                        s.vel = 0.0;
                        self.pan_last = 0.0;
                    }
                    "move" => {
                        let mut d = -(cur - self.pan_last);
                        self.pan_last = cur;
                        if (s.pos < 0.0 && d < 0.0) || (s.pos > s.max && d > 0.0) {
                            d *= 0.35;
                        }
                        s.pos += d;
                    }
                    _ => {
                        s.dragging = false;
                        s.vel = -v;
                    }
                }
                self.repaint = true;
            }
            Kind::Slider => {
                if phase != "end" {
                    self.slider_set(id, x);
                }
            }
            Kind::Web => {
                let mut sh = self.sh.borrow_mut();
                if let Some(s) = sh.pages.get_mut(&page_id) {
                    match phase {
                        "start" => self.pan_last = 0.0,
                        "move" => {
                            let inc = dy - self.pan_last;
                            self.pan_last = dy;
                            s.page.pan(inc);
                        }
                        _ => s.page.release(vy),
                    }
                }
                self.repaint = true;
            }
            _ => {
                if cb.is_callable() {
                    let o = Self::pt(x, y, &r);
                    o.set("phase", Value::str(phase));
                    o.set("dx", num(dx as f64));
                    o.set("dy", num(dy as f64));
                    o.set("vx", num(vx as f64));
                    o.set("vy", num(vy as f64));
                    self.call_cb(&cb, &[o]);
                }
            }
        }
    }

    /// Hardware / on-screen keyboard key.
    pub fn on_key(&mut self, k: Key) {
        if let Some(fid) = self.ui.focus {
            let info = self.with_node(fid, |n| (n.sval.clone(), n.on_change.clone(), n.on_submit.clone()));
            if let Some((cur, change, submit)) = info {
                match k {
                    Key::Char(c) => {
                        let mut s = cur;
                        s.push(c);
                        self.call_cb(&change, &[Value::string(s)]);
                        self.ui.caret_t = 0.0;
                        return;
                    }
                    Key::Backspace => {
                        let mut s = cur;
                        s.pop();
                        self.call_cb(&change, &[Value::string(s)]);
                        return;
                    }
                    Key::Enter => {
                        self.call_cb(&submit, &[Value::string(cur)]);
                        self.ui.focus = None;
                        return;
                    }
                    _ => {}
                }
            } else {
                self.ui.focus = None;
            }
        }
        let mut nav = None;
        let mut used = false;
        {
            let mut sh = self.sh.borrow_mut();
            for (id, s) in sh.pages.iter_mut() {
                if s.page.has_focus() {
                    nav = s.page.key(k).map(|n| (*id, n));
                    used = true;
                    break;
                }
            }
        }
        if used {
            if let Some((id, n)) = nav {
                self.navigate(id, &n.url, &n.method, n.body, true);
            }
            self.repaint = true;
            return;
        }
        let name = match k {
            Key::Char(c) => c.to_string(),
            Key::Backspace => "Backspace".into(),
            Key::Enter => "Enter".into(),
            Key::Left => "ArrowLeft".into(),
            Key::Right => "ArrowRight".into(),
            Key::Up => "ArrowUp".into(),
            Key::Down => "ArrowDown".into(),
            Key::Tab => "Tab".into(),
            Key::Menu => "Menu".into(),
            Key::Back => "Back".into(),
            Key::Home => "Home".into(),
        };
        let o = Value::obj_from(vec![("key", Value::string(name))]);
        let handled = self.hook("onKey", &[o]).truthy();
        if !handled {
            self.dpad_key(k);
        }
        self.drain_events();
    }

    fn visible_focusables(&self) -> Vec<Foc> {
        let mut v = Vec::new();
        if let Some(root) = &self.root {
            focusables(root, &self.ui, 0.0, 0.0, None, &mut v, &Self::interactive);
        }
        v
    }

    /// KaiOS style navigation: arrows move a focus ring between controls, Enter activates it,
    /// Left/Right switch tabs when the app shows a tab strip, Enter with nothing focused presses the
    /// centre softkey.
    fn dpad_key(&mut self, k: Key) -> bool {
        let dir = match k {
            Key::Left => 0u8,
            Key::Right => 1,
            Key::Up => 2,
            Key::Down => 3,
            Key::Enter => 9,
            Key::Tab => 8,
            _ => return false,
        };
        self.repaint = true;
        let list = self.visible_focusables();
        let cur = self.ui.dfocus.and_then(|id| list.iter().position(|f| f.id == id));
        if dir == 8 {
            self.hook("__tab", &[num(1.0)]);
            self.ui.dfocus = None;
            return true;
        }
        if dir == 9 {
            if let (Some(ci), true) = (cur, self.ui.dpad) {
                let f = &list[ci];
                let (id, kind, r) = (f.id, f.kind, f.r);
                if kind != Kind::Slider {
                    self.tap_node(id, kind, r, r.x + r.w / 2.0, r.y + r.h / 2.0);
                }
            } else {
                self.hook("__soft", &[Value::str("center")]);
            }
            return true;
        }
        // sliders consume Left/Right
        if let (Some(ci), 0 | 1) = (cur, dir) {
            let f = &list[ci];
            if f.kind == Kind::Slider && self.ui.dpad {
                let id = f.id;
                if let Some((min, max, cb, v)) = self.with_node(id, |n| (n.min, n.max, n.on_change.clone(), n.value)) {
                    let step = (max - min) / 20.0;
                    let nv = clampf(v + if dir == 0 { -step } else { step }, min, max);
                    if cb.is_callable() {
                        self.call_cb(&cb, &[num(nv as f64)]);
                    }
                }
                return true;
            }
        }
        if dir <= 1 {
            let handled = self.hook("__tab", &[num(if dir == 0 { -1.0 } else { 1.0 })]).truthy();
            if handled {
                self.ui.dfocus = None;
                return true;
            }
        }
        if list.is_empty() {
            return false;
        }
        let next = match cur {
            None => {
                // first press: focus the first control that is on screen
                let vis = list.iter().position(|f| match &f.scroll {
                    Some((_, vp, _)) => f.r.y >= vp.y - 1.0 && f.r.y + f.r.h <= vp.y + vp.h + 1.0,
                    None => true,
                });
                vis.unwrap_or(0)
            }
            Some(ci) => {
                let rs: Vec<Rect> = list.iter().map(|f| f.r).collect();
                match nav_target(&rs, ci, dir) {
                    Some(n) => n,
                    None => {
                        if self.sys.borrow().get("focus_wrap", "1") == "1" && dir >= 2 {
                            if dir == 3 { 0 } else { list.len() - 1 }
                        } else {
                            ci
                        }
                    }
                }
            }
        };
        self.ui.dfocus = Some(list[next].id);
        self.ui.dpad = true;
        if let Some((sid, vp, horiz)) = list[next].scroll {
            let f = &list[next];
            let m = 24.0;
            let delta = if horiz {
                if f.r.x < vp.x + m { f.r.x - vp.x - m } else if f.r.x + f.r.w > vp.x + vp.w - m { f.r.x + f.r.w - (vp.x + vp.w - m) } else { 0.0 }
            } else if f.r.y < vp.y + m {
                f.r.y - vp.y - m
            } else if f.r.y + f.r.h > vp.y + vp.h - m {
                f.r.y + f.r.h - (vp.y + vp.h - m)
            } else {
                0.0
            };
            if delta != 0.0 {
                if let Some(s) = self.ui.scroll.get_mut(&sid) {
                    s.pos = clampf(s.pos + delta, 0.0, s.max);
                    s.vel = 0.0;
                }
            }
        }
        true
    }
}

fn collect_web(n: &Node, out: &mut Vec<(u32, Rect)>) {
    if n.kind == Kind::Web {
        out.push((n.web, n.r));
    }
    for c in &n.ch {
        collect_web(c, out);
    }
}

// ===================================================================== native API
impl App {
    fn install_api(&mut self) {
        let kite = Value::new_obj();
        let man = Rc::new(self.man.clone());
        let sys = self.sys.clone();
        let sh = self.sh.clone();
        let th = self.th;

        macro_rules! def {
            ($o:expr, $name:expr, $f:expr) => {
                $o.borrow_mut().insert($name.to_string(), Value::native($f));
            };
        }
        macro_rules! need {
            ($man:expr, $perm:expr) => {
                if !$man.has($perm) {
                    return Err(Value::obj_from(vec![("name", Value::str("PermissionError")), ("message", Value::string(format!("app '{}' lacks permission '{}'", $man.id, $perm)))]));
                }
            };
        }

        // --- core
        {
            let m = man.clone();
            kite.borrow_mut().insert("id".into(), Value::str(&m.id));
            kite.borrow_mut().insert("version".into(), Value::str("1.0"));
            kite.borrow_mut().insert("dp".into(), num(self.dp as f64));
            let (lw, lh) = (floorf(self.surf.lw() + 0.5) as f64, floorf(self.surf.lh() + 0.5) as f64);
            let size = Value::obj_from(vec![("w", num(lw)), ("h", num(lh))]);
            kite.borrow_mut().insert("size".into(), size);
            kite.borrow_mut().insert("full".into(), Value::obj_from(vec![("w", num(lw)), ("h", num(lh))]));
            let t = Value::obj_from(vec![
                ("dark", Value::Bool(th.dark)),
                ("accent", Value::string(hex(th.accent))),
                ("accent2", Value::string(hex(th.accent2))),
                ("surface", Value::string(hex(th.surface))),
                ("raised", Value::string(hex(th.raised))),
                ("text", Value::string(hex(th.text))),
                ("subtext", Value::string(hex(th.subtext))),
                ("ok", Value::string(hex(th.ok))),
                ("danger", Value::string(hex(th.danger))),
                ("bg0", Value::string(hex(th.bg0))),
                ("bg1", Value::string(hex(th.bg1))),
                ("title0", Value::string(hex(th.title0))),
                ("title1", Value::string(hex(th.title1))),
                ("bar", Value::string(hex(th.bar))),
            ]);
            kite.borrow_mut().insert("theme".into(), t);
            let s = sh.clone();
            def!(kite, "emit", move |_, _, a| {
                s.borrow_mut().events.push(s_arg(a, 0));
                Ok(Value::Undef)
            });
            let s = sh.clone();
            def!(kite, "invalidate", move |_, _, _| {
                s.borrow_mut().dirty = true;
                Ok(Value::Undef)
            });
            let s = sh.clone();
            def!(kite, "exit", move |_, _, _| {
                s.borrow_mut().exit = true;
                Ok(Value::Undef)
            });
            let sy = sys.clone();
            def!(kite, "now", move |_, _, _| Ok(num(sy.borrow().now_ms as f64)));
            let sy = sys.clone();
            def!(kite, "unix", move |_, _, _| Ok(num(sy.borrow().unix as f64)));
            def!(kite, "rand", move |it, _, _| Ok(num(it.rng.next_f64())));
            let sy = sys.clone();
            def!(kite, "log", move |_, _, a| {
                let s = a.iter().map(|v| v.display()).collect::<Vec<_>>().join(" ");
                sy.borrow_mut().logs.push(s);
                Ok(Value::Undef)
            });
            let (sy, m2) = (sys.clone(), man.clone());
            def!(kite, "launch", move |_, _, a| {
                let args = if a.len() > 1 { json::stringify(&a[1], false).unwrap_or_default() } else { String::new() };
                let _ = &m2;
                sy.borrow_mut().reqs.push(Req::Launch(s_arg(a, 0), args));
                Ok(Value::Undef)
            });
            let sy = sys.clone();
            def!(kite, "home", move |_, _, _| {
                sy.borrow_mut().reqs.push(Req::Home);
                Ok(Value::Undef)
            });
            // timers
            let s = sh.clone();
            def!(kite, "after", move |_, _, a| {
                let mut sh = s.borrow_mut();
                let id = sh.next_timer;
                sh.next_timer += 1;
                let at = sh.now_ms + arg(a, 0).to_num().max(0.0) as u64;
                sh.timers.push(Timer { id, at, every: None, f: arg(a, 1) });
                Ok(num(id as f64))
            });
            let s = sh.clone();
            def!(kite, "every", move |_, _, a| {
                let mut sh = s.borrow_mut();
                let id = sh.next_timer;
                sh.next_timer += 1;
                let ms = arg(a, 0).to_num().max(1.0) as u64;
                let at = sh.now_ms + ms;
                sh.timers.push(Timer { id, at, every: Some(ms), f: arg(a, 1) });
                Ok(num(id as f64))
            });
            let s = sh.clone();
            def!(kite, "cancel", move |_, _, a| {
                let id = arg(a, 0).to_num() as u32;
                s.borrow_mut().timers.retain(|t| t.id != id);
                Ok(Value::Undef)
            });
        }
        // setTimeout & friends as globals
        for (name, every) in [("setTimeout", false), ("setInterval", true)] {
            let s = sh.clone();
            self.interp.define_global(
                name,
                Value::native(move |_, _, a| {
                    let mut sh = s.borrow_mut();
                    let id = sh.next_timer;
                    sh.next_timer += 1;
                    let ms = arg(a, 1).to_num();
                    let ms = if ms.is_nan() { 0 } else { ms.max(0.0) as u64 };
                    let at = sh.now_ms + ms;
                    sh.timers.push(Timer { id, at, every: if every { Some(ms.max(1)) } else { None }, f: arg(a, 0) });
                    Ok(num(id as f64))
                }),
            );
        }
        for name in ["clearTimeout", "clearInterval"] {
            let s = sh.clone();
            self.interp.define_global(
                name,
                Value::native(move |_, _, a| {
                    let id = arg(a, 0).to_num() as u32;
                    s.borrow_mut().timers.retain(|t| t.id != id);
                    Ok(Value::Undef)
                }),
            );
        }

        // --- storage (per app JSON file)
        {
            let st = Value::new_obj();
            let path = format!("/data/{}/storage.json", man.id);
            let load = {
                let (sy, p) = (sys.clone(), path.clone());
                move || -> Value {
                    let t = sy.borrow().vfs.read_string(&p);
                    match t.and_then(|t| json::parse(&t).ok()) {
                        Some(v @ Value::Obj(_)) => v,
                        _ => Value::Obj(Value::new_obj()),
                    }
                }
            };
            let l = load.clone();
            def!(st, "get", move |_, _, a| {
                let o = l();
                let v = o.get(&s_arg(a, 0));
                Ok(if matches!(v, Value::Undef) { arg(a, 1) } else { v })
            });
            let (l, sy, p) = (load.clone(), sys.clone(), path.clone());
            def!(st, "set", move |_, _, a| {
                let o = l();
                o.set(&s_arg(a, 0), arg(a, 1));
                let t = json::stringify(&o, false).unwrap_or_else(|| "{}".into());
                sy.borrow_mut().vfs.write(&p, t.as_bytes()).map_err(|e| Value::obj_from(vec![("name", Value::str("IOError")), ("message", Value::string(e))]))?;
                Ok(Value::Undef)
            });
            let (l, sy, p) = (load.clone(), sys.clone(), path.clone());
            def!(st, "remove", move |_, _, a| {
                let o = l();
                if let Value::Obj(m) = &o {
                    m.borrow_mut().remove(&s_arg(a, 0));
                }
                let t = json::stringify(&o, false).unwrap_or_else(|| "{}".into());
                let _ = sy.borrow_mut().vfs.write(&p, t.as_bytes());
                Ok(Value::Undef)
            });
            let l = load.clone();
            def!(st, "keys", move |_, _, _| {
                let o = l();
                Ok(match &o {
                    Value::Obj(m) => Value::arr(m.borrow().keys().map(|k| Value::str(k)).collect()),
                    _ => Value::arr(vec![]),
                })
            });
            kite.borrow_mut().insert("storage".into(), Value::Obj(st));
        }

        // --- fs
        {
            let fs = Value::new_obj();
            let (sy, m) = (sys.clone(), man.clone());
            def!(fs, "read", move |_, _, a| {
                let p = s_arg(a, 0);
                if !fs_allowed(&m, &p, false) {
                    return Err(perm_err(&m, "fs"));
                }
                Ok(sy.borrow().vfs.read_string(&p).map(Value::string).unwrap_or(Value::Null))
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(fs, "write", move |_, _, a| {
                let p = s_arg(a, 0);
                if !fs_allowed(&m, &p, true) {
                    return Err(perm_err(&m, "fs"));
                }
                let r = sy.borrow_mut().vfs.write(&p, s_arg(a, 1).as_bytes());
                Ok(Value::Bool(r.is_ok()))
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(fs, "exists", move |_, _, a| {
                let p = s_arg(a, 0);
                Ok(Value::Bool(fs_allowed(&m, &p, false) && sy.borrow().vfs.exists(&p)))
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(fs, "list", move |_, _, a| {
                let p = s_arg(a, 0);
                if !fs_allowed(&m, &p, false) {
                    return Err(perm_err(&m, "fs"));
                }
                Ok(Value::arr(sy.borrow().vfs.list(&p).into_iter().map(Value::string).collect()))
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(fs, "size", move |_, _, a| {
                let p = s_arg(a, 0);
                if !fs_allowed(&m, &p, false) {
                    return Err(perm_err(&m, "fs"));
                }
                Ok(sy.borrow().vfs.size(&p).map(|n| num(n as f64)).unwrap_or(Value::Null))
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(fs, "remove", move |_, _, a| {
                let p = s_arg(a, 0);
                if !fs_allowed(&m, &p, true) {
                    return Err(perm_err(&m, "fs"));
                }
                Ok(Value::Bool(sy.borrow_mut().vfs.remove(&p)))
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(fs, "mkdir", move |_, _, a| {
                let p = s_arg(a, 0);
                if !fs_allowed(&m, &p, true) {
                    return Err(perm_err(&m, "fs"));
                }
                Ok(Value::Bool(sy.borrow_mut().vfs.mkdir(&p).is_ok()))
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(fs, "removeAll", move |_, _, a| {
                let p = s_arg(a, 0);
                if !fs_allowed(&m, &p, true) {
                    return Err(perm_err(&m, "fs"));
                }
                Ok(num(sy.borrow_mut().vfs.remove_tree(&p) as f64))
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(fs, "copy", move |_, _, a| {
                let (src, dst) = (s_arg(a, 0), s_arg(a, 1));
                if !fs_allowed(&m, &src, false) || !fs_allowed(&m, &dst, true) {
                    return Err(perm_err(&m, "fs"));
                }
                let r = sy.borrow_mut().vfs.copy_tree(&src, &dst);
                Ok(match r {
                    Ok(n) => Value::obj_from(vec![("ok", Value::Bool(true)), ("files", num(n as f64))]),
                    Err(e) => Value::obj_from(vec![("ok", Value::Bool(false)), ("error", Value::string(e))]),
                })
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(fs, "move", move |_, _, a| {
                let (src, dst) = (s_arg(a, 0), s_arg(a, 1));
                if !fs_allowed(&m, &src, true) || !fs_allowed(&m, &dst, true) {
                    return Err(perm_err(&m, "fs"));
                }
                let r = sy.borrow_mut().vfs.move_tree(&src, &dst);
                Ok(match r {
                    Ok(n) => Value::obj_from(vec![("ok", Value::Bool(true)), ("files", num(n as f64))]),
                    Err(e) => Value::obj_from(vec![("ok", Value::Bool(false)), ("error", Value::string(e))]),
                })
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(fs, "stat", move |_, _, a| {
                let p = s_arg(a, 0);
                if !fs_allowed(&m, &p, false) {
                    return Err(perm_err(&m, "fs"));
                }
                let s = sy.borrow();
                if let Some(n) = s.vfs.size(&p) {
                    return Ok(Value::obj_from(vec![("exists", Value::Bool(true)), ("isDir", Value::Bool(false)), ("size", num(n as f64)), ("count", num(1.0))]));
                }
                if s.vfs.is_dir(&p) {
                    let files = s.vfs.walk(&p);
                    let bytes: usize = files.iter().map(|f| s.vfs.size(f).unwrap_or(0)).sum();
                    let cnt = files.iter().filter(|f| !f.ends_with("/.keep")).count();
                    return Ok(Value::obj_from(vec![("exists", Value::Bool(true)), ("isDir", Value::Bool(true)), ("size", num(bytes as f64)), ("count", num(cnt as f64))]));
                }
                Ok(Value::obj_from(vec![("exists", Value::Bool(false)), ("isDir", Value::Bool(false)), ("size", num(0.0)), ("count", num(0.0))]))
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(fs, "walk", move |_, _, a| {
                let p = s_arg(a, 0);
                if !fs_allowed(&m, &p, false) {
                    return Err(perm_err(&m, "fs"));
                }
                let s = sy.borrow();
                Ok(Value::arr(s.vfs.walk(&p).into_iter().filter(|f| !f.ends_with("/.keep")).map(Value::string).collect()))
            });
            let sy = sys.clone();
            def!(fs, "usage", move |_, _, _| {
                let s = sy.borrow();
                Ok(Value::obj_from(vec![("used", num(s.vfs.used() as f64)), ("quota", num(s.vfs.quota as f64))]))
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(fs, "peek", move |_, _, a| {
                let p = s_arg(a, 0);
                if !fs_allowed(&m, &p, false) {
                    return Err(perm_err(&m, "fs"));
                }
                let n = if a.len() > 1 { arg(a, 1).as_i32().clamp(1, 4096) as usize } else { 256 };
                let Some(d) = sy.borrow().vfs.read(&p) else { return Ok(Value::Null) };
                let head = &d[..d.len().min(n)];
                let mut hex = String::new();
                let mut txt = String::new();
                for (i, b) in head.iter().enumerate() {
                    if i > 0 && i % 8 == 0 {
                        hex.push('\n');
                    } else if i > 0 {
                        hex.push(' ');
                    }
                    hex.push_str(&format!("{:02x}", b));
                    txt.push(if *b >= 32 && *b < 127 { *b as char } else { '.' });
                }
                Ok(Value::obj_from(vec![("hex", Value::string(hex)), ("ascii", Value::string(txt)), ("size", num(d.len() as f64))]))
            });
            kite.borrow_mut().insert("fs".into(), Value::Obj(fs));

            // --- package manager (needs the `install` permission, except list)
            let pk = Value::new_obj();
            let (sy, m) = (sys.clone(), man.clone());
            def!(pk, "inspect", move |_, _, a| {
                need!(m, "install");
                let path = s_arg(a, 0);
                let (data, sysids, inst) = {
                    let s = sy.borrow();
                    (s.vfs.read(&path), s.apps.iter().filter(|x| x.system).map(|x| x.id.clone()).collect::<Vec<_>>(), s.apps.clone())
                };
                let Some(data) = data else { return Ok(Value::obj_from(vec![("ok", Value::Bool(false)), ("error", Value::str("file not found"))])) };
                Ok(match crate::pkg::parse_package(&data) {
                    Err(e) => Value::obj_from(vec![("ok", Value::Bool(false)), ("error", Value::string(e))]),
                    Ok(p) => {
                        let cur = inst.iter().find(|x| x.id == p.manifest.id);
                        let perms: Vec<Value> = p.manifest.perms.iter().map(|x| Value::obj_from(vec![("name", Value::str(x)), ("label", Value::str(crate::pkg::perm_label(x).unwrap_or("")))])).collect();
                        let blocked = sysids.iter().any(|x| *x == p.manifest.id);
                        let cmp = cur.map(|c| crate::pkg::cmp_version(&p.manifest.version, &c.version)).unwrap_or(1);
                        Value::obj_from(vec![
                            ("ok", Value::Bool(!blocked)),
                            ("error", if blocked { Value::string(format!("'{}' is a built-in app and cannot be replaced", p.manifest.id)) } else { Value::Null }),
                            ("id", Value::str(&p.manifest.id)),
                            ("name", Value::str(&p.manifest.name)),
                            ("version", Value::str(&p.manifest.version)),
                            ("description", Value::str(&p.manifest.desc)),
                            ("icon", Value::str(&p.manifest.icon)),
                            ("color", Value::string(format!("#{:06X}", p.manifest.color & 0xFFFFFF))),
                            ("permissions", Value::arr(perms)),
                            ("files", num(p.files.len() as f64)),
                            ("bytes", num(p.bytes as f64)),
                            ("installed", Value::Bool(cur.is_some())),
                            ("installedVersion", cur.map(|c| Value::str(&c.version)).unwrap_or(Value::Null)),
                            ("isUpdate", Value::Bool(cur.is_some() && cmp > 0)),
                            ("isSame", Value::Bool(cur.is_some() && cmp == 0)),
                            ("isDowngrade", Value::Bool(cur.is_some() && cmp < 0)),
                        ])
                    }
                })
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(pk, "install", move |_, _, a| {
                need!(m, "install");
                let path = s_arg(a, 0);
                let allow_down = arg(a, 1).truthy();
                let mut s = sy.borrow_mut();
                let Some(data) = s.vfs.read(&path) else { return Ok(Value::obj_from(vec![("ok", Value::Bool(false)), ("error", Value::str("file not found"))])) };
                let sysids: Vec<String> = s.apps.iter().filter(|x| x.system).map(|x| x.id.clone()).collect();
                let res = crate::pkg::parse_package(&data).and_then(|p| crate::pkg::install(&mut s.vfs, &p, &sysids, allow_down).map(|o| (p.manifest.id.clone(), p.manifest.version.clone(), o)));
                Ok(match res {
                    Ok((id, ver, o)) => {
                        s.reload_apps();
                        s.logs.push(format!("installed {} {}", id, ver));
                        Value::obj_from(vec![("ok", Value::Bool(true)), ("id", Value::string(id)), ("version", Value::string(ver)), ("updated", Value::Bool(o.updated)), ("previous", o.previous.map(Value::string).unwrap_or(Value::Null))])
                    }
                    Err(e) => Value::obj_from(vec![("ok", Value::Bool(false)), ("error", Value::string(e))]),
                })
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(pk, "uninstall", move |_, _, a| {
                need!(m, "install");
                let id = s_arg(a, 0);
                let keep = arg(a, 1).truthy();
                let mut s = sy.borrow_mut();
                Ok(match crate::pkg::uninstall(&mut s.vfs, &id, keep) {
                    Ok(()) => {
                        s.reload_apps();
                        s.logs.push(format!("uninstalled {}", id));
                        Value::obj_from(vec![("ok", Value::Bool(true))])
                    }
                    Err(e) => Value::obj_from(vec![("ok", Value::Bool(false)), ("error", Value::string(e))]),
                })
            });
            kite.borrow_mut().insert("pkg".into(), Value::Obj(pk));
        }

        // --- notifications, toast, vibrate, clipboard, power
        {
            let (sy, m) = (sys.clone(), man.clone());
            def!(kite, "notify", move |_, _, a| {
                let o = arg(a, 0);
                let (t, b) = if let Value::Obj(_) = o { (o.get_str("title").unwrap_or_default(), o.get_str("body").unwrap_or_default()) } else { (m.name.clone(), o.to_str()) };
                sy.borrow_mut().notify(&m.id, &t, &b);
                Ok(Value::Undef)
            });
            let sy = sys.clone();
            def!(kite, "toast", move |_, _, a| {
                sy.borrow_mut().toasts.push(s_arg(a, 0));
                Ok(Value::Undef)
            });
            let sy = sys.clone();
            def!(kite, "vibrate", move |_, _, a| {
                sy.borrow_mut().reqs.push(Req::Vibrate(arg(a, 0).to_num().max(0.0) as u32));
                Ok(Value::Undef)
            });
            let sy = sys.clone();
            def!(kite, "setClipboard", move |_, _, a| {
                sy.borrow_mut().clipboard = s_arg(a, 0);
                Ok(Value::Undef)
            });
            let sy = sys.clone();
            def!(kite, "getClipboard", move |_, _, _| Ok(Value::string(sy.borrow().clipboard.clone())));
        }

        // --- system info + settings
        {
            let so = Value::new_obj();
            let sy = sys.clone();
            let sy2 = sy.clone();
            def!(so, "recents", move |_, _, _| {
                sy2.borrow_mut().reqs.push(Req::Recents);
                Ok(Value::Undef)
            });
            def!(so, "battery", move |_, _, _| {
                let b = sy.borrow().battery;
                Ok(Value::obj_from(vec![("level", num(b.0 as f64)), ("charging", Value::Bool(b.1))]))
            });
            let sy = sys.clone();
            def!(so, "info", move |_, _, _| {
                let s = sy.borrow();
                Ok(Value::obj_from(vec![("os", Value::str("KiteOS")), ("version", Value::str(crate::OS_VERSION)), ("hal", Value::string(s.hal_name.clone())), ("width", num(s.size.0 as f64)), ("height", num(s.size.1 as f64)), ("running", num(s.running.len() as f64))]))
            });
            let sy = sys.clone();
            def!(so, "apps", move |_, _, _| {
                let s = sy.borrow();
                Ok(Value::arr(s.apps.iter().filter(|a| !a.hidden).map(|a| Value::obj_from(vec![("id", Value::str(&a.id)), ("name", Value::str(&a.name)), ("version", Value::str(&a.version)), ("description", Value::str(&a.desc)), ("system", Value::Bool(a.system)), ("icon", Value::str(&a.icon)), ("color", Value::string(format!("#{:06X}", a.color & 0xFFFFFF))), ("permissions", Value::arr(a.perms.iter().map(|p| Value::str(p)).collect()))])).collect()))
            });
            let sy = sys.clone();
            def!(so, "storage", move |_, _, _| {
                let s = sy.borrow();
                let n = s.vfs.system().len();
                Ok(Value::obj_from(vec![("systemFiles", num(n as f64)), ("quota", num(s.vfs.quota as f64))]))
            });
            let sy = sys.clone();
            def!(so, "net", move |_, _, _| {
                let s = sy.borrow();
                Ok(Value::obj_from(vec![("online", Value::Bool(s.net_up)), ("ip", Value::string(s.net_ip.clone()))]))
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(so, "get", move |_, _, a| {
                let s = sy.borrow();
                Ok(match s.settings.get(&s_arg(a, 0)) {
                    Some(v) => {
                        if s_arg(a, 0) == "pin" && !m.has("settings") {
                            Value::Null
                        } else {
                            Value::str(v)
                        }
                    }
                    None => arg(a, 1),
                })
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(so, "set", move |_, _, a| {
                need!(m, "settings");
                sy.borrow_mut().set(&s_arg(a, 0), &s_arg(a, 1));
                Ok(Value::Undef)
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(so, "power", move |_, _, a| {
                need!(m, "power");
                sy.borrow_mut().reqs.push(Req::Power(arg(a, 0).truthy()));
                Ok(Value::Undef)
            });
            let sy = sys.clone();
            def!(so, "lock", move |_, _, _| {
                sy.borrow_mut().reqs.push(Req::Lock);
                Ok(Value::Undef)
            });
            let sy = sys.clone();
            def!(so, "screenshot", move |_, _, _| {
                sy.borrow_mut().reqs.push(Req::Screenshot);
                Ok(Value::Undef)
            });
            let sy = sys.clone();
            def!(so, "logs", move |_, _, _| Ok(Value::arr(sy.borrow().logs.iter().rev().take(120).rev().map(|l| Value::str(l)).collect())));
            let sy = sys.clone();
            def!(so, "stop", move |_, _, a| {
                sy.borrow_mut().reqs.push(Req::Exit(s_arg(a, 0)));
                Ok(Value::Undef)
            });
            kite.borrow_mut().insert("system".into(), Value::Obj(so));
            // host bridge: hand a file to the host device (KiteRunner / Android) or the dev host
            let host = Value::new_obj();
            let sy = sys.clone();
            def!(host, "export", move |_, _, a| {
                let p = s_arg(a, 0);
                let data = sy.borrow().vfs.read(&p);
                match data {
                    Some(d) => {
                        let name = p.rsplit('/').next().unwrap_or("file").to_string();
                        sy.borrow_mut().reqs.push(Req::HostExport(name, d));
                        Ok(Value::Bool(true))
                    }
                    None => Ok(Value::Bool(false)),
                }
            });
            kite.borrow_mut().insert("host".into(), Value::Obj(host));
        }

        // --- audio
        {
            let au = Value::new_obj();
            let (sy, m) = (sys.clone(), man.clone());
            def!(au, "play", move |_, _, a| {
                need!(m, "audio");
                let opts = arg(a, 1);
                let pcm = sy.borrow_mut().load_pcm(&s_arg(a, 0)).map_err(|e| Value::obj_from(vec![("name", Value::str("AudioError")), ("message", Value::string(e))]))?;
                let id = sy.borrow_mut().mixer.play(pcm, opts.get_f32("volume", 1.0), opts.get_bool("loop", false));
                Ok(num(id as f64))
            });
            let (sy, m) = (sys.clone(), man.clone());
            def!(au, "tone", move |_, _, a| {
                need!(m, "audio");
                let p = Rc::new(synth_note(arg(a, 0).as_f32(), arg(a, 1).as_i32().max(1) as u32, if a.len() > 2 { arg(a, 2).as_f32() } else { 0.5 }));
                let id = sy.borrow_mut().mixer.play(p, 1.0, false);
                Ok(num(id as f64))
            });
            let sy = sys.clone();
            def!(au, "stop", move |_, _, a| {
                sy.borrow_mut().mixer.stop(arg(a, 0).as_i32() as u32);
                Ok(Value::Undef)
            });
            let sy = sys.clone();
            def!(au, "pause", move |_, _, a| {
                if let Some(v) = sy.borrow_mut().mixer.voice(arg(a, 0).as_i32() as u32) {
                    v.paused = arg(a, 1).truthy();
                }
                Ok(Value::Undef)
            });
            let sy = sys.clone();
            def!(au, "seek", move |_, _, a| {
                if let Some(v) = sy.borrow_mut().mixer.voice(arg(a, 0).as_i32() as u32) {
                    let f = (arg(a, 1).to_num().max(0.0) * RATE as f64 / 1000.0) as usize;
                    v.pos = f.min(v.pcm.frames());
                }
                Ok(Value::Undef)
            });
            let sy = sys.clone();
            def!(au, "volume", move |_, _, a| {
                if let Some(v) = sy.borrow_mut().mixer.voice(arg(a, 0).as_i32() as u32) {
                    v.vol = clampf(arg(a, 1).as_f32(), 0.0, 2.0);
                }
                Ok(Value::Undef)
            });
            let sy = sys.clone();
            def!(au, "info", move |_, _, a| {
                let mut s = sy.borrow_mut();
                Ok(match s.mixer.voice(arg(a, 0).as_i32() as u32) {
                    Some(v) => Value::obj_from(vec![("pos", num((v.pos as u64 * 1000 / RATE as u64) as f64)), ("duration", num(v.pcm.duration_ms() as f64)), ("playing", Value::Bool(!v.paused))]),
                    None => Value::Null,
                })
            });
            let sy = sys.clone();
            def!(au, "duration", move |_, _, a| {
                Ok(match sy.borrow_mut().load_pcm(&s_arg(a, 0)) {
                    Ok(p) => num(p.duration_ms() as f64),
                    Err(_) => Value::Null,
                })
            });
            kite.borrow_mut().insert("audio".into(), Value::Obj(au));
        }

        // --- images
        {
            let im = Value::new_obj();
            let sy = sys.clone();
            def!(im, "info", move |_, _, a| {
                let path = s_arg(a, 0);
                let Some(d) = sy.borrow().vfs.read(&path) else { return Ok(Value::Null) };
                let (w, h) = match image::decode(&d, 4096) {
                    Ok(s) => (s.w, s.h),
                    Err(e) => return Ok(Value::obj_from(vec![("error", Value::string(e))])),
                };
                let o = Value::obj_from(vec![("w", num(w as f64)), ("h", num(h as f64)), ("bytes", num(d.len() as f64))]);
                if let Some(e) = image::exif_from_jpeg(&d) {
                    let x = Value::obj_from(vec![
                        ("make", Value::string(e.make)),
                        ("model", Value::string(e.model)),
                        ("datetime", Value::string(e.datetime)),
                        ("exposure", Value::string(e.exposure)),
                        ("fnumber", Value::string(e.fnumber)),
                        ("iso", num(e.iso as f64)),
                        ("focal", Value::string(e.focal)),
                        ("orientation", num(e.orientation as f64)),
                        ("lat", e.lat.map(num).unwrap_or(Value::Null)),
                        ("lon", e.lon.map(num).unwrap_or(Value::Null)),
                    ]);
                    o.set("exif", x);
                }
                Ok(o)
            });
            kite.borrow_mut().insert("image".into(), Value::Obj(im));
        }

        // --- video (KMV1)
        {
            let vd = Value::new_obj();
            let (sy, s, m) = (sys.clone(), sh.clone(), man.clone());
            def!(vd, "open", move |_, _, a| {
                need!(m, "media");
                let d = sy.borrow().vfs.read(&s_arg(a, 0)).ok_or_else(|| Value::obj_from(vec![("name", Value::str("IOError")), ("message", Value::str("no such video"))]))?;
                let k = Kmv::open(d).map_err(|e| Value::obj_from(vec![("name", Value::str("VideoError")), ("message", Value::string(e))]))?;
                let mut sh = s.borrow_mut();
                let id = sh.next_vid;
                sh.next_vid += 1;
                let o = Value::obj_from(vec![("id", num(id as f64)), ("w", num(k.w as f64)), ("h", num(k.h as f64)), ("fps", num(k.fps as f64)), ("duration", num(k.duration_ms() as f64)), ("frames", num(k.frames as f64))]);
                sh.videos.insert(id, k);
                Ok(o)
            });
            let s = sh.clone();
            def!(vd, "frame", move |_, _, a| {
                let id = arg(a, 0).as_i32() as u32;
                let mut sh = s.borrow_mut();
                let Some(k) = sh.videos.get_mut(&id) else { return Ok(Value::Null) };
                let mut surf = Surface::new(k.w, k.h);
                // frame_at returns None when no newer frame is needed; the previous image stays valid
                if k.frame_at(arg(a, 1).to_num().max(0.0) as u64, &mut surf).is_some() {
                    let key = format!("video:{}", id);
                    sh.pending_imgs.push((key, surf));
                    sh.dirty = true;
                }
                Ok(Value::string(format!("video:{}", id)))
            });
            let (sy, s) = (sys.clone(), sh.clone());
            def!(vd, "audio", move |_, _, a| {
                let id = arg(a, 0).as_i32() as u32;
                let wav = s.borrow().videos.get(&id).map(|k| k.wav.clone());
                let Some(wav) = wav else { return Ok(Value::Null) };
                if wav.is_empty() {
                    return Ok(Value::Null);
                }
                let pcm = Rc::new(decode_wav(&wav).map_err(|e| Value::obj_from(vec![("name", Value::str("AudioError")), ("message", Value::string(e))]))?);
                let v = sy.borrow_mut().mixer.play(pcm, 1.0, false);
                Ok(num(v as f64))
            });
            let s = sh.clone();
            def!(vd, "close", move |_, _, a| {
                s.borrow_mut().videos.remove(&(arg(a, 0).as_i32() as u32));
                Ok(Value::Undef)
            });
            kite.borrow_mut().insert("video".into(), Value::Obj(vd));
        }

        // --- chess engine
        {
            use crate::chess::*;
            let ch = Value::new_obj();
            def!(ch, "start", |_, _, _| Ok(Value::str("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1")));
            def!(ch, "moves", |_, _, a| {
                let b = Board::from_fen(&s_arg(a, 0)).map_err(|e| Value::obj_from(vec![("name", Value::str("FenError")), ("message", Value::string(e))]))?;
                Ok(Value::arr(b.legal_moves().into_iter().map(|m| Value::string(move_to_uci(m))).collect()))
            });
            def!(ch, "move", |_, _, a| {
                let Ok(b) = Board::from_fen(&s_arg(a, 0)) else { return Ok(Value::Null) };
                Ok(match parse_uci(&b, &s_arg(a, 1)) {
                    Some(m) => Value::string(b.make(m).to_fen()),
                    None => Value::Null,
                })
            });
            def!(ch, "status", |_, _, a| Ok(Board::from_fen(&s_arg(a, 0)).map(|b| Value::str(b.status())).unwrap_or(Value::str("invalid"))));
            def!(ch, "best", |_, _, a| {
                let Ok(b) = Board::from_fen(&s_arg(a, 0)) else { return Ok(Value::Null) };
                let depth = if a.len() > 1 { arg(a, 1).as_i32().clamp(1, 6) } else { 3 };
                Ok(match best_move(&b, depth, 250_000) {
                    Some((m, score)) => Value::obj_from(vec![("move", Value::string(move_to_uci(m))), ("score", num(score as f64))]),
                    None => Value::Null,
                })
            });
            kite.borrow_mut().insert("chess".into(), Value::Obj(ch));
        }

        // --- http
        {
            let hp = Value::new_obj();
            let (sy, s, m) = (sys.clone(), sh.clone(), man.clone());
            let request = Rc::new(move |opts: &Value, cb: Value| -> Result<Value, Value> {
                need!(m, "net");
                let url = opts.get_str("url").unwrap_or_default();
                let mut hdrs = Vec::new();
                if let Value::Obj(h) = opts.get("headers") {
                    for (k, v) in h.borrow().iter() {
                        hdrs.push((k.clone(), v.to_str()));
                    }
                }
                let method = opts.get_str("method").unwrap_or_else(|| "GET".into()).to_ascii_uppercase();
                let body = opts.get_str("body").unwrap_or_default().into_bytes();
                let save = opts.get_str("save");
                if let Some(p) = &save {
                    if !fs_allowed(&m, p, true) {
                        return Err(perm_err(&m, "fs"));
                    }
                }
                let mut sb = sy.borrow_mut();
                let id = sb.next_http;
                sb.next_http += 1;
                sb.http_owner.insert(id, m.id.clone());
                sb.http_queue.push(HttpReq { id, url, method, body, headers: hdrs });
                drop(sb);
                s.borrow_mut().http_cbs.insert(id, (cb, save));
                Ok(num(id as f64))
            });
            let r = request.clone();
            def!(hp, "get", move |_, _, a| r(&Value::obj_from(vec![("url", Value::string(s_arg(a, 0)))]), arg(a, 1)));
            let r = request.clone();
            def!(hp, "post", move |_, _, a| r(&Value::obj_from(vec![("url", Value::string(s_arg(a, 0))), ("method", Value::str("POST")), ("body", Value::string(s_arg(a, 1)))]), arg(a, 2)));
            let r = request.clone();
            def!(hp, "request", move |_, _, a| r(&arg(a, 0), arg(a, 1)));
            kite.borrow_mut().insert("http".into(), Value::Obj(hp));
        }

        // --- web views
        {
            let wb = Value::new_obj();
            let (s, m) = (sh.clone(), man.clone());
            def!(wb, "create", move |_, _, _| {
                need!(m, "web");
                let mut sh = s.borrow_mut();
                let id = sh.next_page;
                sh.next_page += 1;
                let (w, h) = (sh.lw, sh.lh);
                let mut page = Page::new(w, h);
                page.load("about:blank", "<html><body></body></html>");
                sh.pages.insert(id, Slot { page, hist: vec!["about:blank".into()], pos: 0, jobs: BTreeMap::new(), loading: false, error: String::new(), downloads: Vec::new(), perms: Vec::new() });
                Ok(num(id as f64))
            });
            let s = sh.clone();
            def!(wb, "destroy", move |_, _, a| {
                s.borrow_mut().pages.remove(&(arg(a, 0).as_i32() as u32));
                Ok(Value::Undef)
            });
            let s = sh.clone();
            def!(wb, "info", move |_, _, a| {
                let sh = s.borrow();
                Ok(match sh.pages.get(&(arg(a, 0).as_i32() as u32)) {
                    Some(p) => Value::obj_from(vec![
                        ("url", Value::string(p.page.url.clone())),
                        ("title", Value::string(p.page.title.clone())),
                        ("loading", Value::Bool(p.loading)),
                        ("canBack", Value::Bool(p.pos > 0)),
                        ("canForward", Value::Bool(p.pos + 1 < p.hist.len())),
                        ("error", Value::string(p.error.clone())),
                        ("origin", Value::string(p.page.origin())),
                        ("downloads", num(p.downloads.len() as f64)),
                        ("perms", num(p.perms.len() as f64)),
                        ("scroll", num(p.page.scroll as f64)),
                        ("docHeight", num(p.page.doc_h as f64)),
                    ]),
                    None => Value::Null,
                })
            });
            let s = sh.clone();
            def!(wb, "takeDownloads", move |_, _, a| {
                let mut sh = s.borrow_mut();
                Ok(match sh.pages.get_mut(&(arg(a, 0).as_i32() as u32)) {
                    Some(p) => Value::arr(core::mem::take(&mut p.downloads).into_iter().map(|(n, path, size, url)| Value::obj_from(vec![("name", Value::string(n)), ("path", Value::string(path)), ("size", num(size as f64)), ("url", Value::string(url))])).collect()),
                    None => Value::arr(Vec::new()),
                })
            });
            let s = sh.clone();
            def!(wb, "permRequests", move |_, _, a| {
                let sh = s.borrow();
                Ok(match sh.pages.get(&(arg(a, 0).as_i32() as u32)) {
                    Some(p) => Value::arr(p.perms.iter().map(|(id, o, n)| Value::obj_from(vec![("id", num(*id as f64)), ("origin", Value::str(o)), ("name", Value::str(n))])).collect()),
                    None => Value::arr(Vec::new()),
                })
            });
            let (s, sy) = (sh.clone(), sys.clone());
            def!(wb, "answerPerm", move |_, _, a| {
                let (page, pid, granted, remember) = (arg(a, 0).as_i32() as u32, arg(a, 1).as_i32() as u32, arg(a, 2).truthy(), arg(a, 3).truthy());
                let mut sh = s.borrow_mut();
                if let Some(p) = sh.pages.get_mut(&page) {
                    if let Some(i) = p.perms.iter().position(|(id, _, _)| *id == pid) {
                        let (_, origin, name) = p.perms.remove(i);
                        if remember {
                            let mut sys = sy.borrow_mut();
                            let cur = sys.vfs.read("/data/browser/permissions.json").and_then(|d| json::parse(&bytes_text(&d)).ok()).unwrap_or_else(|| Value::Obj(Value::new_obj()));
                            if !matches!(cur.get(&origin), Value::Obj(_)) {
                                cur.set(&origin, Value::Obj(Value::new_obj()));
                            }
                            cur.get(&origin).set(&name, Value::Bool(granted));
                            if let Some(t) = json::stringify(&cur, false) {
                                sys.vfs.mkdir("/data/browser");
                                let _ = sys.vfs.write("/data/browser/permissions.json", t.as_bytes());
                            }
                        }
                        p.page.provide_perm(pid, granted);
                    }
                }
                sh.dirty = true;
                Ok(Value::Undef)
            });
            let s = sh.clone();
            def!(wb, "eval", move |_, _, a| {
                let mut sh = s.borrow_mut();
                Ok(match sh.pages.get_mut(&(arg(a, 0).as_i32() as u32)) {
                    Some(p) => match p.page.eval(&s_arg(a, 1)) {
                        Ok(v) => Value::string(v),
                        Err(e) => Value::string(format!("error: {}", e)),
                    },
                    None => Value::Null,
                })
            });
            let s = sh.clone();
            def!(wb, "text", move |_, _, a| {
                let sh = s.borrow();
                Ok(sh.pages.get(&(arg(a, 0).as_i32() as u32)).map(|p| Value::string(p.page.text_of_document())).unwrap_or(Value::Null))
            });
            // navigation requests are queued through a tiny mailbox so natives never re-enter `App`
            for (name, code) in [("navigate", 0u8), ("back", 1), ("forward", 2), ("reload", 3), ("stop", 4), ("html", 5)] {
                let s = sh.clone();
                def!(wb, name, move |_, _, a| {
                    let id = arg(a, 0).as_i32() as u32;
                    let mut sh = s.borrow_mut();
                    sh.web_cmds_push(id, code, s_arg(a, 1), s_arg(a, 2));
                    sh.dirty = true;
                    Ok(Value::Undef)
                });
            }
            kite.borrow_mut().insert("web".into(), Value::Obj(wb));
        }

        self.interp.define_global("kite", Value::Obj(kite));
    }

    /// Execute queued `kite.web.*` commands (called once per update).
    fn run_web_cmds(&mut self) {
        let cmds = self.sh.borrow_mut().web_cmds_take();
        for (id, code, a, b) in cmds {
            match code {
                0 => {
                    let u = normalize_user_url(&a);
                    self.navigate(id, &u, "GET", Vec::new(), true);
                }
                1 | 2 => {
                    let target = {
                        let mut sh = self.sh.borrow_mut();
                        sh.pages.get_mut(&id).and_then(|p| {
                            if code == 1 && p.pos > 0 {
                                p.pos -= 1;
                                Some(p.hist[p.pos].clone())
                            } else if code == 2 && p.pos + 1 < p.hist.len() {
                                p.pos += 1;
                                Some(p.hist[p.pos].clone())
                            } else {
                                None
                            }
                        })
                    };
                    if let Some(u) = target {
                        self.navigate(id, &u, "GET", Vec::new(), false);
                    }
                }
                3 => {
                    let u = self.sh.borrow().pages.get(&id).map(|p| p.page.url.clone());
                    if let Some(u) = u {
                        self.navigate(id, &u, "GET", Vec::new(), false);
                    }
                }
                4 => {
                    if let Some(p) = self.sh.borrow_mut().pages.get_mut(&id) {
                        p.jobs.clear();
                        p.loading = false;
                    }
                }
                _ => {
                    let base = if b.is_empty() { "about:blank".to_string() } else { b };
                    self.load_doc(id, &base, &a, true);
                }
            }
        }
    }
}

pub fn normalize_user_url(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        return "about:blank".to_string();
    }
    if t.starts_with("http://") || t.starts_with("https://") || t.starts_with("file://") || t.starts_with("kite://") || t.starts_with("about:") || t.starts_with("data:") {
        return t.to_string();
    }
    if t.starts_with('/') {
        return format!("file://{}", t);
    }
    format!("http://{}", t)
}

fn perm_err(m: &Manifest, p: &str) -> Value {
    Value::obj_from(vec![("name", Value::str("PermissionError")), ("message", Value::string(format!("app '{}' lacks permission '{}'", m.id, p)))])
}

fn hex(c: Argb) -> String {
    format!("#{:02x}{:02x}{:02x}", (c >> 16) & 255, (c >> 8) & 255, c & 255)
}

impl Shared {
    fn web_cmds_push(&mut self, id: u32, code: u8, a: String, b: String) {
        self.cmds.push((id, code, a, b));
    }
    fn web_cmds_take(&mut self) -> Vec<(u32, u8, String, String)> {
        core::mem::take(&mut self.cmds)
    }
}

/// http(s) address with a non-empty host (https is fetched by the host, so only the shape is checked here).
fn valid_web_url(url: &str) -> bool {
    let rest = match url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) {
        Some(r) => r,
        None => return false,
    };
    let auth = rest.split(|c| c == '/' || c == '?' || c == '#').next().unwrap_or("");
    let host = auth.rsplit('@').next().unwrap_or("");
    let host = match host.rfind(':') {
        Some(i) if host[i + 1..].chars().all(|c| c.is_ascii_digit()) => &host[..i],
        _ => host,
    };
    !host.is_empty() && !host.contains(' ')
}
