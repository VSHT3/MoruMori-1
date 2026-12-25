//! Throwaway counts (FourSing): nodes drawn by lot, finished in copies of the process
//! with more and less depth for their first move, with every fact the node knows.
//! (The copying is FourPairs' and DepthMind's.)
use std::io::Write;

unsafe extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(code: i32) -> !;
    fn prctl(op: i32, a: u64, b: u64, c: u64, d: u64) -> i32;
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut i64;
}

/// Changes every key of the table: an empty one for the copy that judges.
pub static SALT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Other lots for the fractions of a ply.
pub static LOTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub struct Probe {
    pub on: bool,
    pub child: bool,
    pub soft: Option<u64>,
    pub cap: u64,
    /// What this copy does otherwise at one node: its ply, what, and nodes before.
    pub world: Option<(usize, i32, u64)>,
    pub game: i32,
    rate: f64,
    /// Shares for nodes of a principal variation, for the kinds in question, for the rest.
    pub shares: [f64; 4],
    /// Deepest node asked (0: all, from three plies on).
    pub near: i32,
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
            cap: number("PROBE_CAP", 4e6) as u64,
            world: None,
            game: 0,
            rate: number("RATE", 1.0),
            near: number("NEAR", 0.0) as i32,
            shares: [number("PV", 0.05), number("ODD", 2.0), number("RARE", 4.0), number("REST", 0.25)],
            rng: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            file: path.map(|p| std::fs::OpenOptions::new().append(true).create(true).open(p).unwrap()),
            slot,
        }
    }
    /// The chance that a node of this depth is drawn.
    pub fn rate(&self, depth: i32) -> f64 {
        (0.0002 * 1.5f64.powi(depth.min(20) - 3) * self.rate).min(1.0)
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
    pub fn clean(&self) {
        unsafe {
            *self.slot = i64::MIN;
            (*self.slot.add(2), *self.slot.add(3)) = (9999, 9999);
        }
    }
    /// What a test said in the copy.
    pub fn tell(&self, short: i32, others: i32) {
        unsafe { (*self.slot.add(2), *self.slot.add(3)) = (short as i64, others as i64) }
    }
    pub fn told(&self) -> (i64, i64) {
        unsafe { (*self.slot.add(2), *self.slot.add(3)) }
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
