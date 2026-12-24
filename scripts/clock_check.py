#!/usr/bin/env python3
"""Does the engine keep its clock with a slow GUI? A table of real games.

  scripts/clock_check.py ENGINE [ENGINE ...] [--tc 60+1 40/60 ...] [--gui 0 100 spike ...]
      [--games 2] [--jobs 2] [--plies 200] [--option NAME=VALUE ...]

Each engine plays itself, one process a side, over every clock and every GUI.
Nobody waits for the GUI: what it costs is only taken off the clock, so a game
takes the thinking time alone (the full table for one engine about six hours
on one processor; --jobs plays that many games at once, one processor each).

A GUI is a number, the milliseconds it takes on an average move (each move
between half and one and a half of it), or one of
  spike      one second on one move in twenty, else nothing
  rounded    300 ms a move, and the clocks told are rounded to whole seconds
  seconds    nothing, but the clocks told are rounded to whole seconds
  hand       100 ms a move, and at move 30 somebody adds 20 s to both clocks
  generous   gives 20 ms back every move

The table: the lowest clock in seconds, games lost on time, and the mean
thinking time a move in seconds, for every engine in the order given.
"""
import argparse
import concurrent.futures
import os
import pathlib
import random
import subprocess
import sys
import time

CLOCKS = ["60+1", "30+0.5", "120+1", "10+0.1", "180+0", "40/60"]
GUIS = ["0", "10", "50", "100", "300", "600", "spike"]
BOOK = pathlib.Path(__file__).resolve().parent.parent / "books" / "MoruMori-v4.epd"


class Engine:
    def __init__(self, path, options):
        self.process = subprocess.Popen([path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
        self.send("uci")
        self.until("uciok")
        for option in ["Hash=16", *options]:
            name, value = option.split("=", 1)
            self.send(f"setoption name {name} value {value}")
        self.send("ucinewgame")
        self.send("isready")
        self.until("readyok")

    def send(self, line):
        self.process.stdin.write(line + "\n")

    def until(self, word):
        for line in self.process.stdout:
            if line.startswith(word):
                return line
        raise SystemExit("the engine ended by itself")


def cost(gui, move, spike, rng):
    """Seconds the GUI takes from the clock on this move."""
    if gui == "spike":
        return 1.0 if move % 20 == spike else 0.0
    ms = {"rounded": 300, "seconds": 0, "hand": 100, "generous": -20}.get(gui)
    return rng.uniform(0.5, 1.5) * (float(gui) if ms is None else ms) / 1000


def play(job):
    path, tc, gui, game, plies, options = job
    period, _, rest = tc.rpartition("/")
    period = int(period or 0)
    base, _, inc = rest.partition("+")
    base, inc = float(base), float(inc or 0)
    rng = random.Random(f"{tc} {gui} {game}")
    fen = " ".join(rng.choice(BOOK.read_text().splitlines()).split()[:4]) + " 0 1"
    spike = rng.randrange(20)
    engines = [Engine(path, options) for _ in range(2)]
    first = fen.split()[1] == "b"
    clocks, low, thought, moves, lost = [base, base], base, 0.0, [], False
    for ply in range(plies):
        side, move = (ply + first) % 2, ply // 2
        if gui == "hand" and ply in (60, 61):
            clocks[side] += 20
        told = [round(c) * 1000 if gui in ("rounded", "seconds") else int(c * 1000) for c in clocks]
        go = f"go wtime {told[0]} btime {told[1]} winc {int(inc * 1000)} binc {int(inc * 1000)}"
        if period:
            go += f" movestogo {period - move % period}"
        engine = engines[side]
        engine.send(f"position fen {fen}" + (" moves " + " ".join(moves) if moves else ""))
        start = time.monotonic()
        engine.send(go)
        best = engine.until("bestmove").split()[1]
        used = time.monotonic() - start
        if best in ("0000", "(none)"):
            break
        thought += used
        clocks[side] -= used + cost(gui, move, spike, rng)
        low = min(low, clocks[side])
        if clocks[side] < 0:
            lost = True
            break
        clocks[side] += inc
        if period and move % period == period - 1:
            clocks[side] += base
        moves.append(best)
    for engine in engines:
        engine.send("quit")
        engine.process.wait()
    print(f"{path} {tc} {gui} game {game}: {len(moves)} plies, lowest {low:.2f}" + (", LOST ON TIME" if lost else ""),
          file=sys.stderr, flush=True)
    return low, lost, thought / max(len(moves) + lost, 1)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("engines", nargs="+")
    p.add_argument("--tc", nargs="+", default=CLOCKS)
    p.add_argument("--gui", nargs="+", default=GUIS)
    p.add_argument("--games", type=int, default=2)
    p.add_argument("--jobs", type=int, default=2)
    p.add_argument("--plies", type=int, default=200)
    p.add_argument("--option", action="append", default=[], metavar="NAME=VALUE")
    a = p.parse_args()
    rows = [(tc, gui) for tc in a.tc for gui in a.gui]
    engines = [os.path.abspath(e) for e in a.engines]
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as pool:
        games = {(tc, gui, e): [pool.submit(play, (e, tc, gui, g, a.plies, a.option)) for g in range(a.games)]
                 for tc, gui in rows for e in engines}
        print("| Clock | GUI | " + " | ".join(f"{pathlib.Path(e).name}: lowest | lost | mean" for e in engines) + " |")
        print("|---|---|" + "---|---|---|" * len(engines))
        for tc, gui in rows:
            cells = []
            for e in engines:
                done = [g.result() for g in games[tc, gui, e]]
                lost = sum(g[1] for g in done)
                cells.append(f"{min(g[0] for g in done):.2f} | {lost} of {len(done)} | {sum(g[2] for g in done) / len(done):.2f}")
            print(f"| {tc} | {gui} | " + " | ".join(cells) + " |", flush=True)


if __name__ == "__main__":
    main()
