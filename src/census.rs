//! Counting for the rules of endings (exp/four-ending-count): decisions of a
//! normal search are drawn by lot, and a deeper search judges them.
use crate::nnue;
use crate::position::Position;
use crate::search::{Limits, Shared, Worker};
use crate::types::*;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::atomic::Ordering::Relaxed;

pub const RFP: u8 = 0;
pub const NULL: u8 = 1;
pub const PROB: u8 = 2;
pub const MULTI: u8 = 3;
/// The lead is a quarter to a whole of what reverse futility asks.
pub const NEAR: u8 = 4;
pub const LEAF: u8 = 5;
pub const LATE: u8 = 10;
pub const FIRST: u8 = 18;
pub const CUT: u8 = 19;
pub const OUT: u8 = 20;
pub const LOOK: u8 = 21;
const KINDS: usize = 22;

#[derive(Clone)]
pub struct Sample {
    pub kind: u8,
    pub weight: f64,
    pub pos: Position,
    pub keys: Vec<u64>,
    pub floor: usize,
    pub ply: usize,
    pub root_depth: i32,
    pub alpha: i32,
    pub beta: i32,
    pub depth: i32,
    pub cut: bool,
    pub pv: bool,
    pub fpv: bool,
    pub mv: Move,
    pub seen: i32,
    pub hist: i32,
    pub seval: i32,
    pub eval: i32,
    pub raw: i32,
    pub score: i32,
    pub look: i32,
    pub looked: i32,
    pub first: i32,
    pub stands: i32,
    pub tt: (u8, i32, i32),
    pub prev: Move,
    pub prevn: i32,
    pub trend: i32,
    pub nodes: u64,
    pub left: i32,
    pub facts: u64,
}

#[derive(Default)]
struct Pool {
    seen: u64,
    items: Vec<Sample>,
}

pub struct Census {
    pools: Vec<Pool>,
    rng: u64,
    slot: Option<usize>,
    /// [class of ending][depth class]: nodes cut, by the first move, moves tried
    /// at a cut, nodes failed low, moves tried there, of all kinds.
    pub order: [[[u64; 6]; 4]; 7],
}

pub fn dclass(depth: i32) -> usize {
    match depth {
        ..=2 => 0,
        3..=5 => 1,
        6..=9 => 2,
        _ => 3,
    }
}

pub fn class_of(pos: &Position) -> usize {
    let n = pos.occ().count_ones();
    let has = |pt: usize| pos.pieces[pt] != 0;
    if n > 14 {
        return if n >= 20 { 6 } else { 5 };
    }
    let (minor, rook, queen) = (has(KNIGHT) || has(BISHOP), has(ROOK), has(QUEEN));
    match (minor, rook, queen) {
        (false, false, false) => 0,
        (false, true, false) => 1,
        (true, false, false) => 2,
        (_, _, true) => 3,
        _ => 4,
    }
}

impl Census {
    pub fn new(seed: u64) -> Census {
        Census { pools: (0..KINDS * 12).map(|_| Pool::default()).collect(), rng: seed | 1, slot: None, order: [[[0; 6]; 4]; 7] }
    }
    fn next(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }
    fn cap(kind: u8, pool: usize) -> usize {
        match kind {
            LOOK if pool % 3 == 0 => 3,
            LEAF => 5,
            NEAR => 2,
            RFP | NULL | FIRST => 1,
            PROB | MULTI | LATE | CUT => 0,
            OUT => 2,
            _ => 7,
        }
    }
    fn pool(kind: u8, depth: i32, pos: &Position) -> usize {
        let few = if pos.occ() == pos.pieces[PAWN] | pos.pieces[KING] { 0 } else if pos.occ().count_ones() <= 14 { 1 } else { 2 };
        (kind as usize * 4 + dclass(depth)) * 3 + few
    }
    pub fn offer(&mut self, kind: u8, depth: i32, pos: &Position) -> bool {
        let i = Self::pool(kind, depth, pos);
        self.pools[i].seen += 1;
        let (n, cap) = (self.pools[i].seen, Self::cap(kind, i));
        if cap == 0 {
            self.slot = None;
            return false;
        }
        self.slot = if self.pools[i].items.len() < cap {
            Some(usize::MAX)
        } else {
            let r = (self.next() >> 8) % n;
            (r < cap as u64).then_some(r as usize)
        };
        self.slot.is_some()
    }
    pub fn put(&mut self, s: Sample) {
        let i = Self::pool(s.kind, s.depth, &s.pos);
        match self.slot.take() {
            Some(usize::MAX) => self.pools[i].items.push(s),
            Some(k) => self.pools[i].items[k] = s,
            None => {}
        }
    }
    pub fn take(&mut self) -> Vec<Sample> {
        let mut all = Vec::new();
        for p in &mut self.pools {
            let w = p.seen as f64 / p.items.len().max(1) as f64;
            for mut s in std::mem::take(&mut p.items) {
                s.weight = w;
                all.push(s);
            }
            p.seen = 0;
        }
        all
    }
}

fn row(s: &Sample, id: &str) -> String {
    let mut o = String::new();
    let _ = write!(
        o,
        "{id}\t{}\t{:.1}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        s.kind, s.weight, s.pos.fen(), s.ply, s.root_depth, s.alpha, s.beta, s.depth, s.cut as i32, s.pv as i32, s.fpv as i32,
        s.mv.to_uci(), s.seen, s.hist, s.seval, s.eval, s.raw, s.score, s.look, s.looked, s.first, s.stands, s.tt.0, s.tt.1, s.tt.2,
        s.prev.to_uci(), s.prevn, s.trend, s.nodes, s.left, s.facts
    );
    o
}

fn think(w: &mut Worker, pos: &Position, history: &[u64], nodes: u64) -> (Move, i32, i32, u64) {
    w.sh.stop.store(false, Relaxed);
    w.sh.tt.new_search();
    w.keys.clear();
    w.keys.extend_from_slice(history);
    let limits = Limits { nodes: Some(nodes), silent: true, ..Limits::default() };
    let r = w.iterate(pos, &limits);
    (r.best, r.score, r.depth, r.nodes)
}

/// The judge does not take the decision it judges, nor any like it in the next two
/// plies (`plain`), and goes on deeper, two plies at a time, until it has spent
/// thirty times the nodes of the decision and at least 60,000; with six men or in a
/// pawn ending 150,000, so that it mostly reaches the end.
fn judge(w: &mut Worker, s: &Sample, out: &mut impl std::io::Write, id: &str) {
    let o = row(s, id);
    let inner = matches!(s.kind, RFP | NULL | PROB | MULTI | LEAF | NEAR);
    let (a, b) = if inner { (s.beta - 1, s.beta) } else { (s.alpha, s.alpha + 1) };
    // What the normal search says a ply deeper: does a ply more mend it?
    let more = if s.kind == LOOK && s.look < s.depth - 1 { w.judge_sample(s, a, b, s.look + 1, 600_000, 0) } else { (NO_SCORE, 0) };
    let end = s.pos.occ() == s.pos.pieces[PAWN] | s.pos.pieces[KING] || s.pos.occ().count_ones() <= 6;
    let least: u64 = if end { 150_000 } else { 60_000 };
    let budget = least.max(30 * s.nodes).min(2_000_000);
    let (mut d, mut spent, mut last, mut reached) = (s.depth.max(1) + 3, 0, NO_SCORE, 0);
    while spent < budget && d <= 90 {
        let (v, n) = w.judge_sample(s, a, b, d, 2 * budget, 2);
        spent += n;
        if v == NO_SCORE {
            break;
        }
        (last, reached) = (v, d);
        if v.abs() >= MATE_IN_MAX {
            break;
        }
        d += 2;
    }
    let said = if inner { s.score >= s.beta } else { s.score > s.alpha };
    let truth = if inner { last >= s.beta } else { last > s.alpha };
    // What it is worth, where the two differ (or a leaf, for the evaluation): the value,
    // by the deepest search with an open window that the same nodes reach.
    let mut worth = (NO_SCORE, 0);
    if last != NO_SCORE && (said != truth || s.kind == LEAF) {
        let (mut d, mut used) = (s.depth.max(1) + 1, 0);
        while used < budget && d <= reached {
            let (v, n) = w.judge_sample(s, -INF, INF, d, 2 * budget - used.min(budget), 2);
            used += n;
            if v == NO_SCORE {
                break;
            }
            worth = (v, d);
            d += 2;
        }
    }
    let _ = writeln!(out, "{o}\t{}\t{}\t{last}\t{reached}\t{spent}\t{}\t{}", more.0, more.1, worth.0, worth.1);
}

/// census run STARTS OUT nodes N every E judge J few 14 | many 20 from A to B
fn run_games(args: &[String]) {
    let get = |name: &str, or: u64| -> u64 { args.iter().position(|a| a == name).map_or(or, |i| args[i + 1].parse().unwrap()) };
    let starts: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(str::to_string).collect();
    let (nodes, every, every_root, judge_x) = (get("nodes", 100_000), get("every", 10), get("roots", 30), get("judge", 30));
    let (few, many) = (get("few", 0) as u32, get("many", 0) as u32);
    // Only turns whose score lies where a game is won or drawn, and games until it leaves.
    let edge = get("edge", 0) != 0;
    let (from, to) = (get("from", 0) as usize, (get("to", 1 << 40) as usize).min(starts.len()));
    let append = |name: &str| std::io::BufWriter::new(std::fs::OpenOptions::new().create(true).append(true).open(format!("{}.{name}", args[1])).unwrap());
    let (mut games, mut judged, mut roots) = (append("games"), append("judged"), append("roots"));
    let mut w = Worker::new(0, Shared::new(32, 1));
    let mut j = Worker::new(0, Shared::new(64, 1));
    let mut order = [[[0u64; 6]; 4]; 7];
    for g in (from..to).step_by(get("step", 1) as usize) {
        let mut rng = (g as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut lot = move |n: u64| {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng >> 11) % n == 0
        };
        w.sh.tt.clear();
        w.clear();
        let Ok(mut pos) = Position::from_fen(&starts[g]) else { continue };
        let mut history: Vec<u64> = Vec::new();
        let mut line = String::new();
        let mut won = 0;
        let (mut before, mut outside) = (100, 0);
        let result = loop {
            let n = pos.occ().count_ones();
            if pos.legal_moves().len == 0 {
                break if !pos.in_check() { 1 } else if pos.stm == WHITE { 0 } else { 2 };
            }
            if pos.halfmove >= 100 || pos.is_insufficient_material() || history.len() > 500
                || history.iter().rev().take(pos.halfmove as usize).filter(|&&h| h == pos.hash).count() >= 2 {
                break 1;
            }
            if many > 0 && n < many {
                break 9;
            }
            let fits = (if many > 0 { n >= many } else { n <= few }) && (!edge || (40..=260).contains(&before));
            let draw = fits && lot(every);
            let root = fits && lot(every_root);
            w.census = draw.then(|| Box::new(Census::new(pos.hash ^ g as u64)));
            let (best, score, depth, spent) = think(&mut w, &pos, &history, nodes);
            let id = format!("{g}\t{}\t{n}", history.len());
            if let Some(mut c) = w.census.take() {
                for (a, b) in order.iter_mut().flatten().flatten().zip(c.order.iter().flatten().flatten()) {
                    *a += b;
                }
                j.sh.tt.clear();
                j.clear();
                for s in c.take() {
                    judge(&mut j, &s, &mut judged, &id);
                }
            }
            if root {
                j.sh.tt.clear();
                j.clear();
                let (b, v, d, _) = think(&mut j, &pos, &history, nodes * judge_x);
                let after = |j: &mut Worker, m: Move| {
                    let mut next = pos;
                    next.make(m);
                    let mut h = history.clone();
                    h.push(pos.hash);
                    if next.legal_moves().len == 0 {
                        return if next.in_check() { MATE - 1 } else { 0 };
                    }
                    if h.iter().rev().take(next.halfmove as usize).filter(|&&k| k == next.hash).count() >= 2 || next.halfmove >= 100 {
                        return 0;
                    }
                    -think(j, &next, &h, nodes * judge_x).1
                };
                let mine = if b == best { v } else { after(&mut j, best) };
                let other = if b == best { v } else { after(&mut j, b) };
                let _ = writeln!(roots, "{id}\t{}\t{}\t{score}\t{depth}\t{}\t{v}\t{d}\t{mine}\t{other}", pos.fen(), best.to_uci(), b.to_uci());
            }
            let _ = write!(line, " {}:{score}:{depth}:{spent}:{n}", best.to_uci());
            before = score.abs();
            outside = if (25..=400).contains(&before) { 0 } else { outside + 1 };
            if edge && outside >= 6 {
                break 8;
            }
            let white = if pos.stm == WHITE { score } else { -score };
            won = if score.abs() >= 1500 { won + 1 } else { 0 };
            if won >= 5 || score.abs() >= MATE_IN_MAX {
                break if white > 0 { 2 } else { 0 };
            }
            history.push(pos.hash);
            pos.make(best);
        };
        let _ = writeln!(games, "{g}\t{result}\t{}\t{}", starts[g], line.trim());
        for f in [&mut games, &mut judged, &mut roots] {
            let _ = f.flush();
        }
        let text: Vec<String> = order.iter().enumerate().flat_map(|(c, a)| a.iter().enumerate().map(move |(d, x)| format!("{c} {d} {x:?}"))).collect();
        std::fs::write(format!("{}.order{}", args[1], from), text.join("\n")).unwrap();
    }
}

/// census duel STARTS OUT nodes N from A to B step S -- switch ...: the switches against
/// none, from each start with both colours, in one process (two workers, own tables).
#[cfg(feature = "tune")]
fn duel(args: &[String]) {
    let get = |name: &str, or: u64| -> u64 { args.iter().position(|a| a == name).map_or(or, |i| args[i + 1].parse().unwrap()) };
    let names: Vec<&String> = args.iter().skip_while(|a| *a != "--").skip(1).collect();
    let starts: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(str::to_string).collect();
    let nodes = get("nodes", 50_000);
    // One side has a half of the switches drawn by lot, the other side the rest.
    let mix = get("mix", 0) != 0;
    let mut out = std::io::BufWriter::new(std::fs::OpenOptions::new().create(true).append(true).open(&args[1]).unwrap());
    let mut sides = [Worker::new(0, Shared::new(16, 1)), Worker::new(0, Shared::new(16, 1))];
    for g in (get("from", 0) as usize..(get("to", 1 << 40) as usize).min(starts.len())).step_by(get("step", 1) as usize) {
        let mut results = [0; 2];
        let mut lot = (g as u64 + 77).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        lot ^= lot >> 31;
        lot = lot.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        lot ^= lot >> 29;
        let mask = if mix { lot >> 20 & ((1 << names.len()) - 1) } else { (1 << names.len()) - 1 };
        for (new_is, result) in results.iter_mut().enumerate() {
            for w in &mut sides {
                w.sh.tt.clear();
                w.clear();
            }
            let Ok(mut pos) = Position::from_fen(&starts[g]) else { continue };
            let mut history: Vec<u64> = Vec::new();
            let (mut sure, mut dead) = ([0i32; 2], [0i32; 2]);
            // Points of White: 0, 1 or 2.
            let white = loop {
                if pos.legal_moves().len == 0 {
                    break if !pos.in_check() { 1 } else if pos.stm == WHITE { 0 } else { 2 };
                }
                if pos.halfmove >= 100 || pos.is_insufficient_material() || history.len() > 400
                    || history.iter().rev().take(pos.halfmove as usize).filter(|&&h| h == pos.hash).count() >= 2 {
                    break 1;
                }
                let new = pos.stm == new_is;
                for (i, n) in names.iter().enumerate() {
                    assert!(crate::params::set(n, (new == (mask >> i & 1 != 0)) as i32));
                }
                let (best, score, _, _) = think(&mut sides[new as usize], &pos, &history, nodes);
                // Both sides agree for three turns each that it is won.
                let v = if pos.stm == WHITE { score } else { -score };
                sure[pos.stm] = if v.abs() < 600 { 0 } else if v > 0 { sure[pos.stm].max(0) + 1 } else { sure[pos.stm].min(0) - 1 };
                if sure[0] >= 3 && sure[1] >= 3 {
                    break 2;
                }
                if sure[0] <= -3 && sure[1] <= -3 {
                    break 0;
                }
                dead[pos.stm] = if v.abs() <= 12 { dead[pos.stm] + 1 } else { 0 };
                if dead[0] >= 6 && dead[1] >= 6 {
                    break 1;
                }
                history.push(pos.hash);
                pos.make(best);
            };
            *result = if new_is == WHITE { white } else { 2 - white };
        }
        let _ = writeln!(out, "{g}\t{}\t{}\t{mask}", results[0], results[1]);
        let _ = out.flush();
    }
}

pub fn run(args: Vec<String>) {
    assert!(nnue::network().is_some());
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || match args[0].as_str() {
            "run" => run_games(&args[1..]),
            #[cfg(feature = "tune")]
            "duel" => duel(&args[1..]),
            _ => panic!("what?"),
        })
        .unwrap()
        .join()
        .unwrap();
}
