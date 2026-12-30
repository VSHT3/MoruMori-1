//! Why was a move or a node given up? For measurements only, with the feature `trace`;
//! without it every call here is nothing. The search says at each exit what it is about to do
//! and asks whether it may: so a driver that knows none of its rules can count them, take one
//! single decision back and play the same search again.
//!
//! In the search (every depth in 1/1024 ply, `mv` is `Move::NONE` where the node itself is meant):
//! - `let at = trace::enter(pos, ply, alpha, beta, left, testing, self.nodes);` once a node, after the draws; `left` 0 in
//!   quiescence, `testing` where a move is left out to test it.
//! - `if rule && at.gives_up(mv, Why::Futility, left, alpha) { continue; }` a move left out, held against `alpha`.
//! - `if rule && at.gives_up(Move::NONE, Why::Null, left, beta) { return score; }` the node, held against `beta` (or `alpha`).
//! - `picker.skip_quiets = at.gives_up(Move::NONE, Why::Rest, left, alpha);` all quiets still to come.
//! - `let d = at.shorter(mv, full, d);` a look at less than its full depth, or (`Move::NONE`) the node itself.
//! - `at.looked(Look::Late, mv, number, full, d, alpha, score, self.nodes);` after every look at a move.
//! - `at.note(Why::TestAlone, left, self.nodes);` after any other search inside the node.
//! - `at.ended(best_move, best_score, left);` before a node that tried its moves returns.
#![allow(dead_code)]

/// The reasons. Free ones are for rules that fit no other: say on the handover page what they are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Why {
    // A move is left out: for its place, against the evaluation, for its history, for the exchange,
    // for what it leaves hanging; a capture that wins too little; a capture that loses the exchange.
    Count, Futility, History, Exchange, Hanging, Small, BadCapture, Move1, Move2, Move3,
    // All quiets still to come.
    Rest,
    // The node is worth beta: word of the table, evaluation, null move, ProbCut, others than the hash move.
    HashHigh, Reverse, Null, ProbCut, Multi, High1, High2,
    // The node is worth alpha at most.
    HashLow, Razor, Low1,
    // Quiescence: the table, standing pat, and its moves left out.
    QsHash, QsPat, QsSmall, QsCount, QsExchange, Qs1,
    // Not given up, only noted: the test of the hash move (alone, one of several, not needed), a null
    // move or ProbCut that failed, others.
    TestAlone, TestLevel, TestMany, NullFailed, ProbFailed, Note1, Note2, Note3,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Look {
    /// The first move of the node.
    First,
    /// A later move, short or not.
    Late,
    /// The same move again, because it passed.
    Again,
    /// With the open window of the main line.
    Open,
}

#[cfg(not(feature = "trace"))]
pub use quiet::*;
#[cfg(feature = "trace")]
pub use loud::*;

#[cfg(not(feature = "trace"))]
mod quiet {
    use super::{Look, Why};
    use crate::position::Position;
    use crate::types::Move;

    #[derive(Clone, Copy)]
    pub struct At;

    #[inline(always)]
    pub fn enter(_: &Position, _: usize, _: i32, _: i32, _: i32, _: bool, _: u64) -> At {
        At
    }
    impl At {
        #[inline(always)]
        pub fn gives_up(&self, _: Move, _: Why, _: i32, _: i32) -> bool {
            true
        }
        #[inline(always)]
        pub fn shorter(&self, _: Move, _: i32, given: i32) -> i32 {
            given
        }
        #[allow(clippy::too_many_arguments)]
        #[inline(always)]
        pub fn looked(&self, _: Look, _: Move, _: usize, _: i32, _: i32, _: i32, _: i32, _: u64) {}
        #[inline(always)]
        pub fn note(&self, _: Why, _: i32, _: u64) {}
        #[inline(always)]
        pub fn ended(&self, _: Move, _: i32, _: i32) {}
    }
}

#[cfg(feature = "trace")]
#[path = "trace_driver.rs"]
mod loud;
