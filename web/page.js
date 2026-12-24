// The page: the board, the game and what the engine says about it. The engine
// thinks in worker.js; a second copy without the network knows the rules here.

import { Engine, loadCode } from './engine.js'
import { FILES } from './files.js'

const $ = id => document.getElementById(id)
const PIECES = { p: 'pawn', n: 'knight', b: 'bishop', r: 'rook', q: 'queen', k: 'king' }
const COLOURS = { w: 'white', b: 'black' }
const NAME = `MoruMori-1 ${FILES.version}`

// The weak ones look at several moves and take one of them by chance: the
// more it loses, in centipawns, the rarer, and none that loses over `worst`.
const STRENGTHS = [
  { name: 'Very easy', go: 'nodes 1500', lines: 12, spread: 120, worst: 350 },
  { name: 'Easy', go: 'nodes 4000', lines: 6, spread: 45, worst: 130 },
  { name: 'Medium', go: 'nodes 8000' },
  { name: 'Strong: half a second', go: 'movetime 500' },
  { name: 'Stronger: 2 seconds', go: 'movetime 2000' },
  { name: 'Full: 10 seconds', go: 'movetime 10000' },
]
// A reply comes no sooner, or the eye does not see what moved.
const LEAST_MS = 450
const LINE_PLIES = 8

const game = { moves: [], sans: [], human: 'w', strength: 1, flipped: false }
let rules = null // the engine as referee
let now = null // the position: board, side to move, legal moves
let chosen = null // the square of the piece about to move
let cursor = 'e2' // the square the keyboard is on
let worker = null
let ready = false
let search = null // the running search: what was asked, when, and its lines so far

// ---- The rules

function look(moves) {
  rules.send(`position startpos${moves.length ? ` moves ${moves.join(' ')}` : ''}`)
  const { fen, check, over, moves: legal } = rules.board()
  const [rows, turn] = fen.split(' ')
  const pieces = {}
  rows.split('/').forEach((row, i) => {
    let file = 0
    for (const c of row) {
      if (c > '0' && c < '9') file += +c
      else pieces['abcdefgh'[file++] + (8 - i)] = { colour: c < 'a' ? 'w' : 'b', kind: c.toLowerCase() }
    }
  })
  return { pieces, turn, check, over, legal }
}

const myTurn = () => now && !now.over && now.turn === game.human
const goals = from => now.legal.filter(m => m.uci.startsWith(from))

// ---- The board

function drawing(colour, kind) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
  svg.setAttribute('class', `piece ${colour}`)
  svg.setAttribute('aria-hidden', 'true')
  const use = document.createElementNS('http://www.w3.org/2000/svg', 'use')
  use.setAttribute('href', `#${PIECES[kind]}`)
  svg.append(use)
  return svg
}

const square = name => $('board').querySelector(`[data-square=${name}]`)

function layBoard() {
  const files = [...'abcdefgh'], ranks = [...'87654321']
  if (game.flipped) { files.reverse(); ranks.reverse() }
  $('board').replaceChildren(...ranks.map((rank, r) => {
    const row = document.createElement('div')
    row.setAttribute('role', 'row')
    row.append(...files.map((file, f) => {
      const cell = document.createElement('button')
      cell.dataset.square = file + rank
      cell.setAttribute('role', 'gridcell')
      cell.classList.toggle('light', (f + r) % 2 === 0)
      if (r === 7) cell.append(note('file', file))
      if (f === 0) cell.append(note('rank', rank))
      return cell
    }))
    return row
  }))
}

function note(where, text) {
  const span = document.createElement('span')
  span.className = where
  span.textContent = text
  span.ariaHidden = 'true'
  return span
}

function draw() {
  const last = game.moves.at(-1) ?? ''
  const aims = chosen ? goals(chosen).map(m => m.uci.slice(2, 4)) : []
  for (const cell of $('board').querySelectorAll('button')) {
    const name = cell.dataset.square
    const piece = now.pieces[name]
    const goal = aims.includes(name)
    cell.querySelector('.piece')?.remove()
    if (piece) cell.append(drawing(piece.colour, piece.kind))
    const attacked = now.check && piece?.kind === 'k' && piece.colour === now.turn
    const marks = {
      last: last.slice(0, 2) === name || last.slice(2, 4) === name, chosen: chosen === name, check: attacked,
      mine: myTurn() && piece?.colour === game.human, goal, taken: goal && piece,
    }
    for (const [mark, on] of Object.entries(marks)) cell.classList.toggle(mark, !!on)
    cell.ariaLabel = [name, piece && `${COLOURS[piece.colour]} ${PIECES[piece.kind]}`, attacked && 'in check', goal && 'can move here']
      .filter(Boolean).join(', ')
    cell.ariaSelected = String(chosen === name)
    cell.tabIndex = name === cursor ? 0 : -1
  }
}

// Lets the piece that just came to `to` slide there from `from`.
function slide(from, to) {
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) return
  const a = square(from).getBoundingClientRect(), b = square(to).getBoundingClientRect()
  const cell = square(to)
  cell.style.zIndex = 2
  cell.querySelector('.piece').animate([{ transform: `translate(${a.x - b.x}px, ${a.y - b.y}px)` }, { transform: 'none' }],
    { duration: 180, easing: 'cubic-bezier(.2, .8, .2, 1)' }).onfinish = () => { cell.style.zIndex = '' }
}

function choose(name) {
  chosen = name
  if (name) cursor = name
  draw()
}

// A square was tapped, clicked or entered with the keyboard.
function enter(name) {
  cursor = name
  if (chosen && goals(chosen).some(m => m.uci.startsWith(chosen + name))) return move(chosen, name)
  choose(myTurn() && now.pieces[name]?.colour === game.human && name !== chosen ? name : null)
}

async function move(from, to, slides = true) {
  const found = goals(from).filter(m => m.uci.slice(2, 4) === to)
  const uci = found.length > 1 ? from + to + await promotion() : found[0].uci
  // Meanwhile the dialog may have been closed, or the game be another.
  if (now.legal.some(m => m.uci === uci) && myTurn()) play(uci, slides)
  else choose(null)
}

function promotion() {
  const box = $('promotion')
  for (const button of box.children) button.replaceChildren(drawing(game.human, button.value))
  box.returnValue = ''
  box.showModal()
  return new Promise(done => box.addEventListener('close', () => done(box.returnValue), { once: true }))
}

// ---- Drag, tap and keyboard

let held = null // the piece under the finger: { from, x, y, moved, again }

$('board').addEventListener('pointerdown', event => {
  const cell = event.target.closest('button')
  if (!cell || event.button || held) return
  const name = cell.dataset.square
  if (!cell.classList.contains('mine')) {
    enter(name)
    return
  }
  held = { from: name, x: event.clientX, y: event.clientY, moved: false, again: chosen === name }
  if (!held.again) choose(name)
  $('board').setPointerCapture(event.pointerId)
})

const under = event => document.elementsFromPoint(event.clientX, event.clientY).find(e => e.dataset?.square)

$('board').addEventListener('pointermove', event => {
  if (!held) return
  const x = event.clientX - held.x, y = event.clientY - held.y
  if (!held.moved && Math.hypot(x, y) < 5) return
  held.moved = true
  const cell = square(held.from)
  cell.classList.add('held')
  cell.querySelector('.piece').style.transform = `translate(${x}px, ${y}px)`
  const goal = under(event)
  for (const c of $('board').querySelectorAll('.over')) c.classList.remove('over')
  if (goal?.classList.contains('goal')) goal.classList.add('over')
})

function release(event) {
  if (!held) return
  const { from, moved, again } = held
  held = null
  const cell = square(from)
  cell.classList.remove('held')
  for (const c of $('board').querySelectorAll('.over')) c.classList.remove('over')
  const goal = event.type === 'pointerup' && moved ? under(event) : null
  if (goal?.classList.contains('goal')) move(from, goal.dataset.square, false)
  else if (moved || again) choose(null)
}
$('board').addEventListener('pointerup', release)
$('board').addEventListener('pointercancel', release)

// Enter, space and screen readers click without a pointer.
$('board').addEventListener('click', event => {
  const cell = event.target.closest('button')
  if (cell && event.detail === 0) enter(cell.dataset.square)
})

$('board').addEventListener('keydown', event => {
  const step = { ArrowUp: [0, 1], ArrowDown: [0, -1], ArrowLeft: [-1, 0], ArrowRight: [1, 0] }[event.key]
  if (event.key === 'Escape') choose(null)
  if (!step) return
  event.preventDefault()
  const turn = game.flipped ? -1 : 1
  const file = 'abcdefgh'.indexOf(cursor[0]) + step[0] * turn, rank = +cursor[1] + step[1] * turn
  if (file < 0 || file > 7 || rank < 1 || rank > 8) return
  square(cursor).tabIndex = -1
  cursor = 'abcdefgh'[file] + rank
  square(cursor).tabIndex = 0
  square(cursor).focus()
})

$('promotion').addEventListener('click', event => {
  const button = event.target.closest('button')
  $('promotion').close(button?.value ?? '')
})

// ---- The game

function play(uci, slides) {
  const { san } = now.legal.find(m => m.uci === uci)
  game.moves.push(uci)
  game.sans.push(san)
  show(`${now.turn === game.human ? 'You' : 'MoruMori-1'} played ${san}. `)
  if (slides) slide(uci.slice(0, 2), uci.slice(2, 4))
}

// The game stands differently: show it, and go on.
function show(before = '') {
  now = look(game.moves)
  chosen = null
  draw()
  const list = $('moves')
  list.replaceChildren()
  for (let i = 0; i < game.sans.length; i += 2) {
    const item = document.createElement('li')
    item.append(...[`${i / 2 + 1}.`, game.sans[i], game.sans[i + 1]].filter(Boolean).flatMap((text, k) => {
      const span = document.createElement('span')
      span.textContent = text
      if (k === 0) span.className = 'number'
      else if (i + k === game.sans.length) span.ariaCurrent = 'true'
      return [span, ' ']
    }))
    list.append(item)
  }
  list.scrollTop = list.scrollHeight
  $('back').disabled = !game.moves.some((_, i) => (i % 2 === 0) === (game.human === 'w'))
  $('copy').disabled = !game.moves.length
  save()
  if (now.over) {
    const mated = now.over.startsWith('Checkmate')
    $('status').textContent = now.over
    value(mated ? { mate: 0, winner: now.turn === 'w' ? 'b' : 'w' } : { cp: 0 })
  } else if (myTurn()) {
    $('status').textContent = `${before}${now.check ? 'Check. ' : ''}Your move.`
  } else {
    think()
  }
}

function start(human) {
  interrupt()
  game.moves = []
  game.sans = []
  game.human = human || (Math.random() < .5 ? 'w' : 'b')
  game.flipped = game.human === 'b'
  cursor = game.human === 'w' ? 'e2' : 'e7'
  tell('ucinewgame')
  forget()
  layBoard()
  show()
}

function takeBack() {
  interrupt()
  // Back to the last position in which it was my move.
  do {
    game.moves.pop()
    game.sans.pop()
  } while ((game.moves.length % 2 === 0) !== (game.human === 'w'))
  forget()
  show()
}

function pgn() {
  const names = { [game.human]: 'Guest', [game.human === 'w' ? 'b' : 'w']: NAME }
  const day = new Date()
  const date = [day.getFullYear(), day.getMonth() + 1, day.getDate()].map(n => String(n).padStart(2, '0')).join('.')
  const result = !now.over ? '*' : !now.over.startsWith('Checkmate') ? '1/2-1/2' : now.turn === 'w' ? '0-1' : '1-0'
  const tags = { Event: 'Game in the browser', Site: '?', Date: date, Round: '-', White: names.w, Black: names.b, Result: result }
  const words = game.sans.flatMap((san, i) => i % 2 ? [san] : [`${i / 2 + 1}.`, san])
  const lines = ['']
  for (const word of [...words, result]) {
    if (lines.at(-1).length + word.length > 78) lines.push('')
    lines.push(`${lines.pop()} ${word}`.trim())
  }
  return `${Object.entries(tags).map(([k, v]) => `[${k} "${v}"]`).join('\n')}\n\n${lines.join('\n')}\n`
}

async function copy() {
  const text = pgn()
  try {
    await navigator.clipboard.writeText(text)
  } catch {
    // Pages over plain http have no clipboard but this.
    const area = document.createElement('textarea')
    area.value = text
    document.body.append(area)
    area.select()
    document.execCommand('copy')
    area.remove()
  }
  $('copy').textContent = 'Copied'
  setTimeout(() => { $('copy').textContent = 'Copy PGN' }, 1500)
}

function save() {
  const { moves, human, strength, flipped } = game
  try { localStorage.setItem('morumori-game', JSON.stringify({ moves, human, strength, flipped })) } catch { /* private window */ }
}

function restore() {
  try {
    const kept = JSON.parse(localStorage.getItem('morumori-game'))
    const sans = kept.moves.map((uci, i) => look(kept.moves.slice(0, i)).legal.find(m => m.uci === uci).san)
    if (STRENGTHS[kept.strength]) Object.assign(game, kept, { sans })
  } catch { /* none, or not one of ours */ }
}

// ---- The engine

function tell(commands) { worker.postMessage(commands) }

function hire() {
  ready = false
  $('retry').hidden = true
  worker = new Worker(new URL('worker.js', import.meta.url), { type: 'module' })
  worker.onmessage = ({ data }) => {
    if (data.progress) {
      $('loading').hidden = false
      $('progress').value = data.progress[0] / data.progress[1]
    } else if (data.ready) {
      ready = true
      $('loading').hidden = true
      if (now && !now.over && !myTurn()) think()
    } else if (data.failed) {
      fail(data.failed)
    } else {
      hear(data.line)
    }
  }
  worker.onerror = event => fail(event.message || 'the browser refuses to run it')
}

function fail(why) {
  search = null
  $('loading').hidden = true
  $('status').textContent = `The engine cannot start: ${why}`
  $('retry').hidden = false
}

function think() {
  $('status').textContent = ready ? 'MoruMori-1 is thinking.' : 'MoruMori-1 moves when it is loaded.'
  if (!ready) return
  const strength = STRENGTHS[game.strength]
  const { go, lines = 1 } = strength
  search = { strength, moves: [...game.moves], turn: now.turn, since: performance.now(), lines: [], waits: 0 }
  tell(`setoption name MultiPV value ${lines}\nposition startpos${game.moves.length ? ` moves ${game.moves.join(' ')}` : ''}\ngo ${go}`)
}

// Nobody can stop a search from outside but by ending its worker.
function interrupt() {
  if (!search) return
  search = null
  worker.terminate()
  hire()
}

function hear(line) {
  if (!search) return
  const words = line.split(' ')
  const after = word => words[words.indexOf(word) + 1]
  if (words[0] === 'info' && words.includes('pv')) {
    const [unit, amount] = words.slice(words.indexOf('score') + 1)
    const found = { depth: +after('depth'), unit, amount: +amount, pv: words.slice(words.indexOf('pv') + 1) }
    const rank = words.includes('multipv') ? after('multipv') - 1 : 0
    search.lines[rank] = found
    if (rank === 0 && !search.waits) {
      // Its last line comes with the move; the ones before, now and then.
      search.waits = setTimeout(thought, 120, search)
    }
  } else if (words[0] === 'bestmove') {
    const done = search
    const uci = pick(done, words[1])
    clearTimeout(done.waits)
    thought(done)
    setTimeout(() => {
      if (search !== done) return
      search = null
      play(uci, true)
    }, LEAST_MS - (performance.now() - done.since))
  }
}

// How good a line is for the engine, in centipawns.
const worth = ({ unit, amount }) => unit === 'cp' ? amount : amount > 0 ? 30000 - amount : -30000 - amount

function pick({ lines, strength: { spread, worst } }, best) {
  if (!spread || lines.length < 2) return best
  const top = Math.max(...lines.map(worth))
  const open = lines.map(l => ({ uci: l.pv[0], loss: top - worth(l) })).filter(m => m.loss <= worst)
  const weights = open.map(m => Math.exp(-m.loss / spread))
  let at = Math.random() * weights.reduce((a, b) => a + b)
  return open[weights.findIndex(w => (at -= w) < 0)]?.uci ?? best
}

// ---- What it thinks

function thought(from) {
  from.waits = 0
  const best = from.lines[0]
  if (search !== from || !best) return
  const white = from.turn === 'w' ? 1 : -1
  if (best.unit === 'mate') value({ mate: Math.abs(best.amount), winner: best.amount * white > 0 ? 'w' : 'b' })
  else value({ cp: best.amount * white })
  $('depth').textContent = best.depth
  const moves = [...from.moves]
  const words = []
  for (const uci of best.pv.slice(0, LINE_PLIES)) {
    const step = look(moves).legal.find(m => m.uci === uci)
    if (!step) break
    if (moves.length % 2 === 0) words.push(`${moves.length / 2 + 1}.`)
    else if (!words.length) words.push(`${(moves.length + 1) / 2}…`)
    words.push(step.san)
    moves.push(uci)
  }
  $('line').textContent = words.join(' ')
}

// The evaluation as White sees it.
function value({ cp, mate, winner }) {
  const forced = mate !== undefined
  const share = forced ? +(winner === 'w') : 1 / (1 + Math.exp(-cp / 120))
  const number = forced ? '' : `${cp > 0 ? '+' : cp < 0 ? '−' : ''}${(Math.abs(cp) / 100).toFixed(1)}`
  const text = !forced ? number : mate ? `${winner === 'w' ? 'White' : 'Black'} mates in ${mate}` : 'Checkmate'
  const bar = $('bar')
  bar.style.setProperty('--share', share)
  bar.classList.toggle('black', share < .5)
  bar.classList.toggle('turned', game.flipped)
  $('score').textContent = !forced ? number : mate ? `M${mate}` : ''
  $('value').textContent = text
  bar.ariaLabel = `Evaluation: ${text}`
}

function forget() {
  value({ cp: 0 })
  for (const id of ['value', 'depth', 'line']) $(id).textContent = '–'
  $('score').textContent = ''
}

// ---- Buttons

$('strength').append(...STRENGTHS.map(({ name }, i) => new Option(name, i)))
$('strength').addEventListener('change', () => {
  game.strength = +$('strength').value
  save()
})
$('new').addEventListener('click', () => {
  $('colours').hidden = !$('colours').hidden
  $('new').ariaExpanded = String(!$('colours').hidden)
})
$('colours').addEventListener('click', event => {
  const { colour } = event.target.dataset
  if (colour === undefined) return
  $('colours').hidden = true
  $('new').ariaExpanded = 'false'
  start(colour)
  $('new').focus()
})
$('back').addEventListener('click', takeBack)
$('flip').addEventListener('click', () => {
  game.flipped = !game.flipped
  $('bar').classList.toggle('turned', game.flipped)
  layBoard()
  draw()
  save()
})
$('copy').addEventListener('click', copy)
$('retry').addEventListener('click', () => rules ? (hire(), show()) : location.reload())

// ---- Begin

try {
  rules = new Engine(await loadCode(), () => {})
  restore()
  $('strength').value = game.strength
  forget()
  layBoard()
  $('bar').classList.toggle('turned', game.flipped)
  hire()
  show()
} catch (error) {
  fail(error.message)
}
