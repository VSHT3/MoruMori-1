#!/usr/bin/env python3
"""scripts/gha_match.py on made-up matches: what it adds up, and what it says about the sum.

  python3 tests/match.py
"""

import contextlib
import importlib.util
import io
import json
import math
import random
import tempfile
import types
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("gha_match", ROOT / "scripts" / "gha_match.py")
match = importlib.util.module_from_spec(spec)
spec.loader.exec_module(match)
scratch = tempfile.TemporaryDirectory()
EVEN = [5, 65, 260, 116, 5]  # LLR 2.55 of [0, 10]: not decided, but twice the same would be


def log(ptnml, end="normal", lone=0):
    """What fastchess writes for these pairs, new with White in the first game of each, and for `lone` first
    games without a second. The last pair's second game ends as `end` says."""
    pairs = [points for points, n in enumerate(ptnml) for _ in range(n)]
    lines = []
    for k, points in enumerate(pairs):
        first = min(points, 2)
        for no, white, won in ((2 * k + 1, "new", first), (2 * k + 2, "base", 2 - (points - first))):
            why = end if k == len(pairs) - 1 and white == "base" else "normal"
            other = "base" if white == "new" else "new"
            lines.append(f"Finished game {no} ({white} vs {other}): {('0-1', '1/2-1/2', '1-0')[won]} {{{why}}}")
    lines += [f"Finished game {2 * (len(pairs) + k) + 1} (new vs base): 1-0 {{normal}}" for k in range(lone)]
    return "\n".join(lines) + "\n"


def shard(run, ptnml, no=0, of=1, start=1, seed=None, cut=False, text=None, **more):
    """One shard's files; cut: it did not come to its end, so it has no summary."""
    side = {"ref": "x", "net": "-", "bench": 1, "nps": 1000000, "node_time": 1000}
    setup = {"name": "made up", "run_id": run, "shard": no, "shards": of, "pairs_requested": sum(ptnml), "opening_start": start,
             "seed": str(seed or run), "tc": "10+0.1", "hash": 64, "threads": 1, "clock": "node", "rate": "games",
             "variant": "standard", "book": "MoruMori-v4", "book_sha256": "b", "new": side | {"sha": "n" * 40},
             "base": side | {"sha": "o" * 40}, "cpu": "none", "nproc": 4, "concurrency": 4} | more
    files = {"setup.json": json.dumps(setup), "fastchess.log": text or log(ptnml)}
    if not cut:
        w, l, d, _ = match.tally([write(files["fastchess.log"])])[1:]
        files["summary.json"] = json.dumps(setup | {"games": w + l + d, "wins": w, "losses": l, "draws": d, "ptnml": ptnml,
                                                    "time_losses": {"new": 0, "base": 0}, "speed_played": None, "seconds": {}})
    return no, files


def write(text):
    """Something that open() reads: tally takes paths."""
    path = Path(scratch.name) / "log"
    path.write_text(text)
    return path


def combine(*runs, elo0=0, elo1=10):
    """What combine prints for runs (id, planned shards x pairs, conclusion, shards), or its last word if it refuses."""
    runs = {str(run): (plan, end, shards) for run, plan, end, shards in runs}

    def gh(*args, **_):
        plan, end, _ = runs[args[2]]
        return json.dumps({"displayTitle": f"match made-up: n vs o 10+0.1 {plan}", "conclusion": end})

    def download(cmd, **_):
        for no, files in runs[cmd[3]][2]:
            to = Path(cmd[cmd.index("--dir") + 1]) / f"shard-{no}"
            to.mkdir(parents=True)
            for name, text in files.items():
                (to / name).write_text(text)

    before = match.gh, match.subprocess
    match.gh, match.subprocess = gh, types.SimpleNamespace(run=download)
    out = io.StringIO()
    try:
        with contextlib.redirect_stdout(out):
            match.combine(types.SimpleNamespace(run_ids=list(runs), elo0=elo0, elo1=elo1))
    except SystemExit as e:
        return f"{out.getvalue()}refused: {e}"
    finally:
        match.gh, match.subprocess = before
    return out.getvalue()


def check_same_openings():
    """A match played twice with one seed is one match, not two."""
    one = (1, "1x451", "success", [shard(1, EVEN, seed=7)])
    assert "LLR: 2.55" in combine(one) and "continue" in combine(one)
    again = combine(one, (2, "1x451", "success", [shard(2, EVEN, seed=7)]))
    assert "refused: not added up, the same openings" in again and "accept" not in again, again
    # Half of the lines are the same, or only some of a shard that was cut off.
    assert "1 to 451 in run 1 shard 0 and 451 to 901 in run 2 shard 0" in combine(one, (2, "1x451", "success", [shard(2, EVEN, seed=7, start=451)]))
    assert "refused" in combine(one, (2, "1x451", "cancelled", [shard(2, EVEN, seed=7, start=400, cut=True)]))
    # Another seed, another part of the shuffled book, or the shards of one run are fine.
    for more in (shard(2, EVEN), shard(2, EVEN, seed=7, start=452)):
        assert "LLR: 5.10" in combine(one, (2, "1x451", "success", [more]))
    assert "902 pairs" in combine((1, "2x451", "success", [shard(1, EVEN, k, 2, 451 * k + 1) for k in (0, 1)]))


def check_networks():
    """A network is the bytes of its file, whatever its address, and a build is known by its bench too."""
    def played(run, start=1, bench=1, **net):
        text = dict(shard(run, EVEN, start=start)[1])
        for name in ("setup.json", "summary.json"):
            s = json.loads(text[name])
            s["new"] |= {"bench": bench, **net}
            s["base"] |= {"net_sha256": "0" * 64} if "net_sha256" in net else {}
            text[name] = json.dumps(s)
        return run, "1x451", "success", [(0, text)]

    here, there = "https://x/a.nnue", "https://y/b.nnue"
    a, b = "a" * 64, "b" * 64
    assert "networks of run 2" in combine(played(1, net=here, net_sha256=a), played(2, net=here, net_sha256=b))
    assert "LLR: 5.10" in combine(played(1, net=here, net_sha256=a), played(2, net=there, net_sha256=a))
    # A shard from before the digests were kept has only the address.
    assert "LLR: 5.10" in combine(played(1, net=here), played(2, net=here, net_sha256=b))
    assert "networks of run 2" in combine(played(1, net=here), played(2, net=there, net_sha256=a))
    assert "benches of run 2" in combine(played(1), played(2, bench=2))


def check_missing_pieces():
    """A run that failed in part says so before anything else; one that was stopped says it as before."""
    part = [shard(1, [1, 14, 60, 23, 2], k, 5, 100 * k + 1) for k in range(4)]
    text = combine((1, "5x100", "failure", part))
    assert text.startswith("INCOMPLETE: 400 of 500 pairs. run 1 (failure) lacks 100, in shard 4."), text
    part.append(shard(1, [0, 5, 20, 5, 0], 4, 5, 401, cut=True, pairs_requested=100))
    assert combine((1, "5x100", "failure", part)).startswith("INCOMPLETE: 430 of 500 pairs. run 1 (failure) lacks 70, in shard 4.")
    assert combine((1, "5x100", "", part[:3])).startswith("INCOMPLETE: 300 of 500 pairs. run 1 (still playing) lacks 200, in shards 3, 4.")
    for text in (combine((1, "5x100", "cancelled", part)), combine((1, "4x100", "success", part[:4]))):
        assert text.startswith("made up: new x") and "INCOMPLETE" not in text, text


def check_broken_games():
    """Games lost by a crash stand in the first line, with the result without them, and stop no match."""
    one = [1, 1, 200, 197, 1]
    text = combine((1, "1x400", "success", [shard(1, one, text=log(one, end="new disconnects"))]))
    assert text.startswith("WARNING: 1 games ended by a crash, a stall or an illegal move and count as lost games; without their pairs "
                           "[1, 1, 200, 197, 0], LLR "), text
    # 100 crashes of the baseline make a level match a won one: the test must not end on them.
    crashes = "".join(f"Finished game {g} ({a} vs {b}): {r} {{{why}}}\n" for k in range(500, 600) for g, a, b, r, why in (
        (2 * k + 1, "new", "base", "1/2-1/2", "normal"), (2 * k + 2, "base", "new", "0-1", "base disconnects")))
    for text, stops in ((log([5, 65, 260, 165, 5]), True), (log([5, 95, 300, 95, 5]) + crashes, False), (log([5, 95, 300, 95, 5]), False)):
        assert stopped(text) == stops, text[-200:]


def stopped(text):
    """Whether watch cancels a match with this log, seen at its first look."""
    said, looks = [], iter(("in_progress", "completed"))

    def gh(*args, **_):
        if args[:2] == ("run", "view"):
            return json.dumps({"status": "completed" if ("run", "cancel", "1") in said else next(looks), "displayTitle": "match m: n vs o 10+0.1 1x2000"})
        if args[0] == "api":
            return "look-1-shard-0"
        if args[:2] == ("run", "download"):
            to = Path(args[args.index("--dir") + 1])
            to.mkdir(parents=True)
            (to / "fastchess.log").write_text(text)
        said.append(args)
        return ""

    before = match.gh, match.combine, match.time
    match.gh, match.combine, match.time = gh, lambda a: None, types.SimpleNamespace(sleep=lambda s: None)
    try:
        with contextlib.redirect_stdout(io.StringIO()):
            match.watch(types.SimpleNamespace(run_id=1, elo0=0, elo1=10, every=0, dry_run=False))
    finally:
        match.gh, match.combine, match.time = before
    return ("run", "cancel", "1") in said


def check_few_pairs():
    """A test that has seen too little gives no verdict, and none at all without a pair."""
    few = [1, 1, 100, 95, 1]
    assert match.decided(few, 0, 10) == 0
    text = combine((1, "1x198", "success", [shard(1, few)]))
    assert "normalized: H1 (accept), but it counts from 400 pairs on" in text, text
    assert "but" not in combine((1, "1x451", "success", [shard(1, EVEN)]))
    text = combine((1, "1x5", "cancelled", [shard(1, [0] * 5, cut=True, text=log([0] * 5, lone=3), pairs_requested=5)]))
    assert "Wins: 3" in text and text.endswith("refused: no pair of games is complete yet"), text


def check_margin_of_a_stopped_match():
    """The margin of a match that a test may stop is too narrow, and the result says by how much."""
    rng, sd, n = random.Random(1), match.NELO_SCALE / math.sqrt(2), 2000
    for true in (0, 5, 10):  # normalised Elo, under [0, 10] and at most n pairs
        held = 0
        for _ in range(4000):
            total = 0.0
            for pairs in range(400, n + 1, 50):
                total += rng.gauss(true * (400 if pairs == 400 else 50), sd * math.sqrt(400 if pairs == 400 else 50))
                if abs(total - 5 * pairs) * 10 / sd ** 2 >= match.LLR_BOUND:
                    break
            held += abs(total / pairs - true) <= match.CI95 * sd / math.sqrt(pairs)
        assert 0.89 < held / 4000 < 0.945, (true, held / 4000)
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        match.report([5, 65, 260, 165, 5], 0, 10, 2000)
    assert "STOPPED EARLY after 500 of 2000 pairs" in out.getvalue() and "holds the true value 90 to 94 times in 100, not 95" in out.getvalue()


if __name__ == "__main__":
    for check in [f for name, f in list(globals().items()) if name.startswith("check_")]:
        check()
        print(f"{check.__name__}: ok")
