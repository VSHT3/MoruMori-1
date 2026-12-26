#!/usr/bin/env python3
"""price.py ENGINE SCRIPTS SETS RATE MINUTES SHARD BOARDS: what sets of switches cost in speed when they play. Each board
takes a seat of a recorded game and lets the engine with all off and with six of the sets think in turns before every move, on
the same node clock and each with its own table, all boards at once. Prints one line of JSON a seat: nodes and seconds of each."""
import json, os, random, sys, threading, time
from types import SimpleNamespace
engine, scripts, sets, rate, minutes, shard, boards = sys.argv[1:8]
sys.path.insert(0, scripts); import gha_match as M
shard, boards, end = int(shard), int(boards), time.monotonic() + 60 * float(minutes)
S = [l.split() for l in open(sets) if l.strip() and l[0] != "#"]; S = {w[0]: w[1].split(",") for w in S}
seats = [(fen, moves.split()[:240], side) for side in (0, 1) for fen, moves in (l.split(" moves ") for l in open(M.GAMES) if l[0] != "#")]
random.Random(1).shuffle(seats)
order = [n for r in range(200) for n in random.Random(1000 * shard + r).sample(sorted(S), len(S))]
PLAIN = os.path.isdir("plain")     # every set is a build of its own, without options
EACH, lock, at = min(6, len(S)), threading.Lock(), [0]

def board(k):
    while time.monotonic() < end - 20:
        with lock:
            i = at[0]; at[0] += 1; mine = []
            while len(mine) < EACH:
                n = next(n for n in order if n not in mine); order.remove(n); mine.append(n)
        fen, moves, side = seats[(97 * shard + i) % len(seats)]
        players = {n: M.Player(f"plain/{n}" if PLAIN else engine, int(rate), SimpleNamespace(hash=256, threads=1)) for n in ["off"] + mine}
        for n in mine if not PLAIN else ():
            for x in S[n]: players[n].say(f"setoption name {x} value 1")
        sums, names = {n: [0.0, 0.0] for n in players}, list(players)
        for p in players.values(): p.say("ucinewgame")
        for ply in range(side, len(moves), 2):
            if time.monotonic() > end: break
            position = f"position fen {fen} moves {' '.join(moves[:ply])}" if ply else f"position fen {fen}"
            names = names[1:] + names[:1]
            for n in names:
                nodes, took = players[n].think(position, M.go_line("60+0.6", ply)); sums[n][0] += nodes; sums[n][1] += took
        for p in players.values(): p.p.kill()
        with lock: print(json.dumps(dict(shard=shard, seat=i, sums=sums)), flush=True)

T = [threading.Thread(target=board, args=(k,)) for k in range(boards)]
for t in T: t.start()
for t in T: t.join()
