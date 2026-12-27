#!/usr/bin/env python3
"""scripts/gha_gauntlet.py combine on made-up results: whose games its margins count.

  python3 tests/gauntlet.py
"""

import contextlib
import importlib.util
import io
import json
import math
import random
import re
import subprocess
import types
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("gha_gauntlet", ROOT / "scripts" / "gha_gauntlet.py")
gauntlet = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gauntlet)
OLD = ("2df8532a68b4e9e45ad184195a8d3a5f83a05b67", "-")  # 0.2.7, on whose result the anchor stands


def result(openings):
    """An opponent's part of a shard, from the points of each opening's two games."""
    w, d = sum(int(p) for p in openings.values()), sum(p % 1 == 0.5 for p in openings.values())
    return {"w": w, "l": 2 * len(openings) - w - d, "d": d, "time_losses": 0, "opp_time_losses": 0,
            "terminations": {"normal": 2 * len(openings)}, "openings": openings}


def shard(which, results, ctrl=OLD, run=1, **more):
    build = {"ref": "x", "sha": "c" * 40, "net": "-", "bench": 1}
    return {"name": "made up", "run_id": run, "shard": 0, "shards": 1, "set": which, "tc": "60+0.6", "overhead": 100, "games": 2,
            "seed": str(run), "opening_start": 1, "book": "v1", "book_sha256": "b", "cpu": "none", "nproc": 4, "concurrency": 3, "threads": 1,
            "cand": build, "ctrl": build | {"sha": ctrl[0], "net": ctrl[1]} if ctrl else None, "engines": {}, "results": results} | more


def combine(*shards):
    """What combine prints for these shards, one run each."""
    def download(cmd, **_):
        run, to = int(cmd[3]), Path(cmd[cmd.index("--dir") + 1]) / "shard-0"
        to.mkdir(parents=True)
        (to / "summary.json").write_text(json.dumps(next(s for s in shards if s["run_id"] == run)))
    before, gauntlet.subprocess = gauntlet.subprocess, types.SimpleNamespace(run=download, CalledProcessError=subprocess.CalledProcessError)
    out = io.StringIO()
    try:
        with contextlib.redirect_stdout(out):
            gauntlet.combine(types.SimpleNamespace(run_ids=[s["run_id"] for s in shards]))
    finally:
        gauntlet.subprocess = before
    return out.getvalue()


def margin(text, scale):
    return re.search(rf"cand - ctrl on the {scale} scale: \S+ \+/- (\d+) \((.*)\)", text).groups()


def game_pair(rng, score):
    """Points of two games against an opponent from whom `score` is expected, half of them drawn."""
    return sum(0.5 if (x := rng.random()) < 0.5 else float(x < 0.5 + (score - 0.25)) for _ in range(2))


def check_paired():
    """Opponents that are not on the 40/15 list move the margin on the Blitz scale only."""
    peers, rng = gauntlet.SETS["peers"], random.Random(1)
    unlisted = [name for name in peers if not gauntlet.ENGINES[name][1]]
    assert len(unlisted) == 2
    seen = {}
    for loud in (False, True):
        rng.seed(1)
        results = {b: {name: result({f"fen {i}": game_pair(rng, 0.5) for i in range(60)}) for name in peers} for b in ("cand", "ctrl")}
        for name in unlisted:
            for b, turn in (("cand", 0), ("ctrl", 1)):
                results[b][name] = result({f"fen {i}": 2.0 * (i % 2 == turn) if loud else 1.0 for i in range(60)})
        text = combine(shard("peers", results))
        seen[loud] = margin(text, "Blitz"), margin(text, "40/15")
    assert seen[False][1] == seen[True][1], f"two opponents without a 40/15 rating moved its margin: {seen}"
    assert int(seen[True][0][0]) > int(seen[False][0][0]) + 5, seen
    # Both builds alike in every game: the margin by opening is zero, not absent.
    same = {name: result({f"fen {i}": float(i % 3) for i in range(60)}) for name in peers}
    assert margin(combine(shard("peers", {"cand": same, "ctrl": same})), "Blitz") == ("0", "by opening")


def check_coverage():
    """95% margins hold the true difference in about 95 of 100 made-up gauntlets, far from parity too."""
    rng, held, tries = random.Random(2), 0, 400
    names = {name: gauntlet.ENGINES[name][1] for name in gauntlet.SETS["peers"] if gauntlet.ENGINES[name][1]}
    for _ in range(tries):
        results, ratings = {}, {}
        for build, rating in (("cand", 3760), ("ctrl", 3700)):
            results[build] = {name: result({i: game_pair(rng, gauntlet.expected(rating - r)) for i in range(40)}) for name, r in names.items()}
            rows = [(name, 0, r, *(results[build][name][k] for k in "wld")) for name, r in names.items()]
            ratings[build] = gauntlet.estimate(rows, 2)[0]
        m = gauntlet.paired_margin([shard("peers", results)], names, ratings)
        held += abs(ratings["cand"] - ratings["ctrl"] - 60) <= m
    assert 0.92 <= held / tries <= 0.98, held / tries


def check_sweeps():
    """Games that all went one way are luck too, and an opponent that disagrees."""
    four = gauntlet.SETS["a"]
    row = lambda name, w, l, d: (name, *gauntlet.ENGINES[name][:2], w, l, d)
    opposite = [row(four[0], 9, 0, 0), row(four[1], 0, 9, 0)]
    assert gauntlet.estimate(opposite, 1)[1] > 100, "nine wins here and nine losses there are no exact rating"
    split = [row(name, 5, 5, 10) for name in four[:3]]
    swept = split + [row(four[3], 20, 0, 0)]
    assert gauntlet.spread(swept, 1)[2] > gauntlet.spread(split, 1)[2] + 300, "the swept opponent says nothing"
    # The rating at which 20 wins of 20 are as likely as not.
    assert math.isclose(gauntlet.expected(gauntlet.spread(swept, 1)[2] - gauntlet.ENGINES[four[3]][0]) ** 20, 0.5)


def check_anchor():
    """0.2.7's result anchors a comparison with 0.2.7 and with nothing else."""
    rng = random.Random(3)
    results = {b: {name: result({f"fen {i}": game_pair(rng, 0.5) for i in range(40)}) for name in gauntlet.SETS["a"]} for b in ("cand", "ctrl")}
    assert "anchored: 3654" in combine(shard("a", results))
    for other in (("d" * 40, "-"), (OLD[0], "https://x/y.nnue")):
        assert "anchored" not in combine(shard("a", results, other)), "another control hangs from 0.2.7's rating"


if __name__ == "__main__":
    for check in (check_paired, check_coverage, check_sweeps, check_anchor):
        check()
        print(check.__name__, "well")
