//! Study only: plays on from given positions as `datagen` does and writes every search down.
//!
//!   exam IN.txt OUT.bin threads T count N nodes N [win N] [few MEN TIMES] [spend ..]
//!
//! IN: one position a line, `<ply> <FEN>`. OUT, per position: index u32, plies u16, result u8 (White), 0, then per ply
//! 40 bytes: score for White i16, static evaluation for White i16, men u8, flags u8 (1 in check, 2 noisy best, 4 Black to
//! move), depth u8, 0, nodes u32, 0 u16, microseconds / 4 u16, then the board as in `pack` (24 bytes).

use crate::datagen::{Spend, pack};
use crate::nnue;
use crate::position::Position;
use crate::search::{Limits, Shared, Worker};
use crate::types::*;
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub fn run(args: &[String]) {
    let text = std::fs::read_to_string(&args[0]).expect("positions");
    let value = |name: &str, d: u64| args.iter().position(|a| a == name).map_or(d, |i| args[i + 1].parse().unwrap());
    let (threads, nodes, win) = (value("threads", 1) as usize, value("nodes", 3600), value("win", 600) as i32);
    let few = args.iter().position(|a| a == "few").map_or((0, 1), |i| (args[i + 1].parse::<u32>().unwrap(), args[i + 2].parse::<u64>().unwrap()));
    let spend = args.iter().position(|a| a == "spend").map(|i| Spend::parse(&args[i + 1..]).expect("spend"));
    let (first, count) = (value("first", 0) as usize, value("count", u64::MAX) as usize);
    let max = value("plies", 500) as usize;
    let lines: Vec<&str> = text.lines().skip(first).take(count).collect();
    let out = Mutex::new(std::fs::File::create(&args[1]).expect("output"));
    let next = AtomicUsize::new(0);
    let start = std::time::Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let (lines, out, next) = (&lines, &out, &next);
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(scope, move || {
                    let mut worker = Worker::new(0, Shared::new(8, 1));
                    loop {
                        let i = next.fetch_add(1, Relaxed);
                        let Some(line) = lines.get(i) else { break };
                        let (ply, fen) = line.split_once(' ').unwrap();
                        let pos = Position::from_fen(fen).unwrap();
                        let mut game = play(&mut worker, pos, ply.parse().unwrap(), nodes, few, spend, win, max);
                        game[0..4].copy_from_slice(&((first + i) as u32).to_le_bytes());
                        out.lock().unwrap().write_all(&game).unwrap();
                        if i % 1000 == 999 {
                            println!("{} of {}, {:.0} s", i + 1, lines.len(), start.elapsed().as_secs_f64());
                        }
                    }
                })
                .unwrap();
        }
    });
    println!("done: {} positions, {:.0} s", lines.len(), start.elapsed().as_secs_f64());
}

fn play(worker: &mut Worker, mut pos: Position, ply0: usize, nodes: u64, few: (u32, u64), spend: Option<Spend>, win: i32, max: usize) -> Vec<u8> {
    worker.sh.tt.clear();
    worker.clear();
    let mut out = vec![0u8; 8];
    let mut history: Vec<u64> = Vec::with_capacity(256);
    let (mut win_run, mut draw_run, mut plies) = (0, 0, 0u16);
    // The first budget needs a score from before: a short look, charged to nobody.
    let mut last = 0;
    if spend.is_some() {
        worker.sh.stop.store(false, Relaxed);
        last = worker.iterate(&pos, &Limits { soft_nodes: Some(1000), nodes: Some(8000), silent: true, ..Limits::default() }).score;
        worker.sh.tt.clear();
        worker.clear();
    }
    let result = loop {
        let ply = ply0 + history.len();
        if pos.legal_moves().len == 0 {
            break if !pos.in_check() { 1 } else if pos.stm == WHITE { 0 } else { 2 };
        }
        if pos.halfmove >= 100
            || pos.is_insufficient_material()
            || history.iter().rev().take(pos.halfmove as usize).filter(|&&h| h == pos.hash).count() >= 2
            || ply >= 500
            || plies as usize >= max
        {
            break if plies as usize >= max { 3 } else { 1 };
        }
        let men = pos.occ().count_ones();
        let budget = if men <= few.0 { nodes * few.1 } else { nodes };
        let budget = spend.map_or(budget, |s| s.budget(budget, men, last));
        worker.sh.stop.store(false, Relaxed);
        worker.sh.tt.new_search();
        worker.keys.clear();
        worker.keys.extend_from_slice(&history);
        let clock = std::time::Instant::now();
        let r = worker.iterate(&pos, &Limits { soft_nodes: Some(budget), nodes: Some(budget * 8), silent: true, ..Limits::default() });
        let us = clock.elapsed().as_micros() as u64;
        let white = |s: i32| (if pos.stm == WHITE { s } else { -s }).clamp(-32000, 32000) as i16;
        let eval = nnue::network().map_or(0, |net| nnue::evaluate_fresh(net, &pos));
        let mut e = [0u8; 16];
        e[0..2].copy_from_slice(&white(r.score).to_le_bytes());
        e[2..4].copy_from_slice(&white(eval).to_le_bytes());
        e[4] = men as u8;
        e[5] = pos.in_check() as u8 | (r.best.is_noisy() as u8) << 1 | (pos.stm as u8) << 2;
        e[6] = r.depth.clamp(0, 255) as u8;
        e[8..12].copy_from_slice(&(r.nodes as u32).to_le_bytes());
        e[14..16].copy_from_slice(&((us / 4).min(65535) as u16).to_le_bytes());
        out.extend_from_slice(&e);
        out.extend_from_slice(&pack(&pos, 0, ply)[0..24]);
        plies += 1;
        last = r.score;
        let white_score = white(r.score) as i32;
        if r.score.abs() >= win {
            win_run += 1;
            if win_run >= 4 || r.score.abs() >= MATE_IN_MAX {
                break if white_score > 0 { 2 } else { 0 };
            }
        } else {
            win_run = 0;
        }
        if ply >= 80 && r.score.abs() <= 6 {
            draw_run += 1;
            if draw_run >= 10 {
                break 1;
            }
        } else {
            draw_run = 0;
        }
        history.push(pos.hash);
        pos.make(r.best);
    };
    out[4..6].copy_from_slice(&plies.to_le_bytes());
    out[6] = result;
    out
}
