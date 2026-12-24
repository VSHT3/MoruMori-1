// The six chess pieces as meshes, built from a few drawn curves. Units are
// those of the scene; a piece stands on y = 0 around the y axis and faces +x.
//
// Curves are lists of [x, y] or [x, y, 1]: a smooth line through the points,
// with a corner at every point marked 1.

/** The bishop's cut: a slab that starts at (x, y) and runs outwards along `angle`. */
export const SLIT = { x: 0.018, y: 0.7, angle: 0.92, half: 0.0125 };

/** The knight's eye, seen from the side. */
export const EYE = { x: 0.083, y: 0.632 };

const SEGMENTS = 48;
const TAU = Math.PI * 2;

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const mix = (a, b, k) => a + (b - a) * k;
const smoothstep = (a, b, v) => {
  const k = clamp((v - a) / (b - a), 0, 1);
  return k * k * (3 - 2 * k);
};
const bump = (d, width) => Math.exp(-(d * d) / (width * width));

function randomSource(seed) {
  let state = seed >>> 0;
  return () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state / 4294967296;
  };
}

class Mesh {
  constructor() {
    this.position = [];
    this.normal = [];
    this.index = [];
  }

  vertex(x, y, z, nx, ny, nz) {
    const length = Math.hypot(nx, ny, nz) || 1;
    this.position.push(x, y, z);
    this.normal.push(nx / length, ny / length, nz / length);
    return this.position.length / 3 - 1;
  }

  quad(a, b, c, d) {
    this.index.push(a, b, c, a, c, d);
  }
}

// Curves

/** Centripetal spline through the points of one run without corners. */
function smoothRun(run, spacing) {
  const last = run.length - 1;
  if (last === 1) return [run[0], run[1]];
  const at = (i) => {
    if (i < 0) return [2 * run[0][0] - run[1][0], 2 * run[0][1] - run[1][1]];
    if (i > last) return [2 * run[last][0] - run[last - 1][0], 2 * run[last][1] - run[last - 1][1]];
    return run[i];
  };
  const knot = (a, b) => Math.sqrt(Math.hypot(b[0] - a[0], b[1] - a[1]));
  const blend = (a, b, ta, tb, t) => {
    const k = (t - ta) / (tb - ta);
    return [mix(a[0], b[0], k), mix(a[1], b[1], k)];
  };
  const out = [run[0]];
  for (let i = 0; i < last; i++) {
    const p0 = at(i - 1), p1 = at(i), p2 = at(i + 1), p3 = at(i + 2);
    const t1 = knot(p0, p1), t2 = t1 + knot(p1, p2), t3 = t2 + knot(p2, p3);
    const steps = clamp(Math.ceil(Math.hypot(p2[0] - p1[0], p2[1] - p1[1]) / spacing), 3, 12);
    for (let s = 1; s <= steps; s++) {
      const t = mix(t1, t2, s / steps);
      const a = blend(p0, p1, 0, t1, t), b = blend(p1, p2, t1, t2, t), c = blend(p2, p3, t2, t3, t);
      out.push(blend(blend(a, b, 0, t2, t), blend(b, c, t1, t3, t), t1, t2, t));
    }
  }
  return out;
}

function splitAtCorners(points) {
  const runs = [];
  let run = [points[0]];
  for (let i = 1; i < points.length; i++) {
    run.push(points[i]);
    if (points[i][2] || i === points.length - 1) {
      runs.push(run);
      run = [points[i]];
    }
  }
  return runs;
}

/** A closed outline; its first point must be a corner. */
function closedOutline(points, spacing) {
  return splitAtCorners([...points, points[0]]).flatMap((run) => smoothRun(run, spacing).slice(0, -1));
}

/** Profile of a ball that sits on a neck of radius `neck`, from there to the top. */
function ball(centre, radius, neck) {
  const start = -Math.acos(neck / radius);
  const points = [];
  for (let i = 0; i <= 12; i++) {
    const angle = mix(start, Math.PI / 2, i / 12);
    points.push([i === 12 ? 0 : radius * Math.cos(angle), centre + radius * Math.sin(angle), i === 0 || i === 12 ? 1 : 0]);
  }
  return points;
}

/** Profile of the round plinth all pieces share, up to its shoulder. */
function plinth(radius) {
  return [
    [0, 0, 1], [radius - 0.008, 0, 1],
    [radius, 0.01], [radius, 0.044], [radius - 0.01, 0.058, 1],
    [radius - 0.034, 0.064, 1],
  ];
}

// Solids

/** Turns a profile of [radius, y], drawn from bottom to top, around the y axis. */
function lathe(mesh, points) {
  for (const run of splitAtCorners(points)) {
    const line = smoothRun(run, 0.014);
    const last = line.length - 1;
    let previous = -1;
    for (let i = 0; i <= last; i++) {
      const [r, y] = line[i];
      const before = line[Math.max(0, i - 1)], after = line[Math.min(last, i + 1)];
      const pole = i === last && r < 1e-6;
      const nr = pole ? 0 : after[1] - before[1];
      const ny = pole ? 1 : before[0] - after[0];
      const first = mesh.position.length / 3;
      for (let s = 0; s <= SEGMENTS; s++) {
        const c = Math.cos((s / SEGMENTS) * TAU), d = Math.sin((s / SEGMENTS) * TAU);
        mesh.vertex(r * c, y, r * d, nr * c, ny, nr * d);
      }
      if (previous >= 0) {
        for (let s = 0; s < SEGMENTS; s++) mesh.quad(previous + s, previous + s + 1, first + s + 1, first + s);
      }
      previous = first;
    }
  }
}

/** A band of quads; `edge(i)` gives two points and their common normal. */
function band(mesh, count, edge) {
  let a = -1, b = -1;
  for (let i = 0; i <= count; i++) {
    const [p, q, n] = edge(i);
    const c = mesh.vertex(...p, ...n), d = mesh.vertex(...q, ...n);
    if (i > 0) mesh.quad(a, c, d, b);
    a = c;
    b = d;
  }
}

/** A block of a ring wall, as on the top of a tower. */
function merlon(mesh, inner, outer, bottom, top, from, to) {
  const steps = 6;
  const at = (r, y, i) => {
    const angle = mix(from, to, i / steps);
    return [r * Math.cos(angle), y, r * Math.sin(angle)];
  };
  const radial = (i, sign) => {
    const angle = mix(from, to, i / steps);
    return [sign * Math.cos(angle), 0, sign * Math.sin(angle)];
  };
  band(mesh, steps, (i) => [at(outer, bottom, i), at(outer, top, i), radial(i, 1)]);
  band(mesh, steps, (i) => [at(outer, top, i), at(inner, top, i), [0, 1, 0]]);
  band(mesh, steps, (i) => [at(inner, top, i), at(inner, bottom, i), radial(i, -1)]);
  for (const [i, angle, sign] of [[0, from, 1], [steps, to, -1]]) {
    const normal = [sign * Math.sin(angle), 0, -sign * Math.cos(angle)];
    band(mesh, 1, (s) => [at(s ? inner : outer, bottom, i), at(s ? inner : outer, top, i), normal]);
  }
}

function bead(mesh, x, y, z, radius) {
  const rows = 6, columns = 10;
  for (let row = 0; row < rows; row++) {
    const low = (row / rows - 0.5) * Math.PI, high = ((row + 1) / rows - 0.5) * Math.PI;
    let a = -1, b = -1;
    for (let i = 0; i <= columns; i++) {
      const angle = (i / columns) * TAU;
      const point = (tilt) => {
        const nx = Math.cos(tilt) * Math.cos(angle), ny = Math.sin(tilt), nz = Math.cos(tilt) * Math.sin(angle);
        return mesh.vertex(x + radius * nx, y + radius * ny, z + radius * nz, nx, ny, nz);
      };
      const c = point(low), d = point(high);
      if (i > 0) mesh.quad(a, c, d, b);
      a = c;
      b = d;
    }
  }
}

/** Eight points around the queen's head, each with a bead. */
function coronet(mesh) {
  const tips = 8, count = tips * 12;
  const foot = 0.898, rise = 0.042, spike = 0.05;
  const at = (i) => {
    const angle = (i / count) * TAU;
    const wave = Math.abs((((i / count) * tips) % 1) - 0.5) * 2;
    return { c: Math.cos(angle), s: Math.sin(angle), top: foot + rise + spike * wave ** 1.6 };
  };
  band(mesh, count, (i) => {
    const { c, s, top } = at(i);
    const r = 0.15 + (top - foot) * 0.24;
    return [[0.15 * c, foot, 0.15 * s], [r * c, top, r * s], [c, -0.24, s]];
  });
  band(mesh, count, (i) => {
    const { c, s, top } = at(i);
    const r = 0.15 + (top - foot) * 0.24;
    return [[r * c, top, r * s], [(r - 0.014) * c, top, (r - 0.014) * s], [0, 1, 0]];
  });
  band(mesh, count, (i) => {
    const { c, s, top } = at(i);
    const r = 0.136 + (top - foot) * 0.24;
    return [[r * c, top, r * s], [0.128 * c, foot, 0.128 * s], [-c, 0.3, -s]];
  });
  for (let tip = 0; tip < tips; tip++) {
    const angle = (tip / tips) * TAU;
    const r = 0.143 + (rise + spike) * 0.24;
    bead(mesh, r * Math.cos(angle), foot + rise + spike + 0.011, r * Math.sin(angle), 0.0165);
  }
}

// Sculpting: an outline in the xy plane is swollen to a rounded solid.

function segmentDistance(px, py, a, b) {
  const dx = b[0] - a[0], dy = b[1] - a[1];
  const t = clamp(((px - a[0]) * dx + (py - a[1]) * dy) / (dx * dx + dy * dy || 1), 0, 1);
  return { distance: Math.hypot(px - a[0] - dx * t, py - a[1] - dy * t), t };
}

/** Distance to an outline, positive inside. */
function outlineDistance(outline, x, y) {
  let nearest = Infinity;
  let inside = false;
  for (let i = 0, j = outline.length - 1; i < outline.length; j = i++) {
    const a = outline[j], b = outline[i];
    nearest = Math.min(nearest, segmentDistance(x, y, a, b).distance);
    if (a[1] > y !== b[1] > y && x < ((b[0] - a[0]) * (y - a[1])) / (b[1] - a[1]) + a[0]) inside = !inside;
  }
  return inside ? nearest : -nearest;
}

function blur(field, nx, ny) {
  const pass = (source, stride, count, other, otherStride) => {
    const out = new Float32Array(source.length);
    for (let o = 0; o < other; o++) {
      for (let i = 0; i < count; i++) {
        const at = o * otherStride + i * stride;
        const low = i > 0 ? at - stride : at, high = i < count - 1 ? at + stride : at;
        out[at] = 0.25 * source[low] + 0.5 * source[at] + 0.25 * source[high];
      }
    }
    return out;
  };
  return pass(pass(field, 1, nx, ny, nx), nx, ny, nx, 1);
}

/**
 * `half(x, y)` is half the thickness, `round` how far from the outline the
 * solid reaches it, `gap(y)` half the width of a cut along the middle plane.
 */
function sculpt(mesh, { outline, step, thickest, round, half, gap = () => -1 }) {
  const xs = outline.map((p) => p[0]), ys = outline.map((p) => p[1]);
  const x0 = Math.min(...xs) - 2 * step, y0 = Math.min(...ys) - 2 * step;
  const nx = Math.ceil((Math.max(...xs) + 2 * step - x0) / step) + 1;
  const ny = Math.ceil((Math.max(...ys) + 2 * step - y0) / step) + 1;
  const nz = 2 * Math.ceil(thickest / step + 2);
  const z0 = -((nz - 1) / 2) * step;

  let depth = new Float32Array(nx * ny);
  const thick = new Float32Array(nx * ny);
  for (let j = 0; j < ny; j++) {
    for (let i = 0; i < nx; i++) {
      const x = x0 + i * step, y = y0 + j * step;
      depth[j * nx + i] = outlineDistance(outline, x, y);
      thick[j * nx + i] = half(x, y);
    }
  }
  depth = blur(blur(depth, nx, ny), nx, ny);

  const solid = (d, t, y, z) => {
    const wall = (Math.hypot(1 - Math.min(d, round) / round, z / t) - 1) * Math.min(t, round);
    return Math.max(wall, gap(y) - Math.abs(z));
  };
  const field = (x, y, z) => {
    const u = clamp((x - x0) / step, 0, nx - 1.001), v = clamp((y - y0) / step, 0, ny - 1.001);
    const i = Math.floor(u), j = Math.floor(v), at = j * nx + i;
    const read = (map) => mix(mix(map[at], map[at + 1], u - i), mix(map[at + nx], map[at + nx + 1], u - i), v - j);
    return solid(read(depth), read(thick), y, z);
  };

  const values = new Float32Array(nx * ny * nz);
  for (let k = 0, at = 0; k < nz; k++) {
    for (let j = 0; j < ny; j++) {
      for (let i = 0; i < nx; i++, at++) {
        values[at] = solid(depth[j * nx + i], thick[j * nx + i], y0 + j * step, z0 + k * step);
      }
    }
  }

  // One vertex in every cell the surface passes through, joined across the
  // grid edges it cuts.
  const stride = [1, nx, nx * ny];
  const corner = (c) => (c & 1) * stride[0] + ((c >> 1) & 1) * stride[1] + (c >> 2) * stride[2];
  const edges = [];
  for (let a = 0; a < 8; a++) for (let axis = 0; axis < 3; axis++) if (!(a & (1 << axis))) edges.push([a, a | (1 << axis), axis]);
  const vertexOf = new Int32Array(values.length).fill(-1);
  const e = step * 0.75;
  for (let k = 0; k < nz - 1; k++) {
    for (let j = 0; j < ny - 1; j++) {
      for (let i = 0; i < nx - 1; i++) {
        const at = i + j * stride[1] + k * stride[2];
        const sum = [0, 0, 0];
        let cuts = 0;
        for (const [a, b, axis] of edges) {
          const va = values[at + corner(a)], vb = values[at + corner(b)];
          if (va < 0 === vb < 0) continue;
          for (let n = 0; n < 3; n++) sum[n] += (a >> n) & 1;
          sum[axis] += va / (va - vb);
          cuts++;
        }
        if (!cuts) continue;
        const x = x0 + (i + sum[0] / cuts) * step, y = y0 + (j + sum[1] / cuts) * step, z = z0 + (k + sum[2] / cuts) * step;
        vertexOf[at] = mesh.vertex(
          x, y, z,
          field(x + e, y, z) - field(x - e, y, z),
          field(x, y + e, z) - field(x, y - e, z),
          field(x, y, z + e) - field(x, y, z - e),
        );
        const here = values[at] < 0;
        const cell = [i, j, k];
        for (let axis = 0; axis < 3; axis++) {
          if (here === values[at + stride[axis]] < 0) continue;
          const u = (axis + 1) % 3, v = (axis + 2) % 3;
          if (!cell[u] || !cell[v]) continue;
          mesh.quad(vertexOf[at], vertexOf[at - stride[u]], vertexOf[at - stride[u] - stride[v]], vertexOf[at - stride[v]]);
        }
      }
    }
  }
}

// The pieces

function pawn() {
  const mesh = new Mesh();
  lathe(mesh, [
    ...plinth(0.18),
    [0.141, 0.092], [0.104, 0.135], [0.075, 0.2], [0.06, 0.28], [0.056, 0.335, 1],
    [0.104, 0.348], [0.112, 0.36], [0.1, 0.373, 1], [0.053, 0.388, 1],
    ...ball(0.502, 0.118, 0.053),
  ]);
  return { mesh, height: 0.62, radius: 0.18 };
}

function rook() {
  const mesh = new Mesh();
  lathe(mesh, [
    ...plinth(0.208),
    [0.168, 0.1], [0.135, 0.148], [0.118, 0.23], [0.111, 0.34], [0.115, 0.44, 1],
    [0.146, 0.456], [0.153, 0.468], [0.146, 0.481, 1], [0.134, 0.489, 1],
    [0.145, 0.512], [0.164, 0.537], [0.17, 0.565, 1], [0.17, 0.622, 1],
    [0.12, 0.622, 1], [0.12, 0.585, 1], [0, 0.585, 1],
  ]);
  for (let i = 0; i < 6; i++) {
    const middle = ((i + 0.5) / 6) * TAU;
    merlon(mesh, 0.12, 0.17, 0.622, 0.72, middle - 0.33, middle + 0.33);
  }
  return { mesh, height: 0.72, radius: 0.208 };
}

function bishop() {
  const mesh = new Mesh();
  lathe(mesh, [
    ...plinth(0.206),
    [0.165, 0.102], [0.119, 0.155], [0.083, 0.24], [0.065, 0.36], [0.06, 0.49, 1],
    [0.116, 0.506], [0.124, 0.519], [0.112, 0.533, 1], [0.071, 0.543, 1],
    [0.069, 0.557, 1], [0.09, 0.565], [0.093, 0.575], [0.083, 0.586, 1], [0.057, 0.594, 1],
    [0.1, 0.638], [0.119, 0.7], [0.105, 0.772], [0.066, 0.834], [0.022, 0.872, 1],
    ...ball(0.895, 0.032, 0.022),
  ]);
  const c = Math.cos(SLIT.angle), s = Math.sin(SLIT.angle);
  const cut = (x, y) => {
    const u = x - SLIT.x, v = y - SLIT.y;
    return u * c + v * s > 0 && Math.abs(v * c - u * s) < SLIT.half;
  };
  return { mesh, height: 0.927, radius: 0.206, skip: cut };
}

function queen() {
  const mesh = new Mesh();
  lathe(mesh, [
    ...plinth(0.234),
    [0.191, 0.108], [0.141, 0.17], [0.1, 0.27], [0.077, 0.42], [0.072, 0.56, 1],
    [0.139, 0.577], [0.147, 0.591], [0.134, 0.606, 1], [0.083, 0.616, 1],
    [0.081, 0.632, 1], [0.106, 0.641], [0.109, 0.652], [0.098, 0.663, 1], [0.07, 0.672, 1],
    [0.081, 0.74], [0.109, 0.83], [0.15, 0.898, 1],
    [0.128, 0.9, 1], [0.117, 0.944], [0.083, 0.98], [0.024, 0.998, 1],
    ...ball(1.022, 0.034, 0.024),
  ]);
  coronet(mesh);
  return { mesh, height: 1.056, radius: 0.234 };
}

function king() {
  const mesh = new Mesh();
  lathe(mesh, [
    ...plinth(0.246),
    [0.202, 0.11], [0.149, 0.175], [0.107, 0.28], [0.085, 0.43], [0.08, 0.58, 1],
    [0.15, 0.598], [0.158, 0.613], [0.145, 0.629, 1], [0.09, 0.639, 1],
    [0.088, 0.656, 1], [0.115, 0.665], [0.119, 0.677], [0.107, 0.689, 1], [0.075, 0.699, 1],
    [0.087, 0.77], [0.115, 0.855], [0.138, 0.918], [0.143, 0.94, 1], [0.13, 0.952, 1],
    [0.12, 0.955, 1], [0.1, 0.982], [0.058, 1.001], [0, 1.009, 1],
  ]);
  const y = 1.088;
  sculpt(mesh, {
    outline: [
      [-0.026, 0.994, 1], [0.026, 0.994, 1], [0.0145, y - 0.0145, 1],
      [0.066, y - 0.028, 1], [0.066, y + 0.028, 1], [0.0145, y + 0.0145, 1],
      [0.028, y + 0.066, 1], [-0.028, y + 0.066, 1], [-0.0145, y + 0.0145, 1],
      [-0.066, y + 0.028, 1], [-0.066, y - 0.028, 1], [-0.0145, y - 0.0145, 1],
    ],
    step: 0.0045,
    thickest: 0.019,
    round: 0.011,
    half: () => 0.019,
  });
  return { mesh, height: 1.153, radius: 0.246 };
}

function knight() {
  const mesh = new Mesh();
  lathe(mesh, [
    ...plinth(0.212),
    [0.174, 0.092], [0.163, 0.112, 1],
    [0.173, 0.12], [0.177, 0.131], [0.171, 0.143, 1], [0, 0.15, 1],
  ]);

  const mane = [
    [-0.008, 0.752, 1], [-0.05, 0.742], [-0.104, 0.695], [-0.146, 0.615], [-0.168, 0.515],
    [-0.171, 0.405], [-0.164, 0.295], [-0.157, 0.2], [-0.152, 0.05, 1],
  ];
  const outline = closedOutline([
    ...mane,
    // chest and throat
    [0.13, 0.05, 1], [0.148, 0.19], [0.139, 0.27], [0.106, 0.34], [0.063, 0.402], [0.04, 0.452, 1],
    // jaw, chin, lips
    [0.066, 0.474], [0.106, 0.459], [0.148, 0.436], [0.178, 0.43], [0.198, 0.446], [0.195, 0.463, 1],
    [0.219, 0.472], [0.232, 0.503], [0.217, 0.546],
    // bridge of the nose, brow
    [0.171, 0.602], [0.127, 0.656], [0.092, 0.7], [0.069, 0.738, 1],
    // ear
    [0.069, 0.79], [0.038, 0.862, 1], [0.006, 0.8],
  ], 0.012);

  const crestLine = smoothRun(mane, 0.02);
  const crestLength = [0];
  for (let i = 1; i < crestLine.length; i++) {
    crestLength.push(crestLength[i - 1] + Math.hypot(crestLine[i][0] - crestLine[i - 1][0], crestLine[i][1] - crestLine[i - 1][1]));
  }
  const crest = (x, y) => {
    let distance = Infinity, along = 0;
    for (let i = 1; i < crestLine.length; i++) {
      const hit = segmentDistance(x, y, crestLine[i - 1], crestLine[i]);
      if (hit.distance < distance) {
        distance = hit.distance;
        along = mix(crestLength[i - 1], crestLength[i], hit.t);
      }
    }
    return { distance, along };
  };

  const half = (x, y) => {
    const neck = mix(0.142, 0.08, smoothstep(0.12, 0.5, y));
    // 0 at the poll, 1 at the lips
    const forward = ((x - 0.03) * 0.66 - (y - 0.7) * 0.75) / 0.28;
    const head = smoothstep(0.39, 0.45, y) * smoothstep(-0.02, 0.1, x);
    let t = mix(neck, 0.05, smoothstep(0.2, 1, forward) * head);

    t += 0.015 * bump(Math.hypot(x - 0.062, y - 0.55), 0.048); // cheek
    const eye = Math.hypot(x - EYE.x, y - EYE.y);
    t += 0.016 * bump(eye, 0.012) - 0.012 * bump(eye - 0.024, 0.009);
    t -= 0.016 * bump(Math.hypot(x - 0.208, y - 0.502), 0.01); // nostril
    const mouth = segmentDistance(x, y, [0.2, 0.463], [0.148, 0.487]).distance;
    t -= 0.012 * bump(mouth, 0.007);

    const { distance, along } = crest(x, y);
    const locks = 0.009 * Math.sin(along * 88 - distance * 70);
    const hair = smoothstep(0.056, 0.04, distance) * smoothstep(0.16, 0.27, y);
    return mix(t, t * 0.66 + locks, hair);
  };

  sculpt(mesh, {
    outline,
    step: 0.0085,
    thickest: 0.146,
    round: 0.092,
    half,
    // parts the two ears
    gap: (y) => mix(-0.06, 0.012, smoothstep(0.7, 0.755, y)) + Math.max(0, y - 0.755) * 0.1,
  });
  return { mesh, height: 0.855, radius: 0.212 };
}

/** Points spread evenly over a mesh: position, normal, two random numbers each. */
function sprinkle({ mesh, skip }, count, seed) {
  const { position, normal, index } = mesh;
  const random = randomSource(seed);
  const reach = new Float64Array(index.length / 3);
  let total = 0;
  for (let t = 0; t < reach.length; t++) {
    const [a, b, c] = [index[3 * t] * 3, index[3 * t + 1] * 3, index[3 * t + 2] * 3];
    const ux = position[b] - position[a], uy = position[b + 1] - position[a + 1], uz = position[b + 2] - position[a + 2];
    const vx = position[c] - position[a], vy = position[c + 1] - position[a + 1], vz = position[c + 2] - position[a + 2];
    // nobody sees the underside
    if (normal[a + 1] > -0.95) total += Math.hypot(uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
    reach[t] = total;
  }
  const out = new Float32Array(count * 8);
  for (let made = 0; made < count;) {
    const target = random() * total;
    let low = 0, high = reach.length - 1;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (reach[middle] > target) high = middle;
      else low = middle + 1;
    }
    let u = random(), v = random();
    if (u + v > 1) {
      u = 1 - u;
      v = 1 - v;
    }
    const corners = [index[3 * low] * 3, index[3 * low + 1] * 3, index[3 * low + 2] * 3];
    const weights = [1 - u - v, u, v];
    const at = made * 8;
    for (let n = 0; n < 3; n++) {
      out[at + n] = corners.reduce((sum, c, i) => sum + position[c + n] * weights[i], 0);
      out[at + 3 + n] = corners.reduce((sum, c, i) => sum + normal[c + n] * weights[i], 0);
    }
    if (skip?.(out[at], out[at + 1])) continue;
    out[at + 6] = random();
    out[at + 7] = random();
    made++;
  }
  // From the base upwards, not too strictly: in this order they settle.
  const rows = Array.from({ length: count }, (_, i) => out.subarray(8 * i, 8 * i + 8));
  const key = (row) => row[1] + 0.16 * row[7];
  rows.sort((a, b) => key(a) - key(b));
  const sorted = new Float32Array(out.length);
  rows.forEach((row, i) => sorted.set(row, 8 * i));
  return sorted;
}

let made = null; // the board and the small boards of the training scene share them

/**
 * All six, by type (pawn 0 ... king 5): `vertices` is position and normal,
 * `points` is position, normal and two random numbers, roughly from the base up.
 */
export function makePieces() {
  return (made ??= buildPieces());
}

function buildPieces() {
  const shapes = [pawn(), knight(), bishop(), rook(), queen(), king()];
  const pointCounts = [620, 1150, 860, 860, 1150, 1200];
  return shapes.map((shape, type) => {
    const { position, normal, index } = shape.mesh;
    const count = position.length / 3;
    const vertices = new Float32Array(count * 6);
    for (let i = 0; i < count; i++) {
      for (let n = 0; n < 3; n++) {
        vertices[6 * i + n] = position[3 * i + n];
        vertices[6 * i + 3 + n] = normal[3 * i + n];
      }
    }
    return {
      vertices,
      indices: new Uint32Array(index),
      points: sprinkle(shape, pointCounts[type], 7001 + type * 131),
      height: shape.height,
      radius: shape.radius,
    };
  });
}
