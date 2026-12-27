#!/usr/bin/env python3
"""asks_table.py FILE...: the tables of asks_games.py's counts, one after the other; +/- is 95% over games."""
import json, math, sys
from functools import reduce


def add(a, b):
    if isinstance(a, list) and a and isinstance(a[0], str):
        return a
    return [add(x, y) for x, y in zip(a, b)] if isinstance(a, list) else a + b


def ratio(rows, num, den):
    """Ratio of sums and its 95% margin by the jackknife over games."""
    n, d = [num(r) for r in rows], [den(r) for r in rows]
    N, D, k = sum(n), sum(d), len(rows)
    if k < 2 or not D:
        return N / max(D, 1), 0.0
    v = [(N - a) / max(D - b, 1) for a, b in zip(n, d)]
    m = sum(v) / k
    return N / D, 1.96 * math.sqrt((k - 1) / k * sum((x - m) ** 2 for x in v))


pct = lambda t: f"{100 * t[0]:6.2f} +/- {100 * t[1]:.2f}%"
for path in sys.argv[1:]:
    rows = [json.loads(l) for l in open(path)]
    s = reduce(lambda a, b: {k: add(a[k], b[k]) for k in a}, rows)
    nodes = lambda r: sum(map(sum, r["nodes"]))
    total = lambda r: r["total"]
    N, T = nodes(s), s["total"]
    print(f"\n=== {path}: {len(rows)} seats, {s['searches']} searches, {N} nodes, asked {T}")
    print("asked a node", "%.4f +/- %.4f" % ratio(rows, total, nodes), " lone king", s["lone_king"] / N)
    print("\nnodes by how they end before the evaluation, % of all nodes: main, quiescence")
    for i, e in enumerate(s["ends"]):
        print(f"  {e:16s} {pct(ratio(rows, lambda r: r['nodes'][0][i], nodes))} {pct(ratio(rows, lambda r: r['nodes'][1][i], nodes))}")
    print("\nby depth (0=quiescence,1,2,3,4-5,6-8,9-13,14+): share of nodes %, ends in % of them")
    for b, row in enumerate(s["depths"]):
        print(f"  {b}: {100 * sum(row) / N:6.2f}  " + " ".join(f"{100 * x / max(sum(row), 1):5.1f}" for x in row))
    print("\nchild asked for early, how it ended:", {e: round(100 * x / max(sum(s['after']), 1), 3) for e, x in zip(s["ends"], s["after"]) if x})
    print("\nplaces, % of all asks; by depth; around (none, null, probcut, test)")
    for p, name in enumerate(s["places"]):
        print(f"  {name:13s} {pct(ratio(rows, lambda r: sum(r['asked'][p]), total))} | " + " ".join(f"{100 * x / T:5.2f}" for x in s["asked"][p])
              + " | " + " ".join(f"{100 * x / T:5.2f}" for x in s["around"][p]))
    print("  nodes around: " + " ".join(f"{100 * x / N:5.2f}" for x in s["nodes_around"]), " child of a pass: nodes %.3f%%, asked %.3f%% of asks" % (100 * s["passed"][0] / N, 100 * s["passed"][1] / T))
    print("\nfates, % of all asks (asked here or by the parent), by depth; then of the known ones, % of nodes")
    for i, f in enumerate(s["fate_names"]):
        both = [s["fates"][0][b][i] + s["fates"][1][b][i] for b in range(8)]
        print(f"  {f:16s} {100 * sum(both) / T:6.2f} | " + " ".join(f"{100 * x / T:5.2f}" for x in both) + f" | {100 * sum(s['fates'][2][b][i] for b in range(8)) / N:6.2f}")
    print("\nevaluation less beta (<-400,-200,-100,-50,-25,0,25,50,100,150,200,400,more), % of asks: main, quiescence")
    for k in (0, 1):
        print("  " + " ".join(f"{100 * x / max(sum(s['far'][k]), 1):5.1f}" for x in s["far"][k][:13]))
    print("\nknown already in this game, % of asks: same key this search, earlier; other count of moves this search, earlier")
    for p, name in enumerate(s["places"]):
        a = s["again"][p]
        print(f"  {name:13s} " + " ".join(f"{100 * x / T:6.3f}" for x in (a[0][0], a[0][1], a[1][0], a[1][1])))
    print("  all", pct(ratio(rows, lambda r: sum(sum(sum(x) for x in p) for p in r["again"]), total)))
    print("  a cache of 2^8, 2^10 ... 2^24 places:", " ".join(f"{100 * x / T:.3f}" for x in s["caches"]))
    print("\nviews an ask: own, on the way, rebuilt; own views nobody starts from, % of own")
    for p, name in enumerate(s["places"]):
        a = max(sum(s["asked"][p]), 1)
        print(f"  {name:13s} {s['own'][p] / a:.3f} {s['way'][p] / a:.3f} {s['built'][p] / a:.4f}  {100 * s['lone'][p] / max(s['lone'][p] + s['shared'][p], 1):.1f}")
    n, m, q = s["pass_sum"]
    if n:
        print(f"\npass: child's raw + parent's raw: mean {m / n:.1f}, sd {math.sqrt(q / n - (m / n) ** 2):.1f}, n {n}; (<-50,-25,0,25,50,75,100,more) " + " ".join(f"{100 * x / n:.1f}" for x in s["pass_far"]))
        for name in ("pass_rfp", "pass_pat"):
            print(f"  {name} with minus the parent's plus -20, 0, 20, 40, 60: more cuts, fewer, % of decisions: " + "; ".join(f"{100 * b / max(a + b + c, 1):.1f} {100 * c / max(a + b + c, 1):.1f}" for a, b, c in s[name]), "of", sum(s[name][0]))
