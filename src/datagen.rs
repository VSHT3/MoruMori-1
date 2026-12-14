//! Self-play training data for the neural network evaluation.
//!
//!   MoruMori-1 datagen <file> [threads N] [positions N] [nodes N] [seed N]
//!                      [random N] [explore N] [opening N] [win N]
//!
//! Every thread plays games against itself from randomised openings, with a
//! small node budget per move. Quiet positions are appended to `<file>` as
//! 32-byte records holding the position, the search score and how the game
//! ended. Creating `<file>.stop` ends the run after the games in progress.

use crate::position::Position;
use crate::search::{Limits, Shared, Worker};
use crate::types::*;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

pub const RECORD_SIZE: usize = 32;
/// Set in byte 27 of a record whose best move was a capture or promotion.
pub const NOISY_FLAG: u8 = 2;
/// Set in byte 27 of every record of a game in which a random move was
/// played after the opening (`explore`): its result says little about any
/// of its positions.
pub const EXPLORED_FLAG: u8 = 4;

/// Layout (little-endian):
///   0..8    occupancy bitboard
///   8..24   one 4-bit piece code (colour * 6 + type) per occupied square,
///           in ascending square order, low nibble first
///   24..26  search score in centipawns, from White's point of view
///   26      game result for White: 0 loss, 1 draw, 2 win
///   27      bit 0: side to move (0 White, 1 Black)
///           bit 1: the move played from here was a capture or promotion,
///           so the score is not one a static evaluation should match
///           bit 2: the game contained random moves after the opening, so
///           only the score is a training target, not the result
///   28, 29  White king square, Black king square
///   30..32  game ply
pub fn pack(pos: &Position, white_score: i32, ply: usize) -> [u8; RECORD_SIZE] {
    let mut r = [0u8; RECORD_SIZE];
    r[0..8].copy_from_slice(&pos.occ().to_le_bytes());
    let mut occ = pos.occ();
    let mut i = 0;
    while occ != 0 {
        let sq = pop_lsb(&mut occ);
        r[8 + i / 2] |= (pos.piece_on(sq) as u8) << (4 * (i & 1));
        i += 1;
    }
    r[24..26].copy_from_slice(&(white_score.clamp(-32000, 32000) as i16).to_le_bytes());
    r[26] = 1;
    r[27] = pos.stm as u8;
    r[28] = pos.king_sq(WHITE) as u8;
    r[29] = pos.king_sq(BLACK) as u8;
    r[30..32].copy_from_slice(&(ply.min(65535) as u16).to_le_bytes());
    r
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        ((self.next() as u128 * n as u128) >> 64) as usize
    }
}

/// Deterministic paired-match openings, generated from our legal moves only.
pub fn openings() {
    let mut rng = Rng(0x4d6f_7275);
    let mut seen = std::collections::HashSet::new();
    while seen.len() < 4096 {
        let mut pos = Position::startpos();
        for _ in 0..4 {
            let moves = pos.legal_moves();
            if moves.len == 0 { break; }
            pos.make(moves.get(rng.below(moves.len)));
        }
        if !pos.in_check() && pos.legal_moves().len > 0
            && crate::eval::evaluate(&pos).abs() <= 100 && seen.insert(pos.hash)
        {
            let fen = pos.fen();
            println!("{}", fen.rsplitn(3, ' ').last().unwrap());
        }
    }
}

/// Second opening set: random legal plies from the start position, kept
/// when our own search scores the result within `margin` centipawns of
/// level. Deeper and more varied than `openings`, and judged by search
/// rather than by a static evaluation.
///
///   MoruMori-1 openings2 [count N] [plies N] [nodes N] [margin N] [threads N]
///
/// The output depends only on the arguments and on the engine build (its
/// search and network), not on the number of threads: candidate `i` is
/// always the same position, and accepted candidates are printed in order.
pub fn openings2(args: &[String]) {
    let (mut count, mut plies, mut nodes, mut margin) = (8192usize, 8usize, 5000u64, 100i32);
    let mut threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut i = 0;
    while i + 1 < args.len() {
        match (args[i].as_str(), args[i + 1].parse::<u64>()) {
            ("count", Ok(v)) => count = v as usize,
            ("plies", Ok(v)) => plies = v as usize,
            ("nodes", Ok(v)) => nodes = v.max(1),
            ("margin", Ok(v)) => margin = v as i32,
            ("threads", Ok(v)) => threads = (v as usize).max(1),
            (name, _) => {
                eprintln!("bad option '{name} {}'", args[i + 1]);
                std::process::exit(2);
            }
        }
        i += 2;
    }

    // Candidate `index`: its position hash and EPD line, if it passes.
    let candidate = |worker: &mut Worker, index: u64| -> Option<(u64, String)> {
        let mut rng = Rng(0x4d6f_7275_0002 ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut pos = Position::startpos();
        let mut history = Vec::with_capacity(plies);
        for _ in 0..plies {
            let legal = pos.legal_moves();
            if legal.len == 0 {
                return None;
            }
            history.push(pos.hash);
            pos.make(legal.get(rng.below(legal.len)));
        }
        if pos.in_check() || pos.legal_moves().len == 0 {
            return None;
        }
        worker.sh.tt.clear();
        worker.clear();
        let (_, score) = search(worker, &pos, &history, nodes);
        if score.abs() > margin {
            return None;
        }
        let fen = pos.fen();
        Some((pos.hash, fen.rsplitn(3, ' ').last().unwrap().to_string()))
    };

    const BATCH: u64 = 1024;
    let mut seen = std::collections::HashSet::new();
    let mut first = 0u64;
    let mut printed = 0;
    while printed < count {
        let mut batch: Vec<(u64, Option<(u64, String)>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..threads as u64)
                .map(|t| {
                    let candidate = &candidate;
                    std::thread::Builder::new()
                        .stack_size(32 << 20)
                        .spawn_scoped(scope, move || {
                            let mut worker = Worker::new(0, Shared::new(1, 1));
                            (first..first + BATCH)
                                .filter(|index| index % threads as u64 == t)
                                .map(|index| (index, candidate(&mut worker, index)))
                                .collect::<Vec<_>>()
                        })
                        .expect("failed to start a thread")
                })
                .collect();
            handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        batch.sort_by_key(|&(index, _)| index);
        for (_, found) in batch {
            if let Some((hash, epd)) = found {
                if printed < count && seen.insert(hash) {
                    println!("{epd}");
                    printed += 1;
                }
            }
        }
        first += BATCH;
    }
}

#[derive(Clone, Copy)]
struct Config {
    nodes: u64,
    random_plies: usize,
    /// Openings worse than this for either side are thrown away.
    max_opening_score: i32,
    /// Chance per thousand, at each move of the game, of playing a random
    /// legal move instead of the best one. The search only ever labels
    /// positions; which ones it gets to label is up to the games, and games
    /// between two careful players never visit most of the positions a
    /// search has to judge, where one side has just gone wrong.
    explore: usize,
    win_score: i32,
    win_plies: u32,
    draw_score: i32,
    draw_plies: u32,
    draw_from_ply: usize,
    max_plies: usize,
}

struct Totals {
    positions: AtomicU64,
    games: AtomicU64,
    results: [AtomicU64; 3],
    stop: AtomicBool,
}

fn search(worker: &mut Worker, pos: &Position, history: &[u64], nodes: u64) -> (Move, i32) {
    worker.sh.stop.store(false, Relaxed);
    worker.sh.tt.new_search();
    worker.keys.clear();
    worker.keys.extend_from_slice(history);
    let limits = Limits {
        soft_nodes: Some(nodes),
        nodes: Some(nodes * 8),
        silent: true,
        ..Limits::default()
    };
    let r = worker.iterate(pos, &limits);
    (r.best, r.score)
}

/// Plays one game; returns its records with the result filled in, or
/// nothing if the opening was unusable.
fn play_game(worker: &mut Worker, rng: &mut Rng, cfg: &Config, records: &mut Vec<u8>) -> Option<u8> {
    records.clear();
    worker.sh.tt.clear();
    worker.clear();

    let mut pos = Position::startpos();
    let mut history: Vec<u64> = Vec::with_capacity(512);
    // An odd or even number of random moves, so both sides get to move first.
    let plies = cfg.random_plies + (rng.next() & 1) as usize;
    for _ in 0..plies {
        let legal = pos.legal_moves();
        if legal.len == 0 {
            return None;
        }
        history.push(pos.hash);
        pos.make(legal.get(rng.below(legal.len)));
    }
    if pos.legal_moves().len == 0 || pos.is_insufficient_material() {
        return None;
    }
    let (_, opening_score) = search(worker, &pos, &history, cfg.nodes);
    if opening_score.abs() > cfg.max_opening_score {
        return None;
    }

    let (mut win_run, mut draw_run) = (0u32, 0u32);
    let mut explored = false;
    let result: u8 = loop {
        let ply = history.len();
        if pos.legal_moves().len == 0 {
            break if !pos.in_check() {
                1
            } else if pos.stm == WHITE {
                0
            } else {
                2
            };
        }
        if pos.halfmove >= 100
            || pos.is_insufficient_material()
            || history.iter().rev().take(pos.halfmove as usize).filter(|&&h| h == pos.hash).count() >= 2
            || ply >= cfg.max_plies
        {
            break 1;
        }

        let (best, score) = search(worker, &pos, &history, cfg.nodes);
        let white_score = if pos.stm == WHITE { score } else { -score };

        // Decisive or dead-drawn games are stopped early.
        if score.abs() >= cfg.win_score {
            win_run += 1;
            if win_run >= cfg.win_plies || score.abs() >= MATE_IN_MAX {
                break if white_score > 0 { 2 } else { 0 };
            }
        } else {
            win_run = 0;
        }
        if ply >= cfg.draw_from_ply && score.abs() <= cfg.draw_score {
            draw_run += 1;
            if draw_run >= cfg.draw_plies {
                break 1;
            }
        } else {
            draw_run = 0;
        }

        // The evaluation is trained on positions whose score a static
        // evaluation should match: no check, and no capture or promotion
        // about to change material. Positions with such a move pending are
        // kept too, marked, for studying where the evaluation is unreliable.
        if !pos.in_check() {
            let mut record = pack(&pos, white_score, ply);
            if best.is_noisy() {
                record[27] |= NOISY_FLAG;
            }
            records.extend_from_slice(&record);
        }
        history.push(pos.hash);
        if cfg.explore > 0 && rng.below(1000) < cfg.explore {
            let legal = pos.legal_moves();
            pos.make(legal.get(rng.below(legal.len)));
            explored = true;
            // The scores that made the game look decided or dead no longer apply.
            (win_run, draw_run) = (0, 0);
        } else {
            pos.make(best);
        }
    };
    for r in records.chunks_exact_mut(RECORD_SIZE) {
        r[26] = result;
        if explored {
            r[27] |= EXPLORED_FLAG;
        }
    }
    Some(result)
}

pub fn run(args: &[String]) {
    let Some(path) = args.first() else {
        eprintln!(
            "usage: MoruMori-1 datagen <file> [threads N] [positions N] [nodes N] [seed N]\n\
             \x20      [random N]   random plies at the start of each game (default 8)\n\
             \x20      [explore N]  chance per thousand of a random move at any later ply (default 0)"
        );
        return;
    };
    let mut threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut target = u64::MAX;
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    let mut cfg = Config {
        nodes: 5000,
        random_plies: 8,
        // The three score thresholds are in the units of the network that
        // plays. Since 0.2.1 those are fixed (a knight is about 320), and
        // these values are for them: an opening may be up to a little less
        // than a piece out of balance, and a game is called won once the
        // score has been past 1200 for four moves running, where 99.9% of
        // games go the same way. The previous values (500, 2000, 8) were
        // set for the hand-written evaluation and then used with networks
        // whose numbers were up to 2.7 times larger.
        max_opening_score: 300,
        explore: 0,
        win_score: 1200,
        win_plies: 4,
        draw_score: 6,
        draw_plies: 10,
        draw_from_ply: 80,
        max_plies: 500,
    };
    let mut i = 1;
    while i + 1 < args.len() {
        let value = args[i + 1].parse::<u64>();
        match (args[i].as_str(), value) {
            ("threads", Ok(v)) => threads = (v as usize).max(1),
            ("positions", Ok(v)) => target = v,
            ("nodes", Ok(v)) => cfg.nodes = v.max(1),
            ("seed", Ok(v)) => seed = v,
            ("random", Ok(v)) => cfg.random_plies = v as usize,
            ("explore", Ok(v)) => cfg.explore = (v as usize).min(1000),
            ("opening", Ok(v)) => cfg.max_opening_score = v as i32,
            ("win", Ok(v)) => cfg.win_score = (v as i32).max(1),
            (name, _) => {
                eprintln!("bad option '{name} {}'", args[i + 1]);
                return;
            }
        }
        i += 2;
    }

    let file = OpenOptions::new().create(true).append(true).open(path).unwrap_or_else(|e| {
        eprintln!("cannot open {path}: {e}");
        std::process::exit(1);
    });
    let file = Mutex::new((file, crate::journal::open("selfplay")));
    let stop_file = format!("{path}.stop");
    let totals = Totals {
        positions: AtomicU64::new(0),
        games: AtomicU64::new(0),
        results: [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)],
        stop: AtomicBool::new(false),
    };
    println!(
        "datagen: {threads} threads, {} nodes per move, {} random opening plies (kept within {}), explore {}/1000, won at {}, seed {seed}, writing {path}",
        cfg.nodes, cfg.random_plies, cfg.max_opening_score, cfg.explore, cfg.win_score
    );
    let start = std::time::Instant::now();

    std::thread::scope(|scope| {
        for t in 0..threads {
            let (file, totals) = (&file, &totals);
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(scope, move || {
                    let mut rng = Rng(seed ^ (t as u64 + 1).wrapping_mul(0xD6E8_FEB8_6659_FD93));
                    let mut worker = Worker::new(0, Shared::new(8, 1));
                    let mut records = Vec::with_capacity(RECORD_SIZE * 512);
                    while !totals.stop.load(Relaxed) {
                        let Some(result) = play_game(&mut worker, &mut rng, &cfg, &mut records) else {
                            continue;
                        };
                        let count = records.len() / RECORD_SIZE;
                        {
                            let mut output = file.lock().unwrap();
                            output.0.write_all(&records).expect("write failed");
                            crate::journal::record(&mut output.1, result, count);
                        }
                        totals.positions.fetch_add(count as u64, Relaxed);
                        totals.games.fetch_add(1, Relaxed);
                        totals.results[result as usize].fetch_add(1, Relaxed);
                    }
                })
                .expect("failed to start a datagen thread");
        }

        let mut last_report = std::time::Instant::now();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(200));
            let positions = totals.positions.load(Relaxed);
            if positions >= target || std::path::Path::new(&stop_file).exists() {
                totals.stop.store(true, Relaxed);
                break;
            }
            if last_report.elapsed().as_secs() >= 30 {
                last_report = std::time::Instant::now();
                report(&totals, start);
            }
        }
    });
    let _ = std::fs::remove_file(&stop_file);
    report(&totals, start);
}

fn report(totals: &Totals, start: std::time::Instant) {
    let positions = totals.positions.load(Relaxed);
    let games = totals.games.load(Relaxed).max(1);
    let secs = start.elapsed().as_secs_f64().max(1e-9);
    let [l, d, w] = [0, 1, 2].map(|i| totals.results[i].load(Relaxed) * 100 / games);
    println!(
        "{positions} positions, {games} games ({w}% white wins, {d}% draws, {l}% black wins), {:.0} positions/s, {:.0} per game",
        positions as f64 / secs,
        positions as f64 / games as f64
    );
}
