//! What of ours stands attacked, and what a quiet move does about it, for the
//! rules `f_h3_*`. Built from the attack maps a node has anyway, and only when
//! the first late move asks.

use crate::attacks::*;
use crate::position::Position;
use crate::types::*;

/// Pieces of ours that hang (attacked by something cheaper, or attacked and
/// guarded by nothing), and those that would if a guard left. No pawns, no king.
pub struct Menace {
    pub hung: u64,
    /// Per hung piece: its bit, the squares where a man in between shuts the
    /// only line of attack, and whether a guard would save it.
    each: [(u64, u64, bool); SLOTS],
    n: usize,
    /// The only guard of an attacked piece of ours, and that piece.
    wards: [(u64, u64); SLOTS],
    n_wards: usize,
    /// Men that alone guard an attacked piece of ours.
    posts: u64,
}

const SLOTS: usize = 6;

// What a quiet move does (`Menace::deed`).
/// Leaves a piece of ours hanging, or takes its guard or its cover away, and
/// neither checks nor attacks anything for it.
pub const LEAVES: u8 = 1;
/// Something of ours hung, and after it nothing does.
pub const ANSWERS: u8 = 2;
/// Attacks a piece of theirs that nothing guards, and did not before.
pub const STRIKES: u8 = 4;

/// The squares a man of side `c` attacks from `sq`, pawns included.
#[inline(always)]
fn reach(c: usize, pt: usize, sq: usize, occ: u64) -> u64 {
    if pt == PAWN { pawn_attacks(c, sq) } else { piece_attacks(pt, sq, occ) }
}

/// Men of both sides worth less than the piece on `sq`.
#[inline(always)]
fn cheaper_than(pos: &Position, sq: usize) -> u64 {
    match pos.piece_on(sq) % 6 {
        KNIGHT | BISHOP => pos.pieces[PAWN],
        ROOK => pos.pieces[PAWN] | pos.pieces[KNIGHT] | pos.pieces[BISHOP],
        QUEEN => !(pos.pieces[QUEEN] | pos.pieces[KING]),
        _ => 0,
    }
}

/// Which of `left`, pieces of the side not to move that something cheaper of
/// ours attacked before its last move, still stand so.
#[inline(always)]
pub fn prey(pos: &Position, left: u64) -> u64 {
    let mut left = left & pos.colors[pos.stm ^ 1];
    let mut still = 0;
    while left != 0 {
        let sq = pop_lsb(&mut left);
        if pos.attackers_to(sq, pos.occ()) & pos.colors[pos.stm] & cheaper_than(pos, sq) != 0 {
            still |= bit(sq);
        }
    }
    still
}

impl Menace {
    /// `hit` is what the opponent attacks, `threatened` our pieces that
    /// something cheaper attacks (`Danger`).
    #[inline(never)]
    pub fn new(pos: &Position, hit: u64, threatened: u64) -> Menace {
        let occ = pos.occ();
        let (ours, theirs) = (pos.colors[pos.stm], pos.colors[pos.stm ^ 1]);
        let sliders = pos.pieces[BISHOP] | pos.pieces[ROOK] | pos.pieces[QUEEN];
        let mut m = Menace { hung: 0, each: [(0, 0, false); SLOTS], n: 0, wards: [(0, 0); SLOTS], n_wards: 0, posts: 0 };
        let mut men = ours & hit & !(pos.pieces[PAWN] | pos.pieces[KING]);
        while men != 0 {
            let sq = pop_lsb(&mut men);
            let near = pos.attackers_to(sq, occ);
            let (guards, foes) = (near & ours, near & theirs);
            let bitten = threatened >> sq & 1 != 0;
            if bitten || guards == 0 {
                m.hung |= bit(sq);
                if m.n < SLOTS {
                    let shut = if foes.is_power_of_two() && foes & sliders != 0 { between(foes.trailing_zeros() as usize, sq) } else { 0 };
                    m.each[m.n] = (bit(sq), shut, !bitten);
                    m.n += 1;
                }
            } else if guards.is_power_of_two() && m.n_wards < SLOTS {
                m.posts |= guards;
                m.wards[m.n_wards] = (guards, bit(sq));
                m.n_wards += 1;
            }
        }
        m
    }

    /// What the quiet move does: `LEAVES`, `ANSWERS`, `STRIKES`. `bitten` says
    /// that something cheaper attacks the mover on its new square, `dearer`
    /// that it attacks something dearer from there. Never in check.
    #[inline(always)]
    pub fn deed(&self, pos: &Position, pt: usize, mv: Move, hit: u64, bitten: bool, dearer: bool, checks: bool) -> u8 {
        let from = bit(mv.from());
        let left = self.leaves(pos, pt, mv);
        let bares = self.bares(pos, pt, mv, hit);
        // The mover would hang where it goes.
        let falls = pt != KING
            && (bitten
                || hit >> mv.to() & 1 != 0
                    && pos.attackers_to(mv.to(), pos.occ() ^ from) & pos.colors[pos.stm] & !from == 0);
        let strikes = !falls && pt != KING && strikes_loose(pos, pt, mv);
        let mut deed = 0;
        if strikes {
            deed |= STRIKES;
        }
        if (left || bares) && !strikes && !dearer && !checks {
            deed |= LEAVES;
        }
        if self.hung != 0 && !left && !bares && !falls {
            deed |= ANSWERS;
        }
        deed
    }

    /// A capture that leaves another hung piece hanging (`LEAVES`), or after
    /// which none hangs any more (`ANSWERS`, the mover's own fate aside).
    #[inline(never)]
    pub fn capture(&self, pos: &Position, mv: Move) -> u8 {
        if self.hung == 0 {
            return 0;
        }
        let occ = pos.occ() ^ bit(mv.from());
        let foes = pos.colors[pos.stm ^ 1] & !bit(mv.to());
        let left = self.each[..self.n]
            .iter()
            .any(|&(piece, _, _)| piece != bit(mv.from()) && pos.attackers_to(piece.trailing_zeros() as usize, occ) & foes != 0);
        if left { LEAVES } else { ANSWERS }
    }

    /// A quiet move after which a hung piece still hangs: another one than the
    /// mover, neither guarded nor shielded by it.
    #[inline(always)]
    fn leaves(&self, pos: &Position, pt: usize, mv: Move) -> bool {
        let from = bit(mv.from());
        if self.hung & !from == 0 {
            return false;
        }
        let there = reach(pos.stm, pt, mv.to(), pos.occ() ^ from);
        self.each[..self.n]
            .iter()
            .any(|&(piece, shut, soft)| piece != from && shut >> mv.to() & 1 == 0 && !(soft && there & piece != 0))
    }

    /// A quiet move that leaves an attacked piece without its only guard, or
    /// opens a line on a piece that is dearer than the attacker or unguarded.
    #[inline(always)]
    fn bares(&self, pos: &Position, pt: usize, mv: Move, hit: u64) -> bool {
        let (us, from) = (pos.stm, bit(mv.from()));
        if self.posts & from != 0 {
            let there = reach(us, pt, mv.to(), pos.occ() ^ from);
            if self.wards[..self.n_wards].iter().any(|&(post, ward)| post == from && there & ward == 0) {
                return true;
            }
        }
        hit & from != 0 && opens(pos, mv)
    }
}

/// Whether the man that leaves `mv.from()` uncovers a piece of ours to a slider.
#[inline(never)]
fn opens(pos: &Position, mv: Move) -> bool {
    let (us, occ, from) = (pos.stm, pos.occ(), mv.from());
    let ours = pos.colors[us];
    let after = occ & !bit(from) | bit(mv.to());
    let sliders = pos.pieces[BISHOP] | pos.pieces[ROOK] | pos.pieces[QUEEN];
    let mut foes = pos.attackers_to(from, occ) & pos.colors[us ^ 1] & sliders;
    while foes != 0 {
        let s = pop_lsb(&mut foes);
        let pt = pos.piece_on(s) % 6;
        let new = piece_attacks(pt, s, after) & !piece_attacks(pt, s, occ) & line(s, from);
        let behind = new & ours & !(pos.pieces[PAWN] | pos.pieces[KING]) & !bit(from);
        if behind != 0 {
            let sq = behind.trailing_zeros() as usize;
            if cheaper_than(pos, sq) >> s & 1 != 0 || pos.attackers_to(sq, after) & ours & !bit(from) == 0 {
                return true;
            }
        }
    }
    false
}

/// A quiet move after which a piece of theirs that stood safe before the mover
/// is attacked by it and guarded by nothing. (`Danger::attacks_dearer` knows of
/// the dearer ones.)
#[inline(always)]
fn strikes_loose(pos: &Position, pt: usize, mv: Move) -> bool {
    let (us, from) = (pos.stm, bit(mv.from()));
    let occ = pos.occ() ^ from | bit(mv.to());
    let men = pos.colors[us ^ 1] & !(pos.pieces[PAWN] | pos.pieces[KING]);
    let mut new = reach(us, pt, mv.to(), occ) & men;
    if new == 0 {
        return false;
    }
    new &= !reach(us, pt, mv.from(), pos.occ());
    while new != 0 {
        if pos.attackers_to(pop_lsb(&mut new), occ) & pos.colors[us ^ 1] == 0 {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menace(pos: &Position) -> (Menace, u64) {
        let them = pos.stm ^ 1;
        let hit = pos.attacks_by(them);
        // Pawns are the only cheaper attackers in these positions.
        let mut bitten = 0;
        let mut pawns = pos.pieces[PAWN] & pos.colors[them];
        while pawns != 0 {
            bitten |= pawn_attacks(them, pop_lsb(&mut pawns));
        }
        (Menace::new(pos, hit, bitten & pos.colors[pos.stm] & !(pos.pieces[PAWN] | pos.pieces[KING])), hit)
    }

    #[test]
    fn deeds_are_told_apart() {
        crate::tests::init();
        let deed = |fen: &str, mv: &str| {
            let pos = Position::from_fen(fen).unwrap();
            let mv = pos.parse_move(mv).unwrap();
            let (menace, hit) = menace(&pos);
            menace.deed(&pos, pos.piece_on(mv.from()) % 6, mv, hit, false, false, false)
        };
        // A pawn attacks the knight.
        let bitten = "4k3/8/8/8/6p1/5N2/8/4K2R w - - 0 1";
        assert_eq!(deed(bitten, "h1h5"), LEAVES);
        assert_eq!(deed(bitten, "f3d4"), ANSWERS);
        // The bishop attacks a knight that nothing guards: guard it, or shut the line.
        let loose = "4k3/6b1/8/8/4P3/2N5/8/1K2R3 w - - 0 1";
        assert_eq!(deed(loose, "e1e3"), ANSWERS);
        assert_eq!(deed(loose, "e4e5"), ANSWERS);
        assert_eq!(deed(loose, "e1e2"), LEAVES);
        // The rook is the only guard of the knight, and stays one on its rank.
        let guarded = "4k3/6b1/8/8/8/2NR4/8/4K3 w - - 0 1";
        assert_eq!(deed(guarded, "d3d2"), LEAVES);
        assert_eq!(deed(guarded, "d3f3"), 0);
        // The knight stands between their bishop and our queen.
        assert_eq!(deed("4k3/8/7b/8/8/4N3/8/2Q1K3 w - - 0 1", "e3c2"), LEAVES);
        // A rook attacks a knight that nothing guards.
        assert_eq!(deed("4k3/7n/8/8/8/8/8/R3K3 w - - 0 1", "a1a7"), STRIKES);
    }

    #[test]
    fn prey_is_what_still_stands_attacked() {
        crate::tests::init();
        // Our pawn attacks the knight on f6, our knight guards nothing: the
        // queen on a8 is attacked by nothing.
        let pos = Position::from_fen("q3k3/8/5n2/4P3/8/8/8/4K3 w - - 0 1").unwrap();
        assert_eq!(prey(&pos, bit(45) | bit(56)), bit(45));
    }
}
