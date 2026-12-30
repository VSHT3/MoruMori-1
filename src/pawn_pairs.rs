//! Pawn-pair inputs (`--features pawn-pairs`, or a network with them bundled;
//! `docs/threats-v2.md`, "Pawn pairs"), on top of the threat inputs.
//!
//! A pawn pair is two pawns, of any colours, at most one file and at most
//! `PAIR_RANKS` (R, 1-5) ranks apart. Seen from a side as the threats are
//! (flipped for Black, mirrored when that side's king is on files e-h; no
//! king buckets), its feature is the pair of squares `a' < b'` in the view
//! and the two pawns' colours as the viewer sees them (own or the
//! opponent's): with R = 5 (any two ranks of 2-7) 372 pairs of squares and
//! 1,488 features, with R = 2 240 and 960. Their rows, THREAT_HIDDEN wide
//! like the threat rows, are added into the same accumulator. The set is
//! Pawnocchio's idea, as Stockfish and others use it; the numbering is ours.
//!
//! The set changes only when a pawn appears, disappears or moves. When
//! an accumulator is brought up to date, the pawns before and after the move
//! are found (`Skeletons::of`), and each view turns the changes into features
//! (`changes`, `index`).

use crate::nnue::PAIR_RANKS;
use crate::position::Position;
use crate::types::*;

/// Ranks 2-7, the only ones pawns stand on.
const MID: u64 = !(RANK_1 | RANK_8);

/// Pairs of squares on ranks 2-7 at most one file and at most `r` ranks
/// apart: per file the pairs at rank distance 1..=r (6 - d each), per two
/// neighbouring files twice that plus the 6 side by side.
pub const fn square_pairs(r: usize) -> usize {
    let mut same = 0;
    let mut d = 1;
    while d <= r {
        same += 6 - d;
        d += 1;
    }
    8 * same + 7 * (6 + 2 * same)
}

const _: () = assert!(square_pairs(5) == 372 && square_pairs(2) == 240 && square_pairs(1) == 152);
const _: () = assert!(PAIR_RANKS >= 1 && PAIR_RANKS <= 5);

/// Number of pawn-pair features per view: 1,488 for R = 5, 960 for R = 2.
pub const FEATURES: usize = 4 * square_pairs(PAIR_RANKS);

/// Pairs in one view at most: 16 pawns, at most 6 on a file, give at most 96
/// (6, 6 and 4 pawns on three neighbouring files; `tests::most_pairs`), and
/// a smaller R only fewer.
/// Threats and pawn pairs together are at most 240 in a view: with p pawns
/// a view has at most 240 - 6p threats (8 per piece that is neither king
/// nor pawn, 2 per pawn) and at most 6p pairs.
pub const MAX_ACTIVE: usize = 96;

/// More changes than one move can make: a pawn put or taken pairs with at
/// most the 15 other pawns; a move is at most three such steps (a pawn
/// taking a pawn, en passant), after the first two of which 14 are left. So
/// is a pawn's move with the capture that answers it (`Skeletons::over`).
pub const MAX_CHANGES: usize = 48;

/// For each square of ranks 2-7, the squares of ranks 2-7 at most one file
/// and at most `r` ranks away, the square itself excepted.
const fn near(r: usize) -> [u64; 64] {
    let mut t = [0u64; 64];
    let mut sq = 8;
    while sq < 56 {
        let f = sq & 7;
        let mut files = FILE_A << f;
        if f > 0 {
            files |= FILE_A << (f - 1);
        }
        if f < 7 {
            files |= FILE_A << (f + 1);
        }
        let mut ranks = 0u64;
        let mut rank = 1;
        while rank < 7 {
            if (rank as i32 - (sq >> 3) as i32).abs() <= r as i32 {
                ranks |= RANK_1 << (8 * rank);
            }
            rank += 1;
        }
        t[sq] = files & ranks & MID & !(1u64 << sq);
        sq += 1;
    }
    t
}

/// For each pair of squares of a view, both ways round: 4 x the number of
/// the pair (in the order of the lower square, then the higher), the first
/// of its four features. `u16::MAX` where the squares are not a pair.
const fn number(r: usize) -> [[u16; 64]; 64] {
    let near = near(r);
    let mut t = [[u16::MAX; 64]; 64];
    let mut next = 0;
    let mut a = 0;
    while a < 64 {
        let mut b = a + 1;
        while b < 64 {
            if near[a] >> b & 1 != 0 {
                t[a][b] = 4 * next as u16;
                t[b][a] = 4 * next as u16;
                next += 1;
            }
            b += 1;
        }
        a += 1;
    }
    assert!(next == square_pairs(r));
    t
}

const NEAR: [u64; 64] = near(PAIR_RANKS);
const NUMBER: [[u16; 64]; 64] = number(PAIR_RANKS);

/// One change of the pawn-pair set, the same for both views: the squares of
/// the two pawns (bits 0-5 and 6-11, absolute, either order), their colours
/// (bits 12 and 13), and in bit 15 whether the pair appeared (1) or
/// disappeared (0).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Change(pub u16);

impl Change {
    #[inline(always)]
    fn new(a: usize, colour_a: usize, b: usize, colour_b: usize, add: bool) -> Change {
        Change((a | b << 6 | colour_a << 12 | colour_b << 13) as u16 | (add as u16) << 15)
    }

    #[inline(always)]
    pub fn add(self) -> bool {
        self.0 >> 15 != 0
    }

    /// The pair itself, without the sign, the lower square first.
    #[cfg(test)]
    fn key(self) -> u16 {
        let x = self.0 as usize;
        let (a, b, ca, cb) = (x & 63, x >> 6 & 63, x >> 12 & 1, x >> 13 & 1);
        let c = if a < b { Change::new(a, ca, b, cb, false) } else { Change::new(b, cb, a, ca, false) };
        c.0
    }
}

/// Feature of a pawn pair for the side `persp` with view orientation `flip`
/// (square XOR, as in `nnue::View`): its square pair's base, then the colour
/// of the pawn on the lower square of the view (0 own, 1 the opponent's)
/// times 2, plus that of the other.
#[inline(always)]
pub fn index(persp: usize, flip: usize, c: Change) -> usize {
    index_in(&NUMBER, persp, flip, c)
}

#[inline(always)]
fn index_in(number: &[[u16; 64]; 64], persp: usize, flip: usize, c: Change) -> usize {
    let x = c.0 as usize;
    let (a, b) = ((x & 63) ^ flip, (x >> 6 & 63) ^ flip);
    let (ca, cb) = ((x >> 12 & 1) ^ persp, (x >> 13 & 1) ^ persp);
    let colours = if a < b { ca << 1 | cb } else { cb << 1 | ca };
    let base = unsafe { *number.get_unchecked(a).get_unchecked(b) } as usize;
    debug_assert!(base != u16::MAX as usize, "not a pawn pair: {c:?}");
    base + colours
}

/// The active features of `pos` for the side `persp` with orientation
/// `flip`. Returns how many were written to `out`.
#[inline]
pub fn active(pos: &Position, persp: usize, flip: usize, out: &mut [u32; MAX_ACTIVE]) -> usize {
    let black = pos.pieces[PAWN] & pos.colors[BLACK] & MID;
    let all = pos.pieces[PAWN] & MID;
    let mut n = 0;
    let mut pawns = all;
    while pawns != 0 {
        let a = pop_lsb(&mut pawns);
        // The pawns above it (a is at most 55).
        let mut above = all & NEAR[a] & u64::MAX << a << 1;
        while above != 0 {
            let b = pop_lsb(&mut above);
            let c = Change::new(a, (black >> a & 1) as usize, b, (black >> b & 1) as usize, true);
            out[n] = index(persp, flip, c) as u32;
            n += 1;
        }
    }
    n
}

/// The pawns of ranks 2-7 before and after a move, per colour: all a view
/// needs to find the move's pair changes when it is brought up to date. Most
/// moves leave them as they were.
#[derive(Clone, Copy)]
pub struct Skeletons {
    before: [u64; 2],
    after: [u64; 2],
}

impl Skeletons {
    pub const fn new() -> Skeletons {
        Skeletons { before: [0; 2], after: [0; 2] }
    }

    /// The pawns around `mv` in `prev`, without branches: whether a move
    /// moves or takes a pawn is hard to foretell.
    #[inline(always)]
    pub fn of(prev: &Position, mv: Move) -> Skeletons {
        let us = prev.stm;
        let pawns = prev.pieces[PAWN] & MID;
        let before = [pawns & prev.colors[WHITE], pawns & prev.colors[BLACK]];
        let (from, to) = (mv.from(), mv.to());
        let mut after = before;
        // A pawn of theirs on the square a capture empties; castling and
        // quiet moves end on a square without one.
        after[us ^ 1] &= !bit(to ^ (mv.is_en_passant() as usize) << 3);
        // Our pawn from its square to the next; one that promotes leaves MID.
        let pawn = after[us] >> from & 1;
        after[us] = after[us] & !bit(from) | pawn << to & MID;
        Skeletons { before, after }
    }

    /// The pawns before a move in `prev` and after the next one, `mv` in `then`.
    #[inline(always)]
    pub fn over(prev: &Position, then: &Position, mv: Move) -> Skeletons {
        let pawns = prev.pieces[PAWN] & MID;
        Skeletons { before: prev.colors.map(|c| pawns & c), after: Skeletons::of(then, mv).after }
    }

    /// The changes of the pawn-pair set, one call of `each` for every pair:
    /// first the pairs of the pawns that left their squares, then those of a
    /// pawn that came to one.
    #[inline(always)]
    pub fn changes(&self, mut each: impl FnMut(Change)) {
        let (b, a) = (self.before, self.after);
        if b == a {
            return;
        }
        let mut now = b;
        for colour in [WHITE, BLACK] {
            let mut gone = b[colour] & !a[colour];
            while gone != 0 {
                let sq = pop_lsb(&mut gone);
                now[colour] &= !bit(sq);
                pairs_of(now, sq, colour, false, &mut each);
            }
        }
        for colour in [WHITE, BLACK] {
            let mut come = a[colour] & !b[colour];
            while come != 0 {
                let sq = pop_lsb(&mut come);
                pairs_of(now, sq, colour, true, &mut each);
                now[colour] |= bit(sq);
            }
        }
    }
}

/// The pairs a pawn of `colour` on `sq` makes with `pawns`.
#[inline(always)]
fn pairs_of(pawns: [u64; 2], sq: usize, colour: usize, add: bool, each: &mut impl FnMut(Change)) {
    let mut near = (pawns[WHITE] | pawns[BLACK]) & NEAR[sq];
    while near != 0 {
        let b = pop_lsb(&mut near);
        each(Change::new(sq, colour, b, (pawns[BLACK] >> b & 1) as usize, add));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::threats::tests::STARTS;
    use std::collections::{HashMap, HashSet};

    /// Every pair of squares of a view with every two colours maps to its
    /// own feature, whichever pawn the change names first, and the features
    /// are exactly 0..4 x square_pairs(r); in all four orientations of both
    /// sides, for every rank distance R (1-5), the build's own included.
    #[test]
    fn numbering_is_dense_and_unique() {
        assert_eq!(NUMBER, number(PAIR_RANKS));
        let features: Vec<usize> = (1..=5).map(|r| 4 * square_pairs(r)).collect();
        assert_eq!(features, [608, 960, 1224, 1400, 1488]);
        for r in 1..=5 {
            let (near, number) = (near(r), number(r));
            for persp in [WHITE, BLACK] {
                for mirror in [0, 7] {
                    let flip = persp * 56 ^ mirror;
                    let mut seen = vec![false; 4 * square_pairs(r)];
                    for a in 0..64usize {
                        for b in a + 1..64 {
                            let pair = (8..56).contains(&a)
                                && (8..56).contains(&b)
                                && (a & 7).abs_diff(b & 7) <= 1
                                && (a >> 3).abs_diff(b >> 3) <= r;
                            assert_eq!(pair, near[a] >> b & 1 != 0);
                            if !pair {
                                continue;
                            }
                            for colours in 0..4 {
                                // Colours as the view sees them: lower square, then higher.
                                let (ca, cb) = ((colours >> 1) ^ persp, (colours & 1) ^ persp);
                                let (sa, sb) = (a ^ flip, b ^ flip);
                                let i = index_in(&number, persp, flip, Change::new(sa, ca, sb, cb, true));
                                assert_eq!(i, index_in(&number, persp, flip, Change::new(sb, cb, sa, ca, false)));
                                assert_eq!(i % 4, colours);
                                assert!(!seen[i], "{a} {b} {colours}");
                                seen[i] = true;
                            }
                        }
                    }
                    assert!(seen.iter().all(|&s| s));
                }
            }
        }
    }

    /// MAX_ACTIVE is the most pairs 16 pawns make (at most 6 on a file), and
    /// p pawns never make more than 6p, so threats and pawn pairs together
    /// stay within threats::MAX_ACTIVE.
    #[test]
    fn most_pairs() {
        fn best(file: usize, left: usize, prev: usize, most: &mut [usize; 17], pawns: usize, pairs: usize) {
            if file == 8 {
                most[pawns] = most[pawns].max(pairs);
                return;
            }
            for c in 0..=6.min(left) {
                best(file + 1, left - c, c, most, pawns + c, pairs + c * c.saturating_sub(1) / 2 + c * prev);
            }
        }
        let mut most = [0; 17];
        best(0, 16, 0, &mut most, 0, 0);
        assert_eq!(most.iter().copied().max(), Some(MAX_ACTIVE));
        for (p, &m) in most.iter().enumerate() {
            assert!(m <= 6 * p, "{p} pawns, {m} pairs");
        }
        assert!(240 <= crate::threats::MAX_ACTIVE);
    }

    fn raw(pos: &Position) -> HashSet<u16> {
        let mut set = HashSet::new();
        for a in 0..64 {
            for b in a + 1..64 {
                let (pa, pb) = (pos.board[a] as usize, pos.board[b] as usize);
                if pa < 12 && pb < 12 && pa % 6 == PAWN && pb % 6 == PAWN && NEAR[a] >> b & 1 != 0 {
                    set.insert(Change::new(a, pa / 6, b, pb / 6, false).key());
                }
            }
        }
        set
    }

    fn play(seed: u64, start: &str, moves: usize, mut each: impl FnMut(&Position, Move, &Position, &[Change])) {
        let mut rng = seed;
        let mut next = move || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };
        let mut pos = Position::from_fen(start).unwrap();
        for _ in 0..moves {
            let legal = pos.legal_moves();
            if legal.len == 0 {
                break;
            }
            // Pawn captures, en passant and promotions favoured.
            let special: Vec<Move> = legal
                .as_slice()
                .iter()
                .copied()
                .filter(|m| m.is_en_passant() || m.is_promo() || (m.is_capture() && (pos.piece_on(m.from()) % 6 == PAWN || pos.piece_on(m.to()) % 6 == PAWN)))
                .collect();
            let mv = if !special.is_empty() && next() % 2 == 0 {
                special[next() as usize % special.len()]
            } else {
                legal.get(next() as usize % legal.len)
            };
            let mut c = Vec::new();
            Skeletons::of(&pos, mv).changes(|x| c.push(x));
            let mut after = pos;
            after.make(mv);
            each(&pos, mv, &after, &c);
            pos = after;
        }
    }

    /// The set kept from the recorded changes equals the set listed from
    /// scratch after every move; a pair is never added when there or removed
    /// when not.
    #[test]
    fn changes_match_lists() {
        crate::attacks::init();
        let (mut moves, mut total, mut most, mut specials) = (0usize, 0usize, 0usize, 0usize);
        for (g, start) in STARTS.iter().enumerate() {
            for round in 0..40 {
                let mut set = raw(&Position::from_fen(start).unwrap());
                play(0x9A11 + (g * 1000 + round) as u64, start, 150, |before, mv, after, c| {
                    let mut count: HashMap<u16, i32> = HashMap::new();
                    for x in c {
                        *count.entry(x.key()).or_default() += if x.add() { 1 } else { -1 };
                    }
                    for (k, n) in count {
                        match n {
                            1 => assert!(set.insert(k), "added twice {k:x} {} {}", before.fen(), mv.to_uci()),
                            -1 => assert!(set.remove(&k), "removed missing {k:x} {} {}", before.fen(), mv.to_uci()),
                            _ => panic!("count {n} for {k:x} after {} in {}", mv.to_uci(), before.fen()),
                        }
                    }
                    assert_eq!(set, raw(after), "after {} in {}", mv.to_uci(), before.fen());
                    moves += 1;
                    total += c.len();
                    most = most.max(c.len());
                    specials += (mv.is_en_passant() || mv.is_promo()) as usize;
                });
            }
        }
        assert!(moves > 20_000 && specials > 200, "{moves} {specials}");
        assert!(most <= MAX_CHANGES);
        eprintln!("{moves} moves ({specials} en passant or promotions), {:.2} pair changes per move, at most {most}", total as f64 / moves as f64);
    }

    /// Features listed from scratch are in range, distinct, and the ones the
    /// raw pairs give in that orientation.
    #[test]
    fn active_features_in_range() {
        crate::attacks::init();
        let mut most = 0;
        for (g, start) in STARTS.iter().enumerate() {
            play(31 + g as u64, start, 200, |_, _, after, _| {
                for persp in [WHITE, BLACK] {
                    for mirror in [0, 7] {
                        let flip = persp * 56 ^ mirror;
                        let mut out = [0u32; MAX_ACTIVE];
                        let n = active(after, persp, flip, &mut out);
                        most = most.max(n);
                        let set: HashSet<u32> = out[..n].iter().copied().collect();
                        assert_eq!(set.len(), n);
                        assert!(set.iter().all(|&i| (i as usize) < FEATURES));
                        let from_raw: HashSet<u32> = raw(after).into_iter().map(|k| index(persp, flip, Change(k)) as u32).collect();
                        assert_eq!(set, from_raw);
                    }
                }
            });
        }
        let start = Position::from_fen(crate::position::START_FEN).unwrap();
        // 14 pairs side by side, and with R = 5 the 22 between ranks 2 and 7.
        assert_eq!(active(&start, WHITE, 0, &mut [0; MAX_ACTIVE]), if PAIR_RANKS == 5 { 36 } else { 14 });
        eprintln!("at most {most} pairs in a view");
    }
}
