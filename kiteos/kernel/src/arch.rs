//! Role: AArch64 primitives (timer regs, barriers, PSCI) plus hand-written asm: context switch, mem* routines.
#[cfg(target_arch = "aarch64")]
mod imp {
    use core::arch::{asm, global_asm};

    pub fn cntpct() -> u64 {
        let v: u64;
        unsafe { asm!("isb", "mrs {}, cntpct_el0", out(reg) v, options(nomem, nostack)) };
        v
    }
    pub fn cntfrq() -> u64 {
        let v: u64;
        unsafe { asm!("mrs {}, cntfrq_el0", out(reg) v, options(nomem, nostack)) };
        v
    }
    pub fn dsb() {
        unsafe { asm!("dsb sy", options(nostack)) };
    }
    pub fn spin_hint() {
        unsafe { asm!("yield", options(nomem, nostack)) };
    }
    /// PSCI call over HVC (QEMU virt without EL3). Never returns for OFF/RESET.
    pub fn psci(id: u64) -> ! {
        unsafe { asm!("hvc #0", in("x0") id, options(nostack)) };
        loop {
            unsafe { asm!("wfe", options(nomem, nostack)) };
        }
    }

    global_asm!(
        r#"
.section .text
.global ctx_switch
ctx_switch:
    sub     sp, sp, #160
    stp     x19, x20, [sp, #0]
    stp     x21, x22, [sp, #16]
    stp     x23, x24, [sp, #32]
    stp     x25, x26, [sp, #48]
    stp     x27, x28, [sp, #64]
    stp     x29, x30, [sp, #80]
    stp     d8,  d9,  [sp, #96]
    stp     d10, d11, [sp, #112]
    stp     d12, d13, [sp, #128]
    stp     d14, d15, [sp, #144]
    mov     x9, sp
    str     x9, [x0]
    mov     sp, x1
    ldp     x19, x20, [sp, #0]
    ldp     x21, x22, [sp, #16]
    ldp     x23, x24, [sp, #32]
    ldp     x25, x26, [sp, #48]
    ldp     x27, x28, [sp, #64]
    ldp     x29, x30, [sp, #80]
    ldp     d8,  d9,  [sp, #96]
    ldp     d10, d11, [sp, #112]
    ldp     d12, d13, [sp, #128]
    ldp     d14, d15, [sp, #144]
    add     sp, sp, #160
    ret

.global task_start
task_start:
    blr     x19
    bl      task_exit
    b       .

.global memcpy
memcpy:
    mov     x3, x0
1:  cmp     x2, #32
    b.lo    2f
    ldp     x4, x5, [x1], #16
    ldp     x6, x7, [x1], #16
    stp     x4, x5, [x3], #16
    stp     x6, x7, [x3], #16
    sub     x2, x2, #32
    b       1b
2:  cmp     x2, #8
    b.lo    3f
    ldr     x4, [x1], #8
    str     x4, [x3], #8
    sub     x2, x2, #8
    b       2b
3:  cbz     x2, 4f
    ldrb    w4, [x1], #1
    strb    w4, [x3], #1
    sub     x2, x2, #1
    b       3b
4:  ret

.global memmove
memmove:
    cmp     x0, x1
    b.ls    memcpy
    add     x3, x1, x2
    cmp     x0, x3
    b.hs    memcpy
    add     x1, x1, x2
    add     x3, x0, x2
5:  cbz     x2, 6f
    ldrb    w4, [x1, #-1]!
    strb    w4, [x3, #-1]!
    sub     x2, x2, #1
    b       5b
6:  ret

.global memset
memset:
    mov     x3, x0
    and     x1, x1, #0xff
    mov     x4, #0x0101010101010101
    mul     x4, x1, x4
7:  cmp     x2, #8
    b.lo    8f
    str     x4, [x3], #8
    sub     x2, x2, #8
    b       7b
8:  cbz     x2, 9f
    strb    w4, [x3], #1
    sub     x2, x2, #1
    b       8b
9:  ret

.global memcmp
.global bcmp
bcmp:
memcmp:
    mov     w5, #0
10: cbz     x2, 11f
    ldrb    w3, [x0], #1
    ldrb    w4, [x1], #1
    subs    w5, w3, w4
    b.ne    11f
    sub     x2, x2, #1
    b       10b
11: mov     w0, w5
    ret
"#
    );
}

#[cfg(not(target_arch = "aarch64"))]
mod imp {
    // Host stubs so `cargo check` can type-check the kernel off-target.
    pub fn cntpct() -> u64 {
        0
    }
    pub fn cntfrq() -> u64 {
        62_500_000
    }
    pub fn dsb() {}
    pub fn spin_hint() {}
    pub fn psci(_id: u64) -> ! {
        loop {}
    }
}

pub use imp::*;

extern "C" {
    /// Save callee-saved regs on the current stack, store sp in *old, switch to `new` sp.
    pub fn ctx_switch(old: *mut usize, new: usize);
    pub fn task_start();
}

pub const PSCI_OFF: u64 = 0x8400_0008;
pub const PSCI_RESET: u64 = 0x8400_0009;
