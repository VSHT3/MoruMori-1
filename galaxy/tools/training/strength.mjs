// How much stronger the training makes the network: snapshots play each other
// at 2,000 nodes a move, each one the next two of a ladder.
//
//   node tools/training/strength.mjs play ENGINE OUT/raw GAMES.pgn [games a pair = 120]
//   node tools/training/strength.mjs rate GAMES.pgn
//
// `play` needs fastchess on the PATH and an engine built for this shape of network:
//   MORUMORI_BUNDLE=OUT/raw/000000.nnue cargo build --release --target-dir target/s256
// Every opening (the engine's own `openings`) is played twice, colours changed.
// `rate` writes Elo above snapshot 0 and its 95% margin to assets/training/run.json,
// for the players the page has.

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { random } from './lib.mjs';

const ASSETS = fileURLToPath(new URL('../../assets/training/', import.meta.url));
const NODES = 2_000;
const GAMES_AT_ONCE = 4;
const RESAMPLES = 400;
// Steps of the training. Where the network gets better fast they are close
// together, some of them not on the page: a player that wins every game against
// the one below could not be rated.
const LADDER = [
  0, 40, 54, 68, 72, 76, 81, 85, 91, 96, 102, 108, 114, 121, 161, 215, 406, 1085, 3444, 12069,
];

const run = JSON.parse(readFileSync(`${ASSETS}run.json`, 'utf8'));
const [task, ...rest] = process.argv.slice(2);
if (task === 'play') play(...rest);
else if (task === 'rate') rate(...rest);
else {
  console.error('usage: node tools/training/strength.mjs play ENGINE OUT/raw GAMES.pgn [games] | rate GAMES.pgn');
  process.exit(2);
}

function play(engine, raw, pgn, games = '120') {
  const folder = mkdtempSync(join(tmpdir(), 'ladder-'));
  const book = join(folder, 'openings.epd');
  writeFileSync(book, execFileSync(resolve(engine), ['openings'], { maxBuffer: 1 << 26 }));
  const player = (step) =>
    ['-engine', `cmd=${resolve(engine)}`, `name=${step}`, `option.EvalFile=${resolve(raw, `${String(step).padStart(6, '0')}.nnue`)}`];
  let seed = 1;
  LADDER.forEach((step, i) => {
    for (const other of LADDER.slice(i + 1, i + 3)) {
      const { status, stdout } = spawnSync('fastchess', [
        ...player(step), ...player(other), '-each', `nodes=${NODES}`, 'option.Hash=8', 'option.Threads=1',
        '-openings', `file=${book}`, 'format=epd', 'order=random', '-srand', String(seed++),
        '-games', '2', '-rounds', String(Math.ceil(Number(games) / 2)), '-repeat', '-maxmoves', '200',
        '-concurrency', String(GAMES_AT_ONCE), '-ratinginterval', '0', '-pgnout', `file=${resolve(pgn)}`, 'min=true',
      ], { cwd: folder, encoding: 'utf8' });
      if (status !== 0) throw new Error(stdout.slice(-1000));
      console.log(`${step} v ${other}: ${stdout.match(/^Games:.*$/m)?.[0]}`);
    }
  });
}

function rate(pgn) {
  const text = readFileSync(pgn, 'utf8');
  const tags = (name) => [...text.matchAll(new RegExp(`^\\[${name} "(.*)"\\]`, 'gm'))].map((match) => match[1]);
  const [white, black, result, fen] = ['White', 'Black', 'Result', 'FEN'].map(tags);
  const steps = [...new Set(white)].map(Number).sort((a, b) => a - b);
  if (steps[0] !== 0) throw new Error('snapshot 0 did not play');
  const n = steps.length;
  // The two games of an opening belong together: { pair of players, the first one's points }.
  const twins = new Map();
  white.forEach((_, g) => {
    const points = { '1-0': 1, '0-1': 0, '1/2-1/2': 0.5 }[result[g]];
    if (points === undefined) return;
    const [w, b] = [steps.indexOf(Number(white[g])), steps.indexOf(Number(black[g]))];
    const [i, j] = [Math.min(w, b), Math.max(w, b)];
    const key = `${i} ${j} ${fen[g]}`;
    const twin = twins.get(key) ?? { i, j, points: 0, games: 0 };
    twin.points += w === i ? points : 1 - points;
    twin.games++;
    twins.set(key, twin);
  });
  const all = [...twins.values()];

  /** The Elo of every player above the first that fits the games best. */
  const fit = (list) => {
    const points = new Float64Array(n * n);
    const games = new Float64Array(n * n);
    for (const twin of list) {
      points[twin.i * n + twin.j] += twin.points;
      points[twin.j * n + twin.i] += twin.games - twin.points;
      games[twin.i * n + twin.j] += twin.games;
      games[twin.j * n + twin.i] += twin.games;
    }
    const strength = new Float64Array(n).fill(1);
    let moving = true;
    for (let round = 0; round < 20000 && moving; round++) {
      moving = false;
      for (let i = 0; i < n; i++) {
        let won = 0;
        let expected = 0;
        for (let j = 0; j < n; j++) {
          if (games[i * n + j] === 0) continue;
          won += points[i * n + j];
          expected += games[i * n + j] / (strength[i] + strength[j]);
        }
        const next = won / expected;
        if (Math.abs(next / strength[i] - 1) > 1e-7) moving = true;
        strength[i] = next;
      }
    }
    return { elo: Array.from(strength, (x) => 400 * Math.log10(x / strength[0])), points, games };
  };

  const { elo, points, games } = fit(all);
  const rng = random(1);
  const drawn = (list) => list.map(() => list[Math.floor(rng() * list.length)]);
  const byPair = Object.values(Object.groupBy(all, ({ i, j }) => `${i} ${j}`));
  const spread = Array.from({ length: RESAMPLES }, () => fit(byPair.flatMap(drawn)).elo);
  const margin = elo.map((x, i) => {
    const off = spread.map((sample) => Math.abs(sample[i] - x)).sort((a, b) => a - b);
    return off[Math.floor(0.95 * RESAMPLES)];
  });
  for (const shot of run.snapshots) shot.elo = shot.margin = null;
  steps.forEach((step, i) => {
    const row = steps.flatMap((other, j) => (j > i && games[i * n + j] ? [`${((100 * points[j * n + i]) / games[i * n + j]).toFixed(1)}% for ${other}`] : []));
    const shot = run.snapshots.find((one) => one.step === step);
    if (shot) [shot.elo, shot.margin] = [Math.round(elo[i]), Math.round(margin[i])];
    console.log(`step ${String(step).padStart(6)}${shot ? ' ' : '*'} ${elo[i].toFixed(0).padStart(5)} +/- ${margin[i].toFixed(0).padStart(3)}   ${row.join(', ')}`);
  });
  run.strength = `Elo above the first snapshot, from ${white.length.toLocaleString('en-US')} games between snapshots at ${NODES.toLocaleString('en-US')} nodes a move.`;
  console.log(run.strength);
  writeFileSync(`${ASSETS}run.json`, `${JSON.stringify(run, null, 1)}\n`);
}
