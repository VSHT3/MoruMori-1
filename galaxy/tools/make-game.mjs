// Lets our own engine play itself until there is a game worth watching, and
// writes the best one to assets/game.json.
//   node tools/make-game.mjs [games = 24] [first seed = 1] [minutes = 9]
// One side thinks much less than the other, so that games end in checkmate.
// Light on the machine: one search at a time, on one thread.

import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { Position, START_FEN } from '../src/chess.js';

const ENGINE = fileURLToPath(new URL('../../target/release/MoruMori-1', import.meta.url));
const OUT = fileURLToPath(new URL('../assets/game.json', import.meta.url));

const OPENING_PLIES = 8;
const OPENING_NODES = 30_000;
const OPENING_LINES = 10;
const OPENING_MARGIN = 50;
const STRONG_NODES = 400_000;
const WEAK_NODES = [15_000, 8_000, 4_000]; // in turn, game by game
const MOST_PLIES = 120;
const VALUES = [1, 3, 3, 5, 9, 0];

const [games = 24, firstSeed = 1, minutes = 9] = process.argv.slice(2).map(Number);
if (![games, firstSeed, minutes].every(Number.isFinite) || games < 1 || minutes <= 0) {
  console.error('usage: node tools/make-game.mjs [games = 24] [first seed = 1] [minutes = 9]');
  process.exit(2);
}
const deadline = Date.now() + minutes * 60_000;

class Engine {
  #process;
  #waiting = null; // { last, lines, resolve, reject }
  #failure = null;

  constructor(path) {
    this.#process = spawn(path, [], { stdio: ['pipe', 'pipe', 'inherit'] });
    const fail = (error) => {
      this.#failure ??= error;
      this.#waiting?.reject(this.#failure);
      this.#waiting = null;
    };
    this.#process.on('error', fail);
    this.#process.on('exit', (code, signal) => fail(new Error(`the engine stopped (${signal ?? code})`)));
    this.#process.stdin.on('error', fail);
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
    return new Promise((resolve, reject) => {
      if (this.#failure) return reject(this.#failure);
      this.#waiting = { last, lines: [], resolve, reject };
      this.#process.stdin.write(commands.join('\n') + '\n');
    });
  }

  async start() {
    await this.ask(['uci'], 'uciok');
    await this.ask(['setoption name Threads value 1', 'setoption name Hash value 64', 'isready'], 'readyok');
  }

  newGame() {
    return this.ask(['ucinewgame', 'isready'], 'readyok');
  }

  /** The best lines, best first: [{ uci, cp (side to move), depth }]. */
  async search(moves, nodes, count = 1) {
    const heard = await this.ask([
      `setoption name MultiPV value ${count}`,
      `position fen ${START_FEN}${moves.length ? ` moves ${moves.join(' ')}` : ''}`,
      `go nodes ${nodes}`,
    ], 'bestmove');
    // Deeper reports replace earlier ones.
    const found = [];
    for (const text of heard) {
      const words = text.split(' ');
      const after = (name) => words[words.indexOf(name) + 1];
      if (words[0] !== 'info' || !words.includes('score') || !words.includes('pv')) continue;
      const value = Number(words[words.indexOf('score') + 2]);
      const cp = after('score') === 'mate' ? mateToCp(value) : value;
      found[words.includes('multipv') ? after('multipv') - 1 : 0] = { uci: after('pv'), cp, depth: Number(after('depth')) };
    }
    const best = heard.at(-1).split(' ')[1];
    if (found[0]?.uci !== best) throw new Error(`the engine plays ${best} but reports ${found[0]?.uci}`);
    return found;
  }

  quit() {
    if (!this.#failure) this.#process.stdin.end('quit\n');
  }
}

/** Mate in n moves (negative: against us) as +/-(10000 - plies). */
function mateToCp(n) {
  return n > 0 ? 10_000 - (2 * n - 1) : -(10_000 + 2 * n);
}

/** Random numbers 0..1 that depend on the seed alone. */
function randomFrom(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x9e3779b9) >>> 0;
    let x = state;
    x = Math.imul(x ^ (x >>> 15), 0x2c1b3c6d);
    x = Math.imul(x ^ (x >>> 13), 0x297a2d39);
    return ((x ^ (x >>> 16)) >>> 0) / 2 ** 32;
  };
}

/** White's pieces minus Black's, in pawns. */
function balance({ board }) {
  let sum = 0;
  for (const piece of board) if (piece >= 0) sum += piece < 6 ? VALUES[piece] : -VALUES[piece - 6];
  return sum;
}

/** Kings alone, or with a single knight or bishop between them. */
function isBare({ board }) {
  const rest = [...board].filter((piece) => piece >= 0 && piece % 6 !== 5);
  return rest.length === 0 || (rest.length === 1 && (rest[0] % 6 === 1 || rest[0] % 6 === 2));
}

/** How the game has ended, or null. `seen` counts the positions so far. */
function ending(position, seen, plies) {
  if (position.legalMoves().length === 0) return position.inCheck() ? 'checkmate' : 'stalemate';
  if (seen.get(positionKey(position)) >= 3) return 'threefold repetition';
  if (position.half >= 100) return 'fifty-move rule';
  if (isBare(position)) return 'bare material';
  if (plies >= MOST_PLIES) return `${MOST_PLIES} plies`;
  return null;
}

function positionKey(position) {
  return position.toFen().split(' ').slice(0, 4).join(' ');
}

/** Plays one game. Null if `mayStop` said so on the way. */
async function playGame(engines, seed, weakNodes, mayStop) {
  const random = randomFrom(seed);
  const strong = random() < 0.5 ? 0 : 1;
  const nodes = strong === 0 ? [STRONG_NODES, weakNodes] : [weakNodes, STRONG_NODES];
  for (const engine of engines) await engine.newGame();

  let position = Position.fromFen(START_FEN);
  const positions = [position], moves = [], played = [], seen = new Map([[positionKey(position), 1]]);
  let end = null;
  while (!end) {
    if (mayStop()) return null;
    const { stm } = position;
    const opening = moves.length < OPENING_PLIES;
    const lines = opening
      ? await engines[stm].search(played, OPENING_NODES, OPENING_LINES)
      : await engines[stm].search(played, nodes[stm]);
    const choice = lines.filter((line) => line.cp >= lines[0].cp - OPENING_MARGIN);
    const { uci, cp, depth } = opening ? choice[Math.floor(random() * choice.length)] : lines[0];

    const san = position.moveSan(uci);
    position = position.play(uci);
    moves.push({ uci, san, cp: stm === 0 || cp === 0 ? cp : -cp, depth });
    played.push(uci);
    positions.push(position);
    const key = positionKey(position);
    seen.set(key, (seen.get(key) ?? 0) + 1);
    end = ending(position, seen, moves.length);
  }
  const mate = end === 'checkmate';
  const winner = mate ? position.stm ^ 1 : -1;
  return { seed, nodes, moves, positions, end, winner, result: mate ? ['1-0', '0-1'][winner] : '1/2-1/2' };
}

/**
 * Material the winner gave and did not get back within two moves, although
 * its own search still saw it clearly ahead: [{ move, pawns }].
 */
function sacrifices({ moves, positions, winner }) {
  const side = winner === 0 ? 1 : -1;
  const material = positions.map((position) => side * balance(position));
  const at = (ply) => material[Math.min(Math.max(ply, 0), material.length - 1)];
  const found = [];
  // `ply` is a capture by the loser; the winner moved just before and after it.
  for (let ply = 1; ply < moves.length - 1; ply++) {
    if (ply % 2 === winner || !moves[ply].san.includes('x')) continue;
    if (Math.min(side * moves[ply - 1].cp, side * moves[ply + 1].cp) < 150) continue;
    const before = Math.min(at(ply - 1), at(ply - 3));
    const afterwards = Math.max(at(ply + 2), at(ply + 4));
    if (before - afterwards >= 2) found.push({ move: numbered(moves, ply), pawns: before - afterwards });
  }
  return found;
}

/** "23...Qxg2" */
function numbered(moves, ply) {
  return `${(ply >> 1) + 1}${ply % 2 ? '...' : '.'}${moves[ply].san}`;
}

/** Points for what a visitor enjoys, with the reasons in words. */
function judge(game) {
  const { moves, positions } = game;
  const plies = moves.length;
  const given = sacrifices(game);
  const captures = moves.filter((move) => move.san.includes('x')).length;
  const checks = moves.filter((move) => /[+#]$/.test(move.san)).length;
  const lost = positions.findIndex(({ board }) => !board.includes(4) || !board.includes(10));
  const queens = lost < 0 ? plies : lost;

  const parts = {
    length: 20 - Math.max(0, 50 - plies, plies - 90),
    sacrifices: Math.min(45, given.reduce((sum, { pawns }) => sum + 6 * Math.min(pawns, 9), 0)),
    captures: Math.min(captures, 24),
    checks: 1.5 * Math.min(checks, 12),
    queens: 25 * queens / plies,
  };
  const points = Object.values(parts).reduce((sum, value) => sum + value, 0);
  const what = [
    `${plies} plies (${parts.length} points)`,
    `${given.length ? `given up with ${given.map(({ move, pawns }) => `${move} [${pawns}]`).join(', ')}` : 'no sacrifice'} (${parts.sacrifices})`,
    `${captures} captures (${parts.captures})`,
    `${checks} checks (${parts.checks})`,
    `both queens on the board for ${queens} plies (${parts.queens.toFixed(1)})`,
  ];
  return { points, what };
}

const engines = [new Engine(ENGINE), new Engine(ENGINE)]; // one each: no shared memory of the game
let best = null, finished = 0;
try {
  for (const engine of engines) await engine.start();
  // When the time is up it stops, unless there is nothing to write yet.
  const mayStop = () => best !== null && Date.now() > deadline;
  for (let i = 0; i < games && !mayStop(); i++) {
    const game = await playGame(engines, firstSeed + i, WEAK_NODES[i % WEAK_NODES.length], mayStop);
    if (!game) break;
    finished++;
    const line = `game ${i + 1} (seed ${game.seed}, nodes ${game.nodes.join(' v ')}): ${game.result}, ${game.end}, ${game.moves.length} plies`;
    if (game.winner < 0) {
      console.log(line);
      continue;
    }
    const verdict = judge(game);
    console.log(`${line}, ${verdict.points.toFixed(1)} points`);
    if (!best || verdict.points > best.verdict.points) best = { game, verdict };
  }
} finally {
  for (const engine of engines) engine.quit();
}

if (!best) {
  console.error(`None of ${finished} games ended in checkmate; try another first seed.`);
  process.exit(1);
}

const { game, verdict } = best;
const count = (n) => n.toLocaleString('en-US');
const pick = finished > 1 ? `, and we kept the liveliest of ${finished} games` : '';
const how = `MoruMori-1 played both sides, but unequally: White looked at about ${count(game.nodes[0])} positions a move and Black at about ${count(game.nodes[1])}, `
  + `after ${OPENING_PLIES} opening moves (four each) drawn at random from its own best ideas${pick}.`;

const head = { white: 'MoruMori-1', black: 'MoruMori-1', result: game.result, start: START_FEN };
await writeFile(OUT, JSON.stringify({ ...head, moves: game.moves, how }, null, 1) + '\n');

console.log(`\nChosen: seed ${game.seed}, ${game.result}, ${verdict.points.toFixed(1)} points, because`);
for (const reason of verdict.what) console.log(`  ${reason}`);
console.log(`\n${game.moves.map((move, ply) => (ply % 2 ? '' : `${(ply >> 1) + 1}. `) + move.san).join(' ')}`);
console.log(`\n${how}\nWritten to ${OUT}`);
