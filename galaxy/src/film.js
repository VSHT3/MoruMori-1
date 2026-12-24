// The film: every frame a pure function of its number.
//
// Things that change the state of the scene (positions, networks) are events
// on whole frames, applied in order. Everything else (camera, light, words)
// is computed from the time alone.

import { Camera, Director, NETWORK, add, fit, length, path, quintic, stepBack, sub } from './camera.js';
import { Position } from './chess.js';
import { evaluate, signal } from './net.js';
import { OPENING } from './opening.js';
import { renderSoundtrack, toWav } from './sound.js';

const FPS = 60;
const DURATION = 97;
const SHUTTER = 0.5; // of a frame: 180 degrees

const LOOK = {
  title: 0.8, // light of the words, before the tone curve
  shadow: 0.55, // how much the words darken what is behind them
  margin: 0.07, // of the width, that no words enter
  caption: { x: 0.73, y: 0.76 }, // beside the board
  dust: { light: 3.5, colour: [0.35, 0.62, 0.8] },
};

// Seconds.
const PLAN = {
  title: [OPENING.score + 0.6, OPENING.end + 2.6],
  // Set for assets/game.json: `hunt` is the first move of the chase after Black's
  // king, played at an even `beat`; the moves before it run ever faster.
  game: { first: 51.4, slowest: 1.6, shrink: 0.7, hunt: 54, beat: 0.17, pause: 0.8, mate: 67.6 },
  growth: { first: 69.8, step: 2.6, morph: 1.8 },
  retreat: 88.2,
  dust: [87.5, 91.8],
  wordmark: 92.4,
};

const TEXT = '#eef6fa';
const QUIET = '#a3b8c4';
const TEAL = '#8fdbe0';
const WORDS = '"Schibsted Grotesk", sans-serif';
const NUMBERS = '"Martian Mono", monospace';

const ramp = (t, from, to) => quintic((t - from) / (to - from));

function halton(index, base) {
  let result = 0;
  for (let f = 1 / base, i = index; i > 0; i = Math.floor(i / base), f /= base) result += f * (i % base);
  return result;
}

function random(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x9e3779b9) >>> 0;
    let x = state;
    x = Math.imul(x ^ (x >>> 16), 0x21f0aaad);
    x = Math.imul(x ^ (x >>> 15), 0x735a2d97);
    return ((x ^ (x >>> 15)) >>> 0) / 4294967296;
  };
}

// ---------------------------------------------------------------- drawing

function build(gl, vertex, fragment) {
  const program = gl.createProgram();
  for (const [type, source] of [
    [gl.VERTEX_SHADER, vertex],
    [gl.FRAGMENT_SHADER, fragment],
  ]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, `#version 300 es\nprecision highp float;\n${source}`);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      throw new Error(`Film shader: ${gl.getShaderInfoLog(shader)}`);
    }
    gl.attachShader(program, shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    throw new Error(`Film shader: ${gl.getProgramInfoLog(program)}`);
  }
  const uniforms = {};
  const count = gl.getProgramParameter(program, gl.ACTIVE_UNIFORMS);
  for (let i = 0; i < count; i++) {
    const { name } = gl.getActiveUniform(program, i);
    uniforms[name] = gl.getUniformLocation(program, name);
  }
  return { program, uniforms };
}

/** Runs `draw` and leaves the context as it was. Asking the context is slow, which a film can afford. */
function undisturbed(gl, draw) {
  const get = (name) => gl.getParameter(name);
  const blend = gl.isEnabled(gl.BLEND);
  const depth = gl.isEnabled(gl.DEPTH_TEST);
  const cull = gl.isEnabled(gl.CULL_FACE);
  const functions = [gl.BLEND_SRC_RGB, gl.BLEND_DST_RGB, gl.BLEND_SRC_ALPHA, gl.BLEND_DST_ALPHA].map(get);
  const equations = [gl.BLEND_EQUATION_RGB, gl.BLEND_EQUATION_ALPHA].map(get);
  const mask = get(gl.DEPTH_WRITEMASK);
  const program = get(gl.CURRENT_PROGRAM);
  const array = get(gl.VERTEX_ARRAY_BINDING);
  const buffer = get(gl.ARRAY_BUFFER_BINDING);
  const unit = get(gl.ACTIVE_TEXTURE);
  gl.activeTexture(gl.TEXTURE0);
  const texture = get(gl.TEXTURE_BINDING_2D);
  const premultiply = get(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL);
  const flip = get(gl.UNPACK_FLIP_Y_WEBGL);

  gl.enable(gl.BLEND);
  gl.blendEquation(gl.FUNC_ADD);
  gl.disable(gl.DEPTH_TEST);
  gl.disable(gl.CULL_FACE);
  gl.depthMask(false);
  draw();

  const set = (name, on) => (on ? gl.enable(name) : gl.disable(name));
  set(gl.BLEND, blend);
  set(gl.DEPTH_TEST, depth);
  set(gl.CULL_FACE, cull);
  gl.blendFuncSeparate(...functions);
  gl.blendEquationSeparate(...equations);
  gl.depthMask(mask);
  gl.useProgram(program);
  gl.bindVertexArray(array);
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bindTexture(gl.TEXTURE_2D, texture);
  gl.activeTexture(unit);
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, premultiply);
  gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, flip);
}

const MOTE_VERTEX = `
layout(location = 0) in vec3 aPlace;
layout(location = 1) in vec3 aHome;
layout(location = 2) in vec3 aLook; // seed, size, light
uniform mat4 uViewProj;
uniform float uTime, uAmount, uFloat, uPixels, uSmallest, uNear;
out float vLight;
void main() {
  float seed = aLook.x;
  float come = smoothstep(seed * 0.55, seed * 0.55 + 0.45, uAmount);
  vec3 p = mix(aHome, aPlace, 1.0 - pow(1.0 - come, 3.0));
  p += uFloat * sin(uTime * vec3(0.71, 0.93, 0.83) + seed * vec3(41.0, 67.0, 89.0));
  gl_Position = uViewProj * vec4(p, 1.0);
  float size = aLook.y * uPixels / max(gl_Position.w, 1e-3);
  float shown = clamp(size, uSmallest, 64.0);
  gl_PointSize = shown;
  // A mote smaller than its dot is dimmer, but far ones must still be seen.
  float spread = min(1.0, size / shown);
  float shimmer = 0.78 + 0.22 * sin(uTime * (0.9 + 1.7 * seed) + seed * 63.0);
  vLight = aLook.z * come * shimmer * spread * smoothstep(0.2 * uNear, uNear, gl_Position.w);
}`;

const MOTE_FRAGMENT = `
in float vLight;
uniform vec3 uColour;
out vec4 colour;
void main() {
  vec2 d = 2.0 * gl_PointCoord - 1.0;
  float light = max(0.0, exp(-4.0 * dot(d, d)) - 0.0183) * vLight;
  colour = vec4(uColour * light, 0.0);
}`;

/** Points of light: the dust the camera flies out through. */
class Motes {
  #gl;
  #program;
  #sets = new Map();

  constructor(gl) {
    this.#gl = gl;
    this.#program = build(gl, MOTE_VERTEX, MOTE_FRAGMENT);
  }

  add(name, data) {
    const gl = this.#gl;
    const array = gl.createVertexArray();
    const buffer = gl.createBuffer();
    gl.bindVertexArray(array);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    for (let i = 0; i < 3; i++) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, 3, gl.FLOAT, false, 36, 12 * i);
    }
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    this.#sets.set(name, { array, count: data.length / 9 });
  }

  draw(name, frame, { amount, light, colour, float, near, smallest }) {
    const gl = this.#gl;
    const { array, count } = this.#sets.get(name);
    const { program, uniforms: u } = this.#program;
    gl.blendFunc(gl.ONE, gl.ONE);
    gl.useProgram(program);
    gl.uniformMatrix4fv(u.uViewProj, false, frame.viewProj);
    gl.uniform1f(u.uTime, frame.time);
    gl.uniform1f(u.uAmount, amount);
    gl.uniform1f(u.uFloat, float);
    gl.uniform1f(u.uPixels, (frame.proj[5] * frame.height) / 2);
    gl.uniform1f(u.uSmallest, smallest * frame.pixelRatio);
    gl.uniform1f(u.uNear, near);
    gl.uniform3f(u.uColour, light * colour[0], light * colour[1], light * colour[2]);
    gl.bindVertexArray(array);
    gl.drawArrays(gl.POINTS, 0, count);
  }
}

/** Dust filling the space the camera pulls back through. */
function dustMotes() {
  const rng = random(64);
  const count = 9000;
  const data = new Float32Array(9 * count);
  for (let i = 0; i < count; i++) {
    const up = 2 * rng() - 1;
    const turn = 2 * Math.PI * rng();
    const far = 15 + 330 * rng() ** 0.75;
    const flat = far * Math.sqrt(1 - up * up);
    const place = [flat * Math.cos(turn), far * up, flat * Math.sin(turn)];
    const size = 0.035 + 0.16 * rng() ** 5;
    data.set([...place, ...place, rng(), size, 0.35 + 1.4 * rng() ** 6], 9 * i);
  }
  return data;
}

const CARD_VERTEX = `
uniform vec4 uRect; // left, top, right, bottom in clip space
out vec2 vPlace;
void main() {
  vPlace = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  gl_Position = vec4(mix(uRect.xy, uRect.zw, vPlace), 0.0, 1.0);
}`;

const CARD_FRAGMENT = `
in vec2 vPlace;
uniform sampler2D uCard;
uniform float uLight, uOpacity;
out vec4 colour;
void main() {
  vec4 ink = texture(uCard, vPlace);
  vec3 linear = pow(ink.rgb / max(ink.a, 1e-4), vec3(2.2));
  colour = vec4(linear * uLight, 1.0) * ink.a * uOpacity;
}`;

/**
 * Words over the picture. A card is { from, to, fadeIn, fadeOut, x, y, align, lines },
 * x and y being the place of its top left (or top middle) in the picture, 0..1;
 * a line is { text, font, weight, size, colour, gap }, sizes for a picture 1080 high.
 */
class Cards {
  #gl;
  #program;
  #array;
  #drawn = new Map(); // card -> { texture, width, height, pad }, at the size below
  #size = '';

  constructor(gl) {
    this.#gl = gl;
    this.#program = build(gl, CARD_VERTEX, CARD_FRAGMENT);
    this.#array = gl.createVertexArray();
  }

  #paint(card, width, height) {
    const gl = this.#gl;
    const canvas = document.createElement('canvas');
    const pen = canvas.getContext('2d');
    const style = (line, scale) => {
      pen.font = `${line.weight} ${line.size * scale}px ${line.font}`;
      pen.letterSpacing = `${-0.012 * line.size * scale}px`;
    };
    const widest = (scale) =>
      Math.max(
        ...card.lines.map((line) => {
          style(line, scale);
          return pen.measureText(line.text).width;
        }),
      );
    let scale = Math.min(width, height) / 1080;
    const room = width * (1 - 2 * LOOK.margin);
    scale *= Math.min(1, room / widest(scale));
    const inner = widest(scale);
    const pad = Math.ceil(40 * scale);
    const tall = card.lines.reduce((sum, { size, gap = 0 }) => sum + (1.2 * size + gap) * scale, 0);
    canvas.width = Math.ceil(inner) + 2 * pad;
    canvas.height = Math.ceil(tall) + 2 * pad;
    pen.textBaseline = 'alphabetic';
    pen.shadowColor = `rgba(3, 5, 9, ${LOOK.shadow})`;
    pen.shadowBlur = 22 * scale;
    let y = pad;
    for (const line of card.lines) {
      style(line, scale);
      y += (line.gap ?? 0) * scale;
      const x = card.align === 'center' ? (canvas.width - pen.measureText(line.text).width) / 2 : pad;
      pen.fillStyle = line.colour;
      pen.fillText(line.text, x, y + 0.95 * line.size * scale);
      y += 1.2 * line.size * scale;
    }
    const texture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, canvas);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return { texture, width: canvas.width, height: canvas.height, pad };
  }

  draw(card, { width, height }, opacity, light) {
    const gl = this.#gl;
    const size = `${width}x${height}`;
    if (size !== this.#size) {
      for (const { texture } of this.#drawn.values()) gl.deleteTexture(texture);
      this.#drawn.clear();
      this.#size = size;
    }
    if (!this.#drawn.has(card)) this.#drawn.set(card, this.#paint(card, width, height));
    const drawn = this.#drawn.get(card);
    // On whole pixels, so that the letters stay as sharp as they were drawn.
    const free = width * (1 - LOOK.margin) - drawn.width + 2 * drawn.pad;
    const left = Math.round(
      card.align === 'center' ? card.x * width - drawn.width / 2 : Math.min(card.x * width, free) - drawn.pad,
    );
    const top = Math.round(card.y * height - drawn.pad);
    const { program, uniforms: u } = this.#program;
    gl.blendFuncSeparate(gl.ONE, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE);
    gl.useProgram(program);
    gl.bindTexture(gl.TEXTURE_2D, drawn.texture);
    gl.uniform1i(u.uCard, 0);
    gl.uniform1f(u.uOpacity, opacity);
    gl.uniform1f(u.uLight, light);
    gl.uniform4f(
      u.uRect,
      (2 * left) / width - 1,
      1 - (2 * top) / height,
      (2 * (left + drawn.width)) / width - 1,
      1 - (2 * (top + drawn.height)) / height,
    );
    gl.bindVertexArray(this.#array);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }
}

// ---------------------------------------------------------------- the plan

/** When each of `count` moves is played: slow, then a rush, then the hunt on its beat, a pause, the last move. */
function moveTimes(count) {
  const { first, slowest, shrink, hunt, beat, pause, mate } = PLAN.game;
  const last = count - 1;
  const lead = Math.min(hunt, last);
  const huntStart = mate - pause - Math.max(0, last - 1 - lead) * beat;
  const gap = (n, least) => Math.max(least, slowest * shrink ** n);
  const needed = (least) => {
    let sum = 0;
    for (let n = 0; n < lead; n++) sum += gap(n, least);
    return sum;
  };
  let least = 0;
  let high = huntStart - first;
  for (let i = 0; i < 50; i++) {
    const middle = (least + high) / 2;
    if (needed(middle) < huntStart - first) least = middle;
    else high = middle;
  }
  const times = [];
  let time = first;
  for (let n = 0; n < lead; n++) {
    times.push(time);
    time += gap(n, least);
  }
  for (let n = lead; n < last; n++) times.push(huntStart + (n - lead) * beat);
  times.push(mate);
  return times.map((t) => Math.round(t * FPS) / FPS);
}

/** The moves that send a wave: all but those that follow the wave before too closely; always the last two. */
function waveMoves(times) {
  const closest = 0.14;
  const last = times.length - 1;
  const waves = [];
  times.forEach((time, n) => {
    const since = waves.length ? time - times[waves.at(-1)] : Infinity;
    const until = n < last - 1 ? times[last - 1] - time : Infinity;
    if (n >= last - 1 || (since >= closest && until >= closest)) waves.push(n);
  });
  return waves;
}

/** The flight after the opening, out of whose drift it grows. */
export function flight() {
  const room = [0.012, 0.06, 0.012, 0.06];
  const all = (azimuth, elevation) => fit({ azimuth, elevation }, { room });
  const network = (azimuth, elevation) =>
    fit({ azimuth, elevation }, { points: NETWORK, room: [0.06, 0.07, 0.05, 0.12] });
  const { retreat, growth } = PLAN;
  const last = { azimuth: 18, elevation: 13 };
  const near = all(last.azimuth, last.elevation);
  const keys = [
    { time: OPENING.end, ...all(-4, 13) },
    { time: 52.6, ...all(-7, 13) },
    // Round the board, over it, slowly between the halves, out above the rings.
    { time: 55.4, eye: [-14.5, 2.8, 6.4], target: [-4.4, -0.6, 0], fov: 46, aperture: 0.01, wide: 0.5 },
    { time: 57.4, eye: [-10.8, 2.0, 1.0], target: [0, 0.3, 0], fov: 48, aperture: 0.01, wide: 0 },
    { time: 59.6, eye: [-5.8, 1.0, 0.1], target: [4.6, 0.35, 0], fov: 50, aperture: 0.012, wide: 0 },
    { time: 62.0, eye: [-0.4, 0.7, 0.1], target: [9.4, 0.35, 0], fov: 51, aperture: 0.012, wide: 0 },
    { time: 63.4, eye: [3.0, 2.6, 2.9], target: [8.0, 0.3, 0], fov: 49, aperture: 0.012, wide: 0.2 },
    // Mate, and stillness.
    { time: 66.6, ...all(3, 14) },
    { time: growth.first, ...all(2, 14) },
    // The networks one after the other.
    { time: 74, ...network(-10, 12) },
    { time: 80, ...network(0, 15) },
    { time: 85, ...network(11, 14) },
    { time: retreat, ...near },
  ];
  // Straight back, each second further than the last. The target sinks so that
  // the point of light ends above the middle, over the name.
  const start = length(sub(near.eye, near.target));
  for (let i = 1; i <= 5; i++) {
    const u = i / 5;
    const s = u * u * (3 - 2 * u);
    const distance = start * (185 / start) ** s;
    const azimuth = ((last.azimuth + 32 * s) * Math.PI) / 180;
    const elevation = ((last.elevation + 5 * s) * Math.PI) / 180;
    const target = near.target.map((x, k) => x * (1 - s) - (k === 1 ? 0.11 * distance * s : 0));
    keys.push({
      time: retreat + u * (DURATION - retreat),
      eye: add(
        target,
        [Math.sin(azimuth) * Math.cos(elevation), Math.sin(elevation), Math.cos(azimuth) * Math.cos(elevation)],
        distance,
      ),
      target,
      fov: near.fov + 18 * s,
      aperture: near.aperture,
      wide: Math.max(0, 1 - 2 * u),
    });
  }
  const after = path(keys);
  const director = new Director();
  return (time) => {
    const opening = director.opening(time);
    const into = quintic((time - OPENING.end) / 5);
    if (into === 0) return Object.assign(opening, { wide: 0 });
    const camera = after(time);
    if (into === 1) return camera;
    const mix = (a, b) => a + (b - a) * into;
    for (const k of [0, 1, 2]) {
      camera.eye[k] = mix(opening.eye[k], camera.eye[k]);
      camera.target[k] = mix(opening.target[k], camera.target[k]);
    }
    camera.fov = mix(opening.fov, camera.fov);
    camera.aperture = mix(opening.aperture, camera.aperture);
    return camera;
  };
}

function growthCard(net, from, to) {
  const lines = [
    {
      text: net.id === 'main' ? 'In development' : net.id,
      font: net.id === 'main' ? WORDS : NUMBERS,
      weight: 500,
      size: 34,
      colour: TEXT,
    },
    { text: net.title, font: WORDS, weight: 500, size: 27, colour: TEXT, gap: 8 },
    {
      text: `${net.hidden.toLocaleString('en-GB')} stars a side`,
      font: NUMBERS,
      weight: 400,
      size: 18,
      colour: TEAL,
      gap: 14,
    },
  ];
  return { from, to, fadeIn: 0.3, fadeOut: 0.25, ...LOOK.caption, lines };
}

async function loadFonts() {
  const file = (name) => `url("${new URL(`../assets/fonts/${name}.woff2`, import.meta.url)}")`;
  const fonts = [
    new FontFace('Schibsted Grotesk', file('SchibstedGrotesk'), { weight: '400 900' }),
    new FontFace('Martian Mono', file('MartianMono'), { weight: '100 800' }),
  ];
  for (const font of fonts) document.fonts.add(await font.load());
}

// ---------------------------------------------------------------- the film

export async function createFilm(app) {
  const { galaxy, board, nets, game } = app;
  const { gl } = galaxy;
  const frames = DURATION * FPS;

  await loadFonts();
  const generations = nets.list;
  const today = generations.find(({ id }) => id === 'main') ?? generations.at(-1);
  const loaded = new Map();
  for (const { id } of generations) loaded.set(id, await nets.load(id));

  const positions = [Position.fromFen(game.start)];
  const moves = game.moves.map(({ uci }) => {
    const position = positions.at(-1);
    const move = position.legalMoves().find((m) => m.uci === uci);
    if (!move) throw new Error(`game.json: ${uci} is not a legal move in ${position.toFen()}`);
    positions.push(position.play(move));
    return move;
  });

  const signals = new Map();
  const signalOf = (id, ply) => {
    const key = `${id}/${ply}`;
    // Only the latest few are kept: one is several hundred kilobytes.
    if (!signals.has(key)) {
      const { net, scale } = loaded.get(id);
      const activity = evaluate(net, positions[ply]);
      if (signals.size > 8) signals.delete(signals.keys().next().value);
      signals.set(key, { ...signal(net, positions[ply], activity, scale), activity });
    }
    return signals.get(key);
  };

  // Events: { frame, run(time) }, in order.
  const events = [];
  const at = (time, run) => events.push({ frame: Math.round(time * FPS), run });

  // Every wave of light, which is also what the sound is made from. `since` is
  // the position before the moves it answers to.
  const waves = [];
  const send = (time, id, ply, travel, since = ply) => {
    waves.push({ time: Math.round(time * FPS) / FPS, id, ply, travel, since });
    at(time, (t) => galaxy.setSignal(signalOf(id, ply), { time: t, travel }));
  };

  // Long before the first frame, so that nothing of an earlier showing is left
  // in it. The opening brings all this to light bit by bit.
  const EARLY = -30;
  at(0, () => {
    const { net, layout, links } = loaded.get(today.id);
    galaxy.setNet(net, layout, links, { time: EARLY, morph: 0 });
    board.setPosition(positions[0], { time: EARLY });
    galaxy.setSignal(signalOf(today.id, 0), { time: EARLY });
  });

  const times = moveTimes(moves.length);
  moves.forEach((move, n) => {
    const gap = n + 1 < times.length ? times[n + 1] - times[n] : Infinity;
    at(times[n], (time) =>
      board.setPosition(positions[n + 1], { time, move, duration: Math.min(0.7, 0.95 * gap) }),
    );
  });
  waveMoves(times).forEach((n, i, all) => {
    // A new wave stops the one before it, so each is quick enough to arrive.
    const travel = i + 1 < all.length ? Math.min(1.4, times[all[i + 1]] - times[n]) : 1;
    send(times[n], today.id, n + 1, travel, i > 0 ? all[i - 1] + 1 : 0);
  });

  const { growth } = PLAN;
  const study = Math.round(0.35 * moves.length);
  const births = generations.map((_, i) => Math.round((growth.first + i * growth.step) * FPS) / FPS);
  generations.forEach(({ id }, i) => {
    at(births[i], (time) => {
      const { net, layout, links } = loaded.get(id);
      if (i === 0) board.setPosition(positions[study], { time, duration: 0.9 });
      galaxy.setNet(net, layout, links, { time, morph: growth.morph });
    });
    send(births[i], id, study, growth.morph);
  });
  events.sort((a, b) => a.frame - b.frame);

  const cards = [
    {
      from: PLAN.title[0],
      to: PLAN.title[1],
      fadeIn: 1,
      fadeOut: 0.8,
      x: LOOK.margin,
      y: 0.11,
      lines: [
        { text: 'The neural network of our chess engine', font: WORDS, weight: 500, size: 34, colour: TEXT },
      ],
    },
    ...generations.map((net, i) =>
      growthCard(
        { ...net, hidden: loaded.get(net.id).net.hidden },
        // From when the new network is the one to be seen, until the next begins.
        births[i] + 0.6 * growth.morph,
        i + 1 < births.length ? births[i + 1] + 0.1 : births[i] + 2.9,
      ),
    ),
    {
      from: PLAN.wordmark,
      to: DURATION,
      fadeIn: 1.8,
      fadeOut: 0.01,
      x: 0.5,
      y: 0.58,
      align: 'center',
      lines: [{ text: 'MoruMori-1', font: WORDS, weight: 600, size: 92, colour: TEXT }],
    },
  ];
  const mate = game.moves.at(-1);
  if (mate?.san.endsWith('#')) {
    cards.push({
      from: PLAN.game.mate + 0.5,
      to: growth.first,
      fadeIn: 0.4,
      fadeOut: 0.4,
      ...LOOK.caption,
      lines: [
        { text: mate.san, font: NUMBERS, weight: 500, size: 34, colour: TEXT },
      ],
    });
  }

  const fly = flight();

  // From far away all the light falls into a few pixels, so it is turned down; the words are not.
  const level = (t) => 1 - 0.6 * ramp(t, PLAN.retreat + 0.8, DURATION - 1.5);
  const fade = (t) => 1 - ramp(t, DURATION - 0.9, DURATION - 1 / FPS);
  const fullExposure = galaxy.exposure;

  const motes = new Motes(gl);
  motes.add('dust', dustMotes());
  const words = new Cards(gl);

  galaxy.addPass({
    draw(frame) {
      const t = frame.time;
      const dust = ramp(t, ...PLAN.dust);
      const visible = cards.filter((card) => t > card.from && t < card.to);
      if (!(dust > 0) && !visible.length) return;
      undisturbed(gl, () => {
        if (dust > 0) {
          motes.draw('dust', frame, {
            amount: 1,
            light: (LOOK.dust.light * dust) / level(t),
            colour: LOOK.dust.colour,
            float: 0.05,
            near: 5,
            smallest: 1.6,
          });
        }
        for (const card of visible) {
          const opacity =
            ramp(t, card.from, card.from + card.fadeIn) * (1 - ramp(t, card.to - card.fadeOut, card.to));
          words.draw(card, frame, opacity, LOOK.title / level(t));
        }
      });
    },
  });

  let aspect = 16 / 9;
  let next = 0; // the first event not applied yet
  let shown = -1;

  function setSize(width, height) {
    // The same picture at any size: always 1080 units along the short side.
    // The tiny extra keeps a rounded-down product from losing a pixel.
    const ratio = Math.min(width, height) / 1080;
    galaxy.resize((width + 1e-3) / ratio, (height + 1e-3) / ratio, ratio);
    aspect = width / height;
  }

  function advance(n) {
    if (n < shown) next = 0;
    while (next < events.length && events[next].frame <= n) {
      const { frame, run } = events[next++];
      run(frame / FPS);
    }
    shown = n;
  }

  function cameraAt(t) {
    const camera = fly(t);
    const offset = sub(camera.eye, camera.target);
    camera.eye = add(camera.target, offset, stepBack(aspect, camera.wide));
    camera.focusDistance = length(sub(camera.target, camera.eye));
    return camera;
  }

  // Where each subframe sits on the lens: an even spread, in an order that has
  // nothing to do with time, so that blur by motion and by depth do not mix.
  const patterns = new Map();
  function patternOf(samples) {
    if (!patterns.has(samples)) {
      const order = Array.from({ length: samples }, (_, i) => i).sort(
        (a, b) => halton(a + 1, 5) - halton(b + 1, 5),
      );
      patterns.set(
        samples,
        order.map((k, i) => {
          const radius = samples > 1 ? Math.sqrt((k + 0.5) / samples) : 0;
          const angle = k * Math.PI * (3 - Math.sqrt(5));
          return {
            lens: [radius * Math.cos(angle), radius * Math.sin(angle)],
            pixel: samples > 1 ? [halton(i + 1, 2) - 0.5, halton(i + 1, 3) - 0.5] : [0, 0],
          };
        }),
      );
    }
    return patterns.get(samples);
  }

  /** Draws frame n: `samples` moments while the shutter is open, averaged. */
  async function frame(n, samples = 16) {
    if (!Number.isInteger(n) || n < 0 || n >= frames) {
      throw new RangeError(`The film has frames 0 to ${frames - 1}, not ${n}.`);
    }
    if (!Number.isInteger(samples) || samples < 1) throw new RangeError('samples must be 1 or more.');
    advance(n);
    galaxy.beginFrame();
    patternOf(samples).forEach(({ lens, pixel }, i) => {
      const t = (n + (SHUTTER * (i + 0.5)) / samples) / FPS;
      const camera = cameraAt(t);
      const { right, up } = camera.axes();
      const eye = add(
        add(camera.eye, right, camera.aperture * lens[0]),
        up,
        camera.aperture * lens[1],
      );
      board.opening = galaxy.opening = t < OPENING.end ? t : null;
      galaxy.exposure = fullExposure * level(t) * fade(t);
      galaxy.addSample(
        t,
        // What is left of the aperture lets the renderer fill the gaps between the subframes.
        new Camera({
          eye,
          target: camera.target,
          fov: camera.fov,
          aperture: camera.aperture / Math.sqrt(samples),
        }),
        1 / samples,
        pixel,
      );
    });
    galaxy.endFrame();
  }

  /** The sound of the film, as a 24-bit WAV file. */
  async function soundtrack() {
    const sounds = [
      { type: 'bed', time: 0, level: 1, seconds: 5 },
      { type: 'opening', time: 0, threads: 2 * loaded.get(today.id).net.hidden },
      { type: 'end', time: PLAN.wordmark },
    ];
    let before = today.id;
    generations.forEach(({ id }, i) => {
      const { hidden: toHidden, deep } = loaded.get(id).net;
      const fromHidden = loaded.get(before).net.hidden;
      sounds.push({ type: 'morph', time: births[i], seconds: growth.morph, fromHidden, toHidden, deep });
      before = id;
    });
    let previous;
    for (const { time, id, ply, travel, since } of waves) {
      const { activity, nodes } = signalOf(id, ply);
      const position = positions[ply];
      const check = position.inCheck();
      const mate = check && position.legalMoves().length === 0;
      sounds.push({
        type: 'signal',
        time,
        activity,
        nodes,
        shape: loaded.get(id).net,
        previous,
        travel,
        capture: moves.slice(since, ply).some((move) => move.captured >= 0),
        check: check && !mate,
        mate,
      });
      previous = nodes;
    }
    const audio = await renderSoundtrack(sounds, DURATION);
    // The last echo goes out together with the picture.
    const tail = Math.round(1.5 * audio.sampleRate);
    for (let channel = 0; channel < audio.numberOfChannels; channel++) {
      const data = audio.getChannelData(channel);
      for (let i = 0; i < tail; i++) data[data.length - tail + i] *= 1 - quintic((i + 1) / tail);
    }
    return toWav(audio);
  }

  setSize(1920, 1080);
  return { duration: DURATION, fps: FPS, frames, setSize, frame, soundtrack };
}
