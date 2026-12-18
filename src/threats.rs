//! Threat inputs, version 2 (`--features threats`; design in
//! `docs/threats-v2.md`).
//!
//! A threat is a pair of pieces where the second stands on a square the first
//! attacks: (attacker, its square, target, its square). Only a pruned set of
//! pairs are features: no king as attacker or target, pawns attack only
//! knights and rooks, bishops and rooks do not target queens. A slider sees
//! the first piece on each line only. Pawn-against-pawn relations belong to
//! a separate family (pawn pairs, not built here).
//!
//! The search records, at every move, only the raw changes of the threat set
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

use crate::attacks::*;
use crate::position::Position;
use crate::types::*;

/// Number of threat features per view.
pub const FEATURES: usize = PAIR_BASE[10][10] as usize;
const _: () = assert!(FEATURES == 59_808);

/// More changes than one move can make. A step that adds or removes one
/// piece changes at most 8 of its own threats, 20 on it (4 pawns, 8 knights,
/// 8 sliders) and 8 seen through its square: 36. A capture in place changes
/// at most 2 x 8 + 2 x 20 = 56. En passant is three steps (108), castling
/// four of which two are king steps (8 each), so 108 is the most.
pub const MAX_DELTAS: usize = 112;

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

#[cfg(any(not(target_arch = "aarch64"), test))]
#[inline(always)]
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

/// For each view and pair of piece codes (attacker << 4 | target, codes as
/// in `Position::board`): the pair's first feature (bits 0-23), the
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
                    t[persp][attacker << 4 | target] =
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

/// One change of the threat set, the same for both views: attacker's square
/// (bits 0-5), target's square (bits 8-13), attacker and target piece codes
/// (bits 16-23, attacker << 4 | target), and in bit 31 whether the threat
/// appeared (1) or disappeared (0).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Delta(pub u32);

impl Delta {
    #[inline(always)]
    fn new(attacker: usize, from: usize, target: usize, to: usize, add: bool) -> Delta {
        Delta((from | to << 8 | (attacker << 4 | target) << 16) as u32 | (add as u32) << 31)
    }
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
    let pair = unsafe { *PAIRS.get_unchecked(persp).get_unchecked(raw >> 16 & 0xFF) };
    debug_assert!(pair >> 30 & 1 != 0, "not a feature: {d:?}");
    let (f, s) = ((raw & 63) ^ flip, (raw >> 8 & 63) ^ flip);
    let keep = pair >> 31 == 0 || f < s;
    let k = (pair >> 24 & 7) as usize;
    let before = unsafe { *BEFORE.get_unchecked(k).get_unchecked(f) } as usize;
    let pattern = unsafe { *PATTERN.get_unchecked(k).get_unchecked(f) };
    debug_assert!(pattern >> s & 1 != 0);
    ((pair & 0xFF_FFFF) as usize + before + (pattern & ((1u64 << s) - 1)).count_ones() as usize, keep)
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

/// The active features of `pos` for the side `persp` with orientation
/// `flip`. Returns how many were written to `out`.
#[inline]
pub fn active(pos: &Position, persp: usize, flip: usize, out: &mut [u32; MAX_ACTIVE]) -> usize {
    let mut n = 0;
    for_each(&pos.pieces, &pos.colors, &pos.board, |a, from, t, to| {
        if let (i, true) = index(persp, flip, Delta::new(a, from, t, to, true)) {
            // At most 8 per piece and 32 pieces.
            unsafe { *out.get_unchecked_mut(n) = i as u32 };
            n += 1;
        }
    });
    n
}

/// The changes of the threat set made by one move.
#[derive(Clone, Copy)]
pub struct Deltas {
    pub n: usize,
    pub list: [Delta; MAX_DELTAS],
}

impl Deltas {
    pub const fn new() -> Deltas {
        Deltas { n: 0, list: [Delta(0); MAX_DELTAS] }
    }

    #[inline(always)]
    pub fn as_slice(&self) -> &[Delta] {
        unsafe { self.list.get_unchecked(..self.n) }
    }

    #[cfg(any(not(target_arch = "aarch64"), test))]
    #[inline(always)]
    fn push(&mut self, attacker: usize, from: usize, target: usize, to: usize, add: bool) {
        debug_assert!(self.n < MAX_DELTAS);
        unsafe { *self.list.get_unchecked_mut(self.n) = Delta::new(attacker, from, target, to, add) };
        self.n += 1;
    }
}

/// Change finding with NEON. The squares around a changed square are
/// gathered from the mailbox into one 64-byte vector with a byte table
/// lookup, eight bytes per direction (N, NE, E, SE, S, SW, W, NW): the seven
/// squares along it by distance, then one of the eight knight squares. The
/// nearest piece of each direction comes from 64-bit arithmetic on the
/// occupied bytes; the eight nearest pieces and the eight knight squares
/// make one 16-byte vector, and which of them the piece attacks or is
/// attacked by is a lookup by piece code ANDed with each lane's geometry.
/// No bitboards and no slider tables; two loops over set bits per step.
#[cfg(target_arch = "aarch64")]
mod lanes {
    use super::*;
    use core::arch::aarch64::*;

    const DIRS: [(i32, i32); 8] = [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)];
    const JUMPS: [(i32, i32); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];

    /// Lane geometry: along a line (rook), a diagonal (bishop), a knight's
    /// jump, the next square up a diagonal (where a white pawn on the
    /// changed square attacks, or a black pawn attacks it from), the next
    /// square down a diagonal.
    const LINE: u8 = 1;
    const DIAG: u8 = 2;
    const JUMP: u8 = 4;
    const UP: u8 = 8;
    const DOWN: u8 = 16;

    #[repr(C, align(64))]
    struct Table<const N: usize>([[u8; 64]; N]);

    /// Per square, the square in each lane (255 off the board), then (rows
    /// 64-127, first 8 bytes) the knight squares alone.
    static SQUARES: Table<128> = {
        let mut t = [[255u8; 64]; 128];
        let mut sq = 0;
        while sq < 64 {
            let (f, r) = ((sq & 7) as i32, (sq >> 3) as i32);
            let mut d = 0;
            while d < 8 {
                let mut k = 1;
                while k < 8 {
                    let (nf, nr) = (f + DIRS[d].0 * k, r + DIRS[d].1 * k);
                    if nf >= 0 && nf < 8 && nr >= 0 && nr < 8 {
                        t[sq][d * 8 + k as usize - 1] = (nr * 8 + nf) as u8;
                    }
                    k += 1;
                }
                let (nf, nr) = (f + JUMPS[d].0, r + JUMPS[d].1);
                if nf >= 0 && nf < 8 && nr >= 0 && nr < 8 {
                    t[sq][d * 8 + 7] = (nr * 8 + nf) as u8;
                }
                t[64 + sq][d] = t[sq][d * 8 + 7];
                d += 1;
            }
            sq += 1;
        }
        Table(t)
    };

    /// Row 0: each lane's geometry along its direction (the same for every
    /// square; knight bytes 0). Row 1: each lane's number. Row 2: the knight
    /// byte of each direction (bytes 0-7).
    static CONST: Table<3> = {
        let mut t = [[0u8; 64]; 3];
        let mut i = 0;
        while i < 64 {
            let (d, k) = (i / 8, i % 8);
            t[0][i] = if k == 7 {
                0
            } else if d % 2 == 0 {
                LINE
            } else {
                DIAG | if k == 0 && (d == 1 || d == 7) { UP } else if k == 0 { DOWN } else { 0 }
            };
            t[1][i] = i as u8;
            i += 1;
        }
        let mut d = 0;
        while d < 8 {
            t[2][d] = (d * 8 + 7) as u8;
            d += 1;
        }
        Table(t)
    };

    /// The geometry over which a piece of type `pt` and colour `c` attacks.
    const fn reach(pt: usize, c: usize) -> u8 {
        match pt {
            PAWN => if c == WHITE { UP } else { DOWN },
            KNIGHT => JUMP,
            BISHOP => DIAG,
            ROOK => LINE,
            QUEEN => LINE | DIAG,
            _ => 0,
        }
    }

    /// Lanes hold piece codes XOR 12, so that an empty or off-board square
    /// is zero. Per piece code (rows 0-11) and lane value: the geometry over
    /// which the piece's threat on the lane's piece is a feature (its own),
    /// and (rows 16-27) over which the lane's piece's threat on it is. Row
    /// 32: what slides along a line (1) or diagonal (2), with 4 for a queen;
    /// row 33: what a bishop or rook may target (1), a queen (2).
    static LUTS: [[u8; 16]; 34] = {
        let mut t = [[0u8; 16]; 34];
        let mut code = 0;
        while code < 12 {
            let (pt, c) = (code % 6, code / 6);
            let mut e = 4;
            while e < 16 {
                let other = e ^ 12;
                let (ot, oc) = (other % 6, other / 6);
                if pt != KING && ot != KING {
                    if TARGETS[pt] >> ot & 1 != 0 {
                        t[code][e] = reach(pt, c);
                    }
                    // A white pawn attacks up, so it stands down from its target.
                    if TARGETS[ot] >> pt & 1 != 0 {
                        t[16 + code][e] = if ot == PAWN { reach(PAWN, oc ^ 1) } else { reach(ot, oc) };
                    }
                }
                e += 1;
            }
            code += 1;
        }
        let mut e = 4;
        while e < 16 {
            let pt = (e ^ 12) % 6;
            t[32][e] = match pt {
                BISHOP => 2,
                ROOK => 1,
                QUEEN => 7,
                _ => 0,
            };
            t[33][e] = match pt {
                QUEEN => 2,
                KING => 0,
                _ => 1,
            };
            e += 1;
        }
        t
    };

    /// The mailbox (codes XOR 12) while a move is taken apart, and the list.
    pub(super) struct Finder<'a> {
        m: uint8x16x4_t,
        list: &'a mut [Delta; MAX_DELTAS],
        n: usize,
    }

    /// The 16 neighbours of a square that matter: the nearest piece of each
    /// direction (lanes 0-7), the knight squares (8-15): their values, their
    /// squares and their geometry (zero where nothing stands).
    struct Around {
        v: uint8x16_t,
        sq: uint8x16_t,
        geo: uint8x16_t,
    }

    impl<'a> Finder<'a> {
        #[inline(always)]
        pub(super) fn new(board: &[u8; 64], list: &'a mut [Delta; MAX_DELTAS]) -> Finder<'a> {
            unsafe {
                let m = vld1q_u8_x4(board.as_ptr());
                let x = vdupq_n_u8(12);
                Finder { m: uint8x16x4_t(veorq_u8(m.0, x), veorq_u8(m.1, x), veorq_u8(m.2, x), veorq_u8(m.3, x)), list, n: 0 }
            }
        }

        #[inline(always)]
        pub(super) fn len(&self) -> usize {
            self.n
        }

        #[inline(always)]
        fn write(&mut self, d: u32) {
            debug_assert!(self.n < MAX_DELTAS);
            unsafe { *self.list.get_unchecked_mut(self.n) = Delta(d) };
            self.n += 1;
        }

        /// Set the lane value of `sq` (0: empty, else code XOR 12).
        #[inline(always)]
        fn set(&mut self, sq: usize, value: u8) {
            unsafe {
                let num = CONST.0[1].as_ptr();
                let (s, v) = (vdupq_n_u8(sq as u8), vdupq_n_u8(value));
                let lane = |k: usize, m: uint8x16_t| vbslq_u8(vceqq_u8(vld1q_u8(num.add(16 * k)), s), v, m);
                self.m = uint8x16x4_t(lane(0, self.m.0), lane(1, self.m.1), lane(2, self.m.2), lane(3, self.m.3));
            }
        }

        #[inline(always)]
        fn around(&self, sq: usize) -> Around {
            unsafe {
                let idx = SQUARES.0.get_unchecked(sq).as_ptr();
                let geo = CONST.0[0].as_ptr();
                let ray = vreinterpretq_u8_u64(vdupq_n_u64(0x00FF_FFFF_FFFF_FFFF));
                // Per 16 lanes: values, and value, square and geometry of the
                // nearest piece of each direction (zero elsewhere).
                let one = |k: usize| {
                    let i = vld1q_u8(idx.add(16 * k));
                    let g = vqtbl4q_u8(self.m, i);
                    let x = vreinterpretq_u64_u8(vandq_u8(vtstq_u8(g, g), ray));
                    let low = vandq_u64(x, vreinterpretq_u64_s64(vnegq_s64(vreinterpretq_s64_u64(x))));
                    let first = vreinterpretq_u8_u64(vsubq_u64(vshlq_n_u64::<8>(low), low));
                    (g, vandq_u8(g, first), vandq_u8(i, first), vandq_u8(vld1q_u8(geo.add(16 * k)), first))
                };
                let (a, b, c, d) = (one(0), one(1), one(2), one(3));
                let v = vpmaxq_u8(vpmaxq_u8(a.1, b.1), vpmaxq_u8(c.1, d.1));
                let s = vpmaxq_u8(vpmaxq_u8(a.2, b.2), vpmaxq_u8(c.2, d.2));
                let e = vpmaxq_u8(vpmaxq_u8(a.3, b.3), vpmaxq_u8(c.3, d.3));
                let vs = vpmaxq_u8(v, s);
                let knights = vqtbl4_u8(uint8x16x4_t(a.0, b.0, c.0, d.0), vld1_u8(CONST.0[2].as_ptr()));
                let jumps = vld1_u8(SQUARES.0.get_unchecked(64 + sq).as_ptr());
                Around {
                    v: vcombine_u8(vget_low_u8(vs), knights),
                    sq: vcombine_u8(vget_high_u8(vs), jumps),
                    geo: vcombine_u8(vget_low_u8(vpmaxq_u8(e, e)), vdup_n_u8(JUMP)),
                }
            }
        }

        /// The lanes whose piece `code` attacks (own) and that attack it, one
        /// nibble per lane.
        #[inline(always)]
        fn pairs(&self, a: &Around, code: usize) -> (u64, u64) {
            unsafe {
                let (own, by) = (vld1q_u8(LUTS.get_unchecked(code).as_ptr()), vld1q_u8(LUTS.get_unchecked(16 + code).as_ptr()));
                let own = vtstq_u8(vqtbl1q_u8(own, a.v), a.geo);
                let by = vtstq_u8(vqtbl1q_u8(by, a.v), a.geo);
                let nibbles = |x: uint8x16_t| vget_lane_u64::<0>(vreinterpret_u64_u8(vshrn_n_u16::<4>(vreinterpretq_u16_u8(x))));
                (nibbles(own) & 0x8888_8888_8888_8888, nibbles(by) & 0x8888_8888_8888_8888)
            }
        }

        /// Write the changes of `code` on `sq` attacking the lanes of `own`
        /// and attacked by those of `by`.
        #[inline(always)]
        fn emit(&mut self, v: &[u8; 32], code: usize, sq: usize, mut own: u64, mut by: u64, sign: u32) {
            let (own_base, by_base) = ((sq | code << 20) as u32 | sign, (sq << 8 | code << 16) as u32 | sign);
            while own != 0 {
                let i = own.trailing_zeros() as usize >> 2;
                own &= own - 1;
                let (c, s) = unsafe { ((*v.get_unchecked(i) ^ 12) as u32, *v.get_unchecked(16 + i) as u32) };
                self.write(own_base | s << 8 | c << 16);
            }
            while by != 0 {
                let i = by.trailing_zeros() as usize >> 2;
                by &= by - 1;
                let (c, s) = unsafe { ((*v.get_unchecked(i) ^ 12) as u32, *v.get_unchecked(16 + i) as u32) };
                self.write(by_base | s | c << 20);
            }
        }

        #[inline(always)]
        fn store(a: &Around) -> [u8; 32] {
            let mut v = std::mem::MaybeUninit::<[u8; 32]>::uninit();
            unsafe {
                vst1q_u8(v.as_mut_ptr().cast(), a.v);
                vst1q_u8(v.as_mut_ptr().cast::<u8>().add(16), a.sq);
                v.assume_init()
            }
        }

        /// Put `code` on the empty square `sq` (`add`), or take it off.
        #[inline(always)]
        pub(super) fn step(&mut self, code: usize, sq: usize, add: bool) {
            let a = self.around(sq);
            let (own, by) = self.pairs(&a, code);
            // The nearest pieces of opposite directions see each other
            // through `sq` exactly when it is empty.
            let mut through = unsafe {
                let n = vget_low_u8(a.v);
                let slide = vqtbl1_u8(vld1q_u8(LUTS[32].as_ptr()), n);
                let target = vqtbl1_u8(vld1q_u8(LUTS[33].as_ptr()), vext_u8::<4>(n, n));
                let along = vtst_u8(slide, vreinterpret_u8_u64(vdup_n_u64(0x0201_0201_0201_0201)));
                let may = vtst_u8(target, vorr_u8(vdup_n_u8(1), vand_u8(vshr_n_u8::<1>(slide), vdup_n_u8(2))));
                vget_lane_u64::<0>(vreinterpret_u64_u8(vand_u8(along, may))) & 0x8080_8080_8080_8080
            };
            let v = Self::store(&a);
            self.emit(&v, code, sq, own, by, (add as u32) << 31);
            let sign = (!add as u32) << 31;
            while through != 0 {
                let d = through.trailing_zeros() as usize >> 3;
                through &= through - 1;
                let o = d ^ 4;
                let (c, t) = ((v[d] ^ 12) as u32, (v[o] ^ 12) as u32);
                self.write(v[16 + d] as u32 | (v[16 + o] as u32) << 8 | (c << 4 | t) << 16 | sign);
            }
            self.set(sq, if add { code as u8 ^ 12 } else { 0 });
        }

        /// Replace `old` on `sq` by `new` (a capture): no line through `sq`
        /// opens or closes.
        #[inline(always)]
        pub(super) fn replace(&mut self, old: usize, new: usize, sq: usize) {
            let a = self.around(sq);
            let (old_own, old_by) = self.pairs(&a, old);
            let (new_own, new_by) = self.pairs(&a, new);
            let v = Self::store(&a);
            self.emit(&v, old, sq, old_own, old_by, 0);
            self.emit(&v, new, sq, new_own, new_by, 1 << 31);
        }
    }
}

/// The board as it changes step by step while a move is taken apart.
#[cfg(any(not(target_arch = "aarch64"), test))]
struct Board<'a> {
    pieces: [u64; 6],
    colors: [u64; 2],
    board: &'a [u8; 64],
}

#[cfg(any(not(target_arch = "aarch64"), test))]
impl Board<'_> {
    #[inline(always)]
    fn occ(&self) -> u64 {
        self.colors[0] | self.colors[1]
    }

    #[inline(always)]
    fn set(&mut self, piece: usize, sq: usize) {
        self.pieces[piece % 6] |= bit(sq);
        self.colors[piece / 6] |= bit(sq);
    }

    #[inline(always)]
    fn clear(&mut self, piece: usize, sq: usize) {
        self.pieces[piece % 6] &= !bit(sq);
        self.colors[piece / 6] &= !bit(sq);
    }

    /// Squares of the board's pieces that may be targets of `pt`.
    #[inline(always)]
    fn targets(&self, pt: usize) -> u64 {
        let p = &self.pieces;
        match pt {
            PAWN => p[KNIGHT] | p[ROOK],
            KNIGHT | QUEEN => p[PAWN] | p[KNIGHT] | p[BISHOP] | p[ROOK] | p[QUEEN],
            _ => p[PAWN] | p[KNIGHT] | p[BISHOP] | p[ROOK],
        }
    }

    /// Squares of the pieces whose threat on a piece of type `pt` at `sq`
    /// is a feature, given the slider reach `r` (rook) and `b` (bishop)
    /// from `sq`.
    #[inline(always)]
    fn attackers(&self, pt: usize, sq: usize, r: u64, b: u64) -> u64 {
        let p = &self.pieces;
        let mut set = knight_attacks(sq) & p[KNIGHT] | (r | b) & p[QUEEN];
        if pt != QUEEN {
            set |= b & p[BISHOP] | r & p[ROOK];
        }
        if pt == KNIGHT || pt == ROOK {
            set |= pawn_attacks(BLACK, sq) & p[PAWN] & self.colors[WHITE] | pawn_attacks(WHITE, sq) & p[PAWN] & self.colors[BLACK];
        }
        set
    }

    /// The threats of `piece` standing on `sq`, given the reach from `sq`.
    #[inline(always)]
    fn own(&self, out: &mut Deltas, piece: usize, sq: usize, r: u64, b: u64, add: bool) {
        let pt = piece % 6;
        let reach = match pt {
            PAWN => pawn_attacks(piece / 6, sq),
            KNIGHT => knight_attacks(sq),
            BISHOP => b,
            ROOK => r,
            QUEEN => r | b,
            _ => 0,
        };
        let mut att = reach & self.targets(pt);
        while att != 0 {
            let to = pop_lsb(&mut att);
            out.push(piece, sq, self.board[to] as usize, to, add);
        }
    }

    /// Put `piece` on the empty square `sq` (`add`), or take it off.
    #[inline(always)]
    fn step(&mut self, out: &mut Deltas, piece: usize, sq: usize, add: bool) {
        if add {
            self.set(piece, sq);
        }
        let occ = self.occ();
        let (r, b) = (rook_attacks(sq, occ), bishop_attacks(sq, occ));
        let pt = piece % 6;
        if pt != KING {
            self.own(out, piece, sq, r, b, add);
            let mut att = self.attackers(pt, sq, r, b);
            while att != 0 {
                let from = pop_lsb(&mut att);
                out.push(self.board[from] as usize, from, piece, sq, add);
            }
        }
        // Lines through `sq`: a slider that sees `sq` sees the first piece
        // beyond it exactly when `sq` is empty.
        let p = &self.pieces;
        let mut sliders = b & (p[BISHOP] | p[QUEEN]) | r & (p[ROOK] | p[QUEEN]);
        while sliders != 0 {
            let s = pop_lsb(&mut sliders);
            let beyond = (r | b) & line(s, sq) & occ & !bit(s);
            if beyond != 0 {
                let to = lsb(beyond);
                let (attacker, target) = (self.board[s] as usize, self.board[to] as usize);
                if eligible(attacker % 6, target % 6) {
                    out.push(attacker, s, target, to, !add);
                }
            }
        }
        if !add {
            self.clear(piece, sq);
        }
    }

    /// Replace `old` on `sq` by `new` (a capture): no line through `sq`
    /// opens or closes.
    #[inline(always)]
    fn replace(&mut self, out: &mut Deltas, old: usize, new: usize, sq: usize) {
        let occ = self.occ();
        let (r, b) = (rook_attacks(sq, occ), bishop_attacks(sq, occ));
        self.own(out, old, sq, r, b, false);
        let mut att = self.attackers(old % 6, sq, r, b);
        while att != 0 {
            let from = pop_lsb(&mut att);
            out.push(self.board[from] as usize, from, old, sq, false);
        }
        self.clear(old, sq);
        self.set(new, sq);
        if new % 6 != KING {
            self.own(out, new, sq, r, b, true);
            let mut att = self.attackers(new % 6, sq, r, b);
            while att != 0 {
                let from = pop_lsb(&mut att);
                out.push(self.board[from] as usize, from, new, sq, true);
            }
        }
    }
}

/// The changes of the threat set made by `mv` in `prev`, written to `out`.
#[inline]
pub fn record(prev: &Position, mv: Move, out: &mut Deltas) {
    #[cfg(target_arch = "aarch64")]
    record_lanes(prev, mv, out);
    #[cfg(not(target_arch = "aarch64"))]
    record_bitboards(prev, mv, out);
}

/// `record` by lanes (NEON).
#[cfg(target_arch = "aarch64")]
#[inline(always)]
fn record_lanes(prev: &Position, mv: Move, out: &mut Deltas) {
    let mut f = lanes::Finder::new(&prev.board, &mut out.list);
    let (from, to) = (mv.from(), mv.to());
    let piece = prev.board[from] as usize;
    let us = piece / 6;
    let placed = if mv.is_promo() { us * 6 + mv.promo_type() } else { piece };
    if mv.is_castle() {
        let (rook_from, rook_to) = if mv.flag() == KING_CASTLE { (to + 1, to - 1) } else { (to - 2, to + 1) };
        let rook = us * 6 + ROOK;
        f.step(piece, from, false);
        f.step(rook, rook_from, false);
        f.step(piece, to, true);
        f.step(rook, rook_to, true);
    } else {
        f.step(piece, from, false);
        if mv.is_en_passant() {
            f.step((us ^ 1) * 6 + PAWN, to ^ 8, false);
            f.step(placed, to, true);
        } else if mv.is_capture() {
            f.replace(prev.board[to] as usize, placed, to);
        } else {
            f.step(placed, to, true);
        }
    }
    out.n = f.len();
}

/// `record` by bitboards and slider lookups.
#[cfg(any(not(target_arch = "aarch64"), test))]
#[inline(always)]
fn record_bitboards(prev: &Position, mv: Move, out: &mut Deltas) {
    out.n = 0;
    let mut mail: [u8; 64];
    let mut b = Board { pieces: prev.pieces, colors: prev.colors, board: &prev.board };
    let (from, to) = (mv.from(), mv.to());
    let piece = prev.board[from] as usize;
    let us = piece / 6;
    let placed = if mv.is_promo() { us * 6 + mv.promo_type() } else { piece };
    if mv.is_castle() {
        let (rook_from, rook_to) = if mv.flag() == KING_CASTLE { (to + 1, to - 1) } else { (to - 2, to + 1) };
        let rook = us * 6 + ROOK;
        b.step(out, piece, from, false);
        b.step(out, rook, rook_from, false);
        mail = prev.board;
        mail[to] = piece as u8;
        b.board = &mail;
        b.step(out, piece, to, true);
        b.step(out, rook, rook_to, true);
        return;
    }
    b.step(out, piece, from, false);
    if mv.is_en_passant() {
        b.step(out, (us ^ 1) * 6 + PAWN, to ^ 8, false);
        b.step(out, placed, to, true);
    } else if mv.is_capture() {
        b.replace(out, prev.board[to] as usize, placed, to);
    } else {
        b.step(out, placed, to, true);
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

    /// The lane finder writes the same changes as the bitboard one.
    #[cfg(target_arch = "aarch64")]
    #[test]
    fn lanes_equal_bitboards() {
        init();
        for (g, start) in STARTS.iter().enumerate() {
            play(99 + g as u64, start, 300, |before, mv, _, d| {
                let mut b = Deltas::new();
                record_bitboards(before, mv, &mut b);
                let sorted = |d: &Deltas| {
                    let mut v: Vec<u32> = d.as_slice().iter().map(|x| x.0).collect();
                    v.sort();
                    v
                };
                assert_eq!(sorted(d), sorted(&b), "{} {}", before.fen(), mv.to_uci());
            });
        }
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
                        assert!(set.iter().all(|&i| (i as usize) < FEATURES));
                        let from_raw: HashSet<u32> = raw(after)
                            .into_iter()
                            .filter_map(|k| match index(persp, flip, Delta(k)) {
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

