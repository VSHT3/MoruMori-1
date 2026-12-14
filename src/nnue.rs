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

use crate::position::Position;
use crate::types::*;
use std::sync::atomic::{AtomicPtr, Ordering::Relaxed};

pub const HIDDEN: usize = 256;
pub const INPUT_BUCKETS: usize = 1;
pub const OUTPUT_BUCKETS: usize = 8;
/// King bucket for each square of the queenside half (a1, b1, c1, d1, a2, ...).
pub const KING_BUCKETS: [u8; 32] = [0; 32];

const QA: i32 = 255;
const QB: i32 = 64;
const SCALE: i32 = 400;

const MAGIC: &[u8; 4] = b"MGNA";
const VERSION: u32 = 1;
const HEADER: usize = 64;

#[repr(C, align(64))]
pub struct Network {
    ft_weights: [[i16; HIDDEN]; INPUT_BUCKETS * 768],
    ft_bias: [i16; HIDDEN],
    out_weights: [[i16; 2 * HIDDEN]; OUTPUT_BUCKETS],
    out_bias: [i16; OUTPUT_BUCKETS],
}

const PARAMS: usize = INPUT_BUCKETS * 768 * HIDDEN + HIDDEN + OUTPUT_BUCKETS * 2 * HIDDEN + OUTPUT_BUCKETS;

static NETWORK: AtomicPtr<Network> = AtomicPtr::new(std::ptr::null_mut());

#[cfg(embedded_net)]
static EMBEDDED: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/nets/morgana.nnue"));

/// The active network, if one is loaded.
#[inline(always)]
pub fn network() -> Option<&'static Network> {
    unsafe { NETWORK.load(Relaxed).as_ref() }
}

fn parse(bytes: &[u8]) -> Result<Box<Network>, String> {
    if bytes.len() < HEADER || &bytes[0..4] != MAGIC {
        return Err("not a Morgana network file".into());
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
    let body = &bytes[HEADER..];
    if body.len() != PARAMS * 2 {
        return Err(format!("network file holds {} bytes of weights, expected {}", body.len(), PARAMS * 2));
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
    let mut values = body.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]));
    let mut fill = |dst: &mut [i16]| dst.iter_mut().for_each(|d| *d = values.next().unwrap());
    net.ft_weights.iter_mut().for_each(|row| fill(row));
    fill(&mut net.ft_bias);
    net.out_weights.iter_mut().for_each(|row| fill(row));
    fill(&mut net.out_bias);
    Ok(net)
}

fn install(net: Box<Network>) {
    // Earlier networks are leaked on purpose: a search may still hold one.
    NETWORK.store(Box::into_raw(net), Relaxed);
}

/// Load the network built into the binary, if there is one.
pub fn init() {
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

#[inline(always)]
fn feature(persp: usize, v: View, piece: usize, sq: usize) -> usize {
    v.bucket * 768 + PIECE_OFFSET[persp][piece] + (sq ^ v.flip)
}

#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct Entry {
    vals: [[i16; HIDDEN]; 2],
    computed: [bool; 2],
    /// A king move changed this view's orientation: rebuild rather than update.
    refresh: [bool; 2],
    n_add: u8,
    n_sub: u8,
    add: [(u8, u8); 2],
    sub: [(u8, u8); 2],
}

pub struct Accumulators {
    stack: Box<[Entry]>,
}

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

fn refresh(net: &Network, out: &mut [i16; HIDDEN], pos: &Position, persp: usize) {
    let v = view(persp, pos.king_sq(persp));
    *out = net.ft_bias;
    let mut occ = pos.occ();
    while occ != 0 {
        let sq = pop_lsb(&mut occ);
        let w = &net.ft_weights[feature(persp, v, pos.piece_on(sq), sq)];
        for i in 0..HIDDEN {
            out[i] += w[i];
        }
    }
}

/// Sum over one accumulator of clamp(x, 0, QA)^2 * weight.
#[inline(always)]
fn activate(acc: &[i16; HIDDEN], weights: &[i16]) -> i32 {
    debug_assert!(weights.len() == HIDDEN);
    #[cfg(target_feature = "avx2")]
    unsafe {
        use core::arch::x86_64::*;
        let zero = _mm256_setzero_si256();
        let qa = _mm256_set1_epi16(QA as i16);
        let mut sum = _mm256_setzero_si256();
        let mut i = 0;
        while i < HIDDEN {
            let x = _mm256_load_si256(acc.as_ptr().add(i).cast());
            let w = _mm256_loadu_si256(weights.as_ptr().add(i).cast());
            let x = _mm256_min_epi16(_mm256_max_epi16(x, zero), qa);
            // x * w fits in 16 bits because |w| <= 127; multiplying by x
            // again while widening gives x^2 * w without overflow.
            sum = _mm256_add_epi32(sum, _mm256_madd_epi16(_mm256_mullo_epi16(x, w), x));
            i += 16;
        }
        let lo = _mm256_castsi256_si128(sum);
        let hi = _mm256_extracti128_si256::<1>(sum);
        let s = _mm_add_epi32(lo, hi);
        let s = _mm_add_epi32(s, _mm_shuffle_epi32::<0b01_00_11_10>(s));
        let s = _mm_add_epi32(s, _mm_shuffle_epi32::<0b00_00_00_01>(s));
        _mm_cvtsi128_si32(s)
    }
    #[cfg(not(target_feature = "avx2"))]
    {
        let mut sum = 0i32;
        for i in 0..HIDDEN {
            let x = (acc[i] as i32).clamp(0, QA);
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
            add: [(0, 0); 2],
            sub: [(0, 0); 2],
        };
        Accumulators { stack: vec![empty; MAX_PLY + 8].into_boxed_slice() }
    }

    /// Start a search: build both views of the root position from scratch.
    pub fn reset(&mut self, pos: &Position) {
        let Some(net) = network() else { return };
        let e = &mut self.stack[0];
        for persp in [WHITE, BLACK] {
            refresh(net, &mut e.vals[persp], pos, persp);
        }
        e.computed = [true; 2];
        e.refresh = [false; 2];
    }

    /// Record how `mv`, played in `prev`, changes the features. `ply` is the
    /// ply of the position after the move.
    #[inline]
    pub fn push(&mut self, ply: usize, prev: &Position, mv: Move) {
        let e = &mut self.stack[ply];
        e.computed = [false; 2];
        e.refresh = [false; 2];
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
    }

    /// A null move changes no features.
    #[inline]
    pub fn push_null(&mut self, ply: usize) {
        let e = &mut self.stack[ply];
        e.computed = [false; 2];
        e.refresh = [false; 2];
        e.n_add = 0;
        e.n_sub = 0;
    }

    fn update(&mut self, net: &Network, ply: usize, persp: usize, v: View) {
        let (before, after) = self.stack.split_at_mut(ply);
        let (src, e) = (&before[ply - 1].vals[persp], &mut after[0]);
        let w = |(piece, sq): (u8, u8)| &net.ft_weights[feature(persp, v, piece as usize, sq as usize)];
        let out = &mut e.vals[persp];
        match (e.n_add, e.n_sub) {
            (1, 1) => add_sub(out, src, w(e.add[0]), w(e.sub[0])),
            (1, 2) => add_sub2(out, src, w(e.add[0]), w(e.sub[0]), w(e.sub[1])),
            (2, 2) => add2_sub2(out, src, w(e.add[0]), w(e.add[1]), w(e.sub[0]), w(e.sub[1])),
            _ => *out = *src,
        }
        e.computed[persp] = true;
    }

    /// Score of `pos`, which is the position at `ply`, for the side to move.
    pub fn evaluate(&mut self, net: &Network, pos: &Position, ply: usize) -> i32 {
        for persp in [WHITE, BLACK] {
            if self.stack[ply].computed[persp] {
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
                for i in j + 1..=ply {
                    self.update(net, i, persp, v);
                }
            } else {
                let e = &mut self.stack[ply];
                refresh(net, &mut e.vals[persp], pos, persp);
                e.computed[persp] = true;
            }
        }
        let e = &self.stack[ply];
        let bucket = ((pos.occ().count_ones() as usize).saturating_sub(2) / 4).min(OUTPUT_BUCKETS - 1);
        let weights = &net.out_weights[bucket];
        let sum = activate(&e.vals[pos.stm], &weights[..HIDDEN])
            + activate(&e.vals[pos.stm ^ 1], &weights[HIDDEN..]);
        (sum / QA + net.out_bias[bucket] as i32) * SCALE / (QA * QB)
    }
}

/// Evaluate a position on its own, without any search state.
pub fn evaluate_fresh(net: &Network, pos: &Position) -> i32 {
    let mut acc = Accumulators::new();
    acc.reset(pos);
    acc.evaluate(net, pos, 0)
}
