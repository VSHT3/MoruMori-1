#!/usr/bin/env python3
"""A book of level openings, all from our own engine: books/MoruMori-v6.epd.

  scripts/even_book.py ENGINE OUT.epd [--count 4096] [--jobs 4]

The rating lists start their games from positions out of master games, where
eight or nine games in ten between the strongest engines are drawn. Our v1
book is four random moves, and those are often a pawn's worth of trouble for
one side. For a rating that stands beside theirs we need calmer starts, and
the project's rules allow none from outside, so the engine makes them:

1. `openings2 plies 4 margin 40 nodes 20000`: four random plies, thrown away
   if one side leads by more than 40 cp.
2. The engine plays eight plies on from there against itself, 40,000 nodes a
   move, so that the pieces come out as in a game.
3. It judges what it has reached with a fresh search of 250,000 nodes, and
   keeps the position if neither side leads by more than 12 cp.

Of 248 games of 0.3.3 against itself at 5+0.05, half on each book, 59% were
drawn from v1 and 81% from this one.

The same engine and arguments give the same book, whatever --jobs is. Needs
python-chess, for the bookkeeping only.
"""
import argparse
import os
import subprocess
from concurrent.futures import ThreadPoolExecutor
import threading

import chess

PLIES, MOVE_NODES, JUDGE_NODES = 8, 40_000, 250_000
START_MARGIN, PLAY_MARGIN, MARGIN = 40, 100, 12


class Engine:
    def __init__(self, path):
        self.p = subprocess.Popen([path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
        self.send("uci\nsetoption name Hash value 16\nsetoption name Threads value 1")
        self.fresh()

    def send(self, text):
        self.p.stdin.write(text + "\n")

    def until(self, word):
        last = ""
        for line in self.p.stdout:
            if line.startswith(word):
                return line, last
            if line.startswith("info") and " score " in line and " pv " in line:
                last = line
        raise SystemExit(f"the engine ended before its {word}")

    def fresh(self):
        self.send("ucinewgame\nisready")
        self.until("readyok")

    def search(self, start, moves, nodes):
        """The best move and the score in centipawns (None: a mate)."""
        self.send(f"position fen {start} moves {' '.join(moves)}" if moves else f"position fen {start}")
        self.send(f"go nodes {nodes}")
        best, info = self.until("bestmove")
        words = info.split()
        at = words.index("score")
        return best.split()[1], int(words[at + 2]) if words[at + 1] == "cp" else None


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("engine")
    p.add_argument("out")
    p.add_argument("--count", type=int, default=4096)
    p.add_argument("--starts", type=int, default=12288, help="positions of four random plies to begin from")
    p.add_argument("--jobs", type=int, default=4)
    a = p.parse_args()
    engine = os.path.abspath(a.engine)
    starts = subprocess.run(
        [engine, "openings2", "count", str(a.starts), "plies", "4", "nodes", "20000", "margin", str(START_MARGIN),
         "threads", str(a.jobs)], capture_output=True, text=True, check=True).stdout.splitlines()
    print(f"{len(starts)} starts", flush=True)
    mine = threading.local()

    def grow(epd):
        if not hasattr(mine, "engine"):
            mine.engine = Engine(engine)
        e = mine.engine
        start = " ".join(epd.split()[:4]) + " 0 3"
        board, moves = chess.Board(start), []
        e.fresh()
        for _ in range(PLIES):
            move, score = e.search(start, moves, MOVE_NODES)
            if score is None or abs(score) > PLAY_MARGIN:
                return None
            moves.append(move)
            board.push_uci(move)
        if board.is_check() or board.is_game_over():
            return None
        e.fresh()
        _, score = e.search(board.fen(), [], JUDGE_NODES)
        return board.epd() if score is not None and abs(score) <= MARGIN else None

    seen, tried = {}, 0
    with ThreadPoolExecutor(a.jobs) as pool:
        for at in range(0, len(starts), 64):
            for epd in pool.map(grow, starts[at:at + 64]):
                tried += 1
                if epd and len(seen) < a.count:
                    seen.setdefault(epd)
            print(f"{tried} tried, {len(seen)} kept", flush=True)
            if len(seen) >= a.count:
                break
    with open(a.out, "w") as f:
        f.writelines(f"{epd}\n" for epd in seen)
    # The engines end with their pipes.


if __name__ == "__main__":
    main()
