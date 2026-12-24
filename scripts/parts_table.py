#!/usr/bin/env python3
"""What each quiet history says of reduced moves, by budget (think lines of the count build)."""
import json, math, sys

W = [120, 76, 130, 126, 114]
NAMES = ["from-to", "pawn", "one", "two", "four"]
GROUPS = ["2-3", "4-6", "7-9", "10-13", "14+"]


def solve(a, b):
    n = len(b)
    m = [r[:] + [b[i]] for i, r in enumerate(a)]
    for i in range(n):
        p = max(range(i, n), key=lambda r: abs(m[r][i]))
        m[i], m[p] = m[p], m[i]
        for r in range(n):
            if r != i:
                f = m[r][i] / m[i][i]
                m[r] = [x - f * y for x, y in zip(m[r], m[i])]
    return [m[i][n] / m[i][i] for i in range(n)]


for f in sys.argv[1:]:
    tot = [[0.0] * 21 for _ in range(10)]
    flow = [[0, 0] for _ in range(5)]
    nodes = lost = 0
    known = dict.fromkeys(("lost", "lopen", "lshal", "lgone"), 0)
    state = {}
    for line in open(f):
        r = json.loads(line)
        nodes += r["nodes"]
        for i, row in enumerate(r["parts"]):
            for j, x in enumerate(row):
                tot[i][j] += x
        for i, (n, s) in enumerate(r["flow"]):
            flow[i][0] += n
            flow[i][1] += s
        for k in known:
            known[k] += r[k + "_o"]
    print("==", f, f"{nodes / 1e6:.0f}M nodes")
    print("   a perfect memory would save % of nodes:", {k: round(100 * v / nodes, 2) for k, v in known.items()})
    print("   lessons per 1000 nodes and their mean:", " ".join(f"{n}: {1000 * a / nodes:.0f} x {s / max(a, 1):+.0f} = {s / nodes:+.1f}/node" for n, (a, s) in zip("swing hashcut unanswered cutoff malus".split(), flow)))
    for g in range(5):
        miss, hit = tot[2 * g], tot[2 * g + 1]
        if hit[0] < 200:
            continue
        mu = [[v[1 + i] / v[0] for i in range(5)] for v in (miss, hit)]
        cov = [[0.0] * 5 for _ in range(5)]
        n = miss[0] + hit[0]
        for v, m in zip((miss, hit), mu):
            at = 6
            for i in range(5):
                for j in range(i, 5):
                    c = v[at] - v[0] * m[i] * m[j]
                    cov[i][j] += c / n
                    if i != j:
                        cov[j][i] += c / n
                    at += 1
        d = [b - a for a, b in zip(*mu)]

        def gap(w):
            var = sum(w[i] * w[j] * cov[i][j] for i in range(5) for j in range(5))
            return sum(x * y for x, y in zip(w, d)) / math.sqrt(var)

        best = solve(cov, d)
        k = sum(W) / sum(best)
        single = " ".join(f"{NAMES[i]} {d[i] / math.sqrt(cov[i][i]):.2f}" for i in range(5))
        means = " ".join(f"{x:.0f}" for x in mu[0])
        print(f"   depth {GROUPS[g]:6s} gap today {gap(W):.3f}, best weights {gap(best):.3f} [{' '.join(f'{x * k:.0f}' for x in best)}]; alone: {single}; means of misses {means}")
