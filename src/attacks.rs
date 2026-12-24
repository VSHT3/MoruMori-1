//! Attack tables. Leapers are compile-time constants. Sliders are worked out
//! line by line (the known "kindergarten bitboards"): their tables of 9 KB
//! stay in the fastest cache, beside a network that fills the others. One
//! lookup for all lines at once, by PEXT or magic multiplication, needs 840 KB
//! and was slower on every processor measured.

use crate::types::*;

const fn leaper(deltas: &[(i32, i32)]) -> [u64; 64] {
    let mut t = [0u64; 64];
    let mut sq = 0;
    while sq < 64 {
        let (f, r) = ((sq & 7) as i32, (sq >> 3) as i32);
        let mut i = 0;
        while i < deltas.len() {
            let (nf, nr) = (f + deltas[i].0, r + deltas[i].1);
            if nf >= 0 && nf < 8 && nr >= 0 && nr < 8 {
                t[sq] |= 1u64 << (nr * 8 + nf);
            }
            i += 1;
        }
        sq += 1;
    }
    t
}

static KNIGHT_ATT: [u64; 64] =
    leaper(&[(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)]);
static KING_ATT: [u64; 64] =
    leaper(&[(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)]);
static PAWN_ATT: [[u64; 64]; 2] = [leaper(&[(-1, 1), (1, 1)]), leaper(&[(-1, -1), (1, -1)])];

/// Squares a slider reaches from each square on an empty board.
const fn rays(dirs: &[(i32, i32)]) -> [u64; 64] {
    let mut t = [0u64; 64];
    let mut sq = 0;
    while sq < 64 {
        let mut i = 0;
        while i < dirs.len() {
            let (mut f, mut r) = ((sq & 7) as i32 + dirs[i].0, (sq >> 3) as i32 + dirs[i].1);
            while f >= 0 && f < 8 && r >= 0 && r < 8 {
                t[sq] |= 1u64 << (r * 8 + f);
                f += dirs[i].0;
                r += dirs[i].1;
            }
            i += 1;
        }
        sq += 1;
    }
    t
}

static ROOK_RAYS: [u64; 64] = rays(&ROOK_DIRS);
static BISHOP_RAYS: [u64; 64] = rays(&BISHOP_DIRS);

/// Rook attacks on an empty board.
#[inline(always)]
pub fn rook_rays(sq: usize) -> u64 {
    unsafe { *ROOK_RAYS.get_unchecked(sq) }
}
/// Bishop attacks on an empty board.
#[inline(always)]
pub fn bishop_rays(sq: usize) -> u64 {
    unsafe { *BISHOP_RAYS.get_unchecked(sq) }
}

static mut BETWEEN: [[u64; 64]; 64] = [[0; 64]; 64];
static mut LINE: [[u64; 64]; 64] = [[0; 64]; 64];

const ROOK_DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const BISHOP_DIRS: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

fn ray_attacks(sq: usize, occ: u64, dirs: &[(i32, i32); 4]) -> u64 {
    let mut att = 0;
    for &(df, dr) in dirs {
        let (mut f, mut r) = (file_of(sq) as i32 + df, rank_of(sq) as i32 + dr);
        while (0..8).contains(&f) && (0..8).contains(&r) {
            let b = bit((r * 8 + f) as usize);
            att |= b;
            if occ & b != 0 {
                break;
            }
            f += df;
            r += dr;
        }
    }
    att
}

/// Squares a slider on square `at` of a line of eight reaches, for the six
/// inner squares' occupancy (the outer two stop it either way): as a byte
/// repeated on every rank (`up` false), or on the A file (`up` true).
const fn line_table(up: bool) -> [[u64; 64]; 8] {
    let mut t = [[0; 64]; 8];
    let mut i = 0;
    while i < 8 * 64 {
        let (at, occ) = (i / 64, (i % 64) << 1);
        let mut to = 0;
        while to < 8 {
            let (lo, hi) = if to < at { (to, at) } else { (at, to) };
            // The squares strictly between the two.
            let between = (1usize << hi) - 1 & !((2 << lo) - 1);
            if to != at && occ & between == 0 {
                t[at][i % 64] |= if up { 1 << (8 * to) } else { FILE_A << to };
            }
            to += 1;
        }
        i += 1;
    }
    t
}
static ROW: [[u64; 64]; 8] = line_table(false);
static COLUMN: [[u64; 64]; 8] = line_table(true);

/// The two diagonals through each square, without the square.
static DIAGONALS: [[u64; 2]; 64] = {
    let (rising, falling) = (rays(&[(1, 1), (-1, -1)]), rays(&[(1, -1), (-1, 1)]));
    let mut t = [[0; 2]; 64];
    let mut sq = 0;
    while sq < 64 {
        t[sq] = [rising[sq], falling[sq]];
        sq += 1;
    }
    t
};

/// Multiplied by a set with at most one square on each file, brings the
/// files b to g to the highest six bits.
const FILES_UP: u64 = FILE_A << 1;
/// The same for a set on the A file and its ranks 2 to 7.
const RANKS_UP: u64 = {
    let (mut m, mut rank) = (0, 1);
    while rank < 7 {
        m |= 1 << (57 + rank - 8 * rank);
        rank += 1;
    }
    m
};

/// Must run once before `between` and `line` are asked. Not thread-safe; call
/// from main.
pub fn init() {
    unsafe {
        let between: *mut [u64; 64] = (&raw mut BETWEEN).cast();
        let line: *mut [u64; 64] = (&raw mut LINE).cast();
        for a in 0..64 {
            for b in 0..64 {
                if a == b {
                    continue;
                }
                for dirs in [&ROOK_DIRS, &BISHOP_DIRS] {
                    if ray_attacks(a, 0, dirs) & bit(b) != 0 {
                        (*between.add(a))[b] =
                            ray_attacks(a, bit(b), dirs) & ray_attacks(b, bit(a), dirs);
                        (*line.add(a))[b] = (ray_attacks(a, 0, dirs) & ray_attacks(b, 0, dirs))
                            | bit(a)
                            | bit(b);
                    }
                }
            }
        }
    }
}

#[inline(always)]
pub fn pawn_attacks(c: usize, sq: usize) -> u64 {
    unsafe { *PAWN_ATT.get_unchecked(c).get_unchecked(sq) }
}
#[inline(always)]
pub fn knight_attacks(sq: usize) -> u64 {
    unsafe { *KNIGHT_ATT.get_unchecked(sq) }
}
#[inline(always)]
pub fn king_attacks(sq: usize) -> u64 {
    unsafe { *KING_ATT.get_unchecked(sq) }
}
#[inline(always)]
pub fn rook_attacks(sq: usize, occ: u64) -> u64 {
    let (file, first) = (sq & 7, sq & 56);
    unsafe {
        let along = occ >> (first | 1) & 63;
        let up = (occ >> file & FILE_A).wrapping_mul(RANKS_UP) >> 58;
        let row = *ROW.get_unchecked(file).get_unchecked(along as usize) as u8;
        (row as u64) << first | *COLUMN.get_unchecked(first / 8).get_unchecked(up as usize) << file
    }
}
#[inline(always)]
pub fn bishop_attacks(sq: usize, occ: u64) -> u64 {
    unsafe {
        let row = ROW.get_unchecked(sq & 7);
        let along = |line: u64| *row.get_unchecked(((occ & line).wrapping_mul(FILES_UP) >> 58) as usize) & line;
        let [rising, falling] = *DIAGONALS.get_unchecked(sq);
        along(rising) | along(falling)
    }
}
#[inline(always)]
pub fn queen_attacks(sq: usize, occ: u64) -> u64 {
    rook_attacks(sq, occ) | bishop_attacks(sq, occ)
}
/// Attacks of a non-pawn piece type.
#[inline(always)]
pub fn piece_attacks(pt: usize, sq: usize, occ: u64) -> u64 {
    match pt {
        KNIGHT => knight_attacks(sq),
        BISHOP => bishop_attacks(sq, occ),
        ROOK => rook_attacks(sq, occ),
        QUEEN => queen_attacks(sq, occ),
        _ => king_attacks(sq),
    }
}
/// Squares strictly between two aligned squares (empty if not aligned).
#[inline(always)]
pub fn between(a: usize, b: usize) -> u64 {
    unsafe { *(&raw const BETWEEN).cast::<u64>().add(a * 64 + b) }
}
/// The full line through two aligned squares (empty if not aligned).
#[inline(always)]
pub fn line(a: usize, b: usize) -> u64 {
    unsafe { *(&raw const LINE).cast::<u64>().add(a * 64 + b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every square, every occupancy of a slider's own lines, and other pieces
    /// beside them.
    #[test]
    fn sliders_match_walking() {
        let mut other = 0x9E37_79B9_7F4A_7C15u64;
        for sq in 0..64 {
            for (attacks, dirs) in [(rook_attacks as fn(usize, u64) -> u64, &ROOK_DIRS), (bishop_attacks, &BISHOP_DIRS)] {
                let lines = ray_attacks(sq, 0, dirs);
                let mut sub = 0u64;
                loop {
                    other ^= other << 13;
                    other ^= other >> 7;
                    other ^= other << 17;
                    let occ = sub | other & !lines;
                    assert_eq!(attacks(sq, occ), ray_attacks(sq, sub, dirs), "square {sq}, occupied {occ:#x}");
                    sub = sub.wrapping_sub(lines) & lines;
                    if sub == 0 {
                        break;
                    }
                }
            }
        }
    }
}
