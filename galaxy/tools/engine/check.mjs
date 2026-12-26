// Checks the engine of the search scene against the ordinary one, and its record
// of a search against the rules of chess.
//   node tools/engine/check.mjs <native engine> <native engine with the record> <its network>
// tools/engine/build.sh check builds both and calls this.
//   node tools/engine/check.mjs example <ply> <network>
// writes assets/search/example.trace: the position of the game after so many plies.
//   node tools/engine/check.mjs tree <ply> <network>
// writes assets/search/<ply>.trace, for the film.

import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { Position } from '../../src/chess.js';
import { evaluate, parseNet } from '../../src/net.js';
import { Engine } from '../../src/search/worker.js';
import { FLAG, OUTCOME, ROOT, UNSCORED, mergeTrace, movesTo, parseTrace } from '../../src/search/trace.js';

const asset = (name) => new URL(`../../assets/${name}`, import.meta.url);
const NODES = 120000;
// Centipawns at most (`draw_most` in src/params.rs): a draw is worth a little for or against the side that is ahead.
const DRAWN = 14;
// That of the commit the engine is built from, which need not be the newest one of the page.
const network = new Uint8Array(readFileSync(process.argv[4]));
const load = (name) => new Engine(new WebAssembly.Module(readFileSync(asset(`engine/${name}.wasm`))), network);

const game = JSON.parse(readFileSync(asset('game.json'), 'utf8'));
const positions = [Position.fromFen(game.start)];
for (const { uci } of game.moves) positions.push(positions.at(-1).play(uci));

let failures = 0;
function check(name, good, more = '') {
  if (!good) failures++;
  console.log(`${good ? 'ok  ' : 'FAIL'} ${name}${more && `: ${more}`}`);
}

/** The position after a null move. */
function pass(position) {
  const next = position.clone();
  next.stm ^= 1;
  next.ep = -1;
  return next;
}
const replay = (position, moves) => moves.reduce((p, uci) => (uci === '0000' ? pass(p) : p.play(uci)), position);

function lines(trace) {
  const position = Position.fromFen(trace.fen);
  console.log(position.toFen());
  for (const { depth, from, to, score, finished, pv } of trace.iterations) {
    let p = position;
    const san = pv.map((uci) => { const name = p.moveSan(uci); p = p.play(uci); return name; });
    console.log(`  ${String(depth).padStart(2)} ${String(from).padStart(6)}-${String(to).padEnd(6)} ${String(score).padStart(5)} ${san.join(' ')}${finished ? '' : ' (cut short)'}`);
  }
}

if (['example', 'tree'].includes(process.argv[2])) {
  const name = process.argv[2] === 'example' ? 'example' : process.argv[3];
  const file = load('engine').search(positions[Number(process.argv[3])].toFen(), NODES);
  mkdirSync(asset('search/'), { recursive: true });
  writeFileSync(asset(`search/${name}.trace`), new Uint8Array(file));
  lines(parseTrace(file));
  process.exit();
}

const [native, recording] = process.argv.slice(2);
const chosen = Array.from({ length: 20 }, (_, i) => positions[2 + 4 * i].toFen());

/** The searches of the native engine: { best, lines: [{ depth, nodes, score (White's side), finished, pv }] }. */
function ask(program) {
  const input = ['setoption name Hash value 16', 'setoption name Threads value 1',
    ...chosen.flatMap((fen) => ['ucinewgame', `position fen ${fen}`, `go nodes ${NODES}`, 'wait']), ''].join('\n');
  const answers = execFileSync(program, { input, encoding: 'utf8' }).split(/^bestmove (\S+).*\n/m);
  return chosen.map((fen, i) => {
    const sign = fen.split(' ')[1] === 'w' ? 1 : -1;
    const lines = [...answers[2 * i].matchAll(/^info depth (\d+) .*?score (cp|mate) (-?\d+)( lowerbound)? nodes (\d+) .* pv (.*)$/gm)];
    return {
      best: answers[2 * i + 1],
      lines: lines.map(([, depth, kind, number, bound, nodes, pv]) => {
        const n = Number(number);
        const score = kind === 'cp' ? n : n > 0 ? 10000 - (2 * n - 1) : -10000 - 2 * n;
        return { depth: Number(depth), nodes: Number(nodes), score: sign * score || 0, finished: !bound, pv };
      }),
    };
  });
}

const engines = { engine: load('engine'), relaxed: load('relaxed') };
const plain = ask(native);
const recorded = ask(recording);
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
check('the record does not change the native search', same(plain, recorded), `${chosen.length} positions, nodes after every iteration, scores, lines`);
const bench = (program) => execFileSync(program, ['bench'], { encoding: 'utf8' }).trim().split('\n').at(-1).split(' ')[0];
const counts = [bench(native), bench(recording)];
check('nor its bench', counts[0] === counts[1], counts.join(' and '));

// A small seeded generator: the same paths every time.
let seed = 20261224;
const random = (n) => {
  seed = (Math.imul(seed ^ (seed >>> 15), 0x2c1b3c6d) + 0x6d2b79f5) | 0;
  return Math.floor((((seed ^ (seed >>> 13)) >>> 0) / 2 ** 32) * n);
};

const wrong = { count: [], total: [], relaxed: [], again: [], order: [], left: [], work: [], line: [], paths: [], ends: [], values: [] };
const speed = { engine: [], relaxed: [] };
const net = parseNet(network.buffer.slice(network.byteOffset, network.byteOffset + network.length));
let slowest = 0, walked = 0, ends = 0, values = 0, nulls = 0, promotions = 0, castles = 0;
const events = (file) => Buffer.from(file).subarray(4 + new DataView(file).getUint32(0, true));

chosen.forEach((fen, nth) => {
  const file = engines.engine.search(fen, NODES);
  const trace = parseTrace(file);
  const other = engines.relaxed.search(fen, NODES);
  speed.engine.push(trace.nodes / trace.ms);
  speed.relaxed.push(trace.nodes / parseTrace(other).ms);
  if (!events(file).equals(events(other))) wrong.relaxed.push(fen);
  if (!events(file).equals(events(engines.engine.search(fen, NODES)))) wrong.again.push(fen);

  // Node counts, scores and lines after every iteration, and the last word.
  const { best, lines: told } = plain[nth];
  const ours = trace.iterations.filter((it) => it.finished)
    .map(({ depth, to, score, pv }) => ({ depth, nodes: to, score, finished: true, pv: pv.join(' ') }));
  if (!same(ours, told.filter((l) => l.finished))) wrong.count.push(fen);
  if (trace.nodes !== trace.events || trace.full || trace.nodes < NODES) wrong.total.push(fen);
  const last = trace.iterations.at(-1);
  if (last.pv.join(' ') !== told.at(-1).pv || last.score !== told.at(-1).score || last.pv[0] !== best || trace.best !== best) wrong.line.push(fen);

  // The nodes that are open at an event, innermost last: its parent must be
  // the innermost that the engine has not left yet.
  const { parent, left, ply, move, flags, outcome, score } = trace, open = [];
  for (let i = 0; i < trace.events; i++) {
    while (open.length && left[open.at(-1)] <= i) open.pop();
    const above = open.length ? open.at(-1) : ROOT;
    const step = above === ROOT ? ply[i] : ply[i] - ply[above];
    if (parent[i] !== above || (above === ROOT ? step !== 0 : step !== 0 && step !== 1)) wrong.order.push(`${fen} event ${i}`);
    if ((trace.value[i] === UNSCORED) !== !(flags[i] & FLAG.scored)) wrong.values.push(`${fen} event ${i}`);
    if (left[i] <= i || left[i] > (above === ROOT ? trace.events : left[above])) wrong.left.push(`${fen} event ${i}`);
    if (((flags[i] & FLAG.nullMove) !== 0) !== (step === 1 && move[i] === 0)) wrong.order.push(`${fen} null move ${i}`);
    open.push(i);
  }
  let at = 0;
  for (const { from, to } of trace.iterations) {
    if (from !== at || parent[from] !== ROOT) wrong.order.push(`${fen} iteration from ${from}`);
    at = to;
  }
  if (at !== trace.events) wrong.order.push(`${fen} iterations end at ${at}`);

  const start = performance.now();
  const tree = mergeTrace(trace);
  slowest = Math.max(slowest, performance.now() - start);

  // Every event once: at the root or under one of its moves.
  let sum = tree.visits[0];
  const byMove = new Map();
  for (let i = 0; i < trace.events; i++) if (ply[i] === 1) byMove.set(move[i], (byMove.get(move[i]) ?? 0) + 1);
  for (let n = 1; n < tree.count; n++) {
    if (tree.parent[n] >= n) wrong.work.push(`${fen} node ${n}`);
    if (tree.parent[n]) continue;
    sum += tree.work[n];
    if (byMove.get(tree.move[n]) !== tree.visits[n]) wrong.work.push(`${fen} root move ${movesTo(tree, n)}`);
    byMove.delete(tree.move[n]);
  }
  if (sum !== trace.events || tree.work[0] !== sum || tree.below[0] !== tree.count || byMove.size) wrong.work.push(fen);
  const path = [...tree.iterations.at(-1).path];
  if (movesTo(tree, path.at(-1)).join(' ') !== last.pv.join(' ') || path.some((n) => !tree.best[n])) wrong.line.push(`${fen} in the tree`);

  const root = Position.fromFen(fen);
  for (let k = 0; k < 100; k++) {
    const i = random(trace.events), moves = movesTo(tree, tree.node[i]);
    walked++;
    if (moves.some((uci) => uci === '0000')) nulls++;
    if (moves.some((uci) => uci.length > 4)) promotions++;
    if (moves.some((uci) => /^e1[cg]1$|^e8[cg]8$/.test(uci))) castles++;
    try {
      if (moves.length !== ply[i]) throw new Error('wrong ply');
      const position = replay(root, moves);
      if (trace.value[i] !== UNSCORED) {
        values++;
        const { white } = evaluate(net, position);
        if (white !== trace.value[i]) wrong.values.push(`${fen} ${moves.join(' ')}: ${trace.value[i]}, by net.js ${white}`);
      }
      if (outcome[i] === OUTCOME.rule && Math.abs(score[i]) > DRAWN) {
        ends++;
        const mated = position.inCheck() && !position.legalMoves().length;
        if (!mated || score[i] !== (position.stm ? 1 : -1) * (10000 - ply[i])) wrong.ends.push(`${fen} ${moves.join(' ')} ${score[i]}`);
      }
    } catch (error) {
      wrong.paths.push(`${fen}: ${error.message}`);
    }
  }
});

const report = (name, list, more) => check(name, !list.length, list.length ? `${list.length} wrong, first ${list[0]}` : more);
report('node counts, scores and lines of all iterations as in the native engine', wrong.count, `${chosen.length} positions, ${NODES} nodes`);
report('every node is written down', wrong.total);
report('the last line and move are the engine\'s', wrong.line);
report('parents come first, iterations follow each other', wrong.order);
report('`left` nests', wrong.left);
report('relaxed.wasm gives the same events', wrong.relaxed);
report('so does a second search', wrong.again);
report('visits in the merged tree add up', wrong.work);
report('moves are legal', wrong.paths, `${walked} paths, ${nulls} with a null move, ${promotions} promotions, ${castles} castlings`);
report('the values are those of the network, by net.js', wrong.values, `${values} compared`);
report('mates are mates', wrong.ends, `${ends} met`);
check('merging is fast', slowest < 150, `${slowest.toFixed(1)} ms at most`);

for (const name of readdirSync(asset('search/'))) {
  const file = new Uint8Array(readFileSync(asset(`search/${name}`))).buffer;
  const trace = parseTrace(file);
  check(`${name} is what the engine finds`, events(file).equals(events(engines.engine.search(trace.fen, NODES))));
  lines(trace);
  console.log(`${name}: ${trace.events} events, ${mergeTrace(trace).count} nodes in the tree, ${trace.evaluations} evaluations, ${file.byteLength} bytes`);
}
const mean = (list) => Math.round(list.reduce((a, b) => a + b) / list.length);
console.log(`thousand nodes a second: engine ${mean(speed.engine)}, relaxed ${mean(speed.relaxed)}`);
process.exitCode = failures ? 1 : 0;
