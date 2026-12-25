//! `f_v4_*`: what the game has shown so far, by the searches for our own moves.
//!
//! Each thread keeps the scores its last searches came to and the reply it expected.
//! They hold only for a game that goes on: a search of any other position than the
//! one two plies on, after a new game or on a board that was set up, begins with
//! none, and then the rules that ask for them do nothing.

use crate::params::*;
use crate::types::*;

/// Searches remembered.
const KEPT: usize = 4;
/// Half-moves without a pawn move or capture from which on the game counts as
/// standing still (`f_v4_stood`).
pub const CALM: u8 = 20;
/// The effort a late move is spared for a whole ply.
const PLY: i32 = 1024;

pub struct Story {
    /// The scores of the searches before this one, last first; `NO_SCORE` before
    /// the first.
    scores: [i32; KEPT],
    /// The reply the last search expected.
    reply: Move,
    /// It was played (`f_v4_foreseen`).
    foreseen: bool,
    /// The game stands still, and so does its score (`f_v4_stood`).
    pub stands: bool,
    /// The side at the root (1) or the other (-1) stands better by now than it did in
    /// the last search (`f_v4_riser`).
    riser: i32,
    /// The side that stands better at the root by eighty centipawns or more, in the
    /// same way (`f_v4_better`).
    better: i32,
    /// One of the rules that `spares` holds has something to say.
    pub speaks: bool,
}

impl Story {
    pub fn new() -> Story {
        Story {
            scores: [NO_SCORE; KEPT],
            reply: Move::NONE,
            foreseen: false,
            stands: false,
            riser: 0,
            better: 0,
            speaks: false,
        }
    }

    /// A search begins, two plies after the last one (`goes_on`) or not, `halfmove`
    /// half-moves after the last pawn move or capture and after the move `last`.
    pub fn begin(&mut self, goes_on: bool, last: Move) {
        if !goes_on {
            *self = Story::new();
        }
        self.foreseen = f_v4_foreseen() != 0 && !self.reply.is_none() && self.reply == last;
        self.stands = false;
        (self.riser, self.better) = (0, 0);
        self.speaks = self.foreseen;
    }

    /// An iteration of `depth` begins, `score` is that of the one before.
    pub fn compare(&mut self, depth: i32, score: i32) {
        let rise = if self.scores[0] == NO_SCORE { 0 } else { score - self.scores[0] };
        self.riser = if f_v4_riser() != 0 && depth >= 8 && rise.abs() >= 15 { rise.signum() } else { 0 };
        self.better = if f_v4_better() != 0 && depth >= 8 && score.abs() >= 80 { score.signum() } else { 0 };
        self.speaks = self.foreseen || self.riser != 0 || self.better != 0;
    }

    /// The search has ended with this score, expecting this reply.
    pub fn note(&mut self, score: i32, reply: Move) {
        self.scores.rotate_right(1);
        self.scores[0] = score;
        self.reply = reply;
    }

    /// The effort that late moves at `ply` are spared for all that, or given (below 0).
    pub fn spares(&self, ply: usize) -> i32 {
        let ours = if ply & 1 == 0 { 1 } else { -1 };
        PLY / 2 * (self.foreseen && ply <= 6) as i32 - PLY / 4 * ((self.riser == ours) as i32 + (self.better == ours) as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is remembered belongs to one game, and four searches make a story.
    #[test]
    fn a_story_belongs_to_one_game() {
        let mut s = Story::new();
        for score in [30, 12, 25] {
            s.note(score, Move::NONE);
            s.begin(true, Move::NONE);
            assert!(!s.steady(20));
        }
        s.note(18, Move::NONE);
        assert!(s.steady(18) && !s.steady(17));
        s.note(-12, Move::NONE);
        assert!(!s.steady(20));
        s.begin(false, Move::NONE);
        assert!(!s.steady(1000) && !s.foreseen && s.spares(1) == 0);
    }
}
