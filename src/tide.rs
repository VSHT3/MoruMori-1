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

use crate::types::WHITE;

/// One, of a share or a centipawn, in the running means.
const ONE: i64 = 1 << 24;
/// One of the factors and of the tide.
pub const UNIT: i32 = 1024;

// Where the means begin, which is also what they are measured from.
const FAILED: i64 = ONE * 92 / 1000;
const LATE: i64 = ONE * 50 / 1000;
const LIFTED: i64 = ONE * 43 / 1000;
const STRAY: i64 = ONE * 11;
const STIR: i64 = ONE * 100;

pub struct Counts {
    /// By side: of the nodes that stood half to a whole margin above beta, too
    /// little to be cut for it, the share that did not reach beta.
    failed: [i64; 2],
    /// By side: of the quiets in the second half of the count that ends them, the
    /// share that beat alpha.
    late: [i64; 2],
    /// By side: of the captures of quiescence that could just lift it above alpha,
    /// the share that did.
    lifted: [i64; 2],
    /// How far results lie from the evaluation of their node, in centipawns.
    stray: i64,
    /// How far a quiet move moves the evaluation, in centipawns.
    stir: i64,
    /// Results since `unit` was worked out.
    fresh: u32,
    /// The tide, for White: how much more often the leads of Black failed than
    /// those of White, as a logarithm.
    tide: i32,
    /// The square root of `stray` against its usual size.
    pub unit: i32,
    /// By side: centipawns added to what a capture may hope for in quiescence.
    pub dear: [i32; 2],
    /// Factor of the lesson that a swing of the evaluation teaches.
    pub calm: i32,
}

/// The mean over about 2^`shift` cases takes in one more.
#[inline(always)]
fn take_in(mean: &mut i64, value: i64, shift: u32) {
    *mean += (value - *mean) >> shift;
}

/// `a / b` as `i64` divides, but several times as fast on processors with a slow
/// divider: both are far below 2^53 and the quotient below 2^20, so the nearest
/// `f64` never rounds up to the next whole number.
#[inline(always)]
fn whole(a: i64, b: i64) -> i32 {
    (a as f64 / b as f64) as i32
}

/// `late * UNIT / LATE` as whole numbers divide, for every `late` from 0 to `ONE`
/// (a test tries them all).
const SHARE_SHIFT: u32 = 44;
const SHARE: i64 = ((UNIT as i64) << SHARE_SHIFT) / LATE + 1;

/// The logarithm of a / b, near enough and never beyond two.
#[inline(always)]
fn apart(a: i64, b: i64) -> i32 {
    whole(2 * UNIT as i64 * (a - b), (a + b).max(1))
}

impl Counts {
    pub fn new() -> Counts {
        Counts {
            failed: [FAILED; 2],
            late: [LATE; 2],
            lifted: [LIFTED; 2],
            stray: STRAY,
            stir: STIR,
            fresh: 0,
            tide: 0,
            unit: UNIT,
            dear: [0; 2],
            calm: UNIT,
        }
    }

    /// Above zero: the side does better in the search than its margins believe.
    #[inline(always)]
    pub fn tide(&self, side: usize) -> i32 {
        if side == WHITE { self.tide } else { -self.tide }
    }

    /// The tide in centipawns, `worth` for one unit of it.
    #[inline(always)]
    pub fn push(&self, side: usize, worth: i32) -> i32 {
        worth * self.tide(side) / UNIT
    }

    /// A node of `side` that stood half to a whole margin above beta has ended.
    #[inline(always)]
    pub fn note_lead(&mut self, side: usize, failed: bool) {
        take_in(&mut self.failed[side], failed as i64 * ONE, 10);
        self.tide = apart(self.failed[WHITE ^ 1], self.failed[WHITE]).clamp(-UNIT * 5 / 4, UNIT * 5 / 4);
    }

    /// A quiet in the second half of the count has been searched.
    #[inline(always)]
    pub fn note_late(&mut self, side: usize, beat: bool) {
        take_in(&mut self.late[side], beat as i64 * ONE, 11);
    }

    /// Factor of the count that ends the quiets of `side`.
    #[inline(always)]
    pub fn room(&self, side: usize) -> i32 {
        ((self.late[side] * SHARE >> SHARE_SHIFT) as i32).clamp(UNIT * 3 / 4, UNIT * 4 / 3)
    }

    /// The lead that cuts, `margin` by the constants alone and above zero.
    #[inline(always)]
    pub fn wary(&self, margin: i32) -> i32 {
        debug_assert!(margin > 0);
        (margin * self.unit) >> UNIT.trailing_zeros()
    }

    /// Quiescence has searched a capture that could just lift it above alpha.
    #[inline(always)]
    pub fn note_capture(&mut self, side: usize, lifted: bool) {
        take_in(&mut self.lifted[side], lifted as i64 * ONE, 9);
        self.dear[side] = (40 * apart(self.lifted[side], LIFTED) / UNIT).clamp(-40, 40);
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

    /// A quiet move has moved the evaluation by `swing`.
    #[inline(always)]
    pub fn note_swing(&mut self, swing: i32) {
        take_in(&mut self.stir, swing.abs().min(400) as i64 * ONE, 12);
        self.calm = whole(STIR * UNIT as i64, self.stir.max(ONE)).clamp(UNIT * 5 / 8, UNIT * 8 / 5);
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
            c.note_lead(i & 1, i / 2 % 250 < 23);
            c.note_late(i & 1, i / 2 % 20 == 0);
            c.note_capture(i & 1, i / 2 % 23 == 0);
            c.note_result(if i % 10 == 0 { 110 } else { 0 });
            c.note_swing(if i % 2 == 0 { 100 } else { -100 });
        }
        assert!(c.tide.abs() < 120, "{}", c.tide);
        assert!((c.unit - UNIT).abs() < 30, "{}", c.unit);
        assert!((c.calm - UNIT).abs() < 30, "{}", c.calm);
        assert!(c.dear.iter().all(|d| d.abs() < 8), "{:?}", c.dear);
        assert!([0, 1].iter().all(|&side| (c.room(side) - UNIT).abs() < 60), "{:?}", c.late);
    }

    /// The tide is against the side whose leads fail, and no count can carry a
    /// factor or a shift out of its range.
    #[test]
    fn no_count_runs_away() {
        let mut c = Counts::new();
        for _ in 0..100_000 {
            c.note_lead(WHITE, true);
            c.note_lead(WHITE ^ 1, false);
            c.note_late(WHITE, true);
            c.note_late(WHITE ^ 1, false);
            c.note_capture(WHITE, true);
            c.note_capture(WHITE ^ 1, false);
            c.note_result(30_000);
            c.note_swing(-30_000);
        }
        assert_eq!((c.tide(WHITE), c.tide(WHITE ^ 1)), (-1280, 1280));
        assert_eq!(c.room(WHITE), 1365);
        assert_eq!(c.room(WHITE ^ 1), 768);
        assert_eq!((c.dear[WHITE], c.dear[WHITE ^ 1]), (40, -40));
        assert_eq!((c.unit, c.calm), (1536, 640));
        for _ in 0..100_000 {
            c.note_result(0);
            c.note_swing(0);
        }
        assert_eq!((c.unit, c.calm), (640, 1638));
    }

    #[test]
    fn shares_are_divided_exactly() {
        for late in 0..=ONE {
            assert_eq!(late * SHARE >> SHARE_SHIFT, late * UNIT as i64 / LATE, "{late}");
        }
    }
}
