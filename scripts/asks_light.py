#!/usr/bin/env python3
"""asks_light.py NODES HASH GAMES JOBS NAME=ENGINE[,option=value...]...: the same seats of speed_games.txt by each engine at
a fixed number of nodes a move, tables carried: asks, instructions and cycles a node, beside the first; 95% by the jackknife."""
import math, os, random, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
nodes, hash_mb, games, jobs = map(int, sys.argv[1:5])
sides = [a.split("=", 1) for a in sys.argv[5:]]
# Of a processor with two kinds of cores only one may be used, or perf stretches the counts.
PMU = os.environ.get("PMU", "cpu_atom")
here = os.path.dirname(os.path.abspath(__file__))
rows = [l.rstrip("\n").split(" moves ") for l in open(os.path.join(here, "speed_games.txt")) if not l.startswith("#")]
seats = [(f, m.split(), side) for side in (0, 1) for f, m in rows]
random.Random(int(os.environ.get("SEED", 27))).shuffle(seats)


def play(job):
    (fen, moves, side), (_, spec) = job
    engine, *options = spec.split(",")
    with tempfile.NamedTemporaryFile("r") as stat:
        p = subprocess.Popen(["perf", "stat", "-x,", "-e", PMU + "/instructions/u," + PMU + "/cycles/u", "-o", stat.name, engine],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1)
        say = lambda l: (p.stdin.write(l + "\n"), p.stdin.flush())
        say(f"setoption name Hash value {hash_mb}")
        for o in options:
            say("setoption name %s value %s" % tuple(o.split("=")))
        say("ucinewgame")
        total = 0
        for ply in range(side, len(moves), 2):
            say(f"position fen {fen} moves {' '.join(moves[:ply])}" if ply else f"position fen {fen}")
            say(f"go nodes {nodes}")
            n = 0
            for line in p.stdout:
                if line.startswith("bestmove"):
                    break
                if " nodes " in line:
                    n = int(re.search(r" nodes (\d+)", line)[1])
            total += n
        say("quit")
        err = p.stderr.read()
        p.wait()
        asked = re.search(r"asked (\d+)", err)
        kinds = {"instructions": 0, "cycles": 0}
        for l in open(stat.name):
            w = l.split(",")
            for k in kinds:
                # Of a processor with two kinds of cores the counts of both.
                if len(w) > 2 and k in w[2] and w[0].isdigit():
                    kinds[k] += int(w[0])
    return total, int(asked[1]) if asked else 0, kinds["instructions"], kinds["cycles"]


todo = [(s, side) for s in seats[:games] for side in sides]
with ThreadPoolExecutor(jobs) as ex:
    out = list(ex.map(play, todo))
by = {name: out[i::len(sides)] for i, (name, _) in enumerate(sides)}
base = by[sides[0][0]]


def ratio(a, b, k):
    """log of (sum a_k / nodes) over the same of b, with its margin."""
    f = lambda skip: math.log(sum(x[k] for i, x in enumerate(a) if i != skip) / sum(x[0] for i, x in enumerate(a) if i != skip)
                              / (sum(x[k] for i, x in enumerate(b) if i != skip) / sum(x[0] for i, x in enumerate(b) if i != skip)))
    v = [f(i) for i in range(len(a))]
    m = sum(v) / len(v)
    return 100 * f(-1), 196 * math.sqrt((len(v) - 1) / len(v) * sum((x - m) ** 2 for x in v))


print(f"{games} seats, {nodes} nodes a move, Hash {hash_mb}")
for name, _ in sides:
    a = by[name]
    N = sum(x[0] for x in a)
    line = f"{name:28s} nodes {N:11d}"
    for k, what in ((1, "asks"), (2, "instructions"), (3, "cycles")):
        if sum(x[k] for x in base):
            r = ratio(a, base, k)
            line += f"  {what} {sum(x[k] for x in a) / N:.4f} {r[0]:+.2f} +/- {r[1]:.2f}%"
    print(line, flush=True)
