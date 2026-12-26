//! What of ours stands attacked, and what a quiet move does about it. Built from
//! the attack maps a node has anyway, and only when the first late move asks. Few
//! moves touch any of it: one test of a bit or two sends the others on their way,
//! and what else a question needs is worked out for the move that asks it.

use crate::attacks::*;
use crate::position::Position;
use crate::search::Danger;
use crate::types::*;

/// What hangs on our side. A piece of ours hangs if something cheaper attacks it,
/// or if it is attacked and guarded by nothing. No pawns, no king.
pub struct Menace {
    /// Men whose quiet moves can leave a piece hanging: where one hangs already all
    /// of them, else the attacked, which may give cover, and the only guards.
    stirs: u64,
    hung: u64,
    /// Attacked pieces of ours with a single guard, and those guards.
    lean: u64,
    posts: u64,
    /// Per type of man, the squares from which it guards or shields all that hangs.
    /// (A guard helps only against attackers that are not cheaper.)
    cures: [u64; 6],
}

/// The squares a man of side `c` attacks from `sq`, pawns included.
#[inline(always)]
fn reach(c: usize, pt: usize, sq: usize, occ: u64) -> u64 {
    if pt == PAWN { pawn_attacks(c, sq) } else { piece_attacks(pt, sq, occ) }
}

/// Per type of man of side `c`, the squares from which it hits `sq`.
#[inline(always)]
fn sources(c: usize, sq: usize, occ: u64) -> [u64; 6] {
    let (diagonal, straight) = (bishop_attacks(sq, occ), rook_attacks(sq, occ));
    [pawn_attacks(c ^ 1, sq), knight_attacks(sq), diagonal, straight, diagonal | straight, king_attacks(sq)]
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

impl Menace {
    #[inline(never)]
    pub fn new(pos: &Position, danger: &Danger) -> Menace {
        let (us, occ) = (pos.stm, pos.occ());
        let (ours, theirs) = (pos.colors[us], pos.colors[us ^ 1]);
        let mut m = Menace { stirs: ours & danger.by_any, hung: 0, lean: 0, posts: 0, cures: [!0; 6] };
        let mut men = m.stirs & !(pos.pieces[PAWN] | pos.pieces[KING]);
        while men != 0 {
            let sq = pop_lsb(&mut men);
            let near = pos.attackers_to(sq, occ);
            let (guards, foes) = (near & ours, near & theirs);
            let bitten = danger.threatened >> sq & 1 != 0;
            if bitten || guards == 0 {
                m.hung |= bit(sq);
                let sliders = pos.pieces[BISHOP] | pos.pieces[ROOK] | pos.pieces[QUEEN];
                let shut = if foes.is_power_of_two() && foes & sliders != 0 {
                    between(foes.trailing_zeros() as usize, sq)
                } else {
                    0
                };
                let guarding = if bitten { [0; 6] } else { sources(us, sq, occ) };
                for (cure, from) in m.cures.iter_mut().zip(guarding) {
                    *cure &= shut | from;
                }
            } else if guards.is_power_of_two() {
                m.lean |= bit(sq);
                m.posts |= guards;
            }
        }
        m.stirs = if m.hung != 0 { !0 } else { m.stirs | m.posts };
        m
    }

    /// The quiet move leaves a piece of ours hanging, or takes its guard or its
    /// cover away, and neither checks nor attacks anything for it. Never in check.
    #[inline(always)]
    pub fn leaves(&self, pos: &Position, danger: &Danger, pt: usize, mv: Move) -> bool {
        self.stirs >> mv.from() & 1 != 0 && self.leaves_any(pos, danger, pt, mv)
    }

    #[inline(never)]
    fn leaves_any(&self, pos: &Position, danger: &Danger, pt: usize, mv: Move) -> bool {
        !danger.gives_check(pt, mv.to())
            && !danger.attacks_dearer(pt, mv.to())
            && (self.stays(pt, mv) || self.bares(pos, danger, pt, mv))
            && !strikes(pos, danger, pt, mv)
    }

    /// Something of ours hung, and after the quiet move nothing does. Never in check.
    #[inline(always)]
    pub fn answered(&self, pos: &Position, danger: &Danger, pt: usize, mv: Move) -> bool {
        self.hung != 0 && !self.stays(pt, mv) && self.cures_all(pos, danger, pt, mv)
    }

    #[inline(never)]
    fn cures_all(&self, pos: &Position, danger: &Danger, pt: usize, mv: Move) -> bool {
        !falls(pos, danger, pt, mv) && !self.bares(pos, danger, pt, mv)
    }

    /// Something hangs still. (One that goes while another hangs does not cure
    /// both.)
    #[inline(always)]
    fn stays(&self, pt: usize, mv: Move) -> bool {
        let others = self.hung & !bit(mv.from());
        others != 0 && (others != self.hung || self.cures[pt] >> mv.to() & 1 == 0)
    }

    /// A move after which an attacked piece has lost its only guard, or a line is
    /// open on a piece that is dearer than the attacker or unguarded.
    #[inline(always)]
    fn bares(&self, pos: &Position, danger: &Danger, pt: usize, mv: Move) -> bool {
        let (from, occ) = (mv.from(), pos.occ());
        self.posts >> from & 1 != 0
            && self.lean & reach(pos.stm, pt, from, occ) & !reach(pos.stm, pt, mv.to(), occ ^ bit(from)) != 0
            || danger.by_any >> from & 1 != 0 && opens(pos, mv)
    }
}

/// The piece attacks one of theirs that nothing guards, attacked none before, and
/// does not hang where it goes. (Their attacks reach their own men too: what they
/// do not reach is loose.)
#[inline(always)]
fn strikes(pos: &Position, danger: &Danger, pt: usize, mv: Move) -> bool {
    let loose = pos.colors[pos.stm ^ 1] & !danger.by_any & !(pos.pieces[PAWN] | pos.pieces[KING]);
    let hits = |sq: usize| reach(pos.stm, pt, sq, pos.occ()) & loose != 0;
    loose != 0 && pt != KING && hits(mv.to()) && !hits(mv.from()) && !falls(pos, danger, pt, mv)
}

/// The mover would hang where it goes.
#[inline(always)]
fn falls(pos: &Position, danger: &Danger, pt: usize, mv: Move) -> bool {
    let (from, to) = (bit(mv.from()), mv.to());
    pt != KING
        && (danger.cheaper[pt] >> to & 1 != 0
            || danger.by_any >> to & 1 != 0
                && pos.attackers_to(to, pos.occ() ^ from) & pos.colors[pos.stm] & !from == 0)
}

/// Whether the man that leaves `mv.from()` uncovers a piece of ours to a slider.
#[inline(always)]
fn opens(pos: &Position, mv: Move) -> bool {
    let (us, occ, from) = (pos.stm, pos.occ(), mv.from());
    let (ours, theirs) = (pos.colors[us], pos.colors[us ^ 1]);
    let after = occ & !bit(from) | bit(mv.to());
    // Sliders that attack him, along lines of a kind on which he touches a piece of
    // ours: there is seldom one.
    let ward = ours & !(pos.pieces[PAWN] | pos.pieces[KING]);
    let touching = |lines: u64, kind: usize| {
        if lines & ward != 0 { lines & theirs & (pos.pieces[kind] | pos.pieces[QUEEN]) } else { 0 }
    };
    let mut foes = touching(bishop_attacks(from, occ), BISHOP) | touching(rook_attacks(from, occ), ROOK);
    while foes != 0 {
        let s = pop_lsb(&mut foes);
        let pt = pos.piece_on(s) % 6;
        let new = piece_attacks(pt, s, after) & !piece_attacks(pt, s, occ) & line(s, from);
        let behind = new & ward & !bit(from);
        if behind != 0 {
            let sq = behind.trailing_zeros() as usize;
            if cheaper_than(pos, sq) >> s & 1 != 0 || pos.attackers_to(sq, after) & ours & !bit(from) == 0 {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether the move leaves a piece hanging, and whether it answers a threat.
    fn deed(pos: &Position, mv: Move) -> (bool, bool) {
        let danger = Danger::new(pos);
        let menace = Menace::new(pos, &danger);
        let pt = pos.piece_on(mv.from()) % 6;
        (menace.leaves(pos, &danger, pt, mv), menace.answered(pos, &danger, pt, mv))
    }

    #[test]
    fn deeds_are_told_apart() {
        crate::tests::init();
        const LEAVES: (bool, bool) = (true, false);
        const ANSWERS: (bool, bool) = (false, true);
        const NEITHER: (bool, bool) = (false, false);
        let deed = |fen: &str, mv: &str| {
            let pos = Position::from_fen(fen).unwrap();
            deed(&pos, pos.parse_move(mv).unwrap())
        };
        // A pawn attacks the knight.
        let bitten = "4k3/8/8/8/6p1/5N2/8/4K2R w - - 0 1";
        assert_eq!(deed(bitten, "h1h6"), LEAVES);
        assert_eq!(deed(bitten, "f3d4"), ANSWERS);
        // (To where a pawn attacks it again; and with a check.)
        assert_eq!(deed("4k3/8/8/4p3/6p1/5N2/8/4K2R w - - 0 1", "f3d4"), NEITHER);
        assert_eq!(deed(bitten, "h1h8"), NEITHER);
        // The bishop attacks a knight that nothing guards: guard it, or shut the line.
        let loose = "4k3/6b1/8/8/4P3/2N5/8/1K2R3 w - - 0 1";
        assert_eq!(deed(loose, "e1e3"), ANSWERS);
        assert_eq!(deed(loose, "e4e5"), ANSWERS);
        assert_eq!(deed(loose, "e1e2"), LEAVES);
        // The rook is the only guard of the knight, and stays one on its rank.
        let guarded = "4k3/6b1/8/8/8/2NR4/8/4K3 w - - 0 1";
        assert_eq!(deed(guarded, "d3d2"), LEAVES);
        assert_eq!(deed(guarded, "d3f3"), NEITHER);
        // The knight stands between their bishop and our queen.
        assert_eq!(deed("4k3/8/7b/8/8/4N3/8/2Q1K3 w - - 0 1", "e3c2"), LEAVES);
        // The queen leaves the knight, but attacks a rook that nothing guards.
        assert_eq!(deed("4k3/8/r7/8/6p1/5N2/3Q4/4K3 w - - 0 1", "d2d3"), NEITHER);
    }
}
