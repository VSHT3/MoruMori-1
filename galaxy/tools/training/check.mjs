// Checks assets/training as the page loads it.
//   node tools/training/check.mjs [engine built for this shape of network]
// With an engine, its evaluation of every snapshot is compared with src/net.js.

import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Position, START_FEN } from '../../src/chess.js';
import { evaluate } from '../../src/net.js';
import { loadTraining } from '../../src/training/data.js';
import { samplePositions } from './lib.mjs';

const ROOT = fileURLToPath(new URL('../../', import.meta.url));
const FOLDER = `${ROOT}assets/training/`;
const MOST_BYTES = 14e6;
const LAST_LINKS = 5; // per star
// How far stars may go from one snapshot to the next, in radii of the ball.
const MEAN_MOVE = 0.2;
const ANY_MOVE = 0.7;
const CLOSEST = 0.01;

let failures = 0;
function check(good, text) {
  if (!good) failures++;
  console.log(`${good ? 'ok  ' : 'FAIL'}  ${text}`);
}

globalThis.fetch = async (path) => new Response(readFileSync(ROOT + path));
let progress = 0;
const { run, net, layout, links, games } = await loadTraining((x) => (progress = x));
const { snapshots, hidden } = run;
const last = snapshots.length - 1;
const all = snapshots.map((_, i) => i);
check(progress === 1, 'all files are there and as long as run.json says');
const size = readdirSync(FOLDER).reduce((sum, name) => sum + statSync(FOLDER + name).size, 0);
check(size < MOST_BYTES, `${(size / 1e6).toFixed(1)} MB in all`);
console.log(`      ${run.how}`);

// ---- games

let plies = 0;
const wrong = [];
games.forEach(({ start, moves, scores, result }, g) => {
  try {
    let position = Position.fromFen(start);
    for (const uci of moves) position = position.play(uci);
    const over = position.legalMoves().length === 0 && position.inCheck();
    if (over && result !== (position.stm === 0 ? '0-1' : '1-0')) throw new Error(`mate, but ${result}`);
    if (scores.length !== moves.length || !scores.every(Number.isFinite)) throw new Error('scores');
    if (!['1-0', '0-1', '1/2-1/2'].includes(result)) throw new Error(result);
  } catch (error) {
    wrong.push(`${g}: ${error.message}`);
  }
  plies += moves.length;
});
check(wrong.length === 0, `${games.length} games, ${plies} plies, all moves legal ${wrong.join('; ')}`);

// ---- networks

const positions = [
  Position.fromFen(START_FEN),
  // The engine does not evaluate a position in check.
  ...samplePositions(games, 200, 7).filter((position) => !position.inCheck()),
];
const scores = all.map((i) => positions.map((position) => evaluate(net(i), position)));
check(all.every((i) => net(i).hidden === hidden && net(i).deep && net(i).inputBuckets === 1 && !net(i).rowWidth),
  `${snapshots.length} networks, ${hidden} stars a side, format 3, no king buckets, no threats`);
check(scores.flat().every(({ white }) => Number.isFinite(white)), `evaluate is finite on ${positions.length} positions for each`);
check(snapshots[0].step === 0 && snapshots[0].positions === 0, 'the first is from before the training');
check(all.slice(1).every((i) => snapshots[i].positions > snapshots[i - 1].positions && snapshots[i].seconds > snapshots[i - 1].seconds),
  `positions and seconds rise, to ${snapshots[last].positions} and ${snapshots[last].seconds}`);
const losses = snapshots.map(({ heldOut }) => heldOut);
const rise = Math.max(...all.slice(1).map((i) => losses[i] / Math.min(...losses.slice(0, i)) - 1));
check(losses[last] === Math.min(...losses) && losses[last] < losses[0] / 5 && rise < 0.15,
  `the held-out loss falls from ${losses[0]} to ${losses[last]}, on the way at most ${(100 * rise).toFixed(1)}% above the best before`);
console.log(`      start position: ${scores[0][0].white} cp at first, ${scores[last][0].white} cp in the end`);
const rated = snapshots.filter(({ elo }) => elo !== null);
check(rated.length >= 6 && rated[0].step === 0 && rated.at(-1).elo > 100,
  `Elo at step ${rated.map(({ step, elo, margin }) => `${step}: ${elo} +/- ${margin}`).join(', ')}`);

// ---- places and links

const distance = (a, i, b, j) => Math.hypot(a[4 * i] - b[4 * j], a[4 * i + 1] - b[4 * j + 1], a[4 * i + 2] - b[4 * j + 2]);
let radius = 0;
let closest = Infinity;
for (const t of all) {
  const at = layout(t);
  for (let i = 0; i < hidden; i++) {
    radius = Math.max(radius, Math.hypot(at[4 * i], at[4 * i + 1], at[4 * i + 2]));
    for (let j = 0; j < i; j++) closest = Math.min(closest, distance(at, i, at, j));
  }
}
check(radius <= 1, `the stars are within ${radius.toFixed(3)} of the middle`);
check(closest >= CLOSEST, `and ${closest.toFixed(3)} apart at least`);
check(all.every((t) => layout(t).every((x, k) => Number.isFinite(x) && (k % 4 !== 3 || (x >= 0 && x <= 1)))), 'hues are 0..1');
check(layout(0).every((x, k) => k % 4 !== 3 || x === 0.5), 'the first cloud has one hue');

const moves = all.slice(1).map((t) => Array.from({ length: hidden }, (_, i) => distance(layout(t), i, layout(t - 1), i)));
const means = moves.map((list) => list.reduce((a, b) => a + b, 0) / hidden);
const furthest = moves.map((list) => Math.max(...list));
check(Math.max(...means) < MEAN_MOVE, `from one snapshot to the next stars move by ${Math.max(...means).toFixed(3)} at most on average`);
check(Math.max(...furthest) < ANY_MOVE, `and no star by more than ${Math.max(...furthest).toFixed(3)}`);

/** How far a rotation of the whole cloud could undo the movement: the turn, in degrees. */
const turns = all.slice(1).map((t) => {
  const [a, b] = [layout(t - 1), layout(t)];
  const spin = [0, 0, 0];
  let inertia = 0;
  for (let i = 0; i < 4 * hidden; i += 4) {
    spin[0] += a[i + 1] * b[i + 2] - a[i + 2] * b[i + 1];
    spin[1] += a[i + 2] * b[i] - a[i] * b[i + 2];
    spin[2] += a[i] * b[i + 1] - a[i + 1] * b[i];
    inertia += (2 / 3) * (a[i] ** 2 + a[i + 1] ** 2 + a[i + 2] ** 2);
  }
  return (Math.hypot(...spin) / inertia) * (180 / Math.PI);
});
check(Math.max(...turns) < 5, `the cloud as a whole turns by ${Math.max(...turns).toFixed(1)} degrees at most`);

const pairs = all.map((t) => {
  const list = links(t);
  return Array.from({ length: list.length / 2 }, (_, k) => list[2 * k] * hidden + list[2 * k + 1]);
});
check(pairs.every((list) => new Set(list).size === list.length && list.every((pair) => Math.floor(pair / hidden) < pair % hidden)),
  'every link is there once');
const kept = all.slice(8).map((t) => pairs[t - 1].filter((pair, k) => pairs[t][k] === pair).length / pairs[t - 1].length);
check(pairs[0].length < hidden / 4 && Math.abs(pairs[last].length / hidden - LAST_LINKS) < 1 && Math.min(...kept) > 0.6,
  `links: ${pairs[0].length} at first, ${pairs[last].length} in the end; ${(100 * Math.min(...kept)).toFixed(0)}% or more keep their place`);

// ---- the engine

if (process.argv[2]) {
  const folder = mkdtempSync(join(tmpdir(), 'snapshots-'));
  const nets = readFileSync(`${FOLDER}nets.bin`);
  let compared = 0;
  const different = [];
  for (const t of all) {
    const file = join(folder, `${t}.nnue`);
    writeFileSync(file, nets.subarray(snapshots[t].offset, snapshots[t].offset + run.bytes));
    const input = [`setoption name EvalFile value ${file}`, ...positions.map((position) => `position fen ${position.toFen()}\neval`), 'quit', ''].join('\n');
    const { stdout } = spawnSync(process.argv[2], [], { input, encoding: 'utf8', maxBuffer: 1 << 26 });
    const heard = [...stdout.matchAll(/^network evaluation: (-?\d+)/gm)].map((match) => Number(match[1]));
    if (heard.length !== positions.length) different.push(`${t}: ${heard.length} answers`);
    heard.forEach((cp, k) => {
      compared++;
      if (cp !== scores[t][k].cp) different.push(`${t}: ${cp}, not ${scores[t][k].cp}`);
    });
  }
  rmSync(folder, { recursive: true });
  check(different.length === 0, `the engine gives the same ${compared} scores ${different.slice(0, 5).join('; ')}`);
}

if (failures) {
  console.error(`${failures} checks failed`);
  process.exit(1);
}
