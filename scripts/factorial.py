#!/usr/bin/env python3
"""Many on/off switches of the search in the same games: what each is worth.

  scripts/factorial.py run --engine target/tune/release/MoruMori-1 --out data/f.jsonl [--tc 5+0.05]
      [--node-time 4000] [--flip 0.75] [--only f_k_] [--cpus 0-3] [--seed 1] [--pairs N]
  scripts/factorial.py analyse RUN_ID|FILE ... [--least 0.5]
  scripts/factorial.py simulate [--switches 45] [--pairs 27500] [--sd 3] [--mean 0] [--between 0.5] [--flip 0.75]
      [--runs 24] [--jobs 6]

A switch is an entry `f_<name> = 0, 0, 1;` in src/params.rs. In every game pair
a switch differs between the two sides with chance q (--flip), on for either
side alike, and is off for both otherwise. All other constants keep their
defaults. The workflow of the tuner plays it on many runners:
`scripts/gha_spsa.py dispatch --flip 0.75`.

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
effects is large partly by luck. The set to switch on is the one with the
largest expected gain over everything off; its range is that of the model.

Both sides of a pair are the same program at one node rate, so the games do not
charge a switch for the time it takes. The speed of each side is therefore
noted for every pair, a second regression says what each switch costs in nodes
per second over whole games, and analyse takes that off (half the speed costs
68.0 +/- 11.6 Elo at 10+0.1, so 1% costs 1).
"""

import argparse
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
# Elo per unit of log speed (EXPERIMENTS.md, half speed at 10+0.1).
SPEED_ELO = 68.0 / math.log(2)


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
        plus, minus = zip(*(rng.choice(((1, 0), (0, 1))) if rng.random() < self.args.flip else (0, 0) for _ in self.names))
        return {"k": k, "opening": rng.randrange(self.book_lines) + 1,
                "plus": dict(zip(self.names, plus)), "minus": dict(zip(self.names, minus))}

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


def run(a):
    engine = str(Path(a.engine).resolve())
    names = [n for n, o in spsa.engine_params(engine)[0].items() if n.startswith(a.only) and list(o.values()) == [0, 0, 1]]
    if not names:
        sys.exit(f"{engine}: no switches {a.only}<name> = 0, 0, 1")
    book = subprocess.check_output(["bash", str(spsa.ROOT / "scripts" / "openings.sh"), engine], text=True,
                                   env=dict(os.environ, CONC="1")).strip()
    book_lines = sum(1 for line in open(book) if line.strip())
    args = argparse.Namespace(pairs=1, limit=a.pairs, tc=a.tc, timemargin=120000 if a.node_time else 100, hash=a.hash, nodes=None, nice=a.nice,
                              seed=a.seed, flip=a.flip, pgn=a.out, fixed={"NodeTime": str(a.node_time)})
    cpus = spsa.parse_cpus(a.cpus) or [None] * (os.cpu_count() or 1)
    host = spsa.Host("local", engine, book, cpus)
    out = open(a.out, "x")
    out.write(json.dumps(dict(names=names, seed=a.seed, flip=a.flip, tc=a.tc, node_time=a.node_time, hash=a.hash,
                              book=spsa.fingerprint(book), engine=spsa.fingerprint(engine))) + "\n")
    out.flush()
    clock = f"at {a.node_time} nodes/ms" if a.node_time else "on the real clock"
    print(f"{len(names)} switches, {a.tc} {clock}, {len(cpus)} workers", flush=True)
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
    """Regressors of the pairs: one column per switch, one per two switches."""
    import numpy as np
    i, j = np.triu_indices(plus.shape[1], 1)
    s, t = plus - share, minus - share
    return s - t, s[:, i] * s[:, j] - t[:, i] * t[:, j]


def least_squares(x, y):
    """Estimates, their errors (from the pairs, whatever their variance), and the residuals."""
    import numpy as np
    inv = np.linalg.inv(x.T @ x)
    b = inv @ (x.T @ y)
    left = y - x @ b
    half = (x * left[:, None]) @ inv
    return b, np.sqrt((half ** 2).sum(0) * len(y) / (len(y) - x.shape[1])), left


class Belief:
    """What the games say of all effects: a mixture over the spreads T and U, each weighed by how
    well it foretells the results."""
    MEAN_SD = 2.0
    FADE_SD = 0.1
    SPREADS = (0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 2.5, 3, 4, 5, 7)
    BETWEEN = (0, 0.1, 0.15, 0.2, 0.3, 0.4, 0.5, 0.75, 1, 1.5, 2.5)

    def __init__(self, x, z, y, noise):
        import numpy as np
        k = x.shape[1]
        # The common part e of all g_ij is a column of its own.
        x = np.column_stack([x, z.sum(1)])
        # The g_ij are turned so that their columns do not overlap; their prior stays the same.
        size, self.turn = np.linalg.eigh(z.T @ z / noise)
        size = size.clip(0)
        cross, right_z = x.T @ z @ self.turn / noise, self.turn.T @ (z.T @ y) / noise
        gram, right_x = x.T @ x / noise, x.T @ y / noise
        self.cross, parts, logs = cross, [], []
        for between in self.BETWEEN:
            var = between ** 2 / (1 + between ** 2 * size)
            left, h = gram - cross * var @ cross.T, right_x - cross @ (var * right_z)
            for spread in self.SPREADS:
                prior = np.diag([spread ** 2] * k + [self.FADE_SD ** 2])
                prior[:k, :k] += self.MEAN_SD ** 2
                inner = np.linalg.inv(prior) + left
                cov = np.linalg.inv(inner)
                b = cov @ h
                logs.append((right_z @ (var * right_z) + h @ b - np.log1p(between ** 2 * size).sum()
                             - np.linalg.slogdet(prior @ inner)[1]) / 2)
                parts.append((spread, between, var, cov, b, var * (right_z - cross.T @ b)))
        w = np.exp(np.array(logs) - max(logs))
        w[w < 1e-3 * w.sum()] = 0
        self.parts = [(p, *part) for p, part in zip(w / w.sum(), parts) if p > 0]
        b, g = (sum(part[0] * part[i] for part in self.parts) for i in (5, 6))
        self.mean = np.concatenate([b[:k], self.turn @ g + b[k]])

    def of(self, c):
        """Mean and standard deviation of the sum of c times the effects."""
        import numpy as np
        k = len(self.cross) - 1
        cx, cz = np.append(c[:k], c[k:].sum()), self.turn.T @ c[k:]
        mean = square = 0.0
        for p, _, _, var, cov, b, g in self.parts:
            m, v = cx @ b + cz @ g, cx - self.cross @ (var * cz)
            mean += p * m
            square += p * (m ** 2 + cz ** 2 @ var + v @ cov @ v)
        return mean, math.sqrt(max(square - mean ** 2, 0))

    def spreads(self, which):
        """Mean and rough 95% range of T (0) or U (1)."""
        value = sorted((part[1 + which], part[0]) for part in self.parts)
        total, inside = 0.0, []
        for v, p in value:
            if total < 0.975 and total + p > 0.025:
                inside.append(v)
            total += p
        return sum(v * p for v, p in value), inside[0], inside[-1]


def gain_row(on, share):
    """The gain of switching `on` (0 or 1 each) on, over everything off, as a sum over all effects."""
    import numpy as np
    i, j = np.triu_indices(len(on), 1)
    return np.concatenate([on, 1.0 * on[i] * on[j] - share * (1.0 * on[i] + on[j])])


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


def judge(plus, minus, share, y, cost, seed=1):
    import numpy as np
    x, z = columns(plus, minus, share)
    b, se, left = least_squares(x, y)
    noise = left @ left / (len(y) - x.shape[1])
    belief = Belief(x, z, y, noise)
    on = best_set(belief.mean, cost, share, np.random.default_rng(seed))
    return dict(x=x, b=b, se=se, left=left, noise=noise, z=z, belief=belief, on=on)


def read(sources):
    """Rows of all chains; the switches must be the same."""
    files, setting, rows = [], None, []
    with tempfile.TemporaryDirectory() as tmp:
        for source in sources:
            if source.isdigit():
                where = os.path.join(tmp, source)
                subprocess.run(["gh", "run", "download", source, "--pattern", "chain-*", "--dir", where], check=True)
                files += sorted(Path(where).glob("chain-*/factorial.jsonl"))
            else:
                files.append(Path(source))
        for chain, path in enumerate(files):
            head, *lines = path.read_text().splitlines()
            head = json.loads(head)
            this = head["names"], head["flip"], head["node_time"] == 0
            if setting not in (None, this):
                sys.exit(f"{path}: other switches, another --flip or another clock than in {files[0]}")
            setting = this
            rows += [[chain, *json.loads(line)] for line in lines]
    return *setting, rows, len(files)


def analyse(a):
    import numpy as np
    names, flip, real, rows, chains = read(a.sources)
    k, n = len(names), len(rows)
    plus, minus = (np.array([[int(c) for c in r[side]] for r in rows]) for side in (3, 4))
    result = np.array([r[5] - r[6] for r in rows], float)
    y = PAIR_ELO * result
    cost = np.full(k, a.least)
    timed = np.array([len(r[9]) == 4 for r in rows])
    rate = np.array([math.log(r[9][0] / r[9][1] * r[9][3] / r[9][2]) for r in rows if len(r[9]) == 4])
    slower, slower_se, _ = least_squares((plus - minus)[timed].astype(float), rate)
    # The real clock has charged it in the games.
    speed = -SPEED_ELO * slower * (not real)
    share = flip / 2
    found = judge(plus, minus, share, y, cost + speed)
    b, se, belief, on = found["b"], found["se"], found["belief"], found["on"]
    counts = [int((result == v).sum()) for v in (-2, -1, 0, 1, 2)]
    print(f"{n} pairs of {chains} chains, {k} switches; pairs by wins - losses {counts}, "
          f"variance {result.var():.3f}; first side {y.mean():+.2f} +/- {1.96 * y.std() / math.sqrt(n):.2f} Elo (should be 0)")
    halves = [least_squares(found["x"][h::2], y[h::2])[0] for h in (0, 1)]
    print(f"every second pair against the others: correlation of the effects {np.corrcoef(*halves)[0, 1]:+.2f}")
    chi = (b / se) @ (b / se)
    print(f"all effects zero? chi-square {chi:.0f} with {k} degrees of freedom ({(chi - k) / math.sqrt(2 * k):+.1f} sd)")
    for which, text in ((0, "true effects spread by"), (1, "two switches together, beyond their sum, spread by")):
        print("{} {:.2f} Elo ({} to {})".format(text, *belief.spreads(which)))
    m, sd = belief.of(np.append(np.zeros(k), np.full(k * (k - 1) // 2, 2 / (k * (k - 1)))))
    print(f"any two together, on average {m:+.3f} +/- {1.96 * sd:.3f} Elo beyond their sum")

    print(f"\nWorth of each switch, Elo at the match conditions, in the company of {100 * share:.0f}% of the others.\n"
          "measured: least squares, +/- 95%. likely: after shrinking, +/- 95%; P: chance to be above zero.\n"
          "in the set: what the chosen set loses without it (or would gain with it).\n"
          f"speed: nodes per second with it, +/- {196 * slower_se.mean():.2f}%, at {SPEED_ELO / 100:.2f} Elo a percent; not yet taken off the columns before.")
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
    size = (z ** 2).sum(0)
    g = z.T @ left / size
    g_se = np.sqrt((z ** 2).T @ left ** 2) / size
    score = np.abs(g / g_se)
    first, second = np.triu_indices(k, 1)
    order = np.argsort(-score)
    p = np.array([math.erfc(v / math.sqrt(2)) for v in score[order]])
    # Benjamini and Hochberg: share of false finds among this one and all stronger ones.
    q = np.minimum.accumulate((p * len(p) / np.arange(1, len(p) + 1))[::-1])[::-1]
    print(f"\nStrongest of {len(g)} twos (what both give beyond the sum of each). Corrected: chance that chance alone\n"
          "makes any of them so strong. False: share of false finds among this one and the stronger ones.")
    print(f"{'':<50}{'measured':>16}{'likely':>8}{'corrected':>11}{'false':>7}")
    for rank, at in enumerate(order[:10]):
        print(f"{names[first[at]] + ' x ' + names[second[at]]:<50}{g[at]:>+8.2f} +/-{1.96 * g_se[at]:>4.1f}{belief.mean[k + at]:>+8.2f}"
              f"{min(1, p[rank] * len(p)):>11.2f}{q[rank]:>7.2f}")

    def show(text, chosen):
        m, sd = belief.of(gain_row(chosen, share))
        charge = speed @ chosen
        print(f"\n{text}: {chosen.sum()} switches, {m - charge:+.1f} Elo over all off, 95% {m - charge - 1.96 * sd:+.1f} to "
              f"{m - charge + 1.96 * sd:+.1f} (measured effects added up: {b @ chosen:+.1f}; speed taken off: {charge:.1f})")
        print("  " + " ".join(f"{n}=1" for n, v in zip(names, chosen) if v))
    show(f"Best set, each switch asked for {a.least} Elo", on)
    sure = np.array([t[0] - speed[i] > a.least and t[0] > 1.645 * t[1] for i, t in enumerate(table)])
    show("Only those with P > 0.95", sure)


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
    found = judge(plus, minus, share, PAIR_ELO * result, cost)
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


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("--engine", required=True, help="built with --features tune")
    r.add_argument("--out", required=True, help="new file, one line per pair")
    r.add_argument("--tc", default="5+0.05")
    r.add_argument("--node-time", type=int, default=4000, help="nodes per millisecond, both sides; 0: the real clock (one CPU a core)")
    r.add_argument("--only", default="f_", help="play the switches whose names begin like this, the others stay off")
    r.add_argument("--flip", type=float, default=0.75, help="chance that a switch differs between the sides")
    r.add_argument("--hash", type=int, default=16)
    r.add_argument("--seed", default="1", help="settings and openings")
    r.add_argument("--cpus", help="as 0-3 (default: every CPU)")
    r.add_argument("--nice", type=int, default=10)
    r.add_argument("--pairs", type=int, default=10 ** 9, help="stop after this many (default: when told to)")
    n = sub.add_parser("analyse")
    n.add_argument("sources", nargs="+", help="runs on GitHub or files of `run`")
    n.add_argument("--least", type=float, default=0.5, help="Elo a switch must be worth to be taken")
    s = sub.add_parser("simulate")
    s.add_argument("--switches", type=int, default=45)
    s.add_argument("--pairs", type=int, default=27500)
    s.add_argument("--sd", type=float, default=3)
    s.add_argument("--mean", type=float, default=0)
    s.add_argument("--between", type=float, default=0.5)
    s.add_argument("--fade", type=float, default=0, help="mean of what two give beyond their sum")
    s.add_argument("--few", action="store_true", help="most switches worth nothing, a few much")
    s.add_argument("--flip", type=float, default=0.75)
    s.add_argument("--least", type=float, default=0.5)
    s.add_argument("--runs", type=int, default=24)
    s.add_argument("--jobs", type=int, default=6)
    a = ap.parse_args()
    {"run": run, "analyse": analyse, "simulate": simulate}[a.cmd](a)


if __name__ == "__main__":
    main()
