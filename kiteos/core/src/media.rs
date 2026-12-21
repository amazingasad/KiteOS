//! Audio subsystem + media containers.
//!   * Wav decoding (PCM 8/16/24/32-bit, mono/stereo, any rate) resampled to 48 kHz stereo i16.
//!   * Mixer with per-voice volume, loop, pause, seek — fed to Hal::audio_write by the system.
//!   * Tone/noise synth for system sounds.
//!   * KMV1: KiteOS video container (RGB565 frames, XOR-delta + zero-run coding, embedded WAV).
use crate::gfx::Surface;
use crate::math::*;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

pub const RATE: u32 = 48_000;

pub struct Pcm {
    /// Interleaved stereo @ 48 kHz.
    pub data: Vec<i16>,
}
impl Pcm {
    pub fn frames(&self) -> usize {
        self.data.len() / 2
    }
    pub fn duration_ms(&self) -> u64 {
        self.frames() as u64 * 1000 / RATE as u64
    }
}

pub struct WavInfo {
    pub channels: u16,
    pub rate: u32,
    pub bits: u16,
}

pub fn wav_info(d: &[u8]) -> Option<WavInfo> {
    if d.len() < 44 || &d[0..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return None;
    }
    let mut p = 12;
    while p + 8 <= d.len() {
        let id = &d[p..p + 4];
        let sz = u32::from_le_bytes([d[p + 4], d[p + 5], d[p + 6], d[p + 7]]) as usize;
        if id == b"fmt " && p + 8 + 16 <= d.len() {
            let b = &d[p + 8..];
            return Some(WavInfo { channels: u16::from_le_bytes([b[2], b[3]]), rate: u32::from_le_bytes([b[4], b[5], b[6], b[7]]), bits: u16::from_le_bytes([b[14], b[15]]) });
        }
        p += 8 + sz + (sz & 1);
    }
    None
}

pub fn decode_wav(d: &[u8]) -> Result<Pcm, String> {
    let info = wav_info(d).ok_or("not a WAV file")?;
    if info.channels == 0 || info.channels > 2 || info.rate == 0 {
        return Err("unsupported WAV channel layout".to_string());
    }
    let mut p = 12;
    let mut fmt_tag = 1u16;
    let mut data: Option<&[u8]> = None;
    while p + 8 <= d.len() {
        let id = &d[p..p + 4];
        let sz = u32::from_le_bytes([d[p + 4], d[p + 5], d[p + 6], d[p + 7]]) as usize;
        let end = (p + 8 + sz).min(d.len());
        if id == b"fmt " {
            fmt_tag = u16::from_le_bytes([d[p + 8], d[p + 9]]);
        } else if id == b"data" {
            data = Some(&d[p + 8..end]);
            break;
        }
        p += 8 + sz + (sz & 1);
    }
    if fmt_tag != 1 && fmt_tag != 0xFFFE {
        return Err("only PCM WAV is supported".to_string());
    }
    let data = data.ok_or("WAV has no data chunk")?;
    let bps = (info.bits / 8) as usize;
    if !(1..=4).contains(&bps) {
        return Err("unsupported WAV bit depth".to_string());
    }
    let ch = info.channels as usize;
    let frames = data.len() / (bps * ch);
    let sample = |i: usize, c: usize| -> f32 {
        let o = (i * ch + c) * bps;
        match bps {
            1 => (data[o] as f32 - 128.0) / 128.0,
            2 => i16::from_le_bytes([data[o], data[o + 1]]) as f32 / 32768.0,
            3 => (((data[o] as i32) << 8 | (data[o + 1] as i32) << 16 | (data[o + 2] as i32) << 24) >> 8) as f32 / 8388608.0,
            _ => i32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as f32 / 2147483648.0,
        }
    };
    let out_frames = (frames as u64 * RATE as u64 / info.rate as u64) as usize;
    let mut out = Vec::with_capacity(out_frames * 2);
    for i in 0..out_frames {
        let pos = i as f64 * info.rate as f64 / RATE as f64;
        let i0 = pos as usize;
        let i1 = (i0 + 1).min(frames.saturating_sub(1));
        let f = (pos - i0 as f64) as f32;
        if i0 >= frames {
            break;
        }
        let l = lerp(sample(i0, 0), sample(i1, 0), f);
        let r = if ch == 2 { lerp(sample(i0, 1), sample(i1, 1), f) } else { l };
        out.push((clampf(l, -1.0, 1.0) * 32767.0) as i16);
        out.push((clampf(r, -1.0, 1.0) * 32767.0) as i16);
    }
    Ok(Pcm { data: out })
}

pub fn encode_wav(samples: &[i16], channels: u16, rate: u32) -> Vec<u8> {
    let mut o = Vec::with_capacity(44 + samples.len() * 2);
    let dl = (samples.len() * 2) as u32;
    o.extend_from_slice(b"RIFF");
    o.extend_from_slice(&(36 + dl).to_le_bytes());
    o.extend_from_slice(b"WAVEfmt ");
    o.extend_from_slice(&16u32.to_le_bytes());
    o.extend_from_slice(&1u16.to_le_bytes());
    o.extend_from_slice(&channels.to_le_bytes());
    o.extend_from_slice(&rate.to_le_bytes());
    o.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
    o.extend_from_slice(&(channels * 2).to_le_bytes());
    o.extend_from_slice(&16u16.to_le_bytes());
    o.extend_from_slice(b"data");
    o.extend_from_slice(&dl.to_le_bytes());
    for s in samples {
        o.extend_from_slice(&s.to_le_bytes());
    }
    o
}

/// Short synthesized note (soft attack/decay sine + harmonic).
pub fn synth_note(freq: f32, ms: u32, vol: f32) -> Pcm {
    let n = (RATE as u64 * ms as u64 / 1000) as usize;
    let mut data = Vec::with_capacity(n * 2);
    let mut ph = 0f32;
    let inc = 2.0 * PI * freq / RATE as f32;
    for i in 0..n {
        let t = i as f32 / n as f32;
        let env = minf(t * 40.0, 1.0) * (1.0 - t) * (1.0 - t * 0.2);
        ph += inc;
        if ph > 2.0 * PI {
            ph -= 2.0 * PI;
        }
        let v = (sinf(ph) * 0.75 + sinf(ph * 2.0) * 0.2 + sinf(ph * 3.0) * 0.05) * env * vol;
        let s = (clampf(v, -1.0, 1.0) * 32767.0) as i16;
        data.push(s);
        data.push(s);
    }
    Pcm { data }
}

pub struct Voice {
    pub id: u32,
    pub pcm: Rc<Pcm>,
    pub pos: usize, // frames
    pub vol: f32,
    pub looping: bool,
    pub paused: bool,
    pub done: bool,
}

pub struct Mixer {
    pub voices: Vec<Voice>,
    pub master: f32,
    pub muted: bool,
    next: u32,
    pub clips: BTreeMap<String, Rc<Pcm>>,
}

impl Mixer {
    pub fn new() -> Mixer {
        Mixer { voices: Vec::new(), master: 0.8, muted: false, next: 1, clips: BTreeMap::new() }
    }
    pub fn play(&mut self, pcm: Rc<Pcm>, vol: f32, looping: bool) -> u32 {
        let id = self.next;
        self.next += 1;
        if self.voices.len() >= 16 {
            self.voices.remove(0);
        }
        self.voices.push(Voice { id, pcm, pos: 0, vol, looping, paused: false, done: false });
        id
    }
    pub fn stop(&mut self, id: u32) {
        self.voices.retain(|v| v.id != id);
    }
    pub fn voice(&mut self, id: u32) -> Option<&mut Voice> {
        self.voices.iter_mut().find(|v| v.id == id)
    }
    pub fn active(&self) -> bool {
        self.voices.iter().any(|v| !v.paused && !v.done)
    }
    /// Render `frames` stereo frames into `out` (len = frames*2).
    pub fn render(&mut self, out: &mut [i16]) {
        let frames = out.len() / 2;
        let mut acc = vec![0i32; frames * 2];
        let gain = if self.muted { 0.0 } else { self.master };
        for v in self.voices.iter_mut() {
            if v.paused || v.done {
                continue;
            }
            let total = v.pcm.frames();
            if total == 0 {
                v.done = true;
                continue;
            }
            let g = (v.vol * gain * 256.0) as i32;
            for f in 0..frames {
                if v.pos >= total {
                    if v.looping {
                        v.pos = 0;
                    } else {
                        v.done = true;
                        break;
                    }
                }
                acc[f * 2] += (v.pcm.data[v.pos * 2] as i32 * g) >> 8;
                acc[f * 2 + 1] += (v.pcm.data[v.pos * 2 + 1] as i32 * g) >> 8;
                v.pos += 1;
            }
        }
        for i in 0..out.len() {
            out[i] = acc[i].clamp(-32768, 32767) as i16;
        }
        self.voices.retain(|v| !v.done);
    }
}

// ----------------------------------------------------------------------------- KMV1 video
//   "KMV1" u16 w u16 h u8 fps u8 reserved u32 frames u32 wav_len [wav bytes] then per frame:
//   u32 payload_len, payload. payload = zero-run coded XOR delta of RGB565 little-endian bytes
//   (token t: t<128 → copy t+1 literal bytes; t>=128 → (t-127) zero bytes… repeats up to 128).
pub struct Kmv {
    pub w: i32,
    pub h: i32,
    pub fps: u32,
    pub frames: u32,
    pub wav: Vec<u8>,
    offsets: Vec<(usize, usize)>,
    data: Vec<u8>,
    cur: Vec<u8>,
    pub index: u32, // number of frames already applied
}

fn rle_encode(delta: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < delta.len() {
        if delta[i] == 0 {
            let mut n = 0;
            while i + n < delta.len() && delta[i + n] == 0 && n < 128 {
                n += 1;
            }
            out.push((127 + n) as u8);
            i += n;
        } else {
            let st = i;
            while i < delta.len() && i - st < 128 && !(delta[i] == 0 && i + 1 < delta.len() && delta[i + 1] == 0) {
                i += 1;
            }
            out.push((i - st - 1) as u8);
            out.extend_from_slice(&delta[st..i]);
        }
    }
}

pub fn rgb565(p: u32) -> u16 {
    (((p >> 19) & 31) << 11 | ((p >> 10) & 63) << 5 | ((p >> 3) & 31)) as u16
}
pub fn from565(v: u16) -> u32 {
    let r = ((v >> 11) & 31) as u32;
    let g = ((v >> 5) & 63) as u32;
    let b = (v & 31) as u32;
    0xFF00_0000 | ((r << 3 | r >> 2) << 16) | ((g << 2 | g >> 4) << 8) | (b << 3 | b >> 2)
}

pub fn kmv_encode(frames: &[Surface], fps: u8, wav: &[u8]) -> Vec<u8> {
    let (w, h) = (frames[0].w as u16, frames[0].h as u16);
    let mut o = Vec::new();
    o.extend_from_slice(b"KMV1");
    o.extend_from_slice(&w.to_le_bytes());
    o.extend_from_slice(&h.to_le_bytes());
    o.push(fps);
    o.push(0);
    o.extend_from_slice(&(frames.len() as u32).to_le_bytes());
    o.extend_from_slice(&(wav.len() as u32).to_le_bytes());
    o.extend_from_slice(wav);
    let mut prev = vec![0u8; w as usize * h as usize * 2];
    for f in frames {
        let mut cur = Vec::with_capacity(prev.len());
        for &p in &f.px {
            cur.extend_from_slice(&rgb565(p).to_le_bytes());
        }
        let delta: Vec<u8> = cur.iter().zip(prev.iter()).map(|(a, b)| a ^ b).collect();
        let mut payload = Vec::new();
        rle_encode(&delta, &mut payload);
        o.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        o.extend_from_slice(&payload);
        prev = cur;
    }
    o
}

impl Kmv {
    pub fn open(data: Vec<u8>) -> Result<Kmv, String> {
        if data.len() < 20 || &data[0..4] != b"KMV1" {
            return Err("not a KMV1 video".to_string());
        }
        let w = u16::from_le_bytes([data[4], data[5]]) as i32;
        let h = u16::from_le_bytes([data[6], data[7]]) as i32;
        let fps = data[8] as u32;
        let frames = u32::from_le_bytes([data[10], data[11], data[12], data[13]]);
        let wl = u32::from_le_bytes([data[14], data[15], data[16], data[17]]) as usize;
        if w <= 0 || h <= 0 || fps == 0 || w * h > 4_000_000 || 18 + wl > data.len() {
            return Err("corrupt KMV1 header".to_string());
        }
        let wav = data[18..18 + wl].to_vec();
        let mut p = 18 + wl;
        let mut offsets = Vec::new();
        for _ in 0..frames {
            if p + 4 > data.len() {
                return Err("truncated KMV1".to_string());
            }
            let l = u32::from_le_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]) as usize;
            p += 4;
            if p + l > data.len() {
                return Err("truncated KMV1 frame".to_string());
            }
            offsets.push((p, l));
            p += l;
        }
        let cur = vec![0u8; (w * h * 2) as usize];
        Ok(Kmv { w, h, fps, frames, wav, offsets, data, cur, index: 0 })
    }
    pub fn duration_ms(&self) -> u64 {
        self.frames as u64 * 1000 / self.fps as u64
    }
    fn apply(&mut self, i: usize) -> Result<(), String> {
        let (o, l) = self.offsets[i];
        let src = &self.data[o..o + l];
        let mut pos = 0usize;
        let mut k = 0;
        while k < src.len() {
            let t = src[k] as usize;
            k += 1;
            if t >= 128 {
                pos += t - 127;
            } else {
                let n = t + 1;
                if k + n > src.len() || pos + n > self.cur.len() {
                    return Err("corrupt frame".to_string());
                }
                for j in 0..n {
                    self.cur[pos + j] ^= src[k + j];
                }
                pos += n;
                k += n;
            }
        }
        Ok(())
    }
    /// Advance decoding so that the frame for `t_ms` is current; returns it as a surface, or None if
    /// no new frame is needed. Seeking backwards restarts from frame 0.
    pub fn frame_at(&mut self, t_ms: u64, out: &mut Surface) -> Option<u32> {
        if self.frames == 0 {
            return None;
        }
        let want = ((t_ms * self.fps as u64 / 1000) as u32).min(self.frames - 1);
        if want + 1 == self.index {
            return None;
        }
        if want + 1 < self.index {
            for b in self.cur.iter_mut() {
                *b = 0;
            }
            self.index = 0;
        }
        while self.index <= want {
            if self.apply(self.index as usize).is_err() {
                return None;
            }
            self.index += 1;
        }
        if out.w != self.w || out.h != self.h {
            *out = Surface::new(self.w, self.h);
        }
        for (i, px) in out.px.iter_mut().enumerate() {
            *px = from565(u16::from_le_bytes([self.cur[i * 2], self.cur[i * 2 + 1]]));
        }
        Some(want)
    }
}
