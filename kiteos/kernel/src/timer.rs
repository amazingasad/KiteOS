//! Role: time sources — ARM generic timer (monotonic), PL031 RTC (wall clock), selftest clock skew.
use crate::arch;
use core::ptr::read_volatile;
use core::sync::atomic::{AtomicU64, Ordering};

static SKEW_MS: AtomicU64 = AtomicU64::new(0);
static FREQ: AtomicU64 = AtomicU64::new(0);
const RTC: usize = 0x0901_0000;

pub fn init() {
    FREQ.store(arch::cntfrq().max(1_000_000), Ordering::Relaxed);
}
pub fn freq() -> u64 {
    FREQ.load(Ordering::Relaxed)
}
pub fn now_ms() -> u64 {
    let f = FREQ.load(Ordering::Relaxed).max(1000);
    arch::cntpct() / (f / 1000) + SKEW_MS.load(Ordering::Relaxed)
}
/// Used by the selftest to run frames faster than real time.
pub fn skew(ms: u64) {
    SKEW_MS.fetch_add(ms, Ordering::Relaxed);
}
pub fn unix_secs() -> u64 {
    let v = unsafe { read_volatile(RTC as *const u32) } as u64;
    if v == 0 {
        1_767_225_600 + now_ms() / 1000
    } else {
        v + SKEW_MS.load(Ordering::Relaxed) / 1000
    }
}
