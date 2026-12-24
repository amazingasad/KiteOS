//! KiteOS 2D vector renderer. Anti-aliased rounded rects, circles, polygons,
//! lines, gradients, soft shadows, text and scaled blits. Software rasteriser
//! designed for tight inner loops and damage-free full-frame composition at
//! 60 fps on mid-range ARM cores. No Skia / Cairo / any external code.
use crate::ttf;
use crate::math::*;
use alloc::vec;
use alloc::vec::Vec;

pub type Argb = u32;

#[inline]
pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Argb {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}
#[inline]
pub const fn rgb(r: u8, g: u8, b: u8) -> Argb {
    rgba(r, g, b, 255)
}
#[inline]
pub fn with_alpha(c: Argb, a: u8) -> Argb {
    (c & 0x00FF_FFFF) | ((a as u32) << 24)
}
#[inline]
pub fn mul_alpha(c: Argb, f: f32) -> Argb {
    let a = ((c >> 24) as f32 * clampf(f, 0.0, 1.0)) as u32;
    (c & 0x00FF_FFFF) | (a << 24)
}
#[inline]
pub fn mix(c0: Argb, c1: Argb, t: f32) -> Argb {
    let t = (clampf(t, 0.0, 1.0) * 256.0) as u32;
    let it = 256 - t;
    let ch = |s: u32| -> u32 { (((c0 >> s) & 255) * it + ((c1 >> s) & 255) * t) >> 8 };
    (ch(24) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
}
/// Parse "#rgb", "#rrggbb" or "#aarrggbb".
pub fn parse_hex(s: &str) -> Option<Argb> {
    let s = s.strip_prefix('#')?;
    let hv = |c: u8| -> Option<u32> { (c as char).to_digit(16) };
    let b = s.as_bytes();
    match b.len() {
        3 => {
            let r = hv(b[0])? * 17;
            let g = hv(b[1])? * 17;
            let bl = hv(b[2])? * 17;
            Some(0xFF00_0000 | (r << 16) | (g << 8) | bl)
        }
        6 => {
            let mut v = 0u32;
            for &c in b {
                v = (v << 4) | hv(c)?;
            }
            Some(0xFF00_0000 | v)
        }
        8 => {
            let mut v = 0u32;
            for &c in b {
                v = (v << 4) | hv(c)?;
            }
            Some(v)
        }
        _ => None,
    }
}

#[inline]
fn blend(d: u32, s: u32, a: u32) -> u32 {
    if a == 0 {
        return d;
    }
    if a >= 255 {
        return 0xFF00_0000 | (s & 0x00FF_FFFF);
    }
    let ia = 255 - a;
    let r = (((s >> 16) & 255) * a + ((d >> 16) & 255) * ia + 127) / 255;
    let g = (((s >> 8) & 255) * a + ((d >> 8) & 255) * ia + 127) / 255;
    let b = ((s & 255) * a + (d & 255) * ia + 127) / 255;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

#[derive(Clone, Copy, Debug)]
pub enum Paint {
    Solid(Argb),
    /// Linear gradient from (x0,y0) to (x1,y1).
    Linear { c0: Argb, c1: Argb, x0: f32, y0: f32, x1: f32, y1: f32 },
}
impl Paint {
    #[inline]
    pub fn at(&self, x: f32, y: f32) -> Argb {
        match *self {
            Paint::Solid(c) => c,
            Paint::Linear { c0, c1, x0, y0, x1, y1 } => {
                let dx = x1 - x0;
                let dy = y1 - y0;
                let l2 = dx * dx + dy * dy;
                let t = if l2 <= 0.0001 { 0.0 } else { ((x - x0) * dx + (y - y0) * dy) / l2 };
                mix(c0, c1, t)
            }
        }
    }
    pub fn scaled(self, k: f32) -> Paint {
        match self {
            Paint::Solid(c) => Paint::Solid(c),
            Paint::Linear { c0, c1, x0, y0, x1, y1 } => Paint::Linear { c0, c1, x0: x0 * k, y0: y0 * k, x1: x1 * k, y1: y1 * k },
        }
    }
    pub fn vertical(c0: Argb, c1: Argb, y0: f32, y1: f32) -> Paint {
        Paint::Linear { c0, c1, x0: 0.0, y0, x1: 0.0, y1 }
    }
}
impl From<Argb> for Paint {
    fn from(c: Argb) -> Paint {
        Paint::Solid(c)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

#[derive(Clone)]
pub struct Surface {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
    pub clip: IRect,
    /// Logical→pixel scale applied to every drawing primitive (1.0 = raw pixels).
    pub k: f32,
}

/// Set by the shell while a transition is moving so window blits may use cheap nearest sampling.
pub static FAST_BLIT: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);
pub static SHADOWS_ENABLED: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);

impl Surface {
    pub fn new(w: i32, h: i32) -> Surface {
        Surface { w, h, px: vec![0xFF00_0000; (w * h) as usize], clip: IRect { x0: 0, y0: 0, x1: w, y1: h }, k: 1.0 }
    }
    /// A surface of logical size lw x lh rendered at `k` pixels per logical unit.
    pub fn new_scaled(lw: i32, lh: i32, k: f32) -> Surface {
        let mut s = Surface::new(ceilf(lw as f32 * k) as i32, ceilf(lh as f32 * k) as i32);
        s.k = k;
        s
    }
    pub fn lw(&self) -> f32 {
        self.w as f32 / self.k
    }
    pub fn lh(&self) -> f32 {
        self.h as f32 / self.k
    }
    pub fn clear(&mut self, c: Argb) {
        let c = 0xFF00_0000 | (c & 0x00FF_FFFF);
        for p in self.px.iter_mut() {
            *p = c;
        }
    }
    pub fn set_clip(&mut self, x: f32, y: f32, w: f32, h: f32) -> IRect {
        let k = self.k;
        let (x, y, w, h) = (x * k, y * k, w * k, h * k);
        let old = self.clip;
        let n = IRect {
            x0: maxf(old.x0 as f32, floorf(x)) as i32,
            y0: maxf(old.y0 as f32, floorf(y)) as i32,
            x1: minf(old.x1 as f32, ceilf(x + w)) as i32,
            y1: minf(old.y1 as f32, ceilf(y + h)) as i32,
        };
        self.clip = n;
        old
    }
    pub fn restore_clip(&mut self, c: IRect) {
        self.clip = c;
    }
    #[inline]
    pub fn get(&self, x: i32, y: i32) -> u32 {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            0xFF00_0000
        } else {
            self.px[(y * self.w + x) as usize]
        }
    }
    #[inline]
    fn put(&mut self, x: i32, y: i32, c: Argb, cov: f32) {
        // caller guarantees inside clip
        let a = (((c >> 24) as f32) * cov) as u32;
        if a == 0 {
            return;
        }
        let i = (y * self.w + x) as usize;
        self.px[i] = blend(self.px[i], c, a);
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Argb) {
        if self.k != 1.0 {
            let k = self.k;
            self.k = 1.0;
            let (x0, y0) = (floorf(x as f32 * k + 0.5) as i32, floorf(y as f32 * k + 0.5) as i32);
            let (x1, y1) = (floorf((x + w) as f32 * k + 0.5) as i32, floorf((y + h) as f32 * k + 0.5) as i32);
            self.fill_rect(x0, y0, x1 - x0, y1 - y0, c);
            self.k = k;
            return;
        }
        let x0 = x.max(self.clip.x0);
        let y0 = y.max(self.clip.y0);
        let x1 = (x + w).min(self.clip.x1);
        let y1 = (y + h).min(self.clip.y1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let a = c >> 24;
        for yy in y0..y1 {
            let row = (yy * self.w) as usize;
            let s = &mut self.px[row + x0 as usize..row + x1 as usize];
            if a >= 255 {
                let v = 0xFF00_0000 | (c & 0xFFFFFF);
                for p in s.iter_mut() {
                    *p = v;
                }
            } else {
                for p in s.iter_mut() {
                    *p = blend(*p, c, a);
                }
            }
        }
    }

    /// Anti-aliased rounded rectangle with solid colour or gradient.
    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, paint: impl Into<Paint>) {
        let paint = paint.into();
        if self.k != 1.0 {
            let k = self.k;
            self.k = 1.0;
            self.rrect(x * k, y * k, w * k, h * k, r * k, paint.scaled(k));
            self.k = k;
            return;
        }
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = maxf(0.0, minf(r, minf(w, h) / 2.0));
        let x1 = x + w;
        let y1 = y + h;
        let iy0 = (floorf(y) as i32).max(self.clip.y0);
        let iy1 = (ceilf(y1) as i32).min(self.clip.y1);
        let ix0 = (floorf(x) as i32).max(self.clip.x0);
        let ix1 = (ceilf(x1) as i32).min(self.clip.x1);
        let solid = matches!(paint, Paint::Solid(_));
        let cxl = x + r;
        let cxr = x1 - r;
        for py in iy0..iy1 {
            let fy0 = maxf(py as f32, y);
            let fy1 = minf(py as f32 + 1.0, y1);
            let cy = fy1 - fy0;
            if cy <= 0.0 {
                continue;
            }
            let pyc = py as f32 + 0.5;
            let in_corner = r > 0.5 && (pyc < y + r || pyc > y1 - r);
            let dy = if pyc < y + r { y + r - pyc } else { pyc - (y1 - r) };
            let mut px = ix0;
            while px < ix1 {
                let pxc = px as f32 + 0.5;
                let cov;
                if in_corner && (pxc < cxl || pxc > cxr) {
                    let dx = if pxc < cxl { cxl - pxc } else { pxc - cxr };
                    let d = sqrtf(dx * dx + dy * dy) - r;
                    cov = clampf(0.5 - d, 0.0, 1.0);
                } else {
                    let fx0 = maxf(px as f32, x);
                    let fx1 = minf(px as f32 + 1.0, x1);
                    cov = (fx1 - fx0) * cy;
                }
                if cov > 0.0 {
                    let col = if solid {
                        if let Paint::Solid(c) = paint {
                            c
                        } else {
                            0
                        }
                    } else {
                        paint.at(pxc, pyc)
                    };
                    self.put(px, py, col, cov);
                }
                // fast path: interior of a straight row (solid or gradient), no per-pixel coverage maths
                let (lim_l, lim_r) = if in_corner { (cxl, cxr) } else { (x + 1.0, x1 - 1.0) };
                if pxc >= lim_l && px + 1 < ix1 {
                    let endx = (floorf(lim_r) as i32).min(ix1);
                    if endx > px + 1 {
                        let row = (py * self.w) as usize;
                        match paint {
                            Paint::Solid(c) => {
                                let cc = ((c >> 24) as f32 * cy) as u32;
                                if cc > 0 {
                                    let (a, b) = (row + (px + 1) as usize, row + endx as usize);
                                    if cc >= 255 {
                                        let v = 0xFF00_0000 | (c & 0x00FF_FFFF);
                                        for d in &mut self.px[a..b] {
                                            *d = v;
                                        }
                                    } else {
                                        for d in &mut self.px[a..b] {
                                            *d = blend(*d, c, cc);
                                        }
                                    }
                                }
                            }
                            Paint::Linear { c0, c1, x0: gx0, y0: gy0, x1: gx1, y1: gy1 } => {
                                let gdx = gx1 - gx0;
                                let gdy = gy1 - gy0;
                                let l2 = gdx * gdx + gdy * gdy;
                                let (t0, dt) = if l2 <= 0.0001 {
                                    (0.0, 0.0)
                                } else {
                                    ((((px + 1) as f32 + 0.5 - gx0) * gdx + (pyc - gy0) * gdy) / l2, gdx / l2)
                                };
                                // 16.16 fixed point parameter, per-channel lerp in integers
                                let mut t = (clampf(t0, -4.0, 5.0) * 65536.0) as i32;
                                let dti = (clampf(dt, -4.0, 4.0) * 65536.0) as i32;
                                let cyi = (cy * 256.0) as u32;
                                for xx in (px + 1)..endx {
                                    let tt = (t.clamp(0, 65536) >> 8) as u32;
                                    let it = 256 - tt;
                                    let ch = |sh: u32| -> u32 { (((c0 >> sh) & 255) * it + ((c1 >> sh) & 255) * tt) >> 8 };
                                    let col = (ch(24) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0);
                                    let a = ((col >> 24) * cyi) >> 8;
                                    let i = row + xx as usize;
                                    self.px[i] = if a >= 255 { 0xFF00_0000 | (col & 0x00FF_FFFF) } else { blend(self.px[i], col, a) };
                                    t += dti;
                                }
                            }
                        }
                        px = endx;
                        continue;
                    }
                }
                px += 1;
            }
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, paint: impl Into<Paint>) {
        if self.k != 1.0 {
            let k = self.k;
            self.k = 1.0;
            self.circle(cx * k, cy * k, r * k, paint.into().scaled(k));
            self.k = k;
            return;
        }
        self.rrect(cx - r, cy - r, r * 2.0, r * 2.0, r, paint);
    }

    /// Ring / stroked rounded rect outline of the given thickness.
    pub fn rrect_stroke(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, c: Argb) {
        if self.k != 1.0 {
            let k = self.k;
            self.k = 1.0;
            self.rrect_stroke(x * k, y * k, w * k, h * k, r * k, t * k, c);
            self.k = k;
            return;
        }
        // outer minus inner via two coverage passes into scratch-free approach:
        let iy0 = (floorf(y - 1.0) as i32).max(self.clip.y0);
        let iy1 = (ceilf(y + h + 1.0) as i32).min(self.clip.y1);
        let ix0 = (floorf(x - 1.0) as i32).max(self.clip.x0);
        let ix1 = (ceilf(x + w + 1.0) as i32).min(self.clip.x1);
        let r = minf(r, minf(w, h) / 2.0);
        for py in iy0..iy1 {
            for px in ix0..ix1 {
                let outer = rr_cov(px as f32 + 0.5, py as f32 + 0.5, x, y, w, h, r);
                if outer <= 0.0 {
                    continue;
                }
                let inner = rr_cov(px as f32 + 0.5, py as f32 + 0.5, x + t, y + t, w - 2.0 * t, h - 2.0 * t, maxf(0.0, r - t));
                let cov = clampf(outer - inner, 0.0, 1.0);
                if cov > 0.0 {
                    self.put(px, py, c, cov);
                }
            }
        }
    }

    /// Soft drop shadow for a rounded rectangle.
    pub fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, blur: f32, c: Argb) {
        // KaiOS Smart Touch is flat (Metro): no drop shadows. Kept as a no-op so callers stay simple.
        if SHADOWS_ENABLED.load(core::sync::atomic::Ordering::Relaxed) == 0 {
            let _ = (x, y, w, h, r, blur, c);
            return;
        }
        if self.k != 1.0 {
            let k = self.k;
            self.k = 1.0;
            self.shadow(x * k, y * k, w * k, h * k, r * k, blur * k, c);
            self.k = k;
            return;
        }
        let r = minf(r, minf(w, h) / 2.0);
        let m = blur;
        let iy0 = (floorf(y - m) as i32).max(self.clip.y0);
        let iy1 = (ceilf(y + h + m) as i32).min(self.clip.y1);
        let ix0 = (floorf(x - m) as i32).max(self.clip.x0);
        let ix1 = (ceilf(x + w + m) as i32).min(self.clip.x1);
        let cx = x + w / 2.0;
        let cy = y + h / 2.0;
        let hx = w / 2.0 - r;
        let hy = h / 2.0 - r;
        for py in iy0..iy1 {
            let pyc = py as f32 + 0.5;
            let qy = absf(pyc - cy) - hy;
            let mut px = ix0;
            while px < ix1 {
                let pxc = px as f32 + 0.5;
                let qx = absf(pxc - cx) - hx;
                let ox = maxf(qx, 0.0);
                let oy = maxf(qy, 0.0);
                let d = sqrtf(ox * ox + oy * oy) + minf(maxf(qx, qy), 0.0) - r;
                if d < -m {
                    // deep inside: skip the interior in one jump (card covers it)
                    let jump_to = (cx + hx + r - m).max(pxc) as i32 + 1;
                    if qy < -m && pxc < cx && jump_to > px + 1 {
                        px = jump_to.min(ix1);
                        continue;
                    }
                }
                if d < m {
                    let t = clampf(0.5 - d / (2.0 * m), 0.0, 1.0);
                    let cov = t * t * (3.0 - 2.0 * t);
                    self.put(px, py, c, cov);
                }
                px += 1;
            }
        }
    }

    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: Argb) {
        if self.k != 1.0 {
            let k = self.k;
            self.k = 1.0;
            self.line(x0 * k, y0 * k, x1 * k, y1 * k, width * k, c);
            self.k = k;
            return;
        }
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = sqrtf(dx * dx + dy * dy);
        if len < 0.001 {
            self.circle(x0, y0, width / 2.0, c);
            return;
        }
        let nx = -dy / len * width / 2.0;
        let ny = dx / len * width / 2.0;
        self.polygon(&[(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny)], c);
        if width >= 3.0 {
            self.circle(x0, y0, width / 2.0, c);
            self.circle(x1, y1, width / 2.0, c);
        }
    }

    /// Even-odd polygon fill with 4x vertical / exact horizontal coverage.
    pub fn polygon(&mut self, pts: &[(f32, f32)], c: Argb) {
        if self.k != 1.0 {
            let k = self.k;
            self.k = 1.0;
            let v: Vec<(f32, f32)> = pts.iter().map(|p| (p.0 * k, p.1 * k)).collect();
            self.polygon(&v, c);
            self.k = k;
            return;
        }
        if pts.len() < 3 {
            return;
        }
        let mut miny = pts[0].1;
        let mut maxy = pts[0].1;
        let mut minx = pts[0].0;
        let mut maxx = pts[0].0;
        for &(x, y) in pts {
            miny = minf(miny, y);
            maxy = maxf(maxy, y);
            minx = minf(minx, x);
            maxx = maxf(maxx, x);
        }
        let iy0 = (floorf(miny) as i32).max(self.clip.y0);
        let iy1 = (ceilf(maxy) as i32).min(self.clip.y1);
        let ix0 = (floorf(minx) as i32).max(self.clip.x0);
        let ix1 = (ceilf(maxx) as i32).min(self.clip.x1);
        if ix1 <= ix0 || iy1 <= iy0 {
            return;
        }
        let bw = (ix1 - ix0) as usize;
        let mut acc = vec![0f32; bw];
        let mut xs: Vec<f32> = Vec::with_capacity(8);
        const SUB: i32 = 4;
        for py in iy0..iy1 {
            for v in acc.iter_mut() {
                *v = 0.0;
            }
            let mut any = false;
            for s in 0..SUB {
                let sy = py as f32 + (s as f32 + 0.5) / SUB as f32;
                xs.clear();
                let n = pts.len();
                for i in 0..n {
                    let (ax, ay) = pts[i];
                    let (bx, by) = pts[(i + 1) % n];
                    if (ay <= sy && by > sy) || (by <= sy && ay > sy) {
                        let t = (sy - ay) / (by - ay);
                        xs.push(ax + (bx - ax) * t);
                    }
                }
                xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
                let mut k = 0;
                while k + 1 < xs.len() {
                    let xa = maxf(xs[k], ix0 as f32);
                    let xb = minf(xs[k + 1], ix1 as f32);
                    if xb > xa {
                        any = true;
                        let pa = floorf(xa) as i32;
                        let pb = ceilf(xb) as i32;
                        for px in pa..pb {
                            let l = maxf(px as f32, xa);
                            let r = minf(px as f32 + 1.0, xb);
                            if r > l {
                                acc[(px - ix0) as usize] += (r - l) / SUB as f32;
                            }
                        }
                    }
                    k += 2;
                }
            }
            if any {
                for (i, &cv) in acc.iter().enumerate() {
                    if cv > 0.0 {
                        self.put(ix0 + i as i32, py, c, clampf(cv, 0.0, 1.0));
                    }
                }
            }
        }
    }

    /// em size in px for a text `size` (size = line cell height; Open Sans cap height lands at ~0.75 * size).
    #[inline]
    pub fn em(size: f32) -> f32 {
        size * 1.05
    }

    pub fn text_width(s: &str, size: f32) -> f32 {
        ttf::width(s, Self::em(size), false)
    }
    pub fn text_width_b(s: &str, size: f32) -> f32 {
        ttf::width(s, Self::em(size), true)
    }

    /// Draws text with top-left at (x,y); returns advance width. size = line cell height in px.
    pub fn text(&mut self, s: &str, x: f32, y: f32, size: f32, c: Argb) -> f32 {
        self.text_face(s, x, y, size, c, false)
    }
    pub fn text_b(&mut self, s: &str, x: f32, y: f32, size: f32, c: Argb) -> f32 {
        self.text_face(s, x, y, size, c, true)
    }

    fn text_face(&mut self, s: &str, x: f32, y: f32, size: f32, c: Argb, bold: bool) -> f32 {
        if self.k != 1.0 {
            let k = self.k;
            self.k = 1.0;
            let r = self.text_face(s, x * k, y * k, size * k, c, bold);
            self.k = k;
            return r / k;
        }
        let px = Self::em(size);
        let base = floorf(y + 0.88 * size + 0.5) as i32;
        let mut cx = x;
        let (cx0, cy0, cx1, cy1) = (self.clip.x0, self.clip.y0, self.clip.x1, self.clip.y1);
        let ca = c >> 24;
        for ch in s.chars() {
            let adv = ttf::advance(ch, px, bold);
            if ch != ' ' {
                let gx = floorf(cx + 0.5) as i32;
                ttf::with_glyph(ch, px, bold, |g| {
                    let (ox, oy) = (gx + g.left, base - g.top);
                    if ox >= cx1 || oy >= cy1 || ox + g.w <= cx0 || oy + g.h <= cy0 {
                        return;
                    }
                    for gy in 0..g.h {
                        let py = oy + gy;
                        if py < cy0 || py >= cy1 {
                            continue;
                        }
                        let row = (py * self.w) as usize;
                        for gxx in 0..g.w {
                            let pxx = ox + gxx;
                            if pxx < cx0 || pxx >= cx1 {
                                continue;
                            }
                            let v = g.a[(gy * g.w + gxx) as usize] as u32;
                            if v == 0 {
                                continue;
                            }
                            let a = v * ca / 255;
                            let i = row + pxx as usize;
                            self.px[i] = if a >= 255 { 0xFF00_0000 | (c & 0x00FF_FFFF) } else { blend(self.px[i], c, a) };
                        }
                    }
                });
            }
            cx += adv;
        }
        cx - x
    }

    pub fn blit(&mut self, src: &Surface, dx: i32, dy: i32, alpha: f32) {
        let a = (clampf(alpha, 0.0, 1.0) * 255.0) as u32;
        for sy in 0..src.h {
            let y = dy + sy;
            if y < self.clip.y0 || y >= self.clip.y1 {
                continue;
            }
            for sx in 0..src.w {
                let x = dx + sx;
                if x < self.clip.x0 || x >= self.clip.x1 {
                    continue;
                }
                let s = src.px[(sy * src.w + sx) as usize];
                let i = (y * self.w + x) as usize;
                self.px[i] = if a >= 255 { s } else { blend(self.px[i], s, a) };
            }
        }
    }

    /// Scaled blit with 4-tap filtering and rounded-corner mask.
    pub fn blit_scaled(&mut self, src: &Surface, dx: f32, dy: f32, dw: f32, dh: f32, radius: f32, alpha: f32) {
        self.blit_crop(src, 1.0, dx, dy, dw, dh, radius, alpha);
    }

    /// Like `blit_scaled` but only the top `hfrac` of the source is shown (recents tiles).
    pub fn blit_crop(&mut self, src: &Surface, hfrac: f32, dx: f32, dy: f32, dw: f32, dh: f32, radius: f32, alpha: f32) {
        if self.k != 1.0 {
            let k = self.k;
            self.k = 1.0;
            self.blit_crop(src, hfrac, dx * k, dy * k, dw * k, dh * k, radius * k, alpha);
            self.k = k;
            return;
        }
        if dw < 1.0 || dh < 1.0 {
            return;
        }
        // settled windows: snap to the pixel grid so the 1:1 row-copy path is taken
        let (mut dx, mut dy) = (dx, dy);
        let snap = hfrac >= 0.999 && absf(dw - src.w as f32) <= 4.0 && absf(dh - src.h as f32) <= 4.0;
        if snap {
            dx = floorf(dx + 0.5);
            dy = floorf(dy + 0.5);
        }
        let iy0 = (floorf(dy) as i32).max(self.clip.y0);
        let iy1 = (ceilf(dy + dh) as i32).min(self.clip.y1);
        let ix0 = (floorf(dx) as i32).max(self.clip.x0);
        let ix1 = (ceilf(dx + dw) as i32).min(self.clip.x1);
        let kx = if snap { 1.0 } else { src.w as f32 / dw };
        let ky = if snap { 1.0 } else { src.h as f32 * hfrac / dh };
        let r = minf(radius, minf(dw, dh) / 2.0);
        let a256 = (clampf(alpha, 0.0, 1.0) * 255.0) as u32;
        if a256 == 0 {
            return;
        }
        // 1:1 integer-aligned blit (the common case for a settled app window): row copies
        let unit = absf(kx - 1.0) < 0.002 && absf(ky - 1.0) < 0.002 && absf(dx - floorf(dx)) < 0.002 && absf(dy - floorf(dy)) < 0.002;
        let down = kx > 1.8 || ky > 1.8;
        // while a transition is moving, nearest sampling through per-column tables is plenty and 5x cheaper
        let fast = !unit && !down && FAST_BLIT.load(core::sync::atomic::Ordering::Relaxed) != 0;
        let (cx0, cx1) = (dx + r, dx + dw - r);
        let (cy0, cy1) = (dy + r, dy + dh - r);
        let ncol = (ix1 - ix0).max(0) as usize;
        let mut cols: Vec<(i32, i32, u32)> = Vec::new();
        if !unit && !down {
            cols.reserve(ncol);
            for px in ix0..ix1 {
                let u = clampf((px as f32 + 0.5 - dx) * kx, 0.0, src.w as f32 - 0.001);
                if fast {
                    cols.push((u as i32, u as i32, 0));
                } else {
                    let uu = clampf(u - 0.5, 0.0, (src.w - 1) as f32);
                    let x0 = uu as i32;
                    cols.push((x0, (x0 + 1).min(src.w - 1), ((uu - x0 as f32) * 256.0) as u32));
                }
            }
        }
        let sw = src.w as usize;
        let (ldx, ldy) = (dx as i32, dy as i32);
        for py in iy0..iy1 {
            let pyc = py as f32 + 0.5;
            let v = (pyc - dy) * ky;
            let row_corner = r > 0.5 && (pyc < cy0 || pyc > cy1);
            let edge_row = pyc - dy < 1.0 || dy + dh - pyc < 1.0;
            // interior span of this row: no coverage maths needed
            let (lx, rx) = if edge_row || row_corner { (ix1, ix1) } else { (ix0.max(ceilf(dx + 1.0) as i32), ix1.min(floorf(dx + dw - 1.0) as i32)) };
            let (lx, rx) = if lx < rx { (lx, rx) } else { (ix1, ix1) };
            let drow = (py * self.w) as usize;
            if unit && a256 >= 255 && lx < rx {
                let sy = (py - ldy).clamp(0, src.h - 1) as usize;
                let sx = lx - ldx;
                if sx >= 0 && sx + (rx - lx) <= src.w {
                    let srow = sy * sw + sx as usize;
                    let n = (rx - lx) as usize;
                    self.px[drow + lx as usize..drow + rx as usize].copy_from_slice(&src.px[srow..srow + n]);
                }
            }
            // fast interior for scaled blits
            let mut done_lo = ix1;
            let mut done_hi = ix1;
            if !unit && !down && lx < rx {
                let (vy, y0i, y1i, fy);
                if fast {
                    vy = clampf(v, 0.0, src.h as f32 - 0.001);
                    y0i = vy as usize;
                    y1i = y0i;
                    fy = 0;
                } else {
                    let vv = clampf(v - 0.5, 0.0, (src.h - 1) as f32);
                    y0i = vv as usize;
                    y1i = (y0i + 1).min(src.h as usize - 1);
                    fy = ((vv - y0i as f32) * 256.0) as u32;
                }
                let (r0, r1) = (y0i * sw, y1i * sw);
                for px in lx..rx {
                    let (c0, c1, fx) = cols[(px - ix0) as usize];
                    let sv = if fast {
                        src.px[r0 + c0 as usize]
                    } else {
                        let top = lerp_px(src.px[r0 + c0 as usize], src.px[r0 + c1 as usize], fx);
                        let bot = lerp_px(src.px[r1 + c0 as usize], src.px[r1 + c1 as usize], fx);
                        lerp_px(top, bot, fy)
                    };
                    let i = drow + px as usize;
                    self.px[i] = if a256 >= 255 { 0xFF00_0000 | (sv & 0x00FF_FFFF) } else { blend(self.px[i], sv, a256) };
                }
                done_lo = lx;
                done_hi = rx;
            } else if unit && a256 >= 255 && lx < rx {
                done_lo = lx;
                done_hi = rx;
            }
            let mut px = ix0;
            while px < ix1 {
                if px >= done_lo && px < done_hi {
                    px = done_hi;
                    continue;
                }
                let pxc = px as f32 + 0.5;
                let need_cov = edge_row || (row_corner && (pxc < cx0 || pxc > cx1)) || pxc - dx < 1.0 || dx + dw - pxc < 1.0;
                let mut a = a256;
                if need_cov {
                    let cov = rr_cov(pxc, pyc, dx, dy, dw, dh, r) * alpha;
                    if cov <= 0.0 {
                        px += 1;
                        continue;
                    }
                    a = (cov * 255.0) as u32;
                }
                let sv = if unit {
                    let sx = px - ldx;
                    let sy = py - ldy;
                    src.get(sx.clamp(0, src.w - 1), sy.clamp(0, src.h - 1))
                } else if down {
                    sample4(src, (pxc - dx) * kx, v, 0.25 * kx, 0.25 * ky)
                } else {
                    bilinear(src, (pxc - dx) * kx, v)
                };
                let i = drow + px as usize;
                self.px[i] = if a >= 255 { 0xFF00_0000 | (sv & 0x00FF_FFFF) } else { blend(self.px[i], sv, a) };
                px += 1;
            }
        }
    }

    /// Dim the whole clip region towards a colour (scrims).
    pub fn tint(&mut self, c: Argb) {
        let a = c >> 24;
        if a == 0 {
            return;
        }
        let (x0, y0, x1, y1) = (self.clip.x0, self.clip.y0, self.clip.x1, self.clip.y1);
        for y in y0..y1 {
            let row = (y * self.w) as usize;
            for x in x0..x1 {
                let i = row + x as usize;
                self.px[i] = blend(self.px[i], c, a);
            }
        }
    }

    pub fn save_bmp(&self) -> Vec<u8> {
        let row = (self.w * 3 + 3) & !3;
        let size = 54 + row * self.h;
        let mut out = Vec::with_capacity(size as usize);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(size as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(self.w as u32).to_le_bytes());
        out.extend_from_slice(&(self.h as u32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&((row * self.h) as u32).to_le_bytes());
        out.extend_from_slice(&2835u32.to_le_bytes());
        out.extend_from_slice(&2835u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        for y in (0..self.h).rev() {
            for x in 0..self.w {
                let p = self.px[(y * self.w + x) as usize];
                out.push(p as u8);
                out.push((p >> 8) as u8);
                out.push((p >> 16) as u8);
            }
            for _ in 0..(row - self.w * 3) {
                out.push(0);
            }
        }
        out
    }

    /// FNV-1a over all pixels: used by the QEMU smoke test to prove rendering ran.
    pub fn checksum(&self) -> u32 {
        let mut h = 0x811C_9DC5u32;
        for &p in &self.px {
            h ^= p;
            h = h.wrapping_mul(0x0100_0193);
        }
        h
    }
}

/// Coverage of a rounded rect at a pixel centre.
#[inline]
pub fn rr_cov(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let cx = x + w / 2.0;
    let cy = y + h / 2.0;
    let qx = absf(px - cx) - (w / 2.0 - r);
    let qy = absf(py - cy) - (h / 2.0 - r);
    let ox = maxf(qx, 0.0);
    let oy = maxf(qy, 0.0);
    let d = sqrtf(ox * ox + oy * oy) + minf(maxf(qx, qy), 0.0) - r;
    clampf(0.5 - d, 0.0, 1.0)
}

#[inline]
fn lerp_px(a: u32, b: u32, t: u32) -> u32 {
    let it = 256 - t;
    let rb = (((a & 0x00FF_00FF) * it + (b & 0x00FF_00FF) * t) >> 8) & 0x00FF_00FF;
    let ag = ((((a >> 8) & 0x00FF_00FF) * it + ((b >> 8) & 0x00FF_00FF) * t)) & 0xFF00_FF00;
    rb | ag
}
#[inline]
fn bilinear(src: &Surface, u: f32, v: f32) -> u32 {
    let u = clampf(u - 0.5, 0.0, (src.w - 1) as f32);
    let v = clampf(v - 0.5, 0.0, (src.h - 1) as f32);
    let x0 = u as i32;
    let y0 = v as i32;
    let fx = ((u - x0 as f32) * 256.0) as u32;
    let fy = ((v - y0 as f32) * 256.0) as u32;
    let x1 = (x0 + 1).min(src.w - 1);
    let y1 = (y0 + 1).min(src.h - 1);
    let w = src.w as usize;
    let r0 = y0 as usize * w;
    let r1 = y1 as usize * w;
    let top = lerp_px(src.px[r0 + x0 as usize], src.px[r0 + x1 as usize], fx);
    let bot = lerp_px(src.px[r1 + x0 as usize], src.px[r1 + x1 as usize], fx);
    lerp_px(top, bot, fy)
}
fn sample4(src: &Surface, u: f32, v: f32, ox: f32, oy: f32) -> u32 {
    let a = bilinear(src, u - ox, v - oy);
    let b = bilinear(src, u + ox, v - oy);
    let c = bilinear(src, u - ox, v + oy);
    let d = bilinear(src, u + ox, v + oy);
    lerp_px(lerp_px(a, b, 128), lerp_px(c, d, 128), 128)
}
