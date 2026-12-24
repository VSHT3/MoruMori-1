// The engine in a thread of its own. The page sends UCI commands as text and
// gets objects back:
//   { progress: [got, all] }   bytes of the network, while it is fetched
//   { ready: version }         commands are answered from now on
//   { line }                   one line of the engine's answer
//   { failed: why }            it will not become ready
// Commands sent before it is ready wait. A search cannot be interrupted: end
// the worker and start another, which finds the network in the browser's store.

import { Engine, loadCode, loadNetwork } from './engine.js'
import { FILES } from './files.js'

let engine = null
const waiting = []
onmessage = ({ data }) => engine ? engine.send(data) : waiting.push(data)

try {
  const loaded = new Engine(await loadCode(), line => postMessage({ line }))
  await loadNetwork(loaded, (got, all) => postMessage({ progress: [got, all] }))
  engine = loaded
  postMessage({ ready: FILES.version })
  waiting.forEach(commands => engine.send(commands))
} catch (error) {
  postMessage({ failed: error.message })
}
