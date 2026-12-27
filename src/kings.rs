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
//! How it is kept: what the first set says of a position (`Rings`) is seven sets
//! of squares about each king, the same for both views. They are worked out when
//! a view is brought up to date and stay with the ply, so a move's changes are
//! where two of them differ. All lines are followed at once, in four numbers of
//! 64 bits, without a loop over the men. Material changes only with a capture
//! or a promotion.

use crate::answers::Heavy;
use crate::attacks::king_attacks;
use crate::types::*;
use four::Four;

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
pub struct Men {
    pub pieces: [u64; 6],
    pub colors: [u64; 2],
}

impl Men {
    /// After a move that took the men `sub` from the board and put `add` on it.
    #[inline(always)]
    pub fn after(mut self, sub: &[(u8, u8)], add: &[(u8, u8)]) -> Men {
        for &(piece, sq) in sub.iter().chain(add) {
            let b = bit(sq as usize);
            self.pieces[piece as usize % 6] ^= b;
            self.colors[piece as usize / 6] ^= b;
        }
        self
    }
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
        /// (Squares in one of the eight sets of a pair at least, in two at
        /// least), where `x` says the first and `y` the second for each four.
        #[inline(always)]
        pub fn count([x0, x1]: [Four; 2], [y0, y1]: [Four; 2]) -> ([u64; 2], [u64; 2]) {
            unsafe {
                let (a, b) = (_mm256_unpacklo_epi64(x0.0, x1.0), _mm256_unpackhi_epi64(x0.0, x1.0));
                let twice = _mm256_or_si256(_mm256_unpacklo_epi64(y0.0, y1.0), _mm256_unpackhi_epi64(y0.0, y1.0));
                let twice = _mm256_or_si256(twice, _mm256_and_si256(a, b));
                let once = _mm256_or_si256(a, b);
                let (a, b) = (_mm256_castsi256_si128(once), _mm256_extracti128_si256::<1>(once));
                let twice = _mm_or_si128(_mm256_castsi256_si128(twice), _mm256_extracti128_si256::<1>(twice));
                let twice = _mm_or_si128(twice, _mm_and_si128(a, b));
                let two = |x: __m128i| [_mm_cvtsi128_si64(x) as u64, _mm_extract_epi64::<1>(x) as u64];
                (two(_mm_or_si128(a, b)), two(twice))
            }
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
        /// (Squares in one of the eight sets of a pair at least, in two at
        /// least), where `x` says the first and `y` the second for each four.
        #[inline(always)]
        pub fn count(x: [Four; 2], y: [Four; 2]) -> ([u64; 2], [u64; 2]) {
            let two = |x: Four, y: Four| {
                let ([a, b, c, d], [e, f, g, h]) = (x.0, y.0);
                (a | b | c | d, e | f | g | h | a & b | c & d | (a | b) & (c | d))
            };
            let (white, black) = (two(x[0], y[0]), two(x[1], y[1]));
            ([white.0, black.0], [white.1, black.1])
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

/// What both sides attack, their kings left out: the squares at all, those more
/// than once, those by a queen.
struct Attacks {
    once: [u64; 2],
    more: [u64; 2],
    queens: [u64; 2],
}

/// Every line and leap for itself: a square is hit from each side by one man at
/// most, the first that stands there. So the men of a side that hit a square are
/// as many as the sets it is in.
#[inline(always)]
fn attacks(men: &Men) -> Attacks {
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
    let reach_up = |x: Four| {
        let x = x.or(up1.and(x.up(BY)));
        let x = x.or(up2.and(x.up(TWICE)));
        x.or(up4.and(x.up(FOUR)))
    };
    let reach_down = |x: Four| {
        let x = x.or(down1.and(x.down(BY)));
        let x = x.or(down2.and(x.down(TWICE)));
        x.or(down4.and(x.down(FOUR)))
    };
    const LEAP: [u64; 4] = [17, 15, 10, 6];
    let (leaps_up, leaps_down) = (Four::of([NOT_A, NOT_H, NOT_AB, NOT_GH]), Four::of([NOT_H, NOT_A, NOT_GH, NOT_AB]));

    let any_queen = men.pieces[QUEEN] != 0;
    let mut queens = [0; 2];
    let side = |colour: usize, queens: &mut u64| {
        let own = men.colors[colour];
        let [pawns, knights, bishops, rooks, queen] = [PAWN, KNIGHT, BISHOP, ROOK, QUEEN].map(|kind| men.pieces[kind] & own);
        let lines = Four::of([rooks, rooks, bishops, bishops]);
        // Pawns take one step, their way.
        let (white, black) = if colour == WHITE { (pawns, 0) } else { (0, pawns) };
        let mut up = reach_up(lines).or(Four::of([0, 0, white, white])).up(BY).and(ends_up);
        let mut down = reach_down(lines).or(Four::of([0, 0, black, black])).down(BY).and(ends_down);
        if any_queen {
            let queen = Four::all(queen);
            let (u, d) = (reach_up(queen).up(BY).and(ends_up), reach_down(queen).down(BY).and(ends_down));
            *queens = u.or(d).any();
            (up, down) = (up.or(u), down.or(d));
        }
        let knights = Four::all(knights);
        let (leap_up, leap_down) = (knights.up(LEAP).and(leaps_up), knights.down(LEAP).and(leaps_down));
        let (once, more) = (up.or(down), up.and(down));
        let (once, more) = (once.or(leap_up), more.or(once.and(leap_up)));
        (once.or(leap_down), more.or(once.and(leap_down)))
    };
    let (white, black) = (side(WHITE, &mut queens[0]), side(BLACK, &mut queens[1]));
    let (once, more) = Four::count([white.0, black.0], [white.1, black.1]);
    Attacks { once, more, queens }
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

/// First row of each square about a king: whether it is the other side's king,
/// whether it is Black's, whether the view is mirrored, and the square.
static PLACES: [[[[u16; 64]; 2]; 2]; 2] = {
    let mut t = [[[[0; 64]; 2]; 2]; 2];
    let mut i = 0;
    while i < 8 * 25 {
        let (other, black, mirror, rank, file) = (i / 100, i / 50 % 2, i / 25 % 2, i / 5 % 5, i % 5);
        let ahead = if black == 1 { 4 - rank } else { rank };
        let place = ahead * 5 + if mirror == 1 { 4 - file } else { file };
        // The king itself has none.
        let place = place - (place > SQUARES / 2) as usize;
        t[other][black][mirror][rank * 8 + file] = (MATERIAL + (other * SQUARES + place) * CODES) as u16;
        i += 1;
    }
    t
};

/// The number of what a square says, by the sets it is in (`Rings`).
static CODE: [u8; 128] = {
    let mut t = [0; 128];
    let mut i = 0;
    while i < 128 {
        let how = (i >> 1 & 1) * 2 + (i >> 2 & 1);
        let guards = (i >> 3 & 1) + (i >> 4 & 1);
        // Both kinds of men on one square there never are.
        let man = (i >> 5) % 3;
        t[i] = (how * 9 + guards * 3 + man) as u8;
        i += 1;
    }
    t
};

/// What a position says of the squares about White's king and Black's, as sets
/// of the squares that the other side attacks: all of them, twice, by a queen,
/// guarded | guarded twice, with a man of the king's side, with one of the
/// other's.
#[derive(Clone, Copy)]
pub struct Rings([[Four; 2]; 2]);

impl Rings {
    #[inline(always)]
    pub fn of(men: &Men) -> Rings {
        let by = attacks(men);
        let king = [WHITE, BLACK].map(|c| (men.pieces[KING] & men.colors[c]).trailing_zeros() as usize & 63);
        Rings([WHITE, BLACK].map(|side| {
            let (sq, foe) = (king[side], side ^ 1);
            let step = king_attacks(king[foe]);
            let hit = Four::all((by.once[foe] | step) & NEAR[sq]);
            let turn = CENTRE.wrapping_sub(sq) & 63;
            let first = Four::of([!0, by.more[foe] | by.once[foe] & step, by.queens[foe], by.once[side]]);
            let second = Four::of([by.more[side], men.colors[side], men.colors[foe], 0]);
            [first.and(hit).round(turn), second.and(hit).round(turn)]
        }))
    }

    /// What the square says of the king of `side`: its first set tells whether
    /// anything.
    #[inline(always)]
    fn at(&self, side: usize, sq: usize) -> usize {
        self.0[side][0].at(sq) | self.0[side][1].at(sq) << 4
    }

    /// The rows in which `self` and `now` differ, for each of `views` (side and
    /// orientation): for every square one call of `each` for each view, with
    /// the row that goes, the one that comes, and which of them there is.
    #[inline(always)]
    pub fn changes<const N: usize>(&self, now: &Rings, views: [(usize, usize); N], mut each: impl FnMut(usize, [usize; 2], [bool; 2])) {
        let differ = |side: usize| {
            let ([a, b], [c, d]) = (self.0[side], now.0[side]);
            a.xor(c).or(b.xor(d)).any()
        };
        let mut left = [differ(WHITE), differ(BLACK)];
        // One loop for both kings: its end is hard enough to foretell once.
        for _ in 0..left[0].count_ones() + left[1].count_ones() {
            let side = (left[0] == 0) as usize;
            let sq = pop_lsb(&mut left[side]);
            let says = [self.at(side, sq), now.at(side, sq)];
            for (k, &(persp, flip)) in views.iter().enumerate() {
                let place = PLACES[side ^ persp][side][flip >> 1 & 1][sq & 63] as usize;
                each(k, says.map(|x| place + CODE[x & 127] as usize), says.map(|x| x & 1 != 0));
            }
        }
    }
}

/// Light squares are those whose rank and file add up to an odd number.
const LIGHT: u64 = 0x55AA_55AA_55AA_55AA;

/// The two rows of material for the side `persp` with view orientation `flip`.
#[inline(always)]
pub fn material(men: &Men, persp: usize, flip: usize) -> [usize; 2] {
    // Flipping the ranks turns light into dark, mirroring the files does it again.
    let light = if (persp == BLACK) ^ (flip & 7 != 0) { !LIGHT } else { LIGHT };
    let [(own, pawns), (other, others)] = [persp, persp ^ 1].map(|side| {
        let of = |kind: usize| men.pieces[kind] & men.colors[side];
        let many = |kind: usize, most: u32| of(kind).count_ones().min(most) as usize;
        let bishops = (of(BISHOP) & light != 0) as usize + 2 * (of(BISHOP) & !light != 0) as usize;
        (((many(KNIGHT, 2) * 4 + bishops) * 3 + many(ROOK, 2)) * 2 + many(QUEEN, 1), many(PAWN, 8))
    });
    [own * KINDS + other, KINDS * KINDS + pawns * 9 + others]
}

/// The active rows of one view. Returns how many were written to `out`.
pub fn active(men: &Men, persp: usize, flip: usize, out: &mut [u32; MAX_ACTIVE]) -> usize {
    let [a, b] = material(men, persp, flip);
    (out[0], out[1]) = (a as u32, b as u32);
    let mut n = 2;
    let rings = Rings::of(men);
    for side in [WHITE, BLACK] {
        let mut left = rings.0[side][0].any();
        while left != 0 {
            let sq = pop_lsb(&mut left);
            out[n] = PLACES[side ^ persp][side][flip >> 1 & 1][sq] as u32 + CODE[rings.at(side, sq)] as u32;
            n += 1;
        }
    }
    n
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
                    let mut out = [0; MAX_ACTIVE];
                    let n = active(&Men { pieces: pos.pieces, colors: pos.colors }, persp, persp * 56 ^ mirror, &mut out);
                    let mut rows: Vec<usize> = out[..n].iter().map(|&f| f as usize).collect();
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
