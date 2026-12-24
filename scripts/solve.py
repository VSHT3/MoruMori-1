#!/usr/bin/env python3
"""solve.py BINARY JUDGED CAP "" "opt=v" "opt=v opt=v" ...
Nodes until a build settles on the right move, from empty tables. JUDGED: lines "fen;move;score;move;score"
from `judge`. Kept are positions where the moves' values lie at least CLEAR apart; right is every move
within NEAR of the best. A build has settled at the end of the iteration from which on its move is right
until CAP nodes; one that ends wrong counts as 2 x CAP. Settings that begin with "*" are controls:
meaningless changes. Every setting is compared with the mean of the controls and the base."""
import json, math, os, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

CLEAR, NEAR = 12, 4
binary, judged, cap = sys.argv[1], sys.argv[2], int(sys.argv[3])
arms = sys.argv[4:]
pos = []
for line in open(judged):
    p = line.strip().split(";")
    v = {m: max(-1500, min(1500, int(s))) for m, s in zip(p[1::2], p[2::2])}
    top = max(v.values())
    if len(v) > 1 and top - min(v.values()) >= CLEAR and abs(top) < 700:
        pos.append((p[0], {m for m, s in v.items() if s >= top - NEAR}, v))


def run(job):
    arm, i = job
    p = subprocess.Popen(["taskset", "-c", os.environ.get("CPUS", "8-15"), "nice", "-n", "19", binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    say = lambda t: (p.stdin.write(t + "\n"), p.stdin.flush())
    say("setoption name Hash value 64")
    for o in arms[arm].lstrip("*").split():
        n, v = o.split("=")
        say(f"setoption name {n} value {v}")
    out = {}
    for j in range(i, len(pos), 16):
        say("ucinewgame")
        say("position fen " + pos[j][0])
        say(f"go nodes {cap}")
        seen = []
        while True:
            l = p.stdout.readline().split()
            if l[:1] == ["bestmove"]:
                break
            if l[:2] == ["info", "depth"]:
                seen.append((int(l[l.index("nodes") + 1]), l[l.index("pv") + 1]))
        right = pos[j][1]
        at = 2 * cap if l[1] not in right else 1
        if l[1] in right:
            for n, m in reversed(seen):
                if m not in right:
                    break
                at = n
        out[j] = (math.log2(max(at, 1000)), l[1])
    say("quit")
    p.wait()
    return arm, out


res = [{} for _ in arms]
with ThreadPoolExecutor(8) as ex:
    for arm, out in ex.map(run, [(a, i) for a in range(len(arms)) for i in range(16)]):
        res[arm].update(out)
json.dump([[a, sorted((k, *v) for k, v in r.items())] for a, r in zip(arms, res)], open("out/solve.json", "w"))
n = len(pos)
ctl = [i for i, a in enumerate(arms) if a == "" or a.startswith("*")]
print(f"{n} positions, cap {cap}; controls: {len(ctl)}")
for a, arm in enumerate(arms):
    others = [c for c in ctl if c != a]
    d = [res[a][j][0] - sum(res[c][j][0] for c in others) / len(others) for j in range(n)]
    m = sum(d) / n
    e = 1.96 * math.sqrt(sum((x - m) ** 2 for x in d)) / n
    right = sum(res[a][j][1] in pos[j][1] for j in range(n))
    print(f"  {(arm or 'base'):46s} {-m:+.3f} +/- {e:.3f} doublings sooner than the controls; right at the end {100 * right / n:.1f}%")
