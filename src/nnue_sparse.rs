//! File format 3: the network after the accumulators.
//!
//! Each view's accumulator (`HIDDEN` values in 255ths, from input weights of
//! 8 bits) is cut in two halves whose values are clamped to 0..=255 and
//! multiplied pairwise: `round(a * b / 512)`, 0..=127, one byte each, the
//! side to move's `HIDDEN / 2` first. Most of those products are zero, so
//! the first layer (`HIDDEN` -> `L1`, weights in 64ths) only visits the
//! blocks of four bytes that are not, as listed while the products were
//! made. Its outputs, in 8128ths (127 x 64), go on squared and clipped, and
//! clipped, to a second layer (`2 * L1` -> `L2`, weights in 64ths), whose
//! clipped outputs meet the last layer (`L2` -> 1, weights in 1024ths). The
//! last output of the first layer is also added to the result directly, so
//! that the deeper layers only have to learn what a sum cannot. Each
//! piece-count bucket has its own three layers.
//!
//! The shape and its scales are Stockfish's at our size (`docs/netformat.md`
//! compares them); code, training and weights are our own. Two rows in one
//! instruction (`rows_into` and its AVX-512 form) is an idea that Stockfish,
//! Berserk and Gaiachess have too.
//!
//! Everything is integer arithmetic that every version (AVX2 with or
//! without VNNI, NEON, plain Rust) computes exactly alike, and that
//! `integer_eval_sparse` in train/train.py reproduces.

pub use super::L1;
#[cfg(test)]
use super::INPUT_BUCKETS;
use super::{HIDDEN, Part};
#[cfg(not(avx512))]
use super::Weight;
#[cfg(threats)]
use super::THREAT_HIDDEN;
#[cfg(test)]
use super::OUTPUT_BUCKETS;
use std::mem::MaybeUninit;

pub const L2: usize = 32;
/// One unit of the network's output: 127 (an activation of 1) times 1024 (a
/// last-layer weight of 1).
pub const UNIT: i64 = 127 * 1024;
/// The squared activation: the square of a first-layer output y (in
/// 8128ths, clamped to +-16383 so that the square fits 32 bits) shifted
/// right by 19 bits, rounded, at most 127: y^2 x 126.0078 / 127 in 127ths,
/// a scale the trainer uses as it is (`SQUARE_SCALE`).
const SQUARE_SHIFT: u32 = 19;

/// Bytes of one bucket's layers in a network file.
pub const HEAD_BYTES: usize = L1 * HIDDEN + 4 * L1 + L2 * 2 * L1 + 4 * L2 + 2 * L2 + 4;

#[repr(C, align(64))]
pub struct Head {
    /// First layer by blocks of four inputs: block j holds the weights of
    /// inputs 4j..4j+4, in the order `weight` gives.
    l1_w: [[i8; 4 * L1]; HIDDEN / 4],
    l1_b: [i32; L1],
    /// Second layer, by blocks the same way.
    l2_w: [[i8; 4 * L2]; 2 * L1 / 4],
    l2_b: [i32; L2],
    l3_w: [i32; L2],
    l3_b: i32,
    /// What `sums_in_16_bits` says of the two layers.
    #[cfg(target_feature = "avx2")]
    narrow: [bool; 2],
}

#[cfg(target_feature = "avx2")]
impl Head {
    /// Whether the products of four blocks fit into 16 bits when they are added up,
    /// whatever the inputs (0..=127): in the first layer those of any four, in the
    /// second those of its first four and of its last four. Then `avx2` widens four
    /// blocks together (`dot_four`). A sum takes two products from each block, and
    /// it is largest with all weights of one sign at 127 and the others at 0.
    fn sums_in_16_bits(&self) -> [bool; 2] {
        fn fit<const N: usize>(blocks: &[[i8; N]], most_of_four: impl Fn(&mut [i32]) -> i32) -> bool {
            (0..N).step_by(2).all(|at| {
                [1, -1].into_iter().all(|sign| {
                    let pair = |b: &[i8; N]| b[at..at + 2].iter().map(|&w| (sign * w as i32).max(0)).sum();
                    let mut pairs: Vec<i32> = blocks.iter().map(pair).collect();
                    127 * most_of_four(&mut pairs) <= i16::MAX as i32
                })
            })
        }
        let any = |pairs: &mut [i32]| {
            let from = pairs.len() - 4;
            pairs.select_nth_unstable(from);
            pairs[from..].iter().sum()
        };
        let in_order = |pairs: &mut [i32]| pairs.chunks(4).map(|four| four.iter().sum()).max().unwrap_or(0);
        [fit(&self.l1_w, any), fit(&self.l2_w, in_order)]
    }
}

/// The first layer's input, and which of its blocks of four bytes are not
/// zero. The bytes are written before they are read, so they start
/// uninitialised.
#[repr(C, align(64))]
pub struct Input {
    bytes: MaybeUninit<[u8; HIDDEN]>,
    /// One more block, always zero: what `avx512::output` fills its last group
    /// of blocks with.
    #[cfg(avx512)]
    zero: [u8; 4],
    /// Bit b of the set: block b (bytes 4b..4b+4) is not zero.
    bits: [u8; WORDS * 8],
}

const WORDS: usize = (HIDDEN / 4).div_ceil(64);

/// Where the product of input `byte` is stored. AVX2 packs two vectors of
/// 16 products lane by lane, which leaves the middle two quarters of every
/// 32 bytes swapped; the first layer's weights are stored in that same order
/// instead of the products being put back in theirs. AVX-512 does the same
/// with 64 bytes: of their eighths, the first four go to the first half of
/// each lane, the others to the second. Elsewhere the order is the input's
/// own.
#[inline(always)]
const fn slot(byte: usize) -> usize {
    if cfg!(avx512) {
        let eighth = (byte % 64) / 8;
        byte - 8 * eighth + 8 * [0, 2, 4, 6, 1, 3, 5, 7][eighth]
    } else if cfg!(target_feature = "avx2") {
        let quarter = (byte % 32) / 8;
        let moved = [0, 2, 1, 3][quarter];
        byte - 8 * quarter + 8 * moved
    } else {
        byte
    }
}

/// Where a block of a layer with `OUT` outputs keeps the weight of its input
/// `k` (0-3) for the output `o`: the four of one output together, the order of
/// VNNI, of the dot-product instructions and of our WebAssembly, or without
/// those kernels the `OUT` of one input together, which plain loops go through
/// in step.
#[inline(always)]
const fn weight<const OUT: usize>(o: usize, k: usize) -> usize {
    if cfg!(any(target_feature = "avx2", target_arch = "aarch64", target_feature = "simd128")) { 4 * o + k } else { OUT * k + o }
}

impl Input {
    #[inline(always)]
    pub fn new() -> Input {
        const { assert!(HIDDEN % 64 == 0) };
        Input {
            bytes: MaybeUninit::uninit(),
            #[cfg(avx512)]
            zero: [0; 4],
            bits: [0; WORDS * 8],
        }
    }

    #[inline(always)]
    fn bytes(&mut self) -> *mut u8 {
        self.bytes.as_mut_ptr().cast()
    }

    /// Overwrite the eight bits for 32 consecutive input bytes.
    #[inline(always)]
    fn mark(&mut self, mask: u8, byte: usize) {
        self.bits[byte / 32] = mask;
    }

    #[cfg_attr(target_feature = "avx2", allow(dead_code))]
    #[inline(always)]
    fn words(&self) -> impl Iterator<Item = u64> + '_ {
        self.bits.chunks_exact(8).map(|w| u64::from_le_bytes(w.try_into().unwrap()))
    }

    /// The blocks that are not zero, in increasing order.
    #[cfg(test)]
    fn blocks(&self) -> impl Iterator<Item = usize> + '_ {
        (0..WORDS * 64).filter(|&b| self.bits[b / 8] >> (b % 8) & 1 != 0)
    }
}

/// Reads one bucket's layers from `body` at `at`.
pub fn read_head(head: &mut Head, body: &[u8], at: &mut usize) {
    let mut take = |n: usize| {
        let s = &body[*at..*at + n];
        *at += n;
        s
    };
    let int = |b: &[u8]| i32::from_le_bytes(b.try_into().unwrap());
    let w = take(L1 * HIDDEN);
    for o in 0..L1 {
        for i in 0..HIDDEN {
            let s = slot(i);
            head.l1_w[s / 4][weight::<L1>(o, s % 4)] = w[o * HIDDEN + i] as i8;
        }
    }
    head.l1_b.iter_mut().zip(take(4 * L1).chunks_exact(4)).for_each(|(d, b)| *d = int(b));
    let w = take(L2 * 2 * L1);
    for o in 0..L2 {
        for i in 0..2 * L1 {
            head.l2_w[i / 4][weight::<L2>(o, i % 4)] = w[o * 2 * L1 + i] as i8;
        }
    }
    head.l2_b.iter_mut().zip(take(4 * L2).chunks_exact(4)).for_each(|(d, b)| *d = int(b));
    head.l3_w.iter_mut().zip(take(2 * L2).chunks_exact(2)).for_each(|(d, b)| *d = i16::from_le_bytes([b[0], b[1]]) as i32);
    head.l3_b = int(take(4));
    #[cfg(target_feature = "avx2")]
    {
        head.narrow = head.sums_in_16_bits();
    }
}

/// The weights of a format 3 file: input weights (8 bits), their biases (16
/// bits), then each bucket's layers: first-layer weights output by output,
/// biases (32 bits), second layer the same, last-layer weights (16 bits) and
/// bias (32 bits). `row` finds the input weights of a feature, `body` is what
/// follows them, `out_scale` is header word 12.
pub(super) fn fill<'a>(net: &mut Part, row: impl Fn(usize) -> &'a [u8], body: &[u8], out_scale: u32) -> Result<(), String> {
    if !(1..=1 << 22).contains(&out_scale) {
        return Err(format!("network output scale {out_scale} out of range"));
    }
    for (i, weights) in net.ft_weights.iter_mut().enumerate() {
        weights.iter_mut().zip(row(i)).for_each(|(d, &b)| *d = b as i8);
    }
    for (d, b) in net.ft_bias.iter_mut().zip(body[..2 * HIDDEN].chunks_exact(2)) {
        *d = i16::from_le_bytes([b[0], b[1]]);
    }
    let mut at = 2 * HIDDEN;
    for head in net.heads.iter_mut() {
        read_head(head, body, &mut at);
    }
    debug_assert!(at == body.len());
    net.out_scale = out_scale as i64;
    // No position may overflow a sum: at most 32 pieces add their weights to
    // an accumulator; the first layer adds at most HIDDEN products of 127 by
    // 128, and the biases are bounded so that nothing after it comes near
    // 2^31 (the result is summed in 64 bits).
    let input = net.ft_weights.iter().flatten().map(|w| w.unsigned_abs() as u64).max().unwrap_or(0);
    let bias = net.ft_bias.iter().map(|w| w.unsigned_abs() as u64).max().unwrap_or(0);
    if 32 * input + bias > i16::MAX as u64 {
        return Err("network input weights could overflow an accumulator".into());
    }
    let limit = 1i32 << 28;
    if net.heads.iter().any(|h| h.l1_b.iter().chain(&h.l2_b).chain([&h.l3_b]).any(|b| !(-limit..limit).contains(b))) {
        return Err("network bias out of range".into());
    }
    Ok(())
}

/// The pairwise products of one view's accumulator, to `l1` from `base` on.
#[inline(always)]
pub fn transform(acc: &[i16; HIDDEN], l1: &mut Input, base: usize) {
    #[cfg(avx512)]
    unsafe {
        avx512::transform(acc.as_ptr(), l1, base)
    }
    #[cfg(all(target_feature = "avx2", not(avx512)))]
    unsafe {
        avx2::transform(l1, base, |i| avx2::load(acc.as_ptr().add(i)))
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        use core::arch::aarch64::*;
        neon::transform(l1, base, |i| (vld1q_s16(acc.as_ptr().add(i)), vld1q_s16(acc.as_ptr().add(i + 8))))
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    plain::transform(acc, l1, base)
}

/// `out = src + Σadd - Σsub`, and `transform` of the result: one pass over
/// the accumulator instead of two.
#[cfg_attr(threats, allow(dead_code))]
#[cfg(not(avx512))]
#[inline(always)]
pub fn update_transform<const A: usize, const S: usize>(
    out: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    add: [&[Weight; HIDDEN]; A],
    sub: [&[Weight; HIDDEN]; S],
    l1: &mut Input,
    base: usize,
) {
    #[cfg(target_feature = "avx2")]
    unsafe {
        use core::arch::x86_64::*;
        avx2::transform(l1, base, |i| {
            let mut v = avx2::load(src.as_ptr().add(i));
            for a in add {
                v = _mm256_add_epi16(v, _mm256_cvtepi8_epi16(_mm_loadu_si128(a.as_ptr().add(i).cast())));
            }
            for s in sub {
                v = _mm256_sub_epi16(v, _mm256_cvtepi8_epi16(_mm_loadu_si128(s.as_ptr().add(i).cast())));
            }
            _mm256_storeu_si256(out.as_mut_ptr().add(i).cast(), v);
            v
        })
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        use core::arch::aarch64::*;
        // Like AVX2, consume 16 weights per load. NEON widens their
        // two halves directly in the adds and subtracts.
        neon::transform(l1, base, |i| {
            let mut lo = vld1q_s16(src.as_ptr().add(i));
            let mut hi = vld1q_s16(src.as_ptr().add(i + 8));
            for a in add {
                let w = vld1q_s8(a.as_ptr().add(i));
                lo = vaddw_s8(lo, vget_low_s8(w));
                hi = vaddw_high_s8(hi, w);
            }
            for s in sub {
                let w = vld1q_s8(s.as_ptr().add(i));
                lo = vsubw_s8(lo, vget_low_s8(w));
                hi = vsubw_high_s8(hi, w);
            }
            vst1q_s16(out.as_mut_ptr().add(i), lo);
            vst1q_s16(out.as_mut_ptr().add(i + 8), hi);
            (lo, hi)
        })
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    {
        for i in 0..HIDDEN {
            let mut v = src[i];
            for a in add {
                v += a[i] as i16;
            }
            for s in sub {
                v -= s[i] as i16;
            }
            out[i] = v;
        }
        plain::transform(out, l1, base)
    }
}

/// `$body` with `$pa` and `$ps`, the piece rows of `$add` and `$sub`: those
/// after the first `$threat`. A quiet move has one of each, a capture two to
/// take away and a null move none; for those the body is compiled with the
/// lengths known, so that its loops over the piece rows are straight code. In
/// the tiles above `THREAT_HIDDEN`, most of the accumulator, there are no
/// other rows.
#[cfg(all(threats, any(target_feature = "avx2", target_arch = "aarch64")))]
macro_rules! by_shape {
    ($add:expr, $sub:expr, $threat:expr, |$pa:ident, $ps:ident| $body:expr) => {{
        let ($pa, $ps) = ($add.get_unchecked($threat.0..), $sub.get_unchecked($threat.1..));
        match ($pa.len(), $ps.len()) {
            (1, 1) => {
                let ($pa, $ps) = ($pa.get_unchecked(..1), $ps.get_unchecked(..1));
                $body
            }
            (1, 2) => {
                let ($pa, $ps) = ($pa.get_unchecked(..1), $ps.get_unchecked(..2));
                $body
            }
            (0, 0) => {
                let ($pa, $ps): (&[*const i8], &[*const i8]) = (&[], &[]);
                $body
            }
            _ => $body,
        }
    }};
}

/// `out = src + Σadd - Σsub` over any number of rows of 8-bit weights
/// (threat build: piece and threat rows of one ply together), a tile of the
/// accumulator at a time held in registers while every row is added.
///
/// The first `threat.0` rows of `add` and the first `threat.1` of `sub` are
/// threat rows, `THREAT_HIDDEN` bytes long, which reach only the first
/// `THREAT_HIDDEN` values; the rest are piece rows, `HIDDEN` long. Each half
/// of a tile lies wholly below or wholly above `THREAT_HIDDEN` (the tile
/// sizes are chosen so), and gets either every row or only the piece rows.
/// With `THREAT_HIDDEN == HIDDEN` every row reaches every tile, as before
/// the width existed.
///
/// Not inlined, like `update_transform_rows`: `evaluate` would hold several
/// copies of both, more code than the processor's instruction cache has room
/// for beside the search.
#[cfg(threats)]
#[inline(never)]
pub fn apply_rows(out: &mut [i16; HIDDEN], src: &[i16; HIDDEN], add: &[*const i8], sub: &[*const i8], threat: (usize, usize)) {
    debug_assert!(threat.0 <= add.len() && threat.1 <= sub.len());
    #[cfg(avx512)]
    unsafe {
        avx512::apply(out.as_mut_ptr(), src.as_ptr(), add, sub, threat);
    }
    #[cfg(all(target_feature = "avx2", not(avx512)))]
    unsafe {
        avx2::apply_tiled(out.as_mut_ptr(), src.as_ptr(), add, sub, threat);
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        neon::apply(out.as_mut_ptr(), src.as_ptr(), add, sub, threat);
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    unsafe {
        let (o, s) = (out.as_mut_ptr(), src.as_ptr());
        plain::span(o, s, 0, THREAT_HIDDEN, add, sub);
        plain::span(o, s, THREAT_HIDDEN, HIDDEN, &add[threat.0..], &sub[threat.1..]);
    }
}

/// `vals += Σadd - Σsub` for the values `FROM..TO` (multiples of 64), which
/// all the rows reach.
#[cfg(threats)]
#[inline(always)]
pub fn add_rows<const FROM: usize, const TO: usize>(vals: &mut [i16; HIDDEN], add: &[*const i8], sub: &[*const i8]) {
    const { assert!(FROM % 64 == 0 && TO % 64 == 0 && FROM <= TO && TO <= HIDDEN) };
    // Every tile is read before it is written.
    let p = vals.as_mut_ptr();
    #[cfg(avx512)]
    unsafe {
        avx512::span::<FROM, TO>(p, p, add, sub);
    }
    #[cfg(all(target_feature = "avx2", not(avx512)))]
    unsafe {
        avx2::span(p, p, FROM, TO, add, sub);
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        neon::span(p, p, FROM, TO, add, sub);
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    unsafe {
        plain::span(p, p, FROM, TO, add, sub);
    }
}

/// How many of the 64-byte lines of a piece row to ask for before a move's
/// threat changes are worked out, which gives them time to arrive. All of them
/// on ARM's own processors (four gave half as much), none on Apple's, which
/// lose 1 to 2% by asking.
#[cfg(threats)]
pub const AHEAD: usize = if cfg!(all(target_arch = "aarch64", not(target_vendor = "apple"))) { HIDDEN / 64 } else { 0 };

/// Ask for the first `LINES` lines of a row of 8-bit weights. A hint only: it
/// can make the reads faster, never different.
#[cfg(threats)]
#[inline(always)]
pub fn prefetch_lines<const LINES: usize>(r: *const i8) {
    for line in 0..LINES {
        crate::tt::prefetch(r.wrapping_add(64 * line));
    }
}

/// Ask for a threat or pawn-pair row as its place becomes known: where `AHEAD`
/// says so for the whole of it. With AVX2 for the two lines, one in each half,
/// where the row passes (`apply_rows`, `update_transform_rows`) start reading
/// it; the hardware fetches on from there. With AVX-512, where the reads
/// follow sooner, it measured 2% slower.
#[cfg(threats)]
#[inline(always)]
pub fn prefetch_narrow(r: *const i8) {
    if AHEAD > 0 {
        prefetch_lines::<{ THREAT_HIDDEN / 64 }>(r);
    } else if cfg!(all(target_feature = "avx2", not(avx512))) {
        crate::tt::prefetch(r);
        crate::tt::prefetch(r.wrapping_add(THREAT_HIDDEN / 2));
    }
}

/// Row `k` of a list. `threats::rows` works out where its rows lie in vector
/// registers, as numbers; a pointer to the network is made of them here
/// (`Accumulators::reset` has exposed it). Both
/// `tile`s do the same.
///
/// # Safety
/// `k` is in the list.
#[cfg(all(threats, target_feature = "avx2"))]
#[cfg_attr(avx512, allow(dead_code))]
#[inline(always)]
unsafe fn listed(rows: &[*const i8], k: usize) -> *const i8 {
    std::ptr::with_exposed_provenance(unsafe { rows.get_unchecked(k) }.addr())
}

/// Whether `update_transform_rows` takes the halves one after the other:
/// threat rows no wider than half the accumulator reach only its first
/// half, which is then brought up to date in the large tiles of
/// `apply_rows` (fewer passes over the threat rows), and the second half,
/// which only piece rows reach, fused with the products, their first factors
/// read back from `out`. AVX2 only: at 384 of 768 it measured +4.1% there
/// against the fused tiles, and -2.7% on NEON (docs/threats-v2.md).
#[cfg(all(threats, target_feature = "avx2", not(avx512)))]
const SPLIT: bool = THREAT_HIDDEN <= HIDDEN / 2 && HIDDEN % 128 == 0;

/// `apply_rows` fused with `transform` of the result.
#[cfg(threats)]
#[inline(never)]
pub fn update_transform_rows(
    out: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    add: &[*const i8],
    sub: &[*const i8],
    threat: (usize, usize),
    l1: &mut Input,
    base: usize,
) {
    debug_assert!(threat.0 <= add.len() && threat.1 <= sub.len());
    #[cfg(avx512)]
    unsafe {
        avx512::apply(out.as_mut_ptr(), src.as_ptr(), add, sub, threat);
        avx512::transform(out.as_ptr(), l1, base);
    }
    #[cfg(all(target_feature = "avx2", not(avx512)))]
    unsafe {
        if SPLIT {
            avx2::update_transform_split(out.as_mut_ptr(), src.as_ptr(), add, sub, threat, l1, base);
        } else {
            avx2::update_transform_tiled(out.as_mut_ptr(), src.as_ptr(), add, sub, threat, l1, base);
        }
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        neon::update_transform(out.as_mut_ptr(), src.as_ptr(), add, sub, threat, l1, base);
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    {
        apply_rows(out, src, add, sub, threat);
        plain::transform(out, l1, base)
    }
}

/// Where byte `i` of a row of input weights is stored (threat build): on
/// AVX2 the middle quarters of every 32 bytes are swapped, so that rows
/// can be added in interleaved pairs (`avx2::tile`), on AVX-512 the
/// eighths of every 64 bytes likewise.
#[cfg(threats)]
pub const fn stored(i: usize) -> usize {
    if cfg!(target_feature = "avx2") { slot(i) } else { i }
}

/// What every stored byte of a row of input weights is XORed with (threat
/// build): on AVX2 and AVX-512 its top bit, which makes it an unsigned number
/// 128 too high (`avx2::tile`, `avx512::tile`).
#[cfg(threats)]
pub const OFFSET: i8 = if cfg!(target_feature = "avx2") { i8::MIN } else { 0 };

/// The network's output for the first layer's input `l1`, in `UNIT`s.
#[inline(always)]
pub fn output(head: &Head, l1: &Input) -> i64 {
    #[cfg(avx512)]
    unsafe {
        avx512::output(head, l1)
    }
    #[cfg(all(target_feature = "avx2", not(avx512)))]
    if std::arch::is_x86_feature_detected!("avxvnni") {
        return unsafe { output_vnni(head, l1) };
    }
    #[cfg(target_arch = "aarch64")]
    if std::arch::is_aarch64_feature_detected!("dotprod") {
        return unsafe { output_dotprod(head, l1) };
    }
    #[cfg(not(avx512))]
    output_by_layers::<false>(head, l1)
}

/// `output` where the processor has AVX-VNNI (Intel from the 12th
/// generation, AMD from Zen 5). An AVX2 build asks for it as it runs, so one
/// executable serves both kinds.
///
/// # Safety
/// The processor must have AVX-VNNI.
#[cfg(all(target_feature = "avx2", not(avx512)))]
#[target_feature(enable = "avxvnni")]
unsafe fn output_vnni(head: &Head, l1: &Input) -> i64 {
    output_by_layers::<true>(head, l1)
}

/// `output` where the processor has ARM's dot products, as most have since
/// about 2018, chosen the same way. A build for such a processor
/// (`target-cpu=native`) knows the answer and keeps no branch.
///
/// # Safety
/// The processor must have them.
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "dotprod")]
unsafe fn output_dotprod(head: &Head, l1: &Input) -> i64 {
    output_by_layers::<true>(head, l1)
}

/// `output`, except on AVX-512, whose layers hand over in registers. `DOT`:
/// with dot product instructions, within `output_vnni` or `output_dotprod`.
#[cfg_attr(avx512, allow(dead_code))]
#[inline(always)]
fn output_by_layers<const DOT: bool>(head: &Head, l1: &Input) -> i64 {
    let y1 = layer1::<DOT>(head, l1);
    #[repr(align(32))]
    struct Hidden([u8; 2 * L1]);
    let mut x = Hidden([0; 2 * L1]);
    // Plain loops over 32-bit numbers, which the compiler turns into vector code.
    for i in 0..L1 {
        let y = y1[i].clamp(-16383, 16383);
        x.0[i] = ((y * y + (1 << (SQUARE_SHIFT - 1))) >> SQUARE_SHIFT).min(127) as u8;
        x.0[L1 + i] = ((y1[i] + 32) >> 6).clamp(0, 127) as u8;
    }
    let y2 = layer2::<DOT>(head, &x.0);
    let mut sum = 0i32;
    for i in 0..L2 {
        sum += ((y2[i] + 32) >> 6).clamp(0, 127) * head.l3_w[i];
    }
    sum as i64 + head.l3_b as i64 + 16 * y1[L1 - 1] as i64
}

/// The first layer over the blocks of `l1` that are not zero, with its bias.
#[inline(always)]
fn layer1<const DOT: bool>(head: &Head, l1: &Input) -> [i32; L1] {
    #[cfg(target_feature = "avx2")]
    unsafe {
        avx2::layer1::<DOT>(head, l1)
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        neon::layer1::<DOT>(head, l1)
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    plain::layer1(head, l1)
}

#[inline(always)]
fn layer2<const DOT: bool>(head: &Head, x: &[u8; 2 * L1]) -> [i32; L2] {
    #[cfg(target_feature = "avx2")]
    unsafe {
        avx2::layer2::<DOT>(head, x)
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        neon::layer2::<DOT>(head, x)
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    plain::layer2(head, x)
}

/// The same interface for web browsers, in WebAssembly's vector operations.
#[cfg(target_feature = "simd128")]
#[path = "nnue_wasm.rs"]
mod plain;

/// The kernels for every other processor: loops over blocks of fixed length
/// that the compiler turns into whatever vector instructions the target has.
/// They compute exactly what the others do; no sum here can leave its type.
#[cfg(not(any(target_feature = "avx2", target_arch = "aarch64", target_feature = "simd128")))]
mod plain {
    use super::*;

    /// The pairwise products of one view.
    pub fn transform(acc: &[i16; HIDDEN], l1: &mut Input, base: usize) {
        let (first, second) = acc.split_at(HIDDEN / 2);
        for (g, (a, b)) in first.chunks_exact(32).zip(second.chunks_exact(32)).enumerate() {
            // At most 255 * 255 + 256, so 16 bits are enough.
            let v: [u8; 32] = std::array::from_fn(|k| {
                let (a, b) = (a[k].clamp(0, 255) as u16, b[k].clamp(0, 255) as u16);
                ((a * b + 256) >> 9) as u8
            });
            let byte = base + 32 * g;
            unsafe { l1.bytes().add(byte).cast::<[u8; 32]>().write(v) };
            let mut mask = 0;
            for (k, block) in v.chunks_exact(4).enumerate() {
                mask |= ((u32::from_ne_bytes(block.try_into().unwrap()) != 0) as u8) << k;
            }
            l1.mark(mask, byte);
        }
    }

    /// `out = src + Σadd - Σsub` for the values `from..to` (multiples of 64),
    /// a tile at a time, so that every tile stays in registers or at least in
    /// the nearest cache while the rows are added.
    ///
    /// # Safety
    /// All pointers must reach `to` values.
    #[cfg(threats)]
    pub unsafe fn span(out: *mut i16, src: *const i16, from: usize, to: usize, add: &[*const i8], sub: &[*const i8]) {
        const T: usize = 64;
        for at in (from..to).step_by(T) {
            unsafe {
                let mut acc = src.add(at).cast::<[i16; T]>().read();
                for r in add {
                    let r = &*r.add(at).cast::<[i8; T]>();
                    for i in 0..T {
                        acc[i] = acc[i].wrapping_add(r[i] as i16);
                    }
                }
                for r in sub {
                    let r = &*r.add(at).cast::<[i8; T]>();
                    for i in 0..T {
                        acc[i] = acc[i].wrapping_sub(r[i] as i16);
                    }
                }
                out.add(at).cast::<[i16; T]>().write(acc);
            }
        }
    }

    /// Adds the products of a block of four inputs (0..=127) with its weights
    /// `w` (in the order `weight` gives) to the outputs `y`.
    #[inline(always)]
    fn block<const OUT: usize>(y: &mut [i32; OUT], x: &[u8], w: &[i8]) {
        for pair in 0..2 {
            let (x0, x1) = (x[2 * pair] as i16, x[2 * pair + 1] as i16);
            let (w0, w1) = w[2 * pair * OUT..2 * (pair + 1) * OUT].split_at(OUT);
            for o in 0..OUT {
                // Two products of 127 by 128 fit in 16 bits.
                y[o] += (x0 * w0[o] as i16 + x1 * w1[o] as i16) as i32;
            }
        }
    }

    pub fn layer1(head: &Head, l1: &Input) -> [i32; L1] {
        let mut y = head.l1_b;
        // `transform` has written every byte.
        let x = unsafe { l1.bytes.assume_init_ref() };
        for (i, mut word) in l1.words().enumerate() {
            while word != 0 {
                let j = 64 * i + word.trailing_zeros() as usize;
                word &= word - 1;
                block(&mut y, &x[4 * j..4 * j + 4], &head.l1_w[j]);
            }
        }
        y
    }

    pub fn layer2(head: &Head, x: &[u8; 2 * L1]) -> [i32; L2] {
        let mut y = head.l2_b;
        for (x, w) in x.chunks_exact(4).zip(&head.l2_w) {
            block(&mut y, x, w);
        }
        y
    }
}

/// The layers as their formulas say, for the tests of all the kernels.
#[cfg(test)]
mod scalar {
    use super::*;

    /// Σ over blocks of x[4j + k] * w[j][weight(o, k)], plus the bias, for every output o.
    fn affine<const OUT: usize>(w: *const i8, bias: &[i32; OUT], x: *const u8, blocks: impl Iterator<Item = usize>) -> [i32; OUT] {
        let mut y = *bias;
        for j in blocks {
            for o in 0..OUT {
                for k in 0..4 {
                    y[o] += unsafe { *x.add(4 * j + k) as i32 * *w.add(4 * OUT * j + weight::<OUT>(o, k)) as i32 };
                }
            }
        }
        y
    }

    pub fn layer1(head: &Head, l1: &Input) -> [i32; L1] {
        affine(head.l1_w.as_ptr().cast(), &head.l1_b, l1.bytes.as_ptr().cast(), l1.blocks())
    }

    pub fn layer2(head: &Head, x: &[u8; 2 * L1]) -> [i32; L2] {
        affine(head.l2_w.as_ptr().cast(), &head.l2_b, x.as_ptr(), 0..2 * L1 / 4)
    }
}

#[cfg(target_feature = "avx2")]
#[cfg_attr(avx512, allow(dead_code))]
mod avx2 {
    use super::*;
    use core::arch::x86_64::*;

    #[inline(always)]
    pub unsafe fn load(p: *const i16) -> __m256i {
        unsafe { _mm256_loadu_si256(p.cast()) }
    }


    /// Add every row to the registers `acc`: the first half of them hold
    /// the 16 x R/2 accumulator values at `o1`, the second half those at
    /// `o2` (threat build). For lists whose lengths the compiler knows; `tile`
    /// is for the others.
    ///
    /// Rows go in pairs: the bytes of two rows are interleaved (one shuffle
    /// per 32 bytes of each pair) and summed to 16 bits by a multiply-add with
    /// their signs, instead of widening every row on its own (one shuffle
    /// per 16 bytes of each row); the shuffle port is what limits this loop
    /// on x86. Interleaving works within 128-bit halves, so rows are stored
    /// with the middle quarters of every 32 bytes swapped (`stored`). The
    /// multiply-add wants the rows unsigned, so they are stored 128 too high
    /// (`OFFSET`), which cancels in a pair of two signs.
    #[cfg(threats)]
    #[inline(always)]
    unsafe fn rows_into<const R: usize>(acc: &mut [__m256i; R], o1: usize, o2: usize, add: &[*const i8], sub: &[*const i8]) {
        unsafe {
            let zero = _mm256_set1_epi8(OFFSET);
            for k in 0..add.len().max(sub.len()) {
                let row = |rows: &[*const i8], m: usize| if k < rows.len() { at::<R>(listed(rows, k), m, o1, o2) } else { zero };
                pair::<R>(acc, _mm256_load_si256(SIGNS[2].0.as_ptr().cast()), |m| (row(add, m), row(sub, m)));
            }
        }
    }

    /// The signs of a pair of rows: bit 0 of the index for the first, bit 1
    /// for the second, set for a row to take away.
    #[cfg(threats)]
    #[repr(align(32))]
    struct Signs([i8; 32]);
    #[cfg(threats)]
    static SIGNS: [Signs; 4] = {
        let mut t = [const { Signs([1; 32]) }; 4];
        let mut i = 0;
        while i < 4 * 32 {
            if i / 32 >> (i % 2) & 1 != 0 {
                t[i / 32].0[i % 32] = -1;
            }
            i += 1;
        }
        t
    };
    /// What fills the last pair when the number of rows is odd: zeros, as
    /// stored.
    #[cfg(threats)]
    #[repr(align(32))]
    struct Zeros([i8; HIDDEN]);
    #[cfg(threats)]
    static ZEROS: Zeros = Zeros([OFFSET; HIDDEN]);

    /// `rows_into` for a tile whose first `HALF` registers hold the values
    /// at `o1` and the other `HALF` those at `o2`, the threat rows
    /// (`add[..threat.0]`, `sub[..threat.1]`) only into a half that lies
    /// below `THREAT_HIDDEN` (`apply_rows`).
    #[cfg(threats)]
    #[inline(always)]
    unsafe fn tile_rows<const R: usize, const HALF: usize>(
        acc: &mut [__m256i; R],
        o1: usize,
        o2: usize,
        add: &[*const i8],
        sub: &[*const i8],
        threat: (usize, usize),
    ) {
        const { assert!(2 * HALF == R) };
        unsafe {
            if THREAT_HIDDEN == HIDDEN || o2 < THREAT_HIDDEN || threat.0 + threat.1 == 0 {
                rows_into(acc, o1, o2, add, sub);
                return;
            }
            let (pa, ps) = (add.get_unchecked(threat.0..), sub.get_unchecked(threat.1..));
            if o1 >= THREAT_HIDDEN {
                rows_into(acc, o1, o2, pa, ps);
            } else {
                // Each half as a tile of its own: its registers hold
                // consecutive values, so its own halves (for `at`) are
                // 32 x (HALF / 4) bytes apart.
                let lo = &mut *acc.as_mut_ptr().cast::<[__m256i; HALF]>();
                let hi = &mut *acc.as_mut_ptr().add(HALF).cast::<[__m256i; HALF]>();
                rows_into(lo, o1, o1 + 32 * (HALF / 4), add, sub);
                rows_into(hi, o2, o2 + 32 * (HALF / 4), pa, ps);
            }
        }
    }

    /// The 32 bytes of row `r` that meet registers 2m and 2m + 1 of `R`
    /// (`rows_into`).
    #[cfg(threats)]
    #[inline(always)]
    unsafe fn at<const R: usize>(r: *const i8, m: usize, o1: usize, o2: usize) -> __m256i {
        let o = if m < R / 4 { o1 + 32 * m } else { o2 + 32 * (m - R / 4) };
        unsafe { _mm256_loadu_si256(r.add(o).cast()) }
    }

    /// Add the two rows of bytes that `rows(m)` gives for each `m`, each with
    /// its sign (`rows_into`).
    #[cfg(threats)]
    #[inline(always)]
    unsafe fn pair<const R: usize>(acc: &mut [__m256i; R], signs: __m256i, rows: impl Fn(usize) -> (__m256i, __m256i)) {
        unsafe {
            for m in 0..R / 2 {
                let (a, b) = rows(m);
                acc[2 * m] = _mm256_add_epi16(acc[2 * m], _mm256_maddubs_epi16(_mm256_unpacklo_epi8(a, b), signs));
                acc[2 * m + 1] = _mm256_add_epi16(acc[2 * m + 1], _mm256_maddubs_epi16(_mm256_unpackhi_epi8(a, b), signs));
            }
        }
    }

    /// `out = src + Σadd - Σsub` (`apply_rows`).
    #[cfg(threats)]
    #[inline(always)]
    pub unsafe fn apply_tiled(out: *mut i16, src: *const i16, add: &[*const i8], sub: &[*const i8], threat: (usize, usize)) {
        unsafe { apply_span(out, src, HIDDEN, add, sub, threat) }
    }

    /// `apply_tiled` over the first `n` values (`HIDDEN`, or its first half):
    /// those below `THREAT_HIDDEN`, which every row reaches, then the others,
    /// which only piece rows reach.
    #[cfg(threats)]
    #[inline(always)]
    unsafe fn apply_span(out: *mut i16, src: *const i16, n: usize, add: &[*const i8], sub: &[*const i8], threat: (usize, usize)) {
        let reach = n.min(THREAT_HIDDEN);
        unsafe {
            span(out, src, 0, reach, add, sub);
            if reach < n {
                by_shape!(add, sub, threat, |pa, ps| span(out, src, reach, n, pa, ps));
            }
        }
    }

    /// The values `from..to` (multiples of 64), in tiles as large as fit: 192
    /// values held in twelve registers while every row is added, 128 in
    /// eight, 64 in four. The larger, the fewer passes over the rows.
    #[cfg(threats)]
    #[inline(always)]
    pub unsafe fn span(out: *mut i16, src: *const i16, from: usize, to: usize, add: &[*const i8], sub: &[*const i8]) {
        let mut o = from;
        unsafe {
            while o + 192 <= to {
                tile::<12>(out, src, o, add, sub);
                o += 192;
            }
            if o + 128 <= to {
                tile::<8>(out, src, o, add, sub);
                o += 128;
            }
            if o < to {
                tile::<4>(out, src, o, add, sub);
            }
        }
    }

    /// The 16 x `R` values from `o` on, held in registers while every row is
    /// added: in one loop, those to add before those to take away. Loops of
    /// their own for each kind have random lengths, which the processor
    /// mispredicts. What `OFFSET` adds in all is taken back at the start.
    #[cfg(threats)]
    #[inline(always)]
    unsafe fn tile<const R: usize>(out: *mut i16, src: *const i16, o: usize, add: &[*const i8], sub: &[*const i8]) {
        unsafe {
            let (plus, n) = (add.len(), add.len() + sub.len());
            let pairs = n.div_ceil(2);
            let raised = 128 * (2 * pairs as i32 - 2 * sub.len() as i32);
            let back = _mm256_set1_epi16(-raised as i16);
            let mut acc: [__m256i; R] = std::array::from_fn(|r| _mm256_add_epi16(back, load(src.add(o + 16 * r))));
            // Row k and whether it is taken away, by selection, not branches.
            let rest = sub.as_ptr().wrapping_sub(plus);
            let row = |k: usize| {
                let minus = k >= plus;
                let list = std::hint::select_unpredictable(minus, rest, add.as_ptr());
                (std::ptr::with_exposed_provenance::<i8>((*list.wrapping_add(k)).addr()), minus as usize)
            };
            for p in 0..pairs {
                let (x, minus_x) = row(2 * p);
                let (y, minus_y) = if 2 * p + 1 == n { (ZEROS.0.as_ptr(), 0) } else { row(2 * p + 1) };
                let signs = _mm256_load_si256(SIGNS.get_unchecked(minus_x | minus_y << 1).0.as_ptr().cast());
                pair::<R>(&mut acc, signs, |m| (load_row(x, o + 32 * m), load_row(y, o + 32 * m)));
            }
            for r in 0..R {
                _mm256_storeu_si256(out.add(o + 16 * r).cast(), acc[r]);
            }
        }
    }

    #[cfg(threats)]
    #[inline(always)]
    unsafe fn load_row(r: *const i8, o: usize) -> __m256i {
        unsafe { _mm256_loadu_si256(r.add(o).cast()) }
    }

    /// `update_transform_tiled` when the threat rows reach only the first
    /// half (`SPLIT`): that half in the tiles of `apply_span`, then the
    /// second half, which only piece rows reach, fused with the products.
    #[cfg(threats)]
    #[inline(always)]
    pub unsafe fn update_transform_split(
        out: *mut i16,
        src: *const i16,
        add: &[*const i8],
        sub: &[*const i8],
        threat: (usize, usize),
        l1: &mut Input,
        base: usize,
    ) {
        const H: usize = HIDDEN / 2;
        unsafe {
            apply_span(out, src, H, add, sub, threat);
            by_shape!(add, sub, threat, |pa, ps| second_half(out, src, pa, ps, l1, base));
        }
    }

    /// The second half of `update_transform_split`, `out` holding the first.
    ///
    /// 64 values at a time, in four registers: the large tiles of `span` pay
    /// where many threat rows pass, here a move adds and takes away two to
    /// four piece rows. Measured 0.8% faster than 128 values on a Zen 3.
    #[cfg(threats)]
    #[inline(always)]
    unsafe fn second_half(out: *mut i16, src: *const i16, add: &[*const i8], sub: &[*const i8], l1: &mut Input, base: usize) {
        const H: usize = HIDDEN / 2;
        const T: usize = 64;
        const R: usize = T / 16;
        unsafe {
            let zero = _mm256_setzero_si256();
            let top = _mm256_set1_epi16(255);
            let bytes = l1.bytes().add(base);
            for jt in (0..H).step_by(T) {
                let mut acc: [__m256i; R] = std::array::from_fn(|r| load(src.add(H + jt + 16 * r)));
                rows_into(&mut acc, H + jt, H + jt + T / 2, add, sub);
                for r in 0..R {
                    _mm256_storeu_si256(out.add(H + jt + 16 * r).cast(), acc[r]);
                }
                // As in `transform`.
                for g in 0..T / 32 {
                    let j = jt + 32 * g;
                    let a0 = _mm256_slli_epi16::<6>(_mm256_min_epi16(_mm256_max_epi16(load(out.add(j)), zero), top));
                    let a1 = _mm256_slli_epi16::<6>(_mm256_min_epi16(_mm256_max_epi16(load(out.add(j + 16)), zero), top));
                    let p0 = _mm256_mulhrs_epi16(a0, _mm256_min_epi16(acc[2 * g], top));
                    let p1 = _mm256_mulhrs_epi16(a1, _mm256_min_epi16(acc[2 * g + 1], top));
                    let v = _mm256_packus_epi16(p0, p1);
                    _mm256_storeu_si256(bytes.add(j).cast(), v);
                    let mask = _mm256_movemask_ps(_mm256_castsi256_ps(_mm256_cmpgt_epi32(v, zero))) as u8;
                    l1.mark(mask, base + j);
                }
            }
        }
    }

    /// `out = src + Σadd - Σsub` and the pairwise products of the result to
    /// `l1` from `base` on, 96 values of each half at a time held in
    /// registers while every row is added (threat build). `THREAT_HIDDEN`
    /// falls between tiles of the half it lies in.
    #[cfg(threats)]
    #[inline(always)]
    pub unsafe fn update_transform_tiled(
        out: *mut i16,
        src: *const i16,
        add: &[*const i8],
        sub: &[*const i8],
        threat: (usize, usize),
        l1: &mut Input,
        base: usize,
    ) {
        const H: usize = HIDDEN / 2;
        const C: usize = THREAT_HIDDEN % H;
        const T: usize = if H % 96 == 0 && C % 96 == 0 {
            96
        } else if H % 64 == 0 && C % 64 == 0 {
            64
        } else {
            32
        };
        const R: usize = 2 * T / 16;
        unsafe {
            let zero = _mm256_setzero_si256();
            let top = _mm256_set1_epi16(255);
            let bytes = l1.bytes().add(base);
            for jt in (0..H).step_by(T) {
                let mut acc: [__m256i; R] = std::array::from_fn(|r| {
                    if r < R / 2 { load(src.add(jt + 16 * r)) } else { load(src.add(H + jt + 16 * (r - R / 2))) }
                });
                tile_rows::<R, { R / 2 }>(&mut acc, jt, H + jt, add, sub, threat);
                for r in 0..R / 2 {
                    _mm256_storeu_si256(out.add(jt + 16 * r).cast(), acc[r]);
                    _mm256_storeu_si256(out.add(H + jt + 16 * r).cast(), acc[R / 2 + r]);
                }
                // As in `transform`.
                for g in 0..T / 32 {
                    let (a, b) = (2 * g, R / 2 + 2 * g);
                    let a0 = _mm256_slli_epi16::<6>(_mm256_min_epi16(_mm256_max_epi16(acc[a], zero), top));
                    let a1 = _mm256_slli_epi16::<6>(_mm256_min_epi16(_mm256_max_epi16(acc[a + 1], zero), top));
                    let p0 = _mm256_mulhrs_epi16(a0, _mm256_min_epi16(acc[b], top));
                    let p1 = _mm256_mulhrs_epi16(a1, _mm256_min_epi16(acc[b + 1], top));
                    let v = _mm256_packus_epi16(p0, p1);
                    let j = jt + 32 * g;
                    _mm256_storeu_si256(bytes.add(j).cast(), v);
                    let mask = _mm256_movemask_ps(_mm256_castsi256_ps(_mm256_cmpgt_epi32(v, zero))) as u8;
                    l1.mark(mask, base + j);
                }
            }
        }
    }

    /// The products of one view, whose 16 accumulator values at `i` are
    /// `acc(i)`, called once for each `i`.
    #[inline(always)]
    pub unsafe fn transform(l1: &mut Input, base: usize, mut acc: impl FnMut(usize) -> __m256i) {
        unsafe {
            let zero = _mm256_setzero_si256();
            let top = _mm256_set1_epi16(255);
            let out = l1.bytes().add(base);
            let h = HIDDEN / 2;
            let mut j = 0;
            while j < h {
                // a * 64 times b, rounded, over 2^15: round(a * b / 512).
                // A negative b gives a product of at most 0, which packing
                // turns into 0 as a clamped b would.
                let a0 = _mm256_slli_epi16::<6>(_mm256_min_epi16(_mm256_max_epi16(acc(j), zero), top));
                let a1 = _mm256_slli_epi16::<6>(_mm256_min_epi16(_mm256_max_epi16(acc(j + 16), zero), top));
                let p0 = _mm256_mulhrs_epi16(a0, _mm256_min_epi16(acc(h + j), top));
                let p1 = _mm256_mulhrs_epi16(a1, _mm256_min_epi16(acc(h + j + 16), top));
                // Packing works within each 128-bit half: the products stay
                // in the order `slot` gives, which the weights follow.
                let v = _mm256_packus_epi16(p0, p1);
                _mm256_storeu_si256(out.add(j).cast(), v);
                // Every byte is at most 127, so a block is not zero exactly
                // when it is positive as a 32-bit number.
                let mask = _mm256_movemask_ps(_mm256_castsi256_ps(_mm256_cmpgt_epi32(v, zero))) as u8;
                l1.mark(mask, base + j);
                j += 32;
            }
        }
    }

    /// `sum` plus the dot products of each 4 bytes of `x` (0..=127) with
    /// those of `w`. Without VNNI the pairs of products fit in 16 bits
    /// because x <= 127.
    #[inline(always)]
    unsafe fn dot<const VNNI: bool>(sum: __m256i, x: __m256i, w: *const i8) -> __m256i {
        unsafe {
            let w = _mm256_loadu_si256(w.cast());
            if VNNI {
                _mm256_dpbusd_avx_epi32(sum, x, w)
            } else {
                _mm256_add_epi32(sum, _mm256_madd_epi16(_mm256_maddubs_epi16(x, w), _mm256_set1_epi16(1)))
            }
        }
    }

    /// `dot` of four `x` without VNNI, for weights whose products can be added up in
    /// 16 bits (`Head::narrow`): four instructions less than four times `dot`.
    #[inline(always)]
    unsafe fn dot_four(sum: __m256i, x: [__m256i; 4], w: [*const i8; 4]) -> __m256i {
        unsafe {
            let of = |k: usize| _mm256_maddubs_epi16(x[k], _mm256_loadu_si256(w[k].cast()));
            let four = _mm256_add_epi16(_mm256_add_epi16(of(0), of(1)), _mm256_add_epi16(of(2), of(3)));
            _mm256_add_epi32(sum, _mm256_madd_epi16(four, _mm256_set1_epi16(1)))
        }
    }

    /// The positions of the set bits of each byte, lowest first.
    static SET_BITS: [[u8; 8]; 256] = {
        let mut t = [[0; 8]; 256];
        let mut m = 0;
        while m < 256 {
            let (mut n, mut b) = (0, 0);
            while b < 8 {
                if m >> b & 1 != 0 {
                    t[m][n] = b;
                    n += 1;
                }
                b += 1;
            }
            m += 1;
        }
        t
    };

    /// Blocks that one list can name: their numbers are bytes.
    const PAGE: usize = 256;

    /// The numbers of the set bits of `bits`, the blocks that are not zero, to `list`,
    /// and how many they are. After them the list goes on with four times a block
    /// that is zero, for the last group of `layer1` (without one the list is full, and
    /// so is its last group). Every byte of the bit set costs the same steps, whatever
    /// its bits, so there is no branch to mispredict.
    #[inline(always)]
    unsafe fn list_blocks(bits: &[u8], list: &mut MaybeUninit<[u8; PAGE + 8]>) -> usize {
        debug_assert!(bits.len() <= PAGE / 8);
        let list = list.as_mut_ptr().cast::<u8>();
        let (mut n, mut first) = (0, 0u64);
        for &m in bits {
            let set = u64::from_le_bytes(SET_BITS[m as usize]);
            // SAFETY: `n` is at most `PAGE` - 8 here, and at most `PAGE` below.
            unsafe { list.add(n).cast::<u64>().write_unaligned(set.wrapping_add(first)) };
            first = first.wrapping_add(0x0808_0808_0808_0808);
            n += m.count_ones() as usize;
        }
        let zero = bits.iter().position(|&m| m != 255).map_or(0, |i| 8 * i + bits[i].trailing_ones() as usize);
        unsafe { list.add(n).cast::<[u8; 4]>().write([zero as u8; 4]) };
        n
    }

    #[inline(always)]
    pub unsafe fn layer1<const VNNI: bool>(head: &Head, l1: &Input) -> [i32; L1] {
        // V vectors of eight sums cover the outputs of one block; eight
        // registers of sums in all, so U blocks go into separate sums: a
        // multiply-add takes five cycles before its sum can take the next
        // one, and two can start every cycle (U = 4 at L1 = 16, 2 at 32).
        const V: usize = L1 / 8;
        const U: usize = 8 / V;
        const { assert!(L1 == 16 || L1 == 32) };
        unsafe {
            let mut list = MaybeUninit::uninit();
            let mut s = [_mm256_setzero_si256(); U * V];
            for page in 0..(HIDDEN / 4).div_ceil(PAGE) {
                let bits = &l1.bits[page * PAGE / 8..(HIDDEN / 32).min((page + 1) * PAGE / 8)];
                let n = list_blocks(bits, &mut list);
                let list = list.as_ptr().cast::<u8>();
                let w = head.l1_w.as_ptr().add(page * PAGE).cast::<i8>();
                let x = l1.bytes.as_ptr().cast::<i32>().add(page * PAGE);
                let mut at = 0;
                if !VNNI && U == 4 && head.narrow[0] {
                    while at < n {
                        let i: [usize; 4] = std::array::from_fn(|k| *list.add(at + k) as usize);
                        let x = i.map(|i| _mm256_set1_epi32(x.add(i).read_unaligned()));
                        for v in 0..V {
                            s[v] = dot_four(s[v], x, i.map(|i| w.add(i * 4 * L1 + 32 * v)));
                        }
                        at += 4;
                    }
                }
                while at < n {
                    for k in 0..U {
                        let i = *list.add(at + k) as usize;
                        let xi = _mm256_set1_epi32(x.add(i).read_unaligned());
                        for v in 0..V {
                            s[V * k + v] = dot::<VNNI>(s[V * k + v], xi, w.add(i * 4 * L1 + 32 * v));
                        }
                    }
                    at += U;
                }
            }
            let b = head.l1_b.as_ptr().cast::<__m256i>();
            let mut y = [0i32; L1];
            for v in 0..V {
                let mut t = _mm256_loadu_si256(b.add(v));
                for k in 0..U {
                    t = _mm256_add_epi32(t, s[V * k + v]);
                }
                _mm256_storeu_si256(y.as_mut_ptr().add(8 * v).cast(), t);
            }
            y
        }
    }

    #[inline(always)]
    pub unsafe fn layer2<const VNNI: bool>(head: &Head, x: &[u8; 2 * L1]) -> [i32; L2] {
        const { assert!(L2 == 32) };
        unsafe {
            let w = head.l2_w.as_ptr().cast::<i8>();
            let x = x.as_ptr().cast::<i32>();
            let b = head.l2_b.as_ptr().cast::<__m256i>();
            let mut s = [_mm256_loadu_si256(b), _mm256_loadu_si256(b.add(1)), _mm256_loadu_si256(b.add(2)), _mm256_loadu_si256(b.add(3))];
            if !VNNI && head.narrow[1] {
                for j in (0..2 * L1 / 4).step_by(4) {
                    let x = std::array::from_fn(|k| _mm256_set1_epi32(x.add(j + k).read_unaligned()));
                    for r in 0..4 {
                        s[r] = dot_four(s[r], x, std::array::from_fn(|k| w.add((j + k) * 4 * L2 + 32 * r)));
                    }
                }
            } else {
                for j in 0..2 * L1 / 4 {
                    let xj = _mm256_set1_epi32(x.add(j).read_unaligned());
                    for r in 0..4 {
                        s[r] = dot::<VNNI>(s[r], xj, w.add(j * 4 * L2 + 32 * r));
                    }
                }
            }
            let mut y = [0i32; L2];
            for r in 0..4 {
                _mm256_storeu_si256(y.as_mut_ptr().add(8 * r).cast(), s[r]);
            }
            y
        }
    }
}

/// The kernels for AVX-512 with VNNI and VBMI2 (`build.rs` names them all).
/// They take the place of the ones in `avx2`, with registers twice as wide
/// and twice as many of them.
#[cfg(avx512)]
mod avx512 {
    use super::*;
    use core::arch::x86_64::*;

    /// `out = src + Σadd - Σsub` (`apply_rows`). The values below
    /// `THREAT_HIDDEN`, which every row reaches, and those above it, which
    /// only piece rows reach, each go in tiles as large as the registers
    /// allow: with threat rows of 192 one tile of 6 registers, then one of 18
    /// at 768, or 14 and 12 at 1,024 (one of 26 fits, but measured slower).
    #[inline(always)]
    pub unsafe fn apply(out: *mut i16, src: *const i16, add: &[*const i8], sub: &[*const i8], threat: (usize, usize)) {
        unsafe {
            span::<0, THREAT_HIDDEN>(out, src, add, sub);
            by_shape!(add, sub, threat, |pa, ps| span::<THREAT_HIDDEN, HIDDEN>(out, src, pa, ps));
        }
    }

    /// The values `FROM..TO` of `apply`.
    #[inline(always)]
    pub unsafe fn span<const FROM: usize, const TO: usize>(out: *mut i16, src: *const i16, add: &[*const i8], sub: &[*const i8]) {
        const { assert!(FROM % 64 == 0 && TO % 64 == 0) };
        let mut o = FROM;
        unsafe {
            while o + 832 <= TO {
                tile::<14>(out, src, o, add, sub);
                tile::<12>(out, src, o + 448, add, sub);
                o += 832;
            }
            while o + 576 <= TO {
                tile::<18>(out, src, o, add, sub);
                o += 576;
            }
            while o + 192 <= TO {
                tile::<6>(out, src, o, add, sub);
                o += 192;
            }
            while o < TO {
                tile::<2>(out, src, o, add, sub);
                o += 64;
            }
        }
    }

    /// The signs of a pair of rows: bit 0 of the index for the first, bit 1
    /// for the second, set for a row to take away.
    #[repr(align(64))]
    struct Signs([i8; 64]);
    static SIGNS: [Signs; 4] = {
        let mut t = [const { Signs([1; 64]) }; 4];
        let mut i = 0;
        while i < 4 * 64 {
            if i / 64 >> (i % 2) & 1 != 0 {
                t[i / 64].0[i % 64] = -1;
            }
            i += 1;
        }
        t
    };

    /// What fills the last pair when the number of rows is odd: zeros, as
    /// stored.
    #[repr(align(64))]
    struct Zeros([i8; HIDDEN]);
    static ZEROS: Zeros = Zeros([OFFSET; HIDDEN]);

    /// The 32 x `R` values from `o` on, held in registers while every row is
    /// added.
    ///
    /// Rows go in interleaved pairs as in `avx2::rows_into`, but in one loop,
    /// those to add before those to take away, with the signs in the
    /// multiply-add: loops of their own for each kind have random lengths,
    /// which the processor mispredicts. The multiply-add wants the rows
    /// unsigned, so they are stored 128 too high (`OFFSET`), and what that
    /// adds in all is taken back at the start.
    #[inline(always)]
    unsafe fn tile<const R: usize>(out: *mut i16, src: *const i16, o: usize, add: &[*const i8], sub: &[*const i8]) {
        unsafe {
            let (plus, n) = (add.len(), add.len() + sub.len());
            let pairs = n.div_ceil(2);
            let raised = 128 * (2 * pairs as i32 - 2 * sub.len() as i32);
            let back = _mm512_set1_epi16(-raised as i16);
            let mut acc: [__m512i; R] =
                std::array::from_fn(|r| _mm512_add_epi16(back, _mm512_loadu_si512(src.add(o + 32 * r).cast())));
            let zeros = ZEROS.0.as_ptr();
            // Row k and whether it is taken away, by selection, not branches.
            let rest = sub.as_ptr().wrapping_sub(plus);
            let row = |k: usize| {
                let minus = k >= plus;
                let list = std::hint::select_unpredictable(minus, rest, add.as_ptr());
                (std::ptr::with_exposed_provenance::<i8>((*list.wrapping_add(k)).addr()), minus as usize)
            };
            for p in 0..pairs {
                let (x, minus_x) = row(2 * p);
                let last = 2 * p + 1 == n;
                let (y, minus_y) = if last { (zeros, 0) } else { row(2 * p + 1) };
                let signs = _mm512_load_si512(SIGNS.get_unchecked(minus_x | minus_y << 1).0.as_ptr().cast());
                for m in 0..R / 2 {
                    let a = _mm512_loadu_si512(x.add(o + 64 * m).cast());
                    let b = _mm512_loadu_si512(y.add(o + 64 * m).cast());
                    acc[2 * m] = _mm512_add_epi16(acc[2 * m], _mm512_maddubs_epi16(_mm512_unpacklo_epi8(a, b), signs));
                    acc[2 * m + 1] = _mm512_add_epi16(acc[2 * m + 1], _mm512_maddubs_epi16(_mm512_unpackhi_epi8(a, b), signs));
                }
            }
            for r in 0..R {
                _mm512_storeu_si512(out.add(o + 32 * r).cast(), acc[r]);
            }
        }
    }

    /// The pairwise products of one view (`avx2::transform`).
    #[inline(always)]
    pub unsafe fn transform(acc: *const i16, l1: &mut Input, base: usize) {
        unsafe {
            let zero = _mm512_setzero_si512();
            let top = _mm512_set1_epi16(255);
            let load = |i: usize| _mm512_loadu_si512(acc.add(i).cast());
            let h = HIDDEN / 2;
            for j in (0..h).step_by(64) {
                let half = |i: usize| {
                    let a = _mm512_slli_epi16::<6>(_mm512_min_epi16(_mm512_max_epi16(load(i), zero), top));
                    _mm512_mulhrs_epi16(a, _mm512_min_epi16(load(h + i), top))
                };
                let v = _mm512_packus_epi16(half(j), half(j + 32));
                _mm512_storeu_si512(l1.bytes().add(base + j).cast(), v);
                let mask = _mm512_test_epi32_mask(v, v);
                l1.bits.as_mut_ptr().add((base + j) / 32).cast::<u16>().write_unaligned(mask);
            }
        }
    }

    /// `avx2::list_blocks`, 16 blocks at a time.
    #[inline(always)]
    unsafe fn list_blocks(l1: &Input, list: *mut u16) -> usize {
        unsafe {
            let first = _mm256_setr_epi16(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
            let mut n = 0;
            for i in 0..HIDDEN / 64 {
                let mask = l1.bits.as_ptr().add(2 * i).cast::<u16>().read_unaligned();
                let blocks = _mm256_add_epi16(first, _mm256_set1_epi16(16 * i as i16));
                _mm256_storeu_si256(list.add(n).cast(), _mm256_maskz_compress_epi16(mask, blocks));
                n += mask.count_ones() as usize;
            }
            n
        }
    }

    /// `super::output`: the first layer as `avx2::layer1` has it, a block
    /// into one register (two at L1 = 32), then the rest without leaving the
    /// registers.
    #[inline(always)]
    pub unsafe fn output(head: &Head, l1: &Input) -> i64 {
        const V: usize = L1 / 16;
        const U: usize = 4;
        const { assert!((L1 == 16 || L1 == 32) && L2 == 32) };
        unsafe {
            let mut list = MaybeUninit::<[u16; HIDDEN / 4 + 16]>::uninit();
            let list = list.as_mut_ptr().cast::<u16>();
            let n = list_blocks(l1, list);
            _mm_storel_epi64(list.add(n).cast(), _mm_set1_epi16((HIDDEN / 4) as i16));
            let w = (head as *const Head).cast::<i8>();
            const { assert!(std::mem::offset_of!(Head, l1_w) == 0 && std::mem::offset_of!(Input, bytes) == 0) };
            const { assert!(std::mem::offset_of!(Input, zero) == HIDDEN) };
            let x = (l1 as *const Input).cast::<i32>();
            let load = |p: *const i8| _mm512_loadu_si512(p.cast());
            let mut s = [[_mm512_setzero_si512(); V]; U];
            let mut at = 0;
            while at < n {
                for k in 0..U {
                    let i = *list.add(at + k) as usize;
                    let xi = _mm512_set1_epi32(x.add(i).read_unaligned());
                    for v in 0..V {
                        s[k][v] = _mm512_dpbusd_epi32(s[k][v], xi, load(w.add(i * 4 * L1 + 64 * v)));
                    }
                }
                at += U;
            }
            let round = _mm512_set1_epi32(32);
            let top = _mm512_set1_epi32(127);
            let zero = _mm512_setzero_si512();
            // A sum in 8128ths, or in the second layer's units, to 0..=127.
            let clip = |y: __m512i| {
                _mm512_min_epi32(_mm512_max_epi32(_mm512_srai_epi32::<6>(_mm512_add_epi32(y, round)), zero), top)
            };
            #[repr(align(64))]
            struct Lanes<T>(T);
            let mut hidden = Lanes([0u8; 2 * L1]);
            let mut y1 = Lanes([0i32; L1]);
            for v in 0..V {
                let mut y = load(head.l1_b.as_ptr().add(16 * v).cast());
                y = _mm512_add_epi32(y, _mm512_add_epi32(_mm512_add_epi32(s[0][v], s[1][v]), _mm512_add_epi32(s[2][v], s[3][v])));
                _mm512_store_si512(y1.0.as_mut_ptr().add(16 * v).cast(), y);
                // At most 16383, so its square is one 16-bit multiply-add.
                let m = _mm512_min_epi32(_mm512_abs_epi32(y), _mm512_set1_epi32(16383));
                let square = _mm512_add_epi32(_mm512_madd_epi16(m, m), _mm512_set1_epi32(1 << (SQUARE_SHIFT - 1)));
                let square = _mm512_min_epi32(_mm512_srli_epi32::<SQUARE_SHIFT>(square), top);
                let p = hidden.0.as_mut_ptr();
                _mm_store_si128(p.add(16 * v).cast(), _mm512_cvtepi32_epi8(square));
                _mm_store_si128(p.add(L1 + 16 * v).cast(), _mm512_cvtepi32_epi8(clip(y)));
            }
            let w = head.l2_w.as_ptr().cast::<i8>();
            let b = head.l2_b.as_ptr().cast::<i8>();
            let mut t = [[load(b), load(b.add(64))], [zero; 2]];
            for j in 0..2 * L1 / 4 {
                let xj = _mm512_set1_epi32(hidden.0.as_ptr().cast::<i32>().add(j).read());
                for r in 0..2 {
                    t[j % 2][r] = _mm512_dpbusd_epi32(t[j % 2][r], xj, load(w.add(j * 4 * L2 + 64 * r)));
                }
            }
            // Activations of 0..=127 times weights of 16 bits (held in 32).
            let out = |r: usize| {
                let weights = load(head.l3_w.as_ptr().add(16 * r).cast());
                _mm512_madd_epi16(clip(_mm512_add_epi32(t[0][r], t[1][r])), weights)
            };
            let sum = _mm512_reduce_add_epi32(_mm512_add_epi32(out(0), out(1)));
            sum as i64 + head.l3_b as i64 + 16 * y1.0[L1 - 1] as i64
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use super::*;
    use core::arch::aarch64::*;

    /// `out = src + Σadd - Σsub` (`apply_rows`): the values below
    /// `THREAT_HIDDEN`, which every row reaches, then the others, which only
    /// piece rows reach.
    #[cfg(threats)]
    #[inline(always)]
    pub unsafe fn apply(out: *mut i16, src: *const i16, add: &[*const i8], sub: &[*const i8], threat: (usize, usize)) {
        unsafe {
            span(out, src, 0, THREAT_HIDDEN, add, sub);
            if THREAT_HIDDEN < HIDDEN {
                by_shape!(add, sub, threat, |pa, ps| span(out, src, THREAT_HIDDEN, HIDDEN, pa, ps));
            }
        }
    }

    /// The values `from..to` (multiples of 64), a tile of 128 (the last one
    /// may be 64) held in registers while every row is added: the loops over
    /// the rows run once per tile instead of once per 16 values.
    #[cfg(threats)]
    #[inline(always)]
    pub unsafe fn span(out: *mut i16, src: *const i16, from: usize, to: usize, add: &[*const i8], sub: &[*const i8]) {
        let mut o = from;
        unsafe {
            while o + 128 <= to {
                tile::<16>(out, src, o, add, sub);
                o += 128;
            }
            if o < to {
                tile::<8>(out, src, o, add, sub);
            }
        }
    }

    /// The 8 x `R` values from `o` on, returned as well.
    #[cfg(threats)]
    #[inline(always)]
    unsafe fn tile<const R: usize>(out: *mut i16, src: *const i16, o: usize, add: &[*const i8], sub: &[*const i8]) -> [int16x8_t; R] {
        unsafe {
            let mut acc: [int16x8_t; R] = std::array::from_fn(|r| vld1q_s16(src.add(o + 8 * r)));
            rows_into(&mut acc, o, add, sub);
            for r in 0..R {
                vst1q_s16(out.add(o + 8 * r), acc[r]);
            }
            acc
        }
    }

    /// Add every row to the registers `acc`, which hold the 8 x `R`
    /// accumulator values from `o` on. Rows go in pairs where they can: one
    /// widening subtract (or add) of two rows of bytes gives their exact
    /// 16-bit difference (sum), so a pair costs one widening and one add
    /// instead of two widening adds.
    #[cfg(threats)]
    #[inline(always)]
    unsafe fn rows_into<const R: usize>(acc: &mut [int16x8_t; R], o: usize, add: &[*const i8], sub: &[*const i8]) {
        unsafe {
            let n = add.len().min(sub.len());
            for k in 0..n {
                let (a, s) = (add.get_unchecked(k).add(o), sub.get_unchecked(k).add(o));
                for q in 0..R / 2 {
                    let (x, y) = (vld1q_s8(a.add(16 * q)), vld1q_s8(s.add(16 * q)));
                    acc[2 * q] = vaddq_s16(acc[2 * q], vsubl_s8(vget_low_s8(x), vget_low_s8(y)));
                    acc[2 * q + 1] = vaddq_s16(acc[2 * q + 1], vsubl_high_s8(x, y));
                }
            }
            same_sign::<R, true>(acc, o, add, n);
            same_sign::<R, false>(acc, o, sub, n);
        }
    }

    /// Add (`PLUS`) or subtract `rows[k..]`, in pairs (`rows_into`).
    #[cfg(threats)]
    #[inline(always)]
    unsafe fn same_sign<const R: usize, const PLUS: bool>(acc: &mut [int16x8_t; R], o: usize, rows: &[*const i8], mut k: usize) {
        unsafe {
            while k + 1 < rows.len() {
                let (a, b) = (rows.get_unchecked(k).add(o), rows.get_unchecked(k + 1).add(o));
                for q in 0..R / 2 {
                    let (x, y) = (vld1q_s8(a.add(16 * q)), vld1q_s8(b.add(16 * q)));
                    let (lo, hi) = (vaddl_s8(vget_low_s8(x), vget_low_s8(y)), vaddl_high_s8(x, y));
                    if PLUS {
                        acc[2 * q] = vaddq_s16(acc[2 * q], lo);
                        acc[2 * q + 1] = vaddq_s16(acc[2 * q + 1], hi);
                    } else {
                        acc[2 * q] = vsubq_s16(acc[2 * q], lo);
                        acc[2 * q + 1] = vsubq_s16(acc[2 * q + 1], hi);
                    }
                }
                k += 2;
            }
            if k < rows.len() {
                let a = rows.get_unchecked(k).add(o);
                for q in 0..R / 2 {
                    let x = vld1q_s8(a.add(16 * q));
                    if PLUS {
                        acc[2 * q] = vaddw_s8(acc[2 * q], vget_low_s8(x));
                        acc[2 * q + 1] = vaddw_high_s8(acc[2 * q + 1], x);
                    } else {
                        acc[2 * q] = vsubw_s8(acc[2 * q], vget_low_s8(x));
                        acc[2 * q + 1] = vsubw_high_s8(acc[2 * q + 1], x);
                    }
                }
            }
        }
    }

    /// `apply` and the pairwise products of the result, to `l1` from `base`
    /// on, in one pass.
    #[cfg(threats)]
    #[inline(always)]
    pub unsafe fn update_transform(
        out: *mut i16,
        src: *const i16,
        add: &[*const i8],
        sub: &[*const i8],
        threat: (usize, usize),
        l1: &mut Input,
        base: usize,
    ) {
        unsafe { by_shape!(add, sub, threat, |pa, ps| fused(out, src, (add, sub), (pa, ps), l1, base)) }
    }

    /// `update_transform` given every row and the piece rows, 64 values of
    /// each half at a time (32 if they do not divide it).
    #[cfg(threats)]
    #[inline(always)]
    unsafe fn fused(
        out: *mut i16,
        src: *const i16,
        all: (&[*const i8], &[*const i8]),
        pieces: (&[*const i8], &[*const i8]),
        l1: &mut Input,
        base: usize,
    ) {
        const H: usize = HIDDEN / 2;
        const T: usize = if H % 64 == 0 { 64 } else { 32 };
        unsafe {
            let half = |o: usize| {
                let (add, sub) = if o < THREAT_HIDDEN { all } else { pieces };
                tile::<{ T / 8 }>(out, src, o, add, sub)
            };
            for jt in (0..H).step_by(T) {
                let (a, b) = (half(jt), half(H + jt));
                for g in 0..T / 32 {
                    let product = |r: usize| product((a[r], a[r + 1]), (b[r], b[r + 1]));
                    store(l1, base + jt + 32 * g, product(4 * g), product(4 * g + 2));
                }
            }
        }
    }

    /// 16 products of accumulator values.
    #[inline(always)]
    unsafe fn product((a0, a1): (int16x8_t, int16x8_t), (b0, b1): (int16x8_t, int16x8_t)) -> uint8x16_t {
        unsafe {
            // Saturating to bytes clamps to 0..=255.
            let a = vqmovun_high_s16(vqmovun_s16(a0), a1);
            let b = vqmovun_high_s16(vqmovun_s16(b0), b1);
            let lo = vrshrq_n_u16::<9>(vmull_u8(vget_low_u8(a), vget_low_u8(b)));
            let hi = vrshrq_n_u16::<9>(vmull_high_u8(a, b));
            vuzp1q_u8(vreinterpretq_u8_u16(lo), vreinterpretq_u8_u16(hi))
        }
    }

    /// Write 32 products to `l1` from `byte` on, and which blocks of theirs
    /// are not zero.
    #[inline(always)]
    unsafe fn store(l1: &mut Input, byte: usize, lo: uint8x16_t, hi: uint8x16_t) {
        unsafe {
            static BITS: [u16; 8] = [1, 2, 4, 8, 16, 32, 64, 128];
            vst1q_u8_x2(l1.bytes().add(byte), uint8x16x2_t(lo, hi));
            let (lo, hi) = (vreinterpretq_u32_u8(lo), vreinterpretq_u32_u8(hi));
            let nonzero = vmovn_high_u32(vmovn_u32(vtstq_u32(lo, lo)), vtstq_u32(hi, hi));
            l1.mark(vaddvq_u16(vandq_u16(nonzero, vld1q_u16(BITS.as_ptr()))) as u8, byte);
        }
    }

    /// The products of one view, whose 16 accumulator values at `i` are
    /// `acc(i)`, called once for each `i`.
    #[inline(always)]
    pub unsafe fn transform(l1: &mut Input, base: usize, mut acc: impl FnMut(usize) -> (int16x8_t, int16x8_t)) {
        let h = HIDDEN / 2;
        unsafe {
            for j in (0..h).step_by(32) {
                let lo = product(acc(j), acc(h + j));
                let hi = product(acc(j + 16), acc(h + j + 16));
                store(l1, base + j, lo, hi);
            }
        }
    }

    /// `sum` plus the dot products of each 4 bytes of `x` (0..=127, so
    /// they read the same as signed) with those of `w`.
    #[inline(always)]
    unsafe fn dot<const DOT: bool>(sum: int32x4_t, x: int8x16_t, w: *const i8) -> int32x4_t {
        unsafe {
            let w = vld1q_s8(w);
            if DOT {
                vdotq_s32(sum, x, w)
            } else {
                let p = vpaddq_s16(vmull_s8(vget_low_s8(x), vget_low_s8(w)), vmull_high_s8(x, w));
                vpadalq_s16(sum, p)
            }
        }
    }

    #[inline(always)]
    pub unsafe fn layer1<const DOT: bool>(head: &Head, l1: &Input) -> [i32; L1] {
        // V vectors of four sums cover the outputs of one block; two blocks
        // go into separate sums (8 registers at L1 = 16, 16 at 32, of 32).
        const V: usize = L1 / 4;
        const U: usize = 2;
        const { assert!(L1 == 16 || L1 == 32) };
        unsafe {
            let w = head.l1_w.as_ptr().cast::<i8>();
            let x = l1.bytes.as_ptr().cast::<i32>();
            let mut s = [vdupq_n_s32(0); 2 * V];
            for (word, mut bits) in l1.words().enumerate() {
                macro_rules! next {
                    ($k:expr) => {{
                        if bits == 0 {
                            break;
                        }
                        let i = word * 64 + bits.trailing_zeros() as usize;
                        bits &= bits - 1;
                        let xi = vreinterpretq_s8_s32(vdupq_n_s32(x.add(i).read_unaligned()));
                        for r in 0..V {
                            s[V * $k + r] = dot::<DOT>(s[V * $k + r], xi, w.add(i * 4 * L1 + 16 * r));
                        }
                    }};
                }
                loop {
                    next!(0);
                    next!(1);
                }
            }
            let mut y = [0i32; L1];
            for r in 0..V {
                let b = vld1q_s32(head.l1_b.as_ptr().add(4 * r));
                let mut t = b;
                for k in 0..U {
                    t = vaddq_s32(t, s[V * k + r]);
                }
                vst1q_s32(y.as_mut_ptr().add(4 * r), t);
            }
            y
        }
    }

    #[inline(always)]
    pub unsafe fn layer2<const DOT: bool>(head: &Head, x: &[u8; 2 * L1]) -> [i32; L2] {
        const { assert!(L2 == 32) };
        unsafe {
            let w = head.l2_w.as_ptr().cast::<i8>();
            let x = x.as_ptr().cast::<i32>();
            let mut s = [vdupq_n_s32(0); 8];
            for r in 0..8 {
                s[r] = vld1q_s32(head.l2_b.as_ptr().add(4 * r));
            }
            for j in 0..2 * L1 / 4 {
                let xj = vreinterpretq_s8_s32(vdupq_n_s32(x.add(j).read_unaligned()));
                for r in 0..8 {
                    s[r] = dot::<DOT>(s[r], xj, w.add(j * 4 * L2 + 16 * r));
                }
            }
            let mut y = [0i32; L2];
            for r in 0..8 {
                vst1q_s32(y.as_mut_ptr().add(4 * r), s[r]);
            }
            y
        }
    }
}

/// A network of random weights in the ranges a trained one uses, for
/// testing the bookkeeping.
#[cfg(test)]
pub fn random_network(seed: u64) -> Box<super::Network> {
    let bytes: Vec<u8> = (0..super::PARTS).flat_map(|i| random_file(seed + i as u64, Some(i))).collect();
    let mut net = Box::<super::Network>::new_uninit();
    // SAFETY: `write` fills it or fails.
    unsafe {
        super::write(&bytes, net.as_mut_ptr()).unwrap();
        net.assume_init()
    }
}

/// The file of such a network, which answers for the boards of that `part` of
/// the build, or for all.
#[cfg(test)]
pub(super) fn random_file(mut seed: u64, part: Option<usize>) -> Vec<u8> {
    use super::{HEADER, MAGIC, VERSION};
    let start = seed;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut uniform = |reach: i64| (next() % (2 * reach as u64 + 1)) as i64 - reach;
    let mut bytes = Vec::with_capacity(HEADER + super::BODY);
    bytes.extend_from_slice(MAGIC);
    let l1 = if L1 == 16 { 0 } else { (L1 as u32) << 16 };
    for word in [VERSION, HIDDEN as u32, INPUT_BUCKETS as u32, OUTPUT_BUCKETS as u32 | l1] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(52, 0);
    bytes.extend_from_slice(&(400u32 * 1024).to_le_bytes());
    #[cfg(threats)]
    {
        #[cfg(pawn_pairs)]
        bytes.extend_from_slice(&super::PAIR_WORD.to_le_bytes());
        #[cfg(not(pawn_pairs))]
        bytes.extend_from_slice(&super::THREAT_SET.to_le_bytes());
        let width = if THREAT_HIDDEN == HIDDEN { 0 } else { THREAT_HIDDEN as u32 };
        bytes.extend_from_slice(&width.to_le_bytes());
    }
    bytes.resize(HEADER, 0);
    for _ in 0..INPUT_BUCKETS * 768 * HIDDEN {
        bytes.push(uniform(60) as i8 as u8);
    }
    for _ in 0..HIDDEN {
        bytes.extend_from_slice(&(uniform(300) as i16 + 100).to_le_bytes());
    }
    for _ in 0..OUTPUT_BUCKETS {
        (0..L1 * HIDDEN).for_each(|_| bytes.push(uniform(127) as i8 as u8));
        (0..L1).for_each(|_| bytes.extend_from_slice(&(uniform(20_000) as i32).to_le_bytes()));
        (0..L2 * 2 * L1).for_each(|_| bytes.push(uniform(127) as i8 as u8));
        (0..L2).for_each(|_| bytes.extend_from_slice(&(uniform(5_000) as i32).to_le_bytes()));
        (0..L2).for_each(|_| bytes.extend_from_slice(&(uniform(3_000) as i16).to_le_bytes()));
        bytes.extend_from_slice(&(uniform(50_000) as i32).to_le_bytes());
    }
    #[cfg(threats)]
    for _ in 0..crate::threats::FEATURES * THREAT_HIDDEN {
        bytes.push(uniform(20) as i8 as u8);
    }
    #[cfg(pawn_pairs)]
    for _ in 0..crate::pawn_pairs::FEATURES * THREAT_HIDDEN {
        bytes.push(uniform(20) as i8 as u8);
    }
    super::with_random_maps(bytes, start, part)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng(mut seed: u64) -> impl FnMut() -> u64 {
        move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        }
    }

    fn random_acc(next: &mut impl FnMut() -> u64) -> Box<[i16; HIDDEN]> {
        let edges = [i16::MIN, -300, -1, 0, 1, 2, 127, 254, 255, 256, 3000, i16::MAX];
        let mut acc = Box::new([0i16; HIDDEN]);
        for v in acc.iter_mut() {
            let r = next();
            *v = match r % 8 {
                0 => edges[(r >> 8) as usize % edges.len()],
                1..=3 => -(((r >> 16) % 200) as i16),
                _ => ((r >> 16) % 400) as i16 - 60,
            };
        }
        acc
    }

    /// The bytes of `l1` from `base` on, each where `slot` puts it, and its
    /// set of blocks there, against the formula.
    fn check(acc: &[i16; HIDDEN], l1: &mut Input, base: usize) {
        let h = HIDDEN / 2;
        let bytes = unsafe { std::slice::from_raw_parts(l1.bytes(), HIDDEN) };
        for j in 0..h {
            let (a, b) = (acc[j].clamp(0, 255) as u32, acc[j + h].clamp(0, 255) as u32);
            assert_eq!(bytes[slot(base + j)] as u32, (a * b + 256) >> 9, "product {j}");
        }
        let range = base / 4..(base + h) / 4;
        let expected: Vec<usize> = range.clone().filter(|&b| bytes[4 * b..4 * b + 4] != [0; 4]).collect();
        let marked: Vec<usize> = l1.blocks().filter(|b| range.contains(b)).collect();
        assert_eq!(marked, expected);
    }

    /// `slot` only reorders bytes within their 32, keeping blocks of four whole.
    #[test]
    fn slot_is_a_permutation_of_whole_blocks() {
        let mut seen = vec![false; HIDDEN];
        for i in 0..HIDDEN {
            let s = slot(i);
            let group = if cfg!(avx512) { 64 } else { 32 };
            assert!(s / group == i / group && s % 4 == i % 4 && !seen[s]);
            seen[s] = true;
        }
    }

    /// Every vector version of the products and their block list agrees with
    /// the plain formula, for any accumulator.
    #[test]
    fn transform_matches_formula() {
        let mut next = rng(0x2545_F491_4F6C_DD1D);
        for _ in 0..200 {
            let (a, b) = (random_acc(&mut next), random_acc(&mut next));
            let mut l1 = Input::new();
            transform(&a, &mut l1, 0);
            transform(&b, &mut l1, HIDDEN / 2);
            check(&a, &mut l1, 0);
            check(&b, &mut l1, HIDDEN / 2);
            assert!(l1.blocks().all(|b| b < HIDDEN / 4));
        }
    }

    /// The fused update leaves the accumulator of the plain update and the
    /// products of `transform` over it.
    #[cfg(not(avx512))]
    #[test]
    fn update_transform_matches_update_then_transform() {
        let mut next = rng(0x9E37_79B9_7F4A_7C15);
        let mut row = || -> Box<[i8; HIDDEN]> {
            let mut r = Box::new([0i8; HIDDEN]);
            r.iter_mut().for_each(|x| *x = (next() % 255) as i8);
            r
        };
        let (a1, a2, s1, s2) = (row(), row(), row(), row());
        let src = random_acc(&mut rng(7)).map(|v| v.clamp(-20_000, 20_000));
        let mut out = [0i16; HIDDEN];
        let mut l1 = Input::new();
        update_transform(&mut out, &src, [&*a1, &*a2], [&*s1, &*s2], &mut l1, HIDDEN / 2);
        let mut plain = src;
        for i in 0..HIDDEN {
            plain[i] += a1[i] as i16 + a2[i] as i16 - s1[i] as i16 - s2[i] as i16;
        }
        assert!(out == plain);
        check(&plain, &mut l1, HIDDEN / 2);
    }

    /// The row kernels of the threat build add threat rows to the first
    /// THREAT_HIDDEN values only and piece rows to all of them, for any
    /// number of each, fused with the products or not. Past THREAT_HIDDEN
    /// the threat rows here hold 127s that a kernel must never read.
    #[cfg(threats)]
    #[test]
    fn row_kernels_keep_threat_rows_to_their_width() {
        let mut next = rng(0xC0FF_EE11_2233_4455);
        // 0..4 threat rows to add, 4..8 to remove, 8..11 piece rows to add, 11..14 to remove.
        let natural: Vec<[i8; HIDDEN]> = (0..14)
            .map(|k| std::array::from_fn(|i| if k < 8 && i >= THREAT_HIDDEN { 127 } else { ((next() % 255) as i16 - 127) as i8 }))
            .collect();
        let rows: Vec<[i8; HIDDEN]> = natural
            .iter()
            .map(|n| {
                let mut r = [0i8; HIDDEN];
                (0..HIDDEN).for_each(|i| r[stored(i)] = n[i] ^ OFFSET);
                r
            })
            .collect();
        let src = random_acc(&mut next).map(|v| v.clamp(-20_000, 20_000));
        for ta in 0..5 {
            for ts in 0..5 {
                for pa in 0..4 {
                    for ps in 0..4 {
                        let add: Vec<*const i8> = (0..ta).chain(8..8 + pa).map(|k| rows[k].as_ptr()).collect();
                        let sub: Vec<*const i8> = (4..4 + ts).chain(11..11 + ps).map(|k| rows[k].as_ptr()).collect();
                        let mut want = src;
                        for i in 0..HIDDEN {
                            let reach = |k: usize| k >= 8 || i < THREAT_HIDDEN;
                            for k in (0..ta).chain(8..8 + pa).filter(|&k| reach(k)) {
                                want[i] = want[i].wrapping_add(natural[k][i] as i16);
                            }
                            for k in (4..4 + ts).chain(11..11 + ps).filter(|&k| reach(k)) {
                                want[i] = want[i].wrapping_sub(natural[k][i] as i16);
                            }
                        }
                        let mut out = [0i16; HIDDEN];
                        apply_rows(&mut out, &src, &add, &sub, (ta, ts));
                        assert!(out == want, "apply_rows, {ta} + {pa} added, {ts} + {ps} removed");
                        let mut out = [0i16; HIDDEN];
                        let mut l1 = Input::new();
                        update_transform_rows(&mut out, &src, &add, &sub, (ta, ts), &mut l1, HIDDEN / 2);
                        assert!(out == want, "update_transform_rows, {ta} + {pa} added, {ts} + {ps} removed");
                        check(&want, &mut l1, HIDDEN / 2);
                    }
                }
            }
        }
    }

    /// The layers in vector form give the integers of the plain loops.
    #[test]
    fn output_matches_scalar() {
        let net = random_network(0x5EED);
        let mut next = rng(99);
        for round in 0..100 {
            let (a, b) = (random_acc(&mut next), random_acc(&mut next));
            let mut l1 = Input::new();
            transform(&a, &mut l1, 0);
            transform(&b, &mut l1, HIDDEN / 2);
            let head = &net.parts[0].heads[round % OUTPUT_BUCKETS];
            assert_eq!(layer1::<false>(head, &l1), scalar::layer1(head, &l1));
            // With dot products where the processor has them, and with AVX-512.
            assert_eq!(output(head, &l1), output_by_layers::<false>(head, &l1));
            let x: [u8; 2 * L1] = std::array::from_fn(|_| (next() % 128) as u8);
            assert_eq!(layer2::<false>(head, &x), scalar::layer2(head, &x));
        }
    }

    /// Weights as large as sums of 16 bits allow give the integers of the plain
    /// loops too, with every input at its largest; one more, and they are not taken
    /// for such.
    #[cfg(target_feature = "avx2")]
    #[test]
    fn sums_in_16_bits_hold_the_largest() {
        let mut net = random_network(0x16B1);
        let mut next = rng(7);
        let head = &mut net.parts[0].heads[0];
        // Two weights of each of four blocks: 127 * 8 * 32 = 32512.
        for round in 0..60 {
            let reach = 32;
            let mut weight = || match round % 3 {
                0 => reach,
                1 => -reach,
                _ => (next() % (2 * reach as u64 + 1)) as i8 - reach,
            };
            head.l1_w.iter_mut().flatten().for_each(|w| *w = weight());
            head.l2_w.iter_mut().flatten().for_each(|w| *w = weight());
            head.narrow = head.sums_in_16_bits();
            assert_eq!(head.narrow, [true; 2]);
            let mut l1 = Input::new();
            // From no block that is not zero to all of them.
            let full = [0, 1, 50, 99, 100][round / 3 % 5];
            for byte in (0..HIDDEN).step_by(32) {
                let v: [u32; 8] = std::array::from_fn(|_| if next() % 100 < full { 0x7F7F_7F7F } else { 0 });
                unsafe { l1.bytes().add(byte).cast::<[u32; 8]>().write_unaligned(v) };
                l1.mark((0..8).map(|k| ((v[k] != 0) as u8) << k).sum(), byte);
            }
            assert_eq!(layer1::<false>(head, &l1), scalar::layer1(head, &l1));
            let x = [127; 2 * L1];
            assert_eq!(layer2::<false>(head, &x), scalar::layer2(head, &x));
        }
        // Four blocks far apart whose products leave the 16 bits, up or down.
        for sign in [1, -1] {
            head.l1_w = [[0; 4 * L1]; HIDDEN / 4];
            head.l2_w = [[0; 4 * L2]; 2 * L1 / 4];
            for b in [3, 40, 41, HIDDEN / 4 - 1] {
                head.l1_w[b][6..8].fill(33 * sign);
            }
            head.l2_w[4..8].iter_mut().for_each(|b| b[10..12].fill(33 * sign));
            assert_eq!(head.sums_in_16_bits(), [false; 2]);
            head.l1_w[40][6] = 0;
            head.l2_w[5][11] = 0;
            assert_eq!(head.sums_in_16_bits(), [true; 2]);
        }
    }
}
