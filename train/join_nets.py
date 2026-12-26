#!/usr/bin/env python3
"""Joins two networks of one shape into the file of an engine that asks the
first about boards with up to 21 men and the second about the others
(docs/netformat.md, header word 13, bit 14; bit 15 with --by-root: the men at
the root of the search choose for its whole tree).

  train/join_nets.py FEW.nnue MANY.nnue OUT.nnue [--many-scale F] [--by-root] [--engine E --records FILE.bin]

--many-scale multiplies what the second network says (its output scale, so
nothing else about it changes). With --engine, a build that bundles or loads
such a file, the engine must give the trainer's integers on 300 positions of
FILE.bin, as `train.py` asks of a single network: those of FEW below 22 men,
those of MANY from there on.
"""
import argparse
import struct
import sys
from types import SimpleNamespace

import numpy as np

import pawn_pairs as PP
import threats as TH
import train as T

MANY = 22  # MANY in src/nnue.rs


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
    ap.add_argument("few")
    ap.add_argument("many")
    ap.add_argument("out")
    ap.add_argument("--many-scale", type=float, default=1.0, metavar="F")
    ap.add_argument("--by-root", action="store_true")
    ap.add_argument("--engine")
    ap.add_argument("--records", help="record file the 300 positions are drawn from")
    args = ap.parse_args()
    few, many = (bytearray(open(f, "rb").read()) for f in (args.few, args.many))
    same = lambda b: (bytes(b[:52]), bytes(b[56:64]), len(b))
    if same(few) != same(many) or few[57] >> 4:
        sys.exit("the two files are not single networks of one shape")
    many[52:56] = struct.pack("<I", round(struct.unpack("<I", many[52:56])[0] * args.many_scale))
    nets = [read(bytes(b)) for b in (few, many)]
    few[57] |= 0xC0 if args.by_root else 0x40
    with open(args.out, "wb") as f:
        f.write(few + many)
    print(f"wrote {args.out}, {len(few) + len(many):,} bytes")
    if args.engine:
        if not args.records:
            sys.exit("--engine needs --records")
        rows = np.memmap(args.records, np.uint8, "r").reshape(-1, T.RECORD)
        rows = np.array(rows[np.random.default_rng(1).choice(len(rows), 300, replace=False)])
        men = np.unpackbits(rows[:, :8], axis=1).sum(1)
        # `verify_against_engine` with the network the board chooses.
        ask_sparse = T.integer_eval_sparse
        T.integer_eval = lambda net, p, r: ask_sparse(*nets[int(np.unpackbits(r[:8]).sum()) >= MANY], r)
        T.verify_against_engine(None, None, args.out, rows, args.engine)
        print(f"{(men < MANY).sum()} of them with fewer than {MANY} men")


if __name__ == "__main__":
    main()
