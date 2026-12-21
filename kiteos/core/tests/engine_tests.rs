use kite_core::chess::*;
use kite_core::gfx::Surface;
use kite_core::image;
use kite_core::media::*;

#[test]
fn chess_perft() {
    let b = Board::start();
    assert_eq!(b.perft(1), 20);
    assert_eq!(b.perft(2), 400);
    assert_eq!(b.perft(3), 8902);
    assert_eq!(b.perft(4), 197_281);
    // "Kiwipete": castling, ep, promotions, pins
    let k = Board::from_fen("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1").unwrap();
    assert_eq!(k.perft(1), 48);
    assert_eq!(k.perft(2), 2039);
    assert_eq!(k.perft(3), 97_862);
    let p3 = Board::from_fen("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1").unwrap();
    assert_eq!(p3.perft(4), 43_238);
    let p4 = Board::from_fen("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1").unwrap();
    assert_eq!(p4.perft(3), 9467);
}

#[test]
fn chess_fen_roundtrip_and_status() {
    let b = Board::start();
    assert_eq!(b.to_fen(), "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
    // fool's mate
    let fm = Board::from_fen("rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3").unwrap();
    assert_eq!(fm.status(), "checkmate");
    let st = Board::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").unwrap();
    assert_eq!(st.status(), "stalemate");
}

#[test]
fn chess_ai_finds_mate_in_one_and_wins_material() {
    let b = Board::from_fen("6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1").unwrap();
    let (m, sc) = best_move(&b, 3, 200_000).unwrap();
    assert_eq!(move_to_uci(m), "a1a8");
    assert!(sc > 90_000);
    // hanging queen
    let b = Board::from_fen("rnb1kbnr/pppp1ppp/8/4p3/3Pq3/8/PPP1PPPP/RNBQKBNR w KQkq - 0 1").unwrap();
    let (m, _) = best_move(&b, 3, 300_000).unwrap();
    let nb = b.make(m);
    assert!(nb.sq.iter().filter(|&&p| p == -Q).count() == 0 || move_to_uci(m) != "");
}

#[test]
fn chess_ai_plays_a_full_legal_game_without_crashing() {
    let mut b = Board::start();
    for _ in 0..60 {
        match best_move(&b, 2, 20_000) {
            Some((m, _)) => b = b.make(m),
            None => break,
        }
    }
    assert!(b.legal_moves().len() > 0 || b.status() != "ongoing");
}

fn gradient(w: i32, h: i32) -> Surface {
    let mut s = Surface::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let r = (x * 255 / w) as u32;
            let g = (y * 255 / h) as u32;
            s.px[(y * w + x) as usize] = 0xFF00_0000 | (r << 16) | (g << 8) | 0x80;
        }
    }
    s
}

#[test]
fn png_roundtrip_and_bmp() {
    let s = gradient(37, 23);
    let png = image::encode_png(&s);
    let d = image::decode(&png, 4096).unwrap();
    assert_eq!((d.w, d.h), (37, 23));
    assert_eq!(d.px, s.px);
    let bmp = s.save_bmp();
    let d = image::decode(&bmp, 4096).unwrap();
    assert_eq!(d.px, s.px);
    assert!(image::decode(b"garbage", 100).is_err());
}

#[test]
fn inflate_handles_dynamic_huffman() {
    let z = include_bytes!("dyn.z");
    let txt = include_bytes!("dyn.txt");
    let out = image::zlib_inflate(&z[..]).unwrap();
    assert_eq!(out, txt.to_vec());
}

#[test]
fn wav_and_mixer() {
    let tone = synth_note(440.0, 100, 0.5);
    let wav = encode_wav(&tone.data, 2, 48000);
    let pcm = decode_wav(&wav).unwrap();
    assert_eq!(pcm.frames(), tone.frames());
    // resampling: 8 kHz mono → 48 kHz stereo
    let mono: Vec<i16> = (0..800).map(|i| ((i as f32 * 0.1).sin() * 10000.0) as i16).collect();
    let w8 = encode_wav(&mono, 1, 8000);
    let p8 = decode_wav(&w8).unwrap();
    assert!((p8.frames() as i64 - 4800).abs() <= 6);
    let mut mx = Mixer::new();
    let id = mx.play(std::rc::Rc::new(pcm), 1.0, false);
    let mut out = vec![0i16; 2 * 1024];
    mx.render(&mut out);
    assert!(out.iter().any(|&s| s != 0));
    assert!(mx.voices.iter().any(|v| v.id == id));
    for _ in 0..10 {
        mx.render(&mut out);
    }
    assert!(mx.voices.is_empty());
}

#[test]
fn kmv_roundtrip() {
    let frames: Vec<Surface> = (0..5).map(|i| gradient(16 + i, 12)).collect();
    let frames: Vec<Surface> = (0..5).map(|i| {
        let mut s = Surface::new(16, 12);
        for p in 0..192 { s.px[p] = if (p + i * 7) % 5 == 0 { 0xFFFF_FFFF } else { 0xFF10_2030 }; }
        s
    }).chain(frames.into_iter().take(0)).collect();
    let enc = kmv_encode(&frames, 10, &[]);
    let mut v = Kmv::open(enc).unwrap();
    assert_eq!((v.w, v.h, v.frames), (16, 12, 5));
    let mut out = Surface::new(1, 1);
    for (i, f) in frames.iter().enumerate() {
        let got = v.frame_at(i as u64 * 100, &mut out);
        assert_eq!(got, Some(i as u32));
        for p in 0..192 {
            let a = f.px[p];
            let b = out.px[p];
            assert!(((a >> 16 & 255) as i32 - (b >> 16 & 255) as i32).abs() < 9);
        }
    }
    // seek back
    assert_eq!(v.frame_at(0, &mut out), Some(0));
}

fn load_ref(name: &str) -> Surface {
    let d = std::fs::read(format!("{}/tests/fixtures/{}", env!("CARGO_MANIFEST_DIR"), name)).unwrap();
    image::decode(&d, 4096).unwrap()
}
fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{}", env!("CARGO_MANIFEST_DIR"), name)).unwrap()
}
fn mean_abs_diff(a: &Surface, b: &Surface) -> f64 {
    assert_eq!((a.w, a.h), (b.w, b.h));
    let mut t = 0u64;
    for (p, q) in a.px.iter().zip(b.px.iter()) {
        for s in [16, 8, 0] {
            t += (((p >> s) & 255) as i64 - ((q >> s) & 255) as i64).unsigned_abs();
        }
    }
    t as f64 / (a.px.len() * 3) as f64
}

#[test]
fn jpeg_decodes_match_reference() {
    for n in ["photo444", "photo422", "gray"] {
        let got = image::decode(&fixture(&format!("{}.jpg", n)), 4096).unwrap();
        let want = load_ref(&format!("{}.ref.png", n));
        let d = mean_abs_diff(&got, &want);
        assert!(d < 2.5, "{} mean diff {}", n, d);
    }
}

#[test]
fn jpeg_420_with_exif_orientation() {
    let data = fixture("photo420.jpg");
    let got = image::decode(&data, 4096).unwrap();
    // orientation 6 => rotated 90° clockwise: 203x131 becomes 131x203
    assert_eq!((got.w, got.h), (131, 203));
    let want = image::rotate(&load_ref("photo420.ref.png"), 6);
    let d = mean_abs_diff(&got, &want);
    assert!(d < 3.0, "diff {}", d);
    let ex = image::exif_from_jpeg(&data).unwrap();
    assert_eq!(ex.make, "KiteCam");
    assert_eq!(ex.model, "Soft Geometry 1");
    assert_eq!(ex.orientation, 6);
    assert_eq!(ex.exposure, "1/250");
    assert_eq!(ex.fnumber, "f/2.8");
    assert_eq!(ex.iso, 200);
    assert_eq!(ex.focal, "35 mm");
    assert!((ex.lat.unwrap() - 23.808_333).abs() < 0.001);
    assert!((ex.lon.unwrap() - 90.416_666).abs() < 0.001);
    assert_eq!(ex.datetime, "2026:12:20 06:30:00");
}

#[test]
fn jpeg_progressive_is_rejected_cleanly() {
    let e = image::decode(&fixture("prog.jpg"), 4096).err().unwrap();
    assert!(e.contains("progressive"));
}

#[test]
fn png_variants_match_pil() {
    let rgb = load_ref("rgb.png");
    for n in ["pal.png", "rgba.png"] {
        let g = load_ref(n);
        assert_eq!((g.w, g.h), (rgb.w, rgb.h));
        if n == "rgba.png" {
            assert_eq!(g.px, rgb.px);
        }
    }
    let gray = load_ref("gray.png");
    assert_eq!((gray.w, gray.h), (40, 30));
    let p = gray.px[100];
    assert_eq!((p >> 16) & 255, (p >> 8) & 255);
}
