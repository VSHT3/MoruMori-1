#!/usr/bin/env python3
"""asks_games.py ENGINE NODES HASH GAMES JOBS OUT: whole games of speed_games.txt thought through by one
side at a fixed number of nodes a move, tables carried from move to move, and what src/asks.rs counted there."""
import json, os, random, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
engine, nodes, hash_mb, games, jobs, out = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5]), sys.argv[6]
here = os.path.dirname(os.path.abspath(__file__))
rows = [l.rstrip("\n").split(" moves ") for l in open(os.path.join(here, "speed_games.txt")) if not l.startswith("#")]
seats = [(f, m.split(), side) for side in (0, 1) for f, m in rows]
random.Random(27).shuffle(seats)


def play(seat):
    fen, moves, side = seat
    p = subprocess.Popen(["nice", "-n", "10", engine], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1,
                         env=dict(os.environ, PASSES=f"{out}.p{seats.index(seat)}"))
    say = lambda l: (p.stdin.write(l + "\n"), p.stdin.flush())
    say(f"setoption name Hash value {hash_mb}")
    say("ucinewgame")
    total = searches = 0
    for ply in range(side, len(moves), 2):
        say(f"position fen {fen} moves {' '.join(moves[:ply])}" if ply else f"position fen {fen}")
        say(f"go nodes {nodes}")
        n = 0
        for line in p.stdout:
            if line.startswith("bestmove"):
                break
            if " nodes " in line:
                w = line.split()
                n = int(w[w.index("nodes") + 1])
        total += n
        searches += 1
    say("asks")
    say("quit")
    err = p.stderr.read()
    d = json.loads(err[err.index("ASKS") + 5:].replace("'", '"'))
    d["searches"], d["reported"] = searches, total
    return d


with ThreadPoolExecutor(jobs) as ex, open(out, "w") as f:
    for d in ex.map(play, seats[:games]):
        f.write(json.dumps(d) + "\n")
        f.flush()
print("done", out)
