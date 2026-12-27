//! A count, not for games: fourteen ways to learn the network's errors with four
//! threads, side by side on the same nodes. The search is steered by its own
//! tables; these only watch, foretell and learn.
use crate::params::*;
use crate::tt::{BOUND_LOWER, BOUND_UPPER};
use std::sync::atomic::{AtomicI16, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex};

const TABLES: usize = 6;
const GRAIN: i32 = 256;
pub const THREADS: usize = 4;

struct Set {
    name: &'static str,
    /// Which tables all threads have in common.
    common: [bool; TABLES],
    /// Its step, in shares of the usual one.
    times: i32,
    div: i32,
    bits: u32,
}

const fn set(name: &'static str, common: [u8; TABLES], times: i32, div: i32, bits: u32) -> Set {
    let mut c = [false; TABLES];
    let mut i = 0;
    while i < TABLES {
        c[i] = common[i] == 1;
        i += 1;
    }
    Set { name, common: c, times, div, bits }
}

pub const N: usize = 14;
const SETS: [Set; N] = [
    set("own", [0; 6], 1, 1, 16),
    set("own, double steps", [0; 6], 2, 1, 16),
    set("common, quarter steps", [1; 6], 1, 4, 18),
    set("common, half steps", [1; 6], 1, 2, 18),
    set("common", [1; 6], 1, 1, 16),
    set("common 18 bits", [1; 6], 1, 1, 18),
    set("common, double steps", [1; 6], 2, 1, 16),
    set("pawns common", [1, 0, 0, 0, 0, 0], 1, 1, 16),
    set("pieces common", [0, 1, 1, 0, 0, 0], 1, 1, 16),
    set("(joint, own part)", [0; 6], 1, 1, 16),
    set("two moves common", [0, 0, 0, 0, 1, 0], 1, 1, 16),
    set("(joint, common part)", [1; 6], 1, 1, 18),
    set("boards common", [1, 1, 1, 1, 0, 0], 1, 1, 16),
    set("moves common", [0, 0, 0, 0, 1, 1], 1, 1, 16),
];
/// Readings that nobody learns for: nothing, the mean of the four threads' own,
/// that of those which know the cell, own or else the common one, the mean of
/// own and common.
const MORE: [&str; 7] = ["none", "mean of four", "mean of who knows", "own, else common", "own and common", "own and common 18, taught together", "own and common 18"];
const JOINT: [usize; 2] = [9, 11];
const ALL: usize = N + MORE.len();

static CELLS: LazyLock<Vec<Vec<AtomicI16>>> =
    LazyLock::new(|| (0..N).map(|_| (0..TABLES * 2 << 18).map(|_| AtomicI16::new(0)).collect()).collect());

fn weights() -> [i32; TABLES] {
    [corr_pawn(), corr_nonpawn(), corr_nonpawn(), corr_minor(), corr_moves(), corr_moves4()]
}

/// The first four keys count by their low bits, the last two by their high ones.
fn index(s: usize, t: usize, key: u64, stm: usize, thread: usize) -> usize {
    let bits = if SETS[s].common[t] { SETS[s].bits } else { 16 };
    let i = if t < 4 { key as usize & ((1 << bits) - 1) } else { (key >> (64 - bits)) as usize };
    ((t * 2 + stm) << 18) + if SETS[s].common[t] { i } else { (thread << 16) + i }
}

fn cells(s: usize, keys: &[u64; TABLES], stm: usize, thread: usize) -> [i32; TABLES] {
    std::array::from_fn(|t| CELLS[s][index(s, t, keys[t], stm, thread)].load(Relaxed) as i32)
}

fn sum(cells: &[i32; TABLES]) -> i32 {
    cells.iter().zip(weights()).map(|(c, w)| c * w).sum()
}

pub struct Seen {
    keys: [u64; TABLES],
    stm: usize,
    stale: [i32; N],
    all: Option<[f32; ALL]>,
    known: bool,
}

#[derive(Clone)]
struct Tally {
    /// [depth to 3, to 7, deeper; the same where the hash table knew the position][reading]
    loss: [[f64; ALL]; 6],
    n: [u64; 6],
    /// [table; the sixth the sum][both know it, only this thread, only the other, aa, bb, ab]
    apart: [[f64; 6]; TABLES + 1],
    wrong: u64,
}
const EMPTY: Tally = Tally { loss: [[0.0; ALL]; 6], n: [0; 6], apart: [[0.0; 6]; TABLES + 1], wrong: 0 };
static TALLY: [Mutex<Tally>; THREADS] = [const { Mutex::new(EMPTY) }; THREADS];

/// A node is entered; `actual` is what the search itself reads.
pub fn look(id: usize, keys: [u64; TABLES], stm: usize, sample: bool, known: bool, actual: i32) -> Seen {
    let mut stale = [0; N];
    if !sample {
        for s in 0..N {
            stale[s] = sum(&cells(s, &keys, stm, id)) / 256 / GRAIN;
        }
        return Seen { keys, stm, stale, all: None, known };
    }
    let mut all = [0.0; ALL];
    let cp = |sum: f32| sum / (256 * GRAIN) as f32;
    for s in 0..N {
        let v = sum(&cells(s, &keys, stm, id));
        stale[s] = v / 256 / GRAIN;
        all[s] = cp(v as f32);
    }
    let four: [[i32; TABLES]; THREADS] = std::array::from_fn(|k| cells(0, &keys, stm, k));
    let w = weights();
    let mut by_known = 0.0;
    for t in 0..TABLES {
        let n = four.iter().filter(|c| c[t] != 0).count().max(1);
        by_known += w[t] as f32 * four.iter().map(|c| c[t]).sum::<i32>() as f32 / n as f32;
    }
    all[N + 1] = cp(four.iter().map(|c| sum(c) as f32).sum::<f32>() / 4.0);
    all[N + 2] = cp(by_known);
    let (own, common) = (cells(0, &keys, stm, id), cells(4, &keys, stm, id));
    all[N + 3] = cp(sum(&std::array::from_fn(|t| if own[t] != 0 { own[t] } else { common[t] })) as f32);
    all[N + 4] = (all[0] + all[4]) / 2.0;
    all[N + 5] = (all[JOINT[0]] + all[JOINT[1]]) / 2.0;
    all[N + 6] = (all[0] + all[5]) / 2.0;
    let mut tally = TALLY[id].lock().unwrap();
    tally.wrong += (stale[0] != actual) as u64;
    for other in (0..THREADS).filter(|&k| k != id) {
        for t in 0..TABLES {
            let (a, b) = (four[id][t] as f64 / 256.0, four[other][t] as f64 / 256.0);
            let to = &mut tally.apart[t];
            if a != 0.0 && b != 0.0 {
                for (x, y) in to.iter_mut().zip([1.0, 0.0, 0.0, a * a, b * b, a * b]) {
                    *x += y;
                }
            } else {
                to[1] += (a != 0.0) as u8 as f64;
                to[2] += (b != 0.0) as u8 as f64;
            }
        }
        let (a, b) = (cp(sum(&four[id]) as f32) as f64, cp(sum(&four[other]) as f32) as f64);
        for (x, y) in tally.apart[TABLES].iter_mut().zip([1.0, 0.0, 0.0, a * a, b * b, a * b]) {
            *x += y;
        }
    }
    Seen { keys, stm, stale, all: Some(all), known }
}

/// Its result: the error of the bare evaluation was `error`, or that is a bound of it.
pub fn teach(id: usize, seen: &Seen, error: i32, bound: u8, depth: i32) {
    let holds = |left: f32| !(bound == BOUND_LOWER && left <= 0.0) && !(bound == BOUND_UPPER && left >= 0.0);
    if let Some(all) = &seen.all {
        let mut tally = TALLY[id].lock().unwrap();
        let d = if depth <= 3 { 0 } else if depth <= 7 { 1 } else { 2 } + 3 * seen.known as usize;
        tally.n[d] += 1;
        for (r, p) in all.iter().enumerate() {
            let left = error as f32 - p;
            if holds(left) {
                tally.loss[d][r] += left.clamp(-(corr_clip() as f32), corr_clip() as f32).powi(2) as f64;
            }
        }
    }
    let share = ((depth + 1) * corr_sum_gain() / 16).min(corr_sum_rate());
    let limit = corr_limit() * GRAIN;
    for s in 0..N {
        let p = if JOINT.contains(&s) { (seen.stale[JOINT[0]] + seen.stale[JOINT[1]]) / 2 } else { seen.stale[s] };
        let left = error - p;
        if !holds(left as f32) {
            continue;
        }
        let step = left.clamp(-corr_clip(), corr_clip()) * GRAIN * share / 256 * SETS[s].times / SETS[s].div;
        for t in 0..TABLES {
            let e = &CELLS[s][index(s, t, seen.keys[t], seen.stm, id)];
            let v = e.load(Relaxed) as i32;
            e.store((v + step - v * step.abs() / limit).clamp(-limit, limit) as i16, Relaxed);
        }
    }
}

pub fn clear() {
    for e in CELLS.iter().flatten() {
        e.store(0, Relaxed);
    }
    report();
}

/// What was counted since the last report, the first thread and the helpers.
pub fn report() -> String {
    let mut out = String::from("{\"names\": [");
    out += &SETS.iter().map(|s| s.name).chain(MORE).map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ");
    out += "], \"threads\": [";
    let all: Vec<String> = TALLY
        .iter()
        .map(|t| {
            let t = std::mem::replace(&mut *t.lock().unwrap(), EMPTY);
            format!("{{\"loss\": {:?}, \"n\": {:?}, \"apart\": {:?}, \"wrong\": {}}}", t.loss, t.n, t.apart, t.wrong)
        })
        .collect();
    out + &all.join(", ") + "]}"
}
