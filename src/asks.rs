//! Counting only, one thread: who asks the network, what becomes of the
//! answer, and whether it was known. Changes nothing in the search.
#![allow(static_mut_refs)]

const MAX_PLIES: usize = crate::types::MAX_PLY + 8;

// How a node ends before or at the place where it needs an evaluation.
pub const DRAW: usize = 0;
pub const WINDOW: usize = 1;
pub const TABLE: usize = 2;
pub const NEAR: usize = 3;
pub const CHECK: usize = 4;
pub const TEST: usize = 5;
/// The parent asked for this node's evaluation just before it was entered.
pub const EARLY: usize = 6;
pub const KNOWN: usize = 7;
pub const ASKED: usize = 8;
pub const ENDS: [&str; 9] = ["draw", "window", "table cut", "near cut", "in check", "test", "asked by parent", "known by table", "asked"];

// Places that ask.
pub const MAIN: usize = 0;
pub const QUIET: usize = 1;
pub const AFTER: usize = 2;
pub const OTHER: usize = 3;
pub const PLACES: [&str; 4] = ["main", "quiescence", "after a move", "other"];

// What a node did with its evaluation.
pub const FATES: [&str; 12] = [
    "reverse futility", "null move", "probcut", "others as good", "a move cuts", "no move cuts", "none tried", "stopped",
    "stands pat", "capture cuts", "nothing tried", "captures fail",
];

pub const SIZES: usize = 9;
const BIG: usize = 24;

pub struct Tally {
    pub nodes: [[u64; 9]; 2],
    pub depths: [[u64; 9]; 8],
    pub after: [u64; 9],
    pub asked: [[u64; 8]; 4],
    pub lone_king: u64,
    /// By the innermost special search around the node: none, null, ProbCut, test.
    pub around: [[u64; 4]; 4],
    pub nodes_around: [u64; 4],
    /// Child of a pass: nodes, asked.
    pub passed: [u64; 2],
    /// By source (asked here, by the parent, known), depth and fate.
    pub fates: [[[u64; 12]; 8]; 3],
    /// Evaluation less beta, by place (main, quiescence), in steps.
    pub far: [[u64; 14]; 2],
    /// Known already: the same key, or another count of the fifty moves; from this search or an earlier one.
    pub again: [[[u64; 2]; 2]; 4],
    pub caches: [u64; SIZES],
    pub caches_after: [u64; SIZES],
    /// Views brought up to date: the position's own, those on the way there, rebuilt.
    pub own: [u64; 4],
    pub way: [u64; 4],
    pub built: [u64; 4],
    /// Own views that no later evaluation starts from, and that one does.
    pub lone: [u64; 4],
    pub shared: [u64; 4],
    /// The pass: the child's raw answer plus the parent's.
    pub pass_sum: [i64; 3],
    pub pass_far: [u64; 8],
    /// Decisions of the pass's child with the parent's answer instead, by the offset: same, more cuts, fewer cuts.
    pub pass_rfp: [[u64; 3]; 5],
    pub pass_pat: [[u64; 3]; 5],
    pub total: u64,
    pub pat: [bool; MAX_PLIES],
    heat: [i32; MAX_PLIES],
    table: Vec<i32>,
    mean: i32,
    rows: u64,
    out: Option<std::io::BufWriter<std::fs::File>>,

    // State.
    pub place: usize,
    pub ctx: usize,
    pub depth: i32,
    pub early: u64,
    pub raw: [i32; MAX_PLIES],
    fresh: [u8; MAX_PLIES],
    used: [bool; MAX_PLIES],
    search: u32,
    tables: Vec<Vec<u64>>,
    big: Vec<(u64, u32, u32)>,
}

static mut T: Option<Box<Tally>> = None;

pub fn t() -> &'static mut Tally {
    unsafe {
        T.get_or_insert_with(|| {
            // SAFETY: zeros are a valid value for everything but the vectors, which are written over.
            let mut b: Box<Tally> = Box::new(std::mem::MaybeUninit::zeroed().assume_init());
            std::ptr::write(&mut b.tables, (0..SIZES).map(|i| vec![0; 1 << (8 + 2 * i)]).collect());
            std::ptr::write(&mut b.big, vec![(0, 0, 0); 1 << BIG]);
            std::ptr::write(&mut b.out, None);
            std::ptr::write(&mut b.table, Vec::new());
            b
        })
    }
}

pub fn bucket(depth: i32) -> usize {
    match depth {
        ..=0 => 0,
        1..=3 => depth as usize,
        4..=5 => 4,
        6..=8 => 5,
        9..=13 => 6,
        _ => 7,
    }
}

/// The offsets tried for the pass, added to minus the parent's answer.
pub const OFFSETS: [i32; 5] = [-20, 0, 20, 40, 60];

impl Tally {
    /// A node of this kind (0 main, 1 quiescence) at a table key ends so.
    pub fn node(&mut self, kind: usize, depth: i32, end: usize, key: u64, passed: bool) -> usize {
        let early = self.early == key && key != 0;
        self.early = 0;
        let end = if early && end == KNOWN { EARLY } else { end };
        if early {
            self.after[end] += 1;
        }
        self.nodes[kind][end] += 1;
        self.depths[bucket(if kind == 1 { 0 } else { depth })][end] += 1;
        self.nodes_around[self.ctx] += 1;
        if passed {
            self.passed[0] += 1;
            self.passed[1] += (end == ASKED) as u64;
        }
        end
    }

    pub fn fate(&mut self, end: usize, depth: i32, fate: usize) {
        let source = match end {
            ASKED => 0,
            EARLY => 1,
            KNOWN => 2,
            _ => return,
        };
        self.fates[source][bucket(depth)][fate] += 1;
    }

    pub fn far(&mut self, kind: usize, lead: i32) {
        let steps = [-400, -200, -100, -50, -25, 0, 25, 50, 100, 150, 200, 400];
        self.far[kind][steps.iter().filter(|s| lead >= **s).count()] += 1;
    }

    /// The network is about to be asked.
    pub fn ask(&mut self, hash: u64, key: u64) {
        let place = self.place;
        self.total += 1;
        self.asked[place][bucket(self.depth)] += 1;
        self.around[place][self.ctx] += 1;
        let hash = hash | 1;
        for (i, table) in self.tables.iter_mut().enumerate() {
            let slot = &mut table[(hash >> 32) as usize & ((1 << (8 + 2 * i)) - 1)];
            let hit = *slot == hash;
            self.caches[i] += hit as u64;
            self.caches_after[i] += (hit && place == AFTER) as u64;
            *slot = hash;
        }
        let slot = &mut self.big[(hash >> 32) as usize & ((1 << BIG) - 1)];
        if slot.0 == hash {
            self.again[place][(slot.1 != key as u32) as usize][(slot.2 != self.search) as usize] += 1;
        }
        *slot = (hash, key as u32, self.search);
    }

    pub fn start(&mut self, game: bool) {
        self.search += 1;
        self.ctx = 0;
        self.early = 0;
        if game {
            // The hash table forgets, so what was known before does not count.
            self.big.fill((0, 0, 0));
            self.tables.iter_mut().for_each(|t| t.fill(0));
        }
    }

    pub fn pushed(&mut self, ply: usize) {
        let place = self.fresh[ply] as usize;
        if place != 0 {
            if self.used[ply] { self.shared[place - 1] += 1 } else { self.lone[place - 1] += 1 }
        }
        self.fresh[ply] = 0;
        self.used[ply] = false;
    }

    pub fn stepped(&mut self, ply: usize, views: usize, last: bool) {
        self.used[ply - 1] = true;
        if last {
            self.own[self.place] += views as u64;
            self.fresh[ply] = self.place as u8 + 1;
        } else {
            self.way[self.place] += views as u64;
        }
    }

    /// The child of a pass has answered `raw`; its parent had answered too.
    pub fn pass(&mut self, ply: usize, raw: i32) {
        let before = self.raw[ply - 1];
        if before == crate::types::NO_SCORE {
            return;
        }
        let d = raw + before;
        self.pass_sum[0] += 1;
        self.pass_sum[1] += d as i64;
        self.pass_sum[2] += d as i64 * d as i64;
        self.pass_far[[-50, -25, 0, 25, 50, 75, 100].iter().filter(|s| d >= **s).count()] += 1;
    }

    /// A decision "at least 0" with the lead it was made on.
    pub fn pass_decides(&mut self, pat: bool, ply: usize, raw: i32, lead: i32) {
        let before = self.raw[ply - 1];
        if before == crate::types::NO_SCORE {
            return;
        }
        for (i, offset) in OFFSETS.iter().enumerate() {
            let other = lead - raw + (offset - before);
            let how = match (lead >= 0, other >= 0) {
                (false, true) => 1,
                (true, false) => 2,
                _ => 0,
            };
            if pat { self.pass_pat[i][how] += 1 } else { self.pass_rfp[i][how] += 1 }
        }
    }

    /// What earlier passes have said of being on move: at this ply, two above, by
    /// the other side one above, by pawns and side, and on the whole.
    pub fn heats(&mut self, ply: usize, pawns: u64, stm: usize, row: &mut [i32; 27]) {
        const NONE: i32 = 9999;
        row[14] = self.heat[ply];
        row[15] = if ply >= 2 { self.heat[ply - 2] } else { NONE };
        row[16] = if ply >= 1 { self.heat[ply - 1] } else { NONE };
        if self.table.is_empty() {
            self.table = vec![NONE; 1 << 15];
        }
        row[17] = self.table[(pawns as usize & 0x3FFF) * 2 + stm];
        row[18] = self.mean / 64;
    }

    /// The pass that ends now is one of those written down, and of every fifth of them more is asked.
    pub fn due(&self) -> bool {
        (self.rows + 1) % 35 == 0
    }

    pub fn passed_with(&mut self, ply: usize, pawns: u64, stm: usize, row: &[i32; 27]) {
        use std::io::Write;
        if row[19] != crate::types::NO_SCORE {
            let heat = row[4] + row[19];
            self.heat[ply] = heat;
            self.mean += heat - self.mean / 64;
            let slot = &mut self.table[(pawns as usize & 0x3FFF) * 2 + stm];
            *slot = if *slot == 9999 { heat } else { *slot + (heat - *slot) / 4 };
        }
        self.rows += 1;
        if self.rows % 7 == 0 {
            if self.out.is_none() {
                let path = std::env::var("PASSES").expect("PASSES");
                self.out = Some(std::io::BufWriter::new(std::fs::File::create(path).unwrap()));
            }
            let line: Vec<String> = row.iter().map(|v| v.to_string()).collect();
            writeln!(self.out.as_mut().unwrap(), "{}", line.join(" ")).unwrap();
        }
    }

    pub fn print(&self) {
        if let Some(out) = &mut t().out {
            std::io::Write::flush(out).unwrap();
        }
        eprintln!("ASKS {{");
        macro_rules! show { ($($f:ident),*) => { $(eprintln!("\"{}\": {:?},", stringify!($f), self.$f);)* } }
        show!(nodes, depths, after, asked, lone_king, around, nodes_around, passed, fates, far, again, caches, caches_after, own, way, built, lone, shared, pass_sum, pass_far, pass_rfp, pass_pat);
        eprintln!("\"ends\": {ENDS:?}, \"places\": {PLACES:?}, \"fate_names\": {FATES:?},");
        eprintln!("\"total\": {}\n}}", self.total);
    }
}
