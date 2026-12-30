//! Count complete certificates, not how long a particular traversal takes.
//! Every leaf occurrence is independently priced; no transposition credit.
use super::*;

const IMPOSSIBLE: u64 = u64::MAX;

// Number of leaves with the highest-scoring witness, and with the cheapest
// one that is good enough. A tie on score goes to the cheaper witness.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Cost {
    best: u64,
    cheap: u64,
}

impl Cost {
    fn same(n: u64) -> Self { Self { best:n, cheap:n } }
    fn all(&mut self, other: Self) {
        self.best = self.best.saturating_add(other.best);
        self.cheap = self.cheap.saturating_add(other.cheap);
    }
}

struct Proof {
    value: i32,
    at_least: Cost,
    at_most: Cost,
}

impl Proof {
    fn leaf(value: i32, price: i32) -> Self {
        Self {
            value,
            at_least: Cost::same(if value >= price { 1 } else { IMPOSSIBLE }),
            at_most: Cost::same(if value <= price { 1 } else { IMPOSSIBLE }),
        }
    }

    fn empty() -> Self {
        Self { value: -INF, at_least: Cost::same(IMPOSSIBLE), at_most: Cost::same(0) }
    }

    fn include(&mut self, reply: &Self) {
        // Negamax: to get at least the price one reply's upper bound
        // suffices. For at most the price every reply must have a floor.
        self.at_least.cheap = self.at_least.cheap.min(reply.at_most.cheap);
        let v = -reply.value;
        if v > self.value {
            self.at_least.best = reply.at_most.best;
            self.value = v;
        } else if v == self.value {
            self.at_least.best = self.at_least.best.min(reply.at_most.best);
        }
        self.at_most.all(reply.at_least);
    }
}

#[test]
fn a_sufficient_refutation_can_be_cheaper_than_the_strongest() {
    let mut replies = Proof::empty();
    // One reply wins by a hundred but has to meet four defences; the other
    // wins by one and has only a single forced defence. The price is zero.
    for (win, defences) in [(100,4),(1,1)] {
        let mut branch = Proof::empty();
        for _ in 0..defences { branch.include(&Proof::leaf(win,0)); }
        replies.include(&branch);
    }
    assert_eq!(replies.value,100);
    assert_eq!(replies.at_least,Cost { best:4, cheap:1 });
    assert_eq!(replies.at_most,Cost::same(IMPOSSIBLE));
}

#[test]
fn uniform_tree_saves_only_one_part_of_the_upper_proof() {
    fn complete(width:u64,d:u32,count:&mut u64) -> Proof {
        if d==0 { *count += 1; return Proof::leaf(0,0); }
        let mut p=Proof::empty();
        for _ in 0..width { p.include(&complete(width,d-1,count)); }
        p
    }
    for b in [2u64,3,4,5] {
        for d in 1u32..=6 {
            let mut leaves=0;
            let branch = complete(b,d-1,&mut leaves);
            let mut root = Proof::empty();
            for _ in 0..b { root.include(&branch); }
            assert_eq!(leaves*b,b.pow(d));
            // Opposing certificates on a tree share exactly one leaf:
            // follow the single witness at each of the alternating levels.
            let exact = root.at_least.cheap + root.at_most.cheap - 1;
            let winner = branch.at_most.cheap + (b-1)*branch.at_least.cheap;
            assert_eq!(exact, b.pow(d/2)+b.pow(d.div_ceil(2))-1);
            assert_eq!(exact-winner,b.pow((d-1)/2)-1);
        }
    }
}

fn price(t:&mut Tree, p:&Position, d:usize, bar:i32, leaves:&mut u64) -> Proof {
    let ply=t.line.len();
    let board=Board::from(p);
    let reversible=ply.min(p.halfmove as usize);
    let legal=p.legal_moves();
    let terminal=if legal.len==0 {
        Some(if p.in_check() { -MATE+ply as i32 } else { 0 })
    } else if (reversible>=4 && t.line[ply-reversible..].contains(&board)) || p.halfmove>=100 || p.is_insufficient_material() {
        Some(0)
    } else if d==0 {
        Some(t.acc.evaluate(t.net,p,ply).clamp(1-MATE_IN_MAX,MATE_IN_MAX-1))
    } else { None };
    if let Some(v)=terminal { *leaves+=1; return Proof::leaf(v,bar); }
    t.line.push(board);
    let mut q=Proof::empty();
    for &m in legal.as_slice() {
        let mut child=*p;
        child.make(m);
        t.acc.push(ply+1,p,m);
        q.include(&price(t,&child,d-1,-bar,leaves));
    }
    t.line.pop();
    assert_eq!(q.at_least.cheap!=IMPOSSIBLE,q.value>=bar);
    assert_eq!(q.at_most.cheap!=IMPOSSIBLE,q.value<=bar);
    q
}

#[test]
#[cfg(embedded_net)]
#[ignore = "complete trees on a bounded set of our v5 boards"]
fn where_the_work_is() {
    init();
    let mut t = Tree::new(nnue::bundled_for_tests());
    let book=std::fs::read_to_string("books/MoruMori-v5.epd").unwrap();
    for (depth,count) in [(3,32),(4,8)] {
        let (mut leaves,mut best,mut cheap,mut decide,mut improves)=(0,0,0,0,0);
        for fen in book.lines().skip(61).step_by(149).take(count) {
            let p=Position::from_fen(&format!("{fen} 0 1")).unwrap();
            let legal=p.legal_moves();
            t.start(&p);
            let (v,winner)=t.pvs(&p,legal.as_slice(),depth,Move::NONE,-INF,INF);
            let mut root=Proof::empty();
            let mut selected=0;
            for &m in legal.as_slice() {
                let mut child=p;
                child.make(m);
                t.acc.push(1,&p,m);
                let branch=price(&mut t,&child,depth-1,-v,&mut leaves);
                root.include(&branch);
                selected+=if m==winner {branch.at_most.cheap} else {branch.at_least.cheap};
            }
            assert_eq!(root.value,v);
            let highest=root.at_least.best+root.at_most.best-1;
            let least=root.at_least.cheap+root.at_most.cheap-1;
            assert!(highest>=least);
            best+=highest;cheap+=least;decide+=selected;
            improves+=(least<highest) as usize;
        }
        println!("depth {depth} on {count} boards: {leaves} leaves, best-scoring proof {best}, cheapest proof {cheap} (ratio {:.4}, cheaper on {improves}), decision-only proof at winning score {decide}",cheap as f64/best as f64);
    }
}
