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

use crate::attacks::{
    between, bishop_attacks, king_attacks, knight_attacks, pawn_attacks, piece_attacks, rook_attacks,
};
use crate::eval;
use crate::hanging::Hanging;
use crate::machine::Crew;
use crate::nnue::{self, Accumulators, Nearby, Network};
use crate::params::*;
use crate::position::{Position, SEE_VALUE};
use crate::tt::*;
use crate::types::*;
use std::mem::MaybeUninit;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicI16, Ordering::Relaxed};
#[cfg(not(single))]
pub use std::time::Instant;
#[cfg(single)]
pub use crate::single::{Instant, go};

/// Nodes between two looks at the clock. The old processors that need a host
/// of their own may take a second for 1,024.
const CHECK_NODES: u64 = if cfg!(any(feature = "hosted", feature = "console")) { 64 } else { 1024 };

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
/// By men on the board (2-5, 6-9, .. 30-32), in 1/200: what a score of the
/// network is worth more or less than its number, by the results of games of
/// our 1,024 wide networks at 10+0.1 (logistic fit of result to score).
/// (Like idea: Stockfish, PlentyChess, Stormphrax, Integral, Hobbes, Clover,
/// Pawnocchio, Viridithas, Coda, Cinder.)
const WORTH_BY_MEN: [i32; 8] = [-50, -32, -17, -10, -2, 8, 14, 21];
const PAWN_HIST: usize = 512;
/// And with `f_dr_rows`.
const PAWN_HIST_MORE: usize = 8192;

/// Rows of the pawn history in use.
#[inline(always)]
fn pawn_rows() -> usize {
    if f_dr_rows() != 0 { PAWN_HIST_MORE } else { PAWN_HIST }
}
/// Pawn structures whose taught moves are remembered one by one.
const SHEETS: usize = 8192;
/// Plies from the root with a quiet history of their own.
const LOW_PLIES: usize = 4;
/// Iterations whose scores tell the time management how far the score travels.
const TRAVEL: usize = 6;
/// Least depth at which the first thread borrows a ply: it takes a helper's
/// result that lacks one for its own, for searching on confirms it in 98 of 100
/// deep nodes. What rests on such a result goes into the hash table a ply
/// less deep, as it was tested, so that the threads cannot talk each other into a
/// depth that none has searched. (Like idea: Coda, Cinder, Ethereal.)
const BORROWS: i32 = 8;
/// Answers of `Worker::singular` that several threads keep in common. Its tests
/// take a seventh of all nodes, other threads have made four in ten of them
/// already, and the answer is the one result that never reaches the hash table.
/// (Like idea: older Stockfish.)
const TOLD: usize = 1 << 18;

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

/// Effort a late move is spared before any fact about it is known,
/// [is_quiet][depth][move number], in 1/1024 ply. (At most 14 plies
/// within the bounds of the constants; 16 bits hold 31 and keep the table small.)
static SPARE: [[[AtomicI16; 64]; 64]; 2] = [const { [const { [const { AtomicI16::new(0) }; 64] }; 64] }; 2];

/// Fill the reduction table. Must run once at startup, and again whenever
/// a tuning parameter changes.
pub fn init_tables() {
    let shape = [(eff_noisy_base(), eff_noisy_div()), (eff_quiet_base(), eff_quiet_div())];
    for (quiet, (base, div)) in shape.into_iter().enumerate() {
        for d in 1..64 {
            for m in 1..64 {
                let plies = base as f64 / 100.0 + (d as f64).ln() * (m as f64).ln() * 100.0 / div as f64;
                SPARE[quiet][d][m].store((plies * PLY as f64) as i16, Relaxed);
            }
        }
    }
}

#[inline(always)]
fn spare(quiet: bool, depth: i32, number: usize) -> i32 {
    SPARE[quiet as usize][depth.min(63) as usize][number.min(63)].load(Relaxed) as i32
}

/// What a late look is spared while one reply goes on refuting every move, and what it is given
/// when there have been two and this is not so, in 1/1024 ply.
const SAME_REPLY: i32 = PLY / 2;

/// Whole plies of an effort, to the nearest.
#[inline(always)]
fn plies(effort: i32) -> i32 {
    (effort + 512) >> 10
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

/// What `f_s7_loud_out` gives back by plies left, the last for eight and more, in 1/1024 ply. (Counted
/// at 100,000 and 400,000 nodes a move: with it as many late quiets are left out as before.)
const LOUDER: [i32; 9] = [0, 0, 180, 515, 815, 1005, 1145, 1230, 1310];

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
    (small(path_one()) * swing.clamp(-LIMIT, LIMIT) + small(path_two()) * trend.clamp(-LIMIT, LIMIT)) / 128
}

/// The weight of a fact, or nothing with `f_no_small_facts`. It is asked for the 18
/// of the 25 weights in the last section of the search's constants (`params.rs`, where
/// 0 does nothing) that the tunes have left no further from 0 than one of their steps.
#[inline(always)]
fn small(weight: i32) -> i32 {
    if f_no_small_facts() != 0 { 0 } else { weight }
}

#[inline(always)]
fn men(pos: &Position) -> i32 {
    pos.occ().count_ones() as i32 - MEN
}

#[inline(always)]
fn place(number: i32) -> i32 {
    if number > 0 { number.min(16) - PLACE } else { 0 }
}

/// The place in `Shared::told` for a test of `mv`, and what marks it.
#[inline(always)]
fn told_at(pos: &Position, mv: Move) -> (usize, u64) {
    let key = pos.table_key() ^ (mv.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (key as usize % TOLD, key >> 32 << 32)
}

/// What a test of thread `id` found that looked `look` plies deep (1 to 255): the
/// others reach `score`, and the move stands alone if that is below `bar`.
#[inline(always)]
fn answer(mark: u64, id: usize, bar: i32, look: i32, score: i32) -> u64 {
    mark | (id as u64 & 127) << 25 | ((score < bar) as u64) << 24 | (score as i16 as u16 as u64) << 8 | look.min(255) as u64
}

/// The score in a kept answer if it says which side of today's `bar` the
/// others are on, and from a look at least as deep as today's. One of another
/// thread may lack a ply if it says "not alone" and the others stay below
/// `beta`: then it only steers how deep to search, and no score rests on it.
/// (A new test says the same in 94 cases of 100, as often as "alone" does at
/// one depth.) A thread's own answer never stands for a deeper test of its own.
#[inline(always)]
fn answers(known: u64, mark: u64, id: usize, bar: i32, beta: i32, look: i32) -> Option<i32> {
    let (score, alone, then) = ((known >> 8) as i16 as i32, known >> 24 & 1 != 0, (known & 255) as i32);
    let another = known >> 25 & 127 != id as u64 & 127;
    let lacks = (another && !alone && score < beta) as i32;
    let holds = then + lacks >= look && if alone { score < bar } else { score >= bar };
    (known >> 32 << 32 == mark && then != 0 && holds).then_some(score)
}

/// State shared by all search threads.
pub struct Shared {
    pub tt: TT,
    pub stop: AtomicBool,
    /// Every thread writes its own, a thousand times a second at the most, so
    /// that they may share cache lines.
    pub nodes: Vec<AtomicU64>,
    /// When the opponent played the move a `Limits::ponder` search expects.
    pub hit: Mutex<Option<Instant>>,
    /// Where the threads belong.
    pub crew: Crew,
    /// A copy of the network for every place of the crew.
    networks: Vec<Mutex<Nearby>>,
    /// What the tests of hash moves have found (`answer`): 32 bits of the
    /// position and the move, the thread that asked, whether the move stood
    /// alone, the score of the others and the depth of the look, in one number, so
    /// that no answer is ever half one thread's and half another's. Empty for
    /// one thread.
    told: Vec<AtomicU64>,
}

impl Shared {
    pub fn new(hash_mb: usize, threads: usize) -> Arc<Shared> {
        Shared::with(hash_mb, Crew::new(threads))
    }
    fn with(hash_mb: usize, crew: Crew) -> Arc<Shared> {
        Arc::new(Shared {
            tt: TT::on(crew.clone(), hash_mb),
            stop: AtomicBool::new(false),
            nodes: (0..crew.threads()).map(|_| AtomicU64::new(0)).collect(),
            hit: Mutex::new(None),
            networks: (0..crew.places()).map(|_| Mutex::default()).collect(),
            told: (0..if crew.threads() > 1 { TOLD } else { 0 }).map(|_| AtomicU64::new(0)).collect(),
            crew,
        })
    }
    /// The active network, or the copy at the place of this thread.
    fn network(&self, thread: usize) -> Option<&'static Network> {
        match self.networks.get(self.crew.place(thread)) {
            None => nnue::network(),
            Some(copy) => copy.lock().unwrap().network(),
        }
    }
    /// Give the copies of the network back. No search may be running.
    pub fn forget_networks(&self) {
        for copy in &self.networks {
            copy.lock().unwrap().forget();
        }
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
    /// looks) and a hard cap. The usual ones are changed by what the moves
    /// that will probably come are likely to need, with so many `men` on the
    /// board; the most that a move may take off the clock stays.
    #[cold]
    pub fn budget(&self, stm: usize, men: u32) -> Option<(u64, u64)> {
        let clock = self.time[stm]?;
        let cost = self.gui_cost;
        // Every move up to the control loses the overhead, not only this
        // one. A quarter of the clock is left to think with, or less if the
        // loss is measured and not only an option.
        let moves = self.movestogo.map_or(1, |m| m.clamp(1, 40));
        let lost = self.overhead.max(cost) * moves;
        let soft = tm_soft() as u64;
        let (t, base, soft, hard, most, share) = if let Some(mtg) = self.movestogo {
            let most = if cost + self.reserve > 0 { clock - clock / 16 } else { self.overhead.max(clock * 3 / 4) };
            let t = clock.saturating_sub((lost + self.reserve).min(most)).max(1);
            // Moves take a little over their share on average, so the clock
            // is shared among two more than are left. And a run of long
            // searches must not starve the last moves before the control: a
            // tighter hard stop.
            let base = t / (mtg.clamp(1, 40) + 2) + self.inc[stm];
            (t, base, soft * 6 / 5, base * 3, t / 2, portion(men, mtg))
        } else {
            let t = clock.saturating_sub(lost).max(1);
            // What the GUI takes of the increment is not ours to spend, and what
            // it takes beyond that is kept back for the next 60 moves. The clock
            // settles where the first term pays for the rest of the increment,
            // so above the reserve; below it the moves get shorter.
            let gain = self.inc[stm].saturating_sub(cost);
            let kept = self.reserve + 60 * cost.saturating_sub(self.inc[stm]);
            let free = t as i64 - kept as i64;
            // A busy machine stalls for half a second now and then, and the
            // first time nothing is measured yet. So no move takes the clock
            // below one and a half increments, or a second without any (and
            // the overhead). Near that the moves get shorter, below it they
            // leave a part of the increment. What is measured counts for it.
            let hand = if gain > 0 { gain as i64 * 3 / 2 } else { 1000 };
            let hand = (hand - self.reserve as i64).max(0);
            let base = ((free / 22).min((free - hand) / 11) + gain as i64 * 3 / 4).max(t as i64 / 176) as u64;
            let share = planned(men, free as f64, gain as f64, (base * soft) as f64 / 100.0);
            (t, base, soft, base * 4, (t * 6 / 10).min(base.max((free - hand).max(0) as u64)), share)
        };
        let (mut plan, mut hard) = ((base * soft / 100).min(t), hard.min(most));
        if share != 1.0 {
            plan = ((plan as f64 * share) as u64).min(t);
            hard = ((hard as f64 * share.max(1.0)) as u64).min(most);
        }
        Some((plan, hard.max(1)))
    }
}

/// What a search takes of its target on average by the men on the board, from
/// 2,040 games of 0.3.1 against 0.3.0: 1.11 with all of them, .73 with
/// sixteen, .55 with eight. Few men mean calm or decided games, and there the
/// stopping rule ends a search early.
fn taken(men: f64) -> f64 {
    (men + tm_taken_men() as f64) / tm_taken_div() as f64
}

/// The game goes on after a move with so many men. In our own games it ends
/// the sooner the fewer are left, once there are less than `tm_end_men`.
fn goes_on(men: f64) -> f64 {
    1.0 - (tm_end_men() as f64 - men).max(0.0) / tm_end_div() as f64
}

/// The share of the men that a move leaves on the board: in our own games it
/// takes off a fortieth.
fn fall() -> f64 {
    tm_men_kept() as f64 / 1000.0
}

/// Without moves to go the clock is planned over the moves that will probably
/// come: the target that, asked for from now on by every move, spends what is
/// `free` and the increments still to come by the time the game will probably
/// end, as a factor on the `usual` one. Each later move counts by the chance
/// that it is played and by what it will take of its target: the later ones
/// leave a third to a half of theirs, so today's may ask for it. The bounds are
/// for the games that last much longer than most: these have nothing to live on
/// without an increment (one as short as the app's own delays counts as none).
/// (Like idea: Stockfish 2 to 11, Triumviratus, Coda, Caissa, Cinder.)
fn planned(men: u32, free: f64, gain: f64, usual: f64) -> f64 {
    let (mut then, mut chance) = (men as f64, 1.0);
    let (mut moves, mut targets) = (0.0, 1.0);
    for _ in 0..tm_horizon() {
        chance *= goes_on(then);
        // The kings stay.
        then = (then * fall()).max(2.0);
        moves += chance;
        targets += chance * taken(then);
    }
    let most = if gain >= tm_plan_inc() as f64 { tm_plan_most() } else { tm_plan_bare() };
    ((free + gain * moves) / targets / usual.max(1.0)).clamp(tm_plan_least() as f64 / 100.0, most as f64 / 100.0)
}

/// With `to_go` moves before the control, what this one may take, as a factor
/// on its even share. More for one move is less for the rest of the period, so
/// it is given only a part (`tm_ahead`, half) of what the later ones will leave
/// of their targets; the other part is for the last moves, and what they leave
/// is there after the control.
fn portion(men: u32, to_go: u64) -> f64 {
    let moves = to_go.clamp(1, 40) as i32;
    let ahead = tm_ahead() as f64 / 100.0;
    let mut rest = 1.0;
    for n in 1..moves {
        rest += (1.0 - ahead + ahead * taken(men as f64 * fall().powi(n))).min(1.0);
    }
    // The two are the moves that `budget` keeps to spare.
    (moves + 2) as f64 / (rest + 2.0)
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
    /// The node may be cut only by a move, not by passing or by its evaluation.
    must_move: bool,
    /// Searched again at its whole depth or a ply deeper, as the node did not answer as
    /// expected (`f_dr_broken`, `f_dr_surprise`, `f_dl_again`, `f_dl_again_two`). Told to the
    /// next search of this ply alone.
    whole: bool,
    /// The last answer from this ply comes from a second search of its node, or rests on
    /// a reply that does (`f_dr_surprise`).
    again: bool,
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
    /// What the rounding above left for the node at this ply, in 1/1024 ply (`f_v_carry`).
    carried: i32,
    /// Number of the move at this ply in its node (0 when ProbCut made it).
    number: i32,
    /// The node is or was on a principal variation. (Like idea: Stockfish.)
    former_pv: bool,
    /// Row of the pawn history for the moves of this node.
    pawns: usize,
    /// The move that gave the last search of this node its beta cutoff, if a move did
    /// (kept for `f_same_reply` only).
    reply: Move,
    /// Number of the move that gave the last search of this node its beta cutoff, 0 if none
    /// did (kept for `f_d3_hard_won` only).
    refuted_at: i32,
    /// Hash of the pawns of this node (`f_dr_new`).
    pawn_hash: u64,
    /// Plies that the nodes on the path to this one, and this one, took off
    /// their own depth, less those they gave back (`f_dr_lost`).
    lost: i32,
}

const EMPTY_STACK: Stack = Stack {
    static_eval: NO_SCORE,
    mv: Move::NONE,
    excluded: Move::NONE,
    must_move: false,
    whole: false,
    again: false,
    cont: CONT_NONE,
    extended: 0,
    threats: 0,
    cutoffs: 0,
    spared: 0,
    carried: 0,
    number: 0,
    former_pv: false,
    pawns: 0,
    reply: Move::NONE,
    refuted_at: 0,
    pawn_hash: 0,
    lost: 0,
};

pub struct SearchResult {
    pub best: Move,
    /// The reply expected to it, if one is known.
    pub ponder: Move,
    pub score: i32,
    pub depth: i32,
    pub nodes: u64,
}

/// Positions drawn by lot from those the search evaluates (`datagen
/// leafstart`): a reservoir, in which every evaluation since `start` has the
/// same chance to be, however many there were. The evaluations up to the next
/// one taken are counted down, so off it costs one test each.
#[derive(Default)]
pub struct LeafLot {
    /// Evaluations until one is taken; 0 while nothing is drawn.
    left: u64,
    /// `left` while drawing pauses.
    paused: u64,
    /// The largest of the lots that got the positions in here their place.
    bar: f64,
    rng: u64,
    /// Each with the plies played before it, in the game and the search.
    taken: Vec<(Position, usize)>,
}

impl LeafLot {
    /// How many positions it holds.
    pub const SIZE: usize = 12;

    /// Forget what was drawn, and draw from the next evaluation on, once
    /// `resume` is called.
    pub fn start(&mut self, seed: u64) {
        (self.left, self.paused, self.bar, self.rng) = (0, 1, 1.0, seed | 1);
        self.taken.clear();
    }

    pub fn pause(&mut self) {
        self.paused = std::mem::take(&mut self.left);
    }

    pub fn resume(&mut self) {
        self.left = std::mem::take(&mut self.paused);
    }

    /// Hands over what was drawn and starts anew, paused.
    pub fn take(&mut self) -> Vec<(Position, usize)> {
        let taken = std::mem::take(&mut self.taken);
        self.start(self.rng);
        taken
    }

    fn next(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng >> 11
    }

    /// The logarithm of a lot between 0 and 1.
    fn ln(&mut self) -> f64 {
        ((self.next() + 1) as f64 / (1u64 << 53) as f64).ln()
    }

    #[cold]
    #[inline(never)]
    fn visit(&mut self, pos: &Position, plies: usize) {
        self.left -= 1;
        if self.left > 0 {
            return;
        }
        if self.taken.len() < Self::SIZE {
            self.taken.push((*pos, plies));
            self.left = 1;
            if self.taken.len() < Self::SIZE {
                return;
            }
        } else {
            let place = self.next() as usize % Self::SIZE;
            self.taken[place] = (*pos, plies);
        }
        // Kim-Hung Li's algorithm L (1994): how many evaluations draw a lot
        // that is not good enough before the next one that is.
        self.bar *= (self.ln() / Self::SIZE as f64).exp();
        self.left = 1 + (self.ln() / (-self.bar).ln_1p()) as u64;
    }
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
    pawn: [i16; PAWN_HIST_MORE * 768],
    /// [previous move's class and piece-to (+1 empty row)][piece-to]
    cont: [i16; (CONT_NONE + 1) * 768],
    /// [table][side][hash]
    corr: Corrections,
    /// [pawn hash] (`f_dr_new`)
    sheets: [Sheet; SHEETS],
}

/// One pawn structure's own sheet: which quiet moves, [piece][to], ever had a
/// lesson under it. A structure that is taught and finds another's sheet in
/// its place starts a new one.
#[derive(Clone, Copy)]
#[repr(align(64))]
struct Sheet {
    pawns: u64,
    taught: [u64; 12],
}

#[cfg(not(feature = "console"))]
type Corrections = [i16; CORR_TABLES * 2 * CORR_SIZE];
/// Apart from the rest: the first PSP has the room, but not in one piece.
#[cfg(feature = "console")]
type Corrections = Box<[i16]>;

impl Histories {
    /// A quiet move had a lesson under these pawns.
    #[inline(always)]
    fn tick(&mut self, pawns: u64, piece_to: usize) {
        let sheet = &mut self.sheets[pawns as usize % SHEETS];
        if sheet.pawns != pawns {
            *sheet = Sheet { pawns, taught: [0; 12] };
        }
        sheet.taught[piece_to / 64] |= 1 << (piece_to % 64);
    }

    /// Whether it never had one, as far as is remembered.
    #[inline(always)]
    fn new_here(&self, pawns: u64, piece_to: usize) -> bool {
        let sheet = &self.sheets[pawns as usize % SHEETS];
        sheet.pawns != pawns || sheet.taught[piece_to / 64] >> (piece_to % 64) & 1 == 0
    }

    fn new() -> Own<Histories> {
        let layout = std::alloc::Layout::new::<Histories>();
        // SAFETY: all fields are numbers, for which zero bytes are valid, and
        // the memory is from `zeroed`, with the type's own layout.
        unsafe {
            let p = zeroed(layout).cast::<Histories>();
            if p.is_null() {
                std::alloc::handle_alloc_error(layout);
            }
            // A box is the one field for which zeros are not valid.
            #[cfg(feature = "console")]
            (&raw mut (*p).corr).write(vec![0; CORR_TABLES * 2 * CORR_SIZE].into_boxed_slice());
            Own::from_raw(p)
        }
    }
}

/// Kinds of moves that `Leaps` tells apart: piece, square and what is taken. As
/// the kind of a move: there was none.
const LEAPS: usize = 12 * 64 * 8;
const LEAP_GRAIN: i32 = 16;

/// The kind of `mv`, to be made in `pos`.
#[inline(always)]
fn leap(pos: &Position, mv: Move) -> usize {
    (pos.piece_on(mv.from()) * 64 + mv.to()) * 8 + victim(pos, mv)
}

/// How the network's evaluation changes with one kind of move, for its mover, and
/// how far a guess made from that misses on average (1/16 centipawn); and for each
/// ply of the path what the network said there and which kind of move came next.
struct Leaps {
    kinds: Vec<(i32, i32)>,
    raw: [i32; MAX_PLY + 1],
    made: [u16; MAX_PLY + 1],
}

impl Leaps {
    fn new() -> Leaps {
        let kinds = (0..LEAPS).map(|kind| (SEE_VALUE[(kind % 8).min(6)] * LEAP_GRAIN, 60 * LEAP_GRAIN)).collect();
        Leaps { kinds, raw: [NO_SCORE; MAX_PLY + 1], made: [LEAPS as u16; MAX_PLY + 1] }
    }

    /// The network said `raw` at `ply`.
    #[inline(always)]
    fn learn(&mut self, ply: usize, raw: i32) {
        let (before, kind) = (self.raw[ply - 1], self.made[ply - 1] as usize);
        if before == NO_SCORE || kind == LEAPS {
            return;
        }
        let (change, miss) = &mut self.kinds[kind];
        let off = ((-raw - before) * LEAP_GRAIN - *change).clamp(-300 * LEAP_GRAIN, 300 * LEAP_GRAIN);
        *miss += (off.abs() - *miss) / 16;
        *change += off / 16;
    }
}

/// By how much the evaluation must lie above beta for reverse futility: more for
/// every ply, and by the facts of the node. (`rfp_hung` comes on top.)
#[inline(always)]
fn ahead_by(pos: &Position, depth: i32, trend: i32, swing: i32, doubt: i32, quiet_hash: bool, number: i32) -> i32 {
    rfp_margin() * depth + rfp_curve() * depth * depth / 16
        - rfp_better() * (trend > 0) as i32
        - rfp_swing() * (swing > 0) as i32
        + rfp_quiet() * quiet_hash as i32
        + rfp_doubt() * doubt / 64
        - small(rfp_trend()) * (trend.clamp(-128, 128) - RISE) / 128
        + small(rfp_men()) * men(pos) * depth / 64
        - small(rfp_place()) * place(number) / 8
}

/// One thread's part of the search, on pages of its own: what a thread writes
/// at every node shares no cache line with a neighbour's, nor a memory.
#[cfg_attr(not(single), repr(align(4096)))]
pub struct Worker {
    pub id: usize,
    pub sh: Arc<Shared>,
    /// The network to ask, chosen when a search begins.
    net: Option<&'static Network>,
    hist: Own<Histories>,
    stack: [Stack; MAX_PLY + SS + 4],
    nnue: Accumulators,
    /// For `f_e_guess`.
    leaps: Leaps,
    pv: Vec<Move>,
    pv_len: [usize; PV_W + 1],
    /// Hashes of every position before the current one (game, then search path).
    pub keys: Vec<u64>,
    /// The plan, [side][from]: target squares of the quiet moves among the
    /// first `plan_moves` of the last main line, also of the search before.
    plan: [[u64; 64]; 2],
    /// Entries of `keys` before this one lie behind a null move.
    null_floor: usize,
    root_nodes: Vec<u64>,
    pub nodes: u64,
    seldepth: usize,
    root_depth: i32,
    /// What a draw is worth to the side to move at the root.
    draw: i32,
    /// Iterations in a row that ended with the same best move.
    settled: i32,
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
    /// What the clock grants this search by its last iteration, in milliseconds.
    target_ms: f64,
    /// One line is wanted and its score is no label for training: an iteration
    /// may end with a bound.
    bound_will_do: bool,
    /// The time was up at a score above the window.
    over: bool,
    node_limit: u64,
    stopped: bool,
    node_time: u64,
    /// Quiescence has already tried a quiet check on the path to this node:
    /// one is all it gets.
    check_spent: bool,
    /// Where the search went over into quiescence, while that runs (`f_six`).
    entered: usize,
    /// How often the first thread has borrowed a ply (`Worker::honest`): who
    /// compares it before and after a search knows whether that one owes.
    borrowed: u64,
    pub lot: LeafLot,
    /// Scores in the network's own size: the evaluation leaves out what makes
    /// its answer fit the results (`men_share`, `worth_seventh`). For searches
    /// whose scores a network learns: with the factors in the rows it would
    /// learn them, and the engine would multiply by them once more.
    pub own_size: bool,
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

/// The two lowest bits of a history entry whose last lesson was praise, or
/// blame; an entry without a lesson has neither.
const PRAISED: i32 = 3;
const BLAMED: i32 = 1;
/// What the last lesson of an entry adds to it or takes from it once more, in
/// the tables of quiet moves: beside a slow memory a quick one. (Counted at nodes
/// of our own games: which of two moves is the good one was foretold wrongly
/// 0.6 +/- 0.5% less often, in every table the same way.)
const LAST_WORD: i16 = 1300;
/// The same by the two lowest bits of an entry.
static SAID: [i16; 4] = {
    // Then the two bits stay what they are.
    const { assert!(LAST_WORD % 4 == 0) };
    [0, -LAST_WORD, 0, LAST_WORD]
};

/// Move a history entry towards `bonus`: steps shrink as it nears its limit.
/// It remembers whether this lesson was praise.
#[inline(always)]
fn learn(entry: &mut i16, bonus: i32) {
    let b = bonus.clamp(-HIST_MAX, HIST_MAX);
    let v = *entry as i32;
    let taught = v + b - v * b.abs() / HIST_MAX;
    *entry = (taught.min(HIST_MAX - 1) & !3 | if bonus > 0 { PRAISED } else { BLAMED }) as i16;
}

/// An entry as it stands in the tables of quiet moves: with its last lesson heard
/// once more, so that whoever reads it has nothing to work out. Only a
/// lesson takes that off and puts the new one on.
#[inline(always)]
fn aloud(sum: i16) -> i16 {
    sum + SAID[(sum & 3) as usize]
}

/// Such an entry without that: the sum of its lessons.
#[inline(always)]
fn silent(entry: i16) -> i16 {
    entry - SAID[(entry & 3) as usize]
}

/// `learn` for the tables of quiet moves.
#[inline(always)]
fn learn_aloud(entry: &mut i16, bonus: i32) {
    let mut sum = silent(*entry);
    learn(&mut sum, bonus);
    *entry = aloud(sum);
}

/// The same for a lesson from an evaluation. That is no verdict: what a search
/// said last stays the last word.
#[inline(always)]
fn hint(entry: &mut i16, bonus: i32) {
    let mut sum = silent(*entry);
    learn(&mut sum, bonus);
    *entry = aloud(sum & !3 | *entry & 3);
}

/// Of such an entry `percent` stay, and its last word until nothing else is left.
#[inline(always)]
fn wane(entry: &mut i16, percent: i32) {
    let left = (silent(*entry) as i32 * percent / 100) as i16;
    *entry = if left.abs() < 8 { 0 } else { aloud(left & !3 | *entry & 3) };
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

/// Whether the quiet move `mv` does something about `threat`, a move of the
/// opponent: takes its target away or guards it, stands in its way, attacks
/// the piece that makes it, or moves the king.
fn meets(pos: &Position, mv: Move, threat: Move) -> bool {
    let pt = type_of(pos.piece_on(mv.from()));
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
pub struct Danger {
    pub by_any: u64,
    pub threatened: u64,
    /// Per piece type, the squares hit by something cheaper, where such a
    /// piece has something to lose (never for pawns and kings).
    /// (The maps have room for eight types, so that `score_quiets` can read
    /// each into two registers.)
    pub cheaper: [u64; 8],
    checks: [u64; 8],
    /// Per piece type, the squares from which it would attack a dearer piece
    /// and where nothing cheaper attacks it.
    attacks: [u64; 8],
}

impl Danger {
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
    pub fn attacks_dearer(&self, pt: usize, to: usize) -> bool {
        self.attacks[pt] >> to & 1 != 0
    }

    #[inline(always)]
    pub fn gives_check(&self, pt: usize, to: usize) -> bool {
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
const ST_GEN_QUIET: u8 = 3;
const ST_QUIET: u8 = 4;
const ST_BAD_NOISY: u8 = 5;
const ST_DONE: u8 = 6;

/// The picker compares this many keys at a time.
const GROUP: usize = 8;

/// Hands out moves one at a time, most promising first, generating each
/// class only when it is reached: hash move, captures that keep material,
/// quiet moves by history, losing captures.
struct Picker {
    list: MoveList,
    /// Ordering key of each generated move (`set_score`); slots are written
    /// before use.
    keys: [MaybeUninit<i32>; MAX_MOVES + 2 * GROUP],
    cur: usize,
    end: usize,
    bad_end: usize,
    stage: u8,
    tt: Move,
    /// Only captures and promotions (unless in check).
    noisy_only: bool,
    skip_quiets: bool,
    /// Our pieces that something cheaper attacks, and all their attackers.
    alarm: u64,
    /// Our pieces that the replies to the first moves took.
    taken: u64,
    /// Where the quiets lifted for that start and end.
    lifted: [u64; 2],
    /// Key of the best move left, once `upcoming` has looked for it (never the
    /// lowest value, which says that it has not).
    top: i32,
    /// The hash entry of that move was asked for and is probably still near;
    /// and the same of the move handed out last.
    top_asked: bool,
    asked: bool,
}

impl Picker {
    fn new(tt: Move, noisy_only: bool) -> Picker {
        Picker {
            list: MoveList::new(),
            keys: [MaybeUninit::uninit(); MAX_MOVES + 2 * GROUP],
            cur: 0,
            end: 0,
            bad_end: 0,
            stage: ST_HASH,
            tt,
            noisy_only,
            skip_quiets: false,
            alarm: 0,
            taken: 0,
            lifted: [0; 2],
            top: i32::MIN,
            top_asked: false,
            asked: false,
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

    /// End the scored moves `cur..end` with two groups of the lowest value, so
    /// that `best_key` may read whole groups, two at a time.
    #[inline(always)]
    fn seal(&mut self) {
        const { assert!(MAX_MOVES == 256) };
        unsafe { self.keys.as_mut_ptr().add(self.end).cast::<[i32; 2 * GROUP]>().write([i32::MIN; 2 * GROUP]) };
    }

    /// The largest key in `cur..end`. Requires `cur < end`.
    #[inline(always)]
    fn best_key(&self) -> i32 {
        #[cfg(target_feature = "avx2")]
        unsafe {
            use core::arch::x86_64::*;
            let load = |i: usize| _mm256_loadu_si256(self.keys.as_ptr().add(i).cast());
            // Two groups a step: the fewer steps, the seldomer their number is
            // guessed wrong.
            let two = |i: usize| _mm256_max_epi32(load(i), load(i + GROUP));
            let mut top = two(self.cur);
            let mut i = self.cur + 2 * GROUP;
            while i < self.end {
                top = _mm256_max_epi32(top, two(i));
                i += 2 * GROUP;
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
        let key = if self.top != i32::MIN { self.top } else { self.best_key() };
        self.top = i32::MIN;
        self.asked = std::mem::replace(&mut self.top_asked, false);
        debug_assert_eq!(key, self.best_key());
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

    /// The move that comes after the one just handed out, if it is known. The
    /// caller asks for its hash entry.
    #[inline(always)]
    fn upcoming(&mut self) -> Option<Move> {
        let ordered = matches!(self.stage, ST_GOOD_NOISY | ST_QUIET) && self.cur < self.end;
        ordered.then(|| {
            self.top = self.best_key();
            self.top_asked = true;
            self.list.get(MAX_MOVES - 1 - (self.top & 255) as usize)
        })
    }

    /// Order the quiet moves from `start` on by what the histories say of
    /// them and what they risk or threaten.
    #[inline(always)]
    fn score_quiets(&mut self, pos: &Position, w: &Worker, at: &Lookup, start: usize) {
        #[cfg(target_feature = "avx2")]
        unsafe {
            self.score_quiets_avx2(pos, w, at, start);
            if let Some(low) = at.low {
                for i in start..self.list.len {
                    let more = hist_entry(&w.hist.low, low + self.list.get(i).from_to()) * hist_w_low() / 128;
                    // The score stands above the slot's number (`set_score`).
                    *self.keys.get_unchecked_mut(i).assume_init_mut() += more << 8;
                }
            }
        }
        #[cfg(not(target_feature = "avx2"))]
        self.score_quiets_plain(pos, w, at, start);
    }

    /// The rule. `score_quiets_avx2` must be changed with it (a test holds
    /// them together).
    #[cfg_attr(target_feature = "avx2", allow(dead_code))]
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

    /// `score_quiets` without the table of the first plies: the table entries
    /// of every move first, one by one (a gather is slow on many processors),
    /// then the sums for eight moves at a time.
    #[cfg(target_feature = "avx2")]
    #[inline(always)]
    unsafe fn score_quiets_avx2(&mut self, pos: &Position, w: &Worker, at: &Lookup, start: usize) {
        use core::arch::x86_64::*;
        const N: usize = MAX_MOVES + GROUP;
        const { assert!(GROUP == 8) };
        /// Type of each piece code, by byte; the last entry is never asked for.
        const TYPES: [i8; 16] = [0, 1, 2, 3, 4, 5, 0, 1, 2, 3, 4, 5, 0, 0, 0, 0];
        let len = self.list.len;
        // For each move its entries in the main, the pawn and the first two
        // continuation histories; that in the third, and the piece's code.
        let mut four = MaybeUninit::<[[i16; 4]; N]>::uninit();
        let mut last = MaybeUninit::<[[i16; 2]; N]>::uninit();
        let four = four.as_mut_ptr().cast::<[i16; 4]>();
        let last = last.as_mut_ptr().cast::<[i16; 2]>();
        unsafe {
            // What is the same for every move is taken out of the tables and the
            // maps here: the compiler cannot know that the entries written below
            // change none of it, and read all of it again for each move.
            let part = |table: &[i16], from: usize, len: usize| {
                debug_assert!(from + len <= table.len());
                table.as_ptr().add(from)
            };
            let main = part(&w.hist.main, main_index(pos.stm, 0, Move::NONE), 4 * 4096);
            let pawn = part(&w.hist.pawn, at.pawns, 12 * 64);
            let [one, two, three] = at.rows.map(|row| part(&w.hist.cont, row, 12 * 64));
            let (board, moves, by_any) = (pos.board.as_ptr(), self.list.padded(), at.danger.by_any);
            for i in start..len {
                // Says nothing and does nothing, but keeps the compiler from
                // making eight steps of this loop into one, with the numbers
                // taken out of a register and the entries put into one by one.
                std::arch::asm!("", options(nomem, nostack, preserves_flags));
                let m = moves.add(i).read();
                let piece = board.add(m.from()).read() as usize;
                let pt = piece * 64 + m.to();
                let h = four.add(i).cast::<i16>();
                h.write(main.add(main_index(0, by_any, m)).read());
                h.add(1).write(pawn.add(pt).read());
                h.add(2).write(one.add(pt).read());
                h.add(3).write(two.add(pt).read());
                let h = last.add(i).cast::<i16>();
                h.write(three.add(pt).read());
                h.add(1).write(piece as i16);
            }
            // What the last group reads past the last move.
            four.add(len).cast::<[[i16; 4]; GROUP]>().write([[0; 4]; GROUP]);
            last.add(len).cast::<[[i16; 2]; GROUP]>().write([[0; 2]; GROUP]);

            let set = |x: i32| _mm256_set1_epi32(x);
            let (one, zero) = (set(1), _mm256_setzero_si256());
            let types = _mm256_broadcastsi128_si256(_mm_loadu_si128(TYPES.as_ptr().cast()));
            // As in the plain version: value * order_threat() / 32, rounded
            // towards zero, so that the sign can be put on afterwards. Nothing
            // for a pawn, which is never at stake, nor for a king.
            let mut values = [0i32; 8];
            for pt in KNIGHT..=QUEEN {
                values[pt] = SEE_VALUE[pt] * order_threat() / 32;
            }
            let values = _mm256_loadu_si256(values.as_ptr().cast());
            let threatened = _mm256_set1_epi64x(at.danger.threatened as i64);
            let halves = |map: &[u64; 8]| {
                let p = map.as_ptr().cast::<__m256i>();
                (_mm256_loadu_si256(p), _mm256_loadu_si256(p.add(1)))
            };
            // The map of a queen in the place of a pawn's, so that all four
            // that count are in one register.
            let (cheaper, queens) = halves(&at.danger.cheaper);
            let cheaper = _mm256_blend_epi32::<0b11>(cheaper, queens);
            let checks = halves(&at.danger.checks);
            // Queens and kings attack nothing dearer.
            let (attacks, _) = halves(&at.danger.attacks);
            debug_assert!(at.danger.attacks[QUEEN..].iter().all(|&a| a == 0));
            // Weights in pairs, for a multiply-add of 16-bit halves.
            let pair = |a: i32, b: i32| a as u32 as u64 | (b as u64) << 16;
            let weights = pair(hist_w_main(), hist_w_pawn()) | pair(hist_w_one(), hist_w_two()) << 32;
            let weights = _mm256_set1_epi64x(weights as i64);
            let weight_four = set(hist_w_four());

            let mut number = _mm256_sub_epi32(set((MAX_MOVES - 1 - start) as i32), _mm256_setr_epi32(0, 1, 2, 3, 4, 5, 6, 7));
            let mut i = start;
            while i < len {
                let two = |i: usize| _mm256_madd_epi16(_mm256_loadu_si256(four.add(i).cast()), weights);
                let sum = _mm256_permute4x64_epi64::<0b11_01_10_00>(_mm256_hadd_epi32(two(i), two(i + 4)));
                let rest = _mm256_loadu_si256(last.add(i).cast());
                let sum = _mm256_add_epi32(sum, _mm256_madd_epi16(rest, weight_four));
                // / 128, rounded towards zero.
                let below = _mm256_srli_epi32::<25>(_mm256_srai_epi32::<31>(sum));
                let mut s = _mm256_srai_epi32::<7>(_mm256_add_epi32(sum, below));

                let m = _mm256_cvtepu16_epi32(_mm_loadu_si128(moves.add(i).cast()));
                let from = _mm256_and_si256(m, set(63));
                let to = _mm256_and_si256(_mm256_srli_epi32::<6>(m), set(63));
                // (The three bytes above the code are zero, as is type 0.)
                let kind = _mm256_shuffle_epi8(types, _mm256_srli_epi32::<16>(rest));
                // Bit `to` of a map's entry for `kind`: of its twelve 32-bit
                // halves the right one, then the bit. A lookup in one register
                // takes the number of the half modulo eight.
                let half = _mm256_add_epi32(_mm256_add_epi32(kind, kind), _mm256_srli_epi32::<5>(to));
                let upper = _mm256_cmpgt_epi32(half, set(7));
                let at_to = _mm256_and_si256(to, set(31));
                let look = |word: __m256i| _mm256_and_si256(_mm256_srlv_epi32(word, at_to), one);
                let word = _mm256_permutevar8x32_epi32(threatened, _mm256_srli_epi32::<5>(from));
                let leaves = _mm256_and_si256(_mm256_srlv_epi32(word, _mm256_and_si256(from, set(31))), one);
                let enters = look(_mm256_permutevar8x32_epi32(cheaper, half));
                let stake = _mm256_sign_epi32(_mm256_permutevar8x32_epi32(values, kind), _mm256_sub_epi32(leaves, enters));
                s = _mm256_add_epi32(s, stake);
                let low = _mm256_castsi256_ps(_mm256_permutevar8x32_epi32(checks.0, half));
                let high = _mm256_castsi256_ps(_mm256_permutevar8x32_epi32(checks.1, half));
                let check = look(_mm256_castps_si256(_mm256_blendv_ps(low, high, _mm256_castsi256_ps(upper))));
                s = _mm256_add_epi32(s, _mm256_and_si256(_mm256_sub_epi32(zero, check), set(order_check())));
                let attack = look(_mm256_andnot_si256(upper, _mm256_permutevar8x32_epi32(attacks, half)));
                s = _mm256_add_epi32(s, _mm256_and_si256(_mm256_sub_epi32(zero, attack), set(order_attack())));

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
        if !self.noisy_only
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
            // A piece that such a reply took and that is attacked already now
            // may leave earlier. (Those something cheaper attacks have their
            // bonus already.)
            let save = self.taken & at.danger.by_any & !at.danger.threatened;
            if save != 0 {
                for i in start..self.list.len {
                    let m = self.list.get(i);
                    if save >> m.from() & 1 != 0 && at.danger.by_any >> m.to() & 1 == 0 {
                        let worth = SEE_VALUE[type_of(pos.piece_on(m.from()))] * order_threat() / 32 * order_hit() / 128;
                        self.set_score(i, (unsafe { self.keys.get_unchecked(i).assume_init() } >> 8) + worth);
                        self.lifted[0] |= bit(m.from());
                        self.lifted[1] |= bit(m.to());
                    }
                }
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
                }
                ST_GOOD_NOISY => {
                    if self.cur == self.end {
                        self.stage = if self.noisy_only && !pos.in_check() { ST_DONE } else { ST_GEN_QUIET };
                        continue;
                    }
                    let (m, score) = self.pick_best();
                    if m == self.tt {
                        continue;
                    }
                    // Likely to be searched: ask for its hash entry.
                    if !self.asked {
                        w.sh.tt.prefetch(pos.table_key_after(m));
                    }
                    // Captures that lose material wait until after the quiets;
                    // and while something cheaper attacks one of our pieces,
                    // mere exchanges elsewhere wait too: they leave it hanging.
                    let mut least = -score * order_good() / 1024;
                    if self.alarm != 0 && self.alarm & (bit(m.from()) | bit(m.to())) == 0 {
                        least = least.max(1);
                    }
                    if !pos.see_ge(m, least) {
                        self.list.set(self.bad_end, m);
                        self.bad_end += 1;
                        continue;
                    }
                    return Some(m);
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
                    if m == self.tt {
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
            net: sh.network(id),
            sh,
            hist: Histories::new(),
            stack: [EMPTY_STACK; MAX_PLY + SS + 4],
            nnue: Accumulators::new(),
            leaps: Leaps::new(),
            pv: vec![Move::NONE; PV_W * PV_W],
            pv_len: [0; PV_W + 1],
            keys: Vec::with_capacity(1024),
            plan: [[0; 64]; 2],
            null_floor: 0,
            root_nodes: vec![0; 4096],
            nodes: 0,
            seldepth: 0,
            root_depth: 0,
            draw: 0,
            settled: 0,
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
            target_ms: f64::MAX,
            bound_will_do: false,
            over: false,
            node_limit: u64::MAX,
            stopped: false,
            node_time: 0,
            check_spent: false,
            entered: usize::MAX,
            borrowed: 0,
            lot: LeafLot::default(),
            own_size: false,
        }
    }

    /// Forget everything learned (new game).
    pub fn clear(&mut self) {
        self.hist.main.fill(0);
        self.hist.pawn[..pawn_rows() * 768].fill(0);
        self.hist.capt.fill(0);
        self.hist.cont.fill(0);
        self.hist.corr.fill(0);
        if f_dr_new() != 0 {
            self.hist.sheets.fill(Sheet { pawns: 0, taught: [0; 12] });
        }
        self.leaps = Leaps::new();
        self.plan = [[0; 64]; 2];
    }

    pub fn forget_network(&mut self) {
        self.net = None;
        self.nnue.forget_network();
    }

    /// Static evaluation of `pos` (the position at `ply`) for the side to
    /// move: the neural network if one is loaded, otherwise the hand-written
    /// evaluation; a lone king that can be mated has a rule of its own.
    #[inline(always)]
    fn evaluate(&mut self, pos: &Position, ply: usize) -> i32 {
        if self.lot.left != 0 {
            self.lot.visit(pos, self.keys.len());
        }
        if let Some(value) = eval::mating_a_lone_king(pos) {
            return value;
        }
        match self.net {
            Some(net) => {
                let mut value = self.nnue.evaluate(net, pos, ply);
                #[cfg(test)]
                assert_eq!(value, nnue::evaluate_fresh(net, pos), "an accumulator at ply {ply} is not that of {}", pos.fen());
                if self.own_size {
                    return value.clamp(-MATE_IN_MAX + 1, MATE_IN_MAX - 1);
                }
                let group = (pos.occ().count_ones() as usize - 2) / 4;
                value = value * (200 * 128 + WORTH_BY_MEN[group.min(7)] * men_share()) / (200 * 128);
                let seventh = pos.colors[WHITE] & 0xFF << 48 | pos.colors[BLACK] & 0xFF << 8;
                if pos.pieces[PAWN] & seventh != 0 {
                    value = value * worth_seventh() / 1024;
                }
                let value = value.clamp(-MATE_IN_MAX + 1, MATE_IN_MAX - 1);
                if f_e_guess() != 0 && ply > 0 {
                    self.leaps.learn(ply, value);
                }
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
            pawns: (pos.pawn_hash as usize % pawn_rows()) * 768,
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
                learn_aloud(&mut self.hist.cont[row + pt], bonus);
            }
        }
    }

    fn learn_quiet(&mut self, pos: &Position, mv: Move, at: &Lookup, bonus: i32) {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        learn_aloud(&mut self.hist.main[main_index(pos.stm, at.danger.by_any, mv)], bonus);
        learn_aloud(&mut self.hist.pawn[at.pawns + pt], bonus * pawn_rate() / 128);
        if f_dr_new() != 0 {
            self.hist.tick(pos.pawn_hash, pt);
        }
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
            (moves.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - corr_bits())) as usize
        };
        let slot = |table: usize, key: usize| (table * 2 + pos.stm) * CORR_SIZE + (key & ((1 << corr_bits()) - 1));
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
        let step = diff.clamp(-corr_clip(), corr_clip()) * CORR_GRAIN * share / 256;
        let limit = corr_limit() * CORR_GRAIN;
        for slot in self.corr_slots(pos, ply) {
            let e = &mut self.hist.corr[slot];
            *e = (*e as i32 + step - *e as i32 * step.abs() / limit).clamp(-limit, limit) as i16;
        }
    }

    fn check_stop(&mut self) {
        self.sh.nodes[self.id].store(self.nodes, Relaxed);
        #[cfg(single)]
        crate::single::hear(&self.sh);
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
    #[inline(always)]
    fn is_draw(&self, pos: &Position, ply: usize) -> bool {
        // Nothing repeats within three moves of a capture or a pawn's move.
        if pos.halfmove < 4 { pos.is_insufficient_material() } else { self.is_draw_late(pos, ply) }
    }

    fn is_draw_late(&self, pos: &Position, ply: usize) -> bool {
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

    /// What a draw is worth to the side to move at `ply`: a little for or against
    /// it. (Stockfish 3 to 13 had this idea too.)
    #[inline(always)]
    fn drawn(&self, ply: usize) -> i32 {
        if ply & 1 == 0 { self.draw } else { -self.draw }
    }

    /// The score of the node at `ply`, or the draw where a repetition is at hand:
    /// also who asks above the draw is told no less, or it takes its move into
    /// this node for better than it is and tells the hash table so.
    #[inline(always)]
    fn no_less(&self, pos: &Position, ply: usize, score: i32) -> i32 {
        if f_y6_draw_floor() != 0 && score < self.drawn(ply) && self.can_repeat(pos, ply) { self.drawn(ply) } else { score }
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

    /// Whether reverse futility will surely cut the node at `ply`, to be searched
    /// to `depth`, whatever the network says: then a guess of its evaluation, as
    /// `adjusted` gives it. Only for a position the hash table does not hold.
    ///
    /// The guess is what the network said before the move, and what moves of its
    /// kind have changed. Surely means that it lies above the bar by more than
    /// such guesses miss, the more so the deeper the node: a wrong cut costs
    /// more there and saves the same. It is told to no table.
    /// (Several engines ask a second, small network there. Counted by us on
    /// 25 December, "Reverse futility on a guess" in EXPERIMENTS.md.)
    #[inline]
    fn surely_ahead(&self, pos: &Position, beta: i32, depth: i32, ply: usize) -> Option<i32> {
        if ply < 2 {
            return None;
        }
        let (before, kind) = (self.leaps.raw[ply - 1], self.leaps.made[ply - 1] as usize);
        if before == NO_SCORE || kind == LEAPS || pos.pieces[PAWN] == 0 || beta.abs() >= MATE_IN_MAX || depth > prune_depth() {
            return None;
        }
        let (change, miss) = self.leaps.kinds[kind];
        let raw = -(before + change / LEAP_GRAIN);
        let room = miss * (e_guess_errors() + e_guess_deeper() * (depth - 1).min(8)) / (16 * LEAP_GRAIN) + e_guess_room();
        // Most end here, before the corrections are read.
        let least = rfp_margin() * depth + rfp_curve() * depth * depth / 16 - rfp_better() - rfp_swing();
        if raw - room < beta + (least - 64).max(0) {
            return None;
        }
        let correction = self.correction(pos, ply);
        let own = self.adjusted(pos, raw, correction);
        // Everything is reckoned as if the guess were too high by all that `room`
        // allows: a lower evaluation has not improved as much either.
        let low = own - room;
        let previous = &self.stack[ply + SS - 1];
        let swing = if previous.static_eval == NO_SCORE { 0 } else { low + previous.static_eval };
        let two = self.stack[ply + SS - 2].static_eval;
        let two = if two != NO_SCORE { two } else { self.stack[ply + SS - 4].static_eval };
        let trend = if two == NO_SCORE { 1 } else { low - two };
        let lead = low - lean(swing, trend) - beta;
        let margin = ahead_by(pos, depth, trend, swing, correction.abs(), false, previous.number);
        let sure = lead >= margin.max(depth * 4)
            && (lead >= margin + 2 * small(rfp_hung())
                || lead >= margin + small(rfp_hung()) * Danger::new(pos).threatened.count_ones().min(2) as i32);
        sure.then_some(own)
    }

    /// Static evaluation of `next`, reached by the move just played at `ply`
    /// and not in check, for the side that moved, with what the hash table
    /// holds on it. The raw evaluation stays in the table for the search of
    /// that position to find. `beta` is what that search will ask.
    #[inline(always)]
    fn evaluate_after(&mut self, next: &Position, beta: i32, ply: usize) -> (i32, Option<TTEntry>) {
        let entry = self.probe(next, ply + 1);
        let raw = match entry {
            Some(e) if e.eval != NO_SCORE => e.eval,
            _ => {
                if f_e_guess() != 0
                    && entry.is_none()
                    && let Some(own) = self.surely_ahead(next, beta, 1, ply + 1)
                {
                    return (-own, None);
                }
                let raw = self.evaluate(next, ply + 1);
                self.sh.tt.store(next.table_key(), Move::NONE, NO_SCORE, raw, 0, BOUND_NONE, false, ply + 1);
                raw
            }
        };
        (-self.adjusted(next, raw, self.correction(next, ply + 1)), entry)
    }

    /// Tell the node after the move at `ply` what rounding has left for it (`f_v_carry`).
    #[inline(always)]
    fn hand_on(&mut self, ply: usize, rest: i32) {
        if f_v_carry() != 0 {
            self.stack[ply + 1 + SS].carried = rest;
        }
    }

    /// Make `mv` at `ply` in `next`, a copy of `pos`, with the network, the
    /// stack and the caches told about the move. (Given back by value, the new
    /// position was copied a second time.)
    #[inline(always)]
    fn play(&mut self, pos: &Position, next: &mut Position, mv: Move, ply: usize) {
        next.make(mv);
        self.sh.tt.prefetch(next.table_key());
        self.nnue.push(ply + 1, pos, mv);
        self.stack[ply + SS].mv = mv;
        self.stack[ply + SS].cont = cont_row(pos, mv);
        if f_e_guess() != 0 {
            self.leaps.made[ply] = leap(pos, mv) as u16;
        }
        self.prefetch_corr(next, ply + 1);
    }

    /// A quiet check for quiescence once its captures are used up: after a
    /// quiet move, once in a node (`asked`) and once on a path. Checks are what
    /// quiescence misses most, and what costs most. It passes the same tests as
    /// the captures afterwards; `near` says that a quiet move could.
    #[inline(always)]
    fn late_check(&self, pos: &Position, ply: usize, near: bool, asked: &mut bool) -> Option<Move> {
        if !near || pos.in_check() || std::mem::replace(asked, true) {
            return None;
        }
        // (`f_six`: also where a capture of the search led into quiescence.)
        let after_quiet = !self.stack[ply + SS - 1].mv.is_noisy() || f_six() != 0 && ply == self.entered;
        if self.check_spent || !after_quiet {
            return None;
        }
        self.quiet_check(pos, ply)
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
                    let sum = |i: usize| silent(hist_entry(&self.hist.cont, i) as i16) as i32;
                    let said = sum(one + i) + sum(two + i);
                    if said > most {
                        most = said;
                        best = Some(Move::new(from, to, QUIET));
                    }
                }
            }
        }
        best
    }

    fn qsearch(&mut self, pos: &Position, mut alpha: i32, beta: i32, ply: usize) -> i32 {
        self.pv_len[ply] = 0;
        self.nodes += 1;
        if self.nodes % CHECK_NODES == 0 || self.nodes >= self.node_limit {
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

        let entry = self.probe(pos, ply);
        let mut tt_move = Move::NONE;
        let mut former_pv = pv_node;
        if let Some(e) = entry {
            tt_move = e.mv;
            former_pv |= e.pv;
            if !pv_node && pos.halfmove < 90 && e.settles(alpha, beta) {
                return self.no_less(pos, ply, e.score);
            }
            // A real search that came this close to an answer is nearer the
            // truth than quiescence, which is wrong most often near the window.
            if !pv_node && pos.halfmove < 90 && e.depth >= qs_near_depth() && e.score.abs() < MATE_IN_MAX {
                if e.bound == BOUND_LOWER && e.score + qs_near_beta() >= beta {
                    return beta;
                }
                if e.bound == BOUND_UPPER && e.score - qs_near_alpha() <= alpha {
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
            if f_e_guess() != 0 {
                self.leaps.raw[ply] = NO_SCORE;
            }
            best = -INF;
        } else {
            raw_eval = match entry {
                Some(e) if e.eval != NO_SCORE => e.eval,
                _ => self.evaluate(pos, ply),
            };
            let correction = self.correction(pos, ply);
            doubt = correction.abs();
            let own_eval = self.adjusted(pos, raw_eval, correction);
            self.stack[ply + SS].static_eval = own_eval;
            if f_e_guess() != 0 {
                self.leaps.raw[ply] = raw_eval;
            }
            let [two, one] = [2, 1].map(|back| self.stack[ply + SS - back].static_eval);
            let swing = if one == NO_SCORE { 0 } else { own_eval + one };
            let trend = if two == NO_SCORE { 0 } else { own_eval - two };
            static_eval = own_eval - lean(swing, trend);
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
        let mut picker = Picker::new(tt_move, true);
        let mut asked = false;
        let mut best_move = Move::NONE;
        let mut tried = 0;
        let futility = static_eval + qs_fut() + qs_doubt() * (doubt - DOUBT) / 64 + small(qs_men()) * men(pos) / 8;
        self.keys.push(pos.hash);
        while let Some(mv) =
            picker.next(pos, self, at.as_ref()).or_else(|| self.late_check(pos, ply, futility > alpha, &mut asked))
        {
            if !pos.is_legal(mv) {
                continue;
            }
            if best > -MATE_IN_MAX {
                if in_check {
                    // One sound evasion found: quiet alternatives rarely
                    // matter. But at the end of the main line, whose score the
                    // root reports, all are tried. (Stockfish, Obsidian and
                    // Caissa have this idea too.)
                    // So are they where the best so far is far below what the
                    // evaluation before the check promised.
                    let before = self.stack[ply + SS - 1].static_eval;
                    let open = before != NO_SCORE && best < -before - promise_evade();
                    if !mv.is_noisy() && tried >= qs_evasions() && !pv_node && !open {
                        break;
                    }
                } else {
                    // The capture cannot lift us to alpha even if it is free.
                    let recapture = previous.is_noisy() && mv.to() == previous.to();
                    // A recapture is never left out for what it wins.
                    // (Stockfish has this idea too.)
                    let free = mv.is_promo() || recapture;
                    if !free {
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
            let mut next = *pos;
            self.play(pos, &mut next, mv, ply);
            tried += 1;
            let spent = self.check_spent;
            if !in_check && !mv.is_noisy() && next.in_check() {
                self.check_spent = true;
            }
            let score = -self.qsearch(&next, -beta, -alpha, ply + 1);
            self.check_spent = spent;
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
        self.no_less(pos, ply, best.max(least))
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
        let margin = 16 * (se_margin() + se_former() * former as i32) + se_trust() * trust + small(se_lead()) * lead / 32;
        let reach = if f_d5_bar() != 0 { depth.min(12) } else { depth };
        let bar = e.score - reach * margin.max(16) / 256;
        // At depth 0 quiescence would answer, which knows no excluded move.
        let look = ((depth - 1) * se_share() / 100).max(1);
        if let Some(score) = self.told(pos, e.mv, bar, beta, look) {
            return (bar - score, score);
        }
        if f_v_replies() != 0
            && let Some(score) = self.known_rival(pos, e.mv, bar, beta, look, ply)
        {
            return (bar - score, score);
        }
        let owed = self.borrowed;
        let kept = (self.stack[s], self.stack[s + 1]);
        self.stack[s].excluded = e.mv;
        let score = self.search(pos, bar - 1, bar, look, ply, cut_node);
        (self.stack[s], self.stack[s + 1]) = kept;
        self.tell(pos, e.mv, bar, self.honest(look, owed), score);
        (bar - score, score)
    }

    /// The score of a move other than `mv` that reaches `bar` by what the hash table holds on the
    /// position it leads to, as deep as a test of `look` plies would search it. Two plies
    /// less will do for a score below `beta`: it only says how deep to search `mv`, while
    /// one from beta on may end the node. (Asking the table about the replies is a known idea,
    /// "enhanced transposition cutoffs"; there it is asked of a node, not of this test.)
    #[inline(never)]
    fn known_rival(&self, pos: &Position, mv: Move, bar: i32, beta: i32, look: i32, ply: usize) -> Option<i32> {
        // An entry knows nothing of the path: neither of a repetition at hand nor
        // of the end of the fifty moves.
        if pos.halfmove >= 90 || self.can_repeat(pos, ply) {
            return None;
        }
        let mut list = MoveList::new();
        pos.gen_moves(&mut list, true, true);
        let mut keys = [const { MaybeUninit::<u64>::uninit() }; MAX_MOVES];
        pos.table_keys_after(list.as_slice(), |i, key| {
            self.sh.tt.prefetch(key);
            keys[i].write(key);
        });
        // (What is too shallow for either use is no answer at all.)
        let least = (look - 1).min((look - 3).max(1));
        for (&m, key) in list.as_slice().iter().zip(&keys) {
            // SAFETY: one was written for each move of the list.
            let key = unsafe { key.assume_init() };
            let Some(e) = self.sh.tt.probe_at_most(key, least, ply + 1) else { continue };
            let score = -e.score;
            let deep = e.depth >= look - 1 || score < beta;
            if score >= bar && score < MATE_IN_MAX && deep && m != mv && pos.is_legal(m) {
                return Some(score);
            }
        }
        None
    }

    /// Whether the side to move may be in a squeeze, where every move spoils
    /// the position and only passing would hold it. It then has one piece
    /// beside its pawns, no pawn that could mark time, and few moves in all;
    /// moves that lose something in an exchange do not count. (Of twelve
    /// squeezes found in simple endings without any limit on the moves ten
    /// look like this; of all null-move cuts a twenty-fifth.)
    /// Pawns that can still move do not help a side whose king is shut in and whose piece has
    /// one move at most: they only count down to the squeeze, and a pass would be
    /// one more of their moves.
    /// (Checking a null-move cut by a real search is a known idea: Stockfish
    /// and others; Incipit also looks at the lone piece. When to ask, and how
    /// deep, comes from our own positions.)
    fn squeezed(pos: &Position) -> bool {
        let pieces = pos.colors[pos.stm] & !(pos.pieces[PAWN] | pos.pieces[KING]);
        if pieces & pieces.wrapping_sub(1) != 0 {
            return false;
        }
        // `room` stays below 2 while the king has no move and the piece one at most.
        let (mut sound, mut room, mut pawns) = (0, 0, false);
        for &mv in pos.legal_moves().as_slice() {
            if pos.see_ge(mv, 0) {
                sound += 1;
                match type_of(pos.piece_on(mv.from())) {
                    PAWN => pawns = true,
                    KING => room += 2,
                    _ => room += 1,
                }
                if sound > nmp_few() || pawns && room > 1 {
                    return false;
                }
            }
        }
        true
    }

    /// The node at `ply`, expected to be cut, where only a move may cut it.
    /// The node's own counters are left as they were.
    fn by_a_move(&mut self, pos: &Position, beta: i32, depth: i32, ply: usize) -> i32 {
        let s = ply + SS;
        let kept = (self.stack[s], self.stack[s + 1]);
        self.stack[s].must_move = true;
        let score = self.search(pos, beta - 1, beta, depth, ply, true);
        (self.stack[s], self.stack[s + 1]) = kept;
        score
    }

    /// The score of the others if any thread has tested `mv` here and its
    /// answer still holds (`answers`). (The key tells the fifty-move counter
    /// only to ten: near its end an answer may come from before the draw, as
    /// with the hash table's.)
    #[inline(always)]
    fn told(&self, pos: &Position, mv: Move, bar: i32, beta: i32, look: i32) -> Option<i32> {
        if self.sh.told.is_empty() || pos.halfmove >= 90 {
            return None;
        }
        let (at, mark) = told_at(pos, mv);
        answers(self.sh.told[at].load(Relaxed), mark, self.id, bar, beta, look)
    }

    /// Tell all threads what a test has found. (Only a test made here comes to
    /// this place: an answer taken from the others is never told again.)
    #[inline(always)]
    fn tell(&self, pos: &Position, mv: Move, bar: i32, look: i32, score: i32) {
        if self.sh.told.is_empty() || self.stopped || score.abs() >= MATE_IN_MAX || look <= 0 {
            return;
        }
        let (at, mark) = told_at(pos, mv);
        self.sh.told[at].store(answer(mark, self.id, bar, look, score), Relaxed);
    }

    /// `depth`, or a ply less if the first thread has borrowed one since it had
    /// `owed`: so deep a result has really been tested.
    #[inline(always)]
    fn honest(&self, depth: i32, owed: u64) -> i32 {
        if self.borrowed == owed { depth } else { (depth - 1).max(0) }
    }

    /// The depth of a node's own result for the hash table: the honest one, and
    /// the mark `LENT` if the first thread may count it a ply deeper. That is so
    /// for every result of a helper, and for one of its own that already owes
    /// the ply: it then owes no more than that one.
    #[inline(always)]
    fn signed(&self, depth: i32, owed: u64) -> i32 {
        // (Extensions near the last iteration go beyond `LENT`: without the limit
        // the first thread's own result would be read as a marked one of depth 0.)
        let honest = self.honest(depth.clamp(0, LENT - 1), owed);
        if self.id != 0 || self.borrowed != owed { honest | LENT } else { honest }
    }

    /// The stack for a second search of the node in this place: what the move into it
    /// had left (`door`, and the fraction of a ply that the first search has taken), and the
    /// cutoffs below as the first search found them before its moves. Else the first
    /// search's own cutoffs would make the late moves of the second one shallower.
    fn once_more(&mut self, s: usize, door: Option<Stack>, cutoffs_below: i32, carried: i32) {
        if let Some(door) = door {
            self.stack[s] = Stack { cutoffs: self.stack[s].cutoffs, whole: true, carried, ..door };
        }
        self.stack[s + 1].cutoffs = cutoffs_below;
    }

    /// What the table says of `mv`, played at `pos` at `ply`: at least which score, and the
    /// depth that stands behind it, if that is enough for a node of `depth`.
    fn known(&mut self, pos: &Position, mv: Move, depth: i32, ply: usize) -> Option<(i32, i32)> {
        // (First of all: by a false match of the key the table can name a move of a piece that
        // is not there, and then no key comes after it.)
        if !pos.is_pseudo_legal(mv) {
            return None;
        }
        let e = self.sh.tt.probe(pos.table_key_after(mv), ply + 1)?;
        let lack = (depth - 1 - e.depth).max(0);
        // (Depth 0 is quiescence, which has seen captures alone.)
        if e.bound & BOUND_UPPER == 0
            || e.depth == 0
            || lack > known_lack() * f_v_known_near()
            || e.score.abs() >= MATE_IN_MAX
            || !pos.is_legal(mv)
        {
            return None;
        }
        let score = -e.score - lack * known_price();
        // The entry holds on any road. On this one the child may be a draw, or have one at hand,
        // or stand so near fifty moves that it would not trust the table itself.
        let mut next = *pos;
        next.make(mv);
        if next.halfmove >= 90 {
            return None;
        }
        self.keys.push(pos.hash);
        let drawn = self.is_draw(&next, ply + 1) || score > self.drawn(ply) && self.can_repeat(&next, ply + 1);
        self.keys.pop();
        (!drawn).then_some((score, e.depth + 1))
    }

    /// What the table says of `mv`, played at `pos` at `ply`: at least which score, and from which
    /// depth, if it says so of anything deeper than quiescence. (`mv` has to fit the board: a move
    /// that the table names is to be looked at first, see `known`.)
    #[inline(always)]
    fn said(&self, pos: &Position, mv: Move, ply: usize) -> Option<(i32, i32)> {
        let e = self.sh.tt.probe(pos.table_key_after(mv), ply + 1)?;
        (e.bound & BOUND_UPPER != 0 && e.depth > 0 && e.score.abs() < MATE_IN_MAX).then_some((-e.score, e.depth))
    }

    /// `mv` can be played, and what the table says of it (`score`) holds on this road too: the
    /// position after it is no draw here, has none at hand, and is not close to the fifty moves.
    fn holds_here(&mut self, pos: &Position, mv: Move, score: i32, ply: usize) -> bool {
        if !pos.is_pseudo_legal(mv) || !pos.is_legal(mv) {
            return false;
        }
        let mut next = *pos;
        next.make(mv);
        self.keys.push(pos.hash);
        let drawn = self.is_draw(&next, ply + 1) || score > self.drawn(ply) && self.can_repeat(&next, ply + 1);
        self.keys.pop();
        !drawn && next.halfmove < 90
    }

    /// The best that the table says of any move but `hash_move` for a look to `want` plies, if it
    /// reaches `beta`: move, score and depth. Up to `others_lack` plies may be missing, for
    /// `others_price` each.
    fn another(&mut self, pos: &Position, hash_move: Move, beta: i32, want: i32, ply: usize) -> Option<(Move, i32, i32)> {
        let mut moves = MoveList::new();
        pos.gen_moves(&mut moves, true, true);
        for &mv in moves.as_slice() {
            self.sh.tt.prefetch(pos.table_key_after(mv));
        }
        let mut best: Option<(Move, i32, i32)> = None;
        for &mv in moves.as_slice() {
            if mv != hash_move && let Some((score, depth)) = self.said(pos, mv, ply) {
                let lack = (want - depth).max(0);
                let score = score - lack * others_price();
                if lack <= others_lack() && score >= beta.max(best.map_or(-INF, |b| b.1 + 1)) && self.holds_here(pos, mv, score, ply) {
                    best = Some((mv, score, depth));
                }
            }
        }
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
        // What the move into this node left here, for a second search of it. (Before
        // anything is taken from it: `f_v_carry` takes its fraction of a ply next.)
        let door = (f_dr_broken() + f_dr_surprise() + f_dl_again() + f_dl_again_two() != 0).then(|| self.stack[ply + SS]);
        let carried = if f_v_carry() != 0 { std::mem::take(&mut self.stack[ply + SS].carried) } else { 0 };
        if f_same_reply() != 0 {
            self.stack[ply + SS].reply = Move::NONE;
        }
        if f_dr_surprise() != 0 {
            self.stack[ply + SS].again = false;
        }
        let asked = depth;
        if depth <= 0 {
            if f_six() == 0 {
                return self.qsearch(pos, alpha, beta, ply);
            }
            self.entered = ply;
            let score = self.qsearch(pos, alpha, beta, ply);
            self.entered = usize::MAX;
            return score;
        }
        self.pv_len[ply] = 0;
        self.nodes += 1;
        if self.nodes % CHECK_NODES == 0 || self.nodes >= self.node_limit {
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
            if alpha >= beta {
                return alpha;
            }
        }

        // ----- What the hash table knows -----
        let excluded = self.stack[s].excluded;
        let must_move = self.stack[s].must_move;
        let whole = f_dr_broken() + f_dr_surprise() + f_dl_again() + f_dl_again_two() != 0 && std::mem::take(&mut self.stack[s].whole);
        let mut promised = false;
        let partial = root && !self.barred.is_empty();
        let testing = partial || !excluded.is_none();
        let entry = if testing { None } else { self.probe(pos, ply) };
        let tt_move = if partial { self.first } else { entry.map_or(Move::NONE, |e| e.mv) };
        let previous = self.stack[s - 1];
        if !testing {
            self.stack[s].former_pv = pv_node || entry.is_some_and(|e| e.pv);
        }
        let former_pv = self.stack[s].former_pv;
        if let Some(e) = entry {
            // The first thread borrows the last ply from a helper's result, and
            // whatever it finds with it is told to the table a ply less deep: so
            // no result ever rests on more than was searched, and none on itself.
            // (Not where only a move may cut: that look has to be made.)
            // (Nor in a second search: it asks what the first one has just told.)
            let borrows = self.id == 0 && e.lent && depth >= BORROWS && e.depth == depth - 1 && !must_move && !(whole && f_dr_surprise() != 0);
            if !pv_node && (e.depth >= depth || borrows) && pos.halfmove < 90 && e.settles(alpha, beta) {
                if borrows {
                    self.borrowed += 1;
                }
                if f_same_reply() != 0 && e.score >= beta {
                    self.stack[s].reply = e.mv;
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
                return self.no_less(pos, ply, e.score);
            }
        }

        // ----- Where the node stands -----
        // `own_eval` is the corrected network, `static_eval` leans from there on
        // the evaluations before it, and `eval` is the best estimate once the
        // hash score is taken into account.
        let estimate = |own: i32| {
            // (Not by a score that quiescence got by standing pat: that is the
            // evaluation once more, as another path leaned it.)
            let pat = entry.is_some_and(|e| e.stood_pat());
            let sharp = if pat { own } else { entry.map_or(own, |e| e.sharpen(own)) };
            // A score that only quiescence stands behind moves the estimate
            // part of the way: it saw captures alone.
            let half = sharp.abs() < MATE_IN_MAX && entry.is_some_and(|e| e.depth == 0);
            let share = eval_shallow();
            if half { (own * (128 - share) + sharp * share) / 128 } else { sharp }
        };
        let raw_eval;
        let mut doubt = 0;
        // What the tables learn from is the node's own evaluation.
        let own_eval = if in_check {
            raw_eval = NO_SCORE;
            NO_SCORE
        } else if testing {
            raw_eval = NO_SCORE;
            doubt = self.correction(pos, ply).abs();
            self.stack[s].static_eval
        } else {
            raw_eval = match entry {
                Some(e) if e.eval != NO_SCORE => e.eval,
                _ => {
                    // (The ply that hindsight may still give counts as given. A second search has no
                    // reverse futility, so no guess either.)
                    if f_e_guess() != 0
                        && !pv_node
                        && !must_move
                        && !whole
                        && entry.is_none()
                        && let Some(own) = self.surely_ahead(pos, beta, depth + (previous.spared >= again_back()) as i32, ply)
                    {
                        return beta + (own - beta) * rfp_keep() / 100;
                    }
                    let raw = self.evaluate(pos, ply);
                    // Keep it at once: a node cut before its end and visited
                    // again then skips the network.
                    self.sh.tt.store(pos.table_key(), Move::NONE, NO_SCORE, raw, 0, BOUND_NONE, former_pv, ply);
                    raw
                }
            };
            let correction = self.correction(pos, ply);
            doubt = correction.abs();
            self.adjusted(pos, raw_eval, correction)
        };
        self.stack[s].static_eval = own_eval;
        if f_e_guess() != 0 && !testing {
            self.leaps.raw[ply] = raw_eval;
        }
        // Our evaluation against the mover's own before its move: above zero,
        // the move into this node made things worse for the mover.
        let swing = if in_check || previous.static_eval == NO_SCORE { 0 } else { own_eval + previous.static_eval };
        // Our evaluation against the one two plies ago.
        let trend = if in_check {
            0
        } else {
            let two = self.stack[s - 2].static_eval;
            let before = if two != NO_SCORE { two } else { self.stack[s - 4].static_eval };
            if before == NO_SCORE { 1 } else { own_eval - before }
        };
        let improving = trend > 0;
        let slope = trend.clamp(-128, 128);
        let (static_eval, eval) = if in_check {
            (NO_SCORE, -INF)
        } else {
            let leaning = own_eval - lean(swing, trend);
            (leaning, estimate(leaning))
        };

        self.stack[s + 1].excluded = Move::NONE;
        self.stack[s].extended = if root { 0 } else { previous.extended };
        self.stack[s + 2].cutoffs = 0;
        if root {
            // Nothing above the root starts the count for its children.
            self.stack[s + 1].cutoffs = 0;
        }

        if !root && !testing && !must_move && !in_check && previous.static_eval != NO_SCORE {
            // A quiet move after which the evaluation swung towards the mover
            // was probably a good one, whatever the search later says.
            // (Like idea: Stockfish, Obsidian, Clover, Viridithas, Triumviratus.)
            if f_no_swing() == 0 && !previous.mv.is_none() && !previous.mv.is_noisy() && !whole {
                let bonus = (-hist_swing() * swing).clamp(-swing_most(), swing_most());
                hint(&mut self.hist.main[main_index(pos.stm ^ 1, previous.threats, previous.mv)], bonus);
            }
            // A move spared much effort that did not hurt its side deserves
            // some of it back; one that did hurt deserves less still.
            if previous.spared >= again_back() && swing <= 0 {
                depth += 1;
            } else if previous.spared >= PLY && depth >= 2 && !former_pv && swing > again_drop() {
                depth -= 1;
            }
        }
        if f_dr_lost() != 0 {
            // (Told here as well, for the null move and ProbCut.)
            self.stack[s].lost = if root { 0 } else { previous.lost + asked - depth };
        }

        // The hash move will be tested against the others: a deep enough
        // score says it is good.
        let test_hash = !root
            && !testing
            && !whole
            && depth >= se_depth() + former_pv as i32
            && (ply as i32) < self.root_depth * 2
            && entry.is_some_and(|e| {
                e.depth >= depth - se_known()
                    && (e.bound == BOUND_LOWER || e.bound == BOUND_EXACT)
                    && e.score.abs() < MATE_IN_MAX
                    && pos.is_pseudo_legal(e.mv)
            });

        // ----- Leaving early -----
        if !pv_node && !testing && !must_move && !whole {
            // Reverse futility: so far ahead that the remaining depth will not
            // change it. The margin has to go on growing with depth: a wrong
            // cut below a flat one is repeated in every iteration.
            if !in_check && !former_pv && depth <= prune_depth() + 1 && eval < MATE_IN_MAX && beta > -MATE_IN_MAX {
                let quiet_hash = !tt_move.is_none() && !tt_move.is_noisy();
                let margin = ahead_by(pos, depth, trend, swing, doubt, quiet_hash, previous.number);
                // Up to two pieces of ours under attack by cheaper ones move the
                // margin; they are only looked for where that decides.
                let beats = |more: i32| eval - beta >= (margin + more).max(depth * 4);
                let most = 2 * small(rfp_hung());
                // A lead that only the correction makes does not cut: the
                // network itself must reach beta, or the hash table say so. (An
                // upper bound, which lowers the estimate, does not.)
                if (eval > static_eval || raw_eval >= beta)
                    && (beats(most.max(0))
                        || most != 0
                            && beats(most.min(0))
                            && beats(small(rfp_hung()) * Danger::new(pos).threatened.count_ones().min(2) as i32))
                {
                    return beta + (eval - beta) * rfp_keep() / 100;
                }
            }
        }
        // The hash move's child may hold the answer already.
        // (The histories learn nothing here, as at any answer of the table: they were taught
        // when the child was searched.)
        if f_v_known() | f_v_known_near() != 0
            && cut_node
            && !testing
            && !must_move
            && !tt_move.is_none()
            && depth >= known_depth()
            && pos.halfmove < 90
            && beta.abs() < MATE_IN_MAX
            && let Some((score, known)) = self.known(pos, tt_move, depth, ply)
            && score >= beta
        {
            self.sh.tt.store(pos.table_key(), tt_move, score, raw_eval, known.min(depth), BOUND_LOWER, former_pv, ply);
            if f_same_reply() != 0 {
                self.stack[s].reply = tt_move;
            }
            return score;
        }
        // A cut is expected and the table says "at least" of this node: enough, though from too few
        // plies? The evaluation has to bear it out: it is seen anew on every road and does not repeat
        // what an entry got wrong. (In check there is none; there the entries were never wrong.)
        if f_t_lead() | f_t_others() != 0
            && cut_node
            && !testing
            && !must_move
            && depth > lead_from().min(others_depth() - 1)
            && pos.halfmove < 90
            && beta.abs() < MATE_IN_MAX
            && (in_check || static_eval >= beta)
            && !tt_move.is_none()
            && let Some(e) = entry
            && e.bound & BOUND_LOWER != 0
            && e.score.abs() < MATE_IN_MAX
        {
            // (Nothing is stored: the entries keep the depth that they were searched to. The move
            // that the table answers with is the reply, for `f_same_reply`, as above.)
            let left = |score: i32, lack: i32| if lack >= lead_from() { score - lack * lead_price() - lead_more() } else { -INF };
            if f_t_lead() != 0 {
                let own = left(e.score, depth - e.depth);
                if e.depth > 0 && own >= beta {
                    if f_same_reply() != 0 {
                        self.stack[s].reply = tt_move;
                    }
                    return own;
                }
                if pos.is_pseudo_legal(tt_move) && let Some((score, known)) = self.said(pos, tt_move, ply) {
                    let after = left(score, depth - 1 - known);
                    if after >= beta && self.holds_here(pos, tt_move, score, ply) {
                        if f_same_reply() != 0 {
                            self.stack[s].reply = tt_move;
                        }
                        return after;
                    }
                }
            }
            if f_t_others() != 0
                && depth >= others_depth()
                && let Some((mv, score, known)) = self.another(pos, tt_move, beta, depth - 1, ply)
            {
                // (What this node was searched to more deeply stays, and its move with it.)
                if known + 1 >= e.depth {
                    self.sh.tt.store(pos.table_key(), mv, score, raw_eval, (known + 1).min(depth), BOUND_LOWER, former_pv, ply);
                }
                if f_same_reply() != 0 {
                    self.stack[s].reply = mv;
                }
                return score;
            }
        }
        // What the opponent would do if we passed.
        let mut threat = Move::NONE;
        let mut at = None;
        if !pv_node && !in_check && !testing && !whole {
            // Null move: if passing still beats beta, the position is too good.
            if depth >= 3
                && cut_node
                && !test_hash
                && !must_move
                && eval >= beta
                && (f_t3_null_raw() == 0 || depth < 9 || raw_eval >= beta)
                && static_eval
                    >= beta - nmp_margin_depth() * depth + nmp_margin_base() - small(nmp_trend()) * (slope - RISE) / 128
                        + nmp_doubt() * (doubt - DOUBT) / 64
                && !previous.mv.is_none()
                && pos.has_non_pawn_material(pos.stm)
                && beta > -MATE_IN_MAX
            {
                let r = nmp_base() + depth * nmp_slope() + ((eval - beta) * PLY / nmp_eval_div()).min(nmp_most()) + small(nmp_men()) * men(pos) / 8;
                // With half a pawn to spare a look a ply shallower says the same in all
                // but 1 to 4 of 10,000 cases. (Like idea: Stockfish.)
                let short = static_eval >= beta + 50 && depth * PLY - r >= PLY;
                let left = depth - r / PLY - short as i32;
                let mut next = *pos;
                next.make_null();
                self.sh.tt.prefetch(next.table_key());
                self.nnue.push_null(ply + 1);
                self.stack[s].mv = Move::NONE;
                self.stack[s].cont = CONT_NONE;
                self.stack[s].number = 0;
                if f_e_guess() != 0 {
                    self.leaps.made[ply] = LEAPS as u16;
                }
                self.keys.push(pos.hash);
                let floor = std::mem::replace(&mut self.null_floor, self.keys.len());
                let owed = self.borrowed;
                // The table may still hold what the pass gave an iteration or two ago. If
                // that was a cut it is one again in 94 of 100 cases, and in most others a move cuts.
                // Quiescence alone counts as a test one or two plies shallower.
                let known = |e: &TTEntry| e.bound & BOUND_UPPER != 0 && -e.score >= beta && (left - 2..left).contains(&e.depth);
                let held = if f_y6_known_pass() != 0 && pos.halfmove < 90 { self.probe(&next, ply + 1).filter(known) } else { None };
                let left = held.map_or(left, |e| e.depth);
                let mut score = match held {
                    Some(e) => -e.score,
                    None => -self.search(&next, -beta, -beta + 1, left, ply + 1, false),
                };
                self.null_floor = floor;
                self.keys.pop();
                if self.stopped {
                    return 0;
                }
                if score >= beta {
                    if score >= MATE_IN_MAX {
                        score = beta;
                    }
                    // In a squeeze the pass proves nothing: it is the one
                    // "move" that spoils nothing. There a move has to beat
                    // beta too, at a share of the depth. If none does, the
                    // node goes on as if passing had failed.
                    // (Nodes below ask for themselves, so nothing has to be
                    // forbidden there or put back.)
                    if f_null_check() != 0 && Self::squeezed(pos) {
                        let look = (depth * nmp_look() / 100).max(1);
                        let real = self.by_a_move(pos, beta, look, ply);
                        if self.stopped {
                            return 0;
                        }
                        // The look leaves its own entry in the hash table, the
                        // pass none: told as deep as below, it could answer the
                        // next look or a later node that this check refuses.
                        // (So it was with the check before: see EXPERIMENTS.md.)
                        if real >= beta {
                            return score;
                        }
                    } else {
                        // As with ProbCut: true for the depth of the test, the
                        // pass counted as a move, not for the node's own.
                        // Told to the table part of the way up to that one.
                        // (And never lent: a pass vouches for no deeper one.)
                        let tested = (left + 1).max(0);
                        let tested = self.honest((tested * (128 - null_told()) + depth * null_told()) / 128, owed);
                        if score < MATE_IN_MAX && entry.is_none_or(|e| e.bound == BOUND_NONE || e.depth <= tested) {
                            self.sh.tt.store(
                                pos.table_key(),
                                Move::NONE,
                                score,
                                raw_eval,
                                tested,
                                BOUND_LOWER,
                                former_pv,
                                ply,
                            );
                        }
                        return score;
                    }
                }
                // Passing cost about a pawn or more: the reply is a threat.
                // (Stockfish 1 to 4 and Triumviratus have this idea too.)
                if static_eval - score >= threat_loss() {
                    threat = self.probe(&next, ply + 1).map_or(Move::NONE, |e| e.mv);
                }
            }

            // ProbCut: a capture that beats beta by a margin at reduced depth
            // almost always beats beta at full depth.
            let margin = probcut_margin() - probcut_better() * improving as i32 + small(probcut_doubt()) * (doubt - DOUBT) / 64;
            let bar = beta + margin.max(20);
            if depth >= probcut_depth()
                && cut_node
                && beta.abs() < MATE_IN_MAX
                && !entry.is_some_and(|e| e.bound != BOUND_NONE && e.score < bar)
                && (tt_move.is_none() || tt_move.is_noisy())
            {
                let tt_noisy = if tt_move.is_noisy() { tt_move } else { Move::NONE };
                let mut picker = Picker::new(tt_noisy, true);
                let here = &*at.insert(self.lookup(pos, ply));
                self.keys.push(pos.hash);
                while let Some(mv) = picker.next(pos, self, Some(here)) {
                    if !pos.is_legal(mv) || !pos.see_ge(mv, bar - static_eval) {
                        continue;
                    }
                    let mut next = *pos;
                    self.play(pos, &mut next, mv, ply);
                    self.stack[s].number = 0;
                    let owed = self.borrowed;
                    let mut score = -self.qsearch(&next, -bar, -bar + 1, ply + 1);
                    let d = (depth - probcut_less()).max(0);
                    if score >= bar && d > 0 {
                        score = -self.search(&next, -bar, -bar + 1, d, ply + 1, false);
                    }
                    if self.stopped {
                        self.keys.pop();
                        return 0;
                    }
                    if score >= bar {
                        self.keys.pop();
                        self.sh.tt.store(pos.table_key(), mv, score, raw_eval, self.honest(d + 1, owed), BOUND_LOWER, former_pv, ply);
                        return if score < MATE_IN_MAX { score - (bar - beta) } else { score };
                    }
                }
                self.keys.pop();
            }
        }

        // Its own entry says that the node will not reach beta, so no lead and no
        // missing hash move may promise that it will.
        let told_low = f_dl_told_low() != 0
            && !pv_node
            && (6..=9).contains(&asked)
            && entry.is_some_and(|e| e.bound == BOUND_UPPER && e.score < beta);

        // So good that even the null move was not needed, or was not good
        // enough by a little: with nothing hanging a ply less will show it.
        // (Like idea: Stockfish, Stormphrax, Hobbes, Gaia.)
        if !pv_node
            && !former_pv
            && !in_check
            && !testing
            && depth >= calm_depth()
            && static_eval >= beta + calm_lead()
            && !whole
            && !told_low
            && Danger::new(pos).threatened == 0
        {
            promised = true;
            depth -= 1;
        }

        // No hash move at a node expected to matter: search shallower first.
        if depth >= blind_from() && tt_move.is_none() && (pv_node || cut_node && f_blind_ply() != 0) && !testing && !whole && !told_low {
            promised = true;
            depth -= 1;
        }
        // Each of the three rules that have shortened the node by now says that a
        // ply less will do. Together they would take two or three.
        if f_y6_one_ply() != 0 && (6..=9).contains(&asked) && depth + 2 <= asked && !pv_node && !testing && !must_move {
            depth = asked - 1;
        }
        // What a second search would give back, and whether the node lost it for looking won
        // (`f_dl_again`, `f_dl_again_two`; the hash move that loses depth below is not meant).
        let (lost, looked_won) = (asked - depth, promised);

        if f_dr_lost() != 0 && !root {
            self.stack[s].lost = previous.lost + asked - depth;
        }

        // ----- The hash move against the others -----
        let mut extension = 0;
        let mut gap = 0;
        if test_hash {
            let e = entry.unwrap();
            let (short, score) = self.singular(pos, &e, beta, depth, ply, cut_node, pv_node);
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
            if extension < 0 {
                // How far the best of the others came above the bar.
                extension = (extension - small(se_over()) * ((-short).min(128) - OVER) / 64).min(0);
                promised |= plies(extension) < 0;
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
        node -= eff_doubt() * if f_dr_cap() != 0 { doubt.min(doubt_most()) } else { doubt } / 32;
        if !in_check && alpha.abs() < MATE_IN_MAX {
            node += eff_behind() * (alpha - static_eval).clamp(-256, 512) / 256;
        }
        node += eff_gap() * gap.min(384) / 128 - eff_alone() * (gap > 0) as i32;
        node -= small(eff_swing()) * swing.clamp(-256, 256) / 128;
        node += small(eff_men()) * men(pos) / 8;
        node += small(eff_ply()) * ((ply as i32).min(32) - PLIES) / 8;
        node += eff_place() * place(previous.number) / 8;

        // (Put where it stays: a closure's answer was copied once more.)
        if at.is_none() {
            let _ = at.insert(self.lookup(pos, ply));
        }
        let Some(at) = &at else { unreachable!() };
        self.stack[s].threats = at.danger.by_any;
        self.stack[s].pawns = at.pawns;
        if f_dr_new() != 0 {
            self.stack[s].pawn_hash = pos.pawn_hash;
        }
        let mut picker = Picker::new(tt_move, false);
        let mut best_score = -INF;
        let mut best_move = Move::NONE;
        let mut seen = 0usize;
        let mut tried = 0usize;
        let mut raised = 0;
        // The moves tried, not cleared before: most nodes try one or two.
        let mut quiets = [const { MaybeUninit::<Move>::uninit() }; 64];
        let mut noisies = [const { MaybeUninit::<Move>::uninit() }; 32];
        // Nodes each of the `quiets` took, and the move that cut.
        let mut costs = [const { MaybeUninit::<u64>::uninit() }; 64];
        let mut cut_cost = 0;
        // The depth at which each of the `quiets` was looked at last, and how far above beta
        // the evaluation after the move that cut lies (`f_six`).
        let mut looks = [const { MaybeUninit::<i32>::uninit() }; 64];
        let mut foretold = 0;
        let (mut n_quiets, mut n_noisies) = (0, 0);
        let tt_noisy = tt_move.is_noisy();
        let alpha_before = alpha;
        // Quiets after this many moves are left out.
        let few = (lmp_base() + depth * depth) * lmp_mul() / 100;
        let few = if former_pv { few * lmp_mark() / 100 } else { few };
        // In check the count is not lowered for a falling evaluation: none is
        // known. (Stockfish 7 to 10 had this idea too.)
        let few = few * if improving | in_check { 100 } else { lmp_worse() } / 100;
        // Fewer again; those the histories praise are tried all the same.
        // (Quanticade and Reckless have this idea too.)
        let few = few * lmp_few() / 128;
        let few = few * (128 + lmp_trend() * slope / 128) / 128;
        let vain = f_six() != 0
            && depth <= 3
            && !cut_node
            && !pv_node
            && !in_check
            && previous.number == 1
            && alpha - static_eval >= 40;
        let few = if vain { (few / 2).max(1) } else { few };
        // Up to three plies from the leaves the count does not leave out a quiet of good
        // history where the evaluation is above alpha, the table has no move and
        // nothing cheaper attacks a piece of ours. By our counts such a look gives 8.0 +/- 0.7
        // times as much for its nodes as a ply does on average, and only 1.5 to 2.0 times
        // with any one of these turned round.
        // (Like idea: Quanticade, Reckless, PlentyChess, Stormphrax, GaiaChess.)
        let good_late = depth <= 3 && !in_check && tt_move.is_none() && !testing && at.danger.threatened == 0;
        // The quiet that this question ended the list with, until a capture comes:
        // it does not count for those.
        let mut in_vain = 0;
        // What hangs, once a late quiet asks.
        let mut hanging: Option<Hanging> = None;
        // What an exchange may lose, by how far the evaluation is below alpha.
        let behind = if in_check { 0 } else { (alpha - static_eval).clamp(-256, 256) };
        let risk = 128 + small(see_behind()) * behind / 256;
        let prunable = !root && pos.has_non_pawn_material(pos.stm);
        // What was borrowed before the moves, and before the last of them.
        let owed_before = self.borrowed;
        let mut owed_last = owed_before;
        // The replies that refuted moves here since alpha last rose, and the last of them
        // that did so twice.
        let mut replies = [Move::NONE; 8];
        let mut n_replies = 0;
        let mut same = Move::NONE;
        // A late move was refuted by the third reply or a later one (`f_d3_hard_won`).
        let mut hard_won = false;
        let cutoffs_below = self.stack[s + 1].cutoffs;
        let mut first_again = false;

        self.keys.push(pos.hash);
        while let Some(mv) = picker.next(pos, self, Some(at)) {
            if mv == excluded || !pos.is_legal(mv) || partial && self.barred.contains(&mv) {
                continue;
            }
            seen += 1;
            let quiet = !mv.is_noisy();
            if !quiet {
                seen -= std::mem::take(&mut in_vain);
            }
            // The first moves of a main-line node are never left out:
            // they are the first rivals of the line.
            let prunable = prunable && !(pv_node && seen as i32 <= lmp_rivals());
            // Captures searched before do not use up the count of the quiets:
            // they say nothing about how good the quiets are. (RubiChess,
            // Caissa and Koivisto have this idea too.)
            let count = seen as i32 - n_noisies as i32;
            let praised = quiet && (few + 1..=few * lmp_praised() / 128).contains(&count) && self.quiet_history(pos, mv, at) > 0;
            // How far the best so far fell short of what the evaluation
            // promises: then more late quiets are tried, and a bad history
            // excuses less. In check the promise is the evaluation before it.
            // (Like idea: Stockfish 16.1 to 17.1.)
            let unseen = if best_score <= -MATE_IN_MAX {
                0
            } else if !in_check {
                (static_eval - best_score).max(0)
            } else if previous.static_eval != NO_SCORE {
                (-previous.static_eval - best_score).max(0)
            } else {
                0
            };
            let few = few + (few * unseen / promise_unit()).min(few * promise_most());
            if quiet
                && count > few
                && !praised
                && prunable
                && best_score > -MATE_IN_MAX
                && !(good_late && static_eval > alpha && self.quiet_history(pos, mv, at) > 0)
            {
                in_vain += good_late as usize;
                // The moves still to come have less history, unless this one
                // was put before them for another reason.
                let (pt, from, to) = (type_of(pos.piece_on(mv.from())), mv.from(), mv.to());
                picker.skip_quiets = f_y6_count_lifted() == 0
                    || !(at.danger.gives_check(pt, to)
                        || at.danger.attacks_dearer(pt, to)
                        || at.danger.stake(pt, from, to) > 0
                        || picker.lifted[0] & bit(from) != 0 && picker.lifted[1] & bit(to) != 0);
                continue;
            }
            let pt = type_of(pos.piece_on(mv.from()));

            // ----- The facts of the move -----
            let mut own = spare(quiet, depth, seen);
            let hist;
            if quiet {
                hist = self.quiet_history(pos, mv, at);
                own -= hist * PLY / eff_hist_quiet();
                own -= at.danger.stake(pt, mv.from(), mv.to()) * eff_danger() / 64;
                own -= eff_attack() * at.danger.attacks_dearer(pt, mv.to()) as i32;
                own += eff_tt_noisy() * tt_noisy as i32;
                // A pawn past the middle whose way to promotion is free gets
                // more depth; late in a line without any capture or pawn move
                // since the root a piece move gets less: such
                // positions are mostly reached by a shorter way as well. (Older
                // versions of Stockfish, Altair and Triumviratus had the idea
                // of the free road too, Stockfish and Triumviratus that of the
                // idle line.)
                if pt == PAWN {
                    if free_road(pos, pos.stm, mv.to(), at.danger.by_any) {
                        own -= eff_road();
                    }
                } else if ply >= 8 && pos.halfmove as usize >= ply {
                    // With few men such lines are ten times as common, and a king or a
                    // rook on its way needs the depth.
                    own += if f_six() | f_z_idle() != 0 { eff_idle() * (4 - (4 - men(pos)).clamp(0, 4)) / 4 } else { eff_idle() };
                }
                // Part of our plan, the last main line.
                if self.plan[pos.stm][mv.from()] >> mv.to() & 1 != 0 {
                    own -= eff_plan();
                }
            } else {
                hist = hist_entry(&self.hist.capt, capt_index(pos, at.danger.by_any, mv));
                own -= hist * PLY / eff_hist_noisy();
                own -= eff_recapture() * (previous.mv.is_noisy() && previous.mv.to() == mv.to()) as i32;
            }

            // ----- Is it worth a search at all? -----
            if prunable && best_score > -MATE_IN_MAX {
                // The depth the move would get, in 1/1024 ply.
                // (`f_s7_loud_out`: the history once more, for this question alone, less what
                // leaves out as many quiets as before at each number of plies left.)
                let louder = if quiet { f_s7_loud_out() * (hist * PLY / eff_hist_quiet() + LOUDER[depth.clamp(0, 8) as usize]) } else { 0 };
                let reach = (depth * PLY - own + louder - (node * prune_node() + mark * prune_mark()) / 1024).max(0);
                let checks = at.danger.gives_check(pt, mv.to());
                let near = reach <= prune_depth() * PLY;
                if quiet {
                    if !in_check && !checks && near && alpha < MATE_IN_MAX {
                        let hope = static_eval + fut_base() + fut_mult() * reach / PLY + fut_doubt() * doubt / 64
                            + fut_trend() * slope / 128
                            + small(fut_men()) * men(pos) / 8;
                        if hope <= alpha {
                            // The moves still to come have less history,
                            // unless this one was put before them for
                            // another reason. (Incipit has this idea too.)
                            let lifted = at.danger.attacks_dearer(pt, mv.to())
                                || picker.lifted[0] & bit(mv.from()) != 0 && picker.lifted[1] & bit(mv.to()) != 0;
                            picker.skip_quiets = !lifted && at.danger.stake(pt, mv.from(), mv.to()) <= 0;
                            continue;
                        }
                    }
                    if near && hist < -hist_prune() * (reach / 64) / (PLY / 64) - hist_spare() - promise_spare() * unseen {
                        continue;
                    }
                    // With at most four plies to go a quiet that leaves a piece hanging for
                    // nothing is searched in vain: at the last ply 1.2% of them beat
                    // alpha, of the other quiets there 10%. (Like idea: Triumviratus.)
                    if !in_check && reach <= 4 * PLY {
                        let hanging = hanging.get_or_insert_with(|| Hanging::new(pos, &at.danger));
                        if hanging.leaves(pos, &at.danger, pt, mv) {
                            continue;
                        }
                    }
                    // Likely to be searched: ask for its hash entry.
                    if !picker.asked {
                        self.sh.tt.prefetch(pos.table_key_after(mv));
                    }
                    let mut loss = see_quiet() * (reach / 32) * (reach / 32) / 1024 * risk / 128;
                    // A piece that something cheaper attacks is half lost where it
                    // stands: about what it would lose by staying may go with it.
                    if at.danger.threatened >> mv.from() & 1 != 0 {
                        loss += see_hung();
                    }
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
                    if near && !pos.see_ge(mv, -see_noisy() * depth * risk / 128 - hist * see_hist() / 1024) {
                        continue;
                    }
                }
            }

            // The hash entry of the next move arrives while this one is searched.
            // (Not at the first: most nodes end there or need no other.)
            if seen > 1 && let Some(m) = picker.upcoming() {
                self.sh.tt.prefetch(pos.table_key_after(m));
            }
            let mut next = *pos;
            self.play(pos, &mut next, mv, ply);
            tried += 1;
            self.stack[s].number = seen as i32;
            owed_last = self.borrowed;
            let nodes_before = self.nodes;
            if f_d3_hard_won() != 0 {
                self.stack[s + 1].refuted_at = 0;
            }
            let first = mv == tt_move && test_hash;
            let mut new_depth = depth - 1;
            // What is left beyond whole plies (`f_v_carry`).
            let mut rest = carried;
            if first {
                let more = extension + carried;
                new_depth += plies(more);
                rest = more - plies(more) * PLY;
            }
            let above = if root { 0 } else { previous.extended };
            self.stack[s].extended = above + (first && extension > PLY) as i32;
            // Off the principal variation, with two to four plies left and the
            // evaluation at most 50 below beta, the first move gets a ply more if it is not
            // tested, within the bounds of the longer extensions.
            // (Like idea: Koivisto, Triumviratus, Hobbes, Quanticade, Stormphrax, Reckless.)
            if seen == 1
                && (2..=4).contains(&depth)
                && !root
                && !pv_node
                && !testing
                && !test_hash
                && !in_check
                && (beta - 50..beta).contains(&static_eval)
                && above < se_most()
                && (ply as i32) < self.root_depth * 2
            {
                new_depth += 1;
                self.stack[s].extended += 1;
            }
            let mut score = 0;
            let mut looked = new_depth;

            // ----- How deep is the first look? -----
            let spared = own + node - eff_check() * next.in_check() as i32 + eff_raised() * raised;
            if depth >= 2 && seen > 1 + root as usize {
                // The evaluation after the move, if it was asked for.
                let mut stands = -INF;
                let mut spared = spared + eff_cutoffs() * (self.stack[s + 1].cutoffs - 1).clamp(0, 4);
                if !in_check && !next.in_check() {
                    // The evaluation of the position after the move: the
                    // child needs it anyway, so it is only asked for early.
                    let (after, child) = self.evaluate_after(&next, -alpha, ply);
                    if alpha.abs() < MATE_IN_MAX {
                        stands = after;
                        spared -= eff_after() * (after - alpha).clamp(-384, 384) / 128;
                    }
                    if let Some(e) = child
                        && f_v_graded() != 0
                    {
                        let trust = ((e.depth + 1) * 256 / new_depth.max(1)).min(256);
                        let lead = -e.score - alpha;
                        if e.bound & BOUND_UPPER != 0 && lead > 0 {
                            spared -= (1000 + 300 * lead.min(256) / 128) * trust / 256;
                        } else if e.bound & BOUND_LOWER != 0 && lead <= 0 && !(f_pat_no_vote() != 0 && e.stood_pat()) {
                            spared += (700 + 300 * (-lead).min(256) / 128) * trust / 256;
                        }
                    } else if let Some(e) = child {
                        if e.bound & BOUND_UPPER != 0 && -e.score > alpha {
                            spared -= eff_child_good();
                        } else if e.bound & BOUND_LOWER != 0 && -e.score <= alpha && !(f_pat_no_vote() != 0 && e.stood_pat()) {
                            spared += eff_child_bad();
                        }
                    }
                }
                // Late moves are all about equally unlikely: past the first
                // dozen the number says little more.
                spared -= eff_many() * (seen as i32 - 12).clamp(0, 32);
                spared += eff_short() * ((alpha - best_score).clamp(0, 256) - SHORT) / 128;
                // What each of these rules takes from the late looks or gives them on average, at
                // each number of plies left, goes back to all of them: so a rule says which
                // looks are deeper, and how deep they are as a whole stays with
                // `eff_quiet_base` and `eff_quiet_div`. (Counted at 100,000 and 400,000 nodes a move.)
                if f_dr_cap() != 0 {
                    spared -= (15 * new_depth - 45).max(60);
                }
                if f_dr_lost() != 0 {
                    spared += (135 - 15 * new_depth).min(60);
                }
                if f_v_graded() != 0 {
                    spared += (13 * new_depth - 27).max(70);
                }
                if f_pat_no_vote() != 0 {
                    spared += (90 - 9 * new_depth).max(11);
                }
                if f_d3_hard_won() != 0 {
                    spared += (16 * new_depth).min(140 - 8 * new_depth).max(16) - PLY * (hard_won && !cut_node) as i32;
                }
                if f_p4_after() != 0 && depth >= 10 && stands != -INF {
                    let middle = 24 * new_depth - 66;
                    spared -= (eff_after() * 2 * (stands - alpha + middle).clamp(-384, 384) / 128).clamp(-PLY, PLY);
                }
                if root {
                    spared += small(eff_settled()) * (self.settled.min(16) - 8) / 8;
                }
                // A reply that refutes the move we are about to play is worth
                // more than any other; the wrong ones stood early in the list.
                if pv_node && ply == 1 && seen as i32 <= refute_moves() {
                    spared -= eff_refute();
                }
                // Does nothing about the threat that the failed null move
                // showed: the reply is known already.
                if quiet && !threat.is_none() && !next.in_check() && !meets(pos, mv, threat) {
                    spared += eff_threat();
                }
                // The more plies the nodes on the way here took off their own
                // depth, the more a look finds that was reduced again.
                if f_dr_lost() != 0 {
                    spared -= path_lost() * (2 * self.stack[s].lost.clamp(0, 4) - 1) / 2;
                }
                // No cutoff ever touched it after these last two moves: a zero
                // there means never seen, not half good. (Not after a null move or
                // at the start: nothing is known of any move there.)
                if quiet {
                    let i = pos.piece_on(mv.from()) * 64 + mv.to();
                    let unseen = |row: usize| (row != CONT_NONE * 768) & (hist_entry(&self.hist.cont, row + i) == 0);
                    if unseen(at.rows[0]) & unseen(at.rows[1]) {
                        spared += eff_unseen();
                    } else if f_dr_new() != 0 {
                        // Nor under these pawns: a move known from elsewhere
                        // alone passes less often than its history says.
                        spared += if self.hist.new_here(pos.pawn_hash, i) { new_more() } else { -new_less() };
                    }
                }
                // Where a cut is expected everything is spared two plies: too
                // much for a capture that loses nothing.
                if f_six() != 0 && cut_node && !quiet && !in_check && pos.see_ge(mv, 0) {
                    spared -= PLY;
                }
                let two = self.stack[s - 2];
                // The second quiet step of a plan whose first step was a late
                // move too, and the evaluation rises: two reductions in a
                // row would hide the plan.
                if quiet && improving && two.spared >= steps_late() && !two.mv.is_noisy() {
                    spared -= eff_steps();
                }
                // Straight back to where the piece came from, and not
                // because something cheaper attacks it: a wasted move.
                if (mv.from() == two.mv.to()) & (mv.to() == two.mv.from()) & !two.mv.is_none() & !two.mv.is_noisy()
                    && quiet
                    && at.danger.stake(pt, mv.from(), mv.to()) <= 0
                {
                    spared += eff_back();
                }
                // One reply has refuted two moves already, and this one does not make it
                // impossible. By our counts such a look finds two thirds of the good moves for
                // its nodes that others find after two replies. What it is spared goes to
                // those: at every depth late looks are as deep as before on average.
                if f_same_reply() != 0 {
                    if !same.is_none() && next.is_pseudo_legal(same) && next.is_legal(same) {
                        spared += SAME_REPLY;
                    } else if !same.is_none() || n_replies >= 2 {
                        spared -= SAME_REPLY;
                    }
                }
                // On a principal variation, now or before, only a share of
                // what speaks against a move counts.
                if spared > 0 {
                    let kept = eff_pv_share() * pv_node as i32 + eff_ttpv_share() * (former_pv && !pv_node) as i32;
                    spared -= spared * kept / 128;
                }
                let look = (new_depth * PLY - spared).clamp(PLY, new_depth.max(1) * PLY + eff_over())
                    + eff_pv_after() * pv_node as i32
                    + eff_pv_first() * (pv_node && seen <= 5) as i32;
                // Far from the leaves, behind a move that has raised alpha (`far`) or where no move is
                // expected to beat alpha (`all`): a whole ply less, whatever the facts above add up to,
                // but never less than one ply. (`spared` below leaves it out: the reply's own rules
                // see the look as it was judged.)
                let judged = look;
                let far = f_far_raise() != 0 && pv_node && !root && !testing && raised > 0 && depth >= far_from();
                let all = f_far_all() != 0 && !pv_node && !cut_node && !root && !testing && depth >= far_all_from();
                let look = if far || all { (look - PLY).max(PLY) } else { look };
                let mut d = plies(look).max(1);
                if f_v_carry() != 0 {
                    let within = (PLY..=new_depth.max(1) * PLY).contains(&(new_depth * PLY - spared));
                    let exact = if within { look } else { d * PLY } + rest;
                    d = plies(exact).max(1);
                    self.stack[s + 1].carried = (exact - d * PLY).max(-PLY / 2);
                }
                looked = d;
                self.stack[s].spared = new_depth * PLY - judged;
                score = -self.search(&next, -alpha - 1, -alpha, d, ply + 1, true);
                self.stack[s].spared = 0;
                if f_d3_hard_won() != 0 && score <= alpha {
                    hard_won |= self.stack[s + 1].refuted_at > 2;
                }
                if score > alpha && !self.stopped {
                    // The first look surprised us; decide how deep the second goes.
                    if !root {
                        new_depth += (score > best_score + again_deeper() + 2 * new_depth) as i32;
                        // The evaluation after the move had promised as much
                        // as the first look found: no surprise, so a ply less
                        // will do to confirm it.
                        let expected = !pv_node && stands >= alpha + again_expected();
                        new_depth -= (score < best_score + again_shallower() || expected) as i32;
                    }
                    if d < new_depth {
                        looked = new_depth;
                        self.hand_on(ply, rest);
                        score = -self.search(&next, -alpha - 1, -alpha, new_depth, ply + 1, !cut_node);
                    }
                }
            } else if !pv_node || seen > 1 {
                let mut d = new_depth - (mv != tt_move && spared > eff_first()) as i32;
                // The more the evaluation lies above beta, the less will show it.
                // (Like idea: Feldmann's chess program Zugzwang, Stockfish, Viridithas.)
                if cut_node && !pv_node && !testing && depth >= lead_depth() {
                    let high = if in_check { 0 } else { (static_eval - beta).clamp(0, 384) };
                    // From ten plies on five times as much changed no more answers
                    // for the worse than for the better (EXPERIMENTS.md).
                    let bold = if f_y6_lead_bold() != 0 && depth >= 10 { 5 } else { 1 };
                    let less = lead_high() * bold * high / 128;
                    if f_v_carry() != 0 {
                        let exact = d * PLY - less + rest;
                        d = plies(exact).max(d.min(1));
                        rest = (exact - d * PLY).max(-PLY / 2);
                    } else if less != 0 {
                        d = plies(d * PLY - less).max(d.min(1));
                    }
                }
                looked = d;
                self.hand_on(ply, rest);
                score = -self.search(&next, -alpha - 1, -alpha, d, ply + 1, !cut_node);
                // Quiescence alone says that this quiet beats alpha, and by
                // little: there it errs most, as it sees no quiet answer.
                if d <= 0 && quiet && score > alpha && score <= alpha + again_leaf() && !self.stopped {
                    looked = 1;
                    score = -self.search(&next, -alpha - 1, -alpha, 1, ply + 1, !cut_node);
                }
            }
            if pv_node && (seen == 1 || score > alpha) {
                self.hand_on(ply, rest);
                score = -self.search(&next, -beta, -alpha, new_depth, ply + 1, false);
            }
            if self.stopped {
                self.keys.pop();
                return 0;
            }
            if tried == 1 {
                first_again = self.stack[s + 1].again;
            }
            // After more than a small subtree what was asked for before it has
            // been pushed out of the near caches again.
            if self.nodes - nodes_before > 64 {
                picker.top_asked = false;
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
                        if f_d3_hard_won() != 0 {
                            self.stack[s].refuted_at = seen as i32;
                        }
                        cut_cost = self.nodes - nodes_before;
                        if f_six() != 0 && quiet && !next.in_check() {
                            let known = self.probe(&next, ply + 1).filter(|e| e.eval != NO_SCORE);
                            foretold = known.map_or(0, |e| -e.eval - beta);
                        }
                        break;
                    }
                }
            }
            if f_same_reply() != 0 {
                let reply = self.stack[s + 1].reply;
                if mv == best_move {
                    (n_replies, same) = (0, Move::NONE);
                } else if !reply.is_none() {
                    if replies[..n_replies].contains(&reply) {
                        same = reply;
                    } else if n_replies < replies.len() {
                        replies[n_replies] = reply;
                        n_replies += 1;
                    }
                }
            }
            if mv != best_move {
                // The reply that refuted it took a piece that had stood there
                // before.
                if picker.stage <= ST_GEN_QUIET
                    && let Some(e) = self.probe(&next, ply + 1)
                    && e.bound & BOUND_LOWER != 0
                    && e.mv.is_capture()
                    && e.mv.to() != mv.to()
                {
                    picker.taken |= bit(e.mv.to());
                }
                if quiet && n_quiets < quiets.len() {
                    quiets[n_quiets].write(mv);
                    if f_six() != 0 {
                        looks[n_quiets].write(looked);
                    }
                    costs[n_quiets].write(self.nodes - nodes_before);
                    n_quiets += 1;
                } else if !quiet && n_noisies < noisies.len() {
                    noisies[n_noisies].write(mv);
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
                self.drawn(ply)
            };
        }

        // No move kept the promise that had cost the node its depth. (Before
        // anything is learned or told: the second search does that. There is one at most,
        // whichever of the three rules asks for it: in it nothing is promised.)
        // `f_dl_again` takes the place of `f_dr_broken`: with both on, it alone decides.
        let broken = if f_dl_again() != 0 {
            looked_won && asked >= 6 && (who_most() == 0 || asked <= who_most()) && plies(extension) >= 0
        } else {
            f_dr_broken() != 0 && promised && asked >= broken_from()
        };
        let again = broken || f_dl_again_two() != 0 && looked_won && asked <= 9 && lost >= 2;
        if again && best_score <= alpha_before && !pv_node && !testing && !root {
            self.once_more(s, door, cutoffs_below, carried);
            let score = self.search(pos, alpha_before, beta, asked, ply, cut_node);
            self.stack[s].again = true;
            return score;
        }
        // An answer nobody expected: a ply more, before it is believed. (Not where
        // the reply it rests on was itself searched twice, or rests on such a one:
        // the same surprise, some plies on, has been paid for. And not without end
        // along a line.)
        let paid = if best_score >= beta { self.stack[s + 1].again } else { first_again };
        if f_dr_surprise() != 0
            && asked >= surprise_from()
            && !promised
            && !whole
            && !pv_node
            && !testing
            && !root
            && (ply as i32) < self.root_depth * 2
            && best_score.abs() < MATE_IN_MAX
            && if cut_node { best_score <= alpha_before && previous.spared < PLY } else { best_score >= beta }
            && !paid
        {
            if best_score >= beta {
                // The move that cut is to be the first one tried.
                let score = (best_score * depth * 128 + beta * beta_weight()) / (depth * 128 + beta_weight());
                self.sh.tt.store(pos.table_key(), best_move, score, raw_eval, self.signed(depth, owed_last), BOUND_LOWER, former_pv, ply);
            }
            self.once_more(s, door, cutoffs_below, carried);
            let score = self.search(pos, alpha_before, beta, asked + 1, ply, cut_node);
            self.stack[s].again = true;
            return score;
        }

        if f_dr_surprise() != 0 && paid && !testing && !root {
            self.stack[s].again = true;
        }

        // Moves were left out for not beating the draw at hand, so that is all
        // the table may be told of them: another path here may have no draw.
        best_score = best_score.max(least);

        // A score far above beta from a shallow search is less certain than
        // its size suggests: pull it towards beta.
        if best_score >= beta && best_score.abs() < MATE_IN_MAX && beta.abs() < MATE_IN_MAX {
            best_score = (best_score * depth * 128 + beta * beta_weight()) / (depth * 128 + beta_weight());
        }

        // ----- What the tables learn from it -----
        // SAFETY: the first `n_quiets` and `n_noisies` slots have been written, each
        // as its count grew past it.
        let (quiets, costs, noisies) = unsafe {
            (quiets[..n_quiets].assume_init_ref(), costs[..n_quiets].assume_init_ref(), noisies[..n_noisies].assume_init_ref())
        };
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
            let pt = pos.piece_on(previous.mv.to()) * 64 + previous.mv.to();
            learn_aloud(&mut self.hist.main[main_index(pos.stm ^ 1, previous.threats, previous.mv)], bonus);
            learn_aloud(&mut self.hist.pawn[previous.pawns + pt], bonus * pawn_rate() / 128);
            if f_dr_new() != 0 {
                self.hist.tick(previous.pawn_hash, pt);
            }
            let rows = self.cont_rows(ply - 1);
            self.learn_cont(pt, &rows, bonus);
        }
        if best_score >= beta {
            self.stack[s].cutoffs += 1;
            if f_same_reply() != 0 {
                self.stack[s].reply = best_move;
            }
            // Reward the move that refuted this node; penalise those tried
            // before it. A cutoff the evaluation did not foresee says more.
            let unforeseen = !in_check && static_eval <= alpha_before;
            let lesson = |mult, sub, max| lesson(depth + unforeseen as i32 * hist_surprise(), mult, sub, max);
            if !best_move.is_noisy() {
                let bonus = lesson(hist_mult(), hist_sub(), hist_max());
                // What the evaluation after the move said already, the tables need not
                // hold; what it denied, they alone can say.
                let bonus = match foretold {
                    _ if f_six() == 0 => bonus,
                    ..0 => bonus * 3 / 2,
                    26.. => bonus * 3 / 4,
                    _ => bonus,
                };
                let malus = lesson(malus_mult(), malus_sub(), malus_max());
                self.learn_quiet(pos, best_move, at, bonus);
                for (i, &q) in quiets.iter().enumerate() {
                    // Blamed for the look it had, not for the depth of the node; a
                    // quarter more in all, so that the sum of blame stays.
                    let malus = if f_six() != 0 {
                        // SAFETY: written together with the quiet itself.
                        let depth = (unsafe { looks[i].assume_init() } + 1).clamp(1, depth.max(1));
                        self::lesson(depth + unforeseen as i32 * hist_surprise(), malus_mult(), malus_sub(), malus_max()) * 5 / 4
                    } else {
                        malus
                    };
                    // Order is to save nodes: what took more of them than the
                    // move that cut is blamed more.
                    let share = if costs[i] > cut_cost { malus_dear() } else { malus_cheap() };
                    let malus = malus * share / 128;
                    self.learn_quiet(pos, q, at, -malus);
                }
            } else {
                let bonus = lesson(capt_mult(), capt_sub(), capt_max());
                learn(&mut self.hist.capt[capt_index(pos, at.danger.by_any, best_move)], bonus);
            }
            let malus = lesson(capt_mult(), capt_sub(), capt_max());
            for &n in noisies {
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
            // A cut rests on the move that made it, anything else on all of them.
            let owed = if best_score >= beta { owed_last } else { owed_before };
            self.sh.tt.store(pos.table_key(), best_move, best_score, raw_eval, self.signed(depth, owed), bound, keep_pv, ply);

            // Teach the correction tables how far off the static evaluation was.
            if !in_check
                && !best_move.is_noisy()
                && !(bound == BOUND_LOWER && best_score <= own_eval)
                && !(bound == BOUND_UPPER && best_score >= own_eval)
                && best_score.abs() < MATE_IN_MAX
            {
                self.learn_correction(pos, ply, best_score - own_eval, depth);
            }
        }
        if root || testing { best_score } else { self.no_less(pos, ply, best_score) }
    }

    /// One iteration at the root, in a window around `guess` that widens until
    /// the score is inside. `first` is the best move so far.
    fn aspire(&mut self, pos: &Position, depth: i32, guess: i32, first: Move) -> i32 {
        self.seldepth = 0;
        if !self.barred.is_empty() {
            self.first = first;
            self.stack[SS].former_pv = true;
            if !pos.in_check() {
                let raw = self.evaluate(pos, 0);
                self.stack[SS].static_eval = self.adjusted(pos, raw, self.correction(pos, 0));
            }
        }
        self.widen(depth, guess, first, |w, alpha, beta, depth| w.search(pos, alpha, beta, depth, 0, false))
    }

    /// The windows of `aspire`: `pass` searches the root in one of them, from
    /// alpha to beta, to a depth.
    fn widen(&mut self, depth: i32, guess: i32, first: Move, pass: impl Fn(&mut Self, i32, i32, i32) -> i32) -> i32 {
        self.root_best = first;
        let mut delta = asp_delta();
        let (mut alpha, mut beta) = (-INF, INF);
        if depth >= 4 {
            delta += guess * guess / asp_score();
            alpha = (guess - delta).max(-INF);
            beta = (guess + delta).min(INF);
        }
        let mut reduction = 0;
        loop {
            let v = pass(self, alpha, beta, (depth - reduction).max(1));
            if self.stopped {
                return v;
            }
            if v <= alpha {
                // No move is worth as much, so neither is one that an earlier
                // pass found better than `first`: a stop may not play it.
                self.root_best = first;
                beta = (alpha + beta) / 2;
                alpha = (v - delta).max(-INF);
                reduction = 0;
            } else if v >= beta {
                // The time is up and the best move is the same: the rest of the iteration
                // would hardly change the answer. (Counted: it happens in 14 to 34% of our
                // searches and saves 3 to 5% of their time.)
                if depth >= 8
                    && self.bound_will_do
                    && self.barred.is_empty()
                    && self.root_best == first
                    && v.abs() < MATE_IN_MAX
                    && self.target_ms != f64::MAX
                    && self.spent_ms() as f64 >= self.target_ms
                {
                    self.over = true;
                    return v;
                }
                beta = (v + delta).min(INF);
                reduction = (reduction + 1).min(3);
            } else {
                return v;
            }
            delta += delta * asp_grow() / 128;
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
        self.stack = [EMPTY_STACK; MAX_PLY + SS + 4];
        self.hist.low.fill(0);
        self.null_floor = 0;
        if hist_keep() < 100 {
            for e in &mut self.hist.main {
                wane(e, hist_keep());
            }
        }
        self.net = self.sh.network(self.id);
        if let Some(net) = self.net {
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
            } else if let Some((soft, hard)) = limits.budget(pos.stm, pos.occ().count_ones()) {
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
        self.target_ms = f64::MAX;
        self.bound_will_do = wanted == 1 && limits.soft_nodes.is_none();
        self.over = false;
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

        for depth in 1..=max_depth {
            self.root_depth = depth;
            self.draw = -(result.score * draw_share() / 128).clamp(-draw_most(), draw_most());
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
            // The first iterations know less than the search before did.
            if depth >= plan_from() {
                self.plan = [[0; 64]; 2];
                for (i, mv) in self.pv[..self.pv_len[0].min(plan_moves() as usize)].iter().enumerate().filter(|(_, m)| !m.is_noisy()) {
                    self.plan[pos.stm ^ (i & 1)][mv.from()] |= 1 << mv.to();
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
                        // Cut short, the iteration has only shown that the move is worth this at least.
                        let bound = if self.over { " lowerbound" } else { "" };
                        self.print_info(depth, self.seldepth, number, score, bound, &self.pv[..self.pv_len[0]]);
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
                    if depth == 1 {
                        expected.fill(now);
                    }
                    expected[depth as usize % TRAVEL] = now;
                    let (lo, hi) = expected.iter().fold((now, now), |(lo, hi), &e| (lo.min(e), hi.max(e)));
                    let scale = (tm_share() as f64 / 100.0 - frac)
                        * (tm_travel() as f64 / 1000.0)
                        * (hi - lo).max(3.0).sqrt();
                    let target = soft_ms as f64 * scale;
                    self.target_ms = if self.held.is_none() { target } else { f64::MAX };
                    // (A score that has risen would win more time here.)
                    if self.time_is_up(target) || self.over {
                        break;
                    }
                }
                if limits.soft_nodes.is_some_and(|n| self.nodes >= n) {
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

/// The workers of a search. Each is made by a thread at its place, so that its
/// tables lie there.
pub fn workers(sh: &Arc<Shared>) -> Vec<Box<Worker>> {
    let made: Vec<Mutex<Option<Box<Worker>>>> = sh.nodes.iter().map(|_| Mutex::default()).collect();
    sh.crew.share(made.len(), |id| *made[id].lock().unwrap() = Some(Box::new(Worker::new(id, sh.clone()))));
    made.into_iter().map(|w| w.into_inner().unwrap().unwrap()).collect()
}

/// Forget everything the workers have learned (new game).
pub fn clear(workers: &mut [Box<Worker>]) {
    let sh = workers[0].sh.clone();
    for answer in &sh.told {
        answer.store(0, Relaxed);
    }
    let workers: Vec<_> = workers.iter_mut().map(Mutex::new).collect();
    sh.crew.share(workers.len(), |id| workers[id].lock().unwrap().clear());
}

/// So many helpers are started by a thread of their own.
#[cfg(not(single))]
const MANY_HELPERS: usize = 16;

/// Stack of a helper thread: the search recurses deeply.
#[cfg(not(single))]
const HELPER_STACK: usize = 16 << 20;

/// Run a search on all workers; the first is the main thread and decides
/// when to stop. Its result goes to `answer` at once: a helper that the
/// operating system keeps from running must not cost time on the clock. The
/// function returns the result when the helpers have ended too.
#[cfg(not(single))]
pub fn go(workers: &mut [Box<Worker>], pos: &Position, limits: &Limits, answer: impl FnOnce(&SearchResult)) -> SearchResult {
    go_with(workers, pos, limits, HELPER_STACK, answer)
}

/// `go` with helpers of the given stack size. A helper that the system
/// refuses (its limit of threads or memory is reached) is done without.
#[cfg(not(single))]
fn go_with(workers: &mut [Box<Worker>], pos: &Position, limits: &Limits, stack: usize, answer: impl FnOnce(&SearchResult)) -> SearchResult {
    let sh = workers[0].sh.clone();
    sh.tt.new_search();
    for n in &sh.nodes {
        n.store(0, Relaxed);
    }
    let (main, helpers) = workers.split_first_mut().unwrap();
    sh.crew.settle(0);
    for h in helpers.iter_mut() {
        h.keys.clone_from(&main.keys);
    }
    let sh = &sh;
    let result = std::thread::scope(|scope| {
        let many = helpers.len() > MANY_HELPERS;
        let start = move || {
            for h in helpers {
                // A search that is over needs no more of them.
                if many && sh.stop.load(Relaxed) {
                    break;
                }
                let helper_limits =
                    Limits { silent: true, multi_pv: limits.multi_pv, searchmoves: limits.searchmoves.clone(), ..Limits::default() };
                let id = h.id;
                let started = std::thread::Builder::new().stack_size(stack).spawn_scoped(scope, move || {
                    sh.crew.settle(id);
                    h.iterate(pos, &helper_limits)
                });
                if let Err(e) = started {
                    if !limits.silent {
                        println!("info string searching with {id} threads, the system refuses another: {e}");
                    }
                    break;
                }
            }
        };
        // To start hundreds of threads takes milliseconds, which the main
        // thread does not wait for. A system that refuses this one thread
        // would have refused the others.
        if !many {
            start();
        } else if let Err(e) = std::thread::Builder::new().spawn_scoped(scope, start) {
            println!("info string searching with 1 thread, the system refuses another: {e}");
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
mod period_tests {
    use super::*;

    /// Whatever stands on the board, the plan for a period of moves may not
    /// leave less than an eighth of the usual rest at the control.
    #[test]
    fn a_period_has_time_for_its_last_moves() {
        for start in 2..=32 {
            for falls in [1.0, fall()] {
                // Our searches take up to a fifth more than an even share.
                let (mut rest, mut usual) = (1.0, 1.0);
                for n in 0..40 {
                    let to_go = 40 - n as u64;
                    let men = (start as f64 * falls.powi(n)).round() as u32;
                    rest *= 1.0 - 1.2 * portion(men, to_go) / (to_go + 2) as f64;
                    usual *= 1.0 - 1.2 / (to_go + 2) as f64;
                }
                assert!(rest > usual / 8.0, "{start} men: {rest:.4} of {usual:.4}");
            }
            assert_eq!(portion(start, 1), 1.0);
        }
    }

    /// In 200 moves, however long the searches take, none brings the clock
    /// below the reserve of `budget`, one and a half increments. Without an
    /// increment the last moves have to live on its second: two fifths of it
    /// are left if every one runs up to its hard stop. A stall of half a
    /// second is survived there, and made good within ten moves.
    #[test]
    fn a_reserve_stays_on_the_clock() {
        for (base, inc) in [(10_000, 100), (60_000, 600), (120_000, 1000), (180_000, 2000), (180_000, 0)] {
            let least = if inc > 0 { inc * 3 / 2 } else { 400 };
            // Percent of the target; the last is always the hard stop.
            for takes in [30, 60, 100, 160, 1_000_000] {
                let mut limits = Limits { overhead: 30, inc: [inc; 2], ..Limits::default() };
                let mut play = |clock: u64, n: i32| {
                    limits.time[WHITE] = Some(clock);
                    let men = (32.0 * fall().powi(n)).max(2.0).round() as u32;
                    let (soft, hard) = limits.budget(WHITE, men).unwrap();
                    clock - (soft * takes / 100).min(hard)
                };
                let mut clock = base;
                for n in 0..200 {
                    let left = play(clock, n);
                    assert!(left >= least, "{base}+{inc}, {takes}%: {left} after move {n}");
                    clock = left + inc;
                }
                if inc >= 600 {
                    clock = least + inc - 500;
                    let after = (0..10).map(|_| {
                        let left = play(clock, 100);
                        clock = left + inc;
                        left
                    });
                    let after: Vec<u64> = after.collect();
                    assert!(after.iter().all(|&left| left > 300) && after[9] >= least, "{base}+{inc}, {takes}%: {after:?}");
                }
            }
        }
    }

    /// Under the plan a game of the usual length leaves less on the clock, and
    /// one of 250 moves still has some, also if every search takes its target.
    #[test]
    fn a_plan_spends_the_clock_and_no_more() {
        for (base, gain) in [(60_000.0, 600.0), (120_000.0, 1000.0), (180_000.0, 0.0), (180_000.0, 20.0)] {
            // What is left after so many moves by the plan or by the usual
            // rule, if a search takes this of its target.
            let left = |plan: bool, moves: i32, takes: &dyn Fn(f64) -> f64| {
                let mut clock: f64 = base;
                for n in 0..moves {
                    let men = (32.0 * fall().powi(n)).max(2.0);
                    let usual = 0.82 * (clock / 22.0 + 0.75 * gain);
                    let share = if plan { planned(men.round() as u32, clock, gain, usual) } else { 1.0 };
                    clock -= usual * share * takes(men);
                    assert!(clock > 0.0, "{base} {gain}: move {n}");
                    clock += gain;
                }
                clock / base
            };
            let usual = left(false, 60, &taken) * if gain >= 50.0 { 0.75 } else { 1.0 };
            assert!((0.1..usual).contains(&left(true, 60, &taken)), "{base} {gain}");
            assert!(left(true, 250, &taken) > 0.004, "{base} {gain}");
            left(true, 250, &|_| 1.0);
        }
        for men in 2..=64 {
            for free in [-1e6, 0.0, 1.0, 1e3, 1e9] {
                for gain in [0.0, 20.0, 100.0, 1e6] {
                    let share = planned(men, free, gain, 0.82 * (free / 22.0 + 0.75 * gain));
                    let most = if gain >= tm_plan_inc() as f64 { tm_plan_most() } else { tm_plan_bare() };
                    let bounds = tm_plan_least() as f64 / 100.0..=most as f64 / 100.0;
                    assert!(bounds.contains(&share), "{men} men, {free} {gain}: {share}");
                }
            }
        }
    }
}

#[cfg(all(test, not(single)))]
mod thread_tests {
    use super::*;

    /// A system that refuses a helper thread costs that thread, not the game.
    #[test]
    fn answers_when_a_helper_is_refused() {
        crate::tests::init();
        let sh = Shared::new(1, 3);
        let mut workers = workers(&sh);
        let limits = Limits { depth: Some(4), silent: true, ..Limits::default() };
        // No machine has room for a stack of half its address space.
        let result = go_with(&mut workers, &Position::startpos(), &limits, isize::MAX as usize & !0xFFFF, |_| ());
        assert!(result.depth == 4 && !result.best.is_none());
    }

    /// Places that this machine may not have, and more threads than it has
    /// processors: every thread searches, again and again, and is done when
    /// the search is.
    #[test]
    fn a_crew_spread_over_places_searches() {
        crate::tests::init();
        let sh = Shared::with(1, crate::machine::imagined(&[2, 1, 1], 20));
        assert_eq!(sh.networks.len(), 3);
        let mut all = workers(&sh);
        assert!(all.iter().enumerate().all(|(i, w)| w.id == i && std::ptr::from_ref(&**w).addr() % 4096 == 0));
        std::thread::scope(|scope| {
            // On a thread that may be told where to run.
            scope.spawn(|| {
                for _ in 0..3 {
                    sh.stop.store(false, Relaxed);
                    let limits = Limits { movetime: Some(20), silent: true, ..Limits::default() };
                    let result = go(&mut all, &Position::startpos(), &limits, |_| ());
                    assert!(result.depth > 0 && !result.best.is_none());
                    // Those that were started before it was over, in order.
                    assert!(sh.nodes[0].load(Relaxed) > 0);
                }
                clear(&mut all);
                assert!(all.iter().all(|w| w.hist.main.iter().chain(&w.hist.cont).all(|&e| e == 0)));
            });
        });
    }
}

#[cfg(test)]
mod drift_tests {
    #[allow(unused_imports)]
    use super::*;

    /// A sheet knows its own pawns' moves and starts anew for others in its place.
    #[test]
    fn sheets_of_pawns() {
        let mut hist = Histories::new();
        let (one, two) = (77u64, 77 + SHEETS as u64);
        assert!(hist.new_here(one, 0) && hist.new_here(one, 767));
        hist.tick(one, 0);
        hist.tick(one, 767);
        assert!(!hist.new_here(one, 0) && !hist.new_here(one, 767) && hist.new_here(one, 64));
        assert!(hist.new_here(two, 0));
        hist.tick(two, 5);
        assert!(!hist.new_here(two, 5) && hist.new_here(two, 0) && hist.new_here(one, 0));
        // No structure at all is not one that was taught.
        assert!(hist.new_here(0, 0));
    }

    /// A second search of a node finds what the move into it had left, and the first
    /// one's cutoffs below are not held against its moves.
    #[test]
    fn a_second_search_starts_clean() {
        crate::tests::init();
        let mut w = Worker::new(0, Shared::new(1, 1));
        let s = 5 + SS;
        w.stack[s].number = 7;
        (w.stack[s].lost, w.stack[s].extended) = (2, 5);
        let door = w.stack[s];
        (w.stack[s].number, w.stack[s].lost, w.stack[s].extended, w.stack[s].cutoffs, w.stack[s + 1].cutoffs) = (3, 4, 8, 6, 9);
        w.once_more(s, Some(door), 1, 300);
        let now = w.stack[s];
        assert_eq!((now.number, now.lost, now.extended, now.cutoffs, now.whole, now.carried, w.stack[s + 1].cutoffs), (7, 2, 5, 6, true, 300, 1));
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
        let hist = &mut *w.hist;
        for table in [&mut hist.main[..], &mut hist.pawn[..], &mut hist.cont[..], &mut hist.low[..]] {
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
                    low: [None, Some(next() as usize % LOW_PLIES * 4096)][next() as usize % 2],
                };
                let mut both = [const { Vec::new() }; 2];
                for (plain, keys) in both.iter_mut().enumerate() {
                    let mut picker = Picker::new(Move::NONE, false);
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

    /// `own_size` gives the network's own answer; without it the factors by the
    /// men on the board and for a pawn on the seventh are in it.
    #[cfg(embedded_net)]
    #[test]
    fn own_size_is_the_networks_answer() {
        crate::tests::init();
        // Not made the network of the process: other tests count on the hand-written evaluation.
        let net = nnue::bundled_for_tests();
        let mut w = Worker::new(0, Shared::new(1, 1));
        w.net = Some(net);
        for fen in ["8/5pk1/8/8/3N4/8/5PK1/8 w - - 0 1", "8/4P1k1/8/8/3r4/8/5PK1/4R3 w - - 0 1", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKB1R b KQkq - 0 1"] {
            let pos = Position::from_fen(fen).unwrap();
            let own = nnue::evaluate_fresh(net, &pos);
            w.nnue.reset(net, &pos);
            w.own_size = true;
            assert_eq!(w.evaluate(&pos, 0), own, "{fen}");
            w.own_size = false;
            assert_ne!(w.evaluate(&pos, 0), own, "{fen}");
        }
    }

    /// Standing pat in quiescence is the evaluation's word, and no second one
    /// for it: a capture that beat beta there is.
    #[test]
    fn standing_pat_does_not_vouch_for_the_evaluation() {
        crate::tests::init();
        let pos = Position::from_fen("6k1/5ppp/8/8/8/3p4/4P1PP/6K1 w - - 0 1").unwrap();
        let mut w = Worker::new(0, Shared::new(16, 1));
        let raw = w.evaluate(&pos, 1);
        let take = pos.parse_move("e2d3").unwrap();
        let mut nodes = |mv: Move| {
            w.sh.tt.clear();
            w.sh.tt.store(pos.table_key(), mv, raw + 400, raw, 0, BOUND_LOWER, false, 1);
            w.nodes = 0;
            w.search(&pos, raw - 1, raw, 1, 1, true);
            w.nodes
        };
        assert_eq!(nodes(take), 1);
        assert!(nodes(Move::NONE) > 1);
    }

    /// What standing pat leaves in the table is known from what a capture, a
    /// search or an upper bound leaves there.
    #[test]
    fn standing_pat_is_told_from_a_search() {
        crate::tests::init();
        let pos = Position::from_fen("6k1/5ppp/8/8/8/3p4/4P1PP/6K1 w - - 0 1").unwrap();
        let take = pos.parse_move("e2d3").unwrap();
        let sh = Shared::new(1, 1);
        let left = |mv: Move, depth: i32, bound: u8| {
            sh.tt.clear();
            sh.tt.store(pos.table_key(), mv, 40, 30, depth, bound, false, 1);
            sh.tt.probe(pos.table_key(), 1).unwrap().stood_pat()
        };
        assert!(left(Move::NONE, 0, BOUND_LOWER));
        assert!(!left(take, 0, BOUND_LOWER));
        assert!(!left(Move::NONE, 1, BOUND_LOWER));
        assert!(!left(Move::NONE, 0, BOUND_UPPER));
        // And quiescence itself leaves it so.
        sh.tt.clear();
        let mut w = Worker::new(0, sh.clone());
        let eval = w.evaluate(&pos, 1);
        w.qsearch(&pos, eval - 400, eval - 399, 1);
        assert!(sh.tt.probe(pos.table_key(), 1).unwrap().stood_pat());
    }

    /// A lead that only the correction makes cuts nothing, and an upper bound in
    /// the hash table does not vouch for it.
    #[test]
    fn an_upper_bound_does_not_vouch_for_a_lead() {
        crate::tests::init();
        let pos = Position::from_fen("6k1/5ppp/8/8/8/8/3P1PPP/6K1 w - - 0 1").unwrap();
        let mut w = Worker::new(0, Shared::new(16, 1));
        let raw = w.evaluate(&pos, 1);
        for _ in 0..200 {
            w.learn_correction(&pos, 1, 128, 20);
        }
        let own = w.adjusted(&pos, raw, w.correction(&pos, 1));
        assert!(own > raw + 60, "{own} {raw}");
        let beta = raw + 5;
        let some = pos.legal_moves().as_slice()[0];
        let mut nodes = |bound: u8, score: i32| {
            w.sh.tt.clear();
            w.sh.tt.store(pos.table_key(), some, score, raw, 0, bound, false, 1);
            w.nodes = 0;
            w.search(&pos, beta - 1, beta, 1, 1, true);
            w.nodes
        };
        assert!(nodes(BOUND_UPPER, own - 2) > 1);
        assert_eq!(nodes(BOUND_LOWER, own + 200), 1);
    }

    /// Nor is the second look answered by what a pass left in the hash table
    /// when the same position was searched less deep, as the check before this
    /// one was (0.3.2 before its mend). A pass leaves nothing in a squeeze. The
    /// look itself does believe a lower bound it finds: it can only be a move's.
    #[test]
    fn a_pass_does_not_confirm_itself() {
        crate::tests::init();
        for (fen, mv, least) in [
            ("8/8/6p1/6N1/7K/4kP2/8/8 b - - 0 11", "e3f4", -90),
            ("8/2p5/2P5/pBk5/K7/8/8/8 b - - 4 5", "c5b6", -90),
            ("8/8/4p3/4k3/3R4/2p5/1nK5/8 w - - 2 6", "c2c3", 90),
        ] {
            let before = Position::from_fen(fen).unwrap();
            let mv = before.parse_move(mv).unwrap();
            let beta = -least;
            let mut w = Worker::new(0, Shared::new(16, 1));
            w.keys.push(before.hash);
            for depth in 1..=18 {
                w.sh.tt.new_search();
                w.stack = [EMPTY_STACK; MAX_PLY + SS + 4];
                w.root_depth = depth;
                let mut next = before;
                w.play(&before, &mut next, mv, 0);
                let score = w.search(&next, beta - 1, beta, depth, 1, true);
                assert!(depth < 5 || score < beta, "{fen} depth {depth}: {score}");
                let left = w.probe(&next, 1);
                assert!(
                    depth < 5 || left.is_none_or(|e| e.bound != BOUND_LOWER || e.score < beta),
                    "{fen} depth {depth}: the table says beta is beaten"
                );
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
            for (alpha, beta) in [(-3000, 3000), (200, 201)] {
                if alpha > 0 && f_y6_draw_floor() == 0 {
                    continue;
                }
                let mut w = Worker::new(0, Shared::new(1, 1));
                w.keys.clone_from(&keys);
                w.root_depth = depth.max(1);
                // The second time the hash table may answer.
                for _ in 0..2 {
                    let score = w.search(&pos, alpha, beta, depth, 3, false);
                    assert!(score >= 0, "depth {depth}, above {alpha}: {score}");
                }
            }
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

    /// An entry tells praise from blame from no lesson at all, whatever its size and
    /// sign, and gives back the sum of its lessons.
    #[test]
    fn an_entry_without_a_lesson_has_no_last_word() {
        for v in -16384..16384i16 {
            let word = match v as i32 & 3 {
                PRAISED => LAST_WORD,
                BLAMED => -LAST_WORD,
                _ => 0,
            };
            assert_eq!((aloud(v), silent(aloud(v))), (v + word, v));
        }
        let mut e = 0;
        hint(&mut e, 700);
        assert_eq!(e, 700, "an evaluation is no verdict");
        learn_aloud(&mut e, 700);
        assert!(e > 1400 + LAST_WORD - 100 && e & 3 == PRAISED as i16, "{e}");
        hint(&mut e, -400);
        assert_eq!(e & 3, PRAISED as i16);
        learn_aloud(&mut e, -400);
        assert!(e < 700 - LAST_WORD + 100 && e & 3 == BLAMED as i16, "{e}");
        while e != 0 {
            let before = silent(e).abs();
            wane(&mut e, 80);
            assert!(silent(e).abs() < before);
        }
    }

    /// In a squeeze passing beats beta and no move does: the null move must
    /// not cut there. The side that has just moved holds the draw or the win
    /// by leaving the other nothing but bad moves. (All three were found in
    /// this engine's own games and endings; without a second look the cut
    /// stands at every depth.)
    #[test]
    fn passing_does_not_save_a_squeezed_side() {
        crate::tests::init();
        for (fen, mv, least) in [
            ("8/8/6p1/6N1/7K/4kP2/8/8 b - - 0 11", "e3f4", -90),
            ("8/2p5/2P5/pBk5/K7/8/8/8 b - - 4 5", "c5b6", -90),
            ("8/8/4p3/4k3/3R4/2p5/1nK5/8 w - - 2 6", "c2c3", 90),
        ] {
            let before = Position::from_fen(fen).unwrap();
            let mv = before.parse_move(mv).unwrap();
            for depth in 5..=12 {
                let mut w = Worker::new(0, Shared::new(1, 1));
                w.root_depth = depth;
                let mut next = before;
                w.play(&before, &mut next, mv, 0);
                w.keys.push(before.hash);
                let score = w.search(&next, -least - 1, -least, depth, 1, true);
                assert!(score < -least, "{fen} depth {depth}: {score}");
                assert!(w.stack.iter().all(|s| !s.must_move) && w.keys.len() == 1 && w.null_floor == 0);
            }
        }
    }

    /// In a squeeze an accepted null-move cut leaves in the hash table what a
    /// move is worth there, not what passing is. Here, against a low bar, the
    /// cut is right at every depth, but passing is worth 732 and moving
    /// nothing: from depth 11 on, where the look sees it, no entry may say
    /// that a higher bar is beaten too.
    #[test]
    fn a_pass_in_a_squeeze_leaves_no_score() {
        crate::tests::init();
        let before = Position::from_fen("8/8/2K5/4r3/5k2/6N1/8/8 w - - 6 4").unwrap();
        let mv = before.parse_move("c6d6").unwrap();
        let mut w = Worker::new(0, Shared::new(16, 1));
        for depth in 1..=14 {
            w.sh.tt.new_search();
            w.stack = [EMPTY_STACK; MAX_PLY + SS + 4];
            w.root_depth = depth + 1;
            w.keys = vec![before.hash];
            let mut next = before;
                w.play(&before, &mut next, mv, 0);
            w.stack[SS].number = 1;
            assert!(w.search(&next, -148, -147, depth, 1, true) >= -147, "depth {depth}");
            let left = w.probe(&next, 1).unwrap();
            assert!(depth < 11 || left.bound != BOUND_LOWER || left.score < 95, "depth {depth}: {}", left.score);
        }
    }

    /// Black's king is shut in and its rook tied to it: when the pawns have
    /// made their last moves it is mate. A pass would put that off for ever.
    #[test]
    fn pawn_moves_only_count_down_to_a_squeeze() {
        crate::tests::init();
        for (fen, squeezed) in [
            ("8/8/p1p5/1p5p/1P5p/8/PPP2K1p/5Rrk b - - 1 1", true),
            ("8/8/p7/2P5/1pP4p/1P5p/P4K1p/5Rrk b - - 0 5", true),
            // No pawn can move.
            ("8/8/8/p7/PpP5/1P5p/5K1p/5Rrk b - - 0 5", true),
            // The king has a move, the rook has more than one, or there is a second piece.
            ("8/8/p7/2P5/1pP4p/1P5p/P4K2/5Rrk b - - 0 5", false),
            ("2R5/8/p7/2P5/1pP4p/1P5p/P4K1p/r6k b - - 0 5", false),
            ("n7/8/p7/2P5/1pP4p/1P5p/P4K1p/5Rrk b - - 0 5", false),
        ] {
            assert_eq!(Worker::squeezed(&Position::from_fen(fen).unwrap()), squeezed, "{fen}");
        }
    }

    /// Stopped at any node, a search leaves nothing of a second look behind.
    #[test]
    fn a_stop_leaves_no_trace_of_a_second_look() {
        crate::tests::init();
        let pos = Position::from_fen("8/8/6p1/6N1/5k1K/5P2/8/8 w - - 1 12").unwrap();
        for limit in 1..400 {
            let mut w = Worker::new(0, Shared::new(1, 1));
            w.root_depth = 9;
            w.node_limit = limit;
            w.stack[SS].mv = Move::new(20, 29, QUIET);
            w.search(&pos, 89, 90, 9, 1, true);
            assert!(w.stack.iter().all(|s| !s.must_move) && w.keys.is_empty() && w.null_floor == 0, "{limit} nodes");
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
mod shared_tests {
    use super::*;

    /// Run `test` with the stack a search needs.
    fn deep(test: impl FnOnce() + Send + 'static) {
        crate::tests::init();
        std::thread::Builder::new().stack_size(32 << 20).spawn(test).unwrap().join().unwrap();
    }

    /// A thread of a crew of two, and its table.
    fn one_of_two(id: usize) -> Worker {
        Worker::new(id, Shared::new(1, 2))
    }

    /// An answer kept in common speaks for its own position and move, for a bar
    /// on the same side of its score, and for no deeper look: but another thread's
    /// may lack one ply, where it only steers.
    #[test]
    fn an_answer_holds_where_it_was_asked() {
        crate::tests::init();
        let (pos, mv) = (Position::startpos(), Move::new(12, 28, DOUBLE_PUSH));
        let ((at, mark), other) = (told_at(&pos, mv), told_at(&pos, Move::new(11, 27, DOUBLE_PUSH)));
        assert!(at < TOLD && other.1 != mark);
        for score in [-31_000, -300, -1, 0, 1, 250, 31_000] {
            for look in [1, 7, 120] {
                let alone = answer(mark, 1, score + 5, look, score);
                let not = answer(mark, 1, score - 5, look, score);
                for (known, bar, asked, holds) in [
                    (alone, score + 1, look, true),
                    (alone, score, look, false),
                    (alone, score + 1, look + 1, false),
                    (not, score, look, true),
                    (not, score + 1, look, false),
                    (not, score, look + 1, false),
                    (not, score, (look - 1).max(1), true),
                ] {
                    // Its own thread, and others where a cut would rest on it.
                    for (id, beta) in [(1, score + 9), (1, score), (0, score), (129, score + 9)] {
                        let case = format!("{score} {bar} {look} {asked}, thread {id}, beta {beta}");
                        assert_eq!(answers(known, mark, id, bar, beta, asked), holds.then_some(score), "{case}");
                        assert_eq!(answers(known, other.1, id, bar, beta, asked), None);
                    }
                }
                let lacking = |known: u64, asked: i32| answers(known, mark, 0, score, score + 1, asked);
                assert_eq!([lacking(not, look + 1), lacking(not, look + 2), lacking(alone, look + 1)], [Some(score), None, None]);
            }
        }
        // An empty place knows nothing, not even for the mark 0.
        assert_eq!(answers(0, 0, 0, -5, 9, 1), None);
    }

    /// The first thread borrows one ply from a marked result: not two, not from
    /// its own, not where a move has to be found, and no helper ever does.
    #[test]
    fn one_ply_is_lent_to_the_first_thread() {
        deep(|| {
            let pos = Position::from_fen("r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3").unwrap();
            let some = pos.parse_move("f1b5").unwrap();
            for (id, told, asked, must_move, taken, owes) in [
                (0, 9 | LENT, 9, false, true, false),
                (0, 9 | LENT, 10, false, true, true),
                (0, 9 | LENT, 11, false, false, false),
                (0, 9 | LENT, 10, true, false, false),
                (0, 6 | LENT, 7, false, false, false),
                (0, 9, 9, false, true, false),
                (0, 9, 10, false, false, false),
                (1, 9 | LENT, 9, false, true, false),
                (1, 9 | LENT, 10, false, false, false),
            ] {
                let mut w = one_of_two(id);
                w.root_depth = 12;
                w.node_limit = 5000;
                w.stack[1 + SS].must_move = must_move;
                w.sh.tt.store(pos.table_key(), some, 700, 20, told, BOUND_LOWER, false, 1);
                let score = w.search(&pos, 599, 600, asked, 1, false);
                let case = format!("thread {id}, told {told}, asked {asked}, {must_move}");
                assert_eq!(w.nodes == 1 && score == 700, taken, "{case}");
                assert_eq!(w.nodes == 1 && w.borrowed != 0, owes, "{case}");
            }
        });
    }

    /// What rests on a borrowed ply is told a ply less deep and marked, whether
    /// all moves failed or one cut. Without a loan the whole depth is told.
    #[test]
    fn a_borrowed_ply_is_owed() {
        deep(|| {
            let pos = Position::from_fen("r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3").unwrap();
            for (child, bound) in [(700, BOUND_LOWER), (-700, BOUND_UPPER)] {
                // A cut nobody expected is looked at again a ply deeper, so there all is known a ply deeper.
                let more = (f_dr_surprise() != 0 && bound == BOUND_UPPER) as i32;
                for (id, told, left) in [(0, 8 | LENT, 9 | LENT), (0, 9, 10), (1, 9 | LENT, 10 | LENT), (1, 9, 10 | LENT)] {
                    let mut w = one_of_two(id);
                    w.root_depth = 12;
                    for &mv in pos.legal_moves().as_slice() {
                        let mut next = pos;
                        next.make(mv);
                        w.sh.tt.store(next.table_key(), Move::NONE, child, 0, told + more, bound, false, 2);
                    }
                    let beta = if bound == BOUND_LOWER { 600 } else { 300 };
                    let score = w.search(&pos, beta - 1, beta, 10, 1, false);
                    assert_eq!(score >= beta, bound == BOUND_UPPER);
                    let e = w.sh.tt.probe(pos.table_key(), 1).unwrap();
                    assert_eq!(e.depth | if e.lent { LENT } else { 0 }, left + more, "thread {id}, children {child} at {told}");
                }
            }
        });
    }

    /// A pass lends nothing: what a helper tells of one is no deeper for the
    /// first thread than for itself, or passing would vouch for passing.
    #[test]
    fn a_pass_lends_nothing() {
        deep(|| {
            let pos = Position::from_fen("r1bqkb1r/pppp1ppp/2n2n2/4p3/2B1P3/2N2N2/PPPP1PPP/R1BQK2R w KQkq - 6 5").unwrap();
            let mut w = one_of_two(1);
            w.root_depth = 14;
            w.stack[SS].mv = pos.parse_move("d2d3").unwrap();
            let raw = w.evaluate(&pos, 1);
            let beta = raw - 60;
            assert!(w.search(&pos, beta - 1, beta, 14, 1, true) >= beta);
            let e = w.sh.tt.probe(pos.table_key(), 1).unwrap();
            assert!(e.mv.is_none() && e.bound == BOUND_LOWER && e.score >= beta && !e.lent, "no pass has cut here");
        });
    }

    /// In a squeeze no crew may believe that passing saves the side to move:
    /// neither from its own table nor from each other's results.
    #[test]
    fn a_crew_is_not_saved_by_a_pass() {
        deep(|| {
            for threads in [1, 2, 4] {
                let sh = Shared::new(16, threads);
                let mut all = workers(&sh);
                for (fen, mv, least) in [
                    ("8/8/6p1/6N1/7K/4kP2/8/8 b - - 0 11", "e3f4", -90),
                    ("8/2p5/2P5/pBk5/K7/8/8/8 b - - 4 5", "c5b6", -90),
                    ("8/8/4p3/4k3/3R4/2p5/1nK5/8 w - - 2 6", "c2c3", 90),
                ] {
                    let mut pos = Position::from_fen(fen).unwrap();
                    let before = pos.hash;
                    pos.make(pos.parse_move(mv).unwrap());
                    for depth in [6, 9, 12, 15] {
                        for w in &mut all {
                            w.keys = vec![before];
                        }
                        sh.stop.store(false, Relaxed);
                        sh.tt.new_search();
                        let limits = Limits { depth: Some(depth), silent: true, ..Limits::default() };
                        let score = go(&mut all, &pos, &limits, |_| ()).score;
                        assert!(score < -least, "{threads} threads, {fen} depth {depth}: {score}");
                        let left = sh.tt.probe(pos.table_key(), 0).unwrap();
                        assert!(left.bound != BOUND_LOWER || left.score < -least, "{threads} threads, {fen}: the table");
                    }
                    clear(&mut all);
                }
            }
        });
    }

    /// One thread has nobody to ask, to tell or to borrow from.
    #[test]
    fn a_lone_thread_notices_nothing() {
        deep(|| {
            let mut w = Worker::new(0, Shared::new(4, 1));
            let limits = Limits { depth: Some(12), silent: true, ..Limits::default() };
            w.iterate(&Position::startpos(), &limits);
            assert!(w.borrowed == 0 && w.sh.told.is_empty());
        });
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
        let entry = TTEntry { mv, score: 30, eval: 20, depth: 8, bound: BOUND_LOWER, pv: false, lent: false };
        let s = 2 + SS;
        for (n, slot) in [s, s + 1].into_iter().enumerate() {
            (w.stack[slot].cutoffs, w.stack[slot].static_eval) = (70 + n as i32, 20);
        }
        w.root_depth = 8;
        w.singular(&pos, &entry, 0, 8, 2, true, false);
        for (n, slot) in [s, s + 1].into_iter().enumerate() {
            let left = &w.stack[slot];
            assert!(left.excluded.is_none(), "{n}");
            assert_eq!((left.cutoffs, left.static_eval), (70 + n as i32, 20));
        }
        assert!(w.keys.is_empty());
    }

    /// The table answers the test of the hash move only by another move, from deep enough for
    /// what the score is used for, and not near the end of the fifty moves.
    #[test]
    fn a_known_rival_answers_the_test() {
        crate::tests::init();
        let w = Worker::new(0, Shared::new(1, 1));
        let mut pos = Position::startpos();
        let (hash, rival) = (pos.parse_move("e2e4").unwrap(), pos.parse_move("d2d4").unwrap());
        let (bar, beta, look) = (10, 50, 8);
        let ask = |pos: &Position, mv| w.known_rival(pos, mv, bar, beta, look, 2);
        let tell = |pos: &Position, score: i32, depth, bound| {
            w.sh.tt.clear();
            w.sh.tt.store(pos.table_key_after(rival), Move::NONE, -score, 0, depth, bound, false, 3);
        };
        tell(&pos, 60, look - 1, BOUND_UPPER);
        assert_eq!(ask(&pos, hash), Some(60));
        assert_eq!(ask(&pos, rival), None, "the hash move is no rival of its own");
        tell(&pos, 60, look - 3, BOUND_UPPER);
        assert_eq!(ask(&pos, hash), None, "too shallow to end the node");
        tell(&pos, 20, look - 3, BOUND_UPPER);
        assert_eq!(ask(&pos, hash), Some(20));
        tell(&pos, 5, look - 1, BOUND_UPPER);
        assert_eq!(ask(&pos, hash), None, "below the bar");
        tell(&pos, 60, look - 1, BOUND_LOWER);
        assert_eq!(ask(&pos, hash), None, "the reply is worth that much at least, so the move at most");
        pos.halfmove = 90;
        tell(&pos, 60, look - 1, BOUND_UPPER);
        assert_eq!(ask(&pos, hash), None);
    }

    /// A false match of the key can name any move, also one from an empty square or for a
    /// piece that is not there. The search has to see that before it asks what comes after it.
    #[test]
    fn a_hash_move_that_does_not_fit_harms_nothing() {
        deep(|| {
            let mut w = Worker::new(0, Shared::new(1, 1));
            for fen in [
                "r1bqkb1r/pp3ppp/2n1pn2/2pp4/3P4/2N1PN2/PPP1BPPP/R1BQ1RK1 b kq - 1 6",
                "rnbqkbnr/pp1p1ppp/8/2pPp3/8/8/PPP1PPPP/RNBQKBNR w KQkq c6 0 3",
                "8/2p3k1/1p4p1/p2R3p/P6P/1P4P1/2r2PK1/8 w - - 4 40",
            ] {
                let pos = Position::from_fen(fen).unwrap();
                // An expected cut that the entry's few plies only come near to.
                let eval = w.evaluate(&pos, 2);
                let beta = eval - 20;
                let mut asked = 0;
                for mv in (1..=u16::MAX).step_by(13).map(Move).filter(|&mv| !pos.is_pseudo_legal(mv)) {
                    w.sh.tt.clear();
                    w.sh.tt.store(pos.table_key(), mv, beta + 10, eval, 1, BOUND_LOWER, false, 2);
                    let score = w.search(&pos, beta - 1, beta, 6, 2, true);
                    assert!(score.abs() < MATE_IN_MAX, "{fen}: {:#06x}", mv.0);
                    asked += 1;
                }
                assert!(asked > 5000, "{fen}: {asked}");
            }
        });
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
                        assert!(limits.budget(stm ^ 1, 32).is_none());
                        for men in [32, 20, 9, 2] {
                            limits.time[stm ^ 1] = Some(77_777);
                            limits.inc[stm ^ 1] = 7_777;
                            let (soft, hard) = limits.budget(stm, men).unwrap();
                            let case = format!("{time}+{inc}, {movestogo:?} to go, overhead {overhead}, {men} men: {soft} {hard}");
                            assert!(hard >= 1 && hard <= time.saturating_sub(overhead).max(1), "{case}");
                            assert!(soft <= time, "{case}");
                            // One move of a long game: a tenth of its share at least, four times that at most.
                            let share = time / 30 + inc;
                            assert!(movestogo.is_some() || time < 60_000 || (share / 10..share * 4).contains(&soft), "{case}");
                            limits.time[stm ^ 1] = Some(5);
                            limits.inc[stm ^ 1] = 0;
                            assert_eq!(limits.budget(stm, men), Some((soft, hard)), "{case}");
                        }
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
            // The clock of `cfg(single)` begins with the program and knows no
            // earlier moment.
            #[cfg(not(single))]
            {
                w.start = Instant::now().checked_sub(std::time::Duration::from_secs(20)).unwrap();
                assert!((20_000..2_000_000).contains(&w.spent_ms()), "{}", w.spent_ms());
            }
            (w.node_time, w.nodes) = (50, 12_345);
            assert_eq!(w.spent_ms(), 246);
        });
    }

    /// A move that one pass at the root found better than the best so far is
    /// the answer of a search that is stopped in the next, but no longer once a
    /// pass has ended below its window. The outcomes of the passes are set here.
    #[test]
    fn a_failed_pass_takes_its_move_back() {
        crate::tests::init();
        let mut w = Worker::new(0, Shared::new(1, 1));
        let moves = Position::startpos().legal_moves();
        let (first, other) = (moves.as_slice()[0], moves.as_slice()[1]);
        for (outcomes, answer) in [("", first), ("+", other), ("-", first), ("+-", first), ("++-", first), ("+-+", other), ("+-+-", first)] {
            let passes = std::cell::Cell::new(0);
            w.stopped = false;
            w.widen(12, 0, first, |w, alpha, beta, _| {
                let n = passes.replace(passes.get() + 1);
                match outcomes.as_bytes().get(n) {
                    Some(b'+') => {
                        w.root_best = other;
                        beta
                    }
                    Some(_) => alpha,
                    None => {
                        w.stopped = true;
                        0
                    }
                }
            });
            assert_eq!(passes.get(), outcomes.len() + 1, "{outcomes}");
            assert!(w.root_best == answer, "{outcomes}");
        }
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

#[cfg(test)]
mod lot_tests {
    use super::*;

    /// Every evaluation has the same chance to be among those drawn, also
    /// across a pause, and nothing is drawn while it lasts.
    #[test]
    fn leaves_are_drawn_by_lot() {
        crate::tests::init();
        let (pos, mut tenths, rounds) = (Position::startpos(), [0; 10], 4000);
        let mut lot = LeafLot::default();
        lot.start(77);
        for _ in 0..rounds {
            for n in 0..1000 {
                if n % 100 == 0 {
                    lot.resume();
                }
                assert!(lot.left != 0);
                lot.visit(&pos, n);
                if n % 100 == 99 {
                    lot.pause();
                    assert!(lot.left == 0);
                }
            }
            let taken = lot.take();
            assert_eq!(taken.len(), LeafLot::SIZE);
            taken.iter().for_each(|&(_, n)| tenths[n / 100] += 1);
        }
        let each = rounds * LeafLot::SIZE / 10;
        assert!(tenths.iter().all(|&t: &usize| t.abs_diff(each) < each / 20), "{tenths:?}, {each} each");
    }
}
