//! Role: kernel entry (kmain), task set-up (ui / input / heartbeat / console), panic + exception handlers.
#![cfg_attr(not(test), no_std)]
#![no_main]

extern crate alloc;

#[macro_use]
mod uart;
mod arch;
mod boot;
mod fwcfg;
mod hal_hw;
mod mem;
mod sched;
mod selftest;
mod timer;
mod vinput;
mod virtio;
mod vnet;

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::panic::PanicInfo;
use core::sync::atomic::{AtomicU64, Ordering};
use kite_core::input::Phase;
use kite_core::shell::System;

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The system image (KFS1) is linked into the kernel; CI sets KITEOS_KFS to build/system.kfs.
static KFS: &[u8] = include_bytes!(env!("KITEOS_KFS"));

struct Global<T>(UnsafeCell<T>);
unsafe impl<T> Sync for Global<T> {}

static CMDS: Global<Option<VecDeque<String>>> = Global(UnsafeCell::new(None));
static INPUT_DEV: Global<Vec<vinput::VInput>> = Global(UnsafeCell::new(Vec::new()));
static FB: AtomicU64 = AtomicU64::new(0);
static FRAMES: AtomicU64 = AtomicU64::new(0);

fn cmds() -> &'static mut VecDeque<String> {
    unsafe { (*CMDS.0.get()).get_or_insert_with(VecDeque::new) }
}

#[no_mangle]
pub extern "C" fn kmain() -> ! {
    kprintln!();
    kprintln!("KiteOS kernel {} (aarch64, QEMU virt / simple-framebuffer)", VERSION);
    mem::init();
    kprintln!("mem: heap {} MiB, dma {} MiB", mem::heap_total() >> 20, mem::DMA_SIZE >> 20);
    timer::init();
    kprintln!("timer: {} Hz", timer::freq());

    let fb = mem::alloc_dma((hal_hw::W * hal_hw::H * 4) as usize, 4096) as *mut u32;
    FB.store(fb as u64, Ordering::Relaxed);
    if fwcfg::init_ramfb(fb, hal_hw::W as u32, hal_hw::H as u32) {
        kprintln!("display: ramfb {}x{} XRGB8888", hal_hw::W, hal_hw::H);
    } else {
        kprintln!("display: no ramfb found (headless; rendering continues)");
    }

    for d in virtio::scan() {
        match d.id {
            1 => match vnet::VNet::new(d) {
                Some(n) => {
                    kprintln!("net: virtio-net v{} mac {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", d.version, n.mac[0], n.mac[1], n.mac[2], n.mac[3], n.mac[4], n.mac[5]);
                    hal_hw::set_net(n);
                }
                None => kprintln!("net: virtio-net init failed"),
            },
            18 => match vinput::VInput::new(d) {
                Some(i) => {
                    kprintln!("input: virtio-input v{}", d.version);
                    unsafe { (*INPUT_DEV.0.get()).push(i) };
                }
                None => kprintln!("input: virtio-input init failed"),
            },
            _ => {}
        }
    }

    sched::init();
    sched::spawn("ui", ui_task);
    sched::spawn("input", input_task);
    sched::spawn("heartbeat", heartbeat_task);
    kprintln!("sched: 4 tasks (cooperative round-robin)");
    kprintln!("type 'help' on the console for commands");

    // task 0: console
    let mut line = String::new();
    loop {
        while let Some(b) = uart::getc() {
            match b {
                b'\r' | b'\n' => {
                    if !line.is_empty() {
                        cmds().push_back(core::mem::take(&mut line));
                    }
                }
                8 | 127 => {
                    line.pop();
                }
                c if c >= 32 && line.len() < 120 => line.push(c as char),
                _ => {}
            }
        }
        sched::yield_now();
        arch::spin_hint();
    }
}

extern "C" fn input_task() {
    loop {
        for d in unsafe { (*INPUT_DEV.0.get()).iter_mut() } {
            d.poll();
        }
        sched::yield_now();
    }
}

extern "C" fn heartbeat_task() {
    let mut next = timer::now_ms() + 10_000;
    loop {
        let now = timer::now_ms();
        if now >= next {
            next = now + 10_000;
            kprintln!(
                "KITEOS: alive up={}s heap={}KiB/{}MiB frames={}",
                now / 1000,
                mem::heap_used() >> 10,
                mem::heap_total() >> 20,
                FRAMES.load(Ordering::Relaxed)
            );
        }
        sched::yield_now();
    }
}

extern "C" fn ui_task() {
    let fb = FB.load(Ordering::Relaxed) as *mut u32;
    let hal = hal_hw::HwHal::new(fb);
    let mut sys = match System::new(Box::new(hal), Vec::from(KFS)) {
        Ok(s) => s,
        Err(e) => {
            kprintln!("KITEOS: FATAL system image: {}", e);
            arch::psci(arch::PSCI_OFF);
        }
    };
    kprintln!("shell: up ({} KiB system image)", KFS.len() >> 10);
    let mut next = timer::now_ms();
    let mut announced = false;
    loop {
        let now = timer::now_ms();
        if now >= next {
            next = if now > next + 100 { now + 16 } else { next + 16 };
            sys.frame();
            let f = FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
            if !announced && f == 120 {
                announced = true;
                let (sum, cols) = selftest::stats(&sys);
                kprintln!("KITEOS BOOT OK frames={} colors={} sum={:016x}", f, cols, sum);
            }
        }
        while let Some(c) = cmds().pop_front() {
            command(&mut sys, &c);
        }
        sched::yield_now();
    }
}

fn command(sys: &mut System, line: &str) {
    let mut it = line.split_whitespace();
    match it.next().unwrap_or("") {
        "help" => kprintln!("commands: selftest | touch d|m|u X Y | launch ID | shot | tasks | poweroff | reboot"),
        "selftest" => {
            let _ = selftest::run(sys);
            if line.contains("poweroff") {
                arch::psci(arch::PSCI_OFF);
            }
        }
        "touch" => {
            let p = it.next().unwrap_or("d");
            let x: f32 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let y: f32 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let ph = match p {
                "u" => Phase::Up,
                "m" => Phase::Move,
                _ => Phase::Down,
            };
            hal_hw::push_touch(0, x, y, ph);
        }
        "launch" => {
            let id = it.next().unwrap_or("");
            sys.launch(id, "", None);
        }
        "shot" => {
            let (s, c) = selftest::stats(sys);
            kprintln!("frame colors={} sum={:016x}", c, s);
        }
        "tasks" => {
            for (n, s, a) in sched::list() {
                kprintln!("task {} switches={} alive={}", n, s, a);
            }
        }
        "poweroff" => arch::psci(arch::PSCI_OFF),
        "reboot" => arch::psci(arch::PSCI_RESET),
        other => kprintln!("unknown command '{}'", other),
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    kprintln!("\nKITEOS PANIC: {}", info);
    arch::psci(arch::PSCI_OFF)
}

#[no_mangle]
pub extern "C" fn exception_handler(kind: u64, esr: u64, elr: u64, far: u64) -> ! {
    kprintln!("\nKITEOS EXCEPTION kind={} esr={:#x} elr={:#x} far={:#x}", kind, esr, elr, far);
    arch::psci(arch::PSCI_OFF)
}
