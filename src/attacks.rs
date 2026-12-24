//! Attack tables. Leapers are compile-time constants; sliders use a table per
//! square indexed by PEXT (BMI2, where it is fast) or our precomputed magic
//! multipliers.

// (The path spelled out, so that the programs in consoles/ find it too.)
#[path = "attacks/factors.rs"]
mod factors;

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
const fn rays(dirs: &[(i32, i32); 4]) -> [u64; 64] {
    let mut t = [0u64; 64];
    let mut sq = 0;
    while sq < 64 {
        let mut i = 0;
        while i < 4 {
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

/// Whether the sliders are looked up by PEXT, decided once by `init`.
#[cfg(target_feature = "bmi2")]
static mut FAST_PEXT: bool = true;

/// AMD's processors before Zen 3 (family 0x19) and Hygon's copies of them
/// have PEXT, but take up to hundreds of cycles for it: magic multiplication
/// is far faster there. `leaf0` and `leaf1` are what CPUID says of the maker
/// (ebx) and the family (eax).
#[cfg(target_feature = "bmi2")]
fn fast_pext(leaf0: u32, leaf1: u32) -> bool {
    let amd = [*b"Auth", *b"Hygo"].map(u32::from_le_bytes).contains(&leaf0);
    let family = (leaf1 >> 8 & 15) + (leaf1 >> 20 & 0xFF);
    !amd || family >= 0x19
}

#[inline(always)]
fn index(m: &Magic, occ: u64) -> usize {
    #[cfg(target_feature = "bmi2")]
    {
        if unsafe { FAST_PEXT } {
            m.offset + unsafe { core::arch::x86_64::_pext_u64(occ, m.mask) } as usize
        } else {
            m.offset + ((occ & m.mask).wrapping_mul(m.magic) >> m.shift) as usize
        }
    }
    #[cfg(not(target_feature = "bmi2"))]
    {
        m.offset + ((occ & m.mask).wrapping_mul(m.magic) >> m.shift) as usize
    }
}

unsafe fn init_slider(table: *mut u64, magics: *mut Magic, dirs: &[(i32, i32); 4], factors: &[u64; 64]) {
    let mut offset = 0;
    for sq in 0..64 {
        let edges = ((RANK_1 | RANK_8) & !(RANK_1 << (8 * rank_of(sq))))
            | ((FILE_A | FILE_H) & !(FILE_A << file_of(sq)));
        let mask = ray_attacks(sq, 0, dirs) & !edges;
        let bits = mask.count_ones();
        let size = 1usize << bits;

        let m = Magic { mask, magic: factors[sq], shift: 64 - bits, offset };
        // Fill directly, checking for harmful collisions if geometry changes.
        let mut sub = 0u64;
        loop {
            let att = ray_attacks(sq, sub, dirs);
            let slot = unsafe { &mut *table.add(index(&m, sub)) };
            assert!(*slot == 0 || *slot == att, "slider collision on square {sq}");
            *slot = att;
            sub = sub.wrapping_sub(mask) & mask;
            if sub == 0 {
                break;
            }
        }
        unsafe { *magics.add(sq) = m };
        offset += size;
    }
}

/// Must run once before any slider lookup. Not thread-safe; call from main.
pub fn init() {
    unsafe {
        #[cfg(target_feature = "bmi2")]
        {
            use core::arch::x86_64::__cpuid;
            FAST_PEXT = fast_pext(__cpuid(0).ebx, __cpuid(1).eax);
        }
        init_slider((&raw mut ROOK_TABLE).cast(), (&raw mut ROOK_MAGICS).cast(), &ROOK_DIRS, &factors::ROOK_FACTORS);
        init_slider((&raw mut BISHOP_TABLE).cast(), (&raw mut BISHOP_MAGICS).cast(), &BISHOP_DIRS, &factors::BISHOP_FACTORS);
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
