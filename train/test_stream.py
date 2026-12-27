#!/usr/bin/env python3
"""Checks that train.py's piecewise reading of the data gives what reading it whole gave.

    .venv/bin/python train/test_stream.py [record files...]

Without files it makes small synthetic ones. For each combination of the
options that decide what is trained on, the held-out set and the training
records must be byte for byte those of the trainer as it was before it read
files in pieces (`whole` below, a copy of that code), with the files read in
slices much smaller than the file. With a graphics card, one pass of the
Loader must also deliver every training record exactly once.
"""

import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace

import numpy as np
import torch

sys.path.insert(0, str(Path(__file__).parent))
import train  # noqa: E402
from train import EXPLORED_FLAG, NOISY_FLAG, RECORD, SIBLING_FLAG  # noqa: E402


def old_look_ahead(score, ply, own_only, decay, k, terms=24, beside=None, leaf=None):
    n = len(score)
    rising = ply[1:] > ply[:-1]
    if beside is not None:
        rising &= beside[1:] == beside[:-1]
    if leaf is not None:
        rising &= ~leaf[1:]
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
    """The loading of train.py before 2026-12-15: (training records, held-out records).

    Two things are newer than that and come with files since 2026-12-25: the
    castling rights, moved to byte 26, and games that begin at a leaf.
    """
    out, held = [], []
    for path in paths:
        raw = np.fromfile(path, dtype=np.uint8)
        data = raw[: len(raw) // RECORD * RECORD].reshape(-1, RECORD)
        data = train.move_rights(data, train.knows_rights(path))
        quiet = (data[:, 27] & NOISY_FLAG) == 0
        if args.keep_noisy:
            quiet[:] = True
        explored = (data[:, 27] & EXPLORED_FLAG) != 0
        side = (data[:, 27] & SIBLING_FLAG) != 0
        beside, leaf = side & explored, side & ~explored
        score = data[:, 24:26].copy().view("<i2")[:, 0]
        if args.normalise:
            trusted = quiet & ~explored & (np.abs(score.astype(np.int32)) <= args.max_score)
            k = train.fit_scale(score[trusted], (data[trusted, 26] & 3) / 2)
            score = np.clip(np.rint(score * (args.normalise / k)), -32767, 32767).astype("<i2")
        dead = train.dead_kinds(data)
        score = np.where(np.isin(dead, (1, 2)), 0, score).astype("<i2")
        quiet &= dead != 3
        ahead = None
        ply = data[:, 30:32].copy().view("<u2")[:, 0].astype(np.int32) if args.lookahead or args.min_ply else None
        if args.lookahead:
            ahead = old_look_ahead(score, ply, explored, args.lookahead, args.sigmoid_scale,
                                   beside=beside, leaf=leaf)
        keep = quiet & (np.abs(score.astype(np.int32)) <= args.max_score)
        if args.no_siblings:
            keep &= ~beside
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
            s[:, 27] = SIBLING_FLAG | EXPLORED_FLAG | (rng.random(side) < 0.2) * NOISY_FLAG
            s[:, 24:26] = rng.integers(-800, 800, side).astype("<i2").view(np.uint8).reshape(-1, 2)
            recs.append(s)
    np.concatenate(recs).tofile(path)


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


def board(men, stm=0, score=0, result=1, ply=0):
    """A record of `men`, a letter and a square each ("Ke1 ph7")."""
    r = np.zeros(RECORD, dtype=np.uint8)
    on = sorted((ord(m[1]) - 97 + 8 * (int(m[2]) - 1), "PNBRQKpnbrqk".index(m[0])) for m in men.split())
    r[:8] = np.array([sum(1 << sq for sq, _ in on)], dtype="<u8").view(np.uint8)
    for i, (sq, code) in enumerate(on):
        r[8 + i // 2] |= code << 4 * (i & 1)
        if code in (5, 11):
            r[28 + code // 11] = sq
    r[24:26] = np.array([score], dtype="<i2").view(np.uint8)
    r[26:28] = result, stm
    r[30:32] = np.array([ply], dtype="<u2").view(np.uint8)
    return r


def check_dead_draws(tmp):
    """Boards that the search takes for a lead and nobody can win are learned as 0, also with a fitted size; blocked ones not at all."""
    men = ["Kb5 Pa6 Bd2 ka8", "Kb5 Pa6 Be2 ka8", "Kg5 Ph4 Ph5 Be2 kg7", "Kg5 Ph4 Ph5 Be2 kf7", "Ka1 kb3 pa4 be6",
           "Ke1 Nc1 Ng1 ke5", "Kg5 Ph5 Be2 kh8 ph7", "Kg5 Ph5 Be2 kh8 pg7", "Ke1 Pe2 ke8"]
    kinds = [1, 0, 1, 0, 1, 2, 3, 4, 0]
    rows = np.stack([board(m, score=120, ply=i) for i, m in enumerate(men)])
    assert train.dead_kinds(rows).tolist() == kinds
    path = str(tmp / "dead.bin")
    rows.tofile(path)
    args = SimpleNamespace(normalise=0.0, max_score=4000, keep_noisy=False, no_siblings=False, lookahead=0.0, sigmoid_scale=400.0,
                           min_ply=0, trust_results=True, score_input=False, held_out=0, labelled=[])
    file = train.RecordFile(path, args)
    got = np.concatenate([file.prepare(a, b) for _, a, b in file.pieces(4)])
    assert got[:, 24:26].copy().view("<i2")[:, 0].tolist() == [0 if k in (1, 2) else 120 for k in kinds if k != 3]
    file.factor = 1.5
    assert file.classify(rows)[1].tolist() == [0 if k in (1, 2) else 180 for k in kinds]
    print("dead draws: learned as 0, the blocked form left out")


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
        check_dead_draws(Path(tmp.name))
        for i, p in enumerate(paths):
            synthetic(p, (300, 2000, 9000)[i], rng)
    rows = sum(Path(p).stat().st_size // RECORD for p in paths)
    # Slices far smaller than the files, so that counting, the held-out head
    # and look-ahead all cross slice boundaries.
    train.SCAN = max(rows // 37, 100)
    base = dict(normalise=0.0, max_score=4000, keep_noisy=False, no_siblings=False,
                lookahead=0.9, sigmoid_scale=400.0, min_ply=0,
                trust_results=True, score_input=False, held_out=500_000)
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
