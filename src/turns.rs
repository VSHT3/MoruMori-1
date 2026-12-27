//! `MoruMori-1 turns <positions> <from> <count> <threads> <nodes>`: a laboratory, not
//! for `main`. The threads take turns of `T_NODES` nodes, so hundreds of them
//! behave on one processor as if each had its own, and a thread's own nodes
//! stand for time. One JSON line a position.

use crate::position::Position;
use crate::search::{self, Limits, Shared};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};

pub static ON: AtomicBool = AtomicBool::new(false);
pub static LOG: AtomicBool = AtomicBool::new(false);
/// Tests of hash moves: asked, answered by the table of `told`.
pub static ASKED: AtomicU64 = AtomicU64::new(0);
pub static HEARD: AtomicU64 = AtomicU64::new(0);
/// Log2 of the size of `told`, and a form of helpers to try.
pub static BITS: AtomicUsize = AtomicUsize::new(18);
pub static FORM: AtomicUsize = AtomicUsize::new(0);
pub const T_NODES: u64 = 128;

static STATE: Mutex<(usize, Vec<bool>)> = Mutex::new((0, Vec::new()));
static BELLS: [Condvar; 1024] = [const { Condvar::new() }; 1024];
/// Turns so far: the clock of the visits.
static CLOCK: AtomicU64 = AtomicU64::new(0);

/// As a UCI engine: `MORU_TURNS=<form>`. A search is to be given nodes, for all threads together.
pub fn from_environment() {
    if let Some(form) = std::env::var("MORU_TURNS").ok().and_then(|f| f.parse().ok()) {
        FORM.store(form, Relaxed);
        ON.store(true, Relaxed);
    }
}

/// All threads of a search take part, the first begins.
pub fn deal(threads: usize) {
    *STATE.lock().unwrap() = (0, vec![true; threads]);
}

pub fn wait(id: usize) {
    let state = STATE.lock().unwrap();
    drop(BELLS[id].wait_while(state, |s| s.0 != id).unwrap());
}

pub fn pass(id: usize, leaving: bool) {
    let mut state = STATE.lock().unwrap();
    CLOCK.fetch_add(1, Relaxed);
    state.1[id] = !leaving;
    let n = state.1.len();
    let Some(next) = (1..=n).map(|k| (id + k) % n).find(|&i| state.1[i]) else { return };
    if next == id {
        return;
    }
    state.0 = next;
    BELLS[next].notify_one();
    if !leaving {
        drop(BELLS[id].wait_while(state, |s| s.0 != id).unwrap());
    }
}

#[derive(Default)]
pub struct Notes {
    /// Key, turn of the beginning and the end, depth, and why the table did not
    /// answer (0 none, 1 evaluation only, 2 shallower, 3 the bound, 4 main line)
    /// of every node of depth 4 or more that it did not; and the nodes below it
    /// that no other such node lies between; and how deep a result the table
    /// holds when it is left (0: none).
    pub visits: Vec<(u64, u32, u32, u8, u8, u32, u8)>,
    /// Nodes below the present one that belong to visits.
    pub below: u64,
    /// Depth, own nodes, best move, score.
    pub finished: Vec<(i32, u64, String, i32)>,
}

impl Notes {
    #[inline(always)]
    pub fn visit(&mut self, key: u64, depth: i32, pv: bool, entry: &Option<crate::tt::TTEntry>) {
        if LOG.load(Relaxed) && depth >= 4 {
            let why = match entry {
                _ if pv => 4,
                None => 0,
                Some(e) if e.bound == 0 => 1,
                Some(e) if e.depth < depth => 2,
                _ => 3,
            };
            self.visits.push((key, CLOCK.load(Relaxed) as u32, 0, depth.min(255) as u8, why, 0, 0));
        }
    }
    #[inline(always)]
    pub fn leave(&mut self, tt: &crate::tt::TT, at: usize, nodes: u64, kept: u64) {
        if self.visits.get(at).is_some_and(|v| v.2 == 0) {
            let known = tt.probe(self.visits[at].0, 0).filter(|e| e.bound != 0);
            self.visits[at].6 = known.map_or(0, |e| e.depth as u8);
            self.visits[at].2 = CLOCK.load(Relaxed) as u32 + 1;
            self.visits[at].5 = (nodes - self.below) as u32;
            self.below = kept + nodes;
        } else {
            self.below += kept;
        }
    }
}

pub fn run(args: &[String]) {
    let n = |i: usize| args.get(i).and_then(|s| s.parse::<usize>().ok()).unwrap();
    let fens = std::fs::read_to_string(&args[0]).unwrap();
    let (from, count, threads, nodes) = (n(1), n(2), n(3), n(4));
    let hash = args.get(5).map_or(256, |s| s.parse().unwrap());
    BITS.store(args.get(6).map_or(18, |s| s.parse().unwrap()), Relaxed);
    FORM.store(args.get(7).map_or(0, |s| s.parse().unwrap()), Relaxed);
    ON.store(true, Relaxed);
    LOG.store(true, Relaxed);
    let sh = Shared::new(hash, threads);
    let mut workers = search::workers(&sh);
    for (at, fen) in fens.lines().enumerate().skip(from).take(count) {
        let pos = Position::from_fen(fen).unwrap();
        sh.tt.clear();
        search::clear(&mut workers);
        for c in [&ASKED, &HEARD, &CLOCK] {
            c.store(0, Relaxed);
        }
        sh.stop.store(false, Relaxed);
        for w in workers.iter_mut() {
            w.notes = Notes::default();
            w.keys.clear();
        }
        // `node_limit` counts the nodes of all threads.
        let limits = Limits { nodes: Some((nodes * threads) as u64), silent: true, ..Limits::default() };
        let r = std::thread::scope(|s| {
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(s, || search::go(&mut workers, &pos, &limits, |_| ()))
                .unwrap()
                .join()
                .unwrap()
        });
        // Work done twice: by class (new, own, running in another thread, done by
        // another) and by why the table did not answer, for depth 4 to 7 and 8 on.
        let mut all: Vec<((u64, u32, u32, u8, u8, u32, u8), u16)> = Vec::new();
        for (i, w) in workers.iter().enumerate() {
            all.extend(w.notes.visits.iter().map(|v| (*v, i as u16)));
        }
        all.sort_unstable();
        let mut count = [[[0u64; 5]; 4]; 2];
        // Of the work done before, own or another's, that the table holds too
        // shallow or not at all: once held deep enough, or 1, 2, 3 or more plies less.
        let mut fate = [0u64; 5];
        for same in all.chunk_by(|a, b| a.0.0 == b.0.0) {
            for (i, (v, id)) in same.iter().enumerate() {
                let deep = || same[..i].iter().filter(|(e, _)| e.3 >= v.3);
                let class = if deep().any(|e| e.1 == *id) {
                    1
                } else if deep().any(|(e, _)| e.2 != 0 && e.2 <= v.1) {
                    3
                } else if deep().next().is_some() {
                    2
                } else {
                    0
                };
                count[(v.3 >= 8) as usize][class][v.4 as usize] += v.5 as u64;
                if class % 2 == 1 && v.4 <= 2 {
                    let left = deep().filter(|(e, _)| e.2 != 0 && e.2 <= v.1).map(|(e, _)| e.6).max().unwrap_or(0);
                    fate[if left >= v.3 { 0 } else { (v.3 - left).min(4) as usize }] += v.5 as u64;
                }
            }
        }
        let moves: Vec<String> = workers.iter().map(|w| w.notes.finished.last().map_or(String::new(), |f| f.2.clone())).collect();
        let depths: Vec<i32> = workers.iter().map(|w| w.notes.finished.last().map_or(0, |f| f.0)).collect();
        println!(
            "{{\"at\":{at},\"threads\":{threads},\"best\":\"{}\",\"score\":{},\"nodes\":{},\"asked\":{},\"heard\":{},\"visits\":{},\"count\":{count:?},\"fate\":{fate:?},\"full\":{},\"main\":{:?},\"moves\":{moves:?},\"depths\":{depths:?}}}",
            r.best.to_uci(), r.score, r.nodes, ASKED.load(Relaxed), HEARD.load(Relaxed), all.len(), sh.tt.hashfull(),
            workers[0].notes.finished.iter().map(|f| (f.0, f.1, f.2.as_str(), f.3)).map(|f| format!("{}:{}:{}:{}", f.0, f.1, f.2, f.3)).collect::<Vec<_>>(),
        );
    }
}
