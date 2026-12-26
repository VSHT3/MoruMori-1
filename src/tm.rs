//! Counting build only: writes what the correction tables read and learn, and judges sampled nodes.
use crate::position::Position;
use crate::search::Limits;
use crate::types::*;
use crate::uci::Engine;
use std::fs::File;
use std::io::{BufWriter, Write};

pub struct Probe {
    out: BufWriter<File>,
    fens: BufWriter<File>,
    pub n: u32,
    rows: u32,
    rng: u64,
    rate: [f64; 4],
    seen: [u64; 4],
    nodes: u64,
}
static mut PROBE: Option<Probe> = None;

#[allow(static_mut_refs)]
#[inline(always)]
fn probe() -> Option<&'static mut Probe> {
    unsafe { PROBE.as_mut() }
}

/// Knights, bishops, rooks, queens of White and Black (2 bits each, at most 3), pawns (4 bits
/// each), whether each side has a bishop on light and on dark squares.
pub fn sig(pos: &Position) -> u32 {
    let mut s = 0;
    for c in 0..2 {
        for (i, pt) in [KNIGHT, BISHOP, ROOK, QUEEN].into_iter().enumerate() {
            s |= pos.piece_bb(c, pt).count_ones().min(3) << (2 * i + 8 * c);
        }
        s |= pos.piece_bb(c, PAWN).count_ones().min(15) << (16 + 4 * c);
        let b = pos.piece_bb(c, BISHOP);
        s |= ((b & 0x55AA_55AA_55AA_55AA != 0) as u32) << (24 + 2 * c);
        s |= ((b & 0xAA55_AA55_AA55_AA55 != 0) as u32) << (25 + 2 * c);
    }
    s
}

pub fn now() -> u32 {
    probe().map_or(0, |p| p.n)
}

#[allow(clippy::too_many_arguments)]
fn put(p: &mut Probe, kind: u8, flags: u8, depth: i32, half: u8, score: i32, raw: i32, corr: i32, ply: usize, slots: [usize; 6], sig: u32, last: u32) {
    let mut b = [0u8; 32];
    b[0] = kind;
    b[1] = flags;
    b[2] = depth.clamp(-127, 127) as i8 as u8;
    b[3] = half;
    b[4..6].copy_from_slice(&(score.clamp(-32000, 32000) as i16).to_le_bytes());
    b[6..8].copy_from_slice(&(raw.clamp(-32000, 32000) as i16).to_le_bytes());
    b[8..10].copy_from_slice(&(corr as i16).to_le_bytes());
    b[10..12].copy_from_slice(&(ply as u16).to_le_bytes());
    for i in 0..6 {
        b[12 + 2 * i..14 + 2 * i].copy_from_slice(&((slots[i] & 65535) as u16).to_le_bytes());
    }
    b[24..28].copy_from_slice(&sig.to_le_bytes());
    b[28..32].copy_from_slice(&last.to_le_bytes());
    p.out.write_all(&b).unwrap();
    p.n += 1;
}

/// The evaluation is asked at a node: `depth` 0 for quiescence.
#[inline(always)]
pub fn read(pos: &Position, depth: i32, pv: bool, alpha: i32, raw: i32, corr: i32, ply: usize, slots: [usize; 6]) {
    let Some(p) = probe() else { return };
    let class = match depth { ..=0 => 0, 1..=3 => 1, 4..=6 => 2, _ => 3 };
    p.seen[class] += 1;
    p.rng ^= p.rng << 13;
    p.rng ^= p.rng >> 7;
    p.rng ^= p.rng << 17;
    if (p.rng >> 11) as f64 / (1u64 << 53) as f64 >= p.rate[class] { return }
    let row = p.rows;
    p.rows += 1;
    writeln!(p.fens, "{}", pos.fen()).unwrap();
    put(p, 2, pos.stm as u8 | (pv as u8) << 1 | (class as u8) << 4, depth, pos.halfmove as u8, alpha, raw, corr, ply, slots, sig(pos), row);
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub fn lesson(pos: &Position, depth: i32, pv: bool, bound: u8, best: i32, raw: i32, corr: i32, ply: usize, slots: [usize; 6], entered: u32) {
    let Some(p) = probe() else { return };
    put(p, 1, pos.stm as u8 | (pv as u8) << 1 | bound << 2, depth, pos.halfmove as u8, best, raw, corr, ply, slots, sig(pos), entered);
}

fn arg(args: &[String], i: usize) -> u64 { args[i].parse().unwrap() }

/// tm run GAMES OUT NODES PART PARTS STRETCHES SEARCHES LATE | tm judge FENS OUT NODES PART PARTS
pub fn run(args: &[String]) {
    match args[0].as_str() {
        "run" => {
            let games: Vec<String> = std::fs::read_to_string(&args[1]).unwrap().lines().map(String::from).collect();
            let (nodes, part, parts, stretches, searches) = (arg(args, 3), arg(args, 4), arg(args, 5), arg(args, 6), arg(args, 7));
            let seed = arg(args, 8);
            let per: Vec<f64> = args[9].split(',').map(|x| x.parse().unwrap()).collect();
            let share = [0.62, 0.30, 0.035, 0.006];
            let mut rate = [0.0; 4];
            for c in 0..4 { rate[c] = per[c] / (nodes as f64 * share[c]) }
            let mut engine = Engine::new(64, 1);
            let make = |x: &str| BufWriter::with_capacity(1 << 20, File::create(format!("{}{part}.{x}", args[2])).unwrap());
            unsafe { PROBE = Some(Probe { out: make("rec"), fens: make("fen"), n: 0, rows: 0, rng: 88172645463325252 ^ (seed * 1000 + part) << 20, rate, seen: [0; 4], nodes: 0 }) };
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
                put(probe().unwrap(), 4, 0, 0, 0, 0, 0, 0, 0, [0; 6], 0, order[k] as u32);
                for i in (first..moves.len().min(first + span)).step_by(2) {
                    let mv: Vec<_> = moves[..i].to_vec();
                    engine.set_position(fen, &mv).unwrap();
                    let pos = engine.pos;
                    if pos.legal_moves().len == 0 { break }
                    put(probe().unwrap(), 3, pos.stm as u8, 0, 0, 0, 0, 0, i, [0; 6], sig(&pos), order[k] as u32);
                    let res = engine.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
                    probe().unwrap().nodes += res.nodes;
                }
            }
            let p = probe().unwrap();
            p.out.flush().unwrap();
            p.fens.flush().unwrap();
            println!("part {part} records {} rows {} seen {:?} nodes {}", p.n, p.rows, p.seen, p.nodes);
        }
        "judge" => {
            let text = std::fs::read_to_string(&args[1]).unwrap();
            let nodes = arg(args, 3);
            let mut out = BufWriter::new(File::create(&args[2]).unwrap());
            let mut engine = Engine::new(4, 1);
            for fen in text.lines() {
                engine.new_game();
                engine.set_position(fen, &[]).unwrap();
                let pos = engine.pos;
                let (mut score, mut noisy) = (i16::MIN, 1u8);
                if pos.legal_moves().len > 0 {
                    let r = engine.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
                    score = r.score.clamp(-32000, 32000) as i16;
                    noisy = r.best.is_noisy() as u8;
                }
                out.write_all(&score.to_le_bytes()).unwrap();
                out.write_all(&[noisy, 0]).unwrap();
            }
        }
        _ => panic!("tm run|judge"),
    }
}
