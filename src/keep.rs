//! Measurement only (SixLong): a shallower result meets a deeper one of the same position in
//! the table. Which of the two would have spared the next ten askers more nodes?
use crate::{search::Limits, tt::*, uci::Engine};
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct Word { depth: i32, score: i32, bound: u8 }
impl Word {
    fn answers(&self, depth: i32, alpha: i32, beta: i32) -> bool {
        self.depth >= depth
            && (self.bound == BOUND_EXACT
                || self.bound & BOUND_LOWER != 0 && self.score >= beta
                || self.bound & BOUND_UPPER != 0 && self.score <= alpha)
    }
}
struct Case { old: Word, new: Word, facts: [i32; 6], has: [Word; 2], open: [bool; 2], spared: [f64; 2], asked: i32, search: u32, men: i32 }
/// What one position's place in the table holds under each rule, over all searches.
const RULES: usize = 12;
const NAMES: [&str; RULES] = ["newest", "deeper4", "deeper2", "stay3", "stay7", "deeper2last", "stay2last", "stay3last", "stay5last", "stay7last", "stay15last", "stay31last"];
#[derive(Clone, Copy)]
struct Slot { word: Word, search: u32, open: bool, stayed: i32 }
const NONE: Slot = Slot { word: Word { depth: -1, score: 0, bound: 0 }, search: 0, open: false, stayed: 0 };
fn put(rule: usize, s: &mut Slot, n: Word, now: u32) {
    let o = s.word;
    let ago = now - s.search;
    let (margin, yields, far) = [(99, 9, 0), (4, 9999, 0), (2, 9999, 0), (2, 3, 0), (2, 7, 0), (2, 9999, 2), (2, 2, 2), (2, 3, 2), (2, 5, 2), (2, 7, 2), (2, 15, 2), (2, 31, 2)][rule];
    if o.depth >= 0 && ago <= far && n.depth + margin <= o.depth && s.stayed < yields {
        // It stays, but it could not answer.
        s.stayed += 1;
        s.search = now;
    } else {
        *s = Slot { word: n, search: now, open: false, stayed: 0 };
    }
}

#[derive(Default)]
struct State {
    slots: HashMap<u64, [Slot; RULES]>,
    spared: [f64; RULES],
    paid: f64,
    on: bool,
    search: u32,
    cases: HashMap<u64, Vec<Case>>,
    done: Vec<Case>,
    cost: Vec<(f64, f64)>,
    mask: u64,
}
static mut S: Option<Box<State>> = None;
#[allow(static_mut_refs)]
#[inline(always)]
fn s() -> &'static mut State {
    unsafe { S.as_mut().unwrap_unchecked() }
}
fn var(n: &str, d: f64) -> f64 {
    std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}
pub fn init() {
    unsafe { S = Some(Box::new(State { cost: vec![(1.0, 1.0); 130], mask: var("K_MASK", 3.0) as u64, ..State::default() })) };
}
#[inline(always)]
pub fn watched(key: u64) -> bool {
    let s = s();
    s.on && key & s.mask == 0
}
const ASKERS: i32 = 10;
/// The result of a search that somebody waited for.
pub fn result(key: u64, depth: i32, score: i32, bound: u8) {
    let s = s();
    if bound == BOUND_NONE { return; }
    let now = s.search;
    let slots = s.slots.entry(key).or_insert([NONE; RULES]);
    let n = Word { depth, score, bound };
    for (r, slot) in slots.iter_mut().enumerate() {
        if std::mem::take(&mut slot.open) || slot.word.depth < 0 {
            put(r, slot, n, now);
        }
    }
}
fn asks(key: u64, depth: i32, alpha: i32, beta: i32, real: Option<i32>) {
    let s = s();
    let (sum, n) = s.cost[depth.clamp(0, 129) as usize];
    let now = s.search;
    let Some(slots) = s.slots.get_mut(&key) else { return };
    let count = now >= 1;
    if count { s.paid += sum / n; }
    for (r, slot) in slots.iter_mut().enumerate() {
        slot.open = false;
        if slot.word.depth >= 0 && slot.word.answers(depth, alpha, beta) {
            if count { s.spared[r] += sum / n; }
        } else if let Some(score) = real {
            put(r, slot, Word { depth, score, bound: if score >= beta { BOUND_LOWER } else { BOUND_UPPER } }, now);
        } else {
            slot.open = true;
        }
    }
}
/// Two results of one position have met in the table.
pub fn met(key: u64, old: (i32, i32, u8, bool), new: (i32, i32, u8, bool), age: i32) {
    let s = s();
    let (o, n) = (Word { depth: old.0, score: old.1, bound: old.2 }, Word { depth: new.0, score: new.1, bound: new.2 });
    // Whoever waits for the result of its own search has it now.
    if let Some(v) = s.cases.get_mut(&key) {
        for c in v.iter_mut() {
            for k in 0..2 {
                if std::mem::take(&mut c.open[k]) && (k == 1 || n.depth >= c.has[0].depth) {
                    c.has[k] = n;
                }
            }
        }
    }
    if o.bound != BOUND_NONE && n.depth < o.depth {
        let facts = [age, o.bound as i32, n.bound as i32, old.3 as i32, new.3 as i32, 0];
        s.cases.entry(key).or_default().push(Case { old: o, new: n, facts, has: [o, n], open: [false; 2], spared: [0.0; 2], asked: 0, search: s.search, men: 0 });
    }
}
/// The first result of a position the table did not hold.
pub fn stored(key: u64, depth: i32, score: i32, bound: u8) {
    if let Some(v) = s().cases.get_mut(&key) {
        let n = Word { depth, score, bound };
        for c in v.iter_mut() {
            for k in 0..2 {
                if std::mem::take(&mut c.open[k]) && (k == 1 || n.depth >= c.has[0].depth) {
                    c.has[k] = n;
                }
            }
        }
    }
}
/// A search of this depth and window comes to the position; `real` is what the table answers.
pub fn asked(key: u64, depth: i32, alpha: i32, beta: i32, men: i32, real: Option<i32>) {
    asks(key, depth, alpha, beta, real);
    let s = s();
    let Some(v) = s.cases.get_mut(&key) else { return };
    let (sum, n) = s.cost[depth.clamp(0, 129) as usize];
    let mut i = 0;
    while i < v.len() {
        let c = &mut v[i];
        c.men = men;
        c.asked += 1;
        for k in 0..2 {
            c.open[k] = false;
            if c.has[k].answers(depth, alpha, beta) {
                c.spared[k] += sum / n;
            } else if let Some(score) = real {
                let w = Word { depth, score, bound: if score >= beta { BOUND_LOWER } else { BOUND_UPPER } };
                if k == 1 || depth >= c.has[0].depth {
                    c.has[k] = w;
                }
            } else {
                c.open[k] = true;
            }
        }
        if c.asked >= ASKERS {
            let c = v.swap_remove(i);
            s.done.push(c);
        } else {
            i += 1;
        }
    }
}
/// What a null-window search of this depth took that the table did not answer.
#[inline(always)]
pub fn took(depth: i32, nodes: u64) {
    let c = &mut s().cost[depth.clamp(0, 129) as usize];
    c.0 += nodes as f64;
    c.1 += 1.0;
}
#[inline(always)]
pub fn on() -> bool {
    s().on
}

/// keep FILE FIRST COUNT NODES
pub fn run(args: &[String]) {
    let n = |i: usize, d: u64| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let text = std::fs::read_to_string(&args[0]).unwrap();
    let nodes = n(3, 1_000_000);
    let mut e = Engine::new(var("K_HASH", 64.0) as usize, 1);
    for (i, line) in text.lines().enumerate().skip(n(1, 0) as usize).take(n(2, 1) as usize) {
        let (fen, moves) = line.split_once('|').unwrap();
        let moves: Vec<&str> = moves.split_whitespace().collect();
        e.new_game();
        init();
        for k in (0..=moves.len()).step_by(2) {
            s().on = true;
            s().search = k as u32 / 2;
            e.set_position(fen, &moves[..k]).unwrap();
            e.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
        }
        let st = s();
        st.on = false;
        // Cases of the second search to the last but one: a later search has asked them too.
        let last = moves.len() as u32 / 2;
        let mut sum: HashMap<[i32; 10], [f64; 5]> = HashMap::new();
        let left: Vec<Case> = st.cases.drain().flat_map(|(_, v)| v).collect();
        for c in st.done.drain(..).chain(left).filter(|c| c.search >= 1 && c.search < last) {
            let [age, ob, nb, opv, npv, _] = c.facts;
            // Do they say the same of the position, or can both not be true?
            let clash = ob == 2 && nb == 1 && c.old.score > c.new.score || ob == 1 && nb == 2 && c.old.score < c.new.score;
            let k = [age.min(3), ob, nb, opv, npv, clash as i32, (c.old.depth - c.new.depth).min(24), c.new.depth.min(20), if c.men == 0 { 0 } else { (c.men - 1) / 8 + 1 }, 0];
            let t = sum.entry(k).or_default();
            for (a, b) in t.iter_mut().zip([1.0, (c.asked > 0) as i32 as f64, c.spared[0], c.spared[1], (c.spared[0] - c.spared[1]).powi(2)]) {
                *a += b;
            }
        }
        println!("P {i}");
        for (k, v) in sum {
            println!("K {} {}", k[..9].iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" "), v.map(|x| format!("{x:.1}")).join(" "));
        }
        println!("G {:.0} {}", st.paid, st.spared.iter().zip(NAMES).map(|(x, n)| format!("{n}:{x:.0}")).collect::<Vec<_>>().join(" "));
        println!("E {i}");
    }
}
