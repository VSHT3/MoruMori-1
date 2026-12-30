#!/usr/bin/env python3
"""Does the search put its depth where it pays? Games of the counting build (src/search/coin.rs).

  scripts/coin_trial.py play --engine target/release/MoruMori-1 --out data/coin [--nodes 1600000] [--minutes 8] [--workers 12] [--seed 1]
  scripts/coin_trial.py read data/coin-*.txt [--facts 0,4]

In the games a coin gives every late look of five plies and more half a ply more or less. `read`
says for each kind of move what a ply more buys: how far the moves end above alpha (at most 100) for
their nodes, over the same for all late looks of that depth and kind of node. 1 is priced right, more
deserves more depth, less deserves less. Margins (95%) by leaving out one game at a time.

What to keep in mind:

- Where all moves are expected to fail, facts that tunes have long priced lie near 1. Where a cut is expected
  they do not: there another move takes the place of one that was missed.
- Gain is not Elo, and a look also writes an entry that a later iteration may use, which is not seen here.
  See EXPERIMENTS.md, "Trials by coin inside the search", for what games made of it.
- Read a fact on games that did not suggest it: `play` again with another seed.
"""

import argparse
import math
import os
import random
import subprocess
import sys
import threading
import time
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
KINDS = [("all should fail, 5-9 plies", (1, 4)), ("all should fail, 10+", (7, 10)), ("a cut expected, 5-9", (0, 3)), ("a cut expected, 10+", (6, 9))]


def play_one(a, worker):
    """Whole games of the engine against itself with its tables kept, one after the other."""
    book = (ROOT / "books" / "MoruMori-v5.epd").read_text().splitlines()
    rng = random.Random(f"{a.seed}:{worker}")
    p = subprocess.Popen([str(Path(a.engine).resolve())], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1,
                         env=dict(os.environ, COIN_SEED=str(rng.randrange(1, 1 << 40))))

    def send(text):
        print(text, file=p.stdin, flush=True)

    def until(word):
        for line in p.stdout:
            yield line
            if line.startswith(word):
                return
        raise RuntimeError("the engine is gone")

    send("setoption name Hash value 64")
    end, games = time.time() + 60 * a.minutes, 0
    with open(f"{a.out}-{a.seed}-{worker}.txt", "x") as out:
        while time.time() < end:
            fen, moves, won, level = rng.choice(book) + " 0 1", [], 0, 0
            while len(moves) < 240 and time.time() < end + 20:
                send(f"position fen {fen} moves {' '.join(moves)}" if moves else f"position fen {fen}")
                send(f"go nodes {a.nodes}")
                score = 0
                for line in until("bestmove"):
                    if line.startswith("info depth") and " score " in line:
                        kind, value = line.split(" score ")[1].split()[:2]
                        score = int(value) if kind == "cp" else 30000
                move = line.split()[1]
                if move in ("(none)", "0000"):
                    break
                moves.append(move)
                won = won + 1 if abs(score) >= 800 else 0
                level = level + 1 if abs(score) <= 4 and len(moves) > 80 else 0
                if won >= 4 or level >= 10:
                    break
            send("ucinewgame")
            send("isready")
            out.writelines(line for line in until("readyok") if line.startswith("coin "))
            out.write(f"game {len(moves)} {fen} {' '.join(moves)}\n")
            out.flush()
            games += 1
    send("quit")
    p.wait(10)
    print(f"worker {worker}: {games} games", flush=True)


def play(a):
    threads = [threading.Thread(target=play_one, args=(a, w)) for w in range(a.workers)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()


def read(a):
    names, games = {}, []
    for source in a.sources:
        cells = {}
        for line in open(source):
            word, rest = line.split(" ", 1)
            if word == "game":
                if cells:
                    games.append((int(rest.split()[0]), cells))
                cells = {}
            elif rest.startswith("fact"):
                number, name, *bins = rest[5:].rstrip("\n").split("|")
                if names.setdefault(int(number), (name, bins)) != (name, bins):
                    sys.exit(f"{source}: other facts than in the files before it")
            else:
                fact, b, group, *v = map(int, rest.split()[1:])
                cells[fact, b, group] = v
    if len(games) < 3:
        sys.exit(f"{len(games)} games: too few")
    total = defaultdict(lambda: [0] * 4)
    for _, cells in games:
        for key, v in cells.items():
            total[key] = [x + y for x, y in zip(total[key], v)]

    def add_up(cells):
        """The first fact over all its bins: every look once."""
        whole = defaultdict(lambda: [0] * 4)
        for (fact, _, group), v in cells.items():
            if fact == 0:
                whole[group] = [x + y for x, y in zip(whole[group], v)]
        return whole

    alls, whole = [add_up(cells) for _, cells in games], add_up(total)

    def effect(less, more):
        """What a ply more brings and costs all the looks on both sides of the coin."""
        if not less or not more or not less[0] or not more[0]:
            return 0.0, 0.0
        n = less[0] + more[0]
        return n * (more[3] / more[0] - less[3] / less[0]), n * (more[1] / more[0] - less[1] / less[0])

    def value(fact, b, strata, out=None):
        def at(key):
            v = total.get(key)
            return v if v is None or out is None else [x - y for x, y in zip(v, games[out][1].get(key, (0,) * 4))]

        def every(group):
            return whole[group] if out is None else [x - y for x, y in zip(whole[group], alls[out].get(group, (0,) * 4))]

        got = due = 0.0
        for s in strata:
            gain, cost = effect(at((fact, b, 2 * s)), at((fact, b, 2 * s + 1)))
            mean_gain, mean_cost = effect(every(2 * s), every(2 * s + 1))
            if mean_cost > 0:
                got, due = got + gain, due + cost * mean_gain / mean_cost
        return got / due if due > 0 else math.nan

    print(f"{len(games)} games, {sum(n for n, _ in games)} searches. What a ply more buys, 1 = the average; % of the nodes of all these looks")
    print(" " * 20 + "".join(f"{label:>30}" for label, _ in KINDS))
    for fact in [int(f) for f in a.facts.split(",")] if a.facts else sorted(names):
        name, bins = names[fact]
        print(name)
        for b, label in enumerate(bins):
            row = []
            for _, strata in KINDS:
                nodes = sum(total[fact, b, 2 * s + side][1] for s in strata for side in (0, 1) if (fact, b, 2 * s + side) in total)
                share = nodes / max(1, sum(whole[2 * s + side][1] for s in strata for side in (0, 1)))
                if share < 0.004:
                    row.append(f"{'-':>30}")
                    continue
                without = [v for v in (value(fact, b, strata, g) for g in range(len(games))) if v == v]
                mean, k = sum(without) / max(1, len(without)), len(without)
                margin = 1.96 * math.sqrt((k - 1) / k * sum((v - mean) ** 2 for v in without)) if k > 2 else math.nan
                row.append(f"{100 * share:5.1f}% {value(fact, b, strata):6.2f} +/- {margin:5.2f}".rjust(30))
            if any(r.strip() != "-" for r in row):
                print(f"  {label:<18}" + "".join(row))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="what", required=True)
    p = sub.add_parser("play")
    p.add_argument("--engine", required=True, help="built from a source with src/search/coin.rs")
    p.add_argument("--out", required=True, help="beginning of the names of the new files, one a worker")
    p.add_argument("--nodes", type=int, default=1600000, help="a move")
    p.add_argument("--minutes", type=float, default=8)
    p.add_argument("--workers", type=int, default=os.cpu_count() or 1)
    p.add_argument("--seed", default="1", help="openings and coins")
    p.set_defaults(run=play)
    r = sub.add_parser("read")
    r.add_argument("sources", nargs="+")
    r.add_argument("--facts", help="numbers, by commas (default: all)")
    r.set_defaults(run=read)
    a = ap.parse_args()
    a.run(a)


if __name__ == "__main__":
    main()
