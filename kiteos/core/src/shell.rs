//! KiteOS system shell + compositor. One `System` owns the HAL, the running apps and every piece
//! of chrome: wallpaper, launcher, status bar, flow switcher, notification shade, quick settings,
//! lock screen, on-screen "Passport" keyboard and the edge-gesture state machine.
//!
//! Motion model: every moving quantity is a `Spring`. Finger-tracking calls `drag_to`; release
//! calls `set_target` (velocity preserved), so any animation can be grabbed mid-flight.
use crate::anim::Spring;
use crate::fs::{KfsImage, Vfs};
use crate::gfx::*;
use crate::hal::Hal;
use crate::icons::draw_icon;
use crate::input::*;
use crate::math::*;
use crate::net::{HttpResponse, NetStack};
use crate::runtime::*;
use crate::theme::Theme;
use crate::ui::Rect;
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

const FRAME_DT: f32 = 1.0 / 60.0;

struct Running {
    app: App,
    off: Spring, // vertical offset while being swiped away in the switcher (px)
    gone: bool,
    icon: Rect,
}

#[derive(Clone, Copy, PartialEq)]
enum SwDrag {
    None,
    Scrub,
    Close(usize),
}

struct Kb {
    v: Spring,
    shift: bool,
    caps: bool,
    sym: bool,
    down: Option<(usize, char)>,
    id: Option<u32>,
    start: (f32, f32),
    cur: (f32, f32),
    fired: bool,
}

pub struct System {
    pub hal: Box<dyn Hal>,
    pub sys: SysRef,
    pub th: Theme,
    pub w: i32,
    pub h: i32,
    pub dp: f32,
    /// Safe-area insets in physical px: top, right, bottom, left.
    pub insets: [f32; 4],
    /// Host-reported density (px per dp); 0 = derive from the display size.
    native_density: f32,
    seen_rev: u32,
    /// User display-size scale from Settings (percent).
    ui_scale: f32,
    pub screen: Surface,
    home_surf: Surface,
    hs_fresh: bool,
    lw: i32,
    gr: GestureRecognizer,
    apps: Vec<Running>,
    fg: Option<usize>,
    appt: Spring,
    origin: Rect,
    sw: Spring,
    cur: Spring,
    sw_drag: SwDrag,
    sw_edge: bool,
    cur0: f32,
    shade: Spring,
    qs: Spring,
    shade_scroll: f32,
    back_hint: Spring,
    page: Spring,
    page0: f32,
    locked: bool,
    lockt: Spring,
    pin: String,
    pin_err: f32,
    kb: Kb,
    kb_hidden: bool,
    banner: Option<(String, String, f32)>,
    toast: Option<(String, f32)>,
    seen_notif: u32,
    net: Option<NetStack>,
    net_jobs: BTreeMap<u32, u32>,
    host_jobs: BTreeMap<u32, (u32, String)>,
    boot_t: f32,
    last_ms: u64,
    pub dt: f32,
    pub frames: u64,
    pub presented: u64,
    dirty: bool,
    last_minute: u64,
    pan_last: (f32, f32),
    pan_total: (f32, f32),
    press_icon: Option<usize>,
    pub screenshots: u32,
    edge_active: Option<Edge>,
    two_open: bool,
    last_fg: Option<String>,
    show_pin: bool,
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}
fn lerp_rect(a: &Rect, b: &Rect, t: f32) -> Rect {
    rect(lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.w, b.w, t), lerp(a.h, b.h, t))
}
fn ctext(g: &mut Surface, s: &str, cx: f32, y: f32, size: f32, c: Argb) {
    let w = Surface::text_width(s, size);
    g.text(s, cx - w / 2.0, y, size, c);
}
fn trunc(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        s.to_string()
    } else {
        let mut o: String = s.chars().take(max.saturating_sub(1)).collect();
        o.push('~');
        o
    }
}

const KB_ROWS: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
const KB_SYM: [&str; 3] = ["1234567890", "@#$%&-+()/", "*\"':;!?,."];
const TILES: [(&str, &str); 8] = [("Wi-Fi", "wifi"), ("Theme", "moon"), ("Sound", "volume"), ("Quiet", "bell"), ("Lock", "lock"), ("Shot", "camera"), ("Settings", "gear"), ("Power", "bolt")];

impl System {
    // ================================================================= construction
    pub fn new(mut hal: Box<dyn Hal>, system_kfs: Vec<u8>) -> Result<System, String> {
        let image = KfsImage::parse(system_kfs)?;
        image.verify()?;
        let mut vfs = Vfs::new(image);
        if let Some(blob) = hal.storage_read() {
            let _ = vfs.load_overlay(&blob);
        }
        let (w, h) = hal.display_size();
        let dp = clampf(floorf(minf(w as f32, h as f32) / 360.0 * 4.0 + 0.5) / 4.0, 1.0, 6.0);
        let mut sysv = Sys::new(vfs);
        sysv.load_settings();
        sysv.hal_name = hal.name().to_string();
        sysv.size = (w, h);
        sysv.reload_apps();
        let dark = sysv.get("theme", "dark") != "light";
        let th = if dark { Theme::dark() } else { Theme::light() };
        let mut net = None;
        if let Some(mac) = hal.net_mac() {
            let mut n = NetStack::new(mac);
            n.start_dhcp();
            net = Some(n);
        }
        let locked = sysv.get("lock_boot", "1") == "1";
        let sys = Rc::new(RefCell::new(sysv));
        let lw = (w as f32 / dp) as i32;
        let mut s = System {
            hal,
            sys,
            th,
            w,
            h,
            dp,
            insets: [0.0; 4],
            native_density: 0.0,
            seen_rev: 0,
            ui_scale: 100.0,
            screen: Surface::new(w, h),
            home_surf: Surface::new(w, h),
            hs_fresh: false,
            lw,
            gr: GestureRecognizer::new(w as f32, h as f32, dp),
            apps: Vec::new(),
            fg: None,
            appt: Spring::tuned(0.0, 260.0, 0.82),
            origin: rect(w as f32 / 2.0, h as f32 / 2.0, 10.0, 10.0),
            sw: Spring::tuned(0.0, 240.0, 0.85),
            cur: Spring::tuned(0.0, 220.0, 0.8),
            sw_drag: SwDrag::None,
            sw_edge: false,
            cur0: 0.0,
            shade: Spring::tuned(0.0, 260.0, 0.88),
            qs: Spring::tuned(0.0, 260.0, 0.9),
            shade_scroll: 0.0,
            back_hint: Spring::tuned(0.0, 400.0, 0.8),
            page: Spring::tuned(0.0, 260.0, 0.85),
            page0: 0.0,
            locked,
            lockt: Spring::tuned(if locked { 1.0 } else { 0.0 }, 240.0, 0.9),
            pin: String::new(),
            pin_err: 0.0,
            kb: Kb { v: Spring::tuned(0.0, 300.0, 0.9), shift: false, caps: false, sym: false, down: None, id: None, start: (0.0, 0.0), cur: (0.0, 0.0), fired: false },
            kb_hidden: false,
            banner: None,
            toast: None,
            seen_notif: 1,
            net,
            net_jobs: BTreeMap::new(),
            host_jobs: BTreeMap::new(),
            boot_t: 0.0,
            last_ms: 0,
            dt: FRAME_DT,
            frames: 0,
            presented: 0,
            dirty: true,
            last_minute: u64::MAX,
            pan_last: (0.0, 0.0),
            pan_total: (0.0, 0.0),
            press_icon: None,
            screenshots: 0,
            edge_active: None,
            two_open: false,
            last_fg: None,
            show_pin: false,
        };
        s.hal.log("KiteOS shell up");
        s.apply_settings();
        Ok(s)
    }

    fn d(&self, v: f32) -> f32 {
        v * self.dp
    }
    /// Height of the status bar content band.
    fn sbc(&self) -> f32 {
        26.0 * self.dp
    }
    /// Status bar height including the top safe-area inset (cutout / notch).
    fn sbh(&self) -> f32 {
        self.insets[0] + self.sbc()
    }
    /// Safe-area aware width available to an app and its left offset.
    fn app_x(&self) -> f32 {
        self.insets[3]
    }
    fn app_w(&self) -> f32 {
        (self.w as f32 - self.insets[1] - self.insets[3]).max(8.0)
    }
    /// Host tells the shell about cutouts and system bars (physical px).
    pub fn set_insets(&mut self, top: f32, right: f32, bottom: f32, left: f32) {
        self.insets = [top.max(0.0), right.max(0.0), bottom.max(0.0), left.max(0.0)];
        self.dirty = true;
    }
    /// Host-reported density: px per dp (Android `displayMetrics.density`).
    pub fn set_density(&mut self, density: f32) {
        self.native_density = density;
        self.recompute_dp();
    }
    /// User display-size scale in percent (Settings → Display).
    pub fn set_ui_scale(&mut self, pct: f32) {
        self.ui_scale = clampf(pct, 60.0, 200.0);
        self.recompute_dp();
    }
    fn recompute_dp(&mut self) {
        let base = if self.native_density > 0.0 {
            self.native_density
        } else {
            clampf(floorf(minf(self.w as f32, self.h as f32) / 360.0 * 4.0 + 0.5) / 4.0, 1.0, 6.0)
        };
        let dp = clampf(floorf(base * self.ui_scale / 100.0 * 8.0 + 0.5) / 8.0, 0.75, 8.0);
        if (dp - self.dp).abs() > 0.001 {
            self.dp = dp;
            self.home_surf = Surface::new(1, 1);
            self.hs_fresh = false;
            self.dirty = true;
        }
    }
    fn kb_h(&self) -> f32 {
        150.0 * self.dp
    }
    pub fn app_rect(&self) -> Rect {
        let kbh = self.kb_h() * self.kb.v.x;
        rect(self.app_x(), self.sbh(), self.app_w(), self.h as f32 - self.sbh() - kbh - self.insets[2])
    }
    fn logical(&self) -> (i32, i32) {
        let lw = (self.app_w() / self.dp) as i32;
        let lh = ((self.h as f32 - self.sbh() - self.insets[2] - self.kb_h() * self.kb.v.target) / self.dp) as i32;
        (lw.max(8), lh.max(8))
    }

    pub fn toast(&mut self, s: &str) {
        self.toast = Some((s.to_string(), 2.2));
        self.dirty = true;
    }

    fn apply_settings(&mut self) {
        let pct = self.sys.borrow().get_num("ui_scale", 100.0) as f32;
        if (pct - self.ui_scale).abs() > 0.5 {
            self.set_ui_scale(pct);
        }
        let (dark, bright, vol, mute) = {
            let s = self.sys.borrow();
            (s.get("theme", "dark") != "light", s.get_num("brightness", 80.0), s.get_num("volume", 70.0), s.get("mute", "0") == "1")
        };
        let th = if dark { Theme::dark() } else { Theme::light() };
        if th.dark != self.th.dark {
            self.th = th;
            for r in self.apps.iter_mut() {
                r.app.set_theme(th);
            }
        }
        self.hal.set_brightness(bright as u8);
        let mut s = self.sys.borrow_mut();
        s.mixer.master = vol / 100.0 * 1.1;
        s.mixer.muted = mute;
        self.dirty = true;
    }

    fn sbtime(&self) -> (u64, u64, String) {
        let s = self.sys.borrow();
        let tz = s.get_num("tz", 360.0) as i64;
        let local = (s.unix as i64 + tz * 60).max(0) as u64;
        let days = local / 86400;
        let hh = (local / 3600) % 24;
        let mm = (local / 60) % 60;
        let (y, m, d) = civil(days as i64);
        let wd = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][(days % 7) as usize];
        let mon = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(m - 1) as usize];
        let _ = y;
        (hh, mm, format!("{}, {} {}", wd, d, mon))
    }

    // ================================================================= apps
    fn app_index(&self, id: &str) -> Option<usize> {
        self.apps.iter().position(|r| r.app.man.id == id)
    }

    pub fn launch(&mut self, id: &str, args: &str, from: Option<Rect>) -> bool {
        if let Some(i) = self.app_index(id) {
            if !args.is_empty() {
                self.apps[i].app.new_args(args);
            }
            self.bring_to_front(i, from);
            return true;
        }
        let man = self.sys.borrow().apps.iter().find(|m| m.id == id).cloned();
        let Some(man) = man else {
            self.toast(&format!("No app '{}'", id));
            return false;
        };
        let (lw, lh) = self.logical();
        match App::launch(man.clone(), self.sys.clone(), self.th, lw, lh, self.dp, args) {
            Ok(app) => {
                let icon = from.unwrap_or_else(|| rect(self.w as f32 / 2.0 - 30.0, self.h as f32 / 2.0 - 30.0, 60.0, 60.0));
                self.apps.push(Running { app, off: Spring::new(0.0), gone: false, icon });
                let i = self.apps.len() - 1;
                self.bring_to_front(i, from);
                self.hal.log(&format!("launched {}", man.id));
                true
            }
            Err(e) => {
                self.hal.log(&format!("launch failed: {}", e));
                self.toast(&format!("Can't start {}", man.name));
                false
            }
        }
    }

    fn bring_to_front(&mut self, i: usize, from: Option<Rect>) {
        if let Some(old) = self.fg {
            if old != i && old < self.apps.len() {
                self.apps[old].app.lifecycle(false);
            }
        }
        let was_home = self.fg.is_none() || self.appt.x < 0.5;
        self.fg = Some(i);
        if let Some(r) = from {
            self.origin = r;
            self.apps[i].icon = r;
        } else {
            self.origin = self.apps[i].icon;
        }
        if was_home {
            self.appt.snap(0.0);
        }
        self.appt.set_target(1.0);
        self.sw.set_target(0.0);
        self.shade.set_target(0.0);
        self.apps[i].app.lifecycle(true);
        self.dirty = true;
    }

    fn close_app(&mut self, i: usize) {
        if i >= self.apps.len() {
            return;
        }
        let mut r = self.apps.remove(i);
        r.app.hook("onDestroy", &[]);
        self.hal.log(&format!("stopped {}", r.app.man.id));
        self.fg = match self.fg {
            Some(f) if f == i => None,
            Some(f) if f > i => Some(f - 1),
            o => o,
        };
        if self.fg.is_none() {
            self.appt.snap(0.0);
        }
        self.dirty = true;
    }

    fn go_home(&mut self) {
        self.sw.set_target(0.0);
        self.shade.set_target(0.0);
        self.qs.set_target(0.0);
        if self.fg.is_some() {
            self.appt.set_target(0.0);
        }
        self.dirty = true;
    }

    fn do_back(&mut self) {
        if self.kb.v.target > 0.5 {
            self.kb_hidden = true;
            if let Some(i) = self.fg {
                self.apps[i].app.ui.focus = None;
            }
            return;
        }
        if self.shade.target > 0.5 {
            self.shade.set_target(0.0);
            self.qs.set_target(0.0);
            return;
        }
        if self.sw.target > 0.5 {
            self.sw.set_target(0.0);
            return;
        }
        if let Some(i) = self.fg {
            if self.appt.target > 0.5 && !self.apps[i].app.back() {
                self.go_home();
            }
        }
    }

    fn corner_action(&mut self, c: Corner) {
        let name = match c {
            Corner::TopLeft => "top-left",
            Corner::TopRight => "top-right",
            Corner::BottomLeft => "bottom-left",
            Corner::BottomRight => "bottom-right",
        };
        if let Some(i) = self.fg {
            if self.appt.x > 0.9 && self.apps[i].app.corner(name) {
                return;
            }
        }
        match c {
            Corner::TopLeft => self.screenshot(),
            Corner::TopRight => self.lock(),
            Corner::BottomLeft => {
                // quick flip to the previously used app
                if self.apps.len() >= 2 {
                    let cur = self.fg.unwrap_or(0);
                    let next = if cur == 0 { self.apps.len() - 1 } else { cur - 1 };
                    self.bring_to_front(next, None);
                } else {
                    self.toast("Only one app is running");
                }
            }
            Corner::BottomRight => {
                let dark = self.th.dark;
                self.sys.borrow_mut().set("theme", if dark { "light" } else { "dark" });
                self.apply_settings();
            }
        }
    }

    pub fn screenshot(&mut self) {
        self.screenshots += 1;
        let bmp = self.screen.save_bmp();
        let name = format!("screenshot-{}.bmp", self.screenshots);
        let _ = self.sys.borrow_mut().vfs.write(&format!("/media/screenshots/{}", name), &bmp);
        self.hal.host_export(&name, &bmp);
        self.toast("Screenshot saved");
    }

    /// Persist the writable overlay to the HAL right now (snapshots, shutdown).
    pub fn flush_storage(&mut self) {
        let blob = self.sys.borrow().vfs.save_overlay();
        self.hal.storage_write(&blob);
        self.sys.borrow_mut().vfs.dirty = false;
    }

    pub fn lock(&mut self) {
        self.locked = true;
        self.lockt.set_target(1.0);
        self.pin.clear();
        self.shade.set_target(0.0);
        self.dirty = true;
    }
    fn unlock(&mut self) {
        self.locked = false;
        self.show_pin = false;
        self.lockt.set_target(0.0);
        self.pin.clear();
        self.dirty = true;
    }

    // ================================================================= frame loop
    /// Run one frame: input, services, animation, composition, present. Returns true if a new
    /// image was pushed to the HAL.
    pub fn frame(&mut self) -> bool {
        let now = self.hal.now_ms();
        let dt = if self.last_ms == 0 { FRAME_DT } else { clampf((now.saturating_sub(self.last_ms)) as f32 / 1000.0, 0.001, 0.1) };
        self.last_ms = now;
        self.dt = dt;
        self.frames += 1;
        self.boot_t += dt;
        {
            let mut s = self.sys.borrow_mut();
            s.now_ms = now;
            s.unix = self.hal.unix_secs();
            s.battery = self.hal.battery();
        }
        // input
        let mut evs = Vec::new();
        self.hal.poll_input(&mut evs);
        if !evs.is_empty() {
            self.dirty = true;
        }
        for e in evs {
            match e {
                InputEvent::Touch(t) => self.touch(t),
                InputEvent::Key(k) => {
                    if k.pressed {
                        self.key(k.key);
                    }
                }
            }
        }
        let mut gs = Vec::new();
        self.gr.tick(now, &mut gs);
        for g in gs {
            self.gesture(g);
        }
        self.services(now);
        self.update_motion(now, dt);
        let minute = self.sys.borrow().unix / 60;
        if minute != self.last_minute {
            self.last_minute = minute;
            self.dirty = true;
        }
        if self.boot_t < 1.2 {
            self.dirty = true;
        }
        if self.dirty {
            self.draw();
            self.hal.present(&self.screen);
            self.presented += 1;
            self.dirty = false;
            return true;
        }
        false
    }

    fn services(&mut self, now: u64) {
        // ---- requests from apps
        let reqs: Vec<Req> = core::mem::take(&mut self.sys.borrow_mut().reqs);
        for r in reqs {
            match r {
                Req::Launch(id, args) => {
                    self.launch(&id, &args, None);
                }
                Req::Home => self.go_home(),
                Req::Exit(id) => {
                    if let Some(i) = self.app_index(&id) {
                        self.close_app(i);
                    }
                }
                Req::Power(reboot) => {
                    let blob = self.sys.borrow().vfs.save_overlay();
                    self.hal.storage_write(&blob);
                    self.hal.request_power(reboot);
                }
                Req::Vibrate(ms) => self.hal.vibrate(ms),
                Req::Screenshot => self.screenshot(),
                Req::Lock => self.lock(),
            }
        }
        // ---- settings
        if self.sys.borrow().settings_dirty {
            self.sys.borrow_mut().save_settings();
            self.apply_settings();
        }
        // ---- toasts from apps / notifications
        let toasts: Vec<String> = core::mem::take(&mut self.sys.borrow_mut().toasts);
        if let Some(t) = toasts.into_iter().last() {
            self.toast(&t);
        }
        {
            let (next, last) = {
                let s = self.sys.borrow();
                (s.next_notif, s.notifs.last().map(|n| (n.title.clone(), n.body.clone())))
            };
            if next > self.seen_notif {
                self.seen_notif = next;
                if self.sys.borrow().get("dnd", "0") != "1" {
                    if let Some((t, b)) = last {
                        self.banner = Some((t, b, 3.0));
                        self.hal.vibrate(30);
                    }
                }
                self.dirty = true;
            }
        }
        // ---- network
        self.pump_net(now);
        // ---- audio
        let active = self.sys.borrow().mixer.active();
        if active {
            let space = self.hal.audio_space().min(2048);
            if space >= 256 {
                let mut buf = vec![0i16; space * 2];
                self.sys.borrow_mut().mixer.render(&mut buf);
                self.hal.audio_write(&buf);
            }
        }
        // ---- running list for apps / settings UI
        let ids: Vec<String> = self.apps.iter().map(|r| r.app.man.id.clone()).collect();
        self.sys.borrow_mut().running = ids;
        // persist storage overlay when dirty (cheap check, throttled)
        if self.frames % 300 == 0 && self.sys.borrow().vfs.dirty {
            let blob = self.sys.borrow().vfs.save_overlay();
            self.hal.storage_write(&blob);
            self.sys.borrow_mut().vfs.dirty = false;
        }
    }

    fn pump_net(&mut self, now: u64) {
        let wifi = self.sys.borrow().get("wifi", "1") != "0";
        if let Some(net) = self.net.as_mut() {
            while let Some(f) = self.hal.net_recv() {
                net.input(&f);
            }
            net.tick(now);
            while let Some(f) = net.next_frame() {
                self.hal.net_send(&f);
            }
        }
        let up = wifi && (self.net.as_ref().map(|n| n.configured).unwrap_or(false) || self.hal.host_http_available());
        let ip = self.net.as_ref().filter(|n| n.configured).map(|n| crate::net::fmt_ip(n.ip)).unwrap_or_default();
        {
            let mut s = self.sys.borrow_mut();
            if s.net_up != up {
                self.dirty = true;
            }
            s.net_up = up;
            s.net_ip = ip;
        }
        // dispatch new requests
        let reqs: Vec<HttpReq> = core::mem::take(&mut self.sys.borrow_mut().http_queue);
        for r in reqs {
            if !wifi {
                self.sys.borrow_mut().http_done.push((r.id, Err("Wi-Fi is off".to_string())));
                continue;
            }
            let use_net = r.url.starts_with("http://") && self.net.as_ref().map(|n| n.configured).unwrap_or(false);
            if use_net {
                let net = self.net.as_mut().unwrap();
                let j = net.http_begin(&r.method, &r.url, r.headers.clone(), r.body.clone());
                self.net_jobs.insert(j, r.id);
            } else if self.hal.host_http_available() && r.method == "GET" {
                match self.hal.host_http_begin(&r.url) {
                    Some(j) => {
                        self.host_jobs.insert(j, (r.id, r.url.clone()));
                    }
                    None => self.sys.borrow_mut().http_done.push((r.id, Err("host refused request".to_string()))),
                }
            } else {
                let msg = if r.url.starts_with("https://") { "HTTPS needs the host (open KiteOS inside KiteRunner)" } else { "No network" };
                self.sys.borrow_mut().http_done.push((r.id, Err(msg.to_string())));
            }
        }
        // collect results
        if let Some(net) = self.net.as_mut() {
            for (j, res) in net.http_poll() {
                if let Some(id) = self.net_jobs.remove(&j) {
                    self.sys.borrow_mut().http_done.push((id, res));
                }
            }
        }
        for (j, res) in self.hal.host_http_poll() {
            if let Some((id, url)) = self.host_jobs.remove(&j) {
                let r = res.map(|body| {
                    let ct = if body.starts_with(b"\x89PNG") || body.starts_with(&[0xFF, 0xD8]) || body.starts_with(b"BM") { "image/*" } else { "text/html" };
                    HttpResponse { status: 200, headers: vec![("content-type".to_string(), ct.to_string())], body, url }
                });
                self.sys.borrow_mut().http_done.push((id, r));
            }
        }
        let done: Vec<(u32, Result<HttpResponse, String>)> = core::mem::take(&mut self.sys.borrow_mut().http_done);
        for (id, res) in done {
            let owner = self.sys.borrow_mut().http_owner.remove(&id);
            if let Some(o) = owner {
                if let Some(i) = self.app_index(&o) {
                    self.apps[i].app.on_http(id, res);
                }
            }
        }
    }

    fn update_motion(&mut self, now: u64, dt: f32) {
        let mut moving = false;
        macro_rules! step {
            ($s:expr) => {
                if !$s.settled() {
                    $s.step(dt);
                    moving = true;
                }
            };
        }
        step!(self.appt);
        step!(self.sw);
        step!(self.cur);
        step!(self.shade);
        step!(self.qs);
        step!(self.back_hint);
        step!(self.page);
        step!(self.lockt);
        step!(self.kb.v);
        // keyboard visibility follows the foreground app's focus
        let want = match self.fg {
            Some(i) if self.appt.target > 0.5 && self.sw.target < 0.5 && !self.locked => self.apps[i].app.wants_keyboard(),
            _ => false,
        };
        if !want {
            self.kb_hidden = false;
        }
        self.kb.v.set_target(if want && !self.kb_hidden { 1.0 } else { 0.0 });
        if self.pin_err > 0.0 {
            self.pin_err = maxf(0.0, self.pin_err - dt);
            moving = true;
        }
        if let Some((_, _, t)) = self.banner.as_mut() {
            *t -= dt;
            moving = true;
            if *t <= 0.0 {
                self.banner = None;
            }
        }
        if let Some((_, t)) = self.toast.as_mut() {
            *t -= dt;
            moving = true;
            if *t <= 0.0 {
                self.toast = None;
            }
        }
        // close swiped-away cards
        for r in self.apps.iter_mut() {
            if !r.off.settled() {
                r.off.step(dt);
                moving = true;
            }
        }
        let mut k = 0;
        while k < self.apps.len() {
            if self.apps[k].gone && self.apps[k].off.x < -self.h as f32 * 0.7 {
                self.close_app(k);
            } else {
                k += 1;
            }
        }
        // foreground finished closing → home
        if self.fg.is_some() && self.appt.target < 0.5 && self.appt.x < 0.002 && self.appt.settled() {
            if let Some(i) = self.fg.take() {
                if i < self.apps.len() {
                    self.apps[i].app.lifecycle(false);
                }
            }
        }
        // apps removed/updated by the package manager: close running instances
        let rev = self.sys.borrow().apps_rev;
        if rev != self.seen_rev {
            self.seen_rev = rev;
            let ids: Vec<(String, String)> = self.sys.borrow().apps.iter().map(|m| (m.id.clone(), m.version.clone())).collect();
            let hh = self.h as f32;
            for r in self.apps.iter_mut() {
                let keep = ids.iter().any(|(id, v)| *id == r.app.man.id && *v == r.app.man.version);
                if !keep && !r.gone {
                    r.gone = true;
                    r.off.snap(-hh);
                }
            }
            self.dirty = true;
        }
        // resize apps to the logical area
        let (lw, lh) = self.logical();
        self.lw = lw;
        // apps
        let fgi = self.fg;
        let switcher = self.sw.x > 0.01;
        for (i, r) in self.apps.iter_mut().enumerate() {
            let is_fg = fgi == Some(i);
            r.app.dp = self.dp;
            r.app.resize(lw, lh);
            let visible = (is_fg && self.appt.x > 0.001) || switcher;
            if r.app.update(now, dt, visible) && visible {
                moving = true;
            }
            if r.app.wants_exit() {
                r.gone = true;
                r.off.snap(-(self.h as f32));
            }
        }
        if moving || self.apps.iter().any(|r| r.app.ui.animating()) {
            self.dirty = true;
        }
        if self.fg.map(|i| self.appt.x > 0.9 && i < self.apps.len() && self.apps[i].app.ui.focus.is_some()).unwrap_or(false) {
            self.dirty = true; // caret blink
        }
        // keep the app title for the status bar
        self.last_fg = self.fg.and_then(|i| self.apps.get(i)).map(|r| r.app.man.name.clone());
        // any app that painted marks the frame dirty
        if self.apps.iter().any(|r| r.app.repaint || r.app.dirty) {
            self.dirty = true;
        }
    }

    // ================================================================= input
    fn kb_rect(&self) -> Rect {
        let kh = self.kb_h();
        rect(self.app_x(), self.h as f32 - self.insets[2] - kh * self.kb.v.x, self.app_w(), kh)
    }

    fn touch(&mut self, t: TouchEvent) {
        // keyboard owns touches that begin inside it
        if !self.locked && self.kb.v.x > 0.5 {
            if t.phase == Phase::Down && self.kb.id.is_none() && self.kb_rect().contains(t.x, t.y) {
                self.kb.id = Some(t.id);
                self.kb_touch(t);
                return;
            }
            if self.kb.id == Some(t.id) {
                self.kb_touch(t);
                if matches!(t.phase, Phase::Up | Phase::Cancel) {
                    self.kb.id = None;
                }
                return;
            }
        }
        let mut gs = Vec::new();
        self.gr.on_touch(&t, &mut gs);
        for g in gs {
            self.gesture(g);
        }
    }

    fn key(&mut self, k: Key) {
        self.dirty = true;
        match k {
            Key::Home => {
                if !self.locked {
                    self.go_home();
                }
            }
            Key::Back => {
                if !self.locked {
                    self.do_back();
                }
            }
            Key::Menu => {
                if self.locked {
                    self.unlock_or_prompt();
                } else {
                    self.lock();
                }
            }
            other => {
                if self.locked {
                    return;
                }
                if let Some(i) = self.fg {
                    if self.appt.x > 0.9 {
                        self.apps[i].app.on_key(other);
                    }
                }
            }
        }
    }

    fn unlock_or_prompt(&mut self) {
        if self.sys.borrow().get("pin", "").is_empty() {
            self.unlock();
        } else {
            self.lockt.set_target(1.0);
        }
    }

    // ----------------------------------------------------------------- gestures
    fn gesture(&mut self, g: Gesture) {
        self.dirty = true;
        if self.locked {
            return self.lock_gesture(g);
        }
        match g {
            Gesture::EdgeBegin { edge } => self.edge_begin(edge),
            Gesture::EdgeMove { edge, dx, dy, x, y, .. } => self.edge_move(edge, dx, dy, x, y),
            Gesture::EdgeEnd { edge, dx, dy, vx, vy, cancelled } => self.edge_end(edge, dx, dy, vx, vy, cancelled),
            Gesture::CornerSwipe { corner } => self.corner_action(corner),
            Gesture::TwoSwipeBegin => {}
            Gesture::TwoSwipeMove { dy } => {
                let p = clampf(dy / (self.h as f32 * 0.4), 0.0, 1.0);
                self.shade.drag_to(p, self.dt);
                self.qs.drag_to(p, self.dt);
            }
            Gesture::TwoSwipeEnd { dy, vy } => {
                if dy > self.d(50.0) || vy > 400.0 {
                    self.shade.set_target(1.0);
                    self.qs.set_target(1.0);
                    self.shade.v = vy / (self.h as f32 * 0.9);
                } else {
                    self.shade.set_target(0.0);
                    self.qs.set_target(0.0);
                }
            }
            Gesture::Pinch { .. } | Gesture::PinchEnd => {
                if self.shade.x < 0.05 && self.sw.x < 0.05 {
                    self.forward_app(g);
                }
            }
            other => self.content_gesture(other),
        }
    }

    fn edge_begin(&mut self, edge: Edge) {
        self.edge_active = Some(edge);
        match edge {
            Edge::Left => self.back_hint.snap(0.0),
            Edge::Right => {
                if self.sw.target < 0.5 {
                    let idx = self.fg.map(|i| i + 1).unwrap_or(0) as f32;
                    self.cur.snap(idx);
                    self.sw_edge = true;
                }
            }
            Edge::Bottom => {
                if let Some(i) = self.fg {
                    self.origin = self.apps[i].icon;
                }
            }
            Edge::Top => {}
        }
    }

    fn edge_move(&mut self, edge: Edge, dx: f32, dy: f32, _x: f32, y: f32) {
        let (w, h) = (self.w as f32, self.h as f32);
        match edge {
            Edge::Left => self.back_hint.drag_to(clampf(dx / self.d(70.0), 0.0, 1.0), self.dt),
            Edge::Right => {
                if self.sw_edge {
                    self.sw.drag_to(clampf(-dx / (w * 0.35), 0.0, 1.0), self.dt);
                }
            }
            Edge::Bottom => {
                if self.shade.target > 0.5 || self.shade.x > 0.05 {
                    self.shade.drag_to(clampf(1.0 + dy / (h * 0.8), 0.0, 1.0), self.dt);
                } else if self.sw.target > 0.5 {
                    // dragging up from the switcher heads home
                    self.sw.drag_to(clampf(1.0 + dy / (h * 0.5), 0.0, 1.0), self.dt);
                } else if self.fg.is_some() {
                    self.appt.drag_to(clampf(1.0 + dy / (h * 0.5), 0.0, 1.0), self.dt);
                }
            }
            Edge::Top => {
                let p = clampf(y / (h * 0.8), 0.0, 1.0);
                self.shade.drag_to(p, self.dt);
                if y > h * 0.62 {
                    self.qs.set_target(1.0);
                }
            }
        }
    }

    fn edge_end(&mut self, edge: Edge, dx: f32, _dy: f32, vx: f32, vy: f32, cancelled: bool) {
        self.edge_active = None;
        let h = self.h as f32;
        match edge {
            Edge::Left => {
                self.back_hint.set_target(0.0);
                if !cancelled && dx > self.d(60.0) {
                    self.do_back();
                }
            }
            Edge::Right => {
                if self.sw_edge {
                    self.sw_edge = false;
                    if !cancelled && (self.sw.x > 0.4 || vx < -500.0) {
                        self.sw.set_target(1.0);
                    } else {
                        self.sw.set_target(0.0);
                    }
                }
            }
            Edge::Bottom => {
                if self.shade.target > 0.5 || self.shade.x > 0.05 {
                    if self.shade.x < 0.7 || vy < -400.0 {
                        self.shade.set_target(0.0);
                        self.qs.set_target(0.0);
                    } else {
                        self.shade.set_target(1.0);
                    }
                } else if self.sw.target > 0.5 {
                    self.go_home_from_switcher();
                } else if self.fg.is_some() {
                    if !cancelled && (self.appt.x < 0.78 || vy < -500.0) {
                        self.appt.set_target(0.0);
                    } else {
                        self.appt.set_target(1.0);
                    }
                }
                let _ = h;
            }
            Edge::Top => {
                if !cancelled && (self.shade.x > 0.3 || vy > 400.0) {
                    self.shade.set_target(1.0);
                } else {
                    self.shade.set_target(0.0);
                    self.qs.set_target(0.0);
                }
            }
        }
    }

    fn go_home_from_switcher(&mut self) {
        self.sw.set_target(0.0);
        if self.fg.is_some() {
            // app card shrinks away
            self.appt.snap(0.0);
            self.fg = None;
        }
    }

    fn forward_app(&mut self, g: Gesture) {
        let Some(i) = self.fg else { return };
        if self.appt.x < 0.9 {
            return;
        }
        let (dp, sb, ax) = (self.dp, self.sbh(), self.app_x());
        let m = match g {
            Gesture::Down { x, y } => Gesture::Down { x: (x - ax) / dp, y: (y - sb) / dp },
            Gesture::Tap { x, y } => Gesture::Tap { x: (x - ax) / dp, y: (y - sb) / dp },
            Gesture::DoubleTap { x, y } => Gesture::DoubleTap { x: (x - ax) / dp, y: (y - sb) / dp },
            Gesture::LongPress { x, y } => Gesture::LongPress { x: (x - ax) / dp, y: (y - sb) / dp },
            Gesture::PanBegin { x, y } => Gesture::PanBegin { x: (x - ax) / dp, y: (y - sb) / dp },
            Gesture::Pan { x, y, dx, dy, vx, vy } => Gesture::Pan { x: (x - ax) / dp, y: (y - sb) / dp, dx: dx / dp, dy: dy / dp, vx: vx / dp, vy: vy / dp },
            Gesture::PanEnd { x, y, vx, vy } => Gesture::PanEnd { x: (x - ax) / dp, y: (y - sb) / dp, vx: vx / dp, vy: vy / dp },
            Gesture::Pinch { cx, cy, scale, dscale, pdx, pdy } => Gesture::Pinch { cx: (cx - ax) / dp, cy: (cy - sb) / dp, scale, dscale, pdx: pdx / dp, pdy: pdy / dp },
            other => other,
        };
        self.apps[i].app.on_gesture(&m);
    }

    fn content_gesture(&mut self, g: Gesture) {
        if self.shade.x > 0.05 {
            return self.shade_gesture(g);
        }
        if self.sw.x > 0.05 {
            return self.switcher_gesture(g);
        }
        if self.fg.is_some() && self.appt.x > 0.9 {
            return self.forward_app(g);
        }
        self.home_gesture(g);
    }

    // ----------------------------------------------------------------- home
    fn home_geometry(&self) -> (usize, usize, f32, f32, f32, f32) {
        // cols, rows, cell_w, cell_h, top, icon
        let lw = self.app_w() / self.dp;
        let top = 122.0 + self.insets[0] / self.dp;
        let lh = (self.h as f32 - self.insets[2]) / self.dp;
        let cols = if lw >= 520.0 { 6 } else if lw >= 400.0 { 5 } else { 4 };
        let rows = (((lh - top - 30.0) / 84.0) as usize).max(2);
        (cols, rows, self.app_w() / cols as f32, 84.0 * self.dp, top * self.dp, 56.0 * self.dp)
    }
    fn home_pages(&self) -> usize {
        let (cols, rows, ..) = self.home_geometry();
        let n = self.sys.borrow().apps.iter().filter(|a| !a.hidden).count();
        ((n + cols * rows - 1) / (cols * rows)).max(1)
    }
    fn icon_rects(&self) -> Vec<(usize, Rect)> {
        let (cols, rows, cw, ch, top, isz) = self.home_geometry();
        let s = self.sys.borrow();
        let mut out = Vec::new();
        let mut n = 0;
        for (ai, a) in s.apps.iter().enumerate() {
            if a.hidden {
                continue;
            }
            let per = cols * rows;
            let page = n / per;
            let k = n % per;
            let (c, r) = (k % cols, k / cols);
            let x = page as f32 * self.w as f32 + self.app_x() + c as f32 * cw + (cw - isz) / 2.0;
            let y = top + r as f32 * ch;
            out.push((ai, rect(x, y, isz, isz)));
            n += 1;
        }
        out
    }

    fn home_gesture(&mut self, g: Gesture) {
        let off = self.page.x * self.w as f32;
        match g {
            Gesture::Down { x, y } => {
                self.press_icon = self.icon_rects().into_iter().find(|(_, r)| r.contains(x + off, y)).map(|(i, _)| i);
                self.page0 = self.page.x;
            }
            Gesture::Up => self.press_icon = None,
            Gesture::Tap { x, y } => {
                self.press_icon = None;
                // clock block opens nothing; icons launch
                let hit = self.icon_rects().into_iter().find(|(_, r)| rect(r.x - 6.0, r.y - 6.0, r.w + 12.0, r.h + 34.0 * self.dp).contains(x + off, y));
                if let Some((ai, r)) = hit {
                    let id = self.sys.borrow().apps[ai].id.clone();
                    let scr = rect(r.x - off, r.y, r.w, r.h);
                    self.launch(&id, "", Some(scr));
                }
            }
            Gesture::LongPress { x, y } => {
                self.press_icon = None;
                let hit = self.icon_rects().into_iter().find(|(_, r)| r.contains(x + off, y));
                if let Some((ai, _)) = hit {
                    let id = self.sys.borrow().apps[ai].id.clone();
                    if let Some(i) = self.app_index(&id) {
                        self.close_app(i);
                        self.toast(&format!("Stopped {}", self.sys.borrow().app_name(&id)));
                    } else {
                        self.toast("Tap to open");
                    }
                }
            }
            Gesture::PanBegin { .. } => {
                self.press_icon = None;
                self.page0 = self.page.x;
                self.pan_last = (0.0, 0.0);
            }
            Gesture::Pan { dx, .. } => {
                let pages = self.home_pages() as f32;
                let mut p = self.page0 - dx / self.w as f32;
                if p < 0.0 {
                    p *= 0.35;
                }
                if p > pages - 1.0 {
                    p = pages - 1.0 + (p - (pages - 1.0)) * 0.35;
                }
                self.page.drag_to(p, self.dt);
            }
            Gesture::PanEnd { vx, .. } => {
                let pages = self.home_pages() as f32;
                let proj = self.page.x - vx / self.w as f32 * 0.25;
                let t = clampf(floorf(proj + 0.5), 0.0, pages - 1.0);
                self.page.set_target(t);
                self.page.v = -vx / self.w as f32;
            }
            _ => {}
        }
    }

    // ----------------------------------------------------------------- switcher
    fn card_count(&self) -> usize {
        self.apps.len() + 1
    }
    fn card_spacing(&self) -> f32 {
        self.w as f32 * 0.60
    }
    fn card_at(&self, x: f32, y: f32) -> Option<usize> {
        let mut best = None;
        for i in 0..self.card_count() {
            let r = self.card_rect(i);
            if r.contains(x, y) {
                best = Some(i);
            }
        }
        best
    }
    fn card_rect(&self, i: usize) -> Rect {
        let (w, h) = (self.w as f32, self.h as f32);
        let sw = self.sw.x;
        let s = lerp(1.0, 0.56, sw);
        let base_h = h - self.sbh();
        let cw = w * s;
        let ch = base_h * s;
        let cx = w / 2.0 + (i as f32 - self.cur.x) * self.card_spacing() * sw;
        let off = if i == 0 { 0.0 } else { self.apps.get(i - 1).map(|r| r.off.x).unwrap_or(0.0) };
        let cy = h / 2.0 + self.sbh() / 2.0 + off;
        rect(cx - cw / 2.0, cy - ch / 2.0, cw, ch)
    }

    fn switcher_gesture(&mut self, g: Gesture) {
        let n = self.card_count();
        match g {
            Gesture::Tap { x, y } => {
                if let Some(i) = self.card_at(x, y) {
                    self.cur.set_target(i as f32);
                    if i == 0 {
                        self.go_home_from_switcher();
                    } else {
                        let r = self.card_rect(i);
                        self.apps[i - 1].icon = self.apps[i - 1].icon;
                        let _ = r;
                        self.fg = Some(i - 1);
                        self.appt.snap(1.0);
                        self.sw.set_target(0.0);
                        self.apps[i - 1].app.lifecycle(true);
                    }
                } else {
                    // tap on the dimmed background dismisses the switcher
                    self.sw.set_target(0.0);
                }
            }
            Gesture::PanBegin { x, y } => {
                self.cur0 = self.cur.x;
                self.sw_drag = SwDrag::None;
                self.pan_last = (x, y);
            }
            Gesture::Pan { dx, dy, x, y, .. } => {
                if self.sw_drag == SwDrag::None && (absf(dx) > self.d(8.0) || absf(dy) > self.d(8.0)) {
                    if absf(dy) > absf(dx) * 1.2 {
                        let start = (x - dx, y - dy);
                        self.sw_drag = match self.card_at(start.0, start.1) {
                            Some(i) if i > 0 => SwDrag::Close(i - 1),
                            _ => SwDrag::Scrub,
                        };
                    } else {
                        self.sw_drag = SwDrag::Scrub;
                    }
                }
                match self.sw_drag {
                    SwDrag::Scrub => {
                        let mut p = self.cur0 - dx / self.card_spacing();
                        let max = (n - 1) as f32;
                        if p < 0.0 {
                            p *= 0.4;
                        }
                        if p > max {
                            p = max + (p - max) * 0.4;
                        }
                        self.cur.drag_to(p, self.dt);
                    }
                    SwDrag::Close(i) => {
                        if i < self.apps.len() {
                            let v = minf(dy, 0.0);
                            self.apps[i].off.drag_to(v, self.dt);
                        }
                    }
                    SwDrag::None => {}
                }
            }
            Gesture::PanEnd { vx, vy, .. } => {
                match self.sw_drag {
                    SwDrag::Scrub => {
                        let max = (n - 1) as f32;
                        let proj = self.cur.x - vx / self.card_spacing() * 0.22;
                        let t = clampf(floorf(proj + 0.5), 0.0, max);
                        self.cur.set_target(t);
                        self.cur.v = -vx / self.card_spacing();
                    }
                    SwDrag::Close(i) => {
                        if i < self.apps.len() {
                            if self.apps[i].off.x < -self.h as f32 * 0.12 || vy < -700.0 {
                                self.apps[i].gone = true;
                                self.apps[i].off.release(-(self.h as f32) * 0.9, minf(vy, -900.0));
                            } else {
                                self.apps[i].off.release(0.0, vy);
                            }
                        }
                    }
                    SwDrag::None => {}
                }
                self.sw_drag = SwDrag::None;
            }
            _ => {}
        }
    }

    // ----------------------------------------------------------------- shade
    fn shade_layout(&self) -> (f32, Rect, Vec<Rect>, Rect, Rect) {
        // panel_h, clear button, tiles, brightness slider, volume slider
        let (w, h) = (self.w as f32, self.h as f32);
        let ph = h * 0.88 * self.shade.x;
        let pad = self.d(14.0);
        let mut y = self.sbh() + self.d(8.0);
        let tile = (w - pad * 2.0 - self.d(10.0) * 3.0) / 4.0;
        let ts = tile.min(self.d(64.0));
        let mut tiles = Vec::new();
        let rows = if self.qs.x > 0.5 { 2 } else { 1 };
        for r in 0..rows {
            for c in 0..4 {
                tiles.push(rect(pad + c as f32 * (tile + self.d(10.0)) + (tile - ts) / 2.0, y + r as f32 * (ts + self.d(8.0)), ts, ts));
            }
        }
        y += rows as f32 * (ts + self.d(8.0)) + self.d(4.0);
        let bs = rect(pad, y, w - pad * 2.0, self.d(30.0));
        let vs = rect(pad, y + self.d(36.0), w - pad * 2.0, self.d(30.0));
        let clear = rect(w - pad - self.d(84.0), 0.0, self.d(84.0), self.d(26.0));
        (ph, clear, tiles, bs, vs)
    }

    fn shade_gesture(&mut self, g: Gesture) {
        let (_, _, tiles, bs, vs) = self.shade_layout();
        let expanded = self.qs.x > 0.5;
        let list_top = if expanded { vs.y + vs.h + self.d(14.0) } else { tiles.last().map(|t| t.y + t.h).unwrap_or(0.0) + self.d(16.0) };
        let row_h = self.d(62.0);
        let clear = rect(self.w as f32 - self.d(14.0) - self.d(84.0), list_top, self.d(84.0), self.d(24.0));
        match g {
            Gesture::Tap { x, y } => {
                if expanded {
                    for (k, s) in [&bs, &vs].iter().enumerate() {
                        if s.contains(x, y) {
                            let v = clampf((x - s.x) / s.w, 0.0, 1.0) * 100.0;
                            self.set_slider(k, v);
                            return;
                        }
                    }
                }
                for (i, t) in tiles.iter().enumerate() {
                    if t.contains(x, y) {
                        self.tile_tap(i);
                        return;
                    }
                }
                if clear.contains(x, y) {
                    self.sys.borrow_mut().notifs.clear();
                    return;
                }
                let n = self.sys.borrow().notifs.len();
                for k in 0..n {
                    let ry = list_top + self.d(30.0) + k as f32 * row_h - self.shade_scroll;
                    if y >= ry && y < ry + row_h - self.d(6.0) && y > list_top + self.d(26.0) {
                        let nt = {
                            let s = self.sys.borrow();
                            let idx = s.notifs.len() - 1 - k;
                            (idx, s.notifs[idx].app.clone())
                        };
                        self.sys.borrow_mut().notifs.remove(nt.0);
                        self.shade.set_target(0.0);
                        self.qs.set_target(0.0);
                        let id = nt.1;
                        if self.sys.borrow().apps.iter().any(|a| a.id == id) {
                            self.launch(&id, "", None);
                        }
                        return;
                    }
                }
                // grab handle / header toggles expansion
                if y > self.shade_layout().0 - self.d(28.0) {
                    let t = if self.qs.target > 0.5 { 0.0 } else { 1.0 };
                    self.qs.set_target(t);
                }
            }
            Gesture::Down { x, y } => {
                if self.qs.x > 0.5 {
                    for (k, s) in [&bs, &vs].iter().enumerate() {
                        if s.contains(x, y) {
                            self.set_slider(k, clampf((x - s.x) / s.w, 0.0, 1.0) * 100.0);
                        }
                    }
                }
            }
            Gesture::PanBegin { x, y } => {
                self.pan_last = (x, y);
                self.pan_total = (0.0, 0.0);
                self.sw_drag = SwDrag::None;
                if expanded && (bs.contains(x, y) || vs.contains(x, y)) {
                    self.sw_drag = SwDrag::Close(if bs.contains(x, y) { 0 } else { 1 });
                }
            }
            Gesture::Pan { x, y, .. } => {
                let inc = y - self.pan_last.1;
                self.pan_last = (x, y);
                self.pan_total.1 += inc;
                if let SwDrag::Close(k) = self.sw_drag {
                    let s = if k == 0 { bs } else { vs };
                    self.set_slider(k, clampf((x - s.x) / s.w, 0.0, 1.0) * 100.0);
                    return;
                }
                let n = self.sys.borrow().notifs.len() as f32;
                let max = maxf(0.0, n * row_h - (self.shade_layout().0 - list_top - self.d(40.0)));
                self.shade_scroll = clampf(self.shade_scroll - inc, 0.0, max);
            }
            Gesture::PanEnd { vy, .. } => {
                if self.sw_drag == SwDrag::None && (vy < -500.0 || self.pan_total.1 < -self.d(90.0)) && self.shade_scroll < 1.0 {
                    self.shade.set_target(0.0);
                    self.qs.set_target(0.0);
                }
                self.sw_drag = SwDrag::None;
            }
            _ => {}
        }
    }

    fn set_slider(&mut self, k: usize, v: f32) {
        let key = if k == 0 { "brightness" } else { "volume" };
        self.sys.borrow_mut().set(key, &format!("{}", v as i32));
    }

    fn tile_tap(&mut self, i: usize) {
        let flip = |s: &mut Sys, k: &str, def: &str| {
            let cur = s.get(k, def) == "1";
            s.set(k, if cur { "0" } else { "1" });
        };
        match i {
            0 => flip(&mut self.sys.borrow_mut(), "wifi", "1"),
            1 => {
                let dark = self.th.dark;
                self.sys.borrow_mut().set("theme", if dark { "light" } else { "dark" });
            }
            2 => flip(&mut self.sys.borrow_mut(), "mute", "0"),
            3 => flip(&mut self.sys.borrow_mut(), "dnd", "0"),
            4 => {
                self.shade.set_target(0.0);
                self.lock();
            }
            5 => {
                self.shade.set_target(0.0);
                self.screenshot();
            }
            6 => {
                self.shade.set_target(0.0);
                self.qs.set_target(0.0);
                self.launch("settings", "", None);
            }
            _ => {
                let blob = self.sys.borrow().vfs.save_overlay();
                self.hal.storage_write(&blob);
                self.hal.request_power(false);
            }
        }
    }

    fn tile_on(&self, i: usize) -> bool {
        let s = self.sys.borrow();
        match i {
            0 => s.get("wifi", "1") != "0",
            1 => self.th.dark,
            2 => s.get("mute", "0") != "1",
            3 => s.get("dnd", "0") == "1",
            _ => false,
        }
    }

    // ----------------------------------------------------------------- lock
    fn pin_pad(&self) -> Vec<(char, Rect)> {
        let (w, h) = (self.w as f32, self.h as f32);
        let bs = self.d(46.0);
        let gap = self.d(10.0);
        let x0 = w / 2.0 - (bs * 3.0 + gap * 2.0) / 2.0;
        let y0 = h - (bs * 4.0 + gap * 3.0) - self.d(18.0);
        let keys = ['1', '2', '3', '4', '5', '6', '7', '8', '9', 'C', '0', '<'];
        keys.iter().enumerate().map(|(i, k)| (*k, rect(x0 + (i % 3) as f32 * (bs + gap), y0 + (i / 3) as f32 * (bs + gap), bs, bs))).collect()
    }

    fn lock_gesture(&mut self, g: Gesture) {
        let pin = self.sys.borrow().get("pin", "");
        match g {
            Gesture::Tap { x, y } if !pin.is_empty() && self.lockt.target > 0.5 && self.pin_visible() => {
                for (k, r) in self.pin_pad() {
                    if r.contains(x, y) {
                        match k {
                            'C' => self.pin.clear(),
                            '<' => {
                                self.pin.pop();
                            }
                            c => {
                                if self.pin.len() < 8 {
                                    self.pin.push(c);
                                }
                            }
                        }
                        if self.pin == pin {
                            self.unlock();
                        } else if self.pin.len() >= pin.len() && !self.pin.is_empty() {
                            self.pin.clear();
                            self.pin_err = 0.6;
                            self.hal.vibrate(60);
                        }
                        return;
                    }
                }
            }
            Gesture::EdgeEnd { edge: Edge::Bottom, vy, dy, .. } => {
                if vy < -450.0 || dy < -self.d(80.0) {
                    if pin.is_empty() {
                        self.unlock();
                    } else {
                        self.show_pin = true;
                    }
                }
            }
            Gesture::PanEnd { vy, .. } => {
                if vy < -450.0 {
                    if pin.is_empty() {
                        self.unlock();
                    } else {
                        self.show_pin = true;
                    }
                }
            }
            Gesture::Tap { .. } => {
                if pin.is_empty() {
                    // single tap reveals hint only
                } else {
                    self.show_pin = true;
                }
            }
            _ => {}
        }
    }
    fn pin_visible(&self) -> bool {
        self.show_pin
    }
}

// ===================================================================== drawing
impl System {
    fn draw(&mut self) {
        let mut scr = core::mem::replace(&mut self.screen, Surface::new(1, 1));
        let (w, h) = (self.w as f32, self.h as f32);
        let th = self.th;
        if self.boot_t < 1.2 {
            self.draw_boot(&mut scr);
            self.screen = scr;
            return;
        }
        if self.sw.x > 0.001 {
            let bg = th.background(w, h);
            scr.rrect(0.0, 0.0, w, h, 0.0, bg);
            self.draw_cards(&mut scr);
        } else {
            let t = self.appt.x;
            if t < 0.999 || self.fg.is_none() {
                if t > 0.001 {
                    let mut hs = core::mem::replace(&mut self.home_surf, Surface::new(1, 1));
                    if hs.w != self.w {
                        hs = Surface::new(self.w, self.h);
                    }
                    if !self.hs_fresh || hs.w != self.w {
                        self.draw_home(&mut hs);
                        self.hs_fresh = true;
                    }
                    scr.rrect(0.0, 0.0, w, h, 0.0, th.bg0);
                    let s = 1.0 - 0.06 * t;
                    scr.blit_scaled(&hs, w * (1.0 - s) / 2.0, h * (1.0 - s) / 2.0, w * s, h * s, 0.0, 1.0 - 0.5 * t);
                    self.home_surf = hs;
                } else {
                    self.hs_fresh = false;
                    self.draw_home(&mut scr);
                }
            }
            if let Some(i) = self.fg {
                if t > 0.001 && i < self.apps.len() {
                    let full = self.app_rect();
                    let r = lerp_rect(&self.origin, &full, t.min(1.2));
                    let radius = lerp(self.d(18.0), 0.0, clampf(t, 0.0, 1.0));
                    let alpha = clampf(t * 3.0, 0.0, 1.0);
                    if t < 0.999 {
                        scr.shadow(r.x, r.y, r.w, r.h, radius, self.d(14.0), mul_alpha(th.shadow, alpha));
                    }
                    scr.blit_scaled(&self.apps[i].app.surf, r.x, r.y, r.w, r.h, radius, alpha);
                }
            }
        }
        // keyboard
        if self.kb.v.x > 0.01 {
            self.draw_keyboard(&mut scr);
        }
        // back hint
        if self.back_hint.x > 0.02 {
            let p = self.back_hint.x;
            let cy = h / 2.0;
            let r = self.d(22.0);
            let cx = lerp(-r, self.d(30.0), p);
            scr.shadow(cx - r, cy - r, r * 2.0, r * 2.0, r, self.d(8.0), th.shadow);
            scr.circle(cx, cy, r, mix(th.raised, th.accent, p));
            draw_icon(&mut scr, "back", cx, cy, self.d(22.0), th.text);
        }
        // shade
        if self.shade.x > 0.01 {
            self.draw_shade(&mut scr);
        }
        // banner
        if let Some((t, b, life)) = self.banner.clone() {
            let slide = clampf(minf(life, 0.4) / 0.4, 0.0, 1.0);
            let bw = w - self.d(20.0);
            let bh = self.d(54.0);
            let y = self.sbh() + self.d(6.0) - (1.0 - slide) * (bh + self.d(40.0));
            scr.shadow(self.d(10.0), y, bw, bh, self.d(18.0), self.d(12.0), th.shadow);
            scr.rrect(self.d(10.0), y, bw, bh, self.d(18.0), th.raised);
            scr.text(&trunc(&t, 34), self.d(24.0), y + self.d(9.0), self.d(13.0), th.text);
            scr.text(&trunc(&b, 44), self.d(24.0), y + self.d(29.0), self.d(11.0), th.subtext);
        }
        // lock
        if self.lockt.x > 0.001 {
            self.draw_lock(&mut scr);
        }
        // status bar
        self.draw_status(&mut scr);
        // toast
        if let Some((s, life)) = self.toast.clone() {
            let a = clampf(life / 0.3, 0.0, 1.0);
            let size = self.d(13.0);
            let tw = Surface::text_width(&s, size) + self.d(32.0);
            let x = (w - tw) / 2.0;
            let y = h - self.d(90.0) - self.kb_h() * self.kb.v.x;
            scr.shadow(x, y, tw, self.d(34.0), self.d(17.0), self.d(10.0), mul_alpha(th.shadow, a));
            scr.rrect(x, y, tw, self.d(34.0), self.d(17.0), mul_alpha(th.raised, a));
            scr.text(&s, x + self.d(16.0), y + self.d(10.0), size, mul_alpha(th.text, a));
        }
        self.screen = scr;
    }

    fn draw_boot(&self, g: &mut Surface) {
        let (w, h) = (self.w as f32, self.h as f32);
        g.rrect(0.0, 0.0, w, h, 0.0, self.th.background(w, h));
        let a = clampf(self.boot_t / 0.4, 0.0, 1.0);
        let r = self.d(46.0) * (0.85 + 0.15 * a);
        g.shadow(w / 2.0 - r, h / 2.0 - r - self.d(10.0), r * 2.0, r * 2.0, r * 0.4, self.d(18.0), mul_alpha(self.th.shadow, a));
        g.rrect(w / 2.0 - r, h / 2.0 - r - self.d(10.0), r * 2.0, r * 2.0, r * 0.4, self.th.accent_paint(w / 2.0 - r, h / 2.0 - r, r * 2.0, r * 2.0));
        draw_icon(g, "kite", w / 2.0, h / 2.0 - self.d(10.0), r * 1.1, mul_alpha(self.th.on_accent, a));
        ctext(g, "KiteOS", w / 2.0, h / 2.0 + r - self.d(2.0), self.d(20.0), mul_alpha(self.th.text, a));
    }

    fn draw_wallpaper(&self, g: &mut Surface, parallax: f32) {
        let (w, h) = (self.w as f32, self.h as f32);
        let th = &self.th;
        g.rrect(0.0, 0.0, w, h, 0.0, th.background(w, h));
        let v = self.sys.borrow().get_num("wallpaper", 0.0) as i32;
        let (c1, c2, c3) = match v % 3 {
            0 => (th.accent, th.accent2, th.raised),
            1 => (th.ok, th.accent2, th.raised),
            _ => (rgb(0x8A, 0x6B, 0xFF), th.accent, th.raised),
        };
        // soft geometry: three big translucent rounded forms drifting with the page position
        let px = -parallax * w * 0.12;
        g.rrect(w * 0.55 + px, -h * 0.12, w * 0.7, w * 0.7, w * 0.22, with_alpha(c1, if th.dark { 46 } else { 60 }));
        g.circle(w * 0.1 + px * 1.6, h * 0.82, w * 0.34, with_alpha(c2, if th.dark { 36 } else { 56 }));
        g.rrect(-w * 0.2 + px * 0.6, h * 0.35, w * 0.8, w * 0.42, w * 0.2, with_alpha(c3, if th.dark { 120 } else { 140 }));
    }

    fn draw_home(&self, g: &mut Surface) {
        let (w, _h) = (self.w as f32, self.h as f32);
        let th = self.th;
        self.draw_wallpaper(g, self.page.x);
        // clock block
        let (hh, mm, date) = self.sbtime();
        let ct = format!("{:02}:{:02}", hh, mm);
        let cy = self.sbh() + self.d(10.0);
        ctext(g, &ct, w / 2.0, cy, self.d(46.0), th.text);
        ctext(g, &date, w / 2.0, cy + self.d(54.0), self.d(13.0), th.subtext);
        // icons
        let off = self.page.x * w;
        let s = self.sys.borrow();
        for (ai, r) in self.icon_rects() {
            let a = &s.apps[ai];
            let x = r.x - off;
            if x + r.w < 0.0 || x > w {
                continue;
            }
            let pressed = self.press_icon == Some(ai);
            let sc = if pressed { 0.92 } else { 1.0 };
            let (iw, ix, iy) = (r.w * sc, x + r.w * (1.0 - sc) / 2.0, r.y + r.h * (1.0 - sc) / 2.0);
            g.shadow(ix, iy + self.d(3.0), iw, iw, iw * 0.32, self.d(10.0), th.shadow);
            let c1 = mix(a.color, 0xFFFF_FFFF, 0.25);
            g.rrect(ix, iy, iw, iw, iw * 0.32, Paint::Linear { c0: c1, c1: a.color, x0: ix, y0: iy, x1: ix + iw, y1: iy + iw });
            draw_icon(g, &a.icon, ix + iw / 2.0, iy + iw / 2.0, iw * 0.54, rgb(0xFF, 0xFF, 0xFF));
            ctext(g, &trunc(&a.name, 10), x + r.w / 2.0, r.y + r.h + self.d(6.0), self.d(11.0), th.text);
            if self.apps.iter().any(|ra| ra.app.man.id == a.id) {
                g.circle(x + r.w / 2.0, r.y + r.h + self.d(24.0), self.d(2.5), th.accent);
            }
        }
        drop(s);
        // page dots
        let pages = self.home_pages();
        if pages > 1 {
            let y = self.h as f32 - self.d(16.0);
            for i in 0..pages {
                let a = 1.0 - clampf(absf(i as f32 - self.page.x), 0.0, 1.0);
                g.circle(w / 2.0 + (i as f32 - (pages as f32 - 1.0) / 2.0) * self.d(12.0), y, self.d(3.0) + a * self.d(1.5), mix(th.subtext, th.accent, a));
            }
        }
    }

    fn draw_status(&self, g: &mut Surface) {
        let th = self.th;
        let w = self.w as f32;
        let sb = self.sbh();
        let it = self.insets[0];
        let sbc = self.sbc();
        let (il, ir) = (self.insets[3], self.insets[1]);
        let in_app = self.fg.is_some() && self.appt.x > 0.5 && self.sw.x < 0.1;
        if in_app {
            g.rrect(0.0, 0.0, w, sb, 0.0, mix(th.bg0, th.bg1, 0.5));
        }
        let (hh, mm, _) = self.sbtime();
        let ty = it + (sbc - self.d(11.0)) / 2.0;
        let cy = it + sbc / 2.0;
        g.text(&format!("{:02}:{:02}", hh, mm), il + self.d(12.0), ty, self.d(11.0), th.text);
        if in_app {
            if let Some(n) = &self.last_fg {
                ctext(g, &trunc(n, 22), w / 2.0, ty, self.d(11.0), th.subtext);
            }
        }
        // right cluster
        let s = self.sys.borrow();
        let (lvl, chg) = s.battery;
        let bx = w - ir - self.d(12.0) - self.d(24.0);
        g.rrect_stroke(bx, cy - self.d(5.0), self.d(22.0), self.d(10.0), self.d(3.0), 1.2, th.text);
        g.rrect(bx + self.d(2.0), cy - self.d(3.0), (self.d(18.0)) * lvl as f32 / 100.0, self.d(6.0), self.d(1.5), if chg { th.ok } else if lvl < 20 { th.danger } else { th.text });
        let mut x = bx - self.d(16.0);
        if s.get("wifi", "1") != "0" {
            draw_icon(g, "wifi", x, cy, self.d(14.0), if s.net_up { th.text } else { th.subtext });
            x -= self.d(18.0);
        }
        if s.get("dnd", "0") == "1" {
            draw_icon(g, "bell", x, cy, self.d(13.0), th.subtext);
            x -= self.d(18.0);
        }
        if !s.notifs.is_empty() {
            g.circle(x, cy, self.d(3.5), th.accent);
        }
    }

    fn draw_cards(&mut self, g: &mut Surface) {
        let th = self.th;
        let (w, h) = (self.w as f32, self.h as f32);
        let sw = self.sw.x;
        let n = self.card_count();
        // refresh home preview
        let mut hs = core::mem::replace(&mut self.home_surf, Surface::new(1, 1));
        if hs.w != self.w {
            hs = Surface::new(self.w, self.h);
        }
        self.draw_home(&mut hs);
        // draw far → near
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|a, b| {
            let da = absf(*a as f32 - self.cur.x);
            let db = absf(*b as f32 - self.cur.x);
            db.partial_cmp(&da).unwrap_or(core::cmp::Ordering::Equal)
        });
        for i in order {
            let r = self.card_rect(i);
            if r.x > w || r.x + r.w < 0.0 {
                continue;
            }
            let radius = lerp(0.0, self.d(26.0), sw);
            let center = 1.0 - clampf(absf(i as f32 - self.cur.x), 0.0, 1.0);
            let dim = 1.0 - 0.35 * (1.0 - center) * sw;
            let alpha = if i == 0 { 1.0 } else { 1.0 - clampf(-self.apps[i - 1].off.x / (h * 0.6), 0.0, 1.0) };
            g.shadow(r.x, r.y, r.w, r.h, radius, self.d(18.0), mul_alpha(th.shadow, alpha * sw));
            if i == 0 {
                g.blit_scaled(&hs, r.x, r.y - self.sbh() * 0.0, r.w, r.h, radius, alpha * dim);
            } else {
                let a = &self.apps[i - 1].app;
                g.blit_scaled(&a.surf, r.x, r.y, r.w, r.h, radius, alpha * dim);
            }
            if sw > 0.5 {
                let name = if i == 0 { "Home".to_string() } else { self.apps[i - 1].app.man.name.clone() };
                let a2 = clampf((sw - 0.5) * 2.0, 0.0, 1.0) * alpha;
                ctext(g, &name, r.x + r.w / 2.0, r.y - self.d(20.0), self.d(13.0), mul_alpha(th.text, a2 * center.max(0.5)));
            }
        }
        self.home_surf = hs;
        self.hs_fresh = false;
        if sw > 0.8 {
            let a = (sw - 0.8) * 5.0;
            ctext(g, "swipe a card up to close", w / 2.0, h - self.d(34.0), self.d(11.0), mul_alpha(th.subtext, a));
        }
    }

    fn draw_shade(&self, g: &mut Surface) {
        let th = self.th;
        let w = self.w as f32;
        let (ph, _clear, tiles, bs, vs) = self.shade_layout();
        let a = clampf(self.shade.x * 1.5, 0.0, 1.0);
        // scrim
        let h = self.h as f32;
        g.rrect(0.0, 0.0, w, h, 0.0, with_alpha(0xFF00_0010, (140.0 * a) as u8));
        // panel
        g.shadow(0.0, ph - h * 0.88 - self.d(10.0), w, h * 0.88 + self.d(10.0), self.d(28.0), self.d(20.0), th.shadow);
        let top = ph - h * 0.88;
        let old = g.set_clip(0.0, 0.0, w, ph.max(0.0));
        g.rrect(0.0, top - self.d(30.0), w, h * 0.88 + self.d(30.0), self.d(28.0), mix(th.bg1, th.bg0, 0.25));
        let expanded = self.qs.x > 0.5;
        for (i, t) in tiles.iter().enumerate() {
            let on = self.tile_on(i);
            let (label, icon) = TILES[i];
            if on {
                g.rrect(t.x, t.y, t.w, t.h, t.w * 0.34, th.accent_paint(t.x, t.y, t.w, t.h));
            } else {
                g.rrect(t.x, t.y, t.w, t.h, t.w * 0.34, th.raised);
            }
            draw_icon(g, icon, t.x + t.w / 2.0, t.y + t.h / 2.0 - self.d(4.0), t.w * 0.38, if on { th.on_accent } else { th.text });
            ctext(g, label, t.x + t.w / 2.0, t.y + t.h - self.d(13.0), self.d(8.0), if on { th.on_accent } else { th.subtext });
        }
        let sbv = self.sys.borrow().get_num("brightness", 80.0);
        let svv = self.sys.borrow().get_num("volume", 70.0);
        let list_top;
        if expanded {
            for (r, v, ic) in [(&bs, sbv, "sun"), (&vs, svv, "volume")] {
                g.rrect(r.x, r.y + r.h / 2.0 - self.d(5.0), r.w, self.d(10.0), self.d(5.0), th.raised);
                g.rrect(r.x, r.y + r.h / 2.0 - self.d(5.0), maxf(self.d(10.0), r.w * v / 100.0), self.d(10.0), self.d(5.0), th.accent_paint(r.x, r.y, r.w, r.h));
                g.circle(r.x + r.w * v / 100.0, r.y + r.h / 2.0, self.d(11.0), rgb(255, 255, 255));
                draw_icon(g, ic, r.x - self.d(0.0) + self.d(2.0), r.y - self.d(6.0), self.d(12.0), th.subtext);
            }
            list_top = vs.y + vs.h + self.d(14.0);
        } else {
            list_top = tiles.last().map(|t| t.y + t.h).unwrap_or(0.0) + self.d(16.0);
        }
        // notifications
        let s = self.sys.borrow();
        g.text("Notifications", self.d(16.0), list_top + self.d(4.0), self.d(12.0), th.subtext);
        if !s.notifs.is_empty() {
            let cb = rect(w - self.d(14.0) - self.d(84.0), list_top, self.d(84.0), self.d(24.0));
            g.rrect(cb.x, cb.y, cb.w, cb.h, self.d(12.0), th.raised);
            ctext(g, "Clear all", cb.x + cb.w / 2.0, cb.y + self.d(8.0), self.d(9.0), th.text);
        }
        let row_h = self.d(62.0);
        let old2 = g.set_clip(0.0, list_top + self.d(26.0), w, maxf(0.0, ph - (list_top + self.d(26.0)) - self.d(24.0)));
        if s.notifs.is_empty() {
            ctext(g, "You're all caught up", w / 2.0, list_top + self.d(60.0), self.d(12.0), th.subtext);
        }
        for (k, n) in s.notifs.iter().rev().enumerate() {
            let y = list_top + self.d(30.0) + k as f32 * row_h - self.shade_scroll;
            g.rrect(self.d(12.0), y, w - self.d(24.0), row_h - self.d(8.0), self.d(18.0), th.card_paint(y, row_h));
            let col = s.apps.iter().find(|a| a.id == n.app).map(|a| a.color).unwrap_or(th.accent);
            g.circle(self.d(34.0), y + (row_h - self.d(8.0)) / 2.0, self.d(14.0), col);
            let icon = s.apps.iter().find(|a| a.id == n.app).map(|a| a.icon.clone()).unwrap_or_else(|| "bell".into());
            draw_icon(g, &icon, self.d(34.0), y + (row_h - self.d(8.0)) / 2.0, self.d(16.0), rgb(255, 255, 255));
            g.text(&trunc(&n.title, 30), self.d(58.0), y + self.d(10.0), self.d(12.0), th.text);
            g.text(&trunc(&n.body, 38), self.d(58.0), y + self.d(30.0), self.d(10.0), th.subtext);
        }
        g.restore_clip(old2);
        drop(s);
        // grab handle
        g.rrect(w / 2.0 - self.d(22.0), ph - self.d(14.0), self.d(44.0), self.d(5.0), self.d(2.5), th.subtext);
        g.restore_clip(old);
    }

    fn draw_lock(&self, g: &mut Surface) {
        let th = self.th;
        let (w, h) = (self.w as f32, self.h as f32);
        let p = self.lockt.x;
        let slide = (1.0 - p) * -h * 0.6;
        let old = g.set_clip(0.0, 0.0, w, h);
        let mut tmp = Surface::new(1, 1);
        let _ = &mut tmp;
        // draw the lock wallpaper directly, offset upwards while unlocking
        g.rrect(0.0, slide, w, h, 0.0, mul_alpha(0xFF000000, 0.0));
        let a = clampf(p * 1.2, 0.0, 1.0);
        if p > 0.99 {
            self.draw_wallpaper(g, 0.0);
        } else {
            // fade the wallpaper with the slide so the revealed screen stays visible
            let mut s = Surface::new(self.w, self.h);
            self.draw_wallpaper(&mut s, 0.0);
            g.blit_scaled(&s, 0.0, slide, w, h, self.d(24.0) * (1.0 - p), a);
        }
        let (hh, mm, date) = self.sbtime();
        let cy = h * 0.2 + slide * 0.5;
        ctext(g, &format!("{:02}:{:02}", hh, mm), w / 2.0, cy, self.d(72.0), mul_alpha(th.text, a));
        ctext(g, &date, w / 2.0, cy + self.d(84.0), self.d(14.0), mul_alpha(th.subtext, a));
        let n = self.sys.borrow().notifs.len();
        if n > 0 {
            let label = format!("{} notification{}", n, if n == 1 { "" } else { "s" });
            let tw = Surface::text_width(&label, self.d(12.0)) + self.d(28.0);
            g.rrect((w - tw) / 2.0, cy + self.d(118.0), tw, self.d(28.0), self.d(14.0), mul_alpha(th.raised, a));
            ctext(g, &label, w / 2.0, cy + self.d(126.0), self.d(12.0), mul_alpha(th.text, a));
        }
        let pin = self.sys.borrow().get("pin", "");
        if !pin.is_empty() && self.show_pin {
            // dots + pad
            let dots = pin.len().max(4);
            for i in 0..dots {
                let x = w / 2.0 + (i as f32 - (dots as f32 - 1.0) / 2.0) * self.d(20.0);
                let y = h - self.d(46.0 * 4.0 + 30.0 + 54.0);
                let col = if self.pin_err > 0.0 { th.danger } else { th.text };
                if i < self.pin.len() {
                    g.circle(x, y, self.d(6.0), col);
                } else {
                    g.rrect_stroke(x - self.d(6.0), y - self.d(6.0), self.d(12.0), self.d(12.0), self.d(6.0), 1.5, col);
                }
            }
            for (k, r) in self.pin_pad() {
                g.rrect(r.x, r.y, r.w, r.h, r.w / 2.0, th.raised);
                let s = if k == '<' { "<".to_string() } else { k.to_string() };
                ctext(g, &s, r.x + r.w / 2.0, r.y + r.h / 2.0 - self.d(8.0), self.d(16.0), th.text);
            }
        } else {
            let bob = sinf(self.boot_t * 0.0 + self.frames as f32 * 0.05) * self.d(3.0);
            draw_icon(g, "chev_right", w / 2.0, h - self.d(58.0) + bob, self.d(20.0), mul_alpha(th.subtext, a));
            ctext(g, if pin.is_empty() { "Swipe up to unlock" } else { "Swipe up or tap to enter PIN" }, w / 2.0, h - self.d(40.0), self.d(12.0), mul_alpha(th.subtext, a));
        }
        g.restore_clip(old);
    }

    // ----------------------------------------------------------------- keyboard
    fn kb_keys(&self) -> Vec<(char, Rect, &'static str)> {
        let r = self.kb_rect();
        let rows = if self.kb.sym { KB_SYM } else { KB_ROWS };
        let pad = self.d(4.0);
        let rh = (r.h - pad * 6.0) / 4.0;
        let mut out = Vec::new();
        for (ri, row) in rows.iter().enumerate() {
            let n = row.chars().count();
            let kw = (r.w - pad * 11.0) / 10.0;
            let total = n as f32 * kw + (n as f32 - 1.0) * pad;
            let x0 = (r.w - total) / 2.0;
            for (ci, ch) in row.chars().enumerate() {
                out.push((ch, rect(x0 + ci as f32 * (kw + pad), r.y + pad * 1.5 + ri as f32 * (rh + pad), kw, rh), ""));
            }
        }
        let by = r.y + pad * 1.5 + 3.0 * (rh + pad);
        let wk = self.d(52.0);
        out.push(('\u{1}', rect(pad * 2.0, by, wk, rh), "123"));
        out.push((' ', rect(pad * 3.0 + wk, by, r.w - wk * 3.0 - pad * 8.0, rh), "space"));
        out.push(('\u{2}', rect(r.w - wk * 2.0 - pad * 4.0, by, wk, rh), "shift"));
        out.push(('\n', rect(r.w - wk - pad * 2.0, by, wk, rh), "enter"));
        out
    }

    fn kb_touch(&mut self, t: TouchEvent) {
        self.dirty = true;
        let keys = self.kb_keys();
        match t.phase {
            Phase::Down => {
                self.kb.start = (t.x, t.y);
                self.kb.cur = (t.x, t.y);
                self.kb.fired = false;
                self.kb.down = keys.iter().enumerate().find(|(_, (_, r, _))| r.contains(t.x, t.y)).map(|(i, (c, _, _))| (i, *c));
            }
            Phase::Move => {
                self.kb.cur = (t.x, t.y);
                let (dx, dy) = (t.x - self.kb.start.0, t.y - self.kb.start.1);
                // touch-keyboard gestures: Passport-style swipes across the keys
                if !self.kb.fired {
                    if dx < -self.d(46.0) && absf(dy) < self.d(40.0) {
                        self.send_key(Key::Backspace);
                        self.kb.fired = true;
                    } else if dx > self.d(46.0) && absf(dy) < self.d(40.0) {
                        self.send_key(Key::Char(' '));
                        self.kb.fired = true;
                    } else if dy < -self.d(46.0) && absf(dx) < self.d(40.0) {
                        self.kb.shift = !self.kb.shift;
                        self.kb.fired = true;
                    } else if dy > self.d(50.0) && absf(dx) < self.d(40.0) {
                        self.kb_hidden = true;
                        if let Some(i) = self.fg {
                            self.apps[i].app.ui.focus = None;
                        }
                        self.kb.fired = true;
                    }
                    if self.kb.fired {
                        self.kb.down = None;
                    }
                }
            }
            Phase::Up => {
                if let Some((i, c)) = self.kb.down.take() {
                    if keys.get(i).map(|k| k.1.contains(t.x, t.y)).unwrap_or(false) {
                        self.kb_press(c);
                    }
                }
            }
            Phase::Cancel => self.kb.down = None,
        }
    }

    fn kb_press(&mut self, c: char) {
        match c {
            '\u{1}' => self.kb.sym = !self.kb.sym,
            '\u{2}' => {
                self.kb.shift = !self.kb.shift;
            }
            '\n' => self.send_key(Key::Enter),
            ' ' => self.send_key(Key::Char(' ')),
            c => {
                let ch = if self.kb.shift && !self.kb.sym { c.to_ascii_uppercase() } else { c };
                self.send_key(Key::Char(ch));
                if self.kb.shift && !self.kb.caps {
                    self.kb.shift = false;
                }
            }
        }
    }

    fn send_key(&mut self, k: Key) {
        if let Some(i) = self.fg {
            self.apps[i].app.on_key(k);
        }
        self.hal.vibrate(8);
    }

    fn draw_keyboard(&self, g: &mut Surface) {
        let th = self.th;
        let r = self.kb_rect();
        g.shadow(r.x, r.y, r.w, r.h + self.d(20.0), self.d(20.0), self.d(14.0), th.shadow);
        g.rrect(r.x, r.y, r.w, r.h + self.d(30.0), self.d(20.0), mix(th.bg1, th.surface, 0.5));
        let pressed = self.kb.down.map(|(i, _)| i);
        for (i, (c, kr, label)) in self.kb_keys().into_iter().enumerate() {
            let special = !label.is_empty();
            let down = pressed == Some(i);
            let fill = if down { th.accent } else if label == "enter" { th.accent_paint(kr.x, kr.y, kr.w, kr.h).at(kr.x, kr.y) } else if special { th.raised } else { mix(th.raised, th.surface, 0.35) };
            let fill = if label == "shift" && self.kb.shift { th.accent2 } else { fill };
            g.rrect(kr.x, kr.y + if down { self.d(1.0) } else { 0.0 }, kr.w, kr.h, self.d(9.0), fill);
            let tc = if down || label == "enter" || (label == "shift" && self.kb.shift) { th.on_accent } else { th.text };
            let txt = match label {
                "123" => if self.kb.sym { "abc".to_string() } else { "123".to_string() },
                "space" => "".to_string(),
                "shift" => "^".to_string(),
                "enter" => "ok".to_string(),
                _ => {
                    if self.kb.shift && !self.kb.sym { c.to_ascii_uppercase().to_string() } else { c.to_string() }
                }
            };
            ctext(g, &txt, kr.x + kr.w / 2.0, kr.y + kr.h / 2.0 - self.d(7.0), self.d(14.0), tc);
            if label == "space" {
                g.rrect(kr.x + kr.w / 2.0 - self.d(24.0), kr.y + kr.h / 2.0 - self.d(1.5), self.d(48.0), self.d(3.0), self.d(1.5), th.subtext);
            }
        }
    }
}

fn civil(z0: i64) -> (i64, i64, i64) {
    let z = z0 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

