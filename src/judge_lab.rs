//! Which evaluations only decide on which side of a bar a node lies, and what
//! it would save not to ask the network for them (`--features judge-lab`, for
//! measuring only).
//!
//!     MoruMori-1 judgelab record <positions> <nodes> <out> [positions with hidden layers]
//!     MoruMori-1 judgelab replay <positions> <nodes> <tape> <flags>
//!
//! `record` searches as always and writes one `Rec` for each evaluation, its
//! raw values as a tape and, for the first positions, the activations of the
//! layers behind the products. `replay` searches the same trees again with
//! the values from the tape, asking the network only where `flags` says so:
//! what it costs less is what skipping the others saves, with every update
//! that a later evaluation has to make up for.

use crate::position::{Position, SEE_VALUE};
use crate::search::Limits;
use crate::types::*;
use crate::uci::Engine;
use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::io::Write;

/// No record.
pub const NONE: u32 = u32::MAX;

/// What became of the node an evaluation was made for.
pub const CUT: u8 = 1; // reverse futility
pub const STOOD: u8 = 2; // standing pat at or above beta
pub const RAZORED: u8 = 3;
pub const HASHED: u8 = 4; // a hash score far off, after the evaluation
pub const WENT_ON: u8 = 5; // the main search went on to moves or a null move
pub const TOOK: u8 = 6; // quiescence searched a capture
pub const LEAF: u8 = 7; // quiescence found nothing worth searching

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Rec {
    /// The record of the parent's evaluation, if this visit of it asked.
    pub parent: u32,
    /// The visit of the parent node.
    pub visit: u32,
    pub raw: i16,
    /// Faded and corrected.
    pub own: i16,
    /// What the node compared with its bars, after leaning and the hash score.
    pub used: i16,
    /// What the network said two plies and one ply before (from the table too).
    pub two: i16,
    pub one: i16,
    pub alpha: i16,
    pub beta: i16,
    /// Above the bar (cuts), of a node that was asked for one.
    pub over: i16,
    /// Below the bar (razoring; the nearest capture left out in quiescence).
    pub under: i16,
    /// The dearest man of the mover's that something cheaper attacks and that
    /// stays where it is, and how many.
    pub hangs: i16,
    pub mv: u16,
    pub piece: u8,
    pub victim: u8,
    pub hanging: u8,
    /// 1 the man fled, 2 went where something cheaper hits it, 4 loses the
    /// exchange, 8 attacks a dearer one, 16 took back, 32 promoted.
    pub looks: u8,
    pub depth: i8,
    /// 0 quiescence, 1 search, 2 asked early by the parent, 9 anything else.
    pub kind: u8,
    pub fate: u8,
    /// The furthest-reaching fate of a later visit by the same parent.
    pub again: u8,
    /// 1 principal variation, 2 once on it, 4 expected to cut, 8 asked for
    /// reverse futility, 16 the hash table held a move or bound.
    pub flags: u8,
    pub men: u8,
    pub ply: u8,
    pub halfmove: u8,
    /// Views that later evaluations started from.
    pub base: u8,
    /// Later visits that found the value in the hash table.
    pub reused: u8,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Phase {
    Off,
    Record,
    Replay,
    Watch,
}

pub struct Lab {
    pub phase: Phase,
    pub tape: Vec<i16>,
    pub skip: Vec<u8>,
    pub at: usize,
    pub recs: Vec<Rec>,
    pub hidden: Vec<[u8; 64]>,
    pub keep_hidden: bool,
    /// The activations of the last evaluation.
    pub last: [u8; 64],
    keys: HashMap<u64, u32>,
    /// By ply: the record of the evaluation there, the visit and the raw
    /// value of the node, and the move that led to it.
    cur: [u32; MAX_PLY + 8],
    visit: [u32; MAX_PLY + 8],
    raw: [i32; MAX_PLY + 8],
    made: [Rec; MAX_PLY + 8],
    visits: u32,
    /// Quiescence at this ply is part of a node of the main search, no visit.
    pub mute: usize,
    /// Who asks next (`Rec::kind`).
    pub kind: u8,
    /// Nodes that found their evaluation in the table.
    pub hits: u64,
    /// Nodes cut on a guess that the network would cut too, that it would
    /// not, and other cuts, by depth: how many, and how many of them more than
    /// 60 below the bar.
    pub cuts: [[[u64; 2]; 32]; 3],
    pub samples: Vec<String>,
    draw: u64,
    asked: u64,
    /// Only count what the guesses would do.
    pub shadow: bool,
    /// Sum of the misses of the guesses that cut, and of their sizes.
    miss: [i64; 2],
}

struct Global(UnsafeCell<Option<Lab>>);
unsafe impl Sync for Global {}
static LAB: Global = Global(UnsafeCell::new(None));

/// One search thread at a time.
#[allow(clippy::mut_from_ref)]
#[inline(always)]
pub fn lab() -> &'static mut Lab {
    unsafe {
        (*LAB.0.get()).get_or_insert_with(|| Lab {
            phase: Phase::Off,
            tape: Vec::new(),
            skip: Vec::new(),
            at: 0,
            recs: Vec::new(),
            hidden: Vec::new(),
            keep_hidden: false,
            last: [0; 64],
            keys: HashMap::new(),
            cur: [NONE; MAX_PLY + 8],
            visit: [0; MAX_PLY + 8],
            raw: [NO_SCORE; MAX_PLY + 8],
            made: [Rec::default(); MAX_PLY + 8],
            visits: 0,
            mute: usize::MAX,
            kind: 9,
            hits: 0,
            cuts: [[[0; 2]; 32]; 3],
            samples: Vec::new(),
            asked: 0,
            shadow: false,
            draw: 88172645463325252,
            miss: [0; 2],
        })
    }
}

const ABSENT: i16 = i16::MIN;

fn short(x: i32) -> i16 {
    if x == NO_SCORE { ABSENT } else { x.clamp(-32000, 32000) as i16 }
}

impl Lab {
    fn on(&self) -> bool {
        self.phase == Phase::Record
    }

    /// `mv` was made in `pos` at `ply`: what the parent knows of it.
    pub fn made(&mut self, pos: &Position, mv: Move, ply: usize, last: Move, threatened: u64, cheaper: bool, dearer: bool) {
        if !self.on() {
            return;
        }
        self.cur[ply + 1] = NONE;
        let piece = pos.piece_on(mv.from());
        let from = bit(mv.from());
        let left = threatened & !from;
        let hangs = (0..6).filter(|&t| pos.pieces[t] & left != 0).map(|t| SEE_VALUE[t]).max().unwrap_or(0);
        let looks = (threatened & from != 0) as u8
            | (cheaper as u8) << 1
            | (!pos.see_ge(mv, 0) as u8) << 2
            | (dearer as u8) << 3
            | ((!last.is_none() && mv.is_capture() && mv.to() == last.to()) as u8) << 4
            | (mv.is_promo() as u8) << 5;
        self.made[ply + 1] = Rec {
            mv: (mv.from() | mv.to() << 6) as u16,
            piece: piece as u8,
            victim: if mv.is_en_passant() {
                PAWN as u8
            } else if mv.is_capture() {
                (pos.piece_on(mv.to()) % 6) as u8
            } else {
                6
            },
            hangs: hangs as i16,
            hanging: left.count_ones() as u8,
            looks,
            ..Rec::default()
        };
    }

    pub fn watched(&mut self, class: usize, pos: &Position, beta: i32, depth: i32, over: i32, off: i32) {
        if self.phase != Phase::Watch {
            return;
        }
        let c = &mut self.cuts[class][depth.clamp(0, 31) as usize];
        c[0] += 1;
        c[1] += (over < -60) as u64;
        if class < 2 {
            self.miss = [self.miss[0] + off as i64, self.miss[1] + off.abs() as i64];
        }
        self.draw ^= self.draw << 13;
        self.draw ^= self.draw >> 7;
        self.draw ^= self.draw << 17;
        let often = match (class, depth) {
            (1, 0..=1) => 8,
            (1, _) => 1,
            (_, 0..=1) => 1024,
            (_, 2..=3) => 128,
            (_, 4..=5) => 16,
            _ => 4,
        };
        if self.draw % often == 0 {
            self.samples.push(format!("{class} {depth} {beta} {over} {off} {}", pos.fen()));
        }
    }

    pub fn passed(&mut self, ply: usize) {
        self.cur[ply + 1] = NONE;
        self.made[ply + 1] = Rec { piece: 12, victim: 6, ..Rec::default() };
    }

    /// The network said `raw` of `pos` at `ply`.
    pub fn evaluated(&mut self, pos: &Position, ply: usize, raw: i32, kind: u8) {
        self.asked += 1;
        if !self.on() {
            return;
        }
        let before = |back: usize| if ply >= back { short(self.raw[ply - back]) } else { ABSENT };
        let n = self.recs.len() as u32;
        self.recs.push(Rec {
            parent: if ply > 0 { self.cur[ply - 1] } else { NONE },
            visit: if ply > 0 { self.visit[ply - 1] } else { 0 },
            raw: short(raw),
            one: before(1),
            two: before(2),
            kind,
            men: pos.occ().count_ones() as u8,
            ply: ply as u8,
            halfmove: pos.halfmove as u8,
            over: ABSENT,
            under: ABSENT,
            ..self.made[ply]
        });
        self.tape.push(raw as i16);
        if self.keep_hidden {
            self.hidden.push(self.last);
        }
        self.cur[ply] = n;
        self.keys.insert(pos.table_key(), n);
    }

    /// An evaluation at a later ply started from this one.
    pub fn based(&mut self, ply: usize, persp: usize) {
        if self.on() && self.cur[ply] != NONE {
            self.recs[self.cur[ply] as usize].base |= 1 << persp;
        }
    }

    /// A node knows its evaluation: `raw`, `own` corrected.
    #[allow(clippy::too_many_arguments)]
    pub fn enter(&mut self, pos: &Position, ply: usize, raw: i32, own: i32, used: i32, alpha: i32, beta: i32, depth: i32, flags: u8) {
        if !self.on() || self.mute == ply {
            return;
        }
        self.visits += 1;
        self.visit[ply] = self.visits;
        self.raw[ply] = raw;
        if raw == NO_SCORE {
            self.cur[ply] = NONE;
            return;
        }
        if self.cur[ply] == NONE {
            self.hits += 1;
            if let Some(&n) = self.keys.get(&pos.table_key()) {
                let r = &mut self.recs[n as usize];
                r.reused = r.reused.saturating_add(1);
            }
            return;
        }
        let r = &mut self.recs[self.cur[ply] as usize];
        if r.fate == 0 {
            (r.own, r.used, r.alpha, r.beta) = (short(own), short(used), short(alpha), short(beta));
            (r.depth, r.flags) = (depth.clamp(-1, 127) as i8, flags);
        }
    }

    /// How far above (`side` 0) or below (1) the bar the node lay.
    pub fn bar(&mut self, ply: usize, side: usize, by: i32) {
        if !self.on() || self.mute == ply || self.cur[ply] == NONE {
            return;
        }
        let r = &mut self.recs[self.cur[ply] as usize];
        if r.fate == 0 {
            if side == 0 {
                r.over = short(by);
                r.flags |= 8;
            } else {
                r.under = short(by);
            }
        }
    }

    pub fn fate(&mut self, ply: usize, fate: u8) {
        if !self.on() || self.mute == ply || self.cur[ply] == NONE {
            return;
        }
        let r = &mut self.recs[self.cur[ply] as usize];
        if r.fate == 0 {
            r.fate = fate;
        } else if fate == WENT_ON || fate == TOOK || r.again == 0 {
            r.again = fate;
        }
    }
}

fn bytes<T: Copy>(v: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), std::mem::size_of_val(v)) }
}

pub fn run(args: &[String]) {
    let text = std::fs::read_to_string(&args[1]).unwrap();
    let nodes: u64 = args[2].parse().unwrap();
    let record = args[0] == "record";
    // Values for a tuning build: "f_j_guess=1,j_errors=24".
    #[cfg(feature = "tune")]
    for pair in std::env::var("JUDGE").unwrap_or_default().split(',').filter(|p| !p.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap();
        assert!(crate::params::set(name, value.parse().unwrap()), "{name}");
    }
    if args[0] == "judge" {
        return verdicts(args);
    }
    if args[0] == "depth" {
        return depths(&text, nodes as i32);
    }
    if args[0] == "watch" {
        return watch(&text, nodes, &args[3]);
    }
    let mut out = Vec::new();
    let mut with_hidden = 0;
    if record {
        out = ["rec", "tape", "hid", "ends"].map(|e| std::io::BufWriter::new(std::fs::File::create(format!("{}.{e}", args[3])).unwrap())).into();
        with_hidden = args.get(4).map_or(0, |n| n.parse().unwrap());
    } else {
        lab().tape = std::fs::read(&args[3]).unwrap().chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        lab().skip = if args[4] == "all" { vec![1; lab().tape.len()] } else if args[4] == "no" { vec![0; lab().tape.len()] } else { std::fs::read(&args[4]).unwrap() };
        assert_eq!(lab().tape.len(), lab().skip.len());
    }
    lab().phase = if record { Phase::Record } else { Phase::Replay };
    let mut engine = Engine::new(64, 1);
    let (mut total, mut n) = (0, 0usize);
    for (i, line) in text.lines().enumerate() {
        let line = line.trim_start_matches("position fen ").to_string();
        let (fen, moves) = line.split_once(" moves ").unwrap_or((&line, ""));
        let moves: Vec<&str> = moves.split_whitespace().collect();
        lab().keep_hidden = i < with_hidden;
        engine.new_game();
        engine.set_position(fen, &moves).unwrap();
        total += engine.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() }).nodes;
        if record {
            // Indices are counted within a position.
            let l = lab();
            n += l.recs.len();
            out[0].write_all(bytes(&l.recs)).unwrap();
            out[1].write_all(bytes(&l.tape)).unwrap();
            out[2].write_all(bytes(&l.hidden)).unwrap();
            writeln!(out[3], "{} {}", l.recs.len(), l.hits).unwrap();
            l.recs.clear();
            l.tape.clear();
            l.hidden.clear();
            l.keys.clear();
            l.cur = [NONE; MAX_PLY + 8];
            l.hits = 0;
        }
    }
    if !record {
        n = lab().at;
        assert_eq!(n, lab().tape.len(), "another tree");
    }
    println!("{total} nodes, {n} evaluations, record {} bytes", std::mem::size_of::<Rec>());
}

/// Search with the rules as they are set, and tell how the guesses did.
fn watch(text: &str, nodes: u64, out: &str) {
    lab().phase = Phase::Watch;
    lab().shadow = std::env::var("SHADOW").is_ok();
    let mut engine = Engine::new(64, 1);
    let mut total = 0;
    for line in text.lines() {
        let line = line.trim_start_matches("position fen ").to_string();
        let (fen, moves) = line.split_once(" moves ").unwrap_or((&line, ""));
        let moves: Vec<&str> = moves.split_whitespace().collect();
        engine.new_game();
        engine.set_position(fen, &moves).unwrap();
        total += engine.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() }).nodes;
    }
    let l = lab();
    std::fs::write(out, l.samples.join("\n")).unwrap();
    let sum = |k: usize| l.cuts[k].iter().map(|c| c[0]).sum::<u64>();
    let guessed = sum(0) + sum(1);
    println!("{total} nodes, asked {:.4} a node, guessed {:.4} a node, wrong side {:.3}%, off {:.1} +/- {:.1}", l.asked as f64 / total as f64, guessed as f64 / total as f64, 100.0 * sum(1) as f64 / guessed.max(1) as f64, l.miss[0] as f64 / guessed.max(1) as f64, l.miss[1] as f64 / guessed.max(1) as f64);
    for d in 0..32 {
        let [a, b, c] = [0, 1, 2].map(|k| l.cuts[k][d]);
        if a[0] + b[0] + c[0] > 0 {
            println!("depth {d:2}: guessed right {:8} wrong {:6} (60 below {:5}), cuts without a guess {:8}", a[0], b[0], b[1], c[0]);
        }
    }
}

/// A deeper judge for the samples of `watch`: lines "class depth beta over
/// off fen" get the score of a search on its own, `more` plies deeper and
/// at least 8 deep.
pub fn verdicts(args: &[String]) {
    let more: i32 = args[2].parse().unwrap();
    let (part, parts): (usize, usize) = (args[3].parse().unwrap(), args[4].parse().unwrap());
    let mut engine = Engine::new(2, 1);
    for line in std::fs::read_to_string(&args[1]).unwrap().lines().skip(part).step_by(parts) {
        let f: Vec<&str> = line.splitn(6, ' ').collect();
        let depth: i32 = f[1].parse().unwrap();
        engine.new_game();
        engine.set_position(f[5], &[]).unwrap();
        let limits = Limits { depth: Some((depth + more).max(8)), nodes: Some(3_000_000), silent: true, ..Limits::default() };
        println!("{} {} {} {} {} {}", f[0], f[1], f[2], f[3], f[4], engine.go_sync(limits).score);
    }
}

/// Nodes, score and move of every position at one depth.
fn depths(text: &str, depth: i32) {
    let mut engine = Engine::new(64, 1);
    for line in text.lines() {
        let line = line.trim_start_matches("position fen ").to_string();
        let (fen, moves) = line.split_once(" moves ").unwrap_or((&line, ""));
        let moves: Vec<&str> = moves.split_whitespace().collect();
        engine.new_game();
        engine.set_position(fen, &moves).unwrap();
        let r = engine.go_sync(Limits { depth: Some(depth), nodes: Some(5_000_000), silent: true, ..Limits::default() });
        println!("{} {} {}", r.nodes, r.score, r.best.to_uci());
    }
}
