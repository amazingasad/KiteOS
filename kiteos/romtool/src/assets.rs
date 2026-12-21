//! Procedurally generated demo media (music, video) so the ROM ships with content and no binary blobs.
use kite_core::gfx::*;
use kite_core::media::*;

const SR: usize = 48_000;

fn mix_note(buf: &mut Vec<f32>, start_ms: u32, freq: f32, ms: u32, vol: f32) {
    let p = synth_note(freq, ms, vol);
    let start = SR * start_ms as usize / 1000;
    let frames = p.frames();
    if buf.len() < start + frames {
        buf.resize(start + frames, 0.0);
    }
    for i in 0..frames {
        buf[start + i] += (p.data[i * 2] as f32 + p.data[i * 2 + 1] as f32) * 0.5 / 32768.0;
    }
}

fn to_wav(buf: &[f32], rate: u32) -> Vec<u8> {
    // decimate 48k -> rate (box filter), mono 16-bit
    let step = SR / rate as usize;
    let mut out = Vec::with_capacity(buf.len() / step);
    for c in buf.chunks(step) {
        let v = c.iter().sum::<f32>() / c.len() as f32;
        out.push((v.clamp(-1.0, 1.0) * 30000.0) as i16);
    }
    encode_wav(&out, 1, rate)
}

fn hz(semitone_from_a4: i32) -> f32 {
    440.0 * 2f32.powf(semitone_from_a4 as f32 / 12.0)
}

fn track_arp() -> Vec<u8> {
    let mut b = Vec::new();
    let chords: [[i32; 3]; 4] = [[-9, -5, -2], [-12, -8, -5], [-7, -3, 0], [-5, -1, 2]]; // C, Am, F, G-ish
    let mut t = 0;
    for _round in 0..3 {
        for ch in chords.iter() {
            for k in 0..8 {
                let n = ch[k % 3] + if k >= 6 { 12 } else { 0 };
                mix_note(&mut b, t, hz(n), 230, 0.42);
                t += 250;
            }
            mix_note(&mut b, t - 2000, hz(ch[0] - 12), 1900, 0.3);
        }
    }
    to_wav(&b, 24_000)
}

fn track_drive() -> Vec<u8> {
    let mut b = Vec::new();
    let bass = [-21, -21, -16, -14];
    let lead = [0, 3, 7, 10, 7, 3, 5, 8];
    let mut t = 0;
    for bar in 0..8 {
        for beat in 0..8 {
            if beat % 2 == 0 {
                mix_note(&mut b, t, hz(bass[(bar / 2) % 4]), 300, 0.5);
            }
            if bar >= 2 {
                mix_note(&mut b, t, hz(lead[(beat + bar) % 8] + 12), 220, 0.28);
            }
            t += 260;
        }
    }
    to_wav(&b, 24_000)
}

fn track_bells() -> Vec<u8> {
    let mut b = Vec::new();
    let mel = [12, 16, 19, 16, 14, 17, 21, 17, 12, 19, 24, 19, 21, 17, 14, 12];
    let mut t = 0;
    for rep in 0..2 {
        for (i, n) in mel.iter().enumerate() {
            mix_note(&mut b, t, hz(*n - 12 + if rep == 1 && i % 4 == 0 { 12 } else { 0 }), 900, 0.35);
            t += 520;
        }
    }
    to_wav(&b, 24_000)
}

fn video() -> Vec<u8> {
    let (w, h, fps, secs) = (160, 120, 12u32, 6u32);
    let n = fps * secs;
    let mut frames = Vec::new();
    for f in 0..n {
        let t = f as f32 / fps as f32;
        let mut s = Surface::new(w, h);
        let hue = t / secs as f32;
        let c0 = mix(0xFF2B3060, 0xFF8A6BFF, 0.5 + 0.5 * (hue * 6.28).sin());
        let c1 = mix(0xFF161836, 0xFFFF7A59, 0.5 + 0.5 * (hue * 6.28 + 2.0).sin());
        s.rrect(0.0, 0.0, w as f32, h as f32, 0.0, Paint::vertical(c0, c1, 0.0, h as f32));
        for i in 0..4 {
            let ph = t * (1.0 + i as f32 * 0.4) + i as f32;
            let x = w as f32 / 2.0 + (ph * 1.3).sin() * 56.0;
            let y = h as f32 / 2.0 + (ph * 1.7).cos() * 34.0;
            s.circle(x, y, 16.0 + 6.0 * i as f32, with_alpha(0xFFFFFFFF, 40 + 20 * i as u8));
        }
        // flying kite
        let kx = 30.0 + (t / secs as f32) * 100.0;
        let ky = 60.0 + (t * 2.0).sin() * 18.0;
        let a = (t * 2.0).sin() * 0.3;
        let pts: Vec<(f32, f32)> = [(0.0f32, -14.0f32), (9.0, -2.0), (0.0, 16.0), (-9.0, -2.0)].iter().map(|(px, py)| (kx + px * a.cos() - py * a.sin(), ky + px * a.sin() + py * a.cos())).collect();
        s.polygon(&pts, 0xFFFFD36E);
        s.line(pts[2].0, pts[2].1, kx - 20.0, ky + 40.0, 1.5, 0xFFFFFFFF);
        s.text("KiteOS", 8.0, 8.0, 14.0, 0xFFFFFFFF);
        s.text(&format!("{:>4.1}s", t), 112.0, 106.0, 8.0, 0xFFE6E8FF);
        frames.push(s);
    }
    let mut a = Vec::new();
    let notes = [0, 4, 7, 12, 7, 4];
    for i in 0..(secs * 2) {
        mix_note(&mut a, i * 500, hz(notes[(i % 6) as usize] - 9), 450, 0.4);
    }
    let wav = to_wav(&a, 16_000);
    kmv_encode(&frames, fps as u8, &wav)
}

pub fn generate() -> Vec<(String, Vec<u8>)> {
    vec![
        ("/media/music/Sunrise_Arpeggio.wav".to_string(), track_arp()),
        ("/media/music/Night_Drive.wav".to_string(), track_drive()),
        ("/media/music/Soft_Bells.wav".to_string(), track_bells()),
        ("/media/video/Kite_Flight.kmv".to_string(), video()),
    ]
}
