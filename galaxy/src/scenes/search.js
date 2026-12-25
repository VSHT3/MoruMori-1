// The scene Search: the network shrinks to one point, and from it grows the tree
// of a real search. What is drawn at a moment follows from `s`, the seconds since
// the first line; the timetable below turns them into the engine's own clock,
// the number of positions it has entered.

import { Camera, Director, cross, dot, fit, length, normalize, quintic, sub } from '../camera.js';
import { SEED_SOURCES, SeedPass } from '../gl/seed.js';
import { TREE_SOURCES, TreePass, valueTint } from '../gl/tree.js';
import { compileAhead, hash } from '../gl/util.js';
import { evaluate, signal } from '../net.js';
import { BOARD, SCORE, nodeIds, placeNodes } from '../scene.js';
import { SearchEngine } from '../search/engine.js';
import { lay } from '../search/lay.js';
import { ROOT } from '../search/layout.js';
import { FLAG, OUTCOME, parseTrace } from '../search/trace.js';
import { SIDES, number, signed, squareName } from '../ui.js';
import { Flights, curve, even } from './flight.js';
import { NUMBER_SOURCES, NumberPass } from './numbers.js';
import { SEARCH_BOARD_SOURCES, SearchBoard, seatFor } from './search-board.js';

/** What a button on the page may say. */
export const SEARCH_LABEL = 'Search this position';

/** All timings, in seconds unless it says otherwise. */
export const PLAN = {
  fold: 1.6, // the network falls into the point
  arrive: 2.4, // the camera's way there
  breath: 0.35, // before the search is laid out; the picture stands still
  kindle: 0.5, // the orb at the root of the tree takes the place of the point

  // The first tries, one by one. On the board the piece is lifted, goes, and is
  // back before the next try: in parts of the time from one try to the next, but
  // never slower than `slowest` seconds.
  tries: { at: [1.7, 7.9, 10.9, 12.8, 14.0, 15.0], last: 1.2, lift: 0.03, go: 0.16, slide: 0.36, back: 0.72, home: 0.2, slowest: 0.75, streak: 0.4 },

  // What happens at the end of each of these lines, in seconds from its start:
  // the line grows, the network opens there, the lightning runs through it and
  // reaches the point, which has its `value` from then on, the network folds into
  // the point again, and the value runs back to the root. `size` is the network's length in scene units, `number` the height
  // of its value in CSS pixels.
  runs: [
    { grow: 0.95, open: [1.1, 2.15], front: [2.05, 3.4], value: 3.0, fold: [3.65, 4.3], back: [4.75, 5.9], size: 1.3, number: 30, beside: 36 },
    { grow: 0.6, open: [0.5, 1.05], front: [0.95, 1.75], value: 1.5, fold: [1.85, 2.3], back: [2.4, 3.1], size: 0.68, number: 27, beside: 24 },
    { grow: 0.45, open: [0.36, 0.7], front: [0.62, 1.15], value: 1.0, fold: [1.2, 1.5], back: [1.55, 2.1], size: 0.48, number: 24, beside: 20 },
    { grow: 0.35, open: [0.28, 0.5], front: [0.42, 0.75], value: 0.65, fold: [0.75, 0.95], back: [0.95, 1.4], size: 0.3, number: 18, beside: 15 },
    { grow: 0.3, open: [0.24, 0.44], front: [0.36, 0.66], value: 0.58, fold: [0.64, 0.82], back: [0.82, 1.25], size: 0.27, number: 17, beside: 15 },
    { grow: 0.3, open: [0.24, 0.44], front: [0.36, 0.66], value: 0.58, fold: [0.64, 0.82], back: [0.82, 1.25], size: 0.27, number: 17, beside: 15 },
  ],
  // Meanwhile the camera goes with the first branch until its network is in the middle, and back; the board steps back.
  visit: { from: 1.2, until: 4.65, dim: 0.65, ease: 1.2 },
  numbers: { rise: 0.4, calm: 0.9, first: 3, stay: [-0.2, 1.0], glimmer: [1.1, 1.7] }, // the first ones stay until so long after the last single try, the others so long after their value; `calm`: for the root when a value has reached it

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

  end: { dark: 2.5, settle: 0.4, board: [0.15, 0.95], lift: 0.95, play: 1.25, slide: 0.8 },
  // The flight through the tree, see flight.js: it begins so long after the best move has been played, or after the
  // visitor's last touch, and takes over from where the camera stands within `join`, from the middle of nowhere within `rejoin`.
  // The board goes within `alone` as the camera sets off, and is back `back` seconds before and after it has come to rest.
  flight: { after: 2.5, join: 2, rejoin: 7, alone: 0.8, back: [-2.2, 0.2], veil: 1.5 }, // veil: for the board to come back when the visitor takes over inside
  // The film has no best move on the small board: so long after the last position the flight begins, and takes over within `join`.
  // At its end the network opens out of the orb ahead as it did at the first branch, `size` scene units long, lightning runs through
  // it, and from `large` on it grows to its full size while the camera goes back to the view of the page.
  film: {
    after: 0, join: 2.6,
    leave: { seconds: 7, come: 2.6, away: [2.7, 7], dim: [0.3, 1.8], grow: [0, 0], open: [0.3, 1.7], front: [1.5, 2.8], swap: [2.7, 3.5], large: [2.7, 6.8], size: 1.3, round: 0.8 },
  },
  breathing: { azimuth: [1.5, 71], elevation: [0.5, 53] }, // degrees, period

  open: 1.8, // the camera's way to a node
  close: 1.8,
  outgrow: 1.5, // the board gets small again
  walk: { step: 0.4, whole: 2.4, slide: 0.85 }, // the board plays its way to a node; `slide` is a part of a step
  follow: 2.6, // per second: how fast the camera follows a jump in time
  idle: 20, // after the visitor's last touch the camera takes over

  // The node comes near, then opens into the network.
  leave: { seconds: 3.6, come: 1.5, away: [0.75, 3.6], dim: [0.3, 1.5], grow: [0.9, 3.5], point: 0.35 },

  // How near the first runs are; least times between two of a kind; so long before the best move lands its sound is asked for.
  sound: { near: [1, 0.7, 0.5, 0.25, 0.25, 0.25], gap: 0.072, cut: 0.32, iteration: 0.45, twin: 2.5, land: 0.3 },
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
  line: { height: 0.34, usual: 0.85, room: [0.6, 1.5], near: 0.75 }, // a first line is so high in the picture; its usual length; what it may count as; how much of that room there is around the root at the very first
  margins: [0.15, 0.04, 0.03, 0.14], // left, top, right, bottom
  closer: 0.17, // logarithm of the distance, half way through the search
  // Where the camera looks at the first network, from its sun: so much of its size outwards and down, and how high the picture is then.
  visit: { shift: [0.5, 0.14], height: 1.25 },
  round: -18, // so far before that direction it starts, and goes round the first networks meanwhile
  beside: 0.21, // the left one at first, so that the small tree grows beside the board
  // At first every line is in the picture. The large tree is larger than that: this part of its nodes may stand outside, in every
  // direction, once there are so many; only the best line and limbs with this part of all nodes on them have to be inside.
  outside: [0.6, 500], limb: 0.08,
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

const OPENING_SEED = PLAN.runs.length; // the number of the network that opens at the end of the film's flight
const DEG = Math.PI / 180;
const MATE = 9000; // scores beyond this are mates
const clamp = (x, low, high) => Math.min(high, Math.max(low, x));
const mix = (a, b, k) => a + (b - a) * k;
const ramp = ([from, to], x) => quintic((x - from) / (to - from));
const thousands = (n) => n.toLocaleString('en-US');
const nextFrame = () => new Promise((done) => requestAnimationFrame(() => done()));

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
  const { at } = PLAN.tries;
  const times = [0];
  const clocks = [0];
  const put = (time, clock) => {
    times.push(time);
    clocks.push(Math.min(clock, count));
  };
  tries.forEach((event, k) => {
    put(at[k], event);
    // Until the network has folded again nothing else begins.
    put(at[k] + PLAN.runs[k].grow, event + 0.97);
    put(at[k] + PLAN.runs[k].fold[1], event + 0.97);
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
      times.length = clocks.length = 1 + 3 * tries.length;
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
  #film;
  #loading = null;
  #engine = null;
  #example = null; // the prepared Trace
  #picture = null; // the TreePass
  #small = null; // the SearchBoard
  #network = null; // { net, layout, links, scale } of the engine
  #seeds = null; // the SeedPass: the network at the ends of the first lines
  #numbers = null; // the NumberPass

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
  #sides = []; // on which side of its branch each number stands, -1 or 1
  #values = []; // what the network says there, in centipawns from White's side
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
  #next = { any: 0, cut: 0, iteration: 0, twin: 0 };
  #shimmers = false; // whether the sound of the thousands runs

  #entered = 0;
  #before = null; // the seat of the board when the phase began, and its light
  #seat = null; // where it is now, see seatFor
  #cover = new Eased(PLAN.open); // the part of the picture that a panel hides from below
  #studied = new Eased(PLAN.open); // 1 while a node is open: then the board has its full size
  #leaving = null; // { at, position, from, scale, light, tree, shown }

  /** `trace`: a search to show instead of the prepared one. With `film` everything is ready before enter(), and follows from the times alone. */
  constructor(app, { trace = null, film = false } = {}) {
    this.#app = app;
    this.#example = trace;
    this.#film = film;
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
    const { newest, galaxy } = this.#app;
    if (!this.#example) {
      const response = await fetch('assets/search/example.trace');
      if (!response.ok) throw new Error(`The server did not send assets/search/example.trace (${response.status}).`);
      this.#example = parseTrace(await response.arrayBuffer());
    }
    this.#network = newest;
    if (!this.#film) {
      await nextFrame();
      // The weights are views into the file as it came.
      this.#engine = new SearchEngine(newest.net.kingBuckets.buffer);
      if (this.#app.position.toFen() !== this.#example.fen) await this.#engine.ready;
    }
    // Everything from here on in pieces of less than a frame: the network is still on show.
    // Two programs at a time: all together would keep the graphics process from showing any frame.
    const sources = [...TREE_SOURCES, ...SEED_SOURCES, ...NUMBER_SOURCES, ...SEARCH_BOARD_SOURCES];
    for (let i = 0; i < sources.length; i += 2) await compileAhead(galaxy.gl, sources.slice(i, i + 2));
    this.#picture = new TreePass(galaxy.gl);
    this.#picture.hidden = true;
    galaxy.addPass(this.#picture, { light: true });
    await nextFrame();
    this.#seeds = new SeedPass(galaxy.gl);
    this.#seeds.setNet(newest.net, newest.layout, newest.links);
    galaxy.addPass(this.#seeds, { light: true });
    await nextFrame();
    this.#numbers = new NumberPass(galaxy.gl);
    galaxy.addPass(this.#numbers, { light: true });
    this.#small = new SearchBoard(this.#app.board, galaxy.gl);
    galaxy.addPass(this.#small);
    if (this.#film) {
      this.#trace = this.#example;
      this.#root = this.#app.Position.fromFen(this.#trace.fen);
      this.#places = new Map([[0, { position: this.#root, move: null, before: null }]]);
      for (const work of this.#workOn(this.#trace, await lay(this.#trace))) while (!this.#workAt(work));
      this.#makeFlightReady();
    } else await this.#useAll();
    onProgress(1);
  }

  /** Uses every program once, unseen, one for each frame: later that would hold up the picture. */
  async #useAll() {
    const { galaxy, position } = this.#app;
    const { net, scale } = this.#network;
    await nextFrame();
    this.#seeds.setSignal(0, signal(net, position, evaluate(net, position), scale));
    const uses = [this.#picture, this.#seeds, this.#numbers].flatMap((pass) => pass.firstUses().map((use) => [() => galaxy.scene, use]));
    uses.push(...this.#small.firstUses().map((use) => [() => galaxy.smooth ?? galaxy.scene, use]));
    for (const [target, use] of uses) {
      await nextFrame();
      // Whatever is there is drawn over before it is shown.
      galaxy.bind(target());
      galaxy.addLight();
      use();
    }
  }

  /** For the film: resolves when nothing is owed any more, for the present shape of the picture. */
  async settled() {
    await this.load();
    this.#makeFlightReady();
    await this.#flights?.arrived();
  }

  #makeFlightReady() {
    if (this.#flight?.aspect !== this.#aspect) this.#flight = this.#makeFlight();
    if (this.#flights) this.#askFlight();
  }

  /** For the film: when things happen, in seconds from enter(); `leave` is how long leave() takes. Known after settled(). */
  get schedule() {
    const start = PLAN.fold + PLAN.breath;
    const end = start + this.#table.end;
    const flight = end + PLAN.film.after;
    const [first] = PLAN.tries.at;
    return { fold: PLAN.fold, search: start, first: start + first, thousands: start + this.#singlesEnd(), end, flight, tip: flight + (this.#askFlight()?.arrives ?? 0), leave: PLAN.film.leave.seconds };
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
    const searchable = !this.#film && canSearch(position);
    this.#root = searchable ? position : this.#app.Position.fromFen(this.#example.fen);
    if (!searchable) board.setPosition(this.#root, { time, duration: PLAN.end.settle });
    if (!this.#film) this.#table = null;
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
    if (!this.#film) this.#flight = null;
    this.#flown = null;
    this.#touched = -Infinity;
    this.#veil = { value: 0, time };
    this.#leaving = null;

    this.#view = { base: (t) => poseOf(director.update(t)), blend: null };
    this.#turn((t) => this.#flightPose(t), PLAN.arrive);
    if (this.#film) this.#work = [() => this.#begin()];
    else this.#ask();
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
    const laid = trace === this.#laid?.trace ? null : await lay(trace);
    if (request !== this.#request) return;
    this.#work = [...this.#workOn(trace, laid), () => this.#begin()];
  }

  /** What there is to do before a search can be shown, in parts for one frame each: functions, or generators for several frames. `laid` as from lay(), or null if the picture has it. */
  #workOn(trace, laid) {
    const parts = laid ? [
      () => {
        this.#tree = laid.tree;
        this.#layout = laid.layout;
        this.#laid = { fen: this.#root.toFen(), trace };
      },
      ...this.#picture.setTreeInParts(laid.tree, laid.layout, laid.data),
    ] : [];
    return [...parts, () => this.#plan(), this.#grow(), () => this.#chooseSides(), ...PLAN.runs.map((_, k) => () => this.#askNetwork(k)), () => this.#planFlight()];
  }

  /** Does one part of it; true when it is done. */
  #workAt(work) {
    if (typeof work !== 'function') return work.next().done;
    work();
    return true;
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

    this.#searched = { slot: -1, node: 0 };
  }

  /** Has the flight worked out. */
  #planFlight() {
    if (this.#calm) return;
    const { count, parent, below } = this.#tree;
    this.#flights = new Flights({ count, parent, below, position: this.#layout.position, line: this.#bestLine() });
  }

  /** Each number stands on the side of its branch where the other ones are farther away, as seen at first. */
  #chooseSides() {
    const { first } = this.#aspect < 0.8 ? VIEW.tall : VIEW;
    const { forward, right, up } = axesOf([...ROOT, first.azimuth * DEG, first.elevation * DEG, 1]);
    const tips = this.#tries.map((node) => {
      const way = sub(this.#nodeAt(node), ROOT);
      return [dot(way, right), dot(way, up)];
    });
    this.#sides = tips.map(([x, y], k) => {
      const long = Math.max(Math.hypot(x, y), 1e-6);
      const free = [1, -1].map((side) => {
        const at = [x + (0.35 * side * y) / long, y - (0.35 * side * x) / long];
        return Math.min(Math.hypot(...at), ...tips.map((tip, other) => (other === k ? Infinity : Math.hypot(tip[0] - at[0], tip[1] - at[1]))));
      });
      // The first network lies across, to one side of its branch.
      if (k === 0) return dot(this.#outOf(0, forward, right), right) * y > 0 ? -1 : 1;
      return free[0] >= free[1] ? 1 : -1;
    });
  }

  /** Has the network score the position after one of the first tries, for its appearance there. */
  #askNetwork(k) {
    if (k >= this.#tries.length) return;
    const { net, scale } = this.#network;
    const { position } = this.#place(this.#tries[k]);
    const activity = evaluate(net, position);
    this.#seeds.setSignal(k, signal(net, position, activity, scale));
    this.#values[k] = activity.white;
  }

  /** Which way the network opens from one of the first points: as its branch runs, rather across the picture than away from the viewer; the first one lies as on the page. */
  #outOf(k, forward, right) {
    const along = normalize(sub(this.#nodeAt(this.#tries[k]), ROOT));
    if (k === 0) {
      const side = dot(along, right) > 0.35 ? 1 : -1;
      return normalize(along.map((x, c) => 0.25 * x + side * right[c]));
    }
    const depth = dot(along, forward);
    return normalize(along.map((x, c) => x - 0.75 * depth * forward[c]));
  }

  /** The first tries at `s`: the network opens at the end of the line, runs, folds into a point, and its value goes to the root. */
  #showRuns(s, pose) {
    const { at } = PLAN.tries;
    const { rise, first, stay, glimmer } = PLAN.numbers;
    const chase = this.#singlesEnd();
    const { forward, right, up } = axesOf(pose);
    const seeds = [];
    const numbers = [];
    this.#picture.firsts = this.#tries.map((node, k) => {
      const run = PLAN.runs[k];
      const cp = this.#values[k];
      const u = s - at[k];
      const place = this.#picture.nodePosition(node);
      const closed = ramp(run.fold, u);
      if (u > run.open[0] && u < run.fold[1] + 0.25) {
        seeds.push({
          i: k,
          at: place,
          size: run.size,
          out: this.#outOf(k, forward, right),
          open: ramp(run.open, u) * (1 - closed),
          front: 0.28 + 1.02 * clamp((u - run.front[0]) / (run.front[1] - run.front[0]), 0, 1),
          light: 1 - clamp((u - run.fold[1]) / 0.25, 0, 1),
          tint: valueTint(cp),
        });
      }
      const gone = k < first ? ramp([chase + stay[0], chase + stay[1]], s) : ramp([run.value + glimmer[0], run.value + glimmer[1]], u);
      const light = ramp([run.value, run.value + rise], u) * (1 - gone);
      // Across from the branch, where neither it nor the network is.
      const way = sub(place, ROOT);
      const [x, y] = [dot(way, right), dot(way, up)];
      const side = (this.#sides[k] * run.beside) / Math.max(Math.hypot(x, y), 1e-6);
      const [aside, above] = [side * y, -side * x];
      if (light > 0) numbers.push({ text: signed(cp / 100), at: place, size: run.number, beside: aside, above, colour: valueTint(cp), light });
      // On its way to the root, 0 to 1, and then the root calms down, to 2.
      const back = clamp((u - run.back[0]) / (run.back[1] - run.back[0]), 0, 1);
      const home = back * back * (3 - 2 * back) + clamp((u - run.back[1]) / PLAN.numbers.calm, 0, 1);
      return { node, value: cp, lit: closed, back: home };
    });
    this.#seeds.shown = seeds;
    this.#seeds.hidden = seeds.length === 0;
    this.#numbers.shown = numbers;
  }

  #singlesEnd() {
    return this.#tries.length ? PLAN.tries.at[this.#tries.length - 1] + PLAN.runs[this.#tries.length - 1].fold[1] : 0;
  }

  /**
   * The outermost nodes there are at every step of the time, to frame the tree
   * by. Of a large tree a few single nodes may stand outside; one that has
   * counted once stays, so what has to be in the picture only grows.
   */
  *#grow() {
    const { count, first } = this.#tree;
    const { position } = this.#layout;
    const { end, clock } = this.#table;
    const { step, ahead } = PLAN.growth;
    const bins = 128;
    const [part, many] = VIEW.outside;
    const { below } = this.#tree;
    const portion = 9000; // nodes for one frame
    const sides = [];
    for (const [i, way] of OUTWARDS.entries()) {
      if (i % 5 === 4) yield;
      let low = Infinity;
      let high = -Infinity;
      for (let node = 0; node < count; node++) {
        const far = way[0] * position[3 * node] + way[1] * position[3 * node + 1] + way[2] * position[3 * node + 2];
        if (far < low) low = far;
        if (far > high) high = far;
      }
      sides.push({ way, low, scale: (bins - 1) / Math.max(high - low, 1e-6), counts: new Uint32Array(bins), nodes: new Uint32Array(bins), held: 0, most: -1 });
    }
    const inside = new Set(this.#bestLine());
    for (let node = 1; node < count; node++) if (below[node] >= VIEW.limb * count) inside.add(node);
    this.#grown = [];
    let node = 0;
    for (let i = 0; i <= Math.ceil(end / step); i++) {
      const until = clock(Math.min(end, i * step + ahead));
      for (; node < count && first[node] <= until; node++) {
        if (node % portion === portion - 1) yield;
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
    // In the film to the exact moment, whatever the frames are.
    this.#since = this.#film ? this.#entered + PLAN.fold + PLAN.breath : this.#time;
    this.#heard = { s: this.#from, clock: this.#table.clock(this.#from) };
    this.#next = { any: 0, cut: 0, iteration: 0, twin: 0 };
    this.#picture.reveal = 1;
    this.#picture.focus(-1, this.#time);
  }

  /** What the network needs to open small out of an orb and to become the large one. */
  #readyToOpen(position) {
    const { net, layout, scale } = this.#network;
    this.#seeds.setSignal(OPENING_SEED, signal(net, position, evaluate(net, position), scale));
    // seed.js counts its size from the sun to the farthest star.
    const { position: places } = placeNodes(net, layout);
    const { star, product } = nodeIds(net);
    let far = 0;
    for (let n = star; n < product; n++) far = Math.max(far, length(SCORE.map((x, k) => places[3 * n + k] - x)));
    this.#leaving.small = PLAN.film.leave.size / far;
  }

  /** The position of the best line that is most before the camera and near it. */
  #orbAhead(time) {
    const pose = this.#pose(time);
    const eye = eyeOf(pose);
    const { forward } = axesOf(pose);
    let best = this.#bestLine().at(-1);
    let least = Infinity;
    for (const node of this.#bestLine().slice(1)) {
      const way = sub(this.#nodeAt(node), eye);
      const depth = dot(way, forward);
      if (depth < 0.7) continue;
      const off = Math.sqrt(Math.max(0, dot(way, way) - depth * depth)) / depth + 0.25 * depth;
      if (off < least) [best, least] = [node, off];
    }
    return best;
  }

  /** The open node, else the last of the best line, opens into the network; in the film the one ahead. */
  leave(time, to = 'network') {
    if (this.#phase === 'off' || this.#phase === 'leave') return;
    const { galaxy, board, ui } = this.#app;
    this.#time = time;
    const running = this.#phase === 'run';
    let node = 0;
    if (running && to === 'network') {
      const finished = this.#s(time) >= this.#table.end;
      node = this.#chosen >= 0 ? this.#chosen : finished ? (this.#film ? this.#orbAhead(time) : this.#bestLine().at(-1)) : 0;
    }
    const at = running ? [...this.#picture.nodePosition(node)] : [...ROOT];
    const { position } = this.#place(node);
    const { scale, light } = galaxy.body;
    this.#request++;
    this.#work = [];
    this.#playing = false;
    this.#flown = null;
    this.#seeds.shown = [];
    this.#seeds.hidden = true;
    this.#numbers.shown = [];
    this.#small.lift(-1);
    this.#hover(-1);
    this.#pointer = null;
    if (this.#chosen >= 0) ui.node(null);
    this.#phase = 'leave';
    this.#start = time;
    this.#before = { ...this.#seat, light: board.light };
    this.#leaving = { at, position, from: this.#pose(time), scale, light, tree: this.#picture.hidden ? 0 : this.#picture.light, shown: false, small: 0 };
    if (this.#film && running) this.#readyToOpen(position);
    this.#hand = null;
    this.#turn((t) => this.#leavingPose(t), 0.8);
    this.#hear({ type: 'open', x: this.#pan(at), strength: 1, seconds: this.#calm ? 0.3 : this.#leave.seconds - 0.1 });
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
    if (!this.#film) {
      this.#flights?.dispose();
      this.#flights = null;
    }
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
    if (this.#phase === 'wait' && this.#work.length && this.#workAt(this.#work[0])) this.#work.shift();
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
    if (this.#phase === 'run') this.#showRuns(this.#s(time), pose);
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

  get #leave() {
    return this.#film ? PLAN.film.leave : PLAN.leave;
  }

  #depart(time) {
    const { galaxy } = this.#app;
    const leave = this.#leave;
    const { at, scale, light, tree, shown, small } = this.#leaving;
    const passed = time - this.#start;
    if (!shown && passed >= leave.grow[0]) this.#openNetwork(time);
    this.#picture.light = tree * (1 - ramp(leave.dim, passed));
    if (small) {
      // The small one and the large one are the same at the same place, so that the one can take over from the other.
      const now = small ** (1 - ramp(leave.large, passed));
      const sun = at.map((x, k) => mix(x, SCORE[k], (now - small) / (1 - small)));
      const swapped = ramp(leave.swap, passed);
      Object.assign(galaxy.body, { scale: now, at: SCORE.map((x, k) => (now < 1 ? (sun[k] - x * now) / (1 - now) : x)), light: swapped });
      const front = clamp((passed - leave.front[0]) / (leave.front[1] - leave.front[0]), 0, 1);
      this.#seeds.shown = swapped < 1
        ? [{ i: OPENING_SEED, at: sun, size: (leave.size * now) / small, out: [-1, 0, 0], open: ramp(leave.open, passed), front: 0.28 + 1.02 * front, light: 1 - swapped }]
        : [];
      this.#seeds.hidden = swapped === 1;
    } else {
      Object.assign(galaxy.body, {
        scale: mix(scale, 1, ramp(leave.grow, passed)),
        at,
        light: mix(light, 1, clamp(passed / leave.point, 0, 1)),
      });
    }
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
    this.#shimmer(playing && s > this.#singlesEnd() ? s : null);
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
      // Nothing to read while it flies.
      line: this.#isAway(this.#time) ? '' : `${label}, depth ${depth}`,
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
    const { at, last, lift, go, slide, back, home, slowest, streak } = PLAN.tries;
    const { end } = PLAN;
    const after = s - this.#table.end;
    if (after >= 0) {
      const best = this.#film ? 0 : this.#bestLine()[1] ?? 0;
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
        if (u >= go && u < back) return { node, seconds: Math.min(slowest, slide * gap), streak };
        return { node: 0, lift: u >= lift && u < go ? node : 0, seconds: Math.min(slowest, home * gap), streak: 0 };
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
  #turn(base, seconds, start = this.#time) {
    this.#view = { base, blend: this.#calm || !(seconds > 0) ? null : { from: this.#view, start, seconds } };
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
    const pose = (nodes, k, radius, before) => {
      const angles = { azimuth: mix(first.azimuth, last.azimuth, k) + VIEW.round * before, elevation: mix(first.elevation, last.elevation, k) };
      const room = [0, 1, 2].flatMap((axis) => [-1, 1].map((way) => ROOT.with(axis, ROOT[axis] + way * radius * (1 - k))));
      return poseOf(this.#framing([...room, ...nodes], angles, { left: isTall ? undefined : mix(VIEW.beside, VIEW.margins[0], k) }));
    };
    const waiting = pose([ROOT], 0, this.#room([]), 1);
    if (!this.#table) return { aspect, at: () => [...waiting] };

    const { step, ahead, calm, begin } = PLAN.growth;
    const { visit, runs } = PLAN;
    const { at } = PLAN.tries;
    const radius = this.#room(this.#tries);
    const from = this.#singlesEnd();
    const { end } = this.#table;
    let far = 0;
    const poses = this.#grown.map((nodes, i) => {
      const s = i * step;
      // Near for the first lines; from the third on there is room for the others.
      const room = radius * mix(VIEW.line.near, 1, ramp([at[1] - 1, at[2]], s));
      const opened = this.#tries.flatMap((node, k) => (s + ahead > at[k] && s < at[k] + runs[k].fold[1] ? this.#sphereOf(k, waiting) : []));
      const next = pose([...nodes, ...opened], clamp((s - from) / Math.max(end - from, step), 0, 1), room, clamp(1 - s / from, 0, 1));
      if (this.#tries.length && s > at[0] + visit.from && s < at[0] + visit.until) return this.#visitPose(next);
      if (s > from) far = next[DISTANCE] = Math.max(far, next[DISTANCE]);
      // While it grows the tree may run out of the picture.
      next[DISTANCE] -= VIEW.closer * Math.sin(Math.PI * clamp((s - from) / Math.max(end - from, step), 0, 1));
      return next;
    });
    // Time to come to rest.
    const rest = Math.ceil((4 * calm) / step);
    const fly = curve(even([...poses, ...Array.from({ length: rest }, () => poses.at(-1))], calm / step).flat(), waiting.length);
    return { aspect, at: (s) => mixPose(waiting, fly(s / step), quintic(s / begin)) };
  }

  /** The room of the network at the end of a first line, seen about from `pose`. */
  #sphereOf(k, pose) {
    const { size } = PLAN.runs[k];
    const { forward, right } = axesOf(pose);
    const out = this.#outOf(k, forward, right);
    const middle = this.#nodeAt(this.#tries[k]).map((x, c) => x + 0.5 * size * out[c]);
    return [0, 1, 2].flatMap((axis) => [-1, 1].map((way) => middle.with(axis, middle[axis] + 0.5 * way * size)));
  }

  /** The first network in the middle of the picture, half as high as that, its branch and the root towards the edge. */
  #visitPose(pose) {
    const { size } = PLAN.runs[0];
    const { forward, right, up } = axesOf(pose);
    const out = this.#outOf(0, forward, right);
    const { shift, height } = VIEW.visit;
    const tip = this.#nodeAt(this.#tries[0]);
    const target = tip.map((x, c) => x + shift[0] * size * out[c] - shift[1] * size * up[c]);
    const tall = Math.max(height, 1.45 / this.#aspect) * size;
    return [...target, pose[AZIMUTH], pose[ELEVATION], Math.log(tall / 2 / Math.tan((VIEW.fov * DEG) / 2)), VIEW.fov, VIEW.aperture, 0];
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
      if (!this.#film && time >= flown.start + flown.round.seconds) {
        Object.assign(flown, { start: time, round });
        this.#hum(0);
      }
      return;
    }
    if (this.#film) {
      const start = this.#since + this.#table.end + PLAN.film.after;
      if (time >= start) this.#takeOff({ since: start, start, round }, PLAN.film.join);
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
    this.#takeOff({ since: time, start: time - at, round }, at > 0 ? PLAN.flight.rejoin : PLAN.flight.join);
  }

  #takeOff(flown, seconds) {
    this.#hand = null;
    this.#flown = flown;
    this.#turn((t) => this.#flownPose(flown, t), seconds, flown.since);
    this.#hum(flown.since - flown.start);
  }

  /** The sound of the flight from so many seconds on, with the positions of the best line that it passes; null ends it. */
  #hum(from) {
    if (from === null) {
      this.#hear({ type: 'flight', strength: 0 });
      return;
    }
    const { round } = this.#flown;
    const places = Array.from({ length: Math.ceil(round.seconds / 0.2) }, (_, i) => round.at(0.2 * i));
    const orbs = [];
    for (const node of this.#bestLine().slice(1)) {
      const at = this.#nodeAt(node);
      let nearest = 0;
      places.forEach(({ eye }, i) => (length(sub(at, eye)) < length(sub(at, places[nearest].eye)) ? (nearest = i) : 0));
      const { eye, azimuth, inside } = places[nearest];
      const way = sub(at, eye);
      // Those ahead of the place where it ends are not passed.
      if (inside < 0.5 || length(way) > 2 || 0.2 * nearest > round.arrives - 0.5) continue;
      orbs.push({ time: 0.2 * nearest, x: clamp(way[0] * Math.cos(azimuth) - way[2] * Math.sin(azimuth), -1, 1), white: this.#place(node).position.stm === 1 });
    }
    const levels = places.map(({ eye }, i) => ({ time: 0.2 * i, level: i ? clamp((length(sub(eye, places[i - 1].eye)) / 0.2) / 1.5, 0, 1) : 0 }));
    this.#hear({ type: 'flight', seconds: round.arrives, fromSeconds: from, orbs: orbs.sort((a, b) => a.time - b.time), levels });
  }

  /** The flight for this shape of the picture, from the view of the whole and back to it; null until the worker has it. */
  #askFlight() {
    const key = this.#aspect.toFixed(2);
    if (!this.#flights.has(key)) {
      const pose = this.#flight.at(Infinity);
      const whole = { eye: eyeOf(pose), target: pose.slice(0, 3) };
      this.#flights.ask(key, { seed: 1, from: whole, to: this.#film ? null : whole, lens: { fov: VIEW.fov, aspect: this.#aspect } });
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
    if (this.#flown) this.#hum(null);
    this.#flown = null;
    this.#hand = null;
    this.#turn((t) => this.#flightPose(t), seconds);
  }

  /** How much of the board's light the first network takes. */
  #stepsBack(time) {
    if (!this.#table || this.#chosen >= 0) return 0;
    const { from, until, dim, ease } = PLAN.visit;
    const u = this.#s(time) - PLAN.tries.at[0];
    return dim * ramp([from, from + ease], u) * (1 - ramp([until, until + ease], u));
  }

  /** Whether a flight is on its way: from the start until the whole is in view again. */
  #isAway(time) {
    const flown = this.#flown;
    return flown !== null && time < flown.start + flown.round.arrives - 0.5;
  }

  /** How much of the board a flight hides. */
  #veiled(time) {
    const flown = this.#flown;
    if (flown) {
      const { alone, back } = PLAN.flight;
      const passed = time - flown.start;
      const { arrives } = flown.round;
      const value = ramp([0, alone], time - Math.max(flown.since, flown.start)) * (this.#film ? 1 : 1 - ramp(back.map((s) => arrives + s), passed));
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
    // Unseen, once the flight has begun.
    const away = end.play + end.slide + PLAN.flight.after + PLAN.flight.alone;
    const shown = this.#film ? 0 : ramp(end.board, after) * (1 - ramp([away, away + PLAN.outgrow], after));
    return ramp([this.#singlesEnd(), this.#table.end], s) * (1 - shown) * (1 - this.#studied.at(time));
  }

  #seatBoard(pose, time) {
    const { board, director } = this.#app;
    const { grow, large = grow, seconds } = this.#leave;
    const leaving = this.#phase === 'leave';
    const passed = time - (leaving ? this.#start : this.#entered);
    const to = leaving ? this.#seatIn(poseOf(director.update(time))) : this.#smallSeat(pose);
    const k = this.#calm ? 1 : leaving ? ramp([large[0], seconds], passed) : quintic(passed / PLAN.arrive);
    const from = this.#before;
    const seat = {};
    for (const part of ['elevation', 'x', 'y', 'lens']) seat[part] = mix(from[part], to[part], k);
    const turn = to.azimuth - from.azimuth;
    seat.azimuth = from.azimuth + k * (turn - 2 * Math.PI * Math.round(turn / (2 * Math.PI)));
    seat.depth = from.depth * (to.depth / from.depth) ** k;
    this.#seat = seat;
    board.light = mix(from.light, leaving ? 1 : SMALL.light * (1 - this.#veiled(time)) * (1 - this.#stepsBack(time)), k);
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
    const { come, away, round = 0 } = this.#leave;
    const passed = time - this.#start;
    const near = [...from];
    at.forEach((x, k) => (near[k] = x));
    near[DISTANCE] = Math.min(from[DISTANCE], Math.log(VIEW.nearest));
    if (this.#film) {
      // As at the first branch: the small network in the middle.
      const { size } = this.#leave;
      near[0] -= 0.5 * size;
      near[DISTANCE] = Math.log((VIEW.visit.height * size) / 2 / Math.tan((from[FOV] * DEG) / 2));
    }
    const { director } = this.#app;
    director.aspect = this.#aspect;
    const home = poseOf(director.update(time));
    if (round) {
      // Part of the way round already while it opens, so that it is seen from the side.
      const turn = home[AZIMUTH] - from[AZIMUTH];
      near[AZIMUTH] += round * (turn - 2 * Math.PI * Math.round(turn / (2 * Math.PI)));
      near[ELEVATION] = mix(from[ELEVATION], home[ELEVATION], round);
    }
    return mixPose(mixPose(from, near, quintic(passed / come)), home, ramp(away, passed));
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
      if (this.#flown) this.#hum(null);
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

  /** Sets the shimmer of the thousands going from `s` on, or stops it. */
  #shimmer(s) {
    const { end, pace } = this.#table;
    const start = this.#singlesEnd();
    if (s === null || s >= end) {
      if (this.#shimmers) this.#hear({ type: 'shimmer', strength: 0 });
      this.#shimmers = false;
      return;
    }
    this.#shimmers = true;
    const levels = Array.from({ length: Math.ceil((end - start) / 0.5) + 1 }, (_, i) => {
      const time = 0.5 * i;
      return { time, level: clamp(Math.log(pace(start + time) / 4) / Math.log(12000), 0, 1) };
    });
    this.#hear({ type: 'shimmer', seconds: end - start, fromSeconds: s - start, levels });
  }

  /** What happened since the last frame; of what happens all the time only a part. */
  #sing(s, clock, time) {
    const { s: before, clock: from } = this.#heard;
    this.#heard = { s, clock };
    if (!this.#playing || s <= before) return;
    const { sound, tries, runs, end } = PLAN;
    const { iterations } = this.#tree;
    const { left, parent, outcome, events } = this.#trace;
    const { node: nodeOf } = this.#tree;
    const passed = (event) => event > from && event <= clock;
    const now = (moment) => moment > before && moment <= s;
    const panOf = (node) => this.#pan(this.#picture.nodePosition(node));

    if (!this.#film && now(this.#table.end + end.play + end.slide - sound.land)) this.#hear({ type: 'land', x: -0.7, ahead: sound.land });
    if (before >= this.#table.end) return;
    this.#tries.forEach((node, k) => {
      const run = runs[k];
      const near = sound.near[k];
      if (now(tries.at[k] + run.open[0])) this.#hear({ type: 'unfold', x: panOf(node), near, seconds: run.fold[1] - run.open[0] });
      if (now(tries.at[k] + run.value)) this.#hear({ type: 'value', x: panOf(node), near, strength: 0.5 + 0.5 * Math.tanh(this.#values[k] / 400) });
      if (now(tries.at[k] + run.back[0]) && k < PLAN.numbers.first) this.#hear({ type: 'back', x: panOf(node), near, seconds: run.back[1] - run.back[0] });
    });
    if (now(this.#singlesEnd())) this.#shimmer(s);
    const twin = this.#picture.threads?.find(({ event }) => passed(event));
    if (twin && time >= this.#next.twin) {
      this.#next.twin = time + sound.twin;
      this.#hear({ type: 'twin', x: panOf(twin.node), to: panOf(twin.twin) });
    }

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
  }
}
