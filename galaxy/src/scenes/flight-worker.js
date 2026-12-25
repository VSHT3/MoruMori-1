// Works out flights beside the page, so that no frame has to wait for them.

import { Sky } from './flight-way.js';

let sky = null;

self.onmessage = ({ data }) => {
  if (data.sky) {
    sky = new Sky(data.sky);
    return;
  }
  const { key, order: { seed, from, to, lens } } = data;
  const { step, rows, arrives } = sky.round(seed, from, to, lens);
  self.postMessage({ key, round: { step, rows, arrives } }, [rows.buffer]);
};
