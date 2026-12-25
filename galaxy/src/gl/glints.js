// Fine glints on pieces that answer when another one lands beside them: light
// only, nothing moves. Drawn after the boards, so that no piece covers them.

import { program } from './util.js';

const MOST = 16;
const LOOK = {
  size: 190, // pixels of a picture 1440 high, with all of its halo
  rise: 0.035, // seconds
  fade: 0.24,
  white: [1.0, 0.95, 0.86],
  black: [0.62, 0.66, 1.0],
  light: 11,
};

const VS = `
layout(location = 0) in vec4 aAt; // place, light: positive for a white piece, negative for a black one
uniform mat4 uViewProj;
uniform float uScale;
out vec3 vColour;
void main() {
  gl_Position = uViewProj * vec4(aAt.xyz, 1.0);
  gl_PointSize = ${LOOK.size.toFixed(1)} * uScale;
  vColour = (aAt.w > 0.0 ? vec3(${LOOK.white.map((x) => x.toFixed(2)).join(', ')}) : vec3(${LOOK.black.map((x) => x.toFixed(2)).join(', ')})) * abs(aAt.w);
}`;

const FS = `
in vec3 vColour;
out vec4 outColour;
void main() {
  vec2 q = gl_PointCoord * 2.0 - 1.0;
  float r = dot(q, q);
  if (r > 1.0) discard;
  // A sharp point, a breath of light around it and two hairlines across.
  float hair = exp(-abs(q.x) * 70.0 - abs(q.y) * 5.0) + exp(-abs(q.y) * 70.0 - abs(q.x) * 5.0);
  outColour = vec4(vColour * (exp(-300.0 * r) + 0.07 * exp(-14.0 * r) + 0.22 * hair) * (1.0 - r), 0.0);
}`;

/** For `compileAhead`. */
export const GLINT_SOURCES = [[VS, FS]];

export class GlintsPass {
  #program;
  #array;
  #buffer;
  #data = new Float32Array(4 * MOST);

  constructor(gl) {
    /** [{ at: [x, y, z], white, seconds: since it began, negative before }], 16 at most. */
    this.glints = [];
    this.#program = program(gl, VS, FS);
    this.#array = gl.createVertexArray();
    this.#buffer = gl.createBuffer();
    gl.bindVertexArray(this.#array);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.#buffer);
    gl.bufferData(gl.ARRAY_BUFFER, this.#data, gl.DYNAMIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 0, 0);
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
  }

  get hidden() {
    return !this.glints.some(({ seconds }) => seconds > 0 && seconds < 8 * LOOK.fade);
  }

  draw({ gl, viewProj, height }) {
    const data = this.#data;
    let n = 0;
    for (const { at, white, seconds } of this.glints) {
      if (seconds <= 0 || n === MOST) continue;
      const light = LOOK.light * Math.min(1, seconds / LOOK.rise) * Math.exp(-Math.max(0, seconds - LOOK.rise) / LOOK.fade);
      data.set(at, 4 * n);
      data[4 * n++ + 3] = white ? light : -light;
    }
    const { program: handle, uniforms: u } = this.#program;
    gl.useProgram(handle);
    gl.uniformMatrix4fv(u.uViewProj, false, viewProj);
    gl.uniform1f(u.uScale, height / 1440);
    gl.disable(gl.DEPTH_TEST);
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.FUNC_ADD);
    gl.blendFunc(gl.ONE, gl.ONE);
    gl.bindVertexArray(this.#array);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.#buffer);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, data, 0, 4 * n);
    gl.drawArrays(gl.POINTS, 0, n);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    gl.bindVertexArray(null);
    gl.disable(gl.BLEND);
  }
}
