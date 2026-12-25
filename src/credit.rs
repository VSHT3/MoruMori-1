//! Study only: which quiet position spoke for the answer of a small search?
//!
//!   MoruMori-1 credit IN.bin OUT nodes N threads T [mini FILE] [short]
//!
//! For every 32-byte record of IN: a small search of about N nodes. OUT, 48
//! bytes a record: the record of the position at the end of the main line
//! (its score = the search's, White's view), then White's view as i16: the
//! root's static answer, the score after about N/5 nodes, the score after N,
//! the static answer at the end; then nodes u16, plies to the end u8, flags
//! u8 (1 no use: check, mate or draw at the end; 2 nothing searched). `short`
//! leaves the record out (16 bytes a record).
//!
//! `mini FILE`: the evaluation is a small network of train/lab/mini.c.
use crate::datagen::{RECORD_SIZE, pack};
use crate::nnue;
use crate::position::Position;
use crate::relabel::record_position;
use crate::search::{Limits, Shared, Worker};
use crate::types::*;
use std::os::unix::fs::FileExt;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const H: usize = 64;
const KB: usize = 8;

pub struct Mini {
    table: Vec<[f32; H]>,
    fb: [f32; H],
    head: Vec<f32>,
}

pub static MINI: OnceLock<Mini> = OnceLock::new();

const W1: usize = 0;
const B1: usize = W1 + 8 * 16 * H;
const W2: usize = B1 + 8 * 16;
const B2: usize = W2 + 8 * 32 * 32;
const W3: usize = B2 + 8 * 32;
const B3: usize = W3 + 8 * 32;

fn load(path: &str) -> Mini {
    let raw = std::fs::read(path).expect("mini network");
    let f: Vec<f32> = raw.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
    let own = 768 * H;
    let fb = own + KB * 768 * H;
    assert!(f.len() >= fb + H + B3 + 8);
    let table = (0..KB * 768)
        .map(|i| std::array::from_fn(|j| f[own + i * H + j] + f[(i % 768) * H + j]))
        .collect();
    Mini { table, fb: f[fb..fb + H].try_into().unwrap(), head: f[fb + H..fb + H + B3 + 8].to_vec() }
}

/// `MORUMORI_MINI=FILE`: every search of this process asks the small network.
pub fn init() {
    if let Ok(path) = std::env::var("MORUMORI_MINI") {
        let _ = MINI.set(load(&path));
    }
}

impl Mini {
    /// Centipawns for the side to move, as `fwd` of mini.c.
    pub fn eval(&self, pos: &Position) -> i32 {
        const KM: [usize; 32] =
            [0, 1, 2, 3, 4, 4, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7];
        const SQ: f32 = 8128. * 8128. / 524288. / 127.;
        let clip = |x: f32| x.clamp(0., 1.);
        let mut x = [0f32; H];
        for v in 0..2 {
            let p = pos.stm ^ v;
            let mut k = pos.king_sq(p) as usize ^ (p * 56);
            let m = if k & 7 >= 4 { 7 } else { 0 };
            k ^= m;
            let (flip, kb) = ((p * 56) | m, KM[(k >> 3) * 4 + (k & 7)] * 768);
            let mut a = self.fb;
            let mut occ = pos.occ();
            while occ != 0 {
                let s = pop_lsb(&mut occ);
                let c = pos.piece_on(s) as usize;
                let row = &self.table[kb + ((c / 6) ^ p) * 384 + (c % 6) * 64 + (s as usize ^ flip)];
                for j in 0..H {
                    a[j] += row[j];
                }
            }
            for j in 0..H / 2 {
                x[v * H / 2 + j] = clip(a[j]) * clip(a[j + H / 2]);
            }
        }
        let b = ((pos.occ().count_ones() as usize - 2) / 4).min(7);
        let h = &self.head;
        let dot = |w: &[f32], x: &[f32]| w.iter().zip(x).map(|(a, b)| a * b).sum::<f32>();
        let mut x2 = [0f32; 32];
        let mut skip = 0.;
        for k in 0..16 {
            let at = W1 + (b * 16 + k) * H;
            let s = dot(&h[at..at + H], &x) + h[B1 + b * 16 + k];
            x2[k] = (s * s * SQ).min(1.);
            x2[16 + k] = clip(s);
            skip = s;
        }
        let mut o = h[B3 + b] + skip;
        for k in 0..32 {
            let at = W2 + (b * 32 + k) * 32;
            o += clip(dot(&h[at..at + 32], &x2) + h[B2 + b * 32 + k]) * h[W3 + b * 32 + k];
        }
        ((o * 400.) as i32).clamp(-20000, 20000)
    }
}

fn answer(pos: &Position) -> i32 {
    match MINI.get() {
        Some(m) => m.eval(pos),
        None => nnue::network().map_or(0, |net| nnue::evaluate_fresh(net, pos)),
    }
}

fn look(worker: &mut Worker, r: &[u8], nodes: u64) -> [u8; 48] {
    let pos = record_position(r, 15);
    let mut out = [0u8; 48];
    let white = |p: &Position, s: i32| (if p.stm == WHITE { s } else { -s }).clamp(-32000, 32000) as i16;
    worker.sh.tt.clear();
    let mut score = [0i16; 2];
    let mut spent = 0;
    for (i, n) in [nodes / 5, nodes].into_iter().enumerate() {
        worker.sh.stop.store(false, Relaxed);
        worker.sh.tt.new_search();
        worker.keys.clear();
        let limits = Limits { soft_nodes: Some(n), nodes: Some(n * 4), silent: true, ..Limits::default() };
        let res = worker.iterate(&pos, &limits);
        if res.best.is_none() {
            out[47] = 3;
            return out;
        }
        score[i] = white(&pos, res.score);
        spent += res.nodes;
    }
    let mut end = pos;
    let mut plies = 0u8;
    for &mv in worker.main_line() {
        end.make(mv);
        plies += 1;
    }
    let bad = end.in_check() || end.is_insufficient_material() || score[1].abs() > 4000;
    out[0..32].copy_from_slice(&pack(&end, score[1] as i32, u16::from_le_bytes([r[30], r[31]]) as usize + plies as usize));
    let words = [white(&pos, answer(&pos)), score[0], score[1], if bad { 0 } else { white(&end, answer(&end)) }];
    for (i, w) in words.into_iter().enumerate() {
        out[32 + 2 * i..34 + 2 * i].copy_from_slice(&w.to_le_bytes());
    }
    out[40..42].copy_from_slice(&(spent.min(65535) as u16).to_le_bytes());
    out[46] = plies;
    out[47] = bad as u8;
    out
}

pub fn run(args: &[String]) {
    let value = |name: &str, d: usize| args.iter().position(|a| a == name).map_or(d, |i| args[i + 1].parse().unwrap());
    if let Some(i) = args.iter().position(|a| a == "mini") {
        let _ = MINI.set(load(&args[i + 1]));
    }
    let short = args.iter().any(|a| a == "short");
    let (nodes, threads) = (value("nodes", 500) as u64, value("threads", 1));
    let input = std::fs::File::open(&args[0]).expect("records");
    let all = input.metadata().unwrap().len() as usize / RECORD_SIZE;
    let first = value("first", 0).min(all);
    let n = value("count", usize::MAX).min(all - first);
    let size = if short { 16 } else { 48 };
    let out = std::fs::File::create(&args[1]).expect("output");
    const BLOCK: usize = 4096;
    let next = AtomicUsize::new(0);
    let start = std::time::Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let (input, out, next) = (&input, &out, &next);
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(scope, move || {
                    let mut worker = Worker::new(0, Shared::new(1, 1));
                    let mut buf = vec![0u8; BLOCK * RECORD_SIZE];
                    let mut text = Vec::with_capacity(BLOCK * size);
                    loop {
                        let b = next.fetch_add(1, Relaxed);
                        let at = b * BLOCK;
                        if at >= n {
                            break;
                        }
                        let k = BLOCK.min(n - at);
                        input.read_exact_at(&mut buf[..k * 32], ((first + at) * 32) as u64).unwrap();
                        text.clear();
                        for r in buf[..k * 32].chunks_exact(32) {
                            text.extend_from_slice(&look(&mut worker, r, nodes)[48 - size..]);
                        }
                        out.write_all_at(&text, (at * size) as u64).unwrap();
                        if b % 256 == 0 {
                            println!("{at} of {n}, {:.0} s", start.elapsed().as_secs_f64());
                        }
                    }
                })
                .unwrap();
        }
    });
    println!("done: {n}, {:.0} s", start.elapsed().as_secs_f64());
}
