//! Counting only, one thread: what a cut on a guess would change. Nothing is cut on it here.
#![allow(static_mut_refs)]

pub const NONE: u8 = 0;
pub const GUESSED: u8 = 1;
pub const CUT: u8 = 2;

pub struct Shadow {
    /// Set by the parent that asked early: the key, and whether the guess was sure for depth 1 to 8.
    pub early: (u64, u8),
    pub mark: [u8; 160],
    /// By depth: cut by reverse futility without the guess, with it, guessed and not cut; the last by whether the node failed.
    pub count: [[u64; 4]; 10],
    /// Of the guessed and not cut that failed: by how much, in steps of 25.
    pub short: [u64; 16],
    pub nodes: u64,
    pub early_guess: u64,
}

pub static mut S: Shadow =
    Shadow { early: (0, 0), mark: [0; 160], count: [[0; 4]; 10], short: [0; 16], nodes: 0, early_guess: 0 };

#[inline(always)]
pub fn s() -> &'static mut Shadow {
    unsafe { &mut S }
}

pub fn done(depth: i32, mark: u8, short: i32) {
    let row = &mut s().count[depth.clamp(1, 9) as usize];
    match mark {
        CUT => row[0] += 1,
        3 => row[1] += 1,
        GUESSED if short <= 0 => row[2] += 1,
        GUESSED => {
            row[3] += 1;
            s().short[(short / 25).min(15) as usize] += 1;
        }
        _ => {}
    }
}

pub fn print() {
    let x = s();
    eprintln!("shadow {{\"nodes\": {}, \"early\": {}, \"count\": {:?}, \"short\": {:?}}}", x.nodes, x.early_guess, x.count, x.short);
}
