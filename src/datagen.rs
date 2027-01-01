//! Self-play training data for the neural network evaluation.
//!
//!   MoruMori-1 datagen <file> [threads N] [positions N] [nodes N] [seed N]
//!                      [random N] [explore N] [opening N] [win N]
//!                      [dfrc N]
//!                      [siblings N] [sibmen A B C] [sibnodes N] [sibtemp N]
//!                      [siblook N] [leafstart N] [lines N] [exam] [until MEN N]
//!                      [thin N M]
//!                      [adaptive MIN K T] [moves]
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
//! With `leafstart N`, one game in N starts not from an opening but from a
//! position one of our own searches looked at and no game went to (see
//! `leaf_start`). Results of games are results of positions that two searches
//! chose; what a search asks the network about, nobody chose.
//!
//! With `lines N`, N games in a thousand start not from random plies but from
//! an opening line that our own search chose (`lines.rs`). `<file>.starts` gets
//! the key (`Position::hash`, 8 bytes, little-endian) of the position each of
//! them began at, in the order of the games. One line in twenty is never
//! played, by a rule on its key alone (`lines::set_aside`); with `exam` only
//! those are. The first record of such a game is that position.
//!
//! With `until MEN N`, records are made only while MEN or more men are on the
//! board; the rest of the game is played with N nodes a move, for its result.
//!
//! With `dfrc N`, N games in a thousand start not from the standard
//! position but from a double Fischer-random one (see `dfrc_start`), and
//! then take their random plies as usual.

use crate::lines::{FOR_GAMES, Known, Lines};
use crate::position::Position;
use crate::search::{Limits, Settle, Shared, Worker};
use crate::types::*;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

pub const RECORD_SIZE: usize = 32;
/// Set in byte 27 of a record whose best move was a capture or promotion, or
/// whose search was a small one that only played on (`thin`): not a target.
pub const NOISY_FLAG: u8 = 2;
/// Set in byte 27 of every record of a game in which a random move was
/// played after the opening (`explore`): its result says little about any
/// of its positions.
pub const EXPLORED_FLAG: u8 = 4;
/// Set in byte 27 of a record that is not a position of the game but one
/// step to the side of it (`siblings`), searched on its own. No game was
/// played from it, so it always carries EXPLORED_FLAG as well.
///
/// Without EXPLORED_FLAG it marks the first record of a game that began at a
/// leaf of our search (`leafstart`): a position no game went to, and the
/// result is that of the game played from it. The records after it are
/// ordinary ones. No file older than 2026-12-25 holds such a record.
pub const SIBLING_FLAG: u8 = 8;

/// Whether a record is a position beside its game.
pub fn is_beside(r: &[u8]) -> bool {
    r[27] & (SIBLING_FLAG | EXPLORED_FLAG) == SIBLING_FLAG | EXPLORED_FLAG
}

/// Whether a record is the leaf its game began at. A game can end without a
/// record (its first search finds a mate): then there is none to ask, and no.
pub fn is_leaf_start(r: &[u8]) -> bool {
    r.get(27).is_some_and(|flags| flags & (SIBLING_FLAG | EXPLORED_FLAG) == SIBLING_FLAG)
}

/// Layout (little-endian). Bytes 0 to 26 have the fields of bulletformat's
/// `ChessBoard` (Jamie Whiting, MIT) in the same order, with our own piece
/// codes and seen from White:
///   0..8    occupancy bitboard
///   8..24   one 4-bit piece code (colour * 6 + type) per occupied square,
///           in ascending square order, low nibble first
///   24..26  search score in centipawns, from White's point of view; 0 where
///           the search takes a dead draw for a lead (`label`, since
///           2026-12-27)
///   26      game result for White: 0 loss, 1 draw, 2 win
///   27      bit 0: side to move (0 White, 1 Black)
///           bit 1: the move played from here was a capture or promotion,
///           so the score is not one a static evaluation should match
///           bit 2: the game contained random moves after the opening, so
///           only the score is a training target, not the result
///           bit 3: a position beside the game, not of it (see `sibling`);
///           the records of a game come first, then its side positions.
///           Without bit 2: the leaf that this game began at (`leafstart`)
///           bits 4 to 7: the castling rights (`Position::castling`), each
///           with the outermost rook of its side. 0 in files older than
///           2026-12-25, whatever the rights were. The trainer moves them to
///           byte 26 (`move_rights`)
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
    r[27] = pos.stm as u8 | pos.castling << 4;
    r[28] = pos.king_sq(WHITE) as u8;
    r[29] = pos.king_sq(BLACK) as u8;
    r[30..32].copy_from_slice(&(ply.min(65535) as u16).to_le_bytes());
    r
}

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() as u128 * n as u128) >> 64) as usize
    }
}

/// A double Fischer-random start: each side's back rank drawn on its own
/// from the 960 Chess960 arrangements (bishops on squares of both colours,
/// king between the rooks), pawns at home, White to move, everyone may
/// castle.
pub fn dfrc_start(rng: &mut Rng) -> Position {
    let (mut fen, mut rights) = (String::with_capacity(64), String::new());
    for black in [true, false] {
        let side = back_rank(rng).map(|c| if black { c } else { c.to_ascii_uppercase() });
        fen.push_str(std::str::from_utf8(&side).unwrap());
        fen.push_str(if black { "/pppppppp/8/8/8/8/PPPPPPPP/" } else { " w " });
        for (file, _) in side.iter().enumerate().filter(|(_, c)| c.eq_ignore_ascii_case(&b'r')) {
            rights.push((if black { b'a' } else { b'A' } + file as u8) as char);
        }
    }
    Position::from_fen(&(fen + &rights + " - 0 1")).expect("a Fischer-random start is a legal position")
}

/// One of the 960 back ranks, all equally likely, in small letters.
fn back_rank(rng: &mut Rng) -> [u8; 8] {
    let mut row = [b'.'; 8];
    // Even files and odd files are squares of opposite colours on any rank.
    row[2 * rng.below(4)] = b'b';
    row[2 * rng.below(4) + 1] = b'b';
    for piece in [b'q', b'n', b'n'] {
        let empty = row.iter().filter(|&&c| c == b'.').count();
        let k = rng.below(empty);
        let file = (0..8).filter(|&f| row[f] == b'.').nth(k).unwrap();
        row[file] = piece;
    }
    // The last three free squares, left to right: rook, king, rook.
    for piece in [b'r', b'k', b'r'] {
        let file = row.iter().position(|&c| c == b'.').unwrap();
        row[file] = piece;
    }
    row
}

/// What a record says of a position whose search scored `white_score`: 0 where
/// the board is a dead draw that the search takes for a lead, as it does over
/// and over in self-play (+99 and +32 in the median; 1,240 of 1,241 and 398 of
/// 398 games drawn, DataInventor, 2026-12-27). The game plays on by the score.
pub fn label(pos: &Position, white_score: i32) -> i32 {
    if white_score.abs() < MATE_IN_MAX && dead_draw(pos) { 0 } else { white_score }
}

/// Two knights against the bare king, who cannot be mated by force; or bishops
/// and pawns on one rook file against the bare king on the promotion square or
/// next to it, with no bishop of that square's shade: he can always stay there
/// or is stalemated. (Further from the corner such boards can be won.)
fn dead_draw(pos: &Position) -> bool {
    const DARK: u64 = 0xAA55_AA55_AA55_AA55;
    if pos.pieces[ROOK] | pos.pieces[QUEEN] != 0 {
        return false;
    }
    [WHITE, BLACK].into_iter().any(|us| {
        let king = pos.king_sq(us ^ 1);
        let [pawns, knights, bishops] = [PAWN, KNIGHT, BISHOP].map(|piece| pos.piece_bb(us, piece));
        if pos.colors[us ^ 1] != 1 << king {
            return false;
        }
        if knights != 0 {
            return knights.count_ones() == 2 && pawns | bishops == 0;
        }
        let corner = if pawns & !FILE_A == 0 { 0 } else { 7 } + if us == WHITE { 56 } else { 0 };
        let shade = if DARK >> corner & 1 != 0 { DARK } else { !DARK };
        pawns != 0
            && pawns & !(FILE_A << (corner & 7)) == 0
            && bishops != 0
            && bishops & shade == 0
            && (crate::attacks::king_attacks(corner) | 1 << corner) >> king & 1 != 0
    })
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
///   MoruMori-1 openings2 [count N] [plies N] [nodes N] [margin N] [min N] [threads N]
///
/// `min` keeps only positions at least that far from equal (either side
/// ahead), for a book that draws less: with colours paired, the side ahead
/// wins or holds, and a stronger build converts or defends more often.
///
/// The output depends only on the arguments and on the engine build (its
/// search and network), not on the number of threads: candidate `i` is
/// always the same position, and accepted candidates are printed in order.
pub fn openings2(args: &[String]) {
    let (mut count, mut plies, mut nodes, mut margin, mut min) = (8192usize, 8usize, 5000u64, 100i32, 0i32);
    let mut threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut i = 0;
    while i + 1 < args.len() {
        match (args[i].as_str(), args[i + 1].parse::<u64>()) {
            ("count", Ok(v)) => count = v as usize,
            ("plies", Ok(v)) => plies = v as usize,
            ("nodes", Ok(v)) => nodes = v.max(1),
            ("margin", Ok(v)) => margin = v as i32,
            ("min", Ok(v)) => min = v as i32,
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
        let (_, score) = search(worker, &pos, &history, nodes, None, None);
        if score.abs() > margin || score.abs() < min {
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
    /// Games per thousand that start from a double Fischer-random position
    /// (`dfrc_start`) instead of the standard one.
    dfrc: usize,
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
    ///
    /// The chance may differ with the men on the board (`sibmen`, groups as in
    /// `men_group`). Games spend most of their moves in endings, the clock and
    /// so the search spend most of theirs with many men on the board.
    siblings: [usize; 3],
    sibling_nodes: u64,
    sibling_temp: i32,
    /// First look for the reply with one part in `sibling_look` of
    /// `sibling_nodes`, and spend the whole budget only where a record can
    /// come of it: not in check, and no capture or promotion as the reply.
    /// 0: no such look.
    sibling_look: u64,
    /// One game in this many starts from a leaf (`leaf_start`). 0: none.
    leaf_start: usize,
    /// One position of a game in this many, by lot, is searched with `nodes`
    /// and trained on; the other moves are played with `thin_nodes`. 0 or 1:
    /// every one. Neighbours in a game are nearly one position: what our
    /// network gets wrong in one it gets wrong in the next (correlation 0.63,
    /// 0.35 four moves on), so more games teach more than more of each game.
    /// The others are written with NOISY_FLAG: the trainer skips them as
    /// targets and still looks ahead through them.
    thin: usize,
    thin_nodes: u64,
    /// Games per thousand that start from an opening line of our own search
    /// (`lines.rs`), and whether from those only that are set aside.
    lines: usize,
    exam: bool,
    /// With fewer men than this no more records are made, and the game is
    /// played out with `rest_nodes` a move. 0: never.
    until_men: u32,
    rest_nodes: u64,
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
}

impl Default for Config {
    fn default() -> Config {
        Config {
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
            dfrc: 0,
            explore: 0,
            siblings: [0; 3],
            sibling_nodes: 0,
            sibling_temp: 100,
            sibling_look: 0,
            leaf_start: 0,
            thin: 0,
            thin_nodes: 0,
            lines: 0,
            exam: false,
            until_men: 0,
            rest_nodes: 0,
            settle: None,
            sibling_settle: None,
            win_score: 1200,
            win_plies: 4,
            draw_score: 6,
            draw_plies: 10,
            draw_from_ply: 80,
            max_plies: 500,
        }
    }
}

struct Totals {
    positions: AtomicU64,
    siblings: AtomicU64,
    games: AtomicU64,
    leaf_games: AtomicU64,
    line_games: AtomicU64,
    line_nodes: AtomicU64,
    results: [AtomicU64; 3],
    stop: AtomicBool,
    spent: Mutex<Spent>,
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
pub struct Searches {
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

pub fn search(
    worker: &mut Worker,
    pos: &Position,
    history: &[u64],
    nodes: u64,
    settle: Option<Settle>,
    spent: Option<&mut Searches>,
) -> (Move, i32) {
    worker.own_size = true;
    worker.sh.stop.store(false, Relaxed);
    worker.sh.tt.new_search();
    worker.keys.clear();
    worker.keys.extend_from_slice(history);
    let limits = Limits {
        soft_nodes: Some(nodes),
        // The last iteration is finished, which on average takes the search
        // well past its budget; ending exactly at the budget (`hard`, 2026-12-15)
        // made worse labels for the same cost, see EXPERIMENTS.md.
        nodes: Some(nodes * 8),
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

/// Which of the three chances of `Config::siblings` holds for a position with
/// this many men: up to 13, 14 to 20, 21 and more.
fn men_group(men: u32) -> usize {
    (men > 13) as usize + (men > 20) as usize
}

/// How many replies are followed from a side step before giving up on
/// finding a quiet position.
pub const SIBLING_STEPS: usize = 3;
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
                worker.sh.tt.probe(pos.table_key_after(mv), 1).map_or(SIBLING_UNKNOWN_LOSS, |e| best_score + e.score);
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
    for step in 0..SIBLING_STEPS {
        if side.legal_moves().len == 0 || side.halfmove >= 100 || side.is_insufficient_material() {
            break;
        }
        if cfg.sibling_look > 0 {
            if side.in_check() && step + 1 == SIBLING_STEPS {
                break;
            }
            let look = (cfg.sibling_nodes / cfg.sibling_look).max(1);
            let (reply, score) = search(worker, &side, history, look, cfg.sibling_settle, Some(&mut spent.side));
            if score.abs() >= MATE_IN_MAX {
                break;
            }
            if side.in_check() || reply.is_noisy() {
                history.push(side.hash);
                side.make(reply);
                continue;
            }
        }
        let (reply, score) =
            search(worker, &side, history, cfg.sibling_nodes, cfg.sibling_settle, Some(&mut spent.side));
        if score.abs() >= MATE_IN_MAX {
            break;
        }
        if !side.in_check() && !reply.is_noisy() {
            let white_score = if side.stm == WHITE { score } else { -score };
            let mut record = pack(&side, label(&side, white_score), history.len());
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

/// The ply counter of a game that starts at a leaf stands at most here, so that
/// none of them is called drawn before 30 plies were played (`draw_from_ply`,
/// `draw_plies`): its result is what we want to know.
const LEAF_PLY: usize = 60;

/// How often, in a thousand, leaves are drawn from the search of a position
/// with this many men (`men_group`). Our games at 60+0.6 spend 0.48 and 0.66
/// times the nodes on a move with up to 13 and with 14 to 20 men that they
/// spend with more; here every move gets the same. (Until 2026-12-27 0.33 and
/// 0.50 stood here, the shares of TIME: a node with few men costs less.)
const LEAF_CHANCE: [usize; 3] = [480, 660, 1000];

/// A start for a game that nobody chose: one of the positions this thread's
/// games evaluated in their searches since the last such start, by lot, and
/// the plies before it. Within a search every evaluation has the same chance,
/// and searches count as real games spend their nodes (`LEAF_CHANCE`), so the
/// men on the board are spread as a match asks about them and not as games
/// end. Games that began at a leaf draw none: theirs lie deeper already.
///
/// Skipped is a position in check, one whose search answers with a capture or
/// promotion, and one whose score would end a game as won (`win`).
///
/// The game knows no more than its record will tell: no en passant square, a
/// fresh fifty-move counter, nothing before it. So `relabel` can play it again.
fn leaf_start(worker: &mut Worker, cfg: &Config, spent: &mut Spent) -> Option<(Position, usize)> {
    for (pos, plies) in worker.lot.take() {
        let pos = crate::relabel::record_position(&pack(&pos, 0, 0), 0);
        if pos.in_check()
            || pos.legal_moves().len == 0
            || pos.is_insufficient_material()
            || pos.occ().count_ones() < cfg.until_men
        {
            continue;
        }
        worker.sh.tt.clear();
        worker.clear();
        let (best, score) = search(worker, &pos, &[], cfg.nodes, cfg.settle, Some(&mut spent.game));
        if !best.is_noisy() && score.abs() < cfg.win_score {
            return Some((pos, plies));
        }
    }
    // The game starts from an opening after all, knowing nothing of these searches.
    worker.sh.tt.clear();
    worker.clear();
    None
}

/// An opening of random moves, or a line of our own search where `lines` is
/// there to make it, and the positions before it; nothing if it is unusable.
/// `start` gets the key of the line.
fn opening(
    worker: &mut Worker,
    rng: &mut Rng,
    cfg: &Config,
    lines: &mut Option<Lines>,
    start: &mut Option<u64>,
    spent: &mut Spent,
) -> Option<(Position, Vec<u64>)> {
    let dfrc = cfg.dfrc > 0 && rng.below(1000) < cfg.dfrc;
    let own = lines.as_mut().filter(|_| !dfrc && rng.below(1000) < cfg.lines);
    let (pos, history) = if let Some(lines) = own {
        let line = lines.draw(rng, cfg.exam)?;
        *start = Some(line.pos.hash);
        (line.pos, line.history)
    } else {
        random_plies(if dfrc { dfrc_start(rng) } else { Position::startpos() }, rng, cfg)?
    };
    if pos.legal_moves().len == 0 || pos.is_insufficient_material() {
        return None;
    }
    let (_, opening_score) = search(worker, &pos, &history, cfg.nodes, cfg.settle, Some(&mut spent.game));
    if opening_score.abs() > cfg.max_opening_score {
        return None;
    }
    Some((pos, history))
}

/// `pos` after some random moves, and the positions before it.
fn random_plies(mut pos: Position, rng: &mut Rng, cfg: &Config) -> Option<(Position, Vec<u64>)> {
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
    Some((pos, history))
}

/// Plays one game; returns its records with the result filled in, or
/// nothing if the opening was unusable. `moves` gets the chosen move of
/// every record, two bytes each. The positions beside the game, if
/// any were asked for, follow the game's own. `due`: it should start at a leaf.
/// `start` gets the key of the line of `lines` it began with, if it did.
fn play_game(
    worker: &mut Worker,
    rng: &mut Rng,
    cfg: &Config,
    due: bool,
    lines: &mut Option<Lines>,
    start: &mut Option<u64>,
    records: &mut Vec<u8>,
    moves: &mut Vec<u8>,
    spent: &mut Spent,
) -> Option<u8> {
    records.clear();
    moves.clear();
    *start = None;
    worker.sh.tt.clear();
    worker.clear();

    let leaf = if due { leaf_start(worker, cfg, spent) } else { None };
    let from_leaf = leaf.is_some();
    let (mut pos, mut history) = match leaf {
        Some((pos, plies)) => (pos, vec![0; plies.min(LEAF_PLY)]),
        None => opening(worker, rng, cfg, lines, start, spent)?,
    };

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

        let men = pos.occ().count_ones();
        let recorded = men >= cfg.until_men;
        // The first record of a game from a leaf says so, and is always a target.
        let full = recorded && (cfg.thin < 2 || from_leaf && records.is_empty() || rng.below(cfg.thin) == 0);
        let nodes = if full {
            cfg.nodes
        } else if recorded {
            cfg.thin_nodes
        } else {
            cfg.rest_nodes
        };
        let draws = cfg.leaf_start > 0
            && full
            && !from_leaf
            && rng.below(1000) < LEAF_CHANCE[men_group(men)];
        if draws {
            worker.lot.resume();
        }
        let (best, score) = search(worker, &pos, &history, nodes, cfg.settle, Some(&mut spent.game));
        if draws {
            worker.lot.pause();
        }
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
        if recorded && !pos.in_check() {
            let mut record = pack(&pos, label(&pos, white_score), ply);
            if best.is_noisy() || !full {
                record[27] |= NOISY_FLAG;
            }
            records.extend_from_slice(&record);
            moves.extend_from_slice(&best.0.to_le_bytes());
        }
        history.push(pos.hash);
        let chance = if recorded { cfg.siblings[men_group(men)] } else { 0 };
        if chance > 0 && rng.below(1000) < chance {
            if let Some((record, reply)) = sibling(worker, rng, cfg, &pos, best, score, &mut history, spent) {
                beside.extend_from_slice(&record);
                beside_moves.extend_from_slice(&reply.0.to_le_bytes());
            }
        }
        if cfg.explore > 0 && recorded && !from_leaf && rng.below(1000) < cfg.explore {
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
    if from_leaf {
        // Nothing was written if the first search found a mate.
        *records.get_mut(27)? |= SIBLING_FLAG;
    }
    // After the game, as a block: the trainer tells where a game ends by the
    // ply counter no longer rising, and these keep their own scores.
    records.extend_from_slice(&beside);
    moves.extend_from_slice(&beside_moves);
    Some(result)
}

/// A run that was killed can leave half a record at the end of its file, and
/// everything written after it would be read out of step. Cuts it off.
fn cut_half_record(path: &str, data: &std::fs::File) {
    let length = data.metadata().map_or(0, |m| m.len());
    let half = length % RECORD_SIZE as u64;
    if half > 0 {
        println!("datagen: {path} ends in the middle of a record, {half} bytes cut off");
        shorten(path, length - half);
    }
}

/// Cuts a file to its first `length` bytes, through a handle of its own:
/// Windows lets none that was opened to append do so.
fn shorten(path: &str, length: u64) {
    let file = OpenOptions::new().write(true).open(path);
    file.and_then(|f| f.set_len(length)).unwrap_or_else(|e| panic!("cannot shorten {path}: {e}"));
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
        shorten(path, shared * RECORD_SIZE as u64);
        shorten(&moves_path, shared * 2);
    }
    moves
}

pub fn run(args: &[String]) {
    let Some(path) = args.first() else {
        eprintln!(
            "usage: MoruMori-1 datagen <file> [threads N] [positions N] [nodes N] [seed N]\n\
             \x20      [random N]   random plies at the start of each game (default 8)\n\
             \x20      [dfrc N]     games per thousand that start from a double Fischer-random\n\
             \x20                   position, then take the random plies (default 0)\n\
             \x20      [explore N]  chance per thousand of a random move at any later ply (default 0)\n\
             \x20      [siblings N] chance per thousand, per position, of also labelling a position\n\
             \x20                   one step beside the game (default 0)\n\
             \x20      [sibmen A B C] the same with a chance of its own for up to 13, 14 to 20\n\
             \x20                   and 21 or more men on the board\n\
             \x20      [sibnodes N] node budget of those searches (default: half of nodes)\n\
             \x20      [sibtemp N]  how far below the best move, in centipawns, makes a side step\n\
             \x20                   e times less likely; 0 draws uniformly (default 100)\n\
             \x20      [siblook N]  look for the reply with one part in N of sibnodes first, and spend\n\
             \x20                   the whole only where a record can come of it (default 0: no look)\n\
             \x20      [leafstart N] one game in N starts from a position our own search looked at\n\
             \x20                   and no game went to, marked in its first record (default 0: none)\n\
             \x20      [thin N M]   search one position of a game in N with nodes and train on it;\n\
             \x20                   play the other moves with M nodes (default: search them all)\n\
             \x20      [lines N]    games per thousand that start from an opening line our own search\n\
             \x20                   chose, not from random plies; <file>.starts gets their keys (default 0)\n\
             \x20      [exam]       only from those lines that no other run of `lines` plays, one in 20\n\
             \x20      [until MEN N] no records with fewer than MEN men; play the game out with N nodes\n\
             \x20      [adaptive MIN K T] after MIN nodes, end a search once its best move has held\n\
             \x20                   for K iterations and its score moved at most T over them;\n\
             \x20                   nodes stays the most (side positions: MIN scaled to sibnodes)\n\
             \x20      [moves]      also write <file>.moves: the chosen move of every record"
        );
        return;
    };
    let mut threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut target = u64::MAX;
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    let mut cfg = Config::default();
    let mut with_moves = false;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "moves" {
            with_moves = true;
            i += 1;
            continue;
        }
        if args[i] == "exam" {
            cfg.exam = true;
            i += 1;
            continue;
        }
        if args[i] == "until" {
            let values: Vec<u64> = args[i + 1..].iter().take(2).map_while(|a| a.parse().ok()).collect();
            let &[men, nodes] = values.as_slice() else {
                eprintln!("usage: until MEN N (records down to MEN men, then N nodes a move to the end)");
                return;
            };
            (cfg.until_men, cfg.rest_nodes) = (men.min(32) as u32, nodes.max(1));
            i += 3;
            continue;
        }
        if args[i] == "thin" {
            let values: Vec<u64> = args[i + 1..].iter().take(2).map_while(|a| a.parse().ok()).collect();
            let &[n, nodes] = values.as_slice() else {
                eprintln!("usage: thin N M (one position in N is searched in full, the others with M nodes)");
                return;
            };
            (cfg.thin, cfg.thin_nodes) = (n as usize, nodes.max(1));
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
        if args[i] == "sibmen" {
            let values: Vec<usize> = args[i + 1..].iter().take(3).map_while(|a| a.parse().ok()).collect();
            let &[few, some, many] = values.as_slice() else {
                eprintln!("usage: sibmen A B C (chances per thousand for up to 13, 14 to 20, 21 or more men)");
                return;
            };
            cfg.siblings = [few, some, many].map(|v| v.min(1000));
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
            ("siblings", Ok(v)) => cfg.siblings = [(v as usize).min(1000); 3],
            ("sibnodes", Ok(v)) => cfg.sibling_nodes = v.max(1),
            ("sibtemp", Ok(v)) => cfg.sibling_temp = v as i32,
            ("siblook", Ok(v)) => cfg.sibling_look = v,
            ("leafstart", Ok(v)) => cfg.leaf_start = v as usize,
            ("lines", Ok(v)) => cfg.lines = (v as usize).min(1000),
            ("opening", Ok(v)) => cfg.max_opening_score = v as i32,
            ("dfrc", Ok(v)) => cfg.dfrc = (v as usize).min(1000),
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
    cut_half_record(path, &file);
    let moves_file = with_moves.then(|| open_moves(path, &file));
    let starts_file = (cfg.lines > 0).then(|| {
        let path = format!("{path}.starts");
        OpenOptions::new().create(true).append(true).open(&path).unwrap_or_else(|e| {
            eprintln!("cannot open {path}: {e}");
            std::process::exit(1);
        })
    });
    let file = Mutex::new((file, crate::journal::open("selfplay"), moves_file, starts_file));
    let known = Arc::new(Known::default());
    let stop_file = format!("{path}.stop");
    let totals = Totals {
        positions: AtomicU64::new(0),
        siblings: AtomicU64::new(0),
        games: AtomicU64::new(0),
        leaf_games: AtomicU64::new(0),
        line_games: AtomicU64::new(0),
        line_nodes: AtomicU64::new(0),
        results: [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)],
        stop: AtomicBool::new(false),
        spent: Mutex::new(Spent::new()),
    };
    println!(
        "datagen: {threads} threads, {} nodes per move, {} random opening plies (kept within {}), explore {}/1000, won at {}, seed {seed}, writing {path}",
        cfg.nodes,
        cfg.random_plies,
        cfg.max_opening_score,
        cfg.explore,
        cfg.win_score
    );
    if cfg.dfrc > 0 {
        println!("datagen: {}/1000 of the games start from a double Fischer-random position", cfg.dfrc);
    }
    if cfg.siblings != [0; 3] {
        let [few, some, many] = cfg.siblings;
        let chance = if few == some && some == many { few.to_string() } else { format!("{few}, {some}, {many}") };
        println!(
            "datagen: side positions at {chance}/1000 of the game's, {} nodes each, temperature {}",
            cfg.sibling_nodes, cfg.sibling_temp
        );
        if cfg.sibling_look > 0 {
            println!("datagen: a first look at each with a part in {} of the nodes", cfg.sibling_look);
        }
    }
    if cfg.leaf_start > 0 {
        println!("datagen: one game in {} starts from a leaf of our own search", cfg.leaf_start);
    }
    if cfg.thin > 1 {
        println!(
            "datagen: one position of a game in {} is searched in full, the others with {} nodes and not trained on",
            cfg.thin, cfg.thin_nodes
        );
    }
    if cfg.lines > 0 {
        let which = if cfg.exam { "that are set aside for exams" } else { "" };
        println!("datagen: {}/1000 of the games start from lines of our own search {which}", cfg.lines);
    }
    if cfg.until_men > 0 {
        println!("datagen: records down to {} men, then {} nodes a move", cfg.until_men, cfg.rest_nodes);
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
            let (file, totals, known) = (&file, &totals, &known);
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(scope, move || {
                    let mut rng = Rng(seed ^ (t as u64 + 1).wrapping_mul(0xD6E8_FEB8_6659_FD93));
                    let mut worker = Worker::new(0, Shared::new(8, 1));
                    let mut records = Vec::with_capacity(RECORD_SIZE * 512);
                    let mut moves = Vec::with_capacity(2 * 512);
                    let mut spent = Spent::new();
                    if cfg.leaf_start > 0 {
                        worker.lot.start(rng.next());
                    }
                    let mut lines = (cfg.lines > 0).then(|| Lines::new(known.clone(), FOR_GAMES));
                    let mut start = None;
                    // Games since the last one that began at a leaf.
                    let mut since = 0;
                    while !totals.stop.load(Relaxed) {
                        let due = cfg.leaf_start > 0 && since + 1 >= cfg.leaf_start;
                        let result = play_game(
                            &mut worker, &mut rng, &cfg, due, &mut lines, &mut start, &mut records, &mut moves, &mut spent,
                        );
                        {
                            // Searches of unusable openings cost time too.
                            let mut all = totals.spent.lock().unwrap();
                            all.game.take(&mut spent.game);
                            all.side.take(&mut spent.side);
                        }
                        if let Some(lines) = &mut lines {
                            totals.line_nodes.fetch_add(std::mem::take(&mut lines.spent), Relaxed);
                        }
                        let Some(result) = result else {
                            continue;
                        };
                        let count = records.len() / RECORD_SIZE;
                        let beside =
                            records.chunks_exact(RECORD_SIZE).filter(|r| is_beside(r)).count();
                        let from_leaf = is_leaf_start(&records);
                        since = if from_leaf { 0 } else { since + 1 };
                        {
                            let mut output = file.lock().unwrap();
                            // Moves first: a kill between the two writes
                            // then leaves the surplus where `open_moves`
                            // looks for it.
                            if let Some(side) = output.2.as_mut() {
                                side.write_all(&moves).expect("write failed");
                            }
                            if let (Some(file), Some(key)) = (output.3.as_mut(), start) {
                                file.write_all(&key.to_le_bytes()).expect("write failed");
                            }
                            output.0.write_all(&records).expect("write failed");
                            crate::journal::record(&mut output.1, result, count);
                        }
                        totals.positions.fetch_add(count as u64, Relaxed);
                        totals.siblings.fetch_add(beside as u64, Relaxed);
                        totals.games.fetch_add(1, Relaxed);
                        totals.leaf_games.fetch_add(from_leaf as u64, Relaxed);
                        totals.line_games.fetch_add(start.is_some() as u64, Relaxed);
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
        "nodes: {:.0} per record; game {}{}",
        all as f64 / positions.max(1) as f64,
        spent.game.summary(),
        if spent.side.count > 0 { format!("; side {}", spent.side.summary()) } else { String::new() }
    );
    let leaves = totals.leaf_games.load(Relaxed);
    if leaves > 0 {
        println!("games from a leaf: {leaves}, one in {:.1}", games as f64 / leaves as f64);
    }
    let (lines, nodes) = (totals.line_games.load(Relaxed), totals.line_nodes.load(Relaxed));
    if lines > 0 {
        println!(
            "games from lines of our own: {lines}, {} nodes for each, {:.1}% of all nodes",
            nodes / lines,
            nodes as f64 * 100.0 / (all + nodes) as f64
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays games until `n` were kept, with the hand-written evaluation.
    /// Records and moves of each, and what the searches spent.
    fn games(n: usize, seed: u64, cfg: Config) -> (Vec<(Vec<u8>, Vec<u8>)>, Spent) {
        crate::tests::init();
        let play = move || {
            let (mut worker, mut rng) = (Worker::new(0, Shared::new(8, 1)), Rng(seed));
            let (mut out, mut spent) = (Vec::new(), Spent::new());
            while out.len() < n {
                let (mut records, mut moves) = (Vec::new(), Vec::new());
                if play_game(&mut worker, &mut rng, &cfg, false, &mut None, &mut None, &mut records, &mut moves, &mut spent).is_some() {
                    out.push((records, moves));
                }
            }
            (out, spent)
        };
        std::thread::Builder::new().stack_size(32 << 20).spawn(play).unwrap().join().unwrap()
    }

    /// With `siblook` the positions beside the game are still quiet ones with
    /// a quiet reply, and each costs fewer nodes.
    #[test]
    fn a_look_saves_the_search_of_positions_that_give_no_record() {
        let mut price = [0.0; 2];
        for (k, look) in [0, 8].into_iter().enumerate() {
            let cfg = Config { nodes: 400, siblings: [1000; 3], sibling_nodes: 400, sibling_look: look, ..Config::default() };
            let (games, spent) = games(6, 5, cfg);
            let mut rows = 0;
            for (records, moves) in &games {
                assert_eq!(records.len() / RECORD_SIZE, moves.len() / 2);
                for (r, m) in records.chunks_exact(RECORD_SIZE).zip(moves.chunks_exact(2)) {
                    if is_beside(r) {
                        let (pos, mv) = (crate::relabel::record_position(r, 0), Move(u16::from_le_bytes([m[0], m[1]])));
                        assert!(!pos.in_check() && !mv.is_noisy() && r[27] & EXPLORED_FLAG != 0, "{}", pos.fen());
                        rows += 1;
                    }
                }
            }
            assert!(rows > 100, "{rows}");
            price[k] = spent.side.nodes as f64 / rows as f64;
        }
        assert!(price[1] < 0.9 * price[0], "{price:?}");
    }

    /// The dead draws that a record calls 0, for both sides and both files,
    /// and their neighbours that keep the score of the search.
    #[test]
    fn a_dead_draw_is_labelled_zero() {
        crate::tests::init();
        for (fen, dead) in [
            ("k7/8/P7/1K6/8/8/4B3/8 w - - 0 1", false), // a bishop on light squares, and a8 is light
            ("k7/8/P7/1K6/8/8/3B4/8 w - - 0 1", true),
            ("7k/8/7P/6K1/8/8/3B4/8 b - - 0 1", false),
            ("7k/8/7P/6K1/8/8/4B3/8 b - - 0 1", true),
            ("8/6k1/8/6KP/7P/8/4B3/8 w - - 0 1", true),
            ("8/5k2/8/6KP/7P/8/4B3/8 w - - 0 1", false), // the king too far away
            ("8/8/4b3/8/p7/1k6/8/K7 w - - 0 1", true),
            ("8/8/5b2/8/p7/1k6/8/K7 w - - 0 1", false),
            ("7k/7p/8/6KP/8/8/4B3/8 w - - 0 1", false), // not bare
            ("7k/8/8/6KP/8/6P1/4B3/8 w - - 0 1", false),
            ("7k/8/7P/6K1/8/8/4B3/3N4 w - - 0 1", false),
            ("7k/8/7P/6K1/8/8/8/8 w - - 0 1", false),
            ("8/8/8/4k3/8/8/8/2N1K1N1 w - - 0 1", true),
            ("8/8/8/4k3/8/8/4P3/2N1K1N1 w - - 0 1", false),
            ("8/8/8/4k3/8/8/8/2N1K1B1 w - - 0 1", false),
        ] {
            let pos = Position::from_fen(fen).unwrap();
            assert_eq!(label(&pos, -120), if dead { 0 } else { -120 }, "{fen}");
            assert_eq!(label(&pos, MATE_IN_MAX), MATE_IN_MAX, "{fen}");
        }
    }

    /// With `thin` about one quiet position in N is left for the trainer, a
    /// game costs far fewer nodes, and N = 1 changes nothing.
    #[test]
    fn thin_games_keep_one_position_in_a_few() {
        let cfg = |thin, thin_nodes| Config { nodes: 600, thin, thin_nodes, siblings: [200; 3], sibling_nodes: 200, ..Config::default() };
        let (all, dear) = games(8, 3, cfg(0, 0));
        assert!(all == games(8, 3, cfg(1, 50)).0, "one in one is not every one");
        let (thin, cheap) = games(8, 3, cfg(4, 100));
        let (mut kept, mut quiet) = (0, 0);
        for (records, moves) in &thin {
            assert_eq!(records.len() / RECORD_SIZE, moves.len() / 2);
            for (r, m) in records.chunks_exact(RECORD_SIZE).zip(moves.chunks_exact(2)) {
                let noisy = Move(u16::from_le_bytes([m[0], m[1]])).is_noisy();
                assert!(!noisy || r[27] & NOISY_FLAG != 0, "a capture as a target");
                if !noisy && !is_beside(r) {
                    quiet += 1;
                    kept += (r[27] & NOISY_FLAG == 0) as usize;
                }
            }
        }
        assert!(quiet > 200 && kept * 7 > quiet && kept * 3 < quiet, "{kept} of {quiet}");
        let price = |s: &Spent| s.game.nodes as f64 / s.game.count as f64;
        assert!(price(&cheap) < 0.6 * price(&dear), "{} and {}", price(&cheap), price(&dear));
    }

    /// Games that begin at a leaf of our own search: the first record says so
    /// and is a quiet position, open by its score; the rest are as ever, and
    /// `relabel` finds the games and their scores again.
    #[test]
    fn games_begin_at_leaves_of_our_search() {
        crate::tests::init();
        let play = || {
            let cfg = Config { nodes: 300, leaf_start: 3, siblings: [200; 3], sibling_nodes: 200, win_score: 600, ..Config::default() };
            let (mut worker, mut rng) = (Worker::new(0, Shared::new(8, 1)), Rng(7));
            worker.lot.start(5);
            let (mut leaves, mut data, mut kept, mut same) = (Vec::new(), Vec::new(), 0, 0);
            for n in 0..90 {
                let (mut records, mut moves, mut spent) = (Vec::new(), Vec::new(), Spent::new());
                let due = n % 3 == 2;
                if play_game(&mut worker, &mut rng, &cfg, due, &mut None, &mut None, &mut records, &mut moves, &mut spent).is_none() {
                    continue;
                }
                kept += 1;
                assert_eq!(records.len() / RECORD_SIZE, moves.len() / 2);
                assert!(due || !is_leaf_start(&records));
                assert!(records[RECORD_SIZE..].chunks_exact(RECORD_SIZE).all(|r| !is_leaf_start(r)));
                if is_leaf_start(&records) {
                    let pos = crate::relabel::record_position(&records[..RECORD_SIZE], 0);
                    assert!(!pos.in_check(), "{}", pos.fen());
                    leaves.push(pos.occ().count_ones());
                    let (mut new, mut side) = (records.clone(), vec![0; records.len() / 4]);
                    crate::relabel::relabel_game(&mut worker, &mut new, &mut side, 300, false);
                    same += (new[24..26] == records[24..26]) as usize;
                }
                data.extend_from_slice(&records);
            }
            assert_eq!(crate::relabel::games(&data).len() - 1, kept);
            (leaves, same)
        };
        assert!(!is_leaf_start(&[]), "a game that wrote nothing");
        let (leaves, same) = std::thread::Builder::new().stack_size(32 << 20).spawn(play).unwrap().join().unwrap();
        assert!(leaves.len() >= 20 && same == leaves.len(), "{same} of {leaves:?}");
        assert!(leaves.iter().any(|&m| m > 24) && leaves.iter().any(|&m| m < 18), "{leaves:?}");
    }

    /// Games from lines of our own begin with the position whose key is given,
    /// and with `until` no row has fewer men while the game still has its result.
    #[test]
    fn games_begin_with_lines_of_our_own() {
        crate::tests::init();
        let play = || {
            let cfg = Config { nodes: 300, lines: 1000, until_men: 20, rest_nodes: 100, siblings: [200; 3], sibling_nodes: 100, win_score: 600, ..Config::default() };
            let (mut worker, mut rng) = (Worker::new(0, Shared::new(8, 1)), Rng(9));
            let mut lines = Some(Lines::new(Arc::default(), FOR_GAMES));
            let (mut kept, mut decided, mut known) = (0, 0, 0);
            while kept < 20 {
                let (mut records, mut moves, mut start) = (Vec::new(), Vec::new(), None);
                let result = play_game(&mut worker, &mut rng, &cfg, false, &mut lines, &mut start, &mut records, &mut moves, &mut Spent::new());
                let Some(result) = result else { continue };
                kept += 1;
                decided += (result != 1) as usize;
                assert_eq!(records.len() / RECORD_SIZE, moves.len() / 2);
                let first = crate::relabel::record_position(&records[..RECORD_SIZE], 0);
                known += (start == Some(first.hash)) as usize;
                for r in records.chunks_exact(RECORD_SIZE).filter(|r| !is_beside(r)) {
                    assert!(crate::relabel::record_position(r, 0).occ().count_ones() >= 20 && r[26] == result);
                }
            }
            (decided, known)
        };
        let (decided, known) = std::thread::Builder::new().stack_size(32 << 20).spawn(play).unwrap().join().unwrap();
        // A record does not tell of a pawn that can be taken en passant: then the key is another.
        assert!(decided > 3 && known > 16, "{decided} {known}");
    }

    /// A file that ends inside a record is cut back to whole ones before more
    /// is written, and one that does not stays as it is.
    #[test]
    fn half_a_record_is_cut_off() {
        let path = std::env::temp_dir().join(format!("morumori-half-{}.bin", std::process::id()));
        let name = path.to_str().unwrap();
        let bytes: Vec<u8> = (0..3 * RECORD_SIZE as u8 + 11).collect();
        std::fs::write(&path, &bytes).unwrap();
        for _ in 0..2 {
            let mut data = OpenOptions::new().append(true).open(&path).unwrap();
            cut_half_record(name, &data);
            data.write_all(&[7; RECORD_SIZE]).unwrap();
        }
        let after = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(after, [&bytes[..3 * RECORD_SIZE], &[7; 2 * RECORD_SIZE]].concat());
    }

    /// Games get their scores back from `relabel` with the same engine
    /// and budget. Not all: a record does not say what came before the first
    /// one of its game, nor its fifty-move counter.
    #[test]
    fn a_game_is_searched_again_as_it_was() {
        let (games, _) = games(24, 11, Config { nodes: 300, dfrc: 300, ..Config::default() });
        let again = move || {
            let mut worker = Worker::new(0, Shared::new(8, 1));
            let mut same = 0;
            for (game, _) in &games {
                let (mut new, mut side) = (game.clone(), vec![0; game.len() / RECORD_SIZE * crate::relabel::SIDE_SIZE]);
                crate::relabel::relabel_game(&mut worker, &mut new, &mut side, 300, false);
                same += (new == *game) as usize;
            }
            (same, games.len())
        };
        let (same, all) = std::thread::Builder::new().stack_size(32 << 20).spawn(again).unwrap().join().unwrap();
        assert!(same * 3 > all * 2, "{same} of {all}");
    }
}
