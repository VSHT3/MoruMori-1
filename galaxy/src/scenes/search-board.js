// The page's board as the scene Search shows it: a small one that keeps its
// angle to the viewer and its corner of the picture, whatever the camera does.
// Pieces can fly from any position to any other, with a streak of light behind
// them, and the squares of a move can be lit.

import { BOARD, squarePosition } from '../scene.js';
import { LOOK as BODY } from '../gl/galaxy.js';
import { firstUse, program } from '../gl/util.js';

const LOOK = {
  streak: { width: 1.9, light: 1.5, height: 0.4 }, // half the soft profile in pixels, light at the head, height above the board
  square: { fill: 0.16, frame: 1.1, rise: 0.12, fade: 0.35 }, // light; seconds
};

const HALF = 4.66 * BOARD.square; // of the glass, with its edge
const TALL = 1.55; // a king that is lifted
const FLOATS = 10; // per corner: two places, then two coordinates, light, kind
const MOST = 72; // streaks and squares at a time

const clamp = (x, low, high) => Math.min(high, Math.max(low, x));

const VS = `#version 300 es
precision highp float;
layout(location = 0) in vec3 aFrom;
layout(location = 1) in vec3 aTo;
layout(location = 2) in vec4 aHow;
uniform mat4 uViewProj;
uniform vec2 uSize;
uniform float uWidth;
out vec3 vAt;
flat out float vKind;
void main() {
  vKind = aHow.w;
  vAt = aHow.xyz;
  if (aHow.w > 0.5) {
    gl_Position = uViewProj * vec4(aFrom + vec3(aHow.x, 0.0, aHow.y) * ${(BOARD.square / 2).toFixed(3)}, 1.0);
    return;
  }
  vec4 a = uViewProj * vec4(aFrom, 1.0), b = uViewProj * vec4(aTo, 1.0);
  vec2 along = (b.xy / b.w - a.xy / a.w) * uSize;
  along /= max(length(along), 1e-4);
  gl_Position = aHow.x < 0.0 ? a : b;
  gl_Position.xy += vec2(-along.y, along.x) * aHow.y * uWidth * 2.0 / uSize * gl_Position.w;
}`;

const FS = `#version 300 es
precision highp float;
in vec3 vAt;
flat in float vKind;
out vec4 color;
const vec3 GOLD = vec3(${BODY.colour.gold.join(', ')});
const vec3 WHITE = vec3(${BODY.colour.white.map((x) => x.toFixed(2)).join(', ')});
void main() {
  if (vKind > 0.5) {
    float edge = max(abs(vAt.x), abs(vAt.y));
    float frame = smoothstep(0.78, 0.92, edge) * (1.0 - smoothstep(0.94, 1.0, edge));
    color = vec4(GOLD * vAt.z * (${LOOK.square.fill} + ${LOOK.square.frame} * frame), 0.0);
    return;
  }
  float t = 0.5 + 0.5 * vAt.x;
  float across = 1.0 - vAt.y * vAt.y;
  color = vec4(mix(GOLD, WHITE, 0.6 * t * t) * vAt.z * across * across * t * sqrt(t), 0.0);
}`;

/** The corners of a box that the board and its pieces stay in, from the middle of the board. */
const BOX = [[-0.08, HALF], [TALL, HALF - 0.55 * BOARD.square]].flatMap(([y, r]) => [-1, 1].flatMap((x) => [-1, 1].map((z) => [x * r, y, z * r])));

/** The axes of a view, as in Camera. */
function axesOf(azimuth, elevation) {
  const [sa, ca, se, ce] = [Math.sin(azimuth), Math.cos(azimuth), Math.sin(elevation), Math.cos(elevation)];
  return { right: [ca, 0, -sa], up: [-sa * se, ce, -ca * se], back: [sa * ce, se, ca * ce] };
}

const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

/**
 * A seat says how the board is seen: from which angles (radians), where its middle is in
 * the picture (x, y from -1 to 1), how far away, and `lens`: 0 as a thing beside
 * the line of sight is seen, 1 as if one looked straight at it.
 * This one fits the board into a box of the picture, whose lower left corner
 * and size are given in parts of the picture.
 */
export function seatFor({ left, bottom, width, height }, { azimuth, elevation, tall, aspect }) {
  const { right, up, back } = axesOf(azimuth, elevation);
  let depth = 20;
  let low;
  let size;
  for (let i = 0; i < 6; i++) {
    const seen = BOX.map((p) => {
      const w = depth - dot(p, back);
      return [dot(p, right) / (w * tall * aspect), dot(p, up) / (w * tall)];
    });
    low = [0, 1].map((k) => Math.min(...seen.map((p) => p[k])));
    size = [0, 1].map((k) => (Math.max(...seen.map((p) => p[k])) - low[k]) / 2);
    depth *= Math.max(size[0] / width, size[1] / height);
  }
  return { azimuth, elevation, x: -1 + 2 * left - low[0], y: -1 + 2 * bottom - low[1], depth, lens: 1 };
}

/** For `compileAhead`. */
export const SEARCH_BOARD_SOURCES = [[VS, FS]];

export class SearchBoard {
  hidden = true;
  #gl;
  #board;
  #light;
  #corners = [[0, 0, 0], [0, 0, 0]];
  #frame = { viewProj: new Float32Array(16), eye: new Float32Array(3) };
  #view = new Float32Array(16); // from the board's own place to the eye
  #eye = [0, 0, 0];
  #shift = [0, 0]; // of the picture
  #sight = null; // the camera of this frame: { eye, right, up, forward, tall, aspect }

  #squares = null; // the pieces on show
  #streaks = []; // { from, to, start, seconds, life }
  #lit = new Map(); // square -> { since, until }
  #data = new Float32Array(MOST * 6 * FLOATS);

  constructor(board, gl) {
    this.#gl = gl;
    this.#board = board;
    const vao = gl.createVertexArray();
    const buffer = gl.createBuffer();
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, this.#data.byteLength, gl.DYNAMIC_DRAW);
    [[3, 0], [3, 3], [4, 6]].forEach(([size, at], i) => {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, size, gl.FLOAT, false, 4 * FLOATS, 4 * at);
    });
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    this.#light = { ...program(gl, VS, FS), vao, buffer };
  }

  get light() {
    return this.#board.light;
  }

  /** One step for the program, as in tree.js, but for the target of the solid things. */
  firstUses() {
    return [() => firstUse(this.#gl, this.#light.program, this.#light.vao, this.#gl.TRIANGLES)];
  }

  // ---- Its place in the picture ----

  /** Puts it into a seat, as seen by this camera. */
  seat({ azimuth, elevation, x, y, depth, lens }, camera, aspect) {
    const tall = Math.tan((camera.fov * Math.PI) / 360);
    const { right, up, back } = axesOf(azimuth, elevation);
    const place = [(1 - lens) * x * depth * tall * aspect, (1 - lens) * y * depth * tall, -depth];
    [right, up, back].forEach((axis, row) => {
      for (let k = 0; k < 3; k++) this.#view[4 * k + row] = axis[k];
      this.#view[12 + row] = place[row] - dot(axis, BOARD.centre);
      this.#view[4 * row + 3] = 0;
    });
    this.#view[15] = 1;
    for (let k = 0; k < 3; k++) this.#eye[k] = BOARD.centre[k] - place[0] * right[k] - place[1] * up[k] - place[2] * back[k];
    this.#shift = [lens * x, lens * y];
    this.#sight = { eye: [...camera.eye], ...camera.axes(), tall, aspect };
  }

  /** The same place in the picture, as two corners of a box in the scene of the camera. */
  bounds(time) {
    const box = this.#board.bounds(time);
    const v = this.#view;
    const { eye, right, up, forward, tall, aspect } = this.#sight;
    const [low, high] = this.#corners;
    low.fill(Infinity);
    high.fill(-Infinity);
    for (let corner = 0; corner < 8; corner++) {
      const x = box[corner & 1][0];
      const y = box[(corner >> 1) & 1][1];
      const z = box[corner >> 2][2];
      const depth = -(v[2] * x + v[6] * y + v[10] * z + v[14]);
      const across = v[0] * x + v[4] * y + v[8] * z + v[12] + this.#shift[0] * depth * tall * aspect;
      const above = v[1] * x + v[5] * y + v[9] * z + v[13] + this.#shift[1] * depth * tall;
      for (let k = 0; k < 3; k++) {
        const at = eye[k] + depth * forward[k] + across * right[k] + above * up[k];
        low[k] = Math.min(low[k], at);
        high[k] = Math.max(high[k], at);
      }
    }
    return this.#corners;
  }

  // ---- What is on it ----

  /** Takes over what stands on the page's board. */
  begin(position) {
    this.#squares = Int8Array.from(position.board);
    this.#streaks = [];
    this.#lit.clear();
  }

  /** Lifts a piece that is about to move, or none (-1). */
  lift(square) {
    this.#board.hold(square, square < 0 ? null : squarePosition(square));
  }

  /** Lights squares from `time` for so many seconds. */
  shine(squares, time, seconds) {
    for (const square of squares) this.#lit.set(square, { since: Math.min(this.#lit.get(square)?.since ?? time, time), until: time + seconds });
  }

  /** Brings a position onto the board: as a `move`, or every piece that stands elsewhere flies there. */
  show(position, { time, seconds, move = null, life = 0 }) {
    const before = this.#squares;
    const after = Int8Array.from(position.board);
    const pairs = [];
    if (move) {
      pairs.push([move.from, move.to]);
      if (move.castle) pairs.push([move.castle.from, move.castle.to]);
    } else {
      const free = [];
      for (let sq = 0; sq < 64; sq++) if (after[sq] >= 0 && after[sq] !== before[sq]) free.push(sq);
      for (let sq = 0; sq < 64; sq++) {
        if (before[sq] < 0 || before[sq] === after[sq]) continue;
        const at = free.findIndex((to) => after[to] === before[sq]);
        if (at < 0) continue;
        pairs.push([sq, free.splice(at, 1)[0]]);
        // A piece in the hand goes to its new square, wherever that is.
        this.#board.hold(sq, squarePosition(sq));
      }
    }
    // The board lets short ways from the hand take less time.
    const way = move ? Math.hypot((move.to & 7) - (move.from & 7), (move.to >> 3) - (move.from >> 3)) : 2;
    this.#board.setPosition(position, { time, move, duration: move?.lifted ? seconds / clamp(way / 2, 0.4, 1) : seconds });
    this.#squares = after;
    this.#streaks = this.#streaks.filter(({ start, seconds: took, life: left }) => time < start + took + 5 * left).slice(-40);
    if (life > 0) for (const [from, to] of pairs) this.#streaks.push({ from: squarePosition(from), to: squarePosition(to), start: time, seconds, life });
  }

  // ---- Drawing ----

  draw(frame) {
    const { viewProj, eye } = this.#frame;
    Object.assign(this.#frame, frame, { viewProj, eye });
    const v = this.#view;
    const { proj } = frame;
    for (let c = 0; c < 16; c += 4) {
      for (let row = 0; row < 4; row++) viewProj[c + row] = proj[row] * v[c] + proj[4 + row] * v[c + 1] + proj[8 + row] * v[c + 2] + proj[12 + row] * v[c + 3];
      viewProj[c] += this.#shift[0] * viewProj[c + 3];
      viewProj[c + 1] += this.#shift[1] * viewProj[c + 3];
    }
    eye.set(this.#eye);
    this.#board.draw(this.#frame);
    this.#drawLights(this.#frame);
  }

  #drawLights(frame) {
    const { time } = frame;
    const gain = this.#board.light;
    let at = 0;
    const quad = (from, to, light, kind) => {
      if (at === MOST || light < 0.004) return;
      const data = this.#data;
      let o = 6 * FLOATS * at++;
      for (const corner of [0, 1, 2, 2, 1, 3]) {
        for (let k = 0; k < 3; k++) {
          data[o + k] = from[k];
          data[o + 3 + k] = to[k];
        }
        data[o + 6] = corner & 1 ? 1 : -1;
        data[o + 7] = corner & 2 ? 1 : -1;
        data[o + 8] = light * gain;
        data[o + 9] = kind;
        o += FLOATS;
      }
    };
    const { rise, fade } = LOOK.square;
    for (const [square, { since, until }] of this.#lit) {
      if (time > until + fade) {
        this.#lit.delete(square);
        continue;
      }
      const place = squarePosition(square);
      place[1] += 0.006;
      quad(place, place, clamp((time - since) / rise, 0, 1) * (1 - clamp((time - until) / fade, 0, 1)), 1);
    }
    const squares = at;
    for (const { from, to, start, seconds, life } of this.#streaks) {
      const passed = time - start;
      if (passed < 0) continue;
      const way = 0.5 - 0.5 * Math.cos(Math.PI * clamp(passed / seconds, 0, 1));
      const tail = [from[0], from[1] + LOOK.streak.height, from[2]];
      const head = [from[0] + way * (to[0] - from[0]), tail[1], from[2] + way * (to[2] - from[2])];
      quad(tail, head, LOOK.streak.light * Math.exp(-Math.max(0, passed - seconds) / life), 0);
    }
    if (at === 0) return;

    const gl = this.#gl;
    const { program: handle, uniforms: u, vao, buffer } = this.#light;
    gl.useProgram(handle);
    gl.uniformMatrix4fv(u.uViewProj, false, frame.viewProj);
    gl.uniform2f(u.uSize, frame.width, frame.height);
    gl.uniform1f(u.uWidth, LOOK.streak.width * frame.pixelRatio);
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.#data, 0, 6 * FLOATS * at);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE);
    gl.depthMask(false);
    // The pieces stand on the lit squares.
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    gl.drawArrays(gl.TRIANGLES, 0, 6 * squares);
    gl.disable(gl.DEPTH_TEST);
    gl.drawArrays(gl.TRIANGLES, 6 * squares, 6 * (at - squares));
    gl.depthMask(true);
  }
}
