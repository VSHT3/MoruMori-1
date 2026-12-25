// Small WebGL2 helpers.

const HEADER = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
`;

function compile(gl, type, source) {
  const text = source.trimStart();
  const shader = gl.createShader(type);
  gl.shaderSource(shader, text.startsWith('#version') ? text : HEADER + text);
  gl.compileShader(shader);
  return shader;
}

/**
 * Compiles and links a program. Sources without a `#version` line get the
 * GLSL ES 3.00 header and highp defaults. `uniforms` maps names (arrays
 * without their `[0]`) to locations. `kept`: outputs of the vertex shader that
 * go into a transform feedback buffer, one after the other.
 */
export function program(gl, vs, fs, kept = null) {
  const vertex = compile(gl, gl.VERTEX_SHADER, vs);
  const fragment = compile(gl, gl.FRAGMENT_SHADER, fs);
  const linked = gl.createProgram();
  gl.attachShader(linked, vertex);
  gl.attachShader(linked, fragment);
  if (kept) gl.transformFeedbackVaryings(linked, kept, gl.INTERLEAVED_ATTRIBS);
  gl.linkProgram(linked);
  if (!gl.getProgramParameter(linked, gl.LINK_STATUS) && !gl.isContextLost()) {
    const log = [vertex, fragment].map((s) => gl.getShaderInfoLog(s)).concat(gl.getProgramInfoLog(linked));
    throw new Error(`Shader error: ${log.filter(Boolean).join('\n')}`);
  }
  gl.deleteShader(vertex);
  gl.deleteShader(fragment);

  const uniforms = {};
  const count = gl.getProgramParameter(linked, gl.ACTIVE_UNIFORMS) ?? 0;
  for (let i = 0; i < count; i++) {
    const { name } = gl.getActiveUniform(linked, i);
    uniforms[name.replace(/\[0\]$/, '')] = gl.getUniformLocation(linked, name);
  }
  return { program: linked, uniforms };
}

/** A texture that can be drawn into: { texture, framebuffer, width, height }. */
export function target(gl, format, width, height, filter = gl.LINEAR) {
  const texture = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, texture);
  gl.texStorage2D(gl.TEXTURE_2D, 1, format, width, height);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  const framebuffer = gl.createFramebuffer();
  gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
  return { texture, framebuffer, width, height };
}

export function freeTarget(gl, { texture, framebuffer }) {
  gl.deleteTexture(texture);
  gl.deleteFramebuffer(framebuffer);
}

/** A multisampled target with depth, to be resolved into a texture by a blit. */
export function multisampled(gl, format, width, height, samples) {
  const buffer = (attachment, internal) => {
    const renderbuffer = gl.createRenderbuffer();
    gl.bindRenderbuffer(gl.RENDERBUFFER, renderbuffer);
    gl.renderbufferStorageMultisample(gl.RENDERBUFFER, samples, internal, width, height);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, attachment, gl.RENDERBUFFER, renderbuffer);
    return renderbuffer;
  };
  const framebuffer = gl.createFramebuffer();
  gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer);
  const buffers = [buffer(gl.COLOR_ATTACHMENT0, format), buffer(gl.DEPTH_ATTACHMENT, gl.DEPTH_COMPONENT24)];
  return { framebuffer, buffers, width, height };
}

export function freeMultisampled(gl, { framebuffer, buffers }) {
  for (const buffer of buffers) gl.deleteRenderbuffer(buffer);
  gl.deleteFramebuffer(framebuffer);
}

export const clamp01 = (x) => (x < 0 ? 0 : x > 1 ? 1 : x);

export function smoothstep(low, high, x) {
  const t = clamp01((x - low) / (high - low));
  return t * t * (3 - 2 * t);
}

/** Seeded noise 0..1 for a pair of whole numbers. */
export function hash(a, b) {
  let h = Math.imul(a + 0x3c6ef35f, 0x2545f491) ^ Math.imul(b + 0x1b873593, 0x5bd1e995);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
}
