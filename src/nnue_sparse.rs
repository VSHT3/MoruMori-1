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
//! Everything is integer arithmetic that every version (AVX2 with or
//! without VNNI, NEON, plain Rust) computes exactly alike, and that
//! `integer_eval_sparse` in train/train.py reproduces.

use super::{HIDDEN, INPUT_BUCKETS, Network, Weight};
#[cfg(test)]
use super::OUTPUT_BUCKETS;
use std::mem::MaybeUninit;

pub const L1: usize = 16;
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
    /// First layer by blocks of four inputs: block j holds, for each output
    /// o in turn, the weights of inputs 4j..4j+4 (the order of VNNI and of
    /// the dot-product instructions).
    l1_w: [[i8; 4 * L1]; HIDDEN / 4],
    l1_b: [i32; L1],
    /// Second layer, by blocks the same way.
    l2_w: [[i8; 4 * L2]; 2 * L1 / 4],
    l2_b: [i32; L2],
    l3_w: [i32; L2],
    l3_b: i32,
}

/// The first layer's input and the list of its blocks of four that are not
/// zero. Written before it is read, so it starts uninitialised.
#[repr(C, align(64))]
pub struct Input {
    bytes: MaybeUninit<[u8; HIDDEN]>,
    /// Up to 8 entries are written past the last one.
    nnz: MaybeUninit<[u16; HIDDEN / 4 + 8]>,
    n: usize,
}

/// For each 8-bit mask, the positions of its set bits.
static NNZ_TABLE: [[u16; 8]; 256] = {
    let mut t = [[0; 8]; 256];
    let mut m = 0;
    while m < 256 {
        let (mut bit, mut k) = (0, 0);
        while bit < 8 {
            if m >> bit & 1 != 0 {
                t[m][k] = bit as u16;
                k += 1;
            }
            bit += 1;
        }
        m += 1;
    }
    t
};

impl Input {
    #[inline(always)]
    pub fn new() -> Input {
        const { assert!(HIDDEN % 64 == 0) };
        Input { bytes: MaybeUninit::uninit(), nnz: MaybeUninit::uninit(), n: 0 }
    }

    #[inline(always)]
    fn bytes(&mut self) -> *mut u8 {
        self.bytes.as_mut_ptr().cast()
    }

    #[inline(always)]
    fn nnz(&mut self) -> *mut u16 {
        self.nnz.as_mut_ptr().cast()
    }

    #[inline(always)]
    fn list(&self) -> &[u16] {
        unsafe { std::slice::from_raw_parts(self.nnz.as_ptr().cast(), self.n) }
    }
}

/// Writes the blocks `block + k` for the bits k set in `mask` (8 bits) to
/// the list `nnz`, which has `n` entries, and returns the new count. The
/// caller keeps the count in a register rather than in `Input`.
#[allow(dead_code)]
#[inline(always)]
unsafe fn record(nnz: *mut u16, n: usize, mask: u32, block: usize) -> usize {
    let t = &NNZ_TABLE[mask as usize];
    unsafe {
        let p = nnz.add(n);
        for k in 0..8 {
            *p.add(k) = block as u16 + t[k];
        }
    }
    n + mask.count_ones() as usize
}

/// Reads one bucket's layers from `body` at `at`.
fn read_head(head: &mut Head, body: &[u8], at: &mut usize) {
    let mut take = |n: usize| {
        let s = &body[*at..*at + n];
        *at += n;
        s
    };
    let int = |b: &[u8]| i32::from_le_bytes(b.try_into().unwrap());
    let w = take(L1 * HIDDEN);
    for o in 0..L1 {
        for i in 0..HIDDEN {
            head.l1_w[i / 4][o * 4 + i % 4] = w[o * HIDDEN + i] as i8;
        }
    }
    head.l1_b.iter_mut().zip(take(4 * L1).chunks_exact(4)).for_each(|(d, b)| *d = int(b));
    let w = take(L2 * 2 * L1);
    for o in 0..L2 {
        for i in 0..2 * L1 {
            head.l2_w[i / 4][o * 4 + i % 4] = w[o * 2 * L1 + i] as i8;
        }
    }
    head.l2_b.iter_mut().zip(take(4 * L2).chunks_exact(4)).for_each(|(d, b)| *d = int(b));
    head.l3_w.iter_mut().zip(take(2 * L2).chunks_exact(2)).for_each(|(d, b)| *d = i16::from_le_bytes([b[0], b[1]]) as i32);
    head.l3_b = int(take(4));
}

/// The weights of a format 3 file: input weights (8 bits), their biases (16
/// bits), then each bucket's layers: first-layer weights output by output,
/// biases (32 bits), second layer the same, last-layer weights (16 bits) and
/// bias (32 bits). `out_scale` is header word 12.
pub fn fill(net: &mut Network, body: &[u8], out_scale: u32) -> Result<(), String> {
    if !(1..=1 << 22).contains(&out_scale) {
        return Err(format!("network output scale {out_scale} out of range"));
    }
    let ft = INPUT_BUCKETS * 768 * HIDDEN;
    for (row, chunk) in net.ft_weights.iter_mut().zip(body[..ft].chunks_exact(HIDDEN)) {
        row.iter_mut().zip(chunk).for_each(|(d, &b)| *d = b as i8);
    }
    for (d, b) in net.ft_bias.iter_mut().zip(body[ft..ft + 2 * HIDDEN].chunks_exact(2)) {
        *d = i16::from_le_bytes([b[0], b[1]]);
    }
    let mut at = ft + 2 * HIDDEN;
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
    #[cfg(target_feature = "avx2")]
    unsafe {
        avx2::transform(l1, base, |i| avx2::load(acc.as_ptr().add(i)))
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        neon::transform(l1, base, |i| core::arch::aarch64::vld1q_s16(acc.as_ptr().add(i)))
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    scalar::transform(acc, l1, base)
}

/// `out = src + Σadd - Σsub`, and `transform` of the result: one pass over
/// the accumulator instead of two.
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
        neon::transform(l1, base, |i| {
            let mut v = vld1q_s16(src.as_ptr().add(i));
            for a in add {
                v = vaddq_s16(v, vmovl_s8(vld1_s8(a.as_ptr().add(i))));
            }
            for s in sub {
                v = vsubq_s16(v, vmovl_s8(vld1_s8(s.as_ptr().add(i))));
            }
            vst1q_s16(out.as_mut_ptr().add(i), v);
            v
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
        scalar::transform(out, l1, base)
    }
}

/// The network's output for the first layer's input `l1`, in `UNIT`s.
#[inline(always)]
pub fn output(head: &Head, l1: &Input) -> i64 {
    let y1 = layer1(head, l1);
    #[repr(align(32))]
    struct Hidden([u8; 2 * L1]);
    let mut x = Hidden([0; 2 * L1]);
    // Plain loops over 32-bit numbers, which the compiler turns into vector code.
    for i in 0..L1 {
        let y = y1[i].clamp(-16383, 16383);
        x.0[i] = ((y * y + (1 << (SQUARE_SHIFT - 1))) >> SQUARE_SHIFT).min(127) as u8;
        x.0[L1 + i] = ((y1[i] + 32) >> 6).clamp(0, 127) as u8;
    }
    let y2 = layer2(head, &x.0);
    let mut sum = 0i32;
    for i in 0..L2 {
        sum += ((y2[i] + 32) >> 6).clamp(0, 127) * head.l3_w[i];
    }
    sum as i64 + head.l3_b as i64 + 16 * y1[L1 - 1] as i64
}

/// The first layer over the blocks of `l1` that are not zero, with its bias.
#[inline(always)]
fn layer1(head: &Head, l1: &Input) -> [i32; L1] {
    #[cfg(target_feature = "avx2")]
    unsafe {
        avx2::layer1(head, l1)
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        neon::layer1(head, l1)
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    scalar::layer1(head, l1)
}

#[inline(always)]
fn layer2(head: &Head, x: &[u8; 2 * L1]) -> [i32; L2] {
    #[cfg(target_feature = "avx2")]
    unsafe {
        avx2::layer2(head, x)
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        neon::layer2(head, x)
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    scalar::layer2(head, x)
}

#[cfg_attr(any(target_feature = "avx2", target_arch = "aarch64"), allow(dead_code))]
mod scalar {
    use super::*;

    pub fn transform(acc: &[i16; HIDDEN], l1: &mut Input, base: usize) {
        let h = HIDDEN / 2;
        let out = l1.bytes();
        for j in 0..h {
            let a = acc[j].clamp(0, 255) as u32;
            let b = acc[j + h].clamp(0, 255) as u32;
            unsafe { *out.add(base + j) = ((a * b + 256) >> 9) as u8 };
        }
        for block in (base..base + h).step_by(4) {
            let word = unsafe { out.add(block).cast::<u32>().read_unaligned() };
            if word != 0 {
                unsafe { *l1.nnz.as_mut_ptr().cast::<u16>().add(l1.n) = (block / 4) as u16 };
                l1.n += 1;
            }
        }
    }

    /// Σ over blocks of x[4j + k] * w[j][o * 4 + k], plus the bias, for every output o.
    fn affine<const OUT: usize>(w: *const i8, bias: &[i32; OUT], x: *const u8, blocks: impl Iterator<Item = usize>) -> [i32; OUT] {
        let mut y = *bias;
        for j in blocks {
            for o in 0..OUT {
                for k in 0..4 {
                    y[o] += unsafe { *x.add(4 * j + k) as i32 * *w.add(4 * OUT * j + o * 4 + k) as i32 };
                }
            }
        }
        y
    }

    pub fn layer1(head: &Head, l1: &Input) -> [i32; L1] {
        affine(head.l1_w.as_ptr().cast(), &head.l1_b, l1.bytes.as_ptr().cast(), l1.list().iter().map(|&j| j as usize))
    }

    pub fn layer2(head: &Head, x: &[u8; 2 * L1]) -> [i32; L2] {
        affine(head.l2_w.as_ptr().cast(), &head.l2_b, x.as_ptr(), 0..2 * L1 / 4)
    }
}

#[cfg(target_feature = "avx2")]
mod avx2 {
    use super::*;
    use core::arch::x86_64::*;

    #[inline(always)]
    pub unsafe fn load(p: *const i16) -> __m256i {
        unsafe { _mm256_loadu_si256(p.cast()) }
    }

    /// The products of one view, whose 16 accumulator values at `i` are
    /// `acc(i)`, called once for each `i`.
    #[inline(always)]
    pub unsafe fn transform(l1: &mut Input, base: usize, mut acc: impl FnMut(usize) -> __m256i) {
        unsafe {
            let zero = _mm256_setzero_si256();
            let top = _mm256_set1_epi16(255);
            let out = l1.bytes().add(base);
            let (nnz, mut n) = (l1.nnz(), l1.n);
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
                // Packing works within each 128-bit half; put them in order.
                let v = _mm256_permute4x64_epi64::<0b11_01_10_00>(_mm256_packus_epi16(p0, p1));
                _mm256_storeu_si256(out.add(j).cast(), v);
                // Every byte is at most 127, so a block is not zero exactly
                // when it is positive as a 32-bit number.
                let mask = _mm256_movemask_ps(_mm256_castsi256_ps(_mm256_cmpgt_epi32(v, zero))) as u32;
                n = record(nnz, n, mask, (base + j) / 4);
                j += 32;
            }
            l1.n = n;
        }
    }

    /// `sum` plus the dot products of each 4 bytes of `x` (0..=127) with
    /// those of `w`. Without VNNI the pairs of products fit in 16 bits
    /// because x <= 127.
    #[inline(always)]
    unsafe fn dot(sum: __m256i, x: __m256i, w: *const i8) -> __m256i {
        unsafe {
            let w = _mm256_loadu_si256(w.cast());
            #[cfg(target_feature = "avxvnni")]
            {
                _mm256_dpbusd_avx_epi32(sum, x, w)
            }
            #[cfg(not(target_feature = "avxvnni"))]
            {
                _mm256_add_epi32(sum, _mm256_madd_epi16(_mm256_maddubs_epi16(x, w), _mm256_set1_epi16(1)))
            }
        }
    }

    #[inline(always)]
    pub unsafe fn layer1(head: &Head, l1: &Input) -> [i32; L1] {
        const { assert!(L1 == 16) };
        unsafe {
            let w = head.l1_w.as_ptr().cast::<i8>();
            let x = l1.bytes.as_ptr().cast::<i32>();
            let list = l1.list();
            // Four blocks at a time into separate sums: a multiply-add
            // takes five cycles before its sum can take the next one, and
            // two can start every cycle.
            let mut s = [_mm256_setzero_si256(); 8];
            let quads = list.chunks_exact(4);
            let rest = quads.remainder();
            for quad in quads {
                for k in 0..4 {
                    let i = quad[k] as usize;
                    let xi = _mm256_set1_epi32(x.add(i).read_unaligned());
                    s[2 * k] = dot(s[2 * k], xi, w.add(i * 4 * L1));
                    s[2 * k + 1] = dot(s[2 * k + 1], xi, w.add(i * 4 * L1 + 32));
                }
            }
            for (k, &i) in rest.iter().enumerate() {
                let i = i as usize;
                let xi = _mm256_set1_epi32(x.add(i).read_unaligned());
                s[2 * k] = dot(s[2 * k], xi, w.add(i * 4 * L1));
                s[2 * k + 1] = dot(s[2 * k + 1], xi, w.add(i * 4 * L1 + 32));
            }
            let b = head.l1_b.as_ptr().cast::<__m256i>();
            let mut y = [0i32; L1];
            let sum = |a: usize| _mm256_add_epi32(_mm256_add_epi32(s[a], s[a + 2]), _mm256_add_epi32(s[a + 4], s[a + 6]));
            _mm256_storeu_si256(y.as_mut_ptr().cast(), _mm256_add_epi32(sum(0), _mm256_loadu_si256(b)));
            _mm256_storeu_si256(y.as_mut_ptr().add(8).cast(), _mm256_add_epi32(sum(1), _mm256_loadu_si256(b.add(1))));
            y
        }
    }

    #[inline(always)]
    pub unsafe fn layer2(head: &Head, x: &[u8; 2 * L1]) -> [i32; L2] {
        const { assert!(L2 == 32) };
        unsafe {
            let w = head.l2_w.as_ptr().cast::<i8>();
            let x = x.as_ptr().cast::<i32>();
            let b = head.l2_b.as_ptr().cast::<__m256i>();
            let mut s = [_mm256_loadu_si256(b), _mm256_loadu_si256(b.add(1)), _mm256_loadu_si256(b.add(2)), _mm256_loadu_si256(b.add(3))];
            for j in 0..2 * L1 / 4 {
                let xj = _mm256_set1_epi32(x.add(j).read_unaligned());
                for r in 0..4 {
                    s[r] = dot(s[r], xj, w.add(j * 4 * L2 + 32 * r));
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

#[cfg(target_arch = "aarch64")]
mod neon {
    use super::*;
    use core::arch::aarch64::*;

    /// The products of one view, whose 8 accumulator values at `i` are
    /// `acc(i)`, called once for each `i`.
    #[inline(always)]
    pub unsafe fn transform(l1: &mut Input, base: usize, mut acc: impl FnMut(usize) -> int16x8_t) {
        unsafe {
            static BITS: [u32; 4] = [1, 2, 4, 8];
            let bits = vld1q_u32(BITS.as_ptr());
            let out = l1.bytes().add(base);
            let (nnz, mut n) = (l1.nnz(), l1.n);
            let h = HIDDEN / 2;
            let mut j = 0;
            while j < h {
                // Saturating to bytes clamps to 0..=255.
                let a = vcombine_u8(vqmovun_s16(acc(j)), vqmovun_s16(acc(j + 8)));
                let b = vcombine_u8(vqmovun_s16(acc(h + j)), vqmovun_s16(acc(h + j + 8)));
                let lo = vrshrq_n_u16::<9>(vmull_u8(vget_low_u8(a), vget_low_u8(b)));
                let hi = vrshrq_n_u16::<9>(vmull_high_u8(a, b));
                let v = vuzp1q_u8(vreinterpretq_u8_u16(lo), vreinterpretq_u8_u16(hi));
                vst1q_u8(out.add(j), v);
                let w = vreinterpretq_u32_u8(v);
                let mask = vaddvq_u32(vandq_u32(vtstq_u32(w, w), bits));
                n = record(nnz, n, mask, (base + j) / 4);
                j += 16;
            }
            l1.n = n;
        }
    }

    /// `sum` plus the dot products of each 4 bytes of `x` (0..=127, so
    /// they read the same as signed) with those of `w`.
    #[inline(always)]
    unsafe fn dot(sum: int32x4_t, x: int8x16_t, w: *const i8) -> int32x4_t {
        unsafe {
            let w = vld1q_s8(w);
            #[cfg(target_feature = "dotprod")]
            {
                vdotq_s32(sum, x, w)
            }
            #[cfg(not(target_feature = "dotprod"))]
            {
                let p = vpaddq_s16(vmull_s8(vget_low_s8(x), vget_low_s8(w)), vmull_high_s8(x, w));
                vpadalq_s16(sum, p)
            }
        }
    }

    #[inline(always)]
    pub unsafe fn layer1(head: &Head, l1: &Input) -> [i32; L1] {
        const { assert!(L1 == 16) };
        unsafe {
            let w = head.l1_w.as_ptr().cast::<i8>();
            let x = l1.bytes.as_ptr().cast::<i32>();
            let list = l1.list();
            let mut s = [vdupq_n_s32(0); 8];
            let pairs = list.chunks_exact(2);
            let rest = pairs.remainder();
            for pair in pairs {
                let (i, j) = (pair[0] as usize, pair[1] as usize);
                let xi = vreinterpretq_s8_s32(vdupq_n_s32(x.add(i).read_unaligned()));
                let xj = vreinterpretq_s8_s32(vdupq_n_s32(x.add(j).read_unaligned()));
                for r in 0..4 {
                    s[r] = dot(s[r], xi, w.add(i * 4 * L1 + 16 * r));
                    s[4 + r] = dot(s[4 + r], xj, w.add(j * 4 * L1 + 16 * r));
                }
            }
            if let [i] = *rest {
                let i = i as usize;
                let xi = vreinterpretq_s8_s32(vdupq_n_s32(x.add(i).read_unaligned()));
                for r in 0..4 {
                    s[r] = dot(s[r], xi, w.add(i * 4 * L1 + 16 * r));
                }
            }
            let mut y = [0i32; L1];
            for r in 0..4 {
                let b = vld1q_s32(head.l1_b.as_ptr().add(4 * r));
                vst1q_s32(y.as_mut_ptr().add(4 * r), vaddq_s32(vaddq_s32(s[r], s[4 + r]), b));
            }
            y
        }
    }

    #[inline(always)]
    pub unsafe fn layer2(head: &Head, x: &[u8; 2 * L1]) -> [i32; L2] {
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
                    s[r] = dot(s[r], xj, w.add(j * 4 * L2 + 16 * r));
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
pub fn random_network(mut seed: u64) -> Box<Network> {
    use super::{HEADER, KING_BUCKETS, MAGIC, VERSION};
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut uniform = |reach: i64| (next() % (2 * reach as u64 + 1)) as i64 - reach;
    let mut bytes = Vec::with_capacity(HEADER + super::BODY);
    bytes.extend_from_slice(MAGIC);
    for word in [VERSION, HIDDEN as u32, INPUT_BUCKETS as u32, OUTPUT_BUCKETS as u32] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&KING_BUCKETS);
    bytes.extend_from_slice(&(400u32 * 1024).to_le_bytes());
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
    super::parse(&bytes).unwrap()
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

    /// The bytes and block list of `l1` from `base` on against the formula.
    fn check(acc: &[i16; HIDDEN], l1: &mut Input, base: usize, listed: std::ops::Range<usize>) {
        let h = HIDDEN / 2;
        let bytes = unsafe { std::slice::from_raw_parts(l1.bytes(), HIDDEN) };
        for j in 0..h {
            let (a, b) = (acc[j].clamp(0, 255) as u32, acc[j + h].clamp(0, 255) as u32);
            assert_eq!(bytes[base + j] as u32, (a * b + 256) >> 9, "product {j}");
        }
        let expected: Vec<u16> =
            (base / 4..(base + h) / 4).filter(|&b| bytes[4 * b..4 * b + 4] != [0; 4]).map(|b| b as u16).collect();
        assert_eq!(&l1.list()[listed], &expected[..]);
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
            let first = l1.n;
            transform(&b, &mut l1, HIDDEN / 2);
            let n = l1.n;
            check(&a, &mut l1, 0, 0..first);
            check(&b, &mut l1, HIDDEN / 2, first..n);
        }
    }

    /// The fused update leaves the accumulator of the plain update and the
    /// products of `transform` over it.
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
        let n = l1.n;
        check(&plain, &mut l1, HIDDEN / 2, 0..n);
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
            let head = &net.heads[round % OUTPUT_BUCKETS];
            assert_eq!(layer1(head, &l1), scalar::layer1(head, &l1));
            let x: [u8; 2 * L1] = std::array::from_fn(|_| (next() % 128) as u8);
            assert_eq!(layer2(head, &x), scalar::layer2(head, &x));
        }
    }
}
