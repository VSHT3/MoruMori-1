//! Alpha-beta search: iterative deepening with aspiration windows, principal
//! variation search, a shared transposition table and staged move ordering.
//! One `Worker` per thread; threads cooperate only through the transposition
//! table (Lazy SMP).
//!
//! The search has one currency, effort, counted in 1/1024 of a ply. What is
//! known about a node (its type, what the hash table says of it, where its
//! evaluation stands against the window and how it has moved, how far the
//! network has lately been wrong in such positions) is summed once into a
//! `Node`. What is known about a move (its number, its history, the danger it
//! leaves or enters, and, once made, how the position after it looks) is
//! added move by move. The sum says how many plies the move is spared, and
//! the same sum decides whether the move is searched at all, how deep its
//! first look goes, and how deep a second look goes. The hash move is
//! measured directly against all other moves instead (`singular`).

use crate::attacks::{bishop_attacks, king_attacks, knight_attacks, pawn_attacks, rook_attacks};
use crate::eval;
use crate::nnue::{self, Accumulators};
use crate::params::*;
use crate::position::{Position, SEE_VALUE};
use crate::tt::*;
use crate::types::*;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering::Relaxed};
use crate::drift::{self, K, ask};
use std::time::Instant;

/// One ply in the units effort is counted in.
const PLY: i32 = 1024;
const HIST_MAX: i32 = 16384;
/// Continuation history is kept apart for quiet and noisy earlier moves.
const CONT_CLASSES: usize = 2;
/// Continuation-history row used when there is no previous move.
const CONT_NONE: usize = CONT_CLASSES * 768;
/// Slots a side of a correction table; `corr_bits` says how many are used.
const CORR_SIZE: usize = 65536;
/// Correction tables: pawns, White's pieces, Black's pieces, minor pieces and
/// kings, the last two moves, the last move and the one three plies before it.
const CORR_TABLES: usize = 6;
const CORR_GRAIN: i32 = 256;
const PAWN_HIST: usize = 512;
/// Plies from the root with a quiet history of their own.
const LOW_PLIES: usize = 4;
/// Iterations whose scores tell the time management how far the score travels.
const TRAVEL: usize = 6;
/// Stack slots before ply 0, so look-backs never go out of bounds.
const SS: usize = 5;
const PV_W: usize = MAX_PLY + 1;
/// Slots a side of the large correction table that learns beside the real one.
const BIG_BITS: usize = 18;

/// Effort a late move is spared before any fact about it is known,
/// [is_quiet][depth][move number], in 1/1024 ply.
static SPARE: [[[AtomicI32; 64]; 64]; 2] = [const { [const { [const { AtomicI32::new(0) }; 64] }; 64] }; 2];

/// Fill the reduction table. Must run once at startup, and again whenever
/// a tuning parameter changes.
pub fn init_tables() {
    let shape = [(eff_noisy_base(), eff_noisy_div()), (eff_quiet_base(), eff_quiet_div())];
    for (quiet, (base, div)) in shape.into_iter().enumerate() {
        for d in 1..64 {
            for m in 1..64 {
                let plies = base as f64 / 100.0 + (d as f64).ln() * (m as f64).ln() * 100.0 / div as f64;
                SPARE[quiet][d][m].store((plies * PLY as f64) as i32, Relaxed);
            }
        }
    }
}

#[inline(always)]
fn spare(quiet: bool, depth: i32, number: usize) -> i32 {
    SPARE[quiet as usize][depth.min(63) as usize][number.min(63)].load(Relaxed)
}

/// Whole plies of an effort: a leftover fraction f of a ply counts as one
/// more with chance f, drawn from the position's hash, so that every weight
/// has the effect its value says instead of acting in steps.
#[inline(always)]
fn plies(effort: i32, hash: u64) -> i32 {
    (effort + (hash & 1023) as i32) >> 10
}

/// State shared by all search threads.
pub struct Shared {
    pub tt: TT,
    pub stop: AtomicBool,
    pub nodes: Vec<AtomicU64>,
    /// When the opponent played the move a `Limits::ponder` search expects.
    pub hit: Mutex<Option<Instant>>,
}

impl Shared {
    pub fn new(hash_mb: usize, threads: usize) -> Arc<Shared> {
        Arc::new(Shared {
            tt: TT::new(hash_mb),
            stop: AtomicBool::new(false),
            nodes: (0..threads).map(|_| AtomicU64::new(0)).collect(),
            hit: Mutex::new(None),
        })
    }
    pub fn total_nodes(&self) -> u64 {
        self.nodes.iter().map(|n| n.load(Relaxed)).sum()
    }
}

#[derive(Clone, Default)]
pub struct Limits {
    pub depth: Option<i32>,
    pub nodes: Option<u64>,
    /// Finish the current iteration once this many nodes are spent.
    pub soft_nodes: Option<u64>,
    pub movetime: Option<u64>,
    pub time: [Option<u64>; 2],
    pub inc: [u64; 2],
    pub movestogo: Option<u64>,
    pub infinite: bool,
    /// Think on the opponent's time: no answer and no clock before `Shared::hit`.
    pub ponder: bool,
    /// Report this many root moves, each with its line (0 and 1: the best).
    pub multi_pv: usize,
    /// Show the chances to win, draw and lose beside every score.
    pub show_wdl: bool,
    /// Write castling as the king taking its rook (`Position::uci`).
    pub chess960: bool,
    /// Search only these legal moves of the root (empty: all).
    pub searchmoves: Vec<Move>,
    /// End the search once a mate in so many moves is found, for either side.
    pub mate: Option<i32>,
    pub overhead: u64,
    /// Measured (`GuiCost` in uci.rs), 0 with a fast GUI: the milliseconds a
    /// move costs beyond the search, and those to keep for a bad moment.
    pub gui_cost: u64,
    pub reserve: u64,
    pub silent: bool,
    /// Node clock: count this many nodes, summed over all threads, as one
    /// millisecond (0: the wall clock).
    pub node_time: u64,
    /// When the clock began to run, if that was before the search did.
    pub start: Option<Instant>,
    /// Data generation only: end the search early once the root is settled.
    pub settle: Option<Settle>,
}

impl Limits {
    /// The time for this move in milliseconds, if there is a clock: a soft
    /// target (checked between iterations, scaled by how settled the search
    /// looks) and a hard cap.
    #[cold]
    pub fn budget(&self, stm: usize) -> Option<(u64, u64)> {
        let clock = self.time[stm]?;
        let cost = self.gui_cost;
        // Every move up to the control loses the overhead, not only this
        // one. A quarter of the clock is left to think with, or less if the
        // loss is measured and not only an option.
        let moves = self.movestogo.map_or(1, |m| m.clamp(1, 40));
        let lost = self.overhead.max(cost) * moves;
        let soft = tm_soft() as u64;
        if let Some(mtg) = self.movestogo {
            let most = if cost + self.reserve > 0 { clock - clock / 16 } else { self.overhead.max(clock * 3 / 4) };
            let t = clock.saturating_sub((lost + self.reserve).min(most)).max(1);
            // Moves take a little over their share on average, so the clock
            // is shared among two more than are left. And a run of long
            // searches must not starve the last moves before the control: a
            // tighter hard stop.
            let base = t / (mtg.clamp(1, 40) + 2) + self.inc[stm];
            return Some(((base * (soft * 6 / 5) / 100).min(t), (base * 3).min(t / 2).max(1)));
        }
        let t = clock.saturating_sub(lost).max(1);
        // What the GUI takes of the increment is not ours to spend, and what
        // it takes beyond that is kept back for the next 60 moves. The clock
        // settles where the first term pays for the rest of the increment,
        // so above the reserve; below it the moves get shorter.
        let gain = self.inc[stm].saturating_sub(cost);
        let kept = self.reserve + 60 * cost.saturating_sub(self.inc[stm]);
        let free = t as i64 - kept as i64;
        let base = (free / 22 + gain as i64 * 3 / 4).max(t as i64 / 176) as u64;
        let hard = (base * 4).min(t * 6 / 10).min(base.max(free.max(0) as u64));
        Some(((base * soft / 100).min(t), hard.max(1)))
    }
}

/// After at least `min_nodes`, a completed iteration ends the search if the
/// best move has stayed the same over the last `iterations` iterations and
/// the scores of those iterations and the one before lie within `margin`.
#[derive(Clone, Copy)]
pub struct Settle {
    pub min_nodes: u64,
    pub iterations: u32,
    pub margin: i32,
}

#[derive(Clone, Copy)]
struct Stack {
    static_eval: i32,
    mv: Move,
    excluded: Move,
    killer: Move,
    /// Row of the continuation-history table for the move made at this ply.
    cont: usize,
    /// Plies the singular test has added on the path to this node.
    extended: i32,
    /// Squares the opponent attacked when the move at this ply was chosen.
    threats: u64,
    /// Beta cutoffs seen at this ply since the grandparent node was entered
    /// (at the first ply: since the root was).
    cutoffs: i32,
    /// Effort the move at this ply was spared, while its reduced search runs.
    spared: i32,
    /// Number of the move at this ply in its node (0 when ProbCut made it).
    number: i32,
    /// The node is or was on a principal variation.
    former_pv: bool,
    /// Row of the pawn history for the moves of this node.
    pawns: usize,
}

const EMPTY_STACK: Stack = Stack {
    static_eval: NO_SCORE,
    mv: Move::NONE,
    excluded: Move::NONE,
    killer: Move::NONE,
    cont: CONT_NONE,
    extended: 0,
    threats: 0,
    cutoffs: 0,
    spared: 0,
    number: 0,
    former_pv: false,
    pawns: 0,
};

pub struct SearchResult {
    pub best: Move,
    /// The reply expected to it, if one is known.
    pub ponder: Move,
    pub score: i32,
    pub depth: i32,
    pub nodes: u64,
}

/// The limits of a search that ponders, until its clock starts to run.
struct Held {
    hard_ms: u64,
    node_limit: u64,
    /// The last iteration would have ended a search on the clock.
    ready: bool,
}

/// One of the best root moves (`Limits::multi_pv`), as last searched.
struct Line {
    depth: i32,
    seldepth: usize,
    score: i32,
    /// "" or " lowerbound".
    bound: &'static str,
    /// Begins with the root move.
    pv: Vec<Move>,
}

/// What a thread has learned from its searches, in one piece on huge pages
/// (`zeroed`: the alignment is `HUGE`).
#[cfg_attr(target_os = "linux", repr(C, align(0x20_0000)))]
#[cfg_attr(not(target_os = "linux"), repr(C, align(64)))]
struct Histories {
    /// [side][from attacked][to attacked][from-to]
    main: [i16; 2 * 4 * 4096],
    /// [piece][to][captured type][to attacked]
    capt: [i16; 12 * 64 * 7 * 2],
    /// [ply][from-to]
    low: [i16; LOW_PLIES * 4096],
    /// [pawn hash][piece-to]
    pawn: [i16; PAWN_HIST * 768],
    /// [previous move's class and piece-to (+1 empty row)][piece-to]
    cont: [i16; (CONT_NONE + 1) * 768],
    /// [table][side][hash]
    corr: [i16; CORR_TABLES * 2 * CORR_SIZE],
}

impl Histories {
    fn new() -> Box<Histories> {
        let layout = std::alloc::Layout::new::<Histories>();
        // SAFETY: all fields are numbers, for which zero bytes are valid, and
        // the memory is the global allocator's, with the type's own layout.
        unsafe {
            let p = zeroed(layout).cast::<Histories>();
            if p.is_null() {
                std::alloc::handle_alloc_error(layout);
            }
            Box::from_raw(p)
        }
    }
}

pub struct Worker {
    pub id: usize,
    pub sh: Arc<Shared>,
    hist: Box<Histories>,
    old: [Vec<i16>; 6],
    big: Vec<i16>,
    taught: Vec<u64>,
    rows_seen: Vec<u64>,
    level: i32,
    skip: usize,
    since: u64,
    last_seen: u64,
    stack: [Stack; MAX_PLY + SS + 4],
    nnue: Accumulators,
    pv: Vec<Move>,
    pv_len: [usize; PV_W + 1],
    /// Hashes of every position before the current one (game, then search path).
    pub keys: Vec<u64>,
    /// Entries of `keys` before this one lie behind a null move.
    null_floor: usize,
    root_nodes: Vec<u64>,
    pub nodes: u64,
    seldepth: usize,
    root_depth: i32,
    nmp_min_ply: usize,
    root_best: Move,
    /// The score and line of `root_best` when it was found, for reporting a
    /// best move that an unfinished iteration found.
    root_score: i32,
    root_pv: Vec<Move>,
    /// Root moves left out: those that `searchmoves` does not name, and those
    /// of the better lines while a further one is searched. The root is then
    /// searched as if they did not exist, and tells the hash table and the
    /// correction tables nothing.
    barred: Vec<Move>,
    /// The root move to try first while some are barred.
    first: Move,
    held: Option<Held>,
    /// The men on the board at the root, if chances are to be shown.
    wdl_men: Option<u32>,
    /// The root, if the lines reported need it to write a castling move.
    castling_root: Option<Position>,
    start: Instant,
    hard_ms: u64,
    node_limit: u64,
    stopped: bool,
    node_time: u64,
}

/// Chances to win, draw and lose, in thousandths, of the side to move with
/// this score and so many men on the board. For display only.
///
/// Two logistic curves, fitted to the scores and results of 531,880 positions
/// from 4,000 games between our own builds at 60+0.6 seconds: half of all
/// games are won at 78 centipawns with every man on the board, at 140 with
/// five left. (Of the latter there were few: small advantages with up to
/// seven men are drawn more often than this says.)
fn chances(score: i32, men: u32) -> [i32; 3] {
    if score.abs() >= MATE_IN_MAX {
        return if score > 0 { [1000, 0, 0] } else { [0, 0, 1000] };
    }
    let full = men as f64 / 32.0;
    let (half, width) = (152.0 - 74.3 * full, 25.5 - 3.4 * full);
    let above = |x: i32| (1000.0 / (1.0 + ((half - x as f64) / width).exp())).round() as i32;
    let (win, loss) = (above(score), above(-score));
    [win, 1000 - win - loss, loss]
}

/// Move a history entry towards `bonus`: steps shrink as it nears its limit.
#[inline(always)]
fn learn(entry: &mut i16, bonus: i32) {
    let b = bonus.clamp(-HIST_MAX, HIST_MAX);
    let v = *entry as i32;
    *entry = (v + b - v * b.abs() / HIST_MAX) as i16;
}

/// What a result of this depth teaches: linear, then slowly growing, and
/// never the opposite of what happened.
#[inline(always)]
fn lesson(depth: i32, mult: i32, sub: i32, max: i32) -> i32 {
    (mult * depth - sub).min(max).max(0) + (depth - 8).max(0) * learn_deep()
}

/// Butterfly history slot; `threats` are the squares the opponent attacks.
#[inline(always)]
fn main_index(stm: usize, threats: u64, mv: Move) -> usize {
    let t = ((threats >> mv.from()) & 1) as usize * 2 + ((threats >> mv.to()) & 1) as usize;
    (stm * 4 + t) * 4096 + mv.from_to()
}

/// A history value read without a bounds check: `main_index`, `capt_index`,
/// the continuation and pawn rows plus a piece-square index stay inside their
/// tables by construction, and these reads are on the move-ordering path.
#[inline(always)]
fn hist_entry(table: &[i16], i: usize) -> i32 {
    debug_assert!(i < table.len());
    unsafe { *table.get_unchecked(i) as i32 }
}

#[inline(always)]
fn victim(pos: &Position, mv: Move) -> usize {
    if mv.is_en_passant() {
        PAWN
    } else if mv.is_capture() {
        type_of(pos.piece_on(mv.to()))
    } else {
        6 // promotion without capture
    }
}

#[inline(always)]
fn capt_index(pos: &Position, threats: u64, mv: Move) -> usize {
    let attacked = (threats >> mv.to() & 1) as usize;
    ((pos.piece_on(mv.from()) * 64 + mv.to()) * 7 + victim(pos, mv)) * 2 + attacked
}

#[inline(always)]
fn cont_row(pos: &Position, mv: Move) -> usize {
    mv.is_noisy() as usize * 768 + pos.piece_on(mv.from()) * 64 + mv.to()
}

/// What the opponent attacks, by the price of the attacker: squares hit by
/// pawns, by pawns or minor pieces, by those or rooks, and by anything; our
/// pieces standing where something cheaper hits them; and, per piece type,
/// the squares from which it would give check.
struct Danger {
    by_any: u64,
    threatened: u64,
    /// Per piece type, the squares hit by something cheaper, where such a
    /// piece has something to lose (never for pawns and kings).
    /// (The maps have room for eight types, so that `score_quiets` can read
    /// each into two registers.)
    cheaper: [u64; 8],
    checks: [u64; 8],
    /// Per piece type, the squares from which it would attack a dearer piece
    /// and where nothing cheaper attacks it.
    attacks: [u64; 8],
}

impl Danger {
    fn new(pos: &Position) -> Danger {
        let us = pos.stm;
        let them = us ^ 1;
        let occ = pos.occ();
        let theirs = pos.colors[them];
        let pawns = pos.pieces[PAWN] & theirs;
        let by_pawn = if them == WHITE {
            ((pawns & !FILE_A) << 7) | ((pawns & !FILE_H) << 9)
        } else {
            ((pawns & !FILE_A) >> 9) | ((pawns & !FILE_H) >> 7)
        };
        let mut by_minor = by_pawn;
        let mut bb = pos.pieces[KNIGHT] & theirs;
        while bb != 0 {
            by_minor |= knight_attacks(pop_lsb(&mut bb));
        }
        bb = pos.pieces[BISHOP] & theirs;
        while bb != 0 {
            by_minor |= bishop_attacks(pop_lsb(&mut bb), occ);
        }
        // Where our pieces would attack a rook or a queen is where those
        // reach, in the attacking piece's way of moving.
        let mut attacks = [0; 8];
        let mut by_rook = by_minor;
        bb = pos.pieces[ROOK] & theirs;
        while bb != 0 {
            let sq = pop_lsb(&mut bb);
            by_rook |= rook_attacks(sq, occ);
            attacks[KNIGHT] |= knight_attacks(sq);
            attacks[BISHOP] |= bishop_attacks(sq, occ);
        }
        let mut by_any = by_rook | king_attacks(pos.king_sq(them));
        bb = pos.pieces[QUEEN] & theirs;
        while bb != 0 {
            let sq = pop_lsb(&mut bb);
            let (diagonal, straight) = (bishop_attacks(sq, occ), rook_attacks(sq, occ));
            by_any |= diagonal | straight;
            attacks[KNIGHT] |= knight_attacks(sq);
            attacks[BISHOP] |= diagonal;
            attacks[ROOK] |= straight;
        }
        let ours = pos.colors[us];
        let threatened = (pos.pieces[QUEEN] & by_rook
            | pos.pieces[ROOK] & by_minor
            | (pos.pieces[KNIGHT] | pos.pieces[BISHOP]) & by_pawn)
            & ours;
        let ksq = pos.king_sq(them);
        let (diagonal, straight) = (bishop_attacks(ksq, occ), rook_attacks(ksq, occ));
        let checks = [pawn_attacks(them, ksq), knight_attacks(ksq), diagonal, straight, diagonal | straight, 0, 0, 0];
        let dear = theirs & !(pos.pieces[PAWN] | pos.pieces[KING]);
        attacks[PAWN] = if us == WHITE {
            ((dear & !FILE_A) >> 9) | ((dear & !FILE_H) >> 7)
        } else {
            ((dear & !FILE_A) << 7) | ((dear & !FILE_H) << 9)
        };
        attacks[PAWN] &= !by_pawn;
        attacks[KNIGHT] &= !by_pawn;
        attacks[BISHOP] &= !by_pawn;
        attacks[ROOK] &= !by_minor;
        Danger { by_any, threatened, cheaper: [0, by_pawn, by_pawn, by_minor, by_rook, 0, 0, 0], checks, attacks }
    }

    // The three questions below are asked of every quiet move, and their
    // answers follow no pattern: no branches.

    /// A piece of type `pt` on `to` attacks a dearer one and nothing cheaper
    /// than itself attacks it there.
    #[inline(always)]
    fn attacks_dearer(&self, pt: usize, to: usize) -> bool {
        self.attacks[pt] >> to & 1 != 0
    }

    #[inline(always)]
    fn gives_check(&self, pt: usize, to: usize) -> bool {
        self.checks[pt] >> to & 1 != 0
    }

    /// Value at stake in a quiet move of a piece of type `pt`: won by taking
    /// an attacked piece out of reach of the cheaper attackers, lost, for a
    /// piece not under such attack, by walking into it.
    #[inline(always)]
    fn stake(&self, pt: usize, from: usize, to: usize) -> i32 {
        SEE_VALUE[pt] * ((self.threatened >> from & 1) as i32 - (self.cheaper[pt] >> to & 1) as i32)
    }
}

type Rows = [usize; 3];

/// Where to read the histories of the moves of one node.
struct Lookup {
    danger: Danger,
    /// Continuation rows of the moves one, two and four plies back.
    rows: Rows,
    pawns: usize,
    /// Row of the table for the first plies, if this node is among them.
    low: Option<usize>,
}

const ST_HASH: u8 = 0;
const ST_GEN_NOISY: u8 = 1;
const ST_GOOD_NOISY: u8 = 2;
const ST_KILLER: u8 = 3;
const ST_GEN_QUIET: u8 = 4;
const ST_QUIET: u8 = 5;
const ST_BAD_NOISY: u8 = 6;
const ST_DONE: u8 = 7;

/// The picker compares this many keys at a time.
const GROUP: usize = 8;

/// Hands out moves one at a time, most promising first, generating each
/// class only when it is reached: hash move, captures that keep material,
/// killer, quiet moves by history, losing captures.
struct Picker {
    list: MoveList,
    /// Ordering key of each generated move (`set_score`); slots are written
    /// before use.
    keys: [std::mem::MaybeUninit<i32>; MAX_MOVES + GROUP],
    cur: usize,
    end: usize,
    bad_end: usize,
    stage: u8,
    tt: Move,
    killer: Move,
    /// Only captures and promotions (unless in check).
    noisy_only: bool,
    skip_quiets: bool,
}

impl Picker {
    fn new(tt: Move, killer: Move, noisy_only: bool) -> Picker {
        Picker {
            list: MoveList::new(),
            keys: [std::mem::MaybeUninit::uninit(); MAX_MOVES + GROUP],
            cur: 0,
            end: 0,
            bad_end: 0,
            stage: ST_HASH,
            tt,
            killer,
            noisy_only,
            skip_quiets: false,
        }
    }

    /// Give move `i` its ordering score. The slot holds the score above the
    /// slot's own number, counted down, so that the largest slot value alone
    /// says which move is best, and of equal ones names the earliest.
    #[inline(always)]
    fn set_score(&mut self, i: usize, score: i32) {
        debug_assert!(i < self.list.len && score.abs() < 1 << 23);
        unsafe { self.keys.get_unchecked_mut(i).write(score << 8 | (MAX_MOVES - 1 - i) as i32) };
    }

    /// End the scored moves `cur..end` with a group of the lowest value, so
    /// that `pick_best` may read whole groups.
    #[inline(always)]
    fn seal(&mut self) {
        const { assert!(MAX_MOVES == 256) };
        unsafe { self.keys.as_mut_ptr().add(self.end).cast::<[i32; GROUP]>().write([i32::MIN; GROUP]) };
    }

    /// The largest key in `cur..end`. Requires `cur < end`.
    #[inline(always)]
    fn best_key(&self) -> i32 {
        #[cfg(target_feature = "avx2")]
        unsafe {
            use core::arch::x86_64::*;
            let load = |i: usize| _mm256_loadu_si256(self.keys.as_ptr().add(i).cast());
            let mut top = load(self.cur);
            let mut i = self.cur + GROUP;
            while i < self.end {
                top = _mm256_max_epi32(top, load(i));
                i += GROUP;
            }
            let top = _mm_max_epi32(_mm256_castsi256_si128(top), _mm256_extracti128_si256::<1>(top));
            let top = _mm_max_epi32(top, _mm_shuffle_epi32::<0b01_00_11_10>(top));
            let top = _mm_max_epi32(top, _mm_shuffle_epi32::<0b10_11_00_01>(top));
            _mm_cvtsi128_si32(top)
        }
        #[cfg(not(target_feature = "avx2"))]
        {
            let keys = unsafe { self.keys.get_unchecked(self.cur..self.end).assume_init_ref() };
            keys.iter().fold(i32::MIN, |a, &b| a.max(b))
        }
    }

    /// Move the highest-scored remaining move to the front and return it
    /// with its score. Requires `cur < end`.
    #[inline(always)]
    fn pick_best(&mut self) -> (Move, i32) {
        let key = self.best_key();
        let best = MAX_MOVES - 1 - (key & 255) as usize;
        debug_assert!(self.cur <= best && best < self.end);
        self.list.swap(self.cur, best);
        unsafe {
            // The move at `cur` goes to `best`; the best one's key is spent.
            let moved = self.keys.get_unchecked(self.cur).assume_init();
            self.keys.get_unchecked_mut(best).write(moved & !255 | (MAX_MOVES - 1 - best) as i32);
        }
        self.cur += 1;
        (self.list.get(self.cur - 1), key >> 8)
    }

    /// The move that comes after the one just handed out, if it is known.
    #[inline(always)]
    fn upcoming(&self) -> Option<Move> {
        let ordered = matches!(self.stage, ST_GOOD_NOISY | ST_QUIET) && self.cur < self.end;
        ordered.then(|| self.list.get(MAX_MOVES - 1 - (self.best_key() & 255) as usize))
    }

    /// Order the quiet moves from `start` on by what the histories say of
    /// them and what they risk or threaten.
    #[inline(always)]
    fn score_quiets(&mut self, pos: &Position, w: &Worker, at: &Lookup, start: usize) {
        #[cfg(target_feature = "avx2")]
        if at.low.is_none() {
            return unsafe { self.score_quiets_avx2(pos, w, at, start) };
        }
        self.score_quiets_plain(pos, w, at, start);
    }

    /// The rule. `score_quiets_avx2` must be changed with it (a test holds
    /// them together).
    #[inline(always)]
    fn score_quiets_plain(&mut self, pos: &Position, w: &Worker, at: &Lookup, start: usize) {
        for i in start..self.list.len {
            let m = self.list.get(i);
            let (from, to) = (m.from(), m.to());
            let piece = pos.piece_on(from);
            let pt = type_of(piece);
            let mut s = w.quiet_history(pos, m, at)
                + at.danger.stake(pt, from, to) * order_threat() / 32;
            s += order_check() * at.danger.gives_check(pt, to) as i32;
            s += order_attack() * at.danger.attacks_dearer(pt, to) as i32;
            if let Some(low) = at.low {
                s += hist_entry(&w.hist.low, low + m.from_to()) * hist_w_low() / 128;
            }
            self.set_score(i, s);
        }
    }

    /// `score_quiets` away from the root: the table entries of every move
    /// first, one by one (a gather is slow on many processors), then the sums
    /// for eight moves at a time.
    #[cfg(target_feature = "avx2")]
    #[inline(always)]
    unsafe fn score_quiets_avx2(&mut self, pos: &Position, w: &Worker, at: &Lookup, start: usize) {
        use core::arch::x86_64::*;
        use std::mem::MaybeUninit;
        const N: usize = MAX_MOVES + GROUP;
        const { assert!(GROUP == 8) };
        /// Type of each piece code, by byte; the last entry is never asked for.
        const TYPES: [i8; 16] = [0, 1, 2, 3, 4, 5, 0, 1, 2, 3, 4, 5, 0, 0, 0, 0];
        let len = self.list.len;
        // Main, pawn, and the three continuation histories; piece codes.
        let mut hist = [const { MaybeUninit::<[i16; N]>::uninit() }; 5];
        let hist = hist.each_mut().map(|h| h.as_mut_ptr().cast::<i16>());
        let mut pieces = MaybeUninit::<[u8; N]>::uninit();
        let pieces = pieces.as_mut_ptr().cast::<u8>();
        unsafe {
            for i in start..len {
                let m = self.list.get(i);
                let piece = pos.piece_on(m.from());
                let pt = piece * 64 + m.to();
                pieces.add(i).write(piece as u8);
                hist[0].add(i).write(hist_entry(&w.hist.main, main_index(pos.stm, at.danger.by_any, m)) as i16);
                hist[1].add(i).write(hist_entry(&w.hist.pawn, at.pawns + pt) as i16);
                hist[2].add(i).write(hist_entry(&w.hist.cont, at.rows[0] + pt) as i16);
                hist[3].add(i).write(hist_entry(&w.hist.cont, at.rows[1] + pt) as i16);
                hist[4].add(i).write(hist_entry(&w.hist.cont, at.rows[2] + pt) as i16);
            }
            // What the last group reads past the last move.
            pieces.add(len).cast::<[u8; GROUP]>().write([0; GROUP]);
            for h in hist {
                h.add(len).cast::<[i16; GROUP]>().write([0; GROUP]);
            }
            let moves = self.list.padded();

            let set = |x: i32| _mm256_set1_epi32(x);
            let (one, zero) = (set(1), _mm256_setzero_si256());
            let types = _mm256_broadcastsi128_si256(_mm_loadu_si128(TYPES.as_ptr().cast()));
            // As in the plain version: value * order_threat() / 32, rounded
            // towards zero, so that the sign can be put on afterwards.
            let mut values = [0i32; 8];
            for pt in 0..6 {
                values[pt] = SEE_VALUE[pt] * order_threat() / 32;
            }
            let values = _mm256_loadu_si256(values.as_ptr().cast());
            let threatened = _mm256_set1_epi64x(at.danger.threatened as i64);
            let halves = |map: &[u64; 8]| {
                let p = map.as_ptr().cast::<__m256i>();
                (_mm256_loadu_si256(p), _mm256_loadu_si256(p.add(1)))
            };
            let (cheaper, checks, attacks) =
                (halves(&at.danger.cheaper), halves(&at.danger.checks), halves(&at.danger.attacks));
            // Weights in pairs, for a multiply-add of 16-bit halves.
            let pair = |a: i32, b: i32| set(a | b << 16);
            let weights =
                [pair(hist_w_main(), hist_w_pawn()), pair(hist_w_one(), hist_w_two()), pair(hist_w_four(), 0)];
            let entries = |h: *mut i16, i: usize| _mm256_cvtepu16_epi32(_mm_loadu_si128(h.add(i).cast()));

            let mut number = _mm256_sub_epi32(set((MAX_MOVES - 1 - start) as i32), _mm256_setr_epi32(0, 1, 2, 3, 4, 5, 6, 7));
            let mut i = start;
            while i < len {
                let two = |a: usize, b: usize, w: __m256i| {
                    let both = _mm256_or_si256(entries(hist[a], i), _mm256_slli_epi32::<16>(entries(hist[b], i)));
                    _mm256_madd_epi16(both, w)
                };
                let sum = _mm256_add_epi32(two(0, 1, weights[0]), two(2, 3, weights[1]));
                let sum = _mm256_add_epi32(sum, _mm256_madd_epi16(entries(hist[4], i), weights[2]));
                // / 128, rounded towards zero.
                let below = _mm256_srli_epi32::<25>(_mm256_srai_epi32::<31>(sum));
                let mut s = _mm256_srai_epi32::<7>(_mm256_add_epi32(sum, below));

                let m = _mm256_cvtepu16_epi32(_mm_loadu_si128(moves.add(i).cast()));
                let from = _mm256_and_si256(m, set(63));
                let to = _mm256_and_si256(_mm256_srli_epi32::<6>(m), set(63));
                let piece = _mm256_cvtepu8_epi32(_mm_loadl_epi64(pieces.add(i).cast()));
                let kind = _mm256_shuffle_epi8(types, _mm256_or_si256(piece, set(0x8080_8000u32 as i32)));
                // Bit `to` of a map's entry for `kind`: of its twelve 32-bit
                // halves the right one, then the bit.
                let half = _mm256_add_epi32(_mm256_add_epi32(kind, kind), _mm256_srli_epi32::<5>(to));
                let upper = _mm256_castsi256_ps(_mm256_cmpgt_epi32(half, set(7)));
                let at_to = _mm256_and_si256(to, set(31));
                let look = |(low, high): (__m256i, __m256i)| {
                    let low = _mm256_castsi256_ps(_mm256_permutevar8x32_epi32(low, half));
                    let high = _mm256_castsi256_ps(_mm256_permutevar8x32_epi32(high, half));
                    let word = _mm256_castps_si256(_mm256_blendv_ps(low, high, upper));
                    _mm256_and_si256(_mm256_srlv_epi32(word, at_to), one)
                };
                let word = _mm256_permutevar8x32_epi32(threatened, _mm256_srli_epi32::<5>(from));
                let leaves = _mm256_and_si256(_mm256_srlv_epi32(word, _mm256_and_si256(from, set(31))), one);
                let stake = _mm256_sign_epi32(_mm256_permutevar8x32_epi32(values, kind), _mm256_sub_epi32(leaves, look(cheaper)));
                s = _mm256_add_epi32(s, stake);
                s = _mm256_add_epi32(s, _mm256_and_si256(_mm256_sub_epi32(zero, look(checks)), set(order_check())));
                s = _mm256_add_epi32(s, _mm256_and_si256(_mm256_sub_epi32(zero, look(attacks)), set(order_attack())));

                // The key, as `set_score` writes it.
                let key = _mm256_or_si256(_mm256_slli_epi32::<8>(s), number);
                _mm256_storeu_si256(self.keys.as_mut_ptr().add(i).cast(), key);
                number = _mm256_sub_epi32(number, set(8));
                i += GROUP;
            }
        }
    }

    // Generating and scoring stand apart from `next`, which is called for every
    // move and would save their registers and make room for their buffers.

    #[inline(never)]
    fn generate_noisy(&mut self, pos: &Position, w: &Worker, at: Option<&Lookup>) {
        pos.gen_moves(&mut self.list, true, false);
        for i in 0..self.list.len {
            let m = self.list.get(i);
            // Quiescence does not work out what is attacked: it takes the
            // mean of both answers.
            let history = match at {
                Some(at) => hist_entry(&w.hist.capt, capt_index(pos, at.danger.by_any, m)),
                None => {
                    let i = capt_index(pos, 0, m);
                    (hist_entry(&w.hist.capt, i) + hist_entry(&w.hist.capt, i + 1)) / 2
                }
            };
            let mut s = SEE_VALUE[victim(pos, m)] * order_victim() / 16 + history;
            if m.is_promo() {
                s += if m.promo_type() == QUEEN { 16000 } else { -30000 };
            }
            self.set_score(i, s);
        }
        self.cur = 0;
        self.end = self.list.len;
        self.seal();
    }

    #[inline(never)]
    fn generate_quiets(&mut self, pos: &Position, w: &Worker, at: Option<&Lookup>) {
        let start = self.list.len;
        if let (false, Some(at)) = (self.skip_quiets, at) {
            pos.gen_moves(&mut self.list, false, true);
            self.score_quiets(pos, w, at, start);
        }
        self.cur = start;
        self.end = self.list.len;
        self.seal();
    }

    fn next(&mut self, pos: &Position, w: &Worker, at: Option<&Lookup>) -> Option<Move> {
        loop {
            match self.stage {
                ST_HASH => {
                    self.stage = ST_GEN_NOISY;
                    if pos.is_pseudo_legal(self.tt) {
                        return Some(self.tt);
                    }
                    self.tt = Move::NONE;
                }
                ST_GEN_NOISY => {
                    self.generate_noisy(pos, w, at);
                    self.stage = ST_GOOD_NOISY;
                }
                ST_GOOD_NOISY => {
                    if self.cur == self.end {
                        self.stage = if self.noisy_only && !pos.in_check() { ST_DONE } else { ST_KILLER };
                        continue;
                    }
                    let (m, score) = self.pick_best();
                    if m == self.tt {
                        continue;
                    }
                    // Likely to be searched: ask for its hash entry.
                    w.sh.tt.prefetch(pos.table_key_after(m));
                    // Captures that lose material wait until after the quiets.
                    if !pos.see_ge(m, -score * order_good() / 1024) {
                        self.list.set(self.bad_end, m);
                        self.bad_end += 1;
                        continue;
                    }
                    return Some(m);
                }
                ST_KILLER => {
                    self.stage = ST_GEN_QUIET;
                    if !self.skip_quiets
                        && self.killer != self.tt
                        && !self.killer.is_noisy()
                        && pos.is_pseudo_legal(self.killer)
                    {
                        return Some(self.killer);
                    }
                    self.killer = Move::NONE;
                }
                ST_GEN_QUIET => {
                    self.generate_quiets(pos, w, at);
                    self.stage = ST_QUIET;
                }
                ST_QUIET => {
                    if self.skip_quiets || self.cur == self.end {
                        self.stage = ST_BAD_NOISY;
                        self.cur = 0;
                        continue;
                    }
                    let (m, _) = self.pick_best();
                    if m == self.tt || m == self.killer {
                        continue;
                    }
                    return Some(m);
                }
                ST_BAD_NOISY => {
                    if self.cur == self.bad_end {
                        self.stage = ST_DONE;
                        continue;
                    }
                    self.cur += 1;
                    return Some(self.list.get(self.cur - 1));
                }
                _ => return None,
            }
        }
    }
}

impl Worker {
    pub fn new(id: usize, sh: Arc<Shared>) -> Worker {
        Worker {
            id,
            sh,
            hist: Histories::new(),
            old: Default::default(),
            big: vec![0; CORR_TABLES * 2 << BIG_BITS],
            taught: vec![0; CORR_TABLES * 2 * CORR_SIZE],
            rows_seen: vec![0; PAWN_HIST],
            level: 0,
            skip: 0,
            since: 0,
            last_seen: 0,
            stack: [EMPTY_STACK; MAX_PLY + SS + 4],
            nnue: Accumulators::new(),
            pv: vec![Move::NONE; PV_W * PV_W],
            pv_len: [0; PV_W + 1],
            keys: Vec::with_capacity(1024),
            null_floor: 0,
            root_nodes: vec![0; 4096],
            nodes: 0,
            seldepth: 0,
            root_depth: 0,
            nmp_min_ply: 0,
            root_best: Move::NONE,
            root_score: 0,
            root_pv: Vec::with_capacity(PV_W),
            barred: Vec::new(),
            first: Move::NONE,
            held: None,
            wdl_men: None,
            castling_root: None,
            start: Instant::now(),
            hard_ms: u64::MAX,
            node_limit: u64::MAX,
            stopped: false,
            node_time: 0,
        }
    }

    /// Forget everything learned (new game).
    pub fn clear(&mut self) {
        self.hist.main.fill(0);
        self.hist.pawn.fill(0);
        self.hist.capt.fill(0);
        self.hist.cont.fill(0);
        self.hist.corr.fill(0);
        self.old = Default::default();
        self.big.fill(0);
        self.taught.fill(0);
        self.rows_seen.fill(0);
        self.level = 0;
    }

    pub fn forget_network(&mut self) {
        self.nnue.forget_network();
    }

    /// Static evaluation of `pos` (the position at `ply`) for the side to
    /// move: the neural network if one is loaded, otherwise the hand-written
    /// evaluation; a lone king that can be mated has a rule of its own.
    #[inline(always)]
    fn evaluate(&mut self, pos: &Position, ply: usize) -> i32 {
        if let Some(value) = eval::mating_a_lone_king(pos) {
            return value;
        }
        match nnue::network() {
            Some(net) => {
                let value = self.nnue.evaluate(net, pos, ply);
                #[cfg(test)]
                assert_eq!(value, nnue::evaluate_fresh(net, pos), "an accumulator at ply {ply} is not that of {}", pos.fen());
                value
            }
            None => eval::evaluate(pos),
        }
    }

    #[inline(always)]
    fn lookup(&self, pos: &Position, ply: usize) -> Lookup {
        Lookup {
            danger: Danger::new(pos),
            rows: self.cont_rows(ply),
            pawns: (pos.pawn_hash as usize % PAWN_HIST) * 768,
            low: (ply < LOW_PLIES).then_some(ply * 4096),
        }
    }

    #[inline(always)]
    fn cont_rows(&self, ply: usize) -> Rows {
        let s = ply + SS;
        [1, 2, 4].map(|back| self.stack[s - back].cont * 768)
    }

    /// What all tables together say of a quiet move.
    #[inline(always)]
    fn quiet_history(&self, pos: &Position, mv: Move, at: &Lookup) -> i32 {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        (hist_entry(&self.hist.main, main_index(pos.stm, at.danger.by_any, mv)) * hist_w_main()
            + hist_entry(&self.hist.pawn, at.pawns + pt) * hist_w_pawn()
            + hist_entry(&self.hist.cont, at.rows[0] + pt) * hist_w_one()
            + hist_entry(&self.hist.cont, at.rows[1] + pt) * hist_w_two()
            + hist_entry(&self.hist.cont, at.rows[2] + pt) * hist_w_four())
            / 128
    }

    /// Continuation histories remember longer than the from-to table: they
    /// take only a share of each lesson.
    fn learn_cont(&mut self, pt: usize, rows: &Rows, bonus: i32) {
        let bonus = bonus * cont_rate() / 128;
        for &row in rows {
            if row != CONT_NONE * 768 {
                learn(&mut self.hist.cont[row + pt], bonus);
            }
        }
    }

    fn learn_quiet(&mut self, pos: &Position, mv: Move, at: &Lookup, bonus: i32) {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        learn(&mut self.hist.main[main_index(pos.stm, at.danger.by_any, mv)], bonus);
        learn(&mut self.hist.pawn[at.pawns + pt], bonus * pawn_rate() / 128);
        if let Some(low) = at.low {
            learn(&mut self.hist.low[low + mv.from_to()], bonus);
        }
        self.learn_cont(pt, &at.rows, bonus);
    }

    /// Slots of the correction tables for `pos`, the position at `ply`.
    #[inline(always)]
    fn corr_slots(&self, pos: &Position, ply: usize) -> [usize; CORR_TABLES] {
        let last = self.stack[ply + SS - 1].cont * (CONT_NONE + 1);
        let pair = |n: usize| {
            let moves = (last + self.stack[ply + SS - n].cont) as u64;
            (moves.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - drift::way().corr)) as usize
        };
        let slot = |table: usize, key: usize| (table * 2 + pos.stm) * CORR_SIZE + (key & ((1 << drift::way().corr) - 1));
        [
            slot(0, pos.pawn_hash as usize),
            slot(1, pos.nonpawn_hash[WHITE] as usize),
            slot(2, pos.nonpawn_hash[BLACK] as usize),
            slot(3, pos.minor_hash as usize),
            slot(4, pair(2)),
            slot(5, pair(4)),
        ]
    }

    /// The whole keys behind the slots (counting only).
    fn corr_keys(&self, pos: &Position, ply: usize) -> [u64; CORR_TABLES] {
        let last = self.stack[ply + SS - 1].cont * (CONT_NONE + 1);
        let pair = |n: usize| ((last + self.stack[ply + SS - n].cont) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        [pos.pawn_hash, pos.nonpawn_hash[WHITE], pos.nonpawn_hash[BLACK], pos.minor_hash, pair(2), pair(4)]
    }

    fn big_slots(&self, pos: &Position, ply: usize) -> [usize; CORR_TABLES] {
        let k = self.corr_keys(pos, ply);
        std::array::from_fn(|t| (t * 2 + pos.stm) << BIG_BITS | (if t < 4 { k[t] } else { k[t] >> 40 }) as usize & ((1 << BIG_BITS) - 1))
    }

    fn big_correction(&self, pos: &Position, ply: usize) -> i32 {
        let [p, w, b, m, l, f] = self.big_slots(pos, ply).map(|i| self.big[i] as i32);
        (p * corr_pawn() + (w + b) * corr_nonpawn() + m * corr_minor() + l * corr_moves() + f * corr_moves4()) / 256 / CORR_GRAIN
    }

    /// The state of the tables: entries used, their mean, the shares near the limits, and of
    /// those that stood near a limit at the last look how many have not moved, how many left it.
    pub fn scan(&mut self) {
        let h = &self.hist;
        let tables: [(&str, &[i16], i32); 6] = [
            ("main", &h.main, HIST_MAX),
            ("capt", &h.capt, HIST_MAX),
            ("pawn", &h.pawn, HIST_MAX),
            ("cont", &h.cont, HIST_MAX),
            ("corr", &h.corr, corr_limit() * CORR_GRAIN),
            ("low", &h.low, HIST_MAX),
        ];
        for (t, (name, table, max)) in tables.into_iter().enumerate() {
            let high = max * 8 / 10;
            let (mut used, mut sum, mut size, mut top, mut floor) = (0u64, 0i64, 0i64, 0u64, 0u64);
            let (mut was_floor, mut still, mut left) = (0u64, 0u64, 0u64);
            let old = &self.old[t];
            for (i, &e) in table.iter().enumerate() {
                let v = e as i32;
                if v != 0 {
                    used += 1;
                    sum += v as i64;
                    size += v.abs() as i64;
                    top += (v >= high) as u64;
                    floor += (v <= -high) as u64;
                }
                if old.len() == table.len() && old[i] as i32 <= -high {
                    was_floor += 1;
                    still += (old[i] == e) as u64;
                    left += (v > -high) as u64;
                }
            }
            println!("T {} {} {name} {used} {} {} {} {top} {floor} {was_floor} {still} {left}", drift::now(), self.nodes, table.len(), sum / used.max(1) as i64, size / used.max(1) as i64);
            self.old[t] = table.to_vec();
        }
    }

    /// Ask for the correction-history entries `correction` will read at `pos`.
    #[inline(always)]
    fn prefetch_corr(&self, pos: &Position, ply: usize) {
        #[cfg(target_arch = "x86_64")]
        for slot in self.corr_slots(pos, ply) {
            use core::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
            unsafe { _mm_prefetch::<_MM_HINT_T0>(self.hist.corr.as_ptr().wrapping_add(slot).cast()) };
        }
        #[cfg(not(target_arch = "x86_64"))]
        let _ = (pos, ply);
    }

    /// How far the static evaluation has lately been wrong in positions that
    /// share this one's structure, pieces or last moves, in centipawns. Its
    /// size also says how little the evaluation is to be trusted here.
    #[inline(always)]
    fn correction(&self, pos: &Position, ply: usize) -> i32 {
        let [p, w, b, m, l, f] = self.corr_slots(pos, ply).map(|i| hist_entry(&self.hist.corr, i));
        (p * corr_pawn() + (w + b) * corr_nonpawn() + m * corr_minor() + l * corr_moves() + f * corr_moves4()) / 256 / CORR_GRAIN
    }

    /// Static evaluation as the search uses it: faded as the fifty-move
    /// counter runs up, and corrected.
    #[inline(always)]
    fn adjusted(&self, pos: &Position, raw: i32, correction: i32) -> i32 {
        let faded = raw - raw * (pos.halfmove as i32).min(100) / 100 * fade() / 2048;
        (faded + correction).clamp(-MATE_IN_MAX + 1, MATE_IN_MAX - 1)
    }

    /// Teach every table a share of what was left of the error, `diff`, that
    /// grows with the depth of the result.
    fn learn_correction(&mut self, pos: &Position, ply: usize, diff: i32, depth: i32) {
        // Add up what is left of the error until it is gone. An entry only
        // leaks with the size of the step, the more the nearer it is to its
        // limit, so what was learned stays while nothing speaks against it.
        let share = ((depth + 1) * corr_sum_gain() / 16).min(corr_sum_rate());
        let step = diff.clamp(-128, 128) * CORR_GRAIN * share / 256;
        let limit = corr_limit() * CORR_GRAIN;
        for slot in self.corr_slots(pos, ply) {
            let e = &mut self.hist.corr[slot];
            *e = (*e as i32 + step - *e as i32 * step.abs() / limit).clamp(-limit, limit) as i16;
        }
    }

    fn check_stop(&mut self) {
        let every = drift::way().every;
        if every > 0 {
            self.since += self.nodes.saturating_sub(self.last_seen);
            self.last_seen = self.nodes;
            if self.since >= every {
                self.since = 0;
                let keep = drift::way().keep;
                let h = &mut *self.hist;
                for t in [&mut h.main[..], &mut h.pawn[..], &mut h.cont[..], &mut h.capt[..]] {
                    for e in t {
                        *e = (*e as i32 * keep / 128) as i16;
                    }
                }
            }
        }
        if drift::passed(self.nodes) {
            self.scan();
            drift::next();
        }
        self.sh.nodes[self.id].store(self.nodes, Relaxed);
        if self.held.is_some() {
            self.start_clock_on_hit();
        }
        if self.sh.stop.load(Relaxed) {
            if smp_late() != 0 && self.id == 1 {
                std::thread::sleep(std::time::Duration::from_millis(smp_late() as u64));
            }
            self.stopped = true;
        } else if self.id == 0
            && (self.nodes >= self.node_limit
                || self.node_limit != u64::MAX && self.sh.total_nodes() >= self.node_limit
                || (self.hard_ms != u64::MAX && self.spent_ms() >= self.hard_ms))
        {
            self.sh.stop.store(true, Relaxed);
            self.stopped = true;
        }
    }

    /// Pondering, the limits wait in `held`: nothing ends the search yet.
    fn hold_clock(&mut self) {
        self.held = Some(Held { hard_ms: self.hard_ms, node_limit: self.node_limit, ready: false });
        (self.hard_ms, self.node_limit) = (u64::MAX, u64::MAX);
    }

    /// The expected move has come: the hard limit runs from that moment. If
    /// the search has already had what it would have taken on the clock, the
    /// answer is given at once.
    #[cold]
    fn start_clock_on_hit(&mut self) {
        let Some(hit) = *self.sh.hit.lock().unwrap() else { return };
        let Some(held) = self.held.take() else { return };
        let pondered = hit.saturating_duration_since(self.start).as_millis() as u64;
        self.hard_ms = held.hard_ms.saturating_add(pondered);
        self.node_limit = held.node_limit;
        if held.ready {
            self.sh.stop.store(true, Relaxed);
        }
    }

    /// Whether an iteration that ends now is to be the last: `target`
    /// milliseconds, those of pondering among them, are used up. A search that
    /// still ponders goes on, and remembers the answer.
    fn time_is_up(&mut self, target: f64) -> bool {
        let up = self.spent_ms() as f64 >= target;
        match &mut self.held {
            Some(held) => {
                held.ready = up;
                false
            }
            None => up,
        }
    }

    /// The reply to `best` to expect: from its line, or else the hash table's.
    fn reply(&self, pos: &Position, best: Move, line: &[Move]) -> Move {
        if best.is_none() {
            return Move::NONE;
        }
        let mut next = *pos;
        next.make(best);
        let known = match line {
            [first, reply, ..] if *first == best => *reply,
            _ => self.probe(&next, 1).map_or(Move::NONE, |e| e.mv),
        };
        if next.legal_moves().as_slice().contains(&known) { known } else { Move::NONE }
    }

    /// Milliseconds this search has used: by the wall clock, or under a node
    /// clock the nodes of all threads divided by the rate.
    fn spent_ms(&self) -> u64 {
        if self.node_time == 0 {
            return self.start.elapsed().as_millis() as u64;
        }
        self.sh.nodes[self.id].store(self.nodes, Relaxed);
        self.sh.total_nodes() / self.node_time
    }

    /// Fifty-move rule, bare material, or a repeated position. A repetition
    /// inside the search tree counts at once; one from the game history must
    /// have occurred twice. Positions from before a null move do not count.
    fn is_draw(&self, pos: &Position, ply: usize) -> bool {
        if pos.halfmove >= 100 {
            // Checkmate delivered by the hundredth half-move still counts.
            return !pos.in_check() || pos.legal_moves().len != 0;
        }
        if pos.is_insufficient_material() {
            return true;
        }
        let n = self.keys.len();
        let limit = (pos.halfmove as usize).min(n - self.null_floor);
        let mut seen = 0;
        let mut d = 4;
        while d <= limit {
            if self.keys[n - d] == pos.hash {
                seen += 1;
                if d <= ply || seen == 2 {
                    return true;
                }
            }
            d += 2;
        }
        false
    }

    /// The side to move can return to a position that would score as a
    /// repetition, not looking back past a null move.
    #[inline(always)]
    fn can_repeat(&self, pos: &Position, ply: usize) -> bool {
        pos.halfmove >= 3 && pos.upcoming_repetition(&self.keys[self.null_floor..], ply)
    }

    fn update_pv(&mut self, ply: usize, mv: Move) {
        let child = self.pv_len[ply + 1];
        self.pv[ply * PV_W] = mv;
        let (head, tail) = self.pv.split_at_mut((ply + 1) * PV_W);
        head[ply * PV_W + 1..ply * PV_W + 1 + child].copy_from_slice(&tail[..child]);
        self.pv_len[ply] = child + 1;
    }


    /// What the hash table holds on `pos`, the position at `ply`. Its key
    /// tells the fifty-move counter only to ten, so a mate found with a lower
    /// count may come too late for this one: then its score says nothing.
    #[inline(always)]
    fn probe(&self, pos: &Position, ply: usize) -> Option<TTEntry> {
        let mut entry = self.sh.tt.probe(pos.table_key(), ply)?;
        if entry.score.abs() >= MATE_IN_MAX && MATE - entry.score.abs() - ply as i32 + pos.halfmove as i32 > 100 {
            entry.bound = BOUND_NONE;
        }
        Some(entry)
    }

    /// Static evaluation of `next`, reached by the move just played at `ply`
    /// and not in check, for the side that moved, with what the hash table
    /// holds on it. The raw evaluation stays in the table for the search of
    /// that position to find.
    #[inline(always)]
    fn evaluate_after(&mut self, next: &Position, ply: usize) -> (i32, Option<TTEntry>) {
        let entry = self.probe(next, ply + 1);
        let raw = match entry {
            Some(e) if e.eval != NO_SCORE => e.eval,
            _ => {
                let raw = self.evaluate(next, ply + 1);
                self.sh.tt.store(next.table_key(), Move::NONE, NO_SCORE, raw, 0, BOUND_NONE, false, ply + 1);
                raw
            }
        };
        (-self.adjusted(next, raw, self.correction(next, ply + 1)), entry)
    }

    /// Make `mv` at `ply`: the position after it, with the network, the stack
    /// and the caches told about the move.
    #[inline(always)]
    fn play(&mut self, pos: &Position, mv: Move, ply: usize) -> Position {
        let mut next = *pos;
        next.make(mv);
        self.sh.tt.prefetch(next.table_key());
        self.nnue.push(ply + 1, pos, mv);
        self.stack[ply + SS].mv = mv;
        self.stack[ply + SS].cont = cont_row(pos, mv);
        self.prefetch_corr(&next, ply + 1);
        next
    }

    fn qsearch(&mut self, pos: &Position, mut alpha: i32, beta: i32, ply: usize) -> i32 {
        self.pv_len[ply] = 0;
        self.nodes += 1;
        if self.nodes & 1023 == 0 || self.nodes >= self.node_limit {
            self.check_stop();
        }
        if self.stopped {
            return 0;
        }
        self.seldepth = self.seldepth.max(ply);
        if self.is_draw(pos, ply) {
            return 0;
        }
        if ply >= MAX_PLY - 1 {
            return if pos.in_check() { 0 } else { self.evaluate(pos, ply) };
        }
        let pv_node = beta - alpha > 1;
        let in_check = pos.in_check();
        // Where a repetition is at hand, no score below the draw is true.
        let mut least = -INF;
        if alpha < 0 && self.can_repeat(pos, ply) {
            alpha = 0;
            if alpha >= beta {
                return alpha;
            }
            least = 0;
        }

        let entry = self.probe(pos, ply);
        drift::add(0, K::q_n, 1);
        drift::add(0, K::q_marked, !pv_node && entry.is_some_and(|e| e.pv));
        let mut tt_move = Move::NONE;
        let mut former_pv = pv_node;
        if let Some(e) = entry {
            tt_move = e.mv;
            former_pv |= e.pv;
            if !pv_node && pos.halfmove < 90 && e.settles(alpha, beta) {
                return e.score;
            }
        }

        let (raw_eval, static_eval);
        let mut best;
        if in_check {
            raw_eval = NO_SCORE;
            static_eval = NO_SCORE;
            best = -INF;
        } else {
            raw_eval = match entry {
                Some(e) if e.eval != NO_SCORE => e.eval,
                _ => self.evaluate(pos, ply),
            };
            static_eval = self.adjusted(pos, raw_eval, self.correction(pos, ply));
            best = entry.map_or(static_eval, |e| e.sharpen(static_eval));
            if best >= beta {
                if best.abs() < MATE_IN_MAX {
                    best = beta + (best - beta) * qs_keep() / 100;
                }
                if entry.is_none_or(|e| e.bound == BOUND_NONE) {
                    self.sh.tt.store(pos.table_key(), Move::NONE, best, raw_eval, 0, BOUND_LOWER, former_pv, ply);
                }
                return best;
            }
            alpha = alpha.max(best);
        }

        if !in_check && !tt_move.is_noisy() {
            tt_move = Move::NONE;
        }
        let at = in_check.then(|| self.lookup(pos, ply));
        let previous = self.stack[ply + SS - 1].mv;
        let mut picker = Picker::new(tt_move, Move::NONE, true);
        let mut best_move = Move::NONE;
        let mut tried = 0;
        let futility = static_eval + qs_fut();
        self.keys.push(pos.hash);
        while let Some(mv) = picker.next(pos, self, at.as_ref()) {
            if !pos.is_legal(mv) {
                continue;
            }
            if best > -MATE_IN_MAX {
                if in_check {
                    // One sound evasion found: quiet alternatives rarely matter.
                    if !mv.is_noisy() && tried >= 2 {
                        break;
                    }
                } else {
                    // The capture cannot lift us to alpha even if it is free.
                    let recapture = previous.is_noisy() && mv.to() == previous.to();
                    if !mv.is_promo() && !(recapture && f_qs_recapture() != 0) {
                        let gain = futility + SEE_VALUE[victim(pos, mv)] * qs_victim() / 100;
                        if gain <= alpha {
                            best = best.max(gain);
                            continue;
                        }
                    }
                    if tried >= qs_moves() && !pv_node && mv.to() != previous.to() && !mv.is_promo() {
                        continue;
                    }
                    if !pos.see_ge(mv, qs_see()) {
                        continue;
                    }
                }
            }
            let next = self.play(pos, mv, ply);
            tried += 1;
            let score = -self.qsearch(&next, -beta, -alpha, ply + 1);
            if self.stopped {
                self.keys.pop();
                return 0;
            }
            if score > best {
                best = score;
                if score > alpha {
                    best_move = mv;
                    alpha = score;
                    if pv_node {
                        self.update_pv(ply, mv);
                    }
                    if score >= beta {
                        break;
                    }
                }
            }
        }
        self.keys.pop();

        if in_check && tried == 0 {
            return -MATE + ply as i32;
        }
        if best >= beta && best.abs() < MATE_IN_MAX && beta.abs() < MATE_IN_MAX {
            best = beta + (best - beta) * qs_keep() / 100;
        }
        let bound = if best >= beta { BOUND_LOWER } else { BOUND_UPPER };
        self.sh.tt.store(pos.table_key(), best_move, best, raw_eval, 0, bound, former_pv, ply);
        best.max(least)
    }

    /// The hash move against all others: they are searched alone to half the
    /// depth, asked only whether one of them comes within a margin of the
    /// hash score. The answer is how far the best of them fell short (above
    /// zero: the hash move stands alone) and the score they reached. The
    /// node's own counters are left as they were.
    fn singular(&mut self, pos: &Position, e: &TTEntry, depth: i32, ply: usize, cut_node: bool, pv_node: bool) -> (i32, i32) {
        let s = ply + SS;
        let former = self.stack[s].former_pv && !pv_node;
        let bar = e.score - depth * (se_margin() + se_former() * former as i32) / 16;
        let kept = (self.stack[s], self.stack[s + 1]);
        self.stack[s].excluded = e.mv;
        // At depth 0 quiescence would answer, which knows no excluded move.
        let look = ((depth - 1) * se_share() / 100).max(1);
        let score = self.search(pos, bar - 1, bar, look, ply, cut_node);
        (self.stack[s], self.stack[s + 1]) = kept;
        (bar - score, score)
    }

    /// In a copy of the process: the node searched again without the rule that would have ended
    /// it. Wrong if the search does not agree, sure if one a ply deeper does not either.
    #[allow(clippy::too_many_arguments)]
    fn judge(&mut self, pos: &Position, (alpha, beta, depth): (i32, i32, i32), ply: usize, cut_node: bool, rule: usize, bd: usize, cut: bool) -> ! {
        self.node_limit = u64::MAX;
        let before = self.nodes;
        let mut wrong = |w: &mut Self, depth: i32| {
            w.skip = rule;
            let v = w.search(pos, alpha, beta, depth, ply, cut_node);
            (if cut { v < beta } else { v > alpha }, v)
        };
        let (bad, v) = wrong(self, depth);
        let spent = self.nodes - before;
        let sure = bad && wrong(self, depth + 1).0;
        drift::tell(rule, bd, bad, sure, spent, v - beta, 0)
    }

    #[allow(clippy::too_many_arguments)]
    fn search(
        &mut self,
        pos: &Position,
        mut alpha: i32,
        mut beta: i32,
        mut depth: i32,
        ply: usize,
        cut_node: bool,
    ) -> i32 {
        if depth <= 0 {
            return self.qsearch(pos, alpha, beta, ply);
        }
        let skip = std::mem::take(&mut self.skip);
        let given = (alpha, beta, depth);
        self.pv_len[ply] = 0;
        self.nodes += 1;
        if self.nodes & 1023 == 0 || self.nodes >= self.node_limit {
            self.check_stop();
        }
        if self.stopped {
            return 0;
        }
        self.seldepth = self.seldepth.max(ply);
        let root = ply == 0;
        if !root && self.stack[ply + SS].excluded.is_none() {
            let b = drift::band(depth);
            let draw = self.is_draw(pos, ply);
            drift::add(b, K::z_n, 1);
            drift::add(b, K::z_draw, draw);
            drift::add(b, K::z_repeat, !draw && alpha < 0 && self.can_repeat(pos, ply));
        }
        let pv_node = beta - alpha > 1;
        let in_check = pos.in_check();
        let s = ply + SS;
        // What the node is worth at least, whatever its searched moves give.
        let mut least = -INF;

        if !root {
            if self.is_draw(pos, ply) {
                return 0;
            }
            if ply >= MAX_PLY - 1 {
                return if in_check { 0 } else { self.evaluate(pos, ply) };
            }
            // No line from here can beat a mate already found closer to the root.
            alpha = alpha.max(-MATE + ply as i32);
            beta = beta.min(MATE - ply as i32 - 1);
            // A move back to an earlier position draws, so the side to move
            // can count on at least that. The move that does it may be left
            // out below, as hopeless against the raised alpha.
            if alpha < 0 && self.stack[s].excluded.is_none() && self.can_repeat(pos, ply) {
                alpha = 0;
                least = 0;
            }
            if alpha >= beta {
                return alpha;
            }
        }

        // ----- What the hash table knows -----
        let excluded = self.stack[s].excluded;
        let partial = root && !self.barred.is_empty();
        let testing = partial || !excluded.is_none();
        let entry = if testing { None } else { self.probe(pos, ply) };
        let tt_move = if partial { self.first } else { entry.map_or(Move::NONE, |e| e.mv) };
        let previous = self.stack[s - 1];
        if !testing {
            self.stack[s].former_pv = pv_node || entry.is_some_and(|e| e.pv);
        }
        let former_pv = self.stack[s].former_pv;
        let bd = drift::band(depth);
        if !testing && !root {
            drift::add(bd, K::v_n, 1);
        }
        if let Some(e) = entry {
            if !pv_node && e.depth >= depth && pos.halfmove < 90 && e.settles(alpha, beta) && skip != ask::ZERO && skip != ask::KEPT {
                let kind = if e.score == 0 { ask::ZERO } else { ask::KEPT };
                if drift::ask(kind, bd) && drift::copy() {
                    self.judge(pos, given, ply, cut_node, kind, bd, e.score >= beta);
                }
                if e.score >= beta && !tt_move.is_none() && !tt_move.is_noisy() && hist_hash() != 0 && pos.is_pseudo_legal(tt_move) {
                    let bonus = lesson(depth, hist_mult(), hist_sub(), hist_max()) * hist_hash() / 100;
                    drift::add(bd, K::ch_n, 3);
                    drift::add(bd, K::ch, bonus * cont_rate() / 128 * 3);
                    let pt = pos.piece_on(tt_move.from()) * 64 + tt_move.to();
                    let rows = self.cont_rows(ply);
                    self.learn_cont(pt, &rows, bonus);
                    if hash_main() != 0 {
                        let threats = Danger::new(pos).by_any;
                        let bonus = lesson(depth, hist_mult(), hist_sub(), hist_max()) * hash_main() / 100;
                        learn(&mut self.hist.main[main_index(pos.stm, threats, tt_move)], bonus);
                    }
                }
                // The opponent's quiet move that allowed the cut was a poor
                // one, if it was among the first it tried.
                if hash_blame() != 0
                    && e.score >= beta
                    && !root
                    && !previous.mv.is_none()
                    && !previous.mv.is_noisy()
                    && (1..=2).contains(&previous.number)
                {
                    let malus = lesson(depth, malus_mult(), malus_sub(), malus_max()) * hash_blame() / 100;
                    let pt = pos.piece_on(previous.mv.to()) * 64 + previous.mv.to();
                    let rows = self.cont_rows(ply - 1);
                    self.learn_cont(pt, &rows, -malus);
                }
                drift::add(bd, K::v_cut, 1);
                return e.score;
            }
        }

        // ----- Where the node stands -----
        // `static_eval` is the corrected network, `eval` the best estimate
        // once the hash score is taken into account.
        let (raw_eval, static_eval, eval);
        let mut doubt = 0;
        if in_check {
            raw_eval = NO_SCORE;
            static_eval = NO_SCORE;
            eval = -INF;
        } else if testing {
            raw_eval = NO_SCORE;
            static_eval = self.stack[s].static_eval;
            eval = static_eval;
            doubt = self.correction(pos, ply).abs();
        } else {
            raw_eval = match entry {
                Some(e) if e.eval != NO_SCORE => e.eval,
                _ => {
                    let raw = self.evaluate(pos, ply);
                    // Keep it at once: a node cut before its end and visited
                    // again then skips the network.
                    self.sh.tt.store(pos.table_key(), Move::NONE, NO_SCORE, raw, 0, BOUND_NONE, former_pv, ply);
                    raw
                }
            };
            let correction = self.correction(pos, ply);
            doubt = correction.abs();
            static_eval = self.adjusted(pos, raw_eval, correction);
            eval = entry.map_or(static_eval, |e| e.sharpen(static_eval));
        }
        if !testing && !root {
            drift::add(bd, K::n_n, 1);
            drift::add(bd, K::n_pv, pv_node);
            drift::add(bd, K::n_marked, former_pv && !pv_node);
            drift::add(bd, K::n_expcut, cut_node);
            drift::add(bd, K::n_expcut_marked, cut_node && former_pv);
            drift::add(bd, K::n_blind, cut_node && tt_move.is_none());
            if !in_check {
                let c = static_eval - self.adjusted(pos, raw_eval, 0);
                drift::add(bd, K::c_n, 1);
                drift::add(bd, K::c_abs, doubt);
                drift::add(bd, K::c_sum, c);
                drift::add(bd, K::c_near, doubt >= 60);
                let keys = self.corr_keys(pos, ply);
                for (t, slot) in self.corr_slots(pos, ply).into_iter().enumerate() {
                    let k = self.taught[slot];
                    let f = [K::f0, K::f1, K::f2, K::f3, K::f4, K::f5][t];
                    let u = [K::u0, K::u1, K::u2, K::u3, K::u4, K::u5][t];
                    drift::add(bd, f, k != 0 && k != keys[t]);
                    drift::add(bd, u, k == 0);
                }
            }
        }
        self.stack[s].static_eval = static_eval;
        // Our evaluation against the mover's own before its move: above zero,
        // the move into this node made things worse for the mover.
        let swing = if in_check || previous.static_eval == NO_SCORE { 0 } else { static_eval + previous.static_eval };
        // Our evaluation against the one two plies ago.
        let trend = if in_check {
            0
        } else {
            let two = self.stack[s - 2].static_eval;
            let before = if two != NO_SCORE { two } else { self.stack[s - 4].static_eval };
            if before == NO_SCORE { 1 } else { static_eval - before }
        };
        let improving = trend > 0;

        self.stack[s + 1].killer = Move::NONE;
        self.stack[s + 1].excluded = Move::NONE;
        self.stack[s].extended = if root { 0 } else { previous.extended };
        self.stack[s + 2].cutoffs = 0;
        if root {
            // Nothing above the root starts the count for its children.
            self.stack[s + 1].cutoffs = 0;
        }

        if !root && !testing && !in_check && previous.static_eval != NO_SCORE {
            // A quiet move after which the evaluation swung towards the mover
            // was probably a good one, whatever the search later says.
            if !previous.mv.is_none() && !previous.mv.is_noisy() {
                let bonus = (-hist_swing() * swing).clamp(-1200, 1200);
                drift::add(bd, K::ms_n, 1);
                drift::add(bd, K::ms, bonus);
                learn(&mut self.hist.main[main_index(pos.stm ^ 1, previous.threats, previous.mv)], bonus);
            }
            // A move spared much effort that did not hurt its side deserves
            // some of it back; one that did hurt deserves less still.
            if previous.spared >= again_back() && swing <= 0 {
                depth += 1;
            } else if previous.spared >= PLY && depth >= 2 && !former_pv && swing > again_drop() {
                depth -= 1;
            }
        }

        // The hash move will be tested against the others: a deep enough
        // score says it is good.
        let test_hash = !root
            && !testing
            && depth >= se_depth() + former_pv as i32
            && (ply as i32) < self.root_depth * 2
            && entry.is_some_and(|e| {
                e.depth >= depth - 3
                    && (e.bound == BOUND_LOWER || e.bound == BOUND_EXACT)
                    && e.score.abs() < MATE_IN_MAX
                    && pos.is_pseudo_legal(e.mv)
            });

        let mut rfp_seen = false;
        // ----- Leaving early -----
        if !pv_node && !testing {
            // Reverse futility: so far ahead that the remaining depth will not
            // change it. The margin has to go on growing with depth: a wrong
            // cut below a flat one is repeated in every iteration.
            let would = !in_check
                && eval < MATE_IN_MAX
                && beta > -MATE_IN_MAX
                && eval
                    >= beta
                        + (rfp_margin() * depth + rfp_curve() * depth * depth / 16
                            - rfp_better() * improving as i32
                            - rfp_swing() * (swing > 0) as i32
                            + rfp_quiet() * (!tt_move.is_none() && !tt_move.is_noisy()) as i32
                            + rfp_doubt() * doubt / 64)
                            .max(depth * 4);
            if former_pv {
                rfp_seen = would;
                drift::add(bd, K::r_n, 1);
                drift::add(bd, K::r_cond, would);
            } else {
                drift::add(bd, K::u_n, 1);
                drift::add(bd, K::u_rfp, would);
            }
            if !in_check
                && !former_pv
                && skip != ask::RFP
                && depth <= prune_depth() + 1
                && eval < MATE_IN_MAX
                && beta > -MATE_IN_MAX
                && eval
                    >= beta
                        + (rfp_margin() * depth + rfp_curve() * depth * depth / 16
                            - rfp_better() * improving as i32
                            - rfp_swing() * (swing > 0) as i32
                            + rfp_quiet() * (!tt_move.is_none() && !tt_move.is_noisy()) as i32
                            + rfp_doubt() * doubt / 64)
                            .max(depth * 4)
            {
                if drift::ask(ask::RFP, bd) && drift::copy() {
                    self.judge(pos, given, ply, cut_node, ask::RFP, bd, true);
                }
                return beta + (eval - beta) * rfp_keep() / 100;
            }

            // A hash score from nearly this depth, far above beta.
            if let Some(e) = entry {
                if e.bound & BOUND_LOWER != 0
                    && skip != ask::FAR
                    && e.depth >= depth - 4
                    && e.score >= beta + hash_far()
                    && e.score < MATE_IN_MAX
                    && beta.abs() < MATE_IN_MAX
                    && pos.halfmove < 90
                {
                    if drift::ask(ask::FAR, bd) && drift::copy() {
                        self.judge(pos, given, ply, cut_node, ask::FAR, bd, true);
                    }
                    return beta + (e.score - beta) / 2;
                }
            }
        }
        let mut at = None;
        if !pv_node && !in_check && !testing {
            // Razoring: so far behind that only tactics could help.
            if eval + razor_margin() * depth + razor_curve() * depth * depth < alpha && alpha < MATE_IN_MAX && skip != ask::RAZOR {
                let score = self.qsearch(pos, alpha, alpha + 1, ply);
                if score <= alpha {
                    if drift::ask(ask::RAZOR, bd) && drift::copy() {
                        self.judge(pos, given, ply, cut_node, ask::RAZOR, bd, false);
                    }
                    return score;
                }
            }

            // Null move: if passing still beats beta, the position is too good.
            if depth >= 3
                && skip != ask::NULL
                && cut_node
                && !test_hash
                && eval >= beta
                && static_eval >= beta - nmp_margin_depth() * depth + nmp_margin_base()
                && !previous.mv.is_none()
                && pos.has_non_pawn_material(pos.stm)
                && ply >= self.nmp_min_ply
                && beta > -MATE_IN_MAX
            {
                let r = nmp_base() + depth * nmp_slope() + ((eval - beta) * PLY / nmp_eval_div()).min(3 * PLY);
                let left = depth - r / PLY;
                let mut next = *pos;
                next.make_null();
                self.sh.tt.prefetch(next.table_key());
                self.nnue.push_null(ply + 1);
                self.stack[s].mv = Move::NONE;
                self.stack[s].cont = CONT_NONE;
                self.stack[s].number = 0;
                self.keys.push(pos.hash);
                let floor = std::mem::replace(&mut self.null_floor, self.keys.len());
                let mut score = -self.search(&next, -beta, -beta + 1, left, ply + 1, false);
                self.null_floor = floor;
                self.keys.pop();
                if self.stopped {
                    return 0;
                }
                if score >= beta {
                    if score >= MATE_IN_MAX {
                        score = beta;
                    }
                    if drift::ask(ask::NULL, bd) && drift::copy() {
                        self.judge(pos, given, ply, cut_node, ask::NULL, bd, true);
                    }
                    if depth < 14 || self.nmp_min_ply != 0 {
                        return score;
                    }
                    // Deep nodes: confirm with a real search, null move disabled,
                    // to guard against zugzwang.
                    let left = left.max(1);
                    self.nmp_min_ply = ply + 3 * left as usize / 4;
                    let verified = self.search(pos, beta - 1, beta, left, ply, false);
                    self.nmp_min_ply = 0;
                    if self.stopped {
                        return 0;
                    }
                    if verified >= beta {
                        return score;
                    }
                }
            }

            // ProbCut: a capture that beats beta by a margin at reduced depth
            // almost always beats beta at full depth.
            let bar = beta + (probcut_margin() - probcut_better() * improving as i32).max(20);
            if depth >= probcut_depth()
                && skip != ask::PROB
                && cut_node
                && beta.abs() < MATE_IN_MAX
                && !entry.is_some_and(|e| e.bound != BOUND_NONE && e.score < bar)
                && (tt_move.is_none() || tt_move.is_noisy())
            {
                let tt_noisy = if tt_move.is_noisy() { tt_move } else { Move::NONE };
                let mut picker = Picker::new(tt_noisy, Move::NONE, true);
                let here = &*at.insert(self.lookup(pos, ply));
                self.keys.push(pos.hash);
                while let Some(mv) = picker.next(pos, self, Some(here)) {
                    if !pos.is_legal(mv) || !pos.see_ge(mv, bar - static_eval) {
                        continue;
                    }
                    let next = self.play(pos, mv, ply);
                    self.stack[s].number = 0;
                    let mut score = -self.qsearch(&next, -bar, -bar + 1, ply + 1);
                    let d = (depth - 4).max(0);
                    if score >= bar && d > 0 {
                        score = -self.search(&next, -bar, -bar + 1, d, ply + 1, false);
                    }
                    if self.stopped {
                        self.keys.pop();
                        return 0;
                    }
                    if score >= bar {
                        self.keys.pop();
                        if drift::ask(ask::PROB, bd) && drift::copy() {
                            self.judge(pos, given, ply, cut_node, ask::PROB, bd, true);
                        }
                        self.sh.tt.store(pos.table_key(), mv, score, raw_eval, d + 1, BOUND_LOWER, former_pv, ply);
                        return if score < MATE_IN_MAX { score - (bar - beta) } else { score };
                    }
                }
                self.keys.pop();
            }
        }

        // No hash move at a node expected to matter: search shallower first.
        if depth >= 4 && tt_move.is_none() && (pv_node || cut_node && f_blind_ply() != 0) && !testing {
            depth -= 1;
        }

        // ----- The hash move against the others -----
        let mut extension = 0;
        let mut gap = 0;
        if test_hash && skip != ask::MULTI {
            let e = entry.unwrap();
            let (short, score) = self.singular(pos, &e, depth, ply, cut_node, pv_node);
            if self.stopped {
                return 0;
            }
            drift::add(bd, K::t_n, 1);
            drift::add(bd, K::t_lone, short > 0);
            drift::add(bd, K::t_refused, short > 0 && self.stack[s].extended >= se_most());
            if short > 0 {
                // Alone: extend, more the further the others fell short.
                gap = short;
                let slack = if pv_node { se_pv() } else { 0 } - se_doubt() * doubt / 64;
                let ramp = |at: i32| ((short - slack) * PLY / (at + 1)).clamp(0, PLY);
                extension = PLY;
                if self.stack[s].extended < se_most() {
                    extension += ramp(se_second()) + ramp(se_third());
                }
            } else if score >= beta && score.abs() < MATE_IN_MAX && !pv_node {
                // Even without the hash move something beats beta.
                if drift::ask(ask::MULTI, bd) && drift::copy() {
                    self.judge(pos, given, ply, cut_node, ask::MULTI, bd, true);
                }
                return beta + (score - beta) * se_multi() / 100;
            } else if e.score >= beta {
                extension = -se_neg_beta();
            } else if cut_node {
                extension = -se_neg_cut();
            } else if e.score <= alpha {
                extension = -se_neg_alpha();
            }
        }

        // ----- The facts of the node, as effort spared to each of its moves -----
        let mut node = 0;
        node += eff_cut() * cut_node as i32;
        node += eff_cut_blind() * (cut_node && tt_move.is_none()) as i32;
        node += eff_all() * !(cut_node || pv_node) as i32;
        node -= eff_in_check() * in_check as i32;
        // How much the node matters: it is, or was, on a principal variation.
        // That says how deep its moves deserve to be searched, not how many
        // of them: `prune_mark` weighs it apart where moves are left out.
        let mut mark = eff_pv() * pv_node as i32;
        if former_pv {
            mark += eff_ttpv();
            if let Some(e) = entry {
                mark += eff_ttpv_score() * (e.bound != BOUND_NONE && e.score > alpha) as i32;
                mark += eff_ttpv_depth() * (e.depth >= depth) as i32;
            }
        }
        node -= mark;
        node += eff_worse() * !improving as i32;
        node -= eff_trend() * trend.clamp(-256, 256) / 128;
        node -= eff_doubt() * doubt / 32;
        if !in_check && alpha.abs() < MATE_IN_MAX {
            node += eff_behind() * (alpha - static_eval).clamp(-256, 512) / 256;
        }
        node += eff_gap() * gap.min(384) / 128 - eff_alone() * (gap > 0) as i32;

        let at = at.unwrap_or_else(|| self.lookup(pos, ply));
        self.stack[s].threats = at.danger.by_any;
        self.stack[s].pawns = at.pawns;
        if !testing {
            let row = at.pawns / 768;
            drift::add(bd, K::pr_n, 1);
            drift::add(bd, K::pr_foreign, self.rows_seen[row] != 0 && self.rows_seen[row] != pos.pawn_hash);
            self.rows_seen[row] = pos.pawn_hash;
        }
        let killer = if f_killer() != 0 { self.stack[s].killer } else { Move::NONE };
        let mut picker = Picker::new(tt_move, killer, false);
        let mut best_score = -INF;
        let mut best_move = Move::NONE;
        let mut seen = 0usize;
        let mut tried = 0usize;
        let mut raised = 0;
        // The most a quiet among the first `eff_last` moves was spared for
        // what is known of itself: later ones are spared no more than that.
        let mut most_own = i32::MIN;
        let mut quiets = [Move::NONE; 64];
        let mut noisies = [Move::NONE; 32];
        let (mut n_quiets, mut n_noisies) = (0, 0);
        // Quiets tried because the histories spoke well of them.
        let mut praised = 0u64;
        let tt_noisy = tt_move.is_noisy();
        let alpha_before = alpha;
        // Quiets after this many moves are left out.
        let few = (lmp_base() + depth * depth) * lmp_mul() / 100;
        let few = if former_pv { few * lmp_mark() / 100 } else { few };
        let few = if improving { few } else { few * lmp_worse() / 100 };
        let prunable = !root && pos.has_non_pawn_material(pos.stm);

        drift::add(bd, K::a_n, prunable);
        self.keys.push(pos.hash);
        while let Some(mv) = picker.next(pos, self, Some(&at)) {
            if mv == excluded || !pos.is_legal(mv) || partial && self.barred.contains(&mv) {
                continue;
            }
            seen += 1;
            let mut asked = 0;
            let quiet = !mv.is_noisy();
            if quiet && seen as i32 > few && prunable && best_score > -MATE_IN_MAX {
                drift::add(bd, K::a_lmp, !picker.skip_quiets);
                if !picker.skip_quiets && drift::ask(ask::COUNT, bd) && drift::copy() {
                    asked = ask::COUNT;
                } else {
                    picker.skip_quiets = true;
                    continue;
                }
            }
            let pt = type_of(pos.piece_on(mv.from()));

            // ----- The facts of the move -----
            let mut own = spare(quiet, depth, seen);
            let hist;
            let mut raw = 0;
            if quiet {
                raw = self.quiet_history(pos, mv, &at);
                hist = if drift::way().level { raw - ((self.level >> 12) - drift::way().reference) } else { raw };
                own -= hist * PLY / eff_hist_quiet();
                own -= at.danger.stake(pt, mv.from(), mv.to()) * eff_danger() / 64;
                own -= eff_attack() * at.danger.attacks_dearer(pt, mv.to()) as i32;
                own += eff_tt_noisy() * tt_noisy as i32;
                own -= eff_killer() * (mv == killer) as i32;
            } else {
                hist = hist_entry(&self.hist.capt, capt_index(pos, at.danger.by_any, mv));
                own -= hist * PLY / eff_hist_noisy();
                own -= eff_recapture() * (previous.mv.is_noisy() && previous.mv.to() == mv.to()) as i32;
            }

            let own_look = if !quiet {
                own
            } else if seen as i32 <= eff_last() {
                most_own = most_own.max(own);
                own
            } else {
                own.min(most_own.max(0))
            };

            // ----- Is it worth a search at all? -----
            if prunable && best_score > -MATE_IN_MAX && asked == 0 {
                // The depth the move would get, in 1/1024 ply.
                let reach = (depth * PLY - own - (node * prune_node() + mark * prune_mark()) / 1024).max(0);
                let checks = at.danger.gives_check(pt, mv.to());
                let near = reach <= prune_depth() * PLY;
                if quiet {
                    let i = pos.piece_on(mv.from()) * 64 + mv.to();
                    let v = [
                        hist_entry(&self.hist.main, main_index(pos.stm, at.danger.by_any, mv)),
                        hist_entry(&self.hist.pawn, at.pawns + i),
                        hist_entry(&self.hist.cont, at.rows[0] + i),
                        hist_entry(&self.hist.cont, at.rows[1] + i),
                        hist_entry(&self.hist.cont, at.rows[2] + i),
                    ];
                    drift::add(bd, K::d_n, 1);
                    self.level += ((raw << 12) - self.level) >> 16;
                    drift::add(bd, K::d_level, self.level >> 12);
                    drift::add(bd, K::d_raw, raw);
                    for (k, v) in [K::d_main, K::d_pawn, K::d_one, K::d_two, K::d_four].into_iter().zip(v) {
                        drift::add(bd, k, v);
                    }
                    drift::add(bd, K::d_hist, hist);
                    drift::add(bd, K::d_floor_main, v[0] <= -HIST_MAX * 8 / 10);
                    drift::add(bd, K::d_floor_cont, v[2..].iter().filter(|v| **v <= -HIST_MAX * 8 / 10).count() as f64 / 3.0);
                } else {
                    drift::add(bd, K::x_n, 1);
                    drift::add(bd, K::x_hist, hist);
                    drift::add(bd, K::x_floor, hist <= -HIST_MAX * 8 / 10);
                    drift::add(bd, K::x_top, hist >= HIST_MAX * 8 / 10);
                    let left = static_eval + cfut_base() + cfut_mult() * reach / PLY + SEE_VALUE[victim(pos, mv)];
                    let asked = !in_check && !checks && near && !mv.is_promo() && alpha < MATE_IN_MAX;
                    drift::add(bd, K::x_cfut, asked && left + hist / 8 <= alpha);
                    drift::add(bd, K::x_cfut_h, asked && left + hist / 8 <= alpha && left > alpha);
                    drift::add(bd, K::x_cfut_s, asked && left + hist / 8 > alpha && left <= alpha);
                    if !(asked && left + hist / 8 <= alpha) {
                        let with = pos.see_ge(mv, -see_noisy() * depth - hist * see_hist() / 1024);
                        let without = pos.see_ge(mv, -see_noisy() * depth);
                        drift::add(bd, K::x_see, !with);
                        drift::add(bd, K::x_see_h, !with && without);
                        drift::add(bd, K::x_see_s, with && !without);
                    }
                }
                if quiet {
                    if !in_check && !checks && near && alpha < MATE_IN_MAX {
                        let hope = static_eval + fut_base() + fut_mult() * reach / PLY + fut_doubt() * doubt / 64;
                        if hope <= alpha && drift::ask(ask::FUT, bd) && drift::copy() {
                            asked = ask::FUT;
                        } else if hope <= alpha {
                            drift::add(bd, K::d_fut, 1);
                            // The moves still to come have less history,
                            // unless this one was put before them for
                            // another reason.
                            picker.skip_quiets = mv != killer && at.danger.stake(pt, mv.from(), mv.to()) <= 0;
                            continue;
                        }
                    }
                    if near && hist < -hist_prune() * (reach / 64) / (PLY / 64) - hist_spare() && asked == 0 {
                        drift::add(bd, K::d_hist_out, 1);
                        if drift::ask(ask::HIST, bd) && drift::copy() {
                            asked = ask::HIST;
                        } else {
                            continue;
                        }
                    }
                    // Likely to be searched: ask for its hash entry.
                    self.sh.tt.prefetch(pos.table_key_after(mv));
                    let loss = see_quiet() * (reach / 32) * (reach / 32) / 1024;
                    if near && asked == 0 && !pos.see_ge(mv, -loss) {
                        drift::add(bd, K::d_see, 1);
                        if drift::ask(ask::SEE, bd) && drift::copy() {
                            asked = ask::SEE;
                        } else {
                            continue;
                        }
                    }
                } else {
                    // A capture that cannot come near alpha even if it wins the piece.
                    if !in_check && !checks && near && !mv.is_promo() && alpha < MATE_IN_MAX {
                        let plain = static_eval + cfut_base() + cfut_mult() * reach / PLY + SEE_VALUE[victim(pos, mv)];
                        let hope = plain + (hist / 8).max(-drift::way().floor);
                        if hope <= alpha {
                            let rule = if plain <= alpha { ask::CFUT } else { ask::CHIST };
                            if drift::ask(rule, bd) && drift::copy() {
                                asked = rule;
                            } else {
                                continue;
                            }
                        }
                    }
                    if near && asked == 0 && !pos.see_ge(mv, -see_noisy() * depth - hist * see_hist() / 1024) {
                        if drift::ask(ask::CSEE, bd) && drift::copy() {
                            asked = ask::CSEE;
                        } else {
                            continue;
                        }
                    }
                }
            }

            // The hash entry of the next move arrives while this one is searched.
            // (Not at the first: most nodes end there or need no other.)
            if seen > 1 && let Some(m) = picker.upcoming() {
                self.sh.tt.prefetch(pos.table_key_after(m));
            }
            // Every so many late quiets that are looked at, for comparison.
            if asked == 0 && quiet && prunable && seen > 1 && depth >= 2 && drift::ask(ask::LOOK, bd) && drift::copy() {
                asked = ask::LOOK;
            }
            if asked != 0 {
                self.node_limit = u64::MAX;
            }
            let next = self.play(pos, mv, ply);
            tried += 1;
            self.stack[s].number = seen as i32;
            let nodes_before = self.nodes;
            let first = mv == tt_move && test_hash;
            let mut new_depth = depth - 1;
            if first {
                new_depth += plies(extension, next.hash);
            }
            let above = if root { 0 } else { previous.extended };
            self.stack[s].extended = above + (first && extension > PLY) as i32;
            let mut score = 0;

            // ----- How deep is the first look? -----
            let spared = own_look + node - eff_check() * next.in_check() as i32 + eff_raised() * raised;
            if depth >= 2 && seen > 1 + root as usize {
                let mut spared = spared + eff_cutoffs() * (self.stack[s + 1].cutoffs - 1).clamp(0, 4);
                if !in_check && !next.in_check() {
                    // The evaluation of the position after the move: the
                    // child needs it anyway, so it is only asked for early.
                    let (after, child) = self.evaluate_after(&next, ply);
                    if alpha.abs() < MATE_IN_MAX {
                        spared -= eff_after() * (after - alpha).clamp(-384, 384) / 128;
                    }
                    if let Some(e) = child {
                        if e.bound & BOUND_UPPER != 0 && -e.score > alpha {
                            spared -= eff_child_good();
                        } else if e.bound & BOUND_LOWER != 0 && -e.score <= alpha {
                            spared += eff_child_bad();
                        }
                    }
                }
                // Late moves are all about equally unlikely: past the first
                // dozen the number says little more.
                spared -= eff_many() * (seen as i32 - 12).clamp(0, 32);
                // On a principal variation, now or before, only a share of
                // what speaks against a move counts.
                if spared > 0 {
                    let kept = eff_pv_share() * pv_node as i32 + eff_ttpv_share() * (former_pv && !pv_node) as i32;
                    spared -= spared * kept / 128;
                }
                let look = (new_depth * PLY - spared).clamp(PLY, new_depth.max(1) * PLY + eff_over())
                    + eff_pv_after() * pv_node as i32
                    + eff_pv_first() * (pv_node && seen <= 5) as i32;
                let d = plies(look, next.hash).max(1);
                self.stack[s].spared = new_depth * PLY - look;
                drift::add(bd, K::l_n, 1);
                drift::add(bd, K::l_spared, spared as f64 / 1024.0);
                drift::add(bd, K::l_cutoffs, (self.stack[s + 1].cutoffs - 1).clamp(0, 4));
                drift::add(bd, K::l_cutoffs5, self.stack[s + 1].cutoffs >= 5);
                drift::add(bd, K::l_node, node as f64 / 1024.0);
                drift::add(bd, K::l_mark, mark as f64 / 1024.0);
                drift::add(bd, K::l_hist, if quiet { -hist as f64 / eff_hist_quiet() as f64 } else { -hist as f64 / eff_hist_noisy() as f64 });
                drift::add(bd, K::l_doubt, (eff_doubt() * doubt / 32) as f64 / 1024.0);
                score = -self.search(&next, -alpha - 1, -alpha, d, ply + 1, true);
                self.stack[s].spared = 0;
                drift::add(bd, K::l_pass, score > alpha);
                if quiet {
                    drift::look(bd, cut_node, raw, score > alpha, self.nodes - nodes_before);
                }
                if score > alpha && !self.stopped {
                    // The first look surprised us; decide how deep the second goes.
                    if !root {
                        new_depth += (score > best_score + again_deeper() + 2 * new_depth) as i32;
                        new_depth -= (score < best_score + again_shallower()) as i32;
                    }
                    if d < new_depth {
                        score = -self.search(&next, -alpha - 1, -alpha, new_depth, ply + 1, !cut_node);
                    }
                }
            } else if !pv_node || seen > 1 {
                let d = new_depth - (mv != tt_move && spared > eff_first()) as i32;
                score = -self.search(&next, -alpha - 1, -alpha, d, ply + 1, !cut_node);
            }
            if asked != 0 {
                let spent = self.nodes - nodes_before;
                let sure = score > alpha && -self.search(&next, -alpha - 1, -alpha, depth, ply + 1, !cut_node) > alpha;
                drift::tell(asked, bd, score > alpha, sure, spent, score - alpha, hist);
            }
            if pv_node && (seen == 1 || score > alpha) {
                score = -self.search(&next, -beta, -alpha, new_depth, ply + 1, false);
            }
            if self.stopped {
                self.keys.pop();
                return 0;
            }
            if root {
                self.root_nodes[mv.from_to()] += self.nodes - nodes_before;
            }

            if score > best_score {
                best_score = score;
                if score > alpha {
                    best_move = mv;
                    alpha = score;
                    raised += 1;
                    if pv_node {
                        self.update_pv(ply, mv);
                    }
                    if root {
                        self.root_best = mv;
                        self.root_score = score;
                        self.root_pv.clear();
                        self.root_pv.extend_from_slice(&self.pv[..self.pv_len[0]]);
                    }
                    if score >= beta {
                        break;
                    }
                }
            }
            if mv != best_move {
                if quiet && n_quiets < quiets.len() {
                    quiets[n_quiets] = mv;
                    praised |= ((raw >= drift::way().vain_from) as u64) << n_quiets;
                    n_quiets += 1;
                } else if !quiet && n_noisies < noisies.len() {
                    noisies[n_noisies] = mv;
                    n_noisies += 1;
                }
            }
        }
        self.keys.pop();

        if tried == 0 {
            return if testing {
                alpha
            } else if in_check {
                -MATE + ply as i32
            } else {
                0
            };
        }

        // Moves were left out for not beating the draw at hand, so that is all
        // the table may be told of them: another path here may have no draw.
        best_score = best_score.max(least);

        // A score far above beta from a shallow search is less certain than
        // its size suggests: pull it towards beta.
        if best_score >= beta && best_score.abs() < MATE_IN_MAX && beta.abs() < MATE_IN_MAX {
            best_score = (best_score * depth + beta) / (depth + 1);
        }

        // ----- What the tables learn from it -----
        if rfp_seen {
            drift::add(bd, K::r_hold, best_score >= beta);
        }
        // A reply was expected to refute the opponent's quiet move and none
        // did. The further back in its list that move stood, the more its
        // history was wrong about it.
        // Other engines reward this move too, and Reckless's current version
        // counts its place in the list as well; form and numbers here come
        // from our own counts (EXPERIMENTS.md).
        if cut_node
            && !testing
            && best_score <= alpha_before
            && previous.number >= upset_from()
            && !previous.mv.is_none()
            && !previous.mv.is_noisy()
        {
            let bonus = (previous.number * upset_step()).min(upset_max());
            drift::add(bd, K::mu_n, 1);
            drift::add(bd, K::mu, bonus);
            let pt = pos.piece_on(previous.mv.to()) * 64 + previous.mv.to();
            learn(&mut self.hist.main[main_index(pos.stm ^ 1, previous.threats, previous.mv)], bonus);
            learn(&mut self.hist.pawn[previous.pawns + pt], bonus * pawn_rate() / 128);
            let rows = self.cont_rows(ply - 1);
            self.learn_cont(pt, &rows, bonus);
        }
        if drift::way().vain != 0 && best_score <= alpha_before && !cut_node && !pv_node && !testing {
            let malus = lesson(depth, malus_mult(), malus_sub(), malus_max()) * drift::way().vain / 100;
            drift::add(bd, K::mv_n, praised.count_ones());
            drift::add(bd, K::mv, -malus * praised.count_ones() as i32);
            while praised != 0 {
                self.learn_quiet(pos, quiets[praised.trailing_zeros() as usize], &at, -malus);
                praised &= praised - 1;
            }
        }
        if best_score >= beta {
            self.stack[s].cutoffs += 1;
            // Reward the move that refuted this node; penalise those tried
            // before it. A cutoff the evaluation did not foresee says more.
            let unforeseen = !in_check && static_eval <= alpha_before;
            let lesson = |mult, sub, max| lesson(depth + unforeseen as i32 * hist_surprise(), mult, sub, max);
            if !best_move.is_noisy() {
                self.stack[s].killer = best_move;
                let bonus = lesson(hist_mult(), hist_sub(), hist_max());
                let malus = lesson(malus_mult(), malus_sub(), malus_max());
                self.learn_quiet(pos, best_move, &at, bonus);
                drift::add(bd, K::mb_n, 1);
                drift::add(bd, K::mb, bonus);
                drift::add(bd, K::mm_n, n_quiets as f64);
                drift::add(bd, K::mm, -malus * n_quiets as i32);
                for &q in &quiets[..n_quiets] {
                    self.learn_quiet(pos, q, &at, -malus);
                }
            } else {
                let bonus = lesson(capt_mult(), capt_sub(), capt_max());
                learn(&mut self.hist.capt[capt_index(pos, at.danger.by_any, best_move)], bonus);
                drift::add(bd, K::xb_n, 1);
                drift::add(bd, K::xb, bonus);
            }
            let malus = lesson(capt_mult(), capt_sub(), capt_max());
            drift::add(bd, K::xm_n, n_noisies as f64);
            drift::add(bd, K::xm, -malus * n_noisies as i32);
            for &n in &noisies[..n_noisies] {
                learn(&mut self.hist.capt[capt_index(pos, at.danger.by_any, n)], -malus);
            }
        }

        if !testing {
            let bound = if best_score >= beta {
                BOUND_LOWER
            } else if pv_node && !best_move.is_none() {
                BOUND_EXACT
            } else {
                BOUND_UPPER
            };
            // A refuted move of a principal-variation node belongs to it.
            let keep_pv = former_pv || (!root && bound == BOUND_UPPER && tried as i32 > mark_spread() && previous.former_pv);
            drift::add(bd, K::st_n, 1);
            drift::add(bd, K::st_mark, keep_pv);
            drift::add(bd, K::st_new, keep_pv && !former_pv);
            if !in_check && !best_move.is_noisy() && best_score.abs() < MATE_IN_MAX {
                // How far each evaluation lies on the wrong side of the result.
                let off = |x: i32| match bound {
                    BOUND_LOWER => (best_score - x).max(0),
                    BOUND_UPPER => (best_score - x).min(0),
                    _ => best_score - x,
                }
                .clamp(-400, 400);
                let plain = self.adjusted(pos, raw_eval, 0);
                let big = plain + self.big_correction(pos, ply);
                let e = [off(plain), off(static_eval), off(big)];
                for (k, share) in [(K::s25, 1), (K::s50, 2), (K::s75, 3), (K::s125, 5), (K::s150, 6)] {
                    let v = off(plain + (static_eval - plain) * share / 4);
                    drift::add(bd, k, v * v);
                }
                drift::add(bd, K::e_n, 1);
                for (k, k2, v) in [(K::e_raw, K::e_raw2, e[0]), (K::e_static, K::e_static2, e[1]), (K::e_big, K::e_big2, e[2])] {
                    drift::add(bd, k, v.abs());
                    drift::add(bd, k2, v * v);
                }
                drift::add(bd, K::e_signed_raw, e[0]);
                drift::add(bd, K::e_signed_static, e[1]);
                let diff = best_score - big;
                if !(bound == BOUND_LOWER && diff <= 0 || bound == BOUND_UPPER && diff >= 0) {
                    let share = ((depth + 1) * corr_sum_gain() / 16).min(corr_sum_rate());
                    let step = diff.clamp(-128, 128) * CORR_GRAIN * share / 256;
                    let limit = corr_limit() * CORR_GRAIN;
                    for slot in self.big_slots(pos, ply) {
                        let e = &mut self.big[slot];
                        *e = (*e as i32 + step - *e as i32 * step.abs() / limit).clamp(-limit, limit) as i16;
                    }
                }
            }
            self.sh.tt.store(pos.table_key(), best_move, best_score, raw_eval, depth, bound, keep_pv, ply);

            // Teach the correction tables how far off the static evaluation was.
            if !in_check
                && !best_move.is_noisy()
                && !(bound == BOUND_LOWER && best_score <= static_eval)
                && !(bound == BOUND_UPPER && best_score >= static_eval)
                && best_score.abs() < MATE_IN_MAX
            {
                self.learn_correction(pos, ply, best_score - static_eval, depth);
                let keys = self.corr_keys(pos, ply);
                for (t, slot) in self.corr_slots(pos, ply).into_iter().enumerate() {
                    self.taught[slot] = keys[t];
                }
            }
        }
        best_score
    }

    /// One iteration at the root, in a window around `guess` that widens until
    /// the score is inside. `first` is the best move so far.
    fn aspire(&mut self, pos: &Position, depth: i32, guess: i32, first: Move) -> i32 {
        self.seldepth = 0;
        self.root_best = first;
        if !self.barred.is_empty() {
            self.first = first;
            self.stack[SS].former_pv = true;
            if !pos.in_check() {
                let raw = self.evaluate(pos, 0);
                self.stack[SS].static_eval = self.adjusted(pos, raw, self.correction(pos, 0));
            }
        }
        let mut delta = asp_delta();
        let (mut alpha, mut beta) = (-INF, INF);
        if depth >= 4 {
            delta += guess * guess / 16000;
            alpha = (guess - delta).max(-INF);
            beta = (guess + delta).min(INF);
        }
        let mut reduction = 0;
        loop {
            let before = self.nodes;
            let v = self.search(pos, alpha, beta, (depth - reduction).max(1), 0, false);
            if self.stopped {
                return v;
            }
            let spent = (self.nodes - before) as f64;
            drift::add(6, K::w_nodes, spent);
            drift::add(6, K::w_low, if v <= alpha { spent } else { 0.0 });
            drift::add(6, K::w_high, if v >= beta { spent } else { 0.0 });
            drift::add(6, K::w_n, 1);
            drift::add(6, K::w_in, v > alpha && v < beta);
            if v <= alpha {
                beta = (alpha + beta) / 2;
                alpha = (v - delta).max(-INF);
                reduction = 0;
            } else if v >= beta {
                beta = (v + delta).min(INF);
                reduction = (reduction + 1).min(3);
            } else {
                return v;
            }
            delta += delta / 2;
            if delta > 1500 {
                alpha = -INF;
                beta = INF;
            }
        }
    }

    /// The rest of an iteration whose best move has just been searched: the
    /// best of the other root moves, the best without those two, and so on,
    /// until there are `wanted` lines, best first. `lines` holds those of the
    /// iteration before; the ones a stop leaves unsearched stay as they were.
    fn further_lines(&mut self, pos: &Position, depth: i32, score: i32, wanted: usize, lines: &mut Vec<Line>) {
        let mut old = std::mem::replace(lines, Vec::with_capacity(wanted));
        let always_barred = self.barred.len();
        let mut score = score;
        loop {
            let pv = self.pv[..self.pv_len[0]].to_vec();
            let mv = pv[0];
            old.retain(|l| l.pv[0] != mv);
            self.barred.push(mv);
            lines.push(Line { depth, seldepth: self.seldepth, score, bound: "", pv });
            if lines.len() == wanted {
                break;
            }
            let (guess, first) = old.first().map_or((0, Move::NONE), |l| (l.score, l.pv[0]));
            score = self.aspire(pos, depth, guess, first);
            if self.stopped {
                break;
            }
        }
        self.barred.truncate(always_barred);
        lines.sort_by_key(|l| -l.score);
        old.truncate(wanted - lines.len());
        lines.append(&mut old);
    }

    /// Iterative deepening from `pos`. `self.keys` must already hold the
    /// hashes of the earlier game positions.
    pub fn iterate(&mut self, pos: &Position, limits: &Limits) -> SearchResult {
        let main = self.id == 0;
        self.start = limits.start.unwrap_or_else(Instant::now);
        self.node_time = limits.node_time;
        self.nodes = 0;
        self.stopped = false;
        self.nmp_min_ply = 0;
        self.last_seen = 0;
        self.stack = [EMPTY_STACK; MAX_PLY + SS + 4];
        self.hist.low.fill(0);
        self.null_floor = 0;
        if hist_keep() < 100 {
            for e in &mut self.hist.main {
                *e = (*e as i32 * hist_keep() / 100) as i16;
            }
        }
        if let Some(net) = nnue::network() {
            self.nnue.reset(net, pos);
        }
        let game_len = self.keys.len();

        let legal = pos.legal_moves();
        // Only the root moves' entries are ever written or read.
        for &mv in legal.as_slice() {
            self.root_nodes[mv.from_to()] = 0;
        }
        self.root_pv.clear();
        self.held = None;
        self.wdl_men = limits.show_wdl.then(|| pos.occ().count_ones());
        self.castling_root = (limits.chess960 || pos.apart != 0).then_some(*pos);
        self.barred.clear();
        if !limits.searchmoves.is_empty() {
            self.barred.extend(legal.as_slice().iter().filter(|m| !limits.searchmoves.contains(m)));
        }
        self.root_best = legal.as_slice().iter().copied().find(|m| !self.barred.contains(m)).unwrap_or(Move::NONE);
        let mut result = SearchResult { best: self.root_best, ponder: Move::NONE, score: 0, depth: 0, nodes: 0 };
        if legal.len == 0 {
            if main && !limits.silent {
                println!("info depth 0 score {}", if pos.in_check() { "mate 0" } else { "cp 0" });
            }
            return result;
        }

        let (mut soft_ms, mut managed) = (u64::MAX, false);
        self.hard_ms = u64::MAX;
        self.node_limit = limits.nodes.unwrap_or(u64::MAX);
        if main {
            if let Some(mt) = limits.movetime {
                self.hard_ms = mt.saturating_sub(limits.overhead).max(1);
            } else if let Some((soft, hard)) = limits.budget(pos.stm) {
                (soft_ms, self.hard_ms) = (soft, hard);
                managed = true;
                if legal.len == 1 {
                    soft_ms = soft_ms.min(1);
                }
            }
        }
        if main && limits.ponder {
            self.hold_clock();
        }
        let wanted = limits.multi_pv.clamp(1, legal.len - self.barred.len());
        let mut lines: Vec<Line> = Vec::new();
        // With one legal move alone there is still only this one to number.
        let number = if limits.multi_pv > 1 { " multipv 1" } else { "" };
        let max_depth = limits.depth.unwrap_or(MAX_PLY as i32 - 2).min(MAX_PLY as i32 - 2);
        let mut stability = 0;
        let mut prev_best = Move::NONE;
        // Scores of the last iterations, for `limits.settle`.
        let mut recent = [0i32; 16];
        // Expected score, in thousandths, after each of the last iterations.
        let mut expected = [0f64; TRAVEL];
        // The first move of the last line printed.
        let mut printed = Move::NONE;

        for depth in 1..=max_depth {
            self.root_depth = depth;
            let score = self.aspire(pos, depth, result.score, result.best);
            debug_assert_eq!(self.keys.len(), game_len);
            // A partly searched iteration still counts if it found a new best move.
            result.best = self.root_best;
            if self.stopped {
                // Then its line is the last one reported, so that the move
                // played and the score a GUI adjudicates on belong together.
                if main && !limits.silent && result.depth > 0 && result.best != printed {
                    let line: &[Move] = if self.root_pv.first() == Some(&result.best) { &self.root_pv } else { &[] };
                    if wanted > 1 {
                        let pv = if line.is_empty() { vec![result.best] } else { line.to_vec() };
                        lines.retain(|l| l.pv[0] != result.best);
                        lines.insert(0, Line { depth, seldepth: self.seldepth, score: self.root_score, bound: " lowerbound", pv });
                        self.print_lines(&lines[..wanted]);
                    } else {
                        self.print_info(depth, self.seldepth, number, self.root_score, " lowerbound", line);
                    }
                }
                break;
            }
            result.score = score;
            result.depth = depth;
            if wanted > 1 {
                self.further_lines(pos, depth, score, wanted, &mut lines);
                (result.best, result.score) = (lines[0].pv[0], lines[0].score);
            }
            let score = result.score;

            if main {
                if !limits.silent {
                    if wanted > 1 {
                        self.print_lines(&lines);
                        printed = result.best;
                    } else {
                        self.print_info(depth, self.seldepth, number, score, "", &self.pv[..self.pv_len[0]]);
                        printed = self.pv[..self.pv_len[0]].first().copied().unwrap_or(self.root_best);
                    }
                }
                // While further lines were searched.
                if self.stopped {
                    break;
                }
                if limits.mate.is_some_and(|n| MATE - score.abs() <= 2 * n) {
                    break;
                }
                if result.best == prev_best {
                    stability += 1;
                } else {
                    stability = 0;
                    prev_best = result.best;
                }
                if managed {
                    let frac = self.root_nodes[result.best.from_to()] as f64 / self.nodes.max(1) as f64;
                    // More search wins the more, the less of the effort the best
                    // move already has and the further the expected score still
                    // travels. One that stands wins next to nothing: 3 is a
                    // centipawn near level, the least that can be told apart.
                    // (Both facts are in common use, the second as a count of
                    // calm iterations or the size of the last change; the
                    // range, its root and the numbers are from our own games.)
                    let now = 1000.0 / (1.0 + (-score as f64 / 85.0).exp());
                    if depth == 1 {
                        expected.fill(now);
                    }
                    expected[depth as usize % TRAVEL] = now;
                    let (lo, hi) = expected.iter().fold((now, now), |(lo, hi), &e| (lo.min(e), hi.max(e)));
                    let scale = (tm_share() as f64 / 100.0 - frac)
                        * (tm_travel() as f64 / 1000.0)
                        * (hi - lo).max(3.0).sqrt();
                    if self.time_is_up(soft_ms as f64 * scale) {
                        break;
                    }
                }
                if limits.soft_nodes.is_some_and(|n| self.nodes >= n) {
                    break;
                }
                if let Some(s) = limits.settle {
                    let k = s.iterations.min(15) as usize;
                    recent[depth as usize & 15] = score;
                    if self.nodes >= s.min_nodes && stability >= k as i32 {
                        let window = (depth as usize - k..=depth as usize).map(|d| recent[d & 15]);
                        let (lo, hi) = window.fold((INF, -INF), |(lo, hi), v| (lo.min(v), hi.max(v)));
                        if hi - lo <= s.margin {
                            break;
                        }
                    }
                }
            }
        }
        self.sh.nodes[self.id].store(self.nodes, Relaxed);
        result.nodes = self.nodes;
        if main {
            result.ponder = self.reply(pos, result.best, lines.first().map_or(&self.root_pv, |l| &l.pv));
        }
        result
    }

    fn print_lines(&self, lines: &[Line]) {
        for (i, l) in lines.iter().enumerate() {
            self.print_info(l.depth, l.seldepth, &format!(" multipv {}", i + 1), l.score, l.bound, &l.pv);
        }
    }

    /// One `info` line: `line` is the principal variation (the best root
    /// move alone if empty), `bound` is "" or " lowerbound", `number` is ""
    /// or says which of several lines it is.
    fn print_info(&self, depth: i32, seldepth: usize, number: &str, score: i32, bound: &str, line: &[Move]) {
        let ms = self.start.elapsed().as_millis().max(1) as u64;
        self.sh.nodes[self.id].store(self.nodes, Relaxed);
        let nodes = self.sh.total_nodes();
        let score_str = if score >= MATE_IN_MAX {
            format!("mate {}", (MATE - score + 1) / 2)
        } else if score <= -MATE_IN_MAX {
            format!("mate {}", -(MATE + score) / 2)
        } else {
            format!("cp {score}")
        };
        let wdl = self.wdl_men.map_or(String::new(), |men| {
            let [win, draw, loss] = chances(score, men);
            format!(" wdl {win} {draw} {loss}")
        });
        let line = if line.is_empty() { &[self.root_best] } else { line };
        let mut pv = String::new();
        let mut root = self.castling_root;
        for m in line {
            pv.push(' ');
            match &mut root {
                Some(pos) => {
                    pv.push_str(&pos.uci(*m, true));
                    pos.make(*m);
                }
                None => pv.push_str(&m.to_uci()),
            }
        }
        println!(
            "info depth {depth} seldepth {seldepth}{number} score {score_str}{wdl}{bound} nodes {nodes} nps {} hashfull {} time {ms} pv{pv}",
            nodes * 1000 / ms,
            self.sh.tt.hashfull(),
        );
    }
}

/// Stack of a helper thread: the search recurses deeply.
const HELPER_STACK: usize = 16 << 20;

/// Run a search on all workers; the first is the main thread and decides
/// when to stop. Its result goes to `answer` at once: a helper that the
/// operating system keeps from running must not cost time on the clock. The
/// function returns the result when the helpers have ended too.
pub fn go(workers: &mut [Worker], pos: &Position, limits: &Limits, answer: impl FnOnce(&SearchResult)) -> SearchResult {
    go_with(workers, pos, limits, HELPER_STACK, answer)
}

/// `go` with helpers of the given stack size. A helper that the system
/// refuses (its limit of threads or memory is reached) is done without.
fn go_with(workers: &mut [Worker], pos: &Position, limits: &Limits, stack: usize, answer: impl FnOnce(&SearchResult)) -> SearchResult {
    let sh = workers[0].sh.clone();
    sh.tt.new_search();
    for n in &sh.nodes {
        n.store(0, Relaxed);
    }
    let (main, helpers) = workers.split_first_mut().unwrap();
    let result = std::thread::scope(|scope| {
        for h in helpers {
            h.keys.clone_from(&main.keys);
            let helper_limits =
                Limits { silent: true, multi_pv: limits.multi_pv, searchmoves: limits.searchmoves.clone(), ..Limits::default() };
            let id = h.id;
            let started = std::thread::Builder::new()
                .stack_size(stack)
                .spawn_scoped(scope, move || h.iterate(pos, &helper_limits));
            if let Err(e) = started {
                if !limits.silent {
                    println!("info string searching with {id} threads, the system refuses another: {e}");
                }
                break;
            }
        }
        let result = main.iterate(pos, limits);
        // "go infinite" must not answer until told to stop, nor a pondering
        // search before the expected move has come.
        while (limits.infinite || limits.ponder && sh.hit.lock().unwrap().is_none()) && !sh.stop.load(Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        sh.stop.store(true, Relaxed);
        answer(&SearchResult { nodes: sh.total_nodes(), ..result });
        result
    });
    SearchResult { nodes: sh.total_nodes(), ..result }
}

#[cfg(test)]
mod thread_tests {
    use super::*;

    /// A system that refuses a helper thread costs that thread, not the game.
    #[test]
    fn answers_when_a_helper_is_refused() {
        crate::tests::init();
        let sh = Shared::new(1, 3);
        let mut workers: Vec<_> = (0..3).map(|id| Worker::new(id, sh.clone())).collect();
        let limits = Limits { depth: Some(4), silent: true, ..Limits::default() };
        // No machine has room for a stack of half its address space.
        let result = go_with(&mut workers, &Position::startpos(), &limits, isize::MAX as usize & !0xFFFF, |_| ());
        assert!(result.depth == 4 && !result.best.is_none());
    }
}

#[cfg(all(test, target_feature = "avx2"))]
mod tests {
    use super::*;

    /// Eight at a time or one by one, a quiet move gets the same key.
    #[test]
    fn quiet_scores_agree() {
        crate::attacks::init();
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut w = Worker::new(0, Shared::new(1, 1));
        for table in [&mut w.hist.main[..], &mut w.hist.pawn[..], &mut w.hist.cont[..]] {
            table.iter_mut().for_each(|e| *e = (next() % (2 * HIST_MAX as u64 + 1)) as i16 - HIST_MAX as i16);
        }
        let mut scored = 0;
        for _ in 0..200 {
            let mut pos = Position::startpos();
            for _ in 0..80 {
                let legal = pos.legal_moves();
                if legal.len == 0 {
                    break;
                }
                pos.make(legal.get(next() as usize % legal.len));
                let row = |n: u64| (n as usize % (CONT_NONE + 1)) * 768;
                let at = Lookup {
                    danger: Danger::new(&pos),
                    rows: [row(next()), row(next()), row(next())],
                    pawns: (next() as usize % PAWN_HIST) * 768,
                    low: None,
                };
                let mut both = [const { Vec::new() }; 2];
                for (plain, keys) in both.iter_mut().enumerate() {
                    let mut picker = Picker::new(Move::NONE, Move::NONE, false);
                    pos.gen_moves(&mut picker.list, true, false);
                    let start = picker.list.len;
                    pos.gen_moves(&mut picker.list, false, true);
                    if plain == 1 {
                        picker.score_quiets_plain(&pos, &w, &at, start);
                    } else {
                        picker.score_quiets(&pos, &w, &at, start);
                    }
                    keys.extend((start..picker.list.len).map(|i| unsafe { picker.keys[i].assume_init() }));
                }
                assert_eq!(both[0], both[1], "{}", pos.fen());
                scored += both[0].len();
            }
        }
        assert!(scored > 100_000, "{scored}");
    }
}

#[cfg(test)]
mod count_tests {
    use super::*;

    /// A side that can go back to an earlier position never scores below the
    /// draw, however far behind it is and however wide the window.
    #[test]
    fn a_draw_at_hand_is_the_least() {
        crate::tests::init();
        // Black is a queen down; Nf6-g8 brings the first position back.
        let mut pos = Position::from_fen("rnb1kbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1").unwrap();
        let mut keys = Vec::new();
        for m in ["g1f3", "g8f6", "f3g1"] {
            let mv = pos.parse_move(m).unwrap();
            keys.push(pos.hash);
            pos.make(mv);
        }
        for depth in 0..=4 {
            let mut w = Worker::new(0, Shared::new(1, 1));
            w.keys.clone_from(&keys);
            w.root_depth = depth.max(1);
            let score = w.search(&pos, -3000, 3000, depth, 3, false);
            assert!(score >= 0, "depth {depth}: {score}");
        }
    }

    /// `pos` as it stands after a piece of the side to move went out by the
    /// reverse of `back` and the other side marked time, with the hashes of
    /// the positions before it: `back` repeats the first of them.
    fn after_a_shuffle(pos: &Position, back: Move) -> Option<(Position, Vec<u64>)> {
        let quiet = |p: &Position, from: usize, to: usize| {
            p.legal_moves().as_slice().iter().copied().find(|m| *m == Move::new(from, to, QUIET))
        };
        let mut first = *pos;
        first.make(back);
        for wait in first.legal_moves().as_slice().iter().filter(|m| m.flag() == QUIET) {
            let line = [(wait.from(), wait.to()), (back.to(), back.from()), (wait.to(), wait.from())];
            let (mut p, mut keys) = (first, Vec::new());
            let played = line.iter().all(|&(from, to)| {
                keys.push(p.hash);
                quiet(&p, from, to).inspect(|&m| p.make(m)).is_some()
            });
            if played && p.hash == pos.hash && p.upcoming_repetition(&keys, 3) {
                return Some((p, keys));
            }
        }
        None
    }

    /// The table keeps no bound that is true only of the path: a node that can
    /// repeat leaves moves out as no better than the draw, which says nothing
    /// about how far below it they are.
    #[test]
    fn a_draw_at_hand_leaves_a_true_bound() {
        crate::tests::init();
        for (fen, back, depth) in [
            ("8/8/1P2k3/8/1R4K1/6P1/8/2r5 b - - 0 43", "e6d5", 1),
            ("4kr1r/8/4p1p1/p5P1/3R4/1P6/1P4Rb/1K6 w - - 0 57", "b1a1", 1),
            ("2r2b1r/3kpp2/1P2q2p/2B2p1P/3P1P2/4P3/4R2R/1b2K2B w - - 0 47", "e1d1", 2),
            ("1r6/8/2p5/K2p4/8/5p2/7k/4R3 w - - 0 17", "a5a4", 2),
            ("2r5/1K4k1/1P6/3R4/8/6P1/8/8 b - - 0 19", "g7f6", 3),
        ] {
            let start = Position::from_fen(fen).unwrap();
            let (pos, keys) = after_a_shuffle(&start, start.parse_move(back).unwrap()).unwrap();
            let look = |keys: &[u64]| {
                let mut w = Worker::new(0, Shared::new(1, 1));
                w.keys.extend_from_slice(keys);
                w.root_depth = depth;
                let score = w.search(&pos, -3000, 3000, depth, 3, false);
                (score, w.sh.tt.probe(pos.table_key(), 3).unwrap())
            };
            let (worth, _) = look(&[]);
            let (_, left) = look(&keys);
            assert!(left.bound != BOUND_UPPER || left.score >= worth, "{fen}: at most {}, worth {worth}", left.score);
        }
    }

    /// The cutoffs that reduce later root moves are those of this look at the
    /// root: what earlier ones left behind does not count.
    #[test]
    fn root_counts_its_own_cutoffs() {
        crate::tests::init();
        let mut w = Worker::new(0, Shared::new(1, 1));
        w.root_depth = 3;
        w.stack[SS + 1].cutoffs = 1000;
        w.search(&Position::startpos(), -INF, INF, 3, 0, false);
        assert!(w.stack[SS + 1].cutoffs < 1000);
    }
}

#[cfg(test)]
mod slow_tests {
    use super::*;
    use crate::slow::{Board, games, step};

    /// Run `test` with the stack a search needs.
    fn deep(test: impl FnOnce() + Send + 'static) {
        crate::tests::init();
        std::thread::Builder::new().stack_size(32 << 20).spawn(test).unwrap().join().unwrap();
    }

    /// The maps of attacks say what looking at every square and piece says.
    #[test]
    fn danger_is_seen_by_the_slow_board() {
        for pos in games(1500, 5) {
            let (d, b) = (Danger::new(&pos), Board::of(&pos));
            let (us, them) = (pos.stm, pos.stm ^ 1);
            for sq in 0..64 {
                let at = || format!("{} in {}", square_name(sq), pos.fen());
                let by: Vec<usize> = b.attackers(sq, them).iter().map(|&from| b.at[from] as usize % 6).collect();
                // Something worth less attacks the square (knight and bishop count as equals).
                let cheaper = |pt: usize| by.iter().any(|&a| a < [0, 1, 1, 3, 4, 0][pt]);
                assert_eq!(d.by_any >> sq & 1 != 0, !by.is_empty(), "{}", at());
                let ours = b.at[sq] as usize / 6 == us;
                assert_eq!(d.threatened >> sq & 1 != 0, ours && cheaper(b.at[sq] as usize % 6), "{}", at());
                for pt in PAWN..=KING {
                    let reach = b.reach(make_piece(us, pt), sq);
                    let hits = |types: std::ops::Range<usize>| {
                        reach.iter().any(|&to| b.at[to] as usize / 6 == them && types.contains(&(b.at[to] as usize % 6)))
                    };
                    let guarded = if pt == PAWN { by.contains(&PAWN) } else { cheaper(pt) };
                    let dearer = [1, 3, 3, 4, 5, 5][pt]..KING;
                    assert_eq!(d.cheaper[pt] >> sq & 1 != 0, cheaper(pt), "{pt} on {}", at());
                    assert_eq!(d.gives_check(pt, sq), pt != KING && hits(KING..KING + 1), "{pt} on {}", at());
                    assert_eq!(d.attacks_dearer(pt, sq), hits(dearer) && !guarded, "{pt} on {}", at());
                }
            }
        }
    }

    /// `is_draw` against counting equal boards, in games that shuffle back
    /// and forth, take now and then, and run into the hundredth half-move;
    /// and `can_repeat` against doing the same after every move.
    #[test]
    fn draws_are_counted_on_the_board() {
        crate::tests::init();
        let mut w = Worker::new(0, Shared::new(1, 1));
        let mut random = 9u64;
        let mut below = |n: usize| {
            random = random.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (random >> 33) as usize % n
        };
        let (mut repeated, mut late, mut mates, mut bare) = (0, 0, 0, 0);
        for game in 0..600 {
            let start = ["4k2r/8/8/8/8/n7/8/R3K3 w Qk - 80 90", "7k/8/5K2/8/8/8/8/6R1 w - - 90 90", "8/8/3k4/3n4/3B4/3K4/8/8 b - - 0 60"];
            let mut pos = Position::from_fen(start[game % 3]).unwrap();
            let mut boards: Vec<Board> = Vec::new();
            let mut moves: Vec<Move> = Vec::new();
            w.keys.clear();
            for _ in 0..40 {
                let board = Board { halfmove: 0, ..Board::of(&pos) };
                let (n, ply) = (boards.len(), below(12));
                w.null_floor = if below(2) == 0 { 0 } else { below(n + 1) };
                let before: Vec<usize> = (w.null_floor..n).filter(|&i| boards[i] == board).collect();
                let mated = pos.in_check() && board.moves().is_empty();
                let men: Vec<usize> = board.at.iter().filter(|&&p| p != NO_PIECE).map(|&p| p as usize % 6).collect();
                let hopeless = men.len() == 2 || men.len() == 3 && (men.contains(&KNIGHT) || men.contains(&BISHOP));
                let expected = if pos.halfmove >= 100 {
                    late += 1;
                    mates += mated as usize;
                    !mated
                } else {
                    repeated += !before.is_empty() as usize;
                    bare += hopeless as usize;
                    hopeless || before.len() >= 2 || before.iter().any(|&i| n - i <= ply)
                };
                assert_eq!(w.is_draw(&pos, ply), expected, "{} ply {ply}, before at {before:?} of {n}", pos.fen());
                let legal = pos.legal_moves();
                let back_at_hand = legal.as_slice().iter().any(|&m| {
                    let next = Board { halfmove: 0, ..board.play(step(&pos, m)) };
                    let before: Vec<usize> = (w.null_floor..n).filter(|&i| boards[i] == next).collect();
                    before.len() >= 2 || before.iter().any(|&i| n - i <= ply)
                });
                assert_eq!(w.can_repeat(&pos, ply), back_at_hand, "{} ply {ply}, from {} of {n}", pos.fen(), w.null_floor);
                if legal.len == 0 {
                    break;
                }
                let back = moves.len().checked_sub(2).map(|i| Move::new(moves[i].to(), moves[i].from(), QUIET));
                let mv = match back.filter(|m| legal.as_slice().contains(m)) {
                    Some(m) if below(4) != 0 => m,
                    _ => legal.get(below(legal.len)),
                };
                boards.push(board);
                moves.push(mv);
                w.keys.push(pos.hash);
                pos.make(mv);
            }
        }
        let seen = [repeated, late, mates, bare];
        assert!(repeated > 1000 && late > 100 && mates > 0 && bare > 100, "{seen:?}");
    }

    /// Every evaluation in a search with a network equals a fresh one
    /// (`Worker::evaluate` checks it): no move is made without telling the
    /// accumulators.
    #[test]
    fn accumulators_follow_the_search() {
        deep(|| {
            nnue::TEST_NETWORK.set(Some(Box::leak(nnue::random_network(4321))));
            for pos in games(4000, 6).iter().step_by(400).filter(|p| p.legal_moves().len > 0) {
                let mut w = Worker::new(0, Shared::new(1, 1));
                w.iterate(pos, &Limits { nodes: Some(2500), silent: true, ..Limits::default() });
            }
        });
    }

    /// With the counter near its end a score from the hash table says nothing:
    /// it may stem from a line with more moves to spare. Before, it answers.
    #[test]
    fn a_late_counter_trusts_no_hash_score() {
        crate::tests::init();
        for (counter, worth) in [(40, 900), (89, 900), (99, 0)] {
            let mut w = Worker::new(0, Shared::new(1, 1));
            let pos = Position::from_fen(&format!("8/8/3k4/8/8/8/1R6/K7 w - - {counter} 90")).unwrap();
            w.sh.tt.store(pos.table_key(), Move::NONE, 900, 500, 20, BOUND_EXACT, true, 1);
            assert_eq!(w.search(&pos, 0, 1, 3, 1, false), worth, "counter at {counter}");
        }
    }

    /// Whoever knows a mate still finds the faster one: the mate in one, two
    /// plies from the root, in a window that begins at the mate a move later.
    #[test]
    fn a_known_mate_hides_no_faster_one() {
        crate::tests::init();
        let mut w = Worker::new(0, Shared::new(1, 1));
        let pos = Position::from_fen("7k/8/6K1/8/8/8/8/R7 w - - 0 1").unwrap();
        assert_eq!(w.search(&pos, MATE - 5, MATE, 2, 2, false), MATE - 3);
    }

    /// The test of the hash move leaves the node as it found it.
    #[test]
    fn the_singular_test_leaves_no_trace() {
        crate::tests::init();
        let mut w = Worker::new(0, Shared::new(1, 1));
        let pos = Position::startpos();
        let mv = pos.parse_move("e2e4").unwrap();
        let entry = TTEntry { mv, score: 30, eval: 20, depth: 8, bound: BOUND_LOWER, pv: false };
        let (s, killer) = (2 + SS, pos.parse_move("a2a3").unwrap());
        for (n, slot) in [s, s + 1].into_iter().enumerate() {
            (w.stack[slot].killer, w.stack[slot].cutoffs, w.stack[slot].static_eval) = (killer, 70 + n as i32, 20);
        }
        w.root_depth = 8;
        w.singular(&pos, &entry, 8, 2, true, false);
        for (n, slot) in [s, s + 1].into_iter().enumerate() {
            let left = &w.stack[slot];
            assert!(left.killer == killer && left.excluded.is_none(), "{n}");
            assert_eq!((left.cutoffs, left.static_eval), (70 + n as i32, 20));
        }
        assert!(w.keys.is_empty());
    }

    /// However a search ends, it leaves the line before the root as it was:
    /// data generation goes on with it.
    #[test]
    fn a_search_leaves_the_line_alone() {
        deep(|| {
            let mut w = Worker::new(0, Shared::new(1, 1));
            let mut pos = Position::startpos();
            for (n, mv) in ["d2d4", "g8f6", "c2c4", "e7e6", "b1c3", "f8b4", "e2e3", "b7b6"].iter().enumerate() {
                w.keys.push(pos.hash);
                pos.make(pos.parse_move(mv).unwrap());
                let line = w.keys.clone();
                for k in 0..12 {
                    w.sh.stop.store(false, Relaxed);
                    let nodes = 700 + 1500 * n as u64 + 313 * k;
                    w.iterate(&pos, &Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
                    assert!(w.keys == line && w.null_floor == 0, "after {nodes} nodes at {}", pos.fen());
                }
                w.sh.stop.store(false, Relaxed);
                w.iterate(&pos, &Limits { depth: Some(9), silent: true, ..Limits::default() });
                assert!(w.keys == line && w.null_floor == 0, "after depth 9 at {}", pos.fen());
            }
        });
    }

    /// Whatever the clocks say, no move may take longer than its own clock
    /// allows, and those of the opponent have no say.
    #[test]
    fn the_budget_stays_on_the_clock() {
        for time in [1, 90, 2_000, 60_000, 5_400_000] {
            for (inc, overhead) in [(0, 0), (0, 30), (100, 30), (3_000, 500)] {
                for movestogo in [None, Some(1), Some(2), Some(40)] {
                    for stm in [WHITE, BLACK] {
                        let mut limits = Limits { overhead, movestogo, ..Limits::default() };
                        limits.time[stm] = Some(time);
                        limits.inc[stm] = inc;
                        assert!(limits.budget(stm ^ 1).is_none());
                        limits.time[stm ^ 1] = Some(77_777);
                        limits.inc[stm ^ 1] = 7_777;
                        let (soft, hard) = limits.budget(stm).unwrap();
                        let case = format!("{time}+{inc}, {movestogo:?} to go, overhead {overhead}: {soft} {hard}");
                        assert!(hard >= 1 && hard <= time.saturating_sub(overhead).max(1), "{case}");
                        assert!(soft <= time, "{case}");
                        // One move of a long game: a tenth of its share at least, four times that at most.
                        let share = time / 30 + inc;
                        assert!(movestogo.is_some() || time < 60_000 || (share / 10..share * 4).contains(&soft), "{case}");
                        limits.time[stm ^ 1] = Some(5);
                        limits.inc[stm ^ 1] = 0;
                        assert_eq!(limits.budget(stm), Some((soft, hard)), "{case}");
                    }
                }
            }
        }
    }

    /// Time is told in milliseconds, or in nodes by the rate; of a fixed time
    /// for the move the overhead is taken off.
    #[test]
    fn the_clock_runs_in_milliseconds() {
        deep(|| {
            let mut w = Worker::new(0, Shared::new(1, 1));
            let limits = Limits { movetime: Some(5_000), overhead: 40, depth: Some(1), silent: true, ..Limits::default() };
            w.iterate(&Position::startpos(), &limits);
            assert_eq!(w.hard_ms, 4_960);
            w.start = Instant::now().checked_sub(std::time::Duration::from_secs(20)).unwrap();
            assert!((20_000..2_000_000).contains(&w.spent_ms()), "{}", w.spent_ms());
            (w.node_time, w.nodes) = (50, 12_345);
            assert_eq!(w.spent_ms(), 246);
        });
    }

    /// A quiet move that is taught to one side is remembered for that side
    /// and move; a search teaches the moves that failed as well as those that
    /// cut; a new game starts from nothing.
    #[test]
    fn histories_learn_and_forget() {
        crate::tests::init();
        let mut w = Worker::new(0, Shared::new(1, 1));
        for fen in ["4k3/pp3ppp/2n5/8/8/2N5/PP3PPP/4K3 w - - 0 1", "4k3/pp3ppp/2n5/8/8/2N5/PP3PPP/4K3 b - - 0 1"] {
            let pos = Position::from_fen(fen).unwrap();
            let at = w.lookup(&pos, 6);
            let mv = pos.parse_move(if pos.stm == WHITE { "c3d5" } else { "c6d4" }).unwrap();
            w.learn_quiet(&pos, mv, &at, 1000);
            let of = |side: usize| w.hist.main[main_index(side, at.danger.by_any, mv)];
            assert!(of(pos.stm) > 0 && of(pos.stm ^ 1) == 0, "{fen}");
            assert!(w.quiet_history(&pos, mv, &at) > 0, "{fen}");
            w.clear();
            assert_eq!(w.quiet_history(&pos, mv, &at), 0, "{fen}");
        }
        deep(move || {
            w.iterate(&Position::startpos(), &Limits { depth: Some(8), silent: true, ..Limits::default() });
            let taught = |table: &[i16]| [table.iter().any(|&e| e > 0), table.iter().any(|&e| e < 0)];
            assert_eq!(taught(&w.hist.pawn[..]), [true, true]);
            assert_eq!(taught(&w.hist.corr[..]), [true, true]);
            w.clear();
            for table in [&w.hist.main[..], &w.hist.pawn[..], &w.hist.capt[..], &w.hist.cont[..], &w.hist.corr[..]] {
                assert_eq!(taught(table), [false, false]);
            }
        });
    }

    /// What was learned of the evaluation's error moves it the right way, for
    /// the side to move alone; and an evaluation fades towards the draw.
    #[test]
    fn corrections_go_the_right_way() {
        crate::tests::init();
        let mut w = Worker::new(0, Shared::new(1, 1));
        let white = Position::from_fen("4k3/pp3ppp/2n5/8/8/2N5/PP3PPP/4K3 w - - 0 1").unwrap();
        let black = Position::from_fen("4k3/pp3ppp/2n5/8/8/2N5/PP3PPP/4K3 b - - 0 1").unwrap();
        w.learn_correction(&white, 6, 100, 8);
        assert!(w.correction(&white, 6) > 0 && w.correction(&black, 6) == 0);
        w.learn_correction(&black, 6, -100, 8);
        assert!(w.correction(&white, 6) > 0 && w.correction(&black, 6) < 0);
        let mut late = white;
        late.halfmove = 90;
        for raw in [-400, 400] {
            assert_eq!(w.adjusted(&white, raw, 0), raw);
            assert!(w.adjusted(&late, raw, 0).abs() < 400);
        }
    }
}
