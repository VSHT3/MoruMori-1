#!/usr/bin/env python3
"""scripts/rank.py on made-up games: broken ones do not make a rating. Needs numpy.

  python3 tests/rank.py
"""

import contextlib
import io
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import rank  # noqa: E402


def read(broken):
    """rank.games() for twenty pairs against two opponents; the second one broke `broken` games, each our win."""
    fens = [f"fen {i}" for i in range(20)]
    even = {"w": 0, "l": 0, "d": 40, "openings": dict.fromkeys(fens, 1.0), "drawn": dict.fromkeys(fens, 2)}
    games = {"one": even | {"terminations": {"normal": 40}, "time_losses": 0, "opp_time_losses": 0},
             "two": even | {"terminations": {"normal": 40 - broken, "abandoned": broken}, "time_losses": 0, "opp_time_losses": 0}}
    rank.shards = lambda run: [{"shard": 0, "cand": {"sha": "c", "net": "-"}, "tc": "60+0.6", "results": {"cand": games}}]
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        pairs, _ = rank.games(["1"])
    return pairs, out.getvalue()


def check_broken():
    pairs, text = read(0)
    assert set(pairs) == {"one", "two"} and not text, text
    pairs, text = read(5)
    assert set(pairs) == {"one"}, "an opponent that broke 5 of 40 games is read as beaten"
    assert "5 of 40 games against two" in text and "LEFT OUT" in text, text


if __name__ == "__main__":
    check_broken()
    print("check_broken well")
