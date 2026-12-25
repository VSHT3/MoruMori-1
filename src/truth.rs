//! Throwaway counts (FourSwap): what an exchange is worth by the rule the search uses,
//! and by small searches that know more and more.
use crate::attacks::*;
use crate::position::{Position, SEE_VALUE};
use crate::types::*;

/// Only takes on the square of the move ...
pub const SQUARE: u8 = 0;
/// ... and what a man wins that promotes by taking there ...
pub const PROMOTES: u8 = 1;
/// ... or takes and promotions anywhere ...
pub const BOARD: u8 = 2;
/// ... and a side in check has to meet it, by any move.
pub const CHECKS: u8 = 3;

pub fn gain(pos: &Position, m: Move, mode: u8) -> i32 {
    let won = if m.is_en_passant() {
        100
    } else if m.is_capture() {
        SEE_VALUE[pos.piece_on(m.to()) % 6]
    } else {
        0
    };
    won + if m.is_promo() && mode != SQUARE { SEE_VALUE[m.promo_type()] - 100 } else { 0 }
}

/// What the side to move wins at best from here, by takes alone, or by none.
pub fn best(pos: &Position, mode: u8, to: usize, mut alpha: i32, beta: i32, left: i32, nodes: &mut i32) -> i32 {
    *nodes += 1;
    let forced = mode == CHECKS && pos.in_check();
    let mut top = if forced { -INF } else { 0 };
    if left == 0 || *nodes > 20000 {
        return 0;
    }
    if top >= beta {
        return top;
    }
    alpha = alpha.max(top);
    let mut list = MoveList::new();
    pos.gen_moves(&mut list, true, forced);
    let mut order: Vec<(i32, Move)> = list
        .as_slice()
        .iter()
        .filter(|m| mode >= BOARD || m.is_capture() && m.to() == to)
        .filter(|m| !m.is_promo() || m.promo_type() == QUEEN)
        .map(|&m| (gain(pos, m, mode) * 16 - SEE_VALUE[pos.piece_on(m.from()) % 6], m))
        .collect();
    order.sort_by_key(|x| -x.0);
    for (_, m) in order {
        if !pos.is_legal(m) {
            continue;
        }
        let g = gain(pos, m, mode);
        let mut next = *pos;
        next.make(m);
        let v = g - best(&next, mode, to, g - beta, g - alpha, left - 1, nodes);
        if v > top {
            top = v;
            alpha = alpha.max(v);
            if v >= beta {
                break;
            }
        }
    }
    if top == -INF { -3000 } else { top }
}

/// What the move is worth.
pub fn worth(pos: &Position, m: Move, mode: u8) -> i32 {
    let g = gain(pos, m, mode.max(PROMOTES));
    let mut next = *pos;
    next.make(m);
    let mut nodes = 0;
    // (A king that takes stands on the square for good.)
    g - best(&next, mode, m.to(), -INF, INF, if mode >= BOARD { 10 } else { 24 }, &mut nodes)
}

/// The value the search's own rule gives, by asking it again and again.
pub fn see(pos: &Position, m: Move) -> i32 {
    let (mut lo, mut hi) = (-1000i32, 2000i32);
    while hi - lo > 1 {
        let mid = (lo + hi).div_euclid(2);
        if pos.see_ge(m, mid) { lo = mid } else { hi = mid }
    }
    lo
}

/// The most the side to move wins by one take and the exchange behind it.
pub fn best_see(pos: &Position) -> (i32, Move) {
    let mut list = MoveList::new();
    pos.gen_moves(&mut list, true, false);
    list.as_slice()
        .iter()
        .filter(|m| (m.is_capture() || m.is_promo() && m.promo_type() == QUEEN) && pos.is_legal(**m))
        .map(|&m| (see(pos, m), m))
        .max_by_key(|x| x.0)
        .filter(|x| x.0 > 0)
        .unwrap_or((0, Move::NONE))
}

/// The same for the other side, if it were its turn. Not in check.
pub fn passed(pos: &Position) -> Position {
    let mut p = *pos;
    p.make_null();
    p
}

fn attacks(c: usize, pt: usize, sq: usize, occ: u64) -> u64 {
    if pt == PAWN { pawn_attacks(c, sq) } else { piece_attacks(pt, sq, occ) }
}

/// What a man of ours on `sq` newly hits of theirs that is dearer or that nothing guards.
fn prize(next: &Position, us: usize, sq: usize, hits: u64) -> i32 {
    let mut left = hits & next.colors[us ^ 1] & !next.pieces[KING];
    let own = SEE_VALUE[next.piece_on(sq) % 6];
    let mut most = 0;
    while left != 0 {
        let t = pop_lsb(&mut left);
        let v = SEE_VALUE[next.piece_on(t) % 6];
        let held = next.attackers_to(t, next.occ()) & next.colors[us ^ 1] != 0;
        most = most.max(if held { v - own } else { v });
    }
    most
}

pub const FACTS: usize = 23;

/// All that is told of a move.
pub fn facts(pos: &Position, m: Move) -> [i32; FACTS] {
    let us = pos.stm;
    let mut next = *pos;
    next.make(m);
    let (from, to) = (m.from(), m.to());
    let v0 = see(pos, m);
    let v = [SQUARE, PROMOTES, BOARD, CHECKS].map(|mode| worth(pos, m, mode));
    let direct = next.checkers & bit(to) != 0;
    let opened = next.checkers & !bit(to) != 0;
    // Lines of ours that the man leaves open.
    let (occ, after) = (pos.occ(), next.occ());
    let mut behind = pos.attackers_to(from, occ) & pos.colors[us] & (pos.pieces[BISHOP] | pos.pieces[ROOK] | pos.pieces[QUEEN]);
    let mut uncovers = 0;
    while behind != 0 {
        let s = pop_lsb(&mut behind);
        let pt = pos.piece_on(s) % 6;
        let new = piece_attacks(pt, s, after) & !piece_attacks(pt, s, occ) & line(s, from);
        uncovers = uncovers.max(prize(&next, us, s, new));
    }
    let now = next.piece_on(to) % 6;
    let hits = attacks(us, now, to, after) & !attacks(us, pos.piece_on(from) % 6, from, occ);
    let strikes = prize(&next, us, to, hits);
    // The cheapest that may take back, and what it leaves.
    let mut takers = MoveList::new();
    next.gen_moves(&mut takers, true, false);
    let legal: Vec<Move> = takers.as_slice().iter().copied().filter(|t| t.is_capture() && t.to() == to && next.is_legal(*t)).collect();
    let n_takers = legal.iter().filter(|t| !t.is_promo() || t.promo_type() == QUEEN).count() as i32;
    let taker_promotes = legal.iter().any(|t| t.is_promo()) as i32;
    // Whether each taker is needed elsewhere: what we win on another square after it took.
    let mut duty = 0;
    if n_takers > 0 {
        duty = legal
            .iter()
            .map(|t| {
                let mut p = next;
                p.make(*t);
                let mut n = 0;
                let all = best(&p, BOARD, to, -INF, INF, 8, &mut n);
                let here = best(&p, PROMOTES, to, -INF, INF, 20, &mut n);
                all - here
            })
            .min()
            .unwrap_or(0);
    }
    let (pass0, pass3, lift, stay) = if pos.in_check() {
        (0, 0, 0, 0)
    } else {
        let p = passed(pos);
        let mut n = 0;
        // What they win of the man that moves, where it stands.
        let mut list = MoveList::new();
        p.gen_moves(&mut list, true, false);
        let stay = list.as_slice().iter().filter(|t| t.is_capture() && t.to() == from && p.is_legal(**t)).map(|t| see(&p, *t)).max().unwrap_or(0).max(0);
        let mut n2 = 0;
        (best_see(&p).0, best(&p, CHECKS, 64, -INF, INF, 8, &mut n), best(pos, CHECKS, 64, -INF, INF, 8, &mut n2), stay)
    };
    // What they win after the move, and by the search's rule.
    let (after0, after_mv) = best_see(&next);
    let elsewhere = !after_mv.is_none() && after_mv.to() != to;
    [
        v0, v[0], v[1], v[2], v[3], direct as i32, opened as i32, uncovers, strikes, n_takers, taker_promotes, duty, pass0, pass3, lift, stay,
        after0, elsewhere as i32, next.in_check() as i32, pos.in_check() as i32,
        (legal.iter().any(|t| next.piece_on(t.from()) % 6 == KING)) as i32,
        (m.is_capture() as i32) * (SEE_VALUE[pos.piece_on(to) % 6]) + m.is_promo() as i32 * 10000,
        two_steps(pos, m),
    ]
}

/// The move, the man lost to whoever takes it, and what we then win anywhere.
pub fn two_steps(pos: &Position, m: Move) -> i32 {
    let mut next = *pos;
    next.make(m);
    let stake = SEE_VALUE[next.piece_on(m.to()) % 6];
    let mut takers = MoveList::new();
    next.gen_moves(&mut takers, true, false);
    let lost = takers
        .as_slice()
        .iter()
        .filter(|t| t.is_capture() && t.to() == m.to() && next.is_legal(**t))
        .map(|t| {
            let mut p = next;
            p.make(*t);
            stake - if p.in_check() { 0 } else { p.best_exchange() }
        })
        .max()
        .unwrap_or(0)
        .max(0);
    gain(pos, m, PROMOTES) - lost
}

/// What an evaluation misses where the side to move wins so much by an exchange.
pub fn unsaid(won: i32) -> i32 {
    (3 * (won - 40) / 4).max(0)
}

/// How many legal moves leave the opponent less to win than half of what passing would,
/// and whether `m` is one. Not in check.
pub fn savers(pos: &Position, m: Move) -> (i32, i32, i32) {
    let pass = best_see(&passed(pos)).0;
    if pass < 150 {
        return (pass, -1, 0);
    }
    let (mut n, mut mine) = (0, 0);
    for &t in pos.legal_moves().as_slice() {
        let mut next = *pos;
        next.make(t);
        let net = if t.is_noisy() { see(pos, t).max(0) } else { 0 };
        if best_see(&next).0 - net <= pass / 2 {
            n += 1;
            mine |= (t == m) as i32;
        }
    }
    (pass, n, mine)
}

pub fn told(f: &[i32]) -> String {
    f.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" ")
}
