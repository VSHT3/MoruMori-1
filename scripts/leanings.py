#!/usr/bin/env python3
"""Where the best values of the search move as the nodes grow: a factorial of leanings.

  scripts/leanings.py run --engine target/tune/release/MoruMori-1 --out data/l.jsonl --sizes 25000:12,100000:6
      [--cost-share 0.2] [--tilt 0.2] [--widths count=8,plies=2] [--out-of-play f_a] [--seats f_b=new:+0.8:0.4:SOURCE,f_c=deletion:-1.4:0.3:SOURCE] [--cpus 0-3] [--seed 1] [--pairs N]
  scripts/leanings.py costs RUN_ID|DIRECTORY ...      what a step costs, and nothing about directions
  scripts/leanings.py analyse RUN_ID|DIRECTORY ... [--bench 1276886] [--ends f_a=off]      directions, slopes, the best values for long games
  scripts/leanings.py power --sizes 25000:12,... --hours 280 [--cost-share 0.2]
  scripts/leanings.py simulate                        the fit on made-up games: does it find what was put in?

The question, the groups, the sizes, the yardsticks and the empty groups are DeepSearch's design
(27 December 2026). A group of src/params.rs (LEANINGS, tune build) can lean to less effort (+),
to more (-) or stand at today's values (0). W is the strength.

Two kinds of pairs, each opening with both colours:

- Mirrored. Every group leans, and the two sides lean opposite ways in all of them. The pair says for
  each group at once what less is worth over more, c = W(+) - W(-). What a step away from today
  costs is the same on both sides and cancels, and so does what any two groups do to
  each other. So c is the slope of the strength at today's values. At the same step its margin is half
  of that from sides drawn one by one from three levels.
- Of costs. Each group leans on one side alone, today's values on the other. They say what a
  step costs, L = W(0) - (W(+) + W(-)) / 2, without which "nothing moved" could mean that the
  steps were too small: if the best value moves by a share s of a step, c changes by 4 L s.

In mirrored pairs the effort groups lean together a little (a coin of 0.5 +/- tilt for each pair), which
costs their margins a few percent and halves that of their sum: whether the search as a whole wants
to be bolder. Switches of the engine (f_*, now 0) may ride along: on against off in every pair.

What is read, set on 27 December 2026 before the first game:

- First, long games: c as the plain mean of the sizes from 400,000 nodes on, tested over the groups of effort
  (Holm, 5%). A group stands on the wrong side of its best value if it passes with the same sign at each of
  these sizes. The best value lies c / 4 L steps away and is worth c^2 / 16 L, so a fixed half step would lose
  wherever c is below L. The set for a second match therefore moves every group to its own best, c and L
  first pulled towards what the groups have in common as far as their errors ask for it.
- Two groups that belong together (SUMS: the level of the reduction of late quiets and its growth with depth) may win
  only when both move, each alone at a loss. So in the same Holm stand two sums set before the games: both to less
  effort, and one to less and the other to more. A step's own cost cancels in them as in every c.
- What cancels too is how much better two groups go the same way than opposite ways, V(++) + V(--) - V(+-) - V(-+)
  over 4, their product. It decides how far the set may go: where two rules leave out the same moves and both
  want to act more, each at its own best is too much. The pairs of costs in which both lean on one side show it,
  but only to about +/- 3.4 Elo, more than what is looked for. So seven products named before the games (PRODUCTS)
  are read, pulled hard towards what older games let expect of them (the games keep a quarter of the weight), and all
  best values are looked for together. In made-up matches that gives the set 0.05 to 0.2 Elo where
  there are such products and costs it less than 0.1 where there are none; the products as read cost it 0.2 in both.
  A product decides nothing by itself.
- Second, the slope of c over the doublings, with a Holm of its own.
- The price in time. Games at fixed nodes do not charge a slower rule nor credit a faster one, so its price is taken
  off, and for a faster rule added. It is measured in NORMAL builds and stands in the order (--seats) with its margin and
  its source, in percent of time a node: + slower, - faster. The margin goes into that of the worth. A seat without
  a price is neither a pass nor a miss. Files from before 28 December 2026 have the table PRICE instead; the reader says which it was.
- The speed in the games stands beside it: each pair notes nodes and seconds of both sides, and what a rider or a group
  changes in the time a node is fitted like the points. It is not the price. These builds read every constant and switch as they
  run, so a rule taken out by its switch may save less here than once it is deleted, and a new one with much code of its
  own looks cheaper (by 0.2% for most single switches, 0.7% at most: EXPERIMENTS.md, "Is the factorial's
  speed column right?"). The reader warns where the two differ by more than both margins together.
- Riders: rules f_* that ride along are read at the same sizes, less their price. The order says what each of them is, and its
  line stands from then on (LINES, set on 27 December 2026 for the match of the 28th): a new rule has to be worth +1.5
  and to be above its price at each size, a deletion 0.0. Below LEAST pairs there is no verdict. In the older files a Holm (5%) over the riders alone
  decides. One that passes earns a match of its own; none goes into the set of the groups. Two are read beside groups too
  (RULE_AND_GROUP), from the pairs of costs, coarsely. A rider must not move the mean depth of the late looks: every
  group is read with each rider on for half of the sides, and that would look like a wrong place of the group. One
  does, knowingly (DECIDED_FIRST): the groups it leans on are read after it is decided, from c and their product with
  it. Without the rule c is c - v, with it c + v, where v is what the rule is worth more where the group leans to less
  effort than on average. That is known far worse than c. A group that does not pass so stays as it is.

A chain deals its pairs over the sizes in the given shares from the first pair on, so a run may be
broken off at any time. The hash grows with the nodes, 4 MB for each 25,000. All margins 95%.
"""

import argparse
import glob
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
import factorial  # noqa: E402
from gha_match import speeds_in  # noqa: E402
import spsa  # noqa: E402

# Elo per point of wins - losses of a pair, near level.
PAIR_ELO = 400 / math.log(10)
LEVEL = {"+": 1, "0": 0, "-": -1}
# The widest step in quarters where 8 would meet a constant's bounds, or the floor of the test's margin.
MOST = {"history": 6, "exchange": 6, "reverse_deep": 6, "late_quiet_deep": 5, "margin": 4, "plies": 5}
# Groups whose sum and difference are tested beside the groups.
SUMS = [("late_quiet", "late_quiet_deep")]
# Groups whose product is read, and what is expected of it before the games: Elo at a step of 4 quarters each, and how
# far off that may be. Below zero: the two had better not go the same way. From 20,237 games in which each side went
# without any of 20 parts by lot, Elo lost beyond the two single losses: count and history 35 +/- 10, null move and
# test 30 +/- 11, test and count -19 +/- 11. A part taken away is less effort for the test and more for the others,
# which turns the sign for the test. Brought to steps that cost 4 Elo by the root of the costs (7, 4.7 and 1.7), of
# which a quarter is believed: a part is worth more than its last step. The others leave out the same moves or
# nodes, but there are no games of them.
PRODUCTS = {("count", "history"): (-1.8, 1), ("null", "test"): (1.2, 1), ("count", "test"): (-0.4, 1), ("count", "futility"): (0, 1),
            ("history", "futility"): (0, 1), ("null", "reverse"): (0, 1), ("late_quiet", "late_quiet_deep"): (0, 1)}


# A rule that rides and the group it should be read with: its worth where the group leans to either side.
RULE_AND_GROUP = [("f_s7_loud_out", "history"), ("f_v_known_near", "test"), ("f_v_known_near", "plies"), ("f_v_known_near", "margin")]

# Riders that lean on a group by far more than a fifth of its step. They are decided first, and the group is then read in
# the state in which the rider ends (`analyse --ends f_v_known_near=off`, or on). Until then the group stays as it is.
DECIDED_FIRST = {"f_v_known_near": ("plies", "test", "margin")}

# How far a rider moves what a group moves, in steps of the group (4 quarters), above zero as less effort does: mean of
# 400,000 and 1,600,000 nodes, counted before the games, by looks. Every group is read with each rider on for half of the
# sides, so a sum far from zero means that its best value is read from a wrong place. At most a fifth each was allowed,
# but for f_v_known_near: the table answers in place of part of the hash move's tests, and an answer gives no plies.
# f_far_raise acts on few looks with a fifth of the nodes below them: by nodes it does 0.18 (400,000) and 0.28 (1,600,000)
# of what a step of late_quiet does.
LEANS_ON = {
    "late_quiet": {"f_same_reply": -0.06, "f_dr_cap": -0.025, "f_dr_lost": -0.085, "f_dr_new": 0.02, "f_v_graded": 0.03, "f_p4_after": 0.025},
    "late_quiet_deep": {"f_same_reply": 0.15, "f_dr_cap": -0.04, "f_dr_lost": 0.005, "f_dr_new": 0.06, "f_v_graded": -0.015, "f_pat_no_vote": 0.01,
                        "f_d3_hard_won": -0.04, "f_p4_after": -0.09, "f_far_raise": 0.055},
    "history": {"f_s7_loud_out": 0.06},
    # Asked of the searches with all rules on: every amount was balanced on late quiets.
    "late_capture": {"f_p4_after": -0.1, "f_dr_lost": -0.1, "f_same_reply": -0.1},
    # At 400,000 nodes: by nodes inside the tests, by plies given to hash moves, by the depth of the null move's tests (by
    # the nodes inside those f_y6_known_pass does 0.46 of a step).
    "test": {"f_v_known_near": 0.38},
    "plies": {"f_v_known_near": 0.83},
    "null": {"f_y6_known_pass": 0.06},
}
BESIDE = {"margin": ("f_v_known_near", "f_v_known_near answers some tests itself; of the others 37 in 100 give the hash move a ply, not 40")}

# For files whose order holds no prices, those from before 28 December 2026: what a rider costs in time, in Elo at 60+0.6, taken off before the line.
# In percent, times what a percent of speed is worth (SPEED_ELO, measured on book v4; nobody has measured it on v5). Set
# before any game of the long part: f_v_known_near by its speed on an idle machine (2.8 +/- 0.2 by instructions a node),
# the others by instructions a node at 400,000 nodes. Those not named cost less than 0.6% or save some; f_dr_rows costs
# memory besides, which only a clock shows.
PRICE = {f: percent * factorial.SPEED_ELO / 100 for f, percent in {"f_v_known_near": 2.6, "f_p4_after": 1.0, "f_same_reply": 0.9}.items()}


def pairs_of(names, pairs=tuple(PRODUCTS)):
    """The places of these pairs among the names."""
    return [tuple(names.index(f"lean_{n}") for n in two) for two in pairs if all(f"lean_{n}" in names for n in two)]


def rules_of(names):
    """The places of RULE_AND_GROUP among the names."""
    return [(names.index(f), names.index(f"lean_{n}")) for f, n in RULE_AND_GROUP if f in names and f"lean_{n}" in names]


def shared(text=None):
    """Every constant of src/params.rs that groups move: (today's value, its bounds, [(group, less, more)])."""
    text = text or (Path(__file__).resolve().parents[1] / "src" / "params.rs").read_text()
    out = {}
    for group, constants in re.findall(r'^    \("(\w+)", &\[(.*)\]\),$', text, re.M):
        for name, less, more in re.findall(r'\("(\w+)", (-?\d+), (-?\d+)\)', constants):
            now, low, high = map(int, re.search(rf"^    {name} = (-?\d+), (-?\d+), (-?\d+)", text, re.M).groups())
            out.setdefault(name, (now, low, high, []))[3].append((group, int(less), int(more)))
    return out


def asked(constant, by):
    """Where the leanings (group: quarters) put a constant before its bounds, as `leaned` in src/params.rs does."""
    now, _, _, groups = constant
    quarters = sum((less - now if by.get(g, 0) > 0 else now - more) * by.get(g, 0) for g, less, more in groups)
    return now + int(math.copysign(math.floor(abs(quarters) / 4 + 0.5), quarters))


def cuts(widths, text=None):
    """Where groups together ask a constant past its bounds, which the engine would cut without a word:
    (constant, the leanings, the value asked for, the bound). Every company is tried."""
    out = []
    for name, constant in shared(text).items():
        _, low, high, groups = constant
        for ways in itertools.product((1, 0, -1), repeat=len(groups)):
            by = {g: way * widths.get(g, 4) for (g, *_), way in zip(groups, ways)}
            value = asked(constant, by)
            if not low <= value <= high:
                out.append((name, by, value, min(max(value, low), high)))
    return out


def was_cut(row, names, widths):
    """Whether a side of this pair asked for a value past its bound."""
    key = tuple(sorted(widths.items()))
    if key not in CUT:
        CUT[key] = [by for _, by, _, _ in cuts(widths)]
    sides = [{n[5:]: LEVEL[c] * widths.get(n[5:], 4) for n, c in zip(names, side) if n.startswith("lean_")} for side in row[4:6]]
    return any(all(side.get(g, 0) == v for g, v in by.items()) for by in CUT[key] for side in sides)


CUT = {}


def told(cut):
    name, by, value, bound = cut
    return f"{name}: {' with '.join(f'{g} {v:+d}' for g, v in by.items() if v)} asks for {value}, the bound is {bound}"


def reined(widths):
    """These widths, or the widest below them at which nothing is cut: of the groups that share the constant the one with the widest step gives way."""
    widths = dict(widths)
    while found := cuts(widths):
        name = max((g for g, v in found[0][1].items() if v), key=lambda g: widths.get(g, 4))
        widths[name] = widths.get(name, 4) - 1
    return widths


def leaned_on(group, names, width):
    """Who leans on a group, and the sum, as text. A step twice as wide is moved half as far."""
    some = {f: v * 4 / width for f, v in LEANS_ON.get(group, {}).items() if f in names}
    if not some:
        return "  " + BESIDE[group][1] if group in BESIDE and BESIDE[group][0] in names else ""
    total = sum(some.values())
    # On for half of the sides: c moves by twice the cost of the step for a whole step.
    return "  riders lean on it: " + ", ".join(f"{f} {v:+.2f}" for f, v in sorted(some.items(), key=lambda x: -abs(x[1]))) \
        + f"; all {total:+.2f} of a step, which alone gives a c of about {-2 * total:+.1f} times the step's cost"


def is_effort(name):
    return name.startswith("lean_") and not name.startswith(("lean_loud_", "lean_empty_"))


def sizes_of(text):
    sizes = [(int(nodes), int(share)) for nodes, share in re.findall(r"(\d+):(\d+)", text)]
    if not sizes or ",".join(f"{nodes}:{share}" for nodes, share in sizes) != text or min(map(min, sizes)) < 1 or len(dict(sizes)) < len(sizes):
        sys.exit(f"--sizes: nodes:share,nodes:share, not {text}")
    return sizes


def draw(rng, names, cost_share, tilt, rivals=()):
    """The leanings of both sides, one letter a group. Of rivals no side has two."""
    kind, plus, minus = draw_freely(rng, names, cost_share, tilt)
    plus, minus = list(plus), list(minus)
    for some in rivals:
        two = rng.sample([None, *some], 2)
        for side, has in zip((plus, minus), two):
            for name in some:
                side[names.index(name)] = "+" if name == has else "-"
    return kind, "".join(plus), "".join(minus)


def draw_freely(rng, names, cost_share, tilt):
    if rng.random() < cost_share:
        plus, minus = [], []
        for name in names:
            way = rng.choice("+-")
            other = "0" if name.startswith("lean_") else "-+"["+-".index(way)]
            sides = (way, other) if rng.random() < 0.5 else (other, way)
            plus.append(sides[0])
            minus.append(sides[1])
        return "cost", "".join(plus), "".join(minus)
    less = 0.5 + rng.choice((-tilt, tilt))
    plus = "".join("+" if rng.random() < (less if is_effort(name) else 0.5) else "-" for name in names)
    return "mirror", plus, plus.translate(str.maketrans("+-", "-+"))


class Pairs(factorial.Pairs):
    """Pairs at several sizes, dealt so that every stretch of them holds the shares."""

    def __init__(self, args, names, book_lines, out):
        super().__init__(args, names, book_lines, out)
        self.owed = [0] * len(args.sizes)

    def options(self, letters):
        width = lambda n: self.args.widths.get(n.removeprefix("lean_"), 4)  # noqa: E731
        return {n: LEVEL[c] * width(n) if n.startswith("lean_") else int(c == "+") for n, c in zip(self.names, letters)}

    def next_point(self):
        with self.lock:
            if self.claimed >= self.args.limit or self.stop.is_set():
                return None
            k = self.claimed
            self.claimed += 1
            self.owed = [o + share for o, (_, share) in zip(self.owed, self.args.sizes)]
            at = max(range(len(self.owed)), key=self.owed.__getitem__)
            self.owed[at] -= sum(share for _, share in self.args.sizes)
        rng = random.Random(f"{self.args.seed}:{k}")
        kind, plus, minus = draw(rng, self.names, self.args.cost_share, self.args.tilt, self.args.rivals)
        return {"k": k, "opening": rng.randrange(self.book_lines) + 1, "nodes": self.args.sizes[at][0], "kind": kind,
                "letters": (plus, minus), "plus": self.options(plus), "minus": self.options(minus)}

    def apply(self, point, wins, losses, draws, odd):
        # Nodes and seconds of both sides, over both games, as in factorial.py. Empty if both games were too short to time.
        pgn = Path(f"{self.args.pgn}-{threading.current_thread().name}.pgn")
        games = [plus + minus for _, (plus, minus) in speeds_in(pgn.read_text(), "plus")]
        pgn.unlink()
        speed = [round(sum(v), 3) for v in zip(*games)]
        row = [point["k"], point["opening"], point["nodes"], point["kind"], *point["letters"], wins, losses, draws, odd, speed]
        with self.lock:
            self.out.write(json.dumps(row) + "\n")
            self.out.flush()
            self.done += 1
            for line in odd:
                print("warning: " + line, file=sys.stderr, flush=True)
            if self.done % 50 == 0:
                print(f"{self.done} pairs", flush=True)


def names_in(text):
    """The groups and the switches that are off today, as the engine built from this src/params.rs names them."""
    return re.findall(r"^    (lean_\w+) = 0, ", text, re.M) + re.findall(r"^    (f_\w+) = 0, 0, 1;", text, re.M)


def seats_of(text, riders):
    """{rule: [kind, percent, margin, source]}, or [kind] where no price is known, as the order says it. Every rule in play is named."""
    seats = {}
    for part in filter(None, text.split(",")):
        found = re.fullmatch(r"(f_\w+)=(new|deletion)(?::([+-]\d+(?:\.\d+)?):(\d+(?:\.\d+)?):([\w.-]+))?", part)
        if not found or found[1] in seats:
            sys.exit(f"--seats: each rule once, f_a=new or f_a=deletion, and :PERCENT:MARGIN:SOURCE with the sign (+0.8 slower, -1.4 faster), not {part}")
        seats[found[1]] = [found[2]] if found[3] is None else [found[2], float(found[3]), float(found[4]), found[5]]
    if set(seats) != set(riders):
        sys.exit(f"--seats: not in play {sorted(set(seats) - set(riders))}, in play and not named {sorted(set(riders) - set(seats))}")
    return seats


def told_seat(name, kind, percent=None, margin=0, source=""):
    line = f"{name}: {kind}, passes from {LINES[kind]:+.1f} on"
    if percent is None:
        return line + ", NO PRICE: the reader will not judge it"
    elo = percent * factorial.SPEED_ELO / 100
    return line + (f", {abs(percent)}% +/- {margin} {'SLOWER' if percent > 0 else 'FASTER' if percent < 0 else 'slower or faster'} by {source}:"
                   f" {abs(elo):.1f} Elo are {'taken off' if elo >= 0 else 'ADDED'}") + (" (a deletion that costs time?)" if kind == "deletion" and percent > 0 else "")


def checked(names, a, text=None):
    """What an order puts in play of an engine with these names: (names, widths, rivals, seats). Ends the program if it does not fit the
    engine. The player and `gha_spsa.py dispatch` both ask here, so no order is sent that every chain would refuse."""
    # A group may be named with lean_ or without, as in --widths.
    out_of_play = {f"lean_{n}" if f"lean_{n}" in names else n for n in a.out_of_play.split(",") if n}
    if not out_of_play <= set(names):
        sys.exit(f"--out-of-play: not of this engine: {sorted(out_of_play - set(names))}")
    names = [n for n in names if n not in out_of_play]
    widths = {k: int(v) for k, v in (part.split("=") for part in a.widths.split(",") if part)}
    if not {f"lean_{n}" for n in widths} <= set(names) or not all(1 <= w <= MOST.get(n, 8) for n, w in widths.items()):
        sys.exit(f"--widths: a group in play and its step in quarters, at most {MOST} or 8, not {a.widths}")
    if found := cuts(widths, text):
        sys.exit("--widths: the engine would cut a constant at its bound:\n" + "\n".join(map(told, found)))
    rivals = [part.split(":") for part in a.rivals.split(",") if part]
    named = [n for some in rivals for n in some]
    if not set(named) <= {n for n in names if n.startswith("f_")} or len(set(named)) < len(named) or any(len(some) < 2 for some in rivals):
        sys.exit(f"--rivals: f_a:f_b,f_c:f_d, rules in play, each once, not {a.rivals}")
    if not any(n.startswith("lean_") for n in names):
        sys.exit("no group lean_<name> in play")
    return names, widths, rivals, seats_of(a.seats, [n for n in names if n.startswith("f_")])


class Once(argparse.Action):
    """An option that may be given once: of two, argparse takes the last without a word."""

    def __call__(self, parser, space, value, option=None):
        given = vars(space).setdefault("given", [])
        if self.dest in given:
            parser.error(f"{option} is given twice")
        given.append(self.dest)
        setattr(space, self.dest, value)


def play_at(host, cpu, args, point, pgn, config, play=spsa.play):
    """spsa.play at the pair's own number of nodes, with a hash to match."""
    own = argparse.Namespace(**vars(args) | {"nodes": point["nodes"], "hash": max(1, round(point["nodes"] / 6250))})
    return play(host, cpu, own, point, pgn, config)


def run(a):
    engine = str(Path(a.engine).resolve())
    options = spsa.engine_params(engine)[0]
    names = [n for n, o in options.items() if (n.startswith("lean_") or n.startswith("f_") and list(o.values()) == [0, 0, 1])]
    names, widths, rivals, seats = checked(names, a)
    book = subprocess.check_output(["bash", str(spsa.ROOT / "scripts" / "openings.sh"), engine], text=True,
                                   env=dict(os.environ, CONC="1")).strip()
    book_lines = sum(1 for line in open(book) if line.strip())
    args = argparse.Namespace(pairs=1, limit=a.pairs, sizes=sizes_of(a.sizes), nice=a.nice, seed=a.seed, pgn=a.out, fixed={},
                              cost_share=a.cost_share, tilt=a.tilt, widths=widths, rivals=rivals)
    cpus = spsa.parse_cpus(a.cpus) or [None] * (os.cpu_count() or 1)
    host = spsa.Host("local", engine, book, cpus)
    out = open(a.out, "x")
    # The bench is the same for every commit whose rules are off, so the commit tells the engines apart.
    commit = subprocess.run(["git", "-C", str(spsa.ROOT), "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
    out.write(json.dumps(dict(leanings=1, commit=commit, names=names, seed=a.seed, sizes=args.sizes, cost_share=a.cost_share, tilt=a.tilt, widths=widths, rivals=rivals, seats=seats,
                              book=spsa.fingerprint(book), engine=spsa.fingerprint(engine))) + "\n")
    out.flush()
    print(f"{len(names)} groups, sizes {a.sizes}, {len(cpus)} workers", flush=True)
    spsa.play = play_at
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


# ----- Reading (needs numpy) -----

def read(sources, bench):
    """Pairs by nodes. Runs of other commits, groups, widths, books or benches are refused."""
    first, sizes, chains, seeds = None, {}, 0, {}
    with tempfile.TemporaryDirectory() as tmp:
        for source in sources:
            where = source
            if source.isdigit():
                where = os.path.join(tmp, source)
                subprocess.run(["gh", "run", "download", source, "--pattern", "chain-*", "--dir", where], check=True)
            for path in sorted(glob.glob(os.path.join(where, "**", "*.jsonl"), recursive=True)):
                head, *rows = map(json.loads, open(path).read().splitlines())
                if "leanings" not in head:
                    sys.exit(f"{path}: not of leanings.py")
                counted = Path(path).with_name("bench.txt")
                found = int(counted.read_text().split()[0]) if counted.exists() else None
                if bench and found != bench:
                    sys.exit(f"{path}: bench {found}, not {bench}")
                same = {k: head.get(k, []) for k in ("commit", "names", "widths", "rivals", "book", "seats")}
                if (first := first or same) != same:
                    sys.exit(f"{path}: another commit, other groups, widths, seats or book than the files before (or other rivals)")
                if head["seed"] in seeds:
                    sys.exit(f"{path}: the pairs of seed {head['seed']} are already read from {seeds[head['seed']]}")
                seeds[head["seed"]] = path
                chains += bool(rows)
                for row in rows:
                    sizes.setdefault(row[2], []).append(row)
    if not sizes:
        sys.exit("no pairs")
    print(f"{chains} chains, commit {first['commit'][:9] if first['commit'] else 'not told'}, book {first['book'][:16]}, widths {first['widths'] or 'all 4'}")
    hurt = [sum(was_cut(row, first["names"], first["widths"]) for row in rows) for rows in sizes.values()]
    print(f"pairs in which the engine cut a value at its bound: {sum(hurt)} of {sum(map(len, sizes.values()))}")
    return first["names"], dict(sorted(sizes.items())), first["widths"], first["seats"] or {}


def fit(rows, names):
    """c of every group, then L of every leaning group; the covariance from the pairs, whatever their spread."""
    import numpy as np
    plus, minus = (np.array([[LEVEL[c] for c in row[side]] for row in rows], float) for side in (4, 5))
    points = np.array([row[6] - row[7] for row in rows], float)
    leans = np.array([n.startswith("lean_") for n in names])
    x = np.column_stack([(plus - minus) / 2, (np.abs(minus) - np.abs(plus))[:, leans]]
                        + [plus[:, i] * plus[:, j] - minus[:, i] * minus[:, j] for i, j in pairs_of(names) + rules_of(names)])
    k = len(names) + leans.sum()
    y = PAIR_ELO * points
    if len(y) < 2 * x.shape[1]:
        sys.exit(f"{len(y)} pairs at {rows[0][2]} nodes are too few for {x.shape[1]} unknowns")

    def solve(x, y):
        inv = np.linalg.pinv(x.T @ x, hermitian=True)
        b = inv @ (x.T @ y)
        half = (x * (y - x @ b)[:, None]) @ inv
        return b, half.T @ half * len(y) / max(1, len(y) - x.shape[1])

    b, cov = solve(x, y)
    found = dict(b=b[:k], cov=cov[:k, :k], together=[(b[i], math.sqrt(cov[i, i])) for i in range(k, len(b))])
    # How much more time a node the first side took, as a logarithm, fitted like the points.
    timed = np.array([len(row) > 10 and len(row[10]) == 4 for row in rows])
    if timed.sum() >= 2 * x.shape[1]:
        n, s, n2, s2 = np.array([row[10] for row, has in zip(rows, timed) if has]).T
        time, time_cov = solve(x[timed], np.log(s / n * n2 / s2))
        found |= dict(time=time[:k], time_se=np.sqrt(np.diag(time_cov))[:k], timed=int(timed.sum()))
    # By the plain score of the side that leans to less, without a fit: a guard against a wrong sign.
    side = (plus - minus) / 2
    plain = (side * y[:, None]).sum(0) / (side ** 2).sum(0)
    return dict(found, plain=plain, points=points, y=y, odd=sum(bool(row[9]) for row in rows))


def holm(p):
    order, out, worst = sorted(range(len(p)), key=p.__getitem__), [0.0] * len(p), 0.0
    for rank, i in enumerate(order):
        worst = max(worst, min(1.0, p[i] * (len(p) - rank)))
        out[i] = worst
    return out


def two_sided(z):
    return math.erfc(abs(z) / math.sqrt(2))


def pooled(values, errors):
    w = [1 / e ** 2 for e in errors]
    return sum(v * u for v, u in zip(values, w)) / sum(w), 1 / math.sqrt(sum(w))


def costs(a):
    names, sizes, *_ = read(a.sources, a.bench)
    leans = [n for n in names if n.startswith("lean_")]
    fits = {n: fit(rows, names) for n, rows in sizes.items()}
    print("Cost of a step, both ways together, Elo; directions are not looked at here.\n")
    print(f"{'group':<18}" + "".join(f"{n:>17,}" for n in fits) + f"{'together':>17}")
    widths = {}
    for i, name in enumerate(leans):
        at = len(names) + i
        found = [(f["b"][at], math.sqrt(f["cov"][at, at])) for f in fits.values()]
        cost, se = pooled(*zip(*found))
        flat, dear = is_effort(name) and cost < 2, is_effort(name) and cost > 12
        print(f"{name[5:]:<18}" + "".join(f"{v:>+10.1f} +/-{1.96 * e:>3.1f}" for v, e in found) + f"{cost:>+10.1f} +/-{1.96 * se:>3.1f}"
              + ("  a wider step" if flat else "  half the step" if dear else ""))
        if flat or dear:
            widths[name[5:]] = MOST.get(name[5:], 8) if flat else 2
    fit_together = reined(widths)
    text = lambda w: ",".join(f"{k}={v}" for k, v in w.items() if v != 4) or "(none)"  # noqa: E731
    print(f"\nBy the rule (twice the step, or the widest there is, if it costs under 2 Elo; half if over 12): {text(widths)}")
    print("In company the engine would cut: " + ("; ".join(map(told, cuts(widths))) or "nothing"))
    print(f"--widths {text(fit_together)}")


def analyse(a):
    import numpy as np
    names, sizes, widths, seats = read(a.sources, a.bench)
    k = len(names)
    leans = [i for i, n in enumerate(names) if n.startswith("lean_")]
    effort = np.array([is_effort(n) for n in names])
    fits = {n: fit(rows, names) for n, rows in sizes.items()}
    for n, f in fits.items():
        y = f["y"]
        print(f"{n:>9,} nodes: {2 * len(y):>6} games, variance of a pair {f['points'].var():.3f}, first side {y.mean():+.1f} +/- "
              f"{1.96 * y.std() / math.sqrt(len(y)):.1f} (should be 0), {f['odd']} pairs with an odd ending")
    doublings = np.log2(np.array(list(fits)))
    b = np.array([f["b"][:k] for f in fits.values()])
    var = np.array([np.diag(f["cov"])[:k] for f in fits.values()])

    def slope(values, variances):
        w = 1 / variances
        x = doublings[:, None] - (w * doublings[:, None]).sum(0) / w.sum(0)
        size = (w * x ** 2).sum(0)
        return (w * x * values).sum(0) / size, 1 / np.sqrt(size)

    long_games(names, effort, fits, widths, ends_of(a.ends), seats)
    several = len(fits) > 1
    if several:
        steep, steep_se = slope(b, var)
        z = steep / steep_se
        p = np.ones(k)
        p[effort] = holm([two_sided(v) for v in z[effort]])
    else:
        z = b[0] / np.sqrt(var[0])
    print("\nLess effort over more, Elo (above zero: today's search wants to do less there)."
          + (" Slope: for a doubling of the nodes; p corrected for the number of groups." if several else ""))
    print(f"{'group':<18}" + "".join(f"{n:>17,}" for n in fits) + (f"{'slope':>16}{'z':>6}{'p':>6}" if several else "") + "   plain")
    for i in sorted(range(k), key=lambda i: -abs(z[i]) if effort[i] else 1e3 + i):
        print(f"{names[i].removeprefix('lean_'):<18}" + "".join(f"{v:>+10.1f} +/-{1.96 * math.sqrt(e):>3.1f}" for v, e in zip(b[:, i], var[:, i]))
              + (f"{steep[i]:>+9.2f} +/-{1.96 * steep_se[i]:>3.1f}{z[i]:>+6.1f}{p[i]:>6.2f}" if several else "")
              + "   " + " ".join(f"{f['plain'][i]:+.0f}" for f in fits.values()))
    total = np.array([f["b"][:k] @ effort for f in fits.values()])
    total_var = np.array([effort @ f["cov"][:k, :k] @ effort for f in fits.values()])
    text = "".join(f"{v:>+10.1f} +/-{1.96 * math.sqrt(e):>4.1f}" for v, e in zip(total, total_var))
    if several and effort.any():
        s, se = slope(total[:, None], total_var[:, None])
        text += f"   slope {s[0]:+.2f} +/- {1.96 * se[0]:.2f}, z {s[0] / se[0]:+.1f}"
    print(f"\nAll {effort.sum()} groups of effort added up:{text}")
    print("\nWhat a step costs, mean of both ways, Elo:")
    for i, at in enumerate(leans):
        print(f"{names[at][5:]:<18}" + "".join(f"{f['b'][k + i]:>+10.1f} +/-{1.96 * math.sqrt(f['cov'][k + i, k + i]):>4.1f}" for f in fits.values()))
    pick = np.array([is_effort(names[i]) for i in leans]) / max(1, effort.sum())
    print(f"{'mean of effort':<18}" + "".join(f"{pick @ f['b'][k:]:>+10.1f} +/-{1.96 * math.sqrt(pick @ f['cov'][k:, k:] @ pick):>4.1f}" for f in fits.values()))


# So much of a step's cost is taken off c before a value moves. In made-up nights in which the two sides of every hill
# fall by a fifth more or less, the set wins as much with it and is worth less than nothing less often (7 for 11%, where
# the best values lie near today's).
LOPSIDED = 0.2

# Sizes from here on speak for long games.
LONG = 400000


def shrink(x, se):
    """What the values have in common, x_i ~ N(m, T^2) with T of the greatest likelihood, taken into each."""
    import numpy as np
    if not len(x):
        return x, 0
    best = None
    for t in [0, *np.geomspace(0.1, 30, 60)]:
        w = 1 / (t * t + se * se)
        m = (w * x).sum() / w.sum()
        fits = np.log(w).sum() - (w * (x - m) ** 2).sum()
        if best is None or fits > best[0]:
            best = fits, t, m
    _, t, m = best
    return m + (x - m) * t * t / (t * t + se * se), t


def believed(worth, se, mean, off):
    """A product as read, pulled towards what was expected of it as far as its error asks."""
    return (worth / se ** 2 + mean / off ** 2) / (1 / se ** 2 + 1 / off ** 2)


def own_best(c, c_se, cost, cost_se, products=(), stay=()):
    """For every group: how far to move, in steps (above zero: less effort), what that promises in Elo, and how far it
    would go by itself. `products` (i, j, worth): the best values are looked for together with them. `stay` do not move."""
    import numpy as np
    c, spread = shrink(c, c_se)
    cost = np.maximum(shrink(cost, cost_se)[0], 1)
    # A hill that falls faster on one side reads like a direction: a fifth of the cost is not followed.
    c = np.sign(c) * np.maximum(np.abs(c) - LOPSIDED * cost, 0)
    alone = np.clip(c / (4 * cost), -1, 1)
    link = np.zeros((len(c), len(c)))
    for i, j, worth in products:
        # Two steps never lose or win more by their company than three quarters of what makes the hill a ridge.
        link[i, j] = link[j, i] = np.clip(worth, *(1.5 * math.sqrt(cost[i] * cost[j]) * np.array([-1, 1])))
    alone[list(stay)] = 0
    move = alone.copy()
    for _ in range(500):
        for i in set(range(len(c))) - set(stay):
            move[i] = np.clip((c[i] / 2 + link[i] @ move) / (2 * cost[i]), -1, 1)
    return move, c * move / 2 - cost * move ** 2 + move * (link @ move) / 2, spread, alone


def moved_values(moves, widths):
    """The constants of src/params.rs after these moves (group: steps)."""
    # A move is at most a step, and no company of steps meets a bound (`cuts`).
    text = (Path(__file__).resolve().parents[1] / "src" / "params.rs").read_text()
    by = {}
    for group, constants in re.findall(r'^    \("(\w+)", &\[(.*)\]\),$', text, re.M):
        for name, less, more in re.findall(r'\("(\w+)", (-?\d+), (-?\d+)\)', constants):
            now = int(re.search(rf"\b{name} = (-?\d+),", text)[1])
            quarters = moves.get(group, 0) * widths.get(group, 4) / 4
            by.setdefault(name, [now, 0.0])[1] += (int(less) - now) * quarters if quarters > 0 else (now - int(more)) * quarters
    return {name: (now, round(now + step)) for name, (now, step) in by.items()}


# What a rider has to be worth, less its price in time, where the order says its kind (labels of the match of 28 December 2026).
LINES = {"new": 1.5, "deletion": 0.0}
# And from how many pairs at the long sizes together it is judged at all. One run of that match is reckoned at 14,600
# (`power`, 227 hours, 400000:2,1600000:1): this is two thirds of it, where a margin of +/- 1.8 has become 2.2.
LEAST = 10000


def judged(kind, worth, by_size, pairs):
    """The word of the reader for a rider of this kind. `by_size`: its worth at each long size, less the same price."""
    if pairs < LEAST:
        return "TOO FEW PAIRS: no verdict"
    if len(by_size) < 2:
        return "not judged: one long size only"
    if worth < LINES[kind]:
        return "stays out"
    if kind == "new" and min(by_size) <= 0:
        return "stays out: not above its price at each size"
    return "PASSES"


def ends_of(text):
    """f_a=off,f_b=on as {f_a: -1, f_b: 1}."""
    out = {}
    for item in filter(None, text.split(",")):
        name, _, state = item.partition("=")
        if name not in DECIDED_FIRST or state not in ("off", "on"):
            sys.exit(f"--ends {item}: one of {', '.join(DECIDED_FIRST)}, =off or =on")
        out[name] = 1 if state == "on" else -1
    return out


def long_games(names, effort, fits, widths, ends={}, seats={}):
    import numpy as np
    k = len(names)
    at = [n for n in fits if n >= LONG]
    if not at:
        return
    riders = np.array([n.startswith("f_") for n in names])
    # The price in time: from the order, or for the older files from the table. Never both.
    long_pairs = sum(len(fits[n]["y"]) for n in at)
    unit = factorial.SPEED_ELO / 100
    price, price_se = np.zeros(k), np.zeros(k)
    for i in np.flatnonzero(riders):
        if len(seats.get(names[i], ())) > 1:
            price[i], price_se[i] = unit * seats[names[i]][1], unit * seats[names[i]][2] / 1.96
        elif not seats:
            price[i] = PRICE.get(names[i], 0)
    c = np.array([fits[n]["b"][:k] for n in at]) - price
    var = np.array([np.diag(fits[n]["cov"])[:k] for n in at])
    mean, se = c.mean(0), np.sqrt(var.sum(0) / len(at) ** 2 + price_se ** 2)
    # Rule and group: what the rule is worth more where the group leans to less effort, so c + v with it and c - v without.
    beside = [(i, j, mean[j], se[j], *(2 * x for x in pooled(*zip(*(f["together"][n] for f in fits.values())))))
              for n, (i, j) in enumerate(rules_of(names), len(pairs_of(names)))]
    after = {j: (names[i], ends.get(names[i], 0)) for i, j, *_ in beside if names[j][5:] in DECIDED_FIRST.get(names[i], ())}
    for i, j, _, _, v, e in beside:
        if j in after and after[j][1]:
            c[:, j] += after[j][1] * v
            mean[j], se[j] = mean[j] + after[j][1] * v, math.hypot(se[j], e)
    z = mean / se
    p = np.array([1 if after.get(i, (0, 1))[1] == 0 else two_sided(v) for i, v in enumerate(z)])
    # Sums set before the games: both of a pair to less effort, and one to less and the other to more.
    sums = []
    for i, j in pairs_of(names, SUMS):
        for sign in (1, -1):
            v = c[:, i] + sign * c[:, j]
            e = math.sqrt(sum(fits[n]["cov"][i, i] + fits[n]["cov"][j, j] + 2 * sign * fits[n]["cov"][i, j] for n in at)) / len(at)
            sums.append((f"{names[i][5:]} {'and' if sign > 0 else 'less,'} {names[j][5:]} {'less' if sign > 0 else 'more'}", v, e))
    family = holm([*p[effort], *(two_sided(v.mean() / e) for _, v, e in sums)])
    p[effort] = family[:effort.sum()]
    p[riders] = holm(p[riders])
    # What a step costs is taken over all sizes: it is known far worse than c.
    leans = [i for i, n in enumerate(names) if n.startswith("lean_")]
    pairs = [pooled([f["b"][k + j] for f in fits.values()], [math.sqrt(f["cov"][k + j, k + j]) for f in fits.values()]) for j in range(len(leans))]
    cost, cost_se = (dict(zip(leans, v)) for v in zip(*pairs))
    those = np.flatnonzero(effort)
    where = {i: j for j, i in enumerate(those)}
    linked = []
    for n, (i, j) in enumerate(pairs_of(names)):
        worth, e = pooled(*zip(*(f["together"][n] for f in fits.values())))
        steps = widths.get(names[i][5:], 4) * widths.get(names[j][5:], 4) / 16
        expected = [v * steps for v in PRODUCTS[names[i][5:], names[j][5:]]]
        linked.append((where[i], where[j], worth, e, *expected, believed(worth, e, *expected)))
    passed = [p[i] < 0.05 and len({v > 0 for v in c[:, i]}) == 1 for i in range(k)]
    move, gain, spread, alone = own_best(mean[those], se[those], *(np.array([d[i] for i in those]) for d in (cost, cost_se)),
                                         [(i, j, v) for i, j, *_, v in linked], [where[j] for j in after if not passed[j]])
    if seats:
        print(f"\nPrice in time: from the ORDER, measured in normal builds, at {unit:.2f} Elo a percent; its margin is in that of the worth, the sixth to which the Elo of a percent is known is not. The table PRICE is not used."
              + "".join(f"\n  {told_seat(n, *seat)}" for n, seat in seats.items()))
    elif riders.any():
        there = [f"{names[i]} {price[i]:.1f}" for i in np.flatnonzero(price)]
        print(f"\nPrice in time: from the table PRICE ({', '.join(there) or 'none of these riders is in it'}); the order of these files holds no prices."
              " A rider that is not in the table is neither charged nor credited for its speed.")
    if all("time" in fits[n] for n in at):
        time, time_se = np.mean([fits[n]["time"] for n in at], 0), np.sqrt(sum(fits[n]["time_se"] ** 2 for n in at)) / len(at)
        print(f"\nSPEED IN THESE GAMES, for information, not the price: time a node with it over without (groups: less effort over more), percent, + slower."
              "\nPairs timed: " + ", ".join(f"{fits[n]['timed']:,} of {len(fits[n]['y']):,}" for n in at) + ". Groups are not charged for theirs. These builds read every constant and switch as they run; a deletion may save less here than it will."
              f"\n{'':<18}" + "".join(f"{n:>17,}" for n in at) + f"{'mean':>17}{'price':>17}")
        for i in [*np.flatnonzero(riders), *np.flatnonzero(~riders)]:
            seat = seats.get(names[i], ())
            off = len(seat) > 1 and abs(100 * time[i] - seat[1]) > math.hypot(196 * time_se[i], seat[2])
            print(f"{names[i].removeprefix('lean_'):<18}" + "".join(f"{100 * fits[n]['time'][i]:>+9.2f} +/-{196 * fits[n]['time_se'][i]:>4.2f}" for n in at)
                  + f"{100 * time[i]:>+9.2f} +/-{196 * time_se[i]:>4.2f}" + (f"{seat[1]:>+9.2f} +/-{seat[2]:>4.2f}" if len(seat) > 1 else "")
                  + (f"  WARNING: the games say {abs(100 * time[i] - seat[1]):.1f}% {'slower' if 100 * time[i] > seat[1] else 'faster'} than the price, more than both margins:"
                     f" by their speed it would be worth {mean[i] + price[i] - 100 * unit * time[i]:+.1f}" if off else ""))
    elif seats:
        print("\nSPEED IN THESE GAMES: too few pairs noted nodes and seconds, so nothing stands beside the prices.")
    print(f"\nLONG GAMES, the plain mean of {' and '.join(f'{n:,}' for n in at)} nodes: less effort over more, and each group's own best"
          f" (in steps, above zero: less effort; 'alone': without the products)\n{'group':<18}{'c':>16}{'z':>6}{'p':>6}{'cost':>16}{'alone':>9}{'best at':>9}{'promise':>9}")
    for j in np.argsort(-np.abs(z[those])):
        i = those[j]
        rule, state = after.get(i, ("", 0))
        note = (f"  read with {rule} {'on' if state > 0 else 'off'}" + ("" if passed[i] else ": does not pass, stays as it is") if state else
                (f"  WAITS: {rule} is decided first, then --ends {rule}=off or =on" if rule else "") + leaned_on(names[i][5:], names, widths.get(names[i][5:], 4)))
        print(f"{names[i][5:]:<18}{mean[i]:>+9.1f} +/-{1.96 * se[i]:>3.1f}{z[i]:>+6.1f}{p[i]:>6.2f}{cost[i]:>+9.1f} +/-{1.96 * cost_se[i]:>3.1f}"
              f"{alone[j]:>+9.2f}{move[j]:>+9.2f}{gain[j]:>+9.2f}" + (f"  WRONG SIDE: {'less' if mean[i] > 0 else 'more'} effort is better" if passed[i] else "") + note)
    print("(WRONG SIDE says that the two sides of the step differ. A hill that falls faster on one side reads the same way though today's"
          " value is its top: only a match of the set decides.)")
    for i in np.flatnonzero(~effort & ~riders):
        print(f"{names[i].removeprefix('lean_'):<18}{mean[i]:>+9.1f} +/-{1.96 * se[i]:>3.1f}{z[i]:>+6.1f}{p[i]:>6.2f}  (p not corrected)")
    for (what, v, e), q in zip(sums, family[effort.sum():]):
        passes = q < 0.05 and len({x > 0 for x in v}) == 1
        print(f"TOGETHER, {what}: {v.mean():+.1f} +/- {1.96 * e:.1f} over the opposite, z {v.mean() / e:+.1f}, p {q:.2f}" + ("  PASSES" if passes else ""))
    if linked:
        print(f"\nPRODUCTS, how much better two groups go the same way than opposite ways, Elo at a step each, all sizes"
              f"\n{'groups':<34}{'read':>16}{'expected':>16}{'taken':>8}")
        for i, j, worth, e, was, off, v in linked:
            print(f"{names[those[i]][5:] + ' x ' + names[those[j]][5:]:<34}{worth:>+9.1f} +/-{1.96 * e:>3.1f}{was:>+9.1f} +/-{1.96 * off:>3.1f}{v:>+8.1f}")
    if riders.any():
        for i, j, was, was_se, v, e in beside:
            print(f"RULE AND GROUP: {names[i]} is worth {v:+.1f} +/- {1.96 * e:.1f} Elo more where {names[j][5:]} leans to less effort than on average, as much"
                  f" less where to more (all sizes); c of {names[j][5:]} is {was - v:+.1f} without the rule and {was + v:+.1f} with it, +/- {1.96 * math.hypot(was_se, e):.1f}")
        print(f"\nRIDERS, on over off in the company of half the others, the same sizes, less their price in time (the sizes one by one are without it); p corrected for {riders.sum()} riders"
              f"\n{'rule':<18}" + (f"{'kind':<10}" if seats else "") + f"{'worth':>16}{'z':>6}{'p':>6}{'price':>7}" + "".join(f"{n:>17,}" for n in fits))
        for i in sorted(np.flatnonzero(riders), key=lambda i: -z[i]):
            sizes = "".join(f"{f['b'][i]:>+10.1f} +/-{1.96 * math.sqrt(f['cov'][i, i]):>3.1f}" for f in fits.values())
            if seats:
                kind, *priced = seats[names[i]]
                print(f"{names[i]:<18}{kind:<10}" + (f"{mean[i]:>+9.2f} +/-{1.96 * se[i]:>3.1f}{z[i]:>+6.1f}{p[i]:>6.2f}{price[i]:>+7.1f}{sizes}  {judged(kind, mean[i], c[:, i], long_pairs)}" if priced
                                                     else f"{'?':>9}{'-':>13}{'-':>6}{'none':>7}{sizes}  NO PRICE: neither a pass nor a miss"))
                continue
            passes = p[i] < 0.05 and len({v > 0 for v in c[:, i]}) == 1
            print(f"{names[i]:<18}{mean[i]:>+9.1f} +/-{1.96 * se[i]:>3.1f}{z[i]:>+6.1f}{p[i]:>6.2f}{f'{price[i]:.1f}' if price[i] else '-':>7}{sizes}"
                  + (f"  PASSES: {'better' if mean[i] > 0 else 'worse'} with it" if passes else ""))
        if seats:
            print(f"PASSES follows the lines set by the order, on `worth`: a new rule from {LINES['new']:+.1f} on and above its price at each of the sizes, a deletion from {LINES['deletion']:+.1f} on. p decides nothing here."
                  f"\nPairs at these sizes: {long_pairs:,}; a verdict needs {LEAST:,}.")
    print(f"\nspread of the true c between the groups {spread:.1f} Elo; the set of all own bests promises {gain.sum():+.1f} Elo (tunes have kept 0.4 to 1 of theirs)")
    print("its values: " + ", ".join(f"{n} {a} -> {b}" for n, (a, b) in moved_values({names[i][5:]: m for i, m in zip(those, move)}, widths).items() if a != b))


# Plies a game, nodes a second of four games on a runner with the tune build, and the variance of a
# pair by nodes: from our matches and factorials of 24 to 27 December.
PLIES, SPEED = 133, 3.8e6


def variance(nodes):
    return 0.45 - 0.0275 * math.log2(nodes / 100000)


def power(a):
    sizes = sizes_of(a.sizes)
    hours = [2 * PLIES * nodes / SPEED / 3600 for nodes, _ in sizes]
    rounds = a.hours / sum(h * share for h, (_, share) in zip(hours, sizes))
    seen = 1 - a.cost_share + a.cost_share / 4
    errors, x = [], []
    for (nodes, share), h in zip(sizes, hours):
        pairs = rounds * share
        sd = PAIR_ELO * math.sqrt(variance(nodes))
        errors.append(sd / math.sqrt(pairs * seen))
        x.append(math.log2(nodes))
        cost = f"+/- {1.96 * sd / math.sqrt(pairs * a.cost_share):.1f}" if a.cost_share else "-"
        print(f"{nodes:>9,} nodes: {2 * pairs:>7.0f} games in {pairs * h:>5.0f} machine hours, less over more +/- {1.96 * errors[-1]:.1f}, cost of a step {cost}")
    late = [e for e, (n, _) in zip(errors, sizes) if n >= LONG]
    if late:
        joined = math.sqrt(sum(e * e for e in late)) / len(late)
        print(f"long games (plain mean from {LONG:,} nodes on): +/- {1.96 * joined:.2f}; a group passes from about {3 * joined:.1f} on")
    w = [1 / e ** 2 for e in errors]
    mean = sum(u * v for u, v in zip(w, x)) / sum(w)
    steep = 1 / math.sqrt(sum(u * (v - mean) ** 2 for u, v in zip(w, x))) if len(x) > 1 else 0
    print(f"slope +/- {1.96 * steep:.2f} a doubling, {4 * 1.96 * steep:.1f} over four of them; change between the last size and 100,000 alone "
          f"+/- {1.96 * math.hypot(errors[-1], next((e for e, (n, _) in zip(errors, sizes) if n == 100000), 0)):.1f}")


def simulate(a):
    """Known worths in, games of chance, the fit: how far off is it, and are its margins honest?"""
    import numpy as np
    paired = list(dict.fromkeys(n for two in PRODUCTS for n in two))
    names = [f"lean_{n}" for n in paired] + [f"lean_g{i}" for i in range(19 - len(paired))] + ["lean_loud_a", "lean_loud_b", "lean_empty_a", "lean_empty_b"] + [f"f_{i}" for i in range(a.riders)]
    leans = np.array([n.startswith("lean_") for n in names])
    rng, off, sums, kept, links = random.Random(a.seed), [], [], [], []
    for _ in range(a.runs):
        c = np.array([rng.gauss(0, 6) if is_effort(n) else rng.gauss(0, 5) if n.startswith("f_") else 0.0 for n in names])
        cost = np.array([rng.uniform(2, 8) if is_effort(n) else 0.0 for n in names])
        link = [(i, j, rng.gauss(*PRODUCTS[names[i][5:], names[j][5:]])) for i, j in pairs_of(names)]
        rows = []
        for k in range(a.pairs):
            kind, plus, minus = draw(rng, names, a.cost_share, a.tilt)
            worth = [sum(LEVEL[s] * v / 2 - abs(LEVEL[s]) * w for s, v, w in zip(side, c, cost)) + sum(v * LEVEL[side[i]] * LEVEL[side[j]] for i, j, v in link)
                     for side in (plus, minus)]
            chance = 1 / (1 + 10 ** ((worth[1] - worth[0]) / 400))
            results = [1 if (u := rng.random()) < chance - 0.3 else 0 if u > chance + 0.3 else None for _ in range(2)]
            rows.append([k, 1, 1, kind, plus, minus, results.count(1), results.count(0), results.count(None), []])
        f, k = fit(rows, names), len(names)
        se = np.sqrt(np.diag(f["cov"]))
        off.append(np.concatenate([(f["b"][:k] - c) / se[:k], (f["b"][k:] - cost[leans]) / se[k:]]))
        links.append([(v - true) / e for (v, e), (*_, true) in zip(f["together"], link)])
        ones = np.array([is_effort(n) for n in names])
        products = [(i, j, believed(*read, *PRODUCTS[names[i][5:], names[j][5:]])) for (i, j, _), read in zip(link, f["together"])]
        move, gain, _, alone = own_best(f["b"][:k][ones], se[:k][ones], f["b"][k:][ones[leans]], se[k:][ones[leans]], products)
        kept.append((gain.sum(), *((c[ones] * at / 2 - cost[ones] * at ** 2).sum() + sum(v * at[i] * at[j] for i, j, v in link) for at in (move, alone))))
        sums.append((ones @ (f["b"][:k] - c)) / math.sqrt(ones @ f["cov"][:k, :k] @ ones))
        last = (1.96 * se[:19].mean(), 1.96 * se[23:k].mean() if a.riders else 0, 1.96 * se[k:].mean(), 1.96 * math.sqrt(ones @ f["cov"][:k, :k] @ ones),
                1.96 * f["together"][0][1])
    off = np.array(off)
    print(f"{a.runs} runs of {a.pairs} pairs: misses in units of their error, mean {off.mean():+.3f}, spread {off.std():.3f} (0 and 1 are right); "
          f"directions {off[:, :len(names)].std():.3f}, costs {off[:, len(names):].std():.3f}, the sum {np.std(sums):.3f}, the products {np.std(links):.3f}")
    print("the set of all best values: promised %+.1f, truly worth %+.1f; without the products it would be worth %+.1f Elo" % tuple(np.mean(kept, 0)))
    print("margins: direction +/- %.2f, rider +/- %.2f, cost +/- %.1f, sum +/- %.1f, a product +/- %.1f" % last)


def options():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run", allow_abbrev=False)
    r.register("action", None, Once)
    r.add_argument("--engine", required=True, help="built with --features tune")
    r.add_argument("--out", required=True, help="new file, one line per pair")
    r.add_argument("--sizes", required=True, metavar="NODES:SHARE,...", help="nodes a move, and how many pairs of each go together")
    r.add_argument("--widths", default="", metavar="GROUP=QUARTERS,...", help="another step than 4 quarters for these groups")
    r.add_argument("--out-of-play", default="", help="groups (with lean_ or without) and switches that stay as today, by commas")
    r.add_argument("--rivals", default="", metavar="f_a:f_b,...", help="rules that answer the same question: no side has two of them")
    r.add_argument("--seats", default="", metavar="f_a=new:+0.8:0.4:SOURCE,f_b=deletion:-1.4:0.3:SOURCE,...",
                   help="what each rule in play is, and how much time a node it costs (+) or saves (-) in normal builds: percent, margin, where it was measured")
    r.add_argument("--seed", default="1")
    r.add_argument("--cpus", help="as 0-3 (default: every CPU)")
    r.add_argument("--nice", type=int, default=10)
    r.add_argument("--pairs", type=int, default=10 ** 9, help="stop after this many (default: when told to)")
    for name, what in (("costs", costs), ("analyse", analyse)):
        s = sub.add_parser(name)
        s.add_argument("sources", nargs="+", help="runs on GitHub, or directories with the files of `run`")
        s.add_argument("--bench", type=int, help="the bench every chain must have")
        s.set_defaults(do=what)
    s.add_argument("--ends", default="", metavar="f_a=off", help="how a rule of DECIDED_FIRST was decided: its groups are read so")
    w = sub.add_parser("power")
    w.add_argument("--sizes", required=True)
    w.add_argument("--hours", type=float, required=True, help="machine hours of games")
    m = sub.add_parser("simulate")
    m.add_argument("--pairs", type=int, default=6000)
    m.add_argument("--riders", type=int, default=1, help="rules that ride along")
    m.add_argument("--runs", type=int, default=20)
    m.add_argument("--seed", type=int, default=1)
    for s in (r, w, m):
        s.add_argument("--cost-share", type=float, default=0.2, help="share of the pairs that ask what a step costs")
    for s in (r, m):
        s.add_argument("--tilt", type=float, default=0.2, help="how far the groups of effort lean together in a mirrored pair")
    r.set_defaults(do=run)
    w.set_defaults(do=power)
    m.set_defaults(do=simulate)
    return ap


def main():
    a = options().parse_args()
    a.do(a)


if __name__ == "__main__":
    main()
