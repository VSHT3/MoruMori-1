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
//!   (piece part from the refresh cache, then every threat of the board).
//!   A king move that changes only the bucket keeps the threat part:
//!   new = old - old piece part + new piece part + threat changes, the piece
//!   parts from the refresh cache.
//! - Pawn pairs (`cfg(pawn_pairs)`) go the same way: `push` records the
//!   move's pair changes, a view indexes them with the threat changes, and
//!   their rows join the threat rows (same width, same lists).

use super::*;
#[cfg(pawn_pairs)]
use crate::pawn_pairs::{self, Changes};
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
    pairs: Changes,
    /// Both kings' squares after the move.
    ksq: [u8; 2],
    /// A king move changed this side's bucket but not its mirror.
    rebucket: [bool; 2],
    /// For such a move, the board before and after it: pieces, then colours.
    boards: [[u64; 8]; 2],
}

impl Ply {
    pub(super) const fn new() -> Ply {
        Ply {
            deltas: Deltas::new(),
            #[cfg(pawn_pairs)]
            pairs: Changes::new(),
            ksq: [0; 2],
            rebucket: [false; 2],
            boards: [[0; 8]; 2],
        }
    }

    pub(super) fn reset(&mut self, pos: &Position) {
        self.deltas.n = 0;
        #[cfg(pawn_pairs)]
        {
            self.pairs.n = 0;
        }
        self.ksq = [pos.king_sq(WHITE) as u8, pos.king_sq(BLACK) as u8];
        self.rebucket = [false; 2];
    }
}

fn board_of(pos: &Position) -> [u64; 8] {
    let mut b = [0u64; 8];
    b[..6].copy_from_slice(&pos.pieces);
    b[6..].copy_from_slice(&pos.colors);
    b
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
/// `sparse::stored` gives.
///
/// Pawn-pair rows (`pairs`) are made up the same way when the file has none
/// in a build with `--features pawn-pairs` (`MORUMORI_PAIR_ROWS=zero` for
/// zeros), whether or not the threat rows are.
pub(super) fn fill_rows(net: &mut Network, rows: Option<&[u8]>, #[cfg(pawn_pairs)] pairs: Option<&[u8]>) -> Result<(), String> {
    match rows {
        Some(rows) => {
            for (row, chunk) in net.threat_weights.iter_mut().zip(rows.chunks_exact(THREAT_HIDDEN)) {
                row.iter_mut().zip(chunk).for_each(|(d, &b)| *d = b as i8);
            }
        }
        #[cfg(not(feature = "threats"))]
        None => return Err("this engine is built for a network with threat inputs; the file has none".into()),
        #[cfg(feature = "threats")]
        None => made_up(&mut net.threat_weights, "MORUMORI_THREAT_ROWS", 0x9E37_79B9_7F4A_7C15),
    }
    #[cfg(pawn_pairs)]
    match pairs {
        Some(rows) => {
            for (row, chunk) in net.pair_weights.iter_mut().zip(rows.chunks_exact(THREAT_HIDDEN)) {
                row.iter_mut().zip(chunk).for_each(|(d, &b)| *d = b as i8);
            }
        }
        #[cfg(not(feature = "pawn-pairs"))]
        None => return Err("this engine is built for a network with pawn-pair inputs; the file has none".into()),
        #[cfg(feature = "pawn-pairs")]
        None => made_up(&mut net.pair_weights, "MORUMORI_PAIR_ROWS", 0x2545_F491_4F6C_DD1D),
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
                row[sparse::stored(i)] = natural[i];
            }
        }
        #[cfg(pawn_pairs)]
        let rows = net.threat_weights.iter_mut().chain(net.pair_weights.iter_mut());
        #[cfg(not(pawn_pairs))]
        let rows = net.threat_weights.iter_mut();
        for row in rows {
            let natural = *row;
            for i in 0..THREAT_HIDDEN {
                row[sparse::stored(i)] = natural[i];
            }
        }
    }
    Ok(())
}

/// Made-up rows for speed tests: a fixed pseudo-random sequence from `seed`
/// of small values (-6..=6), or zeros when the environment variable `zero`
/// names says so.
#[cfg(feature = "threats")]
fn made_up(rows: &mut [[i8; THREAT_HIDDEN]], zero: &str, mut s: u64) {
    let keep: u64 = if std::env::var(zero).is_ok_and(|v| v == "zero") { 0 } else { !0 };
    for row in rows.iter_mut() {
        for chunk in row.chunks_exact_mut(8) {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let mut x = s & keep;
            for w in chunk {
                // 0..=255 -> -6..=6, nearly uniform; zero stays zero.
                *w = if keep == 0 { 0 } else { ((x & 0xFF) % 13) as i8 - 6 };
                x >>= 8;
            }
        }
    }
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
    /// Views already computed when evaluated.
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
        "threat stats: {} pushes, {:.2} threat deltas per push; {} views evaluated ({} already computed), \
         {:.2} plies per updated view, {:.2} threat rows and {:.2} piece rows per updated view (excluding refreshes); \
         {} refreshes ({:.2}% of evaluated views, {:.1} threat rows each), {} bucket changes kept",
        g(&PUSHES),
        g(&DELTAS) / g(&PUSHES),
        views,
        g(&READY),
        g(&PLIES) / (g(&VIEWS) - g(&REFRESHES)),
        g(&THREAT_ROWS) / (g(&VIEWS) - g(&REFRESHES)),
        g(&PIECE_ROWS) / (g(&VIEWS) - g(&REFRESHES)),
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

/// Bring the cached piece-only accumulator of `persp`'s orientation for the
/// board `b` (pieces, then colours) in line with it; returns its slot.
fn sync(net: &Network, cache: &mut [Cached], b: &[u64; 8], persp: usize) -> usize {
    let pieces: &[u64; 6] = b[..6].try_into().unwrap();
    let colors: &[u64; 2] = b[6..].try_into().unwrap();
    let v = view(persp, lsb(pieces[KING] & colors[persp]));
    let slot = v.slot(persp);
    let c = &mut cache[slot];
    let mut add = [MaybeUninit::<*const i8>::uninit(); 32];
    let mut sub = [MaybeUninit::<*const i8>::uninit(); 32];
    let (mut na, mut ns) = (0, 0);
    for colour in [WHITE, BLACK] {
        for pt in PAWN..=KING {
            let now = pieces[pt] & colors[colour];
            let was = c.pieces[pt] & c.colors[colour];
            let piece = colour * 6 + pt;
            let mut bits = now & !was;
            while bits != 0 {
                add[na].write(row(net, feature(persp, v, piece, pop_lsb(&mut bits))).as_ptr());
                na += 1;
            }
            let mut bits = was & !now;
            while bits != 0 {
                sub[ns].write(row(net, feature(persp, v, piece, pop_lsb(&mut bits))).as_ptr());
                ns += 1;
            }
        }
    }
    c.pieces = *pieces;
    c.colors = *colors;
    let (add, sub) = unsafe { (add[..na].assume_init_ref(), sub[..ns].assume_init_ref()) };
    let vals = c.vals;
    sparse::apply_rows(&mut c.vals, &vals, add, sub, (0, 0));
    slot
}

/// Rebuild one view of `pos`: the cached piece part plus every threat.
pub(super) fn refresh(net: &Network, cache: &mut [Cached], out: &mut [i16; HIDDEN], pos: &Position, persp: usize) {
    let slot = sync(net, cache, &board_of(pos), persp);
    let flip = view(persp, pos.king_sq(persp)).flip;
    let mut active = [0u32; MAX_ACTIVE];
    let n = threats::active(pos, persp, flip, &mut active);
    let mut add = [MaybeUninit::<*const i8>::uninit(); MAX_ACTIVE + PAIR_ACTIVE];
    for i in 0..n {
        add[i].write(threat_row(net, active[i] as usize));
    }
    #[cfg(pawn_pairs)]
    let n = {
        let mut pairs = [0u32; PAIR_ACTIVE];
        let m = pawn_pairs::active(pos, persp, flip, &mut pairs);
        for i in 0..m {
            add[n + i].write(pair_row(net, pairs[i] as usize));
        }
        n + m
    };
    count!(REFRESH_ROWS, n);
    let add = unsafe { add[..n].assume_init_ref() };
    sparse::apply_rows(out, &cache[slot].vals, add, &[], (n, 0));
}

#[inline(always)]
fn threat_row(net: &Network, f: usize) -> *const i8 {
    debug_assert!(f < threats::FEATURES);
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
        pawn_pairs::record(prev, mv, &mut e.th.pairs);
        count!(PUSHES, 1);
        count!(DELTAS, e.th.deltas.n);
        #[cfg(pawn_pairs)]
        count!(PAIRS, e.th.pairs.n);
        let us = prev.stm;
        let from = mv.from();
        e.th.ksq = [prev.king_sq(WHITE) as u8, prev.king_sq(BLACK) as u8];
        e.th.rebucket = [false; 2];
        if prev.board[from] as usize % 6 == KING {
            let to = mv.to();
            e.th.ksq[us] = to as u8;
            let (a, b) = (view(us, from), view(us, to));
            // Only a mirror change makes the threat part unusable.
            e.refresh[us] = a.flip != b.flip;
            if a != b && a.flip == b.flip {
                e.th.rebucket[us] = true;
                let mut after = *prev;
                after.make(mv);
                e.th.boards = [board_of(prev), board_of(&after)];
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
            e.th.pairs.n = 0;
        }
        e.th.ksq = ksq;
        e.th.rebucket = [false; 2];
    }

    /// Compute ply `ply` of `persp` from ply `ply - 1`; with `fuse`, also the
    /// pairwise products of the result.
    #[inline(always)]
    fn step(&mut self, net: &Network, ply: usize, persp: usize, fuse: Option<(&mut sparse::Input, usize)>) {
        let Accumulators { stack, cache, .. } = self;
        let (before, after) = stack.split_at_mut(ply);
        let (src, e) = (&before[ply - 1].vals[persp], &mut after[0]);
        let v = view(persp, e.th.ksq[persp] as usize);
        let mut add = [MaybeUninit::<*const i8>::uninit(); MAX_DELTAS + PAIR_CHANGES + 2];
        let mut sub = [MaybeUninit::<*const i8>::uninit(); MAX_DELTAS + PAIR_CHANGES + 2];
        let (mut na, mut ns) = (0, 0);
        for &d in e.th.deltas.as_slice() {
            // Without branches: whether a change is an addition is random.
            let (f, keep) = threats::index(persp, v.flip, d);
            let r = threat_row(net, f);
            // The row is on its way while the rest of the list is made.
            sparse::prefetch_row(r);
            let plus = d.add() as usize;
            add[na].write(r);
            sub[ns].write(r);
            na += plus & keep as usize;
            ns += (plus ^ 1) & keep as usize;
        }
        // Pawn-pair rows join the threat rows: same width, same kernels.
        #[cfg(pawn_pairs)]
        for &c in e.th.pairs.as_slice() {
            let r = pair_row(net, pawn_pairs::index(persp, v.flip, c));
            sparse::prefetch_row(r);
            let plus = c.add() as usize;
            add[na].write(r);
            sub[ns].write(r);
            na += plus;
            ns += plus ^ 1;
        }
        count!(THREAT_ROWS, na + ns);
        count!(PLIES, 1);
        // The threat rows lead both lists; piece rows (if any) follow.
        let threat = (na, ns);
        let moved: [i16; HIDDEN];
        let src = if e.th.rebucket[persp] {
            // new = old - old piece part + new piece part (+ threat changes below).
            count!(REBUCKETS, 1);
            let old = sync(net, cache, &e.th.boards[0], persp);
            let old = cache[old].vals;
            let new = sync(net, cache, &e.th.boards[1], persp);
            let new = &cache[new].vals;
            moved = std::array::from_fn(|i| src[i].wrapping_sub(old[i]).wrapping_add(new[i]));
            &moved
        } else {
            let w = |(piece, sq): (u8, u8)| row(net, feature(persp, v, piece as usize, sq as usize)).as_ptr();
            for k in 0..e.n_add as usize {
                add[na].write(w(e.add[k]));
                na += 1;
            }
            for k in 0..e.n_sub as usize {
                sub[ns].write(w(e.sub[k]));
                ns += 1;
            }
            count!(PIECE_ROWS, e.n_add + e.n_sub);
            src
        };
        let (add, sub) = unsafe { (add[..na].assume_init_ref(), sub[..ns].assume_init_ref()) };
        let out = &mut e.vals[persp];
        match fuse {
            Some((l1, base)) => sparse::update_transform_rows(out, src, add, sub, threat, l1, base),
            None => sparse::apply_rows(out, src, add, sub, threat),
        }
        e.computed[persp] = true;
    }

    /// Score of `pos`, which is the position at `ply`, for the side to move.
    pub fn evaluate(&mut self, net: &Network, pos: &Position, ply: usize) -> i32 {
        let bucket = ((pos.occ().count_ones() as usize).saturating_sub(2) / 4).min(OUTPUT_BUCKETS - 1);
        let mut l1 = sparse::Input::new();
        for persp in [WHITE, BLACK] {
            // The side to move's products come first.
            let base = if persp == pos.stm { 0 } else { HIDDEN / 2 };
            if self.stack[ply].computed[persp] {
                count!(READY, 1);
                sparse::transform(&self.stack[ply].vals[persp], &mut l1, base);
                continue;
            }
            count!(VIEWS, 1);
            // Walk back to the nearest computed ancestor; a mirror change on
            // the way means a rebuild.
            let mut j = ply;
            let incremental = loop {
                if self.stack[j].refresh[persp] {
                    break false;
                }
                j -= 1;
                if self.stack[j].computed[persp] {
                    break true;
                }
            };
            if incremental {
                for i in j + 1..ply {
                    self.step(net, i, persp, None);
                }
                self.step(net, ply, persp, Some((&mut l1, base)));
            } else {
                count!(REFRESHES, 1);
                let e = &mut self.stack[ply];
                refresh(net, &mut self.cache, &mut e.vals[persp], pos, persp);
                e.computed[persp] = true;
                sparse::transform(&e.vals[persp], &mut l1, base);
            }
        }
        let cp = sparse::output(&net.heads[bucket], &l1) * net.out_scale / (sparse::UNIT << 10);
        // Never a score the search could mistake for a forced mate.
        cp.clamp(-(MATE_IN_MAX as i64 - 1), MATE_IN_MAX as i64 - 1) as i32
    }

    /// The accumulator of one view at `ply`, for tests.
    #[cfg(test)]
    pub(super) fn vals(&self, ply: usize, persp: usize) -> Option<&[i16; HIDDEN]> {
        self.stack[ply].computed[persp].then_some(&self.stack[ply].vals[persp])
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
            acc.iter_mut().enumerate().for_each(|(i, a)| *a = a.wrapping_add(r[sparse::stored(i)] as i16));
        }
        let mut active = [0u32; MAX_ACTIVE];
        let n = threats::active(pos, persp, v.flip, &mut active);
        for &f in &active[..n] {
            assert!((f as usize) < threats::FEATURES);
            let r = &net.threat_weights[f as usize];
            acc[..THREAT_HIDDEN].iter_mut().enumerate().for_each(|(i, a)| *a = a.wrapping_add(r[sparse::stored(i)] as i16));
        }
        #[cfg(pawn_pairs)]
        {
            let mut active = [0u32; pawn_pairs::MAX_ACTIVE];
            let n = pawn_pairs::active(pos, persp, v.flip, &mut active);
            for &f in &active[..n] {
                assert!((f as usize) < pawn_pairs::FEATURES);
                let r = &net.pair_weights[f as usize];
                acc[..THREAT_HIDDEN].iter_mut().enumerate().for_each(|(i, a)| *a = a.wrapping_add(r[sparse::stored(i)] as i16));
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
                        pairs += acc.stack[ply].th.pairs.n;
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
        assert!(cfg!(not(pawn_pairs)) || pairs > 100_000, "{pairs}");
    }
}
