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
    let targets = occ & !pos.pieces[KING];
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

/// The feature of a threat for the side `persp`, whose view is oriented by
/// `flip` (see nnue::View), or None for the second of a mutual pair.
#[inline(always)]
pub fn feature(persp: usize, flip: usize, k: u32) -> Option<usize> {
    let k = k as usize;
    let (from, to) = (((k >> 14) & 63) ^ flip, ((k >> 8) & 63) ^ flip);
    let (attacker, target) = ((k >> 4) & 15, k & 15);
    let a = ((attacker / 6) ^ persp) * 6 + attacker % 6;
    let v = ((target / 6) ^ persp) * 5 + target % 6;
    let pair = a * 10 + v;
    debug_assert!(a < 12 && v < 10 && target % 6 != KING);
    unsafe {
        if *MUTUAL.get_unchecked(pair) && from > to {
            return None;
        }
        let kd = kind(a);
        let pattern = *PATTERN.get_unchecked(kd).get_unchecked(from);
        debug_assert!(pattern & bit(to) != 0);
        Some(
            (*PAIR_BASE.get_unchecked(pair)
                + *BEFORE.get_unchecked(kd).get_unchecked(from)
                + (pattern & (bit(to) - 1)).count_ones()) as usize,
        )
    }
}

/// Keys in `new` but not in `old` go to `added`, the reverse to `removed`;
/// both lists must be in increasing order. Returns the two counts.
#[inline]
pub fn diff(old: &[u32], new: &[u32], added: &mut [u32; MAX_THREATS], removed: &mut [u32; MAX_THREATS]) -> (usize, usize) {
    let (mut i, mut j, mut na, mut nr) = (0, 0, 0, 0);
    while i < old.len() && j < new.len() {
        let (o, n) = (old[i], new[j]);
        if o == n {
            i += 1;
            j += 1;
        } else if o < n {
            removed[nr] = o;
            nr += 1;
            i += 1;
        } else {
            added[na] = n;
            na += 1;
            j += 1;
        }
    }
    for &o in &old[i..] {
        removed[nr] = o;
        nr += 1;
    }
    for &n in &new[j..] {
        added[na] = n;
        na += 1;
    }
    (na, nr)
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
                        if let Some(f) = feature(persp, flip, k) {
                            assert!(f < FEATURES);
                            assert!(seen.insert(f), "{fen}: feature {f} twice");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn diff_finds_symmetric_difference() {
        let old = [1, 3, 5, 7, 9];
        let new = [2, 3, 7, 8, 10, 11];
        let (mut a, mut r) = ([0u32; MAX_THREATS], [0u32; MAX_THREATS]);
        let (na, nr) = diff(&old, &new, &mut a, &mut r);
        assert_eq!(&a[..na], &[2, 8, 10, 11]);
        assert_eq!(&r[..nr], &[1, 5, 9]);
    }
}
