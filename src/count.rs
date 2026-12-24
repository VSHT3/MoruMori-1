//! Counting instrument: shadow history tables beside the real ones. Nothing
//! here belongs to the engine. Modes:
//!   count games <book> <first> <step> <games> <nodes> <out>  positions of self-play games
//!   count shadow <positions> <nodes> <out prefix>            shadow tables, asked while searching
//! Environment: T threads, BUDGET seconds, LANES the rules, RUN moves in a
//! row, HASH megabytes, RATE how rarely nodes are asked, LRATE late looks.

use crate::params::*;
use crate::position::Position;
use crate::search::{Limits, Shared, Worker};
use std::fmt::Write as _;
use std::io::{BufRead, Write as _};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex};

/// Rules tried side by side: the entries of one slot fill a cache line.
pub const L: usize = 32;
type Lane = [f32; L];
#[derive(Clone, Copy)]
#[repr(align(64))]
pub struct Entry([i16; L]);
const LIMIT: i32 = 16384;

macro_rules! keys {
    ($($name:ident = $default:expr;)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy)]
        pub enum K { $($name),* }
        const NAMES: &[(&str, f32)] = &[$((stringify!($name), $default)),*];
    };
}
keys! {
    // Everything, the reward, the penalty; the shares of the tables.
    all = 1.0; good = 1.0; bad = 1.0; rm = 1.0; rp = 1.0; rc = 1.0;
    // The step: own entry's pull, pull of the mean of all five, and the
    // temperature and centre of a step that follows the error of the sum.
    own = 1.0; lam = 0.0; temp = 0.0; mid = 0.0; top = 16384.0;
    // Which events: tried in vain at a node expected to cut, expected to
    // fail, on the principal variation; best and others of an exact node;
    // quiets before a capture that cut; first look passed and second failed;
    // both passed.
    vc = 0.0; va = 0.0; vp = 0.0; pb = 0.0; pr = 0.0; nq = 0.0; pf = 0.0; gs = 1.0;
    // Nodes of the singular test; swing and its share for the other tables.
    test = 1.0; swing = 1.0; so = 0.0; upset = 1.0;
    // Hash cuts: reward (continuation), reward (other tables), the early move
    // before it blamed, the late move before a hash failure praised.
    hh = 1.0; ho = 0.0; hb = 0.0; hu = 0.0;
    // Scales: first move, place, margin; instead of depth: flat, nodes,
    // depth without a cap; penalty by the depth of the look.
    gf = 1.0; gp = 0.0; gm = 0.0; bf = 1.0; bp = 0.0; bm = 0.0;
    flat = 0.0; nl = 0.0; dl = 0.0; look = 0.0; share = 0.0;
    // Kept from one search to the next (thousandths), and at every 2^20 nodes.
    keep = -1.0; keepo = 1000.0; mill = 1000.0;
}
const N_KEYS: usize = K::mill as usize + 1;

pub struct Rules {
    pub names: Vec<String>,
    p: [Lane; N_KEYS],
    any: [bool; N_KEYS],
}

pub static RULES: LazyLock<Rules> = LazyLock::new(|| {
    let text = std::env::var("LANES").unwrap_or_default();
    let mut p = [[0.0; L]; N_KEYS];
    for (k, (_, d)) in NAMES.iter().enumerate() {
        p[k] = [*d; L];
    }
    p[K::keep as usize] = [hist_keep() as f32 * 10.0; L];
    let first = p;
    let mut names = vec!["base".to_string()];
    for (i, rule) in text.split_whitespace().enumerate() {
        names.push(rule.to_string());
        for part in rule.split(',') {
            let (k, v) = part.split_once('=').unwrap();
            let k = NAMES.iter().position(|n| n.0 == k).unwrap_or_else(|| panic!("{k}?"));
            p[k][i + 1] = v.parse().unwrap();
        }
    }
    assert!(names.len() <= L, "{} rules", names.len());
    let any = std::array::from_fn(|k| p[k] != first[k]);
    Rules { names, p, any }
});

/// Where one quiet move's entries are.
#[derive(Clone, Copy)]
pub struct Slots {
    pub main: usize,
    pub pawn: usize,
    pub cont: [usize; 3],
}

/// A quiet move tried in vain.
#[derive(Clone, Copy, Default)]
pub struct Tried {
    pub slots: Option<Slots>,
    pub number: i32,
    pub look: i32,
    pub nodes: u64,
    pub short: i32,
    pub passed: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum End {
    QuietCut,
    NoisyCut,
    Exact,
    FailedCut,
    FailedAll,
    FailedPv,
}

pub struct Count {
    pub on: bool,
    pub frozen: bool,
    main: Vec<Entry>,
    pawn: Vec<Entry>,
    cont: Vec<Entry>,
    none: usize,
    rng: u64,
    pub gid: usize,
    pub sid: usize,
    pub rate: f64,
    pub lrate: f64,
    /// Asked nodes, and late looks.
    pub raw: [Vec<i16>; 2],
    pub mismatches: u64,
    pub compared: u64,
    next_mill: u64,
}

fn zeros(n: usize) -> Vec<Entry> {
    vec![Entry([0; L]); n]
}

impl Count {
    pub fn new() -> Count {
        Count {
            on: false,
            frozen: false,
            main: Vec::new(),
            pawn: Vec::new(),
            cont: Vec::new(),
            none: usize::MAX,
            rng: 0x1234_5678_9abc_def1,
            gid: 0,
            sid: 0,
            rate: 1.0,
            lrate: 1.0,
            raw: Default::default(),
            mismatches: 0,
            compared: 0,
            next_mill: 1 << 20,
        }
    }
    pub fn start(&mut self, main: usize, pawn: usize, cont: usize) {
        self.on = true;
        (self.main, self.pawn, self.cont) = (zeros(main), zeros(pawn), zeros(cont));
        self.none = cont - 768;
    }
    #[inline(always)]
    pub fn teaching(&self) -> bool {
        self.on && !self.frozen
    }
    pub fn draw(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 20
    }
    /// True once in `n` calls.
    pub fn lot(&mut self, n: f64) -> bool {
        (self.draw() as f64) < (1u64 << 44) as f64 / n
    }
    pub fn clear(&mut self, seed: u64) {
        for t in [&mut self.main, &mut self.pawn, &mut self.cont] {
            t.fill(Entry([0; L]));
        }
        self.rng = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    }

    fn fade(&mut self, main: K, others: K) {
        let r = &*RULES;
        for (table, k) in [(&mut self.main, main), (&mut self.pawn, others), (&mut self.cont, others)] {
            let keep = r.p[k as usize].map(|x| x as i32);
            if keep.iter().any(|&x| x != 1000) {
                for e in table {
                    for l in 0..L {
                        e.0[l] = (e.0[l] as i32 * keep[l] / 1000) as i16;
                    }
                }
            }
        }
    }
    pub fn new_search(&mut self) {
        self.next_mill = 1 << 20;
        self.fade(K::keep, K::keepo);
    }
    pub fn tick(&mut self, nodes: u64) {
        if nodes >= self.next_mill {
            self.next_mill += 1 << 20;
            if RULES.any[K::mill as usize] {
                self.fade(K::mill, K::mill);
            }
        }
    }

    /// The weighted sum of the five entries, before the division by 128.
    pub fn read(&self, s: &Slots) -> [i32; L] {
        let mut sum = [0i32; L];
        let of = |sum: &mut [i32; L], e: &Entry, w: i32| {
            for l in 0..L {
                sum[l] += e.0[l] as i32 * w;
            }
        };
        of(&mut sum, &self.main[s.main], hist_w_main());
        of(&mut sum, &self.pawn[s.pawn], hist_w_pawn());
        of(&mut sum, &self.cont[s.cont[0]], hist_w_one());
        of(&mut sum, &self.cont[s.cont[1]], hist_w_two());
        of(&mut sum, &self.cont[s.cont[2]], hist_w_four());
        sum
    }

    /// One lesson: `b` for each rule, the shares of the from-to, pawn and
    /// continuation tables.
    fn teach(&mut self, s: &Slots, mut b: Lane, share: [&Lane; 3]) {
        let r = &*RULES;
        let mut mean = [0i32; L];
        if r.any[K::lam as usize] || r.any[K::temp as usize] {
            let sum = self.read(s);
            let weights = hist_w_main() + hist_w_pawn() + hist_w_one() + hist_w_two() + hist_w_four();
            let (temp, mid) = (&r.p[K::temp as usize], &r.p[K::mid as usize]);
            for l in 0..L {
                mean[l] = sum[l] / weights;
                if temp[l] > 0.0 {
                    let p = 1.0 / (1.0 + (-(sum[l] as f32 / 128.0 - mid[l]) / temp[l]).exp());
                    b[l] *= 2.0 * if b[l] > 0.0 { 1.0 - p } else { p };
                }
            }
        }
        let (own, lam, top) = (&r.p[K::own as usize], &r.p[K::lam as usize], &r.p[K::top as usize]);
        let one = |e: &mut Entry, share: &Lane, m: i32, d: i32| {
            for l in 0..L {
                let x = (b[l] as i32 * m / d) as f32 * share[l];
                let x = (x as i32).clamp(-LIMIT, LIMIT);
                let v = e.0[l] as i32;
                let pull = (v as f32 * own[l] + mean[l] as f32 * lam[l]) as i32;
                let top = top[l] as i32;
                e.0[l] = (v + x - pull * x.abs() / LIMIT).clamp(-top, top) as i16;
            }
        };
        one(&mut self.main[s.main], share[0], 1, 1);
        if share[1].iter().any(|&x| x != 0.0) {
            one(&mut self.pawn[s.pawn], share[1], pawn_rate(), 128);
        }
        for i in s.cont {
            if i < self.none {
                one(&mut self.cont[i], share[2], cont_rate(), 128);
            }
        }
    }

    fn shares(&self) -> [Lane; 3] {
        let r = &*RULES;
        [r.p[K::rm as usize], r.p[K::rp as usize], r.p[K::rc as usize]]
    }

    pub fn swing(&mut self, s: &Slots, bonus: i32) {
        let r = &*RULES;
        let [mut m, mut p, mut c] = self.shares();
        let b = std::array::from_fn(|l| bonus as f32 * r.p[K::all as usize][l]);
        for l in 0..L {
            m[l] *= r.p[K::swing as usize][l];
            p[l] *= r.p[K::so as usize][l];
            c[l] *= r.p[K::so as usize][l];
        }
        if r.any[K::so as usize] {
            self.teach(s, b, [&m, &p, &c]);
        } else {
            let zero = [0.0; L];
            let none = Slots { cont: [usize::MAX; 3], ..*s };
            if r.any[K::lam as usize] || r.any[K::temp as usize] {
                // The sum has to be read: the true slots, with no share.
                self.teach(s, b, [&m, &zero, &zero]);
            } else {
                self.teach(&none, b, [&m, &zero, &zero]);
            }
        }
    }

    pub fn upset(&mut self, s: &Slots, bonus: i32, hash: bool) {
        let r = &*RULES;
        let k = if hash { K::hu } else { K::upset };
        if hash && !r.any[K::hu as usize] {
            return;
        }
        let b = std::array::from_fn(|l| bonus as f32 * r.p[K::all as usize][l] * r.p[k as usize][l]);
        let [m, p, c] = self.shares();
        self.teach(s, b, [&m, &p, &c]);
    }

    pub fn hash_cut(&mut self, s: &Slots, bonus: i32) {
        let r = &*RULES;
        let [mut m, mut p, mut c] = self.shares();
        let b = std::array::from_fn(|l| bonus as f32 * r.p[K::all as usize][l]);
        for l in 0..L {
            m[l] *= r.p[K::ho as usize][l];
            p[l] *= r.p[K::ho as usize][l];
            c[l] *= r.p[K::hh as usize][l];
        }
        self.teach(s, b, [&m, &p, &c]);
    }

    pub fn hash_blame(&mut self, s: &Slots, malus: i32) {
        let r = &*RULES;
        if r.any[K::hb as usize] {
            let b = std::array::from_fn(|l| -malus as f32 * r.p[K::all as usize][l] * r.p[K::hb as usize][l]);
            let [m, p, c] = self.shares();
            self.teach(s, b, [&m, &p, &c]);
        }
    }

    /// A node has ended: `best` is its best move if quiet, `malus_at` the
    /// penalty at a depth.
    #[allow(clippy::too_many_arguments)]
    pub fn node_end(
        &mut self,
        end: End,
        testing: bool,
        depth: i32,
        best: Option<Tried>,
        tried: &[Tried],
        bonus: i32,
        malus: i32,
        malus_at: impl Fn(i32) -> i32,
    ) {
        let r = &*RULES;
        let p = |k: K| &r.p[k as usize];
        let kind = match end {
            End::QuietCut => None,
            End::NoisyCut => Some(K::nq),
            End::Exact => Some(K::pr),
            End::FailedCut => Some(K::vc),
            End::FailedAll => Some(K::va),
            End::FailedPv => Some(K::vp),
        };
        let [m, pw, c] = self.shares();
        let node: Lane = std::array::from_fn(|l| p(K::all)[l] * if testing { p(K::test)[l] } else { 1.0 });
        if let (Some(b), true) = (best, matches!(end, End::QuietCut) || end == End::Exact && r.any[K::pb as usize]) {
            let far = (b.number - 1).clamp(0, 16) as f32 / 8.0;
            let margin = b.short.clamp(0, 200) as f32 / 100.0;
            let nodes = (b.nodes as f32 + 2.0).log2();
            let x = std::array::from_fn(|l| {
                let mut x = bonus as f32;
                if p(K::flat)[l] > 0.0 {
                    x = p(K::flat)[l];
                } else if p(K::nl)[l] > 0.0 {
                    x = p(K::nl)[l] * nodes;
                } else if p(K::dl)[l] > 0.0 {
                    x = p(K::dl)[l] * depth as f32;
                }
                x *= p(K::good)[l] * node[l] * (1.0 + p(K::gp)[l] * far) * (1.0 + p(K::gm)[l] * margin);
                x *= if b.number <= 1 { p(K::gf)[l] } else { 1.0 };
                x *= if b.passed { p(K::gs)[l] } else { 1.0 };
                x * if end == End::Exact { p(K::pb)[l] } else { 1.0 }
            });
            self.teach(&b.slots.unwrap(), x, [&m, &pw, &c]);
        }
        let need = kind.is_none_or(|k| r.any[k as usize]);
        let many = (tried.len() as f32).max(1.0);
        for t in tried {
            if !need && !(t.passed && r.any[K::pf as usize]) {
                continue;
            }
            let far = (t.number - 1).clamp(0, 16) as f32 / 8.0;
            let margin = t.short.clamp(0, 200) as f32 / 100.0;
            let nodes = (t.nodes as f32 + 2.0).log2();
            let by_look = malus_at(t.look + 1) as f32;
            let x = std::array::from_fn(|l| {
                let mut x = malus as f32;
                if p(K::flat)[l] > 0.0 {
                    x = p(K::flat)[l];
                } else if p(K::nl)[l] > 0.0 {
                    x = p(K::nl)[l] * nodes;
                } else if p(K::dl)[l] > 0.0 {
                    x = p(K::dl)[l] * depth as f32;
                } else if p(K::look)[l] > 0.0 {
                    x = by_look * p(K::look)[l];
                }
                x *= p(K::bad)[l] * node[l] * (1.0 + p(K::bp)[l] * far) * (1.0 + p(K::bm)[l] * margin);
                x *= if t.number <= 1 { p(K::bf)[l] } else { 1.0 };
                if p(K::share)[l] > 0.0 {
                    x *= (p(K::share)[l] / many).min(1.0);
                }
                let k = kind.map_or(1.0, |k| p(k)[l]);
                -x * (k + if t.passed { p(K::pf)[l] } else { 0.0 })
            });
            self.teach(&t.slots.unwrap(), x, [&m, &pw, &c]);
        }
    }
}

fn setting(name: &str, default: f64) -> f64 {
    std::env::var(name).map_or(default, |s| s.parse().unwrap())
}

/// Run `job(thread, i)` for i in 0..n on several threads with big stacks.
fn spread(n: usize, k: usize, job: impl Fn(usize, usize) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for t in 0..k {
            let (next, job) = (&next, &job);
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(s, move || {
                    loop {
                        let i = next.fetch_add(1, Relaxed);
                        if i >= n {
                            break;
                        }
                        job(t, i);
                    }
                })
                .unwrap();
        }
    });
}

fn games(a: &[String]) {
    let book: Vec<String> = std::fs::read_to_string(&a[0]).unwrap().lines().map(str::to_string).collect();
    let [first, step, n, nodes] = [1, 2, 3, 4].map(|i| a[i].parse::<usize>().unwrap());
    let out = Mutex::new(std::io::BufWriter::new(std::fs::File::create(&a[5]).unwrap()));
    spread(n, setting("T", 4.0) as usize, |_, g| {
        let line = first + g * step;
        let sh = Shared::new(16, 1);
        let mut w = Worker::new(0, sh.clone());
        let mut pos = Position::from_fen(&book[line % book.len()]).unwrap();
        let mut lines = String::new();
        let mut seen = std::collections::HashMap::new();
        for ply in 0..240 {
            if pos.legal_moves().len == 0 || pos.halfmove >= 100 || pos.is_insufficient_material() {
                break;
            }
            let c = seen.entry(pos.hash).or_insert(0);
            *c += 1;
            if *c == 3 {
                break;
            }
            sh.stop.store(false, Relaxed);
            sh.tt.new_search();
            let limits = Limits { soft_nodes: Some(nodes as u64), nodes: Some(nodes as u64 * 10), silent: true, ..Limits::default() };
            let r = w.iterate(&pos, &limits);
            let _ = writeln!(lines, "{line} {ply} {} {}", r.score, pos.fen());
            if r.score.abs() > 1200 {
                break;
            }
            w.keys.push(pos.hash);
            pos.make(r.best);
        }
        out.lock().unwrap().write_all(lines.as_bytes()).unwrap();
    });
}

/// Of each game, `run` moves of one side in a row, from a place drawn by its
/// number, while the game is open.
fn load(path: &str, run: usize) -> Vec<(usize, Vec<Position>)> {
    let mut all: Vec<(usize, Vec<Position>)> = Vec::new();
    for l in std::io::BufReader::new(std::fs::File::open(path).unwrap()).lines() {
        let l = l.unwrap();
        let mut f = l.splitn(4, ' ');
        let g: usize = f.next().unwrap().parse().unwrap();
        let _ply = f.next();
        let score: i32 = f.next().unwrap().parse().unwrap();
        if all.last().is_none_or(|x| x.0 != g) {
            all.push((g, Vec::new()));
        }
        if score.abs() <= 800 {
            all.last_mut().unwrap().1.push(Position::from_fen(f.next().unwrap()).unwrap());
        }
    }
    all.sort_by_key(|x| x.0.wrapping_mul(0x9E37_79B9) & 0xFFFF_FFFF);
    all.retain(|x| x.1.len() >= 2 * run);
    for (g, p) in &mut all {
        let spare = p.len() - 2 * run + 1;
        let from = (g.wrapping_mul(7919) + 13) % spare;
        *p = p[from..].iter().step_by(2).take(run).copied().collect();
    }
    all
}

fn shadow(a: &[String]) {
    let run = setting("RUN", 6.0) as usize;
    let games = load(&a[0], run);
    let nodes: u64 = a[1].parse().unwrap();
    let budget = setting("BUDGET", 1e9);
    let begin = std::time::Instant::now();
    let files = ["probe", "late"].map(|n| {
        Mutex::new(std::io::BufWriter::new(std::fs::File::create(format!("{}.{n}", a[2])).unwrap()))
    });
    std::fs::write(format!("{}.names", a[2]), RULES.names.join("\n")).unwrap();
    let k = setting("T", 4.0) as usize;
    let workers: Vec<Mutex<(std::sync::Arc<Shared>, Worker)>> = (0..k)
        .map(|_| {
            let sh = Shared::new(setting("HASH", 64.0) as usize, 1);
            let mut w = Worker::new(0, sh.clone());
            w.shadowing();
            w.c.rate = setting("RATE", 1.0);
            w.c.lrate = setting("LRATE", 1.0);
            Mutex::new((sh, w))
        })
        .collect();
    let totals = Mutex::new([0u64; 4]);
    spread(games.len(), k, |t, i| {
        if begin.elapsed().as_secs_f64() > budget {
            return;
        }
        let mut both = workers[t].lock().unwrap();
        let (sh, w) = &mut *both;
        sh.tt.clear();
        w.clear();
        w.c.clear(games[i].0 as u64 + 77);
        w.c.gid = games[i].0;
        let mut spent = 0;
        for (n, pos) in games[i].1.iter().enumerate() {
            sh.stop.store(false, Relaxed);
            sh.tt.new_search();
            w.keys.clear();
            w.c.sid = n;
            spent += w.iterate(pos, &Limits { nodes: Some(nodes), silent: true, ..Limits::default() }).nodes;
        }
        for (raw, file) in w.c.raw.iter_mut().zip(&files) {
            let bytes = unsafe { std::slice::from_raw_parts(raw.as_ptr().cast(), raw.len() * 2) };
            file.lock().unwrap().write_all(bytes).unwrap();
            raw.clear();
        }
        let mut t = totals.lock().unwrap();
        let more = [1, spent, std::mem::take(&mut w.c.compared), std::mem::take(&mut w.c.mismatches)];
        for (a, b) in t.iter_mut().zip(more) {
            *a += b;
        }
    });
    let [g, n, c, m] = *totals.lock().unwrap();
    println!("{g} games of {}, {n} nodes, {:.0} s; base lane against the real tables: {m} of {c} differ", games.len(), begin.elapsed().as_secs_f64());
}

pub fn run(a: &[String]) {
    match a[0].as_str() {
        "games" => games(&a[1..]),
        "shadow" => shadow(&a[1..]),
        _ => panic!("what?"),
    }
}
