//! Image decoding (written from scratch): PNG (all colour types, 1-16 bit, non-interlaced and
//! Adam7), BMP (8/24/32-bit), baseline/extended-sequential JPEG (4:4:4, 4:2:2, 4:2:0, restart
//! markers) and EXIF extraction. Progressive JPEG is reported as unsupported.
use crate::gfx::Surface;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

type R<T> = Result<T, String>;

// ----------------------------------------------------------------------------- cache
pub struct ImageCache {
    map: BTreeMap<String, Surface>,
    order: Vec<String>,
    pub loader: Option<Rc<dyn Fn(&str) -> Option<Vec<u8>>>>,
    pub failed: Vec<String>,
    pub max_pixels: usize,
    pixels: usize,
}

impl ImageCache {
    pub fn new() -> ImageCache {
        ImageCache { map: BTreeMap::new(), order: Vec::new(), loader: None, failed: Vec::new(), max_pixels: 24_000_000, pixels: 0 }
    }
    pub fn insert(&mut self, name: &str, s: Surface) {
        self.pixels += (s.w * s.h) as usize;
        if let Some(old) = self.map.insert(name.to_string(), s) {
            self.pixels -= (old.w * old.h) as usize;
        } else {
            self.order.push(name.to_string());
        }
        while self.pixels > self.max_pixels && self.order.len() > 1 {
            let k = self.order.remove(0);
            if let Some(old) = self.map.remove(&k) {
                self.pixels -= (old.w * old.h) as usize;
            }
        }
    }
    pub fn remove(&mut self, name: &str) {
        if let Some(old) = self.map.remove(name) {
            self.pixels -= (old.w * old.h) as usize;
            self.order.retain(|k| k != name);
        }
    }
    pub fn get(&mut self, name: &str) -> Option<&Surface> {
        if name.is_empty() {
            return None;
        }
        if !self.map.contains_key(name) {
            if self.failed.iter().any(|f| f == name) {
                return None;
            }
            let data = self.loader.as_ref().and_then(|l| l(name));
            match data.map(|d| decode(&d, 2048)) {
                Some(Ok(s)) => self.insert(name, s),
                _ => {
                    if self.failed.len() > 64 {
                        self.failed.remove(0);
                    }
                    self.failed.push(name.to_string());
                    return None;
                }
            }
        }
        self.map.get(name)
    }
    pub fn has(&self, name: &str) -> bool {
        self.map.contains_key(name)
    }
    pub fn clear_failed(&mut self) {
        self.failed.clear();
    }
}

/// Decode any supported format; the result is downscaled so neither side exceeds `max_side`.
pub fn decode(data: &[u8], max_side: i32) -> R<Surface> {
    let s = if data.len() > 8 && &data[0..8] == b"\x89PNG\r\n\x1a\n" {
        decode_png(data)?
    } else if data.len() > 2 && data[0] == 0xFF && data[1] == 0xD8 {
        decode_jpeg(data)?
    } else if data.len() > 2 && &data[0..2] == b"BM" {
        decode_bmp(data)?
    } else {
        return Err("unknown image format".to_string());
    };
    Ok(fit(s, max_side))
}

pub fn fit(s: Surface, max_side: i32) -> Surface {
    let m = s.w.max(s.h);
    if m <= max_side {
        return s;
    }
    let k = max_side as f32 / m as f32;
    resize(&s, ((s.w as f32 * k) as i32).max(1), ((s.h as f32 * k) as i32).max(1))
}

/// Box-filter resize.
pub fn resize(s: &Surface, nw: i32, nh: i32) -> Surface {
    let mut o = Surface::new(nw, nh);
    for y in 0..nh {
        let y0 = (y as i64 * s.h as i64 / nh as i64) as i32;
        let y1 = (((y + 1) as i64 * s.h as i64 / nh as i64) as i32).max(y0 + 1).min(s.h);
        for x in 0..nw {
            let x0 = (x as i64 * s.w as i64 / nw as i64) as i32;
            let x1 = (((x + 1) as i64 * s.w as i64 / nw as i64) as i32).max(x0 + 1).min(s.w);
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let p = s.px[(yy * s.w + xx) as usize];
                    r += (p >> 16) & 255;
                    g += (p >> 8) & 255;
                    b += p & 255;
                    n += 1;
                }
            }
            o.px[(y * nw + x) as usize] = 0xFF00_0000 | ((r / n) << 16) | ((g / n) << 8) | (b / n);
        }
    }
    o
}

pub fn rotate(s: &Surface, orientation: u16) -> Surface {
    match orientation {
        3 => {
            let mut o = Surface::new(s.w, s.h);
            for y in 0..s.h {
                for x in 0..s.w {
                    o.px[((s.h - 1 - y) * s.w + (s.w - 1 - x)) as usize] = s.px[(y * s.w + x) as usize];
                }
            }
            o
        }
        6 => {
            let mut o = Surface::new(s.h, s.w);
            for y in 0..s.h {
                for x in 0..s.w {
                    o.px[(x * s.h + (s.h - 1 - y)) as usize] = s.px[(y * s.w + x) as usize];
                }
            }
            o
        }
        8 => {
            let mut o = Surface::new(s.h, s.w);
            for y in 0..s.h {
                for x in 0..s.w {
                    o.px[((s.w - 1 - x) * s.h + y) as usize] = s.px[(y * s.w + x) as usize];
                }
            }
            o
        }
        _ => s.clone(),
    }
}

// ----------------------------------------------------------------------------- inflate
struct BitReader<'a> {
    d: &'a [u8],
    pos: usize,
    buf: u32,
    cnt: u32,
}
impl<'a> BitReader<'a> {
    fn bits(&mut self, n: u32) -> R<u32> {
        while self.cnt < n {
            if self.pos >= self.d.len() {
                return Err("inflate: out of data".into());
            }
            self.buf |= (self.d[self.pos] as u32) << self.cnt;
            self.pos += 1;
            self.cnt += 8;
        }
        let v = if n == 0 { 0 } else { self.buf & ((1u32 << n) - 1) };
        self.buf = if n >= 32 { 0 } else { self.buf >> n };
        self.cnt -= n;
        Ok(v)
    }
}

struct Huff {
    count: [u16; 16],
    symbol: Vec<u16>,
}
impl Huff {
    fn new(lengths: &[u8]) -> Huff {
        let mut count = [0u16; 16];
        for &l in lengths {
            count[l as usize] += 1;
        }
        count[0] = 0;
        let mut offs = [0u16; 16];
        for i in 1..16 {
            offs[i] = offs[i - 1] + count[i - 1];
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbol[offs[l as usize] as usize] = s as u16;
                offs[l as usize] += 1;
            }
        }
        Huff { count, symbol }
    }
    fn decode(&self, br: &mut BitReader) -> R<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= br.bits(1)? as i32;
            let c = self.count[len] as i32;
            if code - c < first {
                return Ok(self.symbol[(index + (code - first)) as usize]);
            }
            index += c;
            first += c;
            first <<= 1;
            code <<= 1;
        }
        Err("inflate: bad code".into())
    }
}

const LBASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEXT: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DBASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DEXT: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

pub fn zlib_inflate(data: &[u8]) -> R<Vec<u8>> {
    if data.len() < 2 {
        return Err("zlib: short".into());
    }
    inflate_raw(&data[2..])
}

pub fn inflate_raw(data: &[u8]) -> R<Vec<u8>> {
    let mut br = BitReader { d: data, pos: 0, buf: 0, cnt: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = br.bits(1)?;
        let ty = br.bits(2)?;
        match ty {
            0 => {
                br.buf = 0;
                br.cnt = 0;
                if br.pos + 4 > data.len() {
                    return Err("inflate: stored header".into());
                }
                let len = data[br.pos] as usize | (data[br.pos + 1] as usize) << 8;
                br.pos += 4;
                if br.pos + len > data.len() {
                    return Err("inflate: stored data".into());
                }
                out.extend_from_slice(&data[br.pos..br.pos + len]);
                br.pos += len;
            }
            1 | 2 => {
                let (lit, dist) = if ty == 1 {
                    let mut l = [0u8; 288];
                    for i in 0..144 {
                        l[i] = 8;
                    }
                    for i in 144..256 {
                        l[i] = 9;
                    }
                    for i in 256..280 {
                        l[i] = 7;
                    }
                    for i in 280..288 {
                        l[i] = 8;
                    }
                    (Huff::new(&l), Huff::new(&[5u8; 30]))
                } else {
                    let hlit = br.bits(5)? as usize + 257;
                    let hdist = br.bits(5)? as usize + 1;
                    let hclen = br.bits(4)? as usize + 4;
                    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                    let mut cl = [0u8; 19];
                    for i in 0..hclen {
                        cl[ORDER[i]] = br.bits(3)? as u8;
                    }
                    let clh = Huff::new(&cl);
                    let mut lens = vec![0u8; hlit + hdist];
                    let mut i = 0;
                    while i < hlit + hdist {
                        let sym = clh.decode(&mut br)?;
                        match sym {
                            0..=15 => {
                                lens[i] = sym as u8;
                                i += 1;
                            }
                            16 => {
                                if i == 0 {
                                    return Err("inflate: bad repeat".into());
                                }
                                let p = lens[i - 1];
                                let r = 3 + br.bits(2)? as usize;
                                for _ in 0..r {
                                    if i < lens.len() {
                                        lens[i] = p;
                                        i += 1;
                                    }
                                }
                            }
                            17 => i += 3 + br.bits(3)? as usize,
                            _ => i += 11 + br.bits(7)? as usize,
                        }
                    }
                    if i > hlit + hdist {
                        return Err("inflate: length overrun".into());
                    }
                    (Huff::new(&lens[..hlit]), Huff::new(&lens[hlit..]))
                };
                loop {
                    let sym = lit.decode(&mut br)? as usize;
                    if sym < 256 {
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let s = sym - 257;
                        if s >= 29 {
                            return Err("inflate: bad length".into());
                        }
                        let len = LBASE[s] as usize + br.bits(LEXT[s] as u32)? as usize;
                        let ds = dist.decode(&mut br)? as usize;
                        if ds >= 30 {
                            return Err("inflate: bad dist".into());
                        }
                        let d = DBASE[ds] as usize + br.bits(DEXT[ds] as u32)? as usize;
                        if d > out.len() {
                            return Err("inflate: dist too far".into());
                        }
                        let start = out.len() - d;
                        for k in 0..len {
                            let b = out[start + k];
                            out.push(b);
                        }
                    }
                    if out.len() > 400_000_000 {
                        return Err("inflate: too large".into());
                    }
                }
            }
            _ => return Err("inflate: bad block".into()),
        }
        if last == 1 {
            break;
        }
    }
    Ok(out)
}

/// zlib stream using stored blocks only (used by the PNG encoder / tests).
pub fn zlib_store(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut chunks = data.chunks(65535).peekable();
    if data.is_empty() {
        out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(c) = chunks.next() {
        out.push(if chunks.peek().is_none() { 1 } else { 0 });
        out.extend_from_slice(&(c.len() as u16).to_le_bytes());
        out.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
        out.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

// ----------------------------------------------------------------------------- PNG
fn be32(d: &[u8], p: usize) -> u32 {
    u32::from_be_bytes([d[p], d[p + 1], d[p + 2], d[p + 3]])
}

pub fn decode_png(d: &[u8]) -> R<Surface> {
    let mut pos = 8;
    let (mut w, mut h, mut depth, mut ctype, mut interlace) = (0usize, 0usize, 0u8, 0u8, 0u8);
    let mut idat = Vec::new();
    let mut plte: Vec<u8> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    while pos + 8 <= d.len() {
        let len = be32(d, pos) as usize;
        let ty = &d[pos + 4..pos + 8];
        let body_end = pos + 8 + len;
        if body_end + 4 > d.len() {
            return Err("png: truncated chunk".into());
        }
        let body = &d[pos + 8..body_end];
        match ty {
            b"IHDR" => {
                if body.len() < 13 {
                    return Err("png: bad IHDR".into());
                }
                w = be32(body, 0) as usize;
                h = be32(body, 4) as usize;
                depth = body[8];
                ctype = body[9];
                interlace = body[12];
            }
            b"PLTE" => plte = body.to_vec(),
            b"tRNS" => trns = body.to_vec(),
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        pos = body_end + 4;
    }
    if w == 0 || h == 0 || w * h > 64_000_000 {
        return Err("png: bad size".into());
    }
    let channels = match ctype {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return Err("png: bad colour type".into()),
    };
    let raw = zlib_inflate(&idat)?;
    let bpp_bits = channels * depth as usize;
    let bpp = (bpp_bits + 7) / 8;
    let mut out = Surface::new(w as i32, h as i32);
    let passes: Vec<(usize, usize, usize, usize)> = if interlace == 1 {
        vec![(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)]
    } else {
        vec![(0, 0, 1, 1)]
    };
    let mut off = 0usize;
    for (x0, y0, dx, dy) in passes {
        if x0 >= w || y0 >= h {
            continue;
        }
        let pw = (w - x0 + dx - 1) / dx;
        let ph = (h - y0 + dy - 1) / dy;
        let stride = (pw * bpp_bits + 7) / 8;
        let mut prev = vec![0u8; stride];
        let mut cur = vec![0u8; stride];
        for py in 0..ph {
            if off + 1 + stride > raw.len() {
                return Err("png: short data".into());
            }
            let f = raw[off];
            cur.copy_from_slice(&raw[off + 1..off + 1 + stride]);
            off += 1 + stride;
            for i in 0..stride {
                let a = if i >= bpp { cur[i - bpp] as i32 } else { 0 };
                let b = prev[i] as i32;
                let c = if i >= bpp { prev[i - bpp] as i32 } else { 0 };
                let add = match f {
                    0 => 0,
                    1 => a,
                    2 => b,
                    3 => (a + b) / 2,
                    4 => {
                        let p = a + b - c;
                        let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                        if pa <= pb && pa <= pc {
                            a
                        } else if pb <= pc {
                            b
                        } else {
                            c
                        }
                    }
                    _ => return Err("png: bad filter".into()),
                };
                cur[i] = cur[i].wrapping_add(add as u8);
            }
            for px in 0..pw {
                let sample = |ch: usize| -> u32 {
                    match depth {
                        8 => cur[px * channels + ch] as u32,
                        16 => cur[(px * channels + ch) * 2] as u32,
                        _ => {
                            let bit = (px * channels + ch) * depth as usize;
                            let byte = cur[bit / 8];
                            let sh = 8 - depth as usize - (bit % 8);
                            ((byte >> sh) & ((1 << depth) - 1)) as u32
                        }
                    }
                };
                let scale = |v: u32| -> u32 {
                    match depth {
                        1 => v * 255,
                        2 => v * 85,
                        4 => v * 17,
                        _ => v,
                    }
                };
                let (r, g, b, a);
                match ctype {
                    0 => {
                        let v = scale(sample(0));
                        r = v;
                        g = v;
                        b = v;
                        a = 255;
                    }
                    2 => {
                        r = sample(0);
                        g = sample(1);
                        b = sample(2);
                        a = 255;
                    }
                    3 => {
                        let i = sample(0) as usize;
                        if i * 3 + 2 >= plte.len() {
                            return Err("png: bad palette index".into());
                        }
                        r = plte[i * 3] as u32;
                        g = plte[i * 3 + 1] as u32;
                        b = plte[i * 3 + 2] as u32;
                        a = *trns.get(i).unwrap_or(&255) as u32;
                    }
                    4 => {
                        let v = scale(sample(0));
                        r = v;
                        g = v;
                        b = v;
                        a = sample(1);
                    }
                    _ => {
                        r = sample(0);
                        g = sample(1);
                        b = sample(2);
                        a = sample(3);
                    }
                }
                // composite over mid-grey checker-free backdrop (black) — gallery draws on dark cards
                let (r, g, b) = if a < 255 { ((r * a) / 255, (g * a) / 255, (b * a) / 255) } else { (r, g, b) };
                let x = x0 + px * dx;
                let y = y0 + py * dy;
                out.px[y * w + x] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
            }
            core::mem::swap(&mut prev, &mut cur);
        }
    }
    Ok(out)
}

/// PNG encoder (RGB, stored deflate): used for screenshots and by romtool/tests.
pub fn encode_png(s: &Surface) -> Vec<u8> {
    let mut raw = Vec::with_capacity((s.w * s.h * 3 + s.h) as usize);
    for y in 0..s.h {
        raw.push(0);
        for x in 0..s.w {
            let p = s.px[(y * s.w + x) as usize];
            raw.push((p >> 16) as u8);
            raw.push((p >> 8) as u8);
            raw.push(p as u8);
        }
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |ty: &[u8], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut crc_in = ty.to_vec();
        crc_in.extend_from_slice(body);
        out.extend_from_slice(&crc_in);
        out.extend_from_slice(&crate::fs::crc32(&crc_in).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(s.w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(s.h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &zlib_store(&raw));
    chunk(b"IEND", &[]);
    out
}

// ----------------------------------------------------------------------------- BMP
pub fn decode_bmp(d: &[u8]) -> R<Surface> {
    if d.len() < 54 {
        return Err("bmp: short".into());
    }
    let le32 = |p: usize| u32::from_le_bytes([d[p], d[p + 1], d[p + 2], d[p + 3]]);
    let off = le32(10) as usize;
    let w = le32(18) as i32;
    let hraw = le32(22) as i32;
    let bpp = u16::from_le_bytes([d[28], d[29]]) as usize;
    let comp = le32(30);
    if comp != 0 && comp != 3 {
        return Err("bmp: compressed not supported".into());
    }
    let (h, top_down) = if hraw < 0 { (-hraw, true) } else { (hraw, false) };
    if w <= 0 || h <= 0 || w as i64 * h as i64 > 64_000_000 {
        return Err("bmp: bad size".into());
    }
    let hdr = le32(14) as usize;
    let pal_off = 14 + hdr;
    let stride = ((w as usize * bpp + 31) / 32) * 4;
    if off + stride * h as usize > d.len() {
        return Err("bmp: truncated".into());
    }
    let mut out = Surface::new(w, h);
    for y in 0..h as usize {
        let sy = if top_down { y } else { h as usize - 1 - y };
        let row = &d[off + sy * stride..off + (sy + 1) * stride];
        for x in 0..w as usize {
            let (r, g, b) = match bpp {
                24 => (row[x * 3 + 2], row[x * 3 + 1], row[x * 3]),
                32 => (row[x * 4 + 2], row[x * 4 + 1], row[x * 4]),
                8 => {
                    let i = pal_off + row[x] as usize * 4;
                    if i + 2 >= d.len() {
                        return Err("bmp: palette".into());
                    }
                    (d[i + 2], d[i + 1], d[i])
                }
                _ => return Err(format!("bmp: {} bpp not supported", bpp)),
            };
            out.px[y * w as usize + x] = 0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
        }
    }
    Ok(out)
}

// ----------------------------------------------------------------------------- JPEG
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23,
    30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

#[derive(Clone)]
struct JHuff {
    mincode: [i32; 17],
    maxcode: [i32; 18],
    valptr: [i32; 17],
    vals: Vec<u8>,
}
impl JHuff {
    fn new(counts: &[u8], vals: &[u8]) -> JHuff {
        let mut h = JHuff { mincode: [0; 17], maxcode: [-1; 18], valptr: [0; 17], vals: vals.to_vec() };
        let mut code = 0i32;
        let mut k = 0i32;
        for l in 1..=16 {
            h.valptr[l] = k;
            h.mincode[l] = code;
            code += counts[l - 1] as i32;
            k += counts[l - 1] as i32;
            h.maxcode[l] = if counts[l - 1] > 0 { code - 1 } else { -1 };
            code <<= 1;
        }
        h
    }
}

struct JBits<'a> {
    d: &'a [u8],
    pos: usize,
    buf: u32,
    cnt: u32,
}
impl<'a> JBits<'a> {
    fn fill(&mut self) {
        while self.cnt <= 24 {
            let mut b = 0u8;
            if self.pos < self.d.len() {
                b = self.d[self.pos];
                if b == 0xFF {
                    let n = *self.d.get(self.pos + 1).unwrap_or(&0);
                    if n == 0 {
                        self.pos += 2;
                    } else {
                        b = 0; // marker: feed zeros, don't advance
                    }
                } else {
                    self.pos += 1;
                }
            }
            self.buf |= (b as u32) << (24 - self.cnt);
            self.cnt += 8;
        }
    }
    fn bit(&mut self) -> u32 {
        if self.cnt == 0 {
            self.fill();
        }
        let v = self.buf >> 31;
        self.buf <<= 1;
        self.cnt -= 1;
        v
    }
    fn bits(&mut self, n: u32) -> i32 {
        if n == 0 {
            return 0;
        }
        if self.cnt < n {
            self.fill();
        }
        let v = self.buf >> (32 - n);
        self.buf <<= n;
        self.cnt -= n;
        v as i32
    }
    fn decode(&mut self, h: &JHuff) -> R<u8> {
        let mut code = 0i32;
        for l in 1..=16 {
            code = (code << 1) | self.bit() as i32;
            if h.maxcode[l] >= 0 && code <= h.maxcode[l] && code >= h.mincode[l] {
                let idx = (h.valptr[l] + code - h.mincode[l]) as usize;
                return h.vals.get(idx).copied().ok_or_else(|| "jpeg: bad huffman".to_string());
            }
        }
        Err("jpeg: bad huffman code".into())
    }
    fn align(&mut self) {
        self.cnt = 0;
        self.buf = 0;
    }
}

fn extend(v: i32, t: u32) -> i32 {
    if t == 0 {
        0
    } else if v < (1 << (t - 1)) {
        v - (1 << t) + 1
    } else {
        v
    }
}

#[derive(Clone)]
struct JComp {
    id: u8,
    h: usize,
    v: usize,
    tq: usize,
    td: usize,
    ta: usize,
    plane: Vec<u8>,
    pw: usize,
    ph: usize,
}

fn idct_tables() -> [[f32; 8]; 8] {
    use crate::math::*;
    let mut t = [[0f32; 8]; 8];
    for x in 0..8 {
        for u in 0..8 {
            let cu = if u == 0 { 0.353_553_4 } else { 0.5 };
            t[x][u] = cu * cosf((2 * x + 1) as f32 * u as f32 * PI / 16.0);
        }
    }
    t
}

pub fn decode_jpeg(d: &[u8]) -> R<Surface> {
    let mut qt = [[0u16; 64]; 4];
    let mut dc: [Option<JHuff>; 4] = [None, None, None, None];
    let mut ac: [Option<JHuff>; 4] = [None, None, None, None];
    let mut comps: Vec<JComp> = Vec::new();
    let (mut w, mut h) = (0usize, 0usize);
    let mut restart = 0usize;
    let mut pos = 2;
    let mut orientation = 1u16;
    let mut mcu_cols = 0;
    let mut mcu_rows = 0;
    let (mut hmax, mut vmax) = (1, 1);
    let mut decoded = false;
    let idct = idct_tables();
    while pos + 4 <= d.len() && !decoded {
        if d[pos] != 0xFF {
            pos += 1;
            continue;
        }
        let m = d[pos + 1];
        if m == 0xFF || m == 0x00 || (0xD0..=0xD7).contains(&m) || m == 0x01 {
            pos += if m == 0xFF { 1 } else { 2 };
            continue;
        }
        if m == 0xD8 {
            pos += 2;
            continue;
        }
        if m == 0xD9 {
            break;
        }
        let len = ((d[pos + 2] as usize) << 8) | d[pos + 3] as usize;
        if pos + 2 + len > d.len() {
            return Err("jpeg: truncated segment".into());
        }
        let seg = &d[pos + 4..pos + 2 + len];
        match m {
            0xE1 => {
                if let Some(ex) = parse_exif(d, pos + 4, pos + 2 + len) {
                    orientation = ex.orientation;
                }
            }
            0xDB => {
                let mut p = 0;
                while p < seg.len() {
                    let pq = seg[p] >> 4;
                    let tq = (seg[p] & 15) as usize;
                    p += 1;
                    if tq > 3 {
                        return Err("jpeg: bad DQT".into());
                    }
                    for i in 0..64 {
                        if pq == 0 {
                            qt[tq][ZIGZAG[i]] = *seg.get(p).ok_or("jpeg: DQT short")? as u16;
                            p += 1;
                        } else {
                            qt[tq][ZIGZAG[i]] = ((*seg.get(p).ok_or("jpeg: DQT short")? as u16) << 8) | *seg.get(p + 1).ok_or("jpeg: DQT short")? as u16;
                            p += 2;
                        }
                    }
                }
            }
            0xC0 | 0xC1 => {
                if seg.len() < 6 {
                    return Err("jpeg: bad SOF".into());
                }
                if seg[0] != 8 {
                    return Err("jpeg: only 8-bit supported".into());
                }
                h = ((seg[1] as usize) << 8) | seg[2] as usize;
                w = ((seg[3] as usize) << 8) | seg[4] as usize;
                let n = seg[5] as usize;
                if w == 0 || h == 0 || w * h > 40_000_000 || (n != 1 && n != 3) || seg.len() < 6 + n * 3 {
                    return Err("jpeg: unsupported geometry".into());
                }
                comps.clear();
                for i in 0..n {
                    let b = &seg[6 + i * 3..9 + i * 3];
                    let (hs, vs) = ((b[1] >> 4) as usize, (b[1] & 15) as usize);
                    if hs == 0 || vs == 0 || hs > 4 || vs > 4 || b[2] > 3 {
                        return Err("jpeg: bad sampling".into());
                    }
                    comps.push(JComp { id: b[0], h: hs, v: vs, tq: b[2] as usize, td: 0, ta: 0, plane: Vec::new(), pw: 0, ph: 0 });
                }
                hmax = comps.iter().map(|c| c.h).max().unwrap();
                vmax = comps.iter().map(|c| c.v).max().unwrap();
                mcu_cols = (w + 8 * hmax - 1) / (8 * hmax);
                mcu_rows = (h + 8 * vmax - 1) / (8 * vmax);
                for c in comps.iter_mut() {
                    c.pw = mcu_cols * c.h * 8;
                    c.ph = mcu_rows * c.v * 8;
                    c.plane = vec![0u8; c.pw * c.ph];
                }
            }
            0xC2 => return Err("jpeg: progressive JPEG not supported".into()),
            0xC3 | 0xC5..=0xCF => {
                if m != 0xC4 && m != 0xC8 && m != 0xCC {
                    return Err("jpeg: unsupported coding process".into());
                }
            }
            0xC4 => {
                let mut p = 0;
                while p + 17 <= seg.len() {
                    let tc = seg[p] >> 4;
                    let th = (seg[p] & 15) as usize;
                    let counts = &seg[p + 1..p + 17];
                    let total: usize = counts.iter().map(|&c| c as usize).sum();
                    if th > 3 || p + 17 + total > seg.len() {
                        return Err("jpeg: bad DHT".into());
                    }
                    let hf = JHuff::new(counts, &seg[p + 17..p + 17 + total]);
                    if tc == 0 {
                        dc[th] = Some(hf);
                    } else {
                        ac[th] = Some(hf);
                    }
                    p += 17 + total;
                }
            }
            0xDD => {
                if seg.len() >= 2 {
                    restart = ((seg[0] as usize) << 8) | seg[1] as usize;
                }
            }
            0xDA => {
                if comps.is_empty() {
                    return Err("jpeg: SOS before SOF".into());
                }
                let ns = seg[0] as usize;
                if ns != comps.len() || seg.len() < 1 + ns * 2 {
                    return Err("jpeg: non-interleaved scans not supported".into());
                }
                for i in 0..ns {
                    let cid = seg[1 + i * 2];
                    let t = seg[2 + i * 2];
                    if let Some(c) = comps.iter_mut().find(|c| c.id == cid) {
                        c.td = (t >> 4) as usize & 3;
                        c.ta = (t & 15) as usize & 3;
                    }
                }
                let mut br = JBits { d, pos: pos + 2 + len, buf: 0, cnt: 0 };
                let mut pred = vec![0i32; comps.len()];
                let mut mcu_count = 0usize;
                let mut blk = [0i32; 64];
                let mut tmp = [0f32; 64];
                for my in 0..mcu_rows {
                    for mx in 0..mcu_cols {
                        if restart > 0 && mcu_count > 0 && mcu_count % restart == 0 {
                            br.align();
                            // skip to after RSTn marker
                            while br.pos + 1 < d.len() {
                                if d[br.pos] == 0xFF && (0xD0..=0xD7).contains(&d[br.pos + 1]) {
                                    br.pos += 2;
                                    break;
                                }
                                br.pos += 1;
                            }
                            for p in pred.iter_mut() {
                                *p = 0;
                            }
                        }
                        mcu_count += 1;
                        for (ci, c) in comps.iter_mut().enumerate() {
                            let dct = dc[c.td].as_ref().ok_or("jpeg: missing DC table")?;
                            let act = ac[c.ta].as_ref().ok_or("jpeg: missing AC table")?;
                            for by in 0..c.v {
                                for bx in 0..c.h {
                                    for v in blk.iter_mut() {
                                        *v = 0;
                                    }
                                    let t = br.decode(dct)? as u32;
                                    let diff = extend(br.bits(t), t);
                                    pred[ci] += diff;
                                    blk[0] = pred[ci] * qt[c.tq][0] as i32;
                                    let mut k = 1;
                                    while k < 64 {
                                        let rs = br.decode(act)?;
                                        let (r, s) = ((rs >> 4) as usize, (rs & 15) as u32);
                                        if s == 0 {
                                            if r == 15 {
                                                k += 16;
                                                continue;
                                            }
                                            break;
                                        }
                                        k += r;
                                        if k > 63 {
                                            return Err("jpeg: bad AC run".into());
                                        }
                                        let val = extend(br.bits(s), s);
                                        blk[ZIGZAG[k]] = val * qt[c.tq][ZIGZAG[k]] as i32;
                                        k += 1;
                                    }
                                    // IDCT: rows then columns
                                    for y in 0..8 {
                                        for x in 0..8 {
                                            let mut s = 0f32;
                                            for u in 0..8 {
                                                s += idct[x][u] * blk[y * 8 + u] as f32;
                                            }
                                            tmp[y * 8 + x] = s;
                                        }
                                    }
                                    let ox = (mx * c.h + bx) * 8;
                                    let oy = (my * c.v + by) * 8;
                                    for x in 0..8 {
                                        for y in 0..8 {
                                            let mut s = 0f32;
                                            for v in 0..8 {
                                                s += idct[y][v] * tmp[v * 8 + x];
                                            }
                                            let val = (s + 128.5) as i32;
                                            c.plane[(oy + y) * c.pw + ox + x] = val.clamp(0, 255) as u8;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                decoded = true;
            }
            _ => {}
        }
        pos += 2 + len;
    }
    if !decoded || comps.is_empty() {
        return Err("jpeg: no image data".into());
    }
    let mut out = Surface::new(w as i32, h as i32);
    for y in 0..h {
        for x in 0..w {
            let s = |c: &JComp| -> i32 {
                let sx = x * c.h / hmax;
                let sy = y * c.v / vmax;
                c.plane[sy * c.pw + sx] as i32
            };
            let (r, g, b) = if comps.len() == 1 {
                let v = s(&comps[0]);
                (v, v, v)
            } else {
                let yy = s(&comps[0]) as f32;
                let cb = s(&comps[1]) as f32 - 128.0;
                let cr = s(&comps[2]) as f32 - 128.0;
                ((yy + 1.402 * cr) as i32, (yy - 0.344_136 * cb - 0.714_136 * cr) as i32, (yy + 1.772 * cb) as i32)
            };
            out.px[y * w + x] = 0xFF00_0000 | ((r.clamp(0, 255) as u32) << 16) | ((g.clamp(0, 255) as u32) << 8) | b.clamp(0, 255) as u32;
        }
    }
    Ok(rotate(&out, orientation))
}

// ----------------------------------------------------------------------------- EXIF
#[derive(Default, Clone, Debug)]
pub struct Exif {
    pub make: String,
    pub model: String,
    pub datetime: String,
    pub exposure: String,
    pub fnumber: String,
    pub iso: u32,
    pub focal: String,
    pub orientation: u16,
    pub width: u32,
    pub height: u32,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

/// Parse EXIF from a JPEG file (looks for the APP1 "Exif" segment).
pub fn exif_from_jpeg(d: &[u8]) -> Option<Exif> {
    if d.len() < 4 || d[0] != 0xFF || d[1] != 0xD8 {
        return None;
    }
    let mut pos = 2;
    while pos + 4 <= d.len() {
        if d[pos] != 0xFF {
            return None;
        }
        let m = d[pos + 1];
        if m == 0xDA || m == 0xD9 {
            return None;
        }
        let len = ((d[pos + 2] as usize) << 8) | d[pos + 3] as usize;
        if m == 0xE1 {
            if let Some(e) = parse_exif(d, pos + 4, (pos + 2 + len).min(d.len())) {
                return Some(e);
            }
        }
        pos += 2 + len;
    }
    None
}

pub fn jpeg_dimensions(d: &[u8]) -> Option<(u32, u32)> {
    let mut pos = 2;
    while pos + 9 <= d.len() {
        if d[pos] != 0xFF {
            return None;
        }
        let m = d[pos + 1];
        let len = ((d[pos + 2] as usize) << 8) | d[pos + 3] as usize;
        if (0xC0..=0xC2).contains(&m) {
            let h = ((d[pos + 5] as u32) << 8) | d[pos + 6] as u32;
            let w = ((d[pos + 7] as u32) << 8) | d[pos + 8] as u32;
            return Some((w, h));
        }
        pos += 2 + len;
    }
    None
}

fn parse_exif(d: &[u8], start: usize, end: usize) -> Option<Exif> {
    if end > d.len() || start + 14 > end || &d[start..start + 6] != b"Exif\0\0" {
        return None;
    }
    let t = &d[start + 6..end];
    let le = match &t[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16r = |p: usize| -> Option<u16> {
        let b = t.get(p..p + 2)?;
        Some(if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    };
    let u32r = |p: usize| -> Option<u32> {
        let b = t.get(p..p + 4)?;
        Some(if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) })
    };
    let mut ex = Exif { orientation: 1, ..Default::default() };
    let ifd0 = u32r(4)? as usize;
    let mut exif_ptr = 0usize;
    let mut gps_ptr = 0usize;
    let mut lat_ref = b'N';
    let mut lon_ref = b'E';
    let mut lat: Option<f64> = None;
    let mut lon: Option<f64> = None;
    // generic IFD walker
    let mut walk = |ifd: usize, which: u8, ex: &mut Exif, exif_ptr: &mut usize, gps_ptr: &mut usize| -> Option<()> {
        let n = u16r(ifd)? as usize;
        for i in 0..n.min(200) {
            let e = ifd + 2 + i * 12;
            let tag = u16r(e)?;
            let ty = u16r(e + 2)?;
            let cnt = u32r(e + 4)? as usize;
            let unit = match ty {
                1 | 2 | 7 => 1,
                3 => 2,
                4 | 9 => 4,
                5 | 10 => 8,
                _ => 1,
            };
            let total = unit * cnt;
            let vp = if total <= 4 { e + 8 } else { u32r(e + 8)? as usize };
            let ascii = || -> String {
                t.get(vp..vp + total).map(|b| String::from_utf8_lossy(b).trim_end_matches('\0').trim().to_string()).unwrap_or_default()
            };
            let rat = |k: usize| -> Option<f64> {
                let nn = u32r(vp + k * 8)? as f64;
                let dd = u32r(vp + k * 8 + 4)? as f64;
                if dd == 0.0 {
                    None
                } else {
                    Some(nn / dd)
                }
            };
            let short = || -> u32 {
                if ty == 3 {
                    u16r(e + 8).unwrap_or(0) as u32
                } else {
                    u32r(e + 8).unwrap_or(0)
                }
            };
            match (which, tag) {
                (0, 0x010F) => ex.make = ascii(),
                (0, 0x0110) => ex.model = ascii(),
                (0, 0x0112) => ex.orientation = short() as u16,
                (0, 0x0132) => ex.datetime = ascii(),
                (0, 0x8769) => *exif_ptr = u32r(e + 8)? as usize,
                (0, 0x8825) => *gps_ptr = u32r(e + 8)? as usize,
                (1, 0x829A) => {
                    if let (Some(nn), Some(dd)) = (u32r(vp), u32r(vp + 4)) {
                        ex.exposure = if nn == 1 || dd == 0 { format!("{}/{}", nn, dd) } else { format!("1/{}", (dd as f64 / nn as f64 + 0.5) as u32) };
                    }
                }
                (1, 0x829D) => {
                    if let Some(f) = rat(0) {
                        ex.fnumber = format!("f/{:.1}", f);
                    }
                }
                (1, 0x8827) => ex.iso = short(),
                (1, 0x9003) => ex.datetime = ascii(),
                (1, 0x920A) => {
                    if let Some(f) = rat(0) {
                        ex.focal = format!("{:.0} mm", f);
                    }
                }
                (1, 0xA002) => ex.width = short(),
                (1, 0xA003) => ex.height = short(),
                (2, 0x0001) => lat_ref = t.get(e + 8).copied().unwrap_or(b'N'),
                (2, 0x0003) => lon_ref = t.get(e + 8).copied().unwrap_or(b'E'),
                (2, 0x0002) | (2, 0x0004) => {
                    if let (Some(a), Some(b), Some(c)) = (rat(0), rat(1), rat(2)) {
                        let v = a + b / 60.0 + c / 3600.0;
                        if tag == 2 {
                            lat = Some(v);
                        } else {
                            lon = Some(v);
                        }
                    }
                }
                _ => {}
            }
        }
        Some(())
    };
    walk(ifd0, 0, &mut ex, &mut exif_ptr, &mut gps_ptr)?;
    if exif_ptr != 0 {
        walk(exif_ptr, 1, &mut ex, &mut exif_ptr, &mut gps_ptr);
    }
    if gps_ptr != 0 {
        walk(gps_ptr, 2, &mut ex, &mut exif_ptr, &mut gps_ptr);
        ex.lat = lat.map(|v| if lat_ref == b'S' { -v } else { v });
        ex.lon = lon.map(|v| if lon_ref == b'W' { -v } else { v });
    }
    Some(ex)
}
