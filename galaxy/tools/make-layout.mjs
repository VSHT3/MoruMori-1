// Works out where the stars of each network stand. Stars that react alike to
// the same positions stand close together.
//
//   node tools/make-layout.mjs [id ...]      (all versions without arguments)
//
// Writes assets/nets/<id>.layout.bin, <id>.links.bin and assets/manifest.json.
// Needs assets/game.json and the networks (tools/fetch-nets.mjs). The same
// input always gives the same files. Each cloud is turned towards the one of
// the version before it, so after a change to one, redo the later ones too.

import { existsSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { Position, START_FEN } from '../src/chess.js';
import { evaluate, netForMany, parseNet } from '../src/net.js';
import { piecesOf } from './pieces.mjs';

const ASSETS = fileURLToPath(new URL('../assets/', import.meta.url));

// Generated positions by number of men on the board: up to `men`, `count` of them.
const PHASES = [
  { men: 6, count: 300 },
  { men: 12, count: 550 },
  { men: 20, count: 800 },
  { men: 28, count: 850 },
  { men: 32, count: 500 },
];

const PERPLEXITY = 25;
const EARLY = { iterations: 250, exaggeration: 12, momentum: 0.5 };
// A little exaggeration to the end keeps the gaps between groups open.
const LATE = { iterations: 750, exaggeration: 1.4, momentum: 0.8 };

const LIVE_RADIUS = 0.9;
const MAX_RADIUS = 0.99;

function random(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const gauss = (rng) => Math.sqrt(-2 * Math.log(1 - rng())) * Math.cos(2 * Math.PI * rng());

const menOn = (position) => position.board.reduce((n, piece) => n + (piece >= 0 ? 1 : 0), 0);

// ---------------------------------------------------------------- positions

const VALUE = [1, 3, 3, 5, 9, 0];

/** A random legal move that likes captures and the centre and avoids giving pieces away. */
function chooseMove(position, moves, rng) {
  const other = 1 - position.stm;
  const weights = moves.map(({ from, to, piece, captured, promotion, castle }) => {
    const type = piece % 6;
    const won = captured >= 0 ? VALUE[captured % 6] : 0;
    const edge = Math.max(Math.abs((to & 7) - 3.5), Math.abs((to >> 3) - 3.5));
    let weight = 1 + 3 * won + 0.5 * (3.5 - edge);
    if (castle) weight += 4;
    if (promotion === 4) weight += 10;
    else if (promotion >= 0) weight *= 0.1;
    if (VALUE[type] > won && position.attacked(to, other)) weight /= 1 + 2 * (VALUE[type] - won);
    if (type > 0 && type < 5 && position.attacked(from, other)) weight *= 2;
    return weight;
  });
  let left = rng() * weights.reduce((a, b) => a + b, 0);
  for (let i = 0; i < moves.length; i++) {
    left -= weights[i];
    if (left < 0) return moves[i];
  }
  return moves[moves.length - 1];
}

/** The positions of the page's game, and about 3,000 from semi-random games. */
function collectPositions() {
  const rng = random(2026);
  const positions = [];
  const seen = new Set();
  const add = (position) => {
    const key = `${position.stm}:${position.board.join()}`;
    if (seen.has(key)) return false;
    seen.add(key);
    positions.push(position);
    return true;
  };

  const game = JSON.parse(readFileSync(`${ASSETS}game.json`, 'utf8'));
  let position = Position.fromFen(game.start);
  add(position);
  for (const { uci } of game.moves) add((position = position.play(uci)));

  const room = PHASES.map(({ count }) => count);
  for (let games = 0; games < 3000 && room.some((n) => n > 0); games++) {
    position = Position.fromFen(START_FEN);
    for (let ply = 0; ply < 240 && position.half < 60; ply++) {
      const moves = position.legalMoves();
      if (moves.length === 0) break;
      position = position.play(chooseMove(position, moves, rng));
      const men = menOn(position);
      const phase = PHASES.findIndex((p) => men <= p.men);
      // Men only ever leave the board, so fuller phases cannot come back.
      if (men < 3 || !room.some((n, i) => i <= phase && n > 0)) break;
      if (ply >= 3 && room[phase] > 0 && rng() < 0.35 && add(position)) room[phase]--;
    }
  }
  return positions;
}

// ---------------------------------------------------------------- behaviour

/**
 * Every star's activation over all positions in both views, as rows of mean 0
 * and length 1, so that a product of two rows is their correlation. Stars
 * that never change (nearly always: never active) are left out of `live`.
 */
function behaviour(net, positions) {
  const { hidden } = net;
  const samples = 2 * positions.length;
  const activation = new Float32Array(hidden * samples);
  positions.forEach((position, k) => {
    const { acc } = evaluate(net, position);
    for (let view = 0; view < 2; view++) {
      for (let i = 0; i < hidden; i++) {
        activation[i * samples + 2 * k + view] = Math.min(255, Math.max(0, acc[view][i]));
      }
    }
  });

  const live = [];
  for (let i = 0; i < hidden; i++) {
    const row = activation.subarray(i * samples, (i + 1) * samples);
    let mean = 0;
    for (let s = 0; s < samples; s++) mean += row[s];
    mean /= samples;
    let square = 0;
    for (let s = 0; s < samples; s++) square += (row[s] - mean) ** 2;
    if (square < 1e-6) continue;
    const scale = 1 / Math.sqrt(square);
    const at = live.length * samples;
    for (let s = 0; s < samples; s++) activation[at + s] = (row[s] - mean) * scale;
    live.push(i);
  }
  return { live, samples, rows: activation.subarray(0, live.length * samples) };
}

function correlations({ rows, samples, live }) {
  const n = live.length;
  const result = new Float32Array(n * n);
  const whole = samples - (samples % 4);
  for (let i = 0; i < n; i++) {
    result[i * n + i] = 1;
    for (let j = i + 1; j < n; j++) {
      let p = i * samples;
      let q = j * samples;
      const end = p + whole;
      let a = 0;
      let b = 0;
      let c = 0;
      let d = 0;
      for (; p < end; p += 4, q += 4) {
        a += rows[p] * rows[q];
        b += rows[p + 1] * rows[q + 1];
        c += rows[p + 2] * rows[q + 2];
        d += rows[p + 3] * rows[q + 3];
      }
      for (const last = (i + 1) * samples; p < last; p++, q++) a += rows[p] * rows[q];
      result[i * n + j] = result[j * n + i] = a + b + c + d;
    }
  }
  return result;
}

/**
 * The three leading principal components, one value per live star each. The
 * first is signed so that it grows towards stars that are more active on a
 * full board, which gives colours the same meaning in every network.
 */
function principal(similarity, { rows, samples, live }, positions, rng) {
  const n = live.length;
  const centre = (v) => {
    let mean = 0;
    for (let i = 0; i < n; i++) mean += v[i];
    mean /= n;
    for (let i = 0; i < n; i++) v[i] -= mean;
  };
  // A fourth vector makes the first three settle sooner.
  const vectors = Array.from({ length: 4 }, () => Float64Array.from({ length: n }, () => gauss(rng)));
  const sizes = new Float64Array(4);
  for (let round = 0; round < 150; round++) {
    for (let k = 0; k < 4; k++) {
      const from = vectors[k];
      const to = new Float64Array(n);
      centre(from);
      for (let i = 0; i < n; i++) {
        let sum = 0;
        for (let j = 0, at = i * n; j < n; j++) sum += similarity[at + j] * from[j];
        to[i] = sum;
      }
      centre(to);
      vectors[k] = to;
    }
    for (let k = 0; k < 4; k++) {
      const v = vectors[k];
      for (let before = 0; before < k; before++) {
        const u = vectors[before];
        let dot = 0;
        for (let i = 0; i < n; i++) dot += u[i] * v[i];
        for (let i = 0; i < n; i++) v[i] -= dot * u[i];
      }
      let square = 0;
      for (let i = 0; i < n; i++) square += v[i] * v[i];
      sizes[k] = Math.sqrt(square);
      for (let i = 0; i < n; i++) v[i] /= sizes[k];
    }
  }

  const men = positions.map(menOn);
  const mean = men.reduce((a, b) => a + b, 0) / men.length;
  let agreement = 0;
  for (let i = 0; i < n; i++) {
    let sum = 0;
    for (let s = 0; s < samples; s++) sum += rows[i * samples + s] * (men[s >> 1] - mean);
    agreement += vectors[0][i] * sum;
  }
  if (agreement < 0) for (let i = 0; i < n; i++) vectors[0][i] = -vectors[0][i];

  return vectors.slice(0, 3).map((v, k) => v.map((x) => x * Math.sqrt(sizes[k])));
}

/** How many neighbours a star is linked to. */
const LINKS = 7;

/** For each live star its nearest by behaviour, as unique pairs of star numbers. */
function nearestLinks(similarity, live) {
  const n = live.length;
  const pairs = new Set();
  for (let i = 0; i < n; i++) {
    const best = [];
    for (let j = 0; j < n; j++) {
      if (j === i) continue;
      const value = similarity[i * n + j];
      if (best.length === LINKS && value <= best[LINKS - 1].value) continue;
      let at = best.length;
      while (at > 0 && best[at - 1].value < value) at--;
      best.splice(at, 0, { j, value });
      if (best.length > LINKS) best.pop();
    }
    for (const { j } of best) pairs.add(live[Math.min(i, j)] * 65536 + live[Math.max(i, j)]);
  }
  const sorted = [...pairs].sort((a, b) => a - b);
  return Uint16Array.from(sorted.flatMap((pair) => [Math.floor(pair / 65536), pair % 65536]));
}

// ---------------------------------------------------------------- embedding

/** t-SNE's neighbour probabilities p[i][j], i < j row by row, both directions averaged. */
function neighbourhoods(similarity, n) {
  const p = new Float64Array(n * n);
  const target = Math.log(Math.min(PERPLEXITY, (n - 1) / 3));
  const distance = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    let nearest = Infinity;
    for (let j = 0; j < n; j++) {
      // For rows of length 1 this is half their squared distance.
      distance[j] = 1 - similarity[i * n + j];
      if (j !== i && distance[j] < nearest) nearest = distance[j];
    }
    let low = 0;
    let high = Infinity;
    let beta = 10;
    let sum = 0;
    for (let round = 0; round < 60; round++) {
      sum = 0;
      let weighted = 0;
      for (let j = 0; j < n; j++) {
        if (j === i) continue;
        const d = distance[j] - nearest;
        const w = Math.exp(-beta * d);
        p[i * n + j] = w;
        sum += w;
        weighted += w * d;
      }
      const excess = Math.log(sum) + (beta * weighted) / sum - target;
      if (Math.abs(excess) < 1e-5) break;
      if (excess > 0) {
        low = beta;
        beta = high === Infinity ? beta * 2 : (beta + high) / 2;
      } else {
        high = beta;
        beta = (beta + low) / 2;
      }
    }
    for (let j = 0; j < n; j++) p[i * n + j] /= sum;
  }
  const packed = new Float64Array((n * (n - 1)) / 2);
  let k = 0;
  for (let i = 0; i < n; i++) {
    for (let j = i + 1; j < n; j++) packed[k++] = (p[i * n + j] + p[j * n + i]) / (2 * n);
  }
  return packed;
}

/** Exact t-SNE in three dimensions, started from the principal components. */
function embed(similarity, components, rng) {
  const n = components[0].length;
  const p = neighbourhoods(similarity, n);

  let square = 0;
  for (const x of components[0]) square += x * x;
  const small = 1e-4 / Math.sqrt(square / n);
  const at = new Float64Array(3 * n);
  for (let i = 0; i < n; i++) {
    // The noise separates stars that behave exactly alike.
    for (let k = 0; k < 3; k++) at[3 * i + k] = components[k][i] * small + 1e-6 * gauss(rng);
  }

  const speed = new Float64Array(3 * n);
  const gain = new Float64Array(3 * n).fill(1);
  const pull = new Float64Array(3 * n);
  const push = new Float64Array(3 * n);
  for (const { iterations, exaggeration, momentum } of [EARLY, LATE]) {
    // About the largest step at which plain descent stays steady.
    const step = n / (4 * exaggeration);
    for (let round = 0; round < iterations; round++) {
      pull.fill(0);
      push.fill(0);
      let total = 0;
      let k = 0;
      for (let i = 0; i < 3 * n; i += 3) {
        const x = at[i];
        const y = at[i + 1];
        const z = at[i + 2];
        let pullX = 0;
        let pullY = 0;
        let pullZ = 0;
        let pushX = 0;
        let pushY = 0;
        let pushZ = 0;
        for (let j = i + 3; j < 3 * n; j += 3) {
          const dx = x - at[j];
          const dy = y - at[j + 1];
          const dz = z - at[j + 2];
          const near = 1 / (1 + dx * dx + dy * dy + dz * dz);
          const a = p[k++] * near;
          const b = near * near;
          total += near;
          pullX += a * dx;
          pullY += a * dy;
          pullZ += a * dz;
          pushX += b * dx;
          pushY += b * dy;
          pushZ += b * dz;
          pull[j] -= a * dx;
          pull[j + 1] -= a * dy;
          pull[j + 2] -= a * dz;
          push[j] -= b * dx;
          push[j + 1] -= b * dy;
          push[j + 2] -= b * dz;
        }
        pull[i] += pullX;
        pull[i + 1] += pullY;
        pull[i + 2] += pullZ;
        push[i] += pushX;
        push[i + 1] += pushY;
        push[i + 2] += pushZ;
      }
      for (let c = 0; c < 3 * n; c++) {
        const slope = 4 * (exaggeration * pull[c] - push[c] / (2 * total));
        gain[c] = slope * speed[c] < 0 ? gain[c] + 0.2 : Math.max(0.01, gain[c] * 0.8);
        speed[c] = momentum * speed[c] - step * gain[c] * slope;
        at[c] += speed[c];
      }
    }
  }
  return at;
}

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

/** Centres the cloud and evens out most of the difference between its long and short sides. */
function whiten(points) {
  const n = points.length / 3;
  const mean = [0, 0, 0];
  for (let c = 0; c < 3 * n; c++) mean[c % 3] += points[c] / n;
  const spread = new Array(9).fill(0);
  for (let i = 0; i < n; i++) {
    for (let k = 0; k < 3; k++) points[3 * i + k] -= mean[k];
    for (let k = 0; k < 9; k++) spread[k] += (points[3 * i + Math.floor(k / 3)] * points[3 * i + (k % 3)]) / n;
  }
  const { values, vectors } = eigen3(spread);
  const map = new Array(9).fill(0);
  for (let axis = 0; axis < 3; axis++) {
    const scale = values[axis] ** -0.35;
    for (let k = 0; k < 9; k++) map[k] += scale * vectors[3 * Math.floor(k / 3) + axis] * vectors[3 * (k % 3) + axis];
  }
  for (let i = 0; i < n; i++) points.set(times(map, points.subarray(3 * i, 3 * i + 3)), 3 * i);
}

function times(m, [x, y, z]) {
  return [m[0] * x + m[1] * y + m[2] * z, m[3] * x + m[4] * y + m[5] * z, m[6] * x + m[7] * y + m[8] * z];
}

/** Moves radii part of the way to those of an evenly filled ball. */
function equalise(points) {
  const n = points.length / 3;
  const radius = Float64Array.from({ length: n }, (_, i) =>
    Math.hypot(points[3 * i], points[3 * i + 1], points[3 * i + 2]),
  );
  const order = Array.from(radius.keys()).sort((a, b) => radius[a] - radius[b] || a - b);
  const outer = radius[order[Math.floor(0.98 * (n - 1))]];
  order.forEach((i, rank) => {
    const even = Math.cbrt((rank + 0.5) / n);
    const own = Math.min(1, radius[i] / outer);
    const scale = (LIVE_RADIUS * (0.6 * even + 0.4 * own)) / Math.max(radius[i], 1e-9);
    for (let k = 0; k < 3; k++) points[3 * i + k] *= scale;
  });
}

/** Draws stars a little towards their neighbours: groups tighten, gaps and strands show. */
function sharpen(points, width) {
  const n = points.length / 3;
  for (let pass = 0; pass < 2; pass++) {
    const from = points.slice();
    for (let i = 0; i < n; i++) {
      const [x, y, z] = from.subarray(3 * i, 3 * i + 3);
      let sum = 0;
      let mx = 0;
      let my = 0;
      let mz = 0;
      for (let j = 0; j < 3 * n; j += 3) {
        const dx = from[j] - x;
        const dy = from[j + 1] - y;
        const dz = from[j + 2] - z;
        const w = Math.exp(-(dx * dx + dy * dy + dz * dz) / (2 * width * width));
        sum += w;
        mx += w * dx;
        my += w * dy;
        mz += w * dz;
      }
      points[3 * i] += (0.3 * mx) / sum;
      points[3 * i + 1] += (0.3 * my) / sum;
      points[3 * i + 2] += (0.3 * mz) / sum;
    }
  }
}

/** Spreads the stars without behaviour thinly over the outskirts. */
function scatterDust(points, dust, rng) {
  const placed = [];
  for (const star of dust) {
    let best = null;
    let widest = -1;
    for (let attempt = 0; attempt < 24; attempt++) {
      const way = [gauss(rng), gauss(rng), gauss(rng)];
      const scale = (LIVE_RADIUS + (MAX_RADIUS - LIVE_RADIUS) * rng()) / Math.max(Math.hypot(...way), 1e-9);
      const spot = way.map((x) => x * scale);
      let gap = Infinity;
      for (const [x, y, z] of placed) gap = Math.min(gap, Math.hypot(spot[0] - x, spot[1] - y, spot[2] - z));
      if (gap > widest) {
        widest = gap;
        best = spot;
      }
    }
    placed.push(best);
    points.set(best, 3 * star);
  }
}

/** Pushes stars apart that stand closer than `gap`. */
function relax(points, gap) {
  for (let round = 0; round < 60; round++) {
    let moved = false;
    for (let i = 0; i < points.length; i += 3) {
      for (let j = i + 3; j < points.length; j += 3) {
        const dx = points[i] - points[j];
        const dy = points[i + 1] - points[j + 1];
        const dz = points[i + 2] - points[j + 2];
        const square = dx * dx + dy * dy + dz * dz;
        if (square >= gap * gap) continue;
        const distance = Math.max(Math.sqrt(square), 1e-9);
        const share = (gap - distance) / (2 * distance);
        points[i] += dx * share;
        points[i + 1] += dy * share;
        points[i + 2] += dz * share;
        points[j] -= dx * share;
        points[j + 1] -= dy * share;
        points[j + 2] -= dz * share;
        moved = true;
      }
    }
    for (let i = 0; i < points.length; i += 3) {
      const radius = Math.hypot(points[i], points[i + 1], points[i + 2]);
      if (radius > MAX_RADIUS) for (let k = 0; k < 3; k++) points[i + k] *= MAX_RADIUS / radius;
    }
    if (!moved) break;
  }
}

/**
 * Hue 0..1 for every star: the first principal component, smoothed over the
 * neighbours in the cloud, then spread evenly over the range by rank.
 */
function hues(points, live, component, width) {
  const hidden = points.length / 3;
  const smooth = new Float64Array(hidden);
  for (let i = 0; i < hidden; i++) {
    let sum = 0;
    let weighted = 0;
    live.forEach((star, k) => {
      const dx = points[3 * star] - points[3 * i];
      const dy = points[3 * star + 1] - points[3 * i + 1];
      const dz = points[3 * star + 2] - points[3 * i + 2];
      const w = 1 / (1 + ((dx * dx + dy * dy + dz * dz) / (width * width)) ** 2);
      sum += w;
      weighted += w * component[k];
    });
    smooth[i] = weighted / sum;
  }
  const result = new Float64Array(hidden);
  Array.from(smooth.keys())
    .sort((a, b) => smooth[a] - smooth[b] || a - b)
    .forEach((star, rank) => (result[star] = (rank + 0.5) / hidden));
  return result;
}

// ---------------------------------------------------------------- orientation

/**
 * What a cloud looks like from afar: where its hue rises, how it is stretched,
 * how the hue bends along that, and to which side its mass leans.
 */
function moments(layout) {
  const n = layout.length / 4;
  const rise = [0, 0, 0];
  const lean = [0, 0, 0];
  const stretch = new Array(9).fill(0);
  const bend = new Array(9).fill(0);
  for (let i = 0; i < n; i++) {
    const at = layout.subarray(4 * i, 4 * i + 3);
    const hue = 2 * layout[4 * i + 3] - 1;
    const square = at[0] ** 2 + at[1] ** 2 + at[2] ** 2;
    for (let k = 0; k < 3; k++) {
      rise[k] += (hue * at[k]) / n;
      lean[k] += (square * at[k]) / n;
    }
    for (let k = 0; k < 9; k++) {
      const product = (at[Math.floor(k / 3)] * at[k % 3]) / n;
      stretch[k] += product;
      bend[k] += hue * product;
    }
  }
  for (const m of [stretch, bend]) {
    const third = (m[0] + m[4] + m[8]) / 3;
    for (const k of [0, 4, 8]) m[k] -= third;
  }
  return { rise, lean, stretch, bend };
}

/** Where the first cloud should face: hue rising to the upper right, longest side along the signal. */
function firstGoal({ rise, stretch }) {
  const [a, b, c] = eigen3(stretch).values.sort((x, y) => y - x);
  const size = Math.hypot(...rise);
  return { rise: [0.6 * size, 0.8 * size, 0], stretch: [a, 0, 0, 0, b, 0, 0, 0, c] };
}

function rotation([w, x, y, z], hand) {
  return [
    1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y),
    2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x),
    2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y),
  ].map((value) => value * hand);
}

/** Turns, and if better mirrors, the cloud so that its moments come closest to the goal's. */
function orient(layout, goal, rng) {
  const own = moments(layout);
  const mismatch = (turn) => {
    let cost = 0;
    for (const name of ['rise', 'lean']) {
      if (!goal[name]) continue;
      const turned = times(turn, own[name]);
      const weight = name === 'rise' ? 4 : 1;
      for (let k = 0; k < 3; k++) cost += weight * (turned[k] - goal[name][k]) ** 2;
    }
    for (const name of ['stretch', 'bend']) {
      if (!goal[name]) continue;
      const m = own[name];
      // Rows of turn * m, then each times the transposed turn.
      for (let row = 0; row < 3; row++) {
        const [a, b, c] = turn.slice(3 * row, 3 * row + 3);
        const half = [0, 1, 2].map((k) => a * m[k] + b * m[3 + k] + c * m[6 + k]);
        const turned = times(turn, half);
        for (let k = 0; k < 3; k++) cost += (turned[k] - goal[name][3 * row + k]) ** 2;
      }
    }
    return cost;
  };
  const unit = (q) => {
    const size = Math.hypot(...q);
    return q.map((x) => x / size);
  };

  let best = { cost: Infinity };
  for (const hand of [1, -1]) {
    let found = { cost: Infinity };
    const attempt = (q) => {
      const turn = rotation(q, hand);
      const cost = mismatch(turn);
      if (cost < found.cost) found = { cost, q, turn };
    };
    for (let i = 0; i < 4000; i++) attempt(unit([gauss(rng), gauss(rng), gauss(rng), gauss(rng)]));
    for (let i = 0, reach = 0.2; i < 3000; i++, reach *= 0.998) {
      attempt(unit(found.q.map((x) => x + reach * gauss(rng))));
    }
    if (found.cost < best.cost) best = found;
  }
  for (let i = 0; i < layout.length; i += 4) layout.set(times(best.turn, layout.subarray(i, i + 3)), i);
}

// ---------------------------------------------------------------- files

const netFile = (id) => `nets/${id}.nnue`;
const layoutFile = (id) => `nets/${id}.layout.bin`;
const linksFile = (id) => `nets/${id}.links.bin`;

function readBuffer(file) {
  const data = readFileSync(ASSETS + file);
  return data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength);
}

function makeLayout(id, previous, positions) {
  const started = performance.now();
  const say = (text) => console.log(`${id.padEnd(6)} ${((performance.now() - started) / 1000).toFixed(1).padStart(6)} s  ${text}`);

  // Of several networks in the file, that for the most men: the stars keep
  // their places when the board goes over to another.
  const net = netForMany(parseNet(readBuffer(netFile(id))));
  const { hidden } = net;
  const rng = random(hidden);
  const reactions = behaviour(net, positions);
  const { live } = reactions;
  say(`${positions.length} positions evaluated, ${live.length} of ${hidden} stars active`);

  const similarity = correlations(reactions);
  const components = principal(similarity, reactions, positions, rng);
  say('correlations and principal components');

  const cloud = embed(similarity, components, rng);
  say('embedding');

  // Side of the cube each star would have for itself in an evenly filled ball.
  const spacing = Math.cbrt((4 / 3) * Math.PI / hidden);
  whiten(cloud);
  equalise(cloud);
  sharpen(cloud, 0.9 * spacing);
  const points = new Float64Array(3 * hidden);
  live.forEach((star, k) => points.set(cloud.subarray(3 * k, 3 * k + 3), 3 * star));
  const alive = new Set(live);
  scatterDust(points, Array.from({ length: hidden }, (_, i) => i).filter((i) => !alive.has(i)), rng);
  relax(points, 0.45 * spacing);

  const hue = hues(points, live, components[0], spacing);
  const layout = new Float32Array(4 * hidden);
  for (let i = 0; i < hidden; i++) {
    layout.set(points.subarray(3 * i, 3 * i + 3), 4 * i);
    layout[4 * i + 3] = hue[i];
  }
  const model = previous && existsSync(ASSETS + layoutFile(previous));
  orient(
    layout,
    model ? moments(new Float32Array(readBuffer(layoutFile(previous)))) : firstGoal(moments(layout)),
    rng,
  );

  const links = nearestLinks(similarity, live);
  writeFileSync(ASSETS + layoutFile(id), layout);
  writeFileSync(ASSETS + linksFile(id), links);
  say(`${links.length / 2} links, written${model ? `, turned towards ${previous}` : ''}`);
}

/** Lists every version whose three files are there. */
function writeManifest(versions) {
  const nets = versions
    .filter(({ id }) => [netFile(id), layoutFile(id), linksFile(id)].every((file) => existsSync(ASSETS + file)))
    .map(({ id, date, title }) => ({
      id,
      file: netFile(id),
      layout: layoutFile(id),
      links: linksFile(id),
      hidden: statSync(ASSETS + layoutFile(id)).size / 16,
      bytes: statSync(ASSETS + netFile(id)).size,
      pieces: piecesOf(statSync(ASSETS + netFile(id)).size) || undefined,
      date,
      title,
    }));
  writeFileSync(`${ASSETS}manifest.json`, `${JSON.stringify({ nets, current: nets.at(-1).id, game: 'game.json' }, null, 2)}\n`);
  console.log(`manifest.json: ${nets.length} networks`);
}

const versions = JSON.parse(readFileSync(new URL('versions.json', import.meta.url), 'utf8'));
const wanted = process.argv.slice(2);
const unknown = wanted.filter((id) => !versions.some((version) => version.id === id));
if (unknown.length) {
  console.error(`No such version: ${unknown.join(', ')}. There are ${versions.map(({ id }) => id).join(', ')}.`);
  process.exit(1);
}

const positions = collectPositions();
console.log(`${positions.length} positions collected`);
versions.forEach(({ id }, k) => {
  if (wanted.length === 0 || wanted.includes(id)) makeLayout(id, versions[k - 1]?.id, positions);
});
writeManifest(versions);
