// Many games at once: thin sheets of light in a deep lattice left of the
// network, on which every piece is one point. Each position that is played
// sends a spark straight into the network.
//
// Everything is worked out from `clock` (seconds of play), `count`, `rate` and
// `light`. One sheet at a time can become a real board, see `near`.

import { Position } from '../chess.js';
import { BOARD, LOBE, inHalf } from '../scene.js';
import { BoardPass } from './board.js';
import { clamp01, hash, program, smoothstep } from './util.js';

const LOOK = {
  // The lattice, in scene units: where the first sheet stands, the steps to its
  // neighbours and how many there are, from the slowest to the quickest: one
  // layer after another, in each one row after another. Angles in degrees.
  size: 1.75,
  first: [-6.5, -2.95, 2.6],
  steps: [[-2.45, 0.12, -2.55], [0, 2.0, 0]],
  numbers: [12, 4],
  yaw: 14, // how far the sheets turn to the right, towards the network
  lean: 0, // and back

  // seconds
  pace: [0.62, 1.15], // from move to move, the quickest and the slowest board
  uneven: 0.35, // how irregular the moves come, in parts of that
  glide: 0.34,
  intro: 1.2, // the old points go out, the new ones appear
  rest: 2.4, // after a game
  shineUp: 0.1,
  shine: 0.5,
  resting: 0.6, // light of a sheet whose game is over
  fade: 0.3, // of the stroke a move leaves
  burst: 0.45,
  check: 0.42,
  restart: 3, // until the last board has begun again

  // Radius of the points, in squares: pawn, knight, bishop, rook, queen, king.
  points: [0.1, 0.135, 0.135, 0.165, 0.21, 0.175],
  white: [1.0, 0.95, 0.88],
  black: [0.32, 0.2, 1.0],
  whiteLight: 0.95,
  blackLight: 1.5,

  line: [0.16, 0.56, 0.86],
  grid: 0.085,
  frame: 0.3,
  gold: [1.0, 0.62, 0.18],
  teal: [0.05, 0.95, 0.76],
  violet: [0.42, 0.2, 1.0],
  draw: [0.8, 0.92, 1.0],
  // From the nearest sheet to the farthest.
  depth: { light: [1.15, 0.3], blue: 0.5 },

  // The current.
  speed: 2.6, // units per second of the sparks of board 0; from afar they fly faster
  followers: 5, // sparks that follow each played position at full rate
  tail: [0.32, 0.7], // of a follower, of a played position

  real: 5.2, // from so many half widths away a real board is watched
  below: 46, // degrees below its normal
  others: 0.25, // light of all other sheets meanwhile
  close: [1.2, 4], // sheets nearer than this to the eye fade
};

const BOARDS = LOOK.numbers.reduce((a, b) => a * b, 1);
const STRANDS = 8;
const PAWN = 0, KNIGHT = 1, BISHOP = 2, ROOK = 3, QUEEN = 4, KING = 5;
const SQUARE = LOOK.size / 8;
const POINT_FLOATS = 8;
const LINE_FLOATS = 12;
const POINTS = BOARDS * 40;
const LINES = 3072;
const PICTURE = 1440;
const SPARK = [0.42, 0.88, 1.0];

const mix = (a, b, k) => a + (b - a) * k;
const glideEase = (k) => 0.5 - 0.5 * Math.cos(Math.PI * k);

// ---- The formation ----

const radians = (degrees) => (degrees * Math.PI) / 180;
/** The same for all sheets: along the files' order, from White's side to Black's, and towards the viewer. */
const RIGHT = [Math.cos(radians(LOOK.yaw)), 0, -Math.sin(radians(LOOK.yaw))];
const NORMAL = [
  Math.sin(radians(LOOK.yaw)) * Math.cos(radians(LOOK.lean)),
  Math.sin(radians(LOOK.lean)),
  Math.cos(radians(LOOK.yaw)) * Math.cos(radians(LOOK.lean)),
];
const UP = [
  NORMAL[1] * RIGHT[2] - NORMAL[2] * RIGHT[1],
  NORMAL[2] * RIGHT[0] - NORMAL[0] * RIGHT[2],
  NORMAL[0] * RIGHT[1] - NORMAL[1] * RIGHT[0],
];

/** The middle of every sheet, in the order in which they appear. */
const CENTRES = Array.from({ length: BOARDS }, (_, b) => {
  const at = [...LOOK.first];
  let left = b;
  for (let i = LOOK.steps.length - 1; i >= 0; i--) {
    const n = left % LOOK.numbers[i];
    left = Math.floor(left / LOOK.numbers[i]);
    for (let k = 0; k < 3; k++) at[k] += n * LOOK.steps[i][k];
  }
  return at;
});

/** The corners of all sheets, four each, to frame them by. */
export const SWARM_OUTLINE = CENTRES.flatMap((centre) =>
  [-0.5, 0.5].flatMap((x) => [-0.5, 0.5].map((y) => centre.map((c, k) => c + LOOK.size * (RIGHT[k] * x + UP[k] * y)))),
);

/** The strand of every sheet: the higher it stands, the higher its sparks arrive. */
const STRAND = (() => {
  const row = CENTRES.map((_, b) => b).sort((a, b) => CENTRES[a][1] - CENTRES[b][1] || a - b);
  const strands = new Uint8Array(BOARDS);
  row.forEach((b, i) => (strands[b] = Math.floor((i * STRANDS) / BOARDS)));
  return strands;
})();

/** Where a strand enters the network unless the caller says otherwise: on the near side of White's half (0-3) or Black's. */
function entrance(k) {
  const half = STRANDS / 2;
  const up = -1.5 + (4.1 * (k % half)) / (half - 1);
  const [length, height] = LOBE.radius;
  return inHalf(k < half ? 1 : -1, -0.82 * length * Math.sqrt(1 - (up / height) ** 2), up, 0);
}

/** How much of board b is there. The first one takes its time, the later ones overlap ever more. */
function shownOf(b, count) {
  const width = b < 2 ? 1 : Math.min(6, 1 + 0.35 * (b - 1));
  return clamp01((count - (b + 1 - width)) / width);
}

// ---- Shaders ----

const num = (x) => (Number.isInteger(x) ? x.toFixed(1) : String(x));
const vec = (v) => `vec3(${v.map(num).join(', ')})`;

const SHEET_VS = `
uniform mat4 uViewProj;
layout(location = 0) in vec4 iPlace; // middle, how much of it is there
layout(location = 1) in vec4 iLight; // colour of its lines, shine
layout(location = 2) in vec4 iShine; // colour of that, light of the grid
out vec2 vP;
flat out vec4 vLight, vShine;
flat out float vHere;
void main() {
  // A little more than the board, for the soft edge of the frame.
  vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0 - 1.0;
  vP = corner * 4.3;
  vHere = iPlace.w;
  vLight = iLight;
  vShine = iShine;
  gl_Position = uViewProj * vec4(iPlace.xyz + ${num(SQUARE)} * (${vec(RIGHT)} * vP.x + ${vec(UP)} * vP.y), 1.0);
}`;

const SHEET_FS = `
in vec2 vP;
flat in vec4 vLight, vShine;
flat in float vHere;
out vec4 outColour;
// Thinner than a pixel it gives its light, not its size; 'keep' holds some of it back from that.
float stroke(float d, float width, float pixel, float keep) {
  float w = max(width, pixel);
  return (1.0 - smoothstep(0.5 * w, 0.5 * w + pixel, d)) * pow(width / w, keep);
}
float until(float end, float at, float pixel) { return clamp((end - at) / pixel + 0.5, 0.0, 1.0); }
void main() {
  vec2 p = vP, a = abs(p);
  vec2 pixel = max(fwidth(p), vec2(1e-5));
  // A point stretches into a line, the line opens into the grid.
  float line = 4.0 * smoothstep(0.08, 0.3, vHere);
  float open = smoothstep(0.28, 0.56, vHere);
  float heat = 1.0 - smoothstep(0.3, 0.7, vHere);
  float row = clamp(round(p.y / max(open, 1e-3)), -4.0, 4.0);
  float column = clamp(round(p.x), -4.0, 4.0);
  float rows = stroke(abs(p.y - row * open), 0.022, pixel.y, 0.75) * until(line, a.x, pixel.x);
  float columns = open > 0.0 ? stroke(abs(p.x - column), 0.022, pixel.x, 0.75) * until(4.0 * open, a.y, pixel.y) : 0.0;
  // Rows that still lie closer together than pixels share their light.
  float merged = clamp(4.0 * open / pixel.y, 0.0, 1.0);
  rows *= mix(1.0, clamp(open / (3.0 * pixel.y), 0.2, 1.0), merged);
  float inner = max(abs(row) < 3.5 ? rows : 0.0, abs(column) < 3.5 ? columns : 0.0);
  float outer = max(abs(row) > 3.5 ? rows : 0.0, abs(column) > 3.5 ? columns : 0.0);
  float grid = max(inner * (${num(LOOK.grid)} + 0.6 * heat), outer * (${num(LOOK.frame)} + 0.5 * heat)) * vShine.w;
  vec3 light = mix(vLight.rgb, vec3(0.8, 0.95, 1.0) * length(vLight.rgb), 0.7 * heat) * grid;
  light += vShine.rgb * vLight.w * (1.5 * outer + 0.16 * inner);
  outColour = vec4(light, 0.0);
}`;

const POINT_VS = `
uniform mat4 uViewProj;
uniform float uPx;
layout(location = 0) in vec4 iPlace; // place, radius in scene units
layout(location = 1) in vec4 iLight; // colour, 1 for a king's ring
out vec3 vColour;
flat out vec2 vCore; // radius of the core and of the whole, in pixels
flat out float vRing;
void main() {
  gl_Position = uViewProj * vec4(iPlace.xyz, 1.0);
  float pixels = iPlace.w * uPx / max(gl_Position.w, 0.05);
  float core = clamp(pixels, 0.75, 40.0);
  vCore = vec2(core, core * 3.4 + 1.0);
  vRing = iLight.w * smoothstep(1.6, 3.0, pixels);
  gl_PointSize = 2.0 * vCore.y;
  vColour = iLight.rgb * min(1.0, pixels * pixels / (core * core));
}`;

const POINT_FS = `
in vec3 vColour;
flat in vec2 vCore;
flat in float vRing;
out vec4 outColour;
void main() {
  float r = length(gl_PointCoord * 2.0 - 1.0) * vCore.y;
  float x = r / vCore.x;
  float edge = 1.0 - smoothstep(0.55 * vCore.y, vCore.y, r);
  // White-hot in the middle, its own colour towards the edge.
  float hot = exp(-3.2 * x * x);
  float light = exp(-1.6 * x * x * x) * 1.1 + 0.05 / (1.0 + 1.2 * x * x) * edge;
  float ring = clamp(1.0 - abs(r - 1.95 * vCore.x) / 0.8, 0.0, 1.0) * 0.5 * vRing;
  float most = max(vColour.r, max(vColour.g, vColour.b));
  outColour = vec4(vColour * (light + ring) + mix(vColour, vec3(most), 0.45) * 1.5 * hot, 0.0);
}`;

// A straight line, or what of it lies between a head on its way and its tail.
const LINE_VS = `
uniform mat4 uViewProj;
uniform vec2 uSize;
uniform float uScale;
layout(location = 0) in vec4 iFrom; // place, tail 0..1
layout(location = 1) in vec4 iTo;   // place, head 0..1
layout(location = 2) in vec4 iLight; // colour, width: negative for a line of even light
out vec3 vColour;
out float vSide;
flat out float vWidth;
void main() {
  float t = float(gl_VertexID >> 1);
  vec4 a = uViewProj * vec4(mix(iFrom.xyz, iTo.xyz, iFrom.w), 1.0);
  vec4 b = uViewProj * vec4(mix(iFrom.xyz, iTo.xyz, iTo.w), 1.0);
  vec4 at = mix(a, b, t);
  vec2 way = (b.xy / b.w - a.xy / a.w) * uSize;
  way = dot(way, way) > 1e-8 ? normalize(way) : vec2(1.0, 0.0);
  vWidth = abs(iLight.w) * uScale;
  vSide = (float(gl_VertexID & 1) * 2.0 - 1.0) * (0.5 * vWidth + 1.0);
  at.xy += vec2(-way.y, way.x) * vSide * 2.0 / uSize * at.w;
  // Behind the eye there is nothing to see.
  if (a.w < 0.1 || b.w < 0.1) at = vec4(2.0, 2.0, 2.0, 1.0);
  vColour = iLight.rgb * (iLight.w < 0.0 ? 1.0 : t);
  gl_Position = at;
}`;

const LINE_FS = `
in vec3 vColour;
in float vSide;
flat in float vWidth;
out vec4 outColour;
void main() {
  float cover = clamp(0.5 * vWidth + 0.5 - abs(vSide), 0.0, 1.0) * min(vWidth, 1.0);
  outColour = vec4(vColour * cover, 0.0);
}`;

// ---- The boards at play ----

const RESULTS = { '1-0': 0, '0-1': 1, '1/2-1/2': 2 };
const TONES = [LOOK.teal, LOOK.violet, LOOK.draw];
const AROUND = [[1, 0], [0, 1], [-1, 0], [0, -1], [1, 1], [-1, 1], [-1, -1], [1, -1]];
const JUMPS = [[1, 2], [2, 1], [2, -1], [1, -2], [-1, -2], [-2, -1], [-2, 1], [-1, 2]];

/** A piece that attacks the king of `colour`, or -1. */
function checker(board, colour) {
  const king = board.indexOf(6 * colour + KING);
  const x = king & 7, y = king >> 3;
  const other = 6 * (1 - colour);
  const at = (f, r) => (f < 0 || f > 7 || r < 0 || r > 7 ? -2 : board[8 * r + f] - other); // 0..5: a piece of theirs
  for (const [dx, dy] of JUMPS) if (at(x + dx, y + dy) === KNIGHT) return king + dx + 8 * dy;
  for (const dx of [-1, 1]) if (at(x + dx, y + (colour ? -1 : 1)) === PAWN) return king + dx + (colour ? -8 : 8);
  for (let i = 0; i < 8; i++) {
    const [dx, dy] = AROUND[i];
    for (let n = 1; n < 8; n++) {
      const f = x + n * dx, r = y + n * dy;
      if (f < 0 || f > 7 || r < 0 || r > 7) break;
      if (board[8 * r + f] < 0) continue;
      const type = at(f, r);
      if (type === QUEEN || type === (i < 4 ? ROOK : BISHOP)) return 8 * r + f;
      break;
    }
  }
  return -1;
}

const FACTS = 7; // of every move: from, to, taken on, rook from, rook to, who gives check, to which king; -1 for none

/** All positions and moves of all games, one after the other, in flat arrays. */
function unroll(games) {
  const plies = Int32Array.from(games, (g) => g.moves.length);
  const first = new Int32Array(games.length); // of each game's positions; its move k leads to number first + k
  let total = 0;
  games.forEach((game, g) => {
    first[g] = total;
    total += game.moves.length + 1;
  });
  const squares = new Int8Array(64 * total);
  const moves = new Int8Array(FACTS * total).fill(-1);
  const result = Uint8Array.from(games, (g) => RESULTS[g.result] ?? 2);
  const square = (uci, at) => uci.charCodeAt(at) - 97 + 8 * (uci.charCodeAt(at + 1) - 49);
  games.forEach((game, g) => {
    const board = Position.fromFen(game.start).board.slice();
    squares.set(board, 64 * first[g]);
    game.moves.forEach((uci, i) => {
      const n = first[g] + i + 1;
      const from = square(uci, 0), to = square(uci, 2);
      const piece = board[from], type = piece % 6;
      const black = piece >= 6 ? 1 : 0;
      let taken = board[to] >= 0 ? to : -1;
      if (type === PAWN && taken < 0 && (from & 7) !== (to & 7)) taken = (from & 56) + (to & 7);
      let rook = -1, goal = -1;
      board[from] = -1;
      if (taken >= 0) board[taken] = -1;
      board[to] = uci.length > 4 ? piece - type + 'pnbrqk'.indexOf(uci[4]) : piece;
      if (type === KING && Math.abs(to - from) === 2) {
        const short = to > from;
        rook = short ? from + 3 : from - 4;
        goal = short ? from + 1 : from - 1;
        board[goal] = board[rook];
        board[rook] = -1;
      }
      const check = checker(board, 1 - black);
      moves.set([from, to, taken, rook, goal, check, check < 0 ? -1 : board.indexOf(6 * (1 - black) + KING)], FACTS * n);
      squares.set(board, 64 * n);
    });
  });
  return { count: games.length, plies, first, squares, moves, result };
}

const file = (sq) => (sq & 7) - 3.5;
const rank = (sq) => (sq >> 3) - 3.5;

export class SwarmPass {
  #gl;
  #programs;
  #sheets;
  #points;
  #lines;
  #games = null;

  // Per board: the clock at which the first game of its present series began,
  // which one of its endless list that is, and what stood there before it.
  #origin = new Float64Array(BOARDS);
  #opening = new Int32Array(BOARDS);
  #oldGame = new Int32Array(BOARDS).fill(-1);
  #oldPly = new Int32Array(BOARDS);
  #begins = null; // [board][n]: seconds from the start of a board's list to its game n
  #pace = Float32Array.from({ length: BOARDS }, (_, b) => (b ? mix(...LOOK.pace, hash(b, 11)) : 0.95));
  #state = { game: 0, number: 0, start: 0, ply: 0, since: 0, after: 0, local: 0, oldGame: -1, oldPly: 0 };

  #targets = new Float32Array(3 * STRANDS);
  #ways = new Float32Array(BOARDS); // from the middle of a sheet to its target
  #arrivals = new Float32Array(STRANDS);
  #depths = new Float32Array(BOARDS);
  #place = { centre: [0, 0, 0], normal: [0, 0, 0], up: [0, 0, 0], eye: [0, 0, 0], half: LOOK.size / 2, game: 0, ply: 0, over: false, shown: 0 };
  #at = [0, 0, 0];
  #tint = [0, 0, 0]; // colours of the board being worked out
  #whites = [0, 0, 0];
  #blacks = [0, 0, 0];

  // The one sheet that is a real board, and how far.
  #near = { board: -1, amount: 0, pass: null, game: -1, ply: -1, frame: null, bounds: [[0, 0, 0], [0, 0, 0]] };

  constructor(gl) {
    this.#gl = gl;
    /** Seconds of play. */
    this.clock = 0;
    /** How many boards are there, 0..48, also in between. */
    this.count = 0;
    /** Strength of the current, 0..1. */
    this.rate = 0;
    this.light = 1;
    /** From this second of the clock on no board begins another game. */
    this.until = Infinity;
    this.strands = STRANDS;

    this.#programs = {
      sheet: program(gl, SHEET_VS, SHEET_FS),
      point: program(gl, POINT_VS, POINT_FS),
      line: program(gl, LINE_VS, LINE_FS),
    };
    this.#sheets = this.#list(BOARDS, 12, 1);
    this.#points = this.#list(POINTS, POINT_FLOATS, 0);
    this.#lines = this.#list(LINES, LINE_FLOATS, 1);
    this.target = entrance;

    const self = this;
    /** For the picture: { pass, light }, `light` as in Galaxy.addPass. */
    this.passes = [
      {
        light: false,
        pass: {
          get hidden() { return self.#hidden || self.#near.board < 0 || self.#near.amount <= 0; },
          bounds: () => self.#nearBounds(),
          draw: (frame) => self.#drawNear(frame),
        },
      },
      {
        light: true,
        pass: {
          get hidden() { return self.#hidden; },
          draw: (frame) => self.#drawLight(frame),
        },
      },
    ];
  }

  get #hidden() {
    return this.light <= 0 || this.count <= 0 || !this.#games;
  }

  // ---- What is played ----

  /** games: [{ start, moves: [uci], result }]. Board 0 begins its first at clock 0, all others are in the middle of theirs. */
  setGames(games) {
    const all = (this.#games = unroll(games));
    this.#begins = CENTRES.map((_, b) => {
      const list = new Float64Array(all.count + 1);
      for (let n = 0; n < all.count; n++) list[n + 1] = list[n] + this.#seconds(b, n);
      return list;
    });
    this.reset();
  }

  /** As fresh after `setGames`: nothing restarted, no end, no real board. */
  reset() {
    this.until = Infinity;
    this.#near.board = -1;
    if (!this.#games) return;
    for (let b = 0; b < BOARDS; b++) {
      this.#opening[b] = 0;
      this.#oldGame[b] = -1;
      this.#origin[b] = b ? -(0.06 + 0.7 * hash(b, 5)) * this.#seconds(b, 0) : 1 - LOOK.intro;
    }
  }

  /** From now on board i plays its present game again from the first move; -1: every board goes on with its next one. */
  restart(i) {
    const { clock } = this;
    const again = (b, origin, next) => {
      const s = this.#locate(b);
      // A board that is still waiting to begin keeps what stands on it.
      if (clock >= this.#origin[b]) {
        this.#oldGame[b] = s.game;
        this.#oldPly[b] = s.ply;
      }
      this.#opening[b] = (s.number + next) % this.#games.count;
      this.#origin[b] = origin;
    };
    if (i >= 0) again(i, clock, 0);
    else {
      for (let b = 0; b < BOARDS; b++) again(b, clock + LOOK.restart * (b / BOARDS) ** 0.7, 1);
      this.until = Infinity;
    }
  }

  /**
   * Sheet k becomes a real board as `amount` goes from 0 to 1; only one at a
   * time. The first call builds the pieces: with amount 0 it does so ahead.
   */
  near(k, amount) {
    const near = this.#near;
    near.pass ??= new BoardPass(this.#gl);
    if (near.board !== k) near.game = -1;
    near.board = k;
    near.amount = clamp01(amount);
  }

  /**
   * The place of board i and what goes on there at the present clock. `eye` is
   * where a real board is best watched from. The object is reused.
   */
  boardAt(i) {
    const out = this.#place;
    const away = (LOOK.real * LOOK.size) / 2, below = radians(LOOK.below);
    for (let k = 0; k < 3; k++) {
      out.centre[k] = CENTRES[i][k];
      out.normal[k] = NORMAL[k];
      out.up[k] = UP[k];
      out.eye[k] = CENTRES[i][k] + away * (NORMAL[k] * Math.cos(below) - UP[k] * Math.sin(below));
    }
    out.shown = shownOf(i, this.count);
    if (!this.#games) return out;
    const s = this.#locate(i);
    out.game = s.game;
    out.ply = s.ply;
    out.over = s.after > 0;
    return out;
  }

  /** The nearest board there is that a line of sight meets, or -1. */
  pick(origin, direction) {
    const slope = direction[0] * NORMAL[0] + direction[1] * NORMAL[1] + direction[2] * NORMAL[2];
    if (Math.abs(slope) < 1e-6) return -1;
    let found = -1, least = Infinity;
    for (let b = 0; b < BOARDS; b++) {
      if (shownOf(b, this.count) < 0.5) continue;
      const centre = CENTRES[b];
      let t = 0, x = 0, y = 0;
      for (let k = 0; k < 3; k++) t += (centre[k] - origin[k]) * NORMAL[k];
      t /= slope;
      if (t <= 0 || t >= least) continue;
      for (let k = 0; k < 3; k++) {
        const d = origin[k] + direction[k] * t - centre[k];
        x += d * RIGHT[k];
        y += d * UP[k];
      }
      if (Math.max(Math.abs(x), Math.abs(y)) > LOOK.size / 2) continue;
      least = t;
      found = b;
    }
    return found;
  }

  /** How many positions are played, each of which sends its spark, from one second of the clock to another a moment later. */
  sparks(from, to) {
    if (!this.#games) return 0;
    const now = this.clock;
    let sum = 0;
    this.clock = to;
    for (let b = 0; b < BOARDS && b < this.count; b++) {
      const s = this.#locate(b);
      for (let k = s.ply; k > 0 && this.#lands(b, s.start, k) > from; k--) if (this.#lands(b, s.start, k) <= to) sum++;
    }
    this.clock = now;
    return sum;
  }

  /** The second of the clock at which the first spark leaves board 0. */
  get firstSpark() {
    return this.#lands(0, this.#origin[0], 1);
  }

  /** Seconds the sparks of board 0 fly. */
  get flight() {
    return this.#ways[0] / LOOK.speed;
  }

  /** (k) => [x, y, z]: where strand k ends, for all `strands` of them, read at once. */
  set target(f) {
    for (let k = 0; k < STRANDS; k++) this.#targets.set(f(k), 3 * k);
    for (let b = 0; b < BOARDS; b++) {
      const o = 3 * STRAND[b], [x, y, z] = CENTRES[b];
      this.#ways[b] = Math.hypot(this.#targets[o] - x, this.#targets[o + 1] - y, this.#targets[o + 2] - z);
    }
  }

  /** Which game a board plays as number n of its list. */
  #gameOf(b, n) {
    return (b + 29 * n) % this.#games.count;
  }

  /** How long game n of a board's list takes, with all around it. */
  #seconds(b, n) {
    return LOOK.intro + this.#games.plies[this.#gameOf(b, n)] * this.#pace[b] + LOOK.rest;
  }

  /** When move k (from 1) begins, in seconds after the start of a game. */
  #moves(b, k) {
    return LOOK.intro + this.#pace[b] * (k - 1 + (k > 1 ? LOOK.uneven * hash(b, k) : 0));
  }

  #lands(b, start, k) {
    return start + this.#moves(b, k) + LOOK.glide;
  }

  /** What stands on board b at the present clock. The object is reused. */
  #locate(b) {
    const s = this.#state;
    const { count, plies } = this.#games;
    const { clock } = this;
    const origin = this.#origin[b], opening = this.#opening[b];
    const list = this.#begins[b];
    // Whoever may not begin again stays where the last game ended.
    const t = Math.max(0, Math.min(clock, this.until) - origin) + list[opening];
    const round = Math.floor(t / list[count]);
    const inside = t - round * list[count];
    let low = 0, high = count - 1;
    while (low < high) {
      const middle = (low + high + 1) >> 1;
      if (list[middle] <= inside) low = middle;
      else high = middle - 1;
    }
    s.number = low;
    s.game = this.#gameOf(b, low);
    s.start = origin + round * list[count] + list[low] - list[opening];
    if (round * count + low > opening) {
      s.oldGame = this.#gameOf(b, (low + count - 1) % count);
      s.oldPly = plies[s.oldGame];
    } else {
      s.oldGame = this.#oldGame[b];
      s.oldPly = this.#oldPly[b];
    }
    const local = (s.local = clock - s.start);
    let k = Math.min(plies[s.game], Math.max(0, Math.floor((local - LOOK.intro) / this.#pace[b]) + 1));
    if (k > 0 && local < this.#moves(b, k)) k--;
    s.ply = k;
    s.since = k ? local - this.#moves(b, k) : 0;
    s.after = k === plies[s.game] ? s.since - LOOK.glide : 0; // seconds since the game ended
    if (local < 0 && s.oldGame >= 0) {
      // It still waits to begin.
      s.game = s.oldGame;
      s.ply = s.oldPly;
      s.since = s.after = 99;
    }
    return s;
  }

  // ---- The picture of a moment ----

  #update(frame) {
    this.#sheets.count = this.#points.count = this.#lines.count = 0;
    this.#arrivals.fill(0);
    const { viewProj: m } = frame;
    let nearest = Infinity, farthest = -Infinity;
    for (let b = 0; b < BOARDS; b++) {
      const [x, y, z] = CENTRES[b];
      const w = (this.#depths[b] = m[3] * x + m[7] * y + m[11] * z + m[15]);
      nearest = Math.min(nearest, w);
      farthest = Math.max(farthest, w);
    }
    const gain = this.light * (1 - 0.6 * (frame.dim ?? 0));
    const { light, blue } = LOOK.depth;
    const near = this.#near;
    const others = near.board < 0 ? 1 : mix(1, LOOK.others, smoothstep(0, 1, near.amount));
    for (let b = 0; b < BOARDS; b++) {
      const here = shownOf(b, this.count);
      if (here <= 0) continue;
      const depth = clamp01((this.#depths[b] - Math.max(nearest, 1)) / Math.max(1, farthest - nearest));
      const own = b === near.board ? 1 : others * smoothstep(...LOOK.close, this.#depths[b]);
      if (own > 0) this.#play(b, here, gain * own * light[0] * (light[1] / light[0]) ** depth, blue * depth);
    }
    for (let k = 0; k < STRANDS; k++) {
      const flare = this.#arrivals[k];
      if (flare < 0.01) continue;
      const o = 3 * k, light = 1.7 * Math.tanh(0.8 * flare);
      for (let i = 0; i < 3; i++) this.#at[i] = this.#targets[o + i];
      this.#put(this.#points, this.#at, 0.045, 0.6 * light, 0.95 * light, light, 0);
    }
    for (const list of [this.#sheets, this.#points, this.#lines]) this.#send(list);
  }

  #send({ buffer, data, count, floats }) {
    if (!count) return;
    const gl = this.#gl;
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, data, 0, count * floats);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
  }

  /** One sheet: its lines, its points, what flies on it and from it. */
  #play(b, here, light, blue) {
    const s = this.#locate(b);
    const { squares, moves, first, result } = this.#games;
    const { game, ply, since, after, local, oldGame, oldPly } = s;
    const real = b === this.#near.board ? this.#near.amount : 0;
    const flat = light * (1 - smoothstep(0, 0.7, real)); // of what the real board replaces

    const shine = after > 0 ? smoothstep(0, LOOK.shineUp, after) * Math.exp(-Math.max(0, after - LOOK.shineUp) / LOOK.shine) : 0;
    const rests = after > 0 ? smoothstep(0.7, 2, after) : oldGame >= 0 ? 1 - smoothstep(0.2, 1, local) : 0;
    const level = mix(1, LOOK.resting, rests);
    for (let k = 0; k < 3; k++) {
      const far = k === 0 ? 0.12 : k === 1 ? 0.3 : 1;
      this.#tint[k] = light * mix(LOOK.line[k], 0.8 * far, blue);
      this.#whites[k] = LOOK.whiteLight * flat * level * mix(LOOK.white[k], 0.5 + 0.5 * far, blue);
      this.#blacks[k] = LOOK.blackLight * flat * level * LOOK.black[k];
    }
    const tone = TONES[result[game]];
    this.#sheet(CENTRES[b], here, this.#tint, 1.6 * light * shine, tone, 1 - smoothstep(0.2, 0.9, real));

    const at = this.#at;
    if (here < 0.6) {
      // The point of light it begins with.
      const spot = 2.2 * light * smoothstep(0, 0.1, here) * (1 - smoothstep(0.2, 0.55, here));
      this.#on(b, 0, 0);
      this.#put(this.#points, at, 0.18 * SQUARE, 0.82 * spot, 0.95 * spot, spot, 0);
    }

    const changing = local >= 0 && local < LOOK.intro && oldGame >= 0;
    if (changing && local < 0.62) {
      // The points of the last game go out, one after the other.
      const base = 64 * (first[oldGame] + oldPly);
      for (let sq = 0; sq < 64; sq++) {
        const code = squares[base + sq];
        const start = 0.5 * hash(sq, b);
        if (code >= 0) this.#point(b, code, file(sq), rank(sq), 1 - smoothstep(start, start + 0.1, local), 0, 0);
      }
    }

    const n = first[game] + ply;
    const base = 64 * n, facts = FACTS * n;
    const flying = ply > 0 && since < LOOK.glide;
    const k = flying ? glideEase(since / LOOK.glide) : 1;
    const from = moves[facts], to = moves[facts + 1], taken = moves[facts + 2], rookFrom = moves[facts + 3], rookTo = moves[facts + 4];
    for (let sq = 0; sq < 64; sq++) {
      let code = squares[base + sq];
      if (code < 0) continue;
      let x = file(sq), y = rank(sq), there = 1, gold = 0, flare = 0;
      if (changing) {
        const start = 0.55 + 0.5 * hash(sq, b + 31);
        there = smoothstep(start, start + 0.08, local);
        flare = there * Math.exp(-Math.max(0, local - start) / 0.09);
      }
      if (here < 1) {
        // Out of the middle, one after the other, straight to their squares.
        const start = 0.5 + 0.4 * hash(sq, b + 60);
        const way = clamp01((here - start) / 0.1);
        if (way <= 0) continue;
        const gone = 1 - (1 - way) ** 3;
        x *= gone;
        y *= gone;
        flare = 1 - way;
      }
      if (there <= 0) continue;
      if (flying && (sq === to || sq === rookTo)) {
        const start = sq === to ? from : rookFrom;
        if (sq === to) code = squares[base - 64 + from];
        x = mix(file(start), x, k);
        y = mix(rank(start), y, k);
      }
      if (ply > 0 && (sq === to || sq === rookTo)) gold = 1 - smoothstep(LOOK.glide, LOOK.glide + 0.35, since);
      this.#point(b, code, x, y, there, gold, flare);
    }
    if (ply === 0 || here < 1) return;

    if (since < LOOK.glide + 3 * LOOK.fade) {
      const fades = Math.exp(-Math.max(0, since - LOOK.glide) / LOOK.fade) * flat * 1.25;
      this.#stroke(b, from, to, k, LOOK.gold, fades, 1.25);
      if (rookFrom >= 0) this.#stroke(b, rookFrom, rookTo, k, LOOK.gold, 0.7 * fades, 1.1);
    }
    if (taken >= 0) {
      const code = squares[base - 64 + taken];
      const age = since - 0.7 * LOOK.glide;
      if (age < 0) this.#point(b, code, file(taken), rank(taken), 1, 0, 0);
      else if (age < LOOK.burst) {
        const t = age / LOOK.burst, out = 1 - (1 - t) ** 3;
        const colours = code >= 6 ? this.#blacks : this.#whites;
        const specks = 2 + (taken & 1);
        for (let i = 0; i < specks; i++) {
          const angle = 6.2832 * (hash(n, 3) + i / specks);
          this.#on(b, file(taken) + 0.95 * out * Math.cos(angle), rank(taken) + 0.95 * out * Math.sin(angle));
          const left = 1.5 * (1 - t) ** 1.5;
          this.#put(this.#points, at, 0.06 * SQUARE, colours[0] * left, colours[1] * left, colours[2] * left, 0);
        }
      }
    }
    const check = moves[facts + 5], landed = since - LOOK.glide;
    if (check >= 0 && landed > 0 && landed < 5 * LOOK.check) {
      const flash = smoothstep(0, 0.05, landed) * Math.exp(-Math.max(0, landed - 0.05) / (LOOK.check / 2)) * flat * 1.1;
      this.#stroke(b, check, moves[facts + 6], 1, LOOK.draw, flash, -0.9);
    }
    this.#emit(b, s, light);
  }

  /** Puts a place on sheet b, in squares from its middle, into #at. */
  #on(b, x, y) {
    for (let k = 0; k < 3; k++) this.#at[k] = CENTRES[b][k] + SQUARE * (RIGHT[k] * x + UP[k] * y);
  }

  #point(b, code, x, y, there, gold, flare) {
    const type = code % 6;
    const colours = code >= 6 ? this.#blacks : this.#whites;
    const light = there * (1 + 1.5 * flare + 0.5 * gold);
    const own = light * (1 - 0.75 * gold), other = light * 0.75 * gold * (this.#whites[0] + this.#blacks[2]) * 0.55;
    this.#on(b, x, y);
    this.#put(
      this.#points, this.#at, LOOK.points[type] * SQUARE,
      colours[0] * own + LOOK.gold[0] * other, colours[1] * own + LOOK.gold[1] * other, colours[2] * own + LOOK.gold[2] * other,
      type === KING ? 1 : 0,
    );
  }

  #stroke(b, from, to, k, colour, light, width) {
    if (light < 0.004) return;
    this.#on(b, file(from), rank(from));
    const [x, y, z] = this.#at;
    this.#on(b, file(to), rank(to));
    this.#line(x, y, z, 0, this.#at, k, colour, light, width);
  }

  #sheet(centre, here, line, shine, tone, grid) {
    const { data } = this.#sheets;
    let o = 12 * this.#sheets.count++;
    for (let k = 0; k < 3; k++) {
      data[o + k] = centre[k];
      data[o + 4 + k] = line[k];
      data[o + 8 + k] = tone[k];
    }
    data[o + 3] = here;
    data[o + 7] = shine;
    data[o + 11] = grid;
  }

  #put(list, at, radius, r, g, b, ring) {
    if (list.count === list.room) return;
    const { data } = list;
    let o = POINT_FLOATS * list.count++;
    data[o++] = at[0];
    data[o++] = at[1];
    data[o++] = at[2];
    data[o++] = radius;
    data[o++] = r;
    data[o++] = g;
    data[o++] = b;
    data[o] = ring;
  }

  #line(x, y, z, tail, to, head, colour, light, width) {
    const list = this.#lines;
    if (list.count === LINES) return;
    const { data } = list;
    let o = LINE_FLOATS * list.count++;
    data[o++] = x;
    data[o++] = y;
    data[o++] = z;
    data[o++] = tail;
    data[o++] = to[0];
    data[o++] = to[1];
    data[o++] = to[2];
    data[o++] = head;
    data[o++] = colour[0] * light;
    data[o++] = colour[1] * light;
    data[o++] = colour[2] * light;
    data[o] = width;
  }

  /** The sparks of a board that are still on their way. Each played position sends one; the faster it goes, the more follow it. */
  #emit(b, { game, start, ply }, light) {
    const { rate, clock } = this;
    const main = Math.sqrt(light * this.light) * smoothstep(0, 0.06, rate);
    if (main <= 0) return;
    const { first, moves } = this.#games;
    const { followers } = LOOK;
    const strand = STRAND[b], goal = this.#at;
    const pace = this.#pace[b];
    // From afar they fly faster, so that all arrive in good time.
    const speed = LOOK.speed * Math.sqrt(this.#ways[b] / this.#ways[0]);
    const flight = this.#ways[b] / speed;
    for (let k = ply; k > 0; k--) {
      const left = this.#lands(b, start, k);
      if (clock - left > flight + pace + 0.6) break;
      const next = this.#lands(b, start, k + 1) - left;
      this.#on(b, file(moves[FACTS * (first[game] + k) + 1]), rank(moves[FACTS * (first[game] + k) + 1]));
      const [x, y, z] = this.#at;
      for (let i = 0; i < 3; i++) goal[i] = this.#targets[3 * strand + i];
      for (let i = 0; i <= followers; i++) {
        // Those halfway between two come first, so that they thicken evenly.
        const turn = i === 3 ? 0 : i % 2 ? 1 : 2;
        const strength = i ? smoothstep(0.16 + 0.24 * turn, 0.46 + 0.24 * turn, rate) : 1;
        if (strength <= 0) continue;
        const age = clock - left - (next * (i + (i ? 0.7 * (hash(b * 64 + i, k) - 0.5) : 0))) / (followers + 1);
        if (age <= 0) continue;
        const head = age / flight;
        const tail = head - (i ? LOOK.tail[0] * (0.6 + 0.8 * hash(i, k + b)) : LOOK.tail[1]) / this.#ways[b];
        if (head > 1) this.#arrivals[strand] += (i ? 0.25 : 1) * strength * main * Math.exp((-(head - 1) * flight) / 0.09);
        if (tail >= 1) continue;
        this.#line(x, y, z, Math.max(0, tail), goal, Math.min(1, head), SPARK, main * strength * (i ? 0.6 : 1.7), i ? 0.9 : 1.25);
      }
    }
  }

  // ---- Drawing ----

  #drawLight(frame) {
    if (this.#hidden) return;
    this.#update(frame);
    const { gl } = frame;
    gl.disable(gl.DEPTH_TEST);
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.FUNC_ADD);
    gl.blendFunc(gl.ONE, gl.ONE);
    const use = (name) => {
      const { program: handle, uniforms: u } = this.#programs[name];
      gl.useProgram(handle);
      gl.uniformMatrix4fv(u.uViewProj, false, frame.viewProj);
      return u;
    };
    use('sheet');
    gl.bindVertexArray(this.#sheets.array);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, this.#sheets.count);
    if (this.#lines.count) {
      const u = use('line');
      gl.uniform2f(u.uSize, frame.width, frame.height);
      gl.uniform1f(u.uScale, frame.height / PICTURE);
      gl.bindVertexArray(this.#lines.array);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, this.#lines.count);
    }
    if (this.#points.count) {
      const u = use('point');
      gl.uniform1f(u.uPx, 0.5 * frame.proj[5] * frame.height);
      gl.bindVertexArray(this.#points.array);
      gl.drawArrays(gl.POINTS, 0, this.#points.count);
    }
    gl.bindVertexArray(null);
    gl.blendFunc(gl.ONE, gl.ONE);
    gl.disable(gl.BLEND);
  }

  // ---- The one real board ----

  /** Brings its board to the present move: what stood there before, and the move itself. */
  #follow() {
    const near = this.#near;
    const { pass, board } = near;
    const s = this.#locate(board);
    if (near.game === s.game && near.ply === s.ply && near.start === s.start) return;
    near.game = s.game;
    near.ply = s.ply;
    near.start = s.start;
    const { squares, moves, first } = this.#games;
    const standing = (n) => ({ board: squares.subarray(64 * n, 64 * n + 64) });
    const n = first[s.game] + s.ply;
    const long = -1e6; // that ago: nothing moves any more
    if (s.ply === 0) {
      if (s.oldGame >= 0) pass.setPosition(standing(first[s.oldGame] + s.oldPly), { time: long });
      pass.setPosition(standing(n), { time: s.oldGame >= 0 ? s.start + 0.3 : long });
      return;
    }
    pass.setPosition(standing(n - 1), { time: long });
    const [from, to, taken, rookFrom, rookTo] = moves.subarray(FACTS * n, FACTS * n + 5);
    const move = {
      from,
      to,
      captured: taken < 0 ? -1 : squares[64 * (n - 1) + taken],
      captureSquare: taken,
      castle: rookFrom < 0 ? null : { from: rookFrom, to: rookTo },
    };
    pass.setPosition(standing(n), { time: s.start + this.#moves(board, s.ply), move, duration: LOOK.glide + 0.1 });
  }

  /** From the page's own board to this sheet: the same board, elsewhere, turned and smaller. */
  #turn(board) {
    const k = SQUARE / BOARD.square, centre = CENTRES[board], c = BOARD.centre;
    const m = new Float32Array(16);
    for (let i = 0; i < 3; i++) {
      m[i] = k * RIGHT[i];
      m[4 + i] = k * NORMAL[i];
      m[8 + i] = -k * UP[i];
      m[12 + i] = centre[i] - (m[i] * c[0] + m[4 + i] * c[1] + m[8 + i] * c[2]);
    }
    m[15] = 1;
    return m;
  }

  #nearBounds() {
    const near = this.#near;
    this.#follow();
    const box = near.pass.bounds(this.clock);
    const m = this.#turn(near.board);
    const [low, high] = near.bounds;
    low.fill(Infinity);
    high.fill(-Infinity);
    for (let corner = 0; corner < 8; corner++) {
      const x = box[corner & 1][0], y = box[(corner >> 1) & 1][1], z = box[corner >> 2][2];
      for (let i = 0; i < 3; i++) {
        const p = m[i] * x + m[4 + i] * y + m[8 + i] * z + m[12 + i];
        low[i] = Math.min(low[i], p);
        high[i] = Math.max(high[i], p);
      }
    }
    return near.bounds;
  }

  /** The board of board.js believes it stands in its usual place: the picture is turned instead. */
  #drawNear(frame) {
    const near = this.#near;
    this.#follow();
    const m = this.#turn(near.board);
    const own = (near.frame ??= { viewProj: new Float32Array(16), eye: new Float32Array(3), proj: new Float32Array(16) });
    const { viewProj, eye, proj } = own;
    const v = frame.viewProj, k2 = (SQUARE / BOARD.square) ** 2;
    for (let c = 0; c < 4; c++) {
      for (let r = 0; r < 4; r++) {
        viewProj[4 * c + r] = v[r] * m[4 * c] + v[4 + r] * m[4 * c + 1] + v[8 + r] * m[4 * c + 2] + v[12 + r] * m[4 * c + 3];
      }
    }
    for (let c = 0; c < 3; c++) {
      eye[c] = 0;
      for (let i = 0; i < 3; i++) eye[c] += ((frame.eye[i] - m[12 + i]) * m[4 * c + i]) / k2;
    }
    proj.set(frame.proj);
    proj[5] *= SQUARE / BOARD.square;
    const { pass } = near;
    pass.reveal = near.amount;
    pass.light = this.light;
    pass.draw({ ...frame, viewProj, eye, proj, time: this.clock });
  }

  // ---- Setting up ----

  /** Room for `room` things of vec4s, one of each per instance (`each` 1) or per vertex. */
  #list(room, floats, each) {
    const gl = this.#gl;
    const data = new Float32Array(room * floats);
    const array = gl.createVertexArray(), buffer = gl.createBuffer();
    gl.bindVertexArray(array);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, data.byteLength, gl.DYNAMIC_DRAW);
    for (let i = 0; i < floats / 4; i++) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, 4, gl.FLOAT, false, 4 * floats, 16 * i);
      gl.vertexAttribDivisor(i, each);
    }
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    return { array, buffer, data, floats, room, count: 0 };
  }
}
