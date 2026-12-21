//! Role: memory manager — first-fit coalescing heap (global allocator) + bump DMA/page region for devices.
use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;

pub const RAM_BASE: usize = 0x4000_0000;
/// The kernel assumes at least 256 MiB of RAM (run QEMU with -m 256M or more).
pub const RAM_END: usize = RAM_BASE + 256 * 1024 * 1024;
pub const DMA_SIZE: usize = 16 * 1024 * 1024;
pub const DMA_BASE: usize = RAM_END - DMA_SIZE;

extern "C" {
    static __end: u8;
}

#[repr(C)]
struct Node {
    size: usize,
    next: *mut Node,
}

struct Inner {
    head: *mut Node,
    used: usize,
    total: usize,
    dma_next: usize,
}

pub struct Heap(UnsafeCell<Inner>);
unsafe impl Sync for Heap {}

#[global_allocator]
pub static HEAP: Heap = Heap(UnsafeCell::new(Inner { head: core::ptr::null_mut(), used: 0, total: 0, dma_next: DMA_BASE }));

fn align_up(v: usize, a: usize) -> usize {
    (v + a - 1) & !(a - 1)
}

impl Inner {
    unsafe fn insert_free(&mut self, addr: usize, size: usize) {
        if size < 16 {
            return;
        }
        let mut prev: *mut Node = core::ptr::null_mut();
        let mut cur = self.head;
        while !cur.is_null() && (cur as usize) < addr {
            prev = cur;
            cur = (*cur).next;
        }
        let node = addr as *mut Node;
        (*node).size = size;
        (*node).next = cur;
        if prev.is_null() {
            self.head = node;
        } else {
            (*prev).next = node;
        }
        // merge with next
        if !cur.is_null() && addr + (*node).size == cur as usize {
            (*node).size += (*cur).size;
            (*node).next = (*cur).next;
        }
        // merge with prev
        if !prev.is_null() && prev as usize + (*prev).size == addr {
            (*prev).size += (*node).size;
            (*prev).next = (*node).next;
        }
    }

    unsafe fn alloc(&mut self, layout: Layout) -> *mut u8 {
        let size = align_up(layout.size().max(16), 16);
        let align = layout.align().max(16);
        let mut prev: *mut Node = core::ptr::null_mut();
        let mut cur = self.head;
        while !cur.is_null() {
            let a = cur as usize;
            let s = (*cur).size;
            let start = align_up(a, align);
            let end = start + size;
            if end <= a + s {
                let next = (*cur).next;
                if prev.is_null() {
                    self.head = next;
                } else {
                    (*prev).next = next;
                }
                if start > a {
                    self.insert_free(a, start - a);
                }
                if a + s > end {
                    self.insert_free(end, a + s - end);
                }
                self.used += size;
                return start as *mut u8;
            }
            prev = cur;
            cur = (*cur).next;
        }
        core::ptr::null_mut()
    }
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        (*self.0.get()).alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let i = &mut *self.0.get();
        let size = align_up(layout.size().max(16), 16);
        i.used = i.used.saturating_sub(size);
        i.insert_free(ptr as usize, size);
    }
}

/// Hand the region between the kernel image and the DMA area to the heap.
pub fn init() {
    let start = align_up(unsafe { &__end as *const u8 as usize }, 4096) + 4096;
    let i = unsafe { &mut *HEAP.0.get() };
    i.total = DMA_BASE - start;
    unsafe { i.insert_free(start, DMA_BASE - start) };
}

pub fn heap_used() -> usize {
    unsafe { (*HEAP.0.get()).used }
}
pub fn heap_total() -> usize {
    unsafe { (*HEAP.0.get()).total }
}

/// Zeroed, aligned physical memory for device rings and framebuffers (never freed).
pub fn alloc_dma(size: usize, align: usize) -> *mut u8 {
    let i = unsafe { &mut *HEAP.0.get() };
    let a = align_up(i.dma_next, align.max(16));
    let end = a + size;
    if end > RAM_END {
        panic!("DMA region exhausted");
    }
    i.dma_next = end;
    unsafe { core::ptr::write_bytes(a as *mut u8, 0, size) };
    a as *mut u8
}
