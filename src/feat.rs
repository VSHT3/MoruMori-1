//! Attack facts about a position, for measuring what the network still does
//! not know (`attackfacts` command, tune build only).

use crate::attacks::*;
use crate::position::Position;
use crate::types::*;

pub const FACTS: usize = 32;
const A: u64 = 0x0101_0101_0101_0101;
const H: u64 = A << 7;

struct Maps {
    pawn: u64,
    by: [u64; 6],
    all: u64,
    twice: u64,
}

fn pawn_hits(c: usize, p: u64) -> (u64, u64) {
    if c == WHITE { ((p & !A) << 7, (p & !H) << 9) } else { ((p & !H) >> 7, (p & !A) >> 9) }
}

fn maps(pos: &Position, c: usize) -> Maps {
    let (l, r) = pawn_hits(c, pos.piece_bb(c, PAWN));
    let mut m = Maps { pawn: l | r, by: [0; 6], all: l | r, twice: l & r };
    m.by[PAWN] = l | r;
    for pt in KNIGHT..=KING {
        let mut b = pos.piece_bb(c, pt);
        while b != 0 {
            let a = piece_attacks(pt, pop_lsb(&mut b), pos.occ());
            m.twice |= m.all & a;
            m.all |= a;
            m.by[pt] |= a;
        }
    }
    m
}

/// What side `c` has going for it against the other side.
fn side(pos: &Position, c: usize, me: &Maps, en: &Maps) -> [i8; FACTS] {
    let mut f = [0u32; FACTS];
    let e = c ^ 1;
    let occ = pos.occ();
    let (own, theirs) = (pos.colors[c], pos.colors[e]);
    let t = |pt| pos.piece_bb(e, pt);
    let minors = t(KNIGHT) | t(BISHOP);
    let cheap = me.pawn | me.by[KNIGHT] | me.by[BISHOP];
    f[0] = (me.pawn & minors).count_ones();
    f[1] = (cheap & t(ROOK)).count_ones();
    f[2] = ((cheap | me.by[ROOK]) & t(QUEEN)).count_ones();
    let loose = me.all & !en.all;
    f[3] = (loose & t(PAWN)).count_ones();
    f[4] = (loose & minors & !me.pawn).count_ones();
    f[5] = (loose & t(ROOK) & !cheap).count_ones();
    f[6] = (me.twice & en.all & !en.twice & theirs & !t(PAWN) & !t(KING)).count_ones();
    let ek = pos.king_sq(e);
    let ring = king_attacks(ek) | bit(ek);
    let (ray_r, ray_b) = (rook_attacks(ek, occ), bishop_attacks(ek, occ));
    let unsafe_for = [0, en.pawn, en.pawn, en.pawn | en.by[KNIGHT] | en.by[BISHOP], en.all & !en.by[QUEEN] & !en.by[KING]];
    for pt in KNIGHT..=QUEEN {
        let mut b = pos.piece_bb(c, pt);
        while b != 0 {
            let sq = pop_lsb(&mut b);
            let a = piece_attacks(pt, sq, occ);
            let safe = a & !own & !unsafe_for[pt];
            f[6 + pt] += safe.count_ones();
            let near = (a & ring).count_ones();
            f[11] += near;
            f[12] += (near > 0) as u32;
            if safe.count_ones() <= 1 && (en.all & bit(sq) != 0 || pt == QUEEN) {
                f[29] += 1;
            }
            if pt == KNIGHT {
                let prey = t(QUEEN) | t(ROOK) | t(KING) | (theirs & !t(PAWN) & !en.all);
                let mut to = a & !own & (!en.all | (me.all & !en.pawn & !en.by[KNIGHT] & !en.by[BISHOP] & en.by[KING]));
                while to != 0 {
                    f[26] += ((knight_attacks(pop_lsb(&mut to)) & prey).count_ones() >= 2) as u32;
                }
            }
        }
    }
    f[13] = (ring & me.all & !(en.all & !en.by[KING])).count_ones();
    let ok = !own & (!en.all | (me.twice & en.by[KING] & !(en.twice)));
    f[14] = (knight_attacks(ek) & me.by[KNIGHT] & ok).count_ones();
    f[15] = (ray_b & me.by[BISHOP] & ok).count_ones();
    f[16] = (ray_r & me.by[ROOK] & ok).count_ones();
    f[17] = ((ray_r | ray_b) & me.by[QUEEN] & ok).count_ones();
    let rooks = pos.piece_bb(c, ROOK) | pos.piece_bb(c, QUEEN);
    let bishops = pos.piece_bb(c, BISHOP) | pos.piece_bb(c, QUEEN);
    let mut aim = (rook_rays(ek) & rooks) | (bishop_rays(ek) & bishops);
    while aim != 0 {
        let between = between(ek, pop_lsb(&mut aim)) & occ;
        if between.count_ones() == 1 {
            f[18] += (between & theirs & !t(PAWN) != 0) as u32;
            f[19] += (between & t(PAWN) != 0) as u32;
            f[20] += (between & own != 0) as u32;
        }
    }
    let mut prey = t(QUEEN) | t(ROOK);
    while prey != 0 {
        let sq = pop_lsb(&mut prey);
        let mut aim = bishop_rays(sq) & pos.piece_bb(c, BISHOP);
        if t(QUEEN) & bit(sq) != 0 {
            aim |= rook_rays(sq) & pos.piece_bb(c, ROOK);
        }
        while aim != 0 {
            let between = between(sq, pop_lsb(&mut aim)) & occ;
            f[21] += (between.count_ones() == 1 && between & !pos.pieces[PAWN] != 0) as u32;
        }
    }
    let mut pawns = pos.piece_bb(c, PAWN);
    while pawns != 0 {
        let sq = pop_lsb(&mut pawns);
        let (file, rank) = (file_of(sq), relative_rank(c, sq));
        let files = (A << file) | if file > 0 { A << (file - 1) } else { 0 } | if file < 7 { A << (file + 1) } else { 0 };
        let ahead = if c == WHITE { !0u64 << (8 * (rank_of(sq) + 1)) } else { (1u64 << (8 * rank_of(sq))) - 1 };
        if t(PAWN) & files & ahead == 0 && rank >= 3 && rank < 7 {
            let stop = if c == WHITE { sq + 8 } else { sq - 8 };
            let weight = rank as u32 - 2;
            let path = (A << file) & ahead;
            f[22] += weight * (path & (occ | en.all) == 0) as u32;
            f[23] += weight * (theirs & bit(stop) != 0) as u32;
            f[24] += weight * ((occ | (en.all & !me.all)) & bit(stop) == 0) as u32;
            f[30] += weight * (me.all & bit(sq) == 0 && en.all & bit(sq) != 0) as u32;
        }
    }
    let p = pos.piece_bb(c, PAWN);
    let push = (if c == WHITE { p << 8 } else { p >> 8 }) & !occ & !en.pawn & (me.all | !en.all);
    let (l, r) = pawn_hits(c, push);
    f[25] = ((l | r) & (theirs & !t(PAWN)) & !me.pawn).count_ones();
    f[27] = (me.all & !en.all).count_ones();
    let escape = king_attacks(ek) & !theirs & !me.all;
    f[28] = escape.count_ones();
    f[31] = (escape == 0) as u32 * (me.by[ROOK] | me.by[QUEEN] != 0) as u32;
    f.map(|v| v.min(127) as i8)
}

/// Facts for the side to move, then for the other side.
pub fn facts(pos: &Position) -> [i8; 2 * FACTS] {
    let us = pos.stm;
    let (m, e) = (maps(pos, us), maps(pos, us ^ 1));
    let mut out = [0; 2 * FACTS];
    out[..FACTS].copy_from_slice(&side(pos, us, &m, &e));
    out[FACTS..].copy_from_slice(&side(pos, us ^ 1, &e, &m));
    out
}

/// `attackfacts IN(.bin|.fen) OUT`: 64 signed bytes per position.
pub fn run(args: &[String]) {
    let data = std::fs::read(&args[0]).expect("input");
    let out: Vec<i8> = if args[0].ends_with(".fen") {
        let text = std::str::from_utf8(&data).expect("text");
        text.lines().flat_map(|f| facts(&Position::from_fen(f).expect("fen"))).collect()
    } else {
        data.chunks_exact(32).flat_map(|r| facts(&crate::relabel::record_position(r))).collect()
    };
    std::fs::write(&args[1], unsafe { std::slice::from_raw_parts(out.as_ptr() as *const u8, out.len()) }).expect("output");
}
