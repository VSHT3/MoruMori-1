"""depth.py POSITIONS N DEPTH OUT "opts" "opts" ...: nodes to a depth, tune build,
a new game for each position; column 0 is no option. depth.py show OUT..."""
import math, os, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
import numpy as np

def show(files):
    names, rows = None, []
    for f in files:
        l = open(f).read().strip().split("\n")
        names = l[0].split("|")
        rows += [[int(x) for x in r.split()] for r in l[1:]]
    a = np.array(rows, float)
    print(len(a), "positions, nodes of the base, mean", a[:, 0].mean())
    for i, n in enumerate(names):
        if i:
            d = np.log(a[:, i] / a[:, 0])
            rng = np.random.default_rng(1)
            b = [a[k, i].sum() / a[k, 0].sum() for k in rng.integers(0, len(a), (1000, len(a)))]
            lo, hi = np.percentile(b, [2.5, 97.5])
            print(f"{n:40s} geometric {100 * math.expm1(d.mean()):+.1f}% ±{196 * d.std() / len(d) ** .5:.1f}   total {100 * (a[:, i].sum() / a[:, 0].sum() - 1):+.1f}% [{100 * lo - 100:+.1f}, {100 * hi - 100:+.1f}]")

if sys.argv[1] == "show":
    show(sys.argv[2:])
    sys.exit()
path, n, depth, out = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
sets = [""] + sys.argv[5:]
job, jobs = int(os.environ.get("JOB", 0)), int(os.environ.get("JOBS", 1))
games = {}
for l in open(path):
    g, ply, score, fen = l.strip().split(" ", 3)
    if abs(int(score)) <= 800:
        games.setdefault(int(g), []).append(fen)
# One position a game, from a place drawn by its number.
fens = [v[(g * 7919 + 13) % len(v)] for g, v in sorted(games.items()) if len(v) > 10][:n][job::jobs]

def one(fen):
    r = []
    for s in sets:
        text = "uci\n" + "".join(f"setoption name {x.split('=')[0]} value {x.split('=')[1]}\n" for x in s.split())
        text += f"setoption name Hash value 128\nucinewgame\nisready\nposition fen {fen}\ngo depth {depth}\n"
        p = subprocess.Popen(["target/tune/release/MoruMori-1"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        p.stdin.write(text)
        p.stdin.flush()
        nodes = 0
        for l in p.stdout:
            f = l.split()
            if "nodes" in f:
                nodes = int(f[f.index("nodes") + 1])
            if l.startswith("bestmove"):
                break
        p.stdin.write("quit\n")
        p.stdin.close()
        p.wait()
        r.append(nodes)
    return " ".join(map(str, r))

with ThreadPoolExecutor(4) as pool:
    rows = list(pool.map(one, fens))
open(out, "w").write("|".join(x or "base" for x in sets) + "\n" + "\n".join(rows) + "\n")
show([out])
