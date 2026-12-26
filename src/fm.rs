//! Counting build only: every lesson of the quiet histories, and drawn nodes whose quiet moves are all judged in a copy of the process.
use crate::position::Position;
use crate::search::Limits;
use crate::uci::Engine;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};

unsafe extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(code: i32) -> !;
}

pub struct Probe {
    out: BufWriter<File>,
    rows: File,
    pub n: u32,
    pub game: u16,
    pub search: u16,
    pub child: bool,
    rng: u64,
    rate: f64,
    pub drawn: u64,
}
static mut PROBE: Option<Probe> = None;

#[allow(static_mut_refs)]
#[inline(always)]
pub fn probe() -> Option<&'static mut Probe> {
    unsafe { PROBE.as_mut() }
}

/// kind 1 praise of a cut, 2 blame, 3 unanswered, 4 swing, 7 search begins, 8 game begins
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub fn event(kind: u8, depth: i32, main: usize, pawns: u64, pt: usize, rows: [usize; 3], bonus: i32, a: i32, b: i32) {
    let Some(p) = probe() else { return };
    if p.child { return }
    let mut x = [0u8; 24];
    x[0] = kind;
    x[1] = depth.clamp(0, 127) as u8;
    let w = [main as u16, (pawns & 0xFFFF) as u16, pt as u16, (rows[0] / 768) as u16, (rows[1] / 768) as u16, (rows[2] / 768) as u16,
        bonus.clamp(-32000, 32000) as i16 as u16, a.clamp(-32000, 32000) as i16 as u16, b.clamp(-32000, 32000) as i16 as u16, p.game, p.search];
    for (i, v) in w.iter().enumerate() { x[2 + 2 * i..4 + 2 * i].copy_from_slice(&v.to_le_bytes()) }
    p.out.write_all(&x).unwrap();
    p.n += 1;
}

pub fn chance(depth: i32) -> bool {
    let Some(p) = probe() else { return false };
    if p.child { return false }
    const P: [f64; 13] = [0.0, 0.15, 0.3, 1.0, 1.6, 3.0, 6.0, 10.0, 15.0, 30.0, 40.0, 40.0, 40.0];
    p.rng ^= p.rng << 13;
    p.rng ^= p.rng >> 7;
    p.rng ^= p.rng << 17;
    (p.rng >> 11) as f64 / ((1u64 << 53) as f64) < P[depth.clamp(0, 12) as usize] * p.rate
}

/// True in the copy.
pub fn split() -> bool {
    let p = probe().unwrap();
    p.drawn += 1;
    unsafe {
        let pid = fork();
        if pid < 0 { return false }
        if pid == 0 { p.child = true; return true }
        let mut st = 0;
        waitpid(pid, &mut st, 0);
    }
    false
}

pub fn end(row: Option<&[i16]>) -> ! {
    if let Some(r) = row {
        let bytes = unsafe { std::slice::from_raw_parts(r.as_ptr().cast::<u8>(), r.len() * 2) };
        probe().unwrap().rows.write_all(bytes).unwrap();
    }
    unsafe { _exit(0) }
}

fn arg(args: &[String], i: usize) -> u64 { args[i].parse().unwrap() }

/// fm run GAMES OUT NODES PART PARTS STRETCHES SEARCHES SEED RATE
pub fn run(args: &[String]) {
    let games: Vec<String> = std::fs::read_to_string(&args[1]).unwrap().lines().map(String::from).collect();
    let (nodes, part, parts, stretches, searches, seed) = (arg(args, 3), arg(args, 4), arg(args, 5), arg(args, 6), arg(args, 7), arg(args, 8));
    let rate: f64 = args[9].parse().unwrap();
    let mut engine = Engine::new(64, 1);
    let rows = format!("{}{part}.row", args[2]);
    let _ = std::fs::remove_file(&rows);
    unsafe {
        PROBE = Some(Probe {
            out: BufWriter::with_capacity(1 << 20, File::create(format!("{}{part}.ev", args[2])).unwrap()),
            rows: OpenOptions::new().append(true).create(true).open(rows).unwrap(),
            n: 0, game: 0, search: 0, child: false, rng: 88172645463325252 ^ (seed * 1000 + part) << 20, rate, drawn: 0,
        })
    };
    let mut r = 0x9E37_79B9_7F4A_7C15u64.wrapping_mul(seed + 1);
    let mut next = || { r ^= r << 13; r ^= r >> 7; r ^= r << 17; r >> 8 };
    let mut order: Vec<usize> = (0..games.len()).collect();
    for i in (1..order.len()).rev() { order.swap(i, (next() % (i as u64 + 1)) as usize) }
    let picks: Vec<u64> = order.iter().map(|_| next()).collect();
    for k in (part as usize..stretches as usize).step_by(parts as usize) {
        let mut f = games[order[k]].split('|');
        let fen = f.next().unwrap();
        f.next();
        let moves: Vec<&str> = f.next().unwrap().split_whitespace().collect();
        let span = 2 * searches as usize;
        let first = (picks[k] % (moves.len().saturating_sub(span) as u64 + 1)) as usize;
        engine.new_game();
        probe().unwrap().game = order[k] as u16;
        probe().unwrap().search = 0;
        event(8, 0, 0, 0, 0, [0; 3], 0, 0, 0);
        for i in (first..moves.len().min(first + span)).step_by(2) {
            engine.set_position(fen, &moves[..i]).unwrap();
            let pos: Position = engine.pos;
            if pos.legal_moves().len == 0 { break }
            probe().unwrap().search += 1;
            event(7, 0, 0, 0, 0, [0; 3], 0, 0, 0);
            engine.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
        }
    }
    let p = probe().unwrap();
    p.out.flush().unwrap();
    println!("part {part} events {} drawn {}", p.n, p.drawn);
}
