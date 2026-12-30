//! Threat inputs, version 2 (`--features threats`; design in
//! `docs/threats-v2.md`).
//!
//! A threat is a pair of pieces where the second stands on a square the first
//! attacks: (attacker, its square, target, its square). Only a pruned set of
//! pairs are features: no king as attacker or target, pawns attack only
//! knights and rooks, bishops and rooks do not target queens. A slider sees
//! the first piece on each line only. Pawn-against-pawn relations belong to
//! a separate family (pawn pairs, not built here). The inputs and this set of
//! pairs are Stockfish's idea, which Reckless, PlentyChess and others use too.
//!
//! What a move changes is first found as raw changes of the threat set
//! (`Delta`: two pieces, two squares, added or removed), independent of any
//! view. A view turns them into feature indices (`index`) only when its
//! accumulator is actually brought up to date.
//!
//! Numbering, in a view (flipped for Black, mirrored when that side's king is
//! on files e-h): the attacker and target as the viewer sees them (own or the
//! opponent's), then the attacker's square, then the place of the target's
//! square among the squares the attacker would reach on an empty board.
//! Dense: 59,808 features. Two features that always fire together (two
//! pieces of one type attacking each other) count once: the one whose
//! attacker stands on the lower square of the view.

use crate::answers::Heavy;
use crate::attacks::*;
use crate::position::Position;
use crate::types::*;

/// Number of threat features per view.
pub const FEATURES: usize = PAIR_BASE[10][10] as usize;
const _: () = assert!(FEATURES == 59_808);

/// Bit `target` of entry `attacker` (piece codes; `NO_PIECE` hits and is hit
/// by nothing): whether the pair is a feature.
const ELIGIBLE: [u16; 16] = {
    let mut t = [0u16; 16];
    let mut a = 0;
    while a < 12 {
        t[a] = (TARGETS[a % 6] as u16) * 0x41;
        a += 1;
    }
    t
};

/// For a piece type, all ones or zero per kind of reach and of piece, so that
/// `Board` needs no branch on the type: its own reach (pawn, knight, bishop,
/// rook, in this order; the queen has the last two), and which pieces beyond
/// knights and rooks it may hit (pawns and bishops, queens).
#[derive(Clone, Copy)]
#[repr(align(64))]
struct Masks {
    reach: [u64; 4],
    minor: u64,
    queen: u64,
    /// Pawns, and bishops and rooks, may hit this type.
    by_pawn: u64,
    by_slider: u64,
}

const MASKS: [Masks; 6] = {
    const fn on(b: bool) -> u64 {
        if b { !0 } else { 0 }
    }
    let mut t = [Masks { reach: [0; 4], minor: 0, queen: 0, by_pawn: 0, by_slider: 0 }; 6];
    let mut pt = 0;
    while pt < KING {
        t[pt] = Masks {
            reach: [on(pt == PAWN), on(pt == KNIGHT), on(pt == BISHOP || pt == QUEEN), on(pt == ROOK || pt == QUEEN)],
            minor: on(TARGETS[pt] >> BISHOP & 1 != 0),
            queen: on(TARGETS[pt] >> QUEEN & 1 != 0),
            by_pawn: on(TARGETS[PAWN] >> pt & 1 != 0),
            by_slider: on(TARGETS[BISHOP] >> pt & 1 != 0),
        };
        pt += 1;
    }
    t
};

/// More changes than one move can make. A step that adds or removes one
/// piece changes at most 8 of its own threats, 20 on it (4 pawns, 8 knights,
/// 8 sliders) and 8 seen through its square: 36. A capture in place changes
/// at most 2 x 8 + 2 x 20 = 56. En passant is three steps (108), castling
/// four of which two are king steps (8 each), and a capture with the one that
/// answers it (`record_recapture`) two steps and one in place (128), so 128 is
/// the most.
pub const MAX_DELTAS: usize = 128;

/// At most eight threats per piece and 32 pieces.
pub const MAX_ACTIVE: usize = 256;

/// Target types each attacker type may hit, as a bit set over piece types
/// (bit 0 pawn ... bit 4 queen; kings never).
const TARGETS: [u8; 6] = [
    1 << KNIGHT | 1 << ROOK,                                       // pawn
    1 << PAWN | 1 << KNIGHT | 1 << BISHOP | 1 << ROOK | 1 << QUEEN, // knight
    1 << PAWN | 1 << KNIGHT | 1 << BISHOP | 1 << ROOK,             // bishop
    1 << PAWN | 1 << KNIGHT | 1 << BISHOP | 1 << ROOK,             // rook
    1 << PAWN | 1 << KNIGHT | 1 << BISHOP | 1 << ROOK | 1 << QUEEN, // queen
    0,                                                             // king
];

#[cfg(test)]
fn eligible(attacker_type: usize, target_type: usize) -> bool {
    TARGETS[attacker_type] >> target_type & 1 != 0
}

const fn steps(sq: usize, deltas: &[(i32, i32)], slide: bool) -> u64 {
    let (f, r) = ((sq & 7) as i32, (sq >> 3) as i32);
    let mut set = 0u64;
    let mut i = 0;
    while i < deltas.len() {
        let (mut nf, mut nr) = (f + deltas[i].0, r + deltas[i].1);
        while nf >= 0 && nf < 8 && nr >= 0 && nr < 8 {
            set |= 1u64 << (nr * 8 + nf);
            if !slide {
                break;
            }
            nf += deltas[i].0;
            nr += deltas[i].1;
        }
        i += 1;
    }
    set
}

/// Empty-board reach of each attacker kind from each square, in the view's
/// orientation: 0 own pawn (up the board), 1 opponent's pawn (down), 2
/// knight, 3 bishop, 4 rook, 5 queen. Pawns only from ranks 2-7.
const PATTERN: [[u64; 64]; 6] = {
    const KNIGHT_STEPS: [(i32, i32); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];
    const DIAG: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
    const ORTHO: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    const ALL: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
    let mut t = [[0u64; 64]; 6];
    let mut sq = 0;
    while sq < 64 {
        if sq >= 8 && sq < 56 {
            t[0][sq] = steps(sq, &[(-1, 1), (1, 1)], false);
            t[1][sq] = steps(sq, &[(-1, -1), (1, -1)], false);
        }
        t[2][sq] = steps(sq, &KNIGHT_STEPS, false);
        t[3][sq] = steps(sq, &DIAG, true);
        t[4][sq] = steps(sq, &ORTHO, true);
        t[5][sq] = steps(sq, &ALL, true);
        sq += 1;
    }
    t
};

/// Pattern squares of a kind on all squares before each square, and in the
/// last slot the kind's total (84, 84, 336, 560, 896, 1456).
const BEFORE: [[u16; 65]; 6] = {
    let mut t = [[0u16; 65]; 6];
    let mut k = 0;
    while k < 6 {
        let mut sq = 0;
        while sq < 64 {
            t[k][sq + 1] = t[k][sq] + PATTERN[k][sq].count_ones() as u16;
            sq += 1;
        }
        k += 1;
    }
    t
};

/// Attacker as the viewer sees it, 0-9: own pawn, knight, bishop, rook,
/// queen, then the opponent's. Its pattern kind.
const fn kind(a: usize) -> usize {
    if a % 5 == 0 { a / 5 } else { a % 5 + 1 }
}

/// First feature of each (attacker, target) pair as the viewer sees them
/// (both 0-9 as for `kind`); pairs that are not features keep the base of
/// the next one and are never used. `PAIR_BASE[10][10]` is the total.
/// Blocks are ordered by attacker, then target (own types, then the
/// opponent's, each in the order pawn..queen).
const PAIR_BASE: [[u32; 11]; 11] = {
    let mut t = [[0u32; 11]; 11];
    let mut next = 0u32;
    let mut a = 0;
    while a < 10 {
        let mut v = 0;
        while v < 10 {
            t[a][v] = next;
            if TARGETS[a % 5] >> (v % 5) & 1 != 0 {
                next += BEFORE[kind(a)][64] as u32;
            }
            v += 1;
        }
        a += 1;
    }
    t[10][10] = next;
    t
};

/// The rule of the lean form for the threat rows (docs/netformat.md): the
/// target's squares, of those that attacker `a` reaches from `from`, for which
/// some board of a network has the feature. Attacker and target as the viewer
/// sees them. No pawn stands on the first or the last rank, and of two pieces of
/// one type only the threat from the lower square counts.
const fn asked_squares(a: usize, from: usize, target: usize, heavy: Heavy) -> u64 {
    let (at, tt) = (a % 5, target % 5);
    let queen = at == QUEEN || tt == QUEEN;
    let rook = at == ROOK || tt == ROOK;
    if TARGETS[at] >> tt & 1 == 0 || (queen && !heavy.queens) || (rook && !heavy.rooks) {
        return 0;
    }
    let mut squares = PATTERN[kind(a)][from];
    if tt == PAWN {
        squares &= 0x00FF_FFFF_FFFF_FF00;
    }
    if at == tt {
        squares &= !1 << from;
    }
    squares
}

/// Whether the lean form has the row of each feature, in their order.
pub fn asked(heavy: Heavy) -> Vec<bool> {
    let mut rows = Vec::with_capacity(FEATURES);
    for pair in (0..100).filter(|pair| TARGETS[pair / 10 % 5] >> (pair % 5) & 1 != 0) {
        for from in 0..64 {
            let (mut reach, asked) = (PATTERN[kind(pair / 10)][from], asked_squares(pair / 10, from, pair % 10, heavy));
            while reach != 0 {
                rows.push(asked >> pop_lsb(&mut reach) & 1 != 0);
            }
        }
    }
    debug_assert!(rows.len() == FEATURES);
    rows
}

/// How many it has.
pub const fn count_asked(heavy: Heavy) -> usize {
    let (mut rows, mut i) = (0, 0);
    while i < 100 * 64 {
        rows += asked_squares(i / 640, i % 64, i / 64 % 10, heavy).count_ones() as usize;
        i += 1;
    }
    rows
}

/// For each view and pair of piece codes (attacker | target << 4, as they
/// stand side by side in a `Delta`): the pair's first feature (bits 0-23), the
/// attacker's pattern kind (bits 24-26), bit 30 whether the pair is a
/// feature at all, bit 31 whether it is mutual (same type both ways).
const PAIRS: [[u32; 256]; 2] = {
    let mut t = [[0u32; 256]; 2];
    let mut persp = 0;
    while persp < 2 {
        let mut attacker = 0;
        while attacker < 12 {
            let mut target = 0;
            while target < 12 {
                let (at, tt) = (attacker % 6, target % 6);
                if at != KING && tt != KING && TARGETS[at] >> tt & 1 != 0 {
                    let a = ((attacker / 6) ^ persp) * 5 + at;
                    let v = ((target / 6) ^ persp) * 5 + tt;
                    t[persp][attacker | target << 4] =
                        PAIR_BASE[a][v] | (kind(a) as u32) << 24 | 1 << 30 | ((at == tt) as u32) << 31;
                }
                target += 1;
            }
            attacker += 1;
        }
        persp += 1;
    }
    t
};

/// One change of the threat set, the same for both views. The attacker has the
/// lower half and the target the upper one, squares outside and piece codes (as
/// in `Position::board`) inside: attacker's square in bits 0-5, its code in 12-15,
/// target's code in 16-19, its square in 24-29. Bit 31 says whether the threat
/// appeared (1) or disappeared (0).
///
/// (Stockfish has the idea too, that a move leaves a list of such changes and each
/// view reads it for itself: its `DirtyThreat`.) The layout is ours. It follows
/// from who writes and reads the changes here:
/// - The codes touch, so that plain code and ARM take both as one number, the
///   index of `PAIRS`, with one shift and one mask.
/// - The attacker's code ends its half: with AVX2 a shift of 16-bit numbers brings
///   it down with nothing above it, and no mask is needed. The target's fills a byte
///   alone and is a shuffle's index where it stands.
/// - The attacker's square is wanted as a number by itself (`rows`), so it needs no
///   shift. Each square has a byte of its own, for AVX-512 writes the changes byte by
///   byte (`rays`).
/// - Vector code reads the sign of eight changes at once from the top bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Delta(pub u32);

impl Delta {
    #[inline(always)]
    fn new(attacker: usize, from: usize, target: usize, to: usize, add: bool) -> Delta {
        Delta((from | attacker << 12 | target << 16 | to << 24) as u32 | (add as u32) << 31)
    }
    #[cfg_attr(target_feature = "avx2", allow(dead_code))]
    #[inline(always)]
    pub fn add(self) -> bool {
        self.0 >> 31 != 0
    }
    /// The threat itself, without the sign.
    #[cfg(test)]
    #[inline(always)]
    pub fn key(self) -> u32 {
        self.0 & 0x7FFF_FFFF
    }
}

/// Feature of a threat for the side `persp` with view orientation `flip`
/// (square XOR, as in `nnue::View`), and whether it counts: `false` for the
/// duplicate of a mutual pair in this orientation, whose index is a slot
/// that never fires (still in range, so a caller may skip it without a
/// branch).
#[inline(always)]
pub fn index(persp: usize, flip: usize, d: Delta) -> (usize, bool) {
    let raw = d.0 as usize;
    let pair = unsafe { *PAIRS.get_unchecked(persp).get_unchecked(raw >> 12 & 0xFF) };
    debug_assert!(pair >> 30 & 1 != 0, "not a feature: {d:?}");
    let (f, s) = ((raw & 63) ^ flip, (raw >> 24 & 63) ^ flip);
    let keep = pair >> 31 == 0 || f < s;
    let k = (pair >> 24 & 7) as usize;
    let before = unsafe { *BEFORE.get_unchecked(k).get_unchecked(f) } as usize;
    let pattern = unsafe { *PATTERN.get_unchecked(k).get_unchecked(f) };
    debug_assert!(pattern >> s & 1 != 0);
    ((pair & 0xFF_FFFF) as usize + before + (pattern & ((1u64 << s) - 1)).count_ones() as usize, keep)
}

/// Number of rows the threat weights take in memory, and the row of a threat
/// (arguments and second result as for `index`): the features in their own
/// order, but with AVX2 in one that `places::rows` can compute in registers.
#[cfg(not(target_feature = "avx2"))]
pub const ROWS: usize = FEATURES;
#[cfg(not(target_feature = "avx2"))]
#[inline(always)]
pub fn row(persp: usize, flip: usize, d: Delta) -> (usize, bool) {
    index(persp, flip, d)
}
#[cfg(target_feature = "avx2")]
pub use places::{ROWS, row, rows};

/// The order of the threat rows in memory with AVX2 or AVX-512.
///
/// Each attacker (as the viewer sees it, 0-9) has a block for each of the ten
/// targets, whether that is a feature or not; a block has 64 attacker's
/// squares of 2, 8, 16 or 32 rows each (pawn, knight, bishop and rook,
/// queen), one per target's square. Which one follows from the difference of
/// the two squares alone. That is 94,720 rows for 59,808 features, the rest
/// never touched: in return the place is a few shifts and lookups in tables
/// that fit in a register, where the feature's number needs the attacker's
/// reach and a count of its bits.
#[cfg(target_feature = "avx2")]
mod places {
    use super::*;
    use core::arch::x86_64::*;

    /// Rows per attacker's square, as a power of two.
    const SPAN: [u32; 5] = [1, 3, 4, 4, 5];

    /// First row of each attacker as the viewer sees it.
    const START: [u32; 11] = {
        let mut t = [0; 11];
        let mut a = 0;
        while a < 10 {
            t[a + 1] = t[a] + ((10 * 64) << SPAN[a % 5]);
            a += 1;
        }
        t
    };
    pub const ROWS: usize = START[10] as usize;

    /// Place of the target's square by its distance from the attacker's
    /// (`to - from`, modulo 64), to be cut to the attacker's `SPAN`: an entry
    /// of the first table, by the lowest four bits, changed by one of the
    /// second, by bits 2 to 5. Two byte shuffles, where a table by distance
    /// takes many times as long. The numbers were found by trial: no two
    /// squares that a piece reaches from one square share a place
    /// (checked below, as the program is compiled).
    const PLACES: [[u8; 16]; 2] = [
        [3, 17, 27, 30, 17, 4, 14, 31, 26, 14, 22, 28, 29, 11, 1, 0],
        [22, 30, 28, 11, 13, 26, 1, 22, 1, 4, 3, 21, 7, 7, 25, 17],
    ];
    const fn place(apart: usize) -> usize {
        (PLACES[0][apart & 15] ^ PLACES[1][apart >> 2 & 15]) as usize
    }
    const _: () = {
        // Each kind of reach, and the `SPAN` of the pieces that have it.
        const SPANS: [u32; 6] = [SPAN[PAWN], SPAN[PAWN], SPAN[KNIGHT], SPAN[BISHOP], SPAN[ROOK], SPAN[QUEEN]];
        let mut i = 0;
        while i < 6 * 64 {
            let (kind, from) = (i / 64, i % 64);
            let (mut reach, mut taken) = (PATTERN[kind][from], 0u64);
            while reach != 0 {
                let place = place((reach.trailing_zeros() as usize).wrapping_sub(from)) & ((1 << SPANS[kind]) - 1);
                assert!(taken >> place & 1 == 0, "two squares share a place");
                taken |= 1 << place;
                reach &= reach - 1;
            }
            i += 1;
        }
    };

    /// A piece code as the side `persp` sees it, 0-9; 0 for kings.
    const fn seen(persp: usize, code: usize) -> usize {
        if code >= 12 || code % 6 == KING { 0 } else { ((code / 6) ^ persp) * 5 + code % 6 }
    }

    #[inline(always)]
    pub fn row(persp: usize, flip: usize, d: Delta) -> (usize, bool) {
        let raw = d.0 as usize;
        let (attacker, target) = (raw >> 12 & 15, raw >> 16 & 15);
        let (f, s) = ((raw & 63) ^ flip, (raw >> 24 & 63) ^ flip);
        let a = seen(persp, attacker);
        let span = SPAN[a % 5];
        let place = place(s.wrapping_sub(f)) & ((1 << span) - 1);
        (START[a] as usize + ((seen(persp, target) << 6 | f) << span) + place, attacker % 6 != target % 6 || f < s)
    }

    /// The tables of `rows` for one side, by piece code: `START` for an
    /// attacker, `seen` times 64 for a target, both with a bit for the type of
    /// piece in the top five.
    #[cfg(avx512)]
    #[repr(align(64))]
    struct Tables {
        start: [u32; 16],
        target: [u32; 16],
    }
    #[cfg(avx512)]
    static TABLES: [Tables; 2] = {
        let mut t = [const { Tables { start: [0; 16], target: [0; 16] } }; 2];
        let mut i = 0;
        while i < 24 {
            let (persp, code) = (i / 12, i % 12);
            let kind = if code % 6 == KING { 0 } else { 1 << (27 + code % 6) };
            t[persp].start[code] = START[seen(persp, code)] | kind;
            t[persp].target[code] = (seen(persp, code) as u32) << 6 | kind;
            i += 1;
        }
        t
    };
    /// `SPAN` by piece code, and the mask that cuts `PLACE` to it.
    #[cfg(avx512)]
    static CUT: ([u32; 16], [u32; 16]) = {
        let mut t = ([0; 16], [0; 16]);
        let mut code = 0;
        while code < 12 {
            if code % 6 != KING {
                t.0[code] = SPAN[code % 6];
                t.1[code] = (1 << SPAN[code % 6]) - 1;
            }
            code += 1;
        }
        t
    };

    /// The rows of `deltas` for one side, as addresses in the weights that
    /// start at `weights` with `WIDTH` bytes a row: appeared to `add`, gone
    /// to `sub`, the number of each returned. Eight at a time, the places of
    /// `row` in one register.
    ///
    /// # Safety
    /// `add` and `sub` must have room for all of them and seven more.
    #[cfg(avx512)]
    #[inline(always)]
    pub unsafe fn rows<const WIDTH: usize>(
        deltas: &Deltas,
        persp: usize,
        flip: usize,
        weights: *const i8,
        add: *mut *const i8,
        sub: *mut *const i8,
    ) -> (usize, usize) {
        const { assert!(WIDTH % 64 == 0) };
        unsafe {
            let table = |t: &[u32; 16], i: __m256i| {
                let t = t.as_ptr().cast::<__m256i>();
                _mm256_permutex2var_epi32(_mm256_loadu_si256(t), i, _mm256_loadu_si256(t.add(1)))
            };
            let t = TABLES.get_unchecked(persp);
            let flip = _mm256_set1_epi32((flip | flip << 24) as i32);
            let square = _mm256_set1_epi32(63);
            let (mut na, mut ns) = (0, 0);
            let mut k = 0;
            while k < deltas.n {
                let d = _mm256_loadu_si256(deltas.list.as_ptr().add(k).cast());
                let live = _bzhi_u32(0xFF, (deltas.n - k) as u32) as u8;
                // The lookups read only the lowest bits of their indices.
                let attacker = _mm256_srli_epi32::<12>(d);
                let start = table(&t.start, attacker);
                let target = table(&t.target, _mm256_srli_epi32::<16>(d));
                let x = _mm256_xor_si256(d, flip);
                let f = _mm256_and_si256(x, square);
                let s = _mm256_and_si256(_mm256_srli_epi32::<24>(x), square);
                let place = _mm512_castsi512_si256(_mm512_permutex2var_epi8(
                    _mm512_loadu_si512(PLACE_TABLE.0.as_ptr().cast()),
                    _mm512_castsi256_si512(_mm256_sub_epi32(s, f)),
                    _mm512_loadu_si512(PLACE_TABLE.0.as_ptr().add(64).cast()),
                ));
                let place = _mm256_and_si256(place, table(&CUT.1, attacker));
                let row = _mm256_sllv_epi32(_mm256_or_si256(target, f), table(&CUT.0, attacker));
                let row = _mm256_add_epi32(_mm256_add_epi32(row, start), place);
                // In units of 64 bytes, so that it stays within 32 bits; the
                // type bits go here.
                let row = _mm256_and_si256(row, _mm256_set1_epi32((1 << 20) - 1));
                let row = match WIDTH / 64 {
                    1 => row,
                    3 => _mm256_add_epi32(row, _mm256_add_epi32(row, row)),
                    w => _mm256_mullo_epi32(row, _mm256_set1_epi32(w as i32)),
                };
                let at = _mm512_add_epi64(_mm512_slli_epi64::<6>(_mm512_cvtepu32_epi64(row)), _mm512_set1_epi64(weights as i64));
                // Of two pieces of one type that hit each other, only the
                // threat from the lower square is a feature.
                let types = _mm256_set1_epi32(0x1F << 27);
                let mutual = _mm256_test_epi32_mask(_mm256_and_si256(start, target), types);
                let keep = live & !_mm256_mask_cmpge_epi32_mask(mutual, f, s);
                let plus = _mm256_movepi32_mask(d);
                _mm512_storeu_si512(add.add(na).cast(), _mm512_maskz_compress_epi64(keep & plus, at));
                _mm512_storeu_si512(sub.add(ns).cast(), _mm512_maskz_compress_epi64(keep & !plus, at));
                na += (keep & plus).count_ones() as usize;
                ns += (keep & !plus).count_ones() as usize;
                k += 8;
            }
            (na, ns)
        }
    }

    /// The tables of `rows` with AVX2, by piece code, a byte each: `START` in
    /// units of `UNIT` and `seen` for each side, then `SPAN`, the mask that
    /// cuts a place to it, and the type of piece.
    #[cfg(not(avx512))]
    static BYTES: ([[u8; 16]; 2], [[u8; 16]; 2], [u8; 16], [u8; 16], [u8; 16]) = {
        let mut t = ([[0; 16]; 2], [[0; 16]; 2], [0; 16], [0; 16], [0; 16]);
        let mut i = 0;
        while i < 24 {
            let (persp, code) = (i / 12, i % 12);
            if code % 6 != KING {
                let start = START[seen(persp, code)];
                assert!(start % UNIT == 0 && start / UNIT < 256);
                t.0[persp][code] = (start / UNIT) as u8;
                t.1[persp][code] = seen(persp, code) as u8;
                t.2[code] = SPAN[code % 6] as u8;
                t.3[code] = (1 << SPAN[code % 6]) - 1;
                t.4[code] = (code % 6) as u8;
            }
            i += 1;
        }
        t
    };
    #[cfg(not(avx512))]
    const UNIT: u32 = 1280;

    /// `rows` with AVX2: every lookup is a shuffle of bytes in a register (a
    /// gather is slow on many processors), and a table of permutations closes
    /// up the addresses that stay.
    ///
    /// # Safety
    /// `add` and `sub` must have room for all of them and seven more.
    #[cfg(not(avx512))]
    #[inline(always)]
    pub unsafe fn rows<const WIDTH: usize>(
        deltas: &Deltas,
        persp: usize,
        flip: usize,
        weights: *const i8,
        add: *mut *const i8,
        sub: *mut *const i8,
    ) -> (usize, usize) {
        const { assert!(WIDTH % 64 == 0) };
        unsafe {
            let load = |t: &[u8; 16]| _mm256_broadcastsi128_si256(_mm_loadu_si128(t.as_ptr().cast()));
            let (starts, seens) = (load(BYTES.0.get_unchecked(persp)), load(BYTES.1.get_unchecked(persp)));
            let (spans, cuts, types) = (load(&BYTES.2), load(&BYTES.3), load(&BYTES.4));
            let places = [load(&PLACES[0]), load(&PLACES[1])];
            // Also 64 more for the target's square, so that its distance from
            // the attacker's is never below zero.
            let flip = _mm256_set1_epi32((flip | (flip | 64) << 24) as i32);
            // Shuffles write zeros where the top bit of a byte is set: around the
            // attacker's code in the lowest byte, and the target's in the third.
            let tops = [0x8080_8000u32, 0x8000_8080].map(|t| _mm256_set1_epi32(t as i32));
            let (mut na, mut ns) = (0, 0);
            let mut k = 0;
            while k < deltas.n {
                let d = _mm256_loadu_si256(deltas.list.as_ptr().add(k).cast());
                let left = deltas.n - k;
                let live = if left >= 8 { 0xFF } else { (1u32 << left) - 1 };
                let attacker = _mm256_or_si256(_mm256_srli_epi16::<12>(d), tops[0]);
                let target = _mm256_or_si256(d, tops[1]);
                let x = _mm256_xor_si256(d, flip);
                let f = _mm256_and_si256(x, _mm256_set1_epi32(63));
                // 64 and the distance (without the sign, which stands above).
                let s = _mm256_and_si256(_mm256_srli_epi32::<24>(x), _mm256_set1_epi32(127));
                let apart = _mm256_sub_epi32(s, f);
                let place = _mm256_xor_si256(
                    _mm256_shuffle_epi8(places[0], apart),
                    _mm256_shuffle_epi8(places[1], _mm256_srli_epi16::<2>(apart)),
                );
                let place = _mm256_and_si256(place, _mm256_shuffle_epi8(cuts, attacker));
                let start = _mm256_madd_epi16(_mm256_shuffle_epi8(starts, attacker), _mm256_set1_epi32(UNIT as i32));
                let row = _mm256_or_si256(_mm256_srli_epi32::<10>(_mm256_shuffle_epi8(seens, target)), f);
                let row = _mm256_sllv_epi32(row, _mm256_shuffle_epi8(spans, attacker));
                let row = _mm256_add_epi32(_mm256_add_epi32(row, start), place);
                // As in the AVX-512 version.
                let row = match WIDTH / 64 {
                    1 => row,
                    3 => _mm256_add_epi32(row, _mm256_add_epi32(row, row)),
                    w => _mm256_mullo_epi32(row, _mm256_set1_epi32(w as i32)),
                };
                // Of two pieces of one type that hit each other, only the
                // threat from the lower square is a feature: a distance above
                // zero, 64 and more here.
                let hit = _mm256_srli_epi32::<16>(_mm256_shuffle_epi8(types, target));
                let mutual = _mm256_cmpeq_epi32(_mm256_shuffle_epi8(types, attacker), hit);
                let upward = _mm256_slli_epi32::<25>(apart);
                let mask = |x: __m256i| _mm256_movemask_ps(_mm256_castsi256_ps(x)) as u32;
                let keep = live & !mask(_mm256_andnot_si256(upward, mutual));
                let plus = mask(d);
                let mut half = |rows: __m128i, keep: u32, plus: u32| {
                    let at = _mm256_slli_epi64::<6>(_mm256_cvtepu32_epi64(rows));
                    let at = _mm256_add_epi64(at, _mm256_set1_epi64x(weights as i64));
                    let (a, b) = (keep & plus & 15, keep & !plus & 15);
                    let close = |m: u32| _mm256_permutevar8x32_epi32(at, _mm256_load_si256((&raw const CLOSE_UP[m as usize]).cast()));
                    _mm256_storeu_si256(add.add(na).cast(), close(a));
                    _mm256_storeu_si256(sub.add(ns).cast(), close(b));
                    na += a.count_ones() as usize;
                    ns += b.count_ones() as usize;
                };
                half(_mm256_castsi256_si128(row), keep, plus);
                half(_mm256_extracti128_si256::<1>(row), keep >> 4, plus >> 4);
                k += 8;
            }
            (na, ns)
        }
    }

    /// For each set of four 64-bit numbers the permutation (of their 32-bit
    /// halves) that brings its members to the front. The places behind them repeat
    /// the first of the four, whole: `Accumulators::step` asks for the memory of
    /// the first rows of a list without looking how many there are.
    #[cfg(not(avx512))]
    static CLOSE_UP: [Halves; 16] = {
        let mut t = [const { Halves([0, 1, 0, 1, 0, 1, 0, 1]) }; 16];
        let mut m = 0;
        while m < 16 {
            let (mut n, mut i) = (0, 0);
            while i < 4 {
                if m >> i & 1 != 0 {
                    t[m].0[2 * n] = 2 * i as u32;
                    t[m].0[2 * n + 1] = 2 * i as u32 + 1;
                    n += 1;
                }
                i += 1;
            }
            m += 1;
        }
        t
    };
    #[cfg(not(avx512))]
    #[repr(align(32))]
    struct Halves([u32; 8]);

    /// `place` by the distance modulo 128.
    #[cfg(avx512)]
    static PLACE_TABLE: PlaceTable = {
        let mut t = PlaceTable([0; 128]);
        let mut i = 0;
        while i < 128 {
            t.0[i] = place(i) as u8;
            i += 1;
        }
        t
    };
    #[cfg(avx512)]
    #[repr(align(64))]
    struct PlaceTable([u8; 128]);
}

/// Every threat of a board, as `f(attacker, from, target, to)`.
#[inline(always)]
fn for_each(pieces: &[u64; 6], colors: &[u64; 2], board: &[u8; 64], mut f: impl FnMut(usize, usize, usize, usize)) {
    let occ = colors[0] | colors[1];
    let nonking = occ & !pieces[KING];
    let by_type = [pieces[KNIGHT] | pieces[ROOK], nonking, nonking & !pieces[QUEEN], nonking & !pieces[QUEEN], nonking];
    for c in [WHITE, BLACK] {
        for pt in PAWN..KING {
            let mut bb = pieces[pt] & colors[c];
            while bb != 0 {
                let from = pop_lsb(&mut bb);
                let reach = if pt == PAWN { pawn_attacks(c, from) } else { piece_attacks(pt, from, occ) };
                let mut att = reach & by_type[pt];
                while att != 0 {
                    let to = pop_lsb(&mut att);
                    f(c * 6 + pt, from, board[to] as usize, to);
                }
            }
        }
    }
}

/// The rows of the active features of `pos` for the side `persp` with
/// orientation `flip`. Returns how many were written to `out`.
#[inline]
pub fn active(pos: &Position, persp: usize, flip: usize, out: &mut [u32; MAX_ACTIVE]) -> usize {
    let mut n = 0;
    for_each(&pos.pieces, &pos.colors, &pos.board, |a, from, t, to| {
        if let (i, true) = row(persp, flip, Delta::new(a, from, t, to, true)) {
            // At most 8 per piece and 32 pieces.
            unsafe { *out.get_unchecked_mut(n) = i as u32 };
            n += 1;
        }
    });
    n
}

/// Every threat that is a feature, those of mutual pairs both ways.
#[cfg(target_feature = "avx2")]
pub fn every(mut f: impl FnMut(Delta)) {
    for pair in 0..12 * 12 {
        let (attacker, target) = (pair / 12, pair % 12);
        if attacker % 6 == KING || TARGETS[attacker % 6] >> (target % 6) & 1 == 0 {
            continue;
        }
        for from in 0..64 {
            let mut reach = PATTERN[(PAIRS[WHITE][attacker | target << 4] >> 24 & 7) as usize][from];
            while reach != 0 {
                f(Delta::new(attacker, from, target, pop_lsb(&mut reach), true));
            }
        }
    }
}

/// The changes of the threat set made by one move.
#[derive(Clone, Copy)]
pub struct Deltas {
    pub n: usize,
    /// With room for what `extend` writes past the last change.
    pub list: [Delta; MAX_DELTAS + GROUP],
}

/// Changes are written this many at a time, however few there are.
const GROUP: usize = if cfg!(avx512) { 16 } else { 2 };

impl Deltas {
    #[cfg(test)]
    pub const fn new() -> Deltas {
        Deltas { n: 0, list: [Delta(0); MAX_DELTAS + GROUP] }
    }

    #[cfg_attr(target_feature = "avx2", allow(dead_code))]
    #[inline(always)]
    pub fn as_slice(&self) -> &[Delta] {
        unsafe { self.list.get_unchecked(..self.n) }
    }
}

/// Write `f(sq)` for every square of `set`, lowest first, to `list` from `n`
/// on; returns the new length. Most sets have up to two squares, in no
/// pattern a processor could learn: writing two whatever their number costs
/// less than a mispredicted loop, and less than writing four.
#[inline(always)]
fn extend(list: &mut [Delta; MAX_DELTAS + GROUP], n: usize, mut set: u64, f: impl Fn(usize) -> u32) -> usize {
    let end = n + set.count_ones() as usize;
    debug_assert!(end <= MAX_DELTAS);
    let mut at = n;
    loop {
        for k in 0..GROUP {
            let sq = (set.trailing_zeros() & 63) as usize;
            set &= set.wrapping_sub(1);
            unsafe { *list.get_unchecked_mut(at + k) = Delta(f(sq)) };
        }
        at += GROUP;
        if at >= end {
            return end;
        }
    }
}

/// The board in the middle of a move: the one before it, `prev`, of which
/// only the pieces on squares of `occ` are still there. A piece already on
/// its new square is in `occ` alone, enough to block a line. (One step looks
/// at another's new square only in castling, at the king's, which is in no
/// threat; the board before the move has nothing there, which is in none
/// either.) Nothing here looks at the step's own square.
#[derive(Clone, Copy)]
struct Board<'a> {
    prev: &'a Position,
    occ: u64,
}

impl Board<'_> {
    /// The threats of and on `piece` standing on `sq`, given the slider
    /// reach `r` (rook) and `b` (bishop) from `sq`.
    #[inline(always)]
    fn around(self, list: &mut [Delta; MAX_DELTAS + GROUP], n: usize, piece: usize, sq: usize, r: u64, b: u64, add: bool) -> usize {
        let Board { prev, occ } = self;
        let p = &prev.pieces;
        let pt = type_of(piece);
        let m = &MASKS[pt];
        let sign = (add as u32) << 31;
        let knight = knight_attacks(sq);

        let reach = pawn_attacks(piece / 6, sq) & m.reach[0] | knight & m.reach[1] | b & m.reach[2] | r & m.reach[3];
        let targets = p[KNIGHT] | p[ROOK] | (p[PAWN] | p[BISHOP]) & m.minor | p[QUEEN] & m.queen;
        let own = sign | (piece << 12 | sq) as u32;
        let n = extend(list, n, reach & targets & occ, |to| own | (prev.board[to] as u32) << 16 | (to as u32) << 24);

        let pawns = pawn_attacks(BLACK, sq) & prev.colors[WHITE] | pawn_attacks(WHITE, sq) & prev.colors[BLACK];
        let from = knight & p[KNIGHT]
            | (r | b) & p[QUEEN]
            | (b & p[BISHOP] | r & p[ROOK]) & m.by_slider
            | pawns & p[PAWN] & m.by_pawn;
        let on = sign | (piece << 16 | sq << 24) as u32;
        extend(list, n, from & occ, |from| on | (prev.board[from] as u32) << 12 | from as u32)
    }

    /// Put `piece` on `sq` (`add`), or take it off. Not inlined: `record`
    /// has seven calls, and this much code in each crowds the instruction
    /// cache.
    #[inline(never)]
    fn step(self, list: &mut [Delta; MAX_DELTAS + GROUP], mut n: usize, piece: usize, sq: usize, add: bool) -> usize {
        let Board { prev, occ } = self;
        let (r, b) = (rook_attacks(sq, occ), bishop_attacks(sq, occ));
        if type_of(piece) != KING {
            n = self.around(list, n, piece, sq, r, b, add);
        }
        // Lines through `sq`: a slider that sees `sq` sees the first piece
        // beyond it exactly when `sq` is empty.
        let p = &prev.pieces;
        let mut sliders = (b & (p[BISHOP] | p[QUEEN]) | r & (p[ROOK] | p[QUEEN])) & occ;
        // Mostly none or one: the first is worked out whether it is there or
        // not, as in `extend`.
        loop {
            let s = (sliders.trailing_zeros() & 63) as usize;
            let beyond = (r | b) & line(s, sq) & occ & !bit(s);
            let to = (beyond.trailing_zeros() & 63) as usize;
            let (attacker, target) = (prev.board[s] as usize, prev.board[to] as usize);
            let threat = ELIGIBLE[attacker & 15] >> (target & 15) & 1 != 0;
            let keep = (sliders != 0) & (beyond != 0) & threat;
            // Written either way, counted only if it is a threat.
            debug_assert!(n < MAX_DELTAS);
            unsafe { *list.get_unchecked_mut(n) = Delta::new(attacker, s, target, to, !add) };
            n += keep as usize;
            sliders &= sliders.wrapping_sub(1);
            if sliders == 0 {
                return n;
            }
        }
    }

    /// Replace `old` on `sq` by `new` (a capture): no line through `sq`
    /// opens or closes.
    #[inline(always)]
    fn replace(self, list: &mut [Delta; MAX_DELTAS + GROUP], n: usize, old: usize, new: usize, sq: usize) -> usize {
        let (r, b) = (rook_attacks(sq, self.occ), bishop_attacks(sq, self.occ));
        let n = self.around(list, n, old, sq, r, b, false);
        if type_of(new) == KING {
            return n;
        }
        self.around(list, n, new, sq, r, b, true)
    }
}

/// The changes of the threat set made by `mv` in `prev`, written to `out`.
#[inline]
pub fn record(prev: &Position, mv: Move, out: &mut Deltas) {
    #[cfg(avx512)]
    unsafe {
        rays::record(prev, mv, out)
    }
    #[cfg(not(avx512))]
    record_by_sets(prev, mv, out)
}

/// The changes made by two moves together, `first` in `prev` and then one that
/// takes the piece it moved, from `from` on. What came with that piece on its
/// new square and goes with it is not among them. Neither move is castling, a
/// promotion or en passant.
#[inline]
pub fn record_recapture(prev: &Position, first: Move, from: usize, out: &mut Deltas) {
    debug_assert!(matches!(first.flag(), QUIET | DOUBLE_PUSH | CAPTURE));
    #[cfg(avx512)]
    unsafe {
        rays::record_recapture(prev, first, from, out)
    }
    #[cfg(not(avx512))]
    {
        let to = first.to();
        let (piece, taker) = (prev.board[first.from()] as usize, prev.board[from] as usize);
        let list = &mut out.list;
        let mut b = Board { prev, occ: prev.occ() };
        let n = b.step(list, 0, piece, first.from(), false);
        b.occ ^= bit(first.from());
        let n = b.step(list, n, taker, from, false);
        b.occ ^= bit(from);
        out.n = if first.is_capture() {
            b.replace(list, n, prev.board[to] as usize, taker, to)
        } else {
            b.step(list, n, taker, to, true)
        };
    }
}

/// `record` with sets of squares.
#[cfg_attr(avx512, allow(dead_code))]
#[inline]
fn record_by_sets(prev: &Position, mv: Move, out: &mut Deltas) {
    let us = prev.stm;
    let (from, to) = (mv.from(), mv.to());
    let piece = prev.board[from] as usize;
    let placed = if mv.is_promo() { us * 6 + mv.promo_type() } else { piece };
    let Deltas { n: len, list } = out;
    let mut b = Board { prev, occ: prev.occ() };
    let mut n = b.step(list, 0, piece, from, false);
    b.occ ^= bit(from);
    if mv.is_castle() {
        let (rook_from, rook_to) = prev.castling_rook(mv);
        let rook = us * 6 + ROOK;
        n = b.step(list, n, rook, rook_from, false);
        b.occ ^= bit(rook_from);
        // In Chess960 one of the two may come to where the other stood.
        let bare;
        if prev.apart != 0 {
            bare = prev.without_castlers(mv);
            b.prev = &bare;
        }
        n = b.step(list, n, piece, to, true);
        b.occ ^= bit(to);
        n = b.step(list, n, rook, rook_to, true);
    } else if mv.is_capture() && !mv.is_en_passant() {
        n = b.replace(list, n, prev.board[to] as usize, placed, to);
    } else {
        if mv.is_en_passant() {
            n = b.step(list, n, (us ^ 1) * 6 + PAWN, to ^ 8, false);
            b.occ ^= bit(to ^ 8);
        }
        n = b.step(list, n, placed, to, true);
    }
    *len = n;
}

/// `record` for AVX-512 with byte permutes (VBMI): the 64 squares around the
/// one that changes are fetched into one register in the order of the rays
/// that leave it, so that every threat on it, from it and through it falls
/// out of comparisons by byte, without a slider table or a loop over pieces.
///
/// The order: eight lanes of eight bytes, one per direction, clockwise from
/// north, so that opposite directions are four lanes apart. In a lane the
/// squares by distance, one to seven, then one of the knight's squares.
#[cfg(avx512)]
mod rays {
    use super::*;
    use core::arch::x86_64::*;

    #[repr(align(64))]
    struct Bytes([u8; 64]);

    const STEPS: [(i32, i32); 8] = [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)];
    const JUMPS: [(i32, i32); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];

    /// For each square the squares in ray order, and which of them are on
    /// the board (0 is written for the others).
    static AROUND: ([Bytes; 64], [u64; 64]) = {
        let mut t = ([const { Bytes([0; 64]) }; 64], [0u64; 64]);
        let mut p = 0;
        while p < 64 * 64 {
            let (sq, lane, i) = (p / 64, p / 8 % 8, p % 8);
            let (df, dr) = if i < 7 { STEPS[lane] } else { JUMPS[lane] };
            let far = if i < 7 { i as i32 + 1 } else { 1 };
            let (f, r) = ((sq % 8) as i32 + far * df, (sq / 8) as i32 + far * dr);
            if f >= 0 && f < 8 && r >= 0 && r < 8 {
                t.0[sq].0[p % 64] = (r * 8 + f) as u8;
                t.1[sq] |= 1 << (p % 64);
            }
            p += 1;
        }
        t
    };

    /// One bit per kind of piece: pawns by colour, then knight to queen.
    /// Kings and empty squares have none: they are in no threat.
    const fn kind_bit(code: usize) -> u8 {
        match code % 6 {
            _ if code >= 12 => 0,
            PAWN => 1 << (code / 6),
            KING => 0,
            pt => 2 << pt,
        }
    }
    static KIND_BIT: Bytes = {
        let mut t = Bytes([0; 64]);
        let mut i = 0;
        while i < 64 {
            t.0[i] = kind_bit(i % 16);
            i += 1;
        }
        t
    };
    const QUEEN_BIT: u8 = kind_bit(QUEEN);

    /// Whether a piece of code `code` attacks along lane `lane` the square at
    /// place `i` of it.
    const fn attacks(code: usize, lane: usize, i: usize) -> bool {
        match code % 6 {
            PAWN => i == 0 && (if code < 6 { lane == 1 || lane == 7 } else { lane == 3 || lane == 5 }),
            KNIGHT => i == 7,
            BISHOP => i < 7 && lane % 2 == 1,
            ROOK => i < 7 && lane % 2 == 0,
            QUEEN => i < 7,
            _ => false,
        }
    }

    /// Per piece code and place, the kinds a piece in the middle hits there
    /// (`.0`), and the kinds there that hit it (`.1`): features only.
    static HITS: [(Bytes, Bytes); 12] = {
        let mut t = [const { (Bytes([0; 64]), Bytes([0; 64])) }; 12];
        let mut n = 0;
        while n < 12 * 12 * 64 {
            let (piece, other, p) = (n / (12 * 64), n / 64 % 12, n % 64);
            let (lane, i) = (p / 8, p % 8);
            if attacks(piece, lane, i) && TARGETS[piece % 6] >> (other % 6) & 1 != 0 {
                t[piece].0.0[p] |= kind_bit(other);
            }
            // Seen from the other piece the direction is the opposite one.
            if attacks(other, (lane + 4) % 8, i) && TARGETS[other % 6] >> (piece % 6) & 1 != 0 {
                t[piece].1.0[p] |= kind_bit(other);
            }
            n += 1;
        }
        t
    };

    /// Per place, the sliders that see the middle from there.
    static SLIDERS: Bytes = {
        let mut t = Bytes([0; 64]);
        let mut p = 0;
        while p < 64 {
            if p % 8 < 7 {
                t.0[p] = QUEEN_BIT | kind_bit(if p / 8 % 2 == 1 { BISHOP } else { ROOK });
            }
            p += 1;
        }
        t
    };

    /// Where the bytes of up to 16 changes come from: in each group of four a
    /// square from the first register and a piece's code from the second (`LEFT`:
    /// bytes 0 and 1, the attacker; `RIGHT`: bytes 3 and 2, the target).
    const fn places(square: usize, code: usize) -> Bytes {
        let mut t = Bytes([0; 64]);
        let mut k = 0;
        while k < 16 {
            t.0[4 * k + square] = k as u8;
            t.0[4 * k + code] = 64 + k as u8;
            k += 1;
        }
        t
    }
    static LEFT: Bytes = places(0, 1);
    static RIGHT: Bytes = places(3, 2);
    const LEFT_BYTES: u64 = 0x3333_3333_3333_3333;
    const RIGHT_BYTES: u64 = !LEFT_BYTES;

    #[inline(always)]
    unsafe fn load(b: &Bytes) -> __m512i {
        unsafe { _mm512_load_si512(b.0.as_ptr().cast()) }
    }

    /// A lane of ones for every lane of `x` that is not zero, given that no
    /// lane of `x` has its top bit set.
    #[inline(always)]
    fn lanes(x: u64) -> u64 {
        let high = (x + 0x7F7F_7F7F_7F7F_7F7F) & 0x8080_8080_8080_8080;
        (high >> 7) * 0xFF
    }

    /// What is seen from one square.
    #[derive(Clone, Copy)]
    struct View {
        board: __m512i,
        sq: usize,
        /// The squares in ray order and the kinds of the pieces on them.
        squares: __m512i,
        kinds: __m512i,
        /// The first piece of each lane, and with the knight's squares.
        first: u64,
        seen: u64,
    }

    impl View {
        #[inline(always)]
        unsafe fn new(board: __m512i, occ: u64, sq: usize) -> View {
            const TOP: u64 = 0x8080_8080_8080_8080;
            unsafe {
                let squares = load(AROUND.0.get_unchecked(sq));
                let on_board = *AROUND.1.get_unchecked(sq);
                let taken = _mm512_mask_bitshuffle_epi64_mask(on_board, _mm512_set1_epi64(occ as i64), squares);
                let kinds = _mm512_shuffle_epi8(load(&KIND_BIT), _mm512_permutexvar_epi8(squares, board));
                // The lowest bit of each lane: subtracting one from a lane
                // whose top bit is set borrows from no other lane.
                let slides = taken & !TOP;
                let first = slides & !((slides | TOP) - (TOP >> 7));
                View { board, sq, squares, kinds, first, seen: first | taken & TOP }
            }
        }

        /// The squares in `set`, closed up, and the pieces on them.
        #[inline(always)]
        unsafe fn pick(self, set: u64, squares: __m512i) -> (__m512i, __m512i) {
            unsafe {
                let squares = _mm512_maskz_compress_epi8(set, squares);
                (squares, _mm512_permutexvar_epi8(squares, self.board))
            }
        }

        /// Threats from and on `piece` in the middle, to `list` from `n` on.
        #[inline(always)]
        unsafe fn around(self, list: *mut Delta, n: usize, piece: usize, add: bool) -> usize {
            const { assert!(GROUP == 16) };
            unsafe {
                let (hit, hit_by) = HITS.get_unchecked(piece);
                let sign = (add as u32) << 31;
                let own = _mm512_mask_test_epi8_mask(self.seen, self.kinds, load(hit));
                let (squares, codes) = self.pick(own, self.squares);
                let changes = _mm512_maskz_permutex2var_epi8(RIGHT_BYTES, squares, load(&RIGHT), codes);
                let same = _mm512_set1_epi32((sign | (piece << 12 | self.sq) as u32) as i32);
                _mm512_storeu_si512(list.add(n).cast(), _mm512_or_si512(changes, same));
                let n = n + own.count_ones() as usize;

                let on = _mm512_mask_test_epi8_mask(self.seen, self.kinds, load(hit_by));
                let (squares, codes) = self.pick(on, self.squares);
                let codes = _mm512_slli_epi16::<4>(codes);
                let changes = _mm512_maskz_permutex2var_epi8(LEFT_BYTES, squares, load(&LEFT), codes);
                let same = _mm512_set1_epi32((sign | (piece << 16 | self.sq << 24) as u32) as i32);
                _mm512_storeu_si512(list.add(n).cast(), _mm512_or_si512(changes, same));
                debug_assert!(n + on.count_ones() as usize <= MAX_DELTAS);
                n + on.count_ones() as usize
            }
        }

        /// Threats through the middle, which come when it empties and go when
        /// it is taken: a slider that sees it, and the first piece in the
        /// opposite lane.
        #[inline(always)]
        unsafe fn through(self, list: *mut Delta, n: usize, add: bool) -> usize {
            unsafe {
                let queen = _mm512_set1_epi8(QUEEN_BIT as i8);
                let sliders = _mm512_mask_test_epi8_mask(self.first, self.kinds, load(&SLIDERS));
                let queens = _mm512_mask_test_epi8_mask(self.first, self.kinds, queen);
                let others = _mm512_mask_test_epi8_mask(self.first, self.kinds, _mm512_set1_epi8(!QUEEN_BIT as i8));
                // Only a queen's threat on a queen is a feature.
                let from = sliders & (lanes(others.rotate_left(32)) | queens & lanes(queens.rotate_left(32)));
                let to = self.first.rotate_left(32) & lanes(from);
                let opposite = _mm512_shuffle_i64x2::<0b01_00_11_10>(self.squares, self.squares);
                let (squares, codes) = self.pick(from, self.squares);
                let left = _mm512_maskz_permutex2var_epi8(LEFT_BYTES, squares, load(&LEFT), _mm512_slli_epi16::<4>(codes));
                let (squares, codes) = self.pick(to, opposite);
                let right = _mm512_maskz_permutex2var_epi8(RIGHT_BYTES, squares, load(&RIGHT), codes);
                let sign = _mm512_set1_epi32((!add as i32) << 31);
                _mm512_storeu_si512(list.add(n).cast(), _mm512_ternarylogic_epi32::<0xFE>(left, right, sign));
                n + from.count_ones() as usize
            }
        }

        /// `piece` put in the middle or taken off (`Board::step`).
        #[inline(always)]
        unsafe fn step(self, list: *mut Delta, n: usize, piece: usize, add: bool) -> usize {
            unsafe {
                let n = self.around(list, n, piece, add);
                self.through(list, n, add)
            }
        }
    }

    #[inline(always)]
    pub unsafe fn record(prev: &Position, mv: Move, out: &mut Deltas) {
        unsafe {
            let board = _mm512_loadu_si512(prev.board.as_ptr().cast());
            let list = out.list.as_mut_ptr();
            let from = mv.from();
            let piece = prev.board[from] as usize;
            if mv.is_castle() || mv.is_en_passant() {
                return rare(prev, mv, out);
            }
            let placed = if mv.is_promo() { prev.stm * 6 + mv.promo_type() } else { piece };
            let occ = prev.occ();
            let n = View::new(board, occ, from).step(list, 0, piece, false);
            out.n = arrive(prev, mv, board, occ ^ bit(from), placed, list, n);
        }
    }

    /// `placed` comes to where `mv` ends, among the pieces of `occ`.
    #[inline(always)]
    unsafe fn arrive(prev: &Position, mv: Move, board: __m512i, occ: u64, placed: usize, list: *mut Delta, n: usize) -> usize {
        unsafe {
            let there = View::new(board, occ, mv.to());
            if mv.is_capture() {
                let n = there.around(list, n, prev.board[mv.to()] as usize, false);
                there.around(list, n, placed, true)
            } else {
                there.step(list, n, placed, true)
            }
        }
    }

    #[inline(always)]
    pub unsafe fn record_recapture(prev: &Position, first: Move, from: usize, out: &mut Deltas) {
        unsafe {
            let board = _mm512_loadu_si512(prev.board.as_ptr().cast());
            let list = out.list.as_mut_ptr();
            let (piece, taker) = (prev.board[first.from()] as usize, prev.board[from] as usize);
            let occ = prev.occ();
            let n = View::new(board, occ, first.from()).step(list, 0, piece, false);
            let occ = occ ^ bit(first.from());
            let n = View::new(board, occ, from).step(list, n, taker, false);
            out.n = arrive(prev, first, board, occ ^ bit(from), taker, list, n);
        }
    }

    #[cold]
    #[inline(never)]
    fn rare(prev: &Position, mv: Move, out: &mut Deltas) {
        record_by_sets(prev, mv, out);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    fn init() {
        crate::attacks::init();
    }

    fn raw(pos: &Position) -> HashSet<u32> {
        let mut set = HashSet::new();
        for_each(&pos.pieces, &pos.colors, &pos.board, |a, from, t, to| {
            assert!(set.insert(Delta::new(a, from, t, to, false).key()));
        });
        set
    }

    /// Every (attacker, square, target, square) a view can see maps to its
    /// own feature, the features are exactly 0..FEATURES, and of each mutual
    /// pair exactly one counts.
    #[test]
    fn numbering_is_dense_and_unique() {
        for persp in [WHITE, BLACK] {
            let mut seen = vec![false; FEATURES];
            for attacker in 0..12 {
                for target in 0..12 {
                    let (at, tt) = (attacker % 6, target % 6);
                    if at == KING || tt == KING || !eligible(at, tt) {
                        continue;
                    }
                    let a = ((attacker / 6) ^ persp) * 5 + at;
                    for from in 0..64 {
                        let mut reach = PATTERN[kind(a)][from];
                        while reach != 0 {
                            let to = pop_lsb(&mut reach);
                            // Squares as the view sees them, flip 0 or 56 for the side.
                            let flip = persp * 56;
                            let d = Delta::new(attacker, from ^ flip, target, to ^ flip, true);
                            let (i, keep) = index(persp, flip, d);
                            assert!(i < FEATURES);
                            if keep {
                                assert!(!seen[i], "{attacker} {from} {target} {to}");
                                seen[i] = true;
                            } else {
                                assert!(at == tt && from > to);
                            }
                        }
                    }
                }
            }
            // Of the mutual blocks, half the slots never fire.
            let unused = seen.iter().filter(|&&s| !s).count();
            assert_eq!(unused, UNUSED_SLOTS, "persp {persp}");
        }
    }

    /// Slots of mutual pairs that the keep-the-lower-square rule never uses:
    /// for each same-type pair the reach total halves.
    const UNUSED_SLOTS: usize = {
        // own-own and own-opp blocks per type, each counted from both sides:
        // a same-type block whose attacker sits higher never fires.
        let mut n = 0;
        let mut a = 0;
        while a < 10 {
            let mut v = 0;
            while v < 10 {
                if a % 5 == v % 5 && a % 5 != 0 {
                    n += BEFORE[kind(a)][64] as usize / 2;
                }
                v += 1;
            }
            a += 1;
        }
        n
    };

    fn play(seed: u64, start: &str, moves: usize, mut each: impl FnMut(&Position, Move, &Position, &Deltas)) {
        let mut rng = seed;
        let mut next = move || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };
        let mut pos = Position::from_fen(start).unwrap();
        let mut d = Deltas::new();
        for _ in 0..moves {
            let legal = pos.legal_moves();
            if legal.len == 0 {
                break;
            }
            // Prefer special moves now and then so they are exercised.
            let special: Vec<Move> = legal
                .as_slice()
                .iter()
                .copied()
                .filter(|m| m.is_castle() || m.is_en_passant() || m.is_promo() || pos.piece_on(m.from()) % 6 == KING)
                .collect();
            let mv = if !special.is_empty() && next() % 3 == 0 {
                special[next() as usize % special.len()]
            } else {
                legal.get(next() as usize % legal.len)
            };
            record(&pos, mv, &mut d);
            #[cfg(avx512)]
            {
                let mut sets = Deltas::new();
                record_by_sets(&pos, mv, &mut sets);
                let sorted = |d: &Deltas| {
                    let mut l: Vec<u32> = d.as_slice().iter().map(|x| x.0).collect();
                    l.sort_unstable();
                    l
                };
                assert_eq!(sorted(&d), sorted(&sets), "{} in {}", mv.to_uci(), pos.fen());
            }
            let mut after = pos;
            after.make(mv);
            each(&pos, mv, &after, &d);
            pos = after;
        }
    }

    pub(crate) const STARTS: &[&str] = &[
        crate::position::START_FEN,
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
        "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
        "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
        "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
        "2q1rr1k/3bbnnp/p2p1pp1/2pPp3/PpP1P1P1/1P2BNNP/2BQ1PRK/7R b - - 0 1",
        "1k1r4/pp1b1R2/3q2pp/4p3/2B5/4Q3/PPP2B2/2K5 b - - 0 1",
        "r1bq1rk1/pppp1Npp/2n2n2/2b1p3/2B1P3/8/PPPP1PPP/RNBQK2R b KQ - 0 6",
        "8/P1k5/8/8/8/8/1p3K2/8 w - - 0 1",
        // Chess960 castling: king and rook change places, one of them stays,
        // both go to one side, or far across the board.
        "rnbqbkrn/pppppppp/8/8/8/8/PPPPPPPP/RNBQBKRN w GAga - 0 1",
        "rnbqn1kr/ppppbppp/4p3/8/8/4P3/PPPPBPPP/RNBQN1KR w HAha - 0 1",
        "qrk1nnrb/ppp1pppp/3b4/3p4/3P4/3B4/PPP1PPPP/QRK1NNRB w GBgb - 0 1",
        "rk2nqrb/pppp1ppp/1b2pn2/8/8/1B2PN2/PPPP1PPP/RK2NQRB w GAga - 0 1",
        "rkr3nb/pp1p1ppp/2n1p3/2p3q1/2P3Q1/2N1P3/PP1P1PPP/RKR3NB w CAca - 0 1",
        "r3qkr1/pb1n1ppp/1p1bpn2/2pp4/2PP4/1P1BPN2/PB1N1PPP/R3QKR1 b GAga - 0 1",
    ];

    /// The set kept up to date from the recorded changes equals the set
    /// listed from scratch after every move, and no change is recorded twice
    /// in the same direction for a threat that is (not) there.
    #[test]
    fn deltas_match_lists() {
        init();
        let (mut moves, mut total, mut most, mut cancelled) = (0usize, 0usize, 0usize, 0usize);
        for (g, start) in STARTS.iter().enumerate() {
            for round in 0..40 {
                let mut set = raw(&Position::from_fen(start).unwrap());
                play(0x1234_5678 + (g * 1000 + round) as u64, start, 150, |before, mv, after, d| {
                    let mut count: HashMap<u32, i32> = HashMap::new();
                    for x in d.as_slice() {
                        *count.entry(x.key()).or_default() += if x.add() { 1 } else { -1 };
                    }
                    for (k, c) in count {
                        match c {
                            0 => cancelled += 2,
                            1 => assert!(set.insert(k), "added twice {k:x} {} {}", before.fen(), mv.to_uci()),
                            -1 => assert!(set.remove(&k), "removed missing {k:x} {} {}", before.fen(), mv.to_uci()),
                            _ => panic!("count {c} for {k:x} after {} in {}", mv.to_uci(), before.fen()),
                        }
                    }
                    assert_eq!(set, raw(after), "after {} in {}", mv.to_uci(), before.fen());
                    moves += 1;
                    total += d.n;
                    most = most.max(d.n);
                });
            }
        }
        assert!(moves > 20_000, "{moves}");
        assert!(most <= MAX_DELTAS);
        eprintln!("{moves} moves, {:.2} changes per move, at most {most}, {:.2} per move cancel within the move", total as f64 / moves as f64, cancelled as f64 / moves as f64);
    }

    /// A move and the capture that takes its piece again, recorded together,
    /// lead from the set before both to the set after them.
    #[test]
    fn recaptures_match_lists() {
        init();
        let (mut seen, mut captures, mut kings, mut most, mut spared) = (0usize, 0usize, 0usize, 0usize, 0usize);
        for (g, start) in STARTS.iter().enumerate() {
            for round in 0..40 {
                play(0x7EC4 + (g * 1000 + round) as u64, start, 150, |before, first, middle, d| {
                    if !matches!(first.flag(), QUIET | DOUBLE_PUSH | CAPTURE) {
                        return;
                    }
                    for &mv in middle.legal_moves().as_slice() {
                        if mv.flag() != CAPTURE || mv.to() != first.to() {
                            continue;
                        }
                        let mut both = Deltas::new();
                        record_recapture(before, first, mv.from(), &mut both);
                        let mut set = raw(before);
                        for x in both.as_slice() {
                            let new = if x.add() { set.insert(x.key()) } else { set.remove(&x.key()) };
                            assert!(new, "{} {} in {}", first.to_uci(), mv.to_uci(), before.fen());
                        }
                        let mut after = *middle;
                        after.make(mv);
                        assert_eq!(set, raw(&after), "{} {} in {}", first.to_uci(), mv.to_uci(), before.fen());
                        let mut second = Deltas::new();
                        record(middle, mv, &mut second);
                        seen += 1;
                        captures += first.is_capture() as usize;
                        kings += (type_of(middle.piece_on(mv.from())) == KING) as usize;
                        most = most.max(both.n);
                        spared += d.n + second.n - both.n;
                    }
                });
            }
        }
        eprintln!("{seen} recaptures, {captures} of a capture, {kings} by a king, at most {most} changes, {:.2} spared each", spared as f64 / seen as f64);
        assert!(seen > 5_000 && captures > 1_000 && kings > 500 && most <= MAX_DELTAS, "{seen} {captures} {kings} {most}");
    }

    /// Worked out eight at a time, the rows of a move's changes are those that
    /// `row` names one by one, for both sides and in both mirrors.
    #[cfg(target_feature = "avx2")]
    #[test]
    fn rows_match_row() {
        init();
        const WIDTH: usize = 192;
        let mut seen = 0;
        for (g, start) in STARTS.iter().enumerate() {
            for round in 0..10 {
                play(77 + (g * 100 + round) as u64, start, 150, |before, mv, _, d| {
                    for view in 0..4 {
                        let (persp, flip) = (view & 1, (view & 1) * 56 ^ (view >> 1) * 7);
                        let mut lists = [[std::ptr::null::<i8>(); MAX_DELTAS + 8]; 2];
                        let [add, sub] = &mut lists;
                        // SAFETY: room as asked for; the addresses are only compared.
                        let n = unsafe { rows::<WIDTH>(d, persp, flip, std::ptr::null(), add.as_mut_ptr(), sub.as_mut_ptr()) };
                        let mut want = [Vec::new(), Vec::new()];
                        for &d in &d.list[..d.n] {
                            if let (r, true) = row(persp, flip, d) {
                                want[!d.add() as usize].push(r * WIDTH);
                            }
                        }
                        let got = [&add[..n.0], &sub[..n.1]].map(|l| l.iter().map(|p| p.addr()).collect::<Vec<_>>());
                        assert_eq!(got, want, "{} in {}", mv.to_uci(), before.fen());
                        // What is asked for past the last row to add is a row too.
                        let past = &add[n.0..n.0.max(4)];
                        assert!(past.iter().all(|p| p.addr() % WIDTH == 0 && p.addr() < ROWS * WIDTH), "{past:?}");
                        seen += n.0 + n.1;
                    }
                });
            }
        }
        assert!(seen > 100_000, "{seen}");
    }

    /// Features listed from scratch are in range, distinct, and the ones the
    /// raw threats give in that orientation.
    #[test]
    fn active_features_in_range() {
        init();
        for (g, start) in STARTS.iter().enumerate() {
            play(77 + g as u64, start, 200, |_, _, after, _| {
                for persp in [WHITE, BLACK] {
                    for mirror in [0, 7] {
                        let flip = persp * 56 ^ mirror;
                        let mut out = [0u32; MAX_ACTIVE];
                        let n = active(after, persp, flip, &mut out);
                        let set: HashSet<u32> = out[..n].iter().copied().collect();
                        assert_eq!(set.len(), n);
                        assert!(set.iter().all(|&i| (i as usize) < ROWS));
                        let from_raw: HashSet<u32> = raw(after)
                            .into_iter()
                            .filter_map(|k| match row(persp, flip, Delta(k)) {
                                (i, true) => Some(i as u32),
                                _ => None,
                            })
                            .collect();
                        assert_eq!(set, from_raw);
                    }
                }
            });
        }
    }
}
