// The engine beside the page: one position in, the whole search out.

import { parseTrace } from './trace.js';

const replaced = () => new DOMException('Another search took its place', 'AbortError');

export class SearchEngine {
  #worker;
  #running = null; // the search the worker is at: { fen, nodes, resolve, reject }
  #next = null; // the one that waits for it
  #settle;
  #failure = null;
  #isReady = false;

  /** `netBuffer`: the file of the network `main`. It is copied. */
  constructor(netBuffer) {
    this.ready = new Promise((resolve, reject) => { this.#settle = { resolve, reject }; });
    // Whoever does not ask hears of it from the first search.
    this.ready.catch(() => {});
    this.#worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
    this.#worker.onmessage = ({ data }) => this.#hear(data);
    this.#worker.onerror = (event) => this.#end(new Error(event.message || 'The engine could not be started'));
    const network = netBuffer.slice(0);
    this.#worker.postMessage({ network }, [network]);
  }

  get busy() { return this.#running !== null || this.#next !== null; }

  /**
   * Searches `fen` from a fresh start, so that the same question has the same
   * answer. A new search replaces one that is not done: that one's promise is
   * rejected with an AbortError.
   */
  search(fen, { nodes = 120000 } = {}) {
    if (this.#failure) return Promise.reject(this.#failure);
    this.#running?.reject(replaced());
    this.#next?.reject(replaced());
    return new Promise((resolve, reject) => {
      this.#next = { fen, nodes, resolve, reject };
      this.#send();
    });
  }

  dispose() { this.#end(new DOMException('The engine was put away', 'AbortError')); }

  // The worker hears nothing while it searches (some tenths of a second), so
  // a replaced search runs to its end and is dropped.
  #send() {
    if (!this.#isReady || this.#running || !this.#next) return;
    this.#running = this.#next;
    this.#next = null;
    this.#worker.postMessage({ fen: this.#running.fen, nodes: this.#running.nodes });
  }

  #hear({ ready, trace, failed }) {
    if (!this.#isReady && !ready) return this.#end(new Error(failed));
    if (ready) {
      this.#isReady = true;
      this.#settle.resolve();
    } else {
      const { resolve, reject } = this.#running;
      this.#running = null;
      if (failed) reject(new Error(failed));
      else resolve(parseTrace(trace));
    }
    this.#send();
  }

  #end(why) {
    if (this.#failure) return;
    this.#failure = why;
    this.#worker.terminate();
    this.#settle.reject(why);
    this.#running?.reject(why);
    this.#next?.reject(why);
    this.#running = this.#next = null;
  }
}
