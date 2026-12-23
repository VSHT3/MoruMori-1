//! A correction of the last layer, learned during the search (`f_online`).
//!
//! The evaluation is the dot product of the second layer's `L2` outputs with
//! fixed weights. This keeps, for each piece-count bucket, what should be
//! added to those weights and to the bias for the positions of this game:
//! the least-squares answer to the errors of the finished nodes, held near
//! zero by a prior and slowly forgetting. Unlike a correction table it says
//! something about positions that share no key with an earlier one.
//!
//! With the outputs x (and a one for the bias), the error e of the corrected
//! evaluation, and the covariance P of what is not known of the weights:
//!   v = P x,  z = 1 + x v,  w += e v / z,  P -= v v' / z,
//! and at every lesson P grows by `DRIFT` on its diagonal and leans back to
//! its start, w to zero, so that P stays bounded in a game of any length.
//! Plain sums and products in a fixed order, no fused ones: every machine
//! computes the same numbers.

use crate::nnue::{L2, OUTPUT_BUCKETS};

/// `L2` outputs and the bias, filled up to whole vectors.
const N: usize = L2 + 1;
const W: usize = (L2 + 1).next_multiple_of(8);
/// Variance of an unknown weight, against that of one node's error.
const PRIOR: f32 = 0.1;
/// How much of that variance comes back at every lesson.
const DRIFT: f32 = 1e-6;
const LEAN: f32 = DRIFT / PRIOR;
/// Most of an error, in centipawns, that one node can teach.
const MOST: i32 = 128;

type Row = [f32; W];

#[repr(C, align(64))]
struct Bucket {
    w: Row,
    p: [Row; N],
}

/// What an evaluation leaves behind for the lesson at the end of its node.
#[derive(Clone, Copy)]
pub struct Seen {
    pub key: u64,
    pub bucket: usize,
    pub out: [u8; L2],
    /// The correction as learned, before `online_share`.
    pub full: f32,
}

pub const UNSEEN: Seen = Seen { key: 0, bucket: 0, out: [0; L2], full: 0.0 };

pub struct Online(Vec<Bucket>);

#[inline(always)]
fn dot(a: &Row, b: &Row) -> f32 {
    let mut s = [0f32; 8];
    for (a, b) in a.chunks_exact(8).zip(b.chunks_exact(8)) {
        for k in 0..8 {
            s[k] += a[k] * b[k];
        }
    }
    ((s[0] + s[4]) + (s[2] + s[6])) + ((s[1] + s[5]) + (s[3] + s[7]))
}

#[inline(always)]
fn inputs(out: &[u8; L2]) -> Row {
    let mut x = [0f32; W];
    for i in 0..L2 {
        x[i] = out[i] as f32 * (1.0 / 127.0);
    }
    x[L2] = 1.0;
    x
}

impl Online {
    pub fn new() -> Online {
        let mut online = Online((0..OUTPUT_BUCKETS).map(|_| Bucket { w: [0.0; W], p: [[0.0; W]; N] }).collect());
        online.clear();
        online
    }

    pub fn clear(&mut self) {
        for b in &mut self.0 {
            b.w = [0.0; W];
            b.p = [[0.0; W]; N];
            for i in 0..N {
                b.p[i][i] = PRIOR;
            }
        }
    }

    /// The correction, in centipawns, for a position with these outputs.
    #[inline(always)]
    pub fn correction(&self, bucket: usize, out: &[u8; L2]) -> f32 {
        dot(&self.0[bucket].w, &inputs(out))
    }

    /// `error` centipawns were still missing at a position with these outputs.
    pub fn learn(&mut self, bucket: usize, out: &[u8; L2], error: i32) {
        let Bucket { w, p } = &mut self.0[bucket];
        let x = inputs(out);
        let mut v = [0f32; W];
        for i in 0..N {
            if x[i] != 0.0 {
                for j in 0..W {
                    v[j] += x[i] * p[i][j];
                }
            }
        }
        let r = 1.0 / (1.0 + dot(&x, &v));
        let step = r * error.clamp(-MOST, MOST) as f32;
        for j in 0..W {
            w[j] = w[j] * (1.0 - 0.5 * LEAN) + step * v[j];
        }
        for i in 0..N {
            // An output that has never been anything but zero knows nothing.
            if v[i] != 0.0 {
                let f = r * v[i];
                for j in 0..W {
                    p[i][j] = (p[i][j] - f * v[j]) * (1.0 - LEAN);
                }
                p[i][i] += DRIFT;
            }
        }
    }
}
