//! The network's kernels for WebAssembly (`simd128`), in the place of the
//! plain loops: the same numbers, 128 bits at a time. The compiler of the
//! browser turns each operation into one or a few of the processor's own, so
//! those are chosen that are short on ARM and on x86-64 alike.

use super::*;
use core::arch::wasm32::*;

const _: () = assert!(HIDDEN % 128 == 0);

/// The pairwise products of one view, 64 at a time.
#[inline(always)]
pub fn transform(acc: &[i16; HIDDEN], l1: &mut Input, base: usize) {
    let acc = acc.as_ptr();
    for j in (0..HIDDEN / 2).step_by(64) {
        // SAFETY: `j` + 64 is at most half of the accumulator and of the bytes.
        unsafe {
            // Narrowing clamps to 0..=255, and 255 * 255 + 256 fits 16 bits.
            let sixteen = |i: usize| {
                let half = |at: usize| u8x16_narrow_i16x8(v128_load(acc.add(at).cast()), v128_load(acc.add(at + 8).cast()));
                let (a, b) = (half(i), half(HIDDEN / 2 + i));
                let round = |p: v128| u16x8_shr(i16x8_add(p, i16x8_splat(256)), 9);
                u8x16_narrow_i16x8(round(u16x8_extmul_low_u8x16(a, b)), round(u16x8_extmul_high_u8x16(a, b)))
            };
            let v = [sixteen(j), sixteen(j + 16), sixteen(j + 32), sixteen(j + 48)];
            let out = l1.bytes().add(base + j).cast::<v128>();
            for k in 0..4 {
                v128_store(out.add(k), v[k]);
            }
            // The products are at most 127, so a block of four that is not
            // zero is a positive number, and stays one when narrowed.
            let some = i8x16_narrow_i16x8(i16x8_narrow_i32x4(v[0], v[1]), i16x8_narrow_i32x4(v[2], v[3]));
            let set = i8x16_bitmask(i8x16_ne(some, i8x16_splat(0)));
            l1.mark(set as u8, base + j);
            l1.mark((set >> 8) as u8, base + j + 32);
        }
    }
}

/// `out = src + Σadd - Σsub` for the values `from..to` (multiples of 64), a
/// tile of 128 (the last one may be 64) held in registers while every row is
/// added.
///
/// # Safety
/// All pointers must reach `to` values.
#[inline(always)]
pub unsafe fn span(out: *mut i16, src: *const i16, from: usize, to: usize, add: &[*const i8], sub: &[*const i8]) {
    let mut at = from;
    unsafe {
        while at + 128 <= to {
            tile::<16>(out, src, at, add, sub);
            at += 128;
        }
        if at < to {
            tile::<8>(out, src, at, add, sub);
        }
    }
}

/// The 8 x `R` values from `at` on.
#[inline(always)]
unsafe fn tile<const R: usize>(out: *mut i16, src: *const i16, at: usize, add: &[*const i8], sub: &[*const i8]) {
    let pairs = add.len().min(sub.len());
    unsafe {
        // A row to take away goes in as its complement, -w - 1, which every
        // byte has: what is missing is added here.
        let missing = i16x8_splat(sub.len() as i16);
        let mut acc: [v128; R] = std::array::from_fn(|r| i16x8_add(v128_load(src.add(at + 8 * r).cast()), missing));
        for k in 0..pairs {
            two_rows::<R, false, true>(&mut acc, add.get_unchecked(k).add(at), sub.get_unchecked(k).add(at));
        }
        same_sign::<R, false>(&mut acc, at, add.get_unchecked(pairs..));
        same_sign::<R, true>(&mut acc, at, sub.get_unchecked(pairs..));
        for r in 0..R {
            v128_store(out.add(at + 8 * r).cast(), acc[r]);
        }
    }
}

/// The 16 bytes at `p`, or their complement.
#[inline(always)]
unsafe fn row<const NOT: bool>(p: *const i8) -> v128 {
    let w = unsafe { v128_load(p.cast()) };
    if NOT { v128_not(w) } else { w }
}

/// Add two rows of bytes at once: interleaved, their neighbours sum up to
/// 16 bits in one operation.
#[inline(always)]
unsafe fn two_rows<const R: usize, const NOT_A: bool, const NOT_B: bool>(acc: &mut [v128; R], a: *const i8, b: *const i8) {
    for q in 0..R / 2 {
        let (a, b) = unsafe { (row::<NOT_A>(a.add(16 * q)), row::<NOT_B>(b.add(16 * q))) };
        let low = i8x16_shuffle::<0, 16, 1, 17, 2, 18, 3, 19, 4, 20, 5, 21, 6, 22, 7, 23>(a, b);
        let high = i8x16_shuffle::<8, 24, 9, 25, 10, 26, 11, 27, 12, 28, 13, 29, 14, 30, 15, 31>(a, b);
        acc[2 * q] = i16x8_add(acc[2 * q], i16x8_extadd_pairwise_i8x16(low));
        acc[2 * q + 1] = i16x8_add(acc[2 * q + 1], i16x8_extadd_pairwise_i8x16(high));
    }
}

/// Add `rows`, or their complements, in pairs.
#[inline(always)]
unsafe fn same_sign<const R: usize, const NOT: bool>(acc: &mut [v128; R], at: usize, rows: &[*const i8]) {
    let mut two = rows.chunks_exact(2);
    unsafe {
        for r in &mut two {
            two_rows::<R, NOT, NOT>(acc, r[0].add(at), r[1].add(at));
        }
        for r in two.remainder() {
            for q in 0..R / 2 {
                let w = row::<NOT>(r.add(at + 16 * q));
                acc[2 * q] = i16x8_add(acc[2 * q], i16x8_extend_low_i8x16(w));
                acc[2 * q + 1] = i16x8_add(acc[2 * q + 1], i16x8_extend_high_i8x16(w));
            }
        }
    }
}

/// Sixteen outputs of a layer: `bias` plus the products of the blocks of four
/// bytes of `x` (0..=127) that `blocks` names with their weights, which lie
/// `stride` apart.
#[cfg(not(target_feature = "relaxed-simd"))]
#[inline(always)]
unsafe fn sixteen_outputs(x: *const u8, w: *const i8, stride: usize, bias: *const i32, mut blocks: impl Iterator<Item = usize>, y: *mut i32) {
    let zero = i32x4_splat(0);
    // Each output is summed in two parts, side by side in a register.
    let mut sums = [[zero; 2]; 4];
    let block = |j: usize| unsafe { (v128_load32_splat(x.add(4 * j).cast()), w.add(j * stride)) };
    unsafe {
        while let Some(j) = blocks.next() {
            let (xa, wa) = block(j);
            // Two products of 127 by 128 fit 16 bits, so two blocks are added
            // before they are widened. A missing second one is all zeros.
            let (xb, wb) = blocks.next().map_or((zero, wa), block);
            for r in 0..4 {
                let (a, b) = (v128_load(wa.add(16 * r).cast()), v128_load(wb.add(16 * r).cast()));
                let low = i16x8_add(i16x8_extmul_low_i8x16(xa, a), i16x8_extmul_low_i8x16(xb, b));
                let high = i16x8_add(i16x8_extmul_high_i8x16(xa, a), i16x8_extmul_high_i8x16(xb, b));
                sums[r][0] = i32x4_add(sums[r][0], i32x4_extadd_pairwise_i16x8(low));
                sums[r][1] = i32x4_add(sums[r][1], i32x4_extadd_pairwise_i16x8(high));
            }
        }
        for (r, [a, b]) in sums.into_iter().enumerate() {
            let sum = i32x4_add(i32x4_shuffle::<0, 2, 4, 6>(a, b), i32x4_shuffle::<1, 3, 5, 7>(a, b));
            v128_store(y.add(4 * r).cast(), i32x4_add(sum, v128_load(bias.add(4 * r).cast())));
        }
    }
}

/// The same with the dot product of the relaxed vector operations: one
/// instruction where the processor has it. What they leave open does not
/// arise here, since `x` is at most 127.
#[cfg(target_feature = "relaxed-simd")]
#[inline(always)]
unsafe fn sixteen_outputs(x: *const u8, w: *const i8, stride: usize, bias: *const i32, blocks: impl Iterator<Item = usize>, y: *mut i32) {
    unsafe {
        let mut sums: [v128; 4] = std::array::from_fn(|r| v128_load(bias.add(4 * r).cast()));
        for j in blocks {
            let (x, w) = (v128_load32_splat(x.add(4 * j).cast()), w.add(j * stride));
            for r in 0..4 {
                sums[r] = i32x4_relaxed_dot_i8x16_i7x16_add(v128_load(w.add(16 * r).cast()), x, sums[r]);
            }
        }
        for r in 0..4 {
            v128_store(y.add(4 * r).cast(), sums[r]);
        }
    }
}

#[inline(always)]
pub fn layer1(head: &Head, l1: &Input) -> [i32; L1] {
    let mut y = [0; L1];
    for o in (0..L1).step_by(16) {
        let blocks = l1.words().enumerate().flat_map(|(k, mut bits)| {
            std::iter::from_fn(move || {
                let next = (bits != 0).then(|| 64 * k + bits.trailing_zeros() as usize);
                bits &= bits.wrapping_sub(1);
                next
            })
        });
        // SAFETY: `transform` has written every byte, and the blocks are its.
        unsafe {
            let w = head.l1_w.as_ptr().cast::<i8>().add(4 * o);
            sixteen_outputs(l1.bytes.as_ptr().cast(), w, 4 * L1, head.l1_b.as_ptr().add(o), blocks, y.as_mut_ptr().add(o));
        }
    }
    y
}

#[inline(always)]
pub fn layer2(head: &Head, x: &[u8; 2 * L1]) -> [i32; L2] {
    let mut y = [0; L2];
    for o in (0..L2).step_by(16) {
        // SAFETY: as many blocks as `x` and the weights have.
        unsafe {
            let w = head.l2_w.as_ptr().cast::<i8>().add(4 * o);
            sixteen_outputs(x.as_ptr(), w, 4 * L2, head.l2_b.as_ptr().add(o), 0..2 * L1 / 4, y.as_mut_ptr().add(o));
        }
    }
    y
}
