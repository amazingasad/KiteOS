//! Role: virtio-net driver — raw Ethernet frames for the kite-core TCP/IP stack.
use crate::mem;
use crate::virtio::{Dev, Queue, DESC_WRITE, F_VERSION_1};
use alloc::vec::Vec;

const BUF: usize = 2048;
const N: u16 = 32;

pub struct VNet {
    dev: Dev,
    rx: Queue,
    tx: Queue,
    rx_buf: usize,
    tx_buf: usize,
    tx_free: Vec<u16>,
    hdr: usize,
    pub mac: [u8; 6],
}

impl VNet {
    pub fn new(dev: Dev) -> Option<VNet> {
        let want = (1u64 << 5) | F_VERSION_1; // MAC + VERSION_1
        if dev.begin(want).is_err() {
            return None;
        }
        let mut rx = Queue::new(&dev, 0, N)?;
        let tx = Queue::new(&dev, 1, N)?;
        let hdr = if dev.modern() { 12 } else { 10 };
        let rx_buf = mem::alloc_dma(BUF * rx.n as usize, 16) as usize;
        let tx_buf = mem::alloc_dma(BUF * tx.n as usize, 16) as usize;
        for i in 0..rx.n {
            rx.set_desc(i, rx_buf + i as usize * BUF, BUF as u32, DESC_WRITE);
            rx.push(i);
        }
        let mut mac = [0u8; 6];
        for (i, m) in mac.iter_mut().enumerate() {
            *m = dev.cfg_u8(i);
        }
        let tx_free = (0..tx.n).collect();
        dev.finish();
        dev.notify(0);
        Some(VNet { dev, rx, tx, rx_buf, tx_buf, tx_free, hdr, mac })
    }

    pub fn recv(&mut self) -> Option<Vec<u8>> {
        let (id, len) = self.rx.pop_used()?;
        let p = (self.rx_buf + id as usize * BUF) as *const u8;
        let len = len as usize;
        let out = if len > self.hdr {
            let mut v = alloc::vec![0u8; len - self.hdr];
            unsafe { core::ptr::copy_nonoverlapping(p.add(self.hdr), v.as_mut_ptr(), v.len()) };
            Some(v)
        } else {
            None
        };
        self.rx.push(id);
        self.dev.notify(0);
        out
    }

    pub fn send(&mut self, frame: &[u8]) {
        while let Some((id, _)) = self.tx.pop_used() {
            self.tx_free.push(id);
        }
        if frame.len() + self.hdr > BUF {
            return;
        }
        let Some(id) = self.tx_free.pop() else { return };
        let p = (self.tx_buf + id as usize * BUF) as *mut u8;
        unsafe {
            core::ptr::write_bytes(p, 0, self.hdr);
            core::ptr::copy_nonoverlapping(frame.as_ptr(), p.add(self.hdr), frame.len());
        }
        self.tx.set_desc(id, p as usize, (self.hdr + frame.len()) as u32, 0);
        self.tx.push(id);
        self.dev.notify(1);
    }
}
