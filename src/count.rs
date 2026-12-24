//! Measurement only (`exp/long-think-count`): where the nodes of a search go,
//! and `MoruMori-1 think`, which follows finished games of ours with a fixed
//! number of nodes a move, the tables carried over as in a game.

use crate::play::parse_user_move;
use crate::position::Position;
use crate::search::Limits;
use crate::types::*;
use crate::uci::Engine;
use std::io::{BufRead, BufReader, Write};

pub const D: usize = 64;

/// Kinds of work: `hit` says that the work decided something.
pub const TEST: usize = 0; // singular test; hit: alone, or several cut
pub const NULL: usize = 1; // hit: cut
pub const VERIFY: usize = 2; // hit: the null move's cut confirmed
pub const PROB: usize = 3; // ProbCut's confirming search; hit: cut
pub const LOOK: usize = 4; // reduced first look; hit: above alpha
pub const SECOND: usize = 5; // hit: above alpha again
pub const PVRE: usize = 6; // open window after a zero one; hit: above alpha
pub const QS: usize = 7;
pub const LOST: usize = 8; // the large table knew the answer, ours no longer
pub const MARK: usize = 9; // nodes marked as former variation (not PV)
pub const OPEN_: usize = 10; // LOST where our entry is deep enough but open,
#[allow(dead_code)]
pub const SHALLOW_: usize = 11; // too shallow,
#[allow(dead_code)]
pub const GONE_: usize = 12; // or not there
pub const COLD: usize = 13; // first visit, 7 plies or more left; hit: cut
pub const WARM: usize = 14; // known but not settled, 7 plies or more left
pub const AGAIN: usize = 15; // known at the depth it is searched to, not at the depth asked
pub const UNSAID: usize = 16; // a null move or several moves cut here before, which nobody wrote down
pub const RTEST: usize = 17; // singular tests whose answer was known
pub const RPROB: usize = 18; // ProbCut loops whose outcome was known
pub const RQS: usize = 19; // quiescence of a position whose answer was known
pub const KINDS: usize = 20;
pub const NAMES: [&str; KINDS] = [
    "test", "null", "verify", "prob", "look", "second", "pvre", "qs", "lost", "mark", "lopen", "lshal", "lgone", "cold", "warm", "again", "unsaid",
    "rtest", "rprob", "rqs",
];

unsafe extern "C" {
    pub fn fork() -> i32;
    pub fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    pub fn _exit(status: i32) -> !;
}

pub const P_RFP: usize = 0;
pub const P_FAR: usize = 1;
pub const P_RAZOR: usize = 2;
pub const P_NULL: usize = 3;
pub const P_PROB: usize = 4;
pub const P_MULTI: usize = 5;
pub const P_LOOK: usize = 6;
pub const P_COUNT: usize = 7;
pub const P_HOPE: usize = 8;
pub const P_HIST: usize = 9;
pub const P_SEE: usize = 10;
pub const P_CHOPE: usize = 11;
pub const P_CSEE: usize = 12;
pub const P_KEPT: usize = 13; // an answer once known that our table has lost
pub const P_CUT: usize = 14; // a cut by our table
const PROBES: usize = 15;
const BUCKETS: usize = 8;

/// Which decisions are asked about: about `want` a search in each cell of
/// kind and depth, evenly spread by the counts of the search before.
pub struct Probe {
    want: u64,
    /// Ask about kept answers and cuts by the table, not about the rules.
    ask: bool,
    pub child: bool,
    pub file: String,
    seen: [[u64; BUCKETS]; PROBES],
    step: [[u64; BUCKETS]; PROBES],
    next: [[u64; BUCKETS]; PROBES],
    seed: u64,
}

impl Probe {
    pub fn new() -> Box<Probe> {
        let want = std::env::var("LT_PROBE").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        let file = std::env::var("LT_PROBE_FILE").unwrap_or_default();
        let ask = std::env::var("LT_ASK").is_ok();
        Box::new(Probe {
            want,
            ask,
            child: false,
            file,
            seen: [[0; BUCKETS]; PROBES],
            step: [[0; BUCKETS]; PROBES],
            next: [[u64::MAX; BUCKETS]; PROBES],
            seed: 88172645463325252,
        })
    }
    pub fn new_search(&mut self) {
        if self.want == 0 || self.child {
            return;
        }
        if !self.seen.iter().flatten().all(|&n| n == 0) {
            let all: Vec<String> = self.seen.iter().map(|r| r.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")).collect();
            let line = format!("seen {}\n", all.join(" "));
            let _ = std::fs::OpenOptions::new().append(true).create(true).open(&self.file).unwrap().write_all(line.as_bytes());
        }
        for k in 0..PROBES {
            for b in 0..BUCKETS {
                let step = (self.seen[k][b] / self.want).max(1);
                self.seed ^= self.seed << 13;
                self.seed ^= self.seed >> 7;
                self.seed ^= self.seed << 17;
                self.step[k][b] = step;
                self.next[k][b] = self.seed % step;
                self.seen[k][b] = 0;
            }
        }
    }
    #[inline]
    pub fn due(&mut self, kind: usize, depth: i32) -> Option<u64> {
        if self.want == 0 || self.child {
            return None;
        }
        let b = match depth {
            ..=2 => 0,
            3..=5 => 1,
            6..=7 => 2,
            8..=10 => 3,
            11..=13 => 4,
            14..=17 => 5,
            18..=22 => 6,
            _ => 7,
        };
        let n = self.seen[kind][b];
        self.seen[kind][b] += 1;
        // No more than four times what was planned, should a search differ
        // much from the one before; and nothing below depth 6.
        if (kind >= P_KEPT) != self.ask || b < 2 - self.ask as usize || n < self.next[kind][b] || n >= self.step[kind][b] * self.want * 4 {
            return None;
        }
        let step = self.step[kind][b];
        self.next[kind][b] = n + step;
        Some(step)
    }
}

pub struct Count {
    pub tries: [[u64; D]; KINDS],
    pub hits: [[u64; D]; KINDS],
    pub spent: [[u64; D]; KINDS],
    pub wasted: [[u64; D]; KINDS],
    pub outer: [u64; KINDS],
    pub outer_wasted: [u64; KINDS],
    pub open: [i32; KINDS],
    pub flag: [u8; MAX_PLY + 4],
    /// Main nodes by [PV, cut, all] and depth, their plies ahead of the plan.
    pub nodes: [[u64; D]; 3],
    pub ahead: [[i64; D]; 3],
    pub leaves: u64,
    pub leaf_ply: u64,
    /// [absent, evaluation only, shallower, deep enough but open, settled][depth]
    pub state: [[u64; D]; 5],
    /// Quiets considered by depth: number, sum of history, entries of the
    /// from-to table at 15,000 and more, and what became of them.
    pub quiets: [u64; D],
    pub hist: [i64; D],
    pub hist_abs: [i64; D],
    pub full: [u64; D],
    pub by_hist: [u64; D],
    pub by_hope: [u64; D],
    pub by_see: [u64; D],
    pub by_count: [u64; D],
    /// Plies of effort left when history left the move out.
    pub hist_reach: [u64; D],
    pub doubt: i64,
    pub doubt_n: u64,
    pub doubt_big: u64,
    /// Late moves whose child got a ply back, lost one, or neither, by depth.
    pub back: [u64; D],
    pub drop: [u64; D],
    pub kept: [u64; D],
    /// Extensions: alone, wanted more than a ply, refused by the path's limit.
    pub alone: [u64; D],
    pub more: [u64; D],
    pub refused: [u64; D],
    /// Reduced quiets by depth: [number, sum, sum of squares] of history, for
    /// those that failed and those that came above alpha.
    pub said: [[[f64; D]; 3]; 2],
    pub cuts: [u64; D],
    pub cuts_first: [u64; D],
    pub cold_cuts: [u64; D],
    pub cold_first: [u64; D],
    /// Results against the evaluation, by depth: number, how far the plain
    /// evaluation contradicts the bound, the corrected one; and by the size of
    /// the correction at depth 6 and more: number, the same two.
    pub err: [[u64; D]; 3],
    pub err_doubt: [[u64; 8]; 3],
    /// Reduced quiets by five groups of depth: failed or above alpha: number,
    /// sums of the five histories (from-to, pawn, one, two and four plies
    /// back) and of their fifteen products.
    pub parts: [[[f64; 21]; 2]; 5],
    /// Lessons by source: swing, hash cut, unanswered, cutoff, its malus:
    /// number and sum.
    pub flow: [[i64; 2]; 5],
    /// Evaluations by the network, and those of positions it had evaluated.
    pub evals: u64,
    pub evals_again: u64,
    pub iterations: Vec<(i32, u64, Move, i32)>,
}

impl Count {
    pub fn new() -> Box<Count> {
        // SAFETY: numbers and an empty Vec written below.
        unsafe {
            let mut b: Box<std::mem::MaybeUninit<Count>> = Box::new_zeroed();
            std::ptr::write(&raw mut (*b.as_mut_ptr()).iterations, Vec::new());
            b.assume_init()
        }
    }
    #[inline]
    pub fn begin(&mut self, kind: usize, nodes: u64) -> u64 {
        self.open[kind] += 1;
        nodes
    }
    #[inline]
    pub fn end(&mut self, kind: usize, start: u64, nodes: u64, depth: i32, hit: bool) {
        let (used, d) = (nodes - start, depth.clamp(0, D as i32 - 1) as usize);
        self.tries[kind][d] += 1;
        self.hits[kind][d] += hit as u64;
        self.spent[kind][d] += used;
        self.wasted[kind][d] += if hit { 0 } else { used };
        self.open[kind] -= 1;
        if self.open[kind] == 0 {
            self.outer[kind] += used;
            self.outer_wasted[kind] += if hit { 0 } else { used };
        }
    }

    pub fn said(&mut self, depth: i32, hist: i32, hit: bool) {
        let row = &mut self.said[hit as usize];
        let (d, h) = ((depth as usize).min(D - 1), hist as f64);
        row[0][d] += 1.0;
        row[1][d] += h;
        row[2][d] += h * h;
    }

    pub fn parts(&mut self, depth: i32, h: &[i32; 5], hit: bool) {
        let group = match depth {
            ..=3 => 0,
            4..=6 => 1,
            7..=9 => 2,
            10..=13 => 3,
            _ => 4,
        };
        let row = &mut self.parts[group][hit as usize];
        row[0] += 1.0;
        let mut at = 6;
        for i in 0..5 {
            row[1 + i] += h[i] as f64;
            for j in i..5 {
                row[at] += h[i] as f64 * h[j] as f64;
                at += 1;
            }
        }
    }

    pub fn flows(&mut self, source: usize, bonus: i32) {
        self.flow[source][0] += 1;
        self.flow[source][1] += bonus as i64;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn judged(&mut self, depth: i32, bound: u8, score: i32, plain: i32, corrected: i32, doubt: i32, noisy: bool) {
        if noisy {
            return;
        }
        let off = |e: i32| match bound {
            crate::tt::BOUND_LOWER => (score - e).max(0),
            crate::tt::BOUND_UPPER => (e - score).max(0),
            _ => (score - e).abs(),
        }
        .min(400) as u64;
        let d = (depth as usize).min(D - 1);
        let size = (doubt / 16).min(7) as usize;
        for (k, v) in [1, off(plain), off(corrected)].into_iter().enumerate() {
            self.err[k][d] += v;
            if depth >= 6 {
                self.err_doubt[k][size] += v;
            }
        }
    }

    fn json(&self) -> String {
        let row = |v: &[u64]| {
            let n = v.iter().rposition(|&x| x != 0).map_or(0, |i| i + 1);
            format!("[{}]", v[..n].iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","))
        };
        let signed = |v: &[i64]| {
            let n = v.iter().rposition(|&x| x != 0).map_or(0, |i| i + 1);
            format!("[{}]", v[..n].iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","))
        };
        let mut o = String::new();
        for k in 0..KINDS {
            let n = NAMES[k];
            o += &format!(
                "\"{n}_t\":{},\"{n}_h\":{},\"{n}_s\":{},\"{n}_w\":{},\"{n}_o\":{},\"{n}_ow\":{},",
                row(&self.tries[k]),
                row(&self.hits[k]),
                row(&self.spent[k]),
                row(&self.wasted[k]),
                self.outer[k],
                self.outer_wasted[k]
            );
        }
        for (k, n) in ["pv", "cut", "all"].iter().enumerate() {
            o += &format!("\"n_{n}\":{},\"ahead_{n}\":{},", row(&self.nodes[k]), signed(&self.ahead[k]));
        }
        for (k, n) in ["absent", "eval", "shallow", "open", "settled"].iter().enumerate() {
            o += &format!("\"st_{n}\":{},", row(&self.state[k]));
        }
        for (n, v) in [
            ("quiets", &self.quiets),
            ("full", &self.full),
            ("by_hist", &self.by_hist),
            ("by_hope", &self.by_hope),
            ("by_see", &self.by_see),
            ("by_count", &self.by_count),
            ("hist_reach", &self.hist_reach),
            ("back", &self.back),
            ("drop", &self.drop),
            ("kept", &self.kept),
            ("alone", &self.alone),
            ("more", &self.more),
            ("refused", &self.refused),
        ] {
            o += &format!("\"{n}\":{},", row(v));
        }
        o += &format!("\"hist\":{},\"hist_abs\":{},", signed(&self.hist), signed(&self.hist_abs));
        o += &format!("\"cuts\":{},\"cuts_first\":{},", row(&self.cuts), row(&self.cuts_first));
        o += &format!("\"cold_cuts\":{},\"cold_first\":{},", row(&self.cold_cuts), row(&self.cold_first));
        o += &format!("\"flow\":[{}],", self.flow.iter().map(|f| format!("[{},{}]", f[0], f[1])).collect::<Vec<_>>().join(","));
        let parts: Vec<String> = self.parts.iter().flatten().map(|r| format!("[{}]", r.iter().map(|x| format!("{x:.0}")).collect::<Vec<_>>().join(","))).collect();
        o += &format!("\"parts\":[{}],", parts.join(","));
        for (k, n) in ["n", "plain", "corr"].iter().enumerate() {
            o += &format!("\"err_{n}\":{},\"dbt_{n}\":{},", row(&self.err[k]), row(&self.err_doubt[k]));
            for (h, m) in ["miss", "hit"].iter().enumerate() {
                let v: Vec<String> = self.said[h][k][..40].iter().map(|x| format!("{x:.0}")).collect();
                o += &format!("\"said_{m}{k}\":[{}],", v.join(","));
            }
        }
        o += &format!(
            "\"evals\":{},\"evals_again\":{},\"leaves\":{},\"leaf_ply\":{},\"doubt\":{},\"doubt_n\":{},\"doubt_big\":{},",
            self.evals, self.evals_again, self.leaves, self.leaf_ply, self.doubt, self.doubt_n, self.doubt_big
        );
        let it: Vec<String> =
            self.iterations.iter().map(|(d, n, m, s)| format!("[{d},{n},\"{}\",{s}]", m.to_uci())).collect();
        o + &format!("\"it\":[{}]", it.join(","))
    }
}

/// How many plies a line really gets in which one side answers by the table
/// and the other plays anything: random walks over the finished tree. Returns
/// the mean length and the share of the plan's depth.
fn walks(engine: &Engine, depth: i32, seed: &mut u64) -> (f64, f64) {
    let mut next = || {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    };
    const WALKS: usize = 400;
    let mut total = 0;
    for w in 0..WALKS {
        let mut pos = engine.pos;
        // The table answers for one side from here on: every reply of the other.
        let answers = w % 2;
        let mut ply = 0;
        while ply < 120 {
            let entry = engine.shared.tt.probe(pos.table_key(), ply);
            let Some(e) = entry else { break };
            if e.depth <= 0 {
                break;
            }
            let mv = if ply % 2 == answers {
                if e.mv.is_none() || !pos.is_pseudo_legal(e.mv) {
                    break;
                }
                e.mv
            } else {
                let legal = pos.legal_moves();
                if legal.len == 0 {
                    break;
                }
                legal.get(next() as usize % legal.len)
            };
            if !pos.is_legal(mv) {
                break;
            }
            pos.make(mv);
            ply += 1;
        }
        total += ply;
    }
    let mean = total as f64 / WALKS as f64;
    (mean, mean / depth.max(1) as f64)
}

struct Game {
    start: Position,
    moves: Vec<Move>,
}

fn games(path: &str) -> Vec<Game> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut finish = |text: &mut String| {
        let game = std::mem::take(text);
        let Some(fen) = game.lines().find_map(|l| l.strip_prefix("[FEN \"")?.strip_suffix("\"]")) else { return };
        let Ok(start) = Position::from_fen(fen) else { return };
        let Some((_, body)) = game.split_once("\n\n") else { return };
        let (mut pos, mut moves) = (start, Vec::new());
        for turn in body.split_terminator('}') {
            let Some((before, _)) = turn.split_once('{') else { break };
            let Some(san) = before.split_whitespace().last() else { break };
            let Ok(mv) = parse_user_move(&pos, san) else { break };
            moves.push(mv);
            pos.make(mv);
        }
        out.push(Game { start, moves });
    };
    for line in BufReader::new(std::fs::File::open(path).unwrap()).lines() {
        let line = line.unwrap();
        if line.starts_with("[Event ") && !text.is_empty() {
            finish(&mut text);
        }
        text.push_str(&line);
        text.push('\n');
    }
    finish(&mut text);
    out
}

/// think <pgn> <first game> <games> <nodes> <hash MB> [step]: every move of
/// one side of each game is thought about anew; one line of JSON a move.
pub fn think(args: &[String]) {
    let n = |i: usize| args[i].parse::<u64>().unwrap();
    let (first, count, nodes, hash) = (n(1) as usize, n(2) as usize, n(3), n(4) as usize);
    let step = args.get(5).map_or(2, |s| s.parse().unwrap());
    let mut engine = Engine::new(hash, 1);
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    for (id, game) in games(&args[0]).iter().enumerate().skip(first).take(count) {
        engine.new_game();
        engine.pos = game.start;
        engine.history.clear();
        for (ply, &mv) in game.moves.iter().enumerate() {
            if ply < 140 && ply % step == (id / 2 + id) % 2 && engine.pos.legal_moves().len > 1 {
                let limits = Limits { nodes: Some(nodes), silent: true, ..Limits::default() };
                let t = std::time::Instant::now();
                let r = engine.go_sync(limits);
                let ms = t.elapsed().as_millis();
                let full = engine.shared.tt.hashfull();
                let (walk, share) = walks(&engine, r.depth, &mut seed);
                let c = engine.counts();
                println!(
                    "{{\"game\":{id},\"ply\":{ply},\"fen\":\"{}\",\"played\":\"{}\",\"best\":\"{}\",\"score\":{},\"depth\":{},\"nodes\":{},\"ms\":{ms},\"hashfull\":{full},\"walk\":{walk:.2},\"walk_share\":{share:.3},{c}}}",
                    engine.pos.fen(),
                    mv.to_uci(),
                    r.best.to_uci(),
                    r.score,
                    r.depth,
                    r.nodes,
                );
                std::io::stdout().flush().unwrap();
            }
            engine.push_move(mv);
        }
    }
}

/// moves <pgn>: each game as "start fen;move move ...", for scripts.
pub fn moves(args: &[String]) {
    for game in games(&args[0]) {
        let line: Vec<String> = game.moves.iter().map(|m| m.to_uci()).collect();
        println!("{};{}", game.start.fen(), line.join(" "));
    }
}

/// judge <file> <nodes> <hash MB>: lines "fen;move;move..." on which every
/// move is searched alone from empty tables; prints its score for the mover.
pub fn judge(args: &[String]) {
    let nodes = args[1].parse::<u64>().unwrap();
    let mut engine = Engine::new(args[2].parse().unwrap(), 1);
    for line in BufReader::new(std::fs::File::open(&args[0]).unwrap()).lines() {
        let line = line.unwrap();
        let mut parts = line.split(';');
        let fen = parts.next().unwrap();
        let start = Position::from_fen(fen).unwrap();
        let mut out = String::new();
        for m in parts {
            engine.new_game();
            engine.pos = start;
            engine.history.clear();
            engine.push_move(start.parse_move(m).unwrap());
            let score = if engine.pos.legal_moves().len == 0 {
                if engine.pos.in_check() { MATE } else { 0 }
            } else {
                -engine.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() }).score
            };
            out += &format!(";{m};{score}");
        }
        println!("{fen}{out}");
        std::io::stdout().flush().unwrap();
    }
}

impl Engine {
    fn counts(&self) -> String {
        self.with_worker(|w| w.c.json())
    }
}
