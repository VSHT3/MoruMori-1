//! Neural network evaluation.
//!
//! The network sees the board twice, once from each side's point of view.
//! Each view is a set of (piece, square) features, horizontally mirrored so
//! that the viewer's king is always on files a-d, and selected by which
//! bucket the viewer's king stands in. The features of a view are summed
//! into an "accumulator" of `HIDDEN` numbers, which changes by only a few
//! additions and subtractions per move; a single output layer, chosen by how
//! many pieces remain, turns the two accumulators into a score.
//!
//! Accumulators live on a stack indexed by search ply and are brought up to
//! date lazily: a node that never asks for an evaluation never pays for one.
//! When a king move changes a view's orientation the accumulator cannot be
//! updated step by step; it is rebuilt from a cache holding, for every
//! orientation, the last accumulator computed and the board it belongs to,
//! so that only the pieces that differ have to be added or removed.
//!
//! A network may also have threat inputs (`src/threats.rs`, header word 13).
//! Their sum is kept in a second accumulator per view, which does not
//! depend on the king bucket: it is brought up to date from the nearest
//! computed ancestor by the threats that differ between the two boards, and
//! added to the first, with saturation, just before the output layer.

use crate::attacks::{bishop_attacks, king_attacks, knight_attacks, queen_attacks, rook_attacks};
use crate::position::Position;
use crate::threats::{self, ADDED, MAX_DELTAS, MAX_THREATS};
use crate::types::*;
use std::sync::atomic::{AtomicPtr, Ordering::Relaxed};

// HIDDEN, INPUT_BUCKETS, OUTPUT_BUCKETS and KING_BUCKETS: the shape of the
// network this binary is built for, read from the network file by build.rs.
include!(concat!(env!("OUT_DIR"), "/arch.rs"));

/// Accumulator values are stored in 255ths.
const QA: i32 = 255;
const SCALE: i64 = 400;

const MAGIC: &[u8; 4] = b"MGNA";
const VERSION: u32 = 2;
const HEADER: usize = 64;

/// Rows of 8-bit weights: one per threat feature with threat inputs, one
/// per piece, square and state other than the first (shared by the king
/// buckets) with input set 5, else none.
const THREAT_ROWS: usize = if THREATS {
    threats::FEATURES
} else if STATE_ROWS {
    3 * 768
} else {
    0
};

/// Whether the network's inputs depend on the piece states (sets 3-5).
const PIECE_STATES: bool = STATES > 1 || STATE_ROWS;

#[repr(C, align(64))]
pub struct Network {
    ft_weights: [[i16; HIDDEN]; INPUT_BUCKETS * 768 * STATES],
    ft_bias: [i16; HIDDEN],
    /// At most 127 in magnitude, in `qb`-ths.
    out_weights: [[i16; 2 * HIDDEN]; OUTPUT_BUCKETS],
    out_bias: [i32; OUTPUT_BUCKETS],
    /// Scale of the output weights, chosen by the trainer to use their full range.
    qb: i32,
    /// For dividing by `QA * qb` with a multiplication (see `Divisor`).
    unscale: Divisor,
    /// One row of 8-bit weights per threat feature, in 255ths, for the first
    /// THREAT_WIDTH values of the accumulator (all of them by default). At most 127
    /// in magnitude, so that the at most 256 threats of a position cannot
    /// overflow their 16-bit accumulator. With input set 5 instead the
    /// difference a piece's state makes to its row (see `state_row`).
    threat_weights: [[i8; THREAT_WIDTH]; THREAT_ROWS],
}

/// Division of a 64-bit value by a fixed positive number, done as a
/// multiplication by its rounded-up reciprocal and a shift. The output scale
/// is only known when a network is loaded, so the compiler cannot do this
/// itself, and a real division is one of the slowest instructions there is.
/// Exact, rounding toward zero like `/`, for |n| < 2^46 and divisors up to
/// 2^18 (the error of the reciprocal, at most d / 2^64, times n stays below
/// one unit).
#[derive(Clone, Copy)]
struct Divisor(u64);

impl Divisor {
    fn new(d: u64) -> Divisor {
        debug_assert!(d > 1 && d <= 1 << 18);
        Divisor((((1u128 << 64) / d as u128) + 1) as u64)
    }

    #[inline(always)]
    fn divide(self, n: i64) -> i64 {
        debug_assert!(n.unsigned_abs() < 1 << 46);
        let q = ((n.unsigned_abs() as u128 * self.0 as u128) >> 64) as i64;
        if n < 0 { -q } else { q }
    }
}

/// Bytes of weights in a network file: the 16-bit and 32-bit numbers, then
/// the 8-bit threat weights.
const BODY: usize = 2 * (INPUT_BUCKETS * 768 * STATES * HIDDEN + HIDDEN + OUTPUT_BUCKETS * 2 * HIDDEN)
    + 4 * OUTPUT_BUCKETS
    + THREAT_ROWS * THREAT_WIDTH;

static NETWORK: AtomicPtr<Network> = AtomicPtr::new(std::ptr::null_mut());

#[cfg(embedded_net)]
static EMBEDDED: &[u8] = include_bytes!(env!("MORUMORI_BUNDLED_NET"));

/// The active network, if one is loaded.
#[inline(always)]
pub fn network() -> Option<&'static Network> {
    unsafe { NETWORK.load(Relaxed).as_ref() }
}

fn parse(bytes: &[u8]) -> Result<Box<Network>, String> {
    if bytes.len() < HEADER || &bytes[0..4] != MAGIC {
        return Err("not a MoruMori-1 network file".into());
    }
    let word = |i: usize| u32::from_le_bytes(bytes[4 + 4 * i..8 + 4 * i].try_into().unwrap());
    if word(0) != VERSION {
        return Err(format!("network file version {} (this build reads {VERSION})", word(0)));
    }
    let shape = (word(1) as usize, word(2) as usize, word(3) as usize);
    if shape != (HIDDEN, INPUT_BUCKETS, OUTPUT_BUCKETS) || bytes[20..52] != KING_BUCKETS {
        return Err(format!(
            "network shape {shape:?} does not match this build ({HIDDEN}, {INPUT_BUCKETS}, {OUTPUT_BUCKETS}) or its king buckets"
        ));
    }
    let width = if word(14) == 0 { HIDDEN as u32 } else { word(14) };
    if word(13) != THREAT_SET || (THREAT_ROWS > 0 && width != THREAT_WIDTH as u32) {
        return Err(format!("network input set {} (width {width}) does not match this build ({THREAT_SET}, {THREAT_WIDTH})", word(13)));
    }
    let qb = word(12) as i32;
    if !(1..=1024).contains(&qb) {
        return Err(format!("network output scale {qb} out of range"));
    }
    let body = &bytes[HEADER..];
    if body.len() != BODY {
        return Err(format!("network file holds {} bytes of weights, expected {BODY}", body.len()));
    }
    // The struct is plain i16 arrays in file order; any padding stays zero.
    let layout = std::alloc::Layout::new::<Network>();
    let mut net = unsafe {
        let p = std::alloc::alloc_zeroed(layout) as *mut Network;
        if p.is_null() {
            std::alloc::handle_alloc_error(layout);
        }
        Box::from_raw(p)
    };
    let (words, rest) = body.split_at(BODY - 4 * OUTPUT_BUCKETS - THREAT_ROWS * THREAT_WIDTH);
    let (biases, threat_bytes) = rest.split_at(4 * OUTPUT_BUCKETS);
    let mut values = words.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]));
    let mut fill = |dst: &mut [i16]| dst.iter_mut().for_each(|d| *d = values.next().unwrap());
    net.ft_weights.iter_mut().for_each(|row| fill(row));
    fill(&mut net.ft_bias);
    net.out_weights.iter_mut().for_each(|row| fill(row));
    for (dst, b) in net.out_bias.iter_mut().zip(biases.chunks_exact(4)) {
        *dst = i32::from_le_bytes(b.try_into().unwrap());
    }
    for (dst, src) in net.threat_weights.iter_mut().zip(threat_bytes.chunks_exact(THREAT_WIDTH)) {
        dst.iter_mut().zip(src).for_each(|(d, &s)| *d = s as i8);
    }
    if net.threat_weights.iter().flatten().any(|&w| w == i8::MIN) {
        return Err("network threat weight out of range".into());
    }
    net.qb = qb;
    net.unscale = Divisor::new((QA * qb) as u64);
    if net.out_weights.iter().flatten().any(|w| w.unsigned_abs() > 127) {
        return Err("network output weight out of range".into());
    }
    // The evaluation adds up 16- and 32-bit numbers without checking, so a
    // file is only accepted if no position can make them overflow: at most
    // 32 pieces add their weights to an accumulator, and every activation
    // is at most QA.
    let largest = |values: &[i16]| values.iter().map(|w| w.unsigned_abs() as u64).max().unwrap_or(0);
    let input = net.ft_weights.iter().map(|row| largest(row)).max().unwrap_or(0)
        + if STATE_ROWS { net.threat_weights.iter().flatten().map(|w| w.unsigned_abs() as u64).max().unwrap_or(0) } else { 0 };
    if 32 * input + largest(&net.ft_bias) > i16::MAX as u64 {
        return Err("network input weights could overflow an accumulator".into());
    }
    let heaviest =
        net.out_weights.iter().map(|row| row.iter().map(|w| w.unsigned_abs() as u64).sum::<u64>()).max().unwrap_or(0);
    if (QA as u64 * QA as u64) * heaviest > i32::MAX as u64 {
        return Err("network output weights could overflow the output sum".into());
    }
    Ok(net)
}

fn install(net: Box<Network>) {
    // Earlier networks are leaked on purpose: a search may still hold one.
    NETWORK.store(Box::into_raw(net), Relaxed);
}

/// Load the network named by the MORUMORI_NET environment variable
/// ("none" for the hand-written evaluation), or else the one built into
/// the binary, if there is one.
pub fn init() {
    match std::env::var("MORUMORI_NET") {
        Ok(path) if path == "none" => return unload(),
        Ok(path) => match load_file(&path) {
            Ok(()) => return,
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        Err(_) => {}
    }
    #[cfg(embedded_net)]
    match parse(EMBEDDED) {
        Ok(net) => install(net),
        Err(e) => eprintln!("built-in network rejected: {e}"),
    }
}

pub fn load_file(path: &str) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    install(parse(&bytes)?);
    Ok(())
}

/// Switch back to the hand-written evaluation.
pub fn unload() {
    NETWORK.store(std::ptr::null_mut(), Relaxed);
}

/// Orientation of one view: vertical flip for Black, horizontal mirror when
/// the king is on files e-h, and the king's bucket.
#[derive(Clone, Copy, PartialEq, Eq)]
struct View {
    flip: usize,
    bucket: usize,
}

impl View {
    /// Index into the refresh cache: one slot per side, mirror state and bucket.
    #[inline(always)]
    fn slot(self, persp: usize) -> usize {
        (persp * 2 + (self.flip & 1)) * INPUT_BUCKETS + self.bucket
    }
}

#[inline(always)]
fn view(persp: usize, ksq: usize) -> View {
    let k = ksq ^ (persp * 56);
    let mirror = if k & 7 >= 4 { 7 } else { 0 };
    let k = k ^ mirror;
    View { flip: (persp * 56) ^ mirror, bucket: KING_BUCKETS[(k >> 3) * 4 + (k & 7)] as usize }
}

/// Feature offset of each piece code as seen by each side: own pieces
/// first, then the opponent's, 64 squares per piece type.
const PIECE_OFFSET: [[usize; 12]; 2] = {
    let mut t = [[0; 12]; 2];
    let mut persp = 0;
    while persp < 2 {
        let mut piece = 0;
        while piece < 12 {
            t[persp][piece] = ((piece / 6) ^ persp) * 384 + (piece % 6) * 64;
            piece += 1;
        }
        persp += 1;
    }
    t
};

/// The feature of a piece on a square for one view. With piece states
/// (STATES > 1) `piece` carries the piece's state in bits 4-6 (see
/// `States::bits`); each state has its own 768 inputs in every bucket.
#[inline(always)]
fn feature(persp: usize, v: View, piece: usize, sq: usize) -> usize {
    debug_assert!(persp < 2 && piece & 15 < 12 && piece >> 4 < STATES && sq < 64);
    v.bucket * 768 * STATES
        + (piece >> 4) * 768
        + unsafe { *PIECE_OFFSET.get_unchecked(persp).get_unchecked(piece & 15) }
        + (sq ^ v.flip)
}

/// The input weights of one feature. Features are made by `feature` from
/// pieces and squares of real boards, so the index is always in range.
#[inline(always)]
fn row(net: &Network, feature: usize) -> &[i16; HIDDEN] {
    debug_assert!(feature < INPUT_BUCKETS * 768 * STATES);
    unsafe { net.ft_weights.get_unchecked(feature) }
}

/// Input set 5: the 8-bit row of a piece in a state other than the first
/// (`piece` carries the state as for `feature`), added to the plain row on
/// the first THREAT_WIDTH values. Shared by the king buckets.
#[inline(always)]
fn state_row(net: &Network, persp: usize, v: View, piece: usize, sq: usize) -> &[i8; THREAT_WIDTH] {
    debug_assert!(STATE_ROWS && piece >> 4 >= 1 && piece >> 4 < 4 && piece & 15 < 12);
    let i = ((piece >> 4) - 1) * 768 + unsafe { *PIECE_OFFSET.get_unchecked(persp).get_unchecked(piece & 15) } + (sq ^ v.flip);
    unsafe { net.threat_weights.get_unchecked(i) }
}

/// `out[..THREAT_WIDTH] += Σ add - Σ sub` over 8-bit rows.
#[inline(always)]
fn add_sub_state_rows<'a>(
    out: &mut [i16; HIDDEN],
    add: impl Iterator<Item = &'a [i8; THREAT_WIDTH]>,
    sub: impl Iterator<Item = &'a [i8; THREAT_WIDTH]>,
) {
    for w in add {
        for i in 0..THREAT_WIDTH {
            out[i] = out[i].wrapping_add(w[i] as i16);
        }
    }
    for w in sub {
        for i in 0..THREAT_WIDTH {
            out[i] = out[i].wrapping_sub(w[i] as i16);
        }
    }
}

/// The rows of one update: 16-bit rows to add and remove, and (input set 5)
/// 8-bit rows to add and remove on the first THREAT_WIDTH values. Kept as
/// addresses so that each is worked out once, not once per slice.
struct Rows<'a> {
    add: [&'a [i16; HIDDEN]; ROW_SLOTS],
    sub: [&'a [i16; HIDDEN]; ROW_SLOTS],
    add8: [&'a [i8; THREAT_WIDTH]; STATE_SLOTS],
    sub8: [&'a [i8; THREAT_WIDTH]; STATE_SLOTS],
    n: [usize; 4],
}

/// Room in `Rows`: every piece of a board, and the move's own.
const ROW_SLOTS: usize = if STATES > 1 { 34 } else { 2 };
const STATE_SLOTS: usize = if STATE_ROWS { 34 } else { 0 };
static ZERO_ROW: [i16; HIDDEN] = [0; HIDDEN];
static ZERO_ROW8: [i8; THREAT_WIDTH] = [0; THREAT_WIDTH];

impl<'a> Rows<'a> {
    #[inline(always)]
    fn new(
        add: impl Iterator<Item = &'a [i16; HIDDEN]>,
        sub: impl Iterator<Item = &'a [i16; HIDDEN]>,
        add8: impl Iterator<Item = &'a [i8; THREAT_WIDTH]>,
        sub8: impl Iterator<Item = &'a [i8; THREAT_WIDTH]>,
    ) -> Rows<'a> {
        let mut r = Rows {
            add: [&ZERO_ROW; ROW_SLOTS],
            sub: [&ZERO_ROW; ROW_SLOTS],
            add8: [&ZERO_ROW8; STATE_SLOTS],
            sub8: [&ZERO_ROW8; STATE_SLOTS],
            n: [0; 4],
        };
        for w in add {
            r.add[r.n[0]] = w;
            r.n[0] += 1;
        }
        for w in sub {
            r.sub[r.n[1]] = w;
            r.n[1] += 1;
        }
        for w in add8 {
            r.add8[r.n[2]] = w;
            r.n[2] += 1;
        }
        for w in sub8 {
            r.sub8[r.n[3]] = w;
            r.n[3] += 1;
        }
        r
    }
}

/// `add_sub_mixed` fused with `activate` over the result for `weights`.
#[inline(always)]
fn mixed_and_activate(out: &mut [i16; HIDDEN], src: &[i16; HIDDEN], r: &Rows, weights: &[i16]) -> i32 {
    debug_assert!(weights.len() == HIDDEN);
    #[cfg(target_feature = "avx2")]
    if HIDDEN % 64 == 0 && THREAT_WIDTH % 64 == 0 {
        return unsafe { avx2::mixed_output_sum(weights.as_ptr(), out.as_mut_ptr(), src.as_ptr(), r) };
    }
    add_sub_mixed(out, src, r);
    activate(out, weights)
}

/// `out = src + Σ add - Σ sub` over the rows of `r`, a slice of the
/// accumulator at a time so that each value is read and written once.
#[inline(always)]
fn add_sub_mixed(out: &mut [i16; HIDDEN], src: &[i16; HIDDEN], r: &Rows) {
    let (a, s, a8, s8) = (&r.add[..r.n[0]], &r.sub[..r.n[1]], &r.add8[..r.n[2]], &r.sub8[..r.n[3]]);
    let (na, ns, na8, ns8) = (a.len(), s.len(), a8.len(), s8.len());
    const TILE: usize = if HIDDEN % 64 == 0 && THREAT_WIDTH % 64 == 0 { 64 } else { 16 };
    let mut t = 0;
    while t < HIDDEN {
        let mut tile: [i16; TILE] = src[t..t + TILE].try_into().unwrap();
        for w in &a[..na] {
            let w = &w[t..t + TILE];
            for i in 0..TILE {
                tile[i] = tile[i].wrapping_add(w[i]);
            }
        }
        for w in &s[..ns] {
            let w = &w[t..t + TILE];
            for i in 0..TILE {
                tile[i] = tile[i].wrapping_sub(w[i]);
            }
        }
        if t < THREAT_WIDTH {
            for w in &a8[..na8] {
                let w = &w[t..t + TILE];
                for i in 0..TILE {
                    tile[i] = tile[i].wrapping_add(w[i] as i16);
                }
            }
            for w in &s8[..ns8] {
                let w = &w[t..t + TILE];
                for i in 0..TILE {
                    tile[i] = tile[i].wrapping_sub(w[i] as i16);
                }
            }
        }
        out[t..t + TILE].copy_from_slice(&tile);
        t += TILE;
    }
}

/// Pieces added and removed by one move, at most: with piece states, the
/// move's own two and one per other piece whose state changes.
const MAX_CHANGES: usize = if STATES > 1 { 34 } else { 2 };
/// State rows added and removed by one move, at most (input set 5).
const MAX_STATE_CHANGES: usize = if STATE_ROWS { 34 } else { 0 };

#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct Entry {
    vals: [[i16; HIDDEN]; 2],
    computed: [bool; 2],
    /// A king move changed this view's orientation: rebuild rather than update.
    refresh: [bool; 2],
    n_add: u8,
    n_sub: u8,
    /// (piece, square); with piece states the piece's state in bits 4-6 of
    /// the piece, filled in by `complete_states`.
    add: [(u8, u8); MAX_CHANGES],
    sub: [(u8, u8); MAX_CHANGES],
    /// Input set 5: the state rows to add and remove, (piece with its
    /// state, square), filled in by `complete_states`.
    n_state_add: u8,
    n_state_sub: u8,
    state_add: [(u8, u8); MAX_STATE_CHANGES],
    state_sub: [(u8, u8); MAX_STATE_CHANGES],
    /// With piece states: the board's states (see `piece_states`), and
    /// whether they and the state changes are known.
    states: States,
    states_known: bool,
}

/// Input sets 3 and 4, by square: the pieces that a piece of the other
/// side attacks, those that a piece of their own side attacks (defends),
/// and with set 4 those attacked by a piece of the other side worth less
/// (pawn < knight = bishop < rook < queen). Kings are in none.
#[derive(Clone, Copy, Default, PartialEq)]
struct States {
    attacked: u64,
    defended: u64,
    lesser: u64,
}

impl States {
    /// A piece's state in the bits `feature` expects.
    #[inline(always)]
    fn bits(self, sq: usize) -> u8 {
        (((self.attacked >> sq) & 1) << 4 | ((self.defended >> sq) & 1) << 5 | ((self.lesser >> sq) & 1) << 6) as u8
    }

    /// The squares of the pieces in state `s`.
    #[inline(always)]
    fn mask(self, s: usize) -> u64 {
        let pick = |set: u64, on: bool| if on { set } else { !set };
        pick(self.attacked, s & 1 != 0) & pick(self.defended, s & 2 != 0) & pick(self.lesser, s & 4 != 0)
    }

    /// The squares whose state differs.
    #[inline(always)]
    fn changed(self, other: States) -> u64 {
        (self.attacked ^ other.attacked) | (self.defended ^ other.defended) | (self.lesser ^ other.lesser)
    }
}

/// The piece states of a board (see `States`). A slider attacks the first
/// piece on each line.
#[inline]
fn piece_states(pos: &Position) -> States {
    const NOT_A: u64 = !0x0101_0101_0101_0101;
    const NOT_H: u64 = !0x8080_8080_8080_8080;
    let occ = pos.occ();
    let p = &pos.pieces;
    // Per side: all its attacks, and those of its pawns, minor pieces and
    // rooks.
    let (mut att, mut by_pawn, mut by_minor, mut by_rook) = ([0u64; 2], [0u64; 2], [0u64; 2], [0u64; 2]);
    for c in [WHITE, BLACK] {
        let us = pos.colors[c];
        let pawns = p[PAWN] & us;
        by_pawn[c] = if c == WHITE {
            ((pawns & NOT_A) << 7) | ((pawns & NOT_H) << 9)
        } else {
            ((pawns & NOT_A) >> 9) | ((pawns & NOT_H) >> 7)
        };
        let mut b = p[KNIGHT] & us;
        while b != 0 {
            by_minor[c] |= knight_attacks(pop_lsb(&mut b));
        }
        let mut b = p[BISHOP] & us;
        while b != 0 {
            by_minor[c] |= bishop_attacks(pop_lsb(&mut b), occ);
        }
        let mut b = p[ROOK] & us;
        while b != 0 {
            by_rook[c] |= rook_attacks(pop_lsb(&mut b), occ);
        }
        let mut a = by_pawn[c] | by_minor[c] | by_rook[c] | king_attacks(lsb(p[KING] & us));
        let mut b = p[QUEEN] & us;
        while b != 0 {
            a |= queen_attacks(pop_lsb(&mut b), occ);
        }
        att[c] = a;
    }
    let side = [pos.colors[WHITE] & !p[KING], pos.colors[BLACK] & !p[KING]];
    let mut s = States {
        attacked: (side[WHITE] & att[BLACK]) | (side[BLACK] & att[WHITE]),
        defended: (side[WHITE] & att[WHITE]) | (side[BLACK] & att[BLACK]),
        lesser: 0,
    };
    if STATES == 8 {
        for c in [WHITE, BLACK] {
            let e = c ^ 1;
            s.lesser |= side[c]
                & ((!p[PAWN] & by_pawn[e]) | ((p[ROOK] | p[QUEEN]) & by_minor[e]) | (p[QUEEN] & by_rook[e]));
        }
    }
    s
}

/// The accumulator of one view orientation and the board it was built for.
#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct Cached {
    vals: [i16; HIDDEN],
    pieces: [u64; 6],
    colors: [u64; 2],
    states: States,
}

/// The threat part of one ply, for each view: the threat features the move
/// that led here added and removed (worked out when the move is pushed), the
/// orientation of this ply's board, and the threat accumulator. Only used by
/// networks with threat inputs.
#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct ThreatEntry {
    vals: [[i16; THREAT_WIDTH]; 2],
    add: [[u32; MAX_DELTAS]; 2],
    sub: [[u32; MAX_DELTAS]; 2],
    n_add: [u8; 2],
    n_sub: [u8; 2],
    flip: [u8; 2],
    computed: [bool; 2],
}

/// Room in the scratch lists of threat features to add and remove: a whole
/// board's threats.
const SCRATCH: usize = MAX_THREATS;

/// What `apply_threats` starts from.
#[derive(Clone, Copy)]
enum Base<'a> {
    Zero,
    From(&'a [i16; THREAT_WIDTH]),
}

/// Threat rows are added a slice of the accumulator at a time, as in `refresh`.
const THREAT_TILE: usize = if THREAT_WIDTH % 128 == 0 {
    128
} else if THREAT_WIDTH % 64 == 0 {
    64
} else if THREAT_WIDTH % 32 == 0 {
    32
} else {
    16
};

/// `out = base + Σ rows(add) - Σ rows(sub)` over 8-bit threat rows.
/// Wrapping is harmless: the result fits (see `Network::threat_weights`).
#[inline]
fn apply_threats(net: &Network, out: &mut [i16; THREAT_WIDTH], base: Base, add: &[u32], sub: &[u32]) {
    let mut t = 0;
    while t < THREAT_WIDTH {
        let mut tile: [i16; THREAT_TILE] = match base {
            Base::Zero => [0; THREAT_TILE],
            Base::From(s) => s[t..t + THREAT_TILE].try_into().unwrap(),
        };
        for &f in add {
            debug_assert!((f as usize) < THREAT_ROWS);
            let w = unsafe { &net.threat_weights.get_unchecked(f as usize)[t..t + THREAT_TILE] };
            for i in 0..THREAT_TILE {
                tile[i] = tile[i].wrapping_add(w[i] as i16);
            }
        }
        for &f in sub {
            debug_assert!((f as usize) < THREAT_ROWS);
            let w = unsafe { &net.threat_weights.get_unchecked(f as usize)[t..t + THREAT_TILE] };
            for i in 0..THREAT_TILE {
                tile[i] = tile[i].wrapping_sub(w[i] as i16);
            }
        }
        out[t..t + THREAT_TILE].copy_from_slice(&tile);
        t += THREAT_TILE;
    }
}

/// Ask for a line of memory ahead of its use.
#[inline(always)]
fn prefetch<T>(p: *const T) {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::x86_64::_mm_prefetch::<{ core::arch::x86_64::_MM_HINT_T0 }>(p.cast());
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        core::arch::asm!("prfm pldl1keep, [{0}]", in(reg) p, options(nostack, readonly, preserves_flags));
    }
}

/// Sort `deltas` into features of the view `persp` oriented by `flip`,
/// without branches: each feature is written to both lists and counted in
/// the one it belongs to. Both need room for all of `deltas`. The rows are
/// fetched from memory meanwhile: a few dozen scattered rows of a table of
/// many megabytes are mostly not in the nearer caches.
#[inline(always)]
fn sort_deltas(
    net: &Network,
    deltas: &[u32],
    persp: usize,
    flip: usize,
    added: &mut [u32],
    na: &mut usize,
    removed: &mut [u32],
    nr: &mut usize,
) {
    debug_assert!(*na + deltas.len() <= added.len() && *nr + deltas.len() <= removed.len());
    for &k in deltas {
        let (f, counts) = threats::feature(persp, flip, k);
        let add = k & ADDED != 0;
        let row = net.threat_weights.as_ptr().wrapping_add(f).cast::<i8>();
        for line in (0..THREAT_WIDTH).step_by(64) {
            prefetch(row.wrapping_add(line));
        }
        unsafe {
            *added.get_unchecked_mut(*na) = f as u32;
            *removed.get_unchecked_mut(*nr) = f as u32;
        }
        *na += (counts & add) as usize;
        *nr += (counts & !add) as usize;
    }
}

/// `activate` over the sum of the piece and threat accumulators. Each is
/// exact, so the saturating sum clamps to 0..=QA as the true sum would.
#[inline(always)]
fn activate_sum(pieces: &[i16; HIDDEN], threats: &[i16; THREAT_WIDTH], weights: &[i16]) -> i32 {
    let mut x = *pieces;
    for i in 0..THREAT_WIDTH {
        x[i] = pieces[i].saturating_add(threats[i]);
    }
    activate(&x, weights)
}

pub struct Accumulators {
    stack: Box<[Entry]>,
    cache: Box<[Cached]>,
    /// The network the cache was filled from.
    cache_net: *const Network,
    /// One entry per ply when the network has threat inputs, else none.
    threat: Box<[ThreatEntry]>,
    /// Scratch lists of threat features to add and remove.
    added: Box<[u32; SCRATCH]>,
    removed: Box<[u32; SCRATCH]>,
}

// The raw pointer is only compared, never dereferenced.
unsafe impl Send for Accumulators {}

#[inline(always)]
fn add_sub(out: &mut [i16; HIDDEN], src: &[i16; HIDDEN], a: &[i16; HIDDEN], s: &[i16; HIDDEN]) {
    for i in 0..HIDDEN {
        out[i] = src[i] + a[i] - s[i];
    }
}

#[inline(always)]
fn add_sub2(out: &mut [i16; HIDDEN], src: &[i16; HIDDEN], a: &[i16; HIDDEN], s1: &[i16; HIDDEN], s2: &[i16; HIDDEN]) {
    for i in 0..HIDDEN {
        out[i] = src[i] + a[i] - s1[i] - s2[i];
    }
}

#[inline(always)]
fn add2_sub2(
    out: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    a1: &[i16; HIDDEN],
    a2: &[i16; HIDDEN],
    s1: &[i16; HIDDEN],
    s2: &[i16; HIDDEN],
) {
    for i in 0..HIDDEN {
        out[i] = src[i] + a1[i] + a2[i] - s1[i] - s2[i];
    }
}

/// `out = src + Σ add - Σ sub` over any number of rows (see `add_sub_mixed`).
#[inline(always)]
fn add_sub_rows<'a>(
    out: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    add: impl Iterator<Item = &'a [i16; HIDDEN]>,
    sub: impl Iterator<Item = &'a [i16; HIDDEN]>,
) {
    add_sub_mixed(out, src, &Rows::new(add, sub, std::iter::empty(), std::iter::empty()));
}

/// Bring the cached accumulator for this view's orientation in line with
/// `pos`, whose piece states are `states` (unused without them), and copy
/// it out.
fn refresh(
    net: &Network,
    cache: &mut [Cached],
    out: &mut [i16; HIDDEN],
    pos: &Position,
    persp: usize,
    states: States,
) {
    let v = view(persp, pos.king_sq(persp));
    let c = &mut cache[v.slot(persp)];
    // A board has at most 32 pieces, so at most 32 are added and 32 removed.
    let (mut added, mut removed) = ([0usize; 32], [0usize; 32]);
    let (mut n_add, mut n_sub) = (0, 0);
    for s in 0..STATES {
        let (in_now, in_was) = if STATES > 1 { (states.mask(s), c.states.mask(s)) } else { (!0, !0) };
        for colour in [WHITE, BLACK] {
            for pt in PAWN..=KING {
                let now = pos.pieces[pt] & pos.colors[colour] & in_now;
                let was = c.pieces[pt] & c.colors[colour] & in_was;
                let piece = s << 4 | (colour * 6 + pt);
                let mut bits = now & !was;
                while bits != 0 {
                    added[n_add] = feature(persp, v, piece, pop_lsb(&mut bits));
                    n_add += 1;
                }
                let mut bits = was & !now;
                while bits != 0 {
                    removed[n_sub] = feature(persp, v, piece, pop_lsb(&mut bits));
                    n_sub += 1;
                }
            }
        }
    }
    // Input set 5: the state rows of the pieces whose state or square differs.
    let (mut s_added, mut s_removed) = ([(0usize, 0usize); 32], [(0usize, 0usize); 32]);
    let (mut n_s_add, mut n_s_sub) = (0, 0);
    if STATE_ROWS {
        for s in 1..4 {
            let (in_now, in_was) = (states.mask(s), c.states.mask(s));
            for piece in 0..12 {
                let now = pos.pieces[piece % 6] & pos.colors[piece / 6] & in_now;
                let was = c.pieces[piece % 6] & c.colors[piece / 6] & in_was;
                let mut bits = now & !was;
                while bits != 0 {
                    s_added[n_s_add] = (s << 4 | piece, pop_lsb(&mut bits));
                    n_s_add += 1;
                }
                let mut bits = was & !now;
                while bits != 0 {
                    s_removed[n_s_sub] = (s << 4 | piece, pop_lsb(&mut bits));
                    n_s_sub += 1;
                }
            }
        }
    }
    c.pieces = pos.pieces;
    c.colors = pos.colors;
    c.states = states;
    // A slice of the accumulator at a time, small enough to stay in
    // registers while every changed piece is added or removed: each value is
    // read and written once instead of once per piece.
    const TILE: usize = if HIDDEN % 128 == 0 {
        128
    } else if HIDDEN % 64 == 0 {
        64
    } else if HIDDEN % 32 == 0 {
        32
    } else {
        16
    };
    let mut t = 0;
    while t < HIDDEN {
        let mut tile: [i16; TILE] = c.vals[t..t + TILE].try_into().unwrap();
        for &f in &added[..n_add] {
            let w = &row(net, f)[t..t + TILE];
            for i in 0..TILE {
                tile[i] = tile[i].wrapping_add(w[i]);
            }
        }
        for &f in &removed[..n_sub] {
            let w = &row(net, f)[t..t + TILE];
            for i in 0..TILE {
                tile[i] = tile[i].wrapping_sub(w[i]);
            }
        }
        c.vals[t..t + TILE].copy_from_slice(&tile);
        out[t..t + TILE].copy_from_slice(&tile);
        t += TILE;
    }
    if STATE_ROWS && n_s_add + n_s_sub > 0 {
        let w = |&(piece, sq): &(usize, usize)| state_row(net, persp, v, piece, sq);
        add_sub_state_rows(&mut c.vals, s_added[..n_s_add].iter().map(w), s_removed[..n_s_sub].iter().map(w));
        *out = c.vals;
    }
}

/// The output layer on x86-64: clamping by saturation, and several sums so
/// that the multiply-adds do not wait on each other.
#[cfg(target_feature = "avx2")]
mod avx2 {
    use super::{HIDDEN, QA};
    use core::arch::x86_64::*;

    #[inline(always)]
    pub unsafe fn load(p: *const i16) -> __m256i {
        unsafe { _mm256_loadu_si256(p.cast()) }
    }

    /// clamp(x, 0, QA) of two vectors in three instructions instead of
    /// four: packing to bytes saturates to 0..=255, and unpacking each half
    /// with zeros puts the lanes back in their original order.
    #[inline(always)]
    unsafe fn clamp2(a: __m256i, b: __m256i) -> (__m256i, __m256i) {
        const { assert!(QA == 255) };
        unsafe {
            let p = _mm256_packus_epi16(a, b);
            let zero = _mm256_setzero_si256();
            (_mm256_unpacklo_epi8(p, zero), _mm256_unpackhi_epi8(p, zero))
        }
    }

    /// `mixed_and_activate`, 64 values at a time, so that the loops over
    /// the rows run once per 64 values; needs HIDDEN and THREAT_WIDTH to be
    /// multiples of 64 (`mixed_and_activate` checks).
    #[inline(always)]
    pub unsafe fn mixed_output_sum(w: *const i16, out: *mut i16, src: *const i16, r: &super::Rows) -> i32 {
        let (a, s, a8, s8) = (&r.add[..r.n[0]], &r.sub[..r.n[1]], &r.add8[..r.n[2]], &r.sub8[..r.n[3]]);
        unsafe {
            let row8 = |p: *const i8, i: usize, k: usize| _mm256_cvtepi8_epi16(_mm_loadu_si128(p.add(i + 16 * k).cast()));
            let mut sum = [_mm256_setzero_si256(); 4];
            let mut i = 0;
            while i < HIDDEN {
                let mut v = [load(src.add(i)), load(src.add(i + 16)), load(src.add(i + 32)), load(src.add(i + 48))];
                for x in a {
                    for k in 0..4 {
                        v[k] = _mm256_add_epi16(v[k], load(x.as_ptr().add(i + 16 * k)));
                    }
                }
                for x in s {
                    for k in 0..4 {
                        v[k] = _mm256_sub_epi16(v[k], load(x.as_ptr().add(i + 16 * k)));
                    }
                }
                if i < super::THREAT_WIDTH {
                    for x in a8 {
                        for k in 0..4 {
                            v[k] = _mm256_add_epi16(v[k], row8(x.as_ptr(), i, k));
                        }
                    }
                    for x in s8 {
                        for k in 0..4 {
                            v[k] = _mm256_sub_epi16(v[k], row8(x.as_ptr(), i, k));
                        }
                    }
                }
                for k in 0..4 {
                    _mm256_storeu_si256(out.add(i + 16 * k).cast(), v[k]);
                }
                let (x0, x1) = clamp2(v[0], v[1]);
                let (x2, x3) = clamp2(v[2], v[3]);
                sum[0] = term(sum[0], x0, w.add(i));
                sum[1] = term(sum[1], x1, w.add(i + 16));
                sum[2] = term(sum[2], x2, w.add(i + 32));
                sum[3] = term(sum[3], x3, w.add(i + 48));
                i += 64;
            }
            let total = _mm256_add_epi32(_mm256_add_epi32(sum[0], sum[1]), _mm256_add_epi32(sum[2], sum[3]));
            let t = _mm_add_epi32(_mm256_castsi256_si128(total), _mm256_extracti128_si256::<1>(total));
            let t = _mm_add_epi32(t, _mm_shuffle_epi32::<0b01_00_11_10>(t));
            let t = _mm_add_epi32(t, _mm_shuffle_epi32::<0b00_00_00_01>(t));
            _mm_cvtsi128_si32(t)
        }
    }

    /// `sum` plus x^2 * w summed in pairs, given y = x * w, which fits in 16
    /// bits because |w| <= 127.
    #[inline(always)]
    unsafe fn dot(sum: __m256i, y: __m256i, x: __m256i) -> __m256i {
        #[cfg(target_feature = "avxvnni")]
        unsafe {
            _mm256_dpwssd_avx_epi32(sum, y, x)
        }
        #[cfg(not(target_feature = "avxvnni"))]
        unsafe {
            _mm256_add_epi32(sum, _mm256_madd_epi16(y, x))
        }
    }

    #[inline(always)]
    unsafe fn term(sum: __m256i, x: __m256i, w: *const i16) -> __m256i {
        unsafe { dot(sum, _mm256_mullo_epi16(x, load(w)), x) }
    }

    /// Σ clamp(x, 0, QA)^2 * w over the accumulator whose 16 values at `i`
    /// are `acc(i)`, called once for each `i` in increasing order.
    #[inline(always)]
    pub unsafe fn output_sum(w: *const i16, mut acc: impl FnMut(usize) -> __m256i) -> i32 {
        unsafe {
            let mut s = [_mm256_setzero_si256(); 4];
            let mut i = 0;
            while i + 64 <= HIDDEN {
                let (x0, x1) = clamp2(acc(i), acc(i + 16));
                let (x2, x3) = clamp2(acc(i + 32), acc(i + 48));
                s[0] = term(s[0], x0, w.add(i));
                s[1] = term(s[1], x1, w.add(i + 16));
                s[2] = term(s[2], x2, w.add(i + 32));
                s[3] = term(s[3], x3, w.add(i + 48));
                i += 64;
            }
            if HIDDEN % 64 >= 32 {
                let (x0, x1) = clamp2(acc(i), acc(i + 16));
                s[0] = term(s[0], x0, w.add(i));
                s[1] = term(s[1], x1, w.add(i + 16));
                i += 32;
            }
            if HIDDEN % 32 == 16 {
                let x = _mm256_min_epi16(_mm256_max_epi16(acc(i), _mm256_setzero_si256()), _mm256_set1_epi16(QA as i16));
                s[2] = term(s[2], x, w.add(i));
            }
            let sum = _mm256_add_epi32(_mm256_add_epi32(s[0], s[1]), _mm256_add_epi32(s[2], s[3]));
            let s = _mm_add_epi32(_mm256_castsi256_si128(sum), _mm256_extracti128_si256::<1>(sum));
            let s = _mm_add_epi32(s, _mm_shuffle_epi32::<0b01_00_11_10>(s));
            let s = _mm_add_epi32(s, _mm_shuffle_epi32::<0b00_00_00_01>(s));
            _mm_cvtsi128_si32(s)
        }
    }
}

/// Sum over one accumulator of clamp(x, 0, QA)^2 * weight. Every version
/// computes exactly the same integer, so the bench node count is the same
/// on every machine.
#[inline(always)]
fn activate(acc: &[i16; HIDDEN], weights: &[i16]) -> i32 {
    debug_assert!(weights.len() == HIDDEN);
    const { assert!(HIDDEN % 16 == 0) };
    #[cfg(target_feature = "avx2")]
    unsafe {
        avx2::output_sum(weights.as_ptr(), |i| avx2::load(acc.as_ptr().add(i)))
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        use core::arch::aarch64::*;
        let zero = vdupq_n_s16(0);
        let qa = vdupq_n_s16(QA as i16);
        let (mut s0, mut s1, mut s2, mut s3) = (vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0));
        let mut i = 0;
        while i < HIDDEN {
            let x0 = vminq_s16(vmaxq_s16(vld1q_s16(acc.as_ptr().add(i)), zero), qa);
            let x1 = vminq_s16(vmaxq_s16(vld1q_s16(acc.as_ptr().add(i + 8)), zero), qa);
            // x * w fits in 16 bits because |w| <= 127; the widening
            // multiply-add by x again gives x^2 * w exactly.
            let y0 = vmulq_s16(x0, vld1q_s16(weights.as_ptr().add(i)));
            let y1 = vmulq_s16(x1, vld1q_s16(weights.as_ptr().add(i + 8)));
            s0 = vmlal_s16(s0, vget_low_s16(y0), vget_low_s16(x0));
            s1 = vmlal_high_s16(s1, y0, x0);
            s2 = vmlal_s16(s2, vget_low_s16(y1), vget_low_s16(x1));
            s3 = vmlal_high_s16(s3, y1, x1);
            i += 16;
        }
        vaddvq_s32(vaddq_s32(vaddq_s32(s0, s1), vaddq_s32(s2, s3)))
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    {
        let mut sum = 0i32;
        for i in 0..HIDDEN {
            let x = (acc[i] as i32).clamp(0, QA);
            sum += x * weights[i] as i32 * x;
        }
        sum
    }
}

/// `out = src + Σadd - Σsub`, and over the result the same sum as `activate`
/// with `weights`: one pass over the accumulator instead of two. The integers
/// are those of `update` followed by `activate`, so the bench count is the
/// same.
#[inline(always)]
fn update_and_activate<const A: usize, const S: usize>(
    out: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    add: [&[i16; HIDDEN]; A],
    sub: [&[i16; HIDDEN]; S],
    weights: &[i16],
) -> i32 {
    debug_assert!(weights.len() == HIDDEN);
    const { assert!(HIDDEN % 16 == 0) };
    #[cfg(target_feature = "avx2")]
    unsafe {
        use core::arch::x86_64::*;
        avx2::output_sum(weights.as_ptr(), |i| {
            let mut v = avx2::load(src.as_ptr().add(i));
            for a in add {
                v = _mm256_add_epi16(v, avx2::load(a.as_ptr().add(i)));
            }
            for s in sub {
                v = _mm256_sub_epi16(v, avx2::load(s.as_ptr().add(i)));
            }
            _mm256_storeu_si256(out.as_mut_ptr().add(i).cast(), v);
            v
        })
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        use core::arch::aarch64::*;
        let zero = vdupq_n_s16(0);
        let qa = vdupq_n_s16(QA as i16);
        let (mut s0, mut s1, mut s2, mut s3) = (vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0));
        let mut i = 0;
        while i < HIDDEN {
            let mut v0 = vld1q_s16(src.as_ptr().add(i));
            let mut v1 = vld1q_s16(src.as_ptr().add(i + 8));
            for a in add {
                v0 = vaddq_s16(v0, vld1q_s16(a.as_ptr().add(i)));
                v1 = vaddq_s16(v1, vld1q_s16(a.as_ptr().add(i + 8)));
            }
            for s in sub {
                v0 = vsubq_s16(v0, vld1q_s16(s.as_ptr().add(i)));
                v1 = vsubq_s16(v1, vld1q_s16(s.as_ptr().add(i + 8)));
            }
            vst1q_s16(out.as_mut_ptr().add(i), v0);
            vst1q_s16(out.as_mut_ptr().add(i + 8), v1);
            let x0 = vminq_s16(vmaxq_s16(v0, zero), qa);
            let x1 = vminq_s16(vmaxq_s16(v1, zero), qa);
            let y0 = vmulq_s16(x0, vld1q_s16(weights.as_ptr().add(i)));
            let y1 = vmulq_s16(x1, vld1q_s16(weights.as_ptr().add(i + 8)));
            s0 = vmlal_s16(s0, vget_low_s16(y0), vget_low_s16(x0));
            s1 = vmlal_high_s16(s1, y0, x0);
            s2 = vmlal_s16(s2, vget_low_s16(y1), vget_low_s16(x1));
            s3 = vmlal_high_s16(s3, y1, x1);
            i += 16;
        }
        vaddvq_s32(vaddq_s32(vaddq_s32(s0, s1), vaddq_s32(s2, s3)))
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    {
        let mut sum = 0i32;
        for i in 0..HIDDEN {
            let mut v = src[i];
            for a in add {
                v += a[i];
            }
            for s in sub {
                v -= s[i];
            }
            out[i] = v;
            let x = (v as i32).clamp(0, QA);
            sum += x * weights[i] as i32 * x;
        }
        sum
    }
}

impl Accumulators {
    pub fn new() -> Accumulators {
        let empty = Entry {
            vals: [[0; HIDDEN]; 2],
            computed: [false; 2],
            refresh: [false; 2],
            n_add: 0,
            n_sub: 0,
            add: [(0, 0); MAX_CHANGES],
            sub: [(0, 0); MAX_CHANGES],
            n_state_add: 0,
            n_state_sub: 0,
            state_add: [(0, 0); MAX_STATE_CHANGES],
            state_sub: [(0, 0); MAX_STATE_CHANGES],
            states: States::default(),
            states_known: false,
        };
        let blank = Cached { vals: [0; HIDDEN], pieces: [0; 6], colors: [0; 2], states: States::default() };
        let no_threats = ThreatEntry {
            vals: [[0; THREAT_WIDTH]; 2],
            add: [[0; MAX_DELTAS]; 2],
            sub: [[0; MAX_DELTAS]; 2],
            n_add: [0; 2],
            n_sub: [0; 2],
            flip: [0; 2],
            computed: [false; 2],
        };
        Accumulators {
            stack: vec![empty; MAX_PLY + 8].into_boxed_slice(),
            cache: vec![blank; 4 * INPUT_BUCKETS].into_boxed_slice(),
            cache_net: std::ptr::null(),
            threat: vec![no_threats; if THREATS { MAX_PLY + 8 } else { 0 }].into_boxed_slice(),
            added: Box::new([0; SCRATCH]),
            removed: Box::new([0; SCRATCH]),
        }
    }

    /// Start a search: compute both views of the root position.
    pub fn reset(&mut self, net: &Network, pos: &Position) {
        if !std::ptr::eq(self.cache_net, net) {
            // An empty board has just the biases.
            for c in self.cache.iter_mut() {
                *c = Cached { vals: net.ft_bias, pieces: [0; 6], colors: [0; 2], states: States::default() };
            }
            self.cache_net = net;
        }
        let e = &mut self.stack[0];
        if PIECE_STATES {
            e.states = piece_states(pos);
            e.states_known = true;
        }
        for persp in [WHITE, BLACK] {
            refresh(net, &mut self.cache, &mut e.vals[persp], pos, persp, e.states);
        }
        e.computed = [true; 2];
        e.refresh = [false; 2];
        if THREATS {
            self.threat[0].computed = [false; 2];
            for persp in [WHITE, BLACK] {
                self.threat[0].flip[persp] = view(persp, pos.king_sq(persp)).flip as u8;
                self.threats_at(net, pos, 0, persp);
            }
        }
    }

    /// Record how `mv`, played in `prev`, changes the features. `ply` is the
    /// ply of the position after the move.
    #[inline]
    pub fn push(&mut self, ply: usize, prev: &Position, mv: Move) {
        if PIECE_STATES {
            self.complete_states(ply - 1, prev);
        }
        let e = &mut self.stack[ply];
        e.computed = [false; 2];
        e.refresh = [false; 2];
        e.states_known = false;
        (e.n_state_add, e.n_state_sub) = (0, 0);
        let us = prev.stm;
        let (from, to) = (mv.from(), mv.to());
        let piece = prev.piece_on(from);
        e.sub[0] = (piece as u8, from as u8);
        e.n_sub = 1;
        let placed = if mv.is_promo() { make_piece(us, mv.promo_type()) } else { piece as u8 };
        e.add[0] = (placed, to as u8);
        e.n_add = 1;
        if mv.is_en_passant() {
            e.sub[1] = (make_piece(us ^ 1, PAWN), (to ^ 8) as u8);
            e.n_sub = 2;
        } else if mv.is_capture() {
            e.sub[1] = (prev.piece_on(to) as u8, to as u8);
            e.n_sub = 2;
        } else if mv.is_castle() {
            let (rook_from, rook_to) = if mv.flag() == KING_CASTLE { (to + 1, to - 1) } else { (to - 2, to + 1) };
            let rook = make_piece(us, ROOK);
            e.sub[1] = (rook, rook_from as u8);
            e.add[1] = (rook, rook_to as u8);
            e.n_sub = 2;
            e.n_add = 2;
        }
        if piece % 6 == KING {
            e.refresh[us] = view(us, from) != view(us, to);
        }
        if THREATS && !self.cache_net.is_null() {
            // The changed threats as features of both views, worked out now
            // so that their rows are on their way from memory by the time
            // the position is evaluated.
            let buf: &mut [u32; MAX_DELTAS] = (&mut self.added[..MAX_DELTAS]).try_into().unwrap();
            let n = threats::deltas(prev, mv, buf);
            // The network of the last reset; networks are never freed.
            let net = unsafe { &*self.cache_net };
            let t = &mut self.threat[ply];
            for persp in [WHITE, BLACK] {
                let king = if piece == make_piece(persp, KING) as usize { to } else { prev.king_sq(persp) };
                let flip = view(persp, king).flip;
                t.flip[persp] = flip as u8;
                let (mut na, mut nr) = (0, 0);
                sort_deltas(net, &buf[..n], persp, flip, &mut t.add[persp], &mut na, &mut t.sub[persp], &mut nr);
                (t.n_add[persp], t.n_sub[persp]) = (na as u8, nr as u8);
            }
            t.computed = [false; 2];
        }
    }

    /// A null move changes no features.
    #[inline]
    pub fn push_null(&mut self, ply: usize, prev: &Position) {
        if PIECE_STATES {
            self.complete_states(ply - 1, prev);
        }
        let (before, after) = self.stack.split_at_mut(ply);
        let e = &mut after[0];
        e.computed = [false; 2];
        e.refresh = [false; 2];
        e.n_add = 0;
        e.n_sub = 0;
        (e.n_state_add, e.n_state_sub) = (0, 0);
        // The same board: the same piece states.
        (e.states, e.states_known) = (before[ply - 1].states, true);
        if THREATS {
            let t = &mut self.threat[ply];
            for persp in [WHITE, BLACK] {
                t.flip[persp] = view(persp, prev.king_sq(persp)).flip as u8;
            }
            t.n_add = [0; 2];
            t.n_sub = [0; 2];
            t.computed = [false; 2];
        }
    }

    /// With piece states: work out the states of the board at `ply`, `pos`,
    /// and complete that ply's changes with them: the states of the pieces
    /// the move moved, and the pieces whose state it changed. Its parent's
    /// states must be known (the push of `ply` saw to that).
    #[inline]
    fn complete_states(&mut self, ply: usize, pos: &Position) {
        if self.stack[ply].states_known {
            return;
        }
        let states = piece_states(pos);
        let (before, after) = self.stack.split_at_mut(ply);
        let e = &mut after[0];
        (e.states, e.states_known) = (states, true);
        // The root has no move (and without a network nothing reset it).
        let Some(p) = before.last() else { return };
        debug_assert!(p.states_known);
        if STATE_ROWS {
            // The plain rows stay as the move made them; each piece whose
            // state is not the first also has a state row, on its square.
            let (mut na, mut ns) = (0, 0);
            let mut touched = 0;
            for &(piece, sq) in &e.sub[..e.n_sub as usize] {
                touched |= bit(sq as usize);
                let b = p.states.bits(sq as usize);
                e.state_sub[ns] = (piece | b, sq);
                ns += (b != 0) as usize;
            }
            for &(piece, sq) in &e.add[..e.n_add as usize] {
                touched |= bit(sq as usize);
                let b = states.bits(sq as usize);
                e.state_add[na] = (piece | b, sq);
                na += (b != 0) as usize;
            }
            let mut changed = states.changed(p.states) & !touched;
            while changed != 0 {
                let sq = pop_lsb(&mut changed);
                let piece = pos.board[sq];
                let (old, new) = (p.states.bits(sq), states.bits(sq));
                e.state_sub[ns] = (piece | old, sq as u8);
                ns += (old != 0) as usize;
                e.state_add[na] = (piece | new, sq as u8);
                na += (new != 0) as usize;
            }
            (e.n_state_add, e.n_state_sub) = (na as u8, ns as u8);
            return;
        }
        let mut touched = 0;
        for c in &mut e.sub[..e.n_sub as usize] {
            touched |= bit(c.1 as usize);
            c.0 |= p.states.bits(c.1 as usize);
        }
        for c in &mut e.add[..e.n_add as usize] {
            touched |= bit(c.1 as usize);
            c.0 |= states.bits(c.1 as usize);
        }
        // Squares the move left alone hold the same piece on both boards.
        let mut changed = states.changed(p.states) & !touched;
        let (mut na, mut ns) = (e.n_add as usize, e.n_sub as usize);
        while changed != 0 {
            let sq = pop_lsb(&mut changed);
            let piece = pos.board[sq];
            e.sub[ns] = (piece | p.states.bits(sq), sq as u8);
            e.add[na] = (piece | states.bits(sq), sq as u8);
            (na, ns) = (na + 1, ns + 1);
        }
        (e.n_add, e.n_sub) = (na as u8, ns as u8);
    }

    fn update(&mut self, net: &Network, ply: usize, persp: usize, v: View) {
        let (before, after) = self.stack.split_at_mut(ply);
        let (src, e) = (&before[ply - 1].vals[persp], &mut after[0]);
        let w = |(piece, sq): (u8, u8)| row(net, feature(persp, v, piece as usize, sq as usize));
        let out = &mut e.vals[persp];
        if STATE_ROWS && e.n_state_add + e.n_state_sub > 0 {
            // Plain and state rows in one pass over the accumulator.
            let s = |&(piece, sq): &(u8, u8)| state_row(net, persp, v, piece as usize, sq as usize);
            let rows = Rows::new(
                e.add[..e.n_add as usize].iter().map(|&c| w(c)),
                e.sub[..e.n_sub as usize].iter().map(|&c| w(c)),
                e.state_add[..e.n_state_add as usize].iter().map(s),
                e.state_sub[..e.n_state_sub as usize].iter().map(s),
            );
            add_sub_mixed(out, src, &rows);
        } else {
            match (e.n_add, e.n_sub) {
                (1, 1) => add_sub(out, src, w(e.add[0]), w(e.sub[0])),
                (1, 2) => add_sub2(out, src, w(e.add[0]), w(e.sub[0]), w(e.sub[1])),
                (2, 2) => add2_sub2(out, src, w(e.add[0]), w(e.add[1]), w(e.sub[0]), w(e.sub[1])),
                (0, 0) => *out = *src,
                (a, s) => add_sub_rows(out, src, e.add[..a as usize].iter().map(|&c| w(c)), e.sub[..s as usize].iter().map(|&c| w(c))),
            }
        }
        e.computed[persp] = true;
    }

    /// The last step of `update`, fused with the output layer's sum over the
    /// result for `weights`.
    fn update_activate(&mut self, net: &Network, ply: usize, persp: usize, v: View, weights: &[i16]) -> i32 {
        if STATE_ROWS && self.stack[ply].n_state_add + self.stack[ply].n_state_sub > 0 {
            let (before, after) = self.stack.split_at_mut(ply);
            let (src, e) = (&before[ply - 1].vals[persp], &mut after[0]);
            let w = |&(piece, sq): &(u8, u8)| row(net, feature(persp, v, piece as usize, sq as usize));
            let s = |&(piece, sq): &(u8, u8)| state_row(net, persp, v, piece as usize, sq as usize);
            let rows = Rows::new(
                e.add[..e.n_add as usize].iter().map(w),
                e.sub[..e.n_sub as usize].iter().map(w),
                e.state_add[..e.n_state_add as usize].iter().map(s),
                e.state_sub[..e.n_state_sub as usize].iter().map(s),
            );
            e.computed[persp] = true;
            return mixed_and_activate(&mut e.vals[persp], src, &rows, weights);
        }
        let (before, after) = self.stack.split_at_mut(ply);
        let (src, e) = (&before[ply - 1].vals[persp], &mut after[0]);
        let w = |(piece, sq): (u8, u8)| row(net, feature(persp, v, piece as usize, sq as usize));
        let out = &mut e.vals[persp];
        let sum = match (e.n_add, e.n_sub) {
            (1, 1) => update_and_activate(out, src, [w(e.add[0])], [w(e.sub[0])], weights),
            (1, 2) => update_and_activate(out, src, [w(e.add[0])], [w(e.sub[0]), w(e.sub[1])], weights),
            (2, 2) => update_and_activate(out, src, [w(e.add[0]), w(e.add[1])], [w(e.sub[0]), w(e.sub[1])], weights),
            (0, 0) => update_and_activate::<0, 0>(out, src, [], [], weights),
            (a, s) => {
                let rows = Rows::new(
                    e.add[..a as usize].iter().map(|&c| w(c)),
                    e.sub[..s as usize].iter().map(|&c| w(c)),
                    std::iter::empty(),
                    std::iter::empty(),
                );
                mixed_and_activate(out, src, &rows, weights)
            }
        };
        e.computed[persp] = true;
        sum
    }
    /// Bring the piece accumulator of `persp` at `ply` up to date.
    fn pieces_at(&mut self, net: &Network, pos: &Position, ply: usize, persp: usize) {
        let mut j = ply;
        let incremental = loop {
            if self.stack[j].refresh[persp] {
                break false;
            }
            j -= 1;
            if self.stack[j].computed[persp] {
                break true;
            }
        };
        if incremental {
            let v = view(persp, pos.king_sq(persp));
            for i in j + 1..=ply {
                self.update(net, i, persp, v);
            }
        } else {
            let e = &mut self.stack[ply];
            refresh(net, &mut self.cache, &mut e.vals[persp], pos, persp, e.states);
            e.computed[persp] = true;
        }
    }

    /// Bring the threat accumulator of `persp` at `ply` up to date, and those
    /// of the plies between it and the nearest ancestor that has one, each
    /// from its parent by the features its move changed: their other
    /// children will need them too. If the view's orientation changed on
    /// the way, only `ply` is computed, from its board's full list.
    fn threats_at(&mut self, net: &Network, pos: &Position, ply: usize, persp: usize) {
        let ancestor = (0..ply).rev().find(|&j| self.threat[j].computed[persp]);
        let t = &mut self.threat;
        match ancestor {
            Some(j) if (j + 1..=ply).all(|i| t[i].flip[persp] == t[i - 1].flip[persp]) => {
                for i in j + 1..=ply {
                    let (before, after) = t.split_at_mut(i);
                    let e = &mut after[0];
                    let (add, sub) = (&e.add[persp][..e.n_add[persp] as usize], &e.sub[persp][..e.n_sub[persp] as usize]);
                    apply_threats(net, &mut e.vals[persp], Base::From(&before[i - 1].vals[persp]), add, sub);
                    e.computed[persp] = true;
                }
            }
            _ => {
                let mut keys = [0u32; MAX_THREATS];
                let n = threats::list(pos, &mut keys);
                for k in &mut keys[..n] {
                    *k |= ADDED;
                }
                let e = &mut t[ply];
                let (mut na, mut nr) = (0, 0);
                let (added, removed) = (&mut *self.added, &mut *self.removed);
                sort_deltas(net, &keys[..n], persp, e.flip[persp] as usize, &mut added[..], &mut na, &mut removed[..], &mut nr);
                apply_threats(net, &mut e.vals[persp], Base::Zero, &added[..na], &[]);
                e.computed[persp] = true;
            }
        }
    }

    /// `evaluate` for a network with threat inputs.
    fn evaluate_with_threats(&mut self, net: &Network, pos: &Position, ply: usize) -> i32 {
        let bucket = ((pos.occ().count_ones() as usize).saturating_sub(2) / 4).min(OUTPUT_BUCKETS - 1);
        let weights = &net.out_weights[bucket];
        let mut sum = 0;
        for persp in [WHITE, BLACK] {
            let half = if persp == pos.stm { &weights[..HIDDEN] } else { &weights[HIDDEN..] };
            if !self.stack[ply].computed[persp] {
                self.pieces_at(net, pos, ply, persp);
            }
            if !self.threat[ply].computed[persp] {
                self.threats_at(net, pos, ply, persp);
            }
            sum += activate_sum(&self.stack[ply].vals[persp], &self.threat[ply].vals[persp], half);
        }
        let cp = net.unscale.divide((sum / QA + net.out_bias[bucket]) as i64 * SCALE);
        cp.clamp(-(MATE_IN_MAX as i64 - 1), MATE_IN_MAX as i64 - 1) as i32
    }

    /// Score of `pos`, which is the position at `ply`, for the side to move.
    pub fn evaluate(&mut self, net: &Network, pos: &Position, ply: usize) -> i32 {
        if THREATS {
            return self.evaluate_with_threats(net, pos, ply);
        }
        if PIECE_STATES {
            self.complete_states(ply, pos);
        }
        let bucket = ((pos.occ().count_ones() as usize).saturating_sub(2) / 4).min(OUTPUT_BUCKETS - 1);
        let weights = &net.out_weights[bucket];
        let mut sum = 0;
        for persp in [WHITE, BLACK] {
            // The side to move's view meets the first half of the output weights.
            let half = if persp == pos.stm { &weights[..HIDDEN] } else { &weights[HIDDEN..] };
            if self.stack[ply].computed[persp] {
                sum += activate(&self.stack[ply].vals[persp], half);
                continue;
            }
            // Walk back to the nearest computed ancestor; a refresh on the
            // way means updating step by step is not possible.
            let mut j = ply;
            let incremental = loop {
                if self.stack[j].refresh[persp] {
                    break false;
                }
                j -= 1;
                if self.stack[j].computed[persp] {
                    break true;
                }
            };
            if incremental {
                let v = view(persp, pos.king_sq(persp));
                for i in j + 1..ply {
                    self.update(net, i, persp, v);
                }
                sum += self.update_activate(net, ply, persp, v, half);
            } else {
                let e = &mut self.stack[ply];
                refresh(net, &mut self.cache, &mut e.vals[persp], pos, persp, e.states);
                e.computed[persp] = true;
                sum += activate(&e.vals[persp], half);
            }
        }
        let cp = net.unscale.divide((sum / QA + net.out_bias[bucket]) as i64 * SCALE);
        // Never a score the search could mistake for a forced mate.
        cp.clamp(-(MATE_IN_MAX as i64 - 1), MATE_IN_MAX as i64 - 1) as i32
    }
}

/// Evaluate a position on its own, without any search state.
pub fn evaluate_fresh(net: &Network, pos: &Position) -> i32 {
    let mut acc = Accumulators::new();
    acc.reset(net, pos);
    acc.evaluate(net, pos, 0)
}

/// A network of small random weights, for testing the bookkeeping.
#[cfg(test)]
pub fn random_network(mut seed: u64) -> Box<Network> {
    let mut bytes = vec![0u8; HEADER + BODY];
    bytes[0..4].copy_from_slice(MAGIC);
    for (i, word) in [VERSION, HIDDEN as u32, INPUT_BUCKETS as u32, OUTPUT_BUCKETS as u32].iter().enumerate() {
        bytes[4 + 4 * i..8 + 4 * i].copy_from_slice(&word.to_le_bytes());
    }
    bytes[20..52].copy_from_slice(&KING_BUCKETS);
    bytes[52..56].copy_from_slice(&64u32.to_le_bytes());
    bytes[56..60].copy_from_slice(&THREAT_SET.to_le_bytes());
    bytes[60..64].copy_from_slice(&(if THREAT_ROWS > 0 { THREAT_WIDTH as u32 } else { 0 }).to_le_bytes());
    // Output weights are kept small enough for any hidden size to pass the
    // overflow checks in `parse`.
    let inputs = INPUT_BUCKETS * 768 * STATES * HIDDEN + HIDDEN;
    let outputs = inputs..inputs + OUTPUT_BUCKETS * 2 * HIDDEN;
    let small = (16_000 / HIDDEN as u64).clamp(1, 63);
    for (i, pair) in bytes[HEADER..].chunks_exact_mut(2).enumerate() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let reach = if outputs.contains(&i) { small } else { 63 };
        pair.copy_from_slice(&((seed % (2 * reach + 1)) as i16 - reach as i16).to_le_bytes());
    }
    parse(&bytes).unwrap()
}

#[cfg(test)]
mod activate_tests {
    use super::*;

    /// Every vector version of the output layer gives the integer of the
    /// plain formula, for any accumulator and any weights a network may have.
    #[test]
    fn activate_matches_formula() {
        #[repr(align(64))]
        struct Aligned([i16; HIDDEN]);
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let edges = [i16::MIN, -1, 0, 1, 127, 254, 255, 256, i16::MAX];
        let mut acc = Aligned([0; HIDDEN]);
        let mut weights = vec![0i16; HIDDEN];
        for round in 0..300 {
            for i in 0..HIDDEN {
                let r = next();
                acc.0[i] = if r % 4 == 0 { edges[(r >> 8) as usize % edges.len()] } else { ((r >> 16) % 400) as i16 - 100 };
                weights[i] = match r % 64 {
                    0 => 127,
                    1 => -127,
                    _ => ((r >> 32) % 129) as i16 - 64,
                };
            }
            let expected: i64 = (0..HIDDEN)
                .map(|i| {
                    let x = (acc.0[i] as i64).clamp(0, QA as i64);
                    x * x * weights[i] as i64
                })
                .sum();
            assert_eq!(activate(&acc.0, &weights) as i64, expected, "round {round}");
        }
    }

    /// The fused update gives the accumulator of the plain update and the
    /// output sum of `activate` over it, for every move shape.
    #[test]
    fn update_and_activate_matches_update_then_activate() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut row = || -> Box<[i16; HIDDEN]> {
            let mut r = Box::new([0i16; HIDDEN]);
            r.iter_mut().for_each(|x| *x = (next() % 401) as i16 - 200);
            r
        };
        let (src, a1, a2, s1, s2) = (row(), row(), row(), row(), row());
        let weights: Vec<i16> = row().iter().map(|w| w % 128).collect();
        let check = |out: &[i16; HIDDEN], sum: i32, adds: &[&[i16; HIDDEN]], subs: &[&[i16; HIDDEN]]| {
            let mut plain = *src;
            for i in 0..HIDDEN {
                plain[i] += adds.iter().map(|a| a[i]).sum::<i16>() - subs.iter().map(|s| s[i]).sum::<i16>();
            }
            assert!(out == &plain);
            assert_eq!(sum, activate(&plain, &weights));
        };
        let mut out = [0i16; HIDDEN];
        let sum = update_and_activate(&mut out, &src, [&*a1], [&*s1], &weights);
        check(&out, sum, &[&*a1], &[&*s1]);
        let sum = update_and_activate(&mut out, &src, [&*a1], [&*s1, &*s2], &weights);
        check(&out, sum, &[&*a1], &[&*s1, &*s2]);
        let sum = update_and_activate(&mut out, &src, [&*a1, &*a2], [&*s1, &*s2], &weights);
        check(&out, sum, &[&*a1, &*a2], &[&*s1, &*s2]);
        let sum = update_and_activate::<0, 0>(&mut out, &src, [], [], &weights);
        check(&out, sum, &[], &[]);
    }
}

#[cfg(test)]
mod divisor_tests {
    use super::Divisor;

    #[test]
    fn divisor_matches_division() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for qb in (1..=1024u64).chain([1 << 18].map(|d| d / 255)) {
            let d = 255 * qb;
            let divisor = Divisor::new(d);
            let edge = (1i64 << 46) - 1;
            for n in [0, 1, -1, d as i64, -(d as i64), d as i64 - 1, d as i64 + 1, edge, -edge] {
                assert_eq!(divisor.divide(n), n / d as i64, "{n} / {d}");
            }
            for _ in 0..200 {
                let n = (next() >> 18) as i64 - (1 << 45);
                assert_eq!(divisor.divide(n), n / d as i64, "{n} / {d}");
                let small = (next() % (4 * d)) as i64 - 2 * d as i64;
                assert_eq!(divisor.divide(small), small / d as i64, "{small} / {d}");
            }
        }
    }
}
