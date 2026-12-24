//! Transposition table: cache-line buckets of four 16-byte entries, safe to
//! share between search threads without locks. Each entry stores `key ^ data`
//! beside `data`, so a torn write simply fails verification.

use crate::types::*;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};

/// Entry that holds only the static evaluation: its score means nothing
/// and it can never cut, bound a score or vouch for a move.
pub const BOUND_NONE: u8 = 0;
pub const BOUND_UPPER: u8 = 1;
pub const BOUND_LOWER: u8 = 2;
pub const BOUND_EXACT: u8 = 3;

const BUCKET_ENTRIES: usize = 4;
const AGE_MASK: u8 = 31;
const BESIDE: u64 = 0x5EED_1E55;
/// Measurement only: which results are kept beside (LT_BESIDE).
pub static BESIDE_MODE: std::sync::LazyLock<i32> =
    std::sync::LazyLock::new(|| std::env::var("LT_BESIDE").ok().and_then(|v| v.parse().ok()).unwrap_or(0));

#[repr(align(64))]
struct Bucket([[AtomicU64; 2]; BUCKET_ENTRIES]);

/// The bucket array, all zero bytes (a valid empty table). On Linux a table
/// of 2 MiB or more is on huge pages (`zeroed`); it cannot change what a
/// search does.
struct Table {
    ptr: std::ptr::NonNull<Bucket>,
    len: usize,
    layout: std::alloc::Layout,
}

// Only atomics live behind the pointer, so the table is shared like a slice of them.
unsafe impl Send for Table {}
unsafe impl Sync for Table {}

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn madvise(addr: *mut core::ffi::c_void, len: usize, advice: i32) -> i32;
}

/// The alignment that asks `zeroed` for huge pages: their size.
pub const HUGE: usize = 2 << 20;

/// Memory full of zeros, or null if the system has no room for it. On Linux
/// what is aligned to a huge page is marked for them before its first touch,
/// which removes most of the processor's page-table misses.
///
/// # Safety
/// As for `std::alloc::alloc`: `layout` must not be empty.
pub unsafe fn zeroed(layout: std::alloc::Layout) -> *mut u8 {
    #[cfg(target_os = "linux")]
    if layout.align() >= HUGE {
        unsafe {
            let p = std::alloc::alloc(layout);
            if !p.is_null() {
                // MADV_HUGEPAGE; a refusal only costs the speed-up.
                madvise(p.cast(), layout.size(), if std::env::var("LT_PROBE").is_ok() { 15 } else { 14 });
                std::ptr::write_bytes(p, 0, layout.size());
            }
            return p;
        }
    }
    unsafe { std::alloc::alloc_zeroed(layout) }
}

// Bytes of the tables this thread has made and not dropped, and the most
// there were at once.
#[cfg(test)]
thread_local! {
    pub static HELD: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

impl Table {
    /// None if the system has no room for it.
    fn new(len: usize) -> Option<Table> {
        let bytes = len * std::mem::size_of::<Bucket>();
        let huge = cfg!(target_os = "linux") && bytes >= HUGE;
        let align = if huge { HUGE } else { std::mem::align_of::<Bucket>() };
        let layout = std::alloc::Layout::from_size_align(bytes, align).unwrap();
        unsafe {
            let p = zeroed(layout);
            if p.is_null() {
                return None;
            }
            #[cfg(test)]
            HELD.with(|h| h.set((h.get().0 + bytes, h.get().1.max(h.get().0 + bytes))));
            Some(Table { ptr: std::ptr::NonNull::new_unchecked(p.cast()), len, layout })
        }
    }
}

impl std::ops::Deref for Table {
    type Target = [Bucket];
    fn deref(&self) -> &[Bucket] {
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }
}

impl Drop for Table {
    fn drop(&mut self) {
        #[cfg(test)]
        HELD.with(|h| h.set((h.get().0.wrapping_sub(self.layout.size()), h.get().1)));
        unsafe { std::alloc::dealloc(self.ptr.as_ptr().cast(), self.layout) }
    }
}

pub struct TT {
    buckets: Table,
    age: AtomicU8,
    /// Measurement only: a much larger table told the same.
    pub shadow: Option<Box<TT>>,
    /// Measurement only: changed, it makes every entry a stranger's.
    pub salt: AtomicU64,
    /// Measurement only: the iteration that writes, and the one that wrote.
    pub iteration: std::sync::atomic::AtomicI32,
    stamps: Vec<AtomicU64>,
}

#[derive(Clone, Copy)]
pub struct TTEntry {
    pub mv: Move,
    pub score: i32,
    pub eval: i32,
    pub depth: i32,
    pub bound: u8,
    pub pv: bool,
}

impl TTEntry {
    /// The stored score answers a search of the window (alpha, beta).
    #[inline(always)]
    pub fn settles(&self, alpha: i32, beta: i32) -> bool {
        match self.bound {
            BOUND_EXACT => true,
            BOUND_LOWER => self.score >= beta,
            BOUND_UPPER => self.score <= alpha,
            _ => false,
        }
    }

    /// `eval`, or the stored score where that is known to be nearer the truth.
    #[inline(always)]
    pub fn sharpen(&self, eval: i32) -> i32 {
        match self.bound {
            BOUND_EXACT => self.score,
            BOUND_LOWER => eval.max(self.score),
            BOUND_UPPER => eval.min(self.score),
            _ => eval,
        }
    }
}

#[inline(always)]
fn pack(mv: Move, score: i32, eval: i32, depth: i32, bound: u8, pv: bool, age: u8) -> u64 {
    mv.0 as u64
        | (score as i16 as u16 as u64) << 16
        | (eval as i16 as u16 as u64) << 32
        | (depth.clamp(0, 255) as u64) << 48
        | (bound as u64) << 56
        | (pv as u64) << 58
        | (age as u64) << 59
}

#[inline(always)]
fn unpack(d: u64) -> TTEntry {
    TTEntry {
        mv: Move(d as u16),
        score: (d >> 16) as i16 as i32,
        eval: (d >> 32) as i16 as i32,
        depth: (d >> 48 & 255) as i32,
        bound: (d >> 56 & 3) as u8,
        pv: d >> 58 & 1 != 0,
    }
}

/// Mate scores are stored relative to the node, not the root.
#[inline(always)]
pub fn score_to_tt(score: i32, ply: usize) -> i32 {
    if score >= MATE_IN_MAX {
        score + ply as i32
    } else if score <= -MATE_IN_MAX {
        score - ply as i32
    } else {
        score
    }
}

#[inline(always)]
pub fn score_from_tt(score: i32, ply: usize) -> i32 {
    if score >= MATE_IN_MAX {
        score - ply as i32
    } else if score <= -MATE_IN_MAX {
        score + ply as i32
    } else {
        score
    }
}

/// Ask for the cache line at `p`. A hint only: it can make a later read
/// faster, never different.
#[inline(always)]
pub fn prefetch<T>(p: *const T) {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        use core::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
        _mm_prefetch::<_MM_HINT_T0>(p.cast());
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        core::arch::asm!("prfm pldl1keep, [{0}]", in(reg) p, options(nostack, readonly, preserves_flags));
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    let _ = p;
}

impl TT {
    pub fn new(megabytes: usize) -> TT {
        let n = (megabytes.max(1) * 1024 * 1024 / std::mem::size_of::<Bucket>()).max(1);
        // A table the system refuses must not end the engine: a small one
        // that costs nobody else's memory takes its place.
        let buckets = Table::new(n).unwrap_or_else(|| {
            println!("info string no memory for a hash of {megabytes} MB, using 64 MB");
            let small = 64 * 1024 * 1024 / std::mem::size_of::<Bucket>();
            Table::new(small).expect("no memory for the hash table")
        });
        let asking = std::env::var("LT_ASK").is_ok();
        TT {
            buckets,
            age: AtomicU8::new(0),
            shadow: None,
            salt: AtomicU64::new(0),
            iteration: std::sync::atomic::AtomicI32::new(0),
            stamps: (0..if asking { 1 << 23 } else { 0 }).map(|_| AtomicU64::new(0)).collect(),
        }
    }

    /// Empties the table. Must not run while a search uses it.
    pub fn clear(&self) {
        let bytes = self.buckets.len() * std::mem::size_of::<Bucket>();
        let p = self.buckets.ptr.as_ptr().cast::<u8>();
        // SAFETY: the table owns `bytes` bytes of atomics, for which all
        // zero is a valid value, and no other thread accesses them now.
        // Data generation clears its table for every game, a few percent of
        // its time at small node budgets: on x86-64 the zeros are streamed
        // to memory, which skips reading every line in first.
        #[cfg(target_arch = "x86_64")]
        unsafe {
            use core::arch::x86_64::*;
            let z = _mm_setzero_si128();
            let p = p.cast::<__m128i>();
            for i in 0..bytes / 16 {
                _mm_stream_si128(p.add(i), z);
            }
            _mm_sfence();
        }
        #[cfg(not(target_arch = "x86_64"))]
        unsafe {
            std::ptr::write_bytes(p, 0, bytes)
        };
        self.age.store(0, Relaxed);
        if let Some(t) = &self.shadow {
            t.clear();
        }
    }

    pub fn new_search(&self) {
        self.age.store((self.age.load(Relaxed) + 1) & AGE_MASK, Relaxed);
        if let Some(t) = &self.shadow {
            t.new_search();
        }
    }

    #[inline(always)]
    fn bucket(&self, hash: u64) -> &Bucket {
        let i = ((hash as u128 * self.buckets.len() as u128) >> 64) as usize;
        unsafe { self.buckets.get_unchecked(i) }
    }

    #[inline(always)]
    pub fn prefetch(&self, hash: u64) {
        prefetch(self.bucket(hash));
    }

    const LOWER_SIDE: u64 = 0x1357_9BDF_0246_8ACE;
    const UPPER_SIDE: u64 = 0xA5A5_5A5A_C3C3_3C3C;

    /// As good as empty for whoever asks from now on.
    pub fn forget(&self) {
        self.salt.store(0x5EED_1E55, Relaxed);
        self.age.store((self.age.load(Relaxed) + 15) & AGE_MASK, Relaxed);
    }

    pub fn probe(&self, hash: u64, ply: usize) -> Option<TTEntry> {
        let hash = hash ^ self.salt.load(Relaxed);
        for e in &self.bucket(hash).0 {
            let data = e[1].load(Relaxed);
            // Stores fill the first empty slot. Slots never become empty
            // again until the whole table is cleared between games.
            if data == 0 {
                break;
            }
            if e[0].load(Relaxed) ^ data == hash {
                let mut entry = unpack(data);
                entry.score = score_from_tt(entry.score, ply);
                return Some(entry);
            }
        }
        None
    }

    /// Measurement only: one side of the window in a slot of its own.
    fn put_side(&self, hash: u64, score: i32, depth: i32, bound: u8) {
        let age = self.age.load(Relaxed);
        let bucket = self.bucket(hash);
        let (mut slot, mut worst) = (&bucket.0[0], i32::MAX);
        for e in &bucket.0 {
            let data = e[1].load(Relaxed);
            if data == 0 {
                slot = e;
                break;
            }
            if e[0].load(Relaxed) ^ data == hash {
                let old = unpack(data);
                let tighter = if bound == BOUND_LOWER { score > old.score } else { score < old.score };
                if depth < old.depth && !tighter {
                    return;
                }
                slot = e;
                break;
            }
            let quality = (data >> 48 & 255) as i32 - 8 * (age.wrapping_sub((data >> 59) as u8) & AGE_MASK) as i32;
            if quality < worst {
                (slot, worst) = (e, quality);
            }
        }
        let data = pack(Move::NONE, score, self.iteration.load(Relaxed), depth, bound, false, age);
        slot[0].store(hash ^ data, Relaxed);
        slot[1].store(data, Relaxed);
    }

    /// Measurement only: a cut that the search takes without a store.
    pub fn note_cut(&self, hash: u64, score: i32, depth: i32, ply: usize) {
        if *BESIDE_MODE & 32 != 0 {
            let hash = hash ^ self.salt.load(Relaxed);
            let data = pack(Move::NONE, score_to_tt(score, ply), NO_SCORE, depth, BOUND_LOWER, false, self.age.load(Relaxed));
            self.keep_beside(self.bucket(hash), hash, data);
        }
        if let Some(t) = &self.shadow {
            t.put_side(hash ^ TT::LOWER_SIDE ^ 0x77, score_to_tt(score, ply), depth, BOUND_LOWER);
        }
    }

    const QUIESCENCE: u64 = 0x3333_1111_7777_5555;

    /// Measurement only, asked of the large table: write down an answer under
    /// a key of its own, and see whether one settles a question.
    pub fn note(&self, key: u64, score: i32, depth: i32, bound: u8, ply: usize) {
        if bound & BOUND_LOWER != 0 {
            self.put_side(key ^ TT::LOWER_SIDE, score_to_tt(score, ply), depth, BOUND_LOWER);
        }
        if bound & BOUND_UPPER != 0 {
            self.put_side(key ^ TT::UPPER_SIDE, score_to_tt(score, ply), depth, BOUND_UPPER);
        }
    }

    pub fn quiescence_known(&self, hash: u64, alpha: i32, beta: i32, ply: usize) -> bool {
        self.once_known(hash ^ TT::QUIESCENCE, 0, alpha, beta, ply)
    }

    pub fn cut_known(&self, hash: u64, depth: i32, beta: i32, ply: usize) -> bool {
        self.probe(hash ^ TT::LOWER_SIDE ^ 0x77, ply).is_some_and(|e| e.depth >= depth && e.score >= beta)
    }

    /// Measurement only: some result once known settles the question.
    pub fn once_known(&self, hash: u64, depth: i32, alpha: i32, beta: i32, ply: usize) -> bool {
        self.probe(hash ^ TT::LOWER_SIDE, ply).is_some_and(|e| e.depth >= depth && e.score >= beta)
            || self.probe(hash ^ TT::UPPER_SIDE, ply).is_some_and(|e| e.depth >= depth && e.score <= alpha)
    }

    /// Measurement only: the known answer to a question with the iteration
    /// and how many searches ago it was found.
    pub fn answer(&self, hash: u64, depth: i32, alpha: i32, beta: i32, ply: usize) -> Option<(TTEntry, i32, i32)> {
        let age = self.age.load(Relaxed);
        [TT::LOWER_SIDE, TT::UPPER_SIDE].into_iter().find_map(|side| {
            let key = hash ^ side;
            let e = self.probe(key, ply).filter(|e| e.depth >= depth && e.settles(alpha, beta))?;
            Some((e, e.eval, self.searches_ago(key, age)))
        })
    }

    pub fn searches_ago(&self, hash: u64, age: u8) -> i32 {
        let found = self.bucket(hash).0.iter().map(|e| (e[0].load(Relaxed), e[1].load(Relaxed))).find(|&(k, d)| d != 0 && k ^ d == hash);
        found.map_or(-1, |(_, d)| (age.wrapping_sub((d >> 59) as u8) & AGE_MASK) as i32)
    }

    /// The iteration in which the entry of our own table was written and how
    /// many searches ago that was; -1 for unknown.
    pub fn origin(&self, hash: u64) -> (i32, i32) {
        let stamp = self.stamps.get(hash as usize & (self.stamps.len().max(1) - 1)).map_or(0, |s| s.load(Relaxed));
        let iteration = if stamp & !0xFF == hash & !0xFF { (stamp & 0xFF) as i32 } else { -1 };
        (iteration, self.searches_ago(hash, self.age.load(Relaxed)))
    }

    pub fn beside(&self, hash: u64, ply: usize, upper: bool) -> Option<TTEntry> {
        let key = hash ^ BESIDE ^ (upper as u64) << 7;
        self.bucket(hash).0.iter().find_map(|e| {
            let data = e[1].load(Relaxed);
            (data != 0 && e[0].load(Relaxed) ^ data == key).then(|| {
                let mut entry = unpack(data);
                entry.score = score_from_tt(entry.score, ply);
                entry
            })
        })
    }

    fn keep_beside(&self, bucket: &Bucket, hash: u64, data: u64) {
        let age = self.age.load(Relaxed);
        let quality = |d: u64| (d >> 48 & 255) as i32 - 8 * (age.wrapping_sub((d >> 59) as u8) & AGE_MASK) as i32;
        let (mut slot, mut worst) = (None, quality(data));
        // With bit 64 each side of the window has a slot of its own.
        let upper = *BESIDE_MODE & 64 != 0 && (data >> 56 & 3) as u8 == BOUND_UPPER;
        let own = hash ^ BESIDE ^ (upper as u64) << 7;
        for e in &bucket.0 {
            let there = e[1].load(Relaxed);
            let key = e[0].load(Relaxed) ^ there;
            if there == 0 {
                slot = Some(e);
                break;
            }
            if key == own {
                slot = (*BESIDE_MODE & 16 != 0 || quality(there) <= quality(data) + 3).then_some(e);
                break;
            }
            if key != hash && quality(there) < worst {
                (slot, worst) = (Some(e), quality(there));
            }
        }
        if let Some(e) = slot {
            e[0].store(own ^ data, Relaxed);
            e[1].store(data, Relaxed);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn store(
        &self,
        hash: u64,
        mut mv: Move,
        score: i32,
        eval: i32,
        depth: i32,
        bound: u8,
        pv: bool,
        ply: usize,
    ) {
        if let Some(t) = &self.shadow && depth == 0 && bound != BOUND_NONE {
            t.note(hash ^ TT::QUIESCENCE, score, 0, bound, ply);
        }
        if let Some(t) = &self.shadow && depth > 0 {
            if bound & BOUND_LOWER != 0 {
                t.put_side(hash ^ TT::LOWER_SIDE, score_to_tt(score, ply), depth, BOUND_LOWER);
            }
            if bound & BOUND_UPPER != 0 {
                t.put_side(hash ^ TT::UPPER_SIDE, score_to_tt(score, ply), depth, BOUND_UPPER);
            }
        }
        let hash = hash ^ self.salt.load(Relaxed);
        let age = self.age.load(Relaxed);
        let bucket = self.bucket(hash);
        let mut slot = &bucket.0[0];
        let mut worst = i32::MAX;
        for e in &bucket.0 {
            let data = e[1].load(Relaxed);
            if data == 0 {
                slot = e;
                break;
            }
            if e[0].load(Relaxed) ^ data == hash {
                // An evaluation is never worth more than what is already known.
                if bound == BOUND_NONE {
                    return;
                }
                let old = unpack(data);
                let old_age = (data >> 59) as u8;
                if mv.is_none() {
                    mv = old.mv;
                }
                // Keep a deeper result for the same position from this search,
                // but still remember the newer best move.
                let mode = *BESIDE_MODE;
                if bound != BOUND_EXACT && (old_age == age || mode & 8 != 0) && depth + 4 + 2 * pv as i32 <= old.depth
                {
                    if mv != old.mv {
                        let patched = (data & !0xFFFF) | mv.0 as u64;
                        e[0].store(hash ^ patched, Relaxed);
                        e[1].store(patched, Relaxed);
                    }
                    let news = old.bound & bound == 0
                        || if bound == BOUND_LOWER { score_to_tt(score, ply) > old.score } else { score_to_tt(score, ply) < old.score };
                    if mode & 1 != 0 && depth > 0 && news {
                        let data = pack(mv, score_to_tt(score, ply), NO_SCORE, depth, bound, false, age);
                        self.keep_beside(bucket, hash, data);
                    }
                    return;
                }
                let covered = if old.bound & !bound != 0 { old.depth < depth } else { old.depth <= depth };
                let bit = if old.bound & !bound != 0 { 2 } else { 4 };
                if mode & bit != 0 && old.depth > 0 && old.bound != BOUND_NONE && !covered {
                    self.keep_beside(bucket, hash, data);
                }
                slot = e;
                break;
            }
            // Otherwise replace the shallowest, oldest entry.
            let old_age = (data >> 59) as u8;
            let quality = (data >> 48 & 255) as i32 - 8 * (age.wrapping_sub(old_age) & AGE_MASK) as i32;
            if quality < worst {
                worst = quality;
                slot = e;
            }
        }
        let data = pack(mv, score_to_tt(score, ply), eval, depth, bound, pv, age);
        slot[0].store(hash ^ data, Relaxed);
        slot[1].store(data, Relaxed);
        if let Some(stamp) = self.stamps.get(hash as usize & (self.stamps.len().max(1) - 1)) {
            stamp.store(hash & !0xFF | self.iteration.load(Relaxed) as u64 & 0xFF, Relaxed);
        }
    }

    /// Per-mille of sampled entries written during the current search.
    pub fn hashfull(&self) -> usize {
        let age = self.age.load(Relaxed);
        let sample = self.buckets.len().min(250);
        let mut used = 0;
        for b in &self.buckets[..sample] {
            for e in &b.0 {
                let data = e[1].load(Relaxed);
                used += (data != 0 && (data >> 59) as u8 == age) as usize;
            }
        }
        used * 1000 / (sample * BUCKET_ENTRIES)
    }
}
