#!/usr/bin/env python3
"""Two rulers for networks, read together: does a net tell the MOVES of a position apart, and does it know RESULTS?

    rulers.py DATA.npz ANSWERS.npz BASE NET...

ANSWERS.npz holds for every net NAME two arrays of centipawns, seen by the side to move: NAME|leaf for the leaves and
NAME|game for the game rows of DATA.npz. DATA.npz holds
  leaf_group, leaf_game, leaf_white (1 or -1), leaf_men, leaf_deep   leaves of search trees: which tree, which game, who is
      to move, men on the board, and the score of a deeper search of our own, White's view
  game_id, game_result, game_men                                    quiet rows of games no net was trained on, result for
      the side to move

Moves: the differences inside a group of leaves of one tree against those of the deeper scores, in winning chances at 400,
one factor for the net and a tempo. Results: squared error against the result, one factor for each group of men.
Both x1e-5, base minus net, so plus is better. FORECAST = 0.46 x moves + 0.206 x results, in Elo at 10+0.1, was fitted on 60
played pairs of our own nets (EXPERIMENTS.md, "Two rulers together"). The margins hold the noise of the rows only.
"""
import sys

import numpy as np

MOVES, RESULTS = 0.46, 0.206


def chance(x):
    return 1 / (1 + np.exp(-np.clip(x, -30, 30)))


def group(men):
    return np.minimum((men.astype(int) - 2) // 4, 7)


def margin(d, g):
    """Mean of d x1e5 and its 95% margin, rows of one game counted together."""
    m, n, s = d.mean(), np.bincount(g), np.bincount(g, d)
    return 1e5 * m, 1.96e5 * np.sqrt(((s - m * n) ** 2).sum()) / len(d)


class Rulers:
    def __init__(self, data):
        self.d = data
        self.leaf_group = np.unique(data["leaf_group"], return_inverse=True)[1]
        self.leaf_game = np.unique(data["leaf_game"], return_inverse=True)[1]
        self.game_id = np.unique(data["game_id"], return_inverse=True)[1]
        self.size = np.bincount(self.leaf_group)
        w = data["leaf_white"].astype(float)
        self.tempo = np.stack([self.inside(w), self.inside(w * (data["leaf_men"] / 16 - 1))], 1)
        self.truth = self.inside(chance(data["leaf_deep"] / 400))

    def inside(self, x):
        return x - (np.bincount(self.leaf_group, x) / self.size)[self.leaf_group]

    def sized(self, x, ref, men):
        """x as loud as ref in every group of men."""
        b = group(men)
        return x * np.array([np.abs(ref[b == k]).mean() / max(np.abs(x[b == k]).mean(), 1e-9) if (b == k).any() else 1
                             for k in range(8)])[b]

    def moves(self, x, ref):
        x = self.sized(x.astype(float), ref, self.d["leaf_men"]) * self.d["leaf_white"]
        a = np.c_[self.inside(chance(x / 400)), self.tempo]
        return (self.truth - a @ np.linalg.lstsq(a, self.truth, rcond=None)[0]) ** 2

    def results(self, x):
        b, y, out = group(self.d["game_men"]), self.d["game_result"], np.zeros(len(x))
        for k in range(8):
            q = b == k
            if not q.any():
                continue
            v, f = x[q].astype(float) / 100, 1.0
            for _ in range(10):
                p = chance(f * v)
                j = p * (1 - p) * v
                f -= (j @ (p - y[q])) / (j @ j)
            out[q] = (chance(f * v) - y[q]) ** 2
        return out


def main():
    data, answers, base, nets = np.load(sys.argv[1]), np.load(sys.argv[2]), sys.argv[3], sys.argv[4:]
    r, ref = Rulers(data), answers[base + "|leaf"]
    m0, r0 = r.moves(ref, ref), r.results(answers[base + "|game"])
    for n in nets:
        m = margin(m0 - r.moves(answers[n + "|leaf"], ref), r.leaf_game)
        s = margin(r0 - r.results(answers[n + "|game"]), r.game_id)
        print(f"{n} over {base}: moves {m[0]:+.1f} +/- {m[1]:.1f}, results {s[0]:+.1f} +/- {s[1]:.1f}, "
              f"forecast {MOVES * m[0] + RESULTS * s[0]:+.1f} (rows' noise +/- {np.hypot(MOVES * m[1], RESULTS * s[1]):.1f})")


if __name__ == "__main__":
    main()
