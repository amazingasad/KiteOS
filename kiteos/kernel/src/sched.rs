//! Role: cooperative round-robin scheduler — kernel tasks with private stacks and an asm context switch.
use crate::arch;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::UnsafeCell;

const STACK: usize = 256 * 1024;

pub struct Task {
    pub name: &'static str,
    sp: usize,
    alive: bool,
    _stack: Vec<u8>,
    pub switches: u64,
}

struct State {
    tasks: Vec<Task>,
    cur: usize,
}
struct G(UnsafeCell<State>);
unsafe impl Sync for G {}
static S: G = G(UnsafeCell::new(State { tasks: Vec::new(), cur: 0 }));

fn st() -> &'static mut State {
    unsafe { &mut *S.0.get() }
}

/// Register the boot context as task 0.
pub fn init() {
    st().tasks.push(Task { name: "console", sp: 0, alive: true, _stack: Vec::new(), switches: 0 });
}

pub fn spawn(name: &'static str, entry: extern "C" fn()) {
    let stack = vec![0u8; STACK + 16];
    let top = (stack.as_ptr() as usize + STACK) & !15;
    let sp = top - 160;
    unsafe {
        core::ptr::write_bytes(sp as *mut u8, 0, 160);
        *(sp as *mut usize) = entry as usize; // x19
        *((sp + 88) as *mut usize) = arch::task_start as *const () as usize; // x30
    }
    st().tasks.push(Task { name, sp, alive: true, _stack: stack, switches: 0 });
}

pub fn yield_now() {
    let s = st();
    let n = s.tasks.len();
    if n < 2 {
        return;
    }
    let cur = s.cur;
    let mut nx = cur;
    loop {
        nx = (nx + 1) % n;
        if s.tasks[nx].alive || nx == cur {
            break;
        }
    }
    if nx == cur {
        return;
    }
    s.cur = nx;
    s.tasks[nx].switches += 1;
    let old = &mut s.tasks[cur].sp as *mut usize;
    let new = s.tasks[nx].sp;
    unsafe { arch::ctx_switch(old, new) };
}

#[no_mangle]
pub extern "C" fn task_exit() -> ! {
    let s = st();
    let c = s.cur;
    s.tasks[c].alive = false;
    loop {
        yield_now();
        arch::spin_hint();
    }
}

pub fn list() -> Vec<(&'static str, u64, bool)> {
    st().tasks.iter().map(|t| (t.name, t.switches, t.alive)).collect()
}
