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

Do not add the effects up. The two sides are mirror images, so half of every
pair effect is added to each of its two switches: the figures compare a set of
changes with its complement, not with `main`. In the first use (2026-12-17) 34
winners summed to about +150 and added nothing visible in a match, and six that
made +7.7 +/- 4.9 here scored -7.0 +/- 7.4 directly against `main`.
`scripts/climb.py` continues from here, near the defaults.

Constants take part the same way (`--levels`, a JSON of {name: [low, high]}):
one side plays with the high value and the other with the low one, and the
effect is high against low.

A few groups of changes (`--groups`) can share a longer match the same way:
with three groups a quarter of the pairs is all of them against none.

Speed: the games run on the node clock, and each side's rate is the common
rate times the speed factor of each switch it has on (`--speed`, a JSON of
{switch: {"speed": factor}}; for a constant the factor of high over low), so
a switch that slows the engine pays for it.

The state is one line per pair and can be appended to with other sets of
switches or fixed options; `report` fits all lines given to it together and
shrinks the effects. A switch that a line does not name counts as absent from
it. `--print-every` refits as often while running; with hundreds of factors
leave that to a separate `report`.

Needs fastchess (on the PATH or --fastchess); the report needs numpy.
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
        # Changes that go on and off together: {name: {"set": ["f_x=1", ...], "speed": factor}}.
        self.groups = json.loads(Path(args.groups).read_text()) if args.groups else {}
        self.names = args.only or [n for n in switches_of(args.engine) if n not in args.exclude]
        if self.groups:
            self.names = list(self.groups)
        self.names += [n for n in self.levels if n not in self.names]
        self.speed = {k: v["speed"] for k, v in json.loads(Path(args.speed).read_text()).items()} if args.speed else {}
        self.speed.update({k: g.get("speed", 1.0) for k, g in self.groups.items()})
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
            if name in self.groups:
                if name in on:
                    options.update(o.split("=", 1) for o in self.groups[name]["set"])
                    rate *= self.speed[name]
                continue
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


def kind(name):
    return "switch" if name.startswith("f_") else "weight" if name.startswith("b_") else "constant"


def fit(rows):
    """Every effect at once, each shrunk towards zero by how widely effects of
    its kind really spread (empirical Bayes: the best of many noisy numbers is
    too good on average). Returns {name: (Elo, standard error)}, the spreads
    and the residual deviation of a pair."""
    import numpy as np

    names = sorted({n for r in rows for n in r["plus"] + r["minus"]})
    at = {n: i for i, n in enumerate(names)}
    x, y = np.zeros((len(rows), len(names))), np.zeros(len(rows))
    for j, r in enumerate(rows):
        x[j, [at[n] for n in r["plus"]]] = 1
        x[j, [at[n] for n in r["minus"]]] = -1
        y[j] = (r["w"] - r["l"]) * ELO
    kinds = np.array([kind(n) for n in names])
    spread = {str(k): 3.0 for k in set(kinds)}
    xx, xy, var = x.T @ x, x.T @ y, y.var()
    for _ in range(200):
        prior = np.array([spread[k] ** -2 for k in kinds])
        cov = np.linalg.inv(xx / var + np.diag(prior))
        mean = cov @ xy / var
        for k in spread:
            q = kinds == k
            spread[k] = max(0.05, float(np.sqrt(np.mean(mean[q] ** 2 + np.diag(cov)[q]))))
        left = y - x @ mean
        var = float(left @ left + np.trace(xx @ cov)) / len(y)
    error = np.sqrt(np.diag(cov))
    return {n: (float(mean[i]), float(error[i])) for n, i in at.items()}, spread, math.sqrt(var)


def report(args):
    rows = [json.loads(line) for path in args.state for line in open(path)]
    effects, spread, sd = fit(rows)
    games = sum(r["w"] + r["l"] + r["d"] for r in rows)
    draws = sum(r["d"] for r in rows) / games
    print(f"{games} games, {draws:.0%} drawn, {sum(r['odd'] for r in rows)} odd endings, {sd:.0f} Elo deviation per pair")
    for k, t in sorted(spread.items()):
        print(f"\n{k:<18}{'Elo':>7}{'+/-95%':>8}   (true effects spread by {t:.1f})")
        for n, (e, s) in sorted(effects.items(), key=lambda kv: -kv[1][0]):
            if kind(n) == k and (k != "weight" or abs(e) > s):
                print(f"{n:<18}{e:>+7.1f}{1.96 * s:>8.1f}")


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
    r.add_argument("--groups", help="JSON of changes to switch together, instead of single switches")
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
