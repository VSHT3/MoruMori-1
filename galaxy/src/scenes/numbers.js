// Small numbers that stand beside points of the scene. They are part of the
// picture, so that the film has them too, and as sharp as the page's own text.

import { firstUse, program } from '../gl/util.js';

const FONT = '"Martian Mono", ui-monospace, monospace';
const WEIGHT = 400;

const VS = `#version 300 es
precision highp float;
uniform mat4 uViewProj;
uniform vec3 uAt;
uniform vec4 uBox;  // offset of the lower left corner and size, in pixels
uniform vec2 uSize; // of the picture, in pixels
out vec2 vAt;
void main() {
  vAt = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  vec4 p = uViewProj * vec4(uAt, 1.0);
  if (p.w < 0.1) {
    gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
    return;
  }
  // On whole pixels, so that the strokes stay sharp.
  vec2 corner = floor((p.xy / p.w * 0.5 + 0.5) * uSize + uBox.xy) + vAt * uBox.zw;
  gl_Position = vec4(corner / uSize * 2.0 - 1.0, 0.0, 1.0);
}`;

const FS = `#version 300 es
precision highp float;
uniform sampler2D uText;
uniform vec3 uColour;
in vec2 vAt;
out vec4 color;
void main() {
  color = vec4(uColour * texture(uText, vec2(vAt.x, 1.0 - vAt.y)).a, 0.0);
}`;

/** For `compileAhead`. */
export const NUMBER_SOURCES = [[VS, FS]];

export class NumberPass {
  /** What is there: [{ text, at (a place in the scene), size, beside (to the right, or if negative to the left of it) and above, all in CSS pixels, colour (linear), light 0..1 }]. */
  shown = [];
  hidden = false;
  #gl;
  #program;
  #nothing;
  #painted = new Map(); // text and size -> { texture, width, height }

  constructor(gl) {
    this.#gl = gl;
    this.#program = program(gl, VS, FS);
    this.#nothing = gl.createVertexArray();
  }

  /** One step for the program, as in tree.js. */
  firstUses() {
    return [() => firstUse(this.#gl, this.#program.program, this.#nothing, this.#gl.TRIANGLE_STRIP)];
  }

  #paint(text, size) {
    const key = `${text} ${size}`;
    const known = this.#painted.get(key);
    if (known) return known;
    const gl = this.#gl;
    const canvas = document.createElement('canvas');
    const pen = canvas.getContext('2d');
    const font = `${WEIGHT} ${size}px ${FONT}`;
    pen.font = font;
    canvas.width = Math.ceil(pen.measureText(text).width) + 2;
    canvas.height = Math.ceil(1.3 * size);
    pen.font = font;
    pen.fillStyle = '#fff';
    pen.fillText(text, 1, Math.round(size));
    const texture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, canvas);
    for (const side of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, side, gl.NEAREST);
    for (const side of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, side, gl.CLAMP_TO_EDGE);
    gl.bindTexture(gl.TEXTURE_2D, null);
    const painted = { texture, width: canvas.width, height: canvas.height };
    this.#painted.set(key, painted);
    return painted;
  }

  draw({ viewProj, width, height, pixelRatio }) {
    if (!this.shown.some(({ light }) => light > 0)) return;
    const gl = this.#gl;
    const { program: handle, uniforms: u } = this.#program;
    gl.useProgram(handle);
    gl.uniformMatrix4fv(u.uViewProj, false, viewProj);
    gl.uniform2f(u.uSize, width, height);
    gl.uniform1i(u.uText, 0);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindVertexArray(this.#nothing);
    gl.disable(gl.DEPTH_TEST);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE);
    for (const { text, at, size, beside, above, colour, light } of this.shown) {
      if (light <= 0) continue;
      const painted = this.#paint(text, Math.round(size * pixelRatio));
      gl.bindTexture(gl.TEXTURE_2D, painted.texture);
      gl.uniform3f(u.uAt, ...at);
      gl.uniform4f(u.uBox, beside * pixelRatio - (beside < 0 ? painted.width : 0), (above + 0.12 * size * Math.sign(above)) * pixelRatio - 0.5 * painted.height, painted.width, painted.height);
      gl.uniform3f(u.uColour, ...colour.map((x) => x * light));
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.bindVertexArray(null);
  }
}
