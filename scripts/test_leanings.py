#!/usr/bin/env python3
"""No step of the leanings is cut by the engine: python3 scripts/test_leanings.py [ENGINE built with --features tune]

`count` and `count_deep` share lmp_mul. At eight quarters each they ask for -4 and for 312 where the bounds are 40 and
250, and the engine cuts without a word: `run` and `gha_spsa.py dispatch` have to refuse, the reader has to count it.
With ENGINE, leanings that share constants search the same tree as the constants `asked` works out.
And a group that a rider leans on is read right in the state in which the rider ends. And a rule pays or gets the price
of the order, the speed in the games stands beside it, and no rule without a price or from too few pairs is judged. And
`gha_spsa.py dispatch` refuses what the player would refuse. Needs numpy.
"""
import argparse
import contextlib
import io
import json
import math
import random
import subprocess
import sys
import tempfile
import threading
from pathlib import Path

import numpy as np

import leanings as L

wide = {"count": 8, "count_deep": 8}
found = [(name, by, value, bound) for name, by, value, bound in L.cuts(wide) if name == "lmp_mul"]
assert found == [("lmp_mul", {"count": 8, "count_deep": 8}, -4, 40), ("lmp_mul", {"count": -8, "count_deep": -8}, 312, 250)], found
assert L.cuts({}) == [], "steps of four quarters are cut"
assert L.cuts(L.reined(dict.fromkeys(wide, 8))) == []
assert L.cuts(L.reined({name: L.MOST.get(name, 8) for name in {g for *_, groups in L.shared().values() for g, *_ in groups}})) == []

names = ["lean_count", "lean_count_deep", "f_one"]
row = lambda plus, minus: [0, 1, 400000, "mirror", plus, minus, 1, 0, 1, []]  # noqa: E731
assert [L.was_cut(row(*sides), names, wide) for sides in (("+++", "---"), ("+-+", "-+-"), ("+0+", "00-"), ("0-+", "--+"))] == [True, False, False, True]
assert not L.was_cut(row("+++", "---"), names, {})
# Opposite ways are cut at cfut_base, the same way at cfut_mult, each alone nowhere.
three, some = ["lean_futility_deep", "lean_captures"], {"futility_deep": 8, "captures": 8}
assert [L.was_cut(row(*sides), three, some) for sides in (("+-", "00"), ("++", "00"), ("+0", "0+"))] == [True, True, False]

# This tree as a commit, changes and all: dispatch asks the commit it is to send.
here = Path(__file__).resolve().parent
now = subprocess.check_output(["git", "-C", here, "stash", "create"], text=True).strip() or "HEAD"
for script, line in (("leanings.py", ["run", "--engine", *sys.argv[1:2], "--out", "/dev/null", "--sizes", "1000:1", "--widths", "count=8,count_deep=8"]),
                     ("gha_spsa.py", ["dispatch", "--dry-run", "--ref", now, "--name", "none", "--flip", "lean", "--tc", "1000:1", "--switches", "--widths count=8,count_deep=8"])):
    if script == "leanings.py" and len(sys.argv) < 2:
        continue
    r = subprocess.run([sys.executable, str(L.Path(L.__file__).with_name(script)), *line], capture_output=True, text=True)
    assert r.returncode and "lmp_mul: count +8 with count_deep +8 asks for -4, the bound is 40" in r.stderr, (script, r.stdout, r.stderr)

# A night without chance: today's value of `plies` is its best, a step costs 3 Elo, and f_v_known_near does 0.8 of a step
# of it. On average that reads as -4.8. Without the rule nothing is wrong (0), with it a whole -9.6.
names = ["lean_plies", "lean_test", "lean_margin", "lean_count", "f_v_known_near", "f_one"]
effort = [L.is_effort(n) for n in names]


def night(cost=3, lean=0.8, to_less=(0, 0, 0, 6, 5, 0), pairs=4000):
    rng = random.Random(1)

    def worth(side):
        at = [L.LEVEL[c] for c in side]
        moved = [at[0] + lean * (at[4] > 0), *at[1:4]]
        return sum(v * x / 2 for v, x in zip(to_less, at)) - cost * sum(x * x for x in moved)

    fits = {}
    for size in (400000, 1600000):
        rows = []
        for k in range(pairs):
            _, plus, minus = L.draw(rng, names, 0.2, 0.2)
            score = 1 / (1 + 10 ** ((worth(minus) - worth(plus)) / 400))
            rows.append([k, 1, size, "", plus, minus, 2 * score, 2 - 2 * score, 0, []])
        fits[size] = L.fit(rows, names)
    return fits


fits = night()
for ends, c, says in (("", -4.8, "WAITS: f_v_known_near"), ("f_v_known_near=off", 0, "read with f_v_known_near off: does not pass"),
                      ("f_v_known_near=on", -9.6, "WRONG SIDE: more effort is better  read with f_v_known_near on")):
    told = io.StringIO()
    with contextlib.redirect_stdout(told):
        L.long_games(names, np.array(effort), fits, {}, L.ends_of(ends))
    line = {w[0]: (float(w[1]), x) for x in told.getvalue().splitlines() if len(w := x.split()) > 2 and w[0] in ("plies", "count") and w[2][:3] == "+/-"}
    assert abs(line["plies"][0] - c) < 0.15 and says in line["plies"][1], (ends, line)
    assert abs(line["count"][0] - 6) < 0.15 and "WRONG SIDE: less" in line["count"][1], (ends, line)
    # Only what passes may move: at -9.6 and 3 Elo a step `plies` goes to more effort, else it stays.
    assert ("se_second" in told.getvalue().split("its values: ")[1]) == (ends == "f_v_known_near=on"), told.getvalue()

# The price in time, without chance again. Of each rule: worths at 400,000 and 1,600,000 nodes, percent of time a node that
# the games shall show, what the order says of it, the worth to be read, and the reader's word.
PERCENT = L.factorial.SPEED_ELO / 100
table = {
    "f_slow": ((3, 3), 2, ["new", 2, 0.4, "count"], 3 - 2 * PERCENT, "stays out"),
    "f_quick": ((0.8, 0.8), -1, ["new", -1, 0.4, "count"], 0.8 + PERCENT, "PASSES"),
    "f_bend": ((4.5, 0.5), 1, ["new", 1, 0.4, "count"], 2.5 - PERCENT, "stays out: not above its price at each size"),
    "f_no_late": ((-0.7, -0.7), -0.2, ["deletion", -1.5, 0.4, "clock"], -0.7 + 1.5 * PERCENT, "PASSES"),
    "f_no_dear": ((-0.4, -0.4), 0, ["deletion", 0, 0.4, "count"], -0.4, "stays out"),
    "f_no_slow": ((0.5, 0.5), 1, ["deletion", 1, 0.4, "count"], 0.5 - PERCENT, "stays out"),
    "f_no_price": ((5, 5), -3, ["deletion"], None, "NO PRICE: neither a pass nor a miss"),
}
names = ["lean_empty_one", *table]


def priced_night(seats, timed=True, pairs=5000):
    rng = random.Random(2)
    fits = {}
    for at, size in enumerate((400000, 1600000)):
        rows = []
        for k in range(pairs):
            _, plus, minus = L.draw(rng, names, 0.2, 0.2)
            sides = [(L.LEVEL[p] - L.LEVEL[m]) / 2 for p, m in zip(plus[1:], minus[1:])]
            score = 1 / (1 + 10 ** (-sum(s * row[0][at] for s, row in zip(sides, table.values())) / 400))
            # The second side does a million nodes a second; now and then a pair is too short to be timed.
            speed = [] if k % 50 == 7 else [60e6, 60 * math.exp(sum(s * row[1] for s, row in zip(sides, table.values())) / 100), 60e6, 60]
            rows.append([k, 1, size, "", plus, minus, 2 * score, 2 - 2 * score, 0, []] + ([speed] if timed else []))
        fits[size] = L.fit(rows, names)
    told = io.StringIO()
    with contextlib.redirect_stdout(told):
        L.long_games(names, np.array([L.is_effort(n) for n in names]), fits, {}, {}, seats)
    return told.getvalue()


def lines(text):
    return {line.split()[0]: line for line in text.splitlines() if line.split() and line.split()[0] in [*table, "empty_one"]}


text = priced_night({f: row[2] for f, row in table.items()})
assert "from the ORDER" in text and "from the table" not in text and "4,900 of 5,000, 4,900 of 5,000" in text and "Pairs at these sizes: 10,000" in text, text
speed, worth = lines(text.split("SPEED IN THESE GAMES")[1].split("LONG GAMES")[0]), lines(text.split("RIDERS")[1])
assert abs(float(speed["empty_one"].split()[1])) < 0.01, speed
for f, (values, time, seat, read, word) in table.items():
    assert abs(float(speed[f].split()[1]) - time) < 0.01, speed[f]
    # The price is that of the order, whatever the games say; where they differ, and only there, the reader warns.
    assert ("WARNING: the games say 1.3% slower" in speed[f]) == (f == "f_no_late") and ("WARNING" in speed[f]) == (f == "f_no_late"), speed[f]
    assert worth[f].endswith("  " + word) and worth[f].split()[1] == seat[0], worth[f]
    if read is None:
        assert worth[f].split()[2] == "?" and "PASSES" not in worth[f], worth[f]
    else:
        # No chance in the games, so the margin is that of the price alone.
        assert abs(float(worth[f].split()[2]) - read) < 0.01 and f"+/-{0.4 * PERCENT:.1f}" in worth[f], worth[f]
# One pair short of the number the plan names there is no verdict at all; the numbers stand there still.
text = priced_night({f: row[2] for f, row in table.items()}, pairs=L.LEAST // 2 - 1)
for f, line in lines(text.split("RIDERS")[1]).items():
    assert line.endswith("NO PRICE: neither a pass nor a miss" if table[f][3] is None else "TOO FEW PAIRS: no verdict"), line
assert "too few pairs noted" in priced_night({f: row[2] for f, row in table.items()}, timed=False)
# Files from before: the table, and the reader says so; Holm's word.
text = priced_night({}, timed=False)
assert "from the table PRICE (none of these riders is in it)" in text and "ORDER" not in text and "SPEED" not in text and "deletion" not in text, text

# The order: every rule in play once, a sign that cannot be left out, and the sign said in words.
assert L.seats_of("f_a=new:+0.8:0.4:count,f_b=deletion", ["f_a", "f_b"]) == {"f_a": ["new", 0.8, 0.4, "count"], "f_b": ["deletion"]} and L.seats_of("", []) == {}
assert "1.4% +/- 0.3 FASTER by clock: 1.3 Elo are ADDED" in L.told_seat("f_b", "deletion", -1.4, 0.3, "clock") and "0.8 Elo are taken off" in L.told_seat("f_a", "new", 0.8, 0.4, "count")
for wrong in ("", "f_a=new", "f_a=new,f_a=new,f_b=new", "f_a=new,f_b=new,f_c=new", "f_a=old,f_b=new", "f_a=new:0.8:0.4:count,f_b=new", "f_a=new:+0.8,f_b=new", "f_a=new:+0.8:0.4,f_b=new"):
    try:
        L.seats_of(wrong, ["f_a", "f_b"])
    except SystemExit:
        continue
    raise AssertionError(f"accepted: --seats {wrong}")

# What fastchess writes becomes nodes and seconds of both sides, the first side first, whoever is White.
moves = " ".join(f"{i // 2 + 1}. e4 {{+0.10/9 {1.0 if i % 2 else 0.5}s, n=500000, nps=1000000}}" for i in range(24))
white, black = ('[Event "x"]\n[White "%s"]\n[Black "%s"]\n\n' % who + moves + " 1/2-1/2\n\n" for who in (("plus", "minus"), ("minus", "plus")))
with tempfile.TemporaryDirectory() as where:
    out = io.StringIO()
    pairs = L.Pairs(argparse.Namespace(sizes=[(1000, 1)], pgn=f"{where}/p"), [], 1, out)
    L.Path(f"{where}/p-{threading.current_thread().name}.pgn").write_text(white + black)
    pairs.apply(dict(k=0, opening=1, nodes=1000, kind="mirror", letters=("+", "-")), 1, 1, 0, [])
    assert json.loads(out.getvalue())[10] == [18e6, 18, 18e6, 18], out.getvalue()
    L.Path(f"{where}/p-{threading.current_thread().name}.pgn").write_text(white)
    pairs.apply(dict(k=0, opening=1, nodes=1000, kind="mirror", letters=("+", "-")), 1, 1, 0, [])
    assert json.loads(out.getvalue().splitlines()[1])[10] == [6e6, 6, 12e6, 12], out.getvalue()

# An order that a chain would refuse is not sent. Checked against the commit it names, with the player's own eyes.
rules = L.names_in(subprocess.check_output(["git", "-C", here, "show", f"{now}:src/params.rs"], text=True))
groups, switches = ([n for n in rules if n.startswith(start)] for start in ("lean_", "f_"))
seat = f"--seats {switches[0]}=new:+0.8:0.4:count"
rest = ",".join(switches[1:])


def refused(orders, ref=now):
    done = subprocess.run([sys.executable, here / "gha_spsa.py", "dispatch", "--name", "t", "--ref", ref, "--flip", "lean", "--tc", "400000:2,1600000:1",
                           "--dry-run", "--switches", orders], capture_output=True, text=True)
    assert ("nothing is sent: gh workflow run" in done.stdout) == (done.returncode == 0), done
    return done.stderr if done.returncode else ""


bare = ",".join(g.removeprefix("lean_") for g in groups if g != "lean_empty_one")
for form in (bare, ",".join(g for g in groups if g != "lean_empty_one")):
    assert refused(f"--out-of-play {form},{rest} {seat}") == "", form
    order = L.options().parse_args(["run", "--engine", "-", "--out", "-", "--sizes", "1:1", "--out-of-play", f"{form},{rest}", *seat.split()])
    assert L.checked(rules, order)[0] == ["lean_empty_one", switches[0]], form
for orders, why in ((f"--out-of-play cuont,{rest} {seat}", "not of this engine: ['cuont']"), (f"--out-of-play f_none,{rest} {seat}", "not of this engine: ['f_none']"),
                    (f"--out-of-play {bare},empty_one,{rest} {seat}", "no group"), (f"--out-of-play {rest}", "in play and not named"),
                    (f"--out-of-play {rest} {seat} --seats {switches[0]}=new", "--seats is given twice"),
                    (f"--out-of-play {rest} {seat} --widths plies=2 --widths plies=3", "--widths is given twice"),
                    (f"--out-of-play {rest} {seat} --out-of-play count", "--out-of-play is given twice"),
                    (f"--out-of-play {rest} {seat} --width plies=2", "unrecognized"), (f"--out-of-play {bare},{rest} {seat} --widths plies=2", "--widths: a group in play"),
                    (f"--out-of-play {rest} {seat} --rivals {switches[0]}:{switches[1]}", "--rivals")):
    assert why in refused(orders), (orders, refused(orders))

# Nor one whose chains would play with another leanings.py, or whose commit is not here.
first = subprocess.check_output(["git", "-C", here, "log", "--format=%H", "--diff-filter=A", "--", "scripts/leanings.py"], text=True).split()
if first:  # not in a shallow clone
    assert "not the one here" in refused("", first[-1]), refused("", first[-1])
assert "fetch it first" in refused("", "0" * 40)

if len(sys.argv) > 1:
    # What dispatch reads in the source is what the player hears from the engine built from it.
    said = [n for n, o in L.spsa.engine_params(sys.argv[1])[0].items() if n.startswith("lean_") or n.startswith("f_") and list(o.values()) == [0, 0, 1]]
    assert sorted(said) == sorted(L.names_in((here.parent / "src" / "params.rs").read_text())), said

    def nodes(options):
        text = "".join(f"setoption name {k} value {v}\n" for k, v in options.items()) + "position startpos moves e2e4 e7e5 g1f3 b8c6\ngo depth 11\n"
        p = subprocess.Popen([sys.argv[1]], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        p.stdin.write(text)
        p.stdin.flush()
        last = 0
        for line in p.stdout:
            words = line.split()
            last = int(words[words.index("nodes") + 1]) if "nodes" in words else last
            if words[:1] == ["bestmove"]:
                break
        p.stdin.write("quit\n")
        p.stdin.flush()
        p.wait()
        return last

    for by in ({"count": 5, "count_deep": 5}, {"count": -5, "count_deep": 3}, {"null": 6, "null_deep": -6}, {"reverse": -4, "reverse_deep": -4},
               {"late_quiet": -7, "late_quiet_deep": 5}, {"futility": 4, "futility_deep": -5, "captures": 4}):
        plain = {name: L.asked(c, by) for name, c in L.shared().items() if any(g in by for g, *_ in c[3])}
        lean = nodes({f"lean_{g}": v for g, v in by.items()})
        assert lean == nodes(plain) != nodes({}), (by, plain, lean)
print("no step is cut, a cut one is refused and counted, and a group beside a rider that leans on it is read right with it off and on;\nthe price of the order is charged and credited, the speed in the games warns, no price or too few pairs mean no verdict;\nand an order that a chain would refuse is not sent")
