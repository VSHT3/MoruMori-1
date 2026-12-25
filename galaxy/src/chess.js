// The rules of chess on a plain board of 64 squares: a1 = 0, b1 = 1, h8 = 63.
// A piece code is colour * 6 + type (white 0, black 1; pawn 0 ... king 5).

export const START_FEN = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';

const PAWN = 0, KNIGHT = 1, BISHOP = 2, ROOK = 3, QUEEN = 4, KING = 5;
const LETTERS = 'PNBRQKpnbrqk';
const RIGHTS = 'KQkq';
const SQUARES = Array.from({ length: 64 }, (_, sq) => sq);
const NAMES = SQUARES.map((sq) => 'abcdefgh'[sq & 7] + ((sq >> 3) + 1));

/** The squares met from `sq` in every direction, nearest first. */
function lines(sq, directions, slides) {
  const found = [];
  for (const [df, dr] of directions) {
    const line = [];
    let file = (sq & 7) + df, rank = (sq >> 3) + dr;
    while (file >= 0 && file < 8 && rank >= 0 && rank < 8) {
      line.push(rank * 8 + file);
      if (!slides) break;
      file += df;
      rank += dr;
    }
    if (line.length) found.push(line);
  }
  return found;
}

const STRAIGHT = [[1, 0], [-1, 0], [0, 1], [0, -1]];
const DIAGONAL = [[1, 1], [1, -1], [-1, 1], [-1, -1]];
const AROUND = [...STRAIGHT, ...DIAGONAL];
const JUMPS = [[1, 2], [2, 1], [2, -1], [1, -2], [-1, -2], [-2, -1], [-2, 1], [-1, 2]];

const reach = (directions, slides) => SQUARES.map((sq) => lines(sq, directions, slides));

// REACH[type][square]: the lines a piece moves along; a pawn has its own rules.
const REACH = [null, reach(JUMPS, false), reach(DIAGONAL, true), reach(STRAIGHT, true), reach(AROUND, true), reach(AROUND, false)];

// PAWN_TAKES[colour][square]: where a pawn of that colour captures.
const PAWN_TAKES = [1, -1].map((dr) => SQUARES.map((sq) => lines(sq, [[-1, dr], [1, dr]], false).flat()));

const CASTLES = [
  { right: 1, king: 4, to: 6, rook: { from: 7, to: 5 }, empty: [5, 6], pass: 5 },
  { right: 2, king: 4, to: 2, rook: { from: 0, to: 3 }, empty: [1, 2, 3], pass: 3 },
  { right: 4, king: 60, to: 62, rook: { from: 63, to: 61 }, empty: [61, 62], pass: 61 },
  { right: 8, king: 60, to: 58, rook: { from: 56, to: 59 }, empty: [57, 58, 59], pass: 59 },
];

// The castling rights that survive a move from or to a square.
const KEEPS = new Uint8Array(64).fill(15);
for (const { right, king, rook } of CASTLES) {
  KEEPS[king] &= ~right;
  KEEPS[rook.from] &= ~right;
}

export class Position {
  constructor(board, stm, castling, ep, half, full) {
    this.board = board;
    this.stm = stm;
    this.castling = castling;
    this.ep = ep;
    this.half = half;
    this.full = full;
  }

  /** Throws a readable Error if the text is no position. */
  static fromFen(fen) {
    const [men = '', side = 'w', rights = '-', passant = '-', half = '0', full = '1'] = String(fen).trim().split(/\s+/);
    const wrong = (why) => new Error(`Not a chess position (${why}): ${fen}`);
    const rows = men.split('/');
    if (rows.length !== 8) throw wrong('it needs eight ranks');
    const board = new Int8Array(64).fill(-1);
    rows.forEach((row, i) => {
      let file = 0;
      for (const c of row) {
        if (c >= '1' && c <= '8') {
          file += Number(c);
          continue;
        }
        const piece = LETTERS.indexOf(c);
        if (piece < 0) throw wrong(`unknown piece "${c}"`);
        if (file > 7) throw wrong(`rank ${8 - i} is too long`);
        if (piece % 6 === PAWN && (i === 0 || i === 7)) throw wrong('a pawn on the first or last rank');
        board[(7 - i) * 8 + file++] = piece;
      }
      if (file !== 8) throw wrong(`rank ${8 - i} does not have eight squares`);
    });
    for (const king of [KING, KING + 6]) {
      if (board.indexOf(king) < 0 || board.indexOf(king) !== board.lastIndexOf(king)) throw wrong('each side needs one king');
    }
    if (side !== 'w' && side !== 'b') throw wrong('the side to move is w or b');
    const stm = side === 'w' ? 0 : 1;

    // Rights that the pieces contradict are dropped.
    let castling = 0;
    CASTLES.forEach(({ right, king, rook }, i) => {
      const own = i < 2 ? 0 : 6;
      if (rights.includes(RIGHTS[i]) && board[king] === own + KING && board[rook.from] === own + ROOK) castling |= right;
    });
    let ep = NAMES.indexOf(passant);
    const up = stm ? -8 : 8;
    if (ep >= 0 && (ep >> 3 !== (stm ? 2 : 5) || board[ep] >= 0 || board[ep - up] !== (stm ? 0 : 6) + PAWN)) ep = -1;
    return new Position(board, stm, castling, ep, Math.max(0, parseInt(half, 10) || 0), Math.max(1, parseInt(full, 10) || 1));
  }

  toFen() {
    const rows = [];
    for (let rank = 7; rank >= 0; rank--) {
      let row = '', gap = 0;
      for (let file = 0; file < 8; file++) {
        const piece = this.board[rank * 8 + file];
        if (piece < 0) {
          gap++;
          continue;
        }
        row += (gap || '') + LETTERS[piece];
        gap = 0;
      }
      rows.push(row + (gap || ''));
    }
    const rights = [...RIGHTS].filter((_, i) => this.castling & (1 << i)).join('') || '-';
    return `${rows.join('/')} ${this.stm ? 'b' : 'w'} ${rights} ${this.ep < 0 ? '-' : NAMES[this.ep]} ${this.half} ${this.full}`;
  }

  clone() {
    return new Position(this.board.slice(), this.stm, this.castling, this.ep, this.half, this.full);
  }

  king(colour) {
    return this.board.indexOf(colour * 6 + KING);
  }

  attacked(sq, byColour) {
    const { board } = this, own = byColour * 6;
    // A pawn attacks `sq` from where a pawn of the other colour on `sq` would capture.
    for (const from of PAWN_TAKES[byColour ^ 1][sq]) if (board[from] === own + PAWN) return true;
    for (const type of [KNIGHT, BISHOP, ROOK, KING]) {
      const slides = type === BISHOP || type === ROOK;
      for (const line of REACH[type][sq]) {
        for (const from of line) {
          const piece = board[from];
          if (piece < 0) continue;
          if (piece === own + type || (slides && piece === own + QUEEN)) return true;
          break;
        }
      }
    }
    return false;
  }

  inCheck(colour = this.stm) {
    return this.attacked(this.king(colour), colour ^ 1);
  }

  legalMoves() {
    const { board, stm: us, ep } = this;
    const them = us ^ 1, up = us ? -8 : 8, king = this.king(us), moves = [];

    const add = (from, to, captureSquare = -1, promotion = -1, castle = null) => {
      const piece = board[from], captured = captureSquare < 0 ? -1 : board[captureSquare];
      // Possible only in a "what if" position with the other king in check.
      if (captured === them * 6 + KING) return;
      // Try it on the board: our king must not be attacked afterwards.
      board[from] = -1;
      if (captureSquare >= 0) board[captureSquare] = -1;
      board[to] = piece;
      const illegal = this.attacked(from === king ? to : king, them);
      board[to] = -1;
      if (captureSquare >= 0) board[captureSquare] = captured;
      board[from] = piece;
      if (illegal) return;
      const uci = NAMES[from] + NAMES[to] + (promotion < 0 ? '' : LETTERS[6 + promotion]);
      moves.push({ from, to, piece, captured, captureSquare, promotion, castle, uci });
    };
    const addPawn = (from, to, captureSquare) => {
      if (to >= 8 && to < 56) add(from, to, captureSquare);
      else for (const type of [QUEEN, ROOK, BISHOP, KNIGHT]) add(from, to, captureSquare, type);
    };

    for (let from = 0; from < 64; from++) {
      const piece = board[from];
      if (piece < 0 || (piece >= 6 ? 1 : 0) !== us) continue;
      const type = piece % 6;
      if (type === PAWN) {
        if (board[from + up] < 0) {
          addPawn(from, from + up, -1);
          if (from >> 3 === (us ? 6 : 1) && board[from + 2 * up] < 0) add(from, from + 2 * up);
        }
        for (const to of PAWN_TAKES[us][from]) {
          if (board[to] >= 0) {
            if ((board[to] >= 6 ? 1 : 0) === them) addPawn(from, to, to);
          } else if (to === ep) add(from, to, to - up);
        }
        continue;
      }
      for (const line of REACH[type][from]) {
        for (const to of line) {
          if (board[to] < 0) {
            add(from, to);
            continue;
          }
          if ((board[to] >= 6 ? 1 : 0) === them) add(from, to, to);
          break;
        }
      }
    }

    if (this.castling & (us ? 12 : 3) && !this.attacked(king, them)) {
      for (const { right, king: from, to, rook, empty, pass } of CASTLES) {
        if (from !== king || !(this.castling & right)) continue;
        if (empty.every((sq) => board[sq] < 0) && !this.attacked(pass, them)) add(from, to, -1, -1, { ...rook });
      }
    }
    return moves;
  }

  /** The position after a move, given as a Move or in UCI form. Throws if it is illegal. */
  play(moveOrUci) {
    const { from, to, piece, captureSquare, promotion, castle } = this.#legal(moveOrUci);
    const us = this.stm, next = this.clone(), { board } = next;
    board[from] = -1;
    if (captureSquare >= 0) board[captureSquare] = -1;
    board[to] = promotion < 0 ? piece : us * 6 + promotion;
    if (castle) {
      board[castle.to] = board[castle.from];
      board[castle.from] = -1;
    }
    next.stm = us ^ 1;
    next.castling &= KEEPS[from] & KEEPS[to];
    next.ep = -1;
    next.half = piece % 6 === PAWN || captureSquare >= 0 ? 0 : this.half + 1;
    next.full = this.full + us;

    // The square counts only if a pawn can really capture there, so that equal
    // positions have equal FENs.
    if (piece % 6 === PAWN && Math.abs(to - from) === 16) {
      const passed = (from + to) / 2, taker = (us ^ 1) * 6 + PAWN;
      if (PAWN_TAKES[us][passed].some((sq) => board[sq] === taker)) {
        next.ep = passed;
        if (!next.legalMoves().some((m) => m.piece === taker && m.to === passed)) next.ep = -1;
      }
    }
    return next;
  }

  /** The move as people write it: "Nbd7", "exd6", "O-O", "e8=Q#". */
  moveSan(moveOrUci) {
    const move = this.#legal(moveOrUci);
    const { from, to, piece, captured, promotion, castle } = move;
    let san;
    if (castle) san = to > from ? 'O-O' : 'O-O-O';
    else if (piece % 6 === PAWN) {
      san = (captured < 0 ? '' : NAMES[from][0] + 'x') + NAMES[to] + (promotion < 0 ? '' : '=' + LETTERS[promotion]);
    } else {
      const rivals = this.legalMoves().filter((m) => m.piece === piece && m.to === to && m.from !== from);
      let origin = '';
      if (rivals.length) {
        if (rivals.every((m) => (m.from & 7) !== (from & 7))) origin = NAMES[from][0];
        else if (rivals.every((m) => m.from >> 3 !== from >> 3)) origin = NAMES[from][1];
        else origin = NAMES[from];
      }
      san = LETTERS[piece % 6] + origin + (captured < 0 ? '' : 'x') + NAMES[to];
    }
    const next = this.play(move);
    if (!next.inCheck()) return san;
    return san + (next.legalMoves().length ? '+' : '#');
  }

  /**
   * "What if": the piece dropped on any square, whatever the rules of movement
   * say; what stood there is gone. The side to move stays, castling and en
   * passant end. Null if there is no piece, the square is its own or holds a
   * king, or a pawn would stand on the first or last rank.
   */
  place(from, to) {
    const piece = this.board[from] ?? -1;
    if (piece < 0 || from === to || !(to >= 0 && to < 64)) return null;
    if (this.board[to] >= 0 && this.board[to] % 6 === KING) return null;
    if (piece % 6 === PAWN && (to < 8 || to >= 56)) return null;
    const next = this.clone();
    next.board[from] = -1;
    next.board[to] = piece;
    next.castling = 0;
    next.ep = -1;
    return next;
  }

  #legal(moveOrUci) {
    const uci = typeof moveOrUci === 'string' ? moveOrUci : moveOrUci?.uci;
    const move = this.legalMoves().find((m) => m.uci === uci);
    if (!move) throw new Error(`Illegal move ${uci} in ${this.toFen()}`);
    return move;
  }
}
