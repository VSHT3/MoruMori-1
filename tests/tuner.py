#!/usr/bin/env python3
"""scripts/gha_spsa.py on made-up chains: which are averaged.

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


if __name__ == "__main__":
    for check in [f for name, f in list(globals().items()) if name.startswith("check_")]:
        check()
        print(f"{check.__name__}: ok")
