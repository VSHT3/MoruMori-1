//! Private lab of AlphaMind: what is a look worth on the main line once alpha stands?
//! Copies of the process (fork) take one decision otherwise and go on.
use crate::types::*;
use std::collections::BTreeMap;
use std::io::Write;

unsafe extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(status: i32) -> !;
    fn pipe(fds: *mut i32) -> i32;
    fn read(fd: i32, at: *mut u8, n: usize) -> isize;
    fn write(fd: i32, at: *const u8, n: usize) -> isize;
    fn close(fd: i32) -> i32;
    fn prctl(what: i32, a: u64, b: u64, c: u64, d: u64) -> i32;
}

pub struct State {
    pub on: bool,
    pub copy: bool,
    /// What the copy says at the end of its search.
    tag: String,
    dice: u64,
    case: u64,
    i: usize,
    pub mood: u8,
    pub rival: bool,
    behind: [(u32, u64, u64); 2],
    table: BTreeMap<[i32; 5], [f64; 5]>,
    look: f64,
    rise: f64,
    vain: f64,
    least: i32,
    deny: bool,
    elsewhere: f64,
    budget: f64,
}

impl State {
    /// The later in the search the oftener: a copy then costs less and its question is a real one.
    fn far(&self, nodes: u64) -> f64 {
        (nodes as f64 / self.budget).clamp(0.01, 1.0)
    }
}

static mut S: Option<State> = None;

#[allow(static_mut_refs)]
pub fn s() -> &'static mut State {
    unsafe { S.get_or_insert_with(|| State {
        on: false, copy: false, tag: String::new(), dice: 1, case: 0, i: 0, mood: 0, rival: false,
        behind: [(0, 0, 0); 2], table: BTreeMap::new(), look: var("L_LOOK", 1.0), rise: var("L_RISE", 1.0), vain: var("L_VAIN", 0.01), budget: 1.0, least: var("L_MIN", 0.0) as i32, deny: var("L_DENY", 0.0) != 0.0, elsewhere: var("L_OFF", 0.03),
    }) }
}

fn var(name: &str, usual: f64) -> f64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(usual)
}

fn drawn(s: &mut State, chance: f64) -> bool {
    s.dice = s.dice.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut x = s.dice;
    x = (x ^ x >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ x >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    (((x ^ x >> 31) >> 11) as f64 / (1u64 << 53) as f64) < chance
}

/// Zero in the copy; the original gets one and the copy's exit code once it has ended.
fn copy() -> i32 {
    let _ = std::io::stdout().flush();
    unsafe {
        let pid = fork();
        assert!(pid >= 0);
        if pid > 0 {
            let mut code = 0;
            waitpid(pid, &mut code, 0);
            return 1 + (code >> 8 & 255);
        }
    }
    s().copy = true;
    0
}

fn end(line: String, code: i32) -> ! {
    println!("{line}");
    let _ = std::io::stdout().flush();
    unsafe { _exit(code) }
}

#[derive(Clone, Copy)]
pub struct Look {
    pub id: u64,
    pub shift: i32,
    pub deny: bool,
    weight: f64,
    fd: i32,
    pid: i32,
}
pub const NONE: Look = Look { id: 0, shift: 0, deny: false, weight: 0.0, fd: -1, pid: 0 };

fn chance(depth: i32) -> f64 {
    0.004 * 1.45f64.powi(depth.min(13))
}

/// Before a later look at a main-line node.
pub fn before(depth: i32, seen: usize, nodes: u64, off: bool) -> Look {
    let s = s();
    if !s.on || s.copy || depth < s.least {
        return NONE;
    }
    let c = (chance(depth) * s.look * if off { s.elsewhere } else { 1.0 } * if seen <= 5 { 2.0 } else { 1.0 } * s.far(nodes)).min(0.5);
    if !drawn(s, c) {
        return NONE;
    }
    s.case += 1;
    let id = s.case;
    let me = Look { id, weight: 1.0 / c, ..NONE };
    let mut says = [0; 4];
    for (k, shift) in [-2, -1, 0, 1].into_iter().enumerate() {
        match copy() {
            0 => return Look { shift: if shift == 0 { 10 } else { shift }, ..me },
            code => says[k] = code,
        }
    }
    // Where they disagree four plies more decide.
    if says.iter().any(|&x| x != says[0]) {
        for shift in [4, 5] {
            if copy() == 0 {
                return Look { shift, ..me };
            }
        }
    }
    if !s.deny {
        return me;
    }
    let _ = std::io::stdout().flush();
    unsafe {
        let mut fds = [0i32; 2];
        assert!(pipe(fds.as_mut_ptr()) == 0);
        let pid = fork();
        assert!(pid >= 0);
        if pid == 0 {
            close(fds[1]);
            let mut b = 0u8;
            if read(fds[0], &mut b, 1) != 1 || b != 1 {
                _exit(0);
            }
            close(fds[0]);
            let s = crate::lab::s();
            s.copy = true;
            s.tag = format!("D {} {id}", s.i);
            return Look { deny: true, ..me };
        }
        close(fds[0]);
        Look { fd: fds[1], pid, ..me }
    }
}

/// A copy with another depth has its answer.
pub fn tell(l: &Look, yes: bool, nodes: u64, stopped: bool) -> ! {
    end(format!("S {} {} {} {} {nodes} {}", s().i, l.id, l.shift, yes as u8, stopped as u8), yes as i32)
}

pub struct Facts {
    pub ply: usize,
    pub depth: i32,
    pub seen: usize,
    pub raised: i32,
    pub new_depth: i32,
    pub nodes: u64,
    pub root_depth: i32,
    pub quiet: bool,
    /// How far the best move so far lies below alpha, and the plies the first look is spared.
    pub short: i32,
    pub spared: i32,
    /// Not on the main line.
    pub off: bool,
    pub cut: bool,
}

impl Facts {
    fn say(&self) -> String {
        let s = s();
        format!("{} {} {} {} {} {} {} {} {} {} {} {}", self.ply, self.depth, self.seen, self.raised, self.new_depth, self.nodes, self.root_depth, if self.off { 2 + self.cut as u8 } else { s.rival as u8 }, s.mood, self.quiet as u8, self.short.clamp(0, 999), self.spared)
    }
}

/// After it: `rose` is the final word, `scout` its nodes before the full window.
#[allow(clippy::too_many_arguments)]
pub fn after(l: &Look, f: &Facts, rival: bool, first: bool, rose: bool, gain: i32, scout: u64, all: u64, stopped: bool) {
    let s = s();
    if !s.on || s.copy {
        return;
    }
    let band = match f.seen { 0..=2 => 2, 3..=5 => 3, 6..=10 => 6, _ => 11 };
    let e = s.table.entry([if f.off { 30 + f.cut as i32 } else { f.ply.min(20) as i32 }, f.depth, band, f.raised.min(3), rival as i32]).or_default();
    e[0] += 1.0;
    e[1] += scout as f64;
    e[2] += all as f64;
    e[3] += rose as i32 as f64;
    e[4] += if rose { gain.min(300) as f64 } else { 0.0 };
    if l.id == 0 {
        return;
    }
    let vain = s.vain;
    let go = !stopped && (rose || drawn(s, vain));
    unsafe {
        let b = go as u8;
        println!("L {} {} {:.4} {} {} {} {gain} {scout} {all} {} {}", s.i, l.id, l.weight, f.say(), first as u8, rose as u8, go as u8, stopped as u8);
        let _ = std::io::stdout().flush();
        if l.pid != 0 {
            write(l.fd, &b, 1);
            close(l.fd);
            waitpid(l.pid, std::ptr::null_mut(), 0);
        }
    }
}

/// A move has just raised alpha at a main-line node. In a copy: so many plies deeper, and
/// whether the answer counts (else it is only told).
pub fn rise(f: &Facts, gain: i32) -> (i32, bool, u64) {
    let s = s();
    if !s.on || s.copy || f.depth < 3 {
        return (0, false, 0);
    }
    let c = (chance(f.depth) * s.rise * if f.seen == 1 { 0.5 } else { 4.0 } * s.far(f.nodes)).min(1.0);
    if !drawn(s, c) {
        return (0, false, 0);
    }
    s.case += 1;
    let id = s.case;
    println!("V {} {id} {:.4} {} {gain}", s.i, 1.0 / c, f.say());
    let mut fell = [false; 5];
    for k in [1, 2, 4] {
        match copy() {
            0 => return (k, false, id),
            code => fell[k as usize] = code == 2,
        }
    }
    for k in [1, 2] {
        if !fell[k as usize] && !drawn(s, 0.06) {
            continue;
        }
        if copy() == 0 {
            crate::lab::s().tag = format!("W {} {id} {k} {}", crate::lab::s().i, fell[k as usize] as u8);
            return (k, true, id);
        }
    }
    (0, false, 0)
}

pub fn checked(id: u64, k: i32, yes: bool, v: i32, stands: i32, nodes: u64, stopped: bool) -> ! {
    end(format!("C {} {id} {k} {} {v} {stands} {nodes} {}", s().i, yes as u8, stopped as u8), !yes as i32 * !stopped as i32)
}

/// Alpha stands at a main-line node (`from`: 0 with the root, 1 without).
pub fn stands(ply: usize, nodes: u64) {
    let s = s();
    for k in 0..=(ply > 0) as usize {
        if s.behind[k].0 == 0 {
            s.behind[k].1 = nodes;
        }
        s.behind[k].0 += 1;
    }
}
pub fn leaves(ply: usize, nodes: u64) {
    let s = s();
    for k in 0..=(ply > 0) as usize {
        s.behind[k].0 -= 1;
        if s.behind[k].0 == 0 {
            s.behind[k].2 += nodes - s.behind[k].1;
        }
    }
}

/// The end of a search.
pub fn over(best: Move, score: i32, depth: i32, nodes: u64) {
    let s = s();
    if s.copy {
        end(format!("{} {} {score} {depth} {nodes}", s.tag, best.to_uci()), 0);
    }
    if !s.on {
        return;
    }
    for b in &mut s.behind {
        if b.0 > 0 {
            b.2 += nodes - b.1;
        }
    }
    println!("E {} {} {score} {depth} {nodes} {} {}", s.i, best.to_uci(), s.behind[0].2, s.behind[1].2);
    for (k, v) in &s.table {
        println!("T {} {} {}", s.i, k.map(|x| x.to_string()).join(" "), v.map(|x| x.to_string()).join(" "));
    }
}

pub fn run(args: &[String]) {
    use crate::{search::Limits, uci::Engine};
    let n = |i: usize, d: u64| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let text = std::fs::read_to_string(&args[1]).unwrap();
    // No huge pages: a copy would copy two megabytes for every write.
    assert!(args[0] == "judge" || unsafe { prctl(41, 1, 0, 0, 0) } == 0);
    #[cfg(feature = "tune")]
    for w in std::env::var("L_SET").unwrap_or_default().split(',').filter_map(|w| w.split_once('=')) {
        assert!(crate::params::set(w.0, w.1.parse().unwrap()), "{}", w.0);
    }
    #[cfg(feature = "tune")]
    crate::search::init_tables();
    let mut e = Engine::new(var("L_HASH", 64.0) as usize, 1);
    let lines: Vec<&str> = text.lines().collect();
    let board = |i: usize| {
        let mut p = lines[i].split('|');
        let (fen, at, moves) = (p.next().unwrap(), p.next().unwrap().parse::<usize>().unwrap(), p.next().unwrap());
        (fen, at, moves.split_whitespace().collect::<Vec<_>>())
    };
    if args[0] == "judge" {
        // FILE JOBS FIRST STEP NODES; a job: stretch move
        let jobs = std::fs::read_to_string(&args[2]).unwrap();
        for j in jobs.lines().skip(n(3, 0) as usize).step_by(n(4, 1) as usize) {
            let p: Vec<&str> = j.split(' ').collect();
            let (i, t, m) = (p[0], p[1].parse::<usize>().unwrap(), p[2]);
            let (fen, at, moves) = board(i.parse().unwrap());
            e.new_game();
            e.set_position(fen, &moves[..at + 2 * t]).unwrap();
            let only = vec![e.pos.parse_move(m).unwrap()];
            let r = e.go_sync(Limits { nodes: Some(n(5, 3_000_000)), silent: true, searchmoves: only, ..Limits::default() });
            println!("J {i} {t} {m} {} {}", r.score, r.depth);
            let _ = std::io::stdout().flush();
        }
        return;
    }
    // count FILE FIRST STEP END NODES
    for i in (n(2, 0) as usize..lines.len().min(n(4, 1) as usize)).step_by(n(3, 1) as usize) {
        let (fen, at, moves) = board(i);
        if at + 6 > moves.len() {
            continue;
        }
        e.new_game();
        for k in 0..4 {
            e.set_position(fen, &moves[..at + 2 * k]).unwrap();
            let s = s();
            s.on = k == 3;
            s.i = i;
            s.dice = i as u64 * 7919 + var("L_SEED", 0.0) as u64;
            s.behind = [(0, 0, 0); 2];
            s.table.clear();
            s.budget = n(5, 400_000) as f64;
            e.go_sync(Limits { nodes: Some(n(5, 400_000)), silent: true, ..Limits::default() });
        }
        let _ = std::io::stdout().flush();
    }
}
