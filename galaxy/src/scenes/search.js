// The scene Search: the network shrinks to one point, and from it grows the tree
// of a real search. What is drawn at a moment follows from `s`, the seconds since
// the first line; the timetable below turns them into the engine's own clock,
// the number of positions it has entered.

import { Camera, Director, cross, dot, fit, length, normalize, quintic, sub } from '../camera.js';
import { TreePass } from '../gl/tree.js';
import { hash } from '../gl/util.js';
import { BOARD } from '../scene.js';
import { SearchEngine } from '../search/engine.js';
import { ROOT, layoutTree } from '../search/layout.js';
import { FLAG, OUTCOME, mergeTrace, parseTrace } from '../search/trace.js';
import { SIDES, number, signed, squareName } from '../ui.js';
import { Flights, curve, even } from './flight.js';
import { SearchBoard, seatFor } from './search-board.js';

/** What a button on the page may say. */
export const SEARCH_LABEL = 'Search this position';

/** All timings, in seconds unless it says otherwise. */
export const PLAN = {
  fold: 1.6, // the network falls into the point
  arrive: 2.4, // the camera's way there
  breath: 0.35, // before the search is laid out; the picture stands still
  kindle: 0.5, // the orb at the root of the tree takes the place of the point

  // The first tries, one by one. `grow` is what the line gets for itself, then
  // come the captures behind it. On the board the piece is lifted, goes, and is
  // back before the next try: all in parts of the time from one try to the next.
  tries: { at: [0.6, 2.7, 4.4, 5.9, 7.2, 8.3], grow: 0.75, last: 1.1, lift: 0.03, go: 0.16, slide: 0.36, back: 0.72, home: 0.2, streak: 0.4 },

  // Then faster and faster. `first` is in positions a second; a small search
  // takes `perFold` for every time it grows by e.
  run: 15.5,
  first: 5,
  perFold: 2,
  // The clock slows down for a moment: how much, and for how long.
  dips: {
    iteration: { depth: 0.75, width: 0.1 },
    best: { depth: 0.88, width: 0.24 },
    end: { depth: 0.8, width: 0.22 },
  },
  pace: { over: 0.5, least: 1.2 }, // of the clock: measured over so long, in positions a second

  // At speed the board shows so many of the positions a second, those from ply
  // `plies[0]` to `plies[1]`; the pieces fly for `flight` seconds, longer while the search is slow.
  chase: { rate: 14, plies: [2, 8], flight: [0.05, 0.3], share: 0.5, streak: [0.09, 0.3] },

  // The camera follows the growth: it looks so far ahead, and evens out all changes within about `calm`.
  growth: { step: 0.25, ahead: 0.7, calm: 0.9, begin: 1.6 },

  end: { dark: 2.5, settle: 0.4, board: [0.15, 0.95], lift: 0.95, play: 1.25, slide: 0.8, still: 2 },
  // The flight through the tree, see flight.js: it begins so long after the best move has been played, or after the
  // visitor's last touch, and takes over from where the camera stands within `join`, from the middle of nowhere within `rejoin`.
  flight: { after: 4, join: 2, rejoin: 7, veil: 1.5 }, // veil: for the board to come back when the visitor takes over inside
  breathing: { azimuth: [1.5, 71], elevation: [0.5, 53] }, // degrees, period

  open: 1.8, // the camera's way to a node
  close: 1.8,
  outgrow: 6, // when all is still the board gets small again
  walk: { step: 0.4, whole: 2.4, slide: 0.85 }, // the board plays its way to a node; `slide` is a part of a step
  follow: 2.6, // per second: how fast the camera follows a jump in time
  idle: 20, // after the visitor's last touch the camera takes over

  // The node comes near, then opens into the network.
  leave: { seconds: 3.6, come: 1.5, away: [0.75, 3.6], dim: [0.3, 1.5], grow: [0.9, 3.5], point: 0.35 },

  sound: { gap: 0.072, spread: 0.09, cut: 0.32, iteration: 0.45 }, // least times between two of a kind
  look: 0.14, // how often a resting pointer looks again while the picture moves
};

// So many positions are asked for; the engine may enter one or two more before it stops.
const NODES = 120000;

// Degrees, scene units and parts of the picture: where the camera stands along the way.
const VIEW = {
  fov: 54,
  aperture: 0.004,
  // First it faces the fan of the first moves, which open around the line of sight, at the end the whole tree from the side.
  first: { azimuth: -56, elevation: 12 },
  // There from a little below its middle, near the root: the large branches begin close by, the crown recedes and runs out of the
  // picture, and the lower left stays calm for the board.
  last: { azimuth: -20, elevation: -3 },
  tall: { first: { azimuth: -80, elevation: 20 }, last: { azimuth: -70, elevation: 34 }, margins: [0.06, 0.14, 0.06, 0.27] },
  line: { height: 0.34, usual: 0.85, room: [0.6, 1.5] }, // a first line is so high in the picture; its usual length; what it may count as
  margins: [0.17, 0.06, 0.06, 0.16], // left, top, right, bottom
  beside: 0.21, // the left one at first, so that the small tree grows beside the board
  // At first every line is in the picture. The large tree is larger than that: this part of its nodes may stand outside, in every
  // direction, once there are so many; only the best line and limbs with this part of all nodes on them have to be inside.
  outside: [0.6, 9000], limb: 0.08,
  elevations: [4, 50], // allowed for a node
  nearest: 3.2, // the camera to an open node, and to one before it opens
};

// The board during the search: at the lower left, above the transport, always seen from the same side (degrees).
// `left` and `above` in rem, `width` and at most `height` in parts of the picture.
const SMALL = {
  light: 0.95, azimuth: 16, elevation: 48,
  shrunk: 0.66, // the part of its size that is left when the tree has grown
  wide: { width: 0.185, height: 0.36, left: 1.6, above: 9.4 },
  tall: { width: 0.44, height: 0.24, left: 1.2, above: 6.4 },
};

const DEG = Math.PI / 180;
const MATE = 9000; // scores beyond this are mates
const clamp = (x, low, high) => Math.min(high, Math.max(low, x));
const mix = (a, b, k) => a + (b - a) * k;
const ramp = ([from, to], x) => quintic((x - from) / (to - from));
const thousands = (n) => n.toLocaleString('en-US');

// ---- Poses: a place to look at, two angles, the logarithm of the distance, the lens ----

const [AZIMUTH, ELEVATION, DISTANCE, FOV, APERTURE, ROLL] = [3, 4, 5, 6, 7, 8];

function poseOf({ eye, target, fov, aperture = 0 }) {
  const d = sub(eye, target);
  const far = length(d);
  return [...target, Math.atan2(d[0], d[2]), Math.asin(d[1] / far), Math.log(far), fov, aperture, 0];
}

function eyeOf(pose) {
  const far = Math.exp(pose[DISTANCE]);
  const flat = far * Math.cos(pose[ELEVATION]);
  return [
    pose[0] + flat * Math.sin(pose[AZIMUTH]),
    pose[1] + far * Math.sin(pose[ELEVATION]),
    pose[2] + flat * Math.cos(pose[AZIMUTH]),
  ];
}

/** The axes of the picture. */
function axesOf(pose) {
  const forward = normalize(sub(pose, eyeOf(pose)));
  const right = normalize(cross(forward, [0, 1, 0]));
  return { forward, right, up: cross(right, forward) };
}

function mixPose(from, to, k) {
  const pose = from.map((x, i) => mix(x, to[i], k));
  // The shorter way round.
  const turn = to[AZIMUTH] - from[AZIMUTH];
  pose[AZIMUTH] = from[AZIMUTH] + k * (turn - 2 * Math.PI * Math.round(turn / (2 * Math.PI)));
  return pose;
}

/** What a view shows when a blend from an earlier one is still on its way. */
function viewAt({ base, blend }, time) {
  if (!blend || time >= blend.start + blend.seconds) return base(time);
  return mixPose(viewAt(blend.from, time), base(time), quintic((time - blend.start) / blend.seconds));
}

/** A number that goes to a new value within `seconds`. */
class Eased {
  constructor(seconds) {
    Object.assign(this, { seconds, from: 0, goal: 0, start: 0 });
  }

  at(time) {
    return mix(this.from, this.goal, quintic((time - this.start) / this.seconds));
  }

  to(value, time, atOnce) {
    this.from = atOnce ? value : this.at(time);
    this.goal = value;
    this.start = time;
  }
}

// ---- The timetable ----

/** The rate that lets `first` a second grow to `total` within `seconds`. */
function growth(total, first, seconds) {
  let low = 1e-6;
  let high = 40 / seconds;
  for (let i = 0; i < 60; i++) {
    const g = (low + high) / 2;
    if ((first * Math.expm1(g * seconds)) / g < total) low = g;
    else high = g;
  }
  return low;
}

/**
 * Seconds to positions and back. `tries` are the events at which the first moves
 * are entered, `starts` those at which iterations begin, `changes` those at which
 * the best move changes.
 */
function timetable(count, tries, starts, changes) {
  const { at, grow } = PLAN.tries;
  const times = [0];
  const clocks = [0];
  const put = (time, clock) => {
    times.push(time);
    clocks.push(Math.min(clock, count));
  };
  tries.forEach((event, k) => {
    put(at[k], event);
    put(at[k] + grow, event + 1);
  });

  const t0 = times.at(-1);
  const c0 = clocks.at(-1);
  const total = count - c0;
  if (total > 0) {
    const run = Math.min(PLAN.run, PLAN.perFold * Math.log1p(total / PLAN.first));
    const steps = 1500;
    const { dips } = PLAN;
    let virtual = run;
    // The dips cost time, so the clock between them has to be quicker. A few rounds settle that.
    for (let round = 0; round < 5; round++) {
      const first = Math.min(PLAN.first, total / virtual);
      const g = growth(total, first, virtual);
      const when = (clock) => Math.log1p(((clock - c0) * g) / first) / g;
      const slow = [{ ...dips.end, at: virtual - dips.end.width }];
      for (const [events, dip] of [[starts, dips.iteration], [changes, dips.best]]) {
        for (const event of events) if (event > c0 && event < count) slow.push({ ...dip, at: when(event) + dip.width });
      }
      const speed = (v) => {
        let most = 0;
        for (const { at: middle, width, depth } of slow) most = Math.max(most, depth * Math.exp(-(((v - middle) / width) ** 2)));
        return 1 - most;
      };
      times.length = clocks.length = 1 + 2 * tries.length;
      const step = virtual / steps;
      let t = t0;
      for (let i = 1; i <= steps; i++) {
        t += step / speed((i - 0.5) * step);
        put(t, i === steps ? count : c0 + (first * Math.expm1(g * i * step)) / g);
      }
      virtual = Math.max(0.3 * run, virtual + run - (t - t0));
    }
  }

  const between = (from, to, x) => {
    if (x <= from[0]) return to[0];
    let low = 0;
    let high = from.length - 1;
    if (x > from[high]) return to[high];
    while (high - low > 1) {
      const middle = (low + high) >> 1;
      if (from[middle] < x) low = middle;
      else high = middle;
    }
    return mix(to[low], to[high], (x - from[low]) / (from[high] - from[low]));
  };
  const end = times.at(-1);
  const { over, least } = PLAN.pace;
  const pace = (s) => {
    const to = Math.min(s, end);
    return Math.max(least, (between(times, clocks, to) - between(times, clocks, to - over)) / over);
  };
  const last = pace(end);
  return {
    end,
    pace,
    /** Runs on past the last position, in which time the tree goes dark. */
    clock: (s) => between(times, clocks, s) + last * clamp(s - end, 0, PLAN.end.dark),
    when: (clock) => between(clocks, times, clock),
  };
}

// ---- Moves and words ----

/** The Move of a move as the trace writes it: from | to << 6 | promotion << 12. */
function moveOf(position, code) {
  const from = code & 63;
  const to = (code >> 6) & 63;
  const promotion = code >> 12;
  const move = position.legalMoves().find((m) => m.from === from && m.to === to && Math.max(0, m.promotion) === promotion);
  if (!move) throw new Error(`The search has the move ${squareName(from)}${squareName(to)}, which is not legal in ${position.toFen()}`);
  return move;
}

/** The same piece going back; what it took appears again. */
const reversed = (move) => ({
  ...move,
  from: move.to,
  to: move.from,
  captured: -1,
  castle: move.castle && { from: move.castle.to, to: move.castle.from },
});

const scoreText = (score) => {
  if (Math.abs(score) > MATE) return score > 0 ? 'White mates' : 'Black mates';
  return number(signed(score / 100));
};

/** Whether the engine could search it: there is a move, and the other king cannot be taken. */
const canSearch = (position) => !position.inCheck(position.stm ^ 1) && position.legalMoves().length > 0;

// The corners and faces of a cube, as directions in which to look for the outermost nodes.
const OUTWARDS = [-1, 0, 1].flatMap((x) => [-1, 0, 1].flatMap((y) => [-1, 0, 1].map((z) => [x, y, z])))
  .filter((d) => [1, 3].includes(d.filter(Boolean).length));

export class SearchScene {
  #app;
  #calm;
  #loading = null;
  #engine = null;
  #example = null; // the prepared Trace
  #picture = null; // the TreePass
  #small = null; // the SearchBoard

  #phase = 'off'; // 'fold', 'wait' for the search, 'run', 'leave'
  #start = 0; // of the phase
  #time = 0;
  #request = 0; // counts searches, so that a late answer to an old one is dropped

  #root = null; // the position searched
  #trace = null;
  #tree = null;
  #layout = null;
  #laid = null; // { fen, trace }: what the picture holds
  #work = []; // what is left to do before the search can be shown, one step a frame
  #table = null;
  #tries = []; // the first nodes tried, as nodes
  #changes = []; // { event, iteration, node }: when the best move changes
  #grown = []; // the outermost nodes at every step of PLAN.growth
  #searched = { slot: -1, node: 0 }; // what the board showed last at speed
  #places = new Map(); // node -> { position, move, before }

  #playing = false;
  #from = 0; // `s` when it last began to run
  #since = 0;
  #resume = false; // the search waits only because a node is open
  #lag = { time: 0, offset: 0, speed: 0 }; // the camera's, after a jump in time

  #camera = new Camera();
  #view = { base: () => null, blend: null };
  #flight = null; // { aspect, at(s) }
  #director = new Director(); // for the visitor's hand
  #touched = -Infinity; // the time of the last touch of any kind
  #flights = null; // through this tree, see flight.js
  #flown = null; // while it flies: { since, start, round }
  #veil = { value: 0, time: 0 }; // how much the flight hides the board, and when that was last so
  #hand = null; // the time of the last touch while the hand has the camera

  #standing = 0; // the node whose position is on the board
  #goal = 0;
  #lifted = -1; // the square whose piece is lifted
  #way = []; // nodes the board still has to pass
  #stepEvery = 0;
  #stepAt = 0;

  #chosen = -1; // the open node
  #chosenAspect = 0;
  #hovered = -1;
  #pointer = null; // { x, y, looked }

  #heard = { s: 0, clock: 0 }; // up to where the search has sounded
  #next = { any: 0, cut: 0, iteration: 0 };

  #entered = 0;
  #before = null; // the seat of the board when the phase began, and its light
  #seat = null; // where it is now, see seatFor
  #cover = new Eased(PLAN.open); // the part of the picture that a panel hides from below
  #studied = new Eased(PLAN.open); // 1 while a node is open: then the board has its full size
  #leaving = null; // { at, position, from, scale, light, tree, shown }

  constructor(app) {
    this.#app = app;
    this.#calm = app.director.still;
    this.#director.still = true; // it only follows the hand; drifting is done here
  }

  // ---- Loading ----

  load(onProgress = () => {}) {
    this.#loading ??= this.#load(onProgress).catch((error) => {
      this.#loading = null;
      throw error;
    });
    return this.#loading;
  }

  async #load(onProgress) {
    const { nets, galaxy } = this.#app;
    const entry = nets.list.find(({ id }) => id === 'main');
    const [{ net }, example] = await Promise.all([
      nets.load('main', (bytes) => onProgress(bytes / entry.bytes)),
      fetch('assets/search/example.trace').then((response) => {
        if (!response.ok) throw new Error(`The server did not send assets/search/example.trace (${response.status}).`);
        return response.arrayBuffer();
      }),
    ]);
    this.#example = parseTrace(example);
    // The weights are views into the file as it came.
    this.#engine = new SearchEngine(net.kingBuckets.buffer);
    if (this.#app.position.toFen() !== this.#example.fen) await this.#engine.ready;
    this.#picture = new TreePass(galaxy.gl);
    this.#picture.hidden = true;
    galaxy.addPass(this.#picture, { light: true });
    this.#small = new SearchBoard(this.#app.board, galaxy.gl);
    galaxy.addPass(this.#small);
    onProgress(1);
  }

  // ---- In and out ----

  enter(time) {
    const { position, director, board } = this.#app;
    this.#phase = 'fold';
    this.#start = this.#entered = this.#time = time;
    this.#before = { ...this.#seatIn(poseOf(director.update(time))), light: board.light };
    board.hidden = true;
    this.#small.hidden = false;
    this.#picture.clock = -1; // no tree yet
    this.#cover = new Eased(PLAN.open);
    this.#studied = new Eased(PLAN.open);
    // A position that is over has no search; then it is the prepared one.
    const searchable = canSearch(position);
    this.#root = searchable ? position : this.#app.Position.fromFen(this.#example.fen);
    if (!searchable) board.setPosition(this.#root, { time, duration: PLAN.end.settle });
    this.#table = null;
    this.#playing = false;
    this.#from = 0;
    this.#lag = { time, offset: 0, speed: 0 };
    this.#standing = this.#goal = 0;
    this.#lifted = -1;
    this.#small.begin(this.#root);
    this.#way = [];
    this.#places = new Map([[0, { position: this.#root, move: null, before: null }]]);
    this.#chosen = this.#hovered = -1;
    this.#pointer = null;
    this.#hand = null;
    this.#flight = null;
    this.#flown = null;
    this.#touched = -Infinity;
    this.#veil = { value: 0, time };
    this.#leaving = null;

    this.#view = { base: (t) => poseOf(director.update(t)), blend: null };
    this.#turn((t) => this.#flightPose(t), PLAN.arrive);
    this.#ask();
    this.#hear({ type: 'fold', x: 0, strength: 1, seconds: this.#calm ? 0.3 : PLAN.fold });
  }

  /** Gets the search of the present root, prepared or live. */
  async #ask() {
    const request = ++this.#request;
    const fen = this.#root.toFen();
    this.#work = [];
    this.#trace = null;
    this.#flights?.dispose();
    this.#flights = null;
    let trace = this.#laid?.fen === fen ? this.#laid.trace : null;
    if (fen === this.#example.fen) trace = this.#example;
    if (!trace) {
      try {
        await this.#engine.ready;
        trace = await this.#engine.search(fen, { nodes: NODES });
      } catch (error) {
        if (request !== this.#request) return;
        // Better the prepared search than darkness; the board shows which position it is.
        console.error(error);
        trace = this.#example;
        this.#root = this.#app.Position.fromFen(trace.fen);
        this.#places = new Map([[0, { position: this.#root, move: null, before: null }]]);
        this.#small.show(this.#root, { time: this.#time, seconds: PLAN.end.settle });
      }
      if (request !== this.#request) return;
    }
    this.#trace = trace;
    const lay = [
      () => (this.#tree = mergeTrace(trace)),
      () => (this.#layout = layoutTree(this.#tree)),
      () => {
        this.#picture.setTree(this.#tree, this.#layout);
        this.#laid = { fen: this.#root.toFen(), trace };
      },
    ];
    this.#work = [...(trace === this.#laid?.trace ? [] : lay), () => this.#plan(), () => this.#begin()];
  }

  /** Reads from the tree what the timetable and the camera need. */
  #plan() {
    const { count, parent, first, iterations } = this.#tree;
    const { events } = this.#trace;
    const roots = [];
    for (let node = 1; node < count; node++) if (parent[node] === 0) roots.push(node);
    this.#tries = roots.sort((a, b) => first[a] - first[b]).slice(0, PLAN.tries.at.length);

    this.#changes = [];
    let best = -1;
    iterations.forEach(({ path: line, to }, i) => {
      if (line.length < 2) return;
      if (best >= 0 && line[1] !== best) this.#changes.push({ event: to, iteration: i, node: line[1] });
      best = line[1];
    });
    const starts = iterations.slice(1).map(({ from }) => from);
    this.#table = timetable(events, this.#tries.map((node) => first[node]), starts, this.#changes.map(({ event }) => event));

    this.#grow();
    this.#searched = { slot: -1, node: 0 };
    if (this.#calm) return;
    const { count: nodes, below } = this.#tree;
    this.#flights = new Flights({ count: nodes, parent, below, position: this.#layout.position, line: this.#bestLine() });
  }

  #singlesEnd() {
    return this.#tries.length ? PLAN.tries.at[this.#tries.length - 1] + PLAN.tries.grow : 0;
  }

  /**
   * The outermost nodes there are at every step of the time, to frame the tree
   * by. Of a large tree a few single nodes may stand outside; one that has
   * counted once stays, so what has to be in the picture only grows.
   */
  #grow() {
    const { count, first } = this.#tree;
    const { position } = this.#layout;
    const { end, clock } = this.#table;
    const { step, ahead } = PLAN.growth;
    const bins = 128;
    const [part, many] = VIEW.outside;
    const { below } = this.#tree;
    const sides = OUTWARDS.map((way) => {
      let low = Infinity;
      let high = -Infinity;
      for (let node = 0; node < count; node++) {
        const far = way[0] * position[3 * node] + way[1] * position[3 * node + 1] + way[2] * position[3 * node + 2];
        if (far < low) low = far;
        if (far > high) high = far;
      }
      return { way, low, scale: (bins - 1) / Math.max(high - low, 1e-6), counts: new Uint32Array(bins), nodes: new Uint32Array(bins), held: 0, most: -1 };
    });
    const inside = new Set(this.#bestLine());
    for (let node = 1; node < count; node++) if (below[node] >= VIEW.limb * count) inside.add(node);
    this.#grown = [];
    let node = 0;
    for (let i = 0; i <= Math.ceil(end / step); i++) {
      const until = clock(Math.min(end, i * step + ahead));
      for (; node < count && first[node] <= until; node++) {
        for (const side of sides) {
          const { way, low, scale, counts, nodes } = side;
          const bin = Math.floor((way[0] * position[3 * node] + way[1] * position[3 * node + 1] + way[2] * position[3 * node + 2] - low) * scale);
          counts[bin]++;
          nodes[bin] = node;
        }
      }
      const spare = Math.floor(node * part * Math.min(1, node / many));
      for (const side of sides) {
        let bin = bins - 1;
        for (let passed = side.counts[bin]; bin > 0 && passed <= spare; passed += side.counts[bin]) bin--;
        if (bin <= side.most) continue;
        side.most = bin;
        side.held = side.nodes[bin];
      }
      this.#grown.push([...new Set([0, ...sides.map(({ held }) => held), ...[...inside].filter((step) => first[step] <= until)])].map((outer) => this.#nodeAt(outer)));
    }
    this.#flight = null;
  }

  #nodeAt(node) {
    return [...this.#layout.position.subarray(3 * node, 3 * node + 3)];
  }

  #begin() {
    this.#phase = 'run';
    this.#start = this.#time;
    this.#playing = true;
    this.#from = this.#calm ? this.#finished() : 0;
    this.#since = this.#time;
    this.#heard = { s: this.#from, clock: this.#table.clock(this.#from) };
    this.#next = { any: 0, cut: 0, iteration: 0 };
    this.#picture.reveal = 1;
    this.#picture.focus(-1, this.#time);
  }

  /** The open node, else the last of the best line, opens into the network. */
  leave(time, to = 'network') {
    if (this.#phase === 'off' || this.#phase === 'leave') return;
    const { galaxy, board, ui } = this.#app;
    this.#time = time;
    const running = this.#phase === 'run';
    let node = 0;
    if (running && to === 'network') {
      const finished = this.#s(time) >= this.#table.end;
      node = this.#chosen >= 0 ? this.#chosen : finished ? this.#bestLine().at(-1) : 0;
    }
    const at = running ? [...this.#picture.nodePosition(node)] : [...ROOT];
    const { position } = this.#place(node);
    const { scale, light } = galaxy.body;
    this.#request++;
    this.#work = [];
    this.#playing = false;
    this.#flown = null;
    this.#small.lift(-1);
    this.#hover(-1);
    this.#pointer = null;
    if (this.#chosen >= 0) ui.node(null);
    this.#phase = 'leave';
    this.#start = time;
    this.#before = { ...this.#seat, light: board.light };
    this.#leaving = { at, position, from: this.#pose(time), scale, light, tree: this.#picture.hidden ? 0 : this.#picture.light, shown: false };
    this.#hand = null;
    this.#turn((t) => this.#leavingPose(t), 0.8);
    this.#hear({ type: 'open', x: this.#pan(at), strength: 1, seconds: this.#calm ? 0.3 : PLAN.leave.grow[1] });
    if (this.#calm) {
      this.#openNetwork(time);
      this.#rest();
    }
  }

  busy(time) {
    if (this.#phase === 'leave') return true;
    return this.#phase === 'fold' && !this.#calm && time < this.#start + PLAN.fold;
  }

  #openNetwork(time) {
    const { position } = this.#leaving;
    this.#leaving.shown = true;
    this.#way = [];
    if (position.toFen() !== this.#app.position.toFen()) this.#app.show(position);
    else this.#app.board.setPosition(this.#app.position, { time });
  }

  #rest() {
    this.#phase = 'off';
    this.#flights?.dispose();
    this.#flights = null;
    this.#picture.hidden = true;
    this.#picture.light = 0;
    this.#picture.focus(-1, this.#time);
    this.#chosen = -1;
    Object.assign(this.#app.galaxy.body, { scale: 1, light: 1 });
    this.#app.board.light = 1;
    this.#app.board.hidden = false;
    this.#small.hidden = true;
  }

  // ---- Every frame ----

  update(time) {
    this.#time = time;
    if (this.#phase === 'fold') this.#fold(time);
    if (this.#phase === 'wait') this.#work.shift()?.();
    if (this.#phase === 'run') this.#run(time);
    if (this.#phase === 'leave') this.#depart(time);
    else if (this.#phase !== 'off') this.#kindle(time);

    if (this.#phase === 'run' && !this.#calm) this.#flyOn(time);
    if (this.#view.blend && time >= this.#view.blend.start + this.#view.blend.seconds) this.#view.blend = null;
    const pose = this.#pose(time);
    const camera = this.#camera;
    camera.eye = eyeOf(pose);
    camera.target = pose.slice(0, 3);
    camera.fov = pose[FOV];
    camera.aperture = pose[APERTURE];
    const { right, up } = axesOf(pose);
    camera.up = up.map((x, k) => Math.cos(pose[ROLL]) * x + Math.sin(pose[ROLL]) * right[k]);
    camera.focusDistance = Math.exp(pose[DISTANCE]);
    if (this.#phase !== 'off') this.#seatBoard(pose, time);
    if (this.#phase === 'run') this.#pointOut(time);
    return camera;
  }

  #fold(time) {
    const { galaxy } = this.#app;
    const passed = time - this.#start;
    const done = this.#calm ? 1 : quintic(passed / PLAN.fold);
    Object.assign(galaxy.body, { scale: 1 - done, at: ROOT, light: 1 });
    if (this.#calm || passed >= PLAN.fold + PLAN.breath) this.#phase = 'wait';
  }

  /** Both draw the point for a moment, so that it never blinks. */
  #kindle(time) {
    const kindled = this.#calm ? 1 : clamp((time - this.#entered - PLAN.fold) / PLAN.kindle + 0.2, 0, 1);
    if (kindled <= 0) return;
    this.#picture.hidden = false;
    this.#picture.light = Math.min(1, 2 * kindled);
    this.#app.galaxy.body.light = 1 - clamp(2 * kindled - 1, 0, 1);
  }

  #run(time) {
    const picture = this.#picture;
    const s = this.#s(time);
    picture.clock = this.#table.clock(s);
    picture.pace = this.#table.pace(s);
    if (this.#chosen >= 0 && this.#chosenAspect !== this.#aspect) this.#frameChosen();
    this.#playBoard(s, time);
    this.#sing(s, picture.clock, time);
  }

  #depart(time) {
    const { galaxy } = this.#app;
    const { leave } = PLAN;
    const { at, scale, light, tree, shown } = this.#leaving;
    const passed = time - this.#start;
    if (!shown && passed >= leave.grow[0]) this.#openNetwork(time);
    this.#picture.light = tree * (1 - ramp(leave.dim, passed));
    Object.assign(galaxy.body, {
      scale: mix(scale, 1, ramp(leave.grow, passed)),
      at,
      light: mix(light, 1, clamp(passed / leave.point, 0, 1)),
    });
    if (passed >= leave.seconds) this.#rest();
  }

  // ---- Time ----

  #s(time) {
    return this.#playing ? this.#from + Math.max(0, time - this.#since) : this.#from;
  }

  /** Where everything has come to rest: the crown dark, the move played. */
  #finished() {
    return this.#table.end + PLAN.end.dark;
  }

  #jump(s, playing, time) {
    const seen = this.#s(time) + this.#behind(time);
    const speed = this.#behind(time, true);
    this.#from = s;
    this.#since = time;
    this.#playing = playing;
    this.#resume = false;
    if (this.#flown) this.#land(PLAN.close);
    this.#lag = this.#calm ? { time, offset: 0, speed: 0 } : { time, offset: seen - s, speed };
    this.#heard = { s, clock: this.#table.clock(s) };
  }

  /** How far the camera's time is off after a jump, or how fast that changes; it closes up like a damped spring. */
  #behind(time, wantSpeed = false) {
    const { time: start, offset, speed } = this.#lag;
    const k = PLAN.follow;
    const u = time - start;
    const push = speed + k * offset;
    const now = offset + push * u;
    return (wantSpeed ? push - k * now : now) * Math.exp(-k * u);
  }

  #iterationAt(clock) {
    const { iterations } = this.#tree;
    let i = 0;
    while (i + 1 < iterations.length && iterations[i + 1].from <= clock) i++;
    return i;
  }

  #bestLine() {
    return this.#tree.iterations.findLast(({ path: line }) => line.length > 1)?.path ?? [0];
  }

  /** How many positions the search is said to have: no more than it was asked for. */
  get #asked() {
    return Math.min(NODES, this.#trace.events);
  }

  get interface() {
    const title = 'Search';
    if (this.#phase !== 'run') {
      return { title, line: '', playing: false, bar: { value: 0, max: 1, label: '' }, canBack: false, canNext: false };
    }
    const s = this.#s(this.#time);
    const max = this.#asked;
    const { depth } = this.#tree.iterations[this.#iterationAt(this.#table.clock(s))];
    const value = Math.min(max, Math.floor(this.#table.clock(s)) + 1);
    const label = `${thousands(value)} position${value === 1 ? '' : 's'}`;
    return {
      title,
      line: `${label}, depth ${depth}`,
      playing: this.#playing && s < this.#table.end,
      bar: { value, max, label },
      canBack: s > 0,
      canNext: s < this.#table.end,
    };
  }

  play() {
    if (this.#phase !== 'run') return;
    const time = this.#time;
    if (this.#chosen >= 0) {
      this.#resume = true;
      this.close(time);
      return;
    }
    const s = this.#s(time);
    const isOver = s >= this.#table.end;
    if (isOver) this.#jump(0, true, time);
    else this.#jump(s, !this.#playing, time);
    if (this.#playing && this.#hand !== null) this.#land(PLAN.close);
  }

  back(time) {
    this.#toIteration(-1, time);
  }

  next(time) {
    this.#toIteration(1, time);
  }

  #toIteration(by, time) {
    if (this.#phase !== 'run') return;
    this.#dismiss(time);
    const { iterations } = this.#tree;
    const s = this.#s(time);
    let i = this.#iterationAt(this.#table.clock(s)) + by;
    // The first press goes back to the start of the one that is running.
    if (by < 0 && !this.#calm && s > this.#table.when(iterations[i + 1].from) + 1) i++;
    // Without motion an iteration is shown as it ended, and the last one ends with the search.
    if (i >= iterations.length - (this.#calm ? 1 : 0)) this.skip(time);
    else if (this.#calm) this.#jump(this.#table.when(Math.max(0, iterations[Math.max(0, i)].to - 1)), false, time);
    else this.#jump(i <= 0 ? 0 : this.#table.when(iterations[i].from), true, time);
  }

  seek(value, time) {
    if (this.#phase !== 'run') return;
    this.#dismiss(time);
    if (value >= this.#asked) this.skip(time);
    else this.#jump(this.#table.when(Math.max(0, value - 1)), false, time);
  }

  /** Straight to the finished tree. */
  skip(time) {
    if (this.#phase !== 'run') return;
    this.#dismiss(time);
    this.#jump(this.#finished(), true, time);
  }

  // ---- The board ----

  /**
   * What belongs on the board at `s`: the position of a node, how long the
   * pieces take to it, and how long their streak stays; `lift` is a node whose
   * move is about to be played.
   */
  #boardAt(s) {
    const { at, last, lift, go, slide, back, home, streak } = PLAN.tries;
    const { end } = PLAN;
    const after = s - this.#table.end;
    if (after >= 0) {
      const best = this.#bestLine()[1] ?? 0;
      if (after >= end.play) return { node: best, seconds: end.slide, streak };
      return { node: 0, lift: after >= end.lift ? best : 0, seconds: end.settle, streak: 0 };
    }
    const k = at.findLastIndex((start) => s >= start);
    if (k < 0) return { node: 0, seconds: home, streak: 0 };
    if (k < this.#tries.length) {
      const gap = k + 1 < this.#tries.length ? at[k + 1] - at[k] : last;
      const u = (s - at[k]) / gap;
      if (u < 1) {
        const node = this.#tries[k];
        if (u >= go && u < back) return { node, seconds: slide * gap, streak };
        return { node: 0, lift: u >= lift && u < go ? node : 0, seconds: home * gap, streak: 0 };
      }
    }
    const { rate, flight, share, streak: trail } = PLAN.chase;
    const pace = this.#table.pace(s);
    const seconds = clamp(share / pace, ...flight);
    return { node: this.#nodeInSearch(Math.floor(s * rate)), seconds, streak: clamp(share / pace, ...trail) };
  }

  /** The node the engine is at, or one it is under, a few plies deep: one for every slot of PLAN.chase.rate. */
  #nodeInSearch(slot) {
    if (slot === this.#searched.slot) return this.#searched.node;
    const { rate, plies: [least, most] } = PLAN.chase;
    const { node: nodeOf, parent, ply } = this.#tree;
    const pick = (number, deepest) => {
      const event = clamp(Math.floor(this.#table.clock(number / rate)), 0, this.#trace.events - 1);
      let node = nodeOf[event];
      while (ply[node] > deepest) node = parent[node];
      return node;
    };
    const own = (number) => least + Math.floor(hash(number, 7) * (most - least + 1));
    let node = pick(slot, own(slot));
    if (node === pick(slot - 1, own(slot - 1))) node = pick(slot, most);
    this.#searched = { slot, node };
    return node;
  }

  /** The position of a node, the move that led there and the position before it. */
  #place(node) {
    const known = this.#places.get(node);
    if (known) return known;
    const { parent, move: moves } = this.#tree;
    const { position: before } = this.#place(parent[node]);
    let place;
    if (moves[node] === 0) {
      const position = before.clone();
      position.stm ^= 1;
      position.ep = -1;
      place = { position, move: null, before };
    } else {
      const move = moveOf(before, moves[node]);
      place = { position: before.play(move), move, before };
    }
    this.#places.set(node, place);
    return place;
  }

  /** The nodes from the root to a node, both included. */
  #pathTo(node) {
    const nodes = [node];
    while (nodes[0] !== 0) nodes.unshift(this.#tree.parent[nodes[0]]);
    return nodes;
  }

  /** An open node is reached move by move from where the two lines part; the search itself is shown as it runs. */
  #playBoard(s, time) {
    if (this.#chosen < 0) {
      const { node, lift = 0, seconds, streak } = this.#boardAt(s);
      this.#goal = node;
      this.#way = [];
      if (node !== this.#standing) this.#showNode(node, { time, seconds, streak });
      const square = lift && !this.#calm ? this.#place(lift).move.from : -1;
      if (square === this.#lifted) return;
      this.#lifted = square;
      this.#small.lift(square);
      if (square >= 0) this.#small.shine([square], time, 0.6);
      return;
    }
    if (this.#chosen !== this.#goal) {
      this.#goal = this.#chosen;
      const here = this.#pathTo(this.#standing);
      const there = this.#pathTo(this.#goal);
      let shared = 0;
      while (shared < here.length && here[shared] === there[shared]) shared++;
      const back = here.length > shared ? [here[shared - 1]] : [];
      this.#way = this.#calm ? [this.#goal] : [...back, ...there.slice(shared)];
      this.#stepEvery = Math.min(PLAN.walk.step, PLAN.walk.whole / this.#way.length);
      this.#stepAt = time;
    }
    if (!this.#way.length || time < this.#stepAt) return;
    const node = this.#way.shift();
    this.#stepAt = time + this.#stepEvery;
    if (node !== this.#standing) this.#showNode(node, { time, seconds: PLAN.walk.slide * this.#stepEvery, streak: PLAN.tries.streak });
  }

  #showNode(node, { time, seconds, streak }) {
    const { parent } = this.#tree;
    const from = this.#standing;
    const slow = seconds > PLAN.chase.flight[0] * 2;
    let move = null;
    if (slow && parent[node] === from) ({ move } = this.#place(node));
    else if (slow && parent[from] === node && this.#place(from).move) move = reversed(this.#place(from).move);
    const forward = move && parent[node] === from;
    if (move && move.from === this.#lifted) move = { ...move, lifted: true };
    this.#lifted = -1;
    this.#small.show(this.#place(node).position, { time, seconds: this.#calm ? 0.2 : seconds, move, life: this.#calm ? 0 : streak });
    // Both squares stay lit until the piece has been there for a moment.
    if (forward) this.#small.shine([move.from, move.to], time, seconds + 0.6);
    this.#standing = node;
  }

  // ---- The camera ----

  get #aspect() {
    const { cssWidth, cssHeight } = this.#app.galaxy;
    return cssWidth / cssHeight;
  }

  #pose(time) {
    return viewAt(this.#view, time);
  }

  /** From here on the camera belongs to `base`, a function of the time; the view it leaves goes on meanwhile. */
  #turn(base, seconds) {
    this.#view = { base, blend: this.#calm || !(seconds > 0) ? null : { from: this.#view, start: this.#time, seconds } };
  }

  /** The closest view of some points from a direction, in the part of the picture that nothing covers. */
  #framing(points, { azimuth, elevation }, { left, right = 0, bottom = 0 } = {}) {
    const [start, top, end, below] = this.#aspect < 0.8 ? VIEW.tall.margins : VIEW.margins;
    // Above a panel there is less room to give away.
    const low = bottom > 0 ? bottom + VIEW.margins[3] : below;
    // `fit` counts on a 16:9 picture.
    const wide = (this.#aspect * 9) / 16;
    const side = (margin) => 0.5 - (0.5 - margin) * wide;
    const { fov, aperture } = VIEW;
    return fit({ azimuth, elevation, fov, aperture, wide: 0 }, { points, room: [side(left ?? start), top, side(end + right), low] });
  }

  /** Room around the root, so that a first line is a third of the picture high. */
  #room(tries) {
    const { height, usual, room } = VIEW.line;
    const lengths = tries.map((node) => length(sub(this.#nodeAt(node), ROOT))).sort((a, b) => a - b);
    const [, top, , low] = VIEW.margins;
    return (clamp(lengths[lengths.length >> 1] ?? usual, ...room) / height) * (0.5 - (top + low) / 2);
  }

  /** The way through the search: the camera keeps what there is of the tree in the picture and goes round it, from the fan of the first moves to the side. */
  #makeFlight() {
    const aspect = this.#aspect;
    const isTall = aspect < 0.8;
    const { first, last } = isTall ? VIEW.tall : VIEW;
    const pose = (nodes, k, radius) => {
      const angles = { azimuth: mix(first.azimuth, last.azimuth, k), elevation: mix(first.elevation, last.elevation, k) };
      const room = [0, 1, 2].flatMap((axis) => [-1, 1].map((way) => ROOT.with(axis, ROOT[axis] + way * radius * (1 - k))));
      return poseOf(this.#framing([...room, ...nodes], angles, { left: isTall ? undefined : mix(VIEW.beside, VIEW.margins[0], k) }));
    };
    const waiting = pose([ROOT], 0, this.#room([]));
    if (!this.#table) return { aspect, at: () => [...waiting] };

    const { step, calm, begin } = PLAN.growth;
    const radius = this.#room(this.#tries);
    const from = this.#singlesEnd();
    const { end } = this.#table;
    let far = 0;
    const poses = this.#grown.map((nodes, i) => {
      const next = pose(nodes, clamp((i * step - from) / Math.max(end - from, step), 0, 1), radius);
      far = next[DISTANCE] = Math.max(far, next[DISTANCE]);
      return next;
    });
    // Time to come to rest.
    const rest = Math.ceil((4 * calm) / step);
    const fly = curve(even([...poses, ...Array.from({ length: rest }, () => poses.at(-1))], calm / step).flat(), waiting.length);
    const at = (s) => mixPose(waiting, fly(s / step), quintic(s / begin));
    return { aspect, at };
  }

  #flightPose(time) {
    if (this.#flight?.aspect !== this.#aspect) this.#flight = this.#makeFlight();
    const s = Math.max(0, (this.#table ? this.#s(time) : 0) + this.#behind(time));
    const pose = this.#flight.at(s);
    return this.#breathe(pose, time);
  }

  // ---- The flight through the tree ----

  /** Once a frame: takes off when nobody has touched anything for long enough, and flies again after a rest. */
  #flyOn(time) {
    if (this.#flight?.aspect !== this.#aspect) return;
    const round = this.#askFlight();
    if (!round || this.#s(time) < this.#table.end) return;
    const flown = this.#flown;
    if (flown) {
      // Where one round ends the next begins, and nothing moves.
      if (time >= flown.start + flown.round.seconds) Object.assign(flown, { start: time, round });
      return;
    }
    const { play, slide } = PLAN.end;
    const isOver = this.#s(time) >= this.#table.end + play + slide + PLAN.flight.after;
    if (!isOver || this.#chosen >= 0 || time < this.#touched + PLAN.idle) return;
    let at = 0;
    if (this.#touched > -Infinity) {
      // From where the visitor has left the camera, on from the nearest place on the way.
      const pose = this.#pose(time);
      const eye = eyeOf(pose);
      let least = Infinity;
      for (let t = 0; t < round.seconds; t += 0.5) {
        const place = round.at(t);
        const turn = place.azimuth - pose[AZIMUTH];
        const off = length(sub(place.eye, eye)) + 2 * Math.abs(turn - 2 * Math.PI * Math.round(turn / (2 * Math.PI))) + 2 * Math.abs(place.elevation - pose[ELEVATION]);
        if (off >= least) continue;
        least = off;
        at = t;
      }
    }
    const next = { since: time, start: time - at, round };
    this.#hand = null;
    this.#flown = next;
    this.#turn((t) => this.#flownPose(next, t), at > 0 ? PLAN.flight.rejoin : PLAN.flight.join);
  }

  /** The flight for this shape of the picture, from the view of the whole and back to it; null until the worker has it. */
  #askFlight() {
    const key = this.#aspect.toFixed(2);
    if (!this.#flights.has(key)) {
      const pose = this.#flight.at(Infinity);
      const whole = { eye: eyeOf(pose), target: pose.slice(0, 3) };
      this.#flights.ask(key, { seed: 1, from: whole, to: whole, lens: { fov: VIEW.fov, aspect: this.#aspect } });
    }
    return this.#flights.get(key);
  }

  #flownPose({ start, round }, time) {
    const { eye, azimuth, elevation, roll, focus, inside, fov } = round.at(time - start);
    const flat = focus * Math.cos(elevation);
    const target = [eye[0] - flat * Math.sin(azimuth), eye[1] - focus * Math.sin(elevation), eye[2] - flat * Math.cos(azimuth)];
    return this.#breathe([...target, azimuth, elevation, Math.log(focus), fov, VIEW.aperture, roll], time, 1 - inside);
  }

  /** The end of a flight, or of the visitor's turn: back to the camera's own way. */
  #land(seconds) {
    this.#flown = null;
    this.#hand = null;
    this.#turn((t) => this.#flightPose(t), seconds);
  }

  /** How much of the board a flight inside the tree hides. */
  #veiled(time) {
    const flown = this.#flown;
    if (flown) {
      const value = flown.round.at(time - flown.start).inside * quintic((time - flown.since) / PLAN.flight.join);
      this.#veil = { value, time };
      return value;
    }
    return this.#veil.value * (1 - quintic((time - this.#veil.time) / PLAN.flight.veil));
  }

  // ---- Where the board is seen ----

  /** How a camera sees the board at its own place, as a seat of search-board.js. */
  #seatIn(pose) {
    const { right, up, forward } = axesOf(pose);
    const way = sub(BOARD.centre, eyeOf(pose));
    const depth = Math.max(1, dot(way, forward));
    const tall = depth * Math.tan((pose[FOV] * DEG) / 2);
    return { azimuth: pose[AZIMUTH], elevation: pose[ELEVATION], x: dot(way, right) / tall / this.#aspect, y: dot(way, up) / tall, depth, lens: 0 };
  }

  /** The small one at the lower left. */
  #smallSeat(pose) {
    const { cssWidth, cssHeight } = this.#app.galaxy;
    const { rem } = this.#app.ui;
    const { width, height, left, above } = this.#aspect < 0.8 ? SMALL.tall : SMALL.wide;
    const bottom = Math.max((above * rem) / cssHeight, this.#cover.at(this.#time) + rem / cssHeight);
    const size = mix(1, SMALL.shrunk, this.#outgrown(this.#time));
    return seatFor(
      { left: (left * rem) / cssWidth, bottom, width: size * width, height: size * height },
      { azimuth: SMALL.azimuth * DEG, elevation: SMALL.elevation * DEG, tall: Math.tan((pose[FOV] * DEG) / 2), aspect: this.#aspect },
    );
  }

  /** How far the tree has outgrown the board, 0..1, but not while the board plays the best move. */
  #outgrown(time) {
    if (!this.#table) return 0;
    const { end } = PLAN;
    const s = Math.max(0, this.#s(time) + this.#behind(time));
    const after = s - this.#table.end;
    const played = end.play + end.slide + end.still;
    const shown = ramp(end.board, after) * (1 - ramp([played, played + PLAN.outgrow], after));
    return ramp([this.#singlesEnd(), this.#table.end], s) * (1 - shown) * (1 - this.#studied.at(time));
  }

  #seatBoard(pose, time) {
    const { board, director } = this.#app;
    const { grow, seconds } = PLAN.leave;
    const leaving = this.#phase === 'leave';
    const passed = time - (leaving ? this.#start : this.#entered);
    const to = leaving ? this.#seatIn(poseOf(director.update(time))) : this.#smallSeat(pose);
    const k = this.#calm ? 1 : leaving ? ramp([grow[0], seconds], passed) : quintic(passed / PLAN.arrive);
    const from = this.#before;
    const seat = {};
    for (const part of ['elevation', 'x', 'y', 'lens']) seat[part] = mix(from[part], to[part], k);
    const turn = to.azimuth - from.azimuth;
    seat.azimuth = from.azimuth + k * (turn - 2 * Math.PI * Math.round(turn / (2 * Math.PI)));
    seat.depth = from.depth * (to.depth / from.depth) ** k;
    this.#seat = seat;
    board.light = mix(from.light, leaving ? 1 : SMALL.light * (1 - this.#veiled(time)), k);
    this.#small.seat(seat, this.#camera, this.#aspect);
  }

  #breathe(pose, time, amount = 1) {
    if (this.#calm) return pose;
    const wave = ([size, period], shift) => amount * DEG * size * Math.sin((2 * Math.PI * time) / period + shift);
    pose[AZIMUTH] += wave(PLAN.breathing.azimuth, 0);
    pose[ELEVATION] += wave(PLAN.breathing.elevation, 1);
    return pose;
  }

  /** The way to the open node and its replies, from about where the camera is. */
  #chosenPose() {
    const nodes = this.#pathTo(this.#chosen);
    const { start, list } = this.#layout.children;
    nodes.push(...list.subarray(start[this.#chosen], start[this.#chosen + 1]));
    const now = this.#pose(this.#time);
    const angles = {
      azimuth: now[AZIMUTH] / DEG,
      elevation: clamp(now[ELEVATION] / DEG, ...VIEW.elevations),
    };
    const pose = poseOf(this.#framing(nodes.map((node) => this.#nodeAt(node)), angles, this.#app.ui.cover));
    pose[DISTANCE] = Math.max(pose[DISTANCE], Math.log(VIEW.nearest));
    return pose;
  }

  #frameChosen() {
    this.#chosenAspect = this.#aspect;
    const pose = this.#chosenPose();
    this.#cover.to(this.#app.ui.cover.bottom, this.#time, this.#calm);
    this.#studied.to(1, this.#time, this.#calm);
    this.#turn((t) => this.#breathe([...pose], t), PLAN.open);
  }

  #leavingPose(time) {
    const { from, at } = this.#leaving;
    const { come, away } = PLAN.leave;
    const passed = time - this.#start;
    const near = [...from];
    at.forEach((x, k) => (near[k] = x));
    near[DISTANCE] = Math.min(from[DISTANCE], Math.log(VIEW.nearest));
    const { director } = this.#app;
    director.aspect = this.#aspect;
    return mixPose(mixPose(from, near, quintic(passed / come)), poseOf(director.update(time)), ramp(away, passed));
  }

  /** The visitor takes the camera from wherever it is; what it was doing runs out within a moment. */
  #grab(time) {
    if (this.#phase !== 'run') return false;
    const director = this.#director;
    if (this.#hand === null) {
      const pose = this.#pose(time);
      const step = 1 / 60;
      const before = this.#pose(time - step);
      const speed = [0, 1, 2, AZIMUTH, ELEVATION].map((c) => [c, this.#calm ? 0 : (pose[c] - before[c]) / step]);
      // The director does not look up from below the floor.
      const least = -4 * DEG;
      const under = Math.min(0, pose[ELEVATION] - least);
      const level = pose.with(ELEVATION, pose[ELEVATION] - under);
      director.shot({ eye: eyeOf(level), target: pose.slice(0, 3), fov: pose[FOV], aperture: pose[APERTURE], wide: 0 }, { time, seconds: 0 });
      director.update(time);
      this.#flown = null;
      this.#view = {
        base: (t) => {
          const now = poseOf(director.update(t));
          const u = Math.max(0, t - time);
          for (const [c, v] of speed) now[c] += (v * (1 - Math.exp(-3 * u))) / 3;
          now[ELEVATION] += under * (1 - quintic(u / 3));
          now[ROLL] = pose[ROLL] * (1 - quintic(u / 2));
          return now;
        },
        blend: null,
      };
    }
    this.#hand = this.#touched = time;
    return true;
  }

  orbit(dx, dy, time) {
    if (!this.#grab(time)) return false;
    this.#director.orbit(dx, dy);
    return true;
  }

  wheel(pixels, time) {
    if (!this.#grab(time)) return false;
    this.#director.zoom(pixels);
    return true;
  }

  // ---- Pointer, keys and the panel ----

  /** Nodes can be named and opened while nothing runs: neither the search nor a flight. */
  #isStill(time) {
    return this.#phase === 'run' && !this.#flown && !(this.#playing && this.#s(time) < this.#table.end);
  }

  point(x, y, time) {
    this.#pointer = this.#phase === 'run' && x !== null ? { x, y, looked: time } : null;
    this.#hover(this.#pointer && this.#isStill(time) ? this.#pick(x, y, time) : -1);
    return this.#hovered >= 0;
  }

  press(x, y, time, byTouch = false) {
    if (this.#phase !== 'run') return false;
    const node = !this.#isStill(time) ? -1 : byTouch ? this.#pick(x, y, time) : this.#hovered;
    this.#touched = time;
    if (node >= 0) this.#open(node, time);
    else if (this.#chosen >= 0) this.close(time);
    else if (this.#flown) this.#grab(time);
    else return false;
    return true;
  }

  key({ key }, time) {
    if (this.#phase !== 'run' || ['Shift', 'Control', 'Alt', 'Meta', 'Tab'].includes(key)) return false;
    this.#touched = time;
    if (this.#flown) this.#grab(time);
    else if (key === ' ') this.play();
    else if (key === 'ArrowLeft') this.back(time);
    else if (key === 'ArrowRight') this.next(time);
    else if (key === 'Escape' && this.#chosen >= 0) this.close(time);
    else if ((key === 'Escape' || key === 'Enter') && this.#s(time) < this.#table.end) this.skip(time);
    else return false;
    return true;
  }

  #pick(x, y, time) {
    const { ui, galaxy } = this.#app;
    const { right, bottom } = ui.cover;
    if (x > galaxy.cssWidth * (1 - right) || y > galaxy.cssHeight * (1 - bottom)) return -1;
    return this.#picture.pick(x, y, this.#camera, time)?.node ?? -1;
  }

  #hover(node) {
    this.#hovered = node;
    if (node >= 0) return;
    this.#app.ui.tip(null);
    this.#app.ui.ring(null);
  }

  /** Ring and label stay with their node; under a pointer at rest another one may come to lie. */
  #pointOut(time) {
    if (!this.#isStill(time)) {
      if (this.#hovered >= 0) this.#hover(-1);
      return;
    }
    const { galaxy, ui } = this.#app;
    const where = (node) => galaxy.project(this.#picture.nodePosition(node), this.#camera);
    const pointer = this.#pointer;
    if (pointer && time - pointer.looked > PLAN.look) {
      pointer.looked = time;
      const at = this.#hovered >= 0 && where(this.#hovered);
      if (!at || !at.visible || Math.hypot(at.x - pointer.x, at.y - pointer.y) > 14) this.#hover(this.#pick(pointer.x, pointer.y, time));
    }
    if (this.#hovered < 0) return;
    const at = where(this.#hovered);
    if (!at.visible) {
      this.#hover(-1);
      return;
    }
    ui.ring(at, 0);
    ui.tip([`${this.#nameOf(this.#hovered)}\u2002`, scoreText(this.#tree.score[this.#hovered])], at, { beside: 14 });
  }

  #open(node, time) {
    if (this.#chosen < 0) {
      const playing = this.#playing;
      this.#jump(this.#s(time), false, time);
      this.#resume = playing;
    }
    this.#chosen = node;
    this.#flown = null;
    this.#hover(-1);
    this.#pointer = null;
    this.#picture.focus(node, time);
    this.#app.ui.node(this.#describe(node));
    this.#hand = null;
    this.#frameChosen();
  }

  close(time) {
    if (this.#phase !== 'run' || this.#chosen < 0) return;
    const resume = this.#resume;
    this.#touched = time;
    this.#dismiss(time);
    if (resume) this.#jump(this.#from, true, time);
  }

  #dismiss(time) {
    if (this.#chosen < 0) return;
    this.#chosen = -1;
    this.#resume = false;
    this.#picture.focus(-1, time);
    this.#app.ui.node(null);
    this.#cover.to(0, time, this.#calm);
    this.#studied.to(0, time, this.#calm);
    this.#land(PLAN.close);
  }

  /** "Rd6"; worked out when it is asked for. */
  #sanOf(node) {
    const place = this.#place(node);
    place.san ??= place.move ? place.before.moveSan(place.move) : 'pass';
    return place.san;
  }

  /** "24. Rd6", "24... Nd5" */
  #nameOf(node) {
    if (node === 0) return 'This position';
    const { full, stm } = this.#place(this.#tree.parent[node]).position;
    return `${full}${stm ? '...' : '.'} ${this.#sanOf(node)}`;
  }

  /** The moves that lead to a node: "24. Rd6 Nd5 25. Nxd5". */
  #lineTo(node) {
    return this.#pathTo(node).slice(1).map((step, i) => {
      const { stm } = this.#place(this.#tree.parent[step]).position;
      return i === 0 || stm === 0 ? this.#nameOf(step) : this.#sanOf(step);
    }).join(' ');
  }

  #describe(node) {
    const { score, outcome, flags, best, move } = this.#tree;
    const { position } = this.#place(node);
    const link = { text: 'Open in the network', press: () => this.#app.enter('network') };
    const isMate = Math.abs(score[node]) > MATE;
    const state = outcome[node] === OUTCOME.stopped ? [] : [scoreText(score[node])];
    if (node === 0) {
      return { title: [this.#nameOf(0)], state, value: null, about: ['The search starts here.'], now: [], sources: [], link };
    }

    let what;
    if (best[node]) what = 'Part of the best line.';
    else if (move[node] === 0) what = `A test: ${SIDES[position.stm ^ 1]} gives up a move.`;
    else if (outcome[node] === OUTCOME.refuted) what = 'Cut off: one reply was too good.';
    else if (outcome[node] === OUTCOME.notEnough) what = 'No good reply was found.';
    else if (outcome[node] === OUTCOME.stopped) what = 'The search ended here.';
    else if (outcome[node] === OUTCOME.rule) what = isMate ? 'Checkmate.' : 'A draw.';
    else what = 'Searched. Another move was better.';
    // A search that was cut off only knows a limit; from White's side it depends on who was to move.
    if (!isMate && (outcome[node] === OUTCOME.refuted || outcome[node] === OUTCOME.notEnough)) {
      const least = (outcome[node] === OUTCOME.refuted) === (position.stm === 0);
      state.push(least ? ' or more' : ' or less');
    }
    // In check every reply counts, not only captures.
    const onlyCaptures = flags[node] & FLAG.quiescence && !position.inCheck() && outcome[node] !== OUTCOME.rule;
    return {
      title: [this.#nameOf(node)],
      state,
      value: null,
      about: [this.#lineTo(node)],
      now: [onlyCaptures ? `${what} Only captures were searched from here.` : what],
      sources: [],
      link,
    };
  }

  // ---- Sound ----

  #hear(event) {
    this.#app.hear((sound, now) => sound.search({ ...event, time: now }));
  }

  #pan(point) {
    const { galaxy } = this.#app;
    return clamp((2 * galaxy.project(point, this.#camera).x) / galaxy.cssWidth - 1, -1, 1);
  }

  /** What happened since the last frame, thinned out: at full speed thousands of positions pass in one. */
  #sing(s, clock, time) {
    const { s: before, clock: from } = this.#heard;
    this.#heard = { s, clock };
    if (!this.#playing || s <= before || before >= this.#table.end) return;
    const { sound } = PLAN;
    const { iterations, first, node: nodeOf, ply, score } = this.#tree;
    const { left, parent, outcome, events } = this.#trace;
    const passed = (event) => event > from && event <= clock;
    const panOf = (node) => this.#pan(this.#picture.nodePosition(node));

    if (s >= this.#table.end) {
      this.#hear({ type: 'end', x: 0, strength: 1 });
      return;
    }
    const change = this.#changes.find(({ event }) => passed(event));
    if (change) {
      this.#hear({ type: 'best', x: panOf(change.node), strength: 0.5 + 0.5 * Math.tanh(iterations[change.iteration].score / 400) });
    }
    const wave = iterations.findLastIndex((iteration) => passed(iteration.from));
    if (wave > 0 && time >= this.#next.iteration) {
      this.#next.iteration = time + sound.iteration;
      this.#hear({ type: 'iteration', x: this.#pan(ROOT), strength: (wave + 1) / iterations.length });
    }

    const last = Math.min(events - 1, Math.floor(clock));
    if (time < this.#next.any || last <= from) return;
    if (time >= this.#next.cut) {
      // Every search that ended when the last position but one had been looked at.
      let cut = -1;
      for (let event = last - 1; event > 0 && event < events && left[event] <= last; event = parent[event]) {
        if (outcome[event] === OUTCOME.refuted) cut = event;
      }
      if (cut >= 0) {
        this.#next.cut = time + sound.cut * (0.6 + hash(cut, 5));
        this.#next.any = time + sound.gap;
        this.#hear({ type: 'cut', x: panOf(nodeOf[cut]), strength: Math.log(left[cut] - cut + 1) / Math.log(events + 1) });
        return;
      }
    }
    for (let event = last; event > from && event > last - 40; event--) {
      const node = nodeOf[event];
      if (first[node] !== event) continue;
      this.#next.any = time + sound.gap + sound.spread * hash(event, 6);
      this.#hear({ type: 'try', x: panOf(node), strength: Math.min(1, ply[node] / 16) });
      return;
    }
  }
}
