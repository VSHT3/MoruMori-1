//! Counting only, one thread: what an evaluation costs by the place that asks.
#![allow(static_mut_refs)]

/// Main, child of a pass, quiescence, the same, after a move, elsewhere.
pub static mut PLACE: usize = 5;
pub static mut ASKS: [u64; 6] = [0; 6];
pub static mut TICKS: [u64; 6] = [0; 6];
pub static mut WHOLE: u64 = 0;

#[inline(always)]
pub fn now() -> u64 {
    unsafe { core::arch::x86_64::_rdtsc() }
}

#[inline(always)]
pub fn place(p: usize) {
    unsafe { PLACE = p }
}

#[inline(always)]
pub fn took(from: u64) {
    unsafe {
        // (An evaluation that the system interrupted does not count.)
        let ticks = now() - from;
        if ticks < 100_000 {
            ASKS[PLACE] += 1;
            TICKS[PLACE] += ticks;
        }
    }
}

pub fn print() {
    unsafe {
        eprintln!("clock {} {:?} {:?}", WHOLE, ASKS, TICKS);
        eprintln!("asked {}", ASKS.iter().sum::<u64>());
    }
}
