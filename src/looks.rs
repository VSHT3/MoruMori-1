//! `f_s_self`: how often reduced first looks beat alpha, counted by kind of
//! move while the engine plays, and the depth each kind is given for it.
//!
//! A kind is compared with all first looks at the same place (expected node
//! type, depth left) that were searched to the same depth. So a kind that is
//! already looked at deeper is measured against others looked at as deep, and
//! the shift does not feed on itself: it follows the ratio, it is not added up.

/// Expected node type (cut, all, principal variation) by depth left.
pub const PLACES: usize = 9;
/// See `Worker::kind_of_move`.
pub const KINDS: usize = 17;
/// Classes of looked-at depth.
const DEPTHS: usize = 8;

const PLY: i32 = 1024;
/// Shift for a kind that beats alpha twice as often as the others.
const STEP: f64 = 256.0;
/// Looks that must stand behind a rate before anything is compared with it.
const BASE: f64 = 256.0;
/// Successes, seen and expected together, before a kind is shifted at all.
const HONEST: f64 = 16.0;
/// Added to both sides of a ratio, so that few successes say little.
const PRIOR: f64 = 8.0;
/// Counts are halved at these sizes: old positions fade.
const FULL_RATE: f64 = 65536.0;
const FULL_KIND: f64 = 512.0;

#[derive(Clone, Copy, Default)]
struct Kind {
    /// First looks that beat alpha, and how many would have at the common rate.
    beat: f64,
    expected: f64,
    looks: u32,
    shift: i32,
}

pub struct Looks {
    /// First looks, and those that beat alpha, by place and looked-at depth.
    rates: [[f64; 2]; PLACES * DEPTHS],
    kinds: [Kind; PLACES * KINDS],
    /// The mean shift of the looks at each place. It is taken off, so that
    /// the kinds only share out the depth that the place gives as a whole.
    mean: [f64; PLACES],
}

impl Looks {
    pub fn new() -> Looks {
        Looks {
            rates: [[0.0; 2]; PLACES * DEPTHS],
            kinds: [Kind::default(); PLACES * KINDS],
            mean: [0.0; PLACES],
        }
    }

    pub fn place(cut_node: bool, pv_node: bool, new_depth: i32) -> usize {
        let node = if pv_node { 2 } else { !cut_node as usize };
        node * 3 + (new_depth >= 4) as usize + (new_depth >= 8) as usize
    }

    /// Depth to add to the first look at a move, in 1/1024 ply.
    pub fn shift(&self, place: usize, kind: usize) -> i32 {
        (self.kinds[place * KINDS + kind].shift - self.mean[place] as i32).clamp(-PLY, PLY)
    }

    /// A first look to `depth` has ended.
    pub fn note(&mut self, place: usize, kind: usize, depth: i32, beat: bool) {
        const CLASS: [u8; 12] = [0, 0, 1, 2, 3, 4, 4, 5, 5, 6, 6, 6];
        let class = CLASS.get(depth as usize).map_or(DEPTHS - 1, |&c| c as usize);
        let [looks, beaten] = &mut self.rates[place * DEPTHS + class];
        let k = &mut self.kinds[place * KINDS + kind];
        self.mean[place] += (k.shift as f64 - self.mean[place]) / 4096.0;
        let beat = beat as i32 as f64;
        if *looks >= BASE {
            k.expected += *beaten / *looks;
            k.beat += beat;
            k.looks += 1;
            if k.looks % 64 == 0 {
                let known = k.beat + k.expected;
                k.shift = if known < HONEST {
                    0
                } else {
                    let ratio = (k.beat + PRIOR) / (k.expected + PRIOR);
                    ((STEP * ratio.log2()) as i32).clamp(-PLY, PLY)
                };
                if known > FULL_KIND {
                    k.beat /= 2.0;
                    k.expected /= 2.0;
                }
            }
        }
        *looks += 1.0;
        *beaten += beat;
        if *looks >= FULL_RATE {
            *looks /= 2.0;
            *beaten /= 2.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kind that succeeds more often at equal depth is looked at deeper, one
    /// that succeeds as often as the rest is left alone, and a kind that is
    /// merely looked at deeper is not taken for a good one.
    #[test]
    fn kinds_are_compared_at_equal_depth() {
        let mut l = Looks::new();
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut chance = |p: f64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            ((seed >> 11) as f64) < p * (1u64 << 53) as f64
        };
        for _ in 0..200_000 {
            // Depth 3 beats alpha in 4% of the looks, depth 9 in 20%.
            for _ in 0..4 {
                l.note(0, 0, 3, chance(0.04));
                l.note(0, 0, 9, chance(0.20));
            }
            l.note(0, 1, 3, chance(0.12));
            l.note(0, 2, 3, chance(0.01));
            l.note(0, 3, 9, chance(0.20));
        }
        let [same, good, bad, deep] = [0, 1, 2, 3].map(|kind| l.shift(0, kind));
        assert!(good > 200 && good <= PLY, "{good}");
        assert!(bad < -200 && bad >= -PLY, "{bad}");
        assert!(same.abs() < 100 && deep.abs() < 100 && (same - deep).abs() < 100, "{same} {deep}");
        assert_eq!(l.shift(1, 1), 0);
    }
}
