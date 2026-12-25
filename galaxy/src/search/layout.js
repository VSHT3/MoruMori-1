// Where the nodes of a search tree stand: one frozen discharge from left to right.
//
// Every node hands its direction on. The child with the most nodes under it
// goes nearly straight on, the others leave at angles that grow as they get
// smaller, turned around the branch by the golden angle, so that branches of
// equal weight part in opposite directions. A step is the longer the more there
// is under it: large subtrees reach out, small ones stay tucked in, and a line
// followed far beyond everything else ends as a single spike.

export const ROOT = [-6, 0.2, 0];

const SHAPE = {
  weight: 0.6, // power of `below` that shares out the room among siblings
  open: [1.3, 1.15, 0.98], // half angle (radians) of the fan of the first moves, of the replies, of all others
  main: [0.36, 0.36, 0.3], // how much of that angle the largest child gives way to the others
  jag: [0.1, 0.24], // bend of an only child, radians
  level: 0.24, // how strongly a large branch turns back to the right
  shorter: 0.12, // steps shrink with ply to the minus this
  least: 0.07, // of a full step, for a node with nothing under it
  power: 2.0, // of the logarithmic size, for the rest
  first: [0.5, 0.26], // at least this much of a full step for the first moves, for the replies
  best: [0.45, 1.07, 2.2], // for the final best line: at least this much; it ends so much farther right than all others, its steps at most so many times longer for that
  lone: [0.34, 3, 10], // more for a line that runs deep all by itself: so much, from so many plies on, all of it at so many
  early: [0.36, 12, 160], // at least this much for the first nodes the engine enters, less and less from the one to the other
  box: [15.6, 4.35, 5.4], // how far it reaches to the right, and to each side
  beyond: 0.002, // part of the nodes that may stand outside at each side
};

const GOLDEN = Math.PI * (3 - Math.sqrt(5));

/** Seeded noise 0..1 for a whole number. */
function noise(a) {
  let h = Math.imul(a + 0x3c6ef35f, 0x2545f491);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
}

/** The children of every node, the best move first, then those with the most under them: `list` from `start[n]` to `start[n + 1]`. */
export function childrenOf({ count, parent, below, best }) {
  const start = new Uint32Array(count + 1);
  for (let n = 1; n < count; n++) start[parent[n] + 1]++;
  for (let n = 0; n < count; n++) start[n + 1] += start[n];
  const keys = new Float64Array(count);
  for (let n = 0; n < count; n++) keys[n] = (best[n] ? 2 ** 31 : below[n]) * 2 ** 21 + (count - 1 - n);
  keys.sort();
  const next = start.slice(0, count);
  const list = new Uint32Array(Math.max(0, count - 1));
  for (let i = count - 1; i >= 0; i--) {
    const n = count - 1 - (keys[i] % 2 ** 21);
    if (n > 0) list[next[parent[n]]++] = n;
  }
  return { start, list };
}

/**
 * Places a merged search tree. Returns, for every node, `position` (x, y, z),
 * `size` (0 for a leaf to 1 for the root, by the logarithm of what is under
 * it) and `way` (length of the path from the root, 1 for the longest), and the
 * children as in `childrenOf`.
 */
export function layoutTree(tree) {
  const { count, parent, ply, below, best } = tree;
  const children = childrenOf(tree);
  const { start, list } = children;
  const position = new Float32Array(3 * count);
  const heading = new Float32Array(3 * count);
  const step = new Float32Array(3 * count); // from the parent
  const size = new Float32Array(count);
  const way = new Float32Array(count);
  const weight = new Float32Array(count);
  const scale = 1 / Math.log(Math.max(2, below[0]));
  const height = new Uint8Array(count); // plies under a node
  for (let n = count - 1; n > 0; n--) if (height[parent[n]] <= height[n]) height[parent[n]] = Math.min(255, height[n] + 1);
  const [lone, few, many] = SHAPE.lone;
  const [early, single, together] = SHAPE.early;
  for (let n = 0; n < count; n++) {
    size[n] = Math.log(below[n]) * scale;
    weight[n] = below[n] ** SHAPE.weight;
  }
  const steps = Float32Array.from({ length: 256 }, (_, p) => Math.max(1, p) ** -SHAPE.shorter);

  heading[0] = 1;
  for (let n = 0; n < count; n++) {
    const from = start[n];
    const to = start[n + 1];
    if (from === to) continue;
    const i = 3 * n;
    const dx = heading[i];
    const dy = heading[i + 1];
    const dz = heading[i + 2];
    // Two directions across the branch.
    let ux = -dz;
    let uy = 0;
    let uz = dx;
    if (ux * ux + uz * uz < 1e-6) uz = 1;
    const k = 1 / Math.sqrt(ux * ux + uz * uz);
    ux *= k;
    uz *= k;
    const vx = dy * uz - dz * uy;
    const vy = dz * ux - dx * uz;
    const vz = dx * uy - dy * ux;

    let all = 0;
    for (let c = from; c < to; c++) all += weight[list[c]];
    const kind = Math.min(2, ply[n]);
    const open = SHAPE.open[kind];
    const turn = 2 * Math.PI * noise(n);
    const alone = to - from === 1;
    let sum = 0;
    for (let c = from; c < to; c++) {
      const child = list[c];
      const own = weight[child];
      let angle;
      if (alone) angle = SHAPE.jag[0] + (SHAPE.jag[1] - SHAPE.jag[0]) * noise(child + 7);
      else if (c === from) angle = open * SHAPE.main[kind] * (1 - own / all);
      else angle = open * Math.sqrt((sum + 0.5 * own) / all);
      sum += own;
      const around = turn + (c - from) * GOLDEN + (c === from ? 0 : Math.PI - GOLDEN);
      const cos = Math.cos(angle);
      const sin = Math.sin(angle);
      const cu = sin * Math.cos(around);
      const cv = sin * Math.sin(around);
      let x = dx * cos + ux * cu + vx * cv + SHAPE.level * size[child];
      let y = dy * cos + uy * cu + vy * cv;
      let z = dz * cos + uz * cu + vz * cv;
      const unit = 1 / Math.sqrt(x * x + y * y + z * z);
      x *= unit;
      y *= unit;
      z *= unit;
      let long = SHAPE.least + (1 - SHAPE.least) * size[child] ** SHAPE.power;
      if (kind < 2) long = Math.max(long, SHAPE.first[kind] * (0.75 + 0.5 * noise(child + 3)));
      if (child < together) long = Math.max(long, early * (0.8 + 0.4 * noise(child + 5)) * Math.min(1, (together - child) / (together - single)));
      const deep = Math.min(1, Math.max(0, (height[child] - few) / (many - few)));
      if (deep > 0) long += lone * deep * Math.sqrt((height[child] + 1) / below[child]);
      if (best[child]) long = Math.max(long, SHAPE.best[0]);
      long *= steps[ply[child]];
      const j = 3 * child;
      heading[j] = x;
      heading[j + 1] = y;
      heading[j + 2] = z;
      step[j] = x * long;
      step[j + 1] = y * long;
      step[j + 2] = z * long;
    }
  }

  const longer = stretch(tree, step);
  for (let n = 1; n < count; n++) {
    const f = best[n] ? longer : 1;
    for (let k = 0; k < 3; k++) position[3 * n + k] = position[3 * parent[n] + k] + step[3 * n + k] * f;
  }
  fit(position, count);
  let longest = 1e-6;
  for (let n = 1; n < count; n++) {
    const a = 3 * parent[n];
    const b = 3 * n;
    way[n] = way[parent[n]] + Math.hypot(position[b] - position[a], position[b + 1] - position[a + 1], position[b + 2] - position[a + 2]);
    if (way[n] > longest) longest = way[n];
  }
  for (let n = 1; n < count; n++) way[n] /= longest;
  return { position, size, way, children };
}

/** How many times longer the steps of the best line must be for it to end farthest to the right. */
function stretch({ count, parent, best }, step) {
  const spine = new Float32Array(count); // x of the last node of the best line above each
  const rest = new Float32Array(count); // and from there
  let tip = 0;
  for (let n = 1; n < count; n++) {
    spine[n] = spine[parent[n]] + (best[n] ? step[3 * n] : 0);
    rest[n] = rest[parent[n]] + (best[n] ? 0 : step[3 * n]);
    if (best[n]) tip = Math.max(tip, spine[n]);
  }
  const [, farther, most] = SHAPE.best;
  let longer = 1;
  for (let n = 1; n < count; n++) {
    const room = tip - farther * spine[n];
    if (rest[n] > 0) longer = Math.max(longer, room > 0 ? Math.min(most, (farther * rest[n]) / room) : 1);
  }
  return longer;
}

/** Stretches the tree to its box, straight lines staying straight, and puts its root in place. */
function fit(position, count) {
  const values = new Float32Array(count);
  const scale = [1, 1, 1];
  for (let k = 0; k < 3; k++) {
    for (let n = 0; n < count; n++) values[n] = k ? Math.abs(position[3 * n + k]) : position[3 * n];
    let most = 0;
    if (k) {
      values.sort();
      most = values[Math.round((count - 1) * (1 - SHAPE.beyond))];
    } else {
      for (let n = 0; n < count; n++) if (values[n] > most) most = values[n];
    }
    scale[k] = SHAPE.box[k] / Math.max(most, 1e-6);
  }
  // A small tree keeps its proportions.
  const even = Math.min(...scale);
  for (let k = 0; k < 3; k++) scale[k] = Math.min(scale[k], 1.8 * even);
  for (let n = 0; n < count; n++) for (let k = 0; k < 3; k++) position[3 * n + k] = ROOT[k] + position[3 * n + k] * scale[k];
}
