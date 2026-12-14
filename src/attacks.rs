//! Attack tables. Leapers are compile-time constants; sliders use a table per
//! square indexed by PEXT (BMI2) or, on CPUs without it, by magic multipliers
//! found at startup.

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

#[derive(Clone, Copy)]
struct Magic {
    mask: u64,
    #[allow(dead_code)]
    magic: u64,
    #[allow(dead_code)]
    shift: u32,
    offset: usize,
}

const EMPTY_MAGIC: Magic = Magic { mask: 0, magic: 0, shift: 0, offset: 0 };
const ROOK_SIZE: usize = 102_400;
const BISHOP_SIZE: usize = 5_248;

static mut ROOK_MAGICS: [Magic; 64] = [EMPTY_MAGIC; 64];
static mut BISHOP_MAGICS: [Magic; 64] = [EMPTY_MAGIC; 64];
static mut ROOK_TABLE: [u64; ROOK_SIZE] = [0; ROOK_SIZE];
static mut BISHOP_TABLE: [u64; BISHOP_SIZE] = [0; BISHOP_SIZE];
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

#[inline(always)]
fn index(m: &Magic, occ: u64) -> usize {
    #[cfg(target_feature = "bmi2")]
    {
        m.offset + unsafe { core::arch::x86_64::_pext_u64(occ, m.mask) } as usize
    }
    #[cfg(not(target_feature = "bmi2"))]
    {
        m.offset + ((occ & m.mask).wrapping_mul(m.magic) >> m.shift) as usize
    }
}

unsafe fn init_slider(table: *mut u64, magics: *mut Magic, dirs: &[(i32, i32); 4]) {
    #[allow(unused_mut, unused_variables)]
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut offset = 0;
    for sq in 0..64 {
        let edges = ((RANK_1 | RANK_8) & !(RANK_1 << (8 * rank_of(sq))))
            | ((FILE_A | FILE_H) & !(FILE_A << file_of(sq)));
        let mask = ray_attacks(sq, 0, dirs) & !edges;
        let bits = mask.count_ones();
        let size = 1usize << bits;

        // Every subset of the mask (carry-rippler) with its true attack set.
        let mut subsets = Vec::with_capacity(size);
        let mut sub = 0u64;
        loop {
            subsets.push((sub, ray_attacks(sq, sub, dirs)));
            sub = sub.wrapping_sub(mask) & mask;
            if sub == 0 {
                break;
            }
        }

        #[allow(unused_mut)]
        let mut m = Magic { mask, magic: 0, shift: 64 - bits, offset };
        #[cfg(not(target_feature = "bmi2"))]
        {
            // Sparse random candidates until one maps every subset without a
            // harmful collision.
            let mut next = || {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed
            };
            let mut used = vec![0u64; size];
            'search: loop {
                m.magic = next() & next() & next();
                if (mask.wrapping_mul(m.magic) >> 56).count_ones() < 6 {
                    continue;
                }
                used.iter_mut().for_each(|u| *u = 0);
                for &(occ, att) in &subsets {
                    let i = index(&m, occ) - offset;
                    if used[i] != 0 && used[i] != att {
                        continue 'search;
                    }
                    used[i] = att;
                }
                break;
            }
        }
        for &(occ, att) in &subsets {
            unsafe { *table.add(index(&m, occ)) = att };
        }
        unsafe { *magics.add(sq) = m };
        offset += size;
    }
}

/// Must run once before any slider lookup. Not thread-safe; call from main.
pub fn init() {
    unsafe {
        init_slider((&raw mut ROOK_TABLE).cast(), (&raw mut ROOK_MAGICS).cast(), &ROOK_DIRS);
        init_slider((&raw mut BISHOP_TABLE).cast(), (&raw mut BISHOP_MAGICS).cast(), &BISHOP_DIRS);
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
    unsafe {
        let m = &*(&raw const ROOK_MAGICS).cast::<Magic>().add(sq);
        *(&raw const ROOK_TABLE).cast::<u64>().add(index(m, occ))
    }
}
#[inline(always)]
pub fn bishop_attacks(sq: usize, occ: u64) -> u64 {
    unsafe {
        let m = &*(&raw const BISHOP_MAGICS).cast::<Magic>().add(sq);
        *(&raw const BISHOP_TABLE).cast::<u64>().add(index(m, occ))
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
