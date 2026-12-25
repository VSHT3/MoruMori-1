// The scene Training. The network of the page goes out, only its board stays
// and plays. From close above it the camera rises: the board is one of as many
// as there were games to train a small network on, side by side. Each becomes a
// point of light and flies to its place in a wide field. Out of that sparks come
// into the dark clearing, and strike after strike the small network is forged
// there (forge.js). Then the 36 times as many positions of today's network, seen
// from above, and that one itself.
//
// First a show that follows PLAN, then the visitor is free to scrub, orbit and
// look closer. Everything moves by the time given to `update`.

import { Camera, Director, NETWORK, TABLE, add, dot, fit, length, normalize, quintic, sub } from '../camera.js';
import { FORGE, figure, latches, makeForge, rests } from '../forge.js';
import { FIELD_SOURCES, FieldPass } from '../gl/field.js';
import { GLINT_SOURCES, GlintsPass } from '../gl/glints.js';
import { TilesPass, tileSources } from '../gl/tiles.js';
import { compileAhead, pause } from '../gl/util.js';
import { PIECE_HEIGHTS, calibrate, evaluate, signal } from '../net.js';
import { LOBE, edgeBlocks, squarePosition } from '../scene.js';
import { loadTraining } from '../training/data.js';
import { ASCENT, PAGE_GRID, ascent, gridInField, inGrid, inScene, swung } from './ascent.js';
import { crane, eased } from './crane.js';

const TODAY = 7.17e9; // positions the network of today was trained on (docs/threats-v2.md)

// Seconds, those of the show from its start.
const PLAN = {
  dark: 2, // the network of the page has gone out; its board stays
  homewards: 0.6, // the pieces go to where a game begins, for so long:
  gather: 4.5,
  game: 5.2, // it begins; its first moves come ever faster
  slow: 11.2, // now it goes at its own pace: the large move follows
  near: [0.4, 8.2], // the camera comes to the board,
  over: [4.4, 11.4], // over it and down, until its edges are out of the picture
  rim: [8.8, 10.8], // meanwhile it loses its frame
  joined: 11.5, // from here on it is one of all the others. Rest: a move or two, large
  reveal: [13.6, 19.8], // a little up: there is another board beside it. It hardly moves for a while
  up: [17.4, 28.8], // up, while more and more boards come into the picture,
  tilt: [22, 30], // and the look rises to the horizon of them. Rest
  scale: 30.4, // the plane goes over into the field, unseen
  loose: [32.4, 42], // from the horizon on, one by one, they fly to their places as points. Then the field stands. Rest
  climb: [33.2, 42.6], // meanwhile the camera climbs
  crane: [34, 46], // the climb goes over into one long curve (crane.js), to where the network will be and around it
  birth: 48, // after a silence the first spark leaves: here forge.js begins
  told: 42.9, // its sound takes a moment to make: that happens while nothing moves
  join: 2.6, // the camera from where it was to that of the show
  skip: 3.2, // to the end, when the visitor does not wait for it
  leave: 2.2,
  change: 1.8, // from the small network to today's and back, as on the page
  grow: 1.1, // for a network that comes star by star, where none was
  level: 1.4, // lights of the parts coming and going in the free part
  visit: 3.4, // the camera to a board and back
  calm: { step: 0.2, clock: 600 }, // for those who want less motion
  steps: { longest: 4, back: 5 }, // a step on takes its own time, but at most this; back so many times faster
};
{
  // What follows the birth, however long that is.
  const lit = PLAN.birth + FORGE.seconds;
  Object.assign(PLAN, {
    lit,
    again: [lit, lit + 6.4], // the camera draws back once more, and up
    wider: [lit + 1, lit + 6.4], // the light runs out over 36 times the field. Rest, looking straight down
    collapse: [lit + 9.6, lit + 16.2], // everything falls in
    home: [lit + 10.8, lit + 17.8], // and the camera with it
    through: [lit + 13.2, lit + 17.8], // single stars fall past it, to the very end
    today: lit + 16.3, // as it arrives, the small network turns into today's
    finish: lit + 19.4,
  });
}

// The game on the page's board, out of assets/training/games.json. When the camera
// is nearest, it looks at a square (file and rank from 0) in the middle of many
// pieces, and move `ply` is played there, `wait` seconds after the clock has slowed.
const FIRST = { game: 24, ply: 13, square: [3, 2], wait: 1.1 };
// The nearest pieces answer it, one after the other: so many, between these seconds after it has landed (sound.js).
const ANSWER = { pieces: 7, from: 0.09, to: 0.5 };
const AHEAD = 0.3; // so long before their moment the great sounds are called: they make a vacuum before themselves

// Snapshots of the training run: from the first one the forge takes the order in the midst of it.
const MIDDLE = 24;
const TICKS = 10; // of the bar in a second of the forge
const BAR = { forge: Math.round(FORGE.seconds * TICKS), today: Math.round(FORGE.seconds * TICKS) + 24 };
// What the sound takes from the forge.
const HEARD = ['hits', 'locks', 'latches', 'thread', 'weaves', 'turns', 'mirror', 'sun'];
// The networks that can stand there.
// Where `back` and `next` stop: in the rests.
const STOPS = rests().map(({ from, to, name }) => (name === 'sun' ? FORGE.seconds : from + Math.min(0.5, (to - from) / 2)));
const PAGE = -1;
const SMALL = 0;
const NEWEST = 1;

// How the galaxy turns under the camera when that is above it, and in the dive: degrees.
// In sight of the whole it runs on as fast as it came, eases down and gathers again.
const SPIN = (() => {
  const [up, above] = PLAN.again;
  const [falls, there] = PLAN.home;
  const legs = [[1, 0], [above - up - 0.6, 2.8], [falls - above + 0.8, 1], [there - falls - 1.8, 11], [5, 0]]; // seconds, degrees a second
  const points = [[up, 0]];
  for (const [seconds, speed] of legs) points.push([points.at(-1)[0] + seconds, points.at(-1)[1] - seconds * speed]);
  return eased(points, 1.3);
})();
const WELL = [PLAN.home[0], PLAN.home[0] + 0.66 * (PLAN.home[1] - PLAN.home[0])];
const OPEN = 6; // degrees by which the lens opens in the fastest part of the dive

// `glow`: from this distance on things have all of it; `foot`: how far from the middle of the clearing the first board stands; `reach`: so far the
// visitor can go from what he looks at, and stays within the field.
const FLIGHT = { glow: 16, foot: 82, reach: 70, top: { height: 1300, fov: 50, light: 3.2 }, side: 176 };

const LENS = 46;
const HORIZON = 0.45; // light of the field while the network comes to be
const SHOWN = { field: HORIZON, copies: 0, collapse: 0, loose: 1, tiles: 0, table: 0, rim: 1, room: 0.55 };
const LAST = { ...SHOWN, field: 0, collapse: 1, table: 1, room: 1 };
// The sounds that last, and when.
const LONG = [['home', [PLAN.homewards, PLAN.homewards + PLAN.gather]], ['patter', [PLAN.up[0], PLAN.scale]], ['loose', PLAN.loose], ['today', PLAN.again], ['above', [PLAN.again[1], PLAN.home[0]]], ['dive', [PLAN.home[0], PLAN.today]]];
// Where the picture stands still, with some time around.
const RESTS = [[PLAN.over[1] - 1, PLAN.up[0]], [PLAN.tilt[1] - 2, PLAN.loose[0] + 1], [PLAN.loose[1] - 3, PLAN.birth], ...rests().map(({ from, to }) => [PLAN.birth + from - 1, PLAN.birth + to]), [PLAN.wider[1] - 1, PLAN.finish]];
const QUIET = { pair: 0.6, mix: 0.68 }; // so small a network has few lines, which would outshine its stars
const SLOW = { frame: 1 / 24, over: 1, most: 4 }; // frames that take longer, over so many seconds: every second point goes, up to three of four
const SAMPLES = 12; // positions by which the lines are scaled
const NONE = [];
const DEG = Math.PI / 180;

const clamp = (x, low, high) => Math.min(high, Math.max(low, x));
const mix = (a, b, k) => a + (b - a) * k;
const smoothstep = (a, b, x) => {
  const t = clamp((x - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};
const mix3 = (a, b, k) => a.map((x, i) => mix(x, b[i], k));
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

function positionsText(n) {
  if (n < 1e6) return `${whole(Math.round(n))} positions`;
  if (n < 1e9) return `${(n / 1e6).toFixed(1)} million positions`;
  return `${(n / 1e9).toFixed(2)} billion positions`;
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

const sceneOf = (pose) => ({ eye: add(pose.target, directionOf(pose), pose.distance), target: pose.target, fov: pose.fov });

/** Seconds since 0, but the first `soft` of them come up slowly. */
function setOff(s, soft) {
  if (s <= 0) return 0;
  if (s >= soft) return s - soft / 2;
  const x = s / soft;
  return soft * (x ** 3 - x ** 4 / 2);
}

/** From one pose to another that is nearly the same: eye and direction go straight over. */
function melted(a, b, k) {
  if (k <= 0) return a;
  if (k >= 1) return b;
  const turns = 2 * Math.PI * Math.round((b.azimuth - a.azimuth) / (2 * Math.PI));
  const pose = { azimuth: mix(a.azimuth + turns, b.azimuth, k), elevation: mix(a.elevation, b.elevation, k), distance: mix(a.distance, b.distance, k), fov: mix(a.fov, b.fov, k), aperture: 0, up: normalize(mix3(a.up, b.up, k)) };
  pose.target = add(mix3(sceneOf(a).eye, sceneOf(b).eye, k), directionOf(pose), -pose.distance);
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
  #scale;
  #tiles;
  #glints;
  #ring = []; // the pieces around the large move, the nearest first: { distance, x, after, at, white }
  #field;
  #director; // the camera in the visitor's hand

  #mode = 'away'; // 'show', 'free', 'leaving'
  #time = 0;
  #entered = 0;
  #seconds = 0; // of the show
  #playing = false;
  #clock = 0; // of the games and of the falling light
  #grid = PAGE_GRID; // where the plane of boards lies now
  #fieldGrid; // and later
  #opening; // where the game of the first board begins, see TilesPass.movesOf
  #moves = []; // and its moves
  #arrivals; // of the first points at their places in the field: seconds after the first has left, and x from -1 to 1
  #hits = 0; // so many of its moves have been heard
  #played = -1; // the last of them on the page's board; -1 before the first, null when it shows the page's position
  #leftAt = 0;

  #position; // the one on the page's board
  #beginning; // the one a game begins with
  #said = new Map(); // SMALL and NEWEST -> what that network says about it
  #index = PAGE; // the network on show
  #wanted = SMALL;
  #steps = null; // of the forge, see makeForge
  #moments; // of the forge for the sound
  #forged = -1; // its second on show; up to FORGE.seconds, from when on the small network simply stands there
  #stride = null; // { from, to, start, seconds }: on the way to another second in the free part
  #came = -1e9; // when a network began to come where none was
  #settledAt = 0; // until then one network turns into another
  #shown = null;
  #lit = null;

  #levels = { ...SHOWN };
  #change = null; // { from, to, start, seconds } of the levels
  #poses; // the places of the camera in the show
  #crane; // and its long curve
  #planned = 0; // the shape of the picture they are made for
  #hand = { azimuth: 0, elevation: 0, zoom: 0, goal: [0, 0, 0], touched: -1e9 }; // what the visitor adds in the show
  #wasAround = false; // see `#isAround`, in the last frame
  #join = null; // { from, start, seconds }: the camera on its way into a new motion
  #camera = new Camera();
  #view = null; // its pose in the last frame

  #watched = -1;
  #slowness = { spent: 0, frames: 0 };
  #next = null; // what the next frame has to do, because this one had enough
  #told = new Set(); // events that come once in a show

  constructor(app) {
    this.#app = app;
  }

  get about() {
    const { hidden, data } = this.#data.run;
    return `MoruMori played ${whole(data.games)} games against itself, and a small network of ${hidden} stars a side is trained on them here. Today's network was trained on 7.17 billion positions.`;
  }

  // ---- Loading ----

  load(onProgress = () => {}) {
    this.#loading ??= this.#load(onProgress).catch((error) => {
      this.#loading = null;
      throw error;
    });
    return this.#loading;
  }

  /** In small steps, for the page goes on meanwhile. */
  async #load(onProgress) {
    const { galaxy, game, Position } = this.#app;
    const compiled = compileAhead(galaxy.gl, [...FIELD_SOURCES, ...GLINT_SOURCES]);
    const data = await loadTraining(onProgress);
    await Promise.all([compiled, compileAhead(galaxy.gl, tileSources(data.games.length))]);
    this.#last = data.run.snapshots.length - 1;

    // One scale for all snapshots, that of the finished network: the growing light is real.
    let position = (this.#beginning = Position.fromFen(game.start));
    const every = Math.max(1, Math.floor(game.moves.length / SAMPLES));
    const samples = [];
    game.moves.forEach(({ uci }, i) => {
      if (i % every === 0) samples.push(position);
      position = position.play(uci);
    });
    this.#scale = calibrate(data.net(this.#last), samples);

    const field = new FieldPass(galaxy.gl);
    const { centre, normal } = field;
    // The first board stands on the far side of the clearing: from there the camera comes, and goes once half round it.
    const [sine, cosine] = [Math.sin(FLIGHT.side * DEG), Math.cos(FLIGHT.side * DEG)];
    const ahead = [sine, 0, cosine];
    const away = add(ahead, normal, -dot(ahead, normal));
    this.#fieldGrid = gridInField(add(centre, normalize(away), FLIGHT.foot), centre, normal);
    await field.setGames(data.run.data.games, { results: data.results, grid: this.#fieldGrid });
    field.light = 0;
    await pause();
    const tiles = new TilesPass(galaxy.gl);
    tiles.setGames([data.games[FIRST.game], ...data.games.filter((_, i) => i !== FIRST.game)]);
    tiles.tiled = field.tiled;
    tiles.light = 0;
    galaxy.addPass(field, { light: true });
    galaxy.addPass(tiles);
    this.#glints = new GlintsPass(galaxy.gl);
    galaxy.addPass(this.#glints);
    this.#data = data;
    field.seconds = PLAN.loose[1] - PLAN.loose[0];
    this.#tiles = tiles;
    [this.#opening, ...this.#moves] = tiles.movesOf();
    this.#ring = this.#ringAround(this.#moves[FIRST.ply - 1]);
    await pause();
    const { origin, right } = this.#fieldGrid;
    this.#arrivals = field.arrivals(20).map(({ loose, at }) => ({ at: loose * (PLAN.loose[1] - PLAN.loose[0]), x: clamp(dot(sub(at, origin), right) / 50, -1, 1) }));
    this.#field = field;
    await this.#drawOnce();
    this.#say(SMALL);
    await pause();
    this.#forge();
  }

  /**
   * Graphics cards make a shader ready for use when it is first drawn with. That
   * happens here, one after the other, in a picture that nobody sees.
   */
  async #drawOnce() {
    const { galaxy } = this.#app;
    const field = this.#field;
    const { target, eye, up, fov } = inScene(PAGE_GRID, ascent(null, { reveal: 1, up: 1, tilt: 1, climb: 0 }, 1, 16 / 9, [0, 0]));
    const camera = new Camera({ eye, target, up, fov });
    const passes = [
      [this.#tiles, { light: 1, grid: PAGE_GRID, clock: 20 }],
      [field, { light: 1, grid: PAGE_GRID, loose: 0.5, copies: 0.5, clock: 0 }],
      [this.#glints, { glints: [{ at: target, white: true, seconds: 0.1 }] }],
    ];
    field.fall.hits = [{ time: 1, at: [...target], from: add(target, [0, 0, -20]), strong: 1 }];
    for (const [pass, state] of passes) {
      field.fall.time = pass === field ? 0.95 : -Infinity;
      const before = Object.fromEntries(Object.keys(state).map((name) => [name, pass[name]]));
      Object.assign(pass, state);
      galaxy.drawScene(this.#app.time, camera, 0, 0);
      Object.assign(pass, before);
      field.fall.time = -Infinity;
      await pause(60);
    }
  }

  // ---- Coming and going ----

  enter(time) {
    const { galaxy, director, ui } = this.#app;
    const calm = director.still;
    this.#time = this.#entered = time;
    this.#position = this.#app.position;
    this.#said.delete(NEWEST);
    this.#stride = null;
    this.#watched = -1;
    ui.tip(null);
    ui.ring(null);
    galaxy.focus(-1, time);
    ui.score(null); // no number in this scene

    this.#director = new Director();
    this.#director.still = calm;
    this.#director.nearest = 0.3;
    this.#director.farthest = FLIGHT.reach;
    this.#director.aspect = this.#aspect;
    this.#plan();
    this.#home(time, 0);

    this.#index = PAGE;
    this.#shown = this.#lit = null;
    this.#view = this.#pagePose(time);
    this.#played = null;
    if (calm) {
      this.#grid = this.#fieldGrid;
      this.#clock = PLAN.calm.clock;
      this.#mode = 'free';
      this.#seconds = PLAN.finish;
      this.#levels = { ...SHOWN };
      this.#change = this.#join = null;
      this.#playing = false;
      this.#wanted = SMALL;
      this.#forged = FORGE.seconds;
      this.#put(time, 0);
    } else this.#begin(time);
  }

  /** The show from its first second, whatever network is there. */
  #begin(time) {
    this.#mode = 'show';
    this.#seconds = 0;
    this.#playing = true;
    this.#clock = 0;
    this.#played = null;
    this.#wanted = SMALL;
    this.#stride = this.#change = null;
    this.#told.clear();
    const isPage = this.#index !== SMALL;
    this.#before = { ...this.#levels, rim: 1, tiles: 0, loose: 1, table: isPage ? 1 : 0, room: isPage ? 1 : this.#levels.room, field: isPage ? 0 : this.#levels.field };
    this.#start = inGrid(PAGE_GRID, sceneOf(this.#pagePose(time)));
    this.#join = isPage ? null : { from: this.#view, start: time, seconds: PLAN.near[1] };
    this.#hand = { azimuth: 0, elevation: 0, zoom: 0, goal: [0, 0, 0], touched: -1e9 };
    this.#hear('dark', { seconds: PLAN.dark });
    this.#hits = 0;
  }

  #before = null; // the levels from which the show sets out into the dark
  #start; // and the camera, in widths of a board

  /** Lets everything of the scene go. The page then puts its network back, unless it stands there already. */
  leave(time) {
    this.#time = time;
    if (this.#mode === 'away' || this.#mode === 'leaving') return;
    const { ui, galaxy } = this.#app;
    ui.tip(null);
    galaxy.focus(-1, time);
    this.#watched = -1;
    this.#join = null;
    if (this.#mode === 'show') this.#handBack(time);
    this.#mode = 'leaving';
    this.#leftAt = time;
    this.#leftFrom = this.#view;
    this.#quiet();
    this.#stride = null;
    this.#wanted = NEWEST;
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
    return this.#index === NEWEST;
  }

  // ---- What the page shows ----

  get interface() {
    if (!this.#data) return { title: 'Training', line: '', playing: false, bar: { value: 0, max: 1, label: '' }, canBack: false, canNext: false };
    const value = this.#wanted === NEWEST ? BAR.today : clamp(Math.round((this.#stride?.to ?? this.#forged) * TICKS), 0, BAR.forge);
    return {
      title: 'Training',
      line: this.#line(),
      playing: this.#mode === 'show' && this.#playing && this.#watched < 0,
      bar: { value, max: BAR.today, label: value === BAR.today ? positionsText(TODAY) : `Step ${Math.min(STOPS.length, 1 + latches().filter(({ time }) => time * TICKS < value).length)} of ${STOPS.length}` },
      canBack: value > 0,
      canNext: value < BAR.today,
    };
  }

  #line() {
    const { data } = this.#data.run;
    const s = this.#seconds;
    if (this.#mode === 'show') {
      if (s < PLAN.loose[1]) return '';
      if (s < PLAN.birth) return `${whole(data.games)} games`;
      if (s >= PLAN.wider[0]) return positionsText(mix(data.positions, TODAY, this.#widerAt(s)));
    }
    if (this.#index === NEWEST) return positionsText(TODAY);
    return this.#forged >= FORGE.sun ? positionsText(data.positions) : '';
  }

  /** The network on show, for the panels of its nodes: { entry, net, layout, links, scale }; null while nothing can be opened. */
  get shown() {
    return this.#mode === 'free' && this.#isWhole ? this.#shown : null;
  }

  /** What it says: { position, net, activity, nodes }. */
  get lit() {
    return this.#mode === 'free' && this.#isWhole ? this.#lit : null;
  }

  /** Nothing is missing of the network on show. */
  get #isWhole() {
    return this.#index === NEWEST || this.#forged >= FORGE.seconds;
  }

  /** The picture stands still, and nothing may disturb that. */
  get isResting() {
    const s = this.#seconds;
    return this.#mode === 'show' && RESTS.some(([start, end]) => s > start && s < end);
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
    if (this.#index !== SMALL || this.#forged >= FORGE.seconds - 0.1) {
      this.#begin(time);
      return;
    }
    this.#stride = null;
    this.#mode = 'show';
    this.#playing = true;
    this.#seconds = PLAN.birth + this.#forged;
    this.#told.clear();
    this.#join = { from: this.#view, start: time, seconds: PLAN.join };
    this.#takeUp();
  }

  /** From rest to rest. */
  back(time) {
    if (this.#wanted === NEWEST) this.seek(BAR.forge, time);
    else this.#go(STOPS.findLast((stop) => stop < this.#forged - 0.3) ?? 0, time);
  }

  next(time) {
    const to = STOPS.find((stop) => stop > (this.#stride?.to ?? this.#forged) + 0.05);
    if (to === undefined) this.seek(BAR.today, time);
    else this.#go(to, time);
  }

  /** To another second of the forge: on at its own pace, back quickly. */
  #go(to, time) {
    if (this.#mode === 'leaving') return;
    const isElsewhere = this.#mode === 'show' || this.#wanted !== SMALL;
    if (this.#mode === 'show') this.#endShow(time);
    if (isElsewhere) this.#aim(SHOWN, PLAN.change);
    this.#wanted = SMALL;
    const from = clamp(this.#forged, 0, FORGE.seconds);
    const seconds = to > from ? Math.min(to - from, PLAN.steps.longest) : (from - to) / PLAN.steps.back;
    this.#stride = this.#director.still ? null : { from, to, start: time, seconds: Math.max(0.2, seconds) };
    if (this.#director.still) this.#forged = to;
  }

  /** `value` counts tenths of seconds of the forge; the last place is today's network. */
  seek(value, time = this.#time) {
    if (this.#mode !== 'show' && this.#mode !== 'free') return;
    const isToday = value > (BAR.forge + BAR.today) / 2;
    if (isToday && this.#wanted === NEWEST) return;
    if (this.#mode === 'show') this.#endShow(time);
    this.#stride = null;
    if (!isToday) this.#forged = clamp(value / TICKS, 0, FORGE.seconds);
    if (isToday || this.#wanted === NEWEST || this.#change === null) this.#aim(isToday ? LAST : SHOWN, PLAN.change);
    this.#wanted = isToday ? NEWEST : SMALL;
  }

  key({ key }, time = this.#time) {
    if (key !== 'Escape') return false;
    if (this.#unwatch(time)) return true;
    if (this.#mode === 'show') {
      this.seek(BAR.today, time);
      return true;
    }
    return false;
  }

  close(time = this.#time) {
    if (!this.#unwatch(time)) this.look(null, time);
  }

  /** True while a board is meant, or nothing can be: then the page leaves the pointer alone. */
  point() {
    return this.#mode !== 'free';
  }

  /** In the show a board can be watched as long as it is more than a point. */
  get #canWatch() {
    return this.#mode === 'show' && this.#seconds > PLAN.joined && this.#seconds < PLAN.loose[0];
  }

  press(x, y, time = this.#time) {
    if (this.#mode === 'free') return false;
    if (this.#canWatch && this.#watched < 0) this.#watch(this.#boardUnder(x, y), time);
    return true;
  }

  /** In the show a drag turns the picture a little, and the course goes on. */
  orbit(dx, dy) {
    if (this.#mode === 'leaving') return true;
    if (this.#mode === 'show' || this.#isAround) this.#push(-dx * 0.005, dy * 0.005, 0);
    else this.#director.orbit(dx, dy);
    return true;
  }

  wheel(d) {
    if (this.#mode === 'leaving') return true;
    if (this.#mode === 'show' || this.#isAround) this.#push(0, 0, d * 0.0012);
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

  // ---- Boards ----

  #boardUnder(x, y) {
    const { cssWidth: w, cssHeight: h } = this.#app.galaxy;
    const { origin, direction } = this.#camera.ray((2 * x) / w - 1, 1 - (2 * y) / h, w / h);
    return this.#tiles.pick(origin, direction);
  }

  /** The show waits until he has seen enough. */
  #watch(tile, time) {
    if (!tile) return;
    const { centre, eye } = this.#tiles.boardAt(...tile);
    this.#quiet();
    this.#director.shot({ eye: [...eye], target: [...centre], fov: 40, aperture: 0, wide: 0.6 }, { time, seconds: 0 });
    this.#join = { from: this.#view, start: time, seconds: PLAN.visit };
    this.#watched = 1;
  }

  #unwatch(time) {
    if (this.#watched < 0) return false;
    this.#watched = -1;
    this.#join = { from: this.#view, start: time, seconds: PLAN.visit };
    if (this.#playing) this.#takeUp();
    return true;
  }

  #ringAround({ position, move: { to } }) {
    const ring = [];
    position.board.forEach((piece, sq) => {
      if (piece < 0 || sq === to) return;
      const at = squarePosition(sq);
      at[1] += PIECE_HEIGHTS[piece % 6];
      ring.push({ distance: Math.hypot((sq & 7) - (to & 7), (sq >> 3) - (to >> 3)), x: ((sq & 7) - (to & 7)) / 4, at, white: piece < 6 });
    });
    ring.sort((a, b) => a.distance - b.distance).splice(ANSWER.pieces);
    const [closest, farthest] = [ring[0].distance, ring.at(-1).distance];
    for (const piece of ring) piece.after = mix(ANSWER.from, ANSWER.to, (piece.distance - closest) / (farthest - closest || 1));
    return ring;
  }

  /** The second of the show at which the large move lands. */
  get #landing() {
    const { seconds } = this.#moves[FIRST.ply - 1];
    return PLAN.slow + FIRST.wait + seconds;
  }

  /** The clock of the boards at a second of the show: it hurries through the first moves, and then goes evenly. */
  #playAt(s) {
    const reached = this.#moves[FIRST.ply - 1].at - FIRST.wait;
    if (s >= PLAN.slow) return reached + s - PLAN.slow;
    const lasts = PLAN.slow - PLAN.game;
    const u = clamp((s - PLAN.game) / lasts, 0, 1);
    // From 0 to `reached`, at the pace 1 at both ends.
    return u * (1 - u) * (1 - u) * lasts + u * u * (3 - 2 * u) * reached - u * u * (1 - u) * lasts;
  }

  /** The page's board plays the game of the first tile, as long as that is not there itself. */
  #playFirst(time) {
    const { board } = this.#app;
    const s = this.#seconds;
    if (s >= PLAN.joined || s < PLAN.homewards) return;
    if (this.#played === null) {
      this.#played = -1;
      board.setPosition(this.#opening.position, { time, gather: true, duration: PLAN.gather });
    }
    const next = this.#moves[this.#played + 1];
    if (!next || this.#playAt(s) < next.at) return;
    this.#played++;
    const pace = (this.#playAt(s + 0.05) - this.#playAt(s)) / 0.05;
    board.setPosition(next.position, { time, move: next.move, duration: next.seconds / Math.max(1, pace) });
  }

  /** And shows the page's position again. */
  #showPage(time) {
    if (this.#played === null) return;
    this.#played = null;
    this.#app.board.setPosition(this.#position, { time, duration: 0.7 });
  }

  // ---- Networks ----

  /** What a network says about the position, and all that belongs to it: { entry, net, layout, links, scale, activity, values }. */
  #say(which) {
    let said = this.#said.get(which);
    if (said) return said;
    if (which === NEWEST) said = { ...this.#app.newest };
    else {
      const data = this.#data;
      const net = data.net(this.#last);
      said = { entry: { id: 'training', title: 'Training', hidden: net.hidden }, net, layout: data.layout(this.#last), links: data.links(this.#last), scale: this.#scale };
    }
    // No board stands beside the small one: it always has the position a game begins with.
    said.position = which === SMALL ? this.#beginning : this.#position;
    said.activity = evaluate(said.net, said.position);
    said.values = signal(said.net, said.position, said.activity, said.scale);
    if (which === SMALL) {
      // The board is dark, and so are the lines that come from it.
      const { edges } = said.values;
      const { blocks } = edgeBlocks(said.net);
      edges.fill(0, blocks.input.offset, blocks.input.offset + blocks.input.size);
      for (const name in QUIET) {
        const { offset, size } = blocks[name];
        for (let e = offset; e < offset + size; e++) edges[e] *= QUIET[name];
      }
    }
    this.#said.set(which, said);
    return said;
  }

  /** Something a frame is worked out ahead, while it is dark but for the board. */
  #prepare() {
    if (this.#index !== SMALL) return;
    if (!this.#said.has(NEWEST)) {
      const { net, layout, links } = this.#say(NEWEST);
      this.#app.galaxy.prepareNet(net, layout, links);
    }
  }

  #forge() {
    const data = this.#data;
    const { net, layout, links, values } = this.#say(SMALL);
    this.#steps = makeForge({ shape: net, middle: { layout: data.layout(MIDDLE), links: data.links(MIDDLE) }, last: { layout, links }, nodes: values.nodes });
    this.#field.fall.hits = this.#steps.hits();
    this.#moments = { activity: this.#steps.activity };
    for (const name of HEARD) {
      const list = this.#steps[name];
      if (list !== undefined) this.#moments[name] = typeof list === 'function' ? list() : list;
    }
  }

  #show(which, time, morph) {
    const { net, layout, links, scale, entry, activity, values, position } = this.#say(which);
    this.#app.galaxy.setNet(net, layout, links, { time, morph });
    this.#shown = { entry, net, layout, links, scale };
    this.#lit = { position, net, activity, nodes: values.nodes };
    this.#index = which;
    this.#settledAt = time + morph;
    return values;
  }

  /** The small network in the place of another one. */
  #put(time, morph) {
    const values = this.#show(SMALL, time, morph);
    this.#app.galaxy.setSignal(values, { time: morph ? time : time - 60, travel: morph || 1 });
  }

  /** The page's own change to its newest network, with the board and all that comes from it. */
  #putNewest(time) {
    const { galaxy, newest } = this.#app;
    const before = this.#index === PAGE ? newest.net.hidden : this.#data.run.hidden;
    // Where nothing has come to be, nothing can turn into it: then it comes star by star.
    const morph = !this.#isWhole ? 0 : this.#director.still ? PLAN.calm.step : PLAN.change;
    galaxy.forge = null;
    const values = this.#show(NEWEST, time, morph);
    if (!morph) {
      galaxy.setSignal(values, { time: time - 60, travel: 1 });
      this.#came = time;
      return;
    }
    this.#next = () => {
      galaxy.setSignal(values, { time, travel: morph });
      this.#app.hear((sound, now) => sound.morph(now, morph, before, newest.net.hidden, newest.net.deep));
    };
  }

  /** At most once a frame: from the network on show to the wanted one. */
  #follow(time) {
    if (this.#stride) {
      const { from, to, start, seconds } = this.#stride;
      this.#forged = mix(from, to, clamp((time - start) / seconds, 0, 1));
      if (this.#forged === to) this.#stride = null;
    }
    if (this.#wanted === this.#index || time < this.#settledAt) return;
    if (this.#mode === 'show' && this.#seconds < PLAN.dark) return;
    if (this.#wanted === NEWEST) this.#putNewest(time);
    else this.#put(time, this.#mode === 'show' || this.#forged < FORGE.seconds ? 0 : this.#director.still ? PLAN.calm.step : PLAN.change);
  }

  /** How much of the network that goes at the beginning, or comes where none was, is there; null for all. */
  #birth() {
    const s = this.#seconds;
    const out = (k, from, to) => clamp((k - from) / (to - from), 0, 1);
    // First what is last in the network, then the stars.
    const parts = (k) => ({ sun: out(k, 0.75, 0.95), rings: out(k, 0.5, 0.95), lines: out(k, 0.35, 1), links: out(k, 0.25, 0.95), stars: out(k, 0, 0.9) });
    if (this.#mode === 'show' && s < PLAN.dark) return parts(1 - part([0, PLAN.dark - 0.15], s));
    const coming = (this.#time - this.#came) / PLAN.grow;
    return this.#index === NEWEST && coming < 1 ? parts(coming) : null;
  }

  // ---- The course ----

  #widerAt = (s) => part(PLAN.wider, s) ** 1.5;

  #showLevels(s) {
    const before = this.#before;
    const leaving = 1 - part([0, 0.8 * PLAN.dark], s);
    const landed = during([PLAN.today, PLAN.today + 1.6], s);
    if (s < PLAN.dark) return { ...before, copies: 0, field: before.field * leaving, table: Math.max(before.table, 1 - leaving), room: before.room * leaving };
    const joined = s >= PLAN.joined;
    return {
      // While the network comes to be, it is only a horizon.
      field: joined ? mix(1, HORIZON, during([PLAN.birth - 2, PLAN.birth + 3], s) - during(PLAN.again, s)) : 0,
      copies: this.#widerAt(s),
      collapse: part(PLAN.collapse, s) ** 1.6,
      loose: part(PLAN.loose, s),
      tiles: joined && s < PLAN.loose[1] ? 1 : 0,
      table: joined ? landed : 1,
      rim: joined ? 1 : 1 - during(PLAN.rim, s),
      room: Math.max(SHOWN.room * during([PLAN.lit - 5, PLAN.lit], s) * (1 - during(PLAN.again, s)), landed),
    };
  }

  #runShow(time) {
    const s = this.#seconds;
    if (s >= PLAN.dark) this.#wanted = s >= PLAN.today ? NEWEST : SMALL;
    if (s >= PLAN.dark || this.#index === PAGE) this.#forged = clamp(s - PLAN.birth, -1, FORGE.seconds);
    this.#levels = this.#showLevels(s);
    this.#playFirst(time);
    this.#grid = s >= PLAN.scale ? this.#fieldGrid : PAGE_GRID;
    if (s >= PLAN.joined && s < PLAN.today) this.#showPage(time);
    if (s > PLAN.dark) this.#prepare();
    const at = (moment, type, details) => {
      if (s >= moment && s < moment + 0.5) this.#once(type, typeof details === 'function' ? details() : details);
    };
    at(PLAN.reveal[1] - 0.4, 'answer', { x: 0.5 });
    at(PLAN.loose[1] - AHEAD, 'stand', { ahead: AHEAD, seconds: PLAN.birth - PLAN.loose[1] - 1 });
    this.#hearMoves(s);
    at(PLAN.told, 'forge', () => this.#soundOfForge(s));
    for (const [type, [start, end]] of LONG) at(start, type, () => ({ seconds: end - start, ...this.#given(type) }));
    if (s >= PLAN.finish) this.#toFree(time, PLAN.join);
  }

  /**
   * The first board is the page's own again, and stays. The others go, and then
   * the field can come.
   */
  #handBack(time) {
    if (this.#grid === PAGE_GRID) {
      if (this.#seconds >= PLAN.joined) {
        const { ply } = this.#tiles.boardAt();
        this.#app.board.setPosition(ply ? this.#moves[ply - 1].position : this.#opening.position, { time, duration: 0 });
        this.#played = ply;
        this.#levels.table = 1;
      }
      this.#levels.field = 0;
    }
    this.#showPage(time);
  }

  /** The show is over, by itself or by the visitor; the camera glides over into his hand. */
  #toFree(time, seconds) {
    this.#watched = -1;
    this.#mode = 'free';
    this.#playing = false;
    this.#handBack(time);
    this.#home(time, 0);
    // The show ends in the drift of the page, and goes on in it.
    const goal = poseOf(this.#director.update(time));
    const isThere = length(sub(sceneOf(goal).eye, sceneOf(this.#view).eye)) < 0.02 * goal.distance;
    this.#join = isThere ? null : { from: this.#view, start: time, seconds };
  }

  #endShow(time) {
    this.#quiet();
    // Out of the darkening of the page's own network it is only a step to the small one.
    if (this.#index === PAGE) this.#put(time, 0);
    this.#toFree(time, PLAN.skip);
  }

  #aim(to, seconds = PLAN.level) {
    this.#change = { from: { ...this.#levels }, to, start: this.#time, seconds };
  }

  #applyLevels(time) {
    if (this.#change && this.#mode !== 'show') {
      const { from, to, start, seconds } = this.#change;
      const k = smoothstep(start, start + seconds, time);
      for (const name in to) this.#levels[name] = mix(from[name], to[name], k);
      if (k === 1) this.#change = null;
      // Behind the boards of the page the field would be in the wrong place.
      if (this.#mode === 'free' && this.#grid === PAGE_GRID) {
        this.#levels.field = 0;
        if (this.#levels.tiles === 0) {
          this.#grid = this.#fieldGrid;
          this.#aim(to);
        }
      }
    }
    const { galaxy, board } = this.#app;
    const { field: light, copies, collapse, loose, tiles, table, rim, room } = this.#levels;
    const show = this.#mode === 'show';
    const field = this.#field;
    const forging = this.#index === SMALL && this.#forged < FORGE.seconds;
    Object.assign(field, { light, copies, collapse, loose, grid: this.#grid, clock: this.#clock, spent: forging ? part([0, FORGE.sun], this.#forged) : 1 });
    // The first spark is on its way before the birth begins.
    field.fall.time = !forging ? -Infinity : show && this.#seconds > PLAN.dark ? this.#seconds - PLAN.birth : this.#forged;
    if (show) Object.assign(field, { spin: this.#seconds < PLAN.dark ? 0 : SPIN(this.#seconds), well: quintic(part(WELL, this.#seconds)), through: part(PLAN.through, this.#seconds) });
    else {
      field.through = 0;
      if (light === 0) field.spin = field.well = 0;
    }
    Object.assign(this.#tiles, { light: tiles, loose: this.#grid === PAGE_GRID ? 0 : loose, first: show, grid: this.#grid, clock: this.#playAt(this.#clock) });
    const landed = show ? this.#seconds - this.#landing : -1;
    this.#glints.glints = landed > 0 && landed < 3 ? this.#ring.map(({ at, white, after }) => ({ at, white, seconds: landed - after })) : NONE;
    const birth = this.#birth();
    galaxy.birth = birth;
    const dark = show && this.#seconds < PLAN.dark;
    galaxy.forge = forging && !(dark && this.#index === PAGE) ? { time: this.#forged, steps: this.#steps } : null;
    galaxy.body.light = (birth && birth.stars <= 0) || (forging && this.#forged <= 0 && !dark) ? 0 : dark && forging ? 1 - part([0, PLAN.dark - 0.15], this.#seconds) : show ? mix(1, FLIGHT.top.light, during(PLAN.again, this.#seconds) * (1 - during(PLAN.home, this.#seconds))) : 1;
    galaxy.room = room;
    board.light = table;
    board.rim = rim;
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
    const wide = { fov: 46, aperture: 0 };
    this.#poses = {
      small: aimedAt(LOBE.middle, this.#frame(tall ? { azimuth: -62, elevation: 24, ...wide } : { azimuth: -9, elevation: 9, ...wide }, NETWORK, [0.1, 0.14, 0.1, 0.19])),
      home: tall
        ? this.#frame({ azimuth: -76, elevation: 36, fov: 42 }, [...TABLE, ...NETWORK], [0.03, 0.1, 0.03, 0.16])
        : this.#frame({ azimuth: -4, elevation: 13 }, [...TABLE, ...NETWORK], [0.012, 0.08, 0.012, 0.15]),
    };
    this.#planCrane();
  }

  /** The way up from the page's board to the clearing in sight, in widths of a board. */
  #wayAt(s) {
    const parts = { near: travel(part(PLAN.near, s), 0.4, 0.6), over: travel(part(PLAN.over, s), 0.4, 0.5), reveal: travel(part(PLAN.reveal, s), 0.5, 0.5), up: travel(part(PLAN.up, s), 0.35, 0.4), tilt: travel(part(PLAN.tilt, s), 0.5, 0.5), climb: travel(part(PLAN.climb, s), 0.5, 0.35), drift: setOff(s - PLAN.tilt[1] + 3, 3) };
    return ascent(this.#start, parts, FLIGHT.foot / ASCENT.size, this.#aspect, FIRST.square.map((n) => (n - 3.5) / 8));
  }

  #craning = (s) => quintic(part(PLAN.crane, s));

  #coursePose(s, time) {
    const pose = s < PLAN.crane[0] ? null : poseOf(this.#crane(s));
    if (s < PLAN.crane[1]) {
      const k = this.#craning(s);
      const { azimuth, elevation } = this.#hand;
      const way = poseOf(inScene(this.#grid, swung(this.#wayAt(s), azimuth * (1 - k), elevation * (1 - k))));
      return pose ? melted(way, pose, k) : way;
    }
    if (s < PLAN.home[0]) return pose;
    const k = part(PLAN.home, s);
    const dive = between(pose, this.#pagePose(time), travel(k, 0.6, 0.4));
    dive.fov += OPEN * quintic(k / 0.62) * (1 - quintic((k - 0.62) / 0.38));
    return dive;
  }

  /** The long curve, from high above the first board to straight above the galaxy. */
  #planCrane() {
    const { centre: middle, normal } = this.#field;
    const { small } = this.#poses;
    const { birth, lit, again, home } = PLAN;
    const sun = birth + FORGE.sun;
    const at = (k) => birth + k * FORGE.sun; // parts of the birth
    const start = [Math.hypot(FLIGHT.foot, ASCENT.highest * ASCENT.size), Math.atan2(ASCENT.highest * ASCENT.size, FLIGHT.foot) / DEG];
    const far = [[PLAN.crane[0], start[0]], [birth - 6.5, start[0] * 0.96]];
    const tall = Math.tan((LENS / 2) * DEG) * Math.min(1, this.#aspect / 1.15);
    // How large the figure is in the picture, by its own size.
    const sized = (t) => {
      const { radius } = figure(t);
      return radius / (tall * mix(0.92, 0.86, smoothstep(1.2, 6, radius)));
    };
    const near = (s) => {
      if (s < far[1][0]) return far[0][1] * (far[1][1] / far[0][1]) ** part([far[0][0], far[1][0]], s);
      const arrives = birth + 5.5;
      if (s < arrives) return far[1][1] * (sized(0) / far[1][1]) ** ((s - far[1][0]) / (arrives - far[1][0]));
      if (s < again[0]) return mix(sized(s - birth), small.distance, smoothstep(sun - 6, sun, s));
      // Up, and even there it goes on a little.
      const { height } = FLIGHT.top;
      const above = again[1] - 1.6;
      if (s < above) return small.distance * ((0.97 * height) / small.distance) ** ((s - again[0]) / (above - again[0]));
      return height * mix(0.97, 1.08, part([above, home[1]], s));
    };
    const look = (s) => {
      if (s < birth) return mix3(middle, figure(0).centre, smoothstep(birth - 8, birth, s));
      const { centre } = figure(Math.min(s - birth, FORGE.seconds));
      return mix3(mix3(centre, small.target, smoothstep(sun - 6, sun, s)), middle, smoothstep(again[0], again[1], s));
    };
    this.#crane = crane({
      normal,
      from: PLAN.crane[0] - 4,
      to: home[1] + 4,
      near,
      look,
      points: {
        turn: [[PLAN.crane[0], FLIGHT.side - 360], [birth - 7, FLIGHT.side - 360], [at(0.5), -92], [sun, -16], [again[1], -3], [home[1], 0]],
        height: [[PLAN.crane[0], start[1]], [birth - 4, start[1]], [at(0.1), 8], [at(0.34), 25], [at(0.62), 5], [at(0.86), 15], [sun + 1, 10], [lit - 1, 11], [again[1] - 1.6, 90], [home[1], 90]],
        lens: [[PLAN.crane[0], LENS], [lit, LENS], [again[1], FLIGHT.top.fov], [home[1], FLIGHT.top.fov]],
      },
    });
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
    if (idle > 2.5 && this.#mode === 'show') hand.goal = hand.goal.map((x) => x * Math.exp(-0.6 * seconds));
    const quick = 1 - Math.exp(-7 * seconds);
    hand.azimuth += (hand.goal[0] - hand.azimuth) * quick;
    hand.elevation += (hand.goal[1] - hand.elevation) * quick;
    hand.zoom += (hand.goal[2] - hand.zoom) * quick;
    // On the way up `#coursePose` turns the camera itself.
    const k = this.#mode === 'show' ? this.#craning(this.#seconds) : 1;
    return { ...pose, azimuth: pose.azimuth + k * hand.azimuth, elevation: k ? clamp(pose.elevation + k * hand.elevation, -0.3, 1.45) : pose.elevation, distance: pose.distance * Math.exp(hand.zoom) };
  }

  /** The camera stands by itself where the forge wants it, as long as that is not over. */
  get #isAround() {
    return this.#wanted === SMALL && this.#index === SMALL && this.#forged < FORGE.seconds;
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
      const around = this.#isAround;
      if (this.#mode === 'free' && around !== this.#wasAround) {
        this.#join = { from: this.#view, start: time, seconds: PLAN.join };
        this.#hand = { azimuth: 0, elevation: 0, zoom: 0, goal: [0, 0, 0], touched: -1e9 };
        if (!around) this.#home(time, 0);
      }
      this.#wasAround = around;
      if (this.#mode === 'free' && around) pose = this.#withHand(poseOf(this.#crane(PLAN.birth + Math.max(0, this.#forged))), seconds);
      else if (this.#mode === 'free' || this.#watched >= 0) pose = poseOf(own.update(time));
      else pose = this.#withHand(this.#coursePose(this.#seconds, time), seconds);
      if (this.#join) {
        const { from, start, seconds: lasts } = this.#join;
        if (time >= start + lasts) this.#join = null;
        else pose = between(from, pose, travel((time - start) / lasts, 0.4, 0.5));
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
    // What is near glows less (galaxy.js). In the field everything is smaller, but no nearer.
    if (this.#mode === 'show' && this.#seconds >= PLAN.scale && this.#seconds < PLAN.crane[1]) camera.focusDistance = Math.max(FLIGHT.glow, pose.distance);
    return camera;
  }

  // ---- Sound ----

  #hear(type, { x = 0, strength = 1, ...details } = {}) {
    this.#app.hear((sound, now) => sound.training({ type, time: now, x, strength, ...details }));
  }

  /** Stops whatever sound lasts. */
  #quiet() {
    this.#hear('patter', { strength: 0 });
  }

  /** What a sound that lasts has to know. */
  #given(type) {
    if (type === 'loose') return { arrivals: this.#arrivals };
    return {};
  }

  /** It begins at PLAN.birth, before that it is told ahead. */
  #soundOfForge(s) {
    return { ahead: Math.max(0, PLAN.birth - s), fromSeconds: Math.max(0, s - PLAN.birth), moments: this.#moments, score: this.#lit.activity.white };
  }

  /** The sound that would last at this second of the show goes on from there. */
  #takeUp() {
    const s = this.#seconds;
    if (s > PLAN.told && s < PLAN.lit) this.#hear('forge', this.#soundOfForge(s));
    const lasting = LONG.find(([, [start, end]]) => s > start && s < end);
    if (lasting) this.#hear(lasting[0], { seconds: lasting[1][1] - lasting[1][0], fromSeconds: s - lasting[1][0], ...this.#given(lasting[0]) });
  }

  /** Every move of the first board is heard as its piece lands; the large one is told ahead. */
  #hearMoves(s) {
    const move = this.#moves[this.#hits];
    if (!move || s >= PLAN.up[0]) return;
    const isLarge = this.#hits === FIRST.ply - 1;
    if (isLarge ? s < this.#landing - AHEAD : this.#playAt(s) < move.at + move.seconds) return;
    this.#hits++;
    if (isLarge) this.#hear('move', { ahead: AHEAD, ring: this.#ring.map(({ distance, x }) => ({ distance, x })) });
    else this.#hear('move', { strength: mix(0.3, 0.6, during([PLAN.near[0], PLAN.over[1]], s)) });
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
    this.#next?.();
    this.#next = null;
    this.#thinOut(seconds);
    const watching = this.#mode === 'show' && this.#watched >= 0;
    const goesOn = this.#mode === 'show' && this.#playing && !watching;
    if (this.#mode !== 'show' || goesOn || watching) this.#clock += seconds;
    if (this.#mode === 'show') {
      if (goesOn) this.#seconds += seconds;
      this.#runShow(time);
    }
    this.#follow(time);
    this.#applyLevels(time);
    const camera = this.#film(time, seconds);
    if (this.#mode === 'leaving' && !this.busy(time)) this.#depart();
    return camera;
  }

  #depart() {
    const { galaxy, board } = this.#app;
    this.#mode = 'away';
    this.#glints.glints = NONE;
    this.#tiles.light = this.#field.light = 0;
    galaxy.birth = galaxy.forge = null;
    galaxy.body.light = galaxy.room = board.light = board.rim = 1;
  }

}
