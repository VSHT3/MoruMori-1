// The picture: connections, stars, rings, score and the room they hang in,
// drawn as light into a linear HDR image, then bloom and grade.
//
// Positions and values of the nodes are worked out on the CPU once per image
// and handed to every shader in one texture, so lines, stars, `pick` and
// `nodePosition` cannot disagree. Along a connection the shader follows the wave.
//
// How the body reacts to a move is worked out once, in `Layer.react`, from the
// differences between two signals; every image only adds up what is left of the
// last moves at that moment.

import { FORGE, HEART, STRUCK, figure } from '../forge.js';
import { OPENING, ringTime, threadTime } from '../opening.js';
import { ACROSS, ALONG, BOARD, LOBE, PHASE, SCORE, edgeBlocks, edgeEnds, halfOf, inHalf, nodeIds, placeNodes } from '../scene.js';
import {
  clamp01,
  freeMultisampled,
  freeTarget,
  hash,
  multisampled,
  program,
  smoothstep,
  target,
} from './util.js';

/** Everything there is to tune. Colours are linear light; pixels are those of a picture 1440 high. */
export const LOOK = {
  colour: {
    teal: [0.035, 0.8, 0.64],
    cyan: [0.08, 0.6, 1.0],
    blue: [0.09, 0.25, 1.0],
    violet: [0.2, 0.1, 0.78], // negative values
    gold: [1.0, 0.6, 0.15], // only the lines that leave the moved piece
    white: [0.94, 0.98, 1.0], // score for White, brightest cores
    cold: [0.34, 0.25, 1.0], // score for Black
  },

  wave: { reach: 1.25, width: 0.18 },

  lines: {
    mist: 0.0085, // light of every live connection, by value
    clear: 0.19, // extra light of the strong ones, by value ^ power
    power: 3.2,
    strong: 0.55, // from this value on: full resolution, packets
    faint: 0.0003, // light below which a line is drawn without smooth edges
    width: 1.05, // pixels at `near` units from the eye
    widen: 0.35, // how much wider the strongest are
    near: 21,
    nearest: 1.25, // times that width, at most
    afar: 60, // from this distance on everything loses light as fast as it gets small
    blur: [2, 5], // most pixels of defocus: weak, strong
    flare: 0.3, // light of a line whose value grows
    thread: 0.55, // of an input fibre that woke a star
    dark: 0.85, // how much of its light a line loses for a moment when its value falls
    gold: 1.1, // the lines from the moved piece's squares
    goldReach: 0.33, // of their way
    core: 0.7, // white in the middle of the strongest
    segments: { live: [14, 26], film: [20, 36] }, // weak, strong; they cost next to nothing, covered pixels do
    referenceEdges: 150049, // smaller nets get brighter lines
    sway: 0.05,
  },

  // Each block of connections. The input runs from its square to its star in one
  // long soft curve: `out` and `into` are the lengths of its level runs at both
  // ends, of the way along x, `lift` how high it rises at first, `fray` how
  // loose the fibres are, of their length, `trunk` a point (x, along the half,
  // across from the middle) that gathers them, by `pull`. All others are
  // straight; a `trunk` bends them once, sharply. `taper`: how much of the way
  // the light is held back at both ends, where many lines meet.
  paths: {
    input: { gain: 0.042, taper: [0.4, 0.22], trunk: [-5.4, 0, 1.7], pull: 0.34 },
    pair: { gain: 22, taper: [0, 0] },
    mix: { gain: 7.5, taper: [0, 0.2] },
    deep: { gain: 6.5, taper: [0.04, 0] },
    out: { gain: 32, taper: [0, 0.08] },
    direct: { gain: 2.6, taper: [0, 0.25], trunk: [8.4, 0, 1.0], pull: 0.5 },
  },
  stream: { out: 0.24, into: 0.42, lift: 1.15, fray: 0.07, spread: 0.045, seconds: 0.25 }, // the last: for the foot to follow a new piece's height

  packets: { light: 0.85, idle: 0.55, idleSpeed: 0.055, head: 0.0016, tail: 0.009, spread: 0.13 },

  links: { base: 0.05, light: 1.25, width: 1.0, ring: 0.2, flash: 1.5, spark: 3.2, seconds: 0.2, segments: { live: 22, film: 28 } },

  // radius: [asleep, added when fully awake], in scene units.
  nodes: {
    square: [0.05, 0.05],
    star: [0.017, 0.036],
    product: [0.013, 0.04],
    ring1: [0.06, 0.2],
    ring2: [0.04, 0.15],
    score: [0.17, 0.2],
    halo: 5, // quad size in core radii
    scoreHalo: 5.5,
    maxPixels: 260,
    asleep: 0.4,
    core: 1.9,
    glow: 0.09,
    flash: 5.5, // white-hot core of a star that gains
    flashGlow: 0.3, // and the light around it
    swell: 0.7, // how much bigger it gets
    dark: 0.9, // how much of its light a star that loses gives up for a moment
    knee: 5, // pixels; from here on a star grows slowly as the eye comes near
    blur: 14, // most pixels of defocus
  },

  score: { surface: 2.6, corona: 0.56, halo: 0.015, flare: 1.5, pulse: 0.65 },

  // What a move does. Only the stars that changed most act, each for itself.
  // Lengths in scene units, times in seconds.
  react: {
    change: [0.13, 0.21], // the share of all activity that changes, in quiet moves and in captures
    actors: [60, 150], // so many stars act then
    least: 0.015, // change of value below which none does
    snap: [0.05, 0.15], // how far a star jumps, at least and at most
    out: 0.06, // how long that takes
    back: 0.25,
    answers: 3, // so many of its linked stars answer a strong one
    answer: 0.22, // how strongly, compared with the strongest change
    answerers: 0.35, // the part of the actors that gets an answer
    phases: 0.18, // from the first star a signal reaches to the last, in parts of its whole way
    strokes: { input: 0, pair: 26, mix: 34, deep: 30, out: 9, direct: 40 }, // so many lines light up in each block
    flare: 0.2, // how long gains burn
    dark: [0.4, 0.3], // how long losses stay dark, and how long they take to settle
    hush: 0.38, // how much of its light everything else gives up meanwhile
    slow: 0.9, // seconds of travel from which a move has all its actors and its white; quicker ones have fewer, in colour
    fewest: 0.3, // the part of them that is left in the quickest
    budget: 80, // light of all threads that may flash together, before they share
    ring: 0.12, // of the radius: how far a fully active neuron stands off its circle
  },

  // An unhurried move (`react.slow`) strikes as lightning instead. Everything
  // else goes dim; in each half a few bolts run from the stars that changed most
  // from link to link, then the strongest lines onwards take the light to the
  // score. Moments are parts of the signal's whole way, unless in seconds.
  bolts: {
    dim: 0.83, // how much of its light everything else gives up
    dimming: [0.35, 0.9], // seconds: going dim, coming back
    many: [2, 4], // bolts in each half, for quiet moves and captures
    hops: [4, 8],
    least: 0.008, // a star whose value changes less is no way for a bolt
    apart: 1.3, // scene units between the stars where two bolts begin
    begin: 0.3, // the first bolt; the others follow
    end: 0.75, // the last one has arrived
    hop: [0.02, 0.016], // for one hop, and more for each scene unit of its length
    pause: 0.017, // at a star
    fork: 0.45, // how often a bolt forks at a star, twice at most
    pair: { most: 12, from: 0.56, to: 0.72, draw: 0.045 },
    mix: { most: 14, from: 0.68, to: 0.8, draw: 0.045 },
    deep: { most: 12, from: 0.8, to: 0.89, draw: 0.04 },
    out: { most: 7, from: 0.9, to: 0.95, draw: 0.05 },
    direct: { most: 14, from: 0.56, to: 0.88, draw: 0.11 },
    fibre: 2.4, // light on its way from the moved piece to the stars where they begin
    width: 1.75,
    leader: 1.0, // light of the thread behind the head
    head: 10, // white, at the tip
    tail: 0.28, // its length in scene units
    back: 5.5, // light of a return stroke
    glow: 0.55, // seconds in which the path goes out
  },

  // One net turning into another. Every node has its own moment to lock, a part
  // of the whole time; src/sound.js clicks at the same ones. The rest in seconds.
  lock: {
    star: [0.42, 0.46, 0.04], // at the board's side of a half, how much later at its far side, plus or minus
    product: [0.86, 0.92],
    ring1: [0.88, 0.94], // one neuron after the other
    ring2: [0.92, 0.98],
    haste: 2.3, // 1 would be steady; more: slow to leave, fast to arrive
    over: [0.03, 0.12], // how far beyond its place: part of its way, and at most
    ringing: 0.09, // how long until it holds
    value: 0.045, // in which the new value shows
    flare: 1.1,
    split: 0.15, // how long before its lock a new star leaves its neighbour
    link: 0.07, // for a link to shoot across
    line: 0.13,
    slack: 0.14, // of its length
    letGo: 0.06, // for an old line to spring back
    dial: 3, // degrees a ring turns with each neuron
  },

  // From the nearest star to the farthest: how much light and width is left,
  // how white the near ones are and how blue the far ones.
  depth: { light: [2.2, 0.34], width: [1.3, 0.72], white: 0.18, blue: 0.6 },

  // Where many awake stars stand close together, their links and halos share the
  // light, so that single ones stay visible. `room`: so many stars may stand
  // within `reach` of one before that begins; `share`: how much they give up.
  crowd: { reach: 0.7, room: 24, share: 6.5 },

  // The opening, by the timetable in src/opening.js. Seconds.
  opening: {
    onwards: 40, // from here on the lines behind the stars may come
    line: 0.7, // for one of those to draw itself
    link: 0.5,
    head: 3.0, // light of the tip of the first threads as they draw themselves
    laterHead: 5, // how much brighter than themselves the tips of all other lines are
    alone: 10, // so many threads come before any star gets a second one
    first: 0.5, // light of the first threads; the later ones have their own
    firstUntil: [31.5, 37], // the first ones are those that begin before
    others: 1, // after the last first thread all others stand
    dark: [30, 45], // the room and its dust stay dark until then
  },

  // Depth of field: all of it when the sharp place is `close`, none when it is
  // `far`; on the page only the part `blur` of the camera's.
  lens: { close: 4.5, far: 9, blur: 0.25 },

  drift: { amount: 0.03, breath: 0.008 },

  // The whole network drawn together to one point of light (`galaxy.body`), by
  // its scale: from where to where it fades out, and the point comes up.
  body: { fades: [0.002, 0.016], comes: [0.003, 0.02], point: 2.6, light: 9, halo: 0.35 }, // pixels, light

  // A network coming into being (`galaxy.birth`). `seconds`: how long each kind
  // is meant to take from 0 to 1; flares and drawing are as quick as in the
  // opening then. `settle`: at the end, until the last flare is out.
  // `order`: when, on the way of `lines`, those of each block draw themselves.
  birth: {
    seconds: { stars: 16, links: 10, lines: 8, rings: 6, sun: 2 },
    settle: 1.2,
    order: { input: [0.7, 1], pair: [0, 0.35], mix: [0.2, 0.6], deep: [0.45, 0.75], out: [0.65, 0.85], direct: [0, 0.6] },
  },

  // The same out of sparks (`galaxy.forge`, src/forge.js). `value` of a star
  // that has no own one yet; `near`: more light for what is close to the eye; `struck`: how threads flash with a
  // star that is hit; `front`: the shock that runs along them, `meet` where two
  // of them do; `head`, `trail`: light of a thread on its way, and how long that
  // is in scene units; `snap`, `letGo`, `taut`: seconds for a thread that
  // tears, lets go, pulls tight; `line`: for a line to a product or neuron,
  // `follow`: until its last one has set out, `bloom`: for the neuron to grow; `glow`: light of stars and threads
  // that have no own one yet; `fine`: of that, for threads inside a body.
  // `back`: how much brighter everything gets where the sun's light runs back.
  forge: { value: 0.8, near: 1.3, struck: 0.4, front: 6, meet: 9, head: 3.2, trail: 1.3, back: 5, snap: 0.22, letGo: 0.8, taut: 0.7, line: 1, follow: 1.1, bloom: 0.65, glow: 1.6, fine: 0.42 },

  // From one state of the same net to the next (`galaxy.evolve`). In seconds:
  // how long a link takes to draw itself, and to spring back.
  evolve: { link: 0.3, letGo: 0.12, spread: 0.85 }, // the last: over which part of the time the links change

  focus: { seconds: 0.55, rest: 0.15, restNodes: 0.34, light: 1.7, width: 1.5, hairline: 0.9, star: 8, neighbours: 2.1 },

  room: {
    base: [0.0014, 0.0021, 0.0046],
    light: [0.004, 0.0074, 0.0135],
    lamp: [3, 17, 0],
    floor: 2, // so far below the board
    spots: [[11, 7], [6.5, 5]], // half depth and width of the lamp's pool, of the reflection
    pool: 0.55,
    reflection: 0.05,
  },

  dust: { count: 1700, box: [40, 16, 28], light: 0.075, radius: 0.0075, blur: 26 },

  bloom: { strength: 0.36, close: 0.4, closeFrom: [6, 16], smallest: 22, weights: [0.3, 0.4, 0.55, 0.75, 0.95, 1, 1, 1] }, // widest first

  grade: { toe: 1.1, whiteFrom: 1.6, whiteAt: 13, whiten: 0.88, vignette: 0.3, fringe: { live: 0, film: 0.0008 }, grain: 0.011 },
};

const KINDS = ['square', 'star', 'product', 'ring1', 'ring2', 'score'];
const PATHS = ['input', 'pair', 'mix', 'deep', 'out', 'direct'];
const [SQUARE, STAR, PRODUCT, NEURON1, , SUN] = KINDS.keys();
const COLUMNS = 64; // width of the node textures
const DATA_ROWS = 4; // texels per node: place, focus; value, flash, nearness, opacity; its change in each wave, its throw; seconds since its lock, how far it has split off, how much it bulges, seconds since it was lit in the opening or born
const RECORD = 10; // 16-bit words per connection: two ends, the value before at both ends, after each wave, its path; when it draws itself in the opening and for how long
const CLOCK = 500; // units per second of those times
const WAVES = 3; // so many signals can run through the network at once
const VALUE_RANGE = 2; // values beyond this are drawn like this
const PICTURE = 1440;
const PICK_RADIUS = 14;
const MOVES = 10; // so many moves can be felt at once
const ACTING = 0.3; // changes below this are answers of linked stars, `links.seconds` later
const STEPS = 200; // per second, in the tables of the springs
const BOLT = 36; // bytes per hop of a bolt: two ends; its start, how long it takes, two return strokes; its light, that of the strokes, what it follows
const STRAND = 28; // bytes per link: two ends, its kind, when it draws itself, when it is let go; in the forge seconds it travels, how far it hangs, when it pulls taut
const ALWAYS = -1e6;
const NEVER = 1e9;
const REGIONS = [0.25, 0.375, 0.5, 0.75, 1]; // sizes of the multisampled part of the picture

// ---- Shaders ----

const num = (x) => (Number.isInteger(x) ? x.toFixed(1) : String(x));
const vec = (v) => `vec${v.length}(${v.map(num).join(', ')})`;
const list = (type, values) => `${type}[${values.length}](${values.join(', ')})`;
const perPath = (f) => list('vec4', PATHS.map((name) => vec(f(LOOK.paths[name]))));

const COLOURS = Object.entries(LOOK.colour)
  .map(([name, v]) => `const vec3 ${name.toUpperCase()} = ${vec(v)};`)
  .join('\n');

const NOISE = `
vec3 hash3(uint a, uint b, uint c) {
  uvec3 v = uvec3(a, b, c) * 1664525u + 1013904223u;
  v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
  v ^= v >> 16u;
  v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
  return vec3(v) * (1.0 / 4294967296.0);
}
`;

/** The one point that is left of a network drawn together. */
const POINT_VS = `
uniform mat4 uViewProj;
uniform vec2 uSize;
uniform vec4 uPoint; // where, radius of its core in pixels
out vec2 vAt; // in core radii
void main() {
  vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0 - 1.0;
  vec4 clip = uViewProj * vec4(uPoint.xyz, 1.0);
  float reach = max(uPoint.w, 0.8) * 7.0;
  clip.xy += corner * reach * 2.0 / uSize * clip.w;
  gl_Position = clip;
  vAt = corner * 7.0;
}`;

const POINT_FS = `
uniform float uLight;
in vec2 vAt;
out vec4 color;
${COLOURS}
void main() {
  float q = dot(vAt, vAt), window = max(1.0 - q / 49.0, 0.0);
  float core = exp(-1.4 * q), halo = window * window / (1.0 + 1.5 * q);
  color = vec4((mix(CYAN, WHITE, 0.75) * core * ${num(LOOK.body.light)} + mix(CYAN, BLUE, 0.4) * halo * ${num(LOOK.body.halo)}) * uLight, 0.0);
}`;

const FULL_VS = `
out vec2 vUv;
void main() {
  vUv = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  gl_Position = vec4(vUv * 2.0 - 1.0, 0.0, 1.0);
}`;

/** The lens, the nodes and the wave, for everything placed in the scene. */
const SCENE_VS = `
uniform mat4 uViewProj;
uniform vec2 uSize;      // of the target, in pixels
uniform float uScale;    // target pixels per pixel of LOOK
uniform float uPx;       // target pixels per scene unit at distance 1
uniform float uBody, uShine; // size of the whole network, and its light
uniform float uEvolve; // 0..1 between two states of the same net, or negative
uniform float uFocus, uAperture, uTime, uReveal, uDim;
uniform float uOpening; // seconds, or negative
uniform float uRoom; // light of the room and its dust
uniform float uGlow; // light of stars and their threads while they are forged, else 1
uniform float uForge; // 1 while sparks forge the network
uniform float uBack; // phase the sun's light has run back to
uniform vec2 uBirth; // how far links and lines have come in being born, in seconds, or negative: all are there
uniform vec2 uDepth; // distance of the nearest star, of the farthest from there
uniform float uBudget; // the part of their light that flashes have left when many come at once
uniform float uHush; // how much light whatever does not act gives up
uniform vec3 uBolted; // 1 for a wave that strikes as lightning
uniform vec3 uFronts, uAges, uSlowness; // of the waves, oldest first: how far, seconds since the start, seconds for the whole way
uniform float uLeaving; // 1 for a net that is on its way out
uniform sampler2D uNodes, uInfo;
uniform int uRows;
${COLOURS}
${NOISE}
vec4 place(int n) { return texelFetch(uNodes, ivec2(n & ${COLUMNS - 1}, n / ${COLUMNS}), 0); } // xyz, focus
vec4 state(int n) { return texelFetch(uNodes, ivec2(n & ${COLUMNS - 1}, n / ${COLUMNS} + uRows), 0); } // value, flash, near focus, opacity
vec4 changes(int n) { return texelFetch(uNodes, ivec2(n & ${COLUMNS - 1}, n / ${COLUMNS} + 2 * uRows), 0); } // -1..1 in each wave, throw
vec4 locks(int n) { return texelFetch(uNodes, ivec2(n & ${COLUMNS - 1}, n / ${COLUMNS} + 3 * uRows), 0); } // seconds since its lock, how far split off, bulge
vec4 info(int n) { return texelFetch(uInfo, ivec2(n & ${COLUMNS - 1}, n / ${COLUMNS}), 0); } // phase, hue, kind, seed

/** 0..1: how crowded it is around a node. */
float crowdOf(vec4 info) { return (info.z - floor(info.z + 0.5)) / 0.45; }
float shared(float crowd, float awake) { return 1.0 / (1.0 + ${num(LOOK.crowd.share)} * crowd * smoothstep(0.1, 0.7, awake)); }
/** 0..1: how unhurried a wave is that needs this many seconds for its way. */
float calmOf(float slowness) { return smoothstep(${num(0.3 / LOOK.wave.reach)}, ${num(LOOK.react.slow / LOOK.wave.reach)}, slowness); }
float depthOf(float w) { return clamp((w - uDepth.x) / uDepth.y, 0.0, 1.0); }
/** Light falls off steadily from the nearest to the farthest. */
float depthLight(float d) { return ${num(LOOK.depth.light[0])} * pow(${num(LOOK.depth.light[1] / LOOK.depth.light[0])}, d); }
float depthWidth(float d) { return mix(${num(LOOK.depth.width[0])}, ${num(LOOK.depth.width[1])}, d); }
vec3 depthTint(vec3 tint, float d) {
  tint = mix(tint, WHITE, ${num(LOOK.depth.white)} * (1.0 - d) * (1.0 - d));
  return mix(tint, BLUE * 0.75, ${num(LOOK.depth.blue)} * d);
}
float defocus(float w) { return uAperture * abs(w - uFocus) / uFocus * uPx / max(w, 0.05); }
float bump(float x) { return smoothstep(0.0, 0.3, x) * (1.0 - smoothstep(0.3, 1.4, x)); }
float lit(float phase) { return uShine * smoothstep(phase, phase + 0.1, uReveal * 1.1); }
float kindle(float phase) { return bump((uReveal * 1.1 - phase) / 0.1) * min(1.0, (1.0 - uReveal) * 8.0); }
float burn(float t) { return smoothstep(0.0, 0.035, t) * exp(-max(t - 0.05, 0.0) / ${num(LOOK.react.flare)}); }
/** Seconds since a line came to be, once both its ends are locked; or, in the old net, since the first one let go of it. */
float ageOf(int na, int nb) {
  if (uForge > 0.5) return 99.0;
  float a = locks(na).x, b = locks(nb).x;
  return uLeaving > 0.5 ? max(a, b) : min(a, b);
}
/** How much of it is there at t: it shoots across, and springs back. */
float drawn(float t, float age, float seconds) {
  if (uLeaving > 0.5) return age <= 0.0 ? 1.0 : 1.0 - smoothstep(0.0, 0.12, t - 1.0 + age / ${num(LOOK.lock.letGo)} * 1.12);
  if (age > 1.3 * seconds) return 1.0;
  return age <= 0.0 ? 0.0 : 1.0 - smoothstep(-0.12, 0.02, t - age / seconds);
}
/** How much of a line is there at t in the opening, its bright head included? It has come so far on its way, 0..1. */
vec2 openingLine(float t, float way) {
  if (way <= 0.0) return vec2(0.0);
  float head = way * 1.02;
  float tip = way >= 1.0 ? 0.0 : exp(-max(head - t, 0.0) / 0.035) * (1.0 - smoothstep(0.0, 0.02, t - head));
  return vec2(1.0 - smoothstep(-0.015, 0.015, t - head), tip);
}
/** The same for a line that ends as the node at its far end lights up. */
vec2 openingLink(float t, int na, int nb, float seconds) {
  float since = min(locks(na).w, locks(nb).w + seconds);
  return openingLine(t, clamp(since / seconds, 0.0, 1.0));
}
float running(float phase) { return uForge * exp(-pow((phase - uBack) / 0.045, 2.0)); }
vec3 ramp(float h) {
  h = clamp(h, 0.0, 1.0) * 2.0;
  return h < 1.0 ? mix(TEAL, CYAN, h) : mix(CYAN, BLUE, h - 1.0);
}
/** Of a star or its threads. In the forge it goes on beyond blue, to violet at 2. */
vec3 starRamp(float h) { return uForge > 0.5 ? mix(ramp(h), VIOLET, clamp(h - 1.0, 0.0, 1.0)) : ramp(h); }
/** 0..1: how close to the eye, while the network is forged. */
float closeUp(float d) { return clamp((uGlow - 1.0) * ${num(1 / (LOOK.forge.glow - 1))}, 0.0, 1.0) * (1.0 - d) * (1.0 - d); }
`;

/**
 * Widens a point of a line to a ribbon of `width` pixels, defocus included.
 * The ribbon is never thinner than the pixel grid can show; `cover` is the
 * light it must lose for that, and for being out of focus. Width 0 hides it.
 */
const RIBBON = `
vec4 ribbon(vec4 clip, vec4 along, float side, float width, float blurLimit, out float cover) {
  vec2 dir = (along.xy * clip.w - clip.xy * along.w) * uSize;
  dir /= max(length(dir), 1e-9);
  float own = width * uScale;
  float blur = min(defocus(clip.w), blurLimit * uScale);
  float reach = own > 0.0 ? max(0.93 * sqrt(own * own + blur * blur), 1.0) : 0.0;
  cover = own > 0.0 ? 0.93 * own / reach : 0.0;
  clip.xy += vec2(-dir.y, dir.x) * side * reach * 2.0 / uSize * clip.w;
  return clip;
}
float perspective(float w) { return min(max(${num(LOOK.lines.near)} / max(w, 0.05), 0.35 * min(1.0, ${num(LOOK.lines.afar)} / max(w, 0.05))), ${num(LOOK.lines.nearest)}); }
float nearFade(float w) { return smoothstep(0.2, 1.1, w); }
`;

/** `kind`: strong (ribbon, packets), weak (ribbon) or faint (a line of one pixel; so dim that its steps cannot be seen). */
const edgeVs = (kind, segments) => `
#define SEGMENTS ${segments}
#define ${kind.toUpperCase()}
${SCENE_VS}
${RIBBON}
uniform float uDensity, uChosen;
uniform vec3 uSpread[6]; // for each path: what a strong change is worth in each wave
layout(location = 0) in uvec2 aEnds;
layout(location = 1) in vec4 aSignal; // value before at both ends, after the first and second wave
layout(location = 2) in vec4 aLast; // value after the last wave, path; start and length of its drawing in the opening
out vec4 vGlow; // light, across
#ifdef STRONG
out vec4 vSpark; // light of the packets, along
out vec4 vFlow; // phase, seed, idle flow, white core
#endif

const vec4 TRUNK[6] = ${perPath((p) => [...(p.trunk ?? [0, 0, 0]), p.pull ?? 0])};
const vec2 TAPER[6] = ${list('vec2', PATHS.map((name) => vec(LOOK.paths[name].taper)))};
const float GAIN[6] = ${list('float', PATHS.map((name) => num(LOOK.paths[name].gain)))};

float heldBack(float t, float s) { return (t + 0.12 * s + 1e-4) / (t + s + 1e-4); }

void main() {
  int path = int(aLast.y * 32767.0 + 0.5);
  int na = int(aEnds.x), nb = int(aEnds.y);
  vec4 A = place(na), B = place(nb);
  vec4 ia = info(na), ib = info(nb);
#ifdef FAINT
  float t = float(gl_VertexID) / float(SEGMENTS);
#else
  float t = float(gl_VertexID >> 1) / float(SEGMENTS);
  float side = float(gl_VertexID & 1) * 2.0 - 1.0;
#endif

  vec3 h1 = hash3(aEnds.x, aEnds.y, 1u) - 0.5;
  vec3 h2 = hash3(aEnds.x, aEnds.y, 2u) - 0.5;
  vec3 bundle = hash3(aEnds.x, uint(path), 3u) - 0.5;
  vec2 taper = TAPER[path];
  vec3 a = A.xyz, b = B.xyz;
  float s = 1.0 - t, len = distance(a, b);

  // What the line carries here, and what each wave does to it. A newer wave
  // covers what is left of the older ones. Only the lines that changed most
  // light up, of the input those that woke a star.
  float phase = mix(ia.x, ib.x, t);
  vec3 levels = vec3(aSignal.zw, aLast.x) * ${num(VALUE_RANGE)};
  vec3 moved = path == 0 ? changes(na).xyz : vec3(0.0), woken = path == 0 ? changes(nb).xyz : vec3(0.0);
  float value = mix(aSignal.x, aSignal.y, t) * ${num(VALUE_RANGE)};
  float gain = 0.0, loss = 0.0, gold = 0.0, calm = 0.0, strikes = 0.0;
  for (int i = 0; i < ${WAVES}; i++) {
    float since = uAges[i] - phase * uSlowness[i];
    float change = abs(levels[i] - value);
    float up = smoothstep(-0.02, 0.02, abs(levels[i]) - abs(value));
    float share = path == 0
      ? abs(moved[i]) * smoothstep(0.1, 0.6, change) * (0.06 + 0.94 * smoothstep(${num(0.3)}, 0.9, abs(woken[i])))
      : smoothstep(0.85, 1.6, change * uSpread[path][i]);
    float falls = up;
    if (path == 0 && uBolted[i] > 0.5) {
      share = abs(moved[i]) * mix(0.05 * share, step(1e-4, change), smoothstep(0.5, 0.9, abs(woken[i])));
      falls = 1.0;
    }
    float hot = share * burn(since);
    if (path == 0) strikes += hot * uBolted[i];
    gain += hot * falls;
    calm = max(calm, hot * calmOf(uSlowness[i]));
    loss += hot * (1.0 - up);
    gold += abs(moved[i]) * min(change, 1.0) * burn(since * 0.6);
    value = mix(value, levels[i], uEvolve < 0.0 ? smoothstep(0.0, 1.0, (uFronts[i] - phase) / ${num(LOOK.wave.width)}) : i == ${WAVES - 1} ? uEvolve : 0.0);
  }
  float av = abs(value);

  const vec3 MIDDLE = ${vec(LOBE.middle)}, ACROSS = ${vec(ACROSS)}, ALONG = ${vec(ALONG)};
  vec4 trunk = TRUNK[path];
  float mirror = dot((path == 0 ? b : a) - MIDDLE, ACROSS) < 0.0 ? -1.0 : 1.0;
  trunk.xyz = vec3(trunk.x, MIDDLE.yz + trunk.y * ALONG.yz + mirror * trunk.z * ACROSS.yz);
  vec3 p, dp;
  if (path == 0) {
    a += vec3(h1.x, 0.0, h1.z) * ${num(2 * LOOK.stream.spread)} - vec3(0.0, 0.03, 0.0);
    vec3 d = b - a;
    vec3 c1 = a + vec3(d.x * ${num(LOOK.stream.out)}, d.y * 0.1 + ${num(LOOK.stream.lift)}, d.z * 0.1);
    vec3 c2 = b - vec3(d.x * ${num(LOOK.stream.into)}, d.y * 0.1, d.z * 0.1);
    c1 = mix(c1, trunk.xyz, trunk.w * 0.6) + (h1.yzx * 1.4 + bundle * 1.2) * len * ${num(LOOK.stream.fray)};
    c2 = mix(c2, trunk.xyz, trunk.w) + (h2.zxy * 1.4 + bundle.zxy * 0.8) * len * ${num(LOOK.stream.fray)};
    float sway = ${num(LOOK.lines.sway * 0.125)} * len;
    c1.y += sway * sin(uTime * 0.31 + 6.283 * (h1.x + bundle.x));
    c2.z += sway * sin(uTime * 0.27 + 6.283 * (h2.y + bundle.y));
    p = s * s * s * a + 3.0 * s * s * t * c1 + 3.0 * s * t * t * c2 + t * t * t * b;
    dp = s * s * (c1 - a) + 2.0 * s * t * (c2 - c1) + t * t * (b - c2);
  } else {
    vec3 middle = mix((a + b) * 0.5, trunk.xyz, trunk.w);
    dp = t < 0.5 ? middle - a : b - middle;
    p = t < 0.5 ? mix(a, middle, 2.0 * t) : mix(middle, b, 2.0 * t - 1.0);
  }
  vec4 clip = uViewProj * vec4(p, 1.0);

  float hue = path == 0 ? ib.y : ia.y;
  vec3 tint = mix(VIOLET, ramp(phase * 0.85 + (hue - 0.4) * 0.45), smoothstep(-0.03, 0.03, value));
  float light = (${num(LOOK.lines.mist)} * av + ${num(LOOK.lines.clear)} * pow(av, ${num(LOOK.lines.power)})) * uDensity * GAIN[path];
  float hot = gain / (1.0 + 0.4 * gain) * mix(1.0, uBudget, path == 0 ? 1.0 : 0.5);
  if (path > 0) light *= 1.0 - 0.65 * smoothstep(0.45, 0.8, uHush); // the strongest lines would outshine a bolt
  light *= (1.0 + 2.0 * kindle(phase)) * (1.0 - uHush) * (1.0 - ${num(LOOK.lines.dark)} * min(loss, 1.0));
  light += path == 0 ? ${num(LOOK.lines.thread)} * hot + ${num(LOOK.bolts.fibre)} * strikes : ${num(LOOK.lines.flare)} * hot * uDensity * GAIN[path];
  float chosen = max(A.w, B.w) * uDim;
  light = mix(light * mix(1.0, ${num(LOOK.focus.rest)}, uDim), ${num(LOOK.focus.light)} * uChosen * (0.16 * uChosen + av + hot) * smoothstep(0.0, 0.01, av), chosen);
  if (path == 0) tint = mix(tint, ramp(ib.y), min(1.5 * hot, 1.0)); // of its star, or teal and violet add up to grey
  tint = mix(tint, WHITE, (path == 0 ? 0.12 : mix(0.2, 0.55, min(calm, 1.0))) * min(hot, 1.0));
  gold *= ${num(LOOK.lines.gold)} * GAIN[path] * (1.0 - smoothstep(0.0, ${num(LOOK.lines.goldReach)}, t)) * mix(1.0, 0.35, uDim * (1.0 - chosen));

  float back = running(phase);
  light *= 1.0 + ${num(LOOK.forge.back)} * back;
  tint = mix(tint, WHITE, 0.5 * back);
  float d = depthOf(clip.w);
  light *= mix(depthLight(d), 1.0, chosen);
  tint = mix(depthTint(tint, d), tint, path == 0 ? 0.6 * (1.0 - d) : 0.0);
  float age = ageOf(na, nb);
  float there = drawn(t, age, ${num(LOOK.lock.line)});
  float tip = 0.0, early = 0.0;
  if (uBirth.y >= 0.0) {
    const vec2 ORDER[6] = ${list('vec2', PATHS.map((name) => vec(LOOK.birth.order[name])))};
    float own = uBirth.y - mix(ORDER[path].x, ORDER[path].y, h1.y + 0.5) * ${num(LOOK.birth.seconds.lines - LOOK.opening.line)};
    vec2 opened = openingLine(t, clamp(own / ${num(LOOK.opening.line)}, 0.0, 1.0));
    vec2 ends = openingLink(t, na, nb, ${num(LOOK.opening.line)});
    if (uForge > 0.5 && path < 4) {
      // A neuron blooms as its first line arrives; the others follow, one by one.
      float wait = path > 1 ? (h1.y + 0.5) * ${num(LOOK.forge.follow)} : 0.0;
      float since = min(locks(na).w, locks(nb).w + ${num(LOOK.forge.line)} - wait);
      ends = openingLine(t, smoothstep(0.0, 1.0, since / ${num(LOOK.forge.line)}));
    }
    if (ends.x < opened.x) opened = ends;
    there *= opened.x;
    light *= 1.0 + ${num(LOOK.opening.laterHead)} * opened.y;
  }
  if (uOpening >= 0.0) {
    vec2 times = aLast.zw * ${num(32767 / CLOCK)};
    vec2 opened = path == 0
      ? openingLine(t, smoothstep(0.0, 1.0, (uOpening - times.x) / max(times.y, 0.01)))
      : openingLink(t, na, nb, ${num(LOOK.opening.line)});
    there *= opened.x;
    early = path == 0 && times.y > 0.0 ? 1.0 - smoothstep(${num(LOOK.opening.firstUntil[0])}, ${num(LOOK.opening.firstUntil[1])}, times.x) : 0.0;
    light = max(light, ${num(LOOK.opening.first)} * early * (1.0 - smoothstep(${num(LOOK.opening.onwards)}, ${num(OPENING.score)}, uOpening)));
    tip = opened.y * early * ${num(LOOK.opening.head)};
    light *= 1.0 + ${num(LOOK.opening.laterHead)} * opened.y * (1.0 - early);
  }
  if (uLeaving < 0.5) there *= 1.0 + 1.5 * exp(-max(age, 0.0) / 0.06);
  float shown = there * lit(phase) * nearFade(clip.w) * mix(heldBack(t, taper.x) * heldBack(1.0 - t, taper.y), 1.0, max(max(early, chosen), min(strikes, 1.0)));
  vec3 glow = (tint * light * (1.0 - min(gold * 8.0, 0.8)) + GOLD * gold) * shown + WHITE * tip * uShine;

  float strength = smoothstep(${num(LOOK.lines.strong)}, 1.5, max(av, hot));
  float width = ${num(LOOK.lines.width)} * (1.0 + ${num(LOOK.lines.widen)} * smoothstep(0.3, 1.5, max(av, hot))) * perspective(clip.w) * depthWidth(d);
  width = mix(width, mix(${num(LOOK.focus.hairline)}, ${num(LOOK.focus.width)}, max(A.w, B.w)), uDim);
  if (max(glow.r, max(glow.g, glow.b)) < 1e-7) width = 0.0;
#ifdef FAINT
  gl_Position = clip;
  vGlow = vec4(glow * width * uScale, 0.0);
#else
  float cover;
  gl_Position = ribbon(clip, uViewProj * vec4(dp, 0.0), side, width, ${num(LOOK.lines.blur[kind === 'strong' ? 1 : 0])}, cover);
  vGlow = vec4(glow * cover, side);
#endif
#ifdef STRONG
  float quiet = mix(1.0, 0.1, uDim * (1.0 - chosen));
  vSpark = vec4(mix(tint, WHITE, 0.35) * ((path == 0 ? 0.0 : 0.35) + min(hot, 1.0)) * strength * shown * quiet * cover * ${num(LOOK.packets.light)}, t);
  vFlow = vec4(phase, h2.x + 0.5, ${num(LOOK.packets.idle)} * strength, path == 0 ? 0.0 : ${num(LOOK.lines.core)} * strength);
#endif
}`;

const CUT = `
uniform vec4 uCut; // the part of the picture (x, y, x, y) where lines wait until the pieces stand
void cut() {
  if (gl_FragCoord.x >= uCut.x && gl_FragCoord.y >= uCut.y && gl_FragCoord.x < uCut.z && gl_FragCoord.y < uCut.w) discard;
}
`;

const WEAK_FS = `
${CUT}
in vec4 vGlow;
out vec4 color;
void main() {
  cut();
  float q = max(1.0 - vGlow.w * vGlow.w, 0.0);
  color = vec4(vGlow.rgb * (q * q), 0.0);
}`;

const FAINT_FS = `
in vec4 vGlow;
out vec4 color;
void main() { color = vec4(vGlow.rgb, 0.0); }`;

const STRONG_FS = `
${CUT}
uniform vec3 uFronts, uBolted;
uniform float uTime;
in vec4 vGlow;
in vec4 vSpark;
in vec4 vFlow;
out vec4 color;
float comet(float x, float head, float tail) { return exp(-(x > 0.0 ? x / head : -x / tail)); }
void main() {
  cut();
  float q = max(1.0 - vGlow.w * vGlow.w, 0.0);
  float seed = vFlow.y, packets = 0.0;
  for (int i = 0; i < ${WAVES}; i++) {
    float at = vFlow.x - uFronts[i];
    if (uBolted[i] > 0.5 || abs(at) > ${num(LOOK.packets.spread * 1.5)}) continue;
    packets += comet(at + ${num(LOOK.packets.spread)} * (0.08 + 0.45 * seed), ${num(LOOK.packets.head)}, ${num(LOOK.packets.tail)})
      + 0.6 * comet(at + ${num(LOOK.packets.spread)} * (0.55 + 0.45 * fract(seed * 7.31)), ${num(LOOK.packets.head)}, ${num(LOOK.packets.tail)});
  }
  float flow = fract(vSpark.w - uTime * ${num(LOOK.packets.idleSpeed)} * (0.7 + 0.6 * fract(seed * 3.7)) - seed * 13.0) - 0.5;
  float idle = vFlow.z * comet(flow, 0.012, 0.09);
  float peak = max(vGlow.r, max(vGlow.g, vGlow.b));
  vec3 core = ${vec(LOOK.colour.white)} * peak * vFlow.w * pow(q, 6.0);
  color = vec4((vGlow.rgb * (1.0 + idle) + vSpark.rgb * packets) * (q * q) + core, 0.0);
}`;

const linkVs = (segments) => `
#define SEGMENTS ${segments}
${SCENE_VS}
${RIBBON}
layout(location = 0) in uvec2 aEnds;
layout(location = 1) in float aKind; // 1 between neurons of a ring, 0 between stars, 2 the same but tears in the middle, 0.3 a finer one, -1 a thread to a star that splits off
layout(location = 2) in vec2 aLife; // when it draws itself, and when it is let go
layout(location = 3) in vec3 aPull; // in the forge: seconds it travels, how far it hangs outwards, when it pulls taut, or -2: another takes its place at once, -3: one of many, with little light
uniform vec4 uStruck[${STRUCK}]; // threads that sparks hit: both ends, where on it, seconds since
uniform float uWeb; // seconds, on the clock of both
out vec4 vGlow;
void main() {
  int na = int(aEnds.x), nb = int(aEnds.y);
  vec4 A = place(na), B = place(nb), sa = state(na), sb = state(nb), ia = info(na), ib = info(nb);
  vec4 ca = changes(na), cb = changes(nb);
  float t = float(gl_VertexID >> 1) / float(SEGMENTS);
  float side = float(gl_VertexID & 1) * 2.0 - 1.0;
  vec3 d = B.xyz - A.xyz;
  bool ring = aKind > 0.5 && aKind < 1.5;
  vec3 bow = vec3(0.0);
  // Slack for a moment, then taut.
  float age = ageOf(na, nb);
  float there = drawn(t, age, ${num(LOOK.lock.link)});
  float young = uWeb - aLife.x;
  bool forged = uForge > 0.5 && !ring;
  float landed = young - aPull.x;
  float born = young / (forged ? aPull.x : ${num(LOOK.evolve.link)}), gone = (uWeb - aLife.y) / (forged ? ${num(LOOK.forge.letGo)} : ${num(LOOK.evolve.letGo)});
  float tip = 0.0;
  if (born < 1.0) {
    vec2 opened = openingLine(t, clamp(born, 0.0, 1.0));
    there *= opened.x;
    tip = opened.y;
  }
  if (forged && aPull.z == -2.0) there *= step(uWeb, aLife.y);
  else if (aKind > 1.5) {
    float open = (uWeb - aLife.y) / ${num(LOOK.forge.snap)};
    if (open > 0.0) there *= open >= 1.0 ? 0.0 : smoothstep(open - 0.06, open, abs(2.0 * t - 1.0));
  } else if (gone > 0.0) there *= 1.0 - smoothstep(0.0, 0.12, t - 1.0 + gone * 1.12);
  if (forged && aPull.y != 0.0) {
    // Over or under the others, until all pull taut.
    bow = normalize(0.5 * (A.xyz + B.xyz) - ${vec(HEART)}) * length(d) * aPull.y * (1.0 - smoothstep(0.0, ${num(LOOK.forge.taut)}, uWeb - aPull.z));
  }
  if (uBirth.x >= 0.0) {
    vec2 opened = openingLink(t, na, nb, ${num(LOOK.opening.link)});
    if (!ring) {
      float own = uBirth.x - hash3(min(aEnds.x, aEnds.y), max(aEnds.x, aEnds.y), 9u).x * ${num(LOOK.birth.seconds.links - LOOK.opening.link)};
      vec2 turn = openingLine(t, clamp(own / ${num(LOOK.opening.link)}, 0.0, 1.0));
      if (turn.x < opened.x) opened = turn;
    }
    there *= opened.x;
    tip = max(tip, opened.y);
  }
  if (uLeaving < 0.5) bow.y -= ${num(LOOK.lock.slack)} * length(d) * exp(-max(age, 0.0) / 0.03);
  vec4 clip = uViewProj * vec4(A.xyz + d * t + bow * 4.0 * t * (1.0 - t), 1.0);
  vec4 along = uViewProj * vec4(d + bow * 4.0 * (1.0 - 2.0 * t), 0.0);

  float far = depthOf(clip.w);
  if (uOpening >= 0.0) there *= openingLink(t, na, nb, ${num(LOOK.opening.link)}).x;
  float awake = sqrt(max(sa.x * sb.x, 0.0));
  float light = ring
    ? ${num(LOOK.links.ring)} * (0.5 + mix(sa.x, sb.x, t))
    : ${num(LOOK.links.base)} + ${num(LOOK.links.light)} * awake * (0.35 + 0.65 * awake);
  float phase = mix(ia.x, ib.x, t);
  float chosen = max(A.w, B.w);
  light *= mix(1.0, mix(${num(LOOK.focus.rest)}, 4.0, chosen), uDim) * (1.0 + 3.0 * kindle(phase));
  float dip = (1.0 - uHush) * (1.0 + 0.92 * min(min(sa.y, sb.y), 0.0));

  // The threads of a star that acts flash, and a spark runs along each to the star at its other end.
  float flash = 0.0, spark = 0.0, white = 0.0;
  for (int i = 0; i < ${WAVES} && !ring; i++) {
    for (int end = 0; end < 2; end++) {
      float size = end == 0 ? ca[i] : cb[i];
      float since = uAges[i] - uSlowness[i] * (end == 0 ? ia.x : ib.x);
      if (uBolted[i] > 0.5 || size < 0.02 || since < 0.0 || since > 1.2) continue;
      if (size < ${num(0.3)}) {
        since -= ${num(LOOK.links.seconds)};
        size *= 0.6;
      }
      float now = size * size * burn(since * 1.6);
      flash += now;
      white = max(white, now * mix(0.12, 0.5, calmOf(uSlowness[i])) + 0.3 * smoothstep(0.85, 1.0, size) * now);
      float at = (end == 0 ? t : 1.0 - t) - since / ${num(LOOK.links.seconds)};
      spark += size * size * (at > 0.0 ? exp(-at / 0.03) : exp(at / 0.16)) * smoothstep(-0.02, 0.02, since) * (1.0 - smoothstep(1.0, 1.3, since / ${num(LOOK.links.seconds)}));
    }
  }
  float fire = (${num(LOOK.links.flash)} * min(flash, 1.0) + ${num(LOOK.links.spark)} * min(spark, 1.0)) * uBudget * mix(1.0, 0.3, uDim * (1.0 - chosen));

  float trail = 0.0, swell = 0.0;
  if (forged) {
    // A hit runs through the whole figure: it leaves each star along all its
    // threads, but for the one it came by. Where two meet it flashes.
    float len = max(length(d), 1e-3), travel = len / ${num(FORGE.front)};
    bool both = true;
    for (int end = 0; end < 2; end++) {
      vec4 hit = end == 0 ? ca : cb, other = end == 0 ? cb : ca;
      if (hit.x > 1.6 || (other.x < 90.0 && other.x - hit.x > travel - 0.012)) {
        both = false;
        continue;
      }
      float now = hit.y * burn(hit.x * 1.6);
      float at = ((end == 0 ? t : 1.0 - t) - hit.x / travel) * len;
      float run = hit.y * (at > 0.0 ? exp(-at / 0.025) : exp(at / 0.3)) * (1.0 - smoothstep(1.1, 1.6, hit.x));
      fire += ${num(LOOK.forge.struck)} * now + ${num(LOOK.forge.front)} * run;
      white = max(white, 0.25 * now + 0.9 * run);
      swell = max(swell, 0.8 * run);
    }
    float met = 0.5 * (ca.x + cb.x - travel);
    if (both && met > 0.0) {
      float at = abs(t - 0.5 - 0.5 * (ca.x - cb.x) / travel) * len;
      float meet = min(ca.y, cb.y) * exp(-at / 0.07) * exp(-met / 0.08);
      fire += ${num(LOOK.forge.meet)} * meet;
      white = max(white, meet);
    }
    // Struck itself: light at that place, and from there to both ends.
    for (int k = 0; k < ${STRUCK}; k++) {
      vec4 one = uStruck[k];
      bool same = int(one.x) == na && int(one.y) == nb, other = int(one.x) == nb && int(one.y) == na;
      if (one.w < 0.0 || !(same || other)) continue;
      float off = abs(t - (same ? one.z : 1.0 - one.z)) * len;
      float at = off - one.w * ${num(FORGE.front)};
      float run = (at > 0.0 ? exp(-at / 0.025) : exp(at / 0.3)) * (1.0 - smoothstep(1.1, 1.6, one.w));
      float now = exp(-off / 0.09) * smoothstep(0.0, 0.04, one.w) * exp(-one.w / 0.35);
      swell = max(swell, max(2.5 * now, run));
      fire += ${num(LOOK.forge.front)} * run + ${num(LOOK.forge.meet)} * now;
      white = max(white, max(0.9 * run, now));
    }
    float loud = aPull.z == -3.0 ? 0.12 : 1.0;
    if (aPull.x > 0.09) fire += 0.5 * loud * smoothstep(0.0, 0.1, landed) * exp(-max(landed, 0.0) / 0.3);
    // On its way: a head of light and what it leaves behind.
    if (aPull.x > 0.09) trail = sqrt(loud) * exp(-max(born - t, 0.0) * len / ${num(LOOK.forge.trail)}) * (1.0 - smoothstep(1.0, 1.0 + ${num(LOOK.forge.trail)} / len, born));
  }
  float back = running(phase);
  light *= 1.0 + ${num(LOOK.forge.back)} * back;
  bool fine = aKind > 0.05 && aKind < 0.5;
  if (!ring) light *= uGlow * (fine ? mix(1.0, ${num(LOOK.forge.fine)}, smoothstep(0.0, 2.5, young)) : 1.0);
  if (fine) fire *= 0.6;

  vec3 tint = starRamp(ring ? 0.55 : mix(ia.y, ib.y, t));
  float thin = 1.0;
  if (forged) {
    light *= 1.0 + ${num(LOOK.forge.near)} * closeUp(far);
    // Just laid it is hot, then cools to teal, then takes the colour of its stars.
    float cool = aPull.x > 0.09 && aPull.z != -3.0 && landed > 0.0 ? exp(-landed / 1.8) : 0.0;
    tint = mix(tint, TEAL, 0.8 * cool);
    light *= 1.0 + 1.2 * cool;
    // The more it is stretched the thinner, most of all before it tears.
    if (aKind > 1.5) thin = mix(1.0, 0.6, smoothstep(1.5, 5.0, length(d))) * mix(1.0, 0.45, smoothstep(-2.2, -0.1, uWeb - aLife.y));
    light *= sqrt(thin);
  }
  tint = mix(tint, WHITE, 0.5 * back);
  vec3 fireTint = mix(tint, WHITE, min(white + 0.08, 0.7) * uBudget);
  if (!ring) {
    float crowd = mix(crowdOf(ia), crowdOf(ib), t);
    light *= mix(depthLight(far) * shared(crowd, awake), 1.0, chosen * uDim);
    fire *= mix(1.0, 0.55, far);
    tint = mix(depthTint(tint, far), tint, min(crowd * 2.0, 1.0));
  }
  vec3 glow = tint * light * dip + fireTint * fire + mix(tint, WHITE, 0.5) * tip * 0.6 + mix(tint, WHITE, 0.75) * ${num(LOOK.forge.head)} * (trail * trail + 0.8 * tip * step(0.001, trail));
  if (uLeaving < 0.5) glow *= 1.0 + 3.0 * exp(-max(age, 0.0) / 0.05);
  if (aKind < 0.0) {
    // Stretches, then snaps in the middle.
    float parted = locks(nb).y;
    there = parted > 0.0 && parted < 0.34 ? smoothstep((parted - 0.22) / 0.12 - 0.1, (parted - 0.22) / 0.12 + 0.05, abs(2.0 * t - 1.0)) : 0.0;
    glow = mix(tint, WHITE, 0.4) * 0.9;
  }
  glow *= there * lit(phase) * (forged ? 1.0 : min(sa.w, sb.w)) * nearFade(clip.w);
  float cover;
  float width = ${num(LOOK.links.width)} * perspective(clip.w) * (1.0 + 0.25 * min(fire, 1.0)) * (ring ? 1.0 : depthWidth(far));
  if (fine) width *= 0.75;
  width *= (1.0 + swell) * thin * (forged ? 1.0 + 0.5 * closeUp(far) : 1.0);
  width = mix(width, mix(${num(LOOK.focus.hairline)}, ${num(LOOK.focus.width)}, chosen), uDim);
  if (max(glow.r, max(glow.g, glow.b)) < 1e-6) width = 0.0;
  gl_Position = ribbon(clip, along, side, width, ${num(LOOK.lines.blur[1])}, cover);
  vGlow = vec4(glow * cover, side);
}`;

/** One hop of a bolt, or one line onwards: straight, or bent once like the line it follows. */
const BOLT_VS = `
${SCENE_VS}
${RIBBON}
uniform float uAge; // seconds since the move
layout(location = 0) in uvec2 aEnds;
layout(location = 1) in vec4 aTimes; // when its leader sets out, how long it needs, the two return strokes
layout(location = 2) in vec4 aLook; // light of the leader and of both strokes; 0 for a link, else its path, negative like its value
out vec4 vLine; // along, across, length, how far the leader has come
out vec4 vTint; // hue, all light
out vec3 vPower; // of the thread, the return stroke, the head
float stroke(float x, float seed) {
  return x < 0.0 ? 0.0 : smoothstep(0.0, 0.007, x) * exp(-max(x - 0.012, 0.0) / 0.03) * (0.82 + 0.18 * sin(x * 380.0 + seed * 40.0));
}
void main() {
  int na = int(aEnds.x), nb = int(aEnds.y);
  vec4 A = place(na), B = place(nb), ia = info(na), ib = info(nb);
  float t = float(gl_VertexID >> 1) * 0.5, side = float(gl_VertexID & 1) * 2.0 - 1.0;
  vec3 middle = (A.xyz + B.xyz) * 0.5;
  if (abs(aLook.w) > 4.5) {
    const vec3 MIDDLE = ${vec(LOBE.middle)}, ACROSS = ${vec(ACROSS)}, ALONG = ${vec(ALONG)}, TRUNK = ${vec(LOOK.paths.direct.trunk)};
    float mirror = dot(A.xyz - MIDDLE, ACROSS) < 0.0 ? -1.0 : 1.0;
    middle = mix(middle, vec3(TRUNK.x, MIDDLE.yz + TRUNK.y * ALONG.yz + mirror * TRUNK.z * ACROSS.yz), ${num(LOOK.paths.direct.pull)});
  }
  vec3 p = t < 0.25 ? A.xyz : t < 0.75 ? middle : B.xyz;
  vec3 dp = t < 0.25 ? middle - A.xyz : t < 0.75 ? B.xyz - A.xyz : B.xyz - middle;
  vec4 clip = uViewProj * vec4(p, 1.0);

  float since = uAge - aTimes.x;
  float back = aLook.y * stroke(uAge - aTimes.z, ia.w) + aLook.z * stroke(uAge - aTimes.w, ib.w);
  float thread = aLook.x * (uAge < aTimes.z ? 1.0 : exp(-(uAge - aTimes.z) / ${num(LOOK.bolts.glow)}));
  float head = aLook.x * exp(-max(since - aTimes.y, 0.0) / 0.03);

  float phase = mix(ia.x, ib.x, t), far = depthOf(clip.w);
  vec3 tint = abs(aLook.w) < 0.5 ? ramp(mix(ia.y, ib.y, t)) : aLook.w < 0.0 ? VIOLET : ramp(phase * 0.85 + (ia.y - 0.4) * 0.45);
  float chosen = max(A.w, B.w);
  float shown = lit(phase) * nearFade(clip.w) * min(state(na).w, state(nb).w) * step(0.0, min(locks(na).w, locks(nb).w)) * mix(1.0, 0.3, uDim * (1.0 - chosen)) * mix(1.15, 0.6, far);
  float width = ${num(LOOK.bolts.width)} * perspective(clip.w) * depthWidth(far) * (1.0 + 0.5 * min(back, 1.0));
  if (since <= 0.0 || (thread + back) * shown < 2e-3) width = 0.0;
  float cover;
  gl_Position = ribbon(clip, uViewProj * vec4(dp, 0.0), side, width, ${num(LOOK.lines.blur[1])}, cover);
  vLine = vec4(t, side, distance(A.xyz, B.xyz), since / aTimes.y);
  vTint = vec4(tint, shown * cover);
  vPower = vec3(thread, back, head);
}`;

const BOLT_FS = `
in vec4 vLine;
in vec4 vTint;
in vec3 vPower;
out vec4 color;
${COLOURS}
void main() {
  float q = max(1.0 - vLine.y * vLine.y, 0.0);
  float ahead = (vLine.x - vLine.w) * vLine.z; // of the leader, in scene units
  float there = 1.0 - smoothstep(0.0, 0.03, ahead);
  float tip = there * exp(-max(-ahead, 0.0) / ${num(LOOK.bolts.tail)}) * vPower.z;
  vec3 light = vTint.rgb * (${num(LOOK.bolts.leader)} * vPower.x * there + ${num(LOOK.bolts.back)} * vPower.y + ${num(LOOK.bolts.head * 0.4)} * tip);
  light += WHITE * (${num(LOOK.bolts.head * 0.6)} * tip + ${num(LOOK.bolts.back * 0.5)} * vPower.y * q * q);
  color = vec4(light * (q * q * vTint.a), 0.0);
}`;

const NODE = LOOK.nodes;
const FALLOFF = 2.6; // where the core of a star has faded, in core radii

// No flat varyings: they are slow on Metal, and all corners carry the same numbers anyway.
/** `halo`: only the wide soft light around squares, stars and products, which hides nothing and so goes under the lines. */
const nodeVs = (halo) => `
${halo ? '#define HALO' : ''}
${SCENE_VS}
out vec2 vAt; // pixels from the middle
out vec4 vShape; // core radius, quad radius, how blurred, activity
out vec4 vLight; // tint, strength
out vec4 vExtra; // flash, kind, value, seed
const vec2 RADIUS[6] = ${list('vec2', KINDS.map((k) => vec(NODE[k])))};
void main() {
  vec4 P = place(gl_InstanceID), S = state(gl_InstanceID), I = info(gl_InstanceID);
  float thrown = changes(gl_InstanceID).w;
  int kind = int(I.z + 0.5);
  vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0 - 1.0;
  vec4 clip = uViewProj * vec4(P.xyz, 1.0);
  float w = max(clip.w, 0.05);
  float awake = clamp(abs(S.x), 0.0, 1.2);
  float flash = kind == ${STAR} ? S.y * mix(1.0, sqrt(uBudget), step(0.0, S.y)) : S.y;

  float size = RADIUS[kind].x + RADIUS[kind].y * pow(awake, 0.6);
  size *= 1.0 + ${num(NODE.swell)} * (kind >= ${NEURON1} ? 0.4 : 1.0) * max(flash, 0.0) + 0.35 * min(flash, 0.0);
  size *= 1.0 + 0.7 * locks(gl_InstanceID).z;
  if (kind == ${SUN}) size *= 1.0 + ${num(LOOK.score.pulse)} * thrown;
  float own = size * uPx * uBody / w;
  if (kind == ${STAR} || kind == ${PRODUCT}) {
    own *= mix(1.0, mix(0.6, 1.0 + 0.7 * P.w, max(P.w, S.z)), uDim) * depthWidth(depthOf(w));
    float knee = ${num(NODE.knee)} * uScale;
    own = own < knee ? own : knee * (1.0 + 0.5 * log(own / knee));
  }
  float blur = min(defocus(w), ${num(NODE.blur)} * uScale);
  float core = max(sqrt(own * own + blur * blur), 0.8);
  float energy = pow(min(1.0, own * own / (core * core)), 0.8);
#ifdef HALO
  float reach = max(min(core * ${num(NODE.halo)}, ${num(NODE.maxPixels)} * uScale), core * 1.5) + 1.0;
#else
  float reach = core * (kind == ${SUN} ? ${num(NODE.scoreHalo)} : kind >= ${NEURON1} ? ${num(NODE.halo)} : mix(${num(FALLOFF)}, 1.15, smoothstep(0.55, 0.97, blur / core))) + 1.0;
#endif

  float light = lit(I.x) * S.w * energy * smoothstep(0.12, 0.7, clip.w);
  if (w > ${num(LOOK.lines.afar)}) light *= pow(${num(LOOK.lines.afar)} / w, 0.4);
  light *= mix(1.0, mix(mix(${num(LOOK.focus.restNodes)}, ${num(LOOK.focus.neighbours)}, S.z), kind >= ${NEURON1} ? 2.0 : ${num(LOOK.focus.star)}, P.w), uDim);
  light *= (1.0 + ${num(NODE.dark)} * min(flash, 0.0)) * (1.0 - uHush * (1.0 - min(abs(flash) * 2.0, 1.0)) * float(kind != ${SUN}));
  flash = max(flash, 0.0);
  light *= 1.0 + 1.6 * kindle(I.x);
  bool star = kind == ${STAR} || kind == ${PRODUCT};
  if (kind == ${STAR}) light *= uGlow;
  if (star) light *= mix(depthLight(depthOf(w)), 1.0, max(P.w, S.z) * uDim);
  if (uOpening >= 0.0 || uBirth.x >= 0.0) light *= smoothstep(0.0, 0.06, locks(gl_InstanceID).w);
  light *= 1.0 + 0.09 * sin(uTime * (0.5 + 0.7 * I.w) + I.w * 40.0);
  if (kind == ${SQUARE}) reach = 0.0; // only the place its lines leave from
#ifdef HALO
  light *= shared(crowdOf(I), awake);
  if (light * (awake + flash) < 1e-5) reach = 0.0;
#else
  if (light <= 0.0) reach = 0.0;
#endif

  float tone = kind == ${SQUARE} ? 0.1 : kind <= ${PRODUCT} ? I.y : kind == ${NEURON1} ? 0.5 : 0.68;
  clip.xy += corner * reach * 2.0 / uSize * clip.w;
  gl_Position = clip;
  vAt = corner * reach;
  vShape = vec4(core, reach, blur / core, awake);
  vLight = vec4(star ? depthTint(starRamp(tone), depthOf(w)) : ramp(tone), light);
  vLight.rgb = mix(vLight.rgb, WHITE, uForge * 0.85 * min(flash, 1.0)); // struck
  vExtra = vec4(flash, float(kind), S.x, I.w);
}`;

const HALO_FS = `
in vec2 vAt;
in vec4 vShape;
in vec4 vLight;
in vec4 vExtra;
out vec4 color;
${COLOURS}
void main() {
  float square = dot(vAt, vAt);
  float window = max(1.0 - square / (vShape.y * vShape.y), 0.0);
  float halo = window * window / (1.0 + 0.8 * square / (vShape.x * vShape.x));
  color = vec4(vLight.rgb * ((${num(NODE.glow)} * vShape.w + ${num(NODE.flashGlow)} * vExtra.x) * halo * vLight.a), 0.0);
}`;

const NODE_FS = `
uniform float uBody;
uniform float uTime;
in vec2 vAt;
in vec4 vShape;
in vec4 vLight;
in vec4 vExtra;
out vec4 color;
${COLOURS}
${NOISE}
float noise(vec3 p) {
  vec3 cell = floor(p), f = p - cell;
  f = f * f * (3.0 - 2.0 * f);
  uvec3 c = uvec3(ivec3(cell) + 65536);
  vec4 near = vec4(hash3(c.x, c.y, c.z).x, hash3(c.x + 1u, c.y, c.z).x, hash3(c.x, c.y + 1u, c.z).x, hash3(c.x + 1u, c.y + 1u, c.z).x);
  c.z += 1u;
  vec4 far = vec4(hash3(c.x, c.y, c.z).x, hash3(c.x + 1u, c.y, c.z).x, hash3(c.x, c.y + 1u, c.z).x, hash3(c.x + 1u, c.y + 1u, c.z).x);
  vec4 v = mix(near, far, f.z);
  vec2 u = mix(v.xz, v.yw, f.x);
  return mix(u.x, u.y, f.y);
}

vec3 sun(float r, float q, float window) {
  float value = vExtra.z, power = 0.45 + 1.1 * vShape.w;
  vec3 tint = mix(COLD, WHITE, smoothstep(-0.12, 0.12, value));
  float soft = clamp(vShape.z * 0.7 + 1.0 / vShape.x, 0.02, 0.9);
  float disc = 1.0 - smoothstep(1.0 - soft, 1.0 + soft, q);
  float z = sqrt(max(1.0 - q * q, 0.0));
  vec2 dir = vAt / max(r, 1e-3);
  float grain = 0.0;
  if (q < 1.0 + soft) grain = 0.6 * noise(vec3(vAt / vShape.x * 3.2, uTime * 0.25)) + 0.4 * noise(vec3(vAt / vShape.x * 7.5, uTime * 0.45 + 31.0));
  float rays = 0.0;
  if (q > 1.0 - soft && q < 4.5) {
    rays = 0.45 * noise(vec3(dir * 4.7, q * 0.35 - uTime * 0.22)) + 0.55 * noise(vec3(dir * 15.0, q * 0.3 - uTime * 0.31 + 57.0));
    rays = smoothstep(0.54, 0.9, rays) * (1.0 - smoothstep(3.0, 4.5, q));
  }
  float surface = disc * (0.5 + 0.5 * z) * (0.6 + 0.8 * grain) * ${num(LOOK.score.surface)};
  float beyond = max(q - 1.0, 0.0);
  float corona = (1.0 - disc) * (0.45 * exp(-beyond * 7.0) + rays * exp(-beyond * 1.7)) * ${num(LOOK.score.corona)};
  float halo = ${num(LOOK.score.halo)} / (1.0 + 0.4 * q * q);
  vec3 light = (tint * surface + mix(tint, CYAN, 0.5) * (corona + halo)) * power;
  light += WHITE * surface * z * 0.35 * power;
  light += tint * vExtra.x * ${num(LOOK.score.flare)} * (surface + 3.0 * corona + 0.12 * exp(-0.8 * q));
  return light * window;
}

void main() {
  float r = length(vAt), q = r / vShape.x;
  float window = max(1.0 - (r * r) / (vShape.y * vShape.y), 0.0);
  window *= window;
  int kind = int(vExtra.y + 0.5);
  float awake = vShape.w, flash = vExtra.x;
  vec3 tint = vLight.rgb, light;
  if (kind == ${SUN}) {
    light = sun(r, q, window);
  } else if (kind >= ${NEURON1}) {
    // A glass bead with a light inside, lit from above.
    float soft = clamp(vShape.z * 0.7 + 1.0 / vShape.x, 0.02, 0.95);
    float disc = 1.0 - smoothstep(1.0 - soft, 1.0 + soft, q);
    float z = sqrt(max(1.0 - q * q, 0.0));
    vec3 n = vec3(vAt / vShape.x, z);
    // Outside a bead of a pixel or two this would run away; larger ones stay as they are.
    float above = clamp(dot(n, vec3(-0.2747, 0.8242, 0.4952)), 0.0, mix(1.0, 3.0, smoothstep(0.4, 1.0, uBody) * smoothstep(1.5, 3.0, vShape.x)));
    float rim = (1.0 - z) * (1.0 - z);
    float bead = rim * (0.3 + 0.9 * awake) + 0.05 + 0.12 * above + awake * (0.25 + 0.6 * z);
    light = tint * bead * disc;
    light += mix(tint, WHITE, 0.6) * disc * (0.5 * pow(above, 38.0) + 2.6 * awake * awake * exp(-q * q * 5.0));
    light += tint * window * (0.015 + ${num(NODE.glow)} * 1.6 * awake) / (1.0 + 0.7 * q * q);
    light += mix(tint, WHITE, 0.55) * flash * (disc * (1.2 * z + rim) * 1.1 + 0.2 * window / (1.0 + q * q));
  } else {
    // Sharp: a point with a soft skirt. Out of focus: a disc of light.
    float point = 0.5 * exp(-1.5 * q * q) + 0.9 * exp(-9.0 * q * q);
    float disc = (1.0 - smoothstep(0.82, 1.12, q)) * (0.62 + 0.38 * q * q);
    float core = mix(point, disc, smoothstep(0.55, 0.97, vShape.z));
    float strength = ${num(NODE.asleep)} + ${num(NODE.core)} * pow(awake, 1.5);
    if (kind == ${SQUARE}) strength = 0.22 * awake;
    light = mix(tint, WHITE, min(0.85, 1.1 * core * sqrt(min(awake, 1.0)))) * core * strength;
    if (kind != ${SQUARE}) light += mix(tint, WHITE, (0.3 + 0.45 * smoothstep(0.55, 0.76, flash)) * exp(-4.0 * q * q)) * flash * ${num(NODE.flash)} * core * (0.35 + 0.65 * exp(-3.0 * q * q));
  }
  color = vec4(light * vLight.a, 0.0);
}`;

const DUST_VS = `
${SCENE_VS}
out vec2 vAt;
out vec4 vLight; // colour, how blurred
void main() {
  vec3 h = hash3(uint(gl_InstanceID), 17u, 7u), g = hash3(uint(gl_InstanceID), 29u, 11u);
  vec3 u = fract(h + (g - vec3(0.5, 0.42, 0.5)) * uTime * 0.0045);
  vec3 p = ${vec(LOBE.middle)} + (u - 0.5) * ${vec(LOOK.dust.box)};
  p += 0.12 * sin(uTime * (0.1 + 0.12 * g) + h.zxy * 40.0);
  vec3 edge = smoothstep(0.0, 0.12, u) * (1.0 - smoothstep(0.88, 1.0, u));
  vec4 clip = uViewProj * vec4(p, 1.0);
  if (uOpening >= 0.0) edge.x *= smoothstep(${num(LOOK.opening.dark[0])}, ${num(LOOK.opening.dark[1])}, uOpening);
  float w = max(clip.w, 0.05);
  float own = ${num(LOOK.dust.radius)} * (0.5 + g.y) * uPx / w;
  float blur = min(defocus(w), ${num(LOOK.dust.blur)} * uScale);
  float core = max(sqrt(own * own + blur * blur), 0.8);
  float energy = pow(own * own / (core * core), 0.75);
  float twinkle = 0.65 + 0.35 * sin(uTime * (0.2 + 0.5 * h.y) + g.z * 40.0);
  float light = ${num(LOOK.dust.light)} * edge.x * edge.y * edge.z * (0.35 + 0.9 * u.y) * twinkle * energy * smoothstep(0.5, 2.0, clip.w) * uRoom;
  vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0 - 1.0;
  float reach = core * 1.6 + 1.0;
  clip.xy += corner * reach * 2.0 / uSize * clip.w;
  gl_Position = clip;
  vAt = corner * reach / core;
  vLight = vec4(mix(CYAN, WHITE, 0.45 + 0.3 * g.x) * light, blur / core);
}`;

const DUST_FS = `
in vec2 vAt;
in vec4 vLight;
out vec4 color;
void main() {
  float q = length(vAt);
  float disc = 1.0 - smoothstep(0.75, 1.15, q);
  color = vec4(vLight.rgb * mix(exp(-1.6 * q * q) * (1.0 - smoothstep(1.2, 1.6, q)), disc, vLight.a), 0.0);
}`;

const ROOM_FS = `
uniform sampler2D uHaze;
uniform float uActivity, uTime, uRoom;
uniform vec2 uTan;
uniform vec3 uEye, uRight, uUp, uForward;
in vec2 vUv;
out vec4 color;
${COLOURS}
void main() {
  vec2 n = vUv * 2.0 - 1.0;
  vec3 dir = normalize(uForward + uRight * n.x * uTan.x + uUp * n.y * uTan.y);
  vec3 lamp = normalize(${vec(LOOK.room.lamp)} - uEye);
  float haze = sin(dir.x * 3.3 + 1.9 * sin(dir.y * 2.7 + uTime * 0.013) + 1.0) * sin(dir.z * 2.9 + 1.6 * sin(dir.x * 2.1 - uTime * 0.011));
  vec3 light = ${vec(LOOK.room.base)} * (1.0 + 0.35 * dir.y);
  light += ${vec(LOOK.room.light)} * exp((dot(dir, lamp) - 1.0) * 2.4) * (1.0 + 0.22 * haze);

  // A floor that only shows where the lamp's pool and the network's own light fall on it.
  float drop = uEye.y - ${num(BOARD.centre[1] - LOOK.room.floor)};
  if (drop > 0.0 && dir.y < -1e-3) {
    float far = drop / -dir.y;
    vec3 p = uEye + dir * far;
    vec2 a = (p.xz - ${vec([LOBE.middle[0], LOBE.middle[2]])}) / ${vec(LOOK.room.spots[0])};
    vec2 b = (p.xz - ${vec([LOBE.middle[0], LOBE.middle[2]])}) / ${vec(LOOK.room.spots[1])};
    float fade = exp(-far * 0.035) * smoothstep(0.0, 0.12, -dir.y);
    light += ${vec(LOOK.room.light)} * ${num(LOOK.room.pool)} * exp(-dot(a, a)) * fade;
    light += mix(TEAL, BLUE, 0.45) * ${num(LOOK.room.reflection)} * uActivity * exp(-dot(b, b)) * fade;
  }
  light = light * uRoom + texture(uHaze, vUv).rgb;
  color = vec4(light, 1.0);
}`;

const COPY_FS = `
uniform sampler2D uSource;
uniform float uGain;
uniform ivec2 uShift;
out vec4 color;
void main() { color = vec4(texelFetch(uSource, ivec2(gl_FragCoord.xy) + uShift, 0).rgb * uGain, 1.0); }`;

const downFs = (rich) => `
uniform sampler2D uSource;
uniform vec2 uTexel;
uniform float uFirst;
in vec2 vUv;
out vec4 color;
vec4 tap(float x, float y) {
  vec3 c = clamp(texture(uSource, vUv + vec2(x, y) * uTexel).rgb, 0.0, 200.0);
  // On the way out of the sharp picture single bright pixels count less, or they flicker.
  float weight = 1.0 / (1.0 + uFirst * 0.2 * max(c.r, max(c.g, c.b)));
  return vec4(c, 1.0) * weight;
}
void main() {
${
  rich
    ? `
  vec4 c = 0.125 * (tap(0.0, 0.0) + tap(-1.0, -1.0) + tap(1.0, -1.0) + tap(-1.0, 1.0) + tap(1.0, 1.0));
  c += 0.0625 * (tap(-2.0, 0.0) + tap(2.0, 0.0) + tap(0.0, -2.0) + tap(0.0, 2.0));
  c += 0.03125 * (tap(-2.0, -2.0) + tap(2.0, -2.0) + tap(-2.0, 2.0) + tap(2.0, 2.0));`
    : `
  vec4 c = 0.5 * tap(0.0, 0.0) + 0.125 * (tap(-1.0, -1.0) + tap(1.0, -1.0) + tap(-1.0, 1.0) + tap(1.0, 1.0));`
}
  color = vec4(c.rgb / c.a, 1.0);
}`;

const UP_FS = `
uniform sampler2D uSource;
uniform vec2 uTexel;
uniform float uGain;
in vec2 vUv;
out vec4 color;
vec3 tap(float x, float y) { return texture(uSource, vUv + vec2(x, y) * uTexel).rgb; }
void main() {
  vec3 c = tap(-1.0, 0.0) + tap(1.0, 0.0) + tap(0.0, -1.0) + tap(0.0, 1.0);
  c += 2.0 * (tap(-0.5, -0.5) + tap(0.5, -0.5) + tap(-0.5, 0.5) + tap(0.5, 0.5));
  color = vec4(c * uGain / 12.0, 1.0);
}`;

const GRADE = LOOK.grade;
const gradeFs = (fringe) => `
uniform sampler2D uScene, uBloom;
uniform float uExposure, uBloomGain, uAspect;
uniform uint uSeed;
in vec2 vUv;
out vec4 color;
${NOISE}
void main() {
  vec2 c = vUv - 0.5;
  vec3 light = texelFetch(uScene, ivec2(gl_FragCoord.xy), 0).rgb;
${
  fringe
    ? `
  vec2 shift = c * dot(c, c) * ${num(2 * fringe)};
  light.r = texture(uScene, vUv + shift).r;
  light.b = texture(uScene, vUv - shift).b;`
    : ''
}
  light = max(light + texture(uBloom, vUv).rgb * uBloomGain, 0.0) * uExposure;
  vec2 oval = c * vec2(mix(1.0, uAspect, 0.35), 1.0);
  light *= 1.0 - ${num(GRADE.vignette)} * smoothstep(0.08, 0.6, dot(oval, oval));

  // The curve bends the strongest channel and keeps the ratios, so teal stays
  // teal; only light far beyond the range turns white.
  float peak = max(max(light.r, light.g), max(light.b, 1e-6));
  vec3 hue = mix(light / peak, vec3(1.0), ${num(GRADE.whiten)} * smoothstep(${num(GRADE.whiteFrom)}, ${num(GRADE.whiteAt)}, peak));
  vec3 shown = hue * (1.0 - exp(-pow(peak, ${num(GRADE.toe)})));
  shown = mix(shown * 12.92, 1.055 * pow(max(shown, 1e-6), vec3(1.0 / 2.4)) - 0.055, step(0.0031308, shown));

  uvec2 at = uvec2(gl_FragCoord.xy);
  vec3 a = hash3(at.x, at.y, uSeed), b = hash3(at.x, at.y, uSeed + 7919u);
  float grey = dot(shown, vec3(0.3, 0.6, 0.1));
  shown += (a.x - b.x) * ${num(GRADE.grain)} * (0.45 + 0.55 * (1.0 - grey));
  shown += (a - b.yzx) / 255.0;
  color = vec4(shown, 1.0);
}`;

// ---- One network in the scene ----

/**
 * A network with its places, its signal and its buffers. While one net turns
 * into another there are two: the leaving one glides to the places of the new
 * one and fades, the new one starts from the places of the old one.
 */
class Layer {
  constructor(gl) {
    this.gl = gl;
    this.strong = this.lineBuffer();
    this.weak = this.lineBuffer();
    this.faint = this.lineBuffer();
    this.web = this.webBuffer();
    this.forgeWeb = this.webBuffer();
    this.forgeSteps = null; // whose threads that holds
    this.bolts = Array.from({ length: MOVES }, () =>
      this.attributes(BOLT, () => {
        gl.enableVertexAttribArray(1);
        gl.vertexAttribPointer(1, 4, gl.FLOAT, false, BOLT, 4);
        gl.enableVertexAttribArray(2);
        gl.vertexAttribPointer(2, 4, gl.FLOAT, false, BOLT, 20);
        gl.vertexAttribDivisor(2, 1);
      }),
    );
    this.ready = null; // the links of the net it holds, laid out and not used yet
    this.nodeTexture = null;
    this.infoTexture = null;
    this.rows = 0;
  }

  webBuffer() {
    const { gl } = this;
    return this.attributes(STRAND, () => {
      gl.enableVertexAttribArray(1);
      gl.vertexAttribPointer(1, 1, gl.FLOAT, false, STRAND, 4);
      gl.enableVertexAttribArray(2);
      gl.vertexAttribPointer(2, 2, gl.FLOAT, false, STRAND, 8);
      gl.vertexAttribDivisor(2, 1);
      gl.enableVertexAttribArray(3);
      gl.vertexAttribPointer(3, 3, gl.FLOAT, false, STRAND, 16);
      gl.vertexAttribDivisor(3, 1);
    });
  }

  lineBuffer() {
    const { gl } = this;
    return this.attributes(2 * RECORD, () => {
      gl.enableVertexAttribArray(1);
      gl.vertexAttribPointer(1, 4, gl.SHORT, true, 2 * RECORD, 4);
      gl.enableVertexAttribArray(2);
      gl.vertexAttribPointer(2, 4, gl.SHORT, true, 2 * RECORD, 12);
      gl.vertexAttribDivisor(2, 1);
    });
  }

  /** An instance buffer that starts with the two node ids. */
  attributes(stride, more) {
    const { gl } = this;
    const vao = gl.createVertexArray();
    const buffer = gl.createBuffer();
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribIPointer(0, 2, gl.UNSIGNED_SHORT, stride, 0);
    more();
    gl.vertexAttribDivisor(0, 1);
    gl.vertexAttribDivisor(1, 1);
    gl.bindVertexArray(null);
    return { vao, buffer, count: 0 };
  }

  load(shape, layout, links) {
    const { hidden, deep } = shape;
    this.shape = shape;
    this.hidden = hidden;
    this.deep = Boolean(deep);
    this.id = nodeIds(shape);
    const { blocks, count: edges } = edgeBlocks(shape);
    this.blocks = PATHS.map((name) => blocks[name]).filter((b) => b.size);
    this.paths = PATHS.map((_, i) => i).filter((i) => blocks[PATHS[i]].size);
    this.edges = edges;
    this.ends = edgeEnds(shape);
    this.density = Math.sqrt(LOOK.lines.referenceEdges / edges);

    const { position, phase, hue } = placeNodes(shape, layout);
    const { count } = this.id;
    this.count = count;
    this.phase = phase; // stars get their own ones in `loadBody`
    this.home = position;
    this.goal = position;
    this.origin = position;
    this.lock = new Float32Array(count); // as in LOOK.lock
    this.split = new Float32Array(count); // when it sets off
    this.over = new Float32Array(count);
    this.parent = new Int16Array(count).fill(-1); // the star it splits off from or is swallowed by
    this.other = null; // the arriving net, while this one leaves
    this.lone = new Uint8Array(count); // nothing like it in the other net
    this.liftFrom = new Float32Array(64); // height of the pieces the input leaves from
    this.liftTo = new Float32Array(64);
    this.liftStart = -1e9;
    this.before = new Float32Array(count); // the value it brings along from the other net
    this.way = new Float32Array(count); // of a star through its half, from the board's side
    this.glided = new Float32Array(3 * count);
    this.placed = new Float32Array(3 * count); // without the drift

    this.kind = new Uint8Array(count);
    this.seed = new Float32Array(3 * count);
    this.delay = new Float32Array(count);
    const { star, product, ring1, ring2, score } = this.id;
    for (let n = 0; n < count; n++) {
      const kind = n < star ? 0 : n < product ? 1 : n < ring1 ? 2 : n < ring2 ? 3 : n < score ? 4 : 5;
      this.kind[n] = kind;
      // Both halves, and the same star in another net, move alike.
      const index = kind === STAR ? (n - star) % hidden : kind === PRODUCT ? (n - product) % (hidden / 2) : n;
      for (let k = 0; k < 3; k++) this.seed[3 * n + k] = 2 * Math.PI * hash(index, 10 * kind + k);
      if (kind === STAR || kind === PRODUCT) this.delay[n] = hash(index, 77);
    }

    this.from = new Float32Array(count); // before the oldest wave
    this.shown = new Float32Array(count);
    this.focusFrom = new Float32Array(2 * count); // the chosen node, what belongs to it
    this.focusTo = new Float32Array(2 * count);
    this.edgeStart = new Float32Array(edges); // the value before, at both ends
    this.edgeEnd = new Float32Array(edges);
    this.edgeSize = new Float32Array(edges); // the largest value a connection has or had
    this.group = new Uint8Array(edges);
    // Oldest first. In the beginning all of them are long gone and left nothing.
    this.waves = Array.from({ length: WAVES }, () => ({
      start: -1e9,
      travel: 1,
      nodes: new Float32Array(count),
      changes: new Float32Array(count),
      spread: new Float32Array(PATHS.length),
      bolted: false,
      edges: new Float32Array(edges),
    }));
    this.fronts = new Float32Array(WAVES);
    this.ages = new Float32Array(WAVES);
    this.slowness = new Float32Array(WAVES);
    this.bolted = new Float32Array(WAVES);
    this.spreads = new Float32Array(3 * PATHS.length);
    this.signals = 0;
    this.evolveStart = -1e9; // of the way to the next state of the same net
    this.evolveSeconds = 1;
    this.blending = false; // values go straight to those of the last wave, all at once
    this.pace = new Float32Array(count); // how fast a star already is as it sets out
    this.role = 0; // 1 arriving, -1 leaving, 0 simply there
    this.glideStart = 0;
    this.glide = 0;
    this.starts = null; // of the drawing of each connection in the opening, and how long it takes
    this.lengths = null;
    this.litAt = new Float32Array(count);
    this.turns = null; // of each node as the network is born, 0..1 within its kind
    this.turnsBy = null;
    this.born = [-1, -1]; // for the shaders: links, lines
    this.forgeSteps = null;
    this.birthLeft = null; // how much of this net was there when it began to leave
    this.live = 0;
    this.chosenLight = 1;
    this.activity = 0;

    const records = new ArrayBuffer(2 * RECORD * edges);
    this.bytes = new Uint8Array(records);
    this.words = new Uint16Array(records);
    this.shorts = new Int16Array(records);
    this.dirty = true;

    this.loadWeb(links);
    this.loadBody();
    this.loadTextures(hue);
  }

  /** Where each star jumps, when a signal reaches it, and who is linked with it. */
  linkUp() {
    const { count, home, id, neighbours, phase, delay } = this;
    const { phases } = LOOK.react;
    for (let n = id.star; n < id.product; n++) {
      // Its place in its half, from the board's side to the far one.
      this.way[n] = clamp01(0.5 + (0.5 * (home[3 * n] - LOBE.middle[0])) / LOBE.radius[0]);
      // No two stars at quite the same moment.
      phase[n] = PHASE.star + phases * (this.way[n] - 0.4 + 0.2 * delay[n]);
    }

    // Who is linked with whom, all in one row.
    const degree = new Uint32Array(count + 1);
    for (const n of neighbours) degree[n + 1]++;
    for (let n = 0; n < count; n++) degree[n + 1] += degree[n];
    const next = degree.slice();
    this.firstLink = degree;
    this.linked = new Uint16Array(neighbours.length);
    for (let i = 0; i < neighbours.length; i += 2) {
      this.linked[next[neighbours[i]]++] = neighbours[i + 1];
      this.linked[next[neighbours[i + 1]]++] = neighbours[i];
    }

    // A star jumps away from those it is linked with.
    this.away = new Float32Array(3 * count);
    for (let n = id.star; n < id.product; n++) {
      const d = [0, 0, 0];
      for (let l = degree[n]; l < degree[n + 1]; l++) for (let k = 0; k < 3; k++) d[k] += home[3 * n + k] - home[3 * this.linked[l] + k];
      const size = Math.hypot(...d);
      if (size > 0) for (let k = 0; k < 3; k++) this.away[3 * n + k] = d[k] / size;
    }
  }

  loadBody() {
    const { count } = this;
    const { actors, answers } = LOOK.react;
    this.linkUp();
    this.flash = new Float32Array(count); // sums over the last moves, for one image
    this.jump = new Float32Array(count);
    this.hush = 0;
    this.hushLeft = 0; // when a wave is cut short
    this.hushStart = 0;
    this.budget = 1;
    const most = actors[1] * (1 + answers) + 200;
    for (const lines of this.bolts) lines.count = 0;
    this.moves = Array.from({ length: MOVES }, (_, i) => ({
      bolts: this.bolts[i],
      flares: null, // of a move that strikes: [node, seconds, size, ...]
      start: -1e9,
      slowness: 1,
      hush: 0,
      acting: 0, // so many of `nodes` act
      nodes: new Uint16Array(most),
      changes: new Float32Array(count), // -1..1 for each node
    }));
  }

  /** 0..1: how many more stars stand around star n than there is room for. The same in both halves. */
  crowding(n) {
    const { home, id, hidden, kind } = this;
    if (kind[n] !== STAR) return 0;
    const { reach, room } = LOOK.crowd;
    const first = n < id.star + hidden ? id.star : id.star + hidden;
    let near = 0;
    for (let m = first; m < first + hidden; m++) {
      const x = home[3 * m] - home[3 * n];
      const y = home[3 * m + 1] - home[3 * n + 1];
      const z = home[3 * m + 2] - home[3 * n + 2];
      if (x * x + y * y + z * z < reach * reach) near++;
    }
    return clamp01((near / room - 1) / 3);
  }

  loadTextures(hue) {
    const { gl, count } = this;
    const rows = Math.ceil(count / COLUMNS);
    if (rows !== this.rows) {
      gl.deleteTexture(this.nodeTexture);
      gl.deleteTexture(this.infoTexture);
      const texture = (height) => {
        const t = gl.createTexture();
        gl.bindTexture(gl.TEXTURE_2D, t);
        gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA32F, COLUMNS, height);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
        return t;
      };
      this.nodeTexture = texture(DATA_ROWS * rows);
      this.infoTexture = texture(rows);
      this.rows = rows;
      this.data = new Float32Array(DATA_ROWS * rows * COLUMNS * 4);
    }
    this.data.fill(0);
    this.info = this.infoOf(hue);
    this.infoFrom = this.info;
    this.infoTo = this.info;
    this.infoDirty = false;
    this.uploadInfo();
  }

  /** What the shaders know of each node beside its place and value. */
  infoOf(hue) {
    const { count, phase, kind, rows } = this;
    const info = new Float32Array(rows * COLUMNS * 4);
    for (let n = 0; n < count; n++) {
      info[4 * n] = phase[n];
      info[4 * n + 1] = hue[n];
      info[4 * n + 2] = kind[n] + 0.45 * this.crowding(n);
      info[4 * n + 3] = this.seed[3 * n] / (2 * Math.PI);
    }
    return info;
  }

  uploadInfo(info = this.info) {
    const { gl, rows } = this;
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    gl.bindTexture(gl.TEXTURE_2D, this.infoTexture);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, COLUMNS, rows, gl.RGBA, gl.FLOAT, info);
  }

  /** The faint web between neighbouring stars in both halves, and between neighbours on each ring. */
  loadWeb(links) {
    const { id, hidden, deep } = this;
    const pairs = links.length >> 1;
    this.neighbours = new Uint16Array(4 * pairs);
    this.strands = []; // { a, b, born, gone }
    let at = 0;
    for (let side = 0; side < 2; side++) {
      const first = id.star + side * hidden;
      const centre = inHalf(side ? -1 : 1, 0, 0, 0);
      const depth = (n) => Math.hypot(...centre.map((c, k) => this.home[3 * n + k] - c));
      for (let i = 0; i < pairs; i++) {
        const pair = [first + links[2 * i], first + links[2 * i + 1]];
        if (depth(pair[0]) > depth(pair[1])) pair.reverse(); // sparks run outwards
        this.neighbours.set(pair, at);
        at += 2;
        this.strands.push({ a: pair[0], b: pair[1], born: ALWAYS, gone: NEVER });
      }
    }
    if (deep) this.arcs = [[id.ring1, 16], [id.ring2, 32]].flatMap(([first, n]) => Array.from({ length: n }, (_, i) => [first + i, first + ((i + 1) % n)]));
    else this.arcs = [];
    this.weave();
  }

  /** Hands the links, the arcs of the rings and `threads` ([from, to] each) to the graphics card. */
  weave(threads = []) {
    this.fillWeb(this.web, [
      ...this.strands.map(({ a, b, born, gone }) => [a, b, 0, born, gone]),
      ...this.arcs.map(([a, b]) => [a, b, 1, ALWAYS, NEVER]),
      ...threads.map(([a, b]) => [a, b, -1, ALWAYS, NEVER]),
    ]);
  }

  /** `lines`: [from, to, kind, when it draws itself, when it is let go, and for the forge what `aPull` says]. */
  fillWeb(web, lines) {
    const { gl } = this;
    web.count = lines.length;
    const records = new ArrayBuffer(STRAND * web.count);
    const words = new Uint16Array(records);
    const floats = new Float32Array(records);
    lines.forEach(([a, b, ...rest], i) => {
      words[(i * STRAND) / 2] = a;
      words[(i * STRAND) / 2 + 1] = b;
      floats.set(rest, (i * STRAND) / 4 + 1);
    });
    gl.bindBuffer(gl.ARRAY_BUFFER, web.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, records, gl.STATIC_DRAW);
  }

  // ---- Time ----

  front(wave, time) {
    return Math.min(9, ((time - wave.start) / wave.travel) * LOOK.wave.reach);
  }

  /** Sets the last wave to `front` at `time`; from there it goes on by itself. */
  hold(front, time) {
    const wave = this.waves[WAVES - 1];
    if (wave.start < -1e8) return;
    wave.start = time - (front * wave.travel) / LOOK.wave.reach;
    this.moves[MOVES - 1].start = wave.start;
  }

  /** 0..1 on the way from the old net to the new one. */
  progress(time) {
    return this.glide > 0 ? clamp01((time - this.glideStart) / this.glide) : 1;
  }

  /** Whether the last line of a net on its way out has sprung back. */
  isGone(time) {
    return this.role < 0 && time > this.glideStart + this.glide + 0.1;
  }

  /** How far node n has come from `origin` to `goal`: ever faster, a hair too far, and it holds. */
  wayAt(n, seconds) {
    const since = seconds - this.lock[n] * this.glide;
    const { haste, ringing } = LOOK.lock;
    if (since >= 0) return since < ringing ? 1 + this.over[n] * Math.sin((Math.PI * since) / ringing) : 1;
    return clamp01((seconds / this.glide - this.split[n]) / (this.lock[n] - this.split[n])) ** haste;
  }

  /**
   * Starts the way between two nets for this one (`role` 1 arriving, -1 leaving)
   * from where the nodes of the old net are now. `other` is the other net.
   */
  depart(role, other, origin, goal, time, seconds) {
    const { count, id, kind, lock, split, over, parent, lone, before, delay, way } = this;
    const { star, product, ring1, ring2, split: early, over: beyond } = LOOK.lock;
    const between = ([a, b], k) => a + (b - a) * k;
    this.role = role;
    this.mate = role > 0 ? origin.mate : goal.mate;
    this.glideStart = time;
    this.glide = seconds;
    this.origin = origin.places;
    this.goal = goal.places;
    const { mate } = role > 0 ? origin : goal;
    parent.set((role > 0 ? origin : goal).parent);
    for (let n = 0; n < count; n++) {
      lone[n] = mate[n] < 0 ? 1 : 0;
      if (role > 0) {
        const k = kind[n];
        lock[n] =
          k === SQUARE ? 0
          : k === STAR ? star[0] + star[1] * way[n] + star[2] * (2 * delay[n] - 1)
          : k === PRODUCT ? between(product, delay[n])
          : k === SUN ? 1
          : k === NEURON1 ? between(ring1, (n - id.ring1) / 15)
          : between(ring2, (n - id.ring2) / 31);
        split[n] = parent[n] >= 0 ? lock[n] - early : k === SQUARE ? -1 : 0.02 + 0.05 * delay[n];
        before[n] = mate[n] >= 0 ? other.shown[mate[n]] : 0;
      } else {
        // Whatever has a counterpart moves and locks with it, the rest at the same front. Squares hold on to their lines.
        const k = kind[n];
        lock[n] =
          k === SQUARE ? 9
          : mate[n] >= 0 ? other.lock[mate[n]]
          : k === PRODUCT ? between(product, delay[n])
          : k === NEURON1 ? between(ring1, (n - id.ring1) / 15)
          : between(ring2, (n - id.ring2) / 31);
        split[n] = mate[n] >= 0 && parent[n] < 0 ? other.split[mate[n]] : lock[n] - 2 * early;
      }
      const i = 3 * n;
      const far = Math.hypot(this.goal[i] - this.origin[i], this.goal[i + 1] - this.origin[i + 1], this.goal[i + 2] - this.origin[i + 2]);
      over[n] = role > 0 ? Math.min(beyond[0], beyond[1] / Math.max(far, 1e-3)) : 0;
    }
    this.other = role < 0 ? other : null;
    if (role > 0) {
      this.addThreads();
      return;
    }
    this.cutShort(time);
  }

  /** Ends what all moves still do; the light they took away comes back softly. */
  cutShort(time) {
    for (const move of this.moves) move.start = -1e9;
    this.hushLeft = this.hush;
    this.hushStart = time;
  }

  // ---- From one state of the same net to the next ----

  /** 0..1 on the way there. */
  evolved(time) {
    return clamp01((time - this.evolveStart) / this.evolveSeconds);
  }

  /** The same for the way of star n, which keeps the speed it had as it set out. */
  evolvedWay(n, u) {
    return u * u * (3 - 2 * u) + this.pace[n] * u * (1 - u) * (1 - u);
  }

  /** Makes what the connections show at `time` the state before all waves; `shown` has the nodes. */
  bake(time) {
    const { waves, edgeStart, edgeEnd, ends, phase, from, shown } = this;
    from.set(shown);
    for (let w = this.blending ? WAVES - 1 : 0; w < WAVES; w++) {
      const front = this.front(waves[w], time);
      const reached = this.blending
        ? new Float32Array(this.count).fill(this.evolved(time))
        : Float32Array.from(phase, (at) => smoothstep(0, 1, (front - at) / LOOK.wave.width));
      const to = waves[w].edges;
      for (let e = 0; e < this.edges; e++) {
        edgeStart[e] += (to[e] - edgeStart[e]) * reached[ends[2 * e]];
        edgeEnd[e] += (to[e] - edgeEnd[e]) * reached[ends[2 * e + 1]];
      }
    }
  }

  /**
   * Goes from what is shown at `time` to other places, links and values, in a
   * straight line and all at once. Stars on their way keep their speed.
   */
  evolve(layout, links, { nodes, edges }, time, seconds) {
    const { count, waves, glided, goal, origin, pace } = this;
    this.bake(time);
    this.cutShort(time);
    for (const wave of waves) {
      wave.nodes.set(nodes);
      wave.edges.set(edges);
      wave.changes.fill(0);
      wave.spread.fill(0);
      wave.bolted = false;
      wave.start = -1e9;
    }
    this.blending = true;
    this.signals++;
    this.starts = null;
    this.dirty = true;
    this.role = 0;

    const { position, phase, hue } = placeNodes(this.shape, layout);
    const start = glided.slice();
    const u = this.evolved(time);
    for (let n = 0; n < count; n++) {
      const speed = u < 1 ? (6 * u * (1 - u) + pace[n] * (1 - u) * (1 - 3 * u)) / this.evolveSeconds : 0;
      let along = 0;
      let far = 0;
      for (let i = 3 * n; i < 3 * n + 3; i++) {
        along += (goal[i] - origin[i]) * (position[i] - start[i]);
        far += (position[i] - start[i]) ** 2;
      }
      pace[n] = far > 1e-9 ? Math.max(0, Math.min(3, (speed * along * seconds) / far)) : 0;
    }
    this.origin = start;
    this.goal = position;
    this.home = position;
    this.phase = phase;
    this.evolveStart = time;
    this.evolveSeconds = seconds;

    this.relink(links, time, seconds);
    this.linkUp();
    this.infoFrom = this.info.slice();
    this.info = this.infoFrom.slice();
    this.infoTo = this.infoOf(hue);
  }

  /** Lets go of links that are no more and draws the new ones, one by one, both halves in their own order. */
  relink(links, time, seconds) {
    const { id, hidden } = this;
    const { spread } = LOOK.evolve;
    const key = (a, b) => Math.min(a, b) * this.count + Math.max(a, b);
    const wanted = new Set();
    for (let side = 0; side < 2; side++) {
      const first = id.star + side * hidden;
      for (let i = 0; i < links.length; i += 2) wanted.add(key(first + links[i], first + links[i + 1]));
    }
    const turn = (a, b) => time + spread * seconds * hash(a * 7 + 1, b * 13 + 5);
    this.strands = this.strands.filter((strand) => {
      const { a, b, born, gone } = strand;
      if (gone + 2 * LOOK.evolve.letGo < time) return false;
      if (wanted.has(key(a, b))) {
        // Already there, or let go only later: it stays.
        if (gone <= time) return false;
        strand.gone = NEVER;
        wanted.delete(key(a, b));
        return true;
      }
      if (born > time) return false;
      strand.gone = Math.min(gone, turn(b, a));
      return true;
    });
    this.neighbours = new Uint16Array(4 * (links.length >> 1));
    let at = 0;
    for (let side = 0; side < 2; side++) {
      const first = id.star + side * hidden;
      for (let i = 0; i < links.length; i += 2) {
        const a = first + links[i];
        const b = first + links[i + 1];
        this.neighbours[at++] = a;
        this.neighbours[at++] = b;
        if (wanted.has(key(a, b))) this.strands.push({ a, b, born: turn(a, b), gone: NEVER });
      }
    }
    this.weave();
  }

  /** Threads between new stars and those they split off from. */
  addThreads() {
    const born = [];
    this.parent.forEach((from, n) => {
      if (from >= 0) born.push([from, n]);
    });
    if (born.length) this.weave(born);
  }

  /**
   * For every node the place of the node it becomes in `other`: the one with
   * the same number, else the nearest of its kind, else (no such kind there)
   * a point on the centre line of its half. `mate` is that node, `parent` the
   * one in this net that goes with it, where a star has to share its mate.
   */
  counterparts(other, places) {
    const { count, home, id, kind, hidden } = this;
    const result = new Float32Array(3 * count);
    const mates = new Int32Array(count);
    const parent = new Int16Array(count).fill(-1);
    const nearest = (n, first, size) => {
      let best = first;
      let least = Infinity;
      for (let m = first; m < first + size; m++) {
        const dx = other.home[3 * m] - home[3 * n];
        const dy = other.home[3 * m + 1] - home[3 * n + 1];
        const dz = other.home[3 * m + 2] - home[3 * n + 2];
        const distance = dx * dx + dy * dy + dz * dz;
        if (distance < least) {
          least = distance;
          best = m;
        }
      }
      return best;
    };
    for (let n = 0; n < count; n++) {
      const name = KINDS[kind[n]];
      let mate = other.id[name] + n - id[name];
      if (kind[n] === STAR || kind[n] === PRODUCT) {
        const size = kind[n] === STAR ? hidden : hidden / 2;
        const otherSize = kind[n] === STAR ? other.hidden : other.hidden / 2;
        const side = Math.floor((n - id[name]) / size);
        const index = (n - id[name]) % size;
        const first = other.id[name] + side * otherSize;
        if (kind[n] === PRODUCT && !other.deep) mate = -1;
        else if (index < otherSize) mate = first + index;
        else {
          mate = nearest(n, first, otherSize);
          parent[n] = id[name] + side * size + mate - first;
        }
      } else if (kind[n] !== SQUARE && kind[n] !== SUN && !other.deep) {
        mate = -1;
      }
      mates[n] = mate;
      if (mate >= 0) {
        for (let k = 0; k < 3; k++) result[3 * n + k] = places[3 * mate + k];
      } else {
        const centre = kind[n] === PRODUCT ? inHalf(halfOf(home[3 * n + 1], home[3 * n + 2]), 0, 0, 0) : LOBE.middle;
        result[3 * n] = centre[0] + 0.45 * (home[3 * n] - centre[0]);
        result[3 * n + 1] = centre[1];
        result[3 * n + 2] = centre[2];
      }
    }
    return { places: result, mate: mates, parent };
  }

  /**
   * Sends a new wave after those still on their way. Only the oldest one has to
   * make room: what it has reached by now becomes the state before the others.
   */
  send(nodes, edges, time, travel, squares) {
    const { waves, from, edgeStart, edgeEnd, ends, phase } = this;
    if (this.signals === 0 && this.role > 0 && this.progress(time) < 1) {
      // The net is still arriving: no wave, every value comes with the lock of its node.
      from.set(nodes);
      edgeStart.set(edges);
      edgeEnd.set(edges);
      for (const wave of waves) {
        wave.nodes.set(nodes);
        wave.edges.set(edges);
      }
      this.signals++;
      this.dirty = true;
      return;
    }

    if (this.blending) {
      // The first wave after an evolution starts from what that has reached.
      this.bake(time);
      for (const wave of waves) {
        wave.nodes.set(from);
        wave.edges.set(edgeEnd);
      }
      this.blending = false;
    }

    // Nothing before a wave that has passed the whole network matters any more.
    let settled = WAVES - 1;
    while (settled >= 0 && this.front(waves[settled], time) < 1 + 1.4 * LOOK.wave.width) settled--;
    const oldest = waves.shift();
    if (settled >= 0) {
      const done = settled ? waves[settled - 1] : oldest;
      from.set(done.nodes);
      edgeStart.set(done.edges);
      edgeEnd.set(done.edges);
      for (let i = 0; i < settled - 1; i++) {
        waves[i].nodes.set(done.nodes);
        waves[i].edges.set(done.edges);
      }
    } else {
      const front = this.front(oldest, time);
      const arrived = (phase) => smoothstep(0, 1, (front - phase) / LOOK.wave.width);
      const reached = Float32Array.from(phase, arrived);
      for (let n = 0; n < this.count; n++) from[n] += (oldest.nodes[n] - from[n]) * reached[n];
      const to = oldest.edges;
      for (let e = 0; e < this.edges; e++) {
        edgeStart[e] += (to[e] - edgeStart[e]) * reached[ends[2 * e]];
        edgeEnd[e] += (to[e] - edgeEnd[e]) * reached[ends[2 * e + 1]];
      }
    }

    this.react(oldest, this.signals ? waves[WAVES - 2] : null, nodes, edges, time, Math.max(travel, 1e-3), squares);
    oldest.nodes.set(nodes);
    oldest.edges.set(edges);
    oldest.start = time;
    oldest.travel = Math.max(travel, 1e-3);
    waves.push(oldest);
    this.signals++;
    this.starts = null;
    this.dirty = true;
  }

  /**
   * Chooses who acts in the step from the signal `last` (null: from darkness)
   * to the next one: the stars whose own value changed most, a few of those
   * linked with the strongest, and the neurons and lines that changed most.
   */
  react(wave, last, nodes, edges, time, travel, squares) {
    const { count, id, hidden, blocks, paths, firstLink, linked } = this;
    const { change, actors, least, answers, answer, answerers, strokes, hush, slow, fewest } = LOOK.react;
    const move = this.moves.shift();
    this.moves.push(move);
    const { changes } = move;
    changes.fill(0);
    move.start = time;
    move.slowness = travel / LOOK.wave.reach;
    move.acting = 0;
    move.flares = null;
    move.bolts.count = 0;
    wave.changes = changes;
    wave.bolted = false;

    const difference = (n) => nodes[n] - (last ? last.nodes[n] : 0);
    let total = 0;
    let all = 0;
    const candidates = [];
    for (let n = id.star; n < id.product; n++) {
      const size = Math.abs(difference(n));
      total += size;
      all += nodes[n] + (last ? last.nodes[n] : 0);
      if (size >= least) candidates.push(n);
    }
    const share = all > 0 ? (2 * total) / all : 0;
    const strength = smoothstep(change[0], change[1], share);
    // In a quick run each move is a few coloured sparks.
    const pace = fewest + (1 - fewest) * smoothstep(0.15, slow, travel);
    move.hush = last && share > 0.02 ? hush * smoothstep(0.3, slow, travel) : 0;

    const act = (n, size) => {
      changes[n] = size;
      move.nodes[move.acting++] = n;
    };
    const before = last ? last.nodes[id.score] : 0;
    const grows = Math.abs(nodes[id.score]) >= Math.abs(before) || nodes[id.score] * before < 0;
    act(id.score, (grows ? 1 : -1) * Math.min(1, Math.abs(difference(id.score)) / 0.3) ** 0.6);
    wave.spread.fill(0);
    if (last) for (const sq of squares ?? this.movedSquares(last, nodes, edges)) changes[sq] = 1;

    if (last && travel >= slow && share > 0.02) {
      wave.bolted = true;
      move.hush = LOOK.bolts.dim;
      this.strike(move, difference, edges, last.edges, strength, Math.round(1e5 * total));
      return;
    }

    const bySize = (a, b) => Math.abs(difference(b)) - Math.abs(difference(a));
    candidates.sort(bySize);
    const chosen = Math.min(candidates.length, Math.round(pace * (actors[0] + (actors[1] - actors[0]) * strength)));
    const top = chosen ? Math.abs(difference(candidates[Math.min(3, chosen - 1)])) : 1;
    for (let k = 0; k < chosen; k++) {
      const d = difference(candidates[k]);
      act(candidates[k], Math.sign(d) * Math.max(ACTING + 0.02, Math.min(1, Math.abs(d) / top) ** 0.7));
    }
    // The most active of its linked stars answer a strong one.
    for (let k = 0; k < chosen * answerers * pace; k++) {
      if (changes[candidates[k]] < 0) continue;
      const first = firstLink[candidates[k]];
      const others = Array.from(linked.subarray(first, firstLink[candidates[k] + 1])).filter((n) => changes[n] === 0 && nodes[n] > 0);
      others.sort((a, b) => nodes[b] - nodes[a]);
      for (const n of others.slice(0, answers)) act(n, answer);
    }
    for (const [begin, end, most] of [[id.product, id.ring1, 40], [id.ring1, id.ring2, 5], [id.ring2, id.score, 8]]) {
      const changed = [];
      for (let n = begin; n < end; n++) if (Math.abs(difference(n)) >= least) changed.push(n);
      changed.sort(bySize);
      const largest = changed.length ? Math.abs(difference(changed[0])) : 1;
      for (const n of changed.slice(0, most)) act(n, difference(n) / largest);
    }
    if (last) {
      for (let b = 0; b < blocks.length; b++) {
        const { offset, size } = blocks[b];
        const most = strokes[PATHS[paths[b]]] * (0.5 + 0.5 * strength) * pace;
        if (most > 0) wave.spread[paths[b]] = 1 / strongChange(edges, last.edges, offset, offset + size, most);
      }
    }
  }

  /**
   * Plans the lightning of a move. In each half bolts set out from the stars
   * that changed most and run along links, only through stars that changed; the
   * strongest changed lines take the light on from there to the score. The same
   * `seed` gives the same bolts.
   */
  strike(move, difference, edges, before, strength, seed) {
    const { id, hidden, home, phase, firstLink, linked, blocks, paths, ends } = this;
    const { many, hops, least, apart, begin, end, hop, pause, fork } = LOOK.bolts;
    const unit = move.slowness;
    let thrown = 0;
    const dice = () => hash(seed, thrown++);
    const strokes = []; // { a, b, start, draw, light, back: [seconds, light, seconds, light], what }
    const flares = [];
    const reached = new Map(); // when the light is at a node
    const flare = (n, at, size) => flares.push(n, at * unit, size);
    const between = (a, b) => Math.hypot(home[3 * a] - home[3 * b], home[3 * a + 1] - home[3 * b + 1], home[3 * a + 2] - home[3 * b + 2]);

    // Where a bolt can go from the end of `path`, the best way first: to a large change, not back, rather onwards.
    const taken = new Set();
    const ways = (path) => {
      const at = path.at(-1);
      const from = path.at(-2);
      const found = [];
      for (let l = firstLink[at]; l < firstLink[at + 1]; l++) {
        const n = linked[l];
        const size = Math.abs(difference(n));
        if (size < least || taken.has(n) || path.includes(n)) continue;
        const length = between(at, n);
        let turn = 0;
        if (from !== undefined) for (let k = 0; k < 3; k++) turn += (home[3 * at + k] - home[3 * from + k]) * (home[3 * n + k] - home[3 * at + k]);
        turn = from === undefined ? 0 : turn / (between(from, at) * length + 1e-6);
        const onwards = (home[3 * n] - home[3 * at]) / (length + 1e-6);
        const weight = size ** 0.6 * Math.min(1, 0.25 + 0.6 * length) * (1 + 0.55 * turn) * (1 + 0.35 * onwards) * (0.7 + 0.6 * dice());
        found.push([weight, n]);
      }
      return found.sort((x, y) => y[0] - x[0]).slice(0, 4).map(([, n]) => n);
    };
    /** The longest way from `root` with up to `want` hops that a short search finds. */
    const wander = (root, want) => {
      let best = [root];
      let tries = 160;
      const path = [root];
      const search = () => {
        if (path.length > best.length) best = [...path];
        if (best.length > want) return;
        for (const n of ways(path)) {
          if (tries-- <= 0) return;
          path.push(n);
          search();
          path.pop();
          if (best.length > want) return;
        }
      };
      search();
      return best;
    };
    const run = (path, start, pace, light) => {
      let at = start;
      const own = [];
      for (let k = 1; k < path.length; k++) {
        const draw = (hop[0] + hop[1] * between(path[k - 1], path[k])) * pace;
        own.push({ a: path[k - 1], b: path[k], start: at, draw, light, what: 0 });
        at += draw;
        reached.set(path[k], at);
        flare(path[k], at, 0.62 * light);
        at += pause * pace * (0.5 + dice());
      }
      strokes.push(...own);
      return { own, at };
    };

    for (let side = 0; side < 2; side++) {
      const first = id.star + side * hidden;
      const changed = [];
      for (let n = first; n < first + hidden; n++) if (Math.abs(difference(n)) >= least) changed.push(n);
      changed.sort((a, b) => Math.abs(difference(b)) - Math.abs(difference(a)));
      const wanted = Math.round(many[0] + (many[1] - many[0]) * strength);
      const roots = [];
      for (let shortest = hops[0]; shortest > 1 && roots.length < wanted; shortest -= 2) {
        for (const root of changed.slice(0, 60)) {
          if (roots.length === wanted) break;
          if (taken.has(root) || roots.some((other) => between(root, other) < apart)) continue;
          const path = wander(root, Math.round(shortest + (hops[1] - shortest) * dice()));
          if (path.length <= shortest) continue;
          const turn = roots.push(root) - 1;
          for (const n of path) taken.add(n);
          // The light from the board has to be there; the halves are out of step.
          const start = Math.max(phase[root] + 0.01, begin + 0.045 * turn + 0.022 * side + 0.02 * dice());
          let length = 0;
          for (let k = 1; k < path.length; k++) length += hop[0] + hop[1] * between(path[k - 1], path[k]) + pause;
          const pace = Math.min(0.8 + 0.55 * dice(), (end - start) / length);
          const light = turn ? 0.85 : 1;
          move.changes[root] = 1;
          reached.set(root, start);
          flare(root, start - 0.012, 0.8);
          const { own, at } = run(path, start, pace, light);

          // Forks reach out from the way and take no part in the second stroke.
          let forks = 0;
          for (let k = 1; k < path.length - 1 && forks < 2; k++) {
            if (dice() > fork) continue;
            const branch = wander(path[k], 1 + Math.floor(3 * dice()));
            if (branch.length < 2) continue;
            forks++;
            for (const n of branch) taken.add(n);
            const { own: twig } = run(branch, reached.get(path[k]) + 0.6 * pause, pace * 1.15, 0.5 * light);
            for (const stroke of twig) stroke.back = [at * unit + 0.012, 0.22 * light, 1e6, 0];
          }

          // The return stroke runs from the far end to the root, often once more.
          const again = dice() < 0.7 ? 0.095 + 0.05 * dice() : 1e6;
          own.forEach((stroke, k) => {
            const lands = at * unit + 0.022 * (1 - k / own.length);
            stroke.back = [lands, light, lands + again, 0.62 * light];
            flares.push(stroke.b, lands, 0.8 * light);
          });
          flares.push(root, at * unit + 0.022, 0.9 * light);
        }
      }
    }

    // Onwards: the strongest changes among the lines that leave a node the light has reached.
    const carry = (name, prefer) => {
      const block = blocks[paths.indexOf(PATHS.indexOf(name))];
      if (!block) return [];
      const { most, from, to, draw } = LOOK.bolts[name];
      let found = [];
      for (let e = block.offset; e < block.offset + block.size; e++) {
        const size = Math.abs(edges[e] - before[e]);
        if (size > 0.01) found.push([size * (reached.has(ends[2 * e]) ? prefer : 1), e]);
      }
      found.sort((x, y) => y[0] - x[0]);
      found = found.slice(0, Math.round(most * (0.6 + 0.4 * strength)));
      const own = found.map(([size, e], k) => {
        const a = ends[2 * e];
        const b = ends[2 * e + 1];
        const slot = from + ((to - from) * (k + 0.5 * dice())) / found.length;
        const start = Math.min(to + 0.02, Math.max(slot, (reached.get(a) ?? 0) + 0.004));
        const light = 0.55 + 0.45 * Math.sqrt(size / found[0][0]);
        const arrives = start + draw;
        if (!reached.has(a)) flare(a, start, 0.5 * light);
        reached.set(b, Math.min(reached.get(b) ?? 9, arrives));
        if (b !== id.score) flare(b, arrives, 0.8 * light);
        return { a, b, start, draw, light, what: PATHS.indexOf(name) * (edges[e] < 0 ? -1 : 1), back: [arrives * unit + 0.01, 0.5 * light, 1e6, 0] };
      });
      strokes.push(...own);
      return own;
    };
    const onwards = [carry('pair', 6), carry('mix', 40), carry('deep', 40), carry('out', 40), carry('direct', 6)];

    // As the light arrives at the score, one stroke runs back along all that led there.
    const led = new Set([id.score]);
    for (const own of onwards.reverse()) {
      for (const stroke of own) {
        if (!led.has(stroke.b)) continue;
        led.add(stroke.a);
        stroke.back[2] = unit + 0.09 * (1 - phase[stroke.b]);
        stroke.back[3] = 0.8 * stroke.light;
        flares.push(stroke.a, unit + 0.09 * (1 - phase[stroke.a]), 0.45);
      }
    }

    const { gl } = this;
    const records = new ArrayBuffer(BOLT * strokes.length);
    const words = new Uint16Array(records);
    const floats = new Float32Array(records);
    strokes.forEach(({ a, b, start, draw, light, back, what }, i) => {
      words[(i * BOLT) / 2] = a;
      words[(i * BOLT) / 2 + 1] = b;
      floats.set([start * unit, draw * unit, back[0], back[2], light, back[1], back[3], what], (i * BOLT) / 4 + 1);
    });
    move.bolts.count = strokes.length;
    gl.bindBuffer(gl.ARRAY_BUFFER, move.bolts.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, records, gl.STATIC_DRAW);
    move.flares = Float32Array.from(flares);
  }

  /** The squares a move left and reached, as far as the signal tells: a capture leaves its goal occupied. */
  movedSquares(last, nodes, edges) {
    const moved = [];
    let arrived = 0;
    for (let sq = 0; sq < 64; sq++) {
      if (nodes[sq] === last.nodes[sq]) continue;
      moved.push(sq);
      if (nodes[sq] > last.nodes[sq]) arrived++;
    }
    if (moved.length === 0 || moved.length > 4) return [];
    if (arrived) return moved;
    let most = 0;
    let goal = -1;
    for (let sq = 0; sq < 64; sq++) {
      if (!nodes[sq]) continue;
      let sum = 0;
      for (let e = sq * 2 * this.hidden; e < (sq + 1) * 2 * this.hidden; e++) sum += Math.abs(edges[e] - last.edges[e]);
      if (sum > most) {
        most = sum;
        goal = sq;
      }
    }
    if (goal >= 0) moved.push(goal);
    return moved;
  }

  /** Adds up what the last moves still do at `time`: jumps, flares, and how still the rest is. */
  stir(time) {
    const { id, moves, jump, flash, phase, firstLink } = this;
    let load = 0; // of all threads that flash now, of all moves
    jump.fill(0);
    flash.fill(0);
    this.hush = this.hushLeft * (1 - smoothstep(0, LOOK.bolts.dimming[0], time - this.hushStart));
    const [near, far] = LOOK.react.snap;
    for (let m = 0; m < MOVES; m++) {
      const { start, slowness, hush, acting, nodes, changes, flares } = moves[m];
      const age = time - start;
      if (age <= 0 || age > slowness * 1.1 + LOOK.links.seconds + SECONDS) continue;
      if (flares) {
        const [going, coming] = LOOK.bolts.dimming;
        const until = 1.05 * slowness + 0.12;
        this.hush = Math.max(this.hush, hush * smoothstep(0, going, age) * (1 - smoothstep(until, until + coming, age)));
        for (let k = 0; k < flares.length; k += 3) {
          const at = Math.min((age - flares[k + 1]) * STEPS, LAST);
          if (at <= 0) continue;
          const i = at | 0;
          flash[flares[k]] += flares[k + 2] * (BURN[i] + (BURN[i + 1] - BURN[i]) * (at - i));
        }
      } else {
        const until = slowness + 0.5;
        this.hush = Math.max(this.hush, hush * smoothstep(0.1 * slowness, 0.3 * slowness, age) * (1 - smoothstep(until, until + 0.6, age)));
      }
      for (let k = 0; k < acting; k++) {
        const n = nodes[k];
        const size = changes[n];
        const star = n < id.product;
        const answers = star && Math.abs(size) < ACTING;
        const at = Math.min((age - slowness * phase[n] - (answers ? LOOK.links.seconds : 0)) * STEPS, LAST);
        if (at <= 0) continue;
        const i = at | 0;
        const light = size > 0 ? BURN : DIM;
        flash[n] += size * (light[i] + (light[i + 1] - light[i]) * (at - i));
        const way = SNAP[i] + (SNAP[i + 1] - SNAP[i]) * (at - i);
        if (star && size > 0) load += (firstLink[n + 1] - firstLink[n]) * (size * (light[i] + (light[i + 1] - light[i]) * (at - i))) ** 2;
        jump[n] += star ? Math.sign(size) * (near + (far - near) * Math.abs(size)) * (answers ? 0.6 : 1) * way : size * way;
      }
    }
    this.budget = Math.min(1, LOOK.react.budget / Math.max(load, 1e-3));
  }

  /** The angle of both rings between two nets: wound back slowly, then clicked forward neuron by neuron. */
  dialAt(progress) {
    const [first, last] = LOOK.lock.ring1;
    const step = (last - first) / 15;
    const at = (progress - first) / step;
    let clicks = 0;
    if (at > 0) {
      const whole = Math.floor(at);
      clicks = Math.min(16, whole + smoothstep(0, 0.35, at - whole));
    }
    return (LOOK.lock.dial * Math.PI) / 180 * (clicks - 16 * smoothstep(0, first, progress));
  }

  /** How high above its square the input of `sq` leaves at `time`. */
  liftAt(sq, time) {
    const { liftFrom, liftTo } = this;
    return liftFrom[sq] + (liftTo[sq] - liftFrom[sq]) * smoothstep(0, LOOK.stream.seconds, time - this.liftStart);
  }

  /** The input leaves from the top of its piece. Over an empty square the height stays: nothing leaves there. */
  raise(lift, time) {
    const { liftFrom, liftTo } = this;
    for (let sq = 0; sq < 64; sq++) {
      liftFrom[sq] = this.signals ? this.liftAt(sq, time) : lift[sq];
      if (lift[sq] > 0) liftTo[sq] = lift[sq];
    }
    this.liftStart = time;
  }

  /** Works out places, drift, values and focus of all nodes. `focus` 0..1: how far it has eased. */
  update(time, focus, opening, birth) {
    if (birth) {
      this.turnFor(birth.order);
      const { links, lines } = LOOK.birth.seconds;
      this.born[0] = clamp01(birth.links || 0) * links;
      this.born[1] = clamp01(birth.lines || 0) * lines;
    } else this.born[0] = this.born[1] = -1;
    if (opening !== null && this.starts === null && this.signals) this.schedule();
    const { litAt } = this;
    const { count, data, origin, goal, kind, seed, delay, from, waves, shown, focusFrom, focusTo, role, fronts, phase } = this;
    const { jump, flash, away, id, home } = this;
    const { width } = LOOK.wave;
    const { amount, breath } = LOOK.drift;
    for (let i = 0; i < WAVES; i++) {
      fronts[i] = this.front(waves[i], time);
      this.slowness[i] = waves[i].travel / LOOK.wave.reach;
      this.bolted[i] = waves[i].bolted ? 1 : 0;
      this.ages[i] = Math.min(99, time - waves[i].start);
      for (let k = 0; k < PATHS.length; k++) this.spreads[3 * k + i] = waves[i].spread[k];
    }
    this.stir(time);
    const seconds = time - this.glideStart;
    const gliding = role !== 0 && seconds < this.glide + 0.5;
    const u = this.evolved(time);
    if (this.info !== this.infoTo) {
      const { info, infoFrom, infoTo } = this;
      for (let i = 0; i < info.length; i++) info[i] = infoFrom[i] + (infoTo[i] - infoFrom[i]) * u;
      if (u >= 1) this.info = infoTo;
      this.infoDirty = true;
    }
    const progress = this.progress(time);
    const turn = gliding ? this.dialAt(progress) : 0;
    const { lock, split, parent, lone, before, glided, placed, mate, other } = this;
    const second = 4 * COLUMNS * this.rows;
    const third = 2 * second;
    const fourth = 3 * second;
    const swell = breath * Math.sin(0.42 * time);
    let activity = 0;
    for (let n = 0; n < count; n++) {
      const i = 3 * n;
      const way = gliding ? this.wayAt(n, seconds) : u < 1 ? this.evolvedWay(n, u) : 1;
      const start = role > 0 && parent[n] >= 0 ? 3 * parent[n] : -1;
      const end = role < 0 && parent[n] >= 0 ? 3 * parent[n] : -1;
      for (let k = 0; k < 3; k++) {
        const a = start < 0 ? origin[i + k] : glided[start + k];
        const b = end < 0 ? goal[i + k] : glided[end + k];
        glided[i + k] = a + (b - a) * way;
      }
      const follows = gliding && role < 0 && mate[n] >= 0 && parent[n] < 0 ? mate[n] : -1;
      if (follows >= 0) for (let k = 0; k < 3; k++) glided[i + k] = other.placed[3 * follows + k];
      const thrown = kind[n] === STAR ? Math.max(-0.15, Math.min(0.15, jump[n])) : 0;
      let x = (placed[i] = glided[i] + away[i] * thrown);
      let y = (placed[i + 1] = glided[i + 1] + away[i + 1] * thrown);
      let z = (placed[i + 2] = glided[i + 2] + away[i + 2] * thrown);
      const star = kind[n] === STAR;
      if (star || kind[n] === PRODUCT) {
        const mirror = halfOf(goal[i + 1], goal[i + 2]);
        if (star) {
          const n = mirror * LOBE.apart;
          x += (x - LOBE.middle[0]) * swell;
          y += (y - LOBE.middle[1] - n * ACROSS[1]) * swell;
          z += (z - LOBE.middle[2] - n * ACROSS[2]) * swell;
        }
        const a = seed[i];
        const b = seed[i + 1];
        const c = seed[i + 2];
        const reach = (star ? amount : amount / 2) / 1.6;
        const t = time * (0.8 + 0.4 * delay[n]);
        x += reach * (Math.sin(0.31 * t + a) + 0.6 * Math.sin(0.73 * t + b));
        y += reach * (Math.sin(0.27 * t + b) + 0.6 * Math.sin(0.67 * t + c));
        z += mirror * reach * (Math.sin(0.35 * t + c) + 0.6 * Math.sin(0.59 * t + a));
      }
      if (kind[n] === SQUARE) y += this.liftAt(n, time);
      const c = third + 4 * n;
      let value = from[n];
      for (let w = 0; w < WAVES; w++) {
        const { nodes, changes } = waves[w];
        if (this.blending) value += w === WAVES - 1 ? (nodes[n] - value) * u : 0;
        else value += (nodes[n] - value) * smoothstep(0, 1, (fronts[w] - phase[n]) / width);
        data[c + w] = changes[n];
      }
      data[c + 3] = kind[n] === SUN ? jump[n] : 0;
      let light = Math.tanh(flash[n]);
      let opacity = role < 0 ? 0 : 1;
      const l = fourth + 4 * n;
      data[l] = 99;
      data[l + 1] = 1;
      data[l + 2] = 0;
      data[l + 3] = opening === null ? 99 : opening - litAt[n];
      if (opening !== null && kind[n] !== SQUARE && opening > litAt[n]) light += Math.exp((litAt[n] - opening) / 0.22) * (kind[n] === SUN ? 1.4 : 0.8);
      if (birth) {
        const since = this.bornSince(n, birth);
        data[l + 3] = since;
        if (since > 0 && since < LOOK.birth.settle) light += Math.exp(-since / 0.22) * (1 - smoothstep(0.7 * LOOK.birth.settle, LOOK.birth.settle, since)) * (kind[n] === SUN ? 1.4 : 0.8);
        if (since <= 0) opacity = 0;
      }
      if (gliding) {
        const since = seconds - lock[n] * this.glide;
        const parted = seconds - split[n] * this.glide;
        const tied = parent[n] >= 0;
        if (kind[n] === SUN) {
          data[third + 4 * n + 3] += since < 0 ? -0.7 * smoothstep(-0.06, -0.01, since) : 0.5 * Math.exp(-since / 0.05);
        }
        if (role > 0) {
          value = before[n] + (value - before[n]) * smoothstep(0, LOOK.lock.value, since);
          if (kind[n] !== SQUARE && since > 0) light = Math.min(1.4, light + LOOK.lock.flare * smoothstep(0, 0.012, since) * Math.exp(-Math.max(0, since - 0.02) / 0.028));
          opacity = tied ? smoothstep(0, 0.04, parted) : lone[n] ? smoothstep(0, 0.3, way) : since < 0 ? 0 : 1;
          if (tied && parted > 0) {
            // Both bulge as they part.
            const bulge = smoothstep(0, 0.05, parted) * Math.exp(-parted / 0.13);
            data[l + 2] = bulge;
            const other = fourth + 4 * parent[n] + 2;
            data[other] = Math.min(1.2, data[other] + 0.7 * bulge);
          }
        } else {
          opacity = kind[n] === SQUARE ? 0 : tied ? 1 - smoothstep(0, 0.03, since) : since < 0 ? 1 : 0;
          if (tied || lone[n]) light = smoothstep(-0.06, 0, since);
        }
        data[l] = Math.max(-99, Math.min(99, since));
        data[l + 1] = way;
      }
      shown[n] = value;
      if (star) activity += value * opacity;
      if (n >= id.ring1 && n < id.score) {
        // An active neuron stands off its circle; between two nets the circle turns.
        const off = follows >= 0 ? 0 : LOOK.react.ring * Math.min(1, Math.abs(value)) ** 0.6;
        y = placed[i + 1] = y + off * (home[i + 1] - SCORE[1]);
        z = placed[i + 2] = z + off * (home[i + 2] - SCORE[2]);
        if (turn !== 0) {
          const cos = Math.cos(turn);
          const sin = Math.sin(turn);
          const up = y - SCORE[1];
          const side = z - SCORE[2];
          y = SCORE[1] + up * cos - side * sin;
          z = SCORE[2] + up * sin + side * cos;
        }
      }

      const p = 4 * n;
      data[p] = x;
      data[p + 1] = y;
      data[p + 2] = z;
      data[p + 3] = focusFrom[2 * n] + (focusTo[2 * n] - focusFrom[2 * n]) * focus;
      const s = second + p;
      data[s] = value;
      data[s + 1] = light;
      data[s + 2] = focusFrom[2 * n + 1] + (focusTo[2 * n + 1] - focusFrom[2 * n + 1]) * focus;
      data[s + 3] = opacity;
    }
    this.activity = activity / (2 * this.hidden);
  }

  // ---- Focus ----

  /** Eases from the present focus to any node `chosen` (or -1). */
  aim(chosen, eased) {
    const { focusFrom, focusTo, ends, neighbours, id } = this;
    if (this.dirty) this.measure();
    for (let i = 0; i < focusFrom.length; i++) focusFrom[i] += (focusTo[i] - focusFrom[i]) * eased;
    focusTo.fill(0);
    this.dirty = true;
    if (chosen < 0) return;
    const belongs = (n, strength) => {
      if (focusTo[2 * n + 1] < strength) focusTo[2 * n + 1] = strength;
    };
    focusTo[2 * chosen] = 1;
    belongs(chosen, 1);
    let lines = 0;
    for (let e = 0; e < this.edges; e++) {
      const a = ends[2 * e];
      const b = ends[2 * e + 1];
      if (a !== chosen && b !== chosen) continue;
      const size = this.edgeSize[e];
      if (size > 0) lines++;
      if (size > 0) belongs(a === chosen ? b : a, 0.45 + 0.55 * Math.min(1, size));
    }
    // Hundreds of lines at once must not burn the place out.
    this.chosenLight = Math.min(1, Math.sqrt(60 / Math.max(1, lines)));
    for (let i = 0; i < neighbours.length; i += 2) {
      if (neighbours[i] === chosen) belongs(neighbours[i + 1], 0.35);
      else if (neighbours[i + 1] === chosen) belongs(neighbours[i], 0.35);
    }
    if (this.kind[chosen] === PRODUCT) {
      const half = this.hidden / 2;
      const index = chosen - id.product;
      const first = id.star + Math.floor(index / half) * this.hidden + (index % half);
      belongs(first, 0.8);
      belongs(first + half, 0.8);
    }
    if (this.deep && this.kind[chosen] === STAR) {
      // Its product hands the light on to the first ring.
      const side = Math.floor((chosen - id.star) / this.hidden);
      const half = this.hidden / 2;
      const product = id.product + side * half + ((chosen - id.star) % half);
      focusTo[2 * product] = 0.3;
      for (let n = 0; n < 16; n++) belongs(id.ring1 + n, 0.3);
    }
  }

  // ---- Being born ----

  /**
   * The turn of every node among its kind, the same however often the net
   * evolves. `order`: node values, the strongest stars come first and the two
   * halves take turns; without it the order is drawn from a seed.
   */
  takeTurns(order) {
    const { count, id, hidden, kind } = this;
    this.turnsBy = order;
    this.turns = new Float32Array(count);
    const strength = (n) => (order ? order[n] : 0);
    for (let side = 0; side < 2; side++) {
      const stars = Array.from({ length: hidden }, (_, i) => id.star + side * hidden + i);
      stars.sort((a, b) => strength(b) - strength(a) || hash(a, 31) - hash(b, 31));
      stars.forEach((n, k) => (this.turns[n] = (2 * k + side) / (2 * hidden - 1)));
    }
    for (let n = 0; n < count; n++) {
      if (kind[n] === PRODUCT) this.turns[n] = LOOK.birth.order.pair[1] * hash(n, 31);
      else if (n >= id.ring1 && n < id.ring2) this.turns[n] = (n - id.ring1) / 32;
      else if (n >= id.ring2 && n < id.score) this.turns[n] = 0.5 + (n - id.ring2) / 62;
    }
  }

  /** Sets the turns for this `order`, unless they are; one for another shape counts as none. */
  turnFor(order) {
    const own = order?.length === this.count ? order : null;
    if (!this.turns || this.turnsBy !== own) this.takeTurns(own);
  }

  /** Seconds since node n was born, negative before. Works as if every part of `birth` took the time meant for it. */
  bornSince(n, birth) {
    const { id, kind, turns, data, rows, hidden } = this;
    const k = kind[n];
    if (k === SQUARE) return 99;
    const part = k === STAR ? 'stars' : k === PRODUCT ? 'lines' : k === SUN ? 'sun' : 'rings';
    if (!(birth[part] > 0)) return -99;
    const whole = LOOK.birth.seconds[part];
    // The lines to a node draw themselves first.
    const lead = k === STAR ? 0 : LOOK.opening.line;
    const since = Math.min(1, birth[part]) * whole - lead - turns[n] * (whole - lead - LOOK.birth.settle);
    if (k !== PRODUCT) return since;
    const half = hidden / 2;
    const index = n - id.product;
    const star = id.star + Math.floor(index / half) * hidden + (index % half);
    const at = 12 * COLUMNS * rows + 3;
    return Math.min(since, Math.max(data[at + 4 * star], data[at + 4 * (star + half)]));
  }

  // ---- Forged by sparks ----

  /**
   * Replaces what `update` has worked out for the nodes by their state in the
   * forge at `time`. From the last rest on both are the same.
   */
  forge({ time, steps }) {
    const { id, count, data, rows, home, kind, shown, phase, info } = this;
    if (this.forgeSteps !== steps) {
      this.forgeSteps = steps;
      this.forgeRoom = steps.room();
      this.forgeInfo = new Float32Array(info.length);
      this.forgeStruck = new Float32Array(this.forgeRoom.struck.length);
      const { star } = id;
      this.fillWeb(this.forgeWeb, [
        ...steps.strands.map(({ a, b, born, gone, torn, fine, seconds, bow, taut, cut, quiet }) => [star + a, star + b, torn ? 2 : fine, born, gone, seconds, bow, cut ? -2 : quiet ? -3 : taut]),
        ...this.arcs.map(([a, b]) => [a, b, 1, ALWAYS, NEVER]),
      ]);
    }
    const { places, there, flash, hit, power, bulge, hue, own } = this.forgeRoom;
    steps.state(time, this.forgeRoom);
    // By node numbers, for the threads.
    const { struck } = this.forgeRoom;
    this.forgeStruck.set(struck);
    for (let i = 0; i < struck.length; i += 4) {
      this.forgeStruck[i] += id.star;
      this.forgeStruck[i + 1] += id.star;
    }
    this.forgeInfo.set(info);
    this.hush = 0;
    this.budget = 1;
    this.bolted.fill(1);
    this.born[0] = -1;
    this.born[1] = 1000;
    const second = 4 * COLUMNS * rows;
    const [backFrom, backTo] = FORGE.back;
    const drift = smoothstep(FORGE.ring2[1], backTo, time);
    const turn = (steps.dial(time) * Math.PI) / 180;
    const cos = Math.cos(turn);
    const sin = Math.sin(turn);
    let activity = 0;
    for (let n = 0; n < count; n++) {
      const p = 4 * n;
      const s = second + p;
      const c = 2 * second + p;
      const l = 3 * second + p;
      const since = time - steps.lit[n];
      let light = 0;
      data[c] = 99;
      data[c + 1] = data[c + 2] = data[c + 3] = 0;
      data[l] = 0;
      data[l + 1] = 1;
      data[l + 2] = 0;
      data[l + 3] = kind[n] === SQUARE ? 99 : since;
      if (kind[n] === STAR) {
        const i = n - id.star;
        for (let k = 0; k < 3; k++) data[p + k] = places[3 * i + k] + (data[p + k] - home[3 * n + k]) * drift;
        data[s] = LOOK.forge.value + (data[s] - LOOK.forge.value) * own[i];
        data[s + 3] = there[i];
        data[c] = hit[i];
        data[c + 1] = power[i];
        data[l + 2] = bulge[i];
        light = flash[i];
        this.forgeInfo[p + 1] = hue[i] + (info[p + 1] - hue[i]) * own[i];
        this.forgeInfo[p + 2] = kind[n] + (info[p + 2] - kind[n]) * own[i];
        activity += data[s] * there[i];
      } else if (kind[n] !== SQUARE) {
        if (kind[n] === SUN) {
          data[s + 3] = since > 0 ? 1 : 0;
          if (since > 0) light = 1.4 * Math.exp(-since / 0.22) * (1 - smoothstep(0.8, 1.2, since));
        } else {
          // Out of light, softly.
          const grown = smoothstep(0, LOOK.forge.bloom, since);
          data[s + 3] = grown;
          data[l + 2] = -1.3 * (1 - grown);
          light = 0.5 * smoothstep(0, 0.35, since) * (1 - smoothstep(0.35, 1.5, since));
        }
        if (kind[n] === SUN) data[c + 3] = since > 0 ? 0.6 * Math.exp(-since / 0.25) * (1 - smoothstep(1, 1.4, since)) : 0;
        else if (kind[n] !== PRODUCT) {
          const up = data[p + 1] - SCORE[1];
          const side = data[p + 2] - SCORE[2];
          data[p + 1] = SCORE[1] + up * cos - side * sin;
          data[p + 2] = SCORE[2] + up * sin + side * cos;
        }
      }
      // The light of the sun runs back.
      const passed = time - (backFrom + ((backTo - backFrom) * (1 - phase[n])) / 0.8);
      if (kind[n] !== SUN && kind[n] !== SQUARE && passed > 0 && passed < 0.6) light += 0.7 * smoothstep(0, 0.03, passed) * Math.exp(-passed / 0.12) * (1 - smoothstep(0.4, 0.6, passed));
      data[s + 1] = Math.min(1.4, light);
      shown[n] = data[s];
    }
    this.activity = (activity / (2 * this.hidden)) * smoothstep(0, 40, activity);
  }

  // ---- The opening ----

  /**
   * Gives every live input connection its time in the opening. Each star first
   * gets its strongest one, the most active stars before the others, White's
   * and Black's by turns; the rest follow, the stronger the sooner.
   */
  schedule() {
    const { count, id, hidden, waves, kind } = this;
    const { nodes, edges } = waves[WAVES - 1];
    const stars = 2 * hidden;
    this.starts = new Float32Array(this.edges);
    this.lengths = new Float32Array(this.edges);
    const { starts, lengths, litAt } = this;
    const { onwards, line, others, alone } = LOOK.opening;
    const fibres = Array.from({ length: stars }, (_, star) => {
      const own = [];
      for (let sq = 0; sq < 64; sq++) if (edges[sq * stars + star] !== 0) own.push(sq * stars + star);
      return own.sort((a, b) => Math.abs(edges[b]) - Math.abs(edges[a]));
    });
    const strongest = (star) => (fibres[star].length ? Math.abs(edges[fibres[star][0]]) : 0);
    const last = OPENING.threads[1] + others;
    const together = threadTime(alone, stars).start;
    for (let side = 0; side < 2; side++) {
      const order = Array.from({ length: hidden }, (_, i) => side * hidden + i);
      order.sort((a, b) => nodes[id.star + b] - nodes[id.star + a] || strongest(b) - strongest(a));
      order.forEach((star, turn) => {
        const { start, seconds } = threadTime(2 * turn + side, stars);
        const lands = start + seconds;
        litAt[id.star + star] = lands;
        const own = fibres[star];
        const from = Math.max(lands, together);
        own.forEach((e, k) => {
          lengths[e] = k ? Math.min(0.8, last - from) : seconds;
          starts[e] = k ? from + (last - from - lengths[e]) * ((k - hash(star, k)) / own.length) ** 0.7 : start;
        });
      });
    }
    for (let n = 0; n < count; n++) {
      if (kind[n] === SQUARE) litAt[n] = OPENING.threads[0];
      else if (kind[n] === PRODUCT) {
        const half = hidden / 2;
        const index = n - id.product;
        const star = id.star + Math.floor(index / half) * hidden + (index % half);
        litAt[n] = Math.max(onwards, Math.min(litAt[star], litAt[star + half])) + line;
      } else if (kind[n] === SUN) litAt[n] = OPENING.score;
      else if (kind[n] !== STAR) litAt[n] = n < id.ring2 ? ringTime(1, n - id.ring1) : ringTime(2, n - id.ring2);
    }
    this.dirty = true;
  }

  // ---- The list of live connections ----

  /** The largest value every connection has before, between or after the waves. */
  measure() {
    const { edgeSize, edgeStart, edgeEnd, waves } = this;
    const [a, b, c] = waves.map((wave) => wave.edges);
    let live = 0;
    for (let e = 0; e < edgeSize.length; e++) {
      const now = c[e];
      let size = Math.abs(now);
      if (size > 0) live++;
      size = Math.max(size, Math.abs(edgeStart[e]));
      size = Math.max(size, Math.abs(edgeEnd[e]));
      size = Math.max(size, Math.abs(a[e]));
      edgeSize[e] = Math.max(size, Math.abs(b[e]));
    }
    this.live = live;
  }

  /** Lists every connection that carries something, in three groups: strong, weak and faint. */
  collect() {
    const { ends, edgeSize, edgeStart, edgeEnd, waves, words, shorts, blocks, group, focusFrom, focusTo, starts, lengths } = this;
    this.measure();
    const [w1, w2, w3] = waves.map((wave) => wave.edges);
    const { strong, faint, mist } = LOOK.lines;
    const focused = focusFrom.some((x) => x > 0) || focusTo.some((x) => x > 0);
    const counts = [0, 0, 0];
    for (let block = 0; block < blocks.length; block++) {
      const { offset, size } = blocks[block];
      const visible = faint / (mist * this.density * LOOK.paths[PATHS[this.paths[block]]].gain);
      for (let e = offset; e < offset + size; e++) {
        if (edgeSize[e] === 0) continue;
        let g = edgeSize[e] >= strong ? 0 : edgeSize[e] >= visible ? 1 : 2;
        if (focused && g > 0) {
          const from = 2 * ends[2 * e];
          const to = 2 * ends[2 * e + 1];
          if (focusFrom[from] + focusTo[from] + focusFrom[to] + focusTo[to] > 0) g = 0;
        }
        if (g > 0 && block === 0) {
          const star = ends[2 * e + 1];
          const large = edgeSize[e] > 0.12;
          if (waves.some((wave) => Math.abs(wave.changes[star]) >= ACTING && (large || (wave.bolted && wave.changes[ends[2 * e]] > 0)))) g = 0;
        }
        if (starts && starts[e] > 0 && starts[e] < LOOK.opening.firstUntil[1]) g = 0;
        group[e] = g;
        counts[g]++;
      }
    }

    const firsts = [0, counts[0], counts[0] + counts[1]];
    const next = [...firsts];
    for (let block = 0; block < blocks.length; block++) {
      const path = this.paths[block];
      const { offset, size } = blocks[block];
      for (let e = offset; e < offset + size; e++) {
        if (edgeSize[e] === 0) continue;
        const at = RECORD * next[group[e]]++;
        words[at] = ends[2 * e];
        words[at + 1] = ends[2 * e + 1];
        shorts[at + 2] = pack(edgeStart[e]);
        shorts[at + 3] = pack(edgeEnd[e]);
        shorts[at + 4] = pack(w1[e]);
        shorts[at + 5] = pack(w2[e]);
        shorts[at + 6] = pack(w3[e]);
        shorts[at + 7] = path;
        shorts[at + 8] = starts ? starts[e] * CLOCK : 0;
        shorts[at + 9] = starts ? lengths[e] * CLOCK : 0;
      }
    }
    [this.strong, this.weak, this.faint].forEach((lines, g) => {
      lines.count = counts[g];
      this.upload(lines, firsts[g]);
    });
    this.dirty = false;
  }

  upload({ buffer, count }, first) {
    if (count === 0) return;
    const { gl } = this;
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, this.bytes, gl.DYNAMIC_DRAW, 2 * RECORD * first, 2 * RECORD * count);
  }
}

// ---- Jumps and flares ----

const SECONDS = 1.3; // how long one of them lasts at most
const LAST = SECONDS * STEPS - 1;
const table = (f) => Float32Array.from({ length: LAST + 2 }, (_, i) => f(i / STEPS));
const { out, back, flare, dark } = LOOK.react;
/** Out at once, back a little slower, and still. */
const SNAP = table((t) => smoothstep(0, out, t) * (1 - smoothstep(out, out + back, t)));
const BURN = table((t) => smoothstep(0, 0.035, t) * Math.exp(-Math.max(0, t - 0.05) / flare) * (1 - smoothstep(1, SECONDS, t)));
const DIM = table((t) => smoothstep(0, 0.05, t) * (1 - smoothstep(dark[0], dark[0] + 2 * dark[1], t)));

/** The change that only the `most` strongest of the connections from..to exceed. */
function strongChange(now, before, from, to, most) {
  const sizes = [];
  for (let e = from; e < to; e++) {
    const size = Math.abs(now[e] - before[e]);
    if (size > 0.01) sizes.push(size);
  }
  if (sizes.length === 0) return 1;
  const sorted = Float32Array.from(sizes).sort();
  return sorted[Math.max(0, sorted.length - 1 - Math.round(most))];
}

/** A value as a 16-bit whole number; what is not zero stays so. */
function pack(value) {
  const x = value * (32767 / VALUE_RANGE);
  if (x >= 32767) return 32767;
  if (x <= -32767) return -32767;
  if (x > 0 && x < 1) return 1;
  if (x < 0 && x > -1) return -1;
  return Math.round(x);
}

// ---- The renderer ----

/** The size from REGIONS for `need` of the picture. It shrinks only with room to spare, so that a slow camera does not make it flip. */
function regionSize(need, before) {
  const size = REGIONS.find((part) => part >= need) ?? 1;
  return size < before && size < need * 1.08 ? Math.min(before, REGIONS[REGIONS.indexOf(size) + 1] ?? 1) : size;
}

const isShown = (pass) => !pass.hidden && pass.light !== 0;

export class Galaxy {
  constructor(canvas, { quality = 'live' } = {}) {
    const film = quality === 'film';
    const gl = canvas.getContext('webgl2', {
      alpha: false,
      antialias: false,
      depth: false,
      stencil: false,
      powerPreference: 'high-performance',
      preserveDrawingBuffer: film,
    });
    if (!gl) throw new Error('This browser does not offer WebGL 2, which is needed to draw the network.');
    const floats = gl.getExtension('EXT_color_buffer_float');
    if (!floats && !gl.getExtension('EXT_color_buffer_half_float')) {
      throw new Error('This graphics card cannot draw into floating-point images, which are needed for the light.');
    }
    this.canvas = canvas;
    this.gl = gl;
    this.quality = quality;
    this.film = film;
    this.exposure = 1;
    this.reveal = 1;
    this.opening = null; // seconds of src/opening.js while it runs
    this.front = null; // 0 to 1.25: holds the last wave there, as long as it is set
    this.stampFront = null;
    this.stampOpening = null;
    // null, or { time, steps }: the network is being forged by sparks. `steps` from
    // `makeForge` in src/forge.js for the present net, `time` its seconds; any time in any order.
    this.forge = null;
    this.stampForge = null;
    this.room = 1; // 0..1: light of the room, its floor and the dust
    // null: everything is there. Else { stars, links, lines, rings, sun }, 0..1
    // each: how much of the network has come into being, one by one in a fixed
    // order; `order`, if given: node values, the strongest stars come first.
    this.birth = null;
    this.stampBirth = null;
    this.stats = { liveEdges: 0, strongEdges: 0 };
    this.onlost = null;
    this.lost = false;
    canvas.addEventListener('webglcontextlost', () => {
      this.lost = true;
      this.onlost?.();
    });

    const segments = LOOK.lines.segments[film ? 'film' : 'live'];
    this.faintVertices = segments[0] + 1;
    this.weakVertices = 2 * (segments[0] + 1);
    this.strongVertices = 2 * (segments[1] + 1);
    this.webVertices = 2 * (LOOK.links.segments[quality] + 1);
    this.programs = {
      faint: program(gl, edgeVs('faint', segments[0]), FAINT_FS),
      weak: program(gl, edgeVs('weak', segments[0]), WEAK_FS),
      strong: program(gl, edgeVs('strong', segments[1]), STRONG_FS),
      web: program(gl, linkVs(LOOK.links.segments[quality]), WEAK_FS),
      bolts: program(gl, BOLT_VS, BOLT_FS),
      halos: program(gl, nodeVs(true), HALO_FS),
      nodes: program(gl, nodeVs(false), NODE_FS),
      point: program(gl, POINT_VS, POINT_FS),
      dust: program(gl, DUST_VS, DUST_FS),
      room: program(gl, FULL_VS, ROOM_FS),
      copy: program(gl, FULL_VS, COPY_FS),
      down: program(gl, FULL_VS, downFs(film)),
      up: program(gl, FULL_VS, UP_FS),
      grade: program(gl, FULL_VS, gradeFs(GRADE.fringe[film ? 'film' : 'live'])),
    };
    this.empty = gl.createVertexArray();
    this.black = target(gl, gl.RGBA8, 1, 1);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    const samples = gl.getInternalformatParameter(gl.RENDERBUFFER, gl.RGBA16F, gl.SAMPLES);
    this.samples = samples?.length ? Math.min(4, samples[0]) : 0;
    this.smoothAttachments = [gl.COLOR_ATTACHMENT0, gl.DEPTH_ATTACHMENT];
    this.sumFormat = floats && gl.getExtension('EXT_float_blend') ? gl.RGBA32F : gl.RGBA16F;

    this.passes = [];
    this.lights = []; // passes drawn straight into the light, see `addPass`
    this.body = { scale: 1, at: [0, 0, 0], light: 1 }; // the whole network; it shrinks towards `at`
    this.bodyProj = new Float32Array(16);
    this.layer = null;
    this.leaving = null;
    this.spare = null;
    this.stamp = NaN; // the time for which the nodes are worked out
    this.focusNode = -1;
    this.focusStart = -1e9;
    this.dimFrom = 0;
    this.dimTo = 0;
    this.shown = { nodes: new Float32Array(0) };
    this.weightSum = 0;

    this.width = 0;
    this.height = 0;
    this.scene = null;
    this.haze = null;
    this.smooth = null;
    this.resolved = null;
    this.region = { part: 1, across: 1, up: 1, x: 0, y: 0, width: 0, height: 0 };
    this.sum = null;
    this.mips = [];
    this.forward = new Float32Array(3);
    this.cutOut = new Float32Array(4);
    this.frame = {
      gl,
      viewProj: new Float32Array(16),
      view: new Float32Array(16),
      proj: new Float32Array(16),
      eye: new Float32Array(3),
      right: new Float32Array(3),
      up: new Float32Array(3),
      time: 0,
      width: 0,
      height: 0,
      pixelRatio: 1,
      reveal: 1,
      dim: 0,
    };
    this.resize(canvas.clientWidth || canvas.width, canvas.clientHeight || canvas.height, 1);
  }

  // ---- What is shown ----

  /** Lays out a network that is not wanted yet: `setNet` with the same three has less to do then. */
  prepareNet(shape, layout, links) {
    if (this.leaving) return;
    this.spare ??= new Layer(this.gl);
    if (this.spare.ready === links) return;
    this.spare.load(shape, layout, links);
    this.spare.ready = links;
  }

  setNet(shape, layout, links, { time, morph = 0 }) {
    this.update(time);
    const old = this.layer;
    const next = this.leaving ?? this.spare ?? new Layer(this.gl);
    if (next === this.spare) this.spare = null;
    this.leaving = null;
    if (next.ready !== links) next.load(shape, layout, links);
    next.ready = null;

    // The focus belongs to a star of the old net: let go of it.
    const eased = this.focusEase(time);
    this.dimFrom += (this.dimTo - this.dimFrom) * eased;
    this.dimTo = 0;
    this.focusNode = -1;
    this.focusStart = time;

    if (old && morph > 0) {
      old.aim(-1, eased);
      const start = next.counterparts(old, old.placed);
      const end = old.counterparts(next, next.home);
      const still = { places: next.home };
      next.depart(1, old, start, still, time, morph);
      old.depart(-1, next, { places: old.placed.slice() }, end, time, morph);
      old.birthLeft = this.birth && { ...this.birth };
      this.leaving = old;
    } else {
      this.spare = old;
    }
    this.layer = next;
    this.shown.nodes = next.shown;
    this.stamp = NaN;
  }

  /** `squares`: those the moved piece left and reached, if known; else they are worked out from the signal. */
  setSignal({ edges, nodes, lift }, { time, travel = 1.4, squares }) {
    const { layer } = this;
    if (edges.length !== layer.edges || nodes.length !== layer.count) {
      throw new RangeError('This signal belongs to a network of another shape.');
    }
    layer.raise(lift, time);
    layer.send(nodes, edges, time, travel, squares);
    if (this.focusNode >= 0) this.turnFocus(this.focusNode, time);
    this.stamp = NaN;
  }

  /**
   * The same network in another state: its stars glide straight to the places
   * of `layout`, links change one by one, values cross-fade. No wave, no lock.
   * Called again on the way it goes on from what is shown.
   */
  evolve({ layout, links, signal: { edges, nodes, lift } }, { time, seconds }) {
    const { layer } = this;
    if (edges.length !== layer.edges || nodes.length !== layer.count || layout.length < 4 * layer.hidden) {
      throw new RangeError('This state belongs to a network of another shape.');
    }
    this.update(time);
    if (this.leaving) {
      this.spare = this.leaving;
      this.leaving = null;
    }
    layer.raise(lift, time);
    layer.evolve(layout, links, { nodes, edges }, time, Math.max(seconds, 1e-3));
    if (this.focusNode >= 0) this.turnFocus(this.focusNode, time);
    this.stamp = NaN;
  }

  /** { nodes }: the values shown at `time`. The array is reused by the next call. */
  current(time) {
    this.update(time);
    return this.shown;
  }

  focus(node, time) {
    if (node === this.focusNode || !this.layer) return;
    this.turnFocus(node, time);
  }

  turnFocus(node, time) {
    const eased = this.focusEase(time);
    this.dimFrom += (this.dimTo - this.dimFrom) * eased;
    this.dimTo = node >= 0 ? 1 : 0;
    this.layer.aim(node, eased);
    this.focusNode = node;
    this.focusStart = time;
    this.stamp = NaN;
  }

  focusEase(time) {
    return smoothstep(0, 1, (time - this.focusStart) / LOOK.focus.seconds);
  }

  /**
   * `pass.draw(frame)` is called for every image, unless `pass.hidden` is true
   * or `pass.light` is 0. Solid things get depth and multisampling; with
   * `light` the pass adds its light straight to the image, behind solid things.
   */
  addPass(pass, { light = false } = {}) {
    (light ? this.lights : this.passes).push(pass);
  }

  update(time) {
    // The numbers in `birth` may change at any time.
    if ((time === this.stamp && this.forge === null && this.stampForge === null && this.birth === null && this.stampBirth === null && this.opening === this.stampOpening && this.front === this.stampFront) || !this.layer) return;
    if (this.front !== null) this.layer.hold(this.front, time);
    const eased = this.focusEase(time);
    this.layer.update(time, eased, this.opening, this.birth);
    if (this.isForging) this.layer.forge(this.forge);
    else if (this.stampForge !== null) this.layer.infoDirty = true;
    if (this.leaving && !this.leaving.isGone(time)) this.leaving.update(time, eased, null, this.leaving.birthLeft);
    this.stamp = time;
    this.stampOpening = this.opening;
    this.stampFront = this.front;
    this.stampBirth = this.birth;
    this.stampForge = this.isForging ? this.forge : null;
  }

  get isForging() {
    return this.forge !== null && this.layer?.hidden === this.forge.steps.shape.hidden;
  }

  /** The star nodes of the present net in the order in which they are born with the present `birth.order`. */
  get birthOrder() {
    const { layer } = this;
    if (!layer) return new Uint16Array(0);
    layer.turnFor(this.birth?.order);
    const { id, turns } = layer;
    return Uint16Array.from({ length: id.product - id.star }, (_, i) => id.star + i).sort((a, b) => turns[a] - turns[b]);
  }

  /** Whether anything of the network has come into being. */
  isBorn(time) {
    const { birth, leaving } = this;
    if (birth === null || (leaving && !leaving.isGone(time))) return true;
    return birth.stars > 0 || birth.links > 0 || birth.lines > 0 || birth.rings > 0 || birth.sun > 0;
  }

  // ---- Between the scene and the screen ----

  /** Where a node is at `time`, with drift, morph and `body`. */
  nodePosition(node, time) {
    this.update(time);
    const { data } = this.layer;
    const { scale, at } = this.body;
    return [0, 1, 2].map((k) => at[k] + (data[4 * node + k] - at[k]) * scale);
  }

  /** The matrix that shows the network as large as `body` says. The array is reused. */
  drawnTogether(viewProj) {
    const { bodyProj: m } = this;
    const { scale, at } = this.body;
    for (let i = 0; i < 12; i++) m[i] = viewProj[i] * scale;
    for (let r = 0; r < 4; r++) m[12 + r] = viewProj[12 + r] + (1 - scale) * (viewProj[r] * at[0] + viewProj[4 + r] * at[1] + viewProj[8 + r] * at[2]);
    return m;
  }

  project(p, camera) {
    const m = camera.matrices(this.cssWidth / this.cssHeight).viewProj;
    const w = m[3] * p[0] + m[7] * p[1] + m[11] * p[2] + m[15];
    const k = 1 / (Math.abs(w) > 1e-6 ? w : 1e-6);
    const x = (m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12]) * k;
    const y = (m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13]) * k;
    return {
      x: (0.5 + 0.5 * x) * this.cssWidth,
      y: (0.5 - 0.5 * y) * this.cssHeight,
      depth: w,
      visible: w > 0.05 && Math.abs(x) <= 1 && Math.abs(y) <= 1,
    };
  }

  /** The node drawn nearest to a point of the page: a star, a product, a neuron or the sun. */
  pick(cssX, cssY, camera, time) {
    if (!this.layer || this.body.light <= 0) return null;
    this.update(time);
    const { data, id, kind, count, rows, shown } = this.layer;
    const { viewProj, proj } = camera.matrices(this.cssWidth / this.cssHeight);
    const m = this.drawnTogether(viewProj);
    const opacity = 4 * COLUMNS * rows + 3;
    const born = 12 * COLUMNS * rows + 3;
    const perUnit = 0.5 * proj[5] * this.cssHeight * this.body.scale;
    let node = -1;
    let least = Infinity;
    for (let n = id.star; n < count; n++) {
      if (data[opacity + 4 * n] < 0.5 || data[born + 4 * n] <= 0) continue;
      const x = data[4 * n];
      const y = data[4 * n + 1];
      const z = data[4 * n + 2];
      const w = m[3] * x + m[7] * y + m[11] * z + m[15];
      if (w < 0.3) continue;
      const dx = (0.5 + (0.5 * (m[0] * x + m[4] * y + m[8] * z + m[12])) / w) * this.cssWidth - cssX;
      const dy = (0.5 - (0.5 * (m[1] * x + m[5] * y + m[9] * z + m[13])) / w) * this.cssHeight - cssY;
      let distance = Math.hypot(dx, dy);
      if (kind[n] >= NEURON1) {
        // Of these the whole ball counts.
        const [asleep, more] = LOOK.nodes[KINDS[kind[n]]];
        distance = Math.max(0, distance - ((asleep + more * Math.abs(shown[n]) ** 0.6) * perUnit) / w);
      }
      if (distance < least && distance <= PICK_RADIUS) {
        least = distance;
        node = n;
      }
    }
    return node < 0 ? null : { node, distance: least };
  }

  // ---- Targets ----

  resize(cssWidth, cssHeight, pixelRatio) {
    this.cssWidth = Math.max(1, cssWidth);
    this.cssHeight = Math.max(1, cssHeight);
    this.frame.pixelRatio = pixelRatio;
    const width = Math.max(2, Math.round(cssWidth * pixelRatio));
    const height = Math.max(2, Math.round(cssHeight * pixelRatio));
    if (this.lost || (width === this.width && height === this.height)) return;
    const { gl } = this;
    this.canvas.width = this.width = width;
    this.canvas.height = this.height = height;

    for (const old of [this.scene, this.haze, this.sum, ...this.mips]) if (old) freeTarget(gl, old);
    if (this.smooth) freeMultisampled(gl, this.smooth);
    if (this.resolved) freeTarget(gl, this.resolved);
    this.smooth = null;
    this.resolved = null;
    this.scene = target(gl, gl.RGBA16F, width, height);
    this.haze = this.film ? null : target(gl, gl.RGBA16F, Math.ceil(width / 4), Math.ceil(height / 4));
    this.sum = this.film ? target(gl, this.sumFormat, width, height, gl.NEAREST) : null;

    // The widest blur is the same part of the picture at every size.
    const { smallest, weights } = LOOK.bloom;
    const levels = Math.min(8, Math.max(3, Math.round(Math.log2(height / smallest))));
    this.mips = [];
    this.mipWeights = [];
    this.bloomSum = 0;
    for (let i = 0; i < levels; i++) {
      const size = 2 ** (i + 1);
      this.mips.push(target(gl, gl.RGBA16F, Math.max(1, Math.round(width / size)), Math.max(1, Math.round(height / size))));
      const weight = weights[Math.min(weights.length - 1, levels - 1 - i)];
      this.mipWeights.push(weight);
      this.bloomSum += weight;
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  // ---- Drawing ----

  render(time, camera) {
    if (this.lost) return;
    this.drawScene(time, camera, 0, 0);
    this.finish(time);
  }

  beginFrame() {
    if (this.lost) return;
    const { gl } = this;
    this.sum ??= target(gl, this.sumFormat, this.width, this.height, gl.NEAREST);
    this.bind(this.sum);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    this.weightSum = 0;
    this.sumTime = 0;
  }

  addSample(time, camera, weight, jitter) {
    if (this.lost) return;
    const { gl } = this;
    this.drawScene(time, camera, jitter ? jitter[0] : 0, jitter ? jitter[1] : 0);
    this.bind(this.sum);
    this.addLight();
    this.copy(this.scene, weight);
    gl.disable(gl.BLEND);
    this.weightSum += weight;
    this.sumTime = time;
  }

  endFrame() {
    if (this.lost || this.weightSum <= 0) return;
    this.bind(this.scene);
    this.gl.disable(this.gl.BLEND);
    this.copy(this.sum, 1 / this.weightSum);
    this.finish(this.sumTime);
  }

  bind({ framebuffer, width, height }) {
    const { gl } = this;
    gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer);
    gl.viewport(0, 0, width, height);
  }

  addLight() {
    const { gl } = this;
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.FUNC_ADD);
    gl.blendFunc(gl.ONE, gl.ONE);
  }

  /** Makes `name` the current program with `texture` on unit 0; returns its uniforms. */
  use(name, texture) {
    const { gl } = this;
    const { program: p, uniforms } = this.programs[name];
    gl.useProgram(p);
    if (texture) {
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, texture);
    }
    return uniforms;
  }

  fill() {
    const { gl } = this;
    gl.bindVertexArray(this.empty);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  copy(source, gain, shiftX = 0, shiftY = 0) {
    const { gl } = this;
    const u = this.use('copy', source.texture);
    gl.uniform1i(u.uSource, 0);
    gl.uniform1f(u.uGain, gain);
    gl.uniform2i(u.uShift, shiftX, shiftY);
    this.fill();
  }

  /** Lens and time, the same for everything in the scene. */
  useInScene(name, { width, height }) {
    const { gl, frame } = this;
    const u = this.use(name, null);
    // The dust hangs in the room and stays as it is.
    gl.uniformMatrix4fv(u.uViewProj, false, name === 'dust' ? frame.viewProj : this.bodyProj);
    // Together the lines and stars keep their light per area, however small the network gets.
    if (u.uBody) gl.uniform1f(u.uBody, this.body.scale);
    if (u.uShine) gl.uniform1f(u.uShine, this.shine * this.body.scale ** (name === 'nodes' || name === 'halos' ? 0.4 : 1));
    gl.uniform2f(u.uSize, width, height);
    gl.uniform1f(u.uScale, height / PICTURE);
    gl.uniform1f(u.uPx, 0.5 * height * frame.proj[5]);
    gl.uniform1f(u.uFocus, this.focusDistance);
    gl.uniform1f(u.uAperture, this.aperture);
    gl.uniform1f(u.uTime, frame.time);
    gl.uniform1f(u.uReveal, frame.reveal);
    gl.uniform1f(u.uOpening, this.opening ?? -1);
    gl.uniform1f(u.uDim, frame.dim);
    return u;
  }

  useLayer(u, layer) {
    const { gl } = this;
    gl.uniform1f(u.uDensity, layer.density);
    if (u.uBirth) gl.uniform2fv(u.uBirth, layer.born);
    gl.uniform1f(u.uHush, layer.hush);
    gl.uniform1f(u.uBudget, layer.budget);
    gl.uniform2f(u.uDepth, this.nearest, this.depth);
    gl.uniform1f(u.uLeaving, layer.role < 0 ? 1 : 0);
    gl.uniform1f(u.uEvolve, layer.blending ? layer.evolved(this.frame.time) : -1);
    const forging = layer === this.layer && this.isForging;
    if (u.uWeb) gl.uniform1f(u.uWeb, forging ? this.forge.time : this.frame.time);
    if (u.uStruck && forging) gl.uniform4fv(u.uStruck, this.layer.forgeStruck);
    if (u.uGlow) gl.uniform1f(u.uGlow, forging ? 1 + (LOOK.forge.glow - 1) * (1 - smoothstep(...FORGE.steps[8].go, this.forge.time)) : 1);
    if (u.uForge) gl.uniform1f(u.uForge, forging ? 1 : 0);
    if (u.uBack) gl.uniform1f(u.uBack, forging ? 1 - (0.8 * (this.forge.time - FORGE.back[0])) / (FORGE.back[1] - FORGE.back[0]) : 9);
    gl.uniform3fv(u.uFronts, layer.fronts);
    if (u.uBolted) gl.uniform3fv(u.uBolted, layer.bolted);
    gl.uniform3fv(u.uAges, layer.ages);
    gl.uniform3fv(u.uSlowness, layer.slowness);
    if (u.uChosen) gl.uniform1f(u.uChosen, layer.chosenLight);
    if (u.uSpread) gl.uniform3fv(u.uSpread, layer.spreads);
    gl.uniform1i(u.uRows, layer.rows);
    gl.uniform1i(u.uNodes, 0);
    gl.uniform1i(u.uInfo, 1);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, layer.infoTexture);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, layer.nodeTexture);
  }

  /** Draws one kind of line of every layer that shows it. */
  lines(name, part, vertices, size, mode = this.gl.TRIANGLE_STRIP) {
    const { gl } = this;
    const { time } = this.frame;
    const u = this.useInScene(name, size);
    if (u.uCut) gl.uniform4fv(u.uCut, this.cutOut);
    for (let i = 0; i < 2; i++) {
      const layer = i ? this.leaving : this.layer;
      if (!layer || layer[part].count === 0 || (i && layer.isGone(time))) continue;
      this.useLayer(u, layer);
      gl.bindVertexArray(layer[part].vao);
      gl.drawArraysInstanced(mode, 0, vertices, layer[part].count);
    }
  }

  /** The lightning of all moves whose path still glows. */
  drawBolts() {
    const { gl, layer } = this;
    if (!layer) return;
    let u = null;
    for (let m = 0; m < MOVES; m++) {
      const { start, slowness, bolts } = layer.moves[m];
      const age = this.frame.time - start;
      if (bolts.count === 0 || age <= 0 || age > 1.1 * slowness + 6 * LOOK.bolts.glow) continue;
      if (!u) {
        u = this.useInScene('bolts', this.scene);
        this.useLayer(u, layer);
      }
      gl.uniform1f(u.uAge, age);
      gl.bindVertexArray(bolts.vao);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 6, bolts.count);
    }
  }

  setFrame(time, camera, jitterX, jitterY) {
    const { frame, width, height } = this;
    const { view, proj, viewProj } = camera.matrices(width / height);
    frame.view.set(view);
    frame.proj.set(proj);
    frame.viewProj.set(viewProj);
    const dx = (2 * jitterX) / width;
    const dy = (2 * jitterY) / height;
    if (dx !== 0 || dy !== 0) {
      for (let c = 0; c < 16; c += 4) {
        frame.proj[c] += dx * proj[c + 3];
        frame.proj[c + 1] += dy * proj[c + 3];
        frame.viewProj[c] += dx * viewProj[c + 3];
        frame.viewProj[c + 1] += dy * viewProj[c + 3];
      }
    }
    for (let k = 0; k < 3; k++) {
      frame.eye[k] = camera.eye[k];
      frame.right[k] = view[4 * k];
      frame.up[k] = view[4 * k + 1];
      this.forward[k] = -view[4 * k + 2];
    }
    frame.time = time;
    frame.width = width;
    frame.height = height;
    frame.reveal = clamp01(this.reveal);
    frame.dim = this.dimFrom + (this.dimTo - this.dimFrom) * this.focusEase(time);
    this.focusDistance = Math.max(0.1, camera.focusDistance || 10);
    this.aperture = (camera.aperture || 0) * (this.film ? 1 : LOOK.lens.blur) * (1 - smoothstep(LOOK.lens.close, LOOK.lens.far, this.focusDistance)) * (1 - frame.dim);
    this.drawnTogether(frame.viewProj);
    const { scale, at, light } = this.body;
    this.shine = light * smoothstep(...LOOK.body.fades, scale);
    this.nearest = 0;
    this.depth = 1;
    if (this.layer) {
      const { id, home: rest, glided } = this.layer;
      const home = this.layer.evolved(time) < 1 ? glided : rest;
      let near = Infinity;
      let far = 0.5;
      for (let i = 3 * id.star; i < 3 * id.product; i += 3) {
        const w = -(view[2] * home[i] + view[6] * home[i + 1] + view[10] * home[i + 2] + view[14]);
        if (w < near) near = w;
        if (w > far) far = w;
      }
      if (this.isForging) {
        // Near and far are those of the figure, from whatever side it is seen.
        const { time: now } = this.forge;
        const { centre, radius } = figure(now);
        const middle = -(view[2] * centre[0] + view[6] * centre[1] + view[10] * centre[2] + view[14]);
        const k = smoothstep(...FORGE.steps[8].go, now);
        near = middle - radius + (near - middle + radius) * k;
        far = middle + radius + (far - middle - radius) * k;
      }
      if (scale !== 1) {
        const middle = -(view[2] * at[0] + view[6] * at[1] + view[10] * at[2] + view[14]);
        near = middle + (near - middle) * scale;
        far = middle + (far - middle) * scale;
      }
      this.nearest = Math.max(near, 0.5);
      this.depth = Math.max(far - this.nearest, scale);
    }
    const { strength, close, closeFrom } = LOOK.bloom;
    this.bloom = strength * (close + (1 - close) * smoothstep(...closeFrom, this.focusDistance) * (1 - 0.6 * frame.dim));
  }

  uploadLayers() {
    const { gl } = this;
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    gl.activeTexture(gl.TEXTURE0);
    for (let i = 0; i < 2; i++) {
      const layer = i ? this.leaving : this.layer;
      if (!layer || (i && layer.isGone(this.frame.time))) continue;
      if (layer.dirty) layer.collect();
      if (!i && this.isForging) layer.uploadInfo(layer.forgeInfo);
      else if (layer.infoDirty) {
        layer.uploadInfo();
        layer.infoDirty = false;
      }
      gl.bindTexture(gl.TEXTURE_2D, layer.nodeTexture);
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, COLUMNS, DATA_ROWS * layer.rows, gl.RGBA, gl.FLOAT, layer.data);
    }
    if (this.layer) {
      this.stats.liveEdges = this.layer.live;
      this.stats.strongEdges = this.layer.strong.count;
    }
  }

  drawScene(time, camera, jitterX, jitterY) {
    const { gl, frame, scene, haze } = this;
    const light = this.isBorn(time) ? this.body.light : 0;
    if (light > 0) this.update(time);
    this.setFrame(time, camera, jitterX, jitterY);
    const there = light > 0 && this.shine > 0; // else nothing of the network costs anything
    if (there) this.uploadLayers();
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.CULL_FACE);
    gl.disable(gl.SCISSOR_TEST);
    gl.depthMask(true);
    gl.colorMask(true, true, true, true);

    // The faint lines can only be seen together, as a haze: a quarter of the
    // resolution carries it.
    if (haze && there) {
      this.bind(haze);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      this.addLight();
      this.lines('faint', 'faint', this.faintVertices, haze, gl.LINE_STRIP);
    }

    this.bind(scene);
    gl.disable(gl.BLEND);
    this.drawRoom(there);
    this.addLight();
    if (there) this.drawNodes('halos', scene);
    if (this.room > 0) {
      const u = this.useInScene('dust', scene);
      gl.uniform1f(u.uRoom, this.room);
      gl.bindVertexArray(this.empty);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, LOOK.dust.count);
    }
    if (there) {
      this.lines('web', this.isForging ? 'forgeWeb' : 'web', this.webVertices, scene);
      this.drawBolts();
      this.drawNodes('nodes', scene);
    }
    if (light > 0) this.drawPoint();
    this.drawLights();
    gl.disable(gl.BLEND);
    gl.bindVertexArray(null);
    // Lines pass in front of a piece or behind it: where pieces may stand, they are drawn after them.
    const solid = this.solidPass();
    if (solid >= 0) this.passRegion();
    if (there && (solid < 0 || this.region.part < 1)) this.drawLines(solid < 0 ? null : this.region);
    if (this.passes.some(isShown)) this.drawPasses(frame, solid, there);
  }

  /** What is left of the network when `body` draws it together. */
  drawPoint() {
    const { gl, scene, body } = this;
    const light = body.light * (1 - smoothstep(...LOOK.body.comes, body.scale));
    if (light <= 0) return;
    const u = this.use('point', null);
    gl.uniformMatrix4fv(u.uViewProj, false, this.frame.viewProj);
    gl.uniform2f(u.uSize, scene.width, scene.height);
    gl.uniform4f(u.uPoint, body.at[0], body.at[1], body.at[2], (LOOK.body.point * scene.height) / PICTURE);
    gl.uniform1f(u.uLight, light);
    gl.bindVertexArray(this.empty);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  /** The passes that only add light. */
  drawLights() {
    const { gl, frame, scene, lights } = this;
    for (let i = 0; i < lights.length; i++) {
      if (!isShown(lights[i])) continue;
      this.bind(scene);
      this.addLight();
      gl.bindVertexArray(null);
      gl.activeTexture(gl.TEXTURE0);
      lights[i].draw(frame);
      gl.disable(gl.DEPTH_TEST);
      gl.disable(gl.CULL_FACE);
      gl.depthMask(true);
      gl.colorMask(true, true, true, true);
    }
    this.bind(scene);
    this.addLight();
  }

  drawRoom(there) {
    const { gl, frame } = this;
    const u = this.use('room', ((there && this.haze) || this.black).texture);
    gl.uniform1i(u.uHaze, 0);
    gl.uniform1f(u.uActivity, there && this.layer ? this.layer.activity * Math.min(1, 2 * frame.reveal) * this.shine * this.body.scale ** 2 : 0);
    gl.uniform1f(u.uRoom, this.room * (this.opening === null ? 1 : 0.12 + 0.88 * smoothstep(...LOOK.opening.dark, this.opening)));
    gl.uniform1f(u.uTime, frame.time);
    gl.uniform2f(u.uTan, 1 / frame.proj[0], 1 / frame.proj[5]);
    gl.uniform3fv(u.uEye, frame.eye);
    gl.uniform3fv(u.uRight, frame.right);
    gl.uniform3fv(u.uUp, frame.up);
    gl.uniform3fv(u.uForward, this.forward);
    this.fill();
  }

  /** All lines but the haze and the web; not in the part `cut` of the picture. */
  drawLines(cut) {
    const { gl, scene, cutOut } = this;
    cutOut[0] = cut ? cut.x : 0;
    cutOut[1] = cut ? cut.y : 0;
    cutOut[2] = cut ? cut.x + cut.width : 0;
    cutOut[3] = cut ? cut.y + cut.height : 0;
    this.addLight();
    if (!this.haze) this.lines('weak', 'faint', this.weakVertices, scene);
    this.lines('weak', 'weak', this.weakVertices, scene);
    this.lines('strong', 'strong', this.strongVertices, scene);
    cutOut.fill(0);
    gl.disable(gl.BLEND);
    gl.bindVertexArray(null);
  }

  /** The last pass that draws solid things, the one with `bounds`; or -1. */
  solidPass() {
    for (let i = this.passes.length - 1; i >= 0; i--) if (this.passes[i].bounds && isShown(this.passes[i])) return i;
    return -1;
  }

  /** All nodes, or only the halos of squares, stars and products. */
  drawNodes(name, size) {
    const { gl } = this;
    const u = this.useInScene(name, size);
    gl.bindVertexArray(this.empty);
    for (let i = 0; i < 2; i++) {
      const layer = i ? this.leaving : this.layer;
      if (!layer || (i && layer.isGone(this.frame.time))) continue;
      this.useLayer(u, layer);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, name === 'halos' ? layer.id.ring1 : layer.count);
    }
  }

  /**
   * The part of the picture the passes draw into, as fractions of its width and
   * height. A pass can tell by `bounds(time)`, two corners of a box in the scene;
   * one that does not may draw anywhere.
   */
  passRegion() {
    const { region, passes, width, height } = this;
    const m = this.frame.viewProj;
    let left = 1;
    let right = 0;
    let bottom = 1;
    let top = 0;
    for (let i = 0; i < passes.length; i++) {
      if (!isShown(passes[i])) continue;
      const bounds = passes[i].bounds?.(this.frame.time);
      if (!bounds) return this.wholeRegion();
      for (let corner = 0; corner < 8; corner++) {
        const x = bounds[corner & 1][0];
        const y = bounds[(corner >> 1) & 1][1];
        const z = bounds[corner >> 2][2];
        const w = m[3] * x + m[7] * y + m[11] * z + m[15];
        if (w < 0.1) return this.wholeRegion();
        const px = 0.5 + (0.5 * (m[0] * x + m[4] * y + m[8] * z + m[12])) / w;
        const py = 0.5 + (0.5 * (m[1] * x + m[5] * y + m[9] * z + m[13])) / w;
        left = Math.min(left, px);
        right = Math.max(right, px);
        bottom = Math.min(bottom, py);
        top = Math.max(top, py);
      }
    }
    left = clamp01(left);
    bottom = clamp01(bottom);
    region.across = regionSize(clamp01(right) - left, region.across);
    region.up = regionSize(clamp01(top) - bottom, region.up);
    region.part = region.across * region.up;
    if (region.part >= 1) return this.wholeRegion();
    region.width = Math.ceil(width * region.across);
    region.height = Math.ceil(height * region.up);
    region.x = Math.min(Math.floor(left * width), width - region.width);
    region.y = Math.min(Math.floor(bottom * height), height - region.height);
    return region;
  }

  wholeRegion() {
    const { region, width, height } = this;
    region.part = region.across = region.up = 1;
    region.x = region.y = 0;
    region.width = width;
    region.height = height;
    return region;
  }

  /** The passes draw solid things: they get depth, and smooth edges from multisampling. */
  drawPasses(frame, solid, there) {
    const { gl, scene } = this;
    const { x, y, width, height, part } = solid < 0 ? this.wholeRegion() : this.region;
    if (this.smooth?.width !== width || this.smooth.height !== height) {
      if (this.smooth) freeMultisampled(gl, this.smooth);
      if (this.resolved) freeTarget(gl, this.resolved);
      this.smooth = multisampled(gl, gl.RGBA16F, width, height, this.samples);
      this.resolved = part < 1 ? target(gl, gl.RGBA16F, width, height, gl.NEAREST) : null;
    }
    const { smooth, resolved } = this;
    this.bind(smooth);
    this.copy(scene, 1, x, y);
    gl.viewport(-x, -y, frame.width, frame.height);
    gl.bindVertexArray(null);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.clearDepth(1);
    gl.clear(gl.DEPTH_BUFFER_BIT);
    for (let i = 0; i < this.passes.length; i++) {
      if (!isShown(this.passes[i])) continue;
      this.passes[i].draw(frame);
      gl.disable(gl.BLEND);
      gl.disable(gl.DEPTH_TEST);
      gl.disable(gl.CULL_FACE);
      gl.depthMask(true);
      gl.colorMask(true, true, true, true);
      gl.bindVertexArray(null);
      if (i !== solid || !there) continue;
      gl.enable(gl.DEPTH_TEST);
      gl.depthFunc(gl.LEQUAL);
      gl.depthMask(false);
      this.drawLines(null);
      gl.depthMask(true);
      gl.disable(gl.DEPTH_TEST);
    }
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, smooth.framebuffer);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, (resolved ?? scene).framebuffer);
    gl.blitFramebuffer(0, 0, width, height, 0, 0, width, height, gl.COLOR_BUFFER_BIT, gl.NEAREST);
    gl.invalidateFramebuffer(gl.READ_FRAMEBUFFER, this.smoothAttachments);
    if (!resolved) return;
    gl.bindFramebuffer(gl.FRAMEBUFFER, scene.framebuffer);
    gl.viewport(x, y, width, height);
    this.copy(resolved, 1, -x, -y);
  }

  // ---- Bloom and grade ----

  finish(time) {
    const { gl, scene, mips, mipWeights } = this;
    gl.disable(gl.BLEND);
    gl.activeTexture(gl.TEXTURE0);
    let u = this.use('down', null);
    gl.uniform1i(u.uSource, 0);
    for (let i = 0; i < mips.length; i++) {
      const source = i ? mips[i - 1] : scene;
      this.bind(mips[i]);
      gl.bindTexture(gl.TEXTURE_2D, source.texture);
      gl.uniform2f(u.uTexel, 1 / source.width, 1 / source.height);
      gl.uniform1f(u.uFirst, i ? 0 : 1);
      this.fill();
    }
    u = this.use('up', null);
    gl.uniform1i(u.uSource, 0);
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.FUNC_ADD);
    gl.blendFunc(gl.ONE, gl.CONSTANT_ALPHA);
    for (let i = mips.length - 2; i >= 0; i--) {
      const source = mips[i + 1];
      this.bind(mips[i]);
      gl.bindTexture(gl.TEXTURE_2D, source.texture);
      gl.blendColor(0, 0, 0, mipWeights[i]);
      gl.uniform2f(u.uTexel, 1 / source.width, 1 / source.height);
      gl.uniform1f(u.uGain, i === mips.length - 2 ? mipWeights[i + 1] : 1);
      this.fill();
    }
    gl.disable(gl.BLEND);

    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, this.width, this.height);
    u = this.use('grade', scene.texture);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, mips[0].texture);
    gl.uniform1i(u.uScene, 0);
    gl.uniform1i(u.uBloom, 1);
    gl.uniform1f(u.uExposure, this.exposure);
    gl.uniform1f(u.uBloomGain, this.bloom / this.bloomSum);
    gl.uniform1f(u.uAspect, this.width / this.height);
    gl.uniform1ui(u.uSeed, Math.floor(Math.abs(time) * 60) >>> 0);
    this.fill();
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.bindVertexArray(null);
  }
}
