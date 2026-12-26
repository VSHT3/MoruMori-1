//! What the search has counted of its own decisions in this game, and
//! how far its constants move for it.
//!
//! Every count is a running mean that goes on from one search to the next. A new
//! game begins with the usual values, from 336 searches of 1.5 million nodes in games
//! of our own (root score below 150): there nothing moves. No factor or shift
//! leaves the range given here, whatever the counts say. Each thread has
//! its own counts, so that one thread plays the same game twice.
//!
//! (Margins that move with what the search has seen: like idea in older Stockfish
//! and RubiChess, in other forms.)
//!
//! What moves with a count was decided by searches of 2,000 nodes and more, with a
//! hash table of their own, that did not take the decision in question; the count
//! itself is only what tells the searches apart.

/// One, of a share or a centipawn, in the running means.
const ONE: i64 = 1 << 24;
/// One of the factors.
pub const UNIT: i32 = 1024;

// Where the means begin, which is also what they are measured from.
const LATE: i64 = ONE * 50 / 1000;
const STRAY: i64 = ONE * 11;

pub struct Counts {
    /// By side: of the quiets in the second half of the count that ends them, the
    /// share that beat alpha.
    late: [i64; 2],
    /// How far results lie from the evaluation of their node, in centipawns.
    stray: i64,
    /// Results since `unit` was worked out.
    fresh: u32,
    /// The square root of `stray` against its usual size.
    unit: i32,
}

/// The mean over about 2^`shift` cases takes in one more.
#[inline(always)]
fn take_in(mean: &mut i64, value: i64, shift: u32) {
    *mean += (value - *mean) >> shift;
}

/// `late * UNIT / LATE` as whole numbers divide, for every `late` from 0 to `ONE`
/// (a test tries them all).
const SHARE_SHIFT: u32 = 44;
const SHARE: i64 = ((UNIT as i64) << SHARE_SHIFT) / LATE + 1;

impl Counts {
    pub fn new() -> Counts {
        Counts { late: [LATE; 2], stray: STRAY, fresh: 0, unit: UNIT }
    }

    /// A quiet in the second half of the count has been searched.
    #[inline(always)]
    pub fn note_late(&mut self, side: usize, beat: bool) {
        take_in(&mut self.late[side], beat as i64 * ONE, 11);
    }

    /// The count that ends the quiets, `few` by the constants alone, for `side`.
    #[inline(always)]
    pub fn roomy(&self, few: i32, side: usize) -> i32 {
        (few * self.room(side) + UNIT / 2) / UNIT
    }

    #[inline(always)]
    fn room(&self, side: usize) -> i32 {
        ((self.late[side] * SHARE >> SHARE_SHIFT) as i32).clamp(UNIT * 3 / 4, UNIT * 4 / 3)
    }

    /// The lead that cuts, `margin` by the constants alone and above zero.
    #[inline(always)]
    pub fn wary(&self, margin: i32) -> i32 {
        debug_assert!(margin > 0);
        (margin * self.unit) >> UNIT.trailing_zeros()
    }

    /// A node has ended `off` centipawns from its evaluation (0: with a bound that
    /// says nothing against it).
    #[inline(always)]
    pub fn note_result(&mut self, off: i32) {
        take_in(&mut self.stray, off.min(300) as i64 * ONE, 12);
        self.fresh = self.fresh.wrapping_add(1);
        if self.fresh & 255 == 0 {
            self.weigh();
        }
    }

    /// `unit`, after so many more results.
    #[cold]
    #[inline(never)]
    fn weigh(&mut self) {
        let unit = (self.stray as f32 / STRAY as f32).sqrt();
        self.unit = ((unit * UNIT as f32) as i32).clamp(UNIT * 5 / 8, UNIT * 3 / 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What begins at the usual values and sees them moves nothing.
    #[test]
    fn usual_counts_move_nothing() {
        let mut c = Counts::new();
        for i in 0..400_000 {
            c.note_late(i & 1, i / 2 % 20 == 0);
            c.note_result(if i % 10 == 0 { 110 } else { 0 });
        }
        assert!((c.unit - UNIT).abs() < 30, "{}", c.unit);
        assert!([0, 1].iter().all(|&side| (c.room(side) - UNIT).abs() < 60), "{:?}", c.late);
    }

    /// No count can carry a factor out of its range.
    #[test]
    fn no_count_runs_away() {
        let mut c = Counts::new();
        for _ in 0..100_000 {
            c.note_late(0, true);
            c.note_late(1, false);
            c.note_result(30_000);
        }
        assert_eq!((c.room(0), c.room(1), c.unit), (1365, 768, 1536));
        for _ in 0..100_000 {
            c.note_result(0);
        }
        assert_eq!(c.unit, 640);
    }

    #[test]
    fn shares_are_divided_exactly() {
        for late in 0..=ONE {
            assert_eq!(late * SHARE >> SHARE_SHIFT, late * UNIT as i64 / LATE, "{late}");
        }
    }
}
