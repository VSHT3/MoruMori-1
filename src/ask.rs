//! Counting tool (branch exp/trust-count, not for main): where the search uses
//! or could use something it already knows, a copy of the process first does what
//! the search does today, then asks a deeper search with an empty table.
use super::*;
use std::fmt::Write as _;

unsafe extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(code: i32) -> !;
}

pub const NODE: usize = 0;
pub const TTCUT: usize = 1;
pub const QNODE: usize = 2;
pub const MOVE: usize = 3;
pub const NULL: usize = 4;
pub const SING: usize = 5;
pub const HOPE: usize = 6;
pub const PAT: usize = 7;
pub const KINDS: usize = 8;

pub struct Count {
    pub on: bool,
    pub judging: bool,
    rng: u64,
    met: [[u64; 32]; KINDS],
    before: [[u64; 32]; KINDS],
    searches: f64,
    want: f64,
    game: i32,
    asked: u32,
    most: u32,
    only: u32,
    /// The key whose hash entry is not to be read.
    pub blind: Option<u64>,
    pub out: Option<Arc<std::fs::File>>,
    pub roots: Option<Arc<std::fs::File>>,
}

impl Count {
    pub fn new() -> Count {
        Count {
            on: false,
            judging: false,
            rng: 1,
            met: [[0; 32]; KINDS],
            before: [[0; 32]; KINDS],
            searches: 0.0,
            want: 0.0,
            game: 0,
            asked: 0,
            most: 60,
            only: u32::MAX,
            blind: None,
            out: None,
            roots: None,
        }
    }
}

pub struct Ask<'a> {
    pub kind: usize,
    pub weight: f64,
    /// The move asked about (kind MOVE), and the position after it.
    pub next: Option<&'a Position>,
    pub depth: i32,
    pub ply: usize,
    pub cut_node: bool,
    pub beta: i32,
    pub entry: Option<TTEntry>,
    pub more: &'a [i32],
}

impl Worker {
    #[inline(never)]
    pub fn draw(&mut self, kind: usize, depth: i32) -> f64 {
        let c = &mut self.count;
        let d = depth.clamp(0, 16) as usize;
        c.met[kind][d] += 1;
        if c.only >> kind & 1 == 0 {
            return 0.0;
        }
        c.rng ^= c.rng << 13;
        c.rng ^= c.rng >> 7;
        c.rng ^= c.rng << 17;
        let more = match (kind, depth) {
            (PAT, _) => 40.0,
            (QNODE, 0) => 6.0,
            (QNODE, _) => 4.0,
            (NODE, ..=6) => 8.0,
            (NODE, ..=10) => 4.0,
            (MOVE, 1..=8) => 5.0,
            (HOPE, ..=6) => 4.0,
            (TTCUT, _) => 0.5,
            (_, ..=3) => 2.0,
            _ => 1.0,
        };
        let p = (more * c.want * c.searches / (c.before[kind][d] + 1) as f64).min(1.0);
        // No search asks more than its share, or few games are seen.
        if c.asked >= c.most || (c.rng >> 11) as f64 / (1u64 << 53) as f64 >= p {
            return 0.0;
        }
        c.asked += 1;
        1.0 / p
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

    /// What is known of `pos` for free.
    fn known_here(&mut self, pos: &Position, ply: usize, entry: Option<TTEntry>, text: &mut String) {
        let s = ply + SS;
        let e = entry.map_or((-1, 0, 0, 0), |e| (e.depth, e.bound as i32, e.score, e.pv as i32));
        let (mut own, mut raw, mut sum, mut parts) = (NO_SCORE, NO_SCORE, 0, [0; CORR_TABLES]);
        if !pos.in_check() {
            raw = self.evaluate(pos, ply);
            sum = self.correction(pos, ply);
            own = self.adjusted(pos, raw, sum);
            let w = [corr_pawn(), corr_nonpawn(), corr_nonpawn(), corr_minor(), corr_moves(), corr_moves4()];
            let at = self.corr_slots(pos, ply);
            for i in 0..CORR_TABLES {
                // Sixteenths of a centipawn.
                parts[i] = hist_entry(&self.hist.corr, at[i]) * w[i] / 256 / (CORR_GRAIN / 16);
            }
        }
        let up = self.stack[s - 1];
        let two = self.stack[s - 2];
        // The word of the position the hash move leads to.
        let mut child = (-1, 0, 0);
        if let Some(e) = entry
            && !e.mv.is_none()
            && pos.is_pseudo_legal(e.mv)
            && pos.is_legal(e.mv)
        {
            let mut next = *pos;
            next.make(e.mv);
            if let Some(c) = self.probe(&next, ply + 1) {
                child = (c.depth, c.bound as i32, -c.score);
            }
        }
        let _ = write!(
            text,
            " {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
            e.0, e.1, e.2, e.3,
            entry.map_or(0, |e| 1 * !e.mv.is_none() as i32 + e.mv.is_noisy() as i32),
            child.0, child.1, child.2,
            own, raw, sum, parts[0], parts[1], parts[2], parts[3], parts[4], parts[5],
            up.static_eval, two.static_eval, up.number, up.mv.is_none() as i32 + 2 * up.mv.is_noisy() as i32,
            up.spared,
            pos.in_check() as i32, pos.halfmove, pos.occ().count_ones(), ply, self.root_depth,
        );
    }

    fn answer(&mut self, pos: &Position, a: Ask) {
        let s = a.ply + SS;
        self.count.on = false;
        let mut text = String::new();
        let (bound, weight) = (a.beta, a.weight);
        let mut facts = String::new();
        self.known_here(pos, a.ply, a.entry, &mut facts);
        self.node_limit = self.nodes + 2_000_000;
        self.count.judging = true;
        let kept = self.stack;
        // What the search does today, with all it knows.
        let from = self.nodes;
        let today = match a.kind {
            QNODE | PAT => self.qsearch(pos, bound - 1, bound, a.ply),
            MOVE | HOPE => -self.search(a.next.unwrap(), -bound, -bound + 1, a.depth, a.ply + 1, !a.cut_node),
            TTCUT => {
                // As if the table did not know this node: a search in earnest.
                self.count.blind = Some(pos.table_key());
                let v = self.search(pos, bound - 1, bound, a.depth, a.ply, a.cut_node);
                self.count.blind = None;
                v
            }
            NULL => {
                self.nmp_min_ply = a.ply + 1;
                self.search(pos, bound - 1, bound, a.depth, a.ply, a.cut_node)
            }
            _ => self.search(pos, bound - 1, bound, a.depth, a.ply, a.cut_node),
        };
        let spent = self.nodes - from;
        let today = if self.stopped { NO_SCORE } else { today };
        // The judge.
        self.stack = kept;
        self.sh = Shared::new(if a.depth >= 8 { 8 } else { 2 }, 1);
        self.node_limit = self.nodes + 400_000;
        self.stopped = false;
        self.nmp_min_ply = 0;
        self.stack[s - 1].spared = 0;
        self.stack[s].spared = 0;
        self.stack[s].excluded = Move::NONE;
        self.stack[s + 1].excluded = Move::NONE;
        let from = self.nodes;
        let judge = if a.kind == MOVE || a.kind == HOPE {
            -self.search(a.next.unwrap(), -bound - 250, -bound + 250, (a.depth + 2).max(7), a.ply + 1, false)
        } else {
            self.search(pos, bound - 250, bound + 250, (a.depth + 3).max(8), a.ply, false)
        };
        let judge = if self.stopped { NO_SCORE } else { judge };
        let _ = write!(
            text,
            "{} {} {:.2} {} {} {} {} {} {} {}{}",
            a.kind, a.depth, weight, a.cut_node as i32, bound, today, spent, judge, self.nodes - from, self.count.game, facts,
        );
        for x in a.more {
            let _ = write!(text, " {x}");
        }
        text.push('\n');
        use std::io::Write;
        let _ = self.count.out.as_ref().unwrap().as_ref().write_all(text.as_bytes());
    }
}

/// count BOOK GAMES NODES SEED WANT OUT [KINDS]: our own games, both sides with
/// their own tables, asking about `WANT` questions a search, kind and depth. The
/// totals go to OUT.tot, the windows at the root to OUT.root.
pub fn run(args: &[String]) {
    let args = args.to_vec();
    std::thread::Builder::new().stack_size(64 << 20).spawn(move || games(&args)).unwrap().join().unwrap();
}

fn games(args: &[String]) {
    let book: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(String::from).collect();
    let (games, nodes, seed): (usize, u64, usize) = (args[1].parse().unwrap(), args[2].parse().unwrap(), args[3].parse().unwrap());
    let want: f64 = args[4].parse().unwrap();
    let file = |end: &str| Arc::new(std::fs::OpenOptions::new().create(true).append(true).open(format!("{}{end}", args[5])).unwrap());
    let (out, roots) = (file(""), file(".root"));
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
            w.count.on = ply >= 2 && (ply + id) % 4 == 0;
            w.count.rng = (id as u64 * 1009 + ply as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            w.count.met = [[0; 32]; KINDS];
            w.count.before = before;
            w.count.searches = searches;
            w.count.want = want;
            w.count.asked = 0;
            w.count.game = id as i32;
            w.count.only = args.get(6).map_or(u32::MAX, |a| a.split(',').map(|k| 1 << k.parse::<u32>().unwrap()).sum());
            w.count.out = Some(out.clone());
            w.count.roots = Some(roots.clone());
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
