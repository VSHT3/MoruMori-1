//! Measurement only: what in the search moves with the length of a search or of a game.
//! One thread. Counters by mark (nodes spent, or moves played) and by plies left.
use crate::search::Limits;
use crate::uci::Engine;

pub fn var(n: &str, d: f64) -> f64 {
    std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

#[derive(Clone, Copy)]
pub struct Way {
    /// The reading of the quiet histories is taken from their running mean, moved to `reference`.
    pub level: bool,
    pub reference: i32,
    /// All move histories fade to keep/128 every so many nodes (0: never).
    pub every: u64,
    pub keep: i32,
    /// Cases to judge for each rule, depth and asked stretch (0: none).
    pub ask: bool,
    /// Percent of a penalty for quiets of at least this reading, tried in vain where none held.
    pub vain: i32,
    pub vain_from: i32,
    /// Slots a side of a correction table, as a power of two.
    pub corr: i32,
    /// The most a poor history takes from a capture's hope, in centipawns.
    pub floor: i32,
}
/// How many cases of each rule, a depth and stretch: D_ASK="9:150,1:40".
static mut WANTED: [f64; 17] = [0.0; 17];
static mut SHALLOW: bool = false;
static mut DEEP: bool = false;
static mut WAY: Way = Way { level: false, reference: 0, every: 0, keep: 116, ask: false, vain: 0, vain_from: 9000, corr: 16, floor: 9999 };
#[inline(always)]
pub fn way() -> Way {
    unsafe { WAY }
}

pub const MARKS: [u64; 11] = [
    250_000, 500_000, 1_000_000, 2_000_000, 5_000_000, 10_000_000, 20_000_000, 40_000_000, 60_000_000, 120_000_000, 240_000_000,
];
pub const BANDS: usize = 7;

macro_rules! keys {
    ($($k:ident)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy)]
        #[repr(usize)]
        pub enum K { $($k,)* COUNT }
        const NAMES: &[&str] = &[$(stringify!($k),)*];
    };
}
keys! {
    q_n q_marked
    v_n v_cut n_n n_pv n_marked n_expcut n_expcut_marked n_blind
    st_n st_mark st_new
    c_n c_abs c_sum c_near
    f0 f1 f2 f3 f4 f5 u0 u1 u2 u3 u4 u5
    pr_n pr_foreign
    t_n t_lone t_refused
    r_n r_cond r_hold u_rfp u_n
    a_n a_lmp
    d_n d_main d_pawn d_one d_two d_four d_hist d_level d_raw d_floor_main d_floor_cont d_fut d_hist_out d_see
    x_n x_hist x_floor x_top x_cfut x_cfut_h x_cfut_s x_see x_see_h x_see_s
    l_n l_spared l_pass l_cutoffs l_cutoffs5 l_node l_mark l_hist l_doubt
    e_n e_raw e_static e_big e_raw2 e_static2 e_big2 e_signed_raw e_signed_static s25 s50 s75 s125 s150
    mb_n mb mm_n mm ms_n ms mu_n mu mv_n mv
    w_nodes w_low w_high w_n w_in z_n z_draw z_repeat
    cb_n cb cm_n cm ch_n ch cu_n cu
    xb_n xb xm_n xm
}
const N: usize = K::COUNT as usize;
static mut T: [[[f64; N]; BANDS]; MARKS.len() + 1] = [[[0.0; N]; BANDS]; MARKS.len() + 1];
static mut NOW: usize = 0;
/// Reduced looks at quiets: [mark][band][expected cut node][history / 3000 + 24][looks, passed]
static mut LOOKS: [[[[[f64; 3]; 49]; 2]; BANDS]; MARKS.len() + 1] = [[[[[0.0; 3]; 49]; 2]; BANDS]; MARKS.len() + 1];

pub fn look(b: usize, cut: bool, hist: i32, passed: bool, nodes: u64) {
    unsafe {
        let c = &mut LOOKS[NOW][b][cut as usize][((hist + 72000) / 3000).clamp(0, 48) as usize];
        c[0] += 1.0;
        c[1] += passed as u8 as f64;
        c[2] += nodes as f64;
    }
}
static mut GAME: bool = false;

pub fn band(depth: i32) -> usize {
    match depth {
        ..=3 => 0,
        4..=6 => 1,
        7..=9 => 2,
        10..=13 => 3,
        14..=17 => 4,
        18..=22 => 5,
        _ => 6,
    }
}

#[inline(always)]
pub fn add(b: usize, k: K, v: impl Into<f64>) {
    unsafe { T[NOW][b][k as usize] += v.into() }
}

/// True when a mark has just been passed: the tables are to be looked at.
pub fn passed(nodes: u64) -> bool {
    unsafe {
        if IN_COPY || GAME || NOW >= MARKS.len() || nodes < MARKS[NOW] {
            return false;
        }
        true
    }
}
pub fn next() {
    unsafe {
        NOW += 1;
        DUE = [[0; BANDS]; RULES];
    }
}
pub fn now() -> usize {
    unsafe { NOW }
}

fn dump() {
    unsafe {
        for m in 0..=MARKS.len() {
            for b in 0..BANDS {
                for k in 0..N {
                    let v = T[m][b][k];
                    if v != 0.0 {
                        println!("S {m} {b} {} {v}", NAMES[k]);
                    }
                }
            }
        }
        for m in 0..=MARKS.len() {
            for b in 0..BANDS {
                for c in 0..2 {
                    for h in 0..49 {
                        let v = LOOKS[m][b][c][h];
                        if v[0] > 0.0 {
                            println!("H {m} {b} {c} {h} {} {} {}", v[0], v[1], v[2]);
                        }
                    }
                }
            }
        }
        for m in 0..=MARKS.len() {
            for r in 0..RULES {
                for b in 0..BANDS {
                    if EVENTS[m][r][b] > 0 {
                        println!("E {m} {r} {b} {}", EVENTS[m][r][b]);
                    }
                }
            }
        }
        EVENTS = [[[0; BANDS]; RULES]; MARKS.len() + 1];
        DUE = [[0; BANDS]; RULES];
        LOOKS = [[[[[0.0; 3]; 49]; 2]; BANDS]; MARKS.len() + 1];
        T = [[[0.0; N]; BANDS]; MARKS.len() + 1];
        NOW = 0;
    }
}

/// drift long FILE FIRST COUNT NODES | drift game FILE FIRST COUNT NODES PLIES
pub fn run(args: &[String]) {
    let n = |i: usize, d: u64| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    unsafe {
        WAY = Way { level: var("D_LEVEL", 0.0) > 0.0, reference: var("D_REF", 0.0) as i32, every: var("D_EVERY", 0.0) as u64, keep: var("D_KEEP", 116.0) as i32, ask: std::env::var("D_ASK").is_ok(), vain: var("D_VAIN", 0.0) as i32, vain_from: var("D_VAIN_FROM", 9000.0) as i32, corr: var("D_CORR", 16.0) as i32, floor: var("D_FLOOR", 9999.0) as i32 };
        DEEP = var("D_DEEP", 0.0) > 0.0;
        SHALLOW = var("D_SHALLOW", 0.0) > 0.0;
        for w in std::env::var("D_ASK").unwrap_or_default().split(',').filter_map(|w| w.split_once(':')) {
            WANTED[w.0.parse::<usize>().unwrap()] = w.1.parse().unwrap();
        }
    };
    let mb = var("D_HASH", 256.0) as usize;
    let text = std::fs::read_to_string(&args[1]).unwrap();
    let fens = text.lines().enumerate().skip(n(2, 0) as usize).take(n(3, 4) as usize);
    if args[0] == "long" {
        let mut e = Engine::new(mb, 1);
        for (i, fen) in fens {
            e.new_game();
            e.set_position(fen, &[]).unwrap();
            println!("P {i}");
            let r = e.go_sync(Limits { nodes: Some(n(4, 1_000_000)), silent: false, ..Limits::default() });
            println!("R {i} depth {} best {} score {}", r.depth, r.best.to_uci(), r.score);
            dump();
        }
        return;
    }
    unsafe { GAME = true };
    for (g, fen) in fens {
        let mut moves: Vec<String> = Vec::new();
        let mut sides = [Engine::new(mb, 1), Engine::new(mb, 1)];
        println!("P {g}");
        for ply in 0..n(5, 80) as usize {
            unsafe { NOW = [0, 1, 2, 5, 10, 15, 20, 30, 40, 60].iter().filter(|&&m| ply / 2 >= m).count() - 1 };
            let e = &mut sides[ply % 2];
            if e.set_position(fen, &moves.iter().map(|s| s.as_str()).collect::<Vec<_>>()).is_err() {
                break;
            }
            let r = e.go_sync(Limits { nodes: Some(n(4, 400_000)), silent: true, ..Limits::default() });
            e.scan();
            println!("G {g} {ply} depth {} {} {}", r.depth, r.best.to_uci(), r.score);
            if r.best.is_none() || r.score.abs() > 900 {
                break;
            }
            moves.push(r.best.to_uci());
        }
        dump();
    }
}

/// The rules asked for their mistakes.
pub mod ask {
    pub const RFP: usize = 1;
    pub const FAR: usize = 2;
    pub const RAZOR: usize = 3;
    pub const NULL: usize = 4;
    pub const PROB: usize = 5;
    pub const MULTI: usize = 6;
    pub const COUNT: usize = 7;
    pub const FUT: usize = 8;
    pub const HIST: usize = 9;
    pub const SEE: usize = 10;
    pub const CFUT: usize = 11;
    pub const CSEE: usize = 12;
    pub const LOOK: usize = 13;
    pub const ZERO: usize = 14;
    pub const KEPT: usize = 15;
    pub const CHIST: usize = 16;
}
const RULES: usize = 17;
/// Marks whose stretch of nodes is asked, and of how many nodes the stretch before it was.
const ASKED: [usize; 3] = [2, 5, 8];
static mut EVENTS: [[[u64; BANDS]; RULES]; MARKS.len() + 1] = [[[0; BANDS]; RULES]; MARKS.len() + 1];
static mut DUE: [[u64; BANDS]; RULES] = [[0; BANDS]; RULES];
static mut IN_COPY: bool = false;

unsafe extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(status: i32) -> !;
}

/// Count that a rule acted, and say whether this case is to be judged.
pub fn ask(rule: usize, b: usize) -> bool {
    unsafe {
        if IN_COPY || GAME {
            return false;
        }
        EVENTS[NOW][rule][b] += 1;
        let mark = NOW;
        if WANTED[rule] == 0.0 || !ASKED.contains(&mark) {
            return false;
        }
        // About so many of this stretch, by the number in the stretch before.
        let length = |m: usize| (MARKS[m] - if m == 0 { 0 } else { MARKS[m - 1] }) as f64;
        let expected = EVENTS[NOW - 1][rule][b] as f64 * length(NOW) / length(NOW - 1);
        let wanted = WANTED[rule] * if DEEP { [0.02, 0.02, 0.2, 1.0, 0.5, 0.05, 0.02][b] } else if SHALLOW { [2.0, 1.0, 0.5, 0.25, 0.1, 0.05, 0.02][b] } else { [0.5, 1.0, 1.0, 1.0, 0.5, 0.2, 0.1][b] };
        let gap = (expected / wanted).max(1.0) as u64;
        if EVENTS[NOW][rule][b] < DUE[rule][b] {
            return false;
        }
        DUE[rule][b] = EVENTS[NOW][rule][b] + gap / 2 + 1 + (EVENTS[NOW][rule][b].wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) % (gap + 1);
        true
    }
}

/// True in a copy of the process, false in the original once the copy has ended.
pub fn copy() -> bool {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    unsafe {
        let pid = fork();
        assert!(pid >= 0);
        if pid > 0 {
            waitpid(pid, std::ptr::null_mut(), 0);
            return false;
        }
        IN_COPY = true;
        true
    }
}

pub fn tell(rule: usize, b: usize, wrong: bool, sure: bool, nodes: u64, by: i32, hist: i32) -> ! {
    use std::io::Write;
    println!("A {} {rule} {b} {} {} {nodes} {by} {hist}", now(), wrong as u8, sure as u8);
    let _ = std::io::stdout().flush();
    unsafe { _exit(0) }
}
