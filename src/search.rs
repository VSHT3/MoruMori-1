//! Alpha-beta search: iterative deepening with aspiration windows, principal
//! variation search, a shared transposition table and staged move ordering.
//! One `Worker` per thread; threads cooperate only through the transposition
//! table (Lazy SMP) and, behind the `f_smp_*` switches, through some of the
//! tables they learn.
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
use std::sync::atomic::{AtomicBool, AtomicI16, AtomicI32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

/// One ply in the units effort is counted in.
const PLY: i32 = 1024;
const HIST_MAX: i32 = 16384;
/// Continuation history is kept apart for quiet and noisy earlier moves.
const CONT_CLASSES: usize = 2;
/// Continuation-history row used when there is no previous move.
const CONT_NONE: usize = CONT_CLASSES * 768;
/// Slots a side of one thread's correction table, as a power of two;
/// `corr_bits` says how many are used.
const CORR_BITS: u32 = 16;
/// Correction tables: pawns, White's pieces, Black's pieces, minor pieces and
/// kings, the last two moves, the last move and the one three plies before it.
const CORR_TABLES: usize = 6;
const CORR_GRAIN: i32 = 256;
/// Rows of one thread's pawn history (a power of two).
const PAWN_HIST: usize = 512;
/// Plies from the root with a quiet history of their own.
const LOW_PLIES: usize = 4;
/// Stack slots before ply 0, so look-backs never go out of bounds.
const SS: usize = 5;
const PV_W: usize = MAX_PLY + 1;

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
    turns: Turns,
    voices: Vec<Voice>,
}

impl Shared {
    pub fn new(hash_mb: usize, threads: usize) -> Arc<Shared> {
        Arc::new(Shared {
            tt: TT::new(hash_mb),
            stop: AtomicBool::new(false),
            nodes: (0..threads).map(|_| AtomicU64::new(0)).collect(),
            turns: Turns::new(threads),
            voices: (0..threads).map(|_| Voice::default()).collect(),
        })
    }
    pub fn threads(&self) -> usize {
        self.nodes.len()
    }
    pub fn total_nodes(&self) -> u64 {
        self.nodes.iter().map(|n| n.load(Relaxed)).sum()
    }
}

/// Threads that search in turns, `smp_turns` nodes each (tests only; 0, the
/// default, lets them run freely). One thread runs at a time and the order is
/// fixed, so a search with several threads repeats exactly, does not depend
/// on the load of the machine, and occupies one processor.
struct Turns {
    /// The thread whose turn it is, and which threads are still searching.
    state: Mutex<(usize, Vec<bool>)>,
    bell: Vec<Condvar>,
}

impl Turns {
    fn new(threads: usize) -> Turns {
        Turns {
            state: Mutex::new((0, vec![false; threads])),
            bell: (0..threads).map(|_| Condvar::new()).collect(),
        }
    }

    /// Before the threads start: all of them take part, the first begins.
    fn deal(&self) {
        let mut state = self.state.lock().unwrap();
        state.0 = 0;
        state.1.fill(true);
    }

    fn wait(&self, id: usize) {
        let state = self.state.lock().unwrap();
        drop(self.bell[id].wait_while(state, |s| s.0 != id).unwrap());
    }

    /// End the turn of `id`, for good if it is `leaving`; otherwise return
    /// when its next one begins.
    fn pass(&self, id: usize, leaving: bool) {
        let mut state = self.state.lock().unwrap();
        state.1[id] = !leaving;
        let n = state.1.len();
        let Some(next) = (1..=n).map(|k| (id + k) % n).find(|&i| state.1[i]) else { return };
        state.0 = next;
        self.bell[next].notify_one();
        if !leaving {
            drop(self.bell[id].wait_while(state, |s| s.0 != id).unwrap());
        }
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
    /// When the clock began to run, if that was before the search did.
    pub start: Option<Instant>,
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
    /// Plies the singular test has added on the path to this node.
    extended: i32,
    /// Squares the opponent attacked when the move at this ply was chosen.
    threats: u64,
    /// Beta cutoffs seen at this ply since the grandparent node was entered.
    cutoffs: i32,
    /// Effort the move at this ply was spared, while its reduced search runs.
    spared: i32,
    /// Number of the move at this ply in its node (0 when ProbCut made it).
    number: i32,
    /// The node is or was on a principal variation.
    former_pv: bool,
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
    main_hist: Vec<i16>, // [side][from attacked][to attacked][from-to]
    /// [pawn hash][piece-to]; shared by all threads under `f_smp_pawn`.
    pawn_hist: Table,
    /// Rows of `pawn_hist` less one.
    pawn_mask: usize,
    capt_hist: Vec<i16>, // [piece][to][captured type][to attacked]
    cont_hist: Vec<i16>, // [previous move's class and piece-to (+1 empty row)][piece-to]
    low_hist: Vec<i16>,  // [ply][from-to]
    /// [table][side][hash]; shared by all threads under `f_smp_corr`.
    corr: Table,
    /// Slots a side of `corr` beyond `CORR_BITS`, as a power of two.
    corr_extra: u32,
    /// What this thread's fractions of a ply are drawn with (`f_smp_dither`).
    salt: u64,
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
    /// The last iteration this search finished.
    finished: i32,
    start: Instant,
    hard_ms: u64,
    node_limit: u64,
    stopped: bool,
    node_time: u64,
    /// Root score of the previous search, for the time manager.
    prev_score: i32,
}

/// A learned table that several threads may read and write. An entry is
/// loaded and stored whole, without locks: of two lessons taught at the same
/// moment one can be lost, which is all that a race can do. For one thread
/// these are plain loads and stores.
type Table = Arc<[AtomicI16]>;

fn table(entries: usize) -> Table {
    (0..entries).map(|_| AtomicI16::new(0)).collect()
}

fn wipe(table: &Table) {
    for e in table.iter() {
        e.store(0, Relaxed);
    }
}

/// A shared table has room for what every thread would have kept in its own:
/// this many times the slots of one thread's, as a power of two.
fn room(threads: usize) -> u32 {
    threads.next_power_of_two().trailing_zeros()
}

/// A history entry moved towards `bonus`: steps shrink as it nears its limit.
#[inline(always)]
fn learned(entry: i16, bonus: i32) -> i16 {
    let b = bonus.clamp(-HIST_MAX, HIST_MAX);
    let v = entry as i32;
    (v + b - v * b.abs() / HIST_MAX) as i16
}

#[inline(always)]
fn learn(entry: &mut i16, bonus: i32) {
    *entry = learned(*entry, bonus);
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

/// `hist_entry` for a table that threads may share.
#[inline(always)]
fn shared_entry(table: &[AtomicI16], i: usize) -> i32 {
    debug_assert!(i < table.len());
    unsafe { table.get_unchecked(i).load(Relaxed) as i32 }
}

#[inline(always)]
fn victim(pos: &Position, mv: Move) -> usize {
    if mv.is_en_passant() {
        PAWN
    } else if mv.is_capture() {
        pos.piece_on(mv.to()) % 6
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
const ST_LATE_QUIET: u8 = 7;
const ST_DONE: u8 = 8;

/// The picker compares this many keys at a time.
const GROUP: usize = 8;

/// Hands out moves one at a time, most promising first, generating each
/// class only when it is reached: hash move, captures that keep material,
/// killer, quiet moves by history, losing captures, then the quiets that
/// history speaks against.
struct Picker {
    list: MoveList,
    /// Ordering key of each generated move (`set_score`); slots are written
    /// before use.
    keys: [std::mem::MaybeUninit<i32>; MAX_MOVES + GROUP],
    cur: usize,
    end: usize,
    bad_end: usize,
    /// First quiet left for the last stage.
    late: usize,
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
            late: 0,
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
            let pt = piece % 6;
            let mut s = w.quiet_history(pos, m, at)
                + at.danger.stake(pt, from, to) * order_threat() / 32;
            s += order_check() * at.danger.gives_check(pt, to) as i32;
            s += order_attack() * at.danger.attacks_dearer(pt, to) as i32;
            if let Some(low) = at.low {
                s += hist_entry(&w.low_hist, low + m.from_to()) * hist_w_low() / 128;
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
                hist[0].add(i).write(hist_entry(&w.main_hist, main_index(pos.stm, at.danger.by_any, m)) as i16);
                hist[1].add(i).write(shared_entry(&w.pawn_hist, at.pawns + pt) as i16);
                hist[2].add(i).write(hist_entry(&w.cont_hist, at.rows[0] + pt) as i16);
                hist[3].add(i).write(hist_entry(&w.cont_hist, at.rows[1] + pt) as i16);
                hist[4].add(i).write(hist_entry(&w.cont_hist, at.rows[2] + pt) as i16);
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
                    pos.gen_moves(&mut self.list, true, false);
                    for i in 0..self.list.len {
                        let m = self.list.get(i);
                        // Quiescence does not work out what is attacked: it
                        // takes the mean of both answers.
                        let history = match at {
                            Some(at) => hist_entry(&w.capt_hist, capt_index(pos, at.danger.by_any, m)),
                            None => {
                                let i = capt_index(pos, 0, m);
                                (hist_entry(&w.capt_hist, i) + hist_entry(&w.capt_hist, i + 1)) / 2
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
                    let start = self.list.len;
                    if let (false, Some(at)) = (self.skip_quiets, at) {
                        pos.gen_moves(&mut self.list, false, true);
                        self.score_quiets(pos, w, at, start);
                    }
                    self.cur = start;
                    self.late = start;
                    self.end = self.list.len;
                    self.seal();
                    self.stage = ST_QUIET;
                }
                ST_QUIET | ST_LATE_QUIET => {
                    if self.skip_quiets || self.cur == self.end {
                        self.late = self.end;
                        self.stage = if self.stage == ST_QUIET { ST_BAD_NOISY } else { ST_DONE };
                        self.cur = 0;
                        continue;
                    }
                    let (m, score) = self.pick_best();
                    if m == self.tt || m == self.killer {
                        continue;
                    }
                    if self.stage == ST_QUIET && score < -order_late() {
                        // `pick_best` spent the key of the move it chose.
                        self.late = self.cur - 1;
                        self.set_score(self.late, score);
                        self.stage = ST_BAD_NOISY;
                        self.cur = 0;
                        continue;
                    }
                    return Some(m);
                }
                ST_BAD_NOISY => {
                    if self.cur == self.bad_end {
                        self.stage = ST_LATE_QUIET;
                        self.cur = self.late;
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
        Worker::with_tables(id, sh, table(PAWN_HIST * 768), table((CORR_TABLES * 2) << CORR_BITS))
    }

    /// One worker for each thread of `sh`, with the tables they share.
    pub fn team(sh: &Arc<Shared>) -> Vec<Worker> {
        let threads = sh.threads();
        let pawn = (f_smp_pawn() != 0).then(|| table((PAWN_HIST * 768) << room(threads)));
        let corr = (f_smp_corr() != 0).then(|| table((CORR_TABLES * 2) << (CORR_BITS + room(threads))));
        let own = |shared: &Option<Table>, entries| shared.clone().unwrap_or_else(|| table(entries));
        (0..threads)
            .map(|id| {
                let (pawn, corr) = (own(&pawn, PAWN_HIST * 768), own(&corr, (CORR_TABLES * 2) << CORR_BITS));
                Worker::with_tables(id, sh.clone(), pawn, corr)
            })
            .collect()
    }

    fn with_tables(id: usize, sh: Arc<Shared>, pawn_hist: Table, corr: Table) -> Worker {
        // Four threads split the unit interval evenly among them, whatever
        // the main thread draws: u, 1 - u, and both moved by a half.
        let salt = match id {
            0..4 => [0, 1023, 512, 511][id],
            _ => (id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 54,
        };
        Worker {
            id,
            sh,
            pawn_mask: pawn_hist.len() / 768 - 1,
            pawn_hist,
            corr_extra: (corr.len() / (CORR_TABLES * 2)).trailing_zeros() - CORR_BITS,
            corr,
            salt,
            main_hist: vec![0; 2 * 4 * 4096],
            capt_hist: vec![0; 12 * 64 * 7 * 2],
            cont_hist: vec![0; (CONT_NONE + 1) * 768],
            low_hist: vec![0; LOW_PLIES * 4096],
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
            finished: 0,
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
        self.clear_own();
        wipe(&self.pawn_hist);
        wipe(&self.corr);
    }

    /// The same for all threads; a table they share is emptied once.
    pub fn clear_team(workers: &mut [Worker]) {
        for i in 0..workers.len() {
            let (first, w) = (&workers[0], &workers[i]);
            if i == 0 || !Arc::ptr_eq(&first.pawn_hist, &w.pawn_hist) {
                wipe(&w.pawn_hist);
            }
            if i == 0 || !Arc::ptr_eq(&first.corr, &w.corr) {
                wipe(&w.corr);
            }
            workers[i].clear_own();
        }
    }

    fn clear_own(&mut self) {
        self.main_hist.fill(0);
        self.capt_hist.fill(0);
        self.cont_hist.fill(0);
        self.prev_score = NO_SCORE;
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
            Some(net) => self.nnue.evaluate(net, pos, ply),
            None => eval::evaluate(pos),
        }
    }

    #[inline(always)]
    fn lookup(&self, pos: &Position, ply: usize) -> Lookup {
        Lookup {
            danger: Danger::new(pos),
            rows: self.cont_rows(ply),
            pawns: (pos.pawn_hash as usize & self.pawn_mask) * 768,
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
        (hist_entry(&self.main_hist, main_index(pos.stm, at.danger.by_any, mv)) * hist_w_main()
            + shared_entry(&self.pawn_hist, at.pawns + pt) * hist_w_pawn()
            + hist_entry(&self.cont_hist, at.rows[0] + pt) * hist_w_one()
            + hist_entry(&self.cont_hist, at.rows[1] + pt) * hist_w_two()
            + hist_entry(&self.cont_hist, at.rows[2] + pt) * hist_w_four())
            / 128
    }

    /// Continuation histories remember longer than the from-to table: they
    /// take only a share of each lesson.
    fn learn_cont(&mut self, pt: usize, rows: &Rows, bonus: i32) {
        let bonus = bonus * cont_rate() / 128;
        for &row in rows {
            if row != CONT_NONE * 768 {
                learn(&mut self.cont_hist[row + pt], bonus);
            }
        }
    }

    fn learn_quiet(&mut self, pos: &Position, mv: Move, at: &Lookup, bonus: i32) {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        learn(&mut self.main_hist[main_index(pos.stm, at.danger.by_any, mv)], bonus);
        let e = &self.pawn_hist[at.pawns + pt];
        e.store(learned(e.load(Relaxed), bonus * pawn_rate() / 128), Relaxed);
        if let Some(low) = at.low {
            learn(&mut self.low_hist[low + mv.from_to()], bonus);
        }
        self.learn_cont(pt, &at.rows, bonus);
    }

    /// Slots of the correction tables for `pos`, the position at `ply`.
    #[inline(always)]
    fn corr_slots(&self, pos: &Position, ply: usize) -> [usize; CORR_TABLES] {
        let bits = corr_bits() as u32 + self.corr_extra;
        let last = self.stack[ply + SS - 1].cont * (CONT_NONE + 1);
        let pair = |n: usize| {
            let moves = (last + self.stack[ply + SS - n].cont) as u64;
            (moves.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - bits)) as usize
        };
        let slot = |table: usize, key: usize| ((table * 2 + pos.stm) << (CORR_BITS + self.corr_extra)) + (key & ((1 << bits) - 1));
        [
            slot(0, pos.pawn_hash as usize),
            slot(1, pos.nonpawn_hash[WHITE] as usize),
            slot(2, pos.nonpawn_hash[BLACK] as usize),
            slot(3, pos.minor_hash as usize),
            slot(4, pair(2)),
            slot(5, pair(4)),
        ]
    }

    /// Ask for the correction-history entries `correction` will read at `pos`.
    #[inline(always)]
    fn prefetch_corr(&self, pos: &Position, ply: usize) {
        #[cfg(target_arch = "x86_64")]
        for slot in self.corr_slots(pos, ply) {
            use core::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
            unsafe { _mm_prefetch::<_MM_HINT_T0>(self.corr.as_ptr().wrapping_add(slot).cast()) };
        }
        #[cfg(not(target_arch = "x86_64"))]
        let _ = (pos, ply);
    }

    /// How far the static evaluation has lately been wrong in positions that
    /// share this one's structure, pieces or last moves, in centipawns. Its
    /// size also says how little the evaluation is to be trusted here.
    #[inline(always)]
    fn correction(&self, pos: &Position, ply: usize) -> i32 {
        let [p, w, b, m, l, f] = self.corr_slots(pos, ply).map(|i| shared_entry(&self.corr, i));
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
    fn learn_correction(&self, pos: &Position, ply: usize, diff: i32, depth: i32) {
        // Add up what is left of the error until it is gone. An entry only
        // leaks with the size of the step, the more the nearer it is to its
        // limit, so what was learned stays while nothing speaks against it.
        let share = ((depth + 1) * corr_sum_gain() / 16).min(corr_sum_rate());
        let step = diff.clamp(-128, 128) * CORR_GRAIN * share / 256;
        let limit = corr_limit() * CORR_GRAIN;
        for slot in self.corr_slots(pos, ply) {
            let e = &self.corr[slot];
            let v = e.load(Relaxed) as i32;
            e.store((v + step - v * step.abs() / limit).clamp(-limit, limit) as i16, Relaxed);
        }
    }

    /// Let the other threads have their turns (`smp_turns`).
    #[cold]
    fn take_turns(&mut self) {
        self.sh.turns.pass(self.id, false);
        self.stopped |= self.sh.stop.load(Relaxed);
    }

    fn check_stop(&mut self) {
        self.sh.nodes[self.id].store(self.nodes, Relaxed);
        if self.sh.stop.load(Relaxed) {
            if smp_late() != 0 && self.id == 1 {
                std::thread::sleep(std::time::Duration::from_millis(smp_late() as u64));
            }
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


    /// Static evaluation of `next`, reached by the move just played at `ply`
    /// and not in check, for the side that moved, with what the hash table
    /// holds on it. The raw evaluation stays in the table for the search of
    /// that position to find.
    #[inline(always)]
    fn evaluate_after(&mut self, next: &Position, ply: usize) -> (i32, Option<TTEntry>) {
        let entry = self.sh.tt.probe(next.table_key(), ply + 1);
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
        if smp_turns() != 0 && self.nodes % smp_turns() as u64 == 0 && self.sh.threads() > 1 {
            self.take_turns();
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
        if alpha < 0 && self.can_repeat(pos, ply) {
            alpha = 0;
            if alpha >= beta {
                return alpha;
            }
        }

        let entry = self.sh.tt.probe(pos.table_key(), ply);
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
                    self.sh.tt.prefetch(pos.table_key_after(mv));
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
        best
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
        if smp_turns() != 0 && self.nodes % smp_turns() as u64 == 0 && self.sh.threads() > 1 {
            self.take_turns();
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
            // A move back to an earlier position draws, so the side to move
            // can count on at least that.
            if alpha < 0 && self.stack[s].excluded.is_none() && self.can_repeat(pos, ply) {
                alpha = 0;
            }
            if alpha >= beta {
                return alpha;
            }
        }

        // ----- What the hash table knows -----
        let excluded = self.stack[s].excluded;
        let testing = !excluded.is_none();
        let entry = if testing { None } else { self.sh.tt.probe(pos.table_key(), ply) };
        let tt_move = entry.map_or(Move::NONE, |e| e.mv);
        let previous = self.stack[s - 1];
        if !testing {
            self.stack[s].former_pv = pv_node || entry.is_some_and(|e| e.pv);
        }
        let former_pv = self.stack[s].former_pv;
        if let Some(e) = entry {
            if !pv_node && e.depth >= depth && pos.halfmove < 90 && e.settles(alpha, beta) {
                if e.score >= beta && !tt_move.is_none() && !tt_move.is_noisy() && hist_hash() != 0 && pos.is_pseudo_legal(tt_move) {
                    let bonus = lesson(depth, hist_mult(), hist_sub(), hist_max()) * hist_hash() / 100;
                    let pt = pos.piece_on(tt_move.from()) * 64 + tt_move.to();
                    let rows = self.cont_rows(ply);
                    self.learn_cont(pt, &rows, bonus);
                    if hash_main() != 0 {
                        let threats = Danger::new(pos).by_any;
                        let bonus = lesson(depth, hist_mult(), hist_sub(), hist_max()) * hash_main() / 100;
                        learn(&mut self.main_hist[main_index(pos.stm, threats, tt_move)], bonus);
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

        if !root && !testing && !in_check && previous.static_eval != NO_SCORE {
            // A quiet move after which the evaluation swung towards the mover
            // was probably a good one, whatever the search later says.
            if !previous.mv.is_none() && !previous.mv.is_noisy() {
                let bonus = (-hist_swing() * swing).clamp(-1200, 1200);
                learn(&mut self.main_hist[main_index(pos.stm ^ 1, previous.threats, previous.mv)], bonus);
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

        // ----- Leaving early -----
        if !pv_node && !testing {
            // Reverse futility: so far ahead that the remaining depth will not
            // change it. The margin has to go on growing with depth: a wrong
            // cut below a flat one is repeated in every iteration.
            if !in_check
                && !former_pv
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
                return beta + (eval - beta) * rfp_keep() / 100;
            }

            // A hash score from nearly this depth, far above beta.
            if let Some(e) = entry {
                if e.bound & BOUND_LOWER != 0
                    && e.depth >= depth - 4
                    && e.score >= beta + hash_far()
                    && e.score < MATE_IN_MAX
                    && beta.abs() < MATE_IN_MAX
                    && pos.halfmove < 90
                {
                    return beta + (e.score - beta) / 2;
                }
            }
        }
        let mut at = None;
        if !pv_node && !in_check && !testing {
            // Razoring: so far behind that only tactics could help.
            if eval + razor_margin() * depth + razor_curve() * depth * depth < alpha && alpha < MATE_IN_MAX {
                let score = self.qsearch(pos, alpha, alpha + 1, ply);
                if score <= alpha {
                    return score;
                }
            }

            // Null move: if passing still beats beta, the position is too good.
            if depth >= 3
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
                    let d = (depth - 4 - (score - bar).max(0) / probcut_step()).max(0);
                    if score >= bar && d > 0 {
                        score = -self.search(&next, -bar, -bar + 1, d, ply + 1, false);
                    }
                    if self.stopped {
                        self.keys.pop();
                        return 0;
                    }
                    if score >= bar {
                        self.keys.pop();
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
        if test_hash {
            let e = entry.unwrap();
            let (short, score) = self.singular(pos, &e, depth, ply, cut_node, pv_node);
            if self.stopped {
                return 0;
            }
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
        let mut looks = 0;
        let mut quiets = [Move::NONE; 64];
        let mut noisies = [Move::NONE; 32];
        let (mut n_quiets, mut n_noisies) = (0, 0);
        let tt_noisy = tt_move.is_noisy();
        let alpha_before = alpha;
        // Quiets after this many moves are left out.
        let few = (lmp_base() + depth * depth) * lmp_mul() / 100;
        let few = if former_pv { few * lmp_mark() / 100 } else { few };
        let few = if improving { few } else { few * lmp_worse() / 100 };
        let prunable = !root && pos.has_non_pawn_material(pos.stm);

        self.keys.push(pos.hash);
        while let Some(mv) = picker.next(pos, self, Some(&at)) {
            if mv == excluded || !pos.is_legal(mv) {
                continue;
            }
            seen += 1;
            let quiet = !mv.is_noisy();
            if quiet && seen as i32 > few && prunable && best_score > -MATE_IN_MAX {
                picker.skip_quiets = true;
                continue;
            }
            let pt = pos.piece_on(mv.from()) % 6;

            // ----- The facts of the move -----
            let mut own = spare(quiet, depth, seen);
            let hist;
            if quiet {
                hist = self.quiet_history(pos, mv, &at);
                own -= hist * PLY / eff_hist_quiet();
                own -= at.danger.stake(pt, mv.from(), mv.to()) * eff_danger() / 64;
                own -= eff_attack() * at.danger.attacks_dearer(pt, mv.to()) as i32;
                own += eff_tt_noisy() * tt_noisy as i32;
                own -= eff_killer() * (mv == killer) as i32;
            } else {
                hist = hist_entry(&self.capt_hist, capt_index(pos, at.danger.by_any, mv));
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
            if prunable && best_score > -MATE_IN_MAX {
                // The depth the move would get, in 1/1024 ply.
                let reach = (depth * PLY - own - (node * prune_node() + mark * prune_mark()) / 1024).max(0);
                let checks = at.danger.gives_check(pt, mv.to());
                let near = reach <= prune_depth() * PLY;
                if quiet {
                    if !in_check && !checks && near && alpha < MATE_IN_MAX {
                        let hope = static_eval + fut_base() + fut_mult() * reach / PLY + fut_doubt() * doubt / 64;
                        if hope <= alpha {
                            // The moves still to come have less history,
                            // unless this one was put before them for
                            // another reason.
                            picker.skip_quiets = mv != killer && at.danger.stake(pt, mv.from(), mv.to()) <= 0;
                            continue;
                        }
                    }
                    if near && hist < -hist_prune() * (reach / 64) / (PLY / 64) - hist_spare() {
                        continue;
                    }
                    // Likely to be searched: ask for its hash entry.
                    self.sh.tt.prefetch(pos.table_key_after(mv));
                    let loss = see_quiet() * (reach / 32) * (reach / 32) / 1024;
                    if near && !pos.see_ge(mv, -loss) {
                        continue;
                    }
                } else {
                    // A capture that cannot come near alpha even if it wins the piece.
                    if !in_check && !checks && near && !mv.is_promo() && alpha < MATE_IN_MAX {
                        let hope = static_eval + cfut_base() + cfut_mult() * reach / PLY + SEE_VALUE[victim(pos, mv)] + hist / 8;
                        if hope <= alpha {
                            continue;
                        }
                    }
                    self.sh.tt.prefetch(pos.table_key_after(mv));
                    if near && !pos.see_ge(mv, -see_noisy() * depth - hist * see_hist() / 1024) {
                        continue;
                    }
                }
            }

            let next = self.play(pos, mv, ply);
            tried += 1;
            self.stack[s].number = seen as i32;
            let nodes_before = self.nodes;
            let first = mv == tt_move && test_hash;
            let mut new_depth = depth - 1;
            // Threads that round the same effort differently search the same
            // tree on average, but not the same one.
            let draw = if f_smp_dither() != 0 { next.hash ^ self.salt } else { next.hash };
            if first {
                new_depth += plies(extension, draw);
            }
            let above = if root { 0 } else { previous.extended };
            self.stack[s].extended = above + (first && extension > PLY) as i32;
            let mut score = 0;
            looks = 0;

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
                let d = plies(look, draw).max(1);
                self.stack[s].spared = new_depth * PLY - look;
                score = -self.search(&next, -alpha - 1, -alpha, d, ply + 1, true);
                self.stack[s].spared = 0;
                looks += 1;
                if score > alpha && !self.stopped {
                    // The first look surprised us; decide how deep the second goes.
                    if !root {
                        new_depth += (score > best_score + again_deeper() + 2 * new_depth) as i32;
                        new_depth -= (score < best_score + again_shallower()) as i32;
                    }
                    if d < new_depth {
                        score = -self.search(&next, -alpha - 1, -alpha, new_depth, ply + 1, !cut_node);
                        looks += 1;
                    }
                }
            } else if !pv_node || seen > 1 {
                let d = new_depth - (mv != tt_move && spared > eff_first()) as i32;
                score = -self.search(&next, -alpha - 1, -alpha, d, ply + 1, !cut_node);
                looks += 1;
            }
            if pv_node && (seen == 1 || score > alpha) {
                if mv == tt_move && self.root_depth > 8 && entry.is_some_and(|e| e.depth > 1) {
                    new_depth = new_depth.max(1);
                }
                score = -self.search(&next, -beta, -alpha, new_depth, ply + 1, false);
                looks += 1;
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
                        if f_smp_vote() != 0 && self.id != 0 {
                            self.sh.voices[self.id].line.lock().unwrap().clone_from(&self.root_pv);
                            self.speak();
                        }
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
            return if testing {
                alpha
            } else if in_check {
                -MATE + ply as i32
            } else {
                0
            };
        }

        // A score far above beta from a shallow search is less certain than
        // its size suggests: pull it towards beta.
        if best_score >= beta && best_score.abs() < MATE_IN_MAX && beta.abs() < MATE_IN_MAX {
            best_score = (best_score * depth + beta) / (depth + 1);
        }

        // ----- What the tables learn from it -----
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
                for &q in &quiets[..n_quiets] {
                    self.learn_quiet(pos, q, &at, -malus);
                }
                if looks > 1 {
                    let pt = pos.piece_on(best_move.from()) * 64 + best_move.to();
                    self.learn_cont(pt, &at.rows, bonus * hist_again() / 100);
                }
            } else {
                let bonus = lesson(capt_mult(), capt_sub(), capt_max());
                learn(&mut self.capt_hist[capt_index(pos, at.danger.by_any, best_move)], bonus);
            }
            let malus = lesson(capt_mult(), capt_sub(), capt_max());
            for &n in &noisies[..n_noisies] {
                learn(&mut self.capt_hist[capt_index(pos, at.danger.by_any, n)], -malus);
            }
        } else if best_move.is_none() && !root && !testing && !previous.mv.is_none() && !previous.mv.is_noisy() {
            // Every move here failed low, so the opponent's quiet move into
            // this node was better than its history says: reward it, more
            // for a deep or expected-to-matter node, for a late move, and for
            // a result well below what the evaluations promised.
            let weight = (depth > 6) as i32
                + (pv_node || cut_node) as i32
                + (previous.number > 10) as i32
                + (!in_check && best_score <= static_eval - 100) as i32
                + (previous.static_eval != NO_SCORE && best_score <= -previous.static_eval - 100) as i32;
            if weight > 0 {
                let bonus = lesson(depth, hist_mult(), hist_sub(), hist_max()) * weight * hist_prior() / 100;
                let pt = pos.piece_on(previous.mv.to()) * 64 + previous.mv.to();
                let rows = self.cont_rows(ply - 1);
                self.learn_cont(pt, &rows, bonus);
                learn(&mut self.main_hist[main_index(pos.stm ^ 1, previous.threats, previous.mv)], bonus / 2);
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
            self.sh.tt.store(pos.table_key(), best_move, best_score, raw_eval, depth, bound, keep_pv, ply);

            // Teach the correction tables how far off the static evaluation was.
            if !in_check && !best_move.is_noisy() && best_score.abs() < MATE_IN_MAX {
                // Threads that share the tables may all have met the same
                // error: each then answers only what is left of it, or
                // together they would overshoot (`corr_sum_rate`).
                let held = if f_smp_corr() == 2 && self.sh.threads() > 1 {
                    self.adjusted(pos, raw_eval, self.correction(pos, ply))
                } else {
                    static_eval
                };
                if !(bound == BOUND_LOWER && best_score <= held || bound == BOUND_UPPER && best_score >= held) {
                    self.learn_correction(pos, ply, best_score - held, depth);
                }
            }
        }
        best_score
    }

    /// Iterative deepening from `pos`. `self.keys` must already hold the
    /// hashes of the earlier game positions.
    pub fn iterate(&mut self, pos: &Position, limits: &Limits) -> SearchResult {
        let main = self.id == 0;
        self.start = limits.start.unwrap_or_else(Instant::now);
        self.node_time = limits.node_time;
        self.nodes = 0;
        self.stopped = false;
        self.finished = 0;
        self.nmp_min_ply = 0;
        self.stack = [EMPTY_STACK; MAX_PLY + SS + 4];
        self.low_hist.fill(0);
        self.null_floor = 0;
        if hist_keep() < 100 {
            for e in &mut self.main_hist {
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
                let soft = tm_soft() as u64;
                let (base, soft, hard) = match limits.movestogo {
                    // Moves take a little over their share on average, so
                    // the clock is shared among two more than are left. And
                    // a run of long searches must not starve the last moves
                    // before the control: a tighter hard stop.
                    Some(mtg) => {
                        let base = t / (mtg.clamp(1, 40) + 2) + inc;
                        (base, soft * 6 / 5, (base * 3).min(t / 2))
                    }
                    None => {
                        let base = t / 22 + inc * 3 / 4;
                        (base, soft, (base * 4).min(t * 6 / 10))
                    }
                };
                soft_ms = (base * soft / 100).min(t);
                self.hard_ms = hard.max(1);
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
            if !main && f_smp_depth() != 0 && skips(self.id, depth) {
                continue;
            }
            self.root_depth = depth;
            self.seldepth = 0;
            let mut delta = asp_delta();
            let (mut alpha, mut beta) = (-INF, INF);
            if depth >= 4 {
                delta += result.score * result.score / 16000;
                // Every other helper has room below, the rest above: when the
                // main thread's window fails, one of them has been there.
                let (below, above) = match self.id {
                    id if id == 0 || f_smp_window() == 0 => (1, 1),
                    id if id % 2 == 1 => (1, 3),
                    _ => (3, 1),
                };
                alpha = (result.score - below * delta).max(-INF);
                beta = (result.score + above * delta).min(INF);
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
            self.finished = depth;
            if f_smp_vote() != 0 && !main {
                self.speak();
            }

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

    /// The newest move with the score that made it the best, also from an
    /// iteration that is not finished.
    fn ballot(&self) -> Ballot {
        Ballot { best: self.root_best, score: self.root_score, depth: self.finished }
    }

    /// Publish a helper's ballot.
    fn speak(&self) {
        self.sh.voices[self.id].ballot.store(self.ballot().pack(), Relaxed);
    }

    /// Let the helpers vote, with what they have published so far, on the
    /// main thread's `result`.
    fn hear(&self, pos: &Position, result: &mut SearchResult, silent: bool) {
        let mut ballots = vec![self.ballot()];
        ballots.extend(self.sh.voices[1..].iter().map(|v| Ballot::unpack(v.ballot.load(Relaxed))));
        let pick = vote(&ballots);
        let Ballot { best, score, depth } = ballots[pick];
        if best == result.best || !pos.legal_moves().as_slice().contains(&best) {
            return;
        }
        *result = SearchResult { best, score, depth, ..*result };
        if !silent {
            // The move played and the last line reported belong together. The
            // helper may be writing its line, or have found another move.
            let line = self.sh.voices[pick].line.try_lock().map(|l| l.clone()).unwrap_or_default();
            let line = if line.first() == Some(&best) { &line[..] } else { &[best] };
            self.print_info(depth, score, "", line);
        }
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

/// Whether a helper leaves out this iteration (`f_smp_depth`). A helper that
/// leaves one out is ahead of the main thread for a while, and its deeper
/// entries are waiting in the hash table when the main thread gets there.
/// Multiples of the golden ratio modulo one are spread evenly without ever
/// repeating a pattern; each helper walks the same staircase, one iteration
/// behind the helper before it, so that they do not all leave out the same.
fn skips(id: usize, depth: i32) -> bool {
    let step = (depth as u32).wrapping_sub(id as u32).wrapping_mul(0x9E37_79B9);
    // The first iterations cost nothing and give the window its centre.
    depth > 5 && (step as u64 * 100 >> 32) < smp_skip() as u64
}

/// Run a search on all workers; the first is the main thread and decides
/// when to stop. Its result goes to `answer` at once: a helper that the
/// operating system keeps from running must not cost time on the clock. The
/// function returns the result when the helpers have ended too.
pub fn go(workers: &mut [Worker], pos: &Position, limits: &Limits, answer: impl FnOnce(&SearchResult)) -> SearchResult {
    let sh = workers[0].sh.clone();
    sh.tt.new_search();
    for n in &sh.nodes {
        n.store(0, Relaxed);
    }
    for v in &sh.voices {
        v.ballot.store(0, Relaxed);
    }
    let turns = smp_turns() != 0 && workers.len() > 1;
    if turns {
        sh.turns.deal();
    }
    let (main, helpers) = workers.split_first_mut().unwrap();
    let result = std::thread::scope(|scope| {
        for h in helpers {
            h.keys.clone_from(&main.keys);
            let helper_limits = Limits { silent: true, ..Limits::default() };
            std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn_scoped(scope, move || {
                    if turns {
                        h.sh.turns.wait(h.id);
                    }
                    h.iterate(pos, &helper_limits);
                    if turns {
                        h.sh.turns.pass(h.id, true);
                    }
                })
                .unwrap();
        }
        let mut result = main.iterate(pos, limits);
        // "go infinite" must not answer until told to stop.
        while limits.infinite && !sh.stop.load(Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        sh.stop.store(true, Relaxed);
        if f_smp_vote() != 0 && sh.threads() > 1 {
            main.hear(pos, &mut result, limits.silent);
        }
        result.nodes = sh.total_nodes();
        answer(&result);
        if turns {
            sh.turns.pass(0, true);
        }
        result
    });
    SearchResult { nodes: sh.total_nodes(), ..result }
}

/// What a helper has published for the vote. The main thread reads it while
/// the helper may still be searching, and never waits for it.
#[derive(Default)]
struct Voice {
    /// A `Ballot` in one word, so that it is always read whole; 0: none yet.
    ballot: AtomicU64,
    /// The line of its move.
    line: Mutex<Vec<Move>>,
}

/// What one thread says when the main thread has finished.
#[derive(Clone, Copy)]
struct Ballot {
    best: Move,
    score: i32,
    /// The last iteration it finished; 0: none, and it has no say.
    depth: i32,
}

impl Ballot {
    fn pack(self) -> u64 {
        self.best.0 as u64 | (self.score as i16 as u16 as u64) << 16 | (self.depth as u64) << 32
    }

    fn unpack(word: u64) -> Ballot {
        Ballot { best: Move(word as u16), score: (word >> 16) as i16 as i32, depth: (word >> 32) as i32 }
    }
}

/// Which thread's move to play (`f_smp_vote`).
///
/// Where one thread sees a forced win, or all see a forced loss, the highest
/// score is taken: the shortest win, the longest defence. Otherwise a move
/// has the votes of the threads that chose it, each worth its depth times
/// its score, counted from `REACH` below the best score of all. Below that a
/// score is worth no less, so a thread far behind the others neither counts
/// for much nor makes the differences between the others look small. One that
/// sees a forced loss has no vote: whatever it chose is lost. Equal votes
/// keep the main thread's move. Of the threads that chose the move the
/// deepest one speaks for it, the main thread before others.
fn vote(ballots: &[Ballot]) -> usize {
    const REACH: i32 = 50;
    const FLOOR: i32 = 14;
    let voters = || (0..ballots.len()).filter(|&i| ballots[i].depth > 0);
    let Some(top) = voters().map(|i| ballots[i].score).max() else { return 0 };
    if top.abs() >= MATE_IN_MAX {
        return voters().find(|&i| ballots[i].score == top).unwrap_or(0);
    }
    let votes = |mv: Move| -> i64 {
        voters()
            .filter(|&i| ballots[i].best == mv)
            .filter(|&i| ballots[i].score > -MATE_IN_MAX)
            .map(|i| ((ballots[i].score - top + REACH).max(0) + FLOOR) as i64 * ballots[i].depth as i64)
            .sum()
    };
    let mut best = (ballots[0].best, votes(ballots[0].best));
    for i in voters() {
        let n = votes(ballots[i].best);
        if n > best.1 {
            best = (ballots[i].best, n);
        }
    }
    let mut pick = None;
    for i in voters().filter(|&i| ballots[i].best == best.0) {
        if pick.is_none_or(|p: usize| p != 0 && ballots[i].depth > ballots[p].depth) {
            pick = Some(i);
        }
    }
    pick.unwrap_or(0)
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
        let mut any = || (next() % (2 * HIST_MAX as u64 + 1)) as i16 - HIST_MAX as i16;
        w.main_hist.iter_mut().for_each(|e| *e = any());
        w.pawn_hist.iter().for_each(|e| e.store(any(), Relaxed));
        w.cont_hist.iter_mut().for_each(|e| *e = any());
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
mod team_tests {
    use super::*;

    /// (move, score, depth) of each thread, the main one first; the thread
    /// that must be picked.
    #[test]
    fn votes() {
        let win = MATE - 7;
        for (ballots, expected) in [
            (vec![(1, 20, 15)], 0),
            // Two against one.
            (vec![(1, 20, 15), (2, 22, 15), (2, 18, 14)], 1),
            // Equal votes keep the main thread's move.
            (vec![(1, 20, 15), (2, 20, 15)], 0),
            // The main thread speaks for its own move, also when shallower.
            (vec![(1, 20, 15), (1, 25, 17), (2, 20, 15)], 0),
            // The deepest thread speaks for a move the main one did not choose.
            (vec![(1, 20, 15), (2, 25, 15), (2, 21, 16)], 2),
            // A thread that finished nothing has no say, the main one included.
            (vec![(1, 0, 0), (2, 0, 0)], 0),
            (vec![(1, 20, 15), (2, 900, 0), (2, 900, 0)], 0),
            (vec![(1, 0, 0), (2, -30, 9)], 1),
            // One far behind does not hide how much better the main thread's move is.
            (vec![(1, 60, 15), (2, 0, 15), (2, 0, 14), (3, -900, 15)], 0),
            // A forced win is taken from whoever saw it, the shortest first.
            (vec![(1, 300, 20), (1, 310, 21), (2, win - 4, 9), (3, win, 8)], 3),
            (vec![(1, win, 12), (2, win, 14)], 0),
            // A thread that sees a loss is outvoted while another sees none ...
            (vec![(1, -win, 15), (1, -win, 16), (2, -200, 14)], 2),
            // ... and if all are lost, the longest defence is played.
            (vec![(1, -win, 15), (2, -win + 6, 14), (1, -win, 16)], 1),
        ] {
            let all: Vec<_> = ballots.iter().map(|&(mv, score, depth)| Ballot { best: Move(mv), score, depth }).collect();
            assert_eq!(vote(&all), expected, "{ballots:?}");
        }
    }

    /// Lessons of all threads reach a shared table, `clear_team` empties it
    /// for all, and it grows with their number.
    #[test]
    fn shared_tables() {
        let sh = Shared::new(1, 3);
        let slots = (CORR_TABLES * 2) << (CORR_BITS + room(3));
        let (corr, pawn) = (table(slots), table((PAWN_HIST * 768) << room(3)));
        let mut team: Vec<_> = (0..3).map(|id| Worker::with_tables(id, sh.clone(), pawn.clone(), corr.clone())).collect();
        crate::attacks::init();
        let pos = &Position::startpos();
        std::thread::scope(|scope| {
            for w in &mut team {
                scope.spawn(move || (0..1000).for_each(|_| w.learn_correction(pos, 0, 40, 10)));
            }
        });
        let learned = team[0].correction(pos, 0);
        assert!(learned > 0 && team.iter().all(|w| w.correction(pos, 0) == learned), "{learned}");
        assert!(corr.iter().all(|e| (e.load(Relaxed) as i32).abs() <= corr_limit() * CORR_GRAIN));
        Worker::clear_team(&mut team);
        assert_eq!(team[2].correction(pos, 0), 0);
        assert_eq!([1, 2, 3, 4, 8].map(room), [0, 1, 2, 2, 3]);
    }
}
