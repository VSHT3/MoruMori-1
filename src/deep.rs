//! Measurement only (DeepSearch): what each rule of the search is worth by the plies left
//! and by the nodes spent so far. One thread. At decisions drawn by lot the process is
//! copied; one copy takes the decision the other way, one asks a search four plies deeper.
use crate::search::Limits;
use crate::uci::Engine;
use std::io::Write;

pub fn var(n: &str, d: f64) -> f64 {
    std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

/// Stretches of a search in which cases are drawn: from, to.
pub const STAGES: [(u64, u64); 5] =
    [(10_000, 20_000), (50_000, 100_000), (250_000, 500_000), (1_000_000, 2_000_000), (4_000_000, 8_000_000)];
/// Counters are kept apart up to each of these.
pub const MARKS: [u64; 6] = [20_000, 100_000, 500_000, 2_000_000, 8_000_000, u64::MAX];

pub const BANDS: usize = 9;
pub fn band(depth: i32) -> usize {
    match depth {
        ..=3 => 0,
        4..=6 => 1,
        7..=9 => 2,
        10..=12 => 3,
        13..=15 => 4,
        16..=18 => 5,
        19..=21 => 6,
        22..=25 => 7,
        _ => 8,
    }
}

/// The rules asked.
pub mod rule {
    pub const RFP: usize = 1;
    pub const NULL: usize = 2;
    pub const PROB: usize = 3;
    pub const MULTI: usize = 4;
    pub const HASH: usize = 5;
    pub const CALM: usize = 6;
    pub const BLIND: usize = 7;
    pub const TEST: usize = 8;
    pub const COUNT: usize = 9;
    pub const FUT: usize = 10;
    pub const HIST: usize = 11;
    pub const SEE: usize = 12;
    pub const CFUT: usize = 13;
    pub const CSEE: usize = 14;
    pub const LOOK: usize = 15;
    pub const PASS: usize = 16;
    pub const FIRST: usize = 17;
}
pub const RULES: usize = 18;

/// Who asked for a subtree.
pub mod by {
    pub const FIRST: usize = 0;
    pub const LOOK: usize = 1;
    pub const SECOND: usize = 2;
    pub const PLAIN: usize = 3;
    pub const PV: usize = 4;
    pub const TEST: usize = 5;
    pub const NULL: usize = 6;
    pub const CHECK: usize = 7;
    pub const PROB: usize = 8;
    pub const LONG: usize = 9;
}
pub const BY: usize = 10;
pub const DEPTHS: usize = 48;

macro_rules! keys {
    ($($k:ident)*) => {
        #[allow(non_camel_case_types)]
        #[derive(Clone, Copy)]
        #[repr(usize)]
        pub enum K { $($k,)* COUNT }
        const NAMES: &[&str] = &[$(stringify!($k),)*];
    };
}
// By plies left.
keys! {
    visits cut_hash cut_rfp cut_null cut_prob cut_multi full pv marked expcut blind
    high high_first low calm
    move_known move_changed move_known_high move_changed_high
    looks spared look_pass second second_hold quiets_seen
    tests alone alone_two neg refused
    corr doubt_n ends ends_ply
    out_count out_fut out_hist out_see out_cfut out_csee
    capt_n capt_hist capt_out ext_plies win_n win_low win_high win_nodes win_low_nodes win_high_nodes
}
const N: usize = K::COUNT as usize;

struct State {
    now: usize,
    t: Vec<[[f64; N]; DEPTHS]>,
    sub: Vec<[[[f64; 2]; DEPTHS]; BY]>,
    within: [u32; BY],
    outer: [[f64; BY]; 7],
    /// Quiet looks: [mark][band][table][n, x, xx, y, xy], x a reading, y whether the look passed.
    says: Vec<[[[f64; 5]; 7]; BANDS]>,
    seen: [[u64; BANDS]; RULES],
    stage: usize,
    stage_seen: [[u64; BANDS]; RULES],
    copy: bool,
    asking: bool,
    want: [f64; RULES],
    dice: u64,
    case: u64,
    cap: u64,
    more: i32,
}
static mut S: Option<Box<State>> = None;
#[allow(static_mut_refs)]
#[inline(always)]
fn s() -> &'static mut State {
    unsafe { S.as_mut().unwrap_unchecked() }
}

fn fresh() -> Box<State> {
    let mut want = [0.0; RULES];
    let asking = std::env::var("D_ASK").is_ok();
    for w in std::env::var("D_ASK").unwrap_or_default().split(',').filter_map(|w| w.split_once(':')) {
        want[w.0.parse::<usize>().unwrap()] = w.1.parse().unwrap();
    }
    Box::new(State {
        now: 0,
        t: vec![[[0.0; N]; DEPTHS]; 6],
        sub: vec![[[[0.0; 2]; DEPTHS]; BY]; 6],
        within: [0; BY],
        outer: [[0.0; BY]; 7],
        says: vec![[[[0.0; 5]; 7]; BANDS]; 6],
        seen: [[0; BANDS]; RULES],
        stage: 99,
        stage_seen: [[0; BANDS]; RULES],
        copy: false,
        asking,
        want,
        dice: var("D_SEED", 1.0) as u64 ^ 0x9E37_79B9_7F4A_7C15,
        case: 0,
        cap: var("D_CAP", 15e6) as u64,
        more: var("D_MORE", 4.0) as i32,
    })
}

pub fn asks() -> bool {
    std::env::var("D_ASK").is_ok()
}
#[inline(always)]
fn at(depth: i32) -> usize {
    depth.clamp(0, DEPTHS as i32 - 1) as usize
}
#[inline(always)]
pub fn add(depth: i32, k: K, v: impl Into<f64>) {
    let s = s();
    s.t[s.now][at(depth)][k as usize] += v.into();
}
/// A mark has been passed.
pub fn passed(nodes: u64) -> bool {
    let s = s();
    !s.copy && nodes >= MARKS[s.now]
}
pub fn next() {
    s().now += 1;
}
#[inline(always)]
pub fn enter(who: usize) {
    s().within[who] += 1;
}
#[inline(always)]
pub fn leave(who: usize, depth: i32, nodes: u64) {
    let s = s();
    s.within[who] -= 1;
    let c = &mut s.sub[s.now][who][at(depth)];
    c[0] += 1.0;
    c[1] += nodes as f64;
    if s.within[who] == 0 {
        s.outer[s.now][who] += nodes as f64;
    }
}

pub fn says(depth: i32, x: [i32; 7], passed: bool) {
    let s = s();
    let y = passed as u8 as f64;
    for (c, x) in s.says[s.now][band(depth)].iter_mut().zip(x) {
        let x = x as f64 / 1000.0;
        for (c, v) in c.iter_mut().zip([1.0, x, x * x, y, x * y]) {
            *c += v;
        }
    }
}

unsafe extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(status: i32) -> !;
}

/// Counts that a rule acted, and says whether this case is asked: about `want` a band
/// and stretch, by how often it acted so far.
#[inline(always)]
pub fn ask(rule: usize, depth: i32, nodes: u64) -> bool {
    let s = s();
    if s.copy || !s.asking {
        return false;
    }
    lot(s, rule, depth, nodes)
}
#[inline(never)]
fn lot(s: &mut State, rule: usize, depth: i32, nodes: u64) -> bool {
    let b = band(depth);
    s.seen[rule][b] += 1;
    if s.want[rule] == 0.0 {
        return false;
    }
    let Some(stage) = STAGES.iter().position(|&(a, z)| nodes >= a && nodes < z) else {
        return false;
    };
    if stage != s.stage {
        s.stage = stage;
    }
    let (a, z) = STAGES[stage];
    let rate = s.seen[rule][b] as f64 / nodes as f64;
    let expected = rate * (z - a) as f64;
    // (Rare ones all; the deepest are dear.)
    let want = s.want[rule] * [0.7, 1.0, 1.0, 1.5, 1.5, 1.2, 1.0, 0.8, 0.5][b];
    let chance = (want / expected.max(1.0)).min(1.0);
    s.dice = s.dice.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut x = s.dice;
    x = (x ^ x >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ x >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    if ((x ^ x >> 31) >> 11) as f64 / (1u64 << 53) as f64 >= chance {
        return false;
    }
    s.case += 1;
    s.stage_seen[rule][b] += 1;
    print!("A {} {stage} {rule} {depth} {:.5} ", s.case, 1.0 / chance);
    true
}
/// The facts of the case, after `ask` said yes.
pub fn facts(f: &[i32]) {
    let t: Vec<String> = f.iter().map(|x| x.to_string()).collect();
    println!("{}", t.join(" "));
    let _ = std::io::stdout().flush();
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
    s().copy = true;
    true
}
pub fn cap() -> u64 {
    s().cap
}
pub fn more() -> i32 {
    s().more
}
pub fn tell(who: char, over: bool, nodes: u64, stopped: bool, sure: i32) -> ! {
    println!("{who} {} {} {nodes} {} {sure}", s().case, over as u8, stopped as u8);
    let _ = std::io::stdout().flush();
    unsafe { _exit(0) }
}

fn dump() {
    let s = s();
    for m in 0..6 {
        for d in 0..DEPTHS {
            for k in 0..N {
                let v = s.t[m][d][k];
                if v != 0.0 {
                    println!("S {m} {d} {} {v}", NAMES[k]);
                }
            }
            for b in 0..BY {
                let v = s.sub[m][b][d];
                if v[0] > 0.0 {
                    println!("U {m} {d} {b} {} {}", v[0], v[1]);
                }
            }
        }
        for b in 0..BANDS {
            for t in 0..7 {
                let c = s.says[m][b][t];
                if c[0] > 0.0 {
                    println!("H {m} {b} {t} {} {} {} {} {}", c[0], c[1], c[2], c[3], c[4]);
                }
            }
        }
        for b in 0..BY {
            if s.outer[m][b] > 0.0 {
                println!("O {m} {b} {}", s.outer[m][b]);
            }
        }
    }
    let _ = std::io::stdout().flush();
}

/// deep FILE FIRST COUNT NODES
pub fn run(args: &[String]) {
    let n = |i: usize, d: u64| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    #[cfg(feature = "tune")]
    for w in std::env::var("D_SET").unwrap_or_default().split(',').filter_map(|w| w.split_once('=')) {
        // Past the bounds too: most parts are off only there.
        crate::params::LIST.iter().find(|p| p.name == w.0).expect(w.0).value.store(w.1.parse().unwrap(), std::sync::atomic::Ordering::Relaxed);
        crate::search::init_tables();
    }
    let text = std::fs::read_to_string(&args[0]).unwrap();
    unsafe { S = Some(fresh()) };
    let mut e = Engine::new(var("D_HASH", 256.0) as usize, 1);
    for (i, fen) in text.lines().enumerate().skip(n(1, 0) as usize).take(n(2, 1) as usize) {
        // "FEN|moves": the searches before are those of our side in the game, each with
        // D_WARM nodes (0: none), so that the tables are what a game leaves.
        let (fen, moves) = fen.split_once('|').unwrap_or((fen, ""));
        let moves: Vec<&str> = moves.split_whitespace().collect();
        let warm = var("D_WARM", 0.0) as u64;
        e.new_game();
        unsafe { S = Some(fresh()) };
        s().copy = true;
        for k in (0..moves.len()).step_by(2).filter(|_| warm > 0) {
            e.set_position(fen, &moves[..k]).unwrap();
            e.go_sync(Limits { nodes: Some(warm), silent: true, ..Limits::default() });
        }
        unsafe { S = Some(fresh()) };
        s().dice ^= (i as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
        e.set_position(fen, &moves).unwrap();
        println!("P {i}");
        unsafe { crate::tt::PUSHED = [[0; 8]; 3] };
        let r = e.go_sync(Limits { nodes: Some(n(3, 1_000_000)), silent: false, ..Limits::default() });
        #[allow(static_mut_refs)]
        for (k, r) in unsafe { crate::tt::PUSHED }.iter().enumerate() {
            println!("X {k} {}", r.map(|x| x.to_string()).join(" "));
        }
        println!("R {i} depth {} best {} score {}", r.depth, r.best.to_uci(), r.score);
        dump();
    }
}

pub fn init() {
    unsafe { S = Some(fresh()) };
}

/// The parts of the search that a side can be without: a name and what it sets.
#[cfg(feature = "tune")]
const PARTS: &[(&str, &[(&str, i32)])] = &[
    ("null move", &[("d_null", 0)]),
    ("probcut", &[("probcut_depth", 999)]),
    ("test of the hash move", &[("se_depth", 999)]),
    ("long extensions", &[("se_most", 0)]),
    ("shorter if not alone", &[("se_neg_beta", 0), ("se_neg_cut", 0), ("se_neg_alpha", 0), ("se_over", 0)]),
    ("several moves cut", &[("d_multi", 0)]),
    ("blind ply", &[("blind_from", 999)]),
    ("calm ply", &[("calm_depth", 999)]),
    ("ply after the fact", &[("again_back", 99999), ("again_drop", 99999)]),
    ("variation marks", &[("d_mark", 0)]),
    ("corrections", &[("corr_pawn", 0), ("corr_nonpawn", 0), ("corr_minor", 0), ("corr_moves", 0), ("corr_moves4", 0)]),
    ("history in depth", &[("eff_hist_quiet", 100_000_000), ("eff_hist_noisy", 100_000_000)]),
    ("quiets out by history", &[("hist_spare", 10_000_000)]),
    ("quiets out by count", &[("lmp_mul", 100_000)]),
    ("two fifths of a ply off late looks", &[("eff_quiet_base", 9), ("eff_noisy_base", -62)]),
    ("second look's own depth", &[("again_deeper", 9999), ("again_shallower", -9999), ("again_expected", 9999)]),
    ("move histories kept from move to move", &[("d_keep_hist", 0)]),
    ("corrections kept from move to move", &[("d_keep_corr", 0)]),
    ("hash table kept from move to move", &[("d_keep_hash", 0)]),
    ("narrow root window", &[("asp_delta", 24)]),
    // New forms, not parts: on with a chance of one half.
    ("iterations two plies apart", &[("d_stride", 140)]),
    ("captures' history against its mean", &[("d_capt", CAPT_MEAN)]),
    ("flat margin of the test from depth 12", &[("d_bar", 12)]),
    ("marks for contested nodes", &[("d_contest", 5)]),
    ("second look in full from seven plies on", &[("d_second", 7)]),
];
#[cfg(feature = "tune")]
const CAPT_MEAN: i32 = 6000;
/// So many of them are parts.
#[cfg(feature = "tune")]
const OLD: usize = 20;

/// duel BOOK OUT NODES:PAIRS,NODES:PAIRS.. SEED MINUTES: games of the engine against itself, in
/// turn at these nodes a move, each side without a part with a chance of D_OFF. Both games of
/// a pair have the same opening and parts.
#[cfg(feature = "tune")]
pub fn duel(args: &[String]) {
    use crate::position::Position;
    let book: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(|l| l.to_string()).collect();
    let turns: Vec<(u64, u64)> = args[2].split(',').map(|t| t.split_once(':').unwrap()).map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).collect();
    let (seed, minutes) = (args[3].parse::<u64>().unwrap(), args[4].parse::<f64>().unwrap());
    let started = std::time::Instant::now();
    let mut dice = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut roll = move || {
        dice = dice.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = dice;
        x = (x ^ x >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ x >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ x >> 31
    };
    let off = (var("D_OFF", 0.25) * 1000.0) as u64;
    let extra: Vec<String> = std::env::var("D_PARTS").unwrap_or_default().split(';').filter(|x| !x.is_empty()).map(|x| x.to_string()).collect();
    let mut parts: Vec<Vec<(String, i32)>> = PARTS.iter().map(|p| p.1.iter().map(|x| (x.0.to_string(), x.1)).collect()).collect();
    if !extra.is_empty() {
        parts = extra.iter().map(|p| p.split(',').map(|w| w.split_once('=').unwrap()).map(|(a, b)| (a.to_string(), b.parse().unwrap())).collect()).collect();
    }
    let default: std::collections::HashMap<&str, i32> = crate::params::LIST.iter().map(|p| (p.name, p.default)).collect();
    s().copy = true;
    s().asking = false;
    let mb = var("D_HASH", 32.0) as usize;
    let mut engines = [Engine::new(mb, 1), Engine::new(mb, 1)];
    let mut out = std::fs::OpenOptions::new().append(true).create(true).open(&args[1]).unwrap();
    for nodes in turns.iter().cycle().flat_map(|&(n, pairs)| (0..pairs).map(move |_| n)) {
        if started.elapsed().as_secs_f64() > minutes * 60.0 {
            break;
        }
        let line = &book[roll() as usize % book.len()];
        let start = line.split(';').next().unwrap().split_whitespace().take(4).collect::<Vec<_>>().join(" ") + " 0 1";
        let mask: [u64; 2] = std::array::from_fn(|_| (0..parts.len()).filter(|&i| roll() % 1000 < if i < OLD || !extra.is_empty() { off } else { 500 }).fold(0, |m, i| m | 1 << i));
        for first in 0..2 {
            for e in engines.iter_mut() {
                e.new_game();
                e.set_position(&start, &[]).unwrap();
            }
            let mut pos = Position::from_fen(&start).unwrap();
            let white = pos.stm == crate::types::WHITE;
            let mut past = Vec::new();
            let (mut sure, mut flat, mut depth) = (0i32, 0, [0u64; 2]);
            // The score of side 0, in halves.
            let mut ply = 0;
            let points = loop {
                let side = (ply + first) % 2;
                let legal = pos.legal_moves().len;
                if legal == 0 {
                    break if !pos.in_check() { 1 } else if side == 0 { 0 } else { 2 };
                }
                if pos.halfmove >= 100
                    || pos.is_insufficient_material()
                    || past.iter().rev().take(pos.halfmove as usize).filter(|&&h| h == pos.hash).count() >= 2
                    || ply >= 400
                {
                    break 1;
                }
                for p in crate::params::LIST {
                    p.value.store(p.default, std::sync::atomic::Ordering::Relaxed);
                }
                for (i, p) in parts.iter().enumerate() {
                    if mask[side] >> i & 1 != 0 {
                        for (name, v) in p {
                            assert!(default.contains_key(name.as_str()), "{name}");
                            crate::params::LIST.iter().find(|p| p.name == name).unwrap().value.store(*v, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                }
                crate::search::init_tables();
                let r = engines[side].go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
                depth[side] += r.depth as u64;
                past.push(pos.hash);
                pos.make(r.best);
                engines[0].push_move(r.best);
                engines[1].push_move(r.best);
                ply += 1;
                // Four plies in a row that both call won, or forty that both call level.
                let v = if side == 0 { r.score } else { -r.score };
                sure = if v >= 600 { sure.max(0) + 1 } else if v <= -600 { sure.min(0) - 1 } else { 0 };
                flat = if v.abs() <= 8 && ply > 70 { flat + 1 } else { 0 };
                if sure.abs() >= 5 {
                    break if sure > 0 { 2 } else { 0 };
                }
                if flat >= 16 {
                    break 1;
                }
            };
            let _ = white;
            writeln!(out, "{nodes} {} {} {first} {points} {ply} {} {}", mask[0], mask[1], 2 * depth[0] / ply.max(1) as u64, 2 * depth[1] / ply.max(1) as u64).unwrap();
        }
    }
}
