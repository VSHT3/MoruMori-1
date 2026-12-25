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

function begin(gl, vs, fs, kept) {
  const shaders = [compile(gl, gl.VERTEX_SHADER, vs), compile(gl, gl.FRAGMENT_SHADER, fs)];
  const linked = gl.createProgram();
  for (const shader of shaders) gl.attachShader(linked, shader);
  if (kept) gl.transformFeedbackVaryings(linked, kept, gl.INTERLEAVED_ATTRIBS);
  gl.linkProgram(linked);
  return { linked, shaders };
}

const begun = new Map(); // by their sources

/** Gives the page time for a frame. */
export const pause = (milliseconds = 0) => new Promise((done) => setTimeout(done, milliseconds));

/**
 * Has programs compiled beside the page, where the browser can do that:
 * `program` then finds them done. `sources`: [vs, fs, kept], as it takes them.
 */
export async function compileAhead(gl, sources) {
  const parallel = gl.getExtension('KHR_parallel_shader_compile');
  const all = sources.map(([vs, fs, kept = null]) => {
    const one = begin(gl, vs, fs, kept);
    begun.set(vs + fs, one);
    return one.linked;
  });
  await pause();
  while (parallel && !gl.isContextLost() && !all.every((linked) => gl.getProgramParameter(linked, parallel.COMPLETION_STATUS_KHR))) await pause(16);
}

/** Runs a generator to its end, with a frame of the page between its steps; resolves to what it returns. */
export async function inSteps(work) {
  for (;;) {
    const { done, value } = work.next();
    if (done) return value;
    await pause();
  }
}

/**
 * Compiles and links a program. Sources without a `#version` line get the
 * GLSL ES 3.00 header and highp defaults. `uniforms` maps names (arrays
 * without their `[0]`) to locations. `kept`: outputs of the vertex shader that
 * go into a transform feedback buffer, one after the other.
 */
export function program(gl, vs, fs, kept = null) {
  const { linked, shaders } = begun.get(vs + fs) ?? begin(gl, vs, fs, kept);
  begun.delete(vs + fs);
  if (!gl.getProgramParameter(linked, gl.LINK_STATUS) && !gl.isContextLost()) {
    const log = shaders.map((s) => gl.getShaderInfoLog(s)).concat(gl.getProgramInfoLog(linked));
    throw new Error(`Shader error: ${log.filter(Boolean).join('\n')}`);
  }
  for (const shader of shaders) gl.deleteShader(shader);

  const uniforms = {};
  const count = gl.getProgramParameter(linked, gl.ACTIVE_UNIFORMS) ?? 0;
  for (let i = 0; i < count; i++) {
    const { name } = gl.getActiveUniform(linked, i);
    uniforms[name.replace(/\[0\]$/, '')] = gl.getUniformLocation(linked, name);
  }
  return { program: linked, uniforms };
}

/**
 * Uses a program for the first time, for a draw of which nothing is seen: all
 * its uniforms are still 0. The target and the blending have to be the real
 * ones, since drivers build it anew for others.
 */
export function firstUse(gl, handle, vao, mode, isInstanced = false) {
  gl.useProgram(handle);
  gl.bindVertexArray(vao);
  if (isInstanced) gl.drawArraysInstanced(mode, 0, 4, 1);
  else gl.drawArrays(mode, 0, mode === gl.POINTS ? 1 : 4);
  gl.bindVertexArray(null);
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
