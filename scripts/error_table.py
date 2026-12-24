#!/usr/bin/env python3
"""The evaluation's error by the number of men on the board, of one or more networks.

    scripts/error_table.py NET|ENGINE [NET|ENGINE ...] [--nodes N]

NET is a .nnue file, asked through --engine (default target/release/MoruMori-1);
ENGINE is a build of ours with its own network, as a network of another shape
needs (MORUMORI_BUNDLE=NET cargo build --release --target-dir target/NAME).
ENGINE@NET asks NET through that build. NAME= before any of them names it in
the table.

IT ONLY MEASURES. The positions carry the scores of an outside engine, the
judge. They and everything printed here stay under data/strength/ (not in git)
or in a folder of their own on another machine: no trainer, tuner, opening
book or engine file may ever read them. Games between our own builds decide
which network is better; what this table can and cannot see is written in
docs/testing.md.

The positions were drawn once, blindly, from finished 60+0.6 matches between
our own builds, by bands of men, never in check, at most two of a game, and
judged once. Without --nodes a network says its raw evaluation, with
--nodes the search of its build says a score after N nodes (one thread, a new
game each). One factor per network brings its numbers to the judge's: 1 over
the slope of the network's numbers against the judge's, both through zero (the
factor of the smallest error would press a noisy network towards zero and turn
that into an offset of the side that stands better). Then, per band, in the
judge's centipawns:

    median, mean   of the absolute error
    White, Black   mean error (network minus judge, seen by the side to move)
                   with White and with Black to move

"quiet" are the positions whose best move, by the judge, is no capture and no
promotion. Compare raw evaluations there: elsewhere the error is mostly the
capture that hangs, which a search sees and our networks are not taught.

"+/-" and brackets are 95% intervals from drawing the opening pairs again
1,000 times. Of every two networks the last tables give the paired difference
of the mean error: below zero the first one is nearer to the judge.
"""
import argparse
import itertools
import os
import random
import re
import statistics
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PLACES = (os.path.join(ROOT, "data", "strength", "error-table", "positions.tsv"),
          os.path.expanduser("~/error-table/positions.tsv"))
BANDS = ((26, 32), (20, 25), (14, 19), (8, 13), (2, 7))
CAP = 1000      # a score beyond this many centipawns, or a mate, counts as this
REPEATS = 1000


class Engine:
    """One of our builds under UCI, with the network NET if one is given."""

    def __init__(self, path, net=None, nodes=0):
        self.p = subprocess.Popen([path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.ask("uci", "uciok")
        self.send("setoption name Threads value 1")
        self.send(f"setoption name Hash value {max(8, min(256, nodes // 5000))}")
        self.ask("isready", "readyok")
        if net:
            self.send(f"setoption name EvalFile value {os.path.abspath(net)}")
            said = [line for line in self.ask("isready", "readyok") if line.startswith("info string")]
            if said:    # it would go on with its own network
                sys.exit(f"{path} does not take {net}: {said[0][12:]}\nA network of another shape needs its own build: "
                         f"MORUMORI_BUNDLE={os.path.abspath(net)} cargo build --release --target-dir target/NAME, "
                         "then give target/NAME/release/MoruMori-1 in place of the network.")

    def send(self, line):
        self.p.stdin.write(line + "\n")
        self.p.stdin.flush()

    def ask(self, line, end):
        """Send a line; the answer up to the line that starts with END."""
        self.send(line)
        got = []
        for answer in self.p.stdout:
            got.append(answer.rstrip())
            if answer.startswith(end):
                return got
        sys.exit(f"{self.p.args[0]} ended while asked: {line}")

    def evaluation(self, fen):
        self.send(f"position fen {fen}")
        line = self.ask("eval", "network evaluation:")[-1]
        found = re.search(r"(-?\d+) cp", line)
        return int(found[1]) if found else sys.exit(f"{self.p.args[0]}: {line}")

    def score(self, fen, nodes):
        self.send("ucinewgame")
        self.send(f"position fen {fen}")
        for line in reversed(self.ask(f"go nodes {nodes}", "bestmove")):
            found = re.search(r" score (cp|mate) (-?\d+)(?! (?:lower|upper)bound)\b", line)
            if found:
                return int(found[2]) if found[1] == "cp" else CAP if int(found[2]) > 0 else -CAP
        sys.exit(f"{self.p.args[0]}: no score for {fen}")

    def quit(self):
        self.send("quit")
        self.p.wait()


def read_positions(path):
    """What the '#' lines say of the judge, and one dict per position."""
    if path is None:
        path = next((p for p in PLACES if os.path.exists(p)), None)
        if path is None:
            sys.exit("no positions at " + " or ".join(PLACES) + "\nThey are not in git: the outside judge's scores stay with the "
                     "developers. Any tab-separated file with the columns men, pair (positions with one name are drawn "
                     "together), fen and judge (centipawns, side to move) will do: --positions FILE.")
    with open(path) as f:
        lines = f.read().splitlines()
    about = [line[1:].strip() for line in lines if line.startswith("#")][-1:]
    head, *rows = [line.split("\t") for line in lines if line and not line.startswith("#")]
    rows = [dict(zip(head, row)) for row in rows]
    for r in rows:
        r["judge"], r["men"], r["white"] = int(r["judge"]), int(r["men"]), r["fen"].split()[1] == "w"
        r["band"] = next(i for i, (low, high) in enumerate(BANDS) if low <= r["men"] <= high)
        r["quiet"] = quiet(r["fen"], r["best"]) if "best" in r else True
    return " ".join(about), rows


def quiet(fen, move):
    """MOVE (as in e2e4) takes nothing and does not promote; en passant passes for quiet."""
    row = re.sub(r"\d", lambda d: "." * int(d[0]), fen.split("/")[8 - int(move[3])].split()[0])
    return len(move) == 4 and row["abcdefgh".index(move[2])] == "."


def ask_all(engine, net, fens, nodes, jobs):
    def part(k):
        e = Engine(engine, net, nodes)
        said = [e.score(fen, nodes) if nodes else e.evaluation(fen) for fen in fens[k::jobs]]
        e.quit()
        return said
    jobs = jobs if nodes else 1
    said = [0] * len(fens)
    with ThreadPoolExecutor(jobs) as pool:
        for k, answers in enumerate(pool.map(part, range(jobs))):
            said[k::jobs] = answers
    return [max(-CAP, min(CAP, s)) for s in said]


def factor(said, judge):
    """What brings the numbers to the judge's scale: 1 over their slope against the judge's."""
    slope = sum(s * j for s, j in zip(said, judge)) / sum(j * j for j in judge)
    return 1 / slope if slope > 0 else sys.exit("these numbers have nothing to do with the judge's")


def draws(rows, seed=1):
    """REPEATS times the opening pairs drawn again: the positions of each draw."""
    pairs = {}
    for i, r in enumerate(rows):
        pairs.setdefault(r["pair"], []).append(i)
    pairs, rng = list(pairs.values()), random.Random(seed)
    return [list(itertools.chain.from_iterable(rng.choices(pairs, k=len(pairs)))) for _ in range(REPEATS)]


def interval(values, drawn, keep, middle):
    """The 95% interval of MIDDLE (mean or median) of the values at the positions where KEEP is true."""
    again = sorted(middle([values[i] for i in draw if keep[i]]) for draw in drawn)
    return again[round(0.025 * len(again))], again[round(0.975 * len(again)) - 1]


def mean(values):
    return sum(values) / len(values) if values else 0.0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("nets", nargs="+", metavar="NET|ENGINE")
    parser.add_argument("--nodes", type=int, default=0, help="the score of a search of N nodes instead of the raw evaluation")
    parser.add_argument("--engine", default=os.path.join(ROOT, "target", "release", "MoruMori-1"), help="the build that is asked with a NET")
    parser.add_argument("--jobs", type=int, default=2, help="searches at a time with --nodes (default 2)")
    parser.add_argument("--positions", help="another file of judged positions")
    args = parser.parse_args()
    about, rows = read_positions(args.positions)
    judge, white, fens = [r["judge"] for r in rows], [r["white"] for r in rows], [r["fen"] for r in rows]
    lines = [(f"{low}-{high}", [r["band"] == b for r in rows]) for b, (low, high) in enumerate(BANDS)]
    lines = [line for line in lines if any(line[1])] + [("all", [True] * len(rows)), ("quiet", [r["quiet"] for r in rows])]
    drawn, errors = draws(rows), {}
    print(f"judge: {about}\n{len(rows)} positions, {len({r['pair'] for r in rows})} opening pairs; "
          + (f"scores after {args.nodes:,} nodes" if args.nodes else "raw evaluation") + "; centipawns of the judge")
    for spec in args.nets:
        name, _, path = spec.rpartition("=")
        name = name or os.path.basename(path).removesuffix(".nnue")
        name = next(n for n in itertools.chain([name], (f"{name}#{k}" for k in itertools.count(2))) if n not in errors)
        engine, _, net = path.rpartition("@") if path.endswith(".nnue") else (path, "", None)
        engine = os.path.abspath(engine or args.engine)
        for needed in filter(None, (engine, net)):
            if not os.path.exists(needed):
                sys.exit(f"no such file: {needed}")
        said = ask_all(engine, net, fens, args.nodes, args.jobs)
        f = factor(said, judge)
        signed = [f * s - j for s, j in zip(said, judge)]
        errors[name] = size = [abs(e) for e in signed]
        print(f"\n{name} (x {f:.3f})\n{'men':>6} {'n':>5}  {'median':>18}  {'mean':>13}  {'White to move':>14}  {'Black to move':>14}")
        for label, here in lines:
            low, high = interval(size, drawn, here, statistics.median)
            cells = [f"{statistics.median(itertools.compress(size, here)):5.1f} [{low:4.1f}, {high:4.1f}]"]
            for values, keep, plus in ((size, here, ""), (signed, [h and w for h, w in zip(here, white)], "+"),
                                       (signed, [h and not w for h, w in zip(here, white)], "+")):
                low, high = interval(values, drawn, keep, mean)
                cells.append(f"{mean(list(itertools.compress(values, keep))):{plus}5.1f} +/- {(high - low) / 2:3.1f}")
            print(f"{label:>6} {sum(here):5}  {cells[0]:>18}  {cells[1]:>13}  {cells[2]:>14}  {cells[3]:>14}", flush=True)
    for one, two in itertools.combinations(errors, 2):
        apart = [x - y for x, y in zip(errors[one], errors[two])]
        print(f"\n{one} minus {two}, mean error")
        for label, here in lines:
            low, high = interval(apart, drawn, here, mean)
            print(f"{label:>6}  {mean(list(itertools.compress(apart, here))):+6.2f}  [{low:+.2f}, {high:+.2f}]")


if __name__ == "__main__":
    main()
