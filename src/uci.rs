//! Engine state and the UCI protocol loop.

use crate::eval;
use crate::nnue;
use crate::position::{Position, START_FEN};
use crate::search::{self, Instant, Limits, SearchResult, Shared, Worker};
use crate::types::*;
use std::collections::VecDeque;
use std::io::BufRead;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// What the engine is called in apps and on lists. Not "MoruMori-1", the name of
/// the project: a list read version 0.2.7 of it as "MoruMori 1.0.2.7".
pub const NAME: &str = "MoruMori";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Stack for the thread that runs the main search worker.
#[cfg(not(single))]
const SEARCH_STACK: usize = 32 << 20;
/// Hash table size in MB until the GUI sets one: what the CCRL testers
/// asked engines to default to. A phone, a watch or a page has less to give.
pub const DEFAULT_HASH: usize = if cfg!(any(single, feature = "library")) { 16 } else { 256 };
/// Whether `ponderhit` and `stop` reach a running search.
const HEARS: bool = cfg!(any(not(single), feature = "hosted"));
/// The most search threads the option `Threads` takes.
const MOST_THREADS: usize = if cfg!(single) { 1 } else { 1024 };
/// Milliseconds kept back from the clock for the GUI and the operating
/// system until the GUI sets `Move Overhead`. 10 lost 71 of 500 games on
/// time at 1+0.01 on overloaded cores, 60 none; one Windows timer tick is
/// about 16.
const DEFAULT_OVERHEAD: u64 = 30;

/// The most legal moves a position can have.
const MOST_LINES: usize = 218;

pub struct Engine {
    pub pos: Position,
    /// Hashes of the game positions before `pos`, for repetition detection.
    pub history: Vec<u64>,
    pub shared: Arc<Shared>,
    workers: Arc<Mutex<Vec<Box<Worker>>>>,
    pub hash_mb: usize,
    pub threads: usize,
    /// `hash_mb` and `threads` are asked for but not made yet.
    asked: bool,
    pub overhead: u64,
    /// Node clock rate in nodes per millisecond (UCI `NodeTime`, 0 = off).
    pub node_time: u64,
    /// The node clock's time left in this game, in milliseconds; i64::MIN
    /// until the first `go` of a game sets it from the GUI's clock.
    clock: Arc<AtomicI64>,
    /// Where the last `go` stood in the game. A fresh FEN can omit all the moves.
    clock_plies: usize,
    /// The node clock's time for one `movestogo` period, and the moves that
    /// were left in it at the last `go`: more now means a new period.
    clock_period: u64,
    clock_to_go: u64,
    gui: GuiCost,
    /// The search; it ends with its move and the milliseconds from `go` to
    /// `bestmove`.
    running: Option<JoinHandle<(Move, u64)>>,
    /// Lines to report (UCI `MultiPV`).
    multi_pv: usize,
    /// Show the chances to win, draw and lose (UCI `UCI_ShowWDL`).
    show_wdl: bool,
    /// Play Chess960 (UCI `UCI_Chess960`): KQkq in a FEN mean the outermost
    /// rooks, and castling is written as the king taking its rook.
    chess960: bool,
    /// The network of their own that every second helper thread asks.
    #[cfg(helper)]
    helpers: nnue::second::Helpers,
}

/// Why the helpers' own network was not taken, and what happens instead.
#[cfg(helper)]
fn refused(why: &str) {
    println!("info string HelperFile refused, all threads ask one network: {why}");
}

impl Engine {
    pub fn new(hash_mb: usize, threads: usize) -> Engine {
        #[cfg(helper)]
        let helpers = {
            let mut helpers = nnue::second::Helpers::default();
            // SAFETY: there was none before.
            unsafe { helpers.fit(threads).unwrap_or_else(|e| refused(&e)) };
            helpers
        };
        let shared = Shared::new(hash_mb, threads);
        let workers = search::workers(&shared);
        Engine {
            pos: Position::startpos(),
            history: Vec::new(),
            shared,
            workers: Arc::new(Mutex::new(workers)),
            hash_mb,
            threads,
            asked: false,
            overhead: DEFAULT_OVERHEAD,
            node_time: 0,
            clock: Arc::new(AtomicI64::new(i64::MIN)),
            clock_plies: 0,
            clock_period: 0,
            clock_to_go: 0,
            gui: GuiCost::default(),
            running: None,
            multi_pv: 1,
            show_wdl: false,
            chess960: false,
            #[cfg(helper)]
            helpers,
        }
    }

    /// The opponent played the move that `go ponder` expected.
    fn ponderhit(&mut self) {
        self.shared.hit.lock().unwrap().get_or_insert_with(Instant::now);
    }

    /// Stop any running search and wait for it to report.
    pub fn halt(&mut self) {
        if let Some(handle) = self.running.take() {
            self.shared.stop.store(true, Relaxed);
            self.gui.answered(handle.join().ok());
        }
    }

    /// Wait for a running search to finish by itself.
    pub fn wait(&mut self) {
        if let Some(handle) = self.running.take() {
            self.gui.answered(handle.join().ok());
        }
    }

    /// Another table or number of threads, made when it is next needed: an app
    /// that asks for 16 MB never has to find room for the default first.
    fn ask(&mut self, hash_mb: usize, threads: usize) {
        self.halt();
        self.hash_mb = hash_mb;
        self.threads = threads;
        self.asked = true;
    }

    fn settle(&mut self) {
        if self.asked {
            self.resize(self.hash_mb, self.threads);
        }
    }

    pub fn resize(&mut self, hash_mb: usize, threads: usize) {
        self.halt();
        self.asked = false;
        self.hash_mb = hash_mb;
        self.threads = threads;
        let mut workers = self.workers.lock().unwrap();
        // The old table goes before the new one is asked for: with a large
        // hash there may be no room for both, and `Threads` after `Hash`
        // would leave the engine with the small table of `TT::new`.
        workers.clear();
        self.shared = Shared::new(1, 1);
        #[cfg(helper)]
        let had = self.helpers.held();
        // SAFETY: those that held the one before, the workers and the copies of
        // `Shared`, are gone.
        #[cfg(helper)]
        let fitted = unsafe { self.helpers.fit(threads) };
        self.shared = Shared::new(hash_mb, threads);
        *workers = search::workers(&self.shared);
        let places = self.shared.crew.places();
        if places > 0 {
            println!("info string {threads} threads on {places} NUMA nodes or processor groups");
        }
        #[cfg(helper)]
        match fitted {
            Err(e) => refused(&e),
            Ok(()) if self.helpers.held() => println!("info string every second helper thread asks a second network"),
            // Or the line above would still be the last word on it.
            Ok(()) if had => println!("info string the second network is no longer in use"),
            Ok(()) => {}
        }
        #[cfg(windows)]
        match crate::pages::held() >> 20 {
            0 => {}
            megabytes => println!("info string {megabytes} MB in large pages"),
        }
    }

    pub fn new_game(&mut self) {
        self.halt();
        self.clock.store(i64::MIN, Relaxed);
        self.clock_plies = 0;
        self.gui = GuiCost::default();
        self.forget();
    }

    /// Empty the hash table and all that the threads have learned.
    fn forget(&mut self) {
        self.halt();
        if self.asked {
            return self.settle();
        }
        self.shared.tt.clear();
        search::clear(&mut self.workers.lock().unwrap());
    }

    /// The option `EvalFile`: another network, in place of the one before.
    fn load_network(&mut self, name: &str) {
        self.new_game();
        let old = nnue::network();
        match name {
            "<built-in>" | "" => nnue::init(),
            "<none>" => nnue::unload(),
            path => {
                if let Err(e) = nnue::load_file(path) {
                    println!("info string {e}");
                }
            }
        }
        let now = nnue::network().map(std::ptr::from_ref);
        if let Some(old) = old && now != Some(std::ptr::from_ref(old)) {
            for w in self.workers.lock().unwrap().iter_mut() {
                w.forget_network();
            }
            self.shared.forget_networks();
            // SAFETY: `new_game` has ended the search, only this thread asks
            // for the network between searches, and the workers forgot it.
            unsafe { nnue::free(old) };
        }
        // The built-in second network is the partner of the built-in first alone.
        #[cfg(helper)]
        self.fit_helpers();
    }

    /// The option `HelperFile`: a network of their own for every second helper thread.
    #[cfg(helper)]
    fn load_helper(&mut self, name: &str) {
        self.helpers.name(name).unwrap_or_else(|e| refused(&e));
        self.fit_helpers();
    }

    /// The helpers' network is to be another, or none: the crew is made anew when it
    /// is next needed, and that with it.
    #[cfg(helper)]
    fn fit_helpers(&mut self) {
        if !self.helpers.fits(self.threads) {
            self.ask(self.hash_mb, self.threads);
        }
    }

    pub fn set_position(&mut self, fen: &str, moves: &[&str]) -> Result<(), String> {
        self.halt();
        let mut pos = Position::read_fen(fen, self.chess960)?;
        let mut history = Vec::with_capacity(moves.len() + 64);
        for m in moves {
            let mv = pos.parse_move(m).ok_or_else(|| format!("illegal move '{m}'"))?;
            history.push(pos.hash);
            pos.make(mv);
        }
        self.pos = pos;
        self.history = history;
        Ok(())
    }

    /// Play a move on the board (used by the terminal and data modes).
    pub fn push_move(&mut self, mv: Move) {
        self.history.push(self.pos.hash);
        self.pos.make(mv);
    }

    /// Search and print `bestmove`.
    #[cfg(single)]
    pub fn go_async(&mut self, mut limits: Limits) {
        *self.shared.hit.lock().unwrap() = None;
        limits.multi_pv = self.multi_pv;
        limits.show_wdl = self.show_wdl;
        limits.chess960 = self.chess960;
        let clock = self.node_clock(&mut limits);
        if clock.is_none() {
            self.gui.go(&self.pos, &mut limits);
        }
        let start = limits.start.unwrap_or_else(Instant::now);
        let result = self.go_sync(limits);
        if let Some((clock, inc, rate)) = clock {
            clock.fetch_add(inc as i64 - (result.nodes / rate) as i64, Relaxed);
        }
        print_best(&self.pos, &result, self.chess960);
        self.gui.answered(Some((result.best, start.elapsed().as_millis() as u64)));
    }

    /// Search in the background and print `bestmove` when done.
    #[cfg(not(single))]
    pub fn go_async(&mut self, mut limits: Limits) {
        self.halt();
        self.shared.stop.store(false, Relaxed);
        *self.shared.hit.lock().unwrap() = None;
        limits.multi_pv = self.multi_pv;
        limits.show_wdl = self.show_wdl;
        limits.chess960 = self.chess960;
        let clock = self.node_clock(&mut limits);
        if clock.is_none() {
            self.gui.go(&self.pos, &mut limits);
        }
        let start = limits.start.unwrap_or_else(Instant::now);
        let (pos, history, workers) = (self.pos, self.history.clone(), self.workers.clone());
        let handle = std::thread::Builder::new()
            .stack_size(SEARCH_STACK)
            .spawn(move || {
                let mut workers = workers.lock().unwrap();
                workers[0].keys = history;
                let mut answer = (Move::NONE, 0);
                // This thread ends only when all helpers have, and whatever
                // could disturb them waits for it (`halt`).
                search::go(&mut workers, &pos, &limits, |result| {
                    // Charge the search to the node clock before the GUI can
                    // send the next `go`.
                    if let Some((clock, inc, rate)) = clock {
                        clock.fetch_add(inc as i64 - (result.nodes / rate) as i64, Relaxed);
                    }
                    print_best(&pos, result, limits.chess960);
                    answer = (result.best, start.elapsed().as_millis() as u64);
                });
                answer
            })
            .expect("failed to start the search thread");
        self.running = Some(handle);
    }

    /// Under a node clock (`NodeTime`) the search measures time as nodes /
    /// rate, and the engine keeps the game's clock itself, starting from the
    /// GUI's time at the first `go` and adding the increment after each
    /// move, so a match is immune to machine load; the GUI's clock is only a
    /// safety net (give it room, e.g. fastchess `timemargin`). A clock such
    /// as 40 moves in 10 seconds is refilled when the GUI's `movestogo` goes
    /// up again. A node clock that has run out is not reported: the debt is
    /// carried over, so look at the time left in the games as well. Returns
    /// the clock, increment and rate for charging the search afterwards.
    fn node_clock(&mut self, limits: &mut Limits) -> Option<(Arc<AtomicI64>, u64, u64)> {
        // Pondering is not for the node clock: that one knows no opponent's time.
        if self.node_time == 0 || limits.ponder {
            return None;
        }
        limits.node_time = self.node_time;
        limits.overhead = 0;
        let stm = self.pos.stm;
        let gui_time = limits.time[stm]?;
        let plies = 2 * self.pos.fullmove as usize + stm;
        let to_go = limits.movestogo.unwrap_or(0);
        if plies <= self.clock_plies {
            self.clock.store(i64::MIN, Relaxed);
        }
        let left = match self.clock.load(Relaxed) {
            i64::MIN => {
                self.clock_period = gui_time;
                gui_time as i64
            }
            left if to_go > self.clock_to_go => left + self.clock_period as i64,
            left => left,
        };
        self.clock_plies = plies;
        self.clock_to_go = to_go;
        self.clock.store(left, Relaxed);
        limits.time[stm] = Some(left.max(1) as u64);
        Some((self.clock.clone(), limits.inc[stm], self.node_time))
    }

    /// Search and return the result.
    #[cfg(single)]
    pub fn go_sync(&mut self, limits: Limits) -> SearchResult {
        self.shared.stop.store(false, Relaxed);
        let mut workers = self.workers.lock().unwrap();
        workers[0].keys.clone_from(&self.history);
        search::go(&mut workers, &self.pos, &limits, |_| ())
    }

    /// Search and return the result.
    #[cfg(not(single))]
    pub fn go_sync(&mut self, limits: Limits) -> SearchResult {
        self.halt();
        self.shared.stop.store(false, Relaxed);
        let (pos, history, workers) = (self.pos, self.history.clone(), self.workers.clone());
        std::thread::Builder::new()
            .stack_size(SEARCH_STACK)
            .spawn(move || {
                let mut workers = workers.lock().unwrap();
                workers[0].keys = history;
                search::go(&mut workers, &pos, &limits, |_| ())
            })
            .expect("failed to start the search thread")
            .join()
            .expect("search thread panicked")
    }
}

fn print_best(pos: &Position, result: &SearchResult, chess960: bool) {
    let best = pos.uci(result.best, chess960);
    if result.ponder.is_none() {
        println!("bestmove {best}");
    } else {
        let mut next = *pos;
        next.make(result.best);
        println!("bestmove {best} ponder {}", next.uci(result.ponder, chess960));
    }
}

/// Processors the engine may use.
pub fn cores() -> usize {
    if cfg!(single) { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()) }
}

/// Moves the cost of the GUI is averaged over.
const COST_MOVES: usize = 20;

/// What the GUI itself costs us on the clock, measured from one `go` to the
/// next of the same side: the clock told before, plus the increment, minus
/// the clock told now, minus our own time from `go` to `bestmove`. Phones
/// and network boards take 50 to 300 ms a move, and few users know the
/// number for `Move Overhead`.
///
/// Pondering searches use the estimate and add nothing to it: apps differ in
/// what clock they tell with `go ponder`. The `go` after a wrong guess is
/// compared with the move before.
#[derive(Default)]
struct GuiCost {
    /// Milliseconds lost on each of the last `COST_MOVES` moves.
    costs: VecDeque<i64>,
    /// The most lost on one move of this game.
    worst: i64,
    /// The largest step up to a second that all clocks told so far are
    /// multiples of: 1000 from a GUI that rounds to seconds.
    step: i64,
    /// The last `go` of each side, and the side whose answer is awaited.
    last: [Option<LastGo>; 2],
    asked: Option<usize>,
}

struct LastGo {
    pos: Position,
    time: i64,
    inc: i64,
    to_go: Option<u64>,
    /// The highest clock since the game began.
    most: i64,
    answer: Option<(Move, u64)>,
}

impl GuiCost {
    /// A `go` for `pos`: learn from its clock and set `gui_cost` and
    /// `reserve` in `limits`. Both stay 0 while the GUI is fast.
    #[cold]
    fn go(&mut self, pos: &Position, limits: &mut Limits) {
        let stm = pos.stm;
        self.asked = None;
        if limits.ponder {
            let most = self.last[stm].as_ref().map_or(0, |last| last.most);
            (limits.gui_cost, limits.reserve) = self.estimate(most);
            return;
        }
        let time = match limits.time[stm] {
            Some(t) if limits.movetime.is_none() && !limits.infinite && !limits.borrowed => t as i64,
            _ => {
                self.last = [None, None];
                return;
            }
        };
        self.step = gcd(self.step, time).min(1000);
        let last = self.last[stm].take().filter(|last| last.leads_to(pos));
        let most = last.as_ref().map_or(time, |last| last.most.max(time));
        if let Some(cost) = last.and_then(|last| last.cost(time, limits.movestogo, self.step)) {
            // Someone who sets the clock back by hand, or an app that was
            // put to sleep, says little about the other moves.
            let cost = cost.min((most / 10).max(5000));
            self.worst = self.worst.max(cost - self.rounding());
            if self.costs.len() == COST_MOVES {
                self.costs.pop_front();
            }
            self.costs.push_back(cost);
        }
        (limits.gui_cost, limits.reserve) = self.estimate(most);
        self.asked = Some(stm);
        self.last[stm] =
            Some(LastGo { pos: *pos, time, inc: limits.inc[stm] as i64, to_go: limits.movestogo, most, answer: None });
    }

    /// The search asked for last has sent `answer`: its move and the
    /// milliseconds since our clock began to run.
    #[cold]
    fn answered(&mut self, answer: Option<(Move, u64)>) {
        if let Some(last) = self.asked.take().and_then(|stm| self.last[stm].as_mut()) {
            last.answer = answer;
        }
    }

    /// How far a sum of costs may be off: rounding does not add up, as the
    /// clocks in between cancel out.
    fn rounding(&self) -> i64 {
        self.step.max(1) - 1
    }

    /// The cost of a move to plan with and the reserve against a bad moment,
    /// for a game whose clock stood at `most`.
    #[cold]
    fn estimate(&self, most: i64) -> (u64, u64) {
        let n = self.costs.len() as i64;
        if n == 0 {
            return (0, 0);
        }
        // The worst of these moves counts as one in `COST_MOVES`, however few
        // there are yet: one slow move early on is no slow GUI.
        let peak = (self.costs.iter().max().unwrap() - self.rounding()).max(0);
        let rest = self.costs.iter().sum::<i64>() - self.rounding() - peak;
        let cost = (rest / (n - 1).max(1)).max(0) + peak / COST_MOVES as i64;
        // Clocks in tenths or whole seconds may show more than there is.
        let coarse = if n >= 4 && self.step >= 100 { self.step } else { 0 };
        if cost <= 10 && self.worst <= 100 && coarse == 0 {
            return (0, 0);
        }
        // Once more the worst move so far, and a second on top.
        let reserve = (self.worst.max(0) + (20 * cost).min(1000)).max(coarse).min(most / 5);
        (cost as u64, reserve as u64)
    }
}

impl LastGo {
    /// Whether `pos` is this position after our move and one reply.
    #[cold]
    fn leads_to(&self, pos: &Position) -> bool {
        let Some((mv, _)) = self.answer.filter(|a| a.0 != Move::NONE) else { return false };
        let mut next = self.pos;
        next.make(mv);
        next.legal_moves().as_slice().iter().any(|&reply| {
            let mut then = next;
            then.make(reply);
            then.hash == pos.hash
        })
    }

    /// What the move cost beyond our own time, if the clock now told says so:
    /// not if it was refilled at a time control or set up by hand.
    fn cost(&self, time: i64, to_go: Option<u64>, step: i64) -> Option<i64> {
        let refilled = self.to_go.is_some_and(|before| to_go.is_none_or(|now| now > before));
        let cost = self.time + self.inc - time - self.answer?.1 as i64;
        (!refilled && cost >= -step.max(100)).then_some(cost)
    }
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Told only the opponent's clock, take ours to be the same, the increment with it.
/// It is his time that runs there, so it says nothing of what the GUI costs us.
fn share_clock(limits: &mut Limits, stm: usize) {
    if limits.time[stm].is_none() && limits.time[stm ^ 1].is_some() {
        limits.time[stm] = limits.time[stm ^ 1];
        limits.borrowed = true;
        if limits.inc[stm] == 0 {
            limits.inc[stm] = limits.inc[stm ^ 1];
        }
    }
}

fn parse_go(tokens: &[&str], overhead: u64) -> Limits {
    // The time runs from here, also while helpers of the last search finish.
    let mut limits = Limits { overhead, start: Some(Instant::now()), ..Limits::default() };
    let mut i = 0;
    while i < tokens.len() {
        // A fraction, or a number beyond 64 bits, is still a clock (`as` stops at
        // the ends): without one the search would only end at `stop`.
        let number = |s: &&str| s.parse::<i64>().ok().or_else(|| s.parse::<f64>().ok().map(|v| v as i64));
        let value = tokens.get(i + 1).and_then(number);
        // Clocks can be reported as negative; treat that as nothing left.
        let ms = value.map(|v| v.max(0) as u64);
        // Some apps say "no clock" with the largest number there is: 2^40 ms
        // are 34 years, and leave the time management room to multiply.
        let clock = ms.map(|v| v.min(1 << 40));
        let mut used_value = true;
        match tokens[i] {
            "wtime" => limits.time[WHITE] = clock,
            "btime" => limits.time[BLACK] = clock,
            "winc" => limits.inc[WHITE] = clock.unwrap_or(0),
            "binc" => limits.inc[BLACK] = clock.unwrap_or(0),
            "movestogo" => limits.movestogo = ms.filter(|&n| n > 0),
            "movetime" => limits.movetime = clock,
            "depth" => limits.depth = value.map(|v| v.clamp(1, MAX_PLY as i64) as i32),
            "mate" => limits.mate = value.map(|v| v.clamp(1, MAX_PLY as i64 / 2) as i32),
            "nodes" => limits.nodes = ms.filter(|&n| n > 0),
            "infinite" => {
                limits.infinite = true;
                used_value = false;
            }
            "ponder" => {
                limits.ponder = true;
                used_value = false;
            }
            _ => used_value = false,
        }
        i += 1 + used_value as usize;
    }
    limits
}

/// The legal moves that `go ... searchmoves <move> <move> ...` names. Other
/// words may follow them; none of those looks like a move.
fn searchmoves(tokens: &[&str], pos: &Position) -> Vec<Move> {
    let Some(at) = tokens.iter().position(|&t| t == "searchmoves") else { return Vec::new() };
    let moves: Vec<Move> = tokens[at + 1..].iter().filter_map(|t| pos.parse_move(t)).collect();
    if moves.is_empty() {
        println!("info string searchmoves names no legal move: searching all");
    }
    moves
}

fn perft_divide(pos: &Position, depth: u32, chess960: bool) {
    let start = Instant::now();
    let mut total = 0;
    for &m in pos.legal_moves().as_slice() {
        let mut next = *pos;
        next.make(m);
        let n = if depth <= 1 { 1 } else { next.perft(depth - 1) };
        println!("{}: {n}", pos.uci(m, chess960));
        total += n;
    }
    let secs = start.elapsed().as_secs_f64().max(1e-9);
    println!("\nNodes searched: {total} ({:.0} nps)", total as f64 / secs);
}

/// An app that crashes or is closed takes our output with it. `println!` then
/// panics, and the system would report a crash of the engine: end quietly
/// instead, for there is nobody left to play for.
fn end_with_the_app() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let said = info.payload().downcast_ref::<String>();
        if said.is_some_and(|s| s.starts_with("failed printing to stdout")) {
            std::process::exit(0);
        }
        usual(info);
    }));
}

pub fn run() {
    end_with_the_app();
    serve(&mut start(), std::io::stdin().lock().split(b'\n'));
}

/// An engine as an app finds it, before any option.
pub fn start() -> Engine {
    let mut engine = Engine::new(1, 1);
    engine.ask(DEFAULT_HASH, 1);
    engine
}

/// Answers the UCI commands in `lines` until they end or one says `quit`.
pub fn serve(engine: &mut Engine, lines: impl Iterator<Item = std::io::Result<Vec<u8>>>) {
    for line in lines {
        let Ok(line) = line else { break };
        // A path in another encoding than UTF-8 is no reason to quit.
        let line = String::from_utf8_lossy(&line);
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(&cmd) = tokens.first() else { continue };
        match cmd {
            "uci" => {
                println!("id name {NAME} {VERSION}");
                println!("id author Damián and Alexander (Slovakia)");
                println!("option name Hash type spin default {DEFAULT_HASH} min 1 max 1048576");
                println!("option name Threads type spin default 1 min 1 max {MOST_THREADS}");
                println!("option name Move Overhead type spin default {DEFAULT_OVERHEAD} min 0 max 5000");
                println!("option name Clear Hash type button");
                println!("option name MultiPV type spin default 1 min 1 max {MOST_LINES}");
                if HEARS {
                    println!("option name Ponder type check default false");
                }
                println!("option name UCI_ShowWDL type check default false");
                println!("option name UCI_Chess960 type check default false");
                println!("option name EvalFile type string default <built-in>");
                #[cfg(helper)]
                println!("option name HelperFile type string default {}", nnue::second::DEFAULT);
                println!("option name NodeTime type spin default 0 min 0 max 100000");
                #[cfg(feature = "tune")]
                crate::params::print_uci_options();
                println!("uciok");
            }
            "isready" => {
                engine.settle();
                println!("readyok");
            }
            "ucinewgame" => engine.new_game(),
            "setoption" => {
                // The one option without a value; some apps send one all the same.
                let words = tokens[1..].join(" ").to_ascii_lowercase();
                if words == "name clear hash" || words.starts_with("name clear hash value") {
                    engine.forget();
                    continue;
                }
                let name_at = tokens.iter().position(|&t| t == "name");
                let value_at = tokens.iter().position(|&t| t == "value");
                let (Some(n), Some(v)) = (name_at, value_at) else { continue };
                if v < n {
                    continue;
                }
                let name = tokens[n + 1..v].join(" ").to_ascii_lowercase();
                let value = tokens[v + 1..].join(" ");
                // It says that `go ponder` may come, which needs no preparation.
                if name == "ponder" {
                    continue;
                }
                if name == "uci_showwdl" {
                    engine.show_wdl = value.eq_ignore_ascii_case("true");
                    continue;
                }
                // Counts from the next `position` on: the present board stays as it was read.
                if name == "uci_chess960" {
                    engine.halt();
                    engine.chess960 = value.eq_ignore_ascii_case("true");
                    continue;
                }
                if name == "evalfile" {
                    engine.load_network(&value);
                    continue;
                }
                #[cfg(helper)]
                if name == "helperfile" {
                    engine.load_helper(&value);
                    continue;
                }
                #[cfg(feature = "tune")]
                if let Ok(v) = value.parse::<i32>() {
                    if crate::params::set(&name, v) {
                        search::init_tables();
                        continue;
                    }
                }
                match (name.as_str(), value.parse::<usize>()) {
                    ("hash", Ok(mb)) => engine.ask(mb.clamp(1, 1_048_576), engine.threads),
                    ("threads", Ok(t)) => engine.ask(engine.hash_mb, t.clamp(1, MOST_THREADS)),
                    ("move overhead", Ok(ms)) => engine.overhead = ms.min(5000) as u64,
                    // For the next search: the one that runs goes on.
                    ("multipv", Ok(n)) => engine.multi_pv = n.clamp(1, MOST_LINES),
                    ("nodetime", Ok(rate)) => {
                        engine.halt();
                        engine.node_time = rate.min(100_000) as u64;
                        engine.clock.store(i64::MIN, Relaxed);
                    }
                    _ => println!("info string unknown option or bad value: {name}"),
                }
            }
            "position" => {
                let moves_at = tokens.iter().position(|&t| t == "moves").unwrap_or(tokens.len());
                let fen = match tokens.get(1) {
                    Some(&"startpos") => START_FEN.to_string(),
                    Some(&"fen") => tokens[2..moves_at].join(" "),
                    _ => continue,
                };
                let moves = if moves_at < tokens.len() { &tokens[moves_at + 1..] } else { &[][..] };
                if let Err(e) = engine.set_position(&fen, moves) {
                    println!("info string {e}");
                }
            }
            "go" => {
                if tokens.get(1) == Some(&"perft") {
                    engine.halt();
                    let depth = tokens.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
                    perft_divide(&engine.pos, depth, engine.chess960);
                } else {
                    let mut limits = parse_go(&tokens[1..], engine.overhead);
                    limits.searchmoves = searchmoves(&tokens[1..], &engine.pos);
                    share_clock(&mut limits, engine.pos.stm);
                    engine.settle();
                    engine.go_async(limits);
                }
            }
            "ponderhit" => engine.ponderhit(),
            "stop" => engine.halt(),
            "quit" => break,
            // Conveniences beyond the protocol.
            "d" => {
                engine.halt();
                print!("{}", engine.pos.pretty());
                println!("fen {}\nkey {:016x}", engine.pos.fen(), engine.pos.hash);
                if engine.pos.apart != 0 {
                    println!("x-fen {}", engine.pos.x_fen());
                }
            }
            "eval" => {
                engine.halt();
                if engine.pos.in_check() {
                    println!("in check: no static evaluation");
                } else {
                    println!("hand-written evaluation: {} cp (side to move)", eval::evaluate(&engine.pos));
                    match nnue::network() {
                        Some(net) => println!(
                            "network evaluation: {} cp (side to move)",
                            nnue::evaluate_fresh(net, &engine.pos)
                        ),
                        None => println!("network evaluation: no network loaded"),
                    }
                }
            }
            "bench" => {
                engine.halt();
                crate::bench::run(tokens.get(1).and_then(|s| s.parse().ok()));
            }
            "wait" => engine.wait(),
            _ => println!("info string unknown command: {cmd}"),
        }
    }
    engine.halt();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game against the clock with our own time limits: 100 moves of the
    /// knights, some thought over long and some not, of which the GUI takes
    /// `takes(move)` milliseconds. It tells the clock as `told` shows it.
    /// Returns the limits of every move and the lowest clock.
    fn play(tc: (i64, i64, u64), takes: impl Fn(i64) -> i64, told: fn(i64) -> i64) -> (Vec<Limits>, i64) {
        crate::attacks::init();
        let (base, inc, period) = tc;
        let (mut gui, mut pos) = (GuiCost::default(), Position::startpos());
        let (mut clock, mut low, mut all) = (base, base, Vec::new());
        for n in 0..100 {
            let mut limits = Limits { overhead: DEFAULT_OVERHEAD, inc: [inc as u64; 2], ..Limits::default() };
            limits.time[WHITE] = Some(told(clock) as u64);
            limits.movestogo = (period > 0).then(|| period - n as u64 % period);
            gui.go(&pos, &mut limits);
            let (soft, hard) = limits.budget(WHITE, 32).unwrap();
            let used = (soft as i64 * (40 + n * 67 % 160) / 100).min(hard as i64);
            let (ours, reply) = [("g1f3", "g8f6"), ("f3g1", "f6g8")][n as usize % 2];
            let ours = pos.parse_move(ours).unwrap();
            gui.answered(Some((ours, used as u64)));
            pos.make(ours);
            pos.make(pos.parse_move(reply).unwrap());
            clock -= used + takes(n);
            low = low.min(clock);
            clock += inc;
            if limits.movestogo == Some(1) {
                clock += base;
            }
            all.push(limits);
        }
        (all, low)
    }

    const CLOCKS: [(i64, i64, u64); 5] =
        [(60_000, 1000, 0), (30_000, 500, 0), (10_000, 100, 0), (180_000, 0, 0), (60_000, 0, 40)];

    /// The largest numbers an app can send, and nonsense, still give a limit.
    #[test]
    fn a_clock_without_end_does_not_overflow() {
        for time in ["9223372036854775807", "4611686018427387904", "0", "-1"] {
            for more in ["", " movestogo 40", " movestogo 1", " winc 9223372036854775807"] {
                let line = format!("wtime {time} btime {time}{more}");
                let limits = parse_go(&line.split(' ').collect::<Vec<_>>(), DEFAULT_OVERHEAD);
                let (soft, hard) = limits.budget(WHITE, 32).unwrap();
                assert!(hard >= 1 && soft <= 1 << 41, "{line}: {soft} {hard}");
            }
        }
    }

    #[test]
    fn a_fast_gui_changes_nothing() {
        for tc in CLOCKS {
            let (all, _) = play(tc, |n| n * 7 % 6, |t| t);
            assert!(all.iter().all(|l| (l.gui_cost, l.reserve) == (0, 0)), "{tc:?}");
        }
    }

    #[test]
    fn a_slow_gui_is_measured_and_survived() {
        for tc in CLOCKS {
            for lag in [50, 100, 300, 600] {
                if tc.0 + 100 * (tc.1 - lag) < 20_000 && tc.2 == 0 && lag >= tc.1 {
                    continue; // No clock for a hundred moves of that.
                }
                let (all, low) = play(tc, |n| lag / 2 + n * 37 % 11 * lag / 10, |t| t);
                assert!(low > 0, "{tc:?} {lag}: {low}");
                for l in &all[10..] {
                    assert!((lag * 3 / 4..=lag * 5 / 4).contains(&(l.gui_cost as i64)), "{tc:?} {lag}: {}", l.gui_cost);
                }
            }
        }
    }

    /// One slow second early in the game is no slow GUI, but may come again.
    #[test]
    fn one_slow_move_is_kept_in_reserve() {
        let (all, _) = play((60_000, 1000, 0), |n| if n == 1 { 1000 } else { 0 }, |t| t);
        assert!(all[2..].iter().all(|l| l.gui_cost <= 50 && l.reserve >= 1000));
        assert_eq!(all[40].gui_cost, 0);
    }

    /// The difference of two rounded clocks jumps by a second.
    #[test]
    fn whole_seconds_are_no_cost() {
        for told in [|t| t / 1000 * 1000, |t| (t + 999) / 1000 * 1000] {
            let (all, low) = play((60_000, 1000, 0), |_| 0, told);
            assert!(low > 0 && all.iter().all(|l| l.gui_cost == 0));
            let (all, low) = play((60_000, 1000, 0), |_| 300, told);
            assert!(low > 0 && all[20..].iter().all(|l| (150..=350).contains(&l.gui_cost)));
        }
    }

    /// With pondering the thinking on the opponent's time is no cost, and a
    /// wrong guess leaves the last move of the game to compare with.
    #[test]
    fn pondering_is_not_measured() {
        crate::attacks::init();
        let mut pos = Position::startpos();
        let mut gui = GuiCost::default();
        for (n, (ours, reply)) in [("g1f3", "g8f6"), ("f3g1", "f6g8")].iter().cycle().take(20).enumerate() {
            let ours = pos.parse_move(ours).unwrap();
            let time = 59_999 - 301 * n as u64;
            let mut limits = Limits { time: [Some(time); 2], ..Limits::default() };
            gui.go(&pos, &mut limits);
            assert!((n == 0) == (limits.gui_cost == 0) && limits.gui_cost < 220, "{}", limits.gui_cost);
            gui.answered(Some((ours, 101)));
            pos.make(ours);
            // The guess, without the time that was to come: never played.
            let mut guess = pos;
            guess.make(pos.parse_move("a7a6").unwrap());
            let mut limits = Limits { time: [Some(time - 5000); 2], ponder: true, ..Limits::default() };
            gui.go(&guess, &mut limits);
            assert_eq!(limits.gui_cost > 0, n > 0);
            gui.answered(Some((guess.parse_move("b1c3").unwrap(), 9000)));
            pos.make(pos.parse_move(reply).unwrap());
        }
    }

    /// A clock that jumps for another reason than the last move says nothing.
    #[test]
    fn only_the_same_game_is_measured() {
        crate::attacks::init();
        let after = |moves: &[&str]| {
            let mut pos = Position::startpos();
            moves.iter().for_each(|m| pos.make(pos.parse_move(m).unwrap()));
            pos
        };
        let (start, next) = (after(&[]), after(&["g1f3", "g8f6"]));
        let ours = start.parse_move("g1f3").unwrap();
        // The clock and `movestogo` told first, those told then, and where.
        for (name, before, now, pos) in [
            ("taken back", (60_000, None), (30_000, None), start),
            ("another move", (60_000, None), (30_000, None), after(&["e2e4", "g8f6"])),
            ("the other side", (60_000, None), (30_000, None), after(&["g1f3"])),
            ("set up by hand", (30_000, None), (60_000, None), next),
            ("refilled", (30_000, Some(1)), (20_000, Some(40)), next),
            ("refilled for the rest", (30_000, Some(1)), (20_000, None), next),
            ("a slow GUI", (60_000, None), (59_001, None), next),
        ] {
            let mut gui = GuiCost::default();
            let go = |(t, movestogo)| Limits { time: [Some(t); 2], movestogo, ..Limits::default() };
            gui.go(&start, &mut go(before));
            gui.answered(Some((ours, 100)));
            let mut limits = go(now);
            gui.go(&pos, &mut limits);
            assert_eq!(limits.gui_cost > 0, name == "a slow GUI", "{name}");
        }
    }

    /// An app that tells only one clock means it for both sides, and never in place of
    /// what it says of ours.
    #[test]
    fn the_only_clock_told_is_for_both() {
        for (line, time, inc) in [
            ("wtime 60000 winc 600", Some(60_000), 600),
            ("wtime 60000 winc 600 binc 300", Some(60_000), 300),
            ("wtime 60000 winc 600 btime 9000", Some(9_000), 0),
            ("winc 600", None, 0),
        ] {
            let mut limits = parse_go(&line.split(' ').collect::<Vec<_>>(), 0);
            share_clock(&mut limits, BLACK);
            assert_eq!((limits.time[BLACK], limits.inc[BLACK]), (time, inc), "{line}");
        }
    }

    /// The opponent's thinking, seen on the clock we share with him, is no delay of the GUI.
    #[test]
    fn a_borrowed_clock_tells_nothing_of_the_gui() {
        crate::tests::init();
        let after = |moves: &[&str]| {
            let mut engine = Engine::new(1, 1);
            engine.set_position(START_FEN, moves).unwrap();
            engine.pos
        };
        let (first, second) = (after(&["e2e4"]), after(&["e2e4", "e7e5", "g1f3"]));
        for (told, slow) in [("wtime", false), ("btime", true)] {
            let mut gui = GuiCost::default();
            let go = |time: &str| {
                let mut limits = parse_go(&[told, time], 0);
                share_clock(&mut limits, BLACK);
                limits
            };
            gui.go(&first, &mut go("60000"));
            gui.answered(Some((first.parse_move("e7e5").unwrap(), 100)));
            let mut limits = go("50000");
            gui.go(&second, &mut limits);
            assert_eq!(limits.gui_cost > 0, slow, "{told}");
        }
    }

    /// Every number of `go` lands in its own place.
    #[test]
    fn go_is_read_word_by_word() {
        let words = "go wtime 1 btime 2 winc 3 binc 4 movestogo 5 movetime 6 depth 7 mate 8 nodes 9";
        let l = parse_go(&words.split(' ').collect::<Vec<_>>(), 10);
        assert_eq!((l.time, l.inc, l.movestogo), ([Some(1), Some(2)], [3, 4], Some(5)));
        assert_eq!((l.movetime, l.depth, l.mate, l.nodes, l.overhead), (Some(6), Some(7), Some(8), Some(9), 10));
        assert!(!l.infinite && !l.ponder);
        let l = parse_go(&["go", "ponder", "wtime", "-20", "infinite"], 0);
        assert!(l.infinite && l.ponder && l.time == [Some(0), None]);
        let l = parse_go(&["wtime", "1000.9", "btime", "99999999999999999999", "depth", "12.0"], 0);
        assert_eq!((l.time, l.depth), ([Some(1000), Some(1 << 40)], Some(12)));
    }

    #[test]
    fn node_clock_survives_a_fresh_fen() {
        crate::tests::init();
        let mut engine = Engine::new(1, 1);
        engine.node_time = 10;
        let limits = |told| Limits { time: [Some(told); 2], inc: [100; 2], ..Limits::default() };
        let (clock, inc, _) = engine.node_clock(&mut limits(10_000)).unwrap();
        clock.fetch_add(inc as i64 - 1000, Relaxed);
        let fen = "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2";
        engine.set_position(fen, &[]).unwrap();
        let mut second = limits(9700);
        engine.node_clock(&mut second);
        assert_eq!(second.time[WHITE], Some(9100));
        engine.set_position(START_FEN, &[]).unwrap();
        let mut first = limits(5000);
        engine.node_clock(&mut first);
        assert_eq!(first.time[WHITE], Some(5000));
    }

    /// Under a node clock a move costs its nodes and earns the increment,
    /// whatever the GUI tells; a new game begins with the GUI's clock, and
    /// with nothing known of what the GUI costs.
    #[test]
    fn a_new_game_starts_the_clocks_afresh() {
        crate::tests::init();
        let mut engine = Engine::new(1, 1);
        engine.node_time = 10;
        let limits = |told: u64| Limits { time: [Some(9), Some(told)], inc: [0, 70], silent: true, ..Limits::default() };
        engine.set_position(START_FEN, &["e2e4"]).unwrap();
        engine.go_async(limits(5000));
        engine.wait();
        let left = 5070 - (engine.shared.total_nodes() / 10) as i64;
        assert!(left < 5070 && engine.clock.load(Relaxed) == left, "{left}");
        engine.set_position(START_FEN, &["e2e4", "e7e5", "g1f3"]).unwrap();
        let mut second = limits(4000);
        engine.node_clock(&mut second);
        assert_eq!(second.time, [Some(9), Some(left as u64)]);
        engine.gui.costs.push_back(300);
        engine.new_game();
        // The new one begins further on, out of a book.
        engine.set_position(START_FEN, &["d2d4", "d7d5", "c2c4", "e7e6", "b1c3"]).unwrap();
        let mut first = limits(3000);
        engine.node_clock(&mut first);
        assert_eq!(first.time[BLACK], Some(3000));
        assert!(engine.gui.costs.is_empty());
    }
}
