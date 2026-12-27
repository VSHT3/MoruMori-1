// Started by the firmware there is no command line: only boot/ plays.
#![cfg_attr(target_os = "uefi", allow(dead_code))]

mod answers;
mod attacks;
mod bench;
#[cfg(all(target_arch = "wasm32", not(feature = "hosted")))]
mod board;
#[cfg(target_os = "uefi")]
#[path = "../boot/start.rs"]
mod boot;
#[cfg(all(target_arch = "x86_64", not(target_os = "uefi")))]
mod cpu;
#[cfg(not(single))]
mod datagen;
mod eval;
mod hanging;
#[cfg(not(single))]
mod journal;
mod machine;
/// Only the PSP uses it; tested here, beside a C library.
#[cfg(test)]
#[path = "../consoles/src/maths.rs"]
mod maths;
mod nnue;
mod params;
#[cfg(pawn_pairs)]
mod pawn_pairs;
mod play;
mod position;
#[cfg(not(single))]
mod relabel;
mod review;
mod search;
#[cfg(single)]
mod single;
#[cfg(test)]
mod slow;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod chess960_tests;
#[cfg(threats)]
mod threats;
mod tt;
mod types;
mod uci;
#[cfg(all(target_arch = "wasm32", not(feature = "hosted")))]
mod web;

use position::Position;

static LOOKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn looks_counted() -> bool {
    LOOKS.load(std::sync::atomic::Ordering::Relaxed)
}
/// roots FILE FIRST COUNT NODES WARM: the root of a search, move by move. "FEN|moves" a line.
/// worth FILE NODES: "FEN|moves|a b ..": the score of each move searched alone.
fn roots(a: &[String]) {
    use search::Limits;
    let n = |i: usize| a[i].parse::<u64>().unwrap();
    let text = std::fs::read_to_string(&a[1]).unwrap();
    #[cfg(feature = "tune")]
    if let Ok(name) = std::env::var("D_ON") {
        let (name, value) = name.split_once('=').unwrap();
        assert!(params::set(name, value.parse().unwrap()));
    }
    let mut e = uci::Engine::new(256, 1);
    if a[0] == "worth" {
        for l in text.lines() {
            let p: Vec<&str> = l.split('|').collect();
            let moves: Vec<&str> = p[1].split_whitespace().collect();
            print!("W {}", p[3]);
            for m in p[2].split_whitespace() {
                e.new_game();
                e.set_position(p[0], &moves).unwrap();
                let mut pos = Position::from_fen(p[0]).unwrap();
                for x in &moves {
                    pos.make(pos.parse_move(x).unwrap());
                }
                let r = e.go_sync(Limits { nodes: Some(n(2)), silent: true, searchmoves: vec![pos.parse_move(m).unwrap()], ..Limits::default() });
                print!(" {m} {}", r.score);
            }
            println!();
        }
        return;
    }
    for (i, l) in text.lines().enumerate().skip(n(2) as usize).take(n(3) as usize) {
        let (fen, moves) = l.split_once('|').unwrap();
        let moves: Vec<&str> = moves.split_whitespace().collect();
        e.new_game();
        LOOKS.store(false, std::sync::atomic::Ordering::Relaxed);
        for k in (0..moves.len()).step_by(2) {
            e.set_position(fen, &moves[..k]).unwrap();
            e.go_sync(Limits { nodes: Some(n(5)), silent: true, ..Limits::default() });
        }
        LOOKS.store(true, std::sync::atomic::Ordering::Relaxed);
        e.set_position(fen, &moves).unwrap();
        let r = e.go_sync(Limits { nodes: Some(n(4)), silent: true, ..Limits::default() });
        println!("P {i} {} {} {}", r.depth, r.best.to_uci(), r.score);
        for l in e.log() {
            println!("{l}");
        }
    }
}

/// Positions with known node counts, exercising castling, en passant,
/// promotions, pins and checks: (FEN, depth, expected nodes).
pub const PERFT_SUITE: &[(&str, u32, u64)] = &[
    (position::START_FEN, 6, 119_060_324),
    ("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1", 5, 193_690_690),
    ("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", 6, 11_030_083),
    ("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1", 5, 15_833_292),
    ("rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8", 5, 89_941_194),
    ("r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10", 5, 164_075_551),
];

fn perft_suite() -> bool {
    let start = search::Instant::now();
    let (mut total, mut ok) = (0u64, true);
    for &(fen, depth, expected) in PERFT_SUITE {
        let nodes = Position::from_fen(fen).unwrap().perft(depth);
        total += nodes;
        ok &= nodes == expected;
        println!("{} depth {depth}: {nodes} {fen}", if nodes == expected { "ok  " } else { "FAIL" });
    }
    let secs = start.elapsed().as_secs_f64();
    println!(
        "{total} nodes in {secs:.2}s = {:.0} Mnps, {}",
        total as f64 / secs / 1e6,
        if ok { "all ok" } else { "FAILED" }
    );
    ok
}

pub fn main() {
    attacks::init();
    position::init_cuckoo();
    search::init_tables();
    nnue::init();
    #[cfg(target_os = "uefi")]
    return boot::main();
    #[cfg(not(target_os = "uefi"))]
    run_command();
}

#[cfg(not(target_os = "uefi"))]
fn run_command() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => uci::run(),
        Some("bench") => bench::run(args.get(1).and_then(|s| s.parse().ok())),
        Some("perft") => {
            if !perft_suite() {
                std::process::exit(1);
            }
        }
        Some("roots") | Some("worth") => roots(&args),
        Some("play") => play::run(&args[1..]),
        #[cfg(not(single))]
        Some("datagen") => datagen::run(&args[1..]),
        #[cfg(not(single))]
        Some("openings") => datagen::openings(),
        #[cfg(not(single))]
        Some("openings2") => datagen::openings2(&args[1..]),
        #[cfg(not(single))]
        Some("relabel") => relabel::run(&args[1..]),
        Some("review") => {
            if let Err(e) = review::run(&args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Some("version") | Some("--version") => println!("{} {}", uci::NAME, uci::VERSION),
        Some(other) => {
            eprintln!(
                "unknown command '{other}'\n\
                 usage: MoruMori-1            speak UCI on standard input/output\n\
                 \x20      MoruMori-1 play       play against it in the terminal\n\
                 \x20      MoruMori-1 bench [d]  fixed-depth search fingerprint and speed\n\
                 \x20      MoruMori-1 perft      move generator self-test\n\
                 \x20      MoruMori-1 review <match.pgn> [nodes]   recheck our decisions\n\
                 \x20      MoruMori-1 datagen <file> [threads N] [positions N] [nodes N]"
            );
            std::process::exit(2);
        }
    }
}
