// Positions that the search met on two ways.
//
// Where the engine did not run the network because it found the answer in its
// memory, at a point it had not entered before, it must have met the same
// position somewhere else. Mostly the same moves led there in another order:
// those are looked for, and then checked on the board.

import { Position } from '../chess.js';
import { FLAG, moveUci } from './trace.js';

/** A number for one move of one side; the sum over a path does not depend on the order. */
function moveNumber(move, side) {
  let h = Math.imul(move + 0x3c6ef35f, side ? 0x2545f491 : 0x5bd1e995);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return (h ^ (h >>> 15)) >>> 0;
}

/**
 * All of them as [{ event, node, twin }], in the order in which they happened:
 * at `event` the search came to `node`, whose position is that of `twin`.
 */
export function findTwins(tree) {
  const { count, parent, move, ply, first, below, node, trace } = tree;
  const sums = new Float64Array(count); // exact as long as a path has less than two million moves
  const passes = new Uint8Array(count); // whether a null move leads there, which the board does not play
  for (let n = 1; n < count; n++) {
    sums[n] = sums[parent[n]] + moveNumber(move[n], ply[n] & 1);
    passes[n] = passes[parent[n]] || move[n] === 0 ? 1 : 0;
  }

  const known = [];
  for (let n = 1; n < count; n++) {
    const flags = trace.flags[first[n]];
    if (flags & FLAG.hash && !(flags & FLAG.scored) && !passes[n]) known.push(n);
  }
  const wanted = new Map(known.map((n) => [sums[n], []]));
  for (let n = 1; n < count; n++) if (!passes[n]) wanted.get(sums[n])?.push(n);

  const places = new Map([[0, Position.fromFen(trace.fen)]]);
  const place = (n) => {
    let position = places.get(n);
    if (!position) {
      position = place(parent[n]).play(moveUci(move[n]));
      places.set(n, position);
    }
    return position;
  };
  // Without the two counters of moves.
  const key = (n) => place(n).toFen().split(' ', 4).join(' ');

  const twins = [];
  for (const n of known) {
    const event = first[n];
    let twin = 0;
    for (const other of wanted.get(sums[n])) if (first[other] < event && (!twin || below[other] > below[twin])) twin = other;
    if (twin && key(twin) === key(n)) twins.push({ event, node: n, twin });
  }
  return twins.sort((a, b) => a.event - b.event);
}
