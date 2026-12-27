#!/usr/bin/env python3
"""passes_worth.py FILE...: is a pass that goes straight to quiescence worth its node? What it costs, what it saves
when it cuts (the same node searched without it, sampled), and what rules that leave some out would win."""
import os, sys
os.environ.setdefault("OPENBLAS_NUM_THREADS", "2")
import numpy as np

names = "depth left lead eval raw swing trend doubt men hung nhung blind noisy number heat_ply heat_two heat_opp heat_tab mean child pat cut nodes asks rest rasks agree".split()
files = [np.loadtxt(f, dtype=np.int32, ndmin=2) for f in sys.argv[1:]]
A = np.vstack(files).astype(float)
game = np.concatenate([np.full(len(f), i) for i, f in enumerate(files)])
c = {n: A[:, i] for i, n in enumerate(names)}
# In quiescence only, and not where the table answered.
qs = c["left"] <= 0
probe = qs & (c["rest"] >= 0) & (c["cut"] == 1)
ASK = float(os.environ.get("ASK", 1.27))  # an evaluation in units of the rest of a node
cost = c["nodes"] + ASK * c["asks"]
rest = c["rest"] + ASK * c["rasks"]
print(f"{len(files)} games, {int(qs.sum())} passes, {int(probe.sum())} cuts searched again without the pass; a move cuts {100 * c['agree'][probe].mean():.1f}% of them")
print("by depth: passes %, cut %, pass costs nodes asks; without it nodes asks (mean, median), agreed %; share cut from which it pays")
S = np.zeros(30)
for d in range(3, 13):
    m, p = qs & (c["depth"] == d), probe & (c["depth"] == d)
    if p.sum() > 30:
        S[d] = rest[p].mean()
        print(f"  {d:2d}: {100 * m.sum() / qs.sum():5.1f} {100 * c['cut'][m].mean():5.1f}  {c['nodes'][m].mean():.2f} {c['asks'][m].mean():.2f}  {c['rest'][p].mean():7.1f} {c['rasks'][p].mean():7.1f} (median {np.median(c['rest'][p]):.0f}) {100 * c['agree'][p].mean():5.1f}  pays from {100 * cost[m].mean() / max(rest[p].mean(), 1e-9):.1f}%")
print("\nby forecast lead (evaluation over beta less what being on move is worth by these pawns), depth 3 to 5 and 6 and more: passes, cut %, cost, saved by the cuts, net a pass")
tab = np.where(c["heat_tab"] != 9999, c["heat_tab"], c["mean"])
edges = [-10**6, -200, -150, -100, -75, -50, -25, 0, 50, 10**6]
for lo_d, hi_d in ((3, 5), (6, 12)):
    for what, x in (("lead", c["lead"]), ("lead - worth", c["lead"] - tab), ("lead - worth - hung/8", c["lead"] - tab - np.minimum(c["hung"], 950) / 8)):
        print(f"  depth {lo_d}-{hi_d}, {what}")
        for lo, hi in zip(edges, edges[1:]):
            m = qs & (c["depth"] >= lo_d) & (c["depth"] <= hi_d) & (x >= lo) & (x < hi)
            p = probe & m
            if m.sum() > 200:
                saved = c["cut"][m].mean() * (rest[p].mean() if p.sum() > 5 else np.nan)
                print(f"    {lo:8d}: {100 * m.sum() / qs.sum():5.1f}%  cut {100 * c['cut'][m].mean():5.1f}  cost {cost[m].mean():5.2f}  saved {saved:7.2f}  net {saved - cost[m].mean():+7.2f}  ({int(p.sum())} probes)")
