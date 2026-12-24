// The opening, as a timetable in seconds that the board, the network, the
// camera, the page, the film and the sound all read: a point of light, a line,
// the grid; one speck, one piece, the others ever faster; one thread, another,
// ever faster until the whole network stands; the rings; the score.

export const OPENING = {
  point: 1.0, // a point of light appears in the middle of the board
  line: [3.0, 6.0], // it stretches into a line
  grid: [6.0, 11.0], // the line opens into the grid
  speck: 12.6, // one speck of dust
  first: [13.8, 18.4], // more gather and form one piece
  pieces: [19.0, 28.0], // the first and the last of the others begin
  threads: [30.0, 44.0], // the first and the last thread begin
  rings: [42.5, 45.5],
  score: 46.0,
  end: 48.5,
};

const clamp01 = (x) => Math.min(1, Math.max(0, x));

/** When number k of n (from 0) begins in a stretch that starts slowly and gathers speed. */
const gathering = ([start, end], k, n, power) => start + (end - start) * (k ? Math.log(k + 1) / Math.log(n) : 0) ** power;

/** When the piece number k of n begins to form (0 is the first piece), and how long it takes. */
export function pieceTime(k, n) {
  if (k === 0) return { start: OPENING.first[0], seconds: OPENING.first[1] - OPENING.first[0] };
  return { start: gathering(OPENING.pieces, k - 1, n - 1, 0.8), seconds: 2.4 - 1.5 * clamp01((k - 1) / 8) };
}

/**
 * When the thread number k of n begins to draw itself, and how long it takes to
 * arrive. There is one for each star of both wings (n = 2 * hidden), its
 * strongest; even k go to White's wing, odd ones to Black's. The other threads
 * of a star follow when its first has landed.
 */
export function threadTime(k, n) {
  return { start: gathering(OPENING.threads, k, n, 0.7), seconds: 1.7 - 1.1 * clamp01(Math.log(k + 1) / Math.log(200)) };
}

/** When neuron i lights: ring 1 (16) round the circle in the first half of `rings`, ring 2 (32) in the second. */
export function ringTime(ring, i) {
  const [start, end] = OPENING.rings;
  const half = (end - start) / 2;
  return start + (ring - 1) * half + (half * i) / (ring === 1 ? 16 : 32);
}
