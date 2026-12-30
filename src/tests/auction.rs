//! Decision-only minimax. A research instrument, not an engine rule.
//!
//! A passing bid is a floor. A failed one is a ceiling. Once one floor
//! reaches all competing ceilings, the winner is known, but its score need
//! not be. No number returned by the selective engine is trusted here.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Range {
    low: i32,
    high: i32,
}

impl Range {
    const OPEN: Self = Self { low: -INF, high: INF };

    fn learn(&mut self, alpha: i32, beta: i32, value: i32) {
        if value > alpha {
            self.low = self.low.max(value);
        }
        if value < beta {
            self.high = self.high.min(value);
        }
        assert!(self.low <= self.high);
    }
}

/// The winner's floor must reach every rival's ceiling. A wide-window
/// question may be needed on overlap; ties need no further work.
fn choose(bids: &mut [Range], forecast: i32, mut ask: impl FnMut(usize, i32, i32) -> i32) -> usize {
    assert!(!bids.is_empty());
    if bids.len() == 1 { return 0; }
    let mut probe = |i, b: &mut Range, bar| {
        let v = ask(i, bar - 1, bar);
        b.learn(bar - 1, bar, v);
        v
    };
    // If even the leader misses, a rival need only tie its ceiling.
    let first = probe(0, &mut bids[0], forecast);
    let mut bar = if first >= forecast { first + 1 } else { first };
    let mut leader = 0;
    for (i, b) in bids.iter_mut().enumerate().skip(1) {
        let v = probe(i, b, bar);
        if v >= bar {
            leader = i;
            bar = v + 1;
        }
    }
    // No floor at all: everyone else is strictly below the leader's
    // ceiling. The highest rival ceiling is now a sufficient price.
    if bids[leader].low == -INF {
        let second = bids[1..].iter().map(|b| b.high).max().unwrap();
        if probe(0, &mut bids[0], second) >= second { return 0; }
        leader = bids.iter().position(|b| b.high == second).unwrap();
        let v = ask(leader, -INF, second);
        bids[leader].learn(-INF, second, v);
    }
    // More than one bidder survived. Resolve only overlapping ranges.
    // An answer either retires the challenger or gives its exact price.
    // In the latter case the old leader may have an open ceiling, so visit
    // it too. Every iteration closes at least one unresolved bid.
    loop {
        let floor = bids[leader].low;
        let Some(i) = (0..bids.len()).find(|&i| i != leader && bids[i].high > floor) else {
            return leader;
        };
        let cap = bids[i].high;
        let v = ask(i, floor, cap);
        bids[i].learn(floor, cap, v);
        if v > floor { leader = i; }
    }
}

#[test]
fn one_bit_can_settle_the_leader_without_a_score() {
    let mut several = [Range::OPEN; 4];
    let mut windows = vec![];
    let i = choose(&mut several, 24, |i, a, b| {
        windows.push((i, a, b));
        [90, 24, 21, -32][i].clamp(a, b)
    });
    assert_eq!(i, 0);
    assert_eq!(several[0], Range { low: 24, high: INF });
    assert_eq!(windows, [(0, 23, 24), (1, 24, 25), (2, 24, 25), (3, 24, 25)]);
    assert_eq!(choose(&mut [Range::OPEN], 0, |_, _, _| panic!("forced")), 0);
}

#[test]
fn ties_failed_leaders_multiple_raises_and_both_mate_signs() {
    let scores = [-MATE + 2, -11, -1, 0, 1, 24, MATE - 1];
    for n in 0..scores.len().pow(4) {
        let v: [i32; 4] = std::array::from_fn(|i| scores[n / scores.len().pow(i as u32) % scores.len()]);
        for guess in scores {
            for policy in 0..4 {
                let mut bids = [Range::OPEN; 4];
                let mut count = 0;
                let winner = choose(&mut bids, guess, |i, a, b| {
                    count += 1;
                    assert!(count <= 2 * v.len() + 1);
                    if (policy >> (i % 2)) & 1 == 0 { v[i].clamp(a, b) } else { v[i] }
                });
                assert_eq!(v[winner], *v.iter().max().unwrap());
                assert!(bids.iter().zip(v).all(|(bid, x)| (bid.low..=bid.high).contains(&x)));
                assert!(bids.iter().enumerate().all(|(i,b)| i == winner || b.high <= bids[winner].low));
            }
        }
    }
}

// Reference tree: every legal move, a fixed leaf evaluator, no reductions,
// no pruning by estimates, no cross-depth substitution. The previous
// iteration may order moves but can never prove a bound for this one.
#[derive(Clone, PartialEq, Eq)]
struct Board {
    pieces: [u8; 64],
    side: usize,
    rights: u8,
    files: u16,
    ep: u8,
}

impl From<&Position> for Board {
    fn from(p: &Position) -> Self {
        Self { pieces: p.board, side: p.stm, rights: p.castling, files: p.apart, ep: p.ep }
    }
}

#[derive(Clone)]
struct Entry {
    board: Board,
    ply: usize,
    halfmove: u8,
    depth: usize,
    bound: Range,
    hint: Move,
}

const SLOTS: usize = 1 << 16;
struct Tree {
    net: &'static nnue::Network,
    acc: nnue::Accumulators,
    line: Vec<Board>,
    table: Vec<Option<Entry>>,
    nodes: u64,
    evaluations: u64,
}

impl Tree {
    fn new(net: &'static nnue::Network) -> Self {
        Self { net, acc: nnue::Accumulators::new(), line: Vec::new(), table: vec![None; SLOTS], nodes: 0, evaluations: 0 }
    }

    fn start(&mut self, root: &Position) {
        self.nodes = 0;
        self.evaluations = 0;
        self.table.fill(None);
        self.acc.reset(self.net, root);
        self.line.clear();
        self.line.push(Board::from(root));
    }

    fn child(&mut self, p: &Position, m: Move, depth: usize, a: i32, b: i32) -> i32 {
        let mut next = *p;
        next.make(m);
        self.acc.push(self.line.len(), p, m);
        -self.search(&next, depth - 1, -b, -a)
    }

    fn search(&mut self, p: &Position, d: usize, alpha: i32, beta: i32) -> i32 {
        self.nodes += 1;
        let ply = self.line.len();
        let board = Board::from(p);
        let reversible = ply.min(p.halfmove as usize);
        if reversible >= 4 && self.line[ply - reversible..].contains(&board) { return 0; }
        let moves = p.legal_moves();
        if moves.len == 0 { return if p.in_check() { -MATE + ply as i32 } else { 0 }; }
        if p.halfmove >= 100 || p.is_insufficient_material() { return 0; }
        if d == 0 {
            self.evaluations += 1;
            return self.acc.evaluate(self.net, p, ply).clamp(1 - MATE_IN_MAX, MATE_IN_MAX - 1);
        }
        // Reversible histories might differ. Only reuse a bound if no
        // earlier position can recur before the horizon, or the path to it
        // was reset by a capture/pawn move, or the only ancestor is root.
        let safe = reversible == 0 || reversible + d < 4 || ply == 1;
        let slot = p.hash as usize & (SLOTS - 1);
        let mut bound = Range::OPEN;
        let mut hint = Move::NONE;
        if let Some(e) = &self.table[slot] && e.board == board {
            hint = e.hint;
            if safe && e.depth == d && e.ply == ply && e.halfmove == p.halfmove {
                bound = e.bound;
                if bound.low == bound.high || bound.low >= beta { return bound.low; }
                if bound.high <= alpha { return bound.high; }
            }
        }
        self.line.push(board);
        let (best, mv) = self.pvs(p, moves.as_slice(), d, hint, alpha, beta);
        let board = self.line.pop().unwrap();
        if safe { bound.learn(alpha, beta, best); }
        self.table[slot] = Some(Entry { board, depth: d, halfmove: p.halfmove, hint: mv, ply, bound });
        best
    }

    fn pvs(&mut self, p: &Position, moves: &[Move], d: usize, hint: Move, mut a: i32, b: i32) -> (i32, Move) {
        let mut best = (-INF, Move::NONE);
        let first = if hint.is_none() { moves[0] } else { hint };
        for (i, m) in std::iter::once(first).chain(moves.iter().copied().filter(|&m| m != first)).enumerate() {
            let scout = i != 0 && b > a + 1;
            let mut v = self.child(p, m, d, a, if scout { a+1 } else { b });
            if scout && a < v && v < b { v = self.child(p, m, d, a, b); }
            if v > best.0 { best = (v, m); }
            a = a.max(v);
            if a >= b { break; }
        }
        best
    }
}

/// A separate plain minimax walk for the sharp edge cases. No bounds,
/// transposition table, move ordering or pruning. Re-evaluate from scratch.
#[cfg(embedded_net)]
fn literal(net: &nnue::Network, acc: &mut nnue::Accumulators, p: &Position, line: &mut Vec<Board>, d: usize) -> i32 {
    let m = p.legal_moves();
    if m.len == 0 { return if p.in_check() { -MATE + line.len() as i32 } else { 0 }; }
    let previous = line.len().min(p.halfmove as usize);
    if p.halfmove >= 100 || p.is_insufficient_material() || line[line.len()-previous..].contains(&Board::from(p)) {
        return 0;
    }
    if d == 0 {
        acc.reset(net, p);
        return acc.evaluate(net, p, 0).clamp(1-MATE_IN_MAX, MATE_IN_MAX-1);
    }
    line.push(Board::from(p));
    let mut value = -INF;
    for &mv in m.as_slice() {
        let mut next = *p;
        next.make(mv);
        value = value.max(-literal(net, acc, &next, line, d-1));
    }
    line.pop();
    value
}

#[test]
#[cfg(embedded_net)]
fn compare_to_every_legal_continuation() {
    init();
    let mut t = Tree::new(nnue::bundled_for_tests());
    for (fen,d) in [
        ("k7/Pp3p2/1P3P2/3P4/2p2P2/6p1/6Pp/7K w - - 0 1",6),
        ("k7/Pp3p2/1P3P2/3P4/p1p2P2/6p1/6Pp/7K w - - 0 1",6),
        ("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 99 51",2),
        ("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2",3),
        ("8/8/8/2k5/6P1/8/3K4/8 w - - 0 1",5),
        ("8/8/8/2k5/6P1/8/3K4/8 b - - 98 50",4),
    ] {
        let root = Position::from_fen(fen).unwrap();
        let legal = root.legal_moves();
        let moves = legal.as_slice();
        let mut acc = nnue::Accumulators::new();
        let exact: Vec<_> = moves.iter().map(|&m| {
            let mut child = root;
            child.make(m);
            -literal(t.net, &mut acc, &child, &mut vec![Board::from(&root)], d-1)
        }).collect();
        for guess in [-1000,0,1000] {
            t.start(&root);
            let mut bids=vec![Range::OPEN;moves.len()];
            let at = choose(&mut bids,guess,|i,a,b|t.child(&root,moves[i],d,a,b));
            assert_eq!(exact[at],*exact.iter().max().unwrap(),"{fen}");
            for (bound,value) in bids.iter().zip(&exact) {
                assert!((bound.low..=bound.high).contains(value),"{fen}: {value} outside {bound:?}");
            }
        }
    }
}

mod prices;

#[derive(Default)]
struct Stats {
    n: usize,
    closed: usize,
    same: usize,
    cheaper: usize,
    plain: [u64; 3],
    oracle_score: u64,
    oracle_move: u64,
    oracle_wins: usize,
    bid: [u64; 3],
    logs: Vec<f64>,
}

impl Stats {
    fn compare(&mut self, t: &mut Tree, p: &Position, d: usize) {
        let legal = p.legal_moves();
        let moves = legal.as_slice();
        assert!(moves.len() >= 2);
        let mut hint = Move::NONE;
        let mut guess = 0;
        t.start(p);
        for depth in 1..d {
            (guess,hint) = t.pvs(p,moves,depth,hint,-INF,INF);
        }
        let warm = t.table.clone();
        let (paid, evaluated) = (t.nodes, t.evaluations);
        let (value, wanted) = t.pvs(p,moves,d,hint,-INF,INF);
        let exact = [t.nodes,t.nodes-paid,t.evaluations-evaluated];
        // Separate the cost of proving just the move from the cost of
        // discovering which move to prove and what threshold to use.
        t.table.clone_from(&warm);
        t.nodes = paid;
        assert_eq!(t.pvs(p,moves,d,wanted,-INF,INF).0,value);
        self.oracle_score += t.nodes;
        let score_nodes = t.nodes;
        t.table.clone_from(&warm);
        t.nodes = paid;
        assert!(t.child(p,wanted,d,value-1,value)>=value);
        for &m in moves {
            if m!=wanted {
                assert!(t.child(p,m,d,value,value+1)<=value);
            }
        }
        self.oracle_move += t.nodes;
        self.oracle_wins += (t.nodes<score_nodes) as usize;
        t.table = warm;
        t.nodes = paid;
        t.evaluations = evaluated;
        let ordered: Vec<_> = std::iter::once(hint).chain(moves.iter().copied().filter(|&m| m != hint)).collect();
        let mut bids = vec![Range::OPEN; moves.len()];
        let at = choose(&mut bids, guess, |i,a,b|t.child(p,ordered[i],d,a,b));
        let alternative = [t.nodes,t.nodes-paid,t.evaluations-evaluated];
        let winner = ordered[at];
        assert!((bids[at].low..=bids[at].high).contains(&value));
        assert!(bids.iter().enumerate().all(|(i,b)| i == at || b.high <= bids[at].low));
        if winner != wanted {
            // Tie or error? Check from scratch. Never charge either side for judging.
            t.start(p);
            assert_eq!(t.child(p,winner,d,-INF,INF),value,"{}",p.fen());
        }
        self.n += 1;
        self.closed += (bids[at].low != bids[at].high) as usize;
        self.same += (winner == wanted) as usize;
        self.cheaper += (alternative[0] < exact[0]) as usize;
        self.logs.push((alternative[0] as f64 / exact[0] as f64).ln());
        for i in 0..3 {
            self.plain[i] += exact[i];
            self.bid[i] += alternative[i];
        }
    }

    fn report(&self, d: usize) {
        let n = self.n as f64;
        let mean = self.logs.iter().sum::<f64>() / n;
        let margin = 1.96 * (self.logs.iter().map(|x| (x-mean).powi(2)).sum::<f64>()/(n*(n-1.0))).sqrt();
        println!("depth {d}: {} boards, {} same moves, {} cheaper, {} winners with only a bound",self.n,self.same,self.cheaper,self.closed);
        println!("[all nodes, final nodes, final leaf calls] PVS {:?} vs decision {:?}, ratios {:?}",self.plain,self.bid,std::array::from_fn::<_,3,_>(|i|self.bid[i] as f64/self.plain[i] as f64));
        println!("per-board nodes geometric mean {:.4} [{:.4}, {:.4}]",mean.exp(),(mean-margin).exp(),(mean+margin).exp());
        println!("right move first, solving value {} nodes vs proving winner at known price {}, ratio {:.4}, cheaper on {} boards",
            self.oracle_score,self.oracle_move,self.oracle_move as f64/self.oracle_score as f64,self.oracle_wins);
    }
}

#[test]
#[cfg(embedded_net)]
#[ignore = "bounded research on the bundled network and our own v5 book"]
fn choose_without_scoring() {
    init();
    let mut t = Tree::new(nnue::bundled_for_tests());
    let book = std::fs::read_to_string("books/MoruMori-v5.epd").unwrap();
    for depth in [4,5] {
        let mut stats = Stats::default();
        for fen in book.lines().skip(61).step_by(149).take(32) {
            let p = Position::from_fen(&format!("{fen} 0 1")).unwrap();
            stats.compare(&mut t,&p,depth);
        }
        assert_eq!(stats.n,32);
        stats.report(depth);
    }
}
