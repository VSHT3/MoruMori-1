// The endless plane of boards: one connected sheet of squares to all sides, on
// it game beside game, every board the same way round. Close by they are the
// page's own glass and pieces (board.js, pieces.js); from farther away every
// piece is a point of light, and at last every board, which field.js draws.
//
// Everything is worked out in the measures of the page's own board, in whose
// place the first tile lies: x to the right, y up, z towards White. `grid` says
// where all of it really is and how large.

import { Position } from '../chess.js';
import { BOARD } from '../scene.js';
import { PIECE_GLSL, TILE_GLSL } from './board.js';
import { LEAVE_GLSL, leaving } from './field.js';
import { makePieces } from './pieces.js';
import { program, smoothstep } from './util.js';

const LOOK = {
  // Widths of a board in pixels of a picture 900 high, between which things turn
  // into others. Lines and squares go by how narrow the board looks across them,
  // which in a flat view is much less.
  pieces: [150, 74], // the pieces go,
  points: [200, 110], // long after a point of light has come up in each of them,
  pointsGo: [46, 20], // and that goes when the star of the whole board is there (field.js)
  lines: [100, 42], // the lines between squares go
  glass: [130, 60], // and the squares
  edges: [820, 330], // the outer line of each board comes up
  edgesGo: [30, 9], // and is the last to go
  marks: [420, 230], // the gold on the squares of the last move
  soft: [300, 130], // the pieces lose their highlights and fine rings, which would flicker, and have a broad light at the edge
  levels: [520, 240, 110], // from here on whole meshes, fine, coarse; below that the coarsest
  cells: [0.03, 0.062, 0.09], // of those three

  edge: { width: 0.034, light: 0.8, halo: 0.09 },
  // Radius of the points, in squares: pawn, knight, bishop, rook, queen, king.
  sizes: [0.13, 0.17, 0.17, 0.2, 0.25, 0.23],
  white: [1.0, 0.93, 0.84],
  black: [0.36, 0.22, 1.0],
  whiteLight: 1.1,
  blackLight: 1.7,
  least: 1.15, // pixels, of radius: nothing is drawn smaller, but fainter; else it would come and go between the pixels
  gold: [1.0, 0.66, 0.22],

  // seconds
  pace: [0.75, 1.7], // from move to move, the quickest and the slowest board
  firstPace: 1.3,
  uneven: 0.35,
  glide: 0.5,
  intro: 1.2, // from the first look at the start position to the first move
  rest: 2.6, // after a game
  fade: 0.5,
  mark: 1.5,

  hop: [0.14, 0.035, 0.95, 1.32], // as in board.js: least, per unit, knight, castled rook
  lean: 0.13,
  turn: 0.39,
};

const WIDTH = 8 * BOARD.square;
const KNIGHT = 1, KING = 5;
const FLOATS = 12;
const PICTURE = 900;
const ACROSS = 32; // positions side by side in their texture
const MOVES_ACROSS = 1024;

const mix = (a, b, k) => a + (b - a) * k;
const fract = (x) => x - Math.floor(x);
const glideEase = (k) => 0.5 - 0.5 * Math.cos(Math.PI * k);
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

function hashed(x) {
  x = Math.imul(x ^ (x >>> 15), 0x2c1b3c6d);
  x = Math.imul(x ^ (x >>> 12), 0x297a2d39);
  return ((x ^ (x >>> 15)) >>> 0) / 4294967296;
}
const tileHash = (x, y) => hashed(Math.imul(x, 73856093) ^ Math.imul(y, 19349663));

const num = (x) => (Number.isInteger(x) ? x.toFixed(1) : String(x));
const vec = (v) => `vec3(${v.map(num).join(', ')})`;

const HEAD = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
precision highp usampler2D;
const vec3 GOLD = ${vec(LOOK.gold)};
`;

const PLANE_VS = `${HEAD}
uniform mat4 uViewProj;
uniform vec4 uSpan; // of all boards, in squares: least x and z, greatest x and z
out vec2 vP;
out vec3 vPlace;
void main() {
  vP = vec2((gl_VertexID & 1) == 0 ? uSpan.x : uSpan.z, gl_VertexID < 2 ? uSpan.y : uSpan.w);
  vPlace = vec3(vP.x, 0.0, vP.y) * ${num(BOARD.square)};
  gl_Position = uViewProj * vec4(vPlace, 1.0);
}`;

// What stands on a tile now. The same as #locate.
const STATE_GLSL = (games) => `
uniform float uClock;
uniform ivec2 uGames[${games}]; // number of its first position, how many moves
uniform usampler2D uPositions; // 64 texels each: piece code + 1
uniform usampler2D uMoves;     // from, to, taken on + 1
uint numberHash(uint x) {
  x = (x ^ (x >> 15u)) * 0x2c1b3c6du;
  x = (x ^ (x >> 12u)) * 0x297a2d39u;
  return x ^ (x >> 15u);
}
float moveAt(int game, int n) { return ${num(LOOK.uneven)} * float(numberHash(uint(game * 1024 + n)) >> 8u) * (1.0 / 16777216.0); }
int codeOn(int position, int sq) { return int(texelFetch(uPositions, ivec2((position % ${ACROSS}) * 64 + sq, position / ${ACROSS}), 0).r) - 1; }
ivec3 moveTo(int position) { return ivec3(texelFetch(uMoves, ivec2(position % ${MOVES_ACROSS}, position / ${MOVES_ACROSS}), 0).rgb); }
vec2 middleOf(int sq) { return vec2(float(sq & 7) - 3.5, 3.5 - float(sq >> 3)); }
void stateOf(ivec2 tile, out int position, out int n, out float since, out float solid) {
  float own = tileHash(tile);
  bool first = tile == ivec2(0);
  int game = (tile.x + 7 * tile.y + ${games * 4096}) % ${games}; // never negative: what % does then is not laid down
  ivec2 about = uGames[game];
  float pace = first ? ${num(LOOK.firstPace)} : mix(${LOOK.pace.map(num).join(', ')}, fract(own * 61.0));
  float whole = ${num(LOOK.intro + LOOK.rest)} + float(about.y) * pace;
  float t = first ? uClock : uClock + own * whole;
  t -= whole * floor(t / whole);
  float u = max(0.0, (t - ${num(LOOK.intro)}) / pace);
  n = t < ${num(LOOK.intro)} ? 0 : min(about.y, int(u) + 1);
  if (n > 0 && u - float(n - 1) < moveAt(game, n)) n--;
  since = n > 0 ? (u - float(n - 1) - moveAt(game, n)) * pace : 99.0;
  solid = smoothstep(0.0, ${num(LOOK.fade)}, t) * (1.0 - smoothstep(whole - ${num(LOOK.fade)}, whole, t));
  position = about.x + n;
}
`;

const PLANE_FS = (games) => `${HEAD}${TILE_GLSL}${LEAVE_GLSL}${STATE_GLSL(games)}
in vec2 vP; // squares from the middle of the first board, y towards White
in vec3 vPlace;
uniform vec3 uEye;
uniform float uTime, uLight, uLoose, uRadius;
uniform vec2 uPixels; // of a picture 900 high in one of this picture, times: 8 squares; the width of a board at depth 1
uniform vec2 uMiddle;  // of all boards, in tiles
uniform bool uFirst;   // is the first one drawn here?
out vec4 outColour;

void main() {
  vec2 pixel = max(fwidth(vP), vec2(1e-5));
  vec2 seen = uPixels.x / pixel; // width of a board across each kind of line
  float board = uPixels.y * gl_FragCoord.w;
  vec2 count = floor((vP + 4.0) * 0.125);
  ivec2 tile = ivec2(int(count.x), -int(count.y));
  vec2 p = clamp(vP - 8.0 * count, -3.99999, 3.99999);
  if (distance(vec2(tile), uMiddle) > uRadius || (!uFirst && tile == ivec2(0))) discard;
  float there = uLoose <= 0.0 ? 1.0 : 1.0 - smoothstep(0.0, 0.025, uLoose - leaving(tile));
  if (there <= 0.0 || board < ${num(LOOK.edgesGo[1])}) discard;

  vec3 V = normalize(uEye - vPlace);
  float graze = pow(1.0 - abs(V.y), 3.0);
  vec2 lines = smoothstep(${num(LOOK.lines[1])}, ${num(LOOK.lines[0])}, seen);
  float glass = smoothstep(${num(LOOK.glass[1])}, ${num(LOOK.glass[0])}, min(seen.x, seen.y));
  vec3 light = vec3(0.0);
  if (lines.x + lines.y > 0.0) {
    vec2 core, halo;
    gridLines(vP, pixel, vec2(0.0), core, halo);
    light += LINE * dot(core + halo, lines);
  }
  if (glass > 0.0) light += glassLight(vP, graze, uTime) * glass;

  // Where one board ends and the next one begins.
  vec2 edges = smoothstep(${num(LOOK.edges[0])}, ${num(LOOK.edges[1])}, board) * smoothstep(${num(LOOK.edgesGo[1])}, ${num(LOOK.edgesGo[0])}, seen);
  vec2 off = 4.0 - abs(p);
  vec2 shown = max(vec2(${num(LOOK.edge.width)}), pixel * 1.6), from = off / shown;
  vec2 edge = exp(-2.4 * from * from) * pow(${num(LOOK.edge.width)} / shown, vec2(0.62)) * edges;
  light += LINE * (max(edge.x, edge.y) * ${num(LOOK.edge.light)} + ${num(LOOK.edge.halo)} * dot(lines * edges, exp(-off * 7.0)));

  float figures = smoothstep(${num(LOOK.pieces[1])}, ${num(LOOK.pieces[0])}, board);
  if (figures > 0.0) {
    int position, n;
    float since, solid;
    stateOf(tile, position, n, since, solid);
    vec2 cell = floor(p + 4.0);
    vec2 q = p + 3.5 - cell;
    int sq = int(cell.x) + 8 * (7 - int(cell.y));
    int code = codeOn(position, sq);
    float marked = smoothstep(${num(LOOK.marks[1])}, ${num(LOOK.marks[0])}, board);
    if (n > 0 && since < ${num(LOOK.glide + 4 * LOOK.mark)}) {
      ivec3 move = moveTo(position);
      float k = clamp(since / ${num(LOOK.glide)}, 0.0, 1.0);
      if (k < 1.0) {
        if (sq == move.y) code = -1;
        // The taken one is there until the other has nearly come.
        if (sq == move.z - 1 && k < 0.66) code = codeOn(position - 1, sq);
      }
      // Gold on the squares it left and reached.
      float left = since < 0.12 ? smoothstep(0.0, 0.12, since) : 1.0 - smoothstep(0.0, ${num(LOOK.mark)}, since - 0.12);
      float reached = since < ${num(LOOK.glide)} ? smoothstep(0.5, 1.0, k) : 1.0 - smoothstep(0.0, ${num(LOOK.mark)}, since - ${num(LOOK.glide)});
      float mark = marked * (sq == move.x ? left : sq == move.y ? reached : 0.0);
      float inner = 0.5 - max(abs(q.x), abs(q.y));
      if (mark > 0.0) light += GOLD * mark * solid * (0.13 + 0.95 * exp(-inner * 13.0) + 0.3 * max(0.0, 1.0 - 2.0 * length(q)));
    }
    if (code >= 0) light += poolLight(q, vec2(code < 6 ? 1.0 : 0.0, code < 6 ? 0.0 : 1.0)) * solid * figures;
  }
  outColour = vec4(light * there * uLight, 0.0);
}`;

// Every piece as a point of light, first inside it, then in its stead: 64 for each board.
const POINT_VS = (games) => `${HEAD}${LEAVE_GLSL}${STATE_GLSL(games)}
layout(location = 0) in vec2 iTile;
uniform mat4 uViewProj;
uniform float uLight, uLoose, uPx, uBoard; // pixels of a unit of the page's board, of a board in a picture 900 high, at depth 1
out vec3 vColour;
flat out float vReach;
const float SIZES[6] = float[](${LOOK.sizes.map(num).join(', ')});
const float HEIGHTS[6] = float[](0.62, 0.855, 0.927, 0.72, 1.056, 1.153); // as in pieces.js
void main() {
  gl_Position = vec4(2.0, 2.0, 0.0, 1.0);
  gl_PointSize = 1.0;
  vColour = vec3(0.0);
  vReach = 1.0;
  ivec2 tile = ivec2(iTile);
  int sq = gl_VertexID, position, n;
  float since, solid;
  stateOf(tile, position, n, since, solid);
  int code = codeOn(position, sq);
  if (code < 0) return;
  vec2 at = middleOf(sq);
  float gold = 0.0;
  if (n > 0 && since < 1.0) {
    ivec3 move = moveTo(position);
    if (sq == move.y) {
      code = since < ${num(LOOK.glide)} ? codeOn(position - 1, move.x) : code;
      at = mix(middleOf(move.x), at, 0.5 - 0.5 * cos(3.14159265 * min(since / ${num(LOOK.glide)}, 1.0)));
      gold = 1.0 - smoothstep(${num(LOOK.glide)}, 1.0, since);
    }
  }
  int type = code % 6;
  vec3 place = vec3(8.0 * iTile.x + at.x, 0.0, at.y - 8.0 * iTile.y) * ${num(BOARD.square)};
  place.y = 0.6 * HEIGHTS[type];
  vec4 seen = uViewProj * vec4(place, 1.0);
  if (seen.w < 0.02) return;
  float board = uBoard / seen.w;
  float light = 1.0 - smoothstep(${num(LOOK.points[1])}, ${num(LOOK.points[0])}, board);
  // Far away one after the other goes, each softly and at its own distance.
  float own = float(numberHash(uint(tile.x * 7919 + tile.y * 104729 + sq * 31)) >> 8u) * (1.0 / 16777216.0);
  light *= smoothstep(0.7 * own, 0.7 * own + 0.3, smoothstep(${num(LOOK.pointsGo[1])}, ${num(LOOK.pointsGo[0])}, board));
  if (uLoose > 0.0) light *= 1.0 - smoothstep(0.0, 0.025, uLoose - leaving(tile));
  light *= solid * uLight;
  if (light <= 0.002) return;
  gl_Position = seen;
  float radius = SIZES[type] * ${num(BOARD.square)} * uPx / seen.w;
  float shown = max(radius, ${num(LOOK.least)});
  light *= pow(radius / shown, 1.6);
  vReach = shown * 1.9 + 0.5;
  gl_PointSize = 2.0 * vReach;
  vReach /= shown;
  vColour = mix(code < 6 ? ${vec(LOOK.white)} * ${num(LOOK.whiteLight)} : ${vec(LOOK.black)} * ${num(LOOK.blackLight)}, GOLD * 1.3, 0.3 * gold) * light;
}`;

const POINT_FS = `${HEAD}
in vec3 vColour;
flat in float vReach;
out vec4 outColour;
void main() {
  vec2 q = (gl_PointCoord * 2.0 - 1.0) * vReach;
  float r = dot(q, q);
  outColour = vec4(vColour * exp(-1.6 * r) * max(0.0, 1.0 - r / (vReach * vReach)), 0.0);
}`;

const PIECE_VS = `${HEAD}
layout(location = 0) in vec3 aPosition;
layout(location = 1) in vec3 aNormal;
layout(location = 4) in vec4 iPlace; // place, turn
layout(location = 5) in vec4 iLook;  // black, gold, how much is there, seed
layout(location = 6) in vec4 iLean;  // x, z, how far away it is, 0..1
uniform mat4 uViewProj;
out vec3 vPlace, vNormal, vObject;
flat out vec4 vLook;
flat out float vFar;
vec3 turned(vec3 v) {
  float c = cos(iPlace.w), s = sin(iPlace.w);
  return vec3(c * v.x + s * v.z, v.y, c * v.z - s * v.x);
}
void main() {
  vObject = aPosition;
  vPlace = turned(aPosition) + iPlace.xyz;
  vPlace.xz += iLean.xy * aPosition.y;
  vNormal = turned(aNormal);
  vLook = iLook;
  vFar = iLean.z;
  gl_Position = uViewProj * vec4(vPlace, 1.0);
}`;

const PIECE_FS = `${HEAD}${PIECE_GLSL}
in vec3 vPlace, vNormal, vObject;
flat in vec4 vLook;
flat in float vFar;
uniform vec3 uEye;
uniform float uTime, uLight, uHeight;
uniform int uType;
uniform bool uDepthOnly;
out vec4 outColour;
void main() {
  float contour = pieceContour(vObject.y, uTime, vLook.w);
  if (pieceCut(vObject, uType)) discard;
  if (uDepthOnly) {
    outColour = vec4(0.0);
    return;
  }
  float form, rim, inside;
  vec4 seen = pieceLight(normalize(vNormal), normalize(uEye - vPlace), vObject, vObject.y / uHeight, contour, uType, vLook.x < 0.5, form, rim, inside, 1.0);
  vec3 colour = (seen.rgb + GOLD * vLook.y * (0.12 + 1.1 * rim)) * mix(1.0, 0.3, inside);
  if (vFar > 0.0) {
    float height = vObject.y / uHeight;
    vec3 N = normalize(vNormal), V = normalize(uEye - vPlace);
    float side = 1.0 - clamp(abs(dot(N, V)), 0.0, 1.0), above = 0.5 + 0.5 * dot(N, normalize(vec3(-0.42, 0.78, 0.46)));
    vec3 body = vLook.x < 0.5 ? vec3(1.0, 0.95, 0.88) * (0.2 + 0.42 * above) : vec3(0.13, 0.08, 0.52) * (0.3 + 0.35 * above);
    vec3 edge = vLook.x < 0.5 ? vec3(0.66, 0.86, 1.0) : mix(vec3(0.46, 0.24, 1.0), vec3(0.16, 0.62, 1.0), 0.2 + 0.4 * height);
    vec3 plain = body + edge * (0.62 * side * side + 0.16 * height * height) + GOLD * vLook.y * 0.3;
    colour = mix(colour, plain, vFar);
  }
  outColour = vec4(colour * uLight, seen.a) * vLook.z;
}`;

/** A mesh with all corners inside one cell of a grid drawn together into one. */
function coarsen({ vertices, indices }, cell) {
  const cells = new Map();
  const sums = [];
  const which = new Uint32Array(vertices.length / 6);
  const at = (x) => Math.round(x / cell) + 512;
  for (let v = 0; v < which.length; v++) {
    const o = 6 * v;
    const key = (at(vertices[o]) * 1024 + at(vertices[o + 1])) * 1024 + at(vertices[o + 2]);
    let id = cells.get(key);
    if (id === undefined) {
      cells.set(key, (id = sums.length));
      sums.push([0, 0, 0, 0, 0, 0, 0]);
    }
    for (let k = 0; k < 6; k++) sums[id][k] += vertices[o + k];
    sums[id][6]++;
    which[v] = id;
  }
  const out = new Float32Array(sums.length * 6);
  sums.forEach((s, id) => {
    const length = Math.hypot(s[3], s[4], s[5]) || 1;
    for (let k = 0; k < 3; k++) {
      out[6 * id + k] = s[k] / s[6];
      out[6 * id + 3 + k] = s[3 + k] / length;
    }
  });
  const seen = new Set();
  const kept = [];
  for (let i = 0; i < indices.length; i += 3) {
    const a = which[indices[i]], b = which[indices[i + 1]], c = which[indices[i + 2]];
    if (a === b || b === c || a === c) continue;
    const [x, y, z] = [a, b, c].sort((p, q) => p - q);
    const key = (x * 16384 + y) * 16384 + z;
    if (seen.has(key)) continue;
    seen.add(key);
    kept.push(a, b, c);
  }
  return { vertices: out, indices: new Uint32Array(kept) };
}

/** All positions and moves of all games, one after the other, in flat arrays. */
function unroll(games) {
  const first = [], plies = [];
  let total = 0;
  for (const { moves } of games) {
    first.push(total);
    plies.push(moves.length);
    total += moves.length + 1;
  }
  const positions = new Int8Array(64 * total);
  const moves = new Uint8Array(4 * total); // from, to, taken on + 1
  const square = (uci, at) => uci.charCodeAt(at) - 97 + 8 * (uci.charCodeAt(at + 1) - 49);
  games.forEach((game, g) => {
    const board = Position.fromFen(game.start).board.slice();
    positions.set(board, 64 * first[g]);
    game.moves.forEach((uci, i) => {
      const n = first[g] + i + 1;
      const from = square(uci, 0), to = square(uci, 2);
      const piece = board[from], type = piece % 6;
      let taken = board[to] >= 0 ? to : -1;
      if (type === 0 && taken < 0 && (from & 7) !== (to & 7)) taken = (from & 56) + (to & 7);
      board[from] = -1;
      if (taken >= 0) board[taken] = -1;
      board[to] = uci.length > 4 ? piece - type + 'pnbrqk'.indexOf(uci[4]) : piece;
      if (type === KING && Math.abs(to - from) === 2) {
        const rook = to > from ? from + 3 : from - 4, goal = to > from ? from + 1 : from - 1;
        board[goal] = board[rook];
        board[rook] = -1;
      }
      moves.set([from, to, taken + 1], 4 * n);
      positions.set(board, 64 * n);
    });
  });
  return { count: games.length, first, plies, about: first.flatMap((n, g) => [n, plies[g]]), positions, moves, total };
}

const file = (sq) => (sq & 7) - 3.5;
const rank = (sq) => 3.5 - (sq >> 3); // towards White

/** For `compileAhead`; `games` is how many will be given to `setGames`. */
export const tileSources = (games) => [[PLANE_VS, PLANE_FS(games)], [PIECE_VS, PIECE_FS], [POINT_VS(games), POINT_FS]];

export class TilesPass {
  #gl;
  #programs;
  #empty;
  #dots = null; // the boards whose pieces are points
  #levels = null; // [whole, fine, coarse, coarsest][type]
  #games = null;
  #positions;
  #moves;
  #state = { game: 0, ply: 0, since: 0, there: 0, start: 0, pace: 0 };
  #local = { viewProj: new Float32Array(16), eye: [0, 0, 0], unit: 1 };
  #far = 0; // of the board whose pieces are being listed
  #place = { centre: [0, 0, 0], eye: [0, 0, 0], half: 0, game: 0, ply: 0, tile: [0, 0] };

  constructor(gl) {
    this.#gl = gl;
    /** Seconds of play. */
    this.clock = 0;
    this.light = 1;
    /** Where all of it lies, as FieldPass.grid. */
    this.grid = null;
    /** 0..1, the same as FieldPass.loose: a board goes out when its point leaves. */
    this.loose = 0;
    /** Whether the first tile is drawn; false while the page's own board stands in its place. */
    this.first = true;
    /** The round piece of the plane that has boards on it, as FieldPass.tiled. */
    this.tiled = { middle: [0, 0], radius: 800 };
    this.#empty = gl.createVertexArray();
  }

  get hidden() {
    return this.light <= 0 || !this.#games || !this.grid || this.loose >= 1;
  }

  /** games: [{ start, moves: [uci] }], repeated over all boards, each at its own pace and moment. */
  setGames(games) {
    const gl = this.#gl;
    const all = (this.#games = unroll(games));
    this.#programs = {
      plane: program(gl, PLANE_VS, PLANE_FS(all.count)),
      piece: program(gl, PIECE_VS, PIECE_FS),
      point: program(gl, POINT_VS(all.count), POINT_FS),
    };
    const table = (format, layout, width, height, bytes) => {
      const texture = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
      gl.texStorage2D(gl.TEXTURE_2D, 1, format, width, height);
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, width, height, layout, gl.UNSIGNED_BYTE, bytes);
      for (const side of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, side, gl.NEAREST);
      gl.bindTexture(gl.TEXTURE_2D, null);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
      return texture;
    };
    const rows = Math.ceil(all.total / ACROSS);
    const codes = new Uint8Array(64 * ACROSS * rows);
    all.positions.forEach((code, i) => (codes[i] = code + 1));
    this.#positions = table(gl.R8UI, gl.RED_INTEGER, 64 * ACROSS, rows, codes);
    const moveRows = Math.ceil(all.total / MOVES_ACROSS);
    const moves = new Uint8Array(4 * MOVES_ACROSS * moveRows);
    moves.set(all.moves);
    this.#moves = table(gl.RGBA8UI, gl.RGBA_INTEGER, MOVES_ACROSS, moveRows, moves);

    const room = 6000;
    const array = gl.createVertexArray(), buffer = gl.createBuffer();
    gl.bindVertexArray(array);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, 4 * room, gl.DYNAMIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.SHORT, false, 0, 0);
    gl.vertexAttribDivisor(0, 1);
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    this.#dots = { array, buffer, room, data: new Int16Array(2 * room) };

    const shapes = makePieces();
    this.#levels = [null, ...LOOK.cells].map((cell) => shapes.map((shape, type) => {
      const { vertices, indices } = cell ? coarsen(shape, cell) : shape;
      return this.#mesh(vertices, indices, shape.height, cell === null ? 400 : 4000, type);
    }));
  }

  // ---- What is played ----

  #gameOf(x, y) {
    const { count } = this.#games;
    return (((x + 7 * y) % count) + count) % count;
  }

  /** Part of a pace by which move n comes later than its time. */
  #late(game, n) {
    return LOOK.uneven * hashed(game * 1024 + n);
  }

  /** What stands on a tile at the present clock. The object is reused. */
  #locate(x, y) {
    const s = this.#state;
    const own = tileHash(x, y), first = x === 0 && y === 0;
    const game = (s.game = this.#gameOf(x, y));
    const plies = this.#games.plies[game];
    const pace = (s.pace = first ? LOOK.firstPace : mix(...LOOK.pace, fract(own * 61)));
    const whole = LOOK.intro + LOOK.rest + plies * pace;
    let t = first ? this.clock : this.clock + own * whole;
    t -= whole * Math.floor(t / whole);
    s.start = this.clock - t;
    const u = Math.max(0, (t - LOOK.intro) / pace);
    let n = t < LOOK.intro ? 0 : Math.min(plies, Math.floor(u) + 1);
    if (n > 0 && u - (n - 1) < this.#late(game, n)) n--;
    s.ply = n;
    s.since = n > 0 ? (u - (n - 1) - this.#late(game, n)) * pace : 99;
    s.there = smoothstep(0, LOOK.fade, t) * (1 - smoothstep(whole - LOOK.fade, whole, t));
    return s;
  }

  /**
   * The game of a tile as the page's own board can play it: [{ at: second of the
   * clock, seconds, position, move }], the start position first, without a move.
   */
  movesOf(x = 0, y = 0) {
    const { start, pace, game } = this.#locate(x, y);
    const { first, plies, positions, moves } = this.#games;
    const standing = (n) => ({ board: positions.subarray(64 * (first[game] + n), 64 * (first[game] + n + 1)) });
    const list = [{ at: start, seconds: 0, position: standing(0), move: null }];
    for (let n = 1; n <= plies[game]; n++) {
      const [from, to, taken] = moves.subarray(4 * (first[game] + n));
      const before = standing(n - 1).board;
      const castles = before[from] % 6 === KING && Math.abs(to - from) === 2;
      list.push({
        at: start + LOOK.intro + pace * (n - 1 + this.#late(game, n)),
        seconds: LOOK.glide,
        position: standing(n),
        move: {
          from,
          to,
          captured: taken ? before[taken - 1] : -1,
          captureSquare: taken - 1,
          castle: castles ? { from: to > from ? from + 3 : from - 4, to: to > from ? from + 1 : from - 1 } : null,
        },
      });
    }
    return list;
  }

  // ---- Where they are ----

  /** The place of a tile, what goes on there, and from where it is well watched. The object is reused. */
  boardAt(x = 0, y = 0) {
    const { origin, right, towards, normal, size } = this.grid;
    const out = this.#place;
    const s = this.#locate(x, y);
    out.tile[0] = x;
    out.tile[1] = y;
    out.half = size / 2;
    out.game = s.game;
    out.ply = s.ply;
    for (let k = 0; k < 3; k++) {
      out.centre[k] = origin[k] + size * (x * right[k] + y * towards[k]);
      out.eye[k] = out.centre[k] + size * (1.15 * normal[k] - 1.25 * towards[k]);
    }
    return out;
  }

  /** The tile [x, y] a line of sight meets, or null. */
  pick(origin, direction) {
    const g = this.grid;
    const from = origin.map((x, k) => x - g.origin[k]);
    const t = -dot(from, g.normal) / dot(direction, g.normal);
    if (!(t > 0)) return null;
    const at = from.map((x, k) => x + t * direction[k]);
    const tile = [Math.round(dot(at, g.right) / g.size), Math.round(dot(at, g.towards) / g.size)];
    return this.#exists(...tile) && this.loose < leaving(...tile) ? tile : null;
  }

  #exists(x, y) {
    const { middle, radius } = this.tiled;
    return Math.hypot(x - middle[0], y - middle[1]) <= radius;
  }

  /** How many boards have their middle in the picture of this camera, at least 1. */
  visible(camera, aspect) {
    const m = camera.matrices(aspect).viewProj;
    const { origin, right, towards, size } = this.grid;
    // Each side of the picture as a * x + b * y + c >= 0 on the plane, in tiles.
    const along = (row, v) => m[row] * v[0] + m[4 + row] * v[1] + m[8 + row] * v[2];
    const [a, b, c] = [[right, 0], [towards, 0], [origin, 1]].map(([v, point]) => [0, 1, 3].map((row) => (point ? 1 : size) * along(row, v) + point * m[12 + row]));
    const sides = [];
    for (const i of [0, 1]) for (const sign of [1, -1]) sides.push([a[2] + sign * a[i], b[2] + sign * b[i], c[2] + sign * c[i]]);
    const { middle, radius } = this.tiled;
    let sum = 0;
    for (let y = Math.ceil(middle[1] - radius); y <= middle[1] + radius; y++) {
      const half = Math.sqrt(radius * radius - (y - middle[1]) ** 2);
      let low = middle[0] - half, high = middle[0] + half;
      for (const [sa, sb, sc] of sides) {
        const rest = sb * y + sc;
        if (Math.abs(sa) < 1e-12) {
          if (rest < 0) high = -Infinity;
        } else if (sa > 0) low = Math.max(low, -rest / sa);
        else high = Math.min(high, -rest / sa);
      }
      if (high >= low) sum += Math.max(0, Math.floor(high) - Math.ceil(low) + 1);
    }
    return Math.max(1, sum);
  }

  // ---- Drawing ----

  /** The camera as seen from the measures of the page's board, the middle of the first tile being 0. */
  #turn(frame) {
    const { origin, right, towards, normal, size } = this.grid;
    const local = this.#local;
    const unit = (local.unit = size / WIDTH);
    const v = frame.viewProj;
    const off = [0, 1, 2].map((k) => frame.eye[k] - origin[k]);
    local.eye[0] = dot(off, right) / unit;
    local.eye[1] = dot(off, normal) / unit;
    local.eye[2] = -dot(off, towards) / unit;
    for (let r = 0; r < 4; r++) {
      local.viewProj[r] = unit * (v[r] * right[0] + v[4 + r] * right[1] + v[8 + r] * right[2]);
      local.viewProj[4 + r] = unit * (v[r] * normal[0] + v[4 + r] * normal[1] + v[8 + r] * normal[2]);
      local.viewProj[8 + r] = -unit * (v[r] * towards[0] + v[4 + r] * towards[1] + v[8 + r] * towards[2]);
      local.viewProj[12 + r] = v[r] * origin[0] + v[4 + r] * origin[1] + v[8 + r] * origin[2] + v[12 + r];
    }
    return local;
  }

  draw(frame) {
    if (this.hidden) return;
    const { gl } = frame;
    const { viewProj, eye, unit } = this.#turn(frame);
    const light = this.light * (1 - 0.6 * (frame.dim ?? 0));
    const use = ({ program: handle, uniforms: u }) => {
      gl.useProgram(handle);
      gl.uniformMatrix4fv(u.uViewProj, false, viewProj);
      gl.uniform3fv(u.uEye, eye);
      gl.uniform1f(u.uTime, frame.time);
      gl.uniform1f(u.uLight, light);
      return u;
    };
    gl.disable(gl.DEPTH_TEST);
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.FUNC_ADD);
    // Alpha is how much a piece hides of what is behind it; the target keeps its own.
    gl.blendFuncSeparate(gl.ONE, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE);

    let u = use(this.#programs.plane);
    const { middle, radius } = this.tiled;
    gl.uniform4f(u.uSpan, 8 * (middle[0] - radius - 1), 8 * (-middle[1] - radius - 1), 8 * (middle[0] + radius + 1), 8 * (-middle[1] + radius + 1));
    gl.uniform2fv(u.uMiddle, middle);
    gl.uniform1f(u.uRadius, radius);
    this.#game(u);
    const perUnit = 0.5 * frame.proj[5] * PICTURE;
    gl.uniform2f(u.uPixels, (8 * PICTURE) / frame.height, perUnit * this.grid.size);
    gl.uniform1f(u.uLoose, this.loose);
    gl.uniform1i(u.uFirst, this.first ? 1 : 0);
    gl.bindVertexArray(this.#empty);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    if (this.#collect(viewProj, eye, perUnit, unit)) {
      gl.enable(gl.DEPTH_TEST);
      gl.depthFunc(gl.LEQUAL);
      u = use(this.#programs.piece);
      for (const depthOnly of [true, false]) {
        gl.uniform1i(u.uDepthOnly, depthOnly ? 1 : 0);
        gl.colorMask(!depthOnly, !depthOnly, !depthOnly, !depthOnly);
        gl.depthMask(depthOnly);
        for (const level of this.#levels) {
          for (const mesh of level) {
            if (!mesh.count) continue;
            gl.uniform1i(u.uType, mesh.type);
            gl.uniform1f(u.uHeight, mesh.height);
            gl.bindVertexArray(mesh.array);
            gl.drawElementsInstanced(gl.TRIANGLES, mesh.indexCount, gl.UNSIGNED_INT, 0, mesh.count);
          }
        }
      }
    }
    const dots = this.#dotted(viewProj, perUnit, unit);
    if (dots) {
      gl.disable(gl.DEPTH_TEST);
      u = use(this.#programs.point);
      this.#game(u);
      gl.uniform1f(u.uLoose, this.loose);
      gl.uniform1f(u.uPx, 0.5 * frame.proj[5] * frame.height * unit);
      gl.uniform1f(u.uBoard, perUnit * this.grid.size);
      gl.bindVertexArray(this.#dots.array);
      gl.drawArraysInstanced(gl.POINTS, 0, 64, dots);
    }
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.colorMask(true, true, true, true);
    gl.bindVertexArray(null);
    gl.depthMask(true);
    gl.depthFunc(gl.LESS);
    gl.disable(gl.DEPTH_TEST);
    gl.blendFunc(gl.ONE, gl.ONE);
    gl.disable(gl.BLEND);
  }

  /** Hands a program what it needs to know about the games. */
  #game(u) {
    const gl = this.#gl;
    gl.uniform1f(u.uClock, this.clock);
    gl.uniform2iv(u.uGames, this.#games.about);
    gl.uniform1i(u.uPositions, 0);
    gl.uniform1i(u.uMoves, 1);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.#moves);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.#positions);
  }

  /** Lists the boards in the picture whose pieces are points now. */
  #dotted(m, perUnit, unit) {
    const { data, buffer, room } = this.#dots;
    const size = unit * WIDTH, pixels = perUnit * size;
    const { eye } = this.#local;
    const reach = perUnit / LOOK.pointsGo[1] + 2;
    const x0 = eye[0] / WIDTH, y0 = -eye[2] / WIDTH, high = eye[1] / WIDTH;
    if (high > reach) return 0;
    const across = Math.hypot(m[0], m[4], m[8]) / unit, up = Math.hypot(m[1], m[5], m[9]) / unit;
    let n = 0;
    // The depth along the line of sight decides, so the farthest stand a little farther off at the picture's sides.
    const wide = reach * 1.25;
    for (let y = Math.ceil(y0 - wide); y <= y0 + wide; y++) {
      for (let x = Math.ceil(x0 - wide); x <= x0 + wide; x++) {
        const px = x * WIDTH, pz = -y * WIDTH;
        const w = m[3] * px + m[11] * pz + m[15];
        const board = pixels / Math.max(w, 1e-4);
        if (w <= 0 || board < LOOK.pointsGo[1] * 0.98 || board > LOOK.points[0] * 1.2) continue;
        if (Math.abs(m[0] * px + m[8] * pz + m[12]) > w + 0.8 * size * (1 + across) || Math.abs(m[1] * px + m[9] * pz + m[13]) > w + 0.8 * size * (1 + up)) continue;
        if ((x === 0 && y === 0 && !this.first) || !this.#exists(x, y) || (this.loose > 0 && this.loose > leaving(x, y) + 0.025)) continue;
        if (n === room) break;
        data[2 * n] = x;
        data[2 * n++ + 1] = y;
      }
    }
    if (n) {
      const gl = this.#gl;
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, data, 0, 2 * n);
      gl.bindBuffer(gl.ARRAY_BUFFER, null);
    }
    return n;
  }

  /** Lists the pieces of all boards that are near enough. `perUnit`: pixels of a unit of the scene at depth 1; `m` gives depths in such units. */
  #collect(m, eye, perUnit, unit) {
    for (const level of this.#levels) for (const mesh of level) mesh.count = 0;
    const pixels = perUnit * unit * WIDTH;
    const reach = perUnit / LOOK.pieces[1] + 1; // in tiles
    const x0 = eye[0] / WIDTH, y0 = -eye[2] / WIDTH, high = eye[1] / WIDTH;
    if (high > reach) return 0;
    let found = 0;
    for (let y = Math.ceil(y0 - reach); y <= y0 + reach; y++) {
      for (let x = Math.ceil(x0 - reach); x <= x0 + reach; x++) {
        if ((x === 0 && y === 0 && !this.first) || !this.#exists(x, y)) continue;
        const px = x * WIDTH, pz = -y * WIDTH;
        const w = m[3] * px + m[11] * pz + m[15];
        const near = 0.75 * WIDTH * unit; // half a diagonal and the height of a king
        if (w < -near) continue;
        const cx = m[0] * px + m[8] * pz + m[12], cy = m[1] * px + m[9] * pz + m[13];
        const sx = Math.hypot(m[0], m[4], m[8]) / unit, sy = Math.hypot(m[1], m[5], m[9]) / unit;
        if (Math.abs(cx) > w + near * (1 + sx) || Math.abs(cy) > w + near * (1 + sy)) continue;
        const board = pixels / Math.max(w, 1e-4);
        let there = smoothstep(LOOK.pieces[1], LOOK.pieces[0], board);
        if (this.loose > 0) there *= 1 - smoothstep(0, 0.025, this.loose - leaving(x, y));
        if (there <= 0) continue;
        const [whole, fine, coarse] = LOOK.levels;
        this.#far = 1 - smoothstep(LOOK.soft[1], LOOK.soft[0], board);
        this.#list(this.#levels[board > whole ? 0 : board > fine ? 1 : board > coarse ? 2 : 3], x, y, there);
        found++;
      }
    }
    if (found) {
      const gl = this.#gl;
      for (const level of this.#levels) {
        for (const { count, buffer, data } of level) {
          if (!count) continue;
          gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
          gl.bufferSubData(gl.ARRAY_BUFFER, 0, data, 0, count * FLOATS);
        }
      }
      gl.bindBuffer(gl.ARRAY_BUFFER, null);
    }
    return found;
  }

  #list(level, x, y, share) {
    const { game, ply, since, there } = this.#locate(x, y);
    const solid = share * there;
    if (solid <= 0) return;
    const { first, positions, moves } = this.#games;
    const n = first[game] + ply, base = 64 * n;
    const from = moves[4 * n], to = moves[4 * n + 1], taken = moves[4 * n + 2] - 1;
    const k = ply > 0 ? Math.min(1, since / LOOK.glide) : 1;
    const flying = k < 1;
    const castles = flying && positions[base - 64 + from] % 6 === KING && Math.abs(to - from) === 2;
    const rookTo = castles ? (from + to) / 2 : -1, rookFrom = castles ? (to > from ? from + 3 : from - 4) : -1;
    const cx = x * WIDTH, cz = -y * WIDTH;
    for (let sq = 0; sq < 64; sq++) {
      const code = positions[base + sq];
      if (code < 0) continue;
      if (flying && sq === to) this.#fly(level, positions[base - 64 + from], cx, cz, from, to, k, 0, solid);
      else if (flying && sq === rookTo) this.#fly(level, code, cx, cz, rookFrom, rookTo, Math.max(0, (k - 0.25) / 0.75), LOOK.hop[3], solid);
      else {
        // Between two games the pieces go and come one by one.
        const start = there < 1 ? 0.85 * hashed(sq * 31 + game) : 0;
        const own = there < 1 ? share * smoothstep(start, start + 0.15, there) : solid;
        if (own > 0) this.#put(level, code, cx + file(sq) * BOARD.square, 0, cz + rank(sq) * BOARD.square, 0, 0, 0, own, sq);
      }
    }
    if (flying && taken >= 0 && k < 0.8) {
      this.#put(level, positions[base - 64 + taken], cx + file(taken) * BOARD.square, 0, cz + rank(taken) * BOARD.square, 0, 0, 0, solid * (1 - smoothstep(0.55, 0.8, k)), taken);
    }
  }

  #fly(level, code, cx, cz, from, to, k, hop, solid) {
    const x0 = file(from) * BOARD.square, z0 = rank(from) * BOARD.square, x1 = file(to) * BOARD.square, z1 = rank(to) * BOARD.square;
    const away = Math.hypot(x1 - x0, z1 - z0) || 1;
    const high = hop || (code % 6 === KNIGHT ? LOOK.hop[2] : LOOK.hop[0] + LOOK.hop[1] * away);
    const s = glideEase(k), speed = Math.sin(Math.PI * k);
    this.#put(
      level, code, cx + mix(x0, x1, s), high * 4 * s * (1 - s), cz + mix(z0, z1, s),
      (-LOOK.lean * speed * (x1 - x0)) / away, (-LOOK.lean * speed * (z1 - z0)) / away, 0.7 * speed, solid, to,
    );
  }

  #put(level, code, x, y, z, leanX, leanZ, gold, solid, sq) {
    const type = code % 6, black = code >= 6 ? 1 : 0;
    const mesh = level[type];
    if (mesh.count === mesh.room) return;
    const { data } = mesh;
    let o = FLOATS * mesh.count++;
    data[o++] = x;
    data[o++] = y;
    data[o++] = z;
    data[o++] = type === KING ? 0 : LOOK.turn + black * Math.PI;
    data[o++] = black;
    data[o++] = gold;
    data[o++] = solid;
    data[o++] = ((sq * 37 + code * 11) % 64) / 64;
    data[o++] = leanX;
    data[o++] = leanZ;
    data[o] = this.#far;
  }

  #mesh(vertices, indices, height, room, type) {
    const gl = this.#gl;
    const array = gl.createVertexArray();
    gl.bindVertexArray(array);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, vertices, gl.STATIC_DRAW);
    for (let i = 0; i < 2; i++) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, 3, gl.FLOAT, false, 24, 12 * i);
    }
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, indices, gl.STATIC_DRAW);
    const data = new Float32Array(room * FLOATS), buffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, data.byteLength, gl.DYNAMIC_DRAW);
    for (let i = 0; i < 3; i++) {
      gl.enableVertexAttribArray(4 + i);
      gl.vertexAttribPointer(4 + i, 4, gl.FLOAT, false, 4 * FLOATS, 16 * i);
      gl.vertexAttribDivisor(4 + i, 1);
    }
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    return { array, buffer, data, room, count: 0, indexCount: indices.length, height, type };
  }
}
