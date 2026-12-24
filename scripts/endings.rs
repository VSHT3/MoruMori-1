// tb.rs: our own win/draw/loss tables for few men, by working backwards from the ends. EndLabels, 2026-12-24. No outside table, code or number.
// tb THREADS MEN [ONLY...] OUTDIR : builds every material with up to MEN men (or only those named and what they need).
// A table: one byte per (squares, side to move): 0 the side to move loses, 1 draw, 2 it wins, 255 not legal. No en passant, no fifty-move rule, no castling.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;
const KN: [(i32, i32); 8] = [(1, 2), (2, 1), (-1, 2), (-2, 1), (1, -2), (2, -1), (-1, -2), (-2, -1)];
const DI: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
const P: u8 = 0; const N: u8 = 1; const B: u8 = 2; const R: u8 = 3; const Q: u8 = 4; const K: u8 = 5;
const LOSS: u8 = 253; const WIN: u8 = 254; const BAD: u8 = 255; const LOSS2: u8 = 249; const WIN2: u8 = 250; const DRAW: u8 = 252;
type Tables = HashMap<(Vec<u8>, Vec<u8>), Vec<u8>>;
fn step(s: usize, d: (i32, i32)) -> Option<usize> { let (f, r) = ((s & 7) as i32 + d.0, (s >> 3) as i32 + d.1); if f < 0 || f > 7 || r < 0 || r > 7 { None } else { Some((r * 8 + f) as usize) } }
fn dirs(t: u8) -> &'static [(i32, i32)] { match t { B => &DI[4..], R => &DI[..4], _ => &DI } }
#[derive(Clone, Copy)]
struct Pos { n: usize, sq: [u8; 6], col: [u8; 6], ty: [u8; 6], occ: u64, stm: u8 } // men 0 and 1 are the kings, White first
impl Pos {
    fn attacked(&self, s: usize, by: u8, gone: usize) -> bool { // by a man of `by`, man `gone` taken off
        let occ = if gone < 6 { self.occ & !(1 << self.sq[gone]) } else { self.occ };
        for i in 0..self.n {
            if self.col[i] != by || i == gone { continue; }
            let a = self.sq[i] as usize; if a == s { continue; }
            let (df, dr) = ((s & 7) as i32 - (a & 7) as i32, (s >> 3) as i32 - (a >> 3) as i32);
            match self.ty[i] {
                P => if df.abs() == 1 && dr == if by == 0 { 1 } else { -1 } { return true; },
                N => if df * df + dr * dr == 5 { return true; },
                K => if df.abs() <= 1 && dr.abs() <= 1 { return true; },
                t => {
                    let straight = df == 0 || dr == 0; let slant = df.abs() == dr.abs();
                    if !(straight && t != B || slant && t != R) { continue; }
                    let d = (df.signum(), dr.signum()); let mut x = step(a, d).unwrap(); let mut free = true;
                    while x != s { if occ >> x & 1 != 0 { free = false; break; } x = step(x, d).unwrap(); }
                    if free { return true; }
                }
            }
        }
        false
    }
    // squares man i reaches; `back`: for taking a move back (pawns step backwards, nothing is taken)
    fn reach(&self, i: usize, back: bool, out: &mut [u8; 32]) -> usize {
        let (s, mut n) = (self.sq[i] as usize, 0); let mut add = |x: usize| { out[n] = x as u8; n += 1; };
        match self.ty[i] {
            P => {
                let up = if (self.col[i] == 0) != back { 1 } else { -1 }; let home = if self.col[i] == 0 { 1 } else { 6 };
                if let Some(x) = step(s, (0, up)) { if self.occ >> x & 1 == 0 {
                    if !back || (x >> 3 != 0 && x >> 3 != 7) { add(x); }
                    let two = if back { (s >> 3) as i32 + 2 * up == home } else { (s >> 3) as i32 == home };
                    if two { let y = step(x, (0, up)).unwrap(); if self.occ >> y & 1 == 0 { add(y); } }
                } }
                if !back { for df in [-1, 1] { if let Some(x) = step(s, (df, up)) { if self.man(x).map_or(false, |j| self.col[j] != self.col[i]) { add(x); } } } }
            }
            t => {
                let slide = t != N && t != K; let ds: &[(i32, i32)] = if t == N { &KN } else { dirs(t) };
                for &d in ds { let mut x = s; while let Some(y) = step(x, d) {
                    if self.occ >> y & 1 != 0 { if !back && self.man(y).map_or(false, |j| self.col[j] != self.col[i]) { add(y); } break; }
                    add(y); x = y; if !slide { break; }
                } }
            }
        }
        n
    }
    fn man(&self, s: usize) -> Option<usize> { (0..self.n).find(|&i| self.sq[i] as usize == s) }
}
fn index(sq: &[u8], stm: u8) -> usize { let mut i = 0usize; for &s in sq.iter().rev() { i = i << 6 | s as usize; } i << 1 | stm as usize }
fn probe(t: &Tables, p: &Pos) -> u8 { // for the side to move
    if p.n == 2 { return 1; }
    let mut side = [vec![], vec![]];
    for i in 2..p.n { side[p.col[i] as usize].push((p.ty[i], p.sq[i])); }
    for s in &mut side { s.sort_by(|a, b| b.cmp(a)); }
    let ty = |c: usize| side[c].iter().map(|x| x.0).collect::<Vec<u8>>();
    let key = (ty(0), ty(1)); let flip = !t.contains_key(&key);
    let d = if flip { &t[&(ty(1), ty(0))] } else { &t[&key] };
    let mut sq = [0u8; 6]; let x = if flip { 56 } else { 0 }; let (a, b) = if flip { (1, 0) } else { (0, 1) };
    sq[0] = p.sq[a] ^ x; sq[1] = p.sq[b] ^ x; let mut n = 2;
    for c in [a, b] { for m in &side[c] { sq[n] = m.1 ^ x; n += 1; } }
    d[index(&sq[..n], p.stm ^ flip as u8)]
}
fn build(w: &[u8], b: &[u8], t: &Tables, threads: usize) -> Vec<u8> {
    let n = 2 + w.len() + b.len(); let size = 2usize << (6 * n); let tab: Vec<AtomicU8> = (0..size).map(|_| AtomicU8::new(0)).collect();
    let mut col = [0u8; 6]; let mut ty = [K; 6]; col[1] = 1; for (i, &x) in w.iter().enumerate() { ty[2 + i] = x; } for (i, &x) in b.iter().enumerate() { ty[2 + w.len() + i] = x; col[2 + w.len() + i] = 1; }
    let decode = |i: usize| -> Option<Pos> {
        let mut p = Pos { n, sq: [0; 6], col, ty, occ: 0, stm: (i & 1) as u8 }; let mut j = i >> 1;
        for k in 0..n { let s = j & 63; j >>= 6; if p.occ >> s & 1 != 0 || ty[k] == P && (s < 8 || s > 55) { return None; } p.occ |= 1 << s; p.sq[k] = s as u8; } Some(p)
    };
    let each = |f: &(dyn Fn(usize) + Sync)| { let next = AtomicUsize::new(0); std::thread::scope(|s| for _ in 0..threads { s.spawn(|| loop { let a = next.fetch_add(1 << 14, Relaxed); if a >= size { break; } for i in a..(a + (1 << 14)).min(size) { f(i); } }); }); };
    each(&|i| {
        let Some(p) = decode(i) else { tab[i].store(BAD, Relaxed); return; };
        let (us, them) = (p.stm, p.stm ^ 1);
        if p.attacked(p.sq[them as usize] as usize, us, 9) { tab[i].store(BAD, Relaxed); return; }
        let (mut quiet, mut draw, mut win, mut any) = (0u8, false, false, false); let mut to = [0u8; 32];
        for m in 0..n { if p.col[m] != us { continue; } let c = p.reach(m, false, &mut to);
            for &x in &to[..c] {
                let hit = p.man(x as usize); if hit == Some(them as usize) { continue; }
                let mut q = p; q.occ &= !(1 << p.sq[m]); q.occ |= 1 << x; q.sq[m] = x; q.stm = them;
                if q.attacked(q.sq[us as usize] as usize, them, hit.unwrap_or(9)) { continue; }
                any = true; let last = p.ty[m] == P && (x < 8 || x > 55);
                if hit.is_none() && !last { quiet += 1; continue; }
                if let Some(h) = hit { let e = q.n - 1; q.sq.copy_within(h + 1..=e, h); q.col.copy_within(h + 1..=e, h); q.ty.copy_within(h + 1..=e, h); q.n -= 1; }
                let kinds: &[u8] = if last { &[Q, N, R, B] } else { &[9] };
                for &k in kinds { if last { let h = q.man(x as usize).unwrap(); q.ty[h] = k; } match probe(t, &q) { 0 => win = true, 1 => draw = true, 2 => {} , _ => panic!("exit to an illegal position") } if win { break; } }
            } }
        let v = if win { WIN } else if !any { if p.attacked(p.sq[us as usize] as usize, them, 9) { LOSS } else { DRAW } } else if quiet == 0 { if draw { DRAW } else { LOSS } } else { quiet | (draw as u8) << 7 };
        tab[i].store(v, Relaxed);
    });
    each(&|i| {
        let v = tab[i].load(Relaxed); if v != WIN && v != LOSS { return; }
        let mut todo = vec![(i, v == WIN)]; let mut from = [0u8; 32];
        while let Some((j, won)) = todo.pop() {
            let p = decode(j).unwrap(); let mover = p.stm ^ 1;
            for m in 0..n { if p.col[m] != mover { continue; } let c = p.reach(m, true, &mut from);
                for &x in &from[..c] {
                    let k = ((j >> 1) & !(63 << (6 * m)) | (x as usize) << (6 * m)) << 1 | mover as usize; let cell = &tab[k];
                    loop {
                        let u = cell.load(Relaxed); if u >= 249 { break; }
                        let new = if !won { WIN2 } else if u & 127 == 1 { if u >> 7 == 1 { DRAW } else { LOSS2 } } else { u - 1 };
                        if cell.compare_exchange_weak(u, new, Relaxed, Relaxed).is_ok() { if new == WIN2 || new == LOSS2 { todo.push((k, new == WIN2)); } break; }
                    }
                } }
        }
    });
    tab.iter().map(|v| match v.load(Relaxed) { WIN | WIN2 => 2, LOSS | LOSS2 => 0, BAD => 255, _ => 1 }).collect()
}
fn name(w: &[u8], b: &[u8]) -> String { let f = |x: &[u8]| x.iter().map(|&t| "PNBRQ".as_bytes()[t as usize] as char).collect::<String>(); format!("K{}vK{}", f(w), f(b)) }
fn main() {
    let a: Vec<String> = std::env::args().collect(); let (threads, men, dir) = (a[1].parse().unwrap(), a[2].parse::<usize>().unwrap(), &a[3]); let only: Vec<&String> = a[4..].iter().collect();
    let mut lists = vec![vec![]]; let mut k = 0; while k < lists.len() { let l: Vec<u8> = lists[k].clone(); k += 1; if l.len() + 3 <= men { for t in 0..=*l.last().unwrap_or(&4) { let mut x = l.clone(); x.push(t); lists.push(x); } } }
    let mut all = vec![]; for w in &lists { for b in &lists { if w.len() + b.len() + 2 <= men && !w.is_empty() && (w.len(), w) >= (b.len(), b) { all.push((w.clone(), b.clone())); } } }
    let pawns = |x: &(Vec<u8>, Vec<u8>)| x.0.iter().chain(&x.1).filter(|&&t| t == P).count(); all.sort_by_key(|x| (x.0.len() + x.1.len(), pawns(x)));
    let mut t: Tables = HashMap::new(); let start = Instant::now();
    for (w, b) in all { let nm = name(&w, &b); if w.len() + b.len() + 2 == men && !only.is_empty() && !only.contains(&&nm) { continue; }
        let f = format!("{dir}/{nm}.wdl"); let s = Instant::now(); let d = std::fs::read(&f).unwrap_or_else(|_| { let d = build(&w, &b, &t, threads); std::fs::write(&f, &d).unwrap(); d });
        let mut c = [[0u64; 3]; 2]; for (i, &v) in d.iter().enumerate() { if v < 3 { c[i & 1][v as usize] += 1; } }
        println!("{nm:10} White to move: won {} drawn {} lost {}; Black to move: won {} drawn {} lost {}; {:.1} s, {:.0} s in all", c[0][2], c[0][1], c[0][0], c[1][2], c[1][1], c[1][0], s.elapsed().as_secs_f64(), start.elapsed().as_secs_f64());
        t.insert((w, b), d); }
}
