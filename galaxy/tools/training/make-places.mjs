// Turns the snapshots of tools/training/run.sh into what the scene Training shows.
//
//   node tools/training/make-places.mjs OUT/raw
//
// Keeps about 48 of them, so that the behaviour of the stars changes about as
// much from each to the next, and writes nets.bin, places.bin, links.bin and
// run.json to assets/training. Places: t-SNE of all snapshots at once, held
// together in time (a star is drawn towards its own places just before and just
// after), starting from noise. Needs assets/training/games.json. The same input
// always gives the same files. Strength (strength.mjs) is added afterwards.

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseNet } from '../../src/net.js';
import { behaviour, correlations, dot, gauss, menOn, random, samplePositions } from './lib.mjs';

const ASSETS = fileURLToPath(new URL('../../assets/', import.meta.url));
const OUT = `${ASSETS}training/`;
const RAW = process.argv[2];
if (!RAW) {
  console.error('usage: node tools/training/make-places.mjs OUT/raw');
  process.exit(2);
}

const SNAPSHOTS = 48;
const POSITIONS = 1500;
const SEED = 2026;

// The embedding.
const PERPLEXITY = 25;
const EXAGGERATION = 2;
const FORWARD = 150; // rounds per snapshot, on the way from noise to the end
const TOGETHER = 1200; // rounds over all of them at once
const HOLD = 0.05; // the pull of a star's places in time on each other
const LIVE_RADIUS = 0.9;
const MAX_RADIUS = 0.99;

// The links.
const NEAREST = 8;
const LINKS = 5; // per star, in the end
const STAYS = 0.03; // a link holds until another pair is this much more alike

const log = (text) => console.log(`${(performance.now() / 1000).toFixed(1).padStart(6)} s  ${text}`);

const readBuffer = (file) => {
  const data = readFileSync(file);
  return data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength);
};

// ---------------------------------------------------------------- snapshots

const games = JSON.parse(readFileSync(`${OUT}games.json`, 'utf8'));
const positions = samplePositions(games, POSITIONS, SEED);
const raw = readFileSync(join(RAW, 'snapshots.jsonl'), 'utf8').trim().split('\n').map((line) => JSON.parse(line));
for (const shot of raw) {
  shot.buffer = readBuffer(join(RAW, `${String(shot.step).padStart(6, '0')}.nnue`));
  shot.rows = behaviour(parseNet(shot.buffer), positions);
}
const { hidden } = parseNet(raw[0].buffer);
const samples = 2 * positions.length;
log(`${raw.length} snapshots, ${positions.length} positions evaluated by each`);

/** How differently the stars behave in two snapshots: 0 the same, 1 unrelated. */
function change(a, b) {
  let sum = 0;
  for (let i = 0; i < hidden; i++) sum += 1 - dot(a.rows, i, b.rows, i, samples);
  return Math.sqrt(sum / hidden);
}

/** Each snapshot that differs by `step` from the one kept before it, the first, and the last. */
function keepEvery(step) {
  const kept = [raw[0]];
  for (const shot of raw.slice(1, -1)) if (change(kept.at(-1), shot) >= step) kept.push(shot);
  if (change(kept.at(-1), raw.at(-1)) < step / 2) kept.pop();
  kept.push(raw.at(-1));
  return kept;
}

let [low, high] = [0, 1];
for (let round = 0; round < 24; round++) {
  const middle = (low + high) / 2;
  if (keepEvery(middle).length > SNAPSHOTS) low = middle;
  else high = middle;
}
const shots = keepEvery(high);
const changes = shots.slice(1).map((shot, k) => change(shots[k], shot));
const last = shots.length - 1;
log(`kept ${shots.length}: steps ${shots.map(({ step }) => step).join(' ')}`);
log(`change from each to the next: ${changes.map((x) => x.toFixed(2)).join(" ")}`);

for (const shot of shots) shot.similarity = correlations(shot.rows, hidden);

/** How close each star is to what it does in the end, 0..1, never falling. */
const arrived = shots.map(() => new Float64Array(hidden));
for (let i = 0; i < hidden; i++) {
  const start = dot(shots[0].rows, i, shots[last].rows, i, samples);
  let best = 0;
  shots.forEach((shot, t) => {
    const x = Math.min(Math.max((dot(shot.rows, i, shots[last].rows, i, samples) - start) / Math.max(1 - start, 1e-6), 0), 1);
    best = Math.max(best, x);
    arrived[t][i] = t === last ? 1 : best;
  });
}
const order = arrived.map((row) => row.reduce((a, b) => a + b, 0) / hidden);

// ---------------------------------------------------------------- embedding

/**
 * How wide each star looks for neighbours: so that it has about PERPLEXITY of
 * them in the last snapshot. The same width holds for all snapshots, so in the
 * noise, where nothing is that much alike, a star has no neighbours yet.
 */
function widths(similarity) {
  const result = new Float64Array(hidden);
  const target = Math.log(PERPLEXITY);
  for (let i = 0; i < hidden; i++) {
    let [below, above, beta] = [0, Infinity, 10];
    for (let round = 0; round < 60; round++) {
      const excess = entropy(similarity, i, beta) - target;
      if (Math.abs(excess) < 1e-6) break;
      if (excess > 0) {
        below = beta;
        beta = above === Infinity ? beta * 2 : (beta + above) / 2;
      } else {
        above = beta;
        beta = (beta + below) / 2;
      }
    }
    result[i] = beta;
  }
  return result;
}

function entropy(similarity, i, beta) {
  let sum = 0;
  let weighted = 0;
  for (let j = 0; j < hidden; j++) {
    if (j === i) continue;
    const d = 1 - similarity[i * hidden + j];
    const w = Math.exp(-beta * d);
    sum += w;
    weighted += w * d;
  }
  return Math.log(sum) + (beta * weighted) / sum;
}

/**
 * t-SNE's neighbour probabilities p[i][j], i < j row by row, both directions
 * averaged. Only `share` of them follow the similarities, the rest is equal
 * for all pairs: what is alike in noise is alike by chance.
 */
function neighbourhoods(similarity, beta, share) {
  const p = new Float64Array(hidden * hidden);
  for (let i = 0; i < hidden; i++) {
    let sum = 0;
    for (let j = 0; j < hidden; j++) if (j !== i) sum += p[i * hidden + j] = Math.exp(-beta[i] * (1 - similarity[i * hidden + j]));
    for (let j = 0; j < hidden; j++) p[i * hidden + j] /= sum;
  }
  const packed = new Float64Array((hidden * (hidden - 1)) / 2);
  for (let i = 0, k = 0; i < hidden; i++) {
    for (let j = i + 1; j < hidden; j++) {
      packed[k++] = (share * (p[i * hidden + j] + p[j * hidden + i])) / (2 * hidden) + (1 - share) / (hidden * (hidden - 1));
    }
  }
  return packed;
}

/** One round of descent for one cloud `at`; `held` lists the places that pull on it. */
function descend(at, p, held, state) {
  const { speed, gain, pull, push } = state;
  const step = hidden / (4 * EXAGGERATION);
  pull.fill(0);
  push.fill(0);
  let total = 0;
  for (let i = 0, k = 0; i < at.length; i += 3) {
    for (let j = i + 3; j < at.length; j += 3) {
      const dx = at[i] - at[j];
      const dy = at[i + 1] - at[j + 1];
      const dz = at[i + 2] - at[j + 2];
      const near = 1 / (1 + dx * dx + dy * dy + dz * dz);
      const a = p[k++] * near;
      const b = near * near;
      total += near;
      pull[i] += a * dx;
      pull[i + 1] += a * dy;
      pull[i + 2] += a * dz;
      pull[j] -= a * dx;
      pull[j + 1] -= a * dy;
      pull[j + 2] -= a * dz;
      push[i] += b * dx;
      push[i + 1] += b * dy;
      push[i + 2] += b * dz;
      push[j] -= b * dx;
      push[j + 1] -= b * dy;
      push[j + 2] -= b * dz;
    }
  }
  for (let c = 0; c < at.length; c++) {
    const slope = 4 * (EXAGGERATION * pull[c] - push[c] / (2 * total));
    gain[c] = slope * speed[c] < 0 ? Math.min(gain[c] + 0.2, 4) : Math.max(0.01, gain[c] * 0.8);
    // The hold is applied to where the step ends, which stays steady however strong it is.
    const hold = step * gain[c] * HOLD;
    let to = at[c] + 0.8 * speed[c] - step * gain[c] * slope;
    for (const other of held) to += hold * other[c];
    to /= 1 + hold * held.length;
    speed[c] = to - at[c];
    at[c] = to;
  }
}

const newState = () => ({
  speed: new Float64Array(3 * hidden),
  gain: new Float64Array(3 * hidden).fill(1),
  pull: new Float64Array(3 * hidden),
  push: new Float64Array(3 * hidden),
});

const rng = random(SEED);

/** Evenly filled ball of noise. */
function noise(radius) {
  const points = new Float64Array(3 * hidden);
  for (let i = 0; i < hidden; i++) {
    const way = [gauss(rng), gauss(rng), gauss(rng)];
    const scale = (radius * Math.cbrt(rng())) / Math.max(Math.hypot(...way), 1e-9);
    points.set(way.map((x) => x * scale), 3 * i);
  }
  return points;
}

const beta = widths(shots[last].similarity);
const near = shots.map(({ similarity }, t) => neighbourhoods(similarity, beta, order[t] ** 0.35));
const perplexity = shots.map(({ similarity }) => {
  let sum = 0;
  for (let i = 0; i < hidden; i++) sum += entropy(similarity, i, beta[i]) / hidden;
  return Math.exp(sum);
});
log(`neighbours of a star: ${perplexity.map((x) => x.toFixed(0)).join(' ')}`);

// The noise is as wide as the cloud that has no neighbours comes to be.
const START_RADIUS = 5;
const clouds = [noise(START_RADIUS)];
for (let t = 1; t <= last; t++) {
  const at = clouds[t - 1].slice();
  const state = newState();
  for (let round = 0; round < FORWARD; round++) descend(at, near[t], [clouds[t - 1]], state);
  clouds.push(at);
}
log('forward');
const states = clouds.map(newState);
for (let round = 0; round < TOGETHER; round++) {
  for (let t = 1; t <= last; t++) {
    descend(clouds[t], near[t], t < last ? [clouds[t - 1], clouds[t + 1]] : [clouds[t - 1]], states[t]);
  }
}
log('together');

// ---------------------------------------------------------------- shape

/** Eigenvalues and eigenvectors (columns) of a symmetric 3 x 3 matrix. */
function eigen3(matrix) {
  const a = [...matrix];
  const v = [1, 0, 0, 0, 1, 0, 0, 0, 1];
  for (let sweep = 0; sweep < 24; sweep++) {
    for (const [p, q] of [[0, 1], [0, 2], [1, 2]]) {
      if (Math.abs(a[3 * p + q]) < 1e-15) continue;
      const theta = (a[4 * q] - a[4 * p]) / (2 * a[3 * p + q]);
      const t = (theta < 0 ? -1 : 1) / (Math.abs(theta) + Math.sqrt(theta * theta + 1));
      const c = 1 / Math.sqrt(t * t + 1);
      const s = t * c;
      const turn = (m, i, j) => {
        const [x, y] = [m[i], m[j]];
        m[i] = c * x - s * y;
        m[j] = s * x + c * y;
      };
      for (let k = 0; k < 3; k++) turn(a, 3 * k + p, 3 * k + q);
      for (let k = 0; k < 3; k++) turn(a, 3 * p + k, 3 * q + k);
      for (let k = 0; k < 3; k++) turn(v, 3 * k + p, 3 * k + q);
    }
  }
  return { values: [a[0], a[4], a[8]], vectors: v };
}

const times = (m, [x, y, z]) => [
  m[0] * x + m[1] * y + m[2] * z,
  m[3] * x + m[4] * y + m[5] * z,
  m[6] * x + m[7] * y + m[8] * z,
];

function transform(points, m) {
  for (let c = 0; c < points.length; c += 3) points.set(times(m, points.subarray(c, c + 3)), c);
}

function centre(points) {
  const mean = [0, 0, 0];
  for (let c = 0; c < points.length; c++) mean[c % 3] += (3 * points[c]) / points.length;
  for (let c = 0; c < points.length; c++) points[c] -= mean[c % 3];
}

/** The rotation that brings `points` closest to `model` (both centred), as a quaternion's matrix. */
function towards(points, model) {
  // Power iteration on the 4 x 4 matrix whose leading eigenvector is that quaternion.
  const s = new Array(9).fill(0);
  let size = 0;
  for (let c = 0; c < points.length; c += 3) {
    for (let a = 0; a < 3; a++) for (let b = 0; b < 3; b++) s[3 * a + b] += points[c + a] * model[c + b];
    size += Math.hypot(...points.subarray(c, c + 3)) * Math.hypot(...model.subarray(c, c + 3));
  }
  const [xx, xy, xz, yx, yy, yz, zx, zy, zz] = s;
  const m = [
    [xx + yy + zz + size, yz - zy, zx - xz, xy - yx],
    [yz - zy, xx - yy - zz + size, xy + yx, zx + xz],
    [zx - xz, xy + yx, yy - xx - zz + size, yz + zy],
    [xy - yx, zx + xz, yz + zy, zz - xx - yy + size],
  ];
  let q = [1, 0.01, 0.01, 0.01];
  for (let round = 0; round < 3000; round++) {
    q = m.map((row) => row.reduce((sum, x, k) => sum + x * q[k], 0));
    const length = Math.hypot(...q);
    q = q.map((x) => x / length);
  }
  return rotation(q);
}

const rotation = ([w, x, y, z]) => [
  1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y),
  2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x),
  2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y),
];

/** Evens out most of the difference between a cloud's long and short sides, without turning it. */
function whiten(points) {
  const spread = new Array(9).fill(0);
  for (let c = 0; c < points.length; c += 3) {
    for (let k = 0; k < 9; k++) spread[k] += points[c + Math.floor(k / 3)] * points[c + (k % 3)];
  }
  const { values, vectors } = eigen3(spread);
  const map = new Array(9).fill(0);
  for (let axis = 0; axis < 3; axis++) {
    const scale = values[axis] ** -0.35;
    for (let k = 0; k < 9; k++) map[k] += scale * vectors[3 * Math.floor(k / 3) + axis] * vectors[3 * (k % 3) + axis];
  }
  transform(points, map);
}

/** Moves radii part of the way to those of an evenly filled ball. */
function equalise(points) {
  const radius = Float64Array.from({ length: hidden }, (_, i) => Math.hypot(...points.subarray(3 * i, 3 * i + 3)));
  const ranked = Array.from(radius.keys()).sort((a, b) => radius[a] - radius[b] || a - b);
  const outer = radius[ranked[Math.floor(0.98 * (hidden - 1))]];
  ranked.forEach((i, rank) => {
    const even = Math.cbrt((rank + 0.5) / hidden);
    const scale = (LIVE_RADIUS * (0.6 * even + 0.4 * Math.min(1, radius[i] / outer))) / Math.max(radius[i], 1e-9);
    for (let k = 0; k < 3; k++) points[3 * i + k] *= scale;
  });
}

/** Draws stars a little towards their neighbours, by `strength`: groups tighten, gaps show. */
function sharpen(points, width, strength) {
  for (let pass = 0; pass < 2; pass++) {
    const from = points.slice();
    for (let i = 0; i < from.length; i += 3) {
      let sum = 0;
      const mean = [0, 0, 0];
      for (let j = 0; j < from.length; j += 3) {
        const way = [from[j] - from[i], from[j + 1] - from[i + 1], from[j + 2] - from[i + 2]];
        const w = Math.exp(-(way[0] ** 2 + way[1] ** 2 + way[2] ** 2) / (2 * width * width));
        sum += w;
        for (let k = 0; k < 3; k++) mean[k] += w * way[k];
      }
      for (let k = 0; k < 3; k++) points[i + k] += (strength * mean[k]) / sum;
    }
  }
}

/** Pushes stars apart that stand closer than `gap`. */
function relax(points, gap) {
  for (let round = 0; round < 200; round++) {
    let moved = false;
    for (let i = 0; i < points.length; i += 3) {
      for (let j = i + 3; j < points.length; j += 3) {
        const way = [points[i] - points[j], points[i + 1] - points[j + 1], points[i + 2] - points[j + 2]];
        const distance = Math.max(Math.hypot(...way), 1e-9);
        if (distance >= gap - 1e-6) continue;
        const share = (gap - distance) / (2 * distance);
        for (let k = 0; k < 3; k++) {
          points[i + k] += way[k] * share;
          points[j + k] -= way[k] * share;
        }
        moved = true;
      }
    }
    for (let i = 0; i < points.length; i += 3) {
      const radius = Math.hypot(...points.subarray(i, i + 3));
      if (radius > MAX_RADIUS) for (let k = 0; k < 3; k++) points[i + k] *= MAX_RADIUS / radius;
    }
    if (!moved) break;
  }
}

// Side of the cube each star would have for itself in an evenly filled ball.
const spacing = Math.cbrt((4 / 3) * Math.PI / hidden);
clouds.forEach((points, t) => {
  centre(points);
  whiten(points);
  equalise(points);
  sharpen(points, 0.9 * spacing, 0.3 * order[t]);
  if (t > 0) transform(points, towards(points, clouds[t - 1]));
  relax(points, 0.45 * spacing);
});

// ---------------------------------------------------------------- hue

/** The leading principal component of the last snapshot, growing towards stars that are more active on a full board. */
function leading({ rows, similarity }) {
  let v = Float64Array.from({ length: hidden }, () => gauss(rng));
  for (let round = 0; round < 400; round++) {
    const mean = v.reduce((a, b) => a + b, 0) / hidden;
    const next = new Float64Array(hidden);
    for (let i = 0; i < hidden; i++) {
      for (let j = 0; j < hidden; j++) next[i] += similarity[i * hidden + j] * (v[j] - mean);
    }
    const shift = next.reduce((a, b) => a + b, 0) / hidden;
    const size = Math.hypot(...next.map((x) => x - shift));
    v = next.map((x) => (x - shift) / size);
  }
  const men = positions.map(menOn);
  const mean = men.reduce((a, b) => a + b, 0) / men.length;
  let agreement = 0;
  for (let i = 0; i < hidden; i++) {
    for (let s = 0; s < samples; s++) agreement += v[i] * rows[i * samples + s] * (men[s >> 1] - mean);
  }
  return agreement < 0 ? v.map((x) => -x) : v;
}

/** Hue 0..1: that component, smoothed over the neighbours in the cloud, spread evenly by rank. */
function hues(points, component, width) {
  const smooth = new Float64Array(hidden);
  for (let i = 0; i < hidden; i++) {
    let sum = 0;
    for (let j = 0; j < hidden; j++) {
      const way = [0, 1, 2].map((k) => points[3 * j + k] - points[3 * i + k]);
      const w = 1 / (1 + ((way[0] ** 2 + way[1] ** 2 + way[2] ** 2) / (width * width)) ** 2);
      sum += w;
      smooth[i] += w * component[j];
    }
    smooth[i] /= sum;
  }
  const result = new Float64Array(hidden);
  Array.from(smooth.keys())
    .sort((a, b) => smooth[a] - smooth[b] || a - b)
    .forEach((star, rank) => (result[star] = (rank + 0.5) / hidden));
  return result;
}

const hue = hues(clouds[last], leading(shots[last]), spacing);

/** What a cloud looks like from afar: where its hue rises and how it is stretched. */
function moments(at, hueAt, count) {
  const rise = [0, 0, 0];
  const stretch = new Array(9).fill(0);
  for (let i = 0; i < count; i++) {
    const place = at(i);
    for (let k = 0; k < 3; k++) rise[k] += ((2 * hueAt(i) - 1) * place[k]) / count;
    for (let k = 0; k < 9; k++) stretch[k] += (place[Math.floor(k / 3)] * place[k % 3]) / count;
  }
  const third = (stretch[0] + stretch[4] + stretch[8]) / 3;
  for (const k of [0, 4, 8]) stretch[k] -= third;
  return { rise, stretch };
}

/** The turn after which the last cloud lies most like the layout of the network on the page. */
function likeToday() {
  const { nets, current } = JSON.parse(readFileSync(`${ASSETS}manifest.json`, 'utf8'));
  const today = new Float32Array(readBuffer(ASSETS + nets.find(({ id }) => id === current).layout));
  const goal = moments((i) => today.subarray(4 * i, 4 * i + 3), (i) => today[4 * i + 3], today.length / 4);
  const own = moments((i) => clouds[last].subarray(3 * i, 3 * i + 3), (i) => hue[i], hidden);
  let found = { cost: Infinity };
  const attempt = (way) => {
    const size = Math.hypot(...way);
    const q = way.map((x) => x / size);
    const turn = rotation(q);
    const rise = times(turn, own.rise);
    let cost = 0;
    for (let k = 0; k < 3; k++) cost += 4 * (rise[k] - goal.rise[k]) ** 2;
    for (let row = 0; row < 3; row++) {
      const half = [0, 1, 2].map((k) => [0, 1, 2].reduce((sum, m) => sum + turn[3 * row + m] * own.stretch[3 * m + k], 0));
      const turned = times(turn, half);
      for (let k = 0; k < 3; k++) cost += (turned[k] - goal.stretch[3 * row + k]) ** 2;
    }
    if (cost < found.cost) found = { cost, q, turn };
  };
  for (let i = 0; i < 4000; i++) attempt([gauss(rng), gauss(rng), gauss(rng), gauss(rng)]);
  for (let i = 0, reach = 0.2; i < 3000; i++, reach *= 0.998) attempt(found.q.map((x) => x + reach * gauss(rng)));
  return found.turn;
}

const turn = likeToday();
for (const points of clouds) transform(points, turn);

// ---------------------------------------------------------------- links

/**
 * The pairs that are most alike among each star's nearest by behaviour; as many
 * as there is order: none in the noise, LINKS a star in the end. The lists keep
 * their links in place: one that lasts stays at its index, a new one takes the
 * index of one that has gone.
 */
function linkLists() {
  const lists = [];
  let slots = [];
  shots.forEach(({ similarity }, t) => {
    const held = new Set(slots);
    const candidates = new Map();
    for (let i = 0; i < hidden; i++) {
      Array.from({ length: hidden }, (_, j) => j)
        .filter((j) => j !== i)
        .sort((a, b) => similarity[i * hidden + b] - similarity[i * hidden + a])
        .slice(0, NEAREST)
        .forEach((j) => {
          const link = Math.min(i, j) * hidden + Math.max(i, j);
          candidates.set(link, similarity[i * hidden + j] + (held.has(link) ? STAYS : 0));
        });
    }
    const wanted = new Set([...candidates].sort((a, b) => b[1] - a[1] || a[0] - b[0])
      .slice(0, Math.round(LINKS * hidden * order[t])).map(([link]) => link));
    const fresh = [...wanted].filter((link) => !held.has(link)).sort((a, b) => a - b);
    slots = slots.map((link) => (wanted.has(link) ? link : (fresh.shift() ?? -1)));
    slots.push(...fresh);
    // Holes that are left are closed from the end.
    for (let k = 0; k < slots.length; k++) {
      while (slots.at(-1) === -1) slots.pop();
      if (k < slots.length && slots[k] === -1) slots[k] = slots.pop();
    }
    lists.push(slots.slice());
  });
  return lists;
}

const lists = linkLists();

// ---------------------------------------------------------------- report

/** How alike the five stars nearest in the cloud are, and the five most alike of all. */
function quality(points, similarity) {
  let shown = 0;
  let possible = 0;
  for (let i = 0; i < hidden; i++) {
    const others = Array.from({ length: hidden }, (_, j) => j).filter((j) => j !== i);
    const distance = (j) => Math.hypot(...[0, 1, 2].map((k) => points[3 * i + k] - points[3 * j + k]));
    const value = (list) => list.slice(0, 5).reduce((sum, j) => sum + similarity[i * hidden + j], 0) / 5 / hidden;
    possible += value(others.sort((a, b) => similarity[i * hidden + b] - similarity[i * hidden + a]));
    shown += value(others.sort((a, b) => distance(a) - distance(b)));
  }
  return [shown, possible];
}

console.log('  #    step   held-out  order  links  move mean/98%/worst     alike: near, at best   links kept');
shots.forEach((shot, t) => {
  const moves = t === 0 ? [0] : Array.from({ length: hidden }, (_, i) =>
    Math.hypot(...[0, 1, 2].map((k) => clouds[t][3 * i + k] - clouds[t - 1][3 * i + k]))).sort((a, b) => a - b);
  const mean = moves.reduce((a, b) => a + b, 0) / moves.length;
  const [shown, possible] = quality(clouds[t], shot.similarity);
  console.log([
    String(t).padStart(3), String(shot.step).padStart(7), shot.heldOut.toFixed(6).padStart(10), order[t].toFixed(2).padStart(6),
    String(lists[t].length).padStart(6), ...[mean, moves[Math.floor(0.98 * moves.length)], moves.at(-1)].map((x) => x.toFixed(3).padStart(7)),
    shown.toFixed(2).padStart(8), possible.toFixed(2).padStart(6),
    String(t === 0 ? 0 : lists[t].filter((link, k) => lists[t - 1][k] === link).length).padStart(12),
  ].join(''));
});

// ---------------------------------------------------------------- files

const places = new Float32Array(4 * hidden * shots.length);
clouds.forEach((points, t) => {
  for (let i = 0; i < hidden; i++) {
    const at = 4 * (t * hidden + i);
    places.set(points.subarray(3 * i, 3 * i + 3), at);
    places[at + 3] = 0.5 + (hue[i] - 0.5) * arrived[t][i];
  }
});
writeFileSync(`${OUT}places.bin`, places);
writeFileSync(`${OUT}links.bin`, Uint16Array.from(lists.flat().flatMap((link) => [Math.floor(link / hidden), link % hidden])));
writeFileSync(`${OUT}nets.bin`, Buffer.concat(shots.map(({ buffer }) => Buffer.from(buffer))));

// The first four steps run while the step is being compiled; the clock starts after them.
const TIMED_FROM = 4;
const end = raw.at(-1);
const perStep = end.seconds / (end.step - TIMED_FROM);
const { positions: total } = end;
const { games: played } = JSON.parse(readFileSync(join(RAW, 'data.json'), 'utf8'));
const rounded = (x, digits) => Number(x.toFixed(digits));
const run = {
  hidden,
  how: `A small network trained for this page, with 256 stars a side where MoruMori has 1,024, on `
    + `${total.toLocaleString('en-US')} positions from MoruMori's games against itself.`,
  data: { positions: total, games: played },
  snapshots: shots.map((shot, t) => ({
    step: shot.step,
    positions: shot.positions,
    seconds: rounded(shot.step <= TIMED_FROM ? shot.step * perStep : shot.seconds + TIMED_FROM * perStep, 2),
    heldOut: rounded(shot.heldOut, 6),
    elo: null,
    margin: null,
    offset: t * shots[0].buffer.byteLength,
    links: lists[t].length,
  })),
  bytes: shots[0].buffer.byteLength,
};
writeFileSync(`${OUT}run.json`, `${JSON.stringify(run, null, 1)}\n`);
log('written');
