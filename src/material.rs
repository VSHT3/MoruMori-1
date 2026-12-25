//! The material door (`--features material`, or a network that has it;
//! `docs/netformat.md`): a row of numbers for the balance of men, added
//! straight to the sums of the first layer.
//!
//! What the pieces of the two sides are worth against each other, by the
//! number of pawns between them, is no sum of single men. It changes only
//! with a capture or a promotion, so it needs no place in the accumulator:
//! the row is looked up when a position is evaluated.
//!
//! For each side: bishops and knights together (0-3, more count as 3), rooks
//! (0-2), a queen or none, 24 kinds. The row is `(kind of the side to move x
//! 24 + kind of the other) x 7 + 3 + pawns of the side to move - pawns of the
//! other`, the difference held within 3: 4,032 rows.

use crate::position::Position;
use crate::types::*;

pub const ROWS: usize = 24 * 24 * 7;

#[inline(always)]
pub fn row(pos: &Position) -> usize {
    let count = |set: u64, side: usize| (set & pos.colors[side]).count_ones() as usize;
    let kind = |side: usize| {
        let minors = count(pos.pieces[KNIGHT] | pos.pieces[BISHOP], side).min(3);
        minors * 6 + count(pos.pieces[ROOK], side).min(2) * 2 + (count(pos.pieces[QUEEN], side) != 0) as usize
    };
    let (us, them) = (pos.stm, pos.stm ^ 1);
    let pawns = (count(pos.pieces[PAWN], us) + 3).saturating_sub(count(pos.pieces[PAWN], them)).min(6);
    (kind(us) * 24 + kind(them)) * 7 + pawns
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_of_positions_read_by_eye() {
        crate::attacks::init();
        let of = |fen: &str| row(&Position::from_fen(fen).unwrap());
        let full = 3 * 6 + 2 * 2 + 1;
        assert_eq!(of(crate::position::START_FEN), (full * 24 + full) * 7 + 3);
        // Bare kings; then a rook against knight and three pawns, and the same for Black to move.
        assert_eq!(of("8/8/3k4/8/8/3K4/8/8 w - - 0 1"), 3);
        assert_eq!(of("8/ppp5/3k4/3n4/8/3K4/8/4R3 w - - 0 1"), (2 * 24 + 6) * 7);
        assert_eq!(of("8/ppp5/3k4/3n4/8/3K4/8/4R3 b - - 0 1"), (6 * 24 + 2) * 7 + 6);
        // Four pawns more count as three, and every row is within the table.
        assert_eq!(of("8/pppp4/3k4/8/8/3K4/8/8 b - - 0 1"), 6);
        assert_eq!((23 * 24 + 23) * 7 + 6, ROWS - 1);
    }
}
