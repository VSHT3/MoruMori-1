//! Which quiet moves leave a piece of ours hanging for nothing. Built from the attack
//! maps that a node has anyway, and only when the first late move asks.
//!
//! A piece of ours hangs if something cheaper attacks it, or if it is attacked and
//! guarded by nothing. No pawns, no king.

use crate::attacks::*;
use crate::position::Position;
use crate::search::Danger;
use crate::types::*;

/// Few moves touch any of it: a bit or two sends the others on their way, and what
/// else the question needs is worked out for the move that asks it.
pub struct Hanging {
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

impl Hanging {
    #[inline(never)]
    pub fn new(pos: &Position, danger: &Danger) -> Hanging {
        let (us, occ) = (pos.stm, pos.occ());
        let (ours, theirs) = (pos.colors[us], pos.colors[us ^ 1]);
        let attacked = ours & danger.by_any;
        let mut h = Hanging { stirs: attacked, hung: 0, lean: 0, posts: 0, cures: [!0; 6] };
        let mut men = attacked & !(pos.pieces[PAWN] | pos.pieces[KING]);
        while men != 0 {
            let sq = pop_lsb(&mut men);
            let near = pos.attackers_to(sq, occ);
            let (guards, foes) = (near & ours, near & theirs);
            let by_cheaper = danger.threatened >> sq & 1 != 0;
            if by_cheaper || guards == 0 {
                h.hung |= bit(sq);
                let sliders = pos.pieces[BISHOP] | pos.pieces[ROOK] | pos.pieces[QUEEN];
                let shut = if foes.is_power_of_two() && foes & sliders != 0 {
                    between(foes.trailing_zeros() as usize, sq)
                } else {
                    0
                };
                let guarding = if by_cheaper { [0; 6] } else { sources(us, sq, occ) };
                for (cure, from) in h.cures.iter_mut().zip(guarding) {
                    *cure &= shut | from;
                }
            } else if guards.is_power_of_two() {
                h.lean |= bit(sq);
                h.posts |= guards;
            }
        }
        h.stirs = if h.hung != 0 { !0 } else { attacked | h.posts };
        h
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

/// The piece attacks one of theirs that nothing guards, attacked none before, and
/// does not hang where it goes. (Their attacks reach their own men too: what they
/// do not reach is loose.)
#[inline(always)]
fn strikes(pos: &Position, danger: &Danger, pt: usize, mv: Move) -> bool {
    let loose = pos.colors[pos.stm ^ 1] & !danger.by_any & !(pos.pieces[PAWN] | pos.pieces[KING]);
    let hits = |sq: usize| reach(pos.stm, pt, sq, pos.occ()) & loose != 0;
    loose != 0 && pt != KING && hits(mv.to()) && !hits(mv.from()) && !falls(pos, danger, pt, mv)
}

/// The mover would hang where it goes. (Not asked of a king.)
#[inline(always)]
fn falls(pos: &Position, danger: &Danger, pt: usize, mv: Move) -> bool {
    let (from, to) = (bit(mv.from()), mv.to());
    danger.cheaper[pt] >> to & 1 != 0
        || danger.by_any >> to & 1 != 0 && pos.attackers_to(to, pos.occ() ^ from) & pos.colors[pos.stm] & !from == 0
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

    fn leaves(pos: &Position, mv: Move) -> bool {
        let danger = Danger::new(pos);
        Hanging::new(pos, &danger).leaves(pos, &danger, pos.piece_on(mv.from()) % 6, mv)
    }

    #[test]
    fn what_a_move_leaves_hanging() {
        crate::tests::init();
        for (fen, mv, hangs) in [
            // A pawn attacks the knight.
            ("4k3/8/8/8/6p1/5N2/8/4K2R w - - 0 1", "h1h2", true),
            ("4k3/8/8/8/6p1/5N2/8/4K2R w - - 0 1", "f3d4", false),
            // ... but the rook checks.
            ("4k3/8/8/8/6p1/5N2/8/4K2R w - - 0 1", "h1h8", false),
            // The bishop attacks a knight that nothing guards: guard it, or shut the line.
            ("4k3/6b1/8/8/4P3/2N5/8/1K2R3 w - - 0 1", "e1e3", false),
            ("4k3/6b1/8/8/4P3/2N5/8/1K2R3 w - - 0 1", "e4e5", false),
            ("4k3/6b1/8/8/4P3/2N5/8/1K2R3 w - - 0 1", "e1e2", true),
            // The rook is the only guard of the knight, and stays one on its rank.
            ("4k3/6b1/8/8/8/2NR4/8/4K3 w - - 0 1", "d3d2", true),
            ("4k3/6b1/8/8/8/2NR4/8/4K3 w - - 0 1", "d3f3", false),
            // The knight stands between their bishop and our queen.
            ("4k3/8/7b/8/8/4N3/8/2Q1K3 w - - 0 1", "e3c2", true),
            // Nothing of ours is attacked.
            ("4k3/7n/8/8/8/8/8/R3K3 w - - 0 1", "a1a7", false),
        ] {
            let pos = Position::from_fen(fen).unwrap();
            assert_eq!(leaves(&pos, pos.parse_move(mv).unwrap()), hangs, "{mv} in {fen}");
        }
    }

    /// Where the question says yes, a piece of ours hangs on the board after the move:
    /// over quiet moves of random games. Not always: one that goes while another hangs
    /// may guard that one from where it lands, and a guard that leaves may open the
    /// line of another.
    #[test]
    fn what_is_left_hangs() {
        let (mut found, mut wrong) = (0, 0);
        for pos in crate::slow::games(20_000, 77) {
            if pos.in_check() {
                continue;
            }
            for &mv in pos.legal_moves().as_slice() {
                if mv.is_noisy() || !leaves(&pos, mv) {
                    continue;
                }
                let mut next = pos;
                next.make(mv);
                let (us, occ) = (pos.stm, next.occ());
                let mut men = next.colors[us] & !(next.pieces[PAWN] | next.pieces[KING]);
                let mut hangs = false;
                while men != 0 {
                    let sq = pop_lsb(&mut men);
                    let near = next.attackers_to(sq, occ);
                    let foes = near & next.colors[us ^ 1];
                    hangs |= foes & cheaper_than(&next, sq) != 0 || foes != 0 && near & next.colors[us] == 0;
                }
                found += 1;
                wrong += !hangs as usize;
            }
        }
        assert!(found > 1000 && wrong * 50 < found, "{wrong} of {found}");
    }
}
