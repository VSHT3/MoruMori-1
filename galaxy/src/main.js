// The page: loads the networks and the game, owns the clock and the frame loop,
// and turns pointer and keys into positions for the network to judge.

import { Galaxy } from './gl/galaxy.js';
import { BoardPass } from './gl/board.js';
import { Director, HALVES, NETWORK, RINGS, SHOTS, SUN, TABLE, add, cross, dot, fit, length, normalize, stepBack, sub } from './camera.js';
import { Position } from './chess.js';
import { parseNet, evaluate, signal, calibrate, starMap, starSources, nodeSources, importance } from './net.js';
import { BOARD, LOBE, SCORE, halfOf, nodeIds, squarePosition } from './scene.js';
import { OPENING } from './opening.js';
import { Sound } from './sound.js';
import { Interface, PIECES, SCENES, SIDES, canStand, number, signed, squareName } from './ui.js';

const query = new URLSearchParams(location.search);
const isFilm = query.has('film');
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;

// Seconds.
const MOVE_EVERY = 4.4;
const REST_AT_MATE = 7;
const TRAVEL = calm ? 0.5 : 2.6; // of a signal from board to score
const TRAVEL_QUICK = calm ? 0.3 : 0.6; // the same while a piece is dragged or the game is scrubbed
const SLIDE = calm ? 0.25 : 0.7; // of a piece to its square
const MORPH = calm ? 0.4 : 1.8; // from one network to another

const SKIPPING = 0.6; // the rest of the opening, when the visitor skips it
const HINT = { tour: 12, drag: 6, trouble: 8 }; // how long a line beside the moves stays

// The tour follows the 11th half-move of assets/game.json, 6. cxd5. It takes the
// score from +1.75 to +3.91, and the star that changes most, from 0.00 to 0.47,
// is multiplied with one that is lit too.
const TOUR_PLY = 11;
// How far the signal has come at each stop, as `galaxy.front`: at the board, on
// the threads, past the stars, the pairs, both rings and the score.
const TOUR_FRONTS = [0, 0.3, 0.6, 0.74, 1, 1.25];
const TOUR_GLIDE = calm ? 0.3 : 2.4; // from stop to stop

// Of the pieces, in the order of PIECES, for the labels above them.
const HEIGHTS = [0.62, 0.86, 0.93, 0.72, 1.06, 1.15];

const clamp = (x, low, high) => Math.min(high, Math.max(low, x));
const smoothstep = (a, b, x) => {
  const t = clamp((x - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};

/** An error whose text is meant for the visitor. */
class Trouble extends Error {
  constructor(title, text) {
    super(text);
    this.title = title;
  }
}

const canvas = document.getElementById('view');
const ui = new Interface({
  toggle: () => (active ? active.scene.play() : toggle()),
  back: () => (active ? active.scene.back(time) : step(-1)),
  next: () => (active ? active.scene.next(time) : step(1)),
  seek: (value) => (active ? active.scene.seek(value, time) : seek(value)),
  resume,
  why: toggleWhy,
  sound: toggleSound,
  about: () => (ui.panel === 'about' ? ui.about(false) : openAbout()),
  closeAbout: () => ui.about(false),
  begin: () => waiting?.(),
  skip: hurry,
  tour: startTour,
  tourBack: () => goToStop(tour.stop - 1),
  tourNext: () => goToStop(tour.stop + 1),
  tourClose: () => endTour(false),
  closeNode: () => (active && openedNode < 0 ? active.scene.close(time) : closeNode()),
  open: openNode,
  enter,
  choose,
});

let galaxy;
let board;
let director;
let camera;
let game; // assets/game.json
let positions; // before the first move, after it, ...
let moves;

let time = 0;
let ready = false;
let waiting = null; // starts the opening, while it waits for a first click
let opening = null; // the opening while it runs: { start, skipped (when, or null), risen }, `risen` once an upright picture has turned
let tour = null; // while the tour runs, see startTour
let active = null; // the scene on show beside the network: { name, scene, wasPlaying, leaving, width }
let whither = 'network'; // the scene asked for last
let tourWanted = false; // the tour waits for the network to come back
let restUntil = 0; // before that the network is still arriving, and no scene can begin
let hintUntil = 0;

let shown = null; // the network on show: { entry, net, layout, links, scale }
let newest = null; // the network the page began with, as `shown`
let wanted = null; // the id last chosen, perhaps still loading

let current; // the position on the board
let lit = null; // what the network is judging, { position, net, activity, nodes }; differs from the board during a drag

let ply = 0;
let playing = false;
let resumeLater = false; // the game waits only because a node is open
let nextAt = 0;
let own = []; // the visitor's own line: { position, text }; empty while the game is on

let why = false;
let worth = null; // { net, position, values }, what `worthOf` found last
let openedNode = -1; // the node whose panel is open
let hovered = null; // { node } or { square } under the pointer

// ---- Loading ----

async function request(path) {
  let response;
  try {
    response = await fetch(`assets/${path}`);
  } catch {
    throw new Trouble('No connection', `assets/${path} could not be loaded.`);
  }
  if (!response.ok) {
    throw new Trouble('A file is missing', `The server did not send assets/${path} (${response.status}).`);
  }
  return response;
}

const readJson = async (path) => (await request(path)).json();
const readBytes = async (path) => (await request(path)).arrayBuffer();

/**
 * Reads a file of known size, telling `progress(bytes so far, first bytes)` on
 * the way. A large one comes in `pieces`, path.1 and so on (tools/pieces.mjs).
 */
async function stream(path, size, pieces, progress) {
  const incomplete = () => new Trouble('A file is incomplete', `assets/${path} has the wrong size.`);
  const bytes = new Uint8Array(size);
  let at = 0;
  for (let k = pieces ? 1 : 0; k <= pieces; k++) {
    const response = await request(k ? `${path}.${k}` : path);
    const reader = response.body.getReader();
    for (;;) {
      let piece;
      try {
        piece = await reader.read();
      } catch {
        throw incomplete();
      }
      if (piece.done) break;
      if (at + piece.value.length > size) throw incomplete();
      bytes.set(piece.value, at);
      at += piece.value.length;
      progress(at, bytes);
    }
  }
  if (at !== size) throw incomplete();
  return bytes.buffer;
}

const nets = {
  list: [],
  loading: new Map(),

  /** Resolves to { entry, net, layout, links, scale }; every network is fetched once. */
  load(id, progress = () => {}) {
    let promise = this.loading.get(id);
    if (!promise) {
      promise = this.fetch(id, progress);
      this.loading.set(id, promise);
      promise.catch(() => this.loading.delete(id));
    }
    return promise;
  },

  async fetch(id, progress) {
    const entry = this.list.find((e) => e.id === id);
    if (!entry) throw new Trouble('A version is missing', `The manifest has no version ${id}.`);
    const [file, layout, links] = await Promise.all([
      stream(entry.file, entry.bytes, entry.pieces ?? 0, progress),
      readBytes(entry.layout),
      readBytes(entry.links),
    ]);
    const net = parseNet(file);
    const every = Math.max(1, Math.floor(positions.length / 12));
    const scale = calibrate(net, positions.filter((_, i) => i % every === 0));
    return { entry, net, layout: new Float32Array(layout), links: new Uint16Array(links), scale };
  },
};

function replay() {
  positions = [Position.fromFen(game.start)];
  moves = game.moves.map(({ uci }) => {
    const before = positions.at(-1);
    const move = before.legalMoves().find((m) => m.uci === uci);
    if (!move) throw new Trouble('The game cannot be read', `The move ${uci} in assets/game.json is not legal.`);
    positions.push(before.play(move));
    return move;
  });
}

/** In format 3 nearly every weight is one byte, in format 2 it is two. */
function weightsArrived(bytes, first, size) {
  const each = new DataView(first.buffer).getUint32(4, true) === 3 ? 1 : 2;
  const millions = (n) => Math.round(n / each / 1e6);
  ui.loading(bytes / size, `${millions(bytes)} of ${millions(size)} million weights`);
}

const nextFrame = () => new Promise((done) => requestAnimationFrame(() => done()));

async function load() {
  await nextFrame();
  try {
    galaxy = new Galaxy(canvas, { quality: isFilm ? 'film' : 'live' });
  } catch (error) {
    throw new Trouble('The network cannot be drawn here', error.message);
  }
  galaxy.onlost = () => {
    ready = false;
    ui.failure('The picture is gone', 'The graphics card stopped drawing this page.');
  };

  const manifest = await readJson('manifest.json');
  nets.list = manifest.nets;
  // The board writes its letters with the fonts, so they come first.
  const fonts = ['600 20px "Schibsted Grotesk"', '400 20px "Schibsted Grotesk"', '400 20px "Martian Mono"'];
  await Promise.all([
    readJson(manifest.game).then((json) => (game = json)),
    ...fonts.map((font) => document.fonts.load(font).catch(() => [])),
  ]);
  replay();
  board = new BoardPass(galaxy.gl);
  galaxy.addPass(board);
  director = new Director();
  director.still = calm;

  const first = nets.list.find((entry) => entry.id === manifest.current) ?? nets.list.at(-1);
  if (!isFilm) ui.versions(nets.list);
  const loaded = await nets.load(first.id, (bytes, start) => {
    if (bytes >= 8) weightsArrived(bytes, start, first.bytes);
  });

  window.app = {
    galaxy, board, director, nets, game, Position, ui,
    get net() { return shown?.net ?? loaded.net; },
    get newest() { return newest; },
    get position() { return current; },
    get activity() { return lit?.activity; },
    get time() { return time; },
    show: (position) => takeOver({ position, text: null }),
    enter,
    hear,
  };
  return loaded;
}

// ---- What the network says ----

/** The score in pawns as the sun shows it: between two signals on the way from one to the other. */
function scoreNow() {
  const node = nodeIds(shown.net).score;
  const value = galaxy.current(time).nodes[node];
  // The node holds tanh(centipawns / 400), too coarse for large scores.
  if (Math.abs(value - lit.nodes[node]) < 1e-6) return lit.activity.white / 100;
  return 4 * Math.atanh(clamp(value, -0.9999999, 0.9999999));
}

const squaresOf = ({ from, to, castle }) => (castle ? [from, to, castle.from, castle.to] : [from, to]);

/**
 * Lets the network judge a position and sends the result through the galaxy.
 * `move` is what led to it, if anything did, `squares` are those a piece left
 * and reached, `start` is when the signal sets out, `quiet` leaves out its sound.
 */
function light(position, { travel = TRAVEL, move = null, squares = move ? squaresOf(move) : undefined, start = time, quiet = false } = {}) {
  const { net, scale } = shown;
  if (lit?.position === position && lit.net === net) return;
  const activity = evaluate(net, position);
  const values = signal(net, position, activity, scale);
  galaxy.setSignal(values, { time: start, travel, squares });
  const previous = lit?.net === net ? lit.nodes : undefined;
  if (!quiet) hear((sound, now) => {
    const check = move !== null && position.inCheck();
    sound.signal({
      activity,
      nodes: values.nodes,
      shape: net,
      previous,
      travel,
      time: now,
      capture: move !== null && move.captured >= 0,
      check,
      mate: check && position.legalMoves().length === 0,
    });
  });
  lit = { position, net, activity, nodes: values.nodes };
  if (openedNode < 0) return;
  // The piece may be gone.
  if (kindOf(openedNode) === 'square' && current.board[openedNode] < 0) closeNode();
  else describeOpened();
}

/** Puts a position on the board and lets the network judge it. */
function show(position, { move = null, travel = TRAVEL, slide = SLIDE, quiet = false } = {}) {
  current = position;
  board.setPosition(position, { time, move, duration: slide });
  light(position, { travel, move, quiet });
  if (why) weigh();
}

/** What every piece of the position on the board is worth to the network, in centipawns by square. */
function worthOf() {
  const { net } = shown;
  if (worth?.net !== net || worth.position !== current) worth = { net, position: current, values: importance(net, current) };
  return worth.values;
}

function weigh() {
  const values = worthOf();
  const most = values.reduce((max, value) => Math.max(max, Math.abs(value)), 1);
  const squares = new Map();
  values.forEach((value, sq) => {
    if (value) squares.set(sq, Math.sign(value) * Math.sqrt(Math.abs(value) / most));
  });
  board.highlight({ squares });
}

function toggleWhy() {
  why = !why;
  if (why) weigh();
  else board.highlight({ squares: null });
  ui.why(why);
}

// ---- The versions ----

function install(loaded, morph) {
  closeNode();
  shown = loaded;
  wanted = loaded.entry.id;
  lookAway(morph + 0.3);
  galaxy.setNet(loaded.net, loaded.layout, loaded.links, { time, morph });
  ui.version(loaded.entry);
}

async function choose(id) {
  if (id === shown.entry.id) {
    wanted = id;
    ui.version(shown.entry);
    return;
  }
  if (id === wanted) return;
  wanted = id;
  const entry = nets.list.find((e) => e.id === id);
  let loaded;
  try {
    ui.versionProgress(id, 0);
    loaded = await nets.load(id, (bytes) => ui.versionProgress(id, bytes / entry.bytes));
  } catch (error) {
    if (!(error instanceof Trouble)) console.error(error);
    if (wanted === id) {
      wanted = shown.entry.id;
      ui.versionTrouble(entry, error.message);
    }
    return;
  } finally {
    ui.versionProgress(id, null);
  }
  if (wanted !== id || !ready) return;
  changeTo(loaded, shown.net.hidden);
  if (why) weigh();
}

/** One network rebuilds into another; `hidden` is the width of the one that goes. */
function changeTo(loaded, hidden) {
  install(loaded, MORPH);
  hear((sound, now) => sound.morph(now, MORPH, hidden, loaded.net.hidden, loaded.net.deep));
  light(drag?.candidate?.position ?? current);
  nextAt = Math.max(nextAt, time + MORPH + 1);
}

// ---- The scenes Search and Training ----

// Their code and data come when they are first wanted.
const BRING = {
  search: async () => {
    const { SearchScene } = await import('./scenes/search.js');
    return new SearchScene(window.app);
  },
  training: async () => {
    const { TrainingScene } = await import('./scenes/training.js');
    return new TrainingScene(window.app);
  },
};
const brought = new Map(); // name -> the scene once it is there, null while it comes

/** Asks for a scene. A transition that runs is finished first. */
function enter(name) {
  if (!ready || tour) return;
  whither = name;
  if (name !== 'network') tourWanted = false;
  ui.going(name);
  history.replaceState(null, '', name === 'network' ? location.pathname + location.search : `#${name}`);
}

/** The scene that the address asks for. */
const addressed = () => (SCENES.includes(location.hash.slice(1)) ? location.hash.slice(1) : 'network');

addEventListener('hashchange', () => enter(addressed()));

async function bring(name) {
  if (brought.has(name)) return;
  brought.set(name, null);
  ui.sceneProgress(name, 0);
  try {
    const scene = await BRING[name]();
    await scene.load((fraction) => ui.sceneProgress(name, fraction));
    brought.set(name, scene);
  } catch (error) {
    console.error(error);
    brought.delete(name);
    if (whither === name) {
      enter(active?.name ?? 'network');
      hint('trouble', `${name === 'search' ? 'Search' : 'Training'} did not load.`);
    }
  } finally {
    ui.sceneProgress(name, null);
  }
}

/** Once a frame: takes the next step to the scene asked for. */
function travel() {
  if (opening || tour) return;
  if (active) {
    active.width = active.scene.shown?.net.hidden ?? active.width; // of the training network, for the change back
    // The engine searches with the newest network, so that one has to open at the end; now nobody sees it.
    if (active.name === 'search' && shown !== newest && galaxy.body.scale === 0) {
      install(newest, 0);
      lit = null;
      light(current, { start: time - 60, quiet: true });
    }
    if (active.leaving || whither === active.name || active.scene.busy(time)) return;
    closeNode();
    ui.about(false);
    active.leaving = true;
    active.scene.leave(time, whither);
    if (whither !== 'network') bring(whither);
    return;
  }
  if (time < restUntil) return;
  if (whither !== 'network') {
    if (brought.get(whither)) depart(whither);
    else bring(whither);
  } else if (tourWanted) {
    tourWanted = false;
    startTour();
  }
}

/** From the network to a scene. */
function depart(name) {
  const wasPlaying = playing || resumeLater;
  resumeLater = false;
  cancelDrag();
  closeNode();
  ui.about(false);
  hint(null);
  if (why) toggleWhy();
  setPlaying(false);
  lookAway(0);
  active = { name, scene: brought.get(name), wasPlaying, leaving: false, width: 256 };
  active.scene.enter(time, 'network');
  ui.scene(name);
}

/** A scene has let go: the network is the page's own again. */
function arrive() {
  const { name, scene, wasPlaying, width } = active;
  active = null;
  ui.scene('network');
  if (name === 'training' && scene.isToday) {
    // The scene has already changed to the newest network: it stays as it stands.
    shown = newest;
    wanted = newest.entry.id;
    ui.version(newest.entry);
    lit = null;
    light(current, { start: time - 60, quiet: true });
  } else if (name === 'training') {
    lit = null;
    changeTo(newest, width);
    restUntil = time + MORPH + 0.3;
  }
  writeGame();
  setPlaying(wasPlaying && own.length === 0);
  nextAt = Math.max(nextAt, time + 3);
  lookAway(0.5);
}

/** The network whose nodes can be opened, and what it says: the page's own, or that of the scene on show. */
const onShow = () => (active?.scene.shown ? active.scene : { shown, lit });

// ---- The game ----

function setPlaying(on) {
  playing = on;
  ui.playing(on);
}

const moveText = (i, first) => {
  const { full, stm } = positions[i];
  const { san } = game.moves[i];
  if (stm === 0) return `${full}. ${san}`;
  return first ? `${full}... ${san}` : san;
};

const ending = (position) => {
  if (position.legalMoves().length) return [];
  return [position.inCheck() ? 'Checkmate' : 'Stalemate'];
};

function writeGame() {
  const count = moves.length;
  if (own.length) {
    const texts = own.map(({ text }) => text).filter(Boolean).slice(-4);
    const line = [...(texts.length ? ['What if'] : []), ...texts, ...ending(current)];
    ui.game({ line, now: texts.length, ply, count, spoken: 'What if', own: true });
    return;
  }
  // Three moves to a line, then a new line, so that the text stands still.
  const first = Math.max(0, Math.floor((ply - 1) / 6) * 6);
  const texts = moves.slice(first, ply).map((_, i) => moveText(first + i, i === 0));
  const before = ply && positions[ply - 1];
  ui.game({
    line: [...texts, ...ending(current)],
    now: texts.length - 1,
    ply,
    count,
    spoken: ply ? `Move ${before.full}, ${SIDES[before.stm]}, ${game.moves[ply - 1].san}` : 'The start',
    own: false,
  });
}

/** Goes to a place in the game; one step forward is played as a move. */
function go(to, options = {}) {
  cancelDrag();
  const forward = own.length === 0 && to === ply + 1;
  own = [];
  ply = to;
  show(positions[ply], { move: forward ? moves[ply - 1] : null, ...options });
  nextAt = time + (ply === moves.length ? REST_AT_MATE : MOVE_EVERY);
  writeGame();
}

function toggle() {
  if (!ready) return;
  resumeLater = false;
  if (own.length) {
    resume();
    return;
  }
  setPlaying(!playing);
  nextAt = time + 0.2;
}

function step(by) {
  if (!ready) return;
  resumeLater = false;
  setPlaying(false);
  if (own.length) {
    if (by > 0) return;
    cancelDrag();
    own.pop();
    if (own.length === 0) go(ply);
    else {
      show(own.at(-1).position);
      writeGame();
    }
    return;
  }
  const to = clamp(ply + by, 0, moves.length);
  if (to !== ply) go(to);
}

function seek(to) {
  resumeLater = false;
  setPlaying(false);
  go(to, { travel: TRAVEL_QUICK, slide: SLIDE / 2 });
}

function resume() {
  resumeLater = false;
  go(ply);
  setPlaying(true);
}

/** The visitor's own position, reached by a move or by a "what if". */
function takeOver(entry, options) {
  resumeLater = false;
  setPlaying(false);
  own.push(entry);
  show(entry.position, options);
  writeGame();
}

// ---- Moving the pieces by hand ----

let drag = null; // { from, height, over, candidate }

function rayAt(x, y) {
  const { clientWidth: w, clientHeight: h } = canvas;
  return camera.ray((2 * x) / w - 1, 1 - (2 * y) / h, w / h);
}

/** Where a line of sight meets the level `height` above the board, or null. */
function meet({ origin, direction }, height) {
  const t = (BOARD.centre[1] + height - origin[1]) / direction[1];
  if (!(t > 0) || t > 100) return null;
  return [origin[0] + t * direction[0], BOARD.centre[1], origin[2] + t * direction[2]];
}

function squareAt([x, , z]) {
  const file = Math.floor((x - BOARD.centre[0]) / BOARD.square + 4);
  const rank = Math.floor(4 - (z - BOARD.centre[2]) / BOARD.square);
  return file >= 0 && file < 8 && rank >= 0 && rank < 8 ? rank * 8 + file : -1;
}

function pieceAt(x, y) {
  const { origin, direction } = rayAt(x, y);
  const { square } = board.rayToSquare(origin, direction);
  return square >= 0 && current.board[square] >= 0 ? square : -1;
}

function pickUp(from, x, y) {
  // The height at which the piece was touched, so that this very spot stays
  // under the pointer.
  const { origin, direction } = rayAt(x, y);
  const [px, , pz] = squarePosition(from);
  const flat = direction[0] ** 2 + direction[2] ** 2;
  const t = flat > 1e-6 ? ((px - origin[0]) * direction[0] + (pz - origin[2]) * direction[2]) / flat : 0;
  const height = flat > 1e-6 ? clamp(origin[1] + t * direction[1] - BOARD.centre[1], 0, 1.2) : 0;
  drag = { from, height, over: from, candidate: null };
  board.hold(from, squarePosition(from));
  hover(null);
  canvas.style.cursor = 'grabbing';
}

/** What dropping a piece would mean: a move if it is legal, otherwise a "what if". */
function dropping(from, to) {
  const choices = current.legalMoves().filter((m) => m.from === from && m.to === to);
  if (choices.length) {
    const move = choices.find((m) => m.promotion < 0 || PIECES[m.promotion] === 'Queen');
    return { position: current.play(move), move, text: current.moveSan(move) };
  }
  const position = current.place(from, to);
  if (!position) return null;
  const letter = ['', 'N', 'B', 'R', 'Q', 'K'][current.board[from] % 6];
  const text = `${letter}${squareName(from)}${current.board[to] < 0 ? '-' : 'x'}${squareName(to)}`;
  return { position, move: null, text };
}

/** Once a frame: the held piece follows the pointer, and each new square is judged. */
function followPointer() {
  const point = meet(rayAt(pointer.x, pointer.y), drag.height);
  let over = -1;
  if (point) {
    over = squareAt(point);
    const reach = 4 * BOARD.square + 1.5;
    for (const k of [0, 2]) point[k] = clamp(point[k], BOARD.centre[k] - reach, BOARD.centre[k] + reach);
    board.hold(drag.from, point);
  }
  if (over === drag.over) return;
  drag.over = over;
  drag.candidate = over < 0 || over === drag.from ? null : dropping(drag.from, over);
  const { position = current, move = null } = drag.candidate ?? {};
  light(position, { travel: TRAVEL_QUICK, move, squares: drag.candidate && !move ? [drag.from, over] : undefined });
}

function drop() {
  followPointer();
  const { candidate } = drag;
  if (!candidate) {
    cancelDrag();
    return;
  }
  const { position, move, text } = candidate;
  drag = null;
  takeOver({ position, text }, { move, slide: SLIDE / 3 });
  board.hold(-1, null);
}

function cancelDrag() {
  if (!drag) return;
  drag = null;
  board.hold(-1, null);
  light(current, { travel: TRAVEL_QUICK });
  nextAt = Math.max(nextAt, time + 1.2);
}

// ---- Nodes: pieces, stars, pairs, neurons, the score ----

function kindOf(node) {
  const { star, ring1, ring2, score } = nodeIds(onShow().shown.net);
  if (node < star) return 'square';
  if (node < star + 2 * onShow().shown.net.hidden) return 'star';
  if (node === score) return 'score';
  if (node < ring1) return 'pair';
  return node < ring2 ? 'ring1' : 'ring2';
}

/** The name of an input; a pair says whose it is, since both halves have one of that number. */
function sourceName(node) {
  const name = nameOf(node);
  return kindOf(node) === 'pair' ? [...name, `, ${SIDES[placeOf(node, 'pair').colour]}`] : name;
}

/** Which half a star or a pair is in, and its number there. */
function placeOf(node, kind) {
  const { hidden } = onShow().shown.net;
  const id = nodeIds(onShow().shown.net);
  const size = kind === 'star' ? hidden : hidden / 2;
  const at = node - (kind === 'star' ? id.star : id.product);
  return { colour: Math.floor(at / size), index: at % size };
}

/** What a node is called, as for `fill` of ui.js. All kinds are counted from 1. */
function nameOf(node) {
  const kind = kindOf(node);
  const { ring1, ring2 } = nodeIds(onShow().shown.net);
  if (kind === 'square') return [`${PIECES[current.board[node] % 6]} ${squareName(node)}`];
  if (kind === 'score') return ['Score'];
  if (kind === 'ring1') return ['Neuron ', number(`1.${node - ring1 + 1}`)];
  if (kind === 'ring2') return ['Neuron ', number(`2.${node - ring2 + 1}`)];
  return [kind === 'star' ? 'Star ' : 'Pair ', number(placeOf(node, kind).index + 1)];
}

const sideOf = (piece) => SIDES[piece >= 6 ? 1 : 0];
const manOf = (piece) => `${sideOf(piece)} ${PIECES[piece % 6].toLowerCase()}`;

/** An input of a star, for the list: "White knight f5 attacks black rook h6". */
function inputName({ kind, from, to, piece, target }) {
  const man = `${manOf(piece)} ${squareName(from)}`;
  if (kind === 'piece') return man;
  if (kind === 'pair') {
    if (piece === target) return `${sideOf(piece)} pawns ${squareName(from)} and ${squareName(to)}`;
    return `${man} and ${manOf(target).toLowerCase()} ${squareName(to)}`;
  }
  const verb = sideOf(piece) === sideOf(target) ? 'defends' : 'attacks';
  return `${man} ${verb} ${manOf(target).toLowerCase()} ${squareName(to)}`;
}

/** The same within a sentence: "the white knight on f5 attacking the black rook on h6". */
function inputPhrase({ kind, from, to, piece, target }) {
  const man = (code, sq) => `the ${manOf(code).toLowerCase()} on ${squareName(sq)}`;
  if (kind === 'piece') return man(piece, from);
  if (kind === 'pair') return `${man(piece, from)} with ${man(target, to)}`;
  return `${man(piece, from)} ${sideOf(piece) === sideOf(target) ? 'defending' : 'attacking'} ${man(target, to)}`;
}

/** One line on where a star gets its value from. `sum` is what its inputs add up to. */
function starNow(sum, sources) {
  if (sum <= 0) return 'Dark now: the pieces push it below 0.';
  if (sum >= 0.995) return 'Fully lit now.';
  const phrases = sources.filter(({ value }) => value > 0).slice(0, 2).map(inputPhrase);
  return phrases.length ? `Lit now, mostly by ${phrases.join(' and ')}.` : 'Lit now.';
}

/** The largest and the smallest weight of a star's map, in words. */
function mostOf(map) {
  let high = -1;
  let low = -1;
  map.forEach((value, i) => {
    if (!canStand((i >> 6) % 6, i & 63)) return;
    if (high < 0 || value > map[high]) high = i;
    if (low < 0 || value < map[low]) low = i;
  });
  const phrase = (i) => `${(i >> 6) % 6 === 5 ? 'the' : 'a'} ${manOf(i >> 6).toLowerCase()} on ${squareName(i & 63)}`;
  return `Up most with ${phrase(high)}. Down most with ${phrase(low)}.`;
}

const count = (n) => number(n.toLocaleString('en-US'));

/** What the panel says about a node, as for `node` of ui.js. */
function describe(node) {
  const { shown: { net }, lit: { position, activity, nodes } } = onShow();
  const kind = kindOf(node);
  const title = nameOf(node);
  if (kind === 'square') {
    const isKing = current.board[node] % 6 === 5;
    const without = isKing ? 0 : (evaluate(shown.net, current).white - worthOf()[node]) / 100;
    const about = isKing ? [] : ['Without this piece the score would be ', number(signed(without)), '.'];
    return { title, state: [], value: null, about, sources: [] };
  }

  if (kind === 'star') {
    const { colour, index } = placeOf(node, kind);
    const sources = starSources(net, position, colour, index).filter(({ value }) => value !== 0);
    const map = starMap(net, index, { colour, king: position.king(colour), board: position.board }).map((weight) => weight / 255);
    const data = {
      title,
      state: [`${SIDES[colour]}'s view`],
      value: nodes[node],
      about: ['A star is one number between ', number('0'), ' and ', number('1'), '. Each piece on the board pushes it up or down, depending on its square.'],
      now: [starNow(activity.acc[colour][index] / 255, sources)],
      map,
      most: mostOf(map),
      board: position.board,
      sources: sources.slice(0, 5).map((source) => ({ text: [inputName(source)], value: source.value / 255, node: active ? null : source.from })),
    };
    if (!net.deep) return data;
    const { partner, pair } = pairOf(node);
    return { ...data, partner: { name: nameOf(partner), node: partner }, pair: { name: nameOf(pair), node: pair } };
  }

  const sources = nodeSources(net, position, activity, node)
    .slice(0, 5)
    .map(({ node: from, value }) => ({ text: sourceName(from), value, node: from }));
  if (kind === 'score') {
    return {
      title,
      state: [number(signed(activity.white / 100))],
      value: null,
      about: ['The network\'s score in pawns. Above ', number('0'), ' White is better, below ', number('0'), ' Black.'],
      sources,
    };
  }
  if (kind === 'pair') {
    // Its node holds a brightness; this is what the network computes with.
    const { colour, index } = placeOf(node, kind);
    const about = ['Two stars multiplied. If one of them is dark, the pair is ', number('0'), '.'];
    return { title, state: [`${SIDES[colour]}'s view`], value: activity.prod[colour][index] / 127, about, sources };
  }
  const about = kind === 'ring1'
    ? ['One of ', number('16'), ' neurons. Each adds up all ', count(net.hidden), ' pairs with its own weights.']
    : ['One of ', number('32'), ' neurons. Each adds up the ', number('16'), ' before it with its own weights.'];
  return { title, state: [], value: nodes[node], about, sources };
}

/** The star that a star is multiplied with, and the pair they make. */
function pairOf(node) {
  const { hidden } = onShow().shown.net;
  const { star, product } = nodeIds(onShow().shown.net);
  const { colour, index } = placeOf(node, 'star');
  const half = hidden / 2;
  return {
    partner: star + colour * hidden + ((index + half) % hidden),
    pair: product + colour * half + (index % half),
  };
}

/** Which way from a node, in x, y and z, the camera stands to have it clear of everything else, and how far. */
function outlook(kind, [, y, z]) {
  if (kind === 'square') return [-0.3, 0.42, 0.85, 3.4];
  if (kind === 'score') return [0.5, 0.18, 0.87, 5.5];
  // White's pairs from the front, Black's, which are behind them, from above.
  if (kind === 'pair') return halfOf(y, z) > 0 ? [0.41, -0.2, 0.88, 3.7] : [0.2, 1.2, 0.2, 3.7];
  // The far side of a ring from before the ring, never from inside of it.
  return [0.41, 0.24, 0.88, Math.max(3.7, (3.6 - z) / 0.88)];
}

/** The framing for an open node, which stands in the part of the picture that the panel leaves free. */
function closeUp(node) {
  const kind = kindOf(node);
  const at = galaxy.nodePosition(node, time);
  if (kind === 'square') at[1] += 0.45;
  let shot;
  if (kind === 'star') shot = SHOTS.star(at);
  else {
    const [dx, dy, dz, distance] = outlook(kind, at);
    const k = distance / Math.hypot(dx, dy, dz);
    shot = { eye: [at[0] + k * dx, at[1] + k * dy, at[2] + k * dz], target: at, fov: 36, aperture: 0.02, wide: 0.4 };
  }

  return clearOf(ui.cover, shot);
}

const aspect = () => canvas.clientWidth / canvas.clientHeight;

/** Moves a framing sideways or down, so that its middle is the middle of what nothing covers. */
function clearOf({ right, bottom }, shot) {
  const { eye, target, fov, wide } = shot;
  const sight = sub(target, eye);
  const half = Math.tan((fov * Math.PI) / 360) * length(sight) * stepBack(aspect(), wide);
  const x = normalize(cross(sight, [0, 1, 0]));
  const y = normalize(cross(x, sight));
  const move = (p) => add(add(p, x, right * half * aspect()), y, -bottom * half);
  return { ...shot, eye: move(eye), target: move(target) };
}

/** The closest framing of some points from a direction, in the part of the picture that nothing covers; sharp at `sharp`. */
function framed(angles, points, { right = 0, bottom = 0 } = {}, sharp = LOBE.middle) {
  // `fit` counts margins on a 16:9 picture; this one may be narrower or wider.
  const wide = (aspect() * 9) / 16;
  const margin = (free) => 0.5 - (0.5 - 0.03 - free) * wide;
  const shot = fit({ fov: 42, ...angles, wide: 0 }, { points, room: [margin(0), 0.1, margin(right), 0.1 + bottom] });
  const sight = normalize(sub(shot.target, shot.eye));
  return { ...shot, target: add(shot.eye, sight, dot(sub(sharp, shot.eye), sight)) };
}

function openNode(node) {
  if (openedNode < 0) {
    resumeLater = playing;
    setPlaying(false);
    setRatio(finest());
  }
  openedNode = node;
  lookAway(Infinity);
  galaxy.focus(node, time);
  describeOpened();
  lookAt(closeUp(node), 1.8);
}

/** Brings the camera to a framing. */
function lookAt(framing, seconds) {
  if (active) active.scene.look(framing, time, seconds);
  else director.shot(framing, { time, seconds: calm ? 0 : seconds });
}

let described = null; // the `lit` that the open panel speaks of

function describeOpened() {
  described = onShow().lit;
  ui.node(describe(openedNode));
}

/** `stay` leaves the camera to someone else. */
function closeNode(stay = false) {
  if (openedNode < 0) return;
  openedNode = -1;
  setRatio(Math.min(pace.ratio, finest()));
  lookAway(2.6);
  galaxy.focus(-1, time);
  if (active) {
    if (!stay) active.scene.look(null, time);
  } else wander(2.4);
  ui.node(null);
  if (resumeLater) {
    resumeLater = false;
    setPlaying(true);
    nextAt = time + 1.4;
  }
}

function openAbout() {
  if (ui.panel === 'node') {
    if (openedNode >= 0) closeNode();
    else active.scene.close(time);
  }
  // The size of a search is known once it runs.
  const { max } = active?.name === 'search' ? active.scene.interface.bar : { max: 1 };
  ui.about(true, { positions: max > 1 ? max : null, training: brought.get('training')?.about });
}

/** Back to the endless slow orbit; for those who want less motion, to a fixed view. */
function wander(seconds) {
  if (calm || isTall()) director.shot(home(), { time, seconds: calm ? 0 : seconds });
  else director.drift(time, seconds);
}

const isTall = () => canvas.clientWidth < 0.8 * canvas.clientHeight;

/**
 * The view of everything. On an upright screen it is from behind the board, so
 * that the network rises up the picture.
 */
const home = () => (isTall() ? framed({ azimuth: -76, elevation: 36 }, [...TABLE, ...NETWORK], { bottom: 0.06 }) : 'whole');

// ---- Pointer and keys ----

const pointer = { x: 0, y: 0, inside: false, moved: false };
const fingers = new Map();
let press = null; // on empty space: { x, y, moved }
let looked = 0;

const spread = () => {
  const [a, b] = [...fingers.values()];
  return Math.hypot(a.x - b.x, a.y - b.y);
};

canvas.addEventListener('pointerdown', (event) => {
  if (!ready || opening || event.button !== 0) return;
  const { clientX: x, clientY: y } = event;
  canvas.setPointerCapture(event.pointerId);
  fingers.set(event.pointerId, { x, y });
  Object.assign(pointer, { x, y });
  if (fingers.size > 1) {
    cancelDrag();
    press = null;
    return;
  }
  if (pointer.moved) look();
  const from = tour || active ? -1 : pieceAt(x, y);
  if (from >= 0) pickUp(from, x, y);
  else press = { x, y, moved: false };
});

canvas.addEventListener('pointermove', (event) => {
  const { clientX: x, clientY: y } = event;
  const finger = fingers.get(event.pointerId);
  if (fingers.size < 2) Object.assign(pointer, { x, y, inside: event.pointerType !== 'touch', moved: true });
  if (!ready || !finger) return;
  const before = fingers.size === 2 ? spread() : 0;
  const dx = x - finger.x;
  const dy = y - finger.y;
  finger.x = x;
  finger.y = y;
  if (fingers.size === 2) zoom(3 * (before - spread()));
  if (!press) return;
  if (!press.moved && Math.hypot(x - press.x, y - press.y) > 4) {
    press.moved = true;
    canvas.style.cursor = 'move';
    hover(null);
  }
  if (!press.moved) return;
  if (active) active.scene.orbit(dx, dy, time);
  else director.orbit(dx, dy);
});

canvas.addEventListener('pointerup', (event) => {
  if (!fingers.delete(event.pointerId) || !ready) return;
  if (drag) {
    Object.assign(pointer, { x: event.clientX, y: event.clientY });
    drop();
  } else if (press && !press.moved) click(event.clientX, event.clientY, event.pointerType === 'touch');
  press = null;
  canvas.style.cursor = '';
  pointer.moved = true;
});

canvas.addEventListener('pointercancel', (event) => {
  fingers.delete(event.pointerId);
  press = null;
  cancelDrag();
  canvas.style.cursor = '';
});

canvas.addEventListener('pointerleave', () => {
  pointer.inside = false;
  if (!ready || drag) return;
  active?.scene.point(null, null, time);
  hover(null);
});

canvas.addEventListener('wheel', (event) => {
  event.preventDefault();
  if (!ready || opening) return;
  const lines = event.deltaMode === 0 ? 1 : event.deltaMode === 1 ? 18 : 400;
  // A pinch on a trackpad arrives as small steps with the control key.
  zoom(event.deltaY * lines * (event.ctrlKey ? 6 : 1));
}, { passive: false });

function zoom(pixels) {
  if (active) active.scene.wheel(pixels, time);
  else director.zoom(pixels);
}

/** The star, pair, neuron or score at a point of the picture, or -1. */
const pickNode = (x, y) => galaxy.pick(x, y, camera, time)?.node ?? -1;

function click(x, y, byTouch) {
  if (tour) return;
  if (active) {
    if (ui.panel === 'about') {
      ui.about(false);
      return;
    }
    if (active.scene.press(x, y, time, byTouch)) {
      closeNode(true);
      return;
    }
    if (!active.scene.shown) return;
  }
  // With a mouse the node that is ringed and named, even if the camera has moved a little since.
  let node = -1;
  if (byTouch) node = pickNode(x, y);
  else node = hovered?.node ?? -1;
  if (node >= 0) openNode(node);
  else if (ui.panel === 'about') ui.about(false);
  else closeNode();
}

/** What is under the pointer: { node }, { square } for a piece, or null. */
function hover(what) {
  hovered = what;
  if (what) return;
  ui.tip(null);
  ui.ring(null);
}

/** Forgets it while the picture changes under a pointer that rests; one that moves is followed at once. */
function lookAway(seconds) {
  hover(null);
  canvas.style.cursor = '';
  pointer.moved = false;
  looked = time + seconds;
}

/** Looks what is under the pointer when it moved, and now and then as the camera does. */
function look() {
  if (!pointer.inside || drag || press || opening || tour) return;
  if (!pointer.moved) {
    if (time - looked < 0.12) return;
    if (hovered?.node !== undefined) {
      // Neighbours pass by; the node stays the one on show until it has left.
      const at = galaxy.project(galaxy.nodePosition(hovered.node, time), camera);
      if (at.visible && Math.hypot(at.x - pointer.x, at.y - pointer.y) < 14) return;
    }
  }
  const { moved } = pointer;
  pointer.moved = false;
  looked = time;
  const { right, bottom } = ui.cover;
  if (pointer.x > canvas.clientWidth * (1 - right) || pointer.y > canvas.clientHeight * (1 - bottom)) {
    active?.scene.point(null, null, time);
    hover(null);
    canvas.style.cursor = '';
    return;
  }
  if (active) {
    // Under a pointer at rest the search looks by itself.
    if (!moved && !active.scene.shown) return;
    const used = active.scene.point(pointer.x, pointer.y, time);
    canvas.style.cursor = used && active.scene.shown !== null ? 'pointer' : '';
    if (used && hovered) {
      hovered = null; // the label is the scene's now
      ui.ring(null);
    }
    if (used || !active.scene.shown) return;
  }
  const square = active ? -1 : pieceAt(pointer.x, pointer.y);
  if (square >= 0) {
    canvas.style.cursor = 'grab';
    hover({ square });
    return;
  }
  const node = pickNode(pointer.x, pointer.y);
  canvas.style.cursor = node >= 0 ? 'pointer' : '';
  hover(node >= 0 ? { node } : null);
}

/** Once a frame: ring and label stay with what they belong to. */
function pointOut() {
  if (!hovered) return;
  const { node, square } = hovered;
  if (node !== undefined) {
    const at = galaxy.project(galaxy.nodePosition(node, time), camera);
    if (!at.visible) {
      hover(null);
      return;
    }
    const unit = canvas.clientHeight / (2 * Math.tan((camera.fov * Math.PI) / 360) * at.depth);
    const wide = kindOf(node) === 'score' ? 1.3 * unit : 0;
    ui.ring(at, wide);
    ui.tip(nameOf(node), at, { beside: Math.max(14, wide / 2) });
    return;
  }
  ui.ring(null);
  const piece = current.board[square];
  if (!why || piece < 0) {
    ui.tip(null);
    return;
  }
  const top = squarePosition(square);
  top[1] += HEIGHTS[piece % 6];
  const name = `${PIECES[piece % 6]} ${squareName(square)}`;
  const isKing = piece % 6 === 5;
  ui.tip(isKing ? [name] : [`${name}\u2002`, number(signed(worthOf()[square] / 100))], galaxy.project(top, camera));
}

// During the opening the pointer does nothing but bring out the button to skip it.
let noticed = -Infinity;
for (const type of ['pointermove', 'pointerdown']) addEventListener(type, () => (noticed = time));

addEventListener('keydown', (event) => {
  const { key, target } = event;
  if (event.ctrlKey || event.metaKey || event.altKey) return;
  if (waiting) {
    // Browsers do not count these as a wish to hear something.
    if (event.repeat || ['Shift', 'Control', 'Alt', 'Meta', 'Tab', 'Escape'].includes(key)) return;
    event.preventDefault();
    waiting();
    return;
  }
  if (!ready) return;
  if (opening) {
    if ((key === 'm' || key === 'M') && !event.repeat) toggleSound();
    return;
  }
  const onButton = target instanceof HTMLButtonElement;
  const onSlider = target instanceof HTMLInputElement;
  if (onButton && (key === ' ' || key === 'Enter')) return;
  if (onSlider && key.startsWith('Arrow')) return;

  if (tour) {
    if (key === 'Escape') endTour(false);
    else if (key === 'ArrowLeft') goToStop(tour.stop - 1);
    else if (key === 'ArrowRight') goToStop(tour.stop + 1);
    else if ((key === 'm' || key === 'M') && !event.repeat) toggleSound();
    return;
  }

  const wantedScene = { n: 'network', s: 'search', t: 'training' }[key.toLowerCase()];
  if (wantedScene) {
    if (!event.repeat) enter(wantedScene);
    return;
  }
  if (active) {
    pressInScene(event);
    return;
  }

  if (key === 'ArrowLeft' || key === 'ArrowRight') {
    event.preventDefault();
    step(key === 'ArrowLeft' ? -1 : 1);
    return;
  }
  if (event.repeat) return;
  if (key === ' ') {
    event.preventDefault();
    toggle();
  } else if (key === 'w' || key === 'W') toggleWhy();
  else if (key === 'm' || key === 'M') toggleSound();
  else if (key === 'h' || key === 'H') ui.bare(!ui.isBare);
  else if (key === 'Escape') escape();
  else if (key >= '1' && key <= '9' && nets.list[key - 1]) choose(nets.list[key - 1].id);
});

function pressInScene(event) {
  const { key, repeat } = event;
  const { scene } = active;
  if (key === 'm' || key === 'M') {
    if (!repeat) toggleSound();
  } else if (key === 'h' || key === 'H') {
    if (!repeat) ui.bare(!ui.isBare);
  } else if (key === 'Escape' && (ui.isBare || ui.panel === 'about' || openedNode >= 0)) escape();
  else if (key === ' ' && repeat) event.preventDefault();
  else if (scene.key(event, time)) event.preventDefault();
  else if (key === ' ' || key === 'ArrowLeft' || key === 'ArrowRight') {
    event.preventDefault();
    if (key === ' ') scene.play();
    else if (key === 'ArrowLeft') scene.back(time);
    else scene.next(time);
  }
}

function escape() {
  if (drag) {
    cancelDrag();
    canvas.style.cursor = '';
  } else if (ui.isBare) ui.bare(false);
  else if (ui.panel === 'about') ui.about(false);
  else if (openedNode >= 0) closeNode();
  else if (why) toggleWhy();
}

// ---- Sound: on, unless the visitor has switched it off ----

let audio = null; // { context, sound }
let hearing = false;
let resting = 0;

/** Calls play(sound, now) if the sound is on. */
function hear(play) {
  if (hearing) play(audio.sound, audio.context.currentTime);
}

function wantsSound() {
  try {
    return localStorage.getItem('sound') !== 'off';
  } catch {
    return true; // storage is switched off
  }
}

function toggleSound() {
  setHearing(!hearing);
  try {
    if (hearing) localStorage.removeItem('sound');
    else localStorage.setItem('sound', 'off');
  } catch {
    // Storage is switched off: the next visit begins with sound again.
  }
}

/** Tries for some milliseconds to get the audio going; browsers may want a click first. */
async function wakeAudio(patience) {
  if (!audio) {
    const context = new AudioContext();
    const sound = new Sound(context);
    sound.output.connect(context.destination);
    audio = { context, sound };
  }
  const { context } = audio;
  context.resume().catch(() => {});
  if (context.state !== 'running') {
    await new Promise((done) => {
      context.addEventListener('statechange', done, { once: true });
      setTimeout(done, patience);
    });
  }
  return context.state === 'running';
}

function setHearing(on) {
  hearing = on;
  ui.sound(on);
  clearTimeout(resting);
  if (!on) {
    if (!audio) return;
    const { context, sound } = audio;
    sound.mute(true, context.currentTime);
    if (opening) sound.openingEnd(context.currentTime);
    resting = setTimeout(() => context.suspend(), 600);
    return;
  }
  wakeAudio(0);
  const { context, sound } = audio;
  sound.mute(false, context.currentTime);
  sound.bed(context.currentTime, 1, 3);
  if (opening && opening.skipped === null) {
    const pieces = current.board.filter((piece) => piece >= 0).length;
    sound.opening(context.currentTime, openingSeconds(), { pieces, threads: 2 * shown.net.hidden });
  }
}

/** Black, with a point of light, until the first click or key. */
function firstClick() {
  return new Promise((done) => {
    waiting = () => {
      waiting = null;
      audio.context.resume().catch(() => {}); // within the click, or it does not count
      done();
    };
    ui.waiting();
    // Some browsers only take a little longer to say yes.
    audio.context.addEventListener('statechange', () => waiting?.(), { once: true });
  });
}

// ---- The opening: board, network, camera and sound follow the timetable in opening.js ----

function openingSeconds() {
  const { start, skipped } = opening;
  if (skipped === null) return time - start;
  // The rest of it runs past in a moment.
  const reached = skipped - start;
  return reached + (OPENING.end - reached) * smoothstep(0, SKIPPING, time - skipped);
}

function startOpening() {
  opening = { start: time, skipped: null, risen: false };
  ui.stage('dark');
}

/** The button `Skip`. */
function hurry() {
  if (!opening || opening.skipped !== null) return;
  opening.skipped = time;
  hear((sound, now) => sound.openingEnd(now));
  wander(1.6);
  settle();
}

/** The name goes to its corner, the interface comes in and the game begins. */
function settle() {
  ui.stage('settled');
  ui.skip(false);
  if (own.length === 0) setPlaying(true);
  nextAt = time + 1.6;
  if (addressed() === 'network') hint('tour');
  else enter(addressed());
}

function hint(name, text) {
  ui.hint(name, text);
  hintUntil = name ? time + HINT[name] : Infinity;
}

/** Returns the camera of this frame. */
function runOpening() {
  const seconds = openingSeconds();
  const over = seconds >= OPENING.end;
  board.opening = galaxy.opening = over ? null : seconds;
  if (opening.skipped !== null) {
    if (over) opening = null;
    return director.update(time);
  }
  // Upright, the camera goes behind the board before the first thread, and the network grows up the picture.
  if (isTall() && !opening.risen && seconds >= OPENING.threads[0] - 2) {
    opening.risen = true;
    director.shot(home(), { time, seconds: 6 });
  }
  const last = opening.risen ? director.update(time) : director.opening(Math.min(seconds, OPENING.end), time - seconds);
  if (!over) {
    ui.stage(seconds < OPENING.score ? 'dark' : 'title');
    ui.skip(time - opening.start > 0.6, time - noticed < 2.5);
    return last;
  }
  if (isTall() !== opening.risen) wander(7); // else the opening has led there already
  opening = null;
  settle();
  return director.update(time);
}

/** Everything in its place, before the first frame. */
function prepare(loaded) {
  newest = loaded;
  install(loaded, 0);
  const fen = query.get('fen');
  current = positions[0];
  if (fen) {
    try {
      current = Position.fromFen(fen);
    } catch (error) {
      throw new Trouble('This position cannot be shown', error.message);
    }
    own = [{ position: current, text: null }];
  }
  board.setPosition(current, { time, move: null, duration: 0 });
  writeGame();
  ui.playing(false);
}

async function begin() {
  const still = query.has('still');
  const loud = !still && wantsSound();
  let awake = loud && (await wakeAudio(700));
  if (loud && !awake && !calm) {
    await firstClick();
    awake = await wakeAudio(700);
  }

  ready = true;
  if (still || calm) {
    director.shot(home(), { time, seconds: 0 });
    light(current);
    if (!calm) wander(6);
    settle();
  } else {
    // The signal has long arrived; the opening shows it bit by bit.
    light(current, { start: time - 60, quiet: true });
    startOpening();
  }
  if (awake) setHearing(true);
  else if (loud) {
    // Some devices take their time; the sound joins in where the picture is by then.
    audio.context.addEventListener('statechange', () => {
      if (audio.context.state === 'running' && !hearing && wantsSound()) setHearing(true);
    });
  }
  requestAnimationFrame(frame);
}

// ---- The tour: one move of the game, with its light held at six places ----

/**
 * Shows the position before the move and plays it a moment later. `tour` holds
 * what to go back to (`saved`), the stop, how the light glides there (`from`,
 * `to`, `since`), when the move comes (`moveAt`), and from then on `facts`.
 */
function startTour() {
  if (!ready || opening || tour) return;
  if (active || whither !== 'network' || time < restUntil) {
    enter('network');
    tourWanted = true;
    return;
  }
  const saved = { ply, own, why, playing: playing || resumeLater, id: shown.entry.id };
  resumeLater = false;
  cancelDrag();
  closeNode();
  ui.about(false);
  hint(null);
  if (why) toggleWhy();
  setPlaying(false);
  lookAway(Infinity);

  let delay = calm ? 0.4 : 1.8;
  if (shown !== newest) {
    install(newest, MORPH);
    delay += MORPH;
  }
  own = [];
  tour = { saved, stop: -1, from: 0, to: 0, since: time, moveAt: time + delay, facts: null };
  show(positions[TOUR_PLY - 1], { travel: TRAVEL_QUICK, quiet: true });
  goToStop(0);
}

/** The move of the tour, and what it does to the network. */
function playTourMove() {
  const before = lit;
  show(positions[TOUR_PLY], { move: moves[TOUR_PLY - 1], quiet: true });
  galaxy.front = 0;

  const { net } = shown;
  const { star, product, ring1 } = nodeIds(net);
  let most = star;
  const change = (node) => Math.abs(lit.nodes[node] - before.nodes[node]);
  for (let node = star; node < product; node++) if (change(node) > change(most)) most = node;
  const { partner, pair } = pairOf(most);
  const { colour, index } = placeOf(pair, 'pair');
  const share = (neuron) => Math.abs(nodeSources(net, lit.position, lit.activity, neuron).find((source) => source.node === pair)?.value ?? 0);
  let neuron = ring1;
  for (let i = 1; i < 16; i++) if (share(ring1 + i) > share(neuron)) neuron = ring1 + i;
  tour.facts = { before, star: most, partner, pair, neuron, product: lit.activity.prod[colour][index] / 127 };
  tourSound(0);
}

function tourText(stop) {
  const { piece } = moves[TOUR_PLY - 1];
  if (stop === 0) return [`White plays ${game.moves[TOUR_PLY - 1].san}. The network has to score the new position.`];
  if (stop === 1) return [`Every piece sends one number to every star. The bright threads belong to the ${PIECES[piece % 6].toLowerCase()}.`];
  const { before, star, partner, product } = tour.facts;
  const value = (node, nodes = lit.nodes) => number(nodes[node].toFixed(2));
  if (stop === 2) return ['This star went from ', value(star, before.nodes), ' to ', value(star), '. It adds up all the numbers that reach it.'];
  if (stop === 3) return ['Stars are multiplied in pairs. This one is ', value(star), ' times ', value(partner), ', which makes ', number(product.toFixed(2)), '.'];
  if (stop === 4) return [number('16'), ' neurons add up the pairs, each with its own weights. ', number('32'), ' more add up the ', number('16'), '.'];
  const score = lit.activity.white / 100;
  const who = Math.abs(score) < 0.3 ? 'The position is about level.' : `${score > 0 ? 'White' : 'Black'} is ahead.`;
  return ['The last sum is the score: ', number(signed(score)), `. ${who}`];
}

/** Where the camera stands at a stop, and which node is isolated there. */
function tourView(stop) {
  const { to } = moves[TOUR_PLY - 1];
  const { cover } = ui;
  if (stop === 0) return { node: -1, shot: framed({ azimuth: -18, elevation: 34, fov: 36 }, TABLE, cover, BOARD.centre) };
  if (stop === 1) {
    const angles = isTall() ? { azimuth: -76, elevation: 36 } : { azimuth: -14, elevation: 15 };
    return { node: to, shot: framed(angles, [...TABLE, ...HALVES], cover) };
  }
  const { star, pair, neuron } = tour.facts;
  if (stop === 4) return { node: neuron, shot: framed({ azimuth: 30, elevation: 14 }, [...RINGS, ...SUN], cover, SCORE) };
  const node = [star, pair, , nodeIds(shown.net).score][stop - 2];
  return { node, shot: closeUp(node) };
}

function goToStop(stop) {
  if (stop < 0) return;
  if (stop === TOUR_FRONTS.length) {
    endTour(true);
    return;
  }
  if (stop > 0 && !tour.facts) playTourMove();
  const forward = stop > tour.stop;
  Object.assign(tour, { stop, from: tourFront(), to: TOUR_FRONTS[stop], since: time });
  ui.tour({ text: tourText(stop), stop, count: TOUR_FRONTS.length });
  showStop(1.9);
  if (forward && stop > 0) tourSound(stop);
}

function showStop(seconds) {
  const { node, shot } = tourView(tour.stop);
  galaxy.focus(node, time);
  director.shot(shot, { time, seconds: calm ? 0 : seconds });
}

const tourFront = () => tour.from + (tour.to - tour.from) * smoothstep(0, TOUR_GLIDE, time - tour.since);

function runTour() {
  if (!tour.facts && time >= tour.moveAt) playTourMove();
  if (tour.facts) galaxy.front = tourFront();
}

/** The part of the signal's sound that belongs to the way to a stop: everything else is told as unchanged. */
function tourSound(stop) {
  const { before, star, partner, pair } = tour.facts;
  const id = nodeIds(shown.net);
  const [first, end] = [[0, id.star], [id.star, id.product], [star, star + 1], [pair, pair + 1], [id.ring1, id.score], [id.ring1, id.count]][stop];
  const nodes = new Float32Array(id.count);
  const previous = new Float32Array(id.count);
  const tell = (from, to) => {
    nodes.set(lit.nodes.subarray(from, to), from);
    previous.set(before.nodes.subarray(from, to), from);
  };
  tell(first, end);
  if (stop === 3) for (const node of [star, partner]) tell(node, node + 1);
  const { white } = stop === 5 ? lit.activity : before.activity;
  hear((sound, now) => sound.signal({ activity: { white }, nodes, previous, shape: shown.net, travel: TOUR_GLIDE, time: now, capture: stop === 0 && moves[TOUR_PLY - 1].captured >= 0 }));
}

/** Back to the game where it was. */
function endTour(complete) {
  const { saved } = tour;
  tour = null;
  galaxy.front = null;
  galaxy.focus(-1, time);
  ui.tour(null);
  lookAway(1);
  ({ ply, own } = saved);
  show(own.at(-1)?.position ?? positions[ply], { travel: TRAVEL_QUICK });
  writeGame();
  if (saved.why) toggleWhy();
  if (saved.playing) setPlaying(true);
  nextAt = time + 5;
  wander(3);
  if (saved.id !== shown.entry.id) choose(saved.id);
  if (complete) hint('drag');
}

// ---- Sharpness: as many pixels as the graphics card can fill in time ----

const finest = () => clamp(devicePixelRatio || 1, 1, 2);
const pace = { ratio: finest(), limit: Infinity, limitAge: 0, spent: 0, frames: 0, good: 0 };
let resized = true;
let wasTall = isTall();

function setRatio(ratio) {
  pace.ratio = ratio;
  resized = true;
}

/** Once a second: down at once if frames take too long, up slowly and never soon to where it failed. */
function watchPace(seconds) {
  if (seconds > 0.25) {
    // A pause of the page, not of the graphics.
    pace.spent = pace.frames = 0;
    return;
  }
  pace.spent += seconds;
  pace.frames++;
  if (pace.spent < 1) return;
  const mean = pace.spent / pace.frames;
  pace.spent = pace.frames = 0;
  if (++pace.limitAge > 60) pace.limit = Infinity;
  if (mean > 0.02) {
    pace.good = 0;
    if (pace.ratio === 1) return;
    pace.limit = pace.ratio;
    pace.limitAge = 0;
    setRatio(Math.max(1, pace.ratio * 0.85));
  } else if (mean < 0.0176 && ++pace.good >= 6 && !active?.scene.isResting) {
    pace.good = 0;
    const finer = Math.min(finest(), pace.ratio * 1.1);
    if (finer > pace.ratio && finer < pace.limit) setRatio(finer);
  }
}

addEventListener('resize', () => {
  setRatio(Math.min(pace.ratio, finest()));
  ui.measure();
  if (ready && tour) showStop(0.6);
  else if (ready && openedNode >= 0) lookAt(closeUp(openedNode), 0.6);
  else if (ready && !opening && !active && isTall() !== wasTall) wander(1.5);
  wasTall = isTall();
});

// ---- The frame loop ----

let last = null;
document.addEventListener('visibilitychange', () => {
  last = null;
  if (!hearing) return;
  if (document.hidden) audio.context.suspend();
  else audio.context.resume();
});

function frame(now) {
  if (!ready) return;
  if (last !== null) {
    const seconds = (now - last) / 1000;
    time += Math.min(seconds, 0.1);
    watchPace(seconds);
  }
  last = now;

  if (resized) {
    resized = false;
    galaxy.resize(canvas.clientWidth, canvas.clientHeight, pace.ratio);
  }
  if (playing && !drag && own.length === 0 && time >= nextAt) go(ply === moves.length ? 0 : ply + 1);

  if (time > hintUntil) hint(null);

  travel();
  if (opening) camera = runOpening();
  else camera = active ? active.scene.update(time) : director.update(time);
  if (active?.leaving && !active.scene.busy(time)) arrive();
  if (tour) runTour();
  if (drag) followPointer();
  else look();
  galaxy.render(time, camera);

  if (active) {
    ui.transport(active.scene.interface);
    // The training goes on while a panel is open.
    if (openedNode >= 0 && active.scene.lit && active.scene.lit !== described) describeOpened();
  } else ui.score(scoreNow());
  pointOut();
  requestAnimationFrame(frame);
}

// ---- Start ----

async function start() {
  if (isFilm) document.body.dataset.film = '';
  const loaded = await load();
  if (isFilm) return;
  prepare(loaded);
  await begin();
}

function report(error) {
  console.error(error);
  if (error instanceof Trouble) ui.failure(error.title, error.message);
  else ui.failure('Something went wrong', error.message);
}

const started = start();
started.catch(report);

if (isFilm) {
  // film.js works out the timeline; its parts are there once `ready` resolves.
  window.film = {
    ready: started
      .then(() => import('./film.js'))
      .then(({ createFilm }) => createFilm(window.app))
      .then((film) => {
        Object.assign(window.film, {
          duration: film.duration,
          fps: film.fps,
          setSize: (w, h) => film.setSize(w, h),
          frame: (n, samples) => film.frame(n, samples),
          soundtrack: () => film.soundtrack(),
        });
      }),
  };
}
