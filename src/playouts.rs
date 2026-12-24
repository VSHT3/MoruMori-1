//! Plays recorded positions out to the end with quick games.
//!
//!   MoruMori-1 playouts IN.bin OUT nodes N [games N] [threads T] [first A] [count C] [seed S] [win N]
//!
//! From every 32-byte record of IN (layout above `datagen::pack`) in records
//! A..A+C, `games` games are played by the same engine on both sides and
//! judged as `datagen` judges its own. OUT starts with a 32-byte header (what
//! was asked for) and then holds 8 bytes per record, in the order of IN:
//!   0..3  games White won, drawn games, games Black won (u8 each)
//!   3     0
//!   4..8  nodes spent on them (u32)
//!
//! The engine plays the same game twice from the same position, so every
//! search gets a budget of its own between half and one and a half times N.
//! The random numbers of a game come from the seed, the record's place in IN
//! and the game's number alone: the output does not depend on the threads,
//! and a run that was cut short goes on where OUT ends, to the same bytes.
//!
//! A record holds no castling rights, en passant square, fifty-move counter
//! or history, so the games start without them.

use crate::datagen::{Ending, RECORD_SIZE, Rng, search};
use crate::position::Position;
use crate::relabel::{ply, record_position};
use crate::search::{Shared, Worker};
use std::io::{Read, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

pub const ENTRY: usize = 8;
pub const HEADER: usize = 32;
/// Records played between two writes of OUT.
const BATCH: usize = 4096;

#[derive(Clone, Copy)]
struct Plan {
    nodes: u64,
    games: u64,
    first: u64,
    seed: u64,
    win: i32,
}

impl Plan {
    fn header(&self) -> [u8; HEADER] {
        let mut h = [0u8; HEADER];
        h[0..4].copy_from_slice(b"PLO1");
        h[4..8].copy_from_slice(&(self.nodes as u32).to_le_bytes());
        h[8..12].copy_from_slice(&(self.games as u32).to_le_bytes());
        h[12..16].copy_from_slice(&self.win.to_le_bytes());
        h[16..24].copy_from_slice(&self.first.to_le_bytes());
        h[24..32].copy_from_slice(&self.seed.to_le_bytes());
        h
    }
}

/// One game from `start`, which stood `ply` plies into its own game, to its end: its result for White (0 loss, 1 draw,
/// 2 win) and the nodes it took.
fn play_out(worker: &mut Worker, rng: &mut Rng, start: &Position, ply: usize, nodes: u64, win: i32) -> (u8, u64) {
    worker.sh.tt.clear();
    worker.clear();
    let mut pos = *start;
    let mut history: Vec<u64> = Vec::with_capacity(256);
    let mut ending = Ending::new(win);
    let mut spent = 0;
    loop {
        if let Some(result) = ending.on_board(&pos, &history) {
            return (result, spent);
        }
        let budget = nodes / 2 + rng.below(nodes.max(1) as usize) as u64;
        let found = search(worker, &pos, &history, budget.max(1), None, None);
        spent += found.nodes;
        if let Some(result) = ending.by_score(&pos, found.score, ply + history.len()) {
            return (result, spent);
        }
        history.push(pos.hash);
        pos.make(found.best);
    }
}

/// The entry of record `index` of IN.
fn entry(worker: &mut Worker, record: &[u8], index: u64, plan: &Plan) -> [u8; ENTRY] {
    let pos = record_position(record);
    let (mut count, mut nodes) = ([0u8; 3], 0);
    for game in 0..plan.games {
        let mut rng = Rng::stream(plan.seed, index, game);
        let (result, spent) = play_out(worker, &mut rng, &pos, ply(record) as usize, plan.nodes, plan.win);
        count[2 - result as usize] += 1;
        nodes += spent;
    }
    let mut e = [0u8; ENTRY];
    e[0..3].copy_from_slice(&count);
    e[4..8].copy_from_slice(&(nodes.min(u32::MAX as u64) as u32).to_le_bytes());
    e
}

pub fn run(args: &[String]) {
    if let Err(message) = play(args) {
        eprintln!("playouts: {message}");
        std::process::exit(1);
    }
}

pub fn play(args: &[String]) -> Result<(), String> {
    let (Some(input), Some(output)) = (args.first(), args.get(1)) else {
        return Err("usage: MoruMori-1 playouts IN.bin OUT nodes N [games N] [threads T] [first A] [count C] [seed S] [win N]".into());
    };
    let mut plan = Plan { nodes: 0, games: 1, first: 0, seed: 1, win: 600 };
    let (mut threads, mut count) = (1usize, u64::MAX);
    for pair in args[2..].chunks(2) {
        let value = pair.get(1).and_then(|v| v.parse::<u64>().ok()).ok_or(format!("bad option '{}'", pair.join(" ")))?;
        match pair[0].as_str() {
            "nodes" => plan.nodes = value.clamp(1, 1 << 30),
            "games" => plan.games = value.clamp(1, 255),
            "threads" => threads = value.max(1) as usize,
            "first" => plan.first = value,
            "count" => count = value,
            "seed" => plan.seed = value,
            "win" => plan.win = value.clamp(1, 1 << 20) as i32,
            name => return Err(format!("unknown option '{name}'")),
        }
    }
    if plan.nodes == 0 {
        return Err("give a budget (nodes N)".into());
    }
    let at = |path: &str, e: std::io::Error| format!("{path}: {e}");
    let mut data = std::fs::File::open(input).map_err(|e| at(input, e))?;
    let total = data.metadata().map_err(|e| at(input, e))?.len() / RECORD_SIZE as u64;
    let wanted = total.saturating_sub(plan.first).min(count) as usize;

    // Go on where an earlier run of the same plan ended.
    let mut out = std::fs::OpenOptions::new()
        .read(true).append(true).create(true)
        .open(output).map_err(|e| at(output, e))?;
    let length = out.metadata().map_err(|e| at(output, e))?.len() as usize;
    let mut done = 0;
    if length >= HEADER {
        let mut header = [0u8; HEADER];
        out.read_exact(&mut header).map_err(|e| at(output, e))?;
        if header != plan.header() {
            return Err(format!("{output} was made with other settings; use a new file"));
        }
        done = (length - HEADER) / ENTRY;
        out.set_len((HEADER + done * ENTRY) as u64).map_err(|e| at(output, e))?;
    } else {
        out.set_len(0).map_err(|e| at(output, e))?;
        out.write_all(&plan.header()).map_err(|e| at(output, e))?;
    }
    println!(
        "playouts: records {}..{} of {input}, {} games each at {} nodes, won at {}, seed {}, {threads} threads, {done} done before, writing {output}",
        plan.first, plan.first + wanted as u64, plan.games, plan.nodes, plan.win, plan.seed
    );
    let mut workers: Vec<Worker> = (0..threads).map(|_| Worker::new(0, Shared::new(2, 1))).collect();
    let start = std::time::Instant::now();
    let (before, mut spent, mut results, mut reported) = (done, 0u64, [0u64; 3], start);
    data.seek(SeekFrom::Start((plan.first + done as u64) * RECORD_SIZE as u64)).map_err(|e| at(input, e))?;
    while done < wanted {
        let n = (wanted - done).min(BATCH.max(threads * 64));
        let mut records = vec![0u8; n * RECORD_SIZE];
        data.read_exact(&mut records).map_err(|e| at(input, e))?;
        let entries: Vec<Mutex<[u8; ENTRY]>> = (0..n).map(|_| Mutex::new([0; ENTRY])).collect();
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for worker in &mut workers {
                let (records, entries, next, plan) = (&records, &entries, &next, &plan);
                std::thread::Builder::new()
                    .stack_size(32 << 20)
                    .spawn_scoped(scope, move || {
                        loop {
                            let i = next.fetch_add(1, Relaxed);
                            let Some(place) = entries.get(i) else { break };
                            let record = &records[i * RECORD_SIZE..(i + 1) * RECORD_SIZE];
                            *place.lock().unwrap() = entry(worker, record, plan.first + (done + i) as u64, plan);
                        }
                    })
                    .expect("failed to start a thread");
            }
        });
        let bytes: Vec<u8> = entries.into_iter().flat_map(|e| e.into_inner().unwrap()).collect();
        for e in bytes.chunks_exact(ENTRY) {
            (0..3).for_each(|k| results[k] += e[k] as u64);
            spent += u32::from_le_bytes(e[4..8].try_into().unwrap()) as u64;
        }
        out.write_all(&bytes).map_err(|e| at(output, e))?;
        done += n;
        if reported.elapsed().as_secs() >= 30 || done == wanted {
            reported = std::time::Instant::now();
            let games = results.iter().sum::<u64>().max(1);
            let secs = start.elapsed().as_secs_f64().max(1e-9);
            println!(
                "{done} of {wanted} records, {:.0} games/s, {:.0} nodes a game, White won {}%, {}% drawn, {:.0} s",
                ((done - before) as u64 * plan.games) as f64 / secs,
                spent as f64 / games as f64,
                results[0] * 100 / games, results[1] * 100 / games, secs
            );
        }
    }
    Ok(())
}
