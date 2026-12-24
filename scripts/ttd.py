#!/usr/bin/env python3
"""ttd.py BINARY THINK.jsonl POSITIONS MAXDEPTH "name=v name=v" "..." : nodes to each depth from empty
tables, every setting against the first (base = no options), ratio of geometric means with 95% range."""
import json, math, random, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

binary, src, count, depth = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
settings = [""] + sys.argv[5:]
rows = [json.loads(l) for l in open(src)]
rows = [r["fen"] for r in rows if abs(r["score"]) < 400]
random.Random(7).shuffle(rows)
fens = rows[:count]


def run(job):
    s, part = job
    p = subprocess.Popen(["taskset", "-c", "8-15", "nice", "-n", "19", binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    say = lambda t: (p.stdin.write(t + "\n"), p.stdin.flush())
    say("setoption name Hash value 128")
    for o in settings[s].split():
        n, v = o.split("=")
        say(f"setoption name {n} value {v}")
    out = {}
    for f in part:
        say("ucinewgame")
        say("position fen " + f)
        say(f"go depth {depth}")
        at = {}
        while True:
            l = p.stdout.readline().split()
            if l[:1] == ["bestmove"]:
                break
            if l[:2] == ["info", "depth"] and "lowerbound" not in l:
                at[int(l[2])] = int(l[l.index("nodes") + 1])
        out[f] = at
    say("quit")
    return s, out


jobs = [(s, fens[i::8]) for i in range(8) for s in range(len(settings))]
res = [{} for _ in settings]
with ThreadPoolExecutor(8) as ex:
    for s, out in ex.map(run, jobs):
        res[s].update(out)
marks = [d for d in (12, 15, 18, 20, 22, 24, 26, 28) if d <= depth]
print("depth".ljust(44), *[f"{d:>18d}" for d in marks])
for s in range(1, len(settings)):
    line = []
    for d in marks:
        v = [math.log(res[s][f][d] / res[0][f][d]) for f in fens if d in res[s][f] and d in res[0][f]]
        m = sum(v) / len(v)
        e = 1.96 * math.sqrt(sum((x - m) ** 2 for x in v) / len(v) / (len(v) - 1))
        line.append(f"{math.exp(m):5.3f} [{math.exp(m - e):4.2f},{math.exp(m + e):4.2f}]")
    print(settings[s].ljust(44), *line)
print("base nodes".ljust(44), *[f"{math.exp(sum(math.log(res[0][f][d]) for f in fens) / len(fens)):18.0f}" for d in marks])
