#!/usr/bin/env python3
"""Checks of the council's tools on a few thousand rows, one core.

    test_council.py ROWS NET.nnue [MORE.nnue...] [--engine BINARY]

1. nets.c answers as the engine does, to the centipawn (the engine must have been built for the first network's shape).
2. `label` stopped in the middle and started again gives the same bytes; a damaged stretch is made again; other
   networks are refused.
3. `mix` changes the score of a row and nothing else, and refuses rows that are not those of the labels.
"""

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import council as C  # noqa: E402
from nets import RECORD, Nets  # noqa: E402


def fen(r):
    occ, board, i = int.from_bytes(bytes(r[:8]), "little"), {}, 0
    for s in range(64):
        if occ >> s & 1:
            board[s] = "PNBRQKpnbrqk"[int(r[8 + i // 2]) >> (4 * (i & 1)) & 15]
            i += 1
    ranks = ["".join(board.get(8 * k + f, "1") for f in range(8)) for k in range(7, -1, -1)]
    return "/".join(ranks) + (" b" if r[27] & 1 else " w") + " - - 0 1"


def run(*args, fails=False):
    p = subprocess.run([sys.executable, str(HERE / "council.py"), *map(str, args)], capture_output=True, text=True)
    assert (p.returncode != 0) == fails, f"council.py {args[0]}: exit {p.returncode}\n{p.stdout}{p.stderr}"
    return p.stdout + p.stderr


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("rows")
    ap.add_argument("nets", nargs="+")
    ap.add_argument("--engine")
    args = ap.parse_args()
    d = np.fromfile(args.rows, np.uint8, count=400_000 * RECORD).reshape(-1, RECORD)
    d = d[((d[:, 27] & 2) == 0) & (np.abs(C.score_of(d)) <= 4000)]
    d = d[np.random.default_rng(1).permutation(len(d))[:20_000]]

    nets = Nets(args.nets)
    if args.engine:
        some = d[:3000]
        script = "".join(f"position fen {fen(r)}\neval\n" for r in some)
        out = subprocess.run([args.engine], input=f"setoption name EvalFile value {Path(args.nets[0]).resolve()}\n{script}quit\n",
                             capture_output=True, text=True).stdout
        got = np.array([int(x.split()[2]) for x in out.splitlines() if x.startswith("network evaluation:")])
        want = nets.evaluate(some, 1, exact=True)[:, 0]
        assert len(got) == len(want) and (got == want).all(), f"{(got != want).sum() if len(got) == len(want) else len(got)} answers differ"
        print(f"1. the engine and nets.c agree on {len(got):,} of {len(got):,} positions")
    one = nets.evaluate(d, 1)
    assert (one == nets.evaluate(d, 3)).all(), "the number of threads changes answers"

    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        rows, labels = tmp / "rows.bin", tmp / "labels"
        many = np.concatenate([d] * 450)[: 2 * C.CHUNK + 5000]  # three stretches
        many.tofile(rows)
        # The answers of the first two stretches are put there by hand; only the last, short one is worked out again.
        a = np.clip(np.rint(one[:, :1] * C.UNIT), -32767, 32767).astype("<i2")
        a = np.concatenate([a] * 450)[: len(many)]
        labels.mkdir()
        j = C.Journal(labels, rows)
        head = {"nets": {nets.names[0]: nets.sha256[0]}, "unit": C.UNIT, "chunk": C.CHUNK, "rows": rows.name, "count": len(many)}
        parts = [{"first": x, "rows": C.digest(many[x:y]), "answers": C.digest(a[x:y])} for x, y in j.stretches()]
        whole = "".join(json.dumps(x) + "\n" for x in [head, *parts])
        a.tofile(j.data)
        size = j.data.stat().st_size
        with open(j.data, "r+b") as f:  # stopped while the last stretch was written
            f.truncate(size - 777)
        j.path.write_text(whole[: -len(json.dumps(parts[2])) + 10])
        run("label", rows, "--nets", args.nets[0], "--out", labels, "--threads", 1)
        assert np.array_equal(np.fromfile(j.data, "<i2"), a[:, 0]) and j.path.read_text() == whole, "a stopped run did not end as a whole one"
        with open(j.data, "r+b") as f:
            f.seek(size - 4000)
            f.write(b"\x07" * 64)
        run("label", rows, "--nets", args.nets[0], "--out", labels, "--threads", 1)
        assert np.array_equal(np.fromfile(j.data, "<i2"), a[:, 0]) and j.path.read_text() == whole, "a damaged stretch was kept"
        if len(args.nets) > 1:
            run("label", rows, "--nets", args.nets[1], "--out", labels, fails=True)
        print("2. a stopped run goes on to the same bytes, damage is mended, other networks are refused")

        own = tmp / "own.json"
        run("alone", args.nets[0], "--out", own)
        run("mix", rows, "--labels", labels, "--mixture", own, "--out", tmp / "arm")
        got = np.fromfile(tmp / "arm" / rows.name, np.uint8).reshape(-1, RECORD)
        want = np.rint(np.clip(a[:, 0] / C.UNIT, -4000, 4000)).astype(int) * C.mover(many)
        keep = np.r_[0:24, 26:32]
        assert np.array_equal(got[:, keep], many[:, keep]) and np.abs(C.score_of(got) - want).max() <= 1
        many[[5, 6]] = many[[6, 5]]
        many.tofile(rows)
        run("mix", rows, "--labels", labels, "--mixture", own, "--out", tmp / "arm2", fails=True)
        print("3. mix writes the label into the score field and touches nothing else; two rows exchanged are noticed")


if __name__ == "__main__":
    main()
