//! Engine state and the UCI protocol loop.

use crate::eval;
use crate::nnue;
use crate::position::{Position, START_FEN};
use crate::search::{self, Instant, Limits, SearchResult, Shared, Worker};
use crate::types::*;
use std::io::BufRead;
use std::sync::atomic::{AtomicI64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

pub const NAME: &str = env!("CARGO_PKG_NAME");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Stack for the thread that runs the main search worker.
#[cfg(not(single))]
const SEARCH_STACK: usize = 32 << 20;
/// Hash table size in MB until the GUI sets one: what the CCRL testers
/// asked engines to default to.
const DEFAULT_HASH: usize = if cfg!(single) { 16 } else { 256 };
/// The most search threads the option `Threads` takes.
const MAX_THREADS: usize = if cfg!(single) { 1 } else { 512 };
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
    workers: Arc<Mutex<Vec<Worker>>>,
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
    /// Plies played before the last `go`; fewer means a new game.
    clock_plies: usize,
    /// The node clock's time for one `movestogo` period, and the moves that
    /// were left in it at the last `go`: more now means a new period.
    clock_period: u64,
    clock_to_go: u64,
    running: Option<JoinHandle<()>>,
    /// Lines to report (UCI `MultiPV`).
    multi_pv: usize,
    /// Show the chances to win, draw and lose (UCI `UCI_ShowWDL`).
    show_wdl: bool,
}

impl Engine {
    pub fn new(hash_mb: usize, threads: usize) -> Engine {
        let shared = Shared::new(hash_mb, threads);
        let workers = (0..threads).map(|i| Worker::new(i, shared.clone())).collect();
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
            running: None,
            multi_pv: 1,
            show_wdl: false,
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
            let _ = handle.join();
        }
    }

    /// Wait for a running search to finish by itself.
    pub fn wait(&mut self) {
        if let Some(handle) = self.running.take() {
            let _ = handle.join();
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
        self.shared = Shared::new(hash_mb, threads);
        workers.extend((0..threads).map(|i| Worker::new(i, self.shared.clone())));
    }

    pub fn new_game(&mut self) {
        self.halt();
        self.clock.store(i64::MIN, Relaxed);
        self.clock_plies = 0;
        self.forget();
    }

    /// Empty the hash table and all that the threads have learned.
    fn forget(&mut self) {
        self.halt();
        if self.asked {
            return self.settle();
        }
        self.shared.tt.clear();
        for w in self.workers.lock().unwrap().iter_mut() {
            w.clear();
        }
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
            // SAFETY: `new_game` has ended the search, only this thread asks
            // for the network between searches, and the workers forgot it.
            unsafe { nnue::free(old) };
        }
    }

    pub fn set_position(&mut self, fen: &str, moves: &[&str]) -> Result<(), String> {
        self.halt();
        let mut pos = Position::from_fen(fen)?;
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
        limits.multi_pv = self.multi_pv;
        limits.show_wdl = self.show_wdl;
        let clock = self.node_clock(&mut limits);
        let result = self.go_sync(limits);
        if let Some((clock, inc, rate)) = clock {
            clock.fetch_add(inc as i64 - (result.nodes / rate) as i64, Relaxed);
        }
        print_best(&result);
    }

    /// Search in the background and print `bestmove` when done.
    #[cfg(not(single))]
    pub fn go_async(&mut self, mut limits: Limits) {
        self.halt();
        self.shared.stop.store(false, Relaxed);
        *self.shared.hit.lock().unwrap() = None;
        limits.multi_pv = self.multi_pv;
        limits.show_wdl = self.show_wdl;
        let clock = self.node_clock(&mut limits);
        let (pos, history, workers) = (self.pos, self.history.clone(), self.workers.clone());
        let handle = std::thread::Builder::new()
            .stack_size(SEARCH_STACK)
            .spawn(move || {
                let mut workers = workers.lock().unwrap();
                workers[0].keys = history;
                // This thread ends only when all helpers have, and whatever
                // could disturb them waits for it (`halt`).
                search::go(&mut workers, &pos, &limits, |result| {
                    // Charge the search to the node clock before the GUI can
                    // send the next `go`.
                    if let Some((clock, inc, rate)) = clock {
                        clock.fetch_add(inc as i64 - (result.nodes / rate) as i64, Relaxed);
                    }
                    print_best(result);
                });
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
        let plies = self.history.len();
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

fn print_best(result: &SearchResult) {
    if result.ponder.is_none() {
        println!("bestmove {}", result.best.to_uci());
    } else {
        println!("bestmove {} ponder {}", result.best.to_uci(), result.ponder.to_uci());
    }
}

/// Processors the engine may use.
pub fn cores() -> usize {
    if cfg!(single) { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()) }
}

fn parse_go(tokens: &[&str], overhead: u64) -> Limits {
    // The time runs from here, also while helpers of the last search finish.
    let mut limits = Limits { overhead, start: Some(Instant::now()), ..Limits::default() };
    let mut i = 0;
    while i < tokens.len() {
        let value = tokens.get(i + 1).and_then(|s| s.parse::<i64>().ok());
        // Clocks can be reported as negative; treat that as nothing left.
        let ms = value.map(|v| v.max(0) as u64);
        let mut used_value = true;
        match tokens[i] {
            "wtime" => limits.time[WHITE] = ms,
            "btime" => limits.time[BLACK] = ms,
            "winc" => limits.inc[WHITE] = ms.unwrap_or(0),
            "binc" => limits.inc[BLACK] = ms.unwrap_or(0),
            "movestogo" => limits.movestogo = ms.filter(|&n| n > 0),
            "movetime" => limits.movetime = ms,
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

fn perft_divide(pos: &Position, depth: u32) {
    let start = Instant::now();
    let mut total = 0;
    for &m in pos.legal_moves().as_slice() {
        let mut next = *pos;
        next.make(m);
        let n = if depth <= 1 { 1 } else { next.perft(depth - 1) };
        println!("{}: {n}", m.to_uci());
        total += n;
    }
    let secs = start.elapsed().as_secs_f64().max(1e-9);
    println!("\nNodes searched: {total} ({:.0} nps)", total as f64 / secs);
}

pub fn run() {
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
                println!("option name Threads type spin default 1 min 1 max {MAX_THREADS}");
                println!("option name Move Overhead type spin default {DEFAULT_OVERHEAD} min 0 max 5000");
                println!("option name Clear Hash type button");
                println!("option name MultiPV type spin default 1 min 1 max {MOST_LINES}");
                #[cfg(not(single))]
                println!("option name Ponder type check default false");
                println!("option name UCI_ShowWDL type check default false");
                println!("option name EvalFile type string default <built-in>");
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
                // The one option without a value.
                if tokens[1..].join(" ").eq_ignore_ascii_case("name clear hash") {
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
                if name == "evalfile" {
                    engine.load_network(&value);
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
                    ("threads", Ok(t)) => engine.ask(engine.hash_mb, t.clamp(1, MAX_THREADS)),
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
                    perft_divide(&engine.pos, depth);
                } else {
                    let mut limits = parse_go(&tokens[1..], engine.overhead);
                    limits.searchmoves = searchmoves(&tokens[1..], &engine.pos);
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
