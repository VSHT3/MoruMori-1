//! Measurement only (SixLong): what a long search knows of a node beyond its last answer. One
//! thread. At cases drawn by lot the process is copied: one copy goes on as the engine does,
//! one takes the other way, one asks a search some plies deeper.
use crate::search::Limits;
use crate::uci::Engine;
use std::io::Write;

fn var(n: &str, d: f64) -> f64 {
    std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}
fn band(depth: i32) -> usize {
    match depth {
        ..=5 => 0,
        6..=8 => 1,
        9..=11 => 2,
        12..=15 => 3,
        _ => 4,
    }
}
pub const NODE: usize = 0;
pub const LOOK: usize = 1;
pub const TEST: usize = 2;
pub const OLD: usize = 3;
const KINDS: usize = 4;
pub const TALLY: usize = 24;

struct State {
    on: bool,
    from: u64,
    to: u64,
    want: [f64; KINDS],
    seen: [[f64; 5]; KINDS],
    since: [[u64; 5]; KINDS],
    dice: u64,
    case: u64,
    cap: u64,
    pub more: i32,
    tally: [[f64; TALLY]; 40],
}
/// Deep results of earlier searches that this one has written over: depth, score, bound.
static mut LOST: Option<std::collections::HashMap<u64, (i32, i32, u8)>> = None;
#[allow(static_mut_refs)]
pub fn lose(key: u64, depth: i32, score: i32, bound: u8) {
    if on() && bound != 0 {
        unsafe { LOST.get_or_insert_default().insert(key, (depth, score, bound)) };
    }
}
#[allow(static_mut_refs)]
pub fn lost(key: u64) -> Option<(i32, i32, u8)> {
    unsafe { LOST.as_ref()?.get(&key).copied() }
}
#[allow(static_mut_refs)]
fn forget() {
    unsafe { LOST = None };
}
pub static WITHIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static mut S: Option<Box<State>> = None;
#[allow(static_mut_refs)]
#[inline(always)]
fn s() -> &'static mut State {
    unsafe { S.as_mut().unwrap_unchecked() }
}
pub fn init() {
    let w = |n: &str| var(n, 0.0);
    unsafe {
        S = Some(Box::new(State {
            on: false,
            from: 0,
            to: 0,
            want: [w("K_NODE"), w("K_LOOK"), w("K_TEST"), w("K_OLD")],
            seen: [[0.0; 5]; KINDS],
            since: [[0; 5]; KINDS],
            dice: var("K_SEED", 1.0) as u64 ^ 0x9E37_79B9_7F4A_7C15,
            case: 0,
            cap: var("K_CAP", 3e6) as u64,
            more: var("K_MORE", 4.0) as i32,
            tally: [[0.0; TALLY]; 40],
        }))
    };
}
#[inline(always)]
pub fn on() -> bool {
    s().on
}
#[inline(always)]
pub fn tally(depth: i32, k: usize, v: f64) {
    let s = s();
    if s.on {
        s.tally[depth.clamp(0, 39) as usize][k] += v;
    }
}
unsafe extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(status: i32) -> !;
}
/// Whether this case is asked: about `want` a band over the stretch.
#[inline(always)]
pub fn ask(kind: usize, depth: i32, nodes: u64, share: f64, work: i32) -> bool {
    let s = s();
    if !s.on || s.want[kind] == 0.0 {
        return false;
    }
    let b = band(depth);
    // Drawn the oftener the more nodes the case took the last time.
    let weight = (0.85 * if work > 0 { work as f64 } else { (0.5 * depth as f64).min(8.0) }).exp2();
    s.seen[kind][b] += weight;
    if nodes < s.from || nodes >= s.to {
        return false;
    }
    let rate = s.seen[kind][b] / nodes as f64;
    let expected = rate * (s.to - s.from) as f64;
    let want = weight * share * s.want[kind] * [0.5, 1.0, 1.0, 1.0, 0.4][b];
    let chance = (want / expected.max(1.0)).min(1.0);
    s.dice = s.dice.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut x = s.dice;
    x = (x ^ x >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ x >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    if ((x ^ x >> 31) >> 11) as f64 / (1u64 << 53) as f64 >= chance {
        return false;
    }
    s.case += 1;
    s.since[kind][b] += 1;
    print!("A {} {kind} {depth} {:.4}", s.case, 1.0 / chance);
    true
}
pub fn facts(f: &[i32]) {
    for x in f {
        print!(" {x}");
    }
    println!();
}
/// True in a copy of the process, false in the original once the copy has ended.
pub fn copy() -> bool {
    let _ = std::io::stdout().flush();
    unsafe {
        let pid = fork();
        assert!(pid >= 0);
        if pid > 0 {
            waitpid(pid, std::ptr::null_mut(), 0);
            return false;
        }
    }
    s().on = false;
    true
}
pub fn cap() -> u64 {
    s().cap
}
pub fn more() -> i32 {
    s().more
}
pub fn tell(who: char, score: i32, nodes: u64, stopped: bool) -> ! {
    println!("{who} {} {score} {nodes} {}", s().case, stopped as u8);
    let _ = std::io::stdout().flush();
    unsafe { _exit(0) }
}

/// long FILE FIRST COUNT NODES
pub fn run(args: &[String]) {
    let n = |i: usize, d: u64| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    set();
    let text = std::fs::read_to_string(&args[0]).unwrap();
    init();
    let mut e = Engine::new(var("K_HASH", 64.0) as usize, 1);
    let nodes = n(3, 1_000_000);
    for (i, line) in text.lines().enumerate().skip(n(1, 0) as usize).take(n(2, 1) as usize) {
        warm(&mut e, line, nodes);
        init();
        forget();
        let st = s();
        (st.on, st.from, st.to) = (true, nodes / 5, nodes);
        st.dice ^= (i as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
        println!("P {i}");
        let r = e.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
        s().on = false;
        println!("E {i} depth {} best {} score {}", r.depth, r.best.to_uci(), r.score);
        for (d, t) in s().tally.iter().enumerate().filter(|(_, t)| t.iter().any(|&x| x != 0.0)) {
            println!("T {d} {}", t.map(|x| format!("{x:.0}")).join(" "));
        }
    }
}
fn set() {
    #[cfg(feature = "tune")]
    for w in std::env::var("K_SET").unwrap_or_default().split(',').filter_map(|w| w.split_once('=')) {
        crate::params::LIST.iter().find(|p| p.name == w.0).expect(w.0).value.store(w.1.parse().unwrap(), std::sync::atomic::Ordering::Relaxed);
        crate::search::init_tables();
    }
}
/// "FEN|moves": the searches before are those of our side in the game, as many nodes each.
fn warm(e: &mut Engine, line: &str, nodes: u64) {
    let (fen, moves) = line.split_once('|').unwrap_or((line, ""));
    let moves: Vec<&str> = moves.split_whitespace().collect();
    e.new_game();
    let first = moves.len().saturating_sub(2 * var("K_WARM", 9.0) as usize);
    for k in (first..moves.len()).step_by(2) {
        e.set_position(fen, &moves[..k]).unwrap();
        e.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
    }
    e.set_position(fen, &moves).unwrap();
}

/// tree FILE FIRST COUNT NODES "a=1;b=1,c=2": for each set, from the same warm tables of the engine
/// as it is but for the set: nodes, depth and move at NODES, and the nodes at which the depth
/// that the plain engine reached was done.
pub fn tree(args: &[String]) {
    let n = |i: usize, d: u64| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let text = std::fs::read_to_string(&args[0]).unwrap();
    let nodes = n(3, 1_000_000);
    init();
    #[cfg(feature = "tune")]
    for (i, line) in text.lines().enumerate().skip(n(1, 0) as usize).take(n(2, 1) as usize) {
        let mut e = Engine::new(var("K_HASH", 64.0) as usize, 1);
        let mut goal = 0;
        for (k, set) in args[4].split(';').enumerate() {
            use std::sync::atomic::Ordering::Relaxed;
            for p in crate::params::LIST {
                p.value.store(p.default, Relaxed);
            }
            for w in set.split(',').filter_map(|w| w.split_once('=')) {
                crate::params::LIST.iter().find(|p| p.name == w.0).expect(w.0).value.store(w.1.parse().unwrap(), Relaxed);
            }
            crate::search::init_tables();
            warm(&mut e, line, nodes);
            if k == 0 {
                let r = e.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
                goal = r.depth;
                println!("D {i} {k} {goal} {} {} {} {}", r.depth, done(), r.best.to_uci(), r.score);
                continue;
            }
            let r = e.go_sync(Limits { nodes: Some(nodes * 4), depth: Some(goal), silent: true, ..Limits::default() });
            println!("D {i} {k} {goal} {} {} {} {}", r.depth, done(), r.best.to_uci(), r.score);
        }
    }
    let _ = (text, nodes);
}

static DONE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// An iteration has ended after so many nodes.
pub fn finished(nodes: u64) {
    DONE.store(nodes, std::sync::atomic::Ordering::Relaxed);
}
fn done() -> u64 {
    DONE.load(std::sync::atomic::Ordering::Relaxed)
}
