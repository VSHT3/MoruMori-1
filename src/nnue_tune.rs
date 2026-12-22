//! Tune build only: the last layer of a format 3 network (per piece-count
//! bucket `L2` weights and a bias) moved by UCI options, so that games can
//! tune it (scripts/head.py, scripts/spsa.py `--basis`).
//!
//! `head_<bucket>_w<j>` and `head_<bucket>_b` are whole numbers added to the
//! loaded network's own, in the units of the file: 1024ths for a weight,
//! `sparse::UNIT`ths for a bias. They stay in force when another network is
//! loaded.
//!
//! Bounds: a weight stays within +-32767, the 16 bits it has in the file and
//! in the AVX-512 kernel, so the 32-bit sum of `L2` activations of at most
//! 127 stays below 2^28; a bias stays below 2^28, as `sparse::fill` demands,
//! and is added in 64 bits. The options' ranges keep to that for the network
//! loaded when they are listed, and `apply` clamps for any other.

use super::*;
use sparse::L2;
use std::sync::Mutex;

/// Furthest a weight and a bias may be moved.
const WEIGHT_REACH: i32 = 8192;
const BIAS_REACH: i32 = 1 << 18;
const WEIGHT_MAX: i32 = i16::MAX as i32;
const BIAS_MAX: i32 = (1 << 28) - 1;

/// One number per bucket and last-layer weight, the bias at the end.
type Layer = [[i32; L2 + 1]; OUTPUT_BUCKETS];

struct State {
    /// As the network file has them.
    base: Layer,
    offset: Layer,
}

static STATE: Mutex<State> =
    Mutex::new(State { base: [[0; L2 + 1]; OUTPUT_BUCKETS], offset: [[0; L2 + 1]; OUTPUT_BUCKETS] });

const fn bounds(j: usize) -> (i32, i32) {
    if j == L2 { (BIAS_REACH, BIAS_MAX) } else { (WEIGHT_REACH, WEIGHT_MAX) }
}

fn apply(net: &mut Network, state: &State, bucket: usize, j: usize) {
    let max = bounds(j).1;
    let value = (state.base[bucket][j] + state.offset[bucket][j]).clamp(-max, max);
    let head = &mut net.heads[bucket];
    if j == L2 { head.l3_b = value } else { head.l3_w[j] = value }
}

/// Take over a network that is about to be used: the offsets set so far move it.
pub(super) fn adopt(mut net: Box<Network>) -> Box<Network> {
    let mut state = STATE.lock().unwrap();
    for bucket in 0..OUTPUT_BUCKETS {
        let head = &net.heads[bucket];
        state.base[bucket][..L2].copy_from_slice(&head.l3_w);
        state.base[bucket][L2] = head.l3_b;
        for j in 0..=L2 {
            apply(&mut net, &state, bucket, j);
        }
    }
    net
}

fn name(bucket: usize, j: usize) -> String {
    if j == L2 { format!("head_{bucket}_b") } else { format!("head_{bucket}_w{j}") }
}

/// Set the option `option`; false if there is none of that name. No search
/// may be running: the network in use is changed in place.
pub fn set(option: &str, value: i32) -> bool {
    let at = (0..OUTPUT_BUCKETS).flat_map(|b| (0..=L2).map(move |j| (b, j))).find(|&(b, j)| name(b, j) == option);
    let Some((bucket, j)) = at else { return false };
    let mut state = STATE.lock().unwrap();
    let reach = bounds(j).0;
    state.offset[bucket][j] = value.clamp(-reach, reach);
    if let Some(net) = unsafe { NETWORK.load(Relaxed).as_mut() } {
        apply(net, &state, bucket, j);
    }
    true
}

pub fn print_uci_options() {
    let state = STATE.lock().unwrap();
    for bucket in 0..OUTPUT_BUCKETS {
        for j in 0..=L2 {
            let ((reach, max), base) = (bounds(j), state.base[bucket][j]);
            let (low, high) = ((-max - base).max(-reach), (max - base).min(reach));
            println!("option name {} type spin default 0 min {} max {}", name(bucket, j), low.min(0), high.max(0));
        }
    }
}

/// A position's bucket, the activations the last layer weighs (0..=127) and
/// what the network adds to their weighted sum besides the bias.
///
/// They are read through `sparse::output` itself, with a last layer that
/// picks one of them, so they are the ones the evaluation uses.
pub fn activations(net: &Network, pos: &Position) -> (usize, [i64; L2], i64) {
    let bucket = ((pos.occ().count_ones() as usize).saturating_sub(2) / 4).min(OUTPUT_BUCKETS - 1);
    let mut acc = Accumulators::new();
    acc.reset(net, pos);
    let mut l1 = sparse::Input::new();
    for persp in [WHITE, BLACK] {
        let base = if persp == pos.stm { 0 } else { HIDDEN / 2 };
        sparse::transform(&acc.stack[0].vals[persp], &mut l1, base);
    }
    let mut head = net.heads[bucket].clone();
    head.l3_w = [0; L2];
    head.l3_b = 0;
    let direct = sparse::output(&head, &l1);
    let x = std::array::from_fn(|j| {
        head.l3_w = [0; L2];
        head.l3_w[j] = 1;
        sparse::output(&head, &l1) - direct
    });
    (bucket, x, direct)
}
