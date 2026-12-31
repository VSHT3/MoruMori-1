#!/usr/bin/env python3
"""Do we play worse from opening lines that people play than from our own random ones?

Measurement only (CONTRIBUTING.md, project rules). The workflow
.github/workflows/gauntlet.yml of this branch fetches a public book while it
runs; its lines and all games stay in the run's artifacts and never reach
training, tuning, the engine or our own books.

  filter   both books through the same sieve, our own search: one side leads by
           40 to 75 after 30,000 nodes and by less than 95 after 200,000
           (--low, --high, --most for other lines)
  play     one shard: every opponent, both books, fixed nodes, colours reversed
  read     all shards: Elo by opponent and book, margins by opening
"""
import argparse
import collections
import concurrent.futures
import glob
import itertools
import json
import math
import os
import random
import re
import subprocess
import threading


# The last exact score. The \b matters: without it "cp 57 lowerbound" is not
# passed over but read as 5, since \d+ gives its last digit back. The runs up to
# 53001595835 were sieved like that; `--as-first` makes their choice again.
EXACT = re.compile(r" score (cp|mate) (-?\d+)\b(?! (?:upper|lower)bound)")
FAULTY = re.compile(r" score (cp|mate) (-?\d+)(?! (?:upper|lower)bound)")


def scores(line):
    """The score of an info line by the right reading and by the faulty one, None where it has none."""
    found = (EXACT.search(line), FAULTY.search(line))
    return [None if m is None else int(m[2]) if m[1] == "cp" else 32000 for m in found]


class Engine:
    def __init__(self, path):
        self.p = subprocess.Popen([path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
        self.say("uci")
        self.until("uciok")
        self.say("setoption name Hash value 16")

    def say(self, line):
        self.p.stdin.write(line + "\n")

    def until(self, word):
        last = [None, None]
        for line in self.p.stdout:
            last = [now if now is not None else before for now, before in zip(scores(line), last)]
            if line.startswith(word):
                return last
        raise SystemExit("the engine ended")

    def score(self, fen, nodes):
        self.say("ucinewgame")
        self.say(f"position fen {fen}")
        self.say(f"go nodes {nodes}")
        return self.until("bestmove")


def full(line):
    fields = line.split()
    return " ".join(fields[:6] if len(fields) >= 6 else fields[:4] + ["0", "1"])


def filter_books(a):
    local = threading.local()

    def passes(short, long):
        return short is not None and long is not None and a.low <= abs(short) <= a.high and abs(long) < a.most

    def judge(line):
        """The line, our two scores, and whether it is kept (by the faulty reading with --as-first)."""
        if not hasattr(local, "engine"):
            local.engine = Engine(a.engine)
        fen = full(line)
        short = local.engine.score(fen, 30_000)
        way = 1 if a.as_first else 0
        if short[way] is None or not a.low <= abs(short[way]) <= a.high:
            return fen, short[0], None, False
        long = local.engine.score(fen, 200_000)
        return fen, short[0], long[0], passes(short[way], long[way])

    rng = random.Random(a.seed)
    spare = 0 if a.own else a.calibrate
    want = {"own": a.count + a.calibrate + a.skip_own} if a.own else {}
    sources = {"own": a.own} if a.own else {}
    for path in a.human:
        name = os.path.basename(path).removesuffix(".epd")
        sources[name], want[name] = path, -((a.count + spare) // -len(a.human)) + a.skip_human
    out, facts, boards = {}, {}, set()  # a board stands once, whichever book it comes from
    with concurrent.futures.ThreadPoolExecutor(a.threads) as pool:
        for name, path in sources.items():
            lines = [l.strip() for l in open(path) if l.strip()]
            rng.shuffle(lines)
            kept, asked, inside, at = [], 0, 0, 0
            while len(kept) < want[name]:
                batch = lines[at: at + 256]
                if not batch:
                    raise SystemExit(f"{name}: too few lines pass")
                at += len(batch)
                for fen, short, long, good in pool.map(judge, batch):
                    asked += 1
                    inside += long is not None
                    board = " ".join(fen.split()[:4])
                    if good and (a.as_first or board not in boards):
                        boards.add(board)
                        kept.append({"fen": fen, "short": short, "long": long, "from": name})
            out[name] = kept[a.skip_own if name == "own" else a.skip_human: want[name]]
            if a.as_first:  # the lines of the first runs, without those that do not truly pass
                out[name] = [k for k in out[name] if passes(k["short"], k["long"])]
            facts[name] = {"asked": asked, "in the band": inside, "kept": len(kept), "used": len(out[name]),
                           "mean lead kept, 30k": sum(abs(k["short"]) for k in out[name]) / len(out[name]),
                           "mean lead kept, 200k": sum(abs(k["long"]) for k in out[name]) / len(out[name]),
                           "mean men": sum(sum(c.isalpha() for c in k["fen"].split()[0]) for k in out[name]) / len(out[name])}
            print(name, json.dumps(facts[name]), flush=True)
    own = out.pop("own", [])
    human = [k for group in itertools.zip_longest(*out.values()) for k in group if k]
    rng.shuffle(human)
    json.dump({"calibrate": own[a.count:] or human[a.count:], "own": own[:a.count], "human": human[:a.count], "facts": facts},
              open(a.out, "w"), indent=0)


def play(a):
    book = json.load(open(a.book))
    os.makedirs(a.out, exist_ok=True)
    for spec in a.opponents.split(","):
        name, nodes = spec.split(":")
        for part, variant in itertools.product(a.parts.split(","), a.variants.split(",")):
            mine = book[part][a.shard::a.shards]
            if not mine:
                continue
            options = [f"option.{o}" for o in variant.split("+") if "=" in o]
            epd = os.path.join(a.out, f"{part}.epd")
            open(epd, "w").writelines(k["fen"] + "\n" for k in mine)
            part += f" {variant}" if "," in a.variants else ""
            opp = os.path.abspath(os.path.join(a.engines, f"engine-{name}"))
            other = f"{opp}/engine"
            if name.startswith("self"):  # our own engine with other nodes
                other, opp = os.path.abspath(a.engine), os.getcwd()
            cmd = [a.fastchess, "-engine", f"cmd={os.path.abspath(a.engine)}", "name=ours", *([] if a.tc else [f"nodes={a.nodes}"]), *options,
                   "-engine", f"cmd={other}", f"dir={opp}", f"name={name}", *([] if a.tc else [f"nodes={nodes}"]),
                   "-each", *([f"tc={a.tc}", "option.Hash=64"] if a.tc else ["option.Hash=32"]), "option.Threads=1",
                   "-openings", f"file={epd}", "format=epd", "order=sequential",
                   "-games", "2", "-rounds", str(len(mine)), "-repeat", "-concurrency", str(a.concurrency), "-recover",
                   "-resign", "movecount=3", "score=600", "-draw", "movenumber=34", "movecount=8", "score=20",
                   "-pgnout", f"file={os.path.join(a.out, f'{part}~{name}.pgn')}", "nodes=true", "-ratinginterval", "0"]
            with open(os.path.join(a.out, f"{part}~{name}.log"), "w") as log:
                # Without a clock nothing else ends a game in which an engine
                # hangs (Obsidian did, in 2 of 4,000).
                try:
                    subprocess.run(cmd, stdout=log, stderr=subprocess.STDOUT, check=True, timeout=None if a.tc else 1200)
                except subprocess.TimeoutExpired:
                    print(f"{part} {name}: a game hangs, given up")


def games(path):
    for game in re.split(r"\n(?=\[Event )", open(path, encoding="utf-8", errors="replace").read()):
        tag = dict(re.findall(r'^\[(\w+) "([^"]*)"\]', game, re.M))
        if tag.get("Result") in ("1-0", "0-1", "1/2-1/2"):
            yield tag


def elo(s):
    return -400 * math.log10(1 / s - 1)


def slope(s):
    return 400 / math.log(10) / (s * (1 - s))


def read(a):
    book = json.load(open(a.book))
    print(json.dumps(book["facts"], indent=1))
    source = {" ".join(k["fen"].split()[:4]): k["from"] for part in ("calibrate", "own", "human") for k in book[part]}
    pairs = collections.defaultdict(dict)  # (part, opponent) -> opening -> points of our two games
    tally, odd = collections.Counter(), collections.Counter()
    for path in glob.glob(os.path.join(a.dir, "**", "*.pgn"), recursive=True):
        part, name = os.path.basename(path)[:-4].split("~")
        seen = collections.defaultdict(list)
        for tag in games(path):
            white = tag["White"] == "ours"
            r = tag["Result"]
            p = 0.5 if r == "1/2-1/2" else float((r == "1-0") == white)
            seen[" ".join(tag["FEN"].split()[:4])].append(p)
            tally[part, name, p] += 1
            if tag.get("Termination") not in ("normal", "adjudication", None):
                odd[name, tag["Termination"]] += 1
        for fen, points in seen.items():
            if len(points) == 2:
                pairs[part, name][fen] = sum(points)
            else:
                odd[name, "half a pair"] += 1
    if odd:
        print("odd endings:", dict(odd))
    names = sorted({n for _, n in pairs} | set(filter(None, a.opponents.split(","))))
    parts = sorted({p for p, _ in pairs})
    for part in parts:
        planned = len({" ".join(k["fen"].split()[:4]) for k in book[part.split(" ")[0]]})
        lack = {n: planned - len(pairs[part, n]) for n in names if len(pairs[part, n]) != planned}
        print(f"{part}: {planned} pairs planned with each, missing: {lack or 'none'}")
    names = [n for n in names if all(pairs[part, n] for part in parts)]

    def line(groups):
        """Mean Elo over groups of (weight, {opening: points}); an opening is one observation, over all of them."""
        value, move = 0.0, collections.defaultdict(float)
        for weight, points in groups:
            s = sum(points.values()) / len(points) / 2
            value += weight * elo(s)
            for fen, x in points.items():
                move[fen] += weight * slope(s) * (x / 2 - s) / len(points)
        return value, 1.96 * math.sqrt(sum(x * x for x in move.values()))

    print(f"\n{'':10s} {'opponent':20s} {'pairs':>6s} {'won':>5s} {'lost':>5s} {'drawn':>6s} {'Elo':>8s}")
    for part in parts:
        for n in names:
            w, l, d = (tally[part, n, p] for p in (1.0, 0.0, 0.5))
            v, m = line([(1, pairs[part, n])])
            print(f"{part:10s} {n:20s} {len(pairs[part, n]):6d} {w:5d} {l:5d} {d:6d} {v:+8.1f} +/- {m:.1f}")
        v, m = line([(1 / len(names), pairs[part, n]) for n in names])
        print(f"{part:10s} {'mean':20s} {'':25s} {v:+8.1f} +/- {m:.1f}")
    base = "own" if "own" in parts else next((p for p in parts if p.endswith(" plain")), None)
    for part in parts:
        if base is None or part == base:
            continue
        print(f"\n{part} less {base}:")
        for n in names:
            v, m = line([(1, pairs[part, n]), (-1, pairs[base, n])])
            print(f"  {n:20s} {v:+.1f} +/- {m:.1f}")
        v, m = line([(s / len(names), pairs[p, n]) for n in names for p, s in ((part, 1), (base, -1))])
        print(f"  {'mean of all':20s} {v:+.1f} +/- {m:.1f}   <- the line is read on this")
        kinds = sorted({source[f] for f in pairs[part, names[0]]})
        for kind in kinds if len(kinds) > 1 else []:
            some = [(1 / len(names), {f: x for f, x in pairs[part, n].items() if source[f] == kind}) for n in names]
            rest = [(-1 / len(names), {f: x for f, x in pairs[base, n].items() if source[f] in (kind, "own")}) for n in names]
            v, m = line(some + rest)
            print(f"  only {kind}: {v:+.1f} +/- {m:.1f}")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(required=True)
    f = sub.add_parser("filter")
    f.add_argument("--engine", required=True)
    f.add_argument("--own", help="none: human lines alone")
    f.add_argument("--human", nargs="*", default=[], help="public books; none: our own lines alone")
    f.add_argument("--count", type=int, required=True)
    f.add_argument("--calibrate", type=int, required=True)
    f.add_argument("--seed", type=int, default=31)
    f.add_argument("--skip-own", type=int, default=0, help="lines that an earlier run has played, by the same seed")
    f.add_argument("--skip-human", type=int, default=0, help="the same of each public book")
    f.add_argument("--as-first", action="store_true",
                   help="choose as the runs up to 53001595835 did, then leave out what fails the right reading")
    f.add_argument("--low", type=int, default=40)
    f.add_argument("--high", type=int, default=75)
    f.add_argument("--most", type=int, default=95)
    f.add_argument("--threads", type=int, default=4)
    f.add_argument("--out", required=True)
    f.set_defaults(func=filter_books)
    g = sub.add_parser("play")
    for name in ("engine", "engines", "fastchess", "book", "parts", "opponents", "out"):
        g.add_argument(f"--{name}", required=True)
    g.add_argument("--tc", default="", help="a real clock in place of the nodes, as 60+0.6")
    g.add_argument("--variants", default="plain", help="our options, as plain,KeepPieces=30,AvoidDraws=10+KeepPieces=30")
    for name in ("nodes", "shard", "shards", "concurrency"):
        g.add_argument(f"--{name}", type=int, required=True)
    g.set_defaults(func=play)
    r = sub.add_parser("read")
    r.add_argument("--dir", required=True)
    r.add_argument("--book", required=True)
    r.add_argument("--opponents", default="", help="those that should have played, by name, so that one without games is missed")
    r.set_defaults(func=read)
    a = p.parse_args()
    a.func(a)


if __name__ == "__main__":
    main()
