//! Threat build (`--features threats`): the accumulator stack with threat
//! rows added into the same accumulator as the piece rows. Design in
//! `docs/threats-v2.md`.
//!
//! What changes against the plain build:
//! - `push` also keeps the move, the position before it and the kings'
//!   squares. The move's raw threat changes (`threats::record`) are worked out
//!   once, when the first view needs them.
//! - A view is brought up to date only when evaluated: each ply on the way
//!   turns its raw changes into that view's features and applies them with
//!   the ply's piece rows in one pass.
//! - Only a king move that changes its side's mirror forces a rebuild
//!   (piece part from the refresh cache, then every threat of the board),
//!   once, at the ply of the king move. That is one for every network of the
//!   file; the king buckets are each network's own, so whether a move changes
//!   the bucket is asked where one of them takes the step (`step`).
//!   A king move that changes only the bucket keeps the threat part:
//!   new = old - old piece part + new piece part + threat changes, the piece
//!   parts from the refresh cache; past THREAT_HIDDEN, where no threat
//!   reaches, simply the new piece part.
//! - Pawn pairs (`cfg(pawn_pairs)`): the pawns before and after the move are
//!   found with the threat changes, a view finds and indexes the pair changes with the threat
//!   changes, and their rows join the threat rows (same width, same lists).
//! - A rook that may still castle has a second piece row (`castling_man`), if
//!   the network has such rows at all (`Part::castles`). A move takes it away
//!   with the right (`Position::castling_lost`); no move brings one.
//! - A piece that lands and is taken at once, on a ply that nobody has evaluated,
//!   never lands: both moves are one step (`recapture`), and what came with it
//!   and went with it is not looked up.
//!
//! Ideas that Stockfish has too: both views in one pass (`step`), the refresh
//! by comparing whole boards (`changed`), and a change of bucket without a
//! rebuild (`rebucket`; Coda as well).
//! Taking a move and the capture of the piece it moved as one step is an idea
//! Stockfish introduced in 2025 and has since removed; the code here is our own.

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

macro_rules! count {
    ($c:ident, $n:expr) => {
        #[cfg(feature = "threat-stats")]
        stats::add(&stats::$c, $n as u64);
    };
}

/// The threat bookkeeping of one ply.
#[derive(Clone, Copy)]
pub(super) struct Ply {
    /// The move and the position before it, until a view first needs what they
    /// change (`Ply::find_changes`): a third of the moves made lead to
    /// positions that no evaluation needs.
    waiting: bool,
    mv: Move,
    prev: MaybeUninit<Position>,
    deltas: Deltas,
    #[cfg(pawn_pairs)]
    pawns: Skeletons,
    /// Both kings' squares after the move.
    ksq: [u8; 2],
}

/// The rows of one view to add or to take away: threats, then pieces.
type List<const ROOM: usize> = [MaybeUninit<*const i8>; ROOM];

/// The rows of threat changes, for each of the views `persps`, to the front of
/// `adds` and `subs`; returns how many went to each.
#[inline(always)]
fn threat_rows<const N: usize, const ROOM: usize>(
    net: &Part,
    deltas: &Deltas,
    persps: [usize; N],
    views: [View; N],
    adds: &mut [List<ROOM>; N],
    subs: &mut [List<ROOM>; N],
) -> ([usize; N], [usize; N]) {
    // (`rows` writes eight at a time.)
    const { assert!(ROOM >= MAX_DELTAS + 8) };
    let (mut na, mut ns) = ([0usize; N], [0usize; N]);
    #[cfg(target_feature = "avx2")]
    for k in 0..N {
        // Rows that may be asked for without being there (`ask_first`).
        adds[k][..sparse::ASKED].fill(MaybeUninit::new(net.threat_weights.as_ptr().cast()));
        // Room as `rows` asks for: there are at most MAX_DELTAS changes.
        (na[k], ns[k]) = unsafe {
            threats::rows::<THREAT_HIDDEN>(
                deltas,
                persps[k],
                views[k].flip,
                net.threat_weights.as_ptr().cast(),
                adds[k].as_mut_ptr().cast(),
                subs[k].as_mut_ptr().cast(),
            )
        };
    }
    #[cfg(not(target_feature = "avx2"))]
    for &d in deltas.as_slice() {
        let plus = d.add() as usize;
        for k in 0..N {
            // Without branches: whether a change is an addition is random.
            let (f, keep) = threats::row(persps[k], views[k].flip, d);
            let r = threat_row(net, f);
            sparse::prefetch_narrow(r);
            // Both lists hold every change (`MAX_DELTAS`).
            unsafe {
                adds.get_unchecked_mut(k).get_unchecked_mut(na[k]).write(r);
                subs.get_unchecked_mut(k).get_unchecked_mut(ns[k]).write(r);
            }
            na[k] += plus & keep as usize;
            ns[k] += (plus ^ 1) & keep as usize;
        }
    }
    (na, ns)
}

/// Ask for the first rows that `threat_rows` found to add. The threats that come are
/// seldom near, those that go mostly are. As many each time: how many there are cannot
/// be foretold.
#[inline(always)]
fn ask_first<const N: usize, const ROOM: usize>(adds: &[List<ROOM>; N]) {
    #[cfg(target_feature = "avx2")]
    for list in adds {
        for r in &list[..sparse::ASKED] {
            // SAFETY: filled by `threat_rows`.
            sparse::prefetch_lines::<{ THREAT_HIDDEN / 64 }>(unsafe { r.assume_init() });
        }
    }
    #[cfg(not(target_feature = "avx2"))]
    let _ = adds;
}

impl Ply {
    /// Work out what the move changes, if that is still to be done.
    #[inline(always)]
    fn find_changes(&mut self) {
        if std::mem::take(&mut self.waiting) {
            // SAFETY: written by `push_threats`, which alone sets `waiting`.
            let prev = unsafe { self.prev.assume_init_ref() };
            threats::record(prev, self.mv, &mut self.deltas);
            count!(DELTAS, self.deltas.n);
            #[cfg(pawn_pairs)]
            {
                self.pawns = Skeletons::of(prev, self.mv);
                #[cfg(feature = "threat-stats")]
                self.pawns.changes(|_| {
                    count!(PAIRS, 1);
                });
            }
        }
    }

    pub(super) fn reset(&mut self, pos: &Position) {
        self.waiting = false;
        self.deltas.n = 0;
        #[cfg(pawn_pairs)]
        {
            self.pawns = Skeletons::new();
        }
        self.ksq = [pos.king_sq(WHITE) as u8, pos.king_sq(BLACK) as u8];
    }
}

/// The threat rows: from the file (`rows`: where they stand, and the bytes),
/// or, for a file without them in a build with `--features threats`, made up
/// for speed tests: a fixed pseudo-random sequence of small
/// values (-6..=6), so that the arithmetic and the memory traffic of a real
/// network are what is measured while the evaluations mean nothing beyond the
/// piece part. With `MORUMORI_THREAT_ROWS=zero` they are zeros instead (still
/// written, so every page is real): every evaluation, and so the bench node
/// count, is then exactly that of the plain network, a check of the
/// bookkeeping and a speed comparison on the same search tree.
///
/// A file is accepted only if no accumulator can leave 16 bits: per hidden
/// number its bias, its 32 largest piece weights (36 with castling rows) and
/// its 256 largest threat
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
pub(super) fn fill_rows(net: &mut Part, rows: Option<(&FileRows, &[u8])>, #[cfg(pawn_pairs)] pairs: Option<&[u8]>) -> Result<(), String> {
    #[cfg(feature = "threats")]
    let (made_up, all);
    let (rows, file) = match rows {
        Some(rows) => rows,
        #[cfg(not(feature = "threats"))]
        None => return Err("this engine is built for a network with threat inputs; the file has none".into()),
        #[cfg(feature = "threats")]
        None => {
            made_up = random_rows(threats::FEATURES, "MORUMORI_THREAT_ROWS", 0x9E37_79B9_7F4A_7C15);
            all = FileRows::all(threats::FEATURES, THREAT_HIDDEN);
            (&all, &made_up[..])
        }
    };
    #[cfg(not(target_feature = "avx2"))]
    for (i, row) in net.threat_weights.iter_mut().enumerate() {
        row.iter_mut().zip(rows.row(file, i)).for_each(|(d, &b)| *d = b as i8);
    }
    #[cfg(target_feature = "avx2")]
    threats::every(|d| {
        let (f, _) = threats::index(WHITE, 0, d);
        let row = &mut net.threat_weights[threats::row(WHITE, 0, d).0];
        row.iter_mut().zip(rows.row(file, f)).for_each(|(d, &b)| *d = b as i8);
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
    // The trainer writes no weight below -127.
    if net.ft_weights.iter().flatten().chain(all_rows().flatten()).any(|&w| w == i8::MIN) {
        return Err("network input weight -128 (the trainer writes -127..=127)".into());
    }
    net.castles = castling_rows(&net.ft_weights);
    let pieces = top_sums(&net.ft_weights, if net.castles { 32 + 4 } else { 32 });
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

/// The piece code under which a rook on `sq` that may still castle stands
/// there a second time: a pawn of its colour. No pawn stands on the first or
/// the last rank, so those rows were free in every file, and zero.
#[inline(always)]
pub(super) const fn castling_man(sq: usize) -> u8 {
    make_piece(if sq < 8 { WHITE } else { BLACK }, PAWN)
}

/// Whether a file has rows for those rooks: own ones stand on the first rank of
/// a view, the opponent's on its last.
pub(super) fn castling_rows(weights: &[[i8; HIDDEN]; INPUT_BUCKETS * 768]) -> bool {
    let (own, theirs) = (0..8, 384 + 56..384 + 64);
    weights.chunks_exact(768).any(|bucket| bucket[own.clone()].iter().chain(&bucket[theirs.clone()]).flatten().any(|&w| w != 0))
}

/// The rooks of `pos` that have a second row in `net`.
#[inline(always)]
fn castling_rooks(net: &Part, pos: &Position) -> u64 {
    if net.castles { pos.castling_rooks() } else { 0 }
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
    {
        // Eight squares at a time: the top bit of each byte that differs,
        // gathered into the lowest eight by a multiplication.
        const LOW: u64 = 0x7F7F_7F7F_7F7F_7F7F;
        let eight = |b: &[u8]| u64::from_le_bytes(b.try_into().unwrap());
        a.chunks_exact(8).zip(b.chunks_exact(8)).enumerate().fold(0, |set, (rank, (x, y))| {
            let x = eight(x) ^ eight(y);
            let differ = ((x & LOW) + LOW | x) & !LOW;
            set | ((differ >> 7).wrapping_mul(0x0102_0408_1020_4080) >> 56) << (8 * rank)
        })
    }
}

/// The most rows two boards differ by, in one direction: 32 pieces, and four
/// rooks that may still castle.
const PIECES: usize = 32 + 4;

/// What piece rows are for: a board, and its rooks that have a second one.
type Men<'a> = (&'a [u8; 64], u64);

/// A list of rows, filled up to a length kept beside it.
type Rows = [MaybeUninit<*const i8>];

/// The piece rows by which the view `v` of `persp` differs between the boards
/// `was` and `now`: those of `now` to `add` from `na` on, those of `was` to
/// `sub` from `ns` on, each with room for `PIECES` and one more. Returns the
/// new lengths.
#[inline(always)]
fn differences(
    net: &Part,
    persp: usize,
    v: View,
    ((was, was_rooks), (now, now_rooks)): (Men, Men),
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
    if was_rooks != now_rooks {
        let (mut gone, mut come) = (was_rooks & !now_rooks, now_rooks & !was_rooks);
        while gone != 0 {
            let sq = pop_lsb(&mut gone);
            sub[ns].write(w(castling_man(sq), sq));
            ns += 1;
        }
        while come != 0 {
            let sq = pop_lsb(&mut come);
            add[na].write(w(castling_man(sq), sq));
            na += 1;
        }
    }
    (na, ns)
}

/// Bring the cached piece-only accumulator `c` of the view `v` of `persp` in
/// line with `men`.
#[inline(always)]
fn sync(net: &Part, c: &mut Cached, men: Men, persp: usize, v: View) {
    let mut add = [MaybeUninit::uninit(); PIECES + 1];
    let mut sub = [MaybeUninit::uninit(); PIECES + 1];
    let (na, ns) = differences(net, persp, v, ((&c.board, c.rooks), men), (&mut add, 0), (&mut sub, 0));
    if na + ns == 0 {
        return;
    }
    (c.board, c.rooks) = (*men.0, men.1);
    let (add, sub) = unsafe { (add[..na].assume_init_ref(), sub[..ns].assume_init_ref()) };
    sparse::add_rows::<0, HIDDEN>(&mut c.vals, add, sub);
}

/// Rebuild one view of `pos`: the cached piece part plus every threat.
pub(super) fn refresh(net: &Part, cache: &mut [Cached], out: &mut [i16; HIDDEN], pos: &Position, persp: usize) {
    let v = view(&net.maps, persp, kings(pos));
    let c = &mut cache[v.slot(persp)];
    sync(net, c, (&pos.board, castling_rooks(net, pos)), persp, v);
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
    net: &Part,
    cache: &mut [Cached],
    out: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    boards: [Men; 2],
    persp: usize,
    (was, v): (View, View),
    (add, na): (&mut Rows, usize),
    (sub, ns): (&mut Rows, usize),
) {
    count!(REBUCKETS, 1);
    let old = &cache[was.slot(persp)];
    let (ns, na) = differences(net, persp, was, ((&old.board, old.rooks), boards[0]), (&mut *sub, ns), (&mut *add, na));
    let (add, sub) = unsafe { (add[..na].assume_init_ref(), sub[..ns].assume_init_ref()) };
    for i in 0..THREAT_HIDDEN {
        out[i] = src[i].wrapping_sub(old.vals[i]);
    }
    let new = &mut cache[v.slot(persp)];
    sync(net, new, boards[1], persp, v);
    for i in 0..THREAT_HIDDEN {
        out[i] = out[i].wrapping_add(new.vals[i]);
    }
    out[THREAT_HIDDEN..].copy_from_slice(&new.vals[THREAT_HIDDEN..]);
    sparse::add_rows::<0, THREAT_HIDDEN>(out, add, sub);
}

#[inline(always)]
fn threat_row(net: &Part, f: usize) -> *const i8 {
    debug_assert!(f < threats::ROWS);
    unsafe { net.threat_weights.get_unchecked(f).as_ptr() }
}

#[cfg(pawn_pairs)]
#[inline(always)]
fn pair_row(net: &Part, f: usize) -> *const i8 {
    debug_assert!(f < pawn_pairs::FEATURES);
    unsafe { net.pair_weights.get_unchecked(f).as_ptr() }
}

/// The ply whose views are also those of `ply`: a pass changes nothing, so
/// none are ever computed for it.
#[inline(always)]
fn last_move(stack: &[Entry], mut ply: usize) -> usize {
    while stack[ply].passed {
        ply -= 1;
    }
    ply
}

impl Accumulators {
    #[inline(always)]
    pub(super) fn push_threats(&mut self, ply: usize, prev: &Position, mv: Move) {
        let e = &mut self.memory.stack[ply];
        e.passed = false;
        e.th.waiting = true;
        e.th.mv = mv;
        e.th.prev.write(*prev);
        count!(PUSHES, 1);
        let us = prev.stm;
        let from = mv.from();
        e.th.ksq = [prev.king_sq(WHITE) as u8, prev.king_sq(BLACK) as u8];
        if type_of(prev.board[from] as usize) == KING {
            let to = mv.to();
            e.th.ksq[us] = to as u8;
            // Only a mirror change, the king from files a-d to e-h or back,
            // makes the threat part unusable.
            e.refresh[us] = (from ^ to) & 4 != 0;
        }
        // Another network answers after a capture across a border, and where
        // queens or rooks have a say after the last one goes or the first one
        // comes.
        if PARTS > 1 && (e.n_sub > e.n_add || QUEENS_ASK && mv.is_promo()) {
            let left = |kind: usize| {
                let changed = e.sub[..e.n_sub as usize].iter().chain(&e.add[..e.n_add as usize]);
                changed.filter(|(piece, _)| type_of(*piece as usize) == kind).fold(prev.pieces[kind], |of, &(_, sq)| of ^ bit(sq as usize)) != 0
            };
            let men = prev.occ().count_ones() - (e.n_sub - e.n_add) as u32;
            e.hand = Network::part_of(prev) != Network::part(men, QUEENS_ASK && left(QUEEN), ROOKS_ASK && left(ROOK));
        }
    }

    /// Compute ply `ply`, no pass, of the views `persps` from the move before; with
    /// `fuse` (the products and the side to move), also the pairwise products
    /// of the result. Both views together turn the move's changes into rows
    /// in one pass.
    #[inline(always)]
    fn step<const N: usize>(&mut self, net: &Part, ply: usize, persps: [usize; N], mut fuse: Option<(&mut sparse::Input, usize)>) {
        let Accumulators { memory, part, .. } = self;
        let Memory { stack, cache } = &mut **memory;
        let cache = &mut cache[*part * 4 * INPUT_BUCKETS..];
        let (before, after) = stack.split_at_mut(ply);
        let (before, e) = (&before[last_move(before, ply - 1)], &mut after[0]);
        let views = persps.map(|p| view(&net.maps, p, e.th.ksq));
        if sparse::AHEAD > 0 {
            for k in 0..N {
                let ask = |(piece, sq): (u8, u8)| {
                    let r = row(net, feature(persps[k], views[k], piece as usize, sq as usize));
                    sparse::prefetch_lines::<{ sparse::AHEAD }>(r.as_ptr());
                };
                // (Not a castling rook's.)
                ask(e.add[0]);
                ask(e.sub[0]);
                if e.n_sub == 2 {
                    ask(e.sub[1]);
                }
            }
        }
        e.th.find_changes();
        // Lists of rows to add and to take away, and their lengths, which
        // stay in registers.
        const { assert!(N <= 2) };
        let mut adds = [[const { MaybeUninit::<*const i8>::uninit() }; MAX_DELTAS + PAIR_CHANGES + PIECES + 1]; N];
        let mut subs = [[const { MaybeUninit::<*const i8>::uninit() }; MAX_DELTAS + PAIR_CHANGES + PIECES + 1]; N];
        #[cfg_attr(not(pawn_pairs), allow(unused_mut))]
        let (mut na, mut ns) = threat_rows(net, &e.th.deltas, persps, views, &mut adds, &mut subs);
        // Pawn-pair rows join the threat rows: same width, same kernels.
        #[cfg(pawn_pairs)]
        e.th.pawns.changes(|c| {
            let plus = c.add() as usize;
            for k in 0..N {
                let r = pair_row(net, pawn_pairs::index(persps[k], views[k].flip, c));
                sparse::prefetch_narrow(r);
                adds[k][na[k]].write(r);
                subs[k][ns[k]].write(r);
                na[k] += plus;
                ns[k] += plus ^ 1;
            }
        });
        ask_first(&adds);
        // The rooks that may no longer castle.
        let lost = if net.castles && e.n_sub > 0 {
            // SAFETY: not a null move, so `push_threats` wrote it.
            unsafe { e.th.prev.assume_init_ref() }.castling_lost(e.th.mv)
        } else {
            0
        };
        for k in 0..N {
            let (persp, v) = (persps[k], views[k]);
            count!(PLIES, 1);
            let own = 2 * *part + persp;
            e.computed[own] = true;
            let out = &mut e.vals[own];
            let was = view(&net.maps, persp, before.th.ksq);
            if was != v {
                count!(THREAT_ROWS, na[k] + ns[k]);
                // SAFETY: a king moved, so `push_threats` wrote it.
                let prev = unsafe { e.th.prev.assume_init_ref() };
                let rooks = castling_rooks(net, prev);
                let mut now = prev.board;
                for &(_, sq) in &e.sub[..e.n_sub as usize] {
                    now[sq as usize] = NO_PIECE;
                }
                for &(piece, sq) in &e.add[..e.n_add as usize] {
                    now[sq as usize] = piece;
                }
                rebucket(net, cache, out, &before.vals[own], [(&prev.board, rooks), (&now, rooks & !lost)], persp, (was, v), (&mut adds[k], na[k]), (&mut subs[k], ns[k]));
                if let Some((l1, stm)) = &mut fuse {
                    sparse::transform(out, l1, (persp ^ *stm) * (HIDDEN / 2));
                }
                continue;
            }
            let (add, sub, mut na, mut ns) = (&mut adds[k], &mut subs[k], na[k], ns[k]);
            count!(THREAT_ROWS, na + ns);
            // The threat rows lead both lists; piece rows (if any) follow.
            let threat = (na, ns);
            let src = &before.vals[own];
            let w = |(piece, sq): (u8, u8)| row(net, feature(persp, v, piece as usize, sq as usize)).as_ptr();
            for i in 0..e.n_add as usize {
                add[na].write(w(e.add[i]));
                na += 1;
            }
            for i in 0..e.n_sub as usize {
                sub[ns].write(w(e.sub[i]));
                ns += 1;
            }
            let mut lost = lost;
            while lost != 0 {
                let sq = pop_lsb(&mut lost);
                sub[ns].write(w((castling_man(sq), sq as u8)));
                ns += 1;
            }
            count!(PIECE_ROWS, na - threat.0 + ns - threat.1);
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

    /// Whether the move that led to `ply` took the piece that the move before
    /// had just put down, and `recapture` can take both together.
    #[inline(always)]
    fn takes_back(&self, net: &Part, ply: usize) -> bool {
        let [first, e] = &self.memory.stack[ply - 1..=ply] else { unreachable!() };
        let (one, two) = (first.th.mv, e.th.mv);
        // (A king may recapture if both views stay.)
        let stays = |p: usize| view(&net.maps, p, first.th.ksq) == view(&net.maps, p, e.th.ksq);
        !first.passed
            && !e.passed
            && two.flag() == CAPTURE
            && one.to() == two.to()
            && matches!(one.flag(), QUIET | DOUBLE_PUSH | CAPTURE)
            && stays(WHITE)
            && stays(BLACK)
    }

    /// Both views of `ply` from those two moves before it (`takes_back`), as
    /// `step` with the move before. The ply between stays as it was.
    /// (Like idea: Stockfish.)
    #[inline(never)]
    fn recapture(&mut self, net: &Part, ply: usize, mut fuse: Option<(&mut sparse::Input, usize)>) {
        let Accumulators { memory, part, .. } = self;
        let (before, after) = memory.stack.split_at_mut(ply - 1);
        let before = &before[last_move(before, ply - 2)];
        let [first, e] = &mut after[..2] else { unreachable!() };
        let views = [WHITE, BLACK].map(|p| view(&net.maps, p, e.th.ksq));
        // SAFETY: neither is a null move, so `push_threats` wrote both.
        let (prev, then) = unsafe { (first.th.prev.assume_init_ref(), e.th.prev.assume_init_ref()) };
        // The piece that lands and goes again is in no row but the first.
        let mut gone = [first.sub[0], e.sub[0], first.sub[1]];
        let gone = &mut gone[..1 + first.n_sub as usize];
        if sparse::AHEAD > 0 {
            for persp in [WHITE, BLACK] {
                for &(piece, sq) in gone.iter().chain(&e.add[..1]) {
                    let r = row(net, feature(persp, views[persp], piece as usize, sq as usize));
                    sparse::prefetch_lines::<{ sparse::AHEAD }>(r.as_ptr());
                }
            }
        }
        // (The move's own changes are still to be found when they are asked for.)
        e.th.waiting = true;
        threats::record_recapture(prev, first.th.mv, e.th.mv.from(), &mut e.th.deltas);
        let mut adds = [[const { MaybeUninit::<*const i8>::uninit() }; MAX_DELTAS + PAIR_CHANGES + 8]; 2];
        let mut subs = [[const { MaybeUninit::<*const i8>::uninit() }; MAX_DELTAS + PAIR_CHANGES + 8]; 2];
        #[cfg_attr(not(pawn_pairs), allow(unused_mut))]
        let (mut na, mut ns) = threat_rows(net, &e.th.deltas, [WHITE, BLACK], views, &mut adds, &mut subs);
        #[cfg(pawn_pairs)]
        Skeletons::over(prev, then, e.th.mv).changes(|c| {
            let plus = c.add() as usize;
            for k in [WHITE, BLACK] {
                let r = pair_row(net, pawn_pairs::index(k, views[k].flip, c));
                sparse::prefetch_narrow(r);
                adds[k][na[k]].write(r);
                subs[k][ns[k]].write(r);
                na[k] += plus;
                ns[k] += plus ^ 1;
            }
        });
        ask_first(&adds);
        let lost = if net.castles { prev.castling_lost(first.th.mv) | then.castling_lost(e.th.mv) } else { 0 };
        for persp in [WHITE, BLACK] {
            count!(PLIES, 1);
            let own = 2 * *part + persp;
            e.computed[own] = true;
            let (add, sub, mut ns) = (&mut adds[persp], &mut subs[persp], ns[persp]);
            let threat = (na[persp], ns);
            count!(THREAT_ROWS, threat.0 + threat.1);
            let w = |piece: u8, sq: usize| row(net, feature(persp, views[persp], piece as usize, sq)).as_ptr();
            add[threat.0].write(w(e.add[0].0, e.add[0].1 as usize));
            for &(piece, sq) in gone.iter() {
                sub[ns].write(w(piece, sq as usize));
                ns += 1;
            }
            let mut lost = lost;
            while lost != 0 {
                let sq = pop_lsb(&mut lost);
                sub[ns].write(w(castling_man(sq), sq));
                ns += 1;
            }
            count!(PIECE_ROWS, 1 + ns - threat.1);
            let (add, sub) = unsafe { (add[..threat.0 + 1].assume_init_ref(), sub[..ns].assume_init_ref()) };
            let (out, src) = (&mut e.vals[own], &before.vals[own]);
            match &mut fuse {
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
    ///
    /// Above a border another network answers, but this one may have been asked
    /// about a sister of the move that crossed it. So its accumulators are
    /// looked for `SEEK` plies further up, and if there are none, rebuilt
    /// `BUILD` plies above the border, where the sisters find them.
    #[inline(always)]
    fn computed_from(&mut self, net: &Part, pos: &Position, ply: usize, persp: usize) -> usize {
        const SEEK: usize = 12;
        const BUILD: usize = 8;
        let own = 2 * self.part + persp;
        let (mut j, mut least, mut build) = (ply, 0, 0);
        loop {
            let e = &self.memory.stack[j];
            if e.computed[own] {
                return j;
            }
            if PARTS > 1 && e.hand && least == 0 {
                (least, build) = (j.saturating_sub(SEEK), j.saturating_sub(BUILD));
            }
            if e.refresh[persp] || (PARTS > 1 && j == least) {
                let at = last_move(&self.memory.stack, j.max(build));
                self.rebuild(net, pos, ply, at, persp);
                return at;
            }
            j -= 1;
        }
    }

    /// Rebuild the view `persp` at the ply `at`, from `pos` at `ply` with the
    /// moves between them taken back.
    #[cold]
    #[inline(never)]
    fn rebuild(&mut self, net: &Part, pos: &Position, ply: usize, at: usize, persp: usize) {
        count!(REFRESHES, 1);
        // Only the pieces, the board and the castling rights are taken back,
        // all that is read.
        let mut pos = *pos;
        for e in self.memory.stack[at + 1..=ply].iter().rev() {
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
            if e.n_sub > 0 {
                // SAFETY: not a null move, so `push_threats` wrote it.
                let prev = unsafe { e.th.prev.assume_init_ref() };
                (pos.castling, pos.apart) = (prev.castling, prev.apart);
            }
        }
        let memory = &mut *self.memory;
        let e = &mut memory.stack[at];
        refresh(net, &mut memory.cache[self.part * 4 * INPUT_BUCKETS..], &mut e.vals[2 * self.part + persp], &pos, persp);
        e.computed[2 * self.part + persp] = true;
    }

    /// Score of `pos`, which is the position at `ply`, for the side to move.
    pub fn evaluate(&mut self, net: &Network, pos: &Position, ply: usize) -> i32 {
        let ply = last_move(&self.memory.stack, ply);
        self.part = Network::part_of(pos);
        let net = &net.parts[self.part];
        let bucket = net.maps.head(pos);
        let mut l1 = sparse::Input::new();
        // Four times in five the ply above has both views, and nothing else is
        // to be looked at.
        let both = 2 * self.part..2 * self.part + 2;
        let from = match &self.memory.stack[ply.saturating_sub(1)..=ply] {
            [before, e] if before.computed[both.clone()] == [true; 2] && e.computed[both] == [false; 2] && e.refresh == [false; 2] => [ply - 1; 2],
            _ => [WHITE, BLACK].map(|persp| self.computed_from(net, pos, ply, persp)),
        };
        if from[0] == from[1] && from[0] < ply {
            count!(VIEWS, 2);
            let mut i = from[0] + 1;
            while i < ply {
                if self.takes_back(net, i + 1) {
                    self.recapture(net, i + 1, (i + 1 == ply).then_some((&mut l1, pos.stm)));
                    i += 1;
                } else if !self.memory.stack[i].passed {
                    self.step(net, i, [WHITE, BLACK], None);
                }
                i += 1;
            }
            if i == ply {
                self.step(net, ply, [WHITE, BLACK], Some((&mut l1, pos.stm)));
            }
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
    fn evaluate_view(&mut self, net: &Part, pos: &Position, ply: usize, persp: usize, from: usize, l1: &mut sparse::Input) {
        if from == ply {
            count!(READY, 1);
            sparse::transform(&self.memory.stack[ply].vals[2 * self.part + persp], l1, (persp ^ pos.stm) * (HIDDEN / 2));
            return;
        }
        count!(VIEWS, 1);
        for i in from + 1..ply {
            if !self.memory.stack[i].passed {
                self.step(net, i, [persp], None);
            }
        }
        self.step(net, ply, [persp], Some((l1, pos.stm)));
    }

    /// The accumulator of one view at `ply`, for tests.
    #[cfg(test)]
    pub(super) fn vals(&self, ply: usize, persp: usize) -> Option<&[i16; HIDDEN]> {
        let (own, ply) = (2 * self.part + persp, last_move(&self.memory.stack, ply));
        self.memory.stack[ply].computed[own].then_some(&self.memory.stack[ply].vals[own])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A view's accumulator as plain sums: bias, the piece rows of its
    /// bucket and every threat row (into the first THREAT_HIDDEN values),
    /// with no cache or bookkeeping.
    fn scratch(net: &Part, pos: &Position, persp: usize) -> Vec<i16> {
        let v = view(&net.maps, persp, kings(pos));
        let mut acc = net.ft_bias.to_vec();
        let mut occ = pos.occ();
        while occ != 0 {
            let sq = pop_lsb(&mut occ);
            let r = row(net, feature(persp, v, pos.board[sq] as usize, sq));
            acc.iter_mut().enumerate().for_each(|(i, a)| *a = a.wrapping_add((r[sparse::stored(i)] ^ sparse::OFFSET) as i16));
        }
        // A right for the h-side of White, its a-side, then Black's: a pawn of
        // that colour on the rook's square.
        for right in (0..4).filter(|r| pos.castling >> r & 1 != 0) {
            let file = if pos.apart == 0 { [7, 0][right % 2] } else { pos.apart as usize >> (3 * right) & 7 };
            let (colour, sq) = (right / 2, right / 2 * 56 + file);
            assert_eq!(pos.board[sq], make_piece(colour, ROOK));
            let r = row(net, v.bucket * 768 + (colour != persp) as usize * 384 + (sq ^ v.flip));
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
    /// The networks of a file have maps that differ, so that a king move
    /// often changes the bucket in one and not in the other.
    #[test]
    fn threat_accumulators_are_exact() {
        crate::attacks::init();
        let net = random_network(0x5EED);
        let mut rng = Rng(4242);
        let mut acc = Accumulators::new();
        let (mut checked, mut specials, mut mirrors, mut buckets, mut apart) = (0, 0, 0, 0, 0);
        // Moves after which another network answers, and those by a promotion.
        let (mut hands, mut back) = (0, 0);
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
                        let mirror = (mv.from() ^ mv.to()) & 4 != 0;
                        let (was, mut now) = (kings(&pos), kings(&pos));
                        now[pos.stm] = mv.to() as u8;
                        let changed = net.parts.each_ref().map(|p| view(&p.maps, pos.stm, was) != view(&p.maps, pos.stm, now));
                        mirrors += mirror as usize;
                        buckets += (!mirror && changed[0]) as usize;
                        apart += (!mirror && changed[0] != changed[PARTS - 1]) as usize;
                    }
                    specials += (mv.is_castle() || mv.is_en_passant() || mv.is_promo()) as usize;
                    acc.push(ply, &pos, mv);
                    #[cfg(pawn_pairs)]
                    {
                        Skeletons::of(&pos, mv).changes(|_| pairs += 1);
                    }
                    let before = Network::part_of(&pos);
                    pos.make(mv);
                    let hand = Network::part_of(&pos) != before;
                    assert_eq!(acc.memory.stack[ply].hand, hand, "{}", pos.fen());
                    hands += hand as usize;
                    back += (hand && mv.is_promo()) as usize;
                }
                // Evaluating only sometimes leaves chains of pending updates.
                if rng.next() % 3 == 0 {
                    assert_eq!(acc.evaluate(&net, &pos, ply), evaluate_fresh(&net, &pos), "{}", pos.fen());
                    for persp in [WHITE, BLACK] {
                        let got = acc.vals(ply, persp).unwrap();
                        assert!(got[..] == scratch(&net.parts[Network::part_of(&pos)], &pos, persp)[..], "view {persp} at {}", pos.fen());
                    }
                    checked += 1;
                }
            }
        }
        eprintln!("{checked} checks, {specials} castling/en passant/promotions, {mirrors} mirror changes, {buckets} bucket changes, {apart} in one network alone, {pairs} pawn-pair changes, {hands} changes of network, {back} by promotion");
        assert!(checked > 40_000 && specials > 1_000 && mirrors > 2_000 && buckets > 2_000, "{checked} {specials} {mirrors} {buckets}");
        assert!(PARTS == 1 || INPUT_BUCKETS == 1 || apart > 300, "{apart}");
        assert!((PARTS == 1 || hands > 200) && (!QUEENS_ASK || back > 50), "{hands} {back}");
        assert!(cfg!(not(pawn_pairs)) || pairs > 50_000, "{pairs}");
    }

    /// Captures that take back what has just moved, with and without the ply
    /// between asked for before or afterwards, alone and in chains, among
    /// every other kind of move.
    #[test]
    fn recaptures_are_exact() {
        crate::attacks::init();
        let net = random_network(0x7ECA);
        let mut rng = Rng(60606);
        let mut acc = Accumulators::new();
        // Both moves in one step: quiet first, a capture first, a king's
        // recapture, with a castling right lost, more than one step on the way;
        // the ply between asked for afterwards.
        let (mut checked, mut met) = (0, [0usize; 6]);
        for game in 0..8000 {
            let starts = &crate::threats::tests::STARTS;
            let mut line = vec![Position::from_fen(starts[game % starts.len()]).unwrap()];
            let mut moves = vec![Move::NONE];
            acc.reset(&net, &line[0]);
            let mut asked = 0;
            for ply in 1..=60 {
                let pos = *line.last().unwrap();
                let legal = pos.legal_moves();
                if legal.len == 0 {
                    break;
                }
                let mut next = pos;
                let last = moves[ply - 1];
                let back: Vec<Move> = legal.as_slice().iter().copied().filter(|m| !last.is_none() && m.is_capture() && m.to() == last.to()).collect();
                let takes: Vec<Move> = legal.as_slice().iter().copied().filter(|m| m.is_capture()).collect();
                // (A king takes seldom: rather it, where it can.)
                let king: Vec<Move> = back.iter().copied().filter(|m| type_of(pos.piece_on(m.from())) == KING).collect();
                let back = if king.is_empty() { back } else { king };
                let mv = if !pos.in_check() && rng.next() % 16 == 0 {
                    acc.push_null(ply);
                    next.make_null();
                    Move::NONE
                } else {
                    let from = match rng.next() % 4 {
                        0 | 1 if !back.is_empty() => &back[..],
                        2 if !takes.is_empty() => &takes[..],
                        _ => legal.as_slice(),
                    };
                    let mv = from[rng.next() as usize % from.len()];
                    acc.push(ply, &pos, mv);
                    next.make(mv);
                    mv
                };
                line.push(next);
                moves.push(mv);
                if rng.next() % 3 != 0 {
                    continue;
                }
                let check = |acc: &mut Accumulators, pos: &Position, ply: usize| {
                    assert_eq!(acc.evaluate(&net, pos, ply), evaluate_fresh(&net, pos), "{}", pos.fen());
                    for persp in [WHITE, BLACK] {
                        let got = acc.vals(ply, persp).unwrap();
                        assert!(got[..] == scratch(&net.parts[Network::part_of(pos)], pos, persp)[..], "view {persp} at {}", pos.fen());
                    }
                };
                check(&mut acc, &next, ply);
                checked += 1;
                // Nothing on the way was rebuilt, and the ply between is still open.
                let own = 2 * acc.part;
                let way = &acc.memory.stack[asked + 1..=ply];
                let both = !mv.is_none() && ply > asked + 1 && acc.takes_back(&net.parts[acc.part], ply)
                    && acc.memory.stack[ply - 1].computed[own..own + 2] == [false; 2]
                    && !way.iter().any(|e| e.hand || e.refresh != [false; 2]);
                if both {
                    met[last.is_capture() as usize] += 1;
                    met[2] += (type_of(pos.piece_on(mv.from())) == KING) as usize;
                    met[3] += (line[ply - 2].castling_lost(last) | pos.castling_lost(mv) != 0) as usize;
                    met[4] += (ply - asked > 2) as usize;
                }
                asked = ply;
                // The ply between, and this one once more from there.
                if both && rng.next() % 3 == 0 {
                    check(&mut acc, &pos, ply - 1);
                    if rng.next() % 2 == 0 {
                        acc.push(ply, &pos, mv);
                    }
                    check(&mut acc, &next, ply);
                    met[5] += 1;
                }
            }
        }
        eprintln!("{checked} checks; in one step after a quiet move, a capture, by a king, a right lost, further up, between: {met:?}");
        assert!(checked > 50_000 && met.iter().all(|&n| n > 100), "{checked} {met:?}");
    }

    /// The rows of the rooks that may still castle, whichever way a right goes:
    /// after every move of a game, with lines taken back and played on another
    /// way as in a search, both views and the evaluation equal those from
    /// scratch. The second network has only zeros there, and does without.
    #[test]
    fn castling_rows_are_exact() {
        const STARTS: [&str; 13] = [
            crate::position::START_FEN,
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
            // King and rook at home, and the right gone.
            "r3k2r/pppq1ppp/2npbn2/2b1p3/2B1P3/2NPBN2/PPPQ1PPP/R3K2R w Kq - 0 1",
            // Bishops, knights, pawns and rooks that take a rook at home.
            "r3k2r/1p2ppb1/6p1/3B1N2/3b1n2/6P1/1P2PPB1/R3K2R b KQkq - 0 1",
            "r3k2r/1P1q2P1/2n5/8/8/2N5/1p1Q2p1/R3K2R w KQkq - 0 1",
            "1r2k2r/P2n1ppp/8/8/8/8/p2N1PPP/1R2K2R w Kk - 0 1",
            // 23 men with queens, 22 without: near the borders of the networks.
            "r2qk2r/pp3ppp/2n1b3/3p4/3P4/2N1B3/PP3PPP/R2QK2R w KQkq - 0 1",
            "r3k2r/ppp2ppp/2n1bn2/8/8/2N1BN2/PPP2PPP/R3K2R b KQkq - 0 1",
            // Chess960, some with other rooks beside those with the right.
            "rk2nqrb/pppp1ppp/1b2pn2/8/8/1B2PN2/PPPP1PPP/RK2NQRB w GAga - 0 1",
            "1rk3r1/1p4p1/8/3BB3/3bb3/8/1P4P1/1RK3R1 w GBgb - 0 1",
            "rkr3nb/pp1p1ppp/2n1p3/2p3q1/2P3Q1/2N1P3/PP1P1PPP/RKR3NB w CAca - 0 1",
            "r1r1k1rr/5p2/3b4/8/8/3B4/5P2/R1R1K1RR w GCgc - 0 1",
        ];
        crate::attacks::init();
        let mut nets = [0xCA57, 0xCA57].map(random_network);
        assert!(nets[0].parts.iter().all(|part| part.castles));
        for part in nets[1].parts.iter_mut() {
            for bucket in part.ft_weights.chunks_exact_mut(768) {
                bucket[..8].fill([sparse::OFFSET; HIDDEN]);
                bucket[384 + 56..384 + 64].fill([sparse::OFFSET; HIDDEN]);
            }
            part.castles = false;
        }
        let mut rng = Rng(777);
        let mut checked = 0;
        // Castling, a king's step, a rook's move, a rook taken, by a rook that
        // had the right too, by a promotion; castling in Chess960; and with
        // rights on the board: null moves, changes of mirror, of bucket, of network.
        // Last, checks where a king and a rook stand at home without the right.
        let mut met = [0usize; 11];
        for (net, games) in nets.iter().zip([1200, 200]) {
            let mut acc = Accumulators::new();
            for game in 0..games {
                let mut line = vec![Position::from_fen(STARTS[game % STARTS.len()]).unwrap()];
                assert!(line[0].castling_rooks().count_ones() >= 2, "{}", line[0].fen());
                acc.reset(net, &line[0]);
                for _ in 0..160 {
                    // Back up the line now and then, for a sister of a move.
                    if rng.next() % 8 == 0 {
                        line.truncate(1 + rng.next() as usize % line.len());
                    }
                    let (ply, pos) = (line.len(), *line.last().unwrap());
                    let mut next = pos;
                    let legal = pos.legal_moves();
                    if legal.len == 0 || ply > 100 {
                        line.truncate(1 + rng.next() as usize % ply);
                        continue;
                    }
                    let rooks = pos.castling_rooks();
                    if ply > 1 && !pos.in_check() && rng.next() % 12 == 0 {
                        acc.push_null(ply);
                        next.make_null();
                        met[6] += (rooks != 0) as usize;
                    } else {
                        // One move in twelve costs a right if one can, else rather none.
                        let (costly, free): (Vec<Move>, Vec<Move>) = legal.as_slice().iter().partition(|m| pos.castling_lost(**m) != 0);
                        let from = if free.is_empty() || !costly.is_empty() && rng.next() % 12 == 0 { &costly } else { &free };
                        let takes: Vec<Move> = from.iter().copied().filter(|m| m.is_capture()).collect();
                        let from = if !takes.is_empty() && rng.next() % 3 == 0 { &takes } else { from };
                        let mv = from[rng.next() as usize % from.len()];
                        acc.push(ply, &pos, mv);
                        next.make(mv);
                        let lost = pos.castling_lost(mv);
                        assert_eq!(next.castling_rooks(), rooks & !lost, "{} in {}", mv.to_uci(), pos.fen());
                        let kind = type_of(pos.piece_on(mv.from()));
                        let taken = !mv.is_castle() && lost & bit(mv.to()) != 0;
                        if lost != 0 {
                            met[0] += mv.is_castle() as usize;
                            met[1] += (kind == KING && !mv.is_castle()) as usize;
                            met[2] += (kind == ROOK) as usize;
                            met[3] += taken as usize;
                            met[4] += (taken && lost & bit(mv.from()) != 0) as usize;
                            met[5] += (taken && mv.is_promo()) as usize;
                        }
                        if next.castling_rooks() != 0 {
                            if kind == KING {
                                let mirror = (mv.from() ^ mv.to()) & 4 != 0;
                                let (was, mut now) = (kings(&pos), kings(&pos));
                                now[pos.stm] = mv.to() as u8;
                                let changed = view(&net.parts[0].maps, pos.stm, was) != view(&net.parts[0].maps, pos.stm, now);
                                met[7] += mirror as usize;
                                met[8] += (!mirror && changed) as usize;
                            }
                            met[9] += (Network::part_of(&pos) != Network::part_of(&next)) as usize;
                        }
                    }
                    line.push(next);
                    if rng.next() % 3 == 0 {
                        assert_eq!(acc.evaluate(net, &next, ply), evaluate_fresh(net, &next), "{}", next.fen());
                        for persp in [WHITE, BLACK] {
                            let got = acc.vals(ply, persp).unwrap();
                            assert!(got[..] == scratch(&net.parts[Network::part_of(&next)], &next, persp)[..], "view {persp} at {}", next.fen());
                        }
                        checked += 1;
                        let home = [(4, 7), (4, 0), (60, 63), (60, 56)].iter().enumerate().any(|(i, &(king, rook))| {
                            let men = [make_piece(i / 2, KING), make_piece(i / 2, ROOK)];
                            next.castling >> i & 1 == 0 && [next.board[king], next.board[rook]] == men
                        });
                        met[10] += home as usize;
                    }
                }
            }
        }
        eprintln!("{checked} checks; castled, king, rook, taken, by such a rook, by promotion, null, mirror, bucket, network, lost at home: {met:?}");
        assert!(checked > 40_000 && met.iter().enumerate().all(|(i, &n)| n > 100 || i == 9), "{checked} {met:?}");
        assert!(PARTS == 1 || met[9] > 100, "{met:?}");
    }

    /// Which rows these are, by hand, for each of the 16 sets of rights with king
    /// and rooks at home every time. Both views are mirrored, the king being on
    /// the e-file; the opponent's pawns come 384 rows after the own ones.
    #[test]
    fn a_castling_rook_is_also_a_pawn_on_its_square() {
        crate::attacks::init();
        let net = &random_network(0xF00);
        // White short and long, Black short and long, as White sees them and as Black does.
        let rows = [[0, 7, 384 + 56, 384 + 63], [384 + 56, 384 + 63, 0, 7]];
        let board = |rights: &str| Position::from_fen(&format!("r3k2r/8/8/8/8/8/8/R3K2R w {rights} - 0 1")).unwrap();
        let mut acc = Accumulators::new();
        for set in 0..16 {
            let rights: String = "KQkq".chars().enumerate().filter(|(i, _)| set >> i & 1 != 0).map(|(_, c)| c).collect();
            let pos = board(if set == 0 { "-" } else { &rights });
            assert_eq!(pos.castling_rooks(), [bit(7), bit(0), bit(63), bit(56)].iter().enumerate().fold(0, |of, (i, b)| of | (set >> i & 1) * b));
            acc.reset(net, &pos);
            let part = &net.parts[Network::part_of(&pos)];
            for persp in [WHITE, BLACK] {
                let (with, without) = (&acc.memory.stack[0].vals[2 * Network::part_of(&pos) + persp], scratch(part, &board("-"), persp));
                let own = rows[persp].iter().enumerate().filter(|(i, _)| set >> i & 1 != 0).map(|(_, r)| &part.ft_weights[part.maps.king[3] as usize * 768 + r]);
                let own: Vec<_> = own.collect();
                for i in 0..HIDDEN {
                    let sum: i16 = own.iter().map(|r| (r[sparse::stored(i)] ^ sparse::OFFSET) as i16).sum();
                    assert_eq!(with[i].wrapping_sub(without[i]), sum, "{rights} seen by {persp}");
                }
            }
        }
        assert!(castling_man(7) == make_piece(WHITE, PAWN) && castling_man(56) == make_piece(BLACK, PAWN));
    }

    /// The layers that answer are those for the number of men: the first for
    /// 2 to 5, the last for 30 to 32, as the trainer has them. Changing two
    /// others over changes nothing, changing these for others does.
    #[test]
    fn the_men_choose_the_output_layers() {
        crate::attacks::init();
        let mut net = random_network(0xB0C4);
        net.parts.iter_mut().for_each(|p| p.maps = Maps::read(&[0; HEADER]));
        let mut board = crate::slow::Board { rights: 0, ..crate::slow::Board::of(&Position::startpos()) };
        let least = [2, 6, 10, 14, 18, 22, 26, 30];
        assert_eq!(OUTPUT_BUCKETS, least.len());
        for men in (2..=32).rev() {
            let pos = board.position();
            assert_eq!(pos.occ().count_ones(), men);
            let own = least.iter().rposition(|&n| n <= men).unwrap();
            let (above, below) = ((own + 1) % least.len(), (own + 7) % least.len());
            let value = evaluate_fresh(&net, &pos);
            net.parts.iter_mut().for_each(|p| p.heads.swap(above, below));
            assert_eq!(evaluate_fresh(&net, &pos), value, "{men} men");
            net.parts.iter_mut().for_each(|p| p.heads.swap(own, above));
            assert_ne!(evaluate_fresh(&net, &pos), value, "{men} men");
            if let Some(sq) = board.at.iter().position(|&p| p != NO_PIECE && p as usize % 6 != KING) {
                board.at[sq] = NO_PIECE;
            }
        }
    }
}
