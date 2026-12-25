// The shape of the scene: which nodes and connections exist, where they stand,
// and when a signal reaches them. Everything else reads its numbers from here.
//
// The signal runs along +x, seen from the side: board, two halves of stars
// (White's view and Black's, the same stars mirrored), products, 16 neurons, 32
// neurons, score.

export const BOARD = { centre: [-8.7, -2.9, 0], square: 0.56 };
// The halves mirror each other across a plane through `middle` that leans by
// `tilt` (radians), so that from the front White's half hangs lower and nearer.
// Half their size: along the signal, along each half, and from one to the other.
export const LOBE = { middle: [0, 0.35, 0], apart: 2.65, tilt: 0.72, radius: [4.4, 3.6, 2.2] };
export const RING1 = { x: 8.1, radius: 2.0 };
export const RING2 = { x: 9.9, radius: 1.4 };
export const SCORE = [12.2, 0.35, 0];

/** Directions from the middle to White's half, and along each half. */
export const ACROSS = [0, -Math.sin(LOBE.tilt), Math.cos(LOBE.tilt)];
export const ALONG = [0, Math.cos(LOBE.tilt), Math.sin(LOBE.tilt)];

/** 1 for a place in White's half, -1 in Black's. */
export const halfOf = (y, z) => ((y - LOBE.middle[1]) * ACROSS[1] + (z - LOBE.middle[2]) * ACROSS[2] < 0 ? -1 : 1);

/** The place at (x, along, across) from the middle of White's half (`mirror` 1), or its mirror image in Black's (-1). */
export function inHalf(mirror, x, along, across) {
  const n = mirror * (LOBE.apart + across);
  return [0, 1, 2].map((k) => LOBE.middle[k] + (k ? 0 : x) + along * ALONG[k] + n * ACROSS[k]);
}

// How far along its way from board (0) to score (1) the signal is at a node.
export const PHASE = { square: 0, star: 0.35, product: 0.55, ring1: 0.72, ring2: 0.86, score: 1 };

/** Centre of a square's surface. a1 = 0, h8 = 63; White sits on the +z side. */
export function squarePosition(sq, out = [0, 0, 0]) {
  out[0] = BOARD.centre[0] + ((sq & 7) - 3.5) * BOARD.square;
  out[1] = BOARD.centre[1];
  out[2] = BOARD.centre[2] + (3.5 - (sq >> 3)) * BOARD.square;
  return out;
}

/**
 * First id of every kind of node. `deep` nets (file format 3) have products
 * and two rings; the older ones go straight from the stars to the score.
 * Stars and products are numbered White's view first, then Black's.
 */
export function nodeIds({ hidden, deep }) {
  const star = 64;
  const product = star + 2 * hidden;
  const ring1 = product + (deep ? hidden : 0);
  const ring2 = ring1 + (deep ? 16 : 0);
  const score = ring2 + (deep ? 32 : 0);
  return { square: 0, star, product, ring1, ring2, score, count: score + 1 };
}

/**
 * Every connection has a fixed place in one list, in blocks:
 *   input   [square * 2H + star]        square -> star
 *   pair    [star]                      star -> its product         (deep)
 *   mix     [product * 16 + neuron]     product -> ring 1           (deep)
 *   deep    [neuron1 * 32 + neuron2]    ring 1 -> ring 2            (deep)
 *   out     [neuron2], then [32]        ring 2 -> score, and the shortcut
 *                                       from ring 1's last neuron   (deep)
 *   direct  [star]                      star -> score               (not deep)
 * Returns the offset and size of each block; absent blocks have size 0.
 */
export function edgeBlocks({ hidden, deep }) {
  const sizes = {
    input: 64 * 2 * hidden,
    pair: deep ? 2 * hidden : 0,
    mix: deep ? hidden * 16 : 0,
    deep: deep ? 16 * 32 : 0,
    out: deep ? 33 : 0,
    direct: deep ? 0 : 2 * hidden,
  };
  const blocks = {};
  let offset = 0;
  for (const name in sizes) {
    blocks[name] = { offset, size: sizes[name] };
    offset += sizes[name];
  }
  return { blocks, count: offset };
}

/** The two node ids of every connection, as [from, to, from, to, ...]. */
export function edgeEnds(shape) {
  const { hidden } = shape;
  const id = nodeIds(shape);
  const { blocks, count } = edgeBlocks(shape);
  const ends = new Uint16Array(2 * count);
  const set = (edge, from, to) => {
    ends[2 * edge] = from;
    ends[2 * edge + 1] = to;
  };
  const each = (name, f) => {
    const { offset, size } = blocks[name];
    for (let i = 0; i < size; i++) f(offset + i, i);
  };
  each('input', (e, i) => set(e, Math.floor(i / (2 * hidden)), id.star + (i % (2 * hidden))));
  each('pair', (e, i) => {
    const side = i < hidden ? 0 : 1;
    set(e, id.star + i, id.product + side * (hidden / 2) + (i % (hidden / 2)));
  });
  each('mix', (e, i) => set(e, id.product + (i >> 4), id.ring1 + (i & 15)));
  each('deep', (e, i) => set(e, id.ring1 + (i >> 5), id.ring2 + (i & 31)));
  each('out', (e, i) => set(e, i < 32 ? id.ring2 + i : id.ring1 + 15, id.score));
  each('direct', (e, i) => set(e, id.star + i, id.score));
  return ends;
}

/**
 * Places every node. `layout` holds x, y, z in the unit ball and a hue 0..1
 * for each of the `hidden` stars (tools/make-layout.mjs).
 */
export function placeNodes(shape, layout) {
  const { hidden, deep } = shape;
  const id = nodeIds(shape);
  const position = new Float32Array(3 * id.count);
  const phase = new Float32Array(id.count);
  const hue = new Float32Array(id.count).fill(0.5);
  const put = (node, x, y, z, p) => {
    position.set([x, y, z], 3 * node);
    phase[node] = p;
  };
  for (let sq = 0; sq < 64; sq++) put(sq, ...squarePosition(sq), PHASE.square);
  for (let side = 0; side < 2; side++) {
    const mirror = side ? -1 : 1;
    for (let i = 0; i < hidden; i++) {
      const node = id.star + side * hidden + i;
      const [x, along, across] = LOBE.radius.map((r, k) => r * layout[4 * i + k]);
      put(node, ...inHalf(mirror, x, along, across), PHASE.star);
      hue[node] = layout[4 * i + 3];
    }
    if (!deep) continue;
    const half = hidden / 2;
    for (let i = 0; i < half; i++) {
      const a = 3 * (id.star + side * hidden + i);
      const b = a + 3 * half;
      const mid = (k) => (position[a + k] + position[b + k]) / 2;
      const node = id.product + side * half + i;
      const around = (k) => LOBE.middle[k] + 0.6 * (mid(k) - LOBE.middle[k]);
      put(node, 6.0 + 0.25 * mid(0), around(1), around(2), PHASE.product);
      hue[node] = (hue[a / 3] + hue[b / 3]) / 2;
    }
  }
  if (deep) {
    const ring = (first, n, { x, radius }, p) => {
      for (let i = 0; i < n; i++) {
        const angle = (2 * Math.PI * (i + 0.5)) / n;
        put(first + i, x, SCORE[1] + radius * Math.sin(angle), radius * Math.cos(angle), p);
        hue[first + i] = i / n;
      }
    };
    ring(id.ring1, 16, RING1, PHASE.ring1);
    ring(id.ring2, 32, RING2, PHASE.ring2);
  }
  put(id.score, ...SCORE, PHASE.score);
  return { position, phase, hue };
}
