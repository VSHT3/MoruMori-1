"""Which men are captured soon after a position, read from the rest of its game (train/shuffle.py --fates, train.py --fate).

A game's records stand one after the other, so every man can be followed from
one to the next. For each man of a position: is it captured within the next
`ahead` records? The answer goes into the row's last four bytes, bit i for
the i-th man in the order of the record (ascending squares). These bytes held
the kings' squares, which the piece codes tell as well, and the ply, which the
trainer does not read. Positions beside a game have no game after them: their
bits are 0, and train.py leaves them out by their flag.
"""

import numpy as np

EMPTY, GONE = 12, 64
SIBLING_FLAG = 8  # in byte 27, see src/datagen.rs


def men(data):
    """Which squares are occupied [n, 64], and the codes in the record's order, one after the other."""
    there = np.unpackbits(data[:, :8], axis=1, bitorder="little").astype(bool)
    codes = np.stack((data[:, 8:24] & 15, data[:, 8:24] >> 4), axis=2).reshape(-1, 32)
    return there, codes[np.arange(32) < there.sum(1)[:, None]]


def pair_up(row_a, key_a, row_b, key_b):
    """For each a the index of the b of the same row and key (the i-th a of a kind takes the i-th b), or -1."""
    def numbered(row, key):
        order = np.lexsort((np.arange(len(row)), key, row))
        kind = row[order] * 32 + key[order]
        first = np.flatnonzero(np.r_[True, kind[1:] != kind[:-1]]) if len(kind) else np.empty(0, np.int64)
        nth = np.arange(len(kind)) - np.repeat(first, np.diff(np.r_[first, len(kind)]))
        return order, kind * 64 + nth

    out = np.full(len(row_a), -1, np.int64)
    if not len(row_a) or not len(row_b):
        return out
    (order_a, a), (order_b, b) = numbered(row_a, key_a), numbered(row_b, key_b)
    at = np.minimum(np.searchsorted(b, a), len(b) - 1)
    hit = b[at] == a
    out[order_a[hit]] = order_b[at[hit]]
    return out


BLOCK = 1 << 16  # records followed at a time, for the memory's sake


def fates(data, ply, ahead):
    """uint8 [n, 4]: bit i, whether the i-th man of a record is captured within `ahead` records (a power of two) of its game.

    `data` has to reach `ahead` records past the last one asked for. A game
    is a stretch of rising plies on one side of the sibling flag."""
    assert ahead > 0 and ahead & (ahead - 1) == 0, "ahead must be a power of two"
    out = np.empty((len(data), 4), np.uint8)
    for first in range(0, len(data), BLOCK):
        part = slice(first, first + BLOCK + ahead)
        out[first: first + BLOCK] = follow(data[part], ply[part], ahead)[:BLOCK]
    return out


def follow(data, ply, ahead):
    n = len(data)
    there, codes = men(data)
    board = np.full((n, 64), EMPTY, np.uint8)
    board[there] = codes
    beside = (data[:, 27] & SIBLING_FLAG) != 0
    follows = (ply[1:] > ply[:-1]) & ~beside[1:] & ~beside[:-1]
    # Where a man of record t stands in record t + 1: on its square, unless
    # that has changed; then where a man of its code has newly appeared; a
    # pawn may have become another man of its colour; else it is gone.
    to = np.tile(np.arange(GONE + 1, dtype=np.uint8), (n, 1))
    changed = (board[1:] != board[:-1]) & follows[:, None]
    row, sq = np.nonzero(changed & (board[:-1] != EMPTY))
    new_row, new_sq = np.nonzero(changed & (board[1:] != EMPTY))
    code, new_code = board[row, sq], board[new_row + 1, new_sq]
    match = pair_up(row, code.astype(np.int64), new_row, new_code.astype(np.int64))
    free = np.ones(len(new_row), bool)
    free[match[match >= 0]] = False
    pawns = np.flatnonzero((match < 0) & (code % 6 == 0))
    grown = np.flatnonzero(free & (new_code % 6 != 0) & ((new_sq < 8) | (new_sq >= 56)))
    second = pair_up(row[pawns], (code[pawns] // 6).astype(np.int64), new_row[grown], (new_code[grown] // 6).astype(np.int64))
    match[pawns[second >= 0]] = grown[second[second >= 0]]
    to[row, sq] = np.where(match >= 0, new_sq[match] if len(new_sq) else 0, GONE)
    # Twice as far each time; past the end of its game a man stays as it is.
    end = np.where(np.r_[~follows, True], np.arange(n), n)
    end = np.minimum.accumulate(end[::-1])[::-1]
    step = 1
    while step < ahead:
        to = to[np.minimum(np.arange(n) + step, end)[:, None], to]
        step *= 2
    lost = np.zeros((n, 32), np.uint8)
    lost[np.arange(32) < there.sum(1)[:, None]] = to[:, :GONE][there] == GONE
    return np.packbits(lost, axis=1, bitorder="little")
