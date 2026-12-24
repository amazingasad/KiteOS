//! TrueType renderer written for KiteOS: parses a (hint-free, subset) TrueType face, flattens the quadratic
//! outlines and rasterises them with exact-area anti-aliasing into cached 8-bit coverage masks.
//! The system face is Open Sans (SIL OFL 1.1, see fonts/OFL-OpenSans.txt) - the typeface KaiOS uses.
use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

static REGULAR: &[u8] = include_bytes!("fonts/OpenSans-Regular.ttf");
static BOLD: &[u8] = include_bytes!("fonts/OpenSans-Bold.ttf");

pub const CAP_EM: f32 = 1462.0 / 2048.0;

pub struct Face {
    d: &'static [u8],
    upem: f32,
    long_loca: bool,
    loca: usize,
    glyf: usize,
    hmtx: usize,
    nhm: usize,
    cmap: usize,
    ngl: usize,
}

fn u16_at(d: &[u8], o: usize) -> u32 {
    if o + 2 <= d.len() { ((d[o] as u32) << 8) | d[o + 1] as u32 } else { 0 }
}
fn i16_at(d: &[u8], o: usize) -> i32 {
    u16_at(d, o) as u16 as i16 as i32
}
fn u32_at(d: &[u8], o: usize) -> u32 {
    (u16_at(d, o) << 16) | u16_at(d, o + 2)
}

impl Face {
    fn new(d: &'static [u8]) -> Face {
        let nt = u16_at(d, 4) as usize;
        let mut f = Face { d, upem: 2048.0, long_loca: false, loca: 0, glyf: 0, hmtx: 0, nhm: 0, cmap: 0, ngl: 0 };
        let (mut head, mut hhea, mut maxp, mut cmap) = (0, 0, 0, 0);
        for i in 0..nt {
            let r = 12 + i * 16;
            let tag = &d[r..r + 4];
            let off = u32_at(d, r + 8) as usize;
            match tag {
                b"head" => head = off,
                b"hhea" => hhea = off,
                b"maxp" => maxp = off,
                b"cmap" => cmap = off,
                b"loca" => f.loca = off,
                b"glyf" => f.glyf = off,
                b"hmtx" => f.hmtx = off,
                _ => {}
            }
        }
        f.upem = u16_at(d, head + 18) as f32;
        f.long_loca = i16_at(d, head + 50) != 0;
        f.nhm = u16_at(d, hhea + 34) as usize;
        f.ngl = u16_at(d, maxp + 4) as usize;
        // pick a Unicode BMP format-4 subtable
        let n = u16_at(d, cmap + 2) as usize;
        for i in 0..n {
            let r = cmap + 4 + i * 8;
            let (pid, eid, off) = (u16_at(d, r), u16_at(d, r + 2), u32_at(d, r + 4) as usize);
            if (pid == 3 && eid == 1) || pid == 0 {
                if u16_at(d, cmap + off) == 4 {
                    f.cmap = cmap + off;
                    break;
                }
            }
        }
        f
    }

    pub fn glyph_id(&self, c: char) -> usize {
        let c = c as u32;
        if c > 0xFFFF || self.cmap == 0 {
            return 0;
        }
        let d = self.d;
        let segx2 = u16_at(d, self.cmap + 6) as usize;
        let end = self.cmap + 14;
        let start = end + segx2 + 2;
        let delta = start + segx2;
        let range = delta + segx2;
        let mut i = 0;
        while i < segx2 {
            if u16_at(d, end + i) >= c {
                let s = u16_at(d, start + i);
                if s > c {
                    return 0;
                }
                let ro = u16_at(d, range + i) as usize;
                let dl = u16_at(d, delta + i);
                if ro == 0 {
                    return ((c + dl) & 0xFFFF) as usize;
                }
                let g = u16_at(d, range + i + ro + 2 * (c - s) as usize) as u32;
                return if g == 0 { 0 } else { ((g + dl) & 0xFFFF) as usize };
            }
            i += 2;
        }
        0
    }

    /// Horizontal advance in em units.
    pub fn advance_em(&self, gid: usize) -> f32 {
        let i = gid.min(self.nhm.saturating_sub(1));
        u16_at(self.d, self.hmtx + i * 4) as f32 / self.upem
    }

    fn glyph_range(&self, gid: usize) -> Option<(usize, usize)> {
        if gid >= self.ngl {
            return None;
        }
        let (a, b) = if self.long_loca {
            (u32_at(self.d, self.loca + gid * 4) as usize, u32_at(self.d, self.loca + gid * 4 + 4) as usize)
        } else {
            (u16_at(self.d, self.loca + gid * 2) as usize * 2, u16_at(self.d, self.loca + gid * 2 + 2) as usize * 2)
        };
        if b <= a { None } else { Some((self.glyf + a, self.glyf + b)) }
    }

    /// Outline as closed contours of (x, y, on-curve) in font units.
    fn outline(&self, gid: usize, depth: u32, out: &mut Vec<Vec<(f32, f32, bool)>>, dx: f32, dy: f32, m: [f32; 4]) {
        let Some((o, _)) = self.glyph_range(gid) else { return };
        let d = self.d;
        let nc = i16_at(d, o);
        if nc < 0 {
            if depth > 3 {
                return;
            }
            let mut p = o + 10;
            loop {
                let flags = u16_at(d, p);
                let sub = u16_at(d, p + 2) as usize;
                p += 4;
                let (ax, ay);
                if flags & 1 != 0 {
                    ax = i16_at(d, p);
                    ay = i16_at(d, p + 2);
                    p += 4;
                } else {
                    ax = d.get(p).map(|&v| v as i8 as i32).unwrap_or(0);
                    ay = d.get(p + 1).map(|&v| v as i8 as i32).unwrap_or(0);
                    p += 2;
                }
                let f2 = |o: usize| i16_at(d, o) as f32 / 16384.0;
                let mut mm = [1.0, 0.0, 0.0, 1.0];
                if flags & 0x08 != 0 {
                    let s = f2(p);
                    mm = [s, 0.0, 0.0, s];
                    p += 2;
                } else if flags & 0x40 != 0 {
                    mm = [f2(p), 0.0, 0.0, f2(p + 2)];
                    p += 4;
                } else if flags & 0x80 != 0 {
                    mm = [f2(p), f2(p + 2), f2(p + 4), f2(p + 6)];
                    p += 8;
                }
                let (ox, oy) = if flags & 2 != 0 { (ax as f32, ay as f32) } else { (0.0, 0.0) };
                let mut sub_out = Vec::new();
                self.outline(sub, depth + 1, &mut sub_out, 0.0, 0.0, [1.0, 0.0, 0.0, 1.0]);
                for c in sub_out {
                    out.push(
                        c.into_iter()
                            .map(|(x, y, on)| {
                                let (x, y) = (x * mm[0] + y * mm[2], x * mm[1] + y * mm[3]);
                                let (x, y) = (x + ox, y + oy);
                                (x * m[0] + y * m[2] + dx, x * m[1] + y * m[3] + dy, on)
                            })
                            .collect(),
                    );
                }
                if flags & 0x20 == 0 {
                    break;
                }
            }
            return;
        }
        let nc = nc as usize;
        let mut ends = Vec::with_capacity(nc);
        for i in 0..nc {
            ends.push(u16_at(d, o + 10 + i * 2) as usize);
        }
        let np = ends.last().map(|e| e + 1).unwrap_or(0);
        let il = u16_at(d, o + 10 + nc * 2) as usize;
        let mut p = o + 12 + nc * 2 + il;
        let mut flags = Vec::with_capacity(np);
        while flags.len() < np {
            let f = d.get(p).copied().unwrap_or(0);
            p += 1;
            flags.push(f);
            if f & 8 != 0 {
                let r = d.get(p).copied().unwrap_or(0);
                p += 1;
                for _ in 0..r {
                    if flags.len() < np {
                        flags.push(f);
                    }
                }
            }
        }
        let mut xs = Vec::with_capacity(np);
        let mut v = 0i32;
        for &f in &flags {
            if f & 2 != 0 {
                let b = d.get(p).copied().unwrap_or(0) as i32;
                p += 1;
                v += if f & 16 != 0 { b } else { -b };
            } else if f & 16 == 0 {
                v += i16_at(d, p);
                p += 2;
            }
            xs.push(v);
        }
        let mut ys = Vec::with_capacity(np);
        v = 0;
        for &f in &flags {
            if f & 4 != 0 {
                let b = d.get(p).copied().unwrap_or(0) as i32;
                p += 1;
                v += if f & 32 != 0 { b } else { -b };
            } else if f & 32 == 0 {
                v += i16_at(d, p);
                p += 2;
            }
            ys.push(v);
        }
        let mut s = 0;
        for &e in &ends {
            let c: Vec<(f32, f32, bool)> = (s..=e.min(np.saturating_sub(1)))
                .map(|i| {
                    let (x, y) = (xs[i] as f32, ys[i] as f32);
                    (x * m[0] + y * m[2] + dx, x * m[1] + y * m[3] + dy, flags[i] & 1 != 0)
                })
                .collect();
            out.push(c);
            s = e + 1;
        }
    }
}

pub struct Glyph {
    pub w: i32,
    pub h: i32,
    pub left: i32,
    /// pixels from the baseline up to the bitmap's top row
    pub top: i32,
    pub a: Vec<u8>,
}

struct Cache {
    reg: Option<Face>,
    bold: Option<Face>,
    map: BTreeMap<u64, Glyph>,
    bytes: usize,
}

static LOCK: AtomicBool = AtomicBool::new(false);
static mut CACHE: Option<Cache> = None;

fn with_cache<R>(f: impl FnOnce(&mut Cache) -> R) -> R {
    while LOCK.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
        core::hint::spin_loop();
    }
    // SAFETY: access is serialised by LOCK.
    let c = unsafe {
        let p = &mut *core::ptr::addr_of_mut!(CACHE);
        if p.is_none() {
            *p = Some(Cache { reg: Some(Face::new(REGULAR)), bold: Some(Face::new(BOLD)), map: BTreeMap::new(), bytes: 0 });
        }
        p.as_mut().unwrap()
    };
    let r = f(c);
    LOCK.store(false, Ordering::Release);
    r
}

impl Cache {
    fn face(&self, bold: bool) -> &Face {
        if bold { self.bold.as_ref().unwrap() } else { self.reg.as_ref().unwrap() }
    }
}

/// Advance of `c` in pixels at em size `px`.
pub fn advance(c: char, px: f32, bold: bool) -> f32 {
    with_cache(|k| {
        let f = k.face(bold);
        f.advance_em(f.glyph_id(c)) * px
    })
}

/// Total advance of a string (em px).
pub fn width(s: &str, px: f32, bold: bool) -> f32 {
    with_cache(|k| {
        let f = k.face(bold);
        s.chars().map(|c| f.advance_em(f.glyph_id(c))).sum::<f32>() * px
    })
}

/// Run `f` with the cached coverage mask of `c` at em size `px` (rendered at the origin, integer placement).
pub fn with_glyph<R>(c: char, px: f32, bold: bool, f: impl FnOnce(&Glyph) -> R) -> Option<R> {
    with_cache(|k| {
        let gid = k.face(bold).glyph_id(c);
        let key = ((gid as u64) << 24) | (((px * 4.0 + 0.5) as u64 & 0xFFFFF) << 1) | bold as u64;
        if !k.map.contains_key(&key) {
            if k.bytes > 6_000_000 {
                k.map.clear();
                k.bytes = 0;
            }
            let g = raster(k.face(bold), gid, px);
            k.bytes += g.a.len() + 48;
            k.map.insert(key, g);
        }
        let g = k.map.get(&key).unwrap();
        if g.w == 0 { None } else { Some(f(g)) }
    })
}

fn raster(face: &Face, gid: usize, px: f32) -> Glyph {
    let mut cs = Vec::new();
    face.outline(gid, 0, &mut cs, 0.0, 0.0, [1.0, 0.0, 0.0, 1.0]);
    let s = px / face.upem;
    // bounds in px
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for c in &cs {
        for &(x, y, _) in c {
            x0 = x0.min(x * s);
            x1 = x1.max(x * s);
            y0 = y0.min(-y * s);
            y1 = y1.max(-y * s);
        }
    }
    if x1 < x0 {
        return Glyph { w: 0, h: 0, left: 0, top: 0, a: Vec::new() };
    }
    let bx = libm_floor(x0) - 1;
    let by = libm_floor(y0) - 1;
    let w = (libm_ceil(x1) + 1 - bx).max(1);
    let h = (libm_ceil(y1) + 1 - by).max(1);
    let stride = w as usize + 3;
    let mut acc = vec![0.0f32; stride * h as usize + 4];
    let mut segs: Vec<((f32, f32), (f32, f32))> = Vec::new();
    for c in &cs {
        flatten_contour(c, s, bx as f32, by as f32, &mut segs);
    }
    for (p0, p1) in &segs {
        line(&mut acc, stride, w, h, *p0, *p1);
    }
    let mut a = vec![0u8; (w * h) as usize];
    for y in 0..h as usize {
        let mut sum = 0.0f32;
        for x in 0..w as usize {
            sum += acc[y * stride + x];
            let v = if sum < 0.0 { -sum } else { sum };
            a[y * w as usize + x] = (v.min(1.0) * 255.0 + 0.5) as u8;
        }
    }
    Glyph { w, h, left: bx, top: -by, a }
}

fn libm_floor(v: f32) -> i32 {
    let i = v as i32;
    if (i as f32) > v { i - 1 } else { i }
}
fn libm_ceil(v: f32) -> i32 {
    let i = v as i32;
    if (i as f32) < v { i + 1 } else { i }
}

fn flatten_contour(c: &[(f32, f32, bool)], s: f32, ox: f32, oy: f32, out: &mut Vec<((f32, f32), (f32, f32))>) {
    let n = c.len();
    if n < 2 {
        return;
    }
    let pt = |i: usize| ((c[i % n].0) * s - ox, -(c[i % n].1) * s - oy);
    // start on an on-curve point (or the midpoint of two off-curve points)
    let (start, first) = match (0..n).find(|&i| c[i].2) {
        Some(i) => (pt(i), i + 1),
        None => {
            let (a, b) = (pt(0), pt(1));
            (((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), 1)
        }
    };
    let mut cur = start;
    let mut ctrl: Option<(f32, f32)> = None;
    let count = if c.iter().any(|p| p.2) { n } else { n };
    for k in 0..count {
        let i = first + k;
        let p = pt(i);
        let on = c[i % n].2;
        if on {
            match ctrl.take() {
                Some(q) => quad(cur, q, p, out),
                None => out.push((cur, p)),
            }
            cur = p;
        } else {
            if let Some(q) = ctrl {
                let m = ((q.0 + p.0) / 2.0, (q.1 + p.1) / 2.0);
                quad(cur, q, m, out);
                cur = m;
            }
            ctrl = Some(p);
        }
    }
    match ctrl {
        Some(q) => quad(cur, q, start, out),
        None => {
            if cur != start {
                out.push((cur, start));
            }
        }
    }
}

fn quad(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), out: &mut Vec<((f32, f32), (f32, f32))>) {
    let dev = (p0.0 - 2.0 * p1.0 + p2.0).abs() + (p0.1 - 2.0 * p1.1 + p2.1).abs();
    let n = ((dev * 0.75).sqrt_approx().ceil_approx() as usize).clamp(1, 16);
    let mut prev = p0;
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let u = 1.0 - t;
        let p = (u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0, u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1);
        out.push((prev, p));
        prev = p;
    }
}

trait Approx {
    fn sqrt_approx(self) -> f32;
    fn ceil_approx(self) -> f32;
}
impl Approx for f32 {
    fn sqrt_approx(self) -> f32 {
        crate::math::sqrtf(self)
    }
    fn ceil_approx(self) -> f32 {
        libm_ceil(self) as f32
    }
}

/// Signed-area accumulation (the "font-rs" scheme): exact coverage for any simple outline.
fn line(a: &mut [f32], stride: usize, w: i32, h: i32, p0: (f32, f32), p1: (f32, f32)) {
    if p0.1 == p1.1 {
        return;
    }
    let (dir, p0, p1) = if p0.1 < p1.1 { (1.0f32, p0, p1) } else { (-1.0, p1, p0) };
    let dxdy = (p1.0 - p0.0) / (p1.1 - p0.1);
    let mut x = p0.0;
    if p0.1 < 0.0 {
        x -= p0.1 * dxdy;
    }
    let ystart = if p0.1 < 0.0 { 0 } else { p0.1 as usize };
    let yend = (libm_ceil(p1.1).max(0) as usize).min(h as usize);
    let fw = w as f32;
    for y in ystart..yend {
        let ls = y * stride;
        let dy = ((y + 1) as f32).min(p1.1) - (y as f32).max(p0.1);
        let xn = x + dxdy * dy;
        let d = dy * dir;
        let (xa, xb) = if x < xn { (x, xn) } else { (xn, x) };
        let xa = xa.clamp(0.0, fw);
        let xb = xb.clamp(0.0, fw);
        let x0i = libm_floor(xa);
        let x0f = x0i as f32;
        let x1i = libm_ceil(xb);
        let xi0 = x0i as usize;
        if x1i <= x0i + 1 {
            let xmf = 0.5 * (xa + xb) - x0f;
            a[ls + xi0] += d - d * xmf;
            a[ls + xi0 + 1] += d * xmf;
        } else {
            let s = 1.0 / (xb - xa);
            let xf0 = xa - x0f;
            let a0 = 0.5 * s * (1.0 - xf0) * (1.0 - xf0);
            let xf1 = xb - x1i as f32 + 1.0;
            let am = 0.5 * s * xf1 * xf1;
            a[ls + xi0] += d * a0;
            if x1i == x0i + 2 {
                a[ls + xi0 + 1] += d * (1.0 - a0 - am);
            } else {
                let a1 = s * (1.5 - xf0);
                a[ls + xi0 + 1] += d * (a1 - a0);
                for xi in (x0i + 2)..(x1i - 1) {
                    a[ls + xi as usize] += d * s;
                }
                let a2 = a1 + (x1i - x0i - 3) as f32 * s;
                a[ls + (x1i - 1) as usize] += d * (1.0 - a2 - am);
            }
            a[ls + x1i as usize] += d * am;
        }
        x = xn;
    }
}
