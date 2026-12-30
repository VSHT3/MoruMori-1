//! Search a round of moves against one threshold. The replies that actually
//! refuted earlier moves, not predictions from the table, tell us where to
//! spend depth. Their scores never transfer between positions.

use super::*;

/// The first question to ask about a move. A scout gets a fractional
/// allowance in units of PLY; the front of the list gets whole plies.
pub(super) enum Plan {
    Principal,
    Front(i32),
    /// `edge`: key of the position whose claim on this move the answer
    /// renews (search/proof.rs), 0 for none.
    Scout { look: i32, stands: i32, edge: u64 },
}

/// Cancel unlike witnesses in pairs. A difference of one wasn't enough:
/// on our 96 calibration boards at 1.6M nodes, breaking that reply bought
/// 1.36 times the raises per node at depth 10+, against 2.36 for two or
/// more. Quiescence, a pass and a table hit cast no vote.
#[derive(Default)]
struct Replies {
    mv: Move,
    support: usize,
}

impl Replies {
    #[inline(always)]
    fn observe(&mut self, mv: Move) {
        if !mv.is_none() {
            if self.support == 0 {
                self.mv = mv;
            }
            if self.mv == mv {
                self.support += 1;
            } else {
                self.support -= 1;
            }
        }
    }

    #[inline(always)]
    fn price(&self, next: &Position) -> i32 {
        if self.support < 2 {
            return 0;
        }
        // Unlike a geometric threat test, this catches pins, discovered
        // attacks and changes of occupant on the destination square.
        if next.is_pseudo_legal(self.mv) && next.is_legal(self.mv) && next.see_ge(self.mv, 0) {
            relay_repeat()
        } else {
            -relay_break()
        }
    }
}

pub(super) struct Round {
    ply: usize,
    cut: bool,
    pv: bool,
    beta: i32,
    track: bool,
    replies: Replies,
}

impl Round {
    #[inline(always)]
    pub(super) fn new(ply: usize, depth: i32, cut: bool, pv: bool, beta: i32, testing: bool) -> Self {
        // The two groups counted were 5-9 and 10+ plies. No extrapolation
        // to the leaves, the root or a search with moves excluded.
        let track = f_relay() != 0 && depth >= 5 && ply != 0 && !testing;
        Self { ply, cut, pv, beta, track, replies: Replies::default() }
    }

    #[inline(always)]
    pub(super) fn price(&self, next: &Position) -> i32 {
        if self.track { self.replies.price(next) } else { 0 }
    }

    /// Run the narrow searches before asking for a principal variation.
    /// Both sides of the experiment share the same confirmation policy.
    #[inline(always)]
    pub(super) fn search(&mut self, w: &mut Worker, next: &Position, plan: Plan, mut full: i32, alpha: i32, best: i32) -> i32 {
        let s = self.ply + SS;
        let child = self.ply + 1;
        let mut score = match plan {
            Plan::Principal => -w.search(next, -self.beta, -alpha, full, child, false),
            Plan::Front(d) => {
                let score = -w.search(next, -alpha - 1, -alpha, d, child, !self.cut);
                // A quiet reply could undo a small gain seen only by quiescence.
                if d <= 0 && !w.stack[s].mv.is_noisy() && score > alpha && score <= alpha + again_leaf() && !w.stopped {
                    -w.search(next, -alpha - 1, -alpha, 1, child, !self.cut)
                } else {
                    score
                }
            }
            Plan::Scout { look, stands, edge } => {
                let d = plies(look).max(1);
                w.stack[s].spared = full * PLY - look;
                let mut score = -w.search(next, -alpha - 1, -alpha, d, child, true);
                w.stack[s].spared = 0;
                if edge != 0 && !w.stopped {
                    let evidence = if score > alpha { proof::Evidence::None } else { w.stack[s + 1].evidence };
                    let mv = w.stack[s].mv;
                    w.claims.record(edge, mv, alpha, d, evidence);
                }
                if score > alpha && !w.stopped {
                    // Our existing second-look margins. Change the first
                    // question, not the standard needed to confirm it.
                    if self.ply != 0 {
                        full += (score > best + again_deeper() + 2 * full) as i32;
                        let expected = !self.pv && stands >= alpha + again_expected();
                        full -= (score < best + again_shallower() || expected) as i32;
                    }
                    if d < full {
                        score = -w.search(next, -alpha - 1, -alpha, full, child, !self.cut);
                    }
                }
                score
            }
        };
        if self.pv && !matches!(plan, Plan::Principal) && score > alpha && !w.stopped {
            score = -w.search(next, -self.beta, -alpha, full, child, false);
        }
        if self.track {
            if score > alpha {
                // Answers to the old question no longer count.
                self.replies = Replies::default();
            } else {
                self.replies.observe(w.stack[s + 1].witness);
            }
        }
        score
    }
}

/// Wrong bishop and one rook pawn against a bare king. Only claim the
/// draw if the king occupies the corner or can enter it now. The other
/// king cannot guard the corner from outside this four-square box.
#[inline]
pub(super) fn corner_draw(pos: &Position) -> bool {
    if pos.occ().count_ones() != 4 || pos.pieces[BISHOP] == 0 || pos.pieces[PAWN] & (FILE_A | FILE_H) == 0 {
        return false;
    }
    let pawn = pos.pieces[PAWN];
    let us = if pawn & pos.colors[WHITE] != 0 { WHITE } else { BLACK };
    if pos.pieces[BISHOP] & pos.colors[us] == 0 {
        return false;
    }
    let corner = (if us == WHITE { 56 } else { 0 }) + if pawn & FILE_A != 0 { 0 } else { 7 };
    let dark = 0xaa55_aa55_aa55_aa55u64;
    let king = pos.king_sq(us ^ 1);
    (dark & pos.pieces[BISHOP] == 0) != (dark & bit(corner) == 0)
        && (king == corner || pos.stm != us && king_attacks(corner) & bit(king) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bishop_must_miss_the_corner_and_the_king_must_reach_it() {
        crate::tests::init();
        let drawn = |fen| corner_draw(&Position::from_fen(fen).unwrap());
        assert!(drawn("8/8/8/5k2/5b2/8/6Kp/8 w - - 0 1"));
        assert!(drawn("k7/8/P7/2K5/8/8/8/2B5 w - - 0 1"));
        assert!(!drawn("k7/8/P7/2K5/8/8/8/3B4 w - - 0 1"));
        assert!(!drawn("8/8/P3k3/2K5/8/8/8/2B5 b - - 0 1"));
        assert!(!drawn("k7/8/1P6/2K5/8/8/8/2B5 w - - 0 1"));
    }

    #[test]
    fn repeated_capture_is_rechecked_on_the_new_board() {
        crate::tests::init();
        let free = Position::from_fen("r6k/8/8/8/8/8/P7/7K b - - 0 1").unwrap();
        let guarded = Position::from_fen("r6k/8/8/8/8/8/P7/1K6 b - - 0 1").unwrap();
        let pinned = Position::from_fen("kr5R/8/8/8/8/8/1P6/7K b - - 0 1").unwrap();
        let reply = free.parse_move("a8a2").unwrap();
        let mut replies = Replies::default();
        replies.observe(reply);
        replies.observe(Move::NONE);
        assert_eq!(replies.price(&free), 0);
        replies.observe(reply);
        assert!(replies.price(&free) > 0);
        assert!(replies.price(&guarded) < 0);
        replies.observe(free.parse_move("a8a7").unwrap());
        assert_eq!(replies.price(&guarded), 0);
        let b_file = Position::from_fen("kr6/8/8/8/8/8/1P6/7K b - - 0 1").unwrap();
        let capture = b_file.parse_move("b8b2").unwrap();
        for _ in 0..3 { replies.observe(capture); }
        assert!(replies.price(&b_file) > 0);
        assert!(replies.price(&pinned) < 0);
    }
}
