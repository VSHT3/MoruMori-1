//! The quiet gate: one rule for which quiet moves are worth searching.
//!
//! It estimates how likely a quiet move is to beat alpha from the depth, how
//! many moves came before it, how far the static evaluation is from alpha and
//! the move's history, and drops the move when that is less likely than the
//! least likely move worth its nodes at that depth. The weights are a logistic
//! fit to quiet moves our own search visited and also searched in full where
//! it would have pruned them; the least worthwhile chance was set depth by
//! depth so that about as many nodes go into quiets as under the four separate
//! rules it replaced (move count, futility, history and, in part, exchanges).
//!
//! Values are log-odds in 1/1024, zero at the gate.

use crate::params::*;
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

const DEPTHS: usize = 14;
/// Chance of the first quiet at each depth, above the least worthwhile one.
/// It must grow with depth: a move that was searched at one depth and is
/// dropped at the next is a mistake no later iteration puts right.
const BIAS: [f64; DEPTHS] =
    [0.196, 1.037, 1.881, 3.250, 4.535, 5.568, 6.210, 6.626, 6.957, 7.104, 7.406, 7.803, 8.267, 8.158];
/// The evaluation's lead over alpha is looked up in steps of 8 centipawns.
const GAP_LIMIT: i32 = 400;

static PLACE: [[AtomicI32; 64]; DEPTHS + 1] = [const { [const { AtomicI32::new(0) }; 64] }; DEPTHS + 1];
static GAP: [[AtomicI32; 101]; DEPTHS + 1] = [const { [const { AtomicI32::new(0) }; 101] }; DEPTHS + 1];

/// Fill the tables. Must run again whenever a tuning parameter changes.
pub fn init() {
    for d in 1..=DEPTHS {
        let ld = (d as f64).ln();
        for m in 0..64 {
            let lt = (m.max(1) as f64).ln();
            let v = BIAS[d - 1] + lt * (-0.750 - 0.148 * lt + 0.144 * ld);
            PLACE[d][m].store((v * 1024.0) as i32 + gate_shift() + gate_tilt() * (d as i32 - 5), Relaxed);
        }
        for k in 0..101 {
            let v = gap_at(k as i32 * 8 - GAP_LIMIT, d as i32);
            GAP[d][k].store(v * gate_gap() / 100, Relaxed);
        }
    }
}

fn gap_at(gap: i32, depth: i32) -> i32 {
    let g = gap as f32 / 100.0;
    let ld = (depth as f32).ln();
    let v = g * (3.025 - 0.769 * ld) + g.min(0.0) * (0.837 - 0.067 * ld)
        - 1.516 * (g - 1.0).max(0.0)
        - 2.388 * (g + 2.0).min(0.0);
    (v * 1024.0) as i32
}

/// What the evaluation's lead over alpha says about every quiet of a node.
#[inline(always)]
pub fn lead(depth: i32, gap: i32) -> i32 {
    let k = (gap.clamp(-GAP_LIMIT, GAP_LIMIT) + GAP_LIMIT + 4) >> 3;
    GAP[depth.min(DEPTHS as i32) as usize][k as usize].load(Relaxed)
}

/// What the number of moves already tried says.
#[inline(always)]
pub fn place(depth: i32, tried: usize) -> i32 {
    PLACE[depth.min(DEPTHS as i32) as usize][tried.min(63)].load(Relaxed)
}

/// What the move's history says.
#[inline(always)]
pub fn history(hist: i32) -> i32 {
    let h = hist.clamp(-24_000, 24_000);
    h * gate_hist() / 8192 + h.min(0) * gate_hist_neg() / 8192
}
