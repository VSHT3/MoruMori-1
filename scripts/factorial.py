#!/usr/bin/env python3
"""Many on/off switches of the search in the same games: what each is worth.

  scripts/factorial.py run --engine target/tune/release/MoruMori-1 --out data/f.jsonl [--tc 5+0.05]
      [--node-time 4000 | --real-clock] [--flip 0.75] [--on f_a,f_b] [--out-of-play f_c] [--cpus 0-3] [--seed 1] [--pairs N]
  scripts/factorial.py analyse RUN_ID|FILE ... [--least 0] [--without f_a,f_b] [--exam FILE] [--silences f_c:f_d,f_e] [--plan next.json]
  scripts/factorial.py check
  scripts/factorial.py simulate [--switches 45] [--pairs 27500] [--sd 3] [--mean 0] [--between 0.5] [--flip 0.75]
      [--runs 24] [--jobs 6]

A switch is an entry `f_<name> = 0, 0, 1;` in src/params.rs. In every game pair
a switch differs between the two sides with chance q (--flip), on for either
side alike, and is off for both otherwise. All other constants keep their
defaults. The workflow of the tuner plays it on many runners:
`scripts/gha_spsa.py dispatch --flip 0.75`. A second run can be drawn around a
first choice: the switches of --on are on for both sides where they do not
differ, those of --out-of-play are always off.

What a pair tells. Let s_i be 1 where switch i is on and c = q / 2, the share
that is on. The strength of a build is sum(b_i s_i) + sum(g_ij (s_i - c) (s_j - c)):
b_i is what switching i on is worth on average in the company of the others as
they are drawn, g_ij what i and j give together beyond that. A pair measures
the difference of its two sides. A switch speaks where it differs, so the error
of b_i shrinks with the root of q, and two switches show their g_ij only while
q < 1. No g_ij leaks into a b_i. With q = 1 (opposite settings) half of all
switches are on in every build, far from any set we would choose; two
independent draws of 0 or 1 have the same company and speak half as often.
q = 3/4 keeps three quarters of the most a pair can say, sees pairs of
switches, and plays in a company of three in eight.

analyse fits all b_i at once by least squares and then all b_i and g_ij by
Bayes with spreads that the games themselves choose: b_i ~ N(m, T^2),
g_ij ~ N(e, U^2), where e below zero means that rules take each other's gain
away the more of them are on. That pulls noisy effects towards the common mean and is
what makes the promise of a chosen set honest: the largest of 45 measured
effects is large partly by luck. The set to switch on is every switch that is
expected to be worth more than it costs; its range is that of the model.

Below that stands a second reading of the same games, `Tails`, beside the first
and never instead of it. One spread T for all switches believes too little in
the few that matter much and too much in the rest. There most switches are drawn
from a narrow N(m, T1^2) and a few from a wide N(m, T2^2); T1, T2, m and the
share of the few are left to the games. From half of the first night it foretold
the worths in the other half with a squared error of 1.0 instead of 1.4, and it
promised that night's 36 +10 Elo where the first reading promised +29 and a match
gave +15 +/- 8. In the second stage, whose clear losers were gone, it gained
nothing, and it does not choose better: it is for sizes and promises
(EXPERIMENTS.md, "Can the same games tell more?"). It leaves out the exam and
what two switches give together. `check` tries it on made-up switches.

With --flip 1 every pair speaks for every switch, 1.33 times as much as with
0.75; only what two switches give each other cannot be seen then. How many
switches play costs next to nothing (400 in 11,600 pairs: 1.8% wider errors), so
dropping some during a run gains the others nothing. But the more play, the more
are on in every build: the worths are then those in a larger company.

A question with more than two answers (one constant with a new number and half the
way there) is a line of names in scripts/one-of.txt: at most one of them is on,
and the two sides get two different answers, each pair of answers as often as the
others. Each answer against none of them is then known 0.71 times as exactly as a
switch.

A switch may leave others without effect where it is on (--silences): there
those count as off, and a set takes either it or them, whichever is worth more.
Where that has been mended since, a third part names a switch that only the
mended builds have: then it holds for the earlier runs alone, and a set may
take both once the last run given knows it.

The rules chosen by one night are part of the engine in the next and no switch
there any more: --fixed names them, and a switch that only the runs with them
know. There they count as on for both sides (or off beside what silences them),
the best set keeps them, and its worth is given over them.

What a switch costs or gains in speed is measured with its code still in place.
An old rule that is switched off frees more once it is deleted (--freed: percent
of the speed).

A forecast made without these games (--exam, lines of name and figure) shifts
the mean: b_i ~ N(m + h x_i, T^2), x_i the figure in units of its spread, h one
number for all switches that the games choose. It has the weight it earns.

Several runs are fitted together. In those of a shorter clock or of another
company every b_i may be off by some d_i ~ N(0, D^2), D again chosen by the
games, so that they count for what they foretell of the last run given. All
worths are given for that one, its clock and its company. All runs must be on one
book: two are refused, for games on them are two measures (Elo reads larger on
v5, and fewer pairs end level). With --two-books the runs on another book than
the last one's count as earlier runs do, with a scatter of the results of
their own and off by some d_i each: they foretell, and nothing is added up.

Both sides of a pair are the same program at one node rate, so the games do not
charge a switch for the time it takes. The speed of each side is therefore
noted for every pair, a second regression says what each switch costs in nodes
per second over whole games, and analyse takes that off, at the price of the
clock the worths are given for (book v4: 1.65 Elo a percent at 10+0.1, 0.94 at
60+0.6; between them by the logarithm of the clock, so 1.33 at 20+0.2; on
another book nobody has measured it, and analyse says so).
"""

import argparse
import itertools
import json
import math
import os
import random
import signal
import subprocess
import sys
import tempfile
import threading
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import spsa  # noqa: E402
from gha_match import speeds_in  # noqa: E402

# Elo per point of wins - losses of a pair, near level: 400 / ln 10 = 173.7.
PAIR_ELO = 400 / math.log(10)
# Elo that half the speed costs on book v4, by the seconds of the clock (EXPERIMENTS.md, "price of speed").
# The second is 114.8 times v3's fall from clock to clock (80 +/- 23) and 60.5 +/- 12.8, at 2M against 1M nodes a move, together.
HALF_SPEED = {10: 114.8, 60: 65}
SPEED_BOOK = "MoruMori-v4"
# More switches than this are not taken at once.
MOST = 80


def speed_elo(clock):
    """Elo per unit of log speed at a clock of so many seconds, between the two measured ones."""
    (short, dear), (long, cheap) = HALF_SPEED.items()
    way = min(max(math.log(clock / short) / math.log(long / short), 0), 1)
    return dear * (cheap / dear) ** way / math.log(2)


class Pairs(spsa.Tuner):
    """spsa.py's workers, with a fresh setting for every pair and nothing that moves."""

    def __init__(self, args, names, book_lines, out):
        self.args, self.names, self.book_lines, self.out = args, names, book_lines, out
        self.lock, self.stop = threading.Lock(), threading.Event()
        self.claimed, self.done, self.procs, self.error = 0, 0, set(), None

    def next_point(self):
        with self.lock:
            if self.claimed >= self.args.limit or self.stop.is_set():
                return None
            k = self.claimed
            self.claimed += 1
        rng = random.Random(f"{self.args.seed}:{k}")
        plus, minus = zip(*((0, 0) if n in self.args.out else rng.choice(((1, 0), (0, 1))) if rng.random() < self.args.flip
                            else (int(n in self.args.on),) * 2 for n in self.names))
        plus, minus = dict(zip(self.names, plus)), dict(zip(self.names, minus))
        for group in self.args.one_of:
            two = rng.sample([None, *group], 2) if rng.random() < self.args.flip else [next((n for n in group if n in self.args.on), None)] * 2
            for side, answer in zip((plus, minus), two):
                side.update((n, int(n == answer)) for n in group)
        return {"k": k, "opening": rng.randrange(self.book_lines) + 1, "plus": plus, "minus": minus}

    def apply(self, point, wins, losses, draws, odd):
        # Nodes and seconds of both sides, over both games.
        pgn = Path(f"{self.args.pgn}-{threading.current_thread().name}.pgn")
        games = [plus + minus for _, (plus, minus) in speeds_in(pgn.read_text(), "plus")]
        pgn.unlink()
        speed = [round(sum(v), 3) for v in zip(*games)]
        row = [point["k"], point["opening"], *("".join(map(str, point[side].values())) for side in ("plus", "minus")),
               wins, losses, draws, odd, speed]
        with self.lock:
            self.out.write(json.dumps(row) + "\n")
            self.out.flush()
            self.done += 1
            for line in odd:
                print("warning: " + line, file=sys.stderr, flush=True)
            if self.done % 50 == 0:
                print(f"{self.done} pairs", flush=True)


def questions(names, out):
    """The questions with more than two answers among the switches in play (scripts/one-of.txt, a line of names for each)."""
    file = Path(__file__).resolve().parent / "one-of.txt"
    groups = [[n for n in line.split("#")[0].replace(",", " ").split() if n in names and n not in out] for line in open(file)] if file.exists() else []
    return [group for group in groups if len(group) > 1]


def one_cpu_a_core(cpus):
    """The first of the CPUs of every core among `cpus` (default: all)."""
    first = {}
    for line in subprocess.check_output(["lscpu", "-p=CPU,CORE,SOCKET"], text=True).splitlines():
        if not line.startswith("#"):
            cpu, *core = map(int, line.split(","))
            if not cpus or cpu in cpus:
                first.setdefault(tuple(core), cpu)
    return list(first.values())


def run(a):
    engine = str(Path(a.engine).resolve())
    options = spsa.engine_params(engine)[0]
    names = (spsa.ROOT / "exam-rules.txt").read_text().split()  # throwaway: only these, at fixed nodes
    if [n for n in names if list(options.get(n, {}).values()) != [0, 0, 1]]:
        sys.exit("a rule of exam-rules.txt is not a switch of this build")
    if not names:
        sys.exit(f"{engine}: no switches f_<name> = 0, 0, 1")
    on, out_of_play = ([n for n in text.split(",") if n] for text in (a.on, a.out_of_play))
    if not set(on + out_of_play) <= set(names):
        sys.exit(f"no such switches: {sorted(set(on + out_of_play) - set(names))}")
    if a.real_clock:
        a.node_time = 0
    book = subprocess.check_output(["bash", str(spsa.ROOT / "scripts" / "openings.sh"), engine], text=True,
                                   env=dict(os.environ, CONC="1")).strip()
    book_lines = sum(1 for line in open(book) if line.strip())
    args = argparse.Namespace(pairs=1, limit=a.pairs, tc=a.tc, timemargin=100 if a.real_clock else 120000, hash=a.hash, nodes=50000, nice=a.nice,
                              seed=a.seed, flip=a.flip, on=set(on), out=set(out_of_play), pgn=a.out, fixed={})
    cpus = spsa.parse_cpus(a.cpus)
    cpus = one_cpu_a_core(cpus) if a.real_clock else cpus or [None] * (os.cpu_count() or 1)
    host = spsa.Host("local", engine, book, cpus)
    args.one_of = questions(names, out_of_play)
    out = open(a.out, "x")
    out.write(json.dumps(dict(names=names, nodes=50000, seed=a.seed, flip=a.flip, on=on, out_of_play=out_of_play, one_of=args.one_of, tc=a.tc, node_time=a.node_time, hash=a.hash,
                              book=spsa.fingerprint(book), engine=spsa.fingerprint(engine))) + "\n")
    out.flush()
    print(f"{len(names) - len(out_of_play)} switches around {len(on)} that are on, {a.tc} "
          f"{'on the real clock' if a.real_clock else f'at {a.node_time} nodes/ms'}, {len(cpus)} workers", flush=True)
    pairs = Pairs(args, names, book_lines, out)
    signal.signal(signal.SIGTERM, pairs.told)
    threads = [threading.Thread(target=pairs.worker, args=(host, cpu, i), name=str(i), daemon=True) for i, cpu in enumerate(cpus)]
    for t in threads:
        t.start()
    while any(t.is_alive() for t in threads):
        for t in threads:
            t.join(0.5)
    print(f"{pairs.done} pairs played")
    if pairs.error:
        sys.exit(f"stopped: {pairs.error}")


# ----- Analysis (needs numpy) -----

def columns(plus, minus, share):
    """Regressors of the pairs: one column per switch, one per two switches. `share`: how often each
    switch is on in these pairs, one number, one per switch, or one per pair and switch."""
    import numpy as np
    i, j = np.triu_indices(plus.shape[1], 1)
    s, t = np.float32(plus - share), np.float32(minus - share)
    return s - t, s[:, i] * s[:, j] - t[:, i] * t[:, j]


def least_squares(x, y):
    """Estimates, their errors (from the pairs, whatever their variance), and the residuals."""
    import numpy as np
    # A switch out of play has an empty column: its estimate is 0.
    inv = np.linalg.pinv(x.T @ x, hermitian=True)
    b = inv @ (x.T @ y)
    left = y - x @ b
    half = (x * left[:, None]) @ inv
    return b, np.sqrt((half ** 2).sum(0) * len(y) / (len(y) - x.shape[1])), left


class Belief:
    """What the games say of all effects: a mixture over the spreads T and U, each weighed by how
    well it foretells the results."""
    MEAN_SD = 2.0
    # Every build of the games has some 3/8 of the switches on, and none has all off: what a set
    # is worth over all off is an extrapolation that hangs on e. This much is thought possible.
    FADE_SD = 0.02
    EXAM_SD = 1.0
    DRIFTS = (0.05, 0.5, 1, 2)
    # Small rules rarely give each other more than a part of what they are worth
    # alone, and the games can hardly tell: U is thought to be about this.
    BETWEEN_SCALE = 0.3
    SPREADS = (0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 2.5, 3, 4, 5, 7)
    BETWEEN = (0, 0.1, 0.15, 0.2, 0.3, 0.4, 0.5, 0.75, 1, 1.5, 2.5)

    def __init__(self, x, z, y, earlier, exam):
        """The rows are scaled to noise 1; `earlier`: see `judge`."""
        import numpy as np
        self.k = k = x.shape[1]
        # The common part e of all g_ij is a column of its own, and so is every
        # d_i once there are two runs.
        x = np.column_stack([x, z.sum(1)] + [x * earlier[:, None]] * bool(earlier.any()))
        width = x.shape[1]
        # The columns of the g_ij hardly overlap, and what the games say of one
        # g_ij is little beside its prior: taken as orthogonal. Only the weight
        # of each U feels the overlap of so many; it gets the next term of the
        # expansion in U^2 (`overlap`), its trace from random vectors.
        # (Everything beside `z` is brought to its precision: numpy is very slow at mixing two.)
        size, cross, right_z = (np.float64(v) for v in ((z ** 2).sum(0), np.float32(x.T) @ z, z.T @ np.float32(y)))
        alone = z.T @ np.float32(y - x @ np.linalg.lstsq(x, y, rcond=None)[0])
        probes = np.random.default_rng(1).choice(np.array([-1, 1], z.dtype), (len(y), 32))
        square = ((z @ (z.T @ probes)) ** 2).sum() / probes.shape[1]
        overlap = (square - size @ size) / 4 - (((z @ alone) ** 2).sum() - size @ alone ** 2) / 2
        gram, right_x = x.T @ x, x.T @ y
        self.cross, parts, logs = cross, [], []
        for between in self.BETWEEN:
            var = between ** 2 / (1 + between ** 2 * size)
            left, h = gram - cross * var @ cross.T, right_x - cross @ (var * right_z)
            base = right_z @ (var * right_z) - np.log1p(between ** 2 * size).sum() + 2 * var.mean() ** 2 * overlap
            base -= 2 * between / self.BETWEEN_SCALE
            for spread, drift in itertools.product(self.SPREADS, self.DRIFTS if width > k + 1 else self.DRIFTS[:1]):
                prior = np.diag([spread ** 2] * k + [self.FADE_SD ** 2] + [drift ** 2] * (width - k - 1))
                prior[:k, :k] += self.MEAN_SD ** 2 + self.EXAM_SD ** 2 * np.outer(exam, exam)
                inner = np.linalg.inv(prior) + left
                cov = np.linalg.inv(inner)
                b = cov @ h
                logs.append((base + h @ b - np.linalg.slogdet(prior @ inner)[1]) / 2)
                parts.append((spread, between, drift, var, cov, b, var * (right_z - cross.T @ b)))
        w = np.exp(np.array(logs) - max(logs))
        w[w < 1e-3 * w.sum()] = 0
        self.parts = [(p, *part) for p, part in zip(w / w.sum(), parts) if p > 0]
        b, g = (sum(part[0] * part[i] for part in self.parts) for i in (6, 7))
        self.mean = np.concatenate([b[:k], g + b[k]])

    def of(self, c):
        """Mean and standard deviation of the sum of c times the effects."""
        import numpy as np
        k, cx = self.k, np.zeros(len(self.cross))
        cx[:k + 1], cz = np.append(c[:k], c[k:].sum()), c[k:]
        mean = square = 0.0
        for p, _, _, _, var, cov, b, g in self.parts:
            m, v = cx @ b + cz @ g, cx - self.cross @ (var * cz) if cz.any() else cx
            mean += p * m
            square += p * (m ** 2 + cz ** 2 @ var + v @ cov @ v)
        return mean, math.sqrt(max(square - mean ** 2, 0))

    def spreads(self, which):
        """Mean and rough 95% range of T (0), U (1) or D (2)."""
        value = sorted((part[1 + which], part[0]) for part in self.parts)
        total, inside = 0.0, []
        for v, p in value:
            if total < 0.975 and total + p > 0.025:
                inside.append(v)
            total += p
        return sum(v * p for v, p in value), inside[0], inside[-1]


class Tails:
    """What the games say of each switch if most are worth little and a few much. Unlike `Belief` it takes the
    least-squares estimates as independent, which they nearly are. `b`, `v`: one row a run, estimates and
    squared errors, inf where a switch did not play; the last row is the run whose worths are asked for."""
    NARROW = (0.1, 0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 3)
    WIDE = (3, 5, 8, 12)
    SHARE = (0.03, 0.1, 0.2)
    MEANS = (-3, 3, 31)
    MEAN_SD = 2.0

    def __init__(self, b, v):
        import numpy as np
        shapes = [(t, t, 0.0) for t in self.NARROW]
        shapes += [(t, w, p) for t, w, p in itertools.product(self.NARROW, self.WIDE, self.SHARE) if w > t]
        priors = [(*shape, m) for shape in shapes for m in np.linspace(*self.MEANS)]
        logs, looks = [], []
        for drift in Belief.DRIFTS if len(b) > 1 else (0,):
            # All runs of a switch in one estimate; what they differ by speaks for or against the drift.
            noise = v + drift ** 2 * (np.arange(len(b)) < len(b) - 1)[:, None]
            size = 1 / (1 / noise).sum(0)
            one = size * (b / noise).sum(0)
            seen = np.isfinite(noise)
            apart = np.where(seen, np.log(np.where(seen, noise, 1)) + (b - one) ** 2 / noise, 0).sum(0) - np.log(size)
            looks.append((one, size))
            narrow, wide, share, centre = np.array(priors).T[:, :, None]
            dense = sum(part[0] for part in self.parts(one, size, narrow, wide, share, centre))
            logs.append(np.log(dense).sum(1) - apart.sum() / 2 - (centre[:, 0] / self.MEAN_SD) ** 2 / 2)
        logs = np.array(logs)
        weight = np.exp(logs - logs.max())
        at = np.argwhere(weight > 1e-4)
        self.weight = weight[tuple(at.T)] / weight[tuple(at.T)].sum()
        one, size = (np.array([look[i] for look in looks])[at[:, 0]] for i in (0, 1))
        narrow, wide, share, centre = np.array(priors)[at[:, 1]].T[:, :, None]
        parts = self.parts(one, size, narrow, wide, share, centre)
        total = parts[0][0] + parts[1][0]
        # Per prior: mean and variance of every switch, and its chance to be above zero.
        self.each = sum(w * m for w, m, _ in parts) / total
        self.variance = sum(w * (s + m ** 2) for w, m, s in parts) / total - self.each ** 2
        self.chance = self.weight @ (sum(w * above_zero(m / np.sqrt(s)) for w, m, s in parts) / total)
        self.mean = self.weight @ self.each
        self.sd = np.sqrt(self.weight @ (self.variance + self.each ** 2) - self.mean ** 2)
        self.narrow, self.share = self.weight @ narrow[:, 0], self.weight @ share[:, 0]
        two = self.weight * (share[:, 0] > 0)
        self.wide = two @ wide[:, 0] / max(two.sum(), 1e-12)

    @staticmethod
    def parts(one, size, narrow, wide, share, centre):
        """Weight, mean and variance of each switch as one of the many and as one of the few."""
        import numpy as np
        out = []
        for spread, weight in ((narrow, 1 - share), (wide, share)):
            total = spread ** 2 + size
            shrink = spread ** 2 / total
            out.append((weight * np.exp(-(one - centre) ** 2 / total / 2) / np.sqrt(total), centre + shrink * (one - centre), shrink * size))
        return out

    def of(self, c):
        """Mean and standard deviation of the sum of c times the effects."""
        value = self.each @ c
        mean = self.weight @ value
        return mean, math.sqrt(max(self.weight @ (value ** 2 + self.variance @ c ** 2) - mean ** 2, 0))


def above_zero(z):
    """Chance of a normal variable z standard deviations above zero to be positive (numpy has no erf)."""
    import numpy as np
    t = 1 / (1 + 0.2316419 * np.abs(z))
    tail = np.exp(-z * z / 2) / math.sqrt(2 * math.pi) * t * (0.319381530 + t * (-0.356563782 + t * (1.781477937 + t * (-1.821255978 + t * 1.330274429))))
    return np.where(z > 0, 1 - tail, tail)


def run_by_run(x, y, runs):
    """Least squares in each run alone: estimates and squared errors, inf where a switch did not play."""
    import numpy as np
    b, v = np.zeros((runs.max() + 1, x.shape[1])), np.full((runs.max() + 1, x.shape[1]), np.inf)
    for r in range(len(b)):
        part = runs == r
        played = (x[part] != 0).any(0)
        if part.sum() < 2 * played.sum():
            print(f"the second reading leaves out a run of {part.sum()} pairs with {played.sum()} switches: too few")
            continue
        b[r, played], se, _ = least_squares(x[part][:, played], y[part])
        v[r, played] = se ** 2
    return b, v


def gain_row(on, share):
    """The gain of switching `on` (0 or 1 each) on, over everything off, as a sum over all effects."""
    import numpy as np
    i, j = np.triu_indices(len(on), 1)
    share = np.broadcast_to(share, on.shape)
    return np.concatenate([on, 1.0 * on[i] * on[j] - share[j] * on[i] - share[i] * on[j]])


def best_set(mean, cost, share, rng):
    """The set with the largest expected gain less cost: climbs from many starts, one switch at a time."""
    import numpy as np
    k = len(cost)
    g = np.zeros((k, k))
    g[np.triu_indices(k, 1)] = mean[k:]
    g += g.T
    worth = mean[:k] - cost
    best, most = np.zeros(k, bool), 0.0
    for start in range(40):
        on = worth > 0 if start == 0 else rng.random(k) < 0.5
        while True:
            step = np.where(on, -1, 1) * (worth + g @ (on - share))
            i = step.argmax()
            if step[i] <= 1e-9:
                break
            on[i] = not on[i]
        value = gain_row(on, share) @ mean - cost @ on
        if value > most:
            best, most = on.copy(), value
    return best


def worth_taking(worth, most):
    """Every switch expected to be worth more than it costs, the best `most` of them. The g_ij are left
    out of the choice: a sum of so many, each mostly noise, can run away."""
    import numpy as np
    on = worth > 0
    on[np.argsort(-worth)[most:]] = False
    return on


def either_or(worth, cost, silent):
    """The cost with the losing side of every --silences priced out."""
    cost = cost.copy()
    worth = worth - cost
    for one, others in silent:
        cost[others if worth[one] > worth[others].clip(0).sum() else one] = 1e6
    return cost


def judge(plus, minus, shares, y, earlier, cost, exam=0, most=MOST, silent=(), book=None):
    """`shares`: per pair and switch, or one number. `earlier` marks the pairs of a shorter clock
    or of another company or book: their b_i may be off by a d_i. Worths are those of the other pairs.
    `book`: per pair, if there are two; each has its own scatter."""
    import numpy as np
    x, z = columns(plus, minus, shares)
    x = x.astype(float)
    share = np.broadcast_to(shares, x.shape)[~earlier][0]
    scale = np.ones(len(y))
    book = np.zeros(len(y)) if book is None else book
    for part in (chosen & (book == one) for chosen in (earlier, ~earlier) for one in np.unique(book)):
        if part.any():
            _, _, left = least_squares(x[part], y[part])
            scale[part] = math.sqrt(left @ left / (part.sum() - x.shape[1]))
    x, z, y = x / scale[:, None], z / np.float32(scale[:, None]), y / scale
    b, se, left = least_squares(x, y)
    belief = Belief(x, z, y, earlier, np.broadcast_to(np.float64(exam), len(b)))
    cost = either_or(belief.mean[:len(cost)], cost, silent)
    on = worth_taking(belief.mean[:len(cost)] - cost, most)
    return dict(x=x, y=y, share=share, b=b, se=se, left=left, z=z, belief=belief, on=on, cost=cost)


def read(sources, fixed=(), two_books=False):
    """Rows of all chains. A run may know switches that an earlier one did not have yet: those were off.
    `fixed`: groups (names, since) of switches that are on in every build that knows the switch `since`.
    The books come one a chain; two of them only if `two_books`."""
    files, wheres, rows = [], [], []
    with tempfile.TemporaryDirectory() as tmp:
        for source in sources:
            if source.isdigit():
                where = os.path.join(tmp, source)
                subprocess.run(["gh", "run", "download", source, "--pattern", "chain-*", "--dir", where], check=True)
                files += sorted(Path(where).glob("chain-*/factorial.jsonl"))
                wheres += [f"run {source}"] * (len(files) - len(wheres))
            else:
                files.append(Path(source))
                wheres.append(source)
        texts = [path.read_text().splitlines() for path in files]
    heads = [json.loads(text[0]) for text in texts]
    played = {}
    for head, where in zip(heads, wheres):
        played.setdefault(head["book"], where)
    if not two_books:
        spsa.one_book(played)
    named = {sha: spsa.one_book({sha: where}) for sha, where in played.items()}
    books = [named[head["book"]] for head in heads]
    names = list(dict.fromkeys(n for head in heads for n in head["names"]))
    if len({head["node_time"] == 0 for head in heads}) > 1:
        sys.exit("runs on the node clock and on the real clock do not go together")
    for chain, (head, text) in enumerate(zip(heads, texts)):
        place = {n: i for i, n in enumerate(head["names"])}
        q = head["flip"]
        # What is no switch there.
        there = {n: int(any(n in group and since in place for group, since in fixed)) for n in names if n not in place}
        answers = {n: len(group) + 1 for group in head.get("one_of", []) for n in group}
        company = tuple(there[n] if n in there else 0 if n in head["out_of_play"] else q / answers.get(n, 2) + (1 - q) * (n in head["on"]) for n in names)
        for line in text[1:]:
            k, opening, plus, minus, *rest = json.loads(line)
            plus, minus = ("".join(bits[place[n]] if n in place else str(there[n]) for n in names) for bits in (plus, minus))
            rows.append([chain, k, opening, plus, minus, *rest, float(head["tc"].split("+")[0]), company])
    return names, heads[0]["node_time"] == 0, rows, heads, books


def analyse(a):
    import numpy as np
    fixed = [(group.split(","), since) for group, since in (text.split(":") for text in a.fixed)]
    names, real, rows, heads, books = read(a.sources, fixed, a.two_books)
    fixed = [n for group, _ in fixed for n in group]
    chains = len(heads)
    book = np.array([books[r[0]] for r in rows])
    plus, minus = (np.array([[int(c) for c in r[side]] for r in rows]) for side in (3, 4))
    shares = np.array([r[11] for r in rows], float)
    silent = []
    for one, others, *mended in (text.split(":") for text in a.silences):
        i, js = names.index(one), [names.index(n) for n in others.split(",")]
        holds = np.array([[not mended or mended[0] not in heads[r[0]]["names"]] for r in rows])
        for table in (plus, minus, shares):
            table[:, js] = table[:, js] * (1 - table[:, [i]] * holds)
        if holds[-1]:
            silent.append((one, others.split(",")))
    # A switch that was out of play in every pair has nothing to tell.
    played = (plus != minus).any(0)
    names, plus, minus = [n for n, p in zip(names, played) if p], plus[:, played], minus[:, played]
    silent = [(names.index(one), [names.index(n) for n in others if n in names]) for one, others in silent if one in names and set(others) & set(names)]
    k, n = len(names), len(rows)
    result = np.array([r[5] - r[6] for r in rows], float)
    y = PAIR_ELO * result
    cost = np.where(np.isin(names, a.without.split(",")), 1e6, a.least)
    timed = np.array([len(r[9]) == 4 for r in rows])
    rate = np.array([math.log(r[9][0] / r[9][1] * r[9][3] / r[9][2]) for r in rows if len(r[9]) == 4])
    slower, slower_se, _ = least_squares((plus - minus)[timed].astype(float), rate)
    freed = dict(text.split("=") for text in a.freed.split(",") if text)
    clock = np.array([r[10] for r in rows])
    # The real clock has charged it in the games.
    price = speed_elo(clock[-1])
    speed = -price * (slower + np.array([float(freed.get(n, 0)) / 100 for n in names])) * (not real)
    shares = shares[:, played]
    # Worths are those of the last run, at its clock and in its company.
    earlier = (clock != clock[-1]) | (shares != shares[-1]).any(1) | (book != book[-1])
    exam = np.zeros(k)
    if a.exam:
        said = dict(line.split()[:2] for line in open(a.exam) if line.startswith("f_"))
        known = np.array([n in said for n in names])
        exam[known] = [float(said[n]) for n, there in zip(names, known) if there]
        exam[known] = (exam[known] - exam[known].mean()) / exam[known].std()
    found = judge(plus, minus, shares, y, earlier, cost + speed, exam, silent=silent, book=book)
    asked = found["cost"] - speed
    share = found["share"]
    b, se, belief, on = found["b"], found["se"], found["belief"], found["on"]
    base = np.isin(names, fixed)
    for one, others in silent:
        # Beside what silences it, a fixed rule has no say.
        base[others] &= not on[one]
    on, base = on | base, np.isin(names, fixed)
    print("; ".join(f"{((clock == c) & (book == on_book)).sum()} pairs at {c:g} s on {on_book}" for on_book, c in sorted(set(zip(book, clock)))))
    counts = [int((result == v).sum()) for v in (-2, -1, 0, 1, 2)]
    print(f"{n} pairs of {chains} chains, {k} switches; pairs by wins - losses {counts}, "
          f"variance {result.var():.3f}; first side {y.mean():+.2f} +/- {1.96 * y.std() / math.sqrt(n):.2f} Elo (should be 0)")
    halves = [least_squares(found["x"][h::2], found["y"][h::2])[0] for h in (0, 1)]
    print(f"every second pair against the others: correlation of the effects {np.corrcoef(*halves)[0, 1]:+.2f}")
    if a.exam:
        for text, part in (("all", known), ("those it rates above its mean", known & (exam > 0)), ("below", known & (exam < 0))):
            slope, slope_se, _ = least_squares(np.column_stack([np.ones(part.sum()), exam[part]]) / se[part, None], b[part] / se[part])
            print(f"exam against games, {text} ({part.sum()}): correlation {np.corrcoef(exam[part], b[part])[0, 1]:+.2f}, "
                  f"{slope[1]:+.2f} +/- {1.96 * slope_se[1]:.2f} Elo for one spread of the exam")
    chi = (b / se) @ (b / se)
    print(f"all effects zero? chi-square {chi:.0f} with {k} degrees of freedom ({(chi - k) / math.sqrt(2 * k):+.1f} sd)")
    texts = ["true effects spread by", "two switches together, beyond their sum, spread by", "effects in the earlier runs differ by"]
    for which, text in enumerate(texts[:3 if earlier.any() else 2]):
        print("{} {:.2f} Elo ({} to {})".format(text, *belief.spreads(which)))
    m, sd = belief.of(np.append(np.zeros(k), np.full(k * (k - 1) // 2, 2 / (k * (k - 1)))))
    print(f"any two together, on average {m:+.3f} +/- {1.96 * sd:.3f} Elo beyond their sum")

    print(f"\nWorth of each switch, Elo at the match conditions, in the company of {share.sum():.0f} of {k}.\n"
          "measured: least squares, +/- 95%. likely: after shrinking, +/- 95%; P: chance to be above zero.\n"
          "in the set: what the chosen set loses without it (or would gain with it).\n"
          f"speed: nodes per second with it, +/- {196 * slower_se.mean():.2f}%, at {price / 100:.2f} Elo a percent; not yet taken off the columns before.")
    if book[-1] != SPEED_BOOK and not real:
        print(f"That price was measured on {SPEED_BOOK}; on {book[-1]} nobody has measured it.")
    print(f"{'switch':<26}{'measured':>16}{'likely':>16}{'P':>6}{'in the set':>12}{'speed':>9}  odd endings")
    odd = np.array([bool(r[8]) for r in rows])
    unit = np.eye(k, len(belief.mean))
    whole = gain_row(on, share) @ belief.mean
    table = []
    for i in range(k):
        m, sd = belief.of(unit[i])
        other = on.copy()
        other[i] = not on[i]
        table.append((m, sd, (whole - gain_row(other, share) @ belief.mean) * (1 if on[i] else -1)))
    for i in sorted(range(k), key=lambda i: -table[i][0]):
        m, sd, inside = table[i]
        chance = 0.5 * (1 + math.erf(m / sd / math.sqrt(2)))
        faults = [int(odd[(plus[:, i] | minus[:, i]) == v].sum()) for v in (1, 0)]
        print(f"{'* ' if on[i] else '  '}{names[i]:<24}{b[i]:>+8.2f} +/-{1.96 * se[i]:>4.1f}{m:>+8.2f} +/-{1.96 * sd:>4.1f}{chance:>6.2f}"
              f"{inside:>+12.2f}{100 * (math.exp(slower[i]) - 1):>+8.2f}%" + (f"  {faults[0]} with, {faults[1]} without" if odd.any() else ""))

    # Two switches together: one at a time on what the single effects leave.
    z, left = found["z"], found["left"]
    size, left = np.float64((z ** 2).sum(0)), np.float32(left)
    first, second = np.triu_indices(k, 1)
    # Where every switch differs in every pair (--flip 1), twos have nothing to tell.
    told = size > 0
    z, size, first, second, two = z[:, told], size[told], first[told], second[told], belief.mean[k:][told]
    g = z.T @ left / size
    g_se = np.sqrt((z ** 2).T @ left ** 2) / size
    score = np.abs(g / g_se)
    order = np.argsort(-score)
    p = np.array([math.erfc(v / math.sqrt(2)) for v in score[order]])
    # Benjamini and Hochberg: share of false finds among this one and all stronger ones.
    q = np.minimum.accumulate((p * len(p) / np.arange(1, len(p) + 1))[::-1])[::-1]
    print(f"\nStrongest of {len(g)} twos (what both give beyond the sum of each). Corrected: chance that chance alone\n"
          "makes any of them so strong. False: share of false finds among this one and the stronger ones.")
    print(f"{'':<50}{'measured':>16}{'likely':>8}{'corrected':>11}{'false':>7}")
    for rank, at in enumerate(order[:10]):
        print(f"{names[first[at]] + ' x ' + names[second[at]]:<50}{g[at]:>+8.2f} +/-{1.96 * g_se[at]:>4.1f}{two[at]:>+8.2f}"
              f"{min(1, p[rank] * len(p)):>11.2f}{q[rank]:>7.2f}")

    def show(text, chosen):
        m, sd = belief.of(gain_row(chosen, share))
        charge = speed @ chosen
        print(f"\n{text}: {chosen.sum()} switches, {m - charge:+.1f} Elo over all off, 95% {m - charge - 1.96 * sd:+.1f} to "
              f"{m - charge + 1.96 * sd:+.1f} (measured effects added up: {b @ chosen:+.1f}; speed taken off: {charge:.1f})")
        print("  " + " ".join(f"{n}=1" for n, v in zip(names, chosen) if v))
    show(f"Best set, each switch asked for more than {a.least} Elo", on)
    if base.any():
        m, sd = belief.of(gain_row(on, share) - gain_row(base, share))
        m -= speed @ (1 * on - base)
        print(f"\nThe best set over the {base.sum()} that are fixed: {(on & ~base).sum()} switches more, {(base & ~on).sum()} replaced, "
              f"{m:+.1f} Elo, 95% {m - 1.96 * sd:+.1f} to {m + 1.96 * sd:+.1f}")
    sure = np.array([t[0] - speed[i] > asked[i] and t[0] > 1.645 * t[1] for i, t in enumerate(table)])
    show("Only those with P > 0.95", sure)

    # The second reading: most switches worth little, a few much.
    kinds = [json.dumps([head[key] for key in ("tc", "book", "flip", "on", "out_of_play", "names")]) for head in heads]
    place = {kind: i for i, kind in enumerate(dict.fromkeys(kinds[::-1]))}
    runs = np.array([len(place) - 1 - place[kinds[r[0]]] for r in rows])
    tails = Tails(*run_by_run((plus - minus).astype(float), y, runs))
    asked = either_or(tails.mean, cost + speed, silent)
    # What is fixed stays, and nothing that it silences comes beside it.
    few = worth_taking(tails.mean - asked, MOST)
    fixed_on = base.copy()
    for one, others in silent:
        fixed_on[others] &= not few[one]
    few |= fixed_on
    print(f"\nThe same games read again: most switches worth little, a few much. Most spread by {tails.narrow:.2f} Elo, "
          f"{100 * tails.share:.0f}% by {tails.wide:.1f}.\nlikely, P: as above. first: what the first reading says; ! where the two choose differently.")
    print(f"{'switch':<26}{'likely':>16}{'P':>6}{'first':>8}")
    for i in np.argsort(-tails.mean):
        print(f"{'* ' if few[i] else '  '}{names[i]:<24}{tails.mean[i]:>+8.2f} +/-{1.96 * tails.sd[i]:>4.1f}{tails.chance[i]:>6.2f}{table[i][0]:>+8.2f}{' !' if few[i] != on[i] else ''}")

    def again(text, chosen, beside):
        m, sd = tails.of(1.0 * chosen - beside)
        m -= speed @ (1.0 * chosen - beside)
        print(f"{text}: {m:+.1f} Elo, 95% {m - 1.96 * sd:+.1f} to {m + 1.96 * sd:+.1f}")
        return m, sd
    print()
    again(f"The first reading's best set, {on.sum()} switches, over all off", on, 0 * on)
    few_gain, few_sd = again(f"This reading's best set, {few.sum()} switches, over all off", few, 0 * few)
    if base.any():
        again(f"The first reading's over the {base.sum()} that are fixed", on, base)
        again("This reading's over them", few, base)
    print("  " + " ".join(f"{n}=1" for n, v in zip(names, few) if v))
    if a.plan:
        # For a second run: around this set, without the switches that are worth nothing with a
        # chance of 7 in 10. They would not make the others less exact, but keep worse company.
        lost = [names[i] for i, (m, sd, _) in enumerate(table)
                if not on[i] and (asked[i] > a.least + 1 or m - speed[i] + 0.5 * sd < 0)]
        gain, sd = belief.of(gain_row(on, share))
        Path(a.plan).write_text(json.dumps(dict(on=[n for n, v in zip(names, on) if v], out_of_play=lost, pairs=n,
                                                gain=gain - speed @ on, sd=sd,
                                                tails=dict(on=[n for n, v in zip(names, few) if v], gain=few_gain, sd=few_sd)), indent=1))


# ----- The method on made-up switches -----

def one_run(job):
    import numpy as np
    a, seed = job
    rng = np.random.default_rng(seed)
    k, n = a.switches, a.pairs
    i, j = np.triu_indices(k, 1)
    # What each is worth alone, and what every two give beyond their sum.
    if a.few:
        # Three switches in four worth nothing, the rest as much more: the same spread, another shape.
        true = np.where(rng.random(k) < 0.25, rng.normal(0, 2 * a.sd, k), 0) + a.mean
    else:
        true = rng.normal(a.mean, a.sd, k)
    effects = np.concatenate([true, rng.normal(a.fade, a.between, len(i))])
    share, u = a.flip / 2, rng.random((n, k))
    plus, minus = u < share, (share <= u) & (u < a.flip)
    elo = np.hstack(columns(plus, minus, 0)) @ effects
    # ... and in the company the games give it.
    true += share * (np.bincount(i, effects[k:], k) + np.bincount(j, effects[k:], k))
    # Results of pairs as at 5+0.05 (variance 0.46), tilted to the wanted mean.
    p = np.array([0.004, 0.214, 0.564, 0.214, 0.004]) * np.exp(np.outer(elo / PAIR_ELO / 0.46, np.arange(-2, 3)))
    p /= p.sum(1, keepdims=True)
    result = (rng.random((n, 1)) > p.cumsum(1)).sum(1) - 2
    cost = np.full(k, a.least)
    found = judge(plus, minus, share, PAIR_ELO * result, np.zeros(n, bool), cost)
    on, belief = found["on"], found["belief"]
    promised, sd = belief.of(gain_row(on, share))
    ideal = best_set(effects, np.zeros(k), 0, rng)
    plain = found["b"] > 0
    real = gain_row(on, 0) @ effects
    good, bad = true >= 1, true <= -1
    return dict(real=real, promised=promised, sd=sd, inside=abs(real - promised) < 1.96 * sd, ideal=gain_row(ideal, 0) @ effects,
                added=found["b"] @ plain, plain=gain_row(plain, 0) @ effects, size=on.sum(), best=ideal.sum(), good=good.sum(), found=(on & good).sum(),
                bad=bad.sum(), taken=(on & bad).sum(), error=math.sqrt(np.mean((found["b"] - true) ** 2)),
                shrunk=math.sqrt(np.mean((belief.mean[:k] - true) ** 2)), spread=belief.spreads(0)[0], between=belief.spreads(1)[0])


def simulate(a):
    import multiprocessing
    import numpy as np
    with multiprocessing.get_context("spawn").Pool(a.jobs) as pool:
        runs = pool.map(one_run, [(a, seed) for seed in range(a.runs)], chunksize=1)
    m = {key: np.mean([r[key] for r in runs]) for key in runs[0]}
    miss = np.array([r["real"] - r["promised"] for r in runs])
    print(f"{a.switches} switches, {a.pairs} pairs, flip {a.flip}, true effects N({a.mean}, {a.sd}){' in few' if a.few else ''}, "
          f"between two N({a.fade}, {a.between}): {a.runs} runs")
    print(f"  chosen {m['size']:.1f} switches (best {m['best']:.1f}): worth {m['real']:+.1f} Elo (best possible {m['ideal']:+.1f}); promised {m['promised']:+.1f} "
          f"+/- {1.96 * m['sd']:.1f}, real - promised {miss.mean():+.1f}, sd {miss.std(ddof=1):.1f}, within the range {100 * m['inside']:.0f}%")
    print(f"  true gainers of 1 Elo or more found {m['found']:.1f} of {m['good']:.1f}, true losers taken {m['taken']:.1f} of {m['bad']:.1f}; "
          f"error of an effect {m['error']:.2f}, after shrinking {m['shrunk']:.2f}")
    print(f"  all that measured above zero: worth {m['plain']:+.1f}, their measured sum {m['added']:+.1f}; "
          f"spread found {m['spread']:.2f}, between two {m['between']:.2f}", flush=True)


def check(a):
    """The second reading against the first on made-up switches of three kinds, the truth known."""
    import numpy as np
    rng = np.random.default_rng(1)
    kinds = {"most little, a few much": (0.8, 6, 0.05), "one spread": (1.5, 1.5, 0), "nothing at all": (0, 0, 0)}
    for name, (narrow, wide, share) in kinds.items():
        k, runs, error = 170, 40, 1.2
        wrong, inside, chance, said, real = np.zeros(2), [], [], [], []
        for _ in range(runs):
            spread = np.where(rng.random(k) < share, wide, narrow)
            truth = rng.normal(-0.4, spread) if narrow else np.zeros(k)
            # Two runs: in the first the switches are worth something else, the second has only half of them.
            v = np.full((2, k), error ** 2)
            v[1, k // 2:] = np.inf
            b = np.where(np.isfinite(v), truth + rng.normal(0, 1, (2, k)) * np.sqrt(np.where(np.isfinite(v), v, 0)), 0)
            b[0] += rng.normal(0, rng.choice(Belief.DRIFTS[:3]), k)
            tails = Tails(b, v)
            size = 1 / (1 / v).sum(0)
            one = size * (b / v).sum(0)
            t2 = max(one.var() - size.mean(), 0.05)
            plain = one.mean() + (one - one.mean()) * t2 / (t2 + size)
            wrong += [((plain - truth) ** 2).mean() / runs, ((tails.mean - truth) ** 2).mean() / runs]
            on = tails.mean > 0
            m, sd = tails.of(1.0 * on)
            said.append(m)
            real.append(truth[on].sum())
            inside.append(abs(truth[on].sum() - m) <= 1.96 * sd + 1e-9)
            chance.append([(truth[tails.chance > 0.9] > 0).sum(), (tails.chance > 0.9).sum()])
        sure = np.sum(chance, 0)
        print(f"{name}: squared error {wrong[0]:.3f} with one spread, {wrong[1]:.3f} with two; sets said {np.mean(said):+.1f}, are {np.mean(real):+.1f} Elo, "
              f"{100 * np.mean(inside):.0f}% inside the 95% range; of those with P > 0.9 {sure[0]} of {sure[1]} are above zero")
        assert wrong[1] < wrong[0] * (0.8 if share else 1.05 if narrow else 1.5) + 0.02, "the second reading is off"
        assert np.mean(inside) >= 0.88, "its range is too narrow"
        if narrow:
            assert abs(np.mean(said) - np.mean(real)) < 4, "its promise leans"
            assert sure[0] >= 0.88 * sure[1], "its chances lean"
    print("all well")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("--engine", required=True, help="built with --features tune")
    r.add_argument("--out", required=True, help="new file, one line per pair")
    r.add_argument("--tc", default="5+0.05")
    r.add_argument("--node-time", type=int, default=4000, help="nodes per millisecond, both sides")
    r.add_argument("--real-clock", action="store_true", help="the wall clock instead, one game a core: for rules of the time management")
    r.add_argument("--flip", type=float, default=0.75, help="chance that a switch differs between the sides")
    r.add_argument("--on", default="", help="switches that are on where they do not differ, by commas")
    r.add_argument("--out-of-play", default="", help="switches that stay off")
    r.add_argument("--hash", type=int, default=16)
    r.add_argument("--seed", default="1", help="settings and openings")
    r.add_argument("--cpus", help="as 0-3 (default: every CPU)")
    r.add_argument("--nice", type=int, default=10)
    r.add_argument("--pairs", type=int, default=10 ** 9, help="stop after this many (default: when told to)")
    n = sub.add_parser("analyse")
    n.add_argument("sources", nargs="+", help="runs on GitHub or files of `run`")
    n.add_argument("--least", type=float, default=0.0, help="Elo a switch must be worth to be taken")
    n.add_argument("--without", default="", help="switches not to take, by commas")
    n.add_argument("--silences", action="append", default=[], metavar="ONE:OTHERS[:SINCE]",
                   help="where ONE is on, the OTHERS do nothing; with SINCE only in runs that do not know that switch yet")
    n.add_argument("--freed", default="", metavar="NAME=PERCENT,...", help="speed that deleting the old rule gives beyond what the games show")
    n.add_argument("--fixed", action="append", default=[], metavar="NAMES:SINCE",
                   help="switches that are part of the engine in the runs that know the switch SINCE; once for each round that fixed some")
    n.add_argument("--two-books", action="store_true", help="take runs on another book as earlier runs, with a scatter of their own, instead of refusing them")
    n.add_argument("--exam", help="a forecast for the switches: lines of name and figure, larger is better")
    n.add_argument("--plan", help="write what a second run needs: the set, and the switches to leave out of play")
    sub.add_parser("check", help="the second reading of `analyse` on made-up switches")
    s = sub.add_parser("simulate")
    s.add_argument("--switches", type=int, default=45)
    s.add_argument("--pairs", type=int, default=27500)
    s.add_argument("--sd", type=float, default=3)
    s.add_argument("--mean", type=float, default=0)
    s.add_argument("--between", type=float, default=0.5)
    s.add_argument("--fade", type=float, default=0, help="mean of what two give beyond their sum")
    s.add_argument("--few", action="store_true", help="most switches worth nothing, a few much")
    s.add_argument("--flip", type=float, default=0.75)
    s.add_argument("--least", type=float, default=0.0)
    s.add_argument("--runs", type=int, default=24)
    s.add_argument("--jobs", type=int, default=6)
    a = ap.parse_args()
    {"run": run, "analyse": analyse, "check": check, "simulate": simulate}[a.cmd](a)


if __name__ == "__main__":
    main()
