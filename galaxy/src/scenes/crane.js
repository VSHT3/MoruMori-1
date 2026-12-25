// The camera from the standing galaxy to the view from above, as one curve: it
// comes near in a wide spiral, which becomes the circling of the figure by
// itself, and rises out of that in the end. A few points far apart in time, and
// a long smoothing over all of them: so place, speed and acceleration have no
// corner anywhere. Nothing in it is in step with what happens in the picture.

import { add, cross, normalize } from '../camera.js';

const DEG = Math.PI / 180;
const STEP = 0.1; // seconds
const SMOOTH = { turn: 4.4, height: 3.6, near: 3.0, look: 2.6 }; // width of each of three means over time
const LATE = 0.7; // seconds the look stays behind
const BREATH = { near: [0.05, 21, 0.4], height: [2.2, 27, 2.1] }; // how much, period, phase

/** Values at even steps from straight lines between [second, value]. */
function drawn(points, from, count) {
  const values = new Float64Array(count);
  for (let i = 0, k = 0; i < count; i++) {
    const s = from + i * STEP;
    while (k < points.length - 2 && s > points[k + 1][0]) k++;
    const [[a, x], [b, y]] = [points[k], points[k + 1]];
    values[i] = x + (y - x) * Math.min(1, Math.max(0, (s - a) / (b - a)));
  }
  return values;
}

/** Three running means, one after the other. */
function smoothed(values, seconds) {
  const half = Math.round(seconds / STEP / 2);
  let now = values;
  for (let pass = 0; pass < 3; pass++) {
    const next = new Float64Array(now.length);
    const at = (i) => now[Math.min(now.length - 1, Math.max(0, i))];
    let sum = 0;
    for (let i = -half; i <= half; i++) sum += at(i);
    for (let i = 0; i < now.length; i++) {
      next[i] = sum / (2 * half + 1);
      sum += at(i + half + 1) - at(i - half);
    }
    now = next;
  }
  return now;
}

/** A function of the second through `values` at even steps, from `from` on: a cubic spline. */
const read = (values, from) => (s) => {
  const x = Math.min(values.length - 2.001, Math.max(1, (s - from) / STEP));
  const i = Math.floor(x);
  const t = x - i;
  return ((1 - t) ** 3 * values[i - 1] + (3 * t ** 3 - 6 * t * t + 4) * values[i] + (-3 * t ** 3 + 3 * t * t + 3 * t + 1) * values[i + 1] + t ** 3 * values[i + 2]) / 6;
};

/** The same smoothing for any other value: `points` [[second, value], ...], each mean `seconds` wide. */
export function eased(points, seconds) {
  const from = points[0][0] - 2 * seconds;
  const count = Math.ceil((points.at(-1)[0] + 2 * seconds - from) / STEP) + 1;
  return read(smoothed(drawn(points, from, count), seconds), from);
}

/**
 * `normal`: upwards, off the plane of the field. `points`: turn (degrees, 0 on
 * the viewer's side, -90 at the left), height (degrees above the plane), lens
 * (degrees), each [[second, value], ...]. `near(s)`: how far away it should be,
 * `look(s)`: where to look, both may be as rough as they like. Returns
 * s -> { eye, target, up, fov }.
 */
export function crane({ normal, from, to, points, near, look }) {
  const count = Math.ceil((to - from) / STEP) + 1;
  const every = (f) => Float64Array.from({ length: count }, (_, i) => f(from + i * STEP));
  const turn = read(smoothed(drawn(points.turn, from, count), SMOOTH.turn), from);
  const height = read(smoothed(drawn(points.height, from, count), SMOOTH.height), from);
  const lens = read(smoothed(drawn(points.lens, from, count), SMOOTH.near), from);
  const distance = read(smoothed(every((s) => Math.log(near(s))), SMOOTH.near), from);
  const place = [0, 1, 2].map((k) => read(smoothed(every((s) => look(s - LATE)[k]), SMOOTH.look), from));

  const front = normalize(add([0, 0, 1], normal, -normal[2]));
  const right = cross(normal, front);
  const breath = ([much, period, phase], s) => much * Math.sin((2 * Math.PI * s) / period + phase);
  return (s) => {
    const at = (value) => value(s);
    const e = at(height);
    const high = Math.min(1, Math.max(0, (e - 25) / 65));
    const level = 1 - high * high * high * (high * (6 * high - 15) + 10); // straight above there is no breathing
    const elevation = (e + level * breath(BREATH.height, s)) * DEG;
    const azimuth = at(turn) * DEG;
    const away = Math.exp(at(distance) + level * breath(BREATH.near, s));
    const target = place.map(at);
    const flat = add(right.map((v) => v * Math.sin(azimuth)), front, Math.cos(azimuth));
    const [c, z] = [Math.cos(elevation), Math.sin(elevation)];
    return {
      eye: add(add(target, flat, away * c), normal, away * z),
      target,
      up: add(normal.map((v) => v * c), flat, -z),
      fov: at(lens),
    };
  };
}
