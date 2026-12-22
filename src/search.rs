//! Alpha-beta search: iterative deepening with aspiration windows, principal
//! variation search, a shared transposition table, staged move ordering driven
//! by history tables, and the usual family of reductions, extensions and
//! pruning rules. One `Worker` per thread; threads cooperate only through the
//! transposition table (Lazy SMP).

use crate::attacks::{bishop_attacks, king_attacks, knight_attacks, pawn_attacks, rook_attacks};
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
const CONT_NONE: usize = 2 * 768;
const CORR_SIZE: usize = 16384;
const CORR_GRAIN: i32 = 256;
const PAWN_HIST: usize = 512;
/// Plies from the root that have a quiet history of their own.
const LOW_PLIES: usize = 4;
/// Stack slots before ply 0, so look-backs never go out of bounds.
const SS: usize = 6;
const PV_W: usize = MAX_PLY + 1;

/// Late-move reductions in 1/1024 ply, [is_quiet][depth][move number].
static LMR: [[[AtomicI32; 64]; 64]; 2] = [const { [const { [const { AtomicI32::new(0) }; 64] }; 64] }; 2];

/// Fill the reduction table. Must run once at startup, and again whenever
/// a tuning parameter changes.
pub fn init_tables() {
    for (quiet, base, div) in [(0, lmr_noisy_base(), lmr_noisy_div()), (1, lmr_quiet_base(), lmr_quiet_div())] {
        for d in 1..64 {
            for m in 1..64 {
                let plies = base as f64 / 100.0 + (d as f64).ln() * (m as f64).ln() * 100.0 / div as f64;
                LMR[quiet][d][m].store((plies * 1024.0) as i32, Relaxed);
            }
        }
    }
}

#[inline(always)]
fn lmr(quiet: bool, depth: i32, moves: usize) -> i32 {
    LMR[quiet as usize][depth.min(63) as usize][moves.min(63)].load(Relaxed)
}

/// `percent` of the way from `to` to `score`.
#[inline(always)]
fn soften(score: i32, to: i32, percent: i32) -> i32 {
    to + (score - to) * percent / 100
}

#[inline(always)]
fn is_mate(score: i32) -> bool {
    score.abs() >= MATE_IN_MAX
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
    /// This node is, or once was, on a principal variation.
    tt_pv: bool,
    /// Size of the correction applied to the static evaluation: how little
    /// the network is to be trusted here.
    doubt: i32,
    /// How many of the side to move's earlier moves on this path came late in
    /// their nodes, up to 4.
    strays: i32,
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
    tt_pv: false,
    doubt: 0,
    strays: 0,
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
    low_hist: Vec<i16>,     // [ply][from-to]
    pawn_hist: Vec<i16>,    // [pawn hash][piece-to]
    capt_hist: Vec<i16>,    // [to attacked][piece][to][captured type]
    cont_hist: Vec<i16>,    // [previous move: capture, piece-to (+1 empty row)][piece-to]
    pawn_corr: Vec<i16>,    // [side][pawn hash]
    nonpawn_corr: Vec<i16>, // [colour][side][non-pawn hash]
    minor_corr: Vec<i16>,   // [side][hash of minor pieces and kings]
    cont_corr: Vec<i16>,    // [side][hash of the last two moves]
    stack: [Stack; MAX_PLY + SS + 4],
    nnue: Accumulators,
    pv: Vec<Move>,
    pv_len: [usize; PV_W + 1],
    /// Hashes of every position before the current one (game, then search path).
    pub keys: Vec<u64>,
    /// Length of `keys` at the last null move on the path: no repetition
    /// reaches back across it.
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
    start: Instant,
    hard_ms: u64,
    node_limit: u64,
    stopped: bool,
    node_time: u64,
    /// Root score of the previous search, for the time manager.
    prev_score: i32,
}

#[inline(always)]
fn gravity(entry: &mut i16, bonus: i32) {
    let b = bonus.clamp(-HIST_MAX, HIST_MAX);
    *entry += (b - *entry as i32 * b.abs() / HIST_MAX) as i16;
}

/// Moves a correction entry `weight`/256 of the way to `target`.
#[inline(always)]
fn learn(entry: &mut i16, target: i32, weight: i32) {
    let v = (*entry as i32 * (256 - weight) + target * weight) / 256;
    let cap = corr_cap() * CORR_GRAIN;
    *entry = v.clamp(-cap, cap) as i16;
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
fn victim_of(pos: &Position, mv: Move) -> usize {
    if mv.is_en_passant() {
        PAWN
    } else if mv.is_capture() {
        pos.piece_on(mv.to()) % 6
    } else {
        6 // promotion without capture
    }
}

#[inline(always)]
fn capt_index(pos: &Position, mv: Move) -> usize {
    (pos.piece_on(mv.from()) * 64 + mv.to()) * 7 + victim_of(pos, mv)
}

#[inline(always)]
fn cont_row(pos: &Position, mv: Move) -> usize {
    mv.is_noisy() as usize * 768 + pos.piece_on(mv.from()) * 64 + mv.to()
}

/// What the opponent attacks: squares hit by pawns, by pawns or minor pieces,
/// by pawns, minors or rooks, and by anything; and our pieces standing where
/// something cheaper hits them.
#[derive(Clone, Copy)]
pub struct Danger {
    by_pawn: u64,
    by_minor: u64,
    by_rook: u64,
    pub all: u64,
    threatened: u64,
}

impl Danger {
    const NONE: Danger = Danger { by_pawn: 0, by_minor: 0, by_rook: 0, all: 0, threatened: 0 };

    pub fn new(pos: &Position) -> Danger {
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
        let mut all = by_rook | king_attacks(pos.king_sq(them));
        bb = pos.pieces[QUEEN] & theirs;
        while bb != 0 {
            let q = pop_lsb(&mut bb);
            all |= bishop_attacks(q, occ) | rook_attacks(q, occ);
        }
        let ours = pos.colors[us];
        let threatened = (pos.pieces[QUEEN] & by_rook
            | pos.pieces[ROOK] & by_minor
            | (pos.pieces[KNIGHT] | pos.pieces[BISHOP]) & by_pawn)
            & ours;
        Danger { by_pawn, by_minor, by_rook, all, threatened }
    }

    /// Per piece type, the squares from which it would give check.
    fn checks(pos: &Position) -> [u64; 6] {
        let them = pos.stm ^ 1;
        let ksq = pos.king_sq(them);
        let occ = pos.occ();
        let (diagonal, straight) = (bishop_attacks(ksq, occ), rook_attacks(ksq, occ));
        [pawn_attacks(them, ksq), knight_attacks(ksq), diagonal, straight, diagonal | straight, 0]
    }

    /// Ordering bonus for a quiet move of a piece of type `pt`: a direct
    /// check; taking an attacked piece out of reach of the cheaper attackers,
    /// or, for a piece not under such attack, a malus for walking into it.
    #[inline(always)]
    fn score(&self, checks: &[u64; 6], pt: usize, from: usize, to: usize) -> i32 {
        let mut s = if checks[pt] & bit(to) != 0 { order_check() } else { 0 };
        let cheaper = match pt {
            QUEEN => self.by_rook,
            ROOK => self.by_minor,
            KNIGHT | BISHOP => self.by_pawn,
            _ => return s,
        };
        let stake = SEE_VALUE[pt] * order_threat() / 32;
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

const ST_TT: u8 = 0;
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
/// class only when it is reached: hash move, winning captures, killer,
/// quiet moves by history, losing captures.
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
    /// Quiescence mode: only captures and promotions (unless in check).
    noisy_only: bool,
    skip_quiets: bool,
    /// A capture must win at least this much not to be put off as losing;
    /// `None`: less, the better its score.
    floor: Option<i32>,
    rows: Rows,
    ply: usize,
}

/// Where a node's quiet moves are found in the history tables.
#[derive(Clone, Copy)]
struct Rows {
    /// Continuation rows of the moves 1, 2, 4 and 6 plies back.
    cont: [usize; 4],
    pawn: usize,
    danger: Danger,
}

impl Picker {
    fn new(tt: Move, killer: Move, noisy_only: bool, floor: Option<i32>, rows: Rows, ply: usize) -> Picker {
        Picker {
            list: MoveList::new(),
            keys: [std::mem::MaybeUninit::uninit(); MAX_MOVES + GROUP],
            cur: 0,
            end: 0,
            bad_end: 0,
            stage: ST_TT,
            tt,
            killer,
            noisy_only,
            skip_quiets: false,
            floor,
            rows,
            ply,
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
                        let mut s = SEE_VALUE[victim_of(pos, m)] * 16 + hist_entry(&w.capt_hist, capt_index(pos, m));
                        if m.is_promo() {
                            s += if m.promo_type() == QUEEN { 16000 } else { -30000 };
                        }
                        self.set_score(i, s);
                    }
                    self.cur = 0;
                    self.end = self.list.len;
                    self.seal();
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
                    if !pos.see_ge(m, self.floor.unwrap_or(-score / 64)) {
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
                    if self.skip_quiets {
                        self.stage = ST_BAD_NOISY;
                        self.cur = 0;
                        continue;
                    }
                    let start = self.list.len;
                    pos.gen_moves(&mut self.list, false, true);
                    let checks = Danger::checks(pos);
                    let low = if self.ply < LOW_PLIES { low_weight() / (self.ply as i32 + 1) } else { 0 };
                    for i in start..self.list.len {
                        let m = self.list.get(i);
                        let mut s = w.quiet_history(pos, m, &self.rows)
                            + self.rows.danger.score(&checks, pos.piece_on(m.from()) % 6, m.from(), m.to());
                        if low != 0 {
                            s += hist_entry(&w.low_hist, self.ply * 4096 + m.from_to()) * low / 128;
                        }
                        self.set_score(i, s);
                    }
                    self.cur = start;
                    self.end = self.list.len;
                    self.seal();
                    self.stage = ST_QUIET;
                }
                ST_QUIET => {
                    if self.skip_quiets || self.cur == self.end {
                        self.stage = ST_BAD_NOISY;
                        self.cur = 0;
                        continue;
                    }
                    let (m, _) = self.pick_best();
                    if m != self.tt && m != self.killer {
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
        Worker {
            id,
            sh,
            main_hist: vec![0; 2 * 4 * 4096],
            low_hist: vec![0; LOW_PLIES * 4096],
            pawn_hist: vec![0; PAWN_HIST * 768],
            capt_hist: vec![0; 12 * 64 * 7],
            cont_hist: vec![0; (CONT_NONE + 1) * 768],
            pawn_corr: vec![0; 2 * CORR_SIZE],
            nonpawn_corr: vec![0; 4 * CORR_SIZE],
            minor_corr: vec![0; 2 * CORR_SIZE],
            cont_corr: vec![0; 2 * CORR_SIZE],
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
            start: Instant::now(),
            hard_ms: u64::MAX,
            node_limit: u64::MAX,
            stopped: false,
            node_time: 0,
            prev_score: NO_SCORE,
        }
    }

    /// Forget everything learned (new game).
    pub fn clear(&mut self) {
        self.main_hist.fill(0);
        self.low_hist.fill(0);
        self.pawn_hist.fill(0);
        self.capt_hist.fill(0);
        self.cont_hist.fill(0);
        self.pawn_corr.fill(0);
        self.nonpawn_corr.fill(0);
        self.minor_corr.fill(0);
        self.cont_corr.fill(0);
        self.prev_score = NO_SCORE;
    }

    /// Static evaluation of `pos` (the position at `ply`) for the side to
    /// move: the neural network if one is loaded, otherwise the hand-written
    /// evaluation.
    #[inline(always)]
    fn evaluate(&mut self, pos: &Position, ply: usize) -> i32 {
        match nnue::network() {
            Some(net) => self.nnue.evaluate(net, pos, ply),
            None => eval::evaluate(pos),
        }
    }

    #[inline(always)]
    fn cont_rows(&self, ply: usize) -> [usize; 4] {
        let s = ply + SS;
        [1, 2, 4, 6].map(|back| self.stack[s - back].cont * 768)
    }

    /// What the histories say about a quiet move, in units of one table.
    #[inline(always)]
    fn quiet_history(&self, pos: &Position, mv: Move, rows: &Rows) -> i32 {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        let [one, two, four, six] = rows.cont;
        (hist_entry(&self.main_hist, main_index(pos.stm, rows.danger.all, mv)) * hw_main()
            + hist_entry(&self.pawn_hist, rows.pawn + pt) * hw_pawn()
            + hist_entry(&self.cont_hist, one + pt) * hw_one()
            + hist_entry(&self.cont_hist, two + pt) * hw_two()
            + hist_entry(&self.cont_hist, four + pt) * hw_four()
            + hist_entry(&self.cont_hist, six + pt) * hw_six())
            / 128
    }

    /// Continuation histories of the move with piece-square index `pt`.
    #[inline(always)]
    fn update_cont(&mut self, rows: &[usize; 4], pt: usize, bonus: i32) {
        for (i, &row) in rows.iter().enumerate() {
            if row != CONT_NONE * 768 {
                let b = if i == 3 { bonus * six_update() / 128 } else { bonus };
                gravity(&mut self.cont_hist[row + pt], b);
            }
        }
    }

    #[inline(never)]
    fn update_quiet(&mut self, pos: &Position, mv: Move, rows: &Rows, ply: usize, bonus: i32) {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        gravity(&mut self.main_hist[main_index(pos.stm, rows.danger.all, mv)], bonus);
        gravity(&mut self.pawn_hist[rows.pawn + pt], bonus * pawn_update() / 128);
        if ply < LOW_PLIES {
            gravity(&mut self.low_hist[ply * 4096 + mv.from_to()], bonus);
        }
        self.update_cont(&rows.cont, pt, bonus * cont_update() / 128);
    }

    /// Slots of the correction tables for `pos` at `ply`: pawns, White's and
    /// Black's other pieces, minor pieces, and the two moves that led here.
    #[inline(always)]
    fn corr_indices(&self, pos: &Position, ply: usize) -> [usize; 5] {
        let s = ply + SS;
        let moves = (self.stack[s - 1].cont * 1543 + self.stack[s - 2].cont) as u64;
        let slot = |key: u64| pos.stm * CORR_SIZE + key as usize % CORR_SIZE;
        [
            slot(pos.pawn_hash),
            slot(pos.nonpawn_hash[WHITE]),
            2 * CORR_SIZE + slot(pos.nonpawn_hash[BLACK]),
            slot(pos.minor_hash),
            slot(moves.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40),
        ]
    }

    /// Ask for the correction-history entries `correction` will read at `pos`.
    #[inline(always)]
    fn prefetch_corr(&self, pos: &Position) {
        #[cfg(target_arch = "x86_64")]
        unsafe {
            use core::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
            let slot = |key: u64| pos.stm * CORR_SIZE + key as usize % CORR_SIZE;
            let black = 2 * CORR_SIZE + slot(pos.nonpawn_hash[BLACK]);
            _mm_prefetch::<_MM_HINT_T0>(self.pawn_corr.as_ptr().wrapping_add(slot(pos.pawn_hash)).cast());
            _mm_prefetch::<_MM_HINT_T0>(self.nonpawn_corr.as_ptr().wrapping_add(slot(pos.nonpawn_hash[WHITE])).cast());
            _mm_prefetch::<_MM_HINT_T0>(self.nonpawn_corr.as_ptr().wrapping_add(black).cast());
            _mm_prefetch::<_MM_HINT_T0>(self.minor_corr.as_ptr().wrapping_add(slot(pos.minor_hash)).cast());
        }
        #[cfg(not(target_arch = "x86_64"))]
        let _ = pos;
    }

    /// How wrong the network has recently been in positions like this one, in
    /// centipawns. Each table learns what the others leave over, so more
    /// tables share the work rather than add to it; the weights sum to three
    /// whole tables.
    #[inline(always)]
    fn correction(&self, pos: &Position, ply: usize) -> i32 {
        let [p, w, b, m, c] = self.corr_indices(pos, ply);
        let at = |table: &Vec<i16>, i: usize| hist_entry(table, i);
        (at(&self.pawn_corr, p) * corr_pawn()
            + (at(&self.nonpawn_corr, w) + at(&self.nonpawn_corr, b)) * corr_nonpawn()
            + at(&self.minor_corr, m) * corr_minor()
            + at(&self.cont_corr, c) * corr_cont())
            / (256 * CORR_GRAIN)
    }

    /// Material on the board, both sides, in pawns (at most 78 + 16 at the start).
    #[inline(always)]
    fn material(pos: &Position) -> i32 {
        let n = |pt: usize| pos.pieces[pt].count_ones() as i32;
        n(PAWN) + 3 * (n(KNIGHT) + n(BISHOP)) + 5 * n(ROOK) + 9 * n(QUEEN)
    }

    /// The network's number, scaled by the material left, faded as the fifty-move counter runs, corrected.
    #[inline(always)]
    fn corrected(pos: &Position, raw: i32, correction: i32) -> i32 {
        // Winning chances per centipawn shrink as pieces leave the board.
        let raw = raw + raw * (Self::material(pos) - 40) * material_scale() / 4096;
        let faded = raw - raw * (pos.halfmove as i32).min(100) / fade_plies();
        (faded + correction).clamp(-MATE_IN_MAX + 1, MATE_IN_MAX - 1)
    }

    fn update_correction(&mut self, pos: &Position, ply: usize, diff: i32, depth: i32) {
        let [p, w, b, m, c] = self.corr_indices(pos, ply);
        let weight = ((depth + 1) * corr_rate() / 16).min(corr_rate_max());
        let target = diff.clamp(-corr_clip(), corr_clip()) * CORR_GRAIN;
        for e in [
            &mut self.pawn_corr[p],
            &mut self.nonpawn_corr[w],
            &mut self.minor_corr[m],
            &mut self.cont_corr[c],
        ] {
            learn(e, target, weight);
        }
        learn(&mut self.nonpawn_corr[b], target, weight);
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
    /// have occurred twice. Positions from before a null move do not count: no
    /// game reaches the current one from them.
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
        if self.is_draw(pos, ply) {
            return 0;
        }
        if ply >= MAX_PLY - 1 {
            return if pos.in_check() { 0 } else { self.evaluate(pos, ply) };
        }
        let pv_node = beta - alpha > 1;
        let in_check = pos.in_check();
        let s = ply + SS;

        let key = pos.tt_key();
        let entry = self.sh.tt.probe(key, ply);
        let mut tt_move = Move::NONE;
        let mut tt_pv = pv_node;
        if let Some(e) = entry {
            tt_move = e.mv;
            tt_pv |= e.pv;
            if !pv_node
                && pos.halfmove < 90
                && (e.bound == BOUND_EXACT
                    || (e.bound == BOUND_LOWER && e.score >= beta)
                    || (e.bound == BOUND_UPPER && e.score <= alpha))
            {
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
            static_eval = Self::corrected(pos, raw_eval, self.correction(pos, ply));
            best = static_eval;
            if let Some(e) = entry {
                if e.bound == BOUND_EXACT
                    || (e.bound == BOUND_LOWER && e.score > best)
                    || (e.bound == BOUND_UPPER && e.score < best)
                {
                    best = e.score;
                }
            }
            if best >= beta {
                if !is_mate(best) && !is_mate(beta) {
                    best = soften(best, beta, qs_stand_keep());
                }
                if entry.is_none_or(|e| e.bound == BOUND_NONE) {
                    self.sh.tt.store(key, Move::NONE, best, raw_eval, 0, BOUND_LOWER, tt_pv, ply);
                }
                return best;
            }
            alpha = alpha.max(best);
        }

        if !in_check && !tt_move.is_noisy() {
            tt_move = Move::NONE;
        }
        let rows = Rows {
            cont: self.cont_rows(ply),
            pawn: pawn_row(pos),
            danger: if in_check { Danger::new(pos) } else { Danger::NONE },
        };
        let floor = if in_check { None } else { Some(-qs_see()) };
        let mut picker = Picker::new(tt_move, Move::NONE, true, floor, rows, MAX_PLY);
        let came_to = self.stack[s - 1].mv;
        let mut best_move = Move::NONE;
        let mut tried = 0;
        let futility = static_eval + qs_fut();
        self.keys.push(pos.hash);
        while let Some(mv) = picker.next(pos, self) {
            if !pos.is_legal(mv) {
                continue;
            }
            if best > -MATE_IN_MAX {
                if in_check {
                    // One sound evasion found: quiet alternatives rarely matter.
                    if !mv.is_noisy() && tried >= 2 {
                        break;
                    }
                } else if !mv.is_promo() {
                    // The capture cannot lift us to alpha even if it is free.
                    let gain = futility + SEE_VALUE[victim_of(pos, mv)] * qs_victim() / 100;
                    if gain <= alpha {
                        best = best.max(gain);
                        continue;
                    }
                    // Later captures only when they take back, if at all.
                    if tried >= qs_moves() {
                        if qs_stop() != 0 {
                            break;
                        }
                        if came_to.is_none() || came_to.to() != mv.to() {
                            continue;
                        }
                    }
                }
            }
            // As early as the move is settled: the child waits for this line.
            self.sh.tt.prefetch(pos.tt_key_after(mv));
            let mut next = *pos;
            next.make(mv);
            self.prefetch_corr(&next);
            self.nnue.push(ply + 1, pos, mv);
            self.stack[s].mv = mv;
            self.stack[s].cont = cont_row(pos, mv);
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
        if best >= beta && !is_mate(best) && !is_mate(beta) {
            best = soften(best, beta, qs_high_keep());
        }
        let bound = if best >= beta { BOUND_LOWER } else { BOUND_UPPER };
        self.sh.tt.store(key, best_move, best, raw_eval, 0, bound, tt_pv, ply);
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
            if alpha >= beta {
                return alpha;
            }
        }

        // A singular search stands for the node it runs in: it reads no hash
        // entry, but keeps that node's PV flag and static evaluation.
        let excluded = self.stack[s].excluded;
        let testing = !excluded.is_none();
        let key = pos.tt_key();
        let entry = if testing { None } else { self.sh.tt.probe(key, ply) };
        let tt_move = entry.map_or(Move::NONE, |e| e.mv);
        let tt_noisy = tt_move.is_noisy();
        let tt_pv = if testing { self.stack[s].tt_pv } else { pv_node || entry.is_some_and(|e| e.pv) };
        self.stack[s].tt_pv = tt_pv;
        let prev = self.stack[s - 1];
        let prev_quiet = !prev.mv.is_none() && !prev.mv.is_noisy();
        if let Some(e) = entry {
            if !pv_node
                && e.depth >= depth + (tt_strict() != 0 && e.score >= beta) as i32
                && pos.halfmove < 90
                && (e.bound == BOUND_EXACT
                    || (e.bound == BOUND_LOWER && e.score >= beta)
                    || (e.bound == BOUND_UPPER && e.score <= alpha))
            {
                // The move that refutes this node again deserves credit again.
                if e.score >= beta && !tt_move.is_none() && !tt_noisy && pos.is_pseudo_legal(tt_move) {
                    let pt = pos.piece_on(tt_move.from()) * 64 + tt_move.to();
                    let bonus = Self::bonus(depth) * tt_cut_credit() / 128;
                    self.update_cont(&self.cont_rows(ply), pt, bonus);
                }
                return e.score;
            }
        }
        // The table knows this node better than its parent's guess does.
        let cut_node = cut_node
            && !(tt_recast() != 0
                && entry.is_some_and(|e| e.bound == BOUND_UPPER && e.score < beta && e.depth >= depth - tt_recast()));
        let all_node = !pv_node && !cut_node;
        // What the table says about this node's score, if it says anything.
        let tt_score = entry.filter(|e| e.bound != BOUND_NONE && !is_mate(e.score)).map(|e| e.score);
        let tt_depth = entry.map_or(0, |e| e.depth);

        // Static evaluation, and a sharper estimate when the table has one.
        let (raw_eval, static_eval, mut eval);
        if in_check {
            raw_eval = NO_SCORE;
            static_eval = NO_SCORE;
            eval = NO_SCORE;
            self.stack[s].doubt = 0;
        } else if testing {
            raw_eval = NO_SCORE;
            static_eval = self.stack[s].static_eval;
            eval = static_eval;
        } else {
            raw_eval = match entry {
                Some(e) if e.eval != NO_SCORE => e.eval,
                _ => {
                    let raw = self.evaluate(pos, ply);
                    // Keep it at once: a node cut before its end and visited
                    // again then skips the network.
                    self.sh.tt.store(key, Move::NONE, NO_SCORE, raw, 0, BOUND_NONE, tt_pv, ply);
                    raw
                }
            };
            let correction = self.correction(pos, ply);
            self.stack[s].doubt = correction.abs().min(64);
            static_eval = Self::corrected(pos, raw_eval, correction);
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
        let doubt = self.stack[s].doubt;

        // How our position developed over our last move, and how much better
        // the opponent's last move left it for us than it was for them.
        let (mut improving, mut trend, mut gift) = (false, 0, 0);
        if !in_check {
            let two = self.stack[s - 2].static_eval;
            let before = if two != NO_SCORE { two } else { self.stack[s - 4].static_eval };
            improving = before == NO_SCORE || static_eval > before;
            if before != NO_SCORE {
                trend = (static_eval - before).clamp(-128, 128);
            }
            if prev.static_eval != NO_SCORE {
                gift = static_eval + prev.static_eval;
            }
        }

        if !root && !in_check && !testing && prev.static_eval != NO_SCORE {
            // A node reached through a deep reduction whose move did not hurt
            // the mover was reduced too much; one that did, too little.
            // (Not again in the search that verifies a null move at this node.)
            if hindsight() != 0 && ply >= self.nmp_min_ply {
                if prev.reduction >= 3 && gift <= 0 {
                    depth += 1;
                } else if prev.reduction >= 2 && depth >= 2 && gift > hindsight() {
                    depth -= 1;
                }
            }
            // A quiet move after which the evaluation swung towards the mover
            // was probably a good one, whatever the search later says.
            if prev_quiet {
                let bonus = (-swing_mult() * gift).clamp(-swing_max(), swing_max());
                gravity(&mut self.main_hist[main_index(pos.stm ^ 1, prev.threats, prev.mv)], bonus);
            }
        }
        self.stack[s + 1].killer = Move::NONE;
        self.stack[s + 1].excluded = Move::NONE;
        self.stack[s].double_exts = if root { 0 } else { prev.double_exts };
        self.stack[s + 2].cutoffs = 0;

        let mut danger = None;
        if !pv_node && !in_check && !testing {
            // Reverse futility: so far ahead that a shallow search will not
            // change it. More is asked for where the network is often wrong
            // and, looked up only when it decides, where a piece of ours hangs.
            // A quiet hash move means that a search once had to look for it.
            if depth <= rfp_max() && (!tt_pv || rfp_pv() != 0) && eval < MATE_IN_MAX && beta > -MATE_IN_MAX && (tt_move.is_none() || tt_noisy || rfp_quiet() != 0) {
                let margin = (rfp_margin() * (depth - improving as i32) + rfp_square() * depth * depth / 16)
                    .clamp(rfp_least(), rfp_flat())
                    + doubt * rfp_doubt() / 64;
                let lead = eval - beta - margin;
                if lead >= 0
                    && (lead >= rfp_hang() * depth || danger.insert(Danger::new(pos)).threatened == 0)
                {
                    return soften(eval, beta, rfp_keep());
                }
            }

            // Razoring: so far behind that only tactics could help.
            if depth <= 3 && eval + razor_margin() * depth < alpha && alpha < MATE_IN_MAX {
                let score = self.qsearch(pos, alpha, alpha + 1, ply);
                if score <= alpha {
                    return score;
                }
            }

            // Null move: if passing still beats beta, the position is too good.
            if depth >= 3
                && (cut_node || nmp_all() != 0)
                && eval >= beta
                && static_eval >= beta - nmp_margin_depth() * depth + nmp_margin_base()
                && !prev.mv.is_none()
                && pos.has_non_pawn_material(pos.stm)
                && ply >= self.nmp_min_ply
                && beta > -MATE_IN_MAX
            {
                let r = nmp_base() + depth / 3 + ((eval - beta) / nmp_eval_div()).min(3);
                let mut next = *pos;
                next.make_null();
                self.sh.tt.prefetch(next.tt_key());
                self.nnue.push_null(ply + 1);
                self.stack[s].mv = Move::NONE;
                self.stack[s].cont = CONT_NONE;
                self.stack[s + 2].strays = self.stack[s].strays;
                self.keys.push(pos.hash);
                let floor = std::mem::replace(&mut self.null_floor, self.keys.len());
                let mut score = -self.search(&next, -beta, -beta + 1, depth - r, ply + 1, !cut_node);
                self.null_floor = floor;
                self.keys.pop();
                if self.stopped {
                    return 0;
                }
                if score >= beta {
                    if score >= MATE_IN_MAX {
                        score = beta;
                    }
                    if depth < 14 || self.nmp_min_ply != 0 {
                        return score;
                    }
                    // Deep nodes: confirm with a real search, null move disabled,
                    // to guard against zugzwang.
                    self.nmp_min_ply = ply + 3 * (depth - r) as usize / 4;
                    let verified = self.search(pos, beta - 1, beta, (depth - r).max(1), ply, false);
                    self.nmp_min_ply = 0;
                    if self.stopped {
                        return 0;
                    }
                    if verified >= beta {
                        return score;
                    }
                }
            }
        }

        // A search almost as deep already ended far above beta.
        if !pv_node && !testing && !is_mate(beta) && pos.halfmove < 90 {
            if let (Some(e), Some(score)) = (entry, tt_score) {
                if e.bound == BOUND_LOWER && tt_depth >= depth - 4 && score >= beta + tt_probcut() {
                    return beta + tt_probcut();
                }
            }
        }

        let danger = danger.unwrap_or_else(|| Danger::new(pos));
        let rows = Rows { cont: self.cont_rows(ply), pawn: pawn_row(pos), danger };
        self.stack[s].threats = danger.all;

        // ProbCut: a capture that beats beta by a margin at reduced depth
        // almost always beats beta at full depth. The further quiescence
        // already lies above, the shallower the search that confirms it.
        if !pv_node && !in_check && !testing && depth >= 5 && !is_mate(beta) {
            let pc_beta = beta + probcut_margin() - probcut_improving() * improving as i32;
            if !entry.is_some_and(|e| e.bound != BOUND_NONE && e.depth >= depth - 3 && e.score < pc_beta) {
                let tt_noisy = if tt_noisy { tt_move } else { Move::NONE };
                let mut picker =
                    Picker::new(tt_noisy, Move::NONE, true, Some(pc_beta - static_eval), rows, MAX_PLY);
                self.keys.push(pos.hash);
                while let Some(mv) = picker.next(pos, self) {
                    if !pos.is_legal(mv) || (mv == tt_move && !pos.see_ge(mv, pc_beta - static_eval)) {
                        continue;
                    }
                    let mut next = *pos;
                    next.make(mv);
                    self.sh.tt.prefetch(next.tt_key());
                    self.nnue.push(ply + 1, pos, mv);
                    self.stack[s].mv = mv;
                    self.stack[s].cont = cont_row(pos, mv);
                    self.stack[s].move_count = 0;
                    self.stack[s + 2].strays = self.stack[s].strays;
                    let mut score = -self.qsearch(&next, -pc_beta, -pc_beta + 1, ply + 1);
                    let mut d = depth - 4;
                    if score >= pc_beta {
                        d = (d - ((score - pc_beta) / probcut_step()).min(2)).max(1);
                        score = -self.search(&next, -pc_beta, -pc_beta + 1, d, ply + 1, !cut_node);
                    }
                    if self.stopped {
                        self.keys.pop();
                        return 0;
                    }
                    if score >= pc_beta {
                        self.keys.pop();
                        self.sh.tt.store(key, mv, score, raw_eval, d + 1, BOUND_LOWER, tt_pv, ply);
                        return if is_mate(score) { score } else { soften(score, beta, probcut_keep()) };
                    }
                }
                self.keys.pop();
            }
        }

        // No hash move at a node expected to matter: search shallower first,
        // also at a cut node whose hash move comes from a much shallower search.
        if !testing
            && (pv_node || cut_node)
            && ((depth >= 4 && tt_move.is_none()) || (cut_node && depth >= 7 && tt_depth + iir_gap() < depth))
        {
            depth -= 1;
        }

        let mut picker = Picker::new(tt_move, self.stack[s].killer, false, None, rows, ply);
        let mut best_score = -INF;
        let mut best_move = Move::NONE;
        let mut tried = 0usize;
        let mut raised = 0;
        let mut quiets = [Move::NONE; 64];
        let mut noisies = [Move::NONE; 32];
        let (mut n_quiets, mut n_noisies) = (0, 0);

        // The part of the reduction that is the same for all of a node's moves.
        let mut node_r = -lmr_shift();
        node_r += lmr_w_improving() * !improving as i32 - trend * lmr_w_trend() / 16;
        node_r += lmr_w_cut() * cut_node as i32 + lmr_w_cut_nott() * (cut_node && tt_move.is_none()) as i32;
        node_r += lmr_w_all() * all_node as i32;
        node_r -= lmr_w_pv() * pv_node as i32;
        if tt_pv {
            node_r -= lmr_w_ttpv();
            node_r -= lmr_w_ttpv_high() * tt_score.is_some_and(|t| t > alpha) as i32;
            node_r -= lmr_w_ttpv_deep() * (tt_depth >= depth) as i32;
        }
        node_r -= doubt * lmr_w_doubt() / 16;
        node_r += lmr_w_stray() * self.stack[s].strays;
        let mut gap = 0;

        self.keys.push(pos.hash);
        while let Some(mv) = picker.next(pos, self) {
            if mv == excluded || !pos.is_legal(mv) {
                continue;
            }
            self.sh.tt.prefetch(pos.tt_key_after(mv));
            let quiet = !mv.is_noisy();
            let hist = if quiet {
                self.quiet_history(pos, mv, &rows)
            } else {
                hist_entry(&self.capt_hist, capt_index(pos, mv))
            };

            // Shallow pruning of moves that are unlikely to matter.
            if !root && best_score > -MATE_IN_MAX && pos.has_non_pawn_material(pos.stm) {
                let lmr_depth = (depth - (lmr(true, depth, tried) - hist * prune_hist() / 1024) / 1024).max(0);
                if quiet {
                    if tried as i32
                        >= ((lmp_base() + depth * depth) * lmp_mul() / 100).min(lmp_top()) / (2 - improving as i32)
                    {
                        picker.skip_quiets = true;
                        continue;
                    }
                    if !in_check
                        && lmr_depth <= fut_max()
                        && static_eval + (fut_base() + fut_mult() * lmr_depth).min(fut_flat()) + doubt * fut_doubt() / 64 <= alpha
                        && alpha < MATE_IN_MAX
                    {
                        // The skipped moves may be worth as much as that estimate.
                        if fut_best() != 0 && !is_mate(best_score) {
                            let estimate = static_eval + fut_base() + fut_mult() * lmr_depth;
                            best_score = best_score.max(estimate.min(alpha));
                        }
                        picker.skip_quiets = true;
                        continue;
                    }
                    if lmr_depth <= 4 && hist < -hist_prune() * depth {
                        continue;
                    }
                    // The loss allowed grows with depth, up to `see_deep`: past
                    // that no depth makes up for it, the first moves apart.
                    let loss = see_quiet() * lmr_depth * lmr_depth;
                    if (lmr_depth <= 8 && !pos.see_ge(mv, -loss))
                        || (loss > see_deep() && tried > 4 && !pos.see_ge(mv, -see_deep()))
                    {
                        continue;
                    }
                } else {
                    // A capture that cannot come near alpha even if it wins the piece.
                    if !in_check
                        && depth <= 6
                        && !mv.is_promo()
                        && alpha < MATE_IN_MAX
                        && static_eval
                            + capt_fut_base()
                            + capt_fut_mult() * depth
                            + SEE_VALUE[victim_of(pos, mv)]
                            + hist / 64
                            <= alpha
                    {
                        continue;
                    }
                    if depth <= 8 && !pos.see_ge(mv, -see_noisy() * depth - hist * see_noisy_hist() / 1024) {
                        continue;
                    }
                }
            }

            // Singular extension: if the hash move is much better than every
            // alternative, search it deeper.
            let mut ext = 0;
            if !root
                && depth >= se_depth() + (tt_pv && !pv_node) as i32
                && mv == tt_move
                && !testing
                && (ply as i32) < self.root_depth * 2
            {
                let e = entry.unwrap();
                if e.depth >= depth - se_tt_gap() && matches!(e.bound, BOUND_LOWER | BOUND_EXACT) && !is_mate(e.score) {
                    let width = se_margin() + se_ttpv() * (tt_pv && !pv_node) as i32;
                    let s_beta = e.score - depth * width / 16;
                    // The test's own cutoffs say nothing about this node's moves.
                    let cutoffs = [0, 1, 2].map(|i| self.stack[s + i].cutoffs);
                    self.stack[s].excluded = mv;
                    self.keys.pop();
                    let score = self.search(pos, s_beta - 1, s_beta, (depth - 1) / 2, ply, cut_node);
                    self.keys.push(pos.hash);
                    self.stack[s].excluded = Move::NONE;
                    for (i, c) in cutoffs.into_iter().enumerate() {
                        self.stack[s + i].cutoffs = c;
                    }
                    if self.stopped {
                        self.keys.pop();
                        return 0;
                    }
                    if score < s_beta {
                        ext = 1;
                        let short = s_beta - score + doubt * se_doubt() / 64 - se_pv() * pv_node as i32;
                        if short > se_double() && self.stack[s].double_exts <= se_cap() {
                            ext = 2 + ((quiet || (pv_node && se_pv_noisy() != 0)) && short > se_triple()) as i32;
                            self.stack[s].double_exts += 1;
                        }
                        gap = ((s_beta - score - gap_free()) * 1024 / gap_ply()).clamp(0, gap_max());
                    } else if s_beta >= beta {
                        // Even without the hash move something beats beta.
                        self.keys.pop();
                        return s_beta;
                    } else if !pv_node && score >= beta && !is_mate(score) {
                        // The bound was below beta, yet the other moves beat
                        // beta itself: as good a sign of several refutations.
                        self.keys.pop();
                        return soften(score, beta, mc_keep());
                    } else if e.score >= beta || cut_node {
                        ext = -se_back();
                    } else if e.score <= alpha {
                        ext = -1;
                    }
                }
            }

            // Too shallow to test, at a node expected to fail high although the
            // evaluation lies below alpha: all hope rests on the hash move.
            if ext == 0
                && mv == tt_move
                && cut_node
                && !testing
                && !in_check
                && depth < se_depth()
                && static_eval <= alpha - lone_margin()
                && entry.is_some_and(|e| matches!(e.bound, BOUND_LOWER | BOUND_EXACT))
            {
                ext = 1;
            }

            let mut next = *pos;
            next.make(mv);
            self.prefetch_corr(&next);
            self.nnue.push(ply + 1, pos, mv);
            self.stack[s].mv = mv;
            self.stack[s].cont = cont_row(pos, mv);
            tried += 1;
            self.stack[s].move_count = tried as i32;
            if tried == 2 && !root {
                // The hash move's double extension was its own.
                self.stack[s].double_exts = prev.double_exts;
            }
            self.stack[s + 2].strays = (self.stack[s].strays + (tried > 6) as i32).min(4);
            let nodes_before = self.nodes;
            let mut new_depth = depth - 1 + ext;
            let mut score = 0;

            // Late move reductions: later moves get a shallower look first.
            let full_window = pv_node && tried == 1;
            if depth >= 2 && tried > 1 + root as usize {
                // In 1/1024 ply, so that every signal counts by its weight.
                let mut r = lmr(quiet, depth, tried) + node_r + gap + lmr_w_raised() * raised;
                r -= lmr_w_check() * next.in_check() as i32;
                // The ply below has failed high several times since the node
                // above this one began: this move is likely refuted too.
                r += lmr_w_cutoffs() * (self.stack[s + 1].cutoffs > 3) as i32;
                if quiet {
                    r += lmr_w_tt_noisy() * tt_noisy as i32;
                    r -= hist * 1024 / lmr_hist_quiet();
                    if !in_check {
                        r += (alpha - static_eval).clamp(0, 128) * lmr_w_behind() / 16;
                    }
                } else {
                    r -= hist * 1024 / lmr_hist_noisy();
                }
                // Back to whole plies: a leftover fraction f of a ply counts
                // as one more with chance f, drawn from the child's hash, so
                // a weight between whole plies has the effect its value says.
                let r = (r + (next.hash & 1023) as i32) >> 10;
                // A move all signals speak for may even be searched deeper than
                // the first; at a PV node every scout looks a little further,
                // since overlooking something there costs most.
                let d = (new_depth - r).clamp(1, (new_depth + lmr_extend()).max(1)) + lmr_pv_deeper() * pv_node as i32;
                self.stack[s].reduction = (new_depth - d).max(0);
                score = -self.search(&next, -alpha - 1, -alpha, d, ply + 1, true);
                self.stack[s].reduction = 0;
                if score > alpha && d < new_depth {
                    // The reduced search surprised us; decide how deep to verify.
                    new_depth += (score > best_score + lmr_deeper() + 2 * new_depth) as i32;
                    new_depth -= (score < best_score + lmr_shallower()) as i32;
                    if d < new_depth {
                        score = -self.search(&next, -alpha - 1, -alpha, new_depth, ply + 1, !cut_node);
                    }
                    if quiet && !self.stopped {
                        let sign = if score > alpha { 1 } else { -1 };
                        let bonus = sign * Self::bonus(new_depth) * post_lmr() / 128;
                        self.update_cont(&rows.cont, pos.piece_on(mv.from()) * 64 + mv.to(), bonus);
                    }
                }
            } else if !full_window {
                // The first move of an expected cut node that no search has
                // recommended is only a guess: do not spend full depth on it.
                let guess = (cut_node && tt_move.is_none() && depth >= first_guess()) as i32;
                score = -self.search(&next, -alpha - 1, -alpha, new_depth - guess, ply + 1, !cut_node);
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
                    if tt_raise() != 0 && !root && mv != tt_move {
                        self.sh.tt.store(key, mv, score, raw_eval, depth, BOUND_LOWER, true, ply);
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
            return if testing {
                alpha
            } else if in_check {
                -MATE + ply as i32
            } else {
                0
            };
        }

        if best_score >= beta {
            self.stack[s].cutoffs += 1;
            // Reward the move that refuted this node, more when the static
            // evaluation had not seen it coming; penalise those tried before
            // it, the first ones most: they had the best claim.
            let surprise = !in_check && static_eval < beta;
            let bonus = Self::bonus(depth + surprise as i32);
            if !best_move.is_noisy() {
                self.stack[s].killer = best_move;
                self.update_quiet(pos, best_move, &rows, ply, bonus);
                let malus = bonus * hist_malus() / 100;
                for (i, &q) in quiets[..n_quiets].iter().enumerate() {
                    self.update_quiet(pos, q, &rows, ply, -malus * 64 / (64 + malus_fade() * i as i32));
                }
            } else {
                gravity(&mut self.capt_hist[capt_index(pos, best_move)], bonus);
            }
            for &n in &noisies[..n_noisies] {
                gravity(&mut self.capt_hist[capt_index(pos, n)], -bonus);
            }
            // A score far above beta from a shallow search is less certain
            // than its size suggests.
            if !is_mate(best_score) && !is_mate(beta) {
                best_score = (best_score * depth + beta) / (depth + 1);
            }
        } else if best_move.is_none() && !root && !testing && prev_quiet {
            // Every move here failed low, so the opponent's quiet move into
            // this node was better than its history says: reward it, more for
            // a deep or expected-to-matter node, for a late move, and when the
            // score here fell far short of what the evaluation promised.
            let weight = (depth > 6) as i32
                + (pv_node || cut_node) as i32
                + (prev.move_count > 10) as i32
                + (!in_check && best_score < static_eval - prior_short()) as i32;
            if weight > 0 {
                let bonus = Self::bonus(depth) * weight / 2;
                let pt = pos.piece_on(prev.mv.to()) * 64 + prev.mv.to();
                self.update_cont(&self.cont_rows(ply - 1), pt, bonus);
                gravity(&mut self.main_hist[main_index(pos.stm ^ 1, prev.threats, prev.mv)], bonus / 2);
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
            self.sh.tt.store(key, best_move, best_score, raw_eval, depth, bound, tt_pv, ply);

            // Teach the correction tables how far off the static evaluation was.
            if !in_check
                && !best_move.is_noisy()
                && !(bound == BOUND_LOWER && best_score <= static_eval)
                && !(bound == BOUND_UPPER && best_score >= static_eval)
                && !is_mate(best_score)
            {
                self.update_correction(pos, ply, best_score - static_eval, depth);
            }
        }
        best_score
    }

    /// History bonus for a result found at `depth`.
    #[inline(always)]
    fn bonus(depth: i32) -> i32 {
        (hist_mult() * depth - hist_sub()).min(hist_max())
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
        self.stack = [EMPTY_STACK; MAX_PLY + SS + 4];
        self.null_floor = 0;
        // The last search's quiet moves count less than what this one learns.
        for h in &mut self.main_hist {
            *h = (*h as i32 * hist_keep() / 128) as i16;
        }
        self.low_hist.fill(0);
        if let Some(net) = nnue::network() {
            self.nnue.reset(net, pos);
        }
        let game_len = self.keys.len();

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
                    Some(mtg) => t / mtg.clamp(1, 40) + inc * 3 / 4,
                    None => t / 22 + inc * 3 / 4,
                };
                soft_ms = (base * tm_soft() as u64 / 100).min(t);
                self.hard_ms = (base * 4).min(t * 6 / 10).max(1);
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
        // Running mean of the root scores: steadier than the last one alone.
        let mut mean = 0;
        // Scores of the last iterations, for `limits.settle`.
        let mut recent = [0i32; 16];
        // The first move of the last line printed.
        let mut printed = Move::NONE;

        for depth in 1..=max_depth {
            self.root_depth = depth;
            self.seldepth = 0;
            let mut delta = asp_delta();
            let (mut alpha, mut beta) = (-INF, INF);
            if depth >= 4 {
                delta += mean * mean / 16000;
                alpha = (mean - delta).max(-INF);
                beta = (mean + delta).min(INF);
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
                    alpha = alpha.max(beta - delta);
                    beta = (v + delta).min(INF);
                    reduction = (reduction + 1).min(3);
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
                // Then its line is the last one reported, so that the move
                // played and the score a GUI adjudicates on belong together.
                if main && !limits.silent && result.depth > 0 && result.best != printed {
                    let line: &[Move] = if self.root_pv.first() == Some(&result.best) { &self.root_pv } else { &[] };
                    self.print_info(depth, self.root_score, " lowerbound", line);
                }
                break;
            }
            result.score = score;
            result.depth = depth;
            mean = if depth == 1 || is_mate(score) { score } else { (mean + score) / 2 };

            if main {
                if !limits.silent {
                    self.print_info(depth, score, "", &self.pv[..self.pv_len[0]]);
                    printed = self.pv[..self.pv_len[0]].first().copied().unwrap_or(self.root_best);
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
                    if score.abs() < MATE_IN_MAX {
                        // More time while the score falls, measured against the
                        // last iteration and against the previous search.
                        let fall = |before: i32| if before.abs() < MATE_IN_MAX { (before - score) as f64 } else { 0.0 };
                        scale *= (0.86 + 0.010 * fall(last_score) + 0.025 * fall(self.prev_score)).clamp(0.81, 1.5);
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

    /// One `info` line: `line` is the principal variation (the best root
    /// move alone if empty), `bound` is "" or " lowerbound".
    fn print_info(&self, depth: i32, score: i32, bound: &str, line: &[Move]) {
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
        for m in line {
            pv.push(' ');
            pv.push_str(&m.to_uci());
        }
        if pv.is_empty() {
            pv = format!(" {}", self.root_best.to_uci());
        }
        println!(
            "info depth {depth} seldepth {} score {score_str}{bound} nodes {nodes} nps {} hashfull {} time {ms} pv{pv}",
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
