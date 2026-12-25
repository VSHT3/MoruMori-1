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

use crate::attacks::{between, bishop_attacks, king_attacks, knight_attacks, pawn_attacks, piece_attacks, rook_attacks};
use crate::eval;
use crate::looks::Looks;
use crate::menace::{ANSWERS, LEAVES, Menace, STRIKES, hangs, prey};
use crate::nnue::{self, Accumulators};
use crate::params::*;
use crate::position::{Position, SEE_VALUE};
use crate::tide::{Counts, UNIT};
use crate::tt::*;
use crate::types::*;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

/// One ply in the units effort is counted in.
const PLY: i32 = 1024;
const HIST_MAX: i32 = 16384;
/// Continuation history is kept apart for quiet and noisy earlier moves.
const CONT_CLASSES: usize = 2;
/// Continuation-history row used when there is no previous move.
const CONT_NONE: usize = CONT_CLASSES * 768;
/// By men on the board (2-5, 6-9, .. 30-32): how many percent more than on
/// average a score of the network is worth in results, counted on 10,264 games
/// of our 1,024 wide networks at 10+0.1 (logistic fit of result to score).
const WORTH_BY_MEN: [i32; 8] = [-50, -32, -17, -10, -2, 8, 14, 21];
/// By pairs of locked pawns (0 to 5 and more), with eight pieces or more, kings
/// among them, and with fewer: what a score of the network is worth beside one
/// with open pawns, in 1/1024, by the results of 263,000 self-play positions
/// (+/- 0.03 to 0.05 for two to four pairs, 0.06 to 0.10 for five).
const WORTH_WHEN_LOCKED: [[i32; 6]; 2] = [[1024, 1024, 1024, 950, 920, 780], [1024, 1024, 940, 890, 770, 560]];
/// Centipawns the side to move loses with `f_e_tempo` and the side that is the
/// exchange up gains with `f_e_exchange`, by the results of our own games.
const TEMPO_LESS: i32 = 6;
const EXCHANGE_MORE: i32 = 14;
/// `f_e_lead`, in 1/1024: what a score of the network is worth more with the
/// queens off and with all pawns on one wing, and less with a passed pawn of
/// either side.
const LEAD_QUEENS_OFF: i32 = 107;
const LEAD_ONE_WING: i32 = 164;
const LEAD_PASSED: i32 = 36;
/// 1024 less what these three come to on average, by men on the board (2-5, 6-9,
/// .. 30-32), so that no number of men is worth more or less as a whole.
const LEAD_BASE: [i32; 8] = [859, 905, 962, 989, 1003, 1014, 1022, 1024];
/// `f_w_*`, in 1/1024: what a score of the network is worth in these kinds of
/// position, beside others with as many men. Each is half-way between two counts of
/// our own, positions played out by the engine against itself: 24,983 ends of
/// principal variations (0.49 +/- 0.06, 0.77 +/- 0.03, 1.17 +/- 0.06) and 12,026
/// nodes from anywhere in the trees (0.95 +/- 0.06, 0.92 +/- 0.06, 1.09 +/- 0.09).
const WORTH_BY_KIND: [(u32, i32); 3] = [(KIND_PAWNS, 717), (KIND_SEVENTH, 865), (KIND_MINORS, 1157)];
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

/// The least and the most a position can be worth to the side to move, when a
/// side with a bare king or one minor piece beside it cannot win.
#[inline(always)]
fn winnable(pos: &Position) -> (i32, i32) {
    let strong = pos.pieces[PAWN] | pos.pieces[ROOK] | pos.pieces[QUEEN];
    let hopeless = |c: usize| pos.colors[c].count_ones() <= 2 && pos.colors[c] & strong == 0;
    (if hopeless(pos.stm ^ 1) { 0 } else { -INF }, if hopeless(pos.stm) { 0 } else { INF })
}

/// The side to move has no pieces, and every pawn of its own is blocked.
fn only_king_moves(pos: &Position) -> bool {
    let pawns = pos.piece_bb(pos.stm, PAWN);
    let ahead = if pos.stm == WHITE { pawns << 8 } else { pawns >> 8 };
    !pos.has_non_pawn_material(pos.stm) && ahead & !pos.occ() == 0
}

/// A pawn of `side` that arrives on `to` is past the middle, and from there
/// to promotion no square is occupied or, now, in `attacked`.
#[inline(always)]
fn free_road(pos: &Position, side: usize, to: usize, attacked: u64) -> bool {
    let (rank, road) = if side == WHITE {
        (rank_of(to), (FILE_A << file_of(to)) & (!0 << to))
    } else {
        (7 - rank_of(to), (FILE_A << file_of(to)) & (!0 >> (63 - to)))
    };
    rank >= 4 && road & (pos.occ() | attacked) == 0
}

/// Stack slots before ply 0, so look-backs never go out of bounds.
const SS: usize = 5;
const PV_W: usize = MAX_PLY + 1;
/// Moves of the game that look-backs from the root can reach.
pub const PAST: usize = 4;
/// Tests of the hash move whose answer a thread remembers.
const TOLD: usize = 1 << 16;
/// Positions of the principal variation whose rivals a thread remembers.
const RIVALS: usize = 1024;
/// Plies from the root whose nodes tell each other how a move fared.
const COUSIN_PLIES: usize = 64;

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
    let part = if f_z_round() != 0 { 512 } else { (hash & 1023) as i32 };
    (effort + part) >> 10
}

// Middles of the facts that tilt a decision, near their averages where the
// decision is taken, counted in searches of 400,000 nodes a move: a weight
// then moves it one way at some nodes and the other way at the rest.
/// Men on the board.
const MEN: i32 = 16;
/// Plies from the root.
const PLIES: i32 = 13;
/// Place in its list of the move that led to a node.
const PLACE: i32 = 4;
/// Trend of the evaluation where it stands at beta or above, in centipawns.
const RISE: i32 = 48;
/// Size of the correction.
const DOUBT: i32 = 20;
/// How far the best move so far lies below alpha.
const SHORT: i32 = 32;
/// How far the others come above the bar of the singular test.
const OVER: i32 = 16;

/// What a node takes off its own evaluation to lean on those of one and of
/// two plies before: three looks at nearly the same position err less than
/// one, but past a limit the moves have changed it. The tables learn from the
/// evaluation that does not lean.
#[inline(always)]
fn lean(swing: i32, trend: i32) -> i32 {
    const LIMIT: i32 = 40;
    let (one, two) = if f_x_path() != 0 { (36, 24) } else { (path_one() * f_x_terms(), path_two() * weak_terms()) };
    (one * swing.clamp(-LIMIT, LIMIT) + two * trend.clamp(-LIMIT, LIMIT)) / 128
}

/// `f_t3_beyond`: what a position is worth whose evaluation `own` the hash
/// score contradicts (`sharp`): more than "at least", less than "at most".
#[inline(always)]
fn beyond(own: i32, sharp: i32, entry: Option<TTEntry>) -> i32 {
    let gap = sharp - own;
    match entry {
        Some(e) if sharp.abs() >= MATE_IN_MAX || e.depth == 0 => sharp,
        Some(e) if e.bound == BOUND_LOWER => sharp + (gap / 2).min(40),
        Some(e) if e.bound == BOUND_UPPER && e.depth >= 3 => sharp + (gap / 4).max(-40),
        _ => sharp,
    }
}

#[inline(always)]
fn men(pos: &Position) -> i32 {
    pos.occ().count_ones() as i32 - MEN
}

/// Whether the smallest weights of the fourth tune count (`f_a3_few_terms`).
#[inline(always)]
fn weak_terms() -> i32 {
    f_x_terms() * (1 - f_a3_few_terms())
}

#[inline(always)]
fn place(number: i32) -> i32 {
    if number > 0 { number.min(16) - PLACE } else { 0 }
}

/// Where the nodes of a ply keep how a move fared there (`f_d3_cousins`).
#[inline(always)]
fn cousin(ply: usize, mv: Move) -> usize {
    ply.min(COUSIN_PLIES - 1) * 4096 + mv.from_to()
}

/// `f_rroot_reply_known`: the count kept beside `last`, the reply that refuted a
/// root move, once `reply` has done so. From 0 up it counts looks since the
/// reply changed, from -1 down those of one that never did.
fn times_served(last: Move, times: i32, reply: Move) -> i32 {
    if reply.is_none() {
        0
    } else if last.is_none() {
        -1
    } else if reply != last {
        0
    } else if times < 0 {
        times - 1
    } else {
        times + 1
    }
}

/// The effort a root move is spared for that: deeper looks while the reply
/// changes, shallower ones once it stands, nothing where nothing is known.
fn spared_by_reply(last: Move, times: i32) -> i32 {
    if last.is_none() {
        0
    } else if times < 0 {
        150 * (times < -4) as i32
    } else {
        150 * (times.min(4) - 3)
    }
}

/// The same for rules that move a whole depth by less than half a ply: rounded,
/// they would do nothing.
#[inline(always)]
fn plies_by_lot(effort: i32, hash: u64) -> i32 {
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
    /// The same without the corrections (`f_reval_swing` only).
    plain_eval: i32,
    /// The network's own number (`f_v3_slide`), the correction as it was read
    /// (`f_v3_handed`), and what the hash table knew beyond both
    /// (`f_v3_remembered`), where `static_eval` is known.
    raw_eval: i32,
    correction: i32,
    known: i32,
    mv: Move,
    excluded: Move,
    killer: Move,
    /// Row of the continuation-history table for the move made at this ply.
    cont: usize,
    /// Plies the singular test has added on the path to this node.
    extended: i32,
    /// Squares the opponent attacked when the move at this ply was chosen.
    threats: u64,
    prize: i32,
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
    /// Our pieces that something cheaper attacked before the move at this ply
    /// (`f_h3_lead_prey` and `f_h3_lead_hung` only).
    menaced: u64,
    /// What the histories said of the move at this ply (`f_x_surprise`).
    history: i32,
    /// The quiet hash move of this node, for `f_o_unplayed`.
    wanted: Move,
    /// Number of the move that made this node fail high (`f_d3_hard_won`).
    refuted_at: i32,
    /// The path from the root to this node is that of the last finished
    /// iteration's line (`f_d3_choice`).
    with_line: bool,
}

const EMPTY_STACK: Stack = Stack {
    static_eval: NO_SCORE,
    plain_eval: 0,
    raw_eval: 0,
    correction: 0,
    known: 0,
    mv: Move::NONE,
    excluded: Move::NONE,
    killer: Move::NONE,
    cont: CONT_NONE,
    extended: 0,
    threats: 0,
    prize: 0,
    cutoffs: 0,
    spared: 0,
    number: 0,
    former_pv: false,
    pawns: 0,
    menaced: 0,
    history: 0,
    wanted: Move::NONE,
    refuted_at: 0,
    with_line: false,
};

/// The moves of a node that took the most nodes, most first. There is room for
/// one more than the ten that count, as the best move is no rival.
#[derive(Clone, Copy)]
struct Rivals {
    key: u64,
    moves: [Move; 11],
    nodes: [u64; 11],
}

impl Rivals {
    fn new(key: u64) -> Rivals {
        Rivals { key, moves: [Move::NONE; 11], nodes: [0; 11] }
    }

    fn insert(&mut self, mv: Move, nodes: u64) {
        let at = self.nodes.partition_point(|&n| n >= nodes);
        if at < self.nodes.len() {
            self.moves[at..].rotate_right(1);
            self.nodes[at..].rotate_right(1);
            (self.moves[at], self.nodes[at]) = (mv, nodes);
        }
    }

    /// The ten without `best`.
    fn beside(mut self, best: Move) -> Rivals {
        let at = self.moves.iter().position(|&m| m == best).unwrap_or(10);
        self.moves[at..].rotate_left(1);
        self.moves[10] = Move::NONE;
        self
    }
}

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
    stack: [Stack; MAX_PLY + SS + 4],
    nnue: Accumulators,
    pv: Vec<Move>,
    pv_len: [usize; PV_W + 1],
    /// Hashes of every position before the current one (game, then search path).
    pub keys: Vec<u64>,
    /// The last positions of the game before the root, each with its move.
    pub past: Vec<(Position, Move)>,
    /// The plan, [side][from]: target squares of the quiet moves among the
    /// first four of the last main line, also of the search before.
    plan: [[u64; 64]; 2],
    /// The swing that teaches nothing, in 1/65536 centipawn (`f_r2_swing_level`).
    swing_level: i32,
    /// The mean of what the tables lately said of the quiets that were looked at,
    /// in 1/4096 (`f_m3_level`).
    said_level: i32,
    /// Hash of the root of the last search in this game (0: none).
    last_root: u64,
    /// Entries of `keys` before this one lie behind a null move.
    null_floor: usize,
    root_nodes: Vec<u64>,
    /// By root move: the reply that refuted it last, and how many looks
    /// before that one it had already done so without a break.
    root_reply: Vec<(Move, i32)>,
    /// Iterations the best root move has stood since it last changed.
    calm: i32,
    /// The root move that took the most nodes beside the best one (`f_r3_rival`).
    runner_up: Move,
    /// The first root move of this look has come out below the window.
    leader_fell: bool,
    /// The iteration before this one met a score below its window.
    fell_before: bool,
    /// The best root move when this iteration began (`f_r3_stands`).
    stood: Move,
    /// One line is wanted and its score is no label: an iteration may end
    /// with a bound (`f_r3_high_ends`, `f_r3_stop_high`).
    bound_will_do: bool,
    /// The time was up at a score above the window (`f_r3_stop_high`).
    over: bool,
    /// The last iteration ended with a score above its window (`f_r3_high_ends`).
    open_above: bool,
    /// The last iteration met its score in the first window (`f_r3_stride`).
    one_look: bool,
    /// The sum of how far the score moved in the last four iterations.
    drift: i32,
    /// Milliseconds after which the clock rule would have ended this search.
    target_ms: f64,
    /// Nodes a search of this game takes on average (`f_r3_age_by_work`).
    usual_nodes: u64,
    pub nodes: u64,
    seldepth: usize,
    root_depth: i32,
    /// This iteration has failed low at the root (kept for `f_r_rescue`).
    root_fell: bool,
    /// What a draw is worth to the side to move at the root (`f_s_draw`).
    draw: i32,
    /// How first looks at each kind of late move have fared (`f_s_self`).
    looks: Looks,
    /// What this game's searches counted of their own decisions (`f_o4_*`).
    counts: Counts,
    /// Iterations in a row that ended with the same best move.
    settled: i32,
    nmp_min_ply: usize,
    root_best: Move,
    /// The best root move before `root_best`, if there was another.
    displaced: Move,
    /// The score and line of `root_best` when it was found, for reporting a
    /// best move that an unfinished iteration found.
    root_score: i32,
    root_pv: Vec<Move>,
    /// The positions on the line of the last finished iteration, by ply.
    line: Vec<u64>,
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
    /// Quiescence has already tried a quiet check on the path to this node
    /// (`f_t_check`): one is all it gets.
    check_spent: bool,
    /// The ply at which the search last handed over to quiescence, and whether
    /// it expected a cut there (for rules `f_l3_*` and `f_g3_quiet_*`).
    entered: usize,
    hoped: bool,
    /// A quiet move of quiescence is being confirmed (`f_l3_quiet_proof`).
    proving: bool,
    /// Where the hash move did not stand alone: how deep the others were
    /// looked at last, and the score they reached (`tell`).
    told: Vec<u64>,
    /// By position of the principal variation: its rivals there (`f_d3_rivals`).
    rivals: Vec<Rivals>,
    /// By ply and move: how often it worked and how often it failed at the
    /// nodes of this ply in this iteration (`f_d3_cousins`).
    cousins: Vec<(u8, u8)>,
    /// The move that beat the bar last in the test of a hash move against the
    /// others, with the mark of `told_at` (`f_m3_rival`).
    challengers: Vec<u64>,
    /// [the reply that refuted a node's first move][quiet], both by piece and
    /// target: what did and did not work against such a reply (`f_m3_remedies`).
    remedies: Vec<i16>,
    px: crate::probe::Probe,
    shadows: [Vec<i16>; 3],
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
    let v = *entry as i32;
    let bonus = if f_g_new() != 0 && v == 0 { 2 * bonus } else { bonus };
    let bonus = if f_m3_first_lesson() != 0 && v == 0 { bonus / 2 } else { bonus };
    let b = bonus.clamp(-HIST_MAX, HIST_MAX);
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

/// Where `Worker::swing_level` begins (counted: 54 to 69 after a quiet move).
const SWING_LEVEL: i32 = 60;

/// How far the histories stand higher where the lesson of the swing has a level
/// of its own: what is asked of them is taken up by as much. (Counted with
/// `f_r2_swing_level`: 5,000 at 20,000 nodes a move, 7,000 at 200,000.)
#[inline(always)]
fn swing_lift() -> i32 {
    if f_r2_swing_level() != 0 { 6500 } else { 5000 * f_x_swing() }
}

/// Where `Worker::said_level` begins and what it is measured from: the mean over
/// whole games (counted: 1,500 in the first twenty plies, 9,000 after eighty).
const SAID_LEVEL: i32 = 2500;

/// What the order of the quiets gives for a check, for an attack on something
/// dearer, and for a piece at stake: half-way to our fit with `f_g3_order_signs`.
#[inline(always)]
fn worth_of_check() -> i32 {
    order_check() + 3500 * f_g3_order_signs()
}
#[inline(always)]
fn worth_of_attack() -> i32 {
    order_attack() + 5000 * f_g3_order_signs()
}
#[inline(always)]
fn worth_of_danger() -> i32 {
    order_threat() + 480 * f_g3_order_signs()
}

/// `f_x_surprise`: the lesson `bonus` for a move of which the tables together
/// said `history`: little if they were right, up to 1.4 times if they were wrong.
/// A sum of 20,000 is an even chance.
#[inline(always)]
fn by_surprise(bonus: i32, history: i32) -> i32 {
    // Share of 360 by which a success surprises: near a logistic curve, without its price.
    let x = history - 20000;
    let unlikely = 180 - 180 * x / (x.abs() + 16000);
    bonus * if bonus > 0 { unlikely } else { 360 - unlikely } / 256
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

/// The squares that the pawns of side `by` attack.
#[inline(always)]
fn pawn_hits(pos: &Position, by: usize) -> u64 {
    let pawns = pos.piece_bb(by, PAWN);
    if by == WHITE {
        ((pawns & !FILE_A) << 7) | ((pawns & !FILE_H) << 9)
    } else {
        ((pawns & !FILE_A) >> 9) | ((pawns & !FILE_H) >> 7)
    }
}

/// Pairs of pawns that stand face to face and cannot move.
#[inline(always)]
fn locked_pairs(pos: &Position) -> u32 {
    (pos.piece_bb(WHITE, PAWN) << 8 & pos.piece_bb(BLACK, PAWN)).count_ones()
}

/// Hash of the rooks and queens: of all pieces, less that of the minor pieces
/// and kings.
#[inline(always)]
fn heavy_hash(pos: &Position) -> u64 {
    pos.nonpawn_hash[WHITE] ^ pos.nonpawn_hash[BLACK] ^ pos.minor_hash
}

/// How far the hash table moved an evaluation from `own` to `eval`: at most a
/// pawn, and nothing where it knows a mate (`f_v3_remembered`).
#[inline(always)]
fn table_knew(eval: i32, own: i32) -> i32 {
    if f_v3_remembered() == 0 || eval.abs() >= MATE_IN_MAX { 0 } else { (eval - own).clamp(-100, 100) }
}

/// The pawns of side `us` that no pawn of the other side can stop or take.
fn passed_pawns(pos: &Position, us: usize) -> u64 {
    let theirs = pos.piece_bb(us ^ 1, PAWN);
    let mut held = theirs | pawn_hits(pos, us ^ 1);
    for step in [8, 16, 32] {
        held |= if us == WHITE { held >> step } else { held << step };
    }
    pos.piece_bb(us, PAWN) & !held
}

/// 1 if the side to move is the exchange up, -1 if the other side is, else 0: a
/// rook more, a bishop or knight less and as many queens, whatever the pawns.
#[inline(always)]
fn exchange_up(pos: &Position) -> i32 {
    // One rook more needs an odd number of them: most positions end here.
    if pos.pieces[ROOK].count_ones() & 1 == 0 { 0 } else { exchange_up_odd(pos) }
}

/// `exchange_up` with an odd number of rooks on the board.
#[inline(never)]
fn exchange_up_odd(pos: &Position) -> i32 {
    let rooks = pos.pieces[ROOK];
    let (us, them) = (pos.colors[pos.stm], pos.colors[pos.stm ^ 1]);
    let more = |men: u64| (men & us).count_ones() as i32 - (men & them).count_ones() as i32;
    let up = more(rooks);
    let alone = up.abs() == 1 && more(pos.pieces[KNIGHT] | pos.pieces[BISHOP]) == -up && more(pos.pieces[QUEEN]) == 0;
    up * alone as i32
}

/// What a lead is worth in `pos`, in 1/1024 of what the network says (`f_e_lead`).
#[inline(always)]
fn lead_worth(pos: &Position) -> i32 {
    const QUEENSIDE: u64 = 0x0F0F_0F0F_0F0F_0F0F;
    let pawns = pos.pieces[PAWN];
    let one_wing = pawns != 0 && (pawns & QUEENSIDE == 0 || pawns & !QUEENSIDE == 0);
    let passed = (passed_pawns(pos, WHITE) | passed_pawns(pos, BLACK)).count_ones() as i32;
    let group = (pos.occ().count_ones() as usize - 2) / 4;
    LEAD_BASE[group.min(7)] + LEAD_QUEENS_OFF * (pos.pieces[QUEEN] == 0) as i32 + LEAD_ONE_WING * one_wing as i32
        - LEAD_PASSED * passed
}

/// The kinds of position whose size `f_w_*` change, as a set of these bits.
const KIND_PAWNS: u32 = 1;
const KIND_SEVENTH: u32 = 2;
const KIND_MINORS: u32 = 4;

/// Which of the kinds in `asked` this position is.
#[inline(always)]
fn kinds_of(pos: &Position, asked: u32) -> u32 {
    let both = |men: u64| men & pos.colors[WHITE] != 0 && men & pos.colors[BLACK] != 0;
    let pawns = pos.pieces[PAWN];
    let minors = pos.pieces[KNIGHT] | pos.pieces[BISHOP];
    let heavy = pos.pieces[ROOK] | pos.pieces[QUEEN];
    let mut kinds = 0;
    if asked & KIND_PAWNS != 0 && minors | heavy == 0 && both(pawns) {
        kinds |= KIND_PAWNS;
    }
    if asked & KIND_SEVENTH != 0 && pawns & (pos.colors[WHITE] & 0xFF << 48 | pos.colors[BLACK] & 0xFF << 8) != 0 {
        kinds |= KIND_SEVENTH;
    }
    if asked & KIND_MINORS != 0 && heavy == 0 && both(minors) && minors.count_ones() > 2 {
        kinds |= KIND_MINORS;
    }
    kinds
}

/// `value` made larger or smaller, in proportion, where our own games say that the
/// network has the size of a lead wrong. It never crosses zero and never reaches a
/// score the search could mistake for a forced mate.
#[inline(always)]
fn resized(pos: &Position, mut value: i32, asked: u32) -> i32 {
    if asked == 0 {
        return value;
    }
    let kinds = kinds_of(pos, asked);
    for (kind, worth) in WORTH_BY_KIND {
        if kinds & kind != 0 {
            value = value * worth / 1024;
        }
    }
    value.clamp(-MATE_IN_MAX + 1, MATE_IN_MAX - 1)
}

/// The network's `value` for the side to move, put right where our own games
/// say otherwise. Never a score the search could mistake for a forced mate.
#[inline(always)]
fn by_results(pos: &Position, mut value: i32, tempo: bool, exchange: bool, lead: bool) -> i32 {
    if lead {
        value = value * lead_worth(pos) / 1024;
    }
    if exchange {
        value += EXCHANGE_MORE * exchange_up(pos);
    }
    if tempo {
        value -= TEMPO_LESS;
    }
    if tempo || exchange || lead { value.clamp(-MATE_IN_MAX + 1, MATE_IN_MAX - 1) } else { value }
}

/// Whether the quiet move `mv` does something about `threat`, a move of the
/// opponent: takes its target away or guards it, stands in its way, attacks
/// the piece that makes it, or moves the king.
fn meets(pos: &Position, mv: Move, threat: Move) -> bool {
    let pt = pos.piece_on(mv.from()) % 6;
    let (from, to) = (bit(threat.from()), bit(threat.to()));
    let hits = if pt == PAWN {
        pawn_attacks(pos.stm, mv.to())
    } else {
        piece_attacks(pt, mv.to(), pos.occ() ^ bit(mv.from()))
    };
    pt == KING
        || mv.from() == threat.to()
        || between(threat.from(), threat.to()) >> mv.to() & 1 != 0
        || hits & (from | to) != 0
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
        // Those that a pin holds in their place threaten nothing.
        let able = if f_t_pin_danger() != 0 { theirs & !pos.held_by_pins(them) } else { theirs };
        let by_pawn = pawn_hits(pos, them);
        let mut by_minor = by_pawn;
        let mut bb = pos.pieces[KNIGHT] & able;
        while bb != 0 {
            by_minor |= knight_attacks(pop_lsb(&mut bb));
        }
        bb = pos.pieces[BISHOP] & able;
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
            if able >> sq & 1 != 0 {
                by_rook |= rook_attacks(sq, occ);
            }
            attacks[KNIGHT] |= knight_attacks(sq);
            attacks[BISHOP] |= bishop_attacks(sq, occ);
        }
        let mut by_any = by_rook | king_attacks(pos.king_sq(them));
        bb = pos.pieces[QUEEN] & theirs;
        while bb != 0 {
            let sq = pop_lsb(&mut bb);
            let (diagonal, straight) = (bishop_attacks(sq, occ), rook_attacks(sq, occ));
            if able >> sq & 1 != 0 {
                by_any |= diagonal | straight;
            }
            attacks[KNIGHT] |= knight_attacks(sq);
            attacks[BISHOP] |= diagonal;
            attacks[ROOK] |= straight;
        }
        let ours = pos.colors[us];
        let threatened = (pos.pieces[QUEEN] & by_rook
            | pos.pieces[ROOK] & by_minor
            | (pos.pieces[KNIGHT] | pos.pieces[BISHOP]) & by_pawn)
            & ours;
        // The maps end at our queen: a square behind it on its attacker's line
        // looks safe and is not. (No other piece can leave along such a line. With
        // two queens the maps stay as they are: the other one still blocks.)
        let mut by_rook_past_queen = by_rook;
        let queen = pos.pieces[QUEEN] & ours;
        if f_r2_queen_line() != 0 && queen & by_rook != 0 && queen & (queen - 1) == 0 {
            bb = pos.pieces[BISHOP] & able;
            while bb != 0 {
                by_rook_past_queen |= bishop_attacks(pop_lsb(&mut bb), occ ^ queen);
            }
            bb = pos.pieces[ROOK] & able;
            while bb != 0 {
                by_rook_past_queen |= rook_attacks(pop_lsb(&mut bb), occ ^ queen);
            }
        }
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
        Danger { by_any, threatened, cheaper: [0, by_pawn, by_pawn, by_minor, by_rook_past_queen, 0, 0, 0], checks, attacks }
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

    /// What a capture by the piece of type `pt` on `from` may lose at no
    /// price: the piece itself, where it is one of several that stand
    /// attacked by something cheaper, as one of them falls anyway.
    #[inline(always)]
    fn doomed(&self, pt: usize, from: usize) -> i32 {
        let several = self.threatened & self.threatened.wrapping_sub(1) != 0;
        SEE_VALUE[pt] * (several && self.threatened >> from & 1 != 0) as i32
    }
}

/// What the opponent's last move changed and where its king stands, for the
/// rules `f_l_*` on late quiet moves. Built once in a node, when the first asks.
struct Answers {
    /// Squares the man that moved hit from where it came and hits no more.
    let_go: u64,
    /// Where it stands now, as a bit (0 after a null move).
    came: u64,
    /// What it hits from there.
    hits: u64,
    /// Our men that are attacked and guarded by nothing.
    loose: u64,
    /// Where their king stands, and the squares there and around it.
    ksq: usize,
    ring: u64,
}

impl Answers {
    #[inline(never)]
    fn new(pos: &Position, last: Move, danger: &Danger) -> Answers {
        let (us, them, occ) = (pos.stm, pos.stm ^ 1, pos.occ());
        let ours = pos.colors[us];
        let (mut let_go, mut came, mut hits) = (0, 0, 0);
        if !last.is_none() {
            let (from, to) = (last.from(), last.to());
            let now = pos.piece_on(to) % 6;
            let before = if last.is_promo() { PAWN } else { now };
            let back = if last.is_capture() { occ | bit(from) } else { (occ | bit(from)) & !bit(to) };
            came = bit(to);
            hits = reach(them, now, to, occ);
            let old = reach(them, before, from, back);
            let_go = old & !hits;
            if f_l_let_go_only() != 0 {
                let_go &= !came;
            }
            if f_l_flee_new() != 0 {
                hits &= !old;
            }
        }
        let mut loose = 0;
        if f_l_guard() != 0 {
            let mut hit = ours & danger.by_any & !pos.pieces[KING];
            while hit != 0 {
                let sq = pop_lsb(&mut hit);
                if pos.attackers_to(sq, occ) & ours == 0 {
                    loose |= bit(sq);
                }
            }
        }
        let ksq = pos.king_sq(them);
        Answers { let_go, came, hits, loose, ksq, ring: king_attacks(ksq) | bit(ksq) }
    }

    /// The effort a quiet move gets back: half a ply for each reason.
    #[inline(never)]
    fn worth(&self, pos: &Position, pt: usize, mv: Move, danger: &Danger) -> i32 {
        let (us, occ, from) = (pos.stm, pos.occ(), bit(mv.from()));
        let old = reach(us, pt, mv.from(), occ);
        // What it hits or guards from the new square and did not before.
        let there = reach(us, pt, mv.to(), occ ^ from);
        let new = there & !old & !from;
        let mut reasons = 0;
        if f_l_let_go() | f_l_let_go_only() != 0 {
            reasons += (self.let_go & (bit(mv.to()) | new & pos.colors[us ^ 1]) != 0) as i32;
        }
        if f_l_flee() | f_l_flee_new() != 0 {
            reasons += (self.hits & from & !danger.threatened != 0) as i32;
        }
        if f_l_chase() != 0 {
            reasons += (self.came & new != 0) as i32;
        }
        if f_l_guard() != 0 {
            reasons += (self.loose & new != 0) as i32;
        }
        if f_l_aim() != 0 {
            reasons += (pt != PAWN && pt != KING && self.ring & there != 0) as i32;
        }
        if f_l_storm() != 0 {
            let away = |line: fn(usize) -> usize| line(mv.to()).abs_diff(line(self.ksq));
            reasons += (pt == PAWN && away(file_of).max(away(rank_of)) <= 3) as i32;
        }
        if f_l_break() != 0 {
            reasons += (pt == PAWN && there & pos.piece_bb(us ^ 1, PAWN) != 0) as i32;
        }
        reasons * PLY / 2
    }
}

/// What is at stake at a node, for the rules `f_c3_*` that ask what a quiet move
/// does. Built once in a node, when the first asks.
struct Stakes {
    /// Our men that the last move newly attacks.
    fresh: u64,
    /// Our men that are attacked and guarded by nothing.
    loose: u64,
    /// Where a move that newly hits something is not idle: their men, ours that
    /// are attacked, their king and the squares around it.
    matters: u64,
}

impl Stakes {
    #[inline(never)]
    fn new(pos: &Position, last: Move, danger: &Danger) -> Stakes {
        let (us, them, occ) = (pos.stm, pos.stm ^ 1, pos.occ());
        let hit = pos.colors[us] & danger.by_any & !pos.pieces[KING];
        let mut fresh = 0;
        if !last.is_none() {
            let (from, to) = (last.from(), last.to());
            let now = pos.piece_on(to) % 6;
            let before = if last.is_promo() { PAWN } else { now };
            let back = if last.is_capture() { occ | bit(from) } else { (occ | bit(from)) & !bit(to) };
            fresh = hit & reach(them, now, to, occ) & !reach(them, before, from, back);
        }
        let (mut loose, mut left) = (0, hit);
        while left != 0 {
            let sq = pop_lsb(&mut left);
            if pos.attackers_to(sq, occ) & pos.colors[us] == 0 {
                loose |= bit(sq);
            }
        }
        let ksq = pos.king_sq(them);
        Stakes { fresh, loose, matters: pos.colors[them] | hit | king_attacks(ksq) | bit(ksq) }
    }

    /// What the man of type `pt` hits or guards after `mv` and did not before.
    #[inline(always)]
    fn new_reach(pos: &Position, pt: usize, mv: Move) -> u64 {
        let (us, occ, from) = (pos.stm, pos.occ(), bit(mv.from()));
        reach(us, pt, mv.to(), occ ^ from) & !reach(us, pt, mv.from(), occ) & !from
    }

    /// Whether `mv` does something for a man in danger: takes it out of reach of
    /// something cheaper, moves it where it was attacked just now or taken (`struck`)
    /// after an earlier move of this node, or guards one that hangs.
    fn saves(&self, pos: &Position, pt: usize, mv: Move, danger: &Danger, struck: u64) -> bool {
        (self.fresh | struck) >> mv.from() & 1 != 0
            || danger.stake(pt, mv.from(), mv.to()) > 0
            || Self::new_reach(pos, pt, mv) & (self.loose | struck) != 0
    }

    /// Whether `mv` leaves an unattacked square and newly hits nothing that matters.
    fn is_idle(&self, pos: &Position, pt: usize, mv: Move, danger: &Danger) -> bool {
        danger.by_any >> mv.from() & 1 == 0 && Self::new_reach(pos, pt, mv) & self.matters == 0
    }
}

/// Whether a rule of `Answers` is on.
#[inline(always)]
fn answering() -> bool {
    let repaired = f_l_let_go_only() | f_l_flee_new();
    repaired | f_l_let_go() | f_l_flee() | f_l_chase() | f_l_guard() | f_l_aim() | f_l_storm() | f_l_break() != 0
}

/// Whether a rule asks some of the quiets left out again (`Worker::glance`).
#[inline(always)]
fn glancing() -> bool {
    f_c3_glance() | f_c3_glance_first() | f_c3_glance_main() != 0
}

/// Which quiets left out a node asks again: those with a sign (`f_c3_glance`), ...
const WITH_SIGN: u32 = 1;
/// ... the first five (`f_c3_glance_first`), ...
const FIRST_FIVE: u32 = 2;
/// ... or all, on the principal variation (`f_c3_glance_main`).
const ALL: u32 = 4;

/// The second glances of one node: which quiets get one, and how many did.
struct Glances {
    kinds: u32,
    given: u32,
}

/// Whether quiescence tries a quiet check (`Worker::late_quiet`).
#[inline(always)]
fn checking() -> bool {
    f_t_check() | f_t_check_quiet() != 0
}

/// Whether a rule asks for the plan (`Worker::plan`).
#[inline(always)]
fn planning() -> bool {
    f_g_plan() | f_g_plan_full() != 0
}

/// The squares a man of side `c` attacks from `sq`, pawns included.
#[inline(always)]
fn reach(c: usize, pt: usize, sq: usize, occ: u64) -> u64 {
    if pt == PAWN { pawn_attacks(c, sq) } else { piece_attacks(pt, sq, occ) }
}

/// Whether a rule of `Worker::doubtful` is on.
#[inline(always)]
fn doubting() -> bool {
    let failed = f_x3_first_fails() | f_x3_near_miss() | f_x3_duty() | f_x3_passer();
    failed | f_x3_unexpected() | f_x3_unexpected_quiet() | f_x3_elsewhere() != 0
}

/// The result of a move in a node without a window, as `Worker::doubtful` is asked.
struct Verdict {
    depth: i32,
    /// Plies of the look that gave it.
    looked: i32,
    /// The place of the move in its list.
    seen: usize,
    alpha: i32,
    score: i32,
    cut_node: bool,
}

/// Whether the men of the opponent, in `next`, have more to guard than they can
/// after the capture `mv` was made in `pos`: the man taken was the last guard of
/// another that we hit, or each one that could take back is.
fn overburdened(pos: &Position, next: &Position, mv: Move) -> bool {
    let (us, them, to) = (pos.stm, pos.stm ^ 1, mv.to());
    let (ours, theirs, occ) = (next.colors[us], next.colors[them], next.occ());
    let men = theirs & !next.pieces[KING];
    if mv.is_capture() && !mv.is_en_passant() {
        let mut held = reach(them, type_of(pos.piece_on(to)), to, pos.occ()) & men;
        while held != 0 {
            let near = next.attackers_to(pop_lsb(&mut held), occ);
            if near & ours != 0 && near & theirs == 0 {
                return true;
            }
        }
    }
    let mut takers = next.attackers_to(to, occ) & theirs;
    if takers == 0 {
        return false;
    }
    while takers != 0 {
        let taker = pop_lsb(&mut takers);
        let mut held = reach(them, type_of(next.piece_on(taker)), taker, occ) & men;
        let mut tied = false;
        while held != 0 && !tied {
            let near = next.attackers_to(pop_lsb(&mut held), occ);
            tied = near & ours != 0 && near & theirs == bit(taker);
        }
        if !tied {
            return false;
        }
    }
    true
}

type Rows = [usize; 3];

// The rules that leave a move out.
const LATE: usize = 1;
const BAD_HISTORY: usize = 2;
const HOPELESS: usize = 3;
const LOSES: usize = 4;
const HOPELESS_CAPTURE: usize = 5;
const LOSING_CAPTURE: usize = 6;
/// What the sum of `called_back` has to reach, and how many quiets in a row may
/// fail to before the rest of them are not asked.
const CALL_BAR: i32 = 7800;
const CALL_TRIES: i32 = 2;

/// What a node knows of itself when it leaves a move out.
struct Known {
    depth: i32,
    cut_node: bool,
    pv_node: bool,
    former_pv: bool,
    in_check: bool,
    improving: bool,
    /// Evaluation over alpha (0 in check).
    hope: i32,
    /// How far the searched moves fell short of the evaluation.
    short: i32,
    /// Alpha over the best score.
    behind: i32,
    /// The hash entry's bound, and whether its score lies above alpha.
    entry: (u8, bool),
    /// No hash move.
    blind: bool,
    /// Its place in the list past the last that the count of quiets lets in.
    past: i32,
}

/// Where to read the histories of the moves of one node.
struct Lookup {
    danger: Danger,
    /// Continuation rows of the moves one, two and four plies back.
    rows: Rows,
    pawns: usize,
    /// Row of the table for the first plies, if this node is among them.
    low: Option<usize>,
}

/// What a node knows that can move a quiet up or down its list (`nudge_quiets`).
#[derive(Clone, Copy)]
struct Hints {
    /// Our pieces that the replies to the first moves took.
    taken: u64,
    /// The hash move of two plies ago, if another move was made there.
    wanted: Move,
    /// Least depth of a table entry worth asking for (0: do not ask).
    peek: i32,
    alpha: i32,
    /// Three plies or more are left (`f_o_hang_deep`).
    deep: bool,
}

/// Whether a rule of `nudge_quiets` is on.
#[inline(always)]
fn nudging() -> bool {
    let hang = f_o_hang() | f_o_hang_deep();
    let threats = f_h3_order();
    threats | f_o_loose() | f_o_loose_line() | hang | f_o_uncover() | f_o_answer() | f_o_answer_hit() | f_o_peek() | f_o_unplayed() | f_o_block() | f_p_null_names() != 0
}

/// Whether a rule asks how the evaluation stands after the next quiet
/// (`Worker::put_off`).
#[inline(always)]
fn auditioning() -> bool {
    f_m3_audition() | f_m3_audition_low() != 0
}

/// Whether a rule may put a move right after the hash move (`Picker::second`).
#[inline(always)]
fn seconding() -> bool {
    f_rroot_displaced() | f_rroot_displaced_true() | f_r3_rival() | f_m3_rival() != 0
}

/// Whether a rule asks how the leads of the two sides fare (`Counts::tide`).
#[inline(always)]
fn follows_tide() -> bool {
    f_o4_tide_lead() | f_o4_tide_proof() | f_o4_tide_depth() | f_o4_tide_hope() | f_o4_tide_leaf() != 0
}

/// Whether a rule asks how far results lie from the evaluation (`Counts::unit`).
#[inline(always)]
fn follows_noise() -> bool {
    f_o4_noise_lead() | f_o4_noise_count() | f_o4_noise_window() | f_o4_noise_clock() | f_o4_noise_corr() != 0
}

/// Whether a rule asks what each quiet move does about threats (`Menace::deed`).
#[inline(always)]
fn minding() -> bool {
    f_h3_leaves() | f_h3_answers() | f_h3_strikes() | f_h3_out() | f_h3_in() | f_h3_count() | f_h3_blame() | f_h3_same_reply() != 0
}

/// Not asked yet.
const NO_DEED: u8 = u8::MAX;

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

/// Captures that `f_m3_capture_waits` lets wait in one node.
const WAITING: usize = 8;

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
    /// To be tried right after the hash move (at the root: `displaced`,
    /// elsewhere its rival, `f_m3_rival`).
    second: Move,
    /// Only captures and promotions (unless in check).
    noisy_only: bool,
    skip_quiets: bool,
    hints: Hints,
    /// The squares that quiets lifted by `nudge_quiets` leave, and those they
    /// go to.
    lifted: [u64; 2],
    /// Our pieces that something cheaper attacks, and all their attackers
    /// (`f_o_urgent`).
    alarm: u64,
    /// Where the opponent has just captured, for `f_t_retake`.
    retake: Option<usize>,
    /// `Worker::put_off`: the score of the quiet handed out last, and which quiets
    /// were asked already, by a mark that few of them share.
    handed: i32,
    heard: [u64; 4],
    /// `f_m3_capture_waits`: the captures that wait, how many they are, how many
    /// of them were handed out, and how many quiets.
    waiting: [Move; WAITING],
    waits: usize,
    waited: usize,
    quiets_out: usize,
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
            second: Move::NONE,
            noisy_only,
            skip_quiets: false,
            hints: Hints { taken: 0, wanted: Move::NONE, peek: 0, alpha: 0, deep: false },
            lifted: [0; 2],
            alarm: 0,
            retake: None,
            handed: 0,
            heard: [0; 4],
            waiting: [Move::NONE; WAITING],
            waits: 0,
            waited: 0,
            quiets_out: 0,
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

    /// The move was handed out right after the hash move.
    #[inline(always)]
    fn was_second(&self, m: Move) -> bool {
        seconding() && m == self.second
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
                + at.danger.stake(pt, from, to) * worth_of_danger() / 32;
            s += worth_of_check() * at.danger.gives_check(pt, to) as i32;
            s += worth_of_attack() * at.danger.attacks_dearer(pt, to) as i32;
            if let Some(low) = at.low {
                s += hist_entry(&w.hist.low, low + m.from_to()) * hist_w_low() * (1 - f_z_low()) / 128;
                // At the root: by the root of the share of all nodes the move
                // took so far. What was hard to refute comes first again.
                if f_n_root_effort() != 0 && low == 0 {
                    let share = w.root_nodes[m.from_to()] as f64 / w.nodes.max(1) as f64;
                    s += (share.sqrt() * 2.0 * HIST_MAX as f64) as i32;
                }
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
                values[pt] = SEE_VALUE[pt] * worth_of_danger() / 32;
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
                s = _mm256_add_epi32(s, _mm256_and_si256(_mm256_sub_epi32(zero, look(checks)), set(worth_of_check())));
                s = _mm256_add_epi32(s, _mm256_and_si256(_mm256_sub_epi32(zero, look(attacks)), set(worth_of_attack())));

                // The key, as `set_score` writes it.
                let key = _mm256_or_si256(_mm256_slli_epi32::<8>(s), number);
                _mm256_storeu_si256(self.keys.as_mut_ptr().add(i).cast(), key);
                number = _mm256_sub_epi32(number, set(8));
                i += GROUP;
            }
        }
    }

    /// The rules `f_o_*` that change the place of a quiet: what each adds to
    /// the keys of the moves from `start` on, in units of the ordinary bonus
    /// for a check and for a piece at stake. Most moves of most nodes concern
    /// none of them and are passed over quickly.
    #[inline(never)]
    fn nudge_quiets(&mut self, pos: &Position, w: &Worker, at: &Lookup, start: usize) {
        let (us, occ) = (pos.stm, pos.occ());
        let ours = pos.colors[us];
        let danger = &at.danger;
        let calm = !pos.in_check();
        let hints = self.hints;

        let mut save = if f_o_answer_hit() != 0 { hints.taken & danger.by_any } else { hints.taken };
        if f_o_loose() | f_o_loose_line() != 0 && calm {
            let mut hit = ours & danger.by_any & !pos.pieces[KING];
            while hit != 0 {
                let sq = pop_lsb(&mut hit);
                if pos.attackers_to(sq, occ) & ours == 0 {
                    save |= bit(sq);
                }
            }
        }
        // These have their bonus already.
        save &= !danger.threatened;

        // Sliders of ours with one piece of ours between them and the king.
        let ksq = pos.king_sq(us ^ 1);
        let diagonal = ours & (pos.pieces[BISHOP] | pos.pieces[QUEEN]);
        let straight = ours & (pos.pieces[ROOK] | pos.pieces[QUEEN]);
        let mut screens = 0;
        if f_o_uncover() != 0 {
            let near = bishop_attacks(ksq, occ) & ours;
            if bishop_attacks(ksq, occ ^ near) & diagonal != 0 {
                screens |= near;
            }
            let near = rook_attacks(ksq, occ) & ours;
            if rook_attacks(ksq, occ ^ near) & straight != 0 {
                screens |= near;
            }
        }
        // Where a quiet may be lost, and whether every move has to be looked at.
        let hang = if f_o_hang_deep() != 0 { hints.deep } else { f_o_hang() != 0 };
        let risky = if hang && calm { danger.by_any } else { 0 };
        let all = hints.peek > 0 || f_o_block() != 0 && !calm;
        let movers = save | screens;
        // Quiets that leave a piece hanging wait (`f_h3_order`; not in the last two
        // plies, where asking costs as much as it saves).
        let stirs = f_h3_order() != 0 && hints.deep && calm && hangs(pos, danger.by_any, danger.threatened);
        let menace = stirs.then(|| Menace::new(pos, danger.by_any, danger.threatened));
        if !all && !stirs && movers | risky == 0 && hints.wanted.is_none() {
            return;
        }
        if hints.peek > 0 {
            for i in start..self.list.len {
                w.sh.tt.prefetch(pos.table_key_after(self.list.get(i)));
            }
        }
        for i in start..self.list.len {
            let m = self.list.get(i);
            let (from, to) = (bit(m.from()), bit(m.to()));
            if !all && !stirs && movers & from == 0 && risky & to == 0 && m != hints.wanted {
                continue;
            }
            let pt = pos.piece_on(m.from()) % 6;
            let worth = SEE_VALUE[pt] * worth_of_danger() / 32;
            let mut s = 0;
            if let Some(menace) = &menace {
                let (bitten, dearer) = (danger.cheaper[pt] & to != 0, danger.attacks_dearer(pt, m.to()));
                if menace.deed(pos, pt, m, danger.by_any, bitten, dearer, danger.gives_check(pt, m.to())) & LEAVES != 0 {
                    s -= SEE_VALUE[KNIGHT] * worth_of_danger() / 32;
                }
            }
            // (What is attacked was worked out with the piece in its old place.)
            if save & from != 0
                && danger.by_any & to == 0
                && !(f_o_loose_line() != 0 && pos.attacked_by(m.to(), us ^ 1, occ ^ from))
            {
                s += worth;
            }
            if risky & !danger.cheaper[pt] & to != 0
                && pt != KING
                && pos.attackers_to(m.to(), occ ^ from) & ours & !from == 0
            {
                s -= worth;
            }
            if f_o_block() != 0 && !calm && pt != KING && !pos.see_ge(m, 0) {
                s -= worth;
            }
            if screens & from != 0 && !danger.gives_check(pt, m.to()) {
                let after = occ ^ from | to;
                if (bishop_attacks(ksq, after) & diagonal | rook_attacks(ksq, after) & straight) & !from != 0 {
                    s += worth_of_check();
                }
            }
            if f_o_unplayed() != 0 && m == hints.wanted {
                s += worth_of_check();
            }
            if hints.peek > 0
                && let Some(e) = w.sh.tt.probe(pos.table_key_after(m), 0)
                && e.depth >= hints.peek
            {
                if e.bound & BOUND_UPPER != 0 && -e.score > hints.alpha {
                    s += 2 * worth_of_check();
                } else if e.bound & BOUND_LOWER != 0 && -e.score <= hints.alpha {
                    s -= 2 * worth_of_check();
                }
            }
            if s != 0 {
                self.set_score(i, (unsafe { self.keys.get_unchecked(i).assume_init() } >> 8) + s);
            }
            if s > 0 {
                self.lifted[0] |= from;
                self.lifted[1] |= to;
            }
        }
    }

    /// Whether `nudge_quiets` put the move before others with more history.
    /// Now and then it says so of a move that shares its squares with two
    /// others, which only lets the quiets go on.
    #[inline(always)]
    fn was_lifted(&self, m: Move) -> bool {
        self.lifted[0] & bit(m.from()) != 0 && self.lifted[1] & bit(m.to()) != 0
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
            let mut back = 0;
            let history = match at {
                Some(at) => hist_entry(&w.hist.capt, capt_index(pos, at.danger.by_any, m)),
                None if f_rqs_order() != 0 && self.list.len > 1 => {
                    let held = pos.attacked_by(m.to(), pos.stm ^ 1, pos.occ());
                    if held {
                        let mover = SEE_VALUE[pos.piece_on(m.from()) % 6];
                        back = mover.min(SEE_VALUE[victim(pos, m)]) * order_victim() / 32;
                    }
                    hist_entry(&w.hist.capt, capt_index(pos, (held as u64) << m.to(), m))
                }
                None => {
                    let i = capt_index(pos, 0, m);
                    (hist_entry(&w.hist.capt, i) + hist_entry(&w.hist.capt, i + 1)) / 2
                }
            };
            let mut s = SEE_VALUE[victim(pos, m)] * order_victim() / 16 + history - back;
            if m.is_promo() {
                s += if m.promo_type() == QUEEN { 16000 } else { -30000 };
            }
            // The capture that takes back comes early: until it is made, the
            // material on the board is not what the window was set for.
            if f_t_retake() != 0 && self.retake == Some(m.to()) {
                s += 3000;
            }
            self.set_score(i, s);
        }
        self.cur = 0;
        self.end = self.list.len;
        if f_o_urgent() != 0
            && !self.noisy_only
            && !pos.in_check()
            && let Some(at) = at
        {
            let mut threatened = at.danger.threatened;
            self.alarm = threatened;
            while threatened != 0 {
                self.alarm |= pos.attackers_to(pop_lsb(&mut threatened), pos.occ()) & pos.colors[pos.stm ^ 1];
            }
        }
        self.seal();
    }

    #[inline(never)]
    fn generate_quiets(&mut self, pos: &Position, w: &Worker, at: Option<&Lookup>) {
        let start = self.list.len;
        if let (false, Some(at)) = (self.skip_quiets, at) {
            pos.gen_moves(&mut self.list, false, true);
            self.score_quiets(pos, w, at, start);
            if nudging() {
                self.nudge_quiets(pos, w, at, start);
            }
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
                    if seconding() && self.second != self.tt && !self.second.is_none() {
                        return Some(self.second);
                    }
                }
                ST_GOOD_NOISY => {
                    if self.cur == self.end {
                        self.stage = if self.noisy_only && !pos.in_check() { ST_DONE } else { ST_KILLER };
                        continue;
                    }
                    let (m, score) = self.pick_best();
                    if m == self.tt || self.was_second(m) {
                        continue;
                    }
                    // Likely to be searched: ask for its hash entry.
                    w.sh.tt.prefetch(pos.table_key_after(m));
                    // Captures that lose material wait until after the quiets.
                    // A piece that is lost anyway may sell itself.
                    let free = match at {
                        Some(at) if f_t_doomed() != 0 => at.danger.doomed(pos.piece_on(m.from()) % 6, m.from()),
                        _ => 0,
                    };
                    let mut least = -score * order_good() / 1024;
                    // A bad history takes the allowance away; it asks for no gain.
                    if f_r2_picker() != 0 && !m.is_promo() {
                        least = least.min(0);
                    }
                    least -= free;
                    if f_o_urgent() != 0 && self.alarm != 0 && self.alarm & (bit(m.from()) | bit(m.to())) == 0 {
                        least = least.max(1);
                    }
                    // One that keeps the material, but whose like has mostly
                    // failed, comes after two quiets: neither before them all
                    // nor behind the last.
                    if f_m3_capture_waits() != 0
                        && !self.noisy_only
                        && self.waits < WAITING
                        && !m.is_promo()
                        && !pos.in_check()
                        && let Some(at) = at
                        && (self.alarm == 0 || self.alarm & (bit(m.from()) | bit(m.to())) != 0)
                        && hist_entry(&w.hist.capt, capt_index(pos, at.danger.by_any, m)) < 0
                        && pos.see_ge(m, 0)
                    {
                        self.waiting[self.waits] = m;
                        self.waits += 1;
                        continue;
                    }
                    if !pos.see_ge(m, least) {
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
                        && !self.was_second(self.killer)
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
                    let over = self.skip_quiets || self.cur == self.end;
                    if f_m3_capture_waits() != 0 && self.waited < self.waits && (over || self.quiets_out >= 2) {
                        self.waited += 1;
                        return Some(self.waiting[self.waited - 1]);
                    }
                    if over {
                        self.stage = ST_BAD_NOISY;
                        self.cur = 0;
                        continue;
                    }
                    let (m, score) = self.pick_best();
                    if m == self.tt || m == self.killer || self.was_second(m) {
                        continue;
                    }
                    if auditioning() {
                        self.handed = score;
                    }
                    self.quiets_out += f_m3_capture_waits() as usize;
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
            stack: [EMPTY_STACK; MAX_PLY + SS + 4],
            nnue: Accumulators::new(),
            pv: vec![Move::NONE; PV_W * PV_W],
            pv_len: [0; PV_W + 1],
            keys: Vec::with_capacity(1024),
            past: Vec::new(),
            plan: [[0; 64]; 2],
            swing_level: SWING_LEVEL << 16,
            said_level: SAID_LEVEL << 12,
            last_root: 0,
            null_floor: 0,
            root_nodes: vec![0; 4096],
            root_reply: vec![(Move::NONE, 0); 4096],
            calm: 0,
            runner_up: Move::NONE,
            leader_fell: false,
            fell_before: false,
            stood: Move::NONE,
            bound_will_do: false,
            over: false,
            open_above: false,
            one_look: false,
            drift: 0,
            target_ms: f64::MAX,
            usual_nodes: 0,
            nodes: 0,
            seldepth: 0,
            root_depth: 0,
            root_fell: false,
            draw: 0,
            looks: Looks::new(),
            counts: Counts::new(),
            settled: 0,
            nmp_min_ply: 0,
            root_best: Move::NONE,
            displaced: Move::NONE,
            root_score: 0,
            root_pv: Vec::with_capacity(PV_W),
            line: Vec::with_capacity(PV_W),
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
            check_spent: false,
            entered: usize::MAX,
            hoped: false,
            proving: false,
            told: vec![0; TOLD],
            rivals: vec![Rivals::new(0); RIVALS],
            cousins: vec![(0, 0); COUSIN_PLIES * 4096],
            challengers: vec![0; TOLD],
            remedies: vec![0; 768 * 768],
            px: crate::probe::Probe::new(),
            shadows: [(); 3].map(|_| vec![0; CORR_TABLES * 2 * CORR_SIZE]),
        }
    }

    /// Forget everything learned (new game).
    pub fn clear(&mut self) {
        self.px.game += 1;
        let n = self.hist.corr.len();
        for s in &mut self.shadows {
            s.clear();
            s.resize(n, 0);
        }
        self.hist.main.fill(0);
        self.hist.pawn.fill(0);
        self.hist.capt.fill(0);
        self.hist.cont.fill(0);
        self.hist.corr.fill(0);
        self.told.fill(0);
        self.rivals.fill(Rivals::new(0));
        // (Not touched, and so not even in memory, while their rules are off.)
        if f_m3_rival() != 0 {
            self.challengers.fill(0);
        }
        if f_m3_remedies() != 0 {
            self.remedies.fill(0);
        }
        self.looks = Looks::new();
        self.counts = Counts::new();
        self.plan = [[0; 64]; 2];
        self.swing_level = SWING_LEVEL << 16;
        self.said_level = SAID_LEVEL << 12;
        self.last_root = 0;
        self.usual_nodes = 0;
    }

    /// How far the histories stand above the level that the rules reading them
    /// were made for.
    #[inline(always)]
    fn lift(&self) -> i32 {
        if f_m3_level() != 0 { (self.said_level >> 12) - SAID_LEVEL } else { swing_lift() + 5500 * f_x_surprise() }
    }

    /// The kinds of late moves that `f_s_self` keeps apart: evasions; checks
    /// that lose the piece, that leave the king no square, and others;
    /// captures that lose material, even exchanges, and others; quiets that no
    /// cutoff touched after the last two moves, and four bands of history,
    /// all of these with fewer than 24 moves in the list and with more.
    fn kind_of_move(&self, pos: &Position, next: &Position, mv: Move, at: &Lookup, hist: i32, picker: &Picker) -> usize {
        if pos.in_check() {
            return 0;
        }
        if next.in_check() {
            if !pos.see_ge(mv, 0) {
                return 1;
            }
            let us = pos.stm;
            let near = king_attacks(next.king_sq(us ^ 1)) & !next.colors[us ^ 1];
            return if near & !next.attacks_by(us) == 0 { 2 } else { 3 };
        }
        let piece = pos.piece_on(mv.from());
        if mv.is_noisy() {
            let even = (SEE_VALUE[victim(pos, mv)] - SEE_VALUE[piece % 6]).abs() <= 50;
            return if picker.stage == ST_BAD_NOISY { 4 } else { 6 - even as usize };
        }
        let i = piece * 64 + mv.to();
        let unseen = at.rows[..2].iter().all(|&row| row != CONT_NONE * 768 && hist_entry(&self.hist.cont, row + i) == 0);
        let band = if unseen { 0 } else { 1 + (hist > -8000) as usize + (hist > 0) as usize + (hist > 8000) as usize };
        // (The killer comes before the quiets are in the list.)
        7 + band + 5 * (picker.stage >= ST_QUIET && picker.list.len < 24) as usize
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
                let mut value = self.nnue.evaluate(net, pos, ply);
                #[cfg(test)]
                assert_eq!(value, nnue::evaluate_fresh(net, pos), "an accumulator at ply {ply} is not that of {}", pos.fen());
                if f_men() != 0 {
                    let group = (pos.occ().count_ones() as usize - 2) / 4;
                    value = value * (200 + WORTH_BY_MEN[group.min(7)]) / 200;
                }
                if f_locked() != 0 {
                    let few = (pos.occ() & !pos.pieces[PAWN]).count_ones() <= 7;
                    value = value * WORTH_WHEN_LOCKED[few as usize][locked_pairs(pos).min(5) as usize] / 1024;
                }
                let asked = KIND_PAWNS * f_w_pawns() as u32
                    + KIND_SEVENTH * f_w_seventh() as u32
                    + KIND_MINORS * f_w_minors() as u32;
                value = resized(pos, value, asked);
                if f_v3_few_men() != 0 && pos.occ().count_ones() <= 10 {
                    value = (value * 6 / 5).clamp(-MATE_IN_MAX + 1, MATE_IN_MAX - 1);
                }
                by_results(pos, value, f_e_tempo() != 0, f_e_exchange() != 0, f_e_lead() != 0)
            }
            None => eval::evaluate(pos),
        }
    }

    #[inline(always)]
    fn lookup(&self, pos: &Position, ply: usize) -> Lookup {
        Lookup {
            danger: Danger::new(pos),
            rows: self.cont_rows(ply),
            // Without the pawn history nothing is ever written to its first row.
            pawns: if f_z_pawn_hist() != 0 { 0 } else { (pos.pawn_hash as usize % PAWN_HIST) * 768 },
            // (`f_n_root_effort` orders the root by it as well.)
            low: (ply < LOW_PLIES && (f_z_low() == 0 || ply == 0 && f_n_root_effort() != 0)).then_some(ply * 4096),
        }
    }

    #[inline(always)]
    fn cont_rows(&self, ply: usize) -> Rows {
        let s = ply + SS;
        [1, 2, if f_z_four() != 0 { 2 } else { 4 }].map(|back| self.stack[s - back].cont * 768)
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

    /// `quiet_history`, taken down where the tables contradict each other
    /// (`f_s_shrink`).
    fn agreed_history(&self, pos: &Position, mv: Move, at: &Lookup) -> i32 {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        let voices = [
            hist_entry(&self.hist.main, main_index(pos.stm, at.danger.by_any, mv)) * hist_w_main(),
            hist_entry(&self.hist.pawn, at.pawns + pt) * hist_w_pawn(),
            hist_entry(&self.hist.cont, at.rows[0] + pt) * hist_w_one(),
            hist_entry(&self.hist.cont, at.rows[1] + pt) * hist_w_two(),
            hist_entry(&self.hist.cont, at.rows[2] + pt) * hist_w_four(),
        ];
        let sum = voices.iter().sum::<i32>() / 128;
        let loud = voices.iter().map(|v| v.abs()).sum::<i32>() / 128 + 1;
        // 64 where all speak alike, 0 where they cancel out. With the 10 the
        // average size of a history stays what it was (counted).
        sum * (10 + sum.abs() * 64 / loud) / 64
    }

    /// From-to table and both nearest continuations speak against the move.
    fn history_agrees(&self, pos: &Position, mv: Move, at: &Lookup) -> bool {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        hist_entry(&self.hist.main, main_index(pos.stm, at.danger.by_any, mv)) < 0
            && hist_entry(&self.hist.cont, at.rows[0] + pt) < 0
            && hist_entry(&self.hist.cont, at.rows[1] + pt) < 0
    }

    /// Whether a move that `rule` leaves out is worth a look all the same: a
    /// plain sum of what is known at that moment, against one bar.
    ///
    /// The weights are fitted to our own search: 10.8 million moves left out in
    /// games at 400,000 nodes a move were searched for free, and the 20,000 of
    /// them that would have turned their node (checked two plies deeper) count
    /// by the winning chance the node missed, against the nodes of the look.
    /// The rule of `f_promise` was on when they were searched, and what it asks
    /// (how far the searched moves fell short of the evaluation) is in the sum too.
    /// 1/8192 of a natural logarithm. In other games the best twentieth of the
    /// looks by this sum holds 48% of that loss, the best tenth 65%.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn called_back(&self, pos: &Position, mv: Move, ply: usize, danger: &Danger, rule: usize, hist: i32, k: &Known) -> bool {
        const BY_DEPTH: [i32; 7] = [0, -17496, -19745, -23461, -28684, -28684, -35122];
        const BY_RULE: [i32; 7] = [0, 1575, 2129, -1273, 175, 19477, 9096];
        const BY_PIECE: [i32; 6] = [507, 666, 946, -254, -652, -5674];
        let on = |fact: bool, weight: i32| if fact { weight } else { 0 };
        // The node.
        let mut sum = BY_DEPTH[k.depth.min(6) as usize];
        sum += on(k.cut_node, 2606) + on(k.pv_node, 10624) - on(k.former_pv, 7335) + on(k.in_check, 9736);
        sum += 16 * k.hope.clamp(-400, 200) + on(k.hope > 0, 1528);
        sum += 95 * k.short.clamp(-200, 0) + 172 * k.short.clamp(0, 50) + 19 * k.short.clamp(0, 200);
        sum += 72 * k.behind.clamp(0, 50) - 36 * k.behind.clamp(0, 300);
        sum += on(k.blind, 8145) - on(k.entry.0 == BOUND_UPPER, 909) + on(k.entry.0 == BOUND_LOWER, 2111);
        sum -= on(k.entry.0 != BOUND_NONE && k.entry.1, 2750) + on(k.improving, 2517) + on(danger.threatened != 0, 1869);
        // The move that led here.
        let previous = &self.stack[ply + SS - 1];
        sum += 647 * previous.number.clamp(0, 12) + on(previous.mv.is_noisy(), 134) - on(previous.mv.is_none(), 3614);
        // The move itself.
        let (from, to) = (mv.from(), mv.to());
        let pt = type_of(pos.piece_on(from));
        sum += BY_RULE[rule] - 453 * k.past.clamp(0, 8) - 636 * k.past.clamp(0, 30);
        sum += on(danger.attacks_dearer(pt, to), 10089) + on(danger.gives_check(pt, to), 9079);
        sum += on(danger.by_any >> from & 1 != 0, 3918) + on(danger.by_any >> to & 1 != 0, 4490);
        let two = &self.stack[ply + SS - 2];
        sum -= on(!two.mv.is_none() && two.mv.to() == from, 833);
        if pt == PAWN {
            let rank = if pos.stm == WHITE { to / 8 } else { 7 - to / 8 };
            sum += on(rank >= 5, 7210);
        }
        // An exchange that holds is asked for last, where it decides.
        let sound = if mv.is_noisy() {
            sum += 16 * (hist.clamp(-16000, 16000) >> 6) + 113 * (SEE_VALUE[victim(pos, mv)] >> 3);
            7735
        } else {
            let stake = danger.stake(pt, from, to);
            sum += 18 * (hist.clamp(0, 16000) >> 6) + 11 * (hist.clamp(-16000, 0) >> 6);
            sum += on(stake > 0, 5721) - 16 * (stake.clamp(-1000, 1000) >> 3) + BY_PIECE[pt];
            18727
        };
        sum >= CALL_BAR || sum + sound >= CALL_BAR && pos.see_ge(mv, 0)
    }

    /// A second glance at a quiet move that a rule leaves out: whether it is one of
    /// those the node asks, loses nothing, and the evaluation after it is up to alpha.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn glance(&mut self, pos: &Position, mv: Move, ply: usize, alpha: i32, danger: &Danger, stakes: &Stakes, lost: u64, node: &mut Glances) -> bool {
        let pt = type_of(pos.piece_on(mv.from()));
        let asked = node.kinds & ALL != 0
            || node.kinds & FIRST_FIVE != 0 && node.given < 5
            || node.kinds & WITH_SIGN != 0 && (danger.attacks_dearer(pt, mv.to()) || stakes.saves(pos, pt, mv, danger, lost));
        if !asked || !pos.see_ge(mv, 0) {
            return false;
        }
        node.given += 1;
        let next = self.play(pos, mv, ply);
        !next.in_check() && self.evaluate_after(&next, ply).0 >= alpha - 15
    }

    /// Continuation histories remember longer than the from-to table: they
    /// take only a share of each lesson.
    fn learn_cont(&mut self, pt: usize, rows: &Rows, bonus: i32) {
        let bonus = bonus * cont_rate() / 128;
        // With `f_z_four` the last row is the second once more.
        for &row in &rows[..3 - f_z_four() as usize] {
            if row != CONT_NONE * 768 {
                learn(&mut self.hist.cont[row + pt], bonus);
            }
        }
    }

    fn learn_quiet(&mut self, pos: &Position, mv: Move, at: &Lookup, mut bonus: i32) {
        if f_x_surprise() != 0 {
            bonus = by_surprise(bonus, self.quiet_history(pos, mv, at));
        }
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        learn(&mut self.hist.main[main_index(pos.stm, at.danger.by_any, mv)], bonus);
        self.learn_pawn(at.pawns + pt, bonus);
        if let Some(low) = at.low {
            learn(&mut self.hist.low[low + mv.from_to()], bonus);
        }
        self.learn_cont(pt, &at.rows, bonus);
    }

    #[inline(always)]
    fn learn_pawn(&mut self, slot: usize, bonus: i32) {
        if f_z_pawn_hist() == 0 {
            learn(&mut self.hist.pawn[slot], bonus * pawn_rate() / 128);
        }
    }

    /// Slots of the correction tables for `pos`, the position at `ply`.
    #[inline(always)]
    fn corr_slots(&self, pos: &Position, ply: usize) -> [usize; CORR_TABLES] {
        let last = self.stack[ply + SS - 1].cont * (CONT_NONE + 1);
        let pair = |n: usize| {
            let moves = (last + self.stack[ply + SS - n].cont) as u64;
            (moves.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - corr_bits())) as usize
        };
        let slot = |table: usize, key: usize| (table * 2 + pos.stm) * CORR_SIZE + (key & ((1 << corr_bits()) - 1));
        [
            slot(0, pos.pawn_hash as usize),
            slot(1, pos.nonpawn_hash[WHITE] as usize),
            slot(2, pos.nonpawn_hash[BLACK] as usize),
            slot(3, if f_v3_heavy() != 0 { heavy_hash(pos) } else { pos.minor_hash } as usize),
            slot(4, pair(2)),
            slot(5, pair(4)),
        ]
    }

    /// Ask for the correction-history entries `correction` will read at `pos`.
    #[inline(always)]
    fn prefetch_corr(&self, pos: &Position, ply: usize) {
        for slot in self.corr_slots(pos, ply) {
            prefetch(self.hist.corr.as_ptr().wrapping_add(slot));
        }
    }

    /// How far the static evaluation has lately been wrong in positions that
    /// share this one's structure, pieces or last moves, in centipawns. Its
    /// size also says how little the evaluation is to be trusted here.
    #[inline(always)]
    fn correction(&self, pos: &Position, ply: usize) -> i32 {
        let [p, w, b, m, l, f] = self.corr_slots(pos, ply).map(|i| hist_entry(&self.hist.corr, i));
        let minor = m * if f_v3_heavy() != 0 { 2 * corr_minor() } else { corr_minor() * (1 - f_z_corr_minor()) * (1 + 2 * f_t3_corr_minor()) };
        let four = f * corr_moves4() * (1 - f_z_corr_four()) * (2 + f_x_corr_four_more()) / 2;
        let sum = (p * corr_pawn() + (w + b) * corr_nonpawn() + minor + l * corr_moves() + four) / 256 / CORR_GRAIN;
        if f_t3_corr_far() != 0 { sum + (sum - sum.clamp(-45, 45)) / 2 } else { sum }
    }

    /// `correction` as the search reads it at a node whose network says `raw`.
    #[inline(always)]
    fn read_correction(&self, pos: &Position, ply: usize, raw: i32) -> i32 {
        let mut said = self.correction(pos, ply);
        if f_v3_handed() != 0 && ply > 0 {
            let before = &self.stack[ply + SS - 1];
            if before.static_eval != NO_SCORE {
                said = (3 * said - before.correction) / 4;
            }
        }
        if f_v3_outward() != 0 {
            said += said / 2 * (said * raw).signum();
        }
        if f_o4_noise_corr() != 0 {
            said += said * (self.counts.unit - UNIT) * 2 / 5 / UNIT;
        }
        said
    }

    fn shadow_learn(&mut self, k: usize, pos: &Position, ply: usize, diff: i32, depth: i32, worth: i32) {
        let share = ((depth + 1) * corr_sum_gain() / 16).min(corr_sum_rate());
        let step = diff.clamp(-128, 128) * CORR_GRAIN * share / 256 * worth / 256;
        let limit = corr_limit() * CORR_GRAIN;
        for slot in self.corr_slots(pos, ply) {
            let e = &mut self.shadows[k][slot];
            *e = (*e as i32 + step - *e as i32 * step.abs() / limit).clamp(-limit, limit) as i16;
        }
    }

    fn shadow_says(&self, k: usize, pos: &Position, ply: usize) -> i32 {
        if self.shadows[k].is_empty() {
            return 0;
        }
        let [p, w, b, m, l, f] = self.corr_slots(pos, ply).map(|i| self.shadows[k][i] as i32);
        (p * corr_pawn() + (w + b) * corr_nonpawn() + m * corr_minor() + l * corr_moves() + f * corr_moves4()) / 256 / CORR_GRAIN
    }

    #[allow(dead_code)]
    fn swap_shadow(&mut self, k: usize) {
        if !self.shadows[k].is_empty() {
            for (a, b) in self.hist.corr.iter_mut().zip(self.shadows[k].iter_mut()) {
                std::mem::swap(a, b);
            }
        }
    }

    /// What the hash table knew two plies before beyond the evaluation, a
    /// quarter of it (`f_v3_remembered`).
    #[inline(always)]
    fn remembered(&self, ply: usize) -> i32 {
        if f_v3_remembered() == 0 || ply < 2 || self.stack[ply + SS - 2].static_eval == NO_SCORE {
            return 0;
        }
        self.stack[ply + SS - 2].known / 4
    }

    /// Static evaluation as the search uses it: faded as the fifty-move
    /// counter runs up, and corrected.
    #[inline(always)]
    fn adjusted(&self, pos: &Position, raw: i32, correction: i32) -> i32 {
        let mut idle = (pos.halfmove as i32).min(100);
        if f_s_locked() != 0 && locked_pairs(pos) >= 3 {
            idle = (2 * idle).min(100);
        }
        let fade = if f_fade() != 0 { 2048 } else { fade() };
        let faded = raw - raw * idle / 100 * fade / 2048;
        let (low, high) = if f_d_cannot_win() != 0 { winnable(pos) } else { (-INF, INF) };
        (faded + correction).clamp(low.max(-MATE_IN_MAX + 1), high.min(MATE_IN_MAX - 1))
    }

    /// Teach every table a share of what was left of the error, `diff`, that
    /// grows with the depth of the result. `worth`, in 1/256, says how much of
    /// a lesson it is.
    fn learn_correction(&mut self, pos: &Position, ply: usize, diff: i32, depth: i32, worth: i32) {
        // Add up what is left of the error until it is gone. An entry only
        // leaks with the size of the step, the more the nearer it is to its
        // limit, so what was learned stays while nothing speaks against it.
        let gain = if f_v3_few_fast() != 0 && pos.occ().count_ones() <= 12 { corr_sum_gain() * 3 / 2 } else { corr_sum_gain() };
        let share = ((depth + 1) * gain / 16).min(corr_sum_rate());
        let step = diff.clamp(-128, 128) * CORR_GRAIN * share / 256 * worth / 256;
        let limit = corr_limit() * CORR_GRAIN;
        let teach = |e: &mut i16, step: i32| {
            *e = (*e as i32 + step - *e as i32 * step.abs() / limit).clamp(-limit, limit) as i16;
        };
        let slots = self.corr_slots(pos, ply);
        for slot in slots {
            teach(&mut self.hist.corr[slot], step);
        }
        if f_v3_both() != 0 {
            // (The tables of pawns and of each side's pieces; the slots of the
            // two sides to move lie `CORR_SIZE` apart.)
            for slot in &slots[..3] {
                teach(&mut self.hist.corr[slot ^ CORR_SIZE], -step / 2);
            }
        }
    }

    /// `mv` was searched at `ply` and worked or failed (`f_d3_cousins`).
    #[inline(always)]
    fn tell_cousins(&mut self, ply: usize, mv: Move, worked: bool) {
        let (good, bad) = &mut self.cousins[cousin(ply, mv)];
        let count = if worked { good } else { bad };
        *count = count.saturating_add(1);
    }

    /// A search in a copy of the process: its score and nodes.
    fn in_copy(&mut self, f: impl FnOnce(&mut Worker) -> i32) -> Option<(i32, i64)> {
        self.px.clean();
        if self.px.split() {
            self.px.open = crate::probe::NONE;
            self.node_limit = self.nodes + self.px.cap;
            self.hard_ms = u64::MAX;
            self.sh.stop.store(false, Relaxed);
            let before = self.nodes;
            let score = f(self);
            if self.stopped {
                self.px.end();
            }
            self.px.answer(score, self.nodes - before);
        }
        self.px.read()
    }

    /// The move just played, looked at a ply shallower than today (in a copy of its
    /// own), as deep, a ply and two deeper and in full, one after the other; what the
    /// confirming search says where a look succeeds; and, if any did, a judge two plies
    /// deeper. Already in a copy.
    fn try_looks(&mut self, next: &Position, alpha: i32, ply: usize, d: i32, full: i32, cut_node: bool) -> String {
        let spared = self.stack[ply + SS].spared;
        let look = |w: &mut Worker, x: i32| {
            w.stack[ply + SS].spared = spared + (d - x) * PLY;
            let before = w.nodes;
            let score = -w.search(next, -alpha - 1, -alpha, x, ply + 1, true);
            (score > alpha, w.nodes - before)
        };
        let sure = |w: &mut Worker, x: i32| {
            w.stack[ply + SS].spared = 0;
            let before = w.nodes;
            let score = -w.search(next, -alpha - 1, -alpha, x, ply + 1, !cut_node);
            (score > alpha, w.nodes - before)
        };
        let mut line = String::new();
        // (Success, nodes, confirmed, nodes, as one number each.)
        let mut any = false;
        if d < 1 {
            line += "-2 0 -2 0 ";
        } else {
            let mut more = 0;
            let got = self.in_copy(|w| {
                let (ok, _) = look(w, d - 1);
                let n = w.nodes;
                let good = ok && (d - 1 >= full || sure(w, full).0);
                more = w.nodes - n;
                w.px.note(more);
                ok as i32 + 2 * good as i32
            });
            match got {
                Some((v, n)) => {
                    let more = self.px.noted();
                    line += &format!("{} {} {} {more} ", v & 1, n - more, if v & 1 == 0 { -2 } else { v >> 1 });
                    any |= v & 1 != 0;
                }
                None => line += "-1 0 -1 0 ",
            }
        }
        self.px.open = crate::probe::NONE;
        self.node_limit = self.nodes + self.px.cap;
        self.hard_ms = u64::MAX;
        self.sh.stop.store(false, Relaxed);
        for (i, x) in [d, d + 1, d + 2, full].into_iter().enumerate() {
            if x > full.max(d) || i == 3 && full <= d + 2 {
                line += "-2 0 -2 0 ";
                continue;
            }
            let (ok, nodes) = look(self, x);
            let (good, more) = if !ok { (-2, 0) } else if x >= full { (1, 0) } else { let (g, n) = sure(self, full); (g as i32, n) };
            if self.stopped {
                line += "-1 0 -1 0 ";
                continue;
            }
            any |= ok;
            line += &format!("{} {nodes} {good} {more} ", ok as i32);
        }
        if any && !self.stopped {
            let (ok, n) = sure(self, full + if full >= 12 { 1 } else { 2 });
            if !self.stopped {
                return line + &format!("{} {n}", ok as i32);
            }
        }
        line + "-2 0"
    }

    fn check_stop(&mut self) {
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

    /// What a draw is worth to the side to move at `ply`: nothing, or with
    /// `f_s_draw` a little for or against it.
    #[inline(always)]
    fn drawn(&self, ply: usize) -> i32 {
        match f_s_draw() {
            0 => 0,
            _ if ply & 1 == 0 => self.draw,
            _ => -self.draw,
        }
    }

    /// A move from `pos` into a position that the hash table knows, from a
    /// search as deep as this one's would be, to be worth at least `beta` to
    /// us, and that is no repetition nor one move away from it.
    fn known_answer(&mut self, pos: &Position, beta: i32, depth: i32, ply: usize) -> Option<(Move, i32)> {
        let mut list = MoveList::new();
        pos.gen_moves(&mut list, true, true);
        let mut keys = [0; MAX_MOVES];
        for (key, &m) in keys.iter_mut().zip(list.as_slice()) {
            *key = pos.table_key_after(m);
            self.sh.tt.prefetch(*key);
        }
        let good = |e: TTEntry| {
            e.bound & BOUND_UPPER != 0 && e.depth >= depth - 1 && -e.score >= beta && e.score.abs() < MATE_IN_MAX
        };
        for (&key, &m) in keys.iter().zip(list.as_slice()) {
            if !self.sh.tt.probe(key, ply + 1).is_some_and(good) || !pos.is_legal(m) {
                continue;
            }
            let mut next = *pos;
            next.make(m);
            self.keys.push(pos.hash);
            let drawish = self.is_draw(&next, ply + 1) || self.can_repeat(&next, ply + 1);
            self.keys.pop();
            // The entry under the position's own key counts: another thread
            // may have written it anew.
            if let (false, Some(e)) = (drawish, self.probe(&next, ply + 1).filter(|&e| good(e))) {
                return Some((m, -e.score));
            }
        }
        None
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
        (-self.adjusted(next, raw, self.read_correction(next, ply + 1, raw)), entry)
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

    /// Quiet moves for quiescence once its captures are used up, each kind at
    /// most once in a node (`step` counts them). They pass the same tests as
    /// the captures afterwards; `near` says that a quiet move could.
    #[inline(always)]
    fn late_quiet(&self, pos: &Position, ply: usize, near: bool, step: &mut u32) -> Option<Move> {
        if (f_t_push7() == 0 && !checking()) || !near || pos.in_check() {
            return None;
        }
        let before = self.stack[ply + SS - 1].mv;
        while *step < 2 {
            *step += 1;
            let mv = if *step == 1 {
                // A pawn that reaches the seventh rank threatens more than
                // most captures win, and the evaluation sees it a move late.
                if f_t_push7() != 0 { Self::push_to_seventh(pos) } else { None }
            } else if checking() && !self.check_spent && !before.is_noisy() && (f_t_check_quiet() == 0 || !before.is_none()) {
                // One quiet check, after a quiet move and once on a path:
                // checks are what quiescence misses most, and what costs most.
                self.quiet_check(pos, ply)
            } else {
                None
            };
            if mv.is_some() {
                return mv;
            }
        }
        None
    }

    /// A pawn's step to the seventh rank, onto a square nothing attacks.
    fn push_to_seventh(pos: &Position) -> Option<Move> {
        let (us, occ) = (pos.stm, pos.occ());
        let mut pawns = pos.piece_bb(us, PAWN) & if us == WHITE { RANK_6 } else { RANK_3 };
        while pawns != 0 {
            let from = pop_lsb(&mut pawns);
            let to = if us == WHITE { from + 8 } else { from - 8 };
            if occ & bit(to) == 0 && !pos.attacked_by(to, us ^ 1, occ) {
                return Some(Move::new(from, to, QUIET));
            }
        }
        None
    }

    /// Whether one of the rules `f_g3_quiet_*` is on.
    #[inline(always)]
    fn quieter() -> bool {
        f_g3_quiet_null() | f_g3_quiet_two() != 0
    }

    /// The quiet moves that the first node of quiescence may try behind its
    /// captures (`f_g3_quiet_*`): the best by the order of the search among those
    /// that lose nothing in the exchange. `gap` says how far the evaluation lies
    /// below alpha.
    #[inline(never)]
    fn quiet_tries(&self, pos: &Position, ply: usize, gap: i32) -> [Move; 2] {
        let mut best = [Move::NONE; 2];
        let two = f_g3_quiet_two() != 0 && self.hoped;
        let passed = f_g3_quiet_null() != 0 && self.stack[ply + SS - 1].mv.is_none();
        if gap > 30 || !(two || passed) {
            return best;
        }
        let at = self.lookup(pos, ply);
        let mut most = [i32::MIN; 2];
        let mut list = MoveList::new();
        pos.gen_moves(&mut list, false, true);
        for &mv in list.as_slice() {
            let (from, to) = (mv.from(), mv.to());
            let pt = type_of(pos.piece_on(from));
            let said = self.quiet_history(pos, mv, &at)
                + at.danger.stake(pt, from, to) * worth_of_danger() / 32
                + worth_of_check() * at.danger.gives_check(pt, to) as i32
                + worth_of_attack() * at.danger.attacks_dearer(pt, to) as i32;
            if said <= most[1] || !pos.see_ge(mv, 0) || !pos.is_legal(mv) {
                continue;
            }
            (best[1], most[1]) = (mv, said);
            if said > most[0] {
                best.swap(0, 1);
                most.swap(0, 1);
            }
        }
        if !two {
            best[1] = Move::NONE;
        }
        best
    }

    /// The direct check by a piece, not onto a square a pawn attacks, that has
    /// done best after the last two moves.
    fn quiet_check(&self, pos: &Position, ply: usize) -> Option<Move> {
        let (us, occ) = (pos.stm, pos.occ());
        let ksq = pos.king_sq(us ^ 1);
        let open = !occ & !pawn_hits(pos, us ^ 1);
        let [one, two, _] = self.cont_rows(ply);
        let mut best = None;
        let mut most = i32::MIN;
        for pt in KNIGHT..=QUEEN {
            let mut men = pos.piece_bb(us, pt);
            if men == 0 {
                continue;
            }
            let spots = piece_attacks(pt, ksq, occ) & open;
            while men != 0 {
                let from = pop_lsb(&mut men);
                let mut goals = piece_attacks(pt, from, occ) & spots;
                while goals != 0 {
                    let to = pop_lsb(&mut goals);
                    let i = pos.piece_on(from) * 64 + to;
                    let said = hist_entry(&self.hist.cont, one + i) + hist_entry(&self.hist.cont, two + i);
                    if said > most {
                        most = said;
                        best = Some(Move::new(from, to, QUIET));
                    }
                }
            }
        }
        best
    }

    /// Whether quiescence has to know what the search wanted of it.
    #[inline(always)]
    fn handing_over() -> bool {
        let quiets = f_l3_quiet() | f_l3_quiet_point() | f_l3_after_trade();
        quiets | f_l3_near_doubt() | f_l3_expected() | f_g3_quiet_null() | f_g3_quiet_two() != 0
    }

    /// Quiescence at depth 0 of the search, with a note of where it began.
    #[inline(always)]
    fn hand_over(&mut self, pos: &Position, alpha: i32, beta: i32, ply: usize, cut_node: bool) -> i32 {
        if !Self::handing_over() {
            return self.qsearch(pos, alpha, beta, ply);
        }
        let before = (self.entered, self.hoped);
        (self.entered, self.hoped) = (ply, cut_node);
        let score = self.qsearch(pos, alpha, beta, ply);
        (self.entered, self.hoped) = before;
        score
    }

    /// The best sound quiet move by history for quiescence, `last` left out; with
    /// `point` only moves that attack a dearer piece, otherwise only one that the
    /// histories praise.
    #[inline(never)]
    fn best_quiet(&self, pos: &Position, ply: usize, last: Move, point: bool) -> Option<Move> {
        let at = self.lookup(pos, ply);
        let mut list = MoveList::new();
        pos.gen_moves(&mut list, false, true);
        let mut most = if point { -INF } else { 5000 + self.lift() };
        let mut best = None;
        for &mv in list.as_slice() {
            let pt = type_of(pos.piece_on(mv.from()));
            if mv == last || point && !at.danger.attacks_dearer(pt, mv.to()) {
                continue;
            }
            let said = self.quiet_history(pos, mv, &at);
            if said > most && pos.see_ge(mv, 0) && pos.is_legal(mv) {
                (most, best) = (said, Some(mv));
            }
        }
        best
    }

    /// The quiet moves of `f_l3_quiet`, `f_l3_quiet_point` and `f_l3_after_trade`,
    /// each at most once in a node (`step`); `last` is the last quiet tried, `gap`
    /// how far the evaluation lies below alpha.
    #[inline(always)]
    fn last_chance(&self, pos: &Position, ply: usize, gap: i32, last: Move, step: &mut u32) -> Option<Move> {
        if f_l3_quiet() | f_l3_quiet_point() | f_l3_after_trade() == 0 || gap > 60 || *step >= 2 || pos.in_check() {
            return None;
        }
        let [two, one] = [2, 1].map(|back| self.stack[ply + SS - back].mv);
        let direct = ply == self.entered && !one.is_none() && !one.is_noisy();
        let traded = f_l3_after_trade() != 0 && ply == self.entered.wrapping_add(1) && one.is_noisy() && two.is_noisy() && one.to() == two.to();
        while *step < 2 {
            *step += 1;
            let mv = if *step == 1 {
                if gap <= 30 && (direct && f_l3_quiet() != 0 || traded) { self.best_quiet(pos, ply, last, false) } else { None }
            } else if direct && f_l3_quiet_point() != 0 {
                self.best_quiet(pos, ply, last, true)
            } else {
                None
            };
            if mv.is_some() {
                return mv;
            }
        }
        None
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
            return self.drawn(ply);
        }
        if ply >= MAX_PLY - 1 {
            return if pos.in_check() { 0 } else { self.evaluate(pos, ply) };
        }
        let pv_node = beta - alpha > 1;
        let in_check = pos.in_check();
        // Where a repetition is at hand, no score below the draw is true.
        let mut least = -INF;
        if alpha < self.drawn(ply) && self.can_repeat(pos, ply) {
            alpha = self.drawn(ply);
            if alpha >= beta {
                return alpha;
            }
            least = alpha;
        }
        let mut beta = beta;
        if f_d_cannot_win() != 0 {
            let (low, high) = winnable(pos);
            least = least.max(low);
            alpha = alpha.max(low);
            beta = beta.min(high);
            if alpha >= beta {
                return alpha.min(high);
            }
        }

        let entry = self.probe(pos, ply);
        let mut tt_move = Move::NONE;
        let mut former_pv = pv_node;
        if let Some(e) = entry {
            tt_move = e.mv;
            former_pv |= e.pv;
            if !pv_node && pos.halfmove < 90 && e.settles(alpha, beta) {
                return e.score;
            }
            // A real search that came this close to an answer is nearer the
            // truth than quiescence, which is wrong most often near the window.
            let nearing = f_t_near_hash() | f_t_near_wide() | f_t_near_far() | f_t_near_shallow() != 0;
            // (`f_l3_near_doubt`: whether the node before expects the opposite.)
            let asked = f_l3_near_doubt() != 0 && ply == self.entered;
            if f_t3_near_sides() != 0 {
                if !pv_node && pos.halfmove < 90 && e.depth >= 1 && e.score.abs() < MATE_IN_MAX {
                    let near = if e.depth < 7 { 10 } else { 20 };
                    if e.bound == BOUND_LOWER && e.score + near >= beta && !(asked && !self.hoped) {
                        return beta;
                    }
                    // (In check no evaluation says anything.)
                    if e.bound == BOUND_UPPER
                        && e.depth >= 2
                        && e.score - near <= alpha
                        && !(asked && self.hoped)
                        && (e.depth >= 7 || e.eval == NO_SCORE || self.adjusted(pos, e.eval, self.read_correction(pos, ply, e.eval)) < beta)
                    {
                        return alpha;
                    }
                }
            } else if nearing && !pv_node && pos.halfmove < 90 && e.depth >= 2 - f_t_near_shallow() && e.score.abs() < MATE_IN_MAX {
                let near = if f_t_near_far() != 0 {
                    40
                } else if f_t_near_wide() != 0 {
                    20
                } else {
                    10
                };
                if e.bound == BOUND_LOWER && e.score + near >= beta && !(asked && !self.hoped) {
                    return beta;
                }
                if e.bound == BOUND_UPPER && e.score - near <= alpha && !(asked && self.hoped) {
                    return alpha;
                }
            }
        }

        let (raw_eval, static_eval);
        let mut doubt = 0;
        let mut best;
        if in_check {
            raw_eval = NO_SCORE;
            static_eval = NO_SCORE;
            self.stack[ply + SS].static_eval = NO_SCORE;
            best = -INF;
        } else {
            raw_eval = match entry {
                Some(e) if e.eval != NO_SCORE => e.eval,
                _ => self.evaluate(pos, ply),
            };
            let correction = self.read_correction(pos, ply, raw_eval);
            doubt = correction.abs();
            let own_eval = self.adjusted(pos, raw_eval, correction);
            self.stack[ply + SS].static_eval = own_eval;
            self.stack[ply + SS].correction = correction;
            self.stack[ply + SS].raw_eval = raw_eval;
            let [two, one] = [2, 1].map(|back| self.stack[ply + SS - back].static_eval);
            let swing = if one == NO_SCORE { 0 } else { own_eval + one };
            let trend = if two == NO_SCORE { 0 } else { own_eval - two };
            let hope = 15 * (f_l3_expected() != 0 && !pv_node && ply == self.entered && self.hoped) as i32;
            static_eval = own_eval - lean(swing, trend) + hope + self.remembered(ply);
            best = entry.map_or(static_eval, |e| e.sharpen(static_eval));
            self.stack[ply + SS].known = table_knew(best, static_eval);
            let up = &self.stack[ply + SS - 1];
            if f_t3_pat_place() != 0
                && !pv_node
                && up.number > if up.mv.is_noisy() { 4 } else { 1 }
                && !up.mv.is_none()
                && (beta - if up.number > 4 && !up.mv.is_noisy() { 20 } else { 10 }..beta).contains(&best)
                && beta.abs() < MATE_IN_MAX
            {
                if entry.is_none() {
                    self.sh.tt.store(pos.table_key(), Move::NONE, NO_SCORE, raw_eval, 0, BOUND_NONE, former_pv, ply);
                }
                return beta;
            }
            // Standing still while a pawn attacks a piece costs a move to save
            // it: the evaluation alone is worth less then.
            if f_t_bite() != 0
                && entry.is_none_or(|e| e.bound == BOUND_NONE)
                && best.abs() < MATE_IN_MAX - 40
                && pawn_hits(pos, pos.stm ^ 1) & pos.colors[pos.stm] & !pos.pieces[PAWN] != 0
            {
                best -= 40;
            }
            if self.px.on {
                self.stack[ply + SS].prize = crate::truth::unsaid(pos.best_exchange());
            }
            if self.px.on && !self.px.child {
                let p = self.px.rate(8, 0);
                if self.px.chance(p) && self.px.split() {
                    self.node_limit = self.nodes + self.px.cap;
                    self.sh.stop.store(false, Relaxed);
                    let line = self.worth_facts(pos, ply, swing, trend, static_eval, raw_eval, alpha, entry);
                    let before = self.nodes;
                    self.stack[ply + SS] = Stack { number: 1, spared: 0, extended: self.stack[ply + SS - 1].extended, former_pv, with_line: false, ..self.stack[ply + SS] };
                    let v = self.search(pos, -INF, INF, 5, ply, false);
                    if !self.stopped && v.abs() < 2000 {
                        let line = format!("E {} {} 0 0 {v} {} {line}\n", self.px.game, (p * 1e9) as i64, self.nodes - before);
                        self.px.write(&line);
                    }
                    self.px.end();
                }
            }
            if best >= beta {
                if best.abs() < MATE_IN_MAX && (f_r2_mated_beta() == 0 || beta.abs() < MATE_IN_MAX) {
                    best = beta + (best - beta) * qs_keep() / 100;
                }
                if entry.is_none_or(|e| e.bound == BOUND_NONE) {
                    self.sh.tt.store(pos.table_key(), Move::NONE, best, raw_eval, 0, BOUND_LOWER, former_pv, ply);
                }
                return best;
            }
            alpha = alpha.max(best);
        }

        if !in_check && !tt_move.is_noisy() && f_x_qs_hash() == 0 {
            tt_move = Move::NONE;
        }
        let at = in_check.then(|| self.lookup(pos, ply));
        let previous = self.stack[ply + SS - 1].mv;
        let mut picker = Picker::new(tt_move, Move::NONE, true);
        if f_t_retake() != 0 && previous.is_noisy() {
            picker.retake = Some(previous.to());
        }
        let mut step = 0;
        let mut first_tried = Move::NONE;
        let mut best_move = Move::NONE;
        let mut tried = 0;
        // The last quiet evasion that failed, for `f_p_evasion`.
        let mut vain = Move::NONE;
        // The last quiet tried, and how many of the `last_chance`s are used up.
        let mut last_quiet = Move::NONE;
        let mut chances = 0;
        let futility = static_eval + qs_fut() + qs_doubt() * f_x_terms() * (doubt - DOUBT) / 64 + qs_men() * weak_terms() * men(pos) / 8;
        let futility = if f_x_doubt_wide() != 0 { futility + fut_doubt() * doubt / 64 } else { futility };
        let dearer = if f_o4_band_capture() != 0 { self.counts.dear[pos.stm] } else { 0 };
        // The quiets of `f_g3_quiet_*`, once they are asked for, and those that
        // were tried here before them.
        let quieter = Self::quieter() && !in_check && !pv_node && self.entered == ply;
        let own_gap = if quieter { alpha - self.stack[ply + SS].static_eval } else { 0 };
        let mut tries: Option<[Move; 2]> = None;
        let mut before = [Move::NONE; 4];
        let mut ours = Move::NONE;
        self.keys.push(pos.hash);
        while let Some(mv) = picker
            .next(pos, self, at.as_ref())
            .or_else(|| self.late_quiet(pos, ply, futility > alpha, &mut step))
            .or_else(|| {
                let gap = if best_move.is_none() { alpha - static_eval } else { INF };
                self.last_chance(pos, ply, gap, last_quiet, &mut chances)
            })
            .or_else(|| {
                if !quieter {
                    return None;
                }
                let tries = tries.get_or_insert_with(|| self.quiet_tries(pos, ply, own_gap));
                let next = tries.iter_mut().find(|m| !m.is_none() && !before.contains(m))?;
                ours = std::mem::replace(next, Move::NONE);
                Some(ours)
            })
        {
            if !pos.is_legal(mv) {
                continue;
            }
            // A capture that can just lift us to alpha (`f_o4_band_capture`).
            let mut just = false;
            if quieter && !mv.is_noisy() {
                before[(tried as usize) & 3] = mv;
            }
            if best > -MATE_IN_MAX && (ours.is_none() || mv != ours) {
                if in_check {
                    // One sound evasion found: quiet alternatives rarely matter.
                    let close = f_a3_evade_close() != 0 && best >= alpha - 100;
                    let mut most = 2 - f_rqs_evade() * !close as i32;
                    // How many more are tried, the histories say.
                    if f_p_evasion() != 0
                        && !mv.is_noisy()
                        && tried > 0
                        && let Some(at) = &at
                    {
                        let said = self.quiet_history(pos, mv, at) - self.lift();
                        most += if said > 0 { 1 } else { -((said < -hist_spare()) as i32) };
                    }
                    let before = self.stack[ply + SS - 1].static_eval;
                    let open = f_promise() != 0 && before != NO_SCORE && best < -before - 50;
                    if !mv.is_noisy() && tried >= most && !(pv_node && f_v_evade() != 0) && !open {
                        // No more quiets; the captures behind them still count.
                        if f_r2_evasion_captures() != 0 {
                            picker.skip_quiets = true;
                            continue;
                        }
                        break;
                    }
                } else if f_x_qs_hash() == 0 || mv.is_noisy() || mv != tt_move {
                    // The capture cannot lift us to alpha even if it is free.
                    let recapture = previous.is_noisy() && mv.to() == previous.to();
                    let free = mv.is_promo()
                        || (recapture && f_qs_recapture() | f_qs_take_back() != 0)
                        // The last piece: what is left is a pawn ending, whose
                        // worth no margin on this evaluation tells.
                        || (f_t_last_piece() != 0 && pos.takes_last_piece(mv));
                    if !free {
                        // (Not for a quiet check: those lift us three times as often.)
                        let dearer = if mv.is_noisy() { dearer } else { 0 };
                        let gain = futility + dearer + SEE_VALUE[victim(pos, mv)] * qs_victim() / 100;
                        if gain <= alpha {
                            best = best.max(gain);
                            continue;
                        }
                        // (By the margin that no count has moved.)
                        just = f_o4_band_capture() != 0 && mv.is_noisy() && !pv_node && (1..=80).contains(&(gain - dearer - alpha));
                    }
                    if tried >= qs_moves() && !pv_node && mv.to() != previous.to() && !mv.is_promo() {
                        continue;
                    }
                    // Behind alpha the whole exchange has to close the gap,
                    // not its first capture alone.
                    let gap = if f_t_net_gain() != 0 && !free { (alpha - futility).max(0) } else { 0 };
                    // A bishop for a knight is an even trade.
                    let even = f_l3_even_trade() != 0 && mv.is_capture() && victim(pos, mv) == KNIGHT;
                    let gap = if even { gap - (SEE_VALUE[BISHOP] - SEE_VALUE[KNIGHT]) } else { gap };
                    if self.px.on && !self.px.child && mv.is_capture() && !pv_node {
                        let sound = pos.see_ge(mv, qs_see() + gap);
                        let p = if sound { self.px.rate(6, 0) } else { self.px.rate(7, 0) };
                        if self.px.chance(p) && self.px.split() {
                            self.node_limit = self.nodes + self.px.cap;
                            self.sh.stop.store(false, Relaxed);
                            let f = crate::truth::facts(pos, mv);
                            let a = alpha;
                            let next = self.play(pos, mv, ply);
                            let before = self.nodes;
                            let q = -self.qsearch(&next, -a - 1, -a, ply + 1);
                            let nq = self.nodes - before;
                            self.stack[ply + SS] = Stack { number: 1, spared: 0, extended: self.stack[ply + SS - 1].extended, former_pv, with_line: false, ..self.stack[ply + SS] };
                            let r = -self.search(&next, -a - 1, -a, 3, ply + 1, true);
                            self.keys.pop();
                            let node = self.search(pos, a, a + 1, 4, ply, true);
                            if !self.stopped {
                                let line = format!("Q {} {} {} {} {} {} {} {nq} {} {tried} {}\n", self.px.game, (p * 1e9) as i64, sound as i32, (a - static_eval).clamp(-9999, 9999), (q - a).clamp(-9999, 9999), (r - a).clamp(-9999, 9999), (node - a).clamp(-9999, 9999), recapture as i32, crate::truth::told(&f));
                                self.px.write(&line);
                            }
                            self.px.end();
                        }
                    }
                    if !(recapture && f_qs_take_back() != 0) && !pos.see_ge(mv, qs_see() + gap) {
                        continue;
                    }
                }
            }
            let next = self.play(pos, mv, ply);
            // Only a move of the search has a place that says something.
            if f_t3_pat_place() != 0 {
                self.stack[ply + SS].number = 0;
            }
            tried += 1;
            if f_t_learn() != 0 && tried == 1 {
                first_tried = mv;
            }
            let spent = self.check_spent;
            if checking() && !in_check && !mv.is_noisy() && next.in_check() {
                self.check_spent = true;
            }
            let mut score = -self.qsearch(&next, -beta, -alpha, ply + 1);
            if f_l3_quiet() | f_l3_quiet_point() | f_l3_after_trade() | f_l3_quiet_proof() != 0 && !in_check && !mv.is_noisy() {
                last_quiet = mv;
                if f_l3_quiet_proof() != 0 && score > alpha && !self.proving && !self.stopped {
                    self.proving = true;
                    // What a search tells the next node, and quiescence does not.
                    let danger = Danger::new(pos);
                    self.stack[ply + SS] = Stack {
                        number: 0,
                        spared: 0,
                        threats: danger.by_any,
                        menaced: danger.threatened,
                        extended: self.stack[ply + SS - 1].extended,
                        former_pv,
                        with_line: false,
                        ..self.stack[ply + SS]
                    };
                    score = -self.search(&next, -beta, -alpha, 1, ply + 1, false);
                    self.proving = false;
                }
            }
            if checking() {
                self.check_spent = spent;
            }
            if self.stopped {
                self.keys.pop();
                return 0;
            }
            if just {
                self.counts.note_capture(pos.stm, score > alpha);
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
                        // Quiescence sees far more captures than the search:
                        // one that cuts after another failed teaches the
                        // captures' history as a search of depth one would.
                        if f_t_learn() != 0 && !in_check && tried > 1 && mv.is_noisy() && first_tried.is_noisy() {
                            let bonus = lesson(1, capt_mult(), capt_sub(), capt_max());
                            for (m, bonus) in [(mv, bonus), (first_tried, -bonus)] {
                                let i = capt_index(pos, 0, m);
                                learn(&mut self.hist.capt[i], bonus);
                                learn(&mut self.hist.capt[i + 1], bonus);
                            }
                        }
                        // And they learn from the evasion that cut after
                        // another quiet one had failed.
                        if f_p_evasion() != 0
                            && !vain.is_none()
                            && !mv.is_noisy()
                            && let Some(at) = &at
                        {
                            let bonus = lesson(1, hist_mult(), hist_sub(), hist_max());
                            self.learn_quiet(pos, mv, at, bonus);
                            self.learn_quiet(pos, vain, at, -bonus);
                        }
                        break;
                    }
                }
            }
            if f_p_evasion() != 0 && in_check && !mv.is_noisy() {
                vain = mv;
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

    /// Whether the quiet move into `pos` threw the evaluation by more than half
    /// a pawn, at an end of the main line no deeper than the iteration.
    fn restless(&mut self, pos: &Position, ply: usize) -> bool {
        let previous = self.stack[ply + SS - 1];
        if previous.mv.is_noisy() || previous.static_eval == NO_SCORE || ply as i32 > self.root_depth || pos.in_check() {
            return false;
        }
        let raw = self.evaluate(pos, ply);
        let now = self.adjusted(pos, raw, self.read_correction(pos, ply, raw));
        (now + previous.static_eval).abs() > 50
    }

    /// The move to the position that the hash table holds, by its deepest
    /// result, as worth beta or more to us. None if there is no such move.
    #[inline(never)]
    fn known_refutation(&self, pos: &Position, beta: i32, ply: usize) -> Move {
        let mut list = MoveList::new();
        pos.gen_moves(&mut list, true, true);
        for &mv in list.as_slice() {
            self.sh.tt.prefetch(pos.table_key_after(mv));
        }
        let (mut best, mut deepest) = (Move::NONE, 0);
        for &mv in list.as_slice() {
            if let Some(e) = self.sh.tt.probe(pos.table_key_after(mv), ply + 1)
                && e.bound & BOUND_UPPER != 0
                && -e.score >= beta
                && e.depth > deepest
                && pos.is_legal(mv)
            {
                (best, deepest) = (mv, e.depth);
            }
        }
        best
    }

    /// The hash move against all others: they are searched alone to half the
    /// depth, asked only whether one of them comes within a margin of the
    /// hash score. The answer is how far the best of them fell short (above
    /// zero: the hash move stands alone) and the score they reached. The
    /// node's own counters are left as they were.
    #[allow(clippy::too_many_arguments)]
    fn singular(&mut self, pos: &Position, e: &TTEntry, beta: i32, depth: i32, ply: usize, cut_node: bool, pv_node: bool) -> (i32, i32) {
        let s = ply + SS;
        let former = self.stack[s].former_pv && !pv_node;
        let trust = (e.depth - depth).clamp(-3, 3);
        let lead = (e.score - beta).clamp(-128, 128);
        let margin = 16 * (se_margin() + se_former() * former as i32) + se_trust() * f_x_terms() * trust + se_lead() * weak_terms() * lead / 32;
        let bar = e.score - depth * margin.max(16) / 256;
        // At depth 0 quiescence would answer, which knows no excluded move.
        let look = ((depth - 1) * se_share() / 100).max(1);
        if let Some(score) = self.told(pos, e.mv, bar, look, if pv_node { INF } else { beta }) {
            return (bar - score, score);
        }
        let kept = (self.stack[s], self.stack[s + 1]);
        let cutoffs = self.stack[s + 2].cutoffs;
        self.stack[s].excluded = e.mv;
        let score = self.search(pos, bar - 1, bar, look, ply, cut_node);
        (self.stack[s], self.stack[s + 1]) = kept;
        if f_r2_test_cutoffs() != 0 {
            self.stack[s + 2].cutoffs = cutoffs;
        }
        self.tell(pos, e.mv, bar, look, score);
        (bar - score, score)
    }

    /// The place of a test in `told`, and what marks it as this one's.
    #[inline(always)]
    fn told_at(pos: &Position, mv: Move) -> (usize, u64) {
        let key = pos.table_key() ^ (mv.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        (key as usize % TOLD, key >> 32 << 32)
    }

    /// The score of the others if their last test here says enough: one of
    /// them came within the margin, today's too, and the look was at most
    /// `told_age` plies shallower than one now (`told_cut` if the score ends
    /// the node). By our counts a new test then finds the hash move alone in 2
    /// or 3 cases of 100. Since the look grows with the depth, the question is
    /// asked anew every few iterations. Only "not alone" is remembered:
    /// "alone" changes in one case of ten.
    #[inline(always)]
    fn told(&self, pos: &Position, mv: Move, bar: i32, look: i32, beta: i32) -> Option<i32> {
        if f_told() == 0 {
            return None;
        }
        let (slot, mark) = Self::told_at(pos, mv);
        let known = self.told[slot];
        let (score, then) = ((known >> 8) as i16 as i32, (known & 255) as i32);
        let age = if score >= beta { told_cut() } else { told_age() };
        (known >> 32 << 32 == mark && then != 0 && score >= bar && look - then <= age).then_some(score)
    }

    #[inline(always)]
    fn tell(&mut self, pos: &Position, mv: Move, bar: i32, look: i32, score: i32) {
        if f_told() == 0 || self.stopped {
            return;
        }
        let (slot, mark) = Self::told_at(pos, mv);
        let holds = score >= bar && score.abs() < MATE_IN_MAX;
        self.told[slot] = if holds { mark | (score as i16 as u16 as u64) << 8 | look.min(255) as u64 } else { 0 };
    }

    /// The move that beat the bar when `mv` was last tested against the others
    /// here; none if none did, or that is not known.
    #[inline(always)]
    fn rival(&self, pos: &Position, mv: Move) -> Move {
        let (slot, mark) = Self::told_at(pos, mv);
        let known = self.challengers[slot];
        if known >> 32 << 32 == mark { Move(known as u16) } else { Move::NONE }
    }

    /// Whether the quiet `mv`, which has just come up, goes back into its list
    /// because the evaluation after it, which its search needs anyway, lies below
    /// alpha. Each is asked once; the last of a list has nothing to wait for.
    #[inline(never)]
    fn put_off(&mut self, pos: &Position, picker: &mut Picker, mv: Move, alpha: i32, ply: usize) -> bool {
        let mark = (mv.from() ^ 5 * mv.to()) & 255;
        let known = &mut picker.heard[mark / 64];
        if *known >> (mark % 64) & 1 != 0 || !pos.is_legal(mv) {
            return false;
        }
        *known |= 1 << (mark % 64);
        let next = self.play(pos, mv, ply);
        if next.in_check() {
            return false;
        }
        let mut lead = self.evaluate_after(&next, ply).0 - alpha;
        // The network does not see that something can be taken.
        if lead > -60 && !pos.see_ge(mv, 0) {
            lead = -60;
        }
        if lead >= -25 {
            return false;
        }
        picker.cur -= 1;
        picker.set_score(picker.cur, picker.handed + 240 * lead.max(-300));
        picker.quiets_out -= f_m3_capture_waits() as usize;
        true
    }

    /// Whether the result of the move `mv`, within 40 of alpha, is one that our
    /// counts found wrong far more often than others (`f_x3_*`).
    #[inline(never)]
    fn doubtful(&self, pos: &Position, next: &Position, mv: Move, ply: usize, v: Verdict) -> bool {
        let gap = (v.score - v.alpha).abs();
        if !mv.is_noisy() {
            return f_x3_unexpected_quiet() != 0 && v.score > v.alpha && !v.cut_node && v.depth >= 8 && gap <= 25;
        }
        // The reply that the table names takes on another square: the captures
        // have not come to an end.
        let elsewhere = || {
            f_x3_elsewhere() != 0
                && v.depth >= 4
                && gap <= 20
                && self.probe(next, ply + 1).is_some_and(|e| e.mv.is_capture() && e.mv.to() != mv.to())
        };
        if v.score > v.alpha {
            return f_x3_unexpected() != 0 && !v.cut_node && gap <= 25 || elsewhere();
        }
        // A piece takes, and we have a passed pawn more than before.
        let frees = || {
            pos.piece_bb(pos.stm, PAWN) >> mv.from() & 1 == 0
                && passed_pawns(next, pos.stm).count_ones() > passed_pawns(pos, pos.stm).count_ones()
        };
        f_x3_first_fails() != 0 && v.cut_node && v.seen == 1 && gap <= 25
            || f_x3_near_miss() != 0 && v.depth >= 4 && v.looked < v.depth - 1 && gap <= 20
            || f_x3_passer() != 0 && v.depth >= 4 && frees()
            || elsewhere()
            || f_x3_duty() != 0 && pos.see_ge(mv, 0) && overburdened(pos, next, mv)
    }

    fn worth_facts(&self, pos: &Position, ply: usize, swing: i32, trend: i32, static_eval: i32, raw_eval: i32, alpha: i32, entry: Option<TTEntry>) -> String {
        use crate::truth::*;
        let ps = passed(pos);
        let previous = self.stack[ply + SS - 1].mv;
        let danger = Danger::new(pos);
        let theirs = Danger::new(&ps);
        let (lift0, mv) = best_see(pos);
        let retake = if previous.is_capture() {
            let mut list = MoveList::new();
            pos.gen_moves(&mut list, true, false);
            list.as_slice().iter().filter(|m| m.is_capture() && m.to() == previous.to() && pos.is_legal(**m)).map(|m| see(pos, *m)).max().unwrap_or(0).max(0)
        } else {
            0
        };
        let mut n = 0;
        let lift3 = best(pos, CHECKS, 64, -INF, INF, 8, &mut n);
        n = 0;
        let pass3 = best(&ps, CHECKS, 64, -INF, INF, 8, &mut n);
        let e = entry.map_or((0, 0, 0), |e| (e.bound as i32, e.depth, e.score.clamp(-3000, 3000)));
        format!(
            "{static_eval} {raw_eval} {swing} {trend} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
            self.stack[ply + SS].prize, self.stack[ply + SS - 1].prize, self.stack[ply + SS - 2].prize, self.stack[ply + SS - 1].spared, self.stack[ply + SS - 1].number, pos.best_exchange(), self.stack[ply + SS - 1].history, previous.is_none() as i32,
            alpha.clamp(-3000, 3000), e.0, e.1, e.2, lift0, lift3, best_see(&ps).0, pass3, retake, danger.threatened.count_ones(), hangs(pos, danger.by_any, danger.threatened) as i32,
            theirs.threatened.count_ones(), self.adjusted(pos, raw_eval, 0), self.read_correction(pos, ply, raw_eval), self.shadow_says(0, pos, ply), self.shadow_says(1, pos, ply), self.shadow_says(2, pos, ply), if mv.is_none() { 6 } else { pos.piece_on(mv.from()) % 6 }, previous.is_noisy() as i32, pos.occ().count_ones()
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn cut_facts(&self, pos: &Position, ply: usize, depth: i32, cut_node: bool, beta: i32, eval: i32, static_eval: i32, raw_eval: i32, margin: i32, said: i32, trend: i32, swing: i32, entry: Option<TTEntry>, tt_move: Move) -> String {
        let s = ply + SS;
        let us = pos.stm;
        let deaf = |x: i32| x.clamp(-9999, 9999);
        let e = entry.map_or((0, 0, 0), |e| (e.bound as i32, e.depth - depth, deaf(e.score - beta)));
        let danger = Danger::new(pos);
        let mut turned = *pos;
        turned.make_null();
        let theirs = Danger::new(&turned);
        let (previous, two, three) = (self.stack[s - 1], self.stack[s - 2], self.stack[s - 3]);
        let kind = |m: Move| if m.is_none() { 0 } else if m.is_noisy() { 2 } else { 1 };
        let plain = pos.pieces[PAWN] | pos.pieces[KING];
        let count = |b: u64| b.count_ones() as i32;
        let rank = |b: u64, c: usize| (0..64).filter(|q| b >> q & 1 != 0).map(|q| if c == WHITE { rank_of(q) } else { 7 - rank_of(q) }).max().unwrap_or(0) as i32;
        let (ours_p, theirs_p) = (passed_pawns(pos, us), passed_pawns(pos, us ^ 1));
        let ring = king_attacks(pos.king_sq(us));
        let gain = [59, 280, 480].iter().filter(|&&x| pos.threatens_more_than(x)).count();
        let to_pt = if previous.mv.is_none() { 6 } else { pos.piece_on(previous.mv.to()) as i32 % 6 };
        let f: Vec<i32> = vec![
            ply as i32, self.root_depth, depth, cut_node as i32, deaf(eval - beta), margin, deaf(static_eval - beta), deaf(raw_eval - beta), said, trend, swing,
            e.0, e.1, e.2, kind(tt_move), count(danger.threatened), hangs(pos, danger.by_any, danger.threatened) as i32,
            count(theirs.threatened), hangs(&turned, theirs.by_any, theirs.threatened) as i32, gain as i32,
            previous.number, previous.spared, kind(previous.mv), to_pt,
            two.number, two.spared, kind(two.mv), kind(three.mv),
            (!previous.mv.is_none() && !three.mv.is_none() && three.mv.to() == previous.mv.from()) as i32,
            (!previous.mv.is_none() && !two.mv.is_none() && two.mv.to() == previous.mv.to()) as i32,
            if previous.mv.is_none() { 0 } else { (danger.by_any ^ self.stack[s - 1].threats).count_ones() as i32 },
            count(pos.occ()), count(pos.pieces[PAWN]), count(pos.pieces[QUEEN] & pos.colors[us]), count(pos.pieces[QUEEN] & pos.colors[us ^ 1]),
            count(pos.colors[us] & !plain), count(pos.colors[us ^ 1] & !plain),
            count(ours_p), rank(ours_p, us), count(theirs_p), rank(theirs_p, us ^ 1), count(ring & danger.by_any),
            pos.halfmove as i32, locked_pairs(pos) as i32, self.stack[s].cutoffs, self.stack[s + 1].cutoffs,
            previous.former_pv as i32, self.stack[s - 1].history, deaf(beta), deaf(two.static_eval - beta), previous.extended,
        ];
        f.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" ")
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
        // A capture has refuted the first move by little: this ply more has to
        // confirm it, and no evaluation may do so instead (`f_l3_narrow_capture`).
        let mut narrow = false;
        if depth <= 0 {
            if !(f_v_restless() != 0 && beta - alpha > 1 && self.restless(pos, ply)) {
                let asks = f_l3_narrow_capture() != 0 && beta - alpha == 1 && self.stack[ply + SS - 1].number == 1;
                if asks {
                    self.stack[ply + SS].mv = Move::NONE;
                }
                let score = self.hand_over(pos, alpha, beta, ply, cut_node);
                // (The move played last is the one that cut; none: it stood pat.)
                narrow = asks
                    && !self.stopped
                    && (beta..=beta + 20).contains(&score)
                    && score.abs() < MATE_IN_MAX
                    && self.stack[ply + SS].mv.is_noisy()
                    && !pos.in_check();
                if !narrow {
                    return score;
                }
            }
            depth = 1;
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
        // What the node is worth at least, whatever its searched moves give.
        let mut least = -INF;

        if !root {
            if self.is_draw(pos, ply) {
                return self.drawn(ply);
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
            if alpha < self.drawn(ply) && self.stack[s].excluded.is_none() && self.can_repeat(pos, ply) {
                alpha = self.drawn(ply);
                least = alpha;
            }
            if f_d_cannot_win() != 0 && self.stack[s].excluded.is_none() {
                let (low, high) = winnable(pos);
                least = least.max(low);
                alpha = alpha.max(low);
                beta = beta.min(high);
                if alpha >= beta {
                    return alpha.min(high);
                }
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
        // (The table keeps an older move beside a bound that no move reached.)
        let stale = f_c_forget() != 0 && entry.is_some_and(|e| e.bound == BOUND_UPPER && !e.mv.is_none());
        let tt_move = if partial {
            self.first
        } else if stale {
            Move::NONE
        } else {
            entry.map_or(Move::NONE, |e| e.mv)
        };
        let previous = self.stack[s - 1];
        if !testing {
            self.stack[s].former_pv = pv_node || entry.is_some_and(|e| e.pv);
        }
        let former_pv = self.stack[s].former_pv;
        if f_o_unplayed() != 0 {
            self.stack[s].wanted = if testing { excluded } else { tt_move };
        }
        if let Some(e) = entry {
            // A result that speaks against the evaluation and against what the
            // parent expects has to be a ply deeper.
            let odd = f_b_hash() != 0
                && !in_check
                && e.eval != NO_SCORE
                && if e.score >= beta { !cut_node && e.eval < beta } else { cut_node && e.eval > alpha };
            if !pv_node && e.depth >= depth + odd as i32 && pos.halfmove < 90 && e.settles(alpha, beta) {
                let hollow = f_o_drawn_hash() != 0 && e.score == self.drawn(ply);
                let teaches = f_z_hash_lesson() | f_z_lessons_both() == 0 && !hollow;
                if teaches && e.score >= beta && !tt_move.is_none() && !tt_move.is_noisy() && hist_hash() != 0 && pos.is_pseudo_legal(tt_move) {
                    let bonus = lesson(depth, hist_mult(), hist_sub(), hist_max()) * hist_hash() / 100;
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
                    && !hollow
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
            // An answer from a ply or two less, "at least beta", with 25 to spare
            // for each ply that is missing, which the parent expected and the
            // evaluation bears out. (After the next iteration it is too old.)
            let short = depth - e.depth;
            if f_a3_short_answer() != 0
                && (1..=2).contains(&short)
                && cut_node
                && !former_pv
                && !in_check
                && pos.halfmove < 90
                && e.bound & BOUND_LOWER != 0
                && e.score >= beta + 25 * short
                && e.score < MATE_IN_MAX
                && e.eval != NO_SCORE
                && e.eval >= beta
            {
                return e.score;
            }
        }

        // A ply more than asked, and as good as an answer: a search of this
        // depth would know less.
        if f_t_near_main() != 0
            && !pv_node
            && depth <= 6
            && pos.halfmove < 90
            && let Some(e) = entry
            && e.depth > depth
            && e.score.abs() < MATE_IN_MAX - 10
        {
            if e.bound == BOUND_LOWER && e.score + 10 >= beta {
                return beta;
            }
            if e.bound == BOUND_UPPER && e.score - 10 <= alpha {
                return alpha;
            }
        }

        // The path expects the node to beat beta or not to. A result that the
        // table holds from a few plies less, for this same window, is right
        // about it four times in five where the two disagree.
        let mut cut_node = cut_node;
        if f_rhash_type() != 0
            && !pv_node
            && let Some(e) = entry
            && e.depth >= depth - 8
            && e.settles(alpha, beta)
        {
            cut_node = e.score >= beta;
        }

        // ----- Where the node stands -----
        // `static_eval` is the corrected network, `eval` the best estimate
        // once the hash score is taken into account.
        let estimate = |own: i32| {
            let sharp = entry.map_or(own, |e| e.sharpen(own));
            // A score that only quiescence stands behind moves the estimate
            // half the way: it saw captures alone.
            // (`f_a3_half_upper`: a score it holds for at least was made by a move
            // or by standing pat, and quiet moves could only add to it.)
            let shown = |e: TTEntry| f_a3_half_upper() != 0 && e.bound == BOUND_LOWER;
            let half = f_n_half_trust() != 0 && sharp.abs() < MATE_IN_MAX && entry.is_some_and(|e| e.depth == 0 && !shown(e));
            if half {
                (own + sharp) / 2
            } else if f_t3_beyond() != 0 {
                beyond(own, sharp, entry)
            } else {
                sharp
            }
        };
        let (raw_eval, static_eval, eval);
        // The correction, and its size.
        let mut said = 0;
        let mut doubt = 0;
        if in_check {
            raw_eval = NO_SCORE;
            static_eval = NO_SCORE;
            eval = -INF;
        } else if testing {
            raw_eval = NO_SCORE;
            static_eval = self.stack[s].static_eval;
            eval = static_eval;
            said = self.read_correction(pos, ply, self.stack[s].raw_eval);
            doubt = said.abs();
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
            let correction = self.read_correction(pos, ply, raw_eval);
            said = correction;
            doubt = correction.abs();
            static_eval = self.adjusted(pos, raw_eval, correction);
            eval = estimate(static_eval);
            self.stack[s].correction = correction;
            self.stack[s].raw_eval = raw_eval;
            if f_reval_swing() != 0 {
                self.stack[s].plain_eval = static_eval - correction;
            }
            if f_reval_proof() | f_reval_near() != 0 && entry.is_some_and(|e| e.bound != BOUND_NONE && e.depth > 0) {
                let off = (eval - static_eval).abs().min(128);
                // A bound far away contradicts nothing, but supports nothing either.
                let far = f_reval_near() != 0 && entry.is_some_and(|e| (e.score - static_eval).abs() > 50);
                doubt = if off != 0 {
                    doubt + off / 4
                } else if far {
                    doubt
                } else {
                    doubt / 2
                };
            }
        }
        // How far doubt moves the margins, and how much depth it gives.
        let mut doubt_margin = doubt * (1 - f_z_doubt_margin());
        if f_x_doubt_more() != 0 && f_z_doubt_margin() == 0 && !in_check {
            // The mean stays, so that this is no wider margin on the whole.
            doubt_margin += (doubt - DOUBT) / 2;
        }
        let doubt_depth = doubt * (1 - f_z_doubt_depth());
        self.stack[s].static_eval = static_eval;
        // Our evaluation against the mover's own before its move: above zero,
        // the move into this node made things worse for the mover.
        let swing = if in_check || previous.static_eval == NO_SCORE {
            0
        } else if f_reval_swing() != 0 {
            self.stack[s].plain_eval + previous.plain_eval
        } else {
            static_eval + previous.static_eval
        };
        // Our evaluation against the one two plies ago.
        let now = if f_reval_rise() != 0 && eval.abs() < MATE_IN_MAX { eval } else { static_eval };
        let trend = if in_check {
            0
        } else {
            let two = self.stack[s - 2].static_eval;
            let before = if two != NO_SCORE { two } else { self.stack[s - 4].static_eval };
            if before == NO_SCORE { 1 } else { now - before }
        };
        let improving = trend > 0;
        let slope = trend.clamp(-128, 128);
        // What the tables learn from is the node's own evaluation.
        let own_eval = static_eval;
        let (static_eval, eval) = if !in_check {
            let leaning = own_eval - lean(swing, trend) + self.remembered(ply);
            (leaning, estimate(leaning))
        } else {
            (static_eval, eval)
        };

        if !testing && !in_check {
            self.stack[s].known = table_knew(eval, static_eval);
        }

        if self.px.on && !testing {
            self.stack[s].prize = if in_check { 0 } else { crate::truth::unsaid(pos.best_exchange()) };
        }
        if self.px.on && !self.px.child && !in_check && !testing && !root {
            let p = self.px.rate(8, depth);
            if self.px.chance(p) && self.px.split() {
                self.node_limit = self.nodes + self.px.cap;
                self.sh.stop.store(false, Relaxed);
                let line = self.worth_facts(pos, ply, swing, trend, static_eval, raw_eval, alpha, entry);
                let before = self.nodes;
                let v = self.search(pos, -INF, INF, (depth + 2).clamp(5, 8), ply, false);
                if !self.stopped && v.abs() < 2000 {
                    let line = format!("E {} {} {depth} {} {v} {} {line}\n", self.px.game, (p * 1e9) as i64, cut_node as i32, self.nodes - before);
                    self.px.write(&line);
                }
                self.px.end();
            }
        }
        if f_g_killer() == 0 {
            self.stack[s + 1].killer = Move::NONE;
        }
        self.stack[s + 1].excluded = Move::NONE;
        self.stack[s].extended = if root { 0 } else { previous.extended };
        self.stack[s + 2].cutoffs = 0;
        if f_d3_choice() != 0 {
            self.stack[s].with_line = (root || previous.with_line) && self.line.get(ply) == Some(&pos.hash);
        }
        if root {
            // Nothing above the root starts the count for its children.
            self.stack[s + 1].cutoffs = 0;
        }

        if !root && !testing && !in_check && previous.static_eval != NO_SCORE {
            // A quiet move after which the evaluation swung towards the mover
            // was probably a good one, whatever the search later says.
            if !previous.mv.is_none() && !previous.mv.is_noisy() {
                let level = if f_r2_swing_level() != 0 { self.swing_level >> 16 } else { 60 * f_x_swing() };
                let mut bonus = hist_swing() * (level - swing);
                if f_o4_swing_unit() != 0 {
                    self.counts.note_swing(swing);
                    bonus = bonus * self.counts.calm / UNIT;
                }
                let bonus = bonus.clamp(-1200, 1200);
                // The level follows the swings: all lessons together add up to
                // no more than it has moved.
                if f_r2_swing_level() != 0 {
                    self.swing_level -= bonus;
                }
                let bonus = if f_x_surprise() != 0 { by_surprise(bonus, previous.history) } else { bonus };
                learn(&mut self.hist.main[main_index(pos.stm ^ 1, previous.threats, previous.mv)], bonus);
            }
            // A move spared much effort that did not hurt its side deserves
            // some of it back; one that did hurt deserves less still.
            if f_z_hindsight() != 0 {
                // The depth stays as it was given.
            } else if previous.spared >= again_back() && swing <= 0 {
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

        // The move kept by a node that failed low is no proof (`f_p_closest_hint`).
        let hinted = f_p_closest_hint() != 0 && !pv_node && entry.is_some_and(|e| e.bound == BOUND_UPPER && !e.mv.is_none());

        // ----- Leaving early -----
        // The lead is half to a whole of the margin (`Counts::note_lead`).
        let mut on_edge = false;
        if !pv_node && !testing && !narrow {
            // Reverse futility: so far ahead that the remaining depth will not
            // change it. The margin has to go on growing with depth: a wrong
            // cut below a flat one is repeated in every iteration.
            if !in_check && !former_pv && depth <= prune_depth() + 1 && eval < MATE_IN_MAX && beta > -MATE_IN_MAX {
                let mut margin = rfp_margin() * depth + rfp_curve() * depth * depth / 16
                    - rfp_better() * improving as i32
                    - rfp_swing() * (swing > 0) as i32
                    + rfp_quiet() * (!tt_move.is_none() && !tt_move.is_noisy() && !hinted) as i32
                    + if f_v3_against() != 0 { 90 * (-said).max(0) / 64 } else { rfp_doubt() * doubt_margin / 64 }
                    - rfp_trend() * weak_terms() * (slope - RISE) / 128
                    + rfp_men() * weak_terms() * men(pos) * depth / 64
                    - rfp_place() * weak_terms() * place(previous.number) / 8;
                // Near the leaves the lead may be smaller if a pawn can take the
                // piece that just moved: more is to be won than the evaluation shows.
                if f_c_rfp_pawn() != 0 && depth <= 6 && !previous.mv.is_none() {
                    let to = previous.mv.to();
                    let ours = pos.pieces[PAWN] & pos.colors[pos.stm];
                    margin -= 40 * (pos.piece_on(to) % 6 != PAWN && pawn_attacks(pos.stm ^ 1, to) & ours != 0) as i32;
                }
                if f_v3_side() != 0 {
                    margin -= raw_eval.clamp(-300, 300) / 6;
                }
                if f_v3_slide() != 0 && ply >= 2 && self.stack[s - 2].static_eval != NO_SCORE {
                    margin -= (raw_eval - self.stack[s - 2].raw_eval).clamp(-60, 60) / 2;
                }
                if rfp_hung() * f_x_terms() != 0 {
                    margin += rfp_hung() * f_x_terms() * Danger::new(pos).threatened.count_ones().min(2) as i32;
                }
                let mut margin = margin.max(depth * 4);
                // (By the margin that no count has moved.)
                on_edge = follows_tide() && depth <= 6 && (margin / 2..margin).contains(&(eval - beta));
                if f_o4_noise_lead() != 0 {
                    margin = margin * self.counts.unit / UNIT;
                }
                if f_o4_tide_lead() != 0 {
                    margin = (margin - self.counts.push(pos.stm, 24)).max(depth * 4);
                }
                // Of the rules that ask for a part of it, the one that asks least counts:
                // two of them do not make a quarter out of two halves.
                let full = margin;
                if f_t3_rfp_expected() != 0 && cut_node && previous.number > 1 && raw_eval >= beta {
                    margin = full * 5 / 8;
                }
                // Near the leaves a smaller lead is enough where nothing cheaper
                // attacks a piece of ours, and a larger one is asked elsewhere.
                // (`f_c_rfp_hang` asks for the larger one itself.)
                if f_p_rfp_calm() != 0 && depth <= 8 && (margin * 4 / 5..margin + 70).contains(&(eval - beta)) {
                    margin = if Danger::new(pos).threatened == 0 {
                        margin.min(full * 4 / 5)
                    } else {
                        margin + 70 * (1 - f_c_rfp_hang())
                    };
                }
                // A piece of theirs that something cheaper attacked before their
                // move, and still does, is as good as won; one of ours that hangs
                // is as good as lost, unless we take first.
                if f_h3_lead_prey() | f_h3_lead_hung() != 0 && (margin.min(full * 2 / 3)..margin * 3 / 2).contains(&(eval - beta)) {
                    let danger = Danger::new(pos);
                    let hangs = hangs(pos, danger.by_any, danger.threatened);
                    let prey = prey(pos, previous.menaced) != 0;
                    if f_h3_lead_prey() != 0 && prey && !hangs {
                        margin = margin.min(full * 2 / 3);
                    } else if f_h3_lead_hung() != 0 && hangs && !prey {
                        margin = margin * 3 / 2;
                    }
                }
                // An opponent who can win nothing by a capture has only quiet moves
                // to turn a lead, and those are what the margin overrates: half of it.
                if f_c3_calm_lead() != 0
                    && cut_node
                    && (4..=10).contains(&depth)
                    && (full / 2..margin).contains(&(eval - beta))
                    && !pos.threatens_more_than(59)
                {
                    margin = full / 2;
                }
                let stay = self.px.stay == ply;
                if stay {
                    self.px.stay = crate::probe::NONE;
                }
                if self.px.on && !self.px.child && eval + 700 >= beta && !root {
                    let x = (100 * (eval - beta) / margin.max(1)).max(0);
                    let p = (self.px.rate(2, depth) * if x < 12 { 2.5 } else if x < 50 { 1.5 } else { 0.4 }).min(1.0);
                    if self.px.chance(p) && eval + crate::truth::unsaid(pos.best_exchange()) >= beta && self.px.split() {
                        let cut = eval - beta >= margin && (eval != static_eval || raw_eval >= beta);
                        let line = self.cut_facts(pos, ply, depth, cut_node, beta, eval, static_eval, raw_eval, margin, said, trend, swing, entry, tt_move);
                        self.stack[s - 1].spared = 0;
                        let mut out = String::new();
                        self.node_limit = self.nodes + self.px.cap;
                        self.sh.stop.store(false, Relaxed);
                        for more in [0, 2] {
                            self.px.stay = ply;
                            let before = self.nodes;
                            let v = self.search(pos, alpha, beta, depth + more, ply, cut_node);
                            out += &if self.stopped { " -99999 0".to_string() } else { format!(" {} {}", v - beta, self.nodes - before) };
                        }
                        let line = {
                            let ps = crate::truth::passed(pos);
                            let mut n = 0;
                            let z = pos.best_exchange();
                            format!("R {} {} {}{out} {line} {z} {} {}\n", self.px.game, (p * 1e9) as i64, cut as i32, crate::truth::best_see(&ps).0, crate::truth::best(&ps, crate::truth::CHECKS, 64, -INF, INF, 8, &mut n))
                        };
                        self.px.write(&line);
                        self.px.end();
                    }
                }
                if !stay && eval - beta >= margin
                    && (f_t3_rfp_unexpected() == 0 || cut_node || depth > 1)
                    // A lead that only the correction makes does not cut: the
                    // network itself must reach beta, or the hash table say so.
                    && (f_c_rfp_raw() == 0 || eval != static_eval || raw_eval >= beta)
                    && (f_c_rfp_raw_half() == 0 || eval != static_eval || raw_eval >= beta + margin / 2)
                    // A small lead does not cut while something cheaper attacks
                    // a piece of ours: our count finds those cuts wrong most often.
                    && (f_c_rfp_hang() == 0 || eval - beta >= margin + 70 || Danger::new(pos).threatened == 0)
                    // Where only the king can move, a lead may end in zugzwang or stalemate.
                    && !(f_d_only_king() != 0 && only_king_moves(pos))
                {
                    return beta + (eval - beta) * rfp_keep() / 100;
                }
            }

            // A hash score from nearly this depth, far above beta.
            if let Some(e) = entry {
                if f_z_hash_far() == 0
                    && e.bound & BOUND_LOWER != 0
                    && e.depth >= depth - 4
                    && e.score >= beta + hash_far()
                    && e.score < MATE_IN_MAX
                    && beta.abs() < MATE_IN_MAX
                    && pos.halfmove < 90
                {
                    return beta + (e.score - beta) / 2;
                }
                // The same below alpha, only near the leaves: a node that failed
                // so clearly at nearly this depth will hardly recover.
                if f_c_hash_low() != 0
                    && !former_pv
                    && depth <= 8
                    && e.bound & BOUND_UPPER != 0
                    && e.depth >= depth - 2
                    && e.score <= alpha - hash_far()
                    && e.score > -MATE_IN_MAX
                    && alpha.abs() < MATE_IN_MAX
                    && pos.halfmove < 90
                {
                    return (alpha - (alpha - e.score) / 2).max(least);
                }
            }
        }
        // (What the table holds on this position, as deep, says no already.)
        if f_s_children() != 0
            && cut_node
            && !testing
            && depth >= 8
            && entry.is_none_or(|e| e.depth < depth - 1)
            && beta.abs() < MATE_IN_MAX
            && pos.halfmove < 90
            && let Some((mv, score)) = self.known_answer(pos, beta, depth, ply)
        {
            self.sh.tt.store(pos.table_key(), mv, score, raw_eval, depth, BOUND_LOWER, former_pv, ply);
            return score;
        }
        // What the opponent would do if we passed (`f_s_threat`).
        let mut threat = Move::NONE;
        let mut at = None;
        // The piece of ours that the reply to the null move took, as a bit.
        let mut named = 0u64;
        let mut null_failed = false;
        // The null move failed, and lost at least 50 (`f_h3_passed`).
        let mut stung = false;
        if !pv_node && !in_check && !testing {
            // One ply left, more than a pawn behind, and we attack no more
            // than pawns.
            let idle = || {
                let pieces = pos.colors[pos.stm ^ 1] & !(pos.pieces[PAWN] | pos.pieces[KING]);
                depth == 1 && eval + 130 < alpha && pos.attacks_by(pos.stm) & pieces == 0
            };
            // Razoring: so far behind that only tactics could help.
            let mut behind = razor_margin() * depth + razor_curve() * depth * depth;
            // Near the leaves less is asked of a side whose evaluation is
            // falling: quiet moves rarely turn that, and quiescence confirms.
            if f_c_razor_fall() != 0 && depth <= 3 && trend < 0 {
                behind = behind * 3 / 4;
            }
            if f_c_razor_shy() != 0 && depth <= 3 && trend < 0 {
                behind = behind * 4 / 3;
            }
            if f_x_doubt_wide() != 0 {
                behind += rfp_doubt() * doubt_margin / 64;
            }
            if (f_z_razor() == 0 && eval + behind < alpha || f_rqs_idle() != 0 && idle()) && alpha < MATE_IN_MAX {
                let score = self.qsearch(pos, alpha, alpha + 1, ply);
                if score <= alpha {
                    return score;
                }
            }

            if f_s_low() != 0
                && depth >= 6
                && !cut_node
                && !former_pv
                && eval <= alpha - 150
                && eval > -MATE_IN_MAX
                && alpha.abs() < MATE_IN_MAX
            {
                let bar = alpha - 150;
                let kept = (self.stack[s], self.stack[s + 1]);
                let score = self.search(pos, bar, bar + 1, depth / 2, ply, false);
                (self.stack[s], self.stack[s + 1]) = kept;
                if self.stopped {
                    return 0;
                }
                if score <= bar {
                    return if score <= -MATE_IN_MAX { score } else { (score + 150).max(least) };
                }
            }

            if f_s_passed() != 0
                && depth >= 4
                && !previous.mv.is_none()
                && pos.has_non_pawn_material(pos.stm)
                && ply >= self.nmp_min_ply
                && beta.abs() < MATE_IN_MAX
                && pos.halfmove < 90
            {
                let mut passed = *pos;
                passed.make_null();
                if let Some(e) = self.probe(&passed, ply + 1)
                    && e.bound & BOUND_UPPER != 0
                    && e.depth >= depth - 3
                    && -e.score >= beta
                    && -e.score < MATE_IN_MAX
                {
                    return beta + (-e.score - beta) / 2;
                }
            }

            // Null move: if passing still beats beta, the position is too good.
            let push = if f_o4_tide_proof() != 0 { self.counts.push(pos.stm, 24) } else { 0 };
            let nonull = self.px.nonull == ply;
            if nonull {
                self.px.nonull = crate::probe::NONE;
            }
            if depth >= 3
                && !nonull
                && cut_node
                && !test_hash
                && eval >= beta
                // A small lead is what one quiet threat costs, and the search
                // after the null move is too shallow to see that threat.
                && (f_l_null_thin() == 0 || depth < 7 || eval >= beta + 30)
                && (f_t3_null_raw() == 0 || depth < 9 || raw_eval >= beta)
                && static_eval + push
                    >= beta - nmp_margin_depth() * depth + nmp_margin_base() - nmp_trend() * f_x_terms() * (slope - RISE) / 128
                        + nmp_doubt() * f_x_terms() * (doubt - DOUBT) / 64
                && !previous.mv.is_none()
                && pos.has_non_pawn_material(pos.stm)
                && ply >= self.nmp_min_ply
                && beta > -MATE_IN_MAX
            {
                let mut asking = 0.0;
                if self.px.on && !self.px.child {
                    let p = self.px.rate(4, depth);
                    if self.px.chance(p) && self.px.split() {
                        asking = p;
                    }
                }
                let before = self.nodes;
                if asking > 0.0 {
                    self.node_limit = self.nodes + self.px.cap;
                    self.sh.stop.store(false, Relaxed);
                }
                let r = nmp_base() + depth * nmp_slope() + ((eval - beta + push) * PLY / nmp_eval_div()).min(3 * PLY) + nmp_men() * weak_terms() * men(pos) / 8;
                let left = depth - r / PLY;
                let mut next = *pos;
                next.make_null();
                self.sh.tt.prefetch(next.table_key());
                self.nnue.push_null(ply + 1);
                self.stack[s].mv = Move::NONE;
                self.stack[s].cont = CONT_NONE;
                self.stack[s].number = 0;
                if f_h3_lead_prey() | f_h3_lead_hung() != 0 {
                    self.stack[s].menaced = Danger::new(pos).threatened;
                }
                self.keys.push(pos.hash);
                let floor = std::mem::replace(&mut self.null_floor, self.keys.len());
                // A ply less for the pass; where that cuts only just, the
                // usual depth has to confirm it.
                let thrift = (f_p_null_twice() != 0 && left >= 3) as i32;
                let mut score = -self.search(&next, -beta, -beta + 1, left - thrift, ply + 1, false);
                if thrift != 0 && !self.stopped && (beta..beta + 50).contains(&score) {
                    score = -self.search(&next, -beta, -beta + 1, left, ply + 1, false);
                }
                self.null_floor = floor;
                self.keys.pop();
                if asking > 0.0 {
                    let nodes = self.nodes - before;
                    let ok = !self.stopped;
                    let kept = self.nmp_min_ply;
                    let all = |w: &mut Worker, off: bool| {
                        w.in_copy(|w| {
                            let _ = kept;
                            w.px.flat = crate::probe::NONE;
                            w.px.nonull = if off { ply } else { crate::probe::NONE };
                            w.search(pos, alpha, beta, depth, ply, cut_node)
                        })
                    };
                    let (off, on) = (all(self, true), all(self, false));
                    if let (true, Some(off), Some(on)) = (ok, off, on) {
                        let danger = Danger::new(pos);
                        let p = crate::truth::passed(pos);
                        let mut n = 0;
                        let line = format!("N {} {} {depth} {left} {} {} {} {nodes} {} {} {} {} {} {} {} {}\n", self.px.game, (asking * 1e9) as i64, (eval - beta).clamp(-9999, 9999), (static_eval - beta).clamp(-9999, 9999), (score - beta).clamp(-9999, 9999),
                            (off.0 - beta).clamp(-9999, 9999), off.1, (on.0 - beta).clamp(-9999, 9999), on.1, danger.threatened.count_ones(), hangs(pos, danger.by_any, danger.threatened) as i32, crate::truth::best_see(&p).0, crate::truth::best(&p, crate::truth::CHECKS, 64, -INF, INF, 8, &mut n));
                        self.px.write(&line);
                    }
                    self.px.end();
                }
                if self.stopped {
                    return 0;
                }
                if score >= beta {
                    if score >= MATE_IN_MAX {
                        score = beta;
                    }
                    // Beta is what was shown; by how much passing beats it
                    // comes from a far shallower search: hand up half.
                    if f_n_null_half() != 0 {
                        score = beta + (score - beta) / 2;
                    }
                    // The last piece: passing is allowed nowhere else, and here
                    // it may be the only move that loses nothing.
                    let lone = f_s_null_sure() != 0 && (pos.colors[pos.stm] & !(pos.pieces[PAWN] | pos.pieces[KING])).count_ones() == 1;
                    if depth < 14 && !lone || self.nmp_min_ply != 0 {
                        // As with ProbCut: true for the depth of the test, the
                        // pass counted as a move, not for the node's own.
                        let tested = (left + 1).max(0);
                        let tested = if f_rhash_null_deep() != 0 { (tested + depth) / 2 } else { tested };
                        if f_rhash_null() | f_rhash_null_deep() != 0 && score < MATE_IN_MAX && entry.is_none_or(|e| e.bound == BOUND_NONE || e.depth <= tested) {
                            self.sh.tt.store(pos.table_key(), Move::NONE, score, raw_eval, tested, BOUND_LOWER, former_pv, ply);
                        }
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
                if f_p_null_names() != 0
                    && let Some(e) = self.probe(&next, ply + 1)
                    && e.bound & BOUND_LOWER != 0
                    && e.mv.is_capture()
                {
                    named = bit(e.mv.to()) & pos.colors[pos.stm];
                }
                null_failed = true;
                // (Not without end down a line, as with the hash move alone.)
                if f_s_mated() != 0 && score <= -MATE_IN_MAX && (ply as i32) < self.root_depth * 2 {
                    depth += 1;
                }
                // Passing cost more than a pawn: the reply is a threat.
                if f_s_threat() != 0 && static_eval - score >= 100 {
                    threat = self.probe(&next, ply + 1).map_or(Move::NONE, |e| e.mv);
                }
                stung = static_eval - score >= 50;
            }

            // ProbCut: a capture that beats beta by a margin at reduced depth
            // almost always beats beta at full depth.
            // (`f_p_prob_sure`: by a smaller margin, at a ply more.)
            let sure = f_p_prob_sure();
            let bar = beta + (probcut_margin() - 50 * sure - probcut_better() * improving as i32 + probcut_doubt() * weak_terms() * (doubt - DOUBT) / 64).max(20);
            // Also where no cut was expected but the evaluation already reaches
            // beta: no null move is tried there, and a capture may prove it.
            let hopeful = f_c_prob_all() != 0 && (6..=12).contains(&depth) && static_eval >= beta;
            if depth >= probcut_depth()
                && (cut_node || hopeful)
                && beta.abs() < MATE_IN_MAX
                && !entry.is_some_and(|e| e.bound != BOUND_NONE && e.score < bar)
                && (tt_move.is_none() || tt_move.is_noisy() || hinted)
            {
                let tt_noisy = if tt_move.is_noisy() { tt_move } else { Move::NONE };
                let mut picker = Picker::new(tt_noisy, Move::NONE, true);
                let here = &*at.insert(self.lookup(pos, ply));
                if f_h3_lead_prey() | f_h3_lead_hung() != 0 {
                    self.stack[s].menaced = here.danger.threatened;
                }
                self.keys.push(pos.hash);
                while let Some(mv) = picker.next(pos, self, Some(here)) {
                    // Taking back restores what the window was set for: half the
                    // margin is proof enough.
                    let retakes = f_x3_prob_retake() != 0 && previous.mv.is_noisy() && previous.mv.to() == mv.to();
                    let bar = if retakes { (bar + beta) / 2 } else { bar };
                    if !pos.is_legal(mv) || !pos.see_ge(mv, bar - static_eval) {
                        continue;
                    }
                    let at_start = self.nodes;
                    let next = self.play(pos, mv, ply);
                    self.stack[s].number = 0;
                    let mut score = -self.qsearch(&next, -bar, -bar + 1, ply + 1);
                    let d = (depth - 4 + sure).max(0);
                    let quick = score;
                    if score >= bar && d > 0 {
                        score = -self.search(&next, -bar, -bar + 1, d, ply + 1, false);
                    }
                    if self.px.on && !self.px.child && !self.stopped {
                        let p = self.px.rate(9, depth);
                        if self.px.chance(p) {
                            let line = format!("P {} {} {depth} {} {} {} {} {}\n", self.px.game, (p * 1e9) as i64, bar - static_eval, quick - bar, score - bar, self.nodes - at_start, crate::truth::told(&crate::truth::facts(pos, mv)));
                            self.px.write(&line);
                        }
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

        // So good that even the null move was not needed, or was not good
        // enough by a little: with nothing hanging a ply less will show it.
        let flat = self.px.flat == ply;
        if flat {
            self.px.flat = crate::probe::NONE;
        }
        if self.px.on && !self.px.child && !pv_node && !former_pv && !in_check && !testing && depth >= 4 && static_eval >= beta - 40 {
            let p = self.px.rate(5, depth) * if static_eval >= beta { 1.0 } else { 0.5 };
            if self.px.chance(p) && self.px.split() {
                let danger = Danger::new(pos);
                let mut out = String::new();
                self.node_limit = self.nodes + self.px.cap;
                self.sh.stop.store(false, Relaxed);
                let extra = 2;
                for x in [depth - 1, depth, depth + extra] {
                    self.px.flat = ply;
                    let before = self.nodes;
                    let v = self.search(pos, alpha, beta, x, ply, cut_node);
                    out += &if self.stopped { " -99999 0".to_string() } else { format!(" {} {}", (v - beta).clamp(-9999, 9999), self.nodes - before) };
                }
                let ps = crate::truth::passed(pos);
                let (mut n, mut n2) = (0, 0);
                let line = format!("H {} {} {depth}{out} {} {} {} {} {} {} {} {}\n", self.px.game, (p * 1e9) as i64, cut_node as i32, (static_eval - beta).clamp(-9999, 9999), (eval - beta).clamp(-9999, 9999), danger.threatened.count_ones(), hangs(pos, danger.by_any, danger.threatened) as i32,
                    crate::truth::best_see(&ps).0, crate::truth::best(&ps, crate::truth::CHECKS, 64, -INF, INF, 8, &mut n), crate::truth::best(pos, crate::truth::CHECKS, 64, -INF, INF, 8, &mut n2));
                self.px.write(&line);
                self.px.end();
            }
        }
        if f_s_high_calm() != 0
            && !flat
            && !pv_node
            && !former_pv
            && !in_check
            && !testing
            && depth >= 5
            && static_eval >= beta
            && Danger::new(pos).threatened == 0
        {
            depth -= 1;
        }

        // One move ahead: a position we can go to that is known, deep enough, to
        // be bad for the opponent is a refutation. The hash entry of this node
        // does not know it if that position was reached by another way. An old,
        // common idea (enhanced transposition cutoffs), as `f_s_children`.
        if f_s_ahead() != 0
            && f_s_children() == 0
            && !pv_node
            && !testing
            && cut_node
            && (in_check || eval >= beta - 60)
            && depth >= 8
            && pos.halfmove < 90
            && beta.abs() < MATE_IN_MAX
            && let Some((mv, score)) = self.known_answer(pos, beta, depth, ply)
        {
            self.sh.tt.store(pos.table_key(), mv, score, raw_eval, depth, BOUND_LOWER, former_pv, ply);
            return score;
        }

        let unnamed = tt_move.is_none();
        // No hash move, but the position a move leads to may be known.
        let tt_move = if f_rhash_ask() != 0 && depth >= 4 && cut_node && tt_move.is_none() && !testing {
            self.known_refutation(pos, beta, ply)
        } else {
            tt_move
        };
        let asked = unnamed && !tt_move.is_none();

        // The move of a node that failed low is a hint, not a proof: the node
        // counts as one without a hash move (`f_p_closest`).
        let hint = f_p_closest() | f_p_closest_hint() != 0 && !pv_node && !asked && entry.is_some_and(|e| e.bound == BOUND_UPPER);
        // (A move that is only passed over leaves the depth as it was.)
        let blind = tt_move.is_none() && !stale || hint;
        // No hash move at a node expected to matter: search shallower first.
        let blind_ply = f_blind_ply() != 0 && f_z_blind_ply() | f_z_blind_both() == 0;
        if depth >= 4 && blind && (pv_node || cut_node && blind_ply) && !testing {
            // Without a move, but not unknown: all of them failed here.
            let known = pv_node && f_v_confirm() != 0 && entry.is_some_and(|e| e.bound == BOUND_UPPER && e.depth >= depth - 1);
            depth -= !known as i32;
        }
        // A variation node whose exact score is known from this depth already
        // is searched for its line alone: a ply less, and the time goes to
        // what is not known.
        if f_n_known_pv() != 0
            && pv_node
            && !root
            && !testing
            && depth >= 4
            && entry.is_some_and(|e| e.bound == BOUND_EXACT && e.depth >= depth)
        {
            depth -= 1;
        }

        // ----- The hash move against the others -----
        let mut extension = 0;
        let mut gap = 0;
        // What the others reached where the hash move stood alone.
        let mut others = -INF;
        if test_hash {
            let e = entry.unwrap();
            let (short, score) = self.singular(pos, &e, beta, depth, ply, cut_node, pv_node);
            if self.stopped {
                return 0;
            }
            if short > 0 {
                // Alone: extend, more the further the others fell short.
                gap = short;
                others = score;
                let slack = if pv_node { se_pv() } else { 0 } - se_doubt() * doubt_margin / 64;
                let ramp = |at: i32| ((short - slack) * PLY / (at + 1)).clamp(0, PLY);
                extension = PLY;
                if self.stack[s].extended < se_most() {
                    extension += ramp(se_second()) + ramp(se_third());
                }
            } else if score >= beta + if f_o4_tide_proof() != 0 { self.counts.push(pos.stm, -12).max(0) } else { 0 }
                && score.abs() < MATE_IN_MAX
                && !pv_node
            {
                // Even without the hash move something beats beta.
                if f_l_multi_soft() == 0 || depth < 10 {
                    return beta + (score - beta) * se_multi() / 100;
                }
                // The proof has half the depth of the node: too little where so
                // much hangs on it. A search a quarter shallower decides.
                depth -= depth / 4;
            } else if e.score >= beta {
                extension = -se_neg_beta();
            } else if cut_node {
                extension = -se_neg_cut();
            } else if e.score <= alpha {
                extension = -se_neg_alpha();
            }
            if extension < 0 {
                // How far the best of the others came above the bar.
                extension = (extension - se_over() * f_x_terms() * ((-short).min(128) - OVER) / 64).min(0);
            }
        }

        // ----- The facts of the node, as effort spared to each of its moves -----
        let mut node = 0;
        node += eff_cut() * cut_node as i32;
        // While the hash move is tested it is hidden, but the node has one.
        let tested = if f_r2_singular_hash() != 0 { excluded } else { Move::NONE };
        node += eff_cut_blind() * (cut_node && blind && tested.is_none() && f_z_cut_blind() | f_z_blind_both() == 0) as i32;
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
        node -= eff_trend() * (1 - f_z_trend()) * trend.clamp(-256, 256) / 128;
        // (Whatever else has made more or less of the doubt, along the window
        // nothing of it is left.)
        let across = if static_eval > alpha { -said } else { said };
        let doubt_depth = if f_v3_across() == 0 || in_check {
            doubt_depth
        } else if across < 0 {
            0
        } else {
            doubt_depth + across.min(64)
        };
        node -= eff_doubt() * doubt_depth / 32;
        if !in_check && alpha.abs() < MATE_IN_MAX {
            node += eff_behind() * (alpha - static_eval).clamp(-256, 512 * (1 - f_c_behind_even())) / 256;
        }
        if root && !partial && f_rroot_calm() != 0 {
            node += 90 * (self.calm.min(8) - 3);
        }
        node += eff_gap() * gap.min(384) / 128 - eff_alone() * (gap > 0) as i32;
        node -= eff_swing() * f_x_terms() * swing.clamp(-256, 256) / 128;
        node += eff_men() * weak_terms() * men(pos) / 8;
        node += eff_ply() * f_x_terms() * ((ply as i32).min(32) - PLIES) / 8;
        node += eff_place() * f_x_terms() * place(previous.number) / 8;

        // Switches: facts of the node that count for the first look at late
        // moves only, not for leaving moves out.
        let mut late = 0;
        // Nearly the same search found nothing here before, so it is unlikely
        // that a late move is what it missed.
        if f_r_known_low() != 0 && entry.is_some_and(|e| e.bound & BOUND_UPPER != 0 && e.depth >= depth - 2 && e.score <= alpha) {
            late += PLY / 2;
        }
        // With at most four pieces beside pawns and kings plans are long and
        // the tree is narrow: depth is worth more and costs less.
        if f_r_few_men() != 0 && (pos.occ() & !(pos.pieces[PAWN] | pos.pieces[KING])).count_ones() <= 4 {
            late -= PLY / 2;
        }
        // The table promised a move that beats alpha. If the search gets past
        // it, the promise was broken and one of the others has to stand in.
        // (Nodes once on a principal variation have a weight for this.)
        let promised = f_r_fell() | f_r_fell_move() != 0
            && !former_pv
            && entry.is_some_and(|e| e.bound & BOUND_LOWER != 0 && e.score > alpha && (f_r_fell_move() == 0 || !e.mv.is_none()));
        // First looks that beat alpha here and were taken back by the second.
        let mut alarms = 0;
        // The piece of ours whose capture refuted an earlier move, as a bit.
        let mut struck = named;
        // The evaluation stands so near alpha that a few centipawns decide:
        // there a good quiet is not told from the others by a shallow look.
        if f_l_close() != 0 && depth >= 8 && !in_check && (static_eval - alpha).abs() <= 20 {
            late -= PLY / 2;
        }
        // The first plies: here an oversight is played on the board. (The late
        // replies to the best root move have `f_l_refute` below.)
        if f_l_near_root() != 0 && !pv_node && (1..=2).contains(&ply) {
            late -= PLY / 2;
        }
        // Moves that stood late in their lists on the way here, ours and theirs.
        if f_s_path() != 0 {
            let lates = |back: usize| (0..5).filter(|i| s >= back + 2 * i && self.stack[s - back - 2 * i].number > 3).count();
            late += PLY / 8 * (lates(2) >= 2) as i32 - PLY / 4 * (lates(1) >= 2) as i32;
        }
        // What the last move changed (`Answers`).
        let mut answers = None;
        // Passed pawns in a race (`f_s_race`).
        let mut runners = 0u64;
        if f_s_race() != 0 && (pos.occ() & !(pos.pieces[PAWN] | pos.pieces[KING])).count_ones() <= 4 && passed_pawns(pos, pos.stm ^ 1) != 0 {
            runners = passed_pawns(pos, pos.stm);
        }

        let at = at.unwrap_or_else(|| self.lookup(pos, ply));
        self.stack[s].threats = at.danger.by_any;
        if f_h3_lead_prey() | f_h3_lead_hung() != 0 {
            self.stack[s].menaced = at.danger.threatened;
        }
        self.stack[s].pawns = at.pawns;
        // A quiet hash move that stood alone has just beaten all others by a
        // margin, which no cutoff shows: the lesson of the test's depth, in the
        // share a cutoff from the hash table gives.
        if f_n_alone_earns() != 0 && gap > 0 && !tt_move.is_noisy() {
            let bonus = lesson(depth / 2, hist_mult(), hist_sub(), hist_max()) * hist_hash() / 100;
            self.learn_quiet(pos, tt_move, &at, bonus);
        }
        // Ahead, with five moves a side and no progress: captures and pawn
        // moves, which start the count anew, are looked at a ply deeper
        // before the lead fades into a draw.
        let stuck = f_n_progress() != 0 && !in_check && pos.halfmove >= 10 && static_eval > 0;
        let killer = if f_killer() != 0 && f_z_killer() == 0 && f_z_killer_taught() == 0 { self.stack[s].killer } else { Move::NONE };
        // In the test of the hash move, what beat the bar last time comes first.
        let hoped = if f_m3_rival() != 0 && !excluded.is_none() { self.rival(pos, excluded) } else { tt_move };
        let node_start = self.nodes;
        let mut picker = Picker::new(hoped, killer, false);
        picker.hints.taken = named;
        picker.hints.deep = depth >= 3;
        if f_o_unplayed() != 0 && self.stack[s - 2].wanted != self.stack[s - 2].mv {
            picker.hints.wanted = self.stack[s - 2].wanted;
        }
        if f_o_peek() != 0 && depth >= 8 {
            (picker.hints.peek, picker.hints.alpha) = (depth / 2, alpha);
        }
        if f_t_retake() != 0 && previous.mv.is_noisy() {
            picker.retake = Some(previous.mv.to());
        }
        if root && f_rroot_displaced() | f_rroot_displaced_true() != 0 {
            picker.second = self.displaced;
        }
        if f_r3_rival() != 0 && root && !self.runner_up.is_none() {
            picker.second = self.runner_up;
        }
        if f_r3_leader_fell() != 0 && root {
            self.leader_fell = false;
        }
        // The hash move's rival in its last test comes right after it.
        if f_m3_rival() != 0 && !root && !testing && depth >= se_depth() && !tt_move.is_none() {
            let rival = self.rival(pos, tt_move);
            if pos.is_pseudo_legal(rival) {
                picker.second = rival;
            }
        }
        // How many quiets may go back in line for the evaluation after them. None where
        // the node itself stands below alpha: there all would, at the price of an
        // evaluation each.
        let judged = f_m3_audition() != 0 && depth >= 5 || f_m3_audition_low() != 0 && (3..5).contains(&depth);
        let mut hear = 6 * (judged && !root && !in_check && static_eval >= alpha && alpha.abs() < MATE_IN_MAX) as i32;
        // The reply that refuted the first move, and its row in `remedies`.
        let mut answer = Move::NONE;
        let mut remedy = 0;
        let mut best_score = -INF;
        let mut best_move = Move::NONE;
        let mut seen = 0usize;
        let mut tried = 0usize;
        let mut raised = 0;
        // The most a quiet among the first `eff_last` moves was spared for
        // what is known of itself: later ones are spared no more than that.
        let mut most_own = i32::MIN;
        // The move that came closest to alpha, and the quiets (one bit each)
        // that passed their first look and failed the second.
        let mut closest = (alpha - 30, Move::NONE);
        let mut near_misses = 0u64;
        // The best evaluation after a late move so far (`f_d3_beside_best`).
        let mut best_after = -INF;
        // A move was refuted by the third reply or a later one (`f_d3_hard_won`).
        let mut hard_won = false;
        // The moves that were the hardest to refute here, by the last search of
        // this node on the principal variation and by this one (`f_d3_rivals`).
        let mut rivals = (f_d3_rivals() != 0 && pv_node && depth >= 4 && !testing).then(|| Rivals::new(pos.hash));
        let last_time = rivals.as_ref().map(|r| self.rivals[r.key as usize % RIVALS]).filter(|r| r.key == pos.hash);
        let mut quiets = [Move::NONE; 64];
        let mut noisies = [Move::NONE; 32];
        // Nodes each of the `quiets` took, and the move that cut (`f_o_costly`).
        let mut costs = [0u64; 64];
        let mut cut_cost = 0;
        // The same of the best move so far (`f_r2_overtaken`).
        let mut best_cost = 0;
        // The depth at which each of the `quiets` was looked at last
        // (`f_m3_fair_blame`), and how far above beta the evaluation after the
        // move that cut lies (`f_m3_unsaid`).
        let mut looks = [0i32; 64];
        let mut foretold = 0;
        let (mut n_quiets, mut n_noisies) = (0, 0);
        // Nodes each of the `noisies` took (`f_a3_costly_capture`).
        let mut noisy_costs = [0u64; 32];
        // Late quiets in a row after which the evaluation lay far below alpha
        // (`f_a3_sunk_rest`).
        let mut sunk = 0;
        let tt_noisy = tt_move.is_noisy() && !hinted || tested.is_noisy();
        let alpha_before = alpha;
        // Moves were left out here.
        let mut left_out = false;
        // The depth a cut here can vouch for.
        let mut vouched = depth;
        // Quiets after this many moves are left out.
        let few = (lmp_base() + depth * depth) * lmp_mul() / 100;
        let few = if former_pv { few * lmp_mark() / 100 } else { few };
        // In check the trend is unknown, not bad: evasions keep the full count.
        let few = if improving || f_c_count_check() != 0 && in_check { few } else { few * lmp_worse() / 100 };
        // Passing was not good enough, so the opponent threatens something:
        // half as many quiets again, as the answer may stand further back.
        let few = if f_c_null_failed() != 0 && null_failed { few * 3 / 2 } else { few };
        // A quarter fewer; those the histories praise are tried all the same.
        let few = if f_p_count_good() | f_p_count_each() != 0 { few * 3 / 4 } else { few };
        let few = if f_a3_count_side() == 0 || pv_node {
            few
        } else if cut_node {
            few * 4 / 3
        } else {
            few * 2 / 3
        };
        let few = few * (128 + lmp_trend() * f_x_terms() * slope / 128) / 128;
        let vain = f_l3_vain_quiets() != 0
            && depth <= 3
            && !cut_node
            && !pv_node
            && !in_check
            && previous.number == 1
            && alpha - static_eval >= 40;
        let few = if vain { (few / 2).max(1) } else { few };
        let few = if f_o4_band_count() | f_o4_noise_count() != 0 {
            let room = if f_o4_band_count() != 0 { self.counts.room[pos.stm] } else { UNIT };
            let unit = if f_o4_noise_count() != 0 { self.counts.unit } else { UNIT };
            ((few * room + unit / 2) / unit).max(1)
        } else {
            few
        };
        // What an exchange may lose, by how far the evaluation is below alpha.
        let behind = if in_check { 0 } else { (alpha - static_eval).clamp(-256, 256) };
        let risk = 128 + see_behind() * weak_terms() * behind / 256;
        let prunable = !root && pos.has_non_pawn_material(pos.stm);
        // What a quiet may hope for beside that, by whether the table knows the node.
        let acquainted = if !pv_node && entry.is_some_and(|e| e.bound != BOUND_NONE && e.depth > 0) {
            -60 * f_t3_hope_known()
        } else {
            0
        };
        // A move that a rule leaves out is searched all the same if what is
        // known of it says so (`called_back`): the rule that ended the quiets,
        // how many of those after it were asked, and how many in a row in vain.
        let calls = f_y_called() != 0 && !testing;
        // The rules `f_c3_*`: counted out of check, from depth 3 to 10, and but for one
        // at null windows. First what is known of the node, then which quiets are asked.
        let counted = !pv_node && !testing && !in_check && (3..=10).contains(&depth);
        let near_alpha = static_eval > alpha || cut_node && static_eval > alpha - 40;
        let mut node_glances = Glances { kinds: 0, given: 0 };
        if glancing() {
            if f_c3_glance() != 0 && counted && near_alpha && depth <= 6 {
                node_glances.kinds |= WITH_SIGN;
            }
            if f_c3_glance_first() != 0 && counted && cut_node && depth <= 5 && static_eval >= alpha + 20 {
                node_glances.kinds |= FIRST_FIVE;
            }
            if f_c3_glance_main() != 0 && pv_node && !root && !testing && !in_check && (3..=8).contains(&depth) && static_eval > alpha - 30 {
                node_glances.kinds |= ALL;
            }
        }
        let glances = glancing() && node_glances.kinds != 0;
        let asks = calls || glances;
        let far_behind = f_c3_vain() != 0 && counted && depth >= 4 && !cut_node && static_eval <= alpha - 75;
        let sinks = f_c3_sunk() | f_c3_sunk_early() | f_c3_sunk_capture() | f_c3_idle() != 0 && counted;
        let mut stakes = None;
        // Our men that the replies to the moves searched here took.
        let mut lost = 0u64;
        // Of the quiets asked so far: after how many the evaluation sank to 75 or more
        // below alpha, and how far below it lay after the best of them.
        let (mut sank, mut least_fall) = (0, INF);
        let (mut ended, mut asked, mut in_vain) = (0, 0, 0);
        let room = few;

        self.keys.push(pos.hash);
        // Pieces that hang here, built when the first quiet move asks.
        let mut menace: Option<Menace> = None;
        let ask_deed = |menace: &mut Option<Menace>, mv: Move| {
            let danger = &at.danger;
            let menace = menace.get_or_insert_with(|| Menace::new(pos, danger.by_any, danger.threatened));
            let (pt, to) = (type_of(pos.piece_on(mv.from())), mv.to());
            menace.deed(pos, pt, mv, danger.by_any, danger.cheaper[pt] >> to & 1 != 0, danger.attacks_dearer(pt, to), danger.gives_check(pt, to))
        };
        // Quiets so far that left a piece hanging, and those among the `quiets`.
        let mut left_hanging = 0;
        let mut excused = 0u64;
        // The reply that refuted the last move, and how often running before.
        let (mut reply, mut served) = (Move::NONE, 0);
        let mut redo = Move::NONE;
        let mut in_line = 0;
        macro_rules! left_here {
            ($rule:expr, $ends:expr, $mv:expr) => {
                if self.px.on && !self.px.child && !root {
                    let p = (self.px.rate(1, depth) * if $rule as usize == LOSES { 4.0 } else if $rule as usize == LOSING_CAPTURE { 6.0 } else { 0.1 }).min(1.0);
                    if self.px.chance(p) && self.px.split() {
                        self.px.open = ply;
                        self.px.rule = $rule as i32;
                        self.px.ends = $ends;
                        self.px.tail = 0;
                        self.px.p = p;
                        seen -= 1;
                        redo = $mv;
                        continue;
                    }
                }
            };
        }
        while let Some(mut mv) = if redo.is_none() { picker.next(pos, self, Some(&at)) } else { Some(std::mem::replace(&mut redo, Move::NONE)) } {
            let open = self.px.open == ply;
            while hear > 0
                && picker.stage == ST_QUIET
                && picker.cur < picker.end
                && !mv.is_noisy()
                && mv != excluded
                && self.put_off(pos, &mut picker, mv, alpha, ply)
            {
                hear -= 1;
                mv = picker.next(pos, self, Some(&at)).unwrap_or(mv);
            }
            if mv == excluded || !pos.is_legal(mv) || partial && self.barred.contains(&mv) {
                continue;
            }
            seen += 1;
            let quiet = !mv.is_noisy();
            if open && self.px.tail > 0 {
                // The quiets behind one that ended them.
                if !quiet {
                    self.px.end();
                }
                in_line += 1;
                if !self.px.chance(0.3) {
                    self.px.tail += 1;
                    continue;
                }
            }
            if !quiet {
                seen -= std::mem::take(&mut asked);
            }
            let prunable = prunable && !(pv_node && seen <= 3 && f_v_rival() != 0) && !open;
            // Captures searched before do not use up the count of the quiets:
            // they say nothing about how good the quiets are.
            // (`f_a3_count_captures`: they do. After two of them a late quiet beats
            // alpha 0.6 times as often as others looked at as deep, after three 0.4.)
            // (`f_h3_count`: quiets that left a piece hanging do not.)
            let count = seen as i32
                - f_c_count_quiets() * (1 - f_a3_count_captures()) * n_noisies as i32
                - f_h3_count() * left_hanging;
            // Further back there may be others that the histories praise.
            let more = f_p_count_each() != 0 && count < 2 * few;
            let praised = f_p_count_good() | f_p_count_each() != 0
                && quiet
                && (few + 1..=2 * few).contains(&count)
                && self.quiet_history(pos, mv, &at) > self.lift();
            // How far the best so far fell short of what the evaluation promises.
            let unseen = if f_promise() == 0 || best_score <= -MATE_IN_MAX {
                0
            } else if !in_check {
                (static_eval - best_score).max(0)
            } else if previous.static_eval != NO_SCORE {
                (-previous.static_eval - best_score).max(0)
            } else {
                0
            };
            let few = few + (few * unseen / 25).min(few * 8);
            // A late quiet that attacks a dearer piece still gets its look where a
            // cut is expected; so the list has to be gone through (`f_l3_late_threat`).
            let threats = f_l3_late_threat() != 0 && quiet && cut_node && depth <= 2;
            let praised = praised || threats && at.danger.attacks_dearer(type_of(pos.piece_on(mv.from())), mv.to());
            let more = more || threats;
            let mut rule = 0;
            // To be asked of the network before it is searched (`f_a3_ask_network`).
            let mut ask = false;
            // Behind a hopeless quiet the checks are judged like any other: that
            // rule lets them pass. (The count of quiets ends them all.)
            let checks_left = f_r2_futile_checks() != 0 && ended == HOPELESS;
            let barred = ended != 0 && !(checks_left && at.danger.gives_check(type_of(pos.piece_on(mv.from())), mv.to()));
            // Past the count, quiets that answer a threat or make one are
            // searched all the same.
            let mut known_deed = NO_DEED;
            let within = f_h3_in() != 0
                && quiet
                && !in_check
                && ended == 0
                && prunable
                && best_score > -MATE_IN_MAX
                && (few + 1..=3 * few).contains(&count);
            if within {
                known_deed = ask_deed(&mut menace, mv);
            }
            let praised = praised || within && known_deed & (ANSWERS | STRIKES) != 0;
            let more = more || within;
            if quiet && (barred || count > few && !praised) && prunable && best_score > -MATE_IN_MAX {
                if !asks || !glances && in_vain >= CALL_TRIES {
                    left_here!(LATE, true, mv);
                    left_out = true;
                    picker.skip_quiets = if checks_left { count > few && !more } else { ended != 0 || !more };
                    asked += (checks_left || threats || within) as usize;
                    continue;
                }
                if ended != 0 || threats || within {
                    asked += 1;
                } else if !more {
                    ended = LATE;
                }
                rule = if ended != 0 { ended } else { LATE };
            }
            // The exchange alone says that a piece is won, and the evaluation is not
            // far off: no reply is worth a look (`f_l3_won_piece`).
            if f_l3_won_piece() != 0
                && !quiet
                && depth <= 2
                && !root
                && !pv_node
                && !testing
                && !in_check
                && !narrow
                && cut_node
                && static_eval >= beta - 40
                && beta.abs() < MATE_IN_MAX
                && pos.see_ge(mv, 280)
                && !pos.threatens_more_than(59)
            {
                self.keys.pop();
                return beta;
            }
            let pt = type_of(pos.piece_on(mv.from()));
            // Four late quiets in a row left the evaluation 128 below alpha. By our
            // counts the next one then beats alpha in 1 to 3 of 1,000 cases.
            if sunk >= 4
                && quiet
                && prunable
                && best_score > -MATE_IN_MAX
                && !at.danger.gives_check(pt, mv.to())
                && !at.danger.attacks_dearer(pt, mv.to())
                && at.danger.stake(pt, mv.from(), mv.to()) <= 0
            {
                left_out = true;
                // (One that another rule ended is counted already.)
                asked += (rule == 0) as usize;
                continue;
            }
            // Far behind where no cut is expected a fourth quiet turns nothing, nor does
            // one after three that sank.
            let sinking = f_c3_foretold() != 0 && counted && depth <= 8 && !cut_node && sank >= 3 && least_fall > 50;
            if (far_behind && seen >= 4 || sinking)
                && quiet
                && rule == 0
                && prunable
                && best_score > -MATE_IN_MAX
                && !at.danger.gives_check(pt, mv.to())
                && !at.danger.attacks_dearer(pt, mv.to())
            {
                left_out = true;
                asked += 1;
                continue;
            }

            // ----- The facts of the move -----
            let mut own = spare(quiet, depth, seen);
            let hist;
            if quiet {
                // The two switches lift all histories by about so much (counted).
                let said = if f_s_shrink() != 0 { self.agreed_history(pos, mv, &at) } else { self.quiet_history(pos, mv, &at) };
                hist = said - self.lift();
                if f_m3_level() != 0 {
                    self.said_level += ((said << 12) - self.said_level) >> 13;
                }
                own -= 75 * f_x_deep() * (depth - 8).max(0);
                own -= hist * PLY / eff_hist_quiet();
                own -= at.danger.stake(pt, mv.from(), mv.to()) * eff_danger() / 64;
                own -= eff_attack() * at.danger.attacks_dearer(pt, mv.to()) as i32;
                own += eff_tt_noisy() * tt_noisy as i32;
                own -= eff_killer() * (mv == killer) as i32;
                if pt == PAWN {
                    if f_d_free_road() != 0 && free_road(pos, pos.stm, mv.to(), at.danger.by_any) {
                        own -= PLY;
                    }
                } else if f_d_idle_line() != 0 && ply >= 8 && pos.halfmove as usize >= ply {
                    own += PLY / 2;
                }
                if planning() && self.plan[pos.stm][mv.from()] >> mv.to() & 1 != 0 {
                    own -= if f_g_plan_full() != 0 { PLY } else { PLY / 2 };
                }
            } else {
                let said = hist_entry(&self.hist.capt, capt_index(pos, at.danger.by_any, mv));
                // What the exchange wins is on the board: a bad history of such
                // captures elsewhere does not speak against it.
                hist = if f_x3_won_history() != 0 && said < 0 && !in_check && pos.see_ge(mv, 1) { 0 } else { said };
                own -= hist * PLY / eff_hist_noisy();
                own -= eff_recapture() * (previous.mv.is_noisy() && previous.mv.to() == mv.to()) as i32;
                // A capture that loses material, tried after all quiets, seldom
                // turns out well and needs less depth to show it.
                own += 700 * (f_t_losing() != 0 && picker.stage == ST_BAD_NOISY) as i32;
                if f_s_trade() != 0 && !in_check && pt != PAWN && static_eval >= 150 {
                    let taken = victim(pos, mv);
                    if taken != PAWN && (SEE_VALUE[taken] - SEE_VALUE[pt]).abs() <= 50 {
                        own -= PLY / 2;
                    }
                }
            }

            if stuck && (!quiet || pt == PAWN) {
                own -= PLY;
            }
            if runners >> mv.from() & 1 != 0 {
                own -= PLY;
            }

            let mut own_look = if !quiet {
                own
            } else if seen as i32 <= eff_last() || f_z_last() != 0 {
                most_own = most_own.max(own);
                own
            } else {
                own.min(most_own.max(0))
            };

            // ----- Is it worth a search at all? -----
            if prunable && best_score > -MATE_IN_MAX && rule == 0 {
                // The depth the move would get, in 1/1024 ply.
                let reach = (depth * PLY - own - 300 * (quiet as i32 * f_x_prune()) - (node * prune_node() + mark * prune_mark()) / 1024).max(0);
                let checks = at.danger.gives_check(pt, mv.to());
                let near = reach <= prune_depth() * PLY;
                let push = if f_o4_tide_hope() != 0 { self.counts.push(pos.stm, 24) } else { 0 };
                if quiet {
                    if !in_check && !checks && near && alpha < MATE_IN_MAX {
                        let hope = static_eval
                            + push + acquainted + fut_base() + fut_mult() * reach / PLY
                            + fut_doubt() * doubt_margin / 64 + 96 * f_v3_hope() * said / 64
                            + fut_trend() * f_x_terms() * slope / 128
                            + fut_men() * f_x_terms() * men(pos) / 8;
                        if hope <= alpha {
                            // The moves still to come have less history,
                            // unless this one was put before them for
                            // another reason.
                            let lifted = nudging() && picker.was_lifted(mv)
                                || f_x_fut_attack() != 0 && at.danger.attacks_dearer(pt, mv.to());
                            let last = mv != killer && !lifted && at.danger.stake(pt, mv.from(), mv.to()) <= 0;
                            if !asks {
                                left_here!(HOPELESS, last, mv);
                                left_out = true;
                                if last && f_r2_futile_checks() != 0 {
                                    ended = HOPELESS;
                                } else {
                                    picker.skip_quiets = last;
                                }
                                continue;
                            }
                            rule = HOPELESS;
                            if last {
                                ended = HOPELESS;
                            }
                        }
                    }
                    let poor = -hist_prune() * (reach / 64) / (PLY / 64) - hist_spare() - 200 * unseen - 125 * push;
                    // Near the leaves three quarters of that are enough where
                    // the tables agree: a bad sum is surer without one voice for it.
                    let agreed = f_c_hist_agree() != 0
                        && depth <= 6
                        && hist < poor * 3 / 4
                        && self.history_agrees(pos, mv, &at);
                    // At depth 3 with the evaluation at hand, bad quiets are worth their nodes.
                    let lenient = f_c3_bad_history() != 0 && counted && depth == 3 && near_alpha;
                    if rule == 0 && near && (hist < poor || agreed) && !lenient {
                        // Far from the leaves a bad history alone leaves out
                        // nothing: it asks for a look a ply shallower.
                        if f_a3_ask_network() != 0 && depth <= 3 && !in_check && alpha.abs() < MATE_IN_MAX {
                            ask = true;
                        } else if f_l_hist_keep() == 0 || depth < 6 {
                            rule = BAD_HISTORY;
                        } else {
                            own_look += PLY;
                        }
                    }
                    // Likely to be searched: ask for its hash entry.
                    self.sh.tt.prefetch(pos.table_key_after(mv));
                    let mut loss = see_quiet() * (reach / 32) * (reach / 32) / 1024 * risk / 128;
                    // A piece that something cheaper attacks is half lost where it
                    // stands: about what it would lose by staying may go with it.
                    if f_c_see_lost() != 0 && at.danger.threatened >> mv.from() & 1 != 0 {
                        loss += 200;
                    }
                    // What a quiet gives away needs a point: a check, or an
                    // attack on something dearer.
                    if f_p_offer() != 0 {
                        let point = checks || at.danger.attacks_dearer(pt, mv.to());
                        loss = if point { loss * 2 } else { loss * 3 / 4 };
                    }
                    if rule == 0 && near && !pos.see_ge(mv, -loss) {
                        rule = LOSES;
                    }
                    // It leaves a piece hanging for nothing: near the leaves such
                    // a move is searched in vain.
                    if f_h3_out() != 0 && rule == 0 && !in_check && reach <= 4 * PLY {
                        known_deed = if known_deed == NO_DEED { ask_deed(&mut menace, mv) } else { known_deed };
                        if known_deed & LEAVES != 0 {
                            left_hanging += 1;
                            rule = LOSES;
                        }
                    }
                } else {
                    // A capture that cannot come near alpha even if it wins the piece.
                    let ending = f_t_last_piece() != 0 && pos.takes_last_piece(mv);
                    let near = near && !(f_c_take_back() != 0 && previous.mv.is_noisy() && previous.mv.to() == mv.to());
                    if f_a3_no_capture_futility() == 0 && !in_check && !checks && near && !mv.is_promo() && !ending && alpha < MATE_IN_MAX {
                        let mut margin = cfut_base() + cfut_mult() * reach / PLY + hist / 8 + push;
                        if f_x_doubt_wide() != 0 {
                            margin += fut_doubt() * doubt_margin / 64;
                        }
                        if f_x_cfut_floor() != 0 {
                            margin = margin.max(0);
                        }
                        let hope = static_eval + margin + SEE_VALUE[victim(pos, mv)];
                        if hope <= alpha {
                            rule = HOPELESS_CAPTURE;
                        }
                    }
                    // Near the leaves losing captures count as late moves too,
                    // once their history is bad: they seldom answer anything.
                    if f_c_late_capture() != 0
                        && depth <= 3
                        && picker.stage == ST_BAD_NOISY
                        && seen as i32 > few
                        && hist < 0
                        && !in_check
                        && !checks
                        && !mv.is_promo()
                        && rule == 0
                    {
                        rule = LOSING_CAPTURE;
                    }
                    let mut least = -see_noisy() * depth * risk / 128 - hist * see_hist() * (1 - f_z_see_hist()) / 1024;
                    if f_x_see_floor() != 0 {
                        least = least.min(0);
                    }
                    if f_t_doomed() != 0 {
                        least -= at.danger.doomed(pt, mv.from());
                    }
                    // Up to three plies from the leaves there is no time to show
                    // what a sacrifice was for, unless it is made at the king.
                    if f_x3_sac_leaf() != 0 && depth <= 3 && !checks && !mv.is_promo() && king_attacks(pos.king_sq(pos.stm ^ 1)) >> mv.to() & 1 == 0 {
                        least = least.max(-149);
                    }
                    if rule == 0 && near && !pos.see_ge(mv, least) {
                        rule = LOSING_CAPTURE;
                    }
                }
            }
            if rule != 0 {
                let promised = if !in_check {
                    static_eval
                } else if previous.static_eval != NO_SCORE {
                    -previous.static_eval
                } else {
                    best_score
                };
                let called = calls && (!glances || in_vain < CALL_TRIES || !quiet || ended == 0) && {
                    let known = Known {
                        depth,
                        cut_node,
                        pv_node,
                        former_pv,
                        in_check,
                        improving,
                        hope: if in_check { 0 } else { static_eval - alpha },
                        short: promised - best_score,
                        behind: alpha - best_score,
                        entry: entry.map_or((BOUND_NONE, false), |e| (e.bound, e.score > alpha)),
                        blind: tt_move.is_none(),
                        past: seen as i32 - room,
                    };
                    self.called_back(pos, mv, ply, &at.danger, rule, hist, &known)
                };
                let called = called
                    || glances && quiet && {
                        let stakes = stakes.get_or_insert_with(|| Stakes::new(pos, previous.mv, &at.danger));
                        self.glance(pos, mv, ply, alpha, &at.danger, stakes, lost, &mut node_glances)
                    };
                if !called {
                    left_here!(rule, false, mv);
                    left_out = true;
                    in_vain += (ended != 0 && quiet) as i32;
                    continue;
                }
                in_vain = 0;
            }

            // What a quiet move does about the threats of either side. (Not asked of
            // the first move: most nodes end there.)
            let mut deed = 0;
            if minding() && quiet && seen > 1 && !in_check {
                deed = if known_deed == NO_DEED { ask_deed(&mut menace, mv) } else { known_deed };
                left_hanging += (rule == 0 && deed & LEAVES != 0) as i32;
            }

            // The hash entry of the next move arrives while this one is searched.
            // (Not at the first: most nodes end there or need no other.)
            if seen > 1 && let Some(m) = picker.upcoming() {
                self.sh.tt.prefetch(pos.table_key_after(m));
            }
            let next = self.play(pos, mv, ply);
            if ask && !next.in_check() && self.evaluate_after(&next, ply).0 < alpha {
                left_out = true;
                continue;
            }
            tried += 1;
            self.stack[s].number = seen as i32;
            if f_x_surprise() != 0 || self.px.on {
                self.stack[s].history = hist + self.lift();
            }
            let nodes_before = self.nodes;
            if f_d3_hard_won() != 0 {
                self.stack[s + 1].refuted_at = 0;
            }
            if glances {
                // Whatever stands there after the search is the reply.
                self.stack[s + 1].mv = Move::NONE;
            }
            let first = mv == tt_move && test_hash;
            let mut new_depth = depth - 1;
            if first {
                new_depth += plies(extension, next.hash);
            }
            // The best root move has stood: what is left to find out is whether
            // another one beats it, not what it is worth to the centipawn.
            if f_r3_stands() | f_r3_last_asks() != 0 && root && !partial && seen == 1 && depth >= 8 && mv == self.root_best {
                let late = f_r3_last_asks() != 0 && self.target_ms != f64::MAX && self.spent_ms() as f64 >= 0.7 * self.target_ms;
                // (Not one that has only just come in, in the look before.)
                new_depth -= (f_r3_stands() != 0 && self.calm >= 8 && mv == self.stood || late) as i32;
            }
            let above = if root { 0 } else { previous.extended };
            self.stack[s].extended = above + (first && extension > PLY) as i32;
            // The last piece leaves the board: a pawn ending is won or lost
            // for good and cheap to search, so look a ply further into it.
            if f_n_pawn_end() != 0
                && !quiet
                && above < se_most()
                && (pos.has_non_pawn_material(WHITE) || pos.has_non_pawn_material(BLACK))
                && !next.has_non_pawn_material(WHITE)
                && !next.has_non_pawn_material(BLACK)
            {
                new_depth += 1;
                self.stack[s].extended += 1;
            }
            let mut score = 0;
            let mut looked_twice = false;
            // Plies of the look that decides.
            let mut looked = new_depth;
            if f_b_threat() != 0 {
                self.stack[s + 1].static_eval = NO_SCORE;
            }

            macro_rules! facts {
                ($d:expr, $spared:expr, $stands:expr, $known:expr) => {{
                    let (d, spared, stands, known): (i32, i32, i32, Option<TTEntry>) = ($d, $spared, $stands, $known);
                    let pce = pos.piece_on(mv.from()) * 64 + mv.to();
                    let (two, three) = (self.stack[s - 2], self.stack[s - 3]);
                    let us = pos.stm;
                    let deaf = |x: i32| x.clamp(-9999, 9999);
                    let kind = |m: Move| if m.is_none() { 0 } else if m.is_noisy() { 2 } else { 1 };
                    let e = entry.map_or((0, 0, 0), |e| (e.bound as i32, e.depth - depth, deaf(e.score - alpha)));
                    let k = known.map_or((0, 0, 0), |e| (e.bound as i32, e.depth - d, deaf(-e.score - alpha)));
                    let count = |b: u64| b.count_ones() as i32;
                    let plain = pos.pieces[PAWN] | pos.pieces[KING];
                    let rel = |sq: usize| (if us == WHITE { rank_of(sq) } else { 7 - rank_of(sq) }) as i32;
                    let away = |a: usize, b: usize| file_of(a).abs_diff(file_of(b)).max(rank_of(a).abs_diff(rank_of(b))) as i32;
                    let (bitten, dearer) = (at.danger.cheaper[pt] >> mv.to() & 1 != 0, at.danger.attacks_dearer(pt, mv.to()));
                    let deed = if quiet && !in_check { Menace::new(pos, at.danger.by_any, at.danger.threatened).deed(pos, pt, mv, at.danger.by_any, bitten, dearer, at.danger.gives_check(pt, mv.to())) } else { 0 };
                    let lates = |back: usize| (0..5).filter(|i| s >= back + 2 * i && self.stack[s - back - 2 * i].number > 3).count() as i32;
                    let ksq = pos.king_sq(us ^ 1);
                    let h = |row: usize| hist_entry(&self.hist.cont, row + pce);
                    let f: Vec<i32> = vec![
                        ply as i32, self.root_depth, depth, new_depth, d, spared, cut_node as i32, pv_node as i32, former_pv as i32, in_check as i32,
                        improving as i32, trend, swing, said, seen as i32, tried as i32, picker.list.len as i32, few,
                        e.0, e.1, e.2, kind(tt_move), gap, extension, testing as i32, null_failed as i32, stung as i32,
                        k.0, k.1, k.2, previous.number, previous.spared, kind(previous.mv), two.number, two.spared, kind(two.mv), kind(three.mv),
                        (!two.mv.is_none() && two.mv.to() == mv.from()) as i32,
                        (!previous.mv.is_none() && !three.mv.is_none() && three.mv.to() == previous.mv.from()) as i32,
                        alarms, raised, deaf(alpha - best_score), if in_check { 0 } else { deaf(static_eval - alpha) }, if in_check { 0 } else { deaf(eval - alpha) },
                        if stands == -INF { -9999 } else { deaf(stands - alpha) }, if stands == -INF || in_check { -9999 } else { deaf(stands - static_eval) },
                        pt as i32, quiet as i32, hist, hist_entry(&self.hist.main, main_index(us, at.danger.by_any, mv)), h(at.rows[0]), h(at.rows[1]), h(at.rows[2]),
                        hist_entry(&self.hist.pawn, at.pawns + pce), next.in_check() as i32, dearer as i32, at.danger.stake(pt, mv.from(), mv.to()),
                        count(at.danger.threatened), (at.danger.threatened >> mv.from() & 1) as i32, (at.danger.by_any >> mv.to() & 1) as i32, (at.danger.by_any >> mv.from() & 1) as i32,
                        pos.see_ge(mv, 0) as i32, deed as i32, rel(mv.from()), rel(mv.to()), away(mv.to(), ksq),
                        if previous.mv.is_none() { 9 } else { away(mv.to(), previous.mv.to()) },
                        (passed_pawns(pos, us) >> mv.from() & 1) as i32, count(pos.occ()), count(pos.pieces[QUEEN]), count(pos.occ() & !plain),
                        pos.halfmove as i32, locked_pairs(pos) as i32, self.stack[s + 1].cutoffs, n_quiets as i32, n_noisies as i32,
                        count(picker.hints.taken), (picker.hints.taken >> mv.from() & 1) as i32, lates(2), lates(1),
                        count(king_attacks(ksq) & if pt == PAWN { pawn_attacks(us, mv.to()) } else { piece_attacks(pt, mv.to(), pos.occ() ^ bit(mv.from())) }),
                        count(passed_pawns(pos, us ^ 1)), (at.danger.threatened & !bit(mv.from()) != 0) as i32,
                        (self.nodes - node_start).min(1 << 30) as i32, threat.is_none() as i32, picker.stage as i32,
                    ];
                    let sv = if in_check { (0, -1, 0) } else { crate::truth::savers(pos, mv) };
                    f.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" ") + " " + &crate::truth::told(&crate::truth::facts(pos, mv)) + &format!(" {} {} {}", sv.0, sv.1, sv.2)
                }};
            }
            macro_rules! ask_all {
                ($d:expr, $spared:expr, $stands:expr, $known:expr) => {
                    if open {
                        // Few of those that leave the evaluation low are worth asking.
                        let keep = if $stands == -INF || $stands >= alpha - 40 { 1.0 } else if $stands >= alpha - 100 { 0.3 } else { 0.05 };
                        if !self.px.chance(keep) {
                            if !self.px.ends {
                                self.px.end();
                            }
                            self.px.tail += 1;
                            continue;
                        }
                        let line = facts!($d, $spared, $stands, $known);
                        if self.px.ends && !self.px.split() {
                            self.px.tail += 1;
                            continue;
                        }
                        let looks = self.try_looks(&next, alpha, ply, $d, new_depth, cut_node);
                        let p = self.px.p * keep * if self.px.tail > 0 { 0.3 } else { 1.0 };
                        let line = format!("L {} {} {} {} {looks} {line}\n", self.px.game, (p * 1e9) as i64, self.px.rule, self.px.tail);
                        self.px.write(&line);
                        self.px.end();
                    }
                };
            }
            // ----- How deep is the first look? -----
            let spared = own_look + node - eff_check() * next.in_check() as i32 + eff_raised() * raised;
            if depth >= 2 && seen > 1 + root as usize {
                // The evaluation after the move, if it was asked for.
                let mut stands = -INF;
                let mut known = None;
                // The table holds the position after the move as good for us.
                let mut good = false;
                let mut spared = spared + eff_cutoffs() * (self.stack[s + 1].cutoffs - 1).clamp(0, 4);
                if root && f_rroot_reply_known() != 0 {
                    let (last, times) = self.root_reply[mv.from_to()];
                    spared += spared_by_reply(last, times);
                } else if root && f_rroot_reply() != 0 {
                    spared += 150 * (self.root_reply[mv.from_to()].1.min(4) - 3);
                }
                if !in_check && !next.in_check() {
                    // The evaluation of the position after the move: the
                    // child needs it anyway, so it is only asked for early.
                    let (after, child) = self.evaluate_after(&next, ply);
                    let after = match child {
                        Some(e) if f_t3_after_hash() != 0 && e.depth > 0 => -e.sharpen(-after),
                        _ => after,
                    };
                    if alpha.abs() < MATE_IN_MAX {
                        stands = after;
                        spared -= eff_after() * (after - alpha).clamp(-384, 384) / 128;
                    }
                    if f_a3_sunk_rest() != 0 && quiet && !pv_node && !testing && depth <= 8 && stands != -INF {
                        sunk = if stands <= alpha - 128 { sunk + 1 } else { 0 };
                    }
                    // What the evaluation after the move says of it, before its search.
                    let fall = alpha - after;
                    if f_c3_foretold() != 0 && quiet {
                        sank += (fall > 75) as i32;
                        least_fall = least_fall.min(fall);
                    }
                    if sinks && fall > 20 && prunable && best_score > -MATE_IN_MAX && alpha.abs() < MATE_IN_MAX && !at.danger.attacks_dearer(pt, mv.to()) {
                        let out = if quiet {
                            f_c3_sunk() != 0 && seen >= 5 && fall >= 75
                                || f_c3_sunk_early() != 0 && seen < 5 && fall >= 120
                                || f_c3_idle() != 0
                                    && depth <= 8
                                    && seen >= 5
                                    && !cut_node
                                    && stakes.get_or_insert_with(|| Stakes::new(pos, previous.mv, &at.danger)).is_idle(pos, pt, mv, &at.danger)
                        } else {
                            f_c3_sunk_capture() != 0 && picker.stage == ST_BAD_NOISY && !mv.is_promo()
                        };
                        if out {
                            left_out = true;
                            tried -= 1;
                            continue;
                        }
                    }
                    known = child;
                    if let Some(e) = child {
                        if e.bound & BOUND_UPPER != 0 && -e.score > alpha {
                            spared -= eff_child_good() * (1 - f_z_child());
                            // Two in three of these beat alpha, of the others one in
                            // thirty: the reduced look would be searched for nothing.
                            good = f_rhash_sure() != 0;
                        } else if e.bound & BOUND_LOWER != 0 && -e.score <= alpha {
                            spared += eff_child_bad() * (1 - f_z_child());
                        }
                    }
                }
                // Late moves are all about equally unlikely: past the first
                // dozen the number says little more.
                spared -= eff_many() * (seen as i32 - 12).clamp(0, 32);
                spared += eff_short() * f_x_terms() * ((alpha - best_score).clamp(0, 256) - SHORT) / 128;
                if root {
                    spared += eff_settled() * f_x_terms() * (self.settled.min(16) - 8) / 8;
                    if f_r3_by_effort() != 0 && depth >= 8 {
                        // Doublings above 1/128 of all nodes.
                        let share = (self.root_nodes[mv.from_to()].max(1) as f32 * 128.0 / self.nodes as f32).log2();
                        spared -= (200.0 * share.clamp(-2.0, 6.0)) as i32;
                    }
                    if f_r3_aftermath() != 0 && self.fell_before {
                        spared -= PLY / 2;
                    }
                    if f_r3_leader_fell() != 0 && self.leader_fell {
                        spared -= PLY;
                    }
                }
                spared += late;
                if answering() && quiet && depth >= 6 && !in_check {
                    let answers = answers.get_or_insert_with(|| Answers::new(pos, previous.mv, &at.danger));
                    spared -= answers.worth(pos, pt, mv, &at.danger);
                }
                // A reply that refutes the move we are about to play is worth
                // more than any other; the wrong ones stood early in the list.
                if f_l_refute() != 0 && pv_node && ply == 1 && seen <= 8 {
                    spared -= PLY;
                }
                if quiet && !threat.is_none() && !next.in_check() && !meets(pos, mv, threat) {
                    spared += PLY / 2;
                }
                // (Not after a null move or at the start: nothing is known
                // of any move there.)
                if f_s_unseen() != 0 && quiet {
                    let i = pos.piece_on(mv.from()) * 64 + mv.to();
                    let unseen = |row: usize| row != CONT_NONE * 768 && hist_entry(&self.hist.cont, row + i) == 0;
                    let (one, two) = (unseen(at.rows[0]), unseen(at.rows[1]));
                    spared += PLY / 2 * (one && two) as i32;
                    // Not touched after the last move alone says nearly as much.
                    spared += PLY / 2 * (f_a3_unseen_more() != 0 && one) as i32;
                }
                // What the move does about the threats of either side.
                if !root && deed & LEAVES != 0 {
                    spared += PLY * f_h3_leaves();
                }
                if deed & ANSWERS != 0 {
                    spared -= PLY / 2 * f_h3_answers();
                }
                if deed & STRIKES != 0 {
                    spared -= PLY / 2 * f_h3_strikes();
                }
                if f_h3_gives() != 0 && quiet && !root && !in_check && !next.in_check() && !pos.see_ge(mv, 0) {
                    spared += PLY * 3 / 4;
                }
                if f_h3_capture() != 0 && !quiet && !root && !in_check && !next.in_check() {
                    let menace = menace.get_or_insert_with(|| Menace::new(pos, at.danger.by_any, at.danger.threatened));
                    let deed = menace.capture(pos, mv);
                    if deed == LEAVES {
                        spared += PLY * 3 / 4;
                    } else if deed == ANSWERS && pos.see_ge(mv, 0) {
                        spared -= PLY / 2;
                    }
                }
                if f_h3_passed() != 0 && stung && (!quiet || threat.is_none() || next.in_check() || meets(pos, mv, threat)) {
                    spared -= PLY * 3 / 4;
                }
                if f_h3_same_reply() != 0 && served > 0 && !next.in_check() {
                    if meets(pos, mv, reply) || mv.to() == reply.from() {
                        spared -= PLY / 4;
                    } else if deed & STRIKES == 0 {
                        spared += if served > 2 { PLY / 2 } else { PLY / 4 };
                    }
                }
                // (By now the quiets are in the list too.)
                if f_s_choices() != 0 && !in_check && picker.stage >= ST_QUIET {
                    spared += (32 * (24 - picker.list.len as i32)).clamp(0, PLY / 2);
                }
                if quiet && !in_check && !next.in_check() {
                    // The opponent takes the piece that something cheaper of his
                    // attacks, wherever another one goes.
                    let leaves = at.danger.threatened != 0 && at.danger.stake(pt, mv.from(), mv.to()) <= 0;
                    // The network sees it near alpha, and nothing can be taken.
                    if f_m3_near_safe() != 0 && !leaves && stands != -INF && stands >= alpha - 40 && pos.see_ge(mv, 0) {
                        spared -= PLY / 2;
                    }
                    // It guards, blocks or hits what refuted the first move.
                    if f_m3_meets() != 0 && depth <= 8 && !answer.is_none() && hist > -4000 && meets(pos, mv, answer) {
                        spared -= PLY / 2;
                    }
                    if f_m3_remedies() != 0 && remedy != 0 && hist > -4000 {
                        let said = self.remedies[(remedy - 1) * 768 + pos.piece_on(mv.from()) * 64 + mv.to()] as i32;
                        spared -= (said * PLY / 8000).clamp(-PLY / 2, PLY / 2);
                    }
                }
                if quiet && f_m3_louder() != 0 {
                    spared -= hist * PLY / eff_hist_quiet() / 2;
                }
                // Good history, but this time the evaluation after the move says no.
                if quiet && f_m3_good_history_only() != 0 && depth >= 8 && hist > 0 && stands != -INF && stands < alpha - 75 {
                    spared += hist * PLY / eff_hist_quiet() * (2 + f_m3_louder()) / 2;
                }
                if promised && raised == 0 {
                    spared -= PLY / 2;
                }
                // Where first looks were wrong, a deeper one sees the
                // refutation itself and saves the dear second look.
                if f_r_alarm() != 0 {
                    spared -= PLY / 2 * alarms.min(2);
                }
                // Where a cut is expected everything is spared two plies: too
                // much for a capture that loses nothing.
                if f_x3_cut_good() != 0 && cut_node && !quiet && !in_check && pos.see_ge(mv, 0) {
                    spared -= PLY;
                }
                // An earlier move failed because another piece of ours was
                // taken: a quiet move that leaves that piece there probably
                // fails to the same reply.
                if f_r_answer() | f_p_null_names() != 0
                    && quiet
                    && struck != 0
                    && struck >> mv.from() & 1 == 0
                    && !next.in_check()
                {
                    spared += PLY / 2;
                }
                // A check that holds in the exchange deserves more depth, one
                // that loses material less.
                if f_p_check_safe() != 0 && next.in_check() {
                    spared += if pos.see_ge(mv, 0) { -PLY / 2 } else { PLY / 2 };
                }
                // The best of several moves is still far below alpha, so
                // the next one hardly gets there either.
                if f_r_far_best() != 0 && tried > 4 && best_score > -MATE_IN_MAX && alpha - best_score > 128 {
                    spared += PLY / 2;
                }
                let two = self.stack[s - 2];
                // The second quiet step of a plan whose first step was a late
                // move too, and the evaluation rises: two reductions in a
                // row would hide the plan.
                if f_r_two_late() != 0 && quiet && improving && two.spared >= 2 * PLY && !two.mv.is_noisy() {
                    spared -= PLY / 2;
                }
                // Straight back to where the piece came from, and not
                // because something cheaper attacks it: a wasted move.
                if f_r_back() != 0
                    && quiet
                    && !two.mv.is_none()
                    && !two.mv.is_noisy()
                    && mv.from() == two.mv.to()
                    && mv.to() == two.mv.from()
                    && at.danger.stake(pt, mv.from(), mv.to()) <= 0
                {
                    spared += PLY * (1 + f_a3_back_more());
                }
                // The same by a detour of three moves.
                let four = self.stack[s - 4].mv;
                if f_s_circle() != 0
                    && !in_check
                    && quiet
                    && !two.mv.is_none()
                    && !four.is_none()
                    && four.from() == mv.to()
                    && four.to() == two.mv.from()
                    && two.mv.to() == mv.from()
                    && at.danger.stake(pt, mv.from(), mv.to()) <= 0
                {
                    spared += PLY;
                }
                if f_o_hang_late() != 0
                    && quiet
                    && !in_check
                    && pt != KING
                    && at.danger.by_any & !at.danger.cheaper[pt] & bit(mv.to()) != 0
                    && pos.attackers_to(mv.to(), pos.occ() ^ bit(mv.from())) & pos.colors[pos.stm] & !bit(mv.from()) == 0
                {
                    spared += PLY / 2;
                }
                if f_s_near() != 0 && quiet && !previous.mv.is_none() {
                    let there = previous.mv.to();
                    let away = |sq: usize| file_of(sq).abs_diff(file_of(there)).max(rank_of(sq).abs_diff(rank_of(there)));
                    spared -= PLY / 8 * (away(mv.from()).min(away(mv.to())) <= 2) as i32;
                }
                // Eight moves have failed where one was expected to cut.
                if f_s_many_failed() != 0 && cut_node && tried > 8 {
                    spared -= PLY;
                }
                if f_s_vain_check() != 0 && next.in_check() && !in_check && static_eval < alpha - 200 && !pos.see_ge(mv, 0) {
                    spared += eff_check();
                }
                if f_s_no_flight() != 0 && next.in_check() {
                    let flights = king_attacks(next.king_sq(next.stm)) & !next.colors[next.stm];
                    spared -= PLY * (flights & !next.attacks_by(pos.stm) == 0) as i32;
                }
                // A root move that took a sixteenth of all nodes so far was
                // hard to refute, and may be the next best move.
                if f_r_contested() != 0 && root && self.root_nodes[mv.from_to()] > self.nodes / 16 {
                    spared -= PLY;
                }
                // The best move has just failed low at the root: now the
                // others matter, and a good one must not be overlooked.
                if f_r_rescue() != 0 && root && self.root_fell {
                    spared -= PLY;
                }
                // What this very game says of such moves (see `looks.rs`).
                let (mut place, mut kind) = (0, 0);
                if f_s_self() != 0 {
                    place = Looks::place(cut_node, pv_node, new_depth);
                    kind = self.kind_of_move(pos, &next, mv, &at, hist, &picker);
                    spared -= self.looks.shift(place, kind);
                }
                if f_d3_beside_best() != 0 && stands > -INF {
                    if best_after > -INF {
                        spared += PLY * (stands < best_after - 90) as i32 - PLY / 2 * (stands > best_after) as i32;
                    }
                    best_after = best_after.max(stands);
                }
                if f_d3_far_below() != 0 && stands > -INF && stands < alpha - 100 {
                    spared += PLY;
                }
                if f_d3_cousins() != 0 {
                    let (worked, failed) = self.cousins[cousin(ply, mv)];
                    spared += PLY / 2 * ((worked == 0 && failed >= 3) as i32 - (worked > 0) as i32);
                }
                if f_d3_next_in_line() != 0 && seen == 2 + root as usize {
                    spared -= PLY;
                }
                if hard_won && !cut_node {
                    spared -= PLY;
                }
                if f_d3_late_guest() != 0 && !cut_node && !pv_node && previous.number >= 3 {
                    spared -= PLY;
                }
                if f_d3_worn_mark() != 0 && former_pv && !pv_node && previous.number < 3 {
                    spared += PLY;
                }
                if f_d3_choice() != 0 && self.line.len() > 3 {
                    let early = ply < 3 || !self.stack[SS + 3].with_line;
                    spared += if early { -PLY / 2 } else { PLY / 2 };
                }
                if f_d3_raised() != 0 && raised > 0 {
                    spared += PLY;
                }
                if f_o4_tide_depth() != 0 && !root {
                    spared -= self.counts.push(pos.stm, PLY / 2);
                }
                if f_d3_tilt() != 0 {
                    spared += (new_depth - 7).clamp(-4, 4) * PLY / 8;
                }
                if f_d3_after_late() != 0 && !improving && two.spared >= 2 * PLY && !two.mv.is_noisy() {
                    spared += PLY / 2;
                }
                if let Some(e) = &last_time {
                    match e.moves.iter().position(|&m| m == mv) {
                        Some(0..=1) => spared -= PLY,
                        None => spared += PLY * 3 / 4,
                        _ => {}
                    }
                }
                // On a principal variation, now or before, only a share of
                // what speaks against a move counts.
                if spared > 0 {
                    let kept = eff_pv_share() * pv_node as i32 + eff_ttpv_share() * (former_pv && !pv_node) as i32;
                    spared -= spared * kept / 128;
                }
                if pv_node && !root && f_v_theirs() != 0 {
                    spared += if ply & 1 == 1 { -PLY / 4 } else { PLY / 4 };
                }
                if good {
                    spared = spared.min(0);
                }
                let look = (new_depth * PLY - spared).clamp(PLY, new_depth.max(1) * PLY + eff_over())
                    + eff_pv_after() * pv_node as i32
                    + eff_pv_first() * (pv_node && seen <= 5) as i32;
                let mut d = plies(look, next.hash).max(1);
                // The fraction of a ply is a matter of chance. Where the table
                // holds the move as refuted at the whole plies, the lot falls
                // on them, and the look costs nothing.
                if f_rhash_draw() != 0
                    && let Some(e) = known
                    && e.bound & BOUND_LOWER != 0
                    && -e.score <= alpha
                    && e.depth == look / PLY
                {
                    d = e.depth;
                }
                self.stack[s].spared = new_depth * PLY - look;
                looked = d;
                if f_r_answer() != 0 {
                    // Whatever stands there after the search is the reply.
                    self.stack[s + 1].mv = Move::NONE;
                }
                ask_all!(d, spared, stands, known);
                if self.px.on && !self.px.child && !root {
                    let rise = if !quiet { 3.0 } else if stands == -INF { 2.0 } else if stands >= alpha - 40 { 10.0 } else if stands >= alpha - 100 { 1.5 } else { 0.15 };
                    let p = (self.px.rate(0, new_depth) * rise).min(1.0);
                    if self.px.chance(p) && self.px.split() {
                        let line = facts!(d, spared, stands, known);
                        let looks = self.try_looks(&next, alpha, ply, d, new_depth, cut_node);
                        let line = format!("A {} {} 0 0 {looks} {line}\n", self.px.game, (p * 1e9) as i64);
                        self.px.write(&line);
                        self.px.end();
                    }
                }
                let lost = f_t3_known_lost() != 0
                    && !pv_node
                    && known.is_some_and(|e| {
                        e.bound & BOUND_LOWER != 0
                            && e.depth > 0
                            && -e.score + 50 + 10 * (d - e.depth).max(0) <= alpha
                            && e.score < MATE_IN_MAX
                            && next.halfmove < 90
                    })
                    // (A draw at hand may be worth more.)
                    && (-self.drawn(ply + 1) <= alpha || !self.is_draw(&next, ply + 1));
                score = if lost {
                    -known.unwrap().score
                } else {
                    -self.search(&next, -alpha - 1, -alpha, d, ply + 1, true)
                };
                self.stack[s].spared = 0;
                if f_s_self() != 0 && !self.stopped {
                    self.looks.note(place, kind, d, score > alpha);
                }
                if score > alpha && !self.stopped {
                    // The first look surprised us; decide how deep the second goes.
                    if !root {
                        let clear = score > best_score + again_deeper() + 2 * new_depth + 9 * f_x_again() * new_depth / 8;
                        new_depth += (clear && f_a3_no_deeper() == 0) as i32;
                        // The evaluation after the move had promised as much
                        // as the first look found: no surprise, so a ply less
                        // will do to confirm it.
                        let expected = f_r_expected() != 0 && !pv_node && stands >= alpha + 64;
                        // More than promised is no surprise at all, two plies less;
                        // less than alpha is one: never shorter for a small gain,
                        // and a ply deeper where all moves were to fail.
                        let twice = f_a3_expected_twice() != 0 && expected && stands >= alpha + 128;
                        let doubted = f_a3_unexpected() != 0 && !pv_node && stands != -INF && stands < alpha;
                        let little = score < best_score + again_shallower() && !doubted;
                        new_depth -= (little || expected) as i32 + twice as i32;
                        new_depth += (doubted && !cut_node) as i32;
                    }
                    looked_twice = d < new_depth;
                    // A long way back to full depth is gone in two steps: a
                    // false alarm mostly shows half-way, at a fraction of the
                    // nodes.
                    if f_r_halfway() != 0 && new_depth - d >= 3 {
                        looked = (d + new_depth) / 2;
                        score = -self.search(&next, -alpha - 1, -alpha, looked, ply + 1, !cut_node);
                    }
                    if d < new_depth && score > alpha {
                        looked = new_depth;
                        score = -self.search(&next, -alpha - 1, -alpha, new_depth, ply + 1, !cut_node);
                    }
                    alarms += (score <= alpha) as i32;
                }
                if f_d3_hard_won() != 0 && score <= alpha {
                    hard_won |= self.stack[s + 1].refuted_at > 2;
                }
                if f_r_answer() != 0 && score <= alpha {
                    let reply = self.stack[s + 1].mv;
                    // Only a piece that was attacked before the move.
                    if reply.is_noisy() && reply.to() != mv.to() && (pos.colors[pos.stm] & at.danger.by_any) >> reply.to() & 1 != 0 {
                        struck = 1 << reply.to();
                    }
                }
            } else if !pv_node || seen > 1 {
                if open {
                    let (stands, known) = if in_check || next.in_check() || alpha.abs() >= MATE_IN_MAX { (-INF, None) } else { self.evaluate_after(&next, ply) };
                    ask_all!(new_depth, spared, stands, known);
                }
                let mut d = new_depth - ((mv != tt_move || hinted) && spared > eff_first()) as i32;
                if self.px.on && !self.px.child && !root && seen == 1 && !testing && !in_check && !pv_node && (1..=12).contains(&new_depth) && depth >= 5 {
                    let p = self.px.rate(3, new_depth);
                    if self.px.chance(p) {
                        let pass = crate::truth::best_see(&crate::truth::passed(pos)).0;
                        let _ = pass;
                        let keep = if extension > 0 && !quiet { 1.0 } else { 0.25 };
                        if self.px.chance(keep) && self.px.split() {
                            let sv = crate::truth::savers(pos, mv);
                            let f = crate::truth::facts(pos, mv);
                            let mut out = String::new();
                            self.node_limit = self.nodes + self.px.cap;
                            self.sh.stop.store(false, Relaxed);
                            for x in [depth - 1, new_depth, new_depth + 1, new_depth + 3] {
                                let before = self.nodes;
                                let v = -self.search(&next, -alpha - 1, -alpha, x, ply + 1, !cut_node);
                                out += &if self.stopped { " -99999 0".to_string() } else { format!(" {} {}", v - alpha, self.nodes - before) };
                            }
                            let line = format!("F {} {}{out} {} {} {} {} {} {} {} {} {} {}\n", self.px.game, (p * keep * 1e9) as i64, new_depth, d, cut_node as i32, quiet as i32, (static_eval - alpha).clamp(-9999, 9999), extension, sv.0, sv.1, sv.2, crate::truth::told(&f));
                            self.px.write(&line);
                            self.px.end();
                        }
                    }
                }
                if cut_node && !pv_node && !testing && depth >= 5 {
                    let near = entry.is_some_and(|e| e.bound != BOUND_NONE && e.depth >= depth - 2);
                    let high = if in_check { 0 } else { (static_eval - beta).clamp(0, 384) };
                    let less = 180 * f_x_lead()
                        + 270 * (f_x_lead_near() * near as i32)
                        + 360 * (f_x_lead_check() * in_check as i32)
                        - 180 * f_x_lead_more()
                        - 270 * (f_x_lead_near_more() * near as i32)
                        - 180 * (f_x_lead_untested() * !test_hash as i32);
                    // (0.3.1 has this one, rounded; the others keep the lot.)
                    let high = 270 * f_x_lead_high() * high / 128;
                    if high != 0 {
                        d = plies(d * PLY - high, next.hash).max(d.min(1));
                    }
                    if less != 0 {
                        d = plies_by_lot(d * PLY - less, next.hash).max(d.min(1));
                    }
                }
                // The test said the others are nearly as good as this hash
                // move: a ply less still, but a failure is looked at again at
                // full depth, as the success of a late move is.
                let cheap = f_p_first_twice() != 0 && first && extension < 0 && cut_node && !pv_node;
                if cheap {
                    d = (d - 1).max(1);
                }
                // (Neither on top of an extension, nor inside the test of a hash move,
                // nor without end down a line. Both together give three quarters.)
                if f_d3_old_answer() | f_d3_against_odds() != 0
                    && seen == 1
                    && !testing
                    && d >= 1
                    && extension <= 0
                    && (ply as i32) < self.root_depth * 2
                {
                    let aged = |e: TTEntry| mv == tt_move && e.bound != BOUND_NONE && e.depth <= depth - 4;
                    let mut more = PLY / 2 * (f_d3_old_answer() * entry.is_some_and(aged) as i32);
                    if f_d3_against_odds() != 0 {
                        more += PLY / 2 * (spared > 0) as i32 - PLY / 4 * (spared < -PLY) as i32;
                    }
                    if more != 0 {
                        d = plies_by_lot(d * PLY + more.min(PLY * 3 / 4), next.hash).max(1);
                    }
                }
                // The first capture that takes back, where a cut is expected, does
                // cut 98 times in 100: a ply less shows it.
                if f_x3_retake_cheap() != 0 && cut_node && !pv_node && !testing && depth >= 5 && !in_check && !quiet && previous.mv.is_noisy() && previous.mv.to() == mv.to() {
                    d = (d - 1).max(1);
                }
                looked = d;
                score = -self.search(&next, -alpha - 1, -alpha, d, ply + 1, !cut_node);
                // Quiescence alone says that this quiet beats alpha, and by
                // little: there it errs most, as it sees no quiet answer.
                let slight = if f_o4_tide_leaf() != 0 { 20 - self.counts.push(pos.stm, 24) } else { 20 };
                if f_l_confirm() != 0 && d <= 0 && quiet && score > alpha && score <= alpha + slight && !self.stopped {
                    looked = 1;
                    score = -self.search(&next, -alpha - 1, -alpha, 1, ply + 1, !cut_node);
                }
                if cheap && score <= alpha && d < depth - 1 && !self.stopped {
                    looked = depth - 1;
                    score = -self.search(&next, -alpha - 1, -alpha, depth - 1, ply + 1, !cut_node);
                }
            }
            if !root && !pv_node && !testing && !self.stopped && f_b_again() | f_b_threat() | f_b_twice() != 0 {
                // Our evaluation of the position after the move, if the reply was
                // worked out just now and not in check.
                let after = self.stack[s + 1].static_eval;
                let again = if score <= alpha {
                    if f_b_again() != 0 && first && looked < depth - 1 && entry.is_some_and(|e| e.score > alpha) {
                        Some(depth - 1)
                    } else if f_b_threat() != 0
                        && looked <= 0
                        && cut_node
                        && after != NO_SCORE
                        && -after <= alpha
                        && next.threatens_more_than(alpha + after)
                    {
                        // The reply was to stand pat on a lead smaller than what
                        // our move threatens to win.
                        Some(1)
                    } else {
                        None
                    }
                } else {
                    // A cut against which two or three of parent, evaluation and
                    // hash score speak.
                    let against = !cut_node as i32
                        + (!in_check && static_eval < beta) as i32
                        + entry.is_some_and(|e| e.bound == BOUND_UPPER && e.score < beta) as i32;
                    (f_b_twice() != 0 && against >= 2 && score.abs() < MATE_IN_MAX).then_some(looked + 1)
                };
                if let Some(d) = again {
                    looked = d;
                    score = -self.search(&next, -alpha - 1, -alpha, d, ply + 1, !cut_node);
                }
            }
            // Verdicts that our counts find wrong far more often than others are asked
            // for again a ply deeper than the whole depth, for however many reasons.
            if doubting()
                && !root
                && !pv_node
                && !testing
                && !self.stopped
                && looked < depth
                && above < se_most()
                && (ply as i32) < 2 * self.root_depth
                && (score - alpha).abs() <= 40
                && score.abs() < MATE_IN_MAX
                && self.doubtful(pos, &next, mv, ply, Verdict { depth, looked, seen, alpha, score, cut_node })
            {
                looked = depth;
                self.stack[s].extended = above + 1;
                score = -self.search(&next, -alpha - 1, -alpha, depth, ply + 1, !cut_node);
            }
            if pv_node && (seen == 1 || score > alpha) {
                if !root && f_x_line_taken() | f_x_line_alone() | f_x_line_far() | f_m_young() | f_m_young_more() | f_m_stood() != 0 {
                    let mut more = PLY / 2 * (f_x_line_taken() * (seen > 1) as i32);
                    more -= PLY / 4 * (f_x_line_alone() * (first && extension >= PLY) as i32);
                    if let (false, Some(e)) = (in_check || f_x_line_far() == 0, entry) {
                        if e.bound != BOUND_NONE {
                            more -= (e.score - static_eval).abs().min(256);
                        }
                    }
                    // The next iteration leaves the line at a new position twice
                    // as often as at one it has stood through, which costs ten
                    // times the nodes.
                    if f_m_young() | f_m_young_more() | f_m_stood() != 0 {
                        let stood = self.line.get(ply) == Some(&pos.hash);
                        more += PLY / 8 * if stood { -f_m_stood() } else { f_m_young().max(2 * f_m_young_more()) };
                    }
                    // Never past this node's own depth.
                    new_depth = plies_by_lot(new_depth * PLY + more, next.hash).min(new_depth.max(depth));
                }
                // Before another root move takes over, a ply more.
                let sure = f_r3_sure() != 0 && root && !partial && seen > 1;
                score = -self.search(&next, -beta, -alpha, new_depth + sure as i32, ply + 1, false);
            }
            if self.stopped {
                self.keys.pop();
                return 0;
            }
            if root {
                self.root_nodes[mv.from_to()] += self.nodes - nodes_before;
                self.leader_fell |= seen == 1 && score <= alpha;
                if f_rroot_reply() | f_rroot_reply_known() != 0 {
                    let reply = if score > alpha { Move::NONE } else { self.probe(&next, 1).map_or(Move::NONE, |e| e.mv) };
                    let (last, times) = &mut self.root_reply[mv.from_to()];
                    *times = if f_rroot_reply_known() != 0 {
                        times_served(*last, *times, reply)
                    } else if reply == *last && !reply.is_none() {
                        *times + 1
                    } else {
                        0
                    };
                    *last = reply;
                }
            }

            // The hash move came out below what the others reached without it:
            // it does not stand above them after all, so they are no longer
            // spared effort for that.
            if f_n_gap_void() != 0 && first && score < others {
                node -= eff_gap() * gap.min(384) / 128;
            }

            if glances && score <= alpha {
                let reply = self.stack[s + 1].mv;
                if reply.is_capture() && reply.to() != mv.to() {
                    lost |= bit(reply.to()) & pos.colors[pos.stm];
                }
            }

            // The second half of the count that ends the quiets (`Counts::note_late`).
            if f_o4_band_count() != 0
                && quiet
                && prunable
                && depth <= 6
                && !pv_node
                && !testing
                && seen > 1
                && (few / 2 + 1..=few).contains(&count)
            {
                self.counts.note_late(pos.stm, score > alpha);
            }

            // (Once a move has raised alpha, only one that beats it counts;
            // `f_s_far` puts alpha above the best score.)
            if score > best_score && (raised == 0 || score > alpha) {
                best_score = score;
                if score > alpha {
                    // The best so far was tried in vain too, if this one cuts.
                    if f_r2_overtaken() != 0 && !best_move.is_none() {
                        if !best_move.is_noisy() && n_quiets < quiets.len() {
                            quiets[n_quiets] = best_move;
                            costs[n_quiets] = best_cost;
                            looks[n_quiets] = vouched;
                            n_quiets += 1;
                        } else if best_move.is_noisy() && n_noisies < noisies.len() {
                            noisies[n_noisies] = best_move;
                            noisy_costs[n_noisies] = best_cost;
                            n_noisies += 1;
                        }
                    }
                    if f_r2_overtaken() != 0 {
                        best_cost = self.nodes - nodes_before;
                    }
                    best_move = mv;
                    alpha = score;
                    if f_s_far() != 0 && pv_node && score < beta && (200..MATE_IN_MAX).contains(&score.abs()) {
                        alpha = (score + score.abs() / 50).min(beta - 1);
                    }
                    raised += 1;
                    if pv_node {
                        self.update_pv(ply, mv);
                    }
                    if root {
                        // (Without a line yet, `root_best` is only the first legal move.)
                        if mv != self.root_best && !partial && !(f_rroot_displaced_true() != 0 && self.root_pv.is_empty()) {
                            self.displaced = self.root_best;
                        }
                        self.root_best = mv;
                        self.root_score = score;
                        self.root_pv.clear();
                        self.root_pv.extend_from_slice(&self.pv[..self.pv_len[0]]);
                    }
                    if score >= beta {
                        if f_b_short() != 0 && !root && !pv_node {
                            vouched = depth.min(looked + 1).max(1);
                        }
                        cut_cost = self.nodes - nodes_before;
                        if f_d3_hard_won() != 0 {
                            self.stack[s].refuted_at = seen as i32;
                        }
                        if f_d3_cousins() != 0 {
                            self.tell_cousins(ply, mv, true);
                        }
                        if f_m3_unsaid() != 0 && quiet && !next.in_check() {
                            let known = self.probe(&next, ply + 1).filter(|e| e.eval != NO_SCORE);
                            foretold = known.map_or(0, |e| -e.eval - beta);
                        }
                        break;
                    }
                }
            }
            if f_p_closest() | f_p_closest_hint() != 0 && best_move.is_none() && score > closest.0 {
                closest = (score, mv);
            }
            // (A move that was the best for a while is a rival like the others.)
            if let Some(rivals) = &mut rivals {
                rivals.insert(mv, self.nodes - nodes_before);
            }
            if f_d3_cousins() != 0 {
                self.tell_cousins(ply, mv, mv == best_move);
            }
            if mv != best_move {
                if f_m3_meets() | f_m3_remedies() != 0
                    && tried == 1
                    && let Some(e) = self.probe(&next, ply + 1)
                    && e.bound & BOUND_LOWER != 0
                    && next.is_pseudo_legal(e.mv)
                {
                    answer = e.mv;
                    remedy = 1 + next.piece_on(e.mv.from()) * 64 + e.mv.to();
                }
                if f_h3_same_reply() != 0
                    && let Some(e) = self.probe(&next, ply + 1)
                    && e.bound & BOUND_LOWER != 0
                    && !e.mv.is_none()
                {
                    served = if e.mv == reply { served + 1 } else { 0 };
                    reply = e.mv;
                }
                // The reply that refuted it took a piece that had stood
                // there before.
                if f_o_answer() | f_o_answer_hit() != 0
                    && picker.stage <= ST_GEN_QUIET
                    && let Some(e) = self.probe(&next, ply + 1)
                    && e.bound & BOUND_LOWER != 0
                    && e.mv.is_capture()
                    && e.mv.to() != mv.to()
                {
                    picker.hints.taken |= bit(e.mv.to());
                }
                if quiet && n_quiets < quiets.len() {
                    if f_x_praise() != 0 {
                        near_misses |= (looked_twice as u64) << n_quiets;
                    }
                    if f_h3_blame() != 0 {
                        excused |= ((deed & LEAVES != 0) as u64) << n_quiets;
                    }
                    quiets[n_quiets] = mv;
                    looks[n_quiets] = looked;
                    if f_o_costly() | f_o_costly_more() != 0 {
                        costs[n_quiets] = self.nodes - nodes_before;
                    }
                    n_quiets += 1;
                } else if !quiet && n_noisies < noisies.len() {
                    noisies[n_noisies] = mv;
                    if f_a3_costly_capture() != 0 {
                        noisy_costs[n_noisies] = self.nodes - nodes_before;
                    }
                    n_noisies += 1;
                }
            }
        }
        if self.px.open == ply {
            self.px.end();
        }
        let _ = in_line;
        self.keys.pop();
        if let Some(rivals) = rivals.map(|r| r.beside(best_move)).filter(|r| !r.moves[1].is_none()) {
            let slot = rivals.key as usize % RIVALS;
            self.rivals[slot] = rivals;
        }

        if on_edge && tried != 0 {
            self.counts.note_lead(pos.stm, best_score < beta);
        }
        if tried == 0 {
            return if testing {
                alpha
            } else if in_check {
                -MATE + ply as i32
            } else {
                self.drawn(ply)
            };
        }

        // Cutoffs that say little about the moves of this node.
        let hollow = f_o_drawn() | f_o_drawn_hash() != 0 && best_score == self.drawn(ply) || f_o_untaught() != 0 && !excluded.is_none();

        // Moves were left out for not beating the draw at hand, so that is all
        // the table may be told of them: another path here may have no draw.
        best_score = best_score.max(least);
        // A drawn score mostly comes from a repetition on this path: it says
        // nothing of what the pieces and pawns are worth. (Asked before the
        // score is pulled towards beta.)
        let mute = f_n_draw_corr() != 0 && best_score == self.drawn(ply);

        // A score far above beta from a shallow search is less certain than
        // its size suggests: pull it towards beta.
        if f_z_high_pull() == 0 && best_score >= beta && best_score.abs() < MATE_IN_MAX && beta.abs() < MATE_IN_MAX {
            best_score = (best_score * depth + beta) / (depth + 1);
        }

        // How far the result lies from the evaluation, where it says anything.
        if follows_noise() && !testing && !in_check && best_score.abs() < MATE_IN_MAX && !best_move.is_noisy() {
            let off = best_score - own_eval;
            let tells = if best_score >= beta { off > 0 } else { off < 0 || pv_node };
            self.counts.note_result(if tells { off.abs() } else { 0 });
        }

        // How many of three speak against a node that fails low with moves left
        // out: its parent, which expected a cut, the evaluation, the hash score.
        let doubted = f_b_store() | f_b_teach() != 0
            && left_out
            && !pv_node
            && !testing
            && best_score <= alpha_before
            && cut_node as i32
                + (!in_check && static_eval > alpha_before) as i32
                + entry.is_some_and(|e| e.bound & BOUND_LOWER != 0 && e.score > alpha_before) as i32
                >= 2;

        // ----- What the tables learn from it -----
        // A reply was expected to refute the opponent's quiet move and none
        // did. The further back in its list that move stood, the more its
        // history was wrong about it.
        // Other engines reward this move too, and Reckless's current version
        // counts its place in the list as well; form and numbers here come
        // from our own counts (EXPERIMENTS.md).
        if f_z_upset() | f_z_lessons_both() == 0
            && cut_node
            && !testing
            && !(doubted && f_b_teach() != 0)
            && best_score <= alpha_before
            && previous.number >= upset_from()
            && !previous.mv.is_none()
            && !previous.mv.is_noisy()
        {
            let bonus = (previous.number * upset_step()).min(upset_max()) * (2 + f_x_upset_more()) / 2;
            let bonus = if f_x_surprise() != 0 { by_surprise(bonus, previous.history) } else { bonus };
            let pt = pos.piece_on(previous.mv.to()) * 64 + previous.mv.to();
            learn(&mut self.hist.main[main_index(pos.stm ^ 1, previous.threats, previous.mv)], bonus);
            self.learn_pawn(previous.pawns + pt, bonus);
            let rows = self.cont_rows(ply - 1);
            self.learn_cont(pt, &rows, bonus);
        }
        if best_score >= beta {
            self.stack[s].cutoffs += 1;
        }
        if f_m3_rival() != 0 && best_score >= beta && !excluded.is_none() {
            let (slot, mark) = Self::told_at(pos, excluded);
            self.challengers[slot] = mark | best_move.0 as u64;
        }
        if best_score >= beta && !hollow {
            // Reward the move that refuted this node; penalise those tried
            // before it. A cutoff the evaluation did not foresee says more.
            let unforeseen = !in_check && static_eval <= alpha_before;
            let by_depth = |depth, mult, sub, max| lesson(depth + unforeseen as i32 * hist_surprise(), mult, sub, max);
            let lesson = |mult, sub, max| by_depth(vouched, mult, sub, max);
            if !best_move.is_noisy() {
                self.stack[s].killer = best_move;
                let bonus = lesson(hist_mult(), hist_sub(), hist_max());
                let bonus = if f_z_killer_taught() != 0 { bonus * 5 / 4 } else { bonus };
                // What the evaluation after the move said already, the tables
                // need not hold; what it denied, they alone can say.
                let bonus = if f_m3_unsaid() == 0 {
                    bonus
                } else if foretold < 0 {
                    bonus * 3 / 2
                } else if foretold > 25 {
                    bonus * 3 / 4
                } else {
                    bonus
                };
                let malus = lesson(malus_mult(), malus_sub(), malus_max());
                self.learn_quiet(pos, best_move, &at, bonus);
                if f_m3_remedies() != 0 && remedy != 0 {
                    let row = (remedy - 1) * 768;
                    let slot = |mv: Move| row + pos.piece_on(mv.from()) * 64 + mv.to();
                    learn(&mut self.remedies[slot(best_move)], bonus);
                    for &q in &quiets[..n_quiets] {
                        learn(&mut self.remedies[slot(q)], -malus);
                    }
                }
                for (i, &q) in quiets[..n_quiets].iter().enumerate() {
                    // Blamed for the look it had, not for the depth of the node; a
                    // quarter more in all, so that the sum of blame stays.
                    let malus = if f_m3_fair_blame() != 0 {
                        by_depth((looks[i] + 1).clamp(1, vouched.max(1)), malus_mult(), malus_sub(), malus_max()) * 5 / 4
                    } else {
                        malus
                    };
                    let malus = if f_o_costly_more() != 0 {
                        if costs[i] > 2 * cut_cost {
                            malus * 2
                        } else if costs[i] < cut_cost / 4 {
                            malus / 2
                        } else if costs[i] > cut_cost {
                            malus * 3 / 2
                        } else {
                            malus * 3 / 4
                        }
                    } else if f_o_costly() == 0 {
                        malus
                    } else if costs[i] > cut_cost {
                        malus * 3 / 2
                    } else {
                        malus * 3 / 4
                    };
                    if near_misses >> i & 1 == 0 && excused >> i & 1 == 0 {
                        self.learn_quiet(pos, q, &at, -malus);
                    }
                }
            } else {
                let bonus = lesson(capt_mult(), capt_sub(), capt_max());
                learn(&mut self.hist.capt[capt_index(pos, at.danger.by_any, best_move)], bonus);
                if f_o_late_capture() != 0 {
                    let malus = lesson(malus_mult(), malus_sub(), malus_max()) / 2;
                    for &q in &quiets[..n_quiets] {
                        self.learn_quiet(pos, q, &at, -malus);
                    }
                }
            }
            let malus = lesson(capt_mult(), capt_sub(), capt_max());
            for (i, &n) in noisies[..n_noisies].iter().enumerate() {
                let malus = if f_a3_costly_capture() == 0 {
                    malus
                } else if noisy_costs[i] > cut_cost {
                    malus * 3 / 2
                } else {
                    malus * 3 / 4
                };
                learn(&mut self.hist.capt[capt_index(pos, at.danger.by_any, n)], -malus);
            }
        }

        // `f_x_praise`, where no quiet move cut.
        if near_misses != 0 && (best_score < beta || best_move.is_noisy()) {
            let bonus = lesson(depth, malus_mult(), malus_sub(), malus_max());
            for (i, &q) in quiets[..n_quiets].iter().enumerate() {
                if near_misses >> i & 1 != 0 {
                    self.learn_quiet(pos, q, &at, bonus);
                }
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
            let heir = f_z_mark() == 0 && bound == BOUND_UPPER && tried as i32 > mark_spread() && previous.former_pv;
            let keep_pv = former_pv || (!root && heir);
            let kept = if f_p_closest() | f_p_closest_hint() != 0 && best_move.is_none() { closest.1 } else { best_move };
            let vouched = (vouched - (doubted && f_b_store() != 0) as i32).max(0);
            self.sh.tt.store(pos.table_key(), kept, best_score, raw_eval, vouched, bound, keep_pv, ply);

            // Teach the correction tables how far off the static evaluation was.
            // How much of a lesson the result is, in 1/256.
            let quiet = !best_move.is_noisy() || f_reval_trade() != 0 && !best_move.is_promo() && !pos.see_ge(best_move, 1);
            let mut worth = if quiet { 256 } else { 64 * f_v3_capture() };
            if f_v3_left() != 0 && left_out && bound == BOUND_UPPER {
                worth /= 2;
            }
            if f_v3_expected() != 0 && cut_node != (bound == BOUND_LOWER) {
                worth /= 2;
            }
            if f_v3_tip() != 0 && depth < 2 {
                worth = 0;
            }
            if self.px.on && !in_check && best_score.abs() < MATE_IN_MAX && !mute && !self.shadows[0].is_empty() {
                let z = self.stack[s].prize;
                let noisy = best_move.is_noisy();
                for (k, own, w) in [(0, own_eval + z, 256 * !noisy as i32), (1, own_eval + z, if noisy { 128 } else { 256 }), (2, own_eval, 256 * (!noisy && z == 0) as i32)] {
                    if w != 0 && !(bound == BOUND_LOWER && best_score <= own) && !(bound == BOUND_UPPER && best_score >= own) {
                        self.shadow_learn(k, pos, ply, best_score - own, depth, w);
                    }
                }
            }
            if !in_check
                && !(doubted && f_b_teach() != 0)
                && worth != 0
                && !(bound == BOUND_LOWER && best_score <= own_eval)
                && !(bound == BOUND_UPPER && best_score >= own_eval)
                && best_score.abs() < MATE_IN_MAX
                && !mute
            {
                // An exact score says how far off the evaluation was, a bound
                // only at least how far: it teaches as if twice as deep.
                let sure = f_n_corr_exact() != 0 && bound == BOUND_EXACT;
                self.learn_correction(pos, ply, best_score - own_eval, if sure { 2 * depth } else { depth }, worth);
            }
        }
        best_score
    }

    /// One iteration at the root, in a window around `guess` that widens until
    /// the score is inside. `first` is the best move so far.
    fn aspire(&mut self, pos: &Position, depth: i32, guess: i32, first: Move) -> i32 {
        self.seldepth = 0;
        self.root_best = first;
        self.stood = first;
        if !self.barred.is_empty() {
            self.first = first;
            self.stack[SS].former_pv = true;
            if !pos.in_check() {
                let raw = self.evaluate(pos, 0);
                let correction = self.read_correction(pos, 0, raw);
                self.stack[SS].static_eval = self.adjusted(pos, raw, correction);
                self.stack[SS].correction = correction;
                self.stack[SS].raw_eval = raw;
                self.stack[SS].known = 0;
                self.stack[SS].plain_eval = self.stack[SS].static_eval - correction;
            }
        }
        let mut delta = asp_delta();
        let (mut alpha, mut beta) = (-INF, INF);
        if depth >= 4 {
            delta += guess * guess / 16000;
            if f_r3_width() != 0 && depth >= 8 && self.barred.is_empty() {
                delta = (delta + self.drift.min(64) / 4 - 5).max(3);
            }
            if f_o4_noise_window() != 0 && depth >= 8 {
                // (In one step and to the nearest: 9 is not to become 7 for a hair less noise.)
                let (unit, one) = (self.counts.unit as i64, UNIT as i64);
                delta = ((delta as i64 * unit * unit + one * one / 2) / (one * one)).max(3) as i32;
            }
            alpha = (guess - delta).max(-INF);
            beta = (guess + delta).min(INF);
        }
        let mut reduction = 0;
        self.root_fell = false;
        self.one_look = true;
        loop {
            let v = self.search(pos, alpha, beta, (depth - reduction).max(1), 0, false);
            if self.stopped {
                return v;
            }
            if v <= alpha {
                // The score is now thought to lie below the bound that failed:
                // looking no higher cuts more, and a score that does come
                // back is caught by the next window.
                beta = if f_n_root_below() != 0 { alpha } else { (alpha + beta) / 2 };
                alpha = (v - delta).max(-INF);
                self.root_fell = true;
                reduction = f_r3_low_shallow();
            } else if v >= beta {
                if f_r3_high_ends() | f_r3_stop_high() != 0
                    && depth >= 8
                    && self.bound_will_do
                    && self.barred.is_empty()
                    && self.root_best == first
                    && v.abs() < MATE_IN_MAX
                {
                    // Still the best move: how much more it is worth can wait
                    // for the next iteration, but not twice in a row. Or the
                    // time is up, and the rest would hardly change the answer.
                    let ends = f_r3_high_ends() != 0 && !self.open_above;
                    if ends || f_r3_stop_high() != 0 && self.target_ms != f64::MAX && self.spent_ms() as f64 >= self.target_ms {
                        // (The clock rule would give this risen score more time.)
                        self.over = !ends;
                        (self.open_above, self.one_look) = (true, false);
                        self.calm += 1;
                        return v;
                    }
                }
                beta = (v + delta).min(INF);
                reduction = (reduction + 1).min(if f_rroot_deep() != 0 { 0 } else { 3 });
            } else {
                // (The windows of further lines, `multi_pv`, are not iterations.)
                if self.barred.is_empty() {
                    self.calm = if self.root_best == first { self.calm + 1 } else { 0 };
                    self.open_above = false;
                }
                return v;
            }
            self.one_look = false;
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

    /// Put the last moves of the game and the evaluations before them on the
    /// stack in front of the root `pos`.
    fn recall_past(&mut self, pos: &Position) {
        let now = self.evaluate_alone(pos);
        let mut before = [EMPTY_STACK; PAST];
        for (i, b) in before.iter_mut().enumerate() {
            // Seen from the other side one ply back.
            b.static_eval = if now == NO_SCORE || i % 2 == 1 { now } else { -now };
            b.plain_eval = b.static_eval;
        }
        let past = std::mem::take(&mut self.past);
        for (i, (b, (p, mv))) in before.iter_mut().zip(past.iter().rev()).enumerate() {
            if self.keys.iter().rev().nth(i) != Some(&p.hash) {
                break;
            }
            let seen = self.evaluate_alone(p);
            *b = Stack { static_eval: seen, plain_eval: seen, mv: *mv, cont: cont_row(p, *mv), ..EMPTY_STACK };
        }
        self.past = past;
        for (i, b) in before.into_iter().enumerate() {
            self.stack[SS - 1 - i] = b;
        }
    }

    /// Static evaluation of a position outside the search tree.
    fn evaluate_alone(&mut self, pos: &Position) -> i32 {
        if pos.in_check() {
            return NO_SCORE;
        }
        if let Some(net) = nnue::network() {
            self.nnue.reset(net, pos);
        }
        let raw = self.evaluate(pos, 0);
        self.adjusted(pos, raw, self.read_correction(pos, 0, raw))
    }

    /// Iterative deepening from `pos`. `self.keys` must already hold the
    /// hashes of the earlier game positions.
    pub fn iterate(&mut self, pos: &Position, limits: &Limits) -> SearchResult {
        let main = self.id == 0;
        self.start = limits.start.unwrap_or_else(Instant::now);
        self.node_time = limits.node_time;
        let worked = std::mem::take(&mut self.nodes);
        self.stopped = false;
        self.nmp_min_ply = 0;
        // The last search was for our move before this one.
        let two_on = self.last_root != 0 && self.keys.iter().rev().nth(1) == Some(&self.last_root);
        let old = std::mem::replace(&mut self.stack, [EMPTY_STACK; MAX_PLY + SS + 4]);
        if f_g_killer() != 0 && two_on {
            for (new, old) in self.stack[SS..].iter_mut().zip(&old[SS + 2..]) {
                new.killer = old.killer;
            }
        }
        if f_g_low() != 0 && two_on {
            self.hist.low.copy_within(2 * 4096.., 0);
            self.hist.low[(LOW_PLIES - 2) * 4096..].fill(0);
        } else {
            self.hist.low.fill(0);
        }
        let first_search = self.last_root == 0;
        self.last_root = pos.hash;
        self.line.clear();
        self.null_floor = 0;
        if f_r3_age_by_work() != 0 {
            // What is forgotten goes by the nodes of the search that taught it.
            if !first_search {
                let usual = if self.usual_nodes == 0 { worked } else { self.usual_nodes }.max(1);
                let part = (worked as f64 / usual as f64).min(2.0);
                let keep = 1024 - ((100 - hist_keep()) as f64 * 10.24 * part) as i32;
                for e in &mut self.hist.main {
                    *e = (*e as i32 * keep / 1024) as i16;
                }
                self.usual_nodes = (3 * usual + worked) / 4;
            }
        } else if hist_keep() < 100 {
            for e in &mut self.hist.main {
                *e = (*e as i32 * hist_keep() / 100) as i16;
            }
        }
        if f_g_past() != 0 {
            self.recall_past(pos);
        }
        if let Some(net) = nnue::network() {
            self.nnue.reset(net, pos);
        }
        let game_len = self.keys.len();

        let legal = pos.legal_moves();
        // Only the root moves' entries are ever written or read.
        for &mv in legal.as_slice() {
            self.root_nodes[mv.from_to()] = 0;
            self.root_reply[mv.from_to()] = (Move::NONE, 0);
        }
        self.runner_up = Move::NONE;
        self.root_fell = false;
        self.open_above = false;
        self.drift = 0;
        self.target_ms = f64::MAX;
        self.displaced = Move::NONE;
        self.calm = 0;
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
        self.settled = 0;
        let mut prev_best = Move::NONE;
        // Scores of the last iterations, for `limits.settle`.
        let mut recent = [0i32; 16];
        // Expected score, in thousandths, after each of the last iterations.
        let mut expected = [0f64; TRAVEL];
        // The first move of the last line printed.
        let mut printed = Move::NONE;
        // The hash table still knows this position from the search before: the
        // iterations it has already seen would only read it again.
        let mut begin = 1;
        if f_r3_resume() != 0
            && wanted == 1
            && legal.len > 1
            && self.barred.is_empty()
            && let Some(e) = self.probe(pos, 0)
            && e.depth >= 8
            && e.score.abs() < MATE_IN_MAX
            && legal.as_slice().contains(&e.mv)
        {
            begin = (e.depth - 2).min(max_depth);
            (self.root_best, result.best, result.score) = (e.mv, e.mv, e.score);
            // They count as iterations through which this move and score stood.
            (prev_best, self.settled, self.calm) = (e.mv, begin - 1, begin - 1);
            recent = [e.score; 16];
            self.drift = 20;
        }
        let resumed = result.score;
        // One iteration is to be left out (`f_r3_stride`).
        let mut stride = false;
        // The iteration before met a score below its window (`f_r3_aftermath`).
        let mut fell = false;
        // Another line or a label for training needs the score itself.
        self.bound_will_do = wanted == 1 && limits.soft_nodes.is_none();
        self.over = false;
        // Iterations of this search on end that came to the same score.
        let (mut same, mut last) = (0, None);
        let mut last_scores = [resumed; 5];

        for depth in begin..=max_depth {
            if std::mem::take(&mut stride) && depth < max_depth {
                expected[depth as usize % TRAVEL] = expected[(depth as usize - 1) % TRAVEL];
                recent[depth as usize & 15] = result.score;
                continue;
            }
            self.root_depth = depth;
            if f_d3_cousins() != 0 {
                self.cousins.fill((0, 0));
            }
            if f_r3_rival() != 0 {
                let others = legal.as_slice().iter().copied().filter(|&m| m.from_to() != result.best.from_to() && self.root_nodes[m.from_to()] > 0);
                self.runner_up = others.max_by_key(|m| self.root_nodes[m.from_to()]).unwrap_or(Move::NONE);
            }
            if f_g_low() != 0 {
                for e in &mut self.hist.low {
                    *e = (*e as i32 * 3 / 4) as i16;
                }
            }
            // An eighth of the root score, at most twelve centipawns.
            self.draw = -(result.score / 8).clamp(-12, 12);
            // (Not in `aspire`, which searches further lines too.)
            self.fell_before = fell;
            let guess = if f_o4_window_back() != 0 && depth >= 8 && result.score.abs() < MATE_IN_MAX {
                let before = last_scores[1..4].iter().sum::<i32>() / 3;
                result.score - ((result.score - before) / 4).clamp(-10, 10)
            } else {
                result.score
            };
            let score = self.aspire(pos, depth, guess, result.best);
            fell = self.root_fell;
            debug_assert_eq!(self.keys.len(), game_len);
            // A partly searched iteration still counts if it found a new best move.
            result.best = self.root_best;
            if self.stopped && result.depth == 0 && begin > 1 {
                // The answer is what the table knew before the search began.
                result.depth = begin;
                if main && !limits.silent {
                    self.print_info(begin, self.seldepth, number, result.score, "", &[]);
                }
                break;
            }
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
            if f_r3_width() | f_o4_window_back() != 0 {
                last_scores.rotate_right(1);
                last_scores[0] = score;
                self.drift = last_scores.windows(2).map(|w| (w[0] - w[1]).abs()).sum();
            }
            // The first iterations know less than the search before did.
            if planning() && depth >= 8 {
                self.plan = [[0; 64]; 2];
                let known = if f_a3_plan_long() != 0 { 8 } else { 4 };
                for (i, mv) in self.pv[..self.pv_len[0].min(known)].iter().enumerate().filter(|(_, m)| !m.is_noisy()) {
                    self.plan[pos.stm ^ (i & 1)][mv.from()] |= 1 << mv.to();
                }
            }
            if f_d3_choice() | f_m_young() | f_m_young_more() | f_m_stood() != 0 {
                self.line.clear();
                let mut p = *pos;
                for &mv in &self.pv[..self.pv_len[0]] {
                    self.line.push(p.hash);
                    p.make(mv);
                }
            }
            if wanted > 1 {
                self.further_lines(pos, depth, score, wanted, &mut lines);
                (result.best, result.score) = (lines[0].pv[0], lines[0].score);
            }
            let score = result.score;
            if result.best == prev_best {
                self.settled += 1;
            } else {
                self.settled = 0;
                prev_best = result.best;
            }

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
                    if depth == begin {
                        let before = 1000.0 / (1.0 + (-resumed as f64 / 85.0).exp());
                        expected.fill(if begin > 1 { before } else { now });
                    }
                    expected[depth as usize % TRAVEL] = now;
                    let (lo, hi) = expected.iter().fold((now, now), |(lo, hi), &e| (lo.min(e), hi.max(e)));
                    // (`f_r3_still`: not even that, where the score is the same.
                    // Iterations left out are not seen to be the same.)
                    same = if last.replace(score) == Some(score) { same + 1 } else { 1 };
                    let least = if f_r3_still() != 0 && hi == lo && same >= TRAVEL { 1.0 } else { 3.0 };
                    let scale = (tm_share() as f64 / 100.0 - frac)
                        * (tm_travel() as f64 / 1000.0)
                        * (hi - lo).max(least).sqrt()
                        * if f_o4_noise_clock() != 0 { (UNIT + self.counts.unit) as f64 / (2 * UNIT) as f64 } else { 1.0 };
                    self.target_ms = if self.held.is_none() { soft_ms as f64 * scale } else { f64::MAX };
                    if self.time_is_up(soft_ms as f64 * scale) || self.over {
                        break;
                    }
                }
                stride = f_r3_stride() != 0 && depth >= 8 && self.calm >= 6 && self.one_look && wanted == 1;
                if limits.soft_nodes.or(self.px.soft).is_some_and(|n| self.nodes >= n) {
                    break;
                }
                if let Some(s) = limits.settle {
                    let k = s.iterations.min(15) as usize;
                    recent[depth as usize & 15] = score;
                    if self.nodes >= s.min_nodes && self.settled >= k as i32 {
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
            h.past.clone_from(&main.past);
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
            table.iter_mut().for_each(|e| *e = ((next() % (2 * HIST_MAX as u64 + 1)) as i32 - HIST_MAX) as i16);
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

    /// The key of `f_v3_heavy` follows rooks and queens and nothing else.
    #[test]
    fn the_heavy_key_is_of_rooks_and_queens() {
        crate::tests::init();
        let key = |fen: &str| heavy_hash(&Position::from_fen(fen).unwrap());
        let one = key("r2qk2r/pp3ppp/2n1bn2/8/8/2N1BN2/PP3PPP/R2QK2R w - - 0 1");
        assert_eq!(one, key("r2q3r/p4kpp/2n2n2/8/2b5/2N1BN2/PP3PKP/R2Q3R b - - 5 9"));
        assert_ne!(one, key("r2qk1r1/pp3ppp/2n1bn2/8/8/2N1BN2/PP3PPP/R2QK2R w - - 0 1"));
        assert_ne!(one, key("r3k2r/pp3ppp/2n1bn2/8/8/2N1BN2/PP3PPP/R2QK2R w - - 0 1"));
        assert_eq!(key("4k3/pp4pp/2n5/8/8/2B5/PP4PP/4K3 w - - 0 1"), 0);
    }

    /// What our own games correct in the evaluation is the same with colours
    /// swapped, turns with the side to move but for the tempo, and stays clear of
    /// mate scores.
    #[test]
    fn results_speak_for_both_sides_alike() {
        crate::tests::init();
        // The board upside down, colours and side to move swapped.
        let swapped = |pos: &Position| {
            let fen = pos.fen();
            let part: Vec<&str> = fen.split(' ').collect();
            let other = |s: &str| -> String {
                s.chars().map(|c| if c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect()
            };
            let board = part[0].split('/').rev().map(other).collect::<Vec<_>>().join("/");
            Position::from_fen(&format!("{board} {} - - 0 1", if part[1] == "w" { "b" } else { "w" })).unwrap()
        };
        let top = MATE_IN_MAX - 1;
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let (mut up, mut scaled) = ([0; 3], 0);
        for _ in 0..400 {
            let mut pos = Position::startpos();
            for _ in 0..200 {
                let legal = pos.legal_moves();
                if legal.len == 0 {
                    break;
                }
                let twin = swapped(&pos);
                let mut waits = pos;
                waits.stm ^= 1;
                for on in 0..8 {
                    let (tempo, exchange, lead) = (on & 1 != 0, on & 2 != 0, on & 4 != 0);
                    for value in [-top, -400, -37, 0, 1, 250, top] {
                        let now = by_results(&pos, value, tempo, exchange, lead);
                        assert_eq!(now, by_results(&twin, value, tempo, exchange, lead), "{on} {value} {}", pos.fen());
                        assert!(now.abs() < MATE_IN_MAX);
                        if value.abs() < top {
                            let turned = by_results(&waits, -value, tempo, exchange, lead);
                            assert_eq!(now + turned, -2 * TEMPO_LESS * tempo as i32, "{on} {value} {}", pos.fen());
                        }
                        if on == 0 {
                            assert_eq!(now, value);
                        }
                    }
                }
                up[(exchange_up(&pos) + 1) as usize] += 1;
                scaled += (lead_worth(&pos) != 1024) as usize;
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                pos.make(legal.get(seed as usize % legal.len));
            }
        }
        assert!(up.iter().all(|&n| n > 100) && scaled > 1000, "{up:?} {scaled}");
    }

    /// The exchange is a rook for one minor piece and nothing else, and a lead is
    /// weighed by queens, passed pawns and wings.
    #[test]
    fn results_know_the_exchange_and_the_lead() {
        crate::tests::init();
        let at = |fen: &str| Position::from_fen(fen).unwrap();
        for (fen, up) in [
            ("4k3/pp6/8/8/8/8/PP6/R3K1n1 w - - 0 1", 1),
            ("4k3/pp6/8/8/8/8/PP6/R3K1n1 b - - 0 1", -1),
            ("r2qk3/8/8/8/8/8/PPPP4/B2QK3 b - - 0 1", 1),
            ("r3k3/r7/8/8/8/8/8/RN2K3 w - - 0 1", -1),
            ("4k1b1/8/8/8/8/8/8/R3K1n1 w - - 0 1", 0),
            ("4k3/8/8/8/8/8/8/R3K3 w - - 0 1", 0),
            ("q3k3/8/8/8/8/8/8/R3K1n1 w - - 0 1", 0),
            ("4k1b1/8/8/8/8/8/8/RR2K1n1 w - - 0 1", 0),
        ] {
            assert_eq!(exchange_up(&at(fen)), up, "{fen}");
            assert_eq!(by_results(&at(fen), 100, false, true, false), 100 + EXCHANGE_MORE * up, "{fen}");
            assert_eq!(by_results(&at(fen), 100, true, false, false), 100 - TEMPO_LESS, "{fen}");
        }
        // Eight men, queens off: pawns on both wings, on one, and a passed pawn
        // of each side there.
        assert_eq!(lead_worth(&at("4k2r/p6p/8/8/8/8/P6P/4K2R w - - 0 1")), LEAD_BASE[1] + LEAD_QUEENS_OFF);
        assert_eq!(lead_worth(&at("4k2r/6pp/8/8/8/8/6PP/4K2R w - - 0 1")), LEAD_BASE[1] + LEAD_QUEENS_OFF + LEAD_ONE_WING);
        assert_eq!(
            lead_worth(&at("4k2q/5p1p/8/8/8/8/5P1P/4K2Q w - - 0 1")) - lead_worth(&at("4k2q/5p2/8/8/8/8/5P1P/4K2Q w - - 0 1")),
            LEAD_PASSED
        );
    }

    /// The kinds of position whose size is changed: each is found, neighbours are
    /// not, and a score keeps its side and stays below mate.
    #[test]
    fn sizes_change_by_kind_and_never_sides() {
        crate::tests::init();
        const ALL: u32 = 7;
        for (fen, kinds) in [
            ("4k3/pp6/8/8/8/8/PP3P2/4K3 w - - 0 1", KIND_PAWNS),
            ("4k3/8/8/8/8/8/PP3P2/4K3 w - - 0 1", 0),
            ("4k3/P6p/8/8/8/8/7P/R3K2r w - - 0 1", KIND_SEVENTH),
            ("4k3/7p/8/8/8/8/p6P/4K3 w - - 0 1", KIND_PAWNS | KIND_SEVENTH),
            ("4k3/p6p/8/8/8/8/P6P/R3K2r w - - 0 1", 0),
            ("q3k3/p7/8/8/8/8/P7/Q3K3 w - - 0 1", 0),
            ("4k1n1/p7/8/8/8/8/P7/BN2K3 w - - 0 1", KIND_MINORS),
            ("4k1n1/p7/8/8/8/8/P7/1N2K3 w - - 0 1", 0),
            ("4k3/p7/8/8/8/8/P7/BN2K3 w - - 0 1", 0),
            ("r3k1n1/p7/8/8/8/8/P7/RN2K1N1 w - - 0 1", 0),
        ] {
            let pos = Position::from_fen(fen).unwrap();
            for asked in 0..=ALL {
                assert_eq!(kinds_of(&pos, asked), kinds & asked, "{fen}");
                for value in [-MATE_IN_MAX + 1, -700, -1, 0, 1, 90, MATE_IN_MAX - 1] {
                    let now = resized(&pos, value, asked);
                    assert!(now * value >= 0 && now.abs() < MATE_IN_MAX, "{fen} {value} {now}");
                    assert!(kinds & asked != 0 || now == value, "{fen} {value} {now}");
                    let mut waits = pos;
                    waits.stm ^= 1;
                    assert_eq!(resized(&waits, -value, asked), -now, "{fen} {value}");
                }
            }
        }
    }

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

    /// A man that guards two things at once is seen, one with help is not.
    #[test]
    fn guards_with_two_duties_are_found() {
        crate::tests::init();
        for (fen, found) in [
            // The knight taken was the only guard of the bishop on e5.
            ("6k1/8/2n5/1B2b3/8/8/8/4R1K1 w - - 0 1", true),
            // A pawn guards that bishop too.
            ("6k1/8/2np4/1B2b3/8/8/8/4R1K1 w - - 0 1", false),
            // Only the pawn on b7 can take back, and it guards a6 against the rook.
            ("6k1/1p6/b1np4/1B2b3/8/8/8/R3R1K1 w - - 0 1", true),
            ("6k1/1p6/b1np4/1B2b3/8/8/8/4R1K1 w - - 0 1", false),
        ] {
            let pos = Position::from_fen(fen).unwrap();
            let mv = pos.parse_move("b5c6").unwrap();
            let mut next = pos;
            next.make(mv);
            assert_eq!(overburdened(&pos, &next, mv), found, "{fen}");
        }
    }

    /// Quiets are put forward for saving a piece only if something attacks it now
    /// and does not reach it where it goes, seen without the piece itself.
    #[cfg(feature = "tune")]
    #[test]
    fn a_saved_piece_was_attacked_and_is_safe() {
        crate::tests::init();
        // The rook on d4 is attacked along the file, the knight on h1 by nothing.
        let pos = Position::from_fen("3r3k/8/8/8/3R4/8/8/K6N w - - 0 1").unwrap();
        let w = Worker::new(0, Shared::new(1, 1));
        let at = w.lookup(&pos, 0);
        let lifted = |rule: &str, taken: u64| {
            crate::params::set(rule, 1);
            let mut picker = Picker::new(Move::NONE, Move::NONE, false);
            picker.hints.taken = taken;
            picker.generate_quiets(&pos, &w, Some(&at));
            crate::params::set(rule, 0);
            ["d4a4", "d4d1", "h1g3"].map(|m| picker.was_lifted(pos.parse_move(m).unwrap()))
        };
        assert_eq!(lifted("f_o_loose", 0), [true, true, false]);
        assert_eq!(lifted("f_o_loose_line", 0), [true, false, false]);
        let (rook, knight) = (bit(27), bit(7));
        assert_eq!(lifted("f_o_answer", rook | knight), [true, true, true]);
        assert_eq!(lifted("f_o_answer_hit", rook | knight), [true, true, false]);
    }

    /// A queen attacked by a bishop saves itself beside its line, not on it.
    #[cfg(feature = "tune")]
    #[test]
    fn a_queen_does_not_escape_along_the_line() {
        crate::tests::init();
        let pos = Position::from_fen("r2q2nr/1pp1k3/2npb2b/3QPp1B/p4P2/2N4N/PPP2PPP/R3K2R w KQ - 2 9").unwrap();
        let saved = || {
            let danger = Danger::new(&pos);
            ["d5c4", "d5d2", "d5d3"].map(|m| pos.parse_move(m).unwrap()).map(|m| danger.stake(QUEEN, m.from(), m.to()) > 0)
        };
        assert_eq!(saved(), [true; 3]);
        crate::params::set("f_r2_queen_line", 1);
        let on = saved();
        crate::params::set("f_r2_queen_line", 0);
        assert_eq!(on, [false, true, true]);
    }

    /// 1. g4 Nf6: the knight guards e7 no more. Its own square it never guarded.
    #[cfg(feature = "tune")]
    #[test]
    fn a_man_lets_go_what_it_guarded_not_itself() {
        crate::tests::init();
        let mut pos = Position::startpos();
        pos.make(pos.parse_move("g2g4").unwrap());
        let reply = pos.parse_move("g8f6").unwrap();
        pos.make(reply);
        let danger = Danger::new(&pos);
        let let_go = || Answers::new(&pos, reply, &danger).let_go;
        let (e7, f6, h6) = (bit(52), bit(45), bit(47));
        assert_eq!(let_go(), e7 | f6 | h6);
        crate::params::set("f_l_let_go_only", 1);
        let only = let_go();
        crate::params::set("f_l_let_go_only", 0);
        assert_eq!(only, e7 | h6);
    }

    /// A reply that is not known, or known for the first time, is no change of
    /// the reply: only another one after it is.
    #[test]
    fn an_unknown_reply_is_no_change() {
        let (a, b) = (Move::new(12, 28, QUIET), Move::new(11, 27, QUIET));
        let (mut last, mut times) = (Move::NONE, 0);
        let mut look = |reply: Move| {
            times = times_served(last, times, reply);
            last = reply;
            spared_by_reply(last, times)
        };
        assert_eq!([Move::NONE, Move::NONE, a, a, a, a, a, a].map(&mut look), [0, 0, 0, 0, 0, 0, 150, 150]);
        assert_eq!([b, a, a, a, a, a].map(&mut look), [-450, -450, -300, -150, 0, 150]);
        assert_eq!([Move::NONE, b].map(&mut look), [0, 0]);
    }

    /// The dearest moves are kept in order, however they come in, cheaper ones drop
    /// out at the end, and the best move is no rival.
    #[test]
    fn rivals_are_the_dearest_ten() {
        let mv = |n: u64| Move::new(n as usize, 63, QUIET);
        let mut rivals = Rivals::new(1);
        for n in [3, 12, 7, 1, 9, 5, 11, 2, 8, 10, 4, 6] {
            rivals.insert(mv(n), n * 100);
        }
        let ten = |from: [u64; 10]| from.map(mv);
        assert!(rivals.beside(mv(20)).moves[..10] == ten([12, 11, 10, 9, 8, 7, 6, 5, 4, 3]));
        assert!(rivals.beside(mv(11)).moves[..10] == ten([12, 10, 9, 8, 7, 6, 5, 4, 3, 2]));
        assert!(rivals.beside(mv(11)).moves[10].is_none());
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
        w.singular(&pos, &entry, 0, 8, 2, true, false);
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
        w.learn_correction(&white, 6, 100, 8, 256);
        assert!(w.correction(&white, 6) > 0 && w.correction(&black, 6) == 0);
        w.learn_correction(&black, 6, -100, 8, 256);
        assert!(w.correction(&white, 6) > 0 && w.correction(&black, 6) < 0);
        let mut late = white;
        late.halfmove = 90;
        for raw in [-400, 400] {
            assert_eq!(w.adjusted(&white, raw, 0), raw);
            assert!(w.adjusted(&late, raw, 0).abs() < 400);
        }
    }
}
