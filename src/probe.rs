//! Throwaway counts (FourPairs): late quiet looks, quiets left out and nodes cut for
//! their evaluation, drawn by lot, each tried again at other depths in copies of the
//! process, with every fact the node knows.
use std::io::Write;

unsafe extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(code: i32) -> !;
    fn prctl(op: i32, a: u64, b: u64, c: u64, d: u64) -> i32;
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut i64;
}

pub const NONE: usize = usize::MAX;

pub struct Probe {
    pub on: bool,
    pub child: bool,
    pub soft: Option<u64>,
    pub cap: u64,
    /// The ply whose left-out moves this copy is trying.
    pub open: usize,
    pub rule: i32,
    pub ends: bool,
    pub tail: i32,
    pub p: f64,
    /// The ply whose next entry does not leave for its evaluation.
    pub stay: usize,
    pub game: i32,
    pub flat: usize,
    pub nonull: usize,
    rates: [f64; 10],
    rng: u64,
    file: Option<std::fs::File>,
    slot: *mut i64,
}

unsafe impl Send for Probe {}

fn number(name: &str, other: f64) -> f64 {
    std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(other)
}

impl Probe {
    pub fn new() -> Probe {
        let path = std::env::var("PROBE_OUT").ok();
        let seed = number("PROBE_SEED", 1.0) as u64;
        let mut slot = std::ptr::null_mut();
        if path.is_some() {
            unsafe {
                prctl(41, 1, 0, 0, 0);
                slot = mmap(std::ptr::null_mut(), 4096, 3, 0x21, -1, 0);
            }
        }
        Probe {
            on: path.is_some(),
            child: false,
            soft: std::env::var("PROBE_SOFT").ok().and_then(|s| s.parse().ok()),
            cap: number("PROBE_CAP", 1.5e6) as u64,
            open: NONE,
            rule: 0,
            ends: false,
            tail: 0,
            p: 0.0,
            stay: NONE,
            game: 0,
            flat: NONE,
            nonull: NONE,
            rates: ["RATE_LOOK", "RATE_LEFT", "RATE_CUT", "RATE_FIRST", "RATE_NULL", "RATE_CALM", "RATE_QGOOD", "RATE_QBAD", "RATE_EVAL", "RATE_PROB"].map(|n| number(n, 1.0)),
            rng: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            file: path.map(|p| std::fs::OpenOptions::new().append(true).create(true).open(p).unwrap()),
            slot,
        }
    }
    /// The chance that a decision of this kind and depth is drawn.
    pub fn rate(&self, kind: usize, depth: i32) -> f64 {
        const P: [[f64; 6]; 10] = [
            [0.0001, 0.0003, 0.001, 0.0015, 0.003, 0.008],
            [0.0002, 0.0006, 0.003, 0.004, 0.008, 0.02],
            [0.0001, 0.0004, 0.001, 0.002, 0.005, 0.02],
            [0.0002, 0.0004, 0.0006, 0.0015, 0.003, 0.003],
            [0.0002, 0.0004, 0.0008, 0.002, 0.004, 0.01],
            [0.0002, 0.0006, 0.0015, 0.003, 0.006, 0.02],
            [0.0001, 0.0001, 0.0001, 0.0001, 0.0001, 0.0001],
            [0.0003, 0.0003, 0.0003, 0.0003, 0.0003, 0.0003],
            [0.0001, 0.0002, 0.0002, 0.0002, 0.0002, 0.0002],
            [0.01, 0.01, 0.01, 0.01, 0.01, 0.02],
        ];
        let band = match depth {
            ..=1 => 0,
            2..=3 => 1,
            4..=5 => 2,
            6..=8 => 3,
            9..=11 => 4,
            _ => 5,
        };
        (P[kind][band] * self.rates[kind]).min(1.0)
    }
    pub fn chance(&mut self, p: f64) -> bool {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        ((self.rng >> 11) as f64 / (1u64 << 53) as f64) < p
    }
    pub fn write(&mut self, line: &str) {
        self.file.as_mut().unwrap().write_all(line.as_bytes()).unwrap();
    }
    /// True in the copy; the original waits for it.
    pub fn split(&mut self) -> bool {
        unsafe {
            let pid = fork();
            if pid < 0 {
                return false;
            }
            if pid == 0 {
                self.child = true;
                return true;
            }
            let mut st = 0;
            waitpid(pid, &mut st, 0);
        }
        false
    }
    pub fn note(&self, n: u64) {
        unsafe { *self.slot.add(2) = n as i64 }
    }
    pub fn noted(&self) -> i64 {
        unsafe { *self.slot.add(2) }
    }
    pub fn clean(&self) {
        unsafe { *self.slot = i64::MIN }
    }
    pub fn answer(&self, score: i32, nodes: u64) -> ! {
        unsafe {
            *self.slot.add(1) = nodes as i64;
            *self.slot = score as i64;
        }
        self.end()
    }
    /// What the copy left: score and nodes (None: it ran out of nodes).
    pub fn read(&self) -> Option<(i32, i64)> {
        unsafe { (*self.slot != i64::MIN).then(|| (*self.slot as i32, *self.slot.add(1))) }
    }
    pub fn end(&self) -> ! {
        unsafe { _exit(0) }
    }
}
