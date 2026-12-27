//! Self-checks. `cargo test --release` runs everything in a few seconds;
//! `cargo test --release -- --ignored` adds the full-depth perft suite.

use crate::attacks;
use crate::nnue;
use crate::play::{parse_user_move, san};
use crate::position::*;
use crate::search::Limits;
use crate::tt::*;
use crate::types::*;
use crate::uci::Engine;

pub(crate) fn init() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        attacks::init();
        assert_eq!(init_cuckoo(), 3668, "every reversible non-pawn move has a cuckoo entry");
        crate::search::init_tables();
    });
}

pub(crate) struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// Positions reached by random play from the perft suite's starting points.
fn random_positions(count: usize, seed: u64) -> Vec<Position> {
    init();
    let mut rng = Rng(seed);
    let mut out = Vec::with_capacity(count);
    'outer: loop {
        for &(fen, _, _) in crate::PERFT_SUITE {
            let mut pos = Position::from_fen(fen).unwrap();
            for _ in 0..120 {
                let legal = pos.legal_moves();
                if legal.len == 0 || pos.halfmove >= 100 {
                    break;
                }
                out.push(pos);
                if out.len() == count {
                    break 'outer;
                }
                pos.make(legal.get(rng.next() as usize % legal.len));
            }
        }
    }
    out
}

const SHALLOW_PERFT: &[(usize, u32, u64)] =
    &[(0, 4, 197_281), (1, 3, 97_862), (2, 4, 43_238), (3, 3, 9_467), (4, 3, 62_379), (5, 3, 89_890)];

#[test]
fn perft_shallow() {
    init();
    for &(i, depth, expected) in SHALLOW_PERFT {
        let fen = crate::PERFT_SUITE[i].0;
        assert_eq!(Position::from_fen(fen).unwrap().perft(depth), expected, "{fen} depth {depth}");
    }
}

#[test]
#[ignore = "slow without optimisation; run with --release -- --ignored"]
fn perft_full() {
    init();
    for &(fen, depth, expected) in crate::PERFT_SUITE {
        assert_eq!(Position::from_fen(fen).unwrap().perft(depth), expected, "{fen} depth {depth}");
    }
}

#[test]
fn fen_round_trip() {
    init();
    for &(fen, _, _) in crate::PERFT_SUITE {
        assert_eq!(Position::from_fen(fen).unwrap().fen(), fen);
    }
    for pos in random_positions(500, 11) {
        let again = Position::from_fen(&pos.fen()).unwrap();
        assert_eq!(again.fen(), pos.fen());
    }
}

/// An en passant square counts only behind a pawn that has just passed it.
/// Without one the capture took a pawn that was not there, and the search
/// crashed on the broken board.
#[test]
fn fen_en_passant_square() {
    init();
    for (fen, kept) in [
        ("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", true),
        ("4k3/8/8/8/3pP3/8/8/4K3 b - e3 0 1", true),
        ("4k3/8/8/3P4/8/8/8/4K3 w - e6 0 1", false),   // nothing to take
        ("4k3/8/8/8/3p4/8/8/4K3 b - e3 0 1", false),
        ("4k3/8/8/3Pn3/8/8/8/4K3 w - e6 0 1", false),  // a knight
        ("4k3/8/4n3/3Pp3/8/8/8/4K3 w - e6 0 1", false), // the square is taken
        ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq e3 0 1", false), // the wrong side's
    ] {
        assert_eq!(Position::from_fen(fen).unwrap().ep != NO_SQ, kept, "{fen}");
    }
    assert!(Position::from_fen("P6k/8/8/8/8/8/8/p6K w - - 0 1").is_err());
}

/// FENs with material no game can reach are refused (they could overflow a
/// move list); the most moves a reachable position has still fit.
#[test]
fn fen_material_limits() {
    init();
    // Nine queens, two rooks, bishops and knights: 218 legal moves, the most
    // any position has.
    let most = Position::from_fen("R6R/3Q4/1Q4Q1/4Q3/2Q4Q/Q4Q2/pp1Q4/kBNN1KB1 w - - 0 1").unwrap();
    assert_eq!(most.legal_moves().len, 218);
    for (fen, refused) in [
        ("QQQQQQQQ/QQ6/8/8/8/8/8/k6K b - - 0 1", true),   // ten queens
        ("k7/8/8/8/8/P7/PPPPPPPP/7K w - - 0 1", true),    // nine pawns
        ("k7/8/8/8/8/8/PPPPPPPP/QQ5K b - - 0 1", true),   // a second queen, no pawn gone
        ("k7/8/8/8/8/8/1PPPPPPP/NNN4K b - - 0 1", false), // a third knight, one pawn gone
    ] {
        assert_eq!(Position::from_fen(fen).is_err(), refused, "{fen}");
    }
}

/// The all-at-once attack map must agree with asking square by square.
#[test]
fn attack_map_matches_attackers() {
    for pos in random_positions(2000, 23) {
        let attackers = pos.attackers_to(pos.king_sq(pos.stm), pos.occ());
        assert_eq!(pos.checkers, attackers & pos.colors[pos.stm ^ 1], "{}", pos.fen());
        for c in [WHITE, BLACK] {
            let map = pos.attacks_by(c);
            for sq in 0..64 {
                let attacked = pos.attackers_to(sq, pos.occ()) & pos.colors[c] != 0;
                assert_eq!(map >> sq & 1 != 0, attacked, "{} square {sq} side {c}", pos.fen());
            }
        }
    }
}

/// The incrementally updated hashes must equal those computed from scratch.
#[test]
fn hashes_are_incremental() {
    for pos in random_positions(3000, 7) {
        let fresh = Position::from_fen(&pos.fen()).unwrap();
        assert_eq!(pos.hash, fresh.hash, "{}", pos.fen());
        assert_eq!(pos.pawn_hash, fresh.pawn_hash, "{}", pos.fen());
        assert_eq!(pos.nonpawn_hash, fresh.nonpawn_hash, "{}", pos.fen());
        assert_eq!(pos.minor_hash, fresh.minor_hash, "{}", pos.fen());
        assert_eq!(pos.checkers, fresh.checkers, "{}", pos.fen());
        assert_eq!(pos.pinned, fresh.pinned, "{}", pos.fen());
    }
}

/// Positions that differ in one thing alone have different keys: the side to
/// move, one castling right, the en passant square. The hash table's key
/// tells the fifty-move counter as well, from the twentieth half-move on and
/// ten by ten. Passing leaves the key of the position the other side sees.
#[test]
fn keys_tell_positions_apart() {
    init();
    let at = |rest: &str| Position::from_fen(&format!("r3k2r/8/8/2pP4/8/8/8/R3K2R {rest}")).unwrap();
    let all = ["w KQkq -", "b KQkq -", "w Qkq -", "w Kkq -", "w KQq -", "w KQk -", "w - -", "w KQkq c6"];
    let all = all.map(|rest| at(&format!("{rest} 0 1")).hash);
    for (i, key) in all.iter().enumerate() {
        assert!(!all[..i].contains(key), "{i}");
    }
    let counted = |n: usize| at(&format!("w KQkq - {n} 60"));
    for n in 0..100 {
        assert_eq!(counted(n).hash, all[0]);
        assert_eq!(counted(n).table_key() == counted(n + 1).table_key(), n < 19 || n % 10 != 9, "{n}");
    }
    let mut passed = at("w KQkq c6 0 1");
    passed.make_null();
    assert_eq!((passed.hash, passed.ep), (all[1], NO_SQ));
}

/// `is_pseudo_legal` must accept exactly the moves the generator produces,
/// for every one of the 65536 possible move encodings.
#[test]
fn pseudo_legal_matches_generator() {
    let count = if cfg!(debug_assertions) { 150 } else { 3000 };
    for pos in random_positions(count, 3) {
        let mut list = MoveList::new();
        pos.gen_moves(&mut list, true, true);
        let mut generated = vec![false; 65536];
        for &m in list.as_slice() {
            assert!(!generated[m.0 as usize], "duplicate {} in {}", m.to_uci(), pos.fen());
            generated[m.0 as usize] = true;
        }
        for raw in 0..=65535u16 {
            assert_eq!(
                pos.is_pseudo_legal(Move(raw)),
                generated[raw as usize],
                "move {} (flag {}) in {}",
                Move(raw).to_uci(),
                Move(raw).flag(),
                pos.fen()
            );
        }
    }
}

/// Split generation (captures, then quiets) must equal generating everything,
/// `is_legal` must agree with actually making the move, and `key_after` with
/// the hash the move produces (data generation relies on it being exact).
#[test]
fn legality_matches_make() {
    for pos in random_positions(5000, 5) {
        let (mut all, mut noisy, mut quiet) = (MoveList::new(), MoveList::new(), MoveList::new());
        pos.gen_moves(&mut all, true, true);
        pos.gen_moves(&mut noisy, true, false);
        pos.gen_moves(&mut quiet, false, true);
        assert_eq!(all.len, noisy.len + quiet.len, "{}", pos.fen());
        assert!(noisy.as_slice().iter().all(|m| m.is_noisy()), "{}", pos.fen());
        assert!(quiet.as_slice().iter().all(|m| !m.is_noisy()), "{}", pos.fen());
        for &m in all.as_slice() {
            let mut next = pos;
            next.make(m);
            let king_safe = !next.attacked_by(next.king_sq(pos.stm), next.stm, next.occ());
            assert_eq!(pos.is_legal(m), king_safe, "{} in {}", m.to_uci(), pos.fen());
            assert_eq!(pos.key_after(m), next.hash, "{} in {}", m.to_uci(), pos.fen());
            assert_eq!(pos.table_key_after(m), next.table_key(), "{} in {}", m.to_uci(), pos.fen());
        }
    }
}

fn see_value(pos: &Position, mv: Move) -> i32 {
    // The exact exchange value is the largest threshold the move still meets.
    (-3000..=3000).rev().find(|&t| pos.see_ge(mv, t)).unwrap()
}

#[test]
fn static_exchange() {
    init();
    let cases = [
        ("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1", "e4d5", 100),
        ("4k3/8/2p5/3p4/8/8/3Q4/4K3 w - - 0 1", "d2d5", -850),
        ("1k1r4/1pp4p/p7/4p3/8/P5P1/1PP4P/2K1R3 w - - 0 1", "e1e5", 100),
        ("1k1r3q/1ppn3p/p4b2/4p3/8/P2N2P1/1PP1R1BP/2K1Q3 w - - 0 1", "d3e5", -220),
        // Rook takes a pawn defended by a pawn, with a second rook behind:
        // two pawns for the rook.
        ("4k3/8/3p4/4p3/8/8/4R3/4RK2 w - - 0 1", "e2e5", -300),
        // A plain move to a safe square is worth nothing; to an attacked one it loses the piece.
        ("4k3/8/8/8/8/8/3N4/4K3 w - - 0 1", "d2e4", 0),
        ("4k3/8/8/3p4/8/8/3N4/4K3 w - - 0 1", "d2e4", -320),
        // The pawn taken in passing stood between our rook and the square: theirs cannot take back.
        ("3r2k1/8/8/3pP3/8/8/8/3R2K1 w - d6 0 1", "e5d6", 100),
    ];
    for (fen, mv, expected) in cases {
        let pos = Position::from_fen(fen).unwrap();
        let m = pos.parse_move(mv).unwrap_or_else(|| panic!("{mv} not legal in {fen}"));
        assert_eq!(see_value(&pos, m), expected, "{mv} in {fen}");
    }
}

/// What the side that has just moved threatens, exchanges counted: a man that
/// is guarded, or whose attacker is pinned, is no threat.
#[test]
fn threats_count_the_exchange() {
    init();
    for (fen, wins) in [
        ("4k3/8/8/3n4/8/8/8/3RK3 b - - 0 1", 320),
        // Guarded by a pawn: the rook would be lost for the knight.
        ("4k3/8/2p5/3n4/8/8/8/3RK3 b - - 0 1", 0),
        // The rook is pinned by the bishop and may not take the knight; ...
        ("4k3/8/8/5n2/7b/8/5R2/4K3 b - - 0 1", 0),
        // ... pinned along the rank it still wins the rook that pins it.
        ("4k3/8/8/3n4/8/8/8/K2R3r b - - 0 1", 500),
        ("4k3/8/8/8/8/8/8/3RK3 b - - 0 1", 0),
    ] {
        let pos = Position::from_fen(fen).unwrap();
        let most = (0..1000).take_while(|&lead| pos.threatens_more_than(lead)).count() as i32;
        assert_eq!(most, wins, "{fen}");
    }
}

/// What `side` gains by the exchange on `to`, where a piece worth `standing`
/// waits to be taken: the definition itself, one capture at a time. Pieces in
/// `held` take no part in it, but a king may not take what they guard.
fn plain_exchange(pos: &Position, to: usize, occ: u64, side: usize, standing: i32, held: u64) -> i32 {
    let attackers = |occ: u64, c: usize| pos.attackers_to(to, occ) & occ & pos.colors[c];
    for pt in PAWN..=KING {
        let kind = attackers(occ, side) & pos.pieces[pt] & !held;
        if kind == 0 {
            continue;
        }
        let left = occ & !bit(lsb(kind));
        if pt == KING && attackers(left, side ^ 1) != 0 {
            return 0;
        }
        return (standing - plain_exchange(pos, to, left, side ^ 1, SEE_VALUE[pt], held)).max(0);
    }
    0
}

/// Every piece without which its king would stand in reach of another piece: ours
/// before the move, theirs once the piece has gone from `from` to `to`. Not if
/// `to` lies on that line, along which a pinned piece may move.
fn plain_pins(pos: &Position, from: usize, to: usize) -> u64 {
    let moved = pos.occ() & !bit(from) | bit(to);
    let mut pins = 0;
    for piece in (0..64).filter(|&sq| sq != to && moved & bit(sq) != 0) {
        let side = pos.piece_on(piece) / 6;
        let king = pos.king_sq(side);
        let board = if side == pos.stm { pos.occ() } else { moved };
        let reach = |occ: u64| pos.attackers_to(king, occ) & occ & pos.colors[side ^ 1];
        let by = reach(board ^ bit(piece)) & !reach(board);
        if piece != king && by != 0 && attacks::line(king, lsb(by)) & bit(to) == 0 {
            pins |= bit(piece);
        }
    }
    pins
}

/// The same for a whole move: what it wins, less what the other side then does.
fn plain_see(pos: &Position, mv: Move) -> i32 {
    if mv.is_castle() {
        return 0;
    }
    let value = |sq: usize| pos.piece_on(sq).checked_rem(6).map_or(0, |pt| SEE_VALUE[pt]);
    let (from, to) = (mv.from(), mv.to());
    let mut occ = pos.occ() & !bit(from) | bit(to);
    let (mut won, mut standing) = (if mv.is_capture() { value(to) } else { 0 }, value(from));
    if mv.is_en_passant() {
        occ &= !bit(to ^ 8);
        won = SEE_VALUE[PAWN];
    }
    if mv.is_promo() {
        standing = SEE_VALUE[mv.promo_type()];
        won += standing - SEE_VALUE[PAWN];
    }
    won - plain_exchange(pos, to, occ, pos.stm ^ 1, standing, plain_pins(pos, from, to))
}

#[test]
fn static_exchange_matches_plain_recursion() {
    let count = if cfg!(debug_assertions) { 500 } else { 20_000 };
    for pos in random_positions(count, 31) {
        for &mv in pos.legal_moves().as_slice() {
            let value = plain_see(&pos, mv);
            for threshold in [value - 1, value, value + 1, -3000, -200, 0, 1, 150, 3000] {
                assert_eq!(
                    pos.see_ge(mv, threshold),
                    value >= threshold,
                    "{} in {}: worth {value}, asked for {threshold}",
                    mv.to_uci(),
                    pos.fen()
                );
            }
        }
    }
}

#[test]
fn algebraic_notation() {
    init();
    let cases = [
        (START_FEN, "e2e4", "e4"),
        (START_FEN, "g1f3", "Nf3"),
        ("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1", "e1g1", "O-O"),
        ("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1", "e1c1", "O-O-O"),
        ("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1", "d5e6", "dxe6"),
        ("4k3/8/8/8/8/8/4K3/R6R w - - 0 1", "a1d1", "Rad1"),
        ("4k3/8/8/R7/8/8/8/R3K3 w - - 0 1", "a1a3", "R1a3"),
        ("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", "d1d8", "Rd8#"),
        ("8/P6k/8/8/8/8/8/K7 w - - 0 1", "a7a8q", "a8=Q"),
    ];
    for (fen, uci, expected) in cases {
        let pos = Position::from_fen(fen).unwrap();
        let m = pos.parse_move(uci).unwrap_or_else(|| panic!("{uci} not legal in {fen}"));
        assert_eq!(san(&pos, m), expected, "{uci} in {fen}");
        assert!(parse_user_move(&pos, expected) == Ok(m), "{expected} in {fen}");
        assert!(parse_user_move(&pos, uci) == Ok(m), "{uci} in {fen}");
    }
    let start = Position::startpos();
    assert!(parse_user_move(&start, "nf3") == Ok(start.parse_move("g1f3").unwrap()));
    assert!(parse_user_move(&start, "e5").is_err());
}

#[test]
fn hash_table_round_trip() {
    let tt = TT::new(1);
    let cases = [
        (0x1234_5678_9ABC_DEF0u64, Move::new(12, 28, DOUBLE_PUSH), 37, -5, 9, BOUND_EXACT, true, 0),
        (0xDEAD_BEEF_0BAD_F00D, Move::new(60, 62, KING_CASTLE), -31_990, NO_SCORE, 0, BOUND_UPPER, false, 7),
        (0x0F0F_0F0F_F0F0_F0F0, Move::NONE, 31_950, 31_000, 127, BOUND_LOWER, false, 30),
    ];
    for &(hash, mv, score, eval, depth, bound, pv, ply) in &cases {
        tt.store(hash, mv, score, eval, depth, bound, pv, ply);
    }
    for &(hash, mv, score, eval, depth, bound, pv, ply) in &cases {
        let e = tt.probe(hash, ply).expect("stored entry is found");
        assert!(e.mv == mv && e.score == score && e.eval == eval && e.depth == depth);
        assert!(e.bound == bound && e.pv == pv);
    }
    assert!(tt.probe(0x1111_2222_3333_4444, 0).is_none());
    // A mate score is stored relative to its node and read back relative to the reader's.
    let e = tt.probe(cases[1].0, 9).unwrap();
    assert_eq!(e.score, -31_990 + 2);
}

/// A table has the size asked for. Five positions for one bucket of four: the
/// one of an earlier search goes first, however deep, then the shallowest.
/// What a new result does not know, the old one still tells.
#[test]
fn hash_table_keeps_what_matters() {
    for mb in [1, 3, 16] {
        let held = |tt: TT| (HELD.with(|h| h.get().0), drop(tt)).0;
        assert_eq!(held(TT::new(mb)), mb << 20);
    }
    let tt = TT::new(1);
    let mv = Move::new(12, 28, DOUBLE_PUSH);
    // Small keys all fall into the first bucket; their six lowest bits are not the position's.
    let at = |key: u64| key << 6;
    let put = |key: u64, depth: i32| tt.store(at(key), mv, 10, 20, depth, BOUND_LOWER, false, 0);
    let there = || (1..=6).filter(|&key| tt.probe(at(key), 0).is_some()).collect::<Vec<u64>>();
    put(1, 11);
    for _ in 0..2 {
        tt.new_search();
    }
    for (key, depth) in [(2, 5), (3, 3), (4, 4), (5, 1)] {
        put(key, depth);
    }
    assert_eq!(there(), [2, 3, 4, 5]);
    put(6, 2);
    assert_eq!(there(), [2, 3, 4, 6]);
    // A bare evaluation changes nothing, a result without a move keeps the move.
    for (key, depth) in [(2, 5), (3, 3), (4, 4), (6, 2)] {
        tt.store(at(key), Move::NONE, NO_SCORE, 99, 0, BOUND_NONE, false, 0);
        let e = tt.probe(at(key), 0).unwrap();
        assert_eq!((e.score, e.eval, e.depth, e.bound), (10, 20, depth, BOUND_LOWER));
    }
    tt.store(at(2), Move::NONE, 7, 20, 6, BOUND_UPPER, false, 0);
    let e = tt.probe(at(2), 0).unwrap();
    assert!((e.score, e.depth, e.bound) == (7, 6, BOUND_UPPER) && e.mv == mv);
    tt.clear();
    assert!(there().is_empty());
}

/// The table counts how often in a row a deeper search gave the same answer. The same
/// depth once more does not count, and the other answer begins anew.
#[test]
fn hash_table_counts_steady_answers() {
    let tt = TT::new(1);
    let hash = 0x1234_5678_9ABC_DEF3;
    let times = |depth: i32, bound: u8| {
        tt.store(hash, Move::NONE, 10, 20, depth, bound, false, 0);
        tt.probe(hash, 0).unwrap().times
    };
    let given = [(5, BOUND_LOWER), (6, BOUND_LOWER), (6, BOUND_LOWER), (7, BOUND_LOWER), (8, BOUND_LOWER), (9, BOUND_LOWER), (10, BOUND_UPPER), (11, BOUND_UPPER)];
    assert_eq!(given.map(|(depth, bound)| times(depth, bound)), [0, 1, 1, 2, 3, 3, 0, 1]);
}

/// A new hash size or thread count never needs room for two tables.
#[test]
fn old_table_goes_before_the_new_one() {
    let mb = |bytes: usize| bytes >> 20;
    let mut engine = Engine::new(32, 1);
    engine.resize(32, 2);
    engine.resize(32, 2);
    let (now, most) = HELD.with(|h| h.get());
    assert!(mb(now) == 32 && mb(most) < 40, "{} MB now, {} at most", mb(now), mb(most));
}

fn search(fen: &str, depth: i32) -> (String, i32) {
    init();
    let mut engine = Engine::new(8, 1);
    engine.set_position(fen, &[]).unwrap();
    let r = engine.go_sync(Limits { depth: Some(depth), silent: true, ..Limits::default() });
    (r.best.to_uci(), r.score)
}

#[test]
fn finds_forced_mates() {
    // Back-rank mate in one.
    assert_eq!(search("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", 5), ("d1d8".into(), MATE - 1));
    // Mate in two: Kf7 Kh7, Rh1#. (Rg7 instead would be stalemate.)
    assert_eq!(search("7k/8/5K2/8/8/8/8/6R1 w - - 0 1", 10), ("f6f7".into(), MATE - 3));
    // King and queen against king: a forced win is seen as a mate score.
    let (_, score) = search("8/8/8/4k3/8/8/8/KQ6 w - - 0 1", 26);
    assert!(score >= MATE_IN_MAX, "score {score}");
    // The side being mated reports it too.
    let (_, score) = search("6k1/5ppp/8/8/8/8/5PPP/3R2K1 b - - 0 1", 6);
    assert!(score > -MATE_IN_MAX, "black to move can avoid the mate, score {score}");
}

#[test]
fn recognises_draws() {
    // Bare kings and king plus minor piece cannot win.
    assert_eq!(search("8/8/4k3/8/8/3K4/8/8 w - - 0 1", 6).1, 0);
    assert_eq!(search("8/8/4k3/8/8/3KN3/8/8 w - - 0 1", 6).1, 0);
    // Stalemate is the only way out: Qf7 would throw the win away, so it must not be played.
    let (best, score) = search("7k/8/6K1/8/8/8/8/5Q2 w - - 0 1", 8);
    assert!(score >= MATE_IN_MAX && best != "f1f7", "{best} {score}");
}

/// Every basic mate against a lone king is found before the fifty-move rule,
/// also at the few nodes the data generator spends: a win shuffled into a
/// draw would be learned as a draw.
#[test]
fn mates_a_lone_king() {
    init();
    let mut engine = Engine::new(8, 1);
    for fen in [
        "8/8/8/4k3/8/8/8/K6R w - - 0 1",
        "8/8/3k4/8/8/8/1R6/K7 w - - 0 1",
        "K7/8/8/3k4/8/8/8/7r w - - 0 1",
        "8/8/8/3k4/8/8/8/KQ6 w - - 0 1",
        "8/8/8/4k3/8/8/8/KBB5 w - - 0 1",
        "8/8/8/4k3/8/8/8/KBN5 w - - 0 1",
        "k7/8/8/8/8/8/5N2/5B1K w - - 0 1",
    ] {
        let mut moves: Vec<String> = Vec::new();
        loop {
            engine.set_position(fen, &moves.iter().map(String::as_str).collect::<Vec<_>>()).unwrap();
            let r = engine.go_sync(Limits { nodes: Some(5000), silent: true, ..Limits::default() });
            moves.push(r.best.to_uci());
            let mut pos = Position::from_fen(fen).unwrap();
            for m in &moves {
                let mv = pos.parse_move(m).unwrap();
                pos.make(mv);
            }
            if pos.legal_moves().len == 0 {
                assert!(pos.in_check(), "stalemate: {fen} {}", moves.join(" "));
                break;
            }
            assert!(pos.halfmove < 100 && !pos.is_insufficient_material(), "drawn: {fen} {}", moves.join(" "));
        }
    }
}

/// The hundredth half-move without a capture or pawn move may still be mate;
/// one later the game was drawn. That holds as well for a mate that an
/// earlier search, with moves to spare, left in the hash table.
#[test]
fn mates_before_the_fifty_moves_are_over() {
    init();
    let mut engine = Engine::new(8, 1);
    let mut score = |counter: usize, fresh: bool| {
        if fresh {
            engine.new_game();
        }
        // Mate in two: Kf7 Kh7, Rh1#.
        engine.set_position(&format!("7k/8/5K2/8/8/8/8/6R1 w - - {counter} 90"), &[]).unwrap();
        engine.go_sync(Limits { depth: Some(8), silent: true, ..Limits::default() }).score
    };
    assert_eq!(score(97, true), MATE - 3);
    assert_eq!(score(98, true), 0);
    assert_eq!(score(92, true), MATE - 3);
    assert_eq!(score(98, false), 0);
    assert_eq!(score(97, false), MATE - 3);
}

/// The side that is lost takes the draw there is: a stalemate, a repetition.
#[test]
fn saves_the_draw() {
    // A draw is worth up to `draw_most` centipawns to the side that is behind.
    let most = crate::params::draw_most();
    // The white king has no move: the rook gives check until it is taken.
    assert!(search("8/R7/8/8/8/6k1/5q2/7K w - - 0 1", 15).1.abs() <= most);
    // A queen checks for ever from e8 and h5; without that White is lost.
    assert!(search("6k1/6p1/8/7Q/8/8/1q4PP/r5BK w - - 0 1", 9).1.abs() <= most);
}

/// The same search takes the same nodes, and so does the first of a new
/// game: nothing is left of the one before.
#[test]
fn search_is_deterministic() {
    init();
    let fen = "r1bqk2r/pp2bppp/2n1pn2/3p4/2PP4/2N2N2/PP2BPPP/R1BQ1RK1 b kq - 0 8";
    let think = |engine: &mut Engine, fen: &str| {
        engine.set_position(fen, &[]).unwrap();
        let r = engine.go_sync(Limits { depth: Some(9), silent: true, ..Limits::default() });
        (r.best.to_uci(), r.score, r.nodes)
    };
    let mut engine = Engine::new(8, 1);
    let first = think(&mut engine, fen);
    assert_ne!(think(&mut engine, fen), first, "the table helps");
    think(&mut engine, START_FEN);
    engine.new_game();
    assert_eq!(think(&mut engine, fen), first);
    assert_eq!(think(&mut Engine::new(8, 1), fen), first);
}

/// The answer does not wait for a helper that overlooks the stop, and `go`
/// does not return before that helper has ended.
#[cfg(feature = "tune")]
#[test]
fn answers_without_the_helpers() {
    use crate::search::{self, Shared, go};
    use std::time::Instant;
    init();
    let sh = Shared::new(1, 2);
    let mut workers = search::workers(&sh);
    let limits = Limits { movetime: Some(20), silent: true, ..Limits::default() };
    std::thread::Builder::new()
        .stack_size(32 << 20)
        .spawn(move || {
            crate::params::set("smp_late", 1000);
            let start = Instant::now();
            let mut answered = 0;
            go(&mut workers, &Position::startpos(), &limits, |_| answered = start.elapsed().as_millis());
            crate::params::set("smp_late", 0);
            assert!(answered < 1000, "{answered}");
            assert!(start.elapsed().as_millis() >= 1000);
        })
        .unwrap()
        .join()
        .unwrap();
}

/// Accumulators updated move by move, lazily and across king moves that
/// change a view's orientation, must equal ones computed from scratch.
#[test]
fn network_updates_are_exact() {
    init();
    let net = nnue::random_network(0x5EED);
    let mut rng = Rng(99);
    let mut acc = nnue::Accumulators::new();
    let mut checked = 0;
    for game in 0..300 {
        let mut pos = Position::from_fen(crate::PERFT_SUITE[game % crate::PERFT_SUITE.len()].0).unwrap();
        acc.reset(&net, &pos);
        for ply in 1..=100 {
            let legal = pos.legal_moves();
            if legal.len == 0 {
                break;
            }
            // Prefer king moves now and then so orientation changes are exercised.
            let kings: Vec<Move> =
                legal.as_slice().iter().copied().filter(|m| pos.piece_on(m.from()) % 6 == KING).collect();
            let mv = if !kings.is_empty() && rng.next() % 4 == 0 {
                kings[rng.next() as usize % kings.len()]
            } else {
                legal.get(rng.next() as usize % legal.len)
            };
            acc.push(ply, &pos, mv);
            pos.make(mv);
            // Evaluating only sometimes leaves chains of pending updates.
            if rng.next() % 3 == 0 {
                assert_eq!(
                    acc.evaluate(&net, &pos, ply),
                    nnue::evaluate_fresh(&net, &pos),
                    "after {} in game {game} ply {ply}: {}",
                    mv.to_uci(),
                    pos.fen()
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 5000);
}

/// Plays `moves` from `fen`; returns the position reached and the hashes of
/// the positions before it, oldest first, as the search keeps them.
fn play_line(fen: &str, moves: &[&str]) -> (Position, Vec<u64>) {
    init();
    let mut pos = Position::from_fen(fen).unwrap();
    let mut keys = Vec::new();
    for m in moves {
        let mv = pos.parse_move(m).unwrap();
        keys.push(pos.hash);
        pos.make(mv);
    }
    (pos, keys)
}

#[test]
fn upcoming_repetition_cases() {
    // White's knight went out and back; Black's knight can go back too.
    let (pos, keys) = play_line(START_FEN, &["g1f3", "g8f6", "f3g1"]);
    assert!(pos.upcoming_repetition(&keys, 3), "the start position is the root");
    assert!(!pos.upcoming_repetition(&keys, 2), "before the root it occurred only once");
    let (pos, keys) = play_line(START_FEN, &["g1f3", "g8f6", "f3g1", "f6g8", "g1f3", "g8f6", "f3g1"]);
    assert!(pos.upcoming_repetition(&keys, 0), "before the root it occurred twice");
    // Both white knights moved: no single move restores the start.
    let (pos, keys) = play_line(START_FEN, &["g1f3", "g8f6", "b1c3"]);
    assert!(!pos.upcoming_repetition(&keys, 3));
    // The rook went a1-a2-h2-h1 while the black king went round and back:
    // h1-a1 restores the start unless the white king stands between.
    let route = ["e8e7", "a1a2", "e7d7", "a2h2", "d7d8", "h2h1", "d8e8"];
    let (pos, keys) = play_line("4k3/8/8/8/8/2K5/8/R7 b - - 0 1", &route);
    assert!(pos.upcoming_repetition(&keys, 7));
    assert!(!pos.upcoming_repetition(&keys, 6));
    let (pos, keys) = play_line("4k3/8/8/8/8/8/8/R2K4 b - - 0 1", &route);
    assert!(!pos.upcoming_repetition(&keys, 7), "d1 blocks the rook");
}

/// An en passant square behind a pawn that nothing may legally take is no part
/// of the position: the arbiter counts the position after the double step
/// and the same one later as one and the same.
#[test]
fn pinned_en_passant_is_no_right() {
    // The pawn on d4 is pinned to its king by the rook.
    let fen = "3k4/8/8/8/3p4/8/4P3/3RK3 w - - 0 1";
    let shuffle = ["d8e8", "e1f1", "e8d8", "f1e1"];
    let (pos, keys) = play_line(fen, &[&["e2e4"][..], &shuffle, &shuffle].concat());
    assert_eq!(keys.iter().filter(|&&k| k == pos.hash).count(), 2);
    let again = Position::from_fen("3k4/8/8/8/3pP3/8/8/3RK3 b - e3 0 1").unwrap();
    assert_eq!(again.hash, pos.hash);
    // With the king aside the pawn may take.
    let (pos, _) = play_line("2k5/8/8/8/3p4/8/4P3/3RK3 w - - 0 1", &["e2e4"]);
    assert!(pos.ep != NO_SQ && pos.parse_move("d4e3").is_some());
}

/// The search's repetition rule (`is_draw` without the fifty-move and
/// material draws), for a position with `keys` before it at `ply`.
fn repeats(pos: &Position, keys: &[u64], ply: usize) -> bool {
    let n = keys.len();
    let limit = (pos.halfmove as usize).min(n);
    let mut seen = 0;
    let mut d = 4;
    while d <= limit {
        if keys[n - d] == pos.hash {
            seen += 1;
            if d <= ply || seen == 2 {
                return true;
            }
        }
        d += 2;
    }
    false
}

/// The cuckoo test answers exactly what trying every legal move and asking
/// the repetition rule about the position it leads to would answer.
#[test]
fn upcoming_repetition_matches_trying_every_move() {
    init();
    let mut rng = Rng(0x0C0C_00C0_FFEE_1234);
    let fens = [
        "4k3/8/8/8/8/8/8/R2K4 b - - 0 1",
        "r3k3/8/2n5/8/8/5N2/8/R2QK3 w - - 0 1",
        "4k3/2b5/8/8/3q4/8/1B6/4K2R w - - 0 1",
        "r3k2r/8/2n5/8/8/5B2/8/R3K2R w KQkq - 0 1",
    ];
    let (mut checked, mut found) = (0, 0);
    for fen in fens {
        for _ in 0..30 {
            let mut pos = Position::from_fen(fen).unwrap();
            let mut keys: Vec<u64> = Vec::new();
            let mut played: Vec<Move> = Vec::new();
            for _ in 0..60 {
                let legal = pos.legal_moves();
                if legal.len == 0 {
                    break;
                }
                let mut child_keys = keys.clone();
                child_keys.push(pos.hash);
                for ply in [0, 1, 2, 3, 4, 5, 7, 9, 13, 63] {
                    let expected = legal.as_slice().iter().any(|&mv| {
                        let mut child = pos;
                        child.make(mv);
                        repeats(&child, &child_keys, ply + 1)
                    });
                    assert_eq!(
                        pos.upcoming_repetition(&keys, ply),
                        expected,
                        "ply {ply}, {} after {:?}",
                        pos.fen(),
                        played.iter().map(|m| m.to_uci()).collect::<Vec<_>>()
                    );
                    checked += 1;
                    found += expected as usize;
                }
                // Mostly undo our own last move when we can, so positions repeat.
                let undo = played.len().checked_sub(2).map(|i| played[i]).and_then(|prev| {
                    legal.as_slice().iter().copied().find(|m| m.from() == prev.to() && m.to() == prev.from())
                });
                let mv = match undo {
                    Some(m) if rng.next() % 3 != 0 => m,
                    _ => legal.as_slice()[(rng.next() % legal.len as u64) as usize],
                };
                keys.push(pos.hash);
                played.push(mv);
                pos.make(mv);
            }
        }
    }
    assert!(checked > 20_000 && found > 1_000, "checked {checked}, found {found}");
}

#[test]
fn the_best_exchange_is_worth_what_see_says() {
    init();
    let count = if cfg!(debug_assertions) { 500 } else { 20_000 };
    let (mut asked, mut less) = (0, 0);
    for pos in random_positions(count, 37) {
        // (What a pawn wins by promoting is not counted.)
        let seventh = if pos.stm == WHITE { RANK_7 } else { RANK_2 };
        if pos.in_check() || pos.piece_bb(pos.stm, PAWN) & seventh != 0 {
            continue;
        }
        let takes = |m: &&Move| m.is_capture() && !m.is_en_passant();
        let most = pos.legal_moves().as_slice().iter().filter(takes).map(|&m| plain_see(&pos, m)).max().unwrap_or(0).max(0);
        let (won, mv) = pos.best_exchange(!0);
        assert!(won <= most, "{won} for {most} in {}", pos.fen());
        if won > 0 {
            assert!(pos.is_pseudo_legal(mv) && pos.is_legal(mv));
            assert_eq!(won, plain_see(&pos, mv), "{} in {}", mv.to_uci(), pos.fen());
        }
        asked += 1;
        less += (won < most) as i32;
    }
    // Now and then a dearer man takes better than the cheapest.
    assert!(less * 200 <= asked, "{less} of {asked}");
}

#[test]
fn a_lost_man_is_made_up_for() {
    init();
    let amended = |fen: &str, mv: &str| {
        let pos = Position::from_fen(fen).unwrap();
        let mv = pos.parse_move(mv).unwrap();
        assert!(!pos.see_ge(mv, 0));
        pos.is_amended(mv)
    };
    // The pawn that takes the knight guards the bishop too, ...
    assert!(amended("6k1/8/8/4p3/5b2/1N6/8/5RK1 w - - 0 1", "b3d4"));
    // ... which another pawn guards here.
    assert!(!amended("6k1/8/8/4p1p1/5b2/1N6/8/5RK1 w - - 0 1", "b3d4"));
    // The bishop opens the rook's line to the queen.
    assert!(amended("3q3k/8/p7/8/8/3B4/8/3R2K1 w - - 0 1", "d3b5"));
    // One of two that can take has nothing else to do.
    assert!(!amended("6k1/8/8/2p1p3/5b2/1N6/8/5RK1 w - - 0 1", "b3d4"));
}
