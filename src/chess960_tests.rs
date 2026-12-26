//! Chess960 checked against a second move generator that shares nothing with
//! the engine's: a board of letters, rays walked square by square, castling
//! as the rules word it, and every move made to see whether the king stands.

use crate::nnue;
use crate::position::Position;
use crate::tests::{Rng, init};
use crate::types::{Move, MoveList, NO_SQ, bit};

#[derive(Clone)]
struct Slow {
    /// `.` or a letter as in a FEN; a1 is 0.
    board: [u8; 64],
    white: bool,
    /// The squares of the rooks that may still castle.
    rooks: Vec<usize>,
    ep: Option<usize>,
}

const KNIGHT_STEPS: [(i32, i32); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];
const STRAIGHT: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const DIAGONAL: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

fn step(sq: usize, (df, dr): (i32, i32)) -> Option<usize> {
    let (f, r) = (sq as i32 % 8 + df, sq as i32 / 8 + dr);
    ((0..8).contains(&f) && (0..8).contains(&r)).then_some((r * 8 + f) as usize)
}

fn name(sq: usize) -> String {
    format!("{}{}", (b'a' + sq as u8 % 8) as char, sq / 8 + 1)
}

impl Slow {
    fn read(shredder_fen: &str) -> Slow {
        let words: Vec<&str> = shredder_fen.split(' ').collect();
        let mut board = [b'.'; 64];
        for (row, text) in words[0].split('/').enumerate() {
            let mut file = 0;
            for ch in text.bytes() {
                if ch.is_ascii_digit() {
                    file += (ch - b'0') as usize;
                } else {
                    board[(7 - row) * 8 + file] = ch;
                    file += 1;
                }
            }
        }
        let rooks = words[2].bytes().filter(|&c| c != b'-').map(|c| match c {
            b'A'..=b'H' => (c - b'A') as usize,
            b'a'..=b'h' => (c - b'a') as usize + 56,
            b'K' => 7,
            b'Q' => 0,
            b'k' => 63,
            b'q' => 56,
            _ => panic!("{shredder_fen}"),
        });
        let ep = words[3].as_bytes();
        let ep = (ep.len() == 2).then(|| (ep[0] - b'a') as usize + (ep[1] - b'1') as usize * 8);
        Slow { board, white: words[1] == "w", rooks: rooks.collect(), ep }
    }

    fn ours(&self, sq: usize) -> bool {
        self.board[sq] != b'.' && self.board[sq].is_ascii_uppercase() == self.white
    }

    fn piece(&self, letter: u8, white: bool) -> u8 {
        if white { letter.to_ascii_uppercase() } else { letter }
    }

    fn king(&self, white: bool) -> usize {
        self.board.iter().position(|&p| p == self.piece(b'k', white)).unwrap()
    }

    fn attacked(&self, sq: usize, by_white: bool) -> bool {
        let there = |s: Option<usize>, letters: &[u8]| {
            s.is_some_and(|s| letters.iter().any(|&l| self.board[s] == self.piece(l, by_white)))
        };
        let from = if by_white { -1 } else { 1 };
        if [-1, 1].iter().any(|&df| there(step(sq, (df, from)), b"p"))
            || KNIGHT_STEPS.iter().any(|&d| there(step(sq, d), b"n"))
        {
            return true;
        }
        [(STRAIGHT, b"rq"), (DIAGONAL, b"bq")].iter().any(|(ways, letters)| {
            ways.iter().any(|&d| {
                let mut at = step(sq, d);
                if there(at, b"k") {
                    return true;
                }
                while let Some(s) = at {
                    if self.board[s] != b'.' {
                        return there(at, *letters);
                    }
                    at = step(s, d);
                }
                false
            })
        })
    }

    /// Every legal move with its name in Chess960 and the position after it.
    fn moves(&self) -> Vec<(String, Slow)> {
        let mut found = Vec::new();
        let mut add = |from: usize, to: usize, becomes: Option<u8>, ep: Option<usize>| {
            let mut next = self.clone();
            let piece = self.board[from];
            if piece.eq_ignore_ascii_case(&b'p') && self.ep == Some(to) {
                next.board[if self.white { to - 8 } else { to + 8 }] = b'.';
            }
            next.board[from] = b'.';
            next.board[to] = becomes.map_or(piece, |b| self.piece(b, self.white));
            next.ep = ep;
            next.rooks.retain(|&r| r != from && r != to);
            if piece.eq_ignore_ascii_case(&b'k') {
                next.rooks.retain(|&r| (r < 8) != self.white);
            }
            next.white = !self.white;
            if !next.attacked(next.king(self.white), next.white) {
                let becomes = becomes.map_or(String::new(), |b| (b as char).to_string());
                found.push((name(from) + &name(to) + &becomes, next));
            }
        };
        for from in (0..64).filter(|&s| self.ours(s)) {
            let mut slide = |ways: &[(i32, i32)], far: bool| {
                for &d in ways {
                    let mut at = step(from, d);
                    while let Some(to) = at.filter(|&s| !self.ours(s)) {
                        add(from, to, None, None);
                        at = if far && self.board[to] == b'.' { step(to, d) } else { None };
                    }
                }
            };
            match self.board[from].to_ascii_lowercase() {
                b'n' => slide(&KNIGHT_STEPS, false),
                b'b' => slide(&DIAGONAL, true),
                b'r' => slide(&STRAIGHT, true),
                b'q' => [STRAIGHT, DIAGONAL].iter().for_each(|w| slide(w, true)),
                b'k' => [STRAIGHT, DIAGONAL].iter().for_each(|w| slide(w, false)),
                _ => {
                    let up = if self.white { 1 } else { -1 };
                    let mut to = Vec::new();
                    let one = step(from, (0, up)).filter(|&s| self.board[s] == b'.');
                    to.extend(one.map(|s| (s, None)));
                    if let Some(one) = one.filter(|_| from / 8 == if self.white { 1 } else { 6 }) {
                        let two = step(one, (0, up)).filter(|&s| self.board[s] == b'.');
                        to.extend(two.map(|s| (s, Some(one))));
                    }
                    for df in [-1, 1] {
                        let side = step(from, (df, up));
                        to.extend(side.filter(|&s| self.board[s] != b'.' && !self.ours(s) || self.ep == Some(s)).map(|s| (s, None)));
                    }
                    for (to, ep) in to {
                        if to / 8 == 0 || to / 8 == 7 {
                            b"nbrq".iter().for_each(|&b| add(from, to, Some(b), None));
                        } else {
                            add(from, to, None, ep);
                        }
                    }
                }
            }
        }
        let king = self.king(self.white);
        for &rook in self.rooks.iter().filter(|&&r| (r < 8) == self.white) {
            let rank = king / 8 * 8;
            let (king_to, rook_to) = if rook > king { (rank + 6, rank + 5) } else { (rank + 2, rank + 3) };
            let span = |a: usize, b: usize| a.min(b)..=a.max(b);
            let free = span(king, king_to).chain(span(rook, rook_to)).all(|s| s == king || s == rook || self.board[s] == b'.');
            if !free || span(king, king_to).any(|s| self.attacked(s, !self.white)) {
                continue;
            }
            let mut next = self.clone();
            next.board[king] = b'.';
            next.board[rook] = b'.';
            next.board[king_to] = self.piece(b'k', self.white);
            next.board[rook_to] = self.piece(b'r', self.white);
            next.rooks.retain(|&r| (r < 8) != self.white);
            next.ep = None;
            next.white = !self.white;
            if !next.attacked(king_to, next.white) {
                found.push((name(king) + &name(rook), next));
            }
        }
        found
    }

    fn perft(&self, depth: u32) -> u64 {
        let moves = self.moves();
        if depth <= 1 { moves.len() as u64 } else { moves.iter().map(|(_, next)| next.perft(depth - 1)).sum() }
    }
}

/// The 960 back ranks: bishops on both colours, the king between the rooks.
fn back_ranks() -> Vec<String> {
    let mut all = Vec::new();
    for n in 0..8usize.pow(5) {
        let at: Vec<usize> = (0..5).map(|i| n >> (3 * i) & 7).collect();
        let distinct = (0..5).all(|i| (0..i).all(|j| at[i] != at[j]));
        // Bishops, queen, knights: the two of a kind only in one order.
        if !distinct || at[0] % 2 != 0 || at[1] % 2 != 1 || at[3] > at[4] {
            continue;
        }
        let mut row = [b'.'; 8];
        for (&file, piece) in at.iter().zip(*b"bbqnn") {
            row[file] = piece;
        }
        for piece in *b"rkr" {
            *row.iter_mut().find(|c| **c == b'.').unwrap() = piece;
        }
        all.push(String::from_utf8(row.to_vec()).unwrap());
    }
    assert_eq!(all.len(), 960);
    all
}

fn start(white: &str, black: &str, side: char) -> String {
    let rights = |row: &str| -> String { row.char_indices().filter(|c| c.1 == 'r').map(|c| (b'a' + c.0 as u8) as char).rev().collect() };
    let castling = rights(white).to_uppercase() + &rights(black);
    format!("{black}/pppppppp/8/8/8/8/PPPPPPPP/{} {side} {castling} - 0 1", white.to_uppercase())
}

/// Positions rich in castling: king and rooks on their squares, the other
/// pieces of the back ranks taken off or put somewhere in the middle.
fn sparse(rng: &mut Rng, rows: &[String]) -> Position {
    loop {
        let mut board = [b'.'; 64];
        let mut castling = String::new();
        for (c, rank) in [(true, 0), (false, 56)] {
            let row = rows[rng.next() as usize % rows.len()].as_bytes();
            let case = |p: u8| if c { p.to_ascii_uppercase() } else { p };
            for (file, &p) in row.iter().enumerate() {
                if p == b'k' || p == b'r' {
                    board[rank + file] = case(p);
                    if p == b'r' {
                        castling.push(case(b'a' + file as u8) as char);
                    }
                } else if rng.next() % 4 == 0 {
                    board[rank + file] = case(p);
                } else if rng.next() % 2 == 0 {
                    board[16 + rng.next() as usize % 32] = case(p);
                }
                if rng.next() % 3 != 0 {
                    board[(if c { 8 } else { 48 }) + file] = case(b'p');
                }
            }
        }
        let rows: Vec<String> = board.rchunks(8).map(|r| r.iter().map(|&b| if b == b'.' { '1' } else { b as char }).collect()).collect();
        let side = if rng.next() % 2 == 0 { 'w' } else { 'b' };
        if let Ok(pos) = Position::from_fen(&format!("{} {side} {castling} - 0 1", rows.join("/"))) {
            return pos;
        }
    }
}

/// The engine's moves here and those of the slow generator are the same, and
/// the board after each of them too, counters aside.
fn compare(pos: &Position) {
    let mut slow = Slow::read(&pos.fen()).moves();
    let mut ours: Vec<(String, Position)> = Vec::new();
    for &m in pos.legal_moves().as_slice() {
        let mut next = *pos;
        next.make(m);
        ours.push((pos.uci(m, true), next));
    }
    slow.sort_by(|a, b| a.0.cmp(&b.0));
    ours.sort_by(|a, b| a.0.cmp(&b.0));
    let names = |l: Vec<&String>| l.into_iter().cloned().collect::<Vec<_>>().join(" ");
    let (a, b) = (names(ours.iter().map(|m| &m.0).collect()), names(slow.iter().map(|m| &m.0).collect()));
    assert_eq!(a, b, "{}", pos.fen());
    for ((mv, next), (_, want)) in ours.iter().zip(&slow) {
        let got = Slow::read(&next.fen());
        assert!(got.board == want.board && got.white == want.white, "{mv} in {}", pos.fen());
        let sorted = |mut l: Vec<usize>| {
            l.sort();
            l
        };
        assert_eq!(sorted(got.rooks), sorted(want.rooks.clone()), "{mv} in {}", pos.fen());
        let m = pos.parse_move(mv).unwrap();
        assert_eq!(next.castling_rooks(), want.rooks.iter().fold(0, |rooks, &sq| rooks | bit(sq)), "{mv} in {}", pos.fen());
        assert_eq!(next.castling_rooks(), pos.castling_rooks() & !pos.castling_lost(m), "{mv} in {}", pos.fen());
        assert!(pos.uci(m, true) == *mv, "{mv} read as {} in {}", m.to_uci(), pos.fen());
        assert_eq!(pos.key_after(m), next.hash, "{mv} in {}", pos.fen());
        if m.is_castle() {
            // Nothing is won, not even our own rook, and nothing lost.
            assert!(pos.see_ge(m, 0) && !pos.see_ge(m, 1), "{mv} in {}", pos.fen());
        }
    }
}

/// Everything the board keeps up to date equals what a FEN of it gives.
fn from_scratch(pos: &Position) {
    let fresh = Position::from_fen(&pos.fen()).unwrap();
    assert_eq!(fresh.fen(), pos.fen());
    assert_eq!((fresh.pieces, fresh.colors, fresh.board), (pos.pieces, pos.colors, pos.board), "{}", pos.fen());
    assert_eq!((fresh.hash, fresh.pawn_hash, fresh.minor_hash), (pos.hash, pos.pawn_hash, pos.minor_hash), "{}", pos.fen());
    assert_eq!((fresh.nonpawn_hash, fresh.checkers, fresh.pinned), (pos.nonpawn_hash, pos.checkers, pos.pinned), "{}", pos.fen());
    let x = Position::read_fen(&pos.x_fen(), true).unwrap();
    assert_eq!((x.fen(), x.hash), (pos.fen(), pos.hash), "{}", pos.x_fen());
}

/// What castling `walk` met: how often at all, with a king that stays, with
/// a rook that stays, and with one of the two coming to the other's square.
type Castled = [usize; 4];

/// `count` positions of random games, each with its ply and the move played
/// there (none at the end of a game), castling whenever chance allows it.
fn walk(count: usize, seed: u64, mut each: impl FnMut(usize, &Position, Move)) -> Castled {
    init();
    let (mut rng, rows) = (Rng(seed), back_ranks());
    let (mut seen, mut castled) = (0, [0; 4]);
    while seen < count {
        let mut pos = if rng.next() % 4 == 0 {
            let mut row = || &rows[rng.next() as usize % 960];
            let (white, black) = (row(), row());
            Position::from_fen(&start(white, black, 'w')).unwrap()
        } else {
            sparse(&mut rng, &rows)
        };
        for ply in 0..40 {
            let legal = pos.legal_moves();
            seen += 1;
            if legal.len == 0 {
                each(ply, &pos, Move::NONE);
                break;
            }
            let castles: Vec<Move> = legal.as_slice().iter().copied().filter(|m| m.is_castle()).collect();
            let mv = if !castles.is_empty() && rng.next() % 4 == 0 {
                castles[rng.next() as usize % castles.len()]
            } else {
                legal.get(rng.next() as usize % legal.len)
            };
            if mv.is_castle() {
                let (rook_from, rook_to) = pos.castling_rook(mv);
                let kinds = [true, mv.from() == mv.to(), rook_from == rook_to, rook_from == mv.to() || mv.from() == rook_to];
                (0..4).for_each(|i| castled[i] += kinds[i] as usize);
            }
            each(ply, &pos, mv);
            pos.make(mv);
        }
    }
    castled
}

#[test]
fn chess960_moves_match_a_second_generator() {
    let castled = walk(if cfg!(debug_assertions) { 4_000 } else { 20_000 }, 960, |_, pos, _| {
        compare(pos);
        from_scratch(pos);
    });
    assert!(castled.iter().all(|&n| n > 5), "{castled:?}");
}

/// As `network_updates_are_exact` for normal chess.
#[test]
fn chess960_network_updates_are_exact() {
    let net = nnue::random_network(0x960);
    let mut acc = nnue::Accumulators::new();
    let mut rng = Rng(3);
    let castled = walk(if cfg!(debug_assertions) { 4_000 } else { 40_000 }, 71, |ply, pos, mv| {
        if ply == 0 {
            acc.reset(&net, pos);
        }
        // Evaluating only sometimes leaves chains of pending updates.
        if rng.next() % 2 == 0 {
            assert_eq!(acc.evaluate(&net, pos, ply), nnue::evaluate_fresh(&net, pos), "ply {ply}: {}", pos.fen());
        }
        if !mv.is_none() {
            acc.push(ply + 1, pos, mv);
        }
    });
    assert!(castled.iter().all(|&n| n > 5), "{castled:?}");
}

/// As `pseudo_legal_matches_generator` for normal chess.
#[test]
fn chess960_pseudo_legal_matches_generator() {
    walk(if cfg!(debug_assertions) { 100 } else { 2_000 }, 17, |_, pos, _| {
        let mut list = MoveList::new();
        pos.gen_moves(&mut list, true, true);
        let mut generated = vec![false; 65536];
        for &m in list.as_slice() {
            assert!(!std::mem::replace(&mut generated[m.0 as usize], true), "{} twice in {}", m.to_uci(), pos.fen());
        }
        for raw in 0..=u16::MAX {
            assert_eq!(pos.is_pseudo_legal(Move(raw)), generated[raw as usize], "{raw:#06x} in {}", pos.fen());
        }
    });
}

/// All 960 starts, with either side to move.
#[test]
fn chess960_starts() {
    init();
    for row in back_ranks() {
        for side in ['w', 'b'] {
            let fen = start(&row, &row, side);
            let pos = Position::from_fen(&fen).unwrap();
            assert_eq!(pos.apart == 0, row.starts_with('r') && row.ends_with('r') && &row[4..5] == "k", "{fen}");
            assert_eq!(pos.perft(2), Slow::read(&fen).perft(2), "{fen}");
            let kqkq = format!("{} {side} KQkq - 0 1", fen.split(' ').next().unwrap());
            let x = Position::read_fen(&kqkq, true).unwrap();
            assert!(x.fen() == pos.fen() && x.x_fen() == kqkq && x.hash == pos.hash, "{fen}");
        }
    }
}

#[test]
#[ignore = "slow; run with --release -- --ignored"]
fn chess960_perft_deep() {
    init();
    for row in back_ranks() {
        for side in ['w', 'b'] {
            let fen = start(&row, &row, side);
            assert_eq!(Position::from_fen(&fen).unwrap().perft(3), Slow::read(&fen).perft(3), "{fen}");
        }
    }
    let (mut rng, rows) = (Rng(4), back_ranks());
    for _ in 0..400 {
        let pos = sparse(&mut rng, &rows);
        assert_eq!(pos.perft(3), Slow::read(&pos.fen()).perft(3), "{}", pos.fen());
    }
}

/// Castling where king or rook stays, where they change places, and where
/// the rook held a line shut.
#[test]
fn chess960_castling_by_hand() {
    init();
    for (fen, mv, after) in [
        ("4k3/8/8/8/8/8/8/5KR1 w G - 0 1", "f1g1", Some("4k3/8/8/8/8/8/8/5RK1 b - - 1 1")),
        ("4k3/8/8/8/8/8/8/6KR w H - 0 1", "g1h1", Some("4k3/8/8/8/8/8/8/5RK1 b - - 1 1")),
        ("4k3/8/8/8/8/8/8/2KR4 w D - 0 1", "c1d1", Some("4k3/8/8/8/8/8/8/5RK1 b - - 1 1")),
        ("4k3/8/8/8/8/8/8/1RK5 w B - 0 1", "c1b1", Some("4k3/8/8/8/8/8/8/2KR4 b - - 1 1")),
        ("1rk5/8/8/8/8/8/8/4K3 b b - 0 1", "c8b8", Some("2kr4/8/8/8/8/8/8/4K3 w - - 1 2")),
        ("4k3/8/8/8/8/8/8/rRK5 w B - 0 1", "c1b1", None), // the rook on a1 would hit c1
        ("4k3/8/8/8/8/8/8/1RKr4 w B - 0 1", "c1b1", None), // in check
        ("4k3/8/8/3r4/8/8/8/1RK5 w B - 0 1", "c1b1", Some("4k3/8/8/3r4/8/8/8/2KR4 b - - 1 1")),
        ("4k3/8/8/3r4/8/8/8/R4K2 w A - 0 1", "f1a1", None), // the king would cross d1
        ("4k3/8/8/1r6/8/8/8/R4K2 w A - 0 1", "f1a1", Some("4k3/8/8/1r6/8/8/8/2KR4 b - - 1 1")),
        ("4k3/8/8/8/8/8/8/RN3K2 w A - 0 1", "f1a1", None), // a knight in the rook's way
    ] {
        let pos = Position::from_fen(fen).unwrap();
        let castle = pos.legal_moves().as_slice().iter().copied().find(|m| m.is_castle() && pos.uci(*m, false) == mv);
        let got = castle.map(|m| {
            assert!(pos.parse_move(mv) == Some(m), "{mv} in {fen}");
            assert!(pos.see_ge(m, 0) && !pos.see_ge(m, 1));
            let mut next = pos;
            next.make(m);
            next.fen()
        });
        assert_eq!(got.as_deref(), after, "{mv} in {fen}");
        compare(&pos);
    }
}

/// Which of two rooks on one side of the king may castle is a part of the
/// position: the keys differ as long as the right lasts, and are the same as
/// soon as it is gone. However a right is written, the key is one.
#[test]
fn chess960_keys_tell_the_rook() {
    init();
    let at = |board: &str, rest: &str| Position::from_fen(&format!("{board} {rest} - 0 1")).unwrap();
    for (board, rights) in [
        ("1k6/pppppppp/8/8/8/8/PPPPPPP1/RR2K3", ["w A", "w B", "w -"]),
        ("rr2k1rr/p6p/8/8/8/8/P6P/4K3", ["b a", "b b", "b g"]),
        ("4k3/p6p/8/8/8/8/P6P/1RR1K1RR", ["b GC", "b HC", "b GB"]),
        // The rook at home, and one beside it.
        ("4k3/p6p/8/8/8/8/P6P/R3K1RR", ["w HA", "w GA", "w G"]),
    ] {
        let of = rights.map(|r| at(board, r));
        for i in 0..3 {
            let (a, b) = (&of[i], &of[(i + 1) % 3]);
            assert!(a.board == b.board && a.castling_rooks() != b.castling_rooks());
            assert_ne!(a.hash, b.hash, "{} and {}", a.fen(), b.fen());
            assert_eq!((a.pawn_hash, a.minor_hash, a.nonpawn_hash), (b.pawn_hash, b.minor_hash, b.nonpawn_hash));
            for &m in a.legal_moves().as_slice() {
                if b.parse_move(&a.uci(m, true)).is_none() {
                    continue; // castling with a rook that may do so in one of them only
                }
                let (mut x, mut y) = (*a, *b);
                x.make(m);
                y.make(b.parse_move(&a.uci(m, true)).unwrap());
                assert_eq!(x.hash == y.hash, x.fen() == y.fen(), "{} and {}", x.fen(), y.fen());
            }
        }
    }
    // The outermost rook as K, Q or as a letter.
    let board = "1k6/pppppppp/8/8/8/8/PPPPPPP1/RR2K3";
    assert_eq!(at(board, "w Q").hash, at(board, "w A").hash);
    assert_eq!(at("r3k2r/8/8/8/8/8/8/R3K2R", "w KQkq").hash, at("r3k2r/8/8/8/8/8/8/R3K2R", "w HAha").hash);
}

/// Which name of castling is understood where, and what KQkq mean.
#[test]
fn chess960_notation() {
    init();
    let normal = Position::from_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1").unwrap();
    for (a, b) in [("e1g1", "e1h1"), ("e1c1", "e1a1")] {
        let m = normal.parse_move(a).unwrap();
        assert!(m.is_castle() && normal.parse_move(b) == Some(m));
        assert!(normal.uci(m, false) == a && normal.uci(m, true) == b);
    }
    assert_eq!(normal.apart, 0);
    assert_eq!(Position::from_fen("r3k2r/8/8/8/8/8/8/R3K2R w HAha - 0 1").unwrap().fen(), normal.fen());
    // A step and castling with the same end.
    let pos = Position::from_fen("4k3/8/8/8/8/8/8/5K1R w H - 0 1").unwrap();
    assert!(!pos.parse_move("f1g1").unwrap().is_castle() && pos.parse_move("f1h1").unwrap().is_castle());
    // Without Chess960 KQkq need king and rook at home, as ever.
    let fen = "1r2k1r1/8/8/8/8/8/8/1R2K1R1 w KQkq - 0 1";
    assert_eq!(Position::from_fen(fen).unwrap().castling, 0);
    let pos = Position::read_fen(fen, true).unwrap();
    assert_eq!(pos.fen(), "1r2k1r1/8/8/8/8/8/8/1R2K1R1 w GBgb - 0 1");
    assert_eq!(pos.x_fen(), fen);
    // Two rooks on one side: KQkq name the outer one, a letter the inner.
    let fen = "4k3/8/8/8/8/8/8/1RR1K1RR w GC - 0 1";
    let pos = Position::from_fen(fen).unwrap();
    assert!(pos.fen() == fen && pos.x_fen() == fen);
    let pos = Position::read_fen("4k3/8/8/8/8/8/8/1RR1K1RR w KQ - 0 1", true).unwrap();
    assert_eq!(pos.fen(), "4k3/8/8/8/8/8/8/1RR1K1RR w HB - 0 1");
    // Rights without a king between, a rook there or on the wrong side.
    for fen in ["4k3/8/8/8/8/8/8/K6R w H - 0 1", "4k3/8/8/8/8/8/4K3/7R w H - 0 1", "4k3/8/8/8/8/8/8/4K1R1 w H - 0 1"] {
        let pos = Position::read_fen(fen, true).unwrap();
        assert!(pos.castling == 0 && pos.apart == 0 && pos.ep == NO_SQ, "{fen}");
    }
    assert_eq!(Position::read_fen("4k3/8/8/8/8/8/8/R4K2 w K - 0 1", true).unwrap().castling, 0);
}
