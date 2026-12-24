// The scene Training: the network of the page comes apart into noise, one small
// board plays and sends its first position over, many follow, and a small
// network grows out of the noise, snapshot by snapshot of a real training run.
//
// First a show of about 50 seconds that follows PLAN, then the visitor is free
// to scrub, orbit and look closer. Everything moves by the time given to `update`.

import { Camera, Director, HALVES, NETWORK, SHOTS, add, fit, length, path, quintic, sub } from '../camera.js';
import { CurvePass } from '../gl/curve.js';
import { SWARM_OUTLINE, SwarmPass } from '../gl/swarm.js';
import { calibrate, evaluate, signal } from '../net.js';
import { edgeBlocks, nodeIds, placeNodes } from '../scene.js';
import { loadTraining } from '../training/data.js';

export const ABOUT = 'Here a small network of 256 stars a side is trained from noise. The big one was trained on 7.6 billion positions. The falling line is its error on positions it was not trained on.';

// Seconds, those of the show from its start.
const PLAN = {
  loosen: 2.6, // the network comes apart
  table: [0, 1.6], // the large board goes dark
  dim: [1.8, 5], // the noise steps back, while one board is alone
  dimmed: 0.4,
  first: [2.4, 6.8], // the first small board forms
  spark: 7.8, // its first position leaves
  flicker: [0.1, 1], // the star it reaches lights, and goes out
  boards: [10.6, 20.5], // all the others
  gather: 2.6, // how slowly they begin: 1 would be steady
  stream: [11, 22],
  light: [13, 20], // the noise comes forward again
  curve: [18.5, 21],
  training: {
    start: 19.5,
    slow: 12, // so many snapshots come one by one,
    pace: 1.1, // each for so long,
    flow: 14, // and all the others in this time
    ramp: [8, 6], // over so many of them it gathers speed, and loses it at the end
  },
  thin: [47, 50.5], // the stream ends; from the first moment on no board begins a new game
  order: 6, // the slow swell while the clusters part
  end: 48.8, // the last chord
  middle: 25, // the network stands in the middle
  close: 51, // the camera has arrived
  finish: 53,

  arrive: 3.4, // the camera of the page hands over to that of the show
  settle: 4, // and that one, at the end, to the visitor's
  skip: 3.2, // to the end, when the visitor does not wait for it
  leave: 2.2,
  step: 0.8, // of the stars from one snapshot to the next, by the buttons
  scrub: 0.4, // and by the bar
  level: 1.2, // lights of the parts coming and going in the free part
  near: 2.2, // the camera to a small board, which turns into a real one, and back
  far: 0.7, // for that board to become small again
  calm: { step: 0.2, clock: 600, until: 60 }, // for those who want less motion: all games are long over
};

const RATE = [0.08, 1]; // of the stream: with one board, with all
const RESTING = { rate: 0, swarm: 0.55, body: 1, curve: 0.8, table: 0 };
const RUNNING = { ...RESTING, rate: 1, swarm: 1, curve: 1 };
const GONE = { rate: 0, swarm: 0, body: 1, curve: 0, table: 1 };
const GAP = { step: 0.1, spark: 0.12 }; // seconds between two sounds
const QUIET = { pair: 0.6, mix: 0.68 }; // so small a network has few lines, which would outshine its stars
const SAMPLES = 12; // positions by which the lines are scaled

const clamp = (x, low, high) => Math.min(high, Math.max(low, x));
const mix = (a, b, k) => a + (b - a) * k;
const smoothstep = (a, b, x) => {
  const t = clamp((x - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};
const during = ([start, end], x) => smoothstep(start, end, x);

function positionsText(n) {
  if (n < 1e6) return `${n.toLocaleString('en-US')} positions`;
  return `${(n / 1e6).toFixed(1)} million positions`;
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

export class TrainingScene {
  #app;
  #loading = null;
  #data;
  #last; // number of the last snapshot
  #times; // see `timetable`
  #scale;
  #swarm;
  #curve;
  #along; // place of each snapshot on the curve
  #games = new Map(); // replayed for their moves in words
  #director; // the camera in the visitor's hand

  #mode = 'away'; // 'show', 'free', 'leaving'
  #time = 0;
  #entered = 0;
  #seconds = 0; // of the show
  #playing = false;
  #clock = 0; // of the small boards
  #clockStart = 0; // the second of the show at which it starts
  #run = null; // training running once more in the free part: seconds in `times`
  #leftAt = 0;

  #position; // the one the network scores all the time
  #signals = new Map();
  #index = 0; // the snapshot on show
  #wanted = 0;
  #shown = null;
  #lit = null;
  #star = -1; // where the first position lands
  #flicker = 0; // 0 still to come, 1 lit, 2 over
  #line = { from: 0, to: 0, start: 0, seconds: 1 }; // how far the curve is drawn

  #levels = { ...GONE, count: 0 };
  #change = null; // { from, to, start, seconds } of the levels
  #flight; // the camera of the show
  #following = false; // it is on
  #framings; // { end }
  #planned = 0; // the shape of the picture they are made for
  #camera = new Camera();
  #parting = null; // the camera as it was when the scene was left

  #hovered = -1;
  #watched = -1;
  #near = { board: 0, turned: 0 }; // the small board that is a real one, 0..1, and which
  #sounded = { any: -1, step: -1 };
  #told = new Set(); // events that come once in a show

  constructor(app) {
    this.#app = app;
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
    const { snapshots } = data.run;
    this.#last = snapshots.length - 1;
    this.#times = timetable(snapshots.length);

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
    this.#aimSparks(swarm, data);
    const curve = new CurvePass(galaxy.gl);
    // Both ways the logarithm: the first steps change most.
    const first = snapshots.find(({ positions }) => positions > 0)?.positions ?? 1;
    const far = snapshots.map(({ positions }) => Math.log1p(positions / first));
    const losses = snapshots.map(({ heldOut }) => Math.log(heldOut));
    const low = Math.min(...losses);
    const range = Math.max(...losses) - low || 1;
    this.#along = far.map((x) => x / (far.at(-1) || 1));
    curve.setPoints(new Float32Array(losses.flatMap((loss, i) => [this.#along[i], (loss - low) / range])));

    swarm.light = 0;
    curve.light = 0;
    for (const { pass, light } of swarm.passes) galaxy.addPass(pass, { light });
    galaxy.addPass(curve, { light: true });
    this.#data = data;
    this.#swarm = swarm;
    this.#curve = curve;
  }

  /** Every strand of the stream ends in a star at the near side of a half; the very first position in one of the noise. */
  #aimSparks(swarm, data) {
    // The strands run from the lowest to the highest, White's half first, and must not cross.
    const half = swarm.strands / 2;
    const near = (snapshot, side) => {
      const net = data.net(snapshot);
      const { star } = nodeIds(net);
      const { position } = placeNodes(net, data.layout(snapshot));
      return Array.from({ length: net.hidden }, (_, i) => star + side * net.hidden + i)
        .map((node) => ({ node, at: [...position.subarray(3 * node, 3 * node + 3)] }))
        .sort((a, b) => a.at[0] - b.at[0])
        .slice(0, 4 * half)
        .sort((a, b) => a.at[1] - b.at[1]);
    };
    const [first] = near(0, 0);
    const halves = [near(this.#last, 0), near(this.#last, 1)];
    this.#star = first.node;
    swarm.target = (k) => (k === 0 ? first.at : halves[Math.floor(k / half)][4 * (k % half) + 2].at);
  }

  // ---- Coming and going ----

  enter(time) {
    const { galaxy, director, ui } = this.#app;
    const calm = director.still;
    const swarm = this.#swarm;
    this.#time = this.#entered = time;
    this.#position = this.#app.position;
    this.#signals.clear();
    this.#change = null;
    this.#run = null;
    this.#hovered = this.#watched = -1;
    this.#sounded = { any: -1, step: -1 };
    this.#told.clear();
    ui.tip(null);
    ui.ring(null);
    galaxy.focus(-1, time);

    swarm.reset();
    this.#near = { board: 0, turned: 0 };
    this.#clockStart = PLAN.spark - swarm.firstSpark;
    swarm.until = calm ? PLAN.calm.until : PLAN.thin[0] - this.#clockStart;
    this.#clock = calm ? PLAN.calm.clock : 0;

    this.#director = new Director();
    this.#director.still = calm;
    this.#director.aspect = this.#aspect;
    this.#planFlight();
    this.#director.shot(this.#framings.end, { time, seconds: 0 });

    this.#index = this.#wanted = calm ? this.#last : 0;
    const { net, layout, links, values } = this.#take(this.#index);
    const morph = calm ? PLAN.calm.step : PLAN.loosen;
    galaxy.setNet(net, layout, links, { time, morph });
    galaxy.setSignal(values, { time, travel: morph });
    const at = this.#along[this.#index];
    this.#line = { from: at, to: at, start: time, seconds: 1 };

    this.#seconds = 0;
    this.#flicker = 0;
    this.#playing = this.#following = !calm;
    this.#mode = calm ? 'free' : 'show';
    this.#levels = calm ? { ...RESTING, count: this.#boards } : this.#showLevels(0);
    this.#hear('loosen', { seconds: morph });
  }

  /** Lets everything of the scene go; the page puts its own network back when this is over. */
  leave(time) {
    this.#time = time;
    if (this.#mode === 'away' || this.#mode === 'leaving') return;
    const { ui, galaxy } = this.#app;
    ui.tip(null);
    galaxy.focus(-1, time);
    this.#hovered = this.#watched = -1;
    this.#run = null;
    this.#parting = { eye: [...this.#camera.eye], target: [...this.#camera.target], fov: this.#camera.fov, aperture: this.#camera.aperture };
    this.#mode = 'leaving';
    this.#leftAt = time;
    if (!this.#isLoosening) this.#wanted = this.#last;
    this.#aim({ ...GONE, count: this.#levels.count }, this.#leaving * 0.8);
  }

  get #leaving() {
    return this.#director.still ? PLAN.calm.step : PLAN.leave;
  }

  busy(time) {
    if (this.#mode === 'leaving') return time < this.#leftAt + this.#leaving;
    return this.#mode === 'show' && time < this.#entered + PLAN.loosen;
  }

  // ---- What the page shows ----

  get interface() {
    if (!this.#data) return { title: 'Training', line: '', playing: false, bar: { value: 0, max: 1, label: '' }, canBack: false, canNext: false };
    const { positions } = this.#data.run.snapshots[this.#index];
    const label = positionsText(positions);
    return {
      title: 'Training',
      line: label,
      playing: this.#mode === 'show' ? this.#playing : this.#run !== null,
      bar: { value: this.#wanted, max: this.#last, label },
      canBack: this.#wanted > 0,
      canNext: this.#wanted < this.#last,
    };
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

  /** Pause and go on; after the show, training from the snapshot on show, or from the start. */
  play() {
    if (this.#mode === 'show') this.#playing = !this.#playing;
    else if (this.#mode === 'free' && this.#run !== null) this.#stop();
    else if (this.#mode === 'free') {
      const from = this.#wanted === this.#last ? 0 : this.#wanted;
      this.#wanted = from;
      this.#run = from ? this.#times[from] : -PLAN.training.pace;
      this.#swarm.restart(-1);
      this.#aim(RUNNING);
    }
  }

  back(time) {
    this.seek(this.#wanted - 1, time);
  }

  next(time) {
    this.seek(this.#wanted + 1, time);
  }

  /** `value` is the number of a snapshot: they stand evenly on the bar, as the network changes evenly from one to the next. */
  seek(value, time = this.#time) {
    if (this.#mode !== 'show' && this.#mode !== 'free') return;
    const to = clamp(Math.round(value), 0, this.#last);
    if (this.#mode === 'show') this.#endShow(time);
    else if (this.#run !== null) this.#stop();
    this.#wanted = to;
  }

  key({ key }, time = this.#time) {
    if (key !== 'Escape') return false;
    if (this.#mode === 'show') {
      this.#endShow(time);
      this.#wanted = this.#last;
      return true;
    }
    return this.#unwatch(time);
  }

  close(time = this.#time) {
    this.look(null, time);
  }

  /** True while a small board is meant, or nothing can be: then the page leaves the pointer alone. */
  point(x, y) {
    if (this.#mode !== 'free') return true;
    this.#hovered = x === null ? -1 : this.#boardUnder(x, y);
    if (this.#hovered < 0) this.#app.ui.tip(null);
    return this.#hovered >= 0;
  }

  press(x, y, time = this.#time) {
    if (this.#mode !== 'free') return true;
    const board = this.#boardUnder(x, y);
    if (board < 0) return false;
    if (board !== this.#watched) this.#watch(board, time);
    return true;
  }

  orbit(dx, dy) {
    if (this.#mode === 'leaving') return true;
    this.#takeCamera();
    this.#director.orbit(dx, dy);
    return true;
  }

  wheel(d) {
    if (this.#mode === 'leaving') return true;
    this.#takeCamera();
    this.#director.zoom(d);
    return true;
  }

  /** Eases the camera to a framing, as Director.shot; null brings it back to the network. */
  look(framing, time = this.#time, seconds = PLAN.near) {
    if (this.#mode === 'leaving' || this.#mode === 'away') return;
    this.#watched = -1;
    if (this.#run === null && this.#mode === 'free') this.#aim(RESTING);
    this.#moveCamera(framing ?? this.#framings.end, time, seconds);
  }

  // ---- Small boards ----

  #boardUnder(x, y) {
    const { cssWidth: w, cssHeight: h } = this.#app.galaxy;
    const { origin, direction } = this.#camera.ray((2 * x) / w - 1, 1 - (2 * y) / h, w / h);
    return this.#swarm.pick(origin, direction);
  }

  #watch(board, time) {
    const { centre, eye } = this.#swarm.boardAt(board);
    const framing = { eye: [...eye], target: [...centre], fov: 36, aperture: 0.01, wide: 0.6 };
    this.#swarm.restart(board);
    this.look(framing, time);
    this.#watched = board;
    if (this.#run === null) this.#aim({ ...RESTING, swarm: 1 });
  }

  #unwatch(time) {
    if (this.#watched < 0) return false;
    this.look(null, time);
    return true;
  }

  /** The watched board turns into a real one as the camera comes; another one has to turn back first. */
  #turnBoards(seconds) {
    const near = this.#near;
    const calm = this.#director.still;
    if (near.board === this.#watched) near.turned = calm ? 1 : Math.min(1, near.turned + seconds / PLAN.near);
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
    let played = this.#games.get(game);
    if (!played) this.#games.set(game, (played = [this.#app.Position.fromFen(start)]));
    while (played.length < ply) played.push(played.at(-1).play(moves[played.length - 1]));
    const before = played[ply - 1];
    return `${before.full}${before.stm ? '...' : '.'} ${before.moveSan(moves[ply - 1])}`;
  }

  #name() {
    if (this.#hovered < 0) return;
    const { galaxy, ui } = this.#app;
    const { centre, half, game, ply } = this.#swarm.boardAt(this.#hovered);
    const text = this.#moveText(game, ply);
    const at = galaxy.project(add(centre, [0, 1, 0], 1.1 * half), this.#camera);
    ui.tip(text && at.visible ? [text] : null, at);
  }

  // ---- Snapshots ----

  /** A snapshot with what it says about the position. */
  #take(index) {
    const data = this.#data;
    const net = data.net(index);
    const layout = data.layout(index);
    const links = data.links(index);
    let said = this.#signals.get(index);
    if (!said) {
      const activity = evaluate(net, this.#position);
      const values = signal(net, this.#position, activity, this.#scale);
      // The board is dark, and its lines would run right through the small ones.
      const { blocks } = edgeBlocks(net);
      values.edges.fill(0, blocks.input.offset, blocks.input.offset + blocks.input.size);
      for (const name in QUIET) {
        const { offset, size } = blocks[name];
        for (let e = offset; e < offset + size; e++) values.edges[e] *= QUIET[name];
      }
      said = { activity, values };
      this.#signals.set(index, said);
    }
    this.#shown = { entry: { id: 'training', title: 'Training', hidden: net.hidden }, net, layout, links, scale: this.#scale };
    this.#lit = { position: this.#position, net, activity: said.activity, nodes: said.values.nodes };
    return { net, layout, links, values: said.values };
  }

  /** At most once a frame: from the snapshot on show to the wanted one. */
  #follow(time) {
    if (this.#wanted === this.#index || this.#isLoosening) return;
    const near = Math.abs(this.#wanted - this.#index) === 1;
    const seconds = this.#pace(near);
    this.#index = this.#wanted;
    this.#flicker = 2;
    const { layout, links, values } = this.#take(this.#index);
    this.#app.galaxy.evolve({ layout, links, signal: values }, { time, seconds });
    this.#line = { from: this.#drawn(time), to: this.#along[this.#index], start: time, seconds };
    if (time - this.#sounded.step >= GAP.step) {
      this.#sounded.step = time;
      this.#hear('step', { x: 0.1, strength: near ? 1 : 0.6 });
    }
  }

  /** How long the stars take: in a run a little longer than until the next snapshot, so that they flow. */
  #pace(near) {
    if (this.#director.still) return PLAN.calm.step;
    if (this.#mode === 'leaving') return 0.7 * PLAN.leave;
    if (this.#wanted > 0 && (this.#mode === 'show' || this.#run !== null)) {
      const next = this.#times[this.#wanted + 1] ?? this.#times[this.#wanted] + PLAN.training.pace;
      const seconds = next - this.#times[this.#wanted];
      return Math.max(0.9 * seconds, Math.min(2.2 * seconds, 0.9));
    }
    return near ? PLAN.step : PLAN.scrub;
  }

  get #isLoosening() {
    return this.#time < this.#entered + (this.#director.still ? PLAN.calm.step : PLAN.loosen);
  }

  #drawn(time) {
    const { from, to, start, seconds } = this.#line;
    return mix(from, to, clamp((time - start) / seconds, 0, 1));
  }

  /** The first position has arrived: one star lights and goes out again. */
  #flickerAt(seconds, time) {
    const { flight } = this.#swarm;
    const [up, down] = PLAN.flicker;
    const since = seconds - PLAN.spark - flight;
    if (this.#flicker === 2 || since < (this.#flicker ? up : 0)) return;
    const { layout, links, values } = this.#take(this.#index);
    const lights = this.#flicker === 0;
    const nodes = values.nodes.slice();
    if (lights) nodes[this.#star] = 1;
    this.#app.galaxy.evolve({ layout, links, signal: { ...values, nodes } }, { time, seconds: lights ? up : down });
    this.#flicker++;
  }

  // ---- The show ----

  get #boards() {
    return this.#data.games.length;
  }

  #showLevels(s) {
    const [start, end] = PLAN.boards;
    const others = clamp((s - start) / (end - start), 0, 1) ** PLAN.gather;
    return {
      count: s < start ? during(PLAN.first, s) : 1 + (this.#boards - 1) * others,
      rate: mix(...RATE, during(PLAN.stream, s)) * (1 - during(PLAN.thin, s)),
      swarm: mix(1, RESTING.swarm, during(PLAN.thin, s)),
      body: mix(1, PLAN.dimmed, during(PLAN.dim, s) - during(PLAN.light, s)),
      curve: during(PLAN.curve, s) * mix(1, RESTING.curve, during(PLAN.thin, s)),
      table: 1 - during(PLAN.table, s),
    };
  }

  #runShow(time) {
    const s = this.#seconds;
    const trained = s - PLAN.training.start;
    if (trained < 0) this.#flickerAt(s, time);
    else this.#wanted = Math.max(1, snapshotAt(this.#times, trained));
    this.#levels = this.#showLevels(s);
    if (trained >= PLAN.training.slow * PLAN.training.pace) this.#once('order', { seconds: PLAN.order });
    if (s >= PLAN.end) this.#once('end');
    if (s >= PLAN.finish) {
      this.#mode = 'free';
      this.#following = false;
    }
  }

  /** The visitor goes ahead: all boards come, the camera takes its last place. */
  #endShow(time) {
    this.#mode = 'free';
    this.#swarm.until = this.#clock;
    this.#aim(RESTING, PLAN.level);
    if (this.#following) this.#moveCamera(this.#framings.end, time, PLAN.skip);
  }

  #runAgain(seconds) {
    this.#run += seconds;
    this.#wanted = Math.max(this.#wanted, snapshotAt(this.#times, this.#run));
    if (this.#run < this.#times[this.#last] + PLAN.training.pace) return;
    this.#stop();
    this.#hear('end');
  }

  #stop() {
    this.#run = null;
    this.#swarm.until = this.#clock;
    this.#aim(this.#watched < 0 ? RESTING : { ...RESTING, swarm: 1 });
  }

  #aim(to, seconds = PLAN.level) {
    this.#change = { from: { ...this.#levels }, to: { count: this.#boards, ...to }, start: this.#time, seconds };
  }

  #applyLevels(time) {
    if (this.#change && this.#mode !== 'show') {
      const { from, to, start, seconds } = this.#change;
      const k = smoothstep(start, start + seconds, time);
      for (const name in to) this.#levels[name] = mix(from[name], to[name], k);
      if (k === 1) this.#change = null;
    }
    const { galaxy, board } = this.#app;
    const { count, rate, swarm, body, curve, table } = this.#levels;
    Object.assign(this.#swarm, { count, rate, light: swarm, clock: this.#clock });
    this.#showCurve(curve, time);
    galaxy.body.light = body;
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

  /**
   * The line of the error lies in the lower middle of the picture, on small
   * screens between the score and the transport. Returns whether there is room.
   */
  #placeCurve() {
    const { galaxy, ui } = this.#app;
    const { cssWidth: w, cssHeight: h } = galaxy;
    const { rem } = ui;
    // The layouts of style.css. On large ones the nearest sheets pass at its left.
    const small = w < 900 || h < 520;
    const [left, right] = small ? [0.2, 0.86] : [0.42, 0.74];
    const bottom = h - (small ? 6.8 : 5.1) * rem;
    const top = small ? Math.max(bottom - 0.09 * h, 0.73 * h + 2.8 * rem) : bottom - 0.105 * h;
    this.#curve.box = [left, top / h, right - left, (bottom - top) / h];
    if (bottom - top < 2 * rem) return false;
    if (!ui.panel) return true;
    const { right: aside, bottom: below } = ui.cover;
    // On large screens About is short and ends far above the line it speaks of.
    return below === 0 && (ui.panel === 'about' || right + 0.02 < 1 - aside);
  }

  /** The line, and the word where it begins. A small board before the eye takes their place. */
  #showCurve(light, time) {
    const { galaxy, ui } = this.#app;
    const curve = this.#curve;
    curve.light = this.#placeCurve() ? light * (1 - smoothstep(0, 1, this.#near.turned)) : 0;
    curve.shown = this.#drawn(time);
    if (curve.light > 0) {
      const [left, top] = curve.box;
      const at = { x: left * galaxy.cssWidth - 0.7 * ui.rem, y: top * galaxy.cssHeight };
      ui.word('Error', at, Math.min(1, curve.light / RESTING.curve));
    } else ui.word(null);
  }

  /**
   * One flight from left to right: the first sheet, its spark, the stream, the
   * network. On an upright screen it looks from further behind the sheets, so that
   * they stand below and the network above.
   */
  #planFlight() {
    this.#planned = this.#aspect;
    const tall = this.#planned < 0.8;
    const view = (azimuth, elevation, fov) => (tall ? { azimuth: -40, elevation: 33, fov: 46 } : { azimuth, elevation, fov });
    // The sheets stand in layers of four that go on beyond the picture at the left.
    const layers = (n) => SWARM_OUTLINE.slice(0, 4 * 4 * n);
    const edge = (x) => layers(1).map((p) => p.with(0, Math.max(p[0], x))); // the nearest one, cut off there
    const first = SWARM_OUTLINE.slice(0, 4);
    const net = this.#data.net(0);
    const star = [...placeNodes(net, this.#data.layout(0)).position.subarray(3 * this.#star, 3 * this.#star + 3)];
    const landing = [0, 1, 2].flatMap((k) => [1, -1].map((d) => star.with(k, star[k] + d)));
    const alone = (free) => this.#frame({ azimuth: 8, elevation: 6, fov: 40 }, first, [0.06, free, 0.06, free + 0.04]);

    this.#framings = { end: this.#frame(view(-16, 11, 44), [...edge(-6.2), ...NETWORK]) };
    this.#flight = path([
      { time: 0, ...(tall ? this.#framings.end : SHOTS.whole) },
      { time: PLAN.first[1] - 0.6, ...alone(0.2) },
      { time: PLAN.spark, ...alone(0.17) },
      { time: PLAN.spark + this.#swarm.flight + 0.6, ...this.#frame({ azimuth: tall ? -30 : -20, elevation: tall ? 18 : 9, fov: 42 }, [...first, ...landing]) },
      { time: PLAN.boards[0] + 4.4, ...this.#frame(view(-22, 10, 44), [...layers(1), ...HALVES]) },
      { time: PLAN.boards[1] - 1, ...this.#frame(view(-21, 12, 46), [...layers(tall ? 2 : 6), ...NETWORK]) },
      { time: PLAN.middle, ...this.#frame(view(-19, 11.5, 45), [...edge(-7), ...NETWORK]) },
      { time: PLAN.close, ...this.#framings.end },
    ]);
  }

  /** Gives the camera to the visitor, from exactly where it is. */
  #takeCamera(time = this.#time) {
    if (!this.#following) return;
    this.#following = false;
    const { eye, target, fov, aperture } = this.#camera;
    this.#steady(() => {
      this.#director.shot({ eye: [...eye], target: [...target], fov, aperture, wide: 0 }, { time, seconds: 0 });
      this.#director.update(time);
      this.#director.orbit(0, 0);
    });
  }

  #moveCamera(framing, time, seconds) {
    this.#takeCamera(time);
    this.#director.shot(framing, { time, seconds: this.#director.still ? 0 : seconds });
  }

  /** Without the slight motion that the director adds to a framing: it would begin with a jump. */
  #steady(act) {
    const { still } = this.#director;
    this.#director.still = true;
    act();
    this.#director.still = still;
  }

  #blend(from, to, k) {
    const camera = this.#camera;
    for (let i = 0; i < 3; i++) {
      camera.eye[i] = mix(from.eye[i], to.eye[i], k);
      camera.target[i] = mix(from.target[i], to.target[i], k);
    }
    camera.fov = mix(from.fov, to.fov, k);
    camera.aperture = mix(from.aperture, to.aperture, k);
    camera.focusDistance = length(sub(camera.target, camera.eye));
    return camera;
  }

  #film(time) {
    const page = this.#app.director;
    const own = this.#director;
    own.aspect = this.#aspect;
    if (this.#planned !== this.#aspect && this.#mode !== 'leaving') {
      this.#planFlight();
      if (this.#following) own.shot(this.#framings.end, { time, seconds: 0 });
      else if (this.#watched < 0) own.shot(this.#framings.end, { time, seconds: 0.6 });
    }
    if (this.#mode === 'leaving') {
      page.aspect = this.#aspect;
      return this.#blend(this.#parting, page.update(time), quintic((time - this.#leftAt) / this.#leaving));
    }
    if (!this.#following) {
      const camera = own.update(time);
      return this.#blend(camera, camera, 0);
    }
    const s = this.#seconds;
    const shot = this.#flight(s);
    if (s < PLAN.arrive) {
      page.aspect = this.#aspect;
      return this.#blend(page.update(time), shot, quintic(s / PLAN.arrive));
    }
    return this.#blend(shot, own.update(time), quintic((s - PLAN.finish + PLAN.settle) / PLAN.settle));
  }

  // ---- Sound ----

  #hear(type, { x = 0, strength = 1, seconds } = {}) {
    this.#sounded.any = this.#time;
    const progress = this.#index / this.#last;
    this.#app.hear((sound, now) => sound.training({ type, time: now, x, strength, progress, seconds }));
  }

  #once(type, details) {
    if (this.#told.has(type)) return;
    this.#told.add(type);
    this.#hear(type, details);
  }

  #hearSparks(from, to) {
    if (this.#levels.rate <= 0 || this.#levels.swarm <= 0 || to <= from) return;
    if (this.#time - this.#sounded.any < GAP.spark || this.#swarm.sparks(from, to) === 0) return;
    const alone = this.#levels.count <= 1;
    this.#hear('spark', { x: -0.7, strength: alone ? 1 : mix(0.7, 0.35, this.#levels.rate) });
  }

  // ---- The frame ----

  update(time) {
    if (this.#mode === 'away') return this.#app.director.update(time);
    const seconds = Math.max(0, time - this.#time);
    const clock = this.#clock;
    this.#time = time;
    if (this.#mode === 'show') {
      if (this.#playing) this.#seconds += seconds;
      this.#clock = Math.max(0, this.#seconds - this.#clockStart);
      this.#runShow(time);
    } else {
      this.#clock += seconds;
      if (this.#run !== null) this.#runAgain(seconds);
    }
    this.#follow(time);
    this.#applyLevels(time);
    this.#turnBoards(seconds);
    this.#hearSparks(clock, this.#clock);
    const camera = this.#film(time);
    this.#name();
    this.#score(time);
    if (this.#mode === 'leaving' && !this.busy(time)) {
      this.#mode = 'away';
      this.#app.ui.word(null);
    }
    return camera;
  }

  /**
   * The number beside the score follows it, as in main.js. With a small board
   * before the eye it is what the engine's search said about the last move there.
   */
  #score(time) {
    const { galaxy, ui } = this.#app;
    if (this.#near.board === this.#watched && this.#near.turned > 0.5) {
      const { game, ply } = this.#swarm.boardAt(this.#watched);
      ui.score(this.#data.games[game].scores[Math.max(0, ply - 1)] / 100);
      return;
    }
    const { score } = nodeIds(this.#shown.net);
    const value = galaxy.current(time).nodes[score];
    const settled = Math.abs(value - this.#lit.nodes[score]) < 1e-6;
    ui.score(settled ? this.#lit.activity.white / 100 : 4 * Math.atanh(clamp(value, -0.9999999, 0.9999999)));
  }
}
