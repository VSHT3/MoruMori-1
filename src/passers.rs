//! Passed-pawn inputs (`--features passers`, or a network with them bundled;
//! `docs/netformat.md`), on top of the pawn pairs.
//!
//! A passed pawn has no pawn of the other side in front of it, on its own
//! file or the two next to it. Each has one input in a view, which says where
//! it stands and what decides whether it can walk: whose man is on the square
//! in front of it, whether the way to its last rank is empty, whether a pawn
//! guards it, and which side's rooks stand on its file, behind it or before.
//! The piece squares, threats and pawn pairs hold all of this, but in sums of
//! many inputs: the network has to give a product of its own to each square.
//!
//! Seen from a side as the threats and pawn pairs are (flipped for Black,
//! mirrored when that side's king is on files e-h; no king buckets): 2
//! colours of pawn, the viewer's own first, x 48 squares x 4 ways x 2 x 16
//! patterns of rooks, 12,288 rows, `THREAT_HIDDEN` wide, in the same
//! accumulator. They stand in the table of the pawn pairs, after them.
//!
//! `push` keeps the men and rooks before a move; the changes are found when a
//! view is brought up to date. Most positions of the middlegame have no passed pawn, and most moves
//! elsewhere touch no file with one.

use crate::position::Position;
use crate::types::*;

const MID: u64 = !(RANK_1 | RANK_8);

/// What is said of a passed pawn besides its square: the way (0-3), the guard
/// (0-1) and the rooks (0-15).
const CODES: usize = 4 * 2 * 16;
pub const FEATURES: usize = 2 * 48 * CODES;

/// Rows of one view at most, one for each of 16 pawns, and as many a move
/// adds or takes away at most.
pub const MAX_ACTIVE: usize = 16;

/// The men, the rooks and the pawns, per colour: all a passed pawn's code
/// needs.
#[derive(Clone, Copy)]
struct Men {
    all: [u64; 2],
    rooks: [u64; 2],
    pawns: [u64; 2],
}

/// The passed pawns among `pawns`, per colour.
#[inline(always)]
fn passed(pawns: [u64; 2]) -> [u64; 2] {
    // Squares in front of a side's pawns, then also those beside them.
    let mut up = pawns[WHITE] << 8;
    up |= up << 8;
    up |= up << 16;
    up |= up << 32;
    let mut down = pawns[BLACK] >> 8;
    down |= down >> 8;
    down |= down >> 16;
    down |= down >> 32;
    let wide = |x: u64| x | (x & !FILE_A) >> 1 | (x & !FILE_H) << 1;
    [pawns[WHITE] & !wide(down), pawns[BLACK] & !wide(up)]
}

/// The whole files of `set`.
#[inline(always)]
fn files(mut set: u64) -> u64 {
    set |= set >> 32;
    set |= set >> 16;
    set |= set >> 8;
    (set & RANK_1).wrapping_mul(FILE_A)
}

/// The code of the passed pawn of `colour` on `sq`.
///
/// The way: 1 a man of its own side in front of it, 2 one of the other side,
/// 3 every square to the last rank empty, 0 otherwise. Rooks on its file:
/// 1 its side's behind it, 2 the other's behind it, 4 and 8 before it.
#[inline(always)]
fn code(men: &Men, colour: usize, sq: usize) -> usize {
    let file = FILE_A << (sq & 7);
    let above = u64::MAX << sq << 1;
    let (ahead, stop) = if colour == WHITE { (file & above, bit(sq + 8)) } else { (file & (bit(sq) - 1), bit(sq - 8)) };
    let behind = file & !ahead;
    let (own, other) = (men.all[colour], men.all[colour ^ 1]);
    let way = if own & stop != 0 {
        1
    } else if other & stop != 0 {
        2
    } else {
        3 * ((own | other) & ahead == 0) as usize
    };
    // The two squares from which a pawn of its side guards it.
    let from = if colour == WHITE { bit(sq) >> 8 } else { bit(sq) << 8 };
    let guard = ((from & !FILE_A) >> 1 | (from & !FILE_H) << 1) & men.pawns[colour] != 0;
    let there = |set: u64, part: u64| (set & part != 0) as usize;
    let (r, s) = (men.rooks[colour], men.rooks[colour ^ 1]);
    let rooks = there(r, behind) | there(s, behind) << 1 | there(r, ahead) << 2 | there(s, ahead) << 3;
    (way * 2 + guard as usize) * 16 + rooks
}

/// A row that comes or goes: the pawn's square (bits 0-5), its colour (6), its
/// code (7-13), and in bit 15 whether it comes.
#[derive(Clone, Copy)]
pub struct Change(u16);

impl Change {
    #[inline(always)]
    fn new(colour: usize, sq: usize, code: usize, add: bool) -> Change {
        Change((sq | colour << 6 | code << 7) as u16 | (add as u16) << 15)
    }

    #[inline(always)]
    pub fn add(self) -> bool {
        self.0 >> 15 != 0
    }
}

/// The row of a change for the side `persp` with view orientation `flip`.
#[inline(always)]
pub fn index(persp: usize, flip: usize, c: Change) -> usize {
    let x = c.0 as usize;
    ((x >> 6 & 1 ^ persp) * 48 + ((x & 63) ^ flip) - 8) * CODES + (x >> 7 & 127)
}

/// The men and rooks before a move, and the passed pawns before and after it:
/// with the pawns, which the pawn pairs keep, all it takes to find the move's changes when a view is brought up to date.
/// Many moves of a search are never evaluated.
#[derive(Clone, Copy)]
pub struct Before {
    all: [u64; 2],
    rooks: u64,
    sets: [[u64; 2]; 2],
}

impl Before {
    pub const fn new() -> Before {
        Before { all: [0; 2], rooks: 0, sets: [[0; 2]; 2] }
    }

    /// Before no move at all: the passed pawns of `pos`.
    pub fn start(pos: &Position) -> Before {
        let set = passed(men(pos).pawns);
        Before { all: pos.colors, rooks: pos.pieces[ROOK], sets: [set, set] }
    }

    /// Before a move from `prev`, the position after the move that `self`
    /// belongs to; `pawns` are those before and after it.
    #[inline(always)]
    pub fn next(&self, prev: &Position, pawns: [[u64; 2]; 2]) -> Before {
        let was = self.sets[1];
        let now = if pawns[0] == pawns[1] { was } else { passed(pawns[1]) };
        Before { all: prev.colors, rooks: prev.pieces[ROOK], sets: [was, now] }
    }

    /// Of a null move.
    #[inline(always)]
    pub fn null(&self) -> Before {
        Before { sets: [self.sets[1]; 2], ..*self }
    }

    /// The rows by which the move changed the passed pawns, one call of `each`
    /// for every one. The move took the men `sub` from the board and put the
    /// men `add` on it; `pawns` are those before and after it.
    #[inline(always)]
    pub fn changes(&self, pawns: [[u64; 2]; 2], sub: &[(u8, u8)], add: &[(u8, u8)], each: impl FnMut(Change)) {
        let some = self.sets.iter().flatten().fold(0, |x, y| x | y);
        if some == 0 {
            return;
        }
        // Without a pawn's move only what happens on its file matters to one.
        let still = pawns[0] == pawns[1];
        let look = if still { files(sub.iter().chain(add).fold(0, |set, &(_, sq)| set | bit(sq as usize))) } else { u64::MAX };
        if some & look != 0 {
            self.compare(pawns, look, sub, add, each);
        }
    }

    #[inline(always)]
    fn compare(&self, pawns: [[u64; 2]; 2], look: u64, sub: &[(u8, u8)], add: &[(u8, u8)], mut each: impl FnMut(Change)) {
        let rooks = [self.rooks & self.all[WHITE], self.rooks & self.all[BLACK]];
        let before = Men { all: self.all, rooks, pawns: pawns[0] };
        let mut after = Men { pawns: pawns[1], ..before };
        // Off before on: a capture takes and puts on one square.
        for (list, on) in [(sub, 0), (add, u64::MAX)] {
            for &(piece, sq) in list {
                let (colour, b) = (piece as usize / 6, bit(sq as usize));
                after.all[colour] = after.all[colour] & !b | b & on;
                if piece as usize % 6 == ROOK {
                    after.rooks[colour] = after.rooks[colour] & !b | b & on;
                }
            }
        }
        let [was, now] = self.sets;
        for colour in [WHITE, BLACK] {
            let mut either = (was[colour] | now[colour]) & look;
            while either != 0 {
                let sq = pop_lsb(&mut either);
                let there = |set: [u64; 2], men: &Men| if set[colour] >> sq & 1 != 0 { code(men, colour, sq) } else { CODES };
                let (a, b) = (there(was, &before), there(now, &after));
                if a != b {
                    if a < CODES {
                        each(Change::new(colour, sq, a, false));
                    }
                    if b < CODES {
                        each(Change::new(colour, sq, b, true));
                    }
                }
            }
        }
    }
}

#[inline(always)]
fn men(pos: &Position) -> Men {
    let of = |kind: usize, on: u64| [pos.pieces[kind] & pos.colors[WHITE] & on, pos.pieces[kind] & pos.colors[BLACK] & on];
    Men { all: pos.colors, rooks: of(ROOK, u64::MAX), pawns: of(PAWN, MID) }
}

/// The active rows of `pos` for the side `persp` with orientation `flip`.
/// Returns how many were written to `out`.
pub fn active(pos: &Position, persp: usize, flip: usize, out: &mut [u32; MAX_ACTIVE]) -> usize {
    let men = men(pos);
    let sets = passed(men.pawns);
    let mut n = 0;
    for colour in [WHITE, BLACK] {
        let mut set = sets[colour];
        while set != 0 {
            let sq = pop_lsb(&mut set);
            out[n] = index(persp, flip, Change::new(colour, sq, code(&men, colour, sq), true)) as u32;
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pawn and code has its own row, in all orientations.
    #[test]
    fn numbering_is_dense_and_unique() {
        for persp in [WHITE, BLACK] {
            for mirror in [0, 7] {
                let mut seen = vec![false; FEATURES];
                for colour in [WHITE, BLACK] {
                    for sq in 8..56 {
                        for code in 0..CODES {
                            let i = index(persp, persp * 56 ^ mirror, Change::new(colour, sq, code, true));
                            assert!(!seen[i], "{colour} {sq} {code}");
                            seen[i] = true;
                        }
                    }
                }
                assert!(seen.iter().all(|&s| s));
            }
        }
    }

    /// `passed` against the words of the rule, on random pawns.
    #[test]
    fn passed_pawns_have_no_pawn_ahead() {
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for _ in 0..20_000 {
            let some = next() & next() & MID;
            let white = some & next();
            let pawns = [white, some & !white & next()];
            let got = passed(pawns);
            for colour in [WHITE, BLACK] {
                for sq in 8..56usize {
                    let there = pawns[colour] >> sq & 1 != 0;
                    let stopped = (8..56usize).any(|t| {
                        let ahead = if colour == WHITE { t >> 3 > sq >> 3 } else { t >> 3 < sq >> 3 };
                        pawns[colour ^ 1] >> t & 1 != 0 && ahead && (t & 7).abs_diff(sq & 7) <= 1
                    });
                    assert_eq!(got[colour] >> sq & 1 != 0, there && !stopped);
                }
            }
        }
    }

    /// The code of single pawns in positions read by eye.
    #[test]
    fn codes_say_what_they_should() {
        crate::attacks::init();
        let code_of = |fen: &str, sq: usize, colour: usize| code(&men(&Position::from_fen(fen).unwrap()), colour, sq);
        // d5 alone, the way free; with a rook of its own behind it.
        assert_eq!(code_of("k7/8/8/3P4/8/8/8/K7 w - - 0 1", 35, WHITE), 3 * 32);
        assert_eq!(code_of("k7/8/8/3P4/8/8/3R4/K7 w - - 0 1", 35, WHITE), 3 * 32 + 1);
        // Black's rook in front, guarded from c4, the next square free.
        assert_eq!(code_of("k2r4/8/8/3P4/2P5/8/8/K7 w - - 0 1", 35, WHITE), 16 + 8);
        // A knight of the other side in front of it, and of its own.
        assert_eq!(code_of("k7/8/3n4/3P4/8/8/8/K7 w - - 0 1", 35, WHITE), 2 * 32);
        assert_eq!(code_of("k7/8/3N4/3P4/8/8/8/K7 w - - 0 1", 35, WHITE), 32);
        // Black's pawn d4: white rook behind it (d8), black rook before it (d1).
        assert_eq!(code_of("3R4/k7/8/8/3p4/8/K7/3r4 w - - 0 1", 27, BLACK), 2 + 4);
    }
}
