//! What a small network beside the large one would save (`--features
//! small-lab`, for measuring only; EXPERIMENTS.md, "A second, small network").
//!
//!     MoruMori-1 smalllab <file of FENs> <nodes for each> [facts.bin]
//!     MoruMori-1 smallmatch ...   what its errors cost in games (`games`)
//!
//! First every position is searched as always, and each evaluation is written
//! down in its order together with what was known before it (`Facts`) and what
//! the small network says there. Then the same searches run again with the
//! evaluations read from that tape, so every node is the same, while a rule
//! says which network does the work, or none: the difference in cycles is the
//! price of the large network, of the small one and of any mixture of them, in
//! the order and with the pending updates the search really has.

#[cfg(not(all(small_net, target_os = "macos")))]
compile_error!("small-lab measures a bundled network with a small one (train/small.py, MORUMORI_BUNDLE), with the counters of macOS");

use crate::position::{Position, SEE_VALUE};
use crate::search::Limits;
use crate::types::*;
use crate::uci::Engine;
use std::cell::UnsafeCell;

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Facts {
    pub big: i16,
    pub small: i16,
    /// The last corrected evaluation on the path, with what was taken since.
    pub path: i16,
    pub material: i16,
    /// The window of the node, for its side to move.
    pub alpha: i16,
    pub beta: i16,
    pub depth: i8,
    /// 0 quiescence, 1 search, 2 asked early by the parent, 9 anything else.
    pub kind: u8,
    pub men: u8,
    pub ply: u8,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Phase {
    Off,
    Record,
    Replay,
    /// Play with a small network's error where `Lab::rule` says.
    Act,
}

/// Where the small network answers.
#[derive(Clone, Copy)]
pub enum Rule {
    /// The path says the node lies so far from its bound; the large network
    /// is asked after all where the small one says less than the second.
    Path(i32, i32),
    Men(u8),
}

impl Rule {
    fn read(text: &str) -> Rule {
        let mut parts = text.split(':');
        let (name, mut numbers) = (parts.next().unwrap(), parts.map(|n| n.parse::<i32>().unwrap()));
        match name {
            "path" => Rule::Path(numbers.next().unwrap(), numbers.next().unwrap_or(0)),
            "men" => Rule::Men(numbers.next().unwrap() as u8),
            _ => panic!("rule {text}: path:200, path:200:100 or men:12"),
        }
    }

    pub fn flag(self, f: &Facts) -> u8 {
        let far = |x: i16, d: i32| gap(f, x).is_some_and(|g| g >= d);
        match self {
            Rule::Path(d, _) if !far(f.path, d) => LARGE,
            Rule::Path(_, again) if again > 0 && !far(f.small, again) => BOTH,
            Rule::Men(n) if f.men > n => LARGE,
            _ => SMALL,
        }
    }
}

/// A network of format 2 with one king bucket, 256 wide (our 0.2.1): another
/// voice to play the small network's part, summed up anew every time.
pub struct Old {
    rows: Vec<[i32; 256]>,
    bias: [i32; 256],
    out: Vec<[i32; 512]>,
    out_bias: Vec<i32>,
    qb: i32,
    /// To the large network's size and mean, by output bucket.
    scale: [f32; 8],
    add: [f32; 8],
}

impl Old {
    fn load(path: &str, scale: [f32; 8], add: [f32; 8]) -> Old {
        let bytes = std::fs::read(path).unwrap();
        let word = |i: usize| u32::from_le_bytes(bytes[4 + 4 * i..8 + 4 * i].try_into().unwrap());
        assert_eq!((word(0), word(1), word(2), word(3), bytes.len()), (2, 256, 1, 8, 402016));
        let mut at = bytes[64..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as i32);
        let mut take = || at.next().unwrap();
        let rows = (0..768).map(|_| std::array::from_fn(|_| take())).collect();
        let bias = std::array::from_fn(|_| take());
        let out = (0..8).map(|_| std::array::from_fn(|_| take())).collect();
        let out_bias = bytes[bytes.len() - 32..].chunks_exact(4).map(|b| i32::from_le_bytes(b.try_into().unwrap())).collect();
        Old { rows, bias, out, out_bias, qb: word(12) as i32, scale, add }
    }

    pub fn evaluate(&self, pos: &Position) -> i32 {
        let men = pos.occ().count_ones() as usize;
        let bucket = (men.saturating_sub(2) / 4).min(7);
        let mut sum = 0;
        for persp in [WHITE, BLACK] {
            let k = pos.king_sq(persp) ^ (persp * 56);
            let flip = (persp * 56) ^ if k & 7 >= 4 { 7 } else { 0 };
            let mut acc = self.bias;
            let mut occ = pos.occ();
            while occ != 0 {
                let sq = pop_lsb(&mut occ);
                let piece = pos.board[sq] as usize;
                let row = &self.rows[((piece / 6) ^ persp) * 384 + (piece % 6) * 64 + (sq ^ flip)];
                acc.iter_mut().zip(row).for_each(|(a, w)| *a += w);
            }
            let half = if persp == pos.stm { &self.out[bucket][..256] } else { &self.out[bucket][256..] };
            sum += acc.iter().zip(half).map(|(&a, &w)| { let x = a.clamp(0, 255); x * x * w }).sum::<i32>();
        }
        let cp = (sum / 255 + self.out_bias[bucket]) as i64 * 400 / (255 * self.qb) as i64;
        (cp as f32 * self.scale[bucket] + self.add[bucket]) as i32
    }
}

pub struct Lab {
    pub phase: Phase,
    pub tape: Vec<i16>,
    pub flags: Vec<u8>,
    pub facts: Vec<Facts>,
    pub at: usize,
    /// So many men and fewer are the small network's own: `push` stops the
    /// large one's bookkeeping there.
    pub border: u32,
    /// Answers instead of the bundled small network.
    pub other: Option<Old>,
    pub rule: Rule,
    /// How much of the small network's difference from the large one counts.
    pub part: f32,
    /// Evaluations, and how many of them the small network gave.
    pub asked: [u64; 2],
}

struct Global(UnsafeCell<Lab>);
unsafe impl Sync for Global {}
static LAB: Global =
    Global(UnsafeCell::new(Lab { phase: Phase::Off, tape: Vec::new(), flags: Vec::new(), facts: Vec::new(), at: 0, border: 0, other: None, rule: Rule::Men(0), part: 1.0, asked: [0; 2] }));

/// One search thread at a time: `run` starts no others.
#[allow(clippy::mut_from_ref)]
#[inline(always)]
pub fn lab() -> &'static mut Lab {
    unsafe { &mut *LAB.0.get() }
}

pub const LARGE: u8 = 0;
pub const SMALL: u8 = 1;
pub const NONE: u8 = 2;
pub const BOTH: u8 = 3;

/// How far the node lies from its bound as `x` judges it; none on a
/// principal variation.
fn gap(f: &Facts, x: i16) -> Option<i32> {
    (f.kind < 9 && f.beta as i32 - f.alpha as i32 <= 1 && x != i16::MIN).then(|| (x as i32 - f.beta as i32).abs())
}

fn cycles() -> [u64; 5] {
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
    }
    let mut b = [0u64; 64];
    unsafe {
        assert_eq!(proc_pid_rusage(std::process::id() as i32, 6, b.as_mut_ptr()), 0);
    }
    // rusage_info_v6, in words of 8 bytes after the 16 of the uuid:
    // instructions 31, cycles 32, on fast cores 40 and 41; user time 2.
    [b[31], b[32], b[40], b[41], b[2]]
}

fn pass(engine: &mut Engine, fens: &[String], nodes: u64) -> (u64, [u64; 5]) {
    let before = cycles();
    let mut total = 0;
    lab().at = 0;
    for fen in fens {
        engine.new_game();
        engine.set_position(fen, &[]).unwrap();
        total += engine.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() }).nodes;
    }
    let after = cycles();
    (total, std::array::from_fn(|i| after[i] - before[i]))
}

pub fn run(args: &[String]) {
    let text = std::fs::read_to_string(&args[0]).unwrap();
    let fens: Vec<String> = text.lines().map(str::to_string).collect();
    let nodes = args[1].parse().unwrap();
    let mut engine = Engine::new(16, 1);
    lab().other = other();
    lab().phase = Phase::Record;
    let (total, _) = pass(&mut engine, &fens, nodes);
    let lab = lab();
    let n = lab.tape.len();
    println!("{total} nodes, {n} evaluations, {:.3} a node", n as f64 / total as f64);
    if let Some(path) = args.get(2) {
        let bytes = unsafe { std::slice::from_raw_parts(lab.facts.as_ptr().cast::<u8>(), n * size_of::<Facts>()) };
        std::fs::write(path, bytes).unwrap();
    }
    lab.phase = Phase::Replay;
    type Which = Box<dyn Fn(&Facts) -> u8>;
    let mut rules: Vec<(String, u32, Which)> = vec![
        ("large".into(), 0, Box::new(|_| LARGE)),
        ("none".into(), 0, Box::new(|_| NONE)),
        ("small".into(), 0, Box::new(|_| SMALL)),
    ];
    for men in [8, 12, 16] {
        rules.push((format!("men {men}, border"), men, Box::new(move |f| Rule::Men(men as u8).flag(f))));
    }
    for d in [50, 100, 200, 300] {
        rules.push((format!("path {d}"), 0, Box::new(move |f| Rule::Path(d, 0).flag(f))));
        rules.push((format!("path {d}, skipped"), 0, Box::new(move |f| if Rule::Path(d, 0).flag(f) == LARGE { LARGE } else { NONE })));
        rules.push((format!("path {d}, both under {}", d / 2), 0, Box::new(move |f| Rule::Path(d, d / 2).flag(f))));
    }
    rules.push(("large".into(), 0, Box::new(|_| LARGE)));
    let rounds = std::env::var("ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(5);
    let mut cost = vec![vec![]; rules.len()];
    for round in 0..rounds {
        for (r, (_, border, rule)) in rules.iter().enumerate() {
            lab.flags.clear();
            lab.flags.extend(lab.facts.iter().map(rule));
            lab.border = *border;
            let (again, spent) = pass(&mut engine, &fens, nodes);
            assert!(again == total && lab.at == n, "another tree: {again} nodes, {} evaluations", lab.at);
            cost[r].push(spent);
        }
        eprintln!("round {round}");
    }
    if cost[0].is_empty() {
        return;
    }
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        if v.is_empty() { f64::NAN } else { (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0 }
    };
    let least = |r: usize, i: usize| cost[r].iter().map(|c: &[u64; 5]| c[i]).min().unwrap() as f64;
    // Cycles a whole pass would take on one kind of core, from the part of it
    // that ran there, if that is a tenth.
    let on = |r: usize, slow: bool| {
        let part = |c: &[u64; 5]| if slow { (c[0] - c[2], c[1] - c[3]) } else { (c[2], c[3]) };
        median(cost[r].iter().filter(|c| part(c).0 * 10 > c[0]).map(|c| part(c).1 as f64 / part(c).0 as f64 * least(r, 0)).collect())
    };
    println!("rule | small | none | both | instructions/node | cycles/node on fast, slow cores | instructions saved | cycles saved on fast, slow cores | instructions saved per evaluation moved");
    for (r, (name, _, rule)) in rules.iter().enumerate() {
        let share = |k: u8| lab.facts.iter().filter(|f| rule(f) == k).count() as f64 / n as f64;
        let (ins, fast, slow) = (least(r, 0), on(r, false), on(r, true));
        let saved = |now: f64, all: f64| 100.0 * (1.0 - now / all);
        let moved = 1.0 - share(LARGE);
        println!(
            "{name} | {:.3} | {:.3} | {:.3} | {:.0} | {:.0}, {:.0} | {:.2}% | {:.2}%, {:.2}% | {:.0}",
            share(SMALL),
            share(NONE),
            share(BOTH),
            ins / total as f64,
            fast / total as f64,
            slow / total as f64,
            saved(ins, least(0, 0)),
            saved(fast, on(0, false)),
            saved(slow, on(0, true)),
            (least(0, 0) - ins) / (moved * n as f64).max(1.0),
        );
    }
}

/// What the last move took and promoted, from the changes `push` recorded.
pub fn gain(sub: &[(u8, u8)], add: &[(u8, u8)]) -> i32 {
    let worth = |list: &[(u8, u8)]| list.iter().map(|&(p, _)| SEE_VALUE[p as usize % 6]).sum::<i32>();
    if sub.is_empty() {
        return 0;
    }
    // Mover's men after less before, and the victim.
    let mover = worth(add) - worth(&sub[..add.len().min(sub.len())]);
    mover + if sub.len() > add.len() { worth(&sub[1..]) } else { 0 }
}

/// The network named by OLD, with eight numbers each in OLD_SCALE and OLD_ADD.
fn other() -> Option<Old> {
    let path = std::env::var("OLD").ok()?;
    let numbers = |name: &str, mut all: [f32; 8]| {
        if let Ok(text) = std::env::var(name) {
            all.iter_mut().zip(text.split(',')).for_each(|(s, t)| *s = t.parse().unwrap());
        }
        all
    };
    Some(Old::load(&path, numbers("OLD_SCALE", [1.0; 8]), numbers("OLD_ADD", [0.0; 8])))
}

/// Pairs of games at fixed nodes: the engine whose evaluations carry the
/// small network's error where a rule lets it answer, against the engine as
/// it is.
///
///     MoruMori-1 smallmatch <book> <first line> <pairs> <nodes> <rule> <part>
pub fn games(args: &[String]) {
    let book = std::fs::read_to_string(&args[0]).unwrap();
    let number = |i: usize| args[i].parse::<usize>().unwrap();
    let (first, pairs, nodes) = (number(1), number(2), number(3) as u64);
    lab().rule = Rule::read(&args[4]);
    lab().part = args[5].parse().unwrap();
    lab().other = other();
    // BOOST=12:2.0 instead of a rule: twice the nodes for that engine where
    // so many men or fewer stand on the board.
    let boost = std::env::var("BOOST").ok().map(|b| {
        let (men, times) = b.split_once(':').unwrap();
        (men.parse::<u32>().unwrap(), times.parse::<f64>().unwrap())
    });
    let mut engines = [Engine::new(16, 1), Engine::new(16, 1)];
    // By points of a pair, in halves.
    let mut count = [0u32; 5];
    for (n, line) in book.lines().skip(first).take(pairs).enumerate() {
        let points: usize = [0, 1].map(|side| game(&mut engines, line, side, nodes, boost)).iter().sum();
        count[points] += 1;
        if (n + 1) % 25 == 0 || n + 1 == pairs {
            let total = (n + 1) as f64;
            let mean = (0..5).map(|i| count[i] as f64 * i as f64 / 4.0).sum::<f64>() / total;
            let var = (0..5).map(|i| count[i] as f64 * (i as f64 / 4.0 - mean).powi(2)).sum::<f64>() / total;
            let elo = |p: f64| -400.0 * (1.0 / p.clamp(0.001, 0.999) - 1.0).log10();
            let wide = 1.96 * (var / total).sqrt();
            let asked = lab().asked;
            println!(
                "{} games {count:?} {:+.1} +/- {:.1}, small {:.3}",
                2 * (n + 1),
                elo(mean),
                (elo(mean + wide) - elo(mean - wide)) / 2.0,
                asked[1] as f64 / asked[0].max(1) as f64
            );
        }
    }
}

/// Twice the points of the engine with the error, which plays `side`
/// (0: moves first).
fn game(engines: &mut [Engine; 2], fen: &str, side: usize, nodes: u64, boost: Option<(u32, f64)>) -> usize {
    for e in engines.iter_mut() {
        e.new_game();
        e.set_position(fen, &[]).unwrap();
    }
    let (mut lost, mut level) = ([0; 2], 0);
    for ply in 0.. {
        // The engine to move: 1 carries the error.
        let who = (ply + side + 1) % 2;
        let pos = engines[0].pos;
        let again = engines[0].history.iter().filter(|&&h| h == pos.hash).count();
        if pos.legal_moves().len == 0 {
            return if !pos.in_check() { 1 } else { 2 * (1 - who) };
        }
        if pos.halfmove >= 100 || again >= 2 || pos.is_insufficient_material() {
            return 1;
        }
        lab().phase = if who == 1 && boost.is_none() { Phase::Act } else { Phase::Off };
        let nodes = match boost {
            Some((men, times)) if who == 1 && pos.occ().count_ones() <= men => (nodes as f64 * times) as u64,
            _ => nodes,
        };
        let r = engines[who].go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
        lost[who] = if r.score <= -600 { lost[who] + 1 } else { 0 };
        level = if ply >= 60 && r.score.abs() <= 20 { level + 1 } else { 0 };
        if lost[who] >= 3 {
            return 2 * (1 - who);
        }
        if level >= 16 {
            return 1;
        }
        for e in engines.iter_mut() {
            e.push_move(r.best);
        }
    }
    unreachable!()
}
