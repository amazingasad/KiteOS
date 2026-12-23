//! Role: scripted boot smoke test — drives the real shell with injected touches and prints PASS/FAIL markers for CI.
use crate::hal_hw::{push_touch, H, W};
use crate::timer;
use alloc::vec::Vec;
use kite_core::input::Phase;
use kite_core::shell::System;

pub fn run_frames(sys: &mut System, n: usize) {
    for _ in 0..n {
        timer::skew(16);
        sys.frame();
    }
}

pub fn stats(sys: &System) -> (u64, usize) {
    let mut sum: u64 = 0xcbf2_9ce4_8422_2325;
    let mut cols: Vec<u32> = Vec::new();
    for (i, p) in sys.screen.px.iter().enumerate() {
        if i % 7 == 0 {
            sum = (sum ^ *p as u64).wrapping_mul(0x100_0000_01b3);
        }
        if i % 13 == 0 {
            cols.push(*p);
        }
    }
    cols.sort_unstable();
    cols.dedup();
    (sum, cols.len())
}

pub fn swipe(sys: &mut System, x0: f32, y0: f32, x1: f32, y1: f32, steps: usize) {
    push_touch(0, x0, y0, Phase::Down);
    run_frames(sys, 1);
    for i in 1..=steps {
        let f = i as f32 / steps as f32;
        push_touch(0, x0 + (x1 - x0) * f, y0 + (y1 - y0) * f, Phase::Move);
        run_frames(sys, 1);
    }
    push_touch(0, x1, y1, Phase::Up);
    run_frames(sys, 14);
}

pub fn run(sys: &mut System) -> bool {
    let (w, h) = (W as f32, H as f32);
    let mut ok = true;
    kprintln!("SELFTEST start");
    run_frames(sys, 60);
    let (s0, c0) = stats(sys);
    kprintln!("SELFTEST boot colors={} sum={:016x}", c0, s0);
    ok &= c0 > 8;
    swipe(sys, w / 2.0, h - 20.0, w / 2.0, h * 0.3, 12); // unlock
    run_frames(sys, 40);
    for id in ["settings", "2048", "chess", "ludo", "cards", "gallery", "media", "browser", "calculator", "snake", "blocks", "clocknotes"] {
        sys.launch(id, "", None);
        run_frames(sys, 40);
        let (s, c) = stats(sys);
        let pass = c > 12;
        kprintln!("SELFTEST app={} colors={} sum={:016x} {}", id, c, s, if pass { "ok" } else { "FAIL" });
        ok &= pass;
        swipe(sys, w / 2.0, h - 2.0, w / 2.0, h * 0.5, 10); // bottom edge -> home
    }
    sys.launch("2048", "", None);
    run_frames(sys, 30);
    let (a, _) = stats(sys);
    swipe(sys, w * 0.62, h * 0.48, w * 0.36, h * 0.48, 8); // inside the centred 2048 board
    run_frames(sys, 20);
    let (b, _) = stats(sys);
    kprintln!("SELFTEST gesture-changes-frame {}", if a != b { "ok" } else { "FAIL" });
    ok &= a != b;
    kprintln!("{}", if ok { "SELFTEST PASS" } else { "SELFTEST FAIL" });
    ok
}
