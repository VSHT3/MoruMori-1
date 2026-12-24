//! Measurement only: what the test of the hash move against the others knows,
//! costs and changes. Copies of the process answer "what if".
use crate::search::Limits;
use crate::types::*;
use crate::uci::Engine;
use std::io::Write;

unsafe extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(status: i32) -> !;
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
}

/// Most nodes of one copy.
pub const MOST: u64 = 3_000_000;
pub const SLOTS: usize = 32;

pub fn leave() -> ! {
    unsafe { _exit(0) }
}

/// True in the copy, false in the original once the copy has ended.
pub fn copy() -> bool {
    unsafe {
        let pid = fork();
        assert!(pid >= 0);
        if pid > 0 {
            waitpid(pid, std::ptr::null_mut(), 0);
        }
        pid == 0
    }
}

pub fn var(n: &str, d: f64) -> f64 {
    std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

/// The last test of a hash move at a position.
#[derive(Clone, Copy, Default)]
pub struct Told {
    pub key: u64,
    pub look: i32,
    pub depth: i32,
    pub bar: i32,
    pub score: i32,
    pub iteration: i32,
    pub search: i32,
    pub nodes: i32,
}

pub struct Probe {
    pub on: bool,
    /// Remember as the rule would, not every test.
    pub rule: bool,
    pub rows: f64,
    pub worlds: f64,
    pub root: f64,
    seed: u64,
    pub file: Option<std::fs::File>,
    pub game: i32,
    pub search: i32,
    pub board: *mut [i64; 4],
    pub told: Vec<Told>,
    /// Tests, their nodes, and those whose answer the last one had given;
    /// nested ones once.
    pub within: [i32; 2],
    pub sum: [u64; 4],
}
unsafe impl Send for Probe {}

impl Probe {
    pub fn new() -> Box<Probe> {
        let file = std::env::var("SG_FILE").ok().map(|f| std::fs::OpenOptions::new().append(true).create(true).open(f).unwrap());
        let board = unsafe { mmap(std::ptr::null_mut(), SLOTS * 32, 3, 0x21, -1, 0) };
        Box::new(Probe {
            on: false,
            rule: var("SG_RULE", 0.0) > 0.0,
            rows: var("SG_ROWS", 0.0),
            worlds: var("SG_WORLDS", 0.0),
            root: var("SG_ROOT", 0.0),
            seed: 88172645463325252 ^ (var("SG_SEED", 0.0) as u64) << 20,
            file,
            game: 0,
            search: 0,
            board: board.cast(),
            told: vec![Told::default(); 1 << 20],
            within: [0; 2],
            sum: [0; 4],
        })
    }
    pub fn draw(&mut self, rate: f64, depth: i32) -> Option<f64> {
        if rate == 0.0 {
            return None;
        }
        let p = (rate * 1.4f64.powi(depth.min(20) - 5)).min(1.0);
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        ((self.seed >> 11) as f64 / (1u64 << 53) as f64 <= p).then_some(1.0 / p)
    }
    pub fn read(&self, slot: usize) -> [i64; 4] {
        unsafe { self.board.add(slot).read_volatile() }
    }
    pub fn write(&self, slot: usize, v: [i64; 4]) {
        unsafe { self.board.add(slot).write_volatile(v) }
    }
}

/// probe FIRST GAMES NODES: our own games, both sides with tables of their own.
pub fn run(args: &[String]) {
    let n = |i: usize, d: usize| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (first, games, nodes) = (n(0, 0), n(1, 10), n(2, 400_000));
    let book = std::fs::read_to_string("books/MoruMori-v4.epd").unwrap();
    let every = var("SG_EVERY", 1.0) as usize;
    let mut total = 0u64;
    let limits = Limits { nodes: Some(nodes as u64), silent: true, ..Limits::default() };
    let mb = var("SG_HASH", 32.0) as usize;
    let mut sides = [Engine::new(mb, 1), Engine::new(mb, 1)];
    for (g, line) in book.lines().skip(first * 37).step_by(37).take(games).enumerate() {
        let fen = format!("{line} 0 1");
        let mut moves: Vec<String> = Vec::new();
        for e in &mut sides {
            e.new_game();
        }
        for ply in 0..160 {
            let e = &mut sides[ply % 2];
            if e.set_position(&fen, &moves.iter().map(|s| s.as_str()).collect::<Vec<_>>()).is_err() {
                break;
            }
            e.probing(ply / 2 % every == every - 1, (first + g) as i32, ply as i32);
            let r = e.go_sync(limits.clone());
            total += r.nodes;
            if r.best.is_none() || r.score.abs() > 700 || e.pos.halfmove >= 60 {
                break;
            }
            moves.push(r.best.to_uci());
        }
    }
    let _ = std::io::stdout().flush();
    let mut sum = [0u64; 4];
    for e in &mut sides {
        for (a, b) in sum.iter_mut().zip(e.probed()) {
            *a += b;
        }
    }
    eprintln!("T {total} {} {} {} {}", sum[0], sum[1], sum[2], sum[3]);
}

pub fn quiet_move(m: Move) -> bool {
    !m.is_noisy()
}
