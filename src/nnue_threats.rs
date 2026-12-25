//! Threat build (`--features threats`): the accumulator stack with threat
//! rows added into the same accumulator as the piece rows. Design in
//! `docs/threats-v2.md`.
//!
//! What changes against the plain build:
//! - `push` also records the move's raw threat changes (`threats::record`)
//!   and the kings' squares; nothing is indexed there.
//! - A view is brought up to date only when evaluated: each ply on the way
//!   turns its raw changes into that view's features and applies them with
//!   the ply's piece rows in one pass.
//! - Only a king move that changes its side's mirror forces a rebuild
//!   (piece part from the refresh cache, then every threat of the board),
//!   once, at the ply of the king move.
//!   A king move that changes only the bucket keeps the threat part:
//!   new = old - old piece part + new piece part + threat changes, the piece
//!   parts from the refresh cache; past THREAT_HIDDEN, where no threat
//!   reaches, simply the new piece part.
//! - Pawn pairs (`cfg(pawn_pairs)`): `push` keeps the pawns before and after
//!   the move, a view finds and indexes the pair changes with the threat
//!   changes, and their rows join the threat rows (same width, same lists).
//!
//! Ideas that Stockfish has too: both views in one pass (`step`), the refresh
//! by comparing whole boards (`changed`), and a change of bucket without a
//! rebuild (`rebucket`; Coda as well).

use super::*;
#[cfg(pawn_pairs)]
use crate::pawn_pairs::{self, Skeletons};
use crate::threats::{self, Deltas, MAX_ACTIVE, MAX_DELTAS};
use std::mem::MaybeUninit;

/// Rows a ply's pawn-pair changes and a rebuild's active pawn pairs add at most.
#[cfg(pawn_pairs)]
const PAIR_CHANGES: usize = pawn_pairs::MAX_CHANGES;
#[cfg(pawn_pairs)]
const PAIR_ACTIVE: usize = pawn_pairs::MAX_ACTIVE;
#[cfg(not(pawn_pairs))]
const PAIR_CHANGES: usize = 0;
#[cfg(not(pawn_pairs))]
const PAIR_ACTIVE: usize = 0;

/// The threat bookkeeping of one ply.
#[derive(Clone, Copy)]
pub(super) struct Ply {
    deltas: Deltas,
    #[cfg(pawn_pairs)]
    pawns: Skeletons,
    /// Both kings' squares after the move.
    ksq: [u8; 2],
    /// A king move changed this side's bucket but not its mirror.
    rebucket: [bool; 2],
    /// For such a move, the board before and after it.
    boards: [[u8; 64]; 2],
}

impl Ply {
    pub(super) const fn new() -> Ply {
        Ply {
            deltas: Deltas::new(),
            #[cfg(pawn_pairs)]
            pawns: Skeletons::new(),
            ksq: [0; 2],
            rebucket: [false; 2],
            boards: [[NO_PIECE; 64]; 2],
        }
    }

    pub(super) fn reset(&mut self, pos: &Position) {
        self.deltas.n = 0;
        #[cfg(pawn_pairs)]
        {
            self.pawns = Skeletons::new();
        }
        self.ksq = [pos.king_sq(WHITE) as u8, pos.king_sq(BLACK) as u8];
        self.rebucket = [false; 2];
    }
}

/// The threat rows: from the file (`rows`, one row of THREAT_HIDDEN bytes per
/// feature), or, for a file without them in a build with `--features
/// threats`, made up for speed tests: a fixed pseudo-random sequence of small
/// values (-6..=6), so that the arithmetic and the memory traffic of a real
/// network are what is measured while the evaluations mean nothing beyond the
/// piece part. With `MORUMORI_THREAT_ROWS=zero` they are zeros instead (still
/// written, so every page is real): every evaluation, and so the bench node
/// count, is then exactly that of the plain network, a check of the
/// bookkeeping and a speed comparison on the same search tree.
///
/// A file is accepted only if no accumulator can leave 16 bits: per hidden
/// number its bias, its 32 largest piece weights and its 256 largest threat
/// and pawn-pair weights (a view has at most 240 threats and pawn pairs
/// together, `pawn_pairs::MAX_ACTIVE`; none past THREAT_HIDDEN) must
/// fit, and no input weight may
/// be -128 (the trainer never writes it). Then, on AVX2, every row
/// of input weights (piece, threat and pawn pair) is put in the order
/// `sparse::stored` gives, its bytes changed by `sparse::OFFSET`.
///
/// Pawn-pair rows (`pairs`) are made up the same way when the file has none
/// in a build with `--features pawn-pairs` (`MORUMORI_PAIR_ROWS=zero` for
/// zeros), whether or not the threat rows are.
pub(super) fn fill_rows(net: &mut Network, rows: Option<&[u8]>, #[cfg(pawn_pairs)] pairs: Option<&[u8]>) -> Result<(), String> {
    #[cfg(feature = "threats")]
    let made_up;
    let rows = match rows {
        Some(rows) => rows,
        #[cfg(not(feature = "threats"))]
        None => return Err("this engine is built for a network with threat inputs; the file has none".into()),
        #[cfg(feature = "threats")]
        None => {
            made_up = random_rows(threats::FEATURES, "MORUMORI_THREAT_ROWS", 0x9E37_79B9_7F4A_7C15);
            &made_up[..]
        }
    };
    #[cfg(not(target_feature = "avx2"))]
    for (row, chunk) in net.threat_weights.iter_mut().zip(rows.chunks_exact(THREAT_HIDDEN)) {
        row.iter_mut().zip(chunk).for_each(|(d, &b)| *d = b as i8);
    }
    #[cfg(target_feature = "avx2")]
    threats::every(|d| {
        let (f, _) = threats::index(WHITE, 0, d);
        let row = &mut net.threat_weights[threats::row(WHITE, 0, d).0];
        row.iter_mut().zip(&rows[f * THREAT_HIDDEN..]).for_each(|(d, &b)| *d = b as i8);
    });
    #[cfg(pawn_pairs)]
    {
        #[cfg(feature = "pawn-pairs")]
        let made_up;
        let pairs = match pairs {
            Some(pairs) => pairs,
            #[cfg(not(feature = "pawn-pairs"))]
            None => return Err("this engine is built for a network with pawn-pair inputs; the file has none".into()),
            #[cfg(feature = "pawn-pairs")]
            None => {
                made_up = random_rows(pawn_pairs::FEATURES, "MORUMORI_PAIR_ROWS", 0x2545_F491_4F6C_DD1D);
                &made_up[..]
            }
        };
        for (row, chunk) in net.pair_weights.iter_mut().zip(pairs.chunks_exact(THREAT_HIDDEN)) {
            row.iter_mut().zip(chunk).for_each(|(d, &b)| *d = b as i8);
        }
    }
    #[cfg(pawn_pairs)]
    let all_rows = || net.threat_weights.iter().chain(net.pair_weights.iter());
    #[cfg(not(pawn_pairs))]
    let all_rows = || net.threat_weights.iter();
    // The trainer writes no weight below -127, and the AVX2 row pairs negate
    // rows (`sparse::avx2::rows_into`).
    if net.ft_weights.iter().flatten().chain(all_rows().flatten()).any(|&w| w == i8::MIN) {
        return Err("network input weight -128 (the trainer writes -127..=127)".into());
    }
    let pieces = top_sums(&net.ft_weights, 32);
    let threats = top_sums(all_rows(), 256);
    for i in 0..HIDDEN {
        let threats = threats.get(i).copied().unwrap_or(0);
        if net.ft_bias[i].unsigned_abs() as u64 + pieces[i] + threats > i16::MAX as u64 {
            return Err(format!("network threat rows could overflow accumulator value {i}"));
        }
    }
    if sparse::stored(8) != 8 {
        // Within each 32 bytes, so a row of THREAT_HIDDEN keeps its own bytes.
        for row in net.ft_weights.iter_mut() {
            let natural = *row;
            for i in 0..HIDDEN {
                row[sparse::stored(i)] = natural[i] ^ sparse::OFFSET;
            }
        }
        #[cfg(pawn_pairs)]
        let rows = net.threat_weights.iter_mut().chain(net.pair_weights.iter_mut());
        #[cfg(not(pawn_pairs))]
        let rows = net.threat_weights.iter_mut();
        for row in rows {
            let natural = *row;
            for i in 0..THREAT_HIDDEN {
                row[sparse::stored(i)] = natural[i] ^ sparse::OFFSET;
            }
        }
    }
    Ok(())
}

/// `n` made-up rows for speed tests: a fixed pseudo-random sequence from
/// `seed` of small values (-6..=6), or zeros when the environment variable
/// `zero` names says so.
#[cfg(feature = "threats")]
fn random_rows(n: usize, zero: &str, mut s: u64) -> Vec<u8> {
    let keep: u64 = if std::env::var(zero).is_ok_and(|v| v == "zero") { 0 } else { !0 };
    let mut bytes = vec![0u8; n * THREAT_HIDDEN];
    for chunk in bytes.chunks_exact_mut(8) {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let mut x = s & keep;
        for w in chunk {
            // 0..=255 -> -6..=6, nearly uniform; zero stays zero.
            *w = if keep == 0 { 0 } else { ((x & 0xFF) % 13) as i8 - 6 } as u8;
            x >>= 8;
        }
    }
    bytes
}

/// Per column of `rows`, the sum of its `k` largest magnitudes.
fn top_sums<'a, const W: usize>(rows: impl IntoIterator<Item = &'a [i8; W]>, k: u64) -> Vec<u64> {
    let mut count = vec![[0u32; 129]; W];
    for row in rows {
        for (c, &w) in count.iter_mut().zip(row) {
            c[w.unsigned_abs() as usize] += 1;
        }
    }
    count
        .iter()
        .map(|c| {
            let (mut left, mut sum) = (k, 0);
            for v in (0..129).rev() {
                let take = left.min(c[v] as u64);
                sum += take * v as u64;
                left -= take;
            }
            sum
        })
        .collect()
}

/// Counters for `bench` (`--features threat-stats`).
#[cfg(feature = "threat-stats")]
pub(super) mod stats {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    pub static PUSHES: AtomicU64 = AtomicU64::new(0);
    pub static DELTAS: AtomicU64 = AtomicU64::new(0);
    #[cfg(pawn_pairs)]
    pub static PAIRS: AtomicU64 = AtomicU64::new(0);
    /// Views that needed work at an evaluation (not already computed).
    pub static VIEWS: AtomicU64 = AtomicU64::new(0);
    /// Views already computed when evaluated, or just rebuilt at that ply.
    pub static READY: AtomicU64 = AtomicU64::new(0);
    pub static PLIES: AtomicU64 = AtomicU64::new(0);
    pub static THREAT_ROWS: AtomicU64 = AtomicU64::new(0);
    pub static PIECE_ROWS: AtomicU64 = AtomicU64::new(0);
    pub static REFRESHES: AtomicU64 = AtomicU64::new(0);
    pub static REFRESH_ROWS: AtomicU64 = AtomicU64::new(0);
    pub static REBUCKETS: AtomicU64 = AtomicU64::new(0);
    #[inline(always)]
    pub fn add(c: &AtomicU64, n: u64) {
        c.fetch_add(n, Relaxed);
    }
}

#[cfg(feature = "threat-stats")]
pub fn print_stats() {
    use std::sync::atomic::Ordering::Relaxed;
    use stats::*;
    let g = |c: &std::sync::atomic::AtomicU64| c.load(Relaxed) as f64;
    let views = g(&VIEWS) + g(&READY);
    println!(
        "threat stats: {} pushes, {:.2} threat deltas per push; {} views evaluated ({} already computed or rebuilt there), \
         {:.2} plies per updated view, {:.2} threat rows and {:.2} piece rows per updated view; \
         {} refreshes ({:.2}% of evaluated views, {:.1} threat rows each), {} bucket changes kept",
        g(&PUSHES),
        g(&DELTAS) / g(&PUSHES),
        views,
        g(&READY),
        g(&PLIES) / g(&VIEWS),
        g(&THREAT_ROWS) / g(&VIEWS),
        g(&PIECE_ROWS) / g(&VIEWS),
        g(&REFRESHES),
        100.0 * g(&REFRESHES) / views,
        g(&REFRESH_ROWS) / g(&REFRESHES).max(1.0),
        g(&REBUCKETS),
    );
    #[cfg(pawn_pairs)]
    println!("pawn pairs: {:.2} changes per push (in the threat rows above)", g(&PAIRS) / g(&PUSHES));
}

macro_rules! count {
    ($c:ident, $n:expr) => {
        #[cfg(feature = "threat-stats")]
        stats::add(&stats::$c, $n as u64);
    };
}

/// The squares on which two boards differ.
#[inline(always)]
fn changed(a: &[u8; 64], b: &[u8; 64]) -> u64 {
    #[cfg(target_feature = "avx2")]
    unsafe {
        use core::arch::x86_64::*;
        let same = |i: usize| {
            let (x, y) = (_mm256_loadu_si256(a.as_ptr().add(i).cast()), _mm256_loadu_si256(b.as_ptr().add(i).cast()));
            _mm256_movemask_epi8(_mm256_cmpeq_epi8(x, y)) as u32 as u64
        };
        !(same(0) | same(32) << 32)
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        use core::arch::aarch64::*;
        let bits = vreinterpretq_u8_u64(vdupq_n_u64(0x8040_2010_0804_0201));
        let (a, b) = (vld1q_u8_x4(a.as_ptr()), vld1q_u8_x4(b.as_ptr()));
        // Bit i of each byte that differs, then neighbours added three times.
        let differ = |x, y| vbicq_u8(bits, vceqq_u8(x, y));
        let low = vpaddq_u8(differ(a.0, b.0), differ(a.1, b.1));
        let high = vpaddq_u8(differ(a.2, b.2), differ(a.3, b.3));
        let set = vpaddq_u8(low, high);
        vgetq_lane_u64::<0>(vreinterpretq_u64_u8(vpaddq_u8(set, set)))
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    a.iter().zip(b).enumerate().fold(0, |set, (sq, (x, y))| set | ((x != y) as u64) << sq)
}

/// The most pieces two boards differ by, in one direction.
const PIECES: usize = 32;

/// A list of rows, filled up to a length kept beside it.
type Rows = [MaybeUninit<*const i8>];

/// The piece rows by which the view `v` of `persp` differs between the boards
/// `was` and `now`: those of `now` to `add` from `na` on, those of `was` to
/// `sub` from `ns` on, each with room for `PIECES` and one more. Returns the
/// new lengths.
#[inline(always)]
fn differences(
    net: &Network,
    persp: usize,
    v: View,
    (was, now): (&[u8; 64], &[u8; 64]),
    (add, mut na): (&mut Rows, usize),
    (sub, mut ns): (&mut Rows, usize),
) -> (usize, usize) {
    let w = |piece: u8, sq: usize| net.ft_weights.as_ptr().wrapping_add(feature(persp, v, piece as usize, sq)).cast::<i8>();
    let mut diff = changed(was, now);
    while diff != 0 {
        let sq = pop_lsb(&mut diff);
        // Both rows without asking which there is: an empty square's is
        // overwritten by the next.
        let (was, now) = (was[sq], now[sq]);
        sub[ns].write(w(was, sq));
        ns += (was != NO_PIECE) as usize;
        add[na].write(w(now, sq));
        na += (now != NO_PIECE) as usize;
    }
    (na, ns)
}

/// Bring the cached piece-only accumulator `c` of the view `v` of `persp` in
/// line with `board`.
#[inline(always)]
fn sync(net: &Network, c: &mut Cached, board: &[u8; 64], persp: usize, v: View) {
    let mut add = [MaybeUninit::uninit(); PIECES + 1];
    let mut sub = [MaybeUninit::uninit(); PIECES + 1];
    let (na, ns) = differences(net, persp, v, (&c.board, board), (&mut add, 0), (&mut sub, 0));
    if na + ns == 0 {
        return;
    }
    c.board = *board;
    let (add, sub) = unsafe { (add[..na].assume_init_ref(), sub[..ns].assume_init_ref()) };
    sparse::add_rows::<0, HIDDEN>(&mut c.vals, add, sub);
}

/// Rebuild one view of `pos`: the cached piece part plus every threat.
pub(super) fn refresh(net: &Network, cache: &mut [Cached], out: &mut [i16; HIDDEN], pos: &Position, persp: usize) {
    let v = view(persp, pos.king_sq(persp));
    let c = &mut cache[v.slot(persp)];
    sync(net, c, &pos.board, persp, v);
    let mut active = [0u32; MAX_ACTIVE];
    let n = threats::active(pos, persp, v.flip, &mut active);
    let mut add = [MaybeUninit::<*const i8>::uninit(); MAX_ACTIVE + PAIR_ACTIVE];
    for i in 0..n {
        add[i].write(threat_row(net, active[i] as usize));
    }
    #[cfg(pawn_pairs)]
    let n = {
        let mut pairs = [0u32; PAIR_ACTIVE];
        let m = pawn_pairs::active(pos, persp, v.flip, &mut pairs);
        for i in 0..m {
            add[n + i].write(pair_row(net, pairs[i] as usize));
        }
        n + m
    };
    count!(REFRESH_ROWS, n);
    let add = unsafe { add[..n].assume_init_ref() };
    sparse::apply_rows(out, &c.vals, add, &[], (n, 0));
}

/// The view `v` of `persp` after a king move that changed its bucket from
/// that of `was` but not its mirror, from `src` before it: `boards` are those
/// before and after, `add` and `sub` the rows of the move's threat and pair
/// changes, with room for `PIECES` and one more.
///
/// Those reach only the first THREAT_HIDDEN numbers: the others are the
/// cache's for the new bucket as they stand. So of the old bucket only the
/// first are needed, and its cache entry, which would have to be brought in
/// line as a whole, is left as it is: the rows it lacks go into the lists.
#[inline(never)]
fn rebucket(
    net: &Network,
    cache: &mut [Cached],
    out: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    boards: &[[u8; 64]; 2],
    persp: usize,
    (was, v): (View, View),
    (add, na): (&mut Rows, usize),
    (sub, ns): (&mut Rows, usize),
) {
    count!(REBUCKETS, 1);
    let old = &cache[was.slot(persp)];
    let (ns, na) = differences(net, persp, was, (&old.board, &boards[0]), (&mut *sub, ns), (&mut *add, na));
    let (add, sub) = unsafe { (add[..na].assume_init_ref(), sub[..ns].assume_init_ref()) };
    for i in 0..THREAT_HIDDEN {
        out[i] = src[i].wrapping_sub(old.vals[i]);
    }
    let new = &mut cache[v.slot(persp)];
    sync(net, new, &boards[1], persp, v);
    for i in 0..THREAT_HIDDEN {
        out[i] = out[i].wrapping_add(new.vals[i]);
    }
    out[THREAT_HIDDEN..].copy_from_slice(&new.vals[THREAT_HIDDEN..]);
    sparse::add_rows::<0, THREAT_HIDDEN>(out, add, sub);
}

#[inline(always)]
fn threat_row(net: &Network, f: usize) -> *const i8 {
    debug_assert!(f < threats::ROWS);
    unsafe { net.threat_weights.get_unchecked(f).as_ptr() }
}

#[cfg(pawn_pairs)]
#[inline(always)]
fn pair_row(net: &Network, f: usize) -> *const i8 {
    debug_assert!(f < pawn_pairs::FEATURES);
    unsafe { net.pair_weights.get_unchecked(f).as_ptr() }
}

impl Accumulators {
    #[inline(always)]
    pub(super) fn push_threats(&mut self, ply: usize, prev: &Position, mv: Move) {
        let e = &mut self.stack[ply];
        threats::record(prev, mv, &mut e.th.deltas);
        #[cfg(pawn_pairs)]
        {
            e.th.pawns = Skeletons::of(prev, mv);
        }
        count!(PUSHES, 1);
        count!(DELTAS, e.th.deltas.n);
        #[cfg(all(pawn_pairs, feature = "threat-stats"))]
        e.th.pawns.changes(|_| {
            count!(PAIRS, 1);
        });
        let us = prev.stm;
        let from = mv.from();
        e.th.ksq = [prev.king_sq(WHITE) as u8, prev.king_sq(BLACK) as u8];
        e.th.rebucket = [false; 2];
        if type_of(prev.board[from] as usize) == KING {
            let to = mv.to();
            e.th.ksq[us] = to as u8;
            let (a, b) = (view(us, from), view(us, to));
            // Only a mirror change makes the threat part unusable.
            e.refresh[us] = a.flip != b.flip;
            if a != b && a.flip == b.flip {
                e.th.rebucket[us] = true;
                let mut after = prev.board;
                for &(_, sq) in &e.sub[..e.n_sub as usize] {
                    after[sq as usize] = NO_PIECE;
                }
                for &(piece, sq) in &e.add[..e.n_add as usize] {
                    after[sq as usize] = piece;
                }
                e.th.boards = [prev.board, after];
            }
        }
    }

    #[inline(always)]
    pub(super) fn push_null_threats(&mut self, ply: usize) {
        let ksq = self.stack[ply - 1].th.ksq;
        let e = &mut self.stack[ply];
        e.th.deltas.n = 0;
        #[cfg(pawn_pairs)]
        {
            e.th.pawns = Skeletons::new();
        }
        e.th.ksq = ksq;
        e.th.rebucket = [false; 2];
    }

    /// Compute ply `ply` of the views `persps` from ply `ply - 1`; with
    /// `fuse` (the products and the side to move), also the pairwise products
    /// of the result. Both views together turn the move's changes into rows
    /// in one pass.
    #[inline(always)]
    fn step<const N: usize>(&mut self, net: &Network, ply: usize, persps: [usize; N], mut fuse: Option<(&mut sparse::Input, usize)>) {
        let Accumulators { stack, cache, .. } = self;
        let (before, after) = stack.split_at_mut(ply);
        let (before, e) = (&before[ply - 1], &mut after[0]);
        let views = persps.map(|p| view(p, e.th.ksq[p] as usize));
        // Lists of rows to add and to take away, and their lengths, which
        // stay in registers.
        const { assert!(N <= 2) };
        let mut adds = [[const { MaybeUninit::<*const i8>::uninit() }; MAX_DELTAS + PAIR_CHANGES + PIECES + 1]; N];
        let mut subs = [[const { MaybeUninit::<*const i8>::uninit() }; MAX_DELTAS + PAIR_CHANGES + PIECES + 1]; N];
        let (mut na, mut ns) = ([0usize; N], [0usize; N]);
        #[cfg(target_feature = "avx2")]
        for k in 0..N {
            // Room as `rows` asks for: a move has at most MAX_DELTAS changes.
            (na[k], ns[k]) = unsafe {
                threats::rows::<THREAT_HIDDEN>(
                    &e.th.deltas,
                    persps[k],
                    views[k].flip,
                    net.threat_weights.as_ptr().cast(),
                    adds[k].as_mut_ptr().cast(),
                    subs[k].as_mut_ptr().cast(),
                )
            };
        }
        #[cfg(not(target_feature = "avx2"))]
        for &d in e.th.deltas.as_slice() {
            let plus = d.add() as usize;
            for k in 0..N {
                // Without branches: whether a change is an addition is random.
                let (f, keep) = threats::row(persps[k], views[k].flip, d);
                let r = threat_row(net, f);
                // Both lists hold every change of the move (`MAX_DELTAS`).
                unsafe {
                    adds.get_unchecked_mut(k).get_unchecked_mut(na[k]).write(r);
                    subs.get_unchecked_mut(k).get_unchecked_mut(ns[k]).write(r);
                }
                na[k] += plus & keep as usize;
                ns[k] += (plus ^ 1) & keep as usize;
            }
        }
        // Pawn-pair rows join the threat rows: same width, same kernels.
        #[cfg(pawn_pairs)]
        e.th.pawns.changes(|c| {
            let plus = c.add() as usize;
            for k in 0..N {
                let r = pair_row(net, pawn_pairs::index(persps[k], views[k].flip, c));
                #[cfg(not(avx512))]
                sparse::prefetch_row(r);
                adds[k][na[k]].write(r);
                subs[k][ns[k]].write(r);
                na[k] += plus;
                ns[k] += plus ^ 1;
            }
        });
        for k in 0..N {
            let (persp, v) = (persps[k], views[k]);
            count!(PLIES, 1);
            e.computed[persp] = true;
            let out = &mut e.vals[persp];
            if e.th.rebucket[persp] {
                let was = view(persp, before.th.ksq[persp] as usize);
                count!(THREAT_ROWS, na[k] + ns[k]);
                rebucket(net, cache, out, &before.vals[persp], &e.th.boards, persp, (was, v), (&mut adds[k], na[k]), (&mut subs[k], ns[k]));
                if let Some((l1, stm)) = &mut fuse {
                    sparse::transform(out, l1, (persp ^ *stm) * (HIDDEN / 2));
                }
                continue;
            }
            let (add, sub, mut na, mut ns) = (&mut adds[k], &mut subs[k], na[k], ns[k]);
            count!(THREAT_ROWS, na + ns);
            // The threat rows lead both lists; piece rows (if any) follow.
            let threat = (na, ns);
            let src = &before.vals[persp];
            let w = |(piece, sq): (u8, u8)| row(net, feature(persp, v, piece as usize, sq as usize)).as_ptr();
            for i in 0..e.n_add as usize {
                add[na].write(w(e.add[i]));
                na += 1;
            }
            for i in 0..e.n_sub as usize {
                sub[ns].write(w(e.sub[i]));
                ns += 1;
            }
            count!(PIECE_ROWS, e.n_add + e.n_sub);
            let (add, sub) = unsafe { (add[..na].assume_init_ref(), sub[..ns].assume_init_ref()) };
            match &mut fuse {
                // The side to move's products come first.
                Some((l1, stm)) => {
                    sparse::update_transform_rows(out, src, add, sub, threat, l1, (persp ^ *stm) * (HIDDEN / 2))
                }
                None => sparse::apply_rows(out, src, add, sub, threat),
            }
        }
    }

    /// The nearest ply at or above `ply`, the ply of `pos`, where the view is
    /// computed. If a mirror change lies on the way there, the view is rebuilt
    /// at that ply first: rebuilt at `ply`, it would have to be again for every
    /// other line through the same king move, since a search passes many plies
    /// without evaluating them (the hash table has their scores).
    #[inline(always)]
    fn computed_from(&mut self, net: &Network, pos: &Position, ply: usize, persp: usize) -> usize {
        let mut j = ply;
        loop {
            let e = &self.stack[j];
            if e.computed[persp] {
                return j;
            }
            if e.refresh[persp] {
                self.rebuild(net, pos, ply, j, persp);
                return j;
            }
            j -= 1;
        }
    }

    /// Rebuild the view `persp` at the ply `at`, from `pos` at `ply` with the
    /// moves between them taken back.
    #[cold]
    #[inline(never)]
    fn rebuild(&mut self, net: &Network, pos: &Position, ply: usize, at: usize, persp: usize) {
        count!(REFRESHES, 1);
        // Only the pieces and the board are taken back, all that is read.
        let mut pos = *pos;
        for e in self.stack[at + 1..=ply].iter().rev() {
            for &(piece, sq) in &e.add[..e.n_add as usize] {
                let (piece, sq) = (piece as usize, sq as usize);
                pos.pieces[piece % 6] ^= bit(sq);
                pos.colors[piece / 6] ^= bit(sq);
                pos.board[sq] = NO_PIECE;
            }
            for &(piece, sq) in &e.sub[..e.n_sub as usize] {
                let (piece, sq) = (piece as usize, sq as usize);
                pos.pieces[piece % 6] ^= bit(sq);
                pos.colors[piece / 6] ^= bit(sq);
                pos.board[sq] = piece as u8;
            }
        }
        let e = &mut self.stack[at];
        refresh(net, &mut self.cache, &mut e.vals[persp], &pos, persp);
        e.computed[persp] = true;
    }

    /// Score of `pos`, which is the position at `ply`, for the side to move.
    pub fn evaluate(&mut self, net: &Network, pos: &Position, ply: usize) -> i32 {
        let bucket = ((pos.occ().count_ones() as usize).saturating_sub(2) / 4).min(OUTPUT_BUCKETS - 1);
        let mut l1 = sparse::Input::new();
        let from = [WHITE, BLACK].map(|persp| self.computed_from(net, pos, ply, persp));
        if from[0] == from[1] && from[0] < ply {
            count!(VIEWS, 2);
            for i in from[0] + 1..ply {
                self.step(net, i, [WHITE, BLACK], None);
            }
            self.step(net, ply, [WHITE, BLACK], Some((&mut l1, pos.stm)));
        } else {
            for persp in [WHITE, BLACK] {
                self.evaluate_view(net, pos, ply, persp, from[persp], &mut l1);
            }
        }
        let cp = sparse::output(&net.heads[bucket], &l1) * net.out_scale / (sparse::UNIT << 10);
        // Never a score the search could mistake for a forced mate.
        cp.clamp(-(MATE_IN_MAX as i64 - 1), MATE_IN_MAX as i64 - 1) as i32
    }

    /// One view's half of `evaluate`, when the two do not go together.
    #[cold]
    #[inline(never)]
    fn evaluate_view(&mut self, net: &Network, pos: &Position, ply: usize, persp: usize, from: usize, l1: &mut sparse::Input) {
        if from == ply {
            count!(READY, 1);
            sparse::transform(&self.stack[ply].vals[persp], l1, (persp ^ pos.stm) * (HIDDEN / 2));
            return;
        }
        count!(VIEWS, 1);
        for i in from + 1..ply {
            self.step(net, i, [persp], None);
        }
        self.step(net, ply, [persp], Some((l1, pos.stm)));
    }

    /// The accumulator of one view at `ply`, for tests.
    #[cfg(test)]
    pub(super) fn vals(&self, ply: usize, persp: usize) -> Option<&[i16; HIDDEN]> {
        self.stack[ply].computed[persp].then_some(&self.stack[ply].vals[persp])
    }
}


/// Counting tool: means of the slope over many nodes, by bucket and role.
pub struct Means {
    n: [f64; OUTPUT_BUCKETS],
    g: Vec<f64>,
    mask: Vec<f64>,
}

impl Means {
    pub fn new() -> Means {
        Means { n: [0.0; OUTPUT_BUCKETS], g: vec![0.0; OUTPUT_BUCKETS * 2 * HIDDEN], mask: vec![0.0; OUTPUT_BUCKETS * 2 * HIDDEN] }
    }
    pub fn add(&mut self, bucket: usize, s: &sparse::Slope) {
        self.n[bucket] += 1.0;
        for r in 0..2 {
            let at = (bucket * 2 + r) * HIDDEN;
            for i in 0..HIDDEN {
                self.g[at + i] += s.g[r][i] as f64;
                self.mask[at + i] += s.mask[r][i] as f64;
            }
        }
    }
    pub fn write(&self, path: &str) {
        let all: Vec<u8> = self.n.iter().chain(&self.g).chain(&self.mask).flat_map(|x| x.to_le_bytes()).collect();
        std::fs::write(path, all).unwrap();
        eprintln!("means of {:?} nodes", self.n);
    }
    /// The means of one or more files (separated by commas).
    pub fn read(paths: &str) -> Means {
        let mut m = Means::new();
        for path in paths.split(',') {
            let all: Vec<f64> = std::fs::read(path).unwrap().chunks_exact(8).map(|b| f64::from_le_bytes(b.try_into().unwrap())).collect();
            for (d, x) in m.n.iter_mut().chain(m.g.iter_mut()).chain(m.mask.iter_mut()).zip(all) {
                *d += x;
            }
        }
        for b in 0..OUTPUT_BUCKETS {
            for i in b * 2 * HIDDEN..(b + 1) * 2 * HIDDEN {
                m.g[i] /= m.n[b].max(1.0);
                m.mask[i] /= m.n[b].max(1.0);
            }
        }
        m
    }
}

impl Accumulators {
    pub fn slope(&self, net: &Network, ply: usize, stm: usize, bucket: usize) -> sparse::Slope {
        let v = &self.stack[ply].vals;
        assert!(self.stack[ply].computed == [true; 2]);
        sparse::slope(&net.heads[bucket], [&v[stm], &v[stm ^ 1]], net.out_scale)
    }

    /// The evaluation after the move into `ply + 1`, for the side that moves,
    /// by: the slope with all changes, with the piece rows alone; the same with
    /// mean masks (sixteen numbers a feature); with the mean slope (one number
    /// a feature); the products exact and only the layers behind them straight.
    pub fn linear(&self, net: &Network, ply: usize, bucket: usize, stm: usize, s: &sparse::Slope, m: Option<&Means>) -> [f32; 7] {
        let mut t = [-s.cp; 7];
        let (was, e) = (&self.stack[ply], &self.stack[ply + 1]);
        assert!(e.computed == [true; 2]);
        for r in 0..2 {
            let p = stm ^ r;
            let v = view(p, was.th.ksq[p] as usize);
            let mut piece = [0f32; HIDDEN];
            for (list, sign) in [(&e.add[..e.n_add as usize], 1.0), (&e.sub[..e.n_sub as usize], -1.0)] {
                for &(pc, sq) in list {
                    let w = row(net, feature(p, v, pc as usize, sq as usize));
                    for i in 0..HIDDEN {
                        piece[i] += sign * (w[sparse::stored(i)] ^ sparse::OFFSET) as f32;
                    }
                }
            }
            let h = HIDDEN / 2;
            let gu = &s.gu[r];
            for i in 0..HIDDEN {
                let full = e.vals[p][i] as f32 - was.vals[p][i] as f32;
                t[0] -= s.g[r][i] * full;
                t[1] -= s.g[r][i] * piece[i];
                if let Some(m) = m {
                    let at = (bucket * 2 + r) * HIDDEN + i;
                    let g = gu[i % h] * m.mask[at] as f32;
                    t[2] -= g * full;
                    t[3] -= g * piece[i];
                    t[4] -= m.g[at] as f32 * full;
                    t[5] -= m.g[at] as f32 * piece[i];
                }
            }
            for j in 0..h {
                let u = |v: &[i16; HIDDEN]| v[j].clamp(0, 255) as f32 * v[j + h].clamp(0, 255) as f32 / 512.0;
                t[6] -= gu[j] * (u(&e.vals[p]) - u(&was.vals[p]));
            }
        }
        t
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// A view's accumulator as plain sums: bias, the piece rows of its
    /// bucket and every threat row (into the first THREAT_HIDDEN values),
    /// with no cache or bookkeeping.
    fn scratch(net: &Network, pos: &Position, persp: usize) -> Vec<i16> {
        let v = view(persp, pos.king_sq(persp));
        let mut acc = net.ft_bias.to_vec();
        let mut occ = pos.occ();
        while occ != 0 {
            let sq = pop_lsb(&mut occ);
            let r = row(net, feature(persp, v, pos.board[sq] as usize, sq));
            acc.iter_mut().enumerate().for_each(|(i, a)| *a = a.wrapping_add((r[sparse::stored(i)] ^ sparse::OFFSET) as i16));
        }
        let mut active = [0u32; MAX_ACTIVE];
        let n = threats::active(pos, persp, v.flip, &mut active);
        for &f in &active[..n] {
            assert!((f as usize) < threats::ROWS);
            let r = &net.threat_weights[f as usize];
            acc[..THREAT_HIDDEN].iter_mut().enumerate().for_each(|(i, a)| *a = a.wrapping_add((r[sparse::stored(i)] ^ sparse::OFFSET) as i16));
        }
        #[cfg(pawn_pairs)]
        {
            let mut active = [0u32; pawn_pairs::MAX_ACTIVE];
            let n = pawn_pairs::active(pos, persp, v.flip, &mut active);
            for &f in &active[..n] {
                assert!((f as usize) < pawn_pairs::FEATURES);
                let r = &net.pair_weights[f as usize];
                acc[..THREAT_HIDDEN].iter_mut().enumerate().for_each(|(i, a)| *a = a.wrapping_add((r[sparse::stored(i)] ^ sparse::OFFSET) as i16));
            }
        }
        acc
    }

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    /// Accumulators kept move by move (lazily, over several plies, across
    /// king moves that change bucket or mirror, null moves included) equal
    /// the plain sums for both views, and the evaluation equals a fresh one.
    #[test]
    fn threat_accumulators_are_exact() {
        crate::attacks::init();
        let net = random_network(0x5EED);
        let mut rng = Rng(4242);
        let mut acc = Accumulators::new();
        let (mut checked, mut specials, mut mirrors, mut buckets) = (0, 0, 0, 0);
        // Pawn-pair changes recorded (pawn-pair builds).
        #[cfg_attr(not(pawn_pairs), allow(unused_mut))]
        let mut pairs = 0usize;
        for game in 0..1500 {
            let start = crate::threats::tests::STARTS[game % crate::threats::tests::STARTS.len()];
            let mut pos = Position::from_fen(start).unwrap();
            acc.reset(&net, &pos);
            for ply in 1..=110 {
                let legal = pos.legal_moves();
                if legal.len == 0 {
                    break;
                }
                let pick = |f: &dyn Fn(&Move) -> bool| -> Vec<Move> { legal.as_slice().iter().copied().filter(|m| f(m)).collect() };
                // Castling, en passant and promotions whenever possible, king moves often.
                let rare = pick(&|m| m.is_castle() || m.is_en_passant() || m.is_promo());
                let king = pick(&|m| pos.piece_on(m.from()) % 6 == KING);
                if ply > 1 && !pos.in_check() && rng.next() % 16 == 0 {
                    acc.push_null(ply);
                    pos.make_null();
                } else {
                    let mv = if !rare.is_empty() && rng.next() % 2 == 0 {
                        rare[rng.next() as usize % rare.len()]
                    } else if !king.is_empty() && rng.next() % 3 == 0 {
                        king[rng.next() as usize % king.len()]
                    } else {
                        legal.get(rng.next() as usize % legal.len)
                    };
                    if pos.piece_on(mv.from()) % 6 == KING {
                        let (a, b) = (view(pos.stm, mv.from()), view(pos.stm, mv.to()));
                        mirrors += (a.flip != b.flip) as usize;
                        buckets += (a != b && a.flip == b.flip) as usize;
                    }
                    specials += (mv.is_castle() || mv.is_en_passant() || mv.is_promo()) as usize;
                    acc.push(ply, &pos, mv);
                    #[cfg(pawn_pairs)]
                    {
                        acc.stack[ply].th.pawns.changes(|_| pairs += 1);
                    }
                    pos.make(mv);
                }
                // Evaluating only sometimes leaves chains of pending updates.
                if rng.next() % 3 == 0 {
                    assert_eq!(acc.evaluate(&net, &pos, ply), evaluate_fresh(&net, &pos), "{}", pos.fen());
                    for persp in [WHITE, BLACK] {
                        let got = acc.vals(ply, persp).unwrap();
                        assert!(got[..] == scratch(&net, &pos, persp)[..], "view {persp} at {}", pos.fen());
                    }
                    checked += 1;
                }
            }
        }
        eprintln!("{checked} checks, {specials} castling/en passant/promotions, {mirrors} mirror changes, {buckets} bucket changes, {pairs} pawn-pair changes");
        assert!(checked > 40_000 && specials > 1_000 && mirrors > 2_000 && buckets > 2_000, "{checked} {specials} {mirrors} {buckets}");
        assert!(cfg!(not(pawn_pairs)) || pairs > 50_000, "{pairs}");
    }

    /// The layers that answer are those for the number of men: the first for
    /// 2 to 5, the last for 30 to 32, as the trainer has them. Changing two
    /// others over changes nothing, changing these for others does.
    #[test]
    fn the_men_choose_the_output_layers() {
        crate::attacks::init();
        let mut net = random_network(0xB0C4);
        let mut board = crate::slow::Board { rights: 0, ..crate::slow::Board::of(&Position::startpos()) };
        let least = [2, 6, 10, 14, 18, 22, 26, 30];
        assert_eq!(OUTPUT_BUCKETS, least.len());
        for men in (2..=32).rev() {
            let pos = board.position();
            assert_eq!(pos.occ().count_ones(), men);
            let own = least.iter().rposition(|&n| n <= men).unwrap();
            let (above, below) = ((own + 1) % least.len(), (own + 7) % least.len());
            let value = evaluate_fresh(&net, &pos);
            net.heads.swap(above, below);
            assert_eq!(evaluate_fresh(&net, &pos), value, "{men} men");
            net.heads.swap(own, above);
            assert_ne!(evaluate_fresh(&net, &pos), value, "{men} men");
            if let Some(sq) = board.at.iter().position(|&p| p != NO_PIECE && p as usize % 6 != KING) {
                board.at[sq] = NO_PIECE;
            }
        }
    }
}
