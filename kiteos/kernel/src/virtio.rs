//! Role: virtio-mmio transport (legacy v1 and modern v2) and split-virtqueue implementation.
use crate::{arch, mem};
use alloc::vec::Vec;
use core::ptr::{read_volatile, write_volatile};

pub const MMIO_BASE: usize = 0x0a00_0000;
pub const MMIO_STRIDE: usize = 0x200;
pub const MMIO_SLOTS: usize = 32;

const MAGIC: usize = 0x000;
const VERSION: usize = 0x004;
const DEVICE_ID: usize = 0x008;
const DEV_FEAT: usize = 0x010;
const DEV_FEAT_SEL: usize = 0x014;
const DRV_FEAT: usize = 0x020;
const DRV_FEAT_SEL: usize = 0x024;
const GUEST_PAGE: usize = 0x028;
const Q_SEL: usize = 0x030;
const Q_MAX: usize = 0x034;
const Q_NUM: usize = 0x038;
const Q_ALIGN: usize = 0x03c;
const Q_PFN: usize = 0x040;
const Q_READY: usize = 0x044;
const Q_NOTIFY: usize = 0x050;
const STATUS: usize = 0x070;
const Q_DESC_LO: usize = 0x080;
const Q_DESC_HI: usize = 0x084;
const Q_AVAIL_LO: usize = 0x090;
const Q_AVAIL_HI: usize = 0x094;
const Q_USED_LO: usize = 0x0a0;
const Q_USED_HI: usize = 0x0a4;
pub const CONFIG: usize = 0x100;

pub const F_VERSION_1: u64 = 1 << 32;
pub const DESC_WRITE: u16 = 2;

#[derive(Clone, Copy)]
pub struct Dev {
    pub base: usize,
    pub version: u32,
    pub id: u32,
}

impl Dev {
    pub fn r(&self, off: usize) -> u32 {
        unsafe { read_volatile((self.base + off) as *const u32) }
    }
    pub fn w(&self, off: usize, v: u32) {
        unsafe { write_volatile((self.base + off) as *mut u32, v) }
    }
    pub fn cfg_u8(&self, off: usize) -> u8 {
        unsafe { read_volatile((self.base + CONFIG + off) as *const u8) }
    }
    pub fn modern(&self) -> bool {
        self.version >= 2
    }

    /// Reset + feature negotiation. Returns the accepted feature set.
    pub fn begin(&self, want: u64) -> Result<u64, &'static str> {
        self.w(STATUS, 0);
        self.w(STATUS, 1);
        self.w(STATUS, 1 | 2);
        self.w(DEV_FEAT_SEL, 0);
        let mut f = self.r(DEV_FEAT) as u64;
        if self.modern() {
            self.w(DEV_FEAT_SEL, 1);
            f |= (self.r(DEV_FEAT) as u64) << 32;
        }
        let mut acc = f & want;
        if !self.modern() {
            acc &= 0xffff_ffff;
        } else if acc & F_VERSION_1 == 0 {
            return Err("device lacks VIRTIO_F_VERSION_1");
        }
        self.w(DRV_FEAT_SEL, 0);
        self.w(DRV_FEAT, acc as u32);
        if self.modern() {
            self.w(DRV_FEAT_SEL, 1);
            self.w(DRV_FEAT, (acc >> 32) as u32);
            self.w(STATUS, 1 | 2 | 8);
            if self.r(STATUS) & 8 == 0 {
                return Err("features rejected");
            }
        } else {
            self.w(GUEST_PAGE, 4096);
        }
        Ok(acc)
    }

    pub fn finish(&self) {
        let s = self.r(STATUS);
        self.w(STATUS, s | 4);
    }

    pub fn notify(&self, q: u32) {
        arch::dsb();
        self.w(Q_NOTIFY, q);
    }
}

pub fn scan() -> Vec<Dev> {
    let mut v = Vec::new();
    for i in 0..MMIO_SLOTS {
        let d0 = Dev { base: MMIO_BASE + i * MMIO_STRIDE, version: 0, id: 0 };
        if d0.r(MAGIC) != 0x7472_6976 {
            continue;
        }
        let id = d0.r(DEVICE_ID);
        if id == 0 {
            continue;
        }
        v.push(Dev { version: d0.r(VERSION), id, ..d0 });
    }
    v
}

#[repr(C)]
struct Desc {
    addr: u64,
    len: u32,
    flags: u16,
    next: u16,
}

pub struct Queue {
    pub n: u16,
    desc: *mut Desc,
    avail: *mut u16,
    used: *mut u8,
    last_used: u16,
    avail_idx: u16,
}

impl Queue {
    pub fn new(dev: &Dev, idx: u32, want: u16) -> Option<Queue> {
        dev.w(Q_SEL, idx);
        let max = dev.r(Q_MAX) as u16;
        if max == 0 {
            return None;
        }
        let n = want.min(max);
        let desc_sz = 16 * n as usize;
        let avail_sz = 6 + 2 * n as usize;
        let used_off = (desc_sz + avail_sz + 4095) & !4095;
        let total = used_off + 6 + 8 * n as usize;
        let base = mem::alloc_dma((total + 4095) & !4095, 4096) as usize;
        dev.w(Q_NUM, n as u32);
        if dev.modern() {
            let (d, a, u) = (base as u64, (base + desc_sz) as u64, (base + used_off) as u64);
            dev.w(Q_DESC_LO, d as u32);
            dev.w(Q_DESC_HI, (d >> 32) as u32);
            dev.w(Q_AVAIL_LO, a as u32);
            dev.w(Q_AVAIL_HI, (a >> 32) as u32);
            dev.w(Q_USED_LO, u as u32);
            dev.w(Q_USED_HI, (u >> 32) as u32);
            dev.w(Q_READY, 1);
        } else {
            dev.w(Q_ALIGN, 4096);
            dev.w(Q_PFN, (base / 4096) as u32);
        }
        Some(Queue {
            n,
            desc: base as *mut Desc,
            avail: (base + desc_sz) as *mut u16,
            used: (base + used_off) as *mut u8,
            last_used: 0,
            avail_idx: 0,
        })
    }

    pub fn set_desc(&mut self, i: u16, addr: usize, len: u32, flags: u16) {
        unsafe {
            let d = self.desc.add(i as usize);
            write_volatile(d, Desc { addr: addr as u64, len, flags, next: 0 });
        }
    }

    /// Make descriptor `i` available to the device.
    pub fn push(&mut self, i: u16) {
        unsafe {
            let slot = (self.avail_idx % self.n) as usize;
            write_volatile(self.avail.add(2 + slot), i);
            arch::dsb();
            self.avail_idx = self.avail_idx.wrapping_add(1);
            write_volatile(self.avail.add(1), self.avail_idx);
        }
        arch::dsb();
    }

    /// Next completed descriptor chain: (descriptor id, bytes written).
    pub fn pop_used(&mut self) -> Option<(u16, u32)> {
        unsafe {
            let idx = read_volatile(self.used.add(2) as *const u16);
            arch::dsb();
            if idx == self.last_used {
                return None;
            }
            let slot = (self.last_used % self.n) as usize;
            let e = self.used.add(4 + slot * 8);
            let id = read_volatile(e as *const u32) as u16;
            let len = read_volatile(e.add(4) as *const u32);
            self.last_used = self.last_used.wrapping_add(1);
            Some((id, len))
        }
    }
}
