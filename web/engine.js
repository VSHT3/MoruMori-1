// The engine as a WebAssembly module, for a page, a worker or Node.
//
//   const engine = new Engine(await loadCode(), line => ...)
//   await loadNetwork(engine, (got, all) => ...)   // not needed for the rules
//   engine.send('position startpos\ngo movetime 1000')
//
// `send` takes UCI commands and returns when they are done; what the engine
// answers arrives line by line. `board(moves)` gives the rules.

import { FILES } from './files.js'

const BAD_FILE = 8

export class Engine {
  constructor(module, onLine) {
    this.onLine = onLine
    // The few things the module asks of its host. It has no files, no
    // environment and no arguments: every other call is told so.
    const host = {
      clock_time_get: (id, precision, at) => {
        this.view().setBigUint64(at, BigInt(Math.round((id ? performance.now() : Date.now()) * 1e6)), true)
        return 0
      },
      fd_write: (fd, parts, count, written) => {
        const view = this.view()
        let total = 0
        for (let i = 0; i < count; i++) {
          const size = view.getUint32(parts + 8 * i + 4, true)
          this.print(new Uint8Array(view.buffer, view.getUint32(parts + 8 * i, true), size))
          total += size
        }
        view.setUint32(written, total, true)
        return 0
      },
      environ_sizes_get: (count, size) => this.none(count, size),
      args_sizes_get: (count, size) => this.none(count, size),
      environ_get: () => 0,
      args_get: () => 0,
      proc_exit: code => { throw new Error(`the engine stopped with code ${code}`) },
    }
    const imports = {}
    for (const { module: from, name } of WebAssembly.Module.imports(module)) {
      (imports[from] ??= {})[name] = host[name] ?? (() => BAD_FILE)
    }
    this.text = ''
    this.decoder = new TextDecoder()
    this.exports = new WebAssembly.Instance(module, imports).exports
    this.exports.start()
  }

  // The memory moves when it grows, so nobody may keep this.
  view() { return new DataView(this.exports.memory.buffer) }

  none(count, size) {
    this.view().setUint32(count, 0, true)
    this.view().setUint32(size, 0, true)
    return 0
  }

  print(bytes) {
    const lines = (this.text + this.decoder.decode(bytes, { stream: true })).split('\n')
    this.text = lines.pop()
    lines.forEach(line => this.onLine(line))
  }

  send(commands) {
    this.write(new TextEncoder().encode(commands))
    this.exports.uci()
  }

  // Leaves `bytes` where the next call looks for them.
  write(bytes) {
    const at = this.exports.room(bytes.length)
    new Uint8Array(this.exports.memory.buffer).set(bytes, at)
  }

  // What the board looks like after `moves` from the starting position:
  // { rows: as in a FEN, turn: 'w' or 'b', check, over: why the game has ended
  // or null, moves: [{ uci, san }], played: [san] }
  board(moves) {
    const { onLine } = this
    let said = ''
    this.onLine = line => { said = line }
    this.write(new TextEncoder().encode(moves.join(' ')))
    this.exports.board()
    this.onLine = onLine
    // The words are in src/board.rs.
    const parts = said.match(/^board (\S+) ([wb]) (check|quiet) moves(.*) played(.*?)(?: end (.*))?$/)
    if (!parts) throw new Error(said)
    const [, rows, turn, check, legal, played, over = null] = parts
    const words = text => text.split(' ').filter(Boolean)
    const split = move => ({ uci: move.slice(0, move.indexOf('=')), san: move.slice(move.indexOf('=') + 1) })
    return { rows, turn, check: check === 'check', over, moves: words(legal).map(split), played: words(played) }
  }
}

// A function of one relaxed dot product: only browsers that have it say yes.
const RELAXED = Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 123, 3, 2, 1, 0, 10, 15, 1, 13, 0,
  65, 0, 253, 15, 65, 0, 253, 15, 253, 146, 2, 11)

export async function loadCode() {
  const answer = await fetch(new URL(WebAssembly.validate(RELAXED) ? FILES.relaxed : FILES.code, import.meta.url))
  if (!answer.ok) throw new Error(`${answer.url}: ${answer.status}`)
  const code = await answer.arrayBuffer()
  if (!WebAssembly.validate(code)) throw new Error('this browser is too old for it')
  return WebAssembly.compile(code)
}

const STORE = 'morumori-network'

// The packed network: from the browser's store, or once over the net.
async function packedNetwork(onProgress) {
  const url = new URL(FILES.network, import.meta.url).href
  // A page that came over plain http from another machine has no store.
  const store = globalThis.caches ? await caches.open(STORE).catch(() => null) : null
  const kept = await store?.match(url)
  if (kept) return kept.arrayBuffer()
  const answer = await fetch(url)
  if (!answer.ok) throw new Error(`${url}: ${answer.status}`)
  const chunks = []
  let got = 0
  for (const reader = answer.body.getReader(); ;) {
    const { done, value } = await reader.read()
    if (done) break
    chunks.push(value)
    got += value.length
    onProgress(got, FILES.packed)
  }
  const packed = await new Blob(chunks).arrayBuffer()
  if (store) {
    for (const old of await store.keys()) await store.delete(old)
    // Without room for it the network is fetched again next time.
    await store.put(url, new Response(packed)).catch(() => {})
  }
  return packed
}

// Gives `engine` its network.
export async function loadNetwork(engine, onProgress = () => {}) {
  const packed = await packedNetwork(onProgress)
  const stream = new Blob([packed]).stream().pipeThrough(new DecompressionStream('gzip'))
  const start = engine.exports.room(FILES.size)
  let at = start
  for (const reader = stream.getReader(); ;) {
    const { done, value } = await reader.read()
    if (done) break
    if (at + value.length > start + FILES.size) throw new Error('the network file is too long')
    new Uint8Array(engine.exports.memory.buffer).set(value, at)
    at += value.length
  }
  if (at !== start + FILES.size || !engine.exports.network()) throw new Error('the network file is damaged')
}
