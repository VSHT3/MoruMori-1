#!/usr/bin/env python3
"""Find the `partnernodes` at which another build of ours is level with this one.

    scripts/partner_nodes.py target/release/MoruMori-1 PARTNER [--nodes 5000]
        [--threads N] [--start N] [--games 500] [--margin 2] [--dir /tmp]

Plays games with `datagen` itself, exactly as the data will be made (this
build searches every position, also the partner's), and fits this build's
score against the logarithm of the partner's nodes over all games so far. It
ends once the score at the number it proposes is known to within --margin
percent (95%), then prints that number. The records are thrown away.
"""
import argparse
import math
import os
import re
import subprocess
import tempfile

ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("engine")
ap.add_argument("partner")
ap.add_argument("--nodes", type=int, default=5000)
ap.add_argument("--threads", type=int, default=os.cpu_count())
ap.add_argument("--start", type=int, help="first guess (default: --nodes)")
ap.add_argument("--games", type=int, default=500, help="games per step")
ap.add_argument("--margin", type=float, default=2.0, help="percent")
ap.add_argument("--dir", default=None)
args = ap.parse_args()

# Before any data: a doubling is worth about 100 Elo, 0.58 in log-odds, give
# or take a half of that.
SLOPE, SLOPE_SD = 100 * math.log(10) / 400, 50 * math.log(10) / 400


def play(nodes, step):
    with tempfile.TemporaryDirectory(dir=args.dir) as d:
        cmd = [os.path.abspath(args.engine), "datagen", f"{d}/x.bin", "threads", args.threads, "nodes", args.nodes,
               "games", args.games, "seed", 1000 + step, "partner", os.path.abspath(args.partner), "partnernodes", nodes]
        out = subprocess.run(list(map(str, cmd)), capture_output=True, text=True, cwd=d)
    found = re.findall(r"this build scores .*?\(\+(\d+) =(\d+) -(\d+)\), (\d+) games given up", out.stdout)
    if out.returncode or not found:
        raise SystemExit(f"datagen failed:\n{out.stdout[-2000:]}{out.stderr[-2000:]}")
    return tuple(map(int, found[-1]))


def fit(runs):
    """Log-odds of our score = a - b x, x = log2(partner nodes / nodes); returns a, b, covariance."""
    a, b = 0.0, SLOPE
    for _ in range(50):
        g = [0.0, (SLOPE - b) / SLOPE_SD**2]
        h = [[1e-9, 0.0], [0.0, 1 / SLOPE_SD**2]]
        for x, n, score, var in runs:
            p = 1 / (1 + math.exp(b * x - a))
            w = p * (1 - p)
            # Draws make a game's score vary less than a coin's.
            k = n / var
            e = score - p
            g[0] += k * e * w
            g[1] += -k * e * w * x
            h[0][0] += k * w * w
            h[0][1] -= k * w * w * x
            h[1][1] += k * w * w * x * x
        det = h[0][0] * h[1][1] - h[0][1] ** 2
        cov = [[h[1][1] / det, -h[0][1] / det], [-h[0][1] / det, h[0][0] / det]]
        a += cov[0][0] * g[0] + cov[0][1] * g[1]
        b += cov[0][1] * g[0] + cov[1][1] * g[1]
    return a, b, cov


nodes, runs = args.start or args.nodes, []
for step in range(20):
    w, d, l, failed = play(nodes, step)
    n = w + d + l
    # Half a win and half a loss more, so that no score is 0 or 1.
    score = (w + 0.5 + d / 2) / (n + 1)
    var = max((w + d / 4) / n - score**2, 0.02)
    x = math.log2(nodes / args.nodes)
    runs.append((x, n, score, var))
    a, b, cov = fit(runs)
    level = a / b
    sd = math.sqrt(cov[0][0] - 2 * level * cov[0][1] + level**2 * cov[1][1])
    margin = 1.96 * sd * 0.25 * 100
    print(f"partnernodes {nodes}: {100 * score:.2f}% (+{w} ={d} -{l}, {failed} given up); level at "
          f"{args.nodes * 2**level:.0f}, where the score is 50 +/- {margin:.2f}%", flush=True)
    # Not further than a factor of four at a time.
    nodes = max(1, round(args.nodes * 2 ** max(x - 2, min(x + 2, level))))
    if margin <= args.margin and abs(level - x) < 0.5:
        break
print(nodes)
