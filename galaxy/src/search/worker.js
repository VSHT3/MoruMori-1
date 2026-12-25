// The engine as WebAssembly, in a thread of its own: a search does not return
// before it is done. tools/engine/build.sh makes the two files; they hold no
// network, the page gives its own.

const files = new URL('../../assets/engine/', import.meta.url);

// A function of one relaxed dot product: only browsers that have it say yes.
const RELAXED = Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 123, 3, 2, 1, 0, 10, 15, 1, 13, 0,
  65, 0, 253, 15, 65, 0, 253, 15, 253, 146, 2, 11);

/** The engine file for this browser. */
export const codeUrl = () => new URL(WebAssembly.validate(RELAXED) ? 'relaxed.wasm' : 'engine.wasm', files);

export class Engine {
  /** Throws a readable Error if the network does not fit the engine. */
  constructor(module, network) {
    this.said = '';
    const BAD_FILE = 8;
    // All it can ask of its host is the time and to print a complaint.
    const host = {
      clock_time_get: (id, precision, at) => {
        this.view().setBigUint64(at, BigInt(Math.round(performance.now() * 1e6)), true);
        return 0;
      },
      fd_write: (fd, parts, count, written) => {
        const view = this.view();
        let total = 0;
        for (let i = 0; i < count; i++) {
          const at = view.getUint32(parts + 8 * i, true), size = view.getUint32(parts + 8 * i + 4, true);
          this.said += new TextDecoder().decode(new Uint8Array(view.buffer, at, size));
          total += size;
        }
        view.setUint32(written, total, true);
        return 0;
      },
      environ_sizes_get: (count, size) => this.none(count, size),
      args_sizes_get: (count, size) => this.none(count, size),
      environ_get: () => 0,
      args_get: () => 0,
      proc_exit: (code) => { throw new Error(`The engine stopped with code ${code}`); },
    };
    const imports = {};
    for (const { module: from, name } of WebAssembly.Module.imports(module)) {
      (imports[from] ??= {})[name] = host[name] ?? (() => BAD_FILE);
    }
    this.calls = new WebAssembly.Instance(module, imports).exports;
    this.calls.start();
    this.write(network);
    if (!this.calls.network()) throw this.complaint('The network does not fit the engine');
  }

  // The memory moves when it grows, so nobody may keep this.
  view() { return new DataView(this.calls.memory.buffer); }

  none(count, size) {
    this.view().setUint32(count, 0, true);
    this.view().setUint32(size, 0, true);
    return 0;
  }

  write(bytes) {
    const at = this.calls.room(bytes.length);
    new Uint8Array(this.calls.memory.buffer).set(bytes, at);
  }

  complaint(otherwise) {
    const said = this.said.trim();
    this.said = '';
    return new Error(said || otherwise);
  }

  /** Searches a position; the answer is a trace file (trace.js reads it). */
  search(fen, nodes) {
    this.write(new TextEncoder().encode(fen));
    const start = performance.now();
    const answer = this.calls.trace(nodes);
    const ms = performance.now() - start;
    if (!answer) throw this.complaint('Not a chess position');
    const memory = this.calls.memory.buffer;
    const [events, count, about, length, values] = new Uint32Array(memory, answer, 5);
    const header = JSON.parse(new TextDecoder().decode(new Uint8Array(memory, about, length)));
    let text = JSON.stringify({ ...header, ms: Math.round(ms * 10) / 10 });
    // Events begin at a multiple of four, so that they can be read in place.
    text = new TextEncoder().encode(text + ' '.repeat(3));
    text = text.subarray(0, text.length & ~3);
    const file = new Uint8Array(4 + text.length + count * 18);
    new DataView(file.buffer).setUint32(0, text.length, true);
    file.set(text, 4);
    file.set(new Uint8Array(memory, events, count * 16), 4 + text.length);
    file.set(new Uint8Array(memory, values, count * 2), 4 + text.length + count * 16);
    return file.buffer;
  }
}

if (typeof WorkerGlobalScope !== 'undefined' && self instanceof WorkerGlobalScope) {
  let engine;
  self.onmessage = async ({ data }) => {
    try {
      if (data.network) {
        const answer = await fetch(codeUrl());
        if (!answer.ok) throw new Error(`${answer.url}: ${answer.status}`);
        engine = new Engine(await WebAssembly.compile(await answer.arrayBuffer()), new Uint8Array(data.network));
        self.postMessage({ ready: true });
      } else {
        const trace = engine.search(data.fen, data.nodes);
        self.postMessage({ trace }, [trace]);
      }
    } catch (error) {
      self.postMessage({ failed: error.message });
    }
  };
}
