//! Alpha-beta search: iterative deepening in a narrow window, one `Worker` for
//! each thread, a table of results shared by all.
//!
//! One question is asked everywhere: what are the odds that a look here changes
//! the answer? And one law turns odds into depth: a move whose odds are smaller
//! by some factor is looked at some part of a ply less deep, always the same
//! for the same factor. (If the nodes grow with depth by a factor and what a
//! look misses falls by one, the best share of the nodes follows this straight
//! line.) All that is known of a move is added up as the logarithm of its odds:
//! what the tables remember of it, whether it checks or loses something, its
//! place in the list, the evaluation after it. The sum orders the quiet moves,
//! says how deep the first look goes, and whether there is one. Every price
//! grows with the depth left, so nothing is left out for good.
//!
//! The tables of moves hold odds too, and are taught by what they had not
//! foretold (`Worker::teach`). Depth is counted in 1/1024 of a ply and carried
//! exactly; only the shared table rounds it.

use crate::attacks::{
    between, piece_attacks, bishop_attacks, king_attacks, knight_attacks, pawn_attacks, rook_attacks,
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

/// One ply, in the units of depth.
const PLY: i32 = 1024;
/// The most a table of moves can say, in 1/4096 of a unit of odds: four natural
/// logarithms, a factor of 55.
const HIST_MAX: i32 = 16384;
/// Continuation history is kept apart for quiet and noisy earlier moves.
const CONT_CLASSES: usize = 2;
/// Continuation-history row used when there is no previous move.
const CONT_NONE: usize = CONT_CLASSES * 768;
/// Slots a side of a correction table of one thread; `corr_bits` says how many
/// are used.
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
/// Iterations whose scores tell the time management how far the score travels.
const TRAVEL: usize = 6;
/// Moves of a node that are remembered to be taught from.
const TRIES: usize = 64;

/// Stack slots before ply 0, so look-backs never go out of bounds.
const SS: usize = 5;
const PV_W: usize = MAX_PLY + 1;

/// The logarithm of 0 (0) to 255, in 1/1024.
static LN: [AtomicI16; 256] = [const { AtomicI16::new(0) }; 256];
/// The chance, in 1/1024, that belongs to odds from -8 to 8, in steps of 1/64.
static CHANCE: [AtomicI16; 1024] = [const { AtomicI16::new(0) }; 1024];

/// Fill the tables. Must run once at startup.
pub fn init_tables() {
    for (n, e) in LN.iter().enumerate().skip(1) {
        e.store(((n as f64).ln() * 1024.0).round() as i16, Relaxed);
    }
    for (i, e) in CHANCE.iter().enumerate() {
        let odds = (i as f64 + 0.5) / 64.0 - 8.0;
        e.store((1024.0 / (1.0 + (-odds).exp())).round() as i16, Relaxed);
    }
}

#[inline(always)]
fn ln(n: usize) -> i32 {
    LN[n.min(255)].load(Relaxed) as i32
}

#[inline(always)]
fn chance(odds: i32) -> i32 {
    CHANCE[((odds + 8192) >> 4).clamp(0, 1023) as usize].load(Relaxed) as i32
}

/// Whole plies of a depth, to the nearest.
#[inline(always)]
fn whole(depth: i32) -> i32 {
    (depth + PLY / 2) / PLY
}

/// The correction tables of several threads together. The threads mostly search
/// the same positions, so what one has learned of the evaluation's error is of
/// use to all. Each teaches whole steps: it counts by the error that it still
/// sees, so together they do not overshoot.
///
/// Counted on the same nodes with four threads, at 2.5, 12.5 and 37.5 million of
/// them a move: these tables mend 5.3, 3.6 and 2.7 points more of the network's
/// squared error than the 29 to 32 that a thread's own mend.
///
/// (Stockfish shares its correction tables between threads and grows them with their
/// number, and names Caissa as the first to share them; Reckless, PlentyChess,
/// Integral, Igel, Halogen, Stormphrax and Berserk share theirs too.)
struct Common {
    /// As `Histories::corr`, with more slots.
    corr: Vec<AtomicI16>,
    /// So many times those of one thread, as a power of two.
    more: i32,
}

impl Common {
    /// The more threads fill the tables, the more slots; at the most 24 MB.
    fn new(threads: usize) -> Common {
        let more = threads.next_power_of_two().ilog2().min(4);
        Common { corr: (0..CORR_TABLES * 2 * CORR_SIZE << more).map(|_| AtomicI16::new(0)).collect(), more: more as i32 }
    }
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
    /// The same of the helpers' own network, for those places that ask it.
    #[cfg(helper)]
    seconds: Vec<Mutex<Nearby>>,
    /// None for one thread: it has its own.
    common: Option<Common>,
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
            #[cfg(helper)]
            seconds: (0..crew.places()).map(|_| Mutex::default()).collect(),
            common: (crew.threads() > 1).then(|| Common::new(crew.threads())),
            crew,
        })
    }
    /// The network this thread asks, or the copy of it at the thread's place: the
    /// active one, or for threads 1, 3, ... the helpers' own if there is one. (Played
    /// with four threads, of which two are such.) The hand-written evaluation is for
    /// all.
    fn network(&self, thread: usize) -> Option<&'static Network> {
        let (net, copies) = (nnue::network()?, &self.networks);
        #[cfg(helper)]
        let (net, copies) = match nnue::second::second() {
            Some(second) if thread % 2 == 1 => (second, &self.seconds),
            _ => (net, copies),
        };
        Some(match copies.get(self.crew.place(thread)) {
            None => net,
            Some(copy) => copy.lock().unwrap().of(net),
        })
    }
    /// Give the copies of the active network back. No search may be running.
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
    /// Row of the continuation-history table for the move made at this ply.
    cont: usize,
    /// Moves on the path to this node that stood alone and got more than a ply.
    extended: i32,
    /// The node is or was on a principal variation.
    marked: bool,
    /// What the search of the move at this ply is for its node.
    look: Look,
}

/// A look at a move: the only one it gets, one that is repeated deeper if the move
/// proves good, or that repetition.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Only,
    First,
    Second,
}

const EMPTY_STACK: Stack = Stack {
    static_eval: NO_SCORE,
    mv: Move::NONE,
    excluded: Move::NONE,
    must_move: false,
    cont: CONT_NONE,
    extended: 0,
    marked: false,
    look: Look::Only,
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
    /// [pawn hash][piece-to]
    pawn: [i16; PAWN_HIST * 768],
    /// [previous move's class and piece-to (+1 empty row)][piece-to]
    cont: [i16; (CONT_NONE + 1) * 768],
    /// [table][side][hash]; of use to a lone thread only (`Common`).
    corr: Corrections,
}

#[cfg(not(feature = "console"))]
type Corrections = [AtomicI16; CORR_TABLES * 2 * CORR_SIZE];
/// Apart from the rest: the first PSP has the room, but not in one piece.
#[cfg(feature = "console")]
type Corrections = Box<[AtomicI16]>;

impl Histories {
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
            (&raw mut (*p).corr).write((0..CORR_TABLES * 2 * CORR_SIZE).map(|_| AtomicI16::new(0)).collect());
            Own::from_raw(p)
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
    hist: Own<Histories>,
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

/// Move an entry of a table of moves by `step`, less the nearer it is to its limit.
#[inline(always)]
fn learn(entry: &mut i16, step: i32) {
    let v = *entry as i32;
    *entry = (v + step - v * step.abs() / HIST_MAX) as i16;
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
    #[cfg(test)]
    pub fn new(pos: &Position) -> Danger {
        let mut room = MaybeUninit::uninit();
        Danger::find(pos, &mut room);
        // SAFETY: just written.
        unsafe { room.assume_init() }
    }

    /// `new`, written where it stays. (Given back by value it was copied, in
    /// larger pieces than it had been written in, and the copy had to wait for
    /// all of them.)
    #[inline(never)]
    fn find(pos: &Position, room: &mut MaybeUninit<Danger>) {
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
        room.write(Danger { by_any, threatened, cheaper: [0, by_pawn, by_pawn, by_minor, by_rook, 0, 0, 0], checks, attacks });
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

/// What the opponent has shown that he takes if we do nothing about it, by the
/// replies that refuted a pass or the first moves tried.
struct Threat {
    /// The men he takes.
    men: u64,
    /// By type of piece, where one of ours guards them, hits the taker or stands in his way.
    cures: [u64; 6],
}

impl Threat {
    const NONE: Threat = Threat { men: 0, cures: [0; 6] };

    #[inline(never)]
    fn add(&mut self, pos: &Position, taker: usize, man: usize) {
        self.men |= bit(man);
        let (way, occ) = (between(taker, man), pos.occ());
        for sq in [taker, man] {
            let (diagonal, straight) = (bishop_attacks(sq, occ), rook_attacks(sq, occ));
            let from = [pawn_attacks(pos.stm ^ 1, sq), knight_attacks(sq), diagonal, straight, diagonal | straight, king_attacks(sq)];
            for (cure, from) in self.cures.iter_mut().zip(from) {
                *cure |= from | way;
            }
        }
    }

    /// What a quiet move does about it, as odds.
    #[inline(always)]
    fn odds(&self, pt: usize, from: usize, to: usize) -> i32 {
        if self.men >> from & 1 != 0 {
            odds_goes()
        } else if self.cures[pt] >> to & 1 != 0 {
            odds_cures()
        } else {
            -odds_ignores()
        }
    }
}

/// Where to read the histories of the moves of one node.
struct Lookup {
    danger: Danger,
    /// Continuation rows of the moves one, two and four plies back.
    rows: Rows,
    pawns: usize,
}

/// No odds: ask for them.
const UNSAID: i32 = i32::MIN;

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
    /// The odds of the move handed out last, `UNSAID` for the table's.
    said: i32,
    /// The quiet moves have been ordered by what they do about the threat.
    heard: bool,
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
            said: UNSAID,
            heard: false,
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
        unsafe {
            self.score_quiets_avx2(pos, w, at, start);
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
            let odds = w.quiet_odds(pos, self.list.get(i), at);
            self.set_score(i, odds);
        }
    }

    /// `score_quiets`: the table entries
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
            // As in the plain version: value * odds_stake() / 500, rounded
            // towards zero, so that the sign can be put on afterwards. Nothing
            // for a pawn, which is never at stake, nor for a king.
            let mut values = [0i32; 8];
            for pt in KNIGHT..=QUEEN {
                values[pt] = SEE_VALUE[pt] * odds_stake() / 500;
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
            let weights = pair(odds_main(), odds_pawn()) | pair(odds_one(), odds_two()) << 32;
            let weights = _mm256_set1_epi64x(weights as i64);
            let weight_four = set(odds_four());

            let mut number = _mm256_sub_epi32(set((MAX_MOVES - 1 - start) as i32), _mm256_setr_epi32(0, 1, 2, 3, 4, 5, 6, 7));
            let mut i = start;
            while i < len {
                let two = |i: usize| _mm256_madd_epi16(_mm256_loadu_si256(four.add(i).cast()), weights);
                let sum = _mm256_permute4x64_epi64::<0b11_01_10_00>(_mm256_hadd_epi32(two(i), two(i + 4)));
                let rest = _mm256_loadu_si256(last.add(i).cast());
                let sum = _mm256_add_epi32(sum, _mm256_madd_epi16(rest, weight_four));
                // / 512, rounded towards zero.
                let below = _mm256_srli_epi32::<23>(_mm256_srai_epi32::<31>(sum));
                let mut s = _mm256_srai_epi32::<9>(_mm256_add_epi32(sum, below));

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
                s = _mm256_add_epi32(s, _mm256_and_si256(_mm256_sub_epi32(zero, check), set(odds_check())));
                let attack = look(_mm256_andnot_si256(upper, _mm256_permutevar8x32_epi32(attacks, half)));
                s = _mm256_add_epi32(s, _mm256_and_si256(_mm256_sub_epi32(zero, attack), set(odds_attack())));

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
        // (Quiescence does not work out what is attacked: as if nothing were.)
        let threats = at.map_or(0, |at| at.danger.by_any);
        for i in 0..self.list.len {
            let odds = w.noisy_odds(pos, self.list.get(i), threats);
            self.set_score(i, odds);
        }
        self.cur = 0;
        self.end = self.list.len;
        self.seal();
    }

    #[inline(never)]
    fn generate_quiets(&mut self, pos: &Position, w: &Worker, at: Option<&Lookup>, threat: &Threat) {
        let start = self.list.len;
        if let (false, Some(at)) = (self.skip_quiets, at) {
            pos.gen_moves(&mut self.list, false, true);
            self.score_quiets(pos, w, at, start);
            if threat.men != 0 {
                for i in start..self.list.len {
                    let m = self.list.get(i);
                    let odds = threat.odds(type_of(pos.piece_on(m.from())), m.from(), m.to());
                    // The odds stand above the slot's number (`set_score`).
                    unsafe { *self.keys.get_unchecked_mut(i).assume_init_mut() += odds << 8 };
                }
                self.heard = true;
            }
        }
        self.cur = start;
        self.end = self.list.len;
        self.seal();
    }

    fn next(&mut self, pos: &Position, w: &Worker, at: Option<&Lookup>, threat: &Threat) -> Option<Move> {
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
                    // Likely to be searched: ask for its entry in the table.
                    w.sh.tt.prefetch(pos.table_key_after(m));
                    self.said = score;
                    // Captures that lose material wait until after the quiets.
                    let least = -score * order_loss() / 1024;
                    if !pos.see_ge(m, least) {
                        self.list.set(self.bad_end, m);
                        self.bad_end += 1;
                        continue;
                    }
                    return Some(m);
                }
                ST_GEN_QUIET => {
                    self.generate_quiets(pos, w, at, threat);
                    self.stage = ST_QUIET;
                }
                ST_QUIET => {
                    if self.skip_quiets || self.cur == self.end {
                        self.stage = ST_BAD_NOISY;
                        self.cur = 0;
                        continue;
                    }
                    let (m, score) = self.pick_best();
                    if m == self.tt {
                        continue;
                    }
                    self.said = score;
                    return Some(m);
                }
                ST_BAD_NOISY => {
                    if self.cur == self.bad_end {
                        self.stage = ST_DONE;
                        continue;
                    }
                    self.cur += 1;
                    self.said = UNSAID;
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
            pv: vec![Move::NONE; PV_W * PV_W],
            pv_len: [0; PV_W + 1],
            keys: Vec::with_capacity(1024),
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
            lot: LeafLot::default(),
            own_size: false,
        }
    }

    /// Forget everything learned (new game).
    pub fn clear(&mut self) {
        self.hist.main.fill(0);
        self.hist.pawn.fill(0);
        self.hist.capt.fill(0);
        self.hist.cont.fill(0);
        self.hist.corr.iter_mut().for_each(|e| *e.get_mut() = 0);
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
                value.clamp(-MATE_IN_MAX + 1, MATE_IN_MAX - 1)
            }
            None => eval::evaluate(pos),
        }
    }

    /// Fills `room`, where the answer stays while the node lasts (`Danger::find`).
    #[inline(always)]
    fn lookup<'a>(&self, pos: &Position, ply: usize, room: &'a mut MaybeUninit<Lookup>) -> &'a Lookup {
        let at = room.as_mut_ptr();
        // SAFETY: every field is written, and `MaybeUninit<Danger>` lies as `Danger` does.
        unsafe {
            Danger::find(pos, &mut *(&raw mut (*at).danger).cast());
            (&raw mut (*at).rows).write(self.cont_rows(ply));
            (&raw mut (*at).pawns).write((pos.pawn_hash as usize % PAWN_HIST) * 768);
            room.assume_init_ref()
        }
    }

    #[inline(always)]
    fn cont_rows(&self, ply: usize) -> Rows {
        let s = ply + SS;
        [1, 2, 4].map(|back| self.stack[s - back].cont * 768)
    }

    /// The logarithm of the odds that a quiet move is a good one here, beside those
    /// of any move: what the tables together say, and what it does.
    #[inline(always)]
    fn quiet_odds(&self, pos: &Position, mv: Move, at: &Lookup) -> i32 {
        let piece = pos.piece_on(mv.from());
        let (pt, to) = (type_of(piece), mv.to());
        let i = piece * 64 + to;
        let tables = hist_entry(&self.hist.main, main_index(pos.stm, at.danger.by_any, mv)) * odds_main()
            + hist_entry(&self.hist.pawn, at.pawns + i) * odds_pawn()
            + hist_entry(&self.hist.cont, at.rows[0] + i) * odds_one()
            + hist_entry(&self.hist.cont, at.rows[1] + i) * odds_two()
            + hist_entry(&self.hist.cont, at.rows[2] + i) * odds_four();
        tables / 512
            + at.danger.stake(pt, mv.from(), to) * odds_stake() / 500
            + odds_check() * at.danger.gives_check(pt, to) as i32
            + odds_attack() * at.danger.attacks_dearer(pt, to) as i32
    }

    /// The same for a capture or a promotion.
    #[inline(always)]
    fn noisy_odds(&self, pos: &Position, mv: Move, threats: u64) -> i32 {
        let odds = hist_entry(&self.hist.capt, capt_index(pos, threats, mv)) * odds_capt() / 512
            + SEE_VALUE[victim(pos, mv)] * odds_victim() / 500;
        match mv.is_promo() {
            true if mv.promo_type() == QUEEN => odds + 3000,
            true => odds - 6000,
            false => odds,
        }
    }

    /// Slots of the correction tables for `pos`, the position at `ply`.
    #[inline(always)]
    fn corr_slots(&self, pos: &Position, ply: usize, more: i32) -> [usize; CORR_TABLES] {
        let bits = corr_bits() + more;
        let last = self.stack[ply + SS - 1].cont * (CONT_NONE + 1);
        let pair = |n: usize| {
            let moves = (last + self.stack[ply + SS - n].cont) as u64;
            (moves.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - bits)) as usize
        };
        let slot = |table: usize, key: usize| ((table * 2 + pos.stm) * CORR_SIZE << more) + (key & ((1 << bits) - 1));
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
        match &self.sh.common {
            Some(common) => self.prefetch_common(common, pos, ply),
            None => self.corr_slots(pos, ply, 0).iter().for_each(|&i| prefetch(self.hist.corr.as_ptr().wrapping_add(i))),
        }
    }

    /// The same for several threads. Apart, as `common_correction`: so a lone thread
    /// reckons its slots with numbers known when the program is built.
    #[inline(never)]
    fn prefetch_common(&self, common: &Common, pos: &Position, ply: usize) {
        for slot in self.corr_slots(pos, ply, common.more) {
            prefetch(common.corr.as_ptr().wrapping_add(slot));
        }
    }

    /// How far the static evaluation has lately been wrong in positions that
    /// share this one's structure, pieces or last moves, in centipawns. Its
    /// size also says how little the evaluation is to be trusted here.
    #[inline(always)]
    fn correction(&self, pos: &Position, ply: usize) -> i32 {
        match &self.sh.common {
            Some(common) => self.common_correction(common, pos, ply),
            None => self.weigh_corrections(&self.hist.corr, self.corr_slots(pos, ply, 0)),
        }
    }

    #[inline(never)]
    fn common_correction(&self, common: &Common, pos: &Position, ply: usize) -> i32 {
        self.weigh_corrections(&common.corr, self.corr_slots(pos, ply, common.more))
    }

    #[inline(always)]
    fn weigh_corrections(&self, corr: &[AtomicI16], slots: [usize; CORR_TABLES]) -> i32 {
        let [p, w, b, m, l, f] = slots.map(|i| {
            debug_assert!(i < corr.len());
            // SAFETY: a slot is below the tables' number times two sides times their slots a side.
            unsafe { corr.get_unchecked(i).load(Relaxed) as i32 }
        });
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
        let step = diff.clamp(-corr_clip(), corr_clip()) * CORR_GRAIN * share / 256;
        let limit = corr_limit() * CORR_GRAIN;
        let (corr, slots) = match &self.sh.common {
            Some(common) => (&common.corr[..], self.corr_slots(pos, ply, common.more)),
            None => (&self.hist.corr[..], self.corr_slots(pos, ply, 0)),
        };
        for slot in slots {
            // Of two threads that write at once the slower one's step may be lost.
            let e = corr[slot].load(Relaxed) as i32;
            corr[slot].store((e + step - e * step.abs() / limit).clamp(-limit, limit) as i16, Relaxed);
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
        if score < self.drawn(ply) && self.can_repeat(pos, ply) { self.drawn(ply) } else { score }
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
        if qs_check() == 0 || !near || pos.in_check() || std::mem::replace(asked, true) {
            return None;
        }
        if self.check_spent || self.stack[ply + SS - 1].mv.is_noisy() {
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
                    let sum = |i: usize| hist_entry(&self.hist.cont, i);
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
        let mut marked = pv_node;
        if let Some(e) = entry {
            tt_move = e.mv;
            marked |= e.pv;
            if !pv_node && pos.halfmove < 90 && e.settles(alpha, beta) {
                return self.no_less(pos, ply, e.score);
            }
        }

        let raw_eval;
        let mut best;
        let mut hope = -INF;
        if in_check {
            raw_eval = NO_SCORE;
            self.stack[ply + SS].static_eval = NO_SCORE;
            best = -INF;
        } else {
            raw_eval = match entry {
                Some(e) if e.eval != NO_SCORE => e.eval,
                _ => self.evaluate(pos, ply),
            };
            let own_eval = self.adjusted(pos, raw_eval, self.correction(pos, ply));
            self.stack[ply + SS].static_eval = own_eval;
            best = entry.map_or(own_eval, |e| e.sharpen(own_eval));
            if best >= beta {
                if best.abs() < MATE_IN_MAX {
                    best = beta + (best - beta) * qs_keep() / 100;
                }
                if entry.is_none_or(|e| e.bound == BOUND_NONE) {
                    self.sh.tt.store(pos.table_key(), Move::NONE, best, raw_eval, 0, BOUND_LOWER, marked, ply);
                }
                return best;
            }
            alpha = alpha.max(best);
            hope = own_eval + qs_spare();
        }

        if !in_check && !tt_move.is_noisy() {
            tt_move = Move::NONE;
        }
        let mut room = MaybeUninit::uninit();
        let at = if in_check { Some(self.lookup(pos, ply, &mut room)) } else { None };
        let previous = self.stack[ply + SS - 1].mv;
        let mut picker = Picker::new(tt_move, true);
        let mut best_move = Move::NONE;
        let mut tried = 0;
        self.keys.push(pos.hash);
        let mut asked = false;
        while let Some(mv) =
            picker.next(pos, self, at, &Threat::NONE).or_else(|| self.late_check(pos, ply, hope > alpha, &mut asked))
        {
            if !pos.is_legal(mv) {
                continue;
            }
            if best > -MATE_IN_MAX {
                if in_check {
                    // One sound evasion found: quiet ones rarely matter. But at the end
                    // of the main line, whose score the root reports, all are tried.
                    if !mv.is_noisy() && tried > 0 && !pv_node {
                        break;
                    }
                } else if !(mv.is_promo() || previous.is_noisy() && mv.to() == previous.to()) {
                    // The capture does not lift us to alpha even if it is free. (Taking
                    // back is never left out.)
                    let gain = hope + SEE_VALUE[victim(pos, mv)];
                    if gain <= alpha {
                        best = best.max(gain);
                        continue;
                    }
                    if tried >= qs_moves() && !pv_node {
                        continue;
                    }
                }
                if !in_check && !pos.see_ge(mv, -qs_loss()) {
                    continue;
                }
            }
            let mut next = *pos;
            self.play(pos, &mut next, mv, ply);
            tried += 1;
            let spent = self.check_spent;
            self.check_spent |= !in_check && !mv.is_noisy();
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
        self.sh.tt.store(pos.table_key(), best_move, best, raw_eval, 0, bound, marked, ply);
        self.no_less(pos, ply, best.max(least))
    }

    /// The table's move against all others: they are searched alone to half the
    /// depth, asked only whether one of them comes within a margin of the
    /// table's score. The answer is how far the best of them fell short (above
    /// zero: the move stands alone) and the score they reached. The node's own
    /// counters are left as they were.
    fn others(&mut self, pos: &Position, e: &TTEntry, depth: i32, ply: usize, cut_node: bool, pv_node: bool) -> (i32, i32) {
        let s = ply + SS;
        let margin = lone_margin() + lone_mark() * (self.stack[s].marked && !pv_node) as i32;
        let bar = e.score - margin * (depth / PLY) / 16;
        // At depth 0 quiescence would answer, which knows no excluded move.
        let look = ((depth - PLY) / 100 * lone_share()).max(PLY);
        let kept = (self.stack[s], self.stack[s + 1]);
        self.stack[s].excluded = e.mv;
        let score = self.search(pos, bar - 1, bar, look, ply, cut_node);
        (self.stack[s], self.stack[s + 1]) = kept;
        (bar - score, score)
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

    /// The score of `pos` from `depth`, or from quiescence where less than half a ply is left.
    /// (Said where it is called: quiescence is then not entered through the door of `search_on`,
    /// which saves many registers and makes much room.)
    #[inline(always)]
    fn search(&mut self, pos: &Position, alpha: i32, beta: i32, depth: i32, ply: usize, cut_node: bool) -> i32 {
        if depth < PLY / 2 { self.qsearch(pos, alpha, beta, ply) } else { self.search_on(pos, alpha, beta, depth, ply, cut_node) }
    }

    /// `search` with half a ply left or more.
    fn search_on(&mut self, pos: &Position, mut alpha: i32, mut beta: i32, mut depth: i32, ply: usize, cut_node: bool) -> i32 {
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

        // ----- What the table knows -----
        let excluded = self.stack[s].excluded;
        let must_move = self.stack[s].must_move;
        let partial = root && !self.barred.is_empty();
        let testing = partial || !excluded.is_none();
        let entry = if testing { None } else { self.probe(pos, ply) };
        let tt_move = if partial { self.first } else { entry.map_or(Move::NONE, |e| e.mv) };
        let previous = self.stack[s - 1];
        if !testing {
            self.stack[s].marked = pv_node || entry.is_some_and(|e| e.pv);
        }
        let marked = self.stack[s].marked;
        if let Some(e) = entry
            && !pv_node
            && e.depth >= whole(depth)
            && pos.halfmove < 90
            && e.settles(alpha, beta)
        {
            return self.no_less(pos, ply, e.score);
        }

        // ----- The estimate -----
        // `static_eval` is the corrected network, `eval` the best estimate once
        // the table's score is taken into account.
        let raw_eval;
        let mut doubt = 0;
        let static_eval = if in_check {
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
                    let raw = self.evaluate(pos, ply);
                    // Keep it at once: a node cut before its end and visited
                    // again then skips the network.
                    self.sh.tt.store(pos.table_key(), Move::NONE, NO_SCORE, raw, 0, BOUND_NONE, marked, ply);
                    raw
                }
            };
            let correction = self.correction(pos, ply);
            doubt = correction.abs();
            self.adjusted(pos, raw_eval, correction)
        };
        self.stack[s].static_eval = static_eval;
        let eval = if in_check { -INF } else { Self::estimate(static_eval, entry) };
        // Whether we stand better than before our last move.
        let improving = !in_check && {
            let two = self.stack[s - 2].static_eval;
            let before = if two != NO_SCORE { two } else { self.stack[s - 4].static_eval };
            before == NO_SCORE || static_eval > before
        };

        self.stack[s + 1].excluded = Move::NONE;
        self.stack[s].extended = if root { 0 } else { previous.extended };

        // ----- A node given up early -----
        let quick = !pv_node && !in_check && !testing && !must_move && beta > -MATE_IN_MAX;
        // The lead is so large that the depth left will hardly turn it. (The
        // price of being wrong grows with depth, so the lead asked for does too.)
        if quick && !marked && eval < MATE_IN_MAX && depth < 16 * PLY {
            let plies = depth * 16 / PLY;
            let margin = lead_ply() * plies / 16 + lead_square() * plies * plies / 4096 - lead_better() * improving as i32
                + lead_doubt() * doubt / 64;
            // (A lead that only the correction makes does not count: the network itself
            // must reach beta, or the table say so.)
            if eval - beta >= margin.max(plies / 4) && (eval > static_eval || raw_eval >= beta) {
                return beta + (eval - beta) * lead_keep() / 100;
            }
        }
        let mut threat = Threat::NONE;
        // If even passing beats beta, some move will.
        if quick
            && cut_node
            && depth >= 5 * PLY / 2
            && eval >= beta
            && static_eval >= beta + pass_near() - pass_near_ply() * depth / PLY
            && !previous.mv.is_none()
            && pos.has_non_pawn_material(pos.stm)
            && let Some(score) = self.pass(pos, beta, depth, eval, ply, &mut threat)
        {
            if self.stopped {
                return 0;
            }
            // In a squeeze the pass proves nothing: it is the one "move" that
            // spoils nothing. There a move has to beat beta too, at a share of
            // the depth. If none does, the node goes on as if passing had failed.
            if Self::squeezed(pos) {
                let real = self.by_a_move(pos, beta, (depth / 100 * nmp_look()).max(PLY), ply);
                if self.stopped {
                    return 0;
                }
                // The pass leaves no entry in the table: it could answer the
                // next look, or a later node that this check refuses.
                if real >= beta {
                    return score;
                }
            } else {
                return score;
            }
        }
        if self.stopped {
            return 0;
        }

        // No move from the table at a node expected to matter: search shallower first.
        if depth >= blind_from() * PLY && tt_move.is_none() && (pv_node || cut_node) && !testing {
            depth -= blind_less();
        }

        // ----- The table's move against the others -----
        let mut extension = 0;
        let mut tested = false;
        if let Some(e) = entry
            && !root
            && depth >= (lone_depth() + marked as i32) * PLY
            && (ply as i32) < self.root_depth * 2
            && e.depth >= whole(depth) - lone_known()
            && e.bound & BOUND_LOWER != 0
            && e.score.abs() < MATE_IN_MAX
            && pos.is_pseudo_legal(e.mv)
        {
            tested = true;
            let (short, score) = self.others(pos, &e, depth, ply, cut_node, pv_node);
            if self.stopped {
                return 0;
            }
            if short > 0 {
                // Alone: deeper, and more so the further the others fell short.
                extension = PLY;
                if self.stack[s].extended < lone_most() {
                    let far = short - lone_pv() * pv_node as i32;
                    let ramp = |at: i32| (far * PLY / (at + 1)).clamp(0, PLY);
                    extension += ramp(lone_two()) + ramp(lone_three());
                }
            } else if score >= beta && score.abs() < MATE_IN_MAX && !pv_node {
                // Even without it something beats beta.
                return beta + (score - beta) * lone_many() / 100;
            } else if e.score >= beta || cut_node {
                extension = -lone_not();
            } else if e.score <= alpha {
                extension = -lone_not_low();
            }
        }

        // ----- The law, as far as it is the same for all moves -----
        let (loud, place) = if cut_node { (loud_cut(), place_cut()) } else { (loud_all(), place_all()) };
        let known = pos.has_non_pawn_material(pos.stm) && !root;
        let mut node = node_base() + node_deep() * ln(whole(depth).max(1) as usize) / 1024 + node_cut() * cut_node as i32 + node_worse() * (!improving && !in_check) as i32
            - node_doubt() * doubt / 32
            - node_check() * in_check as i32
            + node_tt_noisy() * tt_move.is_noisy() as i32
            - node_blind() * tt_move.is_none() as i32;
        if marked {
            node -= node_mark();
        }
        match previous.look {
            Look::Only => (),
            Look::First => node += node_first(),
            Look::Second => node -= node_second(),
        }
        let price = out_base() + out_ply() * depth / PLY - out_worse() * !improving as i32 + out_doubt() * doubt / 32 + out_pv() * pv_node as i32;

        let mut room = MaybeUninit::uninit();
        let at = self.lookup(pos, ply, &mut room);
        let mut picker = Picker::new(tt_move, false);
        let mut best_score = -INF;
        let mut best_move = Move::NONE;
        let mut seen = 0usize;
        // The moves tried and the odds they had, not cleared before: most nodes try one or two.
        let mut tries = [const { MaybeUninit::<(Move, i32)>::uninit() }; TRIES];
        let mut tried = 0;
        let alpha_before = alpha;
        // What hangs, once a late quiet move asks.
        let mut hanging: Option<Hanging> = None;

        self.keys.push(pos.hash);
        while let Some(mv) = picker.next(pos, self, Some(at), &threat) {
            if mv == excluded || !pos.is_legal(mv) || partial && self.barred.contains(&mv) {
                continue;
            }
            seen += 1;
            let quiet = !mv.is_noisy();
            // What speaks for the move, by the tables and by itself; and its place.
            let mut said = if picker.said != UNSAID {
                picker.said
            } else if quiet {
                self.quiet_odds(pos, mv, at)
            } else {
                self.noisy_odds(pos, mv, at.danger.by_any)
            };
            if threat.men != 0 && quiet && !picker.heard {
                said += threat.odds(type_of(pos.piece_on(mv.from())), mv.from(), mv.to());
            }
            // What a look is worth is not only how likely the move is good but how much it
            // then wins: a check wins ten times as much as a plain quiet move, and the moves
            // that the tables like win little.
            let pt = type_of(pos.piece_on(mv.from()));
            let checks = quiet && at.danger.gives_check(pt, mv.to());
            let mut against = (ln(seen) * place - said * if quiet { loud } else { 128 }) / 128 - worth_check() * checks as i32;
            if picker.stage == ST_BAD_NOISY {
                against += odds_loss_noisy();
            } else if !quiet && previous.mv.is_noisy() && previous.mv.to() == mv.to() {
                against -= odds_retake();
            }

            // ----- Is it worth a look? -----
            if known && best_score > -MATE_IN_MAX && !(pv_node && seen <= 3) {
                let behind = if in_check || alpha >= MATE_IN_MAX {
                    0
                } else {
                    (alpha - static_eval - if quiet { 0 } else { SEE_VALUE[victim(pos, mv)] }).clamp(-400, 1600)
                };
                let behind = behind * if behind > 0 { out_behind() } else { out_ahead() } / 100;
                if quiet {
                    if against + behind > price {
                        // Those still to come have less for them.
                        picker.skip_quiets = !checks;
                        continue;
                    }
                    let mut flaw = 0;
                    if !pos.see_ge(mv, 0) {
                        flaw += odds_loss() + odds_loss_much() * !pos.see_ge(mv, -200) as i32;
                    }
                    if !in_check && hanging.get_or_insert_with(|| Hanging::new(pos, &at.danger)).leaves(pos, &at.danger, pt, mv) {
                        flaw += odds_hanging();
                    }
                    let two = self.stack[s - 2].mv;
                    if mv.from() == two.to() && mv.to() == two.from() && !two.is_none() && !two.is_noisy() {
                        flaw += odds_back();
                    }
                    said -= flaw;
                    against += flaw;
                    if against + behind > price {
                        continue;
                    }
                    self.sh.tt.prefetch(pos.table_key_after(mv));
                } else if !mv.is_promo() && against + behind > price + out_noisy() {
                    continue;
                }
            }

            let mut next = *pos;
            self.play(pos, &mut next, mv, ply);
            if tried < TRIES {
                tries[tried].write((mv, said - ln(seen)));
                tried += 1;
            }
            let nodes_before = self.nodes;
            let first = tested && mv == tt_move;
            let mut new_depth = depth - PLY;
            if first {
                new_depth += extension;
            }
            self.stack[s].extended = if root { 0 } else { previous.extended } + (first && extension > PLY) as i32;
            let mut score = 0;

            // ----- How deep is the first look? -----
            if depth >= 3 * PLY / 2 && seen > 1 + root as usize {
                if next.in_check() && !checks {
                    against -= worth_check();
                }
                if !in_check && !next.in_check() {
                    // The evaluation of the position after the move: the node there
                    // needs it anyway, so it is only asked for early.
                    let (after, kid) = self.evaluate_after(&next, ply);
                    if alpha.abs() < MATE_IN_MAX {
                        against -= (after - alpha).clamp(-300, 300) * odds_after() / 100;
                    }
                    if let Some(e) = kid {
                        if e.bound & BOUND_UPPER != 0 && -e.score > alpha {
                            against -= odds_kid_good();
                        } else if e.bound & BOUND_LOWER != 0 && -e.score <= alpha {
                            against += odds_kid_bad();
                        }
                    }
                }
                let mut spared = against * law_slope() / 1024 + node + if quiet { 0 } else { node_noisy() };
                if pv_node {
                    spared -= node_pv();
                }
                let look = (new_depth - spared).clamp(PLY.min(new_depth), new_depth + law_more());
                self.stack[s].look = if look < new_depth { Look::First } else { Look::Only };
                score = -self.search(&next, -alpha - 1, -alpha, look, ply + 1, true);
                self.stack[s].look = Look::Only;
                if score > alpha && !self.stopped {
                    // It surprised us; the second look is a real one.
                    if !root {
                        new_depth += PLY * (score > best_score + again_more() + 2 * new_depth / PLY) as i32
                            - PLY * (score < best_score + again_less()) as i32;
                    }
                    if look < new_depth {
                        self.stack[s].look = Look::Second;
                        score = -self.search(&next, -alpha - 1, -alpha, new_depth, ply + 1, !cut_node);
                        self.stack[s].look = Look::Only;
                    }
                }
            } else if !pv_node || seen > 1 {
                // The further the evaluation lies above beta, the less will show it.
                if cut_node && !in_check && !testing && depth >= 4 * PLY {
                    new_depth -= (static_eval - beta).clamp(0, 400) * first_lead() / 100;
                }
                score = -self.search(&next, -alpha - 1, -alpha, new_depth, ply + 1, !cut_node);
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
            if seen <= 4 && mv != best_move {
                self.hear(pos, &next, mv, ply, &mut threat);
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

        // Moves were left out for not beating the draw at hand, so that is all
        // the table may be told of them: another path here may have no draw.
        best_score = best_score.max(least);

        let won_by = (best_score - beta).clamp(0, 200);
        // A score far above beta from a shallow search is less certain than
        // its size suggests: pull it towards beta.
        if best_score >= beta && best_score.abs() < MATE_IN_MAX && beta.abs() < MATE_IN_MAX {
            let plies = depth / 8;
            best_score = (best_score * plies + beta * beta_weight()) / (plies + beta_weight());
        }

        // SAFETY: the first `tried` slots have been written.
        let tries = unsafe { tries[..tried].assume_init_ref() };
        self.teach(pos, at, tries, if alpha > alpha_before { best_move } else { Move::NONE }, depth, cut_node || pv_node, won_by);

        if !testing {
            let bound = if best_score >= beta {
                BOUND_LOWER
            } else if pv_node && !best_move.is_none() {
                BOUND_EXACT
            } else {
                BOUND_UPPER
            };
            self.sh.tt.store(pos.table_key(), best_move, best_score, raw_eval, whole(depth), bound, marked, ply);

            // Teach the correction tables how far off the static evaluation was.
            if !in_check
                && !best_move.is_noisy()
                && !(bound == BOUND_LOWER && best_score <= static_eval)
                && !(bound == BOUND_UPPER && best_score >= static_eval)
                && best_score.abs() < MATE_IN_MAX
            {
                self.learn_correction(pos, ply, best_score - static_eval, whole(depth));
            }
        }
        if root || testing { best_score } else { self.no_less(pos, ply, best_score) }
    }

    /// The evaluation, or the table's score where that is known to be nearer the
    /// truth. (Not a score that quiescence got by standing pat: that is the
    /// evaluation once more. One that saw only captures moves the estimate part of the way.)
    #[inline(always)]
    fn estimate(own: i32, entry: Option<TTEntry>) -> i32 {
        let Some(e) = entry else { return own };
        if e.depth == 0 && e.bound == BOUND_LOWER && e.mv.is_none() {
            return own;
        }
        let sharp = e.sharpen(own);
        if e.depth == 0 && sharp.abs() < MATE_IN_MAX { (own * (128 - eval_shallow()) + sharp * eval_shallow()) / 128 } else { sharp }
    }

    /// The score after a pass, if it still beats beta at reduced depth.
    #[inline(always)]
    fn pass(&mut self, pos: &Position, beta: i32, depth: i32, eval: i32, ply: usize, threat: &mut Threat) -> Option<i32> {
        let less = pass_base() + depth / 1024 * pass_depth() + ((eval - beta) * PLY / pass_lead()).min(pass_most());
        let mut next = *pos;
        next.make_null();
        self.sh.tt.prefetch(next.table_key());
        self.nnue.push_null(ply + 1);
        self.stack[ply + SS].mv = Move::NONE;
        self.stack[ply + SS].cont = CONT_NONE;
        self.keys.push(pos.hash);
        let floor = std::mem::replace(&mut self.null_floor, self.keys.len());
        let score = -self.search(&next, -beta, -beta + 1, depth - less, ply + 1, false);
        self.null_floor = floor;
        self.keys.pop();
        if score < beta {
            self.hear(pos, &next, Move::NONE, ply, threat);
        }
        // (A mate found by passing is none.)
        (score >= beta).then_some(if score >= MATE_IN_MAX { beta } else { score })
    }

    /// Whether the reply that refuted `mv` (or a pass), which led to `next`, takes a man that
    /// had stood there before.
    #[inline(always)]
    fn hear(&self, pos: &Position, next: &Position, mv: Move, ply: usize, threat: &mut Threat) {
        if let Some(e) = self.probe(next, ply + 1)
            && e.bound & BOUND_LOWER != 0
            && e.mv.is_capture()
            && e.mv.to() != mv.to()
            && e.mv.from() != mv.to()
            && (pos.colors[pos.stm] & !threat.men) >> e.mv.to() & 1 != 0
        {
            threat.add(pos, e.mv.from(), e.mv.to());
        }
    }

    /// Every move that was tried teaches the tables what they had not foretold:
    /// the one that beat alpha by how unlikely that was, the others by how likely
    /// it would have been.
    fn teach(&mut self, pos: &Position, at: &Lookup, tries: &[(Move, i32)], won: Move, depth: i32, hoped: bool, won_by: i32) {
        let rate = (learn_ply() * depth / PLY).min(learn_most());
        let start = if hoped { learn_cut() } else { learn_all() };
        for &(mv, said) in tries {
            let chance = chance(start + said);
            let step = rate * if mv == won { (1024 - chance) * (128 + won_by * learn_gain() / 100) / 128 } else { -chance } / 1024;
            if step.abs() < 4 {
                continue;
            }
            if mv.is_noisy() {
                learn(&mut self.hist.capt[capt_index(pos, at.danger.by_any, mv)], step);
                continue;
            }
            let pt = pos.piece_on(mv.from()) * 64 + mv.to();
            learn(&mut self.hist.main[main_index(pos.stm, at.danger.by_any, mv)], step);
            learn(&mut self.hist.pawn[at.pawns + pt], step);
            for row in at.rows {
                if row != CONT_NONE * 768 {
                    learn(&mut self.hist.cont[row + pt], step);
                }
            }
        }
    }

    /// One iteration at the root, in a window around `guess` that widens until
    /// the score is inside. `first` is the best move so far.
    fn aspire(&mut self, pos: &Position, depth: i32, guess: i32, first: Move) -> i32 {
        self.seldepth = 0;
        if !self.barred.is_empty() {
            self.first = first;
            self.stack[SS].marked = true;
            if !pos.in_check() {
                let raw = self.evaluate(pos, 0);
                self.stack[SS].static_eval = self.adjusted(pos, raw, self.correction(pos, 0));
            }
        }
        self.widen(depth, guess, first, |w, alpha, beta, depth| w.search(pos, alpha, beta, depth * PLY, 0, false))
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
        self.null_floor = 0;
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
    for entry in sh.common.iter().flat_map(|c| &c.corr) {
        entry.store(0, Relaxed);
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

    /// Every second helper asks the network made for it, in a copy of its own
    /// where the machine has several places, and searches with that one:
    /// `Worker::evaluate` compares every evaluation with a fresh one.
    #[cfg(helper)]
    #[test]
    fn every_second_helper_asks_its_own_network() {
        crate::tests::init();
        let test = || {
            let nets = [1, 2].map(|seed| &*Box::leak(nnue::random_network(seed)));
            nnue::TEST_NETWORK.set(Some(nets[0]));
            nnue::second::TEST_SECOND.set(Some(nets[1]));
            let pos = Position::startpos();
            let (sh, spread) = (Shared::new(1, 4), Shared::with(1, crate::machine::imagined(&[2, 1, 1], 20)));
            for id in 0..4 {
                assert!(std::ptr::eq(sh.network(id).unwrap(), nets[id % 2]));
            }
            for id in 0..2 {
                let copy = spread.network(id).unwrap();
                assert!(!nets.iter().any(|&net| std::ptr::eq(copy, net)));
                assert_eq!(nnue::evaluate_fresh(copy, &pos), nnue::evaluate_fresh(nets[id], &pos));
            }
            let limits = Limits { depth: Some(6), silent: true, ..Limits::default() };
            for (id, w) in workers(&sh).iter_mut().enumerate() {
                sh.tt.clear();
                sh.stop.store(false, Relaxed);
                std::thread::scope(|scope| {
                    // A helper goes on until it is told to stop.
                    scope.spawn(|| {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        sh.stop.store(true, Relaxed);
                    });
                    w.iterate(&pos, &limits);
                });
                assert!(w.nodes > 100 && std::ptr::eq(w.net.unwrap(), nets[id % 2]), "thread {id}: {} nodes", w.nodes);
            }
            nnue::second::TEST_SECOND.set(None);
            assert!(std::ptr::eq(sh.network(1).unwrap(), nets[0]));
            // Who has switched to the hand-written evaluation means all threads.
            nnue::second::TEST_SECOND.set(Some(nets[1]));
            nnue::TEST_NETWORK.set(None);
            assert!(sh.network(1).is_none());
        };
        std::thread::Builder::new().stack_size(32 << 20).spawn(test).unwrap().join().unwrap();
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
        let hist = &mut *w.hist;
        for table in [&mut hist.main[..], &mut hist.pawn[..], &mut hist.cont[..]] {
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
            w.search(&pos, raw - 1, raw, PLY, 1, true);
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
        let own = w.adjusted(&pos, raw, w.correction(&pos, 1));
        assert!(own > raw + 60, "{own} {raw}");
        let beta = raw + 5;
        let some = pos.legal_moves().as_slice()[0];
        let mut nodes = |bound: u8, score: i32| {
            w.sh.tt.clear();
            w.sh.tt.store(pos.table_key(), some, score, raw, 0, bound, false, 1);
            w.nodes = 0;
            w.search(&pos, beta - 1, beta, PLY, 1, true);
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
                let score = w.search(&next, beta - 1, beta, depth * PLY, 1, true);
                assert!(depth < 6 || score < beta, "{fen} depth {depth}: {score}");
                let left = w.probe(&next, 1);
                assert!(
                    depth < 6 || left.is_none_or(|e| e.bound != BOUND_LOWER || e.score < beta),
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
                let mut w = Worker::new(0, Shared::new(1, 1));
                w.keys.clone_from(&keys);
                w.root_depth = depth.max(1);
                // The second time the hash table may answer.
                for _ in 0..2 {
                    let score = w.search(&pos, alpha, beta, depth * PLY, 3, false);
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
                let score = w.search(&pos, -3000, 3000, depth * PLY, 3, false);
                (score, w.sh.tt.probe(pos.table_key(), 3).unwrap())
            };
            let (worth, _) = look(&[]);
            let (_, left) = look(&keys);
            assert!(left.bound != BOUND_UPPER || left.score >= worth, "{fen}: at most {}, worth {worth}", left.score);
        }
    }

    /// In a squeeze passing beats beta and no move does: the null move must
    /// not cut there. The side that has just moved holds the draw or the win
    /// by leaving the other nothing but bad moves. (All three were found in
    /// this engine's own games and endings; without a second look the cut
    /// stands at every depth. How deep the second look must be to see it hangs on
    /// the tuned constants: 5 plies in 0.3.3, 6 since 0.3.4.)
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
            for depth in 6..=12 {
                let mut w = Worker::new(0, Shared::new(1, 1));
                w.root_depth = depth;
                let mut next = before;
                w.play(&before, &mut next, mv, 0);
                w.keys.push(before.hash);
                let score = w.search(&next, -least - 1, -least, depth * PLY, 1, true);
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
            assert!(w.search(&next, -148, -147, depth * PLY, 1, true) >= -147, "depth {depth}");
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
            w.search(&pos, 89, 90, 9 * PLY, 1, true);
            assert!(w.stack.iter().all(|s| !s.must_move) && w.keys.is_empty() && w.null_floor == 0, "{limit} nodes");
        }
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

    /// What one thread learns of the evaluation's error all of them know, for that
    /// side to move alone, as much as a lone thread would know. The next one goes on
    /// from there, and a new game starts from nothing. The more threads, the more
    /// slots, all of them in use.
    #[test]
    fn threads_correct_together() {
        deep(|| {
            let white = Position::from_fen("4k3/pp3ppp/2n5/8/8/2N5/PP3PPP/4K3 w - - 0 1").unwrap();
            let black = Position::from_fen("4k3/pp3ppp/2n5/8/8/2N5/PP3PPP/4K3 b - - 0 1").unwrap();
            let teach = |w: &Worker| w.learn_correction(&white, 6, 100, 12);
            let lone = Worker::new(0, Shared::new(1, 1));
            teach(&lone);
            let once = lone.correction(&white, 6);
            teach(&lone);
            let twice = lone.correction(&white, 6);
            assert!(0 < once && once < twice);

            let mut all = workers(&Shared::new(1, 4));
            let heard = |all: &[Box<Worker>], pos: &Position| all.iter().map(|w| w.correction(pos, 6)).collect::<Vec<_>>();
            teach(&all[1]);
            assert_eq!((heard(&all, &white), heard(&all, &black)), (vec![once; 4], vec![0; 4]));
            teach(&all[2]);
            assert_eq!(heard(&all, &white), [twice; 4]);
            clear(&mut all);
            assert_eq!(heard(&all, &white), [0; 4]);

            for (threads, more) in [(2, 1), (3, 2), (4, 2), (5, 3), (16, 4), (100, 4)] {
                let common = Common::new(threads);
                assert!(common.more == more && common.corr.len() == lone.hist.corr.len() << more, "{threads} threads");
            }
            // The last slot of the last table, and none beyond it.
            let mut last = black;
            last.minor_hash = !0;
            let slots = all[0].corr_slots(&last, 6, 2);
            assert_eq!(slots[3], 4 * 2 * CORR_SIZE * 4 - 1);
            assert!(slots.iter().all(|&i| i < all[0].sh.common.as_ref().unwrap().corr.len()));
        });
    }

    /// One thread has corrections of its own.
    #[test]
    fn a_lone_thread_notices_nothing() {
        deep(|| {
            let mut w = Worker::new(0, Shared::new(4, 1));
            let limits = Limits { depth: Some(12), silent: true, ..Limits::default() };
            w.iterate(&Position::startpos(), &limits);
            assert!(w.sh.common.is_none() && w.hist.corr.iter().any(|e| e.load(Relaxed) != 0));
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
            assert_eq!(w.search(&pos, 0, 1, 3 * PLY, 1, false), worth, "counter at {counter}");
        }
    }

    /// Whoever knows a mate still finds the faster one: the mate in one, two
    /// plies from the root, in a window that begins at the mate a move later.
    #[test]
    fn a_known_mate_hides_no_faster_one() {
        crate::tests::init();
        let mut w = Worker::new(0, Shared::new(1, 1));
        let pos = Position::from_fen("7k/8/6K1/8/8/8/8/R7 w - - 0 1").unwrap();
        assert_eq!(w.search(&pos, MATE - 5, MATE, 2 * PLY, 2, false), MATE - 3);
    }

    /// The test of the hash move leaves the node as it found it.
    #[test]
    fn the_singular_test_leaves_no_trace() {
        crate::tests::init();
        let mut w = Worker::new(0, Shared::new(1, 1));
        let pos = Position::startpos();
        let mv = pos.parse_move("e2e4").unwrap();
        let entry = TTEntry { mv, score: 30, eval: 20, depth: 8, bound: BOUND_LOWER, pv: false };
        let s = 2 + SS;
        for (n, slot) in [s, s + 1].into_iter().enumerate() {
            (w.stack[slot].extended, w.stack[slot].static_eval) = (3 + n as i32, 20);
        }
        w.root_depth = 8;
        w.others(&pos, &entry, 8 * PLY, 2, true, false);
        for (n, slot) in [s, s + 1].into_iter().enumerate() {
            let left = &w.stack[slot];
            assert!(left.excluded.is_none(), "{n}");
            assert_eq!((left.extended, left.static_eval), (3 + n as i32, 20));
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
            let mut room = MaybeUninit::uninit();
            let at = w.lookup(&pos, 6, &mut room);
            let mv = pos.parse_move(if pos.stm == WHITE { "c3d5" } else { "c6d4" }).unwrap();
            let plain = w.quiet_odds(&pos, mv, at);
            w.teach(&pos, at, &[(mv, 0)], mv, 9 * PLY, true, 0);
            let of = |side: usize| w.hist.main[main_index(side, at.danger.by_any, mv)];
            assert!(of(pos.stm) > 0 && of(pos.stm ^ 1) == 0, "{fen}");
            assert!(w.quiet_odds(&pos, mv, at) > plain, "{fen}");
            w.clear();
            assert_eq!(w.quiet_odds(&pos, mv, at), plain, "{fen}");
        }
        deep(move || {
            w.iterate(&Position::startpos(), &Limits { depth: Some(8), silent: true, ..Limits::default() });
            let taught = |table: &[i16]| [table.iter().any(|&e| e > 0), table.iter().any(|&e| e < 0)];
            assert_eq!(taught(&w.hist.pawn[..]), [true, true]);
            let corrections = |w: &Worker| w.hist.corr.iter().map(|e| e.load(Relaxed)).collect::<Vec<_>>();
            assert_eq!(taught(&corrections(&w)), [true, true]);
            w.clear();
            for table in [&w.hist.main[..], &w.hist.pawn[..], &w.hist.capt[..], &w.hist.cont[..], &corrections(&w)] {
                assert_eq!(taught(table), [false, false]);
            }
        });
    }

    /// What was learned of the evaluation's error moves it the right way, for
    /// the side to move alone; and an evaluation fades towards the draw.
    #[test]
    fn corrections_go_the_right_way() {
        crate::tests::init();
        let w = Worker::new(0, Shared::new(1, 1));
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

