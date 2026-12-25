// The way from the page's board to the field of games: closer until its squares
// fill the picture, straight up until there are others beside it, and in the
// same movement the look rises to the horizon of an endless plane of boards.
// While they leave as points, the camera climbs high above them. All of it is
// worked out in widths of a board, with the first one at the origin: x from its
// a-file to its h-file, y up, z from White to Black. A grid says where in the
// scene that is. There are two: at first the page's own board, later the plane
// of the field. The change between them is a similarity and cannot be seen.

import { add, cross, dot, normalize, sub } from '../camera.js';
import { BOARD } from '../scene.js';

const DEG = Math.PI / 180;

export const ASCENT = {
  fills: 0.85, // so much of the first board is in the picture when the camera is nearest, on its longer side
  beside: 2.1, // from here one sees that there is another beside it
  plain: { height: 2.7, back: 3.4, pitch: 13 }, // where one sees them all: near ones with their pieces, and the horizon; degrees
  drift: { back: 0.07, up: 0.014 }, // a second, so that it never quite stands still
  highest: 100, // the end of the way
  lens: [26, 46], // long at first: straight from above the pieces must not lean over each other
  size: 0.12, // of a board in the field: so all games side by side are about as wide as that
  // How the first board is watched, before the camera is over it.
  watch: { elevation: 34, distance: 2.9 },
};

const mix = (a, b, k) => a + (b - a) * k;

/** { origin, right, normal, towards, size }: the plane of boards around that of the page. */
export const PAGE_GRID = { origin: BOARD.centre, right: [1, 0, 0], normal: [0, 1, 0], towards: [0, 0, -1], size: 8 * BOARD.square };

/** The same plane in the field; `foot` is where the first board stands, the clearing lies ahead. */
export function gridInField(foot, middle, normal) {
  const ahead = sub(middle, foot);
  const towards = normalize(add(ahead, normal, -dot(ahead, normal)));
  return { origin: foot, right: cross(towards, normal), normal, towards, size: ASCENT.size };
}

const turned = ({ right, normal, towards }, [x, y, z]) => right.map((r, i) => r * x + normal[i] * y + towards[i] * z);

/** A pose of the camera in the scene, from one in widths of a board. */
export function inScene(grid, { eye, pitch, yaw, distance, fov }) {
  const [sp, cp, sy, cy] = [Math.sin(pitch), Math.cos(pitch), Math.sin(yaw), Math.cos(yaw)];
  const sight = turned(grid, [sy * cp, -sp, cy * cp]);
  const at = add(grid.origin, turned(grid, eye), grid.size);
  return { eye: at, target: add(at, sight, distance * grid.size), up: turned(grid, [sy * sp, cp, cy * sp]), fov, aperture: 0 };
}

/** The other way round: a camera of the scene in widths of a board. Its horizon has to be level in the grid. */
export function inGrid({ origin, right, normal, towards, size }, { eye, target, fov }) {
  const local = (v) => [dot(v, right), dot(v, normal), dot(v, towards)];
  const sight = local(sub(target, eye));
  const distance = Math.hypot(...sight);
  return { eye: local(sub(eye, origin)).map((x) => x / size), pitch: -Math.asin(sight[1] / distance), yaw: Math.atan2(sight[0], sight[2]), distance: distance / size, fov };
}

/** From one to another around what is looked at; the distance by the same factor in the same time. */
function around(a, b, k) {
  const target = ({ eye, pitch, yaw, distance: d }) => [eye[0] + d * Math.sin(yaw) * Math.cos(pitch), eye[1] - d * Math.sin(pitch), eye[2] + d * Math.cos(yaw) * Math.cos(pitch)];
  const [from, to] = [target(a), target(b)];
  const pose = { pitch: mix(a.pitch, b.pitch, k), yaw: mix(a.yaw, b.yaw, k), distance: a.distance * (b.distance / a.distance) ** k, fov: mix(a.fov, b.fov, k) };
  const d = pose.distance;
  const at = from.map((x, i) => mix(x, to[i], k));
  pose.eye = [at[0] - d * Math.sin(pose.yaw) * Math.cos(pose.pitch), at[1] + d * Math.sin(pose.pitch), at[2] - d * Math.cos(pose.yaw) * Math.cos(pose.pitch)];
  return pose;
}

const lookingAtFirst = (pitch, distance, fov) => ({ eye: [0, distance * Math.sin(pitch), -distance * Math.cos(pitch)], pitch, yaw: 0, distance, fov });

/**
 * The camera on its way, in widths of a board. `from` is where it sets out;
 * each part is 0..1: `near` to the first board, `over` it and down,
 * `reveal` of its neighbours, `up` and `tilt`
 * to the horizon, `climb`
 * towards a place `ahead` on the plane. `aspect` of the picture; `spot`, x and z,
 * is what it is nearest to.
 */
export function ascent(from, { near, over, reveal, up, tilt, climb, drift = 0 }, ahead, aspect, spot) {
  const { fills, beside, plain, highest: high, lens, watch } = ASCENT;
  const low = fills / (2 * Math.tan((lens[0] / 2) * DEG) * Math.max(1, aspect));
  const watching = lookingAtFirst(watch.elevation * DEG, watch.distance / Math.min(1, aspect / 1.2), lens[0]);
  if (reveal <= 0) return around(around(from, watching, near), { ...lookingAtFirst(90 * DEG, low, lens[0]), eye: [spot[0], low, spot[1]] }, over);
  const height = low * (beside / low) ** reveal * (plain.height / beside) ** up * (high / plain.height) ** climb * (1 + ASCENT.drift.up * drift * (1 - climb));
  const pitch = mix(mix(90, plain.pitch, tilt) * DEG, Math.atan2(high, ahead), climb);
  return { eye: [spot[0] * (1 - up), height, spot[1] * (1 - up) - plain.back * tilt - ASCENT.drift.back * drift], pitch, yaw: 0, distance: height / Math.sin(pitch), fov: mix(...lens, up) };
}

/** The same, turned around what is looked at by the hand of the visitor; it stays above the plane. */
export function swung(pose, yaw, up) {
  if (yaw === 0 && up === 0) return pose;
  const { eye, distance: d } = pose;
  const to = { ...pose, yaw: pose.yaw + yaw, pitch: Math.min(90 * DEG, Math.max(4 * DEG, pose.pitch + up)) };
  const sight = ({ yaw: y, pitch: p }) => [Math.sin(y) * Math.cos(p), -Math.sin(p), Math.cos(y) * Math.cos(p)];
  const [a, b] = [sight(pose), sight(to)];
  to.eye = eye.map((x, i) => x + d * (a[i] - b[i]));
  return to;
}
