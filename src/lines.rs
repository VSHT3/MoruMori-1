//! Opening lines the engine chooses itself, move by move from the start
//! position: nothing but our own search says which moves are good.
//!
//!   MoruMori-1 lines [count N] [nodes N] [seed N] [threads N] [moves] [tries FILE] [raw]
//!
//! prints a book of them, or with `raw` the lines as `datagen ... lines N`
//! begins games with them, level ones and repeated ones too.
//!
//! In every position of a line all legal moves are searched equally deep,
//! round after round one ply deeper, and those that fall behind are left out
//! (`judge`). The next move is drawn among the ones that are left, a better
//! move sooner than a worse one, and the more strictly the further the line
//! has come (`Taste`): many ways to begin, few ways to go wrong later.
//!
//! What `judge` finds in a position depends on nothing but the position, so
//! the threads share it (`Known`): a line costs new searches only from where
//! it leaves the lines before it, and is the same whoever draws it.

use crate::datagen::{Rng, search};
use crate::position::Position;
use crate::search::{Limits, Shared, Worker};
use crate::types::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// A line that has not ended so many plies after the longest that is drawn is
/// given up.
const BEYOND: usize = 3;
/// How moves are chosen.
#[derive(Clone, Copy)]
pub struct Taste {
    /// Nodes to spend on a position.
    nodes: u64,
    /// How many centipawns worse make a move e times rarer, at the first ply
    /// and from ply `COOL` on; in between it falls evenly.
    heat: [f64; 2],
    /// No move is played that loses more than this many centipawns.
    most_loss: i32,
    /// A line has at least so many plies, drawn anew for each between the two.
    plies: [usize; 2],
}
const COOL: usize = 12;
/// A book is made once and holds some thousand lines: the best we can do.
const FOR_A_BOOK: Taste = Taste { nodes: 40_000, heat: [8.0, 4.0], most_loss: 20, plies: [10, 17] };
/// The generator needs millions that differ, and a game costs it little: of
/// 20,000 lines 53 end where another did. With the book's lengths and a heat of
/// 12 and 7 it was 842, for about 3 centipawns less lost a move.
pub const FOR_GAMES: Taste = Taste { nodes: 1000, heat: [16.0, 10.0], most_loss: 35, plies: [12, 20] };
/// A line in which one side leads by more is no opening any more.
const MOST_LEAD: i32 = 150;
/// So many positions are remembered at most (some 100 bytes each).
const MOST_KNOWN: usize = 1 << 19;

/// Whether the line that ends at the position with this key is kept from
/// training, for examining networks on games from lines they never saw: one in
/// twenty. The rule must stay as it is, and with it the keys of `position.rs`.
pub fn set_aside(key: u64) -> bool {
    key % 20 == 0
}

/// What the search says of a position of a line.
struct Choice {
    /// Centipawns, for the side to move.
    score: i32,
    /// The moves worth playing and what each gives away, the best first.
    moves: Box<[(Move, i32)]>,
}

/// The positions judged so far, by their hash; common to all threads.
#[derive(Default)]
pub struct Known(Mutex<HashMap<u64, Arc<Choice>>>);

/// Makes the lines of one thread.
pub struct Lines {
    worker: Worker,
    known: Arc<Known>,
    taste: Taste,
    /// Where the lines of `draw` have ended.
    drawn: HashSet<u64>,
    /// Nodes spent, and positions judged for them.
    pub spent: u64,
    pub judged: u64,
}

/// A line under way: where it stands and the hashes of the positions before.
pub struct Line {
    pub pos: Position,
    pub history: Vec<u64>,
    moves: Vec<Move>,
}

impl Line {
    fn new() -> Line {
        Line { pos: Position::startpos(), history: Vec::with_capacity(512), moves: Vec::new() }
    }
}

impl Lines {
    pub fn new(known: Arc<Known>, taste: Taste) -> Lines {
        let mut worker = Worker::new(0, Shared::new(1, 1));
        worker.own_size = true;
        Lines { worker, known, taste, drawn: HashSet::new(), spent: 0, judged: 0 }
    }

    /// The line that `rng` draws for a game, not in check at its end; nothing
    /// if one side came to lead by too much on the way. A line that would end
    /// where an earlier one of this thread did, or at a position that is
    /// `set_aside`, goes on until it does not. `exam` asks for the latter
    /// alone: the line ends at the first of them that it meets at a length
    /// lines have, and there is none if it meets none.
    pub fn draw(&mut self, rng: &mut Rng, exam: bool) -> Option<Line> {
        let mut line = Line::new();
        let [shortest, longest] = self.taste.plies;
        let plies = if exam { shortest } else { self.length(rng) };
        let longest = if exam { longest } else { longest + BEYOND };
        loop {
            let ply = line.history.len();
            let end = ply >= plies && !line.pos.in_check() && set_aside(line.pos.hash) == exam;
            if end && self.drawn.insert(line.pos.hash) {
                return Some(line);
            }
            if ply >= longest {
                return None;
            }
            let choice = self.choice(&line.pos);
            self.step(&mut line, &choice, rng)?;
        }
    }

    /// How many plies a line is to have.
    fn length(&self, rng: &mut Rng) -> usize {
        let [shortest, longest] = self.taste.plies;
        shortest + rng.below(longest - shortest + 1)
    }

    /// Plays one move more.
    fn step(&mut self, line: &mut Line, choice: &Choice, rng: &mut Rng) -> Option<()> {
        if choice.score.abs() > MOST_LEAD {
            return None;
        }
        let ply = line.history.len();
        let [first, later] = self.taste.heat;
        let heat = first + (later - first) * ply.min(COOL) as f64 / COOL as f64;
        line.history.push(line.pos.hash);
        // Whole numbers, so that the last digit of `exp`, which differs
        // between systems, does not choose another move. A move back to where
        // the line has been leads nowhere.
        let weights: Vec<usize> = choice
            .moves
            .iter()
            .map(|&(mv, loss)| {
                let mut next = line.pos;
                next.make(mv);
                let back = line.history.contains(&next.hash);
                if back { 0 } else { ((-loss as f64 / heat).exp() * 65536.0) as usize }
            })
            .collect();
        let total: usize = weights.iter().sum();
        if total == 0 {
            return None;
        }
        let mut lot = rng.below(total);
        let chosen = weights.iter().position(|&w| {
            let hit = lot < w;
            lot = lot.wrapping_sub(w);
            hit
        })?;
        let mv = choice.moves[chosen].0;
        line.pos.make(mv);
        line.moves.push(mv);
        Some(())
    }

    fn choice(&mut self, pos: &Position) -> Arc<Choice> {
        if let Some(choice) = self.known.0.lock().unwrap().get(&pos.hash) {
            return choice.clone();
        }
        let choice = Arc::new(self.judge(pos));
        let mut known = self.known.0.lock().unwrap();
        if known.len() < MOST_KNOWN {
            known.insert(pos.hash, choice.clone());
        }
        choice
    }

    /// Searches all moves of `pos` equally deep. Those that mate or stalemate
    /// are no moves for an opening and count as not there.
    fn judge(&mut self, pos: &Position) -> Choice {
        self.worker.sh.tt.clear();
        self.worker.sh.stop.store(false, Relaxed);
        self.worker.clear();
        self.worker.keys.clear();
        self.judged += 1;
        let mut pos = *pos;
        // The same position on another way has another counter.
        pos.halfmove = 0;
        let mut left: Vec<(Move, Position, i32)> = Vec::with_capacity(48);
        for &mv in pos.legal_moves().as_slice() {
            let mut next = pos;
            next.make(mv);
            if next.legal_moves().len > 0 {
                left.push((mv, next, 0));
            }
        }
        self.worker.keys.push(pos.hash);
        let mut spent = 0;
        for depth in 2..MAX_PLY as i32 / 2 {
            for (_, next, score) in &mut left {
                self.worker.sh.tt.new_search();
                let limits = Limits { depth: Some(depth), silent: true, ..Limits::default() };
                let found = self.worker.iterate(next, &limits);
                *score = -found.score;
                spent += found.nodes;
            }
            left.sort_by_key(|&(_, _, score)| -score);
            let Some(best) = left.first().map(|m| m.2) else { break };
            let last = spent >= self.taste.nodes;
            // A shallow search errs more: it leaves out only what is far behind.
            let behind = self.taste.most_loss + if last { 0 } else { 160 / depth };
            left.retain(|&(_, _, score)| best - score <= behind);
            if last || left.len() == 1 {
                break;
            }
        }
        self.spent += spent;
        let score = left.first().map_or(0, |m| m.2);
        let moves = left.iter().map(|&(mv, _, s)| (mv, score - s)).filter(|m| m.1 <= self.taste.most_loss).collect();
        Choice { score, moves }
    }

    /// The score of a search of `nodes` that starts from nothing.
    fn afresh(&mut self, line: &Line, nodes: u64) -> i32 {
        self.worker.sh.tt.clear();
        self.worker.clear();
        search(&mut self.worker, &line.pos, &line.history, nodes, None, None).1
    }

    /// The line that `rng` draws for the book: it ends at
    /// the first ply, from the one drawn for it on, at which one side leads by
    /// 40 to 75 centipawns after 30,000 nodes and by less than 95 after
    /// 200,000. That is where a game tells two builds apart best (books v4 and
    /// v5, EXPERIMENTS.md).
    ///
    /// `tried` gets the end that a game of the generator would begin at, and
    /// its score there.
    fn for_book(&mut self, rng: &mut Rng, tried: &mut Option<(String, i32)>) -> Option<Line> {
        let mut line = Line::new();
        let plies = self.length(rng);
        loop {
            let choice = self.choice(&line.pos);
            let end = line.history.len() >= plies && !line.pos.in_check();
            if end && tried.is_none() {
                *tried = Some((line.pos.fen(), choice.score));
            }
            // The score that chose the moves tells already what cannot pass.
            if end
                && (25..=95).contains(&choice.score.abs())
                && (40..=75).contains(&self.afresh(&line, 30_000).abs())
                && self.afresh(&line, 200_000).abs() < 95
            {
                return Some(line);
            }
            if line.history.len() == self.taste.plies[1] + BEYOND {
                return None;
            }
            self.step(&mut line, &choice, rng)?;
        }
    }
}

/// Lines that have a position in common from this ply on are related: the
/// book takes no more than `KIN` of them.
const KIN_FROM: usize = 8;
const KIN: usize = 8;

/// Prints a book: `count` FENs of different positions, none of which another
/// line of the book passes through, in an order shuffled by the seed. The
/// book depends on count, nodes, seed and the build, not on the threads.
pub fn book(args: &[String]) {
    let (mut count, mut nodes, mut seed) = (6400usize, None, 1u64);
    let mut threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let (mut with_moves, mut raw, mut tries) = (false, false, None);
    let mut args = args.iter();
    while let Some(name) = args.next() {
        if name == "moves" {
            with_moves = true;
            continue;
        }
        if name == "raw" {
            raw = true;
            continue;
        }
        if name == "tries" {
            let file = args.next().map(std::fs::File::create);
            tries = Some(file.expect("tries needs a file").expect("cannot write the tries"));
            continue;
        }
        let value = args.next().and_then(|v| v.parse::<u64>().ok());
        match (name.as_str(), value) {
            ("count", Some(v)) => count = v as usize,
            ("nodes", Some(v)) => nodes = Some(v.max(1)),
            ("seed", Some(v)) => seed = v,
            ("threads", Some(v)) => threads = (v as usize).max(1),
            _ => {
                eprintln!("bad option '{name}'\nusage: MoruMori-1 lines [count N] [nodes N] [seed N] [threads N] [moves] [tries FILE] [raw]");
                std::process::exit(2);
            }
        }
    }

    let mut taste = if raw { FOR_GAMES } else { FOR_A_BOOK };
    taste.nodes = nodes.unwrap_or(taste.nodes);

    const BATCH: u64 = 512;
    let start = std::time::Instant::now();
    let known = Arc::new(Known::default());
    let (spent, judged) = (AtomicU64::new(0), AtomicU64::new(0));
    let mut book: Vec<Line> = Vec::with_capacity(count);
    // The ends of the lines in the book, and how many pass through a position.
    let (mut ends, mut passed) = (HashSet::new(), HashMap::<u64, usize>::new());
    let mut first = 0;
    while book.len() < count {
        let next = AtomicU64::new(first);
        let mut batch: Vec<(u64, Option<Line>, Option<(String, i32)>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..threads)
                .map(|_| {
                    let (next, spent, judged, known) = (&next, &spent, &judged, known.clone());
                    std::thread::Builder::new()
                        .stack_size(32 << 20)
                        .spawn_scoped(scope, move || {
                            let mut lines = Lines::new(known, taste);
                            let mut found = Vec::new();
                            loop {
                                let index = next.fetch_add(1, Relaxed);
                                if index >= first + BATCH {
                                    break;
                                }
                                let mut tried = None;
                                let mut rng = Rng(Rng(seed).next() ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
                                let line = if raw {
                                    lines.drawn.clear();
                                    lines.draw(&mut rng, false)
                                } else {
                                    lines.for_book(&mut rng, &mut tried)
                                };
                                found.push((index, line, tried));
                            }
                            spent.fetch_add(lines.spent, Relaxed);
                            judged.fetch_add(lines.judged, Relaxed);
                            found
                        })
                        .expect("failed to start a thread")
                })
                .collect();
            handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        batch.sort_by_key(|t| t.0);
        if let Some(file) = &mut tries {
            let ends = batch.iter().filter_map(|t| t.2.as_ref());
            let text: String = ends.map(|(fen, score)| format!("{fen} ; {score}\n")).collect();
            std::io::Write::write_all(file, text.as_bytes()).expect("cannot write the tries");
        }
        let mut found = 0;
        for line in batch.into_iter().filter_map(|t| t.1) {
            found += 1;
            let way = &line.history[KIN_FROM..];
            if book.len() == count {
                break;
            }
            if raw {
                book.push(line);
                continue;
            }
            if ends.contains(&line.pos.hash)
                || passed.contains_key(&line.pos.hash)
                || way.iter().any(|h| ends.contains(h) || passed.get(h).is_some_and(|&n| n >= KIN))
            {
                continue;
            }
            for &h in way {
                *passed.entry(h).or_default() += 1;
            }
            ends.insert(line.pos.hash);
            book.push(line);
        }
        first += BATCH;
        eprintln!(
            "{} lines of {first} tried, {found} of the last {BATCH} in the band; {} positions judged with {} nodes each, {:.0} s",
            book.len(),
            judged.load(Relaxed),
            spent.load(Relaxed) / judged.load(Relaxed).max(1),
            start.elapsed().as_secs_f64()
        );
    }

    let mut rng = Rng(seed);
    for i in (1..book.len()).rev() {
        book.swap(i, rng.below(i + 1));
    }
    for ply in 1..=taste.plies[1] + BEYOND {
        let there: Vec<u64> = book.iter().filter_map(|l| l.history.iter().chain([&l.pos.hash]).nth(ply).copied()).collect();
        let different = there.iter().collect::<HashSet<_>>().len();
        eprintln!("ply {ply:2}: {different} different positions in {} lines", there.len());
    }
    for line in &book {
        let moves: String = line.moves.iter().map(|m| format!(" {}", m.to_uci())).collect();
        println!("{}{}", line.pos.fen(), if with_moves { format!(" ;{moves}") } else { String::new() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` lines from one seed, with a memory that may know positions already.
    fn drawn(n: usize, seed: u64, exam: bool, known: &Arc<Known>) -> Vec<Line> {
        crate::tests::init();
        let known = known.clone();
        let draw = move || {
            let (mut lines, mut rng) = (Lines::new(known, Taste { nodes: 300, ..FOR_GAMES }), Rng(seed));
            (0..60 * n).filter_map(|_| lines.draw(&mut rng, exam)).take(n).collect()
        };
        std::thread::Builder::new().stack_size(32 << 20).spawn(draw).unwrap().join().unwrap()
    }

    fn keys(lines: &[Line]) -> Vec<u64> {
        lines.iter().map(|l| l.pos.hash).collect()
    }

    /// Every line can be played from the start position, lands where it says
    /// with the rights to castle that are left, and leaves a game to play.
    #[test]
    fn a_line_is_a_legal_opening() {
        for exam in [false, true] {
            let lines = drawn(40, 3, exam, &Arc::default());
            assert_eq!(lines.len(), 40);
            for line in &lines {
                let mut pos = Position::startpos();
                // King or rook has moved, or something has taken the rook.
                let mut touched = 0u64;
                for (&mv, &before) in line.moves.iter().zip(&line.history) {
                    assert!(pos.hash == before && pos.legal_moves().as_slice().contains(&mv));
                    touched |= 1 << mv.from() | 1 << mv.to();
                    pos.make(mv);
                }
                let fen = line.pos.fen();
                assert_eq!(fen, pos.fen());
                let homes = [(4, 7, 'K'), (4, 0, 'Q'), (60, 63, 'k'), (60, 56, 'q')];
                let rights: String =
                    homes.iter().filter(|&&(k, r, _)| touched & (1 << k | 1 << r) == 0).map(|h| h.2).collect();
                assert_eq!(fen.split(' ').nth(2), Some(if rights.is_empty() { "-" } else { &rights }), "{fen}");
                assert_eq!(Position::from_fen(&fen).unwrap().hash, pos.hash, "{fen}");
                assert!(!pos.in_check() && pos.legal_moves().len > 0 && set_aside(pos.hash) == exam, "{fen}");
                let plies = line.history.len();
                assert!((FOR_GAMES.plies[0]..=FOR_GAMES.plies[1] + BEYOND).contains(&plies) && line.moves.len() == plies, "{fen}");
                assert!(line.history.iter().all(|&h| h != pos.hash), "{fen}");
            }
        }
    }

    /// One seed gives the same lines whatever other threads found before.
    #[test]
    fn a_seed_gives_its_lines() {
        let known = Arc::default();
        let (first, other) = (keys(&drawn(30, 5, false, &known)), keys(&drawn(30, 6, false, &known)));
        assert_eq!(first, keys(&drawn(30, 5, false, &Arc::default())));
        assert_eq!(other, keys(&drawn(30, 6, false, &Arc::default())));
        assert!(first.iter().chain(&other).collect::<HashSet<_>>().len() > 55);
        assert_eq!(first.iter().collect::<HashSet<_>>().len(), first.len(), "a thread begins twice alike");
    }
}
