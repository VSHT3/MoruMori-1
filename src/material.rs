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

/// Squares of either shade.
const SHADES: [u64; 2] = [!LIGHT, LIGHT];

/// The rows of every view: White's, Black's from the fifth number on. Each has
/// that of the pieces while the view keeps the shades of the squares, that of the
/// pieces when it turns them round, and that of the pawns.
#[derive(Clone, Copy)]
#[repr(align(16))]
pub struct Material([u16; 8]);

/// The place of the pawns' row among a view's numbers.
const PAWNS: usize = 2;

/// What the row numbers lose when a man goes that counts: by its colour, its type
/// and the shade of its square.
static LOSS: [[[Material; 2]; 6]; 2] = {
    let mut t = [[[Material([0; 8]); 2]; 6]; 2];
    let mut i = 0;
    while i < 2 * 6 * 2 * 2 {
        let (colour, kind, light, view) = (i / 24, i / 4 % 6, i / 2 % 2, i % 2);
        // In a side's kind of pieces, for a view that keeps the shades and one
        // that does not.
        let of_kind = match kind {
            KNIGHT => [24, 24],
            BISHOP => if light == 1 { [6, 12] } else { [12, 6] },
            ROOK => [2, 2],
            QUEEN => [1, 1],
            _ => [0, 0],
        };
        let own = colour == view;
        let times = if own { KINDS as u16 } else { 1 };
        let pawns = if kind != PAWN { 0 } else if own { 9 } else { 1 };
        let row = &mut t[colour][kind][light].0;
        (row[4 * view], row[4 * view + 1], row[4 * view + PAWNS]) = (of_kind[0] * times, of_kind[1] * times, pawns);
        i += 1;
    }
    t
};

/// So many of a type count, of bishops on squares of one shade.
const MOST: [u32; 6] = [8, 2, 1, 2, 1, 1];

impl Material {
    pub fn of(pieces: &[u64; 6], colors: &[u64; 2]) -> Material {
        let [white, black] = [WHITE, BLACK].map(|side| {
            let many = |kind: usize, on: u64| (pieces[kind] & colors[side] & on).count_ones().min(MOST[kind]) as u16;
            let bishops = SHADES.map(|shade| many(BISHOP, shade));
            let kind = |light: usize| ((many(KNIGHT, !0) * 4 + bishops[light] + 2 * bishops[light ^ 1]) * 3 + many(ROOK, !0)) * 2 + many(QUEEN, !0);
            (kind(1), kind(0), many(PAWN, !0))
        });
        let view = |own: (u16, u16, u16), other: (u16, u16, u16)| {
            let kinds = KINDS as u16;
            [own.0 * kinds + other.0, own.1 * kinds + other.1, kinds * kinds + own.2 * 9 + other.2, 0]
        };
        let ([a, b, c, d], [e, f, g, h]) = (view(white, black), view(black, white));
        Material([a, b, c, d, e, f, g, h])
    }

    /// The material without the man `piece` that was taken on `sq` from the board
    /// with these `pieces` and `colors`; and whether that changes a row of a view.
    #[inline(always)]
    pub fn without(&self, pieces: &[u64; 6], colors: &[u64; 2], (piece, sq): (u8, u8)) -> (Material, bool) {
        let (kind, side) = (piece as usize % 6, piece as usize / 6 & 1);
        let light = (LIGHT >> (sq & 63) & 1) as usize;
        let on = if kind == BISHOP { SHADES[light] } else { !0 };
        let counts = (pieces[kind] & colors[side] & on).count_ones() <= MOST[kind];
        let loss = &LOSS[side][kind][light].0;
        let counted = (counts as u16).wrapping_neg();
        (Material(std::array::from_fn(|i| self.0[i].wrapping_sub(loss[i] & counted))), counts)
    }

    /// The row for the side `persp` with view orientation `flip`, of the pawns or of
    /// the pieces.
    #[inline(always)]
    pub fn row(&self, persp: usize, flip: usize, pawns: bool) -> usize {
        // Flipping the ranks turns light into dark, mirroring the files does it again.
        let turned = (persp ^ flip) & 1;
        self.0[(persp & 1) * 4 + if pawns { PAWNS } else { turned }] as usize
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
                let of = Material::of(&pos.pieces, &pos.colors);
                let rows = [false, true].map(|pawns| of.row(persp, persp * 56 ^ mirror, pawns));
                assert_eq!(rows, plain(&pos, persp, mirror != 0), "view {persp}, mirror {mirror} of {}", pos.fen());
                assert!(rows.iter().all(|&row| asked[kind][row]), "{}", pos.fen());
            }
        }
        assert!(seen.iter().all(|&n| n > 100), "{seen:?}");
    }
}
