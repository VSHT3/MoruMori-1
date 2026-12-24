//! A second, small network for positions with few men (`cfg(small_net)`: the
//! bundled file has one, bit 12 of header word 13).
//!
//! From `border` men downwards it answers instead of the large network. It is
//! a plain format 3 network of its own shape: piece-square inputs, mirrored,
//! with its own king buckets, no threat rows and no pawn pairs, and the same
//! layers behind them, computed by the same kernels (`nnue_sparse.rs`
//! compiled a second time for its width).
//!
//! Men only ever leave the board, so a line crosses the border once and the
//! large network is never asked below it: its bookkeeping of threats stops
//! there (`push_small`). The small network's accumulators exist only below
//! the border. The first evaluation there, and one after a king move that
//! changes the view, sums a view up from its men, which are few; the others
//! add and take away what the moves changed. A line of moves with more
//! changes than there are men on the board is summed up anew as well.

use super::{Accumulators, HEADER, MAGIC, View, feature};
use crate::position::Position;
use crate::types::*;
use std::mem::MaybeUninit;

pub use super::small_arch::*;

/// What `nnue_sparse.rs` wants to know of the module around it. No row stops
/// short of the accumulator's end, since there are no threat rows.
type Weight = i8;
const THREAT_HIDDEN: usize = 0;
#[path = "nnue_sparse.rs"]
#[allow(dead_code)]
mod sparse;

/// What `sparse::random_file` writes into the header: format 3, and neither
/// threat rows nor pawn pairs.
#[cfg(test)]
const VERSION: u32 = 3;
#[cfg(all(test, not(pawn_pairs)))]
const THREAT_SET: u32 = 0;
#[cfg(all(test, pawn_pairs))]
const PAIR_WORD: u32 = 0;
/// Where the tests let the small network begin: high enough for their games
/// to cross it often.
#[cfg(test)]
pub const TEST_BORDER: u32 = 20;

/// Bytes of weights in the small network's part of a file.
const BODY: usize = INPUT_BUCKETS * 768 * HIDDEN + 2 * HIDDEN + OUTPUT_BUCKETS * sparse::HEAD_BYTES;

/// The most men it can be asked to play with; at least as many rows are added
/// at once.
const MEN: usize = 32;

#[repr(C, align(64))]
pub struct Network {
    ft_weights: [[i8; HIDDEN]; INPUT_BUCKETS * 768],
    ft_bias: [i16; HIDDEN],
    heads: [sparse::Head; OUTPUT_BUCKETS],
    out_scale: i64,
    /// It plays positions with at most so many men.
    border: u32,
}

/// Where a view of the small network stands at one ply.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    /// Not computed; the ply before leads to it.
    Pending = 0,
    Computed,
    /// Not computed, and a king move changed the view: the ply before is no
    /// help.
    Turned,
}

/// Both views' accumulators at one ply.
#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct Values([[i16; HIDDEN]; 2]);

pub struct Stack {
    values: Box<[Values]>,
    /// The network's border.
    border: u32,
}

impl Stack {
    pub fn new() -> Stack {
        Stack { values: vec![Values([[0; HIDDEN]; 2]); MAX_PLY + 8].into_boxed_slice(), border: 0 }
    }
}

/// The large network's part of a file's weights, and the small network with
/// its header and the border: the file ends with the small network, its size
/// in bytes and the border.
pub fn split(body: &[u8]) -> Option<(&[u8], (&[u8], u32))> {
    let (rest, border) = body.split_last_chunk::<4>()?;
    let (rest, size) = rest.split_last_chunk::<4>()?;
    let at = rest.len().checked_sub(u32::from_le_bytes(*size) as usize)?;
    let (large, small) = rest.split_at(at);
    Some((large, (small, u32::from_le_bytes(*border))))
}

/// Reads the small network `bytes`, its header included.
pub fn fill(net: &mut Network, (bytes, border): (&[u8], u32)) -> Result<(), String> {
    if bytes.len() != HEADER + BODY || &bytes[..4] != MAGIC {
        return Err(format!("the small network takes {} bytes, expected {}", bytes.len(), HEADER + BODY));
    }
    let word = |i: usize| u32::from_le_bytes(bytes[4 + 4 * i..8 + 4 * i].try_into().unwrap());
    let l1 = if L1 == 16 { [0, 16] } else { [L1 as u32; 2] };
    let shape = [word(0), word(1), word(2), word(3) & 0xffff, word(13), word(14)];
    if shape != [3, HIDDEN as u32, INPUT_BUCKETS as u32, OUTPUT_BUCKETS as u32, 0, 0]
        || !l1.contains(&(word(3) >> 16))
        || bytes[20..52] != KING_BUCKETS
    {
        return Err("the small network has another shape than the one this engine is built for".into());
    }
    if !(2..=MEN as u32).contains(&border) {
        return Err(format!("the small network's border is {border} men"));
    }
    net.border = border;
    sparse::fill(net, &bytes[HEADER..], word(12))?;
    // As in the large network: the row kernels negate rows, and want them in
    // their own order.
    if net.ft_weights.iter().flatten().any(|&w| w == i8::MIN) {
        return Err("small network input weight -128 (the trainer writes -127..=127)".into());
    }
    if sparse::stored(8) != 8 {
        for row in net.ft_weights.iter_mut() {
            let natural = *row;
            for i in 0..HIDDEN {
                row[sparse::stored(i)] = natural[i] ^ sparse::OFFSET;
            }
        }
    }
    Ok(())
}

#[inline(always)]
fn view(persp: usize, ksq: usize) -> View {
    let k = ksq ^ (persp * 56);
    let mirror = if k & 7 >= 4 { 7 } else { 0 };
    let k = k ^ mirror;
    View { flip: (persp * 56) ^ mirror, bucket: KING_BUCKETS[(k >> 3) * 4 + (k & 7)] as usize }
}

#[inline(always)]
fn row(net: &Network, persp: usize, v: View, piece: u8, sq: usize) -> *const i8 {
    let f = feature(persp, v, piece as usize, sq);
    debug_assert!(f < INPUT_BUCKETS * 768);
    unsafe { net.ft_weights.get_unchecked(f).as_ptr() }
}

impl Accumulators {
    /// Whether the small network plays `pos`.
    #[inline(always)]
    pub(super) fn is_small(&self, pos: &Position) -> bool {
        #[cfg(feature = "small-lab")]
        return pos.occ().count_ones() <= crate::small_lab::lab().border;
        #[cfg(not(feature = "small-lab"))]
        return pos.occ().count_ones() <= self.small.border;
    }

    /// What the move at `ply` won, for its mover.
    #[cfg(feature = "small-lab")]
    pub fn gain(&self, ply: usize) -> i32 {
        let e = &self.stack[ply];
        crate::small_lab::gain(&e.sub[..e.n_sub as usize], &e.add[..e.n_add as usize])
    }

    /// Start a search at `pos`. Below the border that is all there is to do,
    /// and the answer true: its views are computed when they are asked for.
    pub(super) fn reset_small(&mut self, net: &super::Network, pos: &Position) -> bool {
        self.small.border = net.small.border;
        self.stack[0].small = [State::Turned; 2];
        // The measurement goes on to ask both.
        !cfg!(feature = "small-lab") && self.is_small(pos)
    }

    /// The small network's part of `push`: true if the large one has no part
    /// in the position after `mv`.
    #[inline(always)]
    pub(super) fn push_small(&mut self, ply: usize, prev: &Position, mv: Move) -> bool {
        let e = &mut self.stack[ply];
        e.small = [State::Pending; 2];
        let men = prev.occ().count_ones() + e.n_add as u32 - e.n_sub as u32;
        if cfg!(not(feature = "small-lab")) && men > self.small.border {
            return false;
        }
        let (us, from) = (prev.stm, mv.from());
        if prev.board[from] as usize % 6 == KING && view(us, from) != view(us, mv.to()) {
            e.small[us] = State::Turned;
        }
        #[cfg(feature = "small-lab")]
        return men <= crate::small_lab::lab().border;
        #[cfg(not(feature = "small-lab"))]
        true
    }

    /// Score of `pos`, which is the position at `ply` and has at most
    /// `border` men, for the side to move.
    #[inline(never)]
    pub fn evaluate_small(&mut self, net: &super::Network, pos: &Position, ply: usize) -> i32 {
        let net = &net.small;
        let men = pos.occ().count_ones();
        let mut l1 = sparse::Input::new();
        for persp in [WHITE, BLACK] {
            // The side to move's products come first.
            let base = (persp ^ pos.stm) * (HIDDEN / 2);
            match self.computed_ply(ply, persp, men) {
                Some(from) if from == ply => sparse::transform(&self.small.values[ply].0[persp], &mut l1, base),
                Some(from) => {
                    let v = view(persp, pos.king_sq(persp));
                    for i in from + 1..ply {
                        self.step_small(net, i, persp, v, None);
                    }
                    self.step_small(net, ply, persp, v, Some((&mut l1, base)));
                }
                None => {
                    let v = view(persp, pos.king_sq(persp));
                    let mut add = [MaybeUninit::uninit(); MEN];
                    let mut n = 0;
                    let mut occ = pos.occ();
                    while occ != 0 {
                        let sq = pop_lsb(&mut occ);
                        add[n].write(row(net, persp, v, pos.board[sq], sq));
                        n += 1;
                    }
                    let add = unsafe { add[..n].assume_init_ref() };
                    let out = &mut self.small.values[ply].0[persp];
                    sparse::update_transform_rows(out, &net.ft_bias, add, &[], (0, 0), &mut l1, base);
                    self.stack[ply].small[persp] = State::Computed;
                }
            }
        }
        let bucket = ((men as usize).saturating_sub(2) / 4).min(OUTPUT_BUCKETS - 1);
        let cp = sparse::output(&net.heads[bucket], &l1) * net.out_scale / (sparse::UNIT << 10);
        // Never a score the search could mistake for a forced mate.
        cp.clamp(-(MATE_IN_MAX as i64 - 1), MATE_IN_MAX as i64 - 1) as i32
    }

    /// The nearest ply at or above `ply`, whose position has `men` men, from
    /// which the view can be brought up to date with fewer rows than there
    /// are men: none if the border, a king move that changed the view or too
    /// many moves lie between.
    #[inline(always)]
    fn computed_ply(&self, ply: usize, persp: usize, men: u32) -> Option<usize> {
        let (mut j, mut rows) = (ply, 0);
        loop {
            let e = &self.stack[j];
            match e.small[persp] {
                State::Computed => return Some(j),
                State::Turned => return None,
                State::Pending => {}
            }
            rows += (e.n_add + e.n_sub) as u32;
            // Above the border no ply is ever computed, and ply 0 is never
            // pending, so this ends.
            if rows >= men {
                return None;
            }
            j -= 1;
        }
    }

    /// Compute ply `ply` of the view `v` of `persp` from ply `ply - 1`; with
    /// `fuse`, also the pairwise products of the result, to its input from
    /// its base on.
    #[inline(always)]
    fn step_small(&mut self, net: &Network, ply: usize, persp: usize, v: View, fuse: Option<(&mut sparse::Input, usize)>) {
        let e = &mut self.stack[ply];
        e.small[persp] = State::Computed;
        let w = |(piece, sq): (u8, u8)| row(net, persp, v, piece, sq as usize);
        let (add, sub) = (e.add.map(w), e.sub.map(w));
        let (add, sub) = (&add[..e.n_add as usize], &sub[..e.n_sub as usize]);
        let (before, after) = self.small.values.split_at_mut(ply);
        let (src, out) = (&before[ply - 1].0[persp], &mut after[0].0[persp]);
        match fuse {
            Some((l1, base)) => sparse::update_transform_rows(out, src, add, sub, (0, 0), l1, base),
            None => sparse::apply_rows(out, src, add, sub, (0, 0)),
        }
    }
}

/// Put a small network of random weights at the end of a network file.
#[cfg(test)]
pub fn append(file: &mut Vec<u8>, seed: u64) {
    let word = u32::from_le_bytes(file[56..60].try_into().unwrap()) | super::SMALL_NET;
    file[56..60].copy_from_slice(&word.to_le_bytes());
    let small = sparse::random_file(!seed);
    file.extend_from_slice(&small);
    file.extend_from_slice(&(small.len() as u32).to_le_bytes());
    file.extend_from_slice(&TEST_BORDER.to_le_bytes());
}

/// A small network of random weights on its own, for the tests of its kernels.
#[cfg(test)]
fn random_network(seed: u64) -> Box<Network> {
    let file = sparse::random_file(seed);
    let mut net = unsafe { Box::<Network>::new_zeroed().assume_init() };
    fill(&mut net, (&file, TEST_BORDER)).unwrap();
    net
}

#[cfg(all(test, not(feature = "small-lab")))]
mod tests {
    use super::*;
    use crate::slow::Board;

    /// The small network's answer from its rows alone, by plain sums.
    fn scratch(net: &Network, pos: &Position) -> i32 {
        let mut l1 = sparse::Input::new();
        for persp in [WHITE, BLACK] {
            let v = view(persp, pos.king_sq(persp));
            let mut acc = Values([net.ft_bias, [0; HIDDEN]]);
            for sq in (0..64).filter(|&sq| pos.board[sq] != NO_PIECE) {
                let r = &net.ft_weights[feature(persp, v, pos.board[sq] as usize, sq)];
                (0..HIDDEN).for_each(|i| acc.0[0][i] += (r[sparse::stored(i)] ^ sparse::OFFSET) as i16);
            }
            sparse::transform(&acc.0[0], &mut l1, (persp ^ pos.stm) * (HIDDEN / 2));
        }
        let bucket = ((pos.occ().count_ones() as usize - 2) / 4).min(OUTPUT_BUCKETS - 1);
        (sparse::output(&net.heads[bucket], &l1) * net.out_scale / (sparse::UNIT << 10)) as i32
    }

    /// Which network answers depends on the men alone: the small one from
    /// the border downwards, whatever way led there, and none of its answers
    /// moves with the large one's weights or the other way round.
    #[test]
    fn the_border_divides_the_networks() {
        crate::attacks::init();
        let (one, two) = (super::super::random_network(1), super::super::random_network(2));
        // The large network of the one with the small network of the other.
        let mut mixed = super::super::random_network(1);
        mixed.small = *random_network(!2);
        let mut board = Board { rights: 0, ..Board::of(&Position::startpos()) };
        for men in (2..=32).rev() {
            let pos = board.position();
            assert_eq!(pos.occ().count_ones(), men);
            let value = super::super::evaluate_fresh(&mixed, &pos);
            if men <= TEST_BORDER {
                assert_eq!(value, scratch(&two.small, &pos), "{men} men");
                assert_eq!(value, super::super::evaluate_fresh(&two, &pos), "{men} men");
            } else {
                assert_eq!(value, super::super::evaluate_fresh(&one, &pos), "{men} men");
            }
            if let Some(sq) = board.at.iter().position(|&p| p != NO_PIECE && p as usize % 6 != KING) {
                board.at[sq] = NO_PIECE;
            }
        }
    }

    /// Games that cross the border, evaluated now and then, taken back above
    /// it and played on another way: always the plain sums.
    #[test]
    fn small_accumulators_are_exact() {
        crate::attacks::init();
        let net = super::super::random_network(0x5EED);
        let mut acc = Accumulators::new();
        let mut seed = 7u64;
        let mut next = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 20) as usize % n
        };
        let (mut below, mut crossed, mut kings) = (0, 0, 0);
        for game in 0..400 {
            let start = crate::threats::tests::STARTS[game % crate::threats::tests::STARTS.len()];
            let mut line = vec![Position::from_fen(start).unwrap()];
            acc.reset(&net, &line[0]);
            for _ in 0..200 {
                let ply = line.len();
                let pos = line[ply - 1];
                let legal = pos.legal_moves();
                if legal.len == 0 || ply > 100 || next(12) == 0 {
                    line.truncate(1 + next(ply));
                    continue;
                }
                let takes: Vec<Move> = legal.as_slice().iter().copied().filter(|m| m.is_capture()).collect();
                let mut after = pos;
                if ply > 1 && !pos.in_check() && next(16) == 0 {
                    acc.push_null(ply);
                    after.make_null();
                } else {
                    let mv = if !takes.is_empty() && next(3) == 0 { takes[next(takes.len())] } else { legal.get(next(legal.len)) };
                    acc.push(ply, &pos, mv);
                    after.make(mv);
                    kings += acc.stack[ply].small.contains(&State::Turned) as usize;
                }
                let small = |p: &Position| p.occ().count_ones() <= TEST_BORDER;
                crossed += (small(&after) && !small(&pos)) as usize;
                if next(3) == 0 {
                    let value = acc.evaluate(&net, &after, ply);
                    if small(&after) {
                        assert_eq!(value, scratch(&net.small, &after), "{}", after.fen());
                        below += 1;
                    } else {
                        assert_eq!(value, super::super::evaluate_fresh(&net, &after), "{}", after.fen());
                    }
                }
                line.push(after);
            }
        }
        assert!(below > 5_000 && crossed > 300 && kings > 1_000, "{below} {crossed} {kings}");
    }
}
