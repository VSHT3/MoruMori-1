//! Autopsy tool: play adjudicated games on to their natural end.
//!
//!   MoruMori-1 replay IN OUT nodes N [threads T]
//!
//! IN holds the lines `DA_ENDS` writes (reason, result, ply, records, side
//! records, FEN, scores); each FEN is played on with N nodes per move and no
//! adjudication but a mate score, to mate, stalemate, the fifty-move rule,
//! insufficient material, threefold repetition or 400 more plies. OUT gets
//! `line reason old new plies how` per game.

use crate::datagen::search;
use crate::position::Position;
use crate::search::{Shared, Worker};
use crate::types::*;
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

fn play_on(worker: &mut Worker, fen: &str, nodes: u64) -> (u8, usize, &'static str) {
    worker.sh.tt.clear();
    worker.clear();
    let mut pos = Position::from_fen(fen).expect("a FEN the generator wrote");
    let mut history: Vec<u64> = Vec::with_capacity(512);
    for plies in 0..400 {
        if pos.legal_moves().len == 0 {
            return if !pos.in_check() {
                (1, plies, "stalemate")
            } else if pos.stm == WHITE {
                (0, plies, "mate")
            } else {
                (2, plies, "mate")
            };
        }
        if pos.halfmove >= 100 {
            return (1, plies, "fifty");
        }
        if pos.is_insufficient_material() {
            return (1, plies, "material");
        }
        if history.iter().rev().take(pos.halfmove as usize).filter(|&&h| h == pos.hash).count() >= 2 {
            return (1, plies, "repetition");
        }
        let (best, score) = search(worker, &pos, &history, nodes, None, None);
        if score.abs() >= MATE_IN_MAX {
            let white = if pos.stm == WHITE { score } else { -score };
            return (if white > 0 { 2 } else { 0 }, plies, "matescore");
        }
        history.push(pos.hash);
        pos.make(best);
    }
    (1, 400, "unresolved")
}

pub fn run(args: &[String]) {
    let (Some(input), Some(output)) = (args.first(), args.get(1)) else {
        eprintln!("usage: MoruMori-1 replay IN OUT nodes N [threads T]");
        return;
    };
    let (mut nodes, mut threads) = (5000u64, 1usize);
    let mut i = 2;
    while i + 1 < args.len() {
        match args[i].as_str() {
            "nodes" => nodes = args[i + 1].parse().unwrap(),
            "threads" => threads = args[i + 1].parse().unwrap(),
            other => panic!("bad option {other}"),
        }
        i += 2;
    }
    let text = std::fs::read_to_string(input).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let out = Mutex::new(std::fs::File::create(output).unwrap());
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let (lines, out, next) = (&lines, &out, &next);
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(scope, move || {
                    let mut worker = Worker::new(0, Shared::new(8, 1));
                    loop {
                        let k = next.fetch_add(1, Relaxed);
                        let Some(line) = lines.get(k) else { break };
                        let f: Vec<&str> = line.split('\t').collect();
                        let (new, plies, how) = play_on(&mut worker, f[5], nodes);
                        writeln!(out.lock().unwrap(), "{k}\t{}\t{}\t{new}\t{plies}\t{how}", f[0], f[1]).unwrap();
                    }
                })
                .unwrap();
        }
    });
}
