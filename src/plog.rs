//! Scratch probe: logs evaluations and node results.
use crate::position::Position;
use std::fs::File;
use std::io::{BufWriter, Write};
static mut GATE: Option<BufWriter<File>> = None;
static mut NODE: Option<BufWriter<File>> = None;
static mut N: u32 = 0;
static mut SEEN: u64 = 0;
pub fn init() {
    unsafe {
        if let Ok(p) = std::env::var("GATE_LOG") { GATE = Some(BufWriter::new(File::create(p).unwrap())); }
        if let Ok(p) = std::env::var("NODE_LOG") { NODE = Some(BufWriter::new(File::create(p).unwrap())); }
    }
}
#[allow(static_mut_refs)]
pub fn flush() { unsafe { if let Some(w) = GATE.as_mut() { w.flush().unwrap(); } if let Some(w) = NODE.as_mut() { w.flush().unwrap(); } } }
#[allow(static_mut_refs)]
pub fn online() -> bool { unsafe { NODE.is_some() } }
pub fn count() -> u32 { unsafe { N } }
#[allow(static_mut_refs)]
pub fn mark() { unsafe { if let Some(w) = NODE.as_mut() { w.write_all(&[255u8; 1536 + 32]).unwrap(); } N = 0; } }
#[allow(static_mut_refs)]
pub fn gate(kind: i32, depth: i32, alpha: i32, beta: i32, raw: i32, corr: i32, pos: &Position) {
    unsafe {
        if let Some(w) = GATE.as_mut() {
            SEEN += 1;
            if SEEN % 37 == 0 {
                writeln!(w, "{kind}|{depth}|{alpha}|{beta}|{raw}|{corr}|{}", pos.fen()).unwrap();
            }
        }
    }
}
#[allow(static_mut_refs)]
pub fn node(entry: u32, pieces: u32, raw: i32, stat: i32, best: i32, depth: i32, bound: i32, a: &[i16], b: &[i16]) {
    unsafe {
        let w = NODE.as_mut().unwrap();
        for v in [entry as i32, N as i32, pieces as i32, raw, stat, best, depth, bound] { w.write_all(&v.to_le_bytes()).unwrap(); }
        let mut h = [0u8; 1536];
        for (i, v) in a.iter().chain(b.iter()).enumerate() { h[i] = (*v).clamp(0, 255) as u8; }
        w.write_all(&h).unwrap();
        N += 1;
    }
}

static mut DUMP: Option<BufWriter<File>> = None;
static mut FENS: Option<BufWriter<File>> = None;
pub static mut EVERY: u64 = 500;
pub static mut ROOT: i32 = 0;
static mut D: u64 = 0;
#[allow(static_mut_refs)]
pub fn dump(v: [&[i16]; 2], pos: &Position, ply: usize, raw: i32, thr: i32, depth: i32) {
    unsafe {
        let Some(w) = DUMP.as_mut() else { return };
        D += 1;
        if D % EVERY != 0 { return; }
        for x in [ROOT, D as i32, pos.stm as i32, ply as i32, pos.occ().count_ones() as i32, raw, thr, depth] { w.write_all(&x.to_le_bytes()).unwrap(); }
        let mut h = [0u8; 1536];
        for (i, x) in v[0].iter().chain(v[1].iter()).enumerate() { h[i] = (*x).clamp(0, 255) as u8; }
        w.write_all(&h).unwrap();
        if let Some(f) = FENS.as_mut() { writeln!(f, "{}", pos.fen()).unwrap(); }
    }
}
/// lab FENS NODES EVERY OUT
#[allow(static_mut_refs)]
pub fn lab(a: &[String]) {
    let nodes: u64 = a[1].parse().unwrap();
    unsafe { EVERY = a[2].parse().unwrap(); DUMP = Some(BufWriter::new(File::create(&a[3]).unwrap())); FENS = Some(BufWriter::new(File::create(format!("{}.fen", a[3])).unwrap())); }
    let mut e = crate::uci::Engine::new(64, 1);
    let mut total = 0;
    for (i, fen) in std::fs::read_to_string(&a[0]).unwrap().lines().enumerate() {
        e.new_game();
        e.set_position(fen, &[]).unwrap();
        unsafe { ROOT = i as i32; }
        total += e.go_sync(crate::search::Limits { nodes: Some(nodes), silent: true, ..Default::default() }).nodes;
    }
    println!("nodes {total}");
    use crate::nnue::*;
    unsafe {
        DUMP.as_mut().unwrap().flush().unwrap(); FENS.as_mut().unwrap().flush().unwrap();
        for d in 0..4 {
            let h = &O_HIST[d]; let n: u64 = h.iter().sum(); let mut c = 0; let mut q = [0usize; 3];
            for (b, v) in h.iter().enumerate() { c += v; for (k, f) in [0.5, 0.9, 0.99].iter().enumerate() { if q[k] == 0 && c as f64 >= f * n as f64 { q[k] = (b + 1) * 5; } } }
            println!("anchor {} plies back: n {n} |err| p50 <{} p90 <{} p99 <{}", d + 1, q[0], q[1], q[2]);
        }
        for g in 0..OG { let o = &OR[g]; let z = &OR[0];
            println!("T {:>6}: skip {:.1}% of evals, wrong side {:.2}% of skipped, accumulator steps {:.1}%, refreshes {:.1}%", OT[g], 100.0*o.skips as f64/o.total as f64, 100.0*o.wrong as f64/o.skips.max(1) as f64, 100.0*o.steps as f64/z.steps as f64, 100.0*o.refr as f64/z.refr as f64); }
    }
}
/// label FENS NODES OUT: raw evaluation, deep score (side to move), best move noisy
pub fn label(a: &[String]) {
    let nodes: u64 = a[1].parse().unwrap();
    let mut out = BufWriter::new(File::create(&a[2]).unwrap());
    let mut e = crate::uci::Engine::new(4, 1);
    for fen in std::fs::read_to_string(&a[0]).unwrap().lines() {
        e.new_game();
        e.set_position(fen, &[]).unwrap();
        let raw = if e.pos.in_check() { 32000 } else { crate::nnue::evaluate_fresh(crate::nnue::network().unwrap(), &e.pos) };
        let r = e.go_sync(crate::search::Limits { soft_nodes: Some(nodes), nodes: Some(nodes * 8), silent: true, ..Default::default() });
        writeln!(out, "{} {} {}", raw, r.score, r.best.is_noisy() as i32).unwrap();
    }
}
use crate::attacks::*;
use crate::types::*;
/// What side `us` could win next move: 0 nothing, 1 a pawn, 2 a minor piece, 3 a rook, 4 a queen; and how many such targets.
#[inline]
pub fn hanging(pos: &Position, us: usize) -> (u8, u32) {
    let occ = pos.occ();
    let (me, en) = (pos.colors[us], pos.colors[us ^ 1]);
    let set = |mut b: u64, pt: usize| { let mut a = 0; while b != 0 { a |= piece_attacks(pt, pop_lsb(&mut b), occ); } a };
    let mut pawns = 0; let mut b = pos.pieces[PAWN] & me; while b != 0 { pawns |= pawn_attacks(us, pop_lsb(&mut b)); }
    let minors = set(pos.pieces[KNIGHT] & me, KNIGHT) | set(pos.pieces[BISHOP] & me, BISHOP);
    let rooks = set(pos.pieces[ROOK] & me, ROOK);
    let rest = set(pos.pieces[QUEEN] & me, QUEEN) | set(pos.pieces[KING] & me, KING);
    let def = pos.attacks_by(us ^ 1);
    let (q, r) = (pos.pieces[QUEEN] & en, pos.pieces[ROOK] & en);
    let m = (pos.pieces[KNIGHT] | pos.pieces[BISHOP]) & en;
    let w = (pawns & (q | r | m)) | (minors & (q | r)) | (rooks & q) | ((pawns | minors | rooks | rest) & en & !pos.pieces[KING] & !def);
    let l = if w & q != 0 { 4 } else if w & r != 0 { 3 } else if w & m != 0 { 2 } else if w != 0 { 1 } else { 0 };
    (l, w.count_ones())
}
pub fn flag(pos: &Position) -> u8 {
    let (a, _) = hanging(pos, pos.stm);
    let (b, n) = hanging(pos, pos.stm ^ 1);
    a | b << 3 | ((n > 1) as u8) << 6
}
pub fn flags(a: &[String]) {
    let data = std::fs::read(&a[0]).unwrap();
    let out: Vec<u8> = if a[0].ends_with(".fen") {
        std::str::from_utf8(&data).unwrap().lines().map(|f| flag(&Position::from_fen(f).unwrap())).collect()
    } else {
        data.chunks_exact(32).map(|r| flag(&crate::relabel::record_position(r))).collect()
    };
    std::fs::write(&a[1], out).unwrap();
}
