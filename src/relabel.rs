//! Search recorded positions again with another budget (label study).
//!
//!   MoruMori-1 relabel IN.bin OUT.bin nodes N [threads T] [first A] [count C] [hash MB] [cold]
//!
//! Every 32-byte record of IN (layout above `datagen::pack`) in records
//! A..A+C is rebuilt, searched with a soft budget of N nodes (hard cap 8N,
//! as `datagen` does), and written to OUT unchanged except for bytes 24..26,
//! which get the new score from White's point of view. Nothing else moves:
//! the result, the flags (including the capture flag, which keeps saying
//! what the game's own search chose), the king squares and the ply.
//!
//! Beside OUT, `OUT.side` holds 8 bytes per record:
//!   0..4  nodes the search actually spent (u32)
//!   4..6  the network's static evaluation, White's point of view (i16)
//!   6     depth of the last completed iteration (u8)
//!   7     bit 0: the new best move is a capture or promotion
//!
//! What a record cannot give back: it holds no castling rights, no en
//! passant square, no fifty-move counter and no game history, so the
//! positions are searched with no castling, no en passant, halfmove 0 and
//! no earlier positions for repetitions. A position where castling was
//! still possible is therefore searched as one where it is not.
//!
//! The search state is replayed the way `datagen` builds it, so that a
//! cheap budget gets the same help from the previous moves as it did when
//! the data was made: the records of one game are searched in order on one
//! thread with an 8 MB table and the history tables kept across the game
//! and cleared at its start, and each side position (bit 3) is searched
//! right after the game position it was taken beside (the last one of a
//! lower ply). `cold` clears the table and histories before every record
//! instead. A game is what the trainer takes it to be: the ply counter
//! rising, side positions following as a block. Games are spread over the
//! threads whole, so the output does not depend on the number of threads.

use crate::datagen::{RECORD_SIZE, SIBLING_FLAG};
use crate::nnue;
use crate::position::Position;
use crate::search::{Limits, Shared, Worker};
use crate::types::*;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

pub const SIDE_SIZE: usize = 8;

fn record_position(r: &[u8]) -> Position {
    let occ = u64::from_le_bytes(r[0..8].try_into().unwrap());
    let mut board = [b'.'; 64];
    let (mut bits, mut i) = (occ, 0);
    while bits != 0 {
        let sq = pop_lsb(&mut bits);
        board[sq] = b"PNBRQKpnbrqk"[((r[8 + i / 2] >> (4 * (i & 1))) & 15) as usize];
        i += 1;
    }
    let mut fen = String::with_capacity(90);
    for rank in (0..8).rev() {
        let mut empty = 0;
        for file in 0..8 {
            match board[rank * 8 + file] {
                b'.' => empty += 1,
                c => {
                    if empty > 0 {
                        fen.push((b'0' + empty) as char);
                        empty = 0;
                    }
                    fen.push(c as char);
                }
            }
        }
        if empty > 0 {
            fen.push((b'0' + empty) as char);
        }
        if rank > 0 {
            fen.push('/');
        }
    }
    fen.push_str(if r[27] & 1 == 0 { " w - - 0 1" } else { " b - - 0 1" });
    Position::from_fen(&fen).unwrap_or_else(|e| panic!("bad record ({e}): {fen}"))
}

fn ply(r: &[u8]) -> u16 {
    u16::from_le_bytes([r[30], r[31]])
}

fn beside(r: &[u8]) -> bool {
    r[27] & SIBLING_FLAG != 0
}

/// Start of every game in `data` (records), as the trainer's `look_ahead`
/// sees them, plus the end.
fn games(data: &[u8]) -> Vec<usize> {
    let n = data.len() / RECORD_SIZE;
    let rec = |i: usize| &data[i * RECORD_SIZE..(i + 1) * RECORD_SIZE];
    let mut starts = vec![0];
    for i in 1..n {
        let (a, b) = (rec(i - 1), rec(i));
        if !beside(b) && (beside(a) || ply(b) <= ply(a)) {
            starts.push(i);
        }
    }
    starts.push(n);
    starts
}

/// Order in which a game's records are searched: each side position right
/// after the last game position below its ply.
fn order(game: &[u8]) -> Vec<usize> {
    let n = game.len() / RECORD_SIZE;
    let rec = |i: usize| &game[i * RECORD_SIZE..(i + 1) * RECORD_SIZE];
    let own: Vec<usize> = (0..n).filter(|&i| !beside(rec(i))).collect();
    let mut side: Vec<usize> = (0..n).filter(|&i| beside(rec(i))).collect();
    side.sort_by_key(|&i| (ply(rec(i)), i));
    let mut out = Vec::with_capacity(n);
    let mut s = 0;
    for (k, &g) in own.iter().enumerate() {
        out.push(g);
        let next = own.get(k + 1).map_or(u16::MAX, |&h| ply(rec(h)));
        while s < side.len() && ply(rec(side[s])) <= next {
            out.push(side[s]);
            s += 1;
        }
    }
    out.extend_from_slice(&side[s..]);
    out
}

fn relabel_game(worker: &mut Worker, game: &mut [u8], side: &mut [u8], nodes: u64, cold: bool) {
    worker.sh.tt.clear();
    worker.clear();
    for i in order(game) {
        if cold {
            worker.sh.tt.clear();
            worker.clear();
        }
        let r = &mut game[i * RECORD_SIZE..(i + 1) * RECORD_SIZE];
        let pos = record_position(r);
        worker.sh.stop.store(false, Relaxed);
        worker.sh.tt.new_search();
        worker.keys.clear();
        let limits = Limits { soft_nodes: Some(nodes), nodes: Some(nodes * 8), silent: true, ..Limits::default() };
        let res = worker.iterate(&pos, &limits);
        let white = |s: i32| if pos.stm == WHITE { s } else { -s };
        r[24..26].copy_from_slice(&(white(res.score).clamp(-32000, 32000) as i16).to_le_bytes());
        let eval = nnue::network().map_or(0, |net| nnue::evaluate_fresh(net, &pos));
        let s = &mut side[i * SIDE_SIZE..(i + 1) * SIDE_SIZE];
        s[0..4].copy_from_slice(&(res.nodes.min(u32::MAX as u64) as u32).to_le_bytes());
        s[4..6].copy_from_slice(&(white(eval).clamp(-32000, 32000) as i16).to_le_bytes());
        s[6] = res.depth.clamp(0, 255) as u8;
        s[7] = res.best.is_noisy() as u8;
    }
}

pub fn run(args: &[String]) {
    let (Some(input), Some(output)) = (args.first(), args.get(1)) else {
        eprintln!(
            "usage: MoruMori-1 relabel IN.bin OUT.bin nodes N [threads T] [first A] [count C] [hash MB] [cold]\n\
             \x20      search every record again with N nodes; OUT gets the new scores, OUT.side\n\
             \x20      the nodes spent and the static evaluation (see src/relabel.rs)"
        );
        std::process::exit(2);
    };
    let (mut nodes, mut threads, mut first, mut count, mut hash, mut cold) = (0u64, 1usize, 0u64, u64::MAX, 8usize, false);
    let mut i = 2;
    while i < args.len() {
        if args[i] == "cold" {
            cold = true;
            i += 1;
            continue;
        }
        let value = args.get(i + 1).and_then(|v| v.parse::<u64>().ok());
        match (args[i].as_str(), value) {
            ("nodes", Some(v)) => nodes = v.max(1),
            ("threads", Some(v)) => threads = (v as usize).max(1),
            ("first", Some(v)) => first = v,
            ("count", Some(v)) => count = v,
            ("hash", Some(v)) => hash = (v as usize).max(1),
            (name, _) => {
                eprintln!("bad option '{name}'");
                std::process::exit(2);
            }
        }
        i += 2;
    }
    if nodes == 0 {
        eprintln!("relabel: give a budget (nodes N)");
        std::process::exit(2);
    }
    let mut data = std::fs::read(input).unwrap_or_else(|e| {
        eprintln!("cannot read {input}: {e}");
        std::process::exit(1);
    });
    let total = (data.len() / RECORD_SIZE) as u64;
    let first = first.min(total) as usize;
    let last = (first as u64).saturating_add(count).min(total) as usize;
    data.truncate(last * RECORD_SIZE);
    data.drain(..first * RECORD_SIZE);
    let n = last - first;
    let starts = games(&data);
    eprintln!(
        "relabel: records {first}..{last} of {input} ({} games), {nodes} nodes, {threads} threads, {hash} MB, {}, network {}",
        starts.len() - 1,
        if cold { "cold" } else { "state kept through each game" },
        if nnue::network().is_some() { "loaded" } else { "none (hand-written evaluation)" }
    );

    // Each game is its own slice of the data, searched whole by one thread.
    let mut side = vec![0u8; n * SIDE_SIZE];
    let mut jobs: Vec<(&mut [u8], &mut [u8])> = Vec::with_capacity(starts.len());
    {
        let (mut d, mut s) = (data.as_mut_slice(), side.as_mut_slice());
        for w in starts.windows(2) {
            let len = w[1] - w[0];
            let (dg, dr) = d.split_at_mut(len * RECORD_SIZE);
            let (sg, sr) = s.split_at_mut(len * SIDE_SIZE);
            jobs.push((dg, sg));
            (d, s) = (dr, sr);
        }
    }
    let jobs: Vec<Mutex<(&mut [u8], &mut [u8])>> = jobs.into_iter().map(Mutex::new).collect();
    let next = AtomicUsize::new(0);
    let done = AtomicU64::new(0);
    let start = std::time::Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let (jobs, next, done) = (&jobs, &next, &done);
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(scope, move || {
                    let mut worker = Worker::new(0, Shared::new(hash, 1));
                    loop {
                        let j = next.fetch_add(1, Relaxed);
                        let Some(job) = jobs.get(j) else { break };
                        let mut job = job.lock().unwrap();
                        let (game, side) = &mut *job;
                        relabel_game(&mut worker, game, side, nodes, cold);
                        let records = (game.len() / RECORD_SIZE) as u64;
                        let before = done.fetch_add(records, Relaxed);
                        if (before + records) / 20000 != before / 20000 {
                            eprintln!(
                                "relabel: {} of {n} records, {:.0} s",
                                before + records,
                                start.elapsed().as_secs_f64()
                            );
                        }
                    }
                })
                .expect("failed to start a relabel thread");
        }
    });
    drop(jobs);
    let spent: u64 =
        side.chunks_exact(SIDE_SIZE).map(|s| u32::from_le_bytes(s[0..4].try_into().unwrap()) as u64).sum();
    std::fs::write(output, &data).unwrap_or_else(|e| {
        eprintln!("cannot write {output}: {e}");
        std::process::exit(1);
    });
    let side_path = format!("{output}.side");
    std::fs::write(&side_path, &side).unwrap_or_else(|e| {
        eprintln!("cannot write {side_path}: {e}");
        std::process::exit(1);
    });
    let secs = start.elapsed().as_secs_f64();
    println!(
        "relabel: {n} records, {spent} nodes ({:.0} per record), {secs:.1} s, {:.0} nodes/s, wrote {output} and {side_path}",
        spent as f64 / n.max(1) as f64,
        spent as f64 / secs
    );
}

/// `pathlog IN.bin OUT EVERY NODES THREADS`: search every record afresh and write down one node in EVERY
/// with what the network said there and up to three plies before (48 bytes, see `Worker::path_log`).
pub fn path_log(args: &[String]) {
    let data = std::fs::read(&args[0]).unwrap();
    let [every, nodes, threads] = [2, 3, 4].map(|i| args[i].parse::<u64>().unwrap());
    let (next, out) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for t in 0..threads {
            let (data, next, out) = (&data, &next, &out);
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(scope, move || {
                    let mut worker = Worker::new(0, Shared::new(32, 1));
                    worker.log_every = every + t;
                    while let Some(r) = data.chunks_exact(RECORD_SIZE).nth(next.fetch_add(1, Relaxed)) {
                        worker.sh.tt.clear();
                        worker.clear();
                        worker.sh.stop.store(false, Relaxed);
                        worker.sh.tt.new_search();
                        worker.keys.clear();
                        let limits = Limits { nodes: Some(nodes), silent: true, ..Limits::default() };
                        worker.iterate(&record_position(r), &limits);
                    }
                    out.lock().unwrap().append(&mut worker.log);
                })
                .unwrap();
        }
    });
    std::fs::write(&args[1], out.into_inner().unwrap()).unwrap();
}
