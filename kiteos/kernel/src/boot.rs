//! Role: boot code — Linux-Image header (QEMU -kernel), EL2->EL1 drop, FPU, vectors, bss, identity MMU, jump to kmain.
#[cfg(target_arch = "aarch64")]
core::arch::global_asm!(
    r#"
.section .text.boot, "ax"
.global _start
_start:
    b       1f
    .long   0
    .quad   0x80000
    .quad   __image_size
    .quad   0
    .quad   0
    .quad   0
    .quad   0
    .long   0x644d5241
    .long   0
1:
    mrs     x0, mpidr_el1
    and     x0, x0, #0xff
    cbnz    x0, park

    mrs     x0, CurrentEL
    lsr     x0, x0, #2
    cmp     x0, #2
    b.ne    2f
    mov     x0, #0x80000000
    msr     hcr_el2, x0
    mov     x0, #0x3c5
    msr     spsr_el2, x0
    adr     x0, 2f
    msr     elr_el2, x0
    mrs     x0, cnthctl_el2
    orr     x0, x0, #3
    msr     cnthctl_el2, x0
    msr     cntvoff_el2, xzr
    eret
2:
    msr     daifset, #0xf
    mov     x0, #0x300000
    msr     cpacr_el1, x0
    isb

    adrp    x0, vectors
    add     x0, x0, :lo12:vectors
    msr     vbar_el1, x0

    adrp    x0, boot_stack_top
    add     x0, x0, :lo12:boot_stack_top
    mov     sp, x0

    adrp    x0, __bss_start
    add     x0, x0, :lo12:__bss_start
    adrp    x1, __bss_end
    add     x1, x1, :lo12:__bss_end
3:  cmp     x0, x1
    b.hs    4f
    str     xzr, [x0], #8
    b       3b
4:
    ldr     x0, =0xff00
    msr     mair_el1, x0
    ldr     x0, =0x200803519
    msr     tcr_el1, x0
    adrp    x0, l1_table
    add     x0, x0, :lo12:l1_table
    msr     ttbr0_el1, x0
    isb
    tlbi    vmalle1
    dsb     ish
    isb
    mrs     x0, sctlr_el1
    mov     x1, #0x1005
    orr     x0, x0, x1
    bic     x0, x0, #2
    msr     sctlr_el1, x0
    isb

    bl      kmain
park:
    wfe
    b       park

.macro vec n
.balign 128
    mov     x0, #\n
    b       exc_common
.endm

.balign 2048
.global vectors
vectors:
    vec 0
    vec 1
    vec 2
    vec 3
    vec 4
    vec 5
    vec 6
    vec 7
    vec 8
    vec 9
    vec 10
    vec 11
    vec 12
    vec 13
    vec 14
    vec 15
.balign 128
exc_common:
    mrs     x1, esr_el1
    mrs     x2, elr_el1
    mrs     x3, far_el1
    bl      exception_handler
    b       .

.section .data
.balign 4096
l1_table:
    .quad   0x401 | (1 << 53) | (1 << 54)
    .quad   0x40000000 | 0x1 | 0x400 | (3 << 8) | (1 << 2)
    .fill   510, 8, 0

.section .bss
.balign 16
boot_stack_bottom:
    .space  524288
boot_stack_top:
"#
);
