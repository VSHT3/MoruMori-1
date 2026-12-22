//! Threat inputs, version 2 (`--features threats`; design in
//! `docs/threats-v2.md`).
//!
//! A threat is a pair of pieces where the second stands on a square the first
//! attacks: (attacker, its square, target, its square). Only a pruned set of
//! pairs are features: no king as attacker or target, pawns attack only
//! knights and rooks, bishops and rooks do not target queens. A slider sees
//! the first piece on each line only. Pawn-against-pawn relations belong to
//! a separate family (pawn pairs, not built here).
//!
//! The search records, at every move, only the raw changes of the threat set
//! (`Delta`: two pieces, two squares, added or removed), independent of any
//! view. A view turns them into feature indices (`index`) only when its
//! accumulator is actually brought up to date.
//!
//! Numbering, in a view (flipped for Black, mirrored when that side's king is
//! on files e-h): the attacker and target as the viewer sees them (own or the
//! opponent's), then the attacker's square, then the place of the target's
//! square among the squares the attacker would reach on an empty board.
//! Dense: 59,808 features. Two features that always fire together (two
//! pieces of one type attacking each other) count once: the one whose
//! attacker stands on the lower square of the view.

use crate::attacks::*;
use crate::position::Position;
use crate::types::*;

/// Number of threat features per view.
pub const FEATURES: usize = PAIR_BASE[10][10] as usize;
const _: () = assert!(FEATURES == 59_808);

/// Bit `target` of entry `attacker` (piece codes; `NO_PIECE` hits and is hit
/// by nothing): whether the pair is a feature.
const ELIGIBLE: [u16; 16] = {
    let mut t = [0u16; 16];
    let mut a = 0;
    while a < 12 {
        t[a] = (TARGETS[a % 6] as u16) * 0x41;
        a += 1;
    }
    t
};

/// For a piece type, all ones or zero per kind of reach and of piece, so that
/// `Board` needs no branch on the type: its own reach (pawn, knight, bishop,
/// rook, in this order; the queen has the last two), and which pieces beyond
/// knights and rooks it may hit (pawns and bishops, queens).
#[derive(Clone, Copy)]
#[repr(align(64))]
struct Masks {
    reach: [u64; 4],
    minor: u64,
    queen: u64,
    /// Pawns, and bishops and rooks, may hit this type.
    by_pawn: u64,
    by_slider: u64,
}

const MASKS: [Masks; 6] = {
    const fn on(b: bool) -> u64 {
        if b { !0 } else { 0 }
    }
    let mut t = [Masks { reach: [0; 4], minor: 0, queen: 0, by_pawn: 0, by_slider: 0 }; 6];
    let mut pt = 0;
    while pt < KING {
        t[pt] = Masks {
            reach: [on(pt == PAWN), on(pt == KNIGHT), on(pt == BISHOP || pt == QUEEN), on(pt == ROOK || pt == QUEEN)],
            minor: on(TARGETS[pt] >> BISHOP & 1 != 0),
            queen: on(TARGETS[pt] >> QUEEN & 1 != 0),
            by_pawn: on(TARGETS[PAWN] >> pt & 1 != 0),
            by_slider: on(TARGETS[BISHOP] >> pt & 1 != 0),
        };
        pt += 1;
    }
    t
};

/// More changes than one move can make. A step that adds or removes one
/// piece changes at most 8 of its own threats, 20 on it (4 pawns, 8 knights,
/// 8 sliders) and 8 seen through its square: 36. A capture in place changes
/// at most 2 x 8 + 2 x 20 = 56. En passant is three steps (108), castling
/// four of which two are king steps (8 each), so 108 is the most.
pub const MAX_DELTAS: usize = 112;

/// At most eight threats per piece and 32 pieces.
pub const MAX_ACTIVE: usize = 256;

/// Target types each attacker type may hit, as a bit set over piece types
/// (bit 0 pawn ... bit 4 queen; kings never).
const TARGETS: [u8; 6] = [
    1 << KNIGHT | 1 << ROOK,                                       // pawn
    1 << PAWN | 1 << KNIGHT | 1 << BISHOP | 1 << ROOK | 1 << QUEEN, // knight
    1 << PAWN | 1 << KNIGHT | 1 << BISHOP | 1 << ROOK,             // bishop
    1 << PAWN | 1 << KNIGHT | 1 << BISHOP | 1 << ROOK,             // rook
    1 << PAWN | 1 << KNIGHT | 1 << BISHOP | 1 << ROOK | 1 << QUEEN, // queen
    0,                                                             // king
];

#[cfg(test)]
fn eligible(attacker_type: usize, target_type: usize) -> bool {
    TARGETS[attacker_type] >> target_type & 1 != 0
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

/// Empty-board reach of each attacker kind from each square, in the view's
/// orientation: 0 own pawn (up the board), 1 opponent's pawn (down), 2
/// knight, 3 bishop, 4 rook, 5 queen. Pawns only from ranks 2-7.
const PATTERN: [[u64; 64]; 6] = {
    const KNIGHT_STEPS: [(i32, i32); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];
    const DIAG: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
    const ORTHO: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    const ALL: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
    let mut t = [[0u64; 64]; 6];
    let mut sq = 0;
    while sq < 64 {
        if sq >= 8 && sq < 56 {
            t[0][sq] = steps(sq, &[(-1, 1), (1, 1)], false);
            t[1][sq] = steps(sq, &[(-1, -1), (1, -1)], false);
        }
        t[2][sq] = steps(sq, &KNIGHT_STEPS, false);
        t[3][sq] = steps(sq, &DIAG, true);
        t[4][sq] = steps(sq, &ORTHO, true);
        t[5][sq] = steps(sq, &ALL, true);
        sq += 1;
    }
    t
};

/// Pattern squares of a kind on all squares before each square, and in the
/// last slot the kind's total (84, 84, 336, 560, 896, 1456).
const BEFORE: [[u16; 65]; 6] = {
    let mut t = [[0u16; 65]; 6];
    let mut k = 0;
    while k < 6 {
        let mut sq = 0;
        while sq < 64 {
            t[k][sq + 1] = t[k][sq] + PATTERN[k][sq].count_ones() as u16;
            sq += 1;
        }
        k += 1;
    }
    t
};

/// Attacker as the viewer sees it, 0-9: own pawn, knight, bishop, rook,
/// queen, then the opponent's. Its pattern kind.
const fn kind(a: usize) -> usize {
    if a % 5 == 0 { a / 5 } else { a % 5 + 1 }
}

/// First feature of each (attacker, target) pair as the viewer sees them
/// (both 0-9 as for `kind`); pairs that are not features keep the base of
/// the next one and are never used. `PAIR_BASE[10][10]` is the total.
/// Blocks are ordered by attacker, then target (own types, then the
/// opponent's, each in the order pawn..queen).
const PAIR_BASE: [[u32; 11]; 11] = {
    let mut t = [[0u32; 11]; 11];
    let mut next = 0u32;
    let mut a = 0;
    while a < 10 {
        let mut v = 0;
        while v < 10 {
            t[a][v] = next;
            if TARGETS[a % 5] >> (v % 5) & 1 != 0 {
                next += BEFORE[kind(a)][64] as u32;
            }
            v += 1;
        }
        a += 1;
    }
    t[10][10] = next;
    t
};

/// For each view and pair of piece codes (attacker << 4 | target, codes as
/// in `Position::board`): the pair's first feature (bits 0-23), the
/// attacker's pattern kind (bits 24-26), bit 30 whether the pair is a
/// feature at all, bit 31 whether it is mutual (same type both ways).
const PAIRS: [[u32; 256]; 2] = {
    let mut t = [[0u32; 256]; 2];
    let mut persp = 0;
    while persp < 2 {
        let mut attacker = 0;
        while attacker < 12 {
            let mut target = 0;
            while target < 12 {
                let (at, tt) = (attacker % 6, target % 6);
                if at != KING && tt != KING && TARGETS[at] >> tt & 1 != 0 {
                    let a = ((attacker / 6) ^ persp) * 5 + at;
                    let v = ((target / 6) ^ persp) * 5 + tt;
                    t[persp][attacker << 4 | target] =
                        PAIR_BASE[a][v] | (kind(a) as u32) << 24 | 1 << 30 | ((at == tt) as u32) << 31;
                }
                target += 1;
            }
            attacker += 1;
        }
        persp += 1;
    }
    t
};

/// One change of the threat set, the same for both views: attacker's square
/// (bits 0-5), target's square (bits 8-13), attacker and target piece codes
/// (bits 16-23, attacker << 4 | target), and in bit 31 whether the threat
/// appeared (1) or disappeared (0).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Delta(pub u32);

impl Delta {
    #[inline(always)]
    fn new(attacker: usize, from: usize, target: usize, to: usize, add: bool) -> Delta {
        Delta((from | to << 8 | (attacker << 4 | target) << 16) as u32 | (add as u32) << 31)
    }
    #[inline(always)]
    pub fn add(self) -> bool {
        self.0 >> 31 != 0
    }
    /// The threat itself, without the sign.
    #[cfg(test)]
    #[inline(always)]
    pub fn key(self) -> u32 {
        self.0 & 0x7FFF_FFFF
    }
}

/// Feature of a threat for the side `persp` with view orientation `flip`
/// (square XOR, as in `nnue::View`), and whether it counts: `false` for the
/// duplicate of a mutual pair in this orientation, whose index is a slot
/// that never fires (still in range, so a caller may skip it without a
/// branch).
#[inline(always)]
pub fn index(persp: usize, flip: usize, d: Delta) -> (usize, bool) {
    let raw = d.0 as usize;
    let pair = unsafe { *PAIRS.get_unchecked(persp).get_unchecked(raw >> 16 & 0xFF) };
    debug_assert!(pair >> 30 & 1 != 0, "not a feature: {d:?}");
    let (f, s) = ((raw & 63) ^ flip, (raw >> 8 & 63) ^ flip);
    let keep = pair >> 31 == 0 || f < s;
    let k = (pair >> 24 & 7) as usize;
    let before = unsafe { *BEFORE.get_unchecked(k).get_unchecked(f) } as usize;
    let pattern = unsafe { *PATTERN.get_unchecked(k).get_unchecked(f) };
    debug_assert!(pattern >> s & 1 != 0);
    ((pair & 0xFF_FFFF) as usize + before + (pattern & ((1u64 << s) - 1)).count_ones() as usize, keep)
}

/// Every threat of a board, as `f(attacker, from, target, to)`.
#[inline(always)]
fn for_each(pieces: &[u64; 6], colors: &[u64; 2], board: &[u8; 64], mut f: impl FnMut(usize, usize, usize, usize)) {
    let occ = colors[0] | colors[1];
    let nonking = occ & !pieces[KING];
    let by_type = [pieces[KNIGHT] | pieces[ROOK], nonking, nonking & !pieces[QUEEN], nonking & !pieces[QUEEN], nonking];
    for c in [WHITE, BLACK] {
        for pt in PAWN..KING {
            let mut bb = pieces[pt] & colors[c];
            while bb != 0 {
                let from = pop_lsb(&mut bb);
                let reach = if pt == PAWN { pawn_attacks(c, from) } else { piece_attacks(pt, from, occ) };
                let mut att = reach & by_type[pt];
                while att != 0 {
                    let to = pop_lsb(&mut att);
                    f(c * 6 + pt, from, board[to] as usize, to);
                }
            }
        }
    }
}

/// The active features of `pos` for the side `persp` with orientation
/// `flip`. Returns how many were written to `out`.
#[inline]
pub fn active(pos: &Position, persp: usize, flip: usize, out: &mut [u32; MAX_ACTIVE]) -> usize {
    let mut n = 0;
    for_each(&pos.pieces, &pos.colors, &pos.board, |a, from, t, to| {
        if let (i, true) = index(persp, flip, Delta::new(a, from, t, to, true)) {
            // At most 8 per piece and 32 pieces.
            unsafe { *out.get_unchecked_mut(n) = i as u32 };
            n += 1;
        }
    });
    n
}

/// The changes of the threat set made by one move.
#[derive(Clone, Copy)]
pub struct Deltas {
    pub n: usize,
    /// With room for what `extend` writes past the last change.
    pub list: [Delta; MAX_DELTAS + GROUP],
}

/// Changes are written this many at a time, however few there are.
const GROUP: usize = 4;

impl Deltas {
    pub const fn new() -> Deltas {
        Deltas { n: 0, list: [Delta(0); MAX_DELTAS + GROUP] }
    }

    #[inline(always)]
    pub fn as_slice(&self) -> &[Delta] {
        unsafe { self.list.get_unchecked(..self.n) }
    }
}

/// Write `f(sq)` for every square of `set`, lowest first, to `list` from `n`
/// on; returns the new length. Most sets have up to four squares, in no
/// pattern a processor could learn: writing four whatever their number costs
/// less than a mispredicted loop.
#[inline(always)]
fn extend(list: &mut [Delta; MAX_DELTAS + GROUP], n: usize, mut set: u64, f: impl Fn(usize) -> u32) -> usize {
    let end = n + set.count_ones() as usize;
    debug_assert!(end <= MAX_DELTAS);
    let mut at = n;
    loop {
        for k in 0..GROUP {
            let sq = (set.trailing_zeros() & 63) as usize;
            set &= set.wrapping_sub(1);
            unsafe { *list.get_unchecked_mut(at + k) = Delta(f(sq)) };
        }
        at += GROUP;
        if at >= end {
            return end;
        }
    }
}

/// The board in the middle of a move: the one before it, `prev`, of which
/// only the pieces on squares of `occ` are still there. A piece already on
/// its new square is in `occ` alone, enough to block a line. (One step looks
/// at another's new square only in castling, at the king's, which is in no
/// threat; the board before the move has nothing there, which is in none
/// either.) Nothing here looks at the step's own square.
#[derive(Clone, Copy)]
struct Board<'a> {
    prev: &'a Position,
    occ: u64,
}

impl Board<'_> {
    /// The threats of and on `piece` standing on `sq`, given the slider
    /// reach `r` (rook) and `b` (bishop) from `sq`.
    #[inline(always)]
    fn around(self, list: &mut [Delta; MAX_DELTAS + GROUP], n: usize, piece: usize, sq: usize, r: u64, b: u64, add: bool) -> usize {
        let Board { prev, occ } = self;
        let p = &prev.pieces;
        let pt = piece % 6;
        let m = &MASKS[pt];
        let sign = (add as u32) << 31;
        let knight = knight_attacks(sq);

        let reach = pawn_attacks(piece / 6, sq) & m.reach[0] | knight & m.reach[1] | b & m.reach[2] | r & m.reach[3];
        let targets = p[KNIGHT] | p[ROOK] | (p[PAWN] | p[BISHOP]) & m.minor | p[QUEEN] & m.queen;
        let own = sign | (piece << 20 | sq) as u32;
        let n = extend(list, n, reach & targets & occ, |to| own | (prev.board[to] as u32) << 16 | (to as u32) << 8);

        let pawns = pawn_attacks(BLACK, sq) & prev.colors[WHITE] | pawn_attacks(WHITE, sq) & prev.colors[BLACK];
        let from = knight & p[KNIGHT]
            | (r | b) & p[QUEEN]
            | (b & p[BISHOP] | r & p[ROOK]) & m.by_slider
            | pawns & p[PAWN] & m.by_pawn;
        let on = sign | (piece << 16 | sq << 8) as u32;
        extend(list, n, from & occ, |from| on | (prev.board[from] as u32) << 20 | from as u32)
    }

    /// Put `piece` on `sq` (`add`), or take it off. Not inlined: `record`
    /// has seven calls, and this much code in each crowds the instruction
    /// cache.
    #[inline(never)]
    fn step(self, list: &mut [Delta; MAX_DELTAS + GROUP], mut n: usize, piece: usize, sq: usize, add: bool) -> usize {
        let Board { prev, occ } = self;
        let (r, b) = (rook_attacks(sq, occ), bishop_attacks(sq, occ));
        if piece % 6 != KING {
            n = self.around(list, n, piece, sq, r, b, add);
        }
        // Lines through `sq`: a slider that sees `sq` sees the first piece
        // beyond it exactly when `sq` is empty.
        let p = &prev.pieces;
        let mut sliders = (b & (p[BISHOP] | p[QUEEN]) | r & (p[ROOK] | p[QUEEN])) & occ;
        // Two at a time, there or not, as in `extend`.
        loop {
            for _ in 0..2 {
                let s = (sliders.trailing_zeros() & 63) as usize;
                let beyond = (r | b) & line(s, sq) & occ & !bit(s);
                let to = (beyond.trailing_zeros() & 63) as usize;
                let (attacker, target) = (prev.board[s] as usize, prev.board[to] as usize);
                let threat = ELIGIBLE[attacker & 15] >> (target & 15) & 1 != 0;
                let keep = (sliders != 0) & (beyond != 0) & threat;
                // Written either way, counted only if it is a threat.
                debug_assert!(n < MAX_DELTAS);
                unsafe { *list.get_unchecked_mut(n) = Delta::new(attacker, s, target, to, !add) };
                n += keep as usize;
                sliders &= sliders.wrapping_sub(1);
            }
            if sliders == 0 {
                return n;
            }
        }
    }

    /// Replace `old` on `sq` by `new` (a capture): no line through `sq`
    /// opens or closes.
    #[inline(always)]
    fn replace(self, list: &mut [Delta; MAX_DELTAS + GROUP], n: usize, old: usize, new: usize, sq: usize) -> usize {
        let (r, b) = (rook_attacks(sq, self.occ), bishop_attacks(sq, self.occ));
        let n = self.around(list, n, old, sq, r, b, false);
        if new % 6 == KING {
            return n;
        }
        self.around(list, n, new, sq, r, b, true)
    }
}

/// The changes of the threat set made by `mv` in `prev`, written to `out`.
#[inline]
pub fn record(prev: &Position, mv: Move, out: &mut Deltas) {
    let us = prev.stm;
    let (from, to) = (mv.from(), mv.to());
    let piece = prev.board[from] as usize;
    let placed = if mv.is_promo() { us * 6 + mv.promo_type() } else { piece };
    let Deltas { n: len, list } = out;
    let mut b = Board { prev, occ: prev.occ() };
    let mut n = b.step(list, 0, piece, from, false);
    b.occ ^= bit(from);
    if mv.is_castle() {
        let (rook_from, rook_to) = if mv.flag() == KING_CASTLE { (to + 1, to - 1) } else { (to - 2, to + 1) };
        let rook = us * 6 + ROOK;
        n = b.step(list, n, rook, rook_from, false);
        b.occ ^= bit(rook_from);
        n = b.step(list, n, piece, to, true);
        b.occ ^= bit(to);
        n = b.step(list, n, rook, rook_to, true);
    } else if mv.is_capture() && !mv.is_en_passant() {
        n = b.replace(list, n, prev.board[to] as usize, placed, to);
    } else {
        if mv.is_en_passant() {
            n = b.step(list, n, (us ^ 1) * 6 + PAWN, to ^ 8, false);
            b.occ ^= bit(to ^ 8);
        }
        n = b.step(list, n, placed, to, true);
    }
    *len = n;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    fn init() {
        crate::attacks::init();
    }

    fn raw(pos: &Position) -> HashSet<u32> {
        let mut set = HashSet::new();
        for_each(&pos.pieces, &pos.colors, &pos.board, |a, from, t, to| {
            assert!(set.insert(Delta::new(a, from, t, to, false).key()));
        });
        set
    }

    /// Every (attacker, square, target, square) a view can see maps to its
    /// own feature, the features are exactly 0..FEATURES, and of each mutual
    /// pair exactly one counts.
    #[test]
    fn numbering_is_dense_and_unique() {
        for persp in [WHITE, BLACK] {
            let mut seen = vec![false; FEATURES];
            for attacker in 0..12 {
                for target in 0..12 {
                    let (at, tt) = (attacker % 6, target % 6);
                    if at == KING || tt == KING || !eligible(at, tt) {
                        continue;
                    }
                    let a = ((attacker / 6) ^ persp) * 5 + at;
                    for from in 0..64 {
                        let mut reach = PATTERN[kind(a)][from];
                        while reach != 0 {
                            let to = pop_lsb(&mut reach);
                            // Squares as the view sees them, flip 0 or 56 for the side.
                            let flip = persp * 56;
                            let d = Delta::new(attacker, from ^ flip, target, to ^ flip, true);
                            let (i, keep) = index(persp, flip, d);
                            assert!(i < FEATURES);
                            if keep {
                                assert!(!seen[i], "{attacker} {from} {target} {to}");
                                seen[i] = true;
                            } else {
                                assert!(at == tt && from > to);
                            }
                        }
                    }
                }
            }
            // Of the mutual blocks, half the slots never fire.
            let unused = seen.iter().filter(|&&s| !s).count();
            assert_eq!(unused, UNUSED_SLOTS, "persp {persp}");
        }
    }

    /// Slots of mutual pairs that the keep-the-lower-square rule never uses:
    /// for each same-type pair the reach total halves.
    const UNUSED_SLOTS: usize = {
        // own-own and own-opp blocks per type, each counted from both sides:
        // a same-type block whose attacker sits higher never fires.
        let mut n = 0;
        let mut a = 0;
        while a < 10 {
            let mut v = 0;
            while v < 10 {
                if a % 5 == v % 5 && a % 5 != 0 {
                    n += BEFORE[kind(a)][64] as usize / 2;
                }
                v += 1;
            }
            a += 1;
        }
        n
    };

    fn play(seed: u64, start: &str, moves: usize, mut each: impl FnMut(&Position, Move, &Position, &Deltas)) {
        let mut rng = seed;
        let mut next = move || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };
        let mut pos = Position::from_fen(start).unwrap();
        let mut d = Deltas::new();
        for _ in 0..moves {
            let legal = pos.legal_moves();
            if legal.len == 0 {
                break;
            }
            // Prefer special moves now and then so they are exercised.
            let special: Vec<Move> = legal
                .as_slice()
                .iter()
                .copied()
                .filter(|m| m.is_castle() || m.is_en_passant() || m.is_promo() || pos.piece_on(m.from()) % 6 == KING)
                .collect();
            let mv = if !special.is_empty() && next() % 3 == 0 {
                special[next() as usize % special.len()]
            } else {
                legal.get(next() as usize % legal.len)
            };
            record(&pos, mv, &mut d);
            let mut after = pos;
            after.make(mv);
            each(&pos, mv, &after, &d);
            pos = after;
        }
    }

    pub(crate) const STARTS: &[&str] = &[
        crate::position::START_FEN,
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
        "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
        "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
        "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
        "2q1rr1k/3bbnnp/p2p1pp1/2pPp3/PpP1P1P1/1P2BNNP/2BQ1PRK/7R b - - 0 1",
        "1k1r4/pp1b1R2/3q2pp/4p3/2B5/4Q3/PPP2B2/2K5 b - - 0 1",
        "r1bq1rk1/pppp1Npp/2n2n2/2b1p3/2B1P3/8/PPPP1PPP/RNBQK2R b KQ - 0 6",
        "8/P1k5/8/8/8/8/1p3K2/8 w - - 0 1",
    ];

    /// The set kept up to date from the recorded changes equals the set
    /// listed from scratch after every move, and no change is recorded twice
    /// in the same direction for a threat that is (not) there.
    #[test]
    fn deltas_match_lists() {
        init();
        let (mut moves, mut total, mut most, mut cancelled) = (0usize, 0usize, 0usize, 0usize);
        for (g, start) in STARTS.iter().enumerate() {
            for round in 0..40 {
                let mut set = raw(&Position::from_fen(start).unwrap());
                play(0x1234_5678 + (g * 1000 + round) as u64, start, 150, |before, mv, after, d| {
                    let mut count: HashMap<u32, i32> = HashMap::new();
                    for x in d.as_slice() {
                        *count.entry(x.key()).or_default() += if x.add() { 1 } else { -1 };
                    }
                    for (k, c) in count {
                        match c {
                            0 => cancelled += 2,
                            1 => assert!(set.insert(k), "added twice {k:x} {} {}", before.fen(), mv.to_uci()),
                            -1 => assert!(set.remove(&k), "removed missing {k:x} {} {}", before.fen(), mv.to_uci()),
                            _ => panic!("count {c} for {k:x} after {} in {}", mv.to_uci(), before.fen()),
                        }
                    }
                    assert_eq!(set, raw(after), "after {} in {}", mv.to_uci(), before.fen());
                    moves += 1;
                    total += d.n;
                    most = most.max(d.n);
                });
            }
        }
        assert!(moves > 20_000, "{moves}");
        assert!(most <= MAX_DELTAS);
        eprintln!("{moves} moves, {:.2} changes per move, at most {most}, {:.2} per move cancel within the move", total as f64 / moves as f64, cancelled as f64 / moves as f64);
    }

    /// Features listed from scratch are in range, distinct, and the ones the
    /// raw threats give in that orientation.
    #[test]
    fn active_features_in_range() {
        init();
        for (g, start) in STARTS.iter().enumerate() {
            play(77 + g as u64, start, 200, |_, _, after, _| {
                for persp in [WHITE, BLACK] {
                    for mirror in [0, 7] {
                        let flip = persp * 56 ^ mirror;
                        let mut out = [0u32; MAX_ACTIVE];
                        let n = active(after, persp, flip, &mut out);
                        let set: HashSet<u32> = out[..n].iter().copied().collect();
                        assert_eq!(set.len(), n);
                        assert!(set.iter().all(|&i| (i as usize) < FEATURES));
                        let from_raw: HashSet<u32> = raw(after)
                            .into_iter()
                            .filter_map(|k| match index(persp, flip, Delta(k)) {
                                (i, true) => Some(i as u32),
                                _ => None,
                            })
                            .collect();
                        assert_eq!(set, from_raw);
                    }
                }
            });
        }
    }
}
