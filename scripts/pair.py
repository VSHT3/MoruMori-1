#!/usr/bin/env python3
"""pair.py BASE.jsonl OTHER.jsonl ...: the same moves of the same games thought about by two builds:
depth reached (interpolated in the last iteration), share a perfect memory would save, moves changed."""
import json, math, sys


def load(f):
    return {(r["game"], r["ply"]): r for r in map(json.loads, open(f))}


def reach(r):
    it = r["it"]
    if len(it) < 6:
        return None
    # The last whole iteration, and how far into the next the rest would reach
    # at the growth of the last five.
    g = (math.log(it[-1][1]) - math.log(it[-6][1])) / 5
    return it[-1][0] + min(1.5, math.log(r["nodes"] / it[-1][1]) / max(g, 0.05))


base = load(sys.argv[1])
share = lambda d, k: 100 * sum(r.get(k, 0) for r in d.values()) / sum(r["nodes"] for r in d.values())
print(f"{sys.argv[1]}: lost {share(base, "lost_o"):.2f}% again {share(base, "again_o"):.2f}% unsaid {share(base, "unsaid_o"):.2f}%")
for f in sys.argv[2:]:
    o = load(f)
    v = []
    for k in base.keys() & o.keys():
        a, b = reach(base[k]), reach(o[k])
        if a and b and abs(base[k]["score"]) < 1500:
            v.append(max(-6, min(6, b - a)))
    m = sum(v) / len(v)
    e = 1.96 * math.sqrt(sum((x - m) ** 2 for x in v) / len(v) / len(v))
    ch = sum(base[k]["best"] != o[k]["best"] for k in base.keys() & o.keys()) / len(base.keys() & o.keys())
    print(f"{f}: lost {share(o, 'lost_o'):.2f}% (open {share(o, 'lopen_o'):.2f} shallow {share(o, 'lshal_o'):.2f} gone {share(o, 'lgone_o'):.2f}) again {share(o, "again_o"):.2f} unsaid {share(o, "unsaid_o"):.2f}; depth {m:+.3f} +/- {e:.3f} on {len(v)} moves; other move {100 * ch:.0f}%")
