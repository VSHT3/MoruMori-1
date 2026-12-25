// Cameras: the lens, the director who moves it on the page, and splines for the film.
//
// Angles: azimuth 0 looks from +z (White's side of the board, the signal running to
// the right), negative azimuth stands on the board's side. Elevation is above the floor.

import { OPENING } from './opening.js';
import { BOARD, LOBE, RING1, RING2, SCORE, halfOf, inHalf, squarePosition } from './scene.js';

const NEAR = 0.05;
const FAR = 4000; // the scene Training looks at all its games from so far away
const WIDE = 16 / 9;
const DEG = Math.PI / 180;

export const add = (a, b, k = 1) => [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]];
export const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a, b) => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];
export const length = (a) => Math.hypot(a[0], a[1], a[2]);
export const normalize = (a) => {
  const k = 1 / length(a);
  return [a[0] * k, a[1] * k, a[2] * k];
};

const clamp = (x, lo, hi) => Math.min(hi, Math.max(lo, x));

/** 0..1 to 0..1 with zero speed and zero acceleration at both ends. */
export function quintic(x) {
  const u = clamp(x, 0, 1);
  return u * u * u * (u * (6 * u - 15) + 10);
}

/** How many times further away a scene framed for 16:9 must be watched from. `wide` 0..1 is how much it matters. */
export const stepBack = (aspect, wide = 1) => 1 + wide * (Math.max(1, WIDE / aspect) - 1);

export class Camera {
  // The matrices are kept and overwritten by the next call.
  #view = new Float32Array(16);
  #proj = new Float32Array(16);
  #viewProj = new Float32Array(16);
  #result = { view: this.#view, proj: this.#proj, viewProj: this.#viewProj };

  constructor({
    eye = [0, 0, 10],
    target = [0, 0, 0],
    up = [0, 1, 0],
    fov = 40,
    aperture = 0,
    focusDistance = length(sub(target, eye)),
  } = {}) {
    this.eye = eye;
    this.target = target;
    this.up = up;
    this.fov = fov;
    this.aperture = aperture; // radius of the lens in scene units
    this.focusDistance = focusDistance;
    this.aspect = WIDE; // the one last asked for
  }

  /** Unit vectors { right, up, forward } of the picture. */
  axes() {
    const forward = normalize(sub(this.target, this.eye));
    const right = normalize(cross(forward, this.up));
    return { right, up: cross(right, forward), forward };
  }

  matrices(aspect) {
    this.aspect = aspect;
    const { right: r, up: u, forward: f } = this.axes();
    const e = this.eye;
    const view = this.#view;
    view[0] = r[0];
    view[1] = u[0];
    view[2] = -f[0];
    view[3] = 0;
    view[4] = r[1];
    view[5] = u[1];
    view[6] = -f[1];
    view[7] = 0;
    view[8] = r[2];
    view[9] = u[2];
    view[10] = -f[2];
    view[11] = 0;
    view[12] = -dot(r, e);
    view[13] = -dot(u, e);
    view[14] = dot(f, e);
    view[15] = 1;

    const proj = this.#proj;
    const sy = 1 / Math.tan((this.fov * DEG) / 2);
    const sx = sy / aspect;
    const a = (FAR + NEAR) / (NEAR - FAR);
    const b = (2 * FAR * NEAR) / (NEAR - FAR);
    proj.fill(0);
    proj[0] = sx;
    proj[5] = sy;
    proj[10] = a;
    proj[11] = -1;
    proj[14] = b;

    const vp = this.#viewProj;
    for (let c = 0; c < 16; c += 4) {
      vp[c] = sx * view[c];
      vp[c + 1] = sy * view[c + 1];
      vp[c + 2] = a * view[c + 2] + b * view[c + 3];
      vp[c + 3] = -view[c + 2];
    }
    return this.#result;
  }

  /** The line of sight through a point of the picture, each coordinate -1..1, y up. */
  ray(ndcX, ndcY, aspect) {
    const { right, up, forward } = this.axes();
    const t = Math.tan((this.fov * DEG) / 2);
    return {
      origin: [...this.eye],
      direction: normalize(add(add(forward, right, ndcX * t * aspect), up, ndcY * t)),
    };
  }
}

const direction = (azimuth, elevation) => [
  Math.sin(azimuth) * Math.cos(elevation),
  Math.sin(elevation),
  Math.cos(azimuth) * Math.cos(elevation),
];

/** A framing from a target, angles in degrees and a distance. */
const framing = (target, azimuth, elevation, distance, fov, aperture, wide) => ({
  eye: add(target, direction(azimuth * DEG, elevation * DEG), distance),
  target,
  fov,
  aperture,
  wide,
});

// The outline of the scene, to frame it by: the board with its pieces, the halves, the rings, the score's glow.
const around = (n, place) => Array.from({ length: n }, (_, i) => place((2 * Math.PI * i) / n));
export const HALVES = [1, -1].flatMap((side) =>
  LOBE.radius.flatMap((r, k) =>
    [r, -r].map((offset) => inHalf(side, ...[0, 0, 0].with(k, offset))),
  ),
);
export const RINGS = [RING1, RING2].flatMap(({ x, radius }) =>
  around(8, (a) => [x, SCORE[1] + 1.12 * radius * Math.sin(a), 1.12 * radius * Math.cos(a)]),
);
export const SUN = [0, 1, 2].flatMap((k) => [1, -1].map((way) => SCORE.with(k, SCORE[k] + 0.5 * way)));
export const TABLE = [0, 1].flatMap((up) =>
  [-1, 1].flatMap((x) =>
    [-1, 1].map((z) =>
      add(BOARD.centre, [x * (4.5 - 0.8 * up), 1.5 * up, z * (4.5 - 0.8 * up)], BOARD.square),
    ),
  ),
);
export const NETWORK = [...HALVES, ...RINGS, ...SUN];
const SCENE = [...TABLE, ...NETWORK];

/** The largest of all values, rounded off where two of them meet, so that a moving camera never jerks. */
function softMost(points, value) {
  const soft = 0.12;
  let most = -Infinity;
  for (const p of points) most = Math.max(most, value(p));
  let sum = 0;
  for (const p of points) sum += Math.exp((value(p) - most) / soft);
  return most + soft * Math.log(sum);
}

/**
 * The closest framing from a direction (degrees) that keeps all `points` inside
 * a 16:9 picture. `room` is what stays free at its left, top, right and bottom, 0..1.
 */
export function fit(
  { azimuth, elevation, fov = 52, aperture = 0.01, wide = 1 },
  { points = SCENE, room = [0.012, 0.08, 0.012, 0.15] } = {},
) {
  const back = direction(azimuth * DEG, elevation * DEG);
  const right = normalize(cross([0, 1, 0], back));
  const up = cross(back, right);
  const tall = Math.tan((fov * DEG) / 2);
  const [left, top, end, bottom] = room.map((r, i) => (1 - 2 * r) * tall * (i % 2 ? 1 : WIDE));
  // Every point must lie between two slanted planes through the eye, for each
  // axis of the picture. `d` is how far back the eye has to be for that.
  const side = (axis, low, high) => {
    const above = softMost(points, (p) => dot(p, axis) + high * dot(p, back));
    const below = softMost(points, (p) => -dot(p, axis) + low * dot(p, back));
    return { above, below, low, high, d: (above + below) / (low + high) };
  };
  const x = side(right, left, end);
  const y = side(up, bottom, top);
  const d = Math.max(x.d, y.d) + 0.12 * Math.log1p(Math.exp(-Math.abs(x.d - y.d) / 0.12));
  const middle = (s) => (s.above - s.high * d - s.below + s.low * d) / 2;
  const eye = add(add(add([0, 0, 0], right, middle(x)), up, middle(y)), back, d);
  // Sharp at the halves.
  return { eye, target: add(eye, back, dot(LOBE.middle, back) - d), fov, aperture, wide };
}

export const SHOTS = {
  whole: fit({ azimuth: -4, elevation: 13 }),
  board: framing(add(BOARD.centre, [0, 0.2, 0]), -18, 34, 7.2, 36, 0.015, 1),
  brain: fit({ azimuth: -52, elevation: 12, wide: 0.8 }, { points: HALVES }),
  score: framing(add(SCORE, [-1.8, 0, 0]), 38, 10, 10, 36, 0.02, 0.8),
  // White's half is seen from the front, Black's from above White's.
  star: (position) =>
    halfOf(position[1], position[2]) > 0
      ? framing([...position], -15, 16, 3.7, 36, 0.02, 0.4)
      : framing([...position], -30, 53, 4.9, 36, 0.02, 0.4),
};

// A pose is a list of numbers, so that easing and gliding are the same few lines for all of them.
const [AZIMUTH, ELEVATION, LOG_DISTANCE, FOV, APERTURE, WIDTH] = [3, 4, 5, 6, 7, 8]; // after the target

function poseOf({ eye, target, fov, aperture = 0, wide = 1 }) {
  const d = sub(eye, target);
  const distance = length(d);
  return [
    ...target,
    Math.atan2(d[0], d[2]),
    Math.asin(d[1] / distance),
    Math.log(distance),
    fov,
    aperture,
    wide,
  ];
}

const eyeOf = (pose, away = 1) =>
  add(pose, direction(pose[AZIMUTH], pose[ELEVATION]), Math.exp(pose[LOG_DISTANCE]) * away);

const wave = (time, period, shift) => Math.sin((2 * Math.PI * time) / period + shift);

/** The endless orbit: only long, slow movements, whose periods share no common multiple within days. */
function driftPose(time) {
  // From in front of White's half: from behind the board, the board would be the biggest thing.
  const turn = Math.sin(1.2 * wave(time, 131, -2.6)) + 0.25 * wave(time, 83.3, -3.9);
  const pose = poseOf(
    fit({
      azimuth: -1 + 12 * turn + 5 * wave(time, 356.6, 0) ** 5,
      elevation: 13 + 2.2 * wave(time, 109, 2.6) + 0.8 * wave(time, 67.7, 4),
    }),
  );
  pose[LOG_DISTANCE] += 0.02 + 0.02 * wave(time, 97, 2);
  return pose;
}

/** A held framing still moves a little, too slowly to be called motion. */
function heldPose(pose, time) {
  const p = [...pose];
  p[AZIMUTH] += DEG * 1.5 * wave(time, 71, 0);
  p[ELEVATION] += DEG * 0.5 * wave(time, 53, 1);
  return p;
}

const openingPath = () => {
  const centre = (x, y, z) => add(BOARD.centre, [x, y, z]);
  const king = (x, y, z) => add(squarePosition(4), [x, y, z]);
  const lens = { fov: 50, aperture: 0.01, wide: 0.4 };
  const near = { ...lens, fov: 45, aperture: 0.02 };
  return path([
    // A point, a line through the whole picture, the grid.
    { time: 0, eye: centre(0, 0.5, 2.0), target: centre(0, 0.04, 0), ...near },
    { time: OPENING.line[0], eye: centre(0, 0.55, 2.1), target: centre(0, 0.04, 0), ...near },
    { time: OPENING.line[1], eye: centre(-0.1, 0.9, 2.7), target: centre(0, 0, 0), ...near },
    { time: OPENING.grid[1], eye: centre(-1.0, 3.5, 4.9), target: centre(0, 0, 0), ...lens },
    { time: OPENING.speck - 0.2, eye: centre(-1.05, 3.5, 4.95), target: centre(0, 0, 0.05), ...lens },
    // One speck, one piece, the others.
    { time: 15.8, eye: king(-1.1, 0.95, 2.1), target: king(0, 0.52, 0), ...near },
    { time: OPENING.first[1], eye: king(-0.7, 0.9, 2.2), target: king(0, 0.5, 0), ...near },
    { time: 23.0, eye: centre(-0.6, 1.9, 5.5), target: centre(0.2, 0.25, 0.5), ...lens },
    { time: OPENING.pieces[1], eye: centre(1.0, 2.0, 7.0), target: centre(1.2, 0.6, 0.4), ...lens },
    { time: OPENING.threads[0] - 0.3, eye: centre(1.05, 2.0, 7.05), target: centre(1.25, 0.62, 0.4), ...lens },
    // Out of the queen at the lower left rises the first thread. Until the tenth has
    // landed, the pieces they leave and the stars they reach are in one picture.
    { time: 32.0, eye: centre(4.4, 2.9, 10.0), target: centre(5.0, 1.9, 2.0), ...lens },
    { time: 34.8, eye: centre(5.2, 3.4, 11.0), target: centre(5.5, 2.5, 1.6), ...lens },
    // Back, ever faster, until everything is in the picture.
    { time: 37.4, eye: centre(5.6, 3.8, 11.7), target: centre(6.1, 2.6, 1.2), ...lens },
    { time: 40.0, eye: centre(6.2, 4.6, 12.8), target: centre(7.0, 2.7, 0.7), ...lens },
    { time: 42.4, eye: centre(6.8, 5.4, 14.0), target: centre(7.9, 2.7, 0.3), ...lens },
    { time: 44.8, eye: centre(7.1, 5.8, 14.7), target: centre(8.3, 2.7, 0.1), ...lens },
  ]);
};
let openingFlight = null;

/** The camera `seconds` into the opening, which comes to its end in the drift at `time`. */
function openingPose(seconds, time) {
  if (seconds >= OPENING.end) return driftPose(time);
  openingFlight ??= openingPath();
  const arrival = quintic((seconds - 41) / (OPENING.end - 41));
  return mixPose(poseOf(openingFlight(seconds)), driftPose(time), arrival, 0);
}

const GLIDE = 6; // per second: how fast a pushed camera comes to rest
const IDLE = 12; // seconds without input until the camera moves on by itself
const RETURN = 7; // seconds that takes
const TURN = 0.005; // radians per pixel
const ZOOM = 0.0012; // of the distance per pixel of wheel

/** Comes to rest at `goal`: a push of speed v from `start` has its goal v / GLIDE further on. */
class Glide {
  constructor(start, goal, time) {
    this.start = start;
    this.goal = goal;
    this.time = time;
  }
  at(time) {
    const left = Math.exp(-GLIDE * (time - this.time));
    return this.goal.map((g, i) => g + (this.start[i] - g) * left);
  }
}

// The room both halves need, with some air around them.
const CLOUD = {
  centre: LOBE.middle,
  radius: [LOBE.radius[0] + 0.5, ...[0, 0].fill(LOBE.apart + LOBE.radius[2] + 0.6)],
};
const outside = (eye) =>
  Math.hypot(...eye.map((x, k) => (x - CLOUD.centre[k]) / CLOUD.radius[k]));

function mixPose(from, to, s, bulge) {
  const p = from.map((x, i) => x + (to[i] - x) * s);
  p[LOG_DISTANCE] += bulge * 16 * s * s * (1 - s) * (1 - s);
  return p;
}

/** How far the way between two poses must swing out so that it stays clear of the stars. */
function bulgeFor(from, to) {
  const room = 0.9 * Math.min(1, outside(eyeOf(from)), outside(eyeOf(to)));
  let bulge = 0;
  const clear = () => {
    for (let i = 3; i < 14; i++) {
      if (outside(eyeOf(mixPose(from, to, i / 16, bulge))) < room) return false;
    }
    return true;
  };
  while (bulge < 0.8 && !clear()) bulge += 0.1;
  return bulge;
}

export class Director {
  #camera = new Camera();
  #time = 0;
  #source = driftPose; // time -> pose, where the camera is or is going
  #rest = driftPose; // what it goes back to after the user let go
  #move = null; // { from: Glide, start, seconds, bulge }
  #glide = null; // the user's hand, in free mode
  #lastInput = 0;

  constructor() {
    this.mode = 'drift';
    this.nearest = 1.6; // so close and so far the visitor can go
    this.farthest = 60;
    this.still = false; // for people who asked for less motion: no drifting, no breathing, no way back by itself
  }

  /** Width / height of the picture, for stepping back when it is narrow. */
  get aspect() {
    return this.#camera.aspect;
  }
  set aspect(value) {
    this.#camera.aspect = value;
  }

  /** Lets the camera wander again, from wherever it is. */
  drift(time = this.#time, seconds = RETURN) {
    this.#rest = driftPose;
    this.#go(driftPose, time, seconds);
  }

  /**
   * The camera `seconds` into the opening. `start` is the director's time at which
   * the opening began. Afterwards the drift goes on by itself from the same place;
   * drift() and shot() lead out of it at any moment.
   */
  opening(seconds, start = 0) {
    this.#source = (time) => openingPose(time - start, time);
    this.#rest = driftPose;
    this.#move = null;
    this.#glide = null;
    this.mode = 'drift';
    return this.update(start + seconds);
  }

  /**
   * Eases to a framing: a name from SHOTS or a framing itself, such as SHOTS.star(position).
   * The camera stays there until told otherwise.
   */
  shot(name, { time = this.#time, seconds = 3, position } = {}) {
    let to = typeof name === 'string' ? SHOTS[name] : name;
    if (typeof to === 'function') to = to(position);
    if (!to) throw new Error(`There is no camera framing called "${name}".`);
    const pose = poseOf(to);
    const held = (t) => (this.still ? pose : heldPose(pose, t));
    const named = Object.values(SHOTS).includes(to);
    this.#rest = named ? driftPose : held;
    this.#go(held, time, seconds);
  }

  /** A drag by the user, in pixels. */
  orbit(dx, dy) {
    const { goal } = this.#hand();
    goal[AZIMUTH] -= dx * TURN;
    goal[ELEVATION] = clamp(goal[ELEVATION] + dy * TURN, -4 * DEG, 84 * DEG);
  }

  /** A turn of the wheel, in pixels; positive goes away. */
  zoom(d) {
    const { goal } = this.#hand();
    goal[LOG_DISTANCE] = clamp(goal[LOG_DISTANCE] + d * ZOOM, Math.log(this.nearest), Math.log(this.farthest));
  }

  update(time) {
    if (this.mode === 'free' && !this.still && time - this.#lastInput > IDLE) {
      this.#go(this.#rest, this.#lastInput + IDLE, RETURN);
    }
    this.#time = time;
    if (this.#move && time >= this.#move.start + this.#move.seconds) this.#move = null;
    const pose = this.#pose(time);
    const camera = this.#camera;
    const eye = eyeOf(pose, stepBack(camera.aspect, pose[WIDTH]));
    for (let k = 0; k < 3; k++) {
      camera.eye[k] = eye[k];
      camera.target[k] = pose[k];
    }
    camera.fov = pose[FOV];
    camera.aperture = pose[APERTURE];
    camera.focusDistance = length(sub(camera.target, camera.eye));
    return camera;
  }

  #pose(time) {
    if (this.#glide) return this.#glide.at(time);
    const to = this.#source(this.still && this.#source === driftPose ? 0 : time);
    if (!this.#move) return to;
    const { from, start, seconds, bulge } = this.#move;
    return mixPose(from.at(time), to, quintic((time - start) / seconds), bulge);
  }

  /** The present motion, left to run out by itself. */
  #coast(time) {
    const step = 1e-3;
    const now = this.#pose(time);
    const before = this.#pose(time - step);
    return new Glide(now, now.map((x, i) => x + (x - before[i]) / step / GLIDE), time);
  }

  #go(source, time, seconds) {
    const from = this.#coast(time);
    this.#source = source;
    this.#glide = null;
    this.mode = 'drift';
    if (!(seconds > 0)) {
      this.#move = null;
      return;
    }
    const to = this.#source(this.still && source === driftPose ? 0 : time + seconds);
    const turns = 2 * Math.PI * Math.round((to[AZIMUTH] - from.goal[AZIMUTH]) / (2 * Math.PI));
    from.start[AZIMUTH] += turns;
    from.goal[AZIMUTH] += turns;
    this.#move = { from, start: time, seconds, bulge: bulgeFor(from.goal, to) };
  }

  #hand() {
    const time = this.#time;
    this.#lastInput = time;
    this.#glide = this.#glide
      ? new Glide(this.#glide.at(time), this.#glide.goal, time)
      : this.#coast(time);
    this.#move = null;
    this.mode = 'free';
    return this.#glide;
  }
}

/**
 * A smooth flight through keys [{ time, eye, target, fov, aperture, wide }].
 * Speed and acceleration are continuous; the flight starts and ends at rest.
 * Returns time -> Camera, which also carries the interpolated `wide`.
 */
export function path(keys) {
  const width = 9;
  const n = keys.length;
  const times = keys.map((k) => k.time);
  const values = keys.map(({ eye, target, fov = 40, aperture = 0, wide = 1 }) => [
    ...eye,
    ...target,
    fov,
    aperture,
    wide,
  ]);
  const speeds = values.map(() => Array(width).fill(0));
  const bends = values.map(() => Array(width).fill(0));
  for (let i = 1; i < n - 1; i++) {
    const h0 = times[i] - times[i - 1];
    const h1 = times[i + 1] - times[i];
    for (let c = 0; c < width; c++) {
      const s0 = (values[i][c] - values[i - 1][c]) / h0;
      const s1 = (values[i + 1][c] - values[i][c]) / h1;
      // Speed and bend of the parabola through three keys, held back where a
      // fast stretch meets a slow one, so that nothing overshoots.
      const speed = (h1 * s0 + h0 * s1) / (h0 + h1);
      const most = 2.2 * Math.min(Math.abs(s0), Math.abs(s1));
      const hold = Math.abs(speed) > most ? most / Math.abs(speed) : 1;
      speeds[i][c] = speed * hold;
      bends[i][c] = ((2 * (s1 - s0)) / (h0 + h1)) * hold;
    }
  }

  return (time) => {
    let v = values[0];
    if (n > 1) {
      const t = clamp(time, times[0], times[n - 1]);
      let i = 0;
      while (i < n - 2 && t >= times[i + 1]) i++;
      const h = times[i + 1] - times[i];
      const u = (t - times[i]) / h;
      v = values[i].map((p, c) => {
        const d = values[i + 1][c] - p;
        const v0 = h * speeds[i][c];
        const v1 = h * speeds[i + 1][c];
        const a0 = h * h * bends[i][c];
        const a1 = h * h * bends[i + 1][c];
        const c3 = 10 * d - 6 * v0 - 4 * v1 - 1.5 * a0 + 0.5 * a1;
        const c4 = -15 * d + 8 * v0 + 7 * v1 + 1.5 * a0 - a1;
        const c5 = 6 * d - 3 * v0 - 3 * v1 - 0.5 * a0 + 0.5 * a1;
        return p + u * (v0 + u * (a0 / 2 + u * (c3 + u * (c4 + u * c5))));
      });
    }
    const camera = new Camera({
      eye: v.slice(0, 3),
      target: v.slice(3, 6),
      fov: v[6],
      aperture: Math.max(0, v[7]),
    });
    camera.wide = clamp(v[8], 0, 1);
    return camera;
  };
}
