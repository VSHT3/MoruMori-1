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
use crate::machine::Crew;
use crate::menace::{ANSWERS, Hanging, LEAVES, Menace, STRIKES, hangs, prey};
use crate::nnue::{self, Accumulators, Nearby, Network};
use crate::params::*;
use crate::position::{Position, SEE_VALUE};
use crate::story::Story;
use crate::tide::{Counts, UNIT};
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
const CONT_ROWS: usize = CONT_NONE + 1;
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
/// The same fitted on deeper games of our own (`f_w6_deep`): 25,679 of 20,000 nodes a move
/// against 317,433 of 2,000, and 6,789 full boards played on at both.
const WORTH_DEEP: [i32; 8] = [-67, -45, -25, -10, 6, 25, 41, 58];
/// Half the way there (`f_w6_half`).
const WORTH_HALF: [i32; 8] = [-59, -39, -21, -10, 2, 16, 27, 39];
const PAWN_HIST: usize = 512;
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
/// Moves of the game that look-backs from the root can reach.
pub const PAST: usize = 4;
/// Tests of the hash move whose best other move a thread remembers (`f_m3_rival`);
/// a power of two that divides `TOLD`.
const RIVALS_KEPT: usize = 1 << 16;
/// Slots of `Worker::answers`.
const ANSWERS_KEPT: usize = 1 << 17;
/// Positions of the principal variation whose rivals a thread remembers.
const RIVALS: usize = 1024;
/// Plies from the root whose nodes tell each other how a move fared.
const COUSIN_PLIES: usize = 64;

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

/// Whole plies of an effort: a leftover fraction f of a ply counts as one
/// more with chance f, drawn from the position's hash, so that every weight
/// has the effect its value says instead of acting in steps.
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
    (path_one() * swing.clamp(-LIMIT, LIMIT) + path_two() * weak_terms() * trend.clamp(-LIMIT, LIMIT)) / 128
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

/// What `f_g4_after` and `f_g4_after_capture` take off the evaluation after a late
/// move, in the mean over their nodes. It is given back to all of them, so that the
/// depth is shared out anew and not made less.
const LEFT_QUIET: i32 = 12;
const LEFT_CAPTURE: i32 = 112;

/// What the evaluation leaves out where the side to move wins `won` at once by the
/// exchange of a piece: the network was taught on positions where nothing hangs.
/// Counted on nodes of our own games against searches of five to eight plies.
#[inline(always)]
fn unsaid(won: i32) -> i32 {
    (3 * (won - 40) / 4).max(0)
}

#[inline(always)]
fn men(pos: &Position) -> i32 {
    pos.occ().count_ones() as i32 - MEN
}

/// Whether the smallest weights of the fourth tune count (`f_a3_few_terms`).
#[inline(always)]
fn weak_terms() -> i32 {
    1 - f_a3_few_terms()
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

/// Where the nodes of a ply keep how a move fared there (`f_d3_cousins`).
#[inline(always)]
fn cousin(ply: usize, mv: Move) -> usize {
    ply.min(COUSIN_PLIES - 1) * 4096 + mv.from_to()
}

/// The same for rules that move a whole depth by less than half a ply: rounded,
/// they would do nothing.
#[inline(always)]
fn plies_by_lot(effort: i32, hash: u64) -> i32 {
    (effort + (hash & 1023) as i32) >> 10
}

/// `f_v4_again`, in 24ths: what is left of a score in a position that has stood on
/// the board before: with many men, and with fewer than eight, or fewer than sixteen
/// after twenty half-moves without a pawn move or capture.
const MANY_MEN_AGAIN: i32 = 21;
const FEW_MEN_AGAIN: i32 = 16;

/// The window in which a score has to be found of which `share` 24ths count in the
/// window from `alpha` to `beta`. Mates count in full.
fn widened(alpha: i32, beta: i32, share: i32) -> (i32, i32) {
    let low = if alpha.abs() >= MATE_IN_MAX { alpha } else { (alpha * 24).div_euclid(share).clamp(-MATE_IN_MAX, MATE_IN_MAX) };
    let high = if beta.abs() >= MATE_IN_MAX { beta } else { -(-beta * 24).div_euclid(share).clamp(-MATE_IN_MAX, MATE_IN_MAX) };
    (low, if beta - alpha == 1 { low + 1 } else { high.max(low + 1) })
}

/// The score that counts, on the same side of `alpha` and `beta` as `score` is of
/// the window it was found in.
fn narrowed(score: i32, found: (i32, i32), asked: (i32, i32), share: i32) -> i32 {
    let less = if score.abs() >= MATE_IN_MAX { score } else { score * share / 24 };
    if score >= found.1 {
        less.max(asked.1)
    } else if score <= found.0 {
        less.min(asked.0)
    } else {
        less.clamp(asked.0 + 1, asked.1 - 1)
    }
}

/// Whether a number of two digits or more reads the same backwards.
fn palindrome(n: u64) -> bool {
    let (mut left, mut back) = (n, 0);
    while left > 0 {
        back = back * 10 + left % 10;
        left /= 10;
    }
    n > 9 && back == n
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
        let usual = (plan, hard.max(1));
        Some(if f_r3_purse() != 0 { self.purse(stm, usual) } else { usual })
    }

    /// With an increment the clock may run down to a few moves' worth, and then
    /// the hard stop lies close to the target or below it: a hard move could take
    /// no longer than an easy one. So the target stays under a third of the hard
    /// stop. What the easy moves then leave is there for the next hard one.
    /// (Without an increment nothing would come back.)
    #[cold]
    fn purse(&self, stm: usize, (plan, hard): (u64, u64)) -> (u64, u64) {
        let returns = self.movestogo.is_none() && self.inc[stm] > self.gui_cost;
        (if returns { plan.min((hard / 3).max(1)) } else { plan }, hard)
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
    /// The network's own number (`f_v3_slide`), the correction as it was read
    /// (`f_v3_handed`), and what the hash table knew beyond both
    /// (`f_v3_remembered`), where `static_eval` is known.
    raw_eval: i32,
    correction: i32,
    known: i32,
    mv: Move,
    excluded: Move,
    /// The node may be cut only by a move, not by passing or by its evaluation.
    must_move: bool,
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
    /// The node is or was on a principal variation. (Like idea: Stockfish.)
    former_pv: bool,
    /// Row of the pawn history for the moves of this node.
    pawns: usize,
    /// Slot of the captures' table for the move at this ply (`f_u4_unanswered`,
    /// `f_g4_lesson_capture`).
    capt: usize,
    /// `Worker::prize` of the position with this hash.
    prize: i32,
    prized: u64,
    /// The last ply of the path to this node has become two before (`f_i4_slim_lead`).
    lengthened: bool,
    /// Our pieces that something cheaper attacked before the move at this ply
    /// (`f_h3_lead_prey` and `f_h3_lead_hung` only).
    menaced: u64,
    /// The path from the root to this node is that of the last finished
    /// iteration's line (`f_d3_choice`).
    with_line: bool,
}

const EMPTY_STACK: Stack = Stack {
    static_eval: NO_SCORE,
    raw_eval: 0,
    correction: 0,
    known: 0,
    mv: Move::NONE,
    excluded: Move::NONE,
    must_move: false,
    cont: CONT_NONE,
    extended: 0,
    threats: 0,
    cutoffs: 0,
    spared: 0,
    number: 0,
    former_pv: false,
    pawns: 0,
    capt: 0,
    prize: 0,
    prized: 0,
    lengthened: false,
    menaced: 0,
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
    corr: Corrections,
}

#[cfg(not(feature = "console"))]
type Corrections = [i16; CORR_TABLES * 2 * CORR_SIZE];
/// Apart from the rest: the first PSP has the room, but not in one piece.
#[cfg(feature = "console")]
type Corrections = Box<[i16]>;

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
            // A box is the one field for which zeros are not valid.
            #[cfg(feature = "console")]
            (&raw mut (*p).corr).write(vec![0; CORR_TABLES * 2 * CORR_SIZE].into_boxed_slice());
            Box::from_raw(p)
        }
    }
}

/// One thread's part of the search, on pages of its own: what a thread writes
/// at every node shares no cache line with a neighbour's, nor a memory.
#[cfg_attr(not(single), repr(align(4096)))]
pub struct Worker {
    pub id: usize,
    pub sh: Arc<Shared>,
    /// The network to ask, chosen when a search begins.
    net: Option<&'static Network>,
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
    /// The mean of what the tables lately said of the quiets that were looked at,
    /// in 1/4096 (`f_m3_level`).
    said_level: i32,
    /// Hash of the root of the last search in this game (0: none).
    last_root: u64,
    /// Entries of `keys` before this one lie behind a null move.
    null_floor: usize,
    root_nodes: Vec<u64>,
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
    /// with a bound.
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
    /// What this game's searches counted of their own decisions.
    counts: Counts,
    /// What the searches before this one in the game came to.
    story: Story,
    /// The path to this node has led through a position that the game had seen
    /// once before the root (`f_v4_again`).
    again: bool,
    /// Iterations in a row that ended with the same best move.
    settled: i32,
    root_best: Move,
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
    /// How often the first thread has borrowed a ply (`Worker::honest`): who
    /// compares it before and after a search knows whether that one owes.
    borrowed: u64,
    /// Depth of the last search of this game (`f_r2_snooze`).
    slept: i32,
    /// The ply at which the search last handed over to quiescence, and whether
    /// it expected a cut there (for rules `f_l3_*`, `f_g3_quiet_*` and `f_q4_*`).
    entered: usize,
    hoped: bool,
    /// The same as one number where only `f_g3_quiet_two` asks: that ply, if the
    /// search expected a cut there.
    hoping: usize,
    /// A quiet move of quiescence is being confirmed (`f_l3_quiet_proof`).
    proving: bool,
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
    /// Answers that the hash table does not keep: those it holds with less depth
    /// than was asked for (`f_h4_same_question`), and what a position is worth at
    /// least once an "at most" has taken its place (`f_h4_at_least`).
    answers: Vec<u64>,
    /// Quiescence has handed a node on this path back to a search of one ply
    /// (`f_q4_trade_ply`, `f_q4_old_no`).
    handed_back: bool,
    /// Above this node a quiet that beat alpha by little in quiescence is being
    /// looked at again with a ply (`again_leaf`), for `f_q4_pat_unhoped`.
    confirming: bool,
    /// [one or two plies back][the move made there][capture], each by piece and
    /// target: how captures did as answers (`f_u4_capture_reply`).
    capture_replies: Vec<i16>,
    /// What the evaluation after quiet moves taught (`f_t5_swings_apart`), as `Histories::main`.
    swings: Vec<i16>,
    /// The quiet histories once more, taught only by nodes with eight plies left
    /// and more, and whether the lesson at hand is one of these (`f_p4_deep_history`).
    deep_main: Vec<i16>,
    deep_cont: Vec<i16>,
    deep_lesson: bool,
    /// The mean of what they lately said of late quiets, times 4096.
    deep_level: i32,
    /// Running mean of the captures' history where it is asked, times 4,096.
    capt_level: i32,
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
/// It remembers whether this lesson was praise.
#[inline(always)]
fn learn(entry: &mut i16, bonus: i32) {
    let bonus = if f_m3_first_lesson() != 0 && *entry == 0 { bonus / 2 } else { bonus };
    let b = bonus.clamp(-HIST_MAX, HIST_MAX);
    let v = *entry as i32;
    let taught = v + b - v * b.abs() / HIST_MAX;
    *entry = if f_u4_last_word() | f_u4_capture_word() != 0 {
        // The lowest bits say that there was a lesson, and whether the last was praise.
        (taught.min(HIST_MAX - 1) & !3 | if bonus > 0 { PRAISED } else { BLAMED }) as i16
    } else {
        taught as i16
    };
}

/// A lesson from an evaluation is no verdict: what a search said last of the entry
/// stays, if that is `heard` (`f_u4_last_word`, `f_u4_capture_word`).
#[inline(always)]
fn hint(entry: &mut i16, bonus: i32, heard: bool) {
    let word = *entry & 3;
    learn(entry, bonus);
    if heard {
        *entry = *entry & !3 | word;
    }
}

/// `f_u4_last_word`: what the last lesson of an entry adds to it or takes from it.
const LAST_WORD: i32 = 1300;
/// The same in the captures' table.
const CAPTURE_WORD: i32 = 1500;
/// `f_u4_class`: the mean score of a node's quiets where late moves are looked at, and
/// the most that a node's distance from it counts.
const CLASS_LEVEL: i32 = -6900;
const CLASS_MOST: i32 = 12000;
/// `f_u4_narrow`: centipawns short of alpha that make a narrow and a wide failure.
const NARROW: i32 = 20;
const WIDE: i32 = 40;
/// `f_u4_evasion`: the weights of the tables in check: from-to, pawns, and the moves
/// one, two and four plies back.
const EVASION: [i32; 5] = [20, 90, 155, 140, 150];
/// `f_u4_capture_reply`: the weights of the captures' own table and of what they did as
/// answers to the last move and to the one before, in 1/128.
const CAPTURE_REPLY: [i32; 3] = [40, 72, 40];
/// `f_u4_swing_reply`: the swing, in centipawns, from which its lessons add up to
/// nothing. Our count: 36 million swings after quiet moves in 39 stretches of our own
/// games, 200,000 nodes a move: 68 in one half, 65 in the other. (At 300,000 and
/// 1,000,000 nodes five shorter stretches gave 50 to 84.)
const SWING_MIDDLE: i32 = 66;
/// Where `Worker::deep_level` begins.
const DEEP_LEVEL: i32 = 2000;

/// The two lowest bits of an entry whose last lesson was praise, or blame.
const PRAISED: i32 = 3;
const BLAMED: i32 = 1;

/// The last lesson that the entry `v` had: praise 1, blame -1, none 0.
#[inline(always)]
fn last_word(v: i32) -> i32 {
    (v & 3 == PRAISED) as i32 - (v & 3 == BLAMED) as i32
}

/// `f_u4_last_word`: the entries of the quiets' tables stand there with their last lesson
/// heard once more, so that whoever reads one has nothing to work out; only a lesson
/// takes it off and puts the new one on. (`LAST_WORD` is a multiple of four: the two
/// bits stay.) An entry without a lesson has none, nor has one that knows swings of the
/// evaluation alone.
#[inline(always)]
fn aloud(v: i16) -> i16 {
    if f_u4_last_word() == 0 { v } else { v + SAID[(v & 3) as usize] }
}

/// Such an entry without that: the sum of its lessons.
#[inline(always)]
fn silent(v: i16) -> i16 {
    if f_u4_last_word() == 0 { v } else { v - SAID[(v & 3) as usize] }
}

/// What the two lowest bits of an entry add to it.
static SAID: [i16; 4] = {
    const { assert!(LAST_WORD % 4 == 0) };
    [0, -LAST_WORD as i16, 0, LAST_WORD as i16]
};

/// `learn` for the quiets' tables.
#[inline(always)]
fn learn_aloud(entry: &mut i16, bonus: i32) {
    let mut sum = silent(*entry);
    learn(&mut sum, bonus);
    *entry = aloud(sum);
}

/// `hint` for the quiets' tables.
#[inline(always)]
fn hint_aloud(entry: &mut i16, bonus: i32) {
    let mut sum = silent(*entry);
    hint(&mut sum, bonus, f_u4_last_word() != 0);
    *entry = aloud(sum);
}

/// The same of the captures' table (`f_u4_capture_word`).
#[inline(always)]
fn capture_said(v: i32) -> i32 {
    if f_u4_capture_word() == 0 { v } else { v + CAPTURE_WORD * last_word(v) }
}

/// A history entry keeps `part` of `whole`; what its last lesson was stays until
/// nothing else is left of it.
#[inline(always)]
fn wane(entry: &mut i16, part: i32, whole: i32) {
    let left = (silent(*entry) as i32 * part / whole) as i16;
    *entry = if f_u4_last_word() == 0 {
        left
    } else if left.abs() < 8 {
        0
    } else {
        aloud(left & !3 | *entry & 3)
    };
}

/// The weight of each table in a quiet's history, in 1/128: from-to, pawns, and
/// the moves one, two and four plies back.
#[inline(always)]
fn table_weights(pos: &Position) -> [i32; 5] {
    if f_u4_evasion() != 0 && pos.in_check() {
        return EVASION;
    }
    [hist_w_main(), hist_w_pawn(), hist_w_one(), hist_w_two(), hist_w_four()]
}

/// `f_t5_quiet_fade`: what is left of the evaluation `raw` where nothing has been taken
/// and no pawn moved for a while, in thousandths a half-move. It comes off the first 300
/// centipawns of a lead alone, so that a won game stays won, and never leaves more than
/// `faded`, the plain line of `fade`, does: the two meet at half-move 21 with few men and
/// at 14 with more, and nothing jumps.
#[inline(always)]
fn shuffled(pos: &Position, raw: i32, faded: i32) -> i32 {
    let run = (pos.halfmove as i32).min(100);
    if run < 14 {
        return faded;
    }
    let part = if pos.occ().count_ones() < 14 { 6 * (run - 12) } else { 8 * (run - 10) };
    let left = raw - raw.clamp(-300, 300) * part / 1000;
    if raw > 0 { left.min(faded) } else { left.max(faded) }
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

/// A capture's entry as the order and the depth of moves hear it.
#[inline(always)]
fn capture_entry(table: &[i16], i: usize) -> i32 {
    capture_said(hist_entry(table, i))
}

/// Where `Worker::said_level` begins and what it is measured from: the mean over
/// whole games (counted: 1,500 in the first twenty plies, 9,000 after eighty).
const SAID_LEVEL: i32 = 2500;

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

/// Hash of the rooks and queens: of all pieces, less that of the minor pieces
/// and kings.
#[inline(always)]
fn heavy_hash(pos: &Position) -> u64 {
    pos.nonpawn_hash[WHITE] ^ pos.nonpawn_hash[BLACK] ^ pos.minor_hash
}

/// Whether quiescence has to know what the search wanted of it, or the search what it said.
#[inline(always)]
fn handing_over() -> bool {
    handing_much() || f_g3_quiet_two() != 0
}

/// Whether more has to be handed over than `f_g3_quiet_two` asks for.
#[inline(always)]
fn handing_much() -> bool {
    let quiets = f_l3_quiet() | f_l3_quiet_point() | f_l3_after_trade() | f_l3_narrow_capture();
    let trades = f_q4_trade_quiet() | f_q4_trade_check() | f_q4_trade_ply() | f_q4_check_hoped() | f_q4_pat_unhoped();
    let others = f_q4_evade_hoped() | f_q4_evade_own() | f_q4_old_no() | f_l3_near_doubt() | f_l3_expected();
    quiets | trades | others | f_g3_quiet_null() != 0
}

/// Whether a rule leaves out or asks again single quiets, so that the list goes on: those
/// count for the quiets after them, not for the captures.
#[inline(always)]
fn passing_over() -> bool {
    let asks = f_c3_vain() | f_c3_foretold() | f_a3_sunk_rest() | f_l3_late_threat();
    glancing() || asks | f_h3_in() | f_c4_first_eight() | f_c4_good_late() != 0
}

/// Whether a rule asks how deep a move was looked at in the end.
#[inline(always)]
fn noting_looks() -> bool {
    doubting() || f_m3_fair_blame() != 0
}

/// Whether one of the rules `f_g3_quiet_*` is on.
#[inline(always)]
fn quieter() -> bool {
    f_g3_quiet_null() | f_g3_quiet_two() != 0
}

/// Whether a rule asks for the raw evaluation or the correction of a node above.
#[inline(always)]
fn recalling() -> bool {
    f_v3_handed() | f_v3_outward() | f_v3_slide() != 0
}

/// Whether a rule moves the lead at which reverse futility cuts, or counts such leads.
#[inline(always)]
fn weighing_leads() -> bool {
    let parts = f_t3_rfp_expected() | f_t3_rfp_unexpected() | f_h3_lead_prey() | f_h3_lead_hung() | f_c3_calm_lead();
    // (`f_c4_late_rising` and `f_c4_near_line` are asked on either way, after the plain
    // margin: they need no map of attacks at every node.)
    let facts = f_c4_capture_rising() | f_c4_known_quiet();
    follows_tide() || parts | facts != 0
}

/// The logarithm of `x` to the base of two, within 0.00001, for a normal number above
/// zero. (`f32::log2` is the system's own and may round differently on another one; the
/// same search has to take the same nodes everywhere.)
#[inline(always)]
fn doublings(x: f32) -> f32 {
    let bits = x.to_bits();
    let m = f32::from_bits(bits & 0x007F_FFFF | 0x3F80_0000) - 1.0;
    let part = m * (1.442_553_2 + m * (-0.718_281_9 + m * (0.458_270_73 + m * (-0.279_537_98 + m * (0.123_451_35 - m * 0.026_457_403)))));
    ((bits >> 23) as i32 - 127) as f32 + part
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

/// Whether a piece of the opponent hangs: something cheaper of ours attacks it, or
/// anything does and nothing guards it (`f_c4_known_quiet`).
#[inline(never)]
fn attacks_something(pos: &Position) -> bool {
    let mut turned = *pos;
    turned.make_null();
    let danger = Danger::new(&turned);
    hangs(&turned, danger.by_any, danger.threatened)
}

/// Whether a rule asks for several facts of a late quiet at once.
#[inline(always)]
fn combining() -> bool {
    f_c4_late_praised() | f_c4_short_near() | f_c4_deep_calm() != 0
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
const CALL_TRIES: i32 = 2;

/// Where to read the histories of the moves of one node.
struct Lookup {
    danger: Danger,
    /// Continuation rows of the moves one, two and four plies back.
    rows: Rows,
    pawns: usize,
    /// Row of the table for the first plies, if this node is among them.
    low: Option<usize>,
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
    f_r3_rival() | f_m3_rival() != 0
}

/// Whether a rule asks how the leads of the two sides fare (`Counts::tide`).
#[inline(always)]
fn follows_tide() -> bool {
    f_o4_tide_lead() | f_o4_tide_proof() | f_o4_tide_depth() | f_o4_tide_hope() | f_o4_tide_leaf() != 0
}

/// Whether a rule asks how far results lie from the evaluation (`Counts::unit`).
#[inline(always)]
fn follows_noise() -> bool {
    f_o4_noise_lead() | f_o4_noise_count() | f_o4_noise_window() | f_o4_noise_corr() != 0
}

/// Whether a rule asks what each quiet move does about threats (`Menace::deed`).
#[inline(always)]
fn minding() -> bool {
    f_h3_leaves() | f_h3_answers() | f_h3_strikes() | f_h3_out() | f_h3_in() | f_h3_count() | f_h3_blame() | f_h3_same_reply() != 0
}

/// Whether `f_h3_out` and `f_h3_answers` are the only ones of them, and moves are left
/// out as soon as a rule says so: then the short questions of `Hanging` do.
#[inline(always)]
fn minding_little() -> bool {
    let others = f_h3_leaves() | f_h3_strikes() | f_h3_in() | f_h3_count() | f_h3_blame() | f_h3_same_reply();
    minding() && !glancing() && others | f_h3_capture() == 0
}

/// Not asked yet.
const NO_DEED: u8 = u8::MAX;

const ST_HASH: u8 = 0;
const ST_GEN_NOISY: u8 = 1;
const ST_GOOD_NOISY: u8 = 2;
const ST_GEN_QUIET: u8 = 3;
const ST_QUIET: u8 = 4;
const ST_BAD_NOISY: u8 = 5;
const ST_DONE: u8 = 6;

/// The picker compares this many keys at a time.
const GROUP: usize = 8;

/// Captures that may wait in one node.
const WAITING: usize = 8;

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
    /// To be tried right after the hash move: its rival in the last test, or at
    /// the root the move it took the place of.
    second: Move,
    /// Only captures and promotions (unless in check).
    noisy_only: bool,
    skip_quiets: bool,
    /// Our pieces that something cheaper attacks, and all their attackers.
    alarm: u64,
    /// Our pieces that the replies to the first moves took.
    taken: u64,
    /// Three plies or more are left (`f_h3_order`).
    deep: bool,
    /// Where the quiets lifted for that start and end.
    lifted: [u64; 2],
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
    /// Key of the best move left, once `upcoming` has looked for it (never the
    /// lowest value, which says that it has not).
    top: i32,
    /// The hash entry of that move was asked for and is probably still near;
    /// and the same of the move handed out last.
    top_asked: bool,
    asked: bool,
    /// The mean score of the quiets in the list (`f_u4_class`).
    level: Option<i32>,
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
            second: Move::NONE,
            noisy_only,
            skip_quiets: false,
            alarm: 0,
            taken: 0,
            deep: false,
            lifted: [0; 2],
            handed: 0,
            heard: [0; 4],
            waiting: [Move::NONE; WAITING],
            waits: 0,
            waited: 0,
            quiets_out: 0,
            top: i32::MIN,
            top_asked: false,
            asked: false,
            level: None,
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

    /// The best scored move not taken this way before, the moves left where they
    /// are: of equal ones the earliest generated comes first, whatever was taken.
    #[inline(always)]
    fn take_best(&mut self) -> Option<Move> {
        let key = if self.cur < self.end { self.best_key() } else { i32::MIN };
        (key != i32::MIN).then(|| {
            let best = MAX_MOVES - 1 - (key & 255) as usize;
            unsafe { self.keys.get_unchecked_mut(best).write(i32::MIN) };
            self.list.get(best)
        })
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
            // (Dead rules of round five that read these tables another way, in the tune build.)
            let plain = f_t5_swings_apart() | f_t5_from_to_worst() | f_t5_praise_only() == 0;
            for i in start..len {
                // Says nothing and does nothing, but keeps the compiler from
                // making eight steps of this loop into one, with the numbers
                // taken out of a register and the entries put into one by one.
                std::arch::asm!("", options(nomem, nostack, preserves_flags));
                let m = moves.add(i).read();
                let piece = board.add(m.from()).read() as usize;
                let pt = piece * 64 + m.to();
                let h = four.add(i).cast::<i16>();
                if plain {
                    h.write(main.add(main_index(0, by_any, m)).read());
                    h.add(1).write(pawn.add(pt).read());
                } else {
                    h.write(w.from_to_says(main_index(pos.stm, by_any, m)) as i16);
                    h.add(1).write(w.pawns_say(at.pawns + pt) as i16);
                }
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
            let of = table_weights(pos);
            let weights = pair(of[0], of[1]) | pair(of[2], of[3]) << 32;
            let weights = _mm256_set1_epi64x(weights as i64);
            let weight_four = set(of[4]);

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

    /// Quiets that leave a piece hanging wait (`f_h3_order`), and a piece that is
    /// `save`d leaves earlier: what that adds to the keys of the moves from `start` on.
    #[inline(never)]
    fn hold_back(&mut self, pos: &Position, at: &Lookup, start: usize, save: u64) {
        let danger = &at.danger;
        let menace = Menace::new(pos, danger.by_any, danger.threatened);
        for i in start..self.list.len {
            let m = self.list.get(i);
            let (from, to) = (bit(m.from()), bit(m.to()));
            let pt = type_of(pos.piece_on(m.from()));
            let mut s = 0;
            let (bitten, dearer) = (danger.cheaper[pt] & to != 0, danger.attacks_dearer(pt, m.to()));
            if menace.deed(pos, pt, m, danger.by_any, bitten, dearer, danger.gives_check(pt, m.to())) & LEAVES != 0 {
                s -= SEE_VALUE[KNIGHT] * order_threat() / 32;
            }
            if save & from != 0 && danger.by_any & to == 0 {
                s += SEE_VALUE[pt] * order_threat() / 32 * order_hit() / 128;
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
                Some(at) => w.capture_history(pos, m, at),
                None => {
                    let i = capt_index(pos, 0, m);
                    (capture_entry(&w.hist.capt, i) + capture_entry(&w.hist.capt, i + 1)) / 2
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
&& let Some(at) = at {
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
            if f_u4_class() != 0 && self.list.len > start {
                let sum: i32 = (start..self.list.len).map(|i| unsafe { self.keys.get_unchecked(i).assume_init() } >> 8).sum();
                self.level = Some(sum / (self.list.len - start) as i32);
            }
            // A piece that such a reply took and that is attacked already now
            // may leave earlier. (Those something cheaper attacks have their
            // bonus already.)
            let save = self.taken & at.danger.by_any & !at.danger.threatened;
            let hung = f_h3_order() != 0 && self.deep && !pos.in_check() && hangs(pos, at.danger.by_any, at.danger.threatened);
            if hung {
                self.hold_back(pos, at, start, save);
            } else if save != 0 {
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
                    if seconding() && self.second != self.tt && !self.second.is_none() {
                        return Some(self.second);
                    }
                }
                ST_GOOD_NOISY => {
                    if self.cur == self.end {
                        self.stage = if self.noisy_only && !pos.in_check() { ST_DONE } else { ST_GEN_QUIET };
                        continue;
                    }
                    let (m, score) = self.pick_best();
                    if m == self.tt || seconding() && m == self.second {
                        continue;
                    }
                    // Likely to be searched: ask for its hash entry.
                    if !self.asked {
                        w.sh.tt.prefetch(pos.table_key_after(m));
                    }
                    // What it may lose goes by its own table alone, also where the answers
                    // order it: by theirs even exchanges came too soon, and hid a mate
                    // by zugzwang (`f_u4_capture_reply`).
                    let score = match at {
                        Some(at) if f_u4_capture_reply() != 0 => {
                            score + capture_entry(&w.hist.capt, capt_index(pos, at.danger.by_any, m)) - w.capture_history(pos, m, at)
                        }
                        _ => score,
                    };
                    // Captures that lose material wait until after the quiets;
                    // and while something cheaper attacks one of our pieces,
                    // mere exchanges elsewhere wait too: they leave it hanging.
                    let mut least = -score * order_good() / 1024;
                    if self.alarm != 0 && self.alarm & (bit(m.from()) | bit(m.to())) == 0 {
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
                ST_GEN_QUIET => {
                    self.generate_quiets(pos, w, at);
                    self.stage = ST_QUIET;
                }
                ST_QUIET => {
                    if f_m3_capture_waits() != 0 && self.waited < self.waits && (self.skip_quiets || self.cur == self.end || self.quiets_out >= 2) {
                        self.waited += 1;
                        return Some(self.waiting[self.waited - 1]);
                    }
                    if self.skip_quiets || self.cur == self.end {
                        self.stage = ST_BAD_NOISY;
                        self.cur = 0;
                        continue;
                    }
                    let (m, score) = self.pick_best();
                    if m == self.tt || seconding() && m == self.second {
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

/// Whether the hash move is tested against the others where today it is not. Its result
/// "at least" is four plies and more behind: by a search as deep as the others would be
/// looked at, so that it is known no worse than they will be (`f_i4_older_proof`), or by
/// a shallower one (`f_i4_thin_proof`). Or three or four plies are left, and the result
/// promises beta (`f_i4_early_test`). With more than twelve plies to go nothing was gained
/// by it, and no such cut shall stand near the root.
#[inline(never)]
fn further_test(pos: &Position, e: &TTEntry, beta: i32, depth: i32, former_pv: bool) -> bool {
    if depth > 12 || e.bound & BOUND_LOWER == 0 || e.score.abs() >= MATE_IN_MAX {
        return false;
    }
    let asks = if depth >= se_depth() + former_pv as i32 {
        let deep = e.depth >= (depth - 1) * se_share() / 100;
        e.depth < depth - se_known() && if deep { f_i4_older_proof() != 0 } else { f_i4_thin_proof() != 0 }
    } else {
        f_i4_early_test() != 0 && depth >= 3 && e.depth > 0 && e.score >= beta
    };
    asks && pos.is_pseudo_legal(e.mv)
}

/// Whether one of the rules that give a first move a ply is on.
#[inline(always)]
fn urging() -> bool {
    f_i4_close_call() | f_i4_first_check() | f_i4_two_held() | f_i4_two_answers() != 0
}

/// Whether two or more pieces of ours stand attacked with a single guard each.
#[inline(never)]
fn two_held(pos: &Position, hit: u64) -> bool {
    let ours = pos.colors[pos.stm];
    let mut men = ours & hit & !(pos.pieces[PAWN] | pos.pieces[KING]);
    let mut held = 0;
    while men & men.wrapping_sub(1) != 0 || held == 1 && men != 0 {
        held += (pos.attackers_to(pop_lsb(&mut men), pos.occ()) & ours).is_power_of_two() as i32;
        if held == 2 {
            return true;
        }
    }
    false
}

/// Whether the hash table is told the whole of a lead above beta from this depth.
#[inline(always)]
fn tells_whole(depth: i32) -> bool {
    f_h4_whole_least() != 0 && depth > 0 || f_h4_whole_deep() != 0 && depth >= 6
}

/// What a node hands up when the hash table settles it: the score, or, where the
/// table was told the whole of a lead above beta (`tells_whole`), as much of it as
/// the search of that depth would have handed up.
#[inline(always)]
fn handed_up(e: &TTEntry, beta: i32) -> i32 {
    if e.bound == BOUND_LOWER && tells_whole(e.depth) && e.score > beta && e.score.abs() < MATE_IN_MAX && beta.abs() < MATE_IN_MAX {
        (e.score * e.depth * 128 + beta * beta_weight()) / (e.depth * 128 + beta_weight())
    } else {
        e.score
    }
}

/// Whether a rule reads `Worker::answers`.
#[inline(always)]
fn remembering() -> bool {
    f_h4_same_question() | f_h4_at_least() != 0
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
            pv: vec![Move::NONE; PV_W * PV_W],
            pv_len: [0; PV_W + 1],
            keys: Vec::with_capacity(1024),
            past: Vec::new(),
            plan: [[0; 64]; 2],
            said_level: SAID_LEVEL << 12,
            last_root: 0,
            null_floor: 0,
            root_nodes: vec![0; 4096],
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
            counts: Counts::new(),
            story: Story::new(),
            again: false,
            settled: 0,
            root_best: Move::NONE,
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
            borrowed: 0,
            slept: 0,
            entered: usize::MAX,
            hoped: false,
            hoping: usize::MAX,
            handed_back: false,
            confirming: false,
            capture_replies: vec![0; 2 * CONT_ROWS * 768],
            swings: vec![0; 2 * 4 * 4096],
            deep_main: vec![0; 2 * 4 * 4096],
            deep_cont: vec![0; CONT_ROWS * 768],
            deep_lesson: false,
            deep_level: DEEP_LEVEL << 12,
            proving: false,
            rivals: vec![Rivals::new(0); RIVALS],
            cousins: vec![(0, 0); COUSIN_PLIES * 4096],
            challengers: vec![0; RIVALS_KEPT],
            remedies: vec![0; 768 * 768],
            answers: vec![0; ANSWERS_KEPT],
            capt_level: 0,
        }
    }

    /// Forget everything learned (new game).
    pub fn clear(&mut self) {
        self.slept = 0;
        self.hist.main.fill(0);
        if f_t5_swings_apart() != 0 {
            self.swings.fill(0);
        }
        self.hist.pawn.fill(0);
        self.hist.capt.fill(0);
        self.hist.cont.fill(0);
        self.hist.corr.fill(0);
        if f_u4_capture_reply() != 0 {
            self.capture_replies.fill(0);
        }
        if f_p4_deep_history() != 0 {
            self.deep_main.fill(0);
            self.deep_cont.fill(0);
            self.deep_level = DEEP_LEVEL << 12;
        }
        if f_d3_rivals() != 0 {
            self.rivals.fill(Rivals::new(0));
        }
        if f_m3_rival() != 0 {
            self.challengers.fill(0);
        }
        if f_m3_remedies() != 0 {
            self.remedies.fill(0);
        }
        if remembering() {
            self.answers.fill(0);
        }
        self.counts = Counts::new();
        self.story = Story::new();
        self.plan = [[0; 64]; 2];
        self.capt_level = 0;
        self.said_level = SAID_LEVEL << 12;
        self.last_root = 0;
        self.usual_nodes = 0;
    }

    /// How far the histories stand above the level that the rules reading them
    /// were made for.
    #[inline(always)]
    fn lift(&self) -> i32 {
        if f_m3_level() != 0 { (self.said_level >> 12) - SAID_LEVEL } else { 0 }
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
        if let Some(value) = eval::mating_a_lone_king(pos) {
            return value;
        }
        match self.net {
            Some(net) => {
                let mut value = self.nnue.evaluate(net, pos, ply);
                #[cfg(test)]
                assert_eq!(value, nnue::evaluate_fresh(net, pos), "an accumulator at ply {ply} is not that of {}", pos.fen());
                if f_t5_rights() != 0 {
                    value += eval::castling(pos);
                }
                let group = (pos.occ().count_ones() as usize - 2) / 4;
                let worth = match (f_w6_deep(), f_w6_half()) {
                    (0, 0) => WORTH_BY_MEN,
                    (0, _) => WORTH_HALF,
                    // Both on is the same as `f_w6_deep` alone.
                    _ => WORTH_DEEP,
                };
                value = value * (200 * 128 + worth[group.min(7)] * men_share()) / (200 * 128);
                let seventh = pos.colors[WHITE] & 0xFF << 48 | pos.colors[BLACK] & 0xFF << 8;
                if pos.pieces[PAWN] & seventh != 0 {
                    value = value * worth_seventh() / 1024;
                }
                if f_v3_few_men() != 0 && pos.occ().count_ones() <= 10 {
                    value = value * 6 / 5;
                }
                value.clamp(-MATE_IN_MAX + 1, MATE_IN_MAX - 1)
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
        [1, 2, 4].map(|back| {
            let row = self.stack[s - back].cont;
            // (`f_y4_one_table`: one table for both classes. The corrections, which go by
            // the last moves too, keep them apart: they are another part.)
            let one = f_y4_one_table() != 0 && row != CONT_NONE;
            if one { row % 768 * 768 } else { row * 768 }
        })
    }

    /// What the from-to table says of a quiet move, with the swings beside it or in it.
    /// The lifts keep the mean of late moves where it was, so that the order changes
    /// and not the depth of all of them.
    #[inline(always)]
    fn from_to_says(&self, slot: usize) -> i32 {
        let (apart, worst) = (f_t5_swings_apart() != 0, f_t5_from_to_worst() != 0);
        let mut said = hist_entry(&self.hist.main, slot);
        if apart {
            said += hist_entry(&self.swings, slot);
        }
        if worst {
            said = match said {
                1.. => said / 4,
                _ if apart => said,
                _ => said * 4 / 3,
            };
        }
        match (apart, worst) {
            (false, false) => said,
            (true, _) => (said + 4800).clamp(-32000, 32000),
            (false, true) => said + 4500,
        }
    }

    /// What the table by pawn structure says of a quiet move.
    #[inline(always)]
    fn pawns_say(&self, slot: usize) -> i32 {
        let said = hist_entry(&self.hist.pawn, slot);
        if f_t5_praise_only() == 0 {
            said
        } else if said > 0 {
            said / 2
        } else {
            -5000
        }
    }

    /// Teach the table by pawn structure.
    #[inline(always)]
    fn learn_pawns(&mut self, slot: usize, bonus: i32) {
        if f_t5_praise_only() == 0 || bonus > 0 {
            learn_aloud(&mut self.hist.pawn[slot], bonus * pawn_rate() / 128);
        }
    }

    /// What all tables together say of a quiet move.
    #[inline(always)]
    fn quiet_history(&self, pos: &Position, mv: Move, at: &Lookup) -> i32 {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        let [main, pawn, one, two, four] = table_weights(pos);
        (self.from_to_says(main_index(pos.stm, at.danger.by_any, mv)) * main
            + self.pawns_say(at.pawns + pt) * pawn
            + hist_entry(&self.hist.cont, at.rows[0] + pt) * one
            + hist_entry(&self.hist.cont, at.rows[1] + pt) * two
            + hist_entry(&self.hist.cont, at.rows[2] + pt) * four)
            / 128
    }

    /// What the tables say of a capture.
    #[inline(always)]
    fn capture_history(&self, pos: &Position, mv: Move, at: &Lookup) -> i32 {
        let alone = capture_entry(&self.hist.capt, capt_index(pos, at.danger.by_any, mv));
        if f_u4_capture_reply() == 0 {
            return alone;
        }
        let [one, two] = self.reply_slots(pos, mv, at).map(|slot| hist_entry(&self.capture_replies, slot));
        (alone * CAPTURE_REPLY[0] + one * CAPTURE_REPLY[1] + two * CAPTURE_REPLY[2]) / 128
    }

    /// Slots of a capture as an answer to the last move and to the one before.
    #[inline(always)]
    fn reply_slots(&self, pos: &Position, mv: Move, at: &Lookup) -> [usize; 2] {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        [at.rows[0] + pt, CONT_ROWS * 768 + at.rows[1] + pt]
    }

    /// A capture cut (`bonus` above zero) or was tried in vain before a cut.
    #[inline(always)]
    fn learn_capture(&mut self, pos: &Position, mv: Move, at: &Lookup, bonus: i32) {
        learn(&mut self.hist.capt[capt_index(pos, at.danger.by_any, mv)], bonus);
        if f_u4_capture_reply() != 0 {
            for (slot, row) in self.reply_slots(pos, mv, at).into_iter().zip(at.rows) {
                if row != CONT_NONE * 768 {
                    learn(&mut self.capture_replies[slot], bonus);
                }
            }
        }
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
        let mut next = *pos;
        self.play(pos, &mut next, mv, ply);
        !next.in_check() && self.evaluate_after(&next, ply).0 >= alpha - 15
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
        self.learn_pawns(at.pawns + pt, bonus);
        if let Some(low) = at.low {
            learn(&mut self.hist.low[low + mv.from_to()], bonus);
        }
        self.learn_cont(pt, &at.rows, bonus);
        if f_p4_deep_history() != 0 && self.deep_lesson {
            learn(&mut self.deep_main[main_index(pos.stm, at.danger.by_any, mv)], bonus);
            for row in at.rows {
                if row != CONT_NONE * 768 {
                    learn(&mut self.deep_cont[row + pt], bonus * cont_rate() / 128);
                }
            }
        }
    }

    /// `quiet_history` from the tables that only nodes with eight plies left and
    /// more have taught (`f_p4_deep_history`).
    #[inline(never)]
    fn deep_history(&self, pos: &Position, mv: Move, at: &Lookup) -> i32 {
        let pt = pos.piece_on(mv.from()) * 64 + mv.to();
        let row = |i: usize| hist_entry(&self.deep_cont, at.rows[i] + pt);
        (hist_entry(&self.deep_main, main_index(pos.stm, at.danger.by_any, mv)) * hist_w_main()
            + row(0) * hist_w_one()
            + row(1) * hist_w_two()
            + row(2) * hist_w_four())
            / 128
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
    fn correction(&self, pos: &Position, ply: usize, raw: i32) -> i32 {
        let [p, w, b, m, l, f] = self.corr_slots(pos, ply).map(|i| hist_entry(&self.hist.corr, i));
        let m = if f_v3_heavy() != 0 { 2 * m } else if f_t3_corr_minor() != 0 { 3 * m } else { m };
        if f_t3_corr_far() | f_v3_handed() | f_v3_outward() | f_o4_noise_corr() != 0 {
            let mut said = (p * corr_pawn() + (w + b) * corr_nonpawn() + m * corr_minor() + l * corr_moves() + f * corr_moves4()) / 256 / CORR_GRAIN;
            if f_t3_corr_far() != 0 {
                said += (said - said.clamp(-45, 45)) / 2;
            }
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
            return said;
        }
        (p * corr_pawn() + (w + b) * corr_nonpawn() + m * corr_minor() + l * corr_moves() + f * corr_moves4()) / 256 / CORR_GRAIN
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
        let faded = raw - raw * (pos.halfmove as i32).min(100) / 100 * fade() / 2048;
        let faded = if f_t5_quiet_fade() != 0 { shuffled(pos, raw, faded) } else { faded };
        (faded + correction).clamp(-MATE_IN_MAX + 1, MATE_IN_MAX - 1)
    }

    /// Teach every table a share of what was left of the error, `diff`, that
    /// grows with the depth of the result.
    fn learn_correction(&mut self, pos: &Position, ply: usize, diff: i32, depth: i32) {
        // Add up what is left of the error until it is gone. An entry only
        // leaks with the size of the step, the more the nearer it is to its
        // limit, so what was learned stays while nothing speaks against it.
        // By our counts an entry says less the deeper its last lesson was, so a deep
        // result may correct only twice what a shallow one does (`f_u4_corr_even`).
        let gain = corr_sum_gain();
        let share = if f_u4_corr_even() != 0 { (12 + depth * 5 / 4).min(26) * gain / 56 } else { (depth + 1) * gain / 16 };
        let share = share.min(corr_sum_rate());
        let step = diff.clamp(-corr_clip(), corr_clip()) * CORR_GRAIN * share / 256;
        let limit = corr_limit() * CORR_GRAIN;
        for slot in self.corr_slots(pos, ply) {
            let e = &mut self.hist.corr[slot];
            *e = (*e as i32 + step - *e as i32 * step.abs() / limit).clamp(-limit, limit) as i16;
        }
    }

    /// The same where a rule weighs the lesson: `worth`, in 1/256, says how much of one it is.
    fn teach_correction(&mut self, pos: &Position, ply: usize, diff: i32, depth: i32, worth: i32) {
        // Add up what is left of the error until it is gone. An entry only
        // leaks with the size of the step, the more the nearer it is to its
        // limit, so what was learned stays while nothing speaks against it.
        let gain = if f_v3_few_fast() != 0 && pos.occ().count_ones() <= 12 { corr_sum_gain() * 3 / 2 } else { corr_sum_gain() };
        let share = ((depth + 1) * gain / 16).min(corr_sum_rate());
        let step = diff.clamp(-corr_clip(), corr_clip()) * CORR_GRAIN * share / 256 * worth / 256;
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

    /// The man on `from` came there by a move of the path to `ply`.
    #[inline(always)]
    fn moved_here(&self, ply: usize, from: usize) -> bool {
        self.stack[SS..ply + SS].iter().rev().skip(1).step_by(2).any(|at| !at.mv.is_none() && at.mv.to() == from)
    }

    /// The position at `ply`, which is no draw, has stood on the board in the game.
    fn stood_before(&self, pos: &Position, ply: usize) -> bool {
        let n = self.keys.len();
        let end = (pos.halfmove as usize).min(n - self.null_floor);
        // From the first with the same side to move that lies before the root.
        let first = (ply / 2 * 2 + 2).max(4);
        (first..=end).step_by(2).any(|d| self.keys[n - d] == pos.hash)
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
    /// (Like idea: Stockfish.)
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
        (-self.adjusted(next, raw, self.correction(next, ply + 1, raw)), entry)
    }

    /// What the side to move at `pos`, the position at `ply`, can win at once by the
    /// exchange of a piece and its evaluation does not say (`unsaid`). Nothing in
    /// check. It is kept on the stack: the node before asks for it, the node itself,
    /// and the two after.
    fn prize(&mut self, pos: &Position, ply: usize) -> i32 {
        let s = ply + SS;
        if self.stack[s].prized == pos.hash {
            return self.stack[s].prize;
        }
        // What we attack is what we attacked before the last move, unless the man
        // that moved stood in one of our lines. Mostly no piece of theirs is on it.
        let last = &self.stack[s - 1];
        let mv = last.mv;
        let known = last.number > 0 && last.threats & bit(mv.from()) == 0 && !mv.is_castle() && !mv.is_en_passant();
        let hit = if known { last.threats } else { pos.attacks_by(pos.stm) };
        let prize = if pos.in_check() { 0 } else { unsaid(pos.best_exchange(hit & !pos.pieces[PAWN]).0) };
        debug_assert!(pos.in_check() || prize == unsaid(pos.best_exchange(!pos.pieces[PAWN]).0));
        self.stack[s].prized = pos.hash;
        self.stack[s].prize = prize;
        prize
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
        // (`f_q4_*`: also after a capture of the search, and only where a cut is expected.)
        let after_quiet = !self.stack[ply + SS - 1].mv.is_noisy() || f_q4_trade_check() != 0 && ply == self.entered;
        if self.check_spent || !after_quiet || f_q4_check_hoped() != 0 && !self.hopes(ply) {
            return None;
        }
        self.quiet_check(pos, ply)
    }

    /// The quiet moves that the first node of quiescence may try behind its
    /// captures: the best by the order of the search among those
    /// that lose nothing in the exchange. `gap` says how far the evaluation lies
    /// below alpha.
    #[inline(never)]
    fn quiet_tries(&self, pos: &Position, ply: usize, gap: i32) -> [Move; 2] {
        let mut best = [Move::NONE; 2];
        let two = f_g3_quiet_two() != 0 && (!handing_much() || self.hoped);
        let passed = f_g3_quiet_null() != 0 && self.stack[ply + SS - 1].mv.is_none();
        if gap > 30 || !(two || passed) {
            return best;
        }
        // (Without the table of the first plies.)
        let at = Lookup { low: None, ..self.lookup(pos, ply) };
        let mut picker = Picker::new(Move::NONE, false);
        picker.generate_quiets(pos, self, Some(&at));
        let mut found = 0;
        while found < 1 + two as usize
            && let Some(mv) = picker.take_best()
        {
            if pos.see_ge(mv, 0) && pos.is_legal(mv) {
                best[found] = mv;
                found += 1;
            }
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

    /// Quiescence at depth 0 of the search, with a note of where it began.
    #[inline(always)]
    fn hand_over(&mut self, pos: &Position, alpha: i32, beta: i32, ply: usize, cut_node: bool) -> i32 {
        if !handing_much() {
            self.hoping = if cut_node { ply } else { usize::MAX };
            return self.qsearch(pos, alpha, beta, ply);
        }
        let before = (self.entered, self.hoped);
        (self.entered, self.hoped) = (ply, cut_node);
        // Once on a path, so that the plies come to an end.
        let may_return = f_q4_trade_ply() | f_q4_old_no() != 0 && cut_node && beta - alpha == 1 && !self.handed_back;
        if may_return {
            // (What stands there afterwards is this node's.)
            self.stack[ply + SS].static_eval = NO_SCORE;
        }
        let mut score = self.qsearch(pos, alpha, beta, ply);
        if may_return && !self.stopped && score <= alpha && score > -MATE_IN_MAX && self.wants_ply(pos, alpha, ply) {
            self.handed_back = true;
            score = self.search(pos, alpha, beta, 1, ply, cut_node);
            self.handed_back = false;
        }
        (self.entered, self.hoped) = before;
        score
    }

    /// Whether the "no" of quiescence at `ply`, where the search expected a cut, is
    /// one that a real ply often turns (`f_q4_trade_ply`, `f_q4_old_no`).
    #[inline(never)]
    fn wants_ply(&self, pos: &Position, alpha: i32, ply: usize) -> bool {
        let s = ply + SS;
        let own = self.stack[s].static_eval;
        if own != NO_SCORE {
            return f_q4_trade_ply() != 0 && self.stack[s - 1].mv.is_noisy() && own >= alpha - 30;
        }
        // In check, or the table has answered: with what quiescence said before,
        // where perhaps no cut was expected.
        f_q4_old_no() != 0
            && !pos.in_check()
            && self.probe(pos, ply).is_some_and(|e| {
                e.depth == 0 && e.eval != NO_SCORE && self.adjusted(pos, e.eval, self.correction(pos, ply, e.eval)) >= alpha - 30
            })
    }

    /// Whether the search that handed over to quiescence expects the node at `ply`
    /// to beat beta: it and its opponent's nodes take turns. (False where nothing is
    /// known of it, in ProbCut.)
    #[inline(always)]
    fn hopes(&self, ply: usize) -> bool {
        ply >= self.entered && self.hoped ^ ((ply - self.entered) & 1 != 0)
    }

    /// The quiet move that the first node of quiescence may try behind its captures
    /// (`f_q4_trade_quiet`): the best by the order of the search among those that lose
    /// nothing in the exchange.
    #[inline(never)]
    fn sound_quiet(&self, pos: &Position, ply: usize) -> Option<Move> {
        let at = self.lookup(pos, ply);
        let (mut best, mut most) = (None, i32::MIN);
        let mut list = MoveList::new();
        pos.gen_moves(&mut list, false, true);
        for &mv in list.as_slice() {
            let (from, to) = (mv.from(), mv.to());
            let pt = type_of(pos.piece_on(from));
            let said = self.quiet_history(pos, mv, &at)
                + at.danger.stake(pt, from, to) * order_threat() / 32
                + order_check() * at.danger.gives_check(pt, to) as i32
                + order_attack() * at.danger.attacks_dearer(pt, to) as i32;
            if said > most && pos.see_ge(mv, 0) && pos.is_legal(mv) {
                (best, most) = (Some(mv), said);
            }
        }
        best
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

    /// Quiescence at `ply` says that a quiet move, which led to `next`, beats alpha:
    /// a search of one ply has to say so too. (Rare, and apart so that it does not
    /// stand in quiescence's way.)
    #[cold]
    #[inline(never)]
    fn confirm_quiet(&mut self, pos: &Position, next: &Position, alpha: i32, beta: i32, ply: usize, former_pv: bool) -> i32 {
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
        let score = -self.search(next, -beta, -alpha, 1, ply + 1, false);
        self.proving = false;
        score
    }

    /// A quiet move for quiescence that has nothing left to try, of each kind at most
    /// one in a node (`step`); `last` is the last quiet tried, `gap` how far the
    /// evaluation lies below alpha.
    #[inline(never)]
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
                return self.no_less(pos, ply, handed_up(&e, beta));
            }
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
                        && (e.depth >= 7 || e.eval == NO_SCORE || self.adjusted(pos, e.eval, self.correction(pos, ply, e.eval)) < beta)
                    {
                        return alpha;
                    }
                }
            } else if !pv_node && pos.halfmove < 90 && e.depth >= qs_near_depth() && e.score.abs() < MATE_IN_MAX {
                if e.bound == BOUND_LOWER && e.score + qs_near_beta() >= beta && !(asked && !self.hoped) {
                    return beta;
                }
                if e.bound == BOUND_UPPER && e.score - qs_near_alpha() <= alpha && !(asked && self.hoped) {
                    return alpha;
                }
            }
        }

        // The answer that quiescence gave here before, where the table kept a deeper
        // result that does not settle this window.
        let refused = f_h4_same_question() != 0 && !pv_node && entry.is_some_and(|e| e.depth >= 4);
        if refused && pos.halfmove < 90 {
            let least = self.kept(pos, BOUND_LOWER).filter(|&(score, _)| score >= beta);
            if let Some((score, _)) = least.or_else(|| self.kept(pos, BOUND_UPPER).filter(|&(score, _)| score <= alpha)) {
                return score;
            }
        }
        // What the position is worth at least, where the table says only at most.
        if f_h4_at_least() != 0
            && !pv_node
            && pos.halfmove < 90
            && entry.is_some_and(|e| e.bound == BOUND_UPPER)
            && beta.abs() < MATE_IN_MAX
            && let Some((score, depth)) = self.kept(pos, BOUND_LOWER)
        {
            if score >= beta {
                return score;
            }
            // (As with the table's own word, `f_t_near_hash`.)
            if depth >= 2 && score + 10 >= beta {
                return beta;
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
            let correction = self.correction(pos, ply, raw_eval);
            doubt = correction.abs();
            let own_eval = self.adjusted(pos, raw_eval, correction);
            self.stack[ply + SS].static_eval = own_eval;
            if recalling() {
                self.stack[ply + SS].correction = correction;
                self.stack[ply + SS].raw_eval = raw_eval;
            }
            let [two, one] = [2, 1].map(|back| self.stack[ply + SS - back].static_eval);
            let swing = if one == NO_SCORE { 0 } else { own_eval + one };
            let trend = if two == NO_SCORE { 0 } else { own_eval - two };
            // A wrong "no" is asked again by the node before, a wrong "yes" is not:
            // where nobody expects a "yes" it has to be a clearer one. (Not below such
            // a second look: in level endings each would call for the next, without end.)
            let doubted = 10 * (f_q4_pat_unhoped() != 0 && !pv_node && ply == self.entered && !self.hoped && !self.confirming) as i32;
            let hope = 15 * (f_l3_expected() != 0 && !pv_node && ply == self.entered && self.hoped) as i32;
            static_eval = own_eval - lean(swing, trend) - doubted + if f_l3_expected() != 0 || f_v3_remembered() != 0 { hope + self.remembered(ply) } else { 0 };
            best = entry.map_or(static_eval, |e| e.sharpen(static_eval));
            if f_v3_remembered() != 0 {
                self.stack[ply + SS].known = table_knew(best, static_eval);
            }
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
        // The last quiet tried, and how many of the `last_chance`s are used up.
        let mut last_quiet = Move::NONE;
        let mut chances = 0;
        let futility = static_eval + qs_fut() + qs_doubt() * (doubt - DOUBT) / 64 + qs_men() * weak_terms() * men(pos) / 8;

        let dearer = if f_o4_band_capture() != 0 { self.counts.dear[pos.stm] } else { 0 };
        // The quiets that quiescence's first node adds, once they are asked for, and
        // those that were tried here before them.
        let tries_quiets = if handing_much() {
            quieter() && !in_check && !pv_node && self.entered == ply
        } else {
            // (All that `quiet_tries` wants to know first.)
            quieter() && self.hoping == ply && !in_check && !pv_node && alpha - self.stack[ply + SS].static_eval <= 30
        };
        let own_gap = if tries_quiets { alpha - self.stack[ply + SS].static_eval } else { 0 };
        let mut tries: Option<[Move; 2]> = None;
        let mut before = [Move::NONE; 4];
        let mut ours = Move::NONE;
        // The sound quiet of `f_q4_trade_quiet`, asked for once: the evaluation lies at
        // most 30 below alpha, and a capture has led here.
        let mut trade = f_q4_trade_quiet() != 0
            && !in_check
            && !pv_node
            && self.entered == ply
            && previous.is_noisy()
            && alpha - self.stack[ply + SS].static_eval <= 30;
        let mut sound = Move::NONE;
        self.keys.push(pos.hash);
        while let Some(mv) = picker
            .next(pos, self, at.as_ref())
            .or_else(|| self.late_check(pos, ply, futility > alpha, &mut asked))
            .or_else(|| {
                if !std::mem::replace(&mut trade, false) {
                    return None;
                }
                sound = self.sound_quiet(pos, ply).filter(|m| !before.contains(m))?;
                Some(sound)
            })
            .or_else(|| {
                if f_l3_quiet() | f_l3_quiet_point() | f_l3_after_trade() == 0 {
                    return None;
                }
                let gap = if best_move.is_none() { alpha - static_eval } else { INF };
                if gap > 60 || chances >= 2 || in_check {
                    return None;
                }
                self.last_chance(pos, ply, gap, last_quiet, &mut chances)
            })
            .or_else(|| {
                if !quieter() || !tries_quiets {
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
            if (quieter() && tries_quiets || f_q4_trade_quiet() != 0) && !mv.is_noisy() {
                before[(tried as usize) & 3] = mv;
            }
            if best > -MATE_IN_MAX && (!quieter() || ours.is_none() || mv != ours) && (sound.is_none() || mv != sound) {
                if in_check {
                    // One sound evasion found: quiet alternatives rarely
                    // matter. But at the end of the main line, whose score the
                    // root reports, all are tried. (Stockfish, Obsidian and
                    // Caissa have this idea too.)
                    // So are they where the best so far is far below what the
                    // evaluation before the check promised.
                    let before = self.stack[ply + SS - 1].static_eval;
                    let open = before != NO_SCORE && best < -before - promise_evade();
                    // One more where the search expects this side to find a move, and one
                    // more against quiescence's own quiet check: a check that works only
                    // because we look at so few answers proves nothing.
                    let most = qs_evasions()
                        + (f_q4_evade_hoped() != 0 && self.hopes(ply)) as i32
                        + (f_q4_evade_own() != 0 && ply > self.entered && !previous.is_noisy()) as i32;
                    if !mv.is_noisy() && tried >= most && (f_a3_evade_close() == 0 || tried > most || best < alpha - 100) && !pv_node && !open {
                        break;
                    }
                } else {
                    // The capture cannot lift us to alpha even if it is free.
                    let recapture = previous.is_noisy() && mv.to() == previous.to();
                    // A recapture is never left out for what it wins.
                    // (Stockfish has this idea too.)
                    let free = mv.is_promo() || recapture;
                    if !free {
                        // (Not for a quiet check: those lift us three times as often.)
                        let futility = if f_o4_band_capture() != 0 && mv.is_noisy() { futility + dearer } else { futility };
                        let gain = futility + SEE_VALUE[victim(pos, mv)] * qs_victim() / 100;
                        if gain <= alpha {
                            best = best.max(gain);
                            continue;
                        }
                        // (By the margin that no count has moved.)
                        just = f_o4_band_capture() != 0 && mv.is_noisy() && !pv_node && (1..=80).contains(&(gain - dearer - alpha));
                    }
                    if tried >= qs_moves() && f_y4_leaf_count() == 0 && !pv_node && mv.to() != previous.to() && !mv.is_promo() {
                        continue;
                    }
                    // A bishop for a knight is an even trade.
                    let even = f_l3_even_trade() != 0 && mv.is_capture() && victim(pos, mv) == KNIGHT;
                    let gap = if even { -(SEE_VALUE[BISHOP] - SEE_VALUE[KNIGHT]) } else { 0 };
                    if !pos.see_ge(mv, qs_see() + gap)
                        && !(f_g4_qs_amends() != 0 && alpha - static_eval <= 50 && mv.is_capture() && pos.is_amended(mv))
                    {
                        continue;
                    }
                }
            }
            let mut next = *pos;
            self.play(pos, &mut next, mv, ply);
            // Only a move of the search has a place that says something.
            if f_t3_pat_place() != 0 {
                self.stack[ply + SS].number = 0;
            }
            tried += 1;
            let spent = self.check_spent;
            if !in_check && !mv.is_noisy() && next.in_check() {
                self.check_spent = true;
            }
            let mut score = -self.qsearch(&next, -beta, -alpha, ply + 1);
            if f_l3_quiet() | f_l3_quiet_point() | f_l3_after_trade() | f_l3_quiet_proof() != 0 && !in_check && !mv.is_noisy() {
                last_quiet = mv;
                if f_l3_quiet_proof() != 0 && score > alpha && !self.proving && !self.stopped {
                    score = self.confirm_quiet(pos, &next, alpha, beta, ply, former_pv);
                }
            }
            self.check_spent = spent;
            if self.stopped {
                self.keys.pop();
                return 0;
            }
            if f_o4_band_capture() != 0 && just {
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
        if !pv_node {
            self.keep_least(pos, entry, 0, bound);
            if refused {
                self.keep_answer(pos, best, 0, bound);
            }
        }
        // What a real search left here, if not enough to answer, says more to the
        // next one than captures alone.
        if f_q4_spare_table() == 0 || entry.is_none_or(|e| e.bound == BOUND_NONE || e.depth == 0) {
            self.sh.tt.store(pos.table_key(), best_move, best, raw_eval, 0, bound, former_pv, ply);
        }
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
        let margin = 16 * (se_margin() + se_former() * former as i32) + se_trust() * trust + se_lead() * weak_terms() * lead / 32;
        let reach = if f_d5_bar() != 0 { depth.min(12) } else { depth };
        let bar = e.score - reach * margin.max(16) / 256;
        // At depth 0 quiescence would answer, which knows no excluded move.
        let look = ((depth - 1) * se_share() / 100).max(1);
        if let Some(score) = self.told(pos, e.mv, bar, beta, look) {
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

    /// The place of an answer in `answers`, and what marks it as this position's.
    #[inline(always)]
    fn answer_at(pos: &Position, bound: u8) -> (usize, u64) {
        let key = pos.table_key();
        ((key as usize ^ bound as usize) % ANSWERS_KEPT, key >> 32 << 32)
    }

    /// Keep an answer beside the hash table: a score that holds at least
    /// (`BOUND_LOWER`) or at most (`BOUND_UPPER`), for a search of `depth`.
    #[inline(always)]
    fn keep_answer(&mut self, pos: &Position, score: i32, depth: i32, bound: u8) {
        if score.abs() < MATE_IN_MAX && self.kept(pos, bound).is_none_or(|(_, then)| then < depth + 4) {
            let (slot, mark) = Self::answer_at(pos, bound);
            self.answers[slot] = mark | (score as i16 as u16 as u64) << 16 | (depth.clamp(0, 255) as u64) << 8 | bound as u64;
        }
    }

    /// The hash table is about to keep an "at most", or an "at least" of less depth,
    /// in place of what `entry` says at least: that stays here.
    #[inline(always)]
    fn keep_least(&mut self, pos: &Position, entry: Option<TTEntry>, depth: i32, bound: u8) {
        if f_h4_at_least() != 0
            && let Some(e) = entry
            && e.bound & BOUND_LOWER != 0
            && e.depth > 1
            && (bound == BOUND_UPPER || e.depth > depth)
        {
            self.keep_answer(pos, e.score, e.depth, BOUND_LOWER);
        }
    }

    /// The score and depth kept beside the table under one kind of bound.
    #[inline(always)]
    fn kept(&self, pos: &Position, bound: u8) -> Option<(i32, i32)> {
        let (slot, mark) = Self::answer_at(pos, bound);
        let known = self.answers[slot];
        (known >> 32 << 32 == mark && known as u8 == bound).then_some(((known >> 16) as i16 as i32, (known >> 8 & 255) as i32))
    }

    /// The score kept for this very question, whether `pos` reaches beta in a
    /// search of `depth`. `e` is what the table holds, which does not answer it.
    #[inline(always)]
    fn kept_answer(&self, pos: &Position, e: &TTEntry, beta: i32, depth: i32) -> Option<i32> {
        let least = || self.kept(pos, BOUND_LOWER).filter(|&(score, then)| then >= depth && score >= beta);
        let most = || self.kept(pos, BOUND_UPPER).filter(|&(score, then)| then >= depth && score < beta);
        match e.bound {
            BOUND_UPPER => least().or_else(|| if f_h4_same_question() != 0 { most() } else { None }),
            BOUND_LOWER => least(),
            _ => None,
        }
        .map(|(score, _)| score)
    }

    /// The move that beat the bar when `mv` was last tested against the others
    /// here; none if none did, or that is not known.
    #[inline(always)]
    fn rival(&self, pos: &Position, mv: Move) -> Move {
        let (slot, mark) = told_at(pos, mv);
        let known = self.challengers[slot % RIVALS_KEPT];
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
        let mut next = *pos;
        self.play(pos, &mut next, mv, ply);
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
        // Back in a position that has stood on the board: whatever was tried since
        // has led nowhere, and a lead there is worth less than it says.
        if f_v4_again() != 0
            && !self.again
            && pos.halfmove as usize > ply
            && ply > 0
            && self.stack[ply + SS].excluded.is_none()
            && self.stood_before(pos, ply)
        {
            let men = pos.occ().count_ones();
            let share = if men >= 16 || men >= 8 && pos.halfmove < 20 { MANY_MEN_AGAIN } else { FEW_MEN_AGAIN };
            let (low, high) = widened(alpha, beta, share);
            self.again = true;
            let score = self.search(pos, low, high, depth, ply, cut_node);
            self.again = false;
            return narrowed(score, (low, high), (alpha, beta), share);
        }
        // A capture has refuted the first move by little: this ply more has to
        // confirm it, and no evaluation may do so instead (`f_l3_narrow_capture`).
        let mut narrow = false;
        if depth <= 0 {
            if f_l3_narrow_capture() != 0 {
                let asks = beta - alpha == 1 && self.stack[ply + SS - 1].number == 1;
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
                depth = 1;
            } else if handing_over() {
                return self.hand_over(pos, alpha, beta, ply, cut_node);
            } else {
                return self.qsearch(pos, alpha, beta, ply);
            }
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
        let partial = root && !self.barred.is_empty();
        let testing = partial || !excluded.is_none();
        let entry = if testing { None } else { self.probe(pos, ply) };

        let tt_move = if partial {
            self.first
        } else {
entry.map_or(Move::NONE, |e| e.mv)
};
        let previous = self.stack[s - 1];
        if !testing {
            self.stack[s].former_pv = pv_node
                || entry.is_some_and(|e| e.pv)
                || f_d5_contested() != 0
                    && depth >= 8
                    && entry.is_some_and(|e| {
                        e.bound != BOUND_NONE && e.depth >= depth - 4 && (alpha - 5..=beta + 5).contains(&e.score)
                    });
        }
        let former_pv = self.stack[s].former_pv;
        if let Some(e) = entry {
            // The first thread borrows the last ply from a helper's result, and
            // whatever it finds with it is told to the table a ply less deep: so
            // no result ever rests on more than was searched, and none on itself.
            // (Not where only a move may cut: that look has to be made.)
            let borrows = self.id == 0 && e.lent && depth >= BORROWS && e.depth == depth - 1 && !must_move;
            if !pv_node && (e.depth >= depth || borrows) && pos.halfmove < 90 && e.settles(alpha, beta) {
                if borrows {
                    self.borrowed += 1;
                }
                // The opponent's quiet move that allowed the cut was a poor
                // one, if it was among the first it tried.
                if hash_blame() != 0
                    && e.score >= beta
                    && !root
                    && !previous.mv.is_none()
                    && !previous.mv.is_noisy()
                    && (1..=2).contains(&previous.number) {
                    let malus = lesson(depth, malus_mult(), malus_sub(), malus_max()) * hash_blame() / 100;
                    let pt = pos.piece_on(previous.mv.to()) * 64 + previous.mv.to();
                    let rows = self.cont_rows(ply - 1);
                    self.learn_cont(pt, &rows, -malus);
                }
                return self.no_less(pos, ply, handed_up(&e, beta));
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
                return handed_up(&e, beta);
            }
        }

        // The depth this node was asked for: less may be searched.
        let full_depth = depth;
        // The table holds no answer, but the very same question may have had one:
        // from the null move, ProbCut, the test of the hash move or a node made a ply
        // shallower, which the table keeps with less depth, or from an "at least" that an
        // "at most" took the place of. (Not where a null move is confirmed.)
        if remembering()
            && !pv_node
            && !testing
            && depth >= 2
            && pos.halfmove < 90
            && !must_move
            && let Some(e) = &entry
            && let Some(score) = self.kept_answer(pos, e, beta, depth)
        {
            return score;
        }
        // As deep as asked, and short of beta by ten centipawns at most: the word
        // "at least" was given for a window that has moved since.
        if f_h4_near_least() != 0
            && !pv_node
            && pos.halfmove < 90
            && let Some(e) = entry
            && e.depth >= depth
            && e.bound == BOUND_LOWER
            && e.score + 10 >= beta
            && e.score.abs() < MATE_IN_MAX - 10
        {
            return beta;
        }

        // The path expects the node to beat beta or not to. A result that the
        // table holds from a few plies less, for this same window, is right
        // about it four times in five where the two disagree.
        let cut_node = cut_node;

        // ----- Where the node stands -----
        // `own_eval` is the corrected network, `static_eval` leans from there on
        // the evaluations before it, and `eval` is the best estimate once the
        // hash score is taken into account.
        let estimate = |own: i32| {
            // (Not by a score that quiescence got by standing pat: that is the
            // evaluation once more, as another path leaned it.)
            let pat = entry.is_some_and(|e| e.depth == 0 && e.bound == BOUND_LOWER && e.mv.is_none());
            let sharp = if pat { own } else { entry.map_or(own, |e| e.sharpen(own)) };
            // A score that only quiescence stands behind moves the estimate
            // part of the way: it saw captures alone.
            // (`f_a3_half_upper`: a score it holds for at least was made by a move
            // or by standing pat, and quiet moves could only add to it.)
            // (`f_q4_shown`: only if a move made it, not standing pat.)
            let shown = |e: &TTEntry| e.bound == BOUND_LOWER && (f_a3_half_upper() != 0 || f_q4_shown() != 0 && !e.mv.is_none());
            let half = sharp.abs() < MATE_IN_MAX && entry.is_some_and(|e| e.depth == 0 && !shown(&e));
            let share = eval_shallow();
            if f_t3_beyond() != 0 && !half {
                return beyond(own, sharp, entry);
            }
            if half { (own * (128 - share) + sharp * share) / 128 } else { sharp }
        };
        let raw_eval;
        // The correction itself, for the rules that ask on which side it lies.
        let mut said = 0;
        let mut doubt = 0;
        // What the tables learn from is the node's own evaluation.
        let own_eval = if in_check {
            raw_eval = NO_SCORE;
            NO_SCORE
        } else if testing {
            raw_eval = NO_SCORE;
            doubt = self.correction(pos, ply, self.stack[s].raw_eval).abs();
            if f_v3_against() | f_v3_hope() | f_v3_across() != 0 {
                said = self.correction(pos, ply, self.stack[s].raw_eval);
            }
            self.stack[s].static_eval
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
            let correction = self.correction(pos, ply, raw_eval);
            doubt = correction.abs();
            if f_v3_against() | f_v3_hope() | f_v3_across() != 0 {
                said = correction;
            }
            if recalling() {
                self.stack[s].correction = correction;
                self.stack[s].raw_eval = raw_eval;
            }
            self.adjusted(pos, raw_eval, correction)
        };
        self.stack[s].static_eval = own_eval;
        // What we could win at once and the evaluation does not say (`f_g4_swing`).
        let prize = if f_g4_swing() == 0 {
            0
        } else if !in_check && depth >= 3 {
            self.prize(pos, ply)
        } else {
            // Not asked, and the nodes below are not to read an old one.
            (self.stack[s].prize, self.stack[s].prized) = (0, 0);
            0
        };
        // Our evaluation against the mover's own before its move: above zero,
        // the move into this node made things worse for the mover.
        let plain_swing = if in_check || previous.static_eval == NO_SCORE { 0 } else { own_eval + previous.static_eval };
        // The same with what each side could win at once.
        let told = f_g4_swing() != 0 && !in_check && previous.static_eval != NO_SCORE;
        let swing = if told { plain_swing + prize + previous.prize } else { plain_swing };
        // Our evaluation against the one two plies ago.
        let trend = if in_check {
            0
        } else {
            let two = &self.stack[s - 2];
            let two = if two.static_eval != NO_SCORE || f_y4_trend_two() != 0 { two } else { &self.stack[s - 4] };
            if two.static_eval == NO_SCORE { 1 } else { own_eval - two.static_eval + f_g4_swing() * (prize - two.prize) }
        };
        let improving = trend > 0;
        let slope = trend.clamp(-128, 128);
        let (static_eval, eval) = if in_check {
            (NO_SCORE, -INF)
        } else {
            let leaning = own_eval - lean(swing, trend);
            let leaning = if f_v3_remembered() != 0 { leaning + self.remembered(ply) } else { leaning };
            (leaning, estimate(leaning))
        };

        if f_v3_remembered() != 0 && !testing && !in_check {
            self.stack[s].known = table_knew(eval, static_eval);
        }

        self.stack[s + 1].excluded = Move::NONE;
        self.stack[s].extended = if root { 0 } else { previous.extended };
        self.stack[s + 2].cutoffs = 0;
        self.stack[s].lengthened = !root && previous.lengthened;
        if f_d3_choice() != 0 {
            self.stack[s].with_line = (root || previous.with_line) && self.line.get(ply) == Some(&pos.hash);
        }
        if root {
            // Nothing above the root starts the count for its children.
            self.stack[s + 1].cutoffs = 0;
        }

        if !root && !testing && !must_move && !in_check && previous.static_eval != NO_SCORE {
            // A quiet move after which the evaluation swung towards the mover
            // was probably a good one, whatever the search later says.
            // (Like idea: Stockfish, Obsidian, Clover, Viridithas, Triumviratus.)
            if !previous.mv.is_none() && !previous.mv.is_noisy() {
                // Before a move is praised: does it leave a piece hanging?
                let swing = if f_g4_lesson() != 0 && plain_swing < 0 { plain_swing + self.prize(pos, ply) } else { plain_swing };
                let bonus = if f_o4_swing_unit() != 0 {
                    self.counts.note_swing(swing);
                    (-hist_swing() * swing * self.counts.calm / UNIT).clamp(-swing_most(), swing_most())
                } else {
                    (-hist_swing() * swing).clamp(-swing_most(), swing_most())
                };
                let slot = main_index(pos.stm ^ 1, previous.threats, previous.mv);
                if f_t5_swings_apart() != 0 {
                    learn(&mut self.swings[slot], bonus);
                } else {
                    hint_aloud(&mut self.hist.main[slot], bonus);
                }
                // As an answer to the move before it is known by its swing too. (Here from
                // the middling swing: from zero every answer would sink a little.)
                if f_u4_swing_reply() != 0 {
                    let row = self.cont_rows(ply - 1)[0];
                    if row != CONT_NONE * 768 {
                        let bonus = (hist_swing() * (SWING_MIDDLE - swing)).clamp(-swing_most(), swing_most());
                        let slot = row + pos.piece_on(previous.mv.to()) * 64 + previous.mv.to();
                        hint_aloud(&mut self.hist.cont[slot], bonus);
                    }
                }
            }
            // Captures too, once what we win by taking back is counted in: then the
            // evaluation does not have to wait for the end of the exchange.
            if f_g4_lesson_capture() != 0 && previous.number > 0 && previous.mv.is_capture() && !previous.mv.is_promo() {
                let most = swing_most() / 2;
                let bonus = (-hist_swing() * (plain_swing + self.prize(pos, ply)) / 2).clamp(-most, most);
                hint(&mut self.hist.capt[previous.capt], bonus, f_u4_capture_word() != 0);
            }
            // A move spared much effort that did not hurt its side deserves
            // some of it back; one that did hurt deserves less still.
            if previous.spared >= again_back() && swing <= 0 {
                depth += 1;
            } else if previous.spared >= PLY && depth >= 2 && !former_pv && swing > again_drop() {
                depth -= 1;
            }
        }

        // No cut is expected with ten plies left and more, and a fact says so too: the
        // table holds the node clearly below alpha, from however shallow a search
        // (`f_p4_known_low`), or the evaluation lies far below (`f_p4_behind`).
        if f_p4_known_low() | f_p4_behind() != 0 && (10..=19).contains(&depth) && !root && !pv_node && !testing && !cut_node && alpha.abs() < MATE_IN_MAX {
            let low = f_p4_known_low() != 0
                && entry.is_some_and(|e| e.bound == BOUND_UPPER && e.score <= alpha - 25 && e.score > -MATE_IN_MAX);
            let behind = f_p4_behind() != 0 && depth >= 13 && !in_check && static_eval <= alpha - if depth >= 16 { 75 } else { 150 };
            depth -= (low | behind) as i32;
            // What is left to search the table may hold already.
            if low | behind && pos.halfmove < 90 && let Some(e) = entry && e.depth >= depth && e.settles(alpha, beta) {
                return handed_up(&e, beta);
            }
        }

        // The hash move will be tested against the others: a deep enough
        // score says it is good.
        let test_hash = !root
            && !testing
            && depth >= se_depth() + former_pv as i32
            && (ply as i32) < self.root_depth * 2
            && entry.is_some_and(|e| {
                e.depth >= depth - se_known()
                    && (e.bound == BOUND_LOWER || e.bound == BOUND_EXACT)
                    && e.score.abs() < MATE_IN_MAX
                    && pos.is_pseudo_legal(e.mv)
            });

        // ----- Leaving early -----
        // The lead is half to a whole of the margin (`Counts::note_lead`).
        let mut on_edge = false;
        if !pv_node && !testing && !must_move && !(f_l3_narrow_capture() != 0 && narrow) {
            // Reverse futility: so far ahead that the remaining depth will not
            // change it. The margin has to go on growing with depth: a wrong
            // cut below a flat one is repeated in every iteration.
            if !in_check && !former_pv && depth <= prune_depth() + 1 && eval < MATE_IN_MAX && beta > -MATE_IN_MAX {
                let margin = rfp_margin() * depth + rfp_curve() * depth * depth / 16
                    - rfp_better() * improving as i32
                    - rfp_swing() * (swing > 0) as i32
                    + rfp_quiet() * (!tt_move.is_none() && !tt_move.is_noisy()) as i32
                    + if f_v3_against() != 0 { 90 * (-said).max(0) / 64 } else { rfp_doubt() * doubt / 64 }
                    - rfp_trend() * weak_terms() * (slope - RISE) / 128
                    + rfp_men() * weak_terms() * men(pos) * depth / 64
                    - rfp_place() * weak_terms() * place(previous.number) / 8;

                let margin = if f_v3_side() != 0 { margin - raw_eval.clamp(-300, 300) / 6 } else { margin };
                let margin = if f_v3_slide() != 0 && ply >= 2 && self.stack[s - 2].static_eval != NO_SCORE {
                    margin - (raw_eval - self.stack[s - 2].raw_eval).clamp(-60, 60) / 2
                } else {
                    margin
                };
                let mut lead = eval - beta;
                // The lead with what can be won at once, where that decides.
                if f_g4_lead() != 0 && cut_node && (4..=8).contains(&depth) && eval == static_eval && eval >= beta {
                    let hung = if rfp_hung() == 0 { 0 } else { Danger::new(pos).threatened.count_ones().min(2) as i32 };
                    let full = (margin + rfp_hung() * hung).max(depth * 4);
                    if (full - unsaid(SEE_VALUE[QUEEN])..full).contains(&lead) {
                        lead += self.prize(pos, ply);
                    }
                }
                // Three facts that say it only together (`f_c4_*`): a lead too small
                // elsewhere cuts. (With ten plies left and more no lead is enough by
                // itself: a wrong cut there would be repeated in every iteration. And an
                // evaluation that nothing is known to have risen from does not rise.)
                let together = || {
                    improving
                        && depth <= 9
                        && lead >= 0
                        // (With `f_y4_trend_two` nobody looks four plies back.)
                        && [2, 4][..2 - f_y4_trend_two() as usize].iter().any(|back| self.stack[s - back].static_eval != NO_SCORE)
                        && (f_c4_near_line() != 0 && ply <= 6 && previous.former_pv && trend > 50
                            || f_c4_late_rising() != 0 && previous.number >= 8 && Danger::new(pos).threatened == 0)
                };
                if weighing_leads() {
                    // Up to two pieces of ours under attack by cheaper ones move the margin.
                    // They are only looked for where that decides, or where a rule below
                    // asks for a part of the margin.
                    let with = |more: i32| {
                        let margin = (margin + more).max(depth * 4);
                        // (By the margin that no count has moved.)
                        let edge = follows_tide() && depth <= 6 && (margin / 2..margin).contains(&lead);
                        let margin = if f_o4_noise_lead() != 0 { margin * self.counts.unit / UNIT } else { margin };
                        let margin = if f_o4_tide_lead() != 0 { (margin - self.counts.push(pos.stm, 24)).max(depth * 4) } else { margin };
                        (margin, edge)
                    };
                    let verdict = |(margin, edge): (i32, bool)| (lead >= margin, edge);
                    let alike = verdict(with(0)) == verdict(with(rfp_hung())) && verdict(with(0)) == verdict(with(2 * rfp_hung()));
                    let parts = f_t3_rfp_expected() | f_h3_lead_prey() | f_h3_lead_hung() | f_c3_calm_lead();
                    let parts = parts | f_c4_capture_rising() | f_c4_known_quiet();
                    let hung = if lead >= 0 && (parts != 0 || !alike) {
                        rfp_hung() * Danger::new(pos).threatened.count_ones().min(2) as i32
                    } else {
                        0
                    };
                    let mut margin;
                    (margin, on_edge) = with(hung);
                    // Of the rules that ask for a part of it, the one that asks least counts:
                    // two of them do not make a quarter out of two halves.
                    let full = margin;
                    if f_t3_rfp_expected() != 0 && cut_node && previous.number > 1 && raw_eval >= beta {
                        margin = full * 5 / 8;
                    }

                    // A piece of theirs that something cheaper attacked before their
                    // move, and still does, is as good as won; one of ours that hangs
                    // is as good as lost, unless we take first.
                    if f_h3_lead_prey() | f_h3_lead_hung() != 0 && (margin.min(full * 2 / 3)..margin * 3 / 2).contains(&lead) {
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
                        && (full / 2..margin).contains(&lead)
                        && !pos.threatens_more_than(59)
                    {
                        margin = full / 2;
                    }
                    // (A lead that would be too small elsewhere cuts, `f_c4_*`.)
                    if (0..margin).contains(&lead) {
                        if together() {
                            margin = 0;
                        }
                        if f_c4_capture_rising() != 0 && improving && cut_node && tt_move.is_noisy() {
                            margin = margin.min(full / 8);
                        }
                    }
                    let two = self.stack[s - 2].mv;
                    let known_quiet = f_c4_known_quiet() != 0
                        && (full..2 * full).contains(&lead)
                        && !two.is_none()
                        && !two.is_noisy()
                        && entry.is_some_and(|e| e.bound != BOUND_NONE && e.depth >= depth - 3)
                        && !attacks_something(pos);
                    if lead >= margin
                        && !known_quiet
                        && (f_t3_rfp_unexpected() == 0 || cut_node || depth > 1)
                        // A lead that only the correction makes does not cut: the
                        // network itself must reach beta, or the hash table say so. (An
                        // upper bound, which lowers the estimate, does not.)
                        && (eval > static_eval || raw_eval >= beta)
                    {
                        return beta + lead * rfp_keep() / 100;
                    }
                } else {
                    // Up to two pieces of ours under attack by cheaper ones move the
                    // margin; they are only looked for where that decides.
                    let beats = |more: i32| {
                        let least = (margin + more).max(depth * 4);
                        // (More where results have lain far from evaluations in this game.)
                        let least = if f_o4_noise_lead() != 0 { self.counts.wary(least) } else { least };
                        lead >= least
                    };
                    let most = 2 * rfp_hung();
                    // A lead that only the correction makes does not cut: the
                    // network itself must reach beta, or the hash table say so. (An
                    // upper bound, which lowers the estimate, does not.)
                    if (eval > static_eval || raw_eval >= beta)
                        && (beats(most.max(0))
                            || most != 0
                                && beats(most.min(0))
                                && beats(rfp_hung() * Danger::new(pos).threatened.count_ones().min(2) as i32)
                            || f_c4_late_rising() | f_c4_near_line() != 0 && together())
                    {
                        return beta + lead * rfp_keep() / 100;
                    }
                }
            }

        }

        // A node that is about to be searched a ply or two shallower than asked
        // may find its answer in the table at the depth that is left.
        if f_h4_ask_again() != 0
            && !pv_node
            && !testing
            && pos.halfmove < 90
            && let Some(e) = entry
            && (full_depth - 3..full_depth).contains(&e.depth)
            && e.settles(alpha, beta) {
            let mut left = depth;
            left -= (e.depth < left
                && !former_pv
                && !in_check
                && left >= calm_depth()
                && static_eval >= beta + calm_lead()
                && Danger::new(pos).threatened == 0) as i32;
            left -= (left >= 4 && cut_node && tt_move.is_none()) as i32;
            if e.depth >= left {
                return handed_up(&e, beta);
            }
        }
        // What the opponent would do if we passed (`f_s_threat`).
        let mut threat = Move::NONE;
        let mut at = None;
        // The null move failed, and lost at least 50 (`f_h3_passed`).
        let mut stung = false;
        if !pv_node && !in_check && !testing {
            // Null move: if passing still beats beta, the position is too good.
            let push = if f_o4_tide_proof() != 0 { self.counts.push(pos.stm, 24) } else { 0 };
            let passes = depth >= 3
                && cut_node
                && !test_hash
                && !must_move
                && eval >= beta
                && (f_t3_null_raw() == 0 || depth < 9 || raw_eval >= beta)
                && static_eval + push
                    >= beta - nmp_margin_depth() * depth + nmp_margin_base() - nmp_trend() * (slope - RISE) / 128
                        + nmp_doubt() * (doubt - DOUBT) / 64
                && !previous.mv.is_none()
                && pos.has_non_pawn_material(pos.stm)
                && beta > -MATE_IN_MAX;
            // Where the opponent then wins by an exchange well more than the lead,
            // passing fails, and his capture is the reply that shows it.
            let foreseen = if f_g4_null_known() != 0 && passes {
                let mut next = *pos;
                next.make_null();
                let (won, mv) = next.best_exchange(next.attacks_by(next.stm) & !next.pieces[PAWN]);
                (won >= eval - beta + 150).then_some(mv)
            } else {
                None
            };
            if let Some(mv) = foreseen {
                threat = mv;
                stung = true;
            } else if passes {
                let r = nmp_base() + depth * nmp_slope() + ((eval - beta + push) * PLY / nmp_eval_div()).min(nmp_most()) + nmp_men() * weak_terms() * men(pos) / 8;
                // (`f_w4_null_short`: with half a pawn to spare a look a ply shallower says the
                // same in all but 1 to 4 of 10,000 cases.)
                let short = f_w4_null_short() != 0 && static_eval >= beta + 50 && depth * PLY - r >= PLY;
                let left = depth - r / PLY - short as i32;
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
                let owed = self.borrowed;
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
                            self.sh.tt.store(pos.table_key(), Move::NONE, score, raw_eval, tested, BOUND_LOWER, former_pv, ply);
                        }
                        if f_h4_same_question() != 0 {
                            self.keep_answer(pos, score, full_depth, BOUND_LOWER);
                        }
                        return score;
                    }
                }
                // Passing cost about a pawn or more: the reply is a threat.
                // (Stockfish 1 to 4 and Triumviratus have this idea too.)
                if static_eval - score >= threat_loss() {
                    threat = self.probe(&next, ply + 1).map_or(Move::NONE, |e| e.mv);
                }
                stung = static_eval - score >= 50;
            }

            // ProbCut: a capture that beats beta by a margin at reduced depth
            // almost always beats beta at full depth.
            let margin = probcut_margin() - probcut_better() * improving as i32 + probcut_doubt() * weak_terms() * (doubt - DOUBT) / 64;
            let bar = beta + margin.max(20);
            if depth >= probcut_depth()
                && cut_node
                && beta.abs() < MATE_IN_MAX
                && !entry.is_some_and(|e| e.bound != BOUND_NONE && e.score < bar)
                && (tt_move.is_none() || tt_move.is_noisy()) {
                let tt_noisy = if tt_move.is_noisy() { tt_move } else { Move::NONE };
                let mut picker = Picker::new(tt_noisy, true);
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
                    let mut next = *pos;
                    self.play(pos, &mut next, mv, ply);
                    self.stack[s].number = 0;
                    let owed = self.borrowed;
                    if quieter() && !handing_much() {
                        self.hoping = usize::MAX;
                    }
                    let mut score = -self.qsearch(&next, -bar, -bar + 1, ply + 1);
                    let d = (depth - probcut_less()).max(0);
                    // What quiescence says is confirmed 98 times in 100. By our count a look
                    // of half the depth is as good a witness as one four plies short.
                    let d = if f_w4_prob_short() != 0 { d.min((d / 2).max(1)) } else { d };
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
                        if f_h4_same_question() != 0 {
                            self.keep_answer(pos, if score < MATE_IN_MAX { score - (bar - beta) } else { score }, full_depth, BOUND_LOWER);
                        }
                        return if score < MATE_IN_MAX { score - (bar - beta) } else { score };
                    }
                }
                self.keys.pop();
            }
        }

        // So good that even the null move was not needed, or was not good
        // enough by a little: with nothing hanging a ply less will show it.
        // (Like idea: Stockfish, Stormphrax, Hobbes, Gaia.)
        if !pv_node
            && !former_pv
            && !in_check
            && !testing
            && depth >= calm_depth()
            && static_eval >= beta + calm_lead()
            && Danger::new(pos).threatened == 0
        {
            depth -= 1;
        }
        // Clearly above beta, with nothing hanging, another ply changes the answer of a
        // node half as often as elsewhere, for the same nodes: so one less (by our
        // count) with three or four left, with eight and more, and where the mark of an
        // old principal variation has kept the rule above away.
        if f_w4_calm_near() | f_w4_calm_far() | f_w4_calm_marked() != 0 && !pv_node && !in_check && !testing {
            let lead = static_eval - beta;
            let near = f_w4_calm_near() != 0 && !former_pv && (3..=4).contains(&depth) && lead >= 50;
            let far = f_w4_calm_far() != 0 && !former_pv && depth >= 8 && lead >= 75;
            let marked = f_w4_calm_marked() != 0 && former_pv && depth >= 5 && lead >= 50;
            if (near || far || marked) && Danger::new(pos).threatened == 0 {
                depth -= 1;
            }
        }
        // In check where a cut is expected it comes in 97 of 100 cases, a ply less or not.
        if f_w4_check_cut() != 0 && in_check && cut_node && !pv_node && !testing && depth >= 8 {
            depth -= 1;
        }
        // A cut that is expected and that a search one to three plies shallower has
        // found already is asked for again a ply less deep: later, not never.
        if f_w4_cut_again() != 0
            && cut_node
            && !pv_node
            && !testing
            && depth >= 8
            && entry.is_some_and(|e| e.bound == BOUND_LOWER && e.score >= beta && (1..=3).contains(&(depth - e.depth)))
        {
            depth -= 1;
        }

        // No hash move at a node expected to matter: search shallower first.
        if depth >= blind_from() && tt_move.is_none() && (pv_node && f_y4_main_blind() == 0 || cut_node && f_blind_ply() != 0) && !testing {
            depth -= 1;
        }
        // A shallower look found nothing here, but came near; the path expects a cut
        // and the evaluation stands at beta: more depth than elsewhere is worth here.
        if f_h4_contested() != 0
            && cut_node
            && !pv_node
            && !testing
            && !in_check
            && depth >= 3
            && static_eval >= beta
            && alpha.abs() < MATE_IN_MAX
            && (ply as i32) < self.root_depth * 2
            && entry.is_some_and(|e| e.bound == BOUND_UPPER && e.depth > 0 && (alpha - 20..=alpha).contains(&e.score))
        {
            depth += 1;
        }

        // ----- The hash move against the others -----
        let mut extension = 0;
        let mut gap = 0;
        // (The null move and ProbCut are not left out for this further question.)
        let further = f_i4_older_proof() | f_i4_thin_proof() | f_i4_early_test() != 0;
        let question = if test_hash {
            entry
        } else if further && !pv_node && !testing && (ply as i32) < self.root_depth * 2 {
            entry.filter(|e| further_test(pos, e, beta, depth, former_pv))
        } else {
            None
        };
        let test_hash = question.is_some();
        if let Some(e) = question {
            let (short, score) = self.singular(pos, &e, beta, depth, ply, cut_node, pv_node);
            if self.stopped {
                return 0;
            }
            if short > 0 {
                // Alone: extend, more the further the others fell short.
                gap = short;
                let doubting = se_doubt() * (1 - f_y4_alone_doubt()) * doubt / 64;
                let slack = if pv_node { se_pv() } else { 0 } - doubting;
                let ramp = |at: i32| ((short - slack) * PLY / (at + 1)).clamp(0, PLY);
                // Where the evaluation stands clearly above beta the node ends there in 97
                // of 100 cases, however alone the hash move stands: no depth for that.
                let sure = f_w4_sure_alone() != 0 && cut_node && !former_pv && !in_check && static_eval >= beta + 50;
                extension = if sure { 0 } else { PLY };
                if !sure && self.stack[s].extended < se_most() {
                    extension += ramp(se_second()) + ramp(se_third()) * (1 - f_y4_third_ply());
                }
            } else if score >= beta + if f_o4_tide_proof() != 0 { self.counts.push(pos.stm, -12).max(0) } else { 0 }
                && score.abs() < MATE_IN_MAX
                && !pv_node {
                // Even without the hash move something beats beta.
                if f_h4_same_question() != 0 {
                    self.keep_answer(pos, beta + (score - beta) * se_multi() / 100, full_depth, BOUND_LOWER);
                }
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
                extension = (extension - se_over() * ((-short).min(128) - OVER) / 64).min(0);
            }
        }

        // A lead too small to end the node: quiescence would mostly stand pat on it. Two
        // plies ask whether it holds. (Once on a path: where the lead passes to and fro
        // the line would find no end.)
        if f_i4_slim_lead() != 0
            && depth == 1
            && !pv_node
            && !testing
            && !in_check
            && !previous.lengthened
            && (beta..beta + 25).contains(&static_eval)
        {
            depth = 2;
            self.stack[s].lengthened = true;
        }

        // ----- The facts of the node, as effort spared to each of its moves -----
        let mut node = 0;
        node += eff_cut() * cut_node as i32;
        node += eff_cut_blind() * (cut_node && tt_move.is_none()) as i32;
        node += eff_all() * !(cut_node || pv_node) as i32;
        // In check no trend is known, so it is neither a reason nor paid back.
        let untold = in_check && f_y4_check_trend() != 0;
        node -= eff_in_check() * (in_check && !untold) as i32;
        // How much the node matters: it is, or was, on a principal variation.
        // That says how deep its moves deserve to be searched, not how many
        // of them: `prune_mark` weighs it apart where moves are left out.
        let mut mark = eff_pv() * pv_node as i32;
        if former_pv {
            mark += eff_ttpv();
            if let Some(e) = entry {
                mark += eff_ttpv_score() * (e.bound != BOUND_NONE && e.score > alpha && f_y4_mark_score() == 0) as i32;
                mark += eff_ttpv_depth() * (e.depth >= depth) as i32;
            }
        }
        node -= mark;
        node += eff_worse() * !(improving || untold) as i32;

        // (Whatever else has made more or less of the doubt, along the window
        // nothing of it is left.)
        let across = if static_eval > alpha { -said } else { said };
        node -= eff_doubt() * if f_v3_across() != 0 && !in_check { if across < 0 { 0 } else { doubt + across.min(64) } } else { doubt } / 32;
        if !in_check && alpha.abs() < MATE_IN_MAX {
            node += eff_behind() * (alpha - static_eval).clamp(-256, 512) / 256;
        }
        node += eff_gap() * gap.min(384) / 128 - eff_alone() * (gap > 0) as i32;
        node -= eff_swing() * swing.clamp(-256, 256) / 128;
        node += eff_men() * weak_terms() * men(pos) / 8;
        node += eff_ply() * ((ply as i32).min(32) - PLIES) / 8;
        node += eff_place() * place(previous.number) / 8;

        // What the game has shown so far counts for the first look at late moves
        // only, not for leaving moves out.
        let late = if f_v4_foreseen() | f_v4_riser() | f_v4_better() != 0 && self.story.speaks && !root { self.story.spares(ply) } else { 0 };

        // (Put where it stays: a closure's answer was copied once more.)
        if at.is_none() {
            let _ = at.insert(self.lookup(pos, ply));
        }
        let Some(at) = &at else { unreachable!() };
        self.stack[s].threats = at.danger.by_any;
        if f_h3_lead_prey() | f_h3_lead_hung() != 0 {
            self.stack[s].menaced = at.danger.threatened;
        }
        self.stack[s].pawns = at.pawns;

        let mut picker = Picker::new(if f_m3_rival() != 0 && !excluded.is_none() { self.rival(pos, excluded) } else { tt_move }, false);
        if f_h3_order() != 0 {
            picker.deep = depth >= 3;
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
        // The moves that were the hardest to refute here, by the last search of
        // this node on the principal variation and by this one (`f_d3_rivals`).
        let mut rivals = if f_d3_rivals() != 0 && pv_node && depth >= 4 && !testing { Some(Rivals::new(pos.hash)) } else { None::<Rivals> };
        let last_time: Option<Rivals> = if f_d3_rivals() != 0 { rivals.as_ref().map(|r| self.rivals[r.key as usize % RIVALS]).filter(|r| r.key == pos.hash) } else { None };
        // The moves tried, not cleared before: most nodes try one or two.
        let mut quiets = [const { MaybeUninit::<Move>::uninit() }; 64];
        let mut noisies = [const { MaybeUninit::<Move>::uninit() }; 32];
        // Nodes each of the `quiets` took, and the move that cut.
        let mut costs = [const { MaybeUninit::<u64>::uninit() }; 64];
        // How far each of the `quiets` fell short of alpha (`f_u4_narrow`).
        let mut falls = [const { MaybeUninit::<i32>::uninit() }; 64];
        let mut cut_cost = 0;
        // The depth at which each of the `quiets` was looked at last
        // (`f_m3_fair_blame`), and how far above beta the evaluation after the
        // move that cut lies (`f_m3_unsaid`).
        let mut looks = [const { MaybeUninit::<i32>::uninit() }; 64];
        let mut foretold = 0;
        let (mut n_quiets, mut n_noisies) = (0, 0);
        // Nodes each of the `noisies` took (`f_a3_costly_capture`).
        let mut noisy_costs = [0u64; 32];
        // Late quiets in a row after which the evaluation lay far below alpha
        // (`f_a3_sunk_rest`).
        let mut sunk = 0;
        let tt_noisy = tt_move.is_noisy();
        let alpha_before = alpha;
        // Moves were left out here.
        let mut left_out = false;
        // Quiets after this many moves are left out.
        let few = (lmp_base() + depth * depth) * lmp_mul() / 100;
        let few = if former_pv { few * lmp_mark() / 100 } else { few };
        // In check the count is not lowered for a falling evaluation: none is
        // known. (Stockfish 7 to 10 had this idea too.)
        let few = few * if improving | in_check || f_y4_falling_count() != 0 { 100 } else { lmp_worse() } / 100;
        // Fewer again; those the histories praise are tried all the same.
        // (Quanticade and Reckless have this idea too.)
        let few = few * lmp_few() / 128;
        let few = if f_a3_count_side() == 0 || pv_node {
            few
        } else if cut_node {
            few * 4 / 3
        } else {
            few * 2 / 3
        };
        let few = few * (128 + lmp_trend() * slope / 128) / 128;
        let vain = f_l3_vain_quiets() != 0
            && depth <= 3
            && !cut_node
            && !pv_node
            && !in_check
            && previous.number == 1
            && alpha - static_eval >= 40;
        let few = if vain { (few / 2).max(1) } else { few };
        let few = if f_o4_band_count() | f_o4_noise_count() != 0 {
            let room = if f_o4_band_count() != 0 { self.counts.room(pos.stm) } else { UNIT };
            let unit = if f_o4_noise_count() != 0 { self.counts.unit } else { UNIT };
            ((few * room + unit / 2) / unit).max(1)
        } else {
            few
        };
        // What an exchange may lose, by how far the evaluation is below alpha.
        let behind = if in_check { 0 } else { (alpha - static_eval).clamp(-256, 256) };
        let risk = 128 + see_behind() * weak_terms() * behind / 256;
        let prunable = !root && pos.has_non_pawn_material(pos.stm);
        let low_again = depth >= 12
            && !pv_node
            && !testing
            && entry.is_some_and(|e| e.bound == BOUND_UPPER && e.score <= alpha && e.times == 3);
        // What was borrowed before the moves, and before the last of them.
        let owed_before = self.borrowed;
        let mut owed_last = owed_before;
        // Where the last quiets before the count tell whether it was right.
        let tells_late = f_o4_band_count() != 0 && prunable && !pv_node && !testing && depth <= 6;
        // What a quiet may hope for beside that, by whether the table knows the node.
        let acquainted = if !pv_node && entry.is_some_and(|e| e.bound != BOUND_NONE && e.depth > 0) {
            -60 * f_t3_hope_known()
        } else {
            0
        };

        // (Counted out of check, from depth 3 to 10, and at null windows.)
        let counted = !pv_node && !testing && !in_check && (3..11).contains(&depth);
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
        let asks = glances;
        let far_behind = f_c3_vain() != 0 && counted && depth >= 4 && !cut_node && static_eval <= alpha - 75;
        let sinks = f_c3_sunk_capture() | f_c3_idle() != 0 && counted;
        let mut stakes: Option<Stakes> = None;
        // Our men that the replies to the moves searched here took.
        let mut lost = 0u64;
        // Of the quiets asked so far: after how many the evaluation sank to 75 or more
        // below alpha, and how far below it lay after the best of them.
        let mut sank = 0;
        let mut least_fall = INF;
        let mut ended = 0;
        let mut asked = 0;
        let mut in_vain = 0;
        // Up to three plies from the leaves, quiets past the count that three facts
        // together speak for: after a quiet move of theirs the first eight that lose
        // nothing, and those of good history where nothing is in danger.
        let shallow = depth <= 3 && !in_check;
        let first_eight = f_c4_first_eight() != 0 && shallow && !previous.mv.is_none() && !previous.mv.is_noisy();
        let good_late = f_c4_good_late() != 0 && shallow && tt_move.is_none() && !testing && at.danger.threatened == 0;

        self.keys.push(pos.hash);
        // Pieces that hang here, built when the first quiet move asks.
        let mut menace: Option<Menace> = None;
        let mut hanging: Option<Hanging> = None;
        let ask_deed = |menace: &mut Option<Menace>, mv: Move| {
            let danger = &at.danger;
            let menace = menace.get_or_insert_with(|| Menace::new(pos, danger.by_any, danger.threatened));
            let (pt, to) = (type_of(pos.piece_on(mv.from())), mv.to());
            // Most quiets touch none of it.
            if menace.is_far(pt, mv, danger.by_any) {
                return 0;
            }
            menace.deed(pos, pt, mv, danger.by_any, danger.cheaper[pt] >> to & 1 != 0, danger.attacks_dearer(pt, to), danger.gives_check(pt, to))
        };
        // Quiets so far that left a piece hanging, and those among the `quiets`.
        let mut left_hanging = 0;
        let mut excused = 0u64;
        // The reply that refuted the last move, and how often running before.
        let mut reply = Move::NONE;
        let mut served = 0;
        while let Some(mut mv) = picker.next(pos, self, Some(at)) {
            if auditioning() {
                while hear > 0
                    && picker.stage == ST_QUIET
                    && picker.cur < picker.end
                    && !mv.is_noisy()
                    && mv != excluded
                    && self.put_off(pos, &mut picker, mv, alpha, ply)
                {
                    hear -= 1;
                    mv = picker.next(pos, self, Some(at)).unwrap_or(mv);
                }
            }
            if mv == excluded || !pos.is_legal(mv) || partial && self.barred.contains(&mv) {
                continue;
            }
            seen += 1;
            let quiet = !mv.is_noisy();
            if passing_over() && !quiet {
                seen -= std::mem::take(&mut asked);
            }
            // The first moves of a main-line node are never left out:
            // they are the first rivals of the line.
            let prunable = prunable && !(pv_node && seen as i32 <= lmp_rivals());
            // Captures searched before do not use up the count of the quiets:
            // they say nothing about how good the quiets are. (RubiChess,
            // Caissa and Koivisto have this idea too.)
            // (`f_a3_count_captures`: they do. After two of them a late quiet beats
            // alpha 0.6 times as often as others looked at as deep, after three 0.4.)
            // (`f_h3_count`: quiets that left a piece hanging do not.)
            let count = seen as i32 - n_noisies as i32;
            let count = count + f_a3_count_captures() * n_noisies as i32 - f_h3_count() * left_hanging;
            let praised = quiet && (few + 1..=few * lmp_praised() / 128).contains(&count) && self.quiet_history(pos, mv, at) > if f_m3_level() != 0 { self.lift() } else { 0 };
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
            // A late quiet that attacks a dearer piece still gets its look where a
            // cut is expected; so the list has to be gone through (`f_l3_late_threat`).
            let threats = f_l3_late_threat() != 0 && quiet && cut_node && depth <= 2;
            let praised = praised || threats && at.danger.attacks_dearer(type_of(pos.piece_on(mv.from())), mv.to());
            let more = threats;
            let mut rule = 0;
            // To be asked of the network before it is searched (`f_a3_ask_network`).
            let mut ask = false;

            let mut known_deed = NO_DEED;
            // Past the count, quiets that answer a threat or make one are
            // searched all the same (`f_h3_in`).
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
            // (Asked only past the count: most quiets never come here.)
            let paired = (first_eight || good_late) && quiet && prunable && ended == 0 && count > few && !praised && best_score > -MATE_IN_MAX;
            let eighth = paired && first_eight && static_eval > alpha - 30;
            let good = paired && good_late && static_eval > alpha && self.quiet_history(pos, mv, at) > self.lift();
            let praised = if f_c4_first_eight() | f_c4_good_late() != 0 && paired { eighth && seen <= 8 && pos.see_ge(mv, 0) || good } else { praised };
            let more = more || eighth && seen < 8 || good;
            if quiet && (asks && ended != 0 || count > few && !praised) && prunable && best_score > -MATE_IN_MAX {
                if !asks || !glances && in_vain >= CALL_TRIES {
                    left_out = true;
                    // The moves still to come have less history, unless this one was put
                    // before them for another reason (`f_y6_count_lifted`). (Like idea: Incipit.)
                    let lifted = || {
                        let (pt, from, to) = (type_of(pos.piece_on(mv.from())), mv.from(), mv.to());
                        at.danger.gives_check(pt, to)
                            || at.danger.attacks_dearer(pt, to)
                            || at.danger.stake(pt, from, to) > 0
                            || picker.lifted[0] & bit(from) != 0 && picker.lifted[1] & bit(to) != 0
                    };
                    picker.skip_quiets = ended != 0 || !more && !(f_y6_count_lifted() != 0 && lifted());
                    asked += (threats || within || paired) as usize;
                    continue;
                } else {
                    if ended != 0 || threats || within || paired {
                        asked += 1;
                    } else if !more {
                        ended = LATE;
                    }
                    rule = if ended != 0 { ended } else { LATE };
                }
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
            if f_a3_sunk_rest() != 0
                && sunk >= 4
                && quiet
                && prunable
                && best_score > -MATE_IN_MAX
                && !at.danger.gives_check(pt, mv.to())
                && !at.danger.attacks_dearer(pt, mv.to())
                && at.danger.stake(pt, mv.from(), mv.to()) <= 0
            {
                left_out = true;
                // (One that another rule ended is counted already.)
                asked += (!asks || rule == 0) as usize;
                continue;
            }
            // Far behind where no cut is expected a fourth quiet turns nothing, nor does
            // one after three that sank.
            let sinking = f_c3_foretold() != 0 && counted && depth <= 8 && !cut_node && sank >= 3 && least_fall > 50;
            if f_c3_vain() | f_c3_foretold() != 0
                && (far_behind && seen >= 4 || sinking)
                && quiet
                && (!asks || rule == 0)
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
                if f_m3_level() != 0 {
                    let said = self.quiet_history(pos, mv, at);
                    hist = said - self.lift();
                    self.said_level += ((said << 12) - self.said_level) >> 13;
                } else {
                    hist = self.quiet_history(pos, mv, at);
                }
                own -= hist * PLY / eff_hist_quiet();
                if let Some(level) = picker.level {
                    own += (level - CLASS_LEVEL).clamp(-CLASS_MOST, CLASS_MOST) * PLY / eff_hist_quiet();
                }
                own -= at.danger.stake(pt, mv.from(), mv.to()) * eff_danger() * (1 - f_y4_danger()) / 64;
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
                    own += if f_z_idle() != 0 { eff_idle() * (4 - (4 - men(pos)).clamp(0, 4)) / 4 } else { eff_idle() };
                }
                // Part of our plan, the last main line.
                if self.plan[pos.stm][mv.from()] >> mv.to() & 1 != 0 {
                    own -= eff_plan();
                }
            } else {
                let said = self.capture_history(pos, mv, at);
                let said = if f_d5_capture_level() != 0 {
                    self.capt_level += ((said << 12) - self.capt_level) >> 12;
                    said - (self.capt_level >> 12) + 6000
                } else {
                    said
                };
                // What the exchange wins is on the board: a bad history of such
                // captures elsewhere does not speak against it.
                hist = if f_x3_won_history() != 0 && !in_check && said < 0 && pos.see_ge(mv, 1) { 0 } else { said };
                own -= hist * PLY / eff_hist_noisy();
                own -= eff_recapture() * (previous.mv.is_noisy() && previous.mv.to() == mv.to()) as i32;
            }

            // ----- Is it worth a search at all? -----
            if prunable && best_score > -MATE_IN_MAX && (!asks || rule == 0) {
                // The depth the move would get, in 1/1024 ply.
                let reach = (depth * PLY - own - (node * prune_node() + mark * prune_mark()) / 1024).max(0);
                let checks = at.danger.gives_check(pt, mv.to());
                let near = reach <= prune_depth() * PLY;
                let push = if f_o4_tide_hope() != 0 { self.counts.push(pos.stm, 24) } else { 0 };
                if quiet {
                    if !in_check && !checks && near && alpha < MATE_IN_MAX {
                        let hope = static_eval
                            + fut_base() + fut_mult() * reach / PLY + fut_doubt() * doubt / 64
                            + fut_trend() * slope / 128
                            + fut_men() * men(pos) / 8;
                        let hope = if f_o4_tide_hope() | f_t3_hope_known() | f_v3_hope() != 0 {
                            hope + push + acquainted + 96 * f_v3_hope() * said / 64
                        } else {
                            hope
                        };
                        if hope <= alpha {
                            // The moves still to come have less history,
                            // unless this one was put before them for
                            // another reason. (Incipit has this idea too.)
                            let lifted = at.danger.attacks_dearer(pt, mv.to())
                                || picker.lifted[0] & bit(mv.from()) != 0 && picker.lifted[1] & bit(mv.to()) != 0;
                            if asks {
                                rule = HOPELESS;
                                if !lifted && at.danger.stake(pt, mv.from(), mv.to()) <= 0 {
                                    ended = HOPELESS;
                                }
                            } else {
                                left_out = true;
                                picker.skip_quiets = !lifted && at.danger.stake(pt, mv.from(), mv.to()) <= 0;
                                continue;
                            }
                        }
                    }
                    // At depth 3 with the evaluation at hand, bad quiets are worth their nodes.
                    let lenient = f_c3_bad_history() != 0 && counted && depth == 3 && near_alpha;
                    let hist = if f_o4_tide_hope() != 0 { hist + 125 * push } else { hist };
                    if (!asks || rule == 0) && near && hist < -hist_prune() * (reach / 64) / (PLY / 64) - hist_spare() - promise_spare() * unseen && !lenient {
                        if f_a3_ask_network() != 0 && depth <= 3 && !in_check && alpha.abs() < MATE_IN_MAX {
                            ask = true;
                        } else if asks {
                            rule = BAD_HISTORY;
                        } else {
                            left_out = true;
                            continue;
                        }
                    }
                    // It leaves a piece hanging for nothing: near the leaves such
                    // a move is searched in vain.
                    if minding_little() && f_h3_out() != 0 && !in_check && reach <= 4 * PLY {
                        let hanging = hanging.get_or_insert_with(|| Hanging::new(pos, &at.danger));
                        if hanging.leaves(pos, &at.danger, pt, mv) {
                            left_out = true;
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
                    // (Onto a square that nothing attacks nothing is lost: 99.7 times
                    // in 100, the rest are lines that the piece itself had shut.)
                    let free = f_w4_empty_square() != 0 && at.danger.by_any >> mv.to() & 1 == 0;
                    let loses = || near && !free && !pos.see_ge(mv, -loss) && !(f_g4_amends() != 0 && !in_check && reach <= 7 * PLY && pos.is_amended(mv));
                    if (!asks || rule == 0) && loses() {
                        if asks {
                            rule = LOSES;
                        } else {
                            left_out = true;
                            continue;
                        }
                    }
                    // (The same where other rules ask for more of it.)
                    if !minding_little() && f_h3_out() != 0 && (!asks || rule == 0) && !in_check && reach <= 4 * PLY {
                        known_deed = if known_deed == NO_DEED { ask_deed(&mut menace, mv) } else { known_deed };
                        if known_deed & LEAVES != 0 {
                            left_hanging += 1;
                            if asks {
                                rule = LOSES;
                            } else {
                                left_out = true;
                                continue;
                            }
                        }
                    }
                } else {
                    // A capture that cannot come near alpha even if it wins the piece.
                    if f_a3_no_capture_futility() == 0 && !in_check && !checks && near && !mv.is_promo() && alpha < MATE_IN_MAX {
                        let hope = static_eval + cfut_base() + cfut_mult() * reach / PLY + SEE_VALUE[victim(pos, mv)] + hist / 8 + if f_o4_tide_hope() != 0 { push } else { 0 };
                        if hope <= alpha {
                            if asks {
                                rule = HOPELESS_CAPTURE;
                            } else {
                                left_out = true;
                                continue;
                            }
                        }
                    }
                    // Up to three plies from the leaves there is no time to show
                    // what a sacrifice was for, unless it is made at the king.
                    let vain_gift = f_x3_sac_leaf() != 0 && depth <= 3 && !checks && !mv.is_promo() && king_attacks(pos.king_sq(pos.stm ^ 1)) >> mv.to() & 1 == 0;
                    let least = -see_noisy() * depth * risk / 128 - hist * see_hist() / 1024;
                    let amended = || f_g4_amends() != 0 && !in_check && least <= 0 && reach <= 7 * PLY && mv.is_capture() && pos.is_amended(mv);
                    let loses = || !pos.see_ge(mv, least) && !amended() || vain_gift && !pos.see_ge(mv, -149);
                    if (!asks || rule == 0) && near && loses() {
                        if asks {
                            rule = LOSING_CAPTURE;
                        } else {
                            left_out = true;
                            continue;
                        }
                    }
                }
            }
            if asks && rule != 0 {
                let called = glances && quiet && {
                        let stakes = stakes.get_or_insert_with(|| Stakes::new(pos, previous.mv, &at.danger));
                        self.glance(pos, mv, ply, alpha, &at.danger, stakes, lost, &mut node_glances)
                    };
                if !called {
                    left_out = true;
                    in_vain += (ended != 0 && quiet) as i32;
                    continue;
                }
                in_vain = 0;
            }

            // What a quiet move does about the threats of either side. (Not asked of
            // the first move: most nodes end there.)
            let mut deed = 0;
            if minding() && !minding_little() && quiet && seen > 1 && !in_check {
                deed = if known_deed == NO_DEED { ask_deed(&mut menace, mv) } else { known_deed };
                left_hanging += ((!asks || rule == 0) && deed & LEAVES != 0) as i32;
            }

            // The hash entry of the next move arrives while this one is searched.
            // (Not at the first: most nodes end there or need no other.)
            if seen > 1 && let Some(m) = picker.upcoming() {
                self.sh.tt.prefetch(pos.table_key_after(m));
            }
            let mut next = *pos;
            self.play(pos, &mut next, mv, ply);
            if f_a3_ask_network() != 0 && ask && !next.in_check() && self.evaluate_after(&next, ply).0 < alpha {
                left_out = true;
                continue;
            }
            tried += 1;
            self.stack[s].number = seen as i32;
            owed_last = self.borrowed;
            if f_u4_unanswered() | f_g4_lesson_capture() != 0 && !quiet {
                self.stack[s].capt = capt_index(pos, at.danger.by_any, mv);
            }
            let nodes_before = self.nodes;

            if glances {
                // Whatever stands there after the search is the reply.
                self.stack[s + 1].mv = Move::NONE;
            }
            let first = mv == tt_move && test_hash;
            let mut new_depth = depth - 1;
            if first {
                new_depth += plies(extension);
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
            // More depth for a first move that was not tested, within the bounds of the
            // longer extensions: a ply, for however many reasons.
            if urging()
                && seen == 1
                && !root
                && !pv_node
                && !testing
                && !test_hash
                && above < se_most()
                && (ply as i32) < self.root_depth * 2
                && (f_i4_close_call() != 0 && (2..=4).contains(&depth) && !in_check && (beta - 50..beta).contains(&static_eval)
                    || f_i4_first_check() != 0 && (3..=8).contains(&depth) && next.in_check() && pos.see_ge(mv, 0)
                    || f_i4_two_held() != 0 && depth >= 9 && two_held(pos, at.danger.by_any)
                    || f_i4_two_answers() != 0 && depth >= 3 && in_check && cut_node && pos.legal_moves().len <= 2)
            {
                new_depth += 1;
                self.stack[s].extended += 1;
            }
            let mut score = 0;
            // The depth of the last look at the move.
            let mut looked = new_depth;

            // ----- How deep is the first look? -----
            let spared = own + node - eff_check() * next.in_check() as i32 + eff_raised() * raised;
            if depth >= 2 && seen > 1 + (root && f_y4_root_second() == 0) as usize {
                // The evaluation after the move, if it was asked for.
                let mut stands = -INF;
                let mut known: Option<TTEntry> = None;
                let mut spared = spared + eff_cutoffs() * (self.stack[s + 1].cutoffs - 1).clamp(0, 4);
                if !in_check && !next.in_check() {
                    // The evaluation of the position after the move: the
                    // child needs it anyway, so it is only asked for early.
                    let (after, child) = self.evaluate_after(&next, ply);
                    let after = match child {
                        Some(e) if f_t3_after_hash() != 0 && e.depth > 0 => -e.sharpen(-after),
                        _ => after,
                    };
                    // What the opponent then wins at once by an exchange is not in it.
                    // (Quiets far below alpha have no more to lose by it.)
                    let counts = if quiet { f_g4_after() != 0 && new_depth >= 2 && after > alpha - 60 } else { f_g4_after_capture() != 0 };
                    let after = if counts { after - self.prize(&next, ply + 1) } else { after };
                    if alpha.abs() < MATE_IN_MAX {
                        stands = after;
                        let back = if !counts { 0 } else if quiet { LEFT_QUIET } else { LEFT_CAPTURE };
                        spared -= eff_after() * (after + back - alpha).clamp(-384, 384) / 128;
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
                            f_c3_idle() != 0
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
                    if f_t3_known_lost() | f_h4_second_word() != 0 {
                        known = child;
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
                spared += eff_short() * ((alpha - best_score).clamp(0, 256) - SHORT) / 128;
                if root {
                    spared += eff_settled() * (self.settled.min(16) - 8) / 8;
                    if f_r3_by_effort() != 0 && depth >= 8 {
                        // Doublings above 1/128 of all nodes.
                        let share = doublings(self.root_nodes[mv.from_to()].max(1) as f32 * 128.0 / self.nodes as f32);
                        spared -= (200.0 * share.clamp(-2.0, 6.0)) as i32;
                    }
                    if f_r3_aftermath() != 0 && self.fell_before {
                        spared -= PLY / 2;
                    }
                    if f_r3_leader_fell() != 0 && self.leader_fell {
                        spared -= PLY;
                    }
                }
                if f_v4_foreseen() | f_v4_riser() | f_v4_better() != 0 {
                    spared += late;
                }
                if quiet && !in_check && tried > 3 && alpha.abs() < MATE_IN_MAX {
                    if f_k6_lead() != 0 && cut_node && static_eval >= alpha + 25 {
                        spared -= PLY;
                    }
                    if f_k6_far() != 0 && !cut_node && !pv_node && static_eval <= alpha - 75 {
                        spared += PLY / 2;
                    }
                }
                if f_k6_low() != 0 && low_again {
                    spared += PLY / 2;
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
                // A piece could be won instead: if that was not enough, this is not.
                if f_g4_forgone() != 0 && quiet && !root && !in_check && self.prize(pos, ply) >= unsaid(200) {
                    spared += PLY;
                }
                // ----- Ten plies left and more (`f_p4_*`) -----
                if depth >= 10 && !testing {
                    if f_p4_cut() != 0 && cut_node {
                        spared -= PLY;
                    }
                    if f_p4_tall() != 0 && depth >= 16 && !cut_node && !pv_node {
                        spared += if depth >= 20 { PLY } else { PLY / 2 };
                    }
                    // What deep nodes have taught, beside the ordinary histories and with half
                    // their weight. The middle is their own mean of late: in games of 400,000
                    // nodes a move it is 2,000 for sixty plies and 11,000 after ninety.
                    if f_p4_deep_history() != 0 && quiet {
                        let deep = self.deep_history(pos, mv, at);
                        spared += ((self.deep_level >> 12) - deep) * PLY / eff_hist_quiet() / 2;
                        self.deep_level += ((deep << 12) - self.deep_level) >> 13;
                    }
                }
                if f_p4_after() != 0 && depth >= 10 && stands != -INF {
                    spared -= (eff_after() * 2 * (stands - alpha + 60).clamp(-384, 384) / 128).clamp(-PLY, PLY);
                }
                if f_p4_number() != 0 && depth >= 10 && seen > 12 {
                    spared += PLY / 2;
                }
                // No cutoff ever touched it after these last two moves: a zero
                // there means never seen, not half good. (Not after a null move or
                // at the start: nothing is known of any move there.)
                if quiet {
                    let i = pos.piece_on(mv.from()) * 64 + mv.to();
                    let unseen = |row: usize| (row != CONT_NONE * 768) & (hist_entry(&self.hist.cont, row + i) == 0);
                    if unseen(at.rows[0]) & unseen(at.rows[1]) {
                        spared += eff_unseen();
                    }
                    // Not touched after the last move alone says nearly as much.
                    if f_a3_unseen_more() != 0 && unseen(at.rows[0]) {
                        spared += eff_unseen();
                    }
                }
                // What the move does about the threats of either side.
                if !root && deed & LEAVES != 0 {
                    spared += PLY * f_h3_leaves();
                }
                if deed & ANSWERS != 0 {
                    spared -= PLY / 2 * f_h3_answers();
                }
                // (Something of ours hung, and after it nothing does.)
                if minding_little() && f_h3_answers() != 0 && quiet && !in_check {
                    let hanging = hanging.get_or_insert_with(|| Hanging::new(pos, &at.danger));
                    if hanging.answered(pos, &at.danger, pt, mv) {
                        spared -= PLY / 2;
                    }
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

                if f_m3_near_safe() | f_m3_meets() | f_m3_remedies() != 0 && quiet && !in_check && !next.in_check() {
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

                // Where a cut is expected everything is spared two plies: too
                // much for a capture that loses nothing.
                if f_x3_cut_good() != 0 && cut_node && !quiet && !in_check && pos.see_ge(mv, 0) {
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
                    spared += eff_back() * (1 + f_a3_back_more());
                }

                // A bishop, rook or queen that this line has not moved yet: what the
                // tables say of moves after moves is mostly of men on their way.
                if f_v4_fresh_man() != 0 && quiet && !in_check && (BISHOP..=QUEEN).contains(&pt) && !self.moved_here(ply, mv.from()) {
                    spared -= PLY / 4;
                }

                if f_d3_cousins() != 0 {
                    let (worked, failed) = self.cousins[cousin(ply, mv)];
                    spared += PLY / 2 * ((worked == 0 && failed >= 3) as i32 - (worked > 0) as i32);
                }

                if f_d3_worn_mark() != 0 && former_pv && !pv_node && previous.number < 3 {
                    spared += PLY;
                }
                if f_d3_choice() != 0 && self.line.len() > 3 {
                    let early = ply < 3 || !self.stack[SS + 3].with_line;
                    spared += if early { -PLY / 2 } else { PLY / 2 };
                }

                if f_o4_tide_depth() != 0 && !root {
                    spared -= self.counts.push(pos.stm, PLY / 2);
                }
                if f_d3_tilt() != 0 {
                    spared += (new_depth - 7).clamp(-4, 4) * PLY / 8;
                }

                if f_d3_rivals() != 0 && let Some(e) = &last_time {
                    match e.moves.iter().position(|&m| m == mv) {
                        Some(0..=1) => spared -= PLY,
                        None => spared += PLY * 3 / 4,
                        _ => {}
                    }
                }
                // On a principal variation, now or before, only a share of
                // what speaks against a move counts.
                if spared > 0 {
                    let once = former_pv && !pv_node && f_y4_mark_share() == 0;
                    let kept = eff_pv_share() * pv_node as i32 + eff_ttpv_share() * once as i32;
                    spared -= spared * kept / 128;
                }
                if combining() && quiet && !root {
                    // A whole ply either way, after the share, as it was counted.
                    let known = stands > -INF;
                    let mut together = 0;
                    // Their move stood fourth or later, no answer to it is known yet,
                    // and the histories praise this one.
                    if f_c4_late_praised() != 0 && previous.number >= 4 && hist > 6000 && tt_move.is_none() && !testing {
                        together -= PLY;
                    }
                    // Nothing has come within 20 of alpha, and this move leaves the
                    // evaluation beside it.
                    if f_c4_short_near() != 0 && known && best_score > -MATE_IN_MAX && alpha - best_score > 20 && (stands - alpha).abs() <= 25 {
                        together -= PLY;
                    }
                    // Far below alpha with much depth to go, by a man that nothing attacked.
                    if f_c4_deep_calm() != 0 && known && depth >= 8 && stands < alpha - 60 && at.danger.by_any >> mv.from() & 1 == 0 {
                        together += PLY;
                    }
                    spared += together.clamp(-PLY, PLY);
                }
                let look = (new_depth * PLY - spared).clamp(PLY, new_depth.max(1) * PLY + eff_over())
                    + eff_pv_after() * pv_node as i32
                    + eff_pv_first() * (pv_node && seen <= 5) as i32;
                let d = plies(look).max(1);
                looked = d;
                self.stack[s].spared = new_depth * PLY - look;
                if noting_looks() {
                    looked = d;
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
                if score > alpha && !self.stopped {
                    // The first look surprised us; decide how deep the second goes.
                    if !root {
                        // What the table held of the position after the move before
                        // the first look: as good as that look says, or refuted by a
                        // search of three plies and more (`f_h4_second_word`).
                        let word = known.filter(|e| !pv_node && e.bound != BOUND_NONE);
                        let foretold = f_h4_second_word() != 0 && word.is_some_and(|e| e.bound & BOUND_UPPER != 0 && -e.score > alpha);
                        let refuted = f_h4_second_word() != 0 && word.is_some_and(|e| e.bound & BOUND_LOWER != 0 && -e.score <= alpha && e.depth >= 3);
                        new_depth += (f_a3_no_deeper() == 0 && score > best_score + again_deeper() + 2 * new_depth || refuted) as i32;
                        // The evaluation after the move had promised as much
                        // as the first look found: no surprise, so a ply less
                        // will do to confirm it.
                        let expected = !pv_node && stands >= alpha + again_expected();
                        // More than promised is no surprise at all, two plies less;
                        // less than alpha is one: never shorter for a small gain,
                        // and a ply deeper where all moves were to fail.
                        let twice = expected && stands >= alpha + 128;
                        let doubted = f_a3_unexpected() != 0 && !pv_node && stands != -INF && stands < alpha;
                        new_depth -= (score < best_score + again_shallower() && !(f_d5_second() != 0 && depth >= 7) && !doubted && !refuted || expected || foretold) as i32;
                        if f_a3_expected_twice() != 0 {
                            new_depth -= twice as i32;
                        }
                        if f_a3_unexpected() != 0 {
                            new_depth += (doubted && !cut_node) as i32;
                        }
                    }
                    if d < new_depth {
                        looked = new_depth;
                        score = -self.search(&next, -alpha - 1, -alpha, new_depth, ply + 1, !cut_node);
                    }
                }

            } else if !pv_node || seen > 1 {
                let dear = mv != tt_move && spared > eff_first() && f_y4_first_whole() == 0;
                let mut d = new_depth - dear as i32;
                // The more the evaluation lies above beta, the less will show it.
                // (Like idea: Feldmann's chess program Zugzwang, Stockfish, Viridithas.)
                if cut_node && !pv_node && !testing && depth >= lead_depth() {
                    let high = if in_check { 0 } else { (static_eval - beta).clamp(0, 384) };
                    // From ten plies on five times as much changed no more answers
                    // for the worse than for the better (EXPERIMENTS.md).
                    let bold = if f_y6_lead_bold() != 0 && depth >= 10 { 5 } else { 1 };
                    let less = lead_high() * bold * high / 128;
                    if less != 0 {
                        d = plies(d * PLY - less).max(d.min(1));
                    }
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
                // Where a cut was expected the answer is the likely one: half as near.
                let slight = if f_q4_confirm_less() != 0 && cut_node { again_leaf().min(10) } else { again_leaf() };
                let slight = if f_o4_tide_leaf() != 0 { slight - self.counts.push(pos.stm, 24) } else { slight };
                if d <= 0 && quiet && score > alpha && score <= alpha + slight && !self.stopped {
                    let before = std::mem::replace(&mut self.confirming, true);
                    looked = 1;
                    score = -self.search(&next, -alpha - 1, -alpha, 1, ply + 1, !cut_node);
                    self.confirming = before;
                }
            }
            // A late move beats alpha where all were to fail: by our counts half of these
            // are wrong at ten plies left and more. New ground: the table has nothing of
            // this node, or only what was found four plies shallower and more.
            if f_p4_again() | f_p4_again_twice() != 0
                && (10..=15).contains(&depth)
                && !root
                && !testing
                && !cut_node
                && !pv_node
                && seen > 1
                && score > alpha
                && score < MATE_IN_MAX
                && !self.stopped
                && above < se_most()
                && (ply as i32) < 2 * self.root_depth
                && (depth <= 12 || f_p4_again() != 0 && entry.is_none_or(|e| e.bound == BOUND_NONE || e.depth <= depth - 4))
            {
                let full = depth - 1 + f_p4_again() + (f_p4_again_twice() != 0 && depth <= 12) as i32;
                if looked < full {
                    self.stack[s].extended = above + full - (depth - 1);
                    score = -self.search(&next, -alpha - 1, -alpha, full, ply + 1, !cut_node);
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
                // Before another root move takes over, a ply more.
                let sure = f_r3_sure() != 0 && root && !partial && seen > 1;
                score = -self.search(&next, -beta, -alpha, new_depth + sure as i32, ply + 1, false);
            }
            if self.stopped {
                self.keys.pop();
                return 0;
            }
            // After more than a small subtree what was asked for before it has
            // been pushed out of the near caches again.
            if self.nodes - nodes_before > 64 {
                picker.top_asked = false;
            }
            if root {
                self.root_nodes[mv.from_to()] += self.nodes - nodes_before;
                if f_r3_leader_fell() != 0 {
                    self.leader_fell |= seen == 1 && score <= alpha;
                }
            }

            if glances && score <= alpha {
                let reply = self.stack[s + 1].mv;
                if reply.is_capture() && reply.to() != mv.to() {
                    lost |= bit(reply.to()) & pos.colors[pos.stm];
                }
            }

            // The second half of the count that ends the quiets (`Counts::note_late`).
            // (count > few / 2, that is: from the first move behind the half on.)
            if tells_late && quiet && seen > 1 && few < 2 * count && count <= few {
                self.counts.note_late(pos.stm, score > alpha);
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
                        cut_cost = self.nodes - nodes_before;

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

            // (A move that was the best for a while is a rival like the others.)
            if f_d3_rivals() != 0 && let Some(rivals) = &mut rivals {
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
                    if f_h3_blame() != 0 {
                        excused |= ((deed & LEAVES != 0) as u64) << n_quiets;
                    }
                    quiets[n_quiets].write(mv);
                    if f_m3_fair_blame() != 0 {
                        looks[n_quiets].write(looked);
                    }
                    costs[n_quiets].write(self.nodes - nodes_before);
                    falls[n_quiets].write(alpha - score);
                    n_quiets += 1;
                } else if !quiet && n_noisies < noisies.len() {
                    noisies[n_noisies].write(mv);
                    if f_a3_costly_capture() != 0 {
                        noisy_costs[n_noisies] = self.nodes - nodes_before;
                    }
                    n_noisies += 1;
                }
            }
        }
        self.keys.pop();
        if f_d3_rivals() != 0 && let Some(rivals) = rivals.map(|r| r.beside(best_move)).filter(|r| !r.moves[1].is_none()) {
            let slot = rivals.key as usize % RIVALS;
            self.rivals[slot] = rivals;
        }

        if follows_tide() && on_edge && tried != 0 {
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

        // Moves were left out for not beating the draw at hand, so that is all
        // the table may be told of them: another path here may have no draw.
        best_score = best_score.max(least);

        // (The table may be told the whole of it, `tells_whole`.)
        let whole = best_score;
        // A score far above beta from a shallow search is less certain than
        // its size suggests: pull it towards beta.
        if best_score >= beta && best_score.abs() < MATE_IN_MAX && beta.abs() < MATE_IN_MAX {
            best_score = (best_score * depth * 128 + beta * beta_weight()) / (depth * 128 + beta_weight());
        }

        // How far the result lies from the evaluation, where it says anything.
        if follows_noise() && !testing && !in_check && best_score.abs() < MATE_IN_MAX && !best_move.is_noisy() {
            let off = best_score - own_eval;
            let tells = if best_score >= beta { off > 0 } else { off < 0 || pv_node };
            self.counts.note_result(if tells { off.abs() } else { 0 });
        }

        // ----- What the tables learn from it -----
        // SAFETY: the first `n_quiets` and `n_noisies` slots have been written, each
        // as its count grew past it.
        let (quiets, costs, falls, noisies) = unsafe {
            (
                quiets[..n_quiets].assume_init_ref(),
                costs[..n_quiets].assume_init_ref(),
                falls[..n_quiets].assume_init_ref(),
                noisies[..n_noisies].assume_init_ref(),
            )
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
            self.learn_pawns(previous.pawns + pt, bonus);
            let rows = self.cont_rows(ply - 1);
            self.learn_cont(pt, &rows, bonus);
        }
        // The same of a capture that no reply answers (`f_u4_unanswered`).
        if f_u4_unanswered() != 0
            && cut_node
            && !testing
            && best_score <= alpha_before
            && previous.number >= upset_from()
            && previous.mv.is_capture()
            && !previous.mv.is_promo()
        {
            let bonus = (previous.number * upset_step()).min(upset_max());
            learn(&mut self.hist.capt[previous.capt], bonus);
        }
        // At a node of the principal variation whose score is exact nothing cuts, so
        // nothing was taught: the best quiet earns what one that cuts does
        // (`f_u4_line`). Those that failed beside it are not blamed: the histories sank
        // for it, and at equal nodes the answers were worse (counted).
        if f_u4_line() != 0 && pv_node && !testing && raised > 0 && best_score < beta && !best_move.is_noisy() {
            self.learn_quiet(pos, best_move, at, lesson(depth, hist_mult(), hist_sub(), hist_max()));
        }
        if best_score >= beta {
            self.stack[s].cutoffs += 1;
        }
        if f_m3_rival() != 0 && best_score >= beta && !excluded.is_none() {
            let (slot, mark) = told_at(pos, excluded);
            self.challengers[slot % RIVALS_KEPT] = mark | best_move.0 as u64;
        }
        if best_score >= beta {
            self.deep_lesson = f_p4_deep_history() != 0 && depth >= 8;
            // Reward the move that refuted this node; penalise those tried
            // before it. A cutoff the evaluation did not foresee says more.
            let unforeseen = !in_check && static_eval <= alpha_before;
            let surprised = hist_surprise() * (unforeseen && f_y4_foreseen() == 0) as i32;
            let lesson = |mult, sub, max| lesson(depth + surprised, mult, sub, max);
            if !best_move.is_noisy() {
                let bonus = lesson(hist_mult(), hist_sub(), hist_max());
                // Where the first move cuts the tables were right about it.
                let bonus = match f_u4_later_cut() {
                    0 => bonus,
                    _ if seen > 1 => bonus * 3 / 2,
                    _ => bonus * 3 / 4,
                };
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
                self.learn_quiet(pos, best_move, at, bonus);
                if f_m3_remedies() != 0 && remedy != 0 {
                    let row = (remedy - 1) * 768;
                    let slot = |mv: Move| row + pos.piece_on(mv.from()) * 64 + mv.to();
                    learn(&mut self.remedies[slot(best_move)], bonus);
                    for &q in quiets {
                        learn(&mut self.remedies[slot(q)], -malus);
                    }
                }
                for (i, &q) in quiets.iter().enumerate() {
                    // Blamed for the look it had, not for the depth of the node; a
                    // quarter more in all, so that the sum of blame stays.
                    let malus = if f_m3_fair_blame() != 0 {
                        // SAFETY: written together with the quiet itself.
                        let depth = (unsafe { looks[i].assume_init() } + 1).clamp(1, depth.max(1));
                        self::lesson(depth + surprised, malus_mult(), malus_sub(), malus_max()) * 5 / 4
                    } else {
                        malus
                    };
                    // Order is to save nodes: what took more of them than the
                    // move that cut is blamed more.
                    let share = if costs[i] > cut_cost { malus_dear() } else { malus_cheap() };
                    let malus = malus * share / 128;
                    let malus = match falls[i] {
                        _ if f_u4_narrow() == 0 => malus,
                        ..=NARROW => malus / 2,
                        WIDE.. => malus * 3 / 2,
                        _ => malus,
                    };
                    if f_h3_blame() == 0 || excused >> i & 1 == 0 {
                        self.learn_quiet(pos, q, at, -malus);
                    }
                }
            } else {
                let bonus = lesson(capt_mult(), capt_sub(), capt_max());
                self.learn_capture(pos, best_move, at, bonus);
            }
            let malus = lesson(capt_mult(), capt_sub(), capt_max());
            for &n in noisies {
                let malus = if f_a3_costly_capture() != 0 {
                    let cost = noisies.iter().position(|&m| m == n).map_or(0, |i| noisy_costs[i]);
                    malus * if cost > cut_cost { 6 } else { 3 } / 4
                } else {
                    malus
                };
                self.learn_capture(pos, n, at, -malus);
            }
            self.deep_lesson = false;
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
            if !pv_node && f_h4_same_question() | f_h4_at_least() != 0 {
                self.keep_least(pos, entry, depth, bound);
                // (Four plies deeper: the table refuses the new result.)
                let refused = entry.is_some_and(|e| e.depth >= depth + 4);
                if f_h4_same_question() != 0 && (depth < full_depth || refused) {
                    self.keep_answer(pos, best_score, full_depth, bound);
                }
            }
            let told = if bound == BOUND_LOWER && tells_whole(depth) { whole } else { best_score };
            // A cut rests on the move that made it, anything else on all of them.
            let owed = if best_score >= beta { owed_last } else { owed_before };
            self.sh.tt.store(pos.table_key(), best_move, told, raw_eval, self.signed(depth, owed), bound, keep_pv, ply);

            // Teach the correction tables how far off the static evaluation was.
            // How much of a lesson the result is, in 1/256.
            let weighed = f_v3_few_fast() | f_v3_both() | f_v3_capture() | f_v3_left() | f_v3_expected();
            let mut worth = if !best_move.is_noisy() { 256 } else { 64 * f_v3_capture() };
            if f_v3_left() != 0 && left_out && bound == BOUND_UPPER {
                worth /= 2;
            }
            if f_v3_expected() != 0 && cut_node != (bound == BOUND_LOWER) {
                worth /= 2;
            }

            if !in_check
                && if weighed != 0 { worth != 0 } else { !best_move.is_noisy() }
                && !(bound == BOUND_LOWER && best_score <= own_eval)
                && !(bound == BOUND_UPPER && best_score >= own_eval)
                && best_score.abs() < MATE_IN_MAX
            {
                if weighed != 0 {
                    self.teach_correction(pos, ply, best_score - own_eval, depth, worth);
                } else {
                    self.learn_correction(pos, ply, best_score - own_eval, depth);
                }
            }
            // The table had said "at least beta" from four plies less or more than that,
            // but no move got there: asked again, a ply deeper. (The table says "at most"
            // now, so this comes once.)
            if f_h4_broken_word() != 0
                && !pv_node
                && bound == BOUND_UPPER
                && depth >= 6
                && best_score > -MATE_IN_MAX
                && previous.extended < se_most()
                && (ply as i32) < self.root_depth * 2
                && entry.is_some_and(|e| e.bound == BOUND_LOWER && (1..=depth - 4).contains(&e.depth) && e.score >= beta)
            {
                return self.search(pos, beta - 1, beta, full_depth.max(depth) + 1, ply, cut_node);
            }
        }
        if root || testing { best_score } else { self.no_less(pos, ply, best_score) }
    }

    /// One iteration at the root, in a window around `guess` that widens until
    /// the score is inside. `first` is the best move so far.
    fn aspire(&mut self, pos: &Position, depth: i32, guess: i32, first: Move) -> i32 {
        self.seldepth = 0;
        self.stood = first;
        if !self.barred.is_empty() {
            self.first = first;
            self.stack[SS].former_pv = true;
            if !pos.in_check() {
                let raw = self.evaluate(pos, 0);
                let correction = self.correction(pos, 0, raw);
                self.stack[SS].static_eval = self.adjusted(pos, raw, correction);
                if recalling() {
                    self.stack[SS].correction = correction;
                    self.stack[SS].raw_eval = raw;
                }
                if f_v3_remembered() != 0 {
                    self.stack[SS].known = 0;
                }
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
                reduction = (reduction + 1).min(3);
            } else {
                // (The windows of further lines, `multi_pv`, are not iterations.)
                if f_r3_stands() | f_r3_stride() | f_r3_high_ends() | f_r3_stop_high() != 0 && self.barred.is_empty() {
                    self.calm = if self.root_best == first { self.calm + 1 } else { 0 };
                    self.open_above = false;
                }
                return v;
            }
            self.one_look = false;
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
        let worked = self.nodes;
        self.nodes = 0;
        self.stopped = false;
        // The last search was for our move before this one.
        let two_on = self.last_root != 0 && self.keys.iter().rev().nth(1) == Some(&self.last_root);
        self.stack = [EMPTY_STACK; MAX_PLY + SS + 4];
        self.hist.low.fill(0);
        self.again = false;
        if f_v4_foreseen() | f_v4_riser() | f_v4_better() | f_v4_forget() != 0 {
            self.story.begin(two_on, self.past.last().map_or(Move::NONE, |p| p.1));
        }
        if f_v4_forget() != 0 && two_on {
            // What the tables say of moves after moves was learned of positions that
            // are mostly behind us: a quarter of it goes on to the next search.
            for e in &mut self.hist.cont {
                *e = aloud(silent(*e) / 4);
            }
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
                    *e = aloud((silent(*e) as i32 * keep / 1024) as i16);
                }
                if f_t5_swings_apart() != 0 {
                    for e in &mut self.swings {
                        *e = (*e as i32 * keep / 1024) as i16;
                    }
                }
                self.usual_nodes = (3 * usual + worked) / 4;
            }
        } else if hist_keep() < 100 {
            for e in &mut self.hist.main {
                wane(e, hist_keep(), 100);
            }
            if f_t5_swings_apart() != 0 {
                for e in &mut self.swings {
                    *e = (*e as i32 * hist_keep() / 100) as i16;
                }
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
        self.runner_up = Move::NONE;
        self.root_fell = false;
        self.open_above = false;
        self.drift = 0;
        self.target_ms = f64::MAX;
        if f_r3_stands() | f_r3_stride() != 0 {
            self.calm = 0;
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
        // The depth before this one was left out (`f_r_stairs`).
        let mut skipped = false;
        // The iteration before met a score below its window (`f_r3_aftermath`).
        let mut fell = false;
        // Another line or a label for training needs the score itself.
        self.bound_will_do = wanted == 1 && limits.soft_nodes.is_none();
        self.over = false;
        // Iterations of this search on end that came to the same score.
        let mut same = 0usize;
        let mut last: Option<i32> = None;
        let mut last_scores = [resumed; 5];

        // Plies from the last iteration to this one, and the nodes up to then.
        let (mut step, mut before) = (1, 0);
        let mut depth = 0;
        // Places passed in the order of depths, which the looks back go by: the
        // same as the depth unless a rule (`f_r2_*`) leaves one out or repeats one.
        let mut turn = 0usize;
        // The highest depth from which a fall led back; the depth is the first
        // after those left out at the start.
        let (mut summit, mut woken) = (0, false);
        // The score of the iteration before.
        let mut score_before = 0;

        while depth < max_depth {
            turn += step.min(max_depth - depth) as usize;
            depth = (depth + step).min(max_depth);
            if f_r3_resume() != 0 && depth < begin {
                continue;
            }
            if f_r3_stride() != 0 && std::mem::take(&mut stride) && depth < max_depth {
                expected[turn % TRAVEL] = expected[(turn - 1) % TRAVEL];
                recent[turn & 15] = result.score;
                continue;
            }
            if f_r_stairs() != 0 {
                skipped = !skipped && self.settled >= 2 && (8..max_depth).contains(&depth);
                if skipped {
                    // What looks back over the last depths finds the score before
                    // here, and not one of many depths ago.
                    expected[turn % TRAVEL] = expected[(turn - 1) % TRAVEL];
                    recent[turn & 15] = recent[(turn - 1) & 15];
                    continue;
                }
            }
            self.root_depth = depth;
            if f_d3_cousins() != 0 {
                self.cousins.fill((0, 0));
            }
            if f_r3_rival() != 0 {
                let others = legal.as_slice().iter().copied().filter(|&m| m.from_to() != result.best.from_to() && self.root_nodes[m.from_to()] > 0);
                self.runner_up = others.max_by_key(|m| self.root_nodes[m.from_to()]).unwrap_or(Move::NONE);
            }
            self.draw = -(result.score * draw_share() / 128).clamp(-draw_most(), draw_most());
            if f_v4_riser() | f_v4_better() != 0 {
                self.story.compare(depth, result.score);
            }
            // (Not in `aspire`, which searches further lines too.)
            self.fell_before = fell;
            let score = self.aspire(pos, depth, if f_o4_window_back() != 0 && depth >= 8 && result.score.abs() < MATE_IN_MAX {
                let before = last_scores[1..4].iter().sum::<i32>() / 3;
                result.score - ((result.score - before) / 4).clamp(-10, 10)
            } else {
                result.score
            }, result.best);
            fell = self.root_fell;
            debug_assert_eq!(self.keys.len(), game_len);
            // A partly searched iteration still counts if it found a new best move.
            result.best = self.root_best;
            if f_r3_resume() != 0 && self.stopped && result.depth == 0 && begin > 1 {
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
            if depth >= plan_from() {
                self.plan = [[0; 64]; 2];
                for (i, mv) in self.pv[..self.pv_len[0].min(plan_moves() as usize * (1 + f_a3_plan_long() as usize))].iter().enumerate().filter(|(_, m)| !m.is_noisy()) {
                    self.plan[pos.stm ^ (i & 1)][mv.from()] |= 1 << mv.to();
                }
            }
            if f_d3_choice() != 0 {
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
                self.settled += step;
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
                    if depth == 1 || woken {
                        expected.fill(now);
                    }
                    if f_r3_resume() != 0 && begin > 1 && depth == begin {
                        expected.fill(1000.0 / (1.0 + (-resumed as f64 / 85.0).exp()));
                    }
                    // (A ply that was passed over counts like the one after it.)
                    for t in turn + 1 - step as usize..=turn {
                        expected[t % TRAVEL] = now;
                    }
                    let (lo, hi) = expected.iter().fold((now, now), |(lo, hi), &e| (lo.min(e), hi.max(e)));
                    // (`f_r3_still`: not even that, where the score is the same.
                    // Iterations left out are not seen to be the same.)
                    if f_r3_still() != 0 {
                        same = if last.replace(score) == Some(score) { same + 1 } else { 1 };
                    }
                    let scale = (tm_share() as f64 / 100.0 - frac)
                        * (tm_travel() as f64 / 1000.0)
                        * (hi - lo).max(if f_r3_still() != 0 && hi == lo && same >= TRAVEL { 1.0 } else { 3.0 }).sqrt();
                    self.target_ms = if self.held.is_none() { soft_ms as f64 * scale } else { f64::MAX };
                    if self.time_is_up(soft_ms as f64 * scale) || f_r3_stop_high() != 0 && self.over {
                        break;
                    }
                    if f_r2_palindrome() != 0
                        && self.held.is_none()
                        && self.spent_ms() as f64 >= 0.4 * soft_ms as f64 * scale
                        && palindrome(self.nodes / 1000)
                    {
                        break;
                    }
                }
                stride = f_r3_stride() != 0 && depth >= 8 && self.calm >= 6 && self.one_look && wanted == 1;
                if limits.soft_nodes.is_some_and(|n| self.nodes >= n) {
                    break;
                }
                if let Some(s) = limits.settle {
                    let k = s.iterations.min(15) as usize;
                    for t in turn + 1 - step as usize..=turn {
                        recent[t & 15] = score;
                    }
                    if self.nodes >= s.min_nodes && self.settled >= k as i32 {
                        let window = (turn - k..=turn).map(|t| recent[t & 15]);
                        let (lo, hi) = window.fold((INF, -INF), |(lo, hi), v| (lo.min(v), hi.max(v)));
                        if hi - lo <= s.margin {
                            break;
                        }
                    }
                }
            }
            if f_d5_stride() != 0 {
                // One more ply cost less than two fifths of all nodes before it: the
                // next iteration would mostly be this one again.
                let spent = std::mem::replace(&mut before, self.nodes);
                let grown = if step == 2 { 196 } else { 140 };
                step = if depth >= 8 && self.nodes * 100 < spent * grown { 2 } else { 1 };
            }

            // ----- Which depth comes next? -----
            // (`skipped`: `f_r_stairs` leaves none out right after one that these
            // rules left out, nor the depth to which a fall leads back.)
            woken = false;
            if f_r2_stumble() != 0 && depth >= 9 && depth > summit && score_before - score >= 8 {
                (summit, skipped) = (depth, true);
                depth -= 1 + step;
            } else {
                let effort = || self.root_nodes[result.best.from_to()] as f64 / self.nodes.max(1) as f64;
                if f_r2_snooze() != 0 && depth == 1 && self.slept >= 12 {
                    depth = (self.slept - 6).min(max_depth - 1).max(1);
                    (woken, skipped) = (true, true);
                } else if f_r2_share() != 0 && step == 1 && (7..max_depth - 1).contains(&depth) && effort() >= 0.75 {
                    // Never the last one, and what looks back over the last
                    // iterations finds the score before the gap in it.
                    depth += 1;
                    turn += 1;
                    expected[turn % TRAVEL] = expected[(turn - 1) % TRAVEL];
                    recent[turn & 15] = score;
                    skipped = true;
                }
            }
            score_before = score;
        }
        self.slept = result.depth;
        self.sh.nodes[self.id].store(self.nodes, Relaxed);
        result.nodes = self.nodes;
        if f_v4_foreseen() | f_v4_riser() | f_v4_better() | f_v4_forget() != 0 && result.depth > 0 {
            let line = if self.root_pv.first() == Some(&result.best) { &self.root_pv[..] } else { &[] };
            // (The only legal move gets a millisecond: a score from so few plies is no
            // promise that the next one can fall short of.)
            let hasty = managed && legal.len == 1;
            self.story.note((!hasty).then_some(result.score), line.get(1).copied().unwrap_or(Move::NONE));
        }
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
        h.past.clone_from(&main.past);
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
        for table in [&mut w.hist.main[..], &mut w.hist.pawn[..], &mut w.hist.cont[..], &mut w.hist.low[..]] {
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
        let own = w.adjusted(&pos, raw, w.correction(&pos, 1, raw));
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

    /// An entry tells praise from blame from no lesson at all, whatever its size and sign.
    #[test]
    fn an_entry_without_a_lesson_has_no_last_word() {
        for v in (-16384..16384).step_by(4) {
            assert_eq!([v, v | BLAMED, v | PRAISED].map(last_word), [0, -1, 1], "{v}");
        }
        // What stands in the quiets' tables is such an entry and its last word, both to be had back.
        for v in -16384..16384i32 {
            let word = if f_u4_last_word() != 0 { LAST_WORD * last_word(v) } else { 0 };
            assert_eq!(aloud(v as i16) as i32, v + word);
            assert_eq!(silent(aloud(v as i16)) as i32, v);
        }
    }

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

    /// The part of a score that counts lies on the same side of the window as the
    /// score did of the wider one, whatever is rounded, and mates stay mates.
    #[test]
    fn a_share_of_a_score_keeps_its_side() {
        for share in [MANY_MEN_AGAIN, FEW_MEN_AGAIN] {
            for alpha in (-300..300).chain([-INF, -MATE_IN_MAX - 5, -MATE_IN_MAX, 31, 4000, MATE_IN_MAX - 1, MATE_IN_MAX + 3]) {
                for beta in [alpha + 1, alpha + 7, alpha + 40, INF] {
                    let (low, high) = widened(alpha, beta, share);
                    assert!(low < high, "{alpha} {beta}");
                    for score in (low - 3..low + 4).chain(high - 3..high + 4).filter(|s| s.abs() <= INF) {
                        let counts = narrowed(score, (low, high), (alpha, beta), share);
                        assert_eq!(counts <= alpha, score <= low, "{alpha} {beta} {score} {counts}");
                        assert_eq!(counts >= beta, score >= high, "{alpha} {beta} {score} {counts}");
                    }
                }
            }
        }
        assert_eq!(narrowed(MATE - 9, (-INF, INF), (-INF, INF), FEW_MEN_AGAIN), MATE - 9);
        assert_eq!(narrowed(120, (-INF, INF), (-INF, INF), FEW_MEN_AGAIN), 80);
    }

    /// A position that stood on the board before the root is found, one of the
    /// path or before a pawn move is not.
    #[test]
    fn the_board_remembers_where_it_stood() {
        crate::tests::init();
        let mut w = Worker::new(0, Shared::new(1, 1));
        let mut pos = Position::from_fen("4k3/p7/8/8/8/8/P7/4K1N1 w - - 0 1").unwrap();
        let play = |w: &mut Worker, pos: &mut Position, m: &str| {
            let mv = pos.parse_move(m).unwrap();
            w.keys.push(pos.hash);
            pos.make(mv);
        };
        for m in ["g1f3", "e8d8", "f3g1", "d8e8"] {
            play(&mut w, &mut pos, m);
        }
        assert!(w.stood_before(&pos, 1) && w.stood_before(&pos, 3));
        assert!(!w.stood_before(&pos, 4), "it was on the path itself");
        for m in ["a2a3", "e8d8", "g1f3"] {
            play(&mut w, &mut pos, m);
        }
        assert!(!w.stood_before(&pos, 1));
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

    /// Doublings are counted as the logarithm counts them, up to a hair.
    #[test]
    fn doublings_are_a_logarithm() {
        for i in 1..200_000 {
            let x = i as f32 / 137.0;
            assert!((doublings(x) - x.log2()).abs() < 0.00002, "{x}");
        }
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
                for (id, told, left) in [(0, 8 | LENT, 9 | LENT), (0, 9, 10), (1, 9 | LENT, 10 | LENT), (1, 9, 10 | LENT)] {
                    let mut w = one_of_two(id);
                    w.root_depth = 12;
                    for &mv in pos.legal_moves().as_slice() {
                        let mut next = pos;
                        next.make(mv);
                        w.sh.tt.store(next.table_key(), Move::NONE, child, 0, told, bound, false, 2);
                    }
                    let beta = if bound == BOUND_LOWER { 600 } else { 300 };
                    let score = w.search(&pos, beta - 1, beta, 10, 1, false);
                    assert_eq!(score >= beta, bound == BOUND_UPPER);
                    let e = w.sh.tt.probe(pos.table_key(), 1).unwrap();
                    assert_eq!(e.depth | if e.lent { LENT } else { 0 }, left, "thread {id}, children {child} at {told}");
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
        let entry = TTEntry { mv, score: 30, eval: 20, depth: 8, bound: BOUND_LOWER, pv: false, lent: false, times: 0 };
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

    /// With an increment a move may always take three times its target, and
    /// the clock settles where it can. A full clock, moves to go and a game
    /// without an increment are planned as before. (The rule is asked itself, so
    /// this holds with the switch off too; with it on, the budget follows it.)
    #[test]
    fn a_purse_is_kept_for_the_hard_moves() {
        let budget = |time, inc, men, movestogo| {
            let limits = Limits { time: [Some(time); 2], inc: [inc; 2], movestogo, overhead: 30, ..Limits::default() };
            let told = limits.budget(WHITE, men).unwrap();
            let kept = limits.purse(WHITE, told);
            assert!(f_r3_purse() == 0 || told == kept, "{time}+{inc}, {men} men: {told:?} {kept:?}");
            kept
        };
        for inc in [20, 100, 600, 3_000] {
            for time in (0..400).map(|n| 40 + n * n * inc / 400) {
                for men in [32, 20, 9, 2] {
                    let (soft, hard) = budget(time, inc, men, None);
                    assert!(3 * soft <= hard.max(3), "{time}+{inc}, {men} men: {soft} {hard}");
                }
            }
        }
        assert_eq!(budget(60_600, 600, 32, None), (2_311, 12_812));
        assert_eq!(budget(10_100, 100, 32, None), (384, 2_128));
        for (time, inc, movestogo) in [(1_040, 0, None), (2_000, 600, Some(5))] {
            let (soft, hard) = budget(time, inc, 12, movestogo);
            assert!(3 * soft > hard, "{time}+{inc}, {movestogo:?}: {soft} {hard}");
        }
        // An empty clock, every search takes its target and each tenth all it
        // may: after nine easy moves four increments are there again. Without
        // the purse the clock stayed at two and a half.
        for inc in [100, 600] {
            let mut clock = 2 * inc + 30;
            for n in 1..=80 {
                let (soft, hard) = budget(clock, inc, 16, None);
                clock = clock - if n % 10 == 0 { hard } else { soft } + inc;
                assert!(clock >= 2 * inc + 30, "+{inc}: {clock} after move {n}");
                assert!(n % 10 != 9 || clock > 4 * inc, "+{inc}: {clock} after move {n}");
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

    /// Under `f_t5_quiet_fade` a lead only shrinks, without a jump from one half-move to
    /// the next, never turns over, and a greater one stays the greater.
    #[test]
    fn a_lead_shrinks_as_nothing_happens() {
        crate::tests::init();
        for fen in ["4k3/pp3ppp/2n5/8/8/2N5/PP3PPP/4K3 w - - 0 1", "r3k3/pp3ppp/2n5/8/8/2N5/PP3PPP/R3K3 w - - 0 1"] {
            let mut pos = Position::from_fen(fen).unwrap();
            let left = |pos: &Position, raw: i32| shuffled(pos, raw, raw - raw * pos.halfmove as i32 / 400);
            for run in 0..100 {
                pos.halfmove = run;
                for raw in [-2000, -301, -80, 0, 80, 300, 2000] {
                    let now = left(&pos, raw);
                    assert!(now * raw >= 0 && now.abs() <= raw.abs() && now == -left(&pos, -raw), "{fen} {run} {raw}");
                    assert!(now.abs() * 100 >= raw.abs() * 20 && left(&pos, raw + 9) >= now, "{fen} {run} {raw}");
                    pos.halfmove = run + 1;
                    let then = left(&pos, raw);
                    assert!((then - now).abs() <= 6 && then.abs() <= now.abs(), "{fen} {run} {raw}");
                    pos.halfmove = run;
                }
            }
        }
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
        assert!(w.correction(&white, 6, 0) > 0 && w.correction(&black, 6, 0) == 0);
        w.learn_correction(&black, 6, -100, 8);
        assert!(w.correction(&white, 6, 0) > 0 && w.correction(&black, 6, 0) < 0);
        let mut late = white;
        late.halfmove = 90;
        for raw in [-400, 400] {
            assert_eq!(w.adjusted(&white, raw, 0), raw);
            assert!(w.adjusted(&late, raw, 0).abs() < 400);
        }
    }
}
