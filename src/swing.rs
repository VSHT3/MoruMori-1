//! Measurement only: how the level of the from-to history moves with the length of a search.
use crate::search::Limits;
use crate::uci::Engine;

pub fn var(n: &str, d: f64) -> f64 {
    std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

#[derive(Clone, Copy)]
pub struct Way {
    /// The zero of the swing lesson, centipawns.
    pub zero: i32,
    /// Every so many nodes the table fades as between two searches (0: never).
    pub every: u64,
    pub keep: i32,
    /// The bar of pruning by history follows the level of the table.
    pub marks: bool,
    /// One in so many quiets left out by their history is looked at in a copy of the process.
    pub ask: u64,
}

pub fn way() -> Way {
    Way {
        zero: var("SW_ZERO", 0.0) as i32,
        every: var("SW_EVERY", 0.0) as u64,
        keep: var("SW_KEEP", 91.0) as i32,
        marks: var("SW_MARKS", 0.0) > 0.0,
        ask: var("SW_ASK", 0.0) as u64,
    }
}

unsafe extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(status: i32) -> !;
}

pub fn leave() -> ! {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    unsafe { _exit(0) }
}

/// True in the copy, false in the original once the copy has ended.
pub fn copy() -> bool {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    unsafe {
        let pid = fork();
        assert!(pid >= 0);
        if pid > 0 {
            waitpid(pid, std::ptr::null_mut(), 0);
        }
        pid == 0
    }
}

pub const MARKS: [u64; 9] = [250_000, 500_000, 1_000_000, 2_000_000, 5_000_000, 10_000_000, 20_000_000, 40_000_000, 60_000_000];

/// swing long FILE FIRST COUNT NODES | swing game FIRST GAMES NODES PLIES
pub fn run(args: &[String]) {
    let n = |i: usize, d: u64| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let mb = var("SW_HASH", 256.0) as usize;
    if args[0] == "long" {
        let text = std::fs::read_to_string(&args[1]).unwrap();
        let mut e = Engine::new(mb, 1);
        for (i, fen) in text.lines().enumerate().skip(n(2, 0) as usize).take(n(3, 4) as usize) {
            e.new_game();
            e.set_position(fen, &[]).unwrap();
            println!("P {i}");
            let r = e.go_sync(Limits { nodes: Some(n(4, 1_000_000)), silent: true, ..Limits::default() });
            println!("R {i} depth {} best {} score {}", r.depth, r.best.to_uci(), r.score);
        }
        return;
    }
    if args[0] == "warm" {
        // The tables of a short and of a long search on a position, tried two plies later.
        let text = std::fs::read_to_string(&args[1]).unwrap();
        let mut e = Engine::new(mb, 1);
        let go = |e: &mut Engine, nodes: u64| e.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
        for (i, fen) in text.lines().enumerate().skip(n(2, 0) as usize).step_by(n(5, 1) as usize).take(n(3, 4) as usize) {
            e.new_game();
            e.set_position(fen, &[]).unwrap();
            go(&mut e, 1_000_000);
            let short = e.tables();
            let long = go(&mut e, n(4, 10_000_000));
            let deep = e.tables();
            if long.ponder.is_none() {
                continue;
            }
            let moves = [long.best.to_uci(), long.ponder.to_uci()];
            e.new_game();
            e.set_position(fen, &[&moves[0], &moves[1]]).unwrap();
            let truth = go(&mut e, 4_000_000);
            let mean = |t: &[i16]| {
                let (n, s) = t.iter().filter(|&&v| v != 0).fold((0i64, 0i64), |(n, s), &v| (n + 1, s + v as i64));
                s / n.max(1)
            };
            let lift = mean(&short[0]) - mean(&deep[0]);
            let zero = deep.each_ref().map(|t| vec![0i16; t.len()]);
            let with = |main: Vec<i16>, rest: &[Vec<i16>; 5]| [main, rest[1].clone(), rest[2].clone(), rest[3].clone(), rest[4].clone()];
            let lifted: Vec<i16> = deep[0].iter().map(|&v| if v == 0 { 0 } else { (v as i64 + lift).clamp(-16384, 16384) as i16 }).collect();
            let faded: Vec<i16> = deep[0].iter().map(|&v| (v as i32 * 91 / 100 * 91 / 100 * 91 / 100 * 91 / 100) as i16).collect();
            let ways = [zero, short.clone(), deep.clone(), with(deep[0].clone(), &short), with(lifted, &deep), with(faded, &deep)];
            let mut line = format!("W {i} {} {} {lift}", truth.score, truth.best.to_uci());
            for nodes in [5_000, 100_000] {
                for w in &ways {
                    e.put_tables(w);
                    let r = go(&mut e, nodes);
                    line += &format!(" {} {} {}", r.score, r.best.to_uci(), r.depth);
                }
            }
            println!("{line}");
        }
        return;
    }
    let book = std::fs::read_to_string("books/MoruMori-v4.epd").unwrap();
    for (g, line) in book.lines().skip(n(1, 0) as usize * 37).step_by(37).take(n(2, 2) as usize).enumerate() {
        let fen = format!("{line} 0 1");
        let mut moves: Vec<String> = Vec::new();
        let mut sides = [Engine::new(mb, 1), Engine::new(mb, 1)];
        for ply in 0..n(4, 80) as usize {
            let e = &mut sides[ply % 2];
            if e.set_position(&fen, &moves.iter().map(|s| s.as_str()).collect::<Vec<_>>()).is_err() {
                break;
            }
            let r = e.go_sync(Limits { nodes: Some(n(3, 400_000)), silent: true, ..Limits::default() });
            println!("G {g} {ply} {}", e.level());
            if r.best.is_none() || r.score.abs() > 900 {
                break;
            }
            moves.push(r.best.to_uci());
        }
    }
}
