//! Material inputs behind the pawn pairs, for a network that has their rows
//! (header word 13, bit 14; `docs/netformat.md`, "Material").
//!
//! One row for the pieces of both sides together and one for the numbers of their
//! pawns, so that the network can know a kind of ending as such and need not find
//! it in sums of single men. A side's pieces: knights 0 to 2 (more count as 2), a
//! bishop on light squares or none, one on dark or none, rooks 0 to 2, a queen or
//! none: 72 kinds. 72 x 72 rows, then 9 x 9 for the pawns. Light and dark are the
//! view's. Only a capture or a promotion changes them.

use crate::answers::Heavy;
use crate::types::*;

const KINDS: usize = 72;
pub const FEATURES: usize = KINDS * KINDS + 81;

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

/// Light squares are those whose rank and file add up to an odd number.
const LIGHT: u64 = 0x55AA_55AA_55AA_55AA;

/// The pieces and pawns of White and of Black, whoever looks at them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Material {
    /// Kind of the pieces in a view that keeps the shades of the squares, and in
    /// one that turns them round.
    kinds: [[u8; 2]; 2],
    pawns: [u8; 2],
}

/// The same for one side: its men are those of `pieces` on squares of `own`.
#[inline(always)]
fn of_side(pieces: &[u64; 6], own: u64) -> ([u8; 2], u8) {
    let many = |kind: usize, most: u32| (pieces[kind] & own).count_ones().min(most);
    let bishops = pieces[BISHOP] & own;
    let (light, dark) = ((bishops & LIGHT != 0) as u32, (bishops & !LIGHT != 0) as u32);
    let rest = (many(KNIGHT, 2) * 12 + many(ROOK, 2)) * 2 + (pieces[QUEEN] & own != 0) as u32;
    ([(rest + 6 * light + 12 * dark) as u8, (rest + 6 * dark + 12 * light) as u8], many(PAWN, 8) as u8)
}

impl Material {
    #[inline(always)]
    pub fn of(pieces: &[u64; 6], colors: &[u64; 2]) -> Material {
        let [white, black] = [of_side(pieces, colors[WHITE]), of_side(pieces, colors[BLACK])];
        Material { kinds: [white.0, black.0], pawns: [white.1, black.1] }
    }

    /// The material when `side` has only the men of `pieces` on `own` left.
    #[inline(always)]
    pub fn after_capture(mut self, pieces: &[u64; 6], side: usize, own: u64) -> Material {
        (self.kinds[side & 1], self.pawns[side & 1]) = of_side(pieces, own);
        self
    }

    /// The only row for a view that differs from that of `before`, a capture ago:
    /// there and here, the same if none does.
    #[inline(always)]
    pub fn row_changed(&self, before: &Material, persp: usize, flip: usize) -> (usize, usize) {
        let ([a, b], [c, d]) = (before.rows(persp, flip), self.rows(persp, flip));
        std::hint::select_unpredictable(self.kinds == before.kinds, (b, d), (a, c))
    }

    /// The two rows for the side `persp` with view orientation `flip`.
    #[inline(always)]
    pub fn rows(&self, persp: usize, flip: usize) -> [usize; 2] {
        // Flipping the ranks turns light into dark, mirroring the files does it again.
        let turned = (persp ^ flip & 1) & 1;
        let kind = |side: usize| self.kinds[side & 1][turned] as usize;
        let pawns = |side: usize| self.pawns[side & 1] as usize;
        [kind(persp) * KINDS + kind(persp ^ 1), KINDS * KINDS + pawns(persp) * 9 + pawns(persp ^ 1)]
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::position::Position;
    use crate::slow::Board;

    /// The rows of a view as docs/netformat.md defines them, man by man.
    pub fn plain(pos: &Position, persp: usize, mirrored: bool) -> [usize; 2] {
        let board = Board::of(pos);
        let [own, other] = [persp, persp ^ 1].map(|side| {
            let men = |kind: usize| (0..64).filter(|&sq| board.at[sq] == make_piece(side, kind)).collect::<Vec<_>>();
            // The view's square a1 is dark: seen from there a light one has an odd sum.
            let seen = |sq: usize| sq ^ (persp * 56) ^ if mirrored { 7 } else { 0 };
            let shade = |odd: usize| men(BISHOP).iter().any(|&sq| (seen(sq) / 8 + seen(sq) % 8) % 2 == odd) as usize;
            let bishops = shade(1) + 2 * shade(0);
            (men(KNIGHT).len().min(2) * 24 + bishops * 6 + men(ROOK).len().min(2) * 2 + men(QUEEN).len().min(1), men(PAWN).len())
        });
        [own.0 * 72 + other.0, 72 * 72 + own.1 * 9 + other.1]
    }

    /// Found from the sets of squares they are those of the definition, for both
    /// sides and both ways round; and the lean form has them.
    #[test]
    fn rows_are_those_of_the_definition() {
        crate::attacks::init();
        let heavies = [(true, true), (false, true), (false, false)].map(|(queens, rooks)| Heavy { queens, rooks });
        assert_eq!(heavies.map(count_asked), [5_265, 36 * 36 + 81, 12 * 12 + 81]);
        let asked = heavies.map(asked);
        let mut seen = [0; 3];
        for pos in crate::slow::games(20_000, 0x0DD5) {
            let kind = 2 - crate::answers::kind(pos.pieces[QUEEN] != 0, pos.pieces[ROOK] != 0);
            seen[kind] += 1;
            for (persp, mirror) in [(WHITE, 0), (WHITE, 7), (BLACK, 0), (BLACK, 7)] {
                let rows = Material::of(&pos.pieces, &pos.colors).rows(persp, persp * 56 ^ mirror);
                assert_eq!(rows, plain(&pos, persp, mirror != 0), "view {persp}, mirror {mirror} of {}", pos.fen());
                assert!(rows.iter().all(|&row| asked[kind][row]), "{}", pos.fen());
            }
        }
        assert!(seen.iter().all(|&n| n > 100), "{seen:?}");
    }
}
