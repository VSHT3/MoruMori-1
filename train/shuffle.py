#!/usr/bin/env python3
"""Spread the rows of record files at random over many files, ready for train.py --prepared.

    train/shuffle.py OUT --seed 1 --workers 12 --data FILES... [--labelled FILES...]

train.py reads its files in stretches of 375,000 records, so a load of 96
million rows holds every quiet row of a game (about 130) or none, and the
network sees them all within a few thousand steps. Here each worker takes
source files in turn, makes the training rows exactly as train.py does
(RecordFile: look-ahead targets, false draws marked, noisy rows and the
held-out start of every file left out), shuffles about four million of them
at a time and deals them out evenly to its own `--buckets` files. A stretch of
such a file then holds about one row of a game, and train.py shuffles the
stretches and the rows of a load as ever.

Writes OUT/wWW-bBBB.bin, OUT/held.bin (a sample of the held-out rows) and, when
all rows have been read back and are the ones that went in, OUT/pieces.json
(how many rows of each file have each piece count, for --piece-mix) and
OUT/COMPLETE.
"""

import argparse
import json
import multiprocessing as mp
import os
import sys
import time
from pathlib import Path
from types import SimpleNamespace

import numpy as np

import train as T

FLUSH = 1 << 22  # rows shuffled at a time
A, B, C, D, E = (np.uint64(x) for x in (0x9E3779B97F4A7C15, 0xC2B2AE3D27D4EB4F, 0x165667B19E3779F9, 0xD6E8FEB86659FD93,
                                        0xFF51AFD7ED558CCD))


def fingerprint(rows):
    """A number that depends on which rows there are and not on their order."""
    w = np.ascontiguousarray(rows).reshape(-1).view("<u8").reshape(-1, 4)
    h = w[:, 0] * A ^ w[:, 1] * B
    h = (h ^ (h >> np.uint64(31))) * E + w[:, 2] * C
    h = (h ^ (h >> np.uint64(29))) * D + w[:, 3] * A
    return int(((h ^ (h >> np.uint64(32))) * E).sum(dtype=np.uint64))


KINGS = np.array([(b & 15 == 5) + (b >> 4 == 5) + 32 * ((b & 15 == 11) + (b >> 4 == 11)) for b in range(256)], np.uint16)


def two_kings(rows):
    """Which rows show a board with one White and one Black king. A file whose
    writing was cut short can end in records without a piece."""
    return KINGS[rows[:, 8:24]].sum(1, dtype=np.uint16) == 33


def deal(w, args, reader, turn, results):
    try:
        rng = np.random.default_rng([args.seed, w])
        out = [open(args.out / f"w{w:02d}-b{b:03d}.bin", "wb", buffering=0) for b in range(args.buckets)]
        kept, held, waiting, count, total, at, empty = 0, [], [], 0, 0, 0, 0

        def flush():
            nonlocal waiting, kept, at
            if not kept:
                return
            rows = np.concatenate(waiting).view(f"V{T.RECORD}").reshape(-1)[rng.permutation(kept)]
            cuts = np.linspace(0, kept, args.buckets + 1).astype(np.int64)
            for b in range(args.buckets):
                part = memoryview(rows[cuts[b]: cuts[b + 1]].view(np.uint8))
                while len(part):
                    part = part[out[(b + at) % args.buckets].write(part):]
            waiting, kept, at = [], 0, at + 1

        while True:
            with turn.get_lock():
                i, turn.value = turn.value, turn.value + 1
            if i >= len(args.data):
                break
            f = T.RecordFile(args.data[i], reader, args.out)
            held.append(f.held[two_kings(f.held)])
            held[-1] = held[-1][rng.permutation(len(held[-1]))[:args.held_sample]]
            if args.both:
                held[-1][:, 30:32] = held[-1][:, 24:26]
            before, left = count, 0
            for _, first, last in f.pieces(T.SCAN):
                part = f.prepare(first, last)
                good = two_kings(part)
                if not good.all():
                    left += int((~good).sum())
                    part = part[good]
                total = (total + fingerprint(part)) % (1 << 64)
                waiting.append(part)
                kept, count = kept + len(part), count + len(part)
                if kept >= FLUSH:
                    flush()
            assert count - before + left == f.train, f"{args.data[i]}: counted {f.train} rows, found {count - before + left}"
            if left:
                print(f"{args.data[i]}: {left} rows without two kings left out", flush=True)
            empty += left
        flush()
        for o in out:
            o.close()
        results.put((w, count, total, np.concatenate(held) if held else np.empty((0, T.RECORD), np.uint8), empty, None))
    except BaseException as e:
        results.put((w, 0, 0, None, 0, repr(e)))


def look(path):
    """A file's rows, their fingerprint, and how many have each piece count."""
    count, total, pieces = 0, 0, np.zeros(33, np.int64)
    with open(path, "rb") as f:
        while True:
            rows = np.fromfile(f, np.uint8, count=(1 << 20) * T.RECORD).reshape(-1, T.RECORD)
            if not len(rows):
                return count, total, pieces.tolist()
            pieces += np.bincount(T.piece_counts(rows), minlength=33)
            count, total = count + len(rows), (total + fingerprint(rows)) % (1 << 64)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("out", type=Path)
    ap.add_argument("--data", nargs="+", required=True)
    ap.add_argument("--labelled", nargs="+", default=[], help="as train.py's")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--workers", type=int, default=12)
    ap.add_argument("--buckets", type=int, default=128, help="files a worker deals to")
    ap.add_argument("--held-out", type=int, default=25_000, help="as train.py's")
    ap.add_argument("--lookahead", type=float, default=0.9, help="as train.py's; 0 leaves each row its own score, for a "
                    "labeller that was taught on own scores")
    ap.add_argument("--both", action="store_true", help="each row keeps its own score, and its look-ahead score takes the place "
                    "of the ply (which the trainer does not read): for train/label_sum.py")
    ap.add_argument("--held-sample", type=int, default=1250, help="held-out rows kept of each file")
    args = ap.parse_args()
    args.out.mkdir(parents=True)
    reader = SimpleNamespace(normalise=0, lookahead=args.lookahead, trust_results=False, sigmoid_scale=float(T.SCALE), held_out=args.held_out,
                             min_ply=0, keep_noisy=False, no_siblings=False, score_input=False, max_score=4000, labelled=args.labelled, both=args.both)
    args.data.sort(key=lambda p: -os.path.getsize(p))
    began = time.time()
    ctx = mp.get_context("fork")
    turn, results = ctx.Value("q", 0), ctx.Queue()
    workers = [ctx.Process(target=deal, args=(w, args, reader, turn, results)) for w in range(args.workers)]
    for p in workers:
        p.start()
    got = [results.get() for _ in workers]
    for p in workers:
        p.join()
    for w, *_, error in got:
        if error:
            sys.exit(f"worker {w}: {error}")
    count, total = sum(g[1] for g in got), sum(g[2] for g in got) % (1 << 64)
    held = np.concatenate([g[3] for g in sorted(got, key=lambda g: g[0])])
    held.tofile(args.out / "held.bin")
    print(f"{count:,} rows of {len(args.data):,} files dealt out in {time.time() - began:.0f} s; {len(held):,} held out, "
          f"{sum(g[4] for g in got):,} without two kings left out", flush=True)
    paths = sorted(args.out.glob("w*.bin"))
    with ctx.Pool(args.workers) as pool:
        back = pool.map(look, paths, chunksize=4)
    n, t = sum(b[0] for b in back), sum(b[1] for b in back) % (1 << 64)
    if (n, t) != (count, total):
        sys.exit(f"read back {n:,} rows, fingerprint {t:016x}; written {count:,}, {total:016x}")
    (args.out / "pieces.json").write_text(json.dumps({p.name: b[2] for p, b in zip(paths, back)}))
    (args.out / "COMPLETE").write_text(f"{count} {total:016x}\n")
    print(f"read back whole: {n:,} rows, fingerprint {t:016x}, {time.time() - began:.0f} s in all", flush=True)


if __name__ == "__main__":
    main()
