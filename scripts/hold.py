#!/usr/bin/env python3
"""Hold test: how often does a build hold (or convert) an uneven opening against one fixed opponent?

A gauntlet's rating mixes three kinds of game: level openings, openings one
side should win whatever is played, and the ones in between, where the worse
side can still hold with exact play. The last kind is where a draw turns
into a loss, so it says most about a build for the fewest games. This script
plays only those, always with the build under test on the same side, and
counts the games it does not lose.

    scripts/hold.py make BOOK.epd OUT [--engine E] [--nodes 100000] [--lo 55] [--hi 85]
        Search every position of BOOK with OUR engine and write OUT-w.epd
        (White is lo..hi centipawns behind) and OUT-b.epd (Black is). Only
        our own search decides, so the set may be used in any match.

    scripts/hold.py play OUT --new NEW --base BASE --opponent OPP
            [--nodes 100000] [--opponent-nodes N] [--tc 60+0.6] [--side worse|better]
            [--conc 8] [--hash 64] [--start N] [--limit N] [--no-adjudication]
        For every position, NEW and then BASE take the worse side (or the
        better one, to test converting) against OPP at a fixed number of
        nodes a move. Fixed nodes repeat exactly, so each position is played
        once per build and the two are compared position by position.
        With --tc both sides play on that clock instead (idle cores only):
        a build's defence at 50,000 nodes need not be its defence at a
        million, so confirm on the clock what the nodes suggest.

OPP may be a fixed build of ours (then this is a match between our own
builds: take a stronger one, or give it more nodes) or an outside engine.
With an outside engine this is a measurement like scripts/gauntlet.sh: the
games go to data/strength/hold/, which nothing else reads, and a change is
still accepted on matches between our own builds (project rules, README.md).
The same holds for a set chosen with an outside engine's help instead of by
`make`: keep it under data/strength/ and use it only against outside engines.
"""
import argparse
import math
import os
import re
import subprocess
import sys
import threading
import time


def uci_scores(engine, fens, nodes, workers):
    """White's score in centipawns after `nodes` for every FEN, by our engine."""
    out = [None] * len(fens)
    nxt = iter(range(len(fens)))
    lock = threading.Lock()

    def run():
        p = subprocess.Popen([engine], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                             stderr=subprocess.DEVNULL, text=True, bufsize=1)

        def send(s):
            p.stdin.write(s + "\n")
            p.stdin.flush()

        def until(token):
            last = None
            for line in p.stdout:
                if " score cp " in line and "bound" not in line:
                    last = int(line.split(" score cp ")[1].split()[0])
                elif " score mate " in line:
                    last = 30000 if int(line.split(" score mate ")[1].split()[0]) > 0 else -30000
                if line.startswith(token):
                    return last
            raise RuntimeError(f"{engine} stopped answering")

        send("uci")
        until("uciok")
        send("setoption name Hash value 32")
        while True:
            with lock:
                i = next(nxt, None)
            if i is None:
                break
            fen = fens[i]
            send("ucinewgame")
            send("position fen " + fen + ("" if len(fen.split()) >= 6 else " 0 1"))
            send(f"go nodes {nodes}")
            cp = until("bestmove")
            if cp is not None:
                out[i] = cp if fen.split()[1] == "w" else -cp
        send("quit")
        p.wait()

    threads = [threading.Thread(target=run) for _ in range(workers)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    return out


def make(a):
    fens = [line.strip() for line in open(a.book) if line.strip()]
    scores = uci_scores(a.engine, fens, a.nodes, a.conc)
    white = [f for f, s in zip(fens, scores) if s is not None and -a.hi <= s <= -a.lo]
    black = [f for f, s in zip(fens, scores) if s is not None and a.lo <= s <= a.hi]
    for name, rows in (("w", white), ("b", black)):
        with open(f"{a.out}-{name}.epd", "w") as f:
            f.writelines(r + "\n" for r in rows)
    print(f"{len(fens)} positions searched at {a.nodes} nodes by {a.engine}: "
          f"White {a.lo} to {a.hi} cp behind in {len(white)} ({a.out}-w.epd), Black in {len(black)} ({a.out}-b.epd)")


def fen_key(fen):
    return " ".join(fen.split()[:4])


def results(pgn):
    """FEN key -> (result for White: 1, 0.5, 0; White's name), from a fastchess PGN."""
    out = {}
    tags = {}
    for line in open(pgn, errors="replace"):
        m = re.match(r'\[(\w+) "(.*)"\]', line)
        if not m:
            continue
        if m.group(1) == "Event":
            tags = {}
        tags[m.group(1)] = m.group(2)
        res = {"1-0": 1.0, "0-1": 0.0, "1/2-1/2": 0.5}.get(tags.get("Result"))
        if res is not None and "FEN" in tags and "White" in tags:
            out[fen_key(tags["FEN"])] = (res, tags["White"])
    return out


def match(tested, opponent, epd, tested_white, a, pgn, count):
    """One build against the opponent over the first `count` positions of `epd`, the build always on one colour."""
    us = [f"cmd={tested}", "name=tested", f"tc={a.tc}" if a.tc else f"nodes={a.nodes}"]
    them = [f"cmd={opponent}", "name=opponent", f"tc={a.tc}" if a.tc else f"nodes={a.opponent_nodes or a.nodes}"]
    first, second = (us, them) if tested_white else (them, us)
    cmd = ["fastchess", "-engine", *first, "-engine", *second,
           "-each", f"option.Hash={a.hash}", "option.Threads=1",
           "-openings", f"file={epd}", "format=epd", "order=sequential", f"start={a.start}",
           "-games", "1", "-rounds", str(count), "-noswap",
           "-pgnout", f"file={pgn}", "-concurrency", str(a.conc), "-recover", "-ratinginterval", "0"]
    if not a.no_adjudication:
        cmd += ["-resign", "movecount=3", "score=600", "-draw", "movenumber=34", "movecount=8", "score=20"]
    done = subprocess.run(cmd, capture_output=True, text=True)
    if done.returncode != 0 or not os.path.exists(pgn):
        sys.exit(f"fastchess failed ({done.returncode}):\n{done.stdout[-2000:]}\n{done.stderr[-2000:]}")
    res = results(pgn)
    out = {}
    for k, (v, white) in res.items():
        if (white == "tested") != tested_white:
            sys.exit(f"{pgn}: the tested build was to play {'White' if tested_white else 'Black'} and did not")
        out[k] = v if tested_white else 1 - v
    return out


def binom_two_sided(b, c):
    """Exact sign test: chance of a split at least this uneven among b + c positions the builds differ on."""
    n = b + c
    if n == 0:
        return 1.0
    k = min(b, c)
    tail = sum(math.comb(n, i) for i in range(k + 1)) / 2 ** n
    return min(1.0, 2 * tail)


def play(a):
    if subprocess.run(["which", "fastchess"], capture_output=True).returncode != 0:
        sys.exit("fastchess not found on PATH")
    for e in (a.new, a.base, a.opponent):
        if not os.access(e, os.X_OK):
            sys.exit(f"no such engine: {e}")
    os.makedirs("data/strength/hold", exist_ok=True)
    stamp = time.strftime("%Y%m%dT%H%M%SZ", time.gmtime())
    got = {"new": {}, "base": {}}
    for colour in ("w", "b"):
        epd = f"{a.set}-{colour}.epd"
        if not os.path.exists(epd):
            continue
        count = sum(1 for line in open(epd) if line.strip()) - (a.start - 1)
        if a.limit:
            count = min(count, a.limit)
        if count <= 0:
            continue
        # The file names the side that is behind; the build under test takes it, or the other one.
        tested_white = (colour == "w") == (a.side == "worse")
        for name, engine in (("new", a.new), ("base", a.base)):
            pgn = f"data/strength/hold/{stamp}-{name}-{colour}.pgn"
            got[name].update(match(engine, a.opponent, epd, tested_white, a, pgn, count))
    if os.path.exists("config.json"):
        os.remove("config.json")
    keys = sorted(set(got["new"]) & set(got["base"]))
    n = len(keys)
    if not n:
        sys.exit("no games")
    aim = "held (not lost)" if a.side == "worse" else "won"

    def ok(r):
        return r > 0 if a.side == "worse" else r == 1

    limit = f"clock {a.tc}" if a.tc else f"{a.nodes} nodes a move against {a.opponent_nodes or a.nodes}"
    print(f"{n} positions, the tested build on the {a.side} side against {os.path.basename(a.opponent)}, {limit}")
    for name, engine in (("new", a.new), ("base", a.base)):
        r = [got[name][k] for k in keys]
        print(f"  {name:4s} {engine}: won {sum(x == 1 for x in r)}, drawn {sum(x == 0.5 for x in r)}, "
              f"lost {sum(x == 0 for x in r)}; {aim} {sum(ok(x) for x in r)} of {n} ({sum(ok(x) for x in r) / n:.1%})")
    b = sum(ok(got["new"][k]) and not ok(got["base"][k]) for k in keys)
    c = sum(ok(got["base"][k]) and not ok(got["new"][k]) for k in keys)
    diff = (b - c) / n
    margin = 1.96 * math.sqrt(b + c - (b - c) ** 2 / n) / n if b + c else 0.0
    print(f"  only new {aim.split()[0]}: {b}; only base: {c}; new minus base {100 * diff:+.1f} +/- {100 * margin:.1f} points "
          f"(sign test p = {binom_two_sided(b, c):.3f})")
    print(f"  games: data/strength/hold/{stamp}-*.pgn")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="mode", required=True)
    m = sub.add_parser("make")
    m.add_argument("book")
    m.add_argument("out")
    m.add_argument("--engine", default="target/release/MoruMori-1")
    m.add_argument("--nodes", type=int, default=100000)
    m.add_argument("--lo", type=int, default=55)
    m.add_argument("--hi", type=int, default=85)
    m.add_argument("--conc", type=int, default=os.cpu_count() or 1)
    m.set_defaults(run=make)
    g = sub.add_parser("play")
    g.add_argument("set")
    g.add_argument("--new", required=True)
    g.add_argument("--base", required=True)
    g.add_argument("--opponent", required=True)
    g.add_argument("--nodes", type=int, default=100000)
    g.add_argument("--opponent-nodes", type=int, default=0)
    g.add_argument("--tc", default="", help="play on this clock (fastchess tc=) instead of fixed nodes")
    g.add_argument("--side", choices=("worse", "better"), default="worse")
    g.add_argument("--conc", type=int, default=8)
    g.add_argument("--hash", type=int, default=64)
    g.add_argument("--start", type=int, default=1, help="first position of each file to play (1 = the first)")
    g.add_argument("--limit", type=int, default=0, help="positions to play from each file (0 = all from --start)")
    g.add_argument("--no-adjudication", action="store_true")
    g.set_defaults(run=play)
    a = p.parse_args()
    a.run(a)


if __name__ == "__main__":
    main()
