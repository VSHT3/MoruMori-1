//! Lab: where does the luck of a search enter? Runs of one position that
//! share everything but one thing.

use super::*;
use std::io::Write;

/// Which nodes draw the second lots.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Band {
    #[default]
    None,
    Ply(usize, usize),
    Depth(i32, i32),
    Pv,
}

pub struct Lab {
    /// Seeds of the lots: everywhere, and in `band`. 0: as the engine draws.
    pub lots: [u64; 2],
    pub band: Band,
    /// The first node after so many gets a ply more, once.
    pub flip: u64,
    /// Seed of a noise of a centipawn on the evaluation (0: none).
    pub noise: u64,
    /// Go on after this depth with this score and move.
    pub resume: Option<(i32, i32, Move)>,
    pub trace: Vec<(i32, i32, u64, Move)>,
    /// Looks at the root that raised alpha, and every first one: iteration,
    /// move, score, nodes, window.
    pub events: Vec<(i32, Move, i32, u64, i32, i32)>,
}

impl Default for Lab {
    fn default() -> Lab {
        Lab { lots: [0; 2], band: Band::None, flip: u64::MAX, noise: 0, resume: None, trace: Vec::new(), events: Vec::new() }
    }
}

fn mix(hash: u64, seed: u64) -> u64 {
    let x = (hash ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    (x ^ x >> 32).wrapping_mul(0xD6E8_FEB8_6659_FD93) >> 32
}

impl Lab {
    #[inline(always)]
    pub fn lot(&self, hash: u64, ply: usize, depth: i32, pv: bool) -> u64 {
        let inside = match self.band {
            Band::None => false,
            Band::Ply(lo, hi) => (lo..=hi).contains(&ply),
            Band::Depth(lo, hi) => (lo..=hi).contains(&depth),
            Band::Pv => pv,
        };
        let seed = self.lots[inside as usize];
        if seed == 0 { hash } else { mix(hash, seed) }
    }

    #[inline(always)]
    pub fn shake(&self, hash: u64) -> i32 {
        if self.noise == 0 { 0 } else { (mix(hash, self.noise) % 3) as i32 - 1 }
    }
}

/// What one part of a search hands on to the next.
#[derive(Default)]
struct State {
    table: Vec<[u64; 2]>,
    moves: Vec<i16>,
    corr: Vec<i16>,
    root: Option<(i32, i32, Move)>,
}

struct Bench {
    w: Worker,
    pos: Position,
    out: String,
    id: String,
}

impl Bench {
    fn wipe(&mut self) {
        self.w.clear();
        self.w.sh.tt.clear();
        self.w.sh.tt.new_search();
        self.w.sh.stop.store(false, Relaxed);
        self.w.keys.clear();
        self.w.lab = Lab::default();
    }

    fn go(&mut self, limits: Limits, arm: &str) -> SearchResult {
        self.w.lab.trace.clear();
        self.w.sh.stop.store(false, Relaxed);
        let pos = self.pos;
        let r = self.w.iterate(&pos, &Limits { silent: true, ..limits });
        self.out += &format!("{}\t{arm}\t", self.id);
        let t: Vec<String> =
            self.w.lab.trace.iter().map(|(d, s, n, m)| format!("{d}:{s}:{n}:{}", m.to_uci())).collect();
        self.out += &t.join(" ");
        self.out += &format!("\t{}\n", r.best.to_uci());
        r
    }

    fn whole(&mut self, lots: [u64; 2], band: Band, flip: u64, noise: u64, nodes: u64, arm: &str) {
        self.wipe();
        self.w.lab = Lab { lots, band, flip, noise, ..Lab::default() };
        self.go(Limits { nodes: Some(nodes), ..Limits::default() }, arm);
    }

    /// Four threads, `nodes` for the main one, three times with the lots all
    /// threads share and three times with lots of their own.
    fn team(&mut self, team: &mut [Worker], nodes: u64) {
        for (arm, own) in [("same", 0), ("own", 1)] {
            for run in 0..3u64 {
                team[0].sh.tt.clear();
                team[0].sh.stop.store(false, Relaxed);
                for (k, w) in team.iter_mut().enumerate() {
                    w.clear();
                    w.keys.clear();
                    w.lab = Lab { lots: [31 + run + 10 * own * k as u64; 2], ..Lab::default() };
                }
                let limits = Limits { nodes: Some(nodes), silent: true, ..Limits::default() };
                go(team, &self.pos, &limits, |_| ());
                self.out += &format!("{}\t{arm}{run}\t", self.id);
                let all: Vec<String> = team
                    .iter()
                    .map(|w| w.lab.trace.last().map_or("0:0:0:-".to_string(), |(d, s, _, _)| format!("{d}:{s}:{}:{}", w.nodes, w.root_best.to_uci())))
                    .collect();
                self.out += &format!("{}\t-\n", all.join(" "));
            }
        }
    }

    /// SearchV5A's run with these lots, as `exam.py` made it, with the events at the root.
    fn root(&mut self, nodes: u64) {
        let draw: u32 = self.id.rsplit_once('/').unwrap().1.parse().unwrap();
        self.wipe();
        self.w.luck = 10 * draw;
        self.go(Limits { nodes: Some(nodes), ..Limits::default() }, "run");
        let e: Vec<String> = self.w.lab.events.iter().map(|(d, m, s, n, a, b)| format!("{d}:{}:{s}:{n}:{a}:{b}", m.to_uci())).collect();
        self.out += &format!("{}\tevents\t{}\t-\n", self.id, e.join(" "));
    }

    fn save(&self, r: &SearchResult) -> State {
        let h = &self.w.hist;
        let mut s = State { root: Some((r.depth, r.score, r.best)), corr: h.corr.to_vec(), ..State::default() };
        self.w.sh.tt.save(&mut s.table);
        for part in [&h.main[..], &h.capt, &h.low, &h.pawn, &h.cont] {
            s.moves.extend_from_slice(part);
        }
        s
    }

    /// `nodes` more, with the parts of a state taken from different runs.
    fn second(&mut self, table: &State, bare: bool, moves: &State, corr: &State, root: &State, lots: u64, nodes: u64, arm: &str) {
        self.w.sh.tt.load(&table.table, bare);
        let h = &mut self.w.hist;
        h.corr.copy_from_slice(&corr.corr);
        let mut at = 0;
        for part in [&mut h.main[..], &mut h.capt, &mut h.low, &mut h.pawn, &mut h.cont] {
            part.copy_from_slice(&moves.moves[at..at + part.len()]);
            at += part.len();
        }
        self.w.lab = Lab { lots: [lots; 2], resume: root.root, ..Lab::default() };
        self.go(Limits { nodes: Some(nodes), ..Limits::default() }, arm);
    }

    fn cross(&mut self, first: u64, then: u64) {
        let half = |b: &mut Bench, seed: u64, arm: &str| {
            b.wipe();
            b.w.lab.lots = [seed; 2];
            let r = b.go(Limits { soft_nodes: Some(first), ..Limits::default() }, arm);
            b.save(&r)
        };
        let (a, b) = (half(self, 11, "firstA"), half(self, 12, "firstB"));
        let empty = State { moves: vec![0; a.moves.len()], corr: vec![0; a.corr.len()], ..State::default() };
        let (x, y) = (21, 22);
        for (s, t, l, m, n) in [(&a, &b, x, y, "A"), (&b, &a, y, x, "B")] {
            self.second(s, false, s, s, s, l, then, &format!("{n}"));
            self.second(t, false, s, s, s, l, then, &format!("{n}-table"));
            self.second(s, false, t, s, s, l, then, &format!("{n}-moves"));
            self.second(s, false, s, t, s, l, then, &format!("{n}-corr"));
            self.second(s, false, s, s, t, l, then, &format!("{n}-root"));
            self.second(s, false, s, s, s, m, then, &format!("{n}-lots"));
            // Results of the first part forgotten, other lots; and everything
            // learned about moves and corrections forgotten.
            self.second(s, true, s, s, s, l, then, &format!("{n}bare"));
            self.second(s, true, s, s, s, m, then, &format!("{n}bare-lots"));
            self.second(s, false, &empty, &empty, s, l, then, &format!("{n}blank"));
            self.second(s, false, &empty, &empty, s, m, then, &format!("{n}blank-lots"));
        }
    }

    fn bands(&mut self, nodes: u64) {
        use Band::*;
        const INF: usize = 999;
        let bands = [
            ("ply0-1", Ply(0, 1)),
            ("ply2-4", Ply(2, 4)),
            ("ply5-8", Ply(5, 8)),
            ("ply9-14", Ply(9, 14)),
            ("ply15+", Ply(15, INF)),
            ("depth1-3", Depth(0, 3)),
            ("depth4-6", Depth(4, 6)),
            ("depth7-9", Depth(7, 9)),
            ("depth10+", Depth(10, 999)),
            ("pv", Pv),
        ];
        self.whole([11; 2], None, u64::MAX, 0, nodes, "A");
        self.whole([12; 2], None, u64::MAX, 0, nodes, "B");
        for (name, band) in bands {
            self.whole([11, 12], band, u64::MAX, 0, nodes, &format!("A-{name}"));
            self.whole([12, 11], band, u64::MAX, 0, nodes, &format!("B-{name}"));
        }
        self.whole([11; 2], None, u64::MAX, 5, nodes, "A-noise");
        for share in [1, 25, 50, 75, 90] {
            self.whole([11; 2], None, nodes * share / 100, 0, nodes, &format!("A-flip{share}"));
        }
    }
}

/// luck cross|bands|root|team SET OUT THREADS [NODES THEN]: SET as `id<TAB>fen`; ids that OUT holds are done.
pub fn run(args: &[String]) {
    let kind = args[0].clone();
    let done: std::collections::HashSet<String> = std::fs::read_to_string(&args[2])
        .map(|s| s.lines().map(|l| l.split('\t').next().unwrap().to_string()).collect())
        .unwrap_or_default();
    let set: Vec<(String, String)> = std::fs::read_to_string(&args[1])
        .unwrap()
        .lines()
        .map(|l| { let (i, f) = l.split_once('\t').unwrap(); (i.to_string(), f.to_string()) })
        .filter(|(i, _)| !done.contains(i))
        .collect();
    let out = Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(&args[2]).unwrap());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let number = |i: usize, d: u64| args.get(i).map_or(d, |s| s.parse().unwrap());
    let (nodes, then) = (number(4, 400_000), number(5, 200_000));
    std::thread::scope(|scope| {
        for _ in 0..number(3, 1) {
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(scope, || {
                    let mut b = Bench { w: Worker::new(0, Shared::new(if kind == "root" { 64 } else { 16 }, 1)), pos: Position::startpos(), out: String::new(), id: String::new() };
                    let sh = Shared::new(64, 4);
                    let mut team: Vec<Worker> = if kind == "team" { (0..4).map(|k| Worker::new(k, sh.clone())).collect() } else { Vec::new() };
                    while let Some((id, fen)) = set.get(next.fetch_add(1, Relaxed)) {
                        b.pos = Position::from_fen(fen).unwrap();
                        b.id = id.clone();
                        match kind.as_str() {
                            "root" => b.root(nodes),
                            "team" => b.team(&mut team, nodes),
                            "cross" => b.cross(nodes, then),
                            _ => b.bands(nodes),
                        }
                        out.lock().unwrap().write_all(std::mem::take(&mut b.out).as_bytes()).unwrap();
                    }
                })
                .unwrap();
        }
    });
}
