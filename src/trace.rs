//! Lab, never to be merged: why did a short search choose a wrong move?
use super::*;
use std::io::BufRead;

pub struct Lab {
    pub s: Vec<Box<Worker>>,
    pub j: Vec<Box<Worker>>,
}

pub struct Board {
    pub line: String,
    pub fen: String,
    pub moves: Vec<String>,
    pub played: String,
    pub rest: Vec<String>,
}

/// name-free form: fields joined by '|': fen | moves | played | rest...
pub fn boards(file: &str, first: usize, step: usize) -> Vec<Board> {
    let f = std::io::BufReader::new(std::fs::File::open(file).unwrap());
    f.lines()
        .map(|l| l.unwrap())
        .skip(first)
        .step_by(step)
        .map(|line| {
            let p: Vec<&str> = line.split('|').collect();
            Board {
                fen: p[0].into(),
                moves: p[1].split_whitespace().map(String::from).collect(),
                played: p[2].into(),
                rest: p[3..].iter().map(|s| s.to_string()).collect(),
                line: line.clone(),
            }
        })
        .collect()
}

pub fn at(b: &Board, plies: usize) -> (Position, Vec<u64>) {
    let mut pos = Position::read_fen(&b.fen, false).unwrap();
    let mut keys = Vec::new();
    for m in &b.moves[..plies] {
        let mv = pos.parse_move(m).unwrap();
        keys.push(pos.hash);
        pos.make(mv);
    }
    (pos, keys)
}

pub fn ask(w: &mut [Box<Worker>], pos: &Position, keys: &[u64], nodes: u64, depth: Option<i32>, only: &[Move]) -> SearchResult {
    w[0].sh.stop.store(false, Relaxed);
    w[0].keys = keys.to_vec();
    let limits = Limits { nodes: Some(nodes), depth, silent: true, searchmoves: only.to_vec(), ..Limits::default() };
    go(w, pos, &limits, |_| ())
}

pub fn forget(w: &mut [Box<Worker>]) {
    w[0].sh.tt.clear();
    clear(w);
}

pub const SHORT: u64 = 400_000;

/// The short search as in a game: the two own moves before with the same tables.
pub fn short(s: &mut [Box<Worker>], b: &Board, nodes: u64) -> SearchResult {
    forget(s);
    let n = b.moves.len();
    for back in [4, 2] {
        if n >= back {
            let (pos, keys) = at(b, n - back);
            ask(s, &pos, &keys, SHORT, None, &[]);
        }
    }
    let (pos, keys) = at(b, n);
    ask(s, &pos, &keys, nodes, None, &[])
}

pub fn find(args: &[String]) {
    let (first, step) = (args[1].parse().unwrap(), args[2].parse().unwrap());
    let control = args.get(3).is_some_and(|a| a == "control");
    let mut s = workers(&Shared::new(32, 1));
    let mut j = workers(&Shared::new(256, 1));
    for b in boards(&args[0], first, step) {
        let n = b.moves.len();
        let (pos, keys) = at(&b, n);
        let r = short(&mut s, &b, SHORT);
        let a = r.best;
        let game = b.rest.first().is_some_and(|x| x == "game");
        if !game && a.to_uci() != b.played || r.score.abs() > 350 {
            println!("no|other|{}|{}", a.to_uci(), r.score);
            continue;
        }
        forget(&mut j);
        if !control && b.rest[0] != "game" {
            // Judged before (hidden.epd): only once more, both moves alone.
            let good = pos.parse_move(&b.rest[0]).unwrap();
            let g = ask(&mut j, &pos, &keys, 3_000_000, None, &[good]);
            let q = ask(&mut j, &pos, &keys, 3_000_000, None, &[a]);
            let tag = if g.score - q.score >= 50 { "ok" } else { "no|end" };
            println!("{tag}|{}|{}|{}|{}|{}|{}|{}", b.fen, b.moves.join(" "), a.to_uci(), good.to_uci(), r.score, q.score, g.score);
            continue;
        }
        let f = ask(&mut j, &pos, &keys, if control { 3_000_000 } else { 1_600_000 }, None, &[]);
        if control {
            if f.best != a {
                println!("no|changed");
                continue;
            }
            let f = ask(&mut j, &pos, &keys, 4_000_000, None, &[]);
            if f.best != a || (f.score - r.score).abs() > 20 {
                println!("no|changed");
                continue;
            }
            println!("ok|{}|{}|{}|-|{}|{}|{}", b.fen, b.moves.join(" "), a.to_uci(), r.score, f.score, f.score);
            continue;
        }
        if f.best == a && f.score > r.score - 30 {
            println!("no|same");
            continue;
        }
        if f.best != a {
            let q = ask(&mut j, &pos, &keys, 1_000_000, None, &[a]);
            if f.score - q.score < 20 {
                println!("no|small|{}", f.score - q.score);
                continue;
            }
        }
        let f = ask(&mut j, &pos, &keys, 6_000_000, None, &[]);
        if f.best == a {
            println!("no|back");
            continue;
        }
        let q = ask(&mut j, &pos, &keys, 3_000_000, None, &[a]);
        let g = ask(&mut j, &pos, &keys, 3_000_000, None, &[f.best]);
        let lost = g.score - q.score;
        let tag = if lost >= 50 && q.score < 350 && g.score > -350 { "ok" } else { "no|end" };
        println!("{tag}|{}|{}|{}|{}|{}|{}|{}", b.fen, b.moves.join(" "), a.to_uci(), f.best.to_uci(), r.score, q.score, g.score);
    }
}

// ----- The record of a search -----

pub const DRAW: u8 = 1;
pub const TABLE: u8 = 2;
pub const NEAR: u8 = 3;
pub const PAT: u8 = 4;
pub const PAT_TABLE: u8 = 5;
pub const MOVE: u8 = 6;
pub const LOW: u8 = 7;
pub const RFP: u8 = 8;
pub const RFP_TABLE: u8 = 9;
pub const NULL: u8 = 10;
pub const PROB: u8 = 11;
pub const MULTI: u8 = 12;
pub const EMPTY: u8 = 13;
pub const EXACT: u8 = 14;
const WHY: [&str; 15] = [
    "none", "draw", "table", "near", "pat", "pat-table", "move", "low", "rfp", "rfp-table", "null", "probcut", "multi", "empty", "exact",
];

pub const M_LOOKED: u8 = 0;
pub const M_COUNT: u8 = 1;
pub const M_FUT: u8 = 2;
pub const M_HIST: u8 = 3;
pub const M_HANG: u8 = 4;
pub const M_SEEQ: u8 = 5;
pub const M_CFUT: u8 = 6;
pub const M_SEEN: u8 = 7;
pub const M_QFUT: u8 = 8;
pub const M_QCOUNT: u8 = 9;
pub const M_QSEE: u8 = 10;
pub const M_EVASION: u8 = 11;
const WHAT: [&str; 12] =
    ["looked", "count", "futility", "history", "hanging", "see-quiet", "cfut", "see-noisy", "q-fut", "q-count", "q-see", "q-evasion"];

pub const K_NULL: u8 = 1;
pub const K_PROB: u8 = 2;
pub const K_EXCLUDED: u8 = 3;
pub const K_MUST: u8 = 4;

pub const C_BACK: u8 = 1;
pub const C_HURT: u8 = 2;
pub const C_CALM: u8 = 4;
pub const C_BLIND: u8 = 8;

#[derive(Clone, Copy, Default, Debug)]
pub struct Nd {
    pub ply: u16,
    pub asked: i16,
    pub depth: i16,
    pub alpha: i16,
    pub beta: i16,
    pub score: i16,
    pub eval: i16,
    pub sharp: i16,
    pub extension: i16,
    pub why: u8,
    pub kind: u8,
    pub skip: u8,
    pub change: u8,
    pub cut: bool,
    pub stopped: bool,
    pub ev: u32,
    /// The child that ended it, or the store that a table answer came from.
    pub via: u32,
    pub key: u64,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Ev {
    pub prev: u32,
    pub child: u32,
    pub mv: u16,
    pub score: i16,
    pub what: u8,
    pub seen: u8,
    pub look: i8,
    pub full: i8,
    pub second: bool,
    pub spared: i32,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct St {
    pub key: u64,
    pub node: u32,
    pub prev: u32,
    pub score: i16,
    pub depth: i16,
    pub bound: u8,
}

#[derive(Default)]
pub struct Rec {
    pub on: bool,
    pub cur: u32,
    pub last: u32,
    pub kind: u8,
    pub nodes: Vec<Nd>,
    pub evs: Vec<Ev>,
    pub stores: Vec<St>,
    pub by_key: std::collections::HashMap<u64, u32>,
    /// Number of nodes before the last search began.
    pub begin: u32,
}

impl Rec {
    pub fn reset(&mut self) {
        self.nodes.clear();
        self.evs.clear();
        self.stores.clear();
        self.by_key.clear();
        self.nodes.push(Nd::default());
        self.evs.push(Ev::default());
        self.stores.push(St::default());
        (self.cur, self.last, self.kind, self.begin) = (0, 0, 0, 0);
    }
    fn me(&mut self) -> &mut Nd {
        &mut self.nodes[self.cur as usize]
    }
    pub fn why(&mut self, w: u8) {
        if self.on {
            self.me().why = w;
        }
    }
    pub fn via(&mut self, w: u8, child: u32) {
        if self.on {
            self.me().why = w;
            self.me().via = child;
        }
    }
    pub fn skip(&mut self, w: u8) {
        if self.on {
            self.me().skip = w;
        }
    }
    pub fn change(&mut self, c: u8) {
        if self.on {
            self.me().change |= c;
        }
    }
    pub fn stands(&mut self, eval: i32, sharp: i32) {
        if self.on {
            self.me().eval = eval as i16;
            self.me().sharp = sharp as i16;
        }
    }
    pub fn depth(&mut self, depth: i32, extension: i32) {
        if self.on {
            self.me().depth = depth as i16;
            self.me().extension = extension as i16;
        }
    }
    fn event(&mut self, mut e: Ev) {
        e.prev = self.me().ev;
        self.evs.push(e);
        self.me().ev = self.evs.len() as u32 - 1;
    }
    pub fn left(&mut self, mv: Move, what: u8, seen: usize, reach: i32) {
        if self.on {
            self.event(Ev { mv: mv.0, what, seen: seen.min(255) as u8, look: plies(reach).clamp(0, 127) as i8, ..Ev::default() });
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn done(&mut self, mv: Move, seen: usize, look: i32, full: i32, spared: i32, second: bool, score: i32) {
        if self.on {
            let child = self.last;
            self.event(Ev {
                mv: mv.0,
                what: M_LOOKED,
                seen: seen.min(255) as u8,
                look: look.clamp(0, 127) as i8,
                full: full.clamp(0, 127) as i8,
                second,
                spared,
                score: score as i16,
                child,
                ..Ev::default()
            });
        }
    }
    pub fn table(&mut self, key: u64, e: &TTEntry, w: u8) {
        if self.on {
            let mut i = self.by_key.get(&key).copied().unwrap_or(0);
            while i != 0 {
                let st = &self.stores[i as usize];
                if st.depth as i32 == e.depth && st.bound == e.bound && (st.score as i32 == e.score || e.score.abs() >= MATE_IN_MAX) {
                    break;
                }
                i = st.prev;
            }
            self.me().why = w;
            self.me().via = i;
        }
    }
}

impl Worker {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn put(&mut self, key: u64, mv: Move, score: i32, raw: i32, depth: i32, bound: u8, pv: bool, ply: usize) {
        self.sh.tt.store(key, mv, score, raw, depth, bound, pv, ply);
        if self.rec.on && bound != crate::tt::BOUND_NONE {
            let prev = self.rec.by_key.get(&key).copied().unwrap_or(0);
            self.rec.stores.push(St { key, node: self.rec.cur, prev, score: score as i16, depth: (depth & 127) as i16, bound });
            let i = self.rec.stores.len() as u32 - 1;
            self.rec.by_key.insert(key, i);
        }
    }

    fn open(&mut self, pos: &Position, alpha: i32, beta: i32, depth: i32, ply: usize, cut: bool) -> u32 {
        let kind = std::mem::take(&mut self.rec.kind);
        let d = depth.max(0) as i16;
        self.rec.nodes.push(Nd {
            ply: ply as u16,
            asked: d,
            depth: d,
            alpha: alpha as i16,
            beta: beta as i16,
            cut,
            kind,
            key: pos.hash,
            ..Nd::default()
        });
        std::mem::replace(&mut self.rec.cur, self.rec.nodes.len() as u32 - 1)
    }

    fn close(&mut self, before: u32, score: i32) -> i32 {
        let me = self.rec.cur;
        let n = &mut self.rec.nodes[me as usize];
        n.score = score as i16;
        n.stopped = self.stopped;
        (self.rec.cur, self.rec.last) = (before, me);
        score
    }

    pub(super) fn qsearch(&mut self, pos: &Position, alpha: i32, beta: i32, ply: usize) -> i32 {
        if !self.rec.on {
            return self.qsearch_in(pos, alpha, beta, ply);
        }
        let before = self.open(pos, alpha, beta, 0, ply, false);
        let v = self.qsearch_in(pos, alpha, beta, ply);
        self.close(before, v)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn search(&mut self, pos: &Position, alpha: i32, beta: i32, depth: i32, ply: usize, cut: bool) -> i32 {
        if depth <= 0 {
            return self.qsearch(pos, alpha, beta, ply);
        }
        if !self.rec.on {
            return self.search_in(pos, alpha, beta, depth, ply, cut);
        }
        let before = self.open(pos, alpha, beta, depth, ply, cut);
        let v = self.search_in(pos, alpha, beta, depth, ply, cut);
        self.close(before, v)
    }
}

// ----- Following a wrong claim down -----

#[derive(Clone, Copy)]
struct Step {
    pos: Position,
    /// NONE: a pass.
    mv: Move,
    seen: i32,
}

struct Tables {
    tt: (Vec<u64>, u8),
    hist: Vec<u8>,
}

/// Nodes a question of the kind "and if the rule had not acted?" may take.
const WHATIF: u64 = 400_000;

struct Walk<'a> {
    s: &'a mut Vec<Box<Worker>>,
    j: &'a mut Vec<Box<Worker>>,
    root: Position,
    keys: Vec<u64>,
    saved: &'a Tables,
    path: Vec<Step>,
    control: bool,
    out: String,
    iter: i32,
}

fn hist_bytes(w: &Worker) -> &[u8] {
    unsafe { std::slice::from_raw_parts((&*w.hist as *const Histories).cast(), std::mem::size_of::<Histories>()) }
}

fn save(w: &Worker) -> Tables {
    Tables { tt: w.sh.tt.save(), hist: hist_bytes(w).to_vec() }
}

fn load(w: &mut Worker, t: &Tables) {
    w.sh.tt.load(&t.tt);
    unsafe { std::ptr::copy_nonoverlapping(t.hist.as_ptr(), (&mut *w.hist as *mut Histories).cast(), t.hist.len()) };
}

impl Walk<'_> {
    fn here(&self) -> Position {
        match self.path.last() {
            None => self.root,
            Some(st) => {
                let mut p = st.pos;
                if st.mv.is_none() { p.make_null() } else { p.make(st.mv) }
                p
            }
        }
    }

    fn judge(&mut self, depth: i32, cap: u64, only: &[Move]) -> (i32, Move, i32) {
        let pos = self.here();
        if pos.legal_moves().len == 0 {
            return (if pos.in_check() { -MATE } else { 0 }, Move::NONE, 0);
        }
        let mut keys = self.keys.clone();
        for st in &self.path {
            if st.mv.is_none() { keys.clear() } else { keys.push(st.pos.hash) }
        }
        let r = ask(self.j, &pos, &keys, cap, Some(depth), only);
        (r.score, r.best, r.depth)
    }

    /// Bring the short searcher to the end of the path, with its tables as they
    /// were when the search ended. Answers the position.
    fn enter(&mut self) -> Position {
        load(&mut self.s[0], self.saved);
        let w = &mut self.s[0];
        w.rec.on = false;
        w.sh.stop.store(false, Relaxed);
        w.stopped = false;
        w.nodes = 0;
        w.node_limit = WHATIF;
        w.hard_ms = u64::MAX;
        w.stack = [EMPTY_STACK; MAX_PLY + SS + 4];
        w.null_floor = 0;
        w.keys = self.keys.clone();
        w.root_depth = self.iter;
        if let Some(net) = w.net {
            w.nnue.reset(net, &self.root);
        }
        let mut pos = self.root;
        for (ply, st) in self.path.iter().enumerate() {
            if !pos.in_check() {
                let raw = w.evaluate(&pos, ply);
                let c = w.correction(&pos, ply);
                w.stack[ply + SS].static_eval = w.adjusted(&pos, raw, c);
            }
            w.keys.push(pos.hash);
            let mut next = pos;
            if st.mv.is_none() {
                next.make_null();
                w.nnue.push_null(ply + 1);
                w.stack[ply + SS].mv = Move::NONE;
                w.stack[ply + SS].cont = CONT_NONE;
                w.null_floor = w.keys.len();
            } else {
                let at = w.lookup(&pos, ply);
                w.stack[ply + SS].threats = at.danger.by_any;
                w.stack[ply + SS].pawns = at.pawns;
                w.play(&pos, &mut next, st.mv, ply);
                w.stack[ply + SS].number = st.seen;
            }
            pos = next;
        }
        pos
    }

    /// Would the node at the end of the path say yes to `alpha` + 1? None: the
    /// question took too long.
    fn asks(&mut self, alpha: i32, depth: i32, cut: bool, ban: bool) -> (Option<i32>, u64) {
        let pos = self.enter();
        let ply = self.path.len();
        let w = &mut self.s[0];
        w.ban = if ban { ply as i32 } else { -1 };
        let v = w.search(&pos, alpha, alpha + 1, depth, ply, cut);
        w.ban = -1;
        (if w.stopped { None } else { Some(v) }, w.nodes)
    }

    /// The move `e` of node `n` had less than the node's full depth without being a late one:
    /// by the test against the others, because the evaluation is high, or as a second look.
    /// Would the full depth change what it answered? (The path ends with the move.)
    fn shortened(&mut self, n: &Nd, e: &Ev, line: i32) -> String {
        let child = self.s[0].rec.nodes[e.child as usize];
        let want = n.depth as i32 - 1;
        let had = child.asked as i32;
        if had >= want || n.asked == 0 || e.child == 0 || n.why == PROB {
            return String::new();
        }
        let by = if e.look < e.full && !e.second { "late" } else if e.second && e.seen > 1 { "second" } else if n.extension < 0 { "test" } else { "lead" };
        let (v, spent) = self.asks(-line - 1, want, !n.cut, false);
        format!(",\"by\":\"{by}\",\"had\":{had},\"want\":{want},\"atw\":{},\"nw\":{spent}", v.map_or(-1, |v| (-v > line) as i32))
    }

    /// The same node one and three plies deeper: is the answer still above
    /// `line`? 1 yes, 0 no, -1 took too long, -2 not asked; and the nodes.
    fn deeper(&mut self, n: &Nd, line: i32) -> String {
        let mut t = [(-2, 0u64); 3];
        if n.asked > 0 {
            for (i, k) in [0, 1, 3].into_iter().enumerate() {
                let (v, spent) = self.asks(line, n.asked as i32 + k, n.cut, false);
                t[i] = (v.map_or(-1, |v| (v > line) as i32), spent);
                if v.is_none() {
                    break;
                }
            }
        }
        format!("\"p0\":{},\"p1\":{},\"p3\":{},\"m0\":{},\"m1\":{},\"m3\":{}", t[0].0, t[1].0, t[2].0, t[0].1, t[1].1, t[2].1)
    }

    fn event(&self, node: u32, mv: Move) -> Option<Ev> {
        let rec = &self.s[0].rec;
        let mut i = rec.nodes[node as usize].ev;
        while i != 0 {
            let e = rec.evs[i as usize];
            if e.mv == mv.0 {
                return Some(e);
            }
            i = e.prev;
        }
        None
    }

    /// The move that made the node's score.
    fn maker(&self, node: u32) -> Option<Ev> {
        let rec = &self.s[0].rec;
        let n = rec.nodes[node as usize];
        let mut i = n.ev;
        let mut best: Option<Ev> = None;
        while i != 0 {
            let e = rec.evs[i as usize];
            if e.what == M_LOOKED && best.is_none_or(|b| e.score > b.score) {
                best = Some(e);
            }
            i = e.prev;
        }
        best
    }

    fn say(&mut self, t: String) {
        if !self.out.is_empty() {
            self.out.push(',');
        }
        self.out.push_str(&t);
    }

    /// The side to move at `node` was said to have no more than so much; the
    /// judge knows better. Which of its moves shows it, and why was it not seen?
    fn refuter(&mut self, node: u32, given: Option<(i32, Move)>, mut cap: u64) -> &'static str {
        let mut node = node;
        let mut hops = 0;
        let mut known = given;
        loop {
            let n = self.s[0].rec.nodes[node as usize];
            if self.path.len() > 60 {
                return "long";
            }
            let pv = n.beta as i32 - n.alpha as i32 > 1;
            let claim = if pv { n.score as i32 } else { (n.score as i32).max(n.alpha as i32) };
            let (truth, mut best, jd) = match known.take() {
                Some((t, m)) => (t, m, 99),
                None => self.judge(n.depth as i32 + 8, cap, &[]),
            };
            let gap = truth - claim;
            let from = |k: &str, v: String| format!("\"{k}\":{v}");
            let head = format!(
                "\"role\":\"R\",\"ply\":{},\"d0\":{},\"d\":{},\"kind\":{},\"cut\":{},\"pv\":{},\"chg\":{},\"why\":\"{}\",\"claim\":{claim},\"truth\":{truth},\"jd\":{jd},\"fen\":\"{}\",\"eval\":{},\"alpha\":{},\"men\":{}",
                n.ply, n.asked, n.depth, n.kind, n.cut, pv, n.change, WHY[n.why as usize], self.here().fen(), n.eval, n.alpha, self.here().occ().count_ones()
            );
            if gap < 12 && !self.control {
                self.say(format!("{{{head}}}"));
                return "agrees";
            }
            let line = if pv { claim } else { n.alpha as i32 };
            let head = format!("{head},{}", self.deeper(&n, line));
            match n.why {
                TABLE | NEAR => {
                    let st = self.s[0].rec.stores[n.via as usize];
                    let (v, spent) = self.asks(line, n.asked as i32, n.cut, true);
                    let fresh = v.map_or(-1, |v| (v > line) as i32);
                    let old = (st.node < self.s[0].rec.begin) as i32;
                    self.say(format!("{{{head},{},{},{},{}}}", from("td", st.depth.to_string()), from("fresh", fresh.to_string()), from("fn", spent.to_string()), from("old", old.to_string())));
                    if n.via == 0 || st.node == 0 {
                        return "table-lost";
                    }
                    let w = self.s[0].rec.nodes[st.node as usize];
                    if w.key != n.key || hops > 8 {
                        return "table-lost";
                    }
                    hops += 1;
                    known = Some((truth, best));
                    if w.why == NULL || w.why == TABLE && st.node == node {
                        return "table-lost";
                    }
                    node = st.node;
                    continue;
                }
                DRAW | EMPTY | 0 => {
                    self.say(format!("{{{head}}}"));
                    return "draw";
                }
                MOVE | EXACT if self.control => best = self.maker(node).map_or(best, |e| Move(e.mv)),
                PAT | PAT_TABLE | RFP | RFP_TABLE | NULL | PROB | MULTI => {
                    self.say(format!("{{{head}}}"));
                    return "strong";
                }
                _ => {}
            }
            if best.is_none() {
                self.say(format!("{{{head}}}"));
                return "mate";
            }
            let pos = self.here();
            let mut see = 0;
            for v in [-900, -500, -300, -200, -100, 0, 100] {
                if pos.see_ge(best, v) {
                    see = v;
                }
            }
            let mut after = pos;
            after.make(best);
            let facts = format!("\"mv\":\"{}\",\"noisy\":{},\"see\":{see},\"chk\":{}", best.to_uci(), best.is_noisy(), after.in_check());
            let ev = self.event(node, best);
            let e = ev.unwrap_or(Ev { what: if n.asked == 0 && n.skip == 0 { M_EVASION + 1 } else { n.skip }, seen: 255, ..Ev::default() });
            self.path.push(Step { pos, mv: best, seen: e.seen as i32 });
            if e.what != M_LOOKED || ev.is_none() {
                // Left out. Would a look have shown it: as shallow as the rule
                // thought, as the move's number asks, or at the full depth?
                let mut t = [(-2, 0u64); 2];
                if n.asked > 0 {
                    let full = (n.depth as i32 - 1).max(0);
                    for (i, d) in [e.look as i32, full].into_iter().enumerate() {
                        let (v, spent) = self.asks(-line - 1, d, true, false);
                        t[i] = (v.map_or(-1, |v| (-v > line) as i32), spent);
                    }
                }
                let what = if e.what as usize >= WHAT.len() { "q-quiet" } else { WHAT[e.what as usize] };
                self.say(format!("{{{head},{facts},\"what\":\"{what}\",\"seen\":{},\"look\":{},\"atlook\":{},\"atfull\":{},\"n1\":{},\"n2\":{}}}", e.seen, e.look, t[0].0, t[1].0, t[0].1, t[1].1));
                return "left-out";
            }
            // Looked at. Reduced and never again: would the full depth have shown it?
            let short = !e.second && e.look < e.full;
            let mut t = (-2, 0);
            // Its place among the reduced looks by what they answered.
            let (mut better, mut equal, mut all) = (0, 0, 0);
            let mut i = n.ev;
            while i != 0 {
                let o = self.s[0].rec.evs[i as usize];
                if o.what == M_LOOKED && !o.second && o.look < o.full && o.mv != e.mv {
                    all += 1;
                    better += (o.score > e.score) as i32;
                    equal += (o.score == e.score) as i32;
                }
                i = o.prev;
            }
            if short {
                let (v, spent) = self.asks(-line - 1, e.full as i32, !n.cut, false);
                t = (v.map_or(-1, |v| (-v > line) as i32), spent);
            }
            let sh = if short { String::new() } else { self.shortened(&n, &e, line) };
            self.say(format!("{{{head},{facts}{sh},\"what\":\"{}\",\"seen\":{},\"look\":{},\"full\":{},\"spared\":{},\"ext\":{},\"second\":{},\"escore\":{},\"atfull\":{},\"n2\":{},\"better\":{better},\"equal\":{equal},\"all\":{all}}}",
                if short { "reduced" } else { "full" }, e.seen, e.look, e.full, e.spared, n.extension, e.second, e.score, t.0, t.1));
            cap = (cap * 3 / 4).max(100_000);
            return self.defender(e.child, cap);
        }
    }

    /// The side to move at `node` was said to hold; the judge says it does not.
    fn defender(&mut self, node: u32, cap: u64) -> &'static str {
        let mut node = node;
        let mut hops = 0;
        loop {
            let n = self.s[0].rec.nodes[node as usize];
            let line = n.beta as i32 - 1;
            let pv = n.beta as i32 - n.alpha as i32 > 1;
            let line = if pv { n.score as i32 - 1 } else { line };
            // Without any way to leave early at this node.
            let leaves = matches!(n.why, TABLE | NEAR | RFP | RFP_TABLE | NULL | PROB | MULTI) && n.asked > 0;
            let (mut stays, mut spent) = (-2, 0);
            if leaves {
                let (v, s) = self.asks(line, n.asked as i32, n.cut, true);
                (stays, spent) = (v.map_or(-1, |v| (v > line) as i32), s);
            }
            let st = if matches!(n.why, TABLE | NEAR) { self.s[0].rec.stores[n.via as usize] } else { St::default() };
            let head = format!(
                "\"role\":\"D\",\"ply\":{},\"d0\":{},\"d\":{},\"kind\":{},\"cut\":{},\"pv\":{},\"chg\":{},\"why\":\"{}\",\"claim\":{},\"beta\":{},\"fen\":\"{}\",\"eval\":{},\"sharp\":{},\"stays\":{stays},\"fn\":{spent},\"td\":{},\"old\":{},\"men\":{}",
                n.ply, n.asked, n.depth, n.kind, n.cut, pv, n.change, WHY[n.why as usize], n.score, n.beta, self.here().fen(), n.eval, n.sharp, st.depth, (st.node < self.s[0].rec.begin) as i32, self.here().occ().count_ones()
            );
            let head = format!("{head},{}", self.deeper(&n, line));
            match n.why {
                TABLE | NEAR => {
                    self.say(format!("{{{head}}}"));
                    let w = self.s[0].rec.nodes[st.node as usize];
                    if n.via == 0 || st.node == 0 || st.node == node || w.key != n.key || hops > 8 {
                        return "table-lost";
                    }
                    hops += 1;
                    node = st.node;
                }
                NULL => {
                    self.say(format!("{{{head}}}"));
                    let pos = self.here();
                    self.path.push(Step { pos, mv: Move::NONE, seen: 0 });
                    let end = self.refuter(n.via, None, cap);
                    return if end == "agrees" && self.out.matches("role").count() > 0 && self.last_is_first_after_pass() { "pass" } else { end };
                }
                MULTI => {
                    self.say(format!("{{{head}}}"));
                    node = n.via;
                }
                MOVE | EXACT | PROB => {
                    let e = if n.why == PROB { self.s[0].rec.evs[n.ev as usize] } else { self.maker(node).unwrap_or_default() };
                    let mv = Move(e.mv);
                    if mv.is_none() {
                        self.say(format!("{{{head}}}"));
                        return "none";
                    }
                    let pos = self.here();
                    self.path.push(Step { pos, mv, seen: e.seen as i32 });
                    let sh = self.shortened(&n, &e, line);
                    self.say(format!("{{{head},\"mv\":\"{}\"{sh},\"noisy\":{},\"seen\":{},\"look\":{},\"full\":{},\"ext\":{}}}", mv.to_uci(), mv.is_noisy(), e.seen, e.look, e.full, n.extension));
                    return self.refuter(e.child, None, cap);
                }
                PAT => {
                    self.say(format!("{{{head}}}"));
                    return "pat";
                }
                PAT_TABLE => {
                    self.say(format!("{{{head}}}"));
                    return "pat-table";
                }
                RFP | RFP_TABLE => {
                    self.say(format!("{{{head}}}"));
                    return "rfp";
                }
                DRAW => {
                    self.say(format!("{{{head}}}"));
                    return "draw";
                }
                _ => {
                    self.say(format!("{{{head}}}"));
                    return "low";
                }
            }
        }
    }

    fn last_is_first_after_pass(&self) -> bool {
        self.path.last().is_some_and(|s| s.mv.is_none())
    }
}

/// fen | moves | A | B or - | short | value of A | value of B
pub fn trace(args: &[String]) {
    let (first, step) = (args[1].parse().unwrap(), args[2].parse().unwrap());
    let mut s = workers(&Shared::new(32, 1));
    let mut j = workers(&Shared::new(256, 1));
    for (id, b) in boards(&args[0], first, step).into_iter().enumerate() {
        let id = first + id * step;
        let control = b.rest[0] == "-";
        let n = b.moves.len();
        let (pos, keys) = at(&b, n);
        // Twice and four times the nodes, from the same tables.
        let mut more = Vec::new();
        if !control {
            for k in [2] {
                let r = short(&mut s, &b, k * SHORT);
                more.push(format!("[\"{}\",{},{}]", r.best.to_uci(), r.score, r.depth));
            }
        }
        // The short search once more, written down.
        s[0].rec.reset();
        forget(&mut s);
        s[0].rec.on = true;
        for back in [4, 2] {
            if n >= back {
                let (p, k) = at(&b, n - back);
                ask(&mut s, &p, &k, SHORT, None, &[]);
            }
        }
        s[0].rec.begin = s[0].rec.nodes.len() as u32;
        let r = ask(&mut s, &pos, &keys, SHORT, None, &[]);
        s[0].rec.on = false;
        s[0].stopped = false;
        let a = pos.parse_move(&b.played).unwrap();
        if r.best != a {
            println!("{{\"id\":{id},\"end\":\"other move\"}}");
            continue;
        }
        let saved = save(&s[0]);
        forget(&mut j);
        let warm = ask(&mut j, &pos, &keys, 3_000_000, None, &[]);
        let says = r.score;
        let (va, vb, other);
        if control {
            let rest: Vec<Move> = pos.legal_moves().as_slice().iter().copied().filter(|m| *m != a).collect();
            if rest.is_empty() {
                continue;
            }
            let second = ask(&mut j, &pos, &keys, 2_000_000, None, &rest);
            (va, vb, other) = (warm.score, second.score, second.best);
        } else {
            (va, vb, other) = (b.rest[2].parse().unwrap(), b.rest[3].parse().unwrap(), pos.parse_move(&b.rest[0]).unwrap());
        }
        for over in [true, false] {
            let part = if over { says - va } else { vb - says };
            if part < 20 && !control {
                continue;
            }
            // The last time the root asked about this move and was answered.
            let mv = if over { a } else { other };
            let rec = &s[0].rec;
            let mut found = None;
            for i in (rec.begin as usize..rec.nodes.len()).rev() {
                let nd = &rec.nodes[i];
                if nd.ply != 0 || nd.kind != 0 {
                    continue;
                }
                let mut e = nd.ev;
                while e != 0 {
                    let ev = rec.evs[e as usize];
                    // (Over: an answer that let it be the best move.)
                    if ev.mv == mv.0 && ev.what == M_LOOKED && !rec.nodes[ev.child as usize].stopped && (!over || ev.score > nd.alpha) {
                        found = Some((i as u32, ev, *nd));
                        break;
                    }
                    e = ev.prev;
                }
                if found.is_some() {
                    break;
                }
            }
            let Some((_, e, nd)) = found else {
                println!("{{\"id\":{id},\"end\":\"not found\",\"over\":{over}}}");
                continue;
            };
            let mut w = Walk { s: &mut s, j: &mut j, root: pos, keys: keys.clone(), saved: &saved, path: Vec::new(), control, out: String::new(), iter: nd.depth as i32 };
            // At the root: was B reduced, and would the full depth have shown it?
            let short_look = !e.second && e.look < e.full;
            let mut t = (-2, 0);
            w.path.push(Step { pos, mv, seen: e.seen as i32 });
            if !over && short_look {
                let (v, spent) = w.asks(-(says + 1), e.full as i32, true, false);
                t = (v.map_or(-1, |v| (-v > says) as i32), spent);
            }
            w.say(format!("{{\"role\":\"{}\",\"ply\":0,\"d0\":{},\"d\":{},\"mv\":\"{}\",\"seen\":{},\"look\":{},\"full\":{},\"spared\":{},\"second\":{},\"escore\":{},\"what\":\"{}\",\"atfull\":{},\"n2\":{}}}",
                if over { "D" } else { "R" }, nd.asked, nd.depth, mv.to_uci(), e.seen, e.look, e.full, e.spared, e.second, e.score, if short_look { "reduced" } else { "full" }, t.0, t.1));
            let end = if over { w.refuter(e.child, None, 1_500_000) } else { w.defender(e.child, 1_500_000) };
            let out = std::mem::take(&mut w.out);
            println!("{{\"id\":{id},\"control\":{control},\"over\":{over},\"depth\":{},\"says\":{says},\"va\":{va},\"vb\":{vb},\"part\":{part},\"more\":[{}],\"a\":\"{}\",\"b\":\"{}\",\"end\":\"{end}\",\"steps\":[{out}]}}", r.depth, more.join(","), a.to_uci(), other.to_uci());
        }
    }
}

/// Along the short search's own main line: what does a small search with the
/// same tables say of each position there, and what does the judge say?
pub fn line(args: &[String]) {
    let (first, step) = (args[1].parse().unwrap(), args[2].parse().unwrap());
    let mut s = workers(&Shared::new(32, 1));
    let mut j = workers(&Shared::new(256, 1));
    for (id, b) in boards(&args[0], first, step).into_iter().enumerate() {
        let id = first + id * step;
        let n = b.moves.len();
        let (pos, keys) = at(&b, n);
        let r = short(&mut s, &b, SHORT);
        if r.best.to_uci() != b.played {
            continue;
        }
        let pv = s[0].root_pv.clone();
        let saved = save(&s[0]);
        forget(&mut j);
        ask(&mut j, &pos, &keys, 2_000_000, None, &[]);
        let (mut p, mut k) = (pos, keys);
        let mut out = Vec::new();
        for (i, mv) in pv.iter().enumerate() {
            k.push(p.hash);
            p.make(*mv);
            if p.legal_moves().len == 0 {
                break;
            }
            let sign = if i & 1 == 0 { -1 } else { 1 };
            let mut v = Vec::new();
            for nodes in [2_000, 8_000, 32_000] {
                load(&mut s[0], &saved);
                v.push((sign * ask(&mut s, &p, &k, nodes, None, &[]).score).to_string());
            }
            v.push((sign * ask(&mut j, &p, &k, 400_000, None, &[]).score).to_string());
            out.push(format!("[{}]", v.join(",")));
        }
        println!("{{\"id\":{id},\"control\":{},\"says\":{},\"va\":{},\"vb\":{},\"depth\":{},\"line\":[{}]}}", b.rest[0] == "-", r.score, b.rest[2], b.rest[3], r.depth, out.join(","));
    }
}

/// The passes at the root: how a short search ends, and when it would have
/// changed its mind.
pub fn roots(args: &[String]) {
    let (first, step) = (args[1].parse().unwrap(), args[2].parse().unwrap());
    let long: u64 = args.get(3).map_or(3 * SHORT, |x| x.parse().unwrap());
    let mut s = workers(&Shared::new(32, 1));
    for (id, b) in boards(&args[0], first, step).into_iter().enumerate() {
        let id = first + id * step;
        s[0].rec.reset();
        s[0].rec.on = false;
        s[0].passes.clear();
        let r = short(&mut s, &b, long);
        let p: Vec<String> = s[0]
            .passes
            .iter()
            .filter(|p| p.nodes > 20_000)
            .map(|p| format!("[{},{},{},{},{},\"{}\",{},\"{}\"]", p.depth, p.alpha, p.beta, p.score, p.nodes, p.best.to_uci(), p.stopped, p.first.to_uci()))
            .collect();
        println!("{{\"id\":{id},\"best\":\"{}\",\"score\":{},\"depth\":{},\"rest\":\"{}\",\"passes\":[{}]}}", r.best.to_uci(), r.score, r.depth, b.rest.join("|"), p.join(","));
    }
}

pub struct Pass {
    pub depth: i32,
    pub alpha: i32,
    pub beta: i32,
    pub score: i32,
    pub nodes: u64,
    pub best: Move,
    pub first: Move,
    pub stopped: bool,
}

fn san_line(pos: &Position, line: &[Move], n: usize) -> String {
    let mut p = *pos;
    let mut o = Vec::new();
    for m in line.iter().take(n) {
        let c = b" NBRQK"[type_of(p.piece_on(m.from()))] as char;
        let x = if m.is_noisy() { "x" } else { "" };
        let mut q = p;
        q.make(*m);
        o.push(format!("{}{}{}{}", if c == ' ' { square_name(m.from()) } else { c.to_string() }, x, square_name(m.to()), if q.in_check() { "+" } else { "" }));
        p = q;
    }
    o.join(" ")
}

/// For the eye: what the short search believed, and what is so.
pub fn show(args: &[String]) {
    let (first, step) = (args[1].parse().unwrap(), args[2].parse().unwrap());
    let mut s = workers(&Shared::new(32, 1));
    let mut j = workers(&Shared::new(256, 1));
    for (id, b) in boards(&args[0], first, step).into_iter().enumerate() {
        let n = b.moves.len();
        let (pos, keys) = at(&b, n);
        let r = short(&mut s, &b, SHORT);
        println!("\n#{} {} men {}\n  short {} {} d{}: {}", first + id * step, pos.fen(), pos.occ().count_ones(), r.best.to_uci(), r.score, r.depth, san_line(&pos, &s[0].root_pv, 14));
        let last: Vec<String> = s[0].passes.iter().rev().take(5).rev().map(|p| format!("d{} [{},{}] {} {} @{}k{}", p.depth, p.alpha, p.beta, p.score, p.best.to_uci(), p.nodes / 1000, if p.stopped { " cut" } else { "" })).collect();
        println!("  passes: {}", last.join(" | "));
        forget(&mut j);
        for m in [&b.played, &b.rest[0]] {
            let Some(mv) = pos.parse_move(m) else { continue };
            let q = ask(&mut j, &pos, &keys, 3_000_000, None, &[mv]);
            println!("  {} {}: {}", m, q.score, san_line(&pos, &j[0].root_pv, 14));
        }
        // When does the short search change its mind if it may go on?
        let long = short(&mut s, &b, 10 * SHORT);
        let mut t = String::new();
        let mut was = Move::NONE;
        for p in s[0].passes.iter().filter(|p| p.nodes > 30_000 && p.score > p.alpha) {
            if p.best != was {
                t += &format!("{}@{}k({}) ", p.best.to_uci(), p.nodes / 1000, p.score);
                was = p.best;
            }
        }
        println!("  minds: {t}-> {} {}", long.best.to_uci(), long.score);
    }
}

/// One board after another: what the short search answers with a rule on, at which cost.
/// args: file first step name=value ...
pub fn rule(args: &[String]) {
    let (first, step) = (args[1].parse().unwrap(), args[2].parse().unwrap());
    let mut nodes = SHORT;
    let mut depth = None;
    for a in &args[3..] {
        let (k, v) = a.split_once('=').unwrap();
        match k {
            "nodes" => nodes = v.parse().unwrap(),
            "depth" => depth = Some(v.parse::<i32>().unwrap()),
            #[cfg(feature = "tune")]
            _ => assert!(crate::params::set(k, v.parse().unwrap()), "{k}"),
            #[cfg(not(feature = "tune"))]
            _ => panic!("{k} needs the tune build"),
        }
    }
    init_tables();
    let mut s = workers(&Shared::new(32, 1));
    for (id, b) in boards(&args[0], first, step).into_iter().enumerate() {
        let id = first + id * step;
        s[0].tally = [0; 16];
        // Warm as in a game, then to a depth or a number of nodes.
        let r = if let Some(d) = depth {
            forget(&mut s);
            let n = b.moves.len();
            for back in [4, 2] {
                if n >= back {
                    let (pos, keys) = at(&b, n - back);
                    ask(&mut s, &pos, &keys, 100_000, None, &[]);
                }
            }
            let (pos, keys) = at(&b, n);
            ask(&mut s, &pos, &keys, nodes, Some(d), &[])
        } else {
            short(&mut s, &b, nodes)
        };
        if id + step >= 400 && s[0].cells[0].iter().sum::<u64>() > 0 && std::env::var("CELLS").is_ok() {
            eprintln!("depth lead tt: asked hit by-tt noisy");
            for c in 0..30 {
                let v: Vec<u64> = (0..4).map(|k| s[0].cells[k][c]).collect();
                eprintln!("d{} lead{} tt{}: {} hit {:.3} tt {:.2} noisy {:.2}", [6, 8, 10][c / 10], ["<-100", "<0", "<50", "<150", "150+"][c / 2 % 5], c & 1, v[0], v[1] as f64 / v[0].max(1) as f64, v[2] as f64 / v[1].max(1) as f64, v[3] as f64 / v[1].max(1) as f64);
            }
            return;
        }
        println!("{{\"id\":{id},\"best\":\"{}\",\"score\":{},\"depth\":{},\"nodes\":{},\"tally\":{:?}}}", r.best.to_uci(), r.score, r.depth, r.nodes, s[0].tally);
    }
}

/// fen | moves | m1,m2.. | tag : what each move is worth, by itself.
pub fn price(args: &[String]) {
    let (first, step) = (args[1].parse().unwrap(), args[2].parse().unwrap());
    let nodes: u64 = args[3].parse().unwrap();
    let mut j = workers(&Shared::new(128, 1));
    for b in boards(&args[0], first, step) {
        let (pos, keys) = at(&b, b.moves.len());
        forget(&mut j);
        let mut o = Vec::new();
        for m in b.played.split(',') {
            let mv = pos.parse_move(m).unwrap();
            o.push(format!("\"{m}\":{}", ask(&mut j, &pos, &keys, nodes, None, &[mv]).score));
        }
        println!("{{\"tag\":\"{}\",{}}}", b.rest.join("|"), o.join(","));
    }
}

pub struct Event {
    pub pos: Position,
    pub keys: Vec<u64>,
    pub beta: i32,
    pub depth: i32,
    pub lack: i32,
    pub score: i32,
    pub plain: i32,
}

/// Sampled answers out of the replies in the table, judged four plies deeper with tables
/// of another search. args: file first step nodes sample name=value ...
pub fn judge_known(args: &[String]) {
    let (first, step) = (args[1].parse().unwrap(), args[2].parse().unwrap());
    let (nodes, sample): (u64, u64) = (args[3].parse().unwrap(), args[4].parse().unwrap());
    for a in &args[5..] {
        let (_k, _v) = a.split_once('=').unwrap();
        #[cfg(feature = "tune")]
        assert!(crate::params::set(_k, _v.parse().unwrap()), "{_k}");
    }
    init_tables();
    let mut s = workers(&Shared::new(if nodes > SHORT { 64 } else { 32 }, 1));
    let mut j = workers(&Shared::new(128, 1));
    s[0].sample = sample;
    for (id, b) in boards(&args[0], first, step).into_iter().enumerate() {
        s[0].events.clear();
        let (pos, keys) = at(&b, b.moves.len());
        s[0].sample = 0;
        short(&mut s, &b, 1);
        s[0].tally = [0; 16];
        s[0].sample = sample;
        ask(&mut s, &pos, &keys, nodes, None, &[]);
        let events = std::mem::take(&mut s[0].events);
        forget(&mut j);
        ask(&mut j, &pos, &keys, 1_000_000, None, &[]);
        for e in events {
            let mut keys = e.keys.clone();
            // (A pass on the way: nothing before it repeats.)
            if keys.last() == Some(&e.pos.hash) {
                keys.pop();
            }
            let r = ask(&mut j, &e.pos, &keys, 600_000, Some(e.depth + 4), &[]);
            println!("{{\"id\":{id},\"depth\":{},\"lack\":{},\"beta\":{},\"score\":{},\"plain\":{},\"judge\":{},\"jd\":{},\"men\":{}}}", e.depth, e.lack, e.beta, e.score, e.plain, r.score, r.depth, e.pos.occ().count_ones());
        }
    }
}
