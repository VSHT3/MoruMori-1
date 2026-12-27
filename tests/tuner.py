#!/usr/bin/env python3
"""scripts/spsa.py and scripts/gha_spsa.py without an engine: which draws a tune plays, and which chains are averaged.

  python3 tests/tuner.py
"""

import contextlib
import io
import json
import re
import subprocess
import sys
import tempfile
import types
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import gha_spsa  # noqa: E402
import spsa  # noqa: E402

BOOK = spsa.fingerprint(ROOT / "books" / "MoruMori-v4.epd")


def tuner(folder, games=40, pairs=2):
    """A tune of one constant that keeps its state in this folder, as main() starts it or goes on with it."""
    path = Path(folder) / "spsa.json"
    if path.exists():
        state = json.loads(path.read_text())
    else:
        x = dict(start=50, theta=50.0, min=0, max=100, c_end=3.0, c=4.0, a=1.0, drift=0.0, var=0.0)
        state = dict(settings={}, n_pairs=games // 2, book_lines=100, params={"x": x}, pairs=0, games=0, wins=0, losses=0,
                     draws=0, points=0, pair_sq=0, odd=0)
    args = types.SimpleNamespace(pairs=pairs, seed=1, print_every=10 ** 9, fixed={}, nodes=None, tc="1+1", timemargin=1, hash=1, nice=0)
    return spsa.Tuner(args, state, path, ["x"])


def finish(t, point):
    """The games of a point, all drawn; the number of games that were asked for."""
    host = types.SimpleNamespace(engine="e", book="b", command=lambda cpu, nice, argv: argv)
    argv = spsa.play(host, None, t.args, point, None, "c")
    games = 2 * int(argv[argv.index("-rounds") + 1])
    with contextlib.redirect_stdout(io.StringIO()):
        t.apply(point, 0, 0, games, [])
    return games


def check_interrupted_tune():
    """Every draw is played once, also when the workers were cut off out of turn."""
    with tempfile.TemporaryDirectory() as folder:
        played = []
        for keep in ([1, 3, 0], [2], []):  # which of four points under way come back before the interruption
            t = tuner(folder)
            points = [t.next_point() for _ in range(4)]
            for i in keep:
                finish(t, points[i])
                played.append(points[i]["k"])
        t = tuner(folder)
        while point := t.next_point():
            finish(t, point)
            played.append(point["k"])
        assert sorted(played) == list(range(0, 20, 2)), played
        assert t.state["pairs"] == 20 and t.state["open"] == [], t.state


def check_state_from_before():
    """A state without the list of open points goes on where its count of pairs says."""
    with tempfile.TemporaryDirectory() as folder:
        t = tuner(folder)
        finish(t, t.next_point())
        old = json.loads(t.path.read_text())
        t.path.write_text(json.dumps({k: v for k, v in old.items() if k not in ("claimed", "open")}))
        assert tuner(folder).next_point()["k"] == 2


def check_number_of_games():
    """The last point is as long as the games that are left."""
    for games, pairs, want in ((40, 2, 40), (6, 2, 6), (10, 2, 10), (290, 2, 290), (10, 3, 10)):
        with tempfile.TemporaryDirectory() as folder:
            t, total = tuner(folder, games, pairs), 0
            while point := t.next_point():
                total += finish(t, point)
            assert (total, t.state["games"], t.state["pairs"]) == (want, want, want // 2), (games, pairs, total)


def chain(seed, move=2.0, start=10, games=1000, rate=1500, **more):
    settings = dict(engine=f"e{seed}", net=None, book=BOOK, nodes=None, tc="10+0.1", fixed={"NodeTime": str(rate)}, hash=32,
                    seed=seed, names=["x"], starts={"x": start}, steps={"x": 1.0}, games=1000, pairs=2, r_end=0.04) | more
    x = dict(start=start, theta=start + move * settings["steps"]["x"], min=0, max=100, c_end=settings["steps"]["x"])
    return dict(settings=settings, params={"x": x}, pairs=games // 2, games=games, wins=0, losses=0, draws=games)


def combine(*chains):
    """What combine prints for these chains, or why it refuses."""
    def download(cmd, **_):
        for i, c in enumerate(chains):
            to = Path(cmd[cmd.index("--dir") + 1]) / f"chain-{i}"
            to.mkdir(parents=True)
            (to / "spsa.json").write_text(json.dumps(c))
            (to / "bench.txt").write_text("1 nodes 1 nps")
    before, gha_spsa.subprocess = gha_spsa.subprocess, types.SimpleNamespace(run=download)
    out = io.StringIO()
    try:
        with contextlib.redirect_stdout(out):
            gha_spsa.combine(types.SimpleNamespace(run_ids=[1], write=False))
    except SystemExit as e:
        return f"refused: {e}"
    finally:
        gha_spsa.subprocess = before
    return out.getvalue()


def check_one_tune():
    """Chains of one tune are averaged in any order, on runners of any speed; others are not."""
    a, b = chain(1, 1.8), chain(2, 2.2, rate=1900)
    assert "x=12" in combine(a, b) and re.sub("0 in .*", "", combine(a, b)) == re.sub("0 in .*", "", combine(b, a))
    for what, other in (("starts", chain(2, start=30)), ("steps", chain(2, steps={"x": 2.0})), ("games", chain(2) | {"settings": chain(2)["settings"] | {"games": 500}}),
                        ("r_end", chain(2, r_end=0.08)), ("tc", chain(2, tc="20+0.2")), ("hash", chain(2, hash=64)),
                        ("options", chain(2, fixed={"NodeTime": "1500", "f_x": "1"})), ("options", chain(2, fixed={}))):
        for chains in ((a, other), (other, a)):
            assert combine(*chains) == f"refused: not averaged, these chains are of different tunes: other {what}", (what, combine(*chains))
    assert "one seed" in combine(a, a)
    assert "WARNING" not in combine(a, b, chain(3, games=600))
    assert "WARNING: 1 chains broke off early, after 40 games" in combine(a, b, chain(3, games=40))


def check_options_with_a_flag():
    """Threads through --option would play several threads at the rate and with the constants of one."""
    for option in ("Threads=4", "NodeTime=9", "Hash=1"):
        r = subprocess.run([sys.executable, ROOT / "scripts" / "spsa.py", "--engine", "/nowhere", "--state", "/nowhere", "--option", option],
                           capture_output=True, text=True)
        assert r.returncode == 2 and f"--option {option.split('=')[0]}: set here" in r.stderr, r.stderr


if __name__ == "__main__":
    for check in [f for name, f in list(globals().items()) if name.startswith("check_")]:
        check()
        print(f"{check.__name__}: ok")
