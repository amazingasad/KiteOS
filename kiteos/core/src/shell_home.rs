//! KaiOS 4.0 style launcher pieces for the system shell: the big-screen home screen (clock, search
//! pill, widget cards, dock, edit button), the bottom system bar, the All Apps drawer with its softkey
//! bar, the volume HUD and D-pad / touch hit-testing for all of them.
//!
//! Everything is laid out from one design unit `u` (the reference homescreen is 824 units wide) which
//! is derived from the real viewport, the DPI and the safe areas, so the same code produces a phone,
//! a tablet or a foldable layout without any hard-coded pixel sizes.
use super::*;

pub(super) const REF_W: f32 = 824.0;
pub(super) const REF_H: f32 = 1330.0;
pub(super) const DOCK: [&str; 7] = ["browser", "files", "store", "music", "gallery", "media", "settings"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum HAct {
    Search,
    Card(usize),
    Dock(usize),
    Fab,
}

pub(super) struct Card {
    pub title: &'static str,
    pub sub: &'static str,
    pub c0: Argb,
    pub c1: Argb,
    pub icon: &'static str,
    pub app: &'static str,
    pub args: &'static str,
}

pub(super) fn cards() -> [Card; 4] {
    [
        Card { title: "What is Internet", sub: "Tap to start the adventure", c0: rgb(0x14, 0xA8, 0xEA), c1: rgb(0x25, 0x63, 0xEB), icon: "globe", app: "browser", args: "{\"url\":\"kite:///apps/browser/home.html\"}" },
        Card { title: "KiteStore Catalog", sub: "", c0: rgb(0x80, 0x3C, 0xF0), c1: rgb(0x5A, 0x24, 0xB8), icon: "bag", app: "store", args: "" },
        Card { title: "How to connect to the Internet", sub: "Wi-Fi, Dual-SIM & Settings tabs", c0: rgb(0x2A, 0x6A, 0xEE), c1: rgb(0x1C, 0x48, 0xD0), icon: "wifi", app: "settings", args: "{\"tab\":\"network\"}" },
        Card { title: "KiteOS Account", sub: "File Bridge & System Backup", c0: rgb(0xF5, 0x9E, 0x0B), c1: rgb(0xEA, 0x58, 0x0C), icon: "folder", app: "files", args: "{\"tab\":\"host\"}" },
    ]
}

pub(super) struct HL {
    pub u: f32,
    pub ox: f32,
    pub oy: f32,
    pub items: Vec<(HAct, Rect)>,
}

pub(super) fn btext(g: &mut Surface, s: &str, x: f32, y: f32, size: f32, c: Argb) {
    g.text(s, x, y, size, c);
    g.text(s, x + size / 14.0, y, size, c);
}
pub(super) fn cbtext(g: &mut Surface, s: &str, cx: f32, y: f32, size: f32, c: Argb) {
    let w = Surface::text_width(s, size);
    btext(g, s, cx - w / 2.0, y, size, c);
}
fn wrap2(s: &str, size: f32, maxw: f32) -> Vec<String> {
    if Surface::text_width(s, size) <= maxw {
        return vec![s.to_string()];
    }
    let mut line = String::new();
    let mut out = Vec::new();
    for word in s.split(' ') {
        let t = if line.is_empty() { word.to_string() } else { format!("{} {}", line, word) };
        if Surface::text_width(&t, size) > maxw && !line.is_empty() {
            out.push(core::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = t;
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

use crate::ui::nav_target;

impl System {
    // ---------------------------------------------------------------- metrics
    /// Height of the bottom system bar including the bottom safe-area inset.
    pub(super) fn navh(&self) -> f32 {
        self.d(56.0) + self.insets[2]
    }
    pub(super) fn softh(&self) -> f32 {
        self.d(44.0)
    }

    pub(super) fn hl(&self) -> HL {
        let top = self.insets[0];
        let avail = (self.h as f32 - top - self.navh()).max(8.0);
        let u = minf(minf(self.app_w() / REF_W, avail / REF_H), self.d(620.0) / REF_W);
        let ox = self.app_x() + (self.app_w() - REF_W * u) / 2.0;
        let oy = top + maxf(0.0, (avail - REF_H * u) * 0.2);
        let mut items = Vec::new();
        items.push((HAct::Search, rect(ox + 172.0 * u, oy + 246.0 * u, 620.0 * u, 86.0 * u)));
        for i in 0..4 {
            items.push((HAct::Card(i), rect(ox + 172.0 * u, oy + (362.0 + 236.0 * i as f32) * u, 620.0 * u, 212.0 * u)));
        }
        for i in 0..DOCK.len() {
            let cy = oy + (322.0 + 152.0 * i as f32) * u;
            items.push((HAct::Dock(i), rect(ox + 84.0 * u - 42.0 * u, cy - 42.0 * u, 84.0 * u, 84.0 * u)));
        }
        let fab_cy = self.h as f32 - self.navh() - 192.0 * u;
        items.push((HAct::Fab, rect(ox + 746.0 * u - 46.0 * u, fab_cy - 46.0 * u, 92.0 * u, 92.0 * u)));
        HL { u, ox, oy, items }
    }

    pub(super) fn dock_app(&self, i: usize) -> Option<usize> {
        let s = self.sys.borrow();
        s.apps.iter().position(|a| a.id == DOCK[i])
    }

    // ---------------------------------------------------------------- wallpaper
    pub(super) fn draw_wallpaper(&self, g: &mut Surface) {
        let (w, h) = (self.w, self.h);
        let v = (self.sys.borrow().get_num("wallpaper", 0.0) as i32).rem_euclid(3);
        {
            let mut c = self.wall.borrow_mut();
            if c.1 != (v, w, h) {
                let (wf, hf) = (w as f32, h as f32);
                let mut s = Surface::new(w, h);
                let (a, b, s1, s2, s3) = match v {
                    0 => (rgb(0x28, 0x0F, 0x66), rgb(0x57, 0x28, 0xC0), rgb(0x45, 0xD4, 0xC6), rgb(0x73, 0x3B, 0xDC), rgb(0x2C, 0x9E, 0xA0)),
                    1 => (rgb(0x0C, 0x1F, 0x5C), rgb(0x1E, 0x4F, 0xC8), rgb(0xFF, 0x6B, 0x9A), rgb(0x3A, 0x6C, 0xEA), rgb(0xC4, 0x3A, 0x84)),
                    _ => (rgb(0x06, 0x26, 0x24), rgb(0x10, 0x6C, 0x58), rgb(0xF2, 0xC2, 0x4A), rgb(0x1B, 0x96, 0x78), rgb(0xC4, 0x8A, 0x1E)),
                };
                s.rrect(0.0, 0.0, wf, hf, 0.0, Paint::Linear { c0: a, c1: b, x0: 0.0, y0: 0.0, x1: wf * 0.55, y1: hf });
                s.circle(wf * 1.12, -hf * 0.01, wf * 0.92, with_alpha(s2, 150));
                s.circle(wf * 1.2, hf * 1.06, wf * 1.02, s3);
                s.circle(wf * 1.14, hf * 1.1, wf * 0.98, s1);
                s.circle(wf * 0.02, hf * 1.02, wf * 0.5, with_alpha(a, 150));
                *c = (s, (v, w, h));
            }
            g.blit_scaled(&c.0, 0.0, 0.0, w as f32, h as f32, 0.0, 1.0);
        }
    }

    // ---------------------------------------------------------------- home
    pub(super) fn draw_home(&self, g: &mut Surface) {
        let th = self.th;
        let hl = self.hl();
        let u = hl.u;
        self.draw_wallpaper(g);
        let white = rgb(255, 255, 255);
        // clock + date
        let (hh, mm, date) = self.sbtime();
        let cx = hl.ox + 483.0 * u;
        cbtext(g, &format!("{:02}:{:02}", hh, mm), cx, hl.oy + 26.0 * u, 108.0 * u, white);
        let dw = Surface::text_width(&date, 26.0 * u);
        g.text(&date, cx - dw / 2.0, hl.oy + 168.0 * u, 26.0 * u, rgba(255, 255, 255, 215));
        let napps = self.sys.borrow().apps.iter().filter(|a| !a.hidden).count();
        let cd = cards();
        for (idx, (act, r)) in hl.items.iter().enumerate() {
            let focus = self.dpad && self.hfocus == Some(idx) && self.drawer.x < 0.01;
            match *act {
                HAct::Search => {
                    g.shadow(r.x, r.y + 4.0 * u, r.w, r.h, r.h / 2.0, 16.0 * u, rgba(0, 0, 0, 90));
                    g.rrect(r.x, r.y, r.w, r.h, r.h / 2.0, rgba(12, 10, 22, 238));
                    g.rrect_stroke(r.x, r.y, r.w, r.h, r.h / 2.0, 2.0 * u, rgba(255, 255, 255, 36));
                    btext(g, "K", r.x + 28.0 * u, r.y + 22.0 * u, 40.0 * u, rgb(0xE0, 0x3E, 0xA0));
                    g.text("Search Internet", r.x + 80.0 * u, r.y + (r.h - 25.0 * u) / 2.0, 25.0 * u, rgba(255, 255, 255, 235));
                    draw_icon(g, "scan", r.x + r.w - 56.0 * u, r.y + r.h / 2.0, 44.0 * u, rgba(255, 255, 255, 220));
                }
                HAct::Card(i) => {
                    let c = &cd[i];
                    let pr = self.hpress == Some(idx);
                    let k = if pr { 0.97 } else { 1.0 };
                    let (x, y, w, h) = (r.x + r.w * (1.0 - k) / 2.0, r.y + r.h * (1.0 - k) / 2.0, r.w * k, r.h * k);
                    g.shadow(x, y + 6.0 * u, w, h, 36.0 * u, 20.0 * u, rgba(0, 0, 20, 110));
                    g.rrect(x, y, w, h, 36.0 * u, Paint::Linear { c0: c.c0, c1: c.c1, x0: x, y0: y, x1: x + w, y1: y + h });
                    let maxw = w - 250.0 * u;
                    let lines = wrap2(c.title, 27.0 * u, maxw);
                    let sub = if i == 1 { format!("{} apps installed \u{2022} Browse games", napps) } else { c.sub.to_string() };
                    let sub_lines = wrap2(&sub, 19.0 * u, maxw + 30.0 * u);
                    let blockh = lines.len() as f32 * 36.0 * u + sub_lines.len() as f32 * 27.0 * u + 6.0 * u;
                    let mut ty = y + (h - blockh) / 2.0;
                    for l in &lines {
                        btext(g, l, x + 32.0 * u, ty, 27.0 * u, white);
                        ty += 36.0 * u;
                    }
                    ty += 6.0 * u;
                    for l in &sub_lines {
                        g.text(l, x + 32.0 * u, ty, 19.0 * u, rgba(255, 255, 255, 220));
                        ty += 27.0 * u;
                    }
                    let (ix, iy) = (x + w - 116.0 * u, y + h / 2.0);
                    g.circle(ix, iy, 62.0 * u, rgba(255, 255, 255, 46));
                    g.circle(ix, iy, 46.0 * u, rgba(255, 255, 255, 235));
                    draw_icon(g, c.icon, ix, iy, 58.0 * u, c.c1);
                    if focus {
                        g.rrect_stroke(x - 5.0 * u, y - 5.0 * u, w + 10.0 * u, h + 10.0 * u, 41.0 * u, 5.0 * u, white);
                    }
                }
                HAct::Dock(i) => {
                    let s = self.sys.borrow();
                    let Some(a) = s.apps.iter().find(|a| a.id == DOCK[i]) else { continue };
                    let pr = self.hpress == Some(idx);
                    let k = if pr { 0.9 } else if focus { 1.12 } else { 1.0 };
                    let sz = r.w * k;
                    let (x, y) = (r.x + (r.w - sz) / 2.0, r.y + (r.h - sz) / 2.0);
                    g.shadow(x, y + 5.0 * u, sz, sz, sz * 0.3, 14.0 * u, rgba(0, 0, 20, 100));
                    g.rrect(x, y, sz, sz, sz * 0.3, Paint::Linear { c0: mix(a.color, white, 0.28), c1: a.color, x0: x, y0: y, x1: x + sz, y1: y + sz });
                    draw_icon(g, &a.icon, x + sz / 2.0, y + sz / 2.0, sz * 0.56, white);
                    if focus {
                        g.rrect_stroke(x - 5.0 * u, y - 5.0 * u, sz + 10.0 * u, sz + 10.0 * u, sz * 0.3 + 5.0 * u, 4.5 * u, white);
                    }
                }
                HAct::Fab => {
                    let (cx2, cy2) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                    g.shadow(cx2 - 46.0 * u, cy2 - 46.0 * u + 5.0 * u, 92.0 * u, 92.0 * u, 46.0 * u, 16.0 * u, rgba(0, 0, 0, 120));
                    g.circle(cx2, cy2, 46.0 * u, rgba(34, 38, 54, 242));
                    draw_icon(g, "edit", cx2, cy2, 38.0 * u, white);
                    if focus {
                        g.rrect_stroke(cx2 - 52.0 * u, cy2 - 52.0 * u, 104.0 * u, 104.0 * u, 52.0 * u, 4.5 * u, white);
                    }
                }
            }
        }
        let _ = th;
    }

    pub(super) fn home_item_at(&self, x: f32, y: f32) -> Option<usize> {
        let hl = self.hl();
        hl.items.iter().position(|(a, r)| {
            let pad = if matches!(a, HAct::Dock(_)) { 24.0 * hl.u } else { 0.0 };
            rect(r.x - pad, r.y - pad, r.w + pad * 2.0, r.h + pad * 2.0).contains(x, y)
        })
    }

    pub(super) fn home_activate(&mut self, idx: usize) {
        let hl = self.hl();
        let Some((act, r)) = hl.items.get(idx).cloned() else { return };
        match act {
            HAct::Search => {
                self.launch("browser", "{\"focus\":\"address\"}", Some(r));
            }
            HAct::Card(i) => {
                let c = &cards()[i];
                self.launch(c.app, c.args, Some(r));
            }
            HAct::Dock(i) => {
                self.launch(DOCK[i], "", Some(r));
            }
            HAct::Fab => {
                let v = self.sys.borrow().get_num("wallpaper", 0.0) as i32 + 1;
                self.sys.borrow_mut().set("wallpaper", &format!("{}", v.rem_euclid(3)));
                self.toast("Wallpaper changed");
                self.hs_fresh = false;
            }
        }
        self.dirty = true;
    }

    pub(super) fn home_gesture(&mut self, g: Gesture) {
        match g {
            Gesture::Down { x, y } => {
                self.hpress = self.home_item_at(x, y);
            }
            Gesture::Up => self.hpress = None,
            Gesture::Tap { x, y } => {
                self.hpress = None;
                self.dpad = false;
                if let Some(i) = self.home_item_at(x, y) {
                    self.home_activate(i);
                }
            }
            Gesture::PanBegin { .. } => {
                self.hpress = None;
                self.pan_total = (0.0, 0.0);
            }
            Gesture::Pan { dx, dy, .. } => {
                self.pan_total = (dx, dy);
            }
            Gesture::PanEnd { vy, .. } => {
                let (dx, dy) = self.pan_total;
                if dy < -self.d(70.0) && absf(dy) > absf(dx) || vy < -900.0 {
                    self.open_drawer();
                }
            }
            _ => {}
        }
    }

    pub(super) fn home_key(&mut self, k: Key) {
        let hl = self.hl();
        let rs: Vec<Rect> = hl.items.iter().map(|(_, r)| *r).collect();
        self.dpad = true;
        let cur = match self.hfocus {
            Some(c) if c < rs.len() => c,
            _ => {
                self.hfocus = Some(1.min(rs.len() - 1));
                return;
            }
        };
        let dir = match k {
            Key::Left => Some(0),
            Key::Right => Some(1),
            Key::Up => Some(2),
            Key::Down => Some(3),
            _ => None,
        };
        if let Some(d) = dir {
            if let Some(n) = nav_target(&rs, cur, d) {
                self.hfocus = Some(n);
            }
        } else if matches!(k, Key::Enter) {
            self.home_activate(cur);
        } else if matches!(k, Key::Tab) {
            self.open_drawer();
        }
    }

    // ---------------------------------------------------------------- bottom system bar
    pub(super) fn nav_layout(&self) -> (Rect, Rect, Rect, Rect) {
        let (w, h) = (self.w as f32, self.h as f32);
        let nh = self.navh();
        let y0 = h - nh;
        let ch = self.d(56.0);
        let bar = rect(0.0, y0, w, nh);
        let left = rect(self.insets[3], y0, w * 0.26, ch);
        let pw = self.d(122.0);
        let pill = rect(w / 2.0 - pw / 2.0, y0 + (ch - self.d(36.0)) / 2.0, pw, self.d(36.0));
        let cw = self.d(116.0);
        let right = rect(w - self.insets[1] - cw - self.d(12.0), y0 + (ch - self.d(38.0)) / 2.0, cw, self.d(38.0));
        (bar, left, pill, right)
    }

    pub(super) fn draw_nav(&self, g: &mut Surface) {
        let (bar, left, pill, right) = self.nav_layout();
        let white = rgb(255, 255, 255);
        g.rrect(bar.x, bar.y, bar.w, bar.h, 0.0, rgb(0x07, 0x06, 0x0D));
        let at_home = !(self.fg.is_some() && self.appt.x > 0.5) && self.drawer.x < 0.5;
        // left: mic on the home screen, back chevron elsewhere
        let (lx, ly) = (left.x + self.d(30.0), left.y + left.h / 2.0);
        if at_home {
            draw_icon(g, "mic", lx, ly, self.d(26.0), white);
        } else {
            draw_icon(g, "back", lx, ly, self.d(28.0), white);
        }
        // centre: battery / clock pill
        let (lvl, chg) = {
            let s = self.sys.borrow();
            (s.battery.0 as f32, s.battery.1)
        };
        let r = pill.h / 2.0;
        g.rrect(pill.x, pill.y, pill.w, pill.h, r, rgb(0x15, 0x24, 0x1B));
        let fw = maxf(pill.h, pill.w * clampf(lvl / 100.0, 0.0, 1.0));
        let fc = if lvl < 15.0 && !chg { th_danger() } else { rgb(0x2B, 0xE3, 0x6A) };
        g.rrect(pill.x, pill.y, fw, pill.h, r, fc);
        let (hh, mm, _) = self.sbtime();
        let ink = rgb(0x03, 0x1F, 0x0E);
        if at_home {
            draw_icon(g, "bolt", pill.x + pill.w * 0.3, pill.y + pill.h / 2.0, self.d(20.0), if chg { rgb(0xFF, 0xE0, 0x4A) } else { ink });
            draw_icon(g, "grid", pill.x + pill.w * 0.62, pill.y + pill.h / 2.0, self.d(20.0), ink);
        } else {
            let t = format!("{:02}:{:02}", hh, mm);
            let tw = Surface::text_width(&t, self.d(15.0));
            let tx = pill.x + (fw - tw) / 2.0;
            btext(g, &t, tx.max(pill.x + self.d(10.0)), pill.y + (pill.h - self.d(15.0)) / 2.0, self.d(15.0), ink);
            if chg {
                draw_icon(g, "bolt", pill.x + pill.w - self.d(16.0), pill.y + pill.h / 2.0, self.d(16.0), rgb(0xFF, 0xE0, 0x4A));
            }
        }
        // right: SIM chips + wifi
        g.rrect(right.x, right.y, right.w, right.h, right.h / 2.0, rgb(0x1F, 0x1E, 0x2A));
        for i in 0..2 {
            let cw = self.d(26.0);
            let cx = right.x + self.d(10.0) + i as f32 * (cw + self.d(6.0));
            let cy = right.y + (right.h - self.d(22.0)) / 2.0;
            g.rrect(cx, cy, cw, self.d(22.0), self.d(5.0), rgb(0x3E, 0x3D, 0x4C));
            btext(g, &format!("{}", i + 1), cx + self.d(5.0), cy + self.d(3.0), self.d(14.0), white);
            g.text("x", cx + self.d(15.0), cy + self.d(8.5), self.d(10.0), white);
        }
        let s = self.sys.borrow();
        let wifi_on = s.get("wifi", "1") != "0";
        draw_icon(g, "wifi", right.x + right.w - self.d(20.0), right.y + right.h / 2.0, self.d(18.0), if wifi_on { white } else { rgba(255, 255, 255, 90) });
        if !s.notifs.is_empty() {
            g.circle(right.x + right.w - self.d(8.0), right.y + self.d(6.0), self.d(4.0), self.th.accent2);
        }
    }

    pub(super) fn nav_tap(&mut self, x: f32, y: f32) -> bool {
        let (bar, left, pill, right) = self.nav_layout();
        if !bar.contains(x, y) {
            return false;
        }
        let at_home = !(self.fg.is_some() && self.appt.x > 0.5) && self.drawer.x < 0.5;
        if x < left.x + left.w {
            if at_home {
                self.launch("browser", "{\"focus\":\"address\"}", None);
                self.toast("Voice search needs a microphone");
            } else {
                self.do_back();
            }
        } else if absf(x - (pill.x + pill.w / 2.0)) < pill.w * 0.8 {
            if self.drawer.target > 0.5 {
                self.close_drawer();
            } else if at_home {
                self.open_drawer();
            } else {
                self.go_home();
            }
        } else if x > right.x - self.d(14.0) {
            self.launch("settings", "{\"tab\":\"network\"}", None);
        }
        true
    }

    // ---------------------------------------------------------------- all apps drawer
    pub(super) fn open_drawer(&mut self) {
        self.drawer.set_target(1.0);
        self.dfocus = self.dfocus.min(self.drawer_apps().len().saturating_sub(1));
        self.dscroll_to_focus();
        self.dirty = true;
    }
    pub(super) fn close_drawer(&mut self) {
        self.drawer.set_target(0.0);
        self.dirty = true;
    }
    pub(super) fn drawer_apps(&self) -> Vec<usize> {
        let s = self.sys.borrow();
        s.apps.iter().enumerate().filter(|(_, a)| !a.hidden).map(|(i, _)| i).collect()
    }
    /// (cols, cell_w, cell_h, icon, grid_top, grid_bottom)
    pub(super) fn drawer_geo(&self) -> (usize, f32, f32, f32, f32, f32) {
        let aw = self.app_w();
        let cols = clampf(floorf(aw / self.d(132.0)), 3.0, 6.0) as usize;
        let cw = aw / cols as f32;
        let ch = cw * 1.02;
        let top = self.insets[0] + self.d(70.0);
        let bot = self.h as f32 - self.navh() - self.softh();
        (cols, cw, ch, cw * 0.5, top, bot)
    }
    pub(super) fn drawer_cell(&self, n: usize) -> Rect {
        let (cols, cw, ch, _, top, _) = self.drawer_geo();
        rect(self.app_x() + (n % cols) as f32 * cw, top + (n / cols) as f32 * ch - self.dscroll, cw, ch)
    }
    fn dscroll_max(&self) -> f32 {
        let (cols, _, ch, _, top, bot) = self.drawer_geo();
        let rows = (self.drawer_apps().len() + cols - 1) / cols;
        maxf(0.0, rows as f32 * ch - (bot - top))
    }
    pub(super) fn dscroll_to_focus(&mut self) {
        let (_, _, ch, _, top, bot) = self.drawer_geo();
        let (cols, ..) = self.drawer_geo();
        let row = (self.dfocus / cols) as f32;
        let y0 = row * ch;
        if y0 < self.dscroll {
            self.dscroll = y0;
        } else if y0 + ch > self.dscroll + (bot - top) {
            self.dscroll = y0 + ch - (bot - top);
        }
        self.dscroll = clampf(self.dscroll, 0.0, self.dscroll_max());
    }

    pub(super) fn draw_drawer(&self, g: &mut Surface) {
        let t = self.drawer.x;
        if t < 0.005 {
            return;
        }
        let (w, h) = (self.w as f32, self.h as f32);
        let white = rgb(255, 255, 255);
        let (_cols, _cw, _ch, isz, top, bot) = self.drawer_geo();
        let lift = (1.0 - t) * self.d(40.0);
        g.rrect(0.0, 0.0, w, h - self.navh(), 0.0, rgba(14, 6, 40, (t * 236.0) as u32 as u8));
        let apps = self.drawer_apps();
        let s = self.sys.borrow();
        let old_clip = g.set_clip(0.0, top - self.d(6.0), w, bot - top + self.d(6.0));
        for (n, &ai) in apps.iter().enumerate() {
            let c = self.drawer_cell(n);
            if c.y + c.h < top - self.d(6.0) || c.y > bot {
                continue;
            }
            let a = &s.apps[ai];
            let f = self.dfocus == n;
            let sc = if f && self.dpad { 1.14 } else if self.dpress == Some(n) { 0.92 } else { 1.0 };
            let sz = isz * 0.86 * sc;
            let (cx, cy) = (c.x + c.w / 2.0, c.y + c.h * 0.42 + lift);
            let al = clampf(t * 1.2, 0.0, 1.0);
            g.shadow(cx - sz / 2.0, cy - sz / 2.0 + self.d(3.0), sz, sz, sz * 0.3, self.d(10.0), mul_alpha(rgba(0, 0, 20, 110), al));
            g.rrect(cx - sz / 2.0, cy - sz / 2.0, sz, sz, sz * 0.3, Paint::Linear { c0: mul_alpha(mix(a.color, white, 0.28), al), c1: mul_alpha(a.color, al), x0: cx - sz / 2.0, y0: cy - sz / 2.0, x1: cx + sz / 2.0, y1: cy + sz / 2.0 });
            draw_icon(g, &a.icon, cx, cy, sz * 0.56, mul_alpha(white, al));
            if f && self.dpad {
                g.rrect_stroke(cx - sz / 2.0 - self.d(3.0), cy - sz / 2.0 - self.d(3.0), sz + self.d(6.0), sz + self.d(6.0), sz * 0.3 + self.d(3.0), self.d(3.0), white);
            }
            let lab = trunc(&a.name, 12);
            let lw = Surface::text_width(&lab, self.d(12.5));
            g.text(&lab, cx - lw / 2.0, c.y + c.h * 0.42 + lift + sz / 2.0 + self.d(8.0), self.d(12.5), mul_alpha(white, al));
        }
        g.restore_clip(old_clip);
        // title = focused app name
        let title = apps.get(self.dfocus).map(|&ai| s.apps[ai].name.clone()).unwrap_or_default();
        cbtext(g, &title, w / 2.0, self.insets[0] + self.d(20.0) + lift, self.d(26.0), mul_alpha(white, clampf(t * 1.5, 0.0, 1.0)));
        // scroll dots on the right edge
        let mx = self.dscroll_max();
        if mx > 0.0 {
            let n = 3;
            for i in 0..n {
                let on = ((self.dscroll / mx) * (n as f32 - 1.0) + 0.5) as usize == i;
                g.circle(w - self.insets[1] - self.d(12.0), top + self.d(60.0) + i as f32 * self.d(14.0), if on { self.d(3.6) } else { self.d(2.6) }, if on { white } else { rgba(255, 255, 255, 110) });
            }
        }
        drop(s);
        // softkey bar
        let sy = bot;
        g.rrect(0.0, sy, w, self.softh(), 0.0, rgba(8, 4, 24, 238));
        let ty = sy + (self.softh() - self.d(14.0)) / 2.0;
        btext(g, "Home", self.insets[3] + self.d(16.0), ty, self.d(14.0), white);
        cbtext(g, "SELECT", w / 2.0, ty, self.d(14.0), white);
        let sw = Surface::text_width("Store", self.d(14.0));
        btext(g, "Store", w - self.insets[1] - self.d(16.0) - sw, ty, self.d(14.0), white);
    }

    pub(super) fn drawer_gesture(&mut self, g: Gesture) {
        let apps = self.drawer_apps();
        let (_, _, _, _, top, bot) = self.drawer_geo();
        let cell_at = |s: &System, x: f32, y: f32| -> Option<usize> { (0..apps.len()).find(|&n| s.drawer_cell(n).contains(x, y)) };
        match g {
            Gesture::Down { x, y } => {
                self.dpress = if y > top && y < bot { cell_at(self, x, y) } else { None };
            }
            Gesture::Up => self.dpress = None,
            Gesture::Tap { x, y } => {
                self.dpress = None;
                self.dpad = false;
                if y >= bot {
                    let third = self.w as f32 / 3.0;
                    if x < third {
                        self.close_drawer();
                    } else if x < third * 2.0 {
                        self.drawer_launch();
                    } else {
                        self.close_drawer();
                        self.launch("store", "", None);
                    }
                } else if let Some(n) = cell_at(self, x, y) {
                    self.dfocus = n;
                    self.drawer_launch();
                }
            }
            Gesture::PanBegin { .. } => {
                self.dpress = None;
                self.pan_last = (0.0, 0.0);
            }
            Gesture::Pan { dy, .. } => {
                let d = dy - self.pan_last.1;
                self.pan_last.1 = dy;
                let mx = self.dscroll_max();
                if self.dscroll <= 0.5 && dy > self.d(120.0) {
                    // overscroll downwards closes the drawer
                    self.drawer.drag_to(clampf(1.0 - (dy - self.d(120.0)) / (self.h as f32 * 0.4), 0.0, 1.0), self.dt);
                } else {
                    self.dscroll = clampf(self.dscroll - d, 0.0, mx);
                }
            }
            Gesture::PanEnd { .. } => {
                if self.drawer.x < 0.8 {
                    self.close_drawer();
                } else {
                    self.drawer.set_target(1.0);
                }
            }
            _ => {}
        }
    }

    pub(super) fn drawer_launch(&mut self) {
        let apps = self.drawer_apps();
        if let Some(&ai) = apps.get(self.dfocus) {
            let id = self.sys.borrow().apps[ai].id.clone();
            let from = self.drawer_cell(self.dfocus);
            self.close_drawer();
            self.launch(&id, "", Some(rect(from.x + from.w * 0.25, from.y + from.h * 0.1, from.w * 0.5, from.w * 0.5)));
        }
    }

    pub(super) fn drawer_key(&mut self, k: Key) {
        self.dpad = true;
        let apps = self.drawer_apps();
        let rs: Vec<Rect> = (0..apps.len()).map(|n| self.drawer_cell(n)).collect();
        let dir = match k {
            Key::Left => Some(0),
            Key::Right => Some(1),
            Key::Up => Some(2),
            Key::Down => Some(3),
            _ => None,
        };
        if let Some(d) = dir {
            // plain index arithmetic keeps the grid wrap-around friendly
            let (cols, ..) = self.drawer_geo();
            let n = apps.len();
            let cur = self.dfocus.min(n.saturating_sub(1));
            let next = match d {
                0 => if cur > 0 { cur - 1 } else { n - 1 },
                1 => if cur + 1 < n { cur + 1 } else { 0 },
                2 => if cur >= cols { cur - cols } else { cur },
                _ => if cur + cols < n { cur + cols } else { cur },
            };
            let _ = &rs;
            self.dfocus = next;
            self.dscroll_to_focus();
        } else if matches!(k, Key::Enter) {
            self.drawer_launch();
        } else if matches!(k, Key::Tab | Key::Menu) {
            self.close_drawer();
            self.launch("store", "", None);
        }
    }

    // ---------------------------------------------------------------- volume HUD
    pub(super) fn draw_hud(&self, g: &mut Surface) {
        let Some((ref label, val, life)) = self.hud else { return };
        let a = clampf(minf(life, 0.25) / 0.25, 0.0, 1.0);
        let w = self.w as f32;
        let bw = minf(w - self.d(32.0), self.d(420.0));
        let bh = self.d(78.0);
        let x = (w - bw) / 2.0;
        let y = self.h as f32 * 0.5 - bh / 2.0 + (1.0 - a) * self.d(14.0);
        g.shadow(x, y, bw, bh, self.d(22.0), self.d(18.0), mul_alpha(rgba(0, 0, 20, 140), a));
        g.rrect(x, y, bw, bh, self.d(22.0), mul_alpha(rgba(244, 242, 252, 246), a));
        let ink = mul_alpha(rgb(0x14, 0x10, 0x2C), a);
        draw_icon(g, "volume", x + self.d(28.0), y + self.d(26.0), self.d(22.0), ink);
        btext(g, label, x + self.d(52.0), y + self.d(15.0), self.d(17.0), ink);
        let txt = format!("{}/15", (val / 100.0 * 15.0 + 0.5) as i32);
        let tw = Surface::text_width(&txt, self.d(16.0));
        g.text(&txt, x + bw - self.d(20.0) - tw, y + self.d(16.0), self.d(16.0), ink);
        let (px, py, pw) = (x + self.d(20.0), y + self.d(52.0), bw - self.d(40.0));
        g.rrect(px, py, pw, self.d(6.0), self.d(3.0), mul_alpha(rgb(0xD5, 0xD0, 0xEA), a));
        g.rrect(px, py, maxf(self.d(6.0), pw * clampf(val / 100.0, 0.0, 1.0)), self.d(6.0), self.d(3.0), mul_alpha(self.th.accent, a));
    }
}

fn th_danger() -> Argb {
    rgb(0xFF, 0x4D, 0x5E)
}
