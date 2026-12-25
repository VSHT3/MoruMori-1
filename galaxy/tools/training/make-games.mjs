// Lets our engine play itself for the swarm of small boards in the scene
// Training, the way its training games are made: one thread, 5,000 nodes a move.
//   nice -n 15 node tools/training/make-games.mjs [games = 48] [first seed = 1]
// The first 8 plies are drawn at random from the engine's own best moves. A game
// that is still open after 160 plies is left out. Writes assets/training/games.json.

import { spawn } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { Position, START_FEN } from '../../src/chess.js';
import { random } from './lib.mjs';

const ENGINE = process.env.ENGINE ?? fileURLToPath(new URL('../../../target/release/MoruMori-1', import.meta.url));
const OUT = fileURLToPath(new URL('../../assets/training/', import.meta.url));

const NODES = 5_000;
const MOST_PLIES = 160;
const OPENING_PLIES = 8;
const OPENING_LINES = 8;
const OPENING_MARGIN = 60;
// At the last ply a game counts as won if both sides have agreed on it this long.
const WON = 800;
const WON_PLIES = 8;

const [games = 48, firstSeed = 1] = process.argv.slice(2).map(Number);

class Engine {
  #process = spawn(ENGINE, [], { stdio: ['pipe', 'pipe', 'inherit'] });
  #waiting = null; // { last, lines, resolve }

  constructor() {
    const fail = (why) => {
      console.error(`the engine stopped: ${why}`);
      process.exit(1);
    };
    this.#process.on('error', fail);
    this.#process.on('exit', (code) => this.#waiting && fail(code));
    createInterface({ input: this.#process.stdout }).on('line', (line) => {
      const waiting = this.#waiting;
      if (!waiting) return;
      waiting.lines.push(line);
      if (!line.startsWith(waiting.last)) return;
      this.#waiting = null;
      waiting.resolve(waiting.lines);
    });
  }

  /** Sends the commands; the lines heard up to the one that starts with `last`. */
  ask(commands, last) {
    return new Promise((resolve) => {
      this.#waiting = { last, lines: [], resolve };
      this.#process.stdin.write(`${commands.join('\n')}\n`);
    });
  }

  /** The best lines, best first: [{ uci, cp (side to move) }]. */
  async search(played, count) {
    const heard = await this.ask([
      `setoption name MultiPV value ${count}`,
      `position fen ${START_FEN}${played.length ? ` moves ${played.join(' ')}` : ''}`,
      `go nodes ${NODES}`,
    ], 'bestmove');
    const found = [];
    for (const text of heard) {
      const words = text.split(' ');
      if (words[0] !== 'info' || !words.includes('score') || !words.includes('pv')) continue;
      const after = (name) => words[words.indexOf(name) + 1];
      const value = Number(words[words.indexOf('score') + 2]);
      // Mate in n moves as 10000 - plies.
      const cp = after('score') === 'mate' ? (value > 0 ? 10_001 - 2 * value : -10_000 - 2 * value) : value;
      found[words.includes('multipv') ? after('multipv') - 1 : 0] = { uci: after('pv'), cp };
    }
    const best = heard.at(-1).split(' ')[1];
    if (count === 1 && found[0]?.uci !== best) throw new Error(`the engine plays ${best} but reports ${found[0]?.uci}`);
    return found;
  }

  quit() {
    this.#process.stdin.end('quit\n');
  }
}

const keyOf = (position) => position.toFen().split(' ').slice(0, 4).join(' ');

/** Kings alone, or with a single knight or bishop between them. */
function isBare({ board }) {
  const rest = [...board].filter((piece) => piece >= 0 && piece % 6 !== 5);
  return rest.length === 0 || (rest.length === 1 && (rest[0] % 6 === 1 || rest[0] % 6 === 2));
}

/** [result, how it ended] of a finished game, else null. */
function ending(position, seen, scores) {
  if (position.legalMoves().length === 0) {
    return position.inCheck() ? [position.stm === 0 ? '0-1' : '1-0', 'checkmate'] : ['1/2-1/2', 'stalemate'];
  }
  if (seen.get(keyOf(position)) >= 3) return ['1/2-1/2', 'repetition'];
  if (position.half >= 100) return ['1/2-1/2', 'fifty moves'];
  if (isBare(position)) return ['1/2-1/2', 'bare kings'];
  if (scores.length < MOST_PLIES) return null;
  const last = scores.slice(-WON_PLIES);
  if (last.every((cp) => cp >= WON)) return ['1-0', 'given up'];
  if (last.every((cp) => cp <= -WON)) return ['0-1', 'given up'];
  return ['*', 'too long'];
}

async function playGame(engine, seed) {
  const rng = random(seed);
  await engine.ask(['ucinewgame', 'isready'], 'readyok');
  let position = Position.fromFen(START_FEN);
  const seen = new Map([[keyOf(position), 1]]);
  const moves = [];
  const scores = [];
  for (let end = null; ; ) {
    if ((end = ending(position, seen, scores))) return { start: START_FEN, moves, scores, result: end[0], end: end[1] };
    const opening = moves.length < OPENING_PLIES;
    const lines = await engine.search(moves, opening ? OPENING_LINES : 1);
    const choice = lines.filter(({ cp }) => cp >= lines[0].cp - OPENING_MARGIN);
    const { uci, cp } = opening ? choice[Math.floor(rng() * choice.length)] : lines[0];
    scores.push(position.stm === 0 || cp === 0 ? cp : -cp);
    moves.push(uci);
    position = position.play(uci);
    seen.set(keyOf(position), (seen.get(keyOf(position)) ?? 0) + 1);
  }
}

const engine = new Engine();
await engine.ask(['uci'], 'uciok');
await engine.ask(['setoption name Threads value 1', 'setoption name Hash value 16', 'isready'], 'readyok');
const kept = [];
const ends = {};
for (let seed = firstSeed; kept.length < games; seed++) {
  const game = await playGame(engine, seed);
  const name = `${game.result} ${game.end}`;
  ends[name] = (ends[name] ?? 0) + 1;
  if (game.result !== '*') kept.push(game);
}
engine.quit();
mkdirSync(OUT, { recursive: true });
writeFileSync(`${OUT}games.json`, `[\n${kept.map((game) => JSON.stringify(game)).join(',\n')}\n]\n`);
console.log(`${kept.length} games, ${kept.reduce((n, { moves }) => n + moves.length, 0)} plies`, ends);
