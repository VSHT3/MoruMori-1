//! Self-play training data for the neural network evaluation.
//!
//!   MoruMori-1 datagen <file> [threads N] [positions N] [nodes N] [seed N]
//!                      [random N] [explore N] [opening N] [win N]
//!                      [siblings N] [sibnodes N] [sibtemp N]
//!                      [adaptive MIN K T] [hard] [focus K T] [moves]
//!
//! Every thread plays games against itself from randomised openings, with a
//! small node budget per move. Quiet positions are appended to `<file>` as
//! 32-byte records holding the position, the search score and how the game
//! ended. Creating `<file>.stop` ends the run after the games in progress.
//!
//! With `moves`, `<file>.moves` gets two bytes per record, in the same
//! order: the move the search chose in that position, little-endian, as
//! from | to << 6 | flag << 12 (the flags of `types.rs`: 4 capture,
//! 5 en passant, 8..11 promotion to knight..queen, 12..15 the same with a
//! capture, 2 and 3 castling). The records themselves do not change.
//!
//! With `focus K T`, a quiet record (game or side position) is written only
//! with probability min(1, K/1000 + e/T), where e is how far the network's
//! static evaluation of the position is from the search's score, both
//! turned into winning chances as the trainer does (sigmoid(score / 400)),
//! in thousandths. `K` keeps that share of the positions the network
//! already judges well, so the data never becomes only its mistakes;
//! `focus 1000 0` keeps everything and only reports the errors. The games
//! are played exactly as without it (the draws come from their own random
//! stream), so with one thread and the same seed the output is a subset of
//! the unfocused one. Records with a capture pending are always kept. The
//! trainer's look-ahead then mixes each position with the next kept ones,
//! which lie further apart in the game.
//!
//! Measured 2026-12-15 (0.2.5 and its 768-wide network, nodes 1250 with
//! side positions at 625): the error's median is 21, p90 73, p99 194
//! thousandths. On a 20,000-node reference it points at real mistakes of
//! the network, not at noisy labels: in the half with e < 21 the network's
//! error against the reference is 11.9e-4 and the label's 10.3e-4; in the
//! top 3% they are 500e-4 and 63e-4. `focus 100 60` keeps 53% and costs
//! 1.7 times the nodes per record. Yet networks 256 wide trained from
//! scratch (2000 steps, two seeds, error against that reference after the
//! best output scale, x1e-4) did worse on its 3.65M records than on as many
//! drawn at random, and much worse than on all 6.95M from the same games
//! (the same search time): 57.7 against 55.7 and 52.1. More than half of
//! the loss to random is the look-ahead reaching further (56.6 with the
//! targets of the whole games), the rest is the selection itself.
//! Fine-tuning the 768-wide network (one seed) ranked them the same way
//! (37.4, 37.0, 36.6). Off by default for that reason.

use crate::position::Position;
use crate::search::{Limits, Settle, Shared, Worker};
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
/// Set in byte 27 of a record that is not a position of the game but one
/// step to the side of it (`siblings`), searched on its own. No game was
/// played from it, so it always carries EXPLORED_FLAG as well.
pub const SIBLING_FLAG: u8 = 8;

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
///           bit 3: a position beside the game, not of it (see `sibling`);
///           the records of a game come first, then its side positions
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
        let (_, score) = search(worker, &pos, &history, nodes, false, None, None);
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
    /// Chance per thousand, at each position of the game, of also labelling
    /// a position one step to the side of it (see `sibling`), the node
    /// budget of the searches that do it, and how strongly the step is
    /// drawn towards good moves: a move the search put `sibling_temp`
    /// centipawns below the best is e times less likely than one as good
    /// as the best. A temperature of 0 draws uniformly.
    siblings: usize,
    sibling_nodes: u64,
    sibling_temp: i32,
    /// `adaptive`: searches past their minimum end as soon as the root is
    /// settled (see `Settle`), for the game's searches and, with the
    /// minimum scaled to their budget, for the side positions'.
    settle: Option<Settle>,
    sibling_settle: Option<Settle>,
    win_score: i32,
    win_plies: u32,
    draw_score: i32,
    draw_plies: u32,
    draw_from_ply: usize,
    max_plies: usize,
    /// `hard`: the node budget ends a search exactly, instead of only
    /// keeping it from starting another iteration.
    hard: bool,
    /// `focus K T`: the chance, per thousand, of keeping a quiet record the
    /// network already evaluates exactly, and the error (thousandths of a
    /// winning chance) that adds certainty; see the top of this file.
    focus: Option<(u32, u32)>,
}

struct Totals {
    positions: AtomicU64,
    siblings: AtomicU64,
    games: AtomicU64,
    results: [AtomicU64; 3],
    stop: AtomicBool,
    spent: Mutex<Spent>,
    focus: Mutex<FocusStats>,
}

/// Error buckets: thousandths of a winning chance, 0..=1000.
const ERROR_BUCKETS: usize = 1001;

/// What `focus` saw: quiet records considered and kept, for the game's
/// positions [0] and the side positions [1], and the distribution of the
/// error among all of them and among those kept.
#[derive(Clone)]
struct FocusStats {
    seen: [u64; 2],
    kept: [u64; 2],
    /// Sums of squared errors (winning chance), all and kept.
    square: [f64; 2],
    all: Vec<u64>,
    chosen: Vec<u64>,
}

impl FocusStats {
    fn new() -> FocusStats {
        FocusStats { seen: [0; 2], kept: [0; 2], square: [0.0; 2], all: vec![0; ERROR_BUCKETS], chosen: vec![0; ERROR_BUCKETS] }
    }

    /// Adds `other` to these and empties it.
    fn take(&mut self, other: &mut FocusStats) {
        for k in 0..2 {
            self.seen[k] += std::mem::take(&mut other.seen[k]);
            self.kept[k] += std::mem::take(&mut other.kept[k]);
            self.square[k] += std::mem::take(&mut other.square[k]);
        }
        for (a, b) in self.all.iter_mut().zip(&mut other.all).chain(self.chosen.iter_mut().zip(&mut other.chosen)) {
            *a += std::mem::take(b);
        }
    }

    fn summary(&self) -> String {
        let quantiles = |h: &[u64]| {
            let count: u64 = h.iter().sum();
            let at = |q: f64| {
                let want = ((count as f64 * q).ceil() as u64).max(1);
                let mut seen = 0;
                h.iter().position(|&n| {
                    seen += n;
                    seen >= want
                })
                .unwrap_or(0)
            };
            format!("{}/{}/{}/{}", at(0.5), at(0.9), at(0.99), at(0.999))
        };
        let (seen, kept) = (self.seen[0] + self.seen[1], self.kept[0] + self.kept[1]);
        let share = |k: u64, n: u64| k as f64 * 100.0 / n.max(1) as f64;
        format!(
            "focus: kept {kept} of {seen} quiet records ({:.1}%; game {:.1}%, side {:.1}%); error in 1/1000 of a winning chance p50/p90/p99/p99.9: all {}, kept {}; mean square x1e-4: all {:.2}, kept {:.2}",
            share(kept, seen),
            share(self.kept[0], self.seen[0]),
            share(self.kept[1], self.seen[1]),
            quantiles(&self.all),
            quantiles(&self.chosen),
            self.square[0] * 1e4 / seen.max(1) as f64,
            self.square[1] * 1e4 / kept.max(1) as f64
        )
    }
}

/// One thread's `focus`: its own random draws (the game's stay as they
/// would be without it), an accumulator for the static evaluation, and
/// what it saw since the last report.
struct Focuser {
    base: f64,
    gain: f64,
    rng: Rng,
    nnue: crate::nnue::Accumulators,
    stats: FocusStats,
}

impl Focuser {
    fn new((base, scale): (u32, u32), seed: u64) -> Focuser {
        Focuser {
            base: base as f64 / 1000.0,
            gain: if scale == 0 { 0.0 } else { 1000.0 / scale as f64 },
            rng: Rng(seed),
            nnue: crate::nnue::Accumulators::new(),
            stats: FocusStats::new(),
        }
    }

    /// Whether to write the quiet record of `pos`, searched to `score`
    /// (side to move); `side` for a position beside the game.
    fn keep(&mut self, pos: &Position, score: i32, side: bool) -> bool {
        let eval = match crate::nnue::network() {
            Some(net) => {
                self.nnue.reset(net, pos);
                self.nnue.evaluate(net, pos, 0)
            }
            None => crate::eval::evaluate(pos),
        };
        let chance = |cp: i32| 1.0 / (1.0 + (-cp as f64 / 400.0).exp());
        let error = (chance(eval) - chance(score)).abs();
        let draw = (self.rng.next() >> 11) as f64 / (1u64 << 53) as f64;
        let keep = draw < self.base + error * self.gain;
        let s = &mut self.stats;
        let bucket = ((error * 1000.0).round() as usize).min(ERROR_BUCKETS - 1);
        s.seen[side as usize] += 1;
        s.all[bucket] += 1;
        s.square[0] += error * error;
        if keep {
            s.kept[side as usize] += 1;
            s.chosen[bucket] += 1;
            s.square[1] += error * error;
        }
        keep
    }
}

/// Buckets of the node histogram: exact below 16, then 16 per power of two
/// (about 6% wide).
const BUCKETS: usize = 16 * 61;

fn bucket(nodes: u64) -> usize {
    if nodes < 16 {
        return nodes as usize;
    }
    let e = 63 - nodes.leading_zeros() as usize;
    16 * (e - 3) + ((nodes >> (e - 4)) & 15) as usize
}

/// The smallest node count that falls in bucket `b`.
fn bucket_floor(b: usize) -> u64 {
    if b < 16 { b as u64 } else { (16 + (b % 16) as u64) << (b / 16 - 1) }
}

/// Nodes spent by one kind of search: count, sum, how many ended before
/// their budget, and the distribution.
#[derive(Clone)]
struct Searches {
    count: u64,
    nodes: u64,
    early: u64,
    histogram: Vec<u64>,
}

impl Searches {
    fn new() -> Searches {
        Searches { count: 0, nodes: 0, early: 0, histogram: vec![0; BUCKETS] }
    }

    /// Adds `other` to these and empties it.
    fn take(&mut self, other: &mut Searches) {
        self.count += std::mem::take(&mut other.count);
        self.nodes += std::mem::take(&mut other.nodes);
        self.early += std::mem::take(&mut other.early);
        for (a, b) in self.histogram.iter_mut().zip(&mut other.histogram) {
            *a += std::mem::take(b);
        }
    }

    /// Lower edge of the bucket holding the `q` quantile.
    fn quantile(&self, q: f64) -> u64 {
        let want = ((self.count as f64 * q).ceil() as u64).max(1);
        let mut seen = 0;
        for (b, &n) in self.histogram.iter().enumerate() {
            seen += n;
            if seen >= want {
                return bucket_floor(b);
            }
        }
        0
    }

    fn summary(&self) -> String {
        format!(
            "{} searches, mean {:.0} nodes (p10 {}, p50 {}, p90 {}, p99 {}), {:.1}% stopped early",
            self.count,
            self.nodes as f64 / self.count.max(1) as f64,
            self.quantile(0.10),
            self.quantile(0.50),
            self.quantile(0.90),
            self.quantile(0.99),
            self.early as f64 * 100.0 / self.count.max(1) as f64
        )
    }
}

/// Searches of the game (its positions and the opening check) and of the
/// side positions (with the replies followed to reach them).
#[derive(Clone)]
struct Spent {
    game: Searches,
    side: Searches,
}

impl Spent {
    fn new() -> Spent {
        Spent { game: Searches::new(), side: Searches::new() }
    }
}

fn search(
    worker: &mut Worker,
    pos: &Position,
    history: &[u64],
    nodes: u64,
    hard: bool,
    settle: Option<Settle>,
    spent: Option<&mut Searches>,
) -> (Move, i32) {
    worker.sh.stop.store(false, Relaxed);
    worker.sh.tt.new_search();
    worker.keys.clear();
    worker.keys.extend_from_slice(history);
    let limits = Limits {
        soft_nodes: Some(nodes),
        // Without `hard` the last iteration is finished, which on average
        // takes the search well past its budget.
        nodes: Some(if hard { nodes } else { nodes * 8 }),
        silent: true,
        settle,
        ..Limits::default()
    };
    let r = worker.iterate(pos, &limits);
    if let Some(spent) = spent {
        spent.count += 1;
        spent.nodes += r.nodes;
        spent.early += (r.nodes < nodes) as u64;
        spent.histogram[bucket(r.nodes)] += 1;
    }
    (r.best, r.score)
}

/// How many replies are followed from a side step before giving up on
/// finding a quiet position.
const SIBLING_STEPS: usize = 3;
/// What a move costs, in centipawns, when the table no longer says.
const SIBLING_UNKNOWN_LOSS: i32 = 150;

/// Labels a position the game does not go to.
///
/// A game visits only the positions two careful players reach. A search has
/// to judge far more: every line it considers and turns down. `explore`
/// reaches some of them by spoiling a whole game with a random move. This
/// takes one step to the side instead and comes back: a move other than the
/// best one, then best replies for as long as a capture or a check is still
/// pending, and the first quiet position is written with the score of its
/// own search. The game goes on from where it was.
///
/// Two things make such a position cheap. The table still holds what the
/// search of the game position worked out about this very line, so a small
/// budget reaches far. And the step is drawn towards the moves that search
/// did not think much worse than the best (it left a bound for each of them
/// in the table), because the positions an evaluation most needs to tell
/// apart are the ones a search hesitates between, not the ones that drop a
/// queen.
///
/// `history` holds the keys up to and including `pos`.
fn sibling(
    worker: &mut Worker,
    rng: &mut Rng,
    cfg: &Config,
    pos: &Position,
    best: Move,
    best_score: i32,
    history: &mut Vec<u64>,
    spent: &mut Spent,
    focus: Option<&mut Focuser>,
) -> Option<([u8; RECORD_SIZE], Move)> {
    let legal = pos.legal_moves();
    let mut weights = [0f64; MAX_MOVES];
    let mut total = 0.0;
    for i in 0..legal.len {
        let mv = legal.get(i);
        if mv == best {
            continue;
        }
        weights[i] = if cfg.sibling_temp <= 0 {
            1.0
        } else {
            // The entry is from the opponent's side, so its score and the
            // best score add up to what the move gives away. For a move the
            // search turned down that is a bound: it loses at least this.
            let loss =
                worker.sh.tt.probe(pos.key_after(mv), 1).map_or(SIBLING_UNKNOWN_LOSS, |e| best_score + e.score);
            (-(loss.clamp(0, 3000) as f64) / cfg.sibling_temp as f64).exp()
        };
        total += weights[i];
    }
    if total <= 0.0 {
        return None;
    }
    let mut draw = (rng.next() >> 11) as f64 / (1u64 << 53) as f64 * total;
    let mut chosen = None;
    for i in 0..legal.len {
        if weights[i] > 0.0 {
            chosen = Some(legal.get(i));
            draw -= weights[i];
            if draw < 0.0 {
                break;
            }
        }
    }
    let mut side = *pos;
    side.make(chosen?);

    let length = history.len();
    let mut found = None;
    for _ in 0..SIBLING_STEPS {
        if side.legal_moves().len == 0 || side.halfmove >= 100 || side.is_insufficient_material() {
            break;
        }
        let (reply, score) =
            search(worker, &side, history, cfg.sibling_nodes, cfg.hard, cfg.sibling_settle, Some(&mut spent.side));
        if score.abs() >= MATE_IN_MAX {
            break;
        }
        if !side.in_check() && !reply.is_noisy() {
            if focus.is_some_and(|f| !f.keep(&side, score, true)) {
                break;
            }
            let white_score = if side.stm == WHITE { score } else { -score };
            let mut record = pack(&side, white_score, history.len());
            record[27] |= EXPLORED_FLAG | SIBLING_FLAG;
            found = Some((record, reply));
            break;
        }
        history.push(side.hash);
        side.make(reply);
    }
    history.truncate(length);
    found
}

/// Plays one game; returns its records with the result filled in, or
/// nothing if the opening was unusable. `moves` gets the chosen move of
/// every record, two bytes each. The positions beside the game, if
/// any were asked for, follow the game's own.
fn play_game(
    worker: &mut Worker,
    rng: &mut Rng,
    cfg: &Config,
    records: &mut Vec<u8>,
    moves: &mut Vec<u8>,
    spent: &mut Spent,
    focus: &mut Option<Focuser>,
) -> Option<u8> {
    records.clear();
    moves.clear();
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
    let (_, opening_score) = search(worker, &pos, &history, cfg.nodes, cfg.hard, cfg.settle, Some(&mut spent.game));
    if opening_score.abs() > cfg.max_opening_score {
        return None;
    }

    let (mut win_run, mut draw_run) = (0u32, 0u32);
    let mut explored = false;
    let mut beside: Vec<u8> = Vec::new();
    let mut beside_moves: Vec<u8> = Vec::new();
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

        let (best, score) = search(worker, &pos, &history, cfg.nodes, cfg.hard, cfg.settle, Some(&mut spent.game));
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
        // `focus` may leave out a quiet one.
        if !pos.in_check()
            && (best.is_noisy() || focus.as_mut().is_none_or(|f| f.keep(&pos, score, false)))
        {
            let mut record = pack(&pos, white_score, ply);
            if best.is_noisy() {
                record[27] |= NOISY_FLAG;
            }
            records.extend_from_slice(&record);
            moves.extend_from_slice(&best.0.to_le_bytes());
        }
        history.push(pos.hash);
        if cfg.siblings > 0 && rng.below(1000) < cfg.siblings {
            if let Some((record, reply)) =
                sibling(worker, rng, cfg, &pos, best, score, &mut history, spent, focus.as_mut())
            {
                beside.extend_from_slice(&record);
                beside_moves.extend_from_slice(&reply.0.to_le_bytes());
            }
        }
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
    // After the game, as a block: the trainer tells where a game ends by the
    // ply counter no longer rising, and these keep their own scores.
    records.extend_from_slice(&beside);
    moves.extend_from_slice(&beside_moves);
    Some(result)
}

/// Opens `<file>.moves` with exactly one entry per record already in
/// `<file>`. A run that was killed can leave one game in one file and not
/// in the other, or half a record; both files are cut back to the records
/// they share. Anything further apart is not a torn tail, and is refused.
fn open_moves(path: &str, data: &std::fs::File) -> std::fs::File {
    let moves_path = format!("{path}.moves");
    let fail = |message: String| -> ! {
        eprintln!("{message}");
        std::process::exit(1);
    };
    let moves = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&moves_path)
        .unwrap_or_else(|e| fail(format!("cannot open {moves_path}: {e}")));
    let length = |f: &std::fs::File| f.metadata().map_or(0, |m| m.len());
    let (records, entries) = (length(data) / RECORD_SIZE as u64, length(&moves) / 2);
    let shared = records.min(entries);
    // The moves are written first, so a torn tail never leaves records
    // without any moves: that file is from a run without `moves`.
    if records.max(entries) - shared > 4096 || (entries == 0 && records > 0) {
        fail(format!(
            "{path} holds {records} records and {moves_path} {entries} moves: not the same run; use a new file"
        ));
    }
    if length(data) != shared * RECORD_SIZE as u64 || length(&moves) != shared * 2 {
        println!("datagen: {path} and {moves_path} cut back to the {shared} records they share");
        data.set_len(shared * RECORD_SIZE as u64).expect("cannot shorten the data file");
        moves.set_len(shared * 2).expect("cannot shorten the moves file");
    }
    moves
}

pub fn run(args: &[String]) {
    let Some(path) = args.first() else {
        eprintln!(
            "usage: MoruMori-1 datagen <file> [threads N] [positions N] [nodes N] [seed N]\n\
             \x20      [random N]   random plies at the start of each game (default 8)\n\
             \x20      [explore N]  chance per thousand of a random move at any later ply (default 0)\n\
             \x20      [siblings N] chance per thousand, per position, of also labelling a position\n\
             \x20                   one step beside the game (default 0)\n\
             \x20      [sibnodes N] node budget of those searches (default: half of nodes)\n\
             \x20      [sibtemp N]  how far below the best move, in centipawns, makes a side step\n\
             \x20                   e times less likely; 0 draws uniformly (default 100)\n\
             \x20      [adaptive MIN K T] after MIN nodes, end a search once its best move has held\n\
             \x20                   for K iterations and its score moved at most T over them;\n\
             \x20                   nodes stays the most (side positions: MIN scaled to sibnodes)\n\
             \x20      [hard]       stop every search at its node budget instead of finishing\n\
             \x20                   the iteration under way (default off)\n\
             \x20      [focus K T]  keep a quiet record with chance min(1, K/1000 + e/T), e the\n\
             \x20                   network's error against the search in 1/1000 of a winning\n\
             \x20                   chance; focus 1000 0 keeps all and reports (default off)\n\
             \x20      [moves]      also write <file>.moves: the chosen move of every record"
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
        siblings: 0,
        sibling_nodes: 0,
        sibling_temp: 100,
        settle: None,
        sibling_settle: None,
        win_score: 1200,
        win_plies: 4,
        draw_score: 6,
        draw_plies: 10,
        draw_from_ply: 80,
        max_plies: 500,
        hard: false,
        focus: None,
    };
    let mut with_moves = false;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "moves" {
            with_moves = true;
            i += 1;
            continue;
        }
        if args[i] == "hard" {
            cfg.hard = true;
            i += 1;
            continue;
        }
        if args[i] == "focus" {
            let values: Vec<u32> = args[i + 1..].iter().take(2).map_while(|a| a.parse().ok()).collect();
            let &[k, t] = values.as_slice() else {
                eprintln!("usage: focus K T (per thousand, thousandths of a winning chance)");
                return;
            };
            cfg.focus = Some((k.min(1000), t));
            i += 3;
            continue;
        }
        if args[i] == "adaptive" {
            let values: Vec<i64> = args[i + 1..].iter().take(3).map_while(|a| a.parse().ok()).collect();
            let &[min, k, t] = values.as_slice() else {
                eprintln!("usage: adaptive MIN K T (nodes, iterations, centipawns)");
                return;
            };
            cfg.settle = Some(Settle { min_nodes: min.max(0) as u64, iterations: k.max(0) as u32, margin: t as i32 });
            i += 4;
            continue;
        }
        let Some(value) = args.get(i + 1) else {
            eprintln!("option '{}' needs a value", args[i]);
            return;
        };
        let value = value.parse::<u64>();
        match (args[i].as_str(), value) {
            ("threads", Ok(v)) => threads = (v as usize).max(1),
            ("positions", Ok(v)) => target = v,
            ("nodes", Ok(v)) => cfg.nodes = v.max(1),
            ("seed", Ok(v)) => seed = v,
            ("random", Ok(v)) => cfg.random_plies = v as usize,
            ("explore", Ok(v)) => cfg.explore = (v as usize).min(1000),
            ("siblings", Ok(v)) => cfg.siblings = (v as usize).min(1000),
            ("sibnodes", Ok(v)) => cfg.sibling_nodes = v.max(1),
            ("sibtemp", Ok(v)) => cfg.sibling_temp = v as i32,
            ("opening", Ok(v)) => cfg.max_opening_score = v as i32,
            ("win", Ok(v)) => cfg.win_score = (v as i32).max(1),
            (name, _) => {
                eprintln!("bad option '{name} {}'", args[i + 1]);
                return;
            }
        }
        i += 2;
    }

    if cfg.sibling_nodes == 0 {
        cfg.sibling_nodes = (cfg.nodes / 2).max(1);
    }
    cfg.sibling_settle = cfg.settle.map(|s| Settle {
        min_nodes: (s.min_nodes as u128 * cfg.sibling_nodes as u128 / cfg.nodes as u128) as u64,
        ..s
    });

    let file = OpenOptions::new().create(true).append(true).open(path).unwrap_or_else(|e| {
        eprintln!("cannot open {path}: {e}");
        std::process::exit(1);
    });
    let moves_file = with_moves.then(|| open_moves(path, &file));
    let file = Mutex::new((file, crate::journal::open("selfplay"), moves_file));
    let stop_file = format!("{path}.stop");
    let totals = Totals {
        positions: AtomicU64::new(0),
        siblings: AtomicU64::new(0),
        games: AtomicU64::new(0),
        results: [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)],
        stop: AtomicBool::new(false),
        spent: Mutex::new(Spent::new()),
        focus: Mutex::new(FocusStats::new()),
    };
    println!(
        "datagen: {threads} threads, {} nodes per move{}, {} random opening plies (kept within {}), explore {}/1000, won at {}, seed {seed}, writing {path}",
        cfg.nodes,
        if cfg.hard { " (hard limit)" } else { "" },
        cfg.random_plies,
        cfg.max_opening_score,
        cfg.explore,
        cfg.win_score
    );
    if cfg.siblings > 0 {
        println!(
            "datagen: side positions at {}/1000 of the game's, {} nodes each, temperature {}",
            cfg.siblings, cfg.sibling_nodes, cfg.sibling_temp
        );
    }
    if let Some((k, t)) = cfg.focus {
        println!(
            "datagen: focus, a quiet record is kept with chance min(1, {k}/1000 + error/{t}), error in 1/1000 of a winning chance"
        );
    }
    if let (Some(s), Some(side)) = (cfg.settle, cfg.sibling_settle) {
        println!(
            "datagen: adaptive, a search ends after {} nodes (side positions {}) once its best move held for {} iterations within {} cp",
            s.min_nodes, side.min_nodes, s.iterations, s.margin
        );
    }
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
                    let mut moves = Vec::with_capacity(2 * 512);
                    let mut spent = Spent::new();
                    let mut focus =
                        cfg.focus.map(|f| Focuser::new(f, seed ^ (t as u64 + 1).wrapping_mul(0x9E6C_63D0_676A_9A99)));
                    while !totals.stop.load(Relaxed) {
                        let result =
                            play_game(&mut worker, &mut rng, &cfg, &mut records, &mut moves, &mut spent, &mut focus);
                        {
                            // Searches of unusable openings cost time too.
                            let mut all = totals.spent.lock().unwrap();
                            all.game.take(&mut spent.game);
                            all.side.take(&mut spent.side);
                        }
                        if let Some(f) = focus.as_mut() {
                            totals.focus.lock().unwrap().take(&mut f.stats);
                        }
                        let Some(result) = result else {
                            continue;
                        };
                        let count = records.len() / RECORD_SIZE;
                        let beside =
                            records.chunks_exact(RECORD_SIZE).filter(|r| r[27] & SIBLING_FLAG != 0).count();
                        {
                            let mut output = file.lock().unwrap();
                            // Moves first: a kill between the two writes
                            // then leaves the surplus where `open_moves`
                            // looks for it.
                            if let Some(side) = output.2.as_mut() {
                                side.write_all(&moves).expect("write failed");
                            }
                            output.0.write_all(&records).expect("write failed");
                            crate::journal::record(&mut output.1, result, count);
                        }
                        totals.positions.fetch_add(count as u64, Relaxed);
                        totals.siblings.fetch_add(beside as u64, Relaxed);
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
                report(&totals, start, &cfg);
            }
        }
    });
    let _ = std::fs::remove_file(&stop_file);
    report(&totals, start, &cfg);
}

fn report(totals: &Totals, start: std::time::Instant, cfg: &Config) {
    let positions = totals.positions.load(Relaxed);
    let games = totals.games.load(Relaxed).max(1);
    let secs = start.elapsed().as_secs_f64().max(1e-9);
    let [l, d, w] = [0, 1, 2].map(|i| totals.results[i].load(Relaxed) * 100 / games);
    let beside = totals.siblings.load(Relaxed);
    let tail = if beside > 0 { format!(", {beside} of them beside the games") } else { String::new() };
    println!(
        "{positions} positions, {games} games ({w}% white wins, {d}% draws, {l}% black wins), {:.0} positions/s, {:.0} per game{tail}",
        positions as f64 / secs,
        positions as f64 / games as f64
    );
    let spent = totals.spent.lock().unwrap().clone();
    let all = spent.game.nodes + spent.side.nodes;
    println!(
        "nodes{}: {:.0} per record; game {}{}",
        if cfg.hard { " (hard limit)" } else { "" },
        all as f64 / positions.max(1) as f64,
        spent.game.summary(),
        if spent.side.count > 0 { format!("; side {}", spent.side.summary()) } else { String::new() }
    );
    if cfg.focus.is_some() {
        println!("{}", totals.focus.lock().unwrap().summary());
    }
}
