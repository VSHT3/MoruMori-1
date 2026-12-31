#!/usr/bin/env python3
"""Two controls for a measurement of 31 December: what an engine carries over from move to move
brought 0.3.4 +132.4 +/- 5.5 Elo on our book v5 and +116.0 +/- 5.2 on v7.

  sf19    Stockfish 19 against itself told `ucinewgame` before every move: is it less on v7 there too?
  half    0.3.4 at 50,000 against 25,000 nodes a move: how far does v7 press a gap together at all?

Measurement only (CONTRIBUTING.md, project rules). Fixed nodes, our own books, 2,500 lines of each by lot.

  lines    the lines, the same as in the measurement (checked by checksum)
  check    the doors: `emptied` gives the searches of `ucinewgame`, `kept` does not
  play     one shard
  read     all shards, once
  door     (internal) the engine behind `emptied`
"""
import argparse
import collections
import glob
import hashlib
import math
import os
import random
import re
import subprocess
import sys

NODES = {"sf19": (31500, 31500), "half": (50000, 25000)}
SUMS = {"v5": "946b7ed255e64c8bfe20d49e64233b2042bdf06dae37786484328962c006f0ec", "v7": "9622f2fa0bccfac816d28cfbe9cc47b038f132e2353c142b9ad5e5f90ff2a01d"}


def lines(a):
    rng = random.Random(20261231)
    for book in ("v5", "v7"):
        every = [l.strip() for l in open(f"{a.books}/MoruMori-{book}.epd") if l.strip()]
        text = "".join(l + "\n" for l in rng.sample(every, 2500))
        got = hashlib.sha256(text.encode()).hexdigest()
        if got != SUMS[book]:
            raise SystemExit(f"{book}: other lines than in the measurement ({got})")
        open(os.path.join(a.out, f"carry-{book}.epd"), "w").write(text)
        print(book, "2,500 lines, the same as in the measurement")


def door(a):
    p = subprocess.Popen([a.engine], stdin=subprocess.PIPE)
    for line in sys.stdin.buffer:
        p.stdin.write(b"ucinewgame\n" + line if line.startswith(b"position") else line)
        p.stdin.flush()
        # The match runner leaves our input open and waits for us to end.
        if line.startswith(b"quit"):
            break
    p.stdin.close()
    p.wait()


def door_file(engine, out):
    path = os.path.abspath(os.path.join(out, "emptied.sh"))
    open(path, "w").write(f'#!/bin/bash\nexec python3 "{os.path.abspath(__file__)}" door --engine "{os.path.abspath(engine)}"\n')
    os.chmod(path, 0o755)
    return path


def searches(command, new, nodes):
    p = subprocess.Popen([command], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    p.stdin.write("uci\nsetoption name Hash value 32\nucinewgame\n")
    found, moves = [], []
    for _ in range(12):
        p.stdin.write("ucinewgame\n" * new + "position startpos" + (" moves " + " ".join(moves) if moves else "") + f"\ngo nodes {nodes}\n")
        p.stdin.flush()
        last = ""
        for line in p.stdout:
            if line.startswith("info") and " score " in line:
                last = re.sub(r" (nps|time|hashfull) \d+", "", line.split(" pv ")[0])
            if line.startswith("bestmove"):
                moves.append(line.split()[1])
                break
        found.append((moves[-1], last))
    p.stdin.write("quit\n")
    p.stdin.close()
    p.wait()
    return found


def check(a):
    emptied = door_file(a.sf, a.out)
    new = searches(os.path.abspath(a.sf), True, 31500)
    same = sum(x == y for x, y in zip(searches(emptied, False, 31500), new))
    kept = sum(x == y for x, y in zip(searches(os.path.abspath(a.sf), False, 31500), new))
    print(f"Stockfish: emptied against ucinewgame {same} of 12 alike, kept against it {kept}")
    if same != 12 or kept > 6:
        raise SystemExit("the doors are not what they should be")


def play(a):
    os.makedirs(a.out, exist_ok=True)
    for match in ("sf19", "half"):
        for book in ("v5", "v7"):
            mine = open(os.path.join(a.lines, f"carry-{book}.epd")).read().splitlines()[a.shard::a.shards]
            if a.few:
                mine = mine[:a.few]
            epd = os.path.join(a.out, f"{book}.epd")
            open(epd, "w").writelines(l + "\n" for l in mine)
            one = os.path.abspath(a.sf if match == "sf19" else a.ours)
            two = door_file(a.sf, a.out) if match == "sf19" else one
            nodes = NODES[match]
            cmd = [a.fastchess, "-engine", f"cmd={one}", "name=full", f"nodes={nodes[0]}", "-engine", f"cmd={two}", "name=less", f"nodes={nodes[1]}",
                   "-each", "option.Hash=32", "option.Threads=1", "-openings", f"file={epd}", "format=epd", "order=sequential",
                   "-games", "2", "-rounds", str(len(mine)), "-repeat", "-concurrency", str(a.concurrency), "-recover",
                   "-resign", "movecount=3", "score=600", "-draw", "movenumber=34", "movecount=8", "score=20",
                   "-pgnout", f"file={os.path.join(a.out, f'{match}~{book}.pgn')}", "nodes=true", "-ratinginterval", "0"]
            with open(os.path.join(a.out, f"{match}~{book}.log"), "w") as log:
                try:
                    subprocess.run(cmd, stdout=log, stderr=subprocess.STDOUT, check=True, timeout=2400)
                except subprocess.TimeoutExpired:
                    print(f"{match} {book}: a game hangs, given up")
            print(match, book, len(mine), "lines played", flush=True)


def read(a):
    pairs, tally, odd = collections.defaultdict(dict), collections.Counter(), collections.Counter()
    for path in glob.glob(os.path.join(a.dir, "**", "*.pgn"), recursive=True):
        match, book = os.path.basename(path)[:-4].split("~")
        seen = collections.defaultdict(list)
        for game in re.split(r"\n(?=\[Event )", open(path, encoding="utf-8", errors="replace").read()):
            tag = dict(re.findall(r'^\[(\w+) "([^"]*)"\]', game, re.M))
            if tag.get("Result") not in ("1-0", "0-1", "1/2-1/2"):
                continue
            p = 0.5 if tag["Result"] == "1/2-1/2" else float((tag["Result"] == "1-0") == (tag["White"] == "full"))
            seen[" ".join(tag["FEN"].split()[:4])].append(p)
            tally[match, book, p] += 1
            if tag.get("Termination") not in ("normal", "adjudication", None):
                odd[match, tag["Termination"]] += 1
        for fen, points in seen.items():
            if len(points) == 2:
                pairs[match, book][fen] = sum(points) / 2
    print("missing pairs of 2,500:", {k: 2500 - len(v) for k, v in sorted(pairs.items()) if len(v) != 2500} or "none", "| odd endings:", dict(odd) or "none")

    def elo(v):
        v = list(v.values())
        n, m = len(v), sum(v) / len(v)
        return -400 * math.log10(1 / m - 1), 1.96 * math.sqrt(sum((x - m) ** 2 for x in v)) / n * 400 / math.log(10) / (m * (1 - m))

    found = {}
    for match in ("sf19", "half"):
        e = {b: elo(pairs[match, b]) for b in ("v5", "v7")}
        d = {b: 100 * tally[match, b, 0.5] / sum(tally[match, b, p] for p in (0.0, 0.5, 1.0)) for b in e}
        k = e["v7"][0] / e["v5"][0]
        found[match] = e["v7"][0] - e["v5"][0], math.hypot(e["v5"][1], e["v7"][1])
        print(f"{match:5s} v5 {e['v5'][0]:+.1f} +/- {e['v5'][1]:.1f} (drawn {d['v5']:.0f}%)  v7 {e['v7'][0]:+.1f} +/- {e['v7'][1]:.1f} ({d['v7']:.0f}%)  "
              f"v7 less v5 {found[match][0]:+.1f} +/- {found[match][1]:.1f}  v7 over v5 {k:.3f} +/- {abs(k) * math.hypot(e['v5'][1] / e['v5'][0], e['v7'][1] / e['v7'][0]):.3f}")
    print("0.3.4's carrying, read before: v7 less v5 -16.4 +/- 7.6, v7 over v5 0.876 +/- 0.054")
    print(f"ours less Stockfish's: {-16.4 - found['sf19'][0]:+.1f} +/- {math.hypot(7.6, found['sf19'][1]):.1f}")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(required=True)
    for name, run, need, numbers in (("lines", lines, ("books", "out"), ()), ("door", door, ("engine",), ()), ("check", check, ("sf", "out"), ()),
                                     ("play", play, ("sf", "ours", "fastchess", "lines", "out"), ("shard", "shards", "concurrency")), ("read", read, ("dir",), ())):
        s = sub.add_parser(name)
        for x in need:
            s.add_argument(f"--{x}", required=True)
        for x in numbers:
            s.add_argument(f"--{x}", type=int, required=True)
        if name == "play":
            s.add_argument("--few", type=int, default=0, help="this many lines a match only, for a try")
        s.set_defaults(func=run)
    a = p.parse_args()
    a.func(a)


if __name__ == "__main__":
    main()
