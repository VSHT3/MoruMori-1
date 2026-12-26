//! Hand-written evaluation: material, piece placement, mobility, pawn
//! structure, king safety and a few endgame rules. Scores are centipawns from
//! the side to move's point of view. The numbers are our own starting guesses
//! but for `ATTACKER_SCALE`, how much more several attackers of a king count
//! than one: that is the table of the Chess Programming Wiki ("King Safety").
//! No release plays with this evaluation; it serves where no network is loaded
//! and as the fixed opponent of `scripts/elo.sh`.

use crate::attacks::*;
use crate::params::*;
use crate::position::Position;
use crate::types::*;

const PHASE: [i32; 6] = [0, 1, 1, 2, 4, 0];
const MATERIAL: [(i32, i32); 6] = [(85, 110), (330, 310), (350, 335), (480, 570), (1000, 1030), (0, 0)];

/// Material plus placement, per piece type, from White's side (a1 = 0),
/// as (middlegame, endgame). Built from simple rules rather than typed in.
static PSQT: [[(i16, i16); 64]; 6] = {
    let pawn_mg = [0, 0, 0, 5, 12, 28, 55, 0];
    let pawn_eg = [0, 0, 4, 10, 22, 45, 80, 0];
    let king_rank = [0, -20, -50, -75, -85, -85, -85, -85];
    let king_file = [15, 32, 8, -12, -12, 2, 32, 18];
    let mut t = [[(0i16, 0i16); 64]; 6];
    let mut sq = 0;
    while sq < 64 {
        let (f, r) = ((sq & 7) as i32, (sq >> 3) as i32);
        let fc = if f < 4 { f } else { 7 - f }; // 0 on the edge files, 3 in the centre
        let rc = if r < 4 { r } else { 7 - r };
        let ring = if fc < rc { fc } else { rc }; // 0 on the rim, 3 in the centre
        let centre_file = f == 3 || f == 4;
        let on_long_diagonal = f == r || f + r == 7;
        let mut pt = 0;
        while pt < 6 {
            let (mg, eg) = match pt {
                0 => (
                    pawn_mg[r as usize]
                        + fc * 3
                        + if centre_file && r == 3 { 14 } else { 0 }
                        + if centre_file && r == 1 { -12 } else { 0 },
                    pawn_eg[r as usize],
                ),
                1 => (-42 + 20 * ring + 2 * r, -32 + 13 * ring),
                2 => (
                    -14 + 8 * ring
                        + if r == 0 { -8 } else { 0 }
                        + if on_long_diagonal { 5 } else { 0 },
                    -12 + 6 * ring,
                ),
                3 => (fc * 4 + if r == 6 { 18 } else { 0 }, if r == 6 { 12 } else { 0 }),
                4 => (-6 + 3 * ring + if r == 0 { -4 } else { 0 }, -18 + 10 * ring),
                _ => (king_rank[r as usize] + king_file[f as usize], -42 + 24 * ring),
            };
            t[pt][sq] = ((mg + MATERIAL[pt].0) as i16, (eg + MATERIAL[pt].1) as i16);
            pt += 1;
        }
        sq += 1;
    }
    t
};

struct Masks {
    /// Squares an enemy pawn would need to occupy to stop or capture a pawn.
    passed: [[u64; 64]; 2],
    /// Squares in front of a pawn on its own file.
    forward: [[u64; 64]; 2],
    adjacent_files: [u64; 8],
}

static MASKS: Masks = {
    let mut m = Masks { passed: [[0; 64]; 2], forward: [[0; 64]; 2], adjacent_files: [0; 8] };
    let mut f = 0;
    while f < 8 {
        if f > 0 {
            m.adjacent_files[f] |= FILE_A << (f - 1);
        }
        if f < 7 {
            m.adjacent_files[f] |= FILE_A << (f + 1);
        }
        f += 1;
    }
    let mut sq = 0;
    while sq < 64 {
        let (f, r) = (sq & 7, sq >> 3);
        let file = FILE_A << f;
        let ahead_white = if r == 7 { 0 } else { !0u64 << (8 * (r + 1)) };
        let ahead_black = if r == 0 { 0 } else { !0u64 >> (8 * (8 - r)) };
        m.forward[WHITE][sq] = file & ahead_white;
        m.forward[BLACK][sq] = file & ahead_black;
        m.passed[WHITE][sq] = (file | m.adjacent_files[f]) & ahead_white;
        m.passed[BLACK][sq] = (file | m.adjacent_files[f]) & ahead_black;
        sq += 1;
    }
    m
};

const MOBILITY_BASE: [i32; 6] = [0, 4, 6, 7, 13, 0];
const MOBILITY_MG: [i32; 6] = [0, 5, 5, 3, 1, 0];
const MOBILITY_EG: [i32; 6] = [0, 5, 6, 6, 3, 0];
const KING_ATTACK: [i32; 6] = [0, 12, 10, 18, 30, 0];
const ATTACKER_SCALE: [i32; 8] = [0, 0, 50, 75, 88, 94, 97, 99];
const PASSED_MG: [i32; 8] = [0, 0, 5, 10, 25, 50, 90, 0];
const PASSED_EG: [i32; 8] = [0, 5, 12, 25, 55, 100, 160, 0];
const PASSED_KING: [i32; 8] = [0, 0, 1, 2, 4, 6, 8, 0];
const TEMPO: i32 = 15;

#[inline(always)]
fn distance(a: usize, b: usize) -> i32 {
    let df = (file_of(a) as i32 - file_of(b) as i32).abs();
    let dr = (rank_of(a) as i32 - rank_of(b) as i32).abs();
    df.max(dr)
}

#[inline(always)]
fn ring(sq: usize) -> i32 {
    let (f, r) = (file_of(sq) as i32, rank_of(sq) as i32);
    f.min(7 - f).min(r.min(7 - r))
}

/// What king and rook at home are worth by whether they may still castle, for the side
/// to move: the network sees where they stand and not the right. The four numbers are
/// from the results of 10.1 million positions of our own games beside the score that our
/// search gave them, a fifth smaller, as the same boards searched with and without the
/// right suggest. A lost right costs with queens on the board and hardly without them
/// (DataInventor's count: 40 against 9 centipawns for the short one, 37 against 10):
/// there a quarter is left. Standard squares only.
#[inline(always)]
pub fn castling(pos: &Position) -> i32 {
    let at_home = pos.pieces[KING] & (pos.colors[WHITE] & bit(4) | pos.colors[BLACK] & bit(60));
    if at_home == 0 || pos.apart != 0 { 0 } else { castling_worth(pos) }
}

#[inline(never)]
fn castling_worth(pos: &Position) -> i32 {
    let less = if pos.pieces[QUEEN] != 0 { 1 } else { 4 };
    let side = |c: usize| {
        if pos.king_sq(c) != 56 * c + 4 {
            return 0;
        }
        let (rooks, rights) = (pos.piece_bb(c, ROOK) >> (56 * c), pos.castling >> (2 * c));
        let short = if rights & 1 != 0 { rights_short() } else { rights_short_lost() / less };
        let long = if rights & 2 != 0 { rights_long() } else { rights_long_lost() / less };
        short * (rooks >> 7 & 1) as i32 + long * (rooks & 1) as i32
    };
    side(pos.stm) - side(pos.stm ^ 1)
}

/// The value of a position without pawns in which one side has nothing but
/// its king and the other can force mate, for the side to move; None for
/// every other position. The network cannot be trusted here: these endings
/// are rare in its games, and at few nodes many of them were shuffled into
/// the fifty-move rule and learned as draws. So the value is a plain gradient
/// that leads to the mate: the lone king to the edge (with bishop and knight
/// to a corner of the bishop's colour), the other king close to it.
#[inline(always)]
pub fn mating_a_lone_king(pos: &Position) -> Option<i32> {
    let lone = |c: usize| pos.colors[c] & (pos.colors[c] - 1) == 0;
    if pos.pieces[PAWN] != 0 || !(lone(WHITE) || lone(BLACK)) {
        return None;
    }
    lone_king(pos, if lone(WHITE) { BLACK } else { WHITE })
}

#[cold]
fn lone_king(pos: &Position, strong: usize) -> Option<i32> {
    const DARK: u64 = 0xAA55_AA55_AA55_AA55;
    let bishops = pos.piece_bb(strong, BISHOP);
    let heavy = pos.pieces[ROOK] | pos.pieces[QUEEN] != 0;
    let both_colours = bishops & DARK != 0 && bishops & !DARK != 0;
    let by_corner = !heavy && !both_colours;
    if by_corner && (bishops == 0 || pos.piece_bb(strong, KNIGHT) == 0) {
        return None;
    }
    let king = pos.king_sq(strong ^ 1);
    let steps = |corner: usize| {
        (file_of(king) as i32 - file_of(corner) as i32).abs() + (rank_of(king) as i32 - rank_of(corner) as i32).abs()
    };
    let driven = if by_corner {
        let corners = if bishops & DARK != 0 { [0, 63] } else { [7, 56] };
        // On the edge as well: the king is driven along it, not across the board.
        40 * (7 - steps(corners[0]).min(steps(corners[1]))) + 20 * (3 - ring(king))
    } else {
        let from_edge = |x: i32| x.min(7 - x);
        40 * (6 - from_edge(file_of(king) as i32) - from_edge(rank_of(king) as i32))
    };
    let material: i32 =
        (KNIGHT..=QUEEN).map(|pt| pos.piece_bb(strong, pt).count_ones() as i32 * MATERIAL[pt].1).sum();
    let value = 600 + material / 2 + driven + 20 * (7 - distance(king, pos.king_sq(strong)));
    Some(if pos.stm == strong { value } else { -value })
}

pub fn evaluate(pos: &Position) -> i32 {
    let occ = pos.occ();
    let pawns = [pos.piece_bb(WHITE, PAWN), pos.piece_bb(BLACK, PAWN)];
    let pawn_att = [
        ((pawns[WHITE] & !FILE_A) << 7) | ((pawns[WHITE] & !FILE_H) << 9),
        ((pawns[BLACK] & !FILE_A) >> 9) | ((pawns[BLACK] & !FILE_H) >> 7),
    ];
    let kings = [pos.king_sq(WHITE), pos.king_sq(BLACK)];
    let (mut mg, mut eg) = ([0i32; 2], [0i32; 2]);
    let mut phase = 0;
    // Material in rough pawn units, for the endgame rules.
    let mut pieces_value = [0i32; 2];

    for c in [WHITE, BLACK] {
        let them = c ^ 1;
        let ours = pos.colors[c];
        let flip = if c == WHITE { 0 } else { 56 };
        let forward = |b: u64| if c == WHITE { b << 8 } else { b >> 8 };
        let enemy_king = bit(kings[them]) | king_attacks(kings[them]);
        let zone = enemy_king | if c == WHITE { enemy_king >> 8 } else { enemy_king << 8 };
        let mobility_area = !(pawns[c] | bit(kings[c]) | pawn_att[them]);
        let (mut attackers, mut attack_units) = (0usize, 0i32);

        for pt in PAWN..=KING {
            let mut bb = pos.pieces[pt] & ours;
            while bb != 0 {
                let sq = pop_lsb(&mut bb);
                let (pm, pe) = PSQT[pt][sq ^ flip];
                mg[c] += pm as i32;
                eg[c] += pe as i32;
                phase += PHASE[pt];

                if pt == PAWN {
                    let file = file_of(sq);
                    let rank = relative_rank(c, sq);
                    if MASKS.adjacent_files[file] & pawns[c] == 0 {
                        mg[c] -= 10;
                        eg[c] -= 14;
                    }
                    let doubled = MASKS.forward[c][sq] & pawns[c] != 0;
                    if doubled {
                        mg[c] -= 8;
                        eg[c] -= 18;
                    }
                    if pawn_attacks(them, sq) & pawns[c] != 0 {
                        mg[c] += 8;
                        eg[c] += 6;
                    }
                    let beside = ((bit(sq) & !FILE_A) >> 1) | ((bit(sq) & !FILE_H) << 1);
                    if beside & pawns[c] != 0 {
                        mg[c] += 6;
                        eg[c] += 4;
                    }
                    if !doubled && MASKS.passed[c][sq] & pawns[them] == 0 {
                        let front = if c == WHITE { sq + 8 } else { sq - 8 };
                        let mut bonus = PASSED_EG[rank]
                            + (distance(kings[them], front) - distance(kings[c], front))
                                * PASSED_KING[rank];
                        if occ & bit(front) != 0 {
                            bonus = bonus * 3 / 5;
                        }
                        mg[c] += PASSED_MG[rank];
                        eg[c] += bonus;
                    }
                } else if pt != KING {
                    pieces_value[c] += [0, 3, 3, 5, 9][pt];
                    let att = piece_attacks(pt, sq, occ);
                    let mobility = (att & mobility_area).count_ones() as i32 - MOBILITY_BASE[pt];
                    mg[c] += MOBILITY_MG[pt] * mobility;
                    eg[c] += MOBILITY_EG[pt] * mobility;
                    let hits = (att & zone).count_ones() as i32;
                    if hits != 0 {
                        attackers += 1;
                        attack_units += KING_ATTACK[pt] * hits;
                    }
                    if pt == ROOK {
                        let file = FILE_A << file_of(sq);
                        if file & pawns[c] == 0 {
                            let open = file & pawns[them] == 0;
                            mg[c] += if open { 28 } else { 14 };
                            eg[c] += if open { 10 } else { 6 };
                        }
                    }
                }
            }
        }

        if (pos.pieces[BISHOP] & ours).count_ones() >= 2 {
            mg[c] += 30;
            eg[c] += 55;
        }

        // Pieces attacked by enemy pawns have to move.
        let threatened = (pawn_att[c] & pos.colors[them] & !pos.pieces[PAWN] & !pos.pieces[KING])
            .count_ones() as i32;
        mg[c] += 40 * threatened;
        eg[c] += 30 * threatened;

        // Pressure on the enemy king, counted only with at least two attackers.
        if attackers >= 2 {
            let mut danger = attack_units * ATTACKER_SCALE[attackers.min(7)] / 100;
            if pos.pieces[QUEEN] & ours == 0 {
                danger /= 2;
            }
            mg[c] += danger.min(500);
        }

        // Our own king's pawn cover.
        let ksq = kings[c];
        if relative_rank(c, ksq) <= 1 {
            let k = bit(ksq);
            let row = k | ((k & !FILE_A) >> 1) | ((k & !FILE_H) << 1);
            let shield1 = forward(row);
            let shield2 = forward(shield1);
            mg[c] += 14 * (pawns[c] & shield1).count_ones() as i32
                + 7 * (pawns[c] & shield2).count_ones() as i32;
        }
        let kf = file_of(ksq);
        for f in kf.saturating_sub(1)..=(kf + 1).min(7) {
            let file = FILE_A << f;
            if file & pawns[c] == 0 {
                mg[c] -= if file & pawns[them] == 0 { 22 } else { 14 };
            }
        }
    }

    // Driving a bare king to the edge and bringing our own king close.
    for c in [WHITE, BLACK] {
        let them = c ^ 1;
        if pos.colors[them] == bit(kings[them]) && pieces_value[c] != 0 {
            eg[c] += 10 * (7 - distance(kings[c], kings[them])) + 20 * (3 - ring(kings[them]));
        }
    }

    let mg_score = mg[WHITE] - mg[BLACK];
    let mut eg_score = eg[WHITE] - eg[BLACK];

    // Endgames that look better on material than they are.
    let strong = if eg_score > 0 { WHITE } else { BLACK };
    let weak = strong ^ 1;
    if pawns[strong] == 0 && pieces_value[strong] - pieces_value[weak] <= 3 {
        eg_score /= 8;
    } else if pos.pieces[KNIGHT] | pos.pieces[ROOK] | pos.pieces[QUEEN] == 0
        && pos.piece_bb(WHITE, BISHOP).count_ones() == 1
        && pos.piece_bb(BLACK, BISHOP).count_ones() == 1
    {
        const DARK: u64 = 0xAA55_AA55_AA55_AA55;
        let (w, b) = (pos.piece_bb(WHITE, BISHOP), pos.piece_bb(BLACK, BISHOP));
        if (w & DARK != 0) != (b & DARK != 0) {
            eg_score /= 2;
        }
    }

    let phase = phase.min(24);
    let score = (mg_score * phase + eg_score * (24 - phase)) / 24;
    (if pos.stm == WHITE { score } else { -score }) + TEMPO
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn castling_goes_by_wing_and_right() {
        crate::tests::init();
        let held = [rights_short(), rights_long()];
        // With a queen on the board, of either side, and without.
        for (men, less) in [("8/3q4/8/8/8/8", 1), ("8/8/8/8/3Q4/8", 1), ("8/8/8/8/8/8", 4)] {
            let lost = [rights_short_lost() / less, rights_long_lost() / less];
            for (rights, worth) in [
                ("KQkq", 0),
                ("KQ", held[0] + held[1] - lost[0] - lost[1]),
                ("Kkq", lost[1] - held[1]),
                ("Qkq", lost[0] - held[0]),
                ("kq", lost[0] + lost[1] - held[0] - held[1]),
                ("-", 0),
            ] {
                let turned = men.split('/').rev().collect::<Vec<_>>().join("/");
                let at = |stm: &str, men: &str| castling(&Position::from_fen(&format!("r3k2r/{men}/R3K2R {stm} {rights} - 0 1")).unwrap());
                assert_eq!((at("w", men), at("b", &turned)), (worth, -worth), "{rights} {men}");
            }
        }
        // A rook gone from home, and a king gone.
        let at = |fen: &str| castling(&Position::from_fen(fen).unwrap());
        assert_eq!(at("4k3/8/8/8/8/8/8/1R2K2R w K - 0 1"), held[0]);
        assert_eq!(at("4k3/8/8/8/8/8/8/R4K1R w - - 0 1"), 0);
    }
}
