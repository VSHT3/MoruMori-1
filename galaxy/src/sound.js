// The sound of the network, synthesised from its activity. No samples.
//
// Every move is one wave that follows PHASE of scene.js: a touch on glass at
// the board, a grain for each star that changed, the 16 neurons of ring 1 as a
// chord, and low strings that resolve when the score is reached. White's half
// is heard on the left, Black's on the right.
//
// All times are absolute times of the AudioContext, so the same calls work live
// and in an OfflineAudioContext.

import { OPENING, pieceTime, ringTime, threadTime } from './opening.js';
import { PHASE, nodeIds } from './scene.js';

// Gains are linear peaks before the master, times are seconds, pitches are
// ratios to `root`.
export const TONE = {
  root: 440 / 3, // D3, so that A is 440
  master: 0.7,
  ahead: 0.015, // live only: distance kept from the audio thread

  // One pitch per neuron of ring 1. No third: the score decides major or minor.
  chord: {
    notes: [1 / 2, 4, 3 / 2, 9, 3 / 4, 6, 2, 10 / 3, 1, 9 / 2, 3, 12, 9 / 4, 8, 8 / 3, 20 / 3],
    gain: 0.085,
    voices: [4, 8], // fast, slow
    tilt: 0.55, // how much quieter high notes are
    tail: 1.1,
    spread: 0.11, // in phase, from the first neuron to the last
  },

  grain: {
    notes: [3, 10 / 3, 4, 9 / 2, 6, 20 / 3, 8, 9, 12, 40 / 3, 16, 18],
    gain: 0.17,
    decay: [0.045, 0.022], // lowest, highest note
    attack: 0.004,
    stars: [28, 64], // most grains for one move: fast, slow
    products: 16,
    ring2: 8,
    spread: 0.26, // in phase
    least: 0.02, // smaller changes are not heard
    dark: 1300,
    octaves: 2.2,
  },

  breath: { gain: 0.05, low: 280, high: 900, energy: 1500, q: 0.8 },

  // `notes` are for the files a to h, `score` from Black winning to White winning.
  touch: {
    gain: 0.13,
    notes: [1 / 2, 9 / 16, 3 / 4, 5 / 6, 1, 9 / 8, 3 / 2, 5 / 3],
    pan: 0.3,
    score: [1 / 2, 3 / 4, 1, 3 / 2, 2],
    scoreGain: 0.035,
  },
  impact: { gain: 0.24 },

  strings: { gain: 0.11, dark: 240, octaves: 2.4, tail: 1.5 },
  tension: { notes: [32 / 15, 16 / 5], resolved: [2, 3], gain: 0.026, hold: 6, tail: 2 },
  mate: {
    white: { strings: [1 / 4, 1 / 2, 3 / 4, 3 / 2, 5 / 2], glass: [2, 5 / 2, 3, 4, 5, 6, 8] },
    black: { strings: [1 / 4, 1 / 2, 3 / 4, 6 / 5, 3 / 2], glass: [1, 3 / 2, 2, 12 / 5, 3, 4] },
    gain: 0.17,
    glass: 0.09,
    bright: 1500,
    tail: 2.8,
    stagger: 0.11,
  },

  // Two moves closer than `fast` seconds are a run, further than `slow` are calm.
  pace: { fast: 0.15, slow: 1.3, level: 0.55, tail: 0.45, last: 0.3, limit: 5, same: 0.03, cut: 0.03 },

  // ratio, offset in Hz (slow beating), gain, period of its swell
  bed: {
    partials: [
      [1 / 4, 0, 0.034, 47],
      [1 / 2, -0.06, 0.04, 29],
      [1 / 2, 0.07, 0.04, 37],
      [3 / 4, 0.05, 0.026, 53],
      [1, -0.09, 0.014, 31],
      [3 / 2, 0.11, 0.01, 43],
      [9 / 4, 0.08, 0.006, 61],
      [3, -0.07, 0.004, 71],
    ],
    swell: 0.6,
    pan: 0.35,
    cutoff: 330,
    drift: 90,
    lean: 0.45, // octaves the room opens or closes with the score
    air: 0.022,
    airNote: 430,
    airPeriod: 17,
    reverb: 0.3,
    duck: 0.7,
  },

  end: { gain: 0.12, glass: 0.05 },

  // The picture locks at the same fractions of the way. `count` and the latch
  // go from the narrowest network of `widths` to the widest.
  morph: {
    widths: [256, 1024],
    breath: { until: 0.42, gain: 0.085, from: 260, to: 1000 },
    stars: { from: 0.42, to: 0.88, count: [40, 70], gain: 0.09, rise: 0.4 },
    ring1: { from: 0.88, to: 0.94, count: 16, gain: 0.13 },
    ring2: { from: 0.92, to: 0.98, count: 16, gain: 0.06 },
    tick: { low: 2100, high: 4300, decay: 0.0018 },
    click: { low: 1050, high: 1700, decay: 0.003 },
    jitter: 0.6, // of the distance between two ticks: an even row would hum
    closest: 0.0045, // seconds between two ticks
    latch: { gain: 0.12, felt: 0.75, from: [170, 125], to: [66, 46], decay: [0.036, 0.055], width: [0.3, 1] },
    echo: 0.12,
    back: 0.3, // what is left of a move's shimmer meanwhile
  },

  // The moments are those of opening.js.
  opening: {
    line: { from: 4, to: [3, 6], gain: 0.03, pan: 0.8 },
    grid: { count: 120, gain: 0.05 },
    dust: { speck: 0.022, first: [90, 0.02], others: [8, 0.011], gather: 0.45, cutoff: 3200 },
    felt: { gain: 0.17, others: 0.085, crowded: 0.35, pan: 0.3, damp: 0.12 },
    threads: {
      notes: [2, 9 / 4, 3, 8 / 3, 4, 3 / 2, 9 / 2, 10 / 3, 6, 2, 16 / 3, 9 / 4, 3, 8, 20 / 3, 9],
      gain: 0.05,
      rise: [1.5, 1.1], // the first and the last of them start this far below their note
      tail: [1.2, 0.9],
      bell: 0.05,
      pan: 0.5,
      grain: 0.045,
      closest: 0.03, // seconds between two grains
      cutoff: 3600,
    },
    // Enters note by note, from thread number `first` on; the seconds become thirds at the score.
    shimmer: {
      notes: [1, 3 / 2, 2, 9 / 4, 3, 4, 9 / 2, 6],
      resolved: [1, 3 / 2, 2, 5 / 2, 3, 4, 5, 6],
      first: 6,
      detune: 0.0022,
      gain: 0.05,
      swell: 3.5,
      tail: 1.5,
    },
    rings: { gain: [0.14, 0.08], pan: 0.5 },
    score: {
      strings: [[1 / 4, 0.8], [1 / 2, 1], [3 / 4, 0.7], [3 / 2, 0.45], [5 / 2, 0.25]],
      glass: [1, 3 / 2, 2, 5 / 2, 3, 5, 6],
      gain: 0.2,
      bells: 0.06,
      impact: 0.24,
      bright: 1100,
      tail: 2.6,
      sparks: 42,
      room: 1.2, // time constant with which the bed comes in
    },
    skip: 0.5, // seconds until a skipped opening is silent
    ahead: 0.25, // live only: it takes a moment to build, and must not begin late
  },

  search: {
    // The network falls into one point, or opens out of it: `point` is the note of the opening's point.
    fold: {
      seconds: 1.6,
      point: 4,
      notes: [1, 3 / 2, 2, 9 / 4, 3, 9 / 2, 6, 8],
      gain: 0.04,
      breath: { gain: 0.07, wide: 1400, narrow: 300 },
      grains: 44,
      grain: 0.12,
      tone: 0.05,
      bell: 0.04,
      tail: 1.4,
    },
    // From the root of the tree to its deepest nodes.
    try: {
      notes: [3 / 2, 2, 9 / 4, 3, 10 / 3, 4, 9 / 2, 6, 20 / 3, 8, 9, 12],
      gain: 0.14, stray: 2.4, closest: 0.03, calm: 0.5,
    },
    cut: { low: 420, high: 900, decay: 0.005, gain: 0.13, stray: 0.3, closest: 0.03, calm: 0.4 },
    iteration: {
      seconds: 2.4, gain: 0.1, low: 240, high: 800, rise: 0.12, most: 1.2,
      notes: [2, 9 / 4, 3, 10 / 3, 4, 9 / 2, 6],
      tone: 0.012,
    },
    best: { pairs: [[3 / 2, 9 / 4], [2, 3], [3, 9 / 2], [4, 6]], gain: 0.1, step: 0.12, calm: 0.8 },
    end: { gain: 0.095, glass: 0.05, third: 5, bright: 750, tail: 2.8, duck: 0.35, hold: 2.5 },
  },

  training: {
    spark: { notes: [4, 9 / 2, 6, 20 / 3, 8, 9, 12], decay: 0.13, gain: 0.09, from: -0.9, flight: 0.4, closest: 0.03, calm: 0.5 },
    // `noise` turns into `own`, the last chord the network itself gave, note by note.
    step: {
      noise: [1 / 2, 3 / 4, 16 / 15, 7 / 5, 9 / 4, 45 / 16],
      own: [1, 3 / 2, 2, 3, 4, 9 / 2],
      cents: 65,
      gain: 0.03,
      breath: { gain: 0.045, low: 420, high: 700 },
      attack: 0.5,
      tail: 1.8,
      melt: 0.4,
    },
    star: { note: 4, bell: 0.05, gain: 0.03, tail: 1.1 },
    // The long courses go from the first to the second of each pair. `rate` is grains a second; between the
    // two parts of the way in `enter` the notes come in one by one; `bend` is how late the movement gathers speed.
    dark: {
      seconds: 2,
      notes: [[2, 3 / 2], [3, 9 / 4], [4, 3]],
      tone: [0.012, 0], enter: [0, 0], attack: 0.15, bend: 1, tail: 0.05,
      rate: [48, 5], grain: [0.045, 0.022], pitch: [0.75, 0.15], stray: 0.35, cutoff: 3600,
      air: [700, 200], breath: [0.02, 0], wide: [0.9, 0.3],
    },
    rise: {
      seconds: 13,
      notes: [[0.6, 1], [0.73, 3 / 2], [0.85, 2], [1.04, 3], [1.2, 4], [1.27, 9 / 2], [1.47, 6], [1.8, 9]],
      tone: [0.008, 0.03], enter: [0.14, 0.65], attack: 2, bend: 2, tail: 0.1,
      rate: [0.5, 140], grain: [0.06, 0.02], pitch: [0.2, 0.65], stray: 0.4, cutoff: 4500,
      air: [180, 1500], breath: [0, 0.06], wide: [0.15, 1],
    },
    today: {
      seconds: 5,
      notes: [[1 / 4, 1 / 2], [1 / 2, 1], [3 / 4, 3 / 2], [1, 2], [3 / 2, 3], [2, 4], [9 / 4, 9 / 2], [3, 6], [9 / 2, 9]],
      tone: [0.015, 0.045], enter: [0, 0.3], attack: 1, bend: 1.6, tail: 1.2,
      rate: [35, 150], grain: [0.03, 0.022], pitch: [0.2, 0.7], stray: 0.45, cutoff: 4500,
      air: [250, 1700], breath: [0.02, 0.07], wide: [0.3, 1],
    },
    // Into one low note, and into the breath with which a morph begins.
    fall: {
      seconds: 4,
      notes: [[1 / 2, 1 / 2], [1, 1 / 2], [3 / 2, 1 / 2], [2, 1 / 2], [3, 1 / 2], [4, 1], [9 / 2, 1], [6, 1], [9, 1]],
      tone: [0.045, 0.012], enter: [0, 0], attack: 0.5, bend: 2, tail: 0.4,
      rate: [40, 170], grain: [0.03, 0.016], pitch: [0.8, 0.05], stray: 0.4, cutoff: 3600,
      air: [1700, 260], breath: [0.06, 0.05], wide: [1, 0],
    },
    // The bed is silent from the dark until the first star; these are time constants.
    room: { close: 0.35, open: 2.5, stop: 0.12, melt: 0.35 },
    order: { seconds: 3, parts: [[2, 3 / 2, 3], [1, 3 / 4, 3 / 2]], gain: 0.035, pan: 0.8, tail: 1.2 },
    end: { gain: 0.095, glass: 0.06, tail: 2.6 },
  },
  reverb: { seconds: 4.6, decay: 4.2, delay: 0.022, onset: 0.03, bright: 5200, dark: 480, low: 110, wet: 0.16 },
  limiter: { threshold: -12, knee: 10, ratio: 5, attack: 0.004, release: 0.28, soft: 0.6, ceiling: 0.96 },
};

const FRONT = 1.25; // the wave's speed, as in gl/galaxy.js
const SILENT = 8; // time constants until a fade is over (-70 dB)

const clamp = (x, low = 0, high = 1) => Math.min(high, Math.max(low, x));
const mix = (a, b, k) => a + (b - a) * k;
const smoothstep = (a, b, x) => {
  const k = clamp((x - a) / (b - a));
  return k * k * (3 - 2 * k);
};
const chain = (...nodes) => nodes.reduce((a, b) => (a.connect(b), b));

/** A fixed pseudo-random number 0..1 for a pair of integers. */
function hash(n, salt = 0) {
  let h = Math.imul(n + 1, 0x2c1b3c6d) ^ Math.imul(salt + 1, 0x297a2d39);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 13), 0x297a2d39);
  return ((h ^ (h >>> 16)) >>> 0) / 2 ** 32;
}

/** White noise -1..1 from a non-zero seed. */
function whiteNoise(seed) {
  let x = seed | 0;
  return () => {
    x ^= x << 13;
    x ^= x >>> 17;
    x ^= x << 5;
    return x / 2 ** 31;
  };
}

const smoothing = (hertz, rate) => 1 - Math.exp((-2 * Math.PI * hertz) / rate);

/** Adds a decaying sine with a soft start, as a two-term recurrence. */
function addMode(out, rate, hertz, gain, decay, attack) {
  const w = (2 * Math.PI * hertz) / rate;
  const r = Math.exp(-1 / (decay * rate));
  const a = 2 * r * Math.cos(w);
  const b = r * r;
  const fade = Math.exp(-1 / (attack * rate));
  let last = -Math.sin(w) / r;
  let now = 0;
  let closed = 1;
  for (let i = 0; i < out.length; i++) {
    out[i] += gain * now * (1 - closed);
    closed *= fade;
    const next = a * now - b * last;
    last = now;
    now = next;
  }
}

/** Scales to a peak of 1 and closes the end so that it cannot click. */
function finish(out, rate) {
  let peak = 0;
  for (const x of out) peak = Math.max(peak, Math.abs(x));
  const tail = Math.min(out.length, Math.round(0.02 * rate));
  for (let i = 0; i < out.length; i++) {
    out[i] *= Math.min(1, (out.length - 1 - i) / tail) / peak;
  }
  return out;
}

function makeGrains(rate) {
  const { notes, decay, attack } = TONE.grain;
  const bank = [];
  notes.forEach((ratio, i) => {
    const tau = mix(decay[0], decay[1], i / (notes.length - 1));
    // Two of each, a few cents apart, so that a cloud shimmers.
    for (const detune of [0.9975, 1.0025]) {
      const out = new Float32Array(Math.ceil(6 * tau * rate));
      const hertz = TONE.root * ratio * detune;
      addMode(out, rate, hertz, 1, tau, attack);
      addMode(out, rate, hertz * 2.756, 0.16, tau * 0.45, attack);
      bank.push(finish(out, rate));
    }
  });
  return bank;
}

/** A piece set down on glass, at four times the root. */
function makeTouch(rate) {
  const out = new Float32Array(Math.ceil(2 * rate));
  const hertz = TONE.root * 4;
  addMode(out, rate, hertz, 1, 0.3, 0.003);
  addMode(out, rate, hertz * 1.003, 0.5, 0.34, 0.003);
  addMode(out, rate, hertz * 2.756, 0.22, 0.13, 0.002);
  addMode(out, rate, hertz * 5.404, 0.07, 0.05, 0.002);
  addMode(out, rate, hertz * 0.5, 0.5, 0.07, 0.004);
  return finish(out, rate);
}

/** A soft hammer on a low string: a piece is there. */
function makeFeltTouch(rate) {
  const out = new Float32Array(Math.ceil(2.2 * rate));
  const hertz = TONE.root;
  addMode(out, rate, hertz, 1, 0.3, 0.006);
  addMode(out, rate, hertz * 0.5, 0.5, 0.26, 0.01);
  addMode(out, rate, hertz * 2.002, 0.3, 0.2, 0.005);
  addMode(out, rate, hertz * 3.01, 0.1, 0.11, 0.004);
  const felt = makeFelt(rate, 0x2f5);
  for (let i = 0; i < felt.length; i++) out[i] += 0.3 * felt[i];
  return finish(out, rate);
}

/** A tiny dry tick of glass or metal, too short to have a note. */
function makeTick(rate, hertz, decay, seed) {
  const out = new Float32Array(Math.ceil(7 * decay * rate));
  addMode(out, rate, hertz, 1, decay, 0.0004);
  addMode(out, rate, hertz * 1.71, 0.45, decay * 0.6, 0.0004);
  addMode(out, rate, hertz * 0.47, 0.4, decay * 1.2, 0.0004);
  const noise = whiteNoise(seed);
  const soft = smoothing(1.5 * hertz, rate);
  const fall = Math.exp(-1 / (0.4 * decay * rate));
  let level = 0.8;
  let y = 0;
  for (let i = 0; i < out.length; i++) {
    y += soft * (noise() - y);
    out[i] += y * level;
    level *= fall;
  }
  return finish(out, rate);
}

/** `count` ticks from low to high. */
const makeTicks = (rate, { low, high, decay }, count, seed) =>
  Array.from({ length: count }, (_, i) => makeTick(rate, low * (high / low) ** (i / (count - 1)), decay, seed + i));

/** One buffer for each note: a thin string plucked with a nail. */
const makePlucks = (rate, notes) =>
  notes.map((ratio) => {
    const out = new Float32Array(Math.ceil(0.6 * rate));
    const long = 0.13 * ratio ** -0.25;
    for (let k = 1; k <= 7; k++) {
      const hertz = TONE.root * ratio * k * Math.sqrt(1 + 0.0004 * k * k);
      addMode(out, rate, hertz, Math.sin(0.7 * k) / k ** 1.1, long / (1 + 0.55 * (k - 1)), 0.0007);
    }
    return finish(out, rate);
  });

/** One buffer for each note: a grain of glass that rings on for a moment. */
const makeSparks = (rate, { notes, decay }) =>
  notes.map((ratio) => {
    const out = new Float32Array(Math.ceil(6 * decay * rate));
    addMode(out, rate, TONE.root * ratio, 1, decay, 0.003);
    addMode(out, rate, TONE.root * ratio * 2.756, 0.14, 0.4 * decay, 0.003);
    return finish(out, rate);
  });

/** The dull knock of a latch in felt, which falls home in two steps. */
function makeFelt(rate, seed) {
  const out = new Float32Array(Math.ceil(0.09 * rate));
  const knock = (at, gain, pitch) => {
    const part = out.subarray(Math.round(at * rate));
    [[290, 1, 0.011], [530, 0.6, 0.007], [1130, 0.3, 0.004]].forEach(([hertz, level, decay], i) => {
      addMode(part, rate, hertz * pitch * mix(0.84, 1.16, hash(seed, i)), gain * level, decay, 0.0008);
    });
    const noise = whiteNoise(seed + 1);
    const dull = smoothing(1100, rate);
    let y = 0;
    for (let i = 0; i < part.length; i++) {
      const t = i / rate;
      y += dull * (noise() - y);
      part[i] += 1.5 * gain * y * (1 - Math.exp(-t / 0.0008)) * Math.exp(-t / 0.004);
    }
  };
  knock(0, 1, 1);
  knock(mix(0.009, 0.018, hash(seed, 3)), 0.35, 1.25);
  return finish(out, rate);
}

/** Everything falls into place: left and right of a short low thump under a latch. `size` 0..1. */
function makeLatch(rate, size) {
  const { felt, from, to, decay, width } = TONE.morph.latch;
  const [high, low, tau, wide] = [from, to, decay, width].map(([a, b]) => mix(a, b, size));
  const thump = new Float32Array(Math.ceil(7 * tau * rate));
  let phase = 0;
  for (let i = 0; i < thump.length; i++) {
    const t = i / rate;
    phase += (2 * Math.PI * (low + (high - low) * Math.exp(-t / 0.015))) / rate;
    thump[i] = (1 - Math.exp(-t / 0.002)) * Math.exp(-t / tau) * (Math.sin(phase) + 0.2 * Math.sin(2 * phase));
  }
  finish(thump, rate);
  const middle = makeFelt(rate, 0x3b1);
  return [0x5c7, 0x92d].map((seed) => {
    const side = makeFelt(rate, seed);
    const out = thump.slice();
    for (let i = 0; i < middle.length; i++) out[i] += felt * mix(middle[i], side[i], wide);
    return out;
  });
}

/** A low, soft blow that falls in pitch, with a little dull noise. */
function makeImpact(rate) {
  const out = new Float32Array(Math.ceil(1.3 * rate));
  const noise = whiteNoise(0x51f1);
  const dull = smoothing(240, rate);
  let phase = 0;
  let low = 0;
  for (let i = 0; i < out.length; i++) {
    const t = i / rate;
    phase += (2 * Math.PI * (46 + 48 * Math.exp(-t / 0.07))) / rate;
    low += dull * (noise() - low);
    const start = 1 - Math.exp(-t / 0.007);
    out[i] = start * (Math.sin(phase) * Math.exp(-t / 0.17) + 1.6 * low * Math.exp(-t / 0.06));
  }
  return finish(out, rate);
}

/** Air: noise that falls towards the highs, looping without a seam. */
function makeAir(rate) {
  const length = Math.round(6 * rate);
  const seam = Math.round(0.5 * rate);
  const raw = new Float32Array(length + seam);
  const noise = whiteNoise(0x2a77);
  const poles = [120, 800, 5000].map((hertz) => ({ k: smoothing(hertz, rate), gain: 90 / Math.sqrt(hertz), y: 0 }));
  for (let i = 0; i < raw.length; i++) {
    const x = noise();
    for (const pole of poles) {
      pole.y += pole.k * (x - pole.y);
      raw[i] += pole.gain * pole.y;
    }
  }
  const out = raw.slice(0, length);
  let peak = 0;
  for (let i = 0; i < length; i++) {
    if (i < seam) {
      out[i] = raw[i] * Math.sqrt(i / seam) + raw[length + i] * Math.sqrt(1 - i / seam);
    }
    peak = Math.max(peak, Math.abs(out[i]));
  }
  for (let i = 0; i < length; i++) out[i] /= peak;
  return out;
}

/** One side of the room's echo: noise that dies away and darkens, energy 1. */
function makeEcho(rate, seed) {
  const { seconds, decay, delay, onset, bright, dark, low } = TONE.reverb;
  const out = new Float32Array(Math.ceil(seconds * rate));
  const noise = whiteNoise(seed);
  const first = Math.round(delay * rate);
  const fall = 10 ** (-3 / (decay * rate));
  const open = Math.exp(-1 / (onset * rate));
  const rumble = smoothing(low, rate);
  let level = 1;
  let closed = 1;
  let k = 0;
  let body = 0;
  let floor = 0;
  let energy = 0;
  for (let i = first; i < out.length; i++) {
    const n = i - first;
    if (n % 64 === 0) k = smoothing(dark + (bright - dark) * Math.exp((-1.3 * n) / rate), rate);
    body += k * (noise() - body);
    floor += rumble * (body - floor);
    out[i] = (body - floor) * level * (1 - closed) * Math.min(1, (out.length - 1 - i) / (0.3 * rate));
    level *= fall;
    closed *= open;
    energy += out[i] * out[i];
  }
  const scale = 1 / Math.sqrt(energy);
  for (let i = first; i < out.length; i++) out[i] *= scale;
  return out;
}

/** Straight up to `soft`, then bending so that nothing passes the ceiling. */
function softCurve() {
  const { soft, ceiling } = TONE.limiter;
  const room = ceiling - soft;
  const curve = new Float32Array(4097);
  for (let i = 0; i < curve.length; i++) {
    const x = i / 2048 - 1;
    const over = Math.abs(x) - soft;
    curve[i] = over <= 0 ? x : Math.sign(x) * (soft + room * Math.tanh(over / room));
  }
  return curve;
}

/** Rise from silence to `peak`, then die away. Returns when it is over. */
function envelope(param, start, top, peak, tail) {
  param.value = 0;
  param.setValueAtTime(0, start);
  param.linearRampToValueAtTime(peak, top);
  param.setTargetAtTime(0, top, tail);
  return top + SILENT * tail;
}

/** Points [time, value] of a dying away from `peak` at `time`. */
const fall = (time, peak, tail) =>
  [0, 0.5, 1, 1.5, 2, 3, 4, 6, SILENT].map((n) => [time + n * tail, n < SILENT ? peak * Math.exp(-n) : 0]);

/** Points of a smooth way from `a` to `b`, even in pitch if `pitch`. */
const ease = ([start, end], a, b, pitch = false) =>
  Array.from({ length: 9 }, (_, i) => {
    const k = smoothstep(0, 8, i);
    return [mix(start, end, i / 8), pitch ? a * (b / a) ** k : mix(a, b, k)];
  });

/** Changes of `count` nodes from `first`, and the audible ones, largest first. */
function changes(nodes, before, first, count) {
  const change = new Float32Array(count);
  const order = [];
  for (let i = 0; i < count; i++) {
    change[i] = Math.min(1, Math.abs(nodes[first + i] - before[first + i]));
    if (change[i] > TONE.grain.least) order.push(i);
  }
  order.sort((a, b) => change[b] - change[a] || a - b);
  return { change, order };
}

/** The sound at `note` 0..1 of a bank that goes from low to high. */
const pick = (bank, note) => bank[Math.min(bank.length - 1, Math.floor(clamp(note) * bank.length))];

/** Which side of ring 1 a neuron is on: towards White's half (1) or Black's (-1). */
const ringSide = (i) => Math.cos((2 * Math.PI * (i + 0.5)) / 16);

/** Old nets have no ring 1: 16 groups of stars, each from the half it sounds on. */
function starGroups(nodes, first, hidden) {
  const out = new Float32Array(16);
  for (let i = 0; i < 16; i++) {
    const half = first + (ringSide(i) > 0 ? 0 : hidden);
    let n = 0;
    for (let star = i; star < hidden; star += 16) {
      out[i] += nodes[half + star];
      n++;
    }
    out[i] /= Math.max(1, n);
  }
  return out;
}

/** The 16 values of the chord, now and before. */
function chordValues(nodes, before, id, shape) {
  if (shape.deep) {
    return [nodes.subarray(id.ring1, id.ring1 + 16), before.subarray(id.ring1, id.ring1 + 16)];
  }
  // Averages lie close together, so they are spread over the full range.
  const now = starGroups(nodes, id.star, shape.hidden);
  const old = starGroups(before, id.star, shape.hidden);
  const low = Math.min(...now);
  const range = Math.max(...now) - low || 1;
  const spread = (x) => clamp((x - low) / range);
  return [now.map(spread), old.map(spread)];
}

export class Sound {
  #live;
  #string;
  #glass;
  #bow;
  #grains;
  #ticks;
  #clicks;
  #touch;
  #felt;
  #impact;
  #air;
  #master;
  #voices;
  #close; // like #voices, but nearly without echo
  #echo;
  #bedLevel;
  #bedDuck;
  #bedGate;
  #room = null; // the bed's filter, once the bed has begun
  #moves = [];
  #endings = [];
  #morphs = [];
  #openings = [];
  #tunes = []; // what sounds on in the scenes Search and Training
  #steps = [];
  #courses = []; // the long movements of the scene Training
  #hushed = false; // the bed is held back by them
  #plucks = null;
  #cuts = null;
  #sparks = null;
  #lately = {}; // when a sound of each kind was last heard
  #count = { try: 0, cut: 0, spark: 0, iteration: 0, best: 0, step: 0 };
  #bestNotes = TONE.search.best.pairs[1]; // the notes of the best line
  #own = TONE.training.step.own;
  #tension = null;
  #lastMove = -Infinity;

  /**
   * Live, create it (or resume the context) in a click: browsers keep a context
   * silent until then.
   */
  constructor(context) {
    this.context = context;
    this.#live = !('startRendering' in context);
    const rate = context.sampleRate;

    const wave = (partials) =>
      context.createPeriodicWave(new Float32Array(partials.length + 1), Float32Array.of(0, ...partials));
    this.#string = wave(Array.from({ length: 20 }, (_, i) => (i + 1) ** -1.5));
    this.#glass = wave([1, 0.12, 0.05, 0.02]);
    this.#bow = wave([1, 0.32, 0.2, 0.1, 0.07, 0.04]);
    this.#grains = makeGrains(rate);
    this.#ticks = makeTicks(rate, TONE.morph.tick, 24, 0x6d1);
    this.#clicks = makeTicks(rate, TONE.morph.click, 16, 0x4e3);
    this.#touch = this.#buffer(makeTouch(rate));
    this.#felt = this.#buffer(makeFeltTouch(rate));
    this.#impact = this.#buffer(makeImpact(rate));
    this.#air = this.#buffer(makeAir(rate));

    const gain = (value) => this.#gain(value);
    this.#master = gain(TONE.master);
    const rumble = this.#filter('highpass', 28, 0.7);
    const limiter = context.createDynamicsCompressor();
    for (const name of ['threshold', 'knee', 'ratio', 'attack', 'release']) {
      limiter[name].value = TONE.limiter[name];
    }
    const soft = context.createWaveShaper();
    soft.curve = softCurve();
    this.output = gain(1);
    chain(this.#master, rumble, limiter, soft, this.output);

    const convolver = context.createConvolver();
    convolver.normalize = false;
    convolver.buffer = this.#buffer(makeEcho(rate, 0x1d3b), makeEcho(rate, 0x7c95));
    this.#echo = gain(1);
    chain(this.#echo, convolver, gain(TONE.reverb.wet), this.#master);

    this.#voices = gain(1);
    this.#voices.connect(this.#master);
    this.#voices.connect(this.#echo);
    this.#close = gain(1);
    this.#close.connect(this.#master);
    chain(this.#close, gain(TONE.morph.echo), this.#echo);

    this.#bedDuck = gain(1);
    this.#bedLevel = gain(0);
    this.#bedGate = gain(1);
    chain(this.#bedDuck, this.#bedLevel, this.#bedGate, this.#master);
    chain(this.#bedGate, gain(TONE.bed.reverb), this.#echo);
  }

  /** The quiet room. Begins with the first call and never repeats; fades to `level`. */
  bed(time, level, seconds) {
    const start = this.#at(time);
    if (!this.#room) this.#beginBed(start);
    this.#bedLevel.gain.setTargetAtTime(clamp(level), start, Math.max(0.02, seconds / 4));
  }

  /** One move's wave, heard as it is seen. */
  signal({ activity, nodes, shape, previous, travel = 1.4, time, capture = false, check = false, mate = false }) {
    const start = this.#at(time);
    const way = Math.max(0.05, travel);
    const when = (phase) => start + (phase / FRONT) * way;
    const id = nodeIds(shape);
    const before = previous?.length === nodes.length ? previous : new Float32Array(nodes.length);
    const calm = smoothstep(TONE.pace.fast, TONE.pace.slow, start - this.#lastMove);
    this.#lastMove = start;
    this.#leaveCourses(start, TONE.training.room.melt);

    const { last, limit } = TONE.pace;
    this.#moves = this.#makeRoom(this.#moves, start, Math.max(0.06, 0.45 * way), last, limit);
    const group = this.#group(this.#moves, start, mix(TONE.pace.level, 1, calm));
    this.#releaseTension(when(PHASE.ring1), 0.3 * way);

    const duck = this.#bedDuck.gain;
    duck.cancelScheduledValues(start);
    duck.setTargetAtTime(TONE.bed.duck, start, 0.12);
    duck.setTargetAtTime(1, when(PHASE.score), 0.9);

    // While the network itself changes no piece has moved, and its ticks come first.
    const morph = this.#morphs.at(-1);
    const morphing = morph !== undefined && start < morph.until;
    const level = morphing ? TONE.morph.back : 1;
    if (!morphing) this.#touchBoard(group, nodes, before, start);
    if (capture) this.#sample(group, this.#impact, start + 0.01, 1, TONE.impact.gain, group.out);
    this.#shimmer(group, { nodes, before, id, shape, way, when, calm, level });
    this.#chord(group, { now: chordValues(nodes, before, id, shape), way, when, calm });

    const score = Math.tanh(activity.white / 400);
    if (mate) {
      this.#resolution(group, score, when(PHASE.ring2), when(PHASE.score + 0.18));
    } else {
      this.#score(group, { score, change: Math.abs(score - before[id.score]), way, when, calm });
      if (check) this.#holdTension(when(PHASE.ring1), 0.25 * way);
    }
    this.#room?.frequency.setTargetAtTime(TONE.bed.cutoff * 2 ** (TONE.bed.lean * score), when(PHASE.score), 1.5);
  }

  /**
   * The opening, to the timetable of opening.js, from its second `fromSeconds`
   * on. The bed is held back until the score lights. `threads` is the number of
   * stars of both wings.
   */
  opening(startTime, fromSeconds = 0, { pieces = 32, threads = 2048 } = {}) {
    const gate = this.#bedGate.gain;
    const now = this.#at(startTime);
    this.#hushed = false;
    if (fromSeconds < OPENING.score) {
      gate.cancelScheduledValues(now);
      gate.setTargetAtTime(0, now, 0.03);
    }
    // The clock keeps to the timetable: what lies before `start` is left out.
    const start = this.#at(startTime, TONE.opening.ahead);
    const from = fromSeconds + start - startTime;
    this.#openings = this.#makeRoom(this.#openings, start, TONE.pace.cut, 0, 1);
    if (from >= OPENING.score) {
      gate.setTargetAtTime(1, start, TONE.opening.score.room);
      return;
    }
    const clock = { from, when: (seconds) => start + Math.max(0, seconds - from) };
    const [open, close] = [this.#voices, this.#close].map((bus) => {
      const group = this.#group(this.#openings, start, 1, bus);
      group.out.gain.setValueAtTime(0, start);
      group.out.gain.setTargetAtTime(1, start, 0.05);
      return group;
    });

    gate.setTargetAtTime(1, clock.when(OPENING.score), TONE.opening.score.room);

    this.#openBoard(open, close, clock);
    this.#openPieces(open, close, clock, pieces);
    this.#openThreads(open, clock, threads);
    this.#openRings(close, clock);
    this.#openScore(open, clock.when(OPENING.score));
  }

  /** The visitor skips the opening: it falls silent and the bed comes in. */
  openingEnd(time) {
    const start = this.#at(time);
    const fade = TONE.opening.skip / SILENT;
    this.#openings = this.#makeRoom(this.#openings, start, fade, 0, Infinity);
    this.#bedGate.gain.cancelScheduledValues(start);
    this.#bedGate.gain.setTargetAtTime(1, start, TONE.opening.score.room);
  }

  /**
   * One net turning into another, to the moments at which the picture locks: a
   * breath drawn in, a tick for every few stars from the board to the score, the
   * neurons of both rings (`deep` nets only), and one deep click as the whole
   * falls into place after `seconds`. The width of the new net sets its size.
   */
  morph(time, seconds, fromHidden, toHidden, deep = true) {
    const start = this.#at(time);
    const length = Math.max(0.1, seconds);
    const { widths, breath, latch } = TONE.morph;
    const size = clamp(Math.log2(toHidden / widths[0]) / Math.log2(widths[1] / widths[0]));
    this.#leaveCourses(start, TONE.training.room.melt);
    this.#morphs = this.#makeRoom(this.#morphs, start, TONE.pace.cut, 0, 1);
    const group = this.#group(this.#morphs, start, 1, this.#close);
    group.until = start + length;

    this.#breathe(group, {
      start, top: start + 0.93 * breath.until * length, tail: 0.02 * length,
      from: breath.from, to: breath.to, gain: breath.gain, pan: 0, seed: 31,
    });

    this.#scatter(group, this.#locks(length, size, deep), start, 1, group.out);
    const home = this.#buffer(...makeLatch(this.context.sampleRate, size));
    this.#sample(group, home, start + length, 1, latch.gain, group.out);
  }

  /**
   * The scene Search. `x` is the place, -1 left to 1 right, `strength` 0..1:
   *   fold       the network falls into one point within `seconds`; the tone stands at the end
   *   try        a line shoots out; strength: how far from the root
   *   cut        a branch is refuted; strength: how large it was
   *   iteration  the search runs outwards again, one deeper
   *   best       the best line changes; strength: from good for Black to good for White
   *   end        only that line is left
   *   open       a node opens into the network within `seconds`
   * Lines and cuts that come too fast are thinned out here.
   */
  search({ type, time, x = 0, strength = type === 'try' || type === 'cut' || type === 'best' ? 0.5 : 1, seconds }) {
    const start = this.#at(time);
    const at = clamp(x, -1, 1);
    const much = clamp(strength);
    const { fold, iteration } = TONE.search;
    this.#leaveCourses(start, TONE.training.room.melt);
    if (type === 'fold' || type === 'open' || type === 'end') this.#count.iteration = 0;
    if (type === 'fold' || type === 'open') {
      this.#fold(start, Math.max(0.2, seconds ?? fold.seconds), at, much, type === 'open');
    } else if (type === 'try') this.#tryLine(start, at, much);
    else if (type === 'cut') this.#cutBranch(start, at, much);
    else if (type === 'iteration') this.#deepen(start, Math.max(0.2, seconds ?? iteration.seconds), at, much);
    else if (type === 'best') this.#changeBest(start, at, much);
    else if (type === 'end') this.#settleSearch(start, much);
    else throw new Error(`Unknown sound of the search: ${type}`);
  }

  /**
   * The scene Training. `strength` 0..1 is loudness throughout:
   *   dark    the network goes out star by star within `seconds`, and the bed with it
   *   spark   a position flies from `x` to the middle
   *   rise    one game becomes all of them within `seconds`; silence after it
   *   star    the first star lights; the bed slowly returns
   *   step    a snapshot, at `progress` 0 (noise) to 1 (the network's own chord, from its last signal())
   *   order   clusters part within `seconds`
   *   end     the last snapshot stands
   *   today   as `rise`, faster and from more to far more
   *   fall    all of it falls into the middle within `seconds`; a morph() goes on from there
   * dark, rise, today and fall can begin `fromSeconds` into their course; any of
   * them with `strength` 0 breaks off whichever is running.
   */
  training({ type, time, x, strength = 1, progress = 0, seconds, fromSeconds = 0 }) {
    const start = this.#at(time);
    const much = clamp(strength);
    const { spark, order } = TONE.training;
    if (type === 'dark' || type === 'rise' || type === 'today' || type === 'fall') {
      this.#runCourse(type, start, much, seconds, fromSeconds);
    } else if (type === 'spark') this.#flyIn(start, clamp(x ?? spark.from, -1, 1), much);
    else if (type === 'star') this.#lightStar(start, much);
    else if (type === 'step') this.#chordAt(start, clamp(progress), much);
    else if (type === 'order') this.#part(start, Math.max(0.2, seconds ?? order.seconds), much);
    else if (type === 'end') this.#settleTraining(start, much);
    else throw new Error(`Unknown sound of the training: ${type}`);
  }

  /** The last chord. Everything else, the bed too, fades; bed() brings the room back. */
  end(time) {
    const start = this.#at(time);
    this.#moves = this.#makeRoom(this.#moves, start, 1.2, 0, Infinity);
    this.#endings = this.#makeRoom(this.#endings, start, 1.2, 0, Infinity);
    this.#morphs = this.#makeRoom(this.#morphs, start, 1.2, 0, Infinity);
    this.#openings = this.#makeRoom(this.#openings, start, 1.2, 0, Infinity);
    this.#tunes = this.#makeRoom(this.#tunes, start, 1.2, 0, Infinity);
    this.#steps = this.#makeRoom(this.#steps, start, 1.2, 0, Infinity);
    this.#courses = this.#makeRoom(this.#courses, start, 1.2, 0, Infinity);
    this.#releaseTension(start, 0.6);
    this.#bedLevel.gain.setTargetAtTime(0, start, 2.4);
    const group = this.#group(this.#endings, start, 1);
    const { gain, glass } = TONE.end;
    this.#strings(group, [[1 / 4, 0.8], [1 / 2, 1], [3 / 4, 0.6], [3 / 2, 0.35], [5 / 2, 0.2]], {
      start, turn: start + 0.4, full: start + 1.6, tail: 2.8, gain, dark: 150, bright: 700,
    });
    this.#arpeggio(group, [2, 3, 5, 6], { start: start + 0.7, step: 0.28, attack: 0.3, tail: 2.4, gain: glass });
  }

  mute(on, time) {
    this.output.gain.setTargetAtTime(on ? 0 : 1, this.#at(time), 0.08);
  }

  // Building blocks

  #at(time, ahead = TONE.ahead) {
    return Math.max(time, this.#live ? this.context.currentTime + ahead : 0);
  }

  #gain(value) {
    const node = this.context.createGain();
    node.gain.value = value;
    return node;
  }

  #filter(type, hertz, q) {
    const node = this.context.createBiquadFilter();
    node.type = type;
    node.frequency.value = hertz;
    node.Q.value = q;
    return node;
  }

  #panner(pan) {
    const node = this.context.createStereoPanner();
    node.pan.value = clamp(pan, -1, 1);
    return node;
  }

  #buffer(...channels) {
    const { sampleRate } = this.context;
    const buffer = this.context.createBuffer(channels.length, channels[0].length, sampleRate);
    channels.forEach((data, i) => buffer.getChannelData(i).set(data));
    return buffer;
  }

  #oscillator(wave, hertz) {
    const node = this.context.createOscillator();
    node.setPeriodicWave(wave);
    node.frequency.value = hertz;
    return node;
  }

  /** Everything one event sounds with, behind one fader. */
  #group(list, start, level, bus = this.#voices) {
    const out = this.#gain(level);
    out.connect(bus);
    const left = this.#panner(-0.65);
    const right = this.#panner(0.65);
    left.connect(out);
    right.connect(out);
    const group = { out, left, right, level, start, end: start, sources: [], open: 0 };
    list.push(group);
    return group;
  }

  /**
   * Fades older groups for a new one: the latest to `last` of its level, the
   * others out, those beyond `limit` or replaced at the same moment at once.
   * Only setTargetAtTime is used on a fader, so fades can overlap freely.
   */
  #makeRoom(list, time, fade, last, limit) {
    const alive = list.filter((group) => group.end > time);
    alive.forEach((group, i) => {
      const age = alive.length - i;
      const replaced = time - group.start < TONE.pace.same;
      const target = age === 1 && !replaced ? last * group.level : 0;
      const tau = replaced || age >= limit ? TONE.pace.cut : fade;
      group.out.gain.setTargetAtTime(target, time, tau);
      if (target > 0) return;
      group.end = Math.min(group.end, time + SILENT * tau);
      for (const playing of group.sources) {
        if (playing.end <= group.end) continue;
        playing.end = group.end;
        playing.source.stop(group.end);
      }
    });
    return alive;
  }

  /** Starts a source and stops it at `end`; the last one to finish frees the group. */
  #play(group, source, start, end, offset) {
    if (offset === undefined) source.start(start);
    else source.start(start, offset);
    source.stop(end);
    group.sources.push({ source, end });
    group.end = Math.max(group.end, end);
    if (!this.#live) return;
    group.open++;
    source.onended = () => {
      source.disconnect();
      if (--group.open === 0) group.out.disconnect();
    };
  }

  #sample(group, buffer, start, rate, level, destination) {
    const source = this.context.createBufferSource();
    source.buffer = buffer;
    source.playbackRate.value = rate;
    chain(source, this.#gain(level), destination);
    this.#play(group, source, start, start + buffer.duration / rate);
  }

  /** One glass tone. */
  #tone(group, ratio, { start, attack, gain, tail, destination }) {
    const source = this.#oscillator(this.#glass, TONE.root * ratio);
    const level = this.#gain(0);
    const end = envelope(level.gain, start, start + attack, gain, tail);
    chain(source, level, destination);
    this.#play(group, source, start, end);
  }

  #arpeggio(group, notes, { start, step, attack, tail, gain }) {
    const sides = [group.out, group.left, group.right];
    notes.forEach((ratio, i) => {
      this.#tone(group, ratio, {
        start: start + i * step,
        attack,
        gain: (gain * Math.min(1.2, ratio ** -TONE.chord.tilt)) / Math.sqrt(notes.length / 3),
        tail: tail * Math.min(1.2, ratio ** -0.2),
        destination: sides[i % 3],
      });
    });
  }

  /** Low strings. Voices are [ratio, gain, ratio before the turn]. */
  #strings(group, voices, { start, turn, full, tail, gain, dark, bright }) {
    const filter = this.#filter('lowpass', dark, 0.4);
    const glide = Math.max(0.03, (full - turn) * 0.4);
    filter.frequency.setTargetAtTime(bright, turn, glide);
    filter.frequency.setTargetAtTime(dark, full + 0.4 * tail, tail);
    const level = this.#gain(0);
    const end = envelope(level.gain, start, full, gain, tail);
    chain(filter, level, group.out);
    const total = voices.reduce((sum, voice) => sum + voice[1], 0);
    for (const [ratio, amount, from = ratio] of voices) {
      if (amount < 0.02) continue;
      const source = this.#oscillator(this.#string, TONE.root * from);
      if (from !== ratio) source.frequency.setTargetAtTime(TONE.root * ratio, turn, glide * 0.6);
      chain(source, this.#gain(amount / Math.max(1, total * 0.6)), filter);
      this.#play(group, source, start, end);
    }
  }

  #breathe(group, { start, top, tail, from, to, gain, pan, seed }) {
    const source = this.context.createBufferSource();
    source.buffer = this.#air;
    source.loop = true;
    const filter = this.#filter('bandpass', from, TONE.breath.q);
    filter.frequency.setValueAtTime(from, start);
    filter.frequency.exponentialRampToValueAtTime(to, top);
    const level = this.#gain(0);
    const end = envelope(level.gain, start, top, gain, tail);
    chain(source, filter, level, this.#panner(pan), group.out);
    this.#play(group, source, start, end, hash(seed, 41) * this.#air.duration);
  }

  /**
   * Many short sounds mixed into one buffer, so that all of them cost one source.
   * Each has `at` (seconds), `sound` (samples), `pan` -1..1 and `gain`.
   */
  #scatter(group, hits, start, level, destination) {
    const rate = this.context.sampleRate;
    const offsetOf = ({ at }) => Math.round(at * rate);
    const length = hits.reduce((most, hit) => Math.max(most, offsetOf(hit) + hit.sound.length), 0);
    const buffer = this.context.createBuffer(2, length + 1, rate);
    const left = buffer.getChannelData(0);
    const right = buffer.getChannelData(1);
    for (const hit of hits) {
      const { sound, pan, gain } = hit;
      const offset = offsetOf(hit);
      const angle = ((pan + 1) * Math.PI) / 4;
      const l = gain * Math.cos(angle);
      const r = gain * Math.sin(angle);
      for (let i = 0; i < sound.length; i++) {
        left[offset + i] += l * sound[i];
        right[offset + i] += r * sound[i];
      }
    }
    this.#sample(group, buffer, start, 1, level, destination);
  }

  /** A cloud of glass grains, each with a `note` 0..1 (low to high) in place of its `sound`. */
  #cloud(group, sparks, start, cutoff, level = 1) {
    if (!sparks.length) return;
    const hits = sparks.map(({ at, note, pan, gain }) => ({ at, sound: pick(this.#grains, note), pan, gain }));
    const filter = this.#filter('lowpass', cutoff, 0.5);
    filter.connect(group.out);
    this.#scatter(group, hits, start, level * TONE.grain.gain, filter);
  }

  /** Lets a parameter run through points [seconds, value], from wherever `clock` begins. */
  #follow(param, points, { from, when }) {
    let next = points.findIndex(([seconds]) => seconds > from);
    if (next < 0) next = points.length;
    let value = points[Math.max(0, next - 1)][1];
    if (next > 0 && next < points.length) {
      const [[a, before], [b, after]] = [points[next - 1], points[next]];
      value = mix(before, after, (from - a) / (b - a));
    }
    param.value = value;
    param.setValueAtTime(value, when(next > 0 ? from : points[0][0]));
    for (const [seconds, target] of points.slice(next)) param.linearRampToValueAtTime(target, when(seconds));
  }

  /** One drawn-out tone; `pitch` (ratios), `level` and `pan` are points [seconds, value]. */
  #line(group, clock, wave, { pitch, level, pan }) {
    const last = level.at(-1)[0];
    if (last <= clock.from) return;
    const source = this.#oscillator(wave, TONE.root);
    const gain = this.#gain(0);
    const place = this.#panner(0);
    this.#follow(source.frequency, pitch.map(([seconds, ratio]) => [seconds, TONE.root * ratio]), clock);
    this.#follow(gain.gain, level, clock);
    this.#follow(place.pan, pan, clock);
    chain(source, gain, place, group.out);
    this.#play(group, source, clock.when(level[0][0]), clock.when(last));
  }

  /** Those of the `hits` (as in #scatter, `at` in seconds of the clock) that are still to come. */
  #strew(group, clock, hits, cutoff) {
    const ahead = hits.filter(({ at }) => at >= clock.from);
    if (!ahead.length) return;
    const first = ahead.reduce((least, { at }) => Math.min(least, at), Infinity);
    const filter = this.#filter('lowpass', cutoff, 0.5);
    filter.connect(group.out);
    this.#scatter(group, ahead.map((hit) => ({ ...hit, at: hit.at - first })), clock.when(first), 1, filter);
  }

  /** A sample at `seconds` of the clock, unless that is past. */
  #strike(group, clock, seconds, buffer, { rate, gain, pan, destination = group.out }) {
    if (seconds < clock.from) return;
    const place = this.#panner(pan);
    place.connect(destination);
    this.#sample(group, buffer, clock.when(seconds), rate, gain, place);
  }

  // The parts of the opening

  /** The point is one tone, the line draws two more out of it, the grid unfolds in ticks. */
  #openBoard(open, close, clock) {
    const { point, line, grid } = OPENING;
    const { line: tone, grid: ticks } = TONE.opening;
    const [start, end] = grid;
    const out = [[start, 0.8], [mix(start, end, 0.45), 0.4], [mix(start, end, 0.8), 0.08], [end - 0.2, 0]];
    const level = (points) => [...points, ...out].map(([seconds, x]) => [seconds, tone.gain * x]);
    this.#line(open, clock, this.#glass, {
      pitch: [[point, tone.from]],
      level: level([[point, 0], [point + 0.3, 1], [point + 1.2, 0.55], [line[0], 0.7]]),
      pan: [[point, 0]],
    });
    tone.to.forEach((ratio, i) => {
      this.#line(open, clock, this.#glass, {
        pitch: ease(line, tone.from, ratio, true),
        level: level([[line[0], 0], [line[0] + 0.7, 0.6]]),
        pan: ease(line, 0, i ? tone.pan : -tone.pan),
      });
    });

    const hits = Array.from({ length: ticks.count }, (_, i) => {
      const progress = ((i + 0.6 * hash(i, 51)) / ticks.count) ** 0.75;
      return {
        at: mix(start, end - 0.15, progress),
        sound: pick(this.#ticks, 0.55 * hash(i, 52) + 0.4 * progress),
        pan: (i & 1 ? 1 : -1) * 0.9 * progress * hash(i, 53),
        gain: ticks.gain * mix(0.4, 1, hash(i, 54)) * Math.min(1, 0.3 + 2 * progress),
      };
    });
    this.#strew(close, clock, hits, 5000);
  }

  /**
   * Dust gathers, ever denser, and closes with one felt touch for each piece. The
   * first is heard in the wide room, the others close by, and damped after the
   * last, so that silence follows.
   */
  #openPieces(open, close, clock, n) {
    const { speck, first, others, gather, cutoff } = TONE.opening.dust;
    const { felt } = TONE.opening;
    const alone = [{ at: OPENING.speck, sound: pick(this.#grains, 0.7), pan: 0, gain: speck }];
    const rush = [];
    const finale = pieceTime(n - 1, n);
    const damper = this.#gain(1);
    damper.connect(close.out);
    this.#follow(damper.gain, fall(finale.start + finale.seconds + 0.15, 1, felt.damp), clock);
    let before = OPENING.first[0];
    for (let k = 0; k < n; k++) {
      const { start, seconds } = pieceTime(k, n);
      const [count, gain] = k ? others : first;
      const side = k & 1 ? 1 : -1; // White and Black in turn
      const hits = k ? rush : alone;
      const place = k ? side * felt.pan * hash(k, 61) : 0;
      for (let i = 0; i < count; i++) {
        const progress = ((i + 0.5 * hash(i, 62 + k)) / count) ** gather;
        hits.push({
          at: start + 0.96 * seconds * progress,
          sound: pick(this.#grains, mix(0.95, 0.35, progress) * hash(i, 163 + k) + 0.05),
          pan: clamp(place + (1 - progress) * (1.8 * hash(i, 264 + k) - 0.9), -1, 1),
          gain: gain * mix(0.5, 1, progress * hash(i, 365 + k)),
        });
      }
      const closed = start + seconds;
      this.#strike(k ? close : open, clock, closed, this.#felt, {
        destination: k ? damper : open.out,
        rate: k ? mix(0.99, 1.01, hash(k, 66)) : 1,
        gain: k ? felt.others * Math.sqrt(clamp((closed - before) / felt.crowded, 0.1)) : felt.gain,
        pan: place,
      });
      before = closed;
    }
    this.#strew(open, clock, alone, cutoff);
    this.#strew(close, clock, rush, cutoff);
  }

  /** Each of the first threads is a bowed note, the rest melt into a chord. */
  #openThreads(open, clock, n) {
    const { threads, shimmer } = TONE.opening;
    const { notes, gain, rise, tail, bell, grain, closest, cutoff } = threads;
    const side = (k) => (k & 1 ? 1 : -1);
    const singles = Math.min(n, notes.length);
    for (let k = 0; k < singles; k++) {
      const { start, seconds } = threadTime(k, n);
      const lands = start + seconds;
      const late = k / notes.length;
      const peak = gain / (1 + 1.8 * late);
      const pan = side(k) * threads.pan * mix(0.6, 1, hash(k, 71));
      this.#line(open, clock, this.#bow, {
        pitch: ease([start, lands], notes[k] / mix(...rise, late), notes[k], true),
        level: [[start, 0], [mix(start, lands, 0.3), 0.55 * peak], ...fall(lands, peak, mix(...tail, late))],
        pan: ease([start, lands], 0, pan),
      });
      this.#strike(open, clock, lands, this.#touch, { rate: notes[k] / 2, gain: bell / (1 + late), pan });
    }

    const hits = [];
    let last = -Infinity;
    for (let k = singles; k < n; k++) {
      const { start, seconds } = threadTime(k, n);
      const at = start + seconds;
      if (at - last < closest) continue;
      last = at;
      hits.push({
        at,
        sound: pick(this.#grains, hash(k, 72)),
        pan: side(k) * mix(0.2, 0.95, hash(k, 73)),
        gain: grain * mix(0.4, 1, hash(k, 74)),
      });
    }
    this.#strew(open, clock, hits, cutoff);

    const { rings, score } = OPENING;
    const growth = (n / 2 / shimmer.first) ** (1 / (shimmer.notes.length - 1));
    shimmer.notes.forEach((ratio, i) => {
      const { start } = threadTime(Math.round(shimmer.first * growth ** i), n);
      const peak = shimmer.gain * Math.min(1.2, ratio ** -TONE.chord.tilt);
      const full = Math.min(start + shimmer.swell, rings[1] - 0.1);
      for (const way of [-1, 1]) {
        // One of the two is weaker, or together they would throb.
        const part = way === side(i) ? peak : 0.5 * peak;
        const detune = 1 + way * shimmer.detune * mix(0.5, 1, hash(i, 75));
        this.#line(open, clock, this.#glass, {
          pitch: [[start, ratio * detune], ...ease([score, score + 0.5], ratio * detune, shimmer.resolved[i] * detune, true)],
          // It holds its breath between the rings and the score.
          level: [
            [start, 0], [full, 0.6 * part], [rings[1], part], [score - 0.05, 0.5 * part],
            ...fall(score + 0.4, 0.7 * part, shimmer.tail),
          ],
          pan: [[start, way * mix(0.6, 0.95, i / (shimmer.notes.length - 1))]],
        });
      }
    });
  }

  /** A dial of 16 clicks, then one of 32 finer ones. */
  #openRings(close, clock) {
    const { gain, pan } = TONE.opening.rings;
    const hits = [];
    for (const ring of [1, 2]) {
      const count = 16 * ring;
      for (let i = 0; i < count; i++) {
        const turn = i / count;
        hits.push({
          at: ringTime(ring, i),
          sound: pick(ring === 1 ? this.#clicks : this.#ticks, 0.25 + 0.4 * turn + 0.15 * hash(i, 80 + ring)),
          pan: -pan * ringSide(i / ring),
          gain: gain[ring - 1] * (i % 4 ? 0.75 : 1),
        });
      }
    }
    this.#strew(close, clock, hits, 6000);
  }

  /** The score lights: the bass enters for the first time and the chord finds its third. */
  #openScore(open, start) {
    const { strings, glass, gain, bells, impact, bright, tail, sparks } = TONE.opening.score;
    this.#sample(open, this.#impact, start, 0.8, impact, open.out);
    this.#strings(open, strings, { start, turn: start + 0.1, full: start + 1.1, tail, gain, dark: 160, bright });
    this.#arpeggio(open, glass, { start: start + 0.05, step: 0.09, attack: 0.35, tail, gain: bells });
    const cloud = Array.from({ length: sparks }, (_, i) => {
      const at = 1.8 * hash(i, 11) ** 1.6;
      return { at, note: hash(i, 12), pan: 1.8 * hash(i, 13) - 0.9, gain: (1 - at / 2.4) / 7 };
    });
    this.#cloud(open, cloud, start + 0.04, 3600);
  }

  /** The ticks of a morph of `length` seconds: stars, then the neurons of both rings. */
  #locks(length, size, deep) {
    const { stars, ring1, ring2, jitter, closest } = TONE.morph;
    const hits = [];
    const run = ({ from, to, gain }, count, seed, voice) => {
      const n = Math.min(count, 1 + Math.floor(((to - from) * length) / closest));
      for (let i = 0; i < n; i++) {
        const progress = clamp((i + jitter * (hash(i, seed) - 0.5)) / Math.max(1, n - 1));
        const { sound, pan } = voice(i, progress);
        hits.push({ at: mix(from, to, progress) * length, sound, pan, gain: gain * mix(0.6, 1, hash(i, seed + 1)) });
      }
    };
    run(stars, Math.round(mix(...stars.count, size)), 32, (i, progress) => ({
      sound: pick(this.#ticks, mix(hash(i, 34), progress, stars.rise)),
      pan: (i & 1 ? 1 : -1) * mix(0.35, 0.9, hash(i, 35)),
    }));
    if (deep) {
      run(ring1, ring1.count, 36, (i) => ({ sound: pick(this.#clicks, hash(i, 43)), pan: -0.5 * ringSide(i) }));
      run(ring2, ring2.count, 39, (i) => ({ sound: pick(this.#ticks, mix(0.5, 1, hash(i, 42))), pan: -0.35 * ringSide(i) }));
    }
    return hits;
  }

  // The parts of the scenes

  /** How loud a sound of this kind may be so soon after the last one; 0 leaves it out. */
  #thin(kind, start, { closest = 0, calm }) {
    const gap = start - (this.#lately[kind] ?? -Infinity);
    if (gap < closest) return 0;
    this.#lately[kind] = start;
    return Math.sqrt(clamp(gap / calm, 0.1));
  }

  /** A single short sound at `pan`, or on its way to `to`. */
  #ping(bus, start, buffer, { rate = 1, gain, pan, to = pan, flight = 0 }) {
    const group = this.#group([], start, 1, bus);
    const place = this.#panner(pan);
    if (flight > 0) {
      place.pan.setValueAtTime(clamp(pan, -1, 1), start);
      place.pan.linearRampToValueAtTime(to, start + flight);
    }
    place.connect(group.out);
    this.#sample(group, buffer, start, rate, gain, place);
  }

  /** Everything drawn into one tone at `x`, or, if it `opens`, let out of it. */
  #fold(start, length, x, strength, opens) {
    const { point, notes, gain, breath, grains, grain, tone, bell, tail } = TONE.search.fold;
    this.#moves = this.#makeRoom(this.#moves, start, 0.4 * length, 0, Infinity);
    this.#steps = this.#makeRoom(this.#steps, start, 0.4 * length, 0, Infinity);
    this.#tunes = this.#makeRoom(this.#tunes, start, 0.4 * length, 0, Infinity);
    this.#releaseTension(start, 0.3 * length);
    const group = this.#group(this.#tunes, start, mix(0.6, 1, strength));
    const clock = { from: 0, when: (seconds) => start + seconds };
    const span = opens ? [0.05 * length, 0.9 * length] : [0.1 * length, 0.95 * length];
    const way = (wide, narrow, pitch) => ease(span, ...(opens ? [narrow, wide] : [wide, narrow]), pitch);

    notes.forEach((ratio, i) => {
      const peak = gain * Math.min(1.2, ratio ** -TONE.chord.tilt);
      const wide = (i & 1 ? 1 : -1) * mix(0.3, 0.95, i / (notes.length - 1));
      this.#line(group, clock, this.#glass, {
        pitch: way(ratio, point, true),
        level: opens
          ? [[0, 0], [0.15 * length, 0.4 * peak], ...fall(0.85 * length, peak, tail)]
          : [[0, 0], [0.3 * length, peak], [0.85 * length, 0.4 * peak], [1.05 * length, 0]],
        pan: way(wide, x),
      });
    });
    this.#line(group, clock, this.#glass, {
      pitch: [[0, point]],
      level: opens
        ? [[0, 0], [0.06 * length, tone], [0.5 * length, 0.3 * tone], [0.9 * length, 0]]
        : [[0.6 * length, 0], ...fall(length, tone, tail)],
      pan: [[0, x]],
    });
    const place = this.#panner(x);
    place.connect(group.out);
    this.#sample(group, this.#touch, start + (opens ? 0 : length), 1, bell, place);
    this.#breathe(group, {
      start, top: start + 0.75 * length, tail: opens ? 0.3 * length : 0.06 * length,
      from: opens ? breath.narrow : breath.wide, to: opens ? breath.wide : breath.narrow,
      gain: breath.gain, pan: 0.5 * x, seed: opens ? 92 : 91,
    });
    const sparks = Array.from({ length: grains }, (_, i) => {
      const far = 1 - ((i + hash(i, 93)) / grains) ** 0.7; // from the point
      return {
        at: length * (opens ? far : 0.97 * (1 - far)),
        note: mix(0.55, hash(i, 94), far),
        pan: mix(x, 1.9 * hash(i, 95) - 0.95, far),
        gain: grain * mix(0.4, 1, hash(i, 96)),
      };
    });
    this.#cloud(group, sparks, start, 3800);
  }

  /** A line shoots out: a plucked hair, higher the further from the root. */
  #tryLine(start, x, strength) {
    const { notes, gain, stray } = TONE.search.try;
    const level = this.#thin('try', start, TONE.search.try);
    if (!level) return;
    const n = this.#count.try++;
    this.#plucks ??= makePlucks(this.context.sampleRate, notes).map((data) => this.#buffer(data));
    const note = Math.round(strength * (notes.length - 1) + stray * (hash(n, 101) - 0.5));
    this.#ping(this.#close, start, this.#plucks[clamp(note, 0, notes.length - 1)], {
      gain: gain * level * mix(0.7, 1, hash(n, 102)),
      pan: 0.85 * x,
    });
  }

  /** A branch closes: a tick, lower and louder for a larger `strength`. */
  #cutBranch(start, x, strength) {
    const { cut } = TONE.search;
    const level = this.#thin('cut', start, cut);
    if (!level) return;
    const n = this.#count.cut++;
    this.#cuts ??= makeTicks(this.context.sampleRate, cut, 10, 0x7a9).map((data) => this.#buffer(data));
    this.#ping(this.#close, start, pick(this.#cuts, 1 - strength + cut.stray * (hash(n, 103) - 0.5)), {
      gain: cut.gain * level * mix(0.6, 1, strength),
      pan: 0.85 * x,
    });
  }

  /** The search starts anew from the root, one deeper: a breath that runs outwards. */
  #deepen(start, length, x, strength) {
    const { gain, low, high, rise, most, notes, tone } = TONE.search.iteration;
    const n = this.#count.iteration++;
    this.#tunes = this.#makeRoom(this.#tunes, start, 0.3 * length, 0.3, 3);
    const group = this.#group(this.#tunes, start, mix(0.5, 1, strength));
    const up = 2 ** Math.min(most, rise * n);
    for (const side of [-1, 1]) {
      this.#breathe(group, {
        start, top: start + 0.4 * length, tail: 0.14 * length,
        from: low * up, to: high * up, gain, pan: clamp(0.3 * x + 0.75 * side, -1, 1), seed: 2 * n + (side + 1) / 2 + 110,
      });
    }
    this.#tone(group, notes[Math.min(n, notes.length - 1)], {
      start, attack: 0.4 * length, gain: tone, tail: 0.25 * length, destination: group.out,
    });
  }

  /** Another line is the best now: two notes, higher the better it is for White. */
  #changeBest(start, x, strength) {
    const { pairs, gain, step, calm } = TONE.search.best;
    const level = this.#thin('best', start, { calm });
    const pair = pairs[Math.min(pairs.length - 1, Math.floor(strength * pairs.length))];
    this.#bestNotes = pair;
    // Up and down in turn, so that the same pair is heard as a change too.
    const notes = this.#count.best++ & 1 ? [pair[1], pair[0]] : pair;
    notes.forEach((ratio, i) => {
      const loud = gain * level * (i ? 1 : 0.8);
      this.#ping(this.#voices, start + i * step, this.#touch, { rate: ratio / 4, gain: loud, pan: 0.6 * x });
    });
  }

  /** Silence but for one line: the notes of the best one, over warm strings. */
  #settleSearch(start, strength) {
    const { gain, glass, third, bright, tail, duck, hold } = TONE.search.end;
    this.#tunes = this.#makeRoom(this.#tunes, start, 0.2, 0, Infinity);
    const bed = this.#bedDuck.gain;
    bed.cancelScheduledValues(start);
    bed.setTargetAtTime(duck, start, 0.2);
    bed.setTargetAtTime(1, start + hold, 1.5);
    const group = this.#group(this.#tunes, start, mix(0.6, 1, strength));
    const [low, high] = this.#bestNotes;
    this.#strings(group, [[1 / 4, 0.6], [1 / 2, 1], [3 / 4, 0.6], [low / 2, 0.4], [5 / 2, 0.15]], {
      start: start + 0.3, turn: start + 0.5, full: start + 1.6, tail, gain, dark: 160, bright,
    });
    this.#arpeggio(group, [low, high, third], { start: start + 0.45, step: 0.24, attack: 0.12, tail, gain: glass });
  }

  /** Ends the long courses, if one is running, and lets the bed return. */
  #leaveCourses(start, fade) {
    this.#courses = this.#makeRoom(this.#courses, start, fade, 0, Infinity);
    if (!this.#hushed) return;
    this.#hushed = false;
    const gate = this.#bedGate.gain;
    gate.cancelScheduledValues(start);
    gate.setTargetAtTime(1, start, TONE.training.room.open);
  }

  #runCourse(type, start, strength, seconds, fromSeconds) {
    const { room, [type]: course } = TONE.training;
    if (strength === 0) {
      this.#courses = this.#makeRoom(this.#courses, start, room.stop, 0, Infinity);
      return;
    }
    if (type === 'dark' || type === 'rise') {
      this.#courses = this.#makeRoom(this.#courses, start, room.melt, 0, Infinity);
      for (const list of [this.#moves, this.#endings, this.#morphs, this.#tunes, this.#steps]) {
        this.#makeRoom(list, start, room.close, 0, Infinity);
      }
      this.#releaseTension(start, room.close);
      this.#hushed = true;
      const gate = this.#bedGate.gain;
      gate.cancelScheduledValues(start);
      gate.setTargetAtTime(0, start, room.close);
    } else this.#leaveCourses(start, room.melt);
    const length = Math.max(0.2, seconds ?? course.seconds);
    if (fromSeconds < length) this.#travel(start, length, strength, Math.max(0, fromSeconds), course);
  }

  /** One long movement of tones, grains and air at once; `course` is one of those in TONE.training. */
  #travel(start, length, strength, from, course) {
    const { notes, tone, enter, attack, bend, tail, rate, grain, pitch, stray, cutoff, air, breath, wide } = course;
    const clock = { from, when: (seconds) => start + Math.max(0, seconds - from) };
    const group = this.#group(this.#courses, start, mix(0.5, 1, strength), this.#close);
    if (from > 0) {
      const fader = group.out.gain;
      fader.setValueAtTime(0, start);
      fader.setTargetAtTime(group.level, start, 0.05);
    }
    // Points on the way from one value to another; everything has arrived a little before the end.
    const along = (value, since = 0) =>
      Array.from({ length: 24 }, (_, i) => [(length * i) / 24, value(Math.min(1, i / 22) ** bend, i / 24)])
        .filter(([seconds]) => seconds > since);
    const glide = ([a, b]) => along((k) => a * (b / a) ** k, -1);
    const swell = ([a, b], since, scale) => {
      const level = (seconds, way) => scale * mix(a, b, way) * smoothstep(0, attack, seconds - since);
      return [
        [since, 0],
        ...along((_, way) => level(way * length, way), since),
        ...fall(length, level(length, 1), tail),
      ];
    };

    notes.forEach((note, i) => {
      const since = length * mix(...enter, i / notes.length);
      const loud = Math.min(1.2, Math.max(note[0], note[1]) ** -TONE.chord.tilt);
      for (const side of [-1, 1]) {
        // As in the opening, one of the two is weaker, or together they would throb.
        const weak = (side > 0) === (i % 2 > 0) ? 1 : 0.35;
        const detune = 1 + side * TONE.opening.shimmer.detune * mix(0.5, 1, hash(i, 161));
        const place = side * mix(0.75, 1, i / (notes.length - 1));
        this.#line(group, clock, this.#glass, {
          pitch: glide(note.map((ratio) => ratio * detune)),
          level: swell(tone, since, loud * weak),
          pan: along((k) => place * mix(...wide, k), -1),
        });
      }
    });

    for (const side of [-1, 1]) {
      this.#wind(group, clock, {
        note: glide(air),
        level: swell(breath, 0, 1),
        pan: along((k) => 0.8 * side * mix(...wide, k), -1),
        seed: 171 + side,
      });
    }

    // Their number grows or dwindles by the same factor every second.
    const growth = Math.log(rate[1] / rate[0]);
    const count = Math.floor((length * (rate[1] - rate[0])) / growth);
    const hits = Array.from({ length: count }, (_, i) => {
      const way = Math.log(1 + ((i + 0.6 * hash(i, 172)) * growth) / (length * rate[0])) / growth;
      return {
        at: way * length,
        sound: pick(this.#grains, mix(...pitch, way) + stray * (hash(i, 173) - 0.5)),
        pan: (i & 1 ? 1 : -1) * mix(...wide, way) * mix(0.1, 0.95, hash(i, 174)),
        gain: mix(...grain, way) * mix(0.5, 1, hash(i, 175)),
      };
    });
    this.#strew(group, clock, hits, cutoff);
  }

  /** Air whose pitch (Hz), `level` and `pan` run through points [seconds, value]. */
  #wind(group, clock, { note, level, pan, seed }) {
    const last = level.at(-1)[0];
    if (last <= clock.from) return;
    const source = this.context.createBufferSource();
    source.buffer = this.#air;
    source.loop = true;
    const band = this.#filter('bandpass', note[0][1], TONE.breath.q);
    const gain = this.#gain(0);
    const place = this.#panner(0);
    this.#follow(band.frequency, note, clock);
    this.#follow(gain.gain, level, clock);
    this.#follow(place.pan, pan, clock);
    chain(source, band, gain, place, group.out);
    this.#play(group, source, clock.when(level[0][0]), clock.when(last), hash(seed, 41) * this.#air.duration);
  }

  /** The first star: the note of the opening's point. */
  #lightStar(start, strength) {
    const { note, bell, gain, tail } = TONE.training.star;
    this.#leaveCourses(start, TONE.training.room.stop);
    const group = this.#group(this.#tunes, start, mix(0.5, 1, strength));
    this.#sample(group, this.#touch, start, note / 4, bell, group.out);
    this.#tone(group, note, { start, attack: 0.05, gain, tail, destination: group.out });
  }

  /** One position flies in, from the boards to the network. */
  #flyIn(start, x, strength) {
    const { spark } = TONE.training;
    const level = this.#thin('spark', start, spark);
    if (!level) return;
    const n = this.#count.spark++;
    this.#sparks ??= makeSparks(this.context.sampleRate, spark).map((data) => this.#buffer(data));
    this.#ping(this.#voices, start, pick(this.#sparks, hash(n, 131)), {
      gain: spark.gain * level * mix(0.4, 1, strength) * mix(0.6, 1, hash(n, 132)), pan: x, to: 0, flight: spark.flight,
    });
  }

  /** The chord of a half-trained network: out of tune and full of noise at 0, its own at 1. */
  #chordAt(start, progress, strength) {
    const { noise, cents, gain, breath, attack, tail, melt } = TONE.training.step;
    const n = this.#count.step++;
    this.#leaveCourses(start, TONE.training.room.stop);
    this.#steps = this.#makeRoom(this.#steps, start, melt, 0, 3);
    const group = this.#group(this.#steps, start, mix(0.5, 1, strength));
    const wrong = (1 - progress) ** 1.3;
    this.#own.forEach((own, i) => {
      const ratio = progress >= (i + 1) / (this.#own.length + 1) ? own : noise[i];
      this.#tone(group, ratio * 2 ** ((cents * wrong * (2 * hash(n, 141 + i) - 1)) / 1200), {
        start, attack, gain: gain * Math.min(1.2, ratio ** -TONE.chord.tilt), tail,
        destination: [group.out, group.left, group.right][i % 3],
      });
    });
    if (wrong < 0.02) return;
    this.#breathe(group, {
      start, top: start + attack, tail: 0.5 * tail,
      from: breath.low, to: breath.high, gain: breath.gain * wrong, pan: 0, seed: n + 150,
    });
  }

  /** Clusters part: one note becomes two that draw away from each other. */
  #part(start, length, strength) {
    const { parts, gain, pan, tail } = TONE.training.order;
    this.#leaveCourses(start, TONE.training.room.stop);
    this.#tunes = this.#makeRoom(this.#tunes, start, 0.8, 0.5, 3);
    const group = this.#group(this.#tunes, start, mix(0.5, 1, strength));
    const clock = { from: 0, when: (seconds) => start + seconds };
    for (const [one, ...two] of parts) {
      two.forEach((ratio, i) => {
        this.#line(group, clock, this.#bow, {
          pitch: ease([0.25 * length, 0.85 * length], one * (i ? 1.0015 : 0.9985), ratio, true),
          level: [[0, 0], [0.35 * length, 0.6 * gain], ...fall(0.85 * length, gain, tail)],
          pan: ease([0.2 * length, 0.9 * length], 0, i ? pan : -pan),
        });
      });
    }
  }

  /** Trained: the network's own chord, on firm ground. */
  #settleTraining(start, strength) {
    const { gain, glass, tail } = TONE.training.end;
    this.#leaveCourses(start, TONE.training.room.stop);
    this.#steps = this.#makeRoom(this.#steps, start, 0.8, 0, Infinity);
    this.#tunes = this.#makeRoom(this.#tunes, start, 0.8, 0, Infinity);
    const group = this.#group(this.#tunes, start, mix(0.6, 1, strength));
    this.#strings(group, [[1 / 4, 0.7], [1 / 2, 1], [3 / 4, 0.6], [3 / 2, 0.35]], {
      start, turn: start + 0.2, full: start + 1.2, tail, gain, dark: 160, bright: 850,
    });
    this.#arpeggio(group, this.#own, { start: start + 0.1, step: 0.11, attack: 0.2, tail, gain: glass });
  }

  // The parts of a move

  #touchBoard(group, nodes, before, start) {
    let square = -1;
    for (let sq = 0; sq < 64; sq++) {
      const change = nodes[sq] - before[sq];
      if (change > 0) {
        square = sq;
        break;
      }
      // In a capture only the square left behind changes.
      if (change < 0) square = sq;
    }
    if (square < 0) return;
    const { gain, notes, pan } = TONE.touch;
    const place = this.#panner(pan * (((square >> 3) / 7) * 2 - 1));
    place.connect(group.out);
    this.#sample(group, this.#touch, start, notes[square & 7], gain, place);
  }

  /** A grain for each star that changed, on its own half and always at its own pitch. */
  #shimmer(group, { nodes, before, id, shape, way, when, calm, level }) {
    const { hidden, deep } = shape;
    const { stars, products, ring2, spread, dark, octaves } = TONE.grain;
    const { change, order } = changes(nodes, before, id.star, 2 * hidden);
    if (!order.length) return;
    let white = 0;
    let black = 0;
    for (let i = 0; i < hidden; i++) {
      white += change[i];
      black += change[hidden + i];
    }
    const total = white + black;
    const density = order.length / (2 * hidden);
    const amount = total / order.length;
    const energy = clamp(1.8 * Math.sqrt(total / (2 * hidden)));

    const sparks = [];
    const seconds = (phase) => (phase / FRONT) * way;
    const add = (list, most, phase, key, low, side) => {
      const n = Math.min(list.order.length, Math.ceil(most));
      for (let k = 0; k < n; k++) {
        const i = list.order[k];
        const own = key(i);
        sparks.push({
          at: seconds(phase - PHASE.star + spread * hash(i, 2)),
          note: low + 0.55 * hash(own, 1) + 0.2 * list.change[i],
          pan: side(i) * mix(0.25, 0.95, hash(own, 3)),
          gain: (0.35 + 0.65 * list.change[i]) / Math.sqrt(n),
        });
      }
    };
    const most = mix(stars[0], stars[1], calm) * (0.25 + 0.75 * Math.sqrt(density));
    add({ change, order }, most, PHASE.star, (i) => i % hidden, 0.1, (i) => (i < hidden ? -1 : 1));
    if (deep) {
      const half = hidden / 2;
      const pairs = changes(nodes, before, id.product, hidden);
      add(pairs, products * (0.4 + 0.6 * calm), PHASE.product, (i) => i % half, 0, (i) => (i < half ? -0.5 : 0.5));
      add(changes(nodes, before, id.ring2, 32), ring2, PHASE.ring2, (i) => i, 0.25, (i) => (i & 1 ? 0.4 : -0.4));
    }
    this.#cloud(group, sparks, when(PHASE.star), dark * 2 ** (octaves * clamp(0.5 * energy + amount)), level);

    if (calm < 0.25) return;
    const { gain, low, high } = TONE.breath;
    this.#breathe(group, {
      start: when(PHASE.star * 0.6),
      top: when(PHASE.product),
      tail: 0.2 * way,
      from: low,
      to: high + TONE.breath.energy * energy,
      gain: gain * mix(0.3, 1, energy) * calm * level,
      pan: (0.6 * (black - white)) / total,
      seed: order[0] + order.length,
    });
  }

  /** Ring 1 as a chord: the value of a neuron is its loudness, a change its attack. */
  #chord(group, { now: [now, before], way, when, calm }) {
    const { notes, gain, voices, tilt, tail, spread } = TONE.chord;
    const change = (i) => Math.min(1, Math.abs(now[i] - before[i]));
    const weight = (i) => now[i] + 0.4 * change(i);
    const heard = notes
      .map((_, i) => i)
      .filter((i) => now[i] > 0.02)
      .sort((a, b) => weight(b) - weight(a) || a - b);
    const chosen = heard.slice(0, Math.round(mix(voices[0], voices[1], calm)));
    const { own } = TONE.training.step;
    if (heard.length >= own.length) {
      this.#own = heard.slice(0, own.length).map((i) => notes[i]).sort((a, b) => a - b);
    }
    const loudness = (i) => now[i] ** 1.3 * Math.min(1.2, notes[i] ** -tilt) * (0.6 + 0.4 * change(i));
    const power = chosen.reduce((sum, i) => sum + loudness(i) ** 2, 0);
    for (const i of chosen) {
      const side = ringSide(i);
      this.#tone(group, notes[i] * (1 + 0.003 * (hash(i, 5) - 0.5)), {
        start: when(PHASE.ring1 + (spread * i) / 16),
        attack: Math.max(0.015, way * mix(0.16, 0.05, change(i))),
        gain: (gain * loudness(i)) / Math.sqrt(Math.max(1, power)),
        tail: tail * notes[i] ** -0.2 * mix(TONE.pace.tail, 1, calm),
        destination: side > 0.35 ? group.left : side < -0.35 ? group.right : group.out,
      });
    }
  }

  /**
   * Strings lean on the neighbouring notes and settle as the score arrives:
   * wide and major for White, close and minor for Black, a bare fifth between.
   */
  #score(group, { score, change, way, when, calm }) {
    const { gain, dark, octaves, tail } = TONE.strings;
    const open = (score + 1) / 2;
    const third = 0.4 * smoothstep(0.04, 0.6, Math.abs(score));
    this.#strings(group, [
      [1 / 2, 1, 9 / 16],
      [3 / 4, 0.75 * (1 - open)],
      [3 / 2, 0.55 * open],
      score > 0 ? [5 / 2, third, 8 / 3] : [6 / 5, third, 4 / 3],
    ], {
      start: when(PHASE.ring1),
      turn: when(PHASE.score),
      full: when(PHASE.score + 0.14),
      tail: tail * mix(TONE.pace.tail, 1, calm),
      gain: gain * (0.65 + 0.35 * clamp(4 * change)),
      dark: 0.6 * dark,
      bright: dark * 2 ** (octaves * open),
    });
    if (calm < 0.25) return;
    const { score: bells, scoreGain } = TONE.touch;
    const bell = bells[Math.min(bells.length - 1, Math.floor(open * bells.length))];
    this.#sample(group, this.#touch, when(PHASE.score + 0.05), bell, scoreGain * calm, group.out);
  }

  /** Mate: the whole chord, rising out of the strings, with a long tail. */
  #resolution(group, score, start, full) {
    const { gain, glass, bright, tail, stagger } = TONE.mate;
    const chord = score >= 0 ? TONE.mate.white : TONE.mate.black;
    this.#strings(group, chord.strings.map((ratio) => [ratio, Math.min(1, 0.6 * ratio ** -0.5)]), {
      start, turn: mix(start, full, 0.4), full, tail, gain, dark: 180, bright: score >= 0 ? bright : 0.6 * bright,
    });
    this.#arpeggio(group, chord.glass, { start: full, step: stagger, attack: 0.09, tail, gain: glass });
  }

  /** Check: a pale fifth a semitone above the root, held until the next move. */
  #holdTension(start, attack) {
    const { notes, gain, hold, tail } = TONE.tension;
    const group = this.#group([], start, 1);
    const level = this.#gain(0);
    // No ramps here: the release cancels what is ahead, and must not jump.
    level.gain.setTargetAtTime(gain, start, Math.max(0.03, attack));
    level.gain.setTargetAtTime(0, start + hold, tail);
    level.connect(group.out);
    const tones = notes.map((ratio) => {
      const source = this.#oscillator(this.#glass, TONE.root * ratio);
      source.connect(level);
      this.#play(group, source, start, start + hold + SILENT * tail);
      return source;
    });
    this.#tension = { level, tones, end: group.end };
  }

  #releaseTension(time, fade) {
    const held = this.#tension;
    this.#tension = null;
    if (!held || held.end <= time) return;
    const tau = Math.max(0.05, fade);
    held.level.gain.cancelScheduledValues(time);
    held.level.gain.setTargetAtTime(0, time, tau);
    held.tones.forEach((source, i) => {
      source.frequency.setTargetAtTime(TONE.root * TONE.tension.resolved[i], time, 0.4 * tau);
      source.stop(Math.min(held.end, time + SILENT * tau));
    });
  }

  #beginBed(start) {
    const { partials, swell, pan, cutoff, drift, air, airNote, airPeriod } = TONE.bed;
    const { context } = this;
    /** A very slow wave added to a parameter. */
    const sway = (param, depth, period) => {
      const slow = context.createOscillator();
      slow.frequency.value = 1 / period;
      chain(slow, this.#gain(depth)).connect(param);
      slow.start(start);
    };
    this.#room = this.#filter('lowpass', cutoff, 0.5);
    this.#room.connect(this.#bedDuck);
    sway(this.#room.frequency, drift, 41);

    const sides = [this.#panner(-pan), this.#panner(pan)];
    for (const side of sides) side.connect(this.#room);
    partials.forEach(([ratio, offset, gain, period], i) => {
      const source = this.#oscillator(this.#string, TONE.root * ratio + offset);
      const level = this.#gain(gain);
      sway(level.gain, (i & 1 ? -swell : swell) * gain, period);
      chain(source, level, sides[i & 1]);
      source.start(start);
    });

    const wind = context.createBufferSource();
    wind.buffer = this.#air;
    wind.loop = true;
    const band = this.#filter('bandpass', airNote, 0.7);
    const level = this.#gain(air);
    sway(band.frequency, 0.4 * airNote, 23);
    sway(level.gain, 0.7 * air, airPeriod);
    chain(wind, band, level, this.#bedDuck);
    wind.start(start);
  }
}

const PLAY = {
  bed: (sound, { time, level, seconds }) => sound.bed(time, level, seconds),
  signal: (sound, event) => sound.signal(event),
  opening: (sound, { time, fromSeconds, pieces, threads }) => sound.opening(time, fromSeconds, { pieces, threads }),
  openingEnd: (sound, { time }) => sound.openingEnd(time),
  morph: (sound, { time, seconds, fromHidden, toHidden, deep }) =>
    sound.morph(time, seconds, fromHidden, toHidden, deep),
  search: (sound, event) => sound.search(event),
  training: (sound, event) => sound.training(event),
  end: (sound, { time }) => sound.end(time),
  mute: (sound, { time, on }) => sound.mute(on, time),
};

/**
 * Renders [{ type, time, ...arguments of that method }] to a stereo AudioBuffer.
 * Those of the scenes are called 'search.fold', 'training.step' and so on.
 */
export async function renderSoundtrack(events, seconds, sampleRate = 48000) {
  const context = new OfflineAudioContext(2, Math.ceil(seconds * sampleRate), sampleRate);
  const sound = new Sound(context);
  sound.output.connect(context.destination);
  for (const event of [...events].sort((a, b) => a.time - b.time)) {
    const [name, type] = event.type.split('.');
    if (!Object.hasOwn(PLAY, name)) throw new Error(`Unknown sound event: ${event.type}`);
    PLAY[name](sound, { ...event, type });
  }
  return context.startRendering();
}

/** A WAV file, 24-bit PCM. */
export function toWav(audioBuffer) {
  const { numberOfChannels, length, sampleRate } = audioBuffer;
  const frame = 3 * numberOfChannels;
  const size = length * frame;
  const file = new ArrayBuffer(44 + size + (size & 1));
  const view = new DataView(file);
  const text = (at, word) => {
    for (let i = 0; i < word.length; i++) view.setUint8(at + i, word.charCodeAt(i));
  };
  text(0, 'RIFF');
  view.setUint32(4, file.byteLength - 8, true);
  text(8, 'WAVEfmt ');
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, numberOfChannels, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * frame, true);
  view.setUint16(32, frame, true);
  view.setUint16(34, 24, true);
  text(36, 'data');
  view.setUint32(40, size, true);

  const bytes = new Uint8Array(file, 44);
  for (let channel = 0; channel < numberOfChannels; channel++) {
    const data = audioBuffer.getChannelData(channel);
    for (let i = 0, at = 3 * channel; i < length; i++, at += frame) {
      const value = Math.round(clamp(data[i], -1, 1) * 0x7fffff);
      bytes[at] = value;
      bytes[at + 1] = value >> 8;
      bytes[at + 2] = value >> 16;
    }
  }
  return file;
}
