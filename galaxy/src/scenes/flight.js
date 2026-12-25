// The flights through a finished search tree, as the page flies them. The ways
// are worked out by flight-way.js in a worker, which starts with the search; here
// they are only asked for and read, at any time and without a clock.

/** Evens out rows of numbers, `width` steps to each side; beyond the ends they go on as they end. */
export function even(rows, width) {
  const reach = Math.ceil(3 * width);
  const weights = Array.from({ length: 2 * reach + 1 }, (_, i) => Math.exp(-0.5 * ((i - reach) / width) ** 2));
  const sum = weights.reduce((a, b) => a + b, 0);
  const last = rows.length - 1;
  return rows.map((row, i) => row.map((_, c) => {
    let total = 0;
    for (let j = -reach; j <= reach; j++) total += weights[j + reach] * rows[Math.min(last, Math.max(0, i + j))][c];
    return total / sum;
  }));
}

/** A curve near rows of `width` numbers, one after the other, that is continuous up to its acceleration. */
export function curve(numbers, width) {
  const last = numbers.length / width - 1;
  const at = (i) => width * Math.min(last, Math.max(0, i));
  return (x) => {
    const t = Math.min(last, Math.max(0, x));
    const i = Math.floor(t);
    const u = t - i;
    const [w0, w1, w2, w3] = [(1 - u) ** 3 / 6, (3 * u ** 3 - 6 * u * u + 4) / 6, (-3 * u ** 3 + 3 * u * u + 3 * u + 1) / 6, u ** 3 / 6];
    const [a, b, c, d] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    return Array.from({ length: width }, (_, k) => w0 * numbers[a + k] + w1 * numbers[b + k] + w2 * numbers[c + k] + w3 * numbers[d + k]);
  };
}

const ROW = 9; // numbers for one moment

/**
 * A round to fly: `arrives` is when the camera has come to rest, `seconds` when the rest is over, `at(t)` -> { eye, azimuth, elevation, roll (radians), focus
 * (how far away the point is that it turns about), inside (the tree, 0..1), fov (degrees) }.
 */
export function readRound({ step, rows, arrives }) {
  const fly = curve(rows, ROW);
  return {
    seconds: (rows.length / ROW - 1) * step,
    arrives,
    at: (t) => {
      const [x, y, z, azimuth, elevation, roll, focus, inside, fov] = fly(t / step);
      return { eye: [x, y, z], azimuth, elevation, roll, focus: Math.exp(focus), inside: Math.min(1, Math.max(0, inside)), fov };
    },
  };
}

/** The rounds through one tree; they arrive one after the other. */
export class Flights {
  #worker = null;
  #rounds = new Map(); // key -> round, null while it is worked out
  #waiting = [];

  /** `sky` as for flight-way.js; it is copied. */
  constructor(sky) {
    this.#worker = new Worker(new URL('./flight-worker.js', import.meta.url), { type: 'module' });
    this.#worker.onmessage = ({ data: { key, round } }) => {
      this.#rounds.set(key, readRound(round));
      if ([...this.#rounds.values()].every(Boolean)) this.#waiting.splice(0).forEach((done) => done());
    };
    // Without the worker there is no flight, and the view of the whole stays.
    this.#worker.onerror = (event) => console.error(event.message || 'The flight could not be worked out');
    this.#worker.postMessage({ sky });
  }

  /** Asks for a round, once. `order` as for Sky.round: { seed, from, to (null: only to the tip of the line), lens: { fov, aspect } }. */
  ask(key, order) {
    if (this.#rounds.has(key)) return;
    this.#rounds.set(key, null);
    this.#worker.postMessage({ key, order });
  }

  has(key) {
    return this.#rounds.has(key);
  }

  /** The round, or null if it is not there yet. */
  get(key) {
    return this.#rounds.get(key) ?? null;
  }

  /** Resolves when everything that was asked for is there. */
  arrived() {
    return new Promise((done) => ([...this.#rounds.values()].every(Boolean) ? done() : this.#waiting.push(done)));
  }

  /** Stops whatever is still being worked out. */
  dispose() {
    this.#worker.terminate();
  }
}
