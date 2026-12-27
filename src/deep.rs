//! Measurement only, never to be merged: late quiets whose short look failed are
//! looked at again in copies of the process, so that the search itself goes on as it was.
use super::*;
use std::collections::HashMap;
use std::fmt::Write as _;

unsafe extern "C" {
    fn fork() -> i32;
    fn pipe(fds: *mut i32) -> i32;
    fn read(fd: i32, buf: *mut u8, n: usize) -> isize;
    fn write(fd: i32, buf: *const u8, n: usize) -> isize;
    fn close(fd: i32) -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(code: i32) -> !;
}

/// A look at a move here, before this one: search, iteration, depth, score, alpha, nodes, passed.
#[derive(Clone, Copy, Default)]
struct Look {
    gen_: u32,
    iter: i32,
    d: i32,
    score: i32,
    alpha: i32,
    passed: bool,
}
#[derive(Clone, Copy, Default)]
struct MoveRec {
    n: i32,
    last: [Look; 2],
}
/// What this position answered before.
#[derive(Clone, Copy, Default)]
struct NodeRec {
    gen_: u32,
    iter: i32,
    visits: i32,
    iters: i32,
    first: i32,
    high: bool,
    score: i32,
    alpha: i32,
    turns: i32,
    refuters: [Move; 4],
}
#[derive(Clone, Copy)]
struct P {
    pv: bool,
    /// The depth and the bound the parent asked with, whether a cut was expected, and whether this is the test of the hash move.
    asked: i32,
    beta: i32,
    cut_node: bool,
    inner: bool,
    /// What shortened the node: 1 a calm lead, 2 no hash move, 4 the hash move's test.
    short: u8,
    start: u64,
    first: u64,
    /// Nodes of the move that cut the node.
    cut: u64,
    exit: u8,
    real: i32,
    rec: NodeRec,
    sib: i32,
    sib_best: i32,
    sib_nodes: u64,
    replies: [Move; 24],
}
const NO_P: P = P {
    pv: false,
    asked: 0,
    beta: 0,
    cut_node: false,
    inner: false,
    short: 0,
    start: 0,
    first: 0,
    cut: 0,
    exit: 0,
    real: 0,
    rec: NodeRec { gen_: 0, iter: 0, visits: 0, iters: 0, first: 0, high: false, score: 0, alpha: 0, turns: 0, refuters: [Move::NONE; 4] },
    sib: 0,
    sib_best: -INF,
    sib_nodes: 0,
    replies: [Move::NONE; 24],
};
struct Open {
    ply: usize,
    id: u64,
    alpha: i32,
}
pub struct Lab {
    on: bool,
    /// The pipe of a copy that goes on to the end of its search, or -1.
    copy: i32,
    seed: u64,
    rate: [u64; 3],
    control: u64,
    others: u64,
    cap: u64,
    gen_: u32,
    id: u64,
    guess: i32,
    moves: HashMap<u64, MoveRec>,
    nodes: HashMap<u64, NodeRec>,
    p: [P; MAX_PLY + 8],
    open: Vec<Open>,
    text: String,
    names: &'static str,
    head: bool,
    events: [u64; 3],
    root_moves: Vec<Move>,
    /// One empty case in so many is written down.
    keep: u64,
    /// Look a second time with the count of cutoffs below as it was before the first.
    put: bool,
    /// One node in so many that was shortened and failed low is searched again whole.
    nodes_too: u64,
    /// Shortened nodes: one in so many at 4-5, 6-7, 8-9, 10-12, 13+ plies asked.
    srate: [u64; 5],
    pend: Vec<Pend>,
    /// The way up: one in so many shortened nodes followed to the nearest ancestor of ten plies and more.
    reach: u64,
    roads: Vec<Road>,
}
/// What the ancestor at `ply` said in a copy, until it has answered here.
struct Road {
    ply: usize,
    id: u64,
    from: u64,
    copy: Vec<i64>,
    turned: i32,
    text: String,
}
/// A shortened node on the way, drawn by lot.
struct Pend {
    ply: usize,
    from: u64,
    beta: i32,
    asked: i32,
    cut_node: bool,
    whole: Vec<i64>,
    text: String,
    turned: bool,
    cutoffs: i32,
    road: u64,
}
/// The ply whose return ends this copy, and its pipe and first node.
static mut ENDS: (i32, i32, u64) = (-1, -1, 0);
static mut LAB: Option<Box<Lab>> = None;
static mut ON: bool = false;
fn lab() -> &'static mut Lab {
    unsafe { (*(&raw mut LAB)).as_mut().unwrap() }
}
#[inline(always)]
pub fn on() -> bool {
    unsafe { ON }
}
#[inline(always)]
pub fn exit(ply: usize, k: u8) {
    if on() {
        lab().p[ply].exit = k;
    }
}
#[inline(always)]
pub fn real(ply: usize, depth: i32) {
    if on() {
        lab().p[ply].real = depth;
    }
}
/// The node at `WHOLE` is not shortened, once.
static mut WHOLE: i32 = -1;
#[inline(always)]
pub fn whole(ply: usize) -> bool {
    unsafe {
        let yes = WHOLE == ply as i32;
        if yes {
            WHOLE = -1;
        }
        yes
    }
}
#[inline(always)]
pub fn short(ply: usize, bit: u8) {
    if on() {
        lab().p[ply].short |= bit;
    }
}
pub fn guess(score: i32) {
    if on() {
        lab().guess = score;
    }
}
pub fn cut(ply: usize, nodes: u64) {
    if on() {
        lab().p[ply].cut = nodes;
    }
}
pub fn first(ply: usize, nodes: u64) {
    if on() {
        lab().p[ply].first = nodes;
    }
}
fn draw(one_in: u64) -> bool {
    let l = lab();
    l.seed ^= l.seed << 13;
    l.seed ^= l.seed >> 7;
    l.seed ^= l.seed << 17;
    one_in > 0 && (l.seed >> 20) % one_in == 0
}
fn tell(fd: i32, v: &[i64]) -> ! {
    let b: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
    unsafe {
        write(fd, b.as_ptr(), b.len());
        _exit(0)
    }
}
/// `Err(pipe)` in the copy, what it told in the original.
fn split() -> Result<Vec<i64>, i32> {
    let mut fds = [0i32; 2];
    unsafe {
        assert!(pipe(fds.as_mut_ptr()) == 0);
        let pid = fork();
        assert!(pid >= 0, "fork");
        if pid == 0 {
            close(fds[0]);
            ON = false;
            ENDS = (-1, -1, 0);
            if let Some(l) = (*(&raw mut LAB)).as_mut() {
                l.pend.clear();
                l.open.clear();
            }
            return Err(fds[1]);
        }
        close(fds[1]);
        let mut b = vec![0u8; 1024];
        let mut have = 0;
        loop {
            let n = read(fds[0], b.as_mut_ptr().add(have), 1024 - have);
            if n <= 0 {
                break;
            }
            have += n as usize;
        }
        close(fds[0]);
        let mut st = 0;
        waitpid(pid, &mut st, 0);
        assert!(have > 0 && have % 8 == 0, "a copy died: {st}");
        Ok(b[..have].chunks(8).map(|c| i64::from_le_bytes(c.try_into().unwrap())).collect())
    }
}
/// The end of a search: a copy that went on says what it would play.
pub fn finish(r: &SearchResult) {
    if unsafe { (*(&raw const LAB)).is_some() } && lab().copy >= 0 {
        tell(lab().copy, &[r.best.0 as i64, r.score as i64, r.depth as i64]);
    }
}
fn far(x: i32) -> i32 {
    x.clamp(-3000, 3000)
}
fn mix(hash: u64, mv: Move) -> u64 {
    (hash ^ (mv.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0xD6E8_FEB8_6659_FD93)
}

pub struct Case<'a> {
    pub pos: &'a Position,
    pub next: &'a Position,
    pub mv: Move,
    pub ply: usize,
    pub alpha: i32,
    pub depth: i32,
    pub full: i32,
    pub d: i32,
    pub score: i32,
    pub cut_node: bool,
    pub nodes: u64,
    pub known: Move,
    pub below: i32,
}

/// The nearest ancestor of ten plies and more, if it is off the main line.
fn far_up(l: &Lab, ply: usize) -> Option<usize> {
    let q = (1..ply).rev().find(|&k| !l.p[k].inner && l.p[k].asked >= 10)?;
    (!l.p[q].pv).then_some(q)
}

impl Worker {
    pub(super) fn search(&mut self, pos: &Position, alpha: i32, beta: i32, depth: i32, ply: usize, cut_node: bool) -> i32 {
        if !on() || depth <= 0 {
            let score = self.search_in(pos, alpha, beta, depth, ply, cut_node);
            let ends = unsafe { ENDS };
            if ends.0 == ply as i32 && self.stack[ply + SS].excluded.is_none() {
                tell(ends.1, &[far(score - beta) as i64, (self.nodes - ends.2) as i64, self.stopped as i64]);
            }
            return score;
        }
        let s = ply + SS;
        let inner = !self.stack[s].excluded.is_none() || self.stack[s].must_move;
        let kept = lab().p[ply];
        let key = pos.hash;
        let deep = depth >= 4 && !inner;
        let rec = if deep { lab().nodes.get(&key).copied().unwrap_or_default() } else { NodeRec::default() };
        lab().p[ply] = P { pv: beta - alpha > 1, asked: depth, beta, cut_node, inner, start: self.nodes, rec, ..NO_P };
        let below = self.stack[s + 1].cutoffs;
        let score = self.search_in(pos, alpha, beta, depth, ply, cut_node);
        // A copy made below this node comes back here too: it counts nothing.
        if !on() {
            let ends = unsafe { ENDS };
            if ends.0 == ply as i32 && !inner {
                tell(ends.1, &[far(score - beta) as i64, (self.nodes - ends.2) as i64, self.stopped as i64]);
            }
            return score;
        }
        let l = lab();
        while l.open.last().is_some_and(|x| x.ply >= ply) {
            if inner && l.open.last().unwrap().ply == ply {
                break;
            }
            let x = l.open.pop().unwrap();
            let _ = writeln!(l.text, "E {} {} {}", x.id, if self.stopped { -9999 } else { far(score - x.alpha) }, self.nodes - l.p[ply].start);
        }
        if inner {
            l.p[ply] = kept;
            return score;
        }
        while l.pend.last().is_some_and(|x| x.ply > ply) {
            l.pend.pop();
        }
        if l.pend.last().is_some_and(|x| x.ply == ply) {
            let mut x = l.pend.pop().unwrap();
            if !self.stopped {
                let high = score >= beta;
                let nodes = self.nodes - x.from;
                if x.road != 0 && let Some(r) = l.roads.iter_mut().find(|r| r.id == x.road) {
                    r.turned = if x.whole[2] != 0 { -1 } else { ((x.whole[0] >= 0) as i32 - high as i32).rem_euclid(3) };
                }
                // The judge, four plies deeper and not shortened, where two of the answers differ.
                let mut judge = Vec::new();
                if x.turned || (x.whole[0] >= 0) != high && x.whole[2] == 0 {
                    judge = match split() {
                        Err(fd) => {
                            let from = self.nodes;
                            self.node_limit = from + 10 * l.cap;
                            self.stack[s + 1].cutoffs = x.cutoffs;
                            unsafe { WHOLE = ply as i32 };
                            let v = self.search_in(pos, x.beta - 1, x.beta, x.asked + 4, ply, x.cut_node);
                            tell(fd, &[far(v - x.beta) as i64, (self.nodes - from) as i64, self.stopped as i64]);
                        }
                        Ok(x) => x,
                    };
                }
                if !x.text.contains('|') {
                    x.text += " | |";
                }
                let _ = write!(x.text, " | {} {} {} | {} {} |", x.whole[0], x.whole[1], x.whole[2], far(score - beta), nodes);
                for v in judge {
                    let _ = write!(x.text, " {v}");
                }
                x.text.push('\n');
                l.text += &x.text;
            }
        }
        // The ancestors that copies have asked about.
        if l.roads.iter().any(|r| r.ply >= ply) {
            let all = std::mem::take(&mut l.roads);
            let mut judge: Option<Vec<i64>> = None;
            for r in all {
                if r.ply < ply {
                    l.roads.push(r);
                } else if r.ply == ply && !self.stopped {
                    let _ = write!(l.text, "{} {} | {} {} {} | {} {} |", r.text, r.turned, r.copy[0], r.copy[1], r.copy[2], far(score - beta), self.nodes - r.from);
                    if (r.copy[0] >= 0) != (score >= beta) && r.copy[2] == 0 {
                        if judge.is_none() {
                            judge = Some(match split() {
                                Err(fd) => {
                                    let from = self.nodes;
                                    self.node_limit = from + 10 * l.cap;
                                    self.stack[s + 1].cutoffs = below;
                                    let v = self.search_in(pos, beta - 1, beta, depth + 4, ply, cut_node);
                                    tell(fd, &[far(v - beta) as i64, (self.nodes - from) as i64, self.stopped as i64]);
                                }
                                Ok(x) => x,
                            });
                        }
                        for v in judge.as_ref().unwrap() {
                            let _ = write!(l.text, " {v}");
                        }
                    }
                    l.text.push('\n');
                }
            }
        }
        // A node that was shortened and then failed low, by lot searched again whole; and four plies deeper.
        if !inner && !self.stopped && depth >= 8 && beta - alpha == 1 && score <= alpha && l.p[ply].short != 0 && l.p[ply].exit == 6 && draw(l.nodes_too) {
            let mut said = Vec::new();
            for more in [0, 4] {
                match split() {
                    Err(fd) => {
                        let from = self.nodes;
                        self.node_limit = from + l.cap * if more > 0 { 10 } else { 1 };
                        self.stack[s + 1].cutoffs = below;
                        unsafe { WHOLE = ply as i32 };
                        let v = self.search_in(pos, alpha, beta, depth + more, ply, cut_node);
                        tell(fd, &[far(v - alpha) as i64, (self.nodes - from) as i64, self.stopped as i64]);
                    }
                    Ok(x) => said.extend(x),
                }
                if said[0] <= 0 || said[2] != 0 {
                    break;
                }
            }
            let _ = write!(l.text, "B {} {} {} {} {}", l.nodes_too, depth, l.p[ply].short, cut_node as i32, self.nodes);
            for x in said {
                let _ = write!(l.text, " {x}");
            }
            l.text.push('\n');
        }
        if deep && !self.stopped {
            let (g, it) = (l.gen_, self.root_depth);
            let high = score > alpha;
            let mut r = rec;
            if r.gen_ != g {
                r = NodeRec { gen_: g, iter: 0, visits: 0, iters: 0, first: it, ..r };
            }
            r.visits += 1;
            r.iters += (r.iter != it) as i32;
            r.iter = it;
            r.turns += (rec.gen_ != 0 && rec.high != high) as i32;
            (r.high, r.score, r.alpha) = (high, score, alpha);
            if high && l.p[ply].exit == 6 {
                let best = self.probe(pos, ply).map_or(Move::NONE, |e| e.mv);
                if !best.is_none() && !r.refuters.contains(&best) {
                    r.refuters.rotate_right(1);
                    r.refuters[0] = best;
                }
            }
            if l.nodes.len() > 1 << 20 {
                l.nodes.clear();
            }
            l.nodes.insert(key, r);
        }
        score
    }

    /// A node that has just been shortened, by lot: what it says in a copy that is not. True in that copy.
    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn shortened(&mut self, pos: &Position, ply: usize, beta: i32, asked: i32, cut_node: bool, names: &'static str, facts: &[i32]) -> bool {
        let l = lab();
        let band = match asked { ..=5 => 0, 6..=7 => 1, 8..=9 => 2, 10..=12 => 3, _ => 4 };
        if !draw(l.srate[band]) {
            return false;
        }
        while l.pend.last().is_some_and(|x| x.ply >= ply) {
            l.pend.pop();
        }
        let (p, g) = (&l.p[ply], l.gen_);
        let r = &p.rec;
        let own = if ply % 2 == 0 { l.guess } else { -l.guess };
        let to_pv = (0..=ply).rev().position(|k| l.p[k].pv).unwrap_or(99) as i32;
        let mut sum = 0;
        for k in 0..ply {
            sum += self.stack[k + SS].spared;
        }
        let more = [
            ("nr_visits", if r.gen_ == g { r.visits } else { 0 }),
            ("nr_iters", if r.gen_ == g { r.iters } else { 0 }),
            ("nr_high", if r.gen_ == 0 { -1 } else { r.high as i32 }),
            ("nr_s", if r.gen_ == 0 { 3000 } else { far(r.score - beta) }),
            ("nr_turns", r.turns),
            ("nr_refs", r.refuters.iter().filter(|x| !x.is_none()).count() as i32),
            ("bar", far(beta - own)),
            ("to_pv", to_pv),
            ("sum_spared", sum),
            ("rootnum", self.stack[SS].number),
            ("spent", (self.nodes * 1000 / self.node_limit.max(1)) as i32),
            ("_at", self.nodes as i32),
            ("_key", (pos.hash >> 34) as i32),
        ];
        let mut text = format!("N {}", l.srate[band]);
        for x in facts.iter().copied().chain(more.iter().map(|x| x.1)) {
            let _ = write!(text, " {x}");
        }
        if !l.head {
            l.head = true;
            let _ = write!(l.text, "M {names}");
            for (n, _) in &more {
                let _ = write!(l.text, "{n} ");
            }
            l.text.push('\n');
        }
        let whole = match split() {
            Err(fd) => {
                self.node_limit = self.nodes + l.cap;
                unsafe { ENDS = (ply as i32, fd, self.nodes) };
                return true;
            }
            Ok(x) => x,
        };
        let mut road = 0;
        if asked < 10 && draw(l.reach) && let Some(q) = far_up(l, ply) {
            match split() {
                Err(fd) => {
                    self.node_limit = self.nodes + 2 * l.cap;
                    unsafe { ENDS = (q as i32, fd, self.nodes) };
                    return true;
                }
                Ok(copy) => {
                    l.id += 1;
                    road = l.id;
                    let text = format!("Q {} {asked} {} {} {} {}", l.srate[band] * l.reach, l.p[q].asked, ply - q, whole[1], cut_node as i32);
                    l.roads.push(Road { ply: q, id: road, from: self.nodes, copy, turned: -2, text });
                }
            }
        }
        l.pend.push(Pend { ply, from: self.nodes, beta, asked, cut_node, whole, text, turned: false, cutoffs: self.stack[ply + SS + 1].cutoffs, road });
        false
    }

    /// The node failed low after all: searched again as `f_dr_broken` does. In a copy that goes on with it, the answer.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn broken(&mut self, pos: &Position, ply: usize, alpha: i32, beta: i32, asked: i32, cut_node: bool, door: Stack, below: i32, after: [i32; 4]) -> Option<i32> {
        let l = lab();
        if l.pend.last().is_none_or(|x| x.ply != ply) {
            return None;
        }
        let from = self.nodes;
        let cap = l.cap;
        let again = |w: &mut Worker| {
            let s = ply + SS;
            w.stack[s] = Stack { cutoffs: w.stack[s].cutoffs, ..door };
            w.stack[s + 1].cutoffs = below;
            unsafe { WHOLE = ply as i32 };
            w.search_in(pos, alpha, beta, asked, ply, cut_node)
        };
        let said = match split() {
            Err(fd) => {
                self.node_limit = from + cap;
                let v = again(self);
                tell(fd, &[far(v - beta) as i64, (self.nodes - from) as i64, self.stopped as i64]);
            }
            Ok(x) => x,
        };
        let turned = said[0] >= 0 && said[2] == 0;
        let mut text = format!(" | {} {} {} {} {} {} {} |", after[0].max(-3000), after[1], after[2], after[3], said[0], said[1], said[2]);
        if l.control > 0 && (turned || draw(l.control)) {
            match split() {
                Err(fd) => {
                    lab().copy = fd;
                    return Some(again(self));
                }
                Ok(x) => {
                    let mv = Move(x[0] as _);
                    let _ = write!(text, " {} {} {}", mv.to_uci(), x[1], x[2]);
                    if !l.root_moves.contains(&mv) {
                        l.root_moves.push(mv);
                    }
                }
            }
        }
        if asked < 10 && l.reach > 0 && said[2] == 0 && (turned || draw(l.reach)) && let Some(q) = far_up(l, ply) {
            match split() {
                Err(fd) => {
                    self.node_limit = self.nodes + 2 * cap;
                    unsafe { ENDS = (q as i32, fd, self.nodes) };
                    return Some(again(self));
                }
                Ok(copy) => {
                    l.id += 1;
                    let band = match asked { ..=5 => 0, 6..=7 => 1, _ => 2 };
                    let text = format!("R {} {asked} {} {} {} {}", l.srate[band] * if turned { 1 } else { l.reach }, l.p[q].asked, ply - q, said[1], cut_node as i32);
                    l.roads.push(Road { ply: q, id: l.id, from: self.nodes, copy, turned: turned as i32, text });
                }
            }
        }
        let x = l.pend.last_mut().unwrap();
        x.turned = turned;
        x.text += &text;
        None
    }

    /// A short look at a quiet, passed or not, is noted for the next one.
    pub(super) fn note(&mut self, c: &Case) {
        let l = lab();
        if l.moves.len() > 1 << 21 {
            l.moves.clear();
        }
        let r = l.moves.entry(mix(c.pos.hash, c.mv)).or_default();
        r.n += 1;
        r.last[1] = r.last[0];
        r.last[0] = Look { gen_: l.gen_, iter: self.root_depth, d: c.d, score: c.score, alpha: c.alpha, passed: c.score > c.alpha };
        if c.score <= c.alpha {
            let reply = self.probe(c.next, c.ply + 1).map_or(Move::NONE, |e| e.mv);
            let p = &mut l.p[c.ply];
            p.replies[(p.sib as usize).min(23)] = reply;
            p.sib += 1;
            p.sib_best = p.sib_best.max(c.score);
            p.sib_nodes += c.nodes;
        }
    }

    /// The case, by lot, looked at again. In a copy that is to go on with the answer: that answer.
    #[cold]
    #[inline(never)]
    pub(super) fn again(&mut self, c: &Case, names: &'static str, facts: &[i32]) -> Option<i32> {
        let l = lab();
        let band = if c.depth >= 13 { 2 } else { (c.depth >= 10) as usize };
        l.events[band] += 1;
        if !draw(l.rate[band]) {
            return None;
        }
        l.names = names;
        l.id += 1;
        let id = l.id;
        let s = c.ply + SS;
        let mut out = String::new();
        for f in facts {
            let _ = write!(out, " {f}");
        }
        // ----- What only the counter's own tables know -----
        let p = &l.p[c.ply];
        let after = self.probe(c.next, c.ply + 1);
        let reply = after.map_or(Move::NONE, |e| e.mv);
        let child = &l.p[c.ply + 1];
        let g = l.gen_;
        let age = |gen_: u32, iter: i32| if gen_ == g { self.root_depth - iter } else { 100 * (g - gen_).min(9) as i32 };
        let m = l.moves.get(&mix(c.pos.hash, c.mv)).copied().unwrap_or_default();
        let look = |k: Look| {
            if k.gen_ == 0 { [-1, 0, 0, 0, 0] } else { [age(k.gen_, k.iter), k.d, far(k.score - c.alpha), far(k.alpha - c.alpha), k.passed as i32] }
        };
        let (m0, m1) = (look(m.last[0]), look(m.last[1]));
        let r = &p.rec;
        let own = if c.ply % 2 == 0 { l.guess } else { -l.guess };
        let to_pv = (0..=c.ply).rev().position(|k| l.p[k].pv).unwrap_or(99) as i32;
        let (mut late_opp, mut late_own, mut sum_spared, mut most_opp, mut most_own) = (0, 0, 0, 0, 0);
        for k in 0..c.ply {
            let x = &self.stack[k + SS];
            sum_spared += x.spared;
            if (c.ply - k) % 2 == 1 {
                late_opp += (x.number > 1) as i32;
                most_opp = most_opp.max(x.number);
            } else {
                late_own += (x.number > 1) as i32;
                most_own = most_own.max(x.number);
            }
        }
        let same = p.replies[..(p.sib as usize).min(24)].iter().filter(|&&x| x == reply && !x.is_none()).count() as i32;
        // How firmly the refutation stands: what the table knows of the position after it.
        let (mut firm, mut heard) = (None, 0);
        if !reply.is_none() && c.next.is_pseudo_legal(reply) && c.next.is_legal(reply) {
            let mut then = *c.next;
            then.make(reply);
            firm = self.probe(&then, c.ply + 2);
            if !reply.is_noisy() {
                heard = self.quiet_history(c.next, reply, &self.lookup(c.next, c.ply + 1));
            }
        }
        let more: Vec<(&str, i32)> = vec![
            ("a_d", after.map_or(-9, |e| e.depth - c.d)),
            ("a_b", after.map_or(0, |e| e.bound as i32)),
            ("a_s", after.map_or(3000, |e| far(-e.score - c.alpha))),
            ("rep", if reply.is_none() { 0 } else { 1 + reply.is_noisy() as i32 }),
            ("rep_takes", (!reply.is_none() && reply.to() == c.mv.to()) as i32),
            ("rep_same", same),
            ("c_exit", child.exit as i32),
            ("c_real", child.real - c.d),
            ("c_num", self.stack[s + 1].number),
            ("n_look", c.nodes.min(1 << 30) as i32),
            ("n_node", (self.nodes - p.start).min(1 << 30) as i32),
            ("n_first", p.first.min(1 << 30) as i32),
            ("sib", p.sib),
            ("sib_best", if p.sib == 0 { -3000 } else { far(p.sib_best - c.alpha) }),
            ("sib_nodes", p.sib_nodes.min(1 << 30) as i32),
            ("nr_age", if r.gen_ == 0 { -1 } else { age(r.gen_, r.iter) }),
            ("nr_visits", if r.gen_ == g { r.visits } else { 0 }),
            ("nr_iters", if r.gen_ == g { r.iters } else { 0 }),
            ("nr_since", if r.gen_ == g { self.root_depth - r.first } else { -1 }),
            ("nr_high", if r.gen_ == 0 { -1 } else { r.high as i32 }),
            ("nr_s", if r.gen_ == 0 { 0 } else { far(r.score - c.alpha) }),
            ("nr_a", if r.gen_ == 0 { 0 } else { far(r.alpha - c.alpha) }),
            ("nr_turns", r.turns),
            ("nr_ref", r.refuters.iter().position(|&x| x == c.mv).map_or(-1, |i| i as i32)),
            ("nr_refs", r.refuters.iter().filter(|x| !x.is_none()).count() as i32),
            ("mr_n", m.n),
            ("m0_age", m0[0]),
            ("m0_d", m0[1]),
            ("m0_s", m0[2]),
            ("m0_a", m0[3]),
            ("m0_p", m0[4]),
            ("m1_age", m1[0]),
            ("m1_d", m1[1]),
            ("m1_s", m1[2]),
            ("m1_a", m1[3]),
            ("m1_p", m1[4]),
            ("bar", far(c.alpha - own)),
            ("to_pv", to_pv),
            ("late_opp", late_opp),
            ("late_own", late_own),
            ("most_opp", most_opp),
            ("most_own", most_own),
            ("sum_spared", sum_spared),
            ("rootnum", self.stack[SS].number),
            ("root_same", (c.ply > 0 && self.stack[SS].mv == self.root_best) as i32),
            ("settled", self.settled),
            ("spent", (self.nodes * 1000 / self.node_limit.max(1)) as i32),
            ("rep_old", if c.known.is_none() { 0 } else { 1 + (c.known == reply) as i32 }),
            ("cr_visits", if child.rec.gen_ == g { child.rec.visits } else { 0 }),
            ("cr_high", if child.rec.gen_ == 0 { -1 } else { child.rec.high as i32 }),
            ("cr_s", if child.rec.gen_ == 0 { 0 } else { far(-child.rec.score - c.alpha) }),
            ("cr_turns", child.rec.turns),
            ("cr_refs", child.rec.refuters.iter().filter(|x| !x.is_none()).count() as i32),
            ("cr_ref", child.rec.refuters.iter().position(|&x| x == reply && !x.is_none()).map_or(-1, |i| i as i32)),
            ("g_d", firm.map_or(-20, |e| if e.bound == BOUND_NONE { -20 } else { e.depth - c.d })),
            ("g_full", firm.map_or(-20, |e| if e.bound == BOUND_NONE { -20 } else { e.depth - c.full })),
            ("g_b", firm.map_or(0, |e| e.bound as i32)),
            ("g_s", firm.map_or(3000, |e| if e.bound == BOUND_NONE { 3000 } else { far(e.score - c.alpha) })),
            ("g_e", firm.map_or(3000, |e| if e.eval == NO_SCORE { 3000 } else { far(e.eval - c.alpha) })),
            ("rep_hist", heard),
            ("c_cut", child.cut.min(1 << 30) as i32),
            ("c_waste", if child.exit == 6 { c.nodes.saturating_sub(child.cut).min(1 << 30) as i32 } else { 0 }),
            ("c_short", child.short as i32),
            ("c_visits_same", (child.rec.gen_ == g && child.rec.iter == self.root_depth) as i32 * child.rec.visits),
            ("_at", self.nodes as i32),
            ("_key", (mix(c.pos.hash, c.mv) >> 34) as i32),
        ];
        for (_, x) in &more {
            let _ = write!(out, " {x}");
        }
        if !l.head {
            l.head = true;
            let _ = write!(l.text, "H {names}");
            for (n, _) in &more {
                let _ = write!(l.text, "{n} ");
            }
            l.text.push('\n');
        }
        // ----- The looks, each in a copy of its own -----
        let from = self.nodes;
        let (cap, sign) = (l.cap, if c.cut_node { 1 } else { 0 });
        let look = |w: &mut Worker, depth: i32| -w.search_in(c.next, -c.alpha - 1, -c.alpha, depth, c.ply + 1, sign == 0);
        let full = match split() {
            Err(fd) => {
                self.node_limit = from + cap;
                let v = look(self, c.full);
                tell(fd, &[far(v - c.alpha) as i64, (self.nodes - from) as i64, self.stopped as i64]);
            }
            Ok(x) => x,
        };
        let mut found = full[2] == 0 && full[0] > 0;
        // The same with the count of cutoffs below put back.
        let mut put = Vec::new();
        if l.put {
            put = match split() {
                Err(fd) => {
                    self.node_limit = from + cap;
                    self.stack[s + 2].cutoffs = c.below;
                    let v = look(self, c.full);
                    tell(fd, &[far(v - c.alpha) as i64, (self.nodes - from) as i64, self.stopped as i64]);
                }
                Ok(x) => x,
            };
            found |= put[2] == 0 && put[0] > 0;
        }
        if !found && !draw(l.keep) {
            return None;
        }
        let mut out = format!("S {id} {}{out}", l.rate[band] * if found { 1 } else { l.keep });
        let _ = write!(out, " | {} {} {}", full[0], full[1], full[2]);
        // Four plies deeper: whether it is true.
        out += " |";
        if found && (band > 0 || draw(3)) {
            match split() {
                Err(fd) => {
                    self.node_limit = from + 10 * cap;
                    let v = look(self, c.full + 4);
                    tell(fd, &[far(v - c.alpha) as i64, (self.nodes - from) as i64, self.stopped as i64]);
                }
                Ok(x) => {
                    let _ = write!(out, " {} {} {}", x[0], x[1], x[2]);
                }
            }
        }
        // Step by step instead of at once; and whether another reply than the first refutes too.
        out += " |";
        let extra = found && (band > 0 || draw(3)) || !found && draw(l.others);
        if extra {
            match split() {
                Err(fd) => {
                    self.node_limit = from + cap;
                    let mut v = Vec::new();
                    for d in c.d + 1..=c.full {
                        let x = look(self, d);
                        if self.stopped {
                            break;
                        }
                        v.extend([far(x - c.alpha) as i64, (self.nodes - from) as i64]);
                        if x > c.alpha {
                            break;
                        }
                    }
                    if v.is_empty() {
                        v.extend([-3000, cap as i64]);
                    }
                    tell(fd, &v);
                }
                Ok(x) => {
                    for x in x {
                        let _ = write!(out, " {x}");
                    }
                }
            }
        }
        out += " |";
        if extra && !reply.is_none() {
            match split() {
                Err(fd) => {
                    self.node_limit = from + cap;
                    let t = s + 1;
                    let ply = c.ply + 1;
                    self.stack[t].static_eval = if c.next.in_check() {
                        NO_SCORE
                    } else {
                        let raw = self.evaluate(c.next, ply);
                        self.adjusted(c.next, raw, self.correction(c.next, ply))
                    };
                    self.stack[t].former_pv = after.is_some_and(|e| e.pv);
                    self.stack[t].excluded = reply;
                    let v = look(self, ((c.full - 1) / 2).max(1));
                    tell(fd, &[far(v - c.alpha) as i64, (self.nodes - from) as i64]);
                }
                Ok(x) => {
                    let _ = write!(out, " {} {}", x[0], x[1]);
                }
            }
        }
        // The answer used, and the search goes on to its last node.
        out += " |";
        if l.control > 0 && band > 0 && (found || draw(l.control)) {
            match split() {
                Err(fd) => {
                    lab().copy = fd;
                    let v = look(self, c.full);
                    return Some(v);
                }
                Ok(x) => {
                    let mv = Move(x[0] as _);
                    let _ = write!(out, " {} {} {}", mv.to_uci(), x[1], x[2]);
                    if !l.root_moves.contains(&mv) {
                        l.root_moves.push(mv);
                    }
                }
            }
        }
        out += " |";
        for x in put {
            let _ = write!(out, " {x}");
        }
        l.text += &out;
        l.text.push('\n');
        l.open.push(Open { ply: c.ply, id, alpha: c.alpha });
        None
    }
}

/// deep FILE FROM TO STEP NODES HASH WARM RATES CONTROL OTHERS JUDGE KEEP PUT BROKEN SHORTENED REACH
/// FILE: a name and the boards of one side in a row, tab apart. RATES: one case in so many at 8-9, 10-12, 13+ plies.
/// CONTROL: one empty look in so many goes on to the root (0: none). OTHERS: one empty look in so many gets the other looks.
/// JUDGE: 0 none, else the board's judge has so many times the nodes.
pub fn run(a: &[String]) {
    use crate::uci::Engine;
    let n = |i: usize| a[i].parse::<u64>().unwrap();
    let text = std::fs::read_to_string(&a[0]).unwrap();
    let rates: Vec<u64> = a[7].split(',').map(|x| x.parse().unwrap()).collect();
    let (nodes, warm, judge) = (n(4), n(6) as usize, n(10));
    unsafe {
        LAB = Some(Box::new(Lab {
            on: false,
            copy: -1,
            seed: 0x9E37_79B9_7F4A_7C15 ^ n(1).wrapping_mul(0xD6E8_FEB8_6659_FD93),
            rate: [rates[0], rates[1], rates[2]],
            control: n(8),
            others: n(9),
            cap: 4 * nodes,
            gen_: 0,
            id: 0,
            guess: 0,
            moves: HashMap::new(),
            nodes: HashMap::new(),
            p: [NO_P; MAX_PLY + 8],
            open: Vec::new(),
            text: String::new(),
            names: "",
            head: false,
            events: [0; 3],
            root_moves: Vec::new(),
            keep: n(11),
            put: n(12) != 0,
            nodes_too: n(13),
            srate: a.get(14).map_or([0; 5], |x| {
                let v: Vec<u64> = x.split(',').map(|x| x.parse().unwrap()).collect();
                [v[0], v[1], v[2], v[3], v[4]]
            }),
            pend: Vec::new(),
            reach: a.get(15).map_or(0, |x| x.parse().unwrap()),
            roads: Vec::new(),
        }));
    }
    let _ = lab().on;
    let mut engine = Engine::new(n(5) as usize, 1);
    for line in text.lines().skip(n(1) as usize).take((n(2) - n(1)) as usize).step_by(n(3) as usize) {
        let mut parts = line.split('\t');
        let id = parts.next().unwrap();
        engine.new_game();
        let l = lab();
        l.moves.clear();
        l.nodes.clear();
        for (k, fen) in parts.enumerate() {
            engine.set_position(fen, &[]).unwrap();
            l.gen_ += 1;
            l.id = (l.gen_ as u64) * 1_000_000;
            l.events = [0; 3];
            l.root_moves.clear();
            // The tables of the counter are carried through the warm searches too.
            let (rate, srate, reach) = (l.rate, l.srate, l.reach);
            if k < warm {
                l.rate = [0; 3];
                l.srate = [0; 5];
                l.reach = 0;
            }
            l.guess = 0;
            unsafe { ON = true };
            let r = engine.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
            unsafe { ON = false };
            (l.rate, l.srate, l.reach) = (rate, srate, reach);
            l.open.clear();
            l.pend.clear();
            l.roads.clear();
            if k < warm {
                l.text.clear();
                l.head = false;
                continue;
            }
            print!("G {id} {k} {} {} {} {} {} {} {}\n{}", l.gen_, r.best.to_uci(), r.score, r.depth, l.events[0], l.events[1], l.events[2], l.text);
            l.text.clear();
            if judge > 0 {
                let go = |engine: &mut Engine, after: Option<Move>, nodes: u64| -> Vec<i64> {
                    match split() {
                        Err(fd) => {
                            let m = after.map(|m| m.to_uci());
                            engine.set_position(fen, &m.iter().map(|x| x.as_str()).collect::<Vec<_>>()).unwrap();
                            let mut pos = Position::from_fen(fen).unwrap();
                            if let Some(m) = after {
                                pos.make(m);
                            }
                            if pos.legal_moves().len == 0 {
                                tell(fd, &[0, if pos.in_check() { -30000 } else { 0 }, 0]);
                            }
                            let r = engine.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
                            tell(fd, &[r.best.0 as i64, r.score as i64, r.depth as i64]);
                        }
                        Ok(x) => x,
                    }
                };
                let b = go(&mut engine, None, judge * nodes);
                let best = Move(b[0] as _);
                let mut moves = vec![r.best];
                for m in l.root_moves.iter().copied().chain([best]) {
                    if !moves.contains(&m) {
                        moves.push(m);
                    }
                }
                print!("J {} {} {}", best.to_uci(), b[1], b[2]);
                if moves.len() > 1 {
                    for m in moves {
                        let v = go(&mut engine, Some(m), judge * nodes / 2);
                        print!(" {} {} {}", m.to_uci(), -v[1], v[2]);
                    }
                }
                println!();
            }
            use std::io::Write;
            std::io::stdout().flush().unwrap();
        }
    }
    println!("done");
}
