#!/usr/bin/env python3
"""What a score is worth in results, by piece count, in one or more record files.

    scripts/phase_scale.py NAME=RECORDS.bin [NAME=RECORDS.bin ...]

For each file: over its game positions with a quiet best move, the scale k
for which sigmoid(score / k) fits the results best, for each of the
network's eight piece-count groups (2-5, 6-9, ..., 30-32), the draw rate,
and the mean result by score bin. With two files or more the columns stand
side by side, so that games played at different node budgets can be
compared.

The scores of the files must come from one process for that comparison to
mean anything: rescore each file first with the same binary and budget,

    MoruMori-1 relabel IN.bin OUT.bin nodes 1250 threads 8

and give the OUT files here (EXPERIMENTS.md, "What a score is worth depends
on the phase and on how strong the play after it is").
"""

import sys

import numpy as np

RECORD = 32


def load(path):
    a = np.fromfile(path, dtype=np.uint8)
    a = a[: len(a) // RECORD * RECORD].reshape(-1, RECORD)
    flags = a[:, 27]
    score = a[:, 24:26].copy().view("<i2")[:, 0].astype(np.float64)
    result = a[:, 26].astype(np.float64) / 2
    black = (flags & 1) == 1
    score = np.where(black, -score, score)             # for the side to move
    result = np.where(black, 1 - result, result)
    pieces = np.unpackbits(a[:, 0:8], axis=1).sum(1)
    # Game positions whose result is usable and whose best move was quiet.
    keep = ((flags & 4) == 0) & ((flags & 2) == 0)
    return score[keep], result[keep], pieces[keep]


def fit_k(score, result):
    grid = np.geomspace(40, 800, 400)
    return grid[np.argmin([np.mean((1 / (1 + np.exp(-score / k)) - result) ** 2) for k in grid])]


def main():
    if len(sys.argv) < 2 or any("=" not in arg for arg in sys.argv[1:]):
        sys.exit(__doc__)
    sets = [(name, load(path)) for name, path in (arg.split("=", 1) for arg in sys.argv[1:])]
    for name, (score, result, _) in sets:
        print(f"{name}: {len(score):,} positions, mean result {result.mean():.4f}, "
              f"draws {np.mean(result == 0.5):.3f}, k {fit_k(score, result):.0f}")
    print("\npieces   " + "  ".join(f"k {name:>8}" for name, _ in sets) + "   positions")
    for group in range(8):
        low, high = 2 + 4 * group, (5 + 4 * group if group < 7 else 32)
        cells, counts = [], []
        for _, (score, result, pieces) in sets:
            mask = (pieces >= low) & (pieces <= high)
            cells.append(f"{fit_k(score[mask], result[mask]):10.0f}" if mask.sum() > 1000 else f"{'-':>10}")
            counts.append(str(int(mask.sum())))
        print(f"{low:2d}-{high:2d}    " + "  ".join(cells) + "   " + " ".join(counts))
    print("\nscore       " + "  ".join(f"{name:>8}" for name, _ in sets) + "   (mean result for the side to move)")
    edges = [-2000, -600, -400, -300, -200, -150, -100, -60, -30, 0, 30, 60, 100, 150, 200, 300, 400, 600, 2000]
    for low, high in zip(edges[:-1], edges[1:]):
        cells = []
        for _, (score, result, _) in sets:
            mask = (score >= low) & (score < high)
            cells.append(f"{result[mask].mean():8.4f}" if mask.any() else f"{'-':>8}")
        print(f"{low:5d}..{high:5d} " + "  ".join(cells))


if __name__ == "__main__":
    main()
