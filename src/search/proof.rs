//! Alongside the score, return what the line that decided it rested on.
//! Keep that information for a later, deeper visit to the same edge. Unlike
//! a transposition-table entry it never supplies a score, move or cutoff.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Evidence {
    /// A shortcut, table hit or leaf, not a fresh search of moves.
    #[default]
    None,
    /// A fresh line without an earlier answer to the same question.
    Fresh,
    /// A prior, shallower search here gave the same answer.
    Local,
    /// Only a position lower down the deciding line has that agreement.
    Inherited,
    /// A prior answer at some point on the line was overturned.
    Conflict,
}

/// Reduce the prior entry to the one fact we need across recursion.
/// The entry itself may be displaced before the line returns.
#[derive(Clone, Copy, Default)]
pub(super) enum Prior {
    #[default]
    Unknown,
    Low,
    High,
}

impl Prior {
    #[inline(always)]
    pub(super) fn read(e: TTEntry, alpha: i32, beta: i32) -> Self {
        let side = if e.score >= beta { Self::High } else { Self::Low };
        if (beta == alpha + 1) & (e.depth > 0) & e.settles(alpha, beta) { side } else { Self::Unknown }
    }

    #[inline(always)]
    pub(super) fn resolve(self, line: Evidence, high: bool) -> Evidence {
        use Evidence::*;
        // Rows: no earlier answer, agreement, contradiction. A conflict
        // anywhere on the line survives even local agreement.
        const NEXT: [[Evidence; 5]; 3] = [
            [Fresh, Fresh, Inherited, Inherited, Conflict],
            [Local, Local, Local, Local, Conflict],
            [Conflict; 5],
        ];
        let row = if matches!(self, Self::Unknown) { 0 } else { 1 + (high != matches!(self, Self::High)) as usize };
        NEXT[row][line as usize]
    }
}

/// The position *before* a move and the move itself both have to match.
/// Two moves leading to one board may have faced different alternatives.
#[derive(Default, Clone, Copy)]
struct Claim {
    key: u64,
    mv: Move,
    bar: i16,
    depth: u8,
    evidence: Evidence,
    generation: u16,
}

/// Per worker, one search only. 512 KiB at 16 bytes a slot. The count at
/// 1.6M nodes found about 1,700 fresh deep revisits per board; leave room
/// for the first visits that have no successor and for longer games.
#[derive(Default)]
pub(super) struct Book {
    slots: Vec<Claim>,
    generation: u16,
}

impl Book {
    const SIZE: usize = 1 << 15;

    pub(super) fn begin(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.slots.fill(Claim::default());
        }
    }

    #[inline(always)]
    fn slot(key: u64, mv: Move) -> usize {
        // Same odd stride as the count. Only the slot, never a score.
        (key as usize ^ (mv.0 as usize).wrapping_mul(24727)) & (Self::SIZE - 1)
    }

    /// Transfer work only when this was going to be a deeper look anyway.
    /// A cheaper look must still go past the previous horizon. Even a
    /// conflict can only restore depth, never extend the principal search.
    #[inline(always)]
    pub(super) fn schedule(&self, key: u64, mv: Move, alpha: i32, look: i32, full: i32) -> i32 {
        let Some(c) = self.slots.get(Self::slot(key, mv)) else { return look };
        if (c.key != key) | (c.mv != mv) | (c.generation != self.generation) | (alpha < c.bar as i32) {
            return look;
        }
        let old = c.depth as i32;
        match c.evidence {
            Evidence::Conflict | Evidence::Inherited if plies(look) > old => {
                look + proof_open().min((full * PLY - look).max(0))
            }
            Evidence::Local | Evidence::Fresh if plies(look) > old + 1 => look - proof_save(),
            _ => look,
        }
    }

    #[inline(always)]
    pub(super) fn record(&mut self, key: u64, mv: Move, alpha: i32, depth: i32, evidence: Evidence) {
        if self.slots.is_empty() {
            self.allocate();
        }
        let slot = &mut self.slots[Self::slot(key, mv)];
        if evidence != Evidence::None {
            *slot = Claim { key, mv, bar: alpha as i16, depth: depth as u8, evidence, generation: self.generation };
        } else if slot.key == key && slot.mv == mv {
            // A successful scout or a shortcut cancels the old claim. It
            // does not supply independent evidence against this move.
            slot.evidence = Evidence::None;
        }
    }

    #[cold]
    fn allocate(&mut self) {
        self.slots.resize(Self::SIZE, Claim::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_prior_answer_to_this_question_counts() {
        use Evidence::*;
        let mut old = TTEntry { mv: Move::NONE, depth: 3, score: 18, eval: 5, bound: BOUND_LOWER, pv: false, lent: false };
        let high = Prior::read(old, 17, 18);
        let local = high.resolve(Fresh, true);
        assert!(local == Local);
        let below = Prior::Unknown.resolve(local, false);
        assert!(below == Inherited);
        assert!(high.resolve(below, false) == Conflict);
        assert!(high.resolve(Conflict, true) == Conflict);
        old.bound = BOUND_UPPER;
        assert!(Prior::read(old, 17, 18).resolve(Fresh, true) == Fresh);
        assert!(Prior::read(old, 18, 19).resolve(Fresh, false) == Local);
        old.depth = 0;
        assert!(Prior::read(old, 18, 19).resolve(Fresh, true) == Fresh);
    }

    #[test]
    fn an_appeal_is_for_one_move_at_a_harder_test_in_this_search() {
        let mut b = Book::default();
        b.begin();
        let m = Move::new(1, 18, QUIET);
        let key = 123;
        let look = 6 * PLY;
        b.record(key, m, 25, 4, Evidence::Inherited);
        assert!(b.schedule(key, m, 25, look, 8) > look);
        assert_eq!(b.schedule(key, m, 24, look, 8), look);
        assert_eq!(b.schedule(key, m, 26, 4 * PLY, 8), 4 * PLY);
        assert_eq!(b.schedule(key, m, 26, look, 6), look);
        let other = key + Book::SIZE as u64;
        assert_eq!(b.schedule(other, m, 25, look, 8), look);
        b.record(key, m, 25, 4, Evidence::Local);
        assert_eq!(b.schedule(key, m, 25, 5 * PLY, 8), 5 * PLY);
        assert!(b.schedule(key, m, 25, look, 8) < look);
        b.begin();
        assert_eq!(b.schedule(key, m, 25, look, 8), look);
        b.record(key, m, 25, 4, Evidence::Inherited);
        b.record(key, m, 25, 6, Evidence::None);
        assert_eq!(b.schedule(key, m, 25, look, 8), look);
        b.record(key, m, 25, 4, Evidence::Conflict);
        b.generation = u16::MAX;
        b.begin();
        assert_eq!(b.schedule(key, m, 25, look, 8), look);
    }
}
