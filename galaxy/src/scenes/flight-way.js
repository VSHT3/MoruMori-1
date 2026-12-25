// Works out the flights of flight.js: once round the whole, down to the root,
// along the best line through the crown, and out of it sideways, looking back,
// to a view of the whole. Every round is one curve that is smooth in speed and
// in turning. This takes some tenths of a second, so it runs in flight-worker.js.

import { hash } from '../gl/util.js';
import { even } from './flight.js';

const LOOK = {
  // The way beside the best line, in scene units.
  station: 0.22, // from one to the next
  sides: 24, // so many directions around the line,
  radii: [0.27, 0.32, 0.37, 0.43, 0.5, 0.6, 0.75, 0.95, 1.25, 1.6], // and distances from it, to choose from; those beyond `beside` only where a limb is in the way
  beside: 0.34,
  above: 0.75, // radians above the level of the line
  clear: 0.27, // wanted between the lens and any limb,
  point: 0.12, // any node,
  line: 0.26, // and the best line
  limb: 0.002, // lines with this part of all nodes on them count as limbs
  even: 0.5, // over this length the way is evened out
  entry: 1.9, // it begins so far before the root,
  exit: 0.5, // and ends so far past the tip,
  // It follows the line only as far as the crown reaches: until fewer than this part of the usual number of stars are within
  // `within`, but never less than this part of the line.
  crown: { part: 1.0, within: 1.8, least: 0.35 },
  aside: { from: 0.78, by: 1.6 }, // from this part of the way on it leaves the line, by so much in the end, to the side from which the whole is seen next

  // Speeds in scene units a second.
  speed: { enter: 0.36, most: 0.92, leave: 0.68, outside: 2.5, pull: 0.4 }, // pull: how fast it gathers speed from rest
  slow: { by: 0.5, within: 1.5 }, // at the two places worth seeing

  ahead: 3, // so far along the best line it looks, in scene units,
  onwards: 0.3, // and this much along its own way
  level: 0.3, // radians: no steeper up or down
  lens: { fov: 41, seconds: 9 }, // inside, in degrees; the time for the change from and to the wide one of the whole
  calm: { way: 0.6, look: 2, roll: 1.6 }, // seconds over which everything is evened out
  // On the way out it turns back to the whole, past the line and the crown, so long before the end of the way and for so many
  // seconds: the pair that keeps most in the picture. It is full with so many `stars` nearer than `near`; with less, the
  // best line helps a little by its length in it, in heights of the picture (`line`); what is close to its edges does not count (`edge`, of the half picture).
  // Meanwhile it looks up or down to the middle of all that lies within `beside` (radians) of where it looks.
  back: { before: [2, 4.5, 7, 9.5], seconds: [17, 21], stars: 3000, near: 9, line: 0.25, edge: 0.75, beside: 0.5 },
  bank: { by: 0.2, most: 3 * (Math.PI / 180) }, // seconds of turning, radians
  focus: 2.6, // distance of the point it turns about when the visitor takes over inside
  lead: 3, // seconds at the beginning in which it only begins to turn, so that nothing sets off with a jerk
  rest: 4, // seconds, at the end
  // A flight that only goes there ends so far before the tip, and earlier if fewer than this part of the usual number of stars are
  // around it there. It would take so many seconds to the tip, `down` of them to the root.
  only: { short: 1.5, part: 1.15, seconds: 35, down: 10.5 },
  longest: 80, // seconds in motion; on a longer way it goes faster outside
  step: 0.1, // seconds between two samples
  // A round has to keep this distance from everything and turn no faster (radians a second), and the picture has to be so full all the time; else other ones are tried, at most so many, and shorter ones.
  good: { clear: 0.17, turn: 0.22, full: 1.1, tries: 12 },
};

const clamp = (x, low, high) => Math.min(high, Math.max(low, x));
const mix = (a, b, k) => a + (b - a) * k;
const smooth = (x) => {
  const u = clamp(x, 0, 1);
  return u * u * u * (u * (6 * u - 15) + 10);
};
const add = (a, b, k = 1) => [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]];
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const length = (a) => Math.hypot(a[0], a[1], a[2]);
const normalize = (a) => add([0, 0, 0], a, 1 / Math.max(length(a), 1e-9));
const lerp = (a, b, k) => a.map((x, i) => mix(x, b[i], k));
const wrap = (angle) => angle - 2 * Math.PI * Math.round(angle / (2 * Math.PI));

/** Points in a grid, to ask how near the nearest is. */
class Room {
  constructor(points, cell = 0.4) {
    this.points = points;
    this.cell = cell;
    const count = points.length / 3;
    this.low = [Infinity, Infinity, Infinity];
    const high = [-Infinity, -Infinity, -Infinity];
    for (let i = 0; i < points.length; i++) {
      const k = i % 3;
      if (points[i] < this.low[k]) this.low[k] = points[i];
      if (points[i] > high[k]) high[k] = points[i];
    }
    this.size = high.map((x, k) => Math.floor((x - this.low[k]) / cell) + 1);
    const cells = new Uint32Array(count);
    this.start = new Uint32Array(this.size[0] * this.size[1] * this.size[2] + 1);
    for (let i = 0; i < count; i++) {
      const [x, y, z] = [0, 1, 2].map((k) => Math.floor((points[3 * i + k] - this.low[k]) / cell));
      cells[i] = (x * this.size[1] + y) * this.size[2] + z;
      this.start[cells[i] + 1]++;
    }
    for (let c = 1; c < this.start.length; c++) this.start[c] += this.start[c - 1];
    const next = this.start.slice(0, -1);
    this.list = new Uint32Array(count);
    for (let i = 0; i < count; i++) this.list[next[cells[i]]++] = i;
  }

  /** Calls each(index, squared distance) for the points within `radius`. */
  near(p, radius, each) {
    const { points, cell, low, size, start, list } = this;
    const from = low.map((x, k) => Math.max(0, Math.floor((p[k] - radius - x) / cell)));
    const to = low.map((x, k) => Math.min(size[k] - 1, Math.floor((p[k] + radius - x) / cell)));
    const limit = radius * radius;
    for (let x = from[0]; x <= to[0]; x++) {
      for (let y = from[1]; y <= to[1]; y++) {
        const row = (x * size[1] + y) * size[2];
        for (let at = start[row + from[2]] ?? 0; at < start[row + to[2] + 1]; at++) {
          const i = list[at];
          const square = (points[3 * i] - p[0]) ** 2 + (points[3 * i + 1] - p[1]) ** 2 + (points[3 * i + 2] - p[2]) ** 2;
          if (square < limit) each(i, square);
        }
      }
    }
  }

  /** The nearest point within `radius`: { distance, point }, or null. */
  nearest(p, radius) {
    let best = -1;
    let least = Infinity;
    this.near(p, radius, (i, square) => {
      if (square >= least) return;
      least = square;
      best = i;
    });
    return best < 0 ? null : { distance: Math.sqrt(least), point: [...this.points.subarray(3 * best, 3 * best + 3)] };
  }
}

/** Points along a row of places, `step` apart. */
function alongLine(places, step) {
  const points = [places[0]];
  for (let i = 1; i < places.length; i++) {
    const way = length(sub(places[i], places[i - 1]));
    const parts = Math.max(1, Math.ceil(way / step));
    for (let k = 1; k <= parts; k++) points.push(lerp(places[i - 1], places[i], k / parts));
  }
  return points;
}

/** The same row with all steps equal. */
function resample(points, step) {
  const lengths = [0];
  for (let i = 1; i < points.length; i++) lengths.push(lengths[i - 1] + length(sub(points[i], points[i - 1])));
  const whole = lengths.at(-1);
  const count = Math.max(2, Math.round(whole / step));
  let at = 0;
  return Array.from({ length: count + 1 }, (_, i) => {
    const goal = (whole * i) / count;
    while (at < points.length - 2 && lengths[at + 1] < goal) at++;
    return lerp(points[at], points[at + 1], (goal - lengths[at]) / Math.max(lengths[at + 1] - lengths[at], 1e-9));
  });
}

/**
 * What the flights of one tree share: `count`, `parent` and `below` as in
 * search/trace.js, `position` as in search/layout.js, `line` the nodes of the best line.
 */
export class Sky {
  constructor({ count, parent, below, position, line }) {
    const at = (node) => [...position.subarray(3 * node, 3 * node + 3)];
    this.line = Array.from(line, at);

    this.nodes = new Room(position.slice(0, 3 * count));
    const points = [];
    for (let node = 1; node < count; node++) {
      if (below[node] < LOOK.limb * count) continue;
      for (const p of alongLine([at(parent[node]), at(node)], 0.12)) points.push(...p);
    }
    this.limbs = new Room(Float32Array.from(points));
    // One in eight is enough to see where it is crowded.
    this.few = new Room(Float32Array.from({ length: 3 * Math.floor(count / 8) }, (_, i) => position[24 * Math.floor(i / 3) + (i % 3)]), 0.8);
    this.wire = new Room(Float32Array.from(alongLine(this.line, 0.08).flat()));

    const { part, within, least } = LOOK.crown;
    const crowds = resample(this.line, LOOK.station).map((place) => {
      let crowd = 0;
      this.few.near(place, within, () => crowd++);
      return crowd;
    });
    const usual = crowds.reduce((a, b) => a + b, 0) / crowds.length;
    /** So many stations are followed by a flight that only goes there, */
    this.only = Math.min(crowds.findLastIndex((crowd) => crowd >= LOOK.only.part * usual) + 1, crowds.length - Math.round(LOOK.only.short / LOOK.station));
    /** and by the others. */
    this.stations = Math.max(Math.round(least * crowds.length), crowds.findLastIndex((crowd) => crowd >= part * usual) + 1);

    // Two places worth a slower look: where the largest other branch leaves the line, and the fullest one.
    let most = 0;
    this.fork = this.line[0];
    const onLine = new Map(Array.from(line, (node, i) => [node, i]));
    for (let node = 1; node < count; node++) {
      const i = onLine.get(parent[node]);
      if (!i || onLine.has(node) || below[node] <= most) continue;
      most = below[node];
      this.fork = this.line[i];
    }
    let fullest = 0;
    this.fan = this.line[0];
    for (const place of this.line.slice(1)) {
      if (length(sub(place, this.fork)) < 3) continue;
      let crowd = 0;
      this.nodes.near(place, 1.2, () => crowd++);
      if (crowd <= fullest) continue;
      fullest = crowd;
      this.fan = place;
    }
  }

  /**
   * The way beside the best line. At each station one of many places around the
   * line is chosen, so that the way winds around it, is clear of nodes and
   * limbs, and changes little from one station to the next.
   */
  #through(seed, to, mirrored, part) {
    const all = resample(this.line, LOOK.station);
    const raw = all.slice(0, to ? Math.round(part * this.stations) : this.only);
    const first = normalize(sub(raw[Math.min(8, raw.length - 1)], raw[0]));
    // Out of the tree, whichever way the line itself ends.
    const ending = normalize(sub(raw.at(-1), raw.at(-Math.min(12, raw.length))));
    const last = to ? normalize(add(ending, normalize(sub(raw.at(-1), to.target)), 1.5)) : ending;
    const before = Math.round(LOOK.entry / LOOK.station);
    const beyond = to ? Math.round(LOOK.exit / LOOK.station) : 0;
    const whole = [
      ...Array.from({ length: before }, (_, i) => add(raw[0], first, (i - before) * LOOK.station)),
      ...raw,
      ...Array.from({ length: beyond }, (_, i) => add(raw.at(-1), last, (i + 1) * LOOK.station)),
    ];
    const axis = even(whole, LOOK.even / LOOK.station);
    const n = axis.length;
    const { sides, radii, clear, point, beside, above } = LOOK;
    const frames = axis.map((p, i) => {
      const along = normalize(sub(axis[Math.min(n - 1, i + 1)], axis[Math.max(0, i - 1)]));
      const side = normalize(cross(along, [0, 1, 0]));
      return { side, up: cross(side, along) };
    });
    const places = axis.map((p, i) => (a, r) => {
      const angle = (2 * Math.PI * a) / sides;
      return add(add(p, frames[i].side, radii[r] * Math.cos(angle)), frames[i].up, radii[r] * Math.sin(angle));
    });
    // Always a little above the line. At the end it is on the side of the next view of the whole, or `mirrored` on the other,
    // so that turning back it looks across the line; mostly it comes from the opposite side.
    const { from: parting } = LOOK.aside;
    const aside = to ? LOOK.aside.by : 0;
    const late = Math.round(0.85 * (n - 1));
    const right = (to ? dot(sub(to.eye, axis[late]), frames[late].side) > 0 : false) !== mirrored;
    const goal = right ? above : Math.PI - above;
    const begin = hash(seed, 11) < 0.7 ? Math.PI - goal : goal;
    const states = sides * radii.length;
    let costs = new Float64Array(states);
    const steps = [];
    for (let i = 0; i < n; i++) {
      const wanted = (mix(begin, goal, smooth(i / (parting * n))) / (2 * Math.PI)) * sides;
      const next = new Float64Array(states).fill(Infinity);
      const from = new Uint16Array(states);
      for (let a = 0; a < sides; a++) {
        const off = Math.abs((((a - wanted) % sides) + 1.5 * sides) % sides - 0.5 * sides) / sides;
        for (let r = 0; r < radii.length; r++) {
          const place = places[i](a, r);
          const limb = this.limbs.nearest(place, clear)?.distance ?? clear;
          const node = this.nodes.nearest(place, point)?.distance ?? point;
          const wire = this.wire.nearest(place, LOOK.line)?.distance ?? LOOK.line;
          const cost = 40 * (1 - limb / clear) ** 1.5 + 6 * (1 - node / point) + 12 * (1 - wire / LOOK.line) + 9 * off * off + 8 * Math.abs(radii[r] - beside);
          const state = a * radii.length + r;
          for (let da = -1; da <= 1; da++) {
            for (let dr = -1; dr <= 1; dr++) {
              const r0 = r + dr;
              if (r0 < 0 || r0 >= radii.length) continue;
              const other = ((a + da + sides) % sides) * radii.length + r0;
              const sum = costs[other] + cost + 0.5 * Math.abs(da) + 0.35 * Math.abs(dr);
              if (sum >= next[state]) continue;
              next[state] = sum;
              from[state] = other;
            }
          }
        }
      }
      costs = next;
      steps.push(from);
    }
    let state = costs.indexOf(Math.min(...costs));
    const found = [];
    for (let i = n - 1; i >= 0; i--) {
      found.unshift(places[i](Math.floor(state / radii.length), state % radii.length));
      state = steps[i][state];
    }
    return found.map((p, i) => {
      const { side, up } = frames[i];
      return add(p, add(add([0, 0, 0], side, Math.cos(goal)), up, 0.4 * Math.sin(goal)), aside * smooth((i / (n - 1) - parting) / (1 - parting)));
    });
  }

  /** Pushes a way out of what it still comes too near to, and evens it out again. */
  #cleared(points, pinned) {
    const width = LOOK.even / LOOK.station / 7;
    let way = points;
    let best = points;
    let most = -Infinity;
    for (let round = 0; round < 300; round++) {
      let least = Infinity;
      const pushed = way.map((p, i) => {
        if (i < pinned || i >= way.length - pinned) return p;
        const push = [0, 0, 0];
        for (const [room, wanted] of [[this.limbs, LOOK.clear], [this.nodes, LOOK.point], [this.wire, LOOK.line]]) {
          room.near(p, wanted, (other, square) => {
            const distance = Math.max(Math.sqrt(square), 1e-4);
            least = Math.min(least, distance / wanted);
            const k = (1 - distance / wanted) ** 2 / distance;
            for (let c = 0; c < 3; c++) push[c] += k * (p[c] - room.points[3 * other + c]);
          });
        }
        const force = length(push);
        return force > 0 ? add(p, push, Math.min(0.2, 0.16 * force) / force) : p;
      });
      if (least > most) {
        most = least;
        best = way;
      }
      if (least === Infinity) break;
      // Both ends stay where they are.
      way = even(pushed, width).map((p, i) => lerp(points[i], p, smooth(Math.min(i, way.length - 1 - i) / Math.max(1, 2 * pinned))));
    }
    return best;
  }

  /**
   * One round, from the view `from` to the view `to`, or without `to` only to the tip of the line, with both { eye, target }, in a picture of this shape:
   * { step, rows }, for every `step` seconds a row as in flight.js, and what was measured on the way.
   */
  round(seed, from, to, lens) {
    const { clear, turn, full, tries } = LOOK.good;
    let best = null;
    for (let i = 0; i < tries; i++) {
      const made = this.#round(seed + 10 * i, from, to, lens, i % 2 === 1, 1 - 0.09 * (i >> 1));
      const fault = 4 * Math.max(0, 1 - made.least / clear) + 5 * Math.max(0, made.turn / turn - 1) + 2 * Math.max(0, full - made.fullest);
      if (!best || fault < best.fault) best = { ...made, fault };
      if (fault === 0) break;
    }
    return best;
  }

  #round(seed, from, to, lens, mirrored, part) {
    const inner = this.#through(seed, to, mirrored, part);
    const entry = inner[0];
    const exit = inner.at(-1);
    const heading = normalize(sub(inner[5], inner[0]));

    // Around the whole and down to the root: from a wide circle to a narrow one, whose middle moves with it.
    const angleOf = (d) => Math.atan2(d[0], d[2]);
    const circle = (view, middle) => {
      const d = sub(view, middle);
      return { turn: angleOf(d), high: Math.asin(d[1] / length(d)), far: Math.log(length(d)) };
    };
    const arc = (start, a, end, b, turn, count) => Array.from({ length: count }, (_, i) => {
      const k = i / (count - 1);
      const round = mix(a.turn, a.turn + turn, k);
      const high = mix(a.high, b.high, smooth(k));
      const far = Math.exp(mix(a.far, b.far, k ** 1.3));
      return add(lerp(start, end, smooth(k)), [Math.sin(round) * Math.cos(high), Math.sin(high), Math.cos(round) * Math.cos(high)], far);
    });
    const root = add(entry, heading, 2.2);
    const wide = circle(from.eye, from.target);
    const narrow = circle(entry, root);
    const down = arc(from.target, wide, root, narrow, wrap(narrow.turn - wide.turn), 60);

    // Past the tip and in a wide turn back to a view of the whole.
    const close = to && circle(exit, to.target);
    const back = to && circle(to.eye, to.target);
    const home = to ? arc(to.target, back, to.target, close, wrap(close.turn - back.turn), 90).reverse() : [exit];

    // All of it as one curve with equal steps.
    const { station } = LOOK;
    const joined = resample([...down.slice(0, -1), ...inner, ...home.slice(1)], station);
    const evened = even(joined, LOOK.even / station);
    const pinned = Math.round((1.5 * LOOK.even) / station);
    const way = this.#cleared(evened.map((p, i) => lerp(joined[i], p, smooth((to ? Math.min(i, joined.length - 1 - i) : i) / (3 * pinned)))), pinned);

    // Where on the way things are.
    const last = way.length - 1;
    const long = (points) => points.reduce((sum, p, i) => (i ? sum + length(sub(p, points[i - 1])) : 0), 0);
    const [first, second, third] = [down, inner, home].map(long);
    const into = Math.round((last * first) / (first + second + third));
    const out = Math.round((last * (first + second)) / (first + second + third));
    const nearestTo = (p) => way.reduce((best, q, i) => (i > into && i < out && length(sub(p, q)) < length(sub(p, way[best])) ? i : best), into);
    const slow = [this.fork, this.fan].map(nearestTo);

    // How fast at each place.
    const { enter, most, leave, outside: usual, pull } = LOOK.speed;
    const lengths = way.map((p, i) => (i ? length(sub(p, way[i - 1])) : 0));
    const momentsAt = (outside) => {
      const speeds = way.map((_, i) => {
        let v;
        if (i <= into) v = mix(outside, enter, smooth(i / into) ** 0.8);
        else if (i < out) {
          const k = (i - into) / (out - into);
          v = k < 0.55 ? mix(enter, most, smooth(k / 0.55)) : mix(most, leave, smooth((k - 0.55) / 0.45));
        } else v = mix(leave, outside, smooth((i - out) / Math.max(1, 0.35 * (last - out))));
        for (const place of slow) v *= 1 - LOOK.slow.by * Math.exp(-((((i - place) * station) / LOOK.slow.within) ** 2));
        const ends = Math.min(i, last - i) * station;
        return [Math.min(v, Math.sqrt(0.004 + 2 * pull * ends))];
      });
      const pace = even(speeds, 0.5 / station).map(([v], i) => Math.min(v, Math.sqrt(0.004 + 2 * pull * Math.min(i, last - i) * station)));
      const moments = [0];
      for (let i = 1; i <= last; i++) moments.push(moments[i - 1] + (2 * lengths[i]) / (pace[i] + pace[i - 1]));
      return moments;
    };
    let moments = momentsAt(usual);
    for (let k = 1.2; moments[last] > LOOK.longest && k < 2; k += 0.2) moments = momentsAt(usual * k);
    if (!to) {
      const { short, seconds, down: before } = LOOK.only;
      const part = this.only / (long(resample(this.line, station)) / station - short / station);
      const taken = before + (seconds - before) * part;
      moments = moments.map((moment) => (moment * taken) / moments[last]);
    }

    // The same way in equal steps of time.
    const { step, ahead, calm, lead, rest } = LOOK;
    const flown = lead + moments[last];
    const count = Math.ceil((flown + rest) / step);
    const place = (time) => {
      const t = clamp(time - lead, 0, moments[last]);
      let low = 0;
      let high = last;
      while (high - low > 1) {
        const middle = (low + high) >> 1;
        if (moments[middle] <= t) low = middle;
        else high = middle;
      }
      return low + (t - moments[low]) / Math.max(moments[high] - moments[low], 1e-9);
    };
    const pointAt = (x) => lerp(way[Math.floor(x)], way[Math.min(last, Math.floor(x) + 1)], x % 1);
    const wayAt = Array.from({ length: count + 1 }, (_, i) => place(i * step));
    const eyes = even(wayAt.map(pointAt), calm.way / step);
    const insides = wayAt.map((x) => smooth((x - into + 10) / 14) * (to ? 1 - smooth((x - out) / 26) : 1));
    const passes = to ? wayAt.findIndex((x) => x > out) : count;
    // The best line as it is followed: evened out, and going on past its tip.
    const road = resample(this.line, 0.1);
    const onward = normalize(sub(road.at(-1), road.at(-12)));
    const axis = even([...road, ...Array.from({ length: 40 }, (_, i) => add(road.at(-1), onward, 0.1 * (i + 1)))], 5);

    // Where it looks: at the whole from outside, along its way inside.
    const whole = (i) => (!to || wayAt[i] < (into + out) / 2 ? from.target : to.target);
    const angles = (d) => [Math.atan2(-d[0], -d[2]), Math.asin(clamp(-d[1] / length(d), -1, 1))];
    let along = null;
    let toWhole = null;
    let on = 0;
    const looks = eyes.map((eye, i) => {
      const next = pointAt(place(i * step + 2));
      let forward = sub(next, eye);
      if (length(forward) > 0.05) forward = normalize(forward);
      else forward = normalize(sub(whole(i), eye));
      // It keeps to the line, forwards only.
      while (on + 1 < axis.length && length(sub(axis[on + 1], eye)) <= length(sub(axis[on], eye))) on++;
      const aim = axis[Math.min(axis.length - 1, on + Math.round(ahead / 0.1))];
      const a = angles(normalize(add(normalize(sub(aim, eye)), forward, LOOK.onwards)));
      a[1] = LOOK.level * Math.tanh(a[1] / LOOK.level);
      const b = angles(sub(whole(i), eye));
      // Without jumps of a whole turn.
      along = along ? [along[0] + wrap(a[0] - along[0]), a[1]] : a;
      toWhole = toWhole ? [toWhole[0] + wrap(b[0] - toWhole[0]), b[1]] : [along[0] + wrap(b[0] - along[0]), b[1]];
      return { along, toWhole };
    });
    // On the way in the one becomes the other by the shorter turn.
    const deep = Math.max(0, insides.findIndex((inside) => inside > 0.5));
    const between = (i) => 2 * Math.PI * Math.round((looks[i].along[0] - looks[i].toWhole[0]) / (2 * Math.PI));
    const shiftIn = between(deep);
    const viewsOf = (leaves, seconds, shiftOut) => {
      const seen = looks.map(({ along: a, toWhole: b }, i) => {
        const inside = i < leaves ? insides[i] : 1 - clamp(((i - leaves) * step) / seconds, 0, 1);
        const shift = i < (deep + leaves) / 2 ? shiftIn : shiftOut;
        return [mix(b[0] + shift, a[0], inside), mix(b[1], a[1], inside)];
      });
      const turning = Math.round(seconds / step);
      const every = 5;
      const heights = [];
      for (let i = leaves; i <= Math.min(count, leaves + turning) + every; i += every) heights.push(this.#heightOf(eyes[Math.min(count, i)], seen[Math.min(count, i)]));
      for (let i = leaves; i < Math.min(count, leaves + turning); i++) {
        const k = (i - leaves) / every;
        const height = LOOK.level * Math.tanh(mix(heights[Math.floor(k)], heights[Math.floor(k) + 1], k % 1) / LOOK.level);
        const u = (i - leaves) / turning;
        seen[i][1] = mix(seen[i][1], height, smooth(3 * u) * smooth(3 * (1 - u)));
      }
      // At both ends it is exactly the view of the whole: what evening out has changed there fades out from there on.
      const turned = even(seen, calm.look / step);
      const fade = (4 * calm.look) / step;
      const [first, last] = [0, count].map((i) => sub([...seen[i], 0], [...turned[i], 0]));
      return turned.map((look, i) => {
        const [k, l] = [1 - smooth(i / fade), to ? 1 - smooth((count - i) / fade) : 0];
        return look.map((x, c) => x + k * first[c] + l * last[c]);
      });
    };
    const turnAt = (row, i) => Math.hypot((row[i][0] - row[i - 1][0]) * Math.cos(row[i][1]), row[i][1] - row[i - 1][1]) / step;
    let views = null;
    let fault = Infinity;
    let fullest = 0;
    let zoom = null;
    // Without a way back there is nothing to choose.
    for (const before of to ? LOOK.back.before : [0]) {
      for (const seconds of to ? LOOK.back.seconds : [1]) {
        const leaves = to ? Math.max(deep + 1, passes - Math.round(before / step)) : count + 1;
        const half = Math.min(count, leaves + Math.round((0.5 * seconds) / step));
        const shorter = between(half);
        const other = looks[half].toWhole[0] + shorter > looks[half].along[0] ? -2 * Math.PI : 2 * Math.PI;
        for (const shift of [shorter, shorter + other]) {
          const tried = viewsOf(leaves, seconds, shift);
          let fastest = 0;
          for (let i = 1; i <= count; i++) fastest = Math.max(fastest, turnAt(tried, i));
          // Narrow inside the tree; both changes are over before the turn back begins and begin when it is nearly done.
          const closing = Math.max(0, deep - (0.8 * LOOK.lens.seconds) / step);
          const last = flown / step;
          const opening = Math.max(leaves + (0.75 * seconds) / step, last - LOOK.lens.seconds / step);
          const narrow = tried.map((_, i) => smooth((i - closing) / (LOOK.lens.seconds / step)) * (to ? 1 - smooth((i - opening) / Math.max(1, last - opening)) : 1));
          const fovs = narrow.map((k) => mix(lens.fov, LOOK.lens.fov, k));
          let least = Infinity;
          let empty = 0;
          for (let i = 0; i <= count; i += 5) {
            const { full } = this.seen(eyes[i], tried[i], fovs[i], lens.aspect);
            least = Math.min(least, full);
            empty += 5 * step * Math.max(0, 1 - full) ** 2;
          }
          const bad = 0.2 * before + empty + 6 * Math.max(0, 1 - least) + 20 * Math.max(0, fastest / LOOK.good.turn - 1);
          if (bad >= fault) continue;
          fault = bad;
          fullest = least;
          views = tried;
          zoom = fovs;
        }
      }
    }
    const { by, most: steepest } = LOOK.bank;
    const rolls = even(views.map((look, i) => {
      const rate = (views[Math.min(count, i + 1)][0] - views[Math.max(0, i - 1)][0]) / (2 * step);
      return [steepest * Math.tanh((-by * rate) / steepest)];
    }), calm.roll / step);

    const rows = eyes.map((eye, i) => {
      const far = length(sub(whole(i), eye));
      return [...eye, ...views[i], rolls[i][0], mix(Math.log(far), Math.log(LOOK.focus), insides[i]), insides[i], zoom[i]];
    });
    let turn = 0;
    let least = Infinity;
    for (let i = 1; i <= count; i++) {
      turn = Math.max(turn, turnAt(views, i));
      least = Math.min(least, this.clearance(eyes[i]));
    }
    return { step, rows: Float32Array.from(rows.flat()), arrives: flown, turn, least, fullest };
  }

  /** How far up or down the middle of the tree lies in this direction, as an elevation; the best line counts much. */
  #heightOf(eye, [azimuth, elevation]) {
    let sum = 0;
    let weight = 0;
    const count = ({ points }, each) => {
      for (let i = 0; i < points.length; i += 3) {
        const x = points[i] - eye[0];
        const y = points[i + 1] - eye[1];
        const z = points[i + 2] - eye[2];
        const off = Math.abs(wrap(Math.atan2(-x, -z) - azimuth)) / LOOK.back.beside;
        if (off >= 1) continue;
        const w = (each * (1 - off)) / (1 + x * x + y * y + z * z);
        sum -= w * Math.atan2(y, Math.hypot(x, z));
        weight += w;
      }
    };
    count(this.few, 1);
    count(this.wire, 8);
    return weight > 0 ? sum / weight : elevation;
  }

  /** What of the tree is in the picture: stars nearer than LOOK.back.near, the length of the best line in heights of the picture, and how full that makes it. */
  seen(eye, [azimuth, elevation], fov, aspect) {
    const tall = Math.tan((fov * Math.PI) / 360);
    const { points } = this.few;
    const { stars: many, near, line: long, edge } = LOOK.back;
    const wide = tall * aspect * edge;
    const high = tall * edge;
    const [sa, ca, se, ce] = [Math.sin(azimuth), Math.cos(azimuth), Math.sin(elevation), Math.cos(elevation)];
    let stars = 0;
    for (let i = 0; i < points.length; i += 3) {
      const x = points[i] - eye[0];
      const y = points[i + 1] - eye[1];
      const z = points[i + 2] - eye[2];
      const depth = -(x * sa * ce + y * se + z * ca * ce);
      if (depth < 0.15 || depth > near) continue;
      if (Math.abs(x * ca - z * sa) < depth * wide && Math.abs(y * ce - x * sa * se - z * ca * se) < depth * high) stars++;
    }
    let line = 0;
    let last = null;
    const { points: wire } = this.wire;
    for (let i = 0; i < wire.length; i += 3) {
      const x = wire[i] - eye[0];
      const y = wire[i + 1] - eye[1];
      const z = wire[i + 2] - eye[2];
      const depth = -(x * sa * ce + y * se + z * ca * ce);
      const place = [(x * ca - z * sa) / (depth * tall), (y * ce - x * sa * se - z * ca * se) / (depth * tall)];
      const inside = depth > 0.15 && Math.abs(place[0]) < aspect * edge && Math.abs(place[1]) < edge;
      if (inside && last) line += Math.hypot(place[0] - last[0], place[1] - last[1]) / 2;
      last = inside ? place : null;
    }
    return { stars: 8 * stars, line, full: (8 * stars) / many + long * Math.min(1, line) };
  }

  /** How near the best line or the nearest limb is, up to 2. */
  clearance(p) {
    return Math.min(this.limbs.nearest(p, 2)?.distance ?? 2, this.wire.nearest(p, 2)?.distance ?? 2);
  }
}
