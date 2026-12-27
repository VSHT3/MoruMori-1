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
      [3 / 4, 0.05, 0.042, 53],
      [1, -0.09, 0.022, 31],
      [3 / 2, 0.11, 0.015, 43],
      [9 / 4, 0.08, 0.0085, 61],
      [3, -0.07, 0.004, 71],
    ],
    swell: 0.6,
    pan: 0.35,
    cutoff: 330,
    drift: 90,
    thin: { below: 130, by: -6 }, // dB: the lowest notes make room for the sub
    lean: 0.45, // octaves the room opens or closes with the score
    air: 0.023,
    airNote: 430,
    airPeriod: 17,
    reverb: 0.3,
    duck: 0.7,
  },

  end: { gain: 0.12, glass: 0.05 },

  // The lowest voice, felt rather than heard: rare, in the middle, one at a time, and while it sounds nothing
  // else goes below `clear` Hz. Its overtones are for loudspeakers that cannot play it. 3/8 is 55 Hz, 1/4 is 37.
  sub: {
    wave: [1, 0.3, 0.2, 0.11, 0.05],
    clear: 90, floor: 28, open: 0.25, over: 0.03,
    king: { ratio: 3 / 8, gain: 0.2, attack: 0.007, tail: 0.3 },
    pieces: { gain: 0.09, apart: [0.6, 2.4] }, // seconds since the piece before: from no sub to all of it
    name: { ratio: 1 / 4, gain: 0.19, attack: 0.12, tail: 1.3 },
    move: { ratio: 3 / 8, gain: 0.24, attack: 0.007, tail: 0.32 },
    home: { ratio: 3 / 8, gain: 0.12, attack: 0.008, tail: 0.24 },
    stand: { ratio: 1 / 4, gain: 0.2, attack: 0.015, tail: 1.3 },
    turn: { ratio: 3 / 8, gain: 0.1, attack: 0.35, tail: 0.9 },
    dive: { from: 1 / 2, to: 1 / 4, gain: 0.21, bend: 2.2, tail: 0.4 },
    sun: { ratio: 1 / 4, gain: 0.24, attack: 0.012, tail: 1.9 },
    morph: { ratio: 3 / 8, gain: [0.05, 0.11], attack: 0.008, tail: 0.2 },
  },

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

    // Single points of the tree, `near` ones louder. The little network opens out of one note and folds back into it.
    unfold: {
      note: 3, notes: [3 / 2, 2, 9 / 4, 9 / 2, 6], gain: 0.026, open: 0.45, wide: 0.45,
      air: 0.022, low: 500, high: 1900,
    },
    // Its value, from good for Black to good for White: a touch that opens into a tone, with the third of its side.
    value: {
      notes: [3 / 2, 2, 9 / 4, 3, 4], thirds: [12 / 5, 5 / 2], felt: 0.06, rate: 3 / 2,
      tone: 0.045, third: 0.024, attack: 0.09, tail: 1.3, far: 0.35,
    },
    back: { seconds: 1.6, from: 3, to: 3 / 2, gain: 0.022, air: 0.03, high: 2000, low: 380, home: 1, rest: 0.026, tail: 0.7 },
    // Thousands of points: a chord of glass that breathes with them, and few drops: seconds between two at rest
    // and in the fullest moment.
    shimmer: {
      seconds: 20, every: 0.6, attack: 2.5, tail: 0.8, stop: 0.15,
      notes: [1, 3 / 2, 9 / 4, 3, 9 / 2, 6, 8, 9, 12, 16], gain: 0.036, tilt: 0.35, pan: 0.95,
      quiet: 0.3, sway: 0.5, periods: [3.5, 8],
      air: 0.028, low: 1500, high: 3200, drops: [3.6, 1.3], drop: 0.03, cuts: 1.8, cut: 0.024, iteration: 0.55,
    },
    // Along the best line: one long line over a quiet chord, both opening with the speed, and the orbs that pass.
    // `out` is the last part of the way, in which it thins out; in the last `rest` seconds no orb is heard.
    flight: {
      seconds: 35, every: 0.5, attack: 3, out: 0.13, rest: 1.1, tail: 0.4,
      hush: { to: 0.02, fade: 0.35, longest: 6, back: 1.2 }, // the bed, until the best move lands
      line: { notes: [3 / 2, 2, 9 / 4, 3, 4], gain: 0.032, hold: 3.5, glide: 1.1, detune: 0.0016, pan: 0.5 },
      chord: { notes: [3 / 4, 1, 3 / 2, 9 / 4], gain: 0.028, tilt: 0.4, dark: 420, octaves: 1.5, quiet: 0.5, pan: 0.8 },
      light: { notes: [6, 9, 12], gain: 0.008, air: 0.014, low: 900, high: 2600 },
      orb: { white: [3, 4, 9 / 2, 6], black: [3 / 2, 2, 9 / 4, 3], gain: 0.04, attack: 0.1, tail: 1, passes: 0.9, closest: 0.8 },
    },
    // Threads grow out of the pieces, as in the opening, but from afar.
    threads: { count: 7, power: 0.8, each: 1, gain: 0.014, bell: 0.012, tail: 0.35, damp: 0.07, pan: 0.6 },
    twin: { notes: [6, 9 / 2, 8], gain: 0.013, after: 0.3, attack: 0.05, tail: 0.7, closest: 2.5, calm: 2.5 },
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
    // The pieces go home as board.js lets them: each takes `way` seconds, or `part` of the whole if that is less.
    home: { seconds: 2.8, pieces: 32, way: 1.1, part: 0.45, gain: 0.06, crowded: 0.35, pan: 0.35 },
    // `far` and `near` are gains; `low` is the same touch an octave deeper, which only the near ones have.
    // From `large` on (a strength) the touch opens into a pure `tone`, and the pieces around it ring along,
    // the nearest first and the farthest `reach` seconds later.
    move: {
      notes: [1, 3 / 4], far: 0.05, near: 0.17, low: 0.2, glass: 0.012, pan: 0.5, large: 0.5,
      tone: { note: 2, gain: 0.07, attack: 0.3, tail: 0.75 },
      ring: { notes: [4, 9 / 2, 6, 8, 9, 12], count: 7, first: 0.09, reach: 0.5, gain: 0.011, attack: 0.03, tail: 0.32 },
    },
    // Before a large sound nearly everything is taken away, echo included.
    vacuum: { seconds: 0.25, left: 0.01, close: 0.02, open: 0.0015 },
    answer: { note: 3 / 2, gain: 0.1, glass: 3, tone: 0.016, tail: 1, x: 0.4 },
    // Small felt touches: `pitch` 0..1 goes through these notes.
    felts: { notes: [1 / 2, 3 / 4, 1, 3 / 2, 2, 9 / 4, 3, 4, 9 / 2, 6], decay: 0.11 },
    // `close` is the last part of the way, in which the tones and the grains die away.
    patter: {
      seconds: 11, bank: 'felts', close: [0.25, 0.18],
      notes: [[1 / 2, 1 / 2], [3 / 4, 3 / 4], [1, 1], [3 / 2, 3 / 2], [2, 2], [3, 3]],
      tone: [0, 0.03], enter: [0.3, 0.6], attack: 2, bend: 1.5, tail: 0.08,
      rate: [1.2, 120], grain: [0.12, 0.022], pitch: [0.15, 0.7], stray: 0.45, cutoff: 3000,
      air: [220, 700], breath: [0, 0.03], wide: [0.35, 1],
    },
    // The tones lean on the neighbours of the chord that `stand` brings.
    loose: {
      seconds: 7.2, bank: 'locks', close: [0.03, 0],
      notes: [[1 / 2, 9 / 16], [1, 9 / 8], [2, 9 / 4], [3, 10 / 3]],
      tone: [0, 0.025], enter: [0.4, 0.7], attack: 1.5, bend: 2, tail: 0.05,
      rate: [1, 130], grain: [0.13, 0.08], pitch: [0.2, 0.75], stray: 0.4, cutoff: 7000,
      air: [260, 900], breath: [0, 0.04], wide: [0.5, 1],
    },
    stand: {
      seconds: 5,
      strings: [[1 / 4, 1], [1 / 2, 1], [3 / 4, 0.7], [1, 0.4], [3 / 2, 0.5]],
      glass: [1, 3 / 2, 2, 3, 4, 9 / 2, 6],
      gain: 0.2, bells: 0.06, impact: 0.22, latch: 0.12, bright: 1100, tail: 2.8,
      hold: 0.48, fade: 0.08, // parts of the whole: until it is damped, and the time constant of that
      // The field rings along, from the middle outwards; times are parts of the whole here too.
      ring: { notes: [4, 6, 9 / 2, 8, 9, 6, 12, 9, 16, 12, 18], from: 0.25, to: 0.58, gain: 0.022, attack: 0.05, tail: 0.055 },
    },
    // Live, the birth is made in small parts with so many seconds between them, if it is at least `early` away.
    slices: { apart: 0.03, early: 1 },
    // The birth of the network: one piece of music over the timetable of forge.js, not a report of it. A chord
    // that grows by one of the `voices` after the other and breathes with the activity; above it a few chosen
    // events with room between them. No third before the sun, and no bass but at the turning points.
    forge: {
      voices: [2, 3, 3 / 2, 1, 9 / 4, 3 / 4, 4, 9 / 2, 6],
      // `quiet` is what is left of the chord without any activity; each voice also has a slow swell of its own.
      pad: {
        every: 0.75, gain: 0.042, attack: 3.5, tilt: 0.45, quiet: 0.45, sway: 0.25, periods: [9, 17], detune: 0.0018,
        pan: 0.75, dark: 350, octaves: 2.2,
      },
      // Seconds between two events: with no activity and with the most. What matters more is chosen first.
      room: [1.7, 0.36],
      smooth: 1.3, // seconds over which activity is taken together where forge.js does not tell it
      // A touch, then a tone that opens out of it.
      hit: { strong: 0.4, felt: 0.055, rate: 3 / 2, tone: 0.036, attack: 0.09, tail: 1.1, first: 1.5, snap: 1.6 },
      // Round and soft, in the middle register; the melody goes by small steps through the notes.
      drop: { notes: [1, 3 / 2, 2, 9 / 4, 3, 4], attack: 0.014, decay: 0.5, gain: 0.05, small: 0.5, pan: 0.7 },
      // Light above each event: a thin overtone, and for one in `every` clear glass; hits and glass with a trace of air.
      glint: { from: 6, tone: 0.016, attack: 0.03, tail: 0.9, every: 3, glass: 0.06, air: 0.045, low: 1900, high: 3400 },
      // High harmonics of the chord and air, only from the activity `above` on.
      light: {
        notes: [6, 8, 9, 12, 16, 18, 24], gain: 0.02, periods: [7, 13], above: [0.36, 0.8], pan: 0.95,
        air: 0.027, low: 2200, high: 3600,
      },
      hall: { above: 1300, gain: 1.6 }, // more of the highs into the echo
      // Each reformation is one gesture: the strings lean on the neighbours of their notes, open, and settle.
      gesture: {
        part: 0.6, most: 7, top: 0.62,
        notes: [[3 / 4, 5 / 6], [1, 9 / 8], [3 / 2, 5 / 3], [2, 9 / 4], [3, 10 / 3]], voices: 4,
        gain: [0.026, 0.032], dark: 260, bright: [800, 1200], tail: 1.7,
      },
      settle: { notes: [3 / 4, 1, 3 / 2], gain: [0.035, 0.045], attack: 0.3, tail: 1.3 },
      murmur: { notes: [3 / 4, 1, 3 / 2], gain: 0.02, every: 0.45, depth: 0.25, attack: 1.2, tail: 1, gap: 1.6, least: 4 },
      // The rings turn: one tone that circles, fills up note by note and settles, with a few blooms in it.
      rings: {
        notes: [3 / 2, 2, 3], gain: 0.026, turns: 1.5, wide: 0.85, attack: 1, tail: 0.6,
        blooms: [3, 9 / 2, 4, 6], bloom: 0.022, swell: 0.4, fade: 0.8,
      },
      mirror: { note: 3 / 2, images: [9 / 8, 2], gain: 0.028, pan: 0.85, tail: 1.2 },
      thread: { from: 1, to: 3 / 2, gain: 0.026, answer: [3 / 2, 2] },
      sun: {
        vacuum: 0.55, quiet: 1.2,
        strings: [[1 / 4, 1], [1 / 2, 1], [3 / 4, 0.7], [3 / 2, 0.5]], third: [5 / 2, 6 / 5], thirdGain: 0.3,
        glass: [1, 3 / 2, 2, 3, 9 / 2, 6],
        gain: 0.24, bells: 0.09, impact: 0.2, bright: 1500, tail: 2.8, room: 1.4,
        back: { from: 0.1, to: 1.5, notes: [6, 3 / 2], gain: 0.02, tail: 0.5 }, // the light runs back, from the right
      },
    },
    // High above the whole field: the chord stands still, only its voices go round, one behind the other.
    above: {
      seconds: 6, notes: [3 / 4, 1, 3 / 2, 2, 9 / 4, 3, 4], gain: 0.034, tilt: 0.45, attack: 2.4, tail: 2.6,
      period: 15, wide: 0.95, behind: 0.3, // how much quieter a voice is at the far side of its round
      dark: 380, bright: 950, over: 1.2, drop: 0.03, high: 3,
    },
    // The end of the second film: the galaxy from above, its great chord, and how it narrows to one tone, that of
    // the point with which the film began; the name; and everything goes, that tone last.
    name: {
      over: 1.2, every: 0.4, attack: 2.4, period: 15, faster: 2.2, wide: 0.95, tilt: 0.45,
      notes: [3 / 4, 1, 3 / 2, 2, 9 / 4, 3, 4], gain: 0.034, great: 2.1, dark: 380, bright: 950, full: 1900,
      point: 4, light: 0.034, breath: 0.25, drop: 0.03, high: 3,
      letters: { notes: [3 / 2, 2, 9 / 4, 3, 4, 9 / 2, 6], gain: 0.03, attack: 0.5, tail: 1.3 },
      stands: {
        strings: [[1 / 2, 0.8], [3 / 4, 1], [1, 0.7], [3 / 2, 0.5], [5 / 2, 0.25]], glass: [2, 3, 5, 6],
        gain: 0.13, bells: 0.045, bright: 850, tail: 2.3,
      },
      leaves: { count: 16, gain: 0.02, pitch: [0.85, 0.3], cutoff: 4200, bed: 0.9 },
    },
    // Down into its middle: every voice sinks from its place at the side to the centre, past the neighbour of
    // its last note, and grows; it ends where a morph() begins.
    dive: {
      seconds: 6, over: 1.4, tail: 0.5,
      notes: [
        [3 / 2, 5 / 6, 3 / 4], [2, 9 / 8, 1], [3, 5 / 3, 3 / 2], [4, 9 / 4, 2], [9 / 2, 5 / 2, 9 / 4],
      ],
      gain: 0.075, tilt: 0.35, far: 0.22, bend: 1.7, lean: 0.7, dark: 320, bright: 1250, wide: 1,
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
  // Six channels. Every sound keeps its place in the stereo mix; a part of it is taken from the front and
  // given to the rear or the centre, so that a normal downmix is the stereo mix again. `rear` 0..1 is that part.
  around: {
    echo: { near: 0.1, far: 0.85, from: 0.1, to: 0.7 }, // early and late echo, and the seconds between
    room: 0.5,
    // How much of the sub's lowest tone the front gives up, and what the LFE gets (played 10 dB louder).
    lfe: { less: 0.15, gain: 0.25 },
    rear: {
      opening: 0.22, game: 0.32, change: 0.2, end: 0.3, shimmer: 0.5, breath: 0.5, best: 0.3, twin: 0.3, chord: 0.35,
      light: 0.55, ring: 0.35, field: 0.6, pad: 0.3, gesture: 0.25, murmur: 0.4, drop: 0.45, sun: 0.35, course: 0.3,
    },
    fold: 0.45, circle: 0.85, orb: { to: 0.85, seconds: 1.5 }, points: 0.8, dive: [0.25, 0.75, 0.35],
    centre: { king: 0.5, move: 0.5, tone: 0.3, value: 0.3, sun: 0.5 },
  },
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

/** For each note a small, short touch of felt. */
const makeFelts = (rate, { notes, decay }) =>
  notes.map((ratio, i) => {
    const long = decay * ratio ** -0.3;
    const out = new Float32Array(Math.ceil(6 * Math.max(long, 0.02) * rate));
    addMode(out, rate, TONE.root * ratio, 1, long, 0.005);
    addMode(out, rate, TONE.root * ratio * 0.5, 0.3, long, 0.007);
    addMode(out, rate, TONE.root * ratio * 2.002, 0.22, 0.6 * long, 0.004);
    const felt = makeFelt(rate, 0x6a3 + i);
    for (let k = 0; k < Math.min(felt.length, out.length); k++) out[k] += 0.35 * felt[k];
    return finish(out, rate);
  });

/** For each note a round, soft drop. */
const makeDrops = (rate, { notes, attack, decay }) =>
  notes.map((ratio) => {
    const long = decay * ratio ** -0.35;
    const out = new Float32Array(Math.ceil(6 * long * rate));
    addMode(out, rate, TONE.root * ratio, 1, long, attack);
    addMode(out, rate, TONE.root * ratio * 2, 0.1, 0.4 * long, attack);
    addMode(out, rate, TONE.root * ratio * 1.03, 0.12, 0.045, attack);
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

/** The highest point of a wave of these sines: what the browser scales it down by. */
function peakOf(partials) {
  let peak = 0;
  for (let i = 0; i < 4096; i++) {
    peak = Math.max(peak, Math.abs(partials.reduce((sum, x, k) => sum + x * Math.sin((2 * Math.PI * (k + 1) * i) / 4096), 0)));
  }
  return peak;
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

// What takes its time in the scene Training and can be broken off.
const COURSES = new Set(['dark', 'home', 'patter', 'loose', 'stand', 'forge', 'rise', 'today', 'fall', 'above', 'dive', 'name']);

export class Sound {
  #live;
  #string;
  #glass;
  #bow;
  #deep;
  #grains;
  #ticks;
  #clicks;
  #touch;
  #felt;
  #impact;
  #air;
  #master;
  #floor; // what is not the sub, without its lowest notes while that sounds
  #subs = []; // { group, start, clear }
  #isAround = false; // six channels
  #space; // everything, echo included, on its way to the limiter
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
  #shimmers = []; // the thousands of points of the scene Search, and the flight after them
  #courses = []; // the long movements of the scene Training
  #making = null; // the rest of a course that is still being made: { parts, timer }
  #hushed = false; // the bed is held back by them
  #plucks = null;
  #cuts = null;
  #felts = null;
  #drops = null;
  #sparks = null;
  #lately = {}; // when a sound of each kind was last heard
  #count = { twin: 0, move: 0, try: 0, cut: 0, spark: 0, iteration: 0, best: 0, step: 0 };
  #bestNotes = TONE.search.best.pairs[1]; // the notes of the best line
  #own = TONE.training.step.own;
  #tension = null;
  #lastMove = -Infinity;

  /**
   * Live, create it (or resume the context) in a click: browsers keep a context
   * silent until then. In a context with six channels it plays in 5.1 (L R C LFE
   * Ls Rs), else in stereo.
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
    this.#deep = wave(TONE.sub.wave);
    this.#grains = makeGrains(rate);
    this.#ticks = makeTicks(rate, TONE.morph.tick, 24, 0x6d1);
    this.#clicks = makeTicks(rate, TONE.morph.click, 16, 0x4e3);
    this.#touch = this.#buffer(makeTouch(rate));
    this.#felt = this.#buffer(makeFeltTouch(rate));
    this.#impact = this.#buffer(makeImpact(rate));
    this.#air = this.#buffer(makeAir(rate));

    this.#isAround = context.destination.channelCount >= 6;
    const gain = (value) => this.#gain(value);
    this.#master = gain(TONE.master);
    this.#floor = this.#filter('highpass', TONE.sub.floor, 0.7);
    this.output = gain(1);
    this.#space = gain(1);
    chain(this.#master, this.#floor, this.#space);
    this.#voices = gain(1);
    this.#close = gain(1);
    if (this.#isAround) {
      for (const node of [this.#voices, this.#close, this.#master, this.#floor]) this.#discrete(node, 5);
      this.#discrete(this.#space, 6);
      this.#limitAround();
    } else chain(this.#space, this.#limiter(), this.#softener(), this.output);

    const echoes = [makeEcho(rate, 0x1d3b), makeEcho(rate, 0x7c95)];
    this.#echo = gain(1);
    chain(this.#echo, this.#convolver(echoes), gain(TONE.reverb.wet), this.#master);
    if (this.#isAround) {
      const { near, far, from, to } = TONE.around.echo;
      const behind = echoes.map((echo) => echo.map((x, i) => Math.SQRT2 * mix(near, far, smoothstep(from, to, i / rate)) * x));
      const wet = gain(TONE.reverb.wet);
      chain(this.#echo, this.#convolver(behind), wet);
      this.#toRear(wet, this.#master);
    }

    this.#voices.connect(this.#master);
    this.#pair(this.#voices).connect(this.#echo);
    this.#close.connect(this.#master);
    chain(this.#pair(this.#close), gain(TONE.morph.echo), this.#echo);

    this.#bedDuck = gain(1);
    this.#bedLevel = gain(0);
    this.#bedGate = gain(1);
    const thinner = this.#filter('lowshelf', TONE.bed.thin.below, 0);
    thinner.gain.value = TONE.bed.thin.by;
    chain(this.#bedDuck, thinner, this.#bedLevel, this.#bedGate, this.#master);
    chain(this.#bedGate, gain(TONE.bed.reverb), this.#echo);
    if (this.#isAround) {
      const behind = gain(Math.SQRT2 * TONE.around.room);
      this.#bedGate.connect(behind);
      this.#toRear(behind, this.#master);
    }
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
    this.#behind(group, group.in, TONE.around.rear.game);
    this.#releaseTension(when(PHASE.ring1), 0.3 * way);

    const duck = this.#bedDuck.gain;
    duck.cancelScheduledValues(start);
    duck.setTargetAtTime(TONE.bed.duck, start, 0.12);
    duck.setTargetAtTime(1, when(PHASE.score), 0.9);

    // While the network itself changes no piece has moved, and its ticks come first.
    const morph = this.#morphs.findLast(({ until }) => until !== undefined);
    const morphing = morph !== undefined && start < morph.until;
    const level = morphing ? TONE.morph.back : 1;
    if (!morphing) this.#touchBoard(group, nodes, before, start);
    if (capture) this.#sample(group, this.#impact, start + 0.01, 1, TONE.impact.gain, group.in);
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
   * stars of both wings; with 0 the opening ends with the last piece, and the
   * silence after it lasts until something else brings the bed back.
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

    this.#behind(open, open.in, TONE.around.rear.opening);
    this.#openBoard(open, close, clock);
    this.#openPieces(open, close, clock, pieces);
    if (threads === 0) {
      this.#hushed = true;
      return;
    }
    gate.setTargetAtTime(1, clock.when(OPENING.score), TONE.opening.score.room);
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
   * Without `bass` the click has no sub under it.
   */
  morph(time, seconds, fromHidden, toHidden, deep = true, bass = true) {
    const start = this.#at(time);
    const length = Math.max(0.1, seconds);
    const { widths, breath, latch } = TONE.morph;
    const size = clamp(Math.log2(toHidden / widths[0]) / Math.log2(widths[1] / widths[0]));
    this.#leaveCourses(start, TONE.training.room.melt);
    this.#morphs = this.#makeRoom(this.#morphs, start, TONE.pace.cut, 0, 1);
    const group = this.#group(this.#morphs, start, 1, this.#close);
    this.#behind(group, group.in, TONE.around.rear.change);
    group.until = start + length;

    this.#breathe(group, {
      start, top: start + 0.93 * breath.until * length, tail: 0.02 * length,
      from: breath.from, to: breath.to, gain: breath.gain, pan: 0, seed: 31,
    });

    this.#scatter(group, this.#locks(length, size, deep), start, 1, group.in);
    const home = this.#buffer(...makeLatch(this.context.sampleRate, size));
    this.#sample(group, home, start + length, 1, latch.gain, group.in);
    if (!bass) return;
    const { gain } = TONE.sub.morph;
    this.#sub(this.#morphs, start + length, { ...TONE.sub.morph, gain: mix(...gain, size) });
  }

  /**
   * The scene Search. `x` is the place, -1 left to 1 right, `strength` 0..1:
   *   fold       the network falls into one point within `seconds`; the tone stands at the end
   *   try        a line shoots out; strength: how far from the root
   *   cut        a branch is refuted; strength: how large it was
   *   iteration  the search runs outwards again, one deeper
   *   best       the best line changes; strength: from good for Black to good for White
   *   end        only that line is left
   *   open       a node opens into the network within `seconds`; with `hush` nothing at all is heard after that,
   *              until the best move lands
   * and for the values, `near` 0..1 being how large it is in the picture:
   *   unfold     at a new point the little network opens and folds up again within `seconds`
   *   value      the point keeps its value; strength as for best
   *   back       a value runs back from `x` to the root within `seconds`
   *   shimmer    thousands of new points, for `seconds`, from `fromSeconds` on; `levels` [{ time, level 0..1 }] or a
   *              function of the time says how many. Meanwhile no `try` is heard and few a `cut`; strength 0 ends it
   *   flight     along the best line, for `seconds`, from `fromSeconds` on; `orbs` [{ time, x, white }] are the positions
   *              that are passed, `levels` how fast it goes, told as for shimmer; strength 0 ends it
   *   twin       a line reaches a position met before, which is at `to`
   *   threads    threads grow out of the pieces within `seconds`, very soft; it can sound within an `open`
   *   land       the best move lands on the board; the only bass of the scene. Can be called `ahead` seconds before
   * Lines and cuts that come too fast are thinned out here.
   */
  search({
    type, time, x = 0, strength = ['try', 'cut', 'best', 'value'].includes(type) ? 0.5 : 1, seconds,
    near = 1, to = 0, levels, orbs, fromSeconds = 0, ahead = 0, hush = false,
  }) {
    const start = this.#at(time + ahead);
    if (ahead > 0) this.#empty(start);
    const at = clamp(x, -1, 1);
    const much = clamp(strength);
    const { fold, iteration } = TONE.search;
    if (type === 'threads') {
      this.#growThreads(start, Math.max(1.5, seconds ?? 3.3), much);
      return;
    }
    this.#leaveCourses(start, TONE.training.room.melt);
    if (type === 'fold' || type === 'open' || type === 'end') {
      this.#count.iteration = 0;
      this.#endShimmer(start, 0.4);
    }
    if (type === 'fold' || type === 'open') {
      const length = Math.max(0.2, seconds ?? fold.seconds);
      this.#fold(start, length, at, much, type === 'open');
      if (hush) this.#silence(start, start + length);
    } else if (type === 'try') this.#tryLine(start, at, much);
    else if (type === 'cut') this.#cutBranch(start, at, much);
    else if (type === 'iteration') this.#deepen(start, Math.max(0.2, seconds ?? iteration.seconds), at, much);
    else if (type === 'best') this.#changeBest(start, at, much);
    else if (type === 'end') this.#settleSearch(start, much);
    else if (type === 'unfold') this.#unfold(start, Math.max(0.3, seconds ?? 2), at, clamp(near));
    else if (type === 'value') this.#keepValue(start, at, much, clamp(near));
    else if (type === 'back') this.#runBack(start, Math.max(0.3, seconds ?? TONE.search.back.seconds), at, clamp(near));
    else if (type === 'shimmer') this.#shimmerOn(start, much, seconds, Math.max(0, fromSeconds), levels);
    else if (type === 'flight') this.#flyAlong(start, much, seconds, Math.max(0, fromSeconds), orbs, levels);
    else if (type === 'twin') this.#meetTwin(start, at, clamp(to, -1, 1));
    else if (type === 'land') {
      this.#endShimmer(start, 0.4);
      this.#unhush(start);
      this.#landNear(start, at, 1);
    }
    else throw new Error(`Unknown sound of the search: ${type}`);
  }

  /**
   * The scene Training. `strength` 0..1 is loudness throughout:
   *   dark    the network goes out star by star within `seconds`, and the bed with it
   *   spark   a position flies from `x` to the middle
   *   home    the pieces of the board go home within `seconds`, ever faster; `pieces` is how many
   *   move    a piece lands on the board; strength: how near it is, 1 fills the picture;
   *           `ring` [{ distance, x }] are the pieces around it, which answer a large one
   *   answer  the first move on the board beside it lands
   *   patter  ever more boards within `seconds`; `touches` [{ at, x, strength }] are the first moves that land
   *   loose   the boards, now points, fly to their places within `seconds`; `arrivals` [{ at, x }] are the first
   *   stand   all of them have arrived and stand still; silence after `seconds`
   *   forge   the birth of the network, all of it, sun included, to `moments`, in seconds from its beginning:
   *           hits [{ time, star, strong 0..1, x }], latches [{ time }] (a figure stands), locks [{ time, x, ring }],
   *           turns [{ time, size 0..1, x }], weaves [{ time }], mirror { from, to }, thread { from, snap }, sun, and
   *           activity, a function of the time or a list [{ time, level }], 0..1. Few of the events are heard; whatever
   *           is missing does no harm. `score` below 0 makes the last chord minor. In place of star, step, order, end
   *   rise    one game becomes all of them within `seconds`; silence after it
   *   star    the first star lights; the bed slowly returns
   *   step    a snapshot, at `progress` 0 (noise) to 1 (the network's own chord, from its last signal())
   *   order   clusters part within `seconds`
   *   end     the last snapshot stands
   *   today   as `rise`, faster and from more to far more
   *   fall    all of it falls into the middle within `seconds`; a morph() goes on from there
   *   above   the view from high above, for `seconds`, slowly turning; `arrivals` [{ at, x }] are heard as soft drops
   *   dive    from there down into the middle within `seconds`; a morph() goes on from there
   *   name    the end of the second film, from the view above on, to `moments`, in seconds from its beginning:
   *           arrivals [{ at, x }], great [from, to] (the whole galaxy stands), narrow [from, to] (into one light),
   *           letters [{ at, x }], stands, leaves [from, to] (star by star) and light [from, to] (the very last).
   *           Everything ends with it, the bed too
   * dark, patter, loose, forge, rise, today, fall, above, dive and name can begin `fromSeconds` into their
   * course; any of them, home or stand with `strength` 0 breaks off whichever is
   * running. `at` is in seconds from the beginning of the course.
   *
   * move, star and stand can be called `ahead` seconds before their moment (0.25
   * or more): then there is a vacuum just before it.
   */
  training({
    type, time, x, strength = 1, progress = 0, seconds, fromSeconds = 0, ahead = 0,
    pieces, touches, arrivals, ring, moments, score,
  }) {
    const start = this.#at(time + ahead);
    if (ahead > 0 && strength > 0 && type !== 'forge') this.#empty(start);
    const much = clamp(strength);
    const { spark, order } = TONE.training;
    if (COURSES.has(type)) {
      this.#runCourse(type, start, much, { seconds, fromSeconds, pieces, given: touches ?? arrivals, moments, score });
    } else if (type === 'move') this.#landNear(start, clamp(x ?? 0, -1, 1), much, ring);
    else if (type === 'answer') this.#landBeside(start, clamp(x ?? TONE.training.answer.x, -1, 1), much);
    else if (type === 'spark') this.#flyIn(start, clamp(x ?? spark.from, -1, 1), much);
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
    this.#stopMaking();
    this.#endShimmer(start, 1.2);
    this.#courses = this.#makeRoom(this.#courses, start, 1.2, 0, Infinity);
    this.#releaseTension(start, 0.6);
    this.#bedLevel.gain.setTargetAtTime(0, start, 2.4);
    const group = this.#group(this.#endings, start, 1);
    this.#behind(group, group.in, TONE.around.rear.end);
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

  #convolver(echoes) {
    const node = this.context.createConvolver();
    node.normalize = false;
    node.buffer = this.#buffer(...echoes);
    return node;
  }

  #limiter() {
    const node = this.context.createDynamicsCompressor();
    for (const name of ['threshold', 'knee', 'ratio', 'attack', 'release']) node[name].value = TONE.limiter[name];
    return node;
  }

  #softener() {
    const node = this.context.createWaveShaper();
    node.curve = softCurve();
    return node;
  }

  // Six channels. Up to #space they travel side by side as [stereo left, stereo right, rear left, rear right,
  // centre, lowest tone of the sub]; the first two are always the whole stereo mix.

  /** Channels that are only numbered, not mixed into each other. */
  #discrete(node, channels) {
    node.channelCount = channels;
    node.channelCountMode = 'explicit';
    node.channelInterpretation = 'discrete';
    return node;
  }

  /** Two channels, whatever comes in. */
  #flat(value = 1) {
    const node = this.#gain(value);
    node.channelCount = 2;
    node.channelCountMode = 'explicit';
    return node;
  }

  /** The stereo mix of a node. */
  #pair(node) {
    if (!this.#isAround) return node;
    const split = this.context.createChannelSplitter(2);
    const merge = this.context.createChannelMerger(2);
    node.connect(split);
    split.connect(merge, 0, 0);
    split.connect(merge, 1, 1);
    return merge;
  }

  #toRear(stereo, target) {
    const split = this.context.createChannelSplitter(2);
    const merge = this.context.createChannelMerger(5);
    chain(stereo, this.#flat(), split);
    split.connect(merge, 0, 2);
    split.connect(merge, 1, 3);
    merge.connect(target);
  }

  /** The ways into a group: `in`, and what is taken from there to `back` and `middle`; the sub also has a `low`. */
  #open(out, bus) {
    const isSub = bus === this.#space;
    this.#discrete(out, isSub ? 6 : 5);
    const front = this.#flat();
    front.connect(out);
    if (isSub) {
      const low = this.#gain(1);
      const merge = this.context.createChannelMerger(6);
      low.connect(merge, 0, 5);
      merge.connect(out);
      return { in: front, low };
    }
    const back = this.#flat();
    this.#toRear(back, out);
    const middle = this.#gain(1);
    middle.channelCount = 1;
    middle.channelCountMode = 'explicit';
    const merge = this.context.createChannelMerger(5);
    middle.connect(merge, 0, 4);
    merge.connect(out);
    return { in: front, back, middle };
  }

  /** Gives a part of a sound, a number or points [seconds, part], to the rear. */
  #behind(group, node, part, clock, into = group.back) {
    if (!this.#isAround) return;
    const send = this.#flat(0);
    if (typeof part === 'number') send.gain.value = Math.SQRT2 * part;
    else this.#follow(send.gain, part.map(([seconds, x]) => [seconds, Math.SQRT2 * x]), clock);
    chain(node, send, into);
  }

  /** Gives a part of what stands in the middle to the centre. */
  #near(group, node, part) {
    if (this.#isAround) chain(node, this.#gain(Math.SQRT2 * part), group.middle);
  }

  /** A way into a group for something that stands in the middle, near. */
  #centred(group, part) {
    if (!this.#isAround) return group.in;
    const node = this.#flat();
    node.connect(group.in);
    this.#near(group, node, part);
    return node;
  }

  /**
   * The six channels out of what travelled side by side. Each has a limiter of its
   * own, but all of them listen to the stereo mix: so they turn down together, and
   * exactly as much as in stereo.
   */
  #limitAround() {
    const { context } = this;
    const { less, gain: low } = TONE.around.lfe;
    const split = context.createChannelSplitter(6);
    this.#space.connect(split);
    const part = (node, output, value) => {
      const gain = this.#gain(value);
      node.connect(gain, output);
      return gain;
    };
    const size = () => {
      const node = context.createWaveShaper();
      node.curve = Float32Array.of(1, 0, 1);
      return node;
    };
    // The larger of |left| and |right|, at a quarter so that nothing leaves the curve.
    const [left, right] = [size(), size()];
    part(split, 0, 0.25).connect(left);
    part(split, 1, 0.25).connect(right);
    const apart = size();
    left.connect(apart);
    chain(right, this.#gain(-1), apart);
    const loudest = this.#gain(2);
    for (const node of [left, right, apart]) node.connect(loudest);

    const half = Math.SQRT1_2;
    const mixes = [
      [[0, 1], [4, -half], [2, -half], [5, -less]],
      [[1, 1], [4, -half], [3, -half], [5, -less]],
      [[4, 1]],
      [[5, low]],
      [[2, 1]],
      [[3, 1]],
    ];
    const all = context.createChannelMerger(6);
    mixes.forEach((parts, channel) => {
      // So quiet that the limiter does not hear it beside the stereo mix.
      const quiet = this.#gain(1 / 8);
      for (const [from, value] of parts) part(split, from, value).connect(quiet);
      const both = context.createChannelMerger(2);
      loudest.connect(both, 0, 0);
      quiet.connect(both, 0, 1);
      const limited = context.createChannelSplitter(2);
      chain(both, this.#limiter(), limited);
      chain(part(limited, 1, 8), this.#softener()).connect(all, 0, channel);
    });
    all.connect(this.output);
  }

  /** Everything one event sounds with, behind one fader. */
  #group(list, start, level, bus = this.#voices) {
    const out = this.#gain(level);
    out.connect(bus);
    const ways = this.#isAround ? this.#open(out, bus) : { in: out };
    const left = this.#panner(-0.65);
    const right = this.#panner(0.65);
    left.connect(ways.in);
    right.connect(ways.in);
    const group = { out, ...ways, left, right, level, start, end: start, sources: [], open: 0 };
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
    if (alive.some((group) => this.#subs.some((voice) => voice.group === group))) this.#clearFloor(time);
    // What ends before `time` may still have to be stopped until then.
    return list.filter(({ end }) => end > this.#at(0));
  }

  /** The lowest voice, struck: a body under a touch, or under a chord. */
  #sub(list, start, { ratio, gain, attack, tail }) {
    return this.#sink(list, start, start + attack + 3 * tail, ratio, (source, level) =>
      envelope(level.gain, start, start + attack, gain, tail));
  }

  /** The same from `clock`'s beginning on, sinking and growing over `length` seconds. */
  #subSwell(list, start, length, clock, { from, to, gain, bend, tail }) {
    const grid = Array.from({ length: 28 }, (_, i) => (length * i) / 28);
    return this.#sink(list, start, clock.when(length + 2 * tail), from, (source, level) => {
      this.#follow(source.frequency, ease([0, length], TONE.root * from, TONE.root * to, true), clock);
      const grown = grid.map((time) => [time, gain * (time / length) ** bend]);
      this.#follow(level.gain, [...grown, ...fall(length, gain, tail)], clock);
      return clock.when(length + SILENT * tail);
    });
  }

  /** Only one at a time: a new one takes over from the old. `shape` sets pitch and level and returns the end. */
  #sink(list, start, clear, ratio, shape) {
    const { over } = TONE.sub;
    const group = this.#group(list, start, 1, this.#space);
    const source = this.#oscillator(this.#deep, TONE.root * ratio);
    const level = this.#gain(0);
    const end = shape(source, level);
    chain(source, level, group.in);
    this.#play(group, source, start, end);
    if (this.#isAround) {
      // Its lowest tone alone, exactly in step.
      const lowest = this.context.createOscillator();
      lowest.frequency.value = TONE.root * ratio;
      const same = this.#gain(0);
      shape(lowest, same);
      chain(lowest, same, this.#gain(1 / peakOf(TONE.sub.wave)), group.low);
      this.#play(group, lowest, start, end);
    }
    const stop = (voice, time) => {
      voice.group.out.gain.setTargetAtTime(0, time, over);
      voice.group.end = Math.min(voice.group.end, time + SILENT * over);
      voice.clear = Math.min(voice.clear, time);
      for (const playing of voice.group.sources) playing.source.stop(voice.group.end);
    };
    const own = { group, start, clear };
    this.#subs = this.#subs.filter((voice) => voice.group.end > this.#at(0));
    for (const voice of this.#subs) {
      if (voice.group.end <= voice.start) continue; // broken off before it began
      if (voice.start <= start && voice.group.end > start) stop(voice, start);
      else if (voice.start > start && voice.start < end) stop(own, voice.start);
    }
    this.#subs.push(own);
    this.#clearFloor(start);
    return group;
  }

  /** From `time` on: wherever a sub sounds, everything else stays above it. */
  #clearFloor(time) {
    const { clear, floor, open } = TONE.sub;
    const { frequency } = this.#floor;
    frequency.cancelScheduledValues(time);
    let until = -Infinity;
    const spans = this.#subs
      .map(({ group, start, clear: away }) => ({ from: Math.max(start, time), to: Math.min(away, group.end) }))
      .filter(({ from, to }) => to > from)
      .sort((a, b) => a.from - b.from);
    if (!spans.length) frequency.setTargetAtTime(floor, time, open);
    spans.forEach(({ from, to }, i) => {
      if (from > until) frequency.setTargetAtTime(clear, from, 0.01);
      until = Math.max(until, to);
      if ((spans[i + 1]?.from ?? Infinity) > until) frequency.setTargetAtTime(floor, until, open);
    });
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
    const sides = [group.in, group.left, group.right];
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
    chain(filter, level, group.in);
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
    chain(source, filter, level, this.#panner(pan), group.in);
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
    filter.connect(group.in);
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
  #line(group, clock, wave, { pitch, level, pan, into = group.in, behind = 0, behindInto }) {
    const last = level.at(-1)[0];
    if (last <= clock.from) return;
    const source = this.#oscillator(wave, TONE.root);
    const gain = this.#gain(0);
    const place = this.#panner(0);
    this.#follow(source.frequency, pitch.map(([seconds, ratio]) => [seconds, TONE.root * ratio]), clock);
    this.#follow(gain.gain, level, clock);
    this.#follow(place.pan, pan, clock);
    chain(source, gain, place, into);
    if (behind) this.#behind(group, place, behind, clock, behindInto);
    this.#play(group, source, clock.when(level[0][0]), clock.when(last));
  }

  /** Those of the `hits` (as in #scatter, `at` in seconds of the clock) that are still to come. */
  #strew(group, clock, hits, cutoff) {
    const ahead = hits.filter(({ at }) => at >= clock.from);
    if (!ahead.length) return;
    const first = ahead.reduce((least, { at }) => Math.min(least, at), Infinity);
    const filter = this.#filter('lowpass', cutoff, 0.5);
    filter.connect(group.in);
    const from = clock.when(first);
    this.#scatter(group, ahead.map((hit) => ({ ...hit, at: hit.at - first })), from, 1, filter);
    if (!this.#isAround || !ahead.some(({ rear }) => rear)) return;
    const behind = this.#filter('lowpass', cutoff, 0.5);
    behind.connect(group.back);
    const moved = ahead.map((hit) => ({ ...hit, at: hit.at - first, gain: Math.SQRT2 * (hit.rear ?? 0) * hit.gain }));
    this.#scatter(group, moved, from, 1, behind);
  }

  /** A sample at `seconds` of the clock, unless that is past. */
  #strike(group, clock, seconds, buffer, { rate, gain, pan, destination = group.in }) {
    if (seconds < clock.from) return null;
    const place = this.#panner(pan);
    place.connect(destination);
    this.#sample(group, buffer, clock.when(seconds), rate, gain, place);
    return place;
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
    damper.connect(close.in);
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
      const touched = this.#strike(k ? close : open, clock, closed, this.#felt, {
        destination: k ? damper : open.in,
        rate: k ? mix(0.99, 1.01, hash(k, 66)) : 1,
        gain: k ? felt.others * Math.sqrt(clamp((closed - before) / felt.crowded, 0.1)) : felt.gain,
        pan: place,
      });
      if (k === 0 && touched) this.#near(open, touched, TONE.around.centre.king);
      if (closed >= clock.from) {
        const { king, pieces: { gain: less, apart } } = TONE.sub;
        const loud = k ? less * smoothstep(...apart, closed - before) : king.gain;
        if (loud > 0) this.#sub(this.#openings, clock.when(closed), { ...king, gain: loud });
      }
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
    this.#sample(open, this.#impact, start, 0.8, impact, open.in);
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
  #ping(bus, start, buffer, { rate = 1, gain, pan, to = pan, flight = 0, centre = 0 }) {
    const group = this.#group([], start, 1, bus);
    const place = this.#panner(pan);
    if (flight > 0) {
      place.pan.setValueAtTime(clamp(pan, -1, 1), start);
      place.pan.linearRampToValueAtTime(to, start + flight);
    }
    place.connect(group.in);
    if (centre) this.#near(group, place, centre);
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
    this.#behind(group, group.in, ease(span, ...(opens ? [0, TONE.around.fold] : [TONE.around.fold, 0])), clock);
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
    place.connect(group.in);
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
    if (this.#isShimmering(start)) return;
    const { notes, gain, stray } = TONE.search.try;
    const level = this.#thin('try', start, TONE.search.try);
    if (!level) return;
    const n = this.#count.try++;
    const note = Math.round(strength * (notes.length - 1) + stray * (hash(n, 101) - 0.5));
    this.#ping(this.#close, start, this.#pluckBank()[clamp(note, 0, notes.length - 1)], {
      gain: gain * level * mix(0.7, 1, hash(n, 102)),
      pan: 0.85 * x,
    });
  }

  /** A branch closes: a tick, lower and louder for a larger `strength`. */
  #cutBranch(start, x, strength) {
    const { cut, shimmer } = TONE.search;
    if (this.#isShimmering(start)) {
      if (!this.#thin('cut', start, { closest: shimmer.cuts, calm: shimmer.cuts })) return;
      const drops = this.#dropBank();
      this.#ping(this.#voices, start, drops[strength > 0.5 ? 0 : 1], { gain: shimmer.cut, pan: 0.7 * x });
      return;
    }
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
    const quieter = this.#isShimmering(start) ? TONE.search.shimmer.iteration : 1;
    const group = this.#group(this.#tunes, start, quieter * mix(0.5, 1, strength));
    this.#behind(group, group.in, TONE.around.rear.breath);
    const up = 2 ** Math.min(most, rise * n);
    for (const side of [-1, 1]) {
      this.#breathe(group, {
        start, top: start + 0.4 * length, tail: 0.14 * length,
        from: low * up, to: high * up, gain, pan: clamp(0.3 * x + 0.75 * side, -1, 1), seed: 2 * n + (side + 1) / 2 + 110,
      });
    }
    this.#tone(group, notes[Math.min(n, notes.length - 1)], {
      start, attack: 0.4 * length, gain: tone, tail: 0.25 * length, destination: group.in,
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
    this.#behind(group, group.in, TONE.around.rear.best);
    const [low, high] = this.#bestNotes;
    this.#strings(group, [[3 / 4, 1], [1, 0.7], [low, 0.5], [5 / 2, 0.15]], {
      start: start + 0.3, turn: start + 0.5, full: start + 1.6, tail, gain, dark: 160, bright,
    });
    this.#arpeggio(group, [low, high, third], { start: start + 0.45, step: 0.24, attack: 0.12, tail, gain: glass });
  }

  /** The little network at a new point: out of one note and back into it. */
  #unfold(start, length, x, near) {
    const { note, notes, gain, open, wide, air, low, high } = TONE.search.unfold;
    const group = this.#group([], start, mix(0.35, 1, near));
    const clock = { from: 0, when: (seconds) => start + seconds };
    const [opened, folded] = [open * length, 0.95 * length];
    notes.forEach((ratio, i) => {
      const loud = gain * ratio ** -0.35;
      const side = clamp(x + (i & 1 ? 1 : -1) * wide * mix(0.4, 1, i / notes.length), -1, 1);
      this.#line(group, clock, this.#glass, {
        pitch: [...ease([0, opened], note, ratio, true), ...ease([opened + 0.02, folded], ratio, note, true)],
        level: [...ease([0, opened], 0, loud), ...fall(folded, 0.5 * loud, 0.08)],
        pan: [...ease([0, opened], x, side), ...ease([opened + 0.02, folded], side, x)],
      });
    });
    this.#wind(group, clock, {
      note: [...ease([0, opened], low, high, true), ...ease([opened + 0.02, folded], high, low, true)],
      level: [...ease([0, opened], 0, air), ...ease([opened + 0.02, folded], air, 0)],
      pan: [[0, x]],
      seed: Math.round(100 * near) + 401,
    });
  }

  /** What the network says there stays with the point. */
  #keepValue(start, x, strength, near) {
    const { notes, thirds, felt, rate, tone, third, attack, tail, far } = TONE.search.value;
    const group = this.#group([], start, mix(far, 1, near));
    const clock = { from: 0, when: (seconds) => start + seconds };
    const note = notes[Math.min(notes.length - 1, Math.floor(strength * notes.length))];
    const place = this.#panner(0.7 * x);
    place.connect(group.in);
    this.#near(group, place, TONE.around.centre.value * (1 - Math.abs(x)));
    this.#strike(group, clock, 0, this.#felt, { rate, gain: felt, pan: 0.7 * x });
    this.#tone(group, note, { start: start + 0.02, attack, gain: tone, tail, destination: place });
    // The clearer the value, the clearer its colour.
    const sure = Math.abs(2 * strength - 1) ** 0.6;
    this.#tone(group, thirds[strength < 0.5 ? 0 : 1], {
      start: start + 0.1, attack: 2 * attack, gain: third * sure, tail, destination: group.in,
    });
    const light = { ratio: note, loud: 1, pan: 0.7 * x, isGlass: near > 0.4, airy: true, seed: Math.round(50 * strength) };
    this.#glint({ group, clock }, 0, light);
  }

  /** From the point along the branches to the root: a falling breath that comes to rest. */
  #runBack(start, length, x, near) {
    const { from, to, gain, air, high, low, home, rest, tail } = TONE.search.back;
    const group = this.#group([], start, mix(0.35, 1, near));
    const clock = { from: 0, when: (seconds) => start + seconds };
    const pan = ease([0, length], 0.9 * x, 0);
    const swell = (loud) => [...ease([0, 0.4 * length], 0, loud), ...ease([0.42 * length, length], loud, 0)];
    this.#line(group, clock, this.#glass, { pitch: ease([0, length], from, to, true), level: swell(gain), pan });
    const seed = Math.round(100 * near) + 411;
    this.#wind(group, clock, { note: ease([0, length], high, low, true), level: swell(air), pan, seed });
    this.#tone(group, home, { start: start + 0.8 * length, attack: 0.25, gain: rest, tail, destination: group.in });
  }

  /** For all the points nobody can hear one by one. */
  #shimmerOn(start, strength, seconds, from, levels) {
    const { shimmer } = TONE.search;
    this.#endShimmer(start, shimmer.stop);
    const length = Math.max(1, seconds ?? shimmer.seconds);
    if (strength === 0 || from >= length) return;
    const clock = { from, when: (at) => start + Math.max(0, at - from) };
    const group = this.#group(this.#shimmers, start, mix(0.5, 1, strength));
    group.until = clock.when(length);
    this.#behind(group, group.in, TONE.around.rear.shimmer);
    if (from > 0) {
      group.out.gain.setValueAtTime(0, start);
      group.out.gain.setTargetAtTime(group.level, start, 0.3);
    }
    const tells = typeof levels === 'function' || levels?.length;
    const many = tells
      ? this.#breathing(levels, [{ time: 0 }], length)
      : (time) => 0.35 + 0.65 * smoothstep(0, 0.5 * length, time);
    const grid = Array.from({ length: Math.ceil(length / shimmer.every) }, (_, i) => i * shimmer.every);
    const full = grid.map((time) => smoothstep(0, shimmer.attack, time) * mix(shimmer.quiet, 1, many(time)));
    const { notes, gain, tilt, sway, periods, pan, air, low, high, tail, drops, drop } = shimmer;
    notes.forEach((ratio, i) => {
      const period = mix(...periods, hash(i, 421));
      const loud = gain * ratio ** -tilt;
      const turn = (time) => 0.5 + 0.5 * Math.sin(2 * Math.PI * (time / period + hash(i, 422)));
      const level = (time, k) => loud * full[k] * (1 - sway * turn(time));
      this.#line(group, clock, this.#glass, {
        pitch: [[0, ratio * (1 + 0.002 * (hash(i, 423) - 0.5))]],
        level: [...grid.map((time, k) => [time, level(time, k)]), ...fall(length, level(length, grid.length - 1), tail)],
        pan: [[0, pan * (i & 1 ? 1 : -1) * mix(0.3, 1, hash(i, 424))]],
      });
    });
    for (const side of [-1, 1]) {
      this.#wind(group, clock, {
        note: grid.map((time, k) => [time, mix(low, high, full[k])]),
        level: [...grid.map((time, k) => [time, air * full[k]]), [length + tail, 0]],
        pan: [[0, 0.8 * side]],
        seed: 425 + side,
      });
    }
    const bank = this.#dropBank();
    for (let time = drops[0] / 2, i = 0; time < length - 0.5; i++) {
      if (time >= from) {
        const n = 1 + Math.floor((bank.length - 1) * hash(i, 431));
        const place = 1.7 * hash(i, 432) - 0.85;
        this.#strike(group, clock, time, bank[n], { rate: 1, gain: drop, pan: place });
        const isGlass = i % 3 === Math.floor(3 * hash(Math.floor(i / 3), 433));
        const ratio = TONE.training.forge.drop.notes[n];
        this.#glint({ group, clock }, time, { ratio, loud: 0.7, pan: place, isGlass, airy: false, seed: i });
      }
      time += mix(...drops, many(time)) * mix(0.8, 1.2, hash(i, 434));
    }
  }

  /** Along the best line: calm, and never a climax. */
  #flyAlong(start, strength, seconds, from, orbs = [], levels) {
    const { every, attack, out, rest, tail, hush, line, chord, light, orb, seconds: usual } = TONE.search.flight;
    this.#endShimmer(start, from > 0 ? TONE.search.shimmer.stop : 0.8);
    const length = Math.max(2, seconds ?? usual);
    if (strength === 0 || from >= length) return;
    const clock = { from, when: (at) => start + Math.max(0, at - from) };
    const group = this.#group(this.#shimmers, start, mix(0.5, 1, strength));
    Object.assign(group, { until: clock.when(length), flies: true });
    const bed = this.#bedDuck.gain;
    bed.cancelScheduledValues(start);
    bed.setTargetAtTime(1, start, hush.back);
    bed.setTargetAtTime(hush.to, clock.when(length - rest), hush.fade);
    bed.setTargetAtTime(1, clock.when(length) + hush.longest, hush.back);
    if (from > 0) {
      group.out.gain.setValueAtTime(0, start);
      group.out.gain.setTargetAtTime(group.level, start, 0.3);
    }
    const told = typeof levels === 'function' || levels?.length ? this.#breathing(levels, [{ time: 0 }], length) : null;
    // Its fastest moment counts as full speed, however fast that is.
    const fastest = told ? Math.max(0.05, ...Array.from({ length: Math.ceil(length) }, (_, i) => told(i))) : 1;
    const speed = told
      ? (time) => told(time) / fastest
      : (time) => smoothstep(0, 0.45 * length, time) * (1 - smoothstep(0.7 * length, length, time));
    const there = (time) => smoothstep(0, attack, time) * (1 - smoothstep((1 - out) * length, length, time));
    const grid = Array.from({ length: Math.ceil(length / every) }, (_, i) => i * every);
    const swell = (loud) => [...grid.map((time) => [time, loud(time) * there(time)]), [length + tail, 0]];

    // The line stays on each note for a while, and goes over to the next as softly as a voice.
    const { notes, hold, glide } = line;
    const noteAt = (time) => notes[Math.round(speed(time + hold / 2) * (notes.length - 1))];
    const pitch = [[0, noteAt(0)]];
    for (let time = hold; time < length; time += hold) {
      pitch.push(...ease([time, time + glide], noteAt(time - hold), noteAt(time), true));
    }
    for (const side of [-1, 1]) {
      this.#line(group, clock, this.#bow, {
        pitch: pitch.map(([time, ratio]) => [time, ratio * (1 + side * line.detune)]),
        level: swell((time) => line.gain * (side > 0 ? 1 : 0.45) * mix(0.6, 1, speed(time))),
        pan: [[0, side * line.pan]],
      });
    }

    const filter = this.#filter('lowpass', chord.dark, 0.4);
    filter.connect(group.in);
    const { rear, orb: passing } = TONE.around;
    this.#behind(group, filter, rear.chord);
    this.#follow(filter.frequency, grid.map((time) => [time, chord.dark * 2 ** (chord.octaves * speed(time))]), clock);
    chord.notes.forEach((ratio, i) => {
      this.#line(group, clock, ratio < 2 ? this.#string : this.#bow, {
        pitch: [[0, ratio * (1 + 0.002 * (hash(i, 441) - 0.5))]],
        level: swell((time) => chord.gain * ratio ** -chord.tilt * mix(chord.quiet, 1, speed(time))),
        pan: [[0, chord.pan * (i & 1 ? 1 : -1) * mix(0.3, 1, i / chord.notes.length)]],
        into: filter,
      });
    });
    light.notes.forEach((ratio, i) => {
      const sway = (time) => 0.6 + 0.4 * Math.sin(2 * Math.PI * (time / (6 + 2 * i) + hash(i, 442)));
      this.#line(group, clock, this.#glass, {
        pitch: [[0, ratio]],
        level: swell((time) => light.gain * speed(time) * sway(time)),
        pan: [[0, 0.9 * (i & 1 ? 1 : -1)]],
        behind: rear.light,
      });
    });
    this.#wind(group, clock, {
      note: grid.map((time) => [time, mix(light.low, light.high, speed(time))]),
      level: swell((time) => light.air * speed(time)), pan: [[0, 0]], seed: 443, behind: rear.light,
    });

    let before = -Infinity;
    [...orbs].sort((a, b) => a.time - b.time).forEach(({ time, x = 0, white = true }, i) => {
      if (time < from || time > length - rest || time - before < orb.closest) return;
      before = time;
      const own = white ? orb.white : orb.black;
      const ratio = own[Math.floor(own.length * hash(i, 444))];
      const place = this.#panner(0);
      place.connect(group.in);
      this.#follow(place.pan, ease([time, time + orb.passes], 0.25 * x, clamp(x, -0.95, 0.95)), clock);
      this.#behind(group, place, ease([time, time + passing.seconds], 0, passing.to), clock);
      const loud = orb.gain * mix(0.5, 1, there(time));
      this.#tone(group, ratio, { start: clock.when(time), attack: orb.attack, gain: loud, tail: orb.tail, destination: place });
      if (white) this.#glint({ group, clock }, time, { ratio, loud: 0.9, pan: 0.5 * x, isGlass: false, airy: false, seed: i });
    });
  }

  /** Bowed notes that rise to a star each, one after the other and ever faster. */
  #growThreads(start, length, strength) {
    const { count, power, each, gain, bell, tail, damp, pan } = TONE.search.threads;
    const { notes, rise } = TONE.opening.threads;
    const group = this.#group([], start, mix(0.5, 1, strength));
    const clock = { from: 0, when: (seconds) => start + seconds };
    const last = length - each - 0.35;
    for (let k = 0; k < count; k++) {
      const begins = last * (Math.log(k + 1) / Math.log(count)) ** power;
      const lands = begins + each * mix(1, 0.7, k / count);
      const side = (k & 1 ? 1 : -1) * pan * mix(0.5, 1, hash(k, 451));
      this.#line(group, clock, this.#bow, {
        pitch: ease([begins, lands], notes[k] / mix(...rise, k / count), notes[k], true),
        level: [[begins, 0], [mix(begins, lands, 0.4), 0.6 * gain], ...fall(lands, gain, tail)],
        pan: ease([begins, lands], 0, side),
      });
      this.#strike(group, clock, lands, this.#touch, { rate: notes[k] / 2, gain: bell, pan: side });
    }
    group.out.gain.setTargetAtTime(0, start + length - 5 * damp, damp);
  }

  /** The bed goes at `start` and everything else at `end`, echo included. If no best move follows, both return by themselves. */
  #silence(start, end) {
    const { to, fade, longest, back } = TONE.search.flight.hush;
    const { left, close } = TONE.training.vacuum;
    const bed = this.#bedDuck.gain;
    bed.cancelScheduledValues(start);
    bed.setTargetAtTime(to, start, fade);
    bed.setTargetAtTime(1, end + longest, back);
    this.#space.gain.setTargetAtTime(left, end, close);
    this.#space.gain.setTargetAtTime(1, end + longest, fade);
  }

  /** The bed comes back after the silence at the end of the flight. */
  #unhush(start) {
    const { gain } = this.#bedDuck;
    gain.cancelScheduledValues(start);
    gain.setTargetAtTime(1, start, TONE.search.flight.hush.back);
  }

  #isShimmering(time) {
    return this.#shimmers.some(({ until, flies }) => !flies && until > time);
  }

  #endShimmer(start, fade) {
    this.#makeRoom(this.#shimmers, start, fade, 0, Infinity);
    if (this.#shimmers.some(({ flies }) => flies)) this.#unhush(start);
    this.#shimmers = [];
  }

  /** The same note twice: at the end of the line, and where the position was first met. */
  #meetTwin(start, x, to) {
    const { notes, gain, after, attack, tail, closest, calm } = TONE.search.twin;
    if (!this.#thin('twin', start, { closest, calm })) return;
    const note = notes[this.#count.twin++ % notes.length];
    const group = this.#group([], start, 1);
    this.#behind(group, group.in, TONE.around.rear.twin);
    [x, to].forEach((side, i) => {
      const place = this.#panner(0.9 * side);
      place.connect(group.in);
      this.#tone(group, note, { start: start + i * after, attack, gain: gain * (i ? 0.7 : 1), tail, destination: place });
    });
  }

  /** Ends the long courses, if one is running, and lets the bed return. */
  #leaveCourses(start, fade) {
    this.#stopMaking();
    this.#courses = this.#makeRoom(this.#courses, start, fade, 0, Infinity);
    this.#refill(start);
    if (!this.#hushed) return;
    this.#hushed = false;
    const gate = this.#bedGate.gain;
    gate.cancelScheduledValues(start);
    gate.setTargetAtTime(1, start, TONE.training.room.open);
  }

  #runCourse(type, start, strength, { seconds, fromSeconds, pieces, given, moments, score }) {
    const { room, [type]: course } = TONE.training;
    if (type !== 'home') this.#stopMaking();
    if (strength === 0) {
      this.#courses = this.#makeRoom(this.#courses, start, room.stop, 0, Infinity);
      this.#refill(start);
      // The forge has already told the bed when to return.
      if (this.#hushed) this.#bedGate.gain.cancelScheduledValues(start);
      return;
    }
    const length = Math.max(0.2, seconds ?? course.seconds ?? 0);
    if (type === 'home') {
      this.#goHome(start, length, strength, pieces ?? course.pieces);
      return;
    }
    if (course.over) this.#leaveCourses(start, course.over);
    else if (type === 'today' || type === 'fall') this.#leaveCourses(start, room.melt);
    else {
      this.#courses = this.#makeRoom(this.#courses, start, type === 'stand' ? room.stop : room.melt, 0, Infinity);
      this.#refill(start);
      for (const list of [this.#moves, this.#endings, this.#morphs, this.#tunes, this.#steps]) {
        this.#makeRoom(list, start, room.close, 0, Infinity);
      }
      this.#endShimmer(start, room.close);
      this.#releaseTension(start, room.close);
      this.#hushed = true;
      const gate = this.#bedGate.gain;
      gate.cancelScheduledValues(start);
      gate.setTargetAtTime(0, start, room.close);
    }
    // These take a moment to make, and must not be late when they are needed.
    if (type === 'dark') {
      this.#bank('felts');
      this.#dropBank();
    }
    if (type === 'stand') this.#standStill(start, length, strength);
    else if (type === 'forge') {
      this.#make(this.#forge(start, strength, Math.max(0, fromSeconds), moments, score), start, fromSeconds);
    } else if (type === 'above') this.#turnAbove(start, length, strength, Math.max(0, fromSeconds), given);
    else if (type === 'name') this.#sayName(start, strength, Math.max(0, fromSeconds), moments);
    else if (type === 'dive') this.#diveIn(start, length, strength, Math.max(0, fromSeconds));
    else if (fromSeconds < length) this.#travel(start, length, strength, Math.max(0, fromSeconds), course, given);
  }

  /** The pieces come home: the felt of the opening, one after the other, ever faster. */
  #goHome(start, length, strength, pieces) {
    const { way, part, gain, crowded, pan } = TONE.training.home;
    const group = this.#group(this.#courses, start, mix(0.5, 1, strength), this.#close);
    const clock = { from: 0, when: (seconds) => start + seconds };
    const lasts = Math.min(way, part * length);
    let before = 0;
    for (let k = 0; k < pieces; k++) {
      const at = lasts + (length - lasts) * (k ? (Math.log(k + 1) / Math.log(pieces)) ** 0.8 : 0);
      this.#strike(group, clock, at, this.#felt, {
        rate: mix(0.99, 1.01, hash(k, 181)),
        gain: gain * Math.sqrt(clamp((at - before) / crowded, 0.1)),
        pan: (k & 1 ? 1 : -1) * pan * hash(k, 182),
      });
      if (k === 0) this.#sub(this.#courses, clock.when(at), TONE.sub.home);
      before = at;
    }
  }

  /** A vacuum that ends at `start`. */
  #empty(start, seconds = TONE.training.vacuum.seconds) {
    const { left, close, open } = TONE.training.vacuum;
    const space = this.#space.gain;
    space.setTargetAtTime(left, this.#at(start - seconds), close);
    space.setTargetAtTime(1, start - 2 * open, open);
  }

  /** Forgets a vacuum that was still to come. */
  #refill(start) {
    this.#space.gain.cancelScheduledValues(start);
    this.#space.gain.setTargetAtTime(1, start, TONE.training.vacuum.open);
  }

  /** A piece lands on the board before us: felt, the larger the nearer. */
  #landNear(start, x, strength, around) {
    const { notes, far, near, low, glass, pan, large, tone, ring } = TONE.training.move;
    const note = notes[this.#count.move++ % notes.length]; // White and Black in turn
    const place = pan * x;
    const centre = TONE.around.centre.move * strength ** 2;
    this.#ping(this.#voices, start, this.#felt, { rate: note, gain: mix(far, near, strength ** 1.5), pan: place, centre });
    this.#ping(this.#voices, start, this.#touch, { rate: note, gain: glass, pan: place });
    if (strength <= large) return;
    const size = ((strength - large) / (1 - large)) ** 2;
    this.#ping(this.#voices, start, this.#felt, { rate: note / 2, gain: low * size, pan: place, centre });
    this.#sub([], start, { ...TONE.sub.move, gain: TONE.sub.move.gain * size });

    const group = this.#group([], start, size);
    const middle = this.#panner(place);
    middle.connect(group.in);
    this.#near(group, middle, TONE.around.centre.tone);
    this.#tone(group, tone.note * note, {
      start: start + 0.02, attack: tone.attack, gain: tone.gain, tail: tone.tail, destination: middle,
    });
    const somewhere = (_, i) => ({ distance: i + 1 + hash(i, 191), x: x + (i & 1 ? 1 : -1) * mix(0.3, 0.9, hash(i, 192)) });
    const pieces = [...(around ?? Array.from({ length: ring.count }, somewhere))]
      .sort((one, two) => one.distance - two.distance)
      .slice(0, ring.count);
    const [closest, farthest] = [pieces[0]?.distance, pieces.at(-1)?.distance];
    pieces.forEach((piece, i) => {
      const away = farthest > closest ? (piece.distance - closest) / (farthest - closest) : 0;
      const side = this.#panner(piece.x);
      side.connect(group.in);
      this.#behind(group, side, TONE.around.rear.ring);
      this.#tone(group, ring.notes[i % ring.notes.length], {
        start: start + mix(ring.first, ring.reach, away) + 0.02 * hash(i, 193),
        attack: ring.attack, gain: ring.gain * mix(1, 0.45, away), tail: ring.tail, destination: side,
      });
    });
  }

  /** There is a second board: the same touch a fifth higher, and a quiet tone that stays for a moment. */
  #landBeside(start, x, strength) {
    const { note, gain, glass, tone, tail } = TONE.training.answer;
    const group = this.#group([], start, mix(0.5, 1, strength));
    const place = this.#panner(x);
    place.connect(group.in);
    this.#sample(group, this.#felt, start, note, gain, place);
    this.#tone(group, glass, { start, attack: 0.25, gain: tone, tail, destination: place });
  }

  /** Everything has arrived: the latch, then the full deep chord, still without a third. */
  #standStill(start, length, strength) {
    const { strings, glass, gain, bells, impact, latch, bright, tail, hold, fade, ring } = TONE.training.stand;
    const group = this.#group(this.#courses, start, mix(0.6, 1, strength));
    this.#behind(group, group.in, TONE.around.rear.chord);
    const home = this.#buffer(...makeLatch(this.context.sampleRate, 1));
    this.#sample(group, home, start, 1, latch, group.in);
    this.#sample(group, this.#impact, start, 0.8, impact, group.in);
    this.#strings(group, strings, { start, turn: start + 0.1, full: start + 1, tail, gain, dark: 160, bright });
    this.#arpeggio(group, glass, { start: start + 0.05, step: 0.08, attack: 0.3, tail, gain: bells });
    const depth = this.#sub(this.#courses, start, TONE.sub.stand);
    for (const { out } of [group, depth]) out.gain.setTargetAtTime(0, start + hold * length, fade * length);

    // By itself and nearly without echo, or it would fill the silence that follows.
    const field = this.#group(this.#courses, start, mix(0.6, 1, strength), this.#close);
    this.#behind(field, field.in, TONE.around.rear.field);
    ring.notes.forEach((note, i) => {
      const way = i / (ring.notes.length - 1);
      const side = this.#panner((i & 1 ? 1 : -1) * mix(0.1, 1, way));
      side.connect(field.in);
      this.#tone(field, note, {
        start: start + mix(ring.from, ring.to, way) * length,
        attack: ring.attack * length, gain: ring.gain * mix(1, 0.6, way), tail: ring.tail * length, destination: side,
      });
    });
  }

  /** Makes everything at once, or, if there is time, part by part, so that no frame waits for it. */
  #make(parts, start, fromSeconds) {
    const { apart, early } = TONE.training.slices;
    const isLate = () => start - this.context.currentTime < early;
    if (!this.#live || fromSeconds > 0 || isLate()) {
      while (!parts.next().done);
      return;
    }
    const making = { parts, timer: 0 };
    this.#making = making;
    const next = () => {
      let { done } = parts.next();
      // Timers can be slow, in a tab that nobody sees for example.
      while (!done && isLate()) ({ done } = parts.next());
      if (done) this.#making = null;
      else making.timer = setTimeout(next, 1000 * apart);
    };
    making.timer = setTimeout(next, 1000 * apart);
  }

  #stopMaking() {
    clearTimeout(this.#making?.timer);
    this.#making = null;
  }

  /** The birth of the network, as one piece of music. Each `yield` ends a small part of the work. */
  *#forge(start, strength, from, moments = {}, score = 1) {
    const { voices, hall, sun: last } = TONE.training.forge;
    const { mirror = null, thread = null, sun = Infinity } = moments;
    const inOrder = (list) => (list ?? []).filter(({ time }) => time < sun).sort((a, b) => a.time - b.time);
    const [hits, locks, latches] = [moments.hits, moments.locks, moments.latches].map(inOrder);
    const [turns, weaves] = [moments.turns, moments.weaves].map(inOrder);
    const everything = [...hits, ...locks, ...latches, ...turns, ...weaves];
    if (everything.length) {
      const clock = { from, when: (seconds) => start + Math.max(0, seconds - from) };
      const group = this.#group(this.#courses, start, mix(0.5, 1, strength));
      if (from > 0) {
        group.out.gain.setValueAtTime(0, start);
        group.out.gain.setTargetAtTime(group.level, start, 0.15);
      }
      chain(this.#pair(group.out), this.#filter('highpass', hall.above, 0.5), this.#gain(hall.gain), this.#echo);
      yield;
      const begins = Math.min(...everything.map(({ time }) => time));
      const ends = Math.min(sun, Math.max(...everything.map(({ time }) => time)) + 3);
      const activity = this.#breathing(moments.activity, everything, ends);
      // Shortly before the sun nothing new begins.
      const piece = { group, clock, activity, ends, quiet: sun - last.quiet };

      // The first four stars bring a voice each; the others come evenly over all the time that is left.
      const firsts = hits.slice(0, 4);
      const enters = voices.map((_, i) => firsts[i]?.time
        ?? mix(firsts.at(-1)?.time ?? begins, ends, (i - firsts.length + 1) / (voices.length - firsts.length + 1)));
      yield;
      yield* this.#forgeChord(piece, enters);
      yield* this.#forgeLight(piece, enters[0]);
      const stands = latches.filter(({ time }) => time > (firsts.at(-1)?.time ?? -1) + 1);
      for (const [i, { time }] of stands.entries()) {
        this.#forgeGesture(piece, stands[i - 1]?.time ?? firsts.at(-1)?.time ?? begins, time, i / Math.max(1, stands.length - 1));
        yield;
      }
      this.#forgeMurmur(piece, weaves);
      yield;
      if (mirror) this.#forgeMirror(piece, mirror);
      const neurons = locks.filter(({ ring }) => ring);
      const circling = neurons.length > 1 ? { from: neurons[0].time, to: neurons.at(-1).time } : null;
      if (circling) this.#forgeRings(piece, circling);
      if (thread) this.#forgeThread(piece, thread);
      yield;
      // Nor does any small event disturb the circling tone.
      const heard = (list) => list.filter(({ time }) => time < Math.min(piece.quiet, circling?.from ?? Infinity));
      // The bass has two turning points: the last thread between the halves breaks, and the way out begins.
      for (const time of [thread?.snap, stands.at(-2)?.time]) {
        if (time >= from && time < piece.quiet) this.#sub(this.#courses, clock.when(time), TONE.sub.turn);
      }
      yield* this.#forgeEvents(piece, { firsts, hits: heard(hits), turns: heard(turns), locks: heard(locks), stands, thread });
    }

    if (sun === Infinity || sun < from) return;
    const lights = start + sun - from;
    this.#bedGate.gain.setTargetAtTime(1, lights, last.room);
    this.#empty(lights, last.vacuum);
    this.#lightSun(lights, strength, score);
  }

  /** How much goes on at a time, 0..1: as told, or else from how close the events lie. */
  #breathing(told, events, ends) {
    if (typeof told === 'function' && Number.isFinite(told(0))) return (time) => clamp(told(time));
    if (Array.isArray(told) && told.length) {
      return (time) => {
        const next = told.findIndex((point) => point.time > time);
        if (next <= 0) return clamp(told.at(next).level);
        const [a, b] = [told[next - 1], told[next]];
        return clamp(mix(a.level, b.level, (time - a.time) / (b.time - a.time)));
      };
    }
    const { smooth } = TONE.training.forge;
    const step = 0.25;
    const levels = Array.from({ length: Math.ceil(ends / step) + 2 }, (_, i) =>
      Math.log1p(events.reduce((sum, { time }) => sum + Math.exp(-(((time - i * step) / smooth) ** 2)), 0)));
    const most = Math.max(...levels);
    return (time) => {
      const at = clamp(time / step, 0, levels.length - 1.001);
      return mix(levels[Math.floor(at)], levels[Math.floor(at) + 1], at % 1) / most;
    };
  }

  /** The chord that carries it all: no voice ever stops before the sun. */
  *#forgeChord({ group, clock, activity, ends }, enters) {
    const { voices, pad } = TONE.training.forge;
    const filter = this.#filter('lowpass', pad.dark, 0.4);
    filter.connect(group.in);
    this.#behind(group, filter, TONE.around.rear.pad);
    const first = enters[0];
    const grid = Array.from({ length: Math.ceil((ends - first) / pad.every) }, (_, i) => first + i * pad.every);
    const swell = grid.map((time) => activity(time));
    this.#follow(filter.frequency, grid.map((time, i) => [time, pad.dark * 2 ** (pad.octaves * swell[i])]), clock);
    for (const [i, ratio] of voices.entries()) {
      const period = mix(...pad.periods, hash(i, 261));
      const loud = pad.gain * Math.min(1.5, ratio ** -pad.tilt);
      const level = grid.map((time, k) => {
        const sway = 1 + pad.sway * Math.sin(2 * Math.PI * (time / period + hash(i, 262)));
        return [time, loud * sway * smoothstep(0, pad.attack, time - enters[i]) * mix(pad.quiet, 1, swell[k])];
      }).filter(([time]) => time > enters[i]);
      if (!level.length) continue;
      for (const side of [-1, 1]) {
        // One of the two is weaker, or together they would throb.
        const part = (side > 0) === (i % 2 > 0) ? 1 : 0.4;
        this.#line(group, clock, ratio < 2 ? this.#string : this.#bow, {
          pitch: [[enters[i], ratio * (1 + side * pad.detune * mix(0.5, 1, hash(i, 263)))]],
          level: [[enters[i], 0], ...level.map(([time, x]) => [time, part * x]), [Math.max(ends, level.at(-1)[0] + 0.1), 0]],
          pan: [[enters[i], side * pad.pan * mix(0.4, 1, i / voices.length)]],
          into: filter,
        });
      }
      yield;
    }
  }

  /** The brightness over the chord, in its fuller moments only. */
  *#forgeLight({ group, clock, activity, ends }, begins) {
    const { pad: { every }, light } = TONE.training.forge;
    const grid = Array.from({ length: Math.ceil((ends - begins) / every) }, (_, i) => begins + i * every);
    const full = grid.map((time) => smoothstep(...light.above, activity(time)) * smoothstep(0, 4, time - begins));
    for (const [i, ratio] of light.notes.entries()) {
      const period = mix(...light.periods, hash(i, 321));
      const sway = (time) => 0.6 + 0.4 * Math.sin(2 * Math.PI * (time / period + hash(i, 322)));
      const level = grid.map((time, k) => [time, light.gain * full[k] * sway(time)]);
      this.#line(group, clock, this.#glass, {
        pitch: [[begins, ratio * (1 + 0.002 * (hash(i, 323) - 0.5))]],
        level: [...level, [Math.max(ends, level.at(-1)[0] + 0.1), 0]],
        pan: [[begins, light.pan * (i & 1 ? 1 : -1) * mix(0.4, 1, hash(i, 324))]],
        behind: TONE.around.rear.light,
      });
      yield;
    }
    for (const side of [-1, 1]) {
      this.#wind(group, clock, {
        note: grid.map((time, k) => [time, mix(light.low, light.high, full[k])]),
        level: [...grid.map((time, k) => [time, light.air * full[k]]), [ends, 0]],
        pan: [[begins, 0.8 * side]],
        seed: 325 + side,
        behind: TONE.around.rear.light,
      });
      yield;
    }
  }

  /** One reformation from one figure to the next: the strings open, and settle as it stands. */
  #forgeGesture({ group, clock }, before, stands, grown) {
    const { part, most, top, notes, voices, gain, dark, bright, tail } = TONE.training.forge.gesture;
    const begins = stands - Math.min(most, part * (stands - before));
    const opened = mix(begins, stands, top);
    const filter = this.#filter('lowpass', dark, 0.4);
    filter.connect(group.in);
    this.#behind(group, filter, TONE.around.rear.gesture);
    const opening = ease([begins, opened], dark, mix(...bright, grown), true);
    this.#follow(filter.frequency, [...opening, [stands + tail, dark]], clock);
    // The later, the deeper.
    const lowest = Math.round((1 - grown) * (notes.length - voices));
    notes.slice(lowest, lowest + voices).forEach(([note, neighbour], i) => {
      const loud = mix(...gain, grown) * Math.min(1.3, note ** -0.3);
      const swell = ease([begins, opened], 0, loud);
      this.#line(group, clock, this.#string, {
        pitch: [...ease([begins, opened], note, neighbour, true), ...ease([opened + 0.05, stands], neighbour, note, true)],
        level: [...swell, [stands, 0.8 * loud], ...fall(stands + 0.05, 0.8 * loud, tail)],
        pan: [[begins, 0.25 * (i - 1.5)], [opened, 0.5 * (i - 1.5)]],
        into: filter,
      });
    });
  }

  /** While threads are woven: low strings that murmur, none of them counted. */
  #forgeMurmur({ group, clock }, weaves) {
    const { notes, gain, every, depth, attack, tail, gap, least } = TONE.training.forge.murmur;
    const spans = [];
    for (const { time } of weaves) {
      const span = spans.at(-1);
      if (span && time - span.to <= gap) {
        span.to = time;
        span.count++;
      } else spans.push({ from: time, to: time, count: 1 });
    }
    for (const { from, to, count } of spans) {
      if (count < least) continue;
      notes.forEach((ratio, i) => {
        const points = Array.from({ length: Math.ceil((to - from) / every) }, (_, k) => {
          const time = from + (k + 0.6 * hash(k, 271 + i)) * every;
          return [time, gain * smoothstep(0, attack, time - from) * (1 - depth * hash(k, 281 + i))];
        });
        this.#line(group, clock, this.#string, {
          pitch: [[from, ratio * (1 + 0.002 * (i - 1))]],
          level: [[from - 0.05, 0], ...points, ...fall(to + 0.3, 0.7 * gain * smoothstep(0, attack, to - from), tail)],
          pan: [[from, 0.7 * (i - 1)]],
          behind: TONE.around.rear.murmur,
        });
      });
    }
  }

  /** The rings fill up while they turn. */
  #forgeRings({ group, clock }, { from, to }) {
    const { notes, gain, turns, wide, attack, tail, blooms, bloom, swell, fade } = TONE.training.forge.rings;
    const length = to - from;
    const grid = Array.from({ length: 33 }, (_, i) => i / 32);
    // Round the listener and, as it settles, into the middle.
    const angle = (way) => 2 * Math.PI * turns * smoothstep(0, 1, way);
    const place = (way) => wide * Math.sin(angle(way)) * (1 - smoothstep(0.6, 1, way));
    const behind = (way) => TONE.around.circle * (0.5 - 0.5 * Math.cos(angle(way))) * (1 - smoothstep(0.6, 1, way));
    notes.forEach((ratio, i) => {
      const enters = from + (0.5 * length * i) / notes.length;
      const loud = gain * ratio ** -0.4;
      const level = grid.map((way) => from + way * length).filter((time) => time > enters)
        .map((time) => [time, loud * smoothstep(0, attack, time - enters)]);
      this.#line(group, clock, this.#glass, {
        pitch: [[enters, ratio]],
        level: [[enters, 0], ...level.slice(0, -1), ...fall(to, level.at(-1)[1], tail)],
        pan: grid.map((way) => [from + way * length, place(way)]),
        behind: grid.map((way) => [from + way * length, behind(way)]),
      });
    });
    blooms.forEach((ratio, i) => {
      const way = (i + 0.5) / blooms.length;
      const time = from + way * length;
      if (time < clock.from) return;
      const at = this.#panner(place(way));
      at.connect(group.in);
      this.#behind(group, at, behind(way));
      const loud = bloom * (ratio / 3) ** -0.4;
      this.#tone(group, ratio, { start: clock.when(time), attack: swell, gain: loud, tail: fade, destination: at });
    });
  }

  /** The plane goes through: one tone splits into two, left and right, equally far from it. */
  #forgeMirror({ group, clock }, { from, to }) {
    const { note, images, gain, pan, tail } = TONE.training.forge.mirror;
    images.forEach((image, i) => {
      this.#line(group, clock, this.#glass, {
        pitch: ease([mix(from, to, 0.35), to], note, image, true),
        level: [...ease([from, mix(from, to, 0.5)], 0, gain), ...fall(to, gain, tail)],
        pan: ease([mix(from, to, 0.35), to], 0, i ? pan : -pan),
      });
    });
  }

  /** The last thread between the halves stretches; that it breaks is one of the events. */
  #forgeThread({ group, clock }, { from, snap }) {
    const { from: low, to: high, gain } = TONE.training.forge.thread;
    this.#line(group, clock, this.#bow, {
      pitch: ease([from, snap], low, high, true),
      level: [...ease([from, mix(from, snap, 0.8)], 0, gain), ...fall(snap, gain, 0.12)],
      pan: [[from, 0]],
    });
  }

  /** The few events that are heard by themselves, chosen by what matters, with room around each. */
  *#forgeEvents({ group, clock, activity, quiet }, { firsts, hits, turns, locks, stands, thread }) {
    const { room, voices, hit, drop, glint, thread: { answer } } = TONE.training.forge;
    const wanted = [
      ...firsts.map((event, i) => ({ ...event, kind: 'hit', weight: 10, notes: [voices[i]], loud: hit.first })),
      ...stands.map(({ time }, i) => ({ time, kind: 'settle', weight: 9, grown: i / Math.max(1, stands.length - 1) }))
        .filter(({ time }) => time < quiet),
      ...hits.slice(firsts.length).map((event) => {
        const { strong = 0.5 } = event;
        return { ...event, kind: strong >= hit.strong ? 'hit' : 'drop', weight: 2 + 3 * strong, loud: mix(0.7, 1, strong) };
      }),
      ...turns.map((event) => {
        const size = clamp(event.size ?? 0.5);
        return { ...event, kind: 'drop', weight: 1.5 + 2 * size, loud: mix(drop.small, 1, size) };
      }),
      ...locks.map((event) => ({ ...event, kind: 'drop', weight: 1, loud: drop.small })),
    ];
    if (thread) wanted.push({ time: thread.snap, kind: 'hit', weight: 9.5, notes: answer, loud: hit.snap });
    // Among equals a fixed order that has nothing to do with time.
    wanted.forEach((event, i) => (event.weight += 0.3 * hash(i, 291)));
    wanted.sort((a, b) => b.weight - a.weight);
    const chosen = [];
    for (const event of wanted) {
      const gap = mix(...room, activity(event.time));
      if (chosen.every(({ time }) => Math.abs(time - event.time) >= gap)) chosen.push(event);
    }
    chosen.sort((a, b) => a.time - b.time);
    yield;

    const drops = this.#dropBank();
    let step = 2;
    for (const [i, event] of chosen.entries()) {
      if (i % 6 === 5) yield;
      const { time, kind, loud, grown, x = (i & 1 ? 1 : -1) * hash(i, 292) } = event;
      // A melody in small steps that turns round at both ends.
      step += [-1, 1, -2, 1, -1, 2][Math.floor(6 * hash(i, 293))];
      if (step < 0 || step >= drops.length) step = clamp(step, 0, drops.length - 1) + (step < 0 ? 1 : -1);
      if (time < clock.from) continue;
      const pan = drop.pan * clamp(x, -1, 1);
      if (kind !== 'settle') {
        // One of each few, but not always the same one.
        const isGlass = i % glint.every === Math.floor(glint.every * hash(Math.floor(i / glint.every), 294));
        const ratio = event.notes?.[0] ?? drop.notes[step];
        this.#glint({ group, clock }, time, { ratio, loud, pan, isGlass, airy: isGlass || kind === 'hit', seed: i });
      }
      if (kind === 'drop') {
        const place = this.#strike(group, clock, time, drops[step], { rate: 1, gain: drop.gain * loud, pan });
        if (hash(i, 295) < 0.4) this.#behind(group, place, TONE.around.rear.drop);
      }
      else if (kind === 'settle') this.#forgeSettle({ group, clock }, time, grown);
      else {
        const { felt, rate, tone, attack, tail } = hit;
        const notes = event.notes ?? [drop.notes[step]];
        this.#strike(group, clock, time, this.#felt, { rate, gain: felt * loud, pan });
        notes.forEach((ratio, k) => {
          const place = this.#panner(notes.length > 1 ? (k ? 0.7 : -0.7) : pan);
          place.connect(group.in);
          this.#tone(group, ratio, { start: clock.when(time) + 0.02, attack, gain: tone * loud, tail, destination: place });
        });
      }
    }
    yield;
  }

  /** The light above a touch or a drop. */
  #glint({ group, clock }, time, { ratio, loud, pan, isGlass, airy, seed }) {
    const { from, tone, attack, tail, glass, air, low, high } = TONE.training.forge.glint;
    const start = clock.when(time);
    const overtone = ratio * 2 ** Math.ceil(Math.log2(from / ratio));
    const place = this.#panner(-0.8 * pan);
    place.connect(group.in);
    this.#tone(group, overtone, { start: start + 0.02, attack, gain: tone * loud, tail, destination: place });
    if (isGlass) this.#strike(group, clock, time, this.#touch, { rate: overtone / 8, gain: glass * loud, pan });
    if (!airy) return;
    this.#breathe(group, { start, top: start + 0.12, tail: 0.3, from: low, to: high, gain: air * loud, pan, seed: 330 + seed });
  }

  /** A figure stands: something deep and soft comes to rest. */
  #forgeSettle({ group, clock }, time, grown) {
    const { notes, gain, attack, tail } = TONE.training.forge.settle;
    for (const ratio of notes) {
      this.#tone(group, ratio, {
        start: clock.when(time), attack, gain: mix(...gain, grown) * (0.5 / ratio) ** 0.5,
        tail: tail * mix(1, 1.4, grown), destination: group.in,
      });
    }
  }

  /** The sun lights: the third at last, on the deepest ground, and the light runs back through the network. */
  #lightSun(start, strength, score) {
    const { strings, third, thirdGain, glass, gain, bells, impact, bright, tail, back } = TONE.training.forge.sun;
    const group = this.#group(this.#courses, start, mix(0.6, 1, strength));
    const colour = third[score < 0 ? 1 : 0];
    this.#sub(this.#courses, start, TONE.sub.sun);
    this.#behind(group, group.in, TONE.around.rear.sun);
    this.#sample(group, this.#impact, start, 0.75, impact, this.#centred(group, TONE.around.centre.sun));
    this.#strings(group, [...strings, [colour, thirdGain]], {
      start, turn: start + 0.1, full: start + 1.1, tail, gain, dark: 160, bright: score < 0 ? 0.7 * bright : bright,
    });
    this.#arpeggio(group, [...glass, 2 * colour], { start: start + 0.03, step: 0.08, attack: 0.3, tail, gain: bells });
    const clock = { from: 0, when: (seconds) => start + seconds };
    this.#line(group, clock, this.#glass, {
      pitch: ease([back.from, back.to], ...back.notes, true),
      level: [...ease([0, back.from + 0.3], 0, back.gain), ...fall(back.to, back.gain, back.tail)],
      pan: ease([back.from, back.to], 0.9, -0.7),
    });
  }

  /** A wide chord that stands; its voices go round the listener. */
  #turnAbove(start, length, strength, from, given = []) {
    const { notes, gain, tilt, attack, tail, period, wide, behind, dark, bright, drop, high } = TONE.training.above;
    const open = (time) => mix(dark, bright, smoothstep(0, attack, time));
    const { group, clock, filter, rear } = this.#swept(start, strength, from, open, length);
    // In six channels every voice goes round, and slowly the whole of them too.
    const turned = (angle) => 0.5 - 0.5 * Math.cos(angle);
    const behindAt = (time, own) => TONE.around.circle * (0.4 * turned(own) + 0.6 * turned((2 * Math.PI * time) / period));
    notes.forEach((ratio, i) => {
      const round = (time) => 2 * Math.PI * (time / period + i / notes.length);
      const loud = gain * Math.min(1.4, ratio ** -tilt);
      const level = (time) => loud * smoothstep(0, attack, time) * (1 - behind * (0.5 - 0.5 * Math.cos(round(time))));
      const grid = Array.from({ length: Math.ceil(length / 0.4) }, (_, k) => 0.4 * k);
      // It goes on round while it dies away.
      const later = Array.from({ length: Math.ceil((SILENT * tail) / 0.4) }, (_, k) => length + 0.4 * k);
      this.#line(group, clock, ratio < 2 ? this.#string : this.#bow, {
        pitch: [[0, ratio * (1 + 0.002 * (hash(i, 301) - 0.5))]],
        level: [...grid.map((time) => [time, level(time)]), ...fall(length, level(length), tail)],
        pan: [...grid, ...later].map((time) => [time, wide * Math.sin(round(time))]),
        into: filter,
        behind: [...grid, ...later].map((time) => [time, behindAt(time, round(time))]),
        behindInto: rear,
      });
    });
    const drops = this.#dropBank();
    given.forEach(({ at, x = 0 }, i) => {
      const note = drops.length - 1 - Math.floor(high * hash(i, 302));
      this.#strike(group, clock, at, drops[note], { rate: 1, gain: drop, pan: 0.8 * clamp(x, -1, 1) });
      if (at < from) return;
      const ratio = TONE.training.forge.drop.notes[note];
      this.#glint({ group, clock }, at, { ratio, loud: 0.8, pan: 0.8 * x, isGlass: i % 2 === 0, airy: false, seed: i });
    });
  }

  /** From the galaxy to a name, and to nothing. */
  #sayName(start, strength, from, { arrivals = [], great, narrow, letters = [], stands, leaves, light }) {
    const name = TONE.training.name;
    const [folds, folded] = narrow;
    const rises = (time) => smoothstep(great[0] - 3, great[0], time) * (1 - smoothstep(folds, folded, time));
    const open = (time) => mix(mix(name.dark, name.bright, smoothstep(0, name.attack, time)), name.full, rises(time));
    const { group, clock, filter, rear } = this.#swept(start, strength, from, open, folded);
    const end = folded + 0.4;
    const grid = Array.from({ length: Math.ceil(end / name.every) }, (_, i) => i * name.every);
    // As it becomes smaller it turns faster.
    let angle = 0;
    const turns = grid.map((time) => {
      angle += (2 * Math.PI * name.every * mix(1, name.faster, smoothstep(folds, folded, time))) / name.period;
      return angle;
    });
    const wide = (time) => 1 - smoothstep(folds, folded, time);
    const { notes } = name;
    notes.forEach((ratio, i) => {
      const own = (k) => turns[k] + (2 * Math.PI * i) / notes.length;
      const loud = name.gain * Math.min(1.4, ratio ** -name.tilt);
      // All of them on one note would be far louder than the chord was.
      const chord = (time) => loud * smoothstep(0, name.attack, time) * mix(1, name.great, rises(time));
      const level = (time) => mix(name.light / notes.length, chord(time), wide(time));
      const back = (k) => TONE.around.circle * wide(grid[k]) * (0.5 - 0.2 * Math.cos(own(k)) - 0.3 * Math.cos(turns[k]));
      this.#line(group, clock, ratio < 2 ? this.#string : this.#bow, {
        pitch: [[0, ratio], ...ease([folds, folded], ratio, name.point, true)],
        level: [...grid.map((time) => [time, level(time)]), ...fall(end, level(end), 0.5)],
        pan: grid.map((time, k) => [time, name.wide * wide(time) * Math.sin(own(k))]),
        into: filter,
        behind: grid.map((time, k) => [time, back(k)]),
        behindInto: rear,
      });
    });

    // The one light, which breathes a little and is there to the end.
    const [dims, dark] = light;
    const held = Array.from({ length: Math.ceil(dims - folded) }, (_, i) => folded + i);
    const point = this.#centred(group, 0.6);
    const lamp = this.#gain(0);
    const source = this.#oscillator(this.#glass, TONE.root * name.point);
    this.#follow(lamp.gain, [
      ...ease([mix(folds, folded, 0.6), folded - 0.1], 0, name.light),
      ...held.map((time) => [time, name.light * (1 - name.breath * (0.5 - 0.5 * Math.cos((2 * Math.PI * (time - folded)) / 6)))]),
      ...ease([dims, dark], 0.8 * name.light, 0),
    ], clock);
    chain(source, lamp, point);
    this.#play(group, source, clock.when(mix(folds, folded, 0.6)), clock.when(dark));

    const drops = this.#dropBank();
    arrivals.forEach(({ at, x = 0 }, i) => {
      if (at < from) return;
      const note = drops.length - 1 - Math.floor(name.high * hash(i, 302));
      this.#strike(group, clock, at, drops[note], { rate: 1, gain: name.drop, pan: 0.8 * clamp(x, -1, 1) });
      const ratio = TONE.training.forge.drop.notes[note];
      this.#glint({ group, clock }, at, { ratio, loud: 0.8, pan: 0.8 * x, isGlass: i % 2 === 0, airy: false, seed: i });
    });
    const how = name.letters;
    letters.forEach(({ at, x = 0 }, i) => {
      if (at < from) return;
      const place = this.#panner(0.7 * clamp(x, -1, 1));
      place.connect(group.in);
      const ratio = how.notes[i % how.notes.length];
      this.#tone(group, ratio, {
        start: clock.when(at), attack: how.attack, gain: how.gain * ratio ** -0.3, tail: how.tail, destination: place,
      });
    });

    if (stands >= from) {
      const { strings, glass, gain, bells, bright, tail } = name.stands;
      const at = clock.when(stands);
      const word = this.#group(this.#courses, at, mix(0.6, 1, strength));
      this.#behind(word, word.in, TONE.around.rear.end);
      this.#sub(this.#courses, at, TONE.sub.name);
      this.#strings(word, strings, { start: at, turn: at + 0.2, full: at + 1.2, tail, gain, dark: 160, bright });
      this.#arpeggio(word, glass, { start: at + 0.2, step: 0.3, attack: 0.35, tail, gain: bells });
    }

    const { count, gain, pitch, cutoff, bed } = name.leaves;
    this.#strew(group, clock, Array.from({ length: count }, (_, i) => {
      const way = ((i + 0.4 * hash(i, 311)) / count) ** 1.5;
      return {
        at: mix(...leaves, way), sound: pick(this.#grains, mix(...pitch, way) + 0.2 * (hash(i, 312) - 0.5)),
        pan: 0.5 * (2 * hash(i, 313) - 1), gain: gain * mix(1, 0.5, way),
      };
    }), cutoff);
    this.#bedLevel.gain.setTargetAtTime(0, clock.when(leaves[0]), bed);
  }

  /** One long movement down and inwards; no noise, nothing that rises. */
  #diveIn(start, length, strength, from) {
    const { notes, gain, tilt, far, bend, lean, dark, bright, wide, tail } = TONE.training.dive;
    const open = (time) => dark * (bright / dark) ** clamp(time / length) ** bend;
    const { group, clock, filter, rear } = this.#swept(start, strength, from, open, length);
    // It comes from in front, goes past, and closes around.
    const [first, past, last] = TONE.around.dive;
    const behind = [...ease([0, 0.75 * length], first, past), ...ease([0.76 * length, length], past, last)];
    if (from < length) this.#subSwell(this.#courses, start, length, clock, TONE.sub.dive);
    const grid = Array.from({ length: 32 }, (_, k) => (length * k) / 32);
    notes.forEach(([high, neighbour, low], i) => {
      const loud = gain * Math.min(1.5, low ** -tilt);
      for (const side of [-1, 1]) {
        const part = (side > 0) === (i % 2 > 0) ? 1 : 0.5;
        const detune = 1 + 0.0016 * side * mix(0.5, 1, hash(i, 311));
        // The last step sets in while the first is still under way, so that nothing stops in between.
        const pitch = (way) => high * (neighbour / high) ** smoothstep(0, 1, way) * (low / neighbour) ** smoothstep(lean, 1, way);
        this.#line(group, clock, low < 1 ? this.#string : this.#bow, {
          pitch: [...grid, length].map((time) => [time, detune * pitch(time / length)]),
          level: [
            [0, 0],
            ...grid.slice(1).map((time) => {
              const way = time / length;
              return [time, part * loud * smoothstep(0, 1.2, time) * mix(far, 1, way ** bend)];
            }),
            ...fall(length, part * loud, tail),
          ],
          pan: [...grid, length].map((time) => [time, side * wide * mix(1, 0.1, (time / length) ** bend)]),
          into: filter,
          behind,
          behindInto: rear,
        });
      }
    });
  }

  /** A group whose tones go through one filter; `open` tells its frequency at a time. */
  #swept(start, strength, from, open, length) {
    const clock = { from, when: (seconds) => start + Math.max(0, seconds - from) };
    const group = this.#group(this.#courses, start, mix(0.5, 1, strength));
    if (from > 0) {
      group.out.gain.setValueAtTime(0, start);
      group.out.gain.setTargetAtTime(group.level, start, 0.15);
    }
    const points = Array.from({ length: 25 }, (_, i) => [(length * i) / 24, open((length * i) / 24)]);
    const [filter, rear] = [group.in, group.back].map((way) => {
      if (!way) return undefined;
      const node = this.#filter('lowpass', open(0), 0.4);
      node.connect(way);
      this.#follow(node.frequency, points, clock);
      return node;
    });
    return { group, clock, filter, rear };
  }

  /**
   * One long movement of tones, grains and air at once; `course` is one of those
   * in TONE.training. `given` [{ at, x, strength }] are its first grains; from
   * the last of them on their number grows as it began.
   */
  #travel(start, length, strength, from, course, given = []) {
    const { notes, tone, enter, attack, bend, tail, rate, grain, pitch, stray, cutoff, air, breath, wide } = course;
    const { bank = 'grains', close = [0, 0] } = course;
    const clock = { from, when: (seconds) => start + Math.max(0, seconds - from) };
    const group = this.#group(this.#courses, start, mix(0.5, 1, strength), this.#close);
    if (from > 0) {
      const fader = group.out.gain;
      fader.setValueAtTime(0, start);
      fader.setTargetAtTime(group.level, start, 0.05);
    }
    const open = (part, way) => (part > 0 ? 1 - smoothstep(1 - part, 1, way) : 1);
    // Points on the way from one value to another; everything has arrived a little before the end.
    const along = (value, since = 0) =>
      Array.from({ length: 24 }, (_, i) => [(length * i) / 24, value(Math.min(1, i / 22) ** bend, i / 24)])
        .filter(([seconds]) => seconds > since);
    const glide = ([a, b]) => along((k) => a * (b / a) ** k, -1);
    const swell = ([a, b], since, scale) => {
      const level = (seconds, way) => scale * mix(a, b, way) * smoothstep(0, attack, seconds - since) * open(close[0], way);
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
          behind: TONE.around.rear.course,
        });
      }
    });

    for (const side of [-1, 1]) {
      this.#wind(group, clock, {
        note: glide(air),
        level: swell(breath, 0, 1),
        pan: along((k) => 0.8 * side * mix(...wide, k), -1),
        seed: 171 + side,
        behind: TONE.around.rear.course,
      });
    }

    const firsts = given.filter(({ at }) => at >= 0 && at <= length).sort((one, two) => one.at - two.at);
    const since = firsts.at(-1)?.at ?? 0;
    const began = firsts.length > 3 ? clamp(3 / (since - firsts.at(-4).at + 1e-3), 0.5, 0.8 * rate[1]) : rate[0];
    // From here their number grows or dwindles by the same factor every second.
    const left = length - since;
    const growth = Math.log(rate[1] / began);
    const count = Math.floor((left * (rate[1] - began)) / growth);
    const moments = firsts.concat(Array.from({ length: Math.max(0, count) }, (_, i) => {
      const k = i + (firsts.length ? 1 : 0) + 0.6 * hash(i, 172);
      return { at: since + (left * Math.log(1 + (k * growth) / (left * began))) / growth };
    }).filter(({ at }) => at <= length));
    const sounds = this.#bank(bank);
    const hits = moments.map(({ at, x, strength: much = 1 }, i) => {
      const way = at / length;
      return {
        at,
        sound: pick(sounds, mix(...pitch, way) + stray * (hash(i, 173) - 0.5)),
        pan: x === undefined ? (i & 1 ? 1 : -1) * mix(...wide, way) * mix(0.1, 0.95, hash(i, 174)) : 0.9 * clamp(x, -1, 1),
        gain: mix(...grain, way) * mix(0.5, 1, hash(i, 175)) * mix(0.4, 1, clamp(much)) * open(close[1], way),
        rear: TONE.around.points * smoothstep(0, 0.35, way) * hash(i, 176),
      };
    });
    this.#strew(group, clock, hits, cutoff);
  }

  /** Short sounds from low to high. */
  #bank(name) {
    if (name === 'locks') return [...this.#clicks, ...this.#ticks];
    if (name === 'felts') return (this.#felts ??= makeFelts(this.context.sampleRate, TONE.training.felts));
    return this.#grains;
  }

  #dropBank() {
    return (this.#drops ??= makeDrops(this.context.sampleRate, TONE.training.forge.drop).map((data) => this.#buffer(data)));
  }

  #pluckBank() {
    return (this.#plucks ??= makePlucks(this.context.sampleRate, TONE.search.try.notes).map((data) => this.#buffer(data)));
  }

  /** Air whose pitch (Hz), `level` and `pan` run through points [seconds, value]. */
  #wind(group, clock, { note, level, pan, seed, behind = 0 }) {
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
    chain(source, band, gain, place, group.in);
    if (behind) this.#behind(group, place, behind, clock);
    this.#play(group, source, clock.when(level[0][0]), clock.when(last), hash(seed, 41) * this.#air.duration);
  }

  /** The first star: the note of the opening's point. */
  #lightStar(start, strength) {
    const { note, bell, gain, tail } = TONE.training.star;
    this.#leaveCourses(start, TONE.training.room.stop);
    const group = this.#group(this.#tunes, start, mix(0.5, 1, strength));
    this.#sample(group, this.#touch, start, note / 4, bell, group.in);
    this.#tone(group, note, { start, attack: 0.05, gain, tail, destination: group.in });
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
        destination: [group.in, group.left, group.right][i % 3],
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
    place.connect(group.in);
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
        destination: side > 0.35 ? group.left : side < -0.35 ? group.right : group.in,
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
    this.#sample(group, this.#touch, when(PHASE.score + 0.05), bell, scoreGain * calm, group.in);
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
    level.connect(group.in);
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
  morph: (sound, { time, seconds, fromHidden, toHidden, deep, bass }) =>
    sound.morph(time, seconds, fromHidden, toHidden, deep, bass),
  search: (sound, event) => sound.search(event),
  training: (sound, event) => sound.training(event),
  end: (sound, { time }) => sound.end(time),
  mute: (sound, { time, on }) => sound.mute(on, time),
};

/**
 * Renders [{ type, time, ...arguments of that method }] to a stereo AudioBuffer.
 * Those of the scenes are called 'search.fold', 'training.step' and so on. With
 * `channels` 6 it is a 5.1 mix.
 */
export async function renderSoundtrack(events, seconds, sampleRate = 48000, { channels = 2 } = {}) {
  const context = new OfflineAudioContext(channels, Math.ceil(seconds * sampleRate), sampleRate);
  const sound = new Sound(context);
  sound.output.connect(context.destination);
  for (const event of [...events].sort((a, b) => a.time - b.time)) {
    const [name, type] = event.type.split('.');
    if (!Object.hasOwn(PLAY, name)) throw new Error(`Unknown sound event: ${event.type}`);
    PLAY[name](sound, { ...event, type });
  }
  return context.startRendering();
}

/** A WAV file, 24-bit PCM, of one, two or six channels (L R C LFE Ls Rs). */
export function toWav(audioBuffer) {
  const { numberOfChannels, length, sampleRate } = audioBuffer;
  const frame = 3 * numberOfChannels;
  const size = length * frame;
  // More than two channels have to be named, in a longer header.
  const isWide = numberOfChannels > 2;
  const head = isWide ? 68 : 44;
  const file = new ArrayBuffer(head + size + (size & 1));
  const view = new DataView(file);
  const text = (at, word) => {
    for (let i = 0; i < word.length; i++) view.setUint8(at + i, word.charCodeAt(i));
  };
  text(0, 'RIFF');
  view.setUint32(4, file.byteLength - 8, true);
  text(8, 'WAVEfmt ');
  view.setUint32(16, isWide ? 40 : 16, true);
  view.setUint16(20, isWide ? 0xfffe : 1, true);
  view.setUint16(22, numberOfChannels, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * frame, true);
  view.setUint16(32, frame, true);
  view.setUint16(34, 24, true);
  if (isWide) {
    view.setUint16(36, 22, true);
    view.setUint16(38, 24, true);
    view.setUint32(40, 0x60f, true); // front left and right, centre, LFE, side left and right
    // The format's name: PCM.
    [1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71].forEach((x, i) => view.setUint8(44 + i, x));
  }
  text(head - 8, 'data');
  view.setUint32(head - 4, size, true);

  const bytes = new Uint8Array(file, head);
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
