// The whole network as one tiny figure at the tip of a branch of the search
// tree. The tip is its sun: out of that point come the rings, then the
// products, then the stars with their links; a lightning runs back through all
// of them into the sun; and they fold into it again. What stays is the point,
// in the colour of its value. Only light, drawn like the tree. Nothing here
// remembers: a picture follows from the numbers in `shown` alone.

import { SCORE, edgeBlocks, edgeEnds, nodeIds, placeNodes } from '../scene.js';
import { LOOK as BODY } from './galaxy.js';
import { clamp01, firstUse, hash, program, smoothstep } from './util.js';

/** Light is linear, widths and radii are pixels of the screen where nothing else is said. */
export const LOOK = {
  lines: { links: 1100, mix: 340, deep: 170, products: 110 }, // so many of each kind, the strongest first
  width: 1.05,
  light: { links: 0.26, pair: 0.25, mix: 0.12, deep: 0.16, out: 0.34, ring: 0.42 }, // of the strongest of each
  rest: 0.6, // light of what the lightning has not reached yet
  bolt: { products: 4, neurons: 3, last: 3, light: 3.4, others: 0.5, head: 0.012, tail: 0.075 }, // so many at each step back from the sun; in parts of the way
  star: { radius: 1.5, light: 1.65 },
  neuron: { radius: 3.2, light: 1.5 },
  full: 420, // pixels from the sun to the farthest star from which on it has all its light and lines
  least: 0.28, // part of the light left when it is tiny
  // The sun: parts of the size, closed and open; least pixels; more light as the lightning arrives.
  // Closed it is the point of `LOOK.body` in galaxy.js, and that of the tree.
  sun: { radius: [0.004, 0.016], least: 2.6, struck: 1.6 },
  // When each kind leaves its place in the one before it, in parts of `open`, and for how long it is on its way.
  leaves: { ring2: 0, ring1: 0.1, product: 0.24, star: 0.38 },
  scatter: 0.16, // the stars do not leave all at once
  way: 0.46,
  turn: 1.1, // radians by which the rings turn as they open
};

const NODE = 12; // floats: home, when it leaves; base, phase; kind, value, hue, on the way of the lightning
const LINE = 21; // floats: both ends like a node's first eight; value, hues, lightning; kind
const SEGMENTS = 8;

const num = (x) => (Number.isInteger(x) ? x.toFixed(1) : String(x));
const vec = (v) => `vec${v.length}(${v.map(num).join(', ')})`;

const COMMON = `
uniform mat4 uViewProj;
uniform vec2 uScreen;
uniform mat3 uTurn;     // from the network to the scene, size included
uniform vec3 uAt;
uniform float uOpen, uFront, uLight, uScale; // uScale: pixels of the picture for one of the screen
const vec3 TEAL = ${vec(BODY.colour.teal)}, CYAN = ${vec(BODY.colour.cyan)}, BLUE = ${vec(BODY.colour.blue)};
const vec3 VIOLET = ${vec(BODY.colour.violet)}, WHITE = ${vec(BODY.colour.white)};
float way(float from) {
  float t = clamp((uOpen - from) / ${num(LOOK.way)}, 0.0, 1.0);
  return t * t * (3.0 - 2.0 * t);
}
/** Where a node is now, as seen from the sun, and how far on its way. */
vec4 place(vec4 home, vec4 base) {
  float k = way(home.w);
  vec3 p = home.xyz;
  if (home.w < ${num(LOOK.leaves.product)}) {
    float a = (1.0 - k) * ${num(LOOK.turn)}, c = cos(a), s = sin(a);
    p.yz = vec2(c * p.y - s * p.z, s * p.y + c * p.z);
  }
  // Out of the one before it, which is on its own way.
  float before = home.w >= ${num(LOOK.leaves.star)} ? way(${num(LOOK.leaves.product)}) : home.w >= ${num(LOOK.leaves.product)} ? way(${num(LOOK.leaves.ring1)}) : 0.0;
  return vec4(mix(base.xyz * before, p, k), k);
}
vec3 ramp(float h) {
  h = clamp(h, 0.0, 1.0) * 2.0;
  return h < 1.0 ? mix(TEAL, CYAN, h) : mix(CYAN, BLUE, h - 1.0);
}
/** Light of the lightning at a phase: a sharp head, a short tail. */
float bolt(float phase) {
  float since = uFront - phase;
  return since < 0.0 ? exp(since / ${num(LOOK.bolt.head)}) : exp(-since / ${num(LOOK.bolt.tail)});
}
float awake(float phase) { return mix(${num(LOOK.rest)}, 1.0, smoothstep(-0.01, 0.05, uFront - phase)); }
`;

const LINE_VS = `
${COMMON}
layout(location = 0) in vec4 aHome;
layout(location = 1) in vec4 aBase;
layout(location = 2) in vec4 bHome;
layout(location = 3) in vec4 bBase;
layout(location = 4) in vec4 aLook; // value, hue at both ends, on the way of the lightning
layout(location = 5) in float aLight;
out vec4 vGlow;
void main() {
  float t = float(gl_VertexID >> 1) / ${num(SEGMENTS)};
  float side = float(gl_VertexID & 1) * 2.0 - 1.0;
  vec4 a = place(aHome, aBase), b = place(bHome, bBase);
  vec4 p = uViewProj * vec4(uAt + uTurn * a.xyz, 1.0), q = uViewProj * vec4(uAt + uTurn * b.xyz, 1.0);
  vec4 clip = mix(p, q, t);
  vec2 dir = (q.xy / max(q.w, 0.01) - p.xy / max(p.w, 0.01)) * uScreen;
  dir /= max(length(dir), 1e-6);
  float phase = mix(aBase.w, bBase.w, t);
  float value = abs(aLook.x);
  vec3 tint = aLook.x < 0.0 ? VIOLET : ramp(phase * 0.85 + (mix(aLook.y, aLook.z, t) - 0.4) * 0.45);
  float hot = bolt(phase) * mix(${num(LOOK.bolt.others)} * value * value, ${num(LOOK.bolt.light)}, aLook.w);
  // While both ends are still close together they would only pile up light.
  float there = smoothstep(0.02, 0.5, min(a.w, b.w));
  vec3 glow = tint * aLight * value * awake(phase) + mix(tint, WHITE, 0.35 + 0.5 * aLook.w) * hot;
  // What is on the way of the lightning keeps a trace of it.
  glow += mix(tint, WHITE, 0.3) * aLook.w * 0.3 * smoothstep(0.0, 0.04, uFront - phase);
  float width = ${num(LOOK.width)} * uScale * (1.0 + 0.8 * aLook.w * bolt(phase));
  float reach = max(width, 1.0);
  clip.xy += vec2(-dir.y, dir.x) * side * reach * 2.0 / uScreen * clip.w;
  gl_Position = min(p.w, q.w) < 0.05 || there <= 0.0 ? vec4(2.0, 2.0, 2.0, 1.0) : clip;
  vGlow = vec4(glow * there * uLight * width / reach, side);
}`;

const LINE_FS = `
in vec4 vGlow;
out vec4 color;
void main() {
  float q = 1.0 - vGlow.w * vGlow.w;
  color = vec4(vGlow.rgb * q * q, 0.0);
}`;

const NODE_VS = `
${COMMON}
uniform float uSmall; // 0..1: how large the whole is on the screen
layout(location = 0) in vec4 aHome;
layout(location = 1) in vec4 aBase;
layout(location = 2) in vec4 aLook; // kind, value, hue, on the way of the lightning
out vec2 vAt;
out vec3 vGlow;
void main() {
  vec4 at = place(aHome, aBase);
  vec4 clip = uViewProj * vec4(uAt + uTurn * at.xyz, 1.0);
  bool neuron = aLook.x > 0.5;
  float value = clamp(aLook.y, 0.0, 1.0), hot = bolt(aBase.w) * mix(0.35 * value, 1.0, aLook.w);
  float radius = (neuron ? ${num(LOOK.neuron.radius)} : ${num(LOOK.star.radius)}) * (0.55 + 0.6 * value + 0.5 * hot) * mix(0.55, 1.0, uSmall) * uScale;
  float core = max(radius, 0.8);
  vec3 tint = neuron ? mix(CYAN, BLUE, aLook.z) : ramp(aLook.z);
  float light = (neuron ? ${num(LOOK.neuron.light)} : ${num(LOOK.star.light)}) * ((neuron ? 0.35 : 0.1) + value) * awake(aBase.w);
  vGlow = (tint * light + mix(tint, WHITE, 0.7) * 2.2 * hot) * smoothstep(0.0, 0.6, at.w) * uLight * min(1.0, radius * radius / (core * core));
  vAt = (vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0 - 1.0) * 3.0;
  clip.xy += vAt * core * 2.0 / uScreen * clip.w;
  gl_Position = clip.w < 0.05 || at.w <= 0.0 ? vec4(2.0, 2.0, 2.0, 1.0) : clip;
}`;

const NODE_FS = `
in vec2 vAt;
in vec3 vGlow;
out vec4 color;
void main() {
  float q = dot(vAt, vAt), window = max(1.0 - q / 9.0, 0.0);
  color = vec4(vGlow * (exp(-1.6 * q) + 0.05 * window * window), 0.0);
}`;

const SUN_VS = `
uniform mat4 uViewProj;
uniform vec2 uScreen;
uniform vec3 uAt;
uniform float uRadius; // pixels
out vec2 vAt; // in radii
void main() {
  vAt = (vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0 - 1.0) * 7.0;
  vec4 clip = uViewProj * vec4(uAt, 1.0);
  clip.xy += vAt * uRadius * 2.0 / uScreen * clip.w;
  gl_Position = clip.w < 0.05 ? vec4(2.0, 2.0, 2.0, 1.0) : clip;
}`;

// The same light as the point into which the great network folds.
const SUN_FS = `
uniform vec4 uTint; // of its value, and how much of it
uniform float uGlow;
in vec2 vAt;
out vec4 color;
const vec3 CYAN = ${vec(BODY.colour.cyan)}, BLUE = ${vec(BODY.colour.blue)}, WHITE = ${vec(BODY.colour.white)};
void main() {
  float q = dot(vAt, vAt), window = max(1.0 - q / 49.0, 0.0);
  float core = exp(-1.4 * q), halo = window * window / (1.0 + 1.5 * q);
  vec3 inner = mix(mix(CYAN, WHITE, 0.75), uTint.rgb, uTint.a), outer = mix(mix(CYAN, BLUE, 0.4), uTint.rgb, uTint.a);
  color = vec4((inner * core * ${num(BODY.body.light)} + outer * halo * ${num(BODY.body.halo)}) * uGlow, 0.0);
}`;

/** What one of `shown` says of itself; only `i` and `at` have to be given. */
const USUAL = {
  i: 0, // which signal
  at: [0, 0, 0], // its sun, and the point it folds into: the tip of the branch
  size: 1, // from the sun to the farthest star, in scene units
  out: null, // the direction in which it opens from there, best that of the branch; the signal runs the other way, back towards `at`
  turn: 0, // without `out`: the azimuth it is seen from with the signal running to the right
  up: [0, 1, 0],
  open: 0, // 0 a point, 1 the whole network
  front: null, // null before the lightning; 0.3 just before the stars, 1 in the sun, 1.3 faded and all awake
  light: 1,
  point: 1, // light of the sun alone: 0 where the tree draws its own
  tint: null, // linear colour of its value, which the sun takes on as the lightning reaches it
};
const outOf = ({ out, turn }) => unit(out ?? [-Math.cos(turn), 0, Math.sin(turn)]);

/** A sphere around one that is open, for the camera. */
export function sphereOf(one) {
  const seed = { ...USUAL, ...one };
  const out = outOf(seed);
  return { centre: seed.at.map((x, k) => x + 0.5 * seed.size * out[k]), radius: 0.56 * seed.size };
}

const unit = (v) => {
  const length = Math.hypot(...v) || 1;
  return v.map((x) => x / length);
};
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];

/** For `compileAhead`. */
export const SEED_SOURCES = [[LINE_VS, LINE_FS], [NODE_VS, NODE_FS], [SUN_VS, SUN_FS]];

export class SeedPass {
  /** `galaxy.addPass(pass, { light: true })`. */
  constructor(gl) {
    this.gl = gl;
    this.shown = []; // see USUAL
    this.signals = new Map();
    this.hidden = false;
    this.light = 1;
    this.lines = program(gl, LINE_VS, LINE_FS);
    this.nodes = program(gl, NODE_VS, NODE_FS);
    this.suns = program(gl, SUN_VS, SUN_FS);
    this.empty = gl.createVertexArray();
    this.shape = null;
    this.turn = new Float32Array(9);
  }

  /** The network on show, with its places and links as `galaxy.setNet` takes them. Forgets all signals. */
  setNet(net, layout, links) {
    this.clear();
    const { hidden } = net;
    const id = nodeIds(net);
    const { position, phase, hue } = placeNodes(net, layout);
    this.shape = { id, hidden, links, hue, blocks: edgeBlocks(net).blocks, ends: edgeEnds(net) };
    // As seen from the sun, in parts of the way to the farthest star.
    let far = 0;
    for (let n = id.star; n < id.count; n++) far = Math.max(far, Math.hypot(...SCORE.map((s, k) => position[3 * n + k] - s)));
    const place = new Float32Array(8 * id.count);
    const home = (n) => SCORE.map((s, k) => (position[3 * n + k] - s) / far);
    for (let n = id.star; n < id.count; n++) {
      const at = home(n);
      let from = LOOK.leaves.ring2;
      let base = [0, 0, 0];
      if (n < id.product) {
        const i = n - id.star;
        const side = i < hidden ? 0 : 1;
        from = LOOK.leaves.star + LOOK.scatter * hash(i % hidden, 5);
        base = net.deep ? home(id.product + side * (hidden / 2) + (i % (hidden / 2))) : base;
      } else if (n < id.ring1) {
        from = LOOK.leaves.product;
        base = home(id.ring1).map((x, k) => (k ? 0 : x));
      } else if (n < id.ring2) from = LOOK.leaves.ring1;
      place.set([...at, from, ...base, phase[n]], 8 * n);
    }
    this.place = place;
  }

  /** What flows for one position: `signal` of net.js for it. Takes some milliseconds, so do it before it opens. */
  setSignal(i, { edges, nodes }) {
    this.forget(i);
    const { place } = this;
    const { id, hidden, links, hue, blocks, ends } = this.shape;
    const chosen = []; // [from, to, value, light, on the way of the lightning]
    const strongest = (name, most) => {
      const { offset, size } = blocks[name];
      const list = Array.from({ length: size }, (_, i) => offset + i);
      list.sort((a, b) => Math.abs(edges[b]) - Math.abs(edges[a]));
      return list.slice(0, most).filter((e) => edges[e] !== 0);
    };
    const { light, lines, bolt } = LOOK;

    // The lightning: from the sun back, the strongest at each step.
    const struck = new Set();
    const struckNodes = new Set([id.score]);
    const back = (name, most) => {
      if (!blocks[name].size) return;
      const goals = [...struckNodes];
      const { offset, size } = blocks[name];
      const into = new Map(goals.map((n) => [n, []]));
      for (let e = offset; e < offset + size; e++) if (edges[e] !== 0) into.get(ends[2 * e + 1])?.push(e);
      for (const list of into.values()) {
        for (const e of list.sort((a, b) => Math.abs(edges[b]) - Math.abs(edges[a])).slice(0, most)) {
          struck.add(e);
          struckNodes.add(ends[2 * e]);
        }
      }
    };
    back('out', bolt.last);
    back('deep', bolt.neurons);
    back('mix', bolt.products);
    back('pair', 2);
    back('direct', 24);

    const use = (list, much) => {
      const seen = new Set(list);
      for (const e of struck) if (!seen.has(e) && list.block === blockOf(e)) list.push(e);
      for (const e of list) chosen.push([ends[2 * e], ends[2 * e + 1], Math.max(-1, Math.min(1, edges[e])), much, struck.has(e) ? 1 : 0]);
    };
    const blockOf = (e) => Object.keys(blocks).find((name) => e >= blocks[name].offset && e < blocks[name].offset + blocks[name].size);
    const take = (name, most, much) => use(Object.assign(strongest(name, most), { block: name }), much);
    take('out', 33, light.out);
    take('direct', 160, light.mix);
    take('deep', lines.deep, light.deep);
    take('mix', lines.mix, light.mix);
    take('pair', 2 * lines.products, light.pair);

    const between = [];
    for (let side = 0; side < 2; side++) {
      for (let i = 0; i < links.length; i += 2) {
        const a = id.star + side * hidden + links[i];
        const b = id.star + side * hidden + links[i + 1];
        between.push([a, b, 0.25 + 0.75 * Math.sqrt(Math.max(0, nodes[a] * nodes[b])), light.links, 0]);
      }
    }
    // Half of them the strongest, the others from everywhere, so that every cluster keeps its shape.
    between.sort((x, y) => y[2] - x[2]);
    const others = between.splice(lines.links / 2).sort((x, y) => hash(x[0], x[1]) - hash(y[0], y[1]));
    chosen.push(...between, ...others.slice(0, lines.links / 2));
    // The rings themselves.
    for (const [first, end] of [[id.ring1, id.ring2], [id.ring2, id.score]]) for (let n = first; n < end; n++) chosen.push([n, n + 1 < end ? n + 1 : first, 0.6, light.ring, 0]);

    const lineData = new Float32Array(LINE * chosen.length);
    chosen.forEach(([a, b, value, much, on], i) => {
      const o = LINE * i;
      lineData.set(place.subarray(8 * a, 8 * a + 8), o);
      lineData.set(place.subarray(8 * b, 8 * b + 8), o + 8);
      lineData.set([value, hue[a], hue[b], on, much], o + 16);
    });
    const list = [];
    for (let n = id.star; n < id.score; n++) if (n < id.product || n >= id.ring1 || struckNodes.has(n)) list.push(n);
    const nodeData = new Float32Array(NODE * list.length);
    list.forEach((n, i) => {
      nodeData.set(place.subarray(8 * n, 8 * n + 8), NODE * i);
      nodeData.set([n >= id.ring1 ? 1 : 0, Math.min(1, Math.abs(nodes[n])), hue[n], struckNodes.has(n) ? 1 : 0], NODE * i + 8);
    });

    this.signals.set(i, { lines: this.buffer(lineData, LINE, [4, 4, 4, 4, 4, 1]), nodes: this.buffer(nodeData, NODE, [4, 4, 4]) });
  }

  buffer(data, stride, sizes) {
    const { gl } = this;
    const vao = gl.createVertexArray();
    const buffer = gl.createBuffer();
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    let at = 0;
    sizes.forEach((size, i) => {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, size, gl.FLOAT, false, 4 * stride, 4 * at);
      gl.vertexAttribDivisor(i, 1);
      at += size;
    });
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    return { vao, buffer, count: data.length / stride };
  }

  /** One step for each program, as in tree.js; after the first signal. */
  firstUses() {
    const { gl } = this;
    const [{ lines, nodes }] = this.signals.values();
    return [
      () => firstUse(gl, this.lines.program, lines.vao, gl.TRIANGLE_STRIP, true),
      () => firstUse(gl, this.nodes.program, nodes.vao, gl.TRIANGLE_STRIP, true),
      () => firstUse(gl, this.suns.program, this.empty, gl.TRIANGLE_STRIP),
    ];
  }

  forget(i) {
    const parts = this.signals.get(i);
    if (!parts) return;
    this.signals.delete(i);
    for (const { vao, buffer } of [parts.lines, parts.nodes]) {
      this.gl.deleteVertexArray(vao);
      this.gl.deleteBuffer(buffer);
    }
  }

  clear() {
    for (const i of [...this.signals.keys()]) this.forget(i);
  }

  draw(frame) {
    if (this.light <= 0 || !this.shown.length) return;
    const { gl } = this;
    const { width, height, viewProj: m } = frame;
    const scale = frame.pixelRatio;
    const perUnit = 0.5 * height * Math.hypot(m[1], m[5], m[9]); // pixels a unit at distance 1
    gl.disable(gl.DEPTH_TEST);
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.FUNC_ADD);
    gl.blendFunc(gl.ONE, gl.ONE);
    for (const one of this.shown) {
      const seed = { ...USUAL, ...one };
      const { at, size } = seed;
      if (seed.light <= 0) continue;
      const w = m[3] * at[0] + m[7] * at[1] + m[11] * at[2] + m[15];
      if (w < 0.05) continue;
      const pixels = (size * perUnit) / w; // from the sun to the farthest star
      const large = clamp01(pixels / scale / LOOK.full);
      const light = this.light * seed.light;
      const front = seed.front ?? -9;
      const parts = this.signals.get(seed.i);
      if (parts && seed.open > 0 && pixels > 2) {
        const glow = light * (LOOK.least + (1 - LOOK.least) * large);
        for (const part of ['lines', 'nodes']) {
          const { program: used, uniforms: u } = this[part];
          gl.useProgram(used);
          gl.uniformMatrix4fv(u.uViewProj, false, m);
          gl.uniform2f(u.uScreen, width, height);
          gl.uniform3fv(u.uAt, at);
          gl.uniformMatrix3fv(u.uTurn, false, this.turnOf(seed));
          gl.uniform1f(u.uOpen, clamp01(seed.open));
          gl.uniform1f(u.uFront, front);
          gl.uniform1f(u.uLight, glow);
          gl.uniform1f(u.uScale, scale);
          if (u.uSmall) gl.uniform1f(u.uSmall, large);
          gl.bindVertexArray(parts[part].vao);
          gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, part === 'lines' ? 2 * (SEGMENTS + 1) : 4, parts[part].count);
        }
      }
      if (seed.point > 0) {
        const { sun } = LOOK;
        const { program: used, uniforms: u } = this.suns;
        const open = smoothstep(0, 1, seed.open);
        const here = smoothstep(0.97, 1.05, front); // the lightning is in it
        const struck = front > 0.97 ? here * Math.exp(-Math.max(0, front - 1.02) / 0.12) : 0;
        const tint = seed.tint ?? [0, 0, 0];
        gl.useProgram(used);
        gl.uniformMatrix4fv(u.uViewProj, false, m);
        gl.uniform2f(u.uScreen, width, height);
        gl.uniform3fv(u.uAt, at);
        gl.uniform1f(u.uRadius, Math.max(sun.least * scale, (sun.radius[0] + (sun.radius[1] - sun.radius[0]) * open) * pixels) * (1 + 0.35 * struck));
        gl.uniform4f(u.uTint, tint[0], tint[1], tint[2], seed.tint ? here : 0);
        gl.uniform1f(u.uGlow, light * seed.point * (1 + sun.struck * struck));
        gl.bindVertexArray(this.empty);
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      }
    }
    gl.bindVertexArray(null);
  }

  /** The three axes of the network in the scene, each `size` long. */
  turnOf(seed) {
    const { up, size } = seed;
    const x = outOf(seed).map((v) => -v);
    const away = up[0] * x[0] + up[1] * x[1] + up[2] * x[2];
    const straight = up.map((v, k) => v - away * x[k]);
    const y = unit(Math.hypot(...straight) > 1e-3 ? straight : cross(x, [0, 0, 1]));
    const z = cross(x, y);
    this.turn.set([...x, ...y, ...z].map((v) => v * size));
    return this.turn;
  }
}
