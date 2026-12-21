//! Hardware Abstraction Layer. One trait, two backends:
//!   * `VirtualHal` (here)         — used by KiteRunner (Android) and by host tests
//!   * `HwHal`  (kernel/src/hal_hw.rs) — real ARM64 platform: framebuffer, virtio/touch, timer
//! Everything above this trait (compositor, shell, apps) is identical in both.
use crate::gfx::Surface;
use crate::input::InputEvent;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub type HttpResult = Result<Vec<u8>, String>;

pub trait Hal {
    fn name(&self) -> &str;
    /// Native pixel size of the panel.
    fn display_size(&self) -> (i32, i32);
    /// Push a finished frame to the panel / host window.
    fn present(&mut self, frame: &Surface);
    /// Drain pending input events (touch + keys).
    fn poll_input(&mut self, out: &mut Vec<InputEvent>);
    /// Monotonic milliseconds.
    fn now_ms(&self) -> u64;
    /// Seconds since the Unix epoch (wall clock), 0 if unknown.
    fn unix_secs(&self) -> u64;
    fn log(&mut self, line: &str);
    /// Queue interleaved stereo i16 @ 48 kHz. Returns frames accepted.
    fn audio_write(&mut self, samples: &[i16]) -> usize;
    /// Frames of room in the audio queue.
    fn audio_space(&self) -> usize;
    /// Persistent storage for the writable overlay (single blob).
    fn storage_read(&mut self) -> Option<Vec<u8>>;
    fn storage_write(&mut self, data: &[u8]);
    /// Raw Ethernet frames. `net_mac` is None when no NIC is present.
    fn net_mac(&self) -> Option<[u8; 6]>;
    fn net_send(&mut self, frame: &[u8]);
    fn net_recv(&mut self) -> Option<Vec<u8>>;
    /// Optional host-assisted HTTP (virtual backend). Returns a job id.
    fn host_http_begin(&mut self, _url: &str) -> Option<u32> {
        None
    }
    fn host_http_poll(&mut self) -> Vec<(u32, HttpResult)> {
        Vec::new()
    }
    fn battery(&self) -> (u8, bool);
    /// True when the platform can fetch URLs on the guest's behalf (host-assisted HTTP/HTTPS).
    fn host_http_available(&self) -> bool {
        false
    }
    fn vibrate(&mut self, _ms: u32) {}
    fn set_brightness(&mut self, _pct: u8) {}
    /// Ask the platform to power off / reboot (virtual backend just records it).
    fn request_power(&mut self, _reboot: bool) {}
    /// Save a file to the host (screenshots): virtual backend stores in `host_files`.
    fn host_export(&mut self, _name: &str, _data: &[u8]) {}
}

/// Software-only device used by KiteRunner and by tests.
pub struct VirtualHal {
    pub w: i32,
    pub h: i32,
    pub frame: Vec<u32>,
    pub frames_presented: u64,
    pub input: VecDeque<InputEvent>,
    pub clock_ms: u64,
    pub unix: u64,
    pub log_lines: Vec<String>,
    pub audio_out: VecDeque<i16>,
    pub audio_cap_frames: usize,
    pub storage: Option<Vec<u8>>,
    pub net_tx: VecDeque<Vec<u8>>,
    pub net_rx: VecDeque<Vec<u8>>,
    pub has_nic: bool,
    pub http_jobs: Vec<(u32, String)>,
    pub http_done: Vec<(u32, HttpResult)>,
    pub http_enabled: bool,
    pub http_next: u32,
    pub http_handler: Option<Box<dyn FnMut(&str) -> HttpResult>>,
    pub battery_pct: u8,
    pub charging: bool,
    pub vibrations: u32,
    pub brightness: u8,
    pub power_request: Option<bool>,
    pub exports: Vec<(String, Vec<u8>)>,
}

impl VirtualHal {
    pub fn new(w: i32, h: i32) -> VirtualHal {
        VirtualHal {
            w,
            h,
            frame: alloc::vec![0xFF00_0000; (w * h) as usize],
            frames_presented: 0,
            input: VecDeque::new(),
            clock_ms: 0,
            unix: 1_767_225_600,
            log_lines: Vec::new(),
            audio_out: VecDeque::new(),
            audio_cap_frames: 48_000,
            storage: None,
            net_tx: VecDeque::new(),
            net_rx: VecDeque::new(),
            has_nic: false,
            http_jobs: Vec::new(),
            http_done: Vec::new(),
            http_enabled: false,
            http_next: 1,
            http_handler: None,
            battery_pct: 87,
            charging: false,
            vibrations: 0,
            brightness: 80,
            power_request: None,
            exports: Vec::new(),
        }
    }
    pub fn push_input(&mut self, e: InputEvent) {
        if self.input.len() < 1024 {
            self.input.push_back(e);
        }
    }
    pub fn advance(&mut self, ms: u64) {
        self.clock_ms += ms;
    }
}

impl Hal for VirtualHal {
    fn name(&self) -> &str {
        "virtual"
    }
    fn display_size(&self) -> (i32, i32) {
        (self.w, self.h)
    }
    fn present(&mut self, f: &Surface) {
        if f.px.len() == self.frame.len() {
            self.frame.copy_from_slice(&f.px);
        } else {
            self.w = f.w;
            self.h = f.h;
            self.frame = f.px.clone();
        }
        self.frames_presented += 1;
    }
    fn poll_input(&mut self, out: &mut Vec<InputEvent>) {
        while let Some(e) = self.input.pop_front() {
            out.push(e);
        }
    }
    fn now_ms(&self) -> u64 {
        self.clock_ms
    }
    fn unix_secs(&self) -> u64 {
        self.unix + self.clock_ms / 1000
    }
    fn log(&mut self, line: &str) {
        if self.log_lines.len() > 2000 {
            self.log_lines.drain(0..500);
        }
        self.log_lines.push(line.to_string());
    }
    fn audio_write(&mut self, samples: &[i16]) -> usize {
        let frames = samples.len() / 2;
        let room = self.audio_space();
        let n = frames.min(room);
        self.audio_out.extend(samples[..n * 2].iter().copied());
        n
    }
    fn audio_space(&self) -> usize {
        self.audio_cap_frames.saturating_sub(self.audio_out.len() / 2)
    }
    fn storage_read(&mut self) -> Option<Vec<u8>> {
        self.storage.clone()
    }
    fn storage_write(&mut self, data: &[u8]) {
        self.storage = Some(data.to_vec());
    }
    fn net_mac(&self) -> Option<[u8; 6]> {
        if self.has_nic {
            Some([0x52, 0x54, 0x4b, 0x49, 0x54, 0x45])
        } else {
            None
        }
    }
    fn net_send(&mut self, frame: &[u8]) {
        if self.net_tx.len() < 256 {
            self.net_tx.push_back(frame.to_vec());
        }
    }
    fn net_recv(&mut self) -> Option<Vec<u8>> {
        self.net_rx.pop_front()
    }
    fn host_http_begin(&mut self, url: &str) -> Option<u32> {
        if !self.http_enabled {
            return None;
        }
        let id = self.http_next;
        self.http_next += 1;
        if let Some(h) = self.http_handler.as_mut() {
            let r = h(url);
            self.http_done.push((id, r));
        } else {
            self.http_jobs.push((id, url.to_string()));
        }
        Some(id)
    }
    fn host_http_poll(&mut self) -> Vec<(u32, HttpResult)> {
        core::mem::take(&mut self.http_done)
    }
    fn battery(&self) -> (u8, bool) {
        (self.battery_pct, self.charging)
    }
    fn host_http_available(&self) -> bool {
        self.http_enabled
    }
    fn vibrate(&mut self, _ms: u32) {
        self.vibrations += 1;
    }
    fn set_brightness(&mut self, pct: u8) {
        self.brightness = pct;
    }
    fn request_power(&mut self, reboot: bool) {
        self.power_request = Some(reboot);
    }
    fn host_export(&mut self, name: &str, data: &[u8]) {
        if self.exports.len() < 16 {
            self.exports.push((name.to_string(), data.to_vec()));
        }
    }
}
