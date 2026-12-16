//! What the side to move can win at once: picks the network's output head.

use crate::attacks::*;
use crate::position::Position;
use crate::types::*;

/// The most valuable enemy piece the side to move can win by a capture that
/// is good at first sight: 0 none, 1 a pawn, 2 a minor piece, 3 a rook, 4 a
/// queen. A piece counts if something cheaper attacks it, or if it is
/// attacked and nothing defends it. The defenders are only worked out when
/// an attacked piece is not already counted by the first rule.
pub fn mine(pos: &Position) -> u8 {
    let occ = pos.occ();
    let us = pos.stm;
    let me = pos.colors[us];
    let en = pos.colors[us ^ 1] & !pos.pieces[KING];
    const A: u64 = 0x0101_0101_0101_0101;
    const H: u64 = A << 7;
    let p = pos.pieces[PAWN] & me;
    let by_pawn = if us == WHITE {
        ((p & !A) << 7) | ((p & !H) << 9)
    } else {
        ((p & !H) >> 7) | ((p & !A) >> 9)
    };
    let mut by_minor = by_pawn;
    let mut b = pos.pieces[KNIGHT] & me;
    while b != 0 {
        by_minor |= knight_attacks(pop_lsb(&mut b));
    }
    let mut b = pos.pieces[BISHOP] & me;
    while b != 0 {
        by_minor |= bishop_attacks(pop_lsb(&mut b), occ);
    }
    let mut by_rook = by_minor;
    let mut b = pos.pieces[ROOK] & me;
    while b != 0 {
        by_rook |= rook_attacks(pop_lsb(&mut b), occ);
    }
    let mut all = by_rook | king_attacks(pos.king_sq(us));
    let mut b = pos.pieces[QUEEN] & me;
    while b != 0 {
        all |= queen_attacks(pop_lsb(&mut b), occ);
    }
    let queens = pos.pieces[QUEEN] & en;
    let rooks = pos.pieces[ROOK] & en;
    let minors = (pos.pieces[KNIGHT] | pos.pieces[BISHOP]) & en;
    let mut win = (by_pawn & minors) | (by_minor & rooks) | (by_rook & queens);
    let loose = all & en & !win;
    if loose != 0 {
        win |= loose & !pos.attacks_by(us ^ 1);
    }
    if win & queens != 0 {
        4
    } else if win & rooks != 0 {
        3
    } else if win & minors != 0 {
        2
    } else {
        (win != 0) as u8
    }
}
