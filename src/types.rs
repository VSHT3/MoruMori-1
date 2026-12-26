//! Basic types: squares, pieces, bitboard helpers and the 16-bit move encoding.

// Not every processor has atomic numbers so wide.
#[cfg(not(target_has_atomic = "64"))]
pub use crate::single::lone::{AtomicI64, AtomicU64};
#[cfg(target_has_atomic = "64")]
pub use std::sync::atomic::{AtomicI64, AtomicU64};

pub const WHITE: usize = 0;
pub const BLACK: usize = 1;

pub const PAWN: usize = 0;
pub const KNIGHT: usize = 1;
pub const BISHOP: usize = 2;
pub const ROOK: usize = 3;
pub const QUEEN: usize = 4;
pub const KING: usize = 5;

/// Mailbox value for an empty square. Pieces are `color * 6 + piece_type`.
pub const NO_PIECE: u8 = 12;
pub const NO_SQ: u8 = 64;

pub const FILE_A: u64 = 0x0101_0101_0101_0101;
pub const FILE_H: u64 = FILE_A << 7;
pub const RANK_1: u64 = 0xFF;
pub const RANK_2: u64 = RANK_1 << 8;
pub const RANK_3: u64 = RANK_1 << 16;
pub const RANK_6: u64 = RANK_1 << 40;
pub const RANK_7: u64 = RANK_1 << 48;
pub const RANK_8: u64 = RANK_1 << 56;

pub const MAX_PLY: usize = 128;
pub const MATE: i32 = 32000;
pub const MATE_IN_MAX: i32 = MATE - MAX_PLY as i32;
pub const INF: i32 = 32001;
pub const NO_SCORE: i32 = 32002;

#[inline(always)]
pub const fn bit(sq: usize) -> u64 {
    1u64 << sq
}

#[inline(always)]
pub fn lsb(bb: u64) -> usize {
    bb.trailing_zeros() as usize
}

#[inline(always)]
pub fn pop_lsb(bb: &mut u64) -> usize {
    let s = bb.trailing_zeros() as usize;
    *bb &= *bb - 1;
    s
}

#[inline(always)]
pub const fn file_of(sq: usize) -> usize {
    sq & 7
}

#[inline(always)]
pub const fn rank_of(sq: usize) -> usize {
    sq >> 3
}

/// Rank from the point of view of `c` (0 = own back rank).
#[inline(always)]
pub const fn relative_rank(c: usize, sq: usize) -> usize {
    (sq >> 3) ^ (c * 7)
}

#[inline(always)]
pub const fn make_piece(c: usize, pt: usize) -> u8 {
    (c * 6 + pt) as u8
}

/// The type of a piece from its code (not `NO_PIECE`): the remainder by six
/// without the multiplications of a division.
#[inline(always)]
pub fn type_of(piece: usize) -> usize {
    debug_assert!(piece < NO_PIECE as usize);
    piece.min(piece.wrapping_sub(6))
}

pub fn square_name(sq: usize) -> String {
    let mut s = String::with_capacity(2);
    s.push((b'a' + file_of(sq) as u8) as char);
    s.push((b'1' + rank_of(sq) as u8) as char);
    s
}

// Move flags.
pub const QUIET: u16 = 0;
pub const DOUBLE_PUSH: u16 = 1;
pub const KING_CASTLE: u16 = 2;
pub const QUEEN_CASTLE: u16 = 3;
pub const CAPTURE: u16 = 4;
pub const EN_PASSANT: u16 = 5;
pub const PROMO: u16 = 8; // + (piece - KNIGHT)
pub const PROMO_CAPTURE: u16 = 12;

/// from (6 bits) | to (6 bits) | flag (4 bits). Zero is "no move" (a1a1).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Move(pub u16);

impl Move {
    pub const NONE: Move = Move(0);

    #[inline(always)]
    pub const fn new(from: usize, to: usize, flag: u16) -> Move {
        Move(from as u16 | (to as u16) << 6 | flag << 12)
    }
    #[inline(always)]
    pub const fn from(self) -> usize {
        (self.0 & 63) as usize
    }
    #[inline(always)]
    pub const fn to(self) -> usize {
        (self.0 >> 6 & 63) as usize
    }
    #[inline(always)]
    pub const fn flag(self) -> u16 {
        self.0 >> 12
    }
    #[inline(always)]
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }
    #[inline(always)]
    pub const fn is_capture(self) -> bool {
        self.0 & (CAPTURE << 12) != 0
    }
    #[inline(always)]
    pub const fn is_promo(self) -> bool {
        self.0 & (PROMO << 12) != 0
    }
    #[inline(always)]
    pub const fn is_en_passant(self) -> bool {
        self.flag() == EN_PASSANT
    }
    #[inline(always)]
    pub const fn is_castle(self) -> bool {
        self.flag() == KING_CASTLE || self.flag() == QUEEN_CASTLE
    }
    /// Captures and promotions: the moves quiescence search looks at.
    #[inline(always)]
    pub const fn is_noisy(self) -> bool {
        self.0 & ((CAPTURE | PROMO) << 12) != 0
    }
    #[inline(always)]
    pub const fn promo_type(self) -> usize {
        (self.flag() & 3) as usize + KNIGHT
    }
    /// Number of the from/to pair, for butterfly-indexed tables: the squares
    /// one piece can go to lie together there.
    #[inline(always)]
    pub const fn from_to(self) -> usize {
        self.from() << 6 | self.to()
    }

    pub fn to_uci(self) -> String {
        if self.is_none() {
            return "0000".into();
        }
        let mut s = square_name(self.from());
        s.push_str(&square_name(self.to()));
        if self.is_promo() {
            s.push(b"nbrq"[self.promo_type() - KNIGHT] as char);
        }
        s
    }
}

pub const MAX_MOVES: usize = 256;

/// How many moves `MoveList` may write past the last one.
const SPARE: usize = if cfg!(avx512) { 32 } else { 8 };

#[cfg(avx512)]
static SQUARES: [u8; 64] = {
    let mut t = [0; 64];
    let mut i = 0;
    while i < 64 {
        t[i] = i as u8;
        i += 1;
    }
    t
};

/// Fixed-capacity move list (no position has more than 218 legal moves).
/// Slots at and beyond `len` are uninitialised and never read.
pub struct MoveList {
    /// With room for what `extend_to` writes past the last move.
    moves: [std::mem::MaybeUninit<Move>; MAX_MOVES + SPARE],
    pub len: usize,
}

impl MoveList {
    #[inline(always)]
    pub fn new() -> Self {
        MoveList { moves: [std::mem::MaybeUninit::uninit(); MAX_MOVES + SPARE], len: 0 }
    }
    #[inline(always)]
    pub fn push(&mut self, m: Move) {
        debug_assert!(self.len < MAX_MOVES);
        unsafe { self.moves.get_unchecked_mut(self.len).write(m) };
        self.len += 1;
    }
    /// Append the moves from `from` with flag `flag` to every square of
    /// `set` (a piece's reach, at most 27), lowest first.
    #[inline(always)]
    pub fn extend_to(&mut self, set: u64, from: usize, flag: u16) {
        // A piece can seldom capture on more than two squares.
        #[cfg(not(avx512))]
        if flag == CAPTURE {
            self.extend::<2>(set, |to| Move::new(from, to, flag));
        } else {
            self.extend::<4>(set, |to| Move::new(from, to, flag));
        }
        // All at once: the numbers of the squares in the set, closed up, and
        // 32 moves in a register.
        #[cfg(avx512)]
        unsafe {
            use core::arch::x86_64::*;
            const { assert!(SPARE >= 32 && std::mem::size_of::<Move>() == 2) };
            debug_assert!(set.count_ones() <= 32 && self.len + set.count_ones() as usize <= MAX_MOVES);
            let squares = _mm512_maskz_compress_epi8(set, _mm512_loadu_si512(SQUARES.as_ptr().cast()));
            let to = _mm512_slli_epi16::<6>(_mm512_cvtepu8_epi16(_mm512_castsi512_si256(squares)));
            let moves = _mm512_or_si512(to, _mm512_set1_epi16(Move::new(from, 0, flag).0 as i16));
            _mm512_storeu_si512(self.moves.as_mut_ptr().add(self.len).cast(), moves);
            self.len += set.count_ones() as usize;
        }
    }
    /// Append `f(sq)` for every square of `set`, lowest first, written `N`
    /// at a time whatever their number: how many there are is random, and a
    /// loop that has to guess its end costs more than the writes.
    #[cfg(not(avx512))]
    #[inline(always)]
    fn extend<const N: usize>(&mut self, mut set: u64, f: impl Fn(usize) -> Move) {
        let end = self.len + set.count_ones() as usize;
        debug_assert!(end <= MAX_MOVES);
        let mut at = self.len;
        loop {
            for k in 0..N {
                let sq = (set.trailing_zeros() & 63) as usize;
                set &= set.wrapping_sub(1);
                unsafe { self.moves.get_unchecked_mut(at + k).write(f(sq)) };
            }
            at += N;
            if at >= end {
                break;
            }
        }
        self.len = end;
    }
    #[inline(always)]
    pub fn get(&self, i: usize) -> Move {
        debug_assert!(i < self.len);
        unsafe { self.moves.get_unchecked(i).assume_init() }
    }
    /// Overwrite a slot at or below `len` (the picker parks losing captures
    /// at the front of the list this way).
    #[inline(always)]
    pub fn set(&mut self, i: usize, m: Move) {
        debug_assert!(i < self.len);
        unsafe { self.moves.get_unchecked_mut(i).write(m) };
    }
    #[inline(always)]
    pub fn swap(&mut self, a: usize, b: usize) {
        debug_assert!(a < self.len && b < self.len);
        unsafe {
            let p = self.moves.as_mut_ptr();
            std::ptr::swap(p.add(a), p.add(b));
        }
    }
    /// The moves from `i` on, eight of them readable whatever `len` is: those
    /// past the last one are made to be `Move::NONE`.
    #[cfg(target_feature = "avx2")]
    #[inline(always)]
    pub fn padded(&mut self) -> *const Move {
        const { assert!(SPARE >= 8) };
        unsafe { self.moves.as_mut_ptr().add(self.len).cast::<[Move; 8]>().write([Move::NONE; 8]) };
        self.moves.as_ptr().cast()
    }
    #[inline(always)]
    pub fn as_slice(&self) -> &[Move] {
        // The first `len` slots are initialised by `push`.
        unsafe { std::slice::from_raw_parts(self.moves.as_ptr().cast::<Move>(), self.len) }
    }
}
