// The record of a search (tools/engine, `trace.patch`): every node the engine
// entered, in that order. And the tree it makes: iterations come back to the
// same positions again and again, so events with the same path become one node.
//
// An event with the ply of its parent is another look at the parent's position
// (quiescence before a node is given up, the test without the hash move, the
// check of a null move). It has its parent's move and belongs to its tree node.

export const ROOT = 0xffffffff;
export const FLAG = { quiescence: 1, pv: 2, nullMove: 4, test: 8, scored: 16, hash: 32 };
/** The value of a node or event for which the network was not run. */
export const UNSCORED = -32768;
export const OUTCOME = { exact: 0, refuted: 1, notEnough: 2, rule: 3, stopped: 4 };

const EVENT = 16;

/** `from | to << 6 | promotion << 12` as "e2e4", "e7e8q", or "0000" for a null move. */
export function moveUci(move) {
  if (!move) return '0000';
  const name = (sq) => 'abcdefgh'[sq & 7] + ((sq >> 3) + 1);
  return name(move & 63) + name((move >> 6) & 63) + (['', 'n', 'b', 'r', 'q'][move >> 12] ?? '');
}

/** The other way round. */
export function uciMove(uci) {
  const square = (at) => uci.charCodeAt(at) - 97 + (uci.charCodeAt(at + 1) - 49) * 8;
  if (uci === '0000') return 0;
  return square(0) | (square(2) << 6) | ((uci.length > 4 ? 'nbrq'.indexOf(uci[4]) + 1 : 0) << 12);
}

/** Reads a trace file: header length, JSON header, events, and for each event the network's value of its position. */
export function parseTrace(buffer) {
  const length = buffer.byteLength >= 4 ? new DataView(buffer).getUint32(0, true) : 0;
  const start = 4 + length;
  if (!length || start > buffer.byteLength) throw new Error('Not a search trace');
  const header = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 4, length)));
  const count = header.events;
  if (buffer.byteLength !== start + count * (EVENT + 2)) throw new Error('The search trace is cut short');

  const from = start % 4 ? buffer.slice(start) : buffer, at = start % 4 ? 0 : start;
  const words = new Uint32Array(from, at, count * 4);
  const halves = new Uint16Array(from, at, count * 8);
  const bytes = new Uint8Array(from, at, count * EVENT);
  const trace = {
    ...header,
    parent: new Uint32Array(count),
    left: new Uint32Array(count),
    move: new Uint16Array(count),
    score: new Int16Array(count),
    ply: new Uint8Array(count),
    depth: new Uint8Array(count),
    flags: new Uint8Array(count),
    outcome: new Uint8Array(count),
    value: new Int16Array(from.slice(at + count * EVENT, at + count * (EVENT + 2))),
  };
  for (let i = 0; i < count; i++) {
    trace.parent[i] = words[4 * i];
    trace.left[i] = words[4 * i + 1];
    trace.move[i] = halves[8 * i + 4];
    trace.score[i] = halves[8 * i + 5];
    trace.ply[i] = bytes[EVENT * i + 12];
    trace.depth[i] = bytes[EVENT * i + 13];
    trace.flags[i] = bytes[EVENT * i + 14];
    trace.outcome[i] = bytes[EVENT * i + 15];
  }
  return trace;
}

/**
 * The tree of a trace. Per node, parents before children, node 0 the root:
 *   parent, move, ply    where it hangs (the root is its own parent)
 *   first, last          the events that entered it first and last
 *   closed               how many events there were when it was left for good
 *   visits               events of its own
 *   work                 events of its own and of all nodes under it
 *   below                nodes under it, itself included
 *   score, outcome       of the last visit that came to an end; outcome 4 if none did
 *   value                the network's of its position (centipawns, White's side), UNSCORED if it never ran there
 *   flags                of all visits together; quiescence only if it never was more
 *   best                 1 on the final principal variation, the root included
 * Also `node` (event -> node), `trace`, and `iterations` as in the trace, each
 * with `path`: the nodes of its line, root first.
 */
export function mergeTrace(trace) {
  const events = trace.events;
  const node = new Uint32Array(events);

  // An open hash table from (parent node, move) to node.
  let size = 1024;
  while (size < events * 2) size *= 2;
  const table = new Int32Array(size).fill(-1), mask = size - 1;
  const room = Math.max(events, 1);
  const parents = new Int32Array(room), moves = new Uint16Array(room);
  const slot = (parent, move) => {
    let at = Math.imul(Math.imul(parent, 0x9e3779b1) ^ move, 0x85ebca6b);
    at = (at ^ (at >>> 15)) & mask;
    while (table[at] >= 0 && (parents[table[at]] !== parent || moves[table[at]] !== move)) at = (at + 1) & mask;
    return at;
  };

  let count = 1;
  for (let i = 0; i < events; i++) {
    const above = trace.parent[i];
    if (above === ROOT) continue;
    const parent = node[above];
    if (trace.ply[i] === trace.ply[above]) {
      node[i] = parent;
      continue;
    }
    const move = trace.move[i], at = slot(parent, move);
    if (table[at] < 0) {
      parents[count] = parent;
      moves[count] = move;
      table[at] = count++;
    }
    node[i] = table[at];
  }

  const tree = {
    count,
    parent: parents.slice(0, count),
    move: moves.slice(0, count),
    ply: new Uint8Array(count),
    first: new Float32Array(count).fill(-1),
    last: new Float32Array(count),
    closed: new Float32Array(count),
    visits: new Uint32Array(count),
    work: new Uint32Array(count),
    below: new Uint32Array(count).fill(1),
    score: new Int16Array(count),
    value: new Int16Array(count).fill(UNSCORED),
    flags: new Uint8Array(count),
    outcome: new Uint8Array(count).fill(OUTCOME.stopped),
    best: new Uint8Array(count),
    node,
    trace,
  };

  const { quiescence } = FLAG;
  for (let i = 0; i < events; i++) {
    const n = node[i], flags = trace.flags[i], above = trace.parent[i];
    if (!tree.visits[n]++) {
      tree.first[n] = i;
      tree.ply[n] = trace.ply[i];
      tree.flags[n] = flags;
    } else {
      tree.flags[n] = ((tree.flags[n] | flags) & ~quiescence) | (tree.flags[n] & flags & quiescence);
    }
    tree.last[n] = i;
    if (trace.value[i] !== UNSCORED) tree.value[n] = trace.value[i];
    if (trace.left[i] > tree.closed[n]) tree.closed[n] = trace.left[i];
    // A second look inside a visit is not what the visit returned.
    const inside = above !== ROOT && node[above] === n;
    if (!inside && trace.outcome[i] !== OUTCOME.stopped) {
      tree.score[n] = trace.score[i];
      tree.outcome[n] = trace.outcome[i];
    }
  }
  tree.work.set(tree.visits);
  for (let n = count - 1; n > 0; n--) {
    tree.below[tree.parent[n]] += tree.below[n];
    tree.work[tree.parent[n]] += tree.work[n];
  }

  // A line may run past what was written down.
  tree.iterations = trace.iterations.map((iteration) => {
    const path = [0];
    for (const uci of iteration.pv) {
      const next = table[slot(path[path.length - 1], uciMove(uci))];
      if (next < 0) break;
      path.push(next);
    }
    return { ...iteration, path: Int32Array.from(path) };
  });
  for (const n of tree.iterations.at(-1)?.path ?? []) tree.best[n] = 1;
  return tree;
}

/** The moves from the root to a node, null moves as "0000". */
export function movesTo(tree, node) {
  const moves = [];
  for (let n = node; n > 0; n = tree.parent[n]) moves.push(moveUci(tree.move[n]));
  return moves.reverse();
}
