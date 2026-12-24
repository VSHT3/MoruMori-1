#!/usr/bin/env python3
"""probe_table.py NAME...: out/NAME.*.probe, one block of columns per budget."""
import glob, math, sys
from collections import defaultdict

KINDS = "rfp far razor null probcut multi look count hope hist see chope csee".split()
EDGES = [(1, 2), (3, 5), (6, 7), (8, 10), (11, 13), (14, 17), (18, 22), (23, 99)]


def bucket(d):
    return next(i for i, (a, b) in enumerate(EDGES) if a <= d <= b)


res, seen, searches = {}, {}, {}
for name in sys.argv[1:]:
    r, s, n = defaultdict(list), [[0] * 8 for _ in KINDS], 0
    for f in glob.glob(f"out/{name}.*.probe"):
        for line in open(f):
            p = line.split()
            if p[0] == "seen":
                n += 1
                for k, row in enumerate(p[1:]):
                    for b, x in enumerate(row.split(",")):
                        s[k][b] += int(x)
            elif len(p) == 10:
                k, d, ply, w, wrong, miss, cost, used, aside, root = map(int, p)
                r[k, bucket(d)].append((w, wrong, miss, cost, used, aside, ply))
    res[name], seen[name], searches[name] = r, s, n
    print(name, n, "searches,", sum(len(v) for v in r.values()), "questions")
print("each block: decisions a search | wrong % +/- | mean miss cp | judge's nodes a decision | those nodes per mistake (thousands)")
for k, kind in enumerate(KINDS):
    print(kind)
    for b in range(2, 8):
        out = []
        for name in sys.argv[1:]:
            v = [x for x in res[name][k, b] if x[1] < 2]
            if len(v) < 30:
                out.append(" " * 50)
                continue
            W = sum(x[0] for x in v)
            p = sum(x[0] * x[1] for x in v) / W
            eff = W * W / sum(x[0] ** 2 for x in v)
            se = math.sqrt(max(p, 1 / eff) * (1 - p) / eff)
            miss = [min(abs(x[2]), 300) for x in v if x[1]]
            cost = sum(x[0] * x[3] for x in v) / W
            out.append(f"{seen[name][k][b] / searches[name]:9.0f} {100 * p:6.2f} +/-{196 * se:5.2f} {sum(miss) / max(1, len(miss)):5.0f} {cost:8.0f} {cost / max(p, 1e-9) / 1000 if p else 0:7.0f}")
        print(f"  depth {EDGES[b][0]:2d}-{EDGES[b][1]:2d}", " | ".join(out))
