#!/usr/bin/env python3
"""Checks that train.py's piecewise reading of the data gives what reading it whole gave.

    .venv/bin/python train/test_stream.py [record files...]

Without files it makes small synthetic ones. For each combination of the
options that decide what is trained on, the held-out set and the training
records must be byte for byte those of the trainer as it was before it read
files in pieces (`whole` below, a copy of that code), with the files read in
slices much smaller than the file. With a graphics card, one pass of the
Loader must also deliver every training record exactly once.

Files of games since 2026-12-25 hold castling rights in bits 4 to 7 of byte
27. The same games with and without them must give the same rows, straight
from train.py and through shuffle.py, and only the files of --labelled the
mark that shares bit 4 with White's right.
"""

import subprocess
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace

import numpy as np
import torch

sys.path.insert(0, str(Path(__file__).parent))
import train  # noqa: E402
from train import EXPLORED_FLAG, LABELLED_FLAG, NOISY_FLAG, RECORD, SIBLING_FLAG  # noqa: E402


def old_look_ahead(score, ply, own_only, decay, k, terms=24, beside=None):
    n = len(score)
    rising = ply[1:] > ply[:-1]
    if beside is not None:
        rising &= beside[1:] == beside[:-1]
    last = np.flatnonzero(np.r_[~rising, True])
    index = np.arange(n)
    end = last[np.searchsorted(last, index)]
    chance = 1 / (1 + np.exp(-score.astype(np.float32) / k))
    mixed = np.zeros(n, dtype=np.float32)
    for t in range(terms):
        mixed += (1 - decay) * decay ** t * chance[np.minimum(index + t, end)]
    mixed += decay ** terms * chance[np.minimum(index + terms, end)]
    mixed[own_only] = chance[own_only]
    mixed = np.clip(mixed, 1e-4, 1 - 1e-4)
    return np.clip(np.rint(k * np.log(mixed / (1 - mixed))), -32767, 32767).astype("<i2")


def whole(paths, args):
    """The loading of train.py before 2026-12-15: (training records, held-out records)."""
    out, held = [], []
    for path in paths:
        raw = np.fromfile(path, dtype=np.uint8)
        data = raw[: len(raw) // RECORD * RECORD].reshape(-1, RECORD)
        data[:, 27] &= 15  # not in the old copy: the castling rights of newer files
        quiet = (data[:, 27] & NOISY_FLAG) == 0
        if args.keep_noisy:
            quiet[:] = True
        explored = (data[:, 27] & EXPLORED_FLAG) != 0
        score = data[:, 24:26].copy().view("<i2")[:, 0]
        if args.normalise:
            trusted = quiet & ~explored & (np.abs(score.astype(np.int32)) <= args.max_score)
            k = train.fit_scale(score[trusted], data[trusted, 26] / 2)
            score = np.clip(np.rint(score * (args.normalise / k)), -32767, 32767).astype("<i2")
        ahead = None
        ply = data[:, 30:32].copy().view("<u2")[:, 0].astype(np.int32) if args.lookahead or args.min_ply else None
        if args.lookahead:
            ahead = old_look_ahead(score, ply, explored, args.lookahead, args.sigmoid_scale,
                                   beside=(data[:, 27] & SIBLING_FLAG) != 0)
        keep = quiet & (np.abs(score.astype(np.int32)) <= args.max_score)
        if args.no_siblings:
            keep &= (data[:, 27] & SIBLING_FLAG) == 0
        data = data[keep]
        data[:, 24:26] = score[keep].view(np.uint8).reshape(-1, 2)
        head = min(len(data) // 50, 500_000)
        held.append(data[:head])
        if ahead is not None:
            data[head:, 24:26] = ahead[keep][head:].view(np.uint8).reshape(-1, 2)
        rest = data[head:]
        if args.min_ply:
            rest = rest[~(ply[keep][head:] < args.min_ply)]
        out.append(rest)
    return np.concatenate(out), np.concatenate(held)


def synthetic(path, games, rng):
    """Games of rising plies with positions beside some of them, as datagen writes."""
    recs = []
    for _ in range(games):
        length = int(rng.integers(10, 160))
        g = rng.integers(0, 256, (length, RECORD), dtype=np.uint8)
        g[:, :4] = 0  # no more than 32 men, which shuffle.py counts
        g[:, 27] = (rng.random(length) < 0.2) * NOISY_FLAG | (rng.random() < 0.1) * EXPLORED_FLAG | rng.integers(0, 2, length)
        ply = np.arange(length) + int(rng.integers(0, 12))
        score = np.clip(np.cumsum(rng.normal(0, 60, length)) + rng.normal(0, 30, length), -32000, 32000)
        score[rng.random(length) < 0.01] = 6000
        g[:, 24:26] = score.astype("<i2").view(np.uint8).reshape(-1, 2)
        g[:, 26] = rng.integers(0, 3)
        g[:, 30:32] = ply.astype("<u2").view(np.uint8).reshape(-1, 2)
        recs.append(g)
        side = int(rng.integers(0, 4))
        if side:
            s = rng.integers(0, 256, (side, RECORD), dtype=np.uint8)
            s[:, :4] = 0
            s[:, 27] = SIBLING_FLAG | EXPLORED_FLAG | (rng.random(side) < 0.2) * NOISY_FLAG
            s[:, 24:26] = rng.integers(-800, 800, side).astype("<i2").view(np.uint8).reshape(-1, 2)
            recs.append(s)
    np.concatenate(recs).tofile(path)


def with_rights(path, out, rng):
    """A copy of a file of games with castling rights in every record: any bits, for nothing here may read them."""
    data = np.fromfile(path, dtype=np.uint8).reshape(-1, RECORD)
    data[:, 27] = data[:, 27] & 15 | rng.integers(0, 16, len(data), dtype=np.uint8) << 4
    data.tofile(out)


def check_rights(paths, base, tmp, rng):
    bare, full = [], []
    for i, path in enumerate(paths):
        data = np.fromfile(path, dtype=np.uint8)
        data = data[: len(data) // RECORD * RECORD].reshape(-1, RECORD)
        data[:, 27] &= 15
        for kind, names in (("bare", bare), ("full", full)):
            (tmp / kind).mkdir(exist_ok=True)
            names.append(str(tmp / kind / f"{i}.bin"))
        data.tofile(bare[-1])
        with_rights(bare[-1], full[-1], rng)
    for case in ({}, {"normalise": 300.0}, {"lookahead": 0.0, "trust_results": True}):
        # The last file is one of --labelled.
        got = []
        for names in (bare, full):
            args = SimpleNamespace(**{**base, **case, "labelled": names[-1:]})
            files = [train.RecordFile(p, args) for p in names]
            got.append([np.concatenate([f.held] + [f.prepare(a, b) for _, a, b in f.pieces(train.SCAN)]) for f in files])
        for i, (a, b) in enumerate(zip(*got)):
            assert np.array_equal(a, b), f"castling rights change the rows of file {i} with {case}"
            mark = b[:, 27] & ~np.uint8(15)
            assert (mark == (LABELLED_FLAG if i == len(paths) - 1 else 0)).all(), f"wrong marks in file {i} with {case}"
    # The same through shuffle.py: one worker, or the files' order is chance.
    for kind, names in (("bare", bare), ("full", full)):
        subprocess.run([sys.executable, str(Path(__file__).parent / "shuffle.py"), str(tmp / f"{kind}-out"), "--workers", "1",
                        "--buckets", "3", "--data", *names, "--labelled", names[-1]], check=True, stdout=subprocess.DEVNULL)
    made = sorted(p.name for p in (tmp / "bare-out").glob("*.bin"))
    marked = total = 0
    for name in made:
        a, b = (np.fromfile(tmp / f"{kind}-out" / name, dtype=np.uint8).reshape(-1, RECORD) for kind in ("bare", "full"))
        assert np.array_equal(a, b), f"castling rights change shuffle.py's {name}"
        marked, total = marked + int((b[:, 27] & LABELLED_FLAG != 0).sum()), total + len(b)
    assert len(made) == 4 and marked and (marked < total) == (len(paths) > 1)
    # And its files are read with their marks as they are, but not one that an older shuffle.py made of rights.
    one = tmp / "full-out" / made[1]
    file = train.PreparedFile(str(one), 0, None, 1)
    assert np.array_equal(file.prepare(0, file.rows), np.fromfile(one, dtype=np.uint8).reshape(-1, RECORD))
    try:
        file = train.PreparedFile(full[0], 0, None, 1)
        file.prepare(0, file.rows)
    except ValueError:
        pass
    else:
        raise AssertionError("a prepared file with castling rights is taken")
    print(f"castling rights change nothing: {total:,} rows, {marked:,} of them marked as labelled")


def check_leaf_starts(tmp, rng):
    """A game that began at a leaf (datagen `leafstart`) looks ahead in itself only and is trained on whole.

    Its plies may go on above those of the game before it in the file, so the mark alone parts the two.
    """
    recs, starts, want = [], [], []
    ply = 0
    for n in range(400):
        length, leaf = int(rng.integers(12, 90)), n % 3 == 1
        ply = ply + int(rng.integers(1, 9)) if leaf else 8 if n % 3 == 0 else 0
        g = np.zeros((length, RECORD), dtype=np.uint8)
        g[:, 0] = 255
        g[0, 27] = SIBLING_FLAG if leaf else 0
        score = rng.integers(-900, 900, length).astype("<i2")
        g[:, 24:26] = score.view(np.uint8).reshape(-1, 2)
        g[:, 30:32] = np.arange(ply, ply + length, dtype="<u2").view(np.uint8).reshape(-1, 2)
        ply += length
        recs.append(g)
        want.append(train.look_ahead(score, plies_of(g), np.zeros(length, bool), 0.9, 400.0))
    path = str(tmp / "leaf.bin")
    np.concatenate(recs).tofile(path)
    train.SCAN = 577
    args = SimpleNamespace(normalise=0.0, max_score=4000, keep_noisy=False, no_siblings=True, lookahead=0.9, sigmoid_scale=400.0,
                           min_ply=0, trust_results=False, score_input=False, held_out=0, labelled=[])
    file = train.RecordFile(path, args)
    rows = np.concatenate([file.prepare(a, b) for _, a, b in file.pieces(train.SCAN)])
    assert np.array_equal(rows[:, 24:26].copy().view("<i2")[:, 0], np.concatenate(want)), "a game looks ahead into another"
    assert train.leaf_start(rows).sum() == 133 and not train.beside_game(rows).any()
    # On the card, for --side-aim, the same; and a leaf whose result is dropped does not turn into a side position.
    kinds = np.zeros((4, RECORD), dtype=np.uint8)
    kinds[:, 27] = (0, SIBLING_FLAG, SIBLING_FLAG | EXPLORED_FLAG, EXPLORED_FLAG)
    assert train.beside_game(torch.from_numpy(kinds)).tolist() == [False, False, True, False]
    train.drop_results(kinds, np.array([True, True, True, False]))
    assert kinds[:, 27].tolist() == [EXPLORED_FLAG, EXPLORED_FLAG, SIBLING_FLAG | EXPLORED_FLAG, EXPLORED_FLAG]
    print(f"games that began at a leaf: {len(rows):,} records, each game by itself")


def plies_of(g):
    return g[:, 30:32].copy().view("<u2")[:, 0].astype(np.int32)


def main():
    paths = sys.argv[1:]
    tmp = None
    if not paths:
        tmp = tempfile.TemporaryDirectory()
        rng = np.random.default_rng(7)
        paths = [f"{tmp.name}/{i}.bin" for i in range(3)]
        check_leaf_starts(Path(tmp.name), rng)
        for i, p in enumerate(paths):
            synthetic(p, (300, 2000, 9000)[i], rng)
    rows = sum(Path(p).stat().st_size // RECORD for p in paths)
    # Slices far smaller than the files, so that counting, the held-out head
    # and look-ahead all cross slice boundaries.
    train.SCAN = max(rows // 37, 100)
    base = dict(normalise=0.0, max_score=4000, keep_noisy=False, no_siblings=False,
                lookahead=0.9, sigmoid_scale=400.0, min_ply=0,
                labelled=[], trust_results=True, score_input=False, held_out=500_000)
    cases = [{}, {"lookahead": 0.0}, {"min_ply": 16}, {"no_siblings": True}, {"keep_noisy": True},
             {"normalise": 300.0}, {"normalise": 170.0, "min_ply": 8, "no_siblings": True, "lookahead": 0.7}]
    for case in cases:
        args = SimpleNamespace(**{**base, **case})
        want, want_held = whole(paths, args)
        files = [train.RecordFile(p, args) for p in paths]
        held = np.concatenate([f.held for f in files])
        assert np.array_equal(held, want_held), f"held-out set differs with {case}"
        assert sum(f.train for f in files) == len(want), f"training count differs with {case}"
        for size in (train.SCAN, 997):
            got = np.concatenate([f.prepare(a, b) for f in files for _, a, b in f.pieces(size)])
            assert np.array_equal(got, want), f"training records differ with {case}, pieces of {size}"
        print(f"same as reading whole: {case or 'defaults'}: {len(want):,} trained, {len(held):,} held out")

    with tempfile.TemporaryDirectory() as d:
        check_rights(paths, base, Path(d), np.random.default_rng(8))

    if torch.cuda.is_available():
        args = SimpleNamespace(**base)
        want, _ = whole(paths, args)
        files = [train.RecordFile(p, args) for p in paths]
        chunk = len(want) // 5
        pieces = [p for f in files for p in f.pieces(max(chunk // train.Loader.MIX, 1))]
        loader = train.Loader(pieces, chunk, 1, "cuda")
        loads, wheres = [], []
        for _ in range(-(-len(pieces) // train.Loader.MIX)):
            loads.append(loader.next().cpu().numpy())
            wheres.append(loader.where)
        got = np.concatenate(loads)

        def order(a):
            words = np.ascontiguousarray(a).view("<u8").reshape(-1, RECORD // 8)
            return words[np.lexsort(words.T[::-1])]
        assert np.array_equal(order(got), order(want)), "a Loader pass is not the training set once"
        assert max(map(len, loads)) <= chunk
        print(f"one Loader pass: {len(loads)} loads of at most {chunk:,}, every training record once")

        # A Loader started where a checkpoint says must deliver what the
        # interrupted one would have: the rest of that pass, then the next.
        later = [loader.next().cpu().numpy() for _ in range(len(loads))]
        for k in (1, len(loads) - 1):
            again = train.Loader(pieces, chunk, 1, "cuda", start=wheres[k])
            for want_load in loads[k:] + later:
                assert np.array_equal(again.next().cpu().numpy(), want_load), f"a Loader resumed at load {k} differs"
        print("a Loader resumed at a checkpoint's place goes on with the same loads")


if __name__ == "__main__":
    main()
