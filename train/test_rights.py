#!/usr/bin/env python3
"""The rows of rooks that may still castle, from the record to the engine: python3 train/test_rights.py [ENGINE NET.nnue]

Every set of rights on boards where the answer is known by construction, given in the row, or taken from king and
rook at home where the row does not say; in Chess960 too. Unpacker, integer_accumulators and record_fen have to
agree with it, and with ENGINE and a network of its shape the engine as well.
"""
import sys

import numpy as np
import torch

import train as T

CORNERS = (7, 0, 63, 56)
START = {**{s: c for s, c in enumerate((3, 1, 2, 4, 5, 2, 1, 3))}, **{s: 0 for s in range(8, 16)},
         **{s: 6 for s in range(48, 56)}, **{56 + s: 6 + c for s, c in enumerate((3, 1, 2, 4, 5, 2, 1, 3))}}


def record(board, stm, rights):
    """rights: the four bits, or None for a row that does not say."""
    r = np.zeros(T.RECORD, np.uint8)
    squares = sorted(board)
    r[:8] = np.frombuffer(sum(1 << s for s in squares).to_bytes(8, "little"), np.uint8)
    for i, s in enumerate(squares):
        r[8 + i // 2] |= board[s] << (4 * (i & 1))
    r[26] = 2 if rights is None else 2 | T.RIGHTS_KNOWN | rights << 4
    r[27] = stm | 16  # LABELLED_FLAG of shuffled rows is nobody's right
    r[28], r[29] = (next(s for s in squares if board[s] == king) for king in (5, 11))
    return r


def cases():
    """(record, [(square, colour)] of the rooks that may still castle)"""
    rng = np.random.default_rng(1)
    # (The pawns keep the kings out of check, where the engine has no evaluation.)
    bare = {4: 5, 12: 0, 60: 11, 52: 6, 0: 3, 7: 3, 56: 9, 63: 9}
    for board in (START, bare, {**bare, 3: 3, 5: 3, 59: 9, 62: 9, 20: 4, 34: 10}):
        for stm in (0, 1):
            for rights in range(16):
                yield record(board, stm, rights), [(CORNERS[i], i // 2) for i in range(4) if rights >> i & 1]
            yield record(board, stm, None), [(s, i // 2) for i, s in enumerate(CORNERS)]
    # A row that does not say: a rook or a king that is not at home has no right.
    for gone in (0, 7, 56, 63):
        yield record({s: c for s, c in bare.items() if s != gone}, 0, None), [(s, i // 2) for i, s in enumerate(CORNERS) if s != gone]
    yield record({**{s: c for s, c in bare.items() if s != 4}, 3: 5}, 1, None), [(63, 1), (56, 1)]
    yield record({**{s: c for s, c in bare.items() if s != 7}, 6: 3}, 1, None), [(0, 0), (63, 1), (56, 1)]
    # Chess960: the outermost rooks beside the king, and once more with another rook between.
    for _ in range(200):
        board, rooks = {s: START[s] for s in (*range(8, 16), *range(48, 56))}, []
        for colour, home in ((0, 0), (1, 56)):
            a, king, h = sorted(rng.choice(8, 3, replace=False).tolist())
            board |= {home + a: 6 * colour + 3, home + king: 6 * colour + 5, home + h: 6 * colour + 3}
            if h - king > 1 and rng.integers(2):
                board[home + h - 1] = 6 * colour + 3
                del board[(8, 55)[colour]]  # a third rook was a pawn
            rooks += [(home + h, colour), (home + a, colour)]
        rights = int(rng.integers(16))
        yield record(board, int(rng.integers(2)), rights), [r for i, r in enumerate(rooks) if rights >> i & 1]


def main():
    records, rooks = zip(*cases())
    rec = torch.from_numpy(np.stack(records))
    layout = T.king_bucket_layouts()[8]
    with_rights, without = (T.Unpacker(layout, "cpu", rights=on)(rec) for on in (True, False))
    pad = 8 * 768
    rng = np.random.default_rng(2)
    table = np.concatenate((rng.integers(-60, 60, (pad, 64)), np.zeros((1, 64), int)))
    net = T.Net(64, layout)
    for i, r in enumerate(records):
        assert sorted(T.record_rooks(r)) == sorted(rooks[i]), T.record_fen(r)
        stm, kings = r[27] & 1, (int(r[28]), int(r[29]))
        for side, slot in ((stm, 0), (stm ^ 1, 1)):
            king = kings[side] ^ 56 * side
            mirror = 7 if king % 8 > 3 else 0
            bucket = layout[(king ^ mirror) // 8 * 4 + (king ^ mirror) % 8]
            # A pawn of the rook's colour on its square, turned and mirrored as any piece.
            want = sorted(bucket * 768 + 384 * (c != side) + (s ^ 56 * side ^ mirror) for s, c in rooks[i])
            got = with_rights[slot][i].tolist()
            assert got[:32] == without[slot][i].tolist() and sorted(x for x in got[32:] if x != pad) == want, (T.record_fen(r), side)
            assert set(want) <= {b * 768 + x for b in range(8) for x in T.CASTLING_ROWS}
            # The integers of a network with threat rows (none here), against the rows picked.
            acc = T.integer_accumulators(net, table[:pad], np.zeros(64, int), r, np.zeros((T.TH.FEATURES, 64), int))[0][side]
            assert (acc == table[got].sum(0)).all(), T.record_fen(r)
    assert with_rights[0].shape[1] == 36 and (with_rights[0][:17] != pad).sum(1).max() == 36, "32 men and four rights are 36 rows"
    assert (with_rights[4] == without[4]).all() and set(with_rights[4].tolist()) <= {0.0, 1.0}, "the rights are no part of the result"
    print(f"{len(records)} records: the rows of the rooks that may still castle are right")
    if len(sys.argv) > 2:
        import join_nets
        import own_drawers
        data = open(sys.argv[2], "rb").read()
        assert own_drawers.read_front(data).answers is None or own_drawers.read_front(data).answers[0] == 1, "a file with one network"
        T.integer_eval = T.integer_eval_sparse
        T.verify_against_engine(*join_nets.read(data), sys.argv[2], records, sys.argv[1])


if __name__ == "__main__":
    main()
