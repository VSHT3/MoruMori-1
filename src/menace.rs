//! What of ours stands attacked, and what a quiet move does about it. Built from
//! the attack maps a node has anyway, and only when the first late move asks.

use crate::attacks::*;
use crate::position::Position;
use crate::search::Danger;
use crate::types::*;

/// What hangs on either side, as maps that answer most questions about a quiet
/// move by one bit. A piece of ours hangs if something cheaper attacks it, or if it
/// is attacked and guarded by nothing. No pawns, no king.
pub struct Menace {
    pub hung: u64,
    /// Per type of man, the squares from which it guards or shields all that hangs.
    /// (A guard helps only against attackers that are not cheaper.)
    cures: [u64; 6],
    /// Per type of man, the squares from which it attacks a piece of theirs that
    /// nothing guards.
    strikes: [u64; 6],
    /// Men that alone guard an attacked piece of ours, and what each guards.
    posts: u64,
    wards: [(u64, u64); SLOTS],
    n_wards: usize,
}

const SLOTS: usize = 6;

// What a quiet move does (`Menace::deed`).
/// Leaves a piece of ours hanging, or takes its guard or its cover away, and
/// neither checks nor attacks anything for it.
pub const LEAVES: u8 = 1;
/// Something of ours hung, and after it nothing does.
pub const ANSWERS: u8 = 2;
/// Attacks a piece of theirs that nothing guards, and attacked none before.
pub const STRIKES: u8 = 4;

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

/// What hangs, alone: `hit` is what the opponent attacks, `threatened` our pieces
/// that something cheaper attacks (`Danger`).
#[inline(always)]
pub fn hangs(pos: &Position, hit: u64, threatened: u64) -> bool {
    let ours = pos.colors[pos.stm];
    let mut men = ours & hit & !(pos.pieces[PAWN] | pos.pieces[KING]);
    if threatened != 0 {
        return true;
    }
    while men != 0 {
        if pos.attackers_to(pop_lsb(&mut men), pos.occ()) & ours == 0 {
            return true;
        }
    }
    false
}

impl Menace {
    /// `hit` and `threatened` as for `hangs`.
    #[inline(never)]
    pub fn new(pos: &Position, hit: u64, threatened: u64) -> Menace {
        let (us, occ) = (pos.stm, pos.occ());
        let (ours, theirs) = (pos.colors[us], pos.colors[us ^ 1]);
        let plain = pos.pieces[PAWN] | pos.pieces[KING];
        let sliders = pos.pieces[BISHOP] | pos.pieces[ROOK] | pos.pieces[QUEEN];
        let mut m = Menace { hung: 0, cures: [!0; 6], strikes: [0; 6], posts: 0, wards: [(0, 0); SLOTS], n_wards: 0 };
        let mut men = ours & hit & !plain;
        while men != 0 {
            let sq = pop_lsb(&mut men);
            let near = pos.attackers_to(sq, occ);
            let (guards, foes) = (near & ours, near & theirs);
            let bitten = threatened >> sq & 1 != 0;
            if bitten || guards == 0 {
                m.hung |= bit(sq);
                let shut = if foes.is_power_of_two() && foes & sliders != 0 { between(foes.trailing_zeros() as usize, sq) } else { 0 };
                let guarding = if bitten { [0; 6] } else { sources(us, sq, occ) };
                for (cure, from) in m.cures.iter_mut().zip(guarding) {
                    *cure &= shut | from;
                }
            } else if guards.is_power_of_two() && m.n_wards < SLOTS {
                m.posts |= guards;
                m.wards[m.n_wards] = (guards, bit(sq));
                m.n_wards += 1;
            }
        }
        // (Their attacks reach their own men too: what they do not reach is loose.)
        let mut loose = theirs & !hit & !plain;
        while loose != 0 {
            for (strike, from) in m.strikes.iter_mut().zip(sources(us, pop_lsb(&mut loose), occ)) {
                *strike |= from;
            }
        }
        m.strikes[KING] = 0;
        m
    }

    /// The quiet move does nothing about a threat of either side: nothing hangs, its
    /// man neither guards alone nor stands attacked, and it attacks nothing loose.
    #[inline(always)]
    pub fn is_far(&self, pt: usize, mv: Move, hit: u64) -> bool {
        self.hung == 0 && (self.posts | hit) & bit(mv.from()) == 0 && self.strikes[pt] & bit(mv.to()) == 0
    }

    /// What the quiet move does: `LEAVES`, `ANSWERS`, `STRIKES`. `bitten` says
    /// that something cheaper attacks the mover on its new square, `dearer`
    /// that it attacks something dearer from there. Never in check.
    #[inline(always)]
    pub fn deed(&self, pos: &Position, pt: usize, mv: Move, hit: u64, bitten: bool, dearer: bool, checks: bool) -> u8 {
        let (from, to) = (bit(mv.from()), bit(mv.to()));
        let others = self.hung & !from;
        // (One that goes while another hangs does not cure both.)
        let left = others != 0 && (others != self.hung || self.cures[pt] & to == 0);
        let bares = (self.posts | hit) & from != 0 && self.bares(pos, pt, mv, hit);
        let strikes = self.strikes[pt] & to != 0 && self.strikes[pt] & from == 0;
        let answers = self.hung != 0 && !left && !bares;
        // The mover would hang where it goes.
        let falls = (strikes || answers)
            && pt != KING
            && (bitten || hit & to != 0 && pos.attackers_to(mv.to(), pos.occ() ^ from) & pos.colors[pos.stm] & !from == 0);
        let strikes = strikes && !falls;
        let vain = (left || bares) && !strikes && !dearer && !checks;
        vain as u8 * LEAVES | (answers && !falls) as u8 * ANSWERS | strikes as u8 * STRIKES
    }

    /// A capture that leaves another hung piece hanging (`LEAVES`), or after
    /// which none hangs any more (`ANSWERS`, the mover's own fate aside).
    #[inline(always)]
    pub fn capture(&self, pos: &Position, mv: Move) -> u8 {
        if self.hung == 0 {
            return 0;
        }
        let occ = pos.occ() ^ bit(mv.from());
        let foes = pos.colors[pos.stm ^ 1] & !bit(mv.to());
        let mut others = self.hung & !bit(mv.from());
        while others != 0 {
            if pos.attackers_to(pop_lsb(&mut others), occ) & foes != 0 {
                return LEAVES;
            }
        }
        ANSWERS
    }

    /// A move of a man that is attacked or guards, after which an attacked piece
    /// has lost its only guard, or a line is open on a piece that is dearer than
    /// the attacker or unguarded.
    #[inline(never)]
    fn bares(&self, pos: &Position, pt: usize, mv: Move, hit: u64) -> bool {
        let from = bit(mv.from());
        if self.posts & from != 0 {
            let there = reach(pos.stm, pt, mv.to(), pos.occ() ^ from);
            if self.wards[..self.n_wards].iter().any(|&(post, ward)| post == from && there & ward == 0) {
                return true;
            }
        }
        hit & from != 0 && opens(pos, mv)
    }
}

/// The same for the two questions alone that `f_h3_out` and `f_h3_answers` ask. Few
/// moves touch any of it: a bit or two sends the others on their way, and what else a
/// question needs is worked out for the move that asks it.
///
/// What hangs on our side. A piece of ours hangs if something cheaper attacks it,
/// or if it is attacked and guarded by nothing. No pawns, no king.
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
        let mut m = Hanging { stirs: ours & danger.by_any, hung: 0, lean: 0, posts: 0, cures: [!0; 6] };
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

    /// The short questions against the long one, over quiet moves of whole games.
    #[test]
    fn both_forms_agree() {
        for pos in crate::slow::games(20_000, 77) {
            if pos.in_check() {
                continue;
            }
            let d = Danger::new(&pos);
            let (long, short) = (Menace::new(&pos, d.by_any, d.threatened), Hanging::new(&pos, &d));
            let mut list = MoveList::new();
            pos.gen_moves(&mut list, false, true);
            for &mv in list.as_slice() {
                let (pt, to) = (pos.piece_on(mv.from()) % 6, mv.to());
                let bitten = d.cheaper[pt] >> to & 1 != 0;
                let deed = if long.is_far(pt, mv, d.by_any) {
                    0
                } else {
                    long.deed(&pos, pt, mv, d.by_any, bitten, d.attacks_dearer(pt, to), d.gives_check(pt, to))
                };
                assert_eq!(deed & LEAVES != 0, short.leaves(&pos, &d, pt, mv), "{} in {}", mv.to_uci(), pos.fen());
                assert_eq!(deed & ANSWERS != 0, short.answered(&pos, &d, pt, mv), "{} in {}", mv.to_uci(), pos.fen());
            }
        }
    }
}
