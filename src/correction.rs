//! A second network that corrects the first: a ceiling test at fixed nodes,
//! not a design. It was taught only what our attention labeller says about a
//! position beyond the score that labeller expects. The bundled file is then
//! two networks of one shape behind each other and a loudness in 256ths.

use crate::nnue::Network;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering::Relaxed};
use std::sync::LazyLock;

static SECOND: AtomicPtr<Network> = AtomicPtr::new(std::ptr::null_mut());
static LOUDNESS: AtomicU32 = AtomicU32::new(0);

/// Centipawns in which our evaluation predicts results as 1 / (1 + e^-x)
/// (fitted on 405,337 held-out positions).
const K: f64 = 104.0;
/// The corrected chance stays this far from 0 and 1.
const EDGE: f64 = 0.002;
/// `chance(LIMIT)` lies beyond 1 - EDGE.
const LIMIT: i32 = 700;

pub fn install(net: *mut Network, loudness: u32) {
    SECOND.store(net, Relaxed);
    LOUDNESS.store(loudness, Relaxed);
}

#[inline(always)]
pub fn network() -> &'static Network {
    // SAFETY: `nnue::init` runs first and a rejected file ends in null.
    unsafe { SECOND.load(Relaxed).as_ref().expect("no correction network") }
}

/// 1 / (1 + e^-x) from multiplications alone: a library's `exp` may differ
/// between machines, and the node counts must not.
fn chance(x: f64) -> f64 {
    let mut e = 1.0 - x / (1u64 << 26) as f64;
    for _ in 0..26 {
        e *= e;
    }
    1.0 / (1.0 + e)
}

static CHANCES: LazyLock<Vec<f64>> = LazyLock::new(|| (-LIMIT..=LIMIT).map(|cp| chance(cp as f64 / K)).collect());

/// The centipawns nearest above a chance.
fn centipawns(p: f64) -> i32 {
    CHANCES.partition_point(|&q| q < p) as i32 - LIMIT
}

/// `own` moved by what the correction network says. Its output `raw` is on
/// the scale of 400 and four times the change of the chance as taught.
pub fn apply(own: i32, raw: i32) -> i32 {
    if own.abs() > 1000 {
        return own;
    }
    let change = (chance(raw as f64 / 400.0) - 0.5) / 4.0 * LOUDNESS.load(Relaxed) as f64 / 256.0;
    let before = chance(own as f64 / K).clamp(EDGE, 1.0 - EDGE);
    own + centipawns((before + change).clamp(EDGE, 1.0 - EDGE)) - centipawns(before)
}
