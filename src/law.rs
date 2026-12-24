//! One estimate for a late move: a small network of our own, taught on
//! our own search, that says from everything known when the move has been
//! made how likely it is that a full look would raise alpha (in doublings)
//! and how many nodes that look would take (likewise). The search gives a
//! move depth by the first and takes it by the second.

use std::sync::LazyLock;

/// Depth and place, for each of four kinds of late move (at a node expected
/// to cut or to fail, quiet or not), and the facts about node and move.
pub const FACTS: usize = 16 + 44;
const HIDDEN: usize = 32;

#[repr(align(64))]
struct Law {
    first: [[f32; HIDDEN]; FACTS],
    bias: [f32; HIDDEN],
    last: [[f32; 2]; HIDDEN],
    end: [f32; 2],
    /// [expected to fail][quiet][depth]: plies that make the mean reduction
    /// what it was before.
    shift: [[[f32; 17]; 2]; 2],
    /// Logarithms to base 2.
    log: [f32; 256],
}

static LAW: LazyLock<Box<Law>> = LazyLock::new(|| {
        let bytes = include_bytes!("law.bin");
        let mut numbers = bytes[8..].chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap()));
        let mut next = || numbers.next().unwrap();
        assert_eq!(bytes[..8], [(FACTS as i32).to_le_bytes(), (HIDDEN as i32).to_le_bytes()].concat()[..]);
        Box::new(Law {
            first: std::array::from_fn(|_| std::array::from_fn(|_| next())),
            bias: std::array::from_fn(|_| next()),
            last: std::array::from_fn(|_| std::array::from_fn(|_| next())),
            end: std::array::from_fn(|_| next()),
            shift: std::array::from_fn(|_| std::array::from_fn(|_| std::array::from_fn(|_| next()))),
            log: std::array::from_fn(|i| (i.max(1) as f64).log2() as f32),
        })
});

#[inline(always)]
pub fn log2(n: usize) -> f32 {
    LAW.log[n.min(255)]
}

#[inline(always)]
pub fn shift(all: bool, quiet: bool, depth: i32) -> f32 {
    LAW.shift[all as usize][quiet as usize][depth.min(16) as usize]
}

/// Doublings of the chance (below zero) and of the nodes.
#[inline(always)]
pub fn judge(facts: &[f32; FACTS]) -> (f32, f32) {
    let law = &**LAW;
    let mut hidden = law.bias;
    for (x, row) in facts.iter().zip(&law.first) {
        if *x != 0.0 {
            for (h, w) in hidden.iter_mut().zip(row) {
                *h += x * w;
            }
        }
    }
    let mut out = law.end;
    for (h, w) in hidden.iter().zip(&law.last) {
        let h = h.max(0.0);
        out[0] += h * w[0];
        out[1] += h * w[1];
    }
    (out[0] * std::f32::consts::LOG2_E, out[1])
}
