//! Two more sets of inputs behind the pawn pairs, for a network that has their
//! rows (header word 13, bit 14; `docs/netformat.md`, "The squares about the
//! kings, and material").
//!
//! **The squares about the kings.** The threat inputs name attacks of a man on
//! a man. An attack on an EMPTY square stands in none of them, and to find it in
//! sums takes the attacker, the square and every man between. So for each king
//! and each of the 24 squares about it, five by five, that the other side
//! attacks there is one row: by one man or by more, a queen among them or not
//! (4), how many of the king's side but the king guard it (0, 1, more), and what
//! stands there (nothing, the king's side's, the other's). Attacks go as far as
//! the first man. 2 kings x 24 squares x 36 = 1,728 rows, 48 active at most.
//! The squares are numbered from the king, away from its own first rank and
//! towards the h-file of the view.
//!
//! **Material.** One row for the pieces of both sides and one for their pawns.
//! A side's pieces: knights 0 to 2 (more count as 2), a bishop on light squares
//! or none, one on dark or none, rooks 0 to 2, a queen or none: 72 kinds. 72 x 72
//! rows, then 9 x 9 for the numbers of pawns. Light and dark are the view's.
//!
//! How it is kept: what the first set says of a position is seven sets of squares
//! about each king, the same for both views (`Facts`). They are worked out when a
//! view is brought up to date and stay with the ply, so a move changes the rows
//! where two of them differ. All lines on the board are followed at once, in four
//! numbers of 64 bits, without a loop over the men.

use crate::answers::Heavy;
use crate::attacks::king_attacks;
use crate::nnue::THREAT_HIDDEN;
use crate::types::*;
use four::Four;
use std::hint::select_unpredictable;

const KINDS: usize = 72;
const MATERIAL: usize = KINDS * KINDS + 81;
const SQUARES: usize = 24;
const CODES: usize = 36;
pub const FEATURES: usize = MATERIAL + 2 * SQUARES * CODES;

/// Rows of one view at most, and as many a move adds or takes away at most.
pub const MAX_ACTIVE: usize = 2 * SQUARES + 2;

/// Whether some board of a network has the row: the rule of the lean form.
const fn is_asked(heavy: Heavy, row: usize) -> bool {
    // A kind's last digit is the queen, the one before it the rooks.
    const fn there(heavy: Heavy, kind: usize) -> bool {
        (heavy.queens || kind % 2 == 0) && (heavy.rooks || kind % 6 < 2)
    }
    row >= KINDS * KINDS || there(heavy, row / KINDS) && there(heavy, row % KINDS)
}

/// Whether the lean form has the row of each feature, in their order.
pub fn asked(heavy: Heavy) -> Vec<bool> {
    (0..FEATURES).map(|row| is_asked(heavy, row)).collect()
}

/// How many it has.
pub const fn count_asked(heavy: Heavy) -> usize {
    let (mut rows, mut row) = (0, 0);
    while row < FEATURES {
        rows += is_asked(heavy, row) as usize;
        row += 1;
    }
    rows
}

/// Where the men stand: all that is read of a position.
#[derive(Clone, Copy)]
pub struct Men<'a> {
    pub pieces: &'a [u64; 6],
    pub colors: &'a [u64; 2],
}

/// Four sets of squares at once.
#[cfg(target_feature = "avx2")]
mod four {
    use core::arch::x86_64::*;

    #[derive(Clone, Copy)]
    pub struct Four(__m256i);

    // SAFETY, for all: the build has AVX2.
    impl Four {
        #[inline(always)]
        pub fn of(x: [u64; 4]) -> Four {
            Four(unsafe { _mm256_set_epi64x(x[3] as i64, x[2] as i64, x[1] as i64, x[0] as i64) })
        }
        #[inline(always)]
        pub fn all(x: u64) -> Four {
            Four(unsafe { _mm256_set1_epi64x(x as i64) })
        }
        /// `a` twice, then `b` twice.
        #[inline(always)]
        pub fn pairs(a: u64, b: u64) -> Four {
            Four(unsafe { _mm256_blend_epi32::<0xF0>(Four::all(a).0, Four::all(b).0) })
        }
        #[inline(always)]
        pub fn and(self, x: Four) -> Four {
            Four(unsafe { _mm256_and_si256(self.0, x.0) })
        }
        #[inline(always)]
        pub fn or(self, x: Four) -> Four {
            Four(unsafe { _mm256_or_si256(self.0, x.0) })
        }
        #[inline(always)]
        pub fn xor(self, x: Four) -> Four {
            Four(unsafe { _mm256_xor_si256(self.0, x.0) })
        }
        /// Each set up the board by its own number of squares.
        #[inline(always)]
        pub fn up(self, by: [u64; 4]) -> Four {
            Four(unsafe { _mm256_sllv_epi64(self.0, Four::of(by).0) })
        }
        #[inline(always)]
        pub fn down(self, by: [u64; 4]) -> Four {
            Four(unsafe { _mm256_srlv_epi64(self.0, Four::of(by).0) })
        }
        /// All of them round the board by `by` squares, 0 to 63.
        #[inline(always)]
        pub fn round(self, by: usize) -> Four {
            unsafe {
                let up = _mm256_sll_epi64(self.0, _mm_cvtsi32_si128(by as i32));
                Four(_mm256_or_si256(up, _mm256_srl_epi64(self.0, _mm_cvtsi32_si128(64 - by as i32))))
            }
        }
        /// For White and Black each: the squares in one of its four sets
        /// `once` or more, those in two of them or in one of `twice`, those in
        /// one of `queens`, and its `men`.
        #[inline(always)]
        pub fn sides(once: [Four; 2], twice: [Four; 2], queens: Option<[Four; 2]>, men: &[u64; 2]) -> [Four; 2] {
            unsafe {
                let low = |x: [Four; 2]| _mm256_unpacklo_epi64(x[0].0, x[1].0);
                let high = |x: [Four; 2]| _mm256_unpackhi_epi64(x[0].0, x[1].0);
                let or = |x: __m256i| _mm_or_si128(_mm256_castsi256_si128(x), _mm256_extracti128_si256::<1>(x));
                let (a, b) = (low(once), high(once));
                let twice = or(_mm256_or_si256(_mm256_or_si256(low(twice), high(twice)), _mm256_and_si256(a, b)));
                let once = _mm256_or_si256(a, b);
                let (a, b) = (_mm256_castsi256_si128(once), _mm256_extracti128_si256::<1>(once));
                let (once, twice) = (_mm_or_si128(a, b), _mm_or_si128(twice, _mm_and_si128(a, b)));
                let queens = queens.map_or(_mm_setzero_si128(), |q| or(_mm256_or_si256(low(q), high(q))));
                let men = _mm_loadu_si128(men.as_ptr().cast());
                let join = |a, b| Four(_mm256_inserti128_si256::<1>(_mm256_castsi128_si256(a), b));
                [
                    join(_mm_unpacklo_epi64(once, twice), _mm_unpacklo_epi64(queens, men)),
                    join(_mm_unpackhi_epi64(once, twice), _mm_unpackhi_epi64(queens, men)),
                ]
            }
        }
        /// The first set four times.
        #[inline(always)]
        pub fn first(self) -> Four {
            Four(unsafe { _mm256_broadcastq_epi64(_mm256_castsi256_si128(self.0)) })
        }
        /// Squares in any of the four.
        #[inline(always)]
        pub fn any(self) -> u64 {
            unsafe {
                let x = _mm_or_si128(_mm256_castsi256_si128(self.0), _mm256_extracti128_si256::<1>(self.0));
                _mm_cvtsi128_si64(_mm_or_si128(x, _mm_unpackhi_epi64(x, x))) as u64
            }
        }
        /// Bit `i`: whether the square is in set `i`.
        #[inline(always)]
        pub fn at(self, sq: usize) -> usize {
            unsafe { _mm256_movemask_pd(_mm256_castsi256_pd(_mm256_sll_epi64(self.0, _mm_cvtsi32_si128(63 - sq as i32)))) as usize }
        }
    }
}

#[cfg(not(target_feature = "avx2"))]
mod four {
    #[derive(Clone, Copy)]
    pub struct Four([u64; 4]);

    impl Four {
        #[inline(always)]
        pub fn of(x: [u64; 4]) -> Four {
            Four(x)
        }
        #[inline(always)]
        pub fn all(x: u64) -> Four {
            Four([x; 4])
        }
        /// `a` twice, then `b` twice.
        #[inline(always)]
        pub fn pairs(a: u64, b: u64) -> Four {
            Four([a, a, b, b])
        }
        #[inline(always)]
        fn with(self, x: [u64; 4], f: impl Fn(u64, u64) -> u64) -> Four {
            Four([f(self.0[0], x[0]), f(self.0[1], x[1]), f(self.0[2], x[2]), f(self.0[3], x[3])])
        }
        #[inline(always)]
        pub fn and(self, x: Four) -> Four {
            self.with(x.0, |a, b| a & b)
        }
        #[inline(always)]
        pub fn or(self, x: Four) -> Four {
            self.with(x.0, |a, b| a | b)
        }
        #[inline(always)]
        pub fn xor(self, x: Four) -> Four {
            self.with(x.0, |a, b| a ^ b)
        }
        /// Each set up the board by its own number of squares.
        #[inline(always)]
        pub fn up(self, by: [u64; 4]) -> Four {
            self.with(by, |a, b| a << b)
        }
        #[inline(always)]
        pub fn down(self, by: [u64; 4]) -> Four {
            self.with(by, |a, b| a >> b)
        }
        /// All of them round the board by `by` squares, 0 to 63.
        #[inline(always)]
        pub fn round(self, by: usize) -> Four {
            self.with([0; 4], |a, _| a.rotate_left(by as u32))
        }
        /// For White and Black each: the squares in one of its four sets
        /// `once` or more, those in two of them or in one of `twice`, those in
        /// one of `queens`, and its `men`.
        #[inline(always)]
        pub fn sides(once: [Four; 2], twice: [Four; 2], queens: Option<[Four; 2]>, men: &[u64; 2]) -> [Four; 2] {
            [0, 1].map(|c| {
                let [a, b, d, e] = once[c].0;
                Four([a | b | d | e, twice[c].any() | a & b | d & e | (a | b) & (d | e), queens.map_or(0, |q| q[c].any()), men[c]])
            })
        }
        /// The first set four times.
        #[inline(always)]
        pub fn first(self) -> Four {
            Four::all(self.0[0])
        }
        /// Squares in any of the four.
        #[inline(always)]
        pub fn any(self) -> u64 {
            self.0[0] | self.0[1] | self.0[2] | self.0[3]
        }
        /// Bit `i`: whether the square is in set `i`.
        #[inline(always)]
        pub fn at(self, sq: usize) -> usize {
            let on = |i: usize| (self.0[i] >> sq & 1) as usize;
            on(0) | on(1) << 1 | on(2) << 2 | on(3) << 3
        }
    }
}

/// For White and Black each: the squares that its men attack, the king left out;
/// those that two or more attack; those that a queen attacks; and its men.
///
/// Every line and leap for itself: a square is hit from each side by one man at
/// most, the first that stands there. So the men of a side that hit a square are
/// as many as the sets it is in.
#[inline(always)]
fn attacks(men: Men) -> [Four; 2] {
    const NOT_A: u64 = !FILE_A;
    const NOT_H: u64 = !FILE_H;
    const NOT_AB: u64 = NOT_A & !(FILE_A << 1);
    const NOT_GH: u64 = NOT_H & !(FILE_H >> 1);
    // Straight up, towards the h-file, and both ways up between them; or the
    // four the other way. The squares that a step can end on.
    const BY: [u64; 4] = [8, 1, 9, 7];
    const TWICE: [u64; 4] = [16, 2, 18, 14];
    const FOUR: [u64; 4] = [32, 4, 36, 28];
    let (ends_up, ends_down) = (Four::of([!0, NOT_A, NOT_A, NOT_H]), Four::of([!0, NOT_H, NOT_H, NOT_A]));
    let empty = Four::all(!(men.colors[0] | men.colors[1]));
    // Squares that one, two and four steps in a row lead over.
    let up1 = empty.and(ends_up);
    let up2 = up1.and(up1.up(BY));
    let up4 = up2.and(up2.up(TWICE));
    let down1 = empty.and(ends_down);
    let down2 = down1.and(down1.down(BY));
    let down4 = down2.and(down2.down(TWICE));
    // The squares before the last step from `x` over empty ones.
    let far_up = |x: Four| {
        let x = x.or(up1.and(x.up(BY)));
        let x = x.or(up2.and(x.up(TWICE)));
        x.or(up4.and(x.up(FOUR)))
    };
    let far_down = |x: Four| {
        let x = x.or(down1.and(x.down(BY)));
        let x = x.or(down2.and(x.down(TWICE)));
        x.or(down4.and(x.down(FOUR)))
    };
    let step_up = |x: Four| x.up(BY).and(ends_up);
    let step_down = |x: Four| x.down(BY).and(ends_down);
    const LEAP: [u64; 4] = [17, 15, 10, 6];
    let (leaps_up, leaps_down) = (Four::of([NOT_A, NOT_H, NOT_AB, NOT_GH]), Four::of([NOT_H, NOT_A, NOT_GH, NOT_AB]));

    let own = [WHITE, BLACK].map(|c| Four::all(men.colors[c]));
    let lines = Four::pairs(men.pieces[ROOK], men.pieces[BISHOP]);
    // Pawns take one step, along two of the lines and their way.
    let pawns = Four::pairs(0, men.pieces[PAWN]);
    let knights = Four::all(men.pieces[KNIGHT]);
    let mut up = own.map(|own| far_up(lines.and(own)));
    let mut down = own.map(|own| far_down(lines.and(own)));
    up[WHITE] = up[WHITE].or(pawns.and(own[WHITE]));
    down[BLACK] = down[BLACK].or(pawns.and(own[BLACK]));
    (up, down) = (up.map(step_up), down.map(step_down));
    let queens = (men.pieces[QUEEN] != 0).then(|| {
        let queens = Four::all(men.pieces[QUEEN]);
        [WHITE, BLACK].map(|c| {
            let queens = queens.and(own[c]);
            let (u, d) = (step_up(far_up(queens)), step_down(far_down(queens)));
            // On no line both a queen and another are the first.
            (up[c], down[c]) = (up[c].or(u), down[c].or(d));
            u.or(d)
        })
    });
    let counted = [WHITE, BLACK].map(|c| {
        let knights = knights.and(own[c]);
        let (leap_up, leap_down) = (knights.up(LEAP).and(leaps_up), knights.down(LEAP).and(leaps_down));
        let (once, more) = (up[c].or(down[c]), up[c].and(down[c]));
        let (once, more) = (once.or(leap_up), more.or(once.and(leap_up)));
        (once.or(leap_down), more.or(once.and(leap_down)))
    });
    Four::sides(counted.map(|c| c.0), counted.map(|c| c.1), queens, &men.colors)
}

/// The squares at most two files and two ranks from each.
static NEAR: [u64; 64] = {
    let mut out = [0; 64];
    let mut sq = 0;
    while sq < 64 {
        let mut to = 0;
        while to < 64 {
            let (df, dr) = ((sq % 8) as i32 - (to % 8) as i32, (sq / 8) as i32 - (to / 8) as i32);
            if sq != to && df * df <= 4 && dr * dr <= 4 {
                out[sq] |= 1 << to;
            }
            to += 1;
        }
        sq += 1;
    }
    out
};

/// The board is turned so that the king stands here: two files and two ranks
/// from the corner.
const CENTRE: usize = 18;

/// Where the rows of each square about a king begin, in bytes: whose view, whether
/// it is mirrored, whether it is Black's king, and the square.
static PLACES: [[[[u32; 64]; 2]; 2]; 2] = {
    let mut t = [[[[0; 64]; 2]; 2]; 2];
    let mut i = 0;
    while i < 8 * 25 {
        let (persp, mirror, black, rank, file) = (i / 100, i / 50 % 2, i / 25 % 2, i / 5 % 5, i % 5);
        let ahead = if black == 1 { 4 - rank } else { rank };
        let place = ahead * 5 + if mirror == 1 { 4 - file } else { file };
        // The king itself has none.
        let place = place - (place > SQUARES / 2) as usize;
        t[persp][mirror][black][rank * 8 + file] = ((MATERIAL + ((black ^ persp) * SQUARES + place) * CODES) * THREAT_HIDDEN) as u32;
        i += 1;
    }
    t
};

/// Which of these rows it is, in bytes too, by the sets of `Facts` that the
/// square is in.
static CODE: [u16; 256] = {
    let mut t = [0; 256];
    let mut i = 0;
    while i < 256 {
        let how = (i >> 1 & 1) * 2 + (i >> 2 & 1);
        let guards = (i >> 4 & 1) + (i >> 5 & 1);
        // Both kinds of men on one square there never are.
        let man = ((i >> 7 & 1) + 2 * (i >> 3 & 1)) % 3;
        t[i] = ((how * 9 + guards * 3 + man) * THREAT_HIDDEN) as u16;
        i += 1;
    }
    t
};

/// What a position says to these inputs, whoever looks at it.
#[derive(Clone, Copy)]
pub struct Facts {
    /// Of the squares about White's king and Black's, with the king at `CENTRE`:
    /// those that the other side attacks, twice, with a queen, and has a man on;
    /// then of the same squares those that the king's side guards, twice, nothing,
    /// and has a man on.
    rings: [[Four; 2]; 2],
    /// `material`, and what tells whether it is still that: the men and the pawns.
    kinds: [u8; 8],
    men: u32,
}

impl Facts {
    #[inline(always)]
    pub fn of(men: Men) -> Facts {
        Facts { rings: rings(men), kinds: material(men), men: count(men) }
    }

    /// The facts of a position with these `men`, one move after that of `self`, to
    /// `now` unless they are `told` already, and the rows in which the two differ,
    /// as `changes` gives them. By itself, for it needs all registers.
    ///
    /// # Safety
    /// As for `changes`.
    #[inline(never)]
    pub unsafe fn step<const N: usize>(
        &self,
        men: Men,
        now: &mut Facts,
        told: bool,
        views: &[(usize, usize); N],
        weights: *const i8,
        ends: &mut [[*mut *const i8; 2]; N],
    ) {
        if !told {
            let count = count(men);
            // Neither men nor pawns ever grow in number.
            *now = Facts { rings: rings(men), kinds: if count == self.men { self.kinds } else { material(men) }, men: count };
        }
        unsafe { self.changes(now, views, weights, ends) }
    }

    /// What the square says of the king of `side`: the lowest bit tells whether
    /// anything.
    #[inline(always)]
    fn at(&self, side: usize, sq: usize) -> usize {
        self.rings[side][0].at(sq) | self.rings[side][1].at(sq) << 4
    }

    /// The rows in which `self` and `now` differ, as addresses in the weights
    /// that start at `weights`, for each of `views` (side and orientation): those
    /// that come to the first of its two `ends` of lists, those that go to the
    /// second, and both are moved on.
    ///
    /// # Safety
    /// Each list must have room for `MAX_ACTIVE` and one more.
    #[inline(always)]
    unsafe fn changes<const N: usize>(
        &self,
        now: &Facts,
        views: &[(usize, usize); N],
        weights: *const i8,
        lists: &mut [[*mut *const i8; 2]; N],
    ) {
        let mut ends = *lists;
        let differ = |side: usize| {
            let ([a, b], [c, d]) = (self.rings[side], now.rings[side]);
            a.xor(c).or(b.xor(d)).any()
        };
        let (mut white, mut black) = (differ(WHITE), differ(BLACK));
        let places = views.map(|(persp, flip)| &PLACES[persp & 1][flip >> 1 & 1]);
        // SAFETY: at most 24 squares of each king differ, and the caller's room.
        unsafe {
            // One loop for both kings: its end is hard enough to foretell once.
            for _ in 0..white.count_ones() + black.count_ones() {
                let side = (white == 0) as usize;
                let left = select_unpredictable(side == WHITE, white, black);
                let sq = left.trailing_zeros() as usize & 63;
                black = select_unpredictable(side == WHITE, black, black & black.wrapping_sub(1));
                white &= white.wrapping_sub(1);
                let (gone, come) = (self.at(side, sq), now.at(side, sq));
                let (from, to) = (CODE[gone] as usize, CODE[come] as usize);
                for k in 0..N {
                    // Both, whether there is one or not, and the next over it.
                    let place = weights.wrapping_add(places[k][side][sq] as usize);
                    let [add, sub] = &mut ends[k];
                    add.write(place.wrapping_add(to));
                    *add = add.add(come & 1);
                    sub.write(place.wrapping_add(from));
                    *sub = sub.add(gone & 1);
                }
            }
            if self.kinds != now.kinds {
                for (k, &(persp, flip)) in views.iter().enumerate() {
                    let [add, sub] = &mut ends[k];
                    for (gone, come) in self.material_rows(persp, flip).into_iter().zip(now.material_rows(persp, flip)) {
                        add.write(weights.wrapping_add(come * THREAT_HIDDEN));
                        *add = add.add((gone != come) as usize);
                        sub.write(weights.wrapping_add(gone * THREAT_HIDDEN));
                        *sub = sub.add((gone != come) as usize);
                    }
                }
            }
        }
        *lists = ends;
    }

    /// The two rows of material for the side `persp` with view orientation `flip`.
    #[inline(always)]
    fn material_rows(&self, persp: usize, flip: usize) -> [usize; 2] {
        // Flipping the ranks turns light into dark, mirroring the files does it again.
        let turned = (persp == BLACK) ^ (flip & 7 != 0);
        let kind = |side: usize| self.kinds[2 * side + turned as usize] as usize;
        let pawns = |side: usize| self.kinds[4 + side] as usize;
        [kind(persp) * KINDS + kind(persp ^ 1), KINDS * KINDS + pawns(persp) * 9 + pawns(persp ^ 1)]
    }

    /// All rows of one view, as `changes` gives them. Returns how many.
    pub fn active(&self, view: (usize, usize), weights: *const i8, out: &mut [*const i8; MAX_ACTIVE + 1]) -> usize {
        let nothing = Facts { rings: [[Four::all(0); 2]; 2], ..*self };
        let mut none = [std::ptr::null(); MAX_ACTIVE + 1];
        let mut ends = [[out.as_mut_ptr(), none.as_mut_ptr()]];
        // SAFETY: the room is there.
        let n = unsafe {
            nothing.changes(self, &[view], weights, &mut ends);
            ends[0][0].offset_from(out.as_ptr()) as usize
        };
        for (i, row) in self.material_rows(view.0, view.1).into_iter().enumerate() {
            out[n + i] = weights.wrapping_add(row * THREAT_HIDDEN);
        }
        n + 2
    }
}

/// `Facts::rings`.
#[inline(always)]
fn rings(men: Men) -> [[Four; 2]; 2] {
    let by = attacks(men);
    let king = [WHITE, BLACK].map(|c| (men.pieces[KING] & men.colors[c]).trailing_zeros() as usize & 63);
    [WHITE, BLACK].map(|side| {
        let (sq, foe) = (king[side], side ^ 1);
        // With the other king: what it attacks, and twice where others do.
        let step = Four::all(king_attacks(king[foe]));
        let once = by[foe].first();
        let foes = by[foe].or(step.and(once.and(Four::of([0, !0, 0, 0])).or(Four::of([!0, 0, 0, 0]))));
        let hit = once.or(step).and(Four::all(NEAR[sq]));
        let turn = CENTRE.wrapping_sub(sq) & 63;
        [foes.and(hit).round(turn), by[side].and(hit).and(Four::of([!0, !0, 0, !0])).round(turn)]
    })
}

#[inline(always)]
fn count(men: Men) -> u32 {
    (men.colors[0] | men.colors[1]).count_ones() << 8 | men.pieces[PAWN].count_ones()
}

/// Light squares are those whose rank and file add up to an odd number.
const LIGHT: u64 = 0x55AA_55AA_55AA_55AA;

/// White's kind of pieces, in a view that keeps the shades of the squares and in
/// one that turns them round, then Black's two; and the pawns of each.
#[inline(always)]
fn material(men: Men) -> [u8; 8] {
    let mut out = [0; 8];
    for side in [WHITE, BLACK] {
        let of = |kind: usize| men.pieces[kind] & men.colors[side];
        let many = |kind: usize, most: u32| of(kind).count_ones().min(most);
        let (light, dark) = ((of(BISHOP) & LIGHT != 0) as u32, (of(BISHOP) & !LIGHT != 0) as u32);
        let kind = |bishops: u32| (((many(KNIGHT, 2) * 4 + bishops) * 3 + many(ROOK, 2)) * 2 + many(QUEEN, 1)) as u8;
        (out[2 * side], out[2 * side + 1]) = (kind(light + 2 * dark), kind(dark + 2 * light));
        out[4 + side] = many(PAWN, 8) as u8;
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::position::Position;
    use crate::slow::Board;

    /// The active rows of a view as docs/netformat.md defines them, square by
    /// square and man by man.
    pub fn plain(pos: &Position, persp: usize, mirrored: bool) -> Vec<usize> {
        let board = Board::of(pos);
        let mut out = Vec::new();
        let king = |c: usize| board.at.iter().position(|&p| p == make_piece(c, KING)).unwrap();
        for side in [WHITE, BLACK] {
            let (file, rank) = (king(side) as i32 % 8, king(side) as i32 / 8);
            let mut place = 0;
            for ahead in -2..=2 {
                for aside in -2..=2 {
                    if (ahead, aside) == (0, 0) {
                        continue;
                    }
                    place += 1;
                    let r = if side == WHITE { rank + ahead } else { rank - ahead };
                    let f = if mirrored { file - aside } else { file + aside };
                    if !(0..8).contains(&r) || !(0..8).contains(&f) {
                        continue;
                    }
                    let sq = (r * 8 + f) as usize;
                    let kinds = |c: usize| board.attackers(sq, c).into_iter().map(|from| board.at[from] as usize % 6).collect::<Vec<_>>();
                    let foes = kinds(side ^ 1);
                    if foes.is_empty() {
                        continue;
                    }
                    let how = 2 * (foes.len() > 1) as usize + foes.contains(&QUEEN) as usize;
                    let guards = kinds(side).iter().filter(|&&kind| kind != KING).count().min(2);
                    let man = match board.at[sq] {
                        NO_PIECE => 0,
                        p => 1 + (p as usize / 6 != side) as usize,
                    };
                    out.push(5265 + ((side ^ persp) * 24 + place - 1) * 36 + how * 9 + guards * 3 + man);
                }
            }
        }
        let [own, other] = [persp, persp ^ 1].map(|side| {
            let men = |kind: usize| (0..64).filter(|&sq| board.at[sq] == make_piece(side, kind)).collect::<Vec<_>>();
            // The view's square a1 is dark: seen from there a light one has an odd sum.
            let seen = |sq: usize| sq ^ (persp * 56) ^ if mirrored { 7 } else { 0 };
            let light = men(BISHOP).iter().any(|&sq| (seen(sq) / 8 + seen(sq) % 8) % 2 == 1) as usize;
            let dark = men(BISHOP).iter().any(|&sq| (seen(sq) / 8 + seen(sq) % 8) % 2 == 0) as usize;
            let pieces = men(KNIGHT).len().min(2) * 24 + (light + 2 * dark) * 6 + men(ROOK).len().min(2) * 2 + men(QUEEN).len().min(1);
            (pieces, men(PAWN).len())
        });
        out.extend([own.0 * 72 + other.0, 72 * 72 + own.1 * 9 + other.1]);
        out.sort();
        out
    }

    /// The active rows of a view by their numbers.
    fn numbers(facts: &Facts, persp: usize, flip: usize) -> Vec<usize> {
        let mut out = [std::ptr::null(); MAX_ACTIVE + 1];
        let n = facts.active((persp, flip), std::ptr::null(), &mut out);
        out[..n].iter().map(|row| row.addr() / THREAT_HIDDEN).collect()
    }

    /// The rows found with all lines at once are those of the definition, for
    /// both sides and both ways round.
    #[test]
    fn rows_are_those_of_the_definition() {
        crate::attacks::init();
        let mut seed = 0x0DD5u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as usize
        };
        let mut seen = vec![false; FEATURES];
        for game in 0..200 {
            let mut pos = Position::from_fen(crate::threats::tests::STARTS[game % crate::threats::tests::STARTS.len()]).unwrap();
            for _ in 0..80 {
                let legal = pos.legal_moves();
                if legal.len == 0 {
                    break;
                }
                pos.make(legal.get(next() % legal.len));
                for (persp, mirror) in [(WHITE, 0), (WHITE, 7), (BLACK, 0), (BLACK, 7)] {
                    let mut rows = numbers(&Facts::of(Men { pieces: &pos.pieces, colors: &pos.colors }), persp, persp * 56 ^ mirror);
                    rows.sort();
                    assert_eq!(rows, plain(&pos, persp, mirror != 0), "view {persp}, mirror {mirror} of {}", pos.fen());
                    rows.iter().for_each(|&f| seen[f] = true);
                }
            }
        }
        let rings = seen[MATERIAL..].iter().filter(|&&s| s).count();
        assert!(rings > 1_000, "only {rings} of the rows about the kings met");
    }

    /// What the lean form leaves out no board of the network has, and it is
    /// the number that the file's size is reckoned with.
    #[test]
    fn asked_rows() {
        let counts = [(true, true), (false, true), (false, false)].map(|(queens, rooks)| {
            let heavy = Heavy { queens, rooks };
            assert_eq!(asked(heavy).iter().filter(|&&a| a).count(), count_asked(heavy));
            count_asked(heavy)
        });
        assert_eq!(counts, [6_993, 36 * 36 + 81 + 1_728, 12 * 12 + 81 + 1_728]);
        let ask = asked(Heavy { queens: false, rooks: true });
        for fen in ["4k3/8/8/2b5/8/2NRB3/8/R3K2R w - - 0 1", "4k3/5n2/8/8/8/2N5/8/4K2R b - - 0 1", "4k3/8/8/8/8/8/8/4K3 w - - 0 1"] {
            let pos = Position::from_fen(fen).unwrap();
            assert!([WHITE, BLACK].into_iter().all(|persp| plain(&pos, persp, false).iter().all(|&f| ask[f])), "{fen}");
        }
    }
}
