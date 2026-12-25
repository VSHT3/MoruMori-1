// The training run behind the scene Training: the same small network at about
// 48 moments of its training (tools/training/), and games of our engine.

import { parseNet } from '../net.js';

const FOLDER = 'assets/training/';

async function request(name) {
  const response = await fetch(FOLDER + name);
  if (!response.ok) throw new Error(`The server did not send ${FOLDER}${name} (${response.status}).`);
  return response;
}

/**
 * Resolves to { run, net(i), layout(i), links(i), games, results }: run.json; the network
 * of snapshot i, ready for evaluate(); its stars' places as in a layout.bin; the
 * star pairs of its links; games.json; and `results`, how each game the network
 * was trained on ended, two bits a game, lowest first. Tells `onProgress` how much is there, 0..1.
 */
export async function loadTraining(onProgress = () => {}) {
  const [run, games] = await Promise.all(['run.json', 'games.json'].map(async (name) => (await request(name)).json()));
  const { hidden, snapshots, bytes } = run;

  // links.bin holds the lists one after the other; where each one starts, in numbers.
  const starts = [0];
  for (const { links } of snapshots) starts.push(starts.at(-1) + 2 * links);

  const sizes = { 'nets.bin': bytes * snapshots.length, 'places.bin': 16 * hidden * snapshots.length, 'links.bin': 2 * starts.at(-1), 'results.bin': Math.ceil(run.data.games / 4) };
  const whole = Object.values(sizes).reduce((a, b) => a + b, 0);
  let there = 0;
  const [nets, places, links, results] = await Promise.all(Object.entries(sizes).map(async ([name, size]) => {
    const file = new Uint8Array(size);
    const reader = (await request(name)).body.getReader();
    let at = 0;
    for (let piece; !(piece = await reader.read()).done; ) {
      if (at + piece.value.length > size) throw new Error(`${FOLDER}${name} has the wrong size.`);
      file.set(piece.value, at);
      at += piece.value.length;
      there += piece.value.length;
      onProgress(there / whole);
    }
    if (at !== size) throw new Error(`${FOLDER}${name} has the wrong size.`);
    return file.buffer;
  }));

  const parsed = [];
  return {
    run,
    games,
    results: new Uint8Array(results),
    net: (i) => (parsed[i] ??= parseNet(nets.slice(snapshots[i].offset, snapshots[i].offset + bytes))),
    layout: (i) => new Float32Array(places, 16 * hidden * i, 4 * hidden),
    links: (i) => new Uint16Array(links, 2 * starts[i], starts[i + 1] - starts[i]),
  };
}
