//! Role: the "real hardware" HAL backend — ramfb/simple framebuffer, virtio-input/net, generic timer, PSCI power.
use crate::{arch, timer, vnet::VNet};
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use kite_core::gfx::Surface;
use kite_core::hal::Hal;
use kite_core::input::{InputEvent, Phase, TouchEvent};

pub const W: i32 = 720;
pub const H: i32 = 720;

struct Global<T>(UnsafeCell<T>);
unsafe impl<T> Sync for Global<T> {}

static INPUT: Global<Option<VecDeque<InputEvent>>> = Global(UnsafeCell::new(None));
static NET: Global<Option<VNet>> = Global(UnsafeCell::new(None));

fn input_q() -> &'static mut VecDeque<InputEvent> {
    unsafe { (*INPUT.0.get()).get_or_insert_with(VecDeque::new) }
}
pub fn push(e: InputEvent) {
    let q = input_q();
    if q.len() < 1024 {
        q.push_back(e);
    }
}
pub fn push_touch(id: u32, x: f32, y: f32, phase: Phase) {
    push(InputEvent::Touch(TouchEvent { id, x, y, phase, t_ms: timer::now_ms() }));
}
pub fn set_net(n: VNet) {
    unsafe { *NET.0.get() = Some(n) };
}
fn net() -> Option<&'static mut VNet> {
    unsafe { (*NET.0.get()).as_mut() }
}

pub struct HwHal {
    fb: *mut u32,
    pub frames: u64,
}

impl HwHal {
    pub fn new(fb: *mut u32) -> HwHal {
        HwHal { fb, frames: 0 }
    }
}

impl Hal for HwHal {
    fn name(&self) -> &str {
        "hardware (aarch64 / simple-framebuffer)"
    }
    fn display_size(&self) -> (i32, i32) {
        (W, H)
    }
    fn present(&mut self, f: &Surface) {
        let n = f.px.len().min((W * H) as usize);
        unsafe { core::ptr::copy_nonoverlapping(f.px.as_ptr(), self.fb, n) };
        arch::dsb();
        self.frames += 1;
    }
    fn poll_input(&mut self, out: &mut Vec<InputEvent>) {
        let q = input_q();
        while let Some(e) = q.pop_front() {
            out.push(e);
        }
    }
    fn now_ms(&self) -> u64 {
        timer::now_ms()
    }
    fn unix_secs(&self) -> u64 {
        timer::unix_secs()
    }
    fn log(&mut self, line: &str) {
        kprintln!("[kite] {}", line);
    }
    fn audio_write(&mut self, samples: &[i16]) -> usize {
        // No audio controller is wired on the generic target: accept and drop (keeps timing honest).
        samples.len() / 2
    }
    fn audio_space(&self) -> usize {
        48_000
    }
    fn storage_read(&mut self) -> Option<Vec<u8>> {
        None
    }
    fn storage_write(&mut self, _data: &[u8]) {}
    fn net_mac(&self) -> Option<[u8; 6]> {
        net().map(|n| n.mac)
    }
    fn net_send(&mut self, frame: &[u8]) {
        if let Some(n) = net() {
            n.send(frame);
        }
    }
    fn net_recv(&mut self) -> Option<Vec<u8>> {
        net().and_then(|n| n.recv())
    }
    fn battery(&self) -> (u8, bool) {
        (100, true)
    }
    fn request_power(&mut self, reboot: bool) {
        kprintln!("KITEOS: power {}", if reboot { "reboot" } else { "off" });
        arch::psci(if reboot { arch::PSCI_RESET } else { arch::PSCI_OFF });
    }
    fn host_export(&mut self, name: &str, data: &[u8]) {
        let mut h: u32 = 0x811c_9dc5;
        for b in data {
            h = (h ^ *b as u32).wrapping_mul(16_777_619);
        }
        let s: String = name.chars().take(48).collect();
        kprintln!("KITEOS: export {} {} bytes fnv={:08x}", s, data.len(), h);
    }
}
