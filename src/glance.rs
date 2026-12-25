//! Counting tool (not for main): at sampled nodes that failed low, what is
//! known of every legal move, and what a search of its own says of it.
use super::*;
use std::io::Write as _;

unsafe extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(code: i32) -> !;
}

const NEVER: usize = usize::MAX;
const UNSEEN: i16 = i16::MIN;
const TABLES: [usize; 5] = [8192, 768, (CONT_NONE + 1) * 768, 512 * 768, 65536];

pub struct Count {
    on: bool,
    trace: usize,
    /// Move, depth of its look, score, nodes.
    tried: Vec<(Move, i32, i32, i32)>,
    /// A report made before the search of the node, and where its moves lie in it.
    facts: (Vec<u8>, Vec<(Move, usize)>),
    end: Option<i32>,
    rng: u64,
    /// One node in so many, by depth 0, 1, 2, 3, 4 and more.
    every: [f64; 5],
    judge: i32,
    game: i32,
    out: Option<Arc<std::fs::File>>,
    /// What a quiet move did to the evaluation when it was last seen.
    memory: [Vec<i16>; 5],
    means: Option<Box<nnue::Means>>,
    gather: bool,
    asked: u64,
}

impl Count {
    pub fn new() -> Count {
        Count {
            on: false,
            trace: NEVER,
            tried: Vec::new(),
            facts: Default::default(),
            end: None,
            rng: 1,
            every: [0.0; 5],
            judge: 0,
            game: 0,
            out: None,
            memory: TABLES.map(|n| vec![UNSEEN; n]),
            means: None,
            gather: false,
            asked: 0,
        }
    }
    #[inline(always)]
    pub fn searched(&mut self, ply: usize, mv: Move, look: i32, score: i32, nodes: u64) {
        if self.trace == ply {
            self.tried.push((mv, look, score, nodes as i32));
        }
    }
    #[inline(always)]
    pub fn ended(&mut self, ply: usize, best: i32) {
        if self.trace == ply {
            self.end = Some(best);
        }
    }
}

fn slots(stm: usize, mv: Move, pt: usize, before: usize, pawns: u64) -> [usize; 5] {
    [
        stm * 4096 + mv.from_to(),
        pt,
        before * 768 + pt,
        pawns as usize % 512 * 768 + pt,
        ((pawns ^ (mv.from_to() as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)) >> 20) as usize & 65535,
    ]
}

impl Worker {
    /// The evaluation at `ply`, against the mover's own before its move.
    #[inline(always)]
    pub fn swing_seen(&mut self, pos: &Position, ply: usize, before: i32, swing: i32) {
        let s = ply + SS;
        let mv = self.stack[s - 1].mv;
        if !self.count.on || before == NO_SCORE || ply == 0 || mv.is_none() || mv.is_noisy() {
            return;
        }
        let change = (-swing).clamp(-2000, 2000);
        let at = slots(pos.stm ^ 1, mv, self.stack[s - 1].cont % 768, self.stack[s - 2].cont, pos.pawn_hash);
        for (k, i) in at.into_iter().enumerate() {
            let e = &mut self.count.memory[k][i];
            let step = [1, 8, 2, 2, 1][k];
            *e = if *e == UNSEEN { change as i16 } else { (*e as i32 + (change - *e as i32) / step) as i16 };
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn search(&mut self, pos: &Position, alpha: i32, beta: i32, depth: i32, ply: usize, cut_node: bool) -> i32 {
        if !self.count.on || self.count.trace != NEVER && self.count.trace != ply {
            return self.search_inner(pos, alpha, beta, depth, ply, cut_node);
        }
        // A search of the same node within a sampled one: its moves are not the node's.
        let outer = self.count.trace;
        if outer != NEVER {
            self.count.trace = NEVER - 1;
        }
        let calm = beta - alpha == 1 && ply > 1 && self.stack[ply + SS].excluded.is_none() && alpha.abs() < 1500 && !pos.in_check();
        let mut mine = false;
        if outer == NEVER && calm {
            let c = &mut self.count;
            c.rng ^= c.rng << 13;
            c.rng ^= c.rng >> 7;
            c.rng ^= c.rng << 17;
            let p = (c.rng >> 11) as f64 / (1u64 << 53) as f64;
            mine = p * c.every[depth.clamp(0, 4) as usize] < 1.0;
        }
        let before = mine && self.count.judge == 0 && !self.count.gather;
        if mine {
            self.count.trace = ply;
            self.count.tried.clear();
            self.count.end = None;
        }
        if before {
            // The facts as they stand before the node teaches anything.
            if nnue::network().is_some() && ply < MAX_PLY - 40 {
                let raw = self.evaluate(pos, ply);
                self.stack[ply + SS].static_eval = self.adjusted(pos, raw, self.correction(pos, ply));
            }
            self.look(pos, alpha, depth.max(0), ply, cut_node, 0);
        }
        let score = self.search_inner(pos, alpha, beta, depth, ply, cut_node);
        self.count.trace = outer;
        if mine && !self.stopped && self.count.end.is_some() && ply < MAX_PLY - 40 {
            if before {
                let (mut b, places) = std::mem::take(&mut self.count.facts);
                b[32..36].copy_from_slice(&score.to_le_bytes());
                for (i, t) in self.count.tried.iter().enumerate() {
                    if let Some(&(_, at)) = places.iter().find(|p| p.0 == t.0) {
                        for (at, x) in [(at - 36, t.1), (at, t.2 - alpha), (at + 4, t.3), (at + 56, i as i32 + 1)] {
                            b[at..at + 4].copy_from_slice(&x.to_le_bytes());
                        }
                    }
                }
                let _ = self.count.out.as_ref().unwrap().as_ref().write_all(&b);
            } else if score <= alpha {
                self.look(pos, alpha, depth.max(0), ply, cut_node, score);
            }
        }
        score
    }

    fn look(&mut self, pos: &Position, alpha: i32, depth: i32, ply: usize, cut: bool, score: i32) {
        self.count.asked += 1;
        self.count.on = false;
        if self.count.judge == 0 {
            let kept = self.stack[ply + SS];
            self.report(pos, alpha, depth, ply, cut, score);
            self.stack[ply + SS] = kept;
        } else {
            unsafe {
                let pid = fork();
                if pid == 0 {
                    self.report(pos, alpha, depth, ply, cut, score);
                    _exit(0);
                }
                let mut status = 0;
                waitpid(pid, &mut status, 0);
            }
        }
        self.count.on = true;
    }

    fn report(&mut self, pos: &Position, alpha: i32, depth: i32, ply: usize, cut: bool, score: i32) {
        let Some(net) = nnue::network() else { return };
        let s = ply + SS;
        let at = self.lookup(pos, ply);
        let raw = self.nnue.evaluate(net, pos, ply);
        let bucket = ((pos.occ().count_ones() as usize).saturating_sub(2) / 4).min(7);
        let slope = self.nnue.slope(net, ply, pos.stm ^ 1, bucket);
        if self.count.gather {
            self.count.means.as_mut().unwrap().add(bucket, &slope);
            return;
        }
        let mean = self.count.means.take();
        let mut null = *pos;
        null.make_null();
        self.nnue.push_null(ply + 1);
        let null_raw = self.nnue.evaluate(net, &null, ply + 1);
        let list = pos.legal_moves();
        let list: Vec<Move> = list.as_slice().iter().copied().filter(|m| self.count.judge != 0 || !m.is_noisy()).collect();
        let mut b: Vec<u8> = Vec::with_capacity(4096);
        let int = |b: &mut Vec<u8>, x: i32| b.extend_from_slice(&x.to_le_bytes());
        for x in [
            0x434e_4c48,
            self.count.game,
            depth,
            ply as i32,
            cut as i32,
            alpha,
            self.stack[s].static_eval,
            raw,
            score,
            bucket as i32,
            pos.stm as i32,
            list.len() as i32,
            self.count.judge,
            if self.stack[s - 1].mv.is_none() { 2 } else { self.stack[s - 1].mv.is_noisy() as i32 },
            null_raw,
            self.stack[s - 1].number as i32,
        ] {
            int(&mut b, x);
        }
        for x in [slope.cp].iter().chain(&slope.y1).chain(&slope.s) {
            b.extend_from_slice(&x.to_le_bytes());
        }
        b.extend_from_slice(&slope.u);
        b.extend_from_slice(&pos.board);
        let killer = self.stack[s].killer;
        let before = self.stack[s - 1].cont;
        let eval = self.stack[s].static_eval;
        self.keys.push(pos.hash);
        let mut places = Vec::new();
        for &m in &list {
            let quiet = !m.is_noisy();
            let pt = type_of(pos.piece_on(m.from()));
            let to = pos.piece_on(m.from()) * 64 + m.to();
            let next = self.play(pos, m, ply);
            self.stack[s].spared = 0;
            let known = self.probe(&next, ply + 1).is_some_and(|e| e.eval != NO_SCORE);
            let raw = self.nnue.evaluate(net, &next, ply + 1);
            let after = -self.adjusted(&next, raw, self.correction(&next, ply + 1));
            let lin = if quiet { self.nnue.linear(net, ply, bucket, pos.stm ^ 1, &slope, mean.as_deref()) } else { [0.0; 7] };
            let checks = next.in_check();
            let order = at.danger.stake(pt, m.from(), m.to()) * order_threat() / 32
                + order_check() * at.danger.gives_check(pt, m.to()) as i32
                + order_attack() * at.danger.attacks_dearer(pt, m.to()) as i32;
            let history = if quiet { self.quiet_history(pos, m, &at) } else { hist_entry(&self.hist.capt, capt_index(pos, at.danger.by_any, m)) };
            let memory = slots(pos.stm, m, to, before, next.pawn_hash);
            let tried = if self.count.judge == 0 { -1 } else { self.count.tried.iter().find(|t| t.0 == m).map_or(-1, |t| t.1) };
            let h = [
                hist_entry(&self.hist.main, main_index(pos.stm, at.danger.by_any, m)),
                hist_entry(&self.hist.pawn, at.pawns + to),
                hist_entry(&self.hist.cont, at.rows[0] + to),
                hist_entry(&self.hist.cont, at.rows[1] + to),
                hist_entry(&self.hist.cont, at.rows[2] + to),
            ];
            let kind = !quiet as i32
                | (checks as i32) << 1
                | (at.danger.attacks_dearer(pt, m.to()) as i32) << 2
                | (pos.see_ge(m, 0) as i32) << 3
                | (pos.see_ge(m, -100) as i32) << 4
                | ((m == killer) as i32) << 5
                | (known as i32) << 6
                | (next.threatens_more_than(100) as i32) << 7
                | (m.is_castle() as i32) << 8
                | ((at.danger.by_any >> m.to() & 1) as i32) << 9
                | ((at.danger.by_any >> m.from() & 1) as i32) << 10
                | ((pos.attackers_to(m.to(), pos.occ() ^ bit(m.from())) & pos.colors[pos.stm] & !bit(m.from()) != 0) as i32) << 11;
            places.push(b.len() + 12 * 4);
            for x in [m.0 as i32, to as i32, kind, tried, history, order, h[0], h[1], h[2], h[3], h[4], at.danger.stake(pt, m.from(), m.to()), NO_SCORE, NO_SCORE, raw, after - eval] {
                int(&mut b, x);
            }
            for x in lin {
                b.extend_from_slice(&x.to_le_bytes());
            }
            for (k, i) in memory.into_iter().enumerate() {
                int(&mut b, self.count.memory[k][i] as i32);
            }
            b.extend_from_slice(&touches(pos, m));
        }
        // Only now: a search of a move teaches the histories what it found.
        for (&m, &place) in list.iter().zip(&places) {
            if self.count.judge == 0 {
                break;
            }
            static SMALL: std::sync::LazyLock<Arc<Shared>> = std::sync::LazyLock::new(|| Shared::new(4, 1));
            let (mut truth, mut value) = (NO_SCORE, NO_SCORE);
            let next = self.play(pos, m, ply);
            self.stack[s].spared = 0;
            self.stopped = false;
            // The look the rule saved, and its price.
            let from = self.nodes;
            self.node_limit = self.nodes + 200_000;
            let seen = -self.search_inner(&next, -alpha - 1, -alpha, (depth - 1).max(0), ply + 1, true) - alpha;
            let price = (self.nodes - from) as i32;
            let sh = std::mem::replace(&mut self.sh, SMALL.clone());
            let look = self.count.judge.max(depth + self.count.judge - 1);
            self.node_limit = self.nodes + 200_000;
            let v = -self.search_inner(&next, -alpha - 1, -alpha, look, ply + 1, true);
            if !self.stopped {
                truth = v - alpha;
                if v > alpha {
                    let v = -self.search_inner(&next, -alpha - 300, -alpha, look, ply + 1, false);
                    value = if self.stopped { NO_SCORE } else { v - alpha };
                }
            }
            self.stopped = false;
            self.sh = sh;
            for (at, x) in [(place, truth), (place + 4, value), (place + 16 + 28 + 12, seen), (place + 16 + 28 + 16, price)] {
                b[at..at + 4].copy_from_slice(&x.to_le_bytes());
            }
        }
        self.keys.pop();
        self.count.means = mean;
        if self.count.judge == 0 {
            self.count.facts = (b, list.into_iter().zip(places).collect());
        } else {
            let _ = self.count.out.as_ref().unwrap().as_ref().write_all(&b);
        }
    }
}

/// glance BOOK GAMES NODES SEED OUT JUDGE(0: evaluations only, -1: means) E0 E1 E2 E3 E4 [MEANS]
pub fn run(args: &[String]) {
    let args = args.to_vec();
    std::thread::Builder::new().stack_size(64 << 20).spawn(move || games(&args)).unwrap().join().unwrap();
}

fn games(args: &[String]) {
    let book: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(String::from).collect();
    let (games, nodes, seed): (usize, u64, usize) = (args[1].parse().unwrap(), args[2].parse().unwrap(), args[3].parse().unwrap());
    let judge: i32 = args[5].parse().unwrap();
    let every: Vec<f64> = args[6..11].iter().map(|x| x.parse().unwrap()).collect();
    let mut means = if judge < 0 { Some(Box::new(nnue::Means::new())) } else { args.get(11).map(|p| Box::new(nnue::Means::read(p))) };
    let out = (judge >= 0).then(|| Arc::new(std::fs::OpenOptions::new().create(true).append(true).open(&args[4]).unwrap()));
    for g in 0..games {
        let id = seed * 1000 + g;
        let line = &book[(id * 7919 + 1237) % book.len()];
        let Ok(mut pos) = Position::from_fen(line.split(';').next().unwrap().trim()) else { continue };
        let mut two = [0, 1].map(|_| Worker::new(0, Shared::new(16, 1)));
        let mut keys: Vec<u64> = Vec::new();
        let mut asked = 0;
        for ply in 0..240 {
            if pos.legal_moves().len == 0 || pos.halfmove >= 60 || keys.iter().filter(|k| **k == pos.hash).count() >= 2 {
                break;
            }
            let w = &mut two[ply & 1];
            w.keys.clone_from(&keys);
            w.sh.tt.new_search();
            w.sh.stop.store(false, Relaxed);
            let c = &mut w.count;
            c.on = true;
            c.rng = (id as u64 * 1009 + ply as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            // The first moves have no histories yet.
            c.every = std::array::from_fn(|i| if ply >= 4 { every[i] } else { f64::MAX });
            (c.judge, c.gather, c.game) = (judge.max(0), judge < 0, id as i32);
            c.out = out.clone();
            c.means = means.take();
            let r = w.iterate(&pos, &Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
            means = w.count.means.take();
            asked += std::mem::take(&mut w.count.asked);
            if r.score.abs() > 600 {
                break;
            }
            keys.push(pos.hash);
            pos.make(r.best);
        }
        eprintln!("game {id}: {asked} nodes asked");
    }
    if judge < 0 {
        means.unwrap().write(&args[4]);
    }
}

/// Which kinds of piece a quiet move attacks and guards, is attacked and
/// guarded by, before and after, and what it opens and closes for sliders:
/// twelve groups of six counts, pawn to king.
fn touches(pos: &Position, m: Move) -> [u8; 72] {
    let mut t = [0u8; 72];
    let (us, them) = (pos.stm, pos.stm ^ 1);
    let (from, to, occ) = (m.from(), m.to(), pos.occ());
    let pt = type_of(pos.piece_on(from));
    let without = occ ^ bit(from);
    let after = without | bit(to);
    let reach = |sq: usize, occ: u64| if pt == PAWN { pawn_attacks(us, sq) } else { piece_attacks(pt, sq, occ) };
    let mut put = |group: usize, set: u64| {
        for k in 0..6 {
            t[group * 6 + k] += (set & pos.pieces[k]).count_ones() as u8;
        }
    };
    let (ours, theirs) = (pos.colors[us] & !bit(from), pos.colors[them]);
    let (now, then) = (reach(from, occ), reach(to, without));
    let (at_from, at_to) = (pos.attackers_to(from, occ), pos.attackers_to(to, without) & !bit(from));
    for (group, set) in [then & theirs, now & theirs, then & ours, now & ours, at_to & theirs, at_from & theirs, at_to & ours, at_from & ours].into_iter().enumerate() {
        put(group, set);
    }
    let mut sliders = (pos.pieces[BISHOP] | pos.pieces[ROOK] | pos.pieces[QUEEN]) & !bit(from);
    while sliders != 0 {
        let sq = pop_lsb(&mut sliders);
        let kind = type_of(pos.piece_on(sq));
        let (a, b) = (piece_attacks(kind, sq, occ), piece_attacks(kind, sq, after));
        let mine = pos.colors[us] >> sq & 1 != 0;
        let hit = if mine { theirs } else { ours };
        put(8 + 2 * !mine as usize, b & !a & hit);
        put(9 + 2 * !mine as usize, a & !b & hit);
    }
    t
}
