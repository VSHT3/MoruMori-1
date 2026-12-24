//! Counting tool (branch exp/belief-count, not for main): where the search
//! draws a conclusion from less than a full look, a copy of the process asks
//! the same question of a deeper search that leaves nothing out at that node.
use super::*;
use std::fmt::Write as _;

unsafe extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(code: i32) -> !;
}

pub const RFP: usize = 1;
pub const FAR: usize = 2;
pub const RAZOR: usize = 3;
pub const NULL: usize = 4;
pub const PROBCUT: usize = 5;
pub const MULTI: usize = 6;
pub const FUT: usize = 7;
pub const SEEQ: usize = 8;
pub const CFUT: usize = 9;
pub const SEEC: usize = 10;
pub const LOOK: usize = 11;
pub const STAND: usize = 12;
pub const QLOW: usize = 13;
pub const TTLOW: usize = 14;
pub const TTHIGH: usize = 15;
pub const LOWLEFT: usize = 16;
pub const FIRSTLOW: usize = 17;
pub const SHORTCUT: usize = 18;
pub const FIRSTHIGH: usize = 19;
pub const REST: usize = 20;
pub const LATE: usize = 21;
pub const HIST: usize = 22;
pub const LOWALL: usize = 23;
pub const QCHECK: usize = 24;
pub const QCUT: usize = 25;
pub const FULL: usize = 26;
pub const FULLCUT: usize = 27;
pub const KINDS: usize = 28;

pub struct Count {
    pub on: bool,
    pub judging: bool,
    /// Play with the cure of search/v5b.
    pub cure: bool,
    pub judge_ply: usize,
    rng: u64,
    met: [[u64; 32]; KINDS],
    before: [[u64; 32]; KINDS],
    searches: f64,
    want: f64,
    game: i32,
    /// Kinds asked about, a bit each.
    only: u32,
    pub fate: Vec<(Move, i32, i32, i32, i32)>,
    out: Option<Arc<std::fs::File>>,
}

impl Count {
    pub fn new() -> Count {
        Count {
            on: false,
            judging: false,
            cure: false,
            judge_ply: usize::MAX,
            rng: 1,
            met: [[0; 32]; KINDS],
            before: [[0; 32]; KINDS],
            searches: 0.0,
            want: 0.0,
            game: 0,
            only: u32::MAX,
            fate: Vec::new(),
            out: None,
        }
    }
}

/// What the side not to move could win by an exchange now: the most, and on
/// how many squares; and those squares.
fn hanging(pos: &Position) -> (i32, i32, u64) {
    if pos.in_check() {
        return (0, 0, 0);
    }
    let mut p = *pos;
    p.make_null();
    let (most, squares) = to_win(&p);
    (most, squares.count_ones() as i32, squares)
}

const STEPS: [i32; 6] = [60, 150, 280, 450, 600, 900];

fn to_win(p: &Position) -> (i32, u64) {
    let mut list = MoveList::new();
    p.gen_moves(&mut list, true, false);
    let (mut most, mut squares) = (0, 0u64);
    for &m in list.as_slice() {
        if !m.is_capture() || !p.is_legal(m) {
            continue;
        }
        let gain = STEPS.iter().copied().filter(|&t| p.see_ge(m, t)).max().unwrap_or(0);
        if gain > 0 {
            squares |= 1 << m.to();
            most = most.max(gain);
        }
    }
    (most, squares)
}

/// A question: is the conclusion right?
pub struct Ask<'a> {
    pub kind: usize,
    pub weight: f64,
    /// NONE: about the node; otherwise about this move of it.
    pub mv: Move,
    pub depth: i32,
    pub ply: usize,
    /// "At least `bound`", or "at most".
    pub high: bool,
    pub bound: i32,
    pub claim: i32,
    pub entry: Option<TTEntry>,
    pub more: &'a [i32],
}

impl Worker {
    /// 0, or the weight of a sample drawn here.
    #[inline(never)]
    pub fn draw(&mut self, kind: usize, depth: i32) -> f64 {
        let c = &mut self.count;
        let d = depth.clamp(0, 31) as usize;
        c.met[kind][d] += 1;
        if c.only >> kind & 1 == 0 {
            return 0.0;
        }
        c.rng ^= c.rng << 13;
        c.rng ^= c.rng >> 7;
        c.rng ^= c.rng << 17;
        // Most conclusions lie near the leaves, where a question is cheap.
        let more = match (kind, depth) {
            (STAND | QLOW | QCUT | QCHECK, _) => 24.0,
            (RFP | FULL | FULLCUT | LOOK | LOWLEFT | TTHIGH | HIST | LATE | SEEQ, ..=3) => 12.0,
            (_, ..=3) => 3.0,
            _ => 1.0,
        };
        let p = (more * c.want * c.searches / (c.before[kind][d] + 1) as f64).min(1.0);
        if (c.rng >> 11) as f64 / (1u64 << 53) as f64 >= p { 0.0 } else { 1.0 / p }
    }

    #[inline(never)]
    pub fn ask(&mut self, pos: &Position, a: Ask) {
        unsafe {
            let pid = fork();
            if pid == 0 {
                self.answer(pos, a);
                _exit(0);
            }
            if pid > 0 {
                let mut status = 0;
                waitpid(pid, &mut status, 0);
            }
        }
    }

    fn answer(&mut self, pos: &Position, a: Ask) {
        let s = a.ply + SS;
        self.count.on = false;
        self.count.judging = true;
        let fate = std::mem::take(&mut self.count.fate);
        let mut text = String::new();
        let eval_of = |w: &mut Worker, p: &Position, ply: usize| -> (i32, i32) {
            if p.in_check() {
                return (NO_SCORE, 0);
            }
            let raw = w.evaluate(p, ply);
            let c = w.correction(p, ply);
            (w.adjusted(p, raw, c), c)
        };
        let (stand, corr) = eval_of(self, pos, a.ply);
        let (hang, n_hang, squares) = hanging(pos);
        let (win, _) = to_win(pos);
        let up = self.stack[s - 1];
        let here = self.stack[s];
        let there = self.stack[s + 1];
        let root_nodes = self.nodes;
        self.sh = Shared::new(if a.depth >= 8 { 8 } else { 2 }, 1);
        self.node_limit = self.nodes + 400_000;
        self.stopped = false;
        self.nmp_min_ply = 0;
        self.stack[s - 1].spared = 0;
        self.stack[s].spared = 0;
        self.stack[s].excluded = Move::NONE;
        self.stack[s + 1].excluded = Move::NONE;
        let (lo, hi) = (a.bound - 250, a.bound + 250);
        let (mut after, mut see, mut from_hang, mut gives) = (NO_SCORE, 0, 0, 0);
        let score = if a.mv.is_none() {
            self.count.judge_ply = a.ply;
            self.search(pos, lo, hi, (a.depth + 2).max(8), a.ply, false)
        } else {
            from_hang = (squares >> a.mv.from() & 1) as i32;
            for t in [-900, -500, -300, -200, -100, -50, 0, 60, 150, 280, 450, 900] {
                if pos.see_ge(a.mv, t) {
                    see = t;
                } else {
                    if t == -900 {
                        see = -1000;
                    }
                    break;
                }
            }
            let next = self.play(pos, a.mv, a.ply);
            gives = next.in_check() as i32;
            after = -eval_of(self, &next, a.ply + 1).0;
            if gives != 0 {
                after = NO_SCORE;
            }
            self.count.judge_ply = a.ply + 1;
            -self.search(&next, -hi, -lo, (a.depth + 1).max(7), a.ply + 1, false)
        };
        let score = if self.stopped { NO_SCORE } else { score };
        let e = a.entry.map_or((NO_SCORE, 0, 0), |e| (e.score, e.bound as i32, e.depth));
        let _ = write!(
            text,
            "{} {} {:.2} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
            a.kind,
            a.depth,
            a.weight,
            a.high as i32,
            a.bound,
            a.claim,
            score,
            self.nodes - root_nodes,
            stand,
            corr,
            pos.in_check() as i32,
            hang,
            n_hang,
            win,
            a.ply,
            self.root_depth,
            pos.occ().count_ones(),
            up.static_eval,
            up.best,
            up.number,
            up.mv.is_noisy() as i32,
            here.drop,
            e.0,
            e.1,
            e.2,
            !a.mv.is_none() as i32 + a.mv.is_noisy() as i32,
            see,
            from_hang,
            gives,
            after,
            self.count.game,
        );
        for i in 0..14 {
            let _ = write!(text, " {}", a.more.get(i).unwrap_or(&0));
        }
        if a.kind == LOWLEFT || a.kind == LOWALL {
            let best = if self.pv_len[a.ply] > 0 { self.pv[a.ply * PV_W] } else { Move::NONE };
            let mut f = (0, 0, 0, 0);
            if !best.is_none() {
                let general = fate.iter().find(|x| x.0.is_none());
                let x = fate.iter().find(|x| x.0 == best).or(general);
                f = x.map_or((99, 0, 0, 0), |x| (x.1, x.2, x.3, x.4));
                let at = self.lookup(pos, a.ply);
                let pt = pos.piece_on(best.from()) % 6;
                let _ = write!(
                    text,
                    " B {} {} {} {} {} {} {} {} {} {} {}",
                    best.is_noisy() as i32,
                    f.0, f.1, f.2, f.3,
                    (squares >> best.from() & 1) as i32,
                    at.danger.gives_check(pt, best.to()) as i32,
                    at.danger.attacks_dearer(pt, best.to()) as i32,
                    pos.see_ge(best, 0) as i32,
                    if best.is_noisy() { 0 } else { self.quiet_history(pos, best, &at) },
                    pt,
                );
            }
        }
        if !a.mv.is_none() && score != NO_SCORE && !a.high {
            self.refutation(pos, &a, there, squares, lo, hi, score > a.bound, &mut text);
        }
        text.push('\n');
        use std::io::Write;
        let _ = self.count.out.as_ref().unwrap().as_ref().write_all(text.as_bytes());
    }

    /// How a move that was right came to be refuted: what the reply was, what
    /// our answer to it is, and what stood on the board meanwhile.
    #[allow(clippy::too_many_arguments)]
    fn refutation(&mut self, pos: &Position, a: &Ask, there: Stack, loose: u64, lo: i32, hi: i32, wrong: bool, text: &mut String) {
        // The judge's line after our move: its reply and our answer.
        let row = (a.ply + 1) * PV_W;
        let line: Vec<Move> = self.pv[row..row + self.pv_len[a.ply + 1].min(6)].to_vec();
        let own = pos.stm;
        let worth = |p: &Position| -> i32 {
            (0..5).map(|t| SEE_VALUE[t] * (p.piece_bb(own, t).count_ones() as i32 - p.piece_bb(own ^ 1, t).count_ones() as i32)).sum()
        };
        let next = self.play(pos, a.mv, a.ply);
        let mut end = next;
        for &m in &line {
            if !end.is_pseudo_legal(m) {
                break;
            }
            end.make(m);
        }
        let (threat, n_threat, theirs) = hanging(&next);
        let (we_lose, ours) = if next.in_check() { (0, 0) } else { to_win(&next) };
        let attacked = next.attacks_by(own);
        let raw = self.evaluate(&next, a.ply + 1);
        let mut own_line = [0; 3];
        for (i, &m) in line.iter().take(3).enumerate() {
            own_line[i] = 1 + m.is_noisy() as i32;
        }
        let _ = write!(
            text,
            " C {} {} {} {} {} {} {} {} {} {} {} {}",
            there.how,
            there.static_eval,
            next.in_check() as i32,
            threat,
            n_threat,
            we_lose,
            ours.count_ones(),
            (next.pinned & attacked != 0) as i32,
            worth(&end) - worth(&next),
            own_line[0],
            own_line[1],
            raw,
        );
        let r = there.by;
        if r.is_none() || !next.is_pseudo_legal(r) || !next.is_legal(r) {
            text.push_str(" -");
            return;
        }
        if !wrong {
            let _ = write!(text, " R {} {} {} {} {}", r.is_noisy() as i32, (r.to() == a.mv.to()) as i32, (loose >> r.to() & 1) as i32, (ours >> r.to() & 1) as i32, (theirs >> r.from() & 1) as i32);
            return;
        }
        // The refuting reply itself.
        let after = {
            self.keys.push(next.hash);
            self.play(&next, r, a.ply + 1)
        };
        let ply = a.ply + 2;
        let raw = self.evaluate(&after, ply);
        let stand = if after.in_check() { NO_SCORE } else { let c = self.correction(&after, ply); self.adjusted(&after, raw, c) };
        self.stack[ply + SS].excluded = Move::NONE;
        self.count.judge_ply = ply;
        let score = self.search(&after, lo, hi, (a.depth + 1).max(7), ply, false);
        let best = if self.pv_len[ply] > 0 { self.pv[ply * PV_W] } else { Move::NONE };
        let (win, _) = to_win(&after);
        let (still, _, exposed) = hanging(&after);
        let _ = write!(
            text,
            " R {} {} {} {} {} {} {} {} {} {} {}",
            r.is_noisy() as i32,
            (r.to() == a.mv.to()) as i32,
            (loose >> r.to() & 1) as i32,
            (ours >> r.to() & 1) as i32,
            (theirs >> r.from() & 1) as i32,
            after.in_check() as i32,
            next.see_ge(r, 0) as i32,
            stand,
            if self.stopped { NO_SCORE } else { score },
            win,
            still,
        );
        if best.is_none() {
            text.push_str(" -");
            return;
        }
        let mut p = after;
        p.make(best);
        let pt = after.piece_on(best.from()) % 6;
        let d = Danger::new(&after);
        let _ = write!(
            text,
            " A {} {} {} {} {} {} {}",
            best.is_noisy() as i32,
            p.in_check() as i32,
            after.see_ge(best, 0) as i32,
            (exposed >> best.from() & 1) as i32,
            d.attacks_dearer(pt, best.to()) as i32,
            (best.to() == r.to()) as i32,
            if best.is_noisy() { SEE_VALUE[victim(&after, best)] } else { 0 },
        );
    }
}

/// count BOOK GAMES NODES SEED WANT OUT: our own games, both sides with their
/// own tables, asking about `WANT` questions a search, kind and depth. The
/// totals go to OUT.tot.
pub fn run(args: &[String]) {
    let args = args.to_vec();
    std::thread::Builder::new().stack_size(64 << 20).spawn(move || games(&args)).unwrap().join().unwrap();
}

fn games(args: &[String]) {
    let book: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(String::from).collect();
    let (games, nodes, seed): (usize, u64, usize) = (args[1].parse().unwrap(), args[2].parse().unwrap(), args[3].parse().unwrap());
    let want: f64 = args[4].parse().unwrap();
    let out = Arc::new(std::fs::OpenOptions::new().create(true).append(true).open(&args[5]).unwrap());
    let mut before = [[0u64; 32]; KINDS];
    let (mut searches, mut total) = (0.0, 0u64);
    for g in 0..games {
        let id = seed * 1000 + g;
        let line = &book[(id * 7919 + 4111) % book.len()];
        let Ok(mut pos) = Position::from_fen(line.split(';').next().unwrap().trim()) else { continue };
        let mut two = [0, 1].map(|_| Worker::new(0, Shared::new(if nodes > 200_000 { 64 } else { 16 }, 1)));
        let mut keys: Vec<u64> = Vec::new();
        for ply in 0..240 {
            if pos.legal_moves().len == 0 || pos.halfmove >= 60 || keys.iter().filter(|k| **k == pos.hash).count() >= 2 {
                break;
            }
            let w = &mut two[ply & 1];
            w.keys.clone_from(&keys);
            w.sh.tt.new_search();
            w.sh.stop.store(false, Relaxed);
            // One search in four asks, so that more games are seen.
            w.count.on = ply >= 2 && (ply + id) % 4 == 0;
            w.count.cure = args.get(6).is_some_and(|a| a == "cure");
            w.count.rng = (id as u64 * 1009 + ply as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            w.count.met = [[0; 32]; KINDS];
            w.count.before = before;
            w.count.searches = searches;
            w.count.want = want;
            w.count.game = id as i32;
            w.count.only = args.get(7).map_or(u32::MAX, |a| a.split(',').map(|k| 1 << k.parse::<u32>().unwrap()).sum());
            w.count.out = Some(out.clone());
            let r = w.iterate(&pos, &Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
            if w.count.on {
                searches += 1.0;
                total += r.nodes;
                for (b, m) in before.iter_mut().flatten().zip(w.count.met.iter().flatten()) {
                    *b += m;
                }
                let mut t = format!("{searches} {total}\n");
                for (k, row) in before.iter().enumerate() {
                    let _ = writeln!(t, "{k} {}", row.map(|x| x.to_string()).join(" "));
                }
                std::fs::write(format!("{}.tot", args[5]), t).unwrap();
            }
            if r.score.abs() > 600 {
                break;
            }
            keys.push(pos.hash);
            pos.make(r.best);
        }
    }
}
