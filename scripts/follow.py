#!/usr/bin/env python3
"""follow.py BINARY MOVES GAMES NODES HASH OUTPREFIX "" "opt=v opt=v" ...: every build of options thinks
about every move of one side of our finished games, tables carried over; then each against the first."""
import json, math, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

binary, moves, count, nodes, hash_mb, prefix = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), sys.argv[5], sys.argv[6]
settings = sys.argv[7:]
games = [l.strip().split(";") for l in open(moves)][:count]


def run(job):
    s, g = job
    p = subprocess.Popen(["taskset", "-c", "8-15", "nice", "-n", "19", binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    say = lambda t: (p.stdin.write(t + "\n"), p.stdin.flush())
    say(f"setoption name Hash value {hash_mb}")
    for o in settings[s].split():
        n, v = o.split("=")
        say(f"setoption name {n} value {v}")
    say("ucinewgame")
    fen, line = games[g]
    line = line.split()
    out = {}
    for ply in range((g // 2 + g) % 2, min(len(line), 140), 2):
        say(f"position fen {fen} moves {' '.join(line[:ply])}")
        say(f"go nodes {nodes}")
        it, score, best = [], 0, None
        while True:
            l = p.stdout.readline().split()
            if not l:
                break
            if l[0] == "bestmove":
                best = l[1]
                break
            if l[:2] == ["info", "depth"]:
                at = l.index("score")
                score = int(l[at + 2]) if l[at + 1] == "cp" else 30000 if int(l[at + 2]) > 0 else -30000
                if "lowerbound" not in l:
                    it.append((int(l[2]), int(l[l.index("nodes") + 1])))
        out[g, ply] = (it, score, best)
    say("quit")
    p.wait()
    return s, out


def reach(it):
    if len(it) < 6:
        return None
    g = (math.log(it[-1][1]) - math.log(it[-6][1])) / 5
    return it[-1][0] + min(1.5, math.log(nodes / it[-1][1]) / max(g, 0.05))


res = [{} for _ in settings]
with ThreadPoolExecutor(8) as ex:
    for s, out in ex.map(run, [(s, g) for g in range(len(games)) for s in range(len(settings))]):
        res[s].update(out)
json.dump([[s, [[*k, *v] for k, v in r.items()]] for s, r in zip(settings, res)], open(prefix + ".json", "w"))
base = res[0]
print(f"{nodes} nodes, Hash {hash_mb}, {len(base)} moves; base [{settings[0]}]")
for s, o in zip(settings[1:], res[1:]):
    v, ch, n = [], 0, 0
    for k in base.keys() & o.keys():
        a, b = reach(base[k][0]), reach(o[k][0])
        if a and b and abs(base[k][1]) < 1500:
            v.append(max(-6, min(6, b - a)))
        n += 1
        ch += base[k][2] != o[k][2]
    m = sum(v) / len(v)
    e = 1.96 * math.sqrt(sum((x - m) ** 2 for x in v)) / len(v)
    print(f"  {s:50s} depth {m:+.3f} +/- {e:.3f}; other move {100 * ch / n:.0f}%", flush=True)
