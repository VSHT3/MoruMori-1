#!/usr/bin/env python3
"""Many on/off switches of the search in the same games: what each is worth.

  scripts/factorial.py run --engine target/tune/release/MoruMori-1 --out data/f.jsonl [--tc 5+0.05]
      [--node-time 4000 | --real-clock] [--threads 4] [--flip 0.75] [--on f_a,f_b] [--out-of-play f_c] [--cpus 0-3] [--seed 1] [--pairs N]
      [--bundle NAME:OPTION=VALUE,... ...] [--files DIR] [--bundle-flip 1]
  scripts/factorial.py fetch --files DIR NAME:OPTION=VALUE,... ...
  scripts/factorial.py analyse RUN_ID|FILE ... [--least 0] [--without f_a,f_b] [--exam FILE] [--silences f_c:f_d,f_e] [--plan next.json]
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

A switch may leave others without effect where it is on (--silences): there
those count as off, and a set takes either it or them, whichever is worth more.

A forecast made without these games (--exam, lines of name and figure) shifts
the mean: b_i ~ N(m + h x_i, T^2), x_i the figure in units of its spread, h one
number for all switches that the games choose. It has the weight it earns.

Several runs are fitted together. In those of a shorter clock or of another
company every b_i may be off by some d_i ~ N(0, D^2), D again chosen by the
games, so that they count for what they foretell of the last run at the longest
clock. All worths are given for that one. All runs must be on one book: two
are refused.

Both sides of a pair are the same program at one node rate, so the games do not
charge a switch for the time it takes. The speed of each side is therefore
noted for every pair, a second regression says what each switch costs in nodes
per second over whole games, and analyse takes that off (half the speed costs
65 +/- 11 Elo at 60+0.6 on book v4, so 1% costs 0.9; on another book nobody has
measured it, and analyse says so).

Other questions in the same games: a --bundle is any set of UCI options, a network
among them, that is dealt like a switch: in every pair to one side at random, by
draws of its own, so that rules and openings are those of the run without it. analyse
lists it with the switches, but nothing is assumed of its size and no set takes it.

  --bundle 'castle:EvalFile=https://HOST/x.nnue#SHA256,speed=0.985,bench=1234567'
  --bundle 'history:hist_mult=400,hist_max=2800'

EvalFile is a local file or a URL with the SHA-256 of the file; bench (if given) the
nodes `bench` must count with these options, or nothing is played: the proof that the
engine reads the network as it should. speed is the nodes per second with the bundle as
a share of those without (a match tells it, or `gha_match.py speed-ratio`). It charges a
slower side on the node clock: that side's NodeTime is multiplied by it. A machine that
makes v nodes a ms makes v x speed with the bundle, so v x speed x T in T ms; the engine
counts n nodes as n / (v x speed) ms and stops at the same node. What the figure misses
analyse measures and takes off, once; without speed= that is all of it, as for a switch.

OPTION=UP/DOWN leans: the side with the bundle plays the first value, the other side the
second, and today's value nobody. The pair then says what the one is worth over the other, the
slope of the strength at today's value, and what a step away from it costs is the same on both
sides and cancels:

  --bundle 'null:nmp_base=6118/4070'

The bundle called `both` is not dealt: both sides have it in every game, its speed
changes the node rate of both, and the other bundles are tried with it. The workflow
builds the engine with its network. HelperFile, the
network of every second helper thread, is given like EvalFile:

  --bundle 'both:EvalFile=https://HOST/x.nnue#SHA256,bench=1234567'
  --bundle 'helper:HelperFile=https://HOST/y.nnue#SHA256,speed=0.97,bench=1234567'

Not in the same games: two questions about one option (refused), two networks, a
network and rules or constants fitted to the output of another one (evaluation scale,
margins, corrections), and a rule of the time management on the node clock. A bundle
that differs in every pair is measured with the switches half on; what it and a switch
do to each other shows as a two (`castle x f_men`) only where one of them sometimes
does not differ: --flip 0.75, or --bundle-flip 0.8 (else both sides have it, or neither;
on GitHub `--switches "--bundle-flip 0.8"`). A two is known some four times worse than a
switch, so only large ones can be seen. Where bundles alone are dealt and all of them
differ in every pair, analyse says each one's worth and what follows by the lines set
before the games (TAKE, SCATTER): the bundles named empty_... first, leanings last.
"""

import argparse
import itertools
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
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import spsa  # noqa: E402
from gha_match import speeds_in  # noqa: E402

# Elo per point of wins - losses of a pair, near level: 400 / ln 10 = 173.7.
PAIR_ELO = 400 / math.log(10)
# Elo per unit of log speed at 60+0.6 on book v4, where a set is judged. Half the speed costs
# 114.8 at 10+0.1 on v4, times v3's fall to 60+0.6 (47.2 / 68.0) = 80 +/- 23, and 60.5 +/- 12.8
# directly, at 2M against 1M nodes a move (EXPERIMENTS.md): 65 +/- 11 together.
SPEED_ELO = 65 / math.log(2)
SPEED_BOOK = "MoruMori-v4"
# More switches than this are not taken at once.
MOST = 80
# The lines of a match of bundles alone, each on one side of every pair. Set on 27 December 2026, before the first one.
# Elo a bundle must read to go into the package, which then plays a match of its own; below 0 it is closed.
TAKE = 1.5
# Leanings are read as one vector, if they scatter more than chance does in nine matches of ten: chi-square by degrees of freedom.
SCATTER = [2.71, 4.61, 6.25, 7.78, 9.24, 10.64, 12.02, 13.36, 14.68, 15.99, 17.28, 18.55, 19.81, 21.06, 22.31, 23.54,
           24.77, 25.99, 27.20, 28.41, 29.62, 30.81, 32.01, 33.20, 34.38, 35.56, 36.74, 37.92, 39.09, 40.26, 41.42, 42.58,
           43.75, 44.90, 46.06, 47.21, 48.36, 49.51, 50.66, 51.81, 52.95, 54.09, 55.23, 56.37, 57.51, 58.64, 59.77, 60.91]
# Elo that a step away from today's value costs, as the first look of scripts/leanings.py read it on average.
STEP_COST = 0.8
# With fewer pairs than this no reading is held against its line: the errors themselves are not known well enough.
FEWEST = 500


class Pairs(spsa.Tuner):
    """spsa.py's workers, with a fresh setting for every pair and nothing that moves."""

    def __init__(self, args, names, book_lines, out):
        self.args, self.names, self.book_lines, self.out = args, names, book_lines, out
        self.lock, self.stop = threading.Lock(), threading.Event()
        self.claimed, self.done, self.procs, self.error = 0, 0, set(), None

    def deal(self, point):
        """Each bundle to one side, or with 1 - --bundle-flip to both or neither. Its draws are its own."""
        rng = random.Random(f"{self.args.seed}:{point['k']}:bundles")
        rates = [self.args.node_time] * 2
        for bundle in self.args.bundles.values():
            first = rng.randrange(2)
            has = (first, 1 - first if rng.random() < self.args.bundle_flip else first)
            for i, side in enumerate(("plus", "minus")):
                point["bits"][i] += str(has[i])
                point[side].update(bundle["play" if has[i] else "away"])
                if has[i]:
                    rates[i] *= bundle["speed"]
        if self.args.node_time:
            point["rates"] = [round(rate) for rate in rates]
            for side, rate in zip(("plus", "minus"), point["rates"]):
                point[side]["NodeTime"] = rate

    def next_point(self):
        with self.lock:
            if self.claimed >= self.args.limit or self.stop.is_set():
                return None
            k = self.claimed
            self.claimed += 1
        rng = random.Random(f"{self.args.seed}:{k}")
        plus, minus = zip(*((0, 0) if n in self.args.out else rng.choice(((1, 0), (0, 1))) if rng.random() < self.args.flip
                            else (int(n in self.args.on),) * 2 for n in self.names))
        point = {"k": k, "opening": rng.randrange(self.book_lines) + 1,
                 "plus": dict(zip(self.names, plus)), "minus": dict(zip(self.names, minus)),
                 "bits": ["".join(map(str, bits)) for bits in (plus, minus)]}
        if self.args.bundles:
            self.deal(point)
        return point

    def apply(self, point, wins, losses, draws, odd):
        # Nodes and seconds of both sides, over both games.
        pgn = Path(f"{self.args.pgn}-{threading.current_thread().name}.pgn")
        games = [plus + minus for _, (plus, minus) in speeds_in(pgn.read_text(), "plus")]
        pgn.unlink()
        speed = [round(sum(v), 3) for v in zip(*games)]
        row = [point["k"], point["opening"], *point["bits"], wins, losses, draws, odd, speed]
        if "rates" in point:
            row.append(point["rates"])
        with self.lock:
            self.out.write(json.dumps(row) + "\n")
            self.out.flush()
            self.done += 1
            for line in odd:
                print("warning: " + line, file=sys.stderr, flush=True)
            if self.done % 50 == 0:
                print(f"{self.done} pairs", flush=True)


def one_cpu_a_core(cpus):
    """The first of the CPUs of every core among `cpus` (default: all)."""
    first = {}
    for line in subprocess.check_output(["lscpu", "-p=CPU,CORE,SOCKET"], text=True).splitlines():
        if not line.startswith("#"):
            cpu, *core = map(int, line.split(","))
            if not cpus or cpu in cpus:
                first.setdefault(tuple(core), cpu)
    return list(first.values())


# The bundle of this name is not dealt: both sides have it in every game.
BOTH = "both"
# Options whose value is a file, or a URL with the SHA-256 of one.
FILES = ("EvalFile", "HelperFile")


def parse_bundle(text):
    """NAME:OPTION=VALUE,... as (name, options, speed, bench)."""
    name, _, rest = text.partition(":")
    pairs = [part.partition("=")[::2] for part in rest.split(",")]
    if not re.fullmatch(r"[a-z][a-z0-9_]*", name) or not all(re.fullmatch(r"\w+", o) and v for o, v in pairs):
        sys.exit(f"not a bundle NAME:OPTION=VALUE,...: {text}")
    options = dict(pairs)
    if len(options) < len(pairs):
        sys.exit(f"{name}: an option twice")
    try:
        speed, bench = float(options.pop("speed", 1)), int(options.pop("bench", 0))
    except ValueError:
        sys.exit(f"{name}: speed is a share such as 0.985, bench a number of nodes")
    if not 0.1 <= speed <= 10:
        sys.exit(f"{name}: speed is the share of the nodes per second without it, such as 0.985")
    return name, options, speed, bench


def local_file(value, folder):
    """Path and SHA-256 of a file given as PATH[#SHA256] or https://...#SHA256, fetched into `folder` once."""
    place, _, sha = value.partition("#")
    remote = place.startswith("https://")
    if (remote or sha) and not re.fullmatch(r"[0-9a-f]{64}", sha):
        sys.exit(f"{place}: needs #SHA-256, 64 hexadecimal digits")
    path = Path(place)
    if remote:
        folder = Path(folder)
        folder.mkdir(parents=True, exist_ok=True)
        path = folder / f"{sha[:16]}-{place.rsplit('/', 1)[1]}"
        if not path.exists():
            part = path.with_suffix(".part")
            if subprocess.run(["curl", "-fsSL", "--proto", "=https", "--retry", "3", "-o", str(part), place]).returncode:
                sys.exit(f"{place}: cannot be fetched")
            part.rename(path)
    if not path.is_file():
        sys.exit(f"{path}: no such file")
    found = spsa.fingerprint(path)
    if sha and found != sha:
        if remote:
            path.unlink()
        sys.exit(f"{place}: SHA-256 {found}, expected {sha}")
    return str(path.resolve()), found


def fetch(a):
    for text in a.bundles:
        name, options, _, _ = parse_bundle(text)
        for option in FILES:
            if option in options:
                print(name, option, *local_file(options[option], a.files))


def bench_with(engine, options):
    """The nodes of `bench` under UCI with these options set, and what the engine complained about."""
    text = "".join(f"setoption name {o} value {v}\n" for o, v in options.items())
    out = subprocess.run([engine], input=f"uci\n{text}isready\nbench\nquit\n", capture_output=True, text=True, timeout=900).stdout
    odd = [line for line in out.partition("uciok")[2].splitlines() if line.startswith("info string")]
    return spsa.bench_nodes(out), odd


def bundles_of(a, engine, names, dealt):
    """The bundles of the command line, each tried in the engine. `dealt`: the switches in play."""
    known, taken, bundles = spsa.engine_params(engine)[0], {}, {}
    plain, base = bench_with(engine, {})[0] if a.bundle else None, {}
    # What both sides have comes first: the others are tried with it.
    for text in sorted(a.bundle, key=lambda text: not text.startswith(BOTH + ":")):
        name, options, speed, bench = parse_bundle(text)
        if name in names or name in bundles:
            sys.exit(f"{name}: there is a switch or a bundle of that name already")
        if a.real_clock and speed != 1:
            sys.exit(f"{name}: the real clock charges the speed by itself, no speed= there")
        play, away, told = {}, {}, {}
        for option, value in options.items():
            if option in taken or option in dealt:
                sys.exit(f"{name}: {option} is dealt by {taken.get(option, 'the switches')} already, and one would overwrite the other")
            taken[option] = f"the bundle {name}"
            if option in ("Hash", "Threads", "NodeTime"):
                sys.exit(f"{name}: {option} belongs to the clock of both sides; a slower side is charged by speed=")
            if option in FILES:
                play[option], sha = local_file(value, a.files)
                told[option] = f"{value.partition('#')[0].rsplit('/', 1)[-1]}#{sha}"
                continue
            limits = known.get(option)
            if not limits:
                sys.exit(f"{name}: the engine has no number {option}")
            if not re.fullmatch(r"-?\d+(/-?\d+)?", value) or not all(limits["min"] <= int(v) <= limits["max"] for v in value.split("/")):
                sys.exit(f"{name}: {option} goes from {limits['min']} to {limits['max']}, not {value}")
            play[option], *other = map(int, value.split("/"))
            told[option] = value if other else play[option]
            away |= {option: v for v in other}
        if away and (name == BOTH or a.bundle_flip < 1):
            sys.exit(f"{name}: a side with one value needs a side with the other: not in {BOTH}, and no --bundle-flip")
        nodes, odd = bench_with(engine, base | play)
        if away:
            others, more = bench_with(engine, base | away)
            odd += more if others else ["no bench with the second values"]
        if odd or not nodes:
            sys.exit(f"{name}: the engine does not take it: {'; '.join(odd) or 'no bench'}")
        if bench and nodes != bench:
            sys.exit(f"{name}: bench {nodes}, expected {bench}: not the engine or the file that was meant")
        print(f"bundle {name}: bench {nodes}, without it {plain}{' (no difference)' * (nodes == plain)}; "
              f"{'the real clock' if a.real_clock else f'{speed:g} of the node rate'}", flush=True)
        bundles[name] = dict(options=told, speed=speed, bench=nodes, play=play, away=away)
        if name == BOTH:
            base, plain = play, nodes
    return bundles


def run(a):
    engine = str(Path(a.engine).resolve())
    names = [n for n, o in spsa.engine_params(engine)[0].items() if n.startswith("f_") and list(o.values()) == [0, 0, 1]]
    if not names and not a.bundle:
        sys.exit(f"{engine}: no switches f_<name> = 0, 0, 1")
    on, out_of_play = ([n for n in text.split(",") if n] for text in (a.on, a.out_of_play))
    if not set(on + out_of_play) <= set(names):
        sys.exit(f"no such switches: {sorted(set(on + out_of_play) - set(names))}")
    bundles = bundles_of(a, engine, names, set(names) - set(out_of_play))
    both = bundles.pop(BOTH, {})
    a.node_time = round(a.node_time * both.get("speed", 1))
    if a.real_clock:
        a.node_time = 0
    else:
        # The node clock counts the nodes of all threads: each is paid as if it had a core
        # to itself, as scripts/gha_match.py does it.
        a.node_time *= a.threads
    book = subprocess.check_output(["bash", str(spsa.ROOT / "scripts" / "openings.sh"), engine], text=True,
                                   env=dict(os.environ, CONC="1")).strip()
    book_lines = sum(1 for line in open(book) if line.strip())
    args = argparse.Namespace(pairs=1, limit=a.pairs, tc=a.tc, timemargin=100 if a.real_clock else 120000, hash=a.hash, nodes=None, nice=a.nice,
                              seed=a.seed, flip=a.flip, on=set(on), out=set(out_of_play), pgn=a.out,
                              fixed={"NodeTime": str(a.node_time), "Threads": str(a.threads), **both.get("play", {})},
                              bundles=bundles, bundle_flip=a.bundle_flip, node_time=a.node_time)
    if bundles and a.node_time:
        del args.fixed["NodeTime"]  # each side has its own
    cpus = spsa.parse_cpus(a.cpus)
    if a.threads > 1:
        cpus = spsa.one_game_a_group(cpus or list(range(os.cpu_count() or 1)), a.threads)
    else:
        cpus = one_cpu_a_core(cpus) if a.real_clock else cpus or [None] * (os.cpu_count() or 1)
    host = spsa.Host("local", engine, book, cpus)
    out = open(a.out, "x")
    head = dict(names=names + list(bundles), seed=a.seed, flip=a.flip, on=on, out_of_play=out_of_play, tc=a.tc, node_time=a.node_time, threads=a.threads, hash=a.hash,
                book=spsa.fingerprint(book), engine=spsa.fingerprint(engine))
    if both:
        head["both"] = {k: v for k, v in both.items() if k not in ("play", "away")}
    if bundles:
        head |= dict(bundle_flip=a.bundle_flip, bundles={name: {k: v for k, v in b.items() if k not in ("play", "away")} for name, b in bundles.items()})
    out.write(json.dumps(head) + "\n")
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

def bundles_in(heads):
    """The bundles of all chains by name. One name must mean one thing."""
    bundles = {}
    for head in heads:
        for name, bundle in head.get("bundles", {}).items():
            if bundles.setdefault(name, bundle)["options"] != bundle["options"]:
                sys.exit(f"the bundle {name} is not the same in all runs")
    return bundles


def tell_bundles(bundles, names, speed, x, rate, charged, found):
    """What each bundle is worth, what the games charged it for its speed, and how it goes with the switches."""
    import numpy as np
    first, second = np.triu_indices(len(names), 1)
    b, se, z, left = (found[key] for key in ("b", "se", "z", "left"))
    slower, slower_se, _ = least_squares(x, rate + charged)
    paid = least_squares(x, charged)[0]
    for name in (n for n in names if n in bundles):
        i = names.index(name)
        print(f"\nBundle {name}: " + (", ".join(f"{o}={v}" for o, v in bundles[name]["options"].items()) or "a speed alone"))
        print(f"  worth {b[i] - speed[i]:+.2f} +/- {1.96 * se[i]:.1f} Elo, {b[i]:+.2f} in the games and {-speed[i]:+.2f} for speed they charged too little or too much")
        print(f"  speed {100 * (math.exp(slower[i]) - 1):+.2f}% +/- {196 * slower_se[i]:.2f}, of which the games charged "
              f"{100 * (math.exp(paid[i]) - 1):+.2f}% (the table has what is left)")
        # What of these columns the single ones do not say already.
        mine = np.flatnonzero((first == i) | (second == i))
        two = z[:, mine] - found["x"] @ np.linalg.lstsq(found["x"], z[:, mine], rcond=None)[0]
        size = (two ** 2).sum(0)
        mine, two, size = mine[size > 1e-6 * len(z)], two[:, size > 1e-6 * len(z)], size[size > 1e-6 * len(z)]
        if not len(mine):
            print("  it and every switch differed in every pair: what they do to each other cannot be seen in these games")
            continue
        g = two.T @ left / size
        g_se = np.sqrt((two ** 2).T @ left ** 2) / size
        score = g / g_se
        print(f"  beside the switches: chi-square {score @ score:.0f} for {len(mine)} twos (about {len(mine)} if none matters, "
              f"{len(mine) + 1.645 * math.sqrt(2 * len(mine)):.0f} is suspicious). Strongest:")
        for at in np.argsort(-abs(score))[:3]:
            other = names[first[mine[at]] + second[mine[at]] - i]
            print(f"    {name} x {other}: {g[at]:+.2f} +/- {1.96 * g_se[at]:.1f}")


def leaning(bundle):
    """Whether its sides play two values about today's: {option: (up, down)}, or nothing."""
    two = {o: re.fullmatch(r"(-?\d+)/(-?\d+)", str(v)) for o, v in bundle["options"].items()}
    return {o: tuple(map(int, m.groups())) for o, m in two.items()} if two and all(two.values()) else {}


def with_errors(x, y):
    """The worths of the columns, and how their errors vary and go together (from the pairs, whatever their variance)."""
    import numpy as np
    n, k = x.shape
    b, _, left = least_squares(x, y)
    half = (x * left[:, None]) @ np.linalg.pinv(x.T @ x, hermitian=True)
    return b, half.T @ half * n / max(1, n - k)


def one_vector(c, errors):
    """Leanings read as one vector: chi-square of the slopes against their errors, how far the true slopes spread by the same
    figure (nothing where it is no more than its degrees of freedom), and the best values in steps from the middle."""
    import numpy as np
    inverse = np.linalg.inv(errors)
    chi = float(c @ inverse @ c)
    true = max(0.0, (chi - len(c)) / np.trace(inverse))
    likely = true * np.linalg.solve(errors + true * np.eye(len(c)), c)
    return chi, math.sqrt(true), np.clip(likely / (4 * STEP_COST), -1, 1)


def tell_lines(names, bundles, x, y, rate, timed, odd, own_line):
    """A match of bundles alone, each on exactly one side of every pair: every reading against its line. What two of them
    do to each other is the same on both sides there, so there is nothing to say of twos, nor a best set beyond the sum."""
    import numpy as np
    n, k = x.shape
    b, errors = with_errors(x, y)
    se = np.sqrt(np.diag(errors))
    few = n < FEWEST
    faster, faster_se, _ = least_squares(x[timed], rate)
    lean = [i for i, name in enumerate(names) if leaning(bundles[name])]
    empty = [i for i, name in enumerate(names) if name.startswith("empty")]
    print("Every bundle is on one side of every pair. What two of them do to each other is then the same on both sides:\n"
          "these games do not show it, and no table of twos follows.\n")
    if few:
        print(f"TOO FEW PAIRS FOR A VERDICT: {n}, and {FEWEST} are the least. The figures only show that the reader works.\n")
    strange = [names[i] for i in empty if abs(b[i]) > 3 * se[i] and not few]

    def row(i, word=""):
        print(f"  {names[i]:<24}{b[i]:>+8.2f} +/-{1.96 * se[i]:>5.2f}{100 * (math.exp(faster[i]) - 1):>+8.2f}% +/- {196 * faster_se[i]:.2f}   {word}")
    print(f"  {'':<24}{'Elo, 95%':>16}{'nodes a second':>17}")
    for i in empty:
        row(i, "empty" if few else "empty: OUTSIDE three errors" if names[i] in strange else "empty: inside three errors")
    for i in (i for i in range(k) if i not in empty and i not in lean):
        line = ("above 0 here; its other match decides too" if b[i] > 0 else "not above 0: out") if names[i] in own_line else \
            f"{TAKE:+g} or more: into the package" if b[i] >= TAKE else "below 0: closed" if b[i] < 0 else f"between 0 and {TAKE:+g}: stays off"
        row(i, "" if strange or few else line)
    if odd:
        print(f"  odd endings in {len(odd)} pairs: {'; '.join(odd[:3])}")
    if strange:
        print("\nSTOP. An empty bundle does nothing, and it stands outside three errors. Nothing is taken from these games before the reason is found.")
        return
    if not lean:
        return
    print("\nLeanings, first value against second. No single one is a find; they are one vector.")
    for i in lean:
        row(i, " ".join(f"{o}={up}/{down}" for o, (up, down) in leaning(bundles[names[i]]).items()))
    if few:
        return
    chi, true, steps = one_vector(b[lean], errors[np.ix_(lean, lean)])
    most = SCATTER[len(lean) - 1]
    print(f"  scatter: chi-square {chi:.1f} with {len(lean)} degrees of freedom; chance alone passes {most} once in ten matches")
    if chi < most:
        print("  No more than chance: CLOSED, all of them.")
        return
    print(f"  More than chance; true slopes spread by about {true:.1f} Elo. This one set plays a match of its own against none of it:")
    for i, step in zip(lean, steps):
        for o, (up, down) in leaning(bundles[names[i]]).items():
            print(f"    {o} = {round((up + down + step * (up - down)) / 2)}   ({step:+.2f} of a step from the middle)")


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
    return b, np.sqrt((half ** 2).sum(0) * len(y) / max(1, len(y) - x.shape[1])), left


class Belief:
    """What the games say of all effects: a mixture over the spreads T and U, each weighed by how
    well it foretells the results."""
    MEAN_SD = 2.0
    # Every build of the games has some 3/8 of the switches on, and none has all off: what a set
    # is worth over all off is an extrapolation that hangs on e. This much is thought possible.
    FADE_SD = 0.02
    EXAM_SD = 1.0
    # A bundle is no rule among rules: next to nothing is assumed of it, and it says nothing of T.
    BUNDLE_SD = 100.0
    DRIFTS = (0.05, 0.5, 1, 2)
    # Small rules rarely give each other more than a part of what they are worth
    # alone, and the games can hardly tell: U is thought to be about this.
    BETWEEN_SCALE = 0.3
    SPREADS = (0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 2.5, 3, 4, 5, 7)
    BETWEEN = (0, 0.1, 0.15, 0.2, 0.3, 0.4, 0.5, 0.75, 1, 1.5, 2.5)

    def __init__(self, x, z, y, earlier, exam, own=None):
        """The rows are scaled to noise 1; `earlier`, `own`: see `judge`."""
        import numpy as np
        rule = np.ones(x.shape[1]) if own is None else 1.0 - own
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
                prior[:k, :k] += np.outer(rule, rule) * self.MEAN_SD ** 2 + self.EXAM_SD ** 2 * np.outer(exam, exam) + np.diag(1 - rule) * self.BUNDLE_SD ** 2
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


def either_or(belief, cost, silent):
    """The cost with the losing side of every --silences priced out."""
    cost = cost.copy()
    worth = belief.mean[:len(cost)] - cost
    for one, others in silent:
        cost[others if worth[one] > worth[others].clip(0).sum() else one] = 1e6
    return cost


def judge(plus, minus, shares, y, earlier, cost, exam=0, most=MOST, silent=(), own=None):
    """`shares`: per pair and switch, or one number. `earlier` marks the pairs of a shorter clock
    or of another company: their b_i may be off by a d_i. Worths are those of the other pairs.
    `own`: which are bundles."""
    import numpy as np
    x, z = columns(plus, minus, shares)
    x = x.astype(float)
    share = np.broadcast_to(shares, x.shape)[~earlier][0]
    scale = np.ones(len(y))
    for part in (earlier, ~earlier):
        if part.any():
            _, _, left = least_squares(x[part], y[part])
            scale[part] = math.sqrt(left @ left / (part.sum() - x.shape[1]))
    x, z, y = x / scale[:, None], z / np.float32(scale[:, None]), y / scale
    b, se, left = least_squares(x, y)
    belief = Belief(x, z, y, earlier, np.broadcast_to(np.float64(exam), len(b)), own)
    cost = either_or(belief, cost, silent)
    on = worth_taking(belief.mean[:len(cost)] - cost, most)
    return dict(x=x, y=y, share=share, b=b, se=se, left=left, z=z, belief=belief, on=on, cost=cost)


def whole_line(line):
    try:
        json.loads(line)
    except ValueError:
        return False
    return True


def read(sources):
    """Rows of all chains. A run may know switches that an earlier one did not have yet: those were off."""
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
    # A chain that was cut off may have left nothing, or half a line at the end.
    for i, text in enumerate(texts):
        if text and not whole_line(text[-1]):
            print(f"note: chain {files[i].parent.name}/{files[i].name} of {wheres[i]} ends in the middle of a line, which is left out")
            text.pop()
        if not text:
            print(f"note: chain {files[i].parent.name}/{files[i].name} of {wheres[i]} is empty and left out")
    files, wheres, texts = map(list, zip(*(t for t in zip(files, wheres, texts) if t[2]))) if any(texts) else sys.exit("no chain has anything to read")
    heads = [json.loads(text[0]) for text in texts]
    # Each chain deals by a seed of its own. The same one twice would count its games twice and make every margin too small.
    seeds = {}
    for head, path, where in zip(heads, files, wheres):
        if head["seed"] in seeds:
            sys.exit(f"{path.parent.name}/{path.name} of {where} has the seed of {seeds[head['seed']]}: the same chain twice?")
        seeds[head["seed"]] = f"{path.parent.name}/{path.name} of {where}"
    books = {}
    for head, where in zip(heads, wheres):
        books.setdefault(head["book"], where)
    book = spsa.one_book(books)
    names = list(dict.fromkeys(n for head in heads for n in head["names"]))
    bundles = bundles_in(heads)
    if len({head["node_time"] == 0 for head in heads}) > 1:
        sys.exit("runs on the node clock and on the real clock do not go together")
    if len({head.get("threads", 1) for head in heads}) > 1:
        sys.exit("runs with different numbers of threads do not go together")
    if len({json.dumps(head.get("both", {}).get("options"), sort_keys=True) for head in heads}) > 1:
        print("note: both sides had other options (a network?) in some of these runs than in the others")
    for chain, (head, text) in enumerate(zip(heads, texts)):
        place = {n: i for i, n in enumerate(head["names"])}
        q = head["flip"]
        # A bundle is on for one side or, in runs that do not know it, for neither: half of the company in both.
        company = tuple(0.5 if n in bundles else 0 if n in head["out_of_play"] or n not in place else q / 2 + (1 - q) * (n in head["on"]) for n in names)
        for line in text[1:]:
            k, opening, plus, minus, *rest = json.loads(line)
            plus, minus = ("".join(bits[place[n]] if n in place else "0" for n in names) for bits in (plus, minus))
            # Behind the five fields of every run: the NodeTime of each side, where bundles were dealt.
            charged = math.log(rest[5][0] / rest[5][1]) if len(rest) > 5 else 0.0
            rows.append([chain, k, opening, plus, minus, *rest[:5], float(head["tc"].split("+")[0]), company, charged])
    return names, heads[0]["node_time"] == 0, rows, len(files), book, bundles


def analyse(a):
    import numpy as np
    names, real, rows, chains, book, bundles = read(a.sources)
    plus, minus = (np.array([[int(c) for c in r[side]] for r in rows]) for side in (3, 4))
    shares = np.array([r[11] for r in rows], float)
    silent = []
    for one, others in (text.split(":") for text in a.silences):
        i, js = names.index(one), [names.index(n) for n in others.split(",")]
        for table in (plus, minus, shares):
            table[:, js] = table[:, js] * (1 - table[:, [i]])
        silent.append((one, others.split(",")))
    # A switch that was out of play in every pair has nothing to tell.
    played = (plus != minus).any(0)
    names, plus, minus = [n for n, p in zip(names, played) if p], plus[:, played], minus[:, played]
    silent = [(names.index(one), [names.index(n) for n in others]) for one, others in silent]
    k, n = len(names), len(rows)
    result = np.array([r[5] - r[6] for r in rows], float)
    y = PAIR_ELO * result
    # The sets are of rules. Whether to take a bundle is a question of its own.
    own = np.isin(names, list(bundles))
    cost = np.where(np.isin(names, a.without.split(",")) | own, 1e6, a.least)
    timed = np.array([len(r[9]) == 4 for r in rows])
    rate = np.array([math.log(r[9][0] / r[9][1] * r[9][3] / r[9][2]) for r in rows if len(r[9]) == 4])
    # What a NodeTime of its own has charged in the games is not taken off again.
    charged = np.array([r[12] for r in rows])[timed]
    rate = rate - charged
    slower, slower_se, _ = least_squares((plus - minus)[timed].astype(float), rate)
    # The real clock has charged it in the games.
    speed = -SPEED_ELO * slower * (not real)
    clock = np.array([r[10] for r in rows])
    shares = shares[:, played]
    if k and own.all() and (plus != minus).all() and len(set(clock)) == 1:
        print(f"{n} pairs of {chains} chains at {clock[0]:g} s, {'the real clock' if real else 'the node clock'}; book {book}; pairs by wins - losses "
              f"{[int((result == v).sum()) for v in (-2, -1, 0, 1, 2)]}; first side {y.mean():+.2f} +/- {1.96 * y.std() / math.sqrt(n):.2f} Elo (should be 0)")
        if not real:
            print("What a bundle costs in speed is not taken off here, beyond the speed= it was given.")
        for name in set(a.own_line.split(",")) - set(names) - {""}:
            print(f"NOTE: --own-line {name}: no bundle of that name was dealt. Misspelt?")
        tell_lines(names, bundles, (plus - minus).astype(float), y, rate, timed, [str(line) for r in rows for line in r[8]], a.own_line.split(","))
        return
    # Worths are those at the longest clock, in the company of its last run.
    earlier = (clock < clock.max()) | (shares != shares[clock == clock.max()][-1]).any(1)
    exam = np.zeros(k)
    if a.exam:
        said = dict(line.split()[:2] for line in open(a.exam) if line.startswith("f_"))
        known = np.array([n in said for n in names])
        exam[known] = [float(said[n]) for n, there in zip(names, known) if there]
        exam[known] = (exam[known] - exam[known].mean()) / exam[known].std()
    found = judge(plus, minus, shares, y, earlier, cost + speed, exam, silent=silent, own=own)
    asked = found["cost"] - speed
    share = found["share"]
    b, se, belief, on = found["b"], found["se"], found["belief"], found["on"]
    print("; ".join(f"{(clock == c).sum()} pairs at {c:g} s" for c in sorted(set(clock))) + f"; book {book}")
    counts = [int((result == v).sum()) for v in (-2, -1, 0, 1, 2)]
    print(f"{n} pairs of {chains} chains, {k} switches; pairs by wins - losses {counts}, "
          f"variance {result.var():.3f}; first side {y.mean():+.2f} +/- {1.96 * y.std() / math.sqrt(n):.2f} Elo (should be 0)")
    halves = [least_squares(found["x"][h::2], found["y"][h::2])[0] for h in (0, 1)]
    print(f"every second pair against the others: correlation of the effects {np.corrcoef(*(half[~own] for half in halves))[0, 1]:+.2f}")
    if a.exam:
        for text, part in (("all", known), ("those it rates above its mean", known & (exam > 0)), ("below", known & (exam < 0))):
            slope, slope_se, _ = least_squares(np.column_stack([np.ones(part.sum()), exam[part]]) / se[part, None], b[part] / se[part])
            print(f"exam against games, {text} ({part.sum()}): correlation {np.corrcoef(exam[part], b[part])[0, 1]:+.2f}, "
                  f"{slope[1]:+.2f} +/- {1.96 * slope_se[1]:.2f} Elo for one spread of the exam")
    score = (b / se)[~own]
    chi, free = score @ score, len(score)
    print(f"all effects zero? chi-square {chi:.0f} with {free} degrees of freedom ({(chi - free) / math.sqrt(2 * free):+.1f} sd)" if free else "no rule in play")
    texts = ["true effects spread by", "two switches together, beyond their sum, spread by", "effects in the earlier runs differ by"]
    for which, text in enumerate(texts[:3 if earlier.any() else 2]):
        print("{} {:.2f} Elo ({} to {})".format(text, *belief.spreads(which)))
    m, sd = belief.of(np.append(np.zeros(k), np.full(k * (k - 1) // 2, 2 / (k * (k - 1)))))
    print(f"any two together, on average {m:+.3f} +/- {1.96 * sd:.3f} Elo beyond their sum")

    print(f"\nWorth of each switch, Elo at the match conditions, in the company of {share.sum():.0f} of {k}.\n"
          "measured: least squares, +/- 95%. likely: after shrinking, +/- 95%; P: chance to be above zero.\n"
          "in the set: what the chosen set loses without it (or would gain with it).\n"
          f"speed: nodes per second with it, +/- {196 * slower_se.mean():.2f}%, at {SPEED_ELO / 100:.2f} Elo a percent; not yet taken off the columns before.")
    if book != SPEED_BOOK and not real:
        print(f"That price was measured on {SPEED_BOOK}; on {book} nobody has measured it.")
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
    tell_bundles(bundles, names, speed, (plus - minus)[timed].astype(float), rate, charged, found)
    size, left = np.float64((z ** 2).sum(0)), np.float32(left)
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
    show(f"Best set, each switch asked for more than {a.least} Elo", on)
    sure = np.array([t[0] - speed[i] > asked[i] and t[0] > 1.645 * t[1] for i, t in enumerate(table)])
    show("Only those with P > 0.95", sure)
    if a.plan:
        # For a second run: around this set, without the switches that are worth nothing with a
        # chance of 7 in 10. They would not make the others less exact, but keep worse company.
        lost = [names[i] for i, (m, sd, _) in enumerate(table)
                if not own[i] and not on[i] and (asked[i] > a.least + 1 or m - speed[i] + 0.5 * sd < 0)]
        gain, sd = belief.of(gain_row(on, share))
        Path(a.plan).write_text(json.dumps(dict(on=[n for n, v in zip(names, on) if v], out_of_play=lost, pairs=n,
                                                gain=gain - speed @ on, sd=sd), indent=1))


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


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("--engine", required=True, help="built with --features tune")
    r.add_argument("--out", required=True, help="new file, one line per pair")
    r.add_argument("--tc", default="5+0.05")
    r.add_argument("--node-time", type=int, default=4000, help="nodes per millisecond and thread, both sides")
    r.add_argument("--real-clock", action="store_true", help="the wall clock instead, one game a core: for rules of the time management")
    r.add_argument("--threads", type=int, default=1, help="of each engine, for rules of the helper threads")
    r.add_argument("--flip", type=float, default=0.75, help="chance that a switch differs between the sides")
    r.add_argument("--on", default="", help="switches that are on where they do not differ, by commas")
    r.add_argument("--out-of-play", default="", help="switches that stay off")
    r.add_argument("--bundle", action="append", default=[], metavar="NAME:OPTION=VALUE,...", help="options dealt together as one more switch (see above)")
    r.add_argument("--bundle-flip", type=float, default=1.0, help="chance that a bundle differs between the sides; else both have it or neither")
    r.add_argument("--files", default="data/bundles", help="folder for the files of bundles given by URL")
    r.add_argument("--hash", type=int, default=16)
    r.add_argument("--seed", default="1", help="settings and openings")
    r.add_argument("--cpus", help="as 0-3 (default: every CPU)")
    r.add_argument("--nice", type=int, default=10)
    r.add_argument("--pairs", type=int, default=10 ** 9, help="stop after this many (default: when told to)")
    f = sub.add_parser("fetch", help="get the files of bundles and check their SHA-256")
    f.add_argument("bundles", nargs="+", metavar="NAME:OPTION=VALUE,...")
    f.add_argument("--files", default="data/bundles")
    n = sub.add_parser("analyse")
    n.add_argument("sources", nargs="+", help="runs on GitHub or files of `run`")
    n.add_argument("--least", type=float, default=0.0, help="Elo a switch must be worth to be taken")
    n.add_argument("--own-line", default="", help="bundles, by commas, that only have to read above 0 here because another match judges them too")
    n.add_argument("--without", default="", help="switches not to take, by commas")
    n.add_argument("--silences", action="append", default=[], metavar="ONE:OTHERS", help="where ONE is on, the OTHERS do nothing")
    n.add_argument("--exam", help="a forecast for the switches: lines of name and figure, larger is better")
    n.add_argument("--plan", help="write what a second run needs: the set, and the switches to leave out of play")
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
    {"run": run, "fetch": fetch, "analyse": analyse, "simulate": simulate}[a.cmd](a)


if __name__ == "__main__":
    main()
