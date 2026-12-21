//! Role: QEMU fw_cfg (MMIO) driver and ramfb framebuffer setup — the "simple framebuffer" display path.
use crate::{arch, mem};
use core::ptr::{read_volatile, write_volatile};

const FW: usize = 0x0902_0000;

fn select(s: u16) {
    unsafe { write_volatile((FW + 8) as *mut u16, s.to_be()) };
}
fn byte() -> u8 {
    unsafe { read_volatile(FW as *const u8) }
}
fn be16() -> u16 {
    ((byte() as u16) << 8) | byte() as u16
}
fn be32() -> u32 {
    ((be16() as u32) << 16) | be16() as u32
}

pub fn present() -> bool {
    select(0);
    let sig = [byte(), byte(), byte(), byte()];
    &sig == b"QEMU"
}

fn find_file(name: &str) -> Option<u16> {
    select(0x19);
    let count = be32();
    let mut found = None;
    for _ in 0..count {
        let _size = be32();
        let sel = be16();
        let _res = be16();
        let mut nm = [0u8; 56];
        for b in nm.iter_mut() {
            *b = byte();
        }
        let end = nm.iter().position(|&c| c == 0).unwrap_or(56);
        if &nm[..end] == name.as_bytes() {
            found = Some(sel);
        }
    }
    found
}

#[repr(C)]
struct Dma {
    control: u32,
    length: u32,
    address: u64,
}

fn dma_write(sel: u16, data: &[u8]) -> bool {
    let buf = mem::alloc_dma(data.len().max(16), 16);
    let d = mem::alloc_dma(core::mem::size_of::<Dma>(), 16) as *mut Dma;
    unsafe {
        core::ptr::copy_nonoverlapping(data.as_ptr(), buf, data.len());
        let ctrl: u32 = ((sel as u32) << 16) | 0x08 | 0x10; // WRITE | SELECT
        write_volatile(&mut (*d).control, ctrl.to_be());
        write_volatile(&mut (*d).length, (data.len() as u32).to_be());
        write_volatile(&mut (*d).address, (buf as u64).to_be());
        arch::dsb();
        let a = d as u64;
        write_volatile((FW + 16) as *mut u32, ((a >> 32) as u32).to_be());
        write_volatile((FW + 20) as *mut u32, (a as u32).to_be());
        let mut spins = 0u32;
        loop {
            let c = u32::from_be(read_volatile(&(*d).control));
            if c == 0 {
                return true;
            }
            if c & 1 != 0 || spins > 5_000_000 {
                return false;
            }
            spins += 1;
        }
    }
}

/// Configure ramfb at a framebuffer in guest RAM (XRGB8888, matches kite-core's 0xAARRGGBB).
pub fn init_ramfb(fb: *mut u32, w: u32, h: u32) -> bool {
    if !present() {
        return false;
    }
    let Some(sel) = find_file("etc/ramfb") else { return false };
    let mut cfg = [0u8; 28];
    cfg[0..8].copy_from_slice(&(fb as u64).to_be_bytes());
    cfg[8..12].copy_from_slice(&0x3432_5258u32.to_be_bytes()); // 'XR24'
    cfg[12..16].copy_from_slice(&0u32.to_be_bytes());
    cfg[16..20].copy_from_slice(&w.to_be_bytes());
    cfg[20..24].copy_from_slice(&h.to_be_bytes());
    cfg[24..28].copy_from_slice(&(w * 4).to_be_bytes());
    dma_write(sel, &cfg)
}
