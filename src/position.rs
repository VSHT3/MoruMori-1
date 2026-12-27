//! Board state, make-move, move generation, legality and static exchange
//! evaluation. Positions are small `Copy` values: the search copies and makes
//! rather than unmaking.

use crate::attacks::*;
use crate::params::f_g4_uncover;
use crate::types::*;

pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

pub const WK: u8 = 1;
pub const WQ: u8 = 2;
pub const BK: u8 = 4;
pub const BQ: u8 = 8;

/// Castling rights that survive a move touching each square, in normal chess.
const CASTLE_MASK: [u8; 64] = {
    let mut m = [15u8; 64];
    m[0] = 15 & !WQ;
    m[4] = 15 & !(WK | WQ);
    m[7] = 15 & !WK;
    m[56] = 15 & !BQ;
    m[60] = 15 & !(BK | BQ);
    m[63] = 15 & !BK;
    m
};

struct Zobrist {
    piece: [[u64; 64]; 12],
    castle: [u64; 16],
    ep: [u64; 8],
    side: u64,
    /// By right and file: the rook of a right in Chess960.
    rook: [[u64; 8]; 4],
}

const fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

static ZOBRIST: Zobrist = {
    let mut s = 0x4D6F_7267_616E_6121u64;
    let mut z = Zobrist { piece: [[0; 64]; 12], castle: [0; 16], ep: [0; 8], side: 0, rook: [[0; 8]; 4] };
    let mut p = 0;
    while p < 12 {
        let mut sq = 0;
        while sq < 64 {
            z.piece[p][sq] = splitmix(&mut s);
            sq += 1;
        }
        p += 1;
    }
    let mut i = 1; // castle[0] stays 0 so "no rights" contributes nothing
    while i < 16 {
        z.castle[i] = splitmix(&mut s);
        i += 1;
    }
    i = 0;
    while i < 8 {
        z.ep[i] = splitmix(&mut s);
        i += 1;
    }
    z.side = splitmix(&mut s);
    i = 0;
    while i < 32 {
        z.rook[i / 8][i % 8] = splitmix(&mut s);
        i += 1;
    }
    z
};

/// Keys that set the hash table's entries apart by how far the fifty-move
/// counter has run: the same placement is worth less, and in the end nothing,
/// as the draw comes near. One step for every ten half-moves from the
/// twentieth on, so that ordinary transpositions still meet.
static COUNTER_KEYS: [u64; 10] = {
    let mut s = 0x4D6F_7275_4D6F_7269u64;
    let mut k = [0; 10];
    let mut i = 1;
    while i < 10 {
        k[i] = splitmix(&mut s);
        i += 1;
    }
    k
};

#[inline(always)]
fn counter_key(halfmove: usize) -> u64 {
    COUNTER_KEYS[(halfmove / 10).clamp(1, 10) - 1]
}

/// Cuckoo tables of reversible moves (after Marcel van Kervinck): for every
/// non-pawn piece and pair of squares it can move between on an empty board,
/// the hash change of that move, `piece[a] ^ piece[b] ^ side`, and the two
/// squares. 3668 entries in 8192 slots; each key sits in one of its two slots.
const CUCKOO_SLOTS: usize = 8192;
static mut CUCKOO_KEYS: [u64; CUCKOO_SLOTS] = [0; CUCKOO_SLOTS];
/// `a | b << 6` for the entry's two squares; 0 marks an empty slot.
static mut CUCKOO_SQUARES: [u16; CUCKOO_SLOTS] = [0; CUCKOO_SLOTS];

#[inline(always)]
fn cuckoo_h1(key: u64) -> usize {
    (key & 0x1FFF) as usize
}

#[inline(always)]
fn cuckoo_h2(key: u64) -> usize {
    ((key >> 16) & 0x1FFF) as usize
}

#[inline(always)]
fn cuckoo_key(slot: usize) -> u64 {
    unsafe { *(&raw const CUCKOO_KEYS).cast::<u64>().add(slot) }
}

#[inline(always)]
fn cuckoo_squares(slot: usize) -> usize {
    unsafe { *(&raw const CUCKOO_SQUARES).cast::<u16>().add(slot) as usize }
}

/// Fills the cuckoo tables and returns the number of entries. Must run after
/// `attacks::init` and before any search. Not thread-safe; call from main.
pub fn init_cuckoo() -> usize {
    let keys: *mut u64 = (&raw mut CUCKOO_KEYS).cast();
    let squares: *mut u16 = (&raw mut CUCKOO_SQUARES).cast();
    let mut count = 0;
    unsafe {
        for slot in 0..CUCKOO_SLOTS {
            *keys.add(slot) = 0;
            *squares.add(slot) = 0;
        }
        for piece in 0..12 {
            let pt = piece % 6;
            if pt == PAWN {
                continue;
            }
            for a in 0..64 {
                for b in a + 1..64 {
                    if piece_attacks(pt, a, 0) & bit(b) == 0 {
                        continue;
                    }
                    let mut key = ZOBRIST.piece[piece][a] ^ ZOBRIST.piece[piece][b] ^ ZOBRIST.side;
                    let mut sq = (a | b << 6) as u16;
                    let mut slot = cuckoo_h1(key);
                    // Take the slot; whatever held it moves to its other slot.
                    for _ in 0..CUCKOO_SLOTS {
                        std::mem::swap(&mut *keys.add(slot), &mut key);
                        std::mem::swap(&mut *squares.add(slot), &mut sq);
                        if sq == 0 {
                            break;
                        }
                        slot = if slot == cuckoo_h1(key) { cuckoo_h2(key) } else { cuckoo_h1(key) };
                    }
                    assert!(sq == 0, "cuckoo tables full");
                    count += 1;
                }
            }
        }
    }
    count
}

/// Moves of the pieces in `from_bb`, whose attacks are given by `attacks`:
/// for each piece in square order, captures then quiet moves.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn piece_moves(
    list: &mut MoveList,
    mut from_bb: u64,
    mask: u64,
    theirs: u64,
    empty: u64,
    noisy: bool,
    quiet: bool,
    attacks: impl Fn(usize) -> u64,
) {
    while from_bb != 0 {
        let from = pop_lsb(&mut from_bb);
        let att = attacks(from) & mask;
        if noisy {
            list.extend_to(att & theirs, from, CAPTURE);
        }
        if quiet {
            list.extend_to(att & empty, from, QUIET);
        }
    }
}

pub const SEE_VALUE: [i32; 7] = [100, 320, 330, 500, 950, 0, 0];

/// The same by mailbox code, nothing for an empty square. Sixteen entries, so
/// that four bits of a code need no bounds check.
const WORTH: [i32; 16] = {
    let mut t = [0; 16];
    let mut piece = 0;
    while piece < NO_PIECE as usize {
        t[piece] = SEE_VALUE[piece % 6];
        piece += 1;
    }
    t
};

#[derive(Clone, Copy)]
pub struct Position {
    pub pieces: [u64; 6],
    pub colors: [u64; 2],
    pub board: [u8; 64],
    pub stm: usize,
    pub castling: u8,
    /// 0 while king and rooks castle from where they stand in normal chess;
    /// else (Chess960) `APART` and the files of the four rooks that the
    /// castling rights speak of, three bits each in the order of the rights.
    pub apart: u16,
    pub ep: u8,
    pub halfmove: u8,
    pub fullmove: u16,
    pub hash: u64,
    /// Hash of pawns only, and of each side's non-pawn pieces: keys for the
    /// evaluation-correction tables.
    pub pawn_hash: u64,
    pub nonpawn_hash: [u64; 2],
    /// Hash of knights, bishops and kings.
    pub minor_hash: u64,
    /// Enemy pieces giving check to the side to move.
    pub checkers: u64,
    /// Side-to-move pieces pinned to their own king.
    pub pinned: u64,
}

/// Set in `Position::apart` unless it is 0.
const APART: u16 = 1 << 15;
/// `Position::apart` without `APART` for the rooks of normal chess.
const AT_HOME: u16 = 7 | 7 << 6;

/// All-ones for the piece types that belong to `minor_hash` and `pawn_hash`.
const IN_MINOR_HASH: [u64; 6] = [0, !0, !0, 0, 0, !0];
const IN_PAWN_HASH: [u64; 6] = [!0, 0, 0, 0, 0, 0];

impl Position {
    pub fn startpos() -> Self {
        Self::from_fen(START_FEN).unwrap()
    }

    /// Reads a FEN. Castling rights are the KQkq of normal chess, which count
    /// only if king and rook are at home, or the files of the rooks
    /// ("HAha", Shredder-FEN), which allow Chess960.
    pub fn from_fen(fen: &str) -> Result<Self, String> {
        Self::read_fen(fen, false)
    }

    /// As `from_fen`; with `chess960` KQkq mean the outermost rook on that
    /// side of the king (X-FEN), wherever the two stand.
    pub fn read_fen(fen: &str, chess960: bool) -> Result<Self, String> {
        let mut p = Position {
            pieces: [0; 6],
            colors: [0; 2],
            board: [NO_PIECE; 64],
            stm: WHITE,
            castling: 0,
            apart: 0,
            ep: NO_SQ,
            halfmove: 0,
            fullmove: 1,
            hash: 0,
            pawn_hash: 0,
            nonpawn_hash: [0; 2],
            minor_hash: 0,
            checkers: 0,
            pinned: 0,
        };
        let mut parts = fen.split_whitespace();
        let placement = parts.next().ok_or("empty FEN")?;
        let (mut file, mut rank) = (0i32, 7i32);
        for ch in placement.chars() {
            match ch {
                '/' => {
                    file = 0;
                    rank -= 1;
                }
                '1'..='8' => file += ch as i32 - '0' as i32,
                _ => {
                    let pt = "pnbrqk"
                        .find(ch.to_ascii_lowercase())
                        .ok_or_else(|| format!("bad piece '{ch}'"))?;
                    if !(0..8).contains(&file) || !(0..8).contains(&rank) {
                        return Err("piece placement off the board".into());
                    }
                    let c = if ch.is_ascii_uppercase() { WHITE } else { BLACK };
                    p.add_piece(c, pt, (rank * 8 + file) as usize);
                    file += 1;
                }
            }
        }
        for c in [WHITE, BLACK] {
            if (p.pieces[KING] & p.colors[c]).count_ones() != 1 {
                return Err("each side needs exactly one king".into());
            }
            // Only material a game can reach: at most eight pawns, and a
            // piece beyond the starting set for each pawn gone. Move lists
            // hold MAX_MOVES and are filled unchecked, which such material
            // stays far below (218 legal moves at most); ten queens need not.
            let count = |pt: usize| (p.pieces[pt] & p.colors[c]).count_ones() as i32;
            let promoted = (count(KNIGHT) - 2).max(0)
                + (count(BISHOP) - 2).max(0)
                + (count(ROOK) - 2).max(0)
                + (count(QUEEN) - 1).max(0);
            if count(PAWN) > 8 || promoted > 8 - count(PAWN) {
                return Err("more pieces than a game can reach".into());
            }
        }
        if p.pieces[PAWN] & (RANK_1 | RANK_8) != 0 {
            return Err("pawn on the first or last rank".into());
        }
        p.stm = match parts.next() {
            Some("w") | None => WHITE,
            Some("b") => BLACK,
            Some(s) => return Err(format!("bad side to move '{s}'")),
        };
        for ch in parts.next().unwrap_or("-").chars() {
            p.grant_castling(ch, chess960);
        }
        p.settle_castling(p.castling);
        if let Some(s) = parts.next() {
            let b = s.as_bytes();
            if b.len() == 2 && (b'a'..=b'h').contains(&b[0]) && (b[1] == b'3' || b[1] == b'6') {
                let sq = ((b[1] - b'1') * 8 + (b[0] - b'a')) as usize;
                // Keep the square only if a capture is really available, so
                // identical positions always hash identically, and only if a
                // pawn has just passed it: taking one that is not there
                // corrupts the board.
                let passed = relative_rank(p.stm, sq) == 5
                    && p.board[sq] == NO_PIECE
                    && p.board[sq ^ 8] == make_piece(p.stm ^ 1, PAWN);
                if passed && pawn_attacks(p.stm ^ 1, sq) & p.pieces[PAWN] & p.colors[p.stm] != 0 {
                    p.ep = sq as u8;
                }
            }
        }
        p.halfmove = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0).min(255) as u8;
        p.fullmove = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);

        if p.stm == BLACK {
            p.hash ^= ZOBRIST.side;
        }
        p.hash ^= p.castling_key();
        p.update_check_info();
        p.settle_en_passant();
        if p.attacked_by(p.king_sq(p.stm ^ 1), p.stm, p.occ()) {
            return Err("side not to move is in check".into());
        }
        Ok(p)
    }

    /// Enter the castling right that `ch` stands for in a FEN, if king and
    /// rook are where it needs them.
    #[cold]
    fn grant_castling(&mut self, ch: char, chess960: bool) {
        let c = if ch.is_ascii_uppercase() { WHITE } else { BLACK };
        let ksq = self.king_sq(c);
        let king = file_of(ksq);
        // The king starts between its rooks.
        if ksq >> 3 != c * 7 || king == 0 || king == 7 {
            return;
        }
        let rooks = (self.piece_bb(c, ROOK) >> (c * 56)) as u8;
        let rook = match ch.to_ascii_lowercase() {
            'k' if chess960 && rooks != 0 => 7 - rooks.leading_zeros() as usize,
            'q' if chess960 && rooks != 0 => rooks.trailing_zeros() as usize,
            'k' if king == 4 => 7,
            'q' if king == 4 => 0,
            f @ 'a'..='h' => f as usize - 'a' as usize,
            _ => return,
        };
        let wrong_side = matches!(ch, 'K' | 'k') && rook < king || matches!(ch, 'Q' | 'q') && rook > king;
        if rooks >> rook & 1 == 0 || wrong_side {
            return;
        }
        let right = c * 2 + (rook < king) as usize;
        self.castling |= 1 << right;
        self.apart = self.apart & !(7 << (3 * right)) | (rook as u16) << (3 * right);
    }

    /// Set `castling`, and `apart` by whether any of these rights needs more
    /// than normal chess, so that a position is the same however it came up.
    #[cold]
    fn settle_castling(&mut self, rights: u8) {
        self.castling = rights;
        let at_home = (0..4).filter(|r| rights >> r & 1 != 0).all(|r| {
            file_of(self.king_sq(r / 2)) == 4 && self.apart >> (3 * r) & 7 == AT_HOME >> (3 * r) & 7
        });
        self.apart = if at_home { 0 } else { self.apart | APART };
    }

    /// What the castling rights are in `hash`: in Chess960 also which rooks
    /// they speak of, or two boards that differ in that alone would pass for one.
    fn castling_key(&self) -> u64 {
        let mut key = ZOBRIST.castle[self.castling as usize];
        if self.apart != 0 {
            for r in (0..4).filter(|r| self.castling >> r & 1 != 0) {
                key ^= ZOBRIST.rook[r][file_of(self.rook_of_right(r))];
            }
        }
        key
    }

    /// The square of the rook that castling right `right` (0 to 3: white's
    /// two, black's two, the h-side first) belongs to; Chess960 only.
    #[inline]
    fn rook_of_right(&self, right: usize) -> usize {
        right / 2 * 56 + (self.apart >> (3 * right) & 7) as usize
    }

    /// The rooks that may still castle, by their squares.
    #[inline]
    pub fn castling_rooks(&self) -> u64 {
        const CORNERS: [u64; 16] = {
            let corners = [bit(7), bit(0), bit(63), bit(56)];
            let (mut of, mut rights) = ([0; 16], 0);
            while rights < 16 {
                let mut r = 0;
                while r < 4 {
                    of[rights] |= if rights >> r & 1 != 0 { corners[r] } else { 0 };
                    r += 1;
                }
                rights += 1;
            }
            of
        };
        if self.apart != 0 {
            return (0..4).filter(|r| self.castling >> r & 1 != 0).fold(0, |rooks, r| rooks | bit(self.rook_of_right(r)));
        }
        CORNERS[self.castling as usize]
    }

    /// Those of `castling_rooks` that may no longer after `mv`: the mover's
    /// if its king goes, castling or not, one that goes, and one that is taken.
    #[inline]
    pub fn castling_lost(&self, mv: Move) -> u64 {
        let king = type_of(self.piece_on(mv.from())) == KING;
        self.castling_rooks() & (if king { self.colors[self.stm] } else { 0 } | bit(mv.from()) | bit(mv.to()))
    }

    /// Where the rook of the castling move `mv` stands and where it goes.
    #[inline]
    pub fn castling_rook(&self, mv: Move) -> (usize, usize) {
        let to = mv.to();
        let h_side = mv.flag() == KING_CASTLE;
        let from = if self.apart != 0 {
            self.rook_of_right(self.stm * 2 + !h_side as usize)
        } else if h_side {
            to + 1
        } else {
            to - 2
        };
        (from, if h_side { to - 1 } else { to + 1 })
    }

    /// `castling` after a move of a piece of type `pt` in Chess960.
    #[cold]
    fn rights_after(&self, pt: usize, from: usize, to: usize) -> u8 {
        let mut rights = self.castling;
        if pt == KING {
            rights &= !(3 << (2 * self.stm));
        }
        for r in 0..4 {
            let rook = self.rook_of_right(r);
            if rook == from || rook == to {
                rights &= !(1 << r);
            }
        }
        rights
    }

    /// Put king and rook where castling leads in Chess960, whatever `make`
    /// has done with the king: either may stay, or go to the other's square.
    #[cold]
    fn castle_apart(&mut self, mv: Move) {
        let us = self.stm;
        let (from, to) = (mv.from(), mv.to());
        let (rook_from, rook_to) = self.castling_rook(mv);
        self.pieces[KING] = self.pieces[KING] & !bit(from) | bit(to);
        self.pieces[ROOK] = self.pieces[ROOK] & !bit(rook_from) | bit(rook_to);
        self.colors[us] = self.colors[us] & !(bit(from) | bit(rook_from)) | bit(to) | bit(rook_to);
        self.board[from] = NO_PIECE;
        self.board[rook_from] = NO_PIECE;
        self.board[to] = make_piece(us, KING);
        self.board[rook_to] = make_piece(us, ROOK);
        let keys = &ZOBRIST.piece[us * 6 + ROOK];
        self.change_hash(us, ROOK, keys[rook_from] ^ keys[rook_to]);
    }

    /// The position without the king and the rook that castle with `mv`.
    #[cfg_attr(not(threats), allow(dead_code))]
    pub fn without_castlers(&self, mv: Move) -> Position {
        let mut p = *self;
        p.remove_piece(self.stm, KING, mv.from());
        p.remove_piece(self.stm, ROOK, self.castling_rook(mv).0);
        p
    }

    /// The position in FEN; Chess960 rights by the files of the rooks
    /// (Shredder-FEN), which say the same to every reader.
    pub fn fen(&self) -> String {
        self.write_fen(false)
    }

    /// The position in X-FEN: KQkq also in Chess960, and the file only of a
    /// rook that has another of its colour farther out.
    pub fn x_fen(&self) -> String {
        self.write_fen(true)
    }

    fn write_fen(&self, x_fen: bool) -> String {
        let mut s = String::new();
        for rank in (0..8).rev() {
            let mut empty = 0;
            for file in 0..8 {
                let pc = self.board[rank * 8 + file];
                if pc == NO_PIECE {
                    empty += 1;
                    continue;
                }
                if empty > 0 {
                    s.push((b'0' + empty) as char);
                    empty = 0;
                }
                s.push(b"PNBRQKpnbrqk"[pc as usize] as char);
            }
            if empty > 0 {
                s.push((b'0' + empty) as char);
            }
            if rank > 0 {
                s.push('/');
            }
        }
        s.push_str(if self.stm == WHITE { " w " } else { " b " });
        if self.castling == 0 {
            s.push('-');
        } else {
            for (r, ch) in ['K', 'Q', 'k', 'q'].into_iter().enumerate() {
                if self.castling >> r & 1 == 0 {
                    continue;
                }
                let (c, file) = (r / 2, self.rook_of_right(r) & 7);
                let rooks = (self.piece_bb(c, ROOK) >> (c * 56)) as u8;
                let farther = if r % 2 == 0 { rooks as u32 >> (file + 1) } else { rooks as u32 & ((1 << file) - 1) };
                if self.apart == 0 || x_fen && farther == 0 {
                    s.push(ch);
                } else {
                    s.push((if c == WHITE { b'A' } else { b'a' } + file as u8) as char);
                }
            }
        }
        s.push(' ');
        if self.ep == NO_SQ {
            s.push('-');
        } else {
            s.push_str(&square_name(self.ep as usize));
        }
        s.push_str(&format!(" {} {}", self.halfmove, self.fullmove));
        s
    }

    #[inline(always)]
    pub fn occ(&self) -> u64 {
        self.colors[0] | self.colors[1]
    }
    #[inline(always)]
    pub fn piece_bb(&self, c: usize, pt: usize) -> u64 {
        self.pieces[pt] & self.colors[c]
    }
    #[inline(always)]
    pub fn king_sq(&self, c: usize) -> usize {
        lsb(self.pieces[KING] & self.colors[c])
    }
    #[inline(always)]
    pub fn piece_on(&self, sq: usize) -> usize {
        self.board[sq] as usize
    }
    #[inline(always)]
    pub fn in_check(&self) -> bool {
        self.checkers != 0
    }
    #[inline(always)]
    pub fn has_non_pawn_material(&self, c: usize) -> bool {
        self.colors[c] & !(self.pieces[PAWN] | self.pieces[KING]) != 0
    }

    #[inline(always)]
    fn add_piece(&mut self, c: usize, pt: usize, sq: usize) {
        let b = bit(sq);
        self.pieces[pt] |= b;
        self.colors[c] |= b;
        self.board[sq] = make_piece(c, pt);
        self.change_hash(c, pt, ZOBRIST.piece[c * 6 + pt][sq]);
    }

    #[inline(always)]
    fn remove_piece(&mut self, c: usize, pt: usize, sq: usize) {
        let b = bit(sq);
        self.pieces[pt] ^= b;
        self.colors[c] ^= b;
        self.board[sq] = NO_PIECE;
        self.change_hash(c, pt, ZOBRIST.piece[c * 6 + pt][sq]);
    }

    #[inline(always)]
    fn move_piece(&mut self, c: usize, pt: usize, from: usize, to: usize) {
        let squares = bit(from) | bit(to);
        self.pieces[pt] ^= squares;
        self.colors[c] ^= squares;
        self.board[from] = NO_PIECE;
        self.board[to] = make_piece(c, pt);
        let keys = &ZOBRIST.piece[c * 6 + pt];
        self.change_hash(c, pt, keys[from] ^ keys[to]);
    }

    /// Enter `key`, by which pieces of type `pt` of side `c` have changed,
    /// into every hash they belong to.
    #[inline(always)]
    fn change_hash(&mut self, c: usize, pt: usize, key: u64) {
        self.hash ^= key;
        self.pawn_hash ^= key & IN_PAWN_HASH[pt];
        self.nonpawn_hash[c] ^= key & !IN_PAWN_HASH[pt];
        self.minor_hash ^= key & IN_MINOR_HASH[pt];
    }

    /// All pieces of both colours attacking `sq` given occupancy `occ`.
    #[inline]
    pub fn attackers_to(&self, sq: usize, occ: u64) -> u64 {
        (pawn_attacks(BLACK, sq) & self.pieces[PAWN] & self.colors[WHITE])
            | (pawn_attacks(WHITE, sq) & self.pieces[PAWN] & self.colors[BLACK])
            | (knight_attacks(sq) & self.pieces[KNIGHT])
            | (king_attacks(sq) & self.pieces[KING])
            | (bishop_attacks(sq, occ) & (self.pieces[BISHOP] | self.pieces[QUEEN]))
            | (rook_attacks(sq, occ) & (self.pieces[ROOK] | self.pieces[QUEEN]))
    }

    #[inline]
    pub fn attacked_by(&self, sq: usize, by: usize, occ: u64) -> bool {
        let them = self.colors[by];
        (pawn_attacks(by ^ 1, sq) & self.pieces[PAWN] & them) != 0
            || (knight_attacks(sq) & self.pieces[KNIGHT] & them) != 0
            || (king_attacks(sq) & self.pieces[KING] & them) != 0
            || (bishop_attacks(sq, occ) & (self.pieces[BISHOP] | self.pieces[QUEEN]) & them) != 0
            || (rook_attacks(sq, occ) & (self.pieces[ROOK] | self.pieces[QUEEN]) & them) != 0
    }

    /// Every square attacked by side `c`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn attacks_by(&self, c: usize) -> u64 {
        let occ = self.occ();
        let pawns = self.pieces[PAWN] & self.colors[c];
        let mut attacked = if c == WHITE {
            ((pawns & !FILE_A) << 7) | ((pawns & !FILE_H) << 9)
        } else {
            ((pawns & !FILE_A) >> 9) | ((pawns & !FILE_H) >> 7)
        };
        for pt in KNIGHT..=KING {
            let mut bb = self.pieces[pt] & self.colors[c];
            while bb != 0 {
                attacked |= piece_attacks(pt, pop_lsb(&mut bb), occ);
            }
        }
        attacked
    }

    fn update_check_info(&mut self) {
        let us = self.stm;
        let them = self.colors[us ^ 1];
        let ksq = self.king_sq(us);
        let occ = self.occ();
        // The pin scan already visits every aligned enemy slider. A clear
        // ray is check, so no occupied-board slider lookups are needed here.
        self.checkers = ((pawn_attacks(us, ksq) & self.pieces[PAWN])
            | (knight_attacks(ksq) & self.pieces[KNIGHT])
            | (king_attacks(ksq) & self.pieces[KING])) & them;
        self.pinned = 0;
        let mut snipers = ((rook_rays(ksq) & (self.pieces[ROOK] | self.pieces[QUEEN]))
            | (bishop_rays(ksq) & (self.pieces[BISHOP] | self.pieces[QUEEN])))
            & them;
        while snipers != 0 {
            let s = pop_lsb(&mut snipers);
            let blockers = between(ksq, s) & occ;
            if blockers == 0 {
                self.checkers |= bit(s);
            } else if blockers.is_power_of_two() {
                self.pinned |= blockers & self.colors[us];
            }
        }
    }

    pub fn make(&mut self, mv: Move) {
        let us = self.stm;
        let them = us ^ 1;
        let (from, to, flag) = (mv.from(), mv.to(), mv.flag());
        let pt = type_of(self.board[from] as usize);

        if self.ep != NO_SQ {
            self.hash ^= ZOBRIST.ep[file_of(self.ep as usize)];
            self.ep = NO_SQ;
        }
        self.halfmove = self.halfmove.saturating_add(1);

        if flag == EN_PASSANT {
            self.remove_piece(them, PAWN, to ^ 8);
        } else if mv.is_capture() {
            let captured = type_of(self.board[to] as usize);
            self.remove_piece(them, captured, to);
        }
        if mv.is_promo() {
            self.remove_piece(us, PAWN, from);
            self.add_piece(us, mv.promo_type(), to);
        } else {
            self.move_piece(us, pt, from, to);
        }

        if pt == PAWN || mv.is_capture() {
            self.halfmove = 0;
        }
        match flag {
            DOUBLE_PUSH => {
                let ep = to ^ 8;
                if pawn_attacks(us, ep) & self.pieces[PAWN] & self.colors[them] != 0 {
                    self.ep = ep as u8;
                }
            }
            KING_CASTLE | QUEEN_CASTLE if self.apart != 0 => self.castle_apart(mv),
            KING_CASTLE => self.move_piece(us, ROOK, to + 1, to - 1),
            QUEEN_CASTLE => self.move_piece(us, ROOK, to - 2, to + 1),
            _ => {}
        }

        // Without rights `apart` is 0 and nothing can change.
        if self.castling != 0 {
            if self.apart == 0 {
                let had = self.castling;
                self.castling &= CASTLE_MASK[from] & CASTLE_MASK[to];
                self.hash ^= ZOBRIST.castle[had as usize] ^ ZOBRIST.castle[self.castling as usize];
            } else {
                self.hash ^= self.castling_key();
                self.settle_castling(self.rights_after(pt, from, to));
                self.hash ^= self.castling_key();
            }
        }

        self.stm = them;
        self.hash ^= ZOBRIST.side;
        self.fullmove += us as u16;
        self.update_check_info();
        if self.ep != NO_SQ {
            self.settle_en_passant();
        }
    }

    /// Put the en passant square into the hash, or take it off the board if
    /// every pawn that could capture there is pinned or leaves its king in
    /// check: such a position is the same as one without the square, and has
    /// to count as its repetition.
    #[cold]
    fn settle_en_passant(&mut self) {
        if self.ep == NO_SQ {
            return;
        }
        let ep = self.ep as usize;
        let mut pawns = pawn_attacks(self.stm ^ 1, ep) & self.pieces[PAWN] & self.colors[self.stm];
        while pawns != 0 {
            if self.is_legal(Move::new(pop_lsb(&mut pawns), ep, EN_PASSANT)) {
                self.hash ^= ZOBRIST.ep[file_of(ep)];
                return;
            }
        }
        self.ep = NO_SQ;
    }

    /// The hash `make(mv)` would produce, without making the move: lets the
    /// search fetch the child's hash-table entry while it still decides
    /// whether to play the move at all.
    #[inline]
    pub fn key_after(&self, mv: Move) -> u64 {
        if self.apart != 0 {
            return self.key_made(mv);
        }
        let us = self.stm;
        let (from, to, flag) = (mv.from(), mv.to(), mv.flag());
        let piece = self.board[from] as usize;
        let placed = if mv.is_promo() { us * 6 + mv.promo_type() } else { piece };
        let mut h = self.hash ^ ZOBRIST.side ^ ZOBRIST.piece[piece][from] ^ ZOBRIST.piece[placed][to];
        if self.ep != NO_SQ {
            h ^= ZOBRIST.ep[file_of(self.ep as usize)];
        }
        match flag {
            EN_PASSANT => h ^= ZOBRIST.piece[(us ^ 1) * 6 + PAWN][to ^ 8],
            DOUBLE_PUSH => {
                if pawn_attacks(us, to ^ 8) & self.pieces[PAWN] & self.colors[us ^ 1] != 0 {
                    // Whether the square counts takes the whole position.
                    let mut next = *self;
                    next.make(mv);
                    return next.hash;
                }
            }
            KING_CASTLE => h ^= ZOBRIST.piece[us * 6 + ROOK][to + 1] ^ ZOBRIST.piece[us * 6 + ROOK][to - 1],
            QUEEN_CASTLE => h ^= ZOBRIST.piece[us * 6 + ROOK][to - 2] ^ ZOBRIST.piece[us * 6 + ROOK][to + 1],
            _ if mv.is_capture() => h ^= ZOBRIST.piece[self.board[to] as usize][to],
            _ => {}
        }
        let rights = self.castling & CASTLE_MASK[from] & CASTLE_MASK[to];
        h ^ ZOBRIST.castle[self.castling as usize] ^ ZOBRIST.castle[rights as usize]
    }

    /// The key after `mv` by making it.
    #[cold]
    fn key_made(&self, mv: Move) -> u64 {
        let mut next = *self;
        next.make(mv);
        next.hash
    }

    /// Whether the side to move has a move to a position the search scores
    /// as a repetition draw: one earlier on the path at or after the root
    /// (`i <= ply`), or one that has already occurred twice. `keys` are the
    /// hashes of the positions before this one, oldest first, as in the
    /// search. Inside the fifty-move window only single reversible moves
    /// repeat a position, so the opponent's pieces must be back where they
    /// were, the hash difference must be a cuckoo entry, and the way between
    /// its two squares must be free. The move it finds is legal: the position
    /// it leads to has occurred with the same side to move.
    pub fn upcoming_repetition(&self, keys: &[u64], ply: usize) -> bool {
        let n = keys.len();
        let end = (self.halfmove as usize).min(n);
        if end < 3 {
            return false;
        }
        let occ = self.occ();
        // Hash change made by the opponent's moves, side to move left out.
        let mut other = self.hash ^ keys[n - 1] ^ ZOBRIST.side;
        for i in (3..=end).step_by(2) {
            other ^= keys[n - i + 1] ^ keys[n - i] ^ ZOBRIST.side;
            if other != 0 {
                continue;
            }
            let earlier = keys[n - i];
            let diff = self.hash ^ earlier;
            let (h1, h2) = (cuckoo_h1(diff), cuckoo_h2(diff));
            let slot = if cuckoo_key(h1) == diff {
                h1
            } else if cuckoo_key(h2) == diff {
                h2
            } else {
                continue;
            };
            let sq = cuckoo_squares(slot);
            if between(sq & 63, sq >> 6) & occ != 0 {
                continue;
            }
            if i <= ply || (i + 2..=end).step_by(2).any(|j| keys[n - j] == earlier) {
                return true;
            }
        }
        false
    }

    /// Key of this position in the hash table.
    #[inline(always)]
    pub fn table_key(&self) -> u64 {
        self.hash ^ counter_key(self.halfmove as usize)
    }

    /// `table_key` of the position `mv` leads to.
    #[inline(always)]
    pub fn table_key_after(&self, mv: Move) -> u64 {
        let resets = mv.is_capture() || self.pieces[PAWN] & bit(mv.from()) != 0;
        self.key_after(mv) ^ counter_key(if resets { 0 } else { self.halfmove as usize + 1 })
    }

    /// Pass the turn. Only valid when not in check.
    pub fn make_null(&mut self) {
        if self.ep != NO_SQ {
            self.hash ^= ZOBRIST.ep[file_of(self.ep as usize)];
            self.ep = NO_SQ;
        }
        self.halfmove = self.halfmove.saturating_add(1);
        self.stm ^= 1;
        self.hash ^= ZOBRIST.side;
        self.update_check_info();
    }

    /// Pseudo-legal moves: `noisy` adds captures and promotions, `quiet` adds
    /// the rest. When in check only moves that address the check are produced,
    /// so `is_legal` is all that remains to be tested. Inlined, so that each
    /// caller has the half it asks for alone.
    #[inline(always)]
    pub fn gen_moves(&self, list: &mut MoveList, noisy: bool, quiet: bool) {
        let us = self.stm;
        let them = us ^ 1;
        let occ = self.occ();
        let ours = self.colors[us];
        let theirs = self.colors[them];
        let empty = !occ;
        let ksq = self.king_sq(us);

        let king_targets = king_attacks(ksq) & !ours;
        if noisy {
            list.extend_to(king_targets & theirs, ksq, CAPTURE);
        }
        if quiet {
            list.extend_to(king_targets & empty, ksq, QUIET);
        }

        let checkers = self.checkers;
        if checkers & checkers.wrapping_sub(1) != 0 {
            return; // double check: only the king can move
        }
        let mask = if checkers != 0 { between(ksq, lsb(checkers)) | checkers } else { !0 };

        // Pawns.
        let pawns = self.pieces[PAWN] & ours;
        let (rank7, rank3) = if us == WHITE { (RANK_7, RANK_3) } else { (RANK_2, RANK_6) };
        let forward = |b: u64| if us == WHITE { b << 8 } else { b >> 8 };
        let back = |sq: usize| if us == WHITE { sq - 8 } else { sq + 8 };

        if quiet {
            let single = forward(pawns & !rank7) & empty;
            let mut b = single & mask;
            while b != 0 {
                let to = pop_lsb(&mut b);
                list.push(Move::new(back(to), to, QUIET));
            }
            let mut b = forward(single & rank3) & empty & mask;
            while b != 0 {
                let to = pop_lsb(&mut b);
                list.push(Move::new(back(back(to)), to, DOUBLE_PUSH));
            }
        }
        if noisy {
            let mut b = forward(pawns & rank7) & empty & mask;
            while b != 0 {
                let to = pop_lsb(&mut b);
                for p in [3, 0, 2, 1] {
                    list.push(Move::new(back(to), to, PROMO + p));
                }
            }
            // Only the pawns that hit something, seen from what they hit.
            let hit = theirs & mask;
            let mut attackers = pawns
                & if us == WHITE {
                    ((hit & !FILE_A) >> 9) | ((hit & !FILE_H) >> 7)
                } else {
                    ((hit & !FILE_A) << 7) | ((hit & !FILE_H) << 9)
                };
            while attackers != 0 {
                let from = pop_lsb(&mut attackers);
                let mut b = pawn_attacks(us, from) & theirs & mask;
                while b != 0 {
                    let to = pop_lsb(&mut b);
                    if bit(from) & rank7 != 0 {
                        for p in [3, 0, 2, 1] {
                            list.push(Move::new(from, to, PROMO_CAPTURE + p));
                        }
                    } else {
                        list.push(Move::new(from, to, CAPTURE));
                    }
                }
            }
            if self.ep != NO_SQ {
                let ep = self.ep as usize;
                // In check, en passant helps only by taking the checking pawn
                // or by landing on the blocking square.
                if checkers == 0 || checkers & bit(ep ^ 8) != 0 || mask & bit(ep) != 0 {
                    let mut b = pawn_attacks(them, ep) & pawns;
                    while b != 0 {
                        list.push(Move::new(pop_lsb(&mut b), ep, EN_PASSANT));
                    }
                }
            }
        }

        // Knights, bishops, rooks, queens, each type with its own attack
        // lookup rather than a dispatch per piece.
        let (n, s) = (noisy, quiet);
        piece_moves(list, self.pieces[KNIGHT] & ours, mask, theirs, empty, n, s, knight_attacks);
        piece_moves(list, self.pieces[BISHOP] & ours, mask, theirs, empty, n, s, |sq| bishop_attacks(sq, occ));
        piece_moves(list, self.pieces[ROOK] & ours, mask, theirs, empty, n, s, |sq| rook_attacks(sq, occ));
        piece_moves(list, self.pieces[QUEEN] & ours, mask, theirs, empty, n, s, |sq| queen_attacks(sq, occ));

        if quiet && checkers == 0 {
            for flag in [KING_CASTLE, QUEEN_CASTLE] {
                if self.can_castle(flag) {
                    let to = ksq & 56 | if flag == KING_CASTLE { 6 } else { 2 };
                    list.push(Move::new(ksq, to, flag));
                }
            }
        }
    }

    /// Castling is fully legal when this returns true (assuming no check).
    fn can_castle(&self, flag: u16) -> bool {
        if self.apart != 0 {
            return self.can_castle_apart(flag);
        }
        let us = self.stm;
        let home = if us == WHITE { 4 } else { 60 };
        let (right, empty_sqs, pass, land) = if flag == KING_CASTLE {
            (if us == WHITE { WK } else { BK }, bit(home + 1) | bit(home + 2), home + 1, home + 2)
        } else {
            (
                if us == WHITE { WQ } else { BQ },
                bit(home - 1) | bit(home - 2) | bit(home - 3),
                home - 1,
                home - 2,
            )
        };
        let occ = self.occ();
        self.castling & right != 0
            && occ & empty_sqs == 0
            && !self.attacked_by(pass, us ^ 1, occ)
            && !self.attacked_by(land, us ^ 1, occ)
    }

    /// `can_castle` for Chess960: every square between king and rook and
    /// where they go has to be free but for those two, and the king may not
    /// start on, cross or reach an attacked one.
    #[cold]
    fn can_castle_apart(&self, flag: u16) -> bool {
        let us = self.stm;
        if self.castling >> (2 * us + (flag == QUEEN_CASTLE) as usize) & 1 == 0 {
            return false;
        }
        let from = self.king_sq(us);
        let to = us * 56 + if flag == KING_CASTLE { 6 } else { 2 };
        let (rook_from, rook_to) = self.castling_rook(Move::new(from, to, flag));
        let occ = self.occ();
        let others = occ & !(bit(from) | bit(rook_from));
        let mut path = between(from, to) | bit(to);
        if others & (path | between(rook_from, rook_to) | bit(rook_to)) != 0 {
            return false;
        }
        // The rook may have been all that stood between an attacker on the
        // back rank and the king's new square.
        if self.attacked_by(to, us ^ 1, others | bit(rook_to)) {
            return false;
        }
        while path != 0 {
            if self.attacked_by(pop_lsb(&mut path), us ^ 1, occ) {
                return false;
            }
        }
        true
    }

    /// Whether an arbitrary 16-bit move (from the hash table) is one
    /// `gen_moves` would produce here.
    pub fn is_pseudo_legal(&self, mv: Move) -> bool {
        if mv.is_none() {
            return false;
        }
        let us = self.stm;
        let them = us ^ 1;
        let (from, to, flag) = (mv.from(), mv.to(), mv.flag());
        let pc = self.board[from];
        if pc == NO_PIECE || pc as usize / 6 != us {
            return false;
        }
        let pt = type_of(pc as usize);
        let target = self.board[to];
        let occ = self.occ();
        let ksq = self.king_sq(us);

        if mv.is_castle() {
            return pt == KING
                && self.checkers == 0
                && to == (us * 56 + if flag == KING_CASTLE { 6 } else { 2 })
                && self.can_castle(flag);
        }
        if flag == EN_PASSANT {
            if pt != PAWN || self.ep as usize != to || pawn_attacks(us, from) & bit(to) == 0 {
                return false;
            }
        } else if mv.is_capture() {
            if target == NO_PIECE || target as usize / 6 != them || target as usize % 6 == KING {
                return false;
            }
        } else if target != NO_PIECE {
            return false;
        }

        if pt == PAWN {
            // Flags 6 and 7 are never generated.
            if flag == CAPTURE + 2 || flag == CAPTURE + 3 {
                return false;
            }
            let last_rank = relative_rank(us, to) == 7;
            if mv.is_promo() != last_rank {
                return false;
            }
            if flag == EN_PASSANT {
                // geometry checked above
            } else if mv.is_capture() {
                if pawn_attacks(us, from) & bit(to) == 0 {
                    return false;
                }
            } else {
                let step = if us == WHITE { from + 8 } else { from.wrapping_sub(8) };
                if flag == DOUBLE_PUSH {
                    if relative_rank(us, from) != 1
                        || self.board[step] != NO_PIECE
                        || to != (if us == WHITE { from + 16 } else { from - 16 })
                    {
                        return false;
                    }
                } else if to != step {
                    return false;
                }
            }
        } else {
            if flag != QUIET && flag != CAPTURE {
                return false;
            }
            if piece_attacks(pt, from, occ) & bit(to) == 0 {
                return false;
            }
        }

        if self.checkers != 0 && pt != KING {
            if self.checkers & self.checkers.wrapping_sub(1) != 0 {
                return false;
            }
            let mask = between(ksq, lsb(self.checkers)) | self.checkers;
            if flag == EN_PASSANT {
                return self.checkers & bit(to ^ 8) != 0 || mask & bit(to) != 0;
            }
            return mask & bit(to) != 0;
        }
        true
    }

    /// Whether a pseudo-legal move leaves our own king safe.
    #[inline(always)]
    pub fn is_legal(&self, mv: Move) -> bool {
        // Most moves are of a piece that is neither the king nor pinned.
        let special = self.pinned | self.pieces[KING];
        special & bit(mv.from()) == 0 && !mv.is_en_passant() || self.keeps_king_safe(mv)
    }

    fn keeps_king_safe(&self, mv: Move) -> bool {
        let us = self.stm;
        let them = us ^ 1;
        let (from, to) = (mv.from(), mv.to());
        let ksq = self.king_sq(us);
        let occ = self.occ();

        if from == ksq {
            return mv.is_castle() || !self.attacked_by(to, them, occ ^ bit(from));
        }
        if mv.is_en_passant() {
            let cap = to ^ 8;
            let after = occ ^ bit(from) ^ bit(cap) | bit(to);
            let theirs = self.colors[them] & !bit(cap);
            return (pawn_attacks(us, ksq) & self.pieces[PAWN] & theirs) == 0
                && (knight_attacks(ksq) & self.pieces[KNIGHT] & theirs) == 0
                && (bishop_attacks(ksq, after) & (self.pieces[BISHOP] | self.pieces[QUEEN]) & theirs)
                    == 0
                && (rook_attacks(ksq, after) & (self.pieces[ROOK] | self.pieces[QUEEN]) & theirs)
                    == 0;
        }
        self.pinned & bit(from) == 0 || line(from, to) & bit(ksq) != 0
    }

    pub fn legal_moves(&self) -> MoveList {
        let mut all = MoveList::new();
        self.gen_moves(&mut all, true, true);
        let mut legal = MoveList::new();
        for &m in all.as_slice() {
            if self.is_legal(m) {
                legal.push(m);
            }
        }
        legal
    }

    /// Static exchange evaluation: does the capture sequence started by `mv`
    /// on its target square net at least `threshold` for the mover? Inlined,
    /// for a third of the calls need not know who attacks the square.
    #[inline(always)]
    pub fn see_ge(&self, mv: Move, threshold: i32) -> bool {
        let (from, to) = (mv.from(), mv.to());
        let worth = |sq: usize| WORTH[(self.board[sq] & 15) as usize];
        // Only a capture wins what stands on `to`: in Chess960 the king may
        // castle to where our own rook stands.
        let mut won = if mv.is_capture() { worth(to) } else { 0 };
        let mut at_stake = worth(from);
        let mut gone = bit(from);
        if mv.flag() >= EN_PASSANT {
            if mv.is_promo() {
                at_stake = SEE_VALUE[mv.promo_type()];
                won += at_stake - SEE_VALUE[PAWN];
            } else {
                won = SEE_VALUE[PAWN];
                gone |= bit(to ^ 8);
            }
        }
        // Too little even if nobody takes back, or enough even if the piece is
        // lost for nothing. A king stakes nothing and always ends here,
        // castling too.
        let ahead = won - threshold;
        if ahead < 0 || ahead >= at_stake {
            return ahead >= 0;
        }
        self.outlasts_exchange(from, to, self.occ() & !gone | bit(to), at_stake - ahead)
    }

    /// Whether the mover, with a piece on `to` and enough won, still has enough
    /// when the others are done there. Losing that piece would leave it short;
    /// `owed` is what the piece that takes it must be worth, so that taking
    /// back makes up for it.
    ///
    /// They take only to leave us short, and we only to have enough again: a
    /// capture that does not is the last. So the exchange goes by rounds of two
    /// captures, and after each we stand as at the start with another `owed`.
    ///
    /// A pinned piece neither defends nor takes back: counting it in calls good
    /// captures bad, and bad ones good.
    #[inline(never)]
    fn outlasts_exchange(&self, from: usize, to: usize, mut occ: u64, mut owed: i32) -> bool {
        let [ours, theirs] = [self.colors[self.stm], self.colors[self.stm ^ 1]];
        // All that could take if no line were shut: nobody else ever will.
        let ring = self.attackers_to(to, 0);
        if ring & occ & theirs == 0 {
            return true;
        }
        let steps = self.pieces[PAWN] | self.pieces[KNIGHT] | self.pieces[KING];
        let near = |occ: u64| ring & occ & (steps | queen_attacks(to, occ));
        let able = !self.held_back(from, to);
        while owed > 0 {
            let foes = near(occ) & theirs & able;
            if foes == 0 {
                return true;
            }
            // We have nobody to take back, or one of theirs is too cheap to
            // make up for our piece. Which one takes matters only after that.
            if ring & occ & ours == 0 || foes & self.worth_less_than(owed) != 0 {
                return false;
            }
            let (taker, square) = self.cheapest(foes);
            occ ^= square;
            let friends = near(occ) & ours;
            // A king comes last, and may take only what nobody takes back; a
            // pinned piece guards the square from it all the same.
            if friends == 0 || taker == KING {
                return friends != 0;
            }
            let friends = friends & able;
            if friends == 0 {
                return false;
            }
            let (avenger, square) = self.cheapest(friends);
            occ ^= square;
            if avenger == KING {
                return near(occ) & theirs == 0;
            }
            owed += SEE_VALUE[avenger] - SEE_VALUE[taker];
        }
        true
    }

    /// The pieces of both sides that a pin keeps out of an exchange on `to`,
    /// begun by the piece on `from`: they may only move along the line to their
    /// king. Of ours those count that were pinned before that move, of theirs
    /// those that are after it (a pawn taken en passant still counts as there).
    /// (Stormphrax has this idea too.)
    #[inline(always)]
    fn held_back(&self, from: usize, to: usize) -> u64 {
        let (us, them) = (self.stm, self.stm ^ 1);
        let occ = self.occ() & !bit(from) | bit(to);
        let king = self.king_sq(them);
        let mut snipers = (rook_rays(king) & (self.pieces[ROOK] | self.pieces[QUEEN])
            | bishop_rays(king) & (self.pieces[BISHOP] | self.pieces[QUEEN]))
            & self.colors[us]
            & occ;
        let mut theirs = 0;
        while snipers != 0 {
            let blockers = between(king, pop_lsb(&mut snipers)) & occ;
            if blockers.is_power_of_two() {
                theirs |= blockers & self.colors[them];
            } else if f_g4_uncover() != 0 && blockers == 0 {
                // Check from behind the man that moved: nobody but the king takes back.
                return self.pinned & !line(self.king_sq(us), to) | self.colors[them] & !self.pieces[KING];
            }
        }
        self.pinned & !line(self.king_sq(us), to) | theirs & !line(king, to)
    }

    /// What the side to move wins at best by one capture of a man on `hit` and the
    /// exchange behind it, in centipawns, and that capture; 0 if nothing is to be
    /// won. The dearest men are asked first, and of those that can take each only
    /// the cheapest: few exchanges have to be played out. (`hit` may hold squares
    /// that we do not attack. Promotions are left out.) Never in check.
    pub fn best_exchange(&self, hit: u64) -> (i32, Move) {
        let (us, occ) = (self.stm, self.occ());
        let theirs = self.colors[us ^ 1];
        let hit = hit & theirs;
        let mut best = (0, Move::NONE);
        for pt in (PAWN..KING).rev() {
            let mut men = hit & self.pieces[pt];
            while men != 0 && best.0 < SEE_VALUE[pt] {
                let to = pop_lsb(&mut men);
                let able = !self.pinned | line(self.king_sq(us), to);
                let takers = self.attackers_to(to, occ) & self.colors[us] & able;
                if takers == 0 {
                    continue;
                }
                let (kind, taker) = self.cheapest(takers);
                let from = lsb(taker);
                let won = if self.attackers_to(to, occ ^ taker) & theirs == 0 {
                    SEE_VALUE[pt]
                } else if kind == KING {
                    0
                } else {
                    self.exchange_worth(from, to)
                };
                if won > best.0 {
                    best = (won, Move::new(from, to, CAPTURE));
                }
            }
        }
        best
    }

    /// What the plain capture on `to` by our man on `from` is worth: the most
    /// that `see_ge` grants it. (Like idea: Stockfish, Koivisto, Triumviratus. If a rule
    /// that asks this is kept, it is written anew first.)
    fn exchange_worth(&self, from: usize, to: usize) -> i32 {
        let ring = self.attackers_to(to, 0);
        let steps = self.pieces[PAWN] | self.pieces[KNIGHT] | self.pieces[KING];
        let able = !self.held_back(from, to);
        let mut occ = self.occ() & !bit(from);
        // What the side that took has won so far, for each capture, if the
        // exchange ended with it.
        let mut won = [0i32; 32];
        won[0] = SEE_VALUE[self.piece_on(to) % 6];
        let mut at_stake = SEE_VALUE[self.piece_on(from) % 6];
        let (mut side, mut last) = (self.stm ^ 1, 0);
        loop {
            let near = ring & occ & (steps | queen_attacks(to, occ));
            let takers = near & self.colors[side] & able;
            if takers == 0 {
                break;
            }
            let (kind, taker) = self.cheapest(takers);
            // (A pinned man guards the square from a king all the same.)
            if kind == KING && near & self.colors[side ^ 1] != 0 {
                break;
            }
            last += 1;
            won[last] = at_stake - won[last - 1];
            at_stake = SEE_VALUE[kind];
            occ ^= taker;
            side ^= 1;
        }
        // Each side takes back only if that is better than leaving it.
        for i in (1..=last).rev() {
            won[i - 1] = won[i - 1].min(-won[i]);
        }
        won[0]
    }

    /// Whether a move that loses its man on the square loses nothing all the
    /// same: whoever takes it leaves us an exchange worth the difference, as he
    /// guarded another man, shut a line or pinned one of ours, or as the move
    /// opened a line. Not in check.
    #[inline(never)]
    pub fn is_amended(&self, mv: Move) -> bool {
        let (us, from, to) = (self.stm, mv.from(), mv.to());
        let worth = |sq: usize| SEE_VALUE[self.piece_on(sq) % 6];
        // (What a pawn wins by promoting is lost with the new piece.)
        let won = if mv.is_en_passant() {
            SEE_VALUE[PAWN]
        } else if mv.is_capture() {
            worth(to)
        } else {
            0
        };
        let owed = worth(from) - won;
        // A man of theirs worth it must be attacked by now, or a line of ours end at
        // the man that moves or at one that can take him, or a man of ours be pinned
        // that guards the square: if the pinner takes, he is free.
        let theirs = self.colors[us ^ 1];
        let prey = theirs & !self.pieces[KING] & !self.worth_less_than(owed) & !bit(to);
        let near = self.attackers_to(to, self.occ() ^ bit(from));
        let doors = bit(from) | near & theirs;
        if near & self.pinned == 0 && self.attacks_by(us) & (prey | doors) == 0 {
            return false;
        }
        let mut next = *self;
        next.make(mv);
        let mut takers = next.attackers_to(to, next.occ()) & next.colors[next.stm];
        while takers != 0 {
            let from = pop_lsb(&mut takers);
            let promotes = next.piece_on(from) % 6 == PAWN && matches!(rank_of(to), 0 | 7);
            let taking = Move::new(from, to, if promotes { PROMO_CAPTURE + (QUEEN - KNIGHT) as u16 } else { CAPTURE });
            if !next.is_pseudo_legal(taking) || !next.is_legal(taking) {
                continue;
            }
            let mut after = next;
            after.make(taking);
            if after.in_check() || after.best_exchange(after.attacks_by(after.stm)).0 < owed {
                return false;
            }
        }
        true
    }

    /// Pieces of both sides worth less than `value`, kings left out. Added up
    /// by masks: which kinds belong is random, and a branch would guess.
    #[inline(always)]
    fn worth_less_than(&self, value: i32) -> u64 {
        (PAWN..KING).fold(0, |set, pt| set | self.pieces[pt] & ((SEE_VALUE[pt] - value) >> 31) as u64)
    }

    /// The least valuable kind in `set` and its piece on the lowest square.
    #[inline(always)]
    fn cheapest(&self, set: u64) -> (usize, u64) {
        for pt in PAWN..KING {
            let kind = set & self.pieces[pt];
            if kind != 0 {
                return (pt, kind & kind.wrapping_neg());
            }
        }
        (KING, set)
    }

    /// Whether the side that is not to move, if it were, could win more than
    /// `lead` by a capture and the exchange that follows. Never in check.
    pub fn threatens_more_than(&self, lead: i32) -> bool {
        let mut theirs = *self;
        theirs.make_null();
        let mut list = MoveList::new();
        theirs.gen_moves(&mut list, true, false);
        list.as_slice().iter().any(|&m| m.is_capture() && theirs.see_ge(m, lead + 1) && theirs.is_legal(m))
    }

    /// Draw by material: bare kings, or a single minor piece on the board.
    pub fn is_insufficient_material(&self) -> bool {
        if self.pieces[PAWN] | self.pieces[ROOK] | self.pieces[QUEEN] != 0 {
            return false;
        }
        (self.pieces[KNIGHT] | self.pieces[BISHOP]).count_ones() <= 1
    }

    /// Parse coordinate notation ("e2e4", "e7e8q") against the legal moves.
    /// Letters may come in either case: a GUI that writes "e7e8Q" must not
    /// leave the engine on the previous position.
    ///
    /// Castling is understood both as the king's move and, as in Chess960, as
    /// the king taking its own rook. Where a king's step and castling end on
    /// one square, its name means the step.
    pub fn parse_move(&self, s: &str) -> Option<Move> {
        let legal = self.legal_moves();
        let named = |f: &dyn Fn(Move) -> String| {
            legal.as_slice().iter().copied().find(|&m| f(m).eq_ignore_ascii_case(s))
        };
        named(&|m| self.uci(m, false)).or_else(|| named(&|m| self.uci(m, true))).or_else(|| named(&|m| m.to_uci()))
    }

    /// Coordinate notation of a move of this position. Castling is written as
    /// the king taking its own rook with `chess960`, and always where the
    /// king's own move would not say which rook or that it castles at all.
    pub fn uci(&self, mv: Move, chess960: bool) -> String {
        if mv.is_castle() && (chess960 || self.apart != 0) {
            return square_name(mv.from()) + &square_name(self.castling_rook(mv).0);
        }
        mv.to_uci()
    }

    pub fn perft(&self, depth: u32) -> u64 {
        let mut list = MoveList::new();
        self.gen_moves(&mut list, true, true);
        let mut nodes = 0;
        for &m in list.as_slice() {
            if !self.is_legal(m) {
                continue;
            }
            if depth <= 1 {
                nodes += 1;
            } else {
                let mut next = *self;
                next.make(m);
                nodes += next.perft(depth - 1);
            }
        }
        nodes
    }

    pub fn pretty(&self) -> String {
        let mut s = String::new();
        for rank in (0..8).rev() {
            s.push_str(&format!(" {} ", rank + 1));
            for file in 0..8 {
                let pc = self.board[rank * 8 + file];
                s.push(' ');
                s.push(if pc == NO_PIECE { '.' } else { b"PNBRQKpnbrqk"[pc as usize] as char });
            }
            s.push('\n');
        }
        s.push_str("    a b c d e f g h\n");
        s
    }
}
