//! Shadow measurement (never merged): which evaluations a guess could replace.
use crate::position::{Position, SEE_VALUE};
use crate::types::*;

pub const K: [f32; 7] = [0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0];
pub const V: usize = 5;
pub const G: usize = K.len() * V;
const N: usize = 12 * 64 * 7 + 2;

#[derive(Clone)]
struct One {
    mean: Vec<f32>,
    err: Vec<f32>,
    two: Vec<f32>,
    scale: [f32; MAX_PLY + 8],
    ps: Vec<f32>,
    pe: f32,
    val: [f32; MAX_PLY + 8],
    unc: [f32; MAX_PLY + 8],
    sib: [(f32, f32); MAX_PLY + 8],
    // [site][high/low][skipped, wrong]
    n: [[[u64; 2]; 2]; 2],
    sq: [f64; 3],
    side: u64,
}
#[derive(Clone, Copy)]
pub struct Mv { ft: usize, idx: usize, add: [(u16, f32); 3] }
pub struct Lab {
    g: Vec<One>,
    mv: [Mv; MAX_PLY + 8],
    pub evals: [u64; 2],
    pub fresh: [bool; MAX_PLY + 8],
    pub pend: bool,
    pub perfect: [u64; 4],
}
impl Lab {
    pub fn new() -> Lab {
        let mut mean = vec![0.0; N];
        let mut ps = vec![0.0; 768];
        for i in 0..N - 2 {
            let (v, pc) = (i % 7, i / 448);
            let gain = if v < 6 { SEE_VALUE[v] as f32 } else { 0.0 };
            mean[i] = if pc < 6 { gain } else { -gain };
        }
        for pc in 0..12 { for sq in 0..64 { let v = SEE_VALUE[pc % 6] as f32; ps[pc * 64 + sq] = if pc % 6 == KING { 0.0 } else if pc < 6 { v } else { -v }; } }
        let o = One { mean, err: vec![60.0; N * 4], two: vec![0.0; 4096 * 7], scale: [1.0; MAX_PLY + 8], ps, pe: 60.0, val: [0.0; MAX_PLY + 8], unc: [1e6; MAX_PLY + 8], sib: [(0.0, 0.0); MAX_PLY + 8], n: Default::default(), sq: [0.0; 3], side: 0 };
        Lab { g: vec![o; G], mv: [Mv { ft: 0, idx: N - 1, add: [(0, 0.0); 3] }; MAX_PLY + 8], evals: [0; 2], fresh: [false; MAX_PLY + 8], pend: false, perfect: [0; 4] }
    }
    pub fn clear(&mut self) { let n = Lab::new(); for (o, f) in self.g.iter_mut().zip(n.g) { let (a, b, c) = (o.n, o.sq, o.side); *o = f; o.n = a; o.sq = b; o.side = c; } }
    pub fn push(&mut self, ply: usize, pos: &Position, mv: Option<Move>) {
        let mut m = Mv { ft: 0, idx: N - 2 + pos.stm, add: [(0, 0.0); 3] };
        if let Some(mv) = mv {
            let pc = pos.piece_on(mv.from());
            let v = if mv.is_en_passant() { PAWN } else if mv.is_capture() { pos.piece_on(mv.to()) % 6 } else { 6 };
            m.ft = mv.from_to() * 7 + v;
            m.idx = (pc * 64 + mv.to()) * 7 + v;
            let placed = if mv.is_promo() { pos.stm * 6 + mv.promo_type() } else { pc };
            m.add = [((placed * 64 + mv.to()) as u16, 1.0), ((pc * 64 + mv.from()) as u16, -1.0), (0, 0.0)];
            if v < 6 { m.add[2] = ((((pos.stm ^ 1) * 6 + v) * 64 + if mv.is_en_passant() { mv.to() ^ 8 } else { mv.to() }) as u16, -1.0); }
        }
        self.mv[ply] = m;
        self.fresh[ply] = false;
        for (i, o) in self.g.iter_mut().enumerate() {
            let v = i / K.len();
            let (d, e) = delta(o, v, &m, ply);
            o.val[ply] = o.val[ply - 1] + d;
            o.scale[ply] = if v >= 3 { 1.0 + o.val[ply].abs().min(1500.0) / 400.0 } else { 1.0 };
            o.unc[ply] = o.unc[ply - 1] + e * o.scale[ply];
            o.sib[ply + 1] = (0.0, 0.0);
        }
    }
    /// Guess for the side to move and its margin.
    pub fn get(&self, g: usize, ply: usize, stm: usize) -> (i32, i32) {
        let o = &self.g[g];
        let s = if stm == WHITE { 1.0 } else { -1.0 };
        ((o.val[ply] * s) as i32, (o.unc[ply] * K[g % K.len()] + 10.0).min(1e6) as i32)
    }
    pub fn know(&mut self, g: usize, ply: usize, stm: usize, raw: i32) {
        let o = &mut self.g[g];
        let t = if stm == WHITE { raw } else { -raw } as f32;
        if ply > 0 && o.unc[ply - 1] == 0.0 && o.unc[ply] != 0.0 {
            let v = g / K.len();
            let m = self.mv[ply];
            let e = (t - o.val[ply]).clamp(-400.0, 400.0);
            o.sq[0] += 1.0; o.sq[1] += e.abs() as f64; o.sq[2] += (e * e) as f64;
            let full = t - o.val[ply - 1];
            let own = o.mean[m.idx] + if v >= 4 { o.two[m.ft] } else { 0.0 };
            let at = slot(o, v, &m, ply);
            o.err[at] += (e.abs() / o.scale[ply] - o.err[at]) / 16.0;
            let b = (full - own).clamp(-300.0, 300.0);
            // What the siblings share is not the move's.
            let s = o.sib[ply]; let sib = if v == 0 { 0.0 } else { s.0 / (s.1 + 1.0) };
            let u = if v == 1 { b } else { b - sib };
            o.mean[m.idx] += u / 16.0;
            if v >= 4 { o.two[m.ft] += (u - o.two[m.ft] * 0.25) / 16.0; }
            o.sib[ply].0 += b; o.sib[ply].1 += 1.0;
        }
        o.val[ply] = t;
        o.unc[ply] = 0.0;
        o.sib[ply + 1] = (0.0, 0.0);
    }
    pub fn side(&mut self, g: usize, wrong: bool) { self.g[g].side += wrong as u64; }
    pub fn known(&self, g: usize, ply: usize) -> bool { self.g[g].unc[ply] == 0.0 }
    pub fn count(&mut self, g: usize, site: usize, low: usize, wrong: bool) { let n = &mut self.g[g].n[site][low]; n[0] += 1; n[1] += wrong as u64; }
    pub fn print(&self) {
        let t = self.evals[0] + self.evals[1];
        eprintln!("evaluations: quiescence {} main {}; perfect guess: q high {:.1}% main high {:.1}% q low at most {:.1}% main low {:.1}%", self.evals[0], self.evals[1], 100.0 * self.perfect[0] as f64 / t as f64, 100.0 * self.perfect[1] as f64 / t as f64, 100.0 * self.perfect[2] as f64 / t as f64, 100.0 * self.perfect[3] as f64 / t as f64);
        for g in 0..G {
            let o = &self.g[g]; let p = |a: u64| 100.0 * a as f64 / t as f64;
            let (s, w) = o.n.iter().flatten().fold((0, 0), |x, y| (x.0 + y[0], x.1 + y[1]));
            eprintln!("v{} k{:.1}: skip {:5.2}% flips {:5.2}% wrong side {:5.2}% | q high {:5.2} ({:.2}) low {:5.2} ({:.2}) main high {:5.2} ({:.2}) low {:5.2} ({:.2}) | abs err {:.1}", g / K.len(), K[g % K.len()], p(s), 100.0 * w as f64 / s.max(1) as f64, 100.0 * o.side as f64 / s.max(1) as f64,
                p(o.n[0][0][0]), 100.0 * o.n[0][0][1] as f64 / o.n[0][0][0].max(1) as f64, p(o.n[0][1][0]), 100.0 * o.n[0][1][1] as f64 / o.n[0][1][0].max(1) as f64,
                p(o.n[1][0][0]), 100.0 * o.n[1][0][1] as f64 / o.n[1][0][0].max(1) as f64, p(o.n[1][1][0]), 100.0 * o.n[1][1][1] as f64 / o.n[1][1][0].max(1) as f64, o.sq[1] / o.sq[0]);
        }
    }
}
fn slot(o: &One, v: usize, m: &Mv, ply: usize) -> usize {
    if v < 3 { m.idx } else { m.idx + N * match o.sib[ply].1 as usize { 0 => 0, 1 => 1, 2..=4 => 2, _ => 3 } }
}
/// 0 move table; 1 and what the siblings share; 2 with the shared part kept
/// out of the table; 3 errors by the number of siblings and the size of the
/// evaluation; 4 and a second table by from-to.
fn delta(o: &One, v: usize, m: &Mv, ply: usize) -> (f32, f32) {
    let s = o.sib[ply]; let sib = if v == 0 { 0.0 } else { s.0 / (s.1 + 1.0) };
    (o.mean[m.idx] + sib + if v >= 4 { o.two[m.ft] } else { 0.0 }, o.err[slot(o, v, m, ply)])
}
