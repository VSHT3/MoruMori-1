//! Neural network evaluation.
//!
//! The network sees the board twice, once from each side's point of view.
//! Each view is a set of (piece, square) features, horizontally mirrored so
//! that the viewer's king is always on files a-d, and selected by which
//! bucket the viewer's king stands in. The features of a view are summed
//! into an "accumulator" of `HIDDEN` numbers, which changes by only a few
//! additions and subtractions per move. In a network of format version 2 a
//! single output layer, chosen by how many pieces remain, turns the two
//! accumulators into a score. Version 3 puts two small hidden layers in
//! between (`L1` and `L2` wide, also chosen by piece count): the clamped
//! accumulators, multiplied half by half (`PAIRWISE`) or squared, become
//! 8-bit inputs of the first, whose many zeros are skipped.
//!
//! Accumulators live on a stack indexed by search ply and are brought up to
//! date lazily: a node that never asks for an evaluation never pays for one.
//! When a king move changes a view's orientation the accumulator cannot be
//! updated step by step; it is rebuilt from a cache holding, for every
//! orientation, the last accumulator computed and the board it belongs to,
//! so that only the pieces that differ have to be added or removed.

use crate::position::Position;
use crate::types::*;
use std::sync::atomic::{AtomicPtr, Ordering::Relaxed};

// HIDDEN, INPUT_BUCKETS, OUTPUT_BUCKETS, KING_BUCKETS, L1, L2 and PAIRWISE:
// the shape of the network this binary is built for, read from the network
// file by build.rs.
include!(concat!(env!("OUT_DIR"), "/arch.rs"));

/// Accumulator values are stored in 255ths.
const QA: i32 = 255;
const SCALE: i64 = 400;

const MAGIC: &[u8; 4] = b"MGNA";
const VERSION: u32 = if HEAD { 3 } else { 2 };
const HEADER: usize = 64;

/// Whether hidden layers follow the accumulators (format version 3).
const HEAD: bool = L1 > 0;
/// Inputs of the first hidden layer from each side.
const SIDE_IN: usize = if PAIRWISE { HIDDEN / 2 } else { HIDDEN };
/// Hidden-layer activations are integers from 0 to this, standing for 0 to 1.
const ACT: i32 = 127;
/// The first layer's sums are in 128ths of an activation unit (its weights
/// are stored in 128ths), the second layer's in 2^17ths (the trainer chooses
/// the scale of its weights so).
const L1_SHIFT: i32 = 7;
const L2_SHIFT: i32 = 17;
/// Scale of the weights of the output layer after the hidden layers.
const L3_SCALE: i64 = 256;

#[repr(C, align(64))]
pub struct Network {
    ft_weights: [[i16; HIDDEN]; INPUT_BUCKETS * 768],
    ft_bias: [i16; HIDDEN],
    /// At most 127 in magnitude, in `qb`-ths. Unused with hidden layers.
    out_weights: [[i16; 2 * HIDDEN]; OUTPUT_BUCKETS],
    out_bias: [i32; OUTPUT_BUCKETS],
    /// Scale of the output weights, chosen by the trainer to use their full range.
    qb: i32,
    /// For dividing by `QA * qb` with a multiplication (see `Divisor`).
    unscale: Divisor,
    /// The hidden layers, one set per output bucket. The first layer's
    /// weights are held by groups of four inputs: those of inputs 4c..4c+4
    /// for output j start at 4 * L1 * c + 4 * j, so that one group of
    /// inputs meets one contiguous block of weights. The second layer's by
    /// pairs of inputs: input j, output k at L2 * (j & !1) + 2 * k + (j & 1),
    /// so that a pair of inputs meets one contiguous row of 16-bit pairs.
    l1_weights: [[i8; 2 * SIDE_IN * L1]; OUTPUT_BUCKETS],
    l1_bias: [[i32; L1]; OUTPUT_BUCKETS],
    l2_weights: [[i16; L1 * L2]; OUTPUT_BUCKETS],
    l2_bias: [[i32; L2]; OUTPUT_BUCKETS],
    /// 16-bit values, held in 32 bits.
    l3_weights: [[i32; L2]; OUTPUT_BUCKETS],
    l3_bias: [i32; OUTPUT_BUCKETS],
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

/// Bytes of weights in a network file.
const BODY: usize = if HEAD {
    2 * (INPUT_BUCKETS * 768 * HIDDEN + HIDDEN)
        + OUTPUT_BUCKETS * (2 * SIDE_IN * L1 + 4 * L1 + 2 * L2 * L1 + 4 * L2 + 2 * L2 + 4)
} else {
    2 * (INPUT_BUCKETS * 768 * HIDDEN + HIDDEN + OUTPUT_BUCKETS * 2 * HIDDEN) + 4 * OUTPUT_BUCKETS
};

static NETWORK: AtomicPtr<Network> = AtomicPtr::new(std::ptr::null_mut());

#[cfg(embedded_net)]
static EMBEDDED: &[u8] = include_bytes!(env!("MORUMORI_BUNDLED_NET"));

/// The active network, if one is loaded.
#[inline(always)]
pub fn network() -> Option<&'static Network> {
    unsafe { NETWORK.load(Relaxed).as_ref() }
}

/// Little-endian numbers read one after another.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> [u8; N] {
        let (head, rest) = self.0.split_at(N);
        self.0 = rest;
        head.try_into().unwrap()
    }
    fn i8(&mut self) -> i8 {
        i8::from_le_bytes(self.take())
    }
    fn i16(&mut self) -> i16 {
        i16::from_le_bytes(self.take())
    }
    fn i32(&mut self) -> i32 {
        i32::from_le_bytes(self.take())
    }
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
    let head = (word(13) as usize & 0xFFFF, word(13) as usize >> 16, word(14) & 1 == 1);
    if HEAD && head != (L1, L2, PAIRWISE) {
        return Err(format!("network hidden layers {head:?} do not match this build ({L1}, {L2}, {PAIRWISE})"));
    }
    let qb = word(12) as i32;
    if !HEAD && !(1..=1024).contains(&qb) {
        return Err(format!("network output scale {qb} out of range"));
    }
    let body = &bytes[HEADER..];
    if body.len() != BODY {
        return Err(format!("network file holds {} bytes of weights, expected {BODY}", body.len()));
    }
    // The struct is plain integer arrays; what the file does not fill stays zero.
    let layout = std::alloc::Layout::new::<Network>();
    let mut net = unsafe {
        let p = std::alloc::alloc_zeroed(layout) as *mut Network;
        if p.is_null() {
            std::alloc::handle_alloc_error(layout);
        }
        Box::from_raw(p)
    };
    let mut r = Reader(body);
    net.ft_weights.iter_mut().flatten().for_each(|d| *d = r.i16());
    net.ft_bias.iter_mut().for_each(|d| *d = r.i16());
    // The evaluation adds up 16- and 32-bit numbers without checking, so a
    // file is only accepted if no position can make them overflow: at most
    // 32 pieces add their weights to an accumulator, every activation of
    // the accumulators is at most QA, and every hidden one at most ACT.
    let largest = |values: &[i16]| values.iter().map(|w| w.unsigned_abs() as u64).max().unwrap_or(0);
    let input = net.ft_weights.iter().map(|row| largest(row)).max().unwrap_or(0);
    if 32 * input + largest(&net.ft_bias) > i16::MAX as u64 {
        return Err("network input weights could overflow an accumulator".into());
    }
    if HEAD {
        let fits = |weights: u64, bias: i32, most: u64| most * weights + bias.unsigned_abs() as u64 <= i32::MAX as u64;
        let square = (ACT * ACT) as u64;
        let mut l1_sums = [[0u64; L1]; OUTPUT_BUCKETS];
        for b in 0..OUTPUT_BUCKETS {
            for j in 0..L1 {
                for i in 0..2 * SIDE_IN {
                    let w = r.i8();
                    // The vector code adds two products of 8 bits in 16.
                    if w == i8::MIN {
                        return Err("network hidden-layer weight out of range".into());
                    }
                    l1_sums[b][j] += w.unsigned_abs() as u64;
                    net.l1_weights[b][4 * L1 * (i / 4) + 4 * j + i % 4] = w;
                }
            }
        }
        for b in 0..OUTPUT_BUCKETS {
            for j in 0..L1 {
                net.l1_bias[b][j] = r.i32();
                if !fits(l1_sums[b][j], net.l1_bias[b][j], ACT as u64) {
                    return Err("network first hidden layer could overflow".into());
                }
            }
        }
        for b in 0..OUTPUT_BUCKETS {
            for k in 0..L2 {
                for j in 0..L1 {
                    net.l2_weights[b][L2 * (j & !1) + 2 * k + (j & 1)] = r.i16();
                }
            }
        }
        for b in 0..OUTPUT_BUCKETS {
            for k in 0..L2 {
                net.l2_bias[b][k] = r.i32();
                let weights = (0..L1).map(|j| net.l2_weights[b][L2 * (j & !1) + 2 * k + (j & 1)].unsigned_abs() as u64).sum();
                if !fits(weights, net.l2_bias[b][k], square) {
                    return Err("network second hidden layer could overflow".into());
                }
            }
        }
        net.l3_weights.iter_mut().flatten().for_each(|d| *d = r.i16() as i32);
        for b in 0..OUTPUT_BUCKETS {
            net.l3_bias[b] = r.i32();
            let weights = net.l3_weights[b].iter().map(|w| w.unsigned_abs() as u64).sum();
            if !fits(weights, net.l3_bias[b], square) {
                return Err("network output layer could overflow".into());
            }
        }
        return Ok(net);
    }
    net.out_weights.iter_mut().flatten().for_each(|d| *d = r.i16());
    net.out_bias.iter_mut().for_each(|d| *d = r.i32());
    net.qb = qb;
    net.unscale = Divisor::new((QA * qb) as u64);
    if net.out_weights.iter().flatten().any(|w| w.unsigned_abs() > 127) {
        return Err("network output weight out of range".into());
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

pub struct Accumulators {
    stack: Box<[Entry]>,
    cache: Box<[Cached]>,
    /// The network the cache was filled from.
    cache_net: *const Network,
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
    use super::{HIDDEN, L1, L2, QA};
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

    /// One side's inputs of the first hidden layer, `transform_scalar`'s
    /// bytes, from the accumulator whose 16 values at `i` are `acc(i)`
    /// (each `i` asked for once).
    #[inline(always)]
    pub unsafe fn transform(out: *mut u8, mut acc: impl FnMut(usize) -> __m256i) {
        use super::{PAIRWISE, SIDE_IN};
        unsafe {
            let zero = _mm256_setzero_si256();
            let qa = _mm256_set1_epi16(QA as i16);
            let clamp = |v| _mm256_min_epi16(_mm256_max_epi16(v, zero), qa);
            let mut i = 0;
            while i < SIDE_IN {
                let (a0, a1) = (clamp(acc(i)), clamp(acc(i + 16)));
                let (b0, b1) =
                    if PAIRWISE { (clamp(acc(i + HIDDEN / 2)), clamp(acc(i + HIDDEN / 2 + 16))) } else { (a0, a1) };
                // At most 255 * 255 + 256, which fits 16 bits unsigned; the
                // 256 rounds the division to nearest.
                let half = _mm256_set1_epi16(256);
                let p0 = _mm256_srli_epi16::<9>(_mm256_add_epi16(_mm256_mullo_epi16(a0, b0), half));
                let p1 = _mm256_srli_epi16::<9>(_mm256_add_epi16(_mm256_mullo_epi16(a1, b1), half));
                // Packing interleaves the 128-bit halves; put them back in order.
                let bytes = _mm256_permute4x64_epi64::<0b11_01_10_00>(_mm256_packus_epi16(p0, p1));
                _mm256_storeu_si256(out.add(i).cast(), bytes);
                i += 32;
            }
        }
    }

    /// `sum` plus, in each 32-bit lane, the dot product of four unsigned
    /// bytes of `u` with four signed bytes of `s`. Exact: the bytes of `u`
    /// are at most 127 and those of `s` above -128, so the pairs summed in 16
    /// bits on the way stay below 2^15.
    #[inline(always)]
    unsafe fn dpbusd(sum: __m256i, u: __m256i, s: __m256i) -> __m256i {
        #[cfg(target_feature = "avxvnni")]
        unsafe {
            _mm256_dpbusd_avx_epi32(sum, u, s)
        }
        #[cfg(not(target_feature = "avxvnni"))]
        unsafe {
            _mm256_add_epi32(sum, _mm256_madd_epi16(_mm256_maddubs_epi16(u, s), _mm256_set1_epi16(1)))
        }
    }

    /// For each 8-bit mask, the positions of its set bits, in order.
    static SET_BITS: [[u16; 8]; 256] = {
        let mut t = [[0u16; 8]; 256];
        let mut m = 0;
        while m < 256 {
            let (mut bit, mut n) = (0, 0);
            while bit < 8 {
                if m >> bit & 1 == 1 {
                    t[m][n] = bit as u16;
                    n += 1;
                }
                bit += 1;
            }
            m += 1;
        }
        t
    };

    /// `layer1_scalar`, visiting only the groups of four inputs that are
    /// not all zero.
    #[inline(always)]
    pub unsafe fn layer1(weights: *const i8, bias: &[i32; L1], x: *const u8) -> [i32; L1] {
        use super::{ACT, L1_SHIFT, SIDE_IN};
        const GROUPS: usize = 2 * SIDE_IN / 4;
        unsafe {
            let zero = _mm256_setzero_si256();
            // First the list of groups that are not all zero, without a
            // branch: each block of eight groups writes its eight candidates
            // and advances by the number that are real.
            let mut live = [0u16; GROUPS + 8];
            let mut count = 0;
            let mut base = _mm_setzero_si128();
            for block in 0..GROUPS / 8 {
                let v = _mm256_loadu_si256(x.add(32 * block).cast());
                // Bytes are at most 127, so a group is positive as a 32-bit
                // number exactly when one of its bytes is not zero.
                let mask = _mm256_movemask_ps(_mm256_castsi256_ps(_mm256_cmpgt_epi32(v, zero))) as usize;
                let found = _mm_loadu_si128(SET_BITS.as_ptr().add(mask).cast());
                _mm_storeu_si128(live.as_mut_ptr().add(count).cast(), _mm_add_epi16(base, found));
                count += mask.count_ones() as usize;
                base = _mm_add_epi16(base, _mm_set1_epi16(8));
            }
            // Two sets of sums taking turns, so that each multiply-add does
            // not wait for the one before.
            let mut sums = [[zero; L1 / 8]; 2];
            let add = |sums: &mut [__m256i; L1 / 8], c: usize| {
                let group = _mm256_set1_epi32(x.add(4 * c).cast::<i32>().read_unaligned());
                let w = weights.add(4 * L1 * c);
                for (r, sum) in sums.iter_mut().enumerate() {
                    *sum = dpbusd(*sum, group, _mm256_loadu_si256(w.add(32 * r).cast()));
                }
            };
            let mut i = 0;
            while i + 2 <= count {
                add(&mut sums[0], live[i] as usize);
                add(&mut sums[1], live[i + 1] as usize);
                i += 2;
            }
            if i < count {
                add(&mut sums[0], live[i] as usize);
            }
            let mut out = [0i32; L1];
            for r in 0..L1 / 8 {
                let s = _mm256_add_epi32(sums[0][r], sums[1][r]);
                let s = _mm256_add_epi32(s, _mm256_loadu_si256(bias.as_ptr().add(8 * r).cast()));
                let y = _mm256_srai_epi32::<L1_SHIFT>(s);
                let y = _mm256_min_epi32(_mm256_max_epi32(y, zero), _mm256_set1_epi32(ACT));
                // y < 2^7: squaring the low 16 bits of each lane is exact.
                _mm256_storeu_si256(out.as_mut_ptr().add(8 * r).cast(), _mm256_mullo_epi16(y, y));
            }
            out
        }
    }

    /// `layers23_scalar`.
    #[inline(always)]
    pub unsafe fn layers23(z1: &[i32; L1], w2: &[i16; L1 * L2], b2: &[i32; L2], w3: &[i32; L2], b3: i32) -> i32 {
        use super::{ACT, L2_SHIFT};
        unsafe {
            let mut s: [__m256i; L2 / 8] = std::array::from_fn(|r| _mm256_loadu_si256(b2.as_ptr().add(8 * r).cast()));
            for p in 0..L1 / 2 {
                // Both activations are below 2^15: one pair of 16-bit values.
                let pair = _mm256_set1_epi32(z1[2 * p] | z1[2 * p + 1] << 16);
                let w = w2.as_ptr().add(2 * L2 * p);
                for (r, sum) in s.iter_mut().enumerate() {
                    *sum = _mm256_add_epi32(*sum, _mm256_madd_epi16(pair, _mm256_loadu_si256(w.add(16 * r).cast())));
                }
            }
            let zero = _mm256_setzero_si256();
            let mut out = zero;
            for (r, sum) in s.iter().enumerate() {
                let y = _mm256_srai_epi32::<L2_SHIFT>(*sum);
                let y = _mm256_min_epi32(_mm256_max_epi32(y, zero), _mm256_set1_epi32(ACT));
                // y^2 below 2^15 in the low half of each lane, zero in the
                // high half; a weight in the low half of its lane.
                let z = _mm256_mullo_epi16(y, y);
                out = _mm256_add_epi32(out, _mm256_madd_epi16(z, _mm256_loadu_si256(w3.as_ptr().add(8 * r).cast())));
            }
            let o = _mm_add_epi32(_mm256_castsi256_si128(out), _mm256_extracti128_si256::<1>(out));
            let o = _mm_add_epi32(o, _mm_shuffle_epi32::<0b01_00_11_10>(o));
            let o = _mm_add_epi32(o, _mm_shuffle_epi32::<0b00_00_00_01>(o));
            _mm_cvtsi128_si32(o) + b3
        }
    }
}

/// The inputs of the first hidden layer: the side to move's, then the other's.
#[repr(C, align(32))]
struct Inputs([[u8; SIDE_IN]; 2]);

/// One side's inputs of the first hidden layer: the accumulator clamped to
/// 0..=QA, its first half times its second (or each value squared), / 512
/// rounded to nearest, which is at most 127.
#[cfg_attr(target_feature = "avx2", allow(dead_code))]
fn transform_scalar(acc: &[i16; HIDDEN], out: &mut [u8; SIDE_IN]) {
    for i in 0..SIDE_IN {
        let a = (acc[i] as i32).clamp(0, QA);
        let b = if PAIRWISE { (acc[i + HIDDEN / 2] as i32).clamp(0, QA) } else { a };
        out[i] = ((a * b + 256) >> 9) as u8;
    }
}

#[inline(always)]
fn transform(acc: &[i16; HIDDEN], out: &mut [u8; SIDE_IN]) {
    #[cfg(target_feature = "avx2")]
    unsafe {
        avx2::transform(out.as_mut_ptr(), |i| avx2::load(acc.as_ptr().add(i)))
    }
    #[cfg(not(target_feature = "avx2"))]
    transform_scalar(acc, out)
}

/// `out = src + Σadd - Σsub`, and `transform` of the result into `x`, in one
/// pass over the accumulator.
#[inline(always)]
fn update_and_transform<const A: usize, const S: usize>(
    out: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    add: [&[i16; HIDDEN]; A],
    sub: [&[i16; HIDDEN]; S],
    x: &mut [u8; SIDE_IN],
) {
    #[cfg(target_feature = "avx2")]
    unsafe {
        use core::arch::x86_64::*;
        avx2::transform(x.as_mut_ptr(), |i| {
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
    #[cfg(not(target_feature = "avx2"))]
    {
        for i in 0..HIDDEN {
            let mut v = src[i];
            for a in add {
                v += a[i];
            }
            for s in sub {
                v -= s[i];
            }
            out[i] = v;
        }
        transform_scalar(out, x)
    }
}

/// The first hidden layer: clamp(Σ x * weight + bias >> L1_SHIFT, 0, ACT),
/// squared. Weights in groups of four inputs (see `Network`).
#[cfg_attr(target_feature = "avx2", allow(dead_code))]
fn layer1_scalar(weights: &[i8; 2 * SIDE_IN * L1], bias: &[i32; L1], x: &Inputs) -> [i32; L1] {
    let x = x.0.as_flattened();
    let mut s = *bias;
    for c in 0..2 * SIDE_IN / 4 {
        for (j, sum) in s.iter_mut().enumerate() {
            for b in 0..4 {
                *sum += x[4 * c + b] as i32 * weights[4 * L1 * c + 4 * j + b] as i32;
            }
        }
    }
    s.map(|v| {
        let y = (v >> L1_SHIFT).clamp(0, ACT);
        y * y
    })
}

#[inline(always)]
fn layer1(weights: &[i8; 2 * SIDE_IN * L1], bias: &[i32; L1], x: &Inputs) -> [i32; L1] {
    #[cfg(target_feature = "avx2")]
    unsafe {
        avx2::layer1(weights.as_ptr(), bias, x.0.as_ptr().cast())
    }
    #[cfg(not(target_feature = "avx2"))]
    layer1_scalar(weights, bias, x)
}

/// The second hidden layer, clamp(Σ z1 * weight + bias >> L2_SHIFT, 0, ACT)
/// squared, and the output layer over it: the output sum, in
/// (ACT^2 * L3_SCALE)-ths of the score in units of SCALE.
#[cfg_attr(target_feature = "avx2", allow(dead_code))]
fn layers23_scalar(z1: &[i32; L1], w2: &[i16; L1 * L2], b2: &[i32; L2], w3: &[i32; L2], b3: i32) -> i32 {
    let mut out = b3;
    for k in 0..L2 {
        let mut s = b2[k];
        for j in 0..L1 {
            s += z1[j] * w2[L2 * (j & !1) + 2 * k + (j & 1)] as i32;
        }
        let y = (s >> L2_SHIFT).clamp(0, ACT);
        out += y * y * w3[k];
    }
    out
}

/// Score in centipawns from the inputs of the first hidden layer.
#[inline(always)]
fn head(net: &Network, bucket: usize, x: &Inputs) -> i64 {
    let z1 = layer1(&net.l1_weights[bucket], &net.l1_bias[bucket], x);
    let (w2, b2, w3, b3) = (&net.l2_weights[bucket], &net.l2_bias[bucket], &net.l3_weights[bucket], net.l3_bias[bucket]);
    #[cfg(target_feature = "avx2")]
    let out = unsafe { avx2::layers23(&z1, w2, b2, w3, b3) };
    #[cfg(not(target_feature = "avx2"))]
    let out = layers23_scalar(&z1, w2, b2, w3, b3);
    out as i64 * SCALE / ((ACT * ACT) as i64 * L3_SCALE)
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
        Accumulators {
            stack: vec![empty; MAX_PLY + 8].into_boxed_slice(),
            cache: vec![blank; 4 * INPUT_BUCKETS].into_boxed_slice(),
            cache_net: std::ptr::null(),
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
    }

    /// A null move changes no features.
    #[inline]
    pub fn push_null(&mut self, ply: usize) {
        let e = &mut self.stack[ply];
        e.computed = [false; 2];
        e.refresh = [false; 2];
        e.n_add = 0;
        e.n_sub = 0;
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

    /// The last step of `update`, fused with `transform` of the result.
    fn update_transform(&mut self, net: &Network, ply: usize, persp: usize, v: View, x: &mut [u8; SIDE_IN]) {
        let (before, after) = self.stack.split_at_mut(ply);
        let (src, e) = (&before[ply - 1].vals[persp], &mut after[0]);
        let w = |(piece, sq): (u8, u8)| row(net, feature(persp, v, piece as usize, sq as usize));
        let out = &mut e.vals[persp];
        match (e.n_add, e.n_sub) {
            (1, 1) => update_and_transform(out, src, [w(e.add[0])], [w(e.sub[0])], x),
            (1, 2) => update_and_transform(out, src, [w(e.add[0])], [w(e.sub[0]), w(e.sub[1])], x),
            (2, 2) => update_and_transform(out, src, [w(e.add[0]), w(e.add[1])], [w(e.sub[0]), w(e.sub[1])], x),
            _ => update_and_transform::<0, 0>(out, src, [], [], x),
        }
        e.computed[persp] = true;
    }

    /// The nearest ancestor of `ply` whose accumulator for `persp` is
    /// computed, or None if a refresh on the way means updating step by
    /// step is not possible. `ply` itself is not computed.
    #[inline(always)]
    fn ancestor(&self, ply: usize, persp: usize) -> Option<usize> {
        let mut j = ply;
        loop {
            if self.stack[j].refresh[persp] {
                return None;
            }
            j -= 1;
            if self.stack[j].computed[persp] {
                return Some(j);
            }
        }
    }

    /// Score of `pos`, which is the position at `ply`, for the side to move.
    pub fn evaluate(&mut self, net: &Network, pos: &Position, ply: usize) -> i32 {
        let bucket = ((pos.occ().count_ones() as usize).saturating_sub(2) / 4).min(OUTPUT_BUCKETS - 1);
        let cp = if HEAD { self.evaluate_head(net, pos, ply, bucket) } else { self.evaluate_single(net, pos, ply, bucket) };
        // Never a score the search could mistake for a forced mate.
        cp.clamp(-(MATE_IN_MAX as i64 - 1), MATE_IN_MAX as i64 - 1) as i32
    }

    #[inline(always)]
    fn evaluate_single(&mut self, net: &Network, pos: &Position, ply: usize, bucket: usize) -> i64 {
        let weights = &net.out_weights[bucket];
        let mut sum = 0;
        for persp in [WHITE, BLACK] {
            // The side to move's view meets the first half of the output weights.
            let half = if persp == pos.stm { &weights[..HIDDEN] } else { &weights[HIDDEN..] };
            if self.stack[ply].computed[persp] {
                sum += activate(&self.stack[ply].vals[persp], half);
                continue;
            }
            if let Some(j) = self.ancestor(ply, persp) {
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
        net.unscale.divide((sum / QA + net.out_bias[bucket]) as i64 * SCALE)
    }

    #[inline(always)]
    fn evaluate_head(&mut self, net: &Network, pos: &Position, ply: usize, bucket: usize) -> i64 {
        let mut x = Inputs([[0; SIDE_IN]; 2]);
        for persp in [WHITE, BLACK] {
            let half = &mut x.0[(persp != pos.stm) as usize];
            if self.stack[ply].computed[persp] {
                transform(&self.stack[ply].vals[persp], half);
                continue;
            }
            if let Some(j) = self.ancestor(ply, persp) {
                let v = view(persp, pos.king_sq(persp));
                for i in j + 1..ply {
                    self.update(net, i, persp, v);
                }
                self.update_transform(net, ply, persp, v, half);
            } else {
                let e = &mut self.stack[ply];
                refresh(net, &mut self.cache, &mut e.vals[persp], pos, persp);
                e.computed[persp] = true;
                transform(&e.vals[persp], half);
            }
        }
        head(net, bucket, &x)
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
    // Output weights are kept small enough for any hidden size to pass the
    // overflow checks in `parse`.
    let inputs = INPUT_BUCKETS * 768 * HIDDEN + HIDDEN;
    let outputs = inputs..inputs + OUTPUT_BUCKETS * 2 * HIDDEN;
    let small = (16_000 / HIDDEN as u64).clamp(1, 63);
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for (i, pair) in bytes[HEADER..].chunks_exact_mut(2).enumerate() {
        let reach = if outputs.contains(&i) { small } else { 63 };
        pair.copy_from_slice(&((next() % (2 * reach + 1)) as i16 - reach as i16).to_le_bytes());
    }
    if HEAD {
        bytes[56..60].copy_from_slice(&((L1 | L2 << 16) as u32).to_le_bytes());
        bytes[60..64].copy_from_slice(&(PAIRWISE as u32).to_le_bytes());
        // The hidden layers, sized so that their activations meet zero, the
        // middle and the top.
        let mut at = HEADER + 2 * inputs;
        let mut put = |reach: u64, size: usize| {
            let v = (next() % (2 * reach + 1)) as i64 - reach as i64;
            bytes[at..at + size].copy_from_slice(&v.to_le_bytes()[..size]);
            at += size;
        };
        (0..OUTPUT_BUCKETS * L1 * 2 * SIDE_IN).for_each(|_| put(31, 1));
        (0..OUTPUT_BUCKETS * L1).for_each(|_| put(5_000, 4));
        (0..OUTPUT_BUCKETS * L2 * L1).for_each(|_| put(63, 2));
        (0..OUTPUT_BUCKETS * L2).for_each(|_| put(200_000, 4));
        (0..OUTPUT_BUCKETS * L2).for_each(|_| put(63, 2));
        (0..OUTPUT_BUCKETS).for_each(|_| put(10_000, 4));
        assert_eq!(at, bytes.len());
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

    /// The vector versions of the hidden layers' input and first layer give
    /// the integers of the plain ones, zeros skipped or not.
    #[test]
    fn head_vectors_match_scalar() {
        if !HEAD {
            return;
        }
        let mut seed = 0xD1B5_4A32_D192_ED03u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let edges = [i16::MIN, -1, 0, 1, 127, 254, 255, 256, i16::MAX];
        let mut weights = Box::new([0i8; 2 * SIDE_IN * L1]);
        for round in 0..200 {
            let mut acc = [[0i16; HIDDEN]; 2];
            for a in acc.iter_mut().flatten() {
                let r = next();
                // Mostly negative, as in a real network, so many inputs are zero.
                *a = if r % 8 == 0 { edges[(r >> 8) as usize % edges.len()] } else { ((r >> 16) % 600) as i16 - 400 };
            }
            for w in weights.iter_mut() {
                let r = next();
                *w = if r % 16 == 0 { if r & 16 == 0 { 127 } else { -127 } } else { (((r >> 8) % 255) as i32 - 127) as i8 };
            }
            let bias: [i32; L1] = std::array::from_fn(|_| (next() % 20_001) as i32 - 10_000);
            let (mut x, mut plain) = (Inputs([[0; SIDE_IN]; 2]), Inputs([[0; SIDE_IN]; 2]));
            for side in 0..2 {
                transform(&acc[side], &mut x.0[side]);
                transform_scalar(&acc[side], &mut plain.0[side]);
            }
            assert!(x.0 == plain.0, "round {round}");
            let z1 = layer1(&weights, &bias, &x);
            assert_eq!(z1, layer1_scalar(&weights, &bias, &x), "round {round}");
            let w2: Vec<i16> = (0..L1 * L2).map(|_| (next() % 4097) as i16 - 2048).collect();
            let b2: [i32; L2] = std::array::from_fn(|_| (next() % (1 << 22)) as i32 - (1 << 21));
            let w3: [i32; L2] = std::array::from_fn(|_| (next() % 2001) as i32 - 1000);
            let w2: &[i16; L1 * L2] = w2.as_slice().try_into().unwrap();
            #[cfg_attr(not(target_feature = "avx2"), allow(unused_variables))]
            let plain = layers23_scalar(&z1, w2, &b2, &w3, 77);
            #[cfg(target_feature = "avx2")]
            assert_eq!(unsafe { avx2::layers23(&z1, w2, &b2, &w3, 77) }, plain, "round {round}");
        }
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
