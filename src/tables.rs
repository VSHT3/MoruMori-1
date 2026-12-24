//! Endgame tables of our own: the value of every position with four men or
//! fewer, from the rules of chess alone. A measuring tool, not a part of the
//! engine (EXPERIMENTS.md, "Our own endgame tables").
//!
//! The squares of all men but one are fixed and the last one, Black's king,
//! stands on all 64 at once: a set of positions is a bitboard of his squares,
//! and one step of the calculation treats 64 positions. White is the side
//! with more; positions with the colours changed over are turned round.
//!
//! The calculation goes by plies from the ends. A side to move wins in k
//! plies if a move leads to a position lost in k - 1, and has lost in k if
//! every move leads to one won in at most k - 1. Captures and pawn moves lead
//! to positions known before (tables of fewer men, a promoted pawn, a pawn
//! farther on) and set the fifty-move counter back, so they are ends too, and
//! the plies count to the next of them or to mate: a win stands with a
//! counter of c if c + plies <= 100. No castling rights.

use crate::attacks::*;
use crate::position::Position;
use crate::types::*;
use std::collections::HashMap;

const WON: usize = 0;
const LOST: usize = 1;

/// Where White's king and the men beside the kings stand.
#[derive(Clone, Copy)]
struct Place {
    king: usize,
    at: [usize; 3],
}

/// The positions of one material. A bitboard of the squares of Black's king
/// for every way to place the others.
pub struct Table {
    /// Piece codes beside the kings, White's first, the dearest first.
    men: Vec<usize>,
    pawns: bool,
    /// By side to move, won and lost for it. A position in which it could
    /// take the king counts as won, so that nobody may leave his king in check.
    sets: [[Vec<u64>; 2]; 2],
    /// Plies to mate or the next capture or pawn move, by side to move,
    /// place and square of Black's king.
    plies: [Vec<u8>; 2],
    /// The most plies that any win takes.
    pub longest: usize,
}

pub struct Tables {
    known: HashMap<Vec<usize>, Table>,
    /// Pawns may be taken in passing (off only to compare with others).
    passing: bool,
}

/// The value for the side to move: 1, 0, -1, and the plies of a win or loss.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Value {
    pub result: i32,
    pub plies: usize,
}

fn mirrored(b: u64) -> u64 {
    b.swap_bytes().reverse_bits()
}

/// A set of squares after `sq ^ turn` for each of them.
fn turned(b: u64, turn: usize) -> u64 {
    let b = if turn & 7 != 0 { mirrored(b) } else { b };
    if turn & 56 != 0 { b.swap_bytes() } else { b }
}

/// The squares a king's step away from the set.
fn steps(b: u64) -> u64 {
    let sides = b << 1 & !FILE_A | b >> 1 & !FILE_H;
    let row = b | sides;
    sides | row << 8 | row >> 8
}

fn bits(mut b: u64) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || (b != 0).then(|| pop_lsb(&mut b)))
}

fn occupied(men: &[usize], p: &Place) -> u64 {
    p.at[..men.len()].iter().fold(bit(p.king), |o, &s| o | bit(s))
}

/// Squares on which Black's king is attacked. He never shields them himself.
fn checks_black(men: &[usize], p: &Place) -> u64 {
    let occ = occupied(men, p);
    let mut set = king_attacks(p.king);
    for (i, &m) in men.iter().enumerate().filter(|&(_, &m)| m < 6) {
        set |= if m == PAWN { pawn_attacks(WHITE, p.at[i]) } else { piece_attacks(m, p.at[i], occ) };
    }
    set
}

/// Squares of Black's king with which White's is attacked: he may stand
/// between it and a rook.
fn checks_white(men: &[usize], p: &Place) -> u64 {
    let occ = occupied(men, p);
    let mut set = king_attacks(p.king);
    for (i, &m) in men.iter().enumerate().filter(|&(_, &m)| m >= 6) {
        let s = p.at[i];
        let reach = if m == 6 + PAWN { pawn_attacks(BLACK, s) } else { piece_attacks(m - 6, s, occ) };
        if reach & bit(p.king) != 0 {
            set |= !between(s, p.king);
        }
    }
    set
}

fn checks(men: &[usize], p: &Place, stm: usize) -> u64 {
    if stm == WHITE { checks_black(men, p) } else { checks_white(men, p) }
}

/// White is the side with more men, or as many and the dearer.
fn in_order(men: &[usize]) -> bool {
    let side = |c: usize| men.iter().filter(|&&m| m / 6 == c).map(|&m| m % 6).collect::<Vec<_>>();
    let (w, b) = (side(WHITE), side(BLACK));
    (w.len(), w) >= (b.len(), b)
}

impl Table {
    fn empty(men: &[usize]) -> Table {
        let pawns = men.iter().any(|m| m % 6 == PAWN);
        let size = (if pawns { 64 } else { 16 }) << (6 * men.len());
        let sets = || [vec![0; size], vec![0; size]];
        Table { men: men.to_vec(), pawns, sets: [sets(), sets()], plies: [vec![0; size * 64], vec![0; size * 64]], longest: 0 }
    }

    /// The number of a place, and how the board was turned for it: without
    /// pawns White's king goes to the quarter by a1, with them the pawns to
    /// the lesser of their two mirror images; equal men stand in order.
    fn index(&self, p: &Place) -> (usize, usize) {
        let n = self.men.len();
        let turn = if self.pawns {
            let side = |c: usize| {
                (0..n).filter(|&i| self.men[i] == c * 6 + PAWN).fold(0u64, |b, i| b | bit(p.at[i]))
            };
            let (w, b) = (side(WHITE), side(BLACK));
            if (mirrored(w), mirrored(b)) < (w, b) { 7 } else { 0 }
        } else {
            (if file_of(p.king) > 3 { 7 } else { 0 }) | (if rank_of(p.king) > 3 { 56 } else { 0 })
        };
        let king = p.king ^ turn;
        let mut at = p.at;
        for s in &mut at[..n] {
            *s ^= turn;
        }
        for i in 1..n {
            for j in (1..=i).rev() {
                if self.men[j] == self.men[j - 1] && at[j] < at[j - 1] {
                    at.swap(j, j - 1);
                }
            }
        }
        let first = if self.pawns { king } else { rank_of(king) * 4 + file_of(king) };
        (at[..n].iter().fold(first, |i, &s| i << 6 | s), turn)
    }

    fn place(&self, index: usize) -> Place {
        let n = self.men.len();
        let mut p = Place { king: index >> (6 * n), at: [0; 3] };
        for i in 0..n {
            p.at[i] = index >> (6 * (n - 1 - i)) & 63;
        }
        if !self.pawns {
            p.king = p.king / 4 * 8 + p.king % 4;
        }
        p
    }

    fn read(&self, stm: usize, kind: usize, p: &Place) -> u64 {
        let (i, turn) = self.index(p);
        turned(self.sets[stm][kind][i], turn)
    }

    pub fn name(&self) -> String {
        let side = |c: usize| {
            let men = self.men.iter().filter(|&&m| m / 6 == c).map(|&m| b"PNBRQ"[m % 6] as char);
            format!("K{}", men.collect::<String>())
        };
        format!("{}v{}", side(WHITE), side(BLACK))
    }
}

/// What a move of the man `i` to another square needs: squares on which
/// Black's king would be in its way (never White's: he would be in check).
fn way(men: &[usize], from: usize, to: usize, i: usize) -> u64 {
    if men[i] < 6 { 0 } else { between(from, to) | bit(to) }
}

/// Arrays needed only while a table is made, by side to move.
struct Work {
    /// Positions that can come up.
    valid: [Vec<u64>; 2],
    /// Not lost, by a capture or pawn move or because it is stalemate.
    safe: [Vec<u64>; 2],
    /// No legal move.
    stuck: [Vec<u64>; 2],
    /// Collected for the next ply.
    fresh: [[Vec<u64>; 2]; 2],
}

impl Tables {
    /// The table of a position's men, made if need be with all it leads to.
    pub fn make(&mut self, men: &[usize]) {
        let mut men = men.to_vec();
        men.sort_by_key(|&m| (m / 6, 5 - m % 6));
        if !in_order(&men) {
            for m in &mut men {
                *m = (*m + 6) % 12;
            }
            men.sort_by_key(|&m| (m / 6, 5 - m % 6));
        }
        if men.is_empty() || self.known.contains_key(&men) {
            return;
        }
        for i in 0..men.len() {
            // One is taken, or promotes.
            let mut fewer = men.clone();
            fewer.remove(i);
            self.make(&fewer);
            if men[i] % 6 == PAWN {
                for pt in KNIGHT..=QUEEN {
                    let mut other = men.clone();
                    other[i] = men[i] / 6 * 6 + pt;
                    self.make(&other);
                }
            }
        }
        let table = self.calculate(&men);
        self.known.insert(men, table);
    }

    /// Won and lost for `stm` with these men, for every square of Black's
    /// king. Those standing in check with the other side to move are won.
    fn read(&self, men: &[usize], p: &Place, stm: usize) -> [u64; 2] {
        if men.is_empty() {
            return [king_attacks(p.king), 0];
        }
        let mut order = [0, 1, 2];
        let n = men.len();
        order[..n].sort_by_key(|&i| (men[i] / 6, 5 - men[i] % 6));
        let sorted: Vec<usize> = order[..n].iter().map(|&i| men[i]).collect();
        if in_order(&sorted) {
            let mut q = *p;
            for (k, &i) in order[..n].iter().enumerate() {
                q.at[k] = p.at[i];
            }
            let table = &self.known[&sorted];
            let (index, turn) = table.index(&q);
            return [WON, LOST].map(|kind| turned(table.sets[stm][kind][index], turn));
        }
        // The colours changed over: the kings too, so square by square.
        order[..n].sort_by_key(|&i| (1 - men[i] / 6, 5 - men[i] % 6));
        let sorted: Vec<usize> = order[..n].iter().map(|&i| (men[i] + 6) % 12).collect();
        let table = &self.known[&sorted];
        let mut q = Place { king: 0, at: [0; 3] };
        for (k, &i) in order[..n].iter().enumerate() {
            q.at[k] = p.at[i] ^ 56;
        }
        let mut sets = [0; 2];
        for s in 0..64 {
            q.king = s ^ 56;
            for kind in [WON, LOST] {
                sets[kind] |= (table.read(stm ^ 1, kind, &q) >> (p.king ^ 56) & 1) << s;
            }
        }
        sets
    }

    fn calculate(&self, men: &[usize]) -> Table {
        let mut t = Table::empty(men);
        let size = t.sets[0][0].len();
        let pair = || [vec![0u64; size], vec![0u64; size]];
        let mut w = Work { valid: pair(), safe: pair(), stuck: pair(), fresh: [pair(), pair()] };
        // Places by how far the pawns have come: those farther on first.
        let mut groups: Vec<Vec<usize>> = vec![Vec::new(); 1 + 6 * men.len()];
        'places: for index in 0..size {
            let p = t.place(index);
            let mut seen = bit(p.king);
            let mut come = 0;
            for (i, &m) in men.iter().enumerate() {
                let rank = relative_rank(m / 6, p.at[i]);
                if seen & bit(p.at[i]) != 0 || m % 6 == PAWN && (rank == 0 || rank == 7) {
                    continue 'places;
                }
                seen |= bit(p.at[i]);
                come += if m % 6 == PAWN { rank } else { 0 };
            }
            if t.index(&p) == (index, 0) {
                groups[come].push(index);
            }
        }
        for group in groups.iter().rev() {
            self.calculate_group(&mut t, &mut w, group);
        }
        t
    }

    fn calculate_group(&self, t: &mut Table, w: &mut Work, group: &[usize]) {
        for &i in group {
            let p = t.place(i);
            let occ = occupied(&t.men, &p);
            for stm in [WHITE, BLACK] {
                let illegal = checks(&t.men, &p, stm);
                t.sets[stm][WON][i] = illegal;
                w.valid[stm][i] = !occ & !illegal;
            }
        }
        // new[side to move][won or lost]: what the last ply added.
        let mut new: [[Vec<(usize, u64)>; 2]; 2] = Default::default();
        let mut at_once = [Vec::new(), Vec::new()];
        for &i in group {
            for stm in [WHITE, BLACK] {
                let (won, mated) = self.ends(t, w, i, stm);
                if won != 0 {
                    at_once[stm].push((i, won));
                }
                if mated != 0 {
                    new[stm][LOST].push((i, mated));
                }
            }
        }
        for stm in [WHITE, BLACK] {
            for &(i, set) in &new[stm][LOST] {
                t.sets[stm][LOST][i] |= set;
            }
        }
        for ply in 1..=100 {
            let mut touched: [[Vec<usize>; 2]; 2] = Default::default();
            for stm in [WHITE, BLACK] {
                for kind in [WON, LOST] {
                    // Won: a move leads to a lost one. Perhaps lost: a move
                    // leads to a newly won one.
                    for &(i, set) in &new[stm ^ 1][kind ^ 1] {
                        before(t, i, set, stm, |j, set| {
                            let set = set & w.valid[stm][j];
                            if set != 0 {
                                if w.fresh[stm][kind][j] == 0 {
                                    touched[stm][kind].push(j);
                                }
                                w.fresh[stm][kind][j] |= set;
                            }
                        });
                    }
                }
                if ply == 1 {
                    for &(j, set) in &at_once[stm] {
                        if w.fresh[stm][WON][j] == 0 {
                            touched[stm][WON].push(j);
                        }
                        w.fresh[stm][WON][j] |= set;
                    }
                    for &j in group {
                        if w.fresh[stm][LOST][j] == 0 {
                            touched[stm][LOST].push(j);
                        }
                        w.fresh[stm][LOST][j] = w.valid[stm][j];
                    }
                }
            }
            for stm in [WHITE, BLACK] {
                for kind in [WON, LOST] {
                    new[stm][kind].clear();
                    for &j in &touched[stm][kind] {
                        let set = std::mem::take(&mut w.fresh[stm][kind][j]) & !t.sets[stm][WON][j] & !t.sets[stm][LOST][j];
                        let set = if kind == WON { set } else { no_escape(t, w, j, set, stm) };
                        if set != 0 {
                            new[stm][kind].push((j, set));
                        }
                    }
                }
            }
            let mut any = false;
            for stm in [WHITE, BLACK] {
                for kind in [WON, LOST] {
                    for &(j, set) in &new[stm][kind] {
                        t.sets[stm][kind][j] |= set;
                        for s in bits(set) {
                            t.plies[stm][j * 64 + s] = ply as u8;
                        }
                        any = true;
                    }
                }
            }
            if !any {
                break;
            }
            t.longest = t.longest.max(ply);
        }
    }

    /// The captures and pawn moves of place `i`: the positions won by one of
    /// them, and those that are mate. Enters the safe and the stuck ones.
    fn ends(&self, t: &Table, w: &mut Work, i: usize, stm: usize) -> (u64, u64) {
        let men = &t.men[..];
        let p = t.place(i);
        let occ = occupied(men, &p);
        let them = stm ^ 1;
        let (mut won, mut safe, mut can) = (0, 0, 0);
        // A move to positions with these sets, for the squares of Black's king
        // in `from`; a quiet one says only that there is a move.
        const QUIET: [u64; 2] = [!0, 0];
        let mut leads = |sets: [u64; 2], legal: u64, from: u64| {
            won |= sets[LOST] & from;
            safe |= !sets[WON] & from;
            can |= legal & from;
        };
        let without = |gone: usize, q: &Place| {
            let mut left = men.to_vec();
            left.remove(gone);
            let mut r = *q;
            r.at.copy_within(gone + 1.., gone);
            (left, r)
        };
        let theirs: Vec<usize> = (0..men.len()).filter(|&j| men[j] / 6 == them).collect();
        // The king.
        if stm == WHITE {
            for to in bits(king_attacks(p.king)) {
                let q = Place { king: to, ..p };
                if let Some(&j) = theirs.iter().find(|&&j| p.at[j] == to) {
                    let (left, r) = without(j, &q);
                    leads(self.read(&left, &r, them), !checks(&left, &r, them), !0);
                } else if occ & bit(to) == 0 {
                    leads(QUIET, !checks(men, &q, them), !0);
                }
            }
        } else {
            leads(QUIET, steps(!checks(men, &p, them) & !occ), !0);
            for &j in &theirs {
                let (left, r) = without(j, &p);
                let spread = |set: u64| if set & bit(p.at[j]) != 0 { !0 } else { 0 };
                let sets = self.read(&left, &r, them).map(spread);
                leads(sets, spread(!checks(&left, &r, them)), king_attacks(p.at[j]));
            }
        }
        for (k, &m) in men.iter().enumerate().filter(|&(_, &m)| m / 6 == stm) {
            let from = p.at[k];
            if m % 6 != PAWN {
                for to in bits(piece_attacks(m % 6, from, occ)) {
                    let mut q = p;
                    q.at[k] = to;
                    if let Some(&j) = theirs.iter().find(|&&j| p.at[j] == to) {
                        let (left, r) = without(j, &q);
                        leads(self.read(&left, &r, them), !checks(&left, &r, them), !way(men, from, to, k));
                    } else if occ & bit(to) == 0 {
                        leads(QUIET, !checks(men, &q, them), !way(men, from, to, k));
                    }
                }
                continue;
            }
            let ahead = |s: usize| if stm == WHITE { s + 8 } else { s - 8 };
            // To `to`, where the man `gone` of the others stands.
            let mut pawn_to = |to: usize, gone: Option<usize>, clear: u64| {
                let kinds = if relative_rank(stm, to) == 7 { KNIGHT..=QUEEN } else { PAWN..=PAWN };
                for pt in kinds {
                    let mut q = p;
                    q.at[k] = to;
                    let mut now = men.to_vec();
                    now[k] = stm * 6 + pt;
                    if let Some(j) = gone {
                        now.remove(j);
                        q.at.copy_within(j + 1.., j);
                    }
                    let sets = self.read_or(t, &now, &q, them);
                    leads(sets, !checks(&now, &q, them), clear);
                }
            };
            for &j in &theirs {
                if pawn_attacks(stm, from) & bit(p.at[j]) != 0 {
                    pawn_to(p.at[j], Some(j), !0);
                }
            }
            let one = ahead(from);
            if occ & bit(one) != 0 {
                continue;
            }
            pawn_to(one, None, !bit(one));
            if relative_rank(stm, from) != 1 || occ & bit(ahead(one)) != 0 {
                continue;
            }
            let two = ahead(one);
            let mut q = p;
            q.at[k] = two;
            let (index, turn) = t.index(&q);
            let mut sets = [WON, LOST].map(|kind| turned(t.sets[them][kind][index], turn));
            let legal = !checks(men, &q, them);
            // Taken in passing.
            let (mut taken, mut held) = (0, 0);
            for &j in theirs.iter().filter(|&&j| men[j] % 6 == PAWN && self.passing) {
                if pawn_attacks(them, p.at[j]) & bit(one) == 0 {
                    continue;
                }
                let mut after = q;
                after.at[j] = one;
                let (left, r) = without(k, &after);
                let reply = self.read(&left, &r, stm);
                let allowed = !checks(&left, &r, stm);
                sets[WON] |= allowed & reply[LOST];
                taken |= allowed;
                held |= allowed & !reply[WON];
            }
            if taken != 0 {
                let stuck = turned(w.stuck[them][index], turn);
                sets[LOST] = sets[LOST] & !taken | (sets[LOST] | stuck) & taken & !held;
            }
            leads(sets, legal, !(bit(one) | bit(two)));
        }
        let valid = w.valid[stm][i];
        let stuck = valid & !can;
        let mated = stuck & checks(men, &p, them);
        w.stuck[stm][i] = stuck;
        w.safe[stm][i] = safe | stuck & !mated;
        (won & valid, mated)
    }

    /// `read`, also from the table that is being made.
    fn read_or(&self, t: &Table, men: &[usize], p: &Place, stm: usize) -> [u64; 2] {
        if men == t.men {
            let (index, turn) = t.index(p);
            return [WON, LOST].map(|kind| turned(t.sets[stm][kind][index], turn));
        }
        self.read(men, p, stm)
    }

    /// The value of a position for the side to move with its counter at 0;
    /// none if its table is missing or a side may castle.
    pub fn value(&self, pos: &Position) -> Option<Value> {
        if pos.castling != 0 {
            return None;
        }
        if pos.ep != NO_SQ {
            return self.by_moves(pos);
        }
        let mut men = Vec::new();
        let mut p = Place { king: 0, at: [0; 3] };
        let count = pos.occ().count_ones() as usize - 2;
        if count == 0 {
            return Some(Value { result: 0, plies: 0 });
        }
        if count > 3 {
            return None;
        }
        for turn in [0, 56] {
            men.clear();
            let side = |c: usize| if turn == 0 { c } else { c ^ 1 };
            for c in [WHITE, BLACK] {
                for pt in (PAWN..=QUEEN).rev() {
                    for s in bits(pos.piece_bb(side(c), pt)) {
                        p.at[men.len()] = s ^ turn;
                        men.push(c * 6 + pt);
                    }
                }
            }
            if !in_order(&men) {
                continue;
            }
            p.king = pos.king_sq(side(WHITE)) ^ turn;
            let table = self.known.get(&men)?;
            let (index, more) = table.index(&p);
            let king = pos.king_sq(side(BLACK)) ^ turn ^ more;
            let stm = side(pos.stm);
            let is = |kind: usize| table.sets[stm][kind][index] >> king & 1 != 0;
            let result = is(WON) as i32 - is(LOST) as i32;
            return Some(Value { result, plies: table.plies[stm][index * 64 + king] as usize });
        }
        None
    }

    /// The value from those after each move.
    pub fn by_moves(&self, pos: &Position) -> Option<Value> {
        let moves = pos.legal_moves();
        if moves.len == 0 {
            return Some(Value { result: -(pos.in_check() as i32), plies: 0 });
        }
        let mut best: Option<Value> = None;
        for &m in moves.as_slice() {
            let mut next = *pos;
            next.make(m);
            let v = self.value(&next)?;
            let resets = m.is_capture() || type_of(pos.board[m.from()] as usize) == PAWN;
            let v = Value { result: -v.result, plies: if resets { 1 } else { v.plies + 1 } };
            let v = if v.result == 0 || v.plies > 100 { Value { result: 0, plies: 0 } } else { v };
            // The quickest win, the slowest loss; a loss by a move that sets
            // the counter back takes at least that ply.
            let rank = |v: &Value| v.result * 1000 - v.result * v.plies as i32;
            if best.is_none_or(|b| rank(&v) > rank(&b)) {
                best = Some(v);
            }
        }
        best
    }

    /// The value with the position's own counter.
    pub fn now(&self, pos: &Position) -> Option<i32> {
        let v = self.value(pos)?;
        Some(if v.plies + pos.halfmove as usize > 100 { 0 } else { v.result })
    }
}

/// The places from which a move of `stm` that is neither a capture nor a
/// pawn's leads to place `i`, each with the squares of Black's king.
fn before(t: &Table, i: usize, set: u64, stm: usize, mut found: impl FnMut(usize, u64)) {
    let p = t.place(i);
    let occ = occupied(&t.men, &p);
    let mut enter = |q: &Place, set: u64| {
        if set != 0 {
            let (j, turn) = t.index(q);
            found(j, turned(set, turn));
        }
    };
    if stm == WHITE {
        for from in bits(king_attacks(p.king) & !occ) {
            enter(&Place { king: from, ..p }, set);
        }
    } else {
        enter(&p, steps(set));
    }
    for (k, &m) in t.men.iter().enumerate().filter(|&(_, &m)| m / 6 == stm && m % 6 != PAWN) {
        for from in bits(piece_attacks(m % 6, p.at[k], occ) & !occ) {
            let mut q = p;
            q.at[k] = from;
            enter(&q, set & !way(&t.men, p.at[k], from, k));
        }
    }
}

/// Those of `set` from which every move of `stm` leads to a won position
/// for the other side.
fn no_escape(t: &Table, w: &Work, i: usize, set: u64, stm: usize) -> u64 {
    let mut left = set & !w.safe[stm][i];
    if left == 0 {
        return 0;
    }
    let p = t.place(i);
    let occ = occupied(&t.men, &p);
    let them = stm ^ 1;
    if stm == WHITE {
        for to in bits(king_attacks(p.king) & !occ) {
            left &= t.read(them, WON, &Place { king: to, ..p });
        }
    } else {
        left &= !steps(!t.sets[them][WON][i] & !occ);
    }
    for (k, &m) in t.men.iter().enumerate().filter(|&(_, &m)| m / 6 == stm && m % 6 != PAWN) {
        if left == 0 {
            return 0;
        }
        for to in bits(piece_attacks(m % 6, p.at[k], occ) & !occ) {
            let mut q = p;
            q.at[k] = to;
            left &= t.read(them, WON, &q) | way(&t.men, p.at[k], to, k);
        }
    }
    left
}

/// Every material with `count` men beside the kings.
fn materials(count: usize) -> Vec<Vec<usize>> {
    fn add(men: &mut Vec<usize>, count: usize, found: &mut Vec<Vec<usize>>) {
        if men.len() == count {
            if in_order(men) {
                found.push(men.clone());
            }
            return;
        }
        for m in 0..12 {
            let key = |m: usize| (m / 6, 5 - m % 6);
            if m % 6 != KING && men.last().is_none_or(|&l| key(l) <= key(m)) {
                men.push(m);
                add(men, count, found);
                men.pop();
            }
        }
    }
    let mut found = Vec::new();
    add(&mut Vec::new(), count, &mut found);
    found
}

impl Table {
    /// Won, drawn and lost positions with `stm` to move, on the whole board.
    fn counts(&self, stm: usize) -> [u64; 3] {
        let mut count = [0; 3];
        self.each(|t, i, p, valid| {
            let copies = if !t.pawns {
                4
            } else {
                let q = Place { king: p.king ^ 7, at: p.at.map(|s| s ^ 7) };
                if t.index(&q) == (i, 7) { 2 } else { 1 }
            };
            let of = |set: u64| (set & valid[stm]).count_ones() as u64 * copies;
            let [won, lost] = [WON, LOST].map(|kind| of(t.sets[stm][kind][i]));
            count[0] += won;
            count[1] += of(!0) - won - lost;
            count[2] += lost;
        });
        count
    }

    /// Calls `f` with every place and its legal squares of Black's king by
    /// side to move.
    fn each(&self, mut f: impl FnMut(&Table, usize, Place, [u64; 2])) {
        for i in 0..self.sets[0][0].len() {
            let p = self.place(i);
            let occ = occupied(&self.men, &p);
            let bad = |k: usize| self.men[k] % 6 == PAWN && [0, 7].contains(&rank_of(p.at[k]));
            if occ.count_ones() as usize == self.men.len() + 1
                && !(0..self.men.len()).any(bad)
                && self.index(&p) == (i, 0)
            {
                f(self, i, p, [WHITE, BLACK].map(|stm| !occ & !checks(&self.men, &p, stm)));
            }
        }
    }

    fn position(&self, p: &Place, king: usize, stm: usize) -> Position {
        let mut board = [b'1'; 64];
        board[p.king] = b'K';
        board[king] = b'k';
        for (k, &m) in self.men.iter().enumerate() {
            board[p.at[k]] = b"PNBRQKpnbrqk"[m];
        }
        let ranks: Vec<_> = board.chunks(8).rev().map(|r| std::str::from_utf8(r).unwrap()).collect();
        Position::from_fen(&format!("{} {} - - 0 1", ranks.join("/"), ["w", "b"][stm])).unwrap()
    }
}

/// Compares every `step`th position of a table with what its moves lead to,
/// by the engine's own move generator; returns how many it looked at.
fn check(tables: &Tables, t: &Table, step: usize) -> usize {
    let (mut n, mut looked) = (0, 0);
    t.each(|t, _, p, valid| {
        for stm in [WHITE, BLACK] {
            for king in bits(valid[stm]) {
                n += 1;
                if n % step == 0 {
                    let pos = t.position(&p, king, stm);
                    let (told, found) = (tables.value(&pos), tables.by_moves(&pos));
                    let same = told == found || told.zip(found).is_some_and(|(a, b)| a.result == 0 && b.result == 0);
                    assert!(same, "{}: {told:?}, but its moves say {found:?}", pos.fen());
                    looked += 1;
                }
            }
        }
    });
    looked
}

/// How our search does where the truth is known: positions out of games, one
/// FEN a line after a word and the number of its game.
fn judge(tables: &mut Tables, path: &str, nodes: u64) {
    use crate::search::{Limits, Shared, Worker};
    use std::sync::atomic::Ordering::Relaxed;
    let text = std::fs::read_to_string(path).expect("no such file");
    let mut worker = Worker::new(0, Shared::new(16, 1));
    let (mut game, mut seen) = (String::new(), std::collections::HashSet::new());
    let mut rows: std::collections::BTreeMap<String, [usize; 9]> = Default::default();
    for line in text.lines() {
        let mut words = line.splitn(3, ' ');
        let (kind, number, fen) = (words.next().unwrap(), words.next().unwrap(), words.next().unwrap());
        let pos = Position::from_fen(fen).unwrap();
        if kind != "few" || pos.occ().count_ones() > 4 || !seen.insert(fen.to_string()) {
            continue;
        }
        let men: Vec<usize> = bits(pos.occ()).map(|s| pos.board[s] as usize).filter(|m| m % 6 != KING).collect();
        tables.make(&men);
        if number != game {
            game = number.to_string();
            worker.sh.tt.clear();
            worker.clear();
        }
        let Some(truth) = tables.now(&pos) else { continue };
        worker.keys.clear();
        worker.sh.stop.store(false, Relaxed);
        worker.sh.tt.new_search();
        let found = worker.iterate(&pos, &Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
        let mut next = pos;
        next.make(found.best);
        let after = -tables.now(&next).unwrap();
        let mut sides = men.clone();
        sides.sort_by_key(|&m| (m / 6, 5 - m % 6));
        let name = |c: usize| sides.iter().filter(|&&m| m / 6 == c).map(|&m| b"PNBRQ"[m % 6] as char).collect::<String>();
        let (w, b) = (name(WHITE), name(BLACK));
        let row = rows.entry(if in_order(&sides) { format!("K{w}vK{b}") } else { format!("K{b}vK{w}") }).or_default();
        let score = found.score;
        row[0] += 1;
        row[(2 - truth) as usize] += 1;
        row[4] += (after < truth) as usize;
        row[5] += (truth == 1 && score < 100) as usize;
        row[6] += (truth == 0 && score.abs() >= 100) as usize;
        row[7] += (truth == -1 && score > -100) as usize;
        row[8] += (truth == 0 && score.abs() >= 300) as usize;
        if after < truth || truth == 1 && score < 100 || truth == -1 && score > -100 {
            println!("{} : {truth}, score {score}, {} leads to {after}", pos.fen(), found.best.to_uci());
        }
    }
    println!("material  positions  won  drawn  lost | moves that give away, won under +100, drawn 100 or more, lost over -100, drawn 300 or more");
    let mut sum = [0; 9];
    for (name, row) in &rows {
        println!("{name:9} {row:?}");
        for (a, b) in sum.iter_mut().zip(row) {
            *a += b;
        }
    }
    println!("all       {sum:?}");
}

/// `tables make MEN [check STEP] [list STEP] [write DIR]`: every table with up to MEN men;
/// `tables judge FILE NODES`: our search against them.
pub fn run(args: &[String]) {
    let word = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let number = |i: usize| word(i).parse::<usize>().ok();
    let option = |name: &str| args.iter().position(|a| a == name).map(|i| i + 1);
    let mut tables = Tables { known: HashMap::new(), passing: option("write").is_none() };
    if let ("judge", Some(nodes)) = (word(0), number(2)) {
        let path = word(1).to_string();
        std::thread::Builder::new().stack_size(32 << 20).spawn(move || judge(&mut tables, &path, nodes as u64)).unwrap().join().unwrap();
        return;
    }
    let ("make", Some(men @ 3..=4)) = (word(0), number(1)) else {
        eprintln!("usage: MoruMori-1 tables make 3|4 [check STEP] [list STEP] [write DIR] | tables judge FILE NODES");
        std::process::exit(2);
    };
    let begun = std::time::Instant::now();
    let mut names = Vec::new();
    for count in 1..=men - 2 {
        for m in materials(count) {
            let start = std::time::Instant::now();
            let before = tables.known.len();
            tables.make(&m);
            let t = &tables.known[&m];
            println!(
                "{:8} {:6.2} s ({} tables) longest {:3} plies  White to move {:?}  Black to move {:?}",
                t.name(), start.elapsed().as_secs_f64(), tables.known.len() - before, t.longest, t.counts(WHITE), t.counts(BLACK)
            );
            names.push(m);
        }
    }
    println!("{} tables in {:.2} s", names.len(), begun.elapsed().as_secs_f64());
    if let Some(step) = option("check").and_then(number) {
        for m in &names {
            let looked = check(&tables, &tables.known[m], step);
            println!("{:8} {looked} positions agree with their moves", tables.known[m].name());
        }
    }
    // To compare with the tables of others: position and result.
    if let Some(step) = option("list").and_then(number) {
        for m in &names {
            let mut n = 0;
            tables.known[m].each(|t, _, p, valid| {
                for stm in [WHITE, BLACK] {
                    for king in bits(valid[stm]) {
                        n += 1;
                        if n % step == 0 {
                            let pos = t.position(&p, king, stm);
                            println!("= {} {}", tables.value(&pos).unwrap().result, pos.fen());
                        }
                    }
                }
            });
        }
    }
    // One byte a position, in the order of EndLabels' own tables: 0 lost,
    // 1 drawn, 2 won, 255 impossible.
    if let Some(dir) = option("write").map(word) {
        for m in &names {
            let t = &tables.known[m];
            let mut out = vec![255u8; 2 << (6 * (m.len() + 2))];
            for (i, byte) in out.iter_mut().enumerate() {
                let square = |k: usize| i >> (1 + 6 * k) & 63;
                let mut p = Place { king: square(0), at: [0; 3] };
                for k in 0..m.len() {
                    p.at[k] = square(k + 2);
                }
                let bad = |k: usize| m[k] % 6 == PAWN && [0, 7].contains(&rank_of(p.at[k]));
                let occ = occupied(m, &p) | bit(square(1));
                if occ.count_ones() as usize != m.len() + 2 || (0..m.len()).any(bad) || checks(m, &p, i & 1) >> square(1) & 1 != 0 {
                    continue;
                }
                let is = |kind: usize| (t.read(i & 1, kind, &p) >> square(1) & 1) as u8;
                *byte = 1 + is(WON) - is(LOST);
            }
            std::fs::write(format!("{dir}/{}.wdl", t.name()), out).unwrap();
        }
    }
}

/// Every position with three men, and some with four, is worth what its moves
/// say; and the counts are those of a second program that goes by single
/// positions (EndLabels, 24 December 2026).
#[test]
fn tables_agree_with_the_moves() {
    crate::tests::init();
    let mut tables = Tables { known: HashMap::new(), passing: true };
    for m in materials(1) {
        tables.make(&m);
        check(&tables, &tables.known[&m], 7);
    }
    let pawn = &tables.known[&vec![PAWN]];
    assert_eq!((pawn.counts(WHITE), pawn.longest), ([124_960, 38_368, 0], 20));
    assert_eq!(tables.known[&vec![ROOK]].longest, 32);
    let rook_and_knight = vec![ROOK, 6 + KNIGHT];
    tables.make(&rook_and_knight);
    check(&tables, &tables.known[&rook_and_knight], 499);
    // Won by a queen in ten moves, but not when the fifty are nearly over.
    let at = |counter: u32| Position::from_fen(&format!("8/8/8/3k4/8/8/8/KQ6 w - - {counter} 80")).unwrap();
    let plies = tables.value(&at(0)).unwrap().plies as u32;
    assert_eq!([100 - plies, 101 - plies].map(|c| tables.now(&at(c)).unwrap()), [1, 0]);
}
