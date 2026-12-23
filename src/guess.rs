//! Shadow measurement (never merged): which evaluations a guess could replace.
use crate::position::{Position, SEE_VALUE};
use crate::types::*;

pub const K: [f32; 7] = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0];
pub const V: usize = 4;
pub const G: usize = K.len() * V;
const N: usize = 12 * 64 * 7 + 2;

#[derive(Clone)]
struct One {
    mean: Vec<f32>,
    err: Vec<f32>,
    ps: Vec<f32>,
    pe: f32,
    val: [f32; MAX_PLY + 8],
    unc: [f32; MAX_PLY + 8],
    sib: [(f32, f32); MAX_PLY + 8],
    // [site][high/low][skipped, wrong]
    n: [[[u64; 2]; 2]; 2],
    sq: [f64; 3],
}
#[derive(Clone, Copy)]
pub struct Mv { idx: usize, add: [(u16, f32); 3] }
pub struct Lab {
    g: Vec<One>,
    mv: [Mv; MAX_PLY + 8],
    pub evals: [u64; 2],
    pub fresh: [bool; MAX_PLY + 8],
    pub pend: bool,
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
        let o = One { mean, err: vec![60.0; N], ps, pe: 60.0, val: [0.0; MAX_PLY + 8], unc: [1e6; MAX_PLY + 8], sib: [(0.0, 0.0); MAX_PLY + 8], n: Default::default(), sq: [0.0; 3] };
        Lab { g: vec![o; G], mv: [Mv { idx: N - 1, add: [(0, 0.0); 3] }; MAX_PLY + 8], evals: [0; 2], fresh: [false; MAX_PLY + 8], pend: false }
    }
    pub fn clear(&mut self) { let n = Lab::new(); for (o, f) in self.g.iter_mut().zip(n.g) { let (a, b) = (o.n, o.sq); *o = f; o.n = a; o.sq = b; } }
    pub fn push(&mut self, ply: usize, pos: &Position, mv: Option<Move>) {
        let mut m = Mv { idx: N - 2 + pos.stm, add: [(0, 0.0); 3] };
        if let Some(mv) = mv {
            let pc = pos.piece_on(mv.from());
            let v = if mv.is_en_passant() { PAWN } else if mv.is_capture() { pos.piece_on(mv.to()) % 6 } else { 6 };
            m.idx = (pc * 64 + mv.to()) * 7 + v;
            let placed = if mv.is_promo() { pos.stm * 6 + mv.promo_type() } else { pc };
            m.add = [((placed * 64 + mv.to()) as u16, 1.0), ((pc * 64 + mv.from()) as u16, -1.0), (0, 0.0)];
            if v < 6 { m.add[2] = ((((pos.stm ^ 1) * 6 + v) * 64 + if mv.is_en_passant() { mv.to() ^ 8 } else { mv.to() }) as u16, -1.0); }
        }
        self.mv[ply] = m;
        self.fresh[ply] = false;
        for (i, o) in self.g.iter_mut().enumerate() {
            let d = delta(o, i / K.len(), &m, ply);
            o.val[ply] = o.val[ply - 1] + d.0;
            o.unc[ply] = o.unc[ply - 1] + d.1;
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
            if v == 2 {
                for (i, w) in m.add { o.ps[i as usize] += 0.02 * w * e; }
                o.pe += (e.abs() - o.pe) / 256.0;
            } else {
                o.mean[m.idx] += (t - o.val[ply - 1] - o.mean[m.idx]).clamp(-400.0, 400.0) / 16.0;
            }
            o.err[m.idx] += (e.abs() - o.err[m.idx]) / 16.0;
            if v != 0 { let b = t - o.val[ply - 1] - if v == 2 { m.add.iter().map(|&(i, w)| w * o.ps[i as usize]).sum() } else { o.mean[m.idx] }; o.sib[ply].0 += b.clamp(-300.0, 300.0); o.sib[ply].1 += 1.0; }
        }
        o.val[ply] = t;
        o.unc[ply] = 0.0;
        o.sib[ply + 1] = (0.0, 0.0);
    }
    pub fn known(&self, g: usize, ply: usize) -> bool { self.g[g].unc[ply] == 0.0 }
    pub fn count(&mut self, g: usize, site: usize, low: usize, wrong: bool) { let n = &mut self.g[g].n[site][low]; n[0] += 1; n[1] += wrong as u64; }
    pub fn print(&self) {
        let t = self.evals[0] + self.evals[1];
        eprintln!("evaluations: quiescence {} main {}", self.evals[0], self.evals[1]);
        for g in 0..G {
            let o = &self.g[g]; let p = |a: u64| 100.0 * a as f64 / t as f64;
            let (s, w) = o.n.iter().flatten().fold((0, 0), |x, y| (x.0 + y[0], x.1 + y[1]));
            eprintln!("v{} k{:.1}: skip {:5.2}% wrong {:5.2}% | q high {:5.2} ({:.2}) low {:5.2} ({:.2}) main high {:5.2} ({:.2}) low {:5.2} ({:.2}) | abs err {:.1}", g / K.len(), K[g % K.len()], p(s), 100.0 * w as f64 / s.max(1) as f64,
                p(o.n[0][0][0]), 100.0 * o.n[0][0][1] as f64 / o.n[0][0][0].max(1) as f64, p(o.n[0][1][0]), 100.0 * o.n[0][1][1] as f64 / o.n[0][1][0].max(1) as f64,
                p(o.n[1][0][0]), 100.0 * o.n[1][0][1] as f64 / o.n[1][0][0].max(1) as f64, p(o.n[1][1][0]), 100.0 * o.n[1][1][1] as f64 / o.n[1][1][0].max(1) as f64, o.sq[1] / o.sq[0]);
        }
    }
}
fn delta(o: &One, v: usize, m: &Mv, ply: usize) -> (f32, f32) {
    let s = o.sib[ply]; let sib = s.0 / (s.1 + if v == 3 { 3.0 } else { 1.0 });
    match v {
        0 => (o.mean[m.idx], o.err[m.idx]),
        2 => (m.add.iter().map(|&(i, w)| w * o.ps[i as usize]).sum::<f32>() + sib, o.err[m.idx]),
        _ => (o.mean[m.idx] + sib, o.err[m.idx]),
    }
}
