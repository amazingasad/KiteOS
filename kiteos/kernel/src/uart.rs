//! Role: PL011 UART driver (console, boot log, command channel) and kprint!/kprintln! macros.
use core::fmt;
use core::ptr::{read_volatile, write_volatile};

const UART: usize = 0x0900_0000;

pub fn putc(b: u8) {
    unsafe {
        while read_volatile((UART + 0x18) as *const u32) & (1 << 5) != 0 {}
        write_volatile(UART as *mut u32, b as u32);
    }
}

pub fn getc() -> Option<u8> {
    unsafe {
        if read_volatile((UART + 0x18) as *const u32) & (1 << 4) != 0 {
            None
        } else {
            Some(read_volatile(UART as *const u32) as u8)
        }
    }
}

pub struct Out;
impl fmt::Write for Out {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            if b == b'\n' {
                putc(b'\r');
            }
            putc(b);
        }
        Ok(())
    }
}

#[macro_export]
macro_rules! kprint {
    ($($a:tt)*) => {{ use core::fmt::Write; let _ = write!($crate::uart::Out, $($a)*); }};
}
#[macro_export]
macro_rules! kprintln {
    () => { $crate::kprint!("\n") };
    ($($a:tt)*) => {{ $crate::kprint!($($a)*); $crate::kprint!("\n"); }};
}
