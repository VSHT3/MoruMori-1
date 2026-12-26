//! Search recorded positions again with another budget (label study).
//!
//!   MoruMori-1 relabel IN.bin OUT.bin nodes N [threads T] [first A] [count C] [hash MB] [cold]
//!
//! Every 32-byte record of IN (layout above `datagen::pack`) in records
//! A..A+C is rebuilt, searched with a soft budget of N nodes (hard cap 8N,
//! as `datagen` does), and written to OUT unchanged except for bytes 24..26,
//! which get the new score from White's point of view. Nothing else moves:
//! the result, the flags (including the capture flag, which keeps saying
//! what the game's own search chose), the king squares and the ply.
//!
//! Beside OUT, `OUT.side` holds 8 bytes per record:
//!   0..4  nodes the search actually spent (u32)
//!   4..6  the network's static evaluation, White's point of view (i16)
//!   6     depth of the last completed iteration (u8)
//!   7     bit 0: the new best move is a capture or promotion
//!         bit 1: the position was reached by replaying its game
//!         bits 4..8: the castling rights it was searched with
//!
//! A record holds no castling rights, no en passant square, no fifty-move
//! counter and no history, but its game does: `Line` finds the moves from
//! each record to the next (only positions in check are left out between
//! them) and to the positions beside the game, and every position is
//! searched knowing all of that. What stays unknown is what came before the
//! first record of a game: where that says who may castle (byte 27, files
//! since 2026-12-25) it is believed, else king and rook at home are taken to
//! have their right, and a pawn that can be taken in passing is tried if
//! nothing else leads on. A record that cannot be reached starts the line anew;
//! the last line of output counts them.
//!
//! The search state is replayed the way `datagen` builds it, so that a
//! cheap budget gets the same help from the previous moves as it did when
//! the data was made: the positions of one game are searched in order on one
//! thread with an 8 MB table and the history tables kept across the game
//! and cleared at its start, and each side position (bit 3) is searched
//! right after the game position it was taken beside. That includes the
//! searches that wrote nothing: of the first position, which `datagen`
//! searches twice, and of those in check. Not replayed are the searches on
//! the way to a side position and those that found none, and side positions
//! get N nodes like the others, not `sibnodes`. So a file without side
//! positions gets most of its scores back from the engine, network and
//! budget that made it, and one with them does not. `cold` clears the table
//! and histories before every record instead. A game is what the trainer
//! takes it to be: the ply counter rising, side positions following as a
//! block, and a leaf (`leafstart`) always the first of a new one. Games are spread over the threads whole, so the output does not
//! depend on the number of threads.

use crate::datagen::{is_beside, is_leaf_start, pack, RECORD_SIZE, SIBLING_STEPS};
use crate::nnue;
use crate::position::{Position, BK, BQ, WK, WQ};
use crate::search::{Limits, Shared, Worker};
use crate::types::*;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

pub const SIDE_SIZE: usize = 8;

/// The position of a record. It gets the castling rights the record itself
/// names, or if it names none those of `rights` whose king and rook are at
/// home.
pub(crate) fn record_position(r: &[u8], rights: u8) -> Position {
    let told = r[27] >> 4;
    let rights = if told != 0 { told } else { rights };
    let occ = u64::from_le_bytes(r[0..8].try_into().unwrap());
    let mut board = [b'.'; 64];
    let (mut bits, mut i) = (occ, 0);
    while bits != 0 {
        let sq = pop_lsb(&mut bits);
        board[sq] = b"PNBRQKpnbrqk"[((r[8 + i / 2] >> (4 * (i & 1))) & 15) as usize];
        i += 1;
    }
    let mut fen = String::with_capacity(90);
    for rank in (0..8).rev() {
        let mut empty = 0;
        for file in 0..8 {
            match board[rank * 8 + file] {
                b'.' => empty += 1,
                c => {
                    if empty > 0 {
                        fen.push((b'0' + empty) as char);
                        empty = 0;
                    }
                    fen.push(c as char);
                }
            }
        }
        if empty > 0 {
            fen.push((b'0' + empty) as char);
        }
        if rank > 0 {
            fen.push('/');
        }
    }
    fen.push_str(if r[27] & 1 == 0 { " w -" } else { " b -" });
    for (flag, name) in [(WK, 'K'), (WQ, 'Q'), (BK, 'k'), (BQ, 'q')] {
        if rights & flag != 0 {
            fen.push(name);
        }
    }
    fen.push_str(" - 0 1");
    Position::read_fen(&fen, told != 0).unwrap_or_else(|e| panic!("bad record ({e}): {fen}"))
}

pub(crate) fn ply(r: &[u8]) -> u16 {
    u16::from_le_bytes([r[30], r[31]])
}

/// Start of every game in `data` (records), as the trainer's `look_ahead`
/// sees them, plus the end.
pub(crate) fn games(data: &[u8]) -> Vec<usize> {
    let n = data.len() / RECORD_SIZE;
    let rec = |i: usize| &data[i * RECORD_SIZE..(i + 1) * RECORD_SIZE];
    let mut starts = vec![0];
    for i in 1..n {
        let (a, b) = (rec(i - 1), rec(i));
        if is_leaf_start(b) || !is_beside(b) && (is_beside(a) || ply(b) <= ply(a)) {
            starts.push(i);
        }
    }
    starts.push(n);
    starts
}

fn shows(r: &[u8], pos: &Position) -> bool {
    pos.occ().to_le_bytes() == r[0..8] && pos.stm == (r[27] & 1) as usize && pack(pos, 0, 0)[8..24] == r[8..24]
}

/// Finds the moves that lead from `pos` to the position of record `r` in
/// `plies` plies and appends the positions after each of them to `path`.
/// `passed`: `pos` itself was not written. The generator writes every
/// position of a game that is not in check, so such a one is in check; on
/// the way to a position `beside` the game its reply can be a capture or
/// promotion instead (see `sibling`).
fn connect(pos: &Position, r: &[u8], plies: usize, beside: bool, passed: bool, path: &mut Vec<Position>) -> bool {
    let quiet = passed && !pos.in_check();
    if quiet && !beside {
        return false;
    }
    let occ = u64::from_le_bytes(r[0..8].try_into().unwrap());
    for &mv in pos.legal_moves().as_slice() {
        if quiet && !mv.is_noisy() {
            continue;
        }
        // The last move leaves its square empty and stands on another.
        if plies == 1 && !mv.is_castle() && (occ & bit(mv.from()) != 0 || occ & bit(mv.to()) == 0) {
            continue;
        }
        let mut next = *pos;
        next.make(mv);
        path.push(next);
        if if plies == 1 { shows(r, &next) } else { connect(&next, r, plies - 1, beside, true, path) } {
            return true;
        }
        path.pop();
    }
    false
}

/// Most plies between two records of a game that `Line` looks for moves
/// across: three checks answered by checks.
const LONGEST_GAP: usize = 4;

/// A game played again from its records: every position from the first record
/// on, those left out for being in check too.
pub(crate) struct Line {
    /// Game ply and position, by rising ply.
    pub(crate) positions: Vec<(u16, Position)>,
    /// Where the line had to start anew: no moves lead there from before.
    pub(crate) breaks: Vec<usize>,
}

impl Line {
    fn new(game: &[u8]) -> Line {
        Line::until(game, |_| false)
    }

    /// The line as far as `enough` asks for: it is shown the positions so far.
    pub(crate) fn until(game: &[u8], enough: impl Fn(&[(u16, Position)]) -> bool) -> Line {
        let mut line = Line { positions: Vec::with_capacity(game.len() / RECORD_SIZE), breaks: vec![0] };
        let mut path = Vec::new();
        for r in game.chunks_exact(RECORD_SIZE).filter(|r| !is_beside(r)) {
            if enough(&line.positions) {
                break;
            }
            let Some(&(at, last)) = line.positions.last() else {
                // A leaf is from a file that names the rights: none named, none there.
                let rights = if is_leaf_start(r) { 0 } else { WK | WQ | BK | BQ };
                line.positions.push((ply(r), record_position(r, rights)));
                continue;
            };
            let plies = (ply(r) - at) as usize;
            let i = line.positions.len() - 1;
            if let Some(from) = (plies <= LONGEST_GAP).then(|| line.lead(i, r, plies, false, &mut path)).flatten() {
                line.positions[i].1 = from;
                line.positions.extend(path.iter().enumerate().map(|(k, &p)| (at + 1 + k as u16, p)));
            } else {
                line.breaks.push(line.positions.len());
                line.positions.push((ply(r), record_position(r, last.castling)));
            }
        }
        line
    }

    /// Finds the moves from position number `i` of the line to that of record
    /// `r` (see `connect`), and gives the position they start from. It is the
    /// one in the line, but where the line starts a pawn may just have come
    /// two squares, and no record says so: if nothing else leads to `r`, it
    /// is tried with each such pawn to be taken in passing.
    pub(crate) fn lead(&self, i: usize, r: &[u8], plies: usize, beside: bool, path: &mut Vec<Position>) -> Option<Position> {
        path.clear();
        let pos = &self.positions[i].1;
        if connect(pos, r, plies, beside, false, path) {
            return Some(*pos);
        }
        if !self.breaks.contains(&i) || pos.ep != NO_SQ {
            return None;
        }
        let rank = if pos.stm == WHITE { 5 } else { 2 };
        (0..8).map(|file| rank * 8 + file).find_map(|sq| {
            let pos = pos.with_passant(sq)?;
            connect(&pos, r, plies, beside, false, path).then_some(pos)
        })
    }

    /// Puts into `keys` the hashes of the positions before number `at`, as
    /// far back as the moves are known.
    fn keys_before(&self, at: usize, keys: &mut Vec<u64>) {
        let start = self.breaks[self.breaks.partition_point(|&b| b <= at) - 1];
        keys.clear();
        keys.extend(self.positions[start..at].iter().map(|(_, p)| p.hash));
    }

    /// Where record `r` of this game stands in it.
    fn place(&self, r: &[u8]) -> Place {
        let find = |ply: u16| self.positions.binary_search_by_key(&ply, |&(p, _)| p);
        let mut keys = Vec::new();
        if !is_beside(r) {
            let at = find(ply(r)).expect("every record of the game is in its line");
            self.keys_before(at, &mut keys);
            return Place { from: at, keys, pos: self.positions[at].1, joined: at == 0 || !self.breaks.contains(&at) };
        }
        let mut path = Vec::new();
        for steps in 1..=SIBLING_STEPS {
            let Some(Ok(from)) = ply(r).checked_sub(steps as u16).map(find) else { continue };
            if self.lead(from, r, steps, true, &mut path).is_some() {
                self.keys_before(from + 1, &mut keys);
                let pos = path.pop().unwrap();
                keys.extend(path.iter().map(|p| p.hash));
                return Place { from, keys, pos, joined: true };
            }
        }
        let before = self.positions.partition_point(|&(p, _)| p < ply(r)).checked_sub(1);
        let pos = record_position(r, before.map_or(0, |b| self.positions[b].1.castling));
        Place { from: before.unwrap_or(0), keys, pos, joined: false }
    }
}

struct Place {
    /// Number in the line of the position itself, or for one beside the game
    /// of the position it was taken beside.
    from: usize,
    pos: Position,
    /// The hashes of the positions before it, as far back as the moves are known.
    keys: Vec<u64>,
    /// Moves lead to it.
    joined: bool,
}

pub(crate) fn relabel_game(worker: &mut Worker, game: &mut [u8], side: &mut [u8], nodes: u64, cold: bool) {
    worker.sh.tt.clear();
    worker.clear();
    let line = Line::new(game);
    let places: Vec<Place> = game.chunks_exact(RECORD_SIZE).map(|r| line.place(r)).collect();
    // A position of the game comes before those beside it, as in the file.
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.sort_by_key(|&i| places[i].from);
    let search = |worker: &mut Worker, pos: &Position| {
        worker.sh.stop.store(false, Relaxed);
        worker.sh.tt.new_search();
        let limits = Limits { soft_nodes: Some(nodes), nodes: Some(nodes * 8), silent: true, ..Limits::default() };
        worker.iterate(pos, &limits)
    };
    let mut searched = 0;
    for i in order {
        let Place { from, pos, ref keys, joined } = places[i];
        let r = &mut game[i * RECORD_SIZE..(i + 1) * RECORD_SIZE];
        if cold {
            worker.sh.tt.clear();
            worker.clear();
        } else {
            // What was searched and not written: the first position once more,
            // to see whether the opening is fit to play, and those in check.
            for n in searched..(from + is_beside(r) as usize).max(1) {
                line.keys_before(n, &mut worker.keys);
                search(worker, &line.positions[n].1);
            }
            searched = searched.max(from + 1);
        }
        worker.keys.clone_from(keys);
        let res = search(worker, &pos);
        let white = |s: i32| if pos.stm == WHITE { s } else { -s };
        r[24..26].copy_from_slice(&(white(res.score).clamp(-32000, 32000) as i16).to_le_bytes());
        let eval = nnue::network().map_or(0, |net| nnue::evaluate_fresh(net, &pos));
        let s = &mut side[i * SIDE_SIZE..(i + 1) * SIDE_SIZE];
        s[0..4].copy_from_slice(&(res.nodes.min(u32::MAX as u64) as u32).to_le_bytes());
        s[4..6].copy_from_slice(&(white(eval).clamp(-32000, 32000) as i16).to_le_bytes());
        s[6] = res.depth.clamp(0, 255) as u8;
        s[7] = res.best.is_noisy() as u8 | (joined as u8) << 1 | pos.castling << 4;
    }
}

pub fn run(args: &[String]) {
    let (Some(input), Some(output)) = (args.first(), args.get(1)) else {
        eprintln!(
            "usage: MoruMori-1 relabel IN.bin OUT.bin nodes N [threads T] [first A] [count C] [hash MB] [cold]\n\
             \x20      search every record again with N nodes; OUT gets the new scores, OUT.side\n\
             \x20      the nodes spent and the static evaluation (see src/relabel.rs)"
        );
        std::process::exit(2);
    };
    let (mut nodes, mut threads, mut first, mut count, mut hash, mut cold) = (0u64, 1usize, 0u64, u64::MAX, 8usize, false);
    let mut i = 2;
    while i < args.len() {
        if args[i] == "cold" {
            cold = true;
            i += 1;
            continue;
        }
        let value = args.get(i + 1).and_then(|v| v.parse::<u64>().ok());
        match (args[i].as_str(), value) {
            ("nodes", Some(v)) => nodes = v.max(1),
            ("threads", Some(v)) => threads = (v as usize).max(1),
            ("first", Some(v)) => first = v,
            ("count", Some(v)) => count = v,
            ("hash", Some(v)) => hash = (v as usize).max(1),
            (name, _) => {
                eprintln!("bad option '{name}'");
                std::process::exit(2);
            }
        }
        i += 2;
    }
    if nodes == 0 {
        eprintln!("relabel: give a budget (nodes N)");
        std::process::exit(2);
    }
    let mut data = std::fs::read(input).unwrap_or_else(|e| {
        eprintln!("cannot read {input}: {e}");
        std::process::exit(1);
    });
    let total = (data.len() / RECORD_SIZE) as u64;
    let first = first.min(total) as usize;
    let last = (first as u64).saturating_add(count).min(total) as usize;
    data.truncate(last * RECORD_SIZE);
    data.drain(..first * RECORD_SIZE);
    let n = last - first;
    let starts = games(&data);
    eprintln!(
        "relabel: records {first}..{last} of {input} ({} games), {nodes} nodes, {threads} threads, {hash} MB, {}, network {}",
        starts.len() - 1,
        if cold { "cold" } else { "state kept through each game" },
        if nnue::network().is_some() { "loaded" } else { "none (hand-written evaluation)" }
    );

    // Each game is its own slice of the data, searched whole by one thread.
    let mut side = vec![0u8; n * SIDE_SIZE];
    let mut jobs: Vec<(&mut [u8], &mut [u8])> = Vec::with_capacity(starts.len());
    {
        let (mut d, mut s) = (data.as_mut_slice(), side.as_mut_slice());
        for w in starts.windows(2) {
            let len = w[1] - w[0];
            let (dg, dr) = d.split_at_mut(len * RECORD_SIZE);
            let (sg, sr) = s.split_at_mut(len * SIDE_SIZE);
            jobs.push((dg, sg));
            (d, s) = (dr, sr);
        }
    }
    let jobs: Vec<Mutex<(&mut [u8], &mut [u8])>> = jobs.into_iter().map(Mutex::new).collect();
    let next = AtomicUsize::new(0);
    let done = AtomicU64::new(0);
    let start = std::time::Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let (jobs, next, done) = (&jobs, &next, &done);
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(scope, move || {
                    let mut worker = Worker::new(0, Shared::new(hash, 1));
                    loop {
                        let j = next.fetch_add(1, Relaxed);
                        let Some(job) = jobs.get(j) else { break };
                        let mut job = job.lock().unwrap();
                        let (game, side) = &mut *job;
                        relabel_game(&mut worker, game, side, nodes, cold);
                        let records = (game.len() / RECORD_SIZE) as u64;
                        let before = done.fetch_add(records, Relaxed);
                        if (before + records) / 20000 != before / 20000 {
                            eprintln!(
                                "relabel: {} of {n} records, {:.0} s",
                                before + records,
                                start.elapsed().as_secs_f64()
                            );
                        }
                    }
                })
                .expect("failed to start a relabel thread");
        }
    });
    drop(jobs);
    let spent: u64 =
        side.chunks_exact(SIDE_SIZE).map(|s| u32::from_le_bytes(s[0..4].try_into().unwrap()) as u64).sum();
    let alone = side.chunks_exact(SIDE_SIZE).filter(|s| s[7] & 2 == 0).count();
    std::fs::write(output, &data).unwrap_or_else(|e| {
        eprintln!("cannot write {output}: {e}");
        std::process::exit(1);
    });
    let side_path = format!("{output}.side");
    std::fs::write(&side_path, &side).unwrap_or_else(|e| {
        eprintln!("cannot write {side_path}: {e}");
        std::process::exit(1);
    });
    let secs = start.elapsed().as_secs_f64();
    println!(
        "relabel: {n} records, {spent} nodes ({:.0} per record), {secs:.1} s, {:.0} nodes/s, {alone} records not reached from the ones before, wrote {output} and {side_path}",
        spent as f64 / n.max(1) as f64,
        spent as f64 / secs
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datagen::{EXPLORED_FLAG, Rng, SIBLING_FLAG, fischer_start};

    /// Random games from the start position, from Chess960 starts and from
    /// double Fischer-random ones, written as `datagen` writes
    /// them, come back with the rights, en passant square, fifty-move
    /// counter and history they had, and so do positions beside them.
    #[test]
    fn records_get_their_game_back() {
        crate::tests::init();
        let mut state = 0x1234_5678_9ABC_DEF1u64;
        let mut below = |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 33) as usize % n
        };
        let (mut castling, mut passant, mut gaps, mut far) = (0, 0, 0, 0);
        let (mut same, mut parents, mut all) = (0, 0, 0);
        let mut rng = Rng(960);
        for n in 0..300 {
            let start = if n % 3 == 0 { Position::startpos() } else { fischer_start(&mut rng, n % 3 == 1) };
            let (mut pos, mut keys) = (start, Vec::new());
            let (mut game, mut side) = (Vec::new(), Vec::new());
            let (mut truth, mut side_truth) = (Vec::new(), Vec::new());
            for _ in 0..150 {
                let moves = pos.legal_moves();
                if moves.len == 0 {
                    break;
                }
                if pos.in_check() {
                    gaps += 1;
                } else {
                    game.extend_from_slice(&pack(&pos, 0, keys.len()));
                    truth.push((pos, keys.clone(), keys.len()));
                }
                let parent = keys.len();
                keys.push(pos.hash);
                // One step to the side, on while a check or a capture is pending.
                let (mut p, mut k) = (pos, keys.clone());
                p.make(moves.get(below(moves.len)));
                for step in 0..SIBLING_STEPS {
                    let replies = p.legal_moves();
                    if replies.len == 0 {
                        break;
                    }
                    let reply = replies.get(below(replies.len));
                    if !p.in_check() && !reply.is_noisy() {
                        let mut r = pack(&p, 0, k.len());
                        r[27] |= SIBLING_FLAG | EXPLORED_FLAG;
                        side.extend_from_slice(&r);
                        side_truth.push((p, k, parent));
                        far += (step > 0) as usize;
                        break;
                    }
                    k.push(p.hash);
                    p.make(reply);
                }
                pos.make(moves.get(below(moves.len)));
            }
            game.extend_from_slice(&side);
            truth.append(&mut side_truth);
            let line = Line::new(&game);
            for (r, (pos, keys, parent)) in game.chunks_exact(RECORD_SIZE).zip(&truth) {
                let Place { from, pos: p, keys: found, joined } = line.place(r);
                assert!(joined, "{}", pos.fen());
                parents += (line.positions[from].0 as usize == *parent) as usize;
                assert_eq!((p.castling, p.ep, p.hash), (pos.castling, pos.ep, pos.hash));
                same += (found == *keys && p.halfmove == pos.halfmove) as usize;
                all += 1;
                castling += (p.castling != 0) as usize;
                passant += (p.ep != NO_SQ) as usize;
            }
        }
        assert!(castling > 1000 && passant > 100 && gaps > 100 && far > 100, "{castling} {passant} {gaps} {far}");
        // Now and then two ways lead over a check, or to the side, to one
        // position, and the records do not tell which was taken.
        assert!(same * 100 > all * 95, "{same} of {all}");
        assert!(parents * 100 > all * 95, "{parents} of {all}");
    }

    /// A leaf with king and rook at home and no right named has none; the same
    /// record of another game may be from a file that names no rights.
    #[test]
    fn a_leaf_has_the_rights_it_names() {
        crate::tests::init();
        for (fen, rights) in [("r3k2r/8/8/8/8/8/8/R3K2R w - - 0 1", 0), ("r3k2r/8/8/8/8/8/8/R3K2R w Kq - 0 1", WK | BQ)] {
            let mut r = pack(&Position::from_fen(fen).unwrap(), 0, 50);
            r[27] |= SIBLING_FLAG;
            assert_eq!(Line::new(&r).positions[0].1.castling, rights, "{fen}");
            r[27] &= !SIBLING_FLAG;
            assert_eq!(Line::new(&r).positions[0].1.castling, if rights == 0 { 15 } else { rights }, "{fen}");
        }
    }

    /// The bytes that only the trainer reads: the kings, the score within
    /// its 16 bits, a result to be filled in, the ply.
    #[test]
    fn records_tell_kings_and_score() {
        for (n, pos) in crate::slow::games(500, 7).iter().enumerate() {
            let score = n as i32 * 142 - 35_000;
            let r = pack(pos, score, n);
            assert_eq!((r[28] as usize, r[29] as usize), (pos.king_sq(WHITE), pos.king_sq(BLACK)), "{}", pos.fen());
            assert_eq!(i16::from_le_bytes([r[24], r[25]]) as i32, score.clamp(-32_000, 32_000));
            assert_eq!((r[26], r[27], ply(&r)), (1, pos.stm as u8 | pos.castling << 4, n as u16));
        }
    }
}
