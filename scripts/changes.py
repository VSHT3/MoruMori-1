#!/usr/bin/env python3
"""changes.py make OUT a.jsonl b.jsonl ...: positions where the budgets chose different moves, as
"fen;move;move" for `judge` (at most N of them); changes.py read JUDGED a.jsonl b.jsonl ...: gain per step."""
import json, math, random, sys


def moves(files):
    d = [{(r["game"], r["ply"]): r for r in map(json.loads, open(f))} for f in files]
    keys = sorted(set.intersection(*map(set, d)))
    return [(k, d[0][k]["fen"], [x[k]["best"] for x in d], [x[k]["score"] for x in d]) for k in keys]


mode, path, files = sys.argv[1], sys.argv[2], sys.argv[3:]
rows = [r for r in moves(files) if max(map(abs, r[3])) < 1000]
print(len(rows), "positions")
for i in range(1, len(files)):
    print(f"  step {i}: move changed in {100 * sum(r[2][i] != r[2][i - 1] for r in rows) / len(rows):.1f}%")
if mode == "make":
    diff = [r for r in rows if len(set(r[2])) > 1]
    random.Random(1).shuffle(diff)
    with open(path, "w") as f:
        for r in diff:
            f.write(";".join([r[1]] + sorted(set(r[2]))) + "\n")
    print(len(diff), "with different moves")
else:
    val = {}
    for line in open(path):
        p = line.strip().split(";")
        val[p[0]] = dict(zip(p[1::2], (max(-1000, min(1000, int(x))) for x in p[2::2])))
    done = [r for r in rows if len(set(r[2])) == 1 or (r[1] in val and all(m in val[r[1]] for m in r[2]))]
    share = sum(1 for r in rows if len(set(r[2])) > 1 and r[1] in val) / max(1, sum(1 for r in rows if len(set(r[2])) > 1))
    # Only a share of the changed positions was judged: the unchanged count as much less.
    win = lambda c: 100 / (1 + math.exp(-c / 85))
    for i in range(1, len(files)):
        ch = [(val[r[1]][r[2][i]] - val[r[1]][r[2][i - 1]], win(val[r[1]][r[2][i]]) - win(val[r[1]][r[2][i - 1]])) for r in rows if r[2][i] != r[2][i - 1] and r[1] in val and r[2][i] in val[r[1]]]
        p = sum(r[2][i] != r[2][i - 1] for r in rows) / len(rows)
        n = len(ch)
        for j, unit in ((0, "cp"), (1, "% of winning")):
            m = sum(c[j] for c in ch) / n
            sd = math.sqrt(sum((c[j] - m) ** 2 for c in ch) / n)
            if j == 0:
                better, worse = sum(c[0] > 5 for c in ch), sum(c[0] < -5 for c in ch)
                print(f"  step {i}: {n} changes judged: better by over 5 cp {100 * better / n:.0f}%, worse {100 * worse / n:.0f}%, about equal {100 * (n - better - worse) / n:.0f}%")
            print(f"     gain a move {p * m:.3f} +/- {1.96 * p * sd / math.sqrt(n):.3f} {unit}")
