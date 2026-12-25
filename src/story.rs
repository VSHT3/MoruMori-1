//! `f_v4_*`: what the game has shown so far, by the searches for our own moves.
//!
//! Each thread keeps the scores its last searches came to and the reply it expected.
//! They hold only for a game that goes on: a search of any other position than the
//! one two plies on, after a new game or on a board that was set up, begins with
//! none, and then the rules that ask for them do nothing.

use crate::params::*;
use crate::position::Position;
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
    /// Whether it was played, if one was expected.
    foreseen: Option<bool>,
    /// The game stands still, and so does its score (`f_v4_stood`).
    pub stands: bool,
    /// The last searches all came out level (`f_v4_level`).
    level: bool,
    /// The side at the root (1) or the other (-1) stands better by now than it did in
    /// the last search (`f_v4_riser`).
    riser: i32,
    /// Where our men stand that made our last two moves (`f_v4_same_man`).
    pub moved: u64,
    /// One of the rules that `spares` holds has something to say.
    pub speaks: bool,
}

impl Story {
    pub fn new() -> Story {
        Story {
            scores: [NO_SCORE; KEPT],
            reply: Move::NONE,
            foreseen: None,
            stands: false,
            level: false,
            riser: 0,
            moved: 0,
            speaks: false,
        }
    }

    /// A search of `pos` begins, two plies after the last one (`goes_on`) or not.
    /// `past` holds the last moves of the game, each with the position before it.
    pub fn begin(&mut self, goes_on: bool, pos: &Position, past: &[(Position, Move)]) {
        if !goes_on {
            *self = Story::new();
        }
        let last = past.last().map_or(Move::NONE, |p| p.1);
        self.foreseen = (!self.reply.is_none()).then_some(self.reply == last);
        self.stands = f_v4_stood() != 0 && pos.halfmove >= CALM && self.steady(20);
        self.level = f_v4_level() != 0 && self.scores.iter().all(|s| s.abs() <= 8);
        self.riser = 0;
        self.moved = if f_v4_same_man() != 0 { moved_last(pos, past) } else { 0 };
        self.speaks = self.level || f_v4_foreseen() != 0 && self.foreseen.is_some();
    }

    /// An iteration of `depth` begins, `score` is that of the one before.
    pub fn compare(&mut self, depth: i32, score: i32) {
        if f_v4_riser() != 0 && self.scores[0] != NO_SCORE {
            let rise = score - self.scores[0];
            self.riser = if depth >= 8 && rise.abs() >= 15 { rise.signum() } else { 0 };
            self.speaks = self.level || self.riser != 0 || f_v4_foreseen() != 0 && self.foreseen.is_some();
        }
    }

    /// The search has ended with this score, expecting this reply.
    pub fn note(&mut self, score: i32, reply: Move) {
        self.scores.rotate_right(1);
        self.scores[0] = score;
        self.reply = reply;
    }

    /// The last four searches came to scores within `range` centipawns.
    fn steady(&self, range: i32) -> bool {
        let (low, high) = self.scores.iter().fold((i32::MAX, i32::MIN), |(l, h), &s| (l.min(s), h.max(s)));
        !self.scores.contains(&NO_SCORE) && high - low <= range
    }

    /// The effort that late moves at `ply` are spared for all that, or given (below 0).
    pub fn spares(&self, ply: usize) -> i32 {
        let ours = if ply & 1 == 0 { 1 } else { -1 };
        let mut spared = PLY / 2 * self.level as i32 - PLY / 4 * (self.riser == ours) as i32;
        if let (true, Some(foreseen)) = (f_v4_foreseen() != 0 && ply <= 3, self.foreseen) {
            spared += if foreseen { PLY / 2 } else { -PLY / 2 };
        }
        spared
    }
}

/// The squares of the men with which the side to move made its last two moves, as far
/// as they still stand there.
fn moved_last(pos: &Position, past: &[(Position, Move)]) -> u64 {
    let ours = past.iter().rev().skip(1).step_by(2).take(2);
    ours.fold(0, |all, (_, mv)| all | 1 << mv.to()) & pos.colors[pos.stm]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is remembered belongs to one game, and four searches make a story.
    #[test]
    fn a_story_belongs_to_one_game() {
        let pos = Position::startpos();
        let mut s = Story::new();
        for score in [30, 12, 25] {
            s.note(score, Move::NONE);
            s.begin(true, &pos, &[]);
            assert!(!s.steady(20));
        }
        s.note(18, Move::NONE);
        assert!(s.steady(18) && !s.steady(17));
        s.note(-12, Move::NONE);
        assert!(!s.steady(20));
        s.begin(false, &pos, &[]);
        assert!(!s.steady(1000) && s.foreseen.is_none() && s.spares(1) == 0);
    }

    /// Our men that moved in the last two moves of the game, unless they were taken.
    #[test]
    fn the_men_moved_last_are_ours() {
        let mut pos = Position::startpos();
        let mut past = Vec::new();
        for (m, squares) in [
            ("e2e4", vec![]),
            ("d7d5", vec!["e4"]),
            ("g1f3", vec!["d5"]),
            ("d5e4", vec!["f3"]),
            ("b1c3", vec!["e4"]),
            ("g8f6", vec!["f3", "c3"]),
        ] {
            let mv = pos.parse_move(m).unwrap();
            past.push((pos, mv));
            pos.make(mv);
            let at = |s: &str| 1u64 << ((s.as_bytes()[1] - b'1') * 8 + (s.as_bytes()[0] - b'a'));
            assert_eq!(moved_last(&pos, &past), squares.iter().map(|s| at(s)).sum::<u64>(), "after {m}");
        }
    }
}
