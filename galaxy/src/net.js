// The engine's network, number for number: reads the file formats 2 and 3
// (docs/netformat.md), evaluates a position with the engine's own integers
// and tells what flows through every connection of scene.js.

import { edgeBlocks, nodeIds } from './scene.js';

const HEADER = 64;
/** Bit of the inputs' word: a table of so many bytes behind the header says who answers (docs/netformat.md). */
const HAS_TABLE = 1 << 12;
const TABLE = 64;
/** Only with a table: rows that no board can ask are not in the file, and the table says how long the network is. */
const IS_LEAN = 1 << 13;
const LENGTH = HEADER + 44;
/** The kinds of board a network answers for, by byte 4 of its table: without queen and rook, with a rook alone, with a queen. */
const KINDS = [[1, 1, 1], [0, 0, 1], [1, 1, 0], [1, 0, 0], [0, 1, 0]];
const RING1 = 16;
const RING2 = 32;
const THREAT_SET = 2;
const PAIR_BIT = 1 << 8;
/** The engine keeps evaluations below its mate scores. */
const LIMIT = 32000 - 128 - 1;
/** An activation of 1 (127) times a last weight of 1 (1024) times the output scale's 1024ths. */
const UNIT = BigInt(127 * 1024 * 1024);

const PAWN = 0;
const ROOK = 3;
const QUEEN = 4;
const KING = 5;
const PIECE = 0;
const THREAT = 1;
const PAIR = 2;
const KIND_NAMES = ['piece', 'threat', 'pair'];

// ---- Threat inputs (docs/threats-v2.md) ----

/** Which piece types each type may have as its target, bit 0 for pawns. */
const TARGETS = [0b01010, 0b11111, 0b01111, 0b01111, 0b11111];

const DIAGONAL = [[1, 1], [1, -1], [-1, 1], [-1, -1]];
const STRAIGHT = [[1, 0], [-1, 0], [0, 1], [0, -1]];
/** Kinds of reach: pawn going up, pawn going down, knight, bishop, rook, queen. */
const STEPS = [
  [[-1, 1], [1, 1]],
  [[-1, -1], [1, -1]],
  [[1, 2], [2, 1], [2, -1], [1, -2], [-1, -2], [-2, -1], [-2, 1], [-1, 2]],
  DIAGONAL,
  STRAIGHT,
  [...STRAIGHT, ...DIAGONAL],
];

/** LINES[kind][square]: the squares reached on an empty board, line by line, nearest first. */
const LINES = STEPS.map((steps, kind) =>
  Array.from({ length: 64 }, (_, sq) => {
    if (kind < 2 && (sq < 8 || sq >= 56)) return [];
    return steps.map(([df, dr]) => {
      const line = [];
      let file = (sq & 7) + df;
      let rank = (sq >> 3) + dr;
      while (file >= 0 && file < 8 && rank >= 0 && rank < 8) {
        line.push(rank * 8 + file);
        if (kind < 3) break;
        file += df;
        rank += dr;
      }
      return line;
    });
  }),
);

/** Every (from, to) a kind of piece can reach, numbered in the order of from, then to. */
const REACH = LINES.map((squares) => {
  const number = new Uint16Array(64 * 64);
  let size = 0;
  squares.forEach((lines, from) => {
    for (const to of lines.flat().sort((a, b) => a - b)) number[from * 64 + to] = size++;
  });
  return { number, size };
});

/** Attackers and targets as a view sees them: own pawn to queen 0-4, the opponent's 5-9. */
const kindOf = (seen) => (seen % 5 === 0 ? seen / 5 : (seen % 5) + 1);

/** First feature of each [attacker * 10 + target], and the number of features. */
const PAIR_BASE = new Int32Array(100);
let threatFeatures = 0;
for (let attacker = 0; attacker < 10; attacker++) {
  for (let target = 0; target < 10; target++) {
    PAIR_BASE[attacker * 10 + target] = threatFeatures;
    if ((TARGETS[attacker % 5] >> target % 5) & 1) threatFeatures += REACH[kindOf(attacker)].size;
  }
}

/**
 * Numbers the pairs of pawn squares at most one file and `ranks` ranks apart,
 * lower square first. The table is filled both ways round, -1 for no pair.
 */
function pawnPairs(ranks) {
  const number = new Int16Array(64 * 64).fill(-1);
  let count = 0;
  for (let a = 8; a < 56; a++) {
    for (let b = a + 1; b < 56; b++) {
      if (Math.abs((a & 7) - (b & 7)) > 1 || (b >> 3) - (a >> 3) > ranks) continue;
      number[a * 64 + b] = number[b * 64 + a] = count++;
    }
  }
  return { number, count };
}

// ---- The file ----

/** For each row its place among those that a lean file has: the rows of which `asked` is true. */
function placesOf(asked) {
  let count = 0;
  return { places: Int32Array.from(asked, (there) => (there ? count++ : -1)), count };
}

/**
 * The rows that a network in the lean form has: those that some board of its
 * can ask (docs/netformat.md). Its own king stands on files a to d and in the
 * row's bucket, no pawn that is a target on the first or the last rank, of two
 * pieces of one type only the one on the lower square counts, and there may be
 * no queens, or no queens and rooks. Pawns keep their piece rows on all ranks.
 */
function askedRows(kingBuckets, inputBuckets, kinds) {
  const gone = (type) => (type === QUEEN && !kinds[2]) || (type === ROOK && !kinds[1] && !kinds[2]);
  const pieces = Array.from({ length: inputBuckets * 768 }, (_, row) => {
    const type = Math.floor((row % 384) / 64);
    if (type !== KING || row % 768 >= 384) return !gone(type);
    return (row & 7) < 4 && kingBuckets[((row & 63) >> 3) * 4 + (row & 7)] === Math.floor(row / 768);
  });
  const threats = [];
  for (let attacker = 0; attacker < 10; attacker++) {
    for (let target = 0; target < 10; target++) {
      const [type, hit] = [attacker % 5, target % 5];
      if (!((TARGETS[type] >> hit) & 1)) continue;
      LINES[kindOf(attacker)].forEach((lines, from) => {
        for (const to of lines.flat().sort((a, b) => a - b)) {
          threats.push(!gone(type) && !gone(hit) && (hit !== PAWN || (to >= 8 && to < 56)) && (hit !== type || to > from));
        }
      });
    }
  }
  return [placesOf(pieces), placesOf(threats)];
}

/**
 * Reads a network file. The weights are views into `arrayBuffer`, in file
 * order; every block of the format starts at a multiple of four bytes, and
 * both the file and all current machines are little-endian.
 *
 * A file may hold several networks of one shape, each for some of the boards.
 * Then this is the one for the most men, with all of them in `parts` and in
 * `answers` which of them is asked, by the kind of board (KINDS) and its men;
 * the functions below take the one that the engine asks about their board.
 */
export function parseNet(arrayBuffer) {
  if (arrayBuffer.byteLength < HEADER) throw new Error('not a MoruMori network file');
  const [, version, ...words] = new Uint32Array(arrayBuffer, 0, HEADER / 4);
  const inputs = version === 3 ? words[12] : 0;
  const tabled = (inputs & HAS_TABLE) !== 0;
  if (tabled && arrayBuffer.byteLength < HEADER + TABLE) throw new Error('the network file is cut short');
  const borders = tabled ? [] : [16, 21, 26].map((bit) => (inputs >>> bit) & 31).filter((men) => men);
  const count = tabled ? new Uint8Array(arrayBuffer)[HEADER + 1] : borders.length + 1;
  const lean = tabled && (inputs & IS_LEAN) !== 0;
  const parts = [];
  let start = 0;
  for (let i = 0; i < count; i++) {
    const front = !lean || start + HEADER + TABLE <= arrayBuffer.byteLength;
    const size = !lean ? arrayBuffer.byteLength / count : front ? new DataView(arrayBuffer).getUint32(start + LENGTH, true) : 0;
    if (size % 4 || size < HEADER || start + size > arrayBuffer.byteLength) throw new Error('the network file is cut short');
    parts.push(parseOne(arrayBuffer, start, size, i ? 0 : borders.length));
    start += size;
  }
  if (!count || start !== arrayBuffer.byteLength) throw new Error('the network file has another length than its networks');
  if (parts.some((part) => part.lean !== lean)) throw new Error('the networks of the file are not of one form');
  if (parts.some(({ table }) => (tabled ? table?.[1] !== count : table))) throw new Error('the networks of the file do not agree how many they are');
  const answers = [0, 1, 2].map((kind) => Array.from({ length: 33 }, (_, men) => {
    if (!tabled) return borders.filter((border) => men >= border).length;
    const asked = parts.flatMap(({ table }, i) => (KINDS[table[4]]?.[kind] && men >= table[2] && men <= table[3] ? i : []));
    if (men >= 2 && asked.length !== 1) throw new Error(`${asked.length} networks of the file answer for some boards with ${men} men`);
    return asked[0];
  }));
  return count === 1 ? parts[0] : { ...parts[answers[2][32]], parts, answers };
}

/** How many men stand on a board, and whether queens and rooks are among them, no matter whose. */
function menOf(board) {
  const seen = { men: 0, queen: false, rook: false };
  for (let sq = 0; sq < 64; sq++) {
    if (board[sq] < 0) continue;
    seen.men++;
    seen.queen ||= board[sq] % 6 === 4;
    seen.rook ||= board[sq] % 6 === 3;
  }
  return seen;
}

/** The network that the engine asks about a board. */
export function netFor(net, board) {
  if (!net.parts) return net;
  const { men, queen, rook } = menOf(board);
  return net.parts[net.answers[queen ? 2 : Number(rook)][men]];
}

/** The network for the most men, whatever stands on the board. */
export const netForMany = (net) => net.parts?.[net.answers[2][32]] ?? net;

/** The network of `length` bytes at `start`, whose header has the borders of `more` behind it. */
function parseOne(arrayBuffer, start, length, more) {
  const end = start + length;
  const header = new Uint32Array(arrayBuffer, start, HEADER / 4);
  if (header[0] !== 0x414e474d) throw new Error('not a MoruMori network file');
  const version = header[1];
  if (version !== 2 && version !== 3) throw new Error(`network file format ${version} is not supported (2 and 3 are)`);
  const deep = version === 3;
  const hidden = header[2];
  const inputBuckets = header[3];
  const outputBuckets = header[4] & 0xffff;
  const ring1 = header[4] >>> 16 || RING1;
  const outScale = header[13];
  if (!hidden || hidden % 16 || !inputBuckets || !outputBuckets || !outScale) throw new Error('network header is damaged');
  if (ring1 !== RING1) throw new Error(`a first layer of ${ring1} neurons is not supported (${RING1} is)`);

  const inputs = deep ? header[14] : 0;
  const threatSet = inputs & 0xff;
  const pairs = (inputs & PAIR_BIT) !== 0;
  const ranks = (inputs >>> 9) & 7;
  const lean = (inputs & IS_LEAN) !== 0;
  if ((threatSet !== 0 && threatSet !== THREAT_SET) || inputs >>> 14 & (more ? 3 : -1) || ranks > 5 || (pairs ? !threatSet : ranks)
    || (lean && !(threatSet && inputs & HAS_TABLE))) {
    throw new Error(`unknown kind of network inputs (0x${inputs.toString(16)})`);
  }
  const rowWidth = threatSet ? header[15] || hidden : 0;
  if (rowWidth > hidden) throw new Error('network threat rows are wider than the network');

  // The output layers for each number of men, without a queen and with one.
  const table = inputs & HAS_TABLE ? new Uint8Array(arrayBuffer, start + HEADER, TABLE) : null;
  if (table && table[0] !== 1 && table[0] !== 2) throw new Error(`a network table of version ${table[0]} is not supported (1 and 2 are)`);
  const layers = [0, 4].map((shift) => Array.from({ length: 33 }, (_, men) => {
    if (!table) return Math.min(Math.max(men - 2, 0) >> 2, outputBuckets - 1);
    return table[0] === 1 ? table[8 + men] : (table[8 + men] >> shift) & 15;
  }));
  if (layers.flat().some((layer) => layer >= outputBuckets)) throw new Error('the network names output layers that it does not have');

  let at = start + HEADER + (table ? TABLE : 0);
  const take = (Type, count) => {
    const from = at;
    at += count * Type.BYTES_PER_ELEMENT;
    if (at > end) throw new Error('the network file is cut short');
    return new Type(arrayBuffer, from, count);
  };

  const kingBuckets = new Uint8Array(arrayBuffer, start + 20, 32);
  const [pieces, threats] = lean ? askedRows(kingBuckets, inputBuckets, KINDS[table[4]] ?? KINDS[0])
    : [{ places: null, count: inputBuckets * 768 }, { places: null, count: threatFeatures }];

  const net = {
    version,
    lean,
    hidden,
    deep,
    inputBuckets,
    outputBuckets,
    rowWidth,
    pairs,
    kingBuckets,
    table,
    layers,
    /** Format 2: the unit of the output weights; format 3: centipawns per unit in 1024ths. */
    outScale,
    pieceRows: take(deep ? Int8Array : Int16Array, pieces.count * hidden),
    /** In the lean form the place of each row among those of the file. */
    piecePlaces: pieces.places,
    bias: take(Int16Array, hidden),
    heads: [],
    threatRows: null,
    threatPlaces: threats.places,
    pairRows: null,
    pairNumber: null,
  };
  if (deep) {
    for (let b = 0; b < outputBuckets; b++) {
      net.heads.push({
        mix: take(Int8Array, RING1 * hidden), // [neuron * hidden + product], the side to move's products first
        mixBias: take(Int32Array, RING1),
        deep: take(Int8Array, RING2 * 2 * RING1), // [neuron 2 * 32 + activation]
        deepBias: take(Int32Array, RING2),
        out: take(Int16Array, RING2),
        outBias: take(Int32Array, 1)[0],
      });
    }
  } else {
    // [star], the side to move's view first
    for (let b = 0; b < outputBuckets; b++) net.heads.push({ out: take(Int16Array, 2 * hidden), outBias: 0 });
    take(Int32Array, outputBuckets).forEach((bias, b) => (net.heads[b].outBias = bias));
  }
  if (rowWidth) net.threatRows = take(Int8Array, threats.count * rowWidth);
  if (pairs) {
    const { number, count } = pawnPairs(ranks || 5);
    net.pairNumber = number;
    net.pairRows = take(Int8Array, 4 * count * rowWidth);
  }
  if (at !== end) throw new Error(`the network has ${length} bytes, its header says ${at - start}`);
  return net;
}

// ---- The active inputs of a view ----

/** How a side sees the board: squares are `sq ^ flip`, its king on files a-d. */
function viewOf(net, colour, king) {
  const side = colour * 56;
  const mirror = ((king ^ side) & 7) >= 4 ? 7 : 0;
  const flip = side ^ mirror;
  return { flip, bucket: net.kingBuckets[((king ^ flip) >> 3) * 4 + ((king ^ flip) & 7)] };
}

/** Where the row of a piece on a square starts in `net.pieceRows`. */
function pieceRow(net, colour, { flip, bucket }, piece, sq) {
  const side = piece >= 6 ? 1 : 0;
  const row = bucket * 768 + (side ^ colour) * 384 + (piece % 6) * 64 + (sq ^ flip);
  return (net.piecePlaces?.[row] ?? row) * net.hidden;
}

/**
 * Calls each(kind, from, to, rows, start, width) for every active input of
 * `colour`'s view. Its weights are rows[start .. start + width], for the
 * first `width` stars. Pieces have `to` = -1. Only the board of the position
 * counts: no network that the page shows knows the castling rights.
 */
function eachInput(net, { board }, colour, each) {
  const { hidden, rowWidth } = net;
  const view = viewOf(net, colour, board.indexOf(colour * 6 + KING));
  const { flip } = view;

  for (let sq = 0; sq < 64; sq++) {
    if (board[sq] >= 0) each(PIECE, sq, -1, net.pieceRows, pieceRow(net, colour, view, board[sq], sq), hidden);
  }
  if (!rowWidth) return;

  for (let from = 0; from < 64; from++) {
    const piece = board[from];
    const type = piece % 6;
    if (piece < 0 || type === KING) continue;
    const side = piece >= 6 ? 1 : 0;
    const attacker = (side ^ colour) * 5 + type;
    const reach = REACH[kindOf(attacker)].number;
    const seenFrom = from ^ flip;
    for (const line of LINES[type === 0 ? side : type + 1][from]) {
      for (const to of line) {
        const target = board[to];
        if (target < 0) continue;
        const hit = target % 6;
        const seenTo = to ^ flip;
        // Two pieces of one type attack each other: only the one on the
        // lower square of the view counts.
        if ((TARGETS[type] >> hit) & 1 && (hit !== type || seenFrom < seenTo)) {
          const seen = ((target >= 6 ? 1 : 0) ^ colour) * 5 + hit;
          const feature = PAIR_BASE[attacker * 10 + seen] + reach[seenFrom * 64 + seenTo];
          each(THREAT, from, to, net.threatRows, (net.threatPlaces?.[feature] ?? feature) * rowWidth, rowWidth);
        }
        break;
      }
    }
  }
  if (!net.pairs) return;

  for (let a = 8; a < 56; a++) {
    if (board[a] !== 0 && board[a] !== 6) continue;
    const colourA = (board[a] === 6 ? 1 : 0) ^ colour;
    for (let b = a + 1; b < 56; b++) {
      if (board[b] !== 0 && board[b] !== 6) continue;
      const seenA = a ^ flip;
      const seenB = b ^ flip;
      const number = net.pairNumber[seenA * 64 + seenB];
      if (number < 0) continue;
      const colourB = (board[b] === 6 ? 1 : 0) ^ colour;
      const colours = seenA < seenB ? colourA * 2 + colourB : colourB * 2 + colourA;
      each(PAIR, a, b, net.pairRows, (number * 4 + colours) * rowWidth, rowWidth);
    }
  }
}

function addRow(sums, at, rows, start, width, factor) {
  for (let i = 0; i < width; i++) sums[at + i] += rows[start + i] * factor;
}

// ---- Evaluation ----

const clamp = (x, low, high) => (x < low ? low : x > high ? high : x);

/**
 * Evaluates a position; only its `board` and `stm` are read. In networks of
 * format 2 `prod`, `ring1`, `act1` and `act2` are null. `act1` holds the 16
 * squared activations of ring 1, then the 16 plain ones.
 */
export function evaluate(whole, position) {
  const { board, stm } = position;
  const net = netFor(whole, board);
  const { men, queen } = menOf(board);
  const bucket = net.layers[Number(queen)][men];

  const acc = [0, 1].map((colour) => {
    const sums = new Int32Array(net.bias);
    eachInput(net, position, colour, (kind, from, to, rows, start, width) => addRow(sums, 0, rows, start, width, 1));
    return sums;
  });
  const activity = { cp: 0, white: 0, bucket, acc, prod: null, ring1: null, act1: null, act2: null };
  const cp = net.deep ? deepScore(net, stm, activity) : directScore(net, stm, activity);
  activity.cp = clamp(cp, -LIMIT, LIMIT);
  activity.white = stm && activity.cp ? -activity.cp : activity.cp;
  return activity;
}

function directScore(net, stm, { bucket, acc }) {
  const { hidden, outScale } = net;
  const { out, outBias } = net.heads[bucket];
  let sum = 0;
  for (let colour = 0; colour < 2; colour++) {
    const values = acc[colour];
    const at = colour === stm ? 0 : hidden;
    for (let i = 0; i < hidden; i++) {
      const x = clamp(values[i], 0, 255);
      sum += x * x * out[at + i];
    }
  }
  // Both divisions round toward zero; everything stays far below 2^53.
  return Math.trunc(((Math.trunc(sum / 255) + outBias) * 400) / (255 * outScale)) + 0;
}

function deepScore(net, stm, activity) {
  const { hidden } = net;
  const half = hidden / 2;
  const head = net.heads[activity.bucket];

  const prod = activity.acc.map((values) => {
    const bytes = new Uint8Array(half);
    for (let i = 0; i < half; i++) {
      bytes[i] = (clamp(values[i], 0, 255) * clamp(values[half + i], 0, 255) + 256) >> 9;
    }
    return bytes;
  });

  const ring1 = new Int32Array(RING1);
  const act1 = new Uint8Array(2 * RING1);
  const [own, other] = [prod[stm], prod[stm ^ 1]];
  for (let n = 0; n < RING1; n++) {
    const at = n * hidden;
    let y = head.mixBias[n];
    for (let i = 0; i < half; i++) y += own[i] * head.mix[at + i] + other[i] * head.mix[at + half + i];
    ring1[n] = y;
    const z = clamp(y, -16383, 16383);
    act1[n] = Math.min((z * z + (1 << 18)) >> 19, 127);
    act1[RING1 + n] = clamp((y + 32) >> 6, 0, 127);
  }

  const act2 = new Uint8Array(RING2);
  let total = head.outBias + 16 * ring1[RING1 - 1];
  for (let n = 0; n < RING2; n++) {
    let y = head.deepBias[n];
    for (let i = 0; i < 2 * RING1; i++) y += act1[i] * head.deep[n * 2 * RING1 + i];
    act2[n] = clamp((y + 32) >> 6, 0, 127);
    total += act2[n] * head.out[n];
  }
  Object.assign(activity, { prod, ring1, act1, act2 });
  // This product can pass 2^53. BigInt division rounds toward zero.
  return Number((BigInt(total) * BigInt(net.outScale)) / UNIT);
}

// ---- What flows through the connections ----

/** Adds the unscaled value of every connection to `edges`, which holds zeros. */
function fillEdges(whole, position, activity, blocks, edges) {
  const { stm } = position;
  const net = netFor(whole, position.board);
  const { hidden } = net;
  const { bucket, acc, prod, ring1, act1, act2 } = activity;
  const head = net.heads[bucket];

  for (let colour = 0; colour < 2; colour++) {
    const first = blocks.input.offset + colour * hidden;
    eachInput(net, position, colour, (kind, from, to, rows, start, width) => {
      if (kind === PAIR) {
        addRow(edges, first + from * 2 * hidden, rows, start, width, 0.5);
        addRow(edges, first + to * 2 * hidden, rows, start, width, 0.5);
      } else {
        addRow(edges, first + from * 2 * hidden, rows, start, width, 1);
      }
    });
  }

  if (!net.deep) {
    for (let colour = 0; colour < 2; colour++) {
      const first = blocks.direct.offset + colour * hidden;
      const at = colour === stm ? 0 : hidden;
      for (let i = 0; i < hidden; i++) {
        const x = clamp(acc[colour][i], 0, 255);
        edges[first + i] = x * x * head.out[at + i];
      }
    }
    return;
  }

  const half = hidden / 2;
  for (let colour = 0; colour < 2; colour++) {
    const values = prod[colour];
    const pair = blocks.pair.offset + colour * hidden;
    const mix = blocks.mix.offset + colour * half * RING1;
    const at = colour === stm ? 0 : half;
    for (let i = 0; i < half; i++) {
      const x = values[i];
      if (x === 0) continue;
      edges[pair + i] = edges[pair + half + i] = x;
      for (let n = 0; n < RING1; n++) edges[mix + i * RING1 + n] = x * head.mix[n * hidden + at + i];
    }
  }
  for (let a = 0; a < RING1; a++) {
    for (let b = 0; b < RING2; b++) {
      const at = b * 2 * RING1 + a;
      edges[blocks.deep.offset + a * RING2 + b] = act1[a] * head.deep[at] + act1[RING1 + a] * head.deep[at + RING1];
    }
  }
  for (let n = 0; n < RING2; n++) edges[blocks.out.offset + n] = act2[n] * head.out[n];
  edges[blocks.out.offset + RING2] = 16 * ring1[RING1 - 1];
}

/** How tall the pieces of src/gl/pieces.js stand, pawn to king. */
export const PIECE_HEIGHTS = [0.62, 0.855, 0.927, 0.72, 1.056, 1.153];

/**
 * The values of all connections and nodes, in the numbering of scene.js, and
 * `lift`: how high above its square a connection leaves, the height of the piece.
 */
export function signal(net, position, activity, scale) {
  const { hidden } = net;
  const { blocks, count } = edgeBlocks(net);
  const edges = new Float32Array(count);
  fillEdges(net, position, activity, blocks, edges);
  for (const name in blocks) {
    const { offset, size } = blocks[name];
    const divisor = scale[name];
    if (size === 0 || divisor === 1) continue;
    for (let e = offset; e < offset + size; e++) edges[e] /= divisor;
  }

  const id = nodeIds(net);
  const nodes = new Float32Array(id.count);
  const lift = new Float32Array(64);
  for (let sq = 0; sq < 64; sq++) {
    const piece = position.board[sq];
    if (piece < 0) continue;
    nodes[id.square + sq] = 1;
    lift[sq] = PIECE_HEIGHTS[piece % 6];
  }
  for (let colour = 0; colour < 2; colour++) {
    const values = activity.acc[colour];
    for (let i = 0; i < hidden; i++) nodes[id.star + colour * hidden + i] = clamp(values[i] / 255, 0, 1);
    if (!net.deep) continue;
    const products = activity.prod[colour];
    for (let i = 0; i < hidden / 2; i++) nodes[id.product + (colour * hidden) / 2 + i] = clamp(products[i] / (3 * scale.pair), 0, 1);
  }
  if (net.deep) {
    const { act1, act2 } = activity;
    for (let n = 0; n < RING1; n++) nodes[id.ring1 + n] = Math.max(act1[n], act1[RING1 + n]) / 127;
    for (let n = 0; n < RING2; n++) nodes[id.ring2 + n] = act2[n] / 127;
  }
  nodes[id.score] = Math.tanh(activity.white / 400);
  return { edges, nodes, lift };
}

/**
 * What to divide each block of connections by: the 98th percentile of its
 * non-zero sizes over `positions`, within a thousandth. Blocks the network
 * does not have get 1.
 */
export function calibrate(net, positions) {
  const { blocks, count } = edgeBlocks(net);
  const edges = new Float32Array(count);
  // The upper bits of a float, without its sign, sort by size.
  const bits = new Uint32Array(edges.buffer);
  const LOW = 13;
  const counts = {};
  for (const name in blocks) if (blocks[name].size) counts[name] = new Uint32Array(1 << (31 - LOW));

  for (const position of positions) {
    edges.fill(0);
    fillEdges(net, position, evaluate(net, position), blocks, edges);
    for (const name in counts) {
      const { offset, size } = blocks[name];
      const histogram = counts[name];
      for (let e = offset; e < offset + size; e++) histogram[(bits[e] & 0x7fffffff) >>> LOW]++;
    }
  }

  const scale = {};
  for (const name in blocks) {
    scale[name] = 1;
    const histogram = counts[name];
    if (!histogram) continue;
    let left = 0;
    for (let bin = 1; bin < histogram.length; bin++) left += histogram[bin];
    if (left === 0) continue;
    left *= 0.98;
    let bin = 0;
    while (left > 0) left -= histogram[++bin];
    bits[0] = bin << LOW;
    scale[name] = edges[0];
  }
  return scale;
}

// ---- Looking at one star or one piece ----

/**
 * The weight that each piece code on each square adds to a star (0 to
 * hidden - 1) in the view of `colour` with its king on `king`. That king itself
 * counts only on squares from which the other weights would be the same ones;
 * elsewhere it gets 0. `board` chooses the network where a file has several.
 */
export function starMap(whole, star, { colour, king, board }) {
  const net = netFor(whole, board);
  const view = viewOf(net, colour, king);
  const map = new Float32Array(12 * 64);
  for (let piece = 0; piece < 12; piece++) {
    for (let sq = 0; sq < 64; sq++) {
      if (piece === colour * 6 + KING) {
        const there = viewOf(net, colour, sq);
        if (there.flip !== view.flip || there.bucket !== view.bucket) continue;
      }
      map[piece * 64 + sq] = net.pieceRows[pieceRow(net, colour, view, piece, sq) + star];
    }
  }
  return map;
}

/**
 * Everything that adds to a star (0 to hidden - 1) of `colour`'s view right
 * now, the largest first. With the star's bias the values sum to its `acc`.
 */
export function starSources(net, position, colour, star) {
  const { board } = position;
  const sources = [];
  eachInput(netFor(net, board), position, colour, (kind, from, to, rows, start, width) => {
    if (star >= width) return;
    const target = to < 0 ? -1 : board[to];
    sources.push({ kind: KIND_NAMES[kind], from, to, piece: board[from], target, value: rows[start + star] });
  });
  return sources.sort((a, b) => Math.abs(b.value) - Math.abs(a.value));
}

/**
 * What adds to a node behind the stars right now, the largest first, as
 * [{ node, value }] with the ids of scene.js. For a product they are the two
 * activations that are multiplied, for a neuron shares of its sum, on the
 * scale of its activation, and for the score pawns from White's side.
 */
export function nodeSources(whole, { stm, board }, activity, node) {
  const net = netFor(whole, board);
  const { hidden } = net;
  const { bucket, acc, prod, ring1, act1, act2 } = activity;
  const head = net.heads[bucket];
  const id = nodeIds(net);
  const half = hidden / 2;
  const sources = [];
  const add = (from, value) => {
    if (value !== 0) sources.push({ node: from, value });
  };

  if (node === id.score) {
    const pawns = (stm ? -1 : 1) / 100;
    if (net.deep) {
      const unit = (pawns * net.outScale) / Number(UNIT);
      for (let i = 0; i < RING2; i++) add(id.ring2 + i, act2[i] * head.out[i] * unit);
      add(id.ring1 + RING1 - 1, 16 * ring1[RING1 - 1] * unit);
    } else {
      const unit = (pawns * 400) / (255 * 255 * net.outScale);
      for (let i = 0; i < 2 * hidden; i++) {
        const colour = i < hidden ? 0 : 1;
        const x = clamp(acc[colour][i % hidden], 0, 255);
        add(id.star + i, x * x * head.out[(colour === stm ? 0 : hidden) + (i % hidden)] * unit);
      }
    }
  } else if (node >= id.ring2) {
    const at = (node - id.ring2) * 2 * RING1;
    for (let i = 0; i < RING1; i++) {
      add(id.ring1 + i, (act1[i] * head.deep[at + i] + act1[RING1 + i] * head.deep[at + RING1 + i]) / 8128);
    }
  } else if (node >= id.ring1) {
    const row = (node - id.ring1) * hidden;
    for (let i = 0; i < hidden; i++) {
      const colour = i < half ? 0 : 1;
      const at = row + (colour === stm ? 0 : half) + (i % half);
      add(id.product + i, (prod[colour][i % half] * head.mix[at]) / 8128);
    }
  } else {
    const i = node - id.product;
    const colour = i < half ? 0 : 1;
    for (const star of [i % half, half + (i % half)]) {
      sources.push({ node: id.star + colour * hidden + star, value: clamp(acc[colour][star] / 255, 0, 1) });
    }
  }
  return sources.sort((a, b) => Math.abs(b.value) - Math.abs(a.value));
}

/** How much White's score changes because each piece stands where it stands. */
export function importance(net, position) {
  const { stm } = position;
  const change = new Float32Array(64);
  const { white } = evaluate(net, position);
  const board = position.board.slice();
  for (let sq = 0; sq < 64; sq++) {
    const piece = board[sq];
    if (piece < 0 || piece % 6 === KING) continue;
    board[sq] = -1;
    change[sq] = white - evaluate(net, { board, stm }).white;
    board[sq] = piece;
  }
  return change;
}
