//! Observation only, at the root and its immediate replies. The last
//! completed pass is enough: an earlier narrow pass may have been wrong.

use super::*;

#[derive(Clone, Copy)]
struct Try {
    mv: Move,
    score: i32,
    nodes: u64,
    alpha: i32,
    depth: i32,
    history: i32,
    reply: Move,
    reply_nodes: u64,
    reply_other: i32,
    reply_total: u64,
}

#[derive(Default)]
pub(super) struct Contest {
    pub active: bool,
    start: u64,
    leader_nodes: u64,
    rounds: usize,
    moves: Vec<Try>,
    replies: Vec<(Move, i32, u64)>,
}

impl Contest {
    pub fn new() -> Self {
        Self { active: std::env::var_os("MORUMORI_CONTEST").is_some(), ..Self::default() }
    }

    pub fn begin(&mut self, n: u64, previous: Move, work: &[u64]) {
        self.start = n;
        self.leader_nodes = work[previous.from_to()];
        self.rounds = 0;
        self.moves.clear();
    }

    pub fn pass(&mut self, ply: usize) {
        if ply == 0 {
            self.moves.clear();
            self.rounds += 1;
        }
        self.replies.clear();
    }

    pub fn answer(&mut self, mv: Move, score: i32, nodes: u64) {
        self.replies.push((mv, score, nodes));
    }

    pub fn candidate(&mut self, mv: Move, score: i32, nodes: u64, alpha: i32, history: i32, saved: Option<TTEntry>) {
        let reply = saved.map_or(Move::NONE, |e| e.mv);
        let mut reply_nodes = 0;
        let mut reply_other = -INF;
        let mut reply_total = 0;
        for &(m, v, n) in &self.replies {
            reply_total += n;
            if m == reply {
                reply_nodes += n;
            } else {
                reply_other = reply_other.max(v);
            }
        }
        self.moves.push(Try { mv, score, nodes, alpha, depth: saved.map_or(-1, |e| e.depth), history,
                               reply, reply_nodes, reply_other, reply_total });
    }

    pub fn report(&self, n: u64, depth: i32, score: i32, best: Move, work: &[u64], pv: &[Move]) {
        use std::fmt::Write;
        let mut line = format!("info string race {depth} {n} {score} {} {} {} {} {}",best.to_uci(),work[best.from_to()],
                               n-self.start,self.rounds,self.leader_nodes);
        for m in pv.iter().take(6) { write!(line," {}",m.to_uci()).unwrap(); }
        for m in &self.moves {
            write!(line, " |{} {} {} {} {} {} {} {} {} {} {}",m.mv.to_uci(),m.score,m.nodes,m.alpha,m.depth,m.history,
                   m.reply.to_uci(),m.reply_nodes,m.reply_other,m.reply_total,work[m.mv.from_to()]).unwrap();
        }
        println!("{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_discards_the_earlier_pass_and_an_earlier_reply() {
        let mut c = Contest::default();
        let a = Move::new(1,18,QUIET);
        let b = Move::new(6,21,QUIET);
        c.pass(0);
        c.answer(a, 100, 8);
        c.candidate(a, -100, 10, -20, 0, None);
        c.pass(0);
        c.answer(a, 70, 5);
        c.pass(1);
        c.answer(a, 3, 15);
        c.answer(b, 5, 23);
        let entry = TTEntry { mv:b, score:5, eval:0, depth:10, bound:BOUND_LOWER, pv:false, lent:false };
        c.candidate(b,-5,40,-20,0,Some(entry));
        let m = &c.moves[0];
        assert_eq!((c.moves.len(),c.rounds,m.reply_nodes,m.reply_total,m.reply_other),(1,2,23,38,3));
    }
}
