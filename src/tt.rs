//! Transposition table: 32-byte clusters of three 10-byte entries, two
//! clusters to a cache line, shared between search threads without locks.
//! An entry is 8 bytes of data and a 16-bit check: hash bits the cluster
//! index does not use, XORed with a fold of the data, so that a write torn
//! between two threads almost always fails verification. A false match (one
//! in 2^16 per occupied slot probed) can only offer a wrong move, which the
//! search validates, or a wrong score, as in any engine with short keys.

use crate::types::*;
use std::sync::atomic::{AtomicU8, AtomicU16, AtomicU64, Ordering::Relaxed};

/// Entry that holds only the static evaluation: its score means nothing
/// and it can never cut, bound a score or vouch for a move.
pub const BOUND_NONE: u8 = 0;
pub const BOUND_UPPER: u8 = 1;
pub const BOUND_LOWER: u8 = 2;
pub const BOUND_EXACT: u8 = 3;

const CLUSTER_ENTRIES: usize = 3;
const AGE_MASK: u8 = 31;

/// Three entries; all zero bytes is an empty cluster (stored depths are
/// one more than the search depth, so a used entry never has depth 0).
#[repr(C, align(32))]
struct Cluster {
    checks: [AtomicU16; CLUSTER_ENTRIES],
    _pad: u16,
    data: [AtomicU64; CLUSTER_ENTRIES],
}

const _: () = assert!(std::mem::size_of::<Cluster>() == 32);

/// The 16-bit check of an entry: hash bits below those that choose the
/// cluster, XORed with the data folded to 16 bits.
#[inline(always)]
fn check(hash: u64, data: u64) -> u16 {
    (hash ^ data ^ data >> 16 ^ data >> 32 ^ data >> 48) as u16
}

#[inline(always)]
fn occupied(data: u64) -> bool {
    data >> 48 & 255 != 0
}

/// The cluster array, all zero bytes (a valid empty table). On Linux a table
/// of 2 MiB or more is aligned to 2 MiB and marked for transparent huge pages
/// before its first touch, which removes most of the processor's page-table
/// misses on a large table; it cannot change what a search does.
struct Table {
    ptr: std::ptr::NonNull<Cluster>,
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

impl Table {
    fn new(len: usize) -> Table {
        const HUGE: usize = 2 << 20;
        let bytes = len * std::mem::size_of::<Cluster>();
        let huge = cfg!(target_os = "linux") && bytes >= HUGE;
        let align = if huge { HUGE } else { std::mem::align_of::<Cluster>() };
        let layout = std::alloc::Layout::from_size_align(bytes, align).unwrap();
        unsafe {
            let p = if huge { std::alloc::alloc(layout) } else { std::alloc::alloc_zeroed(layout) };
            if p.is_null() {
                std::alloc::handle_alloc_error(layout);
            }
            if huge {
                // MADV_HUGEPAGE; a refusal only costs the speed-up.
                #[cfg(target_os = "linux")]
                madvise(p.cast(), bytes, 14);
                std::ptr::write_bytes(p, 0, bytes);
            }
            Table { ptr: std::ptr::NonNull::new_unchecked(p.cast()), len, layout }
        }
    }
}

impl std::ops::Deref for Table {
    type Target = [Cluster];
    fn deref(&self) -> &[Cluster] {
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }
}

impl Drop for Table {
    fn drop(&mut self) {
        unsafe { std::alloc::dealloc(self.ptr.as_ptr().cast(), self.layout) }
    }
}

pub struct TT {
    clusters: Table,
    age: AtomicU8,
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

#[inline(always)]
fn pack(mv: Move, score: i32, eval: i32, depth: i32, bound: u8, pv: bool, age: u8) -> u64 {
    mv.0 as u64
        | (score as i16 as u16 as u64) << 16
        | (eval as i16 as u16 as u64) << 32
        | (depth.clamp(0, 254) as u64 + 1) << 48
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
        depth: (d >> 48 & 255) as i32 - 1,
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

impl TT {
    pub fn new(megabytes: usize) -> TT {
        let n = (megabytes.max(1) * 1024 * 1024 / std::mem::size_of::<Cluster>()).max(1);
        TT { clusters: Table::new(n), age: AtomicU8::new(0) }
    }

    /// Empties the table. Must not run while a search uses it.
    pub fn clear(&self) {
        let bytes = self.clusters.len() * std::mem::size_of::<Cluster>();
        let p = self.clusters.ptr.as_ptr().cast::<u8>();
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
    }

    pub fn new_search(&self) {
        self.age.store((self.age.load(Relaxed) + 1) & AGE_MASK, Relaxed);
    }

    #[inline(always)]
    fn cluster(&self, hash: u64) -> &Cluster {
        let i = ((hash as u128 * self.clusters.len() as u128) >> 64) as usize;
        unsafe { self.clusters.get_unchecked(i) }
    }

    #[inline(always)]
    pub fn prefetch(&self, hash: u64) {
        #[cfg(target_arch = "x86_64")]
        unsafe {
            use core::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
            _mm_prefetch::<_MM_HINT_T0>(self.cluster(hash) as *const Cluster as *const i8);
        }
        // A hint only: it can make the probe faster, never different.
        #[cfg(target_arch = "aarch64")]
        unsafe {
            core::arch::asm!(
                "prfm pldl1keep, [{0}]",
                in(reg) self.cluster(hash) as *const Cluster,
                options(nostack, readonly, preserves_flags)
            );
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        let _ = hash;
    }

    pub fn probe(&self, hash: u64, ply: usize) -> Option<TTEntry> {
        let b = self.cluster(hash);
        for i in 0..CLUSTER_ENTRIES {
            let data = b.data[i].load(Relaxed);
            // Stores fill the first empty slot. Slots never become empty
            // again until the whole table is cleared between games.
            if !occupied(data) {
                break;
            }
            if b.checks[i].load(Relaxed) == check(hash, data) {
                let mut entry = unpack(data);
                entry.score = score_from_tt(entry.score, ply);
                return Some(entry);
            }
        }
        None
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
        let age = self.age.load(Relaxed);
        let b = self.cluster(hash);
        let mut slot = 0;
        let mut worst = i32::MAX;
        for i in 0..CLUSTER_ENTRIES {
            let data = b.data[i].load(Relaxed);
            if !occupied(data) {
                slot = i;
                break;
            }
            if b.checks[i].load(Relaxed) == check(hash, data) {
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
                if bound != BOUND_EXACT && old_age == age && depth + 4 + 2 * pv as i32 <= old.depth
                {
                    if mv != old.mv {
                        let patched = (data & !0xFFFF) | mv.0 as u64;
                        b.data[i].store(patched, Relaxed);
                        b.checks[i].store(check(hash, patched), Relaxed);
                    }
                    return;
                }
                slot = i;
                break;
            }
            // Otherwise replace the shallowest, oldest entry.
            let old_age = (data >> 59) as u8;
            let quality = (data >> 48 & 255) as i32 - 8 * (age.wrapping_sub(old_age) & AGE_MASK) as i32;
            if quality < worst {
                worst = quality;
                slot = i;
            }
        }
        let data = pack(mv, score_to_tt(score, ply), eval, depth, bound, pv, age);
        b.data[slot].store(data, Relaxed);
        b.checks[slot].store(check(hash, data), Relaxed);
    }

    /// Per-mille of sampled entries written during the current search.
    pub fn hashfull(&self) -> usize {
        let age = self.age.load(Relaxed);
        let sample = self.clusters.len().min(334);
        let mut used = 0;
        for b in &self.clusters[..sample] {
            for d in &b.data {
                let data = d.load(Relaxed);
                used += (occupied(data) && (data >> 59) as u8 == age) as usize;
            }
        }
        used * 1000 / (sample * CLUSTER_ENTRIES)
    }
}
