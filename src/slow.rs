//! The rules of chess a second time, for the tests: written to be plainly
//! right instead of fast, and in another way than `position.rs`, so that the
//! two share no mistake. A board is 64 squares, pieces walk over it step by
//! step, and a move is legal if nothing attacks the king after it.

use crate::position::*;
use crate::types::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    /// Piece codes as in `Position::board`.
    pub at: [u8; 64],
    pub stm: usize,
    pub rights: u8,
    pub ep: Option<usize>,
    pub halfmove: u8,
}

/// From, to, and what a pawn turns into there (`NO_PIECE`: nothing).
pub type Step = (usize, usize, u8);

pub fn step(pos: &Position, m: Move) -> Step {
    (m.from(), m.to(), if m.is_promo() { make_piece(pos.stm, m.promo_type()) } else { NO_PIECE })
}

/// The square so many files and ranks away, if it is on the board.
fn beside(sq: usize, (files, ranks): (i32, i32)) -> Option<usize> {
    let (f, r) = (file_of(sq) as i32 + files, rank_of(sq) as i32 + ranks);
    ((0..8).contains(&f) && (0..8).contains(&r)).then_some((r * 8 + f) as usize)
}

const AROUND: [(i32, i32); 8] = [(0, 1), (0, -1), (1, 0), (-1, 0), (1, 1), (1, -1), (-1, 1), (-1, -1)];
const LEAPS: [(i32, i32); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];

impl Board {
    /// The same position; its bitboards and its squares have to agree.
    pub fn of(pos: &Position) -> Board {
        for sq in 0..64 {
            for piece in 0..12 {
                let there = pos.pieces[piece % 6] & pos.colors[piece / 6] & bit(sq) != 0;
                assert_eq!(there, pos.board[sq] as usize == piece, "{} on {}", pos.fen(), square_name(sq));
            }
        }
        let ep = (pos.ep != NO_SQ).then_some(pos.ep as usize);
        Board { at: pos.board, stm: pos.stm, rights: pos.castling, ep, halfmove: pos.halfmove }
    }

    pub fn position(&self) -> Position {
        let mut fen = String::new();
        for rank in (0..8).rev() {
            for file in 0..8 {
                fen.push(b"PNBRQKpnbrqk1"[self.at[rank * 8 + file] as usize] as char);
            }
            fen.push(if rank > 0 { '/' } else { ' ' });
        }
        fen.push_str(["w ", "b "][self.stm]);
        let rights = [(WK, 'K'), (WQ, 'Q'), (BK, 'k'), (BQ, 'q')];
        fen.extend(rights.iter().filter(|r| self.rights & r.0 != 0).map(|r| r.1));
        if self.rights == 0 {
            fen.push('-');
        }
        fen += &format!(" {} {} 1", self.ep.map_or("-".into(), square_name), self.halfmove);
        Position::from_fen(&fen).unwrap()
    }

    /// The board seen from the other side: ranks and colours changed over.
    pub fn turned(&self) -> Board {
        let at = std::array::from_fn(|sq| match self.at[sq ^ 56] {
            NO_PIECE => NO_PIECE,
            piece => (piece + 6) % 12,
        });
        let rights = self.rights >> 2 | (self.rights & 3) << 2;
        Board { at, stm: self.stm ^ 1, rights, ep: self.ep.map(|sq| sq ^ 56), halfmove: self.halfmove }
    }

    /// Left and right changed over (no such board has castling rights).
    pub fn mirrored(&self) -> Board {
        let at = std::array::from_fn(|sq| self.at[sq ^ 7]);
        Board { at, rights: 0, ep: self.ep.map(|sq| sq ^ 7), ..*self }
    }

    fn is(&self, sq: usize, side: usize) -> bool {
        self.at[sq] as usize / 6 == side
    }

    /// The squares a piece on `from` attacks.
    pub fn reach(&self, piece: u8, from: usize) -> Vec<usize> {
        let ahead = if piece < 6 { 1 } else { -1 };
        let pawn = [(-1, ahead), (1, ahead)];
        let (ways, far): (&[(i32, i32)], bool) = match piece as usize % 6 {
            PAWN => (&pawn, false),
            KNIGHT => (&LEAPS, false),
            BISHOP => (&AROUND[4..], true),
            ROOK => (&AROUND[..4], true),
            QUEEN => (&AROUND, true),
            _ => (&AROUND, false),
        };
        let mut squares = Vec::new();
        for &way in ways {
            let mut at = from;
            while let Some(to) = beside(at, way) {
                squares.push(to);
                if !far || self.at[to] != NO_PIECE {
                    break;
                }
                at = to;
            }
        }
        squares
    }

    /// Where the pieces of `side` stand that attack `sq`.
    pub fn attackers(&self, sq: usize, side: usize) -> Vec<usize> {
        (0..64).filter(|&from| self.is(from, side) && self.reach(self.at[from], from).contains(&sq)).collect()
    }

    /// The board after a move, with the en passant square behind every pawn
    /// that went two steps.
    fn moved(&self, (from, to, becomes): Step) -> Board {
        let mut b = self.clone();
        let piece = self.at[from];
        let kind = piece as usize % 6;
        b.halfmove = if kind == PAWN || self.at[to] != NO_PIECE { 0 } else { self.halfmove + 1 };
        if kind == PAWN && self.ep == Some(to) {
            b.at[to ^ 8] = NO_PIECE;
        }
        b.at[from] = NO_PIECE;
        b.at[to] = if becomes == NO_PIECE { piece } else { becomes };
        if kind == KING && from.abs_diff(to) == 2 {
            let (corner, inside) = if to > from { (to + 1, to - 1) } else { (to - 2, to + 1) };
            b.at[inside] = std::mem::replace(&mut b.at[corner], NO_PIECE);
        }
        for (right, king, rook) in [(WK, 4, 7), (WQ, 4, 0), (BK, 60, 63), (BQ, 60, 56)] {
            if [king, rook].iter().any(|sq| [from, to].contains(sq)) {
                b.rights &= !right;
            }
        }
        b.ep = (kind == PAWN && from.abs_diff(to) == 16).then_some((from + to) / 2);
        b.stm ^= 1;
        b
    }

    /// The board after a move, with the en passant square only where a pawn
    /// may take on it.
    pub fn play(&self, step: Step) -> Board {
        let mut b = self.moved(step);
        b.ep = b.ep.filter(|&ep| b.moves().iter().any(|&(from, to, _)| to == ep && b.at[from] as usize % 6 == PAWN));
        b
    }

    /// Every legal move, sorted.
    pub fn moves(&self) -> Vec<Step> {
        let (us, them) = (self.stm, self.stm ^ 1);
        let mut found = Vec::new();
        for from in (0..64).filter(|&sq| self.is(sq, us)) {
            let piece = self.at[from];
            let mut squares = self.reach(piece, from);
            squares.retain(|&to| !self.is(to, us));
            if piece as usize % 6 == PAWN {
                squares.retain(|&to| self.is(to, them) || self.ep == Some(to));
                let (ahead, home) = if us == WHITE { (1, 1) } else { (-1, 6) };
                let steps = if rank_of(from) == home { 2 } else { 1 };
                squares.extend((1..=steps).map_while(|n| beside(from, (0, n * ahead)).filter(|&to| self.at[to] == NO_PIECE)));
            }
            for to in squares {
                if piece as usize % 6 == PAWN && [0, 7].contains(&rank_of(to)) {
                    found.extend((KNIGHT..=QUEEN).map(|pt| (from, to, make_piece(us, pt))));
                } else {
                    found.push((from, to, NO_PIECE));
                }
            }
        }
        found.retain(|&step| {
            let b = self.moved(step);
            let king = b.at.iter().position(|&p| p == make_piece(us, KING)).unwrap();
            b.attackers(king, them).is_empty()
        });
        let home = us * 56 + 4;
        for (right, empty, way) in [(WK, 5..7, [5, 6]), (WQ, 1..4, [3, 2])] {
            if self.rights & right << (2 * us) != 0
                && empty.into_iter().all(|f| self.at[us * 56 + f] == NO_PIECE)
                && [4, way[0], way[1]].iter().all(|f| self.attackers(us * 56 + f, them).is_empty())
            {
                found.push((home, us * 56 + way[1], NO_PIECE));
            }
        }
        found.sort();
        found
    }
}

/// Positions of random games, from the start and from boards on which
/// castling, promotions and en passant are near. Such moves are played more
/// often than chance would have them.
pub fn games(count: usize, seed: u64) -> Vec<Position> {
    crate::tests::init();
    let mut random = seed;
    let mut below = |n: usize| {
        random = random.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        (random >> 33) as usize % n
    };
    let mut found = Vec::new();
    loop {
        for start in [
            START_FEN,
            "r3k2r/1pp2p1p/2n1b1p1/p2pP3/3P2P1/1BN4P/PP3P2/R3K2R w KQkq - 0 1",
            "1n2k2r/P1P3P1/8/2p2p2/2P2P2/8/1p2p1p1/R3K1N1 w Qk - 0 1",
            "8/3k1p1p/p7/1p2p1P1/1P2P1p1/8/P1P2P1P/3K4 w - - 0 1",
        ] {
            let mut pos = Position::from_fen(start).unwrap();
            for _ in 0..100 {
                found.push(pos);
                if found.len() == count {
                    return found;
                }
                let legal = pos.legal_moves();
                let rare: Vec<Move> =
                    legal.as_slice().iter().copied().filter(|m| m.is_castle() || m.is_promo() || m.is_en_passant()).collect();
                let choice = if !rare.is_empty() && below(2) == 0 { &rare[..] } else { legal.as_slice() };
                if choice.is_empty() || pos.halfmove >= 100 {
                    break;
                }
                pos.make(choice[below(choice.len())]);
            }
        }
    }
}

/// The generator finds the moves the slow rules allow, and `make` leaves the
/// board, rights, en passant square and counter that they leave.
#[test]
fn rules_agree() {
    let mut special = [0; 3];
    for pos in games(4000, 1) {
        let slow = Board::of(&pos);
        let legal = pos.legal_moves();
        let mut steps: Vec<Step> = legal.as_slice().iter().map(|&m| step(&pos, m)).collect();
        steps.sort();
        assert_eq!(steps, slow.moves(), "{}", pos.fen());
        for &m in legal.as_slice() {
            let mut next = pos;
            next.make(m);
            assert_eq!(Board::of(&next), slow.play(step(&pos, m)), "{} in {}", m.to_uci(), pos.fen());
            special[0] += m.is_castle() as usize;
            special[1] += m.is_en_passant() as usize;
            special[2] += m.is_promo() as usize;
        }
    }
    assert!(special.iter().all(|&n| n > 10), "castling, en passant, promotions: {special:?}");
}

/// Neither evaluation cares which side is called White, nor the network
/// which side of the board is the left, but for castling: a mirrored board has
/// no rights, which a network may see.
#[test]
fn evaluations_are_symmetric() {
    use crate::{eval, nnue};
    let net = nnue::random_network(77);
    for pos in games(1000, 3) {
        let turned = Board::of(&pos).turned().position();
        assert_eq!(eval::evaluate(&pos), eval::evaluate(&turned), "{}", pos.fen());
        assert_eq!(eval::mating_a_lone_king(&pos), eval::mating_a_lone_king(&turned), "{}", pos.fen());
        assert_eq!(eval::castling(&pos), eval::castling(&turned), "{}", pos.fen());
        let value = nnue::evaluate_fresh(&net, &pos);
        assert_eq!(value, nnue::evaluate_fresh(&net, &turned), "turned: {}", pos.fen());
        let mirrored = Board::of(&pos).mirrored().position();
        let value = nnue::evaluate_fresh(&net, &Board { rights: 0, ..Board::of(&pos) }.position());
        assert_eq!(value, nnue::evaluate_fresh(&net, &mirrored), "mirrored: {}", pos.fen());
    }
}

/// Each of the partial hashes changes exactly when a piece it stands for
/// moves, comes or goes.
#[test]
fn partial_hashes_follow_their_pieces() {
    for pos in games(1500, 4) {
        for &m in pos.legal_moves().as_slice() {
            let mut next = pos;
            next.make(m);
            let changed = |of: &dyn Fn(usize) -> bool| {
                (0..64).any(|sq| {
                    let (a, b) = (pos.board[sq], next.board[sq]);
                    a != b && [a, b].iter().any(|&p| p != NO_PIECE && of(p as usize))
                })
            };
            let at = |name: &str| format!("{name}: {} in {}", m.to_uci(), pos.fen());
            assert_eq!(pos.pawn_hash != next.pawn_hash, changed(&|p| p % 6 == PAWN), "{}", at("pawns"));
            let minor = |p: usize| [KNIGHT, BISHOP, KING].contains(&(p % 6));
            assert_eq!(pos.minor_hash != next.minor_hash, changed(&minor), "{}", at("minor pieces"));
            for side in [WHITE, BLACK] {
                let pieces = |p: usize| p % 6 != PAWN && p / 6 == side;
                assert_eq!(pos.nonpawn_hash[side] != next.nonpawn_hash[side], changed(&pieces), "{}", at("pieces"));
            }
        }
    }
}
