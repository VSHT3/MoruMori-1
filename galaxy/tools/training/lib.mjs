// What the tools for assets/training share.

import { Position } from '../../src/chess.js';
import { evaluate } from '../../src/net.js';

/** Random numbers 0..1 that depend on the seed alone. */
export function random(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export const gauss = (rng) => Math.sqrt(-2 * Math.log(1 - rng())) * Math.cos(2 * Math.PI * rng());

export const menOn = (position) => position.board.reduce((n, piece) => n + (piece >= 0 ? 1 : 0), 0);

/** `count` different positions of our own games, as many from every eighth of the piece counts as there are. */
export function samplePositions(games, count, seed) {
  const rng = random(seed);
  const phases = Array.from({ length: 8 }, () => []);
  const seen = new Set();
  for (const { start, moves } of games) {
    let position = Position.fromFen(start);
    for (const uci of moves) {
      position = position.play(uci);
      const key = `${position.stm}:${position.board.join()}`;
      if (seen.has(key)) continue;
      seen.add(key);
      phases[Math.min((menOn(position) - 2) >> 2, 7)].push(position);
    }
  }
  const chosen = [];
  // The emptiest phases first; what they lack the fuller ones make up for.
  phases.sort((a, b) => a.length - b.length).forEach((phase, k) => {
    for (let left = Math.min(phase.length, Math.ceil((count - chosen.length) / (8 - k))); left > 0; left--) {
      chosen.push(...phase.splice(Math.floor(rng() * phase.length), 1));
    }
  });
  return chosen;
}

/**
 * Every star's activation (0..1) over all positions in both views, as rows of
 * mean 0 and length 1: a product of two rows is their correlation. Stars that
 * never change have rows of zeros.
 */
export function behaviour(net, positions) {
  const { hidden } = net;
  const samples = 2 * positions.length;
  const rows = new Float32Array(hidden * samples);
  positions.forEach((position, k) => {
    const { acc } = evaluate(net, position);
    for (let view = 0; view < 2; view++) {
      for (let i = 0; i < hidden; i++) {
        rows[i * samples + 2 * k + view] = Math.min(255, Math.max(0, acc[view][i])) / 255;
      }
    }
  });
  for (let i = 0; i < hidden; i++) {
    const row = rows.subarray(i * samples, (i + 1) * samples);
    let mean = 0;
    for (const x of row) mean += x / samples;
    let square = 0;
    for (const x of row) square += (x - mean) ** 2;
    const scale = square < 1e-6 ? 0 : 1 / Math.sqrt(square);
    for (let s = 0; s < samples; s++) row[s] = (row[s] - mean) * scale;
  }
  return rows;
}

export function dot(a, i, b, j, samples) {
  let p = i * samples;
  let q = j * samples;
  let sum = 0;
  for (const end = p + samples; p < end; p++, q++) sum += a[p] * b[q];
  return sum;
}

/** The correlations of all pairs of rows, hidden x hidden. */
export function correlations(rows, hidden) {
  const samples = rows.length / hidden;
  const result = new Float32Array(hidden * hidden);
  for (let i = 0; i < hidden; i++) {
    result[i * hidden + i] = 1;
    for (let j = i + 1; j < hidden; j++) {
      result[i * hidden + j] = result[j * hidden + i] = dot(rows, i, rows, j, samples);
    }
  }
  return result;
}
