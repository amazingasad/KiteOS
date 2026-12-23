//! BlackBerry Classic style "Recent Apps": a tile grid of live app snapshots with an edge-triggered
//! entry, swipe-up-to-close, a Clear All button and D-pad focus cycling.
use super::home::{btext, cbtext};
use super::*;

impl System {
    pub(super) fn open_recents(&mut self) {
        self.rfocus = self.fg.unwrap_or(0).min(self.apps.len().saturating_sub(1));
        self.sw.set_target(1.0);
        self.dirty = true;
    }

    /// (cols, tile_w, tile_h, gap, left, top)
    fn rgeo(&self) -> (usize, f32, f32, f32, f32, f32) {
        let aw = self.app_w();
        let cols = if aw / self.dp >= 900.0 { 3 } else { 2 };
        let m = self.d(16.0);
        let gap = self.d(14.0);
        let tw = (aw - 2.0 * m - gap * (cols as f32 - 1.0)) / cols as f32;
        let th = tw * 1.12;
        (cols, tw, th, gap, self.app_x() + m, self.insets[0] + self.d(112.0))
    }
    fn tile_rect(&self, i: usize) -> Rect {
        let (cols, tw, th, gap, left, top) = self.rgeo();
        let off = self.apps.get(i).map(|r| r.off.x).unwrap_or(0.0);
        rect(left + (i % cols) as f32 * (tw + gap), top + (i / cols) as f32 * (th + gap) + off, tw, th)
    }
    fn tile_at(&self, x: f32, y: f32) -> Option<usize> {
        (0..self.apps.len()).find(|&i| self.tile_rect(i).contains(x, y))
    }
    fn clear_btn(&self) -> Rect {
        let w = self.d(104.0);
        rect(self.w as f32 - self.insets[1] - self.d(16.0) - w, self.insets[0] + self.d(22.0), w, self.d(38.0))
    }
    fn close_btn(&self, r: &Rect) -> Rect {
        let s = self.d(30.0);
        rect(r.x + r.w - s - self.d(8.0), r.y + r.h - s - self.d(6.0), s, s)
    }

    pub(super) fn clear_all(&mut self) {
        let hh = self.h as f32;
        for r in self.apps.iter_mut() {
            r.gone = true;
            r.off.release(-hh * 0.9, -1400.0);
        }
        self.fg = None;
        self.appt.snap(0.0);
        self.dirty = true;
    }

    pub(super) fn open_tile(&mut self, i: usize) {
        if i >= self.apps.len() {
            return;
        }
        self.fg = Some(i);
        self.appt.snap(1.0);
        self.sw.set_target(0.0);
        self.apps[i].app.lifecycle(true);
    }

    pub(super) fn recents_key(&mut self, k: Key) {
        self.dpad = true;
        let n = self.apps.len();
        if n == 0 {
            return;
        }
        let (cols, ..) = self.rgeo();
        let wrap = self.sys.borrow().get("focus_wrap", "1") == "1";
        let c = self.rfocus.min(n - 1);
        let step = |c: usize, d: i32| -> usize {
            let t = c as i32 + d;
            if t < 0 {
                if wrap { n - 1 } else { c }
            } else if t as usize >= n {
                if wrap { 0 } else { c }
            } else {
                t as usize
            }
        };
        match k {
            Key::Left => self.rfocus = step(c, -1),
            Key::Right | Key::Tab => self.rfocus = step(c, 1),
            Key::Up => self.rfocus = step(c, -(cols as i32)),
            Key::Down => self.rfocus = step(c, cols as i32),
            Key::Enter => self.open_tile(c),
            Key::Backspace => {
                self.apps[c].gone = true;
                self.apps[c].off.release(-(self.h as f32) * 0.9, -1400.0);
            }
            _ => {}
        }
    }

    pub(super) fn switcher_gesture(&mut self, g: Gesture) {
        match g {
            Gesture::Tap { x, y } => {
                self.dpad = false;
                if self.clear_btn().contains(x, y) {
                    return self.clear_all();
                }
                if let Some(i) = self.tile_at(x, y) {
                    let r = self.tile_rect(i);
                    if self.close_btn(&r).contains(x, y) {
                        self.apps[i].gone = true;
                        self.apps[i].off.release(-(self.h as f32) * 0.9, -1400.0);
                    } else {
                        self.open_tile(i);
                    }
                } else {
                    self.sw.set_target(0.0);
                }
            }
            Gesture::PanBegin { x, y } => {
                self.pan_last = (x, y);
                self.sw_drag = match self.tile_at(x, y) {
                    Some(i) => SwDrag::Close(i),
                    None => SwDrag::None,
                };
            }
            Gesture::Pan { dy, .. } => {
                if let SwDrag::Close(i) = self.sw_drag {
                    if i < self.apps.len() {
                        self.apps[i].off.drag_to(minf(dy, 0.0), self.dt);
                    }
                }
            }
            Gesture::PanEnd { vy, .. } => {
                if let SwDrag::Close(i) = self.sw_drag {
                    if i < self.apps.len() {
                        if self.apps[i].off.x < -self.d(110.0) || vy < -700.0 {
                            self.apps[i].gone = true;
                            self.apps[i].off.release(-(self.h as f32) * 0.9, minf(vy, -1100.0));
                        } else {
                            self.apps[i].off.release(0.0, vy);
                        }
                    }
                }
                self.sw_drag = SwDrag::None;
            }
            _ => {}
        }
    }

    pub(super) fn draw_recents(&mut self, g: &mut Surface) {
        let sw = clampf(self.sw.x, 0.0, 1.0);
        let (w, h) = (self.w as f32, self.h as f32);
        let white = rgb(255, 255, 255);
        g.rrect(0.0, 0.0, w, h, 0.0, Paint::Linear { c0: rgb(0x0A, 0x08, 0x18), c1: rgb(0x1B, 0x10, 0x44), x0: 0.0, y0: 0.0, x1: w * 0.4, y1: h });
        let a = sw;
        btext(g, "Recent Apps", self.app_x() + self.d(20.0), self.insets[0] + self.d(20.0), self.d(26.0), mul_alpha(white, a));
        g.text("Swipe tile up to close \u{2022} Use arrows to cycle", self.app_x() + self.d(20.0), self.insets[0] + self.d(58.0), self.d(12.5), mul_alpha(rgb(0xC9, 0xC2, 0xEE), a));
        let cb = self.clear_btn();
        g.rrect(cb.x, cb.y, cb.w, cb.h, cb.h / 2.0, mul_alpha(rgb(0x2C, 0x24, 0x5C), a));
        cbtext(g, "Clear All", cb.x + cb.w / 2.0, cb.y + (cb.h - self.d(14.0)) / 2.0, self.d(14.0), mul_alpha(white, a));
        if self.apps.is_empty() {
            cbtext(g, "No recent apps", w / 2.0, h * 0.42, self.d(20.0), mul_alpha(rgb(0xA9, 0xA4, 0xCF), a));
            return;
        }
        let (_, tw, th, ..) = self.rgeo();
        for i in 0..self.apps.len() {
            let r0 = self.tile_rect(i);
            let k = lerp(0.9, 1.0, sw);
            let r = rect(r0.x + r0.w * (1.0 - k) / 2.0, r0.y + r0.h * (1.0 - k) / 2.0, r0.w * k, r0.h * k);
            let alpha = a * (1.0 - clampf(-self.apps[i].off.x / (h * 0.6), 0.0, 1.0));
            let focus = i == self.rfocus && (self.dpad || self.apps.len() == 1);
            let rad = self.d(18.0);
            g.shadow(r.x, r.y + self.d(4.0), r.w, r.h, rad, self.d(14.0), mul_alpha(rgba(0, 0, 20, 140), alpha));
            let srf = &self.apps[i].app.surf;
            let frac = clampf((th / tw) * (srf.w as f32 / srf.h as f32), 0.1, 1.0);
            g.blit_crop(srf, frac, r.x, r.y, r.w, r.h, rad, alpha);
            // caption bar with close button
            let bh = self.d(42.0);
            g.rrect(r.x, r.y + r.h - bh, r.w, bh, rad, mul_alpha(rgba(10, 6, 30, 232), alpha));
            g.rrect(r.x, r.y + r.h - bh, r.w, bh * 0.5, 0.0, mul_alpha(rgba(10, 6, 30, 232), alpha));
            btext(g, &trunc(&self.apps[i].app.man.name, 14), r.x + self.d(12.0), r.y + r.h - bh + (bh - self.d(14.0)) / 2.0, self.d(14.0), mul_alpha(white, alpha));
            let cbx = self.close_btn(&r);
            g.circle(cbx.x + cbx.w / 2.0, cbx.y + cbx.h / 2.0 - self.d(2.0), self.d(11.0), mul_alpha(rgba(255, 255, 255, 40), alpha));
            draw_icon(g, "close", cbx.x + cbx.w / 2.0, cbx.y + cbx.h / 2.0 - self.d(2.0), self.d(12.0), mul_alpha(white, alpha));
            if focus {
                g.rrect_stroke(r.x - self.d(3.0), r.y - self.d(3.0), r.w + self.d(6.0), r.h + self.d(6.0), rad + self.d(3.0), self.d(3.5), mul_alpha(self.th.accent2, alpha));
            }
        }
    }
}
