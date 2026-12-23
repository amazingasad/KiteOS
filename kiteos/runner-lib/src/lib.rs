//! Role: KiteRunner native engine — loads a KiteOS ROM ZIP and runs the shared `kite-core` OS on the virtual HAL (C ABI for the JNI shim).
//! All kite_* functions must be called from ONE thread (the Kotlin engine thread).
#![allow(clippy::missing_safety_doc)]

#[path = "../../romtool/src/sha256.rs"]
mod sha256;
#[path = "../../romtool/src/zipw.rs"]
mod zipw;

use kite_core::gfx::Surface;
use kite_core::hal::{Hal, HttpResult, VirtualHal};
use kite_core::input::{InputEvent, Key, KeyEvent, Phase, TouchEvent};
use kite_core::shell::System;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

// ------------------------------------------------------------------ ROM parsing

pub struct RomInfo {
    pub kind: String,
    pub version: String,
    pub has_kernel: bool,
    pub has_bootimg: bool,
    pub system: Vec<u8>,
    pub files: usize,
    pub apps: usize,
    pub size_kfs: usize,
}

fn json_field(j: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\"", key);
    let i = j.find(&pat)? + pat.len();
    let rest = j[i..].trim_start().strip_prefix(':')?.trim_start();
    if let Some(r) = rest.strip_prefix('"') {
        Some(r[..r.find('"')?].to_string())
    } else {
        let end = rest.find(|c: char| c == ',' || c == '}' || c == '\n').unwrap_or(rest.len());
        Some(rest[..end].trim().to_string())
    }
}

/// Accepts the ROM ZIP itself, a deflate-recompressed copy, or a ZIP that merely wraps the ROM ZIP
/// (what the GitHub Actions "download artifact" button produces).
pub fn inspect_rom(zip: &[u8]) -> Result<RomInfo, String> {
    inspect_rom_depth(zip, 0)
}

fn inspect_rom_depth(zip: &[u8], depth: u32) -> Result<RomInfo, String> {
    let files = zipw::read(zip).map_err(|e| format!("not a valid ZIP: {}", e))?;
    if depth < 2 && !files.iter().any(|(n, _)| n == "kiteos/rom.json") {
        if let Some((_, inner)) = files.iter().find(|(n, _)| n.to_lowercase().ends_with(".zip")) {
            return inspect_rom_depth(inner, depth + 1);
        }
    }
    let count = files.len();
    let map: BTreeMap<String, Vec<u8>> = files.into_iter().collect();
    let rj = map.get("kiteos/rom.json").ok_or("this ZIP has no kiteos/rom.json (not a KiteOS ROM)")?;
    let j = String::from_utf8_lossy(rj).to_string();
    if json_field(&j, "name").as_deref() != Some("KiteOS") {
        return Err("rom.json is not a KiteOS manifest".into());
    }
    if json_field(&j, "arch").as_deref() != Some("aarch64") {
        return Err("unexpected ROM architecture".into());
    }
    let sys = map.get("kiteos/system.kfs").ok_or("ROM has no kiteos/system.kfs")?;
    let want = json_field(&j[j.find("\"system\"").unwrap_or(0)..], "sha256").unwrap_or_default();
    let got = sha256::hex(sys);
    if want != got {
        return Err(format!("system.kfs checksum mismatch (ROM damaged?): expected {}, got {}", &want[..want.len().min(12)], &got[..12]));
    }
    let img = kite_core::fs::KfsImage::parse(sys.clone())?;
    img.verify()?;
    let apps = img.paths().filter(|p| p.ends_with("/manifest.json") && p.starts_with("/apps/")).count();
    Ok(RomInfo {
        kind: json_field(&j, "kind").unwrap_or_else(|| "full".into()),
        version: json_field(&j, "version").unwrap_or_else(|| "?".into()),
        has_kernel: map.contains_key("kiteos/kernel.img"),
        has_bootimg: map.contains_key("kiteos/boot.img"),
        system: sys.clone(),
        files: count,
        apps,
        size_kfs: sys.len(),
    })
}

// ------------------------------------------------------------------ HAL wrapper

struct Shared {
    hal: Rc<RefCell<VirtualHal>>,
    storage_dirty: Rc<Cell<bool>>,
}
impl Hal for Shared {
    fn name(&self) -> &str {
        "virtual (KiteRunner)"
    }
    fn display_size(&self) -> (i32, i32) {
        self.hal.borrow().display_size()
    }
    fn present(&mut self, f: &Surface) {
        self.hal.borrow_mut().present(f)
    }
    fn poll_input(&mut self, o: &mut Vec<InputEvent>) {
        self.hal.borrow_mut().poll_input(o)
    }
    fn now_ms(&self) -> u64 {
        self.hal.borrow().now_ms()
    }
    fn unix_secs(&self) -> u64 {
        self.hal.borrow().unix_secs()
    }
    fn log(&mut self, l: &str) {
        self.hal.borrow_mut().log(l)
    }
    fn audio_write(&mut self, s: &[i16]) -> usize {
        self.hal.borrow_mut().audio_write(s)
    }
    fn audio_space(&self) -> usize {
        self.hal.borrow().audio_space()
    }
    fn storage_read(&mut self) -> Option<Vec<u8>> {
        self.hal.borrow_mut().storage_read()
    }
    fn storage_write(&mut self, d: &[u8]) {
        self.hal.borrow_mut().storage_write(d);
        self.storage_dirty.set(true);
    }
    fn net_mac(&self) -> Option<[u8; 6]> {
        self.hal.borrow().net_mac()
    }
    fn net_send(&mut self, f: &[u8]) {
        self.hal.borrow_mut().net_send(f)
    }
    fn net_recv(&mut self) -> Option<Vec<u8>> {
        self.hal.borrow_mut().net_recv()
    }
    fn host_http_begin(&mut self, u: &str) -> Option<u32> {
        self.hal.borrow_mut().host_http_begin(u)
    }
    fn host_http_poll(&mut self) -> Vec<(u32, HttpResult)> {
        self.hal.borrow_mut().host_http_poll()
    }
    fn battery(&self) -> (u8, bool) {
        self.hal.borrow().battery()
    }
    fn host_http_available(&self) -> bool {
        self.hal.borrow().host_http_available()
    }
    fn vibrate(&mut self, m: u32) {
        self.hal.borrow_mut().vibrate(m)
    }
    fn set_brightness(&mut self, p: u8) {
        self.hal.borrow_mut().set_brightness(p)
    }
    fn request_power(&mut self, r: bool) {
        self.hal.borrow_mut().request_power(r)
    }
    fn host_export(&mut self, n: &str, d: &[u8]) {
        self.hal.borrow_mut().host_export(n, d)
    }
}

pub struct Instance {
    hal: Rc<RefCell<VirtualHal>>,
    storage_dirty: Rc<Cell<bool>>,
    sys: System,
    last_vibrations: u32,
    pending_log: Vec<u8>,
}

thread_local! {
    static LAST_ERR: RefCell<String> = const { RefCell::new(String::new()) };
}
fn set_err(e: impl Into<String>) {
    LAST_ERR.with(|l| *l.borrow_mut() = e.into());
}

fn slice<'a>(p: *const u8, n: i32) -> &'a [u8] {
    if p.is_null() || n <= 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(p, n as usize) }
    }
}
fn out_bytes(src: &[u8], out: *mut u8, cap: i32) -> i32 {
    if out.is_null() || cap <= 0 {
        return 0;
    }
    let n = src.len().min(cap as usize);
    unsafe { std::ptr::copy_nonoverlapping(src.as_ptr(), out, n) };
    n as i32
}
fn inst<'a>(p: *mut Instance) -> Option<&'a mut Instance> {
    unsafe { p.as_mut() }
}

fn esc(s: &str) -> String {
    s.chars().flat_map(|c| if c == '"' || c == '\\' { vec!['\\', c] } else if c == '\n' { vec![' '] } else { vec![c] }).collect()
}

// ------------------------------------------------------------------ C ABI

/// Validate a ROM ZIP. Writes a small JSON summary and returns its length.
#[no_mangle]
pub unsafe extern "C" fn kite_rom_inspect(data: *const u8, len: i32, out: *mut u8, cap: i32) -> i32 {
    let j = match inspect_rom(slice(data, len)) {
        Ok(r) => format!(
            "{{\"ok\":true,\"kind\":\"{}\",\"version\":\"{}\",\"kernel\":{},\"bootimg\":{},\"files\":{},\"apps\":{},\"systemBytes\":{}}}",
            esc(&r.kind), esc(&r.version), r.has_kernel, r.has_bootimg, r.files, r.apps, r.size_kfs
        ),
        Err(e) => format!("{{\"ok\":false,\"error\":\"{}\"}}", esc(&e)),
    };
    out_bytes(j.as_bytes(), out, cap)
}

/// Create a running KiteOS instance from a ROM ZIP. `storage` is an optional saved user-data snapshot.
#[no_mangle]
pub unsafe extern "C" fn kite_create(zip: *const u8, zip_len: i32, w: i32, h: i32, storage: *const u8, storage_len: i32, online: i32) -> *mut Instance {
    let info = match inspect_rom(slice(zip, zip_len)) {
        Ok(i) => i,
        Err(e) => {
            set_err(e);
            return std::ptr::null_mut();
        }
    };
    let (w, h) = (w.clamp(240, 2160), h.clamp(240, 2160));
    let mut vh = VirtualHal::new(w, h);
    vh.http_enabled = online != 0;
    vh.has_nic = false;
    let st = slice(storage, storage_len);
    if !st.is_empty() {
        vh.storage = Some(st.to_vec());
    }
    let hal = Rc::new(RefCell::new(vh));
    let dirty = Rc::new(Cell::new(false));
    match System::new(Box::new(Shared { hal: hal.clone(), storage_dirty: dirty.clone() }), info.system) {
        Ok(sys) => Box::into_raw(Box::new(Instance { hal, storage_dirty: dirty, sys, last_vibrations: 0, pending_log: Vec::new() })),
        Err(e) => {
            set_err(e);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_last_error(out: *mut u8, cap: i32) -> i32 {
    LAST_ERR.with(|l| out_bytes(l.borrow().as_bytes(), out, cap))
}

#[no_mangle]
pub unsafe extern "C" fn kite_destroy(p: *mut Instance) {
    if !p.is_null() {
        drop(Box::from_raw(p));
    }
}

/// Run one frame at wall-clock `now_ms`. Returns 1 when a new frame was presented.
#[no_mangle]
pub unsafe extern "C" fn kite_step(p: *mut Instance, now_ms: i64) -> i32 {
    let Some(i) = inst(p) else { return 0 };
    i.hal.borrow_mut().clock_ms = now_ms.max(0) as u64;
    i.sys.frame() as i32
}

#[no_mangle]
pub unsafe extern "C" fn kite_size(p: *mut Instance, w: *mut i32, h: *mut i32) {
    if let Some(i) = inst(p) {
        let hh = i.hal.borrow();
        *w = hh.w;
        *h = hh.h;
    }
}

/// Copy the last presented frame as RGBA bytes (Android ARGB_8888 bitmap memory order).
#[no_mangle]
pub unsafe extern "C" fn kite_blit(p: *mut Instance, dst: *mut u32, stride_px: i32) {
    let Some(i) = inst(p) else { return };
    let hh = i.hal.borrow();
    let (w, h) = (hh.w as usize, hh.h as usize);
    for y in 0..h {
        let row = dst.add(y * stride_px as usize);
        let src = &hh.frame[y * w..(y + 1) * w];
        for (x, px) in src.iter().enumerate() {
            let v = *px;
            // 0xAARRGGBB -> bytes R,G,B,A (little-endian u32 0xAABBGGRR)
            *row.add(x) = 0xFF00_0000 | ((v & 0xFF) << 16) | (v & 0xFF00) | ((v >> 16) & 0xFF);
        }
    }
}

/// phase: 0 down, 1 move, 2 up, 3 cancel.
#[no_mangle]
pub unsafe extern "C" fn kite_touch(p: *mut Instance, id: i32, x: f32, y: f32, phase: i32, t_ms: i64) {
    let Some(i) = inst(p) else { return };
    let phase = match phase {
        0 => Phase::Down,
        1 => Phase::Move,
        2 => Phase::Up,
        _ => Phase::Cancel,
    };
    i.hal.borrow_mut().push_input(InputEvent::Touch(TouchEvent { id: id as u32, x, y, phase, t_ms: t_ms.max(0) as u64 }));
}

/// kind 0: Android KeyEvent keycode. kind 1: Unicode code point (typed text).
#[no_mangle]
pub unsafe extern "C" fn kite_key(p: *mut Instance, kind: i32, value: i32, pressed: i32) {
    let Some(i) = inst(p) else { return };
    let key = if kind == 1 {
        char::from_u32(value as u32).map(Key::Char)
    } else {
        match value {
            3 => Some(Key::Home),
            4 => Some(Key::Back),
            19 => Some(Key::Up),
            20 => Some(Key::Down),
            21 => Some(Key::Left),
            22 => Some(Key::Right),
            61 => Some(Key::Tab),
            62 => Some(Key::Char(' ')),
            66 => Some(Key::Enter),
            67 => Some(Key::Backspace),
            82 => Some(Key::Menu),
            7..=16 => Some(Key::Char((b'0' + (value - 7) as u8) as char)),
            29..=54 => Some(Key::Char((b'a' + (value - 29) as u8) as char)),
            _ => None,
        }
    };
    if let Some(k) = key {
        i.hal.borrow_mut().push_input(InputEvent::Key(KeyEvent { key: k, pressed: pressed != 0 }));
    }
}

/// Pull up to `max_frames` stereo frames (i16 interleaved, 48 kHz). Returns frames written.
#[no_mangle]
pub unsafe extern "C" fn kite_audio_read(p: *mut Instance, out: *mut i16, max_frames: i32) -> i32 {
    let Some(i) = inst(p) else { return 0 };
    let mut hh = i.hal.borrow_mut();
    let n = ((hh.audio_out.len() / 2) as i32).min(max_frames).max(0) as usize;
    for k in 0..n * 2 {
        *out.add(k) = hh.audio_out.pop_front().unwrap_or(0);
    }
    n as i32
}

/// Next pending host-assisted HTTP request: returns URL length (or -1), writes job id.
#[no_mangle]
pub unsafe extern "C" fn kite_http_next(p: *mut Instance, id_out: *mut u32, buf: *mut u8, cap: i32) -> i32 {
    let Some(i) = inst(p) else { return -1 };
    let mut hh = i.hal.borrow_mut();
    if hh.http_jobs.is_empty() {
        return -1;
    }
    let (id, url) = hh.http_jobs.remove(0);
    *id_out = id;
    out_bytes(url.as_bytes(), buf, cap)
}

/// Complete a job. ok=1: `data` is the body; ok=0: `data` is an error message.
#[no_mangle]
pub unsafe extern "C" fn kite_http_done(p: *mut Instance, id: u32, data: *const u8, len: i32, ok: i32) {
    let Some(i) = inst(p) else { return };
    let d = slice(data, len).to_vec();
    let r: HttpResult = if ok != 0 { Ok(d) } else { Err(String::from_utf8_lossy(&d).to_string()) };
    i.hal.borrow_mut().http_done.push((id, r));
}

#[no_mangle]
pub unsafe extern "C" fn kite_set_online(p: *mut Instance, online: i32) {
    if let Some(i) = inst(p) {
        i.hal.borrow_mut().http_enabled = online != 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_set_battery(p: *mut Instance, pct: i32, charging: i32) {
    if let Some(i) = inst(p) {
        let mut h = i.hal.borrow_mut();
        h.battery_pct = pct.clamp(0, 100) as u8;
        h.charging = charging != 0;
    }
}

/// Safe-area insets in physical pixels of the virtual display (cutout, system bars).
#[no_mangle]
pub unsafe extern "C" fn kite_set_insets(p: *mut Instance, top: f32, right: f32, bottom: f32, left: f32) {
    if let Some(i) = inst(p) {
        i.sys.set_insets(top, right, bottom, left);
    }
}

/// Host display density (virtual pixels per dp).
#[no_mangle]
pub unsafe extern "C" fn kite_set_density(p: *mut Instance, density: f32) {
    if let Some(i) = inst(p) {
        i.sys.set_density(density);
    }
}

/// Copy a host file into the OS storage (e.g. "/home/Downloads/photo.jpg"). Returns 1 on success.
/// Only /home and /media are writable from the host; parent folders are created.
#[no_mangle]
pub unsafe extern "C" fn kite_push_file(p: *mut Instance, path: *const u8, path_len: i32, data: *const u8, len: i32) -> i32 {
    let Some(i) = inst(p) else { return 0 };
    if path.is_null() || path_len <= 0 || len < 0 || (len > 0 && data.is_null()) {
        return 0;
    }
    let path = String::from_utf8_lossy(core::slice::from_raw_parts(path, path_len as usize)).to_string();
    let norm = kite_core::fs::normalize(&path);
    if !(norm.starts_with("/home/") || norm.starts_with("/media/")) {
        return 0;
    }
    let bytes: &[u8] = if len == 0 { &[] } else { core::slice::from_raw_parts(data, len as usize) };
    let mut s = i.sys.sys.borrow_mut();
    if let Some(slash) = norm.rfind('/') {
        if slash > 0 {
            s.vfs.mkdir(&norm[..slash]);
        }
    }
    let ok = s.vfs.write(&norm, bytes).is_ok();
    drop(s);
    if ok {
        i.storage_dirty.set(true);
    }
    ok as i32
}

/// Size in bytes of an OS file, or -1 when it does not exist.
#[no_mangle]
pub unsafe extern "C" fn kite_file_size(p: *mut Instance, path: *const u8, path_len: i32) -> i32 {
    let Some(i) = inst(p) else { return -1 };
    if path.is_null() || path_len <= 0 {
        return -1;
    }
    let path = String::from_utf8_lossy(core::slice::from_raw_parts(path, path_len as usize)).to_string();
    i.sys.sys.borrow().vfs.read(&path).map(|d| d.len() as i32).unwrap_or(-1)
}

/// Copy an OS file into `buf`. Returns the number of bytes copied or -1.
#[no_mangle]
pub unsafe extern "C" fn kite_read_file(p: *mut Instance, path: *const u8, path_len: i32, buf: *mut u8, cap: i32) -> i32 {
    let Some(i) = inst(p) else { return -1 };
    if path.is_null() || path_len <= 0 || buf.is_null() || cap <= 0 {
        return -1;
    }
    let path = String::from_utf8_lossy(core::slice::from_raw_parts(path, path_len as usize)).to_string();
    match i.sys.sys.borrow().vfs.read(&path) {
        Some(d) if d.len() <= cap as usize => {
            core::ptr::copy_nonoverlapping(d.as_ptr(), buf, d.len());
            d.len() as i32
        }
        _ => -1,
    }
}

/// Force the OS to flush user data to the host now (used for snapshots).
#[no_mangle]
pub unsafe extern "C" fn kite_flush(p: *mut Instance) {
    if let Some(i) = inst(p) {
        i.sys.flush_storage();
    }
}

/// Size of pending user-data snapshot (0 = nothing new).
#[no_mangle]
pub unsafe extern "C" fn kite_storage_size(p: *mut Instance) -> i32 {
    let Some(i) = inst(p) else { return 0 };
    if !i.storage_dirty.get() {
        return 0;
    }
    i.hal.borrow().storage.as_ref().map(|s| s.len() as i32).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn kite_storage_copy(p: *mut Instance, out: *mut u8, cap: i32) -> i32 {
    let Some(i) = inst(p) else { return 0 };
    let hh = i.hal.borrow();
    let Some(s) = hh.storage.as_ref() else { return 0 };
    if (s.len() as i32) > cap {
        return -1;
    }
    i.storage_dirty.set(false);
    out_bytes(s, out, cap)
}

/// Drain log lines (newline separated).
#[no_mangle]
pub unsafe extern "C" fn kite_take_log(p: *mut Instance, out: *mut u8, cap: i32) -> i32 {
    let Some(i) = inst(p) else { return 0 };
    {
        let mut hh = i.hal.borrow_mut();
        for l in hh.log_lines.drain(..) {
            i.pending_log.extend_from_slice(l.as_bytes());
            i.pending_log.push(b'\n');
        }
    }
    // hand out whole lines only, so UTF-8 sequences are never cut
    let limit = (cap.max(0) as usize).min(i.pending_log.len());
    let cut = match i.pending_log[..limit].iter().rposition(|&b| b == b'\n') {
        Some(p) => p + 1,
        None if limit == i.pending_log.len() => limit,
        None => 0,
    };
    let n = out_bytes(&i.pending_log[..cut], out, cap);
    i.pending_log.drain(..n as usize);
    n
}

/// 0 none, 1 power off, 2 reboot. Clears the request.
#[no_mangle]
pub unsafe extern "C" fn kite_take_power(p: *mut Instance) -> i32 {
    let Some(i) = inst(p) else { return 0 };
    match i.hal.borrow_mut().power_request.take() {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    }
}

/// Number of vibrate requests since the last call.
#[no_mangle]
pub unsafe extern "C" fn kite_take_vibrations(p: *mut Instance) -> i32 {
    let Some(i) = inst(p) else { return 0 };
    let v = i.hal.borrow().vibrations;
    let d = v.saturating_sub(i.last_vibrations);
    i.last_vibrations = v;
    d as i32
}

#[no_mangle]
pub unsafe extern "C" fn kite_brightness(p: *mut Instance) -> i32 {
    inst(p).map(|i| i.hal.borrow().brightness as i32).unwrap_or(80)
}

/// Next exported file (screenshots). Returns data length, -1 when none, -2 if `data` is too small (not consumed).
#[no_mangle]
pub unsafe extern "C" fn kite_take_export(p: *mut Instance, name: *mut u8, name_cap: i32, data: *mut u8, data_cap: i32) -> i32 {
    let Some(i) = inst(p) else { return -1 };
    let mut hh = i.hal.borrow_mut();
    if hh.exports.is_empty() {
        return -1;
    }
    if hh.exports[0].1.len() as i32 > data_cap {
        return -2;
    }
    let (n, d) = hh.exports.remove(0);
    out_bytes(n.as_bytes(), name, name_cap - 1);
    *name.add(n.len().min(name_cap as usize - 1)) = 0;
    out_bytes(&d, data, data_cap)
}

#[no_mangle]
pub unsafe extern "C" fn kite_screenshot(p: *mut Instance) {
    if let Some(i) = inst(p) {
        i.sys.screenshot();
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_lock(p: *mut Instance) {
    if let Some(i) = inst(p) {
        i.sys.lock();
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_launch(p: *mut Instance, id: *const u8, len: i32) -> i32 {
    let Some(i) = inst(p) else { return 0 };
    let id = String::from_utf8_lossy(slice(id, len)).to_string();
    i.sys.launch(&id, "", None) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_fields() {
        let j = "{\"name\": \"KiteOS\", \"system\": {\"sha256\": \"abc\"}, \"n\": 5}";
        assert_eq!(json_field(j, "name").as_deref(), Some("KiteOS"));
        assert_eq!(json_field(j, "sha256").as_deref(), Some("abc"));
        assert_eq!(json_field(j, "n").as_deref(), Some("5"));
    }

    #[test]
    fn rejects_garbage() {
        assert!(inspect_rom(b"hello").is_err());
    }
}
