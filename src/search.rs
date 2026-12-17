//! Alpha-beta search: iterative deepening with aspiration windows, principal
//! variation search, a shared transposition table, staged move ordering driven
//! by history tables, and the usual family of reductions, extensions and
//! pruning rules. One `Worker` per thread; threads cooperate only through the
//! transposition table (Lazy SMP).

use crate::attacks::{bishop_attacks, knight_attacks, pawn_attacks, piece_attacks, rook_attacks};
use crate::bank;
use crate::probe;
use crate::eval;
use crate::nnue::{self, Accumulators};
use crate::params::*;
use crate::position::{Position, SEE_VALUE};
use crate::tt::*;
use crate::types::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

const HIST_MAX: i32 = 16384;
/// Continuation-history row used when there is no previous move.
const CONT_NONE: usize = 768;
const CORR_SIZE: usize = 16384;
const CORR_GRAIN: i32 = 256;
const PAWN_HIST: usize = 1024;
/// Plies with a butterfly table of their own (`f_low_ply`).
const LOW_PLY: usize = 4;
/// Cells of the threat correction (`f_threat_corr`): side to move, pieces
/// left in steps of four, and for each side which piece types a cheaper
/// piece attacks.
const THREAT_CELLS: usize = 2 * 8 * 64;
/// No threat correction at this node.
const NO_CELL: usize = usize::MAX;
/// Stack slots before ply 0, so look-backs never go out of bounds.
const SS: usize = 4;
const PV_W: usize = MAX_PLY + 1;

/// Late-move reduction amounts, [is_quiet][depth][move number].
static LMR: [[[AtomicI32; 64]; 64]; 2] = [const { [const { [const { AtomicI32::new(0) }; 64] }; 64] }; 2];
/// The same in 1/1024 ply, half a ply less so that the mean agrees with the
/// whole plies above, which are rounded down (`f_lmr_frac`).
static LMR_FINE: [[[AtomicI32; 64]; 64]; 2] = [const { [const { [const { AtomicI32::new(0) }; 64] }; 64] }; 2];

/// The quiet gate (`f_quiet_gate`), in 1/1024 of a log-odds unit: how likely
/// a quiet move is to beat alpha, against the least likely one worth its
/// nodes at that depth. Fitted to sampled searches (train/probe/).
static GATE: [[AtomicI32; 64]; 15] = [const { [const { AtomicI32::new(0) }; 64] }; 15];
const GATE_DEPTH: i32 = 14;
const GATE_BIAS: [f64; 14] = [0.116, 0.917, 1.641, 2.900, 3.825, 4.278, 4.090, 3.926, 3.957, 3.664, 3.426, 3.123, 3.047, 2.768];

/// What each depth's threshold would give up to spend as many nodes on quiets
/// as the four rules did, against nine tenths of them.
const GATE_DEEP: [f64; 14] = [0.08, 0.12, 0.24, 0.35, 0.71, 1.29, 2.12, 2.7, 3.0, 3.44, 3.98, 4.68, 5.22, 5.39];

fn init_gate() {
    for d in 1..=GATE_DEPTH as usize {
        for k in 0..101 {
            GATE_GAP[d][k].store(gate_gap_at(k as i32 * 8 - 400, d as i32), Relaxed);
        }
        for m in 0..64 {
            let (ld, lt) = ((d as f64).ln(), (m.max(1) as f64).ln());
            let v = GATE_BIAS[d - 1] + GATE_DEEP[d - 1] * gate_deep() as f64 / 100.0 + lt * gate_num() as f64 / 100.0 * (-0.750 + -0.148 * lt + 0.144 * ld);
            GATE[d][m].store((v * 1024.0) as i32, Relaxed);
        }
    }
}

/// The same for the evaluation's distance from alpha, in steps of 8 cp.
static GATE_GAP: [[AtomicI32; 101]; 15] = [const { [const { AtomicI32::new(0) }; 101] }; 15];

#[inline(always)]
fn gate_gap(gap: i32, depth: i32) -> i32 {
    GATE_GAP[depth.min(GATE_DEPTH) as usize][((gap.clamp(-400, 400) + 404) >> 3) as usize].load(Relaxed)
}

/// What the evaluation's distance from alpha says about a quiet move.
fn gate_gap_at(gap: i32, depth: i32) -> i32 {
    let g = gap.clamp(-400, 400) as f32 / 100.0;
    let ld = (depth as f32).ln();
    let v = g * (3.025 + -0.769 * ld) + g.min(0.0) * (0.837 + -0.067 * ld) + -1.516 * (g - 1.0).max(0.0)
        + -2.388 * (g + 2.0).min(0.0);
    (v * 1024.0) as i32 * gate_gap_pct() / 100
}

/// Fill the reduction table. Must run once at startup, and again whenever
/// a tuning parameter changes.
pub fn init_tables() {
    init_gate();
    let (noisy_base, noisy_div) = (lmr_noisy_base() as f64 / 100.0, lmr_noisy_div() as f64 / 100.0);
    let (quiet_base, quiet_div) = (lmr_quiet_base() as f64 / 100.0, lmr_quiet_div() as f64 / 100.0);
    for d in 1..64 {
        for m in 1..64 {
            let x = (d as f64).ln() * (m as f64).ln();
            LMR[0][d][m].store((noisy_base + x / noisy_div) as i32, Relaxed);
            LMR[1][d][m].store((quiet_base + x / quiet_div) as i32, Relaxed);
            let fine = |plies: f64| ((plies * 1024.0) as i32 - 512).max(0);
            LMR_FINE[0][d][m].store(fine(noisy_base + x / noisy_div), Relaxed);
            LMR_FINE[1][d][m].store(fine(quiet_base + x / quiet_div), Relaxed);
        }
    }
}

#[inline(always)]
fn lmr(quiet: bool, depth: i32, moves: usize) -> i32 {
    LMR[quiet as usize][depth.min(63) as usize][moves.min(63)].load(Relaxed)
}

#[inline(always)]
fn lmr_fine(quiet: bool, depth: i32, moves: usize) -> i32 {
    LMR_FINE[quiet as usize][depth.min(63) as usize][moves.min(63)].load(Relaxed)
}

#[inline(always)]
fn tt_noisy_move(mv: Move) -> bool {
    !mv.is_none() && mv.is_noisy()
}

/// State shared by all search threads.
pub struct Shared {
    pub tt: TT,
    pub stop: AtomicBool,
    pub nodes: Vec<AtomicU64>,
}

impl Shared {
    pub fn new(hash_mb: usize, threads: usize) -> Arc<Shared> {
        Arc::new(Shared {
            tt: TT::new(hash_mb),
            stop: AtomicBool::new(false),
            nodes: (0..threads).map(|_| AtomicU64::new(0)).collect(),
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
    pub overhead: u64,
    pub silent: bool,
    /// Node clock: count this many nodes, summed over all threads, as one
    /// millisecond (0: the wall clock).
    pub node_time: u64,
    /// Data generation only: end the search early once the root is settled.
    pub settle: Option<Settle>,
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
    double_exts: i32,
    /// Squares the opponent attacked when the move at this ply was chosen.
    threats: u64,
    /// Beta cutoffs seen at this ply since the grandparent node was entered.
    cutoffs: i32,
    /// Plies the late-move reduction took off the search of the move at this
    /// ply, while that reduced search runs (0 otherwise).
    reduction: i32,
    /// Number of the move at this ply in its node's move loop (1 for the
    /// first; 0 when ProbCut made it).
    move_count: i32,
    /// Our pieces that something cheaper attacks (feature bank only).
    hit: u64,
    /// Type of the piece taken by the move at this ply (6: none).
    captured: usize,
    /// The node at this ply is or was on a principal variation.
    tt_pv: bool,
    /// The move that made the node at this ply fail high, if it did.
    refuter: Move,
}

const EMPTY_STACK: Stack = Stack {
    static_eval: NO_SCORE,
    mv: Move::NONE,
    excluded: Move::NONE,
    killer: Move::NONE,
    cont: CONT_NONE,
    double_exts: 0,
    threats: 0,
    cutoffs: 0,
    reduction: 0,
    move_count: 0,
    hit: 0,
    captured: 6,
    tt_pv: false,
    refuter: Move::NONE,
};

pub struct SearchResult {
    pub best: Move,
    pub score: i32,
    pub depth: i32,
    pub nodes: u64,
}

pub struct Worker {
    pub id: usize,
    pub sh: Arc<Shared>,
    main_hist: Vec<i16>,    // [side][from attacked][to attacked][from-to]
    pawn_hist: Vec<i16>,    // [pawn hash][piece-to]
    capt_hist: Vec<i16>,    // [piece][to][captured type]
    cont_hist: Vec<i16>,    // [previous piece-to (+1 empty row)][piece-to]
    pawn_corr: Vec<i16>,    // [side][pawn hash]
    nonpawn_corr: Vec<i16>, // [colour][side][non-pawn hash]
    piece_corr: Vec<i16>,   // [minor, major][side][piece hash]
    cont_corr: Vec<i16>,    // [previous piece-to][the one before]
    threat_corr: Vec<i16>,  // [threat cell]
    low_hist: Vec<i16>,     // [ply][from-to], this search only
    counter: Vec<Move>,     // [previous piece-to]: what last refuted it
    /// The next quiescence node is the first below the main search.
    qs_first: bool,
    /// Ply at which the main search handed over to quiescence.
    qs_root: usize,
    stack: [Stack; MAX_PLY + SS + 4],
    nnue: Accumulators,
    pv: Vec<Move>,
    pv_len: [usize; PV_W + 1],
    /// Hashes of every position before the current one (game, then search path).
    pub keys: Vec<u64>,
    root_nodes: Vec<u64>,
    pub nodes: u64,
    seldepth: usize,
    root_depth: i32,
    nmp_min_ply: usize,
    root_best: Move,
    start: Instant,
    hard_ms: u64,
    node_limit: u64,
    stopped: bool,
    node_time: u64,
    /// Root score of the previous search, for the time manager.
    prev_score: i32,
    /// Times the root's best move changed, halved every iteration.
    root_changes: f64,
    /// What each side adds to its evaluation per full board (`f_optimism`).
    optimism: [i32; 2],
    /// Feature bank: usual number of nodes below a node of each depth, as a
    /// moving average of its logarithm, and the width of the root window.
    usual: [f32; 64],
    root_delta: i32,
    /// Decisions to sample (probe.rs), one bit per kind, and what was found.
    pub probe_kinds: u32,
    pub probes: Vec<probe::Record>,
    probing: bool,
    /// The node at this ply is being searched without reverse futility.
    no_rfp: usize,
    dice: u64,
}

#[inline(always)]
fn gravity(entry: &mut i16, bonus: i32) {
    let b = bonus.clamp(-HIST_MAX, HIST_MAX);
    *entry += (b - *entry as i32 * b.abs() / HIST_MAX) as i16;
}

/// Butterfly history slot; `threats` are the squares the opponent attacks
/// (zero when that refinement is off).
#[inline(always)]
fn main_index(stm: usize, threats: u64, mv: Move) -> usize {
    let t = ((threats >> mv.from()) & 1) as usize * 2 + ((threats >> mv.to()) & 1) as usize;
    (stm * 4 + t) * 4096 + mv.from_to()
}

/// A history value read without a bounds check: `main_index`,
/// `capt_index` and `cont_rows` plus a piece-square index stay inside their
/// tables by construction, and these reads are on the move-ordering path.
#[inline(always)]
fn hist_entry(table: &[i16], i: usize) -> i32 {
    debug_assert!(i < table.len());
    unsafe { *table.get_unchecked(i) as i32 }
}

#[inline(always)]
fn pawn_row(pos: &Position) -> usize {
    (pos.pawn_hash as usize % PAWN_HIST) * 768
}

#[inline(always)]
fn capt_index(pos: &Position, mv: Move) -> usize {
    let captured = if mv.is_en_passant() {
        PAWN
    } else if mv.is_capture() {
        pos.piece_on(mv.to()) % 6
    } else {
        6 // promotion without capture
    };
    (pos.piece_on(mv.from()) * 64 + mv.to()) * 7 + captured
}

/// What the opponent's cheaper pieces attack, for ordering quiet moves:
/// squares hit by pawns, by pawns or minor pieces, and by pawns, minors or
/// rooks; our pieces standing where something cheaper hits them; and, per
/// piece type, the squares from which it would give check.
struct Danger {
    by_pawn: u64,
    by_minor: u64,
    by_rook: u64,
    threatened: u64,
    checks: [u64; 6],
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
        let mut by_rook = by_minor;
        bb = pos.pieces[ROOK] & theirs;
        while bb != 0 {
            by_rook |= rook_attacks(pop_lsb(&mut bb), occ);
        }
        let ours = pos.colors[us];
        let threatened = (pos.pieces[QUEEN] & by_rook
            | pos.pieces[ROOK] & by_minor
            | (pos.pieces[KNIGHT] | pos.pieces[BISHOP]) & by_pawn)
            & ours;
        let ksq = pos.king_sq(them);
        let (diagonal, straight) = (bishop_attacks(ksq, occ), rook_attacks(ksq, occ));
        let checks = [pawn_attacks(them, ksq), knight_attacks(ksq), diagonal, straight, diagonal | straight, 0];
        Danger { by_pawn, by_minor, by_rook, threatened, checks }
    }

    /// Ordering bonus for a quiet move of a piece of type `pt`: a direct
    /// check; taking an attacked piece out of reach of the cheaper attackers,
    /// or, for a piece not under such attack, a malus for walking into it.
    #[inline(always)]
    fn score(&self, pt: usize, from: usize, to: usize) -> i32 {
        let mut s = if self.checks[pt] & bit(to) != 0 { order_check() * danger_pct() / 100 } else { 0 };
        let cheaper = match pt {
            QUEEN => self.by_rook,
            ROOK => self.by_minor,
            KNIGHT | BISHOP => self.by_pawn,
            _ => return s,
        };
        let stake = SEE_VALUE[pt] * order_threat() / 32 * danger_pct() / 100;
        if self.threatened & bit(from) != 0 {
            if cheaper & bit(to) == 0 {
                s += stake;
            }
        } else if cheaper & bit(to) != 0 {
            s -= stake;
        }
        s
    }
}

/// Our pieces (side `us`) that something cheaper attacks.
fn threatened(pos: &Position, us: usize) -> u64 {
    let them = us ^ 1;
    let theirs = pos.colors[them];
    let ours = pos.colors[us];
    let queens = pos.pieces[QUEEN] & ours;
    let rooks = pos.pieces[ROOK] & ours;
    let minors = (pos.pieces[KNIGHT] | pos.pieces[BISHOP]) & ours;
    let occ = pos.occ();
    let pawns = pos.pieces[PAWN] & theirs;
    let by_pawn = if them == WHITE {
        ((pawns & !FILE_A) << 7) | ((pawns & !FILE_H) << 9)
    } else {
        ((pawns & !FILE_A) >> 9) | ((pawns & !FILE_H) >> 7)
    };
    let mut hit = by_pawn & (queens | rooks | minors);
    if queens | rooks != 0 {
        let mut by_minor = 0;
        let mut bb = pos.pieces[KNIGHT] & theirs;
        while bb != 0 {
            by_minor |= knight_attacks(pop_lsb(&mut bb));
        }
        bb = pos.pieces[BISHOP] & theirs;
        while bb != 0 {
            by_minor |= bishop_attacks(pop_lsb(&mut bb), occ);
        }
        hit |= by_minor & (queens | rooks);
        if queens != 0 {
            bb = pos.pieces[ROOK] & theirs;
            while bb != 0 {
                hit |= rook_attacks(pop_lsb(&mut bb), occ) & queens;
            }
        }
    }
    hit
}

/// Cell of the threat correction: which kinds of piece stand attacked by
/// something cheaper, ours and theirs, by game phase.
fn threat_cell(pos: &Position) -> usize {
    let kinds = |us: usize| {
        let hit = threatened(pos, us);
        (hit & (pos.pieces[KNIGHT] | pos.pieces[BISHOP]) != 0) as usize
            | ((hit & pos.pieces[ROOK] != 0) as usize) << 1
            | ((hit & pos.pieces[QUEEN] != 0) as usize) << 2
    };
    let phase = (pos.occ().count_ones() as usize - 1) / 4;
    ((pos.stm * 8 + phase) * 8 + kinds(pos.stm)) * 8 + kinds(pos.stm ^ 1)
}

const ST_TT: u8 = 0;
const ST_GEN_NOISY: u8 = 1;
const ST_GOOD_NOISY: u8 = 2;
const ST_KILLER: u8 = 3;
const ST_GEN_QUIET: u8 = 4;
const ST_QUIET: u8 = 5;
const ST_BAD_NOISY: u8 = 6;
const ST_DONE: u8 = 7;

/// Hands out moves one at a time, most promising first, generating each
/// class only when it is reached: hash move, winning captures, killer,
/// quiet moves by history, losing captures.
struct Picker {
    list: MoveList,
    /// Ordering score of each generated move; slots are written before use.
    scores: [std::mem::MaybeUninit<i32>; MAX_MOVES],
    cur: usize,
    end: usize,
    bad_end: usize,
    stage: u8,
    tt: Move,
    killer: Move,
    /// Quiescence mode: only captures and promotions (unless in check).
    noisy_only: bool,
    skip_quiets: bool,
    cont: [usize; 3],
    threats: u64,
    ply: usize,
    counter: Move,
    /// Moves of the piece on this square come first (64: none).
    rescue: usize,
    /// Our pieces that something cheaper attacks, once quiets are generated.
    hit: u64,
    /// Ordering score of the last quiet handed out; no later one has more.
    last: i32,
    /// Ordering score of the last quiet handed out beyond its history.
    bonus: i32,
    /// Hand out every capture in order, leaving exchange evaluation to the caller.
    unsorted_exchanges: bool,
}

impl Picker {
    fn new(tt: Move, killer: Move, noisy_only: bool, cont: [usize; 3], threats: u64) -> Picker {
        Picker {
            list: MoveList::new(),
            scores: [std::mem::MaybeUninit::uninit(); MAX_MOVES],
            cur: 0,
            end: 0,
            bad_end: 0,
            stage: ST_TT,
            tt,
            killer,
            noisy_only,
            skip_quiets: false,
            cont,
            threats,
            ply: LOW_PLY,
            counter: Move::NONE,
            rescue: 64,
            hit: 0,
            last: INF * 64,
            bonus: 0,
            unsorted_exchanges: false,
        }
    }

    #[inline(always)]
    fn score(&self, i: usize) -> i32 {
        debug_assert!(i < self.list.len);
        unsafe { self.scores.get_unchecked(i).assume_init() }
    }

    #[inline(always)]
    fn set_score(&mut self, i: usize, score: i32) {
        debug_assert!(i < self.list.len);
        unsafe { self.scores.get_unchecked_mut(i).write(score) };
    }

    /// Index of the first highest score in `cur..end`. Requires `cur < end`.
    #[inline(always)]
    fn best_index(&self) -> usize {
        // Eight scores at a time pay off only for longer lists.
        #[cfg(target_feature = "avx2")]
        if self.end - self.cur > 8 {
            return unsafe { self.best_index_avx2() };
        }
        let mut best = self.cur;
        let mut best_score = self.score(best);
        for i in self.cur + 1..self.end {
            let s = self.score(i);
            if s > best_score {
                best = i;
                best_score = s;
            }
        }
        best
    }

    #[cfg(target_feature = "avx2")]
    #[inline(always)]
    unsafe fn best_index_avx2(&self) -> usize {
        unsafe {
            use core::arch::x86_64::*;
            // Eight scores at a time: the largest value first, then the first
            // slot holding it, so ties go to the earliest move as in `best_index`.
            let p = self.scores.as_ptr().cast::<i32>();
            let lanes = _mm256_setr_epi32(0, 1, 2, 3, 4, 5, 6, 7);
            let low = _mm256_set1_epi32(i32::MIN);
            // Slots at and past `end` may be uninitialised: masked loads skip them.
            let chunk = |i: usize| {
                let live = _mm256_cmpgt_epi32(_mm256_set1_epi32((self.end - i) as i32), lanes);
                (_mm256_blendv_epi8(low, _mm256_maskload_epi32(p.add(i), live), live), live)
            };
            let mut top = low;
            let mut i = self.cur;
            while i < self.end {
                top = _mm256_max_epi32(top, chunk(i).0);
                i += 8;
            }
            let top = _mm256_max_epi32(top, _mm256_permute2x128_si256::<1>(top, top));
            let top = _mm256_max_epi32(top, _mm256_shuffle_epi32::<0b01_00_11_10>(top));
            let top = _mm256_max_epi32(top, _mm256_shuffle_epi32::<0b10_11_00_01>(top));
            let mut i = self.cur;
            loop {
                let (v, live) = chunk(i);
                let hit = _mm256_movemask_ps(_mm256_castsi256_ps(_mm256_and_si256(_mm256_cmpeq_epi32(v, top), live)));
                if hit != 0 {
                    return i + hit.trailing_zeros() as usize;
                }
                i += 8;
            }
        }
    }

    /// Move the highest-scored remaining move to the front and return it
    /// with its score. Requires `cur < end`.
    #[inline(always)]
    fn pick_best(&mut self) -> (Move, i32) {
        let best = self.best_index();
        let best_score = self.score(best);
        self.list.swap(self.cur, best);
        unsafe {
            let p = self.scores.as_mut_ptr();
            std::ptr::swap(p.add(self.cur), p.add(best));
        }
        self.cur += 1;
        (self.list.get(self.cur - 1), best_score)
    }

    /// Bring the quiet moves of the piece on `sq` forward.
    fn boost(&mut self, sq: usize) {
        self.rescue = sq;
        if self.stage == ST_QUIET {
            for i in self.cur..self.end {
                if self.list.get(i).from() == sq {
                    let s = self.score(i);
                    self.set_score(i, s + 12_000);
                }
            }
        }
    }

    fn next(&mut self, pos: &Position, w: &Worker) -> Option<Move> {
        loop {
            match self.stage {
                ST_TT => {
                    self.stage = ST_GEN_NOISY;
                    if pos.is_pseudo_legal(self.tt) {
                        return Some(self.tt);
                    }
                    self.tt = Move::NONE;
                }
                ST_GEN_NOISY => {
                    pos.gen_moves(&mut self.list, true, false);
                    for i in 0..self.list.len {
                        let m = self.list.get(i);
                        let victim = if m.is_en_passant() {
                            PAWN
                        } else if m.is_capture() {
                            pos.piece_on(m.to()) % 6
                        } else {
                            6
                        };
                        let mut s = SEE_VALUE[victim] * mvv_mul() + hist_entry(&w.capt_hist, capt_index(pos, m));
                        if m.is_promo() {
                            s += if m.promo_type() == QUEEN { 16000 } else { -30000 };
                        }
                        self.set_score(i, s);
                    }
                    self.cur = 0;
                    self.end = self.list.len;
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
                    // Captures that lose material wait until after the quiets.
                    if !self.unsorted_exchanges && !pos.see_ge(m, -score / good_see_div()) {
                        self.list.set(self.bad_end, m);
                        self.bad_end += 1;
                        continue;
                    }
                    return Some(m);
                }
                ST_KILLER => {
                    self.stage = ST_GEN_QUIET;
                    if !self.skip_quiets
                        && f_no_killer() == 0
                        && self.killer != self.tt
                        && !self.killer.is_noisy()
                        && pos.is_pseudo_legal(self.killer)
                    {
                        return Some(self.killer);
                    }
                    self.killer = Move::NONE;
                }
                ST_GEN_QUIET => {
                    if self.skip_quiets {
                        self.stage = ST_BAD_NOISY;
                        self.cur = 0;
                        continue;
                    }
                    let start = self.list.len;
                    pos.gen_moves(&mut self.list, false, true);
                    let danger = Danger::new(pos);
                    self.hit = danger.threatened;
                    for i in start..self.list.len {
                        let m = self.list.get(i);
                        let piece = pos.piece_on(m.from());
                        let mut s = w.quiet_history(pos, m, &self.cont, self.threats)
                            + danger.score(piece % 6, m.from(), m.to());
                        if f_root_nodes() != 0 && self.ply == 0 {
                            s += (w.root_nodes[m.from_to()] * 65536 / (w.nodes + 1)) as i32;
                        }
                        if f_low_ply() != 0 && self.ply < LOW_PLY {
                            s += 4 * w.low_hist[self.ply * 4096 + m.from_to()] as i32 / (1 + self.ply as i32);
                        }
                        self.set_score(i, s);
                    }
                    self.cur = start;
                    self.end = self.list.len;
                    self.stage = ST_QUIET;
                    if f_counter() != 0 && !self.counter.is_none() {
                        for i in start..self.end {
                            if self.list.get(i) == self.counter {
                                self.set_score(i, 100_000);
                            }
                        }
                    }
                    if self.rescue < 64 {
                        self.boost(self.rescue);
                    }
                }
                ST_QUIET => {
                    if self.skip_quiets || self.cur == self.end {
                        self.stage = ST_BAD_NOISY;
                        self.cur = 0;
                        continue;
                    }
                    let (m, score) = self.pick_best();
                    if m != self.tt && m != self.killer {
                        self.last = score;
                        if f_threat_lmr() != 0 {
                            self.bonus = score - w.quiet_history(pos, m, &self.cont, self.threats);
                        }
                        return Some(m);
                    }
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
        // UCI tuning can enable these tables after the workers are created.
        let optional = |enabled, size| {
            if cfg!(feature = "tune") || enabled { vec![0; size] } else { Vec::new() }
        };
        Worker {
            id,
            sh,
            main_hist: vec![0; 2 * 4 * 4096],
            pawn_hist: optional(f_pawn_hist() != 0, PAWN_HIST * 768),
            capt_hist: vec![0; 12 * 64 * 7],
            cont_hist: vec![0; 769 * 768],
            pawn_corr: vec![0; 2 * CORR_SIZE],
            nonpawn_corr: vec![0; 4 * CORR_SIZE],
            piece_corr: optional(f_piece_corr() != 0, 4 * CORR_SIZE),
            cont_corr: optional(f_cont_corr() != 0, 769 * 769),
            threat_corr: optional(f_threat_corr() != 0, THREAT_CELLS),
            low_hist: optional(f_low_ply() != 0, LOW_PLY * 4096),
            counter: vec![Move::NONE; 769],
            qs_first: false,
            qs_root: 0,
            stack: [EMPTY_STACK; MAX_PLY + SS + 4],
            nnue: Accumulators::new(),
            pv: vec![Move::NONE; PV_W * PV_W],
            pv_len: [0; PV_W + 1],
            keys: Vec::with_capacity(1024),
            root_nodes: vec![0; 4096],
            nodes: 0,
            seldepth: 0,
            root_depth: 0,
            nmp_min_ply: 0,
            root_best: Move::NONE,
            start: Instant::now(),
            hard_ms: u64::MAX,
            node_limit: u64::MAX,
            stopped: false,
            node_time: 0,
            prev_score: NO_SCORE,
            root_changes: 0.0,
            optimism: [0; 2],
            usual: std::array::from_fn(|d| d as f32 * 0.6 + 1.0),
            root_delta: 1,
            probe_kinds: 0,
            probes: Vec::new(),
            probing: false,
            no_rfp: usize::MAX,
            dice: 0x9E37_79B9_7F4A_7C15,
        }
    }

    /// Forget everything learned (new game).
    pub fn clear(&mut self) {
        self.main_hist.fill(0);
        self.pawn_hist.fill(0);
        self.capt_hist.fill(0);
        self.cont_hist.fill(if f_hist_init() != 0 { -500 } else { 0 });
        self.pawn_corr.fill(0);
        self.nonpawn_corr.fill(0);
        self.piece_corr.fill(0);
        self.cont_corr.fill(0);
        self.threat_corr.fill(0);
        self.counter.fill(Move::NONE);
        self.prev_score = NO_SCORE;
    }

    /// Static evaluation of `pos` (the position at `ply`) for the side to
    /// move: the neural network if one is loaded, otherwise the hand-written
    /// evaluation.
    #[inline(always)]
    fn evaluate(&mut self, pos: &Position, ply: usize) -> i32 {
        match nnue::network() {
            Some(net) => {
                let v = self.nnue.evaluate(net, pos, ply);
                let scale = match (pos.occ().count_ones() as usize).saturating_sub(2) / 4 {
                    0 => ev_scale0(),
                    1 => ev_scale1(),
                    2 => ev_scale2(),
                    3 => ev_scale3(),
                    4 => ev_scale4(),
                    5 => ev_scale5(),
                    6 => ev_scale6(),
                    _ => ev_scale7(),
                };
                if scale == 1024 { v } else { (v * scale / 1024).clamp(-MATE_IN_MAX + 1, MATE_IN_MAX - 1) }
            }
            None => eval::evaluate(pos),
        }
    }

    #[inline(always)]
    fn cont_rows(&self, ply: usize) -> [usize; 3] {
        let s = ply + SS;
        [self.stack[s - 1].cont * 768, self.stack[s - 2].cont * 768, self.stack[s - 4].cont * 768]
    }

    #[inline(always)]
    fn quiet_history(&self, pos: &Position, mv: Move, rows: &[usize; 3], threats: u64) -> i32 {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        let pawns = if f_pawn_hist() != 0 { hist_entry(&self.pawn_hist, pawn_row(pos) + pt) } else { 0 };
        // The weights are 16ths; at the default 16 the sum is exact.
        pawns
            + (hist_w_main() * hist_entry(&self.main_hist, main_index(pos.stm, threats, mv))
                + hist_w_one() * hist_entry(&self.cont_hist, rows[0] + pt)
                + hist_w_two() * hist_entry(&self.cont_hist, rows[1] + pt)
                + hist_w_four() * hist_entry(&self.cont_hist, rows[2] + pt))
                / 16
    }

    fn update_cont(&mut self, pos: &Position, mv: Move, rows: &[usize; 3], bonus: i32) {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        for &row in rows {
            if row != CONT_NONE * 768 {
                gravity(&mut self.cont_hist[row + pt], bonus);
            }
        }
    }

    fn update_quiet(&mut self, pos: &Position, mv: Move, rows: &[usize; 3], bonus: i32, threats: u64) {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        gravity(&mut self.main_hist[main_index(pos.stm, threats, mv)], bonus);
        if f_pawn_hist() != 0 {
            gravity(&mut self.pawn_hist[pawn_row(pos) + pt], bonus);
        }
        for &row in rows {
            if row != CONT_NONE * 768 {
                gravity(&mut self.cont_hist[row + pt], bonus);
            }
        }
    }

    /// Ask for the correction-history entries `corrected` will read at `pos`.
    #[inline(always)]
    fn prefetch_corr(&self, pos: &Position) {
        #[cfg(target_arch = "x86_64")]
        unsafe {
            use core::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
            let [p, w, b] = Self::corr_indices(pos);
            _mm_prefetch::<_MM_HINT_T0>(self.pawn_corr.as_ptr().wrapping_add(p).cast());
            _mm_prefetch::<_MM_HINT_T0>(self.nonpawn_corr.as_ptr().wrapping_add(w).cast());
            _mm_prefetch::<_MM_HINT_T0>(self.nonpawn_corr.as_ptr().wrapping_add(b).cast());
        }
        #[cfg(not(target_arch = "x86_64"))]
        let _ = pos;
    }

    #[inline(always)]
    fn corr_indices(pos: &Position) -> [usize; 3] {
        [
            pos.stm * CORR_SIZE + pos.pawn_hash as usize % CORR_SIZE,
            pos.stm * CORR_SIZE + pos.nonpawn_hash[WHITE] as usize % CORR_SIZE,
            (2 + pos.stm) * CORR_SIZE + pos.nonpawn_hash[BLACK] as usize % CORR_SIZE,
        ]
    }

    /// Static evaluation adjusted by how wrong it has recently been in
    /// positions sharing this pawn structure / piece placement.
    #[inline(always)]
    fn piece_corr_indices(pos: &Position) -> [usize; 2] {
        [
            pos.stm * CORR_SIZE + pos.minor_hash as usize % CORR_SIZE,
            (2 + pos.stm) * CORR_SIZE + pos.major_hash as usize % CORR_SIZE,
        ]
    }

    #[inline(always)]
    fn corrected(&self, pos: &Position, mut raw: i32, ply: usize, cell: usize) -> i32 {
        if f_halfmove() != 0 {
            // The fifty-move counter running up drains the winning chances.
            raw = raw * (200 - (pos.halfmove as i32).min(100)) / 200;
        }
        if f_optimism() != 0 {
            raw += self.optimism[pos.stm] * pos.occ().count_ones() as i32 / 32;
        }
        let [p, w, b] = Self::corr_indices(pos);
        let mut corr = self.pawn_corr[p] as i32 * corr_pawn()
            + (self.nonpawn_corr[w] as i32 + self.nonpawn_corr[b] as i32) * corr_nonpawn();
        if f_piece_corr() != 0 {
            let [minor, major] = Self::piece_corr_indices(pos);
            corr += (self.piece_corr[minor] as i32 + self.piece_corr[major] as i32) * corr_piece();
        }
        if f_cont_corr() != 0 {
            corr += self.cont_corr[self.cont_corr_index(ply)] as i32 * 256;
        }
        if f_threat_corr() != 0 && cell != NO_CELL {
            // Kept in 1/128 cp: what hangs moves the truth by more than 32 cp.
            corr += self.threat_corr[cell] as i32 * 512;
        }
        (raw + corr / 256 / CORR_GRAIN).clamp(-MATE_IN_MAX + 1, MATE_IN_MAX - 1)
    }

    /// Slot of the continuation correction table: the last two moves played.
    #[inline(always)]
    fn cont_corr_index(&self, ply: usize) -> usize {
        self.stack[ply + SS - 1].cont * 769 + self.stack[ply + SS - 2].cont
    }

    /// The threat cell learns from every node, also where a capture is best:
    /// that the evaluation misses what hangs is what it is there to learn.
    fn update_threat_correction(&mut self, cell: usize, diff: i32, depth: i32) {
        let e = &mut self.threat_corr[cell];
        let weight = (depth + 1).min(16);
        let target = diff.clamp(-250, 250) * 128;
        *e = ((*e as i32 * (1024 - weight) + target * weight) / 1024) as i16;
    }

    fn update_correction(&mut self, pos: &Position, diff: i32, depth: i32, ply: usize) {
        let cont = self.cont_corr_index(ply);
        let [p, w, b] = Self::corr_indices(pos);
        let weight = (depth + 1).min(corr_rate());
        let cap = corr_cap() * CORR_GRAIN;
        let target = diff.clamp(-corr_clip(), corr_clip()) * CORR_GRAIN;
        let upd = |e: &mut i16| {
            if f_corr_grav() != 0 {
                let b = (diff * depth).clamp(-cap / 4, cap / 4);
                *e += (b - *e as i32 * b.abs() / cap) as i16;
                return;
            }
            let v = (*e as i32 * (256 - weight) + target * weight) / 256;
            *e = v.clamp(-cap, cap) as i16;
        };
        upd(&mut self.pawn_corr[p]);
        upd(&mut self.nonpawn_corr[w]);
        upd(&mut self.nonpawn_corr[b]);
        if f_cont_corr() != 0 {
            upd(&mut self.cont_corr[cont]);
        }
        if f_piece_corr() != 0 {
            let [minor, major] = Self::piece_corr_indices(pos);
            upd(&mut self.piece_corr[minor]);
            upd(&mut self.piece_corr[major]);
        }
    }

    /// Facts about a node known before its evaluation (`bank::EARLY`), with
    /// the bits of `bank::NODE`.
    fn early_facts(&mut self, pos: &Position, ply: usize, cut_node: bool, tt_pv: bool, tt_move: Move) -> u64 {
        let s = ply + SS;
        let hit = threatened(pos, pos.stm);
        self.stack[s].hit = hit;
        let prev = self.stack[s - 1];
        let pieces = pos.occ().count_ones();
        1 | (tt_pv as u64) << 3
            | (cut_node as u64) << 4
            | (tt_move.is_none() as u64) << 7
            | (prev.mv.is_noisy() as u64) << 15
            | ((prev.move_count > 8) as u64) << 16
            | ((prev.reduction >= 2) as u64) << 17
            | (prev.mv.is_none() as u64) << 18
            | ((pieces <= 12) as u64) << 19
            | ((pieces >= 26) as u64) << 20
            | ((pos.pieces[QUEEN] == 0) as u64) << 21
            | ((hit != 0) as u64) << 22
            | ((threatened(pos, pos.stm ^ 1) != 0) as u64) << 23
            | ((ply & 1 == 0) as u64) << 24
    }

    /// The other facts about a node.
    #[allow(clippy::too_many_arguments)]
    fn late_facts(
        &self,
        pos: &Position,
        ply: usize,
        depth: i32,
        alpha: i32,
        beta: i32,
        improving: bool,
        static_eval: i32,
        raw_eval: i32,
        entry: Option<TTEntry>,
    ) -> u64 {
        let s = ply + SS;
        let quiet = !pos.in_check();
        let prev = &self.stack[s - 1];
        let known = quiet && prev.static_eval != NO_SCORE;
        let swing = if known { static_eval + prev.static_eval } else { 0 };
        let four = self.stack[s - 4].static_eval;
        let mut bits = (improving as u64) << 1
            | ((known && swing > 0) as u64) << 2
            | ((beta - alpha > 1) as u64) << 5
            | (!quiet as u64) << 6
            | ((swing.abs() > 130) as u64) << 12
            | ((ply as i32 >= self.root_depth) as u64) << 25
            | ((pos.halfmove >= 12) as u64) << 26
            | ((prev.double_exts > 0) as u64) << 27;
        if let Some(e) = entry {
            let scored = e.bound != BOUND_NONE;
            bits |= (e.mv.is_noisy() as u64) << 8
                | ((scored && e.depth >= depth) as u64) << 9
                | ((scored && e.score >= beta) as u64) << 10
                | ((scored && e.score <= alpha) as u64) << 11;
        }
        if quiet {
            bits |= (((static_eval - raw_eval).abs() > 12) as u64) << 13
                | ((static_eval > raw_eval) as u64) << 14
                | ((four != NO_SCORE && static_eval > four) as u64) << 28
                | ((static_eval < -150) as u64) << 29
                | ((static_eval > 150) as u64) << 30
                | ((static_eval >= beta) as u64) << 31;
        }
        bits
    }

    /// Facts about a move, in the order of `bank::MOVE`; whether it gives
    /// check (the first) is added by the caller once the move is made.
    fn move_facts(&self, pos: &Position, mv: Move, ply: usize, tried: usize, hist: i32, bad_capture: bool) -> u64 {
        let s = ply + SS;
        let (from, to, us) = (mv.from(), mv.to(), pos.stm);
        let pt = pos.piece_on(from) % 6;
        let before = self.stack[s - 2].mv;
        let again = !before.is_none() && before.to() == from;
        let king = pos.king_sq(us ^ 1);
        let distance = (file_of(to).abs_diff(file_of(king))).max(rank_of(to).abs_diff(rank_of(king)));
        let pawn = pt == PAWN;
        ((pawn as u64) << 33)
            | ((pt == KING) as u64) << 34
            | ((pt == QUEEN) as u64) << 35
            | ((pawn && relative_rank(us, to) >= 5) as u64) << 36
            | ((!pawn && pawn_attacks(us, to) & pos.pieces[PAWN] & pos.colors[us ^ 1] != 0) as u64) << 37
            | ((self.stack[s].hit & bit(from) != 0) as u64) << 38
            | ((!self.stack[s - 1].mv.is_none() && to == self.stack[s - 1].mv.to()) as u64) << 39
            | (again as u64) << 40
            | ((again && to == before.from()) as u64) << 41
            | (bad_capture as u64) << 42
            | (mv.is_noisy() as u64) << 43
            | ((mv == self.stack[s].killer) as u64) << 44
            | ((distance <= 2) as u64) << 45
            | ((hist > 8000) as u64) << 46
            | ((hist < -4000) as u64) << 47
            | ((tried < 4) as u64) << 48
            | ((tried >= 14) as u64) << 49
    }

    /// Is a piece of the side to move attacked by something cheaper, and
    /// worth at least twice `lead`? Passing then loses more than it shows.
    fn hangs(&self, pos: &Position, lead: i32) -> bool {
        let hit = threatened(pos, pos.stm);
        let worth = [QUEEN, ROOK, BISHOP, KNIGHT].iter().find(|&&pt| hit & pos.pieces[pt] != 0);
        worth.is_some_and(|&pt| SEE_VALUE[pt] > 2 * lead)
    }

    #[inline(always)]
    fn roll(&mut self) -> u64 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        self.dice.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32
    }

    /// Take a sample of this decision? More often where the tree is thin.
    #[inline(always)]
    fn sampled(&mut self, kind: u8, depth: i32) -> bool {
        if !cfg!(feature = "tune") || self.probe_kinds >> kind & 1 == 0 || self.probing {
            return false;
        }
        let every = match depth {
            ..=3 => 64,
            4..=6 => 16,
            7..=9 => 6,
            _ => 2,
        };
        self.roll() % every == 0
    }

    /// Score of a draw.
    #[inline(always)]
    fn draw(&self) -> i32 {
        if f_draw_jitter() != 0 { (self.nodes % 3) as i32 - 1 } else { 0 }
    }

    /// The quiet move that led here, one of the first tried, was refuted at once.
    fn blame_prior(&mut self, pos: &Position, ply: usize, bonus: i32) {
        let prev = self.stack[ply + SS - 1];
        if ply == 0 || prev.mv.is_none() || prev.mv.is_noisy() || prev.move_count == 0 || prev.move_count > 3 {
            return;
        }
        let pt = pos.piece_on(prev.mv.to()) * 64 + prev.mv.to();
        for row in self.cont_rows(ply - 1) {
            if row != CONT_NONE * 768 {
                gravity(&mut self.cont_hist[row + pt], -bonus);
            }
        }
    }

    fn check_stop(&mut self) {
        self.sh.nodes[self.id].store(self.nodes, Relaxed);
        if self.sh.stop.load(Relaxed) {
            self.stopped = true;
        } else if self.id == 0
            && (self.nodes >= self.node_limit
                || (self.hard_ms != u64::MAX && self.spent_ms() >= self.hard_ms))
        {
            self.sh.stop.store(true, Relaxed);
            self.stopped = true;
        }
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
    /// have occurred twice.
    fn is_draw(&self, pos: &Position, ply: usize) -> bool {
        if pos.halfmove >= 100 {
            // Checkmate delivered by the hundredth half-move still counts.
            return !pos.in_check() || pos.legal_moves().len != 0;
        }
        if pos.is_insufficient_material() {
            return true;
        }
        let n = self.keys.len();
        let limit = (pos.halfmove as usize).min(n);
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

    fn update_pv(&mut self, ply: usize, mv: Move) {
        let child = self.pv_len[ply + 1];
        self.pv[ply * PV_W] = mv;
        let (head, tail) = self.pv.split_at_mut((ply + 1) * PV_W);
        head[ply * PV_W + 1..ply * PV_W + 1 + child].copy_from_slice(&tail[..child]);
        self.pv_len[ply] = child + 1;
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
        let first = std::mem::take(&mut self.qs_first);
        self.stack[ply + SS].refuter = Move::NONE;
        if self.is_draw(pos, ply) {
            return self.draw();
        }
        if ply >= MAX_PLY - 1 {
            return if pos.in_check() { 0 } else { self.evaluate(pos, ply) };
        }
        let pv_node = beta - alpha > 1;
        let in_check = pos.in_check();

        let entry = self.sh.tt.probe(pos.hash, ply);
        let tt_pv = f_qs_ttpv() != 0 && (pv_node || entry.is_some_and(|e| e.pv));
        let mut tt_move = Move::NONE;
        if let Some(e) = entry {
            tt_move = e.mv;
            if !pv_node
                && (e.bound == BOUND_EXACT
                    || (e.bound == BOUND_LOWER && e.score >= beta)
                    || (e.bound == BOUND_UPPER && e.score <= alpha))
            {
                if e.score >= beta {
                    self.stack[ply + SS].refuter = e.mv;
                }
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
            static_eval = self.corrected(pos, raw_eval, ply, NO_CELL);
            best = static_eval;
            if let Some(e) = entry {
                if e.bound == BOUND_EXACT
                    || (e.bound == BOUND_LOWER && e.score > best)
                    || (e.bound == BOUND_UPPER && e.score < best)
                {
                    best = e.score;
                }
            }
            if f_qs_fork() != 0 && best >= beta && best < beta + 60 && threatened(pos, pos.stm).count_ones() >= 2 {
                best = beta - 1;
            }
            if best >= beta {
                if f_fh_damp() != 0 && best.abs() < MATE_IN_MAX {
                    best = (best + beta) / 2;
                }
                if entry.is_none_or(|e| e.bound == BOUND_NONE) {
                    self.sh.tt.store(pos.hash, Move::NONE, best, raw_eval, 0, BOUND_LOWER, tt_pv, ply);
                }
                return best;
            }
            alpha = alpha.max(best);
        }

        if !in_check
            && !tt_move.is_noisy()
            && (f_qs_ttquiet() == 0 || entry.is_none_or(|e| e.bound != BOUND_LOWER || e.score <= best))
        {
            tt_move = Move::NONE;
        }
        let threats = if in_check && f_threat_hist() != 0 { pos.attacks_by(pos.stm ^ 1) } else { 0 };
        let mut picker = Picker::new(tt_move, Move::NONE, true, self.cont_rows(ply), threats);
        // Out of check every capture is judged by exchange evaluation below,
        // so the picker need not do it as well.
        picker.unsorted_exchanges = !in_check && f_qs_see() != 0;
        let mut best_move = Move::NONE;
        let mut tried = 0;
        let mut futility = static_eval + qs_fut();
        if bank::on() && !in_check {
            let early = self.early_facts(pos, ply, false, false, entry.map_or(Move::NONE, |e| e.mv));
            futility += bank::term(bank::QF, early);
        }
        self.keys.push(pos.hash);
        while let Some(mv) = picker.next(pos, self) {
            if !pos.is_legal(mv) {
                continue;
            }
            let mut sample = None;
            let alpha_before = alpha;
            if cfg!(feature = "tune") && self.probe_kinds >> probe::QS & 1 != 0 && !in_check && mv.is_noisy() && !self.probing && alpha.abs() < MATE_IN_MAX && self.roll() % 24 == 0 {
                let victim = if mv.is_en_passant() { PAWN } else { pos.piece_on(mv.to()) % 6 };
                let worth = if mv.is_capture() { SEE_VALUE[victim] } else { 0 };
                let prev = self.stack[ply + SS - 1].mv;
                let see = pos.see_ge(mv, 0);
                let attacker = pos.piece_on(mv.from()) % 6;
                let bits = see as u64
                    | (pos.see_ge(mv, 100) as u64) << 1
                    | (mv.is_promo() as u64) << 2
                    | ((!prev.is_none() && prev.to() == mv.to()) as u64) << 3
                    | (pv_node as u64) << 4
                    | (prev.is_noisy() as u64) << 5
                    | ((mv == tt_move) as u64) << 6
                    | (entry.is_some() as u64) << 7
                    | (pos.see_ge(mv, 300) as u64) << 8
                    | ((threatened(pos, pos.stm) != 0) as u64) << 9
                    | ((pos.attacks_by(pos.stm ^ 1) & bit(mv.to()) == 0) as u64) << 10
                    | (attacker as u64) << 16
                    | (if mv.is_capture() { victim as u64 } else { 6 }) << 20;
                self.probing = true;
                let gain = static_eval + qs_fut() + worth;
                sample = Some((self.nodes, probe::Record {
                    kind: probe::QS,
                    depth: 0,
                    tried: tried.min(255) as u8,
                    flags: ((!mv.is_promo() && gain <= alpha) as u8) << 2 | (!see as u8) << 3,
                    margin: (static_eval - alpha).clamp(-30_000, 30_000) as i16,
                    facts: bits,
                    hist: hist_entry(&self.capt_hist, capt_index(pos, mv)),
                    extra: best - alpha,
                    spare: [worth, (ply - self.qs_root) as i32, pos.occ().count_ones() as i32],
                    ..Default::default()
                }));
            }
            if sample.is_none() && best > -MATE_IN_MAX {
                if in_check {
                    // One sound evasion found: quiet alternatives rarely matter.
                    if !mv.is_noisy() && tried >= qs_evasions() {
                        break;
                    }
                } else if mv.is_noisy() {
                    if tried >= qs_caps() {
                        break;
                    }
                    if picker.unsorted_exchanges && mv.is_promo() && mv.promo_type() != QUEEN {
                        continue;
                    }
                    // The capture cannot lift us to alpha even if it is free.
                    if !mv.is_promo() {
                        let gain = futility
                            + if mv.is_en_passant() {
                                SEE_VALUE[PAWN]
                            } else {
                                SEE_VALUE[pos.piece_on(mv.to()) % 6]
                            };
                        if gain <= alpha {
                            best = best.max(gain);
                            continue;
                        }
                        // Short of alpha by `alpha - futility`: the exchange
                        // has to win something.
                        if f_qs_fut_see() != 0 && futility <= alpha && !pos.see_ge(mv, 1) {
                            best = best.max(futility.min(alpha));
                            continue;
                        }
                    }
                    self.sh.tt.prefetch(pos.key_after(mv));
                    if !pos.see_ge(mv, qs_see_thr()) {
                        continue;
                    }
                }
            }
            let mut next = *pos;
            next.make(mv);
            self.sh.tt.prefetch(next.hash);
            self.prefetch_corr(&next);
            self.nnue.push(ply + 1, pos, mv);
            self.stack[ply + SS].mv = mv;
            self.stack[ply + SS].cont = pos.piece_on(mv.from()) * 64 + mv.to();
            tried += 1;
            let score = -self.qsearch(&next, -beta, -alpha, ply + 1);
            if self.stopped {
                self.keys.pop();
                return 0;
            }
            if let Some((start, mut record)) = sample {
                self.probing = false;
                record.flags |= 2 * (score > alpha_before) as u8;
                record.nodes_full = (self.nodes - start) as u32;
                record.facts |= (next.in_check() as u64) << 11;
                self.probes.push(record);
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
                        self.stack[ply + SS].refuter = mv;
                        break;
                    }
                }
            }
        }
        if f_qs_checks() != 0 && first && !in_check && best < beta && best > -MATE_IN_MAX {
            let checks = Danger::new(pos).checks;
            let mut list = MoveList::new();
            pos.gen_moves(&mut list, false, true);
            let mut given = 0;
            for &mv in list.as_slice() {
                let pt = pos.piece_on(mv.from()) % 6;
                if checks[pt] & bit(mv.to()) == 0 || !pos.is_legal(mv) || !pos.see_ge(mv, 0) {
                    continue;
                }
                let mut next = *pos;
                next.make(mv);
                self.sh.tt.prefetch(next.hash);
                self.nnue.push(ply + 1, pos, mv);
                self.stack[ply + SS].mv = mv;
                self.stack[ply + SS].cont = pos.piece_on(mv.from()) * 64 + mv.to();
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
                given += 1;
                if given >= 3 {
                    break;
                }
            }
        }
        self.keys.pop();

        if in_check && tried == 0 {
            return -MATE + ply as i32;
        }
        if f_fh_damp() != 0 && best >= beta && best.abs() < MATE_IN_MAX && beta.abs() < MATE_IN_MAX {
            best = (best + beta) / 2;
        }
        let bound = if best >= beta {
            BOUND_LOWER
        } else if f_qs_exact() != 0 && pv_node && !best_move.is_none() {
            BOUND_EXACT
        } else {
            BOUND_UPPER
        };
        self.sh.tt.store(pos.hash, best_move, best, raw_eval, 0, bound, tt_pv, ply);
        best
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
            self.qs_first = f_qs_checks() != 0;
            self.qs_root = ply;
            return self.qsearch(pos, alpha, beta, ply);
        }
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
        let pv_node = beta - alpha > 1;
        let in_check = pos.in_check();
        let s = ply + SS;

        if self.stack[s].excluded.is_none() {
            self.stack[s].refuter = Move::NONE;
        }
        if !root {
            if self.is_draw(pos, ply) {
                return self.draw();
            }
            if ply >= MAX_PLY - 1 {
                return if in_check { 0 } else { self.evaluate(pos, ply) };
            }
            // No line from here can beat a mate already found closer to the root.
            alpha = alpha.max(-MATE + ply as i32);
            beta = beta.min(MATE - ply as i32 - 1);
            if alpha >= beta {
                return alpha;
            }
        }

        let excluded = self.stack[s].excluded;
        let entry = if excluded.is_none() { self.sh.tt.probe(pos.hash, ply) } else { None };
        let tt_move = entry.map_or(Move::NONE, |e| e.mv);
        let mut tt_pv = pv_node || entry.is_some_and(|e| e.pv);
        self.stack[s].tt_pv = tt_pv;
        if let Some(e) = entry {
            if !pv_node
                && e.depth >= depth
                && (f_tt_cutnode() == 0 || depth > 5 || cut_node == (e.score >= beta))
                && (pos.halfmove as i32) < cut_hm()
                && (e.bound == BOUND_EXACT
                    || (e.bound == BOUND_LOWER && e.score >= beta)
                    || (e.bound == BOUND_UPPER && e.score <= alpha))
            {
                if e.score >= beta {
                    self.stack[s].refuter = e.mv;
                    let bonus = (hist_mult() * depth - hist_sub()).min(hist_max());
                    if f_ttcut_hist() != 0 && !e.mv.is_none() && !e.mv.is_noisy() && pos.is_pseudo_legal(e.mv) {
                        let threats = if f_threat_hist() != 0 { pos.attacks_by(pos.stm ^ 1) } else { 0 };
                        let rows = self.cont_rows(ply);
                        self.update_quiet(pos, e.mv, &rows, bonus / 2, threats);
                    }
                    if f_ttcut_prior() != 0 {
                        self.blame_prior(pos, ply, bonus / 2);
                    }
                }
                return e.score;
            }
        }

        let cell = if f_threat_corr() != 0 && !in_check { threat_cell(pos) } else { NO_CELL };
        // Static evaluation, and a sharper estimate when the table has one.
        let mut early = 0;
        let (raw_eval, static_eval, mut eval);
        if in_check {
            raw_eval = NO_SCORE;
            static_eval = NO_SCORE;
            eval = NO_SCORE;
        } else {
            raw_eval = match entry {
                Some(e) if e.eval != NO_SCORE => e.eval,
                _ => {
                    let raw = self.evaluate(pos, ply);
                    // Keep it at once: a node cut before its end and visited
                    // again then skips the network.
                    if excluded.is_none() {
                        self.sh.tt.store(pos.hash, Move::NONE, NO_SCORE, raw, 0, BOUND_NONE, tt_pv, ply);
                    }
                    raw
                }
            };
            static_eval = self.corrected(pos, raw_eval, ply, cell) + if bank::on() {
                early = self.early_facts(pos, ply, cut_node, tt_pv, tt_move);
                bank::term(bank::EV, early)
            } else {
                0
            };
            eval = static_eval;
            if let Some(e) = entry {
                if e.bound == BOUND_EXACT
                    || (e.bound == BOUND_LOWER && e.score > eval)
                    || (e.bound == BOUND_UPPER && e.score < eval)
                {
                    eval = e.score;
                }
            }
        }
        self.stack[s].static_eval = static_eval;
        if f_hindsight() != 0 && !in_check && excluded.is_none() && self.stack[s - 1].static_eval != NO_SCORE {
            // Our evaluation plus the mover's own before its move: above zero,
            // the move into this node made things worse for the mover.
            let worsened = static_eval + self.stack[s - 1].static_eval;
            let prior = self.stack[s - 1].reduction;
            if prior >= 3 && worsened <= 0 {
                depth += 1;
            } else if prior >= 2 && depth >= 2 && worsened > 175 {
                depth -= 1;
            }
        }
        // Is our position getting better compared with two plies ago?
        let improving = !in_check && {
            let prev = if self.stack[s - 2].static_eval != NO_SCORE {
                self.stack[s - 2].static_eval
            } else {
                self.stack[s - 4].static_eval
            };
            prev == NO_SCORE || (if f_improving_tt() != 0 { eval } else { static_eval }) > prev
        };
        if f_killer_keep() == 0 {
            self.stack[s + 1].killer = Move::NONE;
        }
        self.stack[s + 1].excluded = Move::NONE;
        self.stack[s].double_exts = if root { 0 } else { self.stack[s - 1].double_exts };
        self.stack[s + 2].cutoffs = 0;

        // A quiet move after which the evaluation swung towards the mover was
        // probably a good one, whatever the search later says.
        if !in_check && !root && excluded.is_none() && (f_evalhist_once() == 0 || entry.is_none()) {
            let prev = self.stack[s - 1];
            if !prev.mv.is_none() && !prev.mv.is_noisy() && prev.static_eval != NO_SCORE {
                let swing = prev.static_eval + static_eval - 24 * (f_tempo_hist() != 0) as i32;
                let bonus = (-evhist_mul() * swing).clamp(-evhist_max(), evhist_max());
                gravity(&mut self.main_hist[main_index(pos.stm ^ 1, prev.threats, prev.mv)], bonus);
            }
        }

        // Facts for the feature bank (bank.rs); none in a normal build.
        let facts = if bank::on() {
            if early == 0 {
                early = self.early_facts(pos, ply, cut_node, tt_pv, tt_move);
            }
            early | self.late_facts(pos, ply, depth, alpha, beta, improving, static_eval, raw_eval, entry)
        } else {
            0
        };

        // Our piece that the last refutation seen here would take (64: none).
        let mut aimed = 64usize;
        if !pv_node && !in_check && excluded.is_none() {
            // Reverse futility: so far ahead that a shallow search will not change it.
            if depth <= 14 && eval > beta && eval < MATE_IN_MAX && beta > -MATE_IN_MAX && self.sampled(probe::RFP, depth) {
                self.probing = true;
                self.no_rfp = ply;
                let before = self.nodes;
                let v = self.search(pos, beta - 1, beta, depth, ply, cut_node);
                self.no_rfp = usize::MAX;
                self.probing = false;
                if self.stopped {
                    return 0;
                }
                self.probes.push(probe::Record {
                    kind: probe::RFP,
                    depth: depth as u8,
                    flags: 2 * (v >= beta) as u8,
                    margin: (eval - beta).min(30_000) as i16,
                    facts,
                    nodes_full: (self.nodes - before) as u32,
                    extra: static_eval - beta,
                    spare: [v - beta, 0, 0],
                    ..Default::default()
                });
            }
            let no_rfp = std::mem::replace(&mut self.no_rfp, usize::MAX) == ply;
            let mut margin = rfp_margin() * (depth - improving as i32);
            if f_rfp_worse() != 0 {
                // Both sides' evaluations add up to what the opponent's last
                // move gave away.
                let before = self.stack[s - 1].static_eval;
                margin -= 20 * (before != NO_SCORE && static_eval + before > 0) as i32;
            }
            margin = margin.max(rfp_floor()) + bank::term(bank::RFP, facts);
            if f_corr_margin() != 0 {
                margin += (static_eval - raw_eval).abs() / 2;
            }
            if f_rfp_verify() != 0
                && depth > rfp_depth()
                && depth <= rfp_depth() + 4
                && !tt_pv
                && eval - margin >= beta
                && eval < MATE_IN_MAX
                && beta > -MATE_IN_MAX
            {
                let score = self.qsearch(pos, beta - 1, beta, ply);
                if self.stopped {
                    return 0;
                }
                if score >= beta {
                    return (score + beta) / 2;
                }
            }
            if f_rfp_deep() != 0 && depth > 8 {
                margin += 8 * (depth - 8) * (depth - 8);
            }
            if f_rfp_fit() != 0 {
                // What sampled searches say: the odds that the node falls
                // below beta after all hang on the lead in centipawns and on
                // these facts, and not on the depth.
                let before = self.stack[s - 1];
                let scored = entry.filter(|e| e.bound != BOUND_NONE);
                let mut need = rfp_fit_base();
                need += 69 * scored.is_some_and(|e| e.score <= alpha) as i32;
                need += 24 * scored.is_some_and(|e| e.score >= beta) as i32;
                need += 20 * scored.is_some_and(|e| e.depth >= depth) as i32;
                need += 48 * tt_move.is_none() as i32 - 26 * tt_noisy_move(tt_move) as i32;
                need += 22 * tt_pv as i32 + 21 * (before.double_exts > 0) as i32;
                need += 15 * ((static_eval - raw_eval).abs() > 12) as i32 - 31 * (static_eval > raw_eval) as i32;
                need -= 58 * cut_node as i32 + 30 * improving as i32;
                need -= 48 * (before.move_count > 8) as i32 + 30 * (before.reduction >= 2) as i32;
                need -= 17 * (pos.occ().count_ones() >= 26) as i32;
                if !no_rfp && depth <= 12 && eval - beta >= need.max(8) && eval < MATE_IN_MAX && beta > -MATE_IN_MAX {
                    return (eval + beta) / 2;
                }
            }
            if !no_rfp
                && f_rfp_fit() == 0
                && depth <= if f_rfp_deep() != 0 { 12 } else { rfp_depth() }
                && (f_rfp_ttq() == 0 || tt_move.is_none() || tt_move.is_noisy())
                && (f_rfp_ttpv() == 0 || !tt_pv)
                && eval - margin >= beta
                && eval < MATE_IN_MAX
                && beta > -MATE_IN_MAX
                && (f_rfp_fork() == 0
                    || eval - margin - rfp_margin() >= beta
                    || threatened(pos, pos.stm).count_ones() < 2)
            {
                return if rfp_ret() == 50 { (eval + beta) / 2 } else { beta + (eval - beta) * rfp_ret() / 100 };
            }
            if f_razor_deep() != 0
                && depth > razor_depth()
                && eval < alpha - 400 - 220 * depth * depth
                && alpha < MATE_IN_MAX
            {
                return self.qsearch(pos, alpha, beta, ply);
            }

            // Razoring: so far behind that only tactics could help.
            if depth <= razor_depth() && eval + razor_margin() * depth < alpha && alpha < MATE_IN_MAX {
                let score = self.qsearch(pos, alpha, alpha + 1, ply);
                if score <= alpha {
                    return score;
                }
            }

            // Null move: if passing still beats beta, the position is too good.
            if depth >= 3
                && (f_nmp_cut() == 0 || cut_node)
                && eval >= beta
                && static_eval >= beta - nmp_margin_depth() * depth + nmp_margin_base() + bank::term(bank::NMP, facts)
                && !self.stack[s - 1].mv.is_none()
                && pos.has_non_pawn_material(pos.stm)
                && ply >= self.nmp_min_ply
                && beta > -MATE_IN_MAX
                && (f_nmp_hang() == 0 || !self.hangs(pos, eval - beta))
            {
                let r = nmp_base() + depth * nmp_slope() / 1020 + ((eval - beta) / nmp_eval_div()).min(nmp_eval_cap())
                    + (f_nmp_improve() != 0 && improving) as i32;
                let mut next = *pos;
                next.make_null();
                self.sh.tt.prefetch(next.hash);
                self.nnue.push_null(ply + 1);
                self.stack[s].mv = Move::NONE;
                self.stack[s].cont = CONT_NONE;
                self.keys.push(pos.hash);
                let mut score = -self.search(&next, -beta, -beta + 1, depth - r, ply + 1, !cut_node);
                self.keys.pop();
                if self.stopped {
                    return 0;
                }
                if score < beta && f_null_threat() != 0 {
                    let threat = self.stack[s + 1].refuter;
                    if threat.is_capture() && !threat.is_en_passant() {
                        aimed = threat.to();
                    }
                }
                if score >= beta {
                    if score >= MATE_IN_MAX {
                        score = beta;
                    }
                    if depth < nmp_verify() || self.nmp_min_ply != 0 {
                        return score;
                    }
                    // Deep nodes: confirm with a real search, null move disabled,
                    // to guard against zugzwang.
                    self.nmp_min_ply = ply + 3 * (depth - r) as usize / 4;
                    let verified = self.search(pos, beta - 1, beta, depth - r, ply, false);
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
            let pc_beta = beta + probcut_margin() - 55 * (f_probcut_imp() != 0 && improving) as i32
                + bank::term(bank::PC, facts);
            if depth >= probcut_depth()
                && beta.abs() < MATE_IN_MAX
                && !entry.is_some_and(|e| e.depth >= depth - 3 && e.score < pc_beta)
            {
                let tt_noisy = if tt_move.is_noisy() { tt_move } else { Move::NONE };
                let mut picker = Picker::new(tt_noisy, Move::NONE, true, self.cont_rows(ply), 0);
                self.keys.push(pos.hash);
                while let Some(mv) = picker.next(pos, self) {
                    if !pos.is_legal(mv) || !pos.see_ge(mv, pc_beta - static_eval) {
                        continue;
                    }
                    let mut next = *pos;
                    next.make(mv);
                    self.sh.tt.prefetch(next.hash);
                    self.nnue.push(ply + 1, pos, mv);
                    self.stack[s].mv = mv;
                    self.stack[s].cont = pos.piece_on(mv.from()) * 64 + mv.to();
                    self.stack[s].move_count = 0;
                    self.stack[s].captured = 6;
                    let mut score = -self.qsearch(&next, -pc_beta, -pc_beta + 1, ply + 1);
                    if score >= pc_beta {
                        score = -self.search(&next, -pc_beta, -pc_beta + 1, depth - probcut_red(), ply + 1, !cut_node);
                    }
                    if self.stopped {
                        self.keys.pop();
                        return 0;
                    }
                    if score >= pc_beta {
                        self.keys.pop();
                        self.sh.tt.store(pos.hash, mv, score, raw_eval, depth - 3, BOUND_LOWER, tt_pv, ply);
                        return score;
                    }
                }
                self.keys.pop();
            }
        }

        // No hash move at a node expected to matter: search shallower first.
        if depth >= iir_depth()
            && (tt_move.is_none() || (f_iir_tt() != 0 && depth >= 7 && entry.is_some_and(|e| e.depth + 4 < depth)))
            && (pv_node || cut_node)
            && excluded.is_none()
        {
            depth -= 1 + (f_iir_pv2() != 0 && pv_node && depth >= 8) as i32;
        }

        // The table already proved, at almost this depth, a score far above beta.
        if f_small_probcut() != 0 && !pv_node && excluded.is_none() && beta.abs() < MATE_IN_MAX {
            let far = beta + 300;
            if entry.is_some_and(|e| {
                (e.bound == BOUND_LOWER || e.bound == BOUND_EXACT)
                    && e.depth >= depth - 4
                    && e.score >= far
                    && e.score < MATE_IN_MAX
            }) {
                return far;
            }
        }
        if f_small_probfail() != 0 && !pv_node && excluded.is_none() && alpha.abs() < MATE_IN_MAX {
            let far = alpha - 300;
            if entry.is_some_and(|e| {
                (e.bound == BOUND_UPPER || e.bound == BOUND_EXACT)
                    && e.depth >= depth - 4
                    && e.score <= far
                    && e.score > -MATE_IN_MAX
            }) {
                return far;
            }
        }

        let rows = self.cont_rows(ply);
        let threats = if f_threat_hist() != 0 { pos.attacks_by(pos.stm ^ 1) } else { 0 };
        self.stack[s].threats = threats;
        let mut picker = Picker::new(tt_move, self.stack[s].killer, false, rows, threats);
        if f_low_ply() != 0 || f_root_nodes() != 0 {
            picker.ply = ply;
        }
        if f_counter() != 0 && self.stack[s - 1].cont != CONT_NONE {
            picker.counter = self.counter[self.stack[s - 1].cont];
        }
        if f_refute_order() != 0 {
            picker.rescue = aimed;
        }
        let first_alpha = alpha;
        let mut tt_failed = false;
        let mut futile = false;
        let entered = self.nodes;
        // Nodes the first move took against the usual for its depth (log).
        let mut first_effort = 0f32;
        // Percent added to the number of quiets tried before the rest are skipped.
        let lmp_more = bank::term(bank::LMP, facts);
        let gate = f_quiet_gate() != 0;
        let mut gate_at = (INF, 0);
        let mut best_score = -INF;
        let mut best_move = Move::NONE;
        let mut tried = 0usize;
        let mut quiets = [Move::NONE; 64];
        let mut noisies = [Move::NONE; 32];
        let (mut n_quiets, mut n_noisies) = (0, 0);
        let tt_noisy = tt_move.is_noisy();

        self.keys.push(pos.hash);
        while let Some(mv) = picker.next(pos, self) {
            if mv == excluded || !pos.is_legal(mv) {
                continue;
            }
            self.sh.tt.prefetch(pos.key_after(mv));
            let quiet = !mv.is_noisy();
            let hist = if quiet {
                let threat = if f_threat_lmr() != 0 { std::mem::take(&mut picker.bonus) / 4 } else { 0 };
                self.quiet_history(pos, mv, &rows, threats) + threat
            } else {
                hist_entry(&self.capt_hist, capt_index(pos, mv))
            };

            let move_facts = if facts != 0 {
                let effort = ((self.nodes - entered + 1) as f32).ln() - self.usual[depth.clamp(0, 63) as usize];
                let gap = if in_check || best_score.abs() >= MATE_IN_MAX { 0 } else { best_score - static_eval };
                facts
                    | self.move_facts(pos, mv, ply, tried, hist, picker.stage == ST_BAD_NOISY)
                    | ((gap < -60) as u64) << 50
                    | ((gap > 60) as u64) << 51
                    | ((effort > 0.7) as u64) << 52
                    | ((pv_node && (beta - alpha) * 4 < self.root_delta) as u64) << 53
                    | ((quiet && !pos.see_ge(mv, 0)) as u64) << 54
                    | ((pos.halfmove == 0) as u64) << 55
                    | ((first_effort > 0.0) as u64) << 56
            } else {
                0
            };

            // Shallow pruning of moves that are unlikely to matter.
            let mut sample = None;
            let alpha_before = alpha;
            if quiet
                && !root
                && depth <= 14
                && best_score > -MATE_IN_MAX
                && alpha.abs() < MATE_IN_MAX
                && pos.has_non_pawn_material(pos.stm)
                && self.sampled(probe::QUIET, depth)
            {
                let lmr_depth = (depth - lmr(true, depth, tried)).max(0);
                let limit = (lmp_base() + depth * depth) * lmp_mul() / 100 / (2 - improving as i32);
                let gap = if in_check { 0 } else { static_eval - alpha };
                let estimate = gap + fut_base() + fut_mult() * lmr_depth;
                let flags = ((tried as i32 >= limit) as u8) << 2
                    | ((!in_check && lmr_depth <= fut_depth() && estimate <= 0) as u8) << 3
                    | ((lmr_depth <= hist_prune_depth() && hist < -hist_prune() * depth) as u8) << 4
                    | ((lmr_depth <= see_quiet_depth() && !pos.see_ge(mv, -see_quiet() * lmr_depth * lmr_depth)) as u8) << 5;
                self.probing = true;
                sample = Some((self.nodes, probe::Record {
                    kind: probe::QUIET,
                    depth: depth as u8,
                    tried: tried.min(255) as u8,
                    flags,
                    short: lmr_depth as u8,
                    full: limit.min(255) as u8,
                    margin: gap.clamp(-30_000, 30_000) as i16,
                    facts: move_facts,
                    hist,
                    ..Default::default()
                }));
            }
            let visit_all = cfg!(feature = "tune") && self.probe_kinds >> probe::QUIET & 1 != 0;
            if sample.is_none() && !root && best_score > -MATE_IN_MAX && pos.has_non_pawn_material(pos.stm) {
                let mut lmr_depth = (depth - lmr(true, depth, tried)).max(0);
                if f_lmrd_hist() != 0 && quiet {
                    lmr_depth = (lmr_depth + hist / lmr_hist_quiet()).max(0);
                }
                if quiet && gate {
                    if gate_at.0 != alpha {
                        let gap = if in_check { gate_check() } else { gate_gap(static_eval - alpha, depth) };
                        let node = gate_pv() * pv_node as i32 + gate_cut() * cut_node as i32 + gate_imp() * improving as i32;
                        gate_at = (alpha, gap + node + gate_shift() + gate_tilt() * (depth - 5));
                    }
                    let place = GATE[depth.min(GATE_DEPTH) as usize][tried.min(63)].load(Relaxed) + gate_at.1;
                    let h = hist.clamp(-24_000, 24_000);
                    let mut chance = place + h * gate_hist() / 8192 + h.min(0) * gate_hist_neg() / 8192;
                    let known = f_gate_hit() != 0 && picker.hit != 0;
                    if known {
                        chance += if picker.hit & bit(mv.from()) != 0 { 700 } else { -1500 };
                    }
                    if chance < 0 {
                        // Later quiets are ordered by history, with a little
                        // for checks and attacked pieces: none has more.
                        let h = picker.last.min(24_000);
                        let best_left = place + h * gate_hist() / 8192 + h.min(0) * gate_hist_neg() / 8192;
                        picker.skip_quiets = best_left + 700 * (known as i32) < 0 && !visit_all;
                        continue;
                    }
                    if chance < gate_see()
                        && lmr_depth <= see_quiet_depth()
                        && !pos.see_ge(mv, -see_quiet() * lmr_depth * lmr_depth)
                    {
                        continue;
                    }
                } else if quiet {
                    let lmp_more = lmp_more + 50 * (f_lmp_pv() != 0 && pv_node) as i32;
                    if tried as i32 >= (lmp_base() + depth * depth) * (lmp_mul() + lmp_more).max(20) / 100 / (2 - improving as i32) {
                        picker.skip_quiets = !visit_all;
                        continue;
                    }
                    let mut estimate = static_eval + fut_base() + fut_mult() * lmr_depth + bank::term(bank::FUT, move_facts);
                    if f_fut_hist() != 0 {
                        estimate += (hist / 128).clamp(-100, 100);
                    }
                    if f_corr_margin() != 0 && !in_check {
                        estimate += (static_eval - raw_eval).abs() / 2;
                    }
                    if !in_check && lmr_depth <= fut_depth() && (futile || estimate <= alpha) && alpha < MATE_IN_MAX {
                        if f_fut_best() != 0 && estimate <= alpha {
                            best_score = best_score.max(estimate);
                        }
                        if f_fut_skip() != 0 {
                            continue;
                        }
                        if f_fut_check() == 0 {
                            picker.skip_quiets = !visit_all;
                            continue;
                        }
                        // Direct checks stay in; the rest of the quiets go.
                        futile = true;
                        let (from, to) = (mv.from(), mv.to());
                        let pt = pos.piece_on(from) % 6;
                        let attacks = if pt == PAWN {
                            pawn_attacks(pos.stm, to)
                        } else {
                            piece_attacks(pt, to, pos.occ() ^ bit(from))
                        };
                        if attacks & bit(pos.king_sq(pos.stm ^ 1)) == 0 {
                            continue;
                        }
                    }
                    if lmr_depth <= hist_prune_depth() && hist < -hist_prune() * depth {
                        continue;
                    }
                    if lmr_depth <= see_quiet_depth() && !pos.see_ge(mv, -see_quiet() * lmr_depth * lmr_depth) {
                        continue;
                    }
                } else {
                    // A capture that cannot come near alpha even if it wins the piece.
                    let lmr_depth = (depth - lmr(false, depth, tried)).max(0);
                    if f_capt_fut() != 0 && !in_check && lmr_depth <= 6 && !mv.is_promo() && alpha < MATE_IN_MAX {
                        let victim = if mv.is_en_passant() { PAWN } else { pos.piece_on(mv.to()) % 6 };
                        if static_eval + 250 + 200 * lmr_depth + SEE_VALUE[victim] + hist / 8 <= alpha {
                            continue;
                        }
                    }
                    let mut allowed = see_noisy() * depth;
                    if f_see_hist() != 0 {
                        allowed = (allowed + hist / 32).max(0);
                    }
                    if depth <= see_noisy_depth() && !pos.see_ge(mv, -allowed) {
                        continue;
                    }
                }
            }

            // Singular extension: if the hash move is much better than every
            // alternative, search it deeper.
            let mut ext = 0;
            if !root
                && depth >= se_depth()
                && mv == tt_move
                && excluded.is_none()
                && (ply as i32) < self.root_depth * 2
            {
                let e = entry.unwrap();
                if e.depth >= depth - se_tt_depth() && e.bound != BOUND_UPPER && e.score.abs() < MATE_IN_MAX {
                    let wide = 20 * (f_se_ttpv() != 0 && tt_pv && !pv_node) as i32;
                    let wide = wide + bank::term(bank::SE, facts);
                    let s_beta = e.score - depth * (se_margin() + wide).max(1) / 16;
                    self.stack[s].excluded = mv;
                    self.keys.pop();
                    let score = self.search(pos, s_beta - 1, s_beta, (depth - 1) * se_frac() / 1024, ply, cut_node);
                    self.keys.push(pos.hash);
                    self.stack[s].excluded = Move::NONE;
                    if self.stopped {
                        self.keys.pop();
                        return 0;
                    }
                    if score < s_beta {
                        ext = 1;
                        if !pv_node && score < s_beta - se_double() && self.stack[s].double_exts <= 8 {
                            ext = 2 + (quiet && score < s_beta - se_triple()) as i32;
                            self.stack[s].double_exts += 1;
                        } else if f_se_pv() != 0
                            && pv_node
                            && score < s_beta - se_double() - 150
                            && self.stack[s].double_exts <= 8
                        {
                            ext = 2;
                            self.stack[s].double_exts += 1;
                        }
                    } else if s_beta >= beta {
                        // Even without the hash move something beats beta.
                        self.keys.pop();
                        return if f_se_mc_ret() != 0 { (s_beta + beta) / 2 } else { s_beta };
                    } else if e.score >= beta {
                        ext = -se_neg_beta();
                    } else if cut_node {
                        ext = -se_neg_cut();
                    } else if e.score <= alpha {
                        ext = -1;
                    }
                }
            } else if f_ldse() != 0
                && !root
                && depth < se_depth()
                && mv == tt_move
                && excluded.is_none()
                && !in_check
                && static_eval <= alpha - 25
                && (ply as i32) < self.root_depth * 2
                && entry.is_some_and(|e| e.bound == BOUND_LOWER && e.depth >= depth - 3)
            {
                // Too shallow for the singular test, but the table says this
                // move beats what the evaluation expects: look one ply further.
                ext = 1;
            }
            if f_recap_ext() != 0
                && ext == 0
                && pv_node
                && !root
                && mv == tt_move
                && mv.is_capture()
                && self.stack[s - 1].mv.is_capture()
                && mv.to() == self.stack[s - 1].mv.to()
                && (ply as i32) < self.root_depth * 2
            {
                ext = 1;
            }

            if ext == 0 && !root && (ply as i32) < self.root_depth * 2 {
                if f_one_reply() != 0 && in_check && tried == 0 && pos.legal_moves().len == 1 {
                    ext = 1;
                } else if f_pawn7_ext() != 0
                    && pos.piece_on(mv.from()) % 6 == PAWN
                    && relative_rank(pos.stm, mv.to()) == 6
                    && pos.see_ge(mv, 0)
                {
                    ext = 1;
                }
            }
            let mut next = *pos;
            next.make(mv);
            if f_check_ext() != 0
                && ext == 0
                && !root
                && depth <= 5
                && next.in_check()
                && (ply as i32) < self.root_depth * 2
                && pos.see_ge(mv, 0)
            {
                ext = 1;
            }
            self.prefetch_corr(&next);
            self.nnue.push(ply + 1, pos, mv);
            self.stack[s].mv = mv;
            self.stack[s].cont = pos.piece_on(mv.from()) * 64 + mv.to();
            tried += 1;
            self.stack[s].move_count = tried as i32;
            if f_prior_capt() != 0 {
                self.stack[s].captured = if quiet { 6 } else { capt_index(pos, mv) % 7 };
            }
            let nodes_before = self.nodes;
            let mut new_depth = depth - 1 + ext;
            let mut score = 0;

            // Late move reductions: later moves get a shallower look first.
            let full_window = pv_node && tried == 1;
            if depth >= lmr_min_depth() && tried > 1 + (root || f_lmr_one_more() != 0) as usize {
                // In 1/1024 ply, so each term can be weighed finely by tuning;
                // the default weights are whole plies, as before.
                let mut r = if f_lmr_frac() != 0 { lmr_fine(quiet, depth, tried) } else { lmr(quiet, depth, tried) * 1024 };
                r += lmr_w_improving() * !improving as i32;
                r += lmr_w_cut() * cut_node as i32;
                r -= lmr_w_pv() * pv_node as i32;
                r -= lmr_w_ttpv() * tt_pv as i32;
                r -= lmr_w_check() * next.in_check() as i32;
                r += lmr_w_tt_noisy() * (quiet && tt_noisy) as i32;
                // The ply below has failed high more than three times since
                // the node above this one began: this move is likely refuted too.
                r += lmr_w_cutoffs() * (self.stack[s + 1].cutoffs > cutoffs_min()) as i32;
                let per_ply = if quiet { lmr_hist_quiet() } else { lmr_hist_noisy() };
                r -= if f_lmr_frac() != 0 { hist * 64 / (per_ply / 16) } else { (hist / per_ply) * 1024 };
                r += 1024 * (f_lmr_nott() != 0 && cut_node && tt_move.is_none()) as i32;
                r += bank::term(bank::LMR, move_facts | (facts != 0 && next.in_check()) as u64 * bit(32));
                r -= 1024 * (f_lmr_root() != 0 && root) as i32;
                if f_refute_lmr() != 0 && aimed < 64 {
                    if mv.from() == aimed {
                        r -= 1024;
                    } else if quiet && !next.in_check() {
                        r += 700;
                    }
                }
                r -= 768 * (f_tt_failed() != 0 && tt_failed) as i32;
                // Each of these four is centred on zero by how often it applies.
                if f_fit_loses() != 0 && quiet {
                    r += 1000 * !pos.see_ge(mv, 0) as i32 - 89;
                }
                if f_fit_hit() != 0 && quiet {
                    let saves = picker.hit & bit(mv.from()) != 0;
                    r += if saves { -200 } else { 900 * (picker.hit != 0) as i32 } - 133;
                }
                if f_fit_back() != 0 && quiet {
                    let before = self.stack[s - 2].mv;
                    let last = self.stack[s - 1].mv;
                    r += 370 * (!before.is_none() && before.to() == mv.from() && before.from() == mv.to()) as i32;
                    r += 500
                        * (pos.piece_on(mv.from()) % 6 != PAWN
                            && pawn_attacks(pos.stm, mv.to()) & pos.pieces[PAWN] & pos.colors[pos.stm ^ 1] != 0)
                            as i32;
                    r -= 550 * (!last.is_none() && mv.to() == last.to()) as i32 + 29;
                }
                if f_fit_sib() != 0 && quiet && !in_check && best_score.abs() < MATE_IN_MAX {
                    let gap = best_score - static_eval;
                    r += 880 * (gap > 60) as i32 + 540 * (gap < -60) as i32 - 295;
                }
                if f_capt_victim() != 0 && mv.is_capture() && !mv.is_en_passant() {
                    r -= SEE_VALUE[pos.piece_on(mv.to()) % 6];
                }
                r += 512 * (f_lmr_all() != 0 && !pv_node && !cut_node) as i32;
                if f_corr_lmr() != 0 && !in_check {
                    r -= (static_eval - raw_eval).abs().min(128) * 16;
                }
                if f_volatile() != 0 && !in_check && self.stack[s - 1].static_eval != NO_SCORE {
                    r -= 512 * ((static_eval + self.stack[s - 1].static_eval).abs() > 130) as i32;
                }
                if f_lmr_eval() != 0 && !in_check && alpha.abs() < MATE_IN_MAX {
                    r += (alpha - static_eval).clamp(-150, 300) * 1024 / 300;
                }
                if f_lmr_ttval() != 0 && tt_pv {
                    r -= 1024 * entry.is_some_and(|e| e.score > alpha && e.bound != BOUND_NONE) as i32;
                }
                // Back to whole plies: a leftover fraction f of a ply counts
                // as one more with chance f, drawn from the child's hash, so
                // a weight between whole plies has the effect its value says.
                // Plain division made each weight a step function (any
                // `lmr_w_cut` from 2048 to 3071 gave one search, 1024 to 2047
                // another), on which the tuner sees no slope. With whole-ply
                // weights, the defaults, the result is that of plain division.
                if self.sampled(probe::LMR, depth) {
                    let plies = ((r + (next.hash & 1023) as i32) >> 10) + (self.roll() % 5) as i32 - 2;
                    let short = (new_depth - plies).clamp(1, new_depth.max(1));
                    self.probing = true;
                    let start = self.nodes;
                    self.stack[s].reduction = new_depth - short;
                    let low = -self.search(&next, -alpha - 1, -alpha, short, ply + 1, true);
                    self.stack[s].reduction = 0;
                    let middle = self.nodes;
                    let high = if new_depth > short && !self.stopped {
                        -self.search(&next, -alpha - 1, -alpha, new_depth, ply + 1, !cut_node)
                    } else {
                        low
                    };
                    self.probing = false;
                    if self.stopped {
                        self.keys.pop();
                        return 0;
                    }
                    self.probes.push(probe::Record {
                        kind: probe::LMR,
                        depth: depth as u8,
                        tried: tried.min(255) as u8,
                        flags: (low > alpha) as u8 | 2 * (high > alpha) as u8,
                        short: short as u8,
                        full: new_depth as u8,
                        margin: if in_check { 0 } else { (static_eval - alpha).clamp(-30_000, 30_000) as i16 },
                        facts: move_facts | (next.in_check() as u64) << 32,
                        hist,
                        nodes_short: (middle - start) as u32,
                        nodes_full: (self.nodes - middle) as u32,
                        extra: r,
                        spare: [lmr(quiet, depth, tried), self.stack[s + 1].cutoffs, ext],
                    });
                }
                let r = (r + (next.hash & 1023) as i32) >> 10;
                let d = (new_depth - r).clamp(1, new_depth.max(1) + (f_lmr_ext() != 0 && r < 0) as i32);
                self.stack[s].reduction = new_depth - d;
                score = -self.search(&next, -alpha - 1, -alpha, d, ply + 1, true);
                self.stack[s].reduction = 0;
                if score > alpha && d < new_depth {
                    // The reduced search surprised us; decide how deep to verify.
                    let deeper = lmr_deeper() + bank::term(bank::DP, move_facts);
                    new_depth += (score > best_score + deeper + 2 * new_depth) as i32;
                    new_depth -= (score < best_score + lmr_shallower()) as i32;
                    if d < new_depth {
                        score = -self.search(&next, -alpha - 1, -alpha, new_depth, ply + 1, !cut_node);
                        if f_post_lmr() != 0 && quiet {
                            let bonus = (hist_mult() * new_depth - hist_sub()).min(hist_max());
                            self.update_cont(pos, mv, &rows, if score > alpha { bonus } else { -bonus });
                        }
                    }
                }
            } else if !full_window {
                score = -self.search(&next, -alpha - 1, -alpha, new_depth, ply + 1, !cut_node);
            }
            if pv_node && (tried == 1 || score > alpha) {
                score = -self.search(&next, -beta, -alpha, new_depth, ply + 1, false);
            }
            if self.stopped {
                self.keys.pop();
                return 0;
            }
            if root {
                self.root_nodes[mv.from_to()] += self.nodes - nodes_before;
            }
            if let Some((start, mut record)) = sample {
                self.probing = false;
                record.flags |= 2 * (score > alpha_before) as u8;
                record.nodes_full = (self.nodes - start) as u32;
                record.spare[0] = (next.in_check()) as i32;
                self.probes.push(record);
            }
            if tried == 1 && mv == tt_move && cut_node && score <= alpha {
                tt_failed = true;
            }
            if (f_refute_lmr() != 0 || f_refute_order() != 0) && score <= alpha {
                // The reply that refuted this move takes another piece: what
                // it takes hangs after most other moves as well.
                let reply = self.stack[s + 1].refuter;
                if reply.is_capture() && !reply.is_en_passant() && reply.to() != mv.to() && aimed != reply.to() {
                    aimed = reply.to();
                    if f_refute_order() != 0 {
                        picker.boost(aimed);
                    }
                }
            }
            if facts != 0 && tried == 1 {
                first_effort =
                    ((self.nodes - nodes_before + 1) as f32).ln() - self.usual[(depth - 1).clamp(0, 63) as usize];
            }

            if score > best_score {
                best_score = score;
                if score > alpha {
                    best_move = mv;
                    alpha = score;
                    if pv_node {
                        self.update_pv(ply, mv);
                    }
                    if root {
                        self.root_best = mv;
                        self.root_changes += (tried > 1) as i32 as f64;
                    }
                    if score >= beta {
                        self.stack[s].refuter = mv;
                        break;
                    }
                }
            }
            if mv != best_move {
                if quiet && n_quiets < quiets.len() {
                    quiets[n_quiets] = mv;
                    n_quiets += 1;
                } else if !quiet && n_noisies < noisies.len() {
                    noisies[n_noisies] = mv;
                    n_noisies += 1;
                }
            }
        }
        self.keys.pop();

        if tried == 0 {
            return if !excluded.is_none() {
                alpha
            } else if in_check {
                -MATE + ply as i32
            } else {
                0
            };
        }

        // A score far above beta from a shallow search is less certain than
        // its size suggests: pull it towards beta.
        if f_fh_damp() != 0 && best_score >= beta && best_score.abs() < MATE_IN_MAX && beta.abs() < MATE_IN_MAX {
            best_score = (best_score * depth + beta) / (depth + 1);
        }
        if f_fl_damp() != 0 && best_score <= first_alpha && best_score.abs() < MATE_IN_MAX && first_alpha.abs() < MATE_IN_MAX {
            best_score = (best_score * depth + first_alpha) / (depth + 1);
        }

        if f_hist_exact() != 0 && pv_node && best_score < beta && !best_move.is_none() && !best_move.is_noisy() {
            let bonus = (hist_mult() * depth - hist_sub()).min(hist_max());
            self.update_quiet(pos, best_move, &rows, bonus, threats);
            for &q in &quiets[..n_quiets] {
                self.update_quiet(pos, q, &rows, -bonus, threats);
            }
        }
        if facts != 0 && excluded.is_none() {
            let usual = &mut self.usual[depth.clamp(0, 63) as usize];
            *usual += (((self.nodes - entered + 1) as f32).ln() - *usual) / 256.0;
        }
        let bonus_pct = 100 + bank::term(bank::HB, facts);
        if best_score >= beta {
            self.stack[s].cutoffs += 1;
            // Reward the move that refuted this node; penalise those tried before it.
            let clear = f_hist_margin() != 0 && best_score > beta + 60;
            let bonus = (hist_mult() * (depth + clear as i32) - hist_sub()).min(hist_max()) * bonus_pct / 100;
            let bonus = if f_hist_stat() != 0 && !in_check {
                bonus * (100 + (beta - static_eval).clamp(-100, 200) / 4) / 100
            } else {
                bonus
            };
            if f_cut_prior() != 0 && tried == 1 && excluded.is_none() {
                self.blame_prior(pos, ply, bonus);
            }
            if f_counter() != 0 && !best_move.is_noisy() && self.stack[s - 1].cont != CONT_NONE {
                self.counter[self.stack[s - 1].cont] = best_move;
            }
            if !best_move.is_noisy() {
                self.stack[s].killer = best_move;
                self.update_quiet(pos, best_move, &rows, bonus, threats);
                if f_low_ply() != 0 && ply < LOW_PLY {
                    gravity(&mut self.low_hist[ply * 4096 + best_move.from_to()], bonus);
                    for &q in &quiets[..n_quiets] {
                        gravity(&mut self.low_hist[ply * 4096 + q.from_to()], -bonus);
                    }
                }
                for (i, &q) in quiets[..n_quiets].iter().enumerate() {
                    let malus = if f_hist_malus() != 0 { bonus * 8 / (8 + i as i32) } else { bonus };
                    let malus = if f_malus_first() != 0 && q == tt_move { 2 * malus } else { malus };
                    self.update_quiet(pos, q, &rows, -malus * malus_pct() / 100, threats);
                }
            } else {
                gravity(&mut self.capt_hist[capt_index(pos, best_move)], bonus * capt_bonus_pct() / 100);
            }
            for &n in &noisies[..n_noisies] {
                gravity(&mut self.capt_hist[capt_index(pos, n)], -bonus * capt_malus_pct() / 100);
            }
        } else if best_move.is_none() && !root && excluded.is_none() {
            // Every move here failed low, so the opponent's quiet move into
            // this node was better than its history says: reward it, more
            // for a deep or expected-to-matter node and for a late move.
            let prev = self.stack[s - 1];
            if !prev.mv.is_none() && !prev.mv.is_noisy() {
                let weight = (depth > prior_depth()) as i32
                    + (pv_node || cut_node) as i32
                    + (prev.move_count > prior_moves()) as i32;
                if weight > 0 {
                    let bonus = (hist_mult() * depth - hist_sub()).min(hist_max()) * weight / 2 * prior_pct() / 100;
                    let pt = pos.piece_on(prev.mv.to()) * 64 + prev.mv.to();
                    for row in self.cont_rows(ply - 1) {
                        if row != CONT_NONE * 768 {
                            gravity(&mut self.cont_hist[row + pt], bonus);
                        }
                    }
                    gravity(&mut self.main_hist[main_index(pos.stm ^ 1, prev.threats, prev.mv)], bonus / 2);
                }
            } else if f_prior_capt() != 0 && !prev.mv.is_none() && prev.captured < 6 {
                // Only what was taken is gone from the board; the slot is
                // the one `capt_index` gave before the move.
                let moved = if prev.mv.is_promo() { (pos.stm ^ 1) * 6 + PAWN } else { pos.piece_on(prev.mv.to()) };
                let slot = (moved * 64 + prev.mv.to()) * 7 + prev.captured;
                gravity(&mut self.capt_hist[slot], (hist_mult() * depth - hist_sub()).min(hist_max()) / 2);
            }
        }

        if excluded.is_none() {
            let bound = if best_score >= beta {
                BOUND_LOWER
            } else if pv_node && !best_move.is_none() {
                BOUND_EXACT
            } else {
                BOUND_UPPER
            };
            if f_ttpv_prop() != 0 && bound == BOUND_UPPER && !root {
                tt_pv |= self.stack[s - 1].tt_pv;
            }
            self.sh.tt.store(pos.hash, best_move, best_score, raw_eval, depth, bound, tt_pv, ply);
            if f_threat_corr() != 0
                && cell != NO_CELL
                && !(bound == BOUND_LOWER && best_score <= static_eval)
                && !(bound == BOUND_UPPER && best_score >= static_eval)
                && best_score.abs() < MATE_IN_MAX
            {
                self.update_threat_correction(cell, best_score - raw_eval, depth);
            }

            // Teach the correction tables how far off the static evaluation was.
            if !in_check
                && !best_move.is_noisy()
                && !(bound == BOUND_LOWER && best_score <= static_eval)
                && !(bound == BOUND_UPPER && best_score >= static_eval)
                && best_score.abs() < MATE_IN_MAX
            {
                let known = if f_corr_raw() != 0 { raw_eval } else { static_eval };
                self.update_correction(pos, best_score - known, depth, ply);
            }
        }
        best_score
    }

    /// Iterative deepening from `pos`. `self.keys` must already hold the
    /// hashes of the earlier game positions.
    pub fn iterate(&mut self, pos: &Position, limits: &Limits) -> SearchResult {
        let main = self.id == 0;
        self.start = Instant::now();
        self.node_time = limits.node_time;
        self.nodes = 0;
        self.stopped = false;
        self.nmp_min_ply = 0;
        self.probing = false;
        self.no_rfp = usize::MAX;
        self.stack = [EMPTY_STACK; MAX_PLY + SS + 4];
        if let Some(net) = nnue::network() {
            self.nnue.reset(net, pos);
        }
        let game_len = self.keys.len();
        if f_hist_age() != 0 {
            for h in &mut self.main_hist {
                *h -= *h / 4;
            }
        }
        if f_low_ply() != 0 {
            self.low_hist.fill(0);
        }
        self.root_changes = 0.0;
        self.optimism = [0; 2];
        let mut centre = 0;

        let legal = pos.legal_moves();
        // Only the root moves' entries are ever written or read.
        for &mv in legal.as_slice() {
            self.root_nodes[mv.from_to()] = 0;
        }
        self.root_best = legal.as_slice().first().copied().unwrap_or(Move::NONE);
        let mut result = SearchResult { best: self.root_best, score: 0, depth: 0, nodes: 0 };
        if legal.len == 0 {
            return result;
        }

        // Time budget: a soft target (checked between iterations, scaled by
        // how settled the search looks) and a hard cap.
        let (mut soft_ms, mut managed) = (u64::MAX, false);
        self.hard_ms = u64::MAX;
        self.node_limit = limits.nodes.unwrap_or(u64::MAX);
        if main {
            if let Some(mt) = limits.movetime {
                self.hard_ms = mt.saturating_sub(limits.overhead).max(1);
            } else if let Some(t) = limits.time[pos.stm] {
                let t = t.saturating_sub(limits.overhead).max(1);
                let inc = limits.inc[pos.stm];
                let base = match limits.movestogo {
                    Some(mtg) => t / mtg.clamp(1, 40) + inc * tm_inc() as u64 / 100,
                    None => t / tm_div() as u64 + inc * tm_inc() as u64 / 100,
                };
                soft_ms = (base * tm_soft() as u64 / 100).min(t);
                if f_tm_early() != 0 {
                    soft_ms = (soft_ms * if game_len < 60 { 115 } else { 92 } / 100).min(t);
                }
                self.hard_ms = (base * tm_hard() as u64 / 10).min(t * tm_cap() as u64 / 100).max(1);
                managed = true;
                if legal.len == 1 {
                    soft_ms = soft_ms.min(1);
                }
            }
        }
        let max_depth = limits.depth.unwrap_or(MAX_PLY as i32 - 2).min(MAX_PLY as i32 - 2);
        let mut stability = 0;
        let mut prev_best = Move::NONE;
        let mut last_score = NO_SCORE;
        // Scores of the last iterations, for `limits.settle`.
        let mut recent = [0i32; 16];

        for depth in 1..=max_depth {
            self.root_depth = depth;
            self.seldepth = 0;
            let mut delta = asp_delta();
            let (mut alpha, mut beta) = (-INF, INF);
            if depth >= 4 {
                let about = if f_asp_avg() != 0 { centre } else { result.score };
                delta += about * about / asp_div();
                if f_optimism() != 0 {
                    let o = 60 * about / (about.abs() + 60);
                    self.optimism = if pos.stm == WHITE { [o, -o] } else { [-o, o] };
                }
                self.root_delta = 2 * delta;
                alpha = (about - delta).max(-INF);
                beta = (about + delta).min(INF);
            }
            let mut reduction = 0;
            let score = loop {
                let v = self.search(pos, alpha, beta, (depth - reduction).max(1), 0, false);
                if self.stopped {
                    break v;
                }
                if v <= alpha {
                    beta = (alpha + beta) / 2;
                    alpha = (v - delta).max(-INF);
                    reduction = 0;
                } else if v >= beta {
                    beta = (v + delta).min(INF);
                    reduction = (reduction + 1).min(asp_red());
                } else {
                    break v;
                }
                delta += delta / 2;
                if delta > 1500 {
                    alpha = -INF;
                    beta = INF;
                }
            };
            debug_assert_eq!(self.keys.len(), game_len);
            // A partly searched iteration still counts if it found a new best move.
            result.best = self.root_best;
            if self.stopped {
                break;
            }
            result.score = score;
            result.depth = depth;
            centre = if depth < 4 || score.abs() >= MATE_IN_MAX { score } else { (centre + score) / 2 };

            if main {
                if !limits.silent {
                    self.print_info(depth, score);
                }
                if result.best == prev_best {
                    stability += 1;
                } else {
                    stability = 0;
                    prev_best = result.best;
                }
                if managed {
                    let frac = self.root_nodes[result.best.from_to()] as f64 / self.nodes.max(1) as f64;
                    let mut scale = (1.5 - frac)
                        * (tm_nodes() as f64 / 100.0)
                        * (1.3 - tm_stability() as f64 / 100.0 * stability.min(10) as f64);
                    if f_tm_fall() != 0 && score.abs() < MATE_IN_MAX {
                        // More time while the score falls, measured against the
                        // last iteration and against the previous search.
                        let fall = |before: i32| if before.abs() < MATE_IN_MAX { (before - score) as f64 } else { 0.0 };
                        scale *= (0.86 + 0.010 * fall(last_score) + 0.025 * fall(self.prev_score)).clamp(0.81, 1.5);
                    }
                    if f_tm_complex() != 0 && !pos.in_check() && score.abs() < MATE_IN_MAX {
                        let apart = (score - self.stack[SS].static_eval).abs().min(150) as f64;
                        scale *= 0.9 + apart / 300.0;
                    }
                    if f_tm_instab() != 0 {
                        scale *= 0.9 + 0.45 * self.root_changes.min(2.5);
                        self.root_changes /= 2.0;
                    }
                    if self.spent_ms() as f64 >= soft_ms as f64 * scale {
                        break;
                    }
                }
                last_score = score;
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
        if main && result.depth > 0 {
            self.prev_score = result.score;
        }
        result.nodes = self.nodes;
        result
    }

    fn print_info(&self, depth: i32, score: i32) {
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
        let mut pv = String::new();
        for m in &self.pv[..self.pv_len[0]] {
            pv.push(' ');
            pv.push_str(&m.to_uci());
        }
        if pv.is_empty() {
            pv = format!(" {}", self.root_best.to_uci());
        }
        println!(
            "info depth {depth} seldepth {} score {score_str} nodes {nodes} nps {} hashfull {} time {ms} pv{pv}",
            self.seldepth,
            nodes * 1000 / ms,
            self.sh.tt.hashfull(),
        );
    }
}

/// Run a search on all workers; the first is the main thread and decides
/// when to stop. Returns its result.
pub fn go(workers: &mut [Worker], pos: &Position, limits: &Limits) -> SearchResult {
    let sh = workers[0].sh.clone();
    sh.tt.new_search();
    for n in &sh.nodes {
        n.store(0, Relaxed);
    }
    let (main, helpers) = workers.split_first_mut().unwrap();
    let result = std::thread::scope(|scope| {
        let handles: Vec<_> = helpers
            .iter_mut()
            .map(|h| {
                h.keys.clone_from(&main.keys);
                let helper_limits = Limits { silent: true, ..Limits::default() };
                std::thread::Builder::new()
                    .stack_size(16 << 20)
                    .spawn_scoped(scope, move || h.iterate(pos, &helper_limits))
                    .unwrap()
            })
            .collect();
        let result = main.iterate(pos, limits);
        // "go infinite" must not answer until told to stop.
        while limits.infinite && !sh.stop.load(Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        sh.stop.store(true, Relaxed);
        if f_smp_vote() == 0 || handles.is_empty() {
            return result;
        }
        let mut all = vec![result];
        all.extend(handles.into_iter().map(|h| h.join().expect("search thread panicked")));
        let pick = vote(&all);
        all.swap_remove(pick)
    });
    SearchResult { nodes: sh.total_nodes(), ..result }
}

/// Which thread's result to play (`f_smp_vote`). Every thread that finished
/// an iteration votes for its move with weight (score - lowest + 14) *
/// depth; a forced win is taken as soon as one is seen, the shortest first.
fn vote(results: &[SearchResult]) -> usize {
    let done = |r: &SearchResult| r.depth > 0;
    let lowest = results.iter().filter(|r| done(r)).map(|r| r.score).min().unwrap_or(0);
    let votes = |mv: Move| -> i64 {
        results
            .iter()
            .filter(|r| done(r) && r.best == mv)
            .map(|r| (r.score - lowest + 14) as i64 * r.depth as i64)
            .sum()
    };
    let mut pick = 0;
    for (i, r) in results.iter().enumerate().skip(1) {
        if !done(r) || r.score <= -MATE_IN_MAX {
            continue;
        }
        let b = &results[pick];
        let better = if b.score >= MATE_IN_MAX {
            r.score > b.score
        } else {
            r.score >= MATE_IN_MAX || votes(r.best) > votes(b.best)
        };
        if better {
            pick = i;
        }
    }
    pick
}
