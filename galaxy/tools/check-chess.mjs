// Checks src/chess.js: counts of all move sequences, FEN, move names, special rules.
//   node tools/check-chess.mjs

import { Position, START_FEN } from '../src/chess.js';

let failures = 0;

function check(name, got, wanted) {
  const good = got === wanted;
  if (!good) failures++;
  console.log(`${good ? 'ok  ' : 'FAIL'} ${name}: ${got}${good ? '' : `, wanted ${wanted}`}`);
}

function perft(position, depth) {
  const moves = position.legalMoves();
  if (depth === 1) return moves.length;
  let count = 0;
  for (const move of moves) count += perft(position.play(move), depth - 1);
  return count;
}

const COUNTS = [
  [START_FEN, 4, 197281],
  ['r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1', 3, 97862],
  ['8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1', 4, 43238],
  ['r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1', 3, 9467],
  ['rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8', 3, 62379],
];
for (const [fen, depth, wanted] of COUNTS) check(`perft ${depth} of ${fen}`, perft(Position.fromFen(fen), depth), wanted);

const FENS = [
  ...COUNTS.map(([fen]) => fen),
  'rnbqkbnr/ppp1p1pp/8/3pPp2/8/8/PPPP1PPP/RNBQKBNR w KQkq f6 0 3',
  '4k3/8/8/8/8/8/8/4K2R b K - 13 57',
];
for (const fen of FENS) check('FEN', Position.fromFen(fen).toFen(), fen);

const NAMES = [
  [START_FEN, 'e2e4', 'e4'],
  [START_FEN, 'g1f3', 'Nf3'],
  ['4k3/8/8/8/8/8/3N4/1K4N1 w - - 0 1', 'd2f3', 'Ndf3'],
  ['4k3/8/8/R7/8/8/7K/R7 w - - 0 1', 'a1a3', 'R1a3'],
  ['1k6/8/8/8/4Q2Q/8/K7/7Q w - - 0 1', 'h4e1', 'Qh4e1'],
  // The other knight is pinned, so there is nothing to tell apart.
  ['4k3/8/8/8/1b6/2N5/8/4K1N1 w - - 0 1', 'g1e2', 'Ne2'],
  ['4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1', 'e5d6', 'exd6'],
  ['3rk3/2P5/8/8/8/8/8/4K3 w - - 0 1', 'c7d8q', 'cxd8=Q+'],
  ['3rk3/2P5/8/8/8/8/8/4K3 w - - 0 1', 'c7c8n', 'c8=N'],
  ['r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1', 'e8c8', 'O-O-O'],
  ['5k2/8/8/8/8/8/8/4K2R w K - 0 1', 'e1g1', 'O-O+'],
  ['rnbqkbnr/pppp1ppp/8/4p3/6P1/5P2/PPPPP2P/RNBQKBNR b KQkq - 0 2', 'd8h4', 'Qh4#'],
];
for (const [fen, uci, san] of NAMES) check(`name of ${uci}`, Position.fromFen(fen).moveSan(uci), san);

const LEGAL = [
  ['castling through an attacked square', '4kr2/8/8/8/8/8/8/R3K2R w KQ - 0 1', 'e1g1', false],
  ['castling away from the attack', '4kr2/8/8/8/8/8/8/R3K2R w KQ - 0 1', 'e1c1', true],
  ['castling with only the rook passing an attacked square', '1r2k3/8/8/8/8/8/8/R3K3 w Q - 0 1', 'e1c1', true],
  ['castling out of check', '4r1k1/8/8/8/8/8/8/R3K3 w Q - 0 1', 'e1c1', false],
  ['en passant that opens the rank to the king', '8/8/8/K2pP2r/8/8/8/4k3 w - d6 0 1', 'e5d6', false],
  ['pinned piece leaving its line', '4k3/4r3/8/8/8/8/4R3/4K3 w - - 0 1', 'e2d2', false],
  ['pinned piece along its line', '4k3/4r3/8/8/8/8/4R3/4K3 w - - 0 1', 'e2e7', true],
  ['promotion without a piece', '8/P6k/8/8/8/8/8/K7 w - - 0 1', 'a7a8', false],
];
for (const [name, fen, uci, wanted] of LEGAL) {
  let legal = true;
  try {
    Position.fromFen(fen).play(uci);
  } catch {
    legal = false;
  }
  check(name, legal, wanted);
}

const start = Position.fromFen(START_FEN);
check('en passant square nobody can use', start.play('e2e4').toFen(), 'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1');
check('en passant square in use', Position.fromFen('4k3/8/8/8/3p4/8/4P3/4K3 w - - 0 1').play('e2e4').toFen(), '4k3/8/8/8/3pP3/8/8/4K3 b - e3 0 1');
check('a piece dropped anywhere', start.place(3, 35)?.toFen(), 'rnbqkbnr/pppppppp/8/3Q4/8/8/PPPPPPPP/RNB1KBNR w - - 0 1');
check('onto a king', start.place(3, 60), null);
check('a pawn on the last rank', start.place(8, 56), null);
check('no piece', start.place(30, 31), null);

console.log(failures ? `${failures} failed` : 'all good');
process.exit(failures ? 1 : 0);
