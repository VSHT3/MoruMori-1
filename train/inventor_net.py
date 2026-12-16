"""The engine's network in numpy, for the offline studies in docs/inventor.md.

`load(path)` reads a MGNA v2 file (one input bucket); `features(fens)` gives
the hidden layer as the output layer sees it, side to move first:
clamp(acc, 0, 255) / 255 per view, 2 * HIDDEN floats, and the engine's
integer evaluation of each position (checked against the engine's logs).
"""

import numpy as np

PIECES = "PNBRQKpnbrqk"


class Net:
    def __init__(self, path):
        b = open(path, "rb").read()
        w = np.frombuffer(b[:64], dtype="<u4")
        assert b[:4] == b"MGNA" and w[1] == 2
        self.hidden, ib, self.ob = int(w[2]), int(w[3]), int(w[4])
        assert ib == 1, "one input bucket only"
        self.qb = int(w[13])
        body = np.frombuffer(b[64:], dtype="<i2")
        h = self.hidden
        n_ft = 768 * h
        self.ft = body[:n_ft].reshape(768, h).astype(np.int32)
        self.ft_bias = body[n_ft:n_ft + h].astype(np.int32)
        o = n_ft + h
        self.out = body[o:o + self.ob * 2 * h].reshape(self.ob, 2 * h).astype(np.int64)
        o += self.ob * 2 * h
        self.out_bias = np.frombuffer(b[64 + 2 * o:], dtype="<i4").astype(np.int64)


def parse(fen):
    """(board: 64 piece codes or -1, side to move) from a FEN."""
    parts = fen.split()
    board = [-1] * 64
    rank, file = 7, 0
    for c in parts[0]:
        if c == "/":
            rank, file = rank - 1, 0
        elif c.isdigit():
            file += int(c)
        else:
            board[rank * 8 + file] = PIECES.index(c)
            file += 1
    return board, (0 if parts[1] == "w" else 1)


def indices(board, stm):
    """Feature indices of both views, side to move's first (padded with -1)."""
    out = np.full((2, 32), -1, dtype=np.int64)
    for v, persp in enumerate((stm, stm ^ 1)):
        ksq = board.index(5 + 6 * persp)
        k = ksq ^ (persp * 56)
        flip = (persp * 56) ^ (7 if k & 7 >= 4 else 0)
        n = 0
        for sq, p in enumerate(board):
            if p >= 0:
                out[v, n] = ((p // 6) ^ persp) * 384 + (p % 6) * 64 + (sq ^ flip)
                n += 1
    return out


def features(net, fens, batch=4096):
    """Hidden activations (N, 2H) float32 in [0, 1], engine eval (N,), piece count (N,)."""
    n = len(fens)
    h = net.hidden
    acts = np.empty((n, 2 * h), dtype=np.float32)
    evals = np.empty(n, dtype=np.int64)
    count = np.empty(n, dtype=np.int64)
    ft = np.vstack([net.ft, np.zeros((1, h), dtype=np.int32)])  # row -1 -> zeros
    for s in range(0, n, batch):
        idx = []
        for i, fen in enumerate(fens[s:s + batch]):
            board, stm = parse(fen)
            idx.append(indices(board, stm))
            count[s + i] = sum(p >= 0 for p in board)
        idx = np.stack(idx)  # (B, 2, 32)
        acc = ft[idx].sum(axis=2) + net.ft_bias  # (B, 2, H)
        x = np.clip(acc, 0, 255).astype(np.int64)
        bucket = np.minimum((count[s:s + len(idx)] - 2) // 4, net.ob - 1)
        w = net.out[bucket]  # (B, 2H)
        xx = (x * x).reshape(len(idx), 2 * h)
        total = (xx * w).sum(axis=1)
        q = np.trunc(total / 255).astype(np.int64)  # Rust: sum / QA toward zero
        num = (q + net.out_bias[bucket]) * 400
        evals[s:s + len(idx)] = np.sign(num) * (np.abs(num) // (255 * net.qb))
        acts[s:s + len(idx)] = x.reshape(len(idx), 2 * h) / 255.0
    return acts, evals, count
