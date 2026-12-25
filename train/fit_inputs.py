#!/usr/bin/env python3
"""Rounds a network's piece rows so that the errors of a whole position cancel.

    python3 train/fit_inputs.py nets/x.pt nets/x.nnue data/a.bin [data/b.bin ...] --out nets/x-fit.nnue

The export rounds every input weight to its nearest 255th. An accumulator is
a sum of up to 32 rows, always of pieces that stand together (kings, pawns,
castled rooks), so their errors can be made to cancel: for each king bucket
and hidden number the integers are chosen, each one of the two beside its
weight, that make the squared error of the sum small over the positions
given. All that is needed of those is how often two pieces stand on the board
together. No training, no scores, the same file format and the same speed.

x.nnue is the export of x.pt, or a file with the same rows and other layers
after them (one scaled per piece-count group). It works on the CPU and takes
seconds. Judge it on other positions than these. fit_rows.py takes the threat
and pawn-pair rows as well, in 20 minutes: nearer to the floats, no better in loss.
"""
import argparse
import struct
from pathlib import Path

import numpy as np
import torch

RECORD, NOISY = 32, 2
FEATURES = 768


def records(path, n, rng):
    """n random quiet positions of a data file (train.py, Unpacker)."""
    data = np.memmap(path, dtype=np.uint8, mode="r")
    data = data[: len(data) // RECORD * RECORD].reshape(-1, RECORD)
    r = np.array(data[np.sort(rng.integers(len(data), size=2 * n))])
    return r[(r[:, 27] & NOISY) == 0][:n]


def add_moments(moments, r, king_buckets, chunk=40000):
    """Counts, per king bucket, the pairs of features that occur together; the last row and column are the bias."""
    bits = np.unpackbits(r[:, :8], axis=1, bitorder="little")
    row, sq = np.nonzero(bits)
    nibbles = np.stack((r[:, 8:24] & 15, r[:, 8:24] >> 4), 2).reshape(len(r), 32)
    code = nibbles[row, np.cumsum(bits, 1, dtype=np.int64)[row, sq] - 1].astype(np.int64)
    for persp in (0, 1):
        king = r[:, 28 + persp].astype(np.int64) ^ (persp * 56)
        mirror = np.where(king & 7 >= 4, 7, 0)
        king ^= mirror
        bucket = king_buckets[(king >> 3) * 4 + (king & 7)]
        feature = ((code // 6) ^ persp) * 384 + (code % 6) * 64 + (sq ^ (persp * 56) ^ mirror[row])
        for b in range(len(moments)):
            views = np.flatnonzero(bucket == b)
            for part in np.array_split(views, len(views) // chunk + 1):
                place = np.full(len(r), -1)
                place[part] = np.arange(len(part))
                mine = place[row] >= 0
                x = torch.zeros(len(part), FEATURES + 1)
                x[torch.from_numpy(place[row[mine]]), torch.from_numpy(feature[mine])] = 1
                x[:, FEATURES] = 1
                moments[b] += x.T @ x


def fit(weights, bias_error, moments, sweeps):
    """The integers beside weights (in 255ths) that make the error of the sums small; and that error before, after."""
    s = moments / moments[FEATURES, FEATURES].clamp(min=1)
    low = torch.floor(weights).clamp(-127, 127)
    high = (low + 1).clamp(-127, 127)
    nearest = torch.round(weights).clamp(-127, 127)
    error = torch.cat((nearest - weights, bias_error[None]))
    size = lambda: ((s @ error) * error).sum().item() / weights.shape[1]
    seen = s.diagonal()[:FEATURES] > 0
    before = size()
    for _ in range(sweeps):
        for i in torch.nonzero(seen)[:, 0].tolist():
            # The error this row would need for the others' to vanish.
            want = error[i] - (s[i] @ error) / s[i, i]
            down, up = low[i] - weights[i], high[i] - weights[i]
            error[i] = torch.where((down - want).abs() < (up - want).abs(), down, up)
    return torch.where(seen[:, None], torch.round(error[:FEATURES] + weights), nearest), before, size()


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("weights", type=Path, help="the trained network, .pt")
    ap.add_argument("net", type=Path, help="its .nnue, format 3")
    ap.add_argument("data", type=Path, nargs="+", help="training data of our own self-play (datagen)")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--positions", type=int, default=400_000, help="positions, from all files together")
    ap.add_argument("--sweeps", type=int, default=8)
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()

    raw = bytearray(args.net.read_bytes())
    version, hidden, buckets = struct.unpack_from("<3I", raw, 4)
    if raw[:4] != b"MGNA" or version != 3:
        raise SystemExit(f"{args.net} is not a format 3 network")
    king_buckets = np.frombuffer(bytes(raw[20:52]), np.uint8).astype(np.int64)
    rows = np.frombuffer(raw, np.int8, buckets * FEATURES * hidden, 64).reshape(buckets, FEATURES, hidden)
    bias = np.frombuffer(raw, "<i2", hidden, 64 + rows.size)

    state = torch.load(args.weights, map_location="cpu", weights_only=True)
    weights = state["ft_w"][: buckets * FEATURES].view(buckets, FEATURES, hidden)
    if "ft_shared" in state:
        weights = weights + state["ft_shared"]
    weights = weights * 255
    bias_error = torch.from_numpy(bias.astype(np.float32)) - state["ft_b"] * 255
    gap = (torch.from_numpy(rows.astype(np.float32)) - weights.clamp(-127, 127)).abs().max()
    if max(gap, bias_error.abs().max()) > 0.51:
        raise SystemExit(f"the rows of {args.net} are not those of {args.weights}, rounded")

    rng = np.random.default_rng(args.seed)
    moments = torch.zeros(buckets, FEATURES + 1, FEATURES + 1)
    for path in args.data:
        add_moments(moments, records(path, args.positions // len(args.data), rng), king_buckets)
    print(f"{int(moments[:, FEATURES, FEATURES].sum()) // 2:,} positions")
    fitted = np.empty_like(rows)
    for b in range(buckets):
        q, before, after = fit(weights[b], bias_error, moments[b], args.sweeps)
        fitted[b] = q.numpy().astype(np.int8)
        print(f"king bucket {b}: squared error of a hidden number {before:.3f} -> {after:.3f} "
              f"over {int(moments[b, FEATURES, FEATURES]):,} views", flush=True)
    raw[64: 64 + rows.size] = fitted.tobytes()
    args.out.write_bytes(raw)
    print(f"wrote {args.out}: {(fitted != np.frombuffer(args.net.read_bytes(), np.int8, rows.size, 64).reshape(rows.shape)).mean():.1%} "
          "of the piece weights rounded the other way")


if __name__ == "__main__":
    main()
