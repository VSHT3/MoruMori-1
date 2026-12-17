#!/usr/bin/env python3
"""Look for a better setting near the defaults, by playing promising settings.

    scripts/climb.py run --engine target/tune/release/MoruMori-1 --changes changes.json \\
        --state data/climb.jsonl --book data/v3.epd --minutes 60 --each "tc=inf nodes=100000"
    scripts/climb.py report --changes changes.json --state data/climb.jsonl

`changes.json` lists what may be changed, each on or off:

    {"gate":  {"set": ["f_quiet_gate=1"], "prior": 10, "sd": 8, "speed": 0.96},
     "tilt":  {"set": ["gate_tilt=120"], "needs": "gate"}}

`set` are UCI options, `prior` and `sd` what is believed of its Elo before the
games (default 0 and --sd), `speed` the engine's speed with it against
without, and `needs` another change without which it does nothing.

The model is the sum of one effect per change and a small one per pair of
changes. Each side of a game pair is the best setting under its own random
draw from what the games so far allow, so the games go to settings that may
still turn out best. A share of the pairs (--anchor) has the defaults on one
side. Read those first: they are ordinary games against the defaults and need
no model. The model's own figure for its best setting is too high, because it
picks the best of many noisy numbers.

`scripts/factorial.py` is the wider and coarser tool: it drops bad ideas but
cannot see how changes combine. An ordinary match decides in the end.

Changes can be added between runs on the same state. Needs fastchess, numpy.
"""

import argparse
import json
import math
import re
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import numpy as np

ELO = 400 / math.log(10)  # Elo per unit of (wins - losses) in a game pair, near equality
PAIR_DEVIATION = 146.0  # of one pair's result, in Elo
SPEED = 100.0  # Elo of a speed factor, times its logarithm: 1% is about 1 Elo
ADJUDICATION = "-resign movecount=3 score=600 -draw movenumber=34 movecount=8 score=20".split()


class Changes:
    def __init__(self, path, sd):
        self.all = json.loads(Path(path).read_text())
        self.names = list(self.all)
        self.n = len(self.names)
        at = {name: i for i, name in enumerate(self.names)}
        get = lambda key, default: np.array([c.get(key, default) for c in self.all.values()], float)
        self.prior, self.sd = get("prior", 0.0), get("sd", sd)
        self.cost = SPEED * np.log(get("speed", 1.0))
        self.needs = [at.get(c.get("needs"), -1) for c in self.all.values()]
        self.first, self.second = np.triu_indices(self.n, 1)

    def vector(self, names):
        return np.array([float(n in names) for n in self.names])

    def live(self, x):
        """`x` without the changes that do nothing because another is off."""
        x = x.copy()
        for i, j in enumerate(self.needs):
            if j >= 0 and not x[j]:
                x[i] = 0
        return x

    def listed(self, x):
        return [self.names[i] for i in np.flatnonzero(self.live(x))]

    def options(self, x):
        return [option for name in self.listed(x) for option in self.all[name]["set"]]

    def features(self, x):
        x = self.live(x)
        return np.concatenate([x, x[self.first] * x[self.second]])


class Model:
    """Gaussian beliefs about every effect and every pair effect."""

    def __init__(self, changes, pair_sd):
        self.c = changes
        sd = np.concatenate([changes.sd, np.full(len(changes.first), pair_sd)])
        self.precision = np.diag(sd**-2.0)
        self.weighted = self.precision @ np.concatenate([changes.prior, np.zeros(len(changes.first))])
        self.pairs, self.lock = 0, threading.Lock()
        self.refresh()

    def add(self, a, b, result):
        d = self.c.features(a) - self.c.features(b)
        with self.lock:
            self.precision += np.outer(d, d) / PAIR_DEVIATION**2
            self.weighted += d * result / PAIR_DEVIATION**2
            self.pairs += 1

    def refresh(self):
        with self.lock:
            precision, weighted = self.precision.copy(), self.weighted.copy()
        self.cov = np.linalg.inv(precision)
        self.mean = self.cov @ weighted
        self.root = np.linalg.cholesky(self.cov + 1e-9 * np.eye(len(self.cov)))

    def draw(self, rng):
        return self.mean + self.root @ rng.standard_normal(len(self.mean))

    def best(self, effects, rng=None):
        """The best setting for these effects, switching one change at a time."""
        value = lambda x: self.c.features(x) @ effects + self.c.live(x) @ self.c.cost
        x = np.zeros(self.c.n)
        now = value(x)
        for _ in range(30):
            moved = False
            for i in rng.permutation(self.c.n) if rng is not None else range(self.c.n):
                x[i] = 1 - x[i]
                then = value(x)
                if then > now:
                    now, moved = then, True
                else:
                    x[i] = 1 - x[i]
            if not moved:
                break
        return self.c.live(x)


def load(path, changes, model):
    rows = [json.loads(line) for line in path.open()] if path.exists() else []
    for r in rows:
        model.add(changes.vector(r["a"]), changes.vector(r["b"]), (r["w"] - r["l"]) * ELO)
    model.refresh()
    return rows


def report(changes, model, rows):
    direct = np.array([(r["w"] - r["l"]) * ELO for r in rows if not r["b"]])
    print(f"{len(rows)} pairs")
    if len(direct) > 2:
        late = direct[-len(direct) // 3 :]
        error = lambda y: 1.96 * y.std() / math.sqrt(len(y))
        print(f"against the defaults, as played: {direct.mean():+.1f} +/- {error(direct):.1f} ({len(direct)} pairs), "
              f"last third {late.mean():+.1f} +/- {error(late):.1f}")
    x = model.best(model.mean)
    f = changes.features(x)
    print(f"best setting by the model: {f @ model.mean:+.1f} +/- {1.96 * math.sqrt(f @ model.cov @ f):.1f} "
          f"(too high: see --help), speed {x @ changes.cost:+.1f}")
    print(" ".join(changes.options(x)) + "\n")
    print(f"{'change':<22}{'in that setting':>18}{'alone':>18}{'speed':>8}   (Elo, +/- 95%)")
    rows = []
    for i, name in enumerate(changes.names):
        on, off = x.copy(), x.copy()
        on[i], off[i] = 1, 0
        d, e = changes.features(on) - changes.features(off), np.eye(len(model.mean))[i]
        cell = lambda v: f"{v @ model.mean:+.1f} +/- {1.96 * math.sqrt(v @ model.cov @ v):.1f}"
        rows.append((-(d @ model.mean) - changes.cost[i], f"{'* ' if x[i] else '  '}{name:<20}{cell(d):>18}{cell(e):>18}"
                     f"{changes.cost[i]:>+8.1f}"))
    print("\n".join(line for _, line in sorted(rows)))


class Runner:
    def __init__(self, args, changes, model, rows):
        self.args, self.changes, self.model = args, changes, model
        self.k = 1 + max((r["k"] for r in rows), default=-1)
        self.openings = sum(1 for line in open(args.book) if line.strip())
        self.end = time.time() + 60 * args.minutes
        self.stop, self.lock, self.procs = threading.Event(), threading.Lock(), set()

    def settings(self, rng):
        a = self.model.best(self.model.draw(rng), rng)
        b = np.zeros(self.changes.n) if rng.random() < self.args.anchor else self.model.best(self.model.draw(rng), rng)
        if (a == b).all():
            i = rng.integers(self.changes.n)
            b[i] = 1 - b[i]
            b = self.changes.live(b)
        return a, b

    def worker(self, slot):
        args = self.args
        config = f"{tempfile.gettempdir()}/climb-{id(self)}-{slot}.json"
        while not self.stop.is_set() and time.time() < self.end:
            with self.lock:
                k, self.k = self.k, self.k + 1
            a, b = self.settings(np.random.default_rng(args.seed + k))
            if (a == b).all():
                continue
            side = lambda x: [f"option.{o}" for o in self.changes.options(x)]
            cmd = ["nice", "-n", "10", args.fastchess,
                   "-engine", f"cmd={args.engine}", "name=a", *side(a),
                   "-engine", f"cmd={args.engine}", "name=b", *side(b),
                   "-each", *args.each.split(), f"option.Hash={args.hash}", "option.Threads=1",
                   "-openings", f"file={args.book}", "format=epd", "order=sequential",
                   f"start={(args.start + k) % self.openings + 1}", "-games", "2", "-rounds", "1", "-repeat",
                   *ADJUDICATION, "-concurrency", "1", "-ratinginterval", "0", "-config", f"outname={config}"]
            proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL,
                                    text=True)
            self.procs.add(proc)
            out, _ = proc.communicate()
            self.procs.discard(proc)
            if self.stop.is_set():
                return
            m = re.findall(r"Games: (\d+), Wins: (\d+), Losses: (\d+), Draws: (\d+)", out)
            if not m or m[-1][0] != "2" or re.search(r"on time|disconnect|illegal|stall|crash", out, re.I):
                print(f"pair {k} left out:\n{out[-800:]}", file=sys.stderr, flush=True)
                continue
            w, l, d = map(int, m[-1][1:])
            row = dict(k=k, a=self.changes.listed(a), b=self.changes.listed(b), w=w, l=l, d=d)
            with self.lock, open(args.state, "a") as f:
                f.write(json.dumps(row) + "\n")
            self.model.add(a, b, (w - l) * ELO)

    def halt(self, *_):
        self.stop.set()
        for proc in list(self.procs):
            proc.terminate()

    def run(self):
        signal.signal(signal.SIGTERM, self.halt)
        signal.signal(signal.SIGINT, self.halt)
        threads = [threading.Thread(target=self.worker, args=(i,)) for i in range(self.args.workers)]
        for t in threads:
            t.start()
        while any(t.is_alive() for t in threads):
            time.sleep(1)
            if int(time.time()) % 45 == 0:
                self.model.refresh()


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("run", "report"):
        p = sub.add_parser(name)
        p.add_argument("--changes", required=True)
        p.add_argument("--state", required=True, type=Path, help="results, one line per pair, appended to")
        p.add_argument("--sd", type=float, default=4.0, help="believed spread of a change's effect")
        p.add_argument("--pair-sd", type=float, default=1.5, help="... and of what two changes do to each other")
        if name == "run":
            p.add_argument("--engine", required=True, help="a --features tune build")
            p.add_argument("--fastchess", default="fastchess")
            p.add_argument("--book", required=True)
            p.add_argument("--each", default="tc=inf nodes=25000", help="time control, as fastchess options")
            p.add_argument("--minutes", type=float, default=60, help="start no pair after this long")
            p.add_argument("--workers", type=int, default=4)
            p.add_argument("--hash", type=int, default=16)
            p.add_argument("--anchor", type=float, default=0.3, help="share of pairs against the defaults")
            p.add_argument("--start", type=int, default=0, help="openings to skip")
            p.add_argument("--seed", type=int, default=1000)
    args = ap.parse_args()
    changes = Changes(args.changes, args.sd)
    model = Model(changes, args.pair_sd)
    rows = load(args.state, changes, model)
    if args.cmd == "run":
        Runner(args, changes, model, rows).run()
        model = Model(changes, args.pair_sd)
        rows = load(args.state, changes, model)
    report(changes, model, rows)


if __name__ == "__main__":
    main()
