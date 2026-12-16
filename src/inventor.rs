//! Offline study of three learned search heuristics (docs/inventor.md):
//! the search logs sampled decisions, with counterfactual searches that
//! say what the decision should have been. Built only with
//! `--features inventor`; the log goes to `$INVENTOR_LOG.<n>`, one file
//! per worker. Sampling rates: `INVENTOR_RATES=a,b,c` (one in N).

use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

static NEXT: AtomicUsize = AtomicUsize::new(0);

pub struct Log {
    out: Option<BufWriter<File>>,
    rng: u64,
    /// Inside a counterfactual search: log nothing.
    pub busy: u32,
    pub rate: [u64; 3],
}

impl Log {
    pub fn new() -> Log {
        let n = NEXT.fetch_add(1, Relaxed);
        let out = std::env::var("INVENTOR_LOG").ok().map(|p| {
            BufWriter::with_capacity(1 << 16, File::create(format!("{p}.{}.{n}", std::process::id())).unwrap())
        });
        let mut rate = [2000, 3000, 30];
        if let Ok(s) = std::env::var("INVENTOR_RATES") {
            for (r, v) in rate.iter_mut().zip(s.split(',')) {
                *r = v.parse().unwrap();
            }
        }
        Log { out, rng: 0x9E37_79B9_7F4A_7C15 ^ (n as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03), busy: 0, rate }
    }

    /// True once in `rate[kind]` calls, and only when logging is on.
    #[inline(always)]
    pub fn sample(&mut self, kind: usize) -> bool {
        if self.out.is_none() || self.busy != 0 {
            return false;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng % self.rate[kind] == 0
    }

    #[inline(always)]
    pub fn on(&self) -> bool {
        self.out.is_some() && self.busy == 0
    }

    pub fn line(&mut self, s: &str) {
        if let Some(o) = self.out.as_mut() {
            o.write_all(s.as_bytes()).unwrap();
            o.write_all(b"\n").unwrap();
        }
    }
}

/// `MoruMori-1 probe IN.fen OUT nodes N threads T`: every FEN line of IN
/// searched cold (fresh table and histories) with a soft budget of N nodes
/// (hard 8N); OUT gets `score nodes depth best` per line, side to move's view.
pub fn probe(args: &[String]) {
    use crate::position::Position;
    use crate::search::{Limits, Shared, Worker};
    let (input, output) = (&args[0], &args[1]);
    let (mut nodes, mut threads) = (20000u64, 1usize);
    for kv in args[2..].chunks(2) {
        match kv[0].as_str() {
            "nodes" => nodes = kv[1].parse().unwrap(),
            "threads" => threads = kv[1].parse().unwrap(),
            k => panic!("unknown option {k}"),
        }
    }
    let lines: Vec<String> = std::fs::read_to_string(input).unwrap().lines().map(String::from).collect();
    let results: Vec<std::sync::Mutex<String>> = lines.iter().map(|_| std::sync::Mutex::new(String::new())).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(scope, || {
                    let mut worker = Worker::new(0, Shared::new(16, 1));
                    loop {
                        let i = next.fetch_add(1, Relaxed);
                        if i >= lines.len() {
                            break;
                        }
                        let pos = Position::from_fen(&lines[i]).unwrap();
                        worker.sh.tt.clear();
                        worker.clear();
                        worker.keys.clear();
                        let limits =
                            Limits { soft_nodes: Some(nodes), nodes: Some(nodes * 8), silent: true, ..Limits::default() };
                        let r = worker.iterate(&pos, &limits);
                        *results[i].lock().unwrap() = format!("{} {} {} {}", r.score, r.nodes, r.depth, r.best.to_uci());
                    }
                })
                .unwrap();
        }
    });
    let mut out = BufWriter::new(File::create(output).unwrap());
    for r in &results {
        writeln!(out, "{}", r.lock().unwrap()).unwrap();
    }
}
