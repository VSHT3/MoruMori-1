//! Alpha-beta search: iterative deepening with aspiration windows, principal
//! variation search, a shared transposition table, staged move ordering driven
//! by history tables, and the usual family of reductions, extensions and
//! pruning rules. One `Worker` per thread; threads cooperate only through the
//! transposition table (Lazy SMP).

use crate::attacks::{bishop_attacks, knight_attacks, pawn_attacks, rook_attacks};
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
const CORR_MAX: i32 = 32 * CORR_GRAIN;
const PAWN_HIST: usize = 1024;
/// Stack slots before ply 0, so look-backs never go out of bounds.
const SS: usize = 4;
const PV_W: usize = MAX_PLY + 1;

/// Late-move reduction amounts, [is_quiet][depth][move number].
static LMR: [[[AtomicI32; 64]; 64]; 2] = [const { [const { [const { AtomicI32::new(0) }; 64] }; 64] }; 2];

/// Fill the reduction table. Must run once at startup, and again whenever
/// a tuning parameter changes.
pub fn init_tables() {
    let (noisy_base, noisy_div) = (lmr_noisy_base() as f64 / 100.0, lmr_noisy_div() as f64 / 100.0);
    let (quiet_base, quiet_div) = (lmr_quiet_base() as f64 / 100.0, lmr_quiet_div() as f64 / 100.0);
    for d in 1..64 {
        for m in 1..64 {
            let x = (d as f64).ln() * (m as f64).ln();
            LMR[0][d][m].store((noisy_base + x / noisy_div) as i32, Relaxed);
            LMR[1][d][m].store((quiet_base + x / quiet_div) as i32, Relaxed);
        }
    }
}

#[inline(always)]
fn lmr(quiet: bool, depth: i32, moves: usize) -> i32 {
    LMR[quiet as usize][depth.min(63) as usize][moves.min(63)].load(Relaxed)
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

/// The piece-count group of `pos`, as the network's output groups count it:
/// 0 for 2-5 pieces, 1 for 6-9, ..., 7 for 30-32.
#[inline(always)]
fn phase(pos: &Position) -> u32 {
    (pos.occ().count_ones().saturating_sub(2) / 4).min(7)
}

/// `v` at `pct` percent. With the default 100 it is `v` itself, at no cost.
#[inline(always)]
fn scaled(v: i32, pct: i32) -> i32 {
    if pct == 100 { v } else { v * pct / 100 }
}

/// What the search's centipawn margins are multiplied by in this phase.
/// What a centipawn is worth in results differs by phase (measured on our
/// own games: the scale that fits results is 87 with 26-32 pieces and 212
/// with 2-9), and so does the size of the evaluation's errors, so the
/// margins that suit one phase need not suit another: `margin_mul_*` let
/// the tuner decide by playing. The evaluation itself is scaled apart
/// (`eval_mul_*`), which also moves how positions of different phases
/// compare.
#[inline(always)]
fn margin_pct(pos: &Position) -> i32 {
    match phase(pos) {
        0 => margin_mul_0(),
        1 => margin_mul_1(),
        2 => margin_mul_2(),
        3 => margin_mul_3(),
        4 => margin_mul_4(),
        5 => margin_mul_5(),
        6 => margin_mul_6(),
        _ => margin_mul_7(),
    }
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
        let mut s = if self.checks[pt] & bit(to) != 0 { order_check() } else { 0 };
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
                        let mut s = SEE_VALUE[victim] * 16 + hist_entry(&w.capt_hist, capt_index(pos, m));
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
                    if !self.unsorted_exchanges && !pos.see_ge(m, -score / 64) {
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
                    let pawns = pawn_row(pos);
                    let danger = Danger::new(pos);
                    for i in start..self.list.len {
                        let m = self.list.get(i);
                        let piece = pos.piece_on(m.from());
                        let pt = piece * 64 + m.to();
                        let mut s = w.quiet_history(pos, m, &self.cont, self.threats)
                            + danger.score(piece % 6, m.from(), m.to());
                        if f_pawn_hist() != 0 {
                            s += w.pawn_hist[pawns + pt] as i32;
                        }
                        self.set_score(i, s);
                    }
                    self.cur = start;
                    self.end = self.list.len;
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
        self.pawn_hist.fill(0);
        self.capt_hist.fill(0);
        self.cont_hist.fill(0);
        self.pawn_corr.fill(0);
        self.nonpawn_corr.fill(0);
        self.piece_corr.fill(0);
        self.prev_score = NO_SCORE;
    }

    /// Static evaluation of `pos` (the position at `ply`) for the side to
    /// move: the neural network if one is loaded, otherwise the hand-written
    /// evaluation. The network's number is scaled by a tunable percentage
    /// per piece-count group (`eval_mul_*`, all 100 by default).
    #[inline(always)]
    fn evaluate(&mut self, pos: &Position, ply: usize) -> i32 {
        match nnue::network() {
            Some(net) => {
                let pct = match phase(pos) {
                    0 => eval_mul_0(),
                    1 => eval_mul_1(),
                    2 => eval_mul_2(),
                    3 => eval_mul_3(),
                    4 => eval_mul_4(),
                    5 => eval_mul_5(),
                    6 => eval_mul_6(),
                    _ => eval_mul_7(),
                };
                scaled(self.nnue.evaluate(net, pos, ply), pct)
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
        hist_entry(&self.main_hist, main_index(pos.stm, threats, mv))
            + hist_entry(&self.cont_hist, rows[0] + pt)
            + hist_entry(&self.cont_hist, rows[1] + pt)
            + hist_entry(&self.cont_hist, rows[2] + pt)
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
    fn corrected(&self, pos: &Position, mut raw: i32) -> i32 {
        if f_halfmove() != 0 {
            // The fifty-move counter running up drains the winning chances.
            raw = raw * (200 - (pos.halfmove as i32).min(100)) / 200;
        }
        let [p, w, b] = Self::corr_indices(pos);
        let mut corr = self.pawn_corr[p] as i32 * corr_pawn()
            + (self.nonpawn_corr[w] as i32 + self.nonpawn_corr[b] as i32) * corr_nonpawn();
        if f_piece_corr() != 0 {
            let [minor, major] = Self::piece_corr_indices(pos);
            corr += (self.piece_corr[minor] as i32 + self.piece_corr[major] as i32) * corr_piece();
        }
        (raw + corr / 256 / CORR_GRAIN).clamp(-MATE_IN_MAX + 1, MATE_IN_MAX - 1)
    }

    fn update_correction(&mut self, pos: &Position, diff: i32, depth: i32) {
        let [p, w, b] = Self::corr_indices(pos);
        let weight = (depth + 1).min(16);
        let target = diff.clamp(-CORR_MAX / CORR_GRAIN * 4, CORR_MAX / CORR_GRAIN * 4) * CORR_GRAIN;
        let upd = |e: &mut i16| {
            let v = (*e as i32 * (256 - weight) + target * weight) / 256;
            *e = v.clamp(-CORR_MAX, CORR_MAX) as i16;
        };
        upd(&mut self.pawn_corr[p]);
        upd(&mut self.nonpawn_corr[w]);
        upd(&mut self.nonpawn_corr[b]);
        if f_piece_corr() != 0 {
            let [minor, major] = Self::piece_corr_indices(pos);
            upd(&mut self.piece_corr[minor]);
            upd(&mut self.piece_corr[major]);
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
        if self.is_draw(pos, ply) {
            return 0;
        }
        if ply >= MAX_PLY - 1 {
            return if pos.in_check() { 0 } else { self.evaluate(pos, ply) };
        }
        let pv_node = beta - alpha > 1;
        let in_check = pos.in_check();

        let entry = self.sh.tt.probe(pos.hash, ply);
        let mut tt_move = Move::NONE;
        if let Some(e) = entry {
            tt_move = e.mv;
            if !pv_node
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
            static_eval = self.corrected(pos, raw_eval);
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
                if f_fh_damp() != 0 && best.abs() < MATE_IN_MAX {
                    best = (best + beta) / 2;
                }
                if entry.is_none_or(|e| e.bound == BOUND_NONE) {
                    self.sh.tt.store(pos.hash, Move::NONE, best, raw_eval, 0, BOUND_LOWER, false, ply);
                }
                return best;
            }
            alpha = alpha.max(best);
        }

        if !in_check && !tt_move.is_noisy() {
            tt_move = Move::NONE;
        }
        let threats = if in_check && f_threat_hist() != 0 { pos.attacks_by(pos.stm ^ 1) } else { 0 };
        let mut picker = Picker::new(tt_move, Move::NONE, true, self.cont_rows(ply), threats);
        // Out of check every capture is judged by exchange evaluation below,
        // so the picker need not do it as well.
        picker.unsorted_exchanges = !in_check && f_qs_see() != 0;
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
                } else {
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
                    }
                    self.sh.tt.prefetch(pos.key_after(mv));
                    if !pos.see_ge(mv, 0) {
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
        self.sh.tt.store(pos.hash, best_move, best, raw_eval, 0, bound, false, ply);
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

        let excluded = self.stack[s].excluded;
        let entry = if excluded.is_none() { self.sh.tt.probe(pos.hash, ply) } else { None };
        let tt_move = entry.map_or(Move::NONE, |e| e.mv);
        let tt_pv = pv_node || entry.is_some_and(|e| e.pv);
        if let Some(e) = entry {
            if !pv_node
                && e.depth >= depth
                && pos.halfmove < 90
                && (e.bound == BOUND_EXACT
                    || (e.bound == BOUND_LOWER && e.score >= beta)
                    || (e.bound == BOUND_UPPER && e.score <= alpha))
            {
                return e.score;
            }
        }

        // Static evaluation, and a sharper estimate when the table has one.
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
            static_eval = self.corrected(pos, raw_eval);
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
            prev == NO_SCORE || static_eval > prev
        };
        self.stack[s + 1].killer = Move::NONE;
        self.stack[s + 1].excluded = Move::NONE;
        self.stack[s].double_exts = if root { 0 } else { self.stack[s - 1].double_exts };
        self.stack[s + 2].cutoffs = 0;

        // A quiet move after which the evaluation swung towards the mover was
        // probably a good one, whatever the search later says.
        if !in_check && !root && excluded.is_none() {
            let prev = self.stack[s - 1];
            if !prev.mv.is_none() && !prev.mv.is_noisy() && prev.static_eval != NO_SCORE {
                let bonus = (-8 * (prev.static_eval + static_eval)).clamp(-1200, 1200);
                gravity(&mut self.main_hist[main_index(pos.stm ^ 1, prev.threats, prev.mv)], bonus);
            }
        }

        // Margins in centipawns, at this phase's percentage (`margin_mul_*`).
        let ms = margin_pct(pos);
        if !pv_node && !in_check && excluded.is_none() {
            // Reverse futility: so far ahead that a shallow search will not change it.
            if depth <= 8
                && (f_rfp_ttpv() == 0 || !tt_pv)
                && eval - scaled(rfp_margin() * (depth - improving as i32), ms) >= beta
                && eval < MATE_IN_MAX
                && beta > -MATE_IN_MAX
            {
                return (eval + beta) / 2;
            }

            // Razoring: so far behind that only tactics could help.
            if depth <= 3 && eval + scaled(razor_margin() * depth, ms) < alpha && alpha < MATE_IN_MAX {
                let score = self.qsearch(pos, alpha, alpha + 1, ply);
                if score <= alpha {
                    return score;
                }
            }

            // Null move: if passing still beats beta, the position is too good.
            if depth >= 3
                && (f_nmp_cut() == 0 || cut_node)
                && eval >= beta
                && static_eval >= beta - scaled(nmp_margin_depth() * depth - nmp_margin_base(), ms)
                && !self.stack[s - 1].mv.is_none()
                && pos.has_non_pawn_material(pos.stm)
                && ply >= self.nmp_min_ply
                && beta > -MATE_IN_MAX
            {
                let r = nmp_base() + depth / 3 + ((eval - beta) / scaled(nmp_eval_div(), ms).max(1)).min(3);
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
            let pc_beta = beta + scaled(probcut_margin(), ms);
            if depth >= 5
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
                    let mut score = -self.qsearch(&next, -pc_beta, -pc_beta + 1, ply + 1);
                    if score >= pc_beta {
                        score = -self.search(&next, -pc_beta, -pc_beta + 1, depth - 4, ply + 1, !cut_node);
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
        if depth >= 4 && tt_move.is_none() && (pv_node || cut_node) && excluded.is_none() {
            depth -= 1;
        }

        let rows = self.cont_rows(ply);
        let threats = if f_threat_hist() != 0 { pos.attacks_by(pos.stm ^ 1) } else { 0 };
        self.stack[s].threats = threats;
        let mut picker = Picker::new(tt_move, self.stack[s].killer, false, rows, threats);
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
                self.quiet_history(pos, mv, &rows, threats)
            } else {
                hist_entry(&self.capt_hist, capt_index(pos, mv))
            };

            // Shallow pruning of moves that are unlikely to matter.
            if !root && best_score > -MATE_IN_MAX && pos.has_non_pawn_material(pos.stm) {
                let lmr_depth = (depth - lmr(true, depth, tried)).max(0);
                if quiet {
                    if tried as i32 >= (3 + depth * depth) / (2 - improving as i32) {
                        picker.skip_quiets = true;
                        continue;
                    }
                    if !in_check
                        && lmr_depth <= 8
                        && static_eval + scaled(fut_base() + fut_mult() * lmr_depth, ms) <= alpha
                        && alpha < MATE_IN_MAX
                    {
                        picker.skip_quiets = true;
                        continue;
                    }
                    if lmr_depth <= 4 && hist < -hist_prune() * depth {
                        continue;
                    }
                    if lmr_depth <= 8 && !pos.see_ge(mv, -see_quiet() * lmr_depth * lmr_depth) {
                        continue;
                    }
                } else {
                    // A capture that cannot come near alpha even if it wins the piece.
                    if f_capt_fut() != 0 && !in_check && lmr_depth <= 6 && !mv.is_promo() && alpha < MATE_IN_MAX {
                        let victim = if mv.is_en_passant() { PAWN } else { pos.piece_on(mv.to()) % 6 };
                        if static_eval + 250 + 200 * lmr_depth + SEE_VALUE[victim] + hist / 8 <= alpha {
                            continue;
                        }
                    }
                    if depth <= 8 && !pos.see_ge(mv, -see_noisy() * depth) {
                        continue;
                    }
                }
            }

            // Singular extension: if the hash move is much better than every
            // alternative, search it deeper.
            let mut ext = 0;
            if !root
                && depth >= 8
                && mv == tt_move
                && excluded.is_none()
                && (ply as i32) < self.root_depth * 2
            {
                let e = entry.unwrap();
                if e.depth >= depth - 3 && e.bound != BOUND_UPPER && e.score.abs() < MATE_IN_MAX {
                    let s_beta = e.score - scaled(depth * se_margin() / 16, ms);
                    self.stack[s].excluded = mv;
                    self.keys.pop();
                    let score = self.search(pos, s_beta - 1, s_beta, (depth - 1) / 2, ply, cut_node);
                    self.keys.push(pos.hash);
                    self.stack[s].excluded = Move::NONE;
                    if self.stopped {
                        self.keys.pop();
                        return 0;
                    }
                    if score < s_beta {
                        ext = 1;
                        if !pv_node && score < s_beta - scaled(se_double(), ms) && self.stack[s].double_exts <= 8 {
                            ext = 2 + (quiet && score < s_beta - scaled(se_triple(), ms)) as i32;
                            self.stack[s].double_exts += 1;
                        }
                    } else if s_beta >= beta {
                        // Even without the hash move something beats beta.
                        self.keys.pop();
                        return s_beta;
                    } else if e.score >= beta {
                        ext = -2;
                    } else if cut_node {
                        ext = -2;
                    } else if e.score <= alpha {
                        ext = -1;
                    }
                }
            }

            let mut next = *pos;
            next.make(mv);
            self.prefetch_corr(&next);
            self.nnue.push(ply + 1, pos, mv);
            self.stack[s].mv = mv;
            self.stack[s].cont = pos.piece_on(mv.from()) * 64 + mv.to();
            tried += 1;
            self.stack[s].move_count = tried as i32;
            let nodes_before = self.nodes;
            let mut new_depth = depth - 1 + ext;
            let mut score = 0;

            // Late move reductions: later moves get a shallower look first.
            let full_window = pv_node && tried == 1;
            if depth >= 2 && tried > 1 + root as usize {
                // In 1/1024 ply, so each term can be weighed finely by tuning;
                // the default weights are whole plies, as before.
                let mut r = lmr(quiet, depth, tried) * 1024;
                r += lmr_w_improving() * !improving as i32;
                r += lmr_w_cut() * cut_node as i32;
                r -= lmr_w_pv() * pv_node as i32;
                r -= lmr_w_ttpv() * tt_pv as i32;
                r -= lmr_w_check() * next.in_check() as i32;
                r += lmr_w_tt_noisy() * (quiet && tt_noisy) as i32;
                // The ply below has failed high more than three times since
                // the node above this one began: this move is likely refuted too.
                r += lmr_w_cutoffs() * (self.stack[s + 1].cutoffs > 3) as i32;
                r -= (hist / if quiet { lmr_hist_quiet() } else { lmr_hist_noisy() }) * 1024;
                // Back to whole plies: a leftover fraction f of a ply counts
                // as one more with chance f, drawn from the child's hash, so
                // a weight between whole plies has the effect its value says.
                // Plain division made each weight a step function (any
                // `lmr_w_cut` from 2048 to 3071 gave one search, 1024 to 2047
                // another), on which the tuner sees no slope. With whole-ply
                // weights, the defaults, the result is that of plain division.
                let r = (r + (next.hash & 1023) as i32) >> 10;
                let d = (new_depth - r).clamp(1, new_depth.max(1));
                self.stack[s].reduction = new_depth - d;
                score = -self.search(&next, -alpha - 1, -alpha, d, ply + 1, true);
                self.stack[s].reduction = 0;
                if score > alpha && d < new_depth {
                    // The reduced search surprised us; decide how deep to verify.
                    new_depth += (score > best_score + lmr_deeper() + 2 * new_depth) as i32;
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

        if best_score >= beta {
            self.stack[s].cutoffs += 1;
            // Reward the move that refuted this node; penalise those tried before it.
            let bonus = (hist_mult() * depth - hist_sub()).min(hist_max());
            if !best_move.is_noisy() {
                self.stack[s].killer = best_move;
                self.update_quiet(pos, best_move, &rows, bonus, threats);
                for &q in &quiets[..n_quiets] {
                    self.update_quiet(pos, q, &rows, -bonus, threats);
                }
            } else {
                gravity(&mut self.capt_hist[capt_index(pos, best_move)], bonus);
            }
            for &n in &noisies[..n_noisies] {
                gravity(&mut self.capt_hist[capt_index(pos, n)], -bonus);
            }
        } else if best_move.is_none() && !root && excluded.is_none() {
            // Every move here failed low, so the opponent's quiet move into
            // this node was better than its history says: reward it, more
            // for a deep or expected-to-matter node and for a late move.
            let prev = self.stack[s - 1];
            if !prev.mv.is_none() && !prev.mv.is_noisy() {
                let weight = (depth > 6) as i32 + (pv_node || cut_node) as i32 + (prev.move_count > 10) as i32;
                if weight > 0 {
                    let bonus = (hist_mult() * depth - hist_sub()).min(hist_max()) * weight / 2;
                    let pt = pos.piece_on(prev.mv.to()) * 64 + prev.mv.to();
                    for row in self.cont_rows(ply - 1) {
                        if row != CONT_NONE * 768 {
                            gravity(&mut self.cont_hist[row + pt], bonus);
                        }
                    }
                    gravity(&mut self.main_hist[main_index(pos.stm ^ 1, prev.threats, prev.mv)], bonus / 2);
                }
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
            self.sh.tt.store(pos.hash, best_move, best_score, raw_eval, depth, bound, tt_pv, ply);

            // Teach the correction tables how far off the static evaluation was.
            if !in_check
                && !best_move.is_noisy()
                && !(bound == BOUND_LOWER && best_score <= static_eval)
                && !(bound == BOUND_UPPER && best_score >= static_eval)
                && best_score.abs() < MATE_IN_MAX
            {
                self.update_correction(pos, best_score - static_eval, depth);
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
        self.stack = [EMPTY_STACK; MAX_PLY + SS + 4];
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
                let add = inc * tm_inc() as u64 / 100;
                let base = match limits.movestogo {
                    Some(mtg) => t / mtg.clamp(1, 40) + add,
                    None => t / tm_div() as u64 + add,
                };
                // Time where the games are decided: tm_full percent of the
                // budget with 26 or more pieces on the board, tm_few percent
                // with 10 or fewer, a straight line between; and tm_decided
                // percent once the last search's score was beyond 400 (a
                // straight line from 100 at a score of 100).
                let pieces = pos.occ().count_ones() as i64;
                let by_phase = tm_few() as i64 + (tm_full() - tm_few()) as i64 * (pieces - 10).clamp(0, 16) / 16;
                let lead = if self.prev_score == NO_SCORE { 0 } else { self.prev_score.abs() as i64 };
                let by_score = 100 + (tm_decided() - 100) as i64 * (lead - 100).clamp(0, 300) / 300;
                let soft = base * tm_soft() as u64 / 100 * by_phase as u64 / 100 * by_score as u64 / 100;
                soft_ms = soft.min(t);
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
        // The first move of the last line printed.
        let mut printed = Move::NONE;

        for depth in 1..=max_depth {
            self.root_depth = depth;
            self.seldepth = 0;
            let mut delta = scaled(asp_delta(), margin_pct(pos));
            let (mut alpha, mut beta) = (-INF, INF);
            if depth >= 4 {
                delta += result.score * result.score / 16000;
                alpha = (result.score - delta).max(-INF);
                beta = (result.score + delta).min(INF);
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
                        * (tm_stab_base() as f64 / 100.0 - tm_stability() as f64 / 100.0 * stability.min(10) as f64);
                    if f_tm_fall() != 0 && score.abs() < MATE_IN_MAX {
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
