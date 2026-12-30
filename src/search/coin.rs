//! Does the search put its depth where it pays? A trial inside the search, for
//! counting only: a coin gives every late look half a ply more or half a ply
//! less. What a ply costs and what it finds is then cause and effect for each
//! kind of move, whatever that kind is given today, and no deeper search has to
//! judge it. `scripts/coin_trial.py` plays whole games with it and reads them.
//!
//! For another search: name in FACTS what you want to know about, find the bins
//! in `bins`, toss where the depth of a late look is fixed and note what came
//! of it, second looks with it. `COIN=0` must leave the bench as it was, and the
//! tests want it too: the coin goes on from game to game, so nothing repeats.

use super::*;

pub(super) struct Fact {
    name: &'static str,
    bins: &'static [&'static str],
}

const fn fact(name: &'static str, bins: &'static [&'static str]) -> Fact {
    Fact { name, bins }
}

pub(super) const FACTS: [Fact; 8] = [
    fact("evaluation after the move less alpha", &["not asked", "<=-200", "..-100", "..-50", "..-25", "..0", "..50", ">50"]),
    fact("place in the list", &["2-3", "4-6", "7-10", "11-16", "17-24", "25+"]),
    fact("history, in plies", &["<=-2", "..-1", "..-0.3", "..0.3", "..1", ">1", "capture"]),
    fact("plies taken off today", &["<0.5", "1", "2", "3", "4", "5", "6", "7+"]),
    fact(
        "the table on the position after it",
        &["nothing", "beats alpha", "no word on alpha", "short by 0", "1-10", "11-20", "21-50", "51-100", ">100"],
    ),
    fact("kind of move", &["pawn", "minor", "rook", "queen", "king", "capture", "check"]),
    fact("plies from the root", &["1-2", "3-4", "5-7", "8-11", "12-17", "18+"]),
    fact("men on the board", &["2-6", "7-10", "11-16", "17-22", "23-28", "29+"]),
];

/// Looks from this many plies on; below, a half step is most of the look.
pub(super) const FROM: i32 = 5;
/// Bands of depth 5-7, 8-9, 10-12 and more; a cut expected, all moves expected
/// to fail, principal variation; two sides of the coin.
const GROUPS: usize = 4 * 3 * 2;
/// Looks, their nodes, how many ended above alpha, by how much.
const STATS: usize = 4;

pub(super) struct Facts {
    pub alpha: i32,
    pub after: i32,
    pub seen: usize,
    pub quiet: bool,
    pub hist: i32,
    pub spared: i32,
    pub child: Option<TTEntry>,
    pub checks: bool,
    pub pt: usize,
    pub ply: usize,
    pub men: u32,
}

/// The number of `edges` below `x`.
fn bin(x: i32, edges: &[i32]) -> u8 {
    edges.iter().filter(|&&e| x > e).count() as u8
}

pub(super) fn bins(f: &Facts) -> [u8; FACTS.len()] {
    [
        if f.after == -INF { 0 } else { 1 + bin(f.after - f.alpha, &[-200, -100, -50, -25, 0, 50]) },
        bin(f.seen as i32, &[3, 6, 10, 16, 24]),
        if f.quiet { bin(f.hist * PLY / eff_hist_quiet(), &[-2048, -1024, -300, 300, 1024]) } else { 6 },
        bin(f.spared, &[511, 1535, 2559, 3583, 4607, 5631, 6655]),
        match f.child {
            Some(e) if e.bound & BOUND_UPPER != 0 && -e.score > f.alpha => 1,
            Some(e) if e.bound & BOUND_LOWER != 0 && -e.score <= f.alpha => 3 + bin(f.alpha + e.score, &[0, 10, 20, 50, 100]),
            Some(e) if e.bound != BOUND_NONE => 2,
            _ => 0,
        },
        match f.pt {
            _ if f.checks => 6,
            _ if !f.quiet => 5,
            PAWN => 0,
            KNIGHT | BISHOP => 1,
            ROOK => 2,
            QUEEN => 3,
            _ => 4,
        },
        bin(f.ply as i32, &[2, 4, 7, 11, 17]),
        bin(f.men as i32, &[6, 10, 16, 22, 28]),
    ]
}

pub(super) struct Toss {
    /// What the look is to get, in 1/1024 ply.
    pub change: i32,
    group: usize,
    bins: [u8; FACTS.len()],
}

#[derive(Default)]
pub(super) struct Coin {
    cells: Vec<u64>,
    state: u64,
    step: i32,
}

impl Coin {
    /// `role`: 0 a cut expected, 1 all moves expected to fail, 2 principal variation.
    pub(super) fn toss(&mut self, depth: i32, role: usize, bins: [u8; FACTS.len()]) -> Toss {
        if self.cells.is_empty() {
            let env = |name: &str, or: u64| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
            self.cells.resize(FACTS.iter().map(|f| f.bins.len()).sum::<usize>() * GROUPS * STATS, 0);
            self.state = env("COIN_SEED", 1).wrapping_mul(0xD6E8_FEB8_6659_FD93);
            self.step = env("COIN", PLY as u64 / 2) as i32;
        }
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let more = ((z ^ (z >> 31)) & 1) as usize;
        let group = (bin(depth, &[7, 9, 12]) as usize * 3 + role) * 2 + more;
        Toss { change: if more != 0 { self.step } else { -self.step }, group, bins }
    }

    /// The move has cost `nodes` and ended `gain` above alpha (0: not above).
    pub(super) fn note(&mut self, toss: &Toss, nodes: u64, gain: i32) {
        // A mate found is no more than a sure win: 100 is the most that counts.
        let gain = gain.clamp(0, 100) as u64;
        let mut first = 0;
        for (fact, &bin) in FACTS.iter().zip(&toss.bins) {
            let at = ((first + bin as usize) * GROUPS + toss.group) * STATS;
            for (cell, v) in self.cells[at..at + STATS].iter_mut().zip([1, nodes, (gain > 0) as u64, gain]) {
                *cell += v;
            }
            first += fact.bins.len();
        }
    }

    /// A game is over: print what it has shown, for one game is one case.
    pub(super) fn tell(&mut self) {
        if self.cells.is_empty() {
            return;
        }
        let mut first = 0;
        for (i, fact) in FACTS.iter().enumerate() {
            println!("coin fact {i}|{}|{}", fact.name, fact.bins.join("|"));
            for (at, v) in self.cells[first * GROUPS * STATS..][..fact.bins.len() * GROUPS * STATS].chunks(STATS).enumerate() {
                if v[0] != 0 {
                    println!("coin cell {i} {} {} {} {} {} {}", at / GROUPS, at % GROUPS, v[0], v[1], v[2], v[3]);
                }
            }
            first += fact.bins.len();
        }
        self.cells.fill(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every bin a fact can take has a name, at the ends of its range too.
    #[test]
    fn bins_stay_inside_their_facts() {
        crate::tests::init();
        let entry = |score, bound| Some(TTEntry { mv: Move::NONE, depth: 9, score, eval: 0, bound, pv: false, lent: false });
        for x in [-INF, -201, -1, 0, 1, 51, 101, 9000] {
            for (child, pt) in [(None, PAWN), (entry(x, BOUND_LOWER), KING), (entry(-x, BOUND_UPPER), QUEEN), (entry(0, BOUND_NONE), ROOK)] {
                let f = Facts {
                    alpha: 0,
                    after: x,
                    seen: x.clamp(2, 200) as usize,
                    quiet: x != 0,
                    hist: x,
                    spared: x,
                    child,
                    checks: x == 1,
                    pt,
                    ply: x.clamp(1, 200) as usize,
                    men: x.clamp(2, 32) as u32,
                };
                assert!(bins(&f).iter().zip(&FACTS).all(|(&b, fact)| (b as usize) < fact.bins.len()));
            }
        }
    }
}
