//! Role: end-to-end check of the C ABI — inspect a ROM ZIP, boot it, step frames, inject touch, blit pixels.
use kiteos_native::*;

fn rom() -> Option<Vec<u8>> {
    let p = std::env::var("KITEOS_TEST_ROM").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../build/test-full.zip").to_string());
    std::fs::read(p).ok()
}

#[test]
fn boots_rom_via_c_abi() {
    let Some(z) = rom() else {
        eprintln!("no test ROM available; skipping");
        return;
    };
    unsafe {
        let mut out = vec![0u8; 512];
        let n = kite_rom_inspect(z.as_ptr(), z.len() as i32, out.as_mut_ptr(), 512);
        let j = String::from_utf8_lossy(&out[..n as usize]).to_string();
        assert!(j.contains("\"ok\":true"), "{}", j);
        let h = kite_create(z.as_ptr(), z.len() as i32, 720, 720, std::ptr::null(), 0, 1);
        assert!(!h.is_null());
        let mut t = 0i64;
        for _ in 0..150 {
            t += 16;
            kite_step(h, t);
        }
        // unlock swipe
        kite_touch(h, 0, 360.0, 700.0, 0, t);
        for i in 1..=10 {
            t += 16;
            kite_touch(h, 0, 360.0, 700.0 - 40.0 * i as f32, 1, t);
            kite_step(h, t);
        }
        kite_touch(h, 0, 360.0, 300.0, 2, t);
        for _ in 0..60 {
            t += 16;
            kite_step(h, t);
        }
        let mut px = vec![0u32; 720 * 720];
        kite_blit(h, px.as_mut_ptr(), 720);
        let mut c: Vec<u32> = px.iter().step_by(11).copied().collect();
        c.sort();
        c.dedup();
        assert!(c.len() > 20, "home screen has content");
        assert!(px.iter().all(|p| p >> 24 == 0xFF));
        // bad ROM
        let bad = kite_create(b"nope".as_ptr(), 4, 720, 720, std::ptr::null(), 0, 0);
        assert!(bad.is_null());
        let mut e = vec![0u8; 200];
        let n = kite_last_error(e.as_mut_ptr(), 200);
        assert!(n > 0);
        kite_flush(h);
        assert!(kite_storage_size(h) > 0);
        kite_destroy(h);
    }
}

#[test]
fn accepts_wrapped_and_deflated_zips() {
    for var in ["KITEOS_TEST_WRAPPED", "KITEOS_TEST_DEFLATED"] {
        let Ok(p) = std::env::var(var) else { continue };
        let z = std::fs::read(p).unwrap();
        let info = kiteos_native::inspect_rom(&z).unwrap_or_else(|e| panic!("{}: {}", var, e));
        assert!(info.apps >= 8);
    }
}
