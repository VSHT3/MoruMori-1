#!/usr/bin/env python3
"""Tables from `think` lines: think_table.py a.jsonl b.jsonl ... (one column each)."""
import json, sys, random
from collections import defaultdict

files = sys.argv[1:]
KINDS = "test null verify prob look second pvre qs lost mark".split()


def load(f):
    out = []
    for line in open(f):
        r = json.loads(line)
        if abs(r["score"]) < 1500 and r["ply"] < 140:
            out.append(r)
    return out


data = {f: load(f) for f in files}
keys = set.intersection(*[{(r["game"], r["ply"]) for r in d} for d in data.values()])
for f in files:
    data[f] = [r for r in data[f] if (r["game"], r["ply"]) in keys]
print(len(keys), "positions common to all, |score| < 1500")


def total(rs, k):
    return sum(r[k] if not isinstance(r[k], list) else sum(r[k]) for r in rs)


def row(name, f, fmt="{:10.2f}"):
    print(f"{name:58s}", *[fmt.format(f(data[x])) for x in files])


def by_depth(name, num, den, scale=1.0, bins=((1, 3), (4, 6), (7, 9), (10, 13), (14, 17), (18, 23), (24, 40))):
    print(name)
    for lo, hi in bins:
        vals = []
        for f in files:
            n = sum(sum(r[num][lo : hi + 1]) for r in data[f])
            d = sum(sum(sum(r[k][lo : hi + 1]) for k in den) for r in data[f]) if isinstance(den, tuple) else None
            vals.append(scale * n / d if d else float("nan"))
        print(f"    depth {lo:2d}-{hi:2d}{'':43s}", *[f"{v:10.3f}" for v in vals])


print(f"{'':58s}", *[f.split("/")[-1][:-6].rjust(10) for f in files])
row("nodes a move", lambda d: total(d, "nodes") / len(d), "{:10.0f}")
row("depth finished", lambda d: total(d, "depth") / len(d))
row("hashfull", lambda d: total(d, "hashfull") / len(d))
row("walk length (one side answers by table, other anything)", lambda d: total(d, "walk") / len(d))
row("walk / depth", lambda d: total(d, "walk") / total(d, "depth"), "{:10.3f}")
row("leaf ply (start of quiescence)", lambda d: total(d, "leaf_ply") / total(d, "leaves"))
row("leaf ply / depth", lambda d: total(d, "leaf_ply") / total(d, "leaves") / (total(d, "depth") / len(d)), "{:10.3f}")
for t in ("pv", "cut", "all"):
    row(f"share of main nodes {t} %", lambda d: 100 * total(d, "n_" + t) / sum(total(d, "n_" + x) for x in ("pv", "cut", "all")))
    row(f"plies ahead of plan {t}", lambda d: total(d, "ahead_" + t) / total(d, "n_" + t))
print("-- nodes inside, % of all (outermost); of these without result")
for k in KINDS:
    row(k, lambda d: 100 * total(d, k + "_o") / total(d, "nodes"))
    row(k + " without result", lambda d: 100 * total(d, k + "_ow") / total(d, "nodes"))
print("-- success rate %, tries per 1000 nodes")
for k in KINDS:
    row(k + " hit %", lambda d: 100 * total(d, k + "_h") / max(1, total(d, k + "_t")))
    row(k + " tries / 1000 nodes", lambda d: 1000 * total(d, k + "_t") / total(d, "nodes"))
st = ("st_absent", "st_eval", "st_shallow", "st_open", "st_settled")
print("-- hash state at zero-window main nodes, %")
for k in st:
    row(k, lambda d: 100 * total(d, k) / sum(total(d, x) for x in st))
row("nodes in iterations before the last whole one %", lambda d: 100 * sum(r["it"][-2][1] if len(r["it"]) > 1 else 0 for r in d) / total(d, "nodes"))
row("nodes after the last change of the root move %", lambda d: 100 * sum(1 - max([i[1] for i in r["it"] if i[2] != r["best"]] or [0]) / r["nodes"] for r in d) / len(d))
print("-- quiets")
row("mean history", lambda d: total(d, "hist") / total(d, "quiets"), "{:10.0f}")
row("mean |history|", lambda d: total(d, "hist_abs") / total(d, "quiets"), "{:10.0f}")
row("from-to entry at 15000+ %", lambda d: 100 * total(d, "full") / total(d, "quiets"))
for k in ("by_count", "by_hope", "by_hist", "by_see"):
    row(k + " / 1000 quiets seen", lambda d: 1000 * total(d, k) / total(d, "quiets"))
row("history pruning, mean plies of effort left", lambda d: sum(i * x for r in d for i, x in enumerate(r["hist_reach"])) / total(d, "hist_reach"))
row("  share with 6 plies or more left %", lambda d: 100 * sum(sum(r["hist_reach"][6:]) for r in d) / total(d, "hist_reach"))
print("-- correction")
row("mean |correction|", lambda d: total(d, "doubt") / total(d, "doubt_n"))
row("64 and more %", lambda d: 100 * total(d, "doubt_big") / total(d, "doubt_n"))
print("-- extensions")
row("alone, % of tests", lambda d: 100 * total(d, "alone") / total(d, "test_t"))
row("more than a ply wanted, % of alone", lambda d: 100 * total(d, "more") / total(d, "alone"))
row("refused by the path's limit, % of wanted", lambda d: 100 * total(d, "refused") / total(d, "more"))
rd = ("back", "drop", "kept")
row("reduced move gets a ply back %", lambda d: 100 * total(d, "back") / sum(total(d, x) for x in rd))
row("reduced move loses another %", lambda d: 100 * total(d, "drop") / sum(total(d, x) for x in rd))
by_depth("null: cuts %, by depth", "null_h", ("null_t",), 100)
by_depth("null: nodes without cut / all its nodes %", "null_w", ("null_s",), 100)
by_depth("verify: confirmed %", "verify_h", ("verify_t",), 100)
by_depth("verify nodes / nodes of null at that depth", "verify_s", ("null_s",))
by_depth("probcut: cuts %", "prob_h", ("prob_t",), 100)
by_depth("probcut: nodes without cut / all its nodes %", "prob_w", ("prob_s",), 100)
by_depth("first look: above alpha %", "look_h", ("look_t",), 100)
by_depth("second look: confirmed %", "second_h", ("second_t",), 100)
by_depth("test: hit %", "test_h", ("test_t",), 100)
by_depth("reduced child: ply back %", "back", rd, 100)
by_depth("reduced child: ply lost %", "drop", rd, 100)
by_depth("mean history of quiets", "hist", ("quiets",))
by_depth("quiets left out by history, per 1000", "by_hist", ("quiets",), 1000)
by_depth("from-to full %", "full", ("quiets",), 100)
by_depth("nodes with entry shallower %", "st_shallow", st, 100)
by_depth("nodes with deep entry but open %", "st_open", st, 100)
by_depth("nodes settled %", "st_settled", st, 100)
by_depth("nodes absent or evaluation only %", "st_absent", st, 100)
by_depth("first tried move cuts %", "cuts_first", ("cuts",), 100)
by_depth("evaluation against the result, plain, cp", "err_plain", ("err_n",))
by_depth("evaluation against the result, corrected, cp", "err_corr", ("err_n",))
print("the same at depth 6 and more by size of the correction: share %, plain, corrected")
for b in range(8):
    vals = []
    for f in files:
        n, p, c = (sum(r[k][b] if len(r[k]) > b else 0 for r in data[f]) for k in ("dbt_n", "dbt_plain", "dbt_corr"))
        vals.append(f"{100 * n / total(data[f], 'dbt_n'):6.1f} {p / max(n, 1):6.1f} {c / max(n, 1):6.1f}")
    print(f"    {16 * b:3d}+  ", " | ".join(vals))
print("what history says of reduced quiets: gap between hits and misses in standard deviations; mean of misses")
for lo, hi in ((2, 3), (4, 6), (7, 9), (10, 13), (14, 17), (18, 23), (24, 39)):
    vals = []
    for f in files:
        m = [[sum(sum(r[f"said_{w}{k}"][lo : hi + 1]) for r in data[f]) for k in "n plain corr".split()] if False else
             [sum(sum(r[f"said_{w}{k}"][lo : hi + 1]) for r in data[f]) for k in range(3)] for w in ("miss", "hit")]
        if min(m[0][0], m[1][0]) < 30:
            vals.append(" " * 14)
            continue
        mean = [x[1] / x[0] for x in m]
        var = sum(x[2] - x[1] ** 2 / x[0] for x in m) / (m[0][0] + m[1][0])
        vals.append(f"{(mean[1] - mean[0]) / var ** 0.5:6.3f} {mean[0]:7.0f}")
    print(f"    depth {lo:2d}-{hi:2d}  ", " | ".join(vals))
