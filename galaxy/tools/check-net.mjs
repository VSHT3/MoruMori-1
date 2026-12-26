// Compares src/net.js with the engine, number for number.
//
//   node tools/check-net.mjs [net file] [engine binary]
//
// The engine must be built for the shape of the network. Positions come from
// seeded random play, about as many for every number of men.

import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Position, START_FEN } from '../src/chess.js';
import { evaluate, netFor, parseNet, signal, starSources } from '../src/net.js';
import { edgeBlocks } from '../src/scene.js';

const inRepo = (path) => fileURLToPath(new URL(`../../${path}`, import.meta.url));
const netFile = resolve(process.argv[2] ?? inRepo('nets/MoruMori-1.nnue'));
const engine = resolve(process.argv[3] ?? inRepo('target/release/MoruMori-1'));

const BANDS = 8; // 2-5 men, 6-9, ... 30-32: the output buckets of the engine
const PER_BAND = 48;
const PER_GAME = 3; // of one band
const MAX_GAMES = 4000;
const SHOWN = 10;

function randomNumbers(seed) {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let x = Math.imul(seed ^ (seed >>> 15), seed | 1);
    x ^= x + Math.imul(x ^ (x >>> 7), x | 61);
    return ((x ^ (x >>> 14)) >>> 0) / 2 ** 32;
  };
}

function samplePositions() {
  const random = randomNumbers(20261224);
  const pick = (list) => list[Math.floor(random() * list.length)];
  const bands = Array.from({ length: BANDS }, () => []);
  const seen = new Set();
  const full = () => bands.every((band) => band.length >= PER_BAND);
  let afterPromotion = 0;

  for (let game = 0; game < MAX_GAMES && !full(); game++) {
    // Some games trade quickly, some hardly; some push their pawns.
    const greed = random() * 0.6;
    const push = random() * 0.5;
    const taken = new Array(BANDS).fill(0);
    let position = Position.fromFen(START_FEN);
    let promoted = false;
    for (let ply = 0; ply < 400; ply++) {
      const moves = position.legalMoves();
      if (moves.length === 0) break;
      const promotions = moves.filter((m) => m.promotion >= 0);
      const captures = moves.filter((m) => m.captured >= 0);
      const pawns = moves.filter((m) => m.piece % 6 === 0);
      let from = moves;
      if (promotions.length && random() < 0.7) from = promotions;
      else if (captures.length && random() < greed) from = captures;
      else if (pawns.length && random() < push) from = pawns;
      const move = pick(from);
      promoted ||= move.promotion >= 0;
      position = position.play(move);

      const men = position.board.reduce((n, piece) => n + (piece >= 0 ? 1 : 0), 0);
      if (men === 2 && taken[0] > 0) break;
      const band = Math.min((men - 2) >> 2, BANDS - 1);
      if (bands[band].length >= PER_BAND || taken[band] >= PER_GAME || random() > 0.3 || position.inCheck()) continue;
      const fen = position.toFen();
      const key = fen.split(' ', 2).join(' ');
      if (seen.has(key)) continue;
      seen.add(key);
      taken[band]++;
      bands[band].push({ fen, position });
      if (promoted) afterPromotion++;
    }
  }
  if (!full()) throw new Error(`random play gave too few positions: ${bands.map((band) => band.length).join(', ')}`);
  return { samples: bands.flat(), afterPromotion };
}

function askEngine(samples) {
  // Without the castling rights: src/net.js does not know them yet, and a
  // network may (its rows of pawns on the first and the last rank).
  const bare = (fen) => fen.replace(/^(\S+ [wb]) \S+/, '$1 -');
  const input = samples.map(({ fen }) => `position fen ${bare(fen)}\neval\n`).join('') + 'quit\n';
  const run = spawnSync(engine, [], {
    input,
    encoding: 'utf8',
    maxBuffer: 1 << 28,
    env: { ...process.env, MORUMORI_NET: netFile },
  });
  if (run.error) throw new Error(`cannot run ${engine}: ${run.error.message}\n${run.stderr ?? ''}`.trim());
  const scores = [...run.stdout.matchAll(/^network evaluation: (-?\d+) cp \(side to move\)/gm)].map((m) => Number(m[1]));
  if (scores.length !== samples.length) {
    const said = `${run.stderr}\n${run.stdout}`.trim().split('\n').slice(0, SHOWN).join('\n');
    throw new Error(`the engine gave ${scores.length} evaluations for ${samples.length} positions. It said:\n${said}`);
  }
  return scores;
}

/** Follows the unscaled connections from the board to the score; returns what does not add up. */
function checkEdges(whole, position, activity) {
  const net = netFor(whole, position.board);
  const { hidden } = net;
  const { blocks } = edgeBlocks(net);
  const ones = { input: 1, pair: 1, mix: 1, deep: 1, out: 1, direct: 1 };
  const { edges } = signal(net, position, activity, ones);
  const head = net.heads[activity.bucket];
  const problems = [];
  const expect = (what, got, wanted) => {
    if (got !== wanted) problems.push(`${what}: ${got} from the edges, ${wanted} in the activity`);
  };
  const sum = (offset, stride, n) => {
    let total = 0;
    for (let i = 0; i < n; i++) total += edges[offset + i * stride];
    return total;
  };

  for (let star = 0; star < 2 * hidden; star++) {
    const colour = star < hidden ? 0 : 1;
    const own = star - colour * hidden;
    const got = sum(blocks.input.offset + star, 2 * hidden, 64) + net.bias[own];
    expect(`star ${star}`, got, activity.acc[colour][own]);
  }
  for (const colour of [0, 1]) {
    for (const star of [0, hidden - 1]) {
      const got = starSources(net, position, colour, star).reduce((total, s) => total + s.value, net.bias[star]);
      expect(`sources of star ${star} of side ${colour}`, got, activity.acc[colour][star]);
    }
  }

  let score;
  if (net.deep) {
    for (let n = 0; n < 16; n++) {
      expect(`ring 1 neuron ${n}`, sum(blocks.mix.offset + n, 16, hidden) + head.mixBias[n], activity.ring1[n]);
    }
    for (let n = 0; n < 32; n++) {
      const y = sum(blocks.deep.offset + n, 32, 16) + head.deepBias[n];
      expect(`ring 2 neuron ${n}`, Math.min(Math.max(Math.floor((y + 32) / 64), 0), 127), activity.act2[n]);
    }
    const total = sum(blocks.out.offset, 1, 33) + head.outBias;
    score = Number((BigInt(total) * BigInt(net.outScale)) / BigInt(127 * 1024 * 1024));
  } else {
    const total = Math.trunc(sum(blocks.direct.offset, 1, 2 * hidden) / 255) + head.outBias;
    score = Math.trunc((total * 400) / (255 * net.outScale)) + 0;
  }
  expect('score', Math.min(Math.max(score, -31871), 31871), activity.cp);
  return problems;
}

function main() {
  const net = parseNet(new Uint8Array(readFileSync(netFile)).buffer);
  const threats = net.rowWidth ? `, threat rows ${net.rowWidth} wide${net.pairs ? ' with pawn pairs' : ''}` : '';
  const several = net.parts ? `, ${net.parts.length} networks` : '';
  console.log(`${netFile}\nformat ${net.version}, ${net.hidden} wide, ${net.inputBuckets} king bucket(s)${threats}${several}`);

  const { samples, afterPromotion } = samplePositions();
  const black = samples.filter(({ position }) => position.stm === 1).length;
  console.log(
    `${samples.length} positions, ${PER_BAND} for each of ${BANDS} ranges of men; ` +
      `${samples.length - black} with White to move, ${black} with Black; ${afterPromotion} after a promotion`,
  );
  if (net.parts) {
    const asked = net.parts.map((part) => samples.filter(({ position }) => netFor(net, position.board) === part).length);
    console.log(`networks asked: ${asked.join(', ')} times`);
    if (asked.includes(0)) throw new Error('a network of the file is never asked, so this says nothing about it');
  }
  const scores = askEngine(samples);

  let wrongScores = 0;
  let wrongEdges = 0;
  samples.forEach(({ fen, position }, i) => {
    const activity = evaluate(net, position);
    if (activity.cp !== scores[i]) {
      if (wrongScores++ < SHOWN) console.log(`MISMATCH ${fen}\n  engine ${scores[i]}, net.js ${activity.cp}`);
    }
    const problems = checkEdges(net, position, activity);
    if (problems.length) {
      if (wrongEdges++ < SHOWN) console.log(`EDGES ${fen}\n  ${problems.length} wrong, first: ${problems[0]}`);
    }
  });
  console.log(`evaluations: ${samples.length - wrongScores} equal, ${wrongScores} different`);
  console.log(`connections: ${samples.length - wrongEdges} positions add up, ${wrongEdges} do not`);
  return wrongScores + wrongEdges === 0;
}

try {
  process.exitCode = main() ? 0 : 1;
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
