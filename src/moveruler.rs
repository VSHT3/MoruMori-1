//! Quiet moves of a deep search, as a ruler for networks.
//!
//!   MoruMori-1 moveruler IN.bin OUT root N child M [threads T] [hash MB]
//!
//! Every 32-byte record of IN (layout above `datagen::pack`) is searched on
//! its own with about N nodes. If the move found is quiet and gives no check,
//! the position after every such move is searched with about M nodes. OUT gets
//! 40 bytes for each of them: the record after the move, the number of the
//! record in IN (u32), the value of the move for the side that made it (i16),
//! 1 for the move the search of N nodes chose, and 0. OUT.roots gets 40 bytes
//! for each position kept: its record, its number (u32), its score for the
//! side to move (i16) and how many moves it has in OUT (u16). Positions are
//! written as they finish, whole and in any order.
//!
//! `scripts/moveruler.py` reads both and asks networks about them.

use crate::datagen::{pack, RECORD_SIZE};
use crate::position::Position;
use crate::relabel::{record_position, ALL_RIGHTS};
use crate::search::{Limits, Shared, Worker};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

fn search(worker: &mut Worker, pos: &Position, nodes: u64) -> (crate::types::Move, i32) {
    worker.sh.stop.store(false, Relaxed);
    worker.sh.tt.new_search();
    let limits = Limits { soft_nodes: Some(nodes), nodes: Some(nodes * 3), silent: true, ..Limits::default() };
    let res = worker.iterate(pos, &limits);
    (res.best, res.score)
}

fn one(worker: &mut Worker, r: &[u8], number: u32, root: u64, child: u64, out: &mut Vec<u8>) -> Option<[u8; 40]> {
    let pos = record_position(r, ALL_RIGHTS);
    if pos.in_check() {
        return None;
    }
    let quiet: Vec<_> = pos
        .legal_moves()
        .as_slice()
        .iter()
        .filter(|m| !m.is_noisy())
        .map(|&m| {
            let mut next = pos;
            next.make(m);
            (m, next)
        })
        .filter(|(_, next)| !next.in_check())
        .collect();
    if quiet.len() < 4 {
        return None;
    }
    worker.sh.tt.clear();
    worker.clear();
    worker.keys.clear();
    let (best, score) = search(worker, &pos, root);
    if !quiet.iter().any(|(m, _)| *m == best) {
        return None;
    }
    let ply = u16::from_le_bytes([r[30], r[31]]) as usize;
    for (m, next) in &quiet {
        worker.keys.clear();
        worker.keys.push(pos.hash);
        let value = -search(worker, next, child).1;
        out.extend_from_slice(&pack(next, 0, ply + 1));
        out.extend_from_slice(&number.to_le_bytes());
        out.extend_from_slice(&(value.clamp(-32000, 32000) as i16).to_le_bytes());
        out.extend_from_slice(&[(*m == best) as u8, 0]);
    }
    let mut head = [0u8; 40];
    head[..32].copy_from_slice(r);
    head[32..36].copy_from_slice(&number.to_le_bytes());
    head[36..38].copy_from_slice(&(score.clamp(-32000, 32000) as i16).to_le_bytes());
    head[38..40].copy_from_slice(&(quiet.len() as u16).to_le_bytes());
    Some(head)
}

pub fn run(args: &[String]) {
    let number = |name: &str, default: u64| {
        args.iter().position(|a| a == name).map_or(default, |i| {
            args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("{name} needs a number"))
        })
    };
    let (Some(input), Some(output)) = (args.first(), args.get(1)) else {
        eprintln!("usage: MoruMori-1 moveruler IN.bin OUT root N child M [threads T] [hash MB]");
        std::process::exit(2);
    };
    let (root, child) = (number("root", 400_000), number("child", 8_000));
    let (threads, hash) = (number("threads", 1), number("hash", 32) as usize);
    let data = std::fs::read(input).expect("cannot read the records");
    let records: Vec<&[u8]> = data.chunks_exact(RECORD_SIZE).collect();
    let files = Mutex::new((
        std::fs::File::create(output).expect("cannot write"),
        std::fs::File::create(format!("{output}.roots")).expect("cannot write"),
    ));
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let (records, files, next) = (&records, &files, &next);
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(scope, move || {
                    let mut worker = Worker::new(0, Shared::new(hash, 1));
                    let mut out = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Relaxed);
                        let Some(r) = records.get(i) else { break };
                        out.clear();
                        if let Some(head) = one(&mut worker, r, i as u32, root, child, &mut out) {
                            let mut f = files.lock().unwrap();
                            f.0.write_all(&out).expect("cannot write");
                            f.1.write_all(&head).expect("cannot write");
                        }
                        if i % 1000 == 999 {
                            eprintln!("moveruler: {} of {}", i + 1, records.len());
                        }
                    }
                })
                .expect("failed to start a thread");
        }
    });
}
