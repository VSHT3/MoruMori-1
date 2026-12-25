// The chessboard and its pieces, drawn as light. Every animation is worked out
// from the time of the frame; nothing here looks at a clock.

import { OPENING, pieceTime } from '../opening.js';
import { BOARD, squarePosition } from '../scene.js';
import { program } from './util.js';
import { EYE, SLIT, makePieces } from './pieces.js';

const LOOK = {
  // seconds
  fade: 0.45,
  promotion: 0.5,
  burst: 1.7,
  markFade: 1.5,
  trailLife: 0.32,
  liftUp: 0.18,
  liftDown: 0.3,
  highlight: 0.45,

  // sizes in scene units
  glass: 4.56 * BOARD.square, // half the width of the slab
  slab: 0.07,
  lift: 0.34,
  hop: 0.14,
  hopPerUnit: 0.035,
  hopKnight: 0.95,
  hopCastle: 1.32, // the rook passes over the king
  lean: 0.13,
  pointSize: 0.0115,
  trailSize: 0.016,
  trailPoints: 520,
  columnWidth: 0.2,
  turn: 0.39, // pieces look a little past the enemy, so knights show their profile

  // light
  dimmed: 0.6, // how much of the board's light a focused star takes away
  whiteBody: [1.0, 0.95, 0.88],
  whiteRim: [0.66, 0.86, 1.0],
  whiteFill: 0.5,
  whiteEdge: 1.05,
  whiteOpacity: 0.62,
  blackBody: [0.13, 0.075, 0.52],
  blackRimA: [0.16, 0.8, 1.0],
  blackRimB: [0.56, 0.3, 1.0],
  blackFill: 0.42,
  blackEdge: 1.25,
  blackOpacity: 0.86,
  points: 0.55,
  pointsMean: 0.013, // the same light spread over the glass: 1200 points to a unit of area, each with its size and shimmer
  reflection: 0.3,
  gold: [1.0, 0.66, 0.22],
  positive: [0.55, 1.0, 0.93],
  negative: [0.6, 0.24, 1.0],
  line: [0.2, 0.66, 0.92],
  grid: 0.42,
  frame: 0.95,
  lightSquare: 0.05,
  darkSquare: 0.006,
  labels: 0.4,
  pool: 0.42,
  trail: 1.5,
  column: 0.42,

  // the opening
  ember: 5.5, // the point of light, and the ends of the line
  emberSize: 0.011,
  emberHalo: 0.3,
  hairline: 1.15,
  hot: [0.82, 0.95, 1.0],
  breath: 1.6, // how far the squares swell when the light first fills them
  dustWide: 0.95, // how far from its piece a grain circles at most
  dustHigh: 1.15, // how far above its place it appears at most
  dustTurn: 1.9, // radians per second
  dustLight: 1.7,
  glint: 0.75,
};

// How all pieces go home one after the other. The gliding ones and those that
// form out of dust each have their own row; so many of a row are on their way
// at a time, from its first on.
const HOME = {
  gliding: [1, 2, 3],
  forming: [1, 2, 3],
  last: 0.75, // what the last of a row takes, against the first
  slowest: 1, // seconds for one of them at most
  hop: 0.1,
  gold: 0.5, // of the light a move carries
  arrival: { rise: 0.14, fade: 0.7, light: 0.4 },
  grain: 0.5, // the dust, against that of the opening: its size, how far around and how high above it goes
  wide: 0.42,
  high: 0.45,
};

// How a piece gathers out of dust, in parts of the time it takes.
const DUST = {
  born: 0.6, // the last grain appears
  landFirst: 0.4,
  landLast: 0.84,
  glass: [0.75, 1.02],
  glint: 0.93, // it starts then and lasts `glintSlope` of the time and `glintLeast` seconds
  glintSlope: 0.1,
  glintLeast: 0.7,
};

const FLOATS = 20; // per instance
const ROOM = 256; // instances of one type: every square leaving and arriving, twice for the mirror
const FLOOR = BOARD.centre[1];

const clamp = (v, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, v));
const mix = (a, b, k) => a + (b - a) * k;
const smoothstep = (a, b, v) => {
  const k = clamp((v - a) / (b - a));
  return k * k * (3 - 2 * k);
};
const easeOut = (k) => 1 - (1 - k) ** 3;
// The trail's shader needs the inverse of this one.
const glideEase = (k) => 0.5 - 0.5 * Math.cos(Math.PI * k);
// Height on the way, 0..1: an arc, or for a `calm` glide a low flat one. The trail's shader has the same.
const arc = (s, calm) => (calm ? 1 - (2 * s - 1) ** 6 : 4 * s * (1 - s));

const glsl = (v) => {
  if (Array.isArray(v)) return `vec3(${v.map(glsl).join(', ')})`;
  return Number.isInteger(v) ? `${v}.0` : String(v);
};

const HEAD = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
const vec3 GOLD = ${glsl(LOOK.gold)};
const vec3 POSITIVE = ${glsl(LOOK.positive)};
const vec3 NEGATIVE = ${glsl(LOOK.negative)};
`;

/**
 * The light of the squares, for every board there is: `p` counts squares from the
 * middle of the page's board and runs on over its neighbours, which lie edge
 * to edge with it. `pixel` is max(fwidth(p), 1e-5).
 */
export const TILE_GLSL = `
const vec3 LINE = ${glsl(LOOK.line)};

float stroke(float d, float width, float pixel) {
  float w = max(width, pixel);
  return (1.0 - smoothstep(0.5 * w, 0.5 * w + pixel, d)) * width / w;
}

vec2 stroke(vec2 d, float width, vec2 pixel) {
  return vec2(stroke(d.x, width, pixel.x), stroke(d.y, width, pixel.y));
}

// The nearest line of each direction. edge is 1 for one that belongs to a frame.
void gridLines(vec2 p, vec2 pixel, vec2 edge, out vec2 core, out vec2 halo) {
  vec2 d = abs(p - round(p));
  core = stroke(d, 0.013, pixel) * mix(vec2(${glsl(LOOK.grid)}), vec2(${glsl(LOOK.frame)}), edge);
  halo = exp(-d * 24.0) * mix(vec2(0.035), vec2(0.1), edge);
}

vec3 gridLight(vec2 p, vec2 pixel) {
  vec2 core, halo;
  gridLines(p, pixel, vec2(0.0), core, halo);
  return LINE * dot(core + halo, vec2(1.0));
}

// graze is pow(1.0 - abs(V.y), 3.0) for the direction V to the eye.
vec3 glassLight(vec2 p, float graze, float time) {
  vec2 cell = floor(p);
  vec2 q = p - cell - 0.5;
  float bright = 1.0 - mod(cell.x + cell.y, 2.0);
  float lip = exp(-(0.5 - max(abs(q.x), abs(q.y))) * 20.0);
  float sheen = pow(0.5 + 0.5 * sin(dot(p, vec2(0.42, 0.27)) - time * 0.23), 10.0);
  float glass = mix(${glsl(LOOK.darkSquare)}, ${glsl(LOOK.lightSquare)}, bright) * (1.0 + 1.6 * graze + 0.7 * sheen);
  return vec3(0.26, 0.62, 0.9) * (glass + 0.05 * lip * bright);
}

// Under a piece: q is -0.5 to 0.5 across its square, stands how much of a white and of a black one is there.
vec3 poolLight(vec2 q, vec2 stands) {
  float r = length(q);
  float pool = max(0.0, 1.0 - 2.0 * r);
  float ring = (r - 0.39) / 0.035;
  float under = pool * pool * 0.9 + pool * 0.25 + exp(-ring * ring) * 0.4;
  return (stands.x * vec3(0.86, 0.95, 1.0) + stands.y * vec3(0.34, 0.36, 1.0)) * under * ${glsl(LOOK.pool)};
}
`;

// Board

const BOARD_VS = `${HEAD}
layout(location = 0) in vec3 aPosition; // squares from the centre, depth 0..1
layout(location = 1) in float aFace;    // 0 top, 1 underside, 2 side
uniform mat4 uViewProj;
uniform vec3 uCentre;
uniform float uEdge;
out vec2 vP;
out float vDepth;
out vec3 vWorld;
flat out float vFace;
void main() {
  // Without its rim the board ends with its squares, where the next one begins.
  vP = uEdge > 0.0 ? aPosition.xz : sign(aPosition.xz) * 4.0;
  vDepth = aPosition.y;
  vFace = aFace;
  vWorld = uCentre + vec3(vP.x * ${glsl(BOARD.square)}, -aPosition.y * ${glsl(LOOK.slab)}, vP.y * ${glsl(BOARD.square)});
  gl_Position = uViewProj * vec4(vWorld, 1.0);
}`;

const BOARD_FS = `${HEAD}${TILE_GLSL}
in vec2 vP;
in float vDepth;
in vec3 vWorld;
flat in float vFace;
uniform vec3 uEye;
uniform float uTime, uGain;
uniform float uGrown;    // of the grid when it draws itself without the opening, 0..1
uniform float uFront;    // how far from the middle the squares are filled
uniform float uBreath;
uniform float uRim;      // how far the outer frame has closed
uniform float uSettled;
uniform float uLabelled;
uniform float uEdge;     // how much there is of everything outside the squares
// The opening's lines, counted from the middle: how long the first one is,
// where those beside it are, how far the ones across have come, and how much
// each still glows.
uniform bool uOpening;
uniform float uLine, uPeel[5], uHeat[5], uCross[5], uTip[5];
uniform vec3 uHover; // file, row from the far side, strength
uniform sampler2D uSquares; // per square: light of a white piece, of a black one, gold, importance
uniform sampler2D uLabels;
out vec4 outColour;
const float RIM = ${glsl(LOOK.glass / BOARD.square)};

float glyph(vec2 cell, vec2 at, vec2 dx, vec2 dy) {
  if (at.x < 0.0 || at.x > 1.0 || at.y < 0.0 || at.y > 1.0) return 0.0;
  const vec2 sheet = vec2(8.0, 2.0);
  return textureGrad(uLabels, (cell + at) / sheet, dx / sheet, dy / sheet).r;
}

float until(float end, float at, float pixel) {
  return clamp((end + 0.006 - at) / pixel + 0.5, 0.0, 1.0);
}

vec3 lineLight(float d, float pixel, float edge, float heat) {
  float core = stroke(d, 0.013, pixel) * (mix(${glsl(LOOK.grid)}, ${glsl(LOOK.frame)}, edge) + ${glsl(LOOK.hairline)} * heat);
  float halo = exp(-d * 24.0) * (mix(0.035, 0.1, edge) + 0.1 * heat);
  return mix(LINE, ${glsl(LOOK.hot)}, min(heat, 1.0)) * (core + halo);
}

vec3 openingLines(vec2 p, vec2 pixel) {
  vec2 a = abs(p);
  vec3 light = vec3(0.0);
  if (uLine > 0.0) {
    // Lines that still lie on each other count once.
    for (int j = 0; j < 5; j++) {
      float edge = j == 4 ? clamp(uPeel[4] - 3.0, 0.0, 1.0) : 0.0;
      light = max(light, lineLight(abs(a.y - uPeel[j]), pixel.y, edge, uHeat[j]));
    }
    light *= until(uLine, a.x, pixel.x);
  }
  int i = int(round(a.x));
  if (i < 5 && uCross[i] > 0.0) {
    float there = uCross[i] - a.y;
    float tip = uTip[i] * exp(-there * there * 9.0);
    light += lineLight(abs(a.x - float(i)), pixel.x, i == 4 ? 1.0 : 0.0, 1.6 * tip) * until(uCross[i], a.y, pixel.y);
  }
  return light;
}

void main() {
  vec2 p = vP;
  vec2 pixel = max(fwidth(p), vec2(1e-5));
  vec2 dx = dFdx(p), dy = dFdy(p);
  float wide = max(pixel.x, pixel.y);
  // Samples of a pixel that lies half beyond the last square still belong to it.
  if (uEdge == 0.0) p = clamp(p, -3.99999, 3.99999);
  float front = uGrown * 8.0;

  vec2 corner = abs(p) - (RIM - 0.1);
  float outer = abs(length(max(corner, 0.0)) + min(max(corner.x, corner.y), 0.0) - 0.1);

  if (vFace > 1.5) {
    vec3 side = LINE * (0.09 * (1.0 - 0.7 * vDepth) + 0.12 * smoothstep(0.85, 1.0, vDepth));
    outColour = vec4(side * uSettled * uEdge * uGain, 0.0);
    return;
  }
  if (vFace > 0.5) {
    outColour = vec4(LINE * 0.12 * stroke(outer, 0.014, wide) * uSettled * uEdge * uGain, 0.0);
    return;
  }

  vec3 V = normalize(uEye - vWorld);
  float graze = pow(1.0 - abs(V.y), 3.0);
  float reach = max(abs(p.x), abs(p.y));
  vec3 light = vec3(0.0);

  if (uOpening) {
    light += openingLines(p, pixel);
  } else {
    // Lines run from the middle of the board outwards.
    vec2 index = round(p);
    vec2 there = front - (abs(p.yx) + 0.6 * abs(index));
    vec2 drawn = smoothstep(0.0, 0.5, there);
    vec2 tip = exp(-there * there * 14.0) * (1.0 - uGrown) * step(0.001, uGrown);
    vec2 onBoard = vec2(until(4.0, abs(p.y), pixel.y), until(4.0, abs(p.x), pixel.x));
    onBoard = reach < 4.0 ? mix(vec2(1.0), onBoard, uEdge) : onBoard * step(abs(index), vec2(4.5)) * uEdge;
    vec2 core, halo;
    gridLines(p, pixel, step(vec2(3.5), abs(index)) * uEdge, core, halo);
    light += LINE * dot((core + halo) * onBoard, drawn);
    light += vec3(0.75, 0.95, 1.0) * dot((core * 5.0 + halo * 4.0) * onBoard, tip);
  }
  // The frame closes from the ends of the first line round to the front and the back.
  float around = atan(abs(p.y), abs(p.x)) / 1.5708;
  light += LINE * stroke(outer, 0.016, wide) * 0.5 * uSettled * uEdge * (1.0 - smoothstep(-0.12, 0.0, around - 1.12 * uRim));

  if (reach < 4.0) {
    vec2 cell = clamp(floor(p + 4.0), 0.0, 7.0);
    vec2 q = p + 3.5 - cell;
    vec4 s = texelFetch(uSquares, ivec2(int(cell.x), 7 - int(cell.y)), 0);
    float open = smoothstep(0.0, 1.6, uFront - length(p));
    float inner = 0.5 - max(abs(q.x), abs(q.y));
    float pool = max(0.0, 1.0 - 2.0 * length(q));
    light += glassLight(p, graze, uTime) * open * (1.0 + uBreath);
    light += poolLight(q, s.rg);

    light += GOLD * s.b * (0.13 + 0.95 * exp(-inner * 13.0) + 0.3 * pool);
    vec3 tone = s.a > 0.0 ? POSITIVE : NEGATIVE * 1.35;
    light += tone * abs(s.a) * (0.1 + 0.62 * exp(-inner * 11.0) + 0.22 * pool);

    vec2 miss = abs(cell - uHover.xy);
    float hover = uHover.z * step(miss.x + miss.y, 0.5);
    light += vec3(0.6, 0.95, 1.0) * hover * (0.05 + 0.75 * exp(-inner * 18.0) + 0.45 * pool * pool);
  } else {
    const float from = 4.05, size = 0.44;
    vec2 cell = floor(p + 4.0);
    vec2 q = (p + 3.5 - cell) / size + 0.5;
    vec2 border = vec2(p.x > 0.0 ? p.x - from : p.x + from + size, p.y > 0.0 ? p.y - from : p.y + from + size) / size;
    float ink = 0.0;
    if (abs(p.x) < 4.0) ink = glyph(vec2(cell.x, 0.0), vec2(q.x, border.y), dx / size, dy / size);
    else if (abs(p.y) < 4.0) ink = glyph(vec2(7.0 - cell.y, 1.0), vec2(border.x, q.y), dx / size, dy / size);
    light += vec3(0.5, 0.8, 1.0) * ink * ${glsl(LOOK.labels)} * uLabelled * uEdge;
  }
  outColour = vec4(light * uGain, 0.0);
}`;

// The point of light the opening begins with; it parts into the two ends of the line.
const EMBER_VS = `${HEAD}
uniform mat4 uViewProj;
uniform vec3 uCentre;
uniform float uReach, uPixels;
flat out vec2 vSize; // of the sprite and of its core, in pixels
void main() {
  vec3 world = uCentre;
  world.x += uReach * (float(gl_VertexID) * 2.0 - 1.0);
  gl_Position = uViewProj * vec4(world, 1.0);
  float scale = uPixels / max(gl_Position.w, 0.01);
  vSize = vec2(clamp(2.0 * ${glsl(LOOK.emberHalo)} * scale, 8.0, 500.0), max(${glsl(LOOK.emberSize)} * scale, 1.1));
  gl_PointSize = vSize.x;
}`;

const EMBER_FS = `${HEAD}
flat in vec2 vSize;
uniform float uLight, uGain;
out vec4 outColour;
void main() {
  float r = length(gl_PointCoord * 2.0 - 1.0);
  if (r > 1.0) discard;
  float core = 0.5 * r * vSize.x / vSize.y;
  float edge = (1.0 - r) * (1.0 - r);
  vec3 light = vec3(1.0, 0.98, 0.95) * exp(-core * core) + ${glsl(LOOK.hot)} * edge * (0.05 / (1.0 + 0.25 * core * core) + 0.006);
  outColour = vec4(light * uLight * uGain, 0.0);
}`;

// Pieces

const PLACE = `
layout(location = 4) in vec4 iPlace;  // position, turn
layout(location = 5) in vec4 iState;  // solid, spread, burst, light of the points
layout(location = 6) in vec4 iTint;   // side, gold, importance, 1 or -1 for the mirror image
layout(location = 7) in vec4 iMotion; // lean x, lean z, gain, seed
layout(location = 8) in vec4 iDust;   // seconds since the piece began to gather out of dust, how long it takes (0: not at all),
                                      // how long its first grain was alone before, how much of the glass is there
uniform mat4 uViewProj;
uniform vec3 uEye;

vec3 turned(vec3 v) {
  float c = cos(iPlace.w), s = sin(iPlace.w);
  return vec3(c * v.x + s * v.z, v.y, c * v.z - s * v.x);
}

vec3 placed(vec3 p) {
  vec3 w = turned(p) + iPlace.xyz;
  w.xz += iMotion.xy * p.y;
  if (iTint.w < 0.0) w.y = ${glsl(2 * FLOOR)} - w.y;
  return w;
}
`;

/** The glass of a piece, for every board there is. */
export const PIECE_GLSL = `
// The bishop's cut. Its place is in the shape as makePieces gives it.
bool pieceCut(vec3 object, int type) {
  vec2 at = object.xy - vec2(${glsl(SLIT.x)}, ${glsl(SLIT.y)});
  const vec2 along = vec2(${glsl(Math.cos(SLIT.angle))}, ${glsl(Math.sin(SLIT.angle))});
  return type == 2 && dot(at, along) > 0.0 && abs(at.y * along.x - at.x * along.y) < ${glsl(SLIT.half)};
}

// Fine rings around it, which climb slowly and are gone where they would be too close to see.
float pieceContour(float y, float time, float seed) {
  float spacing = fwidth(y) * 64.0;
  float contour = abs(fract(y * 64.0 - time * 0.2 + seed * 7.0) - 0.5) * 2.0;
  return smoothstep(0.72, 1.0, contour) * (1.0 - smoothstep(0.18, 0.42, spacing));
}

// Its light, and in alpha how much it hides. height is 0 at the foot and 1 at the
// top. The light is still to be dimmed by mix(1.0, 0.3, inside). dust stands for the
// fine points on the glass where they are not drawn: 1 adds what they shine on average.
// N and V are directions beside the page's board, wherever the piece is shown.
vec4 pieceLight(vec3 N, vec3 V, vec3 object, float height, float contour, int type, bool white, out float form, out float rim, out float inside, float dust) {
  float facing = dot(N, V);
  inside = smoothstep(0.12, 0.3, -facing); // seen through a cut or a dissolving wall
  if (facing < -0.2) N = -N;
  float f = clamp(abs(facing), 0.0, 1.0);

  const vec3 key = normalize(vec3(-0.42, 0.78, 0.46));
  const vec3 network = normalize(vec3(0.95, 0.3, 0.1)); // the side the network stands on
  form = 0.5 + 0.5 * dot(N, key);
  form *= form;
  float side = 0.5 + 0.5 * dot(N, network);
  float shine = pow(max(dot(N, normalize(key + V)), 0.0), 70.0);
  float glint = pow(max(dot(N, normalize(network + V)), 0.0), 28.0);

  // Softer at the very edge, so the outline does not flicker.
  rim = pow(1.0 - f, 2.6) * mix(0.45, 1.0, smoothstep(0.0, 0.16, f));

  vec3 colour;
  float opacity;
  if (white) {
    colour = ${glsl(LOOK.whiteBody)} * ${glsl(LOOK.whiteFill)} * (0.24 + 1.0 * form + 0.12 * height);
    colour += ${glsl(LOOK.whiteRim)} * ${glsl(LOOK.whiteEdge)} * rim;
    colour += vec3(1.0, 0.98, 0.94) * shine * 1.5 + vec3(0.5, 0.85, 1.0) * glint * 0.28;
    colour += vec3(0.55, 0.75, 0.9) * contour * 0.14;
    opacity = ${glsl(LOOK.whiteOpacity)};
  } else {
    colour = ${glsl(LOOK.blackBody)} * ${glsl(LOOK.blackFill)} * (0.3 + 0.95 * form + 0.2 * height);
    vec3 edge = mix(${glsl(LOOK.blackRimB)}, ${glsl(LOOK.blackRimA)}, smoothstep(0.2, 0.85, side * 0.7 + 0.3 * height));
    colour += edge * ${glsl(LOOK.blackEdge)} * rim;
    colour += vec3(0.6, 0.72, 1.0) * shine * 0.7 + ${glsl(LOOK.blackRimA)} * glint * 0.22;
    colour += edge * contour * 0.13;
    opacity = ${glsl(LOOK.blackOpacity)};
  }
  if (type == 1) {
    float eye = length(object.xy - vec2(${glsl(EYE.x)}, ${glsl(EYE.y)})) / 0.0115;
    colour += (white ? vec3(0.6, 0.9, 1.0) : vec3(0.35, 0.9, 1.0)) * exp(-eye * eye) * 0.9;
  }
  vec3 grains = white ? vec3(0.86, 0.935, 0.95) : 0.5 * (${glsl(LOOK.blackRimA)} + ${glsl(LOOK.blackRimB)});
  colour += dust * ${glsl(LOOK.pointsMean)} * grains * smoothstep(-0.02, 0.3, facing) / max(f, 0.2);
  return vec4(colour, opacity);
}
`;

const SHELL_VS = `${HEAD}${PLACE}
layout(location = 0) in vec3 aPosition;
layout(location = 1) in vec3 aNormal;
out vec3 vWorld;
out vec3 vNormal;
out vec3 vObject;
flat out vec4 vState;
flat out vec4 vTint;
flat out vec2 vSelf; // gain, seed
flat out vec4 vDust;
out float vAside;
void main() {
  vObject = aPosition;
  vWorld = placed(aPosition);
  vNormal = turned(aNormal);
  if (iTint.w < 0.0) vNormal.y = -vNormal.y;
  vState = iState;
  vTint = iTint;
  vSelf = iMotion.zw;
  vDust = iDust;
  vAside = vWorld.x - iPlace.x;
  gl_Position = uViewProj * vec4(vWorld, 1.0);
}`;

const SHELL_FS = `${HEAD}${PIECE_GLSL}
in vec3 vWorld;
in vec3 vNormal;
in vec3 vObject;
flat in vec4 vState;
flat in vec4 vTint;
flat in vec2 vSelf;
flat in vec4 vDust;
in float vAside;
uniform vec3 uEye;
uniform float uTime, uGain, uHeight, uSolid, uEdge;
uniform int uType;
uniform bool uDepthOnly;
out vec4 outColour;

float hash(vec3 p) {
  p = fract(p * vec3(0.1031, 0.1137, 0.0973));
  p += dot(p, p.yzx + 19.19);
  return fract((p.x + p.y) * p.z);
}

float noise(vec3 p) {
  vec3 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  vec2 e = vec2(0.0, 1.0);
  return mix(
    mix(mix(hash(i), hash(i + e.yxx), f.x), mix(hash(i + e.xyx), hash(i + e.yyx), f.x), f.y),
    mix(mix(hash(i + e.xxy), hash(i + e.yxy), f.x), mix(hash(i + e.xyy), hash(i + e.yyy), f.x), f.y), f.z);
}

void main() {
  float contour = pieceContour(vObject.y, uTime, vSelf.y);

  vec3 V = normalize(uEye - vWorld);
  bool mirrored = vTint.w < 0.0;
  if (mirrored) {
    // Only where the line of sight goes through the glass.
    if (uEye.y <= ${glsl(FLOOR)} || vWorld.y > ${glsl(FLOOR)}) discard;
    float k = (${glsl(FLOOR)} - uEye.y) / (vWorld.y - uEye.y);
    vec2 hit = abs(mix(uEye.xz, vWorld.xz, k) - vec2(${glsl(BOARD.centre[0])}, ${glsl(BOARD.centre[2])}));
    if (max(hit.x, hit.y) > ${glsl(LOOK.glass)}) discard;
  }
  if (pieceCut(vObject, uType)) discard;
  float burn = 0.0;
  if (vState.x < 0.999) {
    float order = 0.55 * noise(vObject * 34.0 + vSelf.y * 50.0) + 0.45 * vObject.y / uHeight;
    float left = vState.x * 1.12 - order;
    if (left < 0.0) discard;
    burn = (1.0 - smoothstep(0.0, 0.1, left)) * (1.0 - smoothstep(0.85, 1.0, vState.x));
  }
  // Out of dust the glass rises softly from the base.
  float glass = clamp(vDust.w * 1.9 - 0.9 * vObject.y / uHeight, 0.0, 1.0);
  glass *= glass * (3.0 - 2.0 * glass);
  if (glass < 0.01) discard;
  if (uDepthOnly) {
    outColour = vec4(0.0);
    return;
  }

  vec3 N = normalize(vNormal);
  float height = vObject.y / uHeight;
  bool white = vTint.x < 0.5;
  float form, rim, inside;
  vec4 seen = pieceLight(N, V, vObject, height, contour, uType, white, form, rim, inside, 1.0 - uEdge);
  vec3 colour = seen.rgb;
  float opacity = seen.a;

  vec3 tone = vTint.z > 0.0 ? POSITIVE : NEGATIVE * 1.4;
  float weight = clamp(abs(vTint.z), 0.0, 1.0);
  colour = mix(colour, tone * (0.12 + 0.5 * form + 1.5 * rim) + colour * 0.25, 0.85 * weight);
  colour += GOLD * vTint.y * (0.12 + 1.1 * rim);
  colour *= mix(1.0, 0.3, inside);
  colour += (white ? vec3(0.8, 0.95, 1.0) : vec3(0.4, 0.75, 1.0)) * burn * 1.6;
  if (vDust.y > 0.0) {
    // One glint runs up the finished piece.
    float passed = (vDust.x - ${glsl(DUST.glint)} * vDust.y) / (${glsl(DUST.glintSlope)} * vDust.y + ${glsl(DUST.glintLeast)});
    float away = (height + 0.6 * vAside + 0.35 - 1.7 * passed) / 0.13;
    colour += (white ? vec3(1.0, 0.97, 0.92) : vec3(0.45, 0.8, 1.0)) * exp(-away * away) * (0.2 + 0.8 * form + 1.4 * rim) * ${glsl(LOOK.glint)};
  }
  colour *= glass;
  opacity *= glass;

  if (mirrored) {
    float below = ${glsl(FLOOR)} - vWorld.y;
    colour *= uEdge * ${glsl(LOOK.reflection)} * exp(-below * 2.2) * mix(0.35, 1.0, pow(1.0 - abs(V.y), 2.0));
    opacity = 0.0;
  }
  outColour = vec4(colour * vSelf.x * uGain, opacity * uSolid);
}`;

const SPRITE_FS = `${HEAD}
in vec3 vColour;
in float vSharp;
out vec4 outColour;
void main() {
  vec2 q = gl_PointCoord * 2.0 - 1.0;
  float r = dot(q, q);
  if (r > 1.0) discard;
  outColour = vec4(vColour * exp(-vSharp * r) * (1.0 - r), 0.0);
}`;

// A point thinner than the smallest sprite gives its light, not its size.
const SPRITE = `
out vec3 vColour;
out float vSharp;
uniform float uPixels;
float sharpness = 2.2;
void sprite(vec3 world, float size, vec3 colour) {
  gl_Position = uViewProj * vec4(world, 1.0);
  float pixels = size * uPixels / max(gl_Position.w, 0.01);
  float shown = clamp(pixels, 1.8, 48.0);
  gl_PointSize = shown;
  vColour = colour * min(1.0, pixels * pixels / (shown * shown));
  vSharp = sharpness;
}
void noSprite() {
  gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
  gl_PointSize = 1.0;
  vColour = vec3(0.0);
  vSharp = sharpness;
}
`;

const POINTS_VS = `${HEAD}${PLACE}${SPRITE}
layout(location = 0) in vec3 aPosition;
layout(location = 1) in vec3 aNormal;
layout(location = 2) in vec2 aRandom;
uniform float uTime, uGain, uCount, uEdge;
uniform bool uFine; // whether the dust is that of pieces going home
void main() {
  vec4 h = vec4(aRandom, fract(aRandom.x * 91.7 + aRandom.y * 13.3 + iMotion.w), fract(aRandom.y * 57.3 + aRandom.x * 31.9 + iMotion.w * 3.7));
  float b = iState.z;
  float life = pow(max(0.0, 1.0 - b * (1.0 + 0.5 * h.w)), 1.3);
  if (iState.w * life <= 0.001) {
    noSprite();
    return;
  }
  vec3 N = turned(aNormal);
  vec3 world = placed(aPosition);

  // Out of dust: first a single grain, then more and more. They circle the
  // place of the piece and settle, the lowest first.
  float flying = 0.0, lit = 1.0, big = 1.0;
  float seconds = iDust.y;
  if (seconds > 0.0) {
    float n = float(gl_VertexID);
    float rank = n / uCount;
    float start = seconds * ${glsl(DUST.born)} * mix(rank, log(1.0 + n) / log(uCount), 0.6);
    bool speck = gl_VertexID == 0 && iDust.z > 0.0;
    if (speck) start = -iDust.z;
    float land = seconds * (mix(${glsl(DUST.landFirst)}, ${glsl(DUST.landLast)}, pow(rank, 0.8)) + 0.05 * h.x);
    float age = iDust.x - start;
    if (age <= 0.0) {
      noSprite();
      return;
    }
    float flight = land - start;
    float left = clamp(1.0 - age / flight, 0.0, 1.0);
    float hurry = clamp(1.0 - seconds / ${glsl(OPENING.first[1] - OPENING.first[0])}, 0.0, 1.0);
    float room = mix(1.0, 0.6, hurry);
    float wide = speck ? 0.3 : room * ${glsl(LOOK.dustWide)} * mix(0.3, 1.0, sqrt(h.z));
    float high = speck ? 1.5 : room * ${glsl(LOOK.dustHigh)} * mix(0.25, 1.0, h.w);
    if (uFine) {
      wide *= ${glsl(HOME.wide)};
      high *= ${glsl(HOME.high)};
      hurry = 0.0;
    }

    vec2 foot = world.xz - iPlace.xz;
    float loosely = left * left * (3.0 - 2.0 * left);
    float turn = ${glsl(LOOK.dustTurn)} * (1.0 + 1.6 * hurry) * (0.75 + 0.5 * h.y) * flight * pow(left, 1.4);
    float angle = atan(foot.y, foot.x) + turn;
    world.xz = iPlace.xz + mix(length(foot), wide, loosely) * vec2(cos(angle), sin(angle));
    world.y += high * pow(left, 1.5) + 0.035 * loosely * sin(uTime * 1.7 + 6.2832 * h.w);
    flying = smoothstep(0.0, 0.25, left);

    // It comes out of the dark into the light over the board, and flares a little as it lands.
    float dark = exp(-1.1 * max(0.0, world.y - ${glsl(FLOOR)} - 0.6));
    float grain = 1.0 - iDust.w;
    big = mix(1.0, mix(0.75, 1.9, h.x * h.x * h.x) * mix(1.7, 1.1, flying), grain);
    if (uFine) big *= mix(1.0, ${glsl(HOME.grain)}, grain);
    sharpness += 3.5 * grain;
    lit = smoothstep(0.0, min(0.7, 0.4 * flight), age) * mix(1.0, dark, flying);
    lit *= 1.0 + grain * ${glsl(LOOK.dustLight)} * mix(1.1, 1.0, flying);
    if (age > flight) lit *= 1.0 + 1.6 * grain * exp(-5.0 * (age - flight));
    if (speck) {
      big = mix(big, 4.5, flying);
      sharpness += 8.0 * flying;
      lit *= 1.0 + 3.0 * flying;
    }
  }
  float loose = smoothstep(0.0, 1.0, clamp(iState.y * 1.45 - h.x * 0.45, 0.0, 1.0));
  float angle = 6.2832 * h.y + uTime * 0.35 + loose * 1.6;
  world += loose * vec3(cos(angle) * (0.2 + 0.6 * h.z), 1.1 * h.w - 0.12, sin(angle) * (0.2 + 0.6 * h.z));

  float out1 = 1.0 - pow(1.0 - b, 3.0);
  world += N * (0.08 + 0.34 * h.x) * out1;
  world.x += (0.3 + 2.1 * h.y) * b * (0.35 + 0.65 * b);
  world.y += (0.1 + 0.6 * h.z) * b;
  world += 0.13 * b * sin(world.zxy * vec3(5.0, 4.0, 6.0) + 6.2832 * h.w + uTime);

  vec3 V = normalize(uEye - world);
  float loosened = max(max(loose, flying), smoothstep(0.0, 0.05, b));
  float seen = mix(smoothstep(-0.02, 0.3, dot(N, V)), 1.0, loosened);
  seen *= mix(uEdge, 1.0, max(loosened, 1.0 - iDust.w)); // those at rest go with the rim
  float shimmer = 0.5 + 0.5 * sin(uTime * (0.7 + 1.7 * h.z) + 6.2832 * h.w);
  shimmer = 0.4 + 0.9 * shimmer * shimmer * shimmer;

  vec3 colour = iTint.x < 0.5
    ? mix(vec3(0.72, 0.9, 1.0), vec3(1.0, 0.97, 0.9), h.z)
    : mix(${glsl(LOOK.blackRimA)}, ${glsl(LOOK.blackRimB)}, h.z);
  colour = mix(colour, iTint.z > 0.0 ? POSITIVE : NEGATIVE * 1.4, clamp(abs(iTint.z), 0.0, 1.0) * 0.85);
  float hot = b > 0.0 ? exp(-b * 6.0) : 0.0;
  colour = mix(colour, GOLD * 1.5, clamp(0.7 * iTint.y + 0.8 * hot, 0.0, 1.0));

  float light = ${glsl(LOOK.points)} * lit * seen * shimmer * iState.w * life * (1.0 + 1.5 * loosened + 2.0 * hot);
  float size = ${glsl(LOOK.pointSize)} * big * (0.7 + 0.6 * h.w) * (1.0 + 0.9 * loosened);
  sprite(world + V * 0.008, size, colour * light * iMotion.z * uGain);
}`;

const TRAIL_VS = `${HEAD}
uniform mat4 uViewProj;
${SPRITE}
uniform vec3 uFrom, uTo;
uniform bool uCalm;
uniform vec4 uPath; // height of the arc, seconds since the start, seconds it takes, height of the piece
uniform float uTime, uGain;
float random(float n) {
  return fract(sin(float(gl_VertexID) * 12.9898 + n * 78.233) * 43758.5453);
}
void main() {
  float s = (float(gl_VertexID) + random(1.0)) / ${glsl(LOOK.trailPoints)};
  float age = uPath.y - uPath.z * acos(clamp(1.0 - 2.0 * s, -1.0, 1.0)) / 3.14159265;
  if (age <= 0.0) {
    noSprite();
    return;
  }
  float a = random(2.0), b = random(3.0), c = random(4.0);
  vec3 world = mix(uFrom, uTo, s);
  world.y += uPath.x * (uCalm ? 1.0 - pow(abs(2.0 * s - 1.0), 6.0) : 4.0 * s * (1.0 - s)) + 0.03 + a * a * uPath.w * 0.9 - 0.05 * age;
  float angle = 6.2832 * b + age * 1.5;
  world.xz += vec2(cos(angle), sin(angle)) * (0.12 * sqrt(c) + 0.08 * age);
  float flicker = 0.65 + 0.35 * sin(uTime * 9.0 + 6.2832 * b);
  float light = ${glsl(LOOK.trail)} * exp(-age / (${glsl(LOOK.trailLife)} * (0.6 + 0.9 * c))) * smoothstep(0.0, 0.06, age);
  sprite(world, ${glsl(LOOK.trailSize)} * (0.6 + 0.8 * c), GOLD * light * flicker * uGain);
}`;

const COLUMN_VS = `${HEAD}
uniform mat4 uViewProj;
uniform vec3 uEye, uFoot;
uniform float uTall;
out vec2 vAt;
void main() {
  vAt = vec2(float(gl_VertexID & 1) * 2.0 - 1.0, float(gl_VertexID >> 1));
  vec2 to = uEye.xz - uFoot.xz;
  vec2 across = vec2(to.y, -to.x) / max(length(to), 1e-4);
  vec3 world = uFoot;
  world.xz += across * vAt.x * ${glsl(LOOK.columnWidth)};
  world.y += uTall * vAt.y;
  gl_Position = uViewProj * vec4(world, 1.0);
}`;

const COLUMN_FS = `${HEAD}
in vec2 vAt;
uniform float uTime, uGain;
out vec4 outColour;
void main() {
  float x2 = vAt.x * vAt.x;
  float body = exp(-4.0 * x2) * (1.0 - x2);
  float thread = exp(-160.0 * x2) * 0.35;
  float drift = 0.85 + 0.15 * sin(vAt.y * 18.0 - uTime * 2.4);
  float light = (body * drift + thread) * mix(1.0, 0.45, vAt.y) * smoothstep(0.0, 0.04, vAt.y);
  outColour = vec4(vec3(0.55, 0.92, 1.0) * light * ${glsl(LOOK.column)} * uGain, 0.0);
}`;

const WHERE = [0, 0, 0];

/** Square under a point of the scene, or -1. */
function squareAt(x, z) {
  const file = Math.floor((x - BOARD.centre[0]) / BOARD.square + 4);
  const rank = Math.floor(4 - (z - BOARD.centre[2]) / BOARD.square);
  return file >= 0 && file < 8 && rank >= 0 && rank < 8 ? rank * 8 + file : -1;
}

const part = (t, start, seconds) => smoothstep(start, start + seconds, t);

const STANDING = { opening: false, grown: 1, front: 8, breath: 0, rim: 1, settled: 1, labelled: 1 };

/** The grid at a second of the opening. Its last part is timed in fractions of OPENING.grid. */
function openingGrid(seconds) {
  const [begin, end] = OPENING.grid;
  if (seconds >= end) return STANDING;
  const t = (seconds - begin) / (end - begin);
  const line = 4 * smoothstep(...OPENING.line, seconds);
  const starts = [0, 0.22, 0.35, 0.45], lengths = [0.27, 0.18, 0.14, 0.12];
  const cooling = 1 - smoothstep(0.02, 0.5, t);
  const peel = [0], heat = [cooling], cross = [], tip = [];
  for (let i = 0; i < 4; i++) {
    const k = clamp((t - starts[i]) / lengths[i]);
    peel.push(peel[i] + smoothstep(0, 1, k));
    heat.push(Math.max(cooling * 0.8, 0.7 * Math.sin(Math.PI * k)));
  }
  for (let i = 0; i < 5; i++) {
    const k = clamp((t - 0.25 - 0.055 * i) / (0.32 - 0.03 * i));
    cross.push(4 * smoothstep(0, 1, k));
    tip.push(Math.sin(Math.PI * k));
  }
  const rim = part(t, 0.55, 0.2);
  return {
    opening: true, grown: 1, line, peel, heat, cross, tip, rim,
    front: 8 * part(t, 0.66, 0.24),
    breath: LOOK.breath * Math.sin(Math.PI * clamp((t - 0.68) / 0.32)) ** 2,
    settled: rim,
    labelled: part(t, 0.84, 0.16),
  };
}

/** The point of light: how bright, and how far its two halves are from the middle. */
function openingEmber(seconds) {
  const { point, line } = OPENING;
  const apart = smoothstep(...line, seconds);
  const breath = Math.exp(-(((seconds - mix(point, line[0], 0.62)) / 0.3) ** 2));
  const light = part(seconds, point, 0.9) * (1 + 0.9 * breath) * (1 - part(seconds, line[1] - 0.1, 0.9));
  return { light: 0.5 * LOOK.ember * light * (1 + 0.6 * smoothstep(0, 0.2, apart)), reach: 4 * BOARD.square * apart };
}

/** The turn of every square's piece in the opening: White's king, his neighbours outwards, White and Black alternating. */
function openingTurns(board) {
  const side = (black) => {
    const king = board.indexOf(5 + 6 * black);
    const away = (sq) => Math.hypot((sq & 7) - (king & 7), (sq >> 3) - (king >> 3));
    const squares = [];
    board.forEach((code, sq) => {
      if (code >= 0 && code >= 6 === !!black) squares.push(sq);
    });
    return squares.sort((a, b) => away(a) - away(b));
  };
  const [white, black] = [side(0), side(1)];
  const turns = new Int8Array(64).fill(-1);
  let count = 0;
  turns[white.shift()] = count++;
  while (white.length || black.length) {
    for (const squares of [white, black]) if (squares.length) turns[squares.shift()] = count++;
  }
  return { turns, count };
}

/**
 * How the pieces of one position come to stand as in another: a list of
 * { from (-1: out of dust), to, start, seconds, hop }, which takes `duration` seconds at
 * most. `shapes` holds height and radius by type.
 */
function gathering(before, after, duration, shapes) {
  const loose = new Set(), free = new Set();
  for (let sq = 0; sq < 64; sq++) {
    if (before[sq] === after[sq]) continue;
    if (before[sq] >= 0) loose.add(sq);
    if (after[sq] >= 0) free.add(sq);
  }
  const far = (a, b) => Math.hypot((a & 7) - (b & 7), (a >> 3) - (b >> 3));
  const ways = [];
  const pair = (fits) => {
    const pairs = [];
    for (const from of loose) for (const to of free) if (fits(before[from], after[to])) pairs.push({ from, to });
    pairs.sort((a, b) => far(a.from, a.to) - far(b.from, b.to));
    for (const way of pairs) {
      if (!loose.has(way.from) || !free.has(way.to)) continue;
      loose.delete(way.from);
      free.delete(way.to);
      ways.push(way);
    }
  };
  pair((a, b) => a === b);
  // No two alike cross: they change places while that shortens both ways taken together.
  for (let changed = true; changed;) {
    changed = false;
    for (const a of ways) {
      for (const b of ways) {
        if (before[a.from] !== before[b.from]) continue;
        if (far(a.from, b.to) + far(b.from, a.to) > far(a.from, a.to) + far(b.from, b.to) - 1e-6) continue;
        [a.to, b.to] = [b.to, a.to];
        changed = true;
      }
    }
  }
  pair((a, b) => b % 6 === 0 && a - b > 0 && a - b < 5); // promoted
  for (const to of free) ways.push({ from: -1, to });

  // The king and his neighbours first.
  const { turns } = openingTurns(after);
  ways.sort((a, b) => turns[a.to] - turns[b.to]);
  const leaving = new Map(ways.filter(({ from }) => from >= 0).map((way) => [way.from, way]));
  const gliding = [...leaving.values()], forming = ways.filter(({ from }) => from < 0);
  // Whoever stands on a square has to be well on his way before another comes.
  const vacant = (sq) => {
    const way = leaving.get(sq);
    if (!way) return 0;
    return way.start === undefined ? Infinity : way.start + 0.6 * way.seconds;
  };
  const queue = (row, most, begin) => {
    const waiting = [...row], ends = [];
    let start = begin;
    for (let i = 0; i < row.length; i++) {
      const seconds = mix(1, HOME.last, i / row.length);
      const room = most[Math.min(i, most.length - 1)];
      const earliest = Math.max(i ? start + seconds / room : begin, ends[ends.length - room] ?? 0);
      let next = 0;
      for (let k = 1; k < waiting.length; k++) if (Math.max(earliest, vacant(waiting[k].to)) < Math.max(earliest, vacant(waiting[next].to))) next = k;
      const [way] = waiting.splice(next, 1);
      const free = vacant(way.to); // never, if some change places in a circle
      start = free < Infinity ? Math.max(earliest, free) : earliest;
      Object.assign(way, { start, seconds });
      ends.push(start + seconds);
      ends.sort((a, b) => a - b);
    }
    return ends;
  };
  const landed = queue(gliding, HOME.gliding, 0);
  queue(forming, HOME.forming, landed.length ? 1 : 0);

  const pace = Math.min(HOME.slowest, duration / Math.max(...ways.map(({ start, seconds }) => start + seconds)));
  for (const way of ways) {
    way.start *= pace;
    way.seconds *= pace;
  }
  const coming = new Map(ways.map((way) => [way.to, way]));
  for (const way of gliding) way.hop = clearance(way, before, after, leaving, coming, shapes);
  return ways;
}

/** How high a piece has to rise on its way so that it passes over those that stand there then. */
function clearance({ from, to, start, seconds }, before, after, leaving, coming, shapes) {
  const [x, y] = [from & 7, from >> 3];
  const [dx, dy] = [(to & 7) - x, (to >> 3) - y];
  const length = Math.hypot(dx, dy);
  const { radius } = shapes[before[from] % 6];
  let hop = HOME.hop;
  for (let sq = 0; sq < 64; sq++) {
    if (sq === from || sq === to) continue;
    const gone = leaving.get(sq), next = coming.get(sq);
    const old = before[sq] >= 0 && (before[sq] === after[sq] || (gone && gone.start + 0.5 * gone.seconds > start));
    const code = old ? before[sq] : next && next.start < start + seconds ? after[sq] : -1;
    if (code < 0) continue;
    const other = shapes[code % 6];
    const [px, py] = [(sq & 7) - x, (sq >> 3) - y];
    const s = (px * dx + py * dy) / (length * length);
    if (s <= 0 || s >= 1 || Math.hypot(px - s * dx, py - s * dy) * BOARD.square > 0.85 * (radius + other.radius)) continue;
    const near = Math.max(0.1, Math.min(s, 1 - s) - (0.5 * other.radius) / (length * BOARD.square));
    hop = Math.max(hop, other.height * Math.min(1.2, 1 / arc(near, true)));
  }
  return hop;
}

export class BoardPass {
  #gl;
  #programs;
  #pieces;
  #slab;
  #bounds = [[0, 0, 0], [0, 0, 0]];
  #nothing; // vertex array without attributes
  #squareTexture;
  #labelTexture;
  #squares = new Float32Array(64 * 4);

  #board = new Int8Array(64).fill(-1);
  #placed = false;
  #actors = [];
  #marks = [];
  #trails = [];
  #lifts = new Map();
  // One value per square, and how far the colouring is switched on at all.
  // `since` is null until the first frame after a change.
  #importance = { from: new Float32Array(65), to: new Float32Array(65), now: new Float32Array(65), since: null };
  #turns = null; // of the pieces in the opening

  constructor(gl) {
    this.#gl = gl;
    this.reveal = 1;
    this.light = 1; // of everything here; 0 hides it
    /** 1..0: how much there is of the frame, the glass edge, the coordinates, the mirror images and the points resting on the pieces. At 0 the next board can lie edge to edge with this one. */
    this.rim = 1;
    /** Seconds of the opening (src/opening.js), or null: everything stands. While it is set, `reveal` has no say. */
    this.opening = null;
    this.#programs = {
      board: program(gl, BOARD_VS, BOARD_FS),
      ember: program(gl, EMBER_VS, EMBER_FS),
      shell: program(gl, SHELL_VS, SHELL_FS),
      points: program(gl, POINTS_VS, SPRITE_FS),
      trail: program(gl, TRAIL_VS, SPRITE_FS),
      column: program(gl, COLUMN_VS, COLUMN_FS),
    };
    this.#pieces = makePieces().map((shape) => this.#upload(shape));
    this.#slab = this.#makeSlab();
    this.#nothing = gl.createVertexArray();

    this.#squareTexture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, this.#squareTexture);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA32F, 8, 8);
    for (const side of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, side, gl.NEAREST);
    gl.bindTexture(gl.TEXTURE_2D, null);

    this.#labelTexture = gl.createTexture();
    this.#drawLabels();
    /** Resolves once the coordinates are drawn in their own font. */
    this.ready = document.fonts.load('500 36px "Martian Mono"', 'abcdefgh12345678').then(() => this.#drawLabels(), () => {});
  }

  /**
   * Shows a position from `time` on. With the `move` that led to it the piece
   * glides there. With `gather` all pieces go to their new squares one after the
   * other, from any position: a promoted one ends as the pawn it was, one that is
   * missing forms out of dust; `duration` is what the whole takes at most. Otherwise what has changed cross-fades.
   */
  setPosition(position, { time, move = null, gather = false, duration = gather ? 4.5 : 0.7 }) {
    const before = this.#board;
    const after = Int8Array.from(position.board);
    const actors = [];
    const left = new Uint8Array(64); // squares whose old piece has its own animation
    const taken = new Uint8Array(64); // squares whose new piece has one
    this.#marks = [];
    this.#trails = [];

    const mark = (square, start, rise, { fade = LOOK.markFade, light = 1 } = {}) => this.#marks.push({ square, start, rise, fade, light });
    const glide = (from, to, start, seconds, hop, { becomes = -1, calm = false } = {}) => {
      const code = before[from];
      const a = squarePosition(from), b = squarePosition(to);
      const held = this.#lifts.get(from);
      if (held) {
        // From the hand: only the rest of the way is left.
        a.splice(0, 3, ...held.at);
        hop = 0;
        seconds *= clamp(Math.hypot(b[0] - a[0], b[2] - a[2]) / (2 * BOARD.square), 0.4, 1);
      }
      const path = { a, b, hop, start, seconds: Math.max(seconds, 1e-3), from, calm };
      const end = start + path.seconds;
      actors.push(actor(code, to, { path, gone: becomes < 0 ? Infinity : end, fade: LOOK.promotion }));
      if (becomes >= 0) actors.push(actor(becomes, to, { born: end, fade: LOOK.promotion }));
      this.#trails.push({ ...path, tall: this.#pieces[code % 6].height });
      left[from] = 1;
      taken[to] = 1;
      return path;
    };

    const fits = move && before[move.from] >= 0 && after[move.to] >= 0 && after[move.from] !== before[move.from];
    if (fits) {
      const type = before[move.from] % 6;
      const units = Math.hypot((move.to & 7) - (move.from & 7), (move.to >> 3) - (move.from >> 3)) * BOARD.square;
      const hop = type === 1 ? LOOK.hopKnight : LOOK.hop + LOOK.hopPerUnit * units;
      const becomes = after[move.to] === before[move.from] ? -1 : after[move.to];
      const path = glide(move.from, move.to, time, move.castle ? duration * 0.75 : duration, hop, { becomes });
      if (move.castle) {
        const { from, to } = move.castle;
        glide(from, to, time + duration * 0.25, duration * 0.75, LOOK.hopCastle);
        mark(from, time, 0.12);
        mark(to, time + duration * 0.6, duration * 0.4);
      }
      if (move.captured >= 0 && before[move.captureSquare] >= 0) {
        const square = move.captureSquare;
        actors.push(actor(before[square], square, { gone: time + path.seconds * 0.66, burst: true }));
        left[square] = 1;
      }
      mark(move.from, time, 0.12);
      mark(move.to, time + path.seconds * 0.5, path.seconds * 0.5);
    } else if (gather) {
      const { rise, ...arrival } = HOME.arrival;
      for (const { from, to, start, seconds, hop } of gathering(before, after, duration, this.#pieces)) {
        if (from < 0) {
          actors.push(actor(after[to], to, { born: time + start, fade: seconds, dust: true }));
          taken[to] = 1;
          continue;
        }
        glide(from, to, time + start, seconds, hop, { becomes: after[to] === before[from] ? -1 : after[to], calm: true });
        mark(to, time + start + seconds - rise, rise, arrival);
      }
    } else {
      // A piece let go somewhere else than on a legal move still comes from the hand.
      for (const from of this.#lifts.keys()) {
        const code = before[from];
        if (after[from] === code) continue;
        const places = [];
        for (let sq = 0; sq < 64; sq++) if (after[sq] === code && before[sq] !== code) places.push(sq);
        if (places.length !== 1 || taken[places[0]]) continue;
        glide(from, places[0], time, duration, 0);
        mark(from, time, 0.12);
        mark(places[0], time, 0.2);
      }
    }

    for (let sq = 0; sq < 64; sq++) {
      const stays = before[sq] === after[sq] && !left[sq] && !taken[sq];
      if (before[sq] >= 0 && !left[sq] && !stays) actors.push(actor(before[sq], sq, { gone: time }));
      if (after[sq] >= 0 && !taken[sq]) actors.push(actor(after[sq], sq, stays || !this.#placed ? {} : { born: time }));
      if (!stays) this.#lifts.delete(sq);
    }
    this.#actors = actors;
    this.#board = after;
    this.#turns = null;
    this.#placed = true;
  }

  hold(square, worldPoint) {
    const wanted = square >= 0 && this.#board[square] >= 0 ? square : -1;
    for (const [sq, lift] of this.#lifts) {
      if (sq === wanted || !lift.engaged) continue;
      lift.engaged = false;
      lift.since = null;
      lift.from = [...lift.at];
      lift.glowFrom = lift.glow;
    }
    if (wanted < 0) return;
    let lift = this.#lifts.get(wanted);
    if (!lift?.engaged) {
      const standing = this.#actors.find((a) => a.square === wanted && a.gone === Infinity);
      const at = lift?.at ?? standing?.at ?? squarePosition(wanted);
      lift = { engaged: true, since: null, from: [...at], at: [...at], target: null, glow: lift?.glow ?? 0, glowFrom: lift?.glow ?? 0 };
      this.#lifts.set(wanted, lift);
    }
    const home = squarePosition(wanted);
    const range = LOOK.glass + 1;
    lift.target = [
      worldPoint ? clamp(worldPoint[0], BOARD.centre[0] - range, BOARD.centre[0] + range) : home[0],
      FLOOR + LOOK.lift,
      worldPoint ? clamp(worldPoint[2], BOARD.centre[2] - range, BOARD.centre[2] + range) : home[2],
    ];
  }

  highlight(options) {
    const squares = options?.squares ?? null;
    const values = this.#importance;
    const to = new Float32Array(65);
    if (squares) {
      to[64] = 1;
      for (const [square, strength] of squares) to[square] = clamp(strength, -1, 1);
    }
    if (to.every((v, i) => v === values.to[i])) return;
    values.from.set(values.now);
    values.to = to;
    values.since = null;
  }

  rayToSquare(origin, direction) {
    const [ox, oy, oz] = origin;
    const [dx, dy, dz] = direction;
    const farthest = 60 / (Math.hypot(dx, dy, dz) || 1);
    // A line of sight that misses the plane ends somewhere far along it.
    let plane = dy ? (FLOOR - oy) / dy : -1;
    const meets = plane > 0 && plane < farthest;
    if (!meets) plane = farthest;
    const point = [ox + dx * plane, FLOOR, oz + dz * plane];

    let square = meets ? squareAt(point[0], point[2]) : -1;
    // With a piece in the hand only the squares count.
    for (const lift of this.#lifts.values()) if (lift.engaged) return { square, point };

    let nearest = Infinity;
    for (let sq = 0; sq < 64; sq++) {
      if (this.#board[sq] < 0) continue;
      const { height, radius } = this.#pieces[this.#board[sq] % 6];
      squarePosition(sq, WHERE);
      const x = ox - WHERE[0], z = oz - WHERE[2];
      const a = dx * dx + dz * dz, b = x * dx + z * dz, c = x * x + z * z - (radius * 0.92) ** 2;
      let enter = 0, leave = Infinity;
      if (a > 1e-12) {
        const root = b * b - a * c;
        if (root <= 0) continue;
        enter = (-b - Math.sqrt(root)) / a;
        leave = (-b + Math.sqrt(root)) / a;
      } else if (c > 0) continue;
      if (dy) {
        const low = (FLOOR - oy) / dy, high = (FLOOR + height - oy) / dy;
        enter = Math.max(enter, Math.min(low, high));
        leave = Math.min(leave, Math.max(low, high));
      } else if (oy < FLOOR || oy > FLOOR + height) continue;
      if (enter > leave || leave < 0 || enter >= nearest) continue;
      nearest = enter;
      square = sq;
    }
    return { square, point };
  }

  /**
   * Two corners of a box in the scene that everything drawn at `time` stays in.
   * The reaches of the loose and blown points are those in POINTS_VS. The mirror
   * images need no room: they are only seen through the slab.
   */
  bounds(time) {
    const margin = 0.15; // for leaning, floating and the size of the points
    const outermost = 3.5 * BOARD.square;
    let tall = 0, wide = 0;
    for (const { height, radius } of this.#pieces) {
      tall = Math.max(tall, height);
      wide = Math.max(wide, radius);
    }
    const { opening } = this;
    let side = LOOK.glass, right = LOOK.glass, up = tall, loose = opening === null && this.reveal < 1;
    if (opening !== null && opening < OPENING.pieces[1] + 3) {
      side = Math.max(side, outermost + Math.max(wide, LOOK.dustWide));
      up = tall + LOOK.dustHigh;
    }

    for (const { born, gone, fade, burst } of this.#actors) {
      if (time < born + fade) loose = true;
      if (time < gone || time > gone + (burst ? LOOK.burst : fade)) continue;
      loose = true;
      if (!burst) continue;
      right = Math.max(right, outermost + wide + 0.42 + 2.4 + 0.13);
      up = Math.max(up, tall + 0.42 + 0.7 + 0.13);
    }
    if (loose) {
      side = Math.max(side, outermost + wide + 0.8);
      up = Math.max(up, tall + 0.98);
    }
    for (const { a, hop, start, seconds } of this.#trails) {
      if (time > start + seconds + 6 * LOOK.trailLife) continue;
      const from = Math.max(Math.abs(a[0] - BOARD.centre[0]), Math.abs(a[2] - BOARD.centre[2]));
      side = Math.max(side, from + wide + 0.3);
      up = Math.max(up, tall + hop + Math.max(0, a[1] - FLOOR));
    }
    if (this.#lifts.size) {
      side = Math.max(side, LOOK.glass + 1 + wide + (loose ? 0.8 : 0));
      up = Math.max(up, tall + LOOK.lift + (loose ? 0.98 : 0));
    }

    const [low, high] = this.#bounds;
    low[0] = BOARD.centre[0] - side - margin;
    low[1] = FLOOR - LOOK.slab - margin;
    low[2] = BOARD.centre[2] - side - margin;
    high[0] = BOARD.centre[0] + Math.max(side, right) + margin;
    high[1] = FLOOR + up + margin;
    high[2] = BOARD.centre[2] + side + margin;
    return this.#bounds;
  }

  draw(frame) {
    if (this.light <= 0 || (this.opening === null ? this.reveal <= 0 : this.opening < OPENING.point)) return;
    const gl = this.#gl;
    const { time } = frame;
    this.#updateImportance(time);
    this.#updateLifts(time);
    this.#updatePieces(time);
    this.#updateMarks(time);

    const attention = this.#importance.now[64];
    const gain = this.light * (1 - LOOK.dimmed * clamp(frame.dim ?? 0) * (1 - attention));
    const pixels = frame.proj[5] * frame.height * 0.5;
    const use = ({ program: handle, uniforms }) => {
      gl.useProgram(handle);
      gl.uniformMatrix4fv(uniforms.uViewProj, false, frame.viewProj);
      gl.uniform3fv(uniforms.uEye, frame.eye);
      gl.uniform1f(uniforms.uTime, time);
      gl.uniform1f(uniforms.uGain, gain);
      gl.uniform1f(uniforms.uPixels, pixels);
      return uniforms;
    };

    gl.clear(gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.FUNC_ADD);
    // Alpha is how much a piece hides of what is behind it; the target keeps its own.
    gl.blendFuncSeparate(gl.ONE, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE);

    let u = use(this.#programs.board);
    this.#drawBoard(u, time);
    if (this.opening !== null) this.#drawEmber(use);

    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    u = use(this.#programs.shell);
    gl.uniform1f(u.uSolid, this.light);
    gl.uniform1f(u.uEdge, this.rim);
    const images = this.rim > 0 ? 2 : 1; // with the mirror's or without
    for (const depthOnly of [true, false]) {
      gl.uniform1i(u.uDepthOnly, depthOnly ? 1 : 0);
      gl.colorMask(!depthOnly, !depthOnly, !depthOnly, !depthOnly);
      gl.depthMask(depthOnly);
      this.#pieces.forEach((piece, type) => {
        if (!piece.count) return;
        gl.uniform1i(u.uType, type);
        gl.uniform1f(u.uHeight, piece.height);
        gl.bindVertexArray(piece.shell);
        gl.drawElementsInstanced(gl.TRIANGLES, piece.indexCount, gl.UNSIGNED_INT, 0, piece.count * images);
      });
    }

    const { uCount, uEdge, uFine } = use(this.#programs.points);
    gl.uniform1f(uEdge, this.rim);
    gl.uniform1i(uFine, this.opening === null ? 1 : 0);
    for (const piece of this.#pieces) {
      if (!piece.count || (this.rim <= 0 && !piece.loose)) continue;
      gl.uniform1f(uCount, piece.pointCount);
      gl.bindVertexArray(piece.cloud);
      gl.drawArraysInstanced(gl.POINTS, 0, piece.pointCount, piece.count);
    }

    gl.bindVertexArray(this.#nothing);
    this.#drawTrails(use, time, gain);
    this.#drawColumns(use, gain);

    gl.bindVertexArray(null);
    gl.depthMask(true);
    gl.depthFunc(gl.LESS);
    gl.disable(gl.DEPTH_TEST);
    gl.blendFunc(gl.ONE, gl.ONE);
    gl.disable(gl.BLEND);
  }

  // Drawing

  #drawBoard(u, time) {
    const gl = this.#gl;
    gl.uniform3fv(u.uCentre, BOARD.centre);
    const grown = clamp(this.reveal / 0.5);
    const settled = smoothstep(0.6, 1, grown);
    const grid = this.opening === null ? { ...STANDING, grown, front: 8 * grown, settled, labelled: settled } : openingGrid(this.opening);
    gl.uniform1i(u.uOpening, grid.opening ? 1 : 0);
    gl.uniform1f(u.uGrown, grid.grown);
    gl.uniform1f(u.uFront, grid.front);
    gl.uniform1f(u.uBreath, grid.breath);
    gl.uniform1f(u.uRim, grid.rim);
    gl.uniform1f(u.uSettled, grid.settled);
    gl.uniform1f(u.uLabelled, grid.labelled);
    gl.uniform1f(u.uEdge, this.rim);
    if (grid.opening) {
      gl.uniform1f(u.uLine, grid.line);
      gl.uniform1fv(u.uPeel, grid.peel);
      gl.uniform1fv(u.uHeat, grid.heat);
      gl.uniform1fv(u.uCross, grid.cross);
      gl.uniform1fv(u.uTip, grid.tip);
    }
    let hover = [-1, -1, 0];
    for (const lift of this.#lifts.values()) {
      const square = squareAt(lift.at[0], lift.at[2]);
      if (square >= 0 && lift.glow >= hover[2]) hover = [square & 7, 7 - (square >> 3), lift.glow];
    }
    gl.uniform3fv(u.uHover, hover);
    gl.uniform1i(u.uSquares, 0);
    gl.uniform1i(u.uLabels, 1);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.#labelTexture);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.#squareTexture);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 8, 8, gl.RGBA, gl.FLOAT, this.#squares);
    gl.bindVertexArray(this.#slab.array);
    if (this.rim > 0) gl.drawArrays(gl.TRIANGLES, 0, this.#slab.count);
    else gl.drawArrays(gl.TRIANGLES, this.#slab.count - 6, 6); // the upper face, which comes last
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, null);
  }

  #drawEmber(use) {
    const { light, reach } = openingEmber(this.opening);
    if (light <= 0) return;
    const gl = this.#gl;
    const u = use(this.#programs.ember);
    gl.uniform3fv(u.uCentre, BOARD.centre);
    gl.uniform1f(u.uReach, reach);
    gl.uniform1f(u.uLight, light);
    gl.bindVertexArray(this.#nothing);
    gl.drawArrays(gl.POINTS, 0, 2);
  }

  #drawTrails(use, time, gain) {
    const gl = this.#gl;
    const live = this.#trails.filter(({ start, seconds }) => time > start && time < start + seconds + 6 * LOOK.trailLife);
    if (!live.length) return;
    const u = use(this.#programs.trail);
    for (const { a, b, hop, start, seconds, tall, calm } of live) {
      gl.uniform1i(u.uCalm, calm ? 1 : 0);
      gl.uniform1f(u.uGain, gain * (calm ? HOME.gold : 1));
      gl.uniform3fv(u.uFrom, a);
      gl.uniform3fv(u.uTo, b);
      gl.uniform4f(u.uPath, hop, time - start, seconds, tall);
      gl.drawArrays(gl.POINTS, 0, LOOK.trailPoints);
    }
  }

  #drawColumns(use, gain) {
    const gl = this.#gl;
    if (!this.#lifts.size) return;
    const u = use(this.#programs.column);
    for (const { at, glow } of this.#lifts.values()) {
      if (glow <= 0) continue;
      gl.uniform3f(u.uFoot, at[0], FLOOR, at[2]);
      gl.uniform1f(u.uTall, at[1] - FLOOR + 0.05);
      gl.uniform1f(u.uGain, gain * glow);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }
  }

  // State of the moment

  #updateImportance(time) {
    const values = this.#importance;
    values.since ??= time;
    const k = easeOut(clamp((time - values.since) / LOOK.highlight));
    for (let i = 0; i < 65; i++) values.now[i] = mix(values.from[i], values.to[i], k);
  }

  #updateLifts(time) {
    for (const [square, lift] of this.#lifts) {
      lift.since ??= time;
      const k = easeOut(clamp((time - lift.since) / (lift.engaged ? LOOK.liftUp : LOOK.liftDown)));
      if (!lift.engaged && k >= 1) {
        this.#lifts.delete(square);
        continue;
      }
      const target = lift.engaged ? lift.target : squarePosition(square, WHERE);
      for (let n = 0; n < 3; n++) lift.at[n] = mix(lift.from[n], target[n], k);
      lift.glow = mix(lift.glowFrom, lift.engaged ? 1 : 0, k);
    }
  }

  #updateMarks(time) {
    for (const { square, start, rise, fade, light } of this.#marks) {
      const age = time - start;
      if (age <= 0) continue;
      const gold = age < rise ? smoothstep(0, rise, age) : 1 - smoothstep(0, fade, age - rise);
      const at = square * 4 + 2;
      this.#squares[at] = Math.max(this.#squares[at], light * gold);
    }
  }

  /** Fills the instances of every type and the light on the squares. */
  #updatePieces(time) {
    const gl = this.#gl;
    const importance = this.#importance.now;
    const attention = importance[64];
    const squares = this.#squares;
    squares.fill(0);
    const { opening } = this;
    const reveal = opening === null ? this.reveal : 1;
    if (opening !== null) this.#turns ??= openingTurns(this.#board);
    for (let sq = 0; sq < 64; sq++) squares[sq * 4 + 3] = importance[sq] * smoothstep(0.3, 0.6, reveal);
    for (const piece of this.#pieces) {
      piece.count = 0;
      piece.loose = false; // whether any of its points are on their way
    }

    for (const actor of this.#actors) {
      const { code, square, path, born, gone, fade, burst, dust, seed, at } = actor;
      let solid = 1, spread = 0, blown = 0, points = 1;

      if (born > -Infinity && !dust) {
        const k = clamp((time - born) / fade);
        if (k <= 0) continue;
        solid = smoothstep(0.15, 1, k);
        spread = 0.45 * (1 - k) ** 2;
        points = smoothstep(0, 0.35, k);
      }
      if (time > gone) {
        const k = (time - gone) / (burst ? LOOK.burst : fade);
        if (k >= 1) continue;
        if (burst) {
          solid = 1 - clamp((time - gone) / 0.16);
          blown = k;
        } else {
          solid *= 1 - smoothstep(0, 0.75, k);
          spread = Math.max(spread, 0.45 * k * k);
          points *= 1 - smoothstep(0.2, 1, k);
        }
      }
      // From a1 to h8, one after the other.
      const turn = ((square & 7) + (square >> 3)) / 14;
      const arrived = clamp((reveal - 0.22 - 0.42 * turn) / 0.36);
      if (arrived <= 0) continue;
      solid *= smoothstep(0.5, 1, arrived);
      spread = Math.max(spread, 1 - smoothstep(0, 0.85, arrived));
      points *= smoothstep(0, 0.25, arrived);

      let age = 0, forming = 0, alone = 0, glass = 1;
      if (opening !== null || dust) {
        let start = born, seconds = fade;
        if (opening !== null) {
          const number = this.#turns.turns[square];
          ({ start, seconds } = pieceTime(number, this.#turns.count));
          if (number === 0) alone = start - OPENING.speck;
        }
        age = (opening ?? time) - start;
        if (age <= -alone) continue;
        if (age < (DUST.glint + DUST.glintSlope) * seconds + DUST.glintLeast) {
          forming = seconds;
          glass = clamp((age / seconds - DUST.glass[0]) / (DUST.glass[1] - DUST.glass[0]));
        }
      }

      let gold = 0, leanX = 0, leanZ = 0, travelled = 1;
      squarePosition(square, at);
      const lift = gone === Infinity ? this.#lifts.get(square) : undefined;
      if (lift) {
        at[0] = lift.at[0];
        at[1] = lift.at[1] + 0.012 * lift.glow * Math.sin(time * 2.1);
        at[2] = lift.at[2];
      } else if (path) {
        const { a, b, hop, start, seconds, calm } = path;
        const k = clamp((time - start) / seconds);
        const s = travelled = glideEase(k);
        const speed = Math.sin(Math.PI * k);
        for (let n = 0; n < 3; n++) at[n] = mix(a[n], b[n], s);
        at[1] += hop * arc(s, calm);
        const length = Math.hypot(b[0] - a[0], b[2] - a[2]) || 1;
        leanX = (-LOOK.lean * speed * (b[0] - a[0])) / length;
        leanZ = (-LOOK.lean * speed * (b[2] - a[2])) / length;
        gold = 0.7 * speed * (calm ? HOME.gold : 1);
      }

      const black = code >= 6 ? 1 : 0;
      const type = code % 6;
      const strength = importance[square];
      const own = 1 - 0.55 * attention * (1 - Math.abs(strength));

      if (lift) {
        const below = squareAt(at[0], at[2]);
        if (below >= 0) squares[below * 4 + black] += solid * glass * own * mix(1, 0.3, lift.glow);
      } else {
        if (path) squares[path.from * 4 + black] += solid * glass * own * (1 - travelled);
        squares[square * 4 + black] += solid * glass * own * travelled;
      }

      const piece = this.#pieces[type];
      piece.loose ||= spread > 0 || blown > 0 || forming > 0;
      const o = piece.count++ * FLOATS;
      const data = piece.data;
      data[o] = at[0];
      data[o + 1] = at[1];
      data[o + 2] = at[2];
      data[o + 3] = type === 5 ? 0 : LOOK.turn + black * Math.PI;
      data[o + 4] = solid;
      data[o + 5] = spread;
      data[o + 6] = blown;
      data[o + 7] = points;
      data[o + 8] = black;
      data[o + 9] = gold;
      data[o + 10] = strength;
      data[o + 11] = 1;
      data[o + 12] = leanX;
      data[o + 13] = leanZ;
      data[o + 14] = own;
      data[o + 15] = seed;
      data[o + 16] = age;
      data[o + 17] = forming;
      data[o + 18] = alone;
      data[o + 19] = glass;
    }

    // The mirror images follow the pieces, so that the points can leave them out.
    for (const { count, data, instances } of this.#pieces) {
      if (!count) continue;
      const size = count * FLOATS;
      data.copyWithin(size, 0, size);
      for (let i = 0; i < count; i++) data[size + i * FLOATS + 11] = -1;
      gl.bindBuffer(gl.ARRAY_BUFFER, instances);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, data, 0, size * 2);
    }
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
  }

  // Setting up

  #upload({ vertices, indices, points, height, radius }) {
    const gl = this.#gl;
    const data = new Float32Array(ROOM * FLOATS);
    const instances = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, instances);
    gl.bufferData(gl.ARRAY_BUFFER, data.byteLength, gl.DYNAMIC_DRAW);

    const build = (source, sizes) => {
      const array = gl.createVertexArray();
      gl.bindVertexArray(array);
      gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
      gl.bufferData(gl.ARRAY_BUFFER, source, gl.STATIC_DRAW);
      const stride = sizes.reduce((a, b) => a + b, 0) * 4;
      let offset = 0;
      sizes.forEach((size, location) => {
        gl.enableVertexAttribArray(location);
        gl.vertexAttribPointer(location, size, gl.FLOAT, false, stride, offset);
        offset += size * 4;
      });
      gl.bindBuffer(gl.ARRAY_BUFFER, instances);
      for (let i = 0; i < FLOATS / 4; i++) {
        gl.enableVertexAttribArray(4 + i);
        gl.vertexAttribPointer(4 + i, 4, gl.FLOAT, false, FLOATS * 4, i * 16);
        gl.vertexAttribDivisor(4 + i, 1);
      }
      return array;
    };
    const shell = build(vertices, [3, 3]);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, indices, gl.STATIC_DRAW);
    const cloud = build(points, [3, 3, 2]);
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    return { shell, cloud, instances, data, count: 0, loose: false, indexCount: indices.length, pointCount: points.length / 8, height, radius };
  }

  #makeSlab() {
    const gl = this.#gl;
    const e = LOOK.glass / BOARD.square, wide = e + 0.1;
    const data = [];
    const quad = (face, ...corners) => {
      for (const i of [0, 1, 2, 0, 2, 3]) data.push(...corners[i], face);
    };
    const flat = (face, r, y) => quad(face, [-r, y, -r], [r, y, -r], [r, y, r], [-r, y, r]);
    flat(1, wide, 1);
    const ring = [[-e, -e], [e, -e], [e, e], [-e, e]];
    ring.forEach(([x, z], i) => {
      const [x2, z2] = ring[(i + 1) % 4];
      quad(2, [x, 0, z], [x2, 0, z2], [x2, 1, z2], [x, 1, z]);
    });
    flat(0, wide, 0);

    const array = gl.createVertexArray();
    gl.bindVertexArray(array);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 16, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 1, gl.FLOAT, false, 16, 12);
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    return { array, count: data.length / 4 };
  }

  /** Letters in the upper row, digits in the lower one, eight cells each. */
  #drawLabels() {
    const gl = this.#gl;
    const cell = 64;
    const canvas = document.createElement('canvas');
    canvas.width = cell * 8;
    canvas.height = cell * 2;
    const pen = canvas.getContext('2d');
    pen.fillStyle = '#000';
    pen.fillRect(0, 0, canvas.width, canvas.height);
    pen.fillStyle = '#fff';
    pen.font = '500 36px "Martian Mono", ui-sans-serif, sans-serif';
    pen.textAlign = 'center';
    pen.textBaseline = 'alphabetic';
    ['abcdefgh', '12345678'].forEach((row, y) => {
      [...row].forEach((letter, x) => pen.fillText(letter, (x + 0.5) * cell, y * cell + 45));
    });
    gl.bindTexture(gl.TEXTURE_2D, this.#labelTexture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, gl.RED, gl.UNSIGNED_BYTE, canvas);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.bindTexture(gl.TEXTURE_2D, null);
  }
}

/**
 * One piece on its way: `born` and `gone` are the times it appears (as a
 * whole, or out of `dust`) and leaves (dissolving, or bursting into points),
 * `path` the glide that brings it here.
 */
function actor(code, square, { path = null, born = -Infinity, gone = Infinity, fade = LOOK.fade, burst = false, dust = false }) {
  return { code, square, path, born, gone, fade, burst, dust, seed: ((square * 37 + code * 11) % 64) / 64, at: squarePosition(square) };
}
