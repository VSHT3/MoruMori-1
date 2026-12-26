#!/usr/bin/env python3
"""Joins up to four networks of one shape into one file; the men on the board
choose which of them answers (docs/netformat.md, header word 13).

  train/join_nets.py OUT.nnue FEW.nnue 22 MANY.nnue [--scale 1 0.95] [--engine E --records FILE.bin]
  train/join_nets.py OUT.nnue FEW.nnue 14 MID.nnue 26 MANY.nnue

The number between two networks is the least men on the board for the second.
--scale multiplies what each of them says (its output scale, nothing else
about it changes). With --engine, a build that bundles or loads such a file,
the engine must give the trainer's integers on 300 positions of FILE.bin, as
`train.py` asks of a single network, each those of its own network.
"""
import argparse
import struct
import sys
from types import SimpleNamespace

import numpy as np

import pawn_pairs as PP
import threats as TH
import train as T


def read(data):
    """A format 3 file with threat rows as `train.integer_eval_sparse` takes it: (net, integers)."""
    word = struct.unpack("<15I", data[4:64])
    assert data[:4] == T.MAGIC and word[0] == T.SPARSE_VERSION and word[13] & 0xFF == T.THREAT_SET, "needs format 3 with threat rows"
    hidden, inputs, heads, k = word[1], word[2], word[3] & 0xFFFF, word[14] or word[1]
    n1 = word[3] >> 16 or 16
    ranks = 0 if not word[13] & T.PAWN_PAIRS else word[13] >> 9 & 7 or PP.ALL_RANKS
    at = 64

    def take(kind, *shape):
        nonlocal at
        n = int(np.prod(shape))
        a = np.frombuffer(data, kind, n, at).astype(np.int64).reshape(shape)
        at += n * np.dtype(kind).itemsize
        return a
    p = dict(ft_w=take("i1", inputs * 768, hidden), ft_b=take("<i2", hidden), scale=word[12])
    parts = [("l1_w", "i1", (n1, hidden)), ("l1_b", "<i4", (n1,)), ("l2_w", "i1", (T.L2, 2 * n1)), ("l2_b", "<i4", (T.L2,)),
             ("l3_w", "<i2", (T.L2,)), ("l3_b", "<i4", ())]
    rows = [{name: take(kind, *shape) for name, kind, shape in parts} for _ in range(heads)]
    p.update({name: np.stack([r[name] for r in rows]) for name, _, _ in parts})
    p["th_w"] = take("i1", TH.FEATURES, k)
    if ranks:
        p["pp_w"] = take("i1", PP.features_count(ranks), k)
    assert at == len(data), f"{len(data)} bytes, {at} expected"
    return SimpleNamespace(hidden=hidden, king_buckets=list(data[20:52]), pawn_pairs=ranks), p


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("out")
    ap.add_argument("nets", nargs="+", metavar="NET [MEN NET ...]")
    ap.add_argument("--scale", type=float, nargs="+", metavar="F")
    ap.add_argument("--engine")
    ap.add_argument("--records", help="record file the 300 positions are drawn from")
    args = ap.parse_args()
    files, borders = args.nets[::2], [int(x) for x in args.nets[1::2]]
    if len(files) != len(borders) + 1 or len(files) > 4 or borders != sorted(set(borders)) or not all(3 <= b <= 31 for b in borders):
        sys.exit("networks and rising numbers of men (3 to 31) by turns, four networks at most")
    scales = args.scale or [1.0] * len(files)
    if len(scales) != len(files):
        sys.exit("--scale needs a number for each network")
    data = [bytearray(open(f, "rb").read()) for f in files]
    shape = lambda b: (bytes(b[:52]), bytes(b[56:64]), len(b))
    if any(shape(b) != shape(data[0]) for b in data) or any(data[0][58:60]):
        sys.exit("the files are not single networks of one shape")
    for b, f in zip(data, scales):
        b[52:56] = struct.pack("<I", round(struct.unpack("<I", b[52:56])[0] * f))
    nets = [read(bytes(b)) for b in data]
    word = struct.unpack("<I", data[0][56:60])[0]
    data[0][56:60] = struct.pack("<I", word | sum(b << (16 + 5 * i) for i, b in enumerate(borders)))
    with open(args.out, "wb") as f:
        f.write(b"".join(data))
    print(f"wrote {args.out}, {sum(map(len, data)):,} bytes")
    if args.engine:
        if not args.records:
            sys.exit("--engine needs --records")
        rows = np.memmap(args.records, np.uint8, "r").reshape(-1, T.RECORD)
        rows = np.array(rows[np.random.default_rng(1).choice(len(rows), 300, replace=False)])
        part = lambda r: sum(int(np.unpackbits(r[:8]).sum()) >= b for b in borders)
        # `verify_against_engine` with the network the board chooses.
        T.integer_eval = lambda net, p, r: T.integer_eval_sparse(*nets[part(r)], r)
        T.verify_against_engine(None, None, args.out, rows, args.engine)
        print("positions for each network:", *np.bincount([part(r) for r in rows], minlength=len(nets)))


if __name__ == "__main__":
    main()
