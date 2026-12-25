// The scene Training. The network of the page goes out. One game is played in
// the dark, then there are as many points of light as games the small network was
// trained on. Their light falls into the empty middle, and there that network
// comes to be, snapshot by snapshot of a real training run. Then the 36 times
// as many positions of today's network, and that one itself.
//
// First a show that follows PLAN, then the visitor is free to scrub, orbit and
// look closer. Everything moves by the time given to `update`.

import { Camera, Director, NETWORK, TABLE, add, dot, fit, length, normalize, sub } from '../camera.js';
import { FieldPass } from '../gl/field.js';
import { SwarmPass } from '../gl/swarm.js';
import { calibrate, evaluate, signal } from '../net.js';
import { LOBE, edgeBlocks, nodeIds, placeNodes } from '../scene.js';
import { loadTraining } from '../training/data.js';

const TODAY = 7.17e9; // positions the network of today was trained on (docs/threats-v2.md)

// Seconds, those of the show from its start.
const PLAN = {
  dark: 2, // the network of the page has gone out
  table: [0, 1.4], // and its board
  first: [2.2, 5.6], // the first sheet forms
  spark: 6.6, // its first position leaves
  gaze: [6.7, 9.4], // the look follows it a little
  away: [8.6, 22.8], // the camera glides back, low over the field, until that reaches to the horizon
  turn: [21.4, 27], // and turns to the dark clearing in it
  sink: [24.4, 36], // where it goes
  fall: 24.2, // the first light leaves for there
  stream: [27.5, 34], // from single sparks to all of them
  training: {
    start: 28.2,
    slow: 9, // so many snapshots come one by one,
    pace: 0.6, // each for so long,
    flow: 8.6, // and all the others in this time
    ramp: [8, 6], // over so many of them it gathers speed, and loses it at the end
  },
  sun: [42.2, 43.4],
  order: 5, // the slow swell while the clusters part
  dry: [41.5, 44], // no more light falls
  again: [45.6, 50.6], // the camera draws back once more
  wider: [46.2, 50.4], // the light runs out over 36 times the field
  collapse: [50.4, 55.2], // everything falls in
  home: [50.8, 56.6], // the camera comes back
  today: 54.2, // the small network turns into today's
  finish: 57.6,

  join: 2.6, // the camera from where it was to that of the show
  skip: 3.2, // to the end, when the visitor does not wait for it
  leave: 2.2,
  step: 0.8, // of the stars from one snapshot to the next, by the buttons
  scrub: 0.4, // and by the bar
  change: 1.8, // from the small network to today's and back, as on the page
  grow: 1.1, // for what a jump in training makes appear or go
  level: 1.4, // lights of the parts coming and going in the free part
  near: 2.4, // the camera to a sheet, which turns into a real board, and back
  far: 0.7, // for that board to become small again
  calm: { step: 0.2, clock: 600 }, // for those who want less motion
};

// Which snapshots bring what, from the first of its kind to the last. Before
// snapshot 0, down to -1, there are only the first stars.
const GROWTH = { stars: [-1, 9], links: [2, 24], rings: [13, 38], lines: [13, 42], sun: [46, 47] };
const PARTING = { from: 2, to: 17, shift: 1.02 }; // the halves begin as one cloud: over these snapshots they part, by so much of their own depth

// The low flight: distance from the first game or from the middle, degrees above the plane of the field.
// `aside`: how far the look turns off the first games, between which distances from them; so they leave the picture at its side.
const FLIGHT = {
  reach: 70, // so far the visitor can go from what he looks at: he stays within the field
  aside: { degrees: 52, from: 3, to: 16 }, glide: { distance: 46, above: 11, fov: 46 }, far: { distance: 250, above: 10, fov: 54 } };

// `dust`: all stars are there, however little training there was. In the show they come one by one.
const SHOWN = { dust: 1, rate: 0, field: 1, copies: 0, collapse: 0, sheets: 1, table: 0, room: 0.55 };
const LAST = { ...SHOWN, field: 0, collapse: 1, sheets: 0, table: 1, room: 1 };
// The sounds that last, and when.
const LONG = [['rise', PLAN.away], ['today', PLAN.again], ['fall', [PLAN.collapse[0], PLAN.today]]];
const GAP = { step: 0.1 }; // seconds between two sounds
const QUIET = { pair: 0.6, mix: 0.68 }; // so small a network has few lines, which would outshine its stars
const SLOW = { frame: 1 / 24, over: 1, most: 4 }; // frames that take longer, over so many seconds: every second point goes, up to three of four
const SAMPLES = 12; // positions by which the lines are scaled
const DEG = Math.PI / 180;

const clamp = (x, low, high) => Math.min(high, Math.max(low, x));
const mix = (a, b, k) => a + (b - a) * k;
const smoothstep = (a, b, x) => {
  const t = clamp((x - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};
const during = ([start, end], x) => smoothstep(start, end, x);
const part = ([start, end], x) => clamp((x - start) / (end - start), 0, 1);

/** 0..1 to 0..1 at an even speed that is reached over the part `start` and lost over the part `end`. */
function travel(t, start, end) {
  const ramp = (x) => x ** 3 - x ** 4 / 2; // what a smoothstep has added up to
  const whole = 1 - (start + end) / 2;
  if (t < start) return (start * ramp(t / start)) / whole;
  if (t > 1 - end) return 1 - (end * ramp((1 - t) / end)) / whole;
  return (t - start / 2) / whole;
}

const whole = (n) => n.toLocaleString('en-US');

/** Two digits are enough while they run; it is never more than there are. */
function gamesText(n, all) {
  if (n >= all) return `${whole(all)} games`;
  const unit = 10 ** Math.max(0, Math.floor(Math.log10(n)) - 1);
  const count = Math.floor(n / unit) * unit;
  return `${whole(count)} game${count === 1 ? '' : 's'}`;
}

function positionsText(n) {
  if (n < 1e6) return `${whole(Math.round(n))} positions`;
  if (n < 1e9) return `${(n / 1e6).toFixed(1)} million positions`;
  return `${(n / 1e9).toFixed(1)} billion positions`;
}

/** The moment of each snapshot, in seconds from the first step on; the one before any step has 0 too. */
function timetable(count) {
  const { slow, pace, flow, ramp } = PLAN.training;
  const last = count - 1;
  const single = Math.min(slow, last);
  const rest = last - single;
  // The k-th of the rest takes `always[k]`, and `quick[k]` times what is left of the time.
  const always = [];
  const quick = [];
  for (let k = 1; k <= rest; k++) {
    const calm = Math.max(1 - smoothstep(0, ramp[0], k), 0.8 * smoothstep(rest - ramp[1], rest, k));
    always.push(calm * pace);
    quick.push((1 - calm) * pace);
  }
  const sum = (list) => list.reduce((a, b) => a + b, 0);
  const share = Math.max(0.1, (flow - sum(always)) / Math.max(sum(quick), 1e-6));

  const times = [0];
  for (let i = 1; i <= single; i++) times.push((i - 1) * pace);
  for (let k = 0; k < rest; k++) {
    const before = k ? always[k - 1] + share * quick[k - 1] : pace;
    times.push(times.at(-1) + before);
  }
  return times;
}

/** The last snapshot whose moment has come. */
function snapshotAt(times, seconds) {
  let i = 0;
  while (i < times.length - 1 && times[i + 1] <= seconds) i++;
  return i;
}

// ---- Cameras as numbers: what is looked at, from which side, how far away ----

const directionOf = ({ azimuth, elevation }) => [
  Math.sin(azimuth) * Math.cos(elevation),
  Math.sin(elevation),
  Math.cos(azimuth) * Math.cos(elevation),
];

function poseOf({ eye, target, fov, aperture = 0, up = [0, 1, 0] }) {
  const d = sub(eye, target);
  const distance = length(d);
  return { target: [...target], azimuth: Math.atan2(d[0], d[2]), elevation: Math.asin(d[1] / distance), distance, fov, aperture, up };
}

/** What is looked at when the look turns by an angle to the left and the eye stays. */
function turned(pose, angle) {
  const eye = add(pose.target, directionOf(pose), pose.distance);
  return add(eye, directionOf({ ...pose, azimuth: pose.azimuth + angle }), -pose.distance);
}

/** From one pose to another by turning the head: the eye goes straight. */
function turning(a, b, k) {
  if (k <= 0) return a;
  if (k >= 1) return b;
  const eye = (pose) => add(pose.target, directionOf(pose), pose.distance);
  const turns = 2 * Math.PI * Math.round((b.azimuth - a.azimuth) / (2 * Math.PI));
  const pose = { azimuth: mix(a.azimuth + turns, b.azimuth, k), elevation: mix(a.elevation, b.elevation, k), distance: mix(a.distance, b.distance, k), fov: mix(a.fov, b.fov, k), aperture: mix(a.aperture, b.aperture, k), up: normalize(a.up.map((x, i) => mix(x, b.up[i], k))) };
  const [from, to] = [eye(a), eye(b)];
  pose.target = add(from.map((x, i) => mix(x, to[i], k)), directionOf(pose), -pose.distance);
  return pose;
}

/** The same picture, looking at the depth of `subject`. */
function aimedAt(subject, { eye, target, ...lens }) {
  const sight = sub(target, eye);
  const along = dot(sub(subject, eye), sight) / dot(sight, sight);
  return poseOf({ eye, target: add(eye, sight, along), ...lens });
}

/**
 * The way from one pose to another. The distance grows by the same factor in the
 * same time, and what is looked at moves as much as the distance does: so the
 * first thing stays in the picture while it becomes small.
 */
function between(a, b, k) {
  if (k <= 0) return a;
  if (k >= 1) return b;
  const distance = a.distance * (b.distance / a.distance) ** k;
  const ratio = b.distance / a.distance;
  // For poses equally far away that would leave the look where it is.
  const by = Math.abs(Math.log(ratio)) < 0.05 ? k : (distance - a.distance) / (b.distance - a.distance);
  const turns = 2 * Math.PI * Math.round((b.azimuth - a.azimuth) / (2 * Math.PI));
  return {
    target: a.target.map((x, i) => mix(x, b.target[i], by)),
    azimuth: mix(a.azimuth + turns, b.azimuth, k),
    elevation: mix(a.elevation, b.elevation, k),
    distance,
    fov: mix(a.fov, b.fov, k),
    aperture: mix(a.aperture, b.aperture, k),
    up: normalize(a.up.map((x, i) => mix(x, b.up[i], k))),
  };
}

export class TrainingScene {
  #app;
  #loading = null;
  #data;
  #last; // number of the last snapshot
  #today; // the number after it: the network of today
  #times; // see `timetable`
  #scale;
  #swarm;
  #field;
  #replayed = new Map(); // games for their moves in words
  #director; // the camera in the visitor's hand

  #mode = 'away'; // 'show', 'free', 'leaving'
  #time = 0;
  #entered = 0;
  #seconds = 0; // of the show
  #playing = false;
  #resumed = -1e9; // when it went on from a snapshot of the free part
  #clock = 0; // of the games and of the falling light
  #clockStart = 0; // where in it the first sheet begins to play
  #leftAt = 0;

  #position; // the one the network scores all the time
  #signals = new Map();
  #index = -1; // the network on show: a snapshot, `#today`, or -1 for that of the page
  #wanted = 0;
  #grown = -1; // so far training has come, in snapshots, for what has appeared
  #growing = null; // { from, start, seconds } on the way there after a jump
  #settledAt = 0; // until then one network turns into another
  #shown = null;
  #lit = null;
  #strength; // of its nodes in the end: the strongest stars come first
  #order = []; // its stars as they come

  #levels = { ...SHOWN };
  #change = null; // { from, to, start, seconds } of the levels
  #poses; // the places of the camera in the show
  #planned = 0; // the shape of the picture they are made for
  #hand = { azimuth: 0, elevation: 0, zoom: 0, goal: [0, 0, 0], touched: -1e9 }; // what the visitor adds in the show
  #join = null; // { from, start, seconds }: the camera on its way into a new motion
  #camera = new Camera();
  #view = null; // its pose in the last frame

  #hovered = -1;
  #watched = -1;
  #near = { board: 0, turned: 0 }; // the sheet that is a real board, 0..1, and which
  #slowness = { spent: 0, frames: 0 };
  #sounded = -1;
  #told = new Set(); // events that come once in a show

  constructor(app) {
    this.#app = app;
  }

  get about() {
    const { hidden, data } = this.#data.run;
    const small = `From their positions a small network of ${hidden} stars a side is trained. Today's network was trained on 7.17 billion positions`;
    const examples = 'The boards you can read are examples.';
    // Where points are left out, none stands for one game.
    if (this.#field.step > 1) return `MoruMori-1 played ${whole(data.games)} games against itself. ${small}. ${examples}`;
    return `Each point is one game MoruMori-1 played against itself, ${whole(data.games)} in all: white if White won, violet if Black won, blue for a draw. ${small}: the field grows to 36 times its size, and there one point stands for about sixty games. ${examples}`;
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
    const { galaxy, game, Position } = this.#app;
    const data = await loadTraining(onProgress);
    this.#last = data.run.snapshots.length - 1;
    this.#today = this.#last + 1;
    this.#times = timetable(data.run.snapshots.length);

    // One scale for all snapshots, that of the finished network: the growing light is real.
    let position = Position.fromFen(game.start);
    const every = Math.max(1, Math.floor(game.moves.length / SAMPLES));
    const samples = [];
    game.moves.forEach(({ uci }, i) => {
      if (i % every === 0) samples.push(position);
      position = position.play(uci);
    });
    this.#scale = calibrate(data.net(this.#last), samples);

    const swarm = new SwarmPass(galaxy.gl);
    swarm.setGames(data.games);
    swarm.near(0, 0); // builds its figures now, not at the first click
    swarm.light = 0;
    const field = new FieldPass(galaxy.gl);
    field.setGames(data.run.data.games, { results: data.results });
    field.light = 0;
    galaxy.addPass(field, { light: true });
    for (const { pass, light } of swarm.passes) galaxy.addPass(pass, { light });
    this.#data = data;
    this.#swarm = swarm;
    this.#field = field;
  }

  // ---- Coming and going ----

  enter(time) {
    const { galaxy, director, ui } = this.#app;
    const calm = director.still;
    this.#time = this.#entered = time;
    this.#position = this.#app.position;
    this.#signals.clear();
    this.#strength = null;
    this.#growing = null;
    this.#hovered = this.#watched = -1;
    this.#near = { board: 0, turned: 0 };
    ui.tip(null);
    ui.ring(null);
    galaxy.focus(-1, time);

    this.#director = new Director();
    this.#director.still = calm;
    this.#director.nearest = 0.3;
    this.#director.farthest = FLIGHT.reach;
    this.#director.aspect = this.#aspect;
    this.#plan();
    this.#home(time, 0);

    this.#index = -1;
    this.#shown = this.#lit = null;
    this.#view = this.#pagePose(time);
    if (calm) {
      this.#swarm.reset();
      this.#field.fall.start = 0;
      this.#clock = PLAN.calm.clock;
      this.#mode = 'free';
      this.#seconds = PLAN.finish;
      this.#levels = { ...SHOWN };
      this.#change = this.#join = null;
      this.#playing = false;
      this.#wanted = this.#last;
      this.#grown = this.#last;
      this.#put(this.#last, time, 0);
    } else this.#begin(time);
  }

  /** The show from its first second, whatever network is there. */
  #begin(time) {
    this.#resumed = -1e9;
    this.#mode = 'show';
    this.#seconds = 0;
    this.#playing = true;
    this.#clock = 0;
    this.#clockStart = PLAN.spark - this.#swarm.firstSpark;
    this.#field.fall.start = PLAN.fall;
    this.#swarm.reset();
    this.#wanted = 0;
    this.#growing = this.#change = null;
    this.#told.clear();
    this.#before = { ...this.#levels, sheets: this.#index < 0 ? 0 : this.#levels.sheets, table: this.#index < 0 || this.#index === this.#today ? 1 : 0, room: this.#index < 0 ? 1 : this.#levels.room, field: this.#index < 0 ? 0 : this.#levels.field, grown: this.#index < 0 || this.#index === this.#today ? this.#last : this.#grown };
    this.#join = { from: this.#view, start: time, seconds: PLAN.dark };
    this.#hand = { azimuth: 0, elevation: 0, zoom: 0, goal: [0, 0, 0], touched: -1e9 };
    this.#hear('dark', { seconds: PLAN.dark });
  }

  #before = null; // the levels from which the show sets out into the dark

  /** Lets everything of the scene go. The page then puts its network back, unless it stands there already. */
  leave(time) {
    this.#time = time;
    if (this.#mode === 'away' || this.#mode === 'leaving') return;
    const { ui, galaxy } = this.#app;
    ui.tip(null);
    galaxy.focus(-1, time);
    this.#hovered = this.#watched = -1;
    this.#join = null;
    this.#mode = 'leaving';
    this.#leftAt = time;
    this.#leftFrom = this.#view;
    this.#quiet();
    if (this.#index !== this.#today) {
      if (this.#index < 0) this.#put(0, time, 0);
      this.#wanted = this.#last;
    }
    this.#aim(LAST, this.#leaving * 0.85);
  }

  #leftFrom = null;

  get #leaving() {
    return this.#director.still ? PLAN.calm.step : PLAN.leave;
  }

  busy(time) {
    if (this.#mode === 'leaving') return time < this.#leftAt + this.#leaving || time < this.#settledAt;
    return this.#mode === 'show' && this.#seconds < PLAN.dark;
  }

  /** The network of today stands there as on the page. */
  get isToday() {
    return this.#index === this.#today;
  }

  // ---- What the page shows ----

  get interface() {
    if (!this.#data) return { title: 'Training', line: '', playing: false, bar: { value: 0, max: 1, label: '' }, canBack: false, canNext: false };
    const value = Math.max(0, this.#wanted);
    return {
      title: 'Training',
      line: this.#line(),
      playing: this.#mode === 'show' && this.#playing && this.#watched < 0,
      bar: { value, max: this.#today, label: positionsText(this.#positionsAt(value)) },
      canBack: value > 0,
      canNext: value < this.#today,
    };
  }

  #positionsAt(index) {
    return index > this.#last ? TODAY : this.#data.run.snapshots[index].positions;
  }

  #line() {
    const { data } = this.#data.run;
    const s = this.#seconds;
    if (this.#mode === 'show') {
      if (s < PLAN.first[0]) return '';
      if (s < PLAN.training.start) return gamesText(Math.max(1, Math.floor(this.#shownAt(s))), data.games);
      if (s >= PLAN.wider[0]) return positionsText(mix(data.positions, TODAY, this.#widerAt(s)));
    }
    return positionsText(this.#positionsAt(Math.max(0, this.#index)));
  }

  /** The network on show, for the panels of its nodes: { entry, net, layout, links, scale }; null while nothing can be opened. */
  get shown() {
    return this.#mode === 'free' ? this.#shown : null;
  }

  /** What it says: { position, net, activity, nodes }, a new object for every snapshot. */
  get lit() {
    return this.#mode === 'free' ? this.#lit : null;
  }

  // ---- What the visitor does ----

  /** Pause and go on; after the show on from the snapshot on show, or all of it once more. */
  play() {
    const time = this.#time;
    if (this.#mode === 'show') {
      if (this.#watched >= 0) {
        this.#playing = true;
        this.#unwatch(time);
        return;
      }
      this.#playing = !this.#playing;
      if (this.#playing) this.#takeUp();
      else this.#quiet();
      return;
    }
    if (this.#mode !== 'free') return;
    this.#watched = -1;
    this.#hovered = -1;
    this.#app.ui.tip(null);
    if (this.#wanted >= this.#last || this.#index > this.#last) {
      this.#begin(time);
      return;
    }
    this.#mode = 'show';
    this.#playing = true;
    this.#seconds = PLAN.training.start + this.#times[this.#wanted];
    this.#resumed = time;
    this.#join = { from: this.#view, start: time, seconds: PLAN.join };
  }

  back(time) {
    this.seek(this.#wanted - 1, time);
  }

  next(time) {
    this.seek(this.#wanted + 1, time);
  }

  /** `value` is the number of a snapshot: they stand evenly on the bar, as the network changes evenly from one to the next. The last place is today's. */
  seek(value, time = this.#time) {
    if (this.#mode !== 'show' && this.#mode !== 'free') return;
    const to = clamp(Math.round(value), 0, this.#today);
    if (to === this.#wanted && this.#mode === 'free') return;
    if (this.#mode === 'show') this.#endShow(time);
    this.#wanted = to;
    this.#aim(to === this.#today ? LAST : SHOWN, PLAN.change);
  }

  key({ key }, time = this.#time) {
    if (key !== 'Escape') return false;
    if (this.#unwatch(time)) return true;
    if (this.#mode === 'show') {
      this.seek(this.#today, time);
      return true;
    }
    return false;
  }

  close(time = this.#time) {
    if (!this.#unwatch(time)) this.look(null, time);
  }

  /** True while a sheet is meant, or nothing can be: then the page leaves the pointer alone. */
  point(x, y) {
    if (!this.#canWatch) return true;
    this.#hovered = x === null ? -1 : this.#sheetUnder(x, y);
    if (this.#hovered < 0) this.#app.ui.tip(null);
    return this.#mode === 'show' || this.#hovered >= 0;
  }

  /** In the show a sheet can be watched while the camera passes the first games. */
  get #canWatch() {
    return this.#mode === 'free' || (this.#mode === 'show' && this.#seconds > PLAN.first[1] && this.#seconds < PLAN.turn[0]);
  }

  press(x, y, time = this.#time) {
    if (!this.#canWatch) return true;
    const board = this.#sheetUnder(x, y);
    if (board < 0) return this.#mode === 'show';
    if (board !== this.#watched) this.#watch(board, time);
    return true;
  }

  /** In the show a drag turns the picture a little, and the course goes on. */
  orbit(dx, dy) {
    if (this.#mode === 'leaving') return true;
    if (this.#mode === 'show') this.#push(-dx * 0.005, dy * 0.005, 0);
    else this.#director.orbit(dx, dy);
    return true;
  }

  wheel(d) {
    if (this.#mode === 'leaving') return true;
    if (this.#mode === 'show') this.#push(0, 0, d * 0.0012);
    else this.#director.zoom(d);
    return true;
  }

  #push(azimuth, elevation, zoom) {
    const { goal } = this.#hand;
    goal[0] += azimuth;
    goal[1] = clamp(goal[1] + elevation, -0.7, 1);
    goal[2] = clamp(goal[2] + zoom, -0.7, 0.9);
    this.#hand.touched = this.#time;
  }

  /** Eases the camera to a framing, as Director.shot; null brings it back to the network. */
  look(framing, time = this.#time, seconds = PLAN.near) {
    if (this.#mode !== 'free') return;
    this.#watched = -1;
    if (framing) this.#director.shot(framing, { time, seconds: this.#director.still ? 0 : seconds });
    else this.#home(time, seconds);
  }

  /** The view of the network, that of the page. */
  #home(time, seconds) {
    const still = this.#director.still;
    if (still || this.#aspect < 0.8) this.#director.shot(this.#poses.home, { time, seconds: still ? 0 : seconds });
    else this.#director.drift(time, seconds);
  }

  // ---- Sheets ----

  #sheetUnder(x, y) {
    if (this.#levels.sheets <= 0) return -1;
    const { cssWidth: w, cssHeight: h } = this.#app.galaxy;
    const { origin, direction } = this.#camera.ray((2 * x) / w - 1, 1 - (2 * y) / h, w / h);
    return this.#swarm.pick(origin, direction);
  }

  #watch(board, time) {
    const { centre, eye } = this.#swarm.boardAt(board);
    const framing = { eye: [...eye], target: [...centre], fov: 36, aperture: 0, wide: 0.6 };
    this.#swarm.restart(board);
    if (this.#mode === 'show') {
      // The show waits until he has seen enough.
      this.#quiet();
      this.#director.shot(framing, { time, seconds: 0 });
      this.#join = { from: this.#view, start: time, seconds: 1.6 * PLAN.near };
    } else this.look(framing, time, 1.6 * PLAN.near);
    this.#watched = board;
  }

  #unwatch(time) {
    if (this.#watched < 0) return false;
    if (this.#mode === 'show') {
      this.#watched = -1;
      this.#join = { from: this.#view, start: time, seconds: 1.6 * PLAN.near };
      if (this.#playing) this.#takeUp();
    } else this.look(null, time, 1.6 * PLAN.near);
    return true;
  }

  /** The watched sheet turns into a real board as the camera comes; another one has to turn back first. */
  #turnBoards(seconds) {
    const near = this.#near;
    const calm = this.#director.still;
    if (near.board === this.#watched) near.turned = calm ? 1 : Math.min(1, near.turned + seconds / (1.6 * PLAN.near));
    else {
      near.turned = calm ? 0 : Math.max(0, near.turned - seconds / PLAN.far);
      if (near.turned === 0 && this.#watched >= 0) near.board = this.#watched;
    }
    this.#swarm.near(near.board, smoothstep(0, 1, near.turned));
  }

  /** The move that led to a position of a game, "24. Rd6", or null before the first one. */
  #moveText(game, ply) {
    if (ply < 1) return null;
    const { start, moves } = this.#data.games[game];
    let played = this.#replayed.get(game);
    if (!played) this.#replayed.set(game, (played = [this.#app.Position.fromFen(start)]));
    while (played.length < ply) played.push(played.at(-1).play(moves[played.length - 1]));
    const before = played[ply - 1];
    return `${before.full}${before.stm ? '...' : '.'} ${before.moveSan(moves[ply - 1])}`;
  }

  #name() {
    if (this.#hovered < 0) return;
    if (!this.#canWatch) {
      this.#hovered = -1;
      this.#app.ui.tip(null);
      return;
    }
    const { galaxy, ui } = this.#app;
    const { centre, half, game, ply } = this.#swarm.boardAt(this.#hovered);
    const text = this.#moveText(game, ply);
    const at = galaxy.project(add(centre, [0, 1, 0], 1.1 * half), this.#camera);
    ui.tip(text && at.visible ? [text] : null, at);
  }

  // ---- Networks ----

  /** A snapshot, with what it says about the position; its halves are one cloud at first. */
  #take(index) {
    const said = this.#say(index);
    const { net, layout, links, activity, values } = said;
    this.#shown = { entry: { id: 'training', title: 'Training', hidden: net.hidden }, net, layout, links, scale: this.#scale };
    this.#lit = { position: this.#position, net, activity, nodes: values.nodes };
    return said;
  }

  /** One network a frame is worked out ahead, while a single sheet plays. */
  #prepare() {
    for (let i = 0; i <= this.#last; i++) {
      if (this.#signals.has(i)) continue;
      this.#say(i);
      return;
    }
    this.#sayToday();
  }

  /** What today's network says about the position. */
  #sayToday() {
    let said = this.#signals.get(this.#today);
    if (!said) {
      const { net, scale } = this.#app.newest;
      const activity = evaluate(net, this.#position);
      said = { activity, values: signal(net, this.#position, activity, scale) };
      this.#signals.set(this.#today, said);
    }
    return said;
  }

  #say(index) {
    let said = this.#signals.get(index);
    if (!said) {
      const data = this.#data;
      const net = data.net(index);
      const activity = evaluate(net, this.#position);
      const values = signal(net, this.#position, activity, this.#scale);
      // The board is dark, and so are the lines that come from it.
      const { blocks } = edgeBlocks(net);
      values.edges.fill(0, blocks.input.offset, blocks.input.offset + blocks.input.size);
      for (const name in QUIET) {
        const { offset, size } = blocks[name];
        for (let e = offset; e < offset + size; e++) values.edges[e] *= QUIET[name];
      }
      const shift = PARTING.shift * (1 - smoothstep(PARTING.from, PARTING.to, index));
      const layout = shift ? data.layout(index).map((x, i) => (i % 4 === 2 ? x - shift : x)) : data.layout(index);
      said = { net, layout, links: data.links(index), activity, values };
      this.#signals.set(index, said);
    }
    return said;
  }

  /** Puts a snapshot in the place of a network of another shape. */
  #put(index, time, morph) {
    const { galaxy } = this.#app;
    const { net, layout, links, values } = this.#take(index);
    galaxy.setNet(net, layout, links, { time, morph });
    galaxy.setSignal(values, { time: morph ? time : time - 60, travel: morph || 1 });
    this.#index = index;
    this.#settledAt = time + morph;
    this.#strength ??= this.#say(this.#last).values.nodes;
    galaxy.birth = this.#birthAt(this.#grown);
    this.#order = galaxy.birthOrder;
    this.#aimFall();
  }

  /** The page's own change to its newest network, with the board and all that comes from it. */
  #putToday(time) {
    const { galaxy, newest } = this.#app;
    const { net, layout, links, scale, entry } = newest;
    const before = this.#index < 0 ? net.hidden : this.#data.run.hidden;
    // Where nothing has come to be, nothing can turn into it: then it comes star by star.
    const morph = this.#grown < 5 ? 0 : this.#director.still ? PLAN.calm.step : PLAN.change;
    const { activity, values } = this.#sayToday();
    galaxy.setNet(net, layout, links, { time, morph });
    galaxy.setSignal(values, { time: morph ? time : time - 60, travel: morph || 1 });
    this.#shown = { entry, net, layout, links, scale };
    this.#lit = { position: this.#position, net, activity, nodes: values.nodes };
    this.#index = this.#today;
    this.#settledAt = time + morph;
    if (morph) {
      this.#grown = this.#last;
      this.#growing = null;
      this.#app.hear((sound, now) => sound.morph(now, morph, before, net.hidden, net.deep));
    }
  }

  /** The light falls to the stars, to the first one first. */
  #aimFall() {
    const { net, layout } = this.#shown;
    const { position } = placeNodes(net, layout);
    const { fall, strands } = this.#field;
    const apart = Math.max(1, Math.floor(this.#order.length / strands));
    const at = (k) => 3 * this.#order[k * apart];
    fall.target = (k) => [...position.subarray(at(k), at(k) + 3)];
  }

  /** At most once a frame: from the network on show to the wanted one. */
  #follow(time) {
    if (this.#wanted === this.#index || time < this.#settledAt) return;
    if (this.#mode === 'show' && this.#seconds < PLAN.dark) return;
    if (this.#wanted === this.#today) {
      this.#putToday(time);
      return;
    }
    if (this.#index < 0 || this.#index === this.#today) {
      this.#put(this.#wanted, time, this.#mode === 'show' ? 0 : this.#director.still ? PLAN.calm.step : PLAN.change);
      return;
    }
    const near = Math.abs(this.#wanted - this.#index) === 1;
    this.#index = this.#wanted;
    const { layout, links, values } = this.#take(this.#index);
    this.#app.galaxy.evolve({ layout, links, signal: values }, { time, seconds: this.#pace(near) });
    this.#aimFall();
    if (time - this.#sounded >= GAP.step) {
      this.#sounded = time;
      this.#hear('step', { x: 0.1, strength: near ? 1 : 0.6 });
    }
  }

  /** How long the stars take: in the show a little longer than until the next snapshot, so that they flow. */
  #pace(near) {
    if (this.#director.still) return PLAN.calm.step;
    if (this.#mode === 'leaving') return 0.7 * PLAN.leave;
    if (this.#mode === 'show') {
      const next = this.#times[this.#wanted + 1] ?? this.#times[this.#wanted] + PLAN.training.pace;
      const seconds = next - this.#times[this.#wanted];
      return Math.max(0.9 * seconds, Math.min(2.2 * seconds, 0.9));
    }
    return near ? PLAN.step : PLAN.scrub;
  }

  /** How far training has come at a second of the show, in snapshots, -1 before the first light has arrived. */
  #grownAt(s) {
    const landed = PLAN.fall + this.#field.flight;
    const { start } = PLAN.training;
    if (s < start) return -1 + clamp((s - landed) / (start - landed), 0, 1);
    const seconds = s - start;
    const i = snapshotAt(this.#times, seconds);
    if (i >= this.#last) return this.#last;
    return i + clamp((seconds - this.#times[i]) / Math.max(1e-6, this.#times[i + 1] - this.#times[i]), 0, 1);
  }

  /** What of the network has come to be; null for all of it. */
  #birth() {
    const s = this.#seconds;
    const show = this.#mode === 'show';
    if (show && s < PLAN.dark) {
      const left = 1 - part([0, PLAN.dark - 0.15], s);
      const full = this.#birthAt(this.#before.grown);
      // First what is last in the network, then the stars.
      const out = (from, to) => clamp((left - from) / (to - from), 0, 1);
      return { sun: full.sun * out(0.75, 0.95), rings: full.rings * out(0.5, 0.95), lines: full.lines * out(0.35, 1), links: full.links * out(0.25, 0.95), stars: full.stars * out(0, 0.9) };
    }
    if (this.#index < 0) return this.#birthAt(-1.01);
    if (this.#time < this.#settledAt) return null;
    if (this.#grown >= this.#last && (!show || s >= PLAN.sun[1])) return null;
    const birth = this.#birthAt(this.#grown);
    if (show) birth.sun = during(PLAN.sun, s);
    return birth;
  }

  #birthAt(grown) {
    const birth = { order: this.#strength };
    // A few at first, then more and more.
    for (const kind in GROWTH) birth[kind] = part(GROWTH[kind], grown) ** (kind === 'stars' ? 2.2 : 1.4);
    if (grown >= 0) birth.stars = mix(birth.stars, 1, this.#levels.dust);
    return birth;
  }

  // ---- The course ----

  /** The games that are lit: always a little more than the picture holds, so that they pass by the lens. */
  #shownAt(s) {
    const { games } = this.#data.run.data;
    if (s <= PLAN.away[0]) return 1;
    if (s >= PLAN.away[1] - 1.2) return games;
    const t = part(PLAN.away, s);
    const reach = this.#awayPose(s).distance * 1.5 * Math.exp(2.2 * smoothstep(0.5, 0.92, t));
    return clamp(this.#field.within(reach), 1, games);
  }

  #widerAt = (s) => part(PLAN.wider, s) ** 1.5;

  #showLevels(s, time) {
    const before = this.#before;
    const leaving = 1 - part([0, 0.8 * PLAN.dark], s);
    const dawn = during([PLAN.sink[0] + 6, PLAN.sun[1]], s);
    const landed = during([PLAN.today, PLAN.today + 1.6], s);
    if (s < PLAN.dark) return { ...before, dust: 0, rate: 0, copies: 0, field: before.field * leaving, sheets: before.sheets * leaving, table: before.table * (1 - during(PLAN.table, s)), room: before.room * leaving };
    return {
      dust: 1 - smoothstep(0, 1.5, time - this.#resumed),
      rate: s < PLAN.fall ? 0 : mix(0.02, 1, during(PLAN.stream, s)) * (1 - during(PLAN.dry, s)),
      field: s < PLAN.away[0] ? 0 : 1,
      copies: this.#widerAt(s),
      collapse: part(PLAN.collapse, s) ** 1.6,
      sheets: s < PLAN.sink[1] ? 1 : 1 - during(PLAN.again, s),
      table: landed,
      room: Math.max(SHOWN.room * dawn * (1 - during(PLAN.again, s)), landed),
    };
  }

  #runShow(time) {
    const s = this.#seconds;
    if (s >= PLAN.dark) this.#wanted = s < PLAN.training.start ? 0 : s >= PLAN.today ? this.#today : snapshotAt(this.#times, s - PLAN.training.start);
    this.#levels = this.#showLevels(s, time);
    if (s > PLAN.first[1] && this.#signals.size <= this.#today) this.#prepare();
    if (this.#index !== this.#today) this.#grown = this.#grownAt(s);
    const at = (moment, type, details) => {
      if (s >= moment && s < moment + 0.5) this.#once(type, details);
    };
    at(PLAN.spark, 'spark');
    at(PLAN.fall + this.#field.flight, 'star');
    at(PLAN.training.start + PLAN.training.slow * PLAN.training.pace, 'order', { seconds: PLAN.order });
    at(PLAN.sun[0], 'end');
    for (const [type, [start, end]] of LONG) at(start, type, { seconds: end - start });
    if (s >= PLAN.finish) this.#toFree(time, PLAN.join);
  }

  /** The show is over, by itself or by the visitor; the camera glides over into his hand. */
  #toFree(time, seconds) {
    this.#watched = this.#hovered = -1;
    this.#app.ui.tip(null);
    this.#mode = 'free';
    this.#playing = false;
    this.#join = { from: this.#view, start: time, seconds };
    this.#home(time, 0);
  }

  #endShow(time) {
    this.#quiet();
    // Out of the darkening of the page's own network it is only a step to the small one.
    if (this.#index < 0) {
      this.#put(0, time, 0);
      this.#grown = -1;
    }
    this.#toFree(time, PLAN.skip);
  }

  #aim(to, seconds = PLAN.level) {
    this.#change = { from: { ...this.#levels }, to, start: this.#time, seconds };
  }

  /** In the free part: what a jump on the bar has brought or taken appears or goes one by one. */
  #grow(time) {
    const to = Math.min(this.#wanted, this.#last);
    if (time < this.#settledAt) {
      this.#growing = null;
      return;
    }
    if (this.#growing?.to !== to) {
      if (this.#grown === to) return;
      const jump = Math.abs(to - this.#grown);
      const longest = this.#director.still ? PLAN.calm.step : this.#mode === 'leaving' ? 0.8 * PLAN.leave : PLAN.grow;
      this.#growing = { from: this.#grown, to, start: time, seconds: longest * Math.min(1, 0.25 + jump / 20) };
    }
    const { from, start, seconds } = this.#growing;
    this.#grown = mix(from, to, clamp((time - start) / seconds, 0, 1));
    if (this.#grown === to) this.#growing = null;
  }

  #applyLevels(time) {
    if (this.#change && this.#mode !== 'show') {
      const { from, to, start, seconds } = this.#change;
      const k = smoothstep(start, start + seconds, time);
      for (const name in to) this.#levels[name] = mix(from[name], to[name], k);
      if (k === 1) this.#change = null;
    }
    const { galaxy, board } = this.#app;
    const { rate, field: light, copies, collapse, sheets, table, room } = this.#levels;
    const show = this.#mode === 'show';
    const { snapshots, data } = this.#data.run;
    const field = this.#field;
    const shown = show && this.#seconds >= PLAN.dark ? this.#shownAt(this.#seconds) : data.games;
    const i = clamp(Math.floor(this.#grown), 0, this.#last);
    const trained = mix(snapshots[i].positions, snapshots[Math.min(i + 1, this.#last)].positions, clamp(this.#grown - i, 0, 1));
    Object.assign(field, { light, copies, collapse, shown, clock: this.#clock, spent: trained / data.positions });
    field.fall.rate = rate;
    const forming = show && this.#seconds < PLAN.away[0] ? during(PLAN.first, this.#seconds) : 1;
    Object.assign(this.#swarm, { count: show && this.#seconds >= PLAN.dark ? Math.min(this.#data.games.length, shown === 1 ? forming : shown) : this.#data.games.length, light: sheets, clock: Math.max(0, this.#clock - this.#clockStart) });
    const birth = this.#birth();
    galaxy.birth = birth;
    galaxy.body.light = birth && birth.stars <= 0 ? 0 : 1;
    galaxy.room = room;
    board.light = table;
  }

  // ---- The camera ----

  get #aspect() {
    const { cssWidth, cssHeight } = this.#app.galaxy;
    return cssWidth / cssHeight;
  }

  /**
   * The closest framing of some points for the shape of this picture. `room`: what
   * stays free at its left, top, right and bottom, in parts of its width or height.
   */
  #frame(angles, points, [left, top, right, bottom] = [0.03, 0.1, 0.05, 0.16]) {
    // `fit` counts on a picture of 16:9.
    const wide = (this.#aspect * 9) / 16;
    const margin = (free) => 0.5 - (0.5 - free) * wide;
    return { ...fit(angles, { points, room: [margin(left), top, margin(right), bottom] }), wide: 0 };
  }

  /** The places between which the camera of the show travels. */
  #plan() {
    this.#planned = this.#aspect;
    const tall = this.#planned < 0.8;
    const { centre, normal, half } = this.#swarm.boardAt(0);
    const field = this.#field;
    const middle = field.centre;
    const first = [...centre];
    const facing = { azimuth: Math.atan2(normal[0], normal[2]), elevation: Math.asin(clamp(normal[1], -1, 1)) };
    // Half the height of the picture that the sheet may take, for the narrower side.
    const lens = { fov: 40, aperture: 0 };
    const free = Math.tan((lens.fov * DEG) / 2) * Math.min(1, this.#planned);
    const alone = { target: first, azimuth: facing.azimuth - 6 * DEG, elevation: facing.elevation + 5 * DEG, distance: half / (0.6 * free), up: field.normal, ...lens };
    // Directions in the plane of the field, and up from it.
    const up = field.normal;
    const inPlane = (v) => normalize(add(v, up, -dot(v, up)));
    const from = (at, way, { distance, above, fov }) => poseOf({ eye: add(add(at, way, distance * Math.cos(above * DEG)), up, distance * Math.sin(above * DEG)), target: at, fov, up });
    const glide = from(first, inPlane(normal), FLIGHT.glide);
    const eye = add(glide.target, directionOf(glide), glide.distance);
    const wide = { fov: 46, aperture: 0 };
    this.#poses = {
      alone,
      glide,
      clearing: poseOf({ eye, target: middle, fov: glide.fov, up }),
      small: aimedAt(LOBE.middle, this.#frame(tall ? { azimuth: -62, elevation: 24, ...wide } : { azimuth: -9, elevation: 9, ...wide }, NETWORK, [0.1, 0.14, 0.1, 0.19])),
      far: from(middle, inPlane(sub(eye, middle)), FLIGHT.far),
      home: tall
        ? this.#frame({ azimuth: -76, elevation: 36, fov: 42 }, [...TABLE, ...NETWORK], [0.03, 0.1, 0.03, 0.16])
        : this.#frame({ azimuth: -4, elevation: 13 }, [...TABLE, ...NETWORK], [0.012, 0.08, 0.012, 0.15]),
    };
    // The look goes after the first spark.
    const way = sub(middle, first);
    this.#poses.gaze = add([0, 0, 0], way, (0.9 * half) / length(way));
  }

  #awayPose(s) {
    const { alone, glide, gaze } = this.#poses;
    const following = during(PLAN.gaze, s);
    const from = { ...alone, target: add(alone.target, gaze, following) };
    const pose = between(from, glide, travel(part(PLAN.away, s), 0.3, 0.32));
    const { degrees, from: near, to: gone } = FLIGHT.aside;
    const aside = degrees * DEG * smoothstep(Math.log(near), Math.log(gone), Math.log(pose.distance));
    return { ...pose, azimuth: pose.azimuth + aside, target: turned(pose, aside) };
  }

  #coursePose(s, time) {
    const { clearing, small, far } = this.#poses;
    if (s < PLAN.again[0]) {
      const onTheSpot = turning(this.#awayPose(s), clearing, travel(part(PLAN.turn, s), 0.5, 0.5));
      return between(onTheSpot, small, travel(part(PLAN.sink, s), 0.35, 0.45));
    }
    if (s < PLAN.home[0]) return between(small, far, travel(part(PLAN.again, s), 0.35, 0.35));
    return between(far, this.#pagePose(time), travel(part(PLAN.home, s), 0.3, 0.45));
  }

  #pagePose(time) {
    const page = this.#app.director;
    page.aspect = this.#aspect;
    return poseOf(page.update(time));
  }

  /** What the visitor has turned in the show; it is given back when he lets go. */
  #withHand(pose, seconds) {
    const hand = this.#hand;
    const idle = this.#time - hand.touched;
    if (idle > 2.5) hand.goal = hand.goal.map((x) => x * Math.exp(-0.6 * seconds));
    const quick = 1 - Math.exp(-7 * seconds);
    hand.azimuth += (hand.goal[0] - hand.azimuth) * quick;
    hand.elevation += (hand.goal[1] - hand.elevation) * quick;
    hand.zoom += (hand.goal[2] - hand.zoom) * quick;
    return { ...pose, azimuth: pose.azimuth + hand.azimuth, elevation: clamp(pose.elevation + hand.elevation, -0.3, 1.45), distance: pose.distance * Math.exp(hand.zoom) };
  }

  #film(time, seconds) {
    const own = this.#director;
    own.aspect = this.#aspect;
    if (this.#planned !== this.#aspect && this.#mode !== 'leaving') {
      this.#plan();
      if (this.#mode === 'free' && this.#watched < 0) this.#home(time, 0.6);
    }
    let pose;
    if (this.#mode === 'leaving') pose = between(this.#leftFrom, this.#pagePose(time), travel(clamp((time - this.#leftAt) / this.#leaving, 0, 1), 0.4, 0.5));
    else {
      // In the dark nobody sees the camera go to the first sheet.
      if (this.#mode === 'free' || this.#watched >= 0) pose = poseOf(own.update(time));
      else if (this.#seconds < PLAN.dark) pose = this.#join.from;
      else pose = this.#withHand(this.#coursePose(this.#seconds, time), seconds);
      if (this.#join && (this.#mode === 'free' || this.#seconds >= PLAN.dark)) {
        const { from, start, seconds: lasts } = this.#join;
        if (time >= start + lasts) this.#join = null;
        else if (lasts !== PLAN.dark) pose = between(from, pose, travel((time - start) / lasts, 0.4, 0.5));
      }
    }
    this.#view = pose;
    const camera = this.#camera;
    camera.target = [...pose.target];
    camera.up = pose.up; // the field lies a little aslant, and its horizon should stand level
    camera.eye = add(pose.target, directionOf(pose), pose.distance);
    camera.fov = pose.fov;
    camera.aperture = pose.aperture;
    camera.focusDistance = pose.distance;
    return camera;
  }

  // ---- Sound ----

  #hear(type, { x = 0, strength = 1, seconds, fromSeconds } = {}) {
    const progress = clamp(this.#index / this.#last, 0, 1);
    this.#app.hear((sound, now) => sound.training({ type, time: now, x, strength, progress, seconds, fromSeconds }));
  }

  /** Stops whatever sound lasts. */
  #quiet() {
    this.#hear('rise', { strength: 0 });
  }

  /** The sound that would last at this second of the show goes on from there. */
  #takeUp() {
    const s = this.#seconds;
    const lasting = LONG.find(([, [start, end]]) => s > start && s < end);
    if (lasting) this.#hear(lasting[0], { seconds: lasting[1][1] - lasting[1][0], fromSeconds: s - lasting[1][0] });
  }

  #once(type, details) {
    if (this.#told.has(type)) return;
    this.#told.add(type);
    this.#hear(type, details);
  }

  /** On a slow machine fewer points are drawn, each for several games. */
  #thinOut(seconds) {
    const pace = this.#slowness;
    // The page first gives up some of its sharpness.
    if (this.#levels.field <= 0 || seconds === 0 || this.#app.galaxy.frame.pixelRatio > 1) return;
    pace.spent += seconds;
    pace.frames++;
    if (pace.spent < SLOW.over) return;
    if (pace.spent / pace.frames > SLOW.frame) this.#field.step = Math.min(SLOW.most, 2 * this.#field.step);
    pace.spent = pace.frames = 0;
  }

  // ---- The frame ----

  update(time) {
    if (this.#mode === 'away') return this.#app.director.update(time);
    const seconds = Math.max(0, time - this.#time);
    this.#time = time;
    this.#thinOut(seconds);
    const watching = this.#mode === 'show' && this.#watched >= 0;
    const goesOn = this.#mode === 'show' && this.#playing && !watching;
    if (this.#mode !== 'show' || goesOn || watching) this.#clock += seconds;
    if (watching) this.#field.fall.start += seconds; // the games play on, the show does not
    if (this.#mode === 'show') {
      if (goesOn) this.#seconds += seconds;
      this.#runShow(time);
    }
    this.#follow(time);
    if (this.#mode !== 'show') this.#grow(time);
    this.#applyLevels(time);
    this.#turnBoards(seconds);
    const camera = this.#film(time, seconds);
    this.#name();
    this.#score(time);
    if (this.#mode === 'leaving' && !this.busy(time)) this.#depart();
    return camera;
  }

  #depart() {
    const { galaxy, board } = this.#app;
    this.#mode = 'away';
    this.#swarm.light = this.#field.light = 0;
    galaxy.birth = null;
    galaxy.body.light = galaxy.room = board.light = 1;
  }

  /**
   * The number beside the sun follows it, as in main.js; without a sun there is
   * none. With a board before the eye it is what the engine's search said about
   * the last move there.
   */
  #score(time) {
    const { galaxy, ui } = this.#app;
    if (this.#near.board === this.#watched && this.#near.turned > 0.5) {
      const { game, ply } = this.#swarm.boardAt(this.#watched);
      ui.score(this.#data.games[game].scores[Math.max(0, ply - 1)] / 100);
      return;
    }
    const { birth } = galaxy;
    // Nor is there one on the way from the small network to today's: it comes back when that one's sun has clicked in.
    const isBetween = this.#mode === 'show' && this.#seconds >= PLAN.again[0] && (this.#index !== this.#today || time < this.#settledAt);
    if (!this.#shown || isBetween || (birth && birth.sun < 0.5)) {
      ui.score(null);
      return;
    }
    const { score } = nodeIds(this.#shown.net);
    const value = galaxy.current(time).nodes[score];
    const settled = Math.abs(value - this.#lit.nodes[score]) < 1e-6;
    ui.score(settled ? this.#lit.activity.white / 100 : 4 * Math.atanh(clamp(value, -0.9999999, 0.9999999)));
  }
}
