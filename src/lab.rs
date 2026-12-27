//! A count, not for games: what the first thread of several gets from the others, what
//! is searched twice, and how many of the answers that a second look turned reach it.
//! An entry of `SEEN`: 36 bits of the key; 8 of the depth; 4 of the threads that have searched
//! it so deep; 2 of the thread whose result it is; 2 of the bound; 1 if a second look turned it;
//! 1 if the first thread has read it; 10 of the score, in steps of 4.
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

fn setting(name: &str, usual: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(usual)
}
/// Nodes from this depth on are counted.
pub static DEEP: LazyLock<i32> = LazyLock::new(|| setting("LAB_DEEP", 5) as i32);
static SEEN: LazyLock<Vec<AtomicU64>> = LazyLock::new(|| (0..1u64 << setting("LAB_BITS", 23)).map(|_| AtomicU64::new(0)).collect());

pub const N: usize = 24;
/// [first thread, helpers][depth 5 to 7, 8 to 10, 11 and more][plies from the root 1 to 5, 6 to 11, 12 and more][what]
pub static SUM: [[[[AtomicU64; N]; 3]; 3]; 2] = [const { [const { [const { [const { AtomicU64::new(0) }; N] }; 3] }; 3] }; 2];
pub const NAMES: [&str; N] = [
    "looked", "cut by own", "cut by a helper's", "cut by a helper's turned", "cut by own turned", "helper's turned, no cut",
    "searched", "another had", "only itself had", "nodes under another had", "results", "results read by the first",
    "broken asked", "broken turned", "surprise asked", "surprise turned", "near asked", "near refused",
    "near turned", "nodes in second looks", "broken would ask", "surprise would ask", "near would ask", "cut by an entry of another kind",
];

fn at(key: u64) -> (&'static AtomicU64, u64) {
    (&SEEN[key as usize & (SEEN.len() - 1)], key >> 28 << 28)
}

pub fn add(id: usize, depth: i32, ply: usize, what: usize, n: u64) {
    if depth >= *DEEP {
        let d = if depth <= 7 { 0 } else if depth <= 10 { 1 } else { 2 };
        let p = if ply <= 5 { 0 } else if ply <= 11 { 1 } else { 2 };
        SUM[(id != 0) as usize][d][p][what].fetch_add(n, Relaxed);
    }
}

pub struct Known {
    pub depth: i32,
    pub threads: u64,
    pub who: usize,
    pub bound: u8,
    pub turned: bool,
    /// To within 4.
    pub score: i32,
}

pub fn known(key: u64) -> Option<Known> {
    let (place, mark) = at(key);
    let e = place.load(Relaxed);
    (e >> 28 << 28 == mark && e & 0xFFFFFFF != 0).then(|| Known {
        depth: (e >> 20 & 255) as i32,
        threads: e >> 16 & 15,
        who: (e >> 14 & 3) as usize,
        bound: (e >> 12 & 3) as u8,
        turned: e >> 11 & 1 != 0,
        score: ((e & 1023) as i32 - 512) * 4,
    })
}

/// A result is told to the hash table.
pub fn done(key: u64, depth: i32, ply: usize, bound: u8, id: usize, turned: bool, score: i32) {
    if depth < *DEEP {
        return;
    }
    let (place, mark) = at(key);
    let e = place.load(Relaxed);
    let same = e >> 28 << 28 == mark && (e >> 20 & 255) as i32 == depth;
    let threads = if same { e >> 16 & 15 } else { 0 } | 1 << id;
    place.store(mark | (depth as u64) << 20 | threads << 16 | (id as u64) << 14 | (bound as u64) << 12 | (turned as u64) << 11 | ((score / 4).clamp(-511, 511) + 512) as u64, Relaxed);
    add(id, depth, ply, 10, 1);
}

/// A second look has turned the answer just told.
pub fn turn(key: u64) {
    let (place, mark) = at(key);
    let e = place.load(Relaxed);
    if e >> 28 << 28 == mark {
        place.store(e | 1 << 11, Relaxed);
    }
}

/// The first thread has read a helper's result; true the first time.
pub fn read(key: u64) -> bool {
    let (place, mark) = at(key);
    let e = place.load(Relaxed);
    let new = e >> 28 << 28 == mark && e >> 10 & 1 == 0;
    if new {
        place.store(e | 1 << 10, Relaxed);
    }
    new
}

/// Results that lack plies but clear the bar: [own, another's][lack 1, 2, 3 or 4][clears it by less than 15, 40, 80 cp, more]
/// [says over the bar, under it][cases, the whole search agrees, nodes under the outermost such case]
pub static FAR: [[[[[AtomicU64; 3]; 2]; 4]; 3]; 2] =
    [const { [const { [const { [const { [const { AtomicU64::new(0) }; 3] }; 2] }; 4] }; 3] }; 2];
/// Why the first thread searches again what had been searched as deep: [another had, only itself]
/// [the table has nothing, a shallower result, one as deep whose bar has moved by less than 15, 40, more, one that answers]
/// [the lost result would answer or not][cases, nodes under the outermost]
pub static WHY: [[[[AtomicU64; 2]; 2]; 6]; 2] = [const { [const { [const { [const { AtomicU64::new(0) }; 2] }; 2] }; 6] }; 2];
/// The first thread's passes at the root from depth 10 on: iterations, with a fall, with another first move at
/// the end, both; nodes in iterations with a fall, in passes after the fall, in all.
pub static ROOT: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];

/// The first thread's own nodes from depth 8 on: 32 bits of the key, 8 of the depth, 1 if doubted, 23 of its nodes / 256.
static VISITS: LazyLock<Vec<AtomicU64>> = LazyLock::new(|| (0..1u64 << (setting("LAB_BITS", 23) - 2)).map(|_| AtomicU64::new(0)).collect());
/// [depth 8 to 10, 11 to 14, 15 and more][not doubted then, doubted][asked now as deep or less, 1, 2, 3 or more deeper]
/// [came less than 10,000 of its nodes later, 100,000, more][cases, nodes under the outermost]; and the first visits:
/// [depth][searched, doubted ones, those never visited before, of these doubted].
pub static AGAIN: [[[[[AtomicU64; 2]; 3]; 4]; 2]; 3] =
    [const { [const { [const { [const { [const { AtomicU64::new(0) }; 2] }; 3] }; 4] }; 2] }; 3];
pub static FIRST: [[AtomicU64; 4]; 3] = [const { [const { AtomicU64::new(0) }; 4] }; 3];

/// (depth then, doubted, nodes since) of the first thread's last visit.
pub fn visited(key: u64, nodes: u64) -> Option<(i32, bool, u64)> {
    let e = VISITS[key as usize & (VISITS.len() - 1)].load(Relaxed);
    (e >> 32 == key >> 32 && e & 0xFFFFFFFF != 0)
        .then(|| ((e >> 24 & 255) as i32, e >> 23 & 1 != 0, nodes.saturating_sub((e & 0x7FFFFF) * 256)))
}

pub fn visit(key: u64, depth: i32, doubted: bool, nodes: u64) {
    VISITS[key as usize & (VISITS.len() - 1)]
        .store(key >> 32 << 32 | (depth as u64) << 24 | (doubted as u64) << 23 | (nodes / 256).clamp(1, 0x7FFFFF), Relaxed);
}

pub fn new_search() {
    VISITS.iter().for_each(|e| e.store(0, Relaxed));
}

pub fn forget() {
    SEEN.iter().for_each(|e| e.store(0, Relaxed));
}

pub fn report(nodes: &[u64], score: i32, depth: i32) {
    let sums: Vec<u64> = SUM.iter().flatten().flatten().flatten().map(|x| x.swap(0, Relaxed)).collect();
    let far: Vec<u64> = FAR.iter().flatten().flatten().flatten().flatten().map(|x| x.swap(0, Relaxed)).collect();
    let again: Vec<u64> = AGAIN.iter().flatten().flatten().flatten().flatten().map(|x| x.swap(0, Relaxed)).collect();
    let first: Vec<u64> = FIRST.iter().flatten().map(|x| x.swap(0, Relaxed)).collect();
    let why: Vec<u64> = WHY.iter().flatten().flatten().flatten().map(|x| x.swap(0, Relaxed)).collect();
    let root: Vec<u64> = ROOT.iter().map(|x| x.swap(0, Relaxed)).collect();
    println!("info string lab {{\"nodes\":{nodes:?},\"score\":{score},\"depth\":{depth},\"sum\":{sums:?},\"far\":{far:?},\"root\":{root:?},\"why\":{why:?},\"again\":{again:?},\"first\":{first:?}}}");
}
