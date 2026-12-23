//! `MoruMori-1 smp <threads> <depth N|nodes N> <positions|bench> [name=value ...]`:
//! what helper threads are worth, counted in nodes (feature `smp-stats`).
//!
//! The threads take turns (`smp_turns`), so the counts repeat exactly and do
//! not depend on the machine, and the main thread's nodes stand for time.
//! One line per position: index, best move, score, the main thread's nodes,
//! all nodes, the iteration each helper was in at the end relative to the
//! main thread's, and for all nodes and for those of depth 4 or more: nodes
//! searched past the hash table, different ones (position and depth) among
//! them, the helpers' share, and how many of the helpers' the main thread
//! searched as well. Then the main thread's nodes at the end of each
//! iteration, and the processor time of all threads in the C library's ticks.
//! With `smp_turns=0` the threads run freely: nodes for each tick then show
//! what sharing a table costs in speed.

use crate::params;
use crate::position::Position;
use crate::search::{self, Limits, Shared, Worker};
use std::collections::HashSet;

unsafe extern "C" {
    /// Processor time of the process.
    fn clock() -> std::ffi::c_long;
}

/// What a thread notes down as it searches.
#[derive(Default)]
pub struct Log {
    /// Position and depth of every node searched past the hash table.
    pub visits: Vec<(u64, u8)>,
    /// Nodes of this thread when it finished each iteration.
    pub finished: Vec<(i32, u64)>,
    /// The iteration it was in at the end.
    pub depth: i32,
}

pub fn run(args: &[String]) {
    let usage = "usage: smp <threads> <depth|nodes> <n> <file|bench> [name=value ...]";
    let [threads, unit, n, file, set @ ..] = args else { panic!("{usage}") };
    let threads: usize = threads.parse().expect(usage);
    let n: u64 = n.parse().expect(usage);
    params::set("smp_turns", 128);
    let mut hash = 16;
    for s in set {
        let (name, value) = s.split_once('=').expect(usage);
        let value = value.parse().expect(usage);
        if name == "hash" {
            hash = value as usize;
        } else {
            assert!(params::set(name, value), "no parameter {name}");
        }
    }
    search::init_tables();
    let mut limits = Limits { silent: true, ..Limits::default() };
    match unit.as_str() {
        "depth" => limits.depth = Some(n as i32),
        "nodes" => limits.nodes = Some(n),
        _ => panic!("{usage}"),
    }
    let text = if file == "bench" { crate::bench::POSITIONS.join("\n") } else { std::fs::read_to_string(file).expect("positions") };
    let sh = Shared::new(hash, threads);
    let mut workers = Worker::team(&sh);
    let run = || {
        for (i, line) in text.lines().enumerate() {
            let fen: Vec<&str> = line.split_whitespace().collect();
            let fen = if fen.len() < 6 { format!("{} 0 1", fen[..4].join(" ")) } else { line.to_string() };
            let pos = Position::from_fen(&fen).expect("position");
            sh.tt.clear();
            Worker::clear_team(&mut workers);
            for w in &mut workers {
                w.log = Default::default();
                w.keys.clear();
            }
            sh.stop.store(false, std::sync::atomic::Ordering::Relaxed);
            let before = unsafe { clock() };
            let result = search::go(&mut workers, &pos, &limits);
            let spent = unsafe { clock() } - before;
            print!("{i} {} {} {} {}", result.best.to_uci(), result.score, workers[0].nodes, result.nodes);
            let ahead: Vec<_> = workers[1..].iter().map(|w| (w.log.depth - workers[0].log.depth).to_string()).collect();
            print!(" ahead {}", if ahead.is_empty() { "-".into() } else { ahead.join(",") });
            for least in [1, 4] {
                let seen = |w: &Worker| w.log.visits.iter().filter(|v| v.1 >= least).copied().collect::<Vec<_>>();
                let main: HashSet<_> = seen(&workers[0]).into_iter().collect();
                let mut all = main.clone();
                let (mut total, mut helpers, mut twice) = (seen(&workers[0]).len(), 0, 0);
                for w in &workers[1..] {
                    let v = seen(w);
                    total += v.len();
                    helpers += v.len();
                    twice += v.iter().filter(|x| main.contains(x)).count();
                    all.extend(v);
                }
                print!(" visits{least} {total} {} {helpers} {twice}", all.len());
            }
            let ends: Vec<_> = workers[0].log.finished.iter().map(|(d, n)| format!("{d}:{n}")).collect();
            println!(" ends {} cpu {spent}", ends.join(","));
        }
    };
    std::thread::scope(|scope| {
        std::thread::Builder::new().stack_size(32 << 20).spawn_scoped(scope, run).unwrap();
    });
}
