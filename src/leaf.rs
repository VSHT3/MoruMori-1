//! Which position a search value rests on (measurement build only).
//!
//! `Worker::ret` holds, after every call of `search` or `qsearch`, the leaf
//! that set the returned value, or the reason why there is none. A side
//! table keeps the leaf of every score the hash table keeps.
//!
//!   MoruMori-1 leaves GAMES.bin OUT nodes N [threads T] [seed S]
//!
//! One root per game of GAMES.bin (32-byte records, games whole): one leaf
//! and one uniformly drawn evaluated position each. See autopsy/RULE.md.

use crate::nnue;
use crate::position::Position;
use crate::relabel::{beside, games, record_position};
use crate::search::{Limits, Shared, Worker};
use crate::types::*;
use std::collections::HashSet;
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub const NO_DRAW: u8 = 0;
pub const NO_MATE: u8 = 1;
pub const NO_FUTILITY: u8 = 2;
pub const NO_LOST: u8 = 3;
pub const NO_OTHER: u8 = 4;

#[derive(Clone, Copy)]
pub struct Leaf {
    pub pos: Position,
    pub raw: i32,
    pub corrected: i32,
    /// The value returned there, for its side to move.
    pub value: i32,
    /// 0 standing pat, 1 reverse futility, 2 ply limit.
    pub how: u8,
    pub dist: u16,
    /// A null move lies between the node and the leaf.
    pub null: bool,
    /// The value was changed on the way (multi-cut, or a margin on a table score).
    pub mixed: bool,
}

pub type Ret = Result<Leaf, u8>;

pub fn step(r: Ret, null: bool) -> Ret {
    r.map(|l| Leaf { dist: l.dist + 1, null: l.null | null, ..l })
}

pub fn mixed(r: Ret) -> Ret {
    r.map(|l| Leaf { mixed: true, ..l })
}

const SIDE: usize = 1 << 17;

#[derive(Clone, Copy)]
struct Kept {
    hash: u64,
    epoch: u32,
    score: i32,
    ret: Ret,
}

#[derive(Clone, Copy)]
pub struct Taken {
    pub leaf: Leaf,
    pub depth: i32,
    pub ply: usize,
    pub value: i32,
}

#[derive(Default, Clone)]
pub struct Counts {
    /// Finished nodes by [quiescence, depth 1-3, 4+] and outcome: exact,
    /// changed on the way, unexplained, then the reasons for no leaf.
    pub n: [[u64; 8]; 3],
    pub evals_checked: u64,
    pub evals_wrong: u64,
}

pub struct Tracker {
    side: Vec<Kept>,
    epoch: u32,
    rng: u64,
    pub singular: u32,
    per_depth: Vec<(u64, Option<Taken>)>,
    evals: u64,
    pub uniform: Option<(Position, usize)>,
    pub counts: Counts,
    pub check_evals: bool,
}

impl Default for Tracker {
    fn default() -> Tracker {
        Tracker {
            side: Vec::new(),
            epoch: 0,
            rng: 1,
            singular: 0,
            per_depth: Vec::new(),
            evals: 0,
            uniform: None,
            counts: Counts::default(),
            check_evals: false,
        }
    }
}

impl Tracker {
    fn next(&mut self) -> u64 {
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: u64) -> u64 {
        ((self.next() as u128 * n as u128) >> 64) as u64
    }

    /// A new root: nothing kept from before.
    pub fn start(&mut self, seed: u64) {
        if self.side.is_empty() {
            self.side = vec![Kept { hash: 0, epoch: 0, score: 0, ret: Err(NO_LOST) }; SIDE];
        }
        self.epoch += 1;
        self.rng = seed;
        self.singular = 0;
        self.per_depth.clear();
        self.per_depth.resize(256, (0, None));
        self.evals = 0;
        self.uniform = None;
    }

    pub fn keep(&mut self, hash: u64, score: i32, ret: Ret) {
        if self.side.is_empty() {
            return;
        }
        let epoch = self.epoch;
        self.side[hash as usize & (SIDE - 1)] = Kept { hash, epoch, score, ret };
    }

    /// The leaf of a score read from the hash table.
    pub fn find(&self, hash: u64, score: i32) -> Ret {
        if score.abs() >= MATE_IN_MAX || self.side.is_empty() {
            return Err(NO_MATE);
        }
        let k = &self.side[hash as usize & (SIDE - 1)];
        if k.hash == hash && k.epoch == self.epoch && k.score == score { k.ret } else { Err(NO_LOST) }
    }

    /// Every evaluated position has the same chance of being `uniform`.
    pub fn evaluated(&mut self, pos: &Position, ply: usize) {
        if self.side.is_empty() {
            return;
        }
        self.evals += 1;
        if self.below(self.evals) == 0 {
            self.uniform = Some((*pos, ply));
        }
    }

    /// A call that returned `value` for `stm`.
    pub fn finished(&mut self, stm: usize, value: i32, depth: i32, ply: usize, ret: &Ret) {
        if self.singular > 0 || self.side.is_empty() {
            return;
        }
        let row = if depth == 0 { 0 } else if depth <= 3 { 1 } else { 2 };
        let column = match ret {
            Ok(l) => {
                let there = if l.pos.stm == stm { l.value } else { -l.value };
                if l.mixed { 1 } else if there == value { 0 } else { 2 }
            }
            Err(why) => 3 + *why as usize,
        };
        self.counts.n[row][column] += 1;
        if let Ok(leaf) = ret {
            if self.check_evals && self.counts.n[row][column] % 64 == 0 {
                if let Some(net) = nnue::network() {
                    self.counts.evals_checked += 1;
                    self.counts.evals_wrong += (nnue::evaluate_fresh(net, &leaf.pos) != leaf.raw) as u64;
                }
            }
            let d = depth as usize;
            self.per_depth[d].0 += 1;
            let seen = self.per_depth[d].0;
            if self.below(seen) == 0 {
                self.per_depth[d].1 = Some(Taken { leaf: *leaf, depth, ply, value });
            }
        }
    }

    /// A depth drawn uniformly among those with a leaf, and its node.
    pub fn draw(&mut self) -> Option<Taken> {
        let present: Vec<Taken> = self.per_depth.iter().filter_map(|d| d.1).collect();
        if present.is_empty() {
            return None;
        }
        let k = self.below(present.len() as u64) as usize;
        Some(present[k])
    }
}

fn key(p: &Position) -> ([u64; 6], u64, usize) {
    (p.pieces, p.colors[0], p.stm)
}

pub fn run(args: &[String]) {
    let (input, output) = (&args[0], &args[1]);
    let (mut nodes, mut threads, mut seed) = (5000u64, 1usize, 1u64);
    for kv in args[2..].chunks(2) {
        match kv[0].as_str() {
            "nodes" => nodes = kv[1].parse().unwrap(),
            "threads" => threads = kv[1].parse().unwrap(),
            "seed" => seed = kv[1].parse().unwrap(),
            other => panic!("bad option {other}"),
        }
    }
    let check_evals = std::env::var("OBS_MUL").is_err();
    let data = std::fs::read(input).unwrap();
    let starts = games(&data);
    let out = Mutex::new(std::io::BufWriter::new(std::fs::File::create(output).unwrap()));
    let total = Mutex::new(Counts::default());
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let (data, starts, out, total, next) = (&data, &starts, &out, &total, &next);
            std::thread::Builder::new()
                .stack_size(256 << 20)
                .spawn_scoped(scope, move || {
                    let mut w = Worker::new(0, Shared::new(8, 1));
                    w.track.check_evals = check_evals;
                    loop {
                        let g = next.fetch_add(1, Relaxed);
                        if g + 1 >= starts.len() {
                            break;
                        }
                        let own: Vec<Position> = data[starts[g] * 32..starts[g + 1] * 32]
                            .chunks_exact(32)
                            .filter(|r| !beside(r))
                            .map(record_position)
                            .collect();
                        w.track.start(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93) ^ (g as u64 + 1).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
                        // Drawn first, so the root is the same in every tree.
                        let root = own[w.track.below(own.len() as u64) as usize];
                        w.sh.tt.clear();
                        w.clear();
                        w.keys.clear();
                        w.sh.stop.store(false, Relaxed);
                        w.sh.tt.new_search();
                        let limits =
                            Limits { soft_nodes: Some(nodes), nodes: Some(nodes * 8), silent: true, ..Limits::default() };
                        let res = w.iterate(&root, &limits);
                        let (Some(t), Some((u, uply))) = (w.track.draw(), w.track.uniform) else { continue };
                        let game: HashSet<_> = own.iter().map(key).collect();
                        let mut near = HashSet::new();
                        for p in &own {
                            let legal = p.legal_moves();
                            for &m in legal.as_slice() {
                                let mut n = *p;
                                n.make(m);
                                near.insert(key(&n));
                            }
                        }
                        let place = |p: &Position| {
                            if game.contains(&key(p)) { 0 } else if near.contains(&key(p)) { 1 } else { 2 }
                        };
                        let l = &t.leaf;
                        writeln!(
                            out.lock().unwrap(),
                            "{g};{};{};{};{};{};{};{};{};{};{};{};{};{};{uply};{};{};{}",
                            l.pos.fen(), l.raw, l.corrected, l.value, l.how, l.dist, l.null as u8, l.mixed as u8,
                            t.depth, t.ply, t.value, place(&l.pos), u.fen(), place(&u), res.nodes, root.fen()
                        )
                        .unwrap();
                    }
                    let mut all = total.lock().unwrap();
                    for (a, b) in all.n.iter_mut().flatten().zip(w.track.counts.n.iter().flatten()) {
                        *a += b;
                    }
                    all.evals_checked += w.track.counts.evals_checked;
                    all.evals_wrong += w.track.counts.evals_wrong;
                })
                .unwrap();
        }
    });
    let all = total.into_inner().unwrap();
    println!("finished nodes: exact, changed on the way, unexplained | draw, mate, futility bound, lost, other");
    for (name, row) in ["quiescence", "depth 1-3", "depth 4+"].iter().zip(&all.n) {
        let sum: u64 = row.iter().sum();
        let share: Vec<String> = row.iter().map(|&x| format!("{:.3}%", 100.0 * x as f64 / sum.max(1) as f64)).collect();
        println!("{name:11} {sum:11} {}", share.join(" "));
    }
    println!("leaf evaluations recomputed: {}, different: {}", all.evals_checked, all.evals_wrong);
}
