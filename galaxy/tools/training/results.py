#!/usr/bin/env python3
"""The result of every game behind the training run, for the points of the scene Training.

    python3 tools/training/results.py OUT.bin record.bin ...

with the same record files, in the same order, as run.sh. Games are told apart
as there: a new one starts where the ply falls. Writes 2 bits per game, the
first game in the lowest bits of the first byte: 0 draw, 1 White won, 2 Black
won, 3 no usable result (a game with random moves in it).
"""

import json
import sys

import numpy as np

EXPLORED, BESIDE = 4, 8  # flags in byte 27, see src/datagen.rs
CODE = np.array([2, 0, 1], dtype=np.uint8)  # from byte 26: result for White, 0 loss, 1 draw, 2 win

out, files = sys.argv[1], sys.argv[2:]
found = []
mixed = 0
for path in files:
    records = np.memmap(path, dtype=np.uint8, mode="r").reshape(-1, 32)
    tail = np.array(records[:, 26:32])
    tail = tail[(tail[:, 1] & BESIDE) == 0]  # without the positions beside the games
    if not len(tail):
        continue
    ply = tail[:, 4:6].copy().view("<u2")[:, 0]
    start = np.flatnonzero(np.r_[True, ply[1:] <= ply[:-1]])
    end = np.r_[start[1:], len(ply)] - 1
    mixed += int((tail[start, 0] != tail[end, 0]).sum())
    found.append(np.where(tail[start, 1] & EXPLORED, 3, CODE[tail[start, 0]]).astype(np.uint8))

games = np.concatenate(found)
padded = np.r_[games, np.zeros(-len(games) % 4, dtype=np.uint8)].reshape(-1, 4)
(padded[:, 0] | padded[:, 1] << 2 | padded[:, 2] << 4 | padded[:, 3] << 6).astype(np.uint8).tofile(out)
counts = np.bincount(games, minlength=4).tolist()
print(json.dumps({"games": len(games), "draws": counts[0], "white": counts[1], "black": counts[2], "without": counts[3], "two results in one game": mixed}))
