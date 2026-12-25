// The search tree, drawn as light. Every line leads to one position, every
// point is one. At nearly all of them the network was run once: that is the
// flash, first in the network's own light, then in the colour of the value.
// Values run back to the root. Where the search met a position again there is no
// flash, but now and then a thread to the twin.
//
// What stands is worked out in the vertex shader from a few numbers per node
// and the clock. What acts (a try running out along its line, a score that
// flares, a refutation in red, a bolt in blue) comes from lists of events in the
// order of their time; only the last moments of each are drawn, and when too much
// happens at once only a chosen part of it: of the runs a fair sample, of the
// refutations and bolts those with the most nodes under them.

import { LOOK as BODY } from './galaxy.js';
import { ROOT } from '../search/layout.js';
import { UNSCORED } from '../search/trace.js';
import { clamp01, firstUse, hash, program, smoothstep } from './util.js';

/** Everything there is to tune. Light is linear, seconds are those of the picture, widths are pixels of the screen. */
export const LOOK = {
  colour: {
    red: [1.0, 0.055, 0.085], // refuted
    bolt: [0.03, 0.26, 1.0], // the best line, or a strong branch, is visited again
    ice: [0.5, 0.82, 1.0], // the best line where its pulse is
    deep: [0.06, 0.46, 1.0], // and where it is not
    white: [0.95, 0.98, 1.0], // the orb after a move of White, after one of Black
    black: [0.42, 0.24, 1.45],
    even: [0.8, 0.9, 1.0], // a value of nothing
    good: [[1.0, 0.83, 0.58], [1.0, 0.74, 0.43]], // good for White: a little, very
    bad: [[0.56, 0.3, 1.7], [0.46, 0.2, 1.85]], // good for Black
  },

  // A new line shoots across in at most `slow`, at least `fast` seconds, else in this part of the time until the next try.
  step: { slow: 0.46, fast: 0.055, part: 0.85 },

  lines: {
    width: [1.0, 1.4], // half the soft profile: leaves, the largest branches
    alive: [0.028, 0.4], // light while the engine still comes back to it
    dark: [0.019, 0.275], // and after it has left for good
    power: 2.0, // from leaf to largest branch
    fade: 0.7, // seconds from the one to the other
    fresh: 0.55, // extra light of a line that has just been drawn
    cool: 0.55, // seconds
    calm: 40, // lines a second from which that light is shared
    refuted: 0.85, // light left of a refuted one
    few: [0.13, 6000], // more light for all as long as there are fewer than so many
  },

  points: { radius: [0.9, 2.1], alive: [0.1, 1.0], dark: [0.068, 0.68], near: [1.6, 1.25] }, // near by they have so many times the light and the size

  // For a camera inside the tree, in scene units. From `far` on things begin to be close, at `close` they are;
  // a node is then a star of this light and with a core of so many pixels (leaf, largest), a thread so many times brighter.
  // What is nearer than `gone[1]` fades, at `gone[0]` it is no longer there.
  inside: { far: 4.5, close: 0.4, point: [2.1, 3.8], core: [1.5, 3.3], line: 3.2, gone: [0.1, 0.27] },

  // While tries can be followed one by one, up to the first pace, they are so much brighter and larger.
  single: { pace: [3, 60], light: 1.0, size: 1.3 },

  // What acts. `budget`: so many at the same time, before they are chosen.
  runs: { light: [1.5, 0.6], linger: 0.26, budget: 1700, seconds: 1.1 },
  // The network, once: a small star in the colour of the value. Seconds to rise, until it has been brightest, until it
  // is gone; light and radius (pixels) of a single one and in a crowd, while it is young and as it glows out; the size
  // of its glow in radii; so many at once in a crowd, few and clear, those good for Black so many times more likely, being rare; fewer, down to that part, where the search
  // stays within less than so many scene units, or they would run into one white patch; how much of the value's colour a point keeps.
  flash: { rise: 0.08, young: 0.25, gone: 1.25, light: { young: [9, 7], old: [2.6, 1.7] }, radius: { young: [4.6, 3.5], old: [2.6, 1.8] }, reach: 7, halo: 0.085, budget: 620, violet: 1.8, spread: [1.3, 0.3], keep: [0.85, 0.12] },
  // While it storms the branches step back behind the flashes: by so much, between these paces.
  storm: { less: 0.36, pace: [40, 400] },
  value: { full: 160, side: 2 }, // centipawns: about where the colour is full, and from where on it is clearly one of the two
  // Values on their way back: seconds from the tip to the root, after which time they set off, length of the light in
  // parts of the way, light of a single one and in a crowd, so many at once.
  back: { seconds: 1.5, after: 0.45, tail: 0.3, light: [1.5, 0.55], budget: 26, width: 1.35, orb: 0.45 },
  // A thread to a position met before. `apart`: each comes so many times later than the one before; seconds until it
  // has reached the twin, until its light is back, until it is gone; the shortest and longest in scene units; how far
  // it swings out, in parts of its length, so that nobody takes it for a branch.
  threads: { apart: 1.8, there: 0.45, back: 1.05, gone: 1.6, length: [0.5, 4.5], light: 0.7, lent: 2.6, bow: 0.13, steps: 14 },
  // The first points of all, for which the scene opens the whole network: light, radius in pixels.
  firsts: { light: [3.6, 1.1], radius: [4.6, 2.2], most: 8, back: 2.6 },
  cuts: { light: 2.6, there: 0.13, gone: 0.36, budget: 12, width: 1.6, point: 2.1, last: [0.8, 0.4] }, // seconds until the flash has reached the parent, until all of it is gone; from this part of the search on its light goes down to that, so that the end belongs to the best line
  bolts: { light: 5, head: 0.4, tail: 0.42, budget: 5, least: 0.003, width: 1.6 }, // `least`: part of all nodes that has to be under a branch
  wave: { light: 2.4, seconds: 1.1, tail: 0.1, least: 0.35 }, // of every new iteration

  // An orb at every position of the best line: radius in scene units, least and largest in pixels; how large it is
  // while the search runs; so much brighter when the pulse passes.
  beads: { radius: 0.042, least: 3.6, most: 12, running: 0.8, light: 1.5, halo: 0.1, reach: 3, kindle: 1.3 },
  // `pulse`: seconds from the root to the tip, seconds of rest, its width in parts of the way, its light.
  best: { width: 1.7, light: 1.45, tone: 0.3, seconds: 0.4, fade: 0.3, head: 1.2, hush: 0.7, pulse: { way: 4, rest: 2, width: 0.13, light: 0.9 } },

  orb: { radius: 0.08, least: 5, most: 17, light: 1.6, halo: 0.13, reach: 3.5, kindle: 0.6, cool: 0.6 }, // at the root; scene units, pixels
  trail: { width: 1.25, light: 0.8, fade: 0.55, gone: [14, 90], events: 6 }, // the moves on the engine's board at this moment; not shown above that pace

  score: { full: 500, tint: 0.62 }, // centipawns

  focus: { seconds: 0.5, rest: 0.14, path: 1.7, replies: 0.5, width: [1.15, 1.6], point: 3 },

  pick: { radius: 12, important: 0.55 }, // how much of the radius importance is worth
};

const RECORD = 16; // words per line: two ends, first and last moment, gaps to four ancestors, iterations, kind, way at both ends
const EVENT = 13; // words per event: two ends, entered, shown, gaps, kind
const PATH = 15; // words per step of a principal variation
const BOLT = 10; // words per step of a bolt: two ends, way at both ends (0..1), time, size
const TRAIL = 8;
const FLOW = 13; // words per step of a light on its way: two ends, way at both ends, where the light is, how strong, its colour
const GLOW = 8; // words per point of its own: place, light, colour, radius
const MOST_FLOW = 4096;
const MOST_GLOW = 64;
const GAPS = [1, 3, 7, 14]; // ancestors a line may have to wait for
const NEVER = 1e9;
const MOST_TRAIL = 512;

const num = (x) => (Number.isInteger(x) ? x.toFixed(1) : String(x));
const vec = (v) => `vec${v.length}(${v.map(num).join(', ')})`;
const between = ([a, b], t) => `mix(${num(a)}, ${num(b)}, ${t})`;

const COMMON = `
uniform mat4 uViewProj;
uniform vec2 uSize;  // pixels
uniform vec2 uDepth; // distance of the nearest part of the tree, and from there to the farthest
uniform float uClock, uPace, uStep, uLight, uReveal, uDim, uFine, uGrow;
uniform float uSingle; // 1 while tries come one by one, 0 when they come in crowds
const vec3 TEAL = ${vec(BODY.colour.teal)}, CYAN = ${vec(BODY.colour.cyan)}, BLUE = ${vec(BODY.colour.blue)};
const vec3 VIOLET = ${vec(BODY.colour.violet)}, WHITE = ${vec(BODY.colour.white)};
const vec3 RED = ${vec(LOOK.colour.red)}, BOLT = ${vec(LOOK.colour.bolt)}, ICE = ${vec(LOOK.colour.ice)}, DEEP = ${vec(LOOK.colour.deep)};

float depthOf(float w) { return clamp((w - uDepth.x) / uDepth.y, 0.0, 1.0); }
float depthLight(float d) { return ${num(BODY.depth.light[0])} * pow(${num(BODY.depth.light[1] / BODY.depth.light[0])}, d); }
vec3 depthTint(vec3 tint, float d) {
  tint = mix(tint, WHITE, ${num(BODY.depth.white)} * (1.0 - d) * (1.0 - d));
  return mix(tint, BLUE * 0.75, ${num(BODY.depth.blue)} * d);
}
/** 0..1: how close to the eye something is, for a camera inside the tree. */
float closeTo(float w) { return 1.0 - smoothstep(${num(LOOK.inside.close)}, ${num(LOOK.inside.far)}, w); }
/** Teal where White is ahead, violet where Black is; what is even is blue. */
vec3 scoreTint(float score) {
  float s = (score * 255.0 - 128.0) / 127.0;
  vec3 even = mix(CYAN, BLUE, 0.35);
  return mix(even, s > 0.0 ? TEAL : VIOLET * 1.25, ${num(LOOK.score.tint)} * abs(s));
}
/** The colour of a value: warm white where White is better, violet where Black is. */
vec3 valueTint(float value) {
  float s = (value * 255.0 - 128.0) / 127.0, much = pow(abs(s), 0.6);
  vec3 side = s > 0.0 ? mix(${LOOK.colour.good.map(vec).join(', ')}, much) : mix(${LOOK.colour.bad.map(vec).join(', ')}, much);
  return mix(${vec(LOOK.colour.even)}, side, min(abs(s) * ${num(LOOK.value.full / LOOK.value.side)}, 1.0));
}
/** Seconds a line has to wait until the lines before it have arrived. */
float waiting(vec4 gaps) {
  vec4 wait = ${vec(GAPS)} * uStep - gaps / uPace;
  return max(max(max(wait.x, wait.y), max(wait.z, wait.w)), 0.0);
}
float arrive(float x) { x = 1.0 - clamp(x, 0.0, 1.0); return 1.0 - x * x; }
`;

/** One straight line between two places as a ribbon `reach` pixels to each side, cut off before the eye. */
const RIBBON = `
vec4 ribbon(vec3 a, vec3 b, float t, float side, float reach) {
  vec4 p = uViewProj * vec4(a, 1.0), q = uViewProj * vec4(b, 1.0);
  const float NEAR = ${num(LOOK.inside.gone[0] * 0.9)};
  if (p.w < NEAR && q.w < NEAR) return vec4(2.0, 2.0, 2.0, 1.0);
  if (p.w < NEAR) p = mix(p, q, (NEAR - p.w) / (q.w - p.w));
  if (q.w < NEAR) q = mix(q, p, (NEAR - q.w) / (p.w - q.w));
  vec2 dir = (q.xy / q.w - p.xy / p.w) * uSize;
  dir /= max(length(dir), 1e-6);
  vec4 clip = t < 0.5 ? p : q;
  clip.xy += vec2(-dir.y, dir.x) * side * reach * uGrow * 2.0 / uSize * clip.w;
  return clip;
}
`;
const CORNER = `
  float t = float(gl_VertexID >> 1);
  float side = float(gl_VertexID & 1) * 2.0 - 1.0;`;
const SINGLE = `(1.0 + ${num(LOOK.single.light)} * uSingle)`;
const NOWHERE = 'gl_Position = vec4(2.0, 2.0, 2.0, 1.0);';

/** Whatever comes too near to the eye fades out. */
const FADE = `
float fade() { return smoothstep(${num(LOOK.inside.gone[0])}, ${num(LOOK.inside.gone[1])}, 1.0 / gl_FragCoord.w); }
`;

/** `covers`: it hides what is behind it as far as it is bright. Red on blue would be violet otherwise. */
const lineFs = (covers) => `
${FADE}
in vec4 vGlow;
out vec4 color;
void main() {
  float q = 1.0 - vGlow.w * vGlow.w;
  color = vec4(vGlow.rgb, ${covers ? 'min(1.0, vGlow.r)' : '0.0'}) * (q * q * fade());
}`;
const LINE_FS = lineFs(false);

const pointFs = (covers) => `
${FADE}
in vec4 vGlow; // light, pixels to the edge in core radii
out vec4 color;
void main() {
  float r = length(gl_PointCoord * 2.0 - 1.0);
  float q = r * vGlow.w;
  float window = max(1.0 - r * r, 0.0);
  color = vec4(vGlow.rgb, ${covers ? 'min(1.0, vGlow.r)' : '0.0'}) * ((0.35 * exp(-1.2 * q * q) + 0.65 * exp(-4.5 * q * q)) * window * fade());
}`;
const POINT_FS = pointFs(false);

/** A small star: a hot core and a soft glow, both in its colour, as the network's own point has them. */
const STAR_FS = `
${FADE}
in vec4 vGlow; // light, how white the core is
out vec4 color;
void main() {
  float r = length(gl_PointCoord * 2.0 - 1.0);
  float q = r * ${num(LOOK.flash.reach)};
  float window = max(1.0 - r * r, 0.0);
  float core = exp(-1.4 * q * q);
  float peak = max(vGlow.r, max(vGlow.g, vGlow.b));
  vec3 light = mix(vGlow.rgb, vec3(peak), vGlow.w * core) * core + vGlow.rgb * (${num(LOOK.flash.halo)} * window * window / (1.0 + 0.55 * q * q));
  color = vec4(light * fade(), 0.0);
}`;

/** The light of what stands: of a line or, with POINT, of the node at its end. */
const standing = (point) => `
${point ? `#define POINT
uniform float uFirsts[${LOOK.firsts.most}]; // those are drawn on their own` : ''}
${COMMON}
${RIBBON}
uniform vec3 uWave[2]; // of the last two iterations: how far along, light, first event
uniform uvec2 uWaveBit;
uniform float uFresh, uFocusEase, uFew, uCalm; // the last: how much of their light the branches keep in the storm
layout(location = 0) in vec3 aFrom;
layout(location = 1) in vec3 aTo;
layout(location = 2) in vec2 aTimes; // entered first, left for good
layout(location = 3) in vec4 aGaps;
layout(location = 4) in uint aSeen; // one bit for each iteration
layout(location = 5) in vec4 aKind; // size, score, refuted, value (0 if the network never ran there)
layout(location = 6) in vec2 aWay;
layout(location = 7) in vec2 aFocus; // before, after
out vec4 vGlow;
void main() {
  float age = (uClock - aTimes.x) / uPace - waiting(aGaps);
  float open = uReveal >= 1.0 ? 1.0 : clamp((uReveal * 1.02 - aWay.x) / max(aWay.y - aWay.x, 1e-4), 0.0, 1.0);
  float grown = min(arrive(age / uStep), open);
  float chosen = mix(aFocus.x, aFocus.y, uFocusEase);
  if (age <= 0.0 || grown <= 0.0 ${point ? '|| age < uStep || open < 1.0' : ''}) { ${NOWHERE} vGlow = vec4(0.0); return; }

  float size = aKind.x;
  float strength = pow(size, ${num(LOOK.lines.power)});
  float left = min((uClock - aTimes.y) / uPace, age - uStep);
  float shut = smoothstep(0.0, ${num(LOOK.lines.fade)}, left);
  float fresh = exp(-max(age - uStep, 0.0) / ${num(LOOK.lines.cool)}) * uFresh;
  float wave = 0.0;
  for (int i = 0; i < 2; i++) {
    if ((aSeen & uWaveBit[i]) == 0u || aTimes.x >= uWave[i].z) continue;
    float behind = uWave[i].x - aWay.y;
    wave += uWave[i].y * (behind > 0.0 ? exp(-behind / ${num(LOOK.wave.tail)}) : smoothstep(-0.02, 0.0, behind));
  }
  float dark = mix(1.0, ${num(LOOK.lines.refuted)}, aKind.z * (1.0 - size));
#ifdef POINT
  float light = mix(${between(LOOK.points.alive, 'strength')}, ${between(LOOK.points.dark, 'strength')} * dark, shut);
  light += (fresh * 0.9 + wave) * (0.3 + size) + 2.0 * uFew;
#else
  ${CORNER}
  float light = mix(${between(LOOK.lines.alive, 'strength')}, ${between(LOOK.lines.dark, 'strength')} * dark, shut);
  light += ${num(LOOK.lines.fresh)} * fresh * (0.35 + 0.65 * size) + ${num(LOOK.wave.light)} * wave * size + uFew * mix(1.0, 0.6, shut * aKind.z);
#endif
  light *= uCalm;
  vec3 tint = scoreTint(aKind.y);
  tint = mix(tint, WHITE, min(0.3 * fresh + 0.25 * wave, 0.4));

#ifdef POINT
  if (aKind.w > 0.0) tint = mix(tint, valueTint(aKind.w), mix(${num(LOOK.flash.keep[1])}, ${num(LOOK.flash.keep[0])}, uSingle));
  for (int i = 0; i < ${LOOK.firsts.most}; i++) if (aTimes.x == uFirsts[i]) light = 0.0;
  vec4 clip = uViewProj * vec4(aTo, 1.0);
#else
  vec4 clip = ribbon(aFrom, mix(aFrom, aTo, grown), t, side, 1.0);
#endif
  float d = depthOf(clip.w);
  tint = depthTint(tint, d);
  light *= depthLight(d) * uFine;
#ifdef POINT
  float close = (1.0 - d) * (1.0 - d);
  light *= mix(1.0, ${num(LOOK.points.near[0])}, close);
  float inside = closeTo(clip.w);
  light = mix(light, ${between(LOOK.inside.point, 'size')} * (0.15 + 0.85 * inside * inside), inside);
  tint = mix(tint, WHITE, 0.5 * inside);
#else
  light *= mix(1.0, ${num(LOOK.inside.line)}, closeTo(clip.w) * (1.0 - size));
#endif
  float path = smoothstep(0.6, 1.0, chosen), near = smoothstep(0.0, 0.5, chosen);
  float picked = mix(${num(LOOK.focus.replies)}, ${num(LOOK.focus.path)}, path);
  light = mix(light, mix(light * ${num(LOOK.focus.rest)}, picked, near), uDim);
  tint = mix(tint, mix(scoreTint(aKind.y), WHITE, 0.2 + 0.6 * path), near * uDim);
#ifdef POINT
  if (clip.w < 0.1) { ${NOWHERE} vGlow = vec4(0.0); return; }
  float radius = ${between(LOOK.points.radius, 'size')} * mix(1.25, 0.8, d) * mix(1.0, ${num(LOOK.points.near[1])}, close) + ${num(LOOK.focus.point - 1)} * 0.5 * near * uDim;
  radius = mix(radius, ${between(LOOK.inside.core, "(0.45 + 0.55 * size) * inside")}, inside);
  gl_Position = clip;
  gl_PointSize = 2.0 * (radius * 1.6 + 0.5) * uGrow;
  vGlow = vec4(tint * light * uLight, 1.6 + 0.5 / radius);
#else
  float width = ${between(LOOK.lines.width, 'size')} * mix(1.12, 0.94, d);
  width = max(mix(width, mix(${num(LOOK.focus.width[0])}, ${num(LOOK.focus.width[1])}, path), near * uDim), 1.0);
  gl_Position = ribbon(aFrom, mix(aFrom, aTo, grown), t, side, width);
  vGlow = vec4(tint * light * uLight, side);
#endif
}`;

const EVENT_IN = `
layout(location = 0) in vec3 aFrom;
layout(location = 1) in vec3 aTo;
layout(location = 2) in vec2 aTimes; // entered, shown
layout(location = 3) in vec4 aGaps;
layout(location = 4) in vec4 aKind; // size, score, the network's value (0 if it was not run), place in the order of choice
out vec4 vGlow;
uniform float uShare; // part of the events that may act
/** 0..1: whether this one is among the chosen. */
float chosen() {
  float place = aKind.w * aKind.w * aKind.w * aKind.w;
  return uShare >= 1.0 ? 1.0 : 1.0 - smoothstep(uShare * 0.7, uShare * 1.3, place);
}
`;

/** 0..1: whether something of this size is among the largest at this moment. */
const LARGEST = `
uniform float uLeast;
float largest(float size) { float x = clamp(size * 255.0 - uLeast, 0.0, 1.0); return x * x * x; }
`;

/** A try running out along its line. */
const RUN_VS = `
${COMMON}
${RIBBON}
${EVENT_IN}
void main() {
  ${CORNER}
  float age = (uClock - aTimes.x) / uPace - waiting(aGaps);
  float act = chosen();
  float tail = arrive((age - ${num(LOOK.runs.linger)}) / uStep), head = arrive(age / uStep);
  if (age <= 0.0 || tail >= 1.0 || act <= 0.0 || uReveal < 1.0) { ${NOWHERE} vGlow = vec4(0.0); return; }
  vec4 clip = ribbon(mix(aFrom, aTo, tail), mix(aFrom, aTo, head), t, side, 1.35 + 0.35 * uSingle);
  float d = depthOf(clip.w);
  float cooling = exp(-max(age - uStep, 0.0) / ${num(LOOK.runs.linger * 0.5)});
  float light = mix(${num(LOOK.runs.light[1])}, ${num(LOOK.runs.light[0])}, uSingle) * ${SINGLE} * act * cooling * (0.08 + 0.92 * t) * (0.55 + 0.45 * aKind.x) * mix(1.25, 0.5, d);
  vec3 tint = mix(depthTint(scoreTint(aKind.y), d), WHITE, mix(0.12 * t, 0.15 + 0.5 * t, uSingle));
  gl_Position = clip;
  vGlow = vec4(tint * light * uLight * (1.0 - 0.9 * uDim), side);
}`;

/** The network, once: first its own light, the one it folds into, then the colour of its value. */
const FLASH_VS = `
${COMMON}
${EVENT_IN}
uniform float uFirsts[${LOOK.firsts.most}];
void main() {
  float age = (uClock - aTimes.x) / uPace - waiting(aGaps) - uStep;
  // In a crowd each for itself, not whole branches, so that they lie apart.
  uint h = uint(aTimes.x) * 2654435769u;
  h = (h ^ (h >> 15u)) * 2246822519u;
  float chance = float((h ^ (h >> 13u)) >> 8u) / 16777216.0, share = uShare * (aKind.z < 0.5 ? ${num(LOOK.flash.violet)} : 1.0);
  float act = aKind.z <= 0.0 ? 0.0 : share >= 1.0 ? 1.0 : 1.0 - smoothstep(share * 0.9, share * 1.1, chance);
  for (int i = 0; i < ${LOOK.firsts.most}; i++) if (aTimes.x == uFirsts[i]) act = 0.0;
  vec4 clip = uViewProj * vec4(aTo, 1.0);
  if (age <= 0.0 || age > ${num(LOOK.flash.gone)} || act <= 0.0 || uReveal < 1.0 || clip.w < 0.1) { ${NOWHERE} vGlow = vec4(0.0); return; }
  float d = depthOf(clip.w);
  float young = smoothstep(0.0, ${num(LOOK.flash.rise)}, age) * (1.0 - smoothstep(${num(0.6 * LOOK.flash.young)}, ${num(2 * LOOK.flash.young)}, age));
  float glow = smoothstep(0.0, ${num(LOOK.flash.rise)}, age) * (1.0 - smoothstep(${num(LOOK.flash.young)}, ${num(LOOK.flash.gone)}, age));
  float light = mix(mix(${num(LOOK.flash.light.old[1])}, ${num(LOOK.flash.light.old[0])}, uSingle) * glow, mix(${num(LOOK.flash.light.young[1])}, ${num(LOOK.flash.light.young[0])}, uSingle), young);
  float radius = mix(mix(${num(LOOK.flash.radius.old[1])}, ${num(LOOK.flash.radius.old[0])}, uSingle), mix(${num(LOOK.flash.radius.young[1])}, ${num(LOOK.flash.radius.young[0])}, uSingle), young);
  gl_Position = clip;
  gl_PointSize = 2.0 * radius * mix(1.15, 0.8, d) * ${num(LOOK.flash.reach)} * uGrow;
  vGlow = vec4(valueTint(aKind.z) * light * act * mix(1.15, 0.7, d) * uLight * (1.0 - 0.9 * uDim), 0.35 * young);
}`;

/** Light on its way along a path: a value going back, or a whole thread. */
const FLOW_VS = `
${COMMON}
${RIBBON}
layout(location = 0) in vec3 aFrom;
layout(location = 1) in vec3 aTo;
layout(location = 2) in vec4 aFlow; // way at both ends, where the light is (above 9: everywhere), how strong
layout(location = 3) in vec3 aTint;
uniform float uWidth;
out vec4 vGlow;
out float vAt; // behind the head of the light, in lengths of its tail
void main() {
  ${CORNER}
  vec4 clip = ribbon(aFrom, aTo, t, side, uWidth);
  vAt = aFlow.z > 9.0 ? 0.0 : (aFlow.z - mix(aFlow.x, aFlow.y, t)) / ${num(LOOK.back.tail)};
  gl_Position = clip;
  vGlow = vec4(aTint * aFlow.w * mix(1.15, 0.65, depthOf(clip.w)) * uLight * (1.0 - 0.9 * uDim), side);
}`;

const FLOW_FS = `
${FADE}
in vec4 vGlow;
in float vAt;
out vec4 color;
void main() {
  float q = 1.0 - vGlow.w * vGlow.w;
  float along = vAt >= 0.0 ? exp(-3.0 * vAt) : smoothstep(-0.12, 0.0, vAt);
  color = vec4(vGlow.rgb, 0.0) * (q * q * along * fade());
}`;

/** Single points with light, colour and size of their own. */
const GLOW_VS = `
${COMMON}
layout(location = 0) in vec3 aAt;
layout(location = 1) in vec4 aGlow; // colour, light
layout(location = 2) in float aRadius;
out vec4 vGlow;
void main() {
  vec4 clip = uViewProj * vec4(aAt, 1.0);
  if (clip.w < 0.1 || aGlow.w <= 0.0 || uReveal < 1.0) { ${NOWHERE} vGlow = vec4(0.0); return; }
  gl_Position = clip;
  gl_PointSize = 2.0 * aRadius * ${num(LOOK.flash.reach)} * uGrow;
  vGlow = vec4(aGlow.rgb * aGlow.w * uLight * (1.0 - 0.7 * uDim), 0.2);
}`;

/** Refuted: it flashes red from its end back to where the move was tried. */
const cutVs = (point) => `
${COMMON}
${point ? '' : RIBBON}
${EVENT_IN}
${LARGEST}
void main() {
  float age = min((uClock - aTimes.y) / uPace, (uClock - aTimes.x) / uPace - waiting(aGaps) - uStep);
  age /= 1.0 + 0.4 * uSingle;
  float act = largest(aKind.x);
  if (age <= 0.0 || age >= ${num(LOOK.cuts.gone)} || act <= 0.0 || uReveal < 1.0) { ${NOWHERE} vGlow = vec4(0.0); return; }
${
  point
    ? `
  vec4 clip = uViewProj * vec4(aTo, 1.0);
  if (clip.w < 0.1) { ${NOWHERE} vGlow = vec4(0.0); return; }
  float light = smoothstep(0.0, 0.02, age) * (1.0 - smoothstep(${num(0.4 * LOOK.cuts.there)}, ${num(0.75 * LOOK.cuts.gone)}, age));
  gl_PointSize = 2.0 * ${num(LOOK.cuts.point)} * (1.0 + 0.7 * uSingle) * 1.7 * uGrow;
  float edge = 1.7;`
    : `
  ${CORNER}
  // From the end, t = 1, to the parent; what is behind goes out from the end too.
  float front = 1.0 - arrive(age / ${num(LOOK.cuts.there)});
  float rear = 1.0 - smoothstep(${num(0.8 * LOOK.cuts.there)}, ${num(LOOK.cuts.gone)}, age);
  vec4 clip = ribbon(mix(aFrom, aTo, front), mix(aFrom, aTo, rear), t, side, ${num(LOOK.cuts.width)} + 0.3 * uSingle);
  float light = 1.0 - 0.35 * t;
  float edge = side;`
}
  light *= ${num(LOOK.cuts.light)} * act * mix(1.15, 0.6, depthOf(clip.w));
  gl_Position = clip;
  vGlow = vec4(RED * light * uLight * (1.0 - 0.9 * uDim), edge);
}`;

/** A bolt from the root to the tip of a path that is visited again. */
const BOLT_VS = `
${COMMON}
${RIBBON}
${LARGEST}
layout(location = 0) in vec3 aFrom;
layout(location = 1) in vec3 aTo;
layout(location = 2) in vec2 aAlong;
layout(location = 3) in vec2 aKind; // when, size
out vec4 vGlow;
void main() {
  ${CORNER}
  float age = (uClock - aKind.x) / uPace;
  float head = 1.06 * arrive(age / ${num(LOOK.bolts.head)});
  float rear = 1.06 * smoothstep(0.0, 1.0, (age - ${num(0.4 * LOOK.bolts.head)}) / ${num(LOOK.bolts.tail)});
  float act = largest(aKind.y);
  float a = clamp((rear - aAlong.x) / (aAlong.y - aAlong.x), 0.0, 1.0), b = clamp((head - aAlong.x) / (aAlong.y - aAlong.x), 0.0, 1.0);
  if (age <= 0.0 || b <= a || act <= 0.0 || uReveal < 1.0) { ${NOWHERE} vGlow = vec4(0.0); return; }
  vec4 clip = ribbon(mix(aFrom, aTo, a), mix(aFrom, aTo, b), t, side, ${num(LOOK.bolts.width)});
  float at = mix(aAlong.x, aAlong.y, mix(a, b, t));
  float core = exp(-(head - at) / 0.09);
  float light = ${num(LOOK.bolts.light)} * act * (0.55 + 0.45 * smoothstep(rear, rear + 0.25, at)) * mix(1.1, 0.7, depthOf(clip.w));
  gl_Position = clip;
  vGlow = vec4(mix(BOLT, ICE, 0.05 + 0.3 * core) * light * uLight * (1.0 - 0.9 * uDim), side);
}`;

/** What the line and the orbs of a principal variation share: each shoots out from where it parts from the one before. */
const BEST_IN = `
uniform float uPulse; // where on its way from the root (0) to the tip (1) the pulse is
layout(location = 0) in vec3 aFrom;
layout(location = 1) in vec3 aTo;
layout(location = 2) in vec2 aAlong; // length of the path up to both ends
layout(location = 3) in vec4 aTimes; // found, replaced, length shared with the one before and with the next
layout(location = 4) in vec3 aLong; // whole length, way of the node, 1 for a move of Black
/** How far the line has come, and how much of this step is still there after the next line was found. */
float headOf(float age) { return mix(aTimes.z, aLong.x, arrive(age / ${num(LOOK.best.seconds)})); }
float staysAt(float over) { return over <= 0.0 ? 1.0 : aAlong.y <= aTimes.w + 1e-4 ? 0.0 : max(1.07 * exp(-over / ${num(LOOK.best.fade)}) - 0.07, 0.0); }
float pulseAt(float at) { float off = (at / aLong.x - uPulse) / ${num(LOOK.best.pulse.width)}; return exp(-off * off); }
`;

const BEST_VS = `
${COMMON}
${RIBBON}
${BEST_IN}
out vec4 vGlow;
void main() {
  ${CORNER}
  float age = (uClock - aTimes.x) / uPace;
  float head = headOf(age), stays = staysAt((uClock - aTimes.y) / uPace);
  float to = clamp((head - aAlong.x) / max(aAlong.y - aAlong.x, 1e-5), 0.0, 1.0);
  if (age <= 0.0 || to <= 0.0 || stays < 0.004 || aLong.y > uReveal * 1.02) { ${NOWHERE} vGlow = vec4(0.0); return; }
  float at = mix(aAlong.x, min(aAlong.y, head), t);
  float tip = age < ${num(LOOK.best.seconds)} && at > aTimes.z ? exp(-(head - at) / (0.12 * aLong.x)) : 0.0;
  float pulse = pulseAt(at);
  float light = 1.0 + ${num(LOOK.best.head)} * tip + ${num(LOOK.best.pulse.light)} * pulse;
  // It makes way for the bolt that runs along it.
  light *= 1.0 - ${num(LOOK.best.hush)} * (1.0 - smoothstep(${num(LOOK.bolts.head)}, ${num(LOOK.bolts.head + 1.4 * LOOK.bolts.tail)}, age));
  vec4 clip = ribbon(aFrom, mix(aFrom, aTo, to), t, side, ${num(LOOK.best.width)});
  vec3 tint = mix(DEEP, ICE, stays * max(${num(LOOK.best.tone)}, max(pulse, tip)));
  light *= ${num(LOOK.best.light)} * stays * mix(1.15, 0.7, depthOf(clip.w));
  gl_Position = clip;
  vGlow = vec4(tint * light * uLight * (1.0 - 0.95 * uDim), side);
}`;

/** An orb at each of its positions, white after a move of White, violet after one of Black. */
const BEAD_VS = `
${COMMON}
${BEST_IN}
uniform vec2 uBead; // pixels a unit at distance 1, how large they are at this moment
out vec4 vBead; // light, radius in pixels
void main() {
  float age = (uClock - aTimes.x) / uPace;
  float stays = staysAt((uClock - aTimes.y) / uPace);
  vec4 clip = uViewProj * vec4(aTo, 1.0);
  // It opens as the line arrives.
  float open = aAlong.y <= aTimes.z + 1e-4 || age >= ${num(LOOK.best.seconds)} ? 1.0 : smoothstep(0.0, 0.05, (headOf(age) - aAlong.y) / aLong.x);
  if (age <= 0.0 || open <= 0.0 || stays < 0.004 || clip.w < ${num(LOOK.inside.gone[0])} || aLong.y > uReveal * 1.02) { ${NOWHERE} vBead = vec4(0.0); return; }
  float radius = clamp(${num(LOOK.beads.radius)} * uBead.x / clip.w, ${num(LOOK.beads.least)} * uGrow, ${num(LOOK.beads.most)} * uGrow) * uBead.y * (0.4 + 0.6 * open);
  vec3 tint = aLong.z > 0.5 ? ${vec(LOOK.colour.black)} : ${vec(LOOK.colour.white)};
  float light = ${num(LOOK.beads.light)} * (1.0 + ${num(LOOK.beads.kindle)} * pulseAt(aAlong.y)) * stays * open;
  gl_Position = clip;
  gl_PointSize = 2.0 * radius * ${num(LOOK.beads.reach)};
  vBead = vec4(tint * light * uLight * (1.0 - 0.85 * uDim), radius);
}`;

const BEAD_FS = `
${FADE}
in vec4 vBead;
out vec4 color;
void main() {
  float q = length(gl_PointCoord * 2.0 - 1.0) * ${num(LOOK.beads.reach)};
  float soft = clamp(1.0 / vBead.w, 0.04, 0.35);
  float disc = 1.0 - smoothstep(1.0 - soft, 1.0 + soft, q);
  float z = sqrt(max(1.0 - q * q, 0.0));
  float halo = exp(-2.2 * max(q - 1.0, 0.0)) * max(1.0 - q / ${num(LOOK.beads.reach)}, 0.0);
  float peak = max(vBead.r, max(vBead.g, vBead.b));
  vec3 light = vBead.rgb * (disc * (0.3 + 0.7 * z) + (1.0 - disc) * halo * ${num(LOOK.beads.halo)}) + vec3(peak * 0.22 * disc * z * z * z * z);
  // The line ends at it, not in it.
  color = vec4(light, disc * min(1.0, peak)) * fade();
}`;

/** The moves that stand on the engine's board at this moment, and the last ones that did. */
const TRAIL_VS = `
${COMMON}
${RIBBON}
layout(location = 0) in vec3 aFrom;
layout(location = 1) in vec3 aTo;
layout(location = 2) in vec2 aLight; // light, score
out vec4 vGlow;
void main() {
  ${CORNER}
  vec4 clip = ribbon(aFrom, aTo, t, side, ${num(LOOK.trail.width)});
  float d = depthOf(clip.w);
  vec3 tint = mix(depthTint(scoreTint(aLight.y), d), WHITE, 0.3 * aLight.x);
  gl_Position = clip;
  vGlow = vec4(tint * ${num(LOOK.trail.light)} * aLight.x * mix(1.2, 0.7, d) * uLight * (1.0 - 0.9 * uDim), side);
}`;

/** The small orb at the root, a calm sister of the network's sun. */
const ORB_VS = `
uniform mat4 uViewProj;
uniform vec2 uSize;
uniform vec4 uOrb; // where, radius in scene units
uniform vec3 uRound; // least and largest radius in pixels, pixels a unit at distance 1
out vec3 vAt; // from the middle, in radii; the radius in pixels
void main() {
  vec4 clip = uViewProj * vec4(uOrb.xyz, 1.0);
  float radius = clamp(uOrb.w * uRound.z / max(clip.w, 0.05), uRound.x, uRound.y);
  vec2 corner = (vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0 - 1.0) * ${num(LOOK.orb.reach)};
  clip.xy += corner * radius * 2.0 / uSize * clip.w;
  gl_Position = clip;
  vAt = vec3(corner, radius);
}`;

const ORB_FS = `
uniform float uGlow, uTime;
uniform vec4 uFed; // the colour of the values that reach it, how much of it
in vec3 vAt;
out vec4 color;
const vec3 ICE = ${vec(LOOK.colour.ice)}, DEEP = ${vec(LOOK.colour.deep)}, WHITE = ${vec(BODY.colour.white)};
void main() {
  float q = length(vAt.xy), soft = clamp(1.0 / vAt.z, 0.02, 0.3);
  float disc = 1.0 - smoothstep(1.0 - soft, 1.0 + soft, q);
  float z = sqrt(max(1.0 - q * q, 0.0));
  vec3 p = vec3(vAt.xy, z) * 3.1;
  float grain = sin(p.x * 2.3 + 1.7 * sin(p.y * 1.9 + uTime * 0.17)) * sin(p.y * 2.7 + 1.4 * sin(p.z * 2.1 - uTime * 0.13));
  float surface = disc * (0.22 + 0.78 * z) * (1.0 + 0.08 * grain);
  float window = max(1.0 - q * q / ${num(LOOK.orb.reach ** 2)}, 0.0);
  float halo = (1.0 - disc) * exp(-2.4 * max(q - 1.0, 0.0)) * window;
  vec3 body = mix(mix(ICE, WHITE, 0.75 * z * z), uFed.rgb, uFed.a), air = mix(mix(DEEP, ICE, 0.35), uFed.rgb, uFed.a);
  color = vec4((body * surface * ${num(LOOK.orb.light)} + air * halo * ${num(LOOK.orb.halo)}) * uGlow, 0.0);
}`;

/** The first of the sorted `values` that is greater than `x`. */
function after(values, x) {
  let low = 0;
  let high = values.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (values[middle] <= x) low = middle + 1;
    else high = middle;
  }
  return low;
}

/** A value (centipawns, White's side) as a byte: 1..255, 128 for an even one, 0 for none. */
const valueByte = (cp) => (cp === UNSCORED ? 0 : 128 + Math.round(127 * Math.tanh(cp / LOOK.value.full)));

/** The colour of a value (centipawns, White's side), linear: warm white where White is better, violet where Black is. */
export function valueTint(cp, out = [0, 0, 0]) {
  const s = Math.tanh(cp / LOOK.value.full);
  const { even, good, bad } = LOOK.colour;
  const [little, very] = s > 0 ? good : bad;
  const much = Math.abs(s) ** 0.6;
  const sure = Math.min(1, (Math.abs(s) * LOOK.value.full) / LOOK.value.side);
  for (let i = 0; i < 3; i++) out[i] = even[i] + (little[i] + (very[i] - little[i]) * much - even[i]) * sure;
  return out;
}

/** 1..255, 128 for an even score. */
const scoreByte = (cp) => 128 + Math.round(127 * Math.tanh(cp / LOOK.score.full));

// What each draws: its shaders, and whose records, as lines or as points.
const PROGRAMS = {
  lines: [standing(false), LINE_FS, 'standing', 'lines'],
  points: [standing(true), POINT_FS, 'standing', 'points'],
  runs: [RUN_VS, LINE_FS, 'entered', 'lines'],
  flashes: [FLASH_VS, STAR_FS, 'entered', 'points'],
  flows: [FLOW_VS, FLOW_FS, 'flows', 'lines'],
  glows: [GLOW_VS, STAR_FS, 'glows', 'points'],
  cuts: [cutVs(false), lineFs(true), 'left', 'lines'],
  cutPoints: [cutVs(true), pointFs(true), 'left', 'points'],
  best: [BEST_VS, LINE_FS, 'best', 'lines'],
  beads: [BEAD_VS, BEAD_FS, 'best', 'points'],
  trail: [TRAIL_VS, LINE_FS, 'trail', 'lines'],
  bolts: [BOLT_VS, LINE_FS, 'bolts', 'lines'],
  orb: [ORB_VS, ORB_FS],
};
/** For `compileAhead`. */
export const TREE_SOURCES = Object.values(PROGRAMS).map(([vs, fs]) => [vs, fs]);

/** What TreePass draws of a tree, as numbers: it needs no graphics, so that a worker can do it. */
export class TreeData {
  constructor(tree, layout) {
    const { count, parent, iterations } = tree;
    this.tree = tree;
    this.layout = layout;
    this.events = tree.trace.parent.length;

    const { position } = layout;
    const box = [Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity];
    for (let n = 0; n < count; n++) {
      for (let k = 0; k < 3; k++) {
        const x = position[3 * n + k];
        if (x < box[k]) box[k] = x;
        if (x > box[3 + k]) box[3 + k] = x;
      }
    }
    this.box = box;
    this.size = Float32Array.from(layout.size);

    const gaps = this.gapsOf(tree.trace.parent);
    this.loadStanding(gaps);
    this.loadEvents(gaps);
    this.loadBest(iterations, parent);
    this.loadBolts();
    this.chooseBacks();
    this.chooseThreads();
  }

  /** For every event, how many events before it the ones above it were entered. */
  gapsOf(above) {
    const { events } = this;
    const gaps = new Float32Array(4 * events).fill(NEVER);
    const up = new Int32Array(GAPS.at(-1) + 1);
    for (let e = 0; e < events; e++) {
      let a = e;
      let next = 0;
      for (let step = 1; step <= GAPS[3]; step++) {
        a = above[a];
        if (a === 0xffffffff) break;
        up[step] = a;
        if (step === GAPS[next]) gaps[4 * e + next++] = e - a;
      }
    }
    return gaps;
  }

  loadStanding(gaps) {
    const { tree, layout, events } = this;
    const { count, parent, first, closed, score, value, outcome, node, iterations } = tree;
    const { position, size, way } = layout;
    const seen = new Uint32Array(count);
    let at = 0;
    for (let e = 0; e < events; e++) {
      while (at < iterations.length - 1 && e >= iterations[at].to) at++;
      seen[node[e]] |= 1 << Math.min(at, 31);
    }
    // In the order in which they appear, so that only those that are there need to be drawn.
    const lines = count - 1;
    const order = new Uint32Array(lines);
    let sorted = true;
    for (let i = 0; i < lines; i++) {
      order[i] = i + 1;
      if (i > 0 && first[i + 1] < first[i]) sorted = false;
    }
    if (!sorted) order.sort((a, b) => first[a] - first[b] || a - b);
    this.order = order;
    this.rank = new Uint32Array(count);
    this.appears = new Float32Array(lines);
    const floats = new Float32Array(RECORD * lines);
    const words = new Uint32Array(floats.buffer);
    const bytes = new Uint8Array(floats.buffer);
    for (let i = 0; i < lines; i++) {
      const n = order[i];
      const o = RECORD * i;
      const a = 3 * parent[n];
      const b = 3 * n;
      this.rank[n] = i;
      this.appears[i] = first[n];
      for (let k = 0; k < 3; k++) {
        floats[o + k] = position[a + k];
        floats[o + 3 + k] = position[b + k];
      }
      floats[o + 6] = first[n];
      floats[o + 7] = closed[n];
      for (let k = 0; k < 4; k++) floats[o + 8 + k] = gaps[4 * first[n] + k];
      words[o + 12] = seen[n];
      const c = 4 * (o + 13);
      bytes[c] = Math.round(255 * size[n]);
      bytes[c + 1] = scoreByte(score[n]);
      bytes[c + 2] = outcome[n] === 1 ? 255 : 0;
      bytes[c + 3] = valueByte(value[n]);
      floats[o + 14] = way[parent[n]];
      floats[o + 15] = way[n];
    }
    this.standing = { floats };
  }

  loadEvents(gaps) {
    const { tree, layout, events } = this;
    const { parent, node, trace } = tree;
    const { position, size } = layout;
    const { parent: above, left, score, value, outcome } = trace;

    // Which ones act when not all can: chance, but the weight of what is under
    // them counts, and whoever leads to a chosen one is chosen too.
    const rank = new Float32Array(events);
    for (let e = events - 1; e >= 0; e--) {
      rank[e] = Math.max(rank[e], hash(e, 3) ** (1 / (1 + 4 * size[node[e]] ** 3)));
      if (above[e] !== 0xffffffff && e - above[e] < 24) rank[above[e]] = Math.max(rank[above[e]], rank[e]);
    }
    const sorted = rank.slice().sort();
    const placeOf = (e) => (1 - after(sorted, rank[e]) / events) ** 0.25;

    const floats = new Float32Array(EVENT * events);
    const bytes = new Uint8Array(floats.buffer);
    const load = (order, time) => {
      let at = 0;
      const times = new Float32Array(order.length);
      const sizes = new Uint8Array(order.length);
      for (let i = 0; i < order.length; i++) {
        const e = order[i];
        const n = node[e];
        // A second look at the same position has no line of its own.
        if (n === 0 || (above[e] !== 0xffffffff && node[above[e]] === n)) continue;
        const o = EVENT * at;
        const a = 3 * parent[n];
        const b = 3 * n;
        for (let k = 0; k < 3; k++) {
          floats[o + k] = position[a + k];
          floats[o + 3 + k] = position[b + k];
        }
        floats[o + 6] = e;
        floats[o + 7] = time[e];
        for (let k = 0; k < 4; k++) floats[o + 8 + k] = gaps[4 * e + k];
        const c = 4 * (o + 12);
        bytes[c] = Math.round(255 * size[n]);
        bytes[c + 1] = scoreByte(score[e]);
        bytes[c + 2] = valueByte(value[e]);
        bytes[c + 3] = Math.round(255 * placeOf(e));
        sizes[at] = bytes[c];
        times[at++] = time[e];
      }
      return { floats: floats.slice(0, EVENT * at), times: times.slice(0, at), sizes: sizes.slice(0, at) };
    };

    const all = Uint32Array.from({ length: events }, (_, e) => e);
    this.entered = load(all, all);
    // Refuted ones in the order in which they were left.
    const starts = new Uint32Array(events + 2);
    let refuted = 0;
    for (let e = 0; e < events; e++) {
      if (outcome[e] !== 1) continue;
      starts[left[e] + 1]++;
      refuted++;
    }
    for (let i = 0; i <= events; i++) starts[i + 1] += starts[i];
    const order = new Uint32Array(refuted);
    for (let e = 0; e < events; e++) if (outcome[e] === 1) order[starts[left[e]]++] = e;
    this.left = load(order, left);
  }

  loadBest(iterations, parent) {
    const { layout } = this;
    const { position, way } = layout;
    const steps = iterations.reduce((sum, { path }) => sum + Math.max(0, path.length - 1), 0);
    const floats = new Float32Array(PATH * Math.max(1, steps));
    this.found = Float32Array.from(iterations, ({ to }) => to);
    this.firstStep = new Uint32Array(iterations.length + 1);
    const lengthOf = (path, most) => {
      let sum = 0;
      for (let i = 1; i < most; i++) sum += Math.hypot(...[0, 1, 2].map((k) => position[3 * path[i] + k] - position[3 * path[i - 1] + k]));
      return sum;
    };
    const shared = (a, b) => {
      let i = 0;
      while (i < a.length && i < b.length && a[i] === b[i]) i++;
      return lengthOf(a, i);
    };
    const whiteBegins = this.tree.trace.fen.split(' ')[1] !== 'b';
    let at = 0;
    iterations.forEach(({ to, path }, i) => {
      const before = i > 0 ? shared(path, iterations[i - 1].path) : 0;
      const next = i + 1 < iterations.length ? shared(path, iterations[i + 1].path) : 0;
      const whole = Math.max(lengthOf(path, path.length), 1e-4);
      let along = 0;
      for (let s = 1; s < path.length; s++) {
        const o = PATH * at++;
        const n = path[s];
        for (let k = 0; k < 3; k++) {
          floats[o + k] = position[3 * parent[n] + k];
          floats[o + 3 + k] = position[3 * n + k];
        }
        floats[o + 6] = along;
        along += Math.hypot(floats[o + 3] - floats[o], floats[o + 4] - floats[o + 1], floats[o + 5] - floats[o + 2]);
        floats[o + 7] = along;
        floats[o + 8] = to;
        floats[o + 9] = i + 1 < iterations.length ? iterations[i + 1].to : NEVER;
        floats[o + 10] = before;
        floats[o + 11] = next;
        floats[o + 12] = whole;
        floats[o + 13] = way[n];
        floats[o + 14] = (whiteBegins ? 1 : 0) === s % 2 ? 0 : 1;
      }
      this.firstStep[i + 1] = at;
    });
    this.best = { floats };
  }

  /**
   * A bolt for every new iteration, along the best line it starts with, and one
   * for every later visit to a strong branch, as deep as that visit goes at once.
   */
  loadBolts() {
    const { tree, layout, events } = this;
    const { parent, below, node, first, iterations, trace } = tree;
    const { position, size } = layout;
    const least = Math.max(8, LOOK.bolts.least * below[0]);
    const strong = (e) => node[e] > 0 && first[node[e]] < e && below[node[e]] >= least;
    const goesOn = new Uint8Array(events);
    for (let e = events - 1; e > 0; e--) {
      const above = trace.parent[e];
      if (above !== 0xffffffff && e - above < 4 && strong(e)) goesOn[above] = 1;
    }
    const bolts = iterations.map(({ to, path }) => ({ time: to, path: Array.from(path), size: 1 }));
    for (let e = 0; e < events; e++) {
      if (!strong(e) || goesOn[e]) continue;
      const path = [];
      for (let n = node[e]; n > 0; n = parent[n]) path.push(n);
      path.push(0);
      bolts.push({ time: e, path: path.reverse(), size: Math.min(254, Math.round(255 * size[node[e]])) / 255 });
    }
    bolts.sort((a, b) => a.time - b.time);
    const steps = bolts.reduce((sum, { path }) => sum + path.length - 1, 0);
    const floats = new Float32Array(BOLT * Math.max(1, steps));
    const source = {};
    source.times = Float32Array.from(bolts, ({ time }) => time);
    source.sizes = Uint8Array.from(bolts, ({ size: s }) => Math.round(255 * s));
    source.first = new Uint32Array(bolts.length + 1);
    let at = 0;
    bolts.forEach(({ time, path, size: s }, i) => {
      const from = at;
      let along = 0;
      for (let k = 1; k < path.length; k++) {
        const o = BOLT * at++;
        const a = 3 * path[k - 1];
        const b = 3 * path[k];
        for (let j = 0; j < 3; j++) {
          floats[o + j] = position[a + j];
          floats[o + 3 + j] = position[b + j];
        }
        floats[o + 6] = along;
        along += Math.hypot(position[b] - position[a], position[b + 1] - position[a + 1], position[b + 2] - position[a + 2]);
        floats[o + 7] = along;
        floats[o + 8] = time;
        floats[o + 9] = s;
      }
      for (let k = from; k < at; k++) {
        floats[BOLT * k + 6] /= along;
        floats[BOLT * k + 7] /= along;
      }
      source.first[i + 1] = at;
    });
    this.bolts = { ...source, floats };
  }

  /**
   * The points whose value can be seen going back: those with nothing after
   * them. `levels[k]` holds one in 2^k of them, so that at every pace about the
   * same number is found quickly, and always the same ones.
   */
  chooseBacks() {
    const { trace } = this.tree;
    this.levels = [];
    for (let k = 0; k < 14; k++) {
      const events = [];
      for (let e = 1; e < this.events; e++) {
        if (trace.value[e] !== UNSCORED && trace.left[e] === e + 1 && hash(e, 21) < 2 ** -k) events.push(e);
      }
      this.levels.push(Uint32Array.from(events));
    }
  }

  /** The few threads that are drawn: rare, long enough to be seen, not two of them close in time. */
  chooseThreads() {
    const { position } = this.layout;
    const { apart, length: [shortest, longest] } = LOOK.threads;
    this.threads = [];
    let next = 0;
    let best = null;
    let until = 0;
    const take = () => {
      if (best) {
        this.threads.push(best);
        next = best.event * apart + 40;
      }
      best = null;
    };
    for (const { event, node, twin } of this.tree.twins ?? []) {
      if (best && event > until) take();
      if (event < next) continue;
      const length = Math.hypot(...[0, 1, 2].map((k) => position[3 * node + k] - position[3 * twin + k]));
      if (length < shortest || length > longest) continue;
      // Of those that come soon after each other the longest.
      if (!best) until = event * (1 + 0.4 * (apart - 1));
      if (!best || length > best.length) best = { event, node, twin, length };
    }
    take();
  }
}

export class TreePass {
  constructor(gl) {
    this.gl = gl;
    this.clock = -1; // events
    this.pace = 1; // events per second
    this.light = 1;
    this.reveal = 1;
    this.hidden = false;
    this.tree = null;
    this.width = 1600; // of the last picture, in CSS pixels
    this.height = 900;
    this.programs = Object.fromEntries(Object.entries(PROGRAMS).map(([name, [vs, fs]]) => [name, program(gl, vs, fs)]));
    const F = gl.FLOAT;
    const B = gl.UNSIGNED_BYTE;
    this.focusBuffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, this.focusBuffer);
    gl.bufferData(gl.ARRAY_BUFFER, 4, gl.DYNAMIC_DRAW);
    // location, numbers, type, first word
    this.standing = this.source(RECORD, [[0, 3, F, 0], [1, 3, F, 3], [2, 2, F, 6], [3, 4, F, 8], [4, 1, gl.UNSIGNED_INT, 12], [5, 4, B, 13], [6, 2, F, 14]], true);
    const event = [[0, 3, F, 0], [1, 3, F, 3], [2, 2, F, 6], [3, 4, F, 8], [4, 4, B, 12]];
    this.entered = this.source(EVENT, event);
    this.left = this.source(EVENT, event);
    this.best = this.source(PATH, [[0, 3, F, 0], [1, 3, F, 3], [2, 2, F, 6], [3, 4, F, 8], [4, 3, F, 12]]);
    this.trail = this.source(TRAIL, [[0, 3, F, 0], [1, 3, F, 3], [2, 2, F, 6]]);
    this.bolts = this.source(BOLT, [[0, 3, F, 0], [1, 3, F, 3], [2, 2, F, 6], [3, 2, F, 8]]);
    this.flows = this.source(FLOW, [[0, 3, F, 0], [1, 3, F, 3], [2, 4, F, 6], [3, 3, F, 10]]);
    this.glows = this.source(GLOW, [[0, 3, F, 0], [1, 4, F, 3], [2, 1, F, 7]]);
    for (const [source, words, most] of [[this.flows, FLOW, MOST_FLOW], [this.glows, GLOW, MOST_GLOW]]) {
      source.data = new Float32Array(words * most);
      source.count = 0;
      gl.bindBuffer(gl.ARRAY_BUFFER, source.buffer);
      gl.bufferData(gl.ARRAY_BUFFER, source.data.byteLength, gl.DYNAMIC_DRAW);
    }
    this.firsts = []; // the first points, set by the scene for every picture: { node, value, lit, back }
    this.firstEvents = new Float32Array(LOOK.firsts.most).fill(-1);
    this.threads = []; // the threads that are drawn: { event, node, twin, length }
    this.tint = [0, 0, 0];
    this.arc = new Float32Array(3 * (LOOK.threads.steps + 1));
    this.fedTint = new Float32Array(4); // the colour the orb takes from what reaches it, and how much of it
    this.empty = gl.createVertexArray();
    this.crowd = new Float32Array(256); // how many of each size there are at this moment
    this.trailData = new Float32Array(TRAIL * MOST_TRAIL);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.trail.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, this.trailData.byteLength, gl.DYNAMIC_DRAW);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);

    this.focusNode = -1;
    this.focusStart = -1e9;
    this.dimFrom = 0;
    this.dimTo = 0;
    this.depth = new Float32Array(2);
    this.waves = new Float32Array(6);
    this.waveBits = new Uint32Array(2);
  }

  /** A buffer that can be drawn as lines (one record each) or as points. */
  source(words, attributes, focus = false) {
    const { gl } = this;
    const buffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, 4 * words, gl.STATIC_DRAW); // one empty record, for firstUses
    const array = () => {
      const vao = gl.createVertexArray();
      gl.bindVertexArray(vao);
      for (const [location] of attributes) gl.enableVertexAttribArray(location);
      if (focus) gl.enableVertexAttribArray(7);
      return vao;
    };
    const source = { buffer, words, attributes, focus, lines: array(), points: array() };
    gl.bindVertexArray(source.lines);
    for (const [location] of attributes) gl.vertexAttribDivisor(location, 1);
    if (focus) gl.vertexAttribDivisor(7, 1);
    this.aim(source, source.lines, 0);
    this.aim(source, source.points, 0);
    gl.bindVertexArray(null);
    return source;
  }

  /**
   * One step for each program: it draws nothing with it. Some graphics drivers
   * build a program only when it is first used, which takes them longer than a frame.
   */
  firstUses() {
    const { gl } = this;
    return Object.entries(PROGRAMS).map(([name, [, , source, kind]]) => () => {
      firstUse(gl, this.programs[name].program, source ? this[source][kind] : this.empty, kind === 'points' ? gl.POINTS : gl.TRIANGLE_STRIP, kind === 'lines');
    });
  }

  /** Lets the attributes start with record `first`. */
  aim({ buffer, words, attributes, focus }, vao, first) {
    const { gl } = this;
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    for (let i = 0; i < attributes.length; i++) {
      const a = attributes[i];
      const offset = 4 * (first * words + a[3]);
      if (a[2] === gl.UNSIGNED_INT) gl.vertexAttribIPointer(a[0], a[1], a[2], 4 * words, offset);
      else gl.vertexAttribPointer(a[0], a[1], a[2], a[2] === gl.UNSIGNED_BYTE, 4 * words, offset);
    }
    if (!focus) return;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.focusBuffer);
    gl.vertexAttribPointer(7, 2, gl.UNSIGNED_BYTE, true, 4, 4 * first);
  }

  // ---- What is shown ----

  /** `data`: what TreeData has worked out from both; that may have happened in a worker. */
  setTree(tree, layout, data = new TreeData(tree, layout)) {
    for (const part of this.setTreeInParts(tree, layout, data)) part();
  }

  /** The same as a list of steps, for a frame each. */
  setTreeInParts(tree, layout, data) {
    const { gl } = this;
    const load = (buffer, numbers, use = gl.STATIC_DRAW) => {
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.bufferData(gl.ARRAY_BUFFER, numbers, use);
      gl.bindBuffer(gl.ARRAY_BUFFER, null);
    };
    const parts = ['standing', 'entered', 'left', 'best', 'bolts'].map((name) => () => {
      const { floats, ...more } = data[name];
      load(this[name].buffer, floats);
      Object.assign(this[name], more);
    });
    return [() => (this.tree = null), ...parts, () => {
      const { events, box, size, order, rank, appears, found, firstStep, levels, threads } = data;
      Object.assign(this, { tree, layout, events, box, size, order, rank, appears, found, firstStep, levels, threads });
      this.focusNode = -1;
      this.focusStart = -1e9;
      this.dimFrom = this.dimTo = 0;
      this.focusBytes = new Uint8Array(4 * (tree.count - 1)); // before, after
      load(this.focusBuffer, this.focusBytes, gl.DYNAMIC_DRAW);
      this.stamp = new Uint32Array(tree.count); // the picture for which a node was last put into the trail
      this.pictures = 0;
    }];
  }

  /** Where the network opens at a node: its place, that of the node before, and the way the branch takes. */
  seat(node) {
    const at = this.nodePosition(node);
    const from = this.nodePosition(this.tree.parent[node]);
    const length = Math.hypot(at[0] - from[0], at[1] - from[1], at[2] - from[2]) || 1;
    return { at, from, along: at.map((x, k) => (x - from[k]) / length) };
  }

  // ---- Focus ----

  /** Isolates the way to one node and its replies; -1 lets go. */
  focus(node, time) {
    if (!this.tree || node === this.focusNode) return;
    const { focusBytes: bytes, rank, tree, layout, gl } = this;
    const eased = this.focusEase(time);
    this.dimFrom += (this.dimTo - this.dimFrom) * eased;
    this.dimTo = node >= 0 ? 1 : 0;
    this.focusNode = node;
    this.focusStart = time;
    for (let i = 0; i < bytes.length; i += 4) {
      bytes[i] += (bytes[i + 1] - bytes[i]) * eased;
      bytes[i + 1] = node < 0 ? bytes[i] : 0; // letting go, it keeps its light until the rest has come back
    }
    if (node >= 0) {
      const { start, list } = layout.children;
      for (let c = start[node]; c < start[node + 1]; c++) bytes[4 * rank[list[c]] + 1] = 128;
      for (let n = node; n > 0; n = tree.parent[n]) bytes[4 * rank[n] + 1] = 255;
    }
    gl.bindBuffer(gl.ARRAY_BUFFER, this.focusBuffer);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, bytes);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
  }

  focusEase(time) {
    return smoothstep(0, LOOK.focus.seconds, time - this.focusStart);
  }

  nodePosition(node) {
    const { position } = this.layout;
    return [position[3 * node], position[3 * node + 1], position[3 * node + 2]];
  }

  /** The node at a point of the page: the nearest, but the more there is under one the farther it reaches. */
  pick(cssX, cssY, camera) {
    if (!this.tree || this.light <= 0) return null;
    const { width, height, tree, size, focusNode, layout } = this;
    const { position } = layout;
    const { radius, important } = LOOK.pick;
    const m = camera.matrices(width / height).viewProj;
    const reach = radius * radius;
    let node = -1;
    let least = Infinity;
    let distance = 0;
    for (let n = 0; n < tree.count; n++) {
      if (tree.first[n] > this.clock) continue;
      const x = position[3 * n];
      const y = position[3 * n + 1];
      const z = position[3 * n + 2];
      const w = m[3] * x + m[7] * y + m[11] * z + m[15];
      if (w < 0.3) continue;
      const dx = (0.5 + (0.5 * (m[0] * x + m[4] * y + m[8] * z + m[12])) / w) * width - cssX;
      if (dx > radius || dx < -radius) continue;
      const dy = (0.5 - (0.5 * (m[1] * x + m[5] * y + m[9] * z + m[13])) / w) * height - cssY;
      const square = dx * dx + dy * dy;
      if (square > reach) continue;
      let cost = Math.sqrt(square) / radius - important * size[n];
      if (tree.best[n]) cost -= 0.25;
      if (focusNode >= 0 && (tree.parent[n] === focusNode || n === focusNode)) cost -= 1;
      if (cost < least) {
        least = cost;
        distance = Math.sqrt(square);
        node = n;
      }
    }
    return node < 0 ? null : { node, distance };
  }

  // ---- Drawing ----

  draw(frame) {
    this.width = frame.width / frame.pixelRatio;
    this.height = frame.height / frame.pixelRatio;
    if (this.light <= 0) return;
    const { gl, clock } = this;
    const pace = Math.max(this.pace, 1e-3);
    const { slow, fast, part } = LOOK.step;
    this.step = Math.min(slow, Math.max(fast, part / pace));
    const [alone, together] = LOOK.single.pace;
    this.single = 1 - smoothstep(0, 1, Math.log(pace / alone) / Math.log(together / alone));
    const ease = this.focusEase(frame.time);
    this.dim = this.dimFrom + (this.dimTo - this.dimFrom) * ease;

    gl.disable(gl.DEPTH_TEST);
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.FUNC_ADD);
    gl.blendFunc(gl.ONE, gl.ONE);
    this.fed = 0;
    this.fedTint[3] = 0;
    if (this.tree && clock >= 0) this.feed(pace);
    this.drawOrb(frame, pace);
    if (this.tree && this.reveal > 0 && clock >= 0) this.drawTree(frame, pace, ease);
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
  }

  drawTree(frame, pace, ease) {
    const { gl, clock } = this;
    this.measure(frame);
    this.setWaves(pace);

    const there = after(this.appears, clock);
    let u = this.use('lines', frame, pace);
    this.setStanding(u, pace, ease, there);
    gl.bindVertexArray(this.standing.lines);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, there);
    u = this.use('points', frame, pace);
    this.setStanding(u, pace, ease, there);
    gl.bindVertexArray(this.standing.points);
    gl.drawArrays(gl.POINTS, 0, there);

    this.drawTrail(frame, pace);
    this.drawFlows(frame, pace);

    const waits = GAPS[3] * this.step;
    this.drawRuns(frame, pace, waits);
    this.drawFlashes(frame, pace, waits);
    this.drawBest(frame, pace);
    this.drawBolts(frame, pace);
    this.drawCuts(frame, pace, waits);
    this.drawBeads(frame, pace);
    this.drawGlows(frame, pace);
  }

  /** There before the first line, brighter for a moment with every iteration. */
  drawOrb(frame, pace) {
    const { gl, clock, found, dim } = this;
    const { radius, least, most, kindle, cool } = LOOK.orb;
    const grow = Math.max(1, frame.height / 1440);
    const { program: p, uniforms: u } = this.programs.orb;
    const last = this.tree ? after(found, clock) : 0;
    const since = last > 0 ? (clock - found[last - 1]) / pace : 99;
    const kindled = smoothstep(0, 0.08, since) * Math.exp(-since / cool);
    gl.useProgram(p);
    gl.uniformMatrix4fv(u.uViewProj, false, frame.viewProj);
    gl.uniform2f(u.uSize, frame.width, frame.height);
    gl.uniform4f(u.uOrb, ROOT[0], ROOT[1], ROOT[2], radius);
    gl.uniform3f(u.uRound, least * grow, most * grow, 0.5 * frame.height * frame.proj[5]);
    gl.uniform1f(u.uTime, frame.time);
    gl.uniform4f(u.uFed, this.fedTint[0], this.fedTint[1], this.fedTint[2], Math.min(0.6, this.fedTint[3]));
    gl.uniform1f(u.uGlow, this.light * (1 + kindle * kindled + this.fed) * (1 - 0.6 * dim));
    gl.bindVertexArray(this.empty);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  use(name, frame, pace) {
    const { gl } = this;
    const { program: p, uniforms: u } = this.programs[name];
    gl.useProgram(p);
    gl.uniformMatrix4fv(u.uViewProj, false, frame.viewProj);
    gl.uniform2f(u.uSize, frame.width, frame.height);
    gl.uniform2fv(u.uDepth, this.depth);
    gl.uniform1f(u.uClock, this.clock);
    gl.uniform1f(u.uPace, pace);
    gl.uniform1f(u.uStep, this.step);
    gl.uniform1f(u.uLight, this.light);
    gl.uniform1f(u.uReveal, this.reveal);
    gl.uniform1f(u.uDim, this.dim);
    gl.uniform1f(u.uSingle, this.single);
    // A line is as wide on every screen, so on a small one all of them together are denser.
    gl.uniform1f(u.uFine, Math.min(1.3, (frame.height / 1440) ** 0.7));
    gl.uniform1f(u.uGrow, Math.max(1, (frame.height / 1440) ** 0.7));
    return u;
  }

  setStanding(u, pace, ease, there) {
    const { gl } = this;
    gl.uniform3fv(u.uWave, this.waves);
    gl.uniform2uiv(u.uWaveBit, this.waveBits);
    gl.uniform1f(u.uFresh, Math.min(1, Math.sqrt(LOOK.lines.calm / pace)));
    gl.uniform1f(u.uFocusEase, ease);
    if (u.uFirsts) gl.uniform1fv(u.uFirsts, this.firstEvents);
    const { less, pace: [slow, fast] } = LOOK.storm;
    const storm = smoothstep(0, 1, Math.log(pace / slow) / Math.log(fast / slow)) * (1 - smoothstep(0, 1.5, (this.clock - this.events) / pace));
    gl.uniform1f(u.uCalm, 1 - less * storm);
    const [light, crowd] = LOOK.lines.few;
    gl.uniform1f(u.uFew, light * (1 - smoothstep(0, 1, Math.sqrt(there / crowd))));
  }

  /** From where to where the tree reaches, as seen from the eye. */
  measure({ view }) {
    const { box, depth } = this;
    let near = Infinity;
    let far = -Infinity;
    for (let c = 0; c < 8; c++) {
      const x = box[c & 1 ? 3 : 0];
      const y = box[c & 2 ? 4 : 1];
      const z = box[c & 4 ? 5 : 2];
      const w = -(view[2] * x + view[6] * y + view[10] * z + view[14]);
      if (w < near) near = w;
      if (w > far) far = w;
    }
    // The corners of the box are empty.
    const spare = 0.14 * (far - near);
    depth[0] = Math.max(near + spare, 0.5);
    depth[1] = Math.max(far - spare - depth[0], 1);
  }

  /** The last two iterations: each lights up, from the root outwards, what it is going to visit again. */
  setWaves(pace) {
    const { waves, waveBits, tree, clock } = this;
    const { iterations } = tree;
    waves.fill(0);
    waveBits.fill(0);
    let i = 0;
    while (i + 1 < iterations.length && iterations[i + 1].from <= clock) i++;
    for (let w = 0; w < 2 && i - w > 0; w++) {
      const { from, to } = iterations[i - w];
      const front = (clock - from) / pace / LOOK.wave.seconds;
      if (front > 1.6) continue;
      waves[3 * w] = front * 1.15;
      // One that is over in a moment is no wave.
      waves[3 * w + 1] = smoothstep(0.5 * LOOK.wave.least, 2 * LOOK.wave.least, (to - from) / pace) * (1 - smoothstep(1, 1.6, front));
      waves[3 * w + 2] = from;
      waveBits[w] = (1 << Math.min(i - w, 31)) >>> 0;
    }
  }

  drawRuns(frame, pace, waits) {
    const { gl, clock, entered } = this;
    const { budget, seconds } = LOOK.runs;
    const window = seconds + waits + this.step;
    const last = after(entered.times, clock);
    const first = after(entered.times, clock - window * pace);
    const count = last - first;
    if (count === 0) return;
    const share = Math.min(1, (budget * window) / (seconds * count));
    const u = this.use('runs', frame, pace);
    gl.uniform1f(u.uShare, share);
    this.aim(entered, entered.lines, first);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, count);
  }

  /** A soft light for every run of the network; when there are too many, for a fair part of them. */
  drawFlashes(frame, pace, waits) {
    const { gl, clock, entered } = this;
    const { budget, gone } = LOOK.flash;
    const seconds = gone + waits + this.step;
    const last = after(entered.times, clock);
    const first = after(entered.times, clock - seconds * pace);
    const count = last - first;
    if (count === 0) return;
    const [wide, few] = LOOK.flash.spread;
    const room = Math.max(few, Math.min(1, this.spreadOf(pace, gone) / wide));
    const u = this.use('flashes', frame, pace);
    gl.uniform1f(u.uShare, Math.min(1, (budget * room * seconds) / (gone * count)));
    gl.uniform1fv(u.uFirsts, this.firstEvents);
    gl.bindVertexArray(entered.points);
    gl.drawArrays(gl.POINTS, first, count);
  }

  /** How far apart the points of the last `seconds` lie, by a small sample that is always the same. */
  spreadOf(pace, seconds) {
    const { levels, clock, layout, tree } = this;
    const { position } = layout;
    const oldest = clock - seconds * pace;
    const many = after(levels[0], clock) - after(levels[0], oldest);
    const events = levels[Math.min(levels.length - 1, Math.max(0, Math.floor(Math.log2(Math.max(1, many / 60)))))];
    let sum = 0;
    let x = 0;
    let y = 0;
    let z = 0;
    let square = 0;
    for (let i = after(events, oldest); i < events.length && events[i] <= clock; i++) {
      const n = 3 * tree.node[events[i]];
      const age = (clock - events[i]) / (seconds * pace);
      const w = 4 * age * (1 - age);
      sum += w;
      x += w * position[n];
      y += w * position[n + 1];
      z += w * position[n + 2];
      square += w * (position[n] ** 2 + position[n + 1] ** 2 + position[n + 2] ** 2);
    }
    if (sum < 1e-6) return Infinity;
    return Math.sqrt(Math.max(0, square / sum - (x * x + y * y + z * z) / (sum * sum)));
  }

  // ---- Values on their way back, threads, the first points ----

  /** Adds the path from a node to the root, with a light on it that has come as far as `at` (1: the root); `head`: light of a point that runs ahead. */
  addBack(node, at, light, tint, head) {
    const { flows, tree, layout } = this;
    const { parent } = tree;
    const { position, way } = layout;
    const { data } = flows;
    const whole = way[node];
    for (let n = node; n > 0 && flows.count < MOST_FLOW; n = parent[n]) {
      const from = 1 - way[n] / whole;
      const to = 1 - way[parent[n]] / whole;
      if (at < from - 0.05 || at > to + 2 * LOOK.back.tail) continue;
      this.addFlow(data, 3 * n, 3 * parent[n], position, from, to, at, light, tint);
      if (head > 0 && at >= from && at < to) this.addGlow(n, head, LOOK.firsts.radius[0] * 0.75, tint, (at - from) / (to - from));
    }
  }

  addFlow(data, a, b, position, from, to, at, light, tint) {
    const o = FLOW * this.flows.count++;
    for (let k = 0; k < 3; k++) {
      data[o + k] = position[a + k];
      data[o + 3 + k] = position[b + k];
      data[o + 10 + k] = tint[k];
    }
    data[o + 6] = from;
    data[o + 7] = to;
    data[o + 8] = at;
    data[o + 9] = light;
  }

  /** A point of light at a node, or `on` of the way from it to its parent. */
  addGlow(node, light, radius, tint, on = 0) {
    const { glows, layout, tree } = this;
    if (light <= 0 || glows.count >= MOST_GLOW) return;
    const { data } = glows;
    const o = GLOW * glows.count++;
    const { position } = layout;
    const next = tree.parent[node];
    for (let k = 0; k < 3; k++) {
      data[o + k] = position[3 * node + k] + (position[3 * next + k] - position[3 * node + k]) * on;
      data[o + 3 + k] = tint[k];
    }
    data[o + 6] = light;
    data[o + 7] = radius;
  }

  /** Gathers for this picture what is on its way, and how much of it reaches the root. */
  feed(pace) {
    const { tree, clock, single, firstEvents, tint, flows, glows, levels } = this;
    const { first, node, trace } = tree;
    const { seconds, after: later, light: [alone, crowded], budget, orb } = LOOK.back;
    flows.count = glows.count = 0;
    let fed = 0;
    const arrive = (at) => smoothstep(0.93, 1, at) * (1 - smoothstep(1, 2, at));

    firstEvents.fill(-1);
    for (let i = 0; i < this.firsts.length && i < firstEvents.length; i++) {
      const { node: n, value, lit, back } = this.firsts[i];
      firstEvents[i] = first[n];
      valueTint(value, tint);
      const { light, radius } = LOOK.firsts;
      this.addGlow(n, lit * (light[1] + (light[0] - light[1]) * single), radius[1] + (radius[0] - radius[1]) * single, tint);
      if (back > 0 && back < 2) {
        const strong = LOOK.firsts.back * smoothstep(0, 0.08, back) * (1 - smoothstep(1, 1.4, back));
        this.addBack(n, back, strong, tint, strong);
        fed += arrive(back);
        this.colourOrb(tint, 0.6 * arrive(back));
      }
    }

    // Of the others so many that their number stays about the same at every pace.
    const long = seconds * 1.4;
    const start = later + this.step;
    const oldest = clock - (long + start) * pace;
    const youngest = clock - start * pace;
    const many = after(levels[0], youngest) - after(levels[0], oldest);
    const level = Math.min(levels.length - 1.001, Math.max(0, Math.log2(Math.max(1, many / (budget * 1.4)))));
    const k = Math.floor(level);
    const events = levels[k];
    const light = crowded + (alone - crowded) * single;
    for (let i = after(events, oldest); i < events.length && events[i] <= youngest; i++) {
      const e = events[i];
      if (firstEvents.includes(e)) continue;
      const share = hash(e, 21) < 2 ** -(k + 1) ? 1 : 1 - (level - k);
      const at = ((clock - e) / pace - start) / seconds;
      valueTint(trace.value[e], tint);
      this.addBack(node[e], at, light * share * smoothstep(0, 0.1, at), tint, 1.6 * single * share);
      fed += 0.12 * share * arrive(at);
      this.colourOrb(tint, 0.05 * share * arrive(at));
    }
    this.fed = orb * Math.min(1.5, fed);
    this.feedThreads(pace);
  }

  /** A thread that has come as far as `drawn`, and the light on its way back along it, at `home` (1: the node). */
  addThread(node, twin, drawn, light, home, lent, tint) {
    const { flows, arc } = this;
    const { position } = this.layout;
    const { bow, steps } = LOOK.threads;
    if (flows.count + 2 * steps > MOST_FLOW) return;
    const a = 3 * node;
    const b = 3 * twin;
    const x = position[b] - position[a];
    const y = position[b + 1] - position[a + 1];
    const z = position[b + 2] - position[a + 2];
    const square = x * x + y * y + z * z;
    // It swings out upwards, across its own way.
    const up = 1 / Math.max(0.05, Math.sqrt(1 - Math.min(1, (y * y) / square)));
    const swing = 4 * bow * Math.sqrt(square) * up;
    for (let i = 0; i <= steps; i++) {
      const t = i / steps;
      const out = swing * t * (1 - t);
      arc[3 * i] = position[a] + x * t - ((x * y) / square) * out;
      arc[3 * i + 1] = position[a + 1] + y * t + (1 - (y * y) / square) * out;
      arc[3 * i + 2] = position[a + 2] + z * t - ((z * y) / square) * out;
    }
    for (let i = 0; i < steps * drawn; i++) this.addFlow(flows.data, 3 * i, 3 * i + 3, arc, i / steps, (i + 1) / steps, 99, light * Math.min(1, steps * drawn - i), LOOK.colour.even);
    if (home <= 0 || home >= 2) return;
    for (let i = steps; i > 0; i--) this.addFlow(flows.data, 3 * i, 3 * i - 3, arc, 1 - i / steps, 1 - (i - 1) / steps, home, lent, tint);
  }

  /** Mixes a colour into what the orb takes on. */
  colourOrb(tint, much) {
    const { fedTint: all } = this;
    if (much <= 0) return;
    const sum = all[3] + much;
    for (let k = 0; k < 3; k++) all[k] += ((tint[k] - all[k]) * much) / sum;
    all[3] = sum;
  }

  /** The thread shoots across to the twin, which lights up; its light comes back along it. */
  feedThreads(pace) {
    const { threads, clock, tree, tint } = this;
    const { there, back, gone, light, lent } = LOOK.threads;
    for (let i = 0; i < threads.length; i++) {
      const { event, node, twin } = threads[i];
      const age = (clock - event) / pace - this.step;
      if (age <= 0 || age >= gone + 0.6) continue;
      const value = tree.value[twin];
      valueTint(value === UNSCORED ? tree.score[twin] : value, tint);
      const drawn = 1 - (1 - clamp01(age / there)) ** 2;
      const fades = 1 - smoothstep(back, gone, age);
      // In the colour of nothing while it reaches out; what comes back has that of the value.
      const home = (age - there) / (back - there);
      this.addThread(node, twin, drawn, light * fades, home, lent * (1 - smoothstep(1.2, 2, home)), tint);
      const radius = LOOK.flash.radius.old;
      this.addGlow(twin, 2.4 * smoothstep(0.85 * there, 1.1 * there, age) * (1 - smoothstep(back, gone + 0.3, age)), radius[0] * 0.8, tint);
      this.addGlow(node, 2.0 * smoothstep(0.9 * back, 1.1 * back, age) * (1 - smoothstep(back + 0.3, gone + 0.6, age)), radius[0] * 0.7, tint);
    }
  }

  drawFlows(frame, pace) {
    const { gl, flows } = this;
    if (flows.count === 0) return;
    gl.bindBuffer(gl.ARRAY_BUFFER, flows.buffer);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, flows.data, 0, FLOW * flows.count);
    const u = this.use('flows', frame, pace);
    gl.uniform1f(u.uWidth, LOOK.back.width);
    gl.bindVertexArray(flows.lines);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, flows.count);
  }

  drawGlows(frame, pace) {
    const { gl, glows } = this;
    if (glows.count === 0) return;
    gl.bindBuffer(gl.ARRAY_BUFFER, glows.buffer);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, glows.data, 0, GLOW * glows.count);
    this.use('glows', frame, pace);
    gl.bindVertexArray(glows.points);
    gl.drawArrays(gl.POINTS, 0, glows.count);
  }

  /**
   * The size, 0..255, from which on things may act so that no more than
   * `budget` do at once, when each lasts `seconds`. Those about to begin count
   * already in part, so that it moves smoothly and nothing is cut short.
   */
  leastSize({ times, sizes }, pace, seconds, budget) {
    const { clock, crowd } = this;
    const ahead = 0.4 * seconds;
    const span = (seconds + ahead) * pace;
    const until = after(times, clock + ahead * pace);
    crowd.fill(0);
    for (let i = after(times, clock - span); i < until; i++) {
      const age = (clock - times[i]) / pace;
      crowd[sizes[i]] += age < 0 ? 1 + age / ahead : age < seconds ? 1 : 1 - (age - seconds) / ahead;
    }
    let sum = 0;
    for (let size = 254; size >= 0; size--) {
      if (sum + crowd[size] > budget) return size - (budget - sum) / crowd[size];
      sum += crowd[size];
    }
    return -1;
  }

  /** The largest of the refuted branches; one by one, all of them. */
  drawCuts(frame, pace, waits) {
    const { gl, clock, left } = this;
    const { gone, budget, last: [from, rest] } = LOOK.cuts;
    const seconds = 1.4 * gone;
    // Those that still wait for their line count too: when the clock slows down they would all come at once.
    const window = seconds + waits + this.step;
    const last = after(left.times, clock);
    const first = after(left.times, clock - window * pace);
    if (last === first) return;
    const least = this.leastSize(left, pace, window, (budget * window) / seconds);
    const light = 1 - (1 - rest) * smoothstep(from, 1, clock / this.events);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    let u = this.use('cuts', frame, pace);
    gl.uniform1f(u.uLight, this.light * light);
    gl.uniform1f(u.uLeast, least);
    this.aim(left, left.lines, first);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, last - first);
    u = this.use('cutPoints', frame, pace);
    gl.uniform1f(u.uLight, this.light * light);
    gl.uniform1f(u.uLeast, least);
    gl.bindVertexArray(left.points);
    gl.drawArrays(gl.POINTS, first, last - first);
    gl.blendFunc(gl.ONE, gl.ONE);
  }

  drawBolts(frame, pace) {
    const { gl, clock, bolts } = this;
    const { head, tail, budget } = LOOK.bolts;
    const seconds = 0.4 * head + tail;
    const last = after(bolts.times, clock);
    const first = after(bolts.times, clock - seconds * pace);
    const from = bolts.first[first];
    const count = bolts.first[last] - from;
    if (count === 0) return;
    const u = this.use('bolts', frame, pace);
    gl.uniform1f(u.uLeast, this.leastSize(bolts, pace, seconds, budget));
    this.aim(bolts, bolts.lines, from);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, count);
  }

  /** The steps of the best line, and of those replaced a moment ago, which are still fading. */
  findBest(pace) {
    const { clock, found, firstStep, best } = this;
    const last = after(found, clock);
    let first = Math.max(0, last - 1);
    while (first > 0 && (clock - found[first]) / pace < 6 * LOOK.best.fade) first--;
    best.from = firstStep[first];
    best.count = firstStep[last] - best.from;
  }

  useBest(name, frame, pace) {
    const { way, rest, width } = LOOK.best.pulse;
    const u = this.use(name, frame, pace);
    this.gl.uniform1f(u.uPulse, -2 * width + (1 + 4 * width) * Math.min(1, (frame.time % (way + rest)) / way));
    return u;
  }

  drawBest(frame, pace) {
    const { gl, best } = this;
    this.findBest(pace);
    if (best.count === 0) return;
    this.useBest('best', frame, pace);
    this.aim(best, best.lines, best.from);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, best.count);
  }

  /** The orbs at its positions, over all lines. */
  drawBeads(frame, pace) {
    const { gl, clock, best, events } = this;
    if (best.count === 0) return;
    const { running } = LOOK.beads;
    const u = this.useBest('beads', frame, pace);
    gl.uniform2f(u.uBead, 0.5 * frame.height * frame.proj[5], running + (1 - running) * smoothstep(0, 1.5, (clock - events) / pace));
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.bindVertexArray(best.points);
    gl.drawArrays(gl.POINTS, best.from, best.count);
    gl.blendFunc(gl.ONE, gl.ONE);
  }

  /** From the position the engine looks at now back to the root, and the same for the last few it looked at. */
  drawTrail(frame, pace) {
    const { gone, fade, events: most } = LOOK.trail;
    const shown = 1 - smoothstep(gone[0], gone[1], pace);
    if (shown <= 0) return;
    const { gl, clock, tree, layout, trailData: data, trail, stamp } = this;
    const { node, parent, score, first } = tree;
    const { position } = layout;
    const now = Math.min(Math.floor(clock), this.events - 1);
    let count = 0;
    const picture = ++this.pictures;
    for (let j = 0; j < most && now - j >= 0; j++) {
      const e = now - j;
      // Its place on the board ends when the next one is entered.
      const over = j === 0 ? Math.max(0, clock - this.events) / pace : (clock - e - 1) / pace;
      const light = shown * Math.exp(-over / fade);
      if (light < 0.01) break;
      for (let n = node[e]; n > 0 && stamp[n] !== picture && count < MOST_TRAIL; n = parent[n]) {
        stamp[n] = picture;
        const x = 1 - clamp01((clock - e) / pace / this.step);
        const way = first[n] === e ? 1 - x * x : 1;
        const o = TRAIL * count++;
        const a = 3 * parent[n];
        const b = 3 * n;
        for (let k = 0; k < 3; k++) {
          data[o + k] = position[a + k];
          data[o + 3 + k] = position[a + k] + (position[b + k] - position[a + k]) * way;
        }
        data[o + 6] = light;
        data[o + 7] = scoreByte(score[n]) / 255;
      }
    }
    if (count === 0) return;
    gl.bindBuffer(gl.ARRAY_BUFFER, trail.buffer);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, data, 0, TRAIL * count);
    this.use('trail', frame, pace);
    gl.bindVertexArray(trail.lines);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, count);
  }

  dispose() {
    const { gl } = this;
    for (const { program: p } of Object.values(this.programs)) gl.deleteProgram(p);
    for (const { buffer, lines, points } of [this.standing, this.entered, this.left, this.best, this.trail, this.bolts, this.flows, this.glows]) {
      gl.deleteBuffer(buffer);
      gl.deleteVertexArray(lines);
      gl.deleteVertexArray(points);
    }
    gl.deleteBuffer(this.focusBuffer);
    gl.deleteVertexArray(this.empty);
    this.tree = null;
  }
}
