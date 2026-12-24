//! Passed-pawn inputs (`--features passers`, or a network with them bundled;
//! `docs/netformat.md`), on top of the pawn pairs.
//!
//! A passed pawn has no pawn of the other side in front of it, on its own
//! file or the two next to it. Whether one is passed takes up to fifteen
//! squares to say, and what it is worth hangs on two more, the kings': more
//! than one product of sums of single squares can hold. So each passed pawn
//! has two inputs in each view: its square with the square of the viewer's
//! king, and its square with that of the other king.
//!
//! Seen from a side as the threats and pawn pairs are (flipped for Black,
//! mirrored when that side's king is on files e-h; no king buckets). The
//! viewer's king then stands on files a-d, 32 squares. Per colour of pawn,
//! the viewer's own first: 48 x 32 rows with the viewer's king, then 48 x 64
//! with the other: 9,216 in all, `THREAT_HIDDEN` wide, in the same
//! accumulator. They stand in the table of the pawn pairs, after them.
//!
//! The set changes only when a pawn or a king moves or a pawn is taken, and
//! most positions of the middlegame have none or one, so the rows cost next
//! to nothing there.

use crate::position::Position;
use crate::types::*;

const MID: u64 = !(RANK_1 | RANK_8);

/// Rows per colour of pawn.
const SIDE: usize = 48 * (32 + 64);
pub const FEATURES: usize = 2 * SIDE;

/// Rows of one view at most: two for each of 16 pawns.
pub const MAX_ACTIVE: usize = 32;
/// Rows a move adds at most, and takes away at most.
pub const MAX_CHANGES: usize = 32;

/// The passed pawns among `pawns`, per colour.
#[inline(always)]
pub fn passed(pawns: [u64; 2]) -> [u64; 2] {
    // Squares in front of a side's pawns and beside those.
    let mut up = pawns[WHITE] << 8;
    up |= up << 8;
    up |= up << 16;
    up |= up << 32;
    let mut down = pawns[BLACK] >> 8;
    down |= down >> 8;
    down |= down >> 16;
    down |= down >> 32;
    let wide = |x: u64| x | (x & !FILE_A) >> 1 | (x & !(FILE_A << 7)) << 1;
    [pawns[WHITE] & !wide(down), pawns[BLACK] & !wide(up)]
}

/// Row of a passed pawn of `colour` on `sq` with the king of `side` on `king`,
/// for the side `persp` with view orientation `flip`.
#[inline(always)]
pub fn index(persp: usize, flip: usize, colour: usize, sq: usize, side: usize, king: usize) -> usize {
    let (pawn, king) = ((sq ^ flip) - 8, king ^ flip);
    let base = (colour ^ persp) * SIDE;
    if side == persp {
        debug_assert!(king & 7 < 4);
        base + pawn * 32 + (king >> 3) * 4 + (king & 7)
    } else {
        base + 48 * 32 + pawn * 64 + king
    }
}

/// The rows by which a move changes a view: `each(pawn's colour, its square,
/// the king's side, its square, added)`. `pawns` and `kings` are those before
/// and after the move.
#[inline(always)]
pub fn changes(pawns: &[[u64; 2]; 2], kings: [[u8; 2]; 2], mut each: impl FnMut(usize, usize, usize, usize, bool)) {
    if pawns[0] == pawns[1] && kings[0] == kings[1] {
        return;
    }
    let was = passed(pawns[0]);
    let now = if pawns[0] == pawns[1] { was } else { passed(pawns[1]) };
    if was[0] | was[1] | now[0] | now[1] == 0 {
        return;
    }
    for side in [WHITE, BLACK] {
        let (a, b) = (kings[0][side], kings[1][side]);
        let kept = if a == b { [was[0] & now[0], was[1] & now[1]] } else { [0; 2] };
        for colour in [WHITE, BLACK] {
            let mut gone = was[colour] & !kept[colour];
            while gone != 0 {
                each(colour, pop_lsb(&mut gone), side, a as usize, false);
            }
            let mut come = now[colour] & !kept[colour];
            while come != 0 {
                each(colour, pop_lsb(&mut come), side, b as usize, true);
            }
        }
    }
}

/// The active rows of `pos` for the side `persp` with orientation `flip`.
/// Returns how many were written to `out`.
pub fn active(pos: &Position, persp: usize, flip: usize, out: &mut [u32; MAX_ACTIVE]) -> usize {
    let pawns = pos.pieces[PAWN] & MID;
    let sets = passed([pawns & pos.colors[WHITE], pawns & pos.colors[BLACK]]);
    let mut n = 0;
    for colour in [WHITE, BLACK] {
        let mut set = sets[colour];
        while set != 0 {
            let sq = pop_lsb(&mut set);
            for side in [WHITE, BLACK] {
                out[n] = index(persp, flip, colour, sq, side, pos.king_sq(side)) as u32;
                n += 1;
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pawn and a king give each row once, in all orientations.
    #[test]
    fn numbering_is_dense_and_unique() {
        for persp in [WHITE, BLACK] {
            for mirror in [0, 7] {
                let flip = persp * 56 ^ mirror;
                let mut seen = vec![false; FEATURES];
                for colour in [WHITE, BLACK] {
                    for sq in 8..56 {
                        for side in [WHITE, BLACK] {
                            for king in 0..64 {
                                if side == persp && (king ^ flip) & 7 >= 4 {
                                    continue;
                                }
                                let i = index(persp, flip, colour, sq, side, king);
                                assert!(!seen[i], "{colour} {sq} {side} {king}");
                                seen[i] = true;
                            }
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
}
