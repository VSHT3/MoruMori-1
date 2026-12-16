#!/usr/bin/env python3
"""Measure many on/off ideas in the same games (a two-level factorial screen).

    cargo build --release --features tune --target-dir target/tune
    scripts/factorial.py run --engine target/tune/release/MoruMori-1 --state data/fact.jsonl \\
        --book data/v3.epd --games 30000 --speed speed.json
    scripts/factorial.py report --state data/fact.jsonl

A match of "new" against "base" answers one question with all its games.
Here every game pair gives one side a random half of the switches and the
other side exactly the other half, and plays one opening with both colours.
For every switch, one side has it on and the other has it off in every game,
so every game says something about every switch. The random signs are
independent, so the effects separate by least squares, and the error of each
is the error a match of its own with the same number of games would have had:
N switches for the price of one.

What it measures is the main effect: a switch against its absence, averaged
over random settings of all the others. Where switches interact (two that
both reduce more, say) that is not the effect on top of `main`. So the screen
ranks and prunes a field; the winners are then played together against
`main` in an ordinary match, which is what decides.

Constants take part the same way (`--levels`, a JSON of {name: [low, high]}):
one side plays with the high value and the other with the low one, and the
effect is high against low.

Speed: the games run on the node clock, and each side's rate is the common
rate times the speed factor of each switch it has on (`--speed`, a JSON of
{switch: {"speed": factor}}; for a constant the factor of high over low), so
a switch that slows the engine pays for it.

The state is one line per pair and can be appended to with other sets of
switches or fixed options; `report` fits all lines given to it together. A
switch that a line does not name counts as absent from it.

Needs fastchess (on the PATH or --fastchess). Python standard library only.
"""

import argparse
import json
import math
import os
import random
import re
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ADJUDICATION = ["-resign", "movecount=3", "score=600", "-draw", "movenumber=34", "movecount=8", "score=20"]
ELO = 400 / math.log(10)  # Elo per unit of (wins - losses) in a game pair, near equality


def switches_of(engine):
    out = subprocess.run([engine], input="uci\nquit\n", capture_output=True, text=True, timeout=60).stdout
    return re.findall(r"option name (f_\w+) type spin", out)


class Runner:
    def __init__(self, args):
        self.args, self.lock = args, threading.Lock()
        self.levels = json.loads(Path(args.levels).read_text()) if args.levels else {}
        self.names = args.only or [n for n in switches_of(args.engine) if n not in args.exclude]
        self.names += [n for n in self.levels if n not in self.names]
        self.speed = {k: v["speed"] for k, v in json.loads(Path(args.speed).read_text()).items()} if args.speed else {}
        # How often each fact of the feature bank holds (`bank` command): the
        # bank's bias cancels the average of the weights, so a weight moves
        # effort between nodes and not the overall amount.
        self.often = {}
        for line in open(args.facts) if args.facts else []:
            _, name, share, *_ = line.split()
            self.often[name] = float(share)
        self.fixed = dict(kv.split("=", 1) for kv in args.option)
        self.book_lines = sum(1 for line in open(args.book) if line.strip())
        self.state = Path(args.state)
        done = [json.loads(line) for line in self.state.open()] if self.state.exists() else []
        self.k = 1 + max((r["k"] for r in done), default=-1)
        self.left = args.games // 2
        self.deadline = time.time() + args.minutes * 60 if args.minutes else None
        self.stop, self.procs, self.count, self.start = threading.Event(), set(), 0, time.time()

    def claim(self):
        with self.lock:
            if self.stop.is_set() or self.left <= 0 or (self.deadline and time.time() > self.deadline):
                return None
            self.left -= 1
            self.k += 1
            return self.k - 1

    def side(self, on):
        rate, options = self.args.node_time, dict(self.fixed)
        for name in self.names:
            low, high = self.levels.get(name, (0, 1))
            options[name] = high if name in on else low
            # A constant's factor is split between its two levels.
            factor = self.speed.get(name, 1.0)
            rate *= math.sqrt(factor) ** (1 if name in on else -1) if name in self.levels else factor ** (name in on)
        bias = {}
        for name, value in options.items():
            if name in self.often:
                decision = name.split("_")[1]
                bias[decision] = bias.get(decision, 0.0) - float(value) * self.often[name]
        options.update({f"b_{d}_bias": round(v) for d, v in bias.items()})
        options["NodeTime"] = round(rate)
        return [f"option.{k}={v}" for k, v in options.items()]

    def worker(self, slot):
        args = self.args
        config = Path(tempfile.gettempdir()) / f"factorial-{os.getpid()}-{slot}.json"
        while (k := self.claim()) is not None:
            rng = random.Random(f"{args.seed}:{k}")
            plus = [n for n in self.names if rng.random() < 0.5]
            minus = [n for n in self.names if n not in plus]
            cmd = ["nice", "-n", str(args.nice), args.fastchess,
                   "-engine", f"cmd={args.engine}", "name=plus", *self.side(plus),
                   "-engine", f"cmd={args.engine}", "name=minus", *self.side(minus),
                   "-each", f"tc={args.tc}", "timemargin=600000", f"option.Hash={args.hash}", "option.Threads=1",
                   "-openings", f"file={args.book}", "format=epd", "order=sequential",
                   f"start={k % self.book_lines + 1}", "-games", "2", "-rounds", "1", "-repeat", *ADJUDICATION,
                   "-concurrency", "1", "-ratinginterval", "0", "-config", f"outname={config}"]
            proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL,
                                    text=True)
            with self.lock:
                self.procs.add(proc)
            out, _ = proc.communicate()
            with self.lock:
                self.procs.discard(proc)
            if self.stop.is_set():
                return
            m = re.findall(r"Games: (\d+), Wins: (\d+), Losses: (\d+), Draws: (\d+)", out)
            odd = [line for line in out.splitlines()
                   if re.search(r"on time|disconnect|illegal|stall|crash", line, re.I)]
            if not m or int(m[-1][0]) != 2 or odd:
                print(f"pair {k} odd: plus={plus}\n{out[-1500:]}", file=sys.stderr, flush=True)
                if not m or int(m[-1][0]) != 2:
                    continue
            _, w, l, d = map(int, m[-1])
            with self.lock, self.state.open("a") as f:
                f.write(json.dumps(dict(k=k, plus=plus, minus=minus, w=w, l=l, d=d, fixed=self.fixed,
                                        tc=args.tc, odd=len(odd))) + "\n")
                self.count += 2
                if self.count % args.print_every == 0:
                    hours = (time.time() - self.start) / 3600
                    print(f"{time.strftime('%H:%M:%S')} {self.count} games, {self.count / hours:.0f}/h", flush=True)

    def halt(self, *_):
        self.stop.set()
        for proc in list(self.procs):
            proc.terminate()

    def run(self):
        signal.signal(signal.SIGTERM, self.halt)
        signal.signal(signal.SIGINT, self.halt)
        print(f"{len(self.names)} switches, up to {self.args.games} games, {self.args.tc} at "
              f"{self.args.node_time} nodes/ms, {self.args.workers} workers", flush=True)
        threads = [threading.Thread(target=self.worker, args=(i,)) for i in range(self.args.workers)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()


def solve(a, b):
    """Inverse of `a` and the solution of a x = b (Gauss-Jordan)."""
    n = len(a)
    m = [row[:] + [float(i == j) for j in range(n)] + [b[i]] for i, row in enumerate(a)]
    for c in range(n):
        p = max(range(c, n), key=lambda r: abs(m[r][c]))
        m[c], m[p] = m[p], m[c]
        d = m[c][c]
        m[c] = [v / d for v in m[c]]
        for r in range(n):
            if r != c and m[r][c]:
                f = m[r][c]
                m[r] = [x - f * y for x, y in zip(m[r], m[c])]
    return [row[n:2 * n] for row in m], [row[-1] for row in m]


def fit(rows, names=None):
    names = names or sorted({n for r in rows for n in r["plus"] + r["minus"]})
    at = {n: i for i, n in enumerate(names)}
    p = len(names)
    xx, xy, yy, data = [[0.0] * p for _ in range(p)], [0.0] * p, 0.0, []
    for r in rows:
        x = [0] * p
        for n in r["plus"]:
            x[at[n]] = 1
        for n in r["minus"]:
            x[at[n]] = -1
        y = r["w"] - r["l"]
        data.append((x, y))
        yy += y * y
        for i in range(p):
            if x[i]:
                xy[i] += x[i] * y
                row = xx[i]
                for j in range(p):
                    row[j] += x[i] * x[j]
    inv, beta = solve(xx, xy)
    sse = sum((y - sum(b * v for b, v in zip(beta, x))) ** 2 for x, y in data)
    var = sse / max(len(rows) - p, 1)
    return {n: (beta[i] * ELO, math.sqrt(var * inv[i][i]) * ELO) for n, i in at.items()}, var


def report(args):
    rows = [json.loads(line) for path in args.state for line in open(path)]
    effects, var = fit(rows)
    games = 2 * len(rows)
    draws = sum(r["d"] for r in rows) / games
    print(f"{games} games, {draws:.0%} drawn, variance of a pair {var:.3f}, {sum(r['odd'] for r in rows)} odd endings")
    # Shrink towards zero by the spread the effects really have (empirical Bayes):
    # the best of many noisy numbers is too good on average.
    spread = max(sum(e * e - s * s for e, s in effects.values()) / len(effects), 0.0)
    print(f"spread of the true effects: {math.sqrt(spread):.1f} Elo\n")
    print(f"{'switch':<18}{'Elo':>7}{'+/-95%':>8}{'z':>6}{'shrunk':>8}")
    for n, (e, s) in sorted(effects.items(), key=lambda kv: -kv[1][0]):
        print(f"{n:<18}{e:>+7.1f}{1.96 * s:>8.1f}{e / s:>+6.1f}{e * spread / (spread + s * s):>+8.1f}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("--engine", required=True, help="a --features tune build")
    r.add_argument("--fastchess", default="fastchess")
    r.add_argument("--book", required=True)
    r.add_argument("--state", required=True, help="results, one line per pair, appended to")
    r.add_argument("--only", nargs="*", help="just these switches")
    r.add_argument("--levels", help="JSON of constants to vary: {name: [low, high]}")
    r.add_argument("--facts", help="output of the engine's `bank` command (lines `fact NAME SHARE ...`)")
    r.add_argument("--exclude", nargs="*", default=["f_smp_vote"])
    r.add_argument("--option", action="append", default=[], metavar="NAME=VALUE", help="fixed for both sides")
    r.add_argument("--speed", help="JSON of speed factors")
    r.add_argument("--games", type=int, default=30000)
    r.add_argument("--minutes", type=float, help="start no pair after this long")
    r.add_argument("--tc", default="1+0.01")
    r.add_argument("--node-time", type=int, default=3000)
    r.add_argument("--hash", type=int, default=16)
    r.add_argument("--workers", type=int, default=os.cpu_count())
    r.add_argument("--nice", type=int, default=10)
    r.add_argument("--seed", type=int, default=1)
    r.add_argument("--print-every", type=int, default=500)
    p = sub.add_parser("report")
    p.add_argument("--state", required=True, nargs="+")
    args = ap.parse_args()
    if args.cmd == "run":
        args.engine, args.book = str(Path(args.engine).resolve()), str(Path(args.book).resolve())
        Runner(args).run()
    else:
        report(args)


if __name__ == "__main__":
    main()
