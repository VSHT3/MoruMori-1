// node web/bench.mjs [relaxed]: node count and speed of the files in web/dist.
import { readFileSync } from 'node:fs'
import { gunzipSync } from 'node:zlib'

const dist = new URL('dist/', import.meta.url)
const { Engine } = await import(new URL('engine.js', dist))
const { FILES } = await import(new URL('files.js', dist))
const code = process.argv[2] === 'relaxed' ? FILES.relaxed : FILES.code
let last = ''
const engine = new Engine(new WebAssembly.Module(readFileSync(new URL(code, dist))), line => { last = line })
engine.write(gunzipSync(readFileSync(new URL(FILES.network, dist))))
if (!engine.exports.network()) throw new Error('the network does not fit the engine')
const before = process.cpuUsage()
engine.send('bench')
const { user } = process.cpuUsage(before)
const nodes = parseInt(last)
console.log(`${code}: ${last}, ${Math.round(nodes / user * 1e6)} a second of processor time, ${engine.exports.memory.buffer.byteLength >> 20} MB`)
