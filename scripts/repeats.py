#!/usr/bin/env python3
"""repeats.py a.jsonl ...: what is worked out again although it was known, as shares of all nodes."""
import json, sys

KINDS = [
    ("lost", "main search: a stored result would settle it"),
    ("lopen", "  our entry is deep enough, other side of the window"),
    ("lshal", "  our entry is shallower than what was known"),
    ("lgone", "  no entry (pushed out)"),
    ("unsaid", "null move or several moves cut here before, not stored"),
    ("again", "known at the depth it gets, not at the depth asked"),
    ("rtest", "singular test: this answer was known"),
    ("rprob", "ProbCut: this outcome was known"),
    ("rqs", "quiescence: this answer was known"),
]
cols = []
for f in sys.argv[1:]:
    R = [json.loads(l) for l in open(f)]
    n = sum(r["nodes"] for r in R)
    c = [100 * sum(r.get(k + "_o", 0) for r in R) / n for k, _ in KINDS]
    e = sum(r.get("evals", 0) for r in R)
    c += [e / n, 100 * sum(r.get("evals_again", 0) for r in R) / max(e, 1), sum(r["depth"] for r in R) / len(R), sum(r["hashfull"] for r in R) / len(R), len(R)]
    cols.append(c)
print(" " * 58, *[f.split("/")[-1][:-6].rjust(14) for f in sys.argv[1:]])
names = [t for _, t in KINDS] + ["network evaluations a node", "  of these known before %", "depth", "table filled by one search, per mille", "moves"]
for i, t in enumerate(names):
    print(t.ljust(58), *[f"{c[i]:14.2f}" for c in cols])
