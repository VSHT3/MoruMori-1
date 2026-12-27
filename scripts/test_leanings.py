#!/usr/bin/env python3
"""No step of the leanings is cut by the engine: python3 scripts/test_leanings.py [ENGINE built with --features tune]

`count` and `count_deep` share lmp_mul. At eight quarters each they ask for -4 and for 312 where the bounds are 40 and
250, and the engine cuts without a word: `run` and `gha_spsa.py dispatch` have to refuse, the reader has to count it.
With ENGINE, leanings that share constants search the same tree as the constants `asked` works out.
And a group that a rider leans on is read right in the state in which the rider ends. Needs numpy.
"""
import contextlib
import io
import random
import subprocess
import sys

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

for script, line in (("leanings.py", ["run", "--engine", *sys.argv[1:2], "--out", "/dev/null", "--sizes", "1000:1", "--widths", "count=8,count_deep=8"]),
                     ("gha_spsa.py", ["dispatch", "--name", "none", "--flip", "lean", "--switches", "--widths count=8,count_deep=8"])):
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

if len(sys.argv) > 1:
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
print("no step is cut, a cut one is refused and counted, and a group beside a rider that leans on it is read right with it off and on")
