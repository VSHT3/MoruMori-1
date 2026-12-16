//! Neural network evaluation.
//!
//! The network sees the board twice, once from each side's point of view.
//! Each view is a set of (piece, square) features, horizontally mirrored so
//! that the viewer's king is always on files a-d, and selected by which
//! bucket the viewer's king stands in. The features of a view are summed
//! into an "accumulator" of `HIDDEN` numbers, which changes by only a few
//! additions and subtractions per move; a single output layer, chosen by how
//! many pieces remain, turns the two accumulators into a score.
//!
//! Accumulators live on a stack indexed by search ply and are brought up to
//! date lazily: a node that never asks for an evaluation never pays for one.
//! When a king move changes a view's orientation the accumulator cannot be
//! updated step by step; it is rebuilt from a cache holding, for every
//! orientation, the last accumulator computed and the board it belongs to,
//! so that only the pieces that differ have to be added or removed.
//!
//! A network may also have threat inputs (`src/threats.rs`, header word 13).
//! Their sum is kept in a second accumulator per view, which does not
//! depend on the king bucket: it is brought up to date from the nearest
//! computed ancestor by the threats that differ between the two boards, and
//! added to the first, with saturation, just before the output layer. A push
//! only records the move; which threats it changed is worked out when a
//! position below it is evaluated, walking back from that position's board.

use crate::position::Position;
use crate::threats::{self, ADDED, MAX_DELTAS, MAX_THREATS};
use crate::types::*;
use std::sync::atomic::{AtomicPtr, Ordering::Relaxed};

// HIDDEN, INPUT_BUCKETS, OUTPUT_BUCKETS and KING_BUCKETS: the shape of the
// network this binary is built for, read from the network file by build.rs.
include!(concat!(env!("OUT_DIR"), "/arch.rs"));

/// Accumulator values are stored in 255ths.
const QA: i32 = 255;
const SCALE: i64 = 400;

const MAGIC: &[u8; 4] = b"MGNA";
const VERSION: u32 = 2;
const HEADER: usize = 64;

/// Rows of threat weights: none when the network has no threat inputs.
const THREAT_ROWS: usize = if THREATS { threats::FEATURES } else { 0 };

#[repr(C, align(64))]
pub struct Network {
    ft_weights: [[i16; HIDDEN]; INPUT_BUCKETS * 768],
    ft_bias: [i16; HIDDEN],
    /// At most 127 in magnitude, in `qb`-ths.
    out_weights: [[i16; 2 * HIDDEN]; OUTPUT_BUCKETS],
    out_bias: [i32; OUTPUT_BUCKETS],
    /// Scale of the output weights, chosen by the trainer to use their full range.
    qb: i32,
    /// For dividing by `QA * qb` with a multiplication (see `Divisor`).
    unscale: Divisor,
    /// One row of 8-bit weights per threat feature, in 255ths, for the first
    /// THREAT_WIDTH values of the accumulator (all of them by default). At most 127
    /// in magnitude, so that the at most 256 threats of a position cannot
    /// overflow their 16-bit accumulator.
    threat_weights: [[i8; THREAT_WIDTH]; THREAT_ROWS],
}

/// Division of a 64-bit value by a fixed positive number, done as a
/// multiplication by its rounded-up reciprocal and a shift. The output scale
/// is only known when a network is loaded, so the compiler cannot do this
/// itself, and a real division is one of the slowest instructions there is.
/// Exact, rounding toward zero like `/`, for |n| < 2^46 and divisors up to
/// 2^18 (the error of the reciprocal, at most d / 2^64, times n stays below
/// one unit).
#[derive(Clone, Copy)]
struct Divisor(u64);

impl Divisor {
    fn new(d: u64) -> Divisor {
        debug_assert!(d > 1 && d <= 1 << 18);
        Divisor((((1u128 << 64) / d as u128) + 1) as u64)
    }

    #[inline(always)]
    fn divide(self, n: i64) -> i64 {
        debug_assert!(n.unsigned_abs() < 1 << 46);
        let q = ((n.unsigned_abs() as u128 * self.0 as u128) >> 64) as i64;
        if n < 0 { -q } else { q }
    }
}

/// Bytes of weights in a network file: the 16-bit and 32-bit numbers, then
/// the 8-bit threat weights.
const BODY: usize = 2 * (INPUT_BUCKETS * 768 * HIDDEN + HIDDEN + OUTPUT_BUCKETS * 2 * HIDDEN)
    + 4 * OUTPUT_BUCKETS
    + THREAT_ROWS * THREAT_WIDTH;

static NETWORK: AtomicPtr<Network> = AtomicPtr::new(std::ptr::null_mut());

#[cfg(embedded_net)]
static EMBEDDED: &[u8] = include_bytes!(env!("MORUMORI_BUNDLED_NET"));

/// The active network, if one is loaded.
#[inline(always)]
pub fn network() -> Option<&'static Network> {
    unsafe { NETWORK.load(Relaxed).as_ref() }
}

fn parse(bytes: &[u8]) -> Result<Box<Network>, String> {
    if bytes.len() < HEADER || &bytes[0..4] != MAGIC {
        return Err("not a MoruMori-1 network file".into());
    }
    let word = |i: usize| u32::from_le_bytes(bytes[4 + 4 * i..8 + 4 * i].try_into().unwrap());
    if word(0) != VERSION {
        return Err(format!("network file version {} (this build reads {VERSION})", word(0)));
    }
    let shape = (word(1) as usize, word(2) as usize, word(3) as usize);
    if shape != (HIDDEN, INPUT_BUCKETS, OUTPUT_BUCKETS) || bytes[20..52] != KING_BUCKETS {
        return Err(format!(
            "network shape {shape:?} does not match this build ({HIDDEN}, {INPUT_BUCKETS}, {OUTPUT_BUCKETS}) or its king buckets"
        ));
    }
    let width = if word(14) == 0 { HIDDEN as u32 } else { word(14) };
    if word(13) != THREAT_SET || (THREATS && width != THREAT_WIDTH as u32) {
        return Err(format!("network input set {} (width {width}) does not match this build ({THREAT_SET}, {THREAT_WIDTH})", word(13)));
    }
    let qb = word(12) as i32;
    if !(1..=1024).contains(&qb) {
        return Err(format!("network output scale {qb} out of range"));
    }
    let body = &bytes[HEADER..];
    if body.len() != BODY {
        return Err(format!("network file holds {} bytes of weights, expected {BODY}", body.len()));
    }
    // The struct is plain i16 arrays in file order; any padding stays zero.
    let layout = std::alloc::Layout::new::<Network>();
    let mut net = unsafe {
        let p = std::alloc::alloc_zeroed(layout) as *mut Network;
        if p.is_null() {
            std::alloc::handle_alloc_error(layout);
        }
        Box::from_raw(p)
    };
    let (words, rest) = body.split_at(BODY - 4 * OUTPUT_BUCKETS - THREAT_ROWS * THREAT_WIDTH);
    let (biases, threat_bytes) = rest.split_at(4 * OUTPUT_BUCKETS);
    let mut values = words.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]));
    let mut fill = |dst: &mut [i16]| dst.iter_mut().for_each(|d| *d = values.next().unwrap());
    net.ft_weights.iter_mut().for_each(|row| fill(row));
    fill(&mut net.ft_bias);
    net.out_weights.iter_mut().for_each(|row| fill(row));
    for (dst, b) in net.out_bias.iter_mut().zip(biases.chunks_exact(4)) {
        *dst = i32::from_le_bytes(b.try_into().unwrap());
    }
    for (dst, src) in net.threat_weights.iter_mut().zip(threat_bytes.chunks_exact(THREAT_WIDTH)) {
        dst.iter_mut().zip(src).for_each(|(d, &s)| *d = s as i8);
    }
    if net.threat_weights.iter().flatten().any(|&w| w == i8::MIN) {
        return Err("network threat weight out of range".into());
    }
    net.qb = qb;
    net.unscale = Divisor::new((QA * qb) as u64);
    if net.out_weights.iter().flatten().any(|w| w.unsigned_abs() > 127) {
        return Err("network output weight out of range".into());
    }
    // The evaluation adds up 16- and 32-bit numbers without checking, so a
    // file is only accepted if no position can make them overflow: at most
    // 32 pieces add their weights to an accumulator, and every activation
    // is at most QA.
    let largest = |values: &[i16]| values.iter().map(|w| w.unsigned_abs() as u64).max().unwrap_or(0);
    let input = net.ft_weights.iter().map(|row| largest(row)).max().unwrap_or(0);
    if 32 * input + largest(&net.ft_bias) > i16::MAX as u64 {
        return Err("network input weights could overflow an accumulator".into());
    }
    let heaviest =
        net.out_weights.iter().map(|row| row.iter().map(|w| w.unsigned_abs() as u64).sum::<u64>()).max().unwrap_or(0);
    if (QA as u64 * QA as u64) * heaviest > i32::MAX as u64 {
        return Err("network output weights could overflow the output sum".into());
    }
    Ok(net)
}

fn install(net: Box<Network>) {
    // Earlier networks are leaked on purpose: a search may still hold one.
    NETWORK.store(Box::into_raw(net), Relaxed);
}

/// Load the network named by the MORUMORI_NET environment variable
/// ("none" for the hand-written evaluation), or else the one built into
/// the binary, if there is one.
pub fn init() {
    match std::env::var("MORUMORI_NET") {
        Ok(path) if path == "none" => return unload(),
        Ok(path) => match load_file(&path) {
            Ok(()) => return,
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        Err(_) => {}
    }
    #[cfg(embedded_net)]
    match parse(EMBEDDED) {
        Ok(net) => install(net),
        Err(e) => eprintln!("built-in network rejected: {e}"),
    }
}

pub fn load_file(path: &str) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    install(parse(&bytes)?);
    Ok(())
}

/// Switch back to the hand-written evaluation.
pub fn unload() {
    NETWORK.store(std::ptr::null_mut(), Relaxed);
}

/// Orientation of one view: vertical flip for Black, horizontal mirror when
/// the king is on files e-h, and the king's bucket.
#[derive(Clone, Copy, PartialEq, Eq)]
struct View {
    flip: usize,
    bucket: usize,
}

impl View {
    /// Index into the refresh cache: one slot per side, mirror state and bucket.
    #[inline(always)]
    fn slot(self, persp: usize) -> usize {
        (persp * 2 + (self.flip & 1)) * INPUT_BUCKETS + self.bucket
    }
}

#[inline(always)]
fn view(persp: usize, ksq: usize) -> View {
    let k = ksq ^ (persp * 56);
    let mirror = if k & 7 >= 4 { 7 } else { 0 };
    let k = k ^ mirror;
    View { flip: (persp * 56) ^ mirror, bucket: KING_BUCKETS[(k >> 3) * 4 + (k & 7)] as usize }
}

/// Feature offset of each piece code as seen by each side: own pieces
/// first, then the opponent's, 64 squares per piece type.
const PIECE_OFFSET: [[usize; 12]; 2] = {
    let mut t = [[0; 12]; 2];
    let mut persp = 0;
    while persp < 2 {
        let mut piece = 0;
        while piece < 12 {
            t[persp][piece] = ((piece / 6) ^ persp) * 384 + (piece % 6) * 64;
            piece += 1;
        }
        persp += 1;
    }
    t
};

#[inline(always)]
fn feature(persp: usize, v: View, piece: usize, sq: usize) -> usize {
    debug_assert!(persp < 2 && piece < 12 && sq < 64);
    v.bucket * 768 + unsafe { *PIECE_OFFSET.get_unchecked(persp).get_unchecked(piece) } + (sq ^ v.flip)
}

/// The input weights of one feature. Features are made by `feature` from
/// pieces and squares of real boards, so the index is always in range.
#[inline(always)]
fn row(net: &Network, feature: usize) -> &[i16; HIDDEN] {
    debug_assert!(feature < INPUT_BUCKETS * 768);
    unsafe { net.ft_weights.get_unchecked(feature) }
}

#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct Entry {
    vals: [[i16; HIDDEN]; 2],
    computed: [bool; 2],
    /// A king move changed this view's orientation: rebuild rather than update.
    refresh: [bool; 2],
    n_add: u8,
    n_sub: u8,
    add: [(u8, u8); 2],
    sub: [(u8, u8); 2],
}

/// The accumulator of one view orientation and the board it was built for.
#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct Cached {
    vals: [i16; HIDDEN],
    pieces: [u64; 6],
    colors: [u64; 2],
}

/// The threat part of one ply, for each view: the move that led here and
/// what it captured, the threat features the move added and removed (worked
/// out only when a position at or below this ply is evaluated, then
/// `known`), the orientation of this ply's board, and the threat
/// accumulator. Only used by networks with threat inputs.
#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct ThreatEntry {
    vals: [[i16; THREAT_WIDTH]; 2],
    add: [[u32; MAX_DELTAS]; 2],
    sub: [[u32; MAX_DELTAS]; 2],
    n_add: [u8; 2],
    n_sub: [u8; 2],
    flip: [u8; 2],
    computed: [bool; 2],
    mv: Move,
    captured: u8,
    known: bool,
}

/// Room in the scratch lists of threat features to add and remove: a whole
/// board's threats.
const SCRATCH: usize = MAX_THREATS;

/// What `apply_threats` starts from.
#[derive(Clone, Copy)]
enum Base<'a> {
    Zero,
    From(&'a [i16; THREAT_WIDTH]),
}

/// Threat rows are added a slice of the accumulator at a time, as in `refresh`.
const THREAT_TILE: usize = if THREAT_WIDTH % 128 == 0 {
    128
} else if THREAT_WIDTH % 64 == 0 {
    64
} else if THREAT_WIDTH % 32 == 0 {
    32
} else {
    16
};

/// `out = base + Σ rows(add) - Σ rows(sub)` over 8-bit threat rows.
/// Wrapping is harmless: the result fits (see `Network::threat_weights`).
#[inline]
fn apply_threats(net: &Network, out: &mut [i16; THREAT_WIDTH], base: Base, add: &[u32], sub: &[u32]) {
    let mut t = 0;
    while t < THREAT_WIDTH {
        let mut tile: [i16; THREAT_TILE] = match base {
            Base::Zero => [0; THREAT_TILE],
            Base::From(s) => s[t..t + THREAT_TILE].try_into().unwrap(),
        };
        for &f in add {
            debug_assert!((f as usize) < THREAT_ROWS);
            let w = unsafe { &net.threat_weights.get_unchecked(f as usize)[t..t + THREAT_TILE] };
            for i in 0..THREAT_TILE {
                tile[i] = tile[i].wrapping_add(w[i] as i16);
            }
        }
        for &f in sub {
            debug_assert!((f as usize) < THREAT_ROWS);
            let w = unsafe { &net.threat_weights.get_unchecked(f as usize)[t..t + THREAT_TILE] };
            for i in 0..THREAT_TILE {
                tile[i] = tile[i].wrapping_sub(w[i] as i16);
            }
        }
        out[t..t + THREAT_TILE].copy_from_slice(&tile);
        t += THREAT_TILE;
    }
}

/// Ask for a line of memory ahead of its use.
#[inline(always)]
fn prefetch<T>(p: *const T) {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::x86_64::_mm_prefetch::<{ core::arch::x86_64::_MM_HINT_T0 }>(p.cast());
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        core::arch::asm!("prfm pldl1keep, [{0}]", in(reg) p, options(nostack, readonly, preserves_flags));
    }
}

/// Sort `deltas` into features of the view `persp` oriented by `flip`,
/// without branches: each feature is written to both lists and counted in
/// the one it belongs to. Both need room for all of `deltas`. The rows are
/// fetched from memory meanwhile: a few dozen scattered rows of a table of
/// many megabytes are mostly not in the nearer caches.
#[inline(always)]
fn sort_deltas(
    net: &Network,
    deltas: &[u32],
    persp: usize,
    flip: usize,
    added: &mut [u32],
    na: &mut usize,
    removed: &mut [u32],
    nr: &mut usize,
) {
    debug_assert!(*na + deltas.len() <= added.len() && *nr + deltas.len() <= removed.len());
    for &k in deltas {
        let (f, counts) = threats::feature(persp, flip, k);
        let add = k & ADDED != 0;
        let row = net.threat_weights.as_ptr().wrapping_add(f).cast::<i8>();
        for line in (0..THREAT_WIDTH).step_by(64) {
            prefetch(row.wrapping_add(line));
        }
        unsafe {
            *added.get_unchecked_mut(*na) = f as u32;
            *removed.get_unchecked_mut(*nr) = f as u32;
        }
        *na += (counts & add) as usize;
        *nr += (counts & !add) as usize;
    }
}

/// The last step of a threat accumulator fused with `activate` over the sum
/// of the piece and threat accumulators, in one pass: `t_out = t_src +
/// Σ rows(add) - Σ rows(sub)`, then the output sum over `pieces` plus
/// `t_out` (the first THREAT_WIDTH values). Each accumulator is exact, so
/// the saturating sum clamps to 0..=QA as the true sum would. `t_out` may
/// be `t_src` when there is nothing to add or remove.
///
/// Safety: `t_out` and `t_src` point to THREAT_WIDTH values each.
#[inline(always)]
unsafe fn threat_step_and_activate(
    net: &Network,
    pieces: &[i16; HIDDEN],
    t_out: *mut i16,
    t_src: *const i16,
    add: &[u32],
    sub: &[u32],
    weights: &[i16],
) -> i32 {
    debug_assert!(weights.len() == HIDDEN);
    let rows = net.threat_weights.as_ptr().cast::<i8>();
    #[cfg(target_feature = "avx2")]
    if THREAT_WIDTH % 64 == 0 && HIDDEN % 64 == 0 {
        return unsafe { avx2::threat_output_sum(weights.as_ptr(), pieces.as_ptr(), t_out, t_src, rows, add, sub) };
    }
    #[cfg(target_arch = "aarch64")]
    if THREAT_WIDTH % 16 == 0 {
        return unsafe { neon_threat_output_sum(weights, pieces, t_out, t_src, rows, add, sub) };
    }
    let mut x = *pieces;
    for i in 0..THREAT_WIDTH {
        let mut t = unsafe { *t_src.add(i) };
        for &f in add {
            t = t.wrapping_add(unsafe { *rows.add(f as usize * THREAT_WIDTH + i) } as i16);
        }
        for &f in sub {
            t = t.wrapping_sub(unsafe { *rows.add(f as usize * THREAT_WIDTH + i) } as i16);
        }
        unsafe { *t_out.add(i) = t };
        x[i] = pieces[i].saturating_add(t);
    }
    activate(&x, weights)
}

/// `threat_step_and_activate` on ARM, 16 values at a time.
#[cfg(target_arch = "aarch64")]
#[inline(always)]
unsafe fn neon_threat_output_sum(
    weights: &[i16],
    pieces: &[i16; HIDDEN],
    t_out: *mut i16,
    t_src: *const i16,
    rows: *const i8,
    add: &[u32],
    sub: &[u32],
) -> i32 {
    use core::arch::aarch64::*;
    unsafe {
        let zero = vdupq_n_s16(0);
        let qa = vdupq_n_s16(QA as i16);
        let (mut s0, mut s1, mut s2, mut s3) = (vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0));
        let mut i = 0;
        while i < HIDDEN {
            let mut v0 = vld1q_s16(pieces.as_ptr().add(i));
            let mut v1 = vld1q_s16(pieces.as_ptr().add(i + 8));
            if i < THREAT_WIDTH {
                let mut t0 = vld1q_s16(t_src.add(i));
                let mut t1 = vld1q_s16(t_src.add(i + 8));
                for &f in add {
                    let r = vld1q_s8(rows.add(f as usize * THREAT_WIDTH + i));
                    t0 = vaddw_s8(t0, vget_low_s8(r));
                    t1 = vaddw_high_s8(t1, r);
                }
                for &f in sub {
                    let r = vld1q_s8(rows.add(f as usize * THREAT_WIDTH + i));
                    t0 = vsubw_s8(t0, vget_low_s8(r));
                    t1 = vsubw_high_s8(t1, r);
                }
                vst1q_s16(t_out.add(i), t0);
                vst1q_s16(t_out.add(i + 8), t1);
                v0 = vqaddq_s16(v0, t0);
                v1 = vqaddq_s16(v1, t1);
            }
            let x0 = vminq_s16(vmaxq_s16(v0, zero), qa);
            let x1 = vminq_s16(vmaxq_s16(v1, zero), qa);
            let y0 = vmulq_s16(x0, vld1q_s16(weights.as_ptr().add(i)));
            let y1 = vmulq_s16(x1, vld1q_s16(weights.as_ptr().add(i + 8)));
            s0 = vmlal_s16(s0, vget_low_s16(y0), vget_low_s16(x0));
            s1 = vmlal_high_s16(s1, y0, x0);
            s2 = vmlal_s16(s2, vget_low_s16(y1), vget_low_s16(x1));
            s3 = vmlal_high_s16(s3, y1, x1);
            i += 16;
        }
        vaddvq_s32(vaddq_s32(vaddq_s32(s0, s1), vaddq_s32(s2, s3)))
    }
}

pub struct Accumulators {
    stack: Box<[Entry]>,
    cache: Box<[Cached]>,
    /// The network the cache was filled from.
    cache_net: *const Network,
    /// One entry per ply when the network has threat inputs, else none.
    threat: Box<[ThreatEntry]>,
    /// Scratch lists of threat features to add and remove.
    added: Box<[u32; SCRATCH]>,
    removed: Box<[u32; SCRATCH]>,
}

// The raw pointer is only compared, never dereferenced.
unsafe impl Send for Accumulators {}

#[inline(always)]
fn add_sub(out: &mut [i16; HIDDEN], src: &[i16; HIDDEN], a: &[i16; HIDDEN], s: &[i16; HIDDEN]) {
    for i in 0..HIDDEN {
        out[i] = src[i] + a[i] - s[i];
    }
}

#[inline(always)]
fn add_sub2(out: &mut [i16; HIDDEN], src: &[i16; HIDDEN], a: &[i16; HIDDEN], s1: &[i16; HIDDEN], s2: &[i16; HIDDEN]) {
    for i in 0..HIDDEN {
        out[i] = src[i] + a[i] - s1[i] - s2[i];
    }
}

#[inline(always)]
fn add2_sub2(
    out: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    a1: &[i16; HIDDEN],
    a2: &[i16; HIDDEN],
    s1: &[i16; HIDDEN],
    s2: &[i16; HIDDEN],
) {
    for i in 0..HIDDEN {
        out[i] = src[i] + a1[i] + a2[i] - s1[i] - s2[i];
    }
}

/// Bring the cached accumulator for this view's orientation in line with
/// `pos` and copy it out.
fn refresh(net: &Network, cache: &mut [Cached], out: &mut [i16; HIDDEN], pos: &Position, persp: usize) {
    let v = view(persp, pos.king_sq(persp));
    let c = &mut cache[v.slot(persp)];
    // A board has at most 32 pieces, so at most 32 are added and 32 removed.
    let (mut added, mut removed) = ([0usize; 32], [0usize; 32]);
    let (mut n_add, mut n_sub) = (0, 0);
    for colour in [WHITE, BLACK] {
        for pt in PAWN..=KING {
            let now = pos.pieces[pt] & pos.colors[colour];
            let was = c.pieces[pt] & c.colors[colour];
            let piece = colour * 6 + pt;
            let mut bits = now & !was;
            while bits != 0 {
                added[n_add] = feature(persp, v, piece, pop_lsb(&mut bits));
                n_add += 1;
            }
            let mut bits = was & !now;
            while bits != 0 {
                removed[n_sub] = feature(persp, v, piece, pop_lsb(&mut bits));
                n_sub += 1;
            }
        }
    }
    c.pieces = pos.pieces;
    c.colors = pos.colors;
    // A slice of the accumulator at a time, small enough to stay in
    // registers while every changed piece is added or removed: each value is
    // read and written once instead of once per piece.
    const TILE: usize = if HIDDEN % 128 == 0 {
        128
    } else if HIDDEN % 64 == 0 {
        64
    } else if HIDDEN % 32 == 0 {
        32
    } else {
        16
    };
    let mut t = 0;
    while t < HIDDEN {
        let mut tile: [i16; TILE] = c.vals[t..t + TILE].try_into().unwrap();
        for &f in &added[..n_add] {
            let w = &row(net, f)[t..t + TILE];
            for i in 0..TILE {
                tile[i] = tile[i].wrapping_add(w[i]);
            }
        }
        for &f in &removed[..n_sub] {
            let w = &row(net, f)[t..t + TILE];
            for i in 0..TILE {
                tile[i] = tile[i].wrapping_sub(w[i]);
            }
        }
        c.vals[t..t + TILE].copy_from_slice(&tile);
        out[t..t + TILE].copy_from_slice(&tile);
        t += TILE;
    }
}

/// The output layer on x86-64: clamping by saturation, and several sums so
/// that the multiply-adds do not wait on each other.
#[cfg(target_feature = "avx2")]
mod avx2 {
    use super::{HIDDEN, QA, THREAT_WIDTH};
    use core::arch::x86_64::*;

    #[inline(always)]
    pub unsafe fn load(p: *const i16) -> __m256i {
        unsafe { _mm256_loadu_si256(p.cast()) }
    }

    /// clamp(x, 0, QA) of two vectors in three instructions instead of
    /// four: packing to bytes saturates to 0..=255, and unpacking each half
    /// with zeros puts the lanes back in their original order.
    #[inline(always)]
    unsafe fn clamp2(a: __m256i, b: __m256i) -> (__m256i, __m256i) {
        const { assert!(QA == 255) };
        unsafe {
            let p = _mm256_packus_epi16(a, b);
            let zero = _mm256_setzero_si256();
            (_mm256_unpacklo_epi8(p, zero), _mm256_unpackhi_epi8(p, zero))
        }
    }

    /// `sum` plus x^2 * w summed in pairs, given y = x * w, which fits in 16
    /// bits because |w| <= 127.
    #[inline(always)]
    unsafe fn dot(sum: __m256i, y: __m256i, x: __m256i) -> __m256i {
        #[cfg(target_feature = "avxvnni")]
        unsafe {
            _mm256_dpwssd_avx_epi32(sum, y, x)
        }
        #[cfg(not(target_feature = "avxvnni"))]
        unsafe {
            _mm256_add_epi32(sum, _mm256_madd_epi16(y, x))
        }
    }

    #[inline(always)]
    unsafe fn term(sum: __m256i, x: __m256i, w: *const i16) -> __m256i {
        unsafe { dot(sum, _mm256_mullo_epi16(x, load(w)), x) }
    }

    /// Σ clamp(x, 0, QA)^2 * w over the accumulator whose 16 values at `i`
    /// are `acc(i)`, called once for each `i` in increasing order.
    #[inline(always)]
    pub unsafe fn output_sum(w: *const i16, mut acc: impl FnMut(usize) -> __m256i) -> i32 {
        unsafe {
            let mut s = [_mm256_setzero_si256(); 4];
            let mut i = 0;
            while i + 64 <= HIDDEN {
                let (x0, x1) = clamp2(acc(i), acc(i + 16));
                let (x2, x3) = clamp2(acc(i + 32), acc(i + 48));
                s[0] = term(s[0], x0, w.add(i));
                s[1] = term(s[1], x1, w.add(i + 16));
                s[2] = term(s[2], x2, w.add(i + 32));
                s[3] = term(s[3], x3, w.add(i + 48));
                i += 64;
            }
            if HIDDEN % 64 >= 32 {
                let (x0, x1) = clamp2(acc(i), acc(i + 16));
                s[0] = term(s[0], x0, w.add(i));
                s[1] = term(s[1], x1, w.add(i + 16));
                i += 32;
            }
            if HIDDEN % 32 == 16 {
                let x = _mm256_min_epi16(_mm256_max_epi16(acc(i), _mm256_setzero_si256()), _mm256_set1_epi16(QA as i16));
                s[2] = term(s[2], x, w.add(i));
            }
            let sum = _mm256_add_epi32(_mm256_add_epi32(s[0], s[1]), _mm256_add_epi32(s[2], s[3]));
            let s = _mm_add_epi32(_mm256_castsi256_si128(sum), _mm256_extracti128_si256::<1>(sum));
            let s = _mm_add_epi32(s, _mm_shuffle_epi32::<0b01_00_11_10>(s));
            let s = _mm_add_epi32(s, _mm_shuffle_epi32::<0b00_00_00_01>(s));
            _mm_cvtsi128_si32(s)
        }
    }

    /// `threat_step_and_activate` (see there) 64 values at a time; needs
    /// THREAT_WIDTH and HIDDEN to be multiples of 64.
    #[inline(always)]
    pub unsafe fn threat_output_sum(
        w: *const i16,
        p: *const i16,
        t_out: *mut i16,
        t_src: *const i16,
        rows: *const i8,
        add: &[u32],
        sub: &[u32],
    ) -> i32 {
        unsafe {
            let row = |f: u32, i: usize, k: usize| _mm256_cvtepi8_epi16(_mm_loadu_si128(rows.add(f as usize * THREAT_WIDTH + i + 16 * k).cast()));
            let mut s = [_mm256_setzero_si256(); 4];
            let mut i = 0;
            while i < HIDDEN {
                let mut v = [load(p.add(i)), load(p.add(i + 16)), load(p.add(i + 32)), load(p.add(i + 48))];
                if i < THREAT_WIDTH {
                    let mut t = [load(t_src.add(i)), load(t_src.add(i + 16)), load(t_src.add(i + 32)), load(t_src.add(i + 48))];
                    for &f in add {
                        for k in 0..4 {
                            t[k] = _mm256_add_epi16(t[k], row(f, i, k));
                        }
                    }
                    for &f in sub {
                        for k in 0..4 {
                            t[k] = _mm256_sub_epi16(t[k], row(f, i, k));
                        }
                    }
                    for k in 0..4 {
                        _mm256_storeu_si256(t_out.add(i + 16 * k).cast(), t[k]);
                        v[k] = _mm256_adds_epi16(v[k], t[k]);
                    }
                }
                let (x0, x1) = clamp2(v[0], v[1]);
                let (x2, x3) = clamp2(v[2], v[3]);
                s[0] = term(s[0], x0, w.add(i));
                s[1] = term(s[1], x1, w.add(i + 16));
                s[2] = term(s[2], x2, w.add(i + 32));
                s[3] = term(s[3], x3, w.add(i + 48));
                i += 64;
            }
            let sum = _mm256_add_epi32(_mm256_add_epi32(s[0], s[1]), _mm256_add_epi32(s[2], s[3]));
            let s = _mm_add_epi32(_mm256_castsi256_si128(sum), _mm256_extracti128_si256::<1>(sum));
            let s = _mm_add_epi32(s, _mm_shuffle_epi32::<0b01_00_11_10>(s));
            let s = _mm_add_epi32(s, _mm_shuffle_epi32::<0b00_00_00_01>(s));
            _mm_cvtsi128_si32(s)
        }
    }
}

/// Sum over one accumulator of clamp(x, 0, QA)^2 * weight. Every version
/// computes exactly the same integer, so the bench node count is the same
/// on every machine.
#[inline(always)]
fn activate(acc: &[i16; HIDDEN], weights: &[i16]) -> i32 {
    debug_assert!(weights.len() == HIDDEN);
    const { assert!(HIDDEN % 16 == 0) };
    #[cfg(target_feature = "avx2")]
    unsafe {
        avx2::output_sum(weights.as_ptr(), |i| avx2::load(acc.as_ptr().add(i)))
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        use core::arch::aarch64::*;
        let zero = vdupq_n_s16(0);
        let qa = vdupq_n_s16(QA as i16);
        let (mut s0, mut s1, mut s2, mut s3) = (vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0));
        let mut i = 0;
        while i < HIDDEN {
            let x0 = vminq_s16(vmaxq_s16(vld1q_s16(acc.as_ptr().add(i)), zero), qa);
            let x1 = vminq_s16(vmaxq_s16(vld1q_s16(acc.as_ptr().add(i + 8)), zero), qa);
            // x * w fits in 16 bits because |w| <= 127; the widening
            // multiply-add by x again gives x^2 * w exactly.
            let y0 = vmulq_s16(x0, vld1q_s16(weights.as_ptr().add(i)));
            let y1 = vmulq_s16(x1, vld1q_s16(weights.as_ptr().add(i + 8)));
            s0 = vmlal_s16(s0, vget_low_s16(y0), vget_low_s16(x0));
            s1 = vmlal_high_s16(s1, y0, x0);
            s2 = vmlal_s16(s2, vget_low_s16(y1), vget_low_s16(x1));
            s3 = vmlal_high_s16(s3, y1, x1);
            i += 16;
        }
        vaddvq_s32(vaddq_s32(vaddq_s32(s0, s1), vaddq_s32(s2, s3)))
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    {
        let mut sum = 0i32;
        for i in 0..HIDDEN {
            let x = (acc[i] as i32).clamp(0, QA);
            sum += x * weights[i] as i32 * x;
        }
        sum
    }
}

/// `out = src + Σadd - Σsub`, and over the result the same sum as `activate`
/// with `weights`: one pass over the accumulator instead of two. The integers
/// are those of `update` followed by `activate`, so the bench count is the
/// same.
#[inline(always)]
fn update_and_activate<const A: usize, const S: usize>(
    out: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    add: [&[i16; HIDDEN]; A],
    sub: [&[i16; HIDDEN]; S],
    weights: &[i16],
) -> i32 {
    debug_assert!(weights.len() == HIDDEN);
    const { assert!(HIDDEN % 16 == 0) };
    #[cfg(target_feature = "avx2")]
    unsafe {
        use core::arch::x86_64::*;
        avx2::output_sum(weights.as_ptr(), |i| {
            let mut v = avx2::load(src.as_ptr().add(i));
            for a in add {
                v = _mm256_add_epi16(v, avx2::load(a.as_ptr().add(i)));
            }
            for s in sub {
                v = _mm256_sub_epi16(v, avx2::load(s.as_ptr().add(i)));
            }
            _mm256_storeu_si256(out.as_mut_ptr().add(i).cast(), v);
            v
        })
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        use core::arch::aarch64::*;
        let zero = vdupq_n_s16(0);
        let qa = vdupq_n_s16(QA as i16);
        let (mut s0, mut s1, mut s2, mut s3) = (vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0));
        let mut i = 0;
        while i < HIDDEN {
            let mut v0 = vld1q_s16(src.as_ptr().add(i));
            let mut v1 = vld1q_s16(src.as_ptr().add(i + 8));
            for a in add {
                v0 = vaddq_s16(v0, vld1q_s16(a.as_ptr().add(i)));
                v1 = vaddq_s16(v1, vld1q_s16(a.as_ptr().add(i + 8)));
            }
            for s in sub {
                v0 = vsubq_s16(v0, vld1q_s16(s.as_ptr().add(i)));
                v1 = vsubq_s16(v1, vld1q_s16(s.as_ptr().add(i + 8)));
            }
            vst1q_s16(out.as_mut_ptr().add(i), v0);
            vst1q_s16(out.as_mut_ptr().add(i + 8), v1);
            let x0 = vminq_s16(vmaxq_s16(v0, zero), qa);
            let x1 = vminq_s16(vmaxq_s16(v1, zero), qa);
            let y0 = vmulq_s16(x0, vld1q_s16(weights.as_ptr().add(i)));
            let y1 = vmulq_s16(x1, vld1q_s16(weights.as_ptr().add(i + 8)));
            s0 = vmlal_s16(s0, vget_low_s16(y0), vget_low_s16(x0));
            s1 = vmlal_high_s16(s1, y0, x0);
            s2 = vmlal_s16(s2, vget_low_s16(y1), vget_low_s16(x1));
            s3 = vmlal_high_s16(s3, y1, x1);
            i += 16;
        }
        vaddvq_s32(vaddq_s32(vaddq_s32(s0, s1), vaddq_s32(s2, s3)))
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    {
        let mut sum = 0i32;
        for i in 0..HIDDEN {
            let mut v = src[i];
            for a in add {
                v += a[i];
            }
            for s in sub {
                v -= s[i];
            }
            out[i] = v;
            let x = (v as i32).clamp(0, QA);
            sum += x * weights[i] as i32 * x;
        }
        sum
    }
}

impl Accumulators {
    pub fn new() -> Accumulators {
        let empty = Entry {
            vals: [[0; HIDDEN]; 2],
            computed: [false; 2],
            refresh: [false; 2],
            n_add: 0,
            n_sub: 0,
            add: [(0, 0); 2],
            sub: [(0, 0); 2],
        };
        let blank = Cached { vals: [0; HIDDEN], pieces: [0; 6], colors: [0; 2] };
        let no_threats = ThreatEntry {
            vals: [[0; THREAT_WIDTH]; 2],
            add: [[0; MAX_DELTAS]; 2],
            sub: [[0; MAX_DELTAS]; 2],
            n_add: [0; 2],
            n_sub: [0; 2],
            flip: [0; 2],
            computed: [false; 2],
            mv: Move::NONE,
            captured: NO_PIECE,
            known: true,
        };
        Accumulators {
            stack: vec![empty; MAX_PLY + 8].into_boxed_slice(),
            cache: vec![blank; 4 * INPUT_BUCKETS].into_boxed_slice(),
            cache_net: std::ptr::null(),
            threat: vec![no_threats; if THREATS { MAX_PLY + 8 } else { 0 }].into_boxed_slice(),
            added: Box::new([0; SCRATCH]),
            removed: Box::new([0; SCRATCH]),
        }
    }

    /// Start a search: compute both views of the root position.
    pub fn reset(&mut self, net: &Network, pos: &Position) {
        if !std::ptr::eq(self.cache_net, net) {
            // An empty board has just the biases.
            for c in self.cache.iter_mut() {
                *c = Cached { vals: net.ft_bias, pieces: [0; 6], colors: [0; 2] };
            }
            self.cache_net = net;
        }
        let e = &mut self.stack[0];
        for persp in [WHITE, BLACK] {
            refresh(net, &mut self.cache, &mut e.vals[persp], pos, persp);
        }
        e.computed = [true; 2];
        e.refresh = [false; 2];
        if THREATS {
            let t = &mut self.threat[0];
            t.computed = [false; 2];
            t.known = true;
            (t.n_add, t.n_sub) = ([0; 2], [0; 2]);
            for persp in [WHITE, BLACK] {
                t.flip[persp] = view(persp, pos.king_sq(persp)).flip as u8;
            }
            for persp in [WHITE, BLACK] {
                self.threats_at(net, pos, 0, persp, None);
            }
        }
    }

    /// Record how `mv`, played in `prev`, changes the features. `ply` is the
    /// ply of the position after the move.
    #[inline]
    pub fn push(&mut self, ply: usize, prev: &Position, mv: Move) {
        let e = &mut self.stack[ply];
        e.computed = [false; 2];
        e.refresh = [false; 2];
        let us = prev.stm;
        let (from, to) = (mv.from(), mv.to());
        let piece = prev.piece_on(from);
        e.sub[0] = (piece as u8, from as u8);
        e.n_sub = 1;
        let placed = if mv.is_promo() { make_piece(us, mv.promo_type()) } else { piece as u8 };
        e.add[0] = (placed, to as u8);
        e.n_add = 1;
        if mv.is_en_passant() {
            e.sub[1] = (make_piece(us ^ 1, PAWN), (to ^ 8) as u8);
            e.n_sub = 2;
        } else if mv.is_capture() {
            e.sub[1] = (prev.piece_on(to) as u8, to as u8);
            e.n_sub = 2;
        } else if mv.is_castle() {
            let (rook_from, rook_to) = if mv.flag() == KING_CASTLE { (to + 1, to - 1) } else { (to - 2, to + 1) };
            let rook = make_piece(us, ROOK);
            e.sub[1] = (rook, rook_from as u8);
            e.add[1] = (rook, rook_to as u8);
            e.n_sub = 2;
            e.n_add = 2;
        }
        if piece % 6 == KING {
            e.refresh[us] = view(us, from) != view(us, to);
        }
        if THREATS {
            // Only the move: which threats it changes is worked out when a
            // position at or below this ply is evaluated (`threat_deltas`).
            let (before, after) = self.threat.split_at_mut(ply);
            let t = &mut after[0];
            t.flip = before[ply - 1].flip;
            if piece % 6 == KING {
                t.flip[us] = view(us, to).flip as u8;
            }
            t.mv = mv;
            t.captured = if mv.is_capture() { e.sub[1].0 } else { NO_PIECE };
            t.known = false;
            t.computed = [false; 2];
        }
    }

    /// A null move changes no features.
    #[inline]
    pub fn push_null(&mut self, ply: usize) {
        let e = &mut self.stack[ply];
        e.computed = [false; 2];
        e.refresh = [false; 2];
        e.n_add = 0;
        e.n_sub = 0;
        if THREATS {
            let (before, after) = self.threat.split_at_mut(ply);
            let t = &mut after[0];
            t.flip = before[ply - 1].flip;
            t.mv = Move::NONE;
            t.n_add = [0; 2];
            t.n_sub = [0; 2];
            t.known = true;
            t.computed = [false; 2];
        }
    }

    fn update(&mut self, net: &Network, ply: usize, persp: usize, v: View) {
        let (before, after) = self.stack.split_at_mut(ply);
        let (src, e) = (&before[ply - 1].vals[persp], &mut after[0]);
        let w = |(piece, sq): (u8, u8)| row(net, feature(persp, v, piece as usize, sq as usize));
        let out = &mut e.vals[persp];
        match (e.n_add, e.n_sub) {
            (1, 1) => add_sub(out, src, w(e.add[0]), w(e.sub[0])),
            (1, 2) => add_sub2(out, src, w(e.add[0]), w(e.sub[0]), w(e.sub[1])),
            (2, 2) => add2_sub2(out, src, w(e.add[0]), w(e.add[1]), w(e.sub[0]), w(e.sub[1])),
            _ => *out = *src,
        }
        e.computed[persp] = true;
    }

    /// The last step of `update`, fused with the output layer's sum over the
    /// result for `weights`.
    fn update_activate(&mut self, net: &Network, ply: usize, persp: usize, v: View, weights: &[i16]) -> i32 {
        let (before, after) = self.stack.split_at_mut(ply);
        let (src, e) = (&before[ply - 1].vals[persp], &mut after[0]);
        let w = |(piece, sq): (u8, u8)| row(net, feature(persp, v, piece as usize, sq as usize));
        let out = &mut e.vals[persp];
        let sum = match (e.n_add, e.n_sub) {
            (1, 1) => update_and_activate(out, src, [w(e.add[0])], [w(e.sub[0])], weights),
            (1, 2) => update_and_activate(out, src, [w(e.add[0])], [w(e.sub[0]), w(e.sub[1])], weights),
            (2, 2) => update_and_activate(out, src, [w(e.add[0]), w(e.add[1])], [w(e.sub[0]), w(e.sub[1])], weights),
            _ => update_and_activate::<0, 0>(out, src, [], [], weights),
        };
        e.computed[persp] = true;
        sum
    }

    /// Bring the piece accumulator of `persp` at `ply` up to date.
    fn pieces_at(&mut self, net: &Network, pos: &Position, ply: usize, persp: usize) {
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
            let v = view(persp, pos.king_sq(persp));
            for i in j + 1..=ply {
                self.update(net, i, persp, v);
            }
        } else {
            let e = &mut self.stack[ply];
            refresh(net, &mut self.cache, &mut e.vals[persp], pos, persp);
            e.computed[persp] = true;
        }
    }

    /// The nearest ancestor of `ply` whose threat accumulator for `persp` is
    /// computed, if the view's orientation stays the same on the way, so
    /// that `ply` can be reached from it step by step.
    fn threat_ancestor(&self, ply: usize, persp: usize) -> Option<usize> {
        let t = &self.threat;
        let mut j = ply;
        while j > 0 {
            if t[j].flip[persp] != t[j - 1].flip[persp] {
                return None;
            }
            j -= 1;
            if t[j].computed[persp] {
                return Some(j);
            }
        }
        None
    }

    /// Work out the threat features changed by the moves of plies `lowest`
    /// to `ply` that are not known yet, walking back from `pos`, the board
    /// at `ply`, and start fetching their rows.
    fn threat_deltas(&mut self, net: &Network, pos: &Position, ply: usize, lowest: usize) {
        let t = &mut self.threat;
        let Some(low) = (lowest..=ply).find(|&i| !t[i].known) else { return };
        let mut walk = threats::Walk::new(pos);
        let buf: &mut [u32; MAX_DELTAS] = (&mut self.added[..MAX_DELTAS]).try_into().unwrap();
        for e in t[low..=ply].iter_mut().rev() {
            // A null move moved nothing.
            if e.mv.is_none() {
                continue;
            }
            let mut n = 0;
            walk.undo(e.mv, e.captured as usize, buf, &mut n);
            if e.known {
                continue;
            }
            for persp in [WHITE, BLACK] {
                let (mut na, mut nr) = (0, 0);
                sort_deltas(net, &buf[..n], persp, e.flip[persp] as usize, &mut e.add[persp], &mut na, &mut e.sub[persp], &mut nr);
                (e.n_add[persp], e.n_sub[persp]) = (na as u8, nr as u8);
            }
            e.known = true;
        }
    }

    /// Bring the threat accumulator of `persp` up to date at the parent of
    /// `ply` from `ancestor` (see `threat_ancestor`), whose descendants'
    /// changes must be known, computing each ply on the way from its parent:
    /// their other children will need them too. The step to `ply` is left to
    /// `threat_step_and_activate`. Without an ancestor, `ply` itself is
    /// computed, from its board's full list.
    fn threats_at(&mut self, net: &Network, pos: &Position, ply: usize, persp: usize, ancestor: Option<usize>) {
        let t = &mut self.threat;
        match ancestor {
            Some(j) => {
                for i in j + 1..ply {
                    let (before, after) = t.split_at_mut(i);
                    let e = &mut after[0];
                    debug_assert!(e.known);
                    let (add, sub) = (&e.add[persp][..e.n_add[persp] as usize], &e.sub[persp][..e.n_sub[persp] as usize]);
                    apply_threats(net, &mut e.vals[persp], Base::From(&before[i - 1].vals[persp]), add, sub);
                    e.computed[persp] = true;
                }
            }
            None => {
                let mut keys = [0u32; MAX_THREATS];
                let n = threats::list(pos, &mut keys);
                for k in &mut keys[..n] {
                    *k |= ADDED;
                }
                let e = &mut t[ply];
                let (mut na, mut nr) = (0, 0);
                let (added, removed) = (&mut *self.added, &mut *self.removed);
                sort_deltas(net, &keys[..n], persp, e.flip[persp] as usize, &mut added[..], &mut na, &mut removed[..], &mut nr);
                apply_threats(net, &mut e.vals[persp], Base::Zero, &added[..na], &[]);
                e.computed[persp] = true;
            }
        }
    }

    /// `evaluate` for a network with threat inputs.
    fn evaluate_with_threats(&mut self, net: &Network, pos: &Position, ply: usize) -> i32 {
        let bucket = ((pos.occ().count_ones() as usize).saturating_sub(2) / 4).min(OUTPUT_BUCKETS - 1);
        let weights = &net.out_weights[bucket];
        // The threat changes first, so that their rows are on their way
        // while the piece accumulators are brought up to date.
        let need = [!self.threat[ply].computed[WHITE], !self.threat[ply].computed[BLACK]];
        let mut ancestor = [None; 2];
        let mut lowest = ply + 1;
        for persp in [WHITE, BLACK] {
            if need[persp] {
                ancestor[persp] = self.threat_ancestor(ply, persp);
                if let Some(j) = ancestor[persp] {
                    lowest = lowest.min(j + 1);
                }
            }
        }
        if lowest <= ply {
            self.threat_deltas(net, pos, ply, lowest);
        }
        for persp in [WHITE, BLACK] {
            if !self.stack[ply].computed[persp] {
                self.pieces_at(net, pos, ply, persp);
            }
        }
        let mut sum = 0;
        for persp in [WHITE, BLACK] {
            let half = if persp == pos.stm { &weights[..HIDDEN] } else { &weights[HIDDEN..] };
            // The step from the parent, if one is left, fused with the output.
            let step = need[persp] && ancestor[persp].is_some();
            if need[persp] {
                self.threats_at(net, pos, ply, persp, ancestor[persp]);
            }
            let (before, after) = self.threat.split_at_mut(ply);
            let e = &mut after[0];
            e.computed[persp] = true;
            let out = e.vals[persp].as_mut_ptr();
            sum += unsafe {
                if step {
                    let (add, sub) = (&e.add[persp][..e.n_add[persp] as usize], &e.sub[persp][..e.n_sub[persp] as usize]);
                    threat_step_and_activate(net, &self.stack[ply].vals[persp], out, before[ply - 1].vals[persp].as_ptr(), add, sub, half)
                } else {
                    threat_step_and_activate(net, &self.stack[ply].vals[persp], out, out, &[], &[], half)
                }
            };
        }
        let cp = net.unscale.divide((sum / QA + net.out_bias[bucket]) as i64 * SCALE);
        cp.clamp(-(MATE_IN_MAX as i64 - 1), MATE_IN_MAX as i64 - 1) as i32
    }

    /// Score of `pos`, which is the position at `ply`, for the side to move.
    pub fn evaluate(&mut self, net: &Network, pos: &Position, ply: usize) -> i32 {
        if THREATS {
            return self.evaluate_with_threats(net, pos, ply);
        }
        let bucket = ((pos.occ().count_ones() as usize).saturating_sub(2) / 4).min(OUTPUT_BUCKETS - 1);
        let weights = &net.out_weights[bucket];
        let mut sum = 0;
        for persp in [WHITE, BLACK] {
            // The side to move's view meets the first half of the output weights.
            let half = if persp == pos.stm { &weights[..HIDDEN] } else { &weights[HIDDEN..] };
            if self.stack[ply].computed[persp] {
                sum += activate(&self.stack[ply].vals[persp], half);
                continue;
            }
            // Walk back to the nearest computed ancestor; a refresh on the
            // way means updating step by step is not possible.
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
                let v = view(persp, pos.king_sq(persp));
                for i in j + 1..ply {
                    self.update(net, i, persp, v);
                }
                sum += self.update_activate(net, ply, persp, v, half);
            } else {
                let e = &mut self.stack[ply];
                refresh(net, &mut self.cache, &mut e.vals[persp], pos, persp);
                e.computed[persp] = true;
                sum += activate(&e.vals[persp], half);
            }
        }
        let cp = net.unscale.divide((sum / QA + net.out_bias[bucket]) as i64 * SCALE);
        // Never a score the search could mistake for a forced mate.
        cp.clamp(-(MATE_IN_MAX as i64 - 1), MATE_IN_MAX as i64 - 1) as i32
    }
}

/// Evaluate a position on its own, without any search state.
pub fn evaluate_fresh(net: &Network, pos: &Position) -> i32 {
    let mut acc = Accumulators::new();
    acc.reset(net, pos);
    acc.evaluate(net, pos, 0)
}

/// A network of small random weights, for testing the bookkeeping.
#[cfg(test)]
pub fn random_network(mut seed: u64) -> Box<Network> {
    let mut bytes = vec![0u8; HEADER + BODY];
    bytes[0..4].copy_from_slice(MAGIC);
    for (i, word) in [VERSION, HIDDEN as u32, INPUT_BUCKETS as u32, OUTPUT_BUCKETS as u32].iter().enumerate() {
        bytes[4 + 4 * i..8 + 4 * i].copy_from_slice(&word.to_le_bytes());
    }
    bytes[20..52].copy_from_slice(&KING_BUCKETS);
    bytes[52..56].copy_from_slice(&64u32.to_le_bytes());
    bytes[56..60].copy_from_slice(&THREAT_SET.to_le_bytes());
    bytes[60..64].copy_from_slice(&(if THREATS { THREAT_WIDTH as u32 } else { 0 }).to_le_bytes());
    // Output weights are kept small enough for any hidden size to pass the
    // overflow checks in `parse`.
    let inputs = INPUT_BUCKETS * 768 * HIDDEN + HIDDEN;
    let outputs = inputs..inputs + OUTPUT_BUCKETS * 2 * HIDDEN;
    let small = (16_000 / HIDDEN as u64).clamp(1, 63);
    for (i, pair) in bytes[HEADER..].chunks_exact_mut(2).enumerate() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let reach = if outputs.contains(&i) { small } else { 63 };
        pair.copy_from_slice(&((seed % (2 * reach + 1)) as i16 - reach as i16).to_le_bytes());
    }
    parse(&bytes).unwrap()
}

#[cfg(test)]
mod activate_tests {
    use super::*;

    /// Every vector version of the output layer gives the integer of the
    /// plain formula, for any accumulator and any weights a network may have.
    #[test]
    fn activate_matches_formula() {
        #[repr(align(64))]
        struct Aligned([i16; HIDDEN]);
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let edges = [i16::MIN, -1, 0, 1, 127, 254, 255, 256, i16::MAX];
        let mut acc = Aligned([0; HIDDEN]);
        let mut weights = vec![0i16; HIDDEN];
        for round in 0..300 {
            for i in 0..HIDDEN {
                let r = next();
                acc.0[i] = if r % 4 == 0 { edges[(r >> 8) as usize % edges.len()] } else { ((r >> 16) % 400) as i16 - 100 };
                weights[i] = match r % 64 {
                    0 => 127,
                    1 => -127,
                    _ => ((r >> 32) % 129) as i16 - 64,
                };
            }
            let expected: i64 = (0..HIDDEN)
                .map(|i| {
                    let x = (acc.0[i] as i64).clamp(0, QA as i64);
                    x * x * weights[i] as i64
                })
                .sum();
            assert_eq!(activate(&acc.0, &weights) as i64, expected, "round {round}");
        }
    }

    /// The fused update gives the accumulator of the plain update and the
    /// output sum of `activate` over it, for every move shape.
    #[test]
    fn update_and_activate_matches_update_then_activate() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut row = || -> Box<[i16; HIDDEN]> {
            let mut r = Box::new([0i16; HIDDEN]);
            r.iter_mut().for_each(|x| *x = (next() % 401) as i16 - 200);
            r
        };
        let (src, a1, a2, s1, s2) = (row(), row(), row(), row(), row());
        let weights: Vec<i16> = row().iter().map(|w| w % 128).collect();
        let check = |out: &[i16; HIDDEN], sum: i32, adds: &[&[i16; HIDDEN]], subs: &[&[i16; HIDDEN]]| {
            let mut plain = *src;
            for i in 0..HIDDEN {
                plain[i] += adds.iter().map(|a| a[i]).sum::<i16>() - subs.iter().map(|s| s[i]).sum::<i16>();
            }
            assert!(out == &plain);
            assert_eq!(sum, activate(&plain, &weights));
        };
        let mut out = [0i16; HIDDEN];
        let sum = update_and_activate(&mut out, &src, [&*a1], [&*s1], &weights);
        check(&out, sum, &[&*a1], &[&*s1]);
        let sum = update_and_activate(&mut out, &src, [&*a1], [&*s1, &*s2], &weights);
        check(&out, sum, &[&*a1], &[&*s1, &*s2]);
        let sum = update_and_activate(&mut out, &src, [&*a1, &*a2], [&*s1, &*s2], &weights);
        check(&out, sum, &[&*a1, &*a2], &[&*s1, &*s2]);
        let sum = update_and_activate::<0, 0>(&mut out, &src, [], [], &weights);
        check(&out, sum, &[], &[]);
    }
}

#[cfg(test)]
mod divisor_tests {
    use super::Divisor;

    #[test]
    fn divisor_matches_division() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for qb in (1..=1024u64).chain([1 << 18].map(|d| d / 255)) {
            let d = 255 * qb;
            let divisor = Divisor::new(d);
            let edge = (1i64 << 46) - 1;
            for n in [0, 1, -1, d as i64, -(d as i64), d as i64 - 1, d as i64 + 1, edge, -edge] {
                assert_eq!(divisor.divide(n), n / d as i64, "{n} / {d}");
            }
            for _ in 0..200 {
                let n = (next() >> 18) as i64 - (1 << 45);
                assert_eq!(divisor.divide(n), n / d as i64, "{n} / {d}");
                let small = (next() % (4 * d)) as i64 - 2 * d as i64;
                assert_eq!(divisor.divide(small), small / d as i64, "{small} / {d}");
            }
        }
    }
}
