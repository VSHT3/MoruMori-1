//! What new inputs would cost (`--features threat-stats`): changed rows a move
//! and active rows for some families, and how often a table of pawns and kings
//! knows a position. A count, no part of the engine.
use crate::position::Position;
use crate::types::*;
use std::sync::Mutex;

const NAMES: [&str; 12] = ["pp", "pass+kings", "pass+dist", "pass+state", "pass+rooks", "files", "three files", "shelter", "material", "rook+file", "pawn+kinds", "pass"];
const F: usize = NAMES.len();
struct Sum { push: [f64; 4], ch: [[f64; 4]; F], act: [[f64; 4]; F], ply: [[f64; 4]; F], ev: [f64; 4], hit: [[[f64; 4]; 5]; 3], tab: Vec<Vec<u64>> }
static S: Mutex<Option<Sum>> = Mutex::new(None);

struct V { u: [u64; 6], t: [u64; 6], up: u64, tp: u64, ku: usize, kt: usize }
fn mir(b: u64) -> u64 { b.swap_bytes().reverse_bits() }
fn ahead(s: usize, w: usize) -> u64 { let (f, r) = (s & 7, s >> 3); let mut o = 0; for q in r + 1..8 { for g in f.saturating_sub(w)..=(f + w).min(7) { o |= 1u64 << (q * 8 + g); } } o }
fn each(mut b: u64, mut f: impl FnMut(usize)) { while b != 0 { f(pop_lsb(&mut b)); } }
fn view(p: &Position, v: usize) -> V {
    let mut o = V { u: [0; 6], t: [0; 6], up: 0, tp: 0, ku: 0, kt: 0 };
    let m = (p.king_sq(v) & 7) >= 4;
    for k in 0..6 {
        let g = |b: u64| { let b = if v == BLACK { b.swap_bytes() } else { b }; if m { mir(b) } else { b } };
        o.u[k] = g(p.pieces[k] & p.colors[v]);
        o.t[k] = g(p.pieces[k] & p.colors[v ^ 1]);
    }
    o.ku = o.u[KING].trailing_zeros() as usize;
    o.kt = o.t[KING].trailing_zeros() as usize;
    let (uf, tf) = (o.u[PAWN].swap_bytes(), o.t[PAWN].swap_bytes());
    each(o.u[PAWN], |s| if ahead(s, 1) & o.t[PAWN] == 0 { o.up |= 1 << s });
    let mut tp = 0; each(tf, |s| if ahead(s, 1) & uf == 0 { tp |= 1u64 << (s ^ 56) }); o.tp = tp;
    o
}
fn dist(a: usize, b: usize) -> usize { ((a & 7) as i32 - (b & 7) as i32).unsigned_abs().max(((a >> 3) as i32 - (b >> 3) as i32).unsigned_abs()) as usize }
fn files(p: u64) -> usize { let mut p = p | p >> 32; p |= p >> 16; p |= p >> 8; (p & 255) as usize }
fn feats(v: &V) -> [Vec<usize>; F] {
    let mut o: [Vec<usize>; F] = std::array::from_fn(|_| Vec::new());
    let all = v.u[PAWN] | v.t[PAWN];
    let col = |s: usize| (v.t[PAWN] >> s & 1) as usize;
    each(all, |a| each(all & (u64::MAX << a << 1), |b| if ((a & 7) as i32 - (b & 7) as i32).abs() <= 1 { o[0].push((a * 64 + b) * 4 + 2 * col(a) + col(b)) }));
    let occ = |c: usize| (0..6).fold(0, |x, k| x | if c == 0 { v.u[k] } else { v.t[k] });
    let (uo, to) = (occ(0), occ(1));
    for c in 0..2 {
        let (p, me, op, kme, kop, rme, rop) = if c == 0 { (v.up, uo, to, v.ku, v.kt, v.u[ROOK], v.t[ROOK]) } else { (v.tp, to, uo, v.kt, v.ku, v.t[ROOK], v.u[ROOK]) };
        each(p, |s| {
            let q = if c == 0 { s } else { s ^ 56 };
            let stop = if c == 0 { s + 8 } else { s - 8 };
            let fr = if c == 0 { ahead(s, 0) } else { ahead(s ^ 56, 0).swap_bytes() };
            let bh = (0x0101010101010101u64 << (s & 7)) & !fr & !(1 << s);
            o[1].push((c * 64 + s) * 128 + kop); o[1].push((c * 64 + s) * 128 + 64 + kme);
            o[2].push(((c * 8 + (q >> 3)) * 8 + dist(kop, stop)) * 8 + dist(kme, stop));
            let z = if op >> stop & 1 != 0 { 2 } else if me >> stop & 1 != 0 { 1 } else if fr & (me | op) == 0 { 3 } else { 0 };
            o[3].push((c * 64 + s) * 4 + z);
            let b = |x: u64| (x != 0) as usize;
            o[4].push((c * 64 + s) * 16 + b(rme & bh) + 2 * b(rop & bh) + 4 * b(rme & fr) + 8 * b(rop & fr));
            o[11].push(c * 64 + s);
        });
        each(rme, |s| { let m = 0x0101010101010101u64 << (s & 7); o[9].push((c * 64 + s) * 4 + 2 * ((v.u[PAWN] & m != 0) as usize) + (v.t[PAWN] & m != 0) as usize) });
        let (mp, op, k) = if c == 0 { (v.u[PAWN], v.t[PAWN], v.ku) } else { (v.t[PAWN].swap_bytes(), v.u[PAWN].swap_bytes(), v.kt ^ 56) };
        let kr = (k >> 3).min(3);
        for d in 0..3usize { let f = (k & 7) + d; if f < 1 || f > 8 { continue; } let m = (0x0101010101010101u64 << (f - 1)) & (!0 << (8 * kr)); let r = |b: u64| if b != 0 { b.trailing_zeros() as usize >> 3 } else { 0 };
            o[7].push((((c * 3 + d) * 8 + (k & 7)) * 4 + kr) * 49 + r(mp & m) * 7 + r(op & m)); }
        each(mp, |s| { let f = 0x0101010101010101u64 << (s & 7); let ad = ahead(s & 7, 1) | 0xffu64 & (ahead(s & 7, 1) >> 8); let ad = ad & !f; let sp = ahead(s, 1);
            let (iso, opp, ps, cd) = (mp & ad == 0, op & ahead(s, 0) != 0, op & sp == 0, (op & sp & ad).count_ones() <= (mp & ad).count_ones());
            o[10].push((c * 64 + s) * 16 + iso as usize * 8 + opp as usize * 4 + ps as usize * 2 + cd as usize) });
    }
    o[5].push(files(v.u[PAWN])); o[5].push(256 + files(v.t[PAWN]));
    let st: [usize; 8] = std::array::from_fn(|f| { let m = 0x0101010101010101u64 << f; ((v.u[PAWN] & m).count_ones().min(2) * 3 + (v.t[PAWN] & m).count_ones().min(2)) as usize });
    for f in 0..6 { o[6].push(((f * 9 + st[f]) * 9 + st[f + 1]) * 9 + st[f + 2]); }
    let sig = |x: &[u64; 6]| ((x[KNIGHT] | x[BISHOP]).count_ones().min(3) * 6 + x[ROOK].count_ones().min(2) * 2 + (x[QUEEN] != 0) as u32) as usize;
    let d = (v.u[PAWN].count_ones() as i32 - v.t[PAWN].count_ones() as i32).clamp(-3, 3) + 3;
    o[8].push((sig(&v.u) * 24 + sig(&v.t)) * 7 + d as usize);
    o
}
fn phase(p: &Position) -> usize { match p.occ().count_ones() { 0..=10 => 0, 11..=16 => 1, 17..=24 => 2, _ => 3 } }
fn sum(f: impl FnOnce(&mut Sum)) { let mut g = S.lock().unwrap(); f(g.get_or_insert_with(|| Sum { push: [0.; 4], ch: [[0.; 4]; F], act: [[0.; 4]; F], ply: [[0.; 4]; F], ev: [0.; 4], hit: [[[0.; 4]; 5]; 3], tab: (0..15).map(|i| vec![0; 1024 << (2 * (i % 5))]).collect() })); }
pub fn pushed(prev: &Position, mv: Move) {
    let mut next = *prev; next.make(mv);
    sum(|s| { let h = phase(&next); s.push[h] += 1.;
        for v in 0..2 { if ((prev.king_sq(v) & 7) >= 4) != ((next.king_sq(v) & 7) >= 4) { continue; }
            let (a, b) = (feats(&view(prev, v)), feats(&view(&next, v)));
            for f in 0..F { let n = a[f].iter().filter(|x| !b[f].contains(x)).count() + b[f].iter().filter(|x| !a[f].contains(x)).count(); s.ch[f][h] += n as f64 / 2.; s.ply[f][h] += (n > 0) as u8 as f64 / 2.; s.act[f][h] += b[f].len() as f64 / 2.; } } });
}
pub fn asked(p: &Position) {
    let k = |c: usize| (p.king_sq(c) as u64 + 1 + 64 * c as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let keys = [p.pawn_hash ^ k(0) ^ k(1), p.pawn_hash ^ k(0) ^ k(1) ^ (p.stm as u64 * 0x1234_5678_9ABC_DEF1), p.pawn_hash];
    sum(|s| { let h = phase(p); s.ev[h] += 1.; for (i, &key) in keys.iter().enumerate() { for z in 0..5 { let t = &mut s.tab[i * 5 + z]; let at = key as usize & (t.len() - 1); if t[at] == key { s.hit[i][z][h] += 1.; } else { t[at] = key; } } } });
}
pub fn print() {
    sum(|s| {
        let all = |x: &[f64; 4], n: &[f64; 4]| { let t: f64 = x.iter().sum::<f64>() / n.iter().sum::<f64>(); let mut o = format!("{t:7.3} |"); for i in 0..4 { o += &format!(" {:7.3}", x[i] / n[i].max(1.)); } o };
        println!("moves by men (to 10, 16, 24, more): {:?}", s.push);
        for f in 0..F { println!("{:<12} rows changed a move and view {}   moves with a change {}   active {}", NAMES[f], all(&s.ch[f], &s.push), all(&s.ply[f], &s.push), all(&s.act[f], &s.push)); }
        for (i, n) in ["pawns, kings", "and the mover", "pawns only"].iter().enumerate() { for z in 0..5 { println!("{n:<14} {:>7} entries known {}", 1024 << (2 * z), all(&s.hit[i][z], &s.ev)); } }
    });
}
