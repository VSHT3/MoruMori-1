#!/usr/bin/env python3
"""ask_table.py NAME: out/NAME.*.probe of an LT_ASK run. A kept answer K against a new search F of the
same node at the depth asked, both judged by a search two plies deeper that begins with empty tables."""
import glob, math, sys
from collections import defaultdict

rows = []
for f in glob.glob(f"out/{sys.argv[1]}.*.probe"):
    for line in open(f):
        p = line.split()
        if p[0] == "ask":
            rows.append(list(map(int, p[1:])) + [f])
# kind depth ply weight high fresh judge edepth iteration ago root margin ours aside
rows = [r for r in rows if r[5] < 2 and r[6] < 2]
print(sys.argv[1], len(rows), "questions")


def line(name, v):
    if len(v) < 50:
        return
    W = sum(r[3] for r in v)
    k = [(r[3], r[4] != r[6]) for r in v]
    f = [(r[3], r[5] != r[6]) for r in v]
    pk, pf = (sum(w * x for w, x in q) / W for q in (k, f))
    # The difference by games, which are what is independent.
    by = defaultdict(lambda: [0, 0])
    for r in v:
        by[r[-1]][0] += r[3] * ((r[4] != r[6]) - (r[5] != r[6]))
        by[r[-1]][1] += r[3]
    d = pk - pf
    se = math.sqrt(sum((a - d * b) ** 2 for a, b in by.values())) / W
    dis = [r for r in v if r[4] != r[5]]
    right = sum(r[4] == r[6] for r in dis)
    print(f"  {name:44s} {len(v):7d}  kept wrong {100 * pk:5.2f}%  new wrong {100 * pf:5.2f}%  kept - new {100 * d:+5.2f} +/- {196 * se:4.2f}  they differ in {len(dis):5d}, kept right in {100 * right / max(1, len(dis)):3.0f}% +/- {98 / math.sqrt(max(1, len(dis))):.0f}")


for kind, title in ((13, "answers our table has lost (second result, not used by the base)"), (14, "cuts by our table, as played")):
    v = [r for r in rows if r[0] == kind]
    print(title)
    line("all", v)
    for a, b in ((3, 5), (6, 7), (8, 10), (11, 13), (14, 17), (18, 60)):
        line(f"depth {a} to {b}", [r for r in v if a <= r[1] <= b])
    for g in (0, 1, 2, 3):
        line(f"found {g}{' or more' if g == 3 else ''} searches ago", [r for r in v if r[9] == g or g == 3 and r[9] > 3])
    for a, b in ((0, 0), (1, 1), (2, 3), (4, 60)):
        line(f"this search, {a} to {b} iterations ago", [r for r in v if r[9] == 0 and r[8] > 0 and a <= r[10] - r[8] <= b])
    for a, b in ((0, 0), (1, 1), (2, 3), (4, 60)):
        line(f"{a} to {b} plies deeper than asked", [r for r in v if a <= r[7] - r[1] <= b])
    for o, t in ((0, "our entry says nothing of the window"), (1, "our entry says the same from less depth"), (2, "our entry says the opposite")):
        line(t, [r for r in v if r[12] == o])
    for a, b in ((0, 3), (4, 15), (16, 63), (64, 9999)):
        line(f"past the window by {a} to {b} cp", [r for r in v if a <= r[11] <= b])
    line("says at least beta", [r for r in v if r[4] == 1])
    line("says at most alpha", [r for r in v if r[4] == 0])
