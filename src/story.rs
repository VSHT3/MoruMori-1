//! `f_v4_*`: what the game has shown so far, by the searches for our own moves.
//!
//! Each thread keeps the scores its last searches came to. They hold only for a game
//! that goes on: a search of any other position than the one two plies on, after a new
//! game or on a board that was set up, begins with none, and then the rules that ask
//! for them do nothing.

use crate::params::*;
use crate::types::*;

/// Searches remembered.
const KEPT: usize = 4;
/// Half-moves without a pawn move or capture from which on the game counts as
/// standing still (`f_v4_stood`).
pub const CALM: u8 = 20;

pub struct Story {
    /// The scores of the searches before this one, last first; `NO_SCORE` before
    /// the first.
    scores: [i32; KEPT],
    /// The game stands still, and so does its score (`f_v4_stood`).
    pub stands: bool,
}

impl Story {
    pub fn new() -> Story {
        Story { scores: [NO_SCORE; KEPT], stands: false }
    }

    /// A search begins, two plies after the last one (`goes_on`) or not, `halfmove`
    /// half-moves after the last pawn move or capture.
    pub fn begin(&mut self, goes_on: bool, halfmove: u8) {
        if !goes_on {
            *self = Story::new();
        }
        self.stands = f_v4_stood() != 0 && halfmove >= CALM && self.steady(20);
    }

    /// A search worth remembering has ended with this score.
    pub fn note(&mut self, score: i32) {
        self.scores.rotate_right(1);
        self.scores[0] = score;
    }

    /// The last four searches came to scores within `range` centipawns.
    fn steady(&self, range: i32) -> bool {
        let (low, high) = self.scores.iter().fold((i32::MAX, i32::MIN), |(l, h), &s| (l.min(s), h.max(s)));
        !self.scores.contains(&NO_SCORE) && high - low <= range
    }

    /// The last four searches all came out level (`f_v4_clock_level`).
    pub fn level(&self) -> bool {
        self.scores.iter().all(|s| s.abs() <= 8)
    }

    /// Of the usual time, what this search is worth with `score` so far: more where that
    /// is less than the last search promised (`f_v4_clock_fall`).
    pub fn stake(&self, score: i32) -> f64 {
        match score - self.scores[0] {
            _ if self.scores[0] == NO_SCORE => 1.0,
            ..=-4 => 1.25,
            4.. => 0.8,
            _ => 1.0,
        }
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
            s.note(score);
            s.begin(true, 0);
            assert!(!s.steady(20));
        }
        s.note(18);
        assert!(s.steady(18) && !s.steady(17));
        s.note(-12);
        assert!(!s.steady(20));
        s.begin(false, 0);
        assert!(!s.steady(1000));
    }
}
