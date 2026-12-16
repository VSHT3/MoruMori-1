//! Threat features: which piece attacks or defends which.
//!
//! A threat is a pair of pieces where the second stands on a square the
//! first attacks: (attacker, its square, target, its square). Kings are never
//! targets (a king cannot be taken, and the side to move is never in check
//! in the training data), every piece type can be an attacker. A slider's
//! threat stops at the first piece on each line, so a position has at most
//! eight threats per piece and 256 in all.
//!
//! As network inputs the threats are seen from each side like the pieces
//! are (flipped for Black, mirrored when that side's king is on files e-h)
//! but without king buckets. A feature is numbered by the pair of piece
//! kinds as the viewer sees them (own or the opponent's, 12 attackers times
//! 10 targets), the attacker's square, and which of the squares it could
//! attack on an empty board the target stands on, which keeps the numbering
//! dense: 75,040 features. Two pieces of the same type that attack each
//! other (two rooks on a file, a white and a black pawn) would give two
//! features that are always on together; only the one whose attacker stands
//! on the lower square counts. `docs/threat-inputs.md` has the reasoning.
//!
//! `train/train.py` computes the same numbers on the GPU (`ThreatTables`).
//! The two must agree exactly; the trainer checks the engine against them.

use crate::attacks::*;
use crate::position::Position;
use crate::types::*;

/// At most eight threats per piece (one per line for a queen, eight squares
/// for a knight or king) and 32 pieces.
pub const MAX_THREATS: usize = 256;

/// Input set 2 leaves out threats on pawns, the most frequently changing
/// half of them.
const PAWN_TARGETS: bool = crate::nnue::THREAT_SET != 2;

/// Which empty-board attack pattern an attacker uses, as the viewer sees it:
/// 0 own pawn (attacks up the board), 1 opponent pawn (down), 2-6 knight,
/// bishop, rook, queen, king of either side.
const fn kind(attacker: usize) -> usize {
    if attacker % 6 == PAWN { attacker / 6 } else { attacker % 6 + 1 }
}

const fn steps(sq: usize, deltas: &[(i32, i32)], slide: bool) -> u64 {
    let (f, r) = ((sq & 7) as i32, (sq >> 3) as i32);
    let mut set = 0u64;
    let mut i = 0;
    while i < deltas.len() {
        let (mut nf, mut nr) = (f + deltas[i].0, r + deltas[i].1);
        while nf >= 0 && nf < 8 && nr >= 0 && nr < 8 {
            set |= 1u64 << (nr * 8 + nf);
            if !slide {
                break;
            }
            nf += deltas[i].0;
            nr += deltas[i].1;
        }
        i += 1;
    }
    set
}

/// Empty-board attacks of each kind from each square. Pawns never stand on
/// the first or last rank, so those squares attack nothing.
const PATTERN: [[u64; 64]; 7] = {
    const KNIGHT: [(i32, i32); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];
    const DIAG: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
    const ORTHO: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    const ALL: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
    let mut t = [[0u64; 64]; 7];
    let mut sq = 0;
    while sq < 64 {
        if sq >= 8 && sq < 56 {
            t[0][sq] = steps(sq, &[(-1, 1), (1, 1)], false);
            t[1][sq] = steps(sq, &[(-1, -1), (1, -1)], false);
        }
        t[2][sq] = steps(sq, &KNIGHT, false);
        t[3][sq] = steps(sq, &DIAG, true);
        t[4][sq] = steps(sq, &ORTHO, true);
        t[5][sq] = steps(sq, &ALL, true);
        t[6][sq] = steps(sq, &ALL, false);
        sq += 1;
    }
    t
};

/// Number of pattern squares on the squares before each square, per kind,
/// and in the last slot the kind's total.
const BEFORE: [[u32; 65]; 7] = {
    let mut t = [[0u32; 65]; 7];
    let mut k = 0;
    while k < 7 {
        let mut sq = 0;
        while sq < 64 {
            t[k][sq + 1] = t[k][sq] + PATTERN[k][sq].count_ones();
            sq += 1;
        }
        k += 1;
    }
    t
};

/// First feature of each (attacker, target) pair as the viewer sees them:
/// attacker 0-5 own pawn..king, 6-11 the opponent's; target 0-4 own pawn..
/// queen, 5-9 the opponent's. The last entry is the number of features.
const PAIR_BASE: [u32; 121] = {
    let mut t = [0u32; 121];
    let mut a = 0;
    while a < 12 {
        let mut v = 0;
        while v < 10 {
            t[a * 10 + v + 1] = t[a * 10 + v] + BEFORE[kind(a)][64];
            v += 1;
        }
        a += 1;
    }
    t
};

pub const FEATURES: usize = PAIR_BASE[120] as usize;
const _: () = assert!(FEATURES == 75_040);

/// Whether the reverse of an (attacker, target) pair is the same pair: two
/// pieces of one type attack each other, except two pawns of the same side.
const MUTUAL: [bool; 120] = {
    let mut t = [false; 120];
    let mut a = 0;
    while a < 12 {
        let mut v = 0;
        while v < 10 {
            let (a_side, a_type, v_side, v_type) = (a / 6, a % 6, v / 5, v % 5);
            t[a * 10 + v] = a_type == v_type && (a_side != v_side || a_type != PAWN);
            v += 1;
        }
        a += 1;
    }
    t
};

/// A threat as found on the board: attacker's square, target's square,
/// attacker's and target's piece codes, packed so that the threats of a
/// position listed by attacker square, then target square, are in
/// increasing order.
#[inline(always)]
const fn key(from: usize, to: usize, attacker: usize, target: usize) -> u32 {
    ((from << 14) | (to << 8) | (attacker << 4) | target) as u32
}

/// All threats of `pos`, in increasing order of key.
#[inline]
pub fn list(pos: &Position, out: &mut [u32; MAX_THREATS]) -> usize {
    let occ = pos.occ();
    let targets = occ & !pos.pieces[KING] & if PAWN_TARGETS { !0 } else { !pos.pieces[PAWN] };
    let mut n = 0;
    let mut pieces = occ;
    while pieces != 0 {
        let from = pop_lsb(&mut pieces);
        let piece = pos.board[from] as usize;
        let pt = piece % 6;
        let mut att = if pt == PAWN { pawn_attacks(piece / 6, from) } else { piece_attacks(pt, from, occ) } & targets;
        while att != 0 {
            let to = pop_lsb(&mut att);
            // At most 8 per piece and 32 pieces: n stays below MAX_THREATS.
            unsafe { *out.get_unchecked_mut(n) = key(from, to, piece, pos.board[to] as usize) };
            n += 1;
        }
    }
    n
}

/// For each view and pair of piece codes (attacker << 4 | target): the pair's
/// first feature (bits 0-23), the attacker's pattern kind (bits 24-27), and
/// in bit 31 whether the pair is mutual.
const PAIRS: [[u32; 256]; 2] = {
    let mut t = [[0u32; 256]; 2];
    let mut persp = 0;
    while persp < 2 {
        let mut attacker = 0;
        while attacker < 12 {
            let mut target = 0;
            while target < 12 {
                if target % 6 != KING {
                    let a = ((attacker / 6) ^ persp) * 6 + attacker % 6;
                    let v = ((target / 6) ^ persp) * 5 + target % 6;
                    let pair = a * 10 + v;
                    t[persp][attacker << 4 | target] =
                        PAIR_BASE[pair] | (kind(a) as u32) << 24 | (MUTUAL[pair] as u32) << 31;
                }
                target += 1;
            }
            attacker += 1;
        }
        persp += 1;
    }
    t
};

/// The feature of a threat for the side `persp`, whose view is oriented by
/// `flip` (see nnue::View), and whether it counts: of a mutual pair only the
/// threat from the lower square does.
#[inline(always)]
pub fn feature(persp: usize, flip: usize, k: u32) -> (usize, bool) {
    let k = k as usize;
    let (from, to) = (((k >> 14) & 63) ^ flip, ((k >> 8) & 63) ^ flip);
    unsafe {
        let p = *PAIRS.get_unchecked(persp).get_unchecked(k & 255);
        let kd = (p >> 24 & 15) as usize;
        let pattern = *PATTERN.get_unchecked(kd).get_unchecked(from);
        debug_assert!(pattern & bit(to) != 0 && (k & 15) % 6 != KING);
        let f = (p & 0xFF_FFFF) + *BEFORE.get_unchecked(kd).get_unchecked(from) + (pattern & (bit(to) - 1)).count_ones();
        (f as usize, p >> 31 == 0 || from < to)
    }
}

/// Flag of a threat that a move creates, in `deltas`; without it the move
/// ends the threat.
pub const ADDED: u32 = 1 << 31;

/// At most 38 threats change when one piece appears or disappears (8 of its
/// own, 22 on it from pawns, knights, kings and sliders, 8 of sliders seeing
/// through its square), and castling is four such changes.
pub const MAX_DELTAS: usize = 160;

/// The pieces of a board as `deltas` needs them while it takes a move apart.
struct Board {
    board: [u8; 64],
    occ: u64,
    kings: u64,
    knights: u64,
    pawns: [u64; 2],
    /// Bishops and queens; rooks and queens.
    diagonal: u64,
    straight: u64,
}

impl Board {
    #[inline(always)]
    fn toggle_bits(&mut self, piece: usize, sq: usize) {
        let b = bit(sq);
        self.occ ^= b;
        match piece % 6 {
            PAWN => self.pawns[piece / 6] ^= b,
            KNIGHT => self.knights ^= b,
            BISHOP => self.diagonal ^= b,
            ROOK => self.straight ^= b,
            QUEEN => {
                self.diagonal ^= b;
                self.straight ^= b
            }
            _ => self.kings ^= b,
        }
    }

    /// Threats that change when `piece` appears on the empty square `sq`
    /// (`added`) or disappears from it.
    #[inline(always)]
    fn toggle(&mut self, piece: usize, sq: usize, added: bool, out: &mut [u32; MAX_DELTAS], n: &mut usize) {
        if !added {
            self.toggle_bits(piece, sq);
            self.board[sq] = NO_PIECE;
        }
        // From here on the board is the one without the piece.
        let occ = self.occ;
        let targets = occ & !self.kings & if PAWN_TARGETS { !0 } else { !(self.pawns[WHITE] | self.pawns[BLACK]) };
        let sign = if added { ADDED } else { 0 };
        let mut push = |k: u32| {
            debug_assert!(*n < MAX_DELTAS);
            unsafe { *out.get_unchecked_mut(*n) = k };
            *n += 1;
        };
        let pt = piece % 6;
        let mut own = if pt == PAWN { pawn_attacks(piece / 6, sq) } else { piece_attacks(pt, sq, occ) } & targets;
        while own != 0 {
            let to = pop_lsb(&mut own);
            push(key(sq, to, piece, self.board[to] as usize) | sign);
        }
        let straight_lines = rook_attacks(sq, occ);
        let diagonal_lines = bishop_attacks(sq, occ);
        let straight = straight_lines & self.straight;
        let diagonal = diagonal_lines & self.diagonal;
        if pt != KING && (PAWN_TARGETS || pt != PAWN) {
            let mut on = (pawn_attacks(BLACK, sq) & self.pawns[WHITE])
                | (pawn_attacks(WHITE, sq) & self.pawns[BLACK])
                | (knight_attacks(sq) & self.knights)
                | (king_attacks(sq) & self.kings)
                | straight
                | diagonal;
            while on != 0 {
                let from = pop_lsb(&mut on);
                push(key(from, sq, self.board[from] as usize, piece) | sign);
            }
        }
        // A slider that sees `sq` sees the next piece behind it only while
        // the square is empty.
        for (mut sliders, lines) in [(straight, straight_lines), (diagonal, diagonal_lines)] {
            while sliders != 0 {
                let from = pop_lsb(&mut sliders);
                let behind = lines & line(from, sq) & !between(from, sq) & !bit(from) & targets;
                if behind != 0 {
                    let to = lsb(behind);
                    push(key(from, to, self.board[from] as usize, self.board[to] as usize) | (sign ^ ADDED));
                }
            }
        }
        if added {
            self.toggle_bits(piece, sq);
            self.board[sq] = piece as u8;
        }
    }

    /// Threats that change when the piece on `sq` becomes `new` (a capture).
    #[inline(always)]
    fn replace(&mut self, new: usize, sq: usize, out: &mut [u32; MAX_DELTAS], n: &mut usize) {
        let old = self.board[sq] as usize;
        let occ = self.occ;
        let mut push = |k: u32| {
            debug_assert!(*n < MAX_DELTAS);
            unsafe { *out.get_unchecked_mut(*n) = k };
            *n += 1;
        };
        // Kings are never captured, so `old` is not one.
        let no_pawns = if PAWN_TARGETS { !0 } else { !(self.pawns[WHITE] | self.pawns[BLACK]) };
        let targets = occ & !self.kings & no_pawns;
        let mut own = if old % 6 == PAWN { pawn_attacks(old / 6, sq) } else { piece_attacks(old % 6, sq, occ) } & targets;
        while own != 0 {
            let to = pop_lsb(&mut own);
            push(key(sq, to, old, self.board[to] as usize));
        }
        let mut on = (pawn_attacks(BLACK, sq) & self.pawns[WHITE])
            | (pawn_attacks(WHITE, sq) & self.pawns[BLACK])
            | (knight_attacks(sq) & self.knights)
            | (king_attacks(sq) & self.kings)
            | (rook_attacks(sq, occ) & self.straight)
            | (bishop_attacks(sq, occ) & self.diagonal);
        while on != 0 {
            let from = pop_lsb(&mut on);
            let attacker = self.board[from] as usize;
            if PAWN_TARGETS || old % 6 != PAWN {
                push(key(from, sq, attacker, old));
            }
            if new % 6 != KING && (PAWN_TARGETS || new % 6 != PAWN) {
                push(key(from, sq, attacker, new) | ADDED);
            }
        }
        self.toggle_bits(old, sq);
        self.toggle_bits(new, sq);
        self.board[sq] = new as u8;
        let no_pawns = if PAWN_TARGETS { !0 } else { !(self.pawns[WHITE] | self.pawns[BLACK]) };
        let targets = self.occ & !self.kings & no_pawns;
        let mut own = if new % 6 == PAWN { pawn_attacks(new / 6, sq) } else { piece_attacks(new % 6, sq, occ) } & targets;
        while own != 0 {
            let to = pop_lsb(&mut own);
            push(key(sq, to, new, self.board[to] as usize) | ADDED);
        }
    }
}

/// The threats that `mv`, played in `prev`, creates (flagged `ADDED`) and
/// ends. A threat may appear once as created and once as ended; the two
/// cancel. Returns how many were written.
pub fn deltas(prev: &Position, mv: Move, out: &mut [u32; MAX_DELTAS]) -> usize {
    let p = &prev.pieces;
    let mut b = Board {
        board: prev.board,
        occ: prev.occ(),
        kings: p[KING],
        knights: p[KNIGHT],
        pawns: [p[PAWN] & prev.colors[WHITE], p[PAWN] & prev.colors[BLACK]],
        diagonal: p[BISHOP] | p[QUEEN],
        straight: p[ROOK] | p[QUEEN],
    };
    let mut n = 0;
    let us = prev.stm;
    let (from, to) = (mv.from(), mv.to());
    let piece = prev.board[from] as usize;
    let placed = if mv.is_promo() { make_piece(us, mv.promo_type()) as usize } else { piece };
    b.toggle(piece, from, false, out, &mut n);
    if mv.is_castle() {
        b.toggle(piece, to, true, out, &mut n);
        let (rook_from, rook_to) = if mv.flag() == KING_CASTLE { (to + 1, to - 1) } else { (to - 2, to + 1) };
        let rook = make_piece(us, ROOK) as usize;
        b.toggle(rook, rook_from, false, out, &mut n);
        b.toggle(rook, rook_to, true, out, &mut n);
    } else if mv.is_en_passant() {
        b.toggle(piece, to, true, out, &mut n);
        b.toggle(make_piece(us ^ 1, PAWN) as usize, to ^ 8, false, out, &mut n);
    } else if mv.is_capture() {
        b.replace(placed, to, out, &mut n);
    } else {
        b.toggle(placed, to, true, out, &mut n);
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every threat of a real position has a feature in range, and in each
    /// view two different threats never share a feature.
    #[test]
    fn features_are_distinct_and_in_range() {
        crate::attacks::init();
        let mut seen = std::collections::HashSet::new();
        for &(fen, ..) in crate::PERFT_SUITE {
            let pos = Position::from_fen(fen).unwrap();
            let mut keys = [0u32; MAX_THREATS];
            let n = list(&pos, &mut keys);
            assert!(keys[..n].windows(2).all(|w| w[0] < w[1]), "{fen}: threats out of order");
            for persp in [WHITE, BLACK] {
                for flip in [persp * 56, persp * 56 ^ 7] {
                    seen.clear();
                    for &k in &keys[..n] {
                        let (f, counts) = feature(persp, flip, k);
                        assert!(f < FEATURES);
                        if counts {
                            assert!(seen.insert(f), "{fen}: feature {f} twice");
                        }
                    }
                }
            }
        }
    }

    /// The threats of the board after a move are those before it with the
    /// move's changes applied, for every kind of move.
    #[test]
    fn deltas_match_lists() {
        crate::attacks::init();
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut counted = 0;
        for game in 0..400 {
            let mut pos = Position::from_fen(crate::PERFT_SUITE[game % crate::PERFT_SUITE.len()].0).unwrap();
            for _ in 0..120 {
                let legal = pos.legal_moves();
                if legal.len == 0 {
                    break;
                }
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let mv = legal.get(seed as usize % legal.len);
                let mut before = [0u32; MAX_THREATS];
                let n = list(&pos, &mut before);
                let mut set: std::collections::HashMap<u32, i32> = before[..n].iter().map(|&k| (k, 1)).collect();
                let mut d = [0u32; MAX_DELTAS];
                let m = deltas(&pos, mv, &mut d);
                for &k in &d[..m] {
                    *set.entry(k & !ADDED).or_insert(0) += if k & ADDED != 0 { 1 } else { -1 };
                }
                let fen = pos.fen();
                pos.make(mv);
                let mut after = [0u32; MAX_THREATS];
                let n = list(&pos, &mut after);
                let mut got: Vec<u32> = set.iter().filter(|&(_, &c)| c != 0).map(|(&k, &c)| {
                    assert_eq!(c, 1, "{fen} {}: threat {k:x} counted {c} times", mv.to_uci());
                    k
                }).collect();
                got.sort();
                assert_eq!(got, after[..n], "{fen} {}", mv.to_uci());
                counted += 1;
            }
        }
        assert!(counted > 20_000);
    }
}
