// How far the network was off while it was trained, as one hairline drawn as
// far as `shown`. It lies flat on the picture, whatever the camera does, so that
// a falling error is seen to fall. A light pass.

import { program } from './util.js';

const LOOK = {
  width: 1.25, // pixels of a picture 1440 high
  rest: 0.3, // light of what is long past
  fresh: 1.15, // light added right behind the head
  fades: 0.085, // over this part of the whole width
  line: [0.12, 0.66, 0.94],
  hot: [0.86, 0.97, 1.0],
  head: [26, 5.2], // pixels, light
  dot: [5.5, 0.55],
  passed: 2.2, // light a dot adds as the head runs over it
};

const STEPS = 12; // pieces of the line between two points
const PICTURE = 1440;

const mix = (a, b, k) => a + (b - a) * k;
const num = (x) => (Number.isInteger(x) ? x.toFixed(1) : String(x));
const vec = (v) => `vec3(${v.map(num).join(', ')})`;

const HEAD = `
uniform vec4 uBox; // left, top, width and height, in parts of the picture
uniform float uShown, uLight, uScale;
vec4 onPicture(vec2 p) {
  vec2 q = vec2(uBox.x + p.x * uBox.z, uBox.y + (1.0 - p.y) * uBox.w);
  return vec4(2.0 * q.x - 1.0, 1.0 - 2.0 * q.y, 0.0, 1.0);
}
`;

const LINE_VS = `${HEAD}
layout(location = 0) in vec4 aHere; // place, slope there, side
uniform vec2 uSize;
out float vSide, vX;
void main() {
  vec4 at = onPicture(aHere.xy);
  vec2 way = normalize(vec2(1.0, aHere.z) * uBox.zw * uSize);
  vSide = aHere.w * (0.5 * ${num(LOOK.width)} * uScale + 1.0);
  at.xy += vec2(-way.y, way.x) * vSide * 2.0 / uSize;
  vX = aHere.x;
  gl_Position = at;
}`;

const LINE_FS = `
in float vSide, vX;
uniform float uShown, uLight, uScale;
out vec4 outColour;
void main() {
  float width = ${num(LOOK.width)} * uScale;
  float cover = clamp(0.5 * width + 0.5 - abs(vSide), 0.0, 1.0) * min(width, 1.0);
  float behind = uShown - vX;
  if (behind < 0.0) discard;
  float fresh = exp(-behind / ${num(LOOK.fades)});
  vec3 light = mix(${vec(LOOK.line)}, ${vec(LOOK.hot)}, fresh * fresh) * (${num(LOOK.rest)} + ${num(LOOK.fresh)} * fresh);
  outColour = vec4(light * cover * uLight, 0.0);
}`;

const DOT_VS = `${HEAD}
layout(location = 0) in vec2 aPoint;
uniform bool uHead;
out vec3 vColour;
out float vSharp;
void main() {
  gl_Position = onPicture(aPoint);
  float behind = uShown - aPoint.x;
  if (uHead) {
    gl_PointSize = ${num(LOOK.head[0])} * uScale;
    vColour = ${vec(LOOK.hot)} * ${num(LOOK.head[1])} * uLight;
    vSharp = 34.0;
    return;
  }
  gl_PointSize = max(${num(LOOK.dot[0])} * uScale, 2.0);
  vColour = ${vec(LOOK.line)} * (${num(LOOK.dot[1])} + ${num(LOOK.passed)} * exp(-max(behind, 0.0) / 0.03)) * uLight;
  vSharp = 5.0;
  if (behind < 0.0) gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
}`;

const DOT_FS = `
in vec3 vColour;
in float vSharp;
out vec4 outColour;
void main() {
  vec2 q = gl_PointCoord * 2.0 - 1.0;
  float r = dot(q, q);
  if (r > 1.0) discard;
  outColour = vec4(vColour * (exp(-vSharp * r) + 0.018 * (1.0 - r)) * (1.0 - r), 0.0);
}`;

/**
 * Slopes for a smooth line through all points that never rises or falls beyond
 * two neighbours: nothing is drawn that was not measured.
 */
function slopesOf(points) {
  const n = points.length / 2;
  const steep = Array.from({ length: Math.max(0, n - 1) }, (_, i) => {
    const wide = points[2 * i + 2] - points[2 * i];
    return wide > 0 ? (points[2 * i + 3] - points[2 * i + 1]) / wide : 0;
  });
  return Float32Array.from({ length: n }, (_, i) => {
    const a = steep[i - 1] ?? steep[i] ?? 0, b = steep[i] ?? a;
    return a * b <= 0 ? 0 : (2 * a * b) / (a + b);
  });
}

export class CurvePass {
  #gl;
  #programs;
  #line;
  #dots;
  #head;
  #points = new Float32Array(0);
  #slopes = new Float32Array(0);
  #place = new Float32Array(2);

  constructor(gl) {
    this.#gl = gl;
    /** How much of the curve is drawn: the place of its head along x, 0..1. */
    this.shown = 0;
    this.light = 1;
    /** Where it lies: left, top, width and height, in parts of the picture. */
    this.box = [0.33, 0.77, 0.33, 0.1];
    this.#programs = { line: program(gl, LINE_VS, LINE_FS), dot: program(gl, DOT_VS, DOT_FS) };
    const strip = (floats) => {
      const array = gl.createVertexArray(), buffer = gl.createBuffer();
      gl.bindVertexArray(array);
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, floats, gl.FLOAT, false, 0, 0);
      return { array, buffer, count: 0 };
    };
    this.#line = strip(4);
    this.#dots = strip(2);
    this.#head = strip(2);
    gl.bufferData(gl.ARRAY_BUFFER, 8, gl.DYNAMIC_DRAW);
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
  }

  get hidden() {
    return this.light <= 0 || this.shown <= 0 || this.#points.length < 4;
  }

  /** x and y of every snapshot, 0..1 each, x rising. */
  setPoints(points) {
    const gl = this.#gl;
    this.#points = points.slice();
    this.#slopes = slopesOf(points);
    const pieces = Math.max(0, points.length / 2 - 1) * STEPS;
    const data = new Float32Array(8 * (pieces + 1));
    const [first = 0, last = 1] = [points[0], points[points.length - 2]];
    for (let i = 0; i <= pieces; i++) {
      // Points that lie close together get close steps.
      const n = Math.min(points.length / 2 - 2, Math.floor(i / STEPS));
      const x = i === pieces ? last : i === 0 ? first : mix(points[2 * n], points[2 * n + 2], (i - n * STEPS) / STEPS);
      const y = this.#heightAt(x, n);
      const slope = (this.#heightAt(x + 1e-4, n) - this.#heightAt(x - 1e-4, n)) / 2e-4;
      data.set([x, y, slope, -1, x, y, slope, 1], 8 * i);
    }
    this.#line.count = 2 * (pieces + 1);
    this.#dots.count = points.length / 2;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.#line.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.#dots.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, this.#points, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
  }

  draw(frame) {
    if (this.hidden) return;
    const { gl } = frame;
    this.#findHead();
    gl.disable(gl.DEPTH_TEST);
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.FUNC_ADD);
    gl.blendFunc(gl.ONE, gl.ONE);
    this.#use('line', frame);
    gl.bindVertexArray(this.#line.array);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, this.#line.count);
    const u = this.#use('dot', frame);
    gl.uniform1i(u.uHead, 0);
    gl.bindVertexArray(this.#dots.array);
    gl.drawArrays(gl.POINTS, 0, this.#dots.count);
    gl.uniform1i(u.uHead, 1);
    gl.bindVertexArray(this.#head.array);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.#head.buffer);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.#place);
    gl.drawArrays(gl.POINTS, 0, 1);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    gl.bindVertexArray(null);
    gl.disable(gl.BLEND);
  }

  #use(name, frame) {
    const { gl } = frame;
    const { program: handle, uniforms: u } = this.#programs[name];
    gl.useProgram(handle);
    gl.uniform4fv(u.uBox, this.box);
    if (u.uSize) gl.uniform2f(u.uSize, frame.width, frame.height);
    gl.uniform1f(u.uScale, frame.height / PICTURE);
    gl.uniform1f(u.uShown, this.#place[0]);
    gl.uniform1f(u.uLight, this.light * (1 - 0.6 * (frame.dim ?? 0)));
    return u;
  }

  #findHead() {
    const points = this.#points, last = points.length / 2 - 1;
    if (last < 1) return;
    const x = Math.min(points[2 * last], Math.max(points[0], this.shown));
    let n = 0;
    while (n < last - 1 && points[2 * n + 2] < x) n++;
    this.#place[0] = x;
    this.#place[1] = this.#heightAt(x, n);
  }

  /** The curve at x, between the points n and n + 1. */
  #heightAt(x, n) {
    const points = this.#points, slopes = this.#slopes;
    const wide = points[2 * n + 2] - points[2 * n];
    if (!(wide > 0)) return points[2 * n + 1];
    const t = Math.min(1, Math.max(0, (x - points[2 * n]) / wide)), s = 1 - t;
    return (
      s * s * (1 + 2 * t) * points[2 * n + 1] + t * t * (1 + 2 * s) * points[2 * n + 3] +
      t * s * wide * (s * slopes[n] - t * slopes[n + 1])
    );
  }
}
