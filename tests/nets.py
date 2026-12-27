#!/usr/bin/env python3
"""scripts/nets.sh with a stand-in for the engine and for fastchess: how many openings it asks for, and of which networks.

  python3 tests/nets.py
"""

import math
import os
import re
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ENGINE = """#!/bin/sh
echo "info string spsa x step 1"
echo "option name EvalFile type string default <built-in>"
echo uciok
while read -r line; do case $line in *bad.nnue) echo "info string network file holds 1 bytes of weights, expected 2";; esac; done
echo readyok
"""


def nets(lines, rounds, *names):
    """(exit code, what it said, the rounds asked of fastchess) for networks of these names and a book of so many lines."""
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        for name, text in (("engine", ENGINE), ("fastchess", f"#!/bin/sh\necho \"$@\" > {tmp}/asked\necho 'Results of'\n")):
            (tmp / name).write_text(text)
            (tmp / name).chmod(0o755)
        (tmp / "book.epd").write_text("8/8/8/8/8/8/8/8 w - -\n" * lines)
        for name in names:
            (tmp / f"{name}.nnue").write_text("")
        env = dict(os.environ, PATH=f"{tmp}:{os.environ['PATH']}", ENGINE=str(tmp / "engine"), OPENINGS=str(tmp / "book.epd"), ROUNDS=str(rounds))
        r = subprocess.run(["bash", ROOT / "scripts" / "nets.sh", *(f"{name}={tmp}/{name}.nnue" for name in names)],
                           capture_output=True, text=True, env=env)
        asked = (tmp / "asked").read_text() if (tmp / "asked").exists() else ""
        found = re.search(r"-rounds (\d+)", asked)
        return r.returncode, r.stdout + r.stderr, int(found[1]) if found else None


def check_rounds_within_the_book():
    """No opening comes twice for a pair of networks: at fixed nodes that is the same game again."""
    assert nets(1000, 100, *"abcde")[2] == 101  # ten pairings: 100 would play ten openings ten times
    for lines, rounds, players in ((100, 100, 5), (100, 500, 5), (90, 100, 4), (100, 100, 2)):
        asked = nets(lines, rounds, *"abcde"[:players])[2]
        assert asked <= lines and math.gcd(asked, players * (players - 1) // 2) == 1, (lines, rounds, players, asked)


def check_network_is_played():
    """A network that the engine refuses ends the match before it begins."""
    code, said, asked = nets(1000, 100, "good", "bad")
    assert (code, asked) == (2, None) and "does not play" in said and "expected 2" in said, said
    assert nets(1000, 100, "good", "other")[0] == 0


if __name__ == "__main__":
    for check in [f for name, f in list(globals().items()) if name.startswith("check_")]:
        check()
        print(f"{check.__name__}: ok")
