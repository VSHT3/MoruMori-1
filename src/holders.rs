//! Who holds a square: inputs of a third kind, a speed trial (2026-12-24).
//!
//! For each side and each square it attacks, a row says which kind of piece
//! holds it (the cheapest attacker) and whether a second one attacks it too.
//! The rows are as wide as the threat rows and join them. Built with
//! `MORUMORI_HOLD=<zone><states><way>`, three digits (see the constants);
//! without it nothing here is used.

use crate::attacks::*;
use crate::types::*;

const FORM: &[u8] = match option_env!("MORUMORI_HOLD") {
    Some(s) => s.as_bytes(),
    None => b"000",
};
pub const ON: bool = FORM[0] != b'0';
/// Squares: 1 all, 2 next to a king, 3 within two of a king, 4 a side's own
/// only next to the other king, 5 as 4 and the four squares of the centre,
/// 6 as 4 within two of it, 7 as 4 but each view sees only its own king attacked,
/// 8 as 7 while the attacker has a queen.
const ZONE: u8 = FORM[0] - b'0';
/// A view sees only the attacks on its own king.
pub const OWN: bool = ZONE == 7 || ZONE == 8;
/// What is said of a square: 1 held, 2 held once or more often, 3 the kind,
/// 4 the kind and whether by more than one, 5 pawn, piece or king.
const STATES: u8 = FORM[1] - b'0';
/// 6 a pawn, one piece or several, 7 as 6 and whether the other side guards it (no king counts).
/// How the maps are made: 1 piece by piece, 2 all lines at once, 3 (states 6 and 7) in registers.
pub const WAY: u8 = FORM[2] - b'0';

/// A fourth digit stops early, to see where the time goes: 1 after `push`, 2 after the maps, 3 before the rows.
pub const STOP: u8 = if FORM.len() > 3 { FORM[3] - b'0' } else { 0 };

/// Rows a side and square have room for: with 8 an index takes no arithmetic (`WAY` 3).
pub const CODES: usize = if WAY == 3 { 8 } else { 10 };
pub const ROWS: usize = 2 * 64 * CODES;
/// Most changes of a move, and most rows of a position, for one view.
pub const MOST: usize = 128;

/// Pieces by type and by colour.
pub type Men = ([u64; 6], [u64; 2]);

/// Per side the code of each square, bit by bit: 0 where it holds nothing.
#[derive(Clone, Copy, Default)]
pub struct Held(pub [[u64; 4]; 2]);

struct Tally {
    kind: [u64; 5],
    twice: u64,
    once: u64,
}

impl Tally {
    #[inline(always)]
    fn hit(&mut self, kind: usize, set: u64) {
        self.kind[kind] |= set;
        self.twice |= self.once & set;
        self.once |= set;
    }

    #[inline(always)]
    fn planes(&self) -> [u64; 4] {
        // Each square to its first kind.
        let [a, b, c, d, _] = self.kind;
        match STATES {
            1 => [0, self.once, 0, 0],
            2 => [self.twice, self.once, 0, 0],
            5 => {
                let piece = (b | c | d) & !a;
                let king = self.once & !(a | b | c | d);
                [0, a | king, piece | king, 0]
            }
            _ => {
                let b = b & !a;
                let ab = a | b;
                let c = c & !ab;
                let d = d & !(ab | c);
                let e = self.once & !(ab | c | d);
                [if STATES == 4 { self.twice } else { 0 }, a | c | e, b | c, d | e]
            }
        }
    }
}

const NOT_A: u64 = !0x0101_0101_0101_0101;
const NOT_H: u64 = !0x8080_8080_8080_8080;

/// The squares lines from `from` reach, eight lanes at once, each with its
/// own shift; `guard` keeps them on the board.
#[inline(always)]
fn lines<const UP: bool>(from: [u64; 8], empty: u64) -> [u64; 8] {
    const BY: [u32; 8] = [7, 9, 7, 9, 1, 8, 1, 8];
    const UP_GUARD: [u64; 8] = [NOT_H, NOT_A, NOT_H, NOT_A, NOT_A, !0, NOT_A, !0];
    const DOWN_GUARD: [u64; 8] = [NOT_A, NOT_H, NOT_A, NOT_H, NOT_H, !0, NOT_H, !0];
    let guard = if UP { UP_GUARD } else { DOWN_GUARD };
    let mut g = from;
    let mut p = [0u64; 8];
    for i in 0..8 {
        p[i] = empty & guard[i];
    }
    macro_rules! go {
        ($x:expr, $n:expr) => {{
            let x = $x;
            let mut y = [0u64; 8];
            for i in 0..8 {
                y[i] = if UP { x[i] << ($n * BY[i]) } else { x[i] >> ($n * BY[i]) };
            }
            y
        }};
    }
    let s = go!(g, 1);
    for i in 0..8 {
        g[i] |= p[i] & s[i];
    }
    let s = go!(p, 1);
    for i in 0..8 {
        p[i] &= s[i];
    }
    let s = go!(g, 2);
    for i in 0..8 {
        g[i] |= p[i] & s[i];
    }
    let s = go!(p, 2);
    for i in 0..8 {
        p[i] &= s[i];
    }
    let s = go!(g, 4);
    for i in 0..8 {
        g[i] |= p[i] & s[i];
    }
    let mut out = go!(g, 1);
    for i in 0..8 {
        out[i] &= guard[i];
    }
    out
}

/// Per side the squares that count.
#[inline(always)]
fn zone(ksq: [u8; 2]) -> [u64; 2] {
    let ring = |c: usize| king_attacks(ksq[c] as usize) | 1 << ksq[c];
    let wide = |x: u64| {
        let x = x | (x & NOT_H) << 1 | (x & NOT_A) >> 1;
        x | x << 8 | x >> 8
    };
    match ZONE {
        1 => [!0; 2],
        2 => [ring(0) | ring(1); 2],
        3 => [wide(ring(0)) | wide(ring(1)); 2],
        4 | 7 | 8 => [ring(1), ring(0)],
        6 => [wide(ring(1)), wide(ring(0))],
        _ => [ring(1) | 0x18_1800_0000, ring(0) | 0x18_1800_0000],
    }
}

const NOT_AB: u64 = NOT_A & NOT_A << 1;
const NOT_GH: u64 = NOT_H & NOT_H >> 1;

/// Per side the squares hit by lines and knights: at all, and from two directions or more.
#[cfg(target_feature = "avx2")]
#[inline(always)]
fn hits(pieces: &[u64; 6], colors: &[u64; 2]) -> ([u64; 2], [u64; 2]) {
    use core::arch::x86_64::*;
    unsafe {
        let (w, b) = (colors[0] as i64, colors[1] as i64);
        #[cfg(not(avx512))]
        let empty = _mm256_set1_epi64x(!(w | b));
        let side = _mm256_setr_epi64x(w, w, b, b);
        let q = pieces[QUEEN];
        let diagonal = _mm256_and_si256(side, _mm256_set1_epi64x((pieces[BISHOP] | q) as i64));
        let straight = _mm256_and_si256(side, _mm256_set1_epi64x((pieces[ROOK] | q) as i64));
        #[cfg(not(avx512))]
        let four = |x: u64, y: u64| _mm256_setr_epi64x(x as i64, y as i64, x as i64, y as i64);
        #[cfg(not(avx512))]
        macro_rules! reach {
            ($from:expr, $a:expr, $b:expr, $guard:expr, $shift:ident) => {{
                let guard = $guard;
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
        #[cfg(avx512)]
        let x = {
            // Both kinds of line in one register, one register a direction.
            let from = _mm512_inserti64x4::<1>(_mm512_castsi256_si512(diagonal), straight);
            let empty = _mm512_set1_epi64(!(w | b));
            let guard = |a: u64, b: u64, c: u64, d: u64| {
                let (a, b, c, d) = (a as i64, b as i64, c as i64, d as i64);
                _mm512_setr_epi64(a, b, a, b, c, d, c, d)
            };
            macro_rules! wide {
                ($guard:expr, $shift:ident) => {{
                    let guard = $guard;
                    let by = |n: i64| _mm512_setr_epi64(7 * n, 9 * n, 7 * n, 9 * n, n, 8 * n, n, 8 * n);
                    let (one, two, four) = (by(1), by(2), by(4));
                    // g | p & shifted, in one instruction.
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
            let (d1, s1) = wide!(guard(NOT_H, NOT_A, NOT_A, !0), _mm512_sllv_epi64);
            let (d2, s2) = wide!(guard(NOT_A, NOT_H, NOT_H, !0), _mm512_srlv_epi64);
            [d1, d2, s1, s2]
        };
        #[cfg(not(avx512))]
        let x = [
            reach!(diagonal, 7, 9, four(NOT_H, NOT_A), _mm256_sllv_epi64),
            reach!(diagonal, 7, 9, four(NOT_A, NOT_H), _mm256_srlv_epi64),
            reach!(straight, 1, 8, four(NOT_A, !0), _mm256_sllv_epi64),
            reach!(straight, 1, 8, four(NOT_H, !0), _mm256_srlv_epi64),
        ];
        let (or, and) = (|a, b| _mm256_or_si256(a, b), |a, b| _mm256_and_si256(a, b));
        let (o1, t1) = (or(x[0], x[1]), and(x[0], x[1]));
        let (o2, t2) = (or(x[2], x[3]), and(x[2], x[3]));
        let (o, t) = (or(o1, o2), or(or(t1, t2), and(o1, o2)));
        // The two lanes of each side.
        let (os, ts) = (_mm256_shuffle_epi32::<0x4E>(o), _mm256_shuffle_epi32::<0x4E>(t));
        let (o, t) = (or(o, os), or(or(t, ts), and(o, os)));
        let pick = |x| _mm256_castsi256_si128(_mm256_permute4x64_epi64::<0b1000>(x));
        let (o, t) = (pick(o), pick(t));
        // Knights of both sides.
        // (Not loaded whole: the two were written apart a moment ago.)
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
    let empty = !(colors[0] | colors[1]);
    let q = pieces[QUEEN];
    let (d, s) = (pieces[BISHOP] | q, pieces[ROOK] | q);
    let from = [0, 0, 1, 1, 0, 0, 1, 1];
    let from: [u64; 8] = core::array::from_fn(|i| colors[from[i]] & if i < 4 { d } else { s });
    let (up, down) = (lines::<true>(from, empty), lines::<false>(from, empty));
    let mut out = ([0; 2], [0; 2]);
    for c in 0..2 {
        let (mut o, mut t) = (0, 0);
        for x in [up[2 * c], up[2 * c + 1], up[4 + 2 * c], up[5 + 2 * c], down[2 * c], down[2 * c + 1], down[4 + 2 * c], down[5 + 2 * c]] {
            t |= o & x;
            o |= x;
        }
        let n = pieces[KNIGHT] & colors[c];
        let near = (n >> 1) & NOT_H | (n << 1) & NOT_A;
        let far = (n >> 2) & NOT_GH | (n << 2) & NOT_AB;
        let k = near << 16 | near >> 16 | far << 8 | far >> 8;
        t |= o & k;
        o |= k;
        out.0[c] = o;
        out.1[c] = t;
    }
    out
}

impl Held {
    #[inline(always)]
    pub fn of(men: &Men) -> Held {
        if WAY == 3 {
            return Held::fast(men);
        }
        let (pieces, colors) = men;
        let occ = colors[0] | colors[1];
        let mut t = [0, 1].map(|c| {
            let mut t = Tally { kind: [0; 5], twice: 0, once: 0 };
            let pawns = pieces[PAWN] & colors[c];
            let (l, r) = if c == WHITE {
                ((pawns & NOT_A) << 7, (pawns & NOT_H) << 9)
            } else {
                ((pawns & NOT_A) >> 9, (pawns & NOT_H) >> 7)
            };
            t.hit(0, l);
            t.hit(0, r);
            let mut set = pieces[KNIGHT] & colors[c];
            while set != 0 {
                t.hit(1, knight_attacks(pop_lsb(&mut set)));
            }
            t.hit(4, king_attacks((pieces[KING] & colors[c]).trailing_zeros() as usize & 63));
            t
        });
        if WAY == 1 {
            for c in 0..2 {
                let t = &mut t[c];
                let mut set = pieces[BISHOP] & colors[c];
                while set != 0 {
                    t.hit(1, bishop_attacks(pop_lsb(&mut set), occ));
                }
                let mut set = pieces[ROOK] & colors[c];
                while set != 0 {
                    t.hit(2, rook_attacks(pop_lsb(&mut set), occ));
                }
                let mut set = pieces[QUEEN] & colors[c];
                while set != 0 {
                    t.hit(3, queen_attacks(pop_lsb(&mut set), occ));
                }
            }
        } else {
            let (b, r, q) = (pieces[BISHOP], pieces[ROOK], pieces[QUEEN]);
            let from = |x: u64, y: u64| {
                let (xw, xb, yw, yb) = (x & colors[0], x & colors[1], y & colors[0], y & colors[1]);
                [xw, xw, xb, xb, yw, yw, yb, yb]
            };
            let mut take = |a: [u64; 8], diagonal: usize, straight: usize| {
                for c in 0..2 {
                    t[c].hit(diagonal, a[2 * c]);
                    t[c].hit(diagonal, a[2 * c + 1]);
                    t[c].hit(straight, a[4 + 2 * c]);
                    t[c].hit(straight, a[5 + 2 * c]);
                }
            };
            let (br, qq) = (from(b, r), from(q, q));
            take(lines::<true>(br, !occ), 1, 2);
            take(lines::<false>(br, !occ), 1, 2);
            if q != 0 {
                take(lines::<true>(qq, !occ), 3, 3);
                take(lines::<false>(qq, !occ), 3, 3);
            }
        }
        Held([t[0].planes(), t[1].planes()])
    }

    /// Per side pawns' squares, and squares lines or knights hit once and from
    /// more than one direction. Two pieces behind each other on a line count as
    /// one, and so do two knights.
    #[inline(always)]
    fn fast((pieces, colors): &Men) -> Held {
        let queens = [0, 1].map(|c| if ZONE == 8 { pieces[QUEEN] & colors[c] != 0 } else { true });
        if !(queens[0] | queens[1]) {
            return Held::default();
        }
        let (once, twice) = hits(pieces, colors);
        let pawns = pieces[PAWN];
        let (w, b) = (pawns & colors[0], pawns & colors[1]);
        let pawn = [(w & NOT_A) << 7 | (w & NOT_H) << 9, (b & NOT_A) >> 9 | (b & NOT_H) >> 7];
        let zone = zone([0, 1].map(|c| (pieces[KING] & colors[c]).trailing_zeros() as u8 & 63));
        let zone = [0, 1].map(|c| if queens[c] { zone[c] } else { 0 });
        Held([0, 1].map(|c| {
            let any = pawn[c] | once[c];
            let guarded = if STATES == 7 { any & (pawn[c ^ 1] | once[c ^ 1]) } else { 0 };
            [guarded & zone[c], (pawn[c] | twice[c]) & zone[c], once[c] & !pawn[c] & zone[c], 0]
        }))
    }

    /// Only the squares that count, with the kings where they stand.
    #[inline(always)]
    fn seen(&self, ksq: [u8; 2]) -> [[u64; 4]; 2] {
        if ZONE == 1 || WAY == 3 {
            return self.0;
        }
        let mask = zone(ksq);
        [0, 1].map(|c| self.0[c].map(|p| p & mask[c]))
    }
}

/// Every change between two positions: side, square, code before and after (0: none).
#[inline(always)]
pub fn changes(was: &Held, now: &Held, was_ksq: [u8; 2], ksq: [u8; 2], mut f: impl FnMut(usize, usize, usize, usize)) {
    let (was, now) = (was.seen(was_ksq), now.seen(ksq));
    let code = |p: &[u64; 4], sq: usize| {
        (p[0] >> sq & 1 | (p[1] >> sq & 1) << 1 | (p[2] >> sq & 1) << 2 | (p[3] >> sq & 1) << 3) as usize
    };
    for c in 0..2 {
        let (a, b) = (&was[c], &now[c]);
        let mut set = (a[0] ^ b[0]) | (a[1] ^ b[1]) | (a[2] ^ b[2]) | (a[3] ^ b[3]);
        while set != 0 {
            let sq = pop_lsb(&mut set);
            f(c, sq, code(a, sq), code(b, sq));
        }
    }
}

/// `changes` for `WAY` 3: `f` gets both indices as White sees them unflipped, to
/// be put into a view's terms by `turn`, and whether each is a row to be used.
#[inline(always)]
pub fn changes_fast(Held(a): &Held, Held(b): &Held, mut f: impl FnMut(usize, usize, usize, bool, bool)) {
    let differ = |c: usize| (a[c][0] ^ b[c][0]) | (a[c][1] ^ b[c][1]) | (a[c][2] ^ b[c][2]);
    let mut set = [differ(0), differ(1)];
    let mut n = set[0].count_ones() + set[1].count_ones();
    while n != 0 {
        n -= 1;
        let c = (set[0] == 0) as usize;
        let sq = pop_lsb(&mut set[c]);
        let code = |p: &[u64; 4]| (p[0] >> sq & 1 | (p[1] >> sq & 1) << 1 | (p[2] >> sq & 1) << 2) as usize;
        let (was, now) = (code(&a[c]), code(&b[c]));
        let at = c << 9 | sq << 3;
        f(c, at | was, at | now, was != 0, now != 0);
    }
}

/// What turns an index of `changes_fast` into the view's.
#[inline(always)]
pub fn turn(persp: usize, flip: usize) -> usize {
    persp << 9 | flip << 3
}

/// The row of a code (2 to 11; 0 gives one that is not to be used) as `persp` sees it.
#[inline(always)]
pub fn index(persp: usize, flip: usize, c: usize, sq: usize, code: usize) -> usize {
    ((c ^ persp) * 64 + (sq ^ flip)) * CODES + if WAY == 3 { code } else { code.saturating_sub(2) }
}

/// Every active row of a view.
pub fn active(men: &Men, ksq: [u8; 2], persp: usize, flip: usize, mut f: impl FnMut(usize)) {
    changes(&Held::default(), &Held::of(men), ksq, ksq, |c, sq, _, now| {
        if !OWN || c != persp {
            f(index(persp, flip, c, sq, now));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn both_ways_agree() {
        // `lines` against the tables, on random boards.
        crate::attacks::init();
        let mut s = 0x9E37_79B9_7F4A_7C15u64;
        let mut rnd = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        for _ in 0..20_000 {
            let (occ, a) = (rnd() & rnd(), rnd() & rnd() & rnd());
            let x = a & occ;
            let (up, down) = (lines::<true>([x; 8], !occ), lines::<false>([x; 8], !occ));
            let (mut diagonal, mut straight, mut set) = (0, 0, x);
            while set != 0 {
                let sq = pop_lsb(&mut set);
                diagonal |= bishop_attacks(sq, occ);
                straight |= rook_attacks(sq, occ);
            }
            assert_eq!(up[0] | up[1] | down[0] | down[1], diagonal);
            assert_eq!(up[4] | up[5] | down[4] | down[5], straight);
        }
    }
}
