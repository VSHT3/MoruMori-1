//! `MoruMori-1 smp <threads> <depth|nodes|ms> <n> <positions> [name=value ...]`:
//! what helper threads are worth (feature `smp-stats`).
//!
//! By default the threads take turns (`smp_turns` nodes each), so the counts
//! repeat exactly, do not depend on the machine, and a thread's own nodes
//! stand for time. With `smp_turns=0` they run freely and time is time.
//! One JSON line for each position. With `log=1` every visit past the hash
//! table is kept and sorted into: new; done before by the same thread; being
//! done at that moment by another thread; done before by another one (same
//! position, the same depth or more).

use crate::position::Position;
use crate::search::{self, Limits, Shared, Worker};
use crate::types::*;
use std::io::Write;

#[derive(Clone, Copy)]
pub struct Visit {
    key: u64,
    from: u32,
    to: u32,
    depth: u8,
    thread: u8,
    /// Why the hash table did not answer: 0 a principal-variation node, 1 the
    /// bound says nothing of this window, 2 the entry is shallower, 3 none.
    why: u8,
}

/// What a thread notes down as it searches.
#[derive(Default)]
pub struct Log {
    on: bool,
    pub visits: Vec<Visit>,
    /// Depth, own nodes, microseconds, best move, score of each iteration.
    pub finished: Vec<(i32, u64, u64, Move, i32)>,
    /// Nodes that failed high, and those whose first move did it.
    cuts: [u64; 2],
    /// Nodes of depth 3 or more with a score that says more than a bound the
    /// evaluation already meets: count, absolute error of the network, and
    /// what the corrections leave of it.
    errors: [u64; 3],
}

impl Log {
    #[inline(always)]
    pub fn visit(&mut self, key: u64, depth: i32, now: u64, pv: bool, entry: &Option<crate::tt::TTEntry>) {
        if self.on {
            let why = match entry {
                _ if pv => 0,
                Some(e) if e.bound == crate::tt::BOUND_NONE => 3,
                Some(e) if e.depth >= depth => 1,
                Some(_) => 2,
                None => 3,
            };
            self.visits.push(Visit { key, from: now as u32, to: 0, depth: depth.min(255) as u8, thread: 0, why });
        }
    }

    #[inline(always)]
    pub fn leave(&mut self, at: usize, now: u64) {
        if self.on && at < self.visits.len() && self.visits[at].to == 0 {
            self.visits[at].to = now as u32;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn node(&mut self, depth: i32, cut: bool, tried: usize, in_check: bool, score: i32, raw: i32, eval: i32, alpha: i32, beta: i32) {
        if cut {
            self.cuts[0] += 1;
            self.cuts[1] += (tried == 1) as u64;
        }
        if depth >= 3 && !in_check && score.abs() < 2000 {
            let error = |e: i32| {
                // Only what the bound proves counts as an error.
                if score >= beta { (score - e).max(0) } else if score <= alpha { (e - score).max(0) } else { (score - e).abs() }
            };
            self.errors[0] += 1;
            self.errors[1] += error(raw) as u64;
            self.errors[2] += error(eval) as u64;
        }
    }
}

/// Visits of all threads by class (new, own, at once, after another) for
/// quiescence, depth 1 to 3, and 4 or more; and why the table did not answer
/// the last two classes at depth 4 or more.
fn sort_visits(workers: &mut [Worker]) -> ([[u64; 4]; 3], [[u64; 4]; 2]) {
    let mut whys = [[0; 4]; 2];
    let mut all = Vec::with_capacity(workers.iter().map(|w| w.log.visits.len()).sum());
    for (i, w) in workers.iter_mut().enumerate() {
        all.extend(w.log.visits.iter().map(|v| Visit { thread: i as u8, to: v.to.max(v.from), ..*v }));
        w.log.visits.clear();
    }
    all.sort_unstable_by_key(|v| (v.key, v.from, v.thread));
    let mut count = [[0; 4]; 3];
    for same in all.chunk_by(|a, b| a.key == b.key) {
        for (i, v) in same.iter().enumerate() {
            let (mut own, mut now, mut done) = (false, false, false);
            for e in &same[..i] {
                if e.depth < v.depth {
                    continue;
                }
                if e.thread == v.thread {
                    own = true;
                } else if e.to > v.from {
                    now = true;
                } else {
                    done = true;
                }
            }
            let class = if own { 1 } else if now { 2 } else if done { 3 } else { 0 };
            count[match v.depth { 0 => 0, 1..=3 => 1, _ => 2 }][class] += 1;
            if v.depth >= 4 && (class == 1 || class == 3) {
                whys[class / 2][v.why as usize] += 1;
            }
        }
    }
    (count, whys)
}

fn positions(file: &str) -> String {
    std::fs::read_to_string(file).expect("positions")
}

/// Set a parameter; only a build with `tune` has any.
fn set_param(_name: &str, _value: i32) -> bool {
    #[cfg(feature = "tune")]
    return crate::params::set(_name, _value);
    #[cfg(not(feature = "tune"))]
    false
}

pub fn run(args: &[String]) {
    let usage = "usage: smp <threads> <depth|nodes|ms> <n> <file> [name=value ...]";
    let [threads, unit, n, file, set @ ..] = args else { panic!("{usage}") };
    let threads: usize = threads.parse().expect(usage);
    let n: u64 = n.parse().expect(usage);
    set_param("smp_turns", 128);
    let (mut hash, mut log, mut from, mut step) = (256, false, 0, 1);
    for s in set {
        let (name, value) = s.split_once('=').expect(usage);
        let value: i32 = value.parse().expect(usage);
        match name {
            "hash" => hash = value as usize,
            "log" => log = value != 0,
            "from" => from = value as usize,
            "step" => step = value as usize,
            _ => assert!(set_param(name, value), "no parameter {name}"),
        }
    }
    search::init_tables();
    let mut limits = Limits { silent: true, ..Limits::default() };
    match unit.as_str() {
        "depth" => limits.depth = Some(n as i32),
        "nodes" => limits.nodes = Some(n),
        "ms" => limits.movetime = Some(n),
        _ => panic!("{usage}"),
    }
    let text = positions(file);
    let sh = Shared::new(hash, threads);
    let mut workers: Vec<_> = (0..threads).map(|i| Worker::new(i, sh.clone())).collect();
    let run = || {
        for (i, line) in text.lines().enumerate().skip(from).step_by(step) {
            sh.tt.clear();
            for w in &mut workers {
                w.clear();
            }
            // Earlier positions of the game come first, separated by `;`:
            // they are searched too, to fill the tables as in a game.
            let mut pos = Position::startpos();
            let mut parts = line.split(';').peekable();
            while let Some(fen) = parts.next() {
                pos = Position::from_fen(fen).expect("position");
                for w in &mut workers {
                    w.log = Log { on: log && parts.peek().is_none(), ..Default::default() };
                    w.keys.clear();
                }
                sh.stop.store(false, std::sync::atomic::Ordering::Relaxed);
                if parts.peek().is_some() {
                    search::go(&mut workers, &pos, &limits, |_| ());
                }
            }
            let start = std::time::Instant::now();
            let r = search::go(&mut workers, &pos, &limits, |_| ());
            let us = start.elapsed().as_micros();
            let nodes: Vec<_> = workers.iter().map(|w| w.nodes).collect();
            let ends: Vec<_> =
                workers[0].log.finished.iter().map(|(d, n, t, m, s)| format!("[{d},{n},{t},\"{}\",{s}]", m.to_uci())).collect();
            let depths: Vec<_> = workers.iter().map(|w| w.log.finished.len()).collect();
            let sum = |f: &dyn Fn(&Worker) -> u64| workers.iter().map(f).sum::<u64>();
            let (cuts, errors) = ([0, 1].map(|k| sum(&|w| w.log.cuts[k])), [0, 1, 2].map(|k| sum(&|w| w.log.errors[k])));
            let (classes, whys) = sort_visits(&mut workers);
            println!(
                "{{\"i\":{i},\"best\":\"{}\",\"score\":{},\"us\":{us},\"nodes\":{nodes:?},\"depths\":{depths:?},\"cuts\":{cuts:?},\"errors\":{errors:?},\"visits\":{classes:?},\"whys\":{whys:?},\"ends\":[{}]}}",
                r.best.to_uci(),
                r.score,
                ends.join(",")
            );
            std::io::stdout().flush().unwrap();
        }
    };
    std::thread::scope(|scope| {
        std::thread::Builder::new().stack_size(32 << 20).spawn_scoped(scope, run).unwrap();
    });
}

/// `judge <nodes> <hash> <file> [from step]`: each line is a FEN, a bar and
/// moves; prints for each the score of every move, by a search of its own of
/// the position after it.
pub fn judge(args: &[String]) {
    let nodes: u64 = args[0].parse().unwrap();
    let hash: usize = args[1].parse().unwrap();
    let text = positions(&args[2]);
    let from: usize = args.get(3).map_or(0, |s| s.parse().unwrap());
    let step: usize = args.get(4).map_or(1, |s| s.parse().unwrap());
    search::init_tables();
    let sh = Shared::new(hash, 1);
    let mut workers = vec![Worker::new(0, sh.clone())];
    let run = || {
        for (i, line) in text.lines().enumerate().skip(from).step_by(step) {
            let (fen, moves) = line.split_once('|').expect("fen|moves");
            let pos = Position::from_fen(fen).expect("position");
            let mut out = Vec::new();
            for m in moves.split_whitespace() {
                let mut next = pos;
                next.make(pos.parse_move(m).expect("move"));
                sh.tt.clear();
                workers[0].clear();
                workers[0].keys.clear();
                workers[0].keys.push(pos.hash);
                sh.stop.store(false, std::sync::atomic::Ordering::Relaxed);
                let limits = Limits { nodes: Some(nodes), silent: true, ..Limits::default() };
                let r = if next.legal_moves().len == 0 {
                    if next.in_check() { MATE } else { 0 }
                } else {
                    -search::go(&mut workers, &next, &limits, |_| ()).score
                };
                out.push(format!("\"{m}\":{r}"));
            }
            println!("{{\"i\":{i},\"moves\":{{{}}}}}", out.join(","));
            std::io::stdout().flush().unwrap();
        }
    };
    std::thread::scope(|scope| {
        std::thread::Builder::new().stack_size(32 << 20).spawn_scoped(scope, run).unwrap();
    });
}
