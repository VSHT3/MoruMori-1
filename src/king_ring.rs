//! Who attacks the squares next to a king: inputs beside the threats, which
//! know only what is attacked where a piece stands, and no kings.
//!
//! A view sees, on the nine squares of its own king and next to it, while the
//! opponent has a queen: whether a pawn attacks the square, one piece, or
//! pieces from several directions, and whether anything but the king guards it.
//! Kings neither attack nor guard; two pieces behind each other on a line count
//! once, and so do two knights. The rows are as wide as the threat rows and
//! join them. `Control` in train/threats.py says the same.

use crate::attacks::king_attacks;
use crate::types::*;

/// One row for each square of the view and code 0 to 7, of which 0 and 1 are never used.
pub const FEATURES: usize = 64 * 8;
/// Most rows of a position, and most changes of a move either way, for one view.
pub const MAX: usize = 18;

/// Pieces by type and by colour.
pub type Men = ([u64; 6], [u64; 2]);

/// Per king the code of each square, bit by bit.
#[derive(Clone, Copy, Default)]
pub struct Rings([[u64; 3]; 2]);

const NOT_A: u64 = !0x0101_0101_0101_0101;
const NOT_H: u64 = !0x8080_8080_8080_8080;
const NOT_AB: u64 = NOT_A & NOT_A << 1;
const NOT_GH: u64 = NOT_H & NOT_H >> 1;

/// Per side the squares its lines and knights hit: at all, and from two directions or more.
#[cfg(target_feature = "avx2")]
#[inline(always)]
fn hits(pieces: &[u64; 6], colors: &[u64; 2]) -> ([u64; 2], [u64; 2]) {
    use core::arch::x86_64::*;
    unsafe {
        let (w, b) = (colors[0] as i64, colors[1] as i64);
        let side = _mm256_setr_epi64x(w, w, b, b);
        let q = pieces[QUEEN];
        let diagonal = _mm256_and_si256(side, _mm256_set1_epi64x((pieces[BISHOP] | q) as i64));
        let straight = _mm256_and_si256(side, _mm256_set1_epi64x((pieces[ROOK] | q) as i64));
        // Lines grow by doubling, each lane in a direction of its own.
        #[cfg(not(avx512))]
        let x = {
            let empty = _mm256_set1_epi64x(!(w | b));
            macro_rules! reach {
                ($from:expr, $a:expr, $b:expr, $ga:expr, $gb:expr, $shift:ident) => {{
                    let guard = _mm256_setr_epi64x($ga as i64, $gb as i64, $ga as i64, $gb as i64);
                    let by = |n: i64| _mm256_setr_epi64x($a * n, $b * n, $a * n, $b * n);
                    let (one, two, four) = (by(1), by(2), by(4));
                    let mut g = $from;
                    let mut p = _mm256_and_si256(empty, guard);
                    g = _mm256_or_si256(g, _mm256_and_si256(p, $shift(g, one)));
                    p = _mm256_and_si256(p, $shift(p, one));
                    g = _mm256_or_si256(g, _mm256_and_si256(p, $shift(g, two)));
                    p = _mm256_and_si256(p, $shift(p, two));
                    g = _mm256_or_si256(g, _mm256_and_si256(p, $shift(g, four)));
                    _mm256_and_si256($shift(g, one), guard)
                }};
            }
            [
                reach!(diagonal, 7, 9, NOT_H, NOT_A, _mm256_sllv_epi64),
                reach!(diagonal, 7, 9, NOT_A, NOT_H, _mm256_srlv_epi64),
                reach!(straight, 1, 8, NOT_A, !0u64, _mm256_sllv_epi64),
                reach!(straight, 1, 8, NOT_H, !0u64, _mm256_srlv_epi64),
            ]
        };
        #[cfg(avx512)]
        let x = {
            let from = _mm512_inserti64x4::<1>(_mm512_castsi256_si512(diagonal), straight);
            let empty = _mm512_set1_epi64(!(w | b));
            macro_rules! reach {
                ($a:expr, $b:expr, $c:expr, $shift:ident) => {{
                    let (a, b, c) = ($a as i64, $b as i64, $c as i64);
                    let guard = _mm512_setr_epi64(a, b, a, b, c, !0, c, !0);
                    let by = |n: i64| _mm512_setr_epi64(7 * n, 9 * n, 7 * n, 9 * n, n, 8 * n, n, 8 * n);
                    let (one, two, four) = (by(1), by(2), by(4));
                    // g | p & shifted in one instruction.
                    let mut g = from;
                    let mut p = _mm512_and_si512(empty, guard);
                    g = _mm512_ternarylogic_epi64::<0xF8>(g, p, $shift(g, one));
                    p = _mm512_and_si512(p, $shift(p, one));
                    g = _mm512_ternarylogic_epi64::<0xF8>(g, p, $shift(g, two));
                    p = _mm512_and_si512(p, $shift(p, two));
                    g = _mm512_ternarylogic_epi64::<0xF8>(g, p, $shift(g, four));
                    let x = _mm512_and_si512($shift(g, one), guard);
                    (_mm512_castsi512_si256(x), _mm512_extracti64x4_epi64::<1>(x))
                }};
            }
            let (d1, s1) = reach!(NOT_H, NOT_A, NOT_A, _mm512_sllv_epi64);
            let (d2, s2) = reach!(NOT_A, NOT_H, NOT_H, _mm512_srlv_epi64);
            [d1, d2, s1, s2]
        };
        let (or, and) = (|a, b| _mm256_or_si256(a, b), |a, b| _mm256_and_si256(a, b));
        let (o1, t1) = (or(x[0], x[1]), and(x[0], x[1]));
        let (o2, t2) = (or(x[2], x[3]), and(x[2], x[3]));
        let (o, t) = (or(o1, o2), or(or(t1, t2), and(o1, o2)));
        // The two lanes of each side.
        let (os, ts) = (_mm256_shuffle_epi32::<0x4E>(o), _mm256_shuffle_epi32::<0x4E>(t));
        let (o, t) = (or(o, os), or(or(t, ts), and(o, os)));
        let pick = |x| _mm256_castsi256_si128(_mm256_permute4x64_epi64::<0b1000>(x));
        let (o, t) = (pick(o), pick(t));
        let n = _mm_and_si128(_mm_set_epi64x(b, w), _mm_set1_epi64x(pieces[KNIGHT] as i64));
        let m = |x: __m128i, m: u64| _mm_and_si128(x, _mm_set1_epi64x(m as i64));
        let near = _mm_or_si128(m(_mm_srli_epi64::<1>(n), NOT_H), m(_mm_slli_epi64::<1>(n), NOT_A));
        let far = _mm_or_si128(m(_mm_srli_epi64::<2>(n), NOT_GH), m(_mm_slli_epi64::<2>(n), NOT_AB));
        let k = _mm_or_si128(
            _mm_or_si128(_mm_slli_epi64::<16>(near), _mm_srli_epi64::<16>(near)),
            _mm_or_si128(_mm_slli_epi64::<8>(far), _mm_srli_epi64::<8>(far)),
        );
        let t = _mm_or_si128(t, _mm_and_si128(o, k));
        let o = _mm_or_si128(o, k);
        (core::mem::transmute::<__m128i, [u64; 2]>(o), core::mem::transmute::<__m128i, [u64; 2]>(t))
    }
}

#[cfg(not(target_feature = "avx2"))]
#[inline(always)]
fn hits(pieces: &[u64; 6], colors: &[u64; 2]) -> ([u64; 2], [u64; 2]) {
    /// The squares lines from `from` reach, each lane in a direction of its own.
    #[inline(always)]
    fn lines<const UP: bool>(from: [u64; 8], empty: u64) -> [u64; 8] {
        const BY: [u32; 8] = [7, 9, 7, 9, 1, 8, 1, 8];
        let guard = if UP {
            [NOT_H, NOT_A, NOT_H, NOT_A, NOT_A, !0, NOT_A, !0]
        } else {
            [NOT_A, NOT_H, NOT_A, NOT_H, NOT_H, !0, NOT_H, !0]
        };
        let go = |x: [u64; 8], n: u32| {
            let mut y = [0u64; 8];
            for i in 0..8 {
                y[i] = if UP { x[i] << (n * BY[i]) } else { x[i] >> (n * BY[i]) };
            }
            y
        };
        let mut g = from;
        let mut p = guard.map(|x| x & empty);
        for n in [1, 2, 4] {
            let (s, q) = (go(g, n), go(p, n));
            for i in 0..8 {
                g[i] |= p[i] & s[i];
                p[i] &= q[i];
            }
        }
        let mut out = go(g, 1);
        for i in 0..8 {
            out[i] &= guard[i];
        }
        out
    }
    let empty = !(colors[0] | colors[1]);
    let q = pieces[QUEEN];
    let (d, s) = (pieces[BISHOP] | q, pieces[ROOK] | q);
    let (w, b) = (colors[0], colors[1]);
    let from = [w & d, w & d, b & d, b & d, w & s, w & s, b & s, b & s];
    let (up, down) = (lines::<true>(from, empty), lines::<false>(from, empty));
    let mut out = ([0; 2], [0; 2]);
    for c in 0..2 {
        let i = 2 * c;
        let (mut o, mut t) = (0, 0);
        for x in [up[i], up[i + 1], up[i + 4], up[i + 5], down[i], down[i + 1], down[i + 4], down[i + 5]] {
            t |= o & x;
            o |= x;
        }
        let n = pieces[KNIGHT] & colors[c];
        let near = (n >> 1) & NOT_H | (n << 1) & NOT_A;
        let far = (n >> 2) & NOT_GH | (n << 2) & NOT_AB;
        let k = near << 16 | near >> 16 | far << 8 | far >> 8;
        out.0[c] = o | k;
        out.1[c] = t | o & k;
    }
    out
}

impl Rings {
    #[inline(always)]
    pub fn of((pieces, colors): &Men) -> Rings {
        if pieces[QUEEN] == 0 {
            return Rings::default();
        }
        let (once, twice) = hits(pieces, colors);
        let (w, b) = (pieces[PAWN] & colors[0], pieces[PAWN] & colors[1]);
        let pawn = [(w & NOT_A) << 7 | (w & NOT_H) << 9, (b & NOT_A) >> 9 | (b & NOT_H) >> 7];
        Rings([1, 0].map(|c| {
            // `c` attacks the king of the other side.
            let king = pieces[KING] & colors[c ^ 1];
            let mut near = king_attacks(king.trailing_zeros() as usize & 63) | king;
            if pieces[QUEEN] & colors[c] == 0 {
                near = 0;
            }
            let any = (pawn[c] | once[c]) & near;
            [any & (pawn[c ^ 1] | once[c ^ 1]), (pawn[c] | twice[c]) & near, any & !pawn[c]]
        }))
    }
}

/// Every change between two positions: the king's side, the squares' rows
/// before and after as White sees them unmirrored (`turn`), and whether each is
/// a row to be used.
#[inline(always)]
pub fn changes(Rings(a): &Rings, Rings(b): &Rings, mut f: impl FnMut(usize, usize, usize, bool, bool)) {
    let differ = |k: usize| (a[k][0] ^ b[k][0]) | (a[k][1] ^ b[k][1]) | (a[k][2] ^ b[k][2]);
    let mut set = [differ(0), differ(1)];
    let mut n = set[0].count_ones() + set[1].count_ones();
    while n != 0 {
        n -= 1;
        let k = (set[0] == 0) as usize;
        let sq = pop_lsb(&mut set[k]);
        let code = |p: &[u64; 3]| (p[0] >> sq & 1 | (p[1] >> sq & 1) << 1 | (p[2] >> sq & 1) << 2) as usize;
        let (was, now) = (code(&a[k]), code(&b[k]));
        f(k, sq << 3 | was, sq << 3 | now, was != 0, now != 0);
    }
}

/// What turns a row of `changes` into the view's, by exclusive or.
#[inline(always)]
pub fn turn(flip: usize) -> usize {
    flip << 3
}

/// Every active row of a view.
pub fn active(men: &Men, persp: usize, flip: usize, mut f: impl FnMut(usize)) {
    changes(&Rings::default(), &Rings::of(men), |k, _, now, _, _| {
        if k == persp {
            f(now ^ turn(flip));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attacks::piece_attacks;

    #[test]
    fn hits_match_the_tables() {
        crate::attacks::init();
        let mut s = 0xA076_1D64_78BD_642Fu64;
        let mut rnd = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        for _ in 0..20_000 {
            let mut left = !0u64;
            let pieces: [u64; 6] = core::array::from_fn(|_| {
                let x = rnd() & rnd() & rnd() & left;
                left &= !x;
                x
            });
            let occ = pieces.iter().fold(0, |a, b| a | b);
            let w = rnd() & occ;
            let colors = [w, occ ^ w];
            let (once, _) = hits(&pieces, &colors);
            for c in 0..2 {
                let mut want = 0;
                for pt in [KNIGHT, BISHOP, ROOK, QUEEN] {
                    let mut set = pieces[pt] & colors[c];
                    while set != 0 {
                        want |= piece_attacks(pt, pop_lsb(&mut set), occ);
                    }
                }
                assert_eq!(once[c], want);
            }
        }
    }
}
