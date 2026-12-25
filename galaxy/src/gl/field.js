// The field of games: one point of light for every game the small network was
// trained on, a wide flat plain around the dark clearing in which that network
// comes to be; and the light that falls from them into the middle. A light pass.
//
// Every game has two places: a tile of the endless grid of boards (tiles.js),
// where all of them stand while `loose` is 0, and one in the field, which
// follows from its number alone and is worked out once on the graphics card
// (`BAKE_VS`). On its way from the one to the other each flies straight and by itself.

import { inSteps, program, smoothstep } from './util.js';

const DISC = {
  centre: [3, 0, 0],
  tilt: 8, // degrees: the far side stands higher
  roll: -3, // and the right side lower
  hole: 28, // radius of the clearing
  // How the games thin out with the distance r from the middle: as
  // (1 + (r^2 - hole^2) / reach^2) ^ -4. There is no edge; half lie within 62.
  reach: 108,
  radius: 90,
  thick: 0.34, // spread off the plane
};
/** Width of a board in pixels of a picture 900 high: at the first its star begins to show, at the second it is all there. */
export const STAR = [96, 40];

const LOOK = {
  size: 0.0085, // radius of a point
  least: 0.85, // pixels of a picture 1440 high, of radius: smaller ones lose light instead
  still: 1.15, // but never fewer than so many of this picture, or they would flicker between its pixels as they move
  most: 8,
  fades: 0.95, // power by which light falls once a point is smaller than that
  light: 3.4,
  near: [0.4, 0.8, 1.0],
  far: [0.03, 0.14, 0.95],
  ground: [[0.02, 0.5, 0.62], [0.03, 0.24, 1.0]], // of the many fine ones: teal to blue
  draw: [0.05, 0.62, 0.95],
  white: [1.0, 0.8, 0.55],
  black: [0.42, 0.2, 1.0],
  spent: 0.22, // light left when it has been used
  // Sparks: seconds the first one flies, the next three, all others from
  // and to; light and width in pixels of a picture 1440 high; seconds of their
  // tail; the glow of a head. All slow down as they come near, so that the eye can
  // follow: `slows`, the first four, which come alone, and the others (1: not at all).
  // They come softly out of the galaxy, and swell for `swell` seconds before they strike.
  fall: { flights: [5.4, 2.8, [1.9, 3.1]], light: 1.7, width: 2.2, tail: [0.6, 0.35], glow: 17, slows: [3, 1.35], swell: 0.35 },
  // The field going on, when many times as many games are meant. Of those only
  // `points` are drawn, about one for forty; each shines for `each` of them.
  onwards: { points: 2000000, from: 58, wide: 330, thins: 1.6, times: 36, each: 26 },
  // The last ones, which one falls through on the way down: how many, how far out
  // they begin, seconds from the first of them to the last, how long one flies,
  // when they arrive; how much they slow down; tail, light, width and glow as in `fall`.
  through: { count: 900, from: [260, 900], seconds: 4.6, flight: [1.7, 2.5], arrive: [2, 4.5], slows: 2.3, tail: 0.055, look: [0.9, 1.5, 10] },
  linger: 0.004, // the part of the outer points that falls in last
  // The well: how high the outside rises above the middle, how far out half of that is reached.
  well: { high: 175, wide: 210 },
  // The turning: by what part the innermost is ahead, and how far out that is halved.
  spin: { ahead: 0.08, wide: 80 },
  // Seen from high above, 0..1 of that: light of our points and of those beyond;
  // blue at the shore, violet far outside, by distance from the middle; how far out
  // the dark around the small network reaches; and how many shine out alone.
  above: { from: [20, 240], light: [0.85, 9], pupil: [40, 86], stars: 0.0006, shore: [0.05, 0.27, 1.0], middle: [0.09, 0.3, 1.0], outside: [0.24, 0.1, 0.9], at: [[30, 210], [190, 760]] },
  // In the grid: radius of a point, in widths of a board; its light, that of the
  // far ones; below so many square pixels for a board they lose light, or the horizon would be a bar.
  grid: { point: 0.066, light: 0.9, spread: 2.8, dense: 11 },
  // Leaving the grid, in parts of `loose`: when the last one goes, how long
  // the first and the last fly. It begins at the
  // horizon and comes nearer: `far` tiles away is the end, `scatter` how loosely
  // they keep to that. A few in the middle distance (one in `lone[0]`, within
  // `lone[1]` tiles) go before all others, one by one. Slow to leave, fast to
  // arrive (`haste`), then still, with a flash.
  leave: { last: 0.9, flight: [0.2, 0.1], far: 1500, scatter: 0.34, lone: [900, 230], first: 0.08, haste: 2.2, flare: 1.8, seconds: 0.008 },
  // Its place in the field is near its tile, but not the nearest: games within
  // so large a share of all, and so many radians, are mixed.
  pairing: { share: 0.06, angle: 0.5 },
};

const TAU = 2 * Math.PI;
const PICTURE = 1440;
const radians = (degrees) => (degrees * Math.PI) / 180;
const mix = (a, b, k) => a + (b - a) * k;
const num = (x) => (Number.isInteger(x) ? x.toFixed(1) : String(x));
const vec = (v) => `vec${v.length}(${v.map(num).join(', ')})`;

// The plane: to the right, towards the viewer, and off it.
const [ct, st, cr, sr] = [Math.cos(radians(DISC.tilt)), Math.sin(radians(DISC.tilt)), Math.cos(radians(DISC.roll)), Math.sin(radians(DISC.roll))];
const U = [cr, sr, 0];
const V = [st * sr, -st * cr, ct];
const W = [-ct * sr, ct * cr, st];
const world = (a, b, c) => DISC.centre.map((x, k) => x + a * U[k] + b * V[k] + c * W[k]);

function hashed(x) {
  x = Math.imul(x ^ (x >>> 15), 0x2c1b3c6d);
  x = Math.imul(x ^ (x >>> 12), 0x297a2d39);
  return ((x ^ (x >>> 15)) >>> 0) / 4294967296;
}

// Evenly spread games are drawn together by waves that run through the field:
// where they meet, light gathers in long broken streams and in knots. Each is
// [a, b, phase, strength]: crests lie where a * ln(r) + b * angle is constant,
// so that they grow with the distance from the middle. b is a whole number.
// The first three wind outwards the same way and make the arms.
const ARMS = [[6.5, 3, 0.4, 0.8], [15, 6, 2.1, 0.6], [27, 11, 4.4, 0.45]];
const WAVES = [...ARMS, ...Array.from({ length: 11 }, (_, i) => {
  const a = 11 * 1.4 ** i;
  const slant = 0.36 + 0.95 * (hashed(31 * i + 5) - 0.5);
  return [a, Math.round(a * slant), TAU * hashed(31 * i + 9), i < 6 ? 0.36 : 0.28];
})];

/** Where game `number` of `count` lies: right, towards the viewer, off the plane. */
function placed(number, count, out) {
  const { hole, reach, thick } = DISC;
  const angle = (TAU * (Math.imul(number, 0x9e3779b1) >>> 0)) / 4294967296;
  let r = Math.sqrt(hole * hole + reach * reach * ((1 - (number + 0.5) / count) ** (-1 / 3) - 1));
  // Its shore is torn: some stand out into the clearing.
  r -= 9 * hashed(number * 5 + 1) ** 4 * Math.exp((hole - r) / 9);
  let along = 0, across = 0;
  const log = Math.log(r);
  for (const [a, b, phase, strength] of WAVES) {
    const s = (strength * Math.sin(a * log + b * angle + phase)) / (a * a + b * b);
    across += a * s;
    along += b * s;
  }
  const c = Math.cos(angle), s = Math.sin(angle);
  out[0] = r * (c * (1 + across) - s * along);
  out[1] = r * (s * (1 + across) + c * along);
  const high = hashed(number * 5 + 2) + hashed(number * 5 + 3) + hashed(number * 5 + 4) - 1.5;
  out[2] = 2 * thick * high * (hashed(number * 5 + 5) < 0.004 ? 9 : 1);
  return out;
}

// ---- The grid ----

/** When a tile lets go of its point, 0..1 of `loose`. The same as `leaving` in LEAVE_GLSL. */
export function leaving(x, y) {
  const { last, far, scatter, lone, first } = LOOK.leave;
  const own = hashed(Math.imul(x, 73856093) ^ Math.imul(y, 19349663));
  const away = Math.hypot(x, y);
  const other = own * lone[0];
  if (other < 1 && away > 14 && away < lone[1]) return first * last * other;
  const near = 1 - Math.min(1, Math.log1p(away / 12) / Math.log1p(far / 12));
  return last * (first + (1 - first) * (((1 - scatter) * near + scatter * own * (1 - 0.6 * near)) / (1 - 0.6 * scatter)) ** 1.2);
}

/** How long the point flies that leaves then. */
const flightOf = (start) => LOOK.leave.flight[0] + ((LOOK.leave.flight[1] - LOOK.leave.flight[0]) * start) / LOOK.leave.last;

export const LEAVE_GLSL = `
float tileHash(ivec2 tile) {
  uint x = uint(tile.x) * 73856093u ^ uint(tile.y) * 19349663u;
  x = (x ^ (x >> 15u)) * 0x2c1b3c6du;
  x = (x ^ (x >> 12u)) * 0x297a2d39u;
  return float((x ^ (x >> 15u)) >> 8u) * (1.0 / 16777216.0);
}
float leaving(ivec2 tile) {
  float own = tileHash(tile), away = length(vec2(tile));
  float other = own * ${num(LOOK.leave.lone[0])};
  if (other < 1.0 && away > 14.0 && away < ${num(LOOK.leave.lone[1])}) return ${num(LOOK.leave.first * LOOK.leave.last)} * other;
  float near = 1.0 - min(1.0, log(1.0 + away / 12.0) * ${num(1 / Math.log1p(LOOK.leave.far / 12))});
  float order = (${num(1 - LOOK.leave.scatter)} * near + ${num(LOOK.leave.scatter)} * own * (1.0 - 0.6 * near)) * ${num(1 / (1 - 0.6 * LOOK.leave.scatter))};
  return ${num(LOOK.leave.last)} * (${num(LOOK.leave.first)} + ${num(1 - LOOK.leave.first)} * pow(order, 1.2));
}
`;

/**
 * Which game stands on which tile: [x, y, x, y, ...]. `middle` is the middle of
 * the clearing in tiles. The tiles nearest to it are taken; both they and the
 * games are gone through from there outwards, a share of all at a time, and in
 * each share by angle. A generator, as there are millions: a step takes a few
 * milliseconds.
 */
function* assign(count, middle) {
  const { share, angle: scatter } = LOOK.pairing;
  const radius = Math.sqrt(count / Math.PI);
  const size = Math.round(count * share);
  const [cx, cy] = middle;
  // Tiles by distance, sorted into rings of equal area.
  const rings = 4096;
  const ROWS = 300; // of tiles in one step
  const low = [Math.floor(cx - radius) - 2, Math.floor(cy - radius) - 2], wide = 2 * Math.ceil(radius) + 5;
  const ringOf = (x, y) => Math.floor((((x - cx) ** 2 + (y - cy) ** 2) / (radius * radius)) * rings);
  const starts = new Uint32Array(rings + 2);
  for (let j = 0; j < wide; j++) {
    if (j % ROWS === ROWS - 1) yield;
    for (let i = 0; i < wide; i++) {
      const ring = ringOf(low[0] + i, low[1] + j);
      if (ring <= rings) starts[ring + 1]++;
    }
  }
  for (let i = 1; i < starts.length; i++) starts[i] += starts[i - 1];
  const tiles = new Uint32Array(starts[rings + 1]);
  for (let j = 0; j < wide; j++) {
    if (j % ROWS === ROWS - 1) yield;
    for (let i = 0; i < wide; i++) {
      const ring = ringOf(low[0] + i, low[1] + j);
      if (ring <= rings) tiles[starts[ring]++] = j * wide + i;
    }
  }

  const out = new Int16Array(2 * count);
  const bins = 8192;
  const sorted = [new Uint32Array(size), new Uint32Array(size)];
  const keys = new Uint16Array(size);
  const places = new Uint32Array(bins + 1);
  const sort = (first, length, turn, target) => {
    places.fill(0);
    for (let i = 0; i < length; i++) places[(keys[i] = turn(first + i) & (bins - 1)) + 1]++;
    for (let i = 1; i <= bins; i++) places[i] += places[i - 1];
    for (let i = 0; i < length; i++) target[places[keys[i]]++] = first + i;
  };
  const tileTurn = (i) => {
    const t = tiles[i];
    return Math.floor((Math.atan2(cy - (low[1] + Math.floor(t / wide)), low[0] + (t % wide) - cx) / TAU + 1) * bins);
  };
  const gameTurn = (n) => Math.floor(((Math.imul(n, 0x9e3779b1) >>> 0) / 4294967296 + (scatter / TAU) * (hashed(3 * n + 7) - 0.5) + 1) * bins);
  for (let first = 0; first < count; first += size) {
    yield;
    const length = Math.min(size, count - first);
    sort(first, length, tileTurn, sorted[0]);
    sort(first, length, gameTurn, sorted[1]);
    for (let i = 0; i < length; i++) {
      const t = tiles[sorted[0][i]], n = sorted[1][i];
      out[2 * n] = low[0] + (t % wide);
      out[2 * n + 1] = low[1] + Math.floor(t / wide);
    }
  }
  // Once more with shares that begin in the middle of the first ones, or one would see where they meet.
  const before = out.slice();
  const standsTurn = (n) => Math.floor((Math.atan2(cy - before[2 * n + 1], before[2 * n] - cx) / TAU + 1) * bins);
  const otherTurn = (n) => Math.floor(((Math.imul(n, 0x9e3779b1) >>> 0) / 4294967296 + (scatter / TAU) * (hashed(3 * n + 8) - 0.5) + 1) * bins);
  for (let first = size >> 1; first < count; first += size) {
    yield;
    const length = Math.min(size, count - first);
    sort(first, length, standsTurn, sorted[0]);
    sort(first, length, otherTurn, sorted[1]);
    for (let i = 0; i < length; i++) {
      const from = sorted[0][i], n = sorted[1][i];
      out[2 * n] = before[2 * from];
      out[2 * n + 1] = before[2 * from + 1];
    }
  }
  return out;
}

// ---- Shaders ----

const PLACE = `
const float TAU = 6.283185307179586;
const vec3 U = ${vec(U)}, V = ${vec(V)}, W = ${vec(W)}, CENTRE = ${vec(DISC.centre)};
uniform uint uGames;
float hashed(uint x) {
  x = (x ^ (x >> 15u)) * 0x2c1b3c6du;
  x = (x ^ (x >> 12u)) * 0x297a2d39u;
  return float((x ^ (x >> 15u)) >> 8u) * (1.0 / 16777216.0);
}
const vec4 WAVES[${WAVES.length}] = vec4[](${WAVES.map(vec).join(', ')});
vec3 inField(uint number) {
  float angle = TAU * float((number * 0x9e3779b1u) >> 8u) * (1.0 / 16777216.0);
  float r;
  if (number < uGames) {
    r = sqrt(${num(DISC.hole ** 2)} + ${num(DISC.reach ** 2)} * (pow(1.0 - (float(number) + 0.5) / float(uGames), -1.0 / 3.0) - 1.0));
    r -= 9.0 * pow(hashed(number * 5u + 1u), 4.0) * exp((${num(DISC.hole)} - r) / 9.0);
  } else {
    // The field going on, ever thinner, without an end.
    float k = (float(number - uGames) + 0.5) / ${num(LOOK.onwards.points)};
    r = sqrt(${num(LOOK.onwards.from ** 2)} + ${num(LOOK.onwards.wide ** 2)} * (pow(1.0 - k, ${num(-1 / LOOK.onwards.thins)}) - 1.0));
    // Laid out so evenly they would stand in rows.
    r *= 1.0 + 0.012 * (hashed(number * 5u + 1u) - 0.5);
    angle += 0.012 * (hashed(number * 5u + 6u) - 0.5);
  }
  float along = 0.0, across = 0.0, log_ = log(r);
  for (int i = 0; i < ${WAVES.length}; i++) {
    vec4 w = WAVES[i];
    float s = w.w * sin(w.x * log_ + w.y * angle + w.z) / dot(w.xy, w.xy);
    across += w.x * s;
    along += w.y * s;
  }
  float c = cos(angle), s = sin(angle);
  float high = hashed(number * 5u + 2u) + hashed(number * 5u + 3u) + hashed(number * 5u + 4u) - 1.5;
  return vec3(
    r * (c * (1.0 + across) - s * along),
    r * (s * (1.0 + across) + c * along),
    ${num(2 * DISC.thick)} * high * (hashed(number * 5u + 5u) < 0.004 ? 9.0 : 1.0));
}
vec3 inScene(vec3 p) { return CENTRE + p.x * U + p.y * V + p.z * W; }
uniform float uCollapse;
/** How much of its way into the middle a game has left. Each falls straight, ever faster, the inner ones before the outer. */
float leftOf(uint number, float away) {
  float later = 0.45 * clamp(log(away / 25.0) / 4.0, 0.0, 1.0) + 0.05 * hashed(number * 7u + 11u);
  float t = clamp(uCollapse * 1.5 - later, 0.0, 1.0);
  // A few from far outside linger, and are passed by whoever falls in too.
  return 1.0 - pow(t, away > 190.0 && hashed(number * 7u + 19u) < ${num(LOOK.linger)} ? 7.0 : 2.3);
}
`;

// Runs once for every point: its place, and result (0 draw, 1 White, 2 Black) + 3 * how much it lies in an arm, 0..15, + when its light is used up, 0..1.
const BAKE_VS = `${PLACE}
uniform highp usampler2D uResults;
out vec4 vPlace;
void main() {
  uint number = uint(gl_VertexID);
  vec3 p = inField(number);
  vPlace.xyz = inScene(p);
  uint result = 0u;
  float order = hashed(number * 7u + 9u);
  if (number < uGames) {
    uint four = texelFetch(uResults, ivec2(int((number >> 2u) & 2047u), int(number >> 13u)), 0).r;
    result = (four >> ((number & 3u) * 2u)) & 3u;
    // From the shore outwards, not too strictly.
    order = mix(float(number) / float(uGames), order, 0.2);
  }
  // In an arm or in the dark lane between two, 0..15.
  float angle = atan(p.y, p.x), far = log(length(p.xy));
  float arm = 0.5 - 0.35 * sin(${ARMS[0].slice(0, 2).map(num).join(' * far + ')} * angle + ${num(ARMS[0][2] + Math.PI / 2)}) - 0.25 * sin(${ARMS[1].slice(0, 2).map(num).join(' * far + ')} * angle + ${num(ARMS[1][2] + Math.PI / 2)});
  vPlace.w = float(result > 2u ? 0u : result) + 3.0 * floor(15.0 * clamp(arm, 0.0, 1.0) + 0.5) + clamp(order, 0.0, 0.999);
  gl_Position = vec4(0.0);
}`;

const POINT_VS = `${PLACE}${LEAVE_GLSL}
layout(location = 0) in vec4 aPlace;
layout(location = 1) in vec2 aTile;
uniform mat4 uViewProj;
uniform vec3 uEye;
uniform float uPx, uScale, uLight, uSpent, uOut, uHigh, uLoose, uAbove, uWell, uSpin;
uniform vec3 uAhead; // where the camera looks
uniform vec3 uOrigin, uRight, uTowards; // of the grid: middle of the first tile; to the right, to Black's side
uniform float uTile; // width of a tile
uniform float uPace; // how much uLoose grows in a sixtieth of a second
uniform int uStep;
out vec3 vColour;
flat out float vCore;
void main() {
  gl_Position = vec4(2.0, 2.0, 0.0, 1.0);
  gl_PointSize = 1.0;
  vColour = vec3(0.0);
  vCore = 1.0;
  int id = gl_VertexID * uStep;
  uint number = uint(id);
  bool ours = number < uGames;
  vec3 place = aPlace.xyz;
  float flare = 0.0, light = uLight, size = ${num(LOOK.size)};
  float way = 1.0; // from the tile to the field
  float haste = 0.0; // pixels it moves from one picture to the next, on its way there
  float board = 0.0, small = 1.0; // its width in pixels; 1: too small to be seen as a board
  if (ours) {
    if (uLoose < 1.0) {
      ivec2 tile = ivec2(aTile);
      float start = leaving(tile);
      float flight = mix(${LOOK.leave.flight.map(num).join(', ')}, start * ${num(1 / LOOK.leave.last)});
      float t = (uLoose - start) / flight;
      way = pow(clamp(t, 0.0, 1.0), ${num(LOOK.leave.haste)});
      vec3 stand = uOrigin + uTile * (aTile.x * uRight + aTile.y * uTowards);
      // Each star has its own place above its board, or rows would show, and patterns between them.
      stand += uTile * 0.8 * ((hashed(number * 5u + 21u) - 0.5) * uRight + (hashed(number * 5u + 22u) - 0.5) * uTowards);
      board = uTile * uPx / (dot(stand - uEye, uAhead) * uScale * 1.6);
      small = 1.0 - smoothstep(20.0, 60.0, board);
      place = way > 0.0 ? mix(stand, place, way) : stand;
      if (t > 0.0 && t < 1.0 && start >= ${num(LOOK.leave.first * LOOK.leave.last)}) {
        vec4 now = uViewProj * vec4(place, 1.0), last = uViewProj * vec4(mix(stand, aPlace.xyz, pow(max(t - uPace / flight, 0.0), ${num(LOOK.leave.haste)})), 1.0);
        haste = length(now.xy / max(now.w, 0.05) - last.xy / max(last.w, 0.05)) * 0.5 * uScale * 1440.0;
      }
      // Those that go alone can be followed with the eye.
      if (t > 0.0 && t < 1.0) flare = (start < ${num(LOOK.leave.first * LOOK.leave.last)} ? 1.6 : 0.25) * smoothstep(0.0, 0.05, t);
      if (t >= 1.0) flare = ${num(LOOK.leave.flare)} * exp((1.0 - t) * flight * ${num(1 / LOOK.leave.seconds)});
    }
  } else {
    float away = distance(place, CENTRE) * (0.86 + 0.28 * hashed(number * 7u + 13u));
    if (away > uOut || uLoose < 1.0) return;
    flare = 0.6 * exp((away - uOut) / (0.05 * uOut));
    // Of those close to the lens some are large, so that one feels how far it all reaches.
    size *= ${num(Math.sqrt(LOOK.onwards.each))} * (hashed(number * 7u + 15u) < 0.014 ? 4.0 : 1.0);
  }
  if (uSpin != 0.0) {
    vec3 off = place - CENTRE;
    float angle = uSpin * (1.0 + ${num(LOOK.spin.ahead)} / (1.0 + length(off) * ${num(1 / LOOK.spin.wide)}));
    place = CENTRE + off * cos(angle) - cross(W, off) * sin(angle) + W * dot(W, off) * (1.0 - cos(angle));
  }
  float left = uCollapse > 0.0 ? leftOf(number, distance(place, CENTRE)) : 1.0;
  if (left <= 0.0) return;
  if (left < 1.0) {
    place = mix(CENTRE, place, left);
    // The closer together they come, the less each one shines.
    light *= pow(left, 0.85);
  }
  if (uWell > 0.0) {
    // The plane as the wall of a funnel, with the network at its bottom.
    vec3 off = place - CENTRE;
    float square_ = dot(off, off) * ${num(1 / LOOK.well.wide ** 2)};
    place += W * uWell * ${num(LOOK.well.high)} * square_ / (1.0 + square_);
  }
  vec4 at = uViewProj * vec4(place, 1.0);
  if (at.w < 0.03) return;
  gl_Position = at;

  // A few bright ones, and ever more fine ones.
  float one = hashed(number * 7u + 5u);
  float own = min(0.085 / pow(one + 0.00002, 0.62), 22.0);
  // Close to the eye white-blue, towards the horizon deep blue, and there into the dark.
  float deep = at.w / uHigh;
  float result = mod(floor(aPlace.w), 3.0), arm = floor(aPlace.w * ${num(1/3)}) * ${num(1/15)};
  vec3 tint = result < 0.5 ? ${vec(LOOK.draw)} : result < 1.5 ? ${vec(LOOK.white)} : ${vec(LOOK.black)};
  // The bright ones show how their game ended, the fine ones hardly.
  vec3 ground = mix(${vec(LOOK.ground[0])}, ${vec(LOOK.ground[1])}, hashed(number * 7u + 6u));
  tint = mix(ground, tint, ours ? mix(0.85, 0.16 + 0.84 * smoothstep(0.25, 1.2, own), way) : 0.0);
  tint = mix(tint, ${vec(LOOK.near)}, 0.22 * exp(-deep * 0.25) + 0.1 * smoothstep(1.0, 8.0, own));
  tint = mix(tint, ${vec(LOOK.far)}, 0.8 * smoothstep(3.0, 24.0, deep));
  light /= 1.0 + pow(deep / 26.0, 3.0);
  float lone = 0.0;
  if (uAbove > 0.0) {
    float reach = distance(place, CENTRE), home = distance(aPlace.xyz, CENTRE); // they keep their colour on the way in
    vec3 zone = mix(mix(${vec(LOOK.above.shore)}, ${vec(LOOK.above.middle)}, smoothstep(${LOOK.above.at[0].map(num).join(', ')}, home)), ${vec(LOOK.above.outside)}, smoothstep(${LOOK.above.at[1].map(num).join(', ')}, home));
    tint = mix(tint, mix(zone, tint, 0.15 * smoothstep(1.0, 6.0, own)), uAbove);
    light *= mix(1.0, (ours ? ${num(LOOK.above.light[0])} : ${num(LOOK.above.light[1])}) * (0.12 + 1.5 * arm * arm) * mix(0.02, 0.22, smoothstep(${LOOK.above.pupil.map(num).join(', ')}, reach)) * (1.0 + 3.6 * smoothstep(110.0, 400.0, reach)), uAbove);
    lone = hashed(number * 7u + 19u) < ${num(LOOK.above.stars)} && home > 60.0 ? uAbove : 0.0;
  } else light *= 0.6 + 0.6 * arm;
  light *= mix(1.0, ${num(LOOK.spent)}, smoothstep(0.0, 0.03, uSpent * 1.03 - fract(aPlace.w)));

  float radius = size * sqrt(own);
  if (way < 1.0) {
    // In the grid they are there only where a board is too small to be seen as one.
    light *= mix(1.0 - smoothstep(${num(STAR[1])}, ${num(STAR[0])}, board), 1.0, smoothstep(0.0, 0.004, way));
    if (light <= 0.0) { gl_Position = vec4(2.0, 2.0, 0.0, 1.0); return; }
    radius = mix(${num(LOOK.grid.point)} * uTile, radius, way);
    // Those next to boards are all alike; farther out a few are bright and most are fine.
    own = mix(mix(${num(LOOK.grid.light)}, ${num(LOOK.grid.spread)} * own + 0.12, small), own, way);
  }
  // A flash too small to be seen as one would only make the distance flicker.
  if (ours && way == 1.0) flare *= smoothstep(0.3, 1.0, radius * uPx / (at.w * ${num(LOOK.least)} * uScale));
  float pixels = radius * uPx / at.w * (1.0 + flare);
  if (ours) {
    // From very far away many share a pixel: fewer are drawn there, each for several.
    float drawn = mix(mix(1.0, 0.3, smoothstep(250.0, 420.0, at.w)), 0.14, smoothstep(500.0, 1100.0, at.w));
    if (way == 1.0 && hashed(number * 7u + 17u) > drawn) { gl_Position = vec4(2.0, 2.0, 0.0, 1.0); return; }
    if (way == 1.0) light /= drawn;
  }
  float fine = ${num(LOOK.least)} * uScale, least = max(fine, ${num(LOOK.still)});
  float thin = min(1.0, pixels / fine);
  vCore = clamp(pixels, least, ${num(LOOK.most)} * uScale);
  // In the grid just as much as keeps it from turning into a bright ground far away.
  if (way < 1.0) light *= mix(pow(min(1.0, board * board / deep * ${num(1 / LOOK.grid.dense)}), 1.1), 1.0, way);
  light *= pow(thin, mix(1.3, ${num(LOOK.fades)}, way)) * mix(own, 0.5, smoothstep(least, 5.0 * least, pixels));
  if (light < 0.0012) { gl_Position = vec4(2.0, 2.0, 0.0, 1.0); return; }
  light *= pow(min(1.0, fine / least), 1.8);
  // What flies fast is as faint as the eye would see it; as bright as it is it would flash here and there.
  light /= 1.0 + 0.25 * max(0.0, haste - 2.0 * vCore);
  if (lone > 0.0) {
    float star = 0.4 + 0.6 * hashed(number * 7u + 23u);
    vCore = mix(vCore, 2.6 * star * uScale, lone);
    light = mix(light, 0.7 * star * uLight * smoothstep(0.0, 0.03, left), lone);
    tint = mix(tint, vec3(0.72, 0.86, 1.0), 0.6 * lone);
  }
  gl_PointSize = 2.0 * vCore * 1.7;
  vColour = mix(tint, vec3(0.8, 0.95, 1.0), 0.5 * flare) * light * (1.0 + 3.0 * flare) * ${num(LOOK.light)};
}`;

const POINT_FS = `
in vec3 vColour;
flat in float vCore;
out vec4 outColour;
void main() {
  vec2 q = (gl_PointCoord * 2.0 - 1.0) * 1.7;
  float r = dot(q, q);
  outColour = vec4(vColour * exp(-1.6 * r) * max(0.0, 1.0 - r / 2.89), 0.0);
}`;

const FALL_VS = `
layout(location = 0) in vec4 aFrom; // place, when it strikes
layout(location = 1) in vec4 aTo;   // place, how strongly, 0..1
layout(location = 2) in vec4 aHow;  // seconds it flies, how long its tail is, how much it slows down
uniform mat4 uViewProj;
uniform vec2 uSize;
uniform float uScale, uLight, uTime;
uniform vec3 uLook; // light, width, glow
out vec3 vColour;
out vec2 vAt; // pixels: behind the head, beside the line
flat out vec4 vLine; // its half width, length, reach of the head's glow, how much of that is left
float way(float u) {
  return 1.0 - pow(1.0 - clamp(u, 0.0, 1.0), aHow.z);
}
void main() {
  gl_Position = vec4(2.0, 2.0, 0.0, 1.0);
  vColour = vec3(0.0);
  vAt = vec2(0.0);
  vLine = vec4(1.0);
  float since = uTime - aFrom.w; // it strikes at 0
  if (since < -aHow.x || since > aHow.y) return;
  vec4 a = uViewProj * vec4(mix(aFrom.xyz, aTo.xyz, way((since - aHow.y) / aHow.x + 1.0)), 1.0);
  vec4 b = uViewProj * vec4(mix(aFrom.xyz, aTo.xyz, way(since / aHow.x + 1.0)), 1.0);
  // What of it is behind the eye is cut off.
  const float NEAR = 0.06;
  if (a.w < NEAR && b.w < NEAR) return;
  bool seen = b.w >= NEAR;
  if (a.w < NEAR) a = mix(b, a, (b.w - NEAR) / (b.w - a.w));
  else if (!seen) b = mix(a, b, (a.w - NEAR) / (a.w - b.w));
  vec2 pa = a.xy / a.w * 0.5 * uSize, pb = b.xy / b.w * 0.5 * uSize;
  vec2 along = pb - pa;
  float long_ = length(along);
  along = long_ > 1e-3 ? along / long_ : vec2(1.0, 0.0);
  float strength = 0.5 + 0.5 * aTo.w;
  // After it has struck, the head melts into the place, and the tail still comes in.
  float head = seen ? uLook.z * uScale * strength : 0.0;
  float half_ = 0.5 * max(uLook.y * uScale * strength, 1.5);
  float end = float(gl_VertexID >> 1), side = float(gl_VertexID & 1) * 2.0 - 1.0;
  float wide = max(half_ + 1.0, head);
  vec4 at = end > 0.5 ? b : a;
  vec2 off = along * (end > 0.5 ? head + 1.0 : -1.0) + vec2(-along.y, along.x) * side * wide;
  at.xy += off * 2.0 / uSize * at.w;
  gl_Position = at;
  vAt = vec2(end > 0.5 ? -(head + 1.0) : long_ + 1.0, side * wide);
  vLine = vec4(half_, max(long_, 1.0), max(head, 0.01), exp(-max(since, 0.0) * 5.0 / aHow.y));
  vColour = mix(vec3(0.16, 0.5, 1.0), vec3(0.66, 0.88, 1.0), strength * strength) * strength * uLight * uLook.x
    * smoothstep(-aHow.x, -0.55 * aHow.x, since) * (0.6 + 0.9 * exp(min(since, 0.0) * ${num(1 / LOOK.fall.swell)}));
}`;

const FALL_FS = `
in vec3 vColour;
in vec2 vAt;
flat in vec4 vLine;
out vec4 outColour;
void main() {
  float cover = clamp(vLine.x + 0.5 - abs(vAt.y), 0.0, 1.0) * clamp(vAt.x + 0.5, 0.0, 1.0);
  float left = clamp(1.0 - vAt.x / vLine.y, 0.0, 1.0);
  float r = length(vec2(min(vAt.x, 0.0) + max(vAt.x, 0.0), vAt.y)) / vLine.z;
  float glow = vLine.z > 0.5 ? (1.6 * exp(-40.0 * r * r) + 0.22 * exp(-6.0 * r * r)) * max(0.0, 1.0 - r) * vLine.w : 0.0;
  outColour = vec4(vColour * (cover * left * left + glow), 0.0);
}`;

const BAKE = [BAKE_VS, 'out vec4 none; void main() { none = vec4(0.0); }', ['vPlace']];
/** For `compileAhead`. */
export const FIELD_SOURCES = [[POINT_VS, POINT_FS], [FALL_VS, FALL_FS], BAKE];

export class FieldPass {
  #gl;
  #programs;
  #empty;
  #points = null; // vertex array
  #buffer = null;
  #tiles = null;
  #standing = null; // [x, y] of every game's tile
  #through = null; // the same for the stars one falls through
  #sparks = null; // { array, buffer, count, span: when the first leaves and the last has struck }

  constructor(gl) {
    this.#gl = gl;
    /** 0: every game stands on its tile in the grid of boards; 1: all are at their places in the field. */
    this.loose = 1;
    /** How long `loose` takes from 0 to 1. */
    this.seconds = 9.6;
    /**
     * Where that grid is: { origin: middle of the first tile, right, towards: to
     * Black's side, normal: upwards, size: of a tile }. Read in every frame; it may
     * just as well lie where the page's board is, for all depends on `size`.
     */
    this.grid = null;
    /** 0..1: the share of them whose light has been used, from the shore outwards. */
    this.spent = 0;
    /** 0..1: the field goes on beyond them, until it is 36 times as many. */
    this.copies = 0;
    /** 0..1: everything falls into the middle; at 1 nothing is left. */
    this.collapse = 0;
    /** 0..1: single stars, ever fewer, that fall past the camera into the network, for its way down; none at 0 and at 1. Meant to take about 4.6 seconds. */
    this.through = 0;
    /** 0..1: how deep the plane is, a wide funnel with the network at its bottom; 0 is flat. */
    this.well = 0;
    /** Degrees by which all of it is turned round its middle, negative clockwise as seen from above: that way the arms trail. The inner part is a little ahead. */
    this.spin = 0;
    this.clock = 0;
    this.light = 1;
    /** Only one point in so many (at most 15), for slow machines; each then shines for all of them. */
    this.step = 1;
    this.count = 0;
    this.centre = [...DISC.centre];
    /** Upwards, off the plane. */
    this.normal = [...W];
    this.hole = DISC.hole;
    /** Within it lie most games; there is no edge. */
    this.radius = DISC.radius;
    const self = this;
    let hits = [];
    /** The sparks that make the network. */
    this.fall = {
      light: 1,
      /** The second of src/forge.js. */
      time: -Infinity,
      /** [{ time, at, from, strong }] as its `hits()`: each flies straight and at that very time is at `at`, where the star or the place on a thread is then. */
      get hits() { return hits; },
      set hits(list) {
        hits = list;
        self.#aim(list);
      },
    };

    this.#programs = { point: program(gl, POINT_VS, POINT_FS), fall: program(gl, FALL_VS, FALL_FS) };
    this.#empty = gl.createVertexArray();
  }

  get hidden() {
    return (this.light <= 0 || !this.count || this.collapse >= 1) && !this.#falls && !(this.light > 0 && this.through > 0 && this.through < 1);
  }

  get #falls() {
    const { light, time } = this.fall;
    return light > 0 && this.#sparks !== null && time > this.#sparks.span[0] && time < this.#sparks.span[1];
  }

  /** Puts flights into a buffer for the program `fall`. */
  #lines(old, data) {
    const gl = this.#gl;
    let lines = old;
    if (!lines) {
      const array = gl.createVertexArray(), buffer = gl.createBuffer();
      gl.bindVertexArray(array);
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      for (let i = 0; i < 3; i++) {
        gl.enableVertexAttribArray(i);
        gl.vertexAttribPointer(i, 4, gl.FLOAT, false, 48, 16 * i);
        gl.vertexAttribDivisor(i, 1);
      }
      gl.bindVertexArray(null);
      lines = { array, buffer };
    }
    gl.bindBuffer(gl.ARRAY_BUFFER, lines.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    return lines;
  }

  /** The stars one falls through: from the wall of the well, on all sides, straight into the network. */
  #scatter() {
    const { count, from, flight, arrive, slows, tail } = LOOK.through;
    const data = new Float32Array(12 * count);
    for (let i = 0; i < count; i++) {
      const h = (n) => hashed(i * 11 + n + 5000);
      const time = mix(...arrive, h(0) ** 1.5); // many at first, then ever fewer
      const turn = TAU * h(1), high = radians(mix(6, 88, h(2) ** 0.8)), far = mix(...from, h(3));
      const begin = world(far * Math.cos(high) * Math.cos(turn), far * Math.cos(high) * Math.sin(turn), far * Math.sin(high));
      const end = DISC.centre.map((x, k) => x + (k ? 6 : 14) * (h(4 + k) - 0.5));
      data.set([...begin, time, ...end, h(7) ** 3, Math.min(time, mix(...flight, h(8))), tail, slows, 0], 12 * i);
    }
    this.#through = Object.assign(this.#lines(this.#through, data), { count });
  }

  #aim(list) {
    const { flights: [first, few, [quick, slow]], tail, slows } = LOOK.fall;
    const data = new Float32Array(12 * list.length);
    const span = [Infinity, -Infinity];
    list.forEach(({ time, at, from, strong }, i) => {
      const alone = i < 4;
      const flight = i === 0 ? first : alone ? few : mix(quick, slow, hashed(i * 7 + 3));
      const long = alone ? tail[0] : tail[1] * (0.7 + 0.6 * hashed(i * 7 + 4));
      data.set([...from, time, ...at, strong, flight, long, slows[alone ? 0 : 1], 0], 12 * i);
      span[0] = Math.min(span[0], time - flight);
      span[1] = Math.max(span[1], time + long);
    });
    this.#sparks = Object.assign(this.#lines(this.#sparks, data), { count: list.length, span });
  }

  /**
   * `results`: 2 bits for every game, as tools/training/results.py writes them.
   * `grid`: where the grid of boards lies when its games leave it; from that
   * follows which one stands on which tile.
   */
  async setGames(count, { results = null, grid }) {
    this.count = count;
    this.grid = grid;
    const off = DISC.centre.map((x, k) => x - grid.origin[k]);
    const along = (way) => (off[0] * way[0] + off[1] * way[1] + off[2] * way[2]) / grid.size;
    /** The round piece of the grid that has boards on it, in tiles. */
    this.tiled = { middle: [along(grid.right), along(grid.towards)], radius: Math.sqrt(count / Math.PI) };
    this.#standing = await inSteps(assign(count, this.tiled.middle));
    const gl = this.#gl;
    this.#tiles ??= gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, this.#tiles);
    gl.bufferData(gl.ARRAY_BUFFER, this.#standing, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    this.#bake(results);
  }

  /**
   * The first n points to lock into their places, of those one can see from
   * above the first tile looking towards the clearing: [{ loose, at }], by time.
   */
  arrivals(n) {
    const tiles = [];
    for (let y = 8; y < LOOK.leave.lone[1]; y++) for (let x = -y; x <= y; x++) tiles.push([leaving(x, y), x, y]);
    const first = new Map(tiles.sort((a, b) => a[0] - b[0]).slice(0, n).map(([loose, x, y]) => [`${x} ${y}`, loose + flightOf(loose)]));
    const found = [];
    const place = [0, 0, 0], tile = this.#standing;
    const wanted = new Set([...first.keys()].map((key) => Number(key.split(' ')[1])));
    for (let k = 0; k < this.count && found.length < n; k++) {
      if (!wanted.has(tile[2 * k + 1])) continue;
      const loose = first.get(`${tile[2 * k]} ${tile[2 * k + 1]}`);
      if (loose !== undefined) found.push({ loose, at: world(...placed(k, this.count, place)) });
    }
    return found.sort((a, b) => a.loose - b.loose);
  }

  /** The share of all points that have locked by then. */
  landed(loose) {
    let there = 0;
    const every = 997;
    for (let k = 0; k < this.count; k += every) {
      const start = leaving(this.#standing[2 * k], this.#standing[2 * k + 1]);
      if (start + flightOf(start) <= loose) there++;
    }
    return (there * every) / this.count;
  }

  /** Works out all places once and keeps them on the graphics card. */
  #bake(results) {
    const gl = this.#gl;
    const texture = gl.createTexture();
    const wide = 2048, rows = Math.ceil(this.count / 4 / wide);
    const bytes = new Uint8Array(wide * rows);
    if (results) bytes.set(results.subarray(0, bytes.length));
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.R8UI, wide, rows);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, wide, rows, gl.RED_INTEGER, gl.UNSIGNED_BYTE, bytes);
    for (const side of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, side, gl.NEAREST);

    const { program: handle, uniforms: u } = program(gl, ...BAKE);
    const total = this.count + LOOK.onwards.points;
    if (this.#buffer) gl.deleteBuffer(this.#buffer);
    this.#buffer = gl.createBuffer();
    gl.bindBuffer(gl.TRANSFORM_FEEDBACK_BUFFER, this.#buffer);
    gl.bufferData(gl.TRANSFORM_FEEDBACK_BUFFER, 16 * total, gl.STATIC_DRAW);
    gl.bindBuffer(gl.TRANSFORM_FEEDBACK_BUFFER, null);
    const feedback = gl.createTransformFeedback();
    gl.useProgram(handle);
    gl.uniform1ui(u.uGames, this.count);
    gl.uniform1i(u.uResults, 0);
    gl.bindVertexArray(this.#empty);
    gl.bindTransformFeedback(gl.TRANSFORM_FEEDBACK, feedback);
    gl.bindBufferBase(gl.TRANSFORM_FEEDBACK_BUFFER, 0, this.#buffer);
    gl.enable(gl.RASTERIZER_DISCARD);
    gl.beginTransformFeedback(gl.POINTS);
    gl.drawArrays(gl.POINTS, 0, total);
    gl.endTransformFeedback();
    gl.disable(gl.RASTERIZER_DISCARD);
    gl.bindBufferBase(gl.TRANSFORM_FEEDBACK_BUFFER, 0, null);
    gl.bindTransformFeedback(gl.TRANSFORM_FEEDBACK, null);
    gl.bindVertexArray(null);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.deleteTransformFeedback(feedback);
    gl.deleteProgram(handle);
    gl.deleteTexture(texture);
    this.#points ??= gl.createVertexArray();
  }

  draw(frame) {
    if (this.hidden) return;
    const { gl } = frame;
    const gain = this.light * (1 - 0.6 * (frame.dim ?? 0));
    gl.disable(gl.DEPTH_TEST);
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.FUNC_ADD);
    gl.blendFunc(gl.ONE, gl.ONE);
    const use = (name) => {
      const { program: handle, uniforms: u } = this.#programs[name];
      gl.useProgram(handle);
      gl.uniformMatrix4fv(u.uViewProj, false, frame.viewProj);
      gl.uniform1f(u.uScale, frame.height / PICTURE);
      gl.uniform1ui(u.uGames, this.count);
      gl.uniform1f(u.uCollapse, this.collapse);
      return u;
    };
    const fly = ({ array, count }, time, light, look) => {
      const u = use('fall');
      gl.uniform2f(u.uSize, frame.width, frame.height);
      gl.uniform1f(u.uLight, light);
      gl.uniform1f(u.uTime, time);
      gl.uniform3fv(u.uLook, look);
      gl.bindVertexArray(array);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, count);
    };
    const { fall, through } = this;
    if (this.#falls) fly(this.#sparks, fall.time, fall.light, [LOOK.fall.light, LOOK.fall.width, LOOK.fall.glow]);
    if (through > 0 && through < 1 && this.light > 0) {
      if (!this.#through) this.#scatter();
      fly(this.#through, through * LOOK.through.seconds, gain, LOOK.through.look);
    }
    if (this.light <= 0 || !this.count || this.collapse >= 1) {
      gl.bindVertexArray(null);
      gl.disable(gl.BLEND);
      return;
    }
    const { grid } = this;
    const [ox, oy, oz] = grid.origin, [nx, ny, nz] = grid.normal;
    const size = 0.5 * frame.proj[5] * frame.height;
    const high = (frame.eye[0] - ox) * nx + (frame.eye[1] - oy) * ny + (frame.eye[2] - oz) * nz;
    // Seen straight from above all boards are equally large. As long as they are boards there is no point to draw.
    const { view } = frame;
    const level = view[2] * nx + view[6] * ny + view[10] * nz > 0.9999;
    const board = (grid.size * size) / (Math.max(high, 1e-6) * (frame.height / 900));
    if (this.loose > 0 || !level || board < STAR[0]) {
      const u = use('point');
      const step = Math.max(1, Math.min(15, Math.round(this.step)));
      gl.uniform3fv(u.uEye, frame.eye);
      gl.uniform1f(u.uPx, size);
      gl.uniform1f(u.uHigh, Math.max(Math.abs(high), 16 * grid.size));
      const { from } = LOOK.above;
      gl.uniform1f(u.uWell, this.well);
      gl.uniform1f(u.uSpin, -radians(this.spin));
      gl.uniform1f(u.uAbove, smoothstep(0.42, 0.85, view[2] * nx + view[6] * ny + view[10] * nz) * smoothstep(from[0], from[1], high));
      gl.uniform1f(u.uLoose, this.loose);
      gl.uniform1f(u.uPace, 1 / (60 * this.seconds));
      gl.uniform3fv(u.uOrigin, grid.origin);
      gl.uniform3fv(u.uRight, grid.right);
      gl.uniform3fv(u.uTowards, grid.towards);
      gl.uniform3f(u.uAhead, -view[2], -view[6], -view[10]);
      gl.uniform1f(u.uTile, grid.size);
      gl.uniform1f(u.uSpent, this.spent);
      gl.uniform1f(u.uOut, DISC.radius * Math.sqrt(1 + (LOOK.onwards.times - 1) * this.copies) * (1 + 5 * this.copies ** 3));
      gl.uniform1i(u.uStep, step);
      gl.uniform1f(u.uLight, gain * step ** 0.7);
      gl.bindVertexArray(this.#points);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.#buffer);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 16 * step, 0);
      // Beyond our games there is no tile, and none is read.
      gl.bindBuffer(gl.ARRAY_BUFFER, this.#tiles);
      const inGrid = this.loose < 1;
      if (inGrid) {
        gl.enableVertexAttribArray(1);
        gl.vertexAttribPointer(1, 2, gl.SHORT, false, 4 * step, 0);
      } else gl.disableVertexAttribArray(1);
      const points = this.count + (this.copies > 0 && !inGrid ? LOOK.onwards.points : 0);
      gl.drawArrays(gl.POINTS, 0, Math.floor(points / step));
      gl.bindBuffer(gl.ARRAY_BUFFER, null);
    }
    gl.bindVertexArray(null);
    gl.disable(gl.BLEND);
  }
}
