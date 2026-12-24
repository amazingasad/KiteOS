//! Headless end-to-end tests: build the real system image from kiteos/apps + rom/assets,
//! boot `System` on a VirtualHal, drive it with touch events, launch every app.
use kite_core::fs::KfsBuilder;
use kite_core::hal::{Hal, VirtualHal};
use kite_core::gfx::Surface;
use kite_core::input::*;
use kite_core::shell::System;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Hal wrapper so the test keeps a handle to the VirtualHal after boxing.
struct Shared(Rc<RefCell<VirtualHal>>);
impl Hal for Shared {
    fn name(&self) -> &str { "virtual" }
    fn display_size(&self) -> (i32, i32) { self.0.borrow().display_size() }
    fn present(&mut self, f: &Surface) { self.0.borrow_mut().present(f) }
    fn poll_input(&mut self, o: &mut Vec<InputEvent>) { self.0.borrow_mut().poll_input(o) }
    fn now_ms(&self) -> u64 { self.0.borrow().now_ms() }
    fn unix_secs(&self) -> u64 { self.0.borrow().unix_secs() }
    fn log(&mut self, l: &str) { self.0.borrow_mut().log(l) }
    fn audio_write(&mut self, s: &[i16]) -> usize { self.0.borrow_mut().audio_write(s) }
    fn audio_space(&self) -> usize { self.0.borrow().audio_space() }
    fn storage_read(&mut self) -> Option<Vec<u8>> { self.0.borrow_mut().storage_read() }
    fn storage_write(&mut self, d: &[u8]) { self.0.borrow_mut().storage_write(d) }
    fn net_mac(&self) -> Option<[u8; 6]> { self.0.borrow().net_mac() }
    fn net_send(&mut self, f: &[u8]) { self.0.borrow_mut().net_send(f) }
    fn net_recv(&mut self) -> Option<Vec<u8>> { self.0.borrow_mut().net_recv() }
    fn host_http_begin(&mut self, u: &str) -> Option<u32> { self.0.borrow_mut().host_http_begin(u) }
    fn host_http_poll(&mut self) -> Vec<(u32, Result<Vec<u8>, String>)> { self.0.borrow_mut().host_http_poll() }
    fn battery(&self) -> (u8, bool) { self.0.borrow().battery() }
    fn host_http_available(&self) -> bool { self.0.borrow().host_http_available() }
    fn vibrate(&mut self, m: u32) { self.0.borrow_mut().vibrate(m) }
    fn set_brightness(&mut self, p: u8) { self.0.borrow_mut().set_brightness(p) }
    fn request_power(&mut self, r: bool) { self.0.borrow_mut().request_power(r) }
    fn host_export(&mut self, n: &str, d: &[u8]) { self.0.borrow_mut().host_export(n, d) }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn add_dir(b: &mut KfsBuilder, base: &Path, prefix: &str) {
    if let Ok(rd) = std::fs::read_dir(base) {
        let mut v: Vec<_> = rd.flatten().collect();
        v.sort_by_key(|e| e.file_name());
        for e in v {
            let p = e.path();
            let name = format!("{}/{}", prefix, e.file_name().to_string_lossy());
            if p.is_dir() {
                add_dir(b, &p, &name);
            } else {
                b.add(&name, std::fs::read(&p).unwrap());
            }
        }
    }
}

fn collect(base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
    v.sort_by_key(|e| e.file_name());
    for e in v {
        let p = e.path();
        if p.is_dir() {
            collect(base, &p, out);
        } else {
            out.push((p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(&p).unwrap()));
        }
    }
}

fn build_kfs() -> Vec<u8> {
    let r = root();
    let mut b = KfsBuilder::new();
    add_dir(&mut b, &r.join("kiteos/apps"), "/apps");
    add_dir(&mut b, &r.join("rom/assets/photos"), "/media/photos");
    b.add("/store/catalog.json", std::fs::read(r.join("kiteos/store/catalog.json")).unwrap());
    for e in std::fs::read_dir(r.join("kiteos/store/packages")).unwrap().flatten() {
        let mut files = Vec::new();
        collect(&e.path(), &e.path(), &mut files);
        let id = e.file_name().to_string_lossy().to_string();
        b.add(&format!("/store/pkg/{}.kapp", id), kite_core::pkg::zip_write(&files));
    }
    b.add("/system/version", b"test".to_vec());
    b.add("/system/hosts", b"".to_vec());
    b.build()
}

struct Rig {
    hal: Rc<RefCell<VirtualHal>>,
    sys: System,
    t: u64,
}

impl Rig {
    fn new(w: i32, h: i32) -> Rig {
        let hal = Rc::new(RefCell::new(VirtualHal::new(w, h)));
        let sys = System::new(Box::new(Shared(hal.clone())), build_kfs()).expect("boot");
        Rig { hal, sys, t: 0 }
    }
    fn run(&mut self, frames: usize) {
        for _ in 0..frames {
            self.hal.borrow_mut().advance(16);
            self.t += 16;
            self.sys.frame();
        }
    }
    fn touch(&mut self, id: u32, x: f32, y: f32, phase: Phase) {
        let t = self.hal.borrow().clock_ms;
        self.hal.borrow_mut().push_input(InputEvent::Touch(TouchEvent { id, x, y, phase, t_ms: t }));
    }
    fn tap(&mut self, x: f32, y: f32) {
        self.touch(0, x, y, Phase::Down);
        self.run(3);
        self.touch(0, x, y, Phase::Up);
        self.run(6);
    }
    fn swipe(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, steps: usize) {
        self.touch(0, x0, y0, Phase::Down);
        self.run(1);
        for i in 1..=steps {
            let f = i as f32 / steps as f32;
            self.touch(0, x0 + (x1 - x0) * f, y0 + (y1 - y0) * f, Phase::Move);
            self.run(1);
        }
        self.touch(0, x1, y1, Phase::Up);
        self.run(30);
    }
    fn unlock(&mut self) {
        let (w, h) = { let b = self.hal.borrow(); (b.w as f32, b.h as f32) };
        self.swipe(w / 2.0, h - 20.0, w / 2.0, h * 0.3, 12);
        self.run(40);
    }
    fn checksum(&self) -> u64 {
        let h = self.hal.borrow();
        let mut s: u64 = 1469598103934665603;
        for p in h.frame.iter().step_by(7) {
            s = (s ^ *p as u64).wrapping_mul(1099511628211);
        }
        s
    }
    fn distinct_colors(&self) -> usize {
        let h = self.hal.borrow();
        let mut v: Vec<u32> = h.frame.iter().step_by(13).copied().collect();
        v.sort();
        v.dedup();
        v.len()
    }
    fn logs(&self) -> Vec<String> {
        self.hal.borrow().log_lines.clone()
    }
    fn png(&self, name: &str) {
        let dir = root().join("build/shots");
        std::fs::create_dir_all(&dir).ok();
        let h = self.hal.borrow();
        std::fs::write(dir.join(name), encode_png(h.w as u32, h.h as u32, &h.frame)).unwrap();
    }
}

fn encode_png(w: u32, h: u32, px: &[u32]) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            let p = px[(y * w + x) as usize];
            raw.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut i = 0;
    while i < raw.len() {
        let n = (raw.len() - i).min(65535);
        z.push(if i + n >= raw.len() { 1 } else { 0 });
        z.extend_from_slice(&(n as u16).to_le_bytes());
        z.extend_from_slice(&(!(n as u16)).to_le_bytes());
        z.extend_from_slice(&raw[i..i + n]);
        i += n;
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &c in &raw {
        a = (a + c as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
    let mut chunk = |t: &[u8], d: &[u8]| {
        out.extend_from_slice(&(d.len() as u32).to_be_bytes());
        let mut c = t.to_vec();
        c.extend_from_slice(d);
        out.extend_from_slice(&c);
        out.extend_from_slice(&kite_core::fs::crc32(&c).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

const APPS: [&str; 8] = ["settings", "2048", "chess", "ludo", "cards", "gallery", "media", "browser"];

#[test]
fn boots_and_draws_home() {
    let mut r = Rig::new(720, 720);
    r.run(120);
    assert!(r.hal.borrow().frames_presented > 5, "frames were presented");
    assert!(r.distinct_colors() > 20, "home screen has content");
    r.png("home.png");
}

#[test]
fn every_app_launches_and_renders() {
    let mut r = Rig::new(720, 720);
    r.run(90);
    r.unlock();
    for id in APPS {
        r.sys.launch(id, "", None);
        r.run(70);
        let errs: Vec<String> = r.logs().into_iter().filter(|l| l.to_lowercase().contains("error") || l.contains("panic")).collect();
        assert!(errs.is_empty(), "app {} logged errors: {:?}", id, errs);
        assert!(r.distinct_colors() > 12, "app {} drew something", id);
        r.png(&format!("app_{}.png", id));
        r.swipe(360.0, 718.0, 360.0, 400.0, 10);
    }
}

#[test]
fn gestures_change_the_screen() {
    let mut r = Rig::new(720, 720);
    r.run(90);
    r.unlock();
    r.sys.launch("2048", "", None);
    r.run(60);
    let app = r.checksum();
    // top edge -> shade
    r.swipe(360.0, 2.0, 360.0, 500.0, 12);
    r.png("shade.png");
    assert_ne!(app, r.checksum(), "shade changes the screen");
    r.swipe(360.0, 500.0, 360.0, 20.0, 12);
    // right edge -> switcher
    r.swipe(718.0, 360.0, 200.0, 360.0, 12);
    r.png("switcher.png");
    r.tap(360.0, 360.0);
    r.run(40);
    // bottom edge -> home
    r.swipe(360.0, 718.0, 360.0, 300.0, 12);
    r.run(40);
    r.png("home_after.png");
}

#[test]
fn lock_screen_draws_and_unlocks() {
    let mut r = Rig::new(720, 720);
    r.run(60);
    r.sys.lock();
    r.run(60);
    let locked = r.checksum();
    r.png("lock.png");
    r.swipe(360.0, 700.0, 360.0, 200.0, 12);
    r.run(40);
    assert_ne!(locked, r.checksum(), "unlock swipe changes the screen");
}

#[test]
fn twofiveone_2048_responds_to_swipes() {
    let mut r = Rig::new(720, 720);
    r.run(60);
    r.unlock();
    r.sys.launch("2048", "", None);
    r.run(60);
    let a = r.checksum();
    r.swipe(450.0, 345.0, 260.0, 345.0, 8);
    r.run(30);
    assert_ne!(a, r.checksum(), "board changed after swipe");
}

#[test]
fn passport_and_phone_sizes() {
    for (w, h) in [(1080, 2340), (720, 720), (1440, 1080)] {
        let mut r = Rig::new(w, h);
        r.run(60);
        r.unlock();
        r.sys.launch("settings", "", None);
        r.run(60);
        assert!(r.distinct_colors() > 10, "{}x{}", w, h);
    }
}

#[test]
fn full_screen_phone_with_cutout_and_density() {
    let mut r = Rig::new(1080, 2400);
    r.sys.set_density(2.75);
    r.sys.set_insets(84.0, 0.0, 0.0, 0.0);
    r.run(90);
    assert!((r.sys.dp - 2.75).abs() < 0.2, "density follows the host, got {}", r.sys.dp);
    assert!(r.sys.app_rect().y >= 84.0 - 1.0, "apps start below the cutout");
    assert!(r.sys.app_rect().y + r.sys.app_rect().h <= 2400.0 - 56.0 * r.sys.dp + 1.0, "apps end above the system bar");
    r.unlock();
    r.png("home-phone.png");
    r.sys.launch("settings", "", None);
    r.run(60);
    r.png("settings-phone.png");
    assert!(r.distinct_colors() > 10);
    // landscape with side cutout
    let mut l = Rig::new(2400, 1080);
    l.sys.set_density(2.75);
    l.sys.set_insets(0.0, 0.0, 0.0, 84.0);
    l.run(60);
    assert!((l.sys.app_rect().x - 84.0).abs() < 0.5);
    assert!((l.sys.app_rect().w - (2400.0 - 84.0)).abs() < 0.5);
}

#[test]
fn font_specimen() {
    let mut s = Surface::new(1100, 520);
    s.clear(0xFF12131F);
    let lines = [
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        "abcdefghijklmnopqrstuvwxyz",
        "0123456789 !?@#$%&*()[]{}<>",
        "+-=/\\_|~^`'\",.:; \u{2022} \u{2026} \u{00b0} \u{00d7}",
        "The quick brown fox jumps over the lazy dog",
    ];
    let mut y = 10.0;
    for (i, l) in lines.iter().enumerate() {
        s.text(l, 12.0, y, 44.0, 0xFFF2F3FA);
        if i == 4 {
            let mut yy = y + 60.0;
            for sz in [11.0, 14.0, 17.0, 22.0, 30.0] {
                s.text("Settings  Display  Wi-Fi 12:45 Hello, KiteOS 2048", 12.0, yy, sz, 0xFFE8E9F5);
                yy += sz + 8.0;
            }
        }
        y += 62.0;
    }
    let dir = root().join("build/shots");
    std::fs::create_dir_all(&dir).ok();
    std::fs::write(dir.join("font.png"), encode_png(1100, 520, &s.px)).unwrap();
}

#[test]
fn new_apps_render_and_packages_install() {
    let mut r = Rig::new(1080, 2400);
    r.sys.set_density(2.75);
    r.run(60);
    r.unlock();
    for id in ["files", "installer", "store"] {
        r.sys.launch(id, "", None);
        r.run(80);
        assert!(r.distinct_colors() > 10, "{} renders", id);
        r.png(&format!("app_{}.png", id));
        let logs = r.logs().join("\n");
        assert!(!logs.contains("App error") && !logs.contains("Error"), "{}: {}", id, logs);
    }
    // install every sample package through the package manager, then run it
    let ids = ["notes", "calc", "clock"];
    for id in ids {
        let data = r.sys.sys.borrow().vfs.read(&format!("/store/pkg/{}.kapp", id)).expect("package in ROM");
        let pkg = kite_core::pkg::parse_package(&data).expect("valid package");
        let sysids: Vec<String> = r.sys.sys.borrow().apps.iter().map(|a| a.id.clone()).collect();
        let out = kite_core::pkg::install(&mut r.sys.sys.borrow_mut().vfs, &pkg, &sysids, false).expect("install");
        assert!(!out.updated);
        r.sys.sys.borrow_mut().reload_apps();
    }
    for id in ids {
        assert!(r.sys.sys.borrow().apps.iter().any(|a| a.id == id && !a.system), "{} registered", id);
        r.sys.launch(id, "", None);
        r.run(80);
        assert!(r.distinct_colors() > 10, "{} renders", id);
        r.png(&format!("app_{}.png", id));
    }
    // reinstall is an update; downgrade is refused; built-in ids cannot be replaced
    let data = r.sys.sys.borrow().vfs.read("/store/pkg/calc.kapp").unwrap();
    let pkg = kite_core::pkg::parse_package(&data).unwrap();
    let out = kite_core::pkg::install(&mut r.sys.sys.borrow_mut().vfs, &pkg, &[], false).unwrap();
    assert!(out.updated);
    let mut old = pkg;
    old.manifest.version = "0.1".into();
    assert!(kite_core::pkg::install(&mut r.sys.sys.borrow_mut().vfs, &old, &[], false).is_err());
    assert!(kite_core::pkg::install(&mut r.sys.sys.borrow_mut().vfs, &old, &["calc".to_string()], true).is_err());
    // uninstall removes files and app entry
    kite_core::pkg::uninstall(&mut r.sys.sys.borrow_mut().vfs, "notes", false).unwrap();
    r.sys.sys.borrow_mut().reload_apps();
    assert!(!r.sys.sys.borrow().apps.iter().any(|a| a.id == "notes"));
    // damaged package is rejected without touching anything
    let mut bad = r.sys.sys.borrow().vfs.read("/store/pkg/clock.kapp").unwrap();
    let n = bad.len();
    bad[n / 3] ^= 0xFF;
    assert!(kite_core::pkg::parse_package(&bad).is_err());
}

#[test]
fn vfs_tree_operations() {
    let r = Rig::new(720, 1280);
    let mut s = r.sys.sys.borrow_mut();
    assert!(s.vfs.mkdir("/home/a").is_ok());
    assert!(s.vfs.list("/home").contains(&"a/".to_string()));
    assert!(s.vfs.list("/home/a").is_empty(), ".keep hidden");
    s.vfs.write("/home/a/x.txt", b"hello").unwrap();
    assert_eq!(s.vfs.copy_tree("/home/a", "/home/b").unwrap(), 2);
    assert!(s.vfs.copy_tree("/home/a", "/home/b").is_err(), "no overwrite");
    assert!(s.vfs.copy_tree("/home/a", "/home/a/sub").is_err(), "no self copy");
    s.vfs.move_tree("/home/b", "/home/c").unwrap();
    assert!(!s.vfs.is_dir("/home/b") && s.vfs.is_dir("/home/c"));
    assert_eq!(s.vfs.read("/home/c/x.txt").unwrap(), b"hello");
    assert!(s.vfs.move_tree("/apps/files", "/home/z").is_err());
    s.vfs.remove_tree("/home/c");
    assert!(!s.vfs.is_dir("/home/c"));
}

#[test]
fn music_app_plays_in_background_and_restores() {
    let mut r = Rig::new(1080, 2400);
    r.sys.set_density(2.75);
    r.run(40);
    r.unlock();
    // 3 s, 8 kHz, 16-bit mono sine WAV written into the user's Music folder
    let n = 24000u32;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + n * 2).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&[1, 0, 1, 0]);
    wav.extend_from_slice(&8000u32.to_le_bytes());
    wav.extend_from_slice(&16000u32.to_le_bytes());
    wav.extend_from_slice(&[2, 0, 16, 0]);
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(n * 2).to_le_bytes());
    for i in 0..n {
        let v = ((i as f32 * 0.35).sin() * 8000.0) as i16;
        wav.extend_from_slice(&v.to_le_bytes());
    }
    let track = "/home/Music/test_tone.wav".to_string();
    r.sys.sys.borrow_mut().vfs.write(&track, &wav).unwrap();
    r.sys.launch("music", &format!("{{\"play\":\"{}\"}}", track), None);
    r.run(120);
    r.png("app_music.png");
    assert!(r.sys.sys.borrow().mixer.active(), "audio voice is playing");
    // go home: playback continues (background permission)
    r.swipe(540.0, 2380.0, 540.0, 800.0, 12);
    r.run(60);
    assert!(r.sys.sys.borrow().mixer.active(), "still playing in background");
    let logs = r.logs().join("\n");
    assert!(!logs.contains("Error"), "{}", logs);
}

#[test]
fn browser_v2_renders_and_runs_page_js() {
    let mut r = Rig::new(1080, 2400);
    r.sys.set_density(2.75);
    r.run(60);
    r.unlock();
    r.sys.launch("browser", "{\"url\":\"kite:///apps/browser/demo.html\"}", None);
    r.run(120);
    assert!(r.distinct_colors() > 10);
    r.png("app_browser_demo.png");
    r.sys.launch("browser", "{\"url\":\"kite:///apps/browser/home.html\"}", None);
    r.run(120);
    r.png("app_browser_home.png");
    let logs = r.logs().join("\n");
    assert!(!logs.contains("App error") && !logs.contains("Error"), "{}", logs);
}

/// README screenshots: one full-screen phone (1080x2400 @ 2.75, camera cutout) walk through the OS.
#[test]
fn phone_gallery_screenshots() {
    let mut r = Rig::new(1080, 2400);
    r.sys.set_density(2.75);
    r.sys.set_insets(84.0, 0.0, 0.0, 0.0);
    r.run(90);
    r.unlock();
    r.run(30);
    r.png("ph_home.png");
    for (id, args, name) in [
        ("settings", "", "settings"),
        ("browser", "{\"url\":\"kite:///apps/browser/demo.html\"}", "browser"),
        ("files", "", "files"),
        ("store", "", "store"),
        ("music", "", "music"),
        ("gallery", "", "gallery"),
        ("media", "", "media"),
        ("installer", "", "installer"),
        ("2048", "", "2048"),
        ("chess", "", "chess"),
        ("ludo", "", "ludo"),
        ("cards", "", "cards"),
    ] {
        r.sys.launch(id, args, None);
        r.run(90);
        r.png(&format!("ph_{}.png", name));
        if name == "2048" {
            r.swipe(1078.0, 1200.0, 300.0, 1200.0, 12); // right edge -> app switcher
            r.png("ph_switcher.png");
            r.tap(540.0, 1200.0);
            r.run(40);
        }
        r.swipe(540.0, 2398.0, 540.0, 1400.0, 12); // bottom edge -> home
        r.run(30);
    }
    r.sys.launch("2048", "", None);
    r.run(40);
    r.swipe(540.0, 2.0, 540.0, 1300.0, 12); // top edge -> shade
    r.png("ph_shade.png");
}

/// `cargo test --release -p kite-core --test shell_tests -- --ignored bench --nocapture`
#[test]
#[ignore]
fn bench_frame_cost() {
    use std::time::Instant;
    let mut r = Rig::new(1080, 2400);
    r.sys.set_density(2.75);
    r.sys.set_insets(84.0, 0.0, 0.0, 0.0);
    r.run(60);
    r.unlock();
    let mut t = |name: &str, r: &mut Rig, n: usize, f: &mut dyn FnMut(&mut Rig)| {
        let s = Instant::now();
        f(r);
        println!("{:<28} {:>7.2} ms/frame over {} frames", name, s.elapsed().as_secs_f64() * 1000.0 / n as f64, n);
    };
    t("home idle", &mut r, 120, &mut |r| r.run(120));
    t("launch settings (anim)", &mut r, 30, &mut |r| { r.sys.launch("settings", "", None); r.run(30); });
    t("settings idle", &mut r, 60, &mut |r| r.run(60));
    t("settings scroll", &mut r, 40, &mut |r| {
        r.touch(0, 540.0, 1800.0, Phase::Down);
        for i in 1..=40 {
            r.touch(0, 540.0, 1800.0 - i as f32 * 20.0, Phase::Move);
            r.run(1);
        }
    });
    r.touch(0, 540.0, 1000.0, Phase::Up);
    r.run(30);
    t("browser demo", &mut r, 60, &mut |r| { r.sys.launch("browser", "{\"url\":\"kite:///apps/browser/demo.html\"}", None); r.run(60); });
    t("2048", &mut r, 60, &mut |r| { r.sys.launch("2048", "", None); r.run(60); });
    t("shade drag", &mut r, 30, &mut |r| {
        r.touch(0, 540.0, 2.0, Phase::Down);
        for i in 1..=30 {
            r.touch(0, 540.0, 2.0 + i as f32 * 40.0, Phase::Move);
            r.run(1);
        }
    });
}

#[test]
#[ignore]
fn bench_one() {
    let mut r = Rig::new(1080, 2400);
    r.sys.set_density(2.75);
    r.run(20);
    r.unlock();
    r.sys.launch("settings", "", None);
    r.run(8);
}

#[test]
#[ignore]
fn bench_scroll() {
    let mut r = Rig::new(1080, 2400);
    r.sys.set_density(2.75);
    r.run(20);
    r.unlock();
    r.sys.launch("settings", "", None);
    r.run(40);
    r.touch(0, 540.0, 1800.0, Phase::Down);
    let n: usize = std::env::var("SCROLLN").ok().and_then(|v| v.parse().ok()).unwrap_or(10);
    for i in 1..=n {
        r.touch(0, 540.0, 1800.0 - i as f32 * 20.0, Phase::Move);
        r.run(1);
    }
}

impl Rig {
    fn key(&mut self, k: Key) {
        let t = self.hal.borrow().clock_ms;
        let _ = t;
        self.hal.borrow_mut().push_input(InputEvent::Key(KeyEvent { key: k, pressed: true }));
        self.run(4);
    }
}

/// Look at the KaiOS-style shell: `cargo test --release -p kite-core --test shell_tests kaios_look`
#[test]
fn kaios_look() {
    let mut r = Rig::new(1080, 2400);
    r.sys.set_density(2.75);
    r.sys.set_insets(84.0, 0.0, 0.0, 84.0 * 0.0);
    r.run(90);
    r.unlock();
    r.run(40);
    r.png("kai_home.png");
    // drawer via nav pill
    r.tap(540.0, 2400.0 - 80.0);
    r.run(30);
    r.png("kai_drawer.png");
    r.key(Key::Right);
    r.key(Key::Right);
    r.png("kai_drawer_focus.png");
    r.key(Key::Back);
    r.run(30);
    // settings, tab nav with D-pad
    r.sys.launch("settings", "", None);
    r.run(50);
    r.png("kai_settings.png");
    r.key(Key::Right);
    r.key(Key::Right);
    r.key(Key::Right);
    r.run(10);
    r.key(Key::Down);
    r.key(Key::Down);
    r.png("kai_settings_gestures.png");
    // N9 edge swipe mid-drag
    r.touch(0, 4.0, 1200.0, Phase::Down);
    r.run(1);
    for i in 1..=12 {
        r.touch(0, 4.0 + i as f32 * 14.0, 1200.0, Phase::Move);
        r.run(1);
    }
    r.png("kai_n9_back.png");
    r.touch(0, 4.0 + 12.0 * 14.0, 1200.0, Phase::Up);
    r.run(40);
    r.sys.launch("browser", "", None);
    r.run(40);
    r.sys.launch("gallery", "", None);
    r.run(40);
    // recents from the right edge
    r.swipe(1078.0, 1200.0, 500.0, 1200.0, 12);
    r.run(30);
    r.png("kai_recents.png");
}

/// Launches every built-in app inside the KaiOS chrome, pokes it with keys, and writes build/shots/app_*.png.
#[test]
fn kaios_apps() {
    let mut r = Rig::new(1080, 2400);
    r.sys.set_density(2.75);
    r.sys.set_insets(84.0, 0.0, 0.0, 0.0);
    r.run(90);
    r.unlock();
    r.run(30);
    let apps = ["files", "store", "music", "media", "gallery", "installer", "calculator", "snake", "blocks", "clocknotes", "2048", "chess", "ludo", "cards", "browser"];
    for id in apps {
        r.sys.launch(id, "", None);
        r.run(45);
        if id == "snake" || id == "blocks" {
            r.key(Key::Right);
            r.run(20);
        }
        if id == "calculator" {
            for c in [Key::Char('7'), Key::Char('*'), Key::Char('6'), Key::Char('=')] {
                r.key(c);
            }
        }
        r.png(&format!("app_{}.png", id));
        r.key(Key::Back);
        r.run(30);
        r.key(Key::Home);
        r.run(20);
    }
}

/// Host-assisted HTTP: the rich KREQ/KRES wire format carries method, headers, status, final URL and content type.
#[test]
fn browser_search_and_rich_host_http() {
    let mut r = Rig::new(1080, 2400);
    r.sys.set_density(2.75);
    r.sys.set_insets(84.0, 0.0, 0.0, 0.0);
    {
        let mut h = r.hal.borrow_mut();
        h.http_enabled = true;
        h.http_handler = Some(Box::new(|wire: &str| {
            eprintln!("HOST GOT: {:?}", wire.lines().take(4).collect::<Vec<_>>());
            let page = "<html><head><title>Results</title></head><body><h1>Search results</h1><p>KiteOS wire ok</p><a href=\"/next\">Next page</a></body></html>";
            let mut out = b"KRES\n200\nhttps://example.test/final/\nContent-Type: text/html; charset=utf-8\n\n".to_vec();
            out.extend_from_slice(page.as_bytes());
            Ok(out)
        }));
    }
    r.run(90);
    r.unlock();
    r.run(30);
    r.sys.launch("browser", "{\"url\":\"https://example.test/start\"}", None);
    r.run(120);
    r.png("browser_wire.png");
}
