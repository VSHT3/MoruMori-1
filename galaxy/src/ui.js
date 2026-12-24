// Everything on the page that is not the picture. It holds no state of the game
// or the network: main.js tells it what to show and hears what was pressed.

export const PIECES = ['Pawn', 'Knight', 'Bishop', 'Rook', 'Queen', 'King'];
export const SIDES = ['White', 'Black'];
export const SCENES = ['network', 'search', 'training'];
export const squareName = (sq) => 'abcdefgh'[sq & 7] + ((sq >> 3) + 1);

/** A number with its sign, "+0.35", and a plain "0.00". */
export function signed(value, decimals = 2) {
  const size = Math.abs(value).toFixed(decimals);
  if (Number(size) === 0) return size;
  return (value < 0 ? '\u2212' : '+') + size;
}

/** Marks a text as a number for `fill`, which sets it in the number font. */
export const number = (text) => ({ number: String(text) });

const part = (name) => document.querySelector(`[data-ui="${name}"]`);

function make(tag, className, ...content) {
  const element = document.createElement(tag);
  if (className) element.className = className;
  fill(element, ...content);
  return element;
}

/** Replaces the content of an element by texts, numbers and elements. */
function fill(element, ...content) {
  element.replaceChildren(
    ...content.map((item) => (item.number === undefined ? item : make('span', 'n', item.number))),
  );
}

const thousands = (n) => n.toLocaleString('en-US');

/** Pawns never stand on the first or last rank. */
export const canStand = (type, sq) => type !== 0 || (sq >= 8 && sq < 56);

export class Interface {
  /**
   * `on` = { toggle, back, next, seek(ply), resume, why, sound, about, begin,
   * skip, closeNode, closeAbout, open(node), choose(id), tour, tourBack,
   * tourNext, tourClose, enter(scene) }, called when something is pressed.
   */
  constructor(on) {
    this.versionButtons = new Map();
    this.texts = new Map();
    const press = (name, action) => part(name).addEventListener('click', action);
    press('play', on.toggle);
    press('back', on.back);
    press('next', on.next);
    press('resume', on.resume);
    press('why', on.why);
    press('sound', on.sound);
    press('skip', on.skip);
    press('opening-sound', on.sound);
    press('about', on.about);
    press('about-close', on.closeAbout);
    press('node-close', on.closeNode);
    press('begin', on.begin);
    for (const name of SCENES) press(`scene-${name}`, () => on.enter(name));
    press('search-this', () => on.enter('search'));
    press('tour-start', on.tour);
    press('hint-tour', on.tour);
    press('tour-back', on.tourBack);
    press('tour-next', on.tourNext);
    press('tour-close', on.tourClose);
    press('failure-retry', () => location.reload());
    this.choose = on.choose;
    this.open = on.open;

    const scrub = part('scrub');
    scrub.addEventListener('input', () => on.seek(Number(scrub.value)));
    // After the mouse the keys belong to the page again, not to the last thing clicked.
    scrub.addEventListener('pointerup', () => scrub.blur());
    const maps = part('node-maps');
    for (const type of ['pointermove', 'pointerdown']) maps.addEventListener(type, (event) => this.#readMap(event));
    maps.addEventListener('pointerleave', () => this.tip(null));
    document.addEventListener('click', (event) => {
      if (event.detail > 0) event.target.closest?.('button')?.blur();
    });
    this.measure();
  }

  /** Reads the sizes that placing labels needs; call after a resize. */
  measure() {
    this.width = innerWidth;
    this.height = innerHeight;
    this.rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
    if (this.nodeShown?.map) this.#drawMaps(this.nodeShown);
  }

  /** Writes a text only when it differs, as this may run on every frame. */
  #text(name, text) {
    if (this.texts.get(name) === text) return;
    this.texts.set(name, text);
    part(name).textContent = text;
  }

  /** 'loading', 'waiting' (for the first click), 'dark', 'title' or 'settled'. */
  stage(name) {
    if (document.body.dataset.stage !== name) document.body.dataset.stage = name;
  }

  waiting() {
    part('begin-text').textContent = matchMedia('(pointer: coarse)').matches ? 'Tap to begin' : 'Click to begin';
    this.stage('waiting');
    part('begin').focus({ preventScroll: true });
  }

  /** The buttons of the opening; `clear` brings them out of the dark. */
  skip(shown, clear = false) {
    part('opening').classList.toggle('shown', shown);
    part('opening').classList.toggle('clear', clear);
  }

  loading(fraction, text) {
    part('loading-bar').style.transform = `scaleX(${fraction.toFixed(4)})`;
    this.#text('loading-text', text);
  }

  failure(title, text) {
    part('loading').hidden = true;
    part('failure').hidden = false;
    part('failure-title').textContent = title;
    part('failure-text').textContent = text;
    this.bare(true);
  }

  get isBare() {
    return 'bare' in document.body.dataset;
  }

  bare(on) {
    document.body.toggleAttribute('data-bare', on);
  }

  // ---- The scenes ----

  /** Marks the scene that was asked for, which may still have to come. */
  going(name) {
    for (const scene of SCENES) part(`scene-${scene}`).setAttribute('aria-current', String(scene === name));
  }

  /** The scene whose interface is on show. */
  scene(name) {
    document.body.dataset.scene = name;
    for (const text of document.querySelectorAll('[data-in]')) text.hidden = text.dataset.in !== name;
  }

  /** How much of a scene has arrived, 0..1; null when there is nothing to wait for. */
  sceneProgress(name, fraction) {
    const button = part(`scene-${name}`);
    button.style.setProperty('--loaded', fraction === null ? 0 : fraction.toFixed(3));
    button.setAttribute('aria-busy', String(fraction !== null));
  }

  /** What the transport shows in another scene, as its `interface` says; called once a frame. */
  transport({ line, playing, bar, canBack, canNext }) {
    const key = [line, playing, bar.value, bar.max, canBack, canNext].join('|');
    if (key === this.transportKey) return;
    this.transportKey = key;
    // Digits of one width, because these run.
    part('moves').replaceChildren(make('span', 'run', ...line.split(/(\d[\d.,]*)/).map((text, i) => (i % 2 ? number(text) : text))));
    this.#scrub(bar.value, bar.max, bar.label);
    this.playing(playing);
    part('back').disabled = !canBack;
    part('next').disabled = !canNext;
  }

  #scrub(value, max, spoken) {
    const scrub = part('scrub');
    scrub.max = String(max);
    scrub.value = String(value);
    scrub.style.setProperty('--at', `${(100 * value) / Math.max(1, max)}%`);
    scrub.setAttribute('aria-valuetext', spoken);
  }

  // ---- The versions ----

  versions(list) {
    const widest = Math.max(...list.map((entry) => entry.hidden));
    const items = list.map((entry, i) => {
      const dot = make('i');
      dot.style.setProperty('--size', `${(1.15 * Math.sqrt(entry.hidden / widest)).toFixed(3)}rem`);
      const label = entry.id === 'main' ? 'in development' : number(entry.id);
      const button = make('button', '', dot, label, make('b'));
      button.type = 'button';
      button.setAttribute('aria-label', `${entry.id === 'main' ? 'In development' : `Version ${entry.id}`}: ${entry.title}, ${thousands(entry.hidden)} stars a side`);
      if (i < 9) button.title = String(i + 1);
      button.addEventListener('click', () => this.choose(entry.id));
      this.versionButtons.set(entry.id, button);
      return make('li', '', button);
    });
    part('growth').replaceChildren(...items);
  }

  /** How much of a version has arrived, 0..1; null when there is nothing to wait for. */
  versionProgress(id, fraction) {
    const button = this.versionButtons.get(id);
    button.style.setProperty('--loaded', fraction === null ? 0 : fraction.toFixed(3));
    button.setAttribute('aria-busy', String(fraction !== null));
  }

  version(entry) {
    for (const [id, button] of this.versionButtons) button.setAttribute('aria-current', String(id === entry.id));
    part('version-title').textContent = entry.title;
    fill(part('version-stars'), number(thousands(entry.hidden)), ' stars a side');
    part('about-stars').textContent = thousands(entry.hidden);

    const block = part('version');
    block.classList.remove('fresh');
    void block.offsetWidth; // so that the animation starts again
    block.classList.add('fresh');
  }

  versionTrouble(entry, text) {
    part('version-title').textContent = entry.id === 'main' ? 'The newest version did not load' : `Version ${entry.id} did not load`;
    part('version-stars').textContent = text;
  }

  // ---- The game ----

  /**
   * `line` holds the texts before, of and after the last few moves, the newest
   * of them being number `now`. `ply` of `count` is the place in the game,
   * `spoken` the same for screen readers.
   */
  game({ line, now, ply, count, spoken, own }) {
    this.transportKey = null;
    const moves = part('moves');
    moves.replaceChildren(...line.map((text, i) => make('span', i === now ? 'now' : '', text)));
    moves.scrollLeft = moves.scrollWidth; // if there is not enough room, the newest stay in sight
    this.#scrub(ply, count, spoken);
    part('resume').hidden = !own;
    part('back').disabled = !own && ply === 0;
    part('next').disabled = own || ply === count;
  }

  playing(on) {
    const button = part('play');
    button.dataset.playing = String(on);
    button.setAttribute('aria-label', on ? 'Pause' : 'Play');
  }

  why(on) {
    part('why').setAttribute('aria-pressed', String(on));
  }

  sound(on) {
    for (const name of ['sound', 'opening-sound']) part(name).setAttribute('aria-pressed', String(on));
  }

  // ---- What follows the picture ----

  score(value) {
    const text = signed(value);
    if (text === this.scoreText) return;
    this.scoreText = text;
    // A blank where the sign would be; the number font gives every character the same width.
    part('score').textContent = text.padStart(5);
    part('score').setAttribute('aria-label', `${text} pawns, from White's side`);
  }

  /** One quiet word in the picture: its right edge at x, its middle at y, `light` 0..1; null hides it. */
  word(text, at, light = 1) {
    const word = part('word');
    const key = text === null ? null : `${text}|${at.x.toFixed(1)}|${at.y.toFixed(1)}|${light.toFixed(3)}`;
    if (key === this.wordKey) return;
    this.wordKey = key;
    word.hidden = text === null;
    if (text === null) return;
    this.#text('word', text);
    word.style.opacity = light.toFixed(3);
    word.style.transform = `translate(${at.x.toFixed(1)}px, ${at.y.toFixed(1)}px) translate(-100%, -50%)`;
  }

  /** The ring around a node, `wide` pixels from side to side; null hides it. */
  ring(at, wide) {
    const ring = part('ring');
    ring.hidden = !at;
    if (!at) return;
    const size = Math.max(wide, 1.7 * this.rem);
    ring.style.width = ring.style.height = `${size.toFixed(1)}px`;
    ring.style.transform = `translate(${(at.x - size / 2).toFixed(1)}px, ${(at.y - size / 2).toFixed(1)}px)`;
  }

  /**
   * A line of text, `content` as for `fill`, or null for none: centred above
   * the point `at`, or `beside` pixels next to it. `solid` gives it a ground.
   */
  tip(content, at, { beside = 0, solid = false } = {}) {
    const tip = part('tip');
    tip.hidden = !content;
    tip.classList.toggle('solid', solid);
    if (!content) {
      this.tipKey = null;
      return;
    }
    const key = JSON.stringify(content);
    if (key !== this.tipKey) {
      this.tipKey = key;
      fill(tip, ...content);
      this.tipSize = { w: tip.offsetWidth, h: tip.offsetHeight };
    }
    const { rem, width, height } = this;
    const { w, h } = this.tipSize;
    let x = at.x - w / 2;
    let y = at.y - h - 0.7 * rem;
    if (beside) {
      x = at.x + beside + 0.6 * rem;
      y = at.y - h / 2;
      if (x + w > width - rem) x = at.x - beside - 0.6 * rem - w;
    }
    x = Math.min(Math.max(x, rem), width - w - rem);
    y = Math.min(Math.max(y, rem), height - h - rem);
    tip.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`;
  }

  // ---- Panels: one at a time ----

  /** 'node', 'about' or null. */
  get panel() {
    return document.body.dataset.panel ?? null;
  }

  /** How much of the picture, 0..1, the open panel or the tour covers from the right or from below. */
  get cover() {
    const open = part(part('tour').hidden ? `${this.panel}-panel` : 'tour');
    if (!open) return { right: 0, bottom: 0 };
    const { left, top, width } = open.getBoundingClientRect();
    if (width > 0.9 * this.width) return { right: 0, bottom: 1 - top / this.height };
    return { right: 1 - left / this.width, bottom: 0 };
  }

  #open(name) {
    if (name) document.body.dataset.panel = name;
    else delete document.body.dataset.panel;
    part('about-panel').hidden = name !== 'about';
    part('node-panel').hidden = name !== 'node';
    part('about').setAttribute('aria-expanded', String(name === 'about'));
    if (name !== 'node') this.nodeShown = null;
  }

  /** `positions` is the size of the search on show, `training` the text of that scene, where there are any. */
  about(open, { positions, training } = {}) {
    if (positions) part('about-positions').textContent = thousands(positions < 10000 ? positions : Math.round(positions / 1000) * 1000);
    if (training) part('about-training').textContent = training;
    const hadFocus = part('about-panel').contains(document.activeElement);
    if (open) this.#open('about');
    else if (this.panel === 'about') this.#open(null);
    if (!open && hadFocus) part('about').focus();
  }

  /**
   * The panel of one node, or null to close it: { title, state, about, now (all
   * as for `fill`), value (0..1, or null for no bar), sources: [{ text, value,
   * node (null if it cannot be opened) }] }, and perhaps link: { text, press },
   * a last button. For a star also { map (what each piece adds on each square, 12 x
   * 64), board, most (text) }, and { partner, pair } if it is multiplied, each
   * as { name, node }.
   */
  node(data) {
    if (!data) {
      if (this.panel === 'node') this.#open(null);
      return;
    }
    const list = part('node-sources');
    const hadFocus = list.contains(document.activeElement) || part('node-link').contains(document.activeElement);
    const isNew = JSON.stringify(this.nodeShown?.title) !== JSON.stringify(data.title);
    if (this.panel !== 'node') this.#open('node');
    this.nodeShown = data;
    fill(part('node-title'), ...data.title);
    fill(part('node-state'), ...data.state);
    part('node-bar').hidden = data.value === null;
    if (data.value !== null) {
      part('node-level').style.transform = `scaleX(${data.value})`;
      part('node-value').textContent = data.value.toFixed(2);
    }
    fill(part('node-about'), ...data.about);
    fill(part('node-now'), ...(data.now ?? []));

    part('node-strongest').hidden = data.sources.length === 0;
    const decimals = data.sources.some(({ value }) => value !== 0 && Math.abs(value) < 0.02) ? 3 : 2;
    list.replaceChildren(
      ...data.sources.map(({ text, value, node }) =>
        make('li', '', this.#opener(node, make('span', '', ...text), make('span', `n ${value < 0 ? 'down' : 'up'}`, signed(value, decimals)))),
      ),
    );
    const { partner, pair, link } = data;
    if (link) fill(part('node-link'), this.#button(link.press, link.text));
    else fill(part('node-link'), ...(pair ? ['Multiplied with ', this.#opener(partner.node, ...partner.name), ' into ', this.#opener(pair.node, ...pair.name)] : []));
    if (hadFocus) (list.querySelector('button') ?? part('node-close')).focus();

    part('node-reacts').hidden = !data.map;
    if (data.map) {
      part('node-most').textContent = data.most;
      this.#drawMaps(data);
    }
    if (isNew) part('node-title').parentElement.scrollTop = 0;
  }

  /** A button that opens a node, or only its text. */
  #opener(node, ...content) {
    return node === null ? make('div', '', ...content) : this.#button(() => this.open(node), ...content);
  }

  #button(press, ...content) {
    const button = make('button', 'link', ...content);
    button.type = 'button';
    button.addEventListener('click', press);
    return button;
  }

  /** Names the square of the little boards under the pointer. */
  #readMap({ offsetX: x, offsetY: y, clientX, clientY }) {
    const { cell, step, row, head } = this.mapGrid;
    const side = Math.floor(y / row);
    const type = Math.floor(x / step);
    const file = Math.floor((x - type * step) / cell);
    const rank = 7 - Math.floor((y - side * row - head) / cell);
    const sq = rank * 8 + file;
    const value = side < 2 && type < 6 && file < 8 && rank >= 0 && rank < 8 ? this.nodeShown.map[(side * 6 + type) * 64 + sq] : 0;
    if (!value || !canStand(type, sq)) {
      this.tip(null);
      return;
    }
    const name = `${SIDES[side]} ${PIECES[type].toLowerCase()} on ${squareName(sq)}\u2002`;
    this.tip([name, number(signed(value, Math.abs(value) < 0.02 ? 3 : 2))], { x: clientX, y: clientY }, { solid: true });
  }

  // ---- The tour ----

  /** One stop: { text (as for `fill`), stop, count }, or null for the end. */
  tour(data) {
    document.body.toggleAttribute('data-tour', data !== null);
    part('tour').hidden = !data;
    if (!data) return;
    const { text, stop, count } = data;
    fill(part('tour-text'), ...text);
    part('tour-back').disabled = stop === 0;
    part('tour-next').textContent = stop === count - 1 ? 'Done' : 'Next';
    part('tour-place').textContent = `${stop + 1} of ${count}`;
  }

  /** One line for a short while: 'tour' offers it, 'drag' comes after it, 'trouble' says `text`, null for none. */
  hint(name, text) {
    part('hint').classList.toggle('shown', name !== null);
    if (!name) return;
    for (const kind of ['tour', 'drag', 'trouble']) part(`hint-${kind}`).hidden = kind !== name;
    if (text) part('hint-trouble').textContent = text;
  }

  /** Two rows of six little boards, White's pieces above Black's. An outline is a piece on the board. */
  #drawMaps({ map, board }) {
    const canvas = part('node-maps');
    const wide = canvas.clientWidth;
    if (wide === 0) return;
    const ratio = Math.min(devicePixelRatio || 1, 3);
    const between = 1.2; // cells between two boards
    const cell = Math.floor((wide * ratio) / (6 * 8 + 5 * between));
    const step = Math.round((8 + between) * cell);
    const text = Math.round(0.88 * this.rem * ratio);
    const row = Math.round(2.4 * text) + 8 * cell;
    canvas.width = Math.round(wide * ratio);
    canvas.height = 2 * row + Math.round(0.9 * text);
    canvas.style.height = `${canvas.height / ratio}px`;

    this.mapGrid = { cell: cell / ratio, step: step / ratio, row: row / ratio, head: Math.round(1.5 * text) / ratio };

    const sizes = [];
    for (let piece = 0; piece < 12; piece++) {
      for (let sq = 0; sq < 64; sq++) if (canStand(piece % 6, sq)) sizes.push(Math.abs(map[piece * 64 + sq]));
    }
    sizes.sort((a, b) => a - b);
    const strongest = Math.max(1e-3, sizes[Math.floor(0.99 * sizes.length)]);

    const g = canvas.getContext('2d');
    g.textBaseline = 'alphabetic';
    g.font = `400 ${text}px "Schibsted Grotesk", sans-serif`;
    g.fillStyle = '#9fb0ba';
    for (let type = 0; type < 6; type++) g.fillText(PIECES[type], type * step, 2 * row + Math.round(0.4 * text));
    for (let side = 0; side < 2; side++) {
      const top = side * row;
      g.fillStyle = '#e6edf1';
      g.fillText(SIDES[side], 0, top + text);
      for (let type = 0; type < 6; type++) {
        const piece = side * 6 + type;
        const left = type * step;
        const up = top + Math.round(1.5 * text);
        for (let sq = 0; sq < 64; sq++) {
          const x = left + (sq & 7) * cell;
          const y = up + (7 - (sq >> 3)) * cell;
          g.fillStyle = ((sq >> 3) + sq) & 1 ? 'rgb(159 176 186 / 0.15)' : 'rgb(159 176 186 / 0.08)';
          g.fillRect(x, y, cell, cell);
          if (!canStand(piece % 6, sq)) continue;
          const value = map[piece * 64 + sq];
          const strength = Math.min(Math.abs(value) / strongest, 1) ** 0.75;
          g.fillStyle = value < 0 ? `rgb(160 138 255 / ${strength})` : `rgb(116 232 219 / ${strength})`;
          g.fillRect(x, y, cell, cell);
        }
        g.strokeStyle = '#ffffff';
        g.lineWidth = Math.max(1, Math.round(ratio));
        const inset = g.lineWidth / 2;
        for (let sq = 0; sq < 64; sq++) {
          if (board[sq] !== piece) continue;
          g.strokeRect(left + (sq & 7) * cell + inset, up + (7 - (sq >> 3)) * cell + inset, cell - 2 * inset, cell - 2 * inset);
        }
      }
    }
  }
}
