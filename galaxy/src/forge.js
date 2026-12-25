// How the small network comes to be, as a timetable and as geometry. Sparks out
// of the field strike single stars, and each time the figure rebuilds itself in
// another way: a point, a line, a triangle, a body of four; it UNFOLDS into a
// flower of triangles and closes round a new middle; threads WEAVE a shell
// around that; a plane passes through and MIRRORS it; the two lattices slide
// open in facets that turn by exact angles, smaller and smaller, into the ORDER
// of the true network; its lines are laid, the rings turn in, the sun lights.
// The picture (`galaxy.forge`), the sparks, the sound and the camera all read
// this. No WebGL, nothing remembered: every moment follows from its time alone.
// Seconds from the first spark on.

import { ACROSS, ALONG, LOBE, SCORE, nodeIds, placeNodes } from './scene.js';

// The acts flow into one another: while one still settles at one side, the next
// has begun at the other. `latch` is when an act has settled, `rest` when the
// next one is in full course; between them it is quiet, not still. The only
// stop is the vacuum before the sun.
const STEPS = [
  { name: 'point', hits: [3.2, 3.2], latch: 3.2, rest: 5.6 },
  { name: 'line', hits: [5.6, 5.6], latch: 7.7, rest: 8.2 },
  { name: 'triangle', hits: [8.0, 8.0], latch: 10.1, rest: 10.6 },
  { name: 'body', hits: [10.4, 10.4], latch: 12.5, rest: 13.2 },
  // Its faces open one by one, others grow out of their edges, then all close.
  { name: 'crystal', hits: [12.6, 19.2], open: [12.6, 14.6], fold: [14.8, 19.2], close: 18.4, latch: 22.8, rest: 23.4 },
  // Threads: from the crystal outwards, from there to the stars between, then hoops around everything.
  { name: 'shell', hits: [21.4, 24.4], hoops: 25.8, turn: [28.4, 32.2], taut: [31.4, 32.2], latch: 32.4, rest: 33.2 },
  { name: 'halves', hits: [31.2, 33.0], plane: [31.0, 36.8], tear: [37.4, 39.8], snap: 40.7, latch: 41.5, rest: 42.2 },
  // Caps of the lattice, then smaller pieces, then every star by itself.
  { name: 'order', hits: [39.0, 46.4], caps: [39.0, 42.8], split: [40.4, 45.0], pieces: [44.4, 47.8], lock: [48.9, 51.8], latch: 51.8, rest: 52.6 },
  { name: 'whole', hits: [47.4, 57.9], go: [50.0, 53.4], lock: [52.6, 55.4], lines: [53.6, 57.2], latch: 61.9, rest: 62.9 },
  { name: 'sun', latch: 62.9, rest: 67.3 },
];
const [POINT, LINE, TRIANGLE, BODY, CRYSTAL, SHELL, HALVES, ORDER, WHOLE, SUN] = STEPS.keys();

export const FORGE = {
  seconds: STEPS[SUN].rest,
  steps: STEPS,
  thread: { from: 38.8, snap: STEPS[HALVES].snap }, // the last one between the halves: stretches, holds, breaks
  ring1: [57.0, 60.2], // neuron by neuron, the second while the first still fills
  ring2: [58.6, 61.5],
  sun: STEPS[SUN].latch,
  back: [62.9, 64.3], // the light runs back through everything, from the sun to the first star
  flower: [-0.785, 0.423, -0.453], // the direction from which the unfolded one is seen from the front
  front: 5, // scene units a second: the shock of a hit along the threads
};

const LOOK = {
  middle: [3.6, LOBE.middle[1], LOBE.middle[2]], // around that of the whole network, so that nothing tells before the time what comes at its right
  edge: 1.1, // of the first bodies
  shell: 2.05, // radius
  against: Math.PI / 5, // by which the inner body is turned
  flight: 2.1, // seconds for a star that comes to be, from where it was struck to its place
  opens: 2.2, // for one of the first faces
  folds: 1.7, // for each of the others
  closes: [0.45, 2.6], // from one ring of faces to the next; for each
  spoke: 1.1, // seconds a thread travels
  rib: 1.2,
  hoop: 0.3, // from star to star
  under: 0.07, // of its length: how far a woven thread hangs over or under until all pull taut
  recoil: 0.07, // by which both halves spring back as the last thread breaks
  cap: { out: 1.1, seconds: 2.4, turn: (2 * Math.PI) / 5 },
  piece: { ring: 0.32, out: 1.0, seconds: 2.0, turn: Math.PI / 3 },
  behind: 0.5, // seconds: the second half follows the first
  lasting: 0.25, // part of the lattice's threads that hold on for a while within the clusters
  settle: 2.6, // seconds of a star's last way, at most
  over: [0.012, 0.16], // how far a facet turns too far, and seconds until it holds
  link: 0.9, // seconds a link of the network needs
  rain: [0.5, 2.4], // sparks a second that bring no star, at first and in the end
  line: 1, // seconds a line needs to its product, as in galaxy.js
  dial: 48, // degrees the rings turn while they fill
};

/** So many struck threads can shine at a time. */
export const STRUCK = 8;

/** A thread inside a body is finer. As a kind of thread in galaxy.js. */
const FINE = 0.3;

const clamp01 = (x) => Math.min(1, Math.max(0, x));
const mix = (a, b, k) => a + (b - a) * k;
const smoothstep = (a, b, x) => {
  const t = clamp01((x - a) / (b - a));
  return t * t * (3 - 2 * t);
};

function hash(a, b) {
  let x = Math.imul(a + 0x9e3779b9, 0x85ebca6b) ^ Math.imul(b + 0x3c6ef372, 0xc2b2ae35);
  x = Math.imul(x ^ (x >>> 15), 0x2c1b3c6d);
  x = Math.imul(x ^ (x >>> 12), 0x297a2d39);
  return ((x ^ (x >>> 15)) >>> 0) / 4294967296;
}

/** Number k of n in a stretch that starts slowly and gathers speed. */
const gathering = ([from, to], k, n) => mix(from, to, n > 1 ? (k / (n - 1)) ** 0.75 : 0);

/** 0..1 on a way from..to: slow to leave, slow to arrive. */
const ease = (time, from, to) => {
  const t = clamp01((time - from) / (to - from));
  return t * t * t * (t * (6 * t - 15) + 10);
};

/** The same for a facet: at the end it clicks. */
const click = (time, from, to) => ease(time, from, to) + (time > to ? LOOK.over[0] * smoothstep(0, 0.05, time - to) * Math.exp(-(time - to) / (LOOK.over[1] / 3)) * (1 - smoothstep(2 * LOOK.over[1], 3 * LOOK.over[1], time - to)) : 0);

/** All latches: { time, size 0..1, name }. */
export const latches = () => STEPS.map(({ latch, name }, i) => ({ time: latch, size: ((i + 1) / STEPS.length) ** 1.6, name }));

/** When it is quiet, one for each latch; nothing moves at all only in that of `whole`. */
export const rests = () => STEPS.map(({ latch, rest, name }) => ({ from: name === 'sun' ? FORGE.back[1] : latch, to: rest, name }));

// ---- Geometry ----

const add = (a, b, k = 1) => [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]];
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const length = (a) => Math.hypot(a[0], a[1], a[2]);
const unit = (a) => a.map((x) => x / length(a));
const apart = (a, b) => length(sub(a, b));
const between = (a, b, k) => [0, 1, 2].map((i) => a[i] + (b[i] - a[i]) * k);

/** p turned by `angle` around the axis `u` through c. */
function turned(p, c, u, angle) {
  const d = sub(p, c);
  const cos = Math.cos(angle);
  const across = cross(u, d);
  const along = dot(u, d) * (1 - cos);
  const sin = Math.sin(angle);
  return [0, 1, 2].map((k) => c[k] + d[k] * cos + across[k] * sin + u[k] * along);
}

const PHI = (1 + Math.sqrt(5)) / 2;
const FOLD = Math.acos(Math.sqrt(5) / 3); // between flat and closed, at each edge of the body of twelve
const STEEP = Math.PI - Math.acos(1 / 3); // the same for the body of four
const RADIUS = Math.sin((2 * Math.PI) / 5); // of the body of twelve, for an edge of 1

/** The twelve directions, seen from the middle of White's half: x, along it, across. */
const TWELVE = [];
for (const a of [-1, 1]) for (const b of [-PHI, PHI]) TWELVE.push([0, a, b], [a, b, 0], [b, 0, a]);
const DIRECTIONS = TWELVE.map((v) => {
  const [x, along, across] = unit(v);
  return [x, along * ALONG[1] + across * ACROSS[1], along * ALONG[2] + across * ACROSS[2]];
});
const EDGES = [];
for (let i = 0; i < 12; i++) for (let j = i + 1; j < 12; j++) if (apart(DIRECTIONS[i], DIRECTIONS[j]) < 1.1) EDGES.push([i, j]);
const joined = (i, j) => EDGES.some(([a, b]) => (a === i && b === j) || (a === j && b === i));
const FACES = [];
for (let i = 0; i < 12; i++) for (let j = i + 1; j < 12; j++) for (let k = j + 1; k < 12; k++) if (joined(i, j) && joined(j, k) && joined(i, k)) FACES.push([i, j, k]);

const A = add(LOOK.middle, ACROSS, LOBE.apart); // here it begins: the middle of White's half; Black's is its mirror image
export const HEART = A;
const mirrored = (p) => add(p, ACROSS, -2 * dot(sub(p, LOOK.middle), ACROSS));

/** The one that shows the most to the front, and all twelve in rows from there, each row in the order of the clock. */
const TOP = DIRECTIONS.reduce((best, d, i) => (dot(d, FORGE.flower) > dot(DIRECTIONS[best], FORGE.flower) ? i : best), 0);
const ROWS = (() => {
  const axis = DIRECTIONS[TOP];
  const u = unit(sub(DIRECTIONS[EDGES.find((e) => e.includes(TOP)).find((v) => v !== TOP)], axis));
  const v = cross(axis, u);
  const clock = (d) => Math.atan2(dot(d, v), dot(d, u));
  const row = (d) => Math.round((1 - dot(d, axis)) * 2.2);
  return DIRECTIONS.map((d, i) => [row(d) * 10 + clock(d), i]).sort((a, b) => a[0] - b[0]).map(([, i]) => i);
})();

/** Where the 54 stars of a body stand around A: 12 corners, 30 between them, 12 inside, turned. */
const BODY_PLACES = [
  ...DIRECTIONS.map((d) => add(A, d, LOOK.shell)),
  ...EDGES.map(([i, j]) => add(A, unit(add(DIRECTIONS[i], DIRECTIONS[j])), LOOK.shell)),
  ...DIRECTIONS.map((d) => turned(add(A, d, RADIUS * LOOK.edge), A, DIRECTIONS[TOP], LOOK.against)),
];
const BETWEEN = 12;
const INSIDE = 42;

/** The six hoops around the body: each a list of ten of the stars between the corners, straight on at every one. */
const HOOPS = (() => {
  const at = BODY_PLACES.slice(BETWEEN, INSIDE);
  const next = at.map((p) => at.flatMap((q, j) => (p !== q && apart(p, q) < 0.63 * LOOK.shell ? [j] : [])));
  const seen = new Set();
  const hoops = [];
  const key = (a, b) => Math.min(a, b) * 30 + Math.max(a, b);
  for (let a = 0; a < 30; a++) {
    for (const b of next[a]) {
      if (seen.has(key(a, b))) continue;
      const hoop = [a, b];
      seen.add(key(a, b));
      while (hoop.length < 10) {
        const [p, q] = hoop.slice(-2);
        const n = next[q].reduce((best, c) => (c !== p && dot(unit(sub(at[c], at[q])), unit(sub(at[q], at[p]))) > dot(unit(sub(at[best], at[q])), unit(sub(at[q], at[p]))) ? c : best), next[q].find((c) => c !== p));
        seen.add(key(q, n));
        hoop.push(n);
      }
      seen.add(key(hoop[9], hoop[0]));
      hoops.push(hoop.map((i) => BETWEEN + i));
    }
  }
  return hoops;
})();

/** Pairs each of `from` with one of `to`, the nearest pairs first. Returns the index in `to` for each. */
function match(from, to, cost) {
  const all = [];
  from.forEach((a, i) => to.forEach((b, j) => all.push([cost(a, b, j), i, j])));
  all.sort((x, y) => x[0] - y[0]);
  const result = new Array(from.length).fill(-1);
  const taken = new Set();
  for (const [, i, j] of all) {
    if (result[i] >= 0 || taken.has(j)) continue;
    result[i] = j;
    taken.add(j);
  }
  return result;
}

/**
 * The forge for a network of `shape`. `middle` and `last`: { layout, links } of
 * a snapshot from the midst of training and of the last one; `nodes`: values of
 * the last one's signal, the strongest stars come first. Stars are given as
 * node numbers of the network everywhere.
 */
export function makeForge({ shape, middle, last, nodes }) {
  const { hidden } = shape;
  const id = nodeIds(shape);
  const stars = 2 * hidden;
  const everything = placeNodes(shape, last.layout).position;
  const home = (positions, s, shift = 0) => [0, 1, 2].map((k) => positions[3 * (id.star + s) + k] + (k ? 0 : shift));
  const midway = placeNodes(shape, middle.layout).position;
  const orderly = Array.from({ length: stars }, (_, s) => home(midway, s, LOOK.middle[0] - LOBE.middle[0]));
  const final = Array.from({ length: stars }, (_, s) => home(everything, s));

  // Every star has a list of ways, the later ones cover the earlier: [from, (time) => place].
  const ways = Array.from({ length: stars }, () => []);
  const lives = Array.from({ length: stars }, () => []); // [from, to] it is there
  const go = (s, from, way) => ways[s].push([from, way]);
  const stay = (s, from, place) => go(s, from, () => place);
  const fly = (s, from, to, a, b) => go(s, from, (time) => between(a, b, ease(time, from, to)));
  // As the last thread between them breaks, both halves spring back by a hair.
  const recoil = (time) => {
    const since = time - STEPS[HALVES].snap;
    return since <= 0 || since > 2 ? 0 : LOOK.recoil * smoothstep(0, 0.14, since) * (1 - smoothstep(0.14, 2, since));
  };
  const placeAt = (s, time) => {
    const list = ways[s];
    let i = list.length - 1;
    while (i > 0 && time < list[i][0]) i--;
    const place = i < 0 ? A : list[i][1](time);
    const back = recoil(time);
    return back ? add(place, ACROSS, s < hidden ? back : -back) : place;
  };
  const settled = (s) => placeAt(s, 1e9);

  const strikes = []; // { time, star, child, strong, link: null or { a, b, at 0..1 } }
  const strands = []; // { a, b, born, gone, seconds it travels, fine, bow, taut, torn; cut: another takes its place at once; quiet: one of many }
  const locks = []; // { time, star, step }
  const turns = []; // { time, size }
  const woven = []; // { time, star }
  const strike = (time, star, child = -1, strong = 0.6, link = null) => strikes.push({ time, star, child, strong, link });
  const thread = (a, b, born, more = {}) => {
    const strand = { a, b, born, gone: 1e9, seconds: 0.001, fine: 0, bow: 0, taut: -1, torn: false, cut: false, quiet: false, ...more };
    strands.push(strand);
    return strand;
  };
  const lay = (a, b, born, seconds, more) => {
    woven.push({ time: born + seconds, star: b });
    return thread(a, b, born, { seconds, ...more });
  };

  // The hue of each star before it has its own: 0 teal, 0.5 cyan, 1 blue, 2 violet. What is
  // inside goes violet, and with the mirror one half towards blue, the other towards teal.
  const tones = new Float32Array(stars).fill(0.42);
  const deep = new Uint8Array(stars); // belongs to the inner body
  const minor = new Uint8Array(stars); // small until it has its own place
  const hueOf = (s, time) => {
    const parted = smoothstep(STEPS[HALVES].plane[0], STEPS[HALVES].plane[1], time);
    const half = mix(0.42, tones[s], parted);
    return deep[s] ? mix(half, 1.9 + 0.3 * (half - 0.42), smoothstep(STEPS[SHELL].hits[1], STEPS[SHELL].turn[1], time)) : half;
  };

  // ---- Who is who: near where each will stand at the end, rather the strong ones ----

  const strength = (i) => (nodes ? nodes[id.star + i] + nodes[id.star + hidden + i] : 0);
  const wide = BODY_PLACES.map((p) => add(A, sub(p, A), 1.6));
  const body = match(wide, orderly.slice(0, hidden), (a, b, i) => apart(a, b) - 0.7 * Math.min(1.5, strength(i)));
  const inBody = new Set(body);
  const spare = Array.from({ length: hidden }, (_, i) => i).filter((i) => !inBody.has(i)); // these help out before their time
  const inside = (v) => body[INSIDE + v];

  // When each star clicks into its place in the last snapshot.
  const arrivals = new Float64Array(stars);
  Array.from({ length: stars }, (_, s) => s)
    .sort((a, b) => final[a][0] + 0.6 * hash(a, 9) - final[b][0] - 0.6 * hash(b, 9))
    .forEach((s, k) => (arrivals[s] = mix(...STEPS[WHOLE].lock, k / (stars - 1))));

  // ---- Point, line, triangle, body of four, and how it unfolds ----

  {
    const { open, fold, close, latch } = STEPS[CRYSTAL];
    const V = DIRECTIONS.map((d) => add(A, d, RADIUS * LOOK.edge));
    const facing = (f) => dot(unit(f.reduce((sum, v) => add(sum, DIRECTIONS[v]), [0, 0, 0])), FORGE.flower);
    const root = FACES.reduce((best, f) => (facing(f) > facing(best) ? f : best)).toSorted((a, b) => V[a][0] - V[b][0]);
    const same = (f, g) => f.filter((v) => g.includes(v));
    const key = (f) => f.toSorted((a, b) => a - b).join();

    // The faces as a tree: each hangs on an edge of its parent.
    const used = new Set(root);
    const faces = [{ corners: root, stars: root.map(inside), level: 0, parent: null }];
    const seen = new Set([key(root)]);
    for (let i = 0; i < faces.length; i++) {
      const face = faces[i];
      for (const f of FACES) {
        const hinge = same(f, face.corners);
        if (hinge.length !== 2 || seen.has(key(f))) continue;
        seen.add(key(f));
        const tip = f.find((v) => !hinge.includes(v));
        const star = used.has(tip) ? spare.shift() : inside(tip);
        const extra = used.has(tip);
        used.add(tip);
        const hingeStars = hinge.map((v) => face.stars[face.corners.indexOf(v)]);
        // The turn that lays it into the plane of its parent.
        const axis = unit(sub(V[hinge[1]], V[hinge[0]]));
        const normal = unit(cross(sub(V[face.corners[1]], V[face.corners[0]]), sub(V[face.corners[2]], V[face.corners[0]])));
        const off = (angle) => Math.abs(dot(sub(turned(V[tip], V[hinge[0]], axis, angle), V[hinge[0]]), normal));
        const sign = off(FOLD) < off(-FOLD) ? 1 : -1;
        faces.push({ corners: [...hinge, tip], stars: [...hingeStars, star], level: face.level + 1, parent: face, tip, star, extra, on: hinge, hinge: V[hinge[0]], axis, sign });
      }
    }

    const [first] = faces;
    const others = faces.slice(1);
    let opened = 0;
    let folded = 0;
    const [gap, long] = LOOK.closes;
    for (const face of others) {
      const shut = close + gap * (face.level - 1);
      if (face.level === 1) {
        const from = mix(...open, opened / 2);
        opened++;
        face.from = from;
        face.angle = (time) => FOLD - STEEP + STEEP * click(time, from, from + LOOK.opens) - FOLD * click(time, shut, shut + long);
        face.grown = () => 1;
        turns.push({ time: from + LOOK.opens, size: 0.35 });
      } else {
        // Not before the edge it grows out of is there.
        const from = Math.max(gathering(fold, folded, 16), face.parent.level > 1 ? face.parent.from + 0.62 * LOOK.folds : 0);
        folded++;
        face.from = from;
        face.angle = (time) => FOLD - 2 * (1 - click(time, from, from + LOOK.folds)) - FOLD * click(time, shut, shut + long);
        face.grown = (time) => ease(time, from - 0.1, from + 0.62 * LOOK.folds);
        turns.push({ time: from + LOOK.folds, size: 0.2 });
      }
    }
    for (let level = 1; level <= 5; level++) turns.push({ time: close + gap * (level - 1) + long, size: 0.3 + 0.08 * level });
    const swung = (face, p, time) => (face.parent ? swung(face.parent, turned(p, face.hinge, face.axis, face.sign * face.angle(time)), time) : p);

    first.stars.forEach((s, i) => {
      if (i) return;
      stay(s, 0, V[first.corners[i]]);
      lives[s].push([STEPS[i].latch, 1e9]);
      strike(STEPS[i].latch, s, -1, 1);
    });
    // The second comes out of the first; each of the next two is born on a
    // thread, opens it, and that is laid anew behind it.
    const [one, two, three] = first.stars;
    const at = first.corners.map((v) => V[v]);
    const [apex] = others;
    const comes = (s, time, from, to, link) => {
      fly(s, time, time + LOOK.flight, from, to);
      lives[s].push([time, 1e9]);
      strike(time, link ? -1 : one, s, 1, link);
    };
    const [t2, t3, t4] = [LINE, TRIANGLE, BODY].map((i) => STEPS[i].hits[0]);
    comes(two, t2, at[0], at[1], null);
    thread(one, two, t2, { gone: t3, cut: true });
    comes(three, t3, between(at[0], at[1], 0.5), at[2], { a: one, b: two, at: 0.5 });
    lay(one, two, t3 + 0.9, 1.1, { gone: latch, cut: true });
    const [p, q] = apex.stars; // the edge it hangs on
    const left = first.stars.find((s) => s !== p && s !== q);
    const place = (s) => at[first.stars.indexOf(s)];
    comes(apex.star, t4, between(place(p), place(q), 0.5), swung(apex, V[apex.tip], 0), { a: p, b: q, at: 0.5 });
    // The threads of the third, and what the fourth opens and lays anew.
    const parts = (a, b) => (a === p && b === q) || (a === q && b === p);
    for (const s of [one, two]) thread(s, three, t3, { gone: parts(s, three) ? t4 : latch, cut: true });
    if (parts(one, two)) strands.at(-3).gone = t4;
    lay(p, q, t4 + 0.8, 1.0, { gone: latch, cut: true });
    for (const s of [p, q]) thread(s, apex.star, t4, { gone: latch, cut: true });
    lay(apex.star, left, t4 + 1.0, 1.1, { gone: others[1].from + 0.6 });
    for (const face of others) {
      const { star, tip, from } = face;
      const onEdge = between(V[face.on[0]], V[face.on[1]], 0.5);
      go(star, face === apex ? open[0] : 0, (time) => swung(face, between(onEdge, V[tip], face.grown(time)), time));
      if (face === apex) {
        strike(STEPS[CRYSTAL].hits[0], star, -1, 0.8);
        continue;
      }
      lives[star].push([from, face.extra ? latch : 1e9]);
      // Its cause: a spark on the edge it hangs on.
      const [a, b] = face.stars;
      if (face.level === 1) strike(from, apex.star, star, 0.8);
      else strike(from, -1, star, 0.8, { a, b, at: 0.5 });
      for (const s of [a, b]) thread(s, star, from, { gone: latch, cut: true });
      locks.push({ time: from + (face.level === 1 ? LOOK.opens : LOOK.folds), star, step: CRYSTAL });
    }
    for (const [i, j] of EDGES) thread(inside(i), inside(j), latch, { gone: STEPS[SHELL].latch, cut: true });
    // From now on they simply stand there.
    for (let v = 0; v < 12; v++) stay(inside(v), latch + 3 * LOOK.over[1], V[v]);
  }

  // ---- The shell is woven ----

  const inner = []; // threads of a body, for what comes: [place, place, fine]
  const outer = [];
  {
    const { hits, hoops, turn, taut, latch } = STEPS[SHELL];
    const lands = new Map();
    const light = (place, time) => {
      const s = body[place];
      if (lands.has(place) && lands.get(place) <= time) return;
      lands.set(place, time);
      lives[s] = [...lives[s].filter(([, to]) => to < 1e9), [time, 1e9]];
    };
    for (let place = 0; place < INSIDE; place++) stay(body[place], 0, BODY_PLACES[place]);
    ROWS.forEach((v, k) => {
      const time = mix(...hits, k / 11);
      strike(time, inside(v), body[v], 0.8);
      const spoke = lay(inside(v), body[v], time, LOOK.spoke, { gone: latch, cut: true });
      light(v, spoke.born + LOOK.spoke);
      inner.push([v, INSIDE + v]);
    });
    // Each corner opens to its five stars, one corner after the other.
    ROWS.forEach((v, row) => {
      const own = EDGES.flatMap((e, i) => (e.includes(v) ? [i] : []));
      const axis = DIRECTIONS[v];
      const u = unit(cross(axis, Math.abs(axis[1]) > 0.9 ? [1, 0, 0] : [0, 1, 0]));
      const w = cross(axis, u);
      const clock = (i) => Math.atan2(dot(sub(BODY_PLACES[BETWEEN + i], A), w), dot(sub(BODY_PLACES[BETWEEN + i], A), u));
      own.toSorted((a, b) => clock(a) - clock(b)).forEach((i, k) => {
        const time = lands.get(v) + 0.1 + 0.06 * k;
        outer.push([v, BETWEEN + i, lay(body[v], body[BETWEEN + i], time, LOOK.rib, { bow: LOOK.under * (k % 2 ? 1 : -1), taut: mix(...taut, row / 11) })]);
        light(BETWEEN + i, time + LOOK.rib);
      });
    });
    // Six shuttles, over and under each other.
    HOOPS.forEach((hoop, h) => {
      const start = hoop.reduce((best, p, i) => (lands.get(p) < lands.get(hoop[best]) ? i : best), 0);
      const way = h % 2 ? 1 : 9;
      const begin = hoops + 0.65 * h;
      for (let i = 0; i < 10; i++) {
        const a = hoop[(start + way * i) % 10];
        const b = hoop[(start + way * (i + 1)) % 10];
        outer.push([a, b, lay(body[a], body[b], begin + LOOK.hoop * i, LOOK.hoop, { bow: LOOK.under * ((i + h) % 2 ? 1 : -1), taut: begin + 10 * LOOK.hoop + 0.1 })]);
      }
    });
    // What is inside turns against it.
    for (let v = 0; v < 12; v++) {
      const s = inside(v);
      const from = settled(s);
      go(s, turn[0], (time) => turned(from, A, DIRECTIONS[TOP], LOOK.against * click(time, ...turn)));
    }
    turns.push({ time: turn[1], size: 0.7 });
    for (const [i, j] of EDGES) inner.push([INSIDE + i, INSIDE + j]);
    for (const pair of inner) pair.push(thread(body[pair[0]], body[pair[1]], latch, { fine: FINE }));
  }
  const lattice = [...outer, ...inner]; // [place, place, thread]

  // ---- A plane passes through it: every star it meets splits into itself and its image ----

  const plane = (time) => {
    const [from, to] = STEPS[HALVES].plane;
    return mix(LOOK.shell + 0.35, -LOBE.apart, smoothstep(from, to, time));
  };
  const tears = [];
  const images = []; // the threads of the image, in the order of `lattice`
  {
    const { hits, plane: passes, tear, snap } = STEPS[HALVES];
    const [from, to] = passes;
    const height = BODY_PLACES.map((p) => dot(sub(p, A), ACROSS));
    const meets = height.map((a) => {
      let [early, late] = passes;
      for (let i = 0; i < 40; i++) {
        const time = (early + late) / 2;
        if (plane(time) > a) early = time;
        else late = time;
      }
      return late;
    });
    const foremost = height.map((a, i) => [a, i]).sort((a, b) => b[0] - a[0]);
    foremost.slice(0, 3).forEach(([, i], k) => strike(mix(...hits, k / 2), body[i], -1, 0.9));
    const twins = BODY_PLACES.map((p, i) => {
      const s = body[i];
      const twin = s + hidden;
      go(twin, 0, (time) => add(p, ACROSS, 2 * Math.min(0, plane(time) - height[i])));
      lives[twin].push([meets[i], 1e9]);
      locks.push({ time: meets[i], star: twin, step: HALVES });
      return { i, thread: thread(s, twin, meets[i], { torn: true, fine: 0 }), off: length(cross(sub(p, A), ACROSS)) };
    });
    // Between the twins they tear, from the outside in, one last.
    twins.sort((a, b) => b.off - a.off || a.i - b.i);
    twins.forEach(({ thread: t }, k) => (t.gone = k === twins.length - 1 ? snap : Math.max(gathering(tear, k, twins.length - 1), t.born + 1)));
    tears.push(...twins.map(({ thread: t }) => t.gone).sort((a, b) => a - b));
    for (const [i, j, own] of lattice) images.push(thread(body[i] + hidden, body[j] + hidden, Math.max(meets[i], meets[j]), { fine: own.fine }));
    // The frame of the plane.
    const frame = spare.slice(-6);
    frame.forEach((s, k) => {
      const angle = (Math.PI * k) / 3;
      const corner = add(add(A, [1, 0, 0], 2.85 * Math.cos(angle)), ALONG, 2.85 * Math.sin(angle));
      go(s, 0, (time) => add(corner, ACROSS, plane(time)));
      lives[s].push([from - 0.9, to + 0.5]);
      thread(s, frame[(k + 1) % 6], from - 0.9 + 0.12 * k, { seconds: 0.7, gone: to - 0.2 });
      if (k < 3) thread(s, frame[k + 3], from - 0.4, { seconds: 1, fine: FINE, gone: to - 0.2 });
    });
    turns.push({ time: to, size: 0.8 });
    BODY_PLACES.forEach((p, i) => stay(body[i] + hidden, to, mirrored(p)));
  }

  // ---- The lattice slides open: caps, smaller pieces, single stars ----

  {
    const { caps, split, pieces, lock: arrive } = STEPS[ORDER];
    const { cap: C, piece: P } = LOOK;
    // Twelve caps: a corner, the five stars around it, the one inside. Those
    // between two corners belong to both, so each splits in two.
    const doubled = EDGES.map((_, i) => BETWEEN + i);
    const free = Array.from({ length: hidden }, (_, i) => i).filter((i) => !inBody.has(i));
    const extra = match(doubled.map((place) => wide[place]), free.map((i) => orderly[i]), apart).map((i) => free[i]);
    const group = [...body, ...extra];
    const inGroup = new Set(group);
    const placeIn = [...BODY_PLACES, ...doubled.map((place) => BODY_PLACES[place])];
    const capOf = placeIn.map((_, k) => (k < BETWEEN ? k : k < INSIDE ? EDGES[k - BETWEEN][0] : k < body.length ? k - INSIDE : EDGES[k - body.length][1]));
    const ofCap = (place, v) => (capOf[place] === v ? place : place - BETWEEN + body.length); // the one of the two that goes with v
    const struck = DIRECTIONS.map((d, v) => [dot(d, ACROSS), v]).sort((a, b) => b[0] - a[0]).map(([, v]) => v);
    const slides = [];
    struck.forEach((v, k) => (slides[v] = mix(...caps, k / 11)));
    struck.forEach((v, k) => {
      strike(slides[v], body[v] + (k % 2 ? hidden : 0), -1, 0.8);
    });
    for (const [side, late] of [[0, 0], [1, LOOK.behind]]) for (let v = 0; v < 12; v++) turns.push({ time: slides[v] + C.seconds + late, size: 0.45 });

    // The stars to come: each splits off from the one that will stand nearest to it.
    const members = group.map(() => []);
    for (let i = 0; i < hidden; i++) {
      if (inGroup.has(i)) continue;
      let best = 0;
      for (let k = 1; k < group.length; k++) if (apart(orderly[i], orderly[group[k]]) < apart(orderly[i], orderly[group[best]])) best = k;
      members[best].push(i);
    }
    // Everything for the first half; the second is its image, a little later.
    const both = (s, from, way) => {
      go(s, from, way);
      go(s + hidden, from + LOOK.behind, (time) => mirrored(way(time - LOOK.behind)));
    };
    const pair = (a, b, born, more) => {
      const late = LOOK.behind;
      return [thread(a, b, born, more), thread(a + hidden, b + hidden, born + late, { ...more, gone: (more.gone ?? 1e9) + late })];
    };
    extra.forEach((s, i) => {
      const from = Math.min(...EDGES[i].map((v) => slides[v]));
      stay(s, from - 0.01, BODY_PLACES[doubled[i]]);
      stay(s + hidden, from - 0.01, mirrored(BODY_PLACES[doubled[i]]));
      lives[s].push([from, 1e9]);
      lives[s + hidden].push([from + LOOK.behind, 1e9]);
    });
    const order = group.map((_, place) => place).sort((a, b) => struck.indexOf(capOf[a]) - struck.indexOf(capOf[b]) || a - b);
    // One spark opens a small piece, or the light of the last one does: its stars split off one after another.
    const comes = new Map();
    order.forEach((place, k) => {
      const v = capOf[place];
      const time = Math.max(mix(...split, (k + 0.7 * hash(k, 31)) / order.length), slides[v] + 0.8);
      const list = members[place];
      list.forEach((s, i) => comes.set(s, time + 0.15 + Math.min(0.35, 2.2 / list.length) * (i + 0.6 * hash(s, 3))));
      if (k % 2) return;
      const side = hash(k, 32) < 0.5 ? 0 : hidden;
      const late = side ? LOOK.behind : 0;
      const s = group[place] + side;
      if (k % 4 && place >= BETWEEN) strike(time + late, -1, -1, 0.45, { a: s, b: group[v] + side, at: mix(0.35, 0.65, hash(k, 33)) });
      else strike(time + late, s, -1, 0.45);
    });
    const moves = new Array(group.length); // when each small piece goes
    order.forEach((place, k) => {
      const ready = members[place].length ? Math.max(...members[place].map((s) => comes.get(s))) + 0.05 + P.out : 0;
      moves[place] = Math.max(mix(...pieces, k / (order.length - 1)), ready, slides[capOf[place]] + C.seconds + 0.1);
    });
    const held = []; // threads of the small pieces: [star, star, thread, its image]
    const after = group.map(() => null);
    group.forEach((s, place) => {
      const v = capOf[place];
      const axis = DIRECTIONS[v];
      const start = placeIn[place];
      const slide = (p) => (time) => {
        const k = click(time, slides[v], slides[v] + C.seconds);
        return add(turned(p, A, axis, C.turn * k), axis, C.out * k);
      };
      both(s, slides[v], slide(start));
      const middleOf = slide(start)(1e9);
      const own = members[place];
      const goal = [s, ...own].reduce((sum, m) => add(sum, orderly[m], 1 / (own.length + 1)), [0, 0, 0]);
      const out = unit(sub(middleOf, A));
      const u = unit(cross(out, Math.abs(out[1]) > 0.9 ? [1, 0, 0] : [0, 1, 0]));
      const w = cross(out, u);
      const from = moves[place];
      const piece = (offset) => (time) => {
        const k = click(time, from, from + P.seconds);
        return add(between(middleOf, goal, k), turned(offset, [0, 0, 0], out, P.turn * k));
      };
      both(s, from, piece([0, 0, 0]));
      for (const late of [0, LOOK.behind]) turns.push({ time: from + P.seconds + late, size: 0.18 });
      after[place] = from + P.seconds;
      const offsets = [];
      own.forEach((m, k) => {
        minor[m] = minor[m + hidden] = 1;
        // In rings of six, twelve, eighteen around it.
        let ring = 1;
        let i = k;
        while (i >= 6 * ring) i -= 6 * ring++;
        const inRing = Math.min(6 * ring, own.length - 3 * ring * (ring - 1));
        const angle = (2 * Math.PI * i) / inRing;
        const offset = add([0, 0, 0].map((_, q) => u[q] * Math.cos(angle)), w, Math.sin(angle)).map((x) => x * P.ring * ring);
        const time = comes.get(m);
        // Every other one is born on a thread of its piece, the others out of the star itself.
        const on = k % 2 && comes.get(own[k - 1]) + P.out < time ? own[k - 1] : -1;
        const begin = on < 0 ? [0, 0, 0] : offsets[k - 1].map((x) => 0.5 * x);
        const slidden = slide(start);
        offsets.push(offset);
        both(m, time, (t) => add(slidden(t), between(begin, offset, ease(t, time, time + P.out))));
        both(m, from, piece(offset));
        for (const [q, late] of [[0, 0], [hidden, LOOK.behind]]) {
          lives[m + q].push([time + late, 1e9]);
          locks.push({ time: time + late + P.out, star: m + q, step: ORDER });
        }
        held.push([s, m, ...pair(s, m, time, { fine: FINE })]);
        if (inRing > 2 || i > 0) {
          const before = own[k - i + ((i + 1) % inRing)];
          if (before !== undefined && before !== m) held.push([m, before, ...pair(m, before, Math.max(time, comes.get(before)) + 0.6 * P.out, { seconds: 0.6 })]);
        }
      });
    });
    // The threads of a cap go with it, all others let go. Some hold on longer, straight across the new order.
    lattice.forEach(([i, j, own], k) => {
      const ends = [i, j].map((place) => (place < BETWEEN ? place : place < INSIDE ? null : place - INSIDE));
      let v = ends.find((c) => c !== null);
      if (v === undefined) v = EDGES[i - BETWEEN].find((c) => EDGES[j - BETWEEN].includes(c));
      const whole = i < INSIDE || j < INSIDE; // not between two of those inside
      own.gone = whole ? slides[v] : Math.min(...ends.map((c) => slides[c]));
      own.cut = images[k].cut = whole;
      images[k].gone = own.gone + LOOK.behind;
      if (!whole) return;
      const [a, b] = [i, j].map((place) => (place >= BETWEEN && place < INSIDE ? ofCap(place, v) : place));
      const gone = hash(i, j) < LOOK.lasting ? mix(...arrive, 0.5 + 0.5 * hash(j, i)) : Math.min(moves[a], moves[b]) + P.seconds + 0.9 * hash(j, i);
      pair(group[a], group[b], slides[v], { fine: own.fine, gone });
    });
    // At last every star goes to its own place.
    const everyone = Array.from({ length: stars }, (_, s) => s);
    everyone.sort((a, b) => orderly[a][0] + 0.6 * hash(a, 7) - orderly[b][0] - 0.6 * hash(b, 7));
    const placeOfStar = new Map(members.flatMap((list, place) => [[group[place], place], ...list.map((m) => [m, place])]));
    const locked = new Float64Array(stars);
    everyone.forEach((s, k) => {
      const done = after[placeOfStar.get(s % hidden)] + (s < hidden ? 0 : LOOK.behind) + 3 * LOOK.over[1];
      const to = Math.max(mix(...arrive, k / (stars - 1)), done + 1.4);
      const from = Math.max(to - LOOK.settle, done);
      locked[s] = to;
      fly(s, from, to, settled(s), orderly[s]);
      locks.push({ time: to, star: s, step: ORDER });
    });
    // What held a piece together lets go as its stars click in.
    for (const [a, b, one, image] of held) {
      one.gone = Math.min(locked[a], locked[b]) - 0.4;
      image.gone = Math.min(locked[a + hidden], locked[b + hidden]) - 0.4;
    }
    // Nobody leaves for the last place before it has settled in this one.
    for (let s = 0; s < stars; s++) arrivals[s] = Math.max(arrivals[s], locked[s] + 2.2);
    layLinks(middle.links, locked);
  }

  /** The links of a snapshot, as their stars lock; they let go as the first of them locks into the next order. */
  function layLinks(links, locked) {
    const until = arrivals;
    for (let side = 0; side < 2; side++) {
      for (let i = 0; i < links.length; i += 2) {
        const a = side * hidden + links[i];
        const b = side * hidden + links[i + 1];
        thread(a, b, Math.max(locked[a], locked[b]) - 0.5, { seconds: LOOK.link, quiet: true, gone: Math.min(until[a], until[b]) - 0.8 });
      }
    }
  }

  // ---- The places of the last snapshot; the lines are laid ----

  const lit = new Float64Array(id.count).fill(-1e9);
  const own = [new Float64Array(stars).fill(1e9), arrivals]; // when a star gets its value and colour: a part, all
  {
    const { lines } = STEPS[WHOLE];
    const until = own[1];
    for (const { time, star, step } of locks) if (step === ORDER) own[0][star] = time;
    for (let s = 0; s < stars; s++) {
      fly(s, Math.max(until[s] - LOOK.settle, own[0][s] + 0.1), until[s], settled(s), final[s]);
      locks.push({ time: until[s], star: s, step: WHOLE });
    }
    for (let side = 0; side < 2; side++) {
      for (let i = 0; i < last.links.length; i += 2) {
        const a = side * hidden + last.links[i];
        const b = side * hidden + last.links[i + 1];
        thread(a, b, Math.max(until[a], until[b]) - 0.6, { seconds: LOOK.link, quiet: true });
      }
    }
    for (let s = 0; s < stars; s++) lit[id.star + s] = lives[s].at(-1)[0];
    // Strand by strand, from both halves by turns, from the top down.
    const half = hidden / 2;
    const high = Array.from({ length: half }, (_, i) => i).sort((a, b) => everything[3 * (id.product + b) + 1] - everything[3 * (id.product + a) + 1]);
    high.forEach((i, k) => {
      for (let side = 0; side < 2; side++) {
        const s = side * hidden + i;
        const turn = side ? hidden - 1 - 2 * k : 2 * k;
        lit[id.product + side * half + i] = Math.max(mix(...lines, turn / hidden), until[s] + LOOK.line, until[s + half] + LOOK.line);
        woven.push({ time: lit[id.product + side * half + i], star: s, x: everything[3 * (id.product + side * half + i)] });
      }
    });
    // Round the circle, but not like a clock.
    for (let n = id.ring1; n < id.ring2; n++) lit[n] = mix(...FORGE.ring1, clamp01((n - id.ring1 + 0.8 * (hash(n, 41) - 0.5)) / 15));
    for (let n = id.ring2; n < id.score; n++) lit[n] = mix(...FORGE.ring2, clamp01((n - id.ring2 + 1.2 * (hash(n, 41) - 0.5)) / 31));
    lit[id.score] = FORGE.sun;
  }
  for (const list of ways) list.sort((a, b) => a[0] - b[0]);

  for (let s = 0; s < stars; s++) tones[s] = s < hidden ? 0.88 : 0.08;
  for (let v = 0; v < 12; v++) deep[inside(v)] = deep[inside(v) + hidden] = 1;

  // ---- The rain: sparks that bring no star, half of them on threads, ever more ----

  {
    const [from, to] = [STEPS[CRYSTAL].hits[0] + 1.3, STEPS[WHOLE].hits[1]];
    const frame = STEPS[HALVES].plane;
    const { split } = STEPS[ORDER]; // there are enough others then
    let k = 0;
    for (let time = from; time < to; k++) {
      if (time > split[0] && time < split[1]) time = split[1] + 0.2;
      const whole = strands.filter(({ a, b, born, gone, seconds, torn }) => !torn && born + seconds + 0.1 < time && gone > time + 0.8 && !(time > frame[0] - 1 && time < frame[1] + 1 && (a % hidden) === (b % hidden)));
      const there = whole.filter(({ a, b }) => inBody.has(a % hidden) || inBody.has(b % hidden));
      const list = there.length ? there : whole;
      const { a, b } = list[Math.floor(hash(k, 21) * list.length)];
      if (hash(k, 22) < 0.55) strike(time, -1, -1, 0.6, { a, b, at: mix(0.3, 0.7, hash(k, 23)) });
      else strike(time, a, -1, 0.6);
      time += mix(0.6, 1.4, hash(k, 24)) / mix(...LOOK.rain, (time - from) / (to - from));
    }
  }
  strikes.sort((a, b) => a.time - b.time);

  // ---- The shock of a hit: it runs through the whole figure, along the threads ----

  const flares = []; // [time, star, size, kind]: 0 burns, 1 is the soft glow of one that settles
  const fronts = []; // [time, star, power]
  const struck = []; // on threads that stay whole: { time, a, b, at }
  for (const { time, star, child, strong, link } of strikes) {
    const main = strong > 0.5;
    const near = new Map();
    for (const { a, b, born, gone, seconds } of strands) {
      if (born + seconds > time + 0.01 || gone < time + 0.05) continue;
      (near.get(a) ?? near.set(a, []).get(a)).push(b);
      (near.get(b) ?? near.set(b, []).get(b)).push(a);
    }
    // It begins at a star; at one just born on a thread; or on a thread, and goes to both its ends.
    let begin = [[0, star >= 0 ? star : child]];
    if (star < 0 && child < 0) {
      const { a, b, at } = link;
      const long = apart(placeAt(a, time), placeAt(b, time));
      begin = [[at * long, a], [(1 - at) * long, b]];
      struck.push({ time, a, b, at });
    } else {
      flares.push([time, begin[0][1], main ? 1.1 : 0.7, 0]);
      fronts.push([time, begin[0][1], main ? 1 : 0.6]);
      if (star >= 0 && child >= 0) flares.push([time + 0.05, child, 0.6, 0]);
    }
    // Many at once, or everything close together: only to the next stars.
    const far = !main ? 1 : time < STEPS[ORDER].lock[0] ? 12 : 2;
    const reached = new Map(begin.map(([way, s]) => [s, way]));
    const queue = begin.map(([way, s]) => [way, s, 0]);
    while (queue.length) {
      queue.sort((a, b) => a[0] - b[0]);
      const [way, s, hops] = queue.shift();
      if (way > reached.get(s) || hops >= far) continue;
      for (const n of near.get(s) ?? []) {
        const there = way + apart(placeAt(s, time), placeAt(n, time));
        if (there >= (reached.get(n) ?? 1e9)) continue;
        reached.set(n, there);
        queue.push([there, n, hops + 1]);
      }
    }
    for (const [s, way] of reached) {
      if (!way) continue;
      const power = (main ? 0.85 : 0.4) * Math.exp(-way / 4);
      flares.push([time + way / FORGE.front, s, 0.5 * power, 0]);
      fronts.push([time + way / FORGE.front, s, power]);
    }
  }
  for (const { time, star, step } of locks) flares.push([time - 0.15, star, step < ORDER ? 0.3 : 0.12, 1]);
  for (const { time, star, x } of woven) if (x === undefined) flares.push([time, star, 0.5, 0]);
  flares.sort((a, b) => a[0] - b[0]);
  fronts.sort((a, b) => a[0] - b[0]);
  const from = (list, time) => {
    let low = 0;
    let high = list.length;
    while (low < high) {
      const m = (low + high) >> 1;
      if (list[m][0] < time) low = m + 1;
      else high = m;
    }
    return low;
  };

  // ---- Any moment ----

  const FLARE = 1.8;
  /**
   * Fills `out` (see `room`) for `time`: for every star its place, whether it is
   * there, flare, seconds since a shock last reached it and how strong, how
   * large it is, its hue, and how much of its own value, colour and light it has instead
   * of those of the forge.
   */
  const state = (time, out) => {
    const { places, there, flash, hit, power, bulge, hue, own: mine } = out;
    strucks(time, out.struck);
    flash.fill(0);
    hit.fill(99);
    power.fill(0);
    // The first ones are large.
    const first = 1.1 * (1 - smoothstep(STEPS[BODY].hits[0], STEPS[CRYSTAL].latch, time)) + 0.35 * (1 - smoothstep(STEPS[SHELL].hits[0], STEPS[HALVES].latch, time));
    for (let s = 0; s < stars; s++) {
      places.set(placeAt(s, time), 3 * s);
      const life = lives[s].find(([start, end]) => time >= start && time < end);
      const since = life ? time - life[0] : 0;
      there[s] = life ? smoothstep(0, 0.12, since) * (1 - smoothstep(0, 0.12, time - life[1] + 0.12)) : 0;
      bulge[s] = Math.min(1.8, first + (since > 0 ? 0.6 * smoothstep(0, 0.25, since) * Math.exp(-since / 0.5) : 0));
      hue[s] = hueOf(s, time);
      mine[s] = 0.55 * smoothstep(-1.2, 0.4, time - own[0][s]) + 0.45 * smoothstep(-1.2, 0.4, time - own[1][s]);
      if (minor[s]) bulge[s] -= 0.6 * (1 - mine[s]);
    }
    for (let i = from(flares, time - FLARE); i < flares.length && flares[i][0] < time; i++) {
      const [start, s, size, kind] = flares[i];
      const since = time - start;
      if (kind) flash[s] += size * smoothstep(0, 0.25, since) * Math.exp(-Math.max(0, since - 0.25) / 0.35) * (1 - smoothstep(1.3, FLARE, since));
      else flash[s] += size * smoothstep(0, 0.05, since) * Math.exp(-Math.max(0, since - 0.05) / 0.32) * (1 - smoothstep(1.3, FLARE, since));
    }
    for (let i = from(fronts, time - FLARE); i < fronts.length && fronts[i][0] < time; i++) {
      const [start, s, size] = fronts[i];
      hit[s] = time - start;
      power[s] = size;
    }
    // A latch: everything that is there answers, for a moment.
    for (const { latch } of STEPS.slice(CRYSTAL)) {
      const since = time - latch;
      if (since <= 0 || since > 3) continue;
      const answer = 0.16 * smoothstep(0, 0.4, since) * (1 - smoothstep(0.4, 3, since));
      for (let s = 0; s < stars; s++) flash[s] += answer;
    }
  };

  /** The threads struck last, at most `STRUCK`: four numbers each, both stars, the place on it, seconds since. */
  const strucks = (time, out) => {
    out.fill(-1);
    let k = 0;
    for (const one of struck) if (time >= one.time && time < one.time + 1.6 && k < STRUCK) out.set([one.a, one.b, one.at, time - one.time], 4 * k++);
  };

  /** Room for `state`. */
  const room = () => {
    const list = () => new Float32Array(stars);
    return { places: new Float32Array(3 * stars), there: list(), flash: list(), hit: list(), power: list(), bulge: list(), hue: list(), own: list(), struck: new Float32Array(4 * STRUCK) };
  };

  /** Degrees by which the rings still have to turn: one motion that slows down. */
  const dial = (time) => -LOOK.dial * (1 - clamp01((time - FORGE.ring1[0] + 0.5) / (FORGE.ring2[1] + 0.4 - FORGE.ring1[0]))) ** 3;

  // ---- How much goes on: swells and ebbs, without a corner ----

  const BEAT = 0.1;
  const breath = (() => {
    const count = Math.ceil(FORGE.seconds / BEAT) + 1;
    const raw = new Float64Array(count);
    const at = (time, much) => {
      const i = Math.round(time / BEAT);
      if (i >= 0 && i < count) raw[i] += much / BEAT;
    };
    for (let i = 1; i < count; i++) {
      let way = 0;
      let there = 1;
      for (let s = 0; s < stars; s++) {
        if (!lives[s].some(([a, b]) => i * BEAT > a + BEAT && i * BEAT < b)) continue;
        there++;
        way += apart(placeAt(s, i * BEAT), placeAt(s, (i - 1) * BEAT));
      }
      raw[i] += way / BEAT / there ** 0.7;
    }
    for (const { time, strong } of strikes) at(time, strong > 0.5 ? 0.35 : 0.035);
    for (const { time } of woven) at(time - 0.3, time < STEPS[SHELL].latch ? 0.12 : 0.02);
    for (let n = id.ring1; n < id.score; n++) at(lit[n], 0.06);
    const wide = 1.3 / BEAT;
    const smooth = raw.map((_, i) => {
      let sum = 0;
      let all = 0;
      for (let j = Math.max(0, i - 40); j <= Math.min(count - 1, i + 40); j++) {
        const w = Math.exp(-(((i - j) / wide) ** 2) / 2);
        sum += w * raw[j];
        all += w;
      }
      return sum / all;
    });
    const most = smooth.reduce((a, b) => Math.max(a, b));
    return smooth.map((x) => 0.25 + 0.75 * (x / most) ** 0.9);
  })();
  /** 0..1: how much goes on. Never below a quarter from the first star on, but in the vacuum before the sun; the sun is 1. */
  const activity = (time) => {
    const x = Math.max(0, Math.min(breath.length - 1.001, time / BEAT));
    const i = Math.floor(x);
    const quiet = smoothstep(1, STEPS[POINT].latch + 0.5, time) * (1 - smoothstep(FORGE.ring2[1] - 0.6, FORGE.sun - 0.15, time));
    const sun = smoothstep(FORGE.sun, FORGE.sun + 0.35, time) * (1 - 0.8 * smoothstep(FORGE.sun + 0.5, FORGE.seconds, time));
    return Math.max(quiet * mix(breath[i], breath[i + 1], x - i), sun);
  };

  const sideways = (x) => Math.max(-1, Math.min(1, (x - LOOK.middle[0]) / 8));
  const placeOf = (star, time) => [...placeAt(star - id.star, time)];

  /** A place in the field the k-th spark comes from; the field may take the game nearest to it. */
  const outside = (k) => {
    const far = 70 + 70 * hash(k, 3);
    const round = 2 * Math.PI * (k * 0.618034 + 0.1 * hash(k, 4));
    return [3 + far * Math.cos(round), -0.14 * far * Math.sin(round), far * Math.sin(round)];
  };

  return {
    shape,
    /** Where a star is at any time. */
    placeOf,
    /**
     * Every spark: when it strikes, `at` which place, where it comes from, how
     * strong 0..1, and the star that comes of it (or -1). It strikes a `star`,
     * or else (star -1) a `link` { a, b, place 0..1 } between two.
     */
    hits: () =>
      strikes.map(({ time, star, child, strong, link }, k) => ({
        time,
        star: star < 0 ? -1 : id.star + star,
        link: link && { a: id.star + link.a, b: id.star + link.b, place: link.at },
        child: child < 0 ? -1 : id.star + child,
        at: link ? between(placeAt(link.a, time), placeAt(link.b, time), link.at) : placeOf(id.star + star, time),
        from: outside(k),
        strong,
      })),
    /** Every star, and at the end every neuron, that clicks into its place: `x` from -1 at the left to 1, `ring` 1 or 2 for neurons, else 0. */
    locks: () => {
      const found = locks.map(({ time, star, step }) => ({ time, star: id.star + star, x: sideways(placeAt(star, time)[0]), step, ring: 0 }));
      for (let n = id.ring1; n < id.score; n++) found.push({ time: lit[n], star: n, x: sideways(everything[3 * n]), step: WHOLE, ring: n < id.ring2 ? 1 : 2 });
      return found.sort((a, b) => a.time - b.time);
    },
    /** Threads that are laid from star to star, as they arrive: `x` -1..1, `pitch` 0..1 by height; at most 14 a second. */
    weaves: () => {
      const found = [];
      for (const { time, star, x } of woven.toSorted((a, b) => a.time - b.time)) {
        if (found.length && time - found.at(-1).time < 1 / 14) continue;
        const [px, y] = placeAt(star, time);
        found.push({ time, x: sideways(x ?? px), pitch: clamp01((y - A[1]) / (2 * LOOK.shell) + 0.5) });
      }
      return found;
    },
    /** Facets that turn by an exact angle and click: { time, size 0..1 }. */
    turns: () => turns.toSorted((a, b) => a.time - b.time),
    latches,
    rests: () => STEPS.map(({ latch, rest, name }) => ({ from: name === 'sun' ? FORGE.back[1] : latch, to: rest, name })),
    activity,
    thread: FORGE.thread,
    /** When the threads between the halves tear, one after the other; the last is `thread.snap`. */
    tears,
    /** While the plane passes through the crystal. */
    mirror: { from: STEPS[HALVES].plane[0], to: STEPS[HALVES].plane[1] },
    sun: FORGE.sun,
    strands,
    /** For every node of the network when it lights: neurons as the lines reach them. */
    lit,
    dial,
    state,
    room,
  };
}

// ---- What the camera has to frame ----

const M = LOOK.middle;
const FRAMES = [
  // [from, to, centre, radius]: between these seconds it becomes this.
  [0, 0, A, 1.35],
  [8, 19, A, 2.6],
  [29, 41, M, LOBE.apart + LOOK.shell],
  [37.4, 48.4, M, 5.9],
  [45.4, 58.4, [0.42 * SCORE[0], M[1], M[2]], 8.6],
];

/** A sphere around everything that is there or will be in a moment. It only grows. */
export function figure(time) {
  let centre = FRAMES[0][2];
  let radius = FRAMES[0][3];
  for (const [start, end, goal, size] of FRAMES.slice(1)) {
    const k = ease(time, start, end);
    if (k <= 0) break;
    centre = centre.map((x, i) => mix(x, goal[i], k));
    radius *= (size / radius) ** k;
  }
  return { centre, radius };
}
