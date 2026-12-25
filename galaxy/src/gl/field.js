// The field of games: one point of light for every game the small network was
// trained on, a wide flat plain around the dark clearing in which that network
// comes to be; and the light that falls from them into the middle. A light pass.
//
// Where a game lies follows from its number alone. The places are worked out
// once on the graphics card (`BAKE_VS`) and kept there; `placed` is the same in
// JavaScript, for counting.

import { clamp01, program, smoothstep } from './util.js';

const DISC = {
  centre: [3, 0, 0],
  tilt: 8, // degrees: the far side stands higher
  roll: -3, // and the right side lower
  hole: 28, // radius of the clearing
  // How the games thin out with the distance r from the middle: as
  // (1 + (r^2 - hole^2) / reach^2) ^ -4. There is no edge; half lie within 76.
  reach: 140,
  radius: 90,
  thick: 0.34, // spread off the plane
  // The first game: distance from the middle, angle in degrees.
  first: { radius: 41, angle: 103 },
};
/** So wide is the sheet of a game that is near enough to be one (swarm.js). */
export const SHEET = 0.19;
/** Pixels: narrower than the first a sheet is only a point, wider than the second only a sheet. */
export const HANDOVER = [28, 80];
/** So many games are sheets. */
export const SHEETS = 48;

const LOOK = {
  size: 0.0085, // radius of a point
  least: 0.85, // pixels, of radius
  most: 8,
  fades: 0.95, // power by which light falls once a point is smaller than that
  light: 2.7,
  near: [0.4, 0.8, 1.0],
  far: [0.03, 0.14, 0.95],
  ground: [[0.02, 0.5, 0.62], [0.03, 0.24, 1.0]], // of the many fine ones: teal to blue
  draw: [0.05, 0.62, 0.95],
  white: [1.0, 0.8, 0.55],
  black: [0.42, 0.2, 1.0],
  spent: 0.22, // light left when it has been used
  fall: { slots: 1536, seconds: [3.4, 5.4], first: 3.2, glide: 0.6, light: 0.8, width: 1.0 },
  // The field going on, when many times as many games are meant. Of those only
  // `points` are drawn, about one for sixty; each shines for `each` of them.
  onwards: { points: 1300000, from: 72, to: 560, times: 36, each: 40 },
  // The first sheets stand along the way of the camera, which draws back from
  // the first one: up to so far away, so far beside it.
  way: { turned: 38, rise: [5, 11], far: [0.44, 46], last: 8, beside: [0.3, 0.075], wide: 1.6, high: 0.85 },
  // The others light up once the sheets are there: at `front` r those within sqrt(r^2 - after^2).
  after: 7,
};

const TAU = 2 * Math.PI;
const PICTURE = 1440;
const STRANDS = 64;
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
const WAVES = Array.from({ length: 14 }, (_, i) => {
  const a = 9 * 1.36 ** i;
  const slant = 0.16 + 0.85 * (hashed(31 * i + 5) - 0.5);
  return [a, Math.round(a * slant), TAU * hashed(31 * i + 9), i < 9 ? 0.4 : 0.3];
});

const FIRST = [DISC.first.radius * Math.cos(radians(DISC.first.angle)), DISC.first.radius * Math.sin(radians(DISC.first.angle)), 0];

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

// ---- The first sheets ----

const R = [Math.cos(radians(DISC.first.angle)), Math.sin(radians(DISC.first.angle))];
const S = [R[1], -R[0]]; // at right angles to that, to the right for whoever looks from there to the middle
const turned = radians(LOOK.way.turned);
const TOWARDS = [0, 1].map((k) => R[k] * Math.cos(turned) + S[k] * Math.sin(turned));
const BESIDE = [TOWARDS[1], -TOWARDS[0]];
const inScene = (a, b, c = 0) => U.map((u, k) => a * u + b * V[k] + c * W[k]);

/** The directions of all sheets: along the files, from White to Black, and towards the viewer. */
export const FACING = { right: inScene(...BESIDE), up: [...W], normal: inScene(...TOWARDS) };

/** The way of the camera, `far` from the first sheet: along its normal, rising a little. In the field's own directions. */
function wayAt(far) {
  const { rise, far: [from, to] } = LOOK.way;
  const up = radians(mix(...rise, clamp01(Math.log(Math.max(far, from) / from) / Math.log(to / from))));
  return [FIRST[0] + far * Math.cos(up) * TOWARDS[0], FIRST[1] + far * Math.cos(up) * TOWARDS[1], far * Math.sin(up)];
}

/** Of every sheet: its place, and at which front it lights up. */
const STANDING = Array.from({ length: SHEETS }, (_, k) => {
  if (k === 0) return { at: FIRST, front: 0 };
  const { last, beside, wide, high } = LOOK.way;
  const far = last * (k / (SHEETS - 1)) ** 1.55;
  const angle = 0.5 + k * 2.399963;
  const off = beside[0] + beside[1] * far;
  const [x, y, z] = wayAt(far);
  const a = off * wide * Math.cos(angle), b = off * high * Math.sin(angle);
  return { at: [x + a * BESIDE[0], y + a * BESIDE[1], z + b], front: 0.62 + (LOOK.after - 0.62) * (far / last) ** 0.9 };
});

/** The place of sheet k in the scene. */
export const placeOf = (k) => world(...STANDING[k].at);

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
    // The field going on: evenly, with a soft beginning and single ones far beyond its end.
    float k = float(number - uGames) / ${num(LOOK.onwards.points)};
    r = sqrt(mix(${num(LOOK.onwards.from ** 2)}, ${num(LOOK.onwards.to ** 2)}, k));
    r *= 1.0 + 1.6 * pow(hashed(number * 5u + 1u), 5.0);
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
  return 1.0 - pow(t, 2.3);
}
`;

// Runs once for every point: its place, and result (0 draw, 1 White, 2 Black) + when its light is used up, 0..1.
const BAKE_VS = `${PLACE}
uniform vec3 uSheets[${SHEETS}];
uniform highp usampler2D uResults;
out vec4 vPlace;
void main() {
  uint number = uint(gl_VertexID);
  vPlace.xyz = inScene(number < ${SHEETS}u ? uSheets[number] : inField(number));
  uint result = 0u;
  float order = hashed(number * 7u + 9u);
  if (number < uGames) {
    uint four = texelFetch(uResults, ivec2(int((number >> 2u) & 2047u), int(number >> 13u)), 0).r;
    result = (four >> ((number & 3u) * 2u)) & 3u;
    // From the shore outwards, not too strictly.
    order = mix(float(number) / float(uGames), order, 0.2);
  }
  vPlace.w = float(result > 2u ? 0u : result) + clamp(order, 0.0, 0.999);
  gl_Position = vec4(0.0);
}`;

const POINT_VS = `${PLACE}
layout(location = 0) in vec4 aPlace;
uniform mat4 uViewProj;
uniform vec3 uEye;
uniform float uPx, uScale, uLight, uFront, uRim, uSpent, uOut;
uniform int uStep, uLit;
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
  if (id < ${SHEETS}) {
    if (id >= uLit) return;
  } else if (ours) {
    float away = distance(place, ${vec(placeOf(0))});
    if (away > uFront) return;
    flare = exp((away - uFront) / uRim);
  } else {
    float away = distance(place, CENTRE) * (0.86 + 0.28 * hashed(number * 7u + 13u));
    if (away > uOut) return;
    flare = 0.6 * exp((away - uOut) / (0.05 * uOut));
    // Of those close to the lens some are large, so that one feels how far it all reaches.
    size *= ${num(Math.sqrt(LOOK.onwards.each))} * (hashed(number * 7u + 15u) < 0.014 ? 4.0 : 1.0);
  }
  float left = uCollapse > 0.0 ? leftOf(number, distance(place, CENTRE)) : 1.0;
  if (left <= 0.0) return;
  if (left < 1.0) {
    place = mix(CENTRE, place, left);
    // The closer together they come, the less each one shines.
    light *= pow(left, 0.85);
  }
  vec4 at = uViewProj * vec4(place, 1.0);
  if (at.w < 0.03) return;
  gl_Position = at;

  // A few bright ones, and ever more fine ones.
  float one = hashed(number * 7u + 5u);
  float own = min(0.085 / pow(one + 0.00002, 0.62), 22.0);
  // Close to the eye white-blue, towards the horizon deep blue, and there into the dark.
  float high = max(abs(dot(uEye - CENTRE, W)), 2.0);
  float deep = at.w / high;
  float result = floor(aPlace.w);
  vec3 tint = result < 0.5 ? ${vec(LOOK.draw)} : result < 1.5 ? ${vec(LOOK.white)} : ${vec(LOOK.black)};
  // The bright ones show how their game ended, the fine ones hardly.
  vec3 ground = mix(${vec(LOOK.ground[0])}, ${vec(LOOK.ground[1])}, hashed(number * 7u + 6u));
  tint = mix(ground, tint, ours ? 0.16 + 0.84 * smoothstep(0.25, 1.2, own) : 0.0);
  tint = mix(tint, ${vec(LOOK.near)}, 0.22 * exp(-deep * 0.25) + 0.1 * smoothstep(1.0, 8.0, own));
  tint = mix(tint, ${vec(LOOK.far)}, 0.8 * smoothstep(3.0, 24.0, deep));
  light /= 1.0 + pow(deep / 26.0, 3.0);
  light *= mix(1.0, ${num(LOOK.spent)}, smoothstep(0.0, 0.03, uSpent * 1.03 - fract(aPlace.w)));

  float pixels = size * sqrt(own) * uPx / at.w * (1.0 + flare);
  if (id < ${SHEETS}) light *= 1.0 - smoothstep(${num(HANDOVER[0])}, ${num(HANDOVER[1])}, ${num(SHEET)} * uPx / (at.w * uScale));
  if (ours) {
    // From very far away many share a pixel: fewer are drawn there, each for several.
    float drawn = mix(1.0, 0.3, smoothstep(250.0, 420.0, at.w));
    if (hashed(number * 7u + 17u) > drawn) { gl_Position = vec4(2.0, 2.0, 0.0, 1.0); return; }
    light /= drawn;
  }
  float least = ${num(LOOK.least)} * uScale;
  float thin = min(1.0, pixels / least);
  vCore = clamp(pixels, least, ${num(LOOK.most)} * uScale);
  light *= pow(thin, ${num(LOOK.fades)}) * mix(own, 0.5, smoothstep(least, 5.0 * least, pixels));
  if (light < 0.0012) { gl_Position = vec4(2.0, 2.0, 0.0, 1.0); return; }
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

const FALL_VS = `${PLACE}
uniform mat4 uViewProj;
uniform vec2 uSize;
uniform float uScale, uLight, uClock, uRate, uStart;
uniform vec3 uTargets[${STRANDS}];
out vec3 vColour;
out float vSide;
flat out float vWidth;
void main() {
  gl_Position = vec4(2.0, 2.0, 0.0, 1.0);
  vColour = vec3(0.0);
  vSide = 0.0;
  vWidth = 1.0;
  uint slot = uint(gl_InstanceID);
  // The first ones come singly and from everywhere, the later ones thicken the streams.
  float rank = float(slot) / ${num(LOOK.fall.slots)};
  float on = slot == 0u ? 1.0 : smoothstep(rank, rank + 0.004 + 0.2 * rank, uRate * uRate * 1.25);
  if (on <= 0.0 || uClock < uStart) return;
  uint stream = slot % ${STRANDS}u;
  // The very first leaves at uStart; whoever would have left before then has not.
  float seconds = slot == 0u ? ${num(LOOK.fall.first)} : mix(${LOOK.fall.seconds.map(num).join(', ')}, hashed(slot * 5u + 1u));
  float turn = (uClock - uStart) / seconds - (slot == 0u ? 0.0 : hashed(slot * 5u + 2u));
  if (turn < 0.0) return;
  uint round_ = uint(floor(turn));
  if (slot == 0u && round_ > 0u) on = smoothstep(0.0, 0.02, uRate);
  float way = fract(turn);
  uint seed = slot * 7919u + round_ * 104729u;

  // Games of one neighbourhood: numbers these far apart lie close together.
  uint number = uint(hashed(stream * 11u + 3u) * 0.86 * float(uGames));
  number += uint(hashed(seed + 1u) * 4.0) * 10946u + uint(hashed(seed + 2u) * 4.0) * 17711u + uint(hashed(seed + 3u) * 3.0) * 6765u;
  vec3 from = slot == 0u && round_ == 0u ? ${vec(placeOf(0))} : inScene(inField(number));
  vec3 to = uTargets[stream];

  float first = slot == 0u && round_ == 0u ? 2.4 : 1.0;
  float t = float(gl_VertexID >> 1);
  float side = float(gl_VertexID & 1) * 2.0 - 1.0;
  float head = pow(way, 2.4), tail = pow(max(way - 0.022 * first, 0.0), 2.4);
  vec4 a = uViewProj * vec4(mix(from, to, tail), 1.0), b = uViewProj * vec4(mix(from, to, head), 1.0);
  if (a.w < 0.1 || b.w < 0.1) return;
  vec2 along = (b.xy / b.w - a.xy / a.w) * uSize;
  float long_ = length(along);
  along = long_ > 1e-4 ? along / long_ : vec2(1.0, 0.0);
  vec4 at = mix(a, b, t);
  vWidth = ${num(LOOK.fall.width)} * uScale * min(first, 1.7);
  vSide = side * (0.5 * vWidth + 1.0);
  at.xy += vec2(-along.y, along.x) * vSide * 2.0 / uSize * at.w;
  gl_Position = at;
  vColour = mix(vec3(0.05, 0.32, 1.0), vec3(0.28, 0.72, 1.0), first > 1.0 ? 1.4 : way * way) * t * on * uLight * ${num(LOOK.fall.light)}
    * smoothstep(0.0, 0.15, way) * (0.5 + way) * (1.0 - smoothstep(0.0, 0.2, uCollapse)) * first;
}`;

const FALL_FS = `
in vec3 vColour;
in float vSide;
flat in float vWidth;
out vec4 outColour;
void main() {
  float cover = clamp(0.5 * vWidth + 0.5 - abs(vSide), 0.0, 1.0) * min(vWidth, 1.0);
  outColour = vec4(vColour * cover, 0.0);
}`;

const BINS = 2048;
const SPAN = [Math.log(0.02), Math.log(3000)];
const binOf = (away) => Math.max(1, Math.min(BINS, Math.ceil(((Math.log(away + 1e-9) - SPAN[0]) * BINS) / (SPAN[1] - SPAN[0]))));
const awayOf = (bin) => Math.exp(SPAN[0] + (bin * (SPAN[1] - SPAN[0])) / BINS);

/** How many of `count` games lie within the end of each bin of distance from the first one, the sheets left out. */
function census(count) {
  const bins = new Float64Array(BINS + 1);
  const at = [0, 0, 0];
  const away = (n) => {
    placed(n, count, at);
    return Math.hypot(at[0] - FIRST[0], at[1] - FIRST[1], at[2] - FIRST[2]);
  };
  // Close by every one counts; to find those only the ones that start near there need a look.
  const close = 5, reach = close + 9;
  const { hole, first, reach: wide } = DISC;
  const numberAt = (r) => count * (1 - (1 + (Math.max(r, hole) ** 2 - hole ** 2) / wide ** 2) ** -3);
  const middle = Math.round((radians(first.angle) / TAU) * 4294967296);
  const spread = ((reach / (first.radius - reach)) / TAU) * 4294967296;
  for (let n = Math.max(SHEETS, Math.floor(numberAt(first.radius - reach))); n < numberAt(first.radius + reach); n++) {
    if (Math.abs((Math.imul(n, 0x9e3779b1) >>> 0) - middle) > spread) continue;
    const d = away(n);
    if (d < close) bins[binOf(d)]++;
  }
  // Farther away one in eight speaks for the others.
  const every = 8;
  for (let n = SHEETS; n < count; n += every) {
    const d = away(n);
    if (d >= close) bins[binOf(d)] += every;
  }
  let sum = 0;
  for (let i = 0; i <= BINS; i++) bins[i] = sum += bins[i];
  for (let i = 0; i <= BINS; i++) bins[i] *= (count - SHEETS) / sum;
  return bins;
}

export class FieldPass {
  #gl;
  #programs;
  #empty;
  #points = null; // vertex array
  #buffer = null;
  #below; // [bin]: games nearer to the first one than its end
  #targets = new Float32Array(3 * STRANDS); // where they are now, on their way from the last ones to the next
  #from = new Float32Array(3 * STRANDS);
  #to = new Float32Array(3 * STRANDS);
  #since = null;

  constructor(gl) {
    this.#gl = gl;
    /** How many games are lit: first the sheets, then all others, the nearest to the first one first. */
    this.shown = 0;
    /** 0..1: the share of them whose light has been used, from the shore outwards. */
    this.spent = 0;
    /** 0..1: the field goes on beyond them, until it is 36 times as many. */
    this.copies = 0;
    /** 0..1: everything falls into the middle; at 1 nothing is left. */
    this.collapse = 0;
    this.clock = 0;
    this.light = 1;
    /** Only one point in so many (at most 15), for slow machines; each then shines for all of them. */
    this.step = 1;
    this.count = 0;
    this.strands = STRANDS;
    this.centre = [...DISC.centre];
    /** Upwards, off the plane. */
    this.normal = [...W];
    this.hole = DISC.hole;
    /** Within it lie most games; there is no edge. */
    this.radius = DISC.radius;
    /** The place of the first game. */
    this.first = placeOf(0);
    /** Seconds the very first spark flies, to target(0). */
    this.flight = LOOK.fall.first;

    const self = this;
    this.fall = {
      /** 0..1: how much light falls into the middle. */
      rate: 0,
      /** The second of the clock at which the very first spark leaves. */
      start: 0,
      /** (k) => [x, y, z] for k below `strands`, read at once. */
      set target(f) { self.#aim(f); },
    };
    this.#aim(() => DISC.centre);
    this.#from.set(this.#to);

    this.#programs = { point: program(gl, POINT_VS, POINT_FS), fall: program(gl, FALL_VS, FALL_FS) };
    this.#empty = gl.createVertexArray();
  }

  get hidden() {
    return this.light <= 0 || !this.count || this.collapse >= 1;
  }

  #aim(target) {
    this.#from.set(this.#targets);
    for (let k = 0; k < STRANDS; k++) this.#to.set(target(k), 3 * k);
    this.#since = this.clock;
  }

  /** `results`: 2 bits for every game, as tools/training/results.py writes them. */
  setGames(count, { results = null } = {}) {
    this.count = count;
    this.#below = census(count);
    this.#bake(results);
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

    const { program: handle, uniforms: u } = program(gl, BAKE_VS, 'out vec4 none; void main() { none = vec4(0.0); }', ['vPlace']);
    const total = this.count + LOOK.onwards.points;
    if (this.#buffer) gl.deleteBuffer(this.#buffer);
    this.#buffer = gl.createBuffer();
    gl.bindBuffer(gl.TRANSFORM_FEEDBACK_BUFFER, this.#buffer);
    gl.bufferData(gl.TRANSFORM_FEEDBACK_BUFFER, 16 * total, gl.STATIC_DRAW);
    gl.bindBuffer(gl.TRANSFORM_FEEDBACK_BUFFER, null);
    const feedback = gl.createTransformFeedback();
    gl.useProgram(handle);
    gl.uniform1ui(u.uGames, this.count);
    gl.uniform3fv(u.uSheets, STANDING.flatMap(({ at }) => at));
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

  /**
   * How many games are lit when the front stands at `radius`: `shown =
   * within(radius)`. The sheets light up along the way, by 7; from there on the
   * front soon is as far from the first game as `radius` says.
   */
  within(radius) {
    const { after } = LOOK;
    if (radius <= after) {
      let k = 1;
      while (k < SHEETS && STANDING[k].front <= radius) k++;
      if (k === SHEETS) return SHEETS;
      const before = STANDING[k - 1].front;
      return k + clamp01((radius - before) / (STANDING[k].front - before));
    }
    const away = Math.sqrt(radius * radius - after * after);
    const at = ((Math.log(away) - SPAN[0]) * BINS) / (SPAN[1] - SPAN[0]);
    if (at >= BINS - 1) return this.count;
    if (at < 1) return SHEETS;
    const i = Math.floor(at);
    return Math.min(this.count, SHEETS + mix(this.#below[i], this.#below[i + 1], at - i));
  }

  /** So far from the first game the last one of `shown` lies, the sheets not counted. */
  #frontOf(shown) {
    if (shown >= this.count) return 1e6;
    const wanted = shown - SHEETS;
    if (wanted <= 0) return 0;
    const bins = this.#below;
    let low = 0, high = BINS;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (bins[middle] < wanted) low = middle + 1;
      else high = middle;
    }
    const before = low ? bins[low - 1] : 0;
    return awayOf(low - 1 + (wanted - before) / Math.max(1e-6, bins[low] - before));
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
    if (this.shown > 0) {
      const u = use('point');
      const step = Math.max(1, Math.min(15, Math.round(this.step)));
      const front = this.#frontOf(this.shown);
      gl.uniform3fv(u.uEye, frame.eye);
      gl.uniform1f(u.uPx, 0.5 * frame.proj[5] * frame.height);
      gl.uniform1f(u.uFront, front);
      gl.uniform1f(u.uRim, 0.06 * front + 0.02);
      gl.uniform1i(u.uLit, Math.floor(this.shown));
      gl.uniform1f(u.uSpent, this.spent);
      gl.uniform1f(u.uOut, DISC.radius * Math.sqrt(1 + (LOOK.onwards.times - 1) * this.copies) * (1 + 1.6 * this.copies ** 3));
      gl.uniform1i(u.uStep, step);
      gl.uniform1f(u.uLight, gain * step ** 0.7);
      gl.bindVertexArray(this.#points);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.#buffer);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 16 * step, 0);
      const points = this.shown <= SHEETS ? SHEETS : this.count + (this.copies > 0 ? LOOK.onwards.points : 0);
      gl.drawArrays(gl.POINTS, 0, Math.floor(points / step));
      gl.bindBuffer(gl.ARRAY_BUFFER, null);
    }
    const { rate, start } = this.fall;
    if (this.clock >= start && (rate > 0 || this.clock < start + this.flight)) {
      const u = use('fall');
      gl.uniform2f(u.uSize, frame.width, frame.height);
      gl.uniform1f(u.uLight, gain);
      gl.uniform1f(u.uClock, this.clock);
      gl.uniform1f(u.uRate, rate);
      gl.uniform1f(u.uStart, start);
      // New targets are glided to, so that no spark in flight jumps.
      const k = smoothstep(0, LOOK.fall.glide, Math.abs(this.clock - this.#since));
      for (let i = 0; i < this.#targets.length; i++) this.#targets[i] = mix(this.#from[i], this.#to[i], k);
      gl.uniform3fv(u.uTargets, this.#targets);
      gl.bindVertexArray(this.#empty);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, LOOK.fall.slots);
    }
    gl.bindVertexArray(null);
    gl.disable(gl.BLEND);
  }
}
