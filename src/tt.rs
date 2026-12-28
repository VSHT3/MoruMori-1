//! Transposition table: cache-line buckets of four 16-byte entries, safe to
//! share between search threads without locks. Each entry stores `key ^ data`
//! beside `data`, so a torn write simply fails verification.

use crate::machine::Crew;
use crate::types::*;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// Entry that holds only the static evaluation: its score means nothing
/// and it can never cut, bound a score or vouch for a move.
pub const BOUND_NONE: u8 = 0;
pub const BOUND_UPPER: u8 = 1;
pub const BOUND_LOWER: u8 = 2;
pub const BOUND_EXACT: u8 = 3;

const BUCKET_ENTRIES: usize = 4;
const AGE_MASK: u8 = 31;

/// Added to the depth of a result that the first thread may count a ply deeper
/// than it is (`Worker::signed`). No search is this deep, so the bit is free.
pub const LENT: i32 = 128;

#[repr(align(64))]
struct Bucket([[AtomicU64; 2]; BUCKET_ENTRIES]);

/// The bucket array, all zero bytes (a valid empty table). On Linux, and on
/// Windows where the user may, a table of 2 MiB or more is on huge pages
/// (`zeroed`); it cannot change what a search does.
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

/// Megabytes of the table that replaces one the system refuses.
const SMALL_MB: usize = if cfg!(single) { 1 } else { 64 };

/// The alignment that asks `zeroed` for huge pages: their size.
pub const HUGE: usize = 2 << 20;

/// Mark `bytes` of memory at `p`, aligned to a huge page, for huge pages. What
/// the allocator hands out may have been in use before: its small pages are
/// given back first, because only a first touch brings a huge one. A refusal
/// only costs the speed-up.
///
/// # Safety
/// The memory is the caller's alone and holds nothing yet.
#[cfg(target_os = "linux")]
pub unsafe fn mark_huge(p: *mut u8, bytes: usize) {
    const DONTNEED: i32 = 4;
    const HUGEPAGE: i32 = 14;
    unsafe {
        // Whole pages only: a neighbour may begin on the last.
        madvise(p.cast(), bytes / HUGE * HUGE, DONTNEED);
        madvise(p.cast(), bytes, HUGEPAGE);
    }
}
#[cfg(not(target_os = "linux"))]
unsafe fn mark_huge(_: *mut u8, _: usize) {}

/// Memory full of zeros, or null if the system has no room for it. On Linux
/// what is aligned to a huge page is marked for them before its first touch,
/// which removes most of the processor's page-table misses. Windows has pages
/// of that size only for some (src/pages.rs). To be given back with `free`.
///
/// # Safety
/// As for `std::alloc::alloc`: `layout` must not be empty.
pub unsafe fn zeroed(layout: std::alloc::Layout) -> *mut u8 {
    #[cfg(target_os = "linux")]
    if layout.align() >= HUGE {
        unsafe {
            let p = std::alloc::alloc(layout);
            if !p.is_null() {
                mark_huge(p, layout.size());
                std::ptr::write_bytes(p, 0, layout.size());
            }
            return p;
        }
    }
    #[cfg(windows)]
    {
        let p = crate::pages::zeroed(layout.size());
        if !p.is_null() {
            return p;
        }
    }
    unsafe { std::alloc::alloc_zeroed(layout) }
}

/// Give back what `zeroed` or the global allocator gave.
///
/// # Safety
/// As for `std::alloc::dealloc`: it was given for this layout, and nobody uses
/// it any more.
pub unsafe fn free(p: *mut u8, layout: std::alloc::Layout) {
    #[cfg(windows)]
    if unsafe { crate::pages::free(p) } {
        return;
    }
    unsafe { std::alloc::dealloc(p, layout) }
}

/// The owner of one value in memory from `zeroed`: a box, except on Windows,
/// whose large pages a box could not give back. There the compiler lends out
/// two of its fields at once only by way of `&mut *own`.
#[cfg(not(windows))]
pub type Own<T> = Box<T>;
#[cfg(windows)]
pub struct Own<T>(std::ptr::NonNull<T>);

#[cfg(windows)]
mod own {
    use super::Own;

    // SAFETY: it owns its value as a box does.
    unsafe impl<T: Send> Send for Own<T> {}
    unsafe impl<T: Sync> Sync for Own<T> {}

    impl<T> Own<T> {
        /// # Safety
        /// `p` is from `zeroed`, for the layout of `T`, holds a valid value and
        /// has no other owner.
        pub unsafe fn from_raw(p: *mut T) -> Own<T> {
            // SAFETY: a value is never at null.
            Own(unsafe { std::ptr::NonNull::new_unchecked(p) })
        }
    }

    impl<T> std::ops::Deref for Own<T> {
        type Target = T;
        #[inline(always)]
        fn deref(&self) -> &T {
            // SAFETY: valid until `drop`.
            unsafe { self.0.as_ref() }
        }
    }

    impl<T> std::ops::DerefMut for Own<T> {
        #[inline(always)]
        fn deref_mut(&mut self) -> &mut T {
            // SAFETY: as above, and nobody else has it.
            unsafe { self.0.as_mut() }
        }
    }

    impl<T> Drop for Own<T> {
        fn drop(&mut self) {
            // SAFETY: as `from_raw` was promised, and this is the end of it.
            unsafe {
                self.0.as_ptr().drop_in_place();
                super::free(self.0.as_ptr().cast(), std::alloc::Layout::new::<T>());
            }
        }
    }
}

// Bytes of the tables this thread has made and not dropped, and the most
// there were at once.
#[cfg(test)]
thread_local! {
    pub static HELD: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// So much of a table keeps a thread of its own busy making or clearing it.
const HANDFUL: usize = 32 << 20;

/// How many of the crew's threads share the work on so much memory: at least
/// one from every place. Without threads (`cfg(single)`) one, however many
/// cores search (boot/).
fn hands(crew: &Crew, bytes: usize) -> usize {
    if cfg!(single) {
        return 1;
    }
    (bytes / HANDFUL).max(crew.places()).clamp(1, crew.threads())
}

/// Every `parts`-th huge page of the memory, from page number `part` on.
fn pages(memory: *mut u8, bytes: usize, part: usize, parts: usize) -> impl Iterator<Item = (*mut u8, usize)> {
    (part * HUGE..bytes).step_by(parts * HUGE).map(move |at| (memory.wrapping_add(at), HUGE.min(bytes - at)))
}

/// So much of a table each hand makes at a time.
const MOUTHFUL: usize = 16 << 20;
/// How many milliseconds a table waits for huge pages, beside 250 for every
/// gigabyte: where they are at hand, one thread takes about as long, and a
/// table of 256 GB is worth a minute of waiting, for a game with it takes hours.
const PATIENCE: usize = 2000;

/// `zeroed` for a large table: one thread would take long over hundreds of
/// gigabytes. The crew's threads touch its pages first, each the
/// next in turn, so that the table lies spread over all their places.
///
/// Where the free memory lies in small pieces, as after days of work or beside
/// a large file cache, Linux clears the room for every huge page that it is
/// asked for: 4 GB took 30 seconds, and an app may give up on us. So after a
/// while the rest is taken as it comes. (Set to `always`, the system still gives
/// the huge pages it has: as many of those 4 GB, in 2 seconds.)
///
/// # Safety
/// As for `std::alloc::alloc`: `layout` must not be empty.
unsafe fn zeroed_by(crew: &Crew, layout: std::alloc::Layout) -> *mut u8 {
    let (bytes, parts) = (layout.size(), hands(crew, layout.size()));
    let huge = cfg!(target_os = "linux") && layout.align() >= HUGE;
    // Windows hands out zeros, page by page when they are first asked for.
    // Elsewhere the standard library writes them, for memory aligned like ours.
    let lazy = cfg!(windows);
    if parts == 1 && !huge || lazy && crew.places() == 0 {
        return unsafe { zeroed(layout) };
    }
    unsafe {
        let p = if lazy { std::alloc::alloc_zeroed(layout) } else { std::alloc::alloc(layout) };
        if p.is_null() {
            return p;
        }
        crew.interleave(p, bytes);
        let start = crate::search::Instant::now();
        for from in (0..bytes).step_by(parts * MOUTHFUL) {
            let (memory, bytes) = (p.add(from), (bytes - from).min(parts * MOUTHFUL));
            if huge && start.elapsed().as_millis() as usize <= PATIENCE + (from >> 22) {
                mark_huge(memory, bytes);
            }
            let memory = std::sync::atomic::AtomicPtr::new(memory);
            crew.share(parts, |part| {
                for (page, len) in pages(memory.load(Relaxed), bytes, part, parts) {
                    std::ptr::write_bytes(page, 0, len);
                }
            });
        }
        p
    }
}

/// Zeros for memory that has been in use.
///
/// # Safety
/// The memory is the caller's alone, begins at a multiple of 16 and has a
/// multiple of 16 bytes.
unsafe fn wipe(memory: *mut u8, bytes: usize) {
    // Data generation clears its table for every game, a few percent of
    // its time at small node budgets: on x86-64 the zeros are streamed
    // to memory, which skips reading every line in first.
    #[cfg(target_arch = "x86_64")]
    unsafe {
        use core::arch::x86_64::*;
        let z = _mm_setzero_si128();
        let p = memory.cast::<__m128i>();
        for i in 0..bytes / 16 {
            _mm_stream_si128(p.add(i), z);
        }
        _mm_sfence();
    }
    #[cfg(not(target_arch = "x86_64"))]
    unsafe {
        std::ptr::write_bytes(memory, 0, bytes)
    };
}

impl Table {
    /// None if the system has no room for it.
    fn new(len: usize, crew: &Crew) -> Option<Table> {
        let bytes = len.checked_mul(std::mem::size_of::<Bucket>())?;
        let huge = cfg!(target_os = "linux") && bytes >= HUGE;
        let align = if huge { HUGE } else { std::mem::align_of::<Bucket>() };
        let layout = std::alloc::Layout::from_size_align(bytes, align).ok()?;
        unsafe {
            let p = zeroed_by(crew, layout);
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
        unsafe { free(self.ptr.as_ptr().cast(), self.layout) }
    }
}

pub struct TT {
    buckets: Table,
    age: AtomicU8,
    /// The threads that made the table and clear it.
    crew: Crew,
}

/// The bucket of a position: its hash as a fraction of the table's length,
/// for any length.
#[inline(always)]
fn place(hash: u64, buckets: usize) -> usize {
    // The upper half of the product; where a length has 32 bits, in two
    // steps instead of a 128-bit multiplication, with the same result.
    #[cfg(target_pointer_width = "64")]
    return ((hash as u128 * buckets as u128) >> 64) as usize;
    #[cfg(not(target_pointer_width = "64"))]
    {
        let len = buckets as u64;
        (((hash >> 32) * len + ((hash & 0xFFFF_FFFF) * len >> 32)) >> 32) as usize
    }
}

#[derive(Clone, Copy)]
pub struct TTEntry {
    pub mv: Move,
    pub score: i32,
    pub eval: i32,
    pub depth: i32,
    pub bound: u8,
    pub pv: bool,
    /// The first thread may borrow a ply here.
    pub lent: bool,
}

impl TTEntry {
    /// The stored score answers a search of the window (alpha, beta).
    #[inline(always)]
    pub fn settles(&self, alpha: i32, beta: i32) -> bool {
        const { assert!(BOUND_EXACT == BOUND_LOWER | BOUND_UPPER) };
        // Which bound it is follows no pattern: only the answer is a branch.
        self.bound == BOUND_EXACT
            || (self.bound & BOUND_LOWER != 0) & (self.score >= beta) | (self.bound & BOUND_UPPER != 0) & (self.score <= alpha)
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
        depth: (d >> 48 & 127) as i32,
        bound: (d >> 56 & 3) as u8,
        pv: d >> 58 & 1 != 0,
        lent: d >> 55 & 1 != 0,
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
        // `:x`: a watch has pointers of 32 bits in registers of 64.
        core::arch::asm!("prfm pldl1keep, [{0:x}]", in(reg) p, options(nostack, readonly, preserves_flags));
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    let _ = p;
}

/// The most megabytes up to `wanted`, by halves, that leave room for what the
/// search needs beside its table and asks for later, some 7 MB. For the hosts
/// without threads (src/single.rs), old PCs among them.
fn fitting(wanted: usize) -> usize {
    let mut megabytes = wanted;
    while megabytes > SMALL_MB {
        let (mut rest, mut table) = (Vec::<u8>::new(), Vec::<u8>::new());
        let fits = rest.try_reserve_exact(8 << 20).is_ok() && table.try_reserve_exact(megabytes.saturating_mul(1 << 20)).is_ok();
        // Or the compiler sees that nobody uses them and asks for nothing.
        std::hint::black_box((&rest, &table));
        if fits {
            break;
        }
        megabytes /= 2;
    }
    megabytes
}

impl TT {
    /// A table for one thread.
    #[cfg(test)]
    pub fn new(megabytes: usize) -> TT {
        TT::on(Crew::new(1), megabytes)
    }

    /// A table for the threads of `crew`.
    pub fn on(crew: Crew, megabytes: usize) -> TT {
        // More buckets than any system has room for if the count would not
        // even fit a number (4 GB and more on 32 bits).
        let n = megabytes.max(1).saturating_mul(1024 * 1024 / std::mem::size_of::<Bucket>());
        // A table the system refuses must not end the engine: a small one
        // that costs nobody else's memory takes its place.
        let room = if cfg!(single) { fitting(megabytes) } else { megabytes };
        let made = if room < megabytes { None } else { Table::new(n, &crew) };
        let buckets = made.unwrap_or_else(|| {
            let small_mb = if room < megabytes { room } else { SMALL_MB };
            println!("info string no memory for a hash of {megabytes} MB, using {small_mb} MB");
            let small = small_mb * 1024 * 1024 / std::mem::size_of::<Bucket>();
            Table::new(small, &crew).expect("no memory for the hash table")
        });
        TT { buckets, age: AtomicU8::new(0), crew }
    }

    /// Empties the table. Must not run while a search uses it.
    pub fn clear(&self) {
        let bytes = self.buckets.len() * std::mem::size_of::<Bucket>();
        let parts = hands(&self.crew, bytes);
        // SAFETY: the table owns `bytes` bytes of atomics, for which all
        // zero is a valid value, and no other thread accesses them now.
        if parts == 1 {
            unsafe { wipe(self.buckets.ptr.as_ptr().cast(), bytes) };
        } else {
            self.crew.share(parts, |part| {
                for (page, len) in pages(self.buckets.ptr.as_ptr().cast(), bytes, part, parts) {
                    unsafe { wipe(page, len) };
                }
            });
        }
        self.age.store(0, Relaxed);
    }

    pub fn new_search(&self) {
        self.age.store((self.age.load(Relaxed) + 1) & AGE_MASK, Relaxed);
    }

    #[inline(always)]
    fn bucket(&self, hash: u64) -> &Bucket {
        unsafe { self.buckets.get_unchecked(place(hash, self.buckets.len())) }
    }

    #[inline(always)]
    pub fn prefetch(&self, hash: u64) {
        prefetch(self.bucket(hash));
    }

    /// Which slots hold `hash`, a bit each.
    #[inline(always)]
    fn holds(bucket: &Bucket, hash: u64) -> u32 {
        let mut mask = 0;
        for (i, e) in bucket.0.iter().enumerate() {
            mask |= ((e[0].load(Relaxed) ^ e[1].load(Relaxed) == hash) as u32) << i;
        }
        mask
    }

    pub fn probe(&self, hash: u64, ply: usize) -> Option<TTEntry> {
        if crate::lab::ask() == 4 {
            let bucket = self.bucket(hash);
            let mask = TT::holds(bucket, hash);
            if mask == 0 {
                return None;
            }
            let mut entry = unpack(bucket.0[mask.trailing_zeros() as usize & 3][1].load(Relaxed));
            entry.score = score_from_tt(entry.score, ply);
            return Some(entry);
        }
        if crate::lab::ask() >= 1 {
            let mut found = 0;
            for e in self.bucket(hash).0.iter().rev() {
                let data = e[1].load(Relaxed);
                found = std::hint::select_unpredictable(e[0].load(Relaxed) ^ data == hash, data, found);
            }
            if found == 0 {
                return None;
            }
            let mut entry = unpack(found);
            entry.score = score_from_tt(entry.score, ply);
            return Some(entry);
        }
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
        // The mark does not count when results are compared.
        let (depth, lent) = (depth & (LENT - 1), depth & LENT);
        let age = self.age.load(Relaxed);
        let bucket = self.bucket(hash);
        if crate::lab::ask() == 2 {
            let (mut at, mut same, mut worst, mut least) = (0, usize::MAX, 0, i32::MAX);
            for (i, e) in bucket.0.iter().enumerate() {
                let data = e[1].load(Relaxed);
                same = std::hint::select_unpredictable(e[0].load(Relaxed) ^ data == hash, i, same);
                let old_age = (data >> 59) as u8;
                let quality = (data >> 48 & 127) as i32 - 8 * (age.wrapping_sub(old_age) & AGE_MASK) as i32;
                // The first empty one before all others.
                let quality = std::hint::select_unpredictable(data == 0, i32::MIN, quality);
                worst = std::hint::select_unpredictable(quality < least, i, worst);
                least = least.min(quality);
            }
            if same != usize::MAX {
                at = same;
                let e = &bucket.0[same & 3];
                let data = e[1].load(Relaxed);
                if bound == BOUND_NONE {
                    return;
                }
                let old = unpack(data);
                let old_age = (data >> 59) as u8;
                if mv.is_none() {
                    mv = old.mv;
                }
                if bound != BOUND_EXACT && old_age == age && depth + 4 + 2 * pv as i32 <= old.depth {
                    if mv != old.mv {
                        let patched = (data & !0xFFFF) | mv.0 as u64;
                        e[0].store(hash ^ patched, Relaxed);
                        e[1].store(patched, Relaxed);
                    }
                    return;
                }
            } else {
                at += worst;
            }
            let data = pack(mv, score_to_tt(score, ply), eval, depth | lent, bound, pv, age);
            let slot = &bucket.0[at & 3];
            slot[0].store(hash ^ data, Relaxed);
            slot[1].store(data, Relaxed);
            return;
        }
        if crate::lab::ask() >= 3 {
            let mask = TT::holds(bucket, hash);
            let slot = if mask != 0 {
                let e = &bucket.0[mask.trailing_zeros() as usize & 3];
                let data = e[1].load(Relaxed);
                if bound == BOUND_NONE {
                    return;
                }
                let old = unpack(data);
                let old_age = (data >> 59) as u8;
                if mv.is_none() {
                    mv = old.mv;
                }
                if bound != BOUND_EXACT && old_age == age && depth + 4 + 2 * pv as i32 <= old.depth {
                    if mv != old.mv {
                        let patched = (data & !0xFFFF) | mv.0 as u64;
                        e[0].store(hash ^ patched, Relaxed);
                        e[1].store(patched, Relaxed);
                    }
                    return;
                }
                e
            } else {
                let mut slot = &bucket.0[0];
                let mut worst = i32::MAX;
                for e in &bucket.0 {
                    let data = e[1].load(Relaxed);
                    if data == 0 {
                        slot = e;
                        break;
                    }
                    let old_age = (data >> 59) as u8;
                    let quality = (data >> 48 & 127) as i32 - 8 * (age.wrapping_sub(old_age) & AGE_MASK) as i32;
                    if quality < worst {
                        worst = quality;
                        slot = e;
                    }
                }
                slot
            };
            let data = pack(mv, score_to_tt(score, ply), eval, depth | lent, bound, pv, age);
            slot[0].store(hash ^ data, Relaxed);
            slot[1].store(data, Relaxed);
            return;
        }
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
                if bound != BOUND_EXACT && old_age == age && depth + 4 + 2 * pv as i32 <= old.depth
                {
                    if mv != old.mv {
                        let patched = (data & !0xFFFF) | mv.0 as u64;
                        e[0].store(hash ^ patched, Relaxed);
                        e[1].store(patched, Relaxed);
                    }
                    return;
                }
                slot = e;
                break;
            }
            // Otherwise replace the shallowest, oldest entry.
            let old_age = (data >> 59) as u8;
            let quality = (data >> 48 & 127) as i32 - 8 * (age.wrapping_sub(old_age) & AGE_MASK) as i32;
            if quality < worst {
                worst = quality;
                slot = e;
            }
        }
        let data = pack(mv, score_to_tt(score, ply), eval, depth | lent, bound, pv, age);
        slot[0].store(hash ^ data, Relaxed);
        slot[1].store(data, Relaxed);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::imagined;

    /// Made and cleared by many hands, every bucket is empty, also with a last
    /// page that is no whole one.
    #[test]
    fn shared_work_leaves_nothing_out() {
        for crew in [Crew::new(1), Crew::new(5), imagined(&[2, 1], 7)] {
            let tt = TT::on(crew, 161);
            let used = || tt.buckets.iter().flat_map(|b| &b.0).filter(|e| e[1].load(Relaxed) != 0).count();
            assert_eq!(used(), 0);
            for b in tt.buckets.iter() {
                b.0[3][1].store(u64::MAX, Relaxed);
            }
            assert_eq!(used(), tt.buckets.len());
            tt.clear();
            assert_eq!(used(), 0);
        }
    }

    /// More than 2^32 buckets: a table of 1 TiB that has no memory behind it
    /// but where it is used. A system that will not promise so much skips it.
    #[test]
    #[cfg(all(target_pointer_width = "64", any(target_os = "linux", target_os = "macos")))]
    fn a_table_beyond_32_bits() {
        use core::ffi::{c_int, c_void};
        unsafe extern "C" {
            fn mmap(at: *mut c_void, bytes: usize, protection: c_int, flags: c_int, file: c_int, from: i64) -> *mut c_void;
            fn munmap(at: *mut c_void, bytes: usize) -> c_int;
        }
        // Private memory of no file, not counted against what there is.
        const FLAGS: c_int = if cfg!(target_os = "linux") { 0x2 | 0x20 | 0x4000 } else { 0x2 | 0x1000 | 0x40 };
        assert_eq!(place(u64::MAX, 1 << 34), (1 << 34) - 1);
        assert_eq!(place(1 << 63, (1 << 34) + 2), (1 << 33) + 1);
        let len = (1usize << 40) / std::mem::size_of::<Bucket>();
        let layout = std::alloc::Layout::array::<Bucket>(len).unwrap();
        // Not `alloc_zeroed`, which may write every zero itself.
        let memory = unsafe { mmap(std::ptr::null_mut(), layout.size(), 3, FLAGS, -1, 0) };
        if memory.addr() == usize::MAX {
            return;
        }
        let ptr = std::ptr::NonNull::new(memory.cast()).unwrap();
        // Given back below, not by the table.
        let tt = std::mem::ManuallyDrop::new(TT {
            buckets: Table { ptr, len, layout },
            age: AtomicU8::new(0),
            crew: Crew::new(1),
        });
        let hash = |i: u64| (i + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for i in 0..500 {
            tt.store(hash(i), Move(i as u16 + 1), i as i32, -7, 9, BOUND_EXACT, false, 0);
        }
        assert!((0..500).filter(|&i| place(hash(i), len) > u32::MAX as usize).count() > 300);
        for i in 0..500 {
            let e = tt.probe(hash(i), 0).unwrap();
            assert!(e.mv == Move(i as u16 + 1) && e.score == i as i32 && e.eval == -7 && e.depth == 9);
        }
        assert_eq!(unsafe { munmap(memory, layout.size()) }, 0);
    }
}
