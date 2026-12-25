#!/usr/bin/env python3
"""How high do networks rank the quiet move of a deep search?

    MoruMori-1 moveruler IN.bin OUT root 400000 child 8000 threads T
    scripts/moveruler.py OUT NEW=new.i16 BASE=base.i16 [MORE=more.i16 ...]

OUT and OUT.roots are described in src/moveruler.rs. An answer file holds the
static evaluation of one network for the 32-byte records of OUT, in its order:
int16, eighths of a centipawn, for the side to move there (the opponent of the
side whose moves are compared).

Every network first gets one size for each of eight groups of men, fitted to
the values of the moves; no match result is in it. Then, per position:
    A  share of the quiet moves that stand above the deep move
    B  minus the log chance of the deep move among them, exp(answer / T), with
       T the best of 15 to 140 centipawns for each network
Printed: how much better each network is than the last one named, times 100,
with a 95% margin. The Elo of a unit of B was 3.7 on 51 old pairs and 5.6 on
17 pairs of recipes. It held between networks taught alike on the same kind of
rows and failed between networks taught by different targets (EXPERIMENTS.md,
"A ruler from the order of quiet moves").
"""
import sys
import numpy as np

TEMPERATURES = (15, 25, 40, 60, 90, 140)


def chance(x):
    return 1 / (1 + np.exp(-np.clip(x, -30, 30)))


class Judge:
    def __init__(self, path):
        moves = np.fromfile(path, np.uint8).reshape(-1, 40)
        number = moves[:, 32:36].copy().view("<u4")[:, 0]
        self.order = np.argsort(number, kind="stable")
        moves = moves[self.order]
        _, self.root = np.unique(number[self.order], return_inverse=True)
        self.size = np.bincount(self.root)
        self.start = np.r_[0, np.cumsum(self.size)[:-1]]
        self.value = moves[:, 36:38].copy().view("<i2")[:, 0] / 400
        self.best = np.flatnonzero(moves[:, 38])
        men = np.bitwise_count(moves[:, :8].copy().view("<u8")[:, 0]).astype(int)
        self.group = np.minimum((men - 2) // 4, 7)

    def forms(self, path):
        x = -np.fromfile(path, "<i2")[self.order].astype(float) / 8
        for g in range(8):
            q = self.group == g
            if not q.any():
                continue
            z, target, w = x[q] / 400, chance(self.value[q]), 1 / self.size[self.root[q]]
            f = 1.0
            for _ in range(12):
                p = chance(f * z)
                slope = p * (1 - p) * z
                f -= (w * slope @ (p - target)) / (w * slope @ slope)
            x[q] *= f
        deep = x[self.best]
        above = (x > deep[self.root]) + 0.5 * (x == deep[self.root])
        rank = (np.add.reduceat(above, self.start) - 0.5) / (self.size - 1)
        top = np.maximum.reduceat(x, self.start)
        logs = [
            np.log(np.add.reduceat(np.exp((x - top[self.root]) / t), self.start)) - (deep - top) / t
            for t in TEMPERATURES
        ]
        return rank, min(logs, key=np.mean)


def main():
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    judge = Judge(sys.argv[1])
    nets = [a.split("=", 1) for a in sys.argv[2:]]
    forms = {name: judge.forms(path) for name, path in nets}
    base = nets[-1][0]
    for name, _ in nets[:-1]:
        parts = []
        for k, form in enumerate("AB"):
            d = 100 * (forms[base][k] - forms[name][k])
            parts.append(f"{form} {d.mean():+.2f} +/- {1.96 * d.std() / np.sqrt(len(d)):.2f}")
        print(f"{name} - {base}: {', '.join(parts)}  ({len(d)} positions)")


if __name__ == "__main__":
    main()
