#!/usr/bin/env python3
"""Joins networks of one shape into one file; the men on the board, and if
wanted the queens and rooks, choose which of them answers (docs/netformat.md, "Who answers").

  train/join_nets.py OUT.nnue FEW.nnue 22 MANY.nnue [--scale 1 0.95] [--engine E --records FILE.bin]
  train/join_nets.py OUT.nnue WITH.nnue 2-21q WITHOUT.nnue 2-21n MANY.nnue 22-32

A number between two networks is the least men on the board for the second. A
span after each says which men it answers for, both ends included: q only with a
queen on the board, no matter whose, n only without; and of the boards without
one, r only those with a rook, m only those without (minor pieces and pawns).
Every board needs exactly one network. Each keeps its own king buckets and output layers (own_drawers.py).
Spans, or a network with output layers of its own, make a file with tables.
--scale multiplies what each of them says (its output scale, nothing else
about it changes). With --engine, a build that bundles or loads such a file,
the engine must give the trainer's integers on 300 positions of FILE.bin, as
`train.py` asks of a single network: as many for each network, half of them
with the fewest or the most men it answers for. The file has all rows, also if
one it is made of was in the lean form; with --lean it has that form itself
(train/lean_file.py, docs/netformat.md), and the engine is asked about that file.

Piece rows that no training has touched are set to zero, and it says so: a
refill of dead pairs (train.py --revive) nudges every weight a little, those too.
They are the pawns on the first and last rank, of which the engine reads the
rooks that may still castle (docs/netformat.md, "Castling rights"): in a network
trained without the rights that noise would count as knowledge of them.

A network may have the rows of material.py behind its pawn pairs' and another of the
same file not.
"""
import argparse
import re
import struct
import sys
from types import SimpleNamespace

import numpy as np

import material as MT
import own_drawers as OD
import pawn_pairs as PP
import threats as TH
import train as T
from lean_file import make_lean, to_full


def read(data):
    """A format 3 file with threat rows as `train.integer_eval_sparse` takes it: (net, integers)."""
    word = struct.unpack("<15I", data[4:64])
    assert data[:4] == T.MAGIC and word[0] == T.SPARSE_VERSION and word[13] & 0xFF == T.THREAT_SET, "needs format 3 with threat rows"
    hidden, inputs, heads, k = word[1], word[2], word[3] & 0xFFFF, word[14] or word[1]
    n1 = word[3] >> 16 or 16
    ranks = 0 if not word[13] & T.PAWN_PAIRS else word[13] >> 9 & 7 or PP.ALL_RANKS
    material = bool(word[13] & OD.HAS_MATERIAL)
    front = OD.read_front(data)
    at = front.size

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
        p["pp_w"] = take("i1", PP.features_count(ranks) + material * MT.FEATURES, k)
    assert at == len(data), f"{len(data)} bytes, {at} expected"
    return SimpleNamespace(hidden=hidden, king_buckets=front.king, heads=front.heads, pawn_pairs=ranks, material=material), p


# Pawns on the first and last rank in a view's 768 piece rows: those that stand for rooks that may castle, in the
# corners and, in Chess960 only, between them; and those that nothing ever asks.
CORNERS = [0, 7, 384 + 56, 384 + 63]
BETWEEN = [r for r in T.CASTLING_ROWS if r not in CORNERS]
NOBODYS = [*range(56, 64), *range(384, 384 + 8)]
# Of 255. A refill leaves 1 or 2; 400 steps of training with the rights gave the corners 21.
NOISE = 8


def clear_free_rows(name, net, front):
    """Sets the piece rows of `net` (a bytearray) to zero that hold noise and no training, and says what it found."""
    hidden, inputs = struct.unpack("<2I", net[8:16])
    rows = np.frombuffer(net, np.int8, inputs * 768 * hidden, front.size).reshape(inputs, 768, hidden)
    most = lambda which: int(np.abs(rows[:, which].astype(np.int16)).max())
    corners, between = most(CORNERS), most(BETWEEN)
    clear = NOBODYS + (BETWEEN if between < NOISE else []) + (CORNERS if corners < NOISE else [])
    found = max((most([r]) for r in clear), default=0)
    if found:
        rows[:, clear] = 0
        print(f"*** {name}: NOISE of up to {found} of 255 in {len(clear)} piece rows that no training touched: SET TO ZERO")
    print(f"{name}: {f'sees the castling rights (weights up to {corners} of 255)' if corners >= NOISE else 'does not see the castling rights'}"
          + (f", also those of Chess960 (up to {between})" if between >= NOISE else ""))


def spans(args):
    """(files, [(networks, least men, most men, number in OD.KINDS)], borders or None) of the command line."""
    files, between = args[::2], args[1::2]
    if len(between) == len(files):
        found = [re.fullmatch(r"(\d+)-(\d+)([qnmr]?)", s) for s in between]
        if not all(found):
            sys.exit("after each network the men it answers for, such as 2-21, 2-21q, 2-21n, 2-21r or 2-21m")
        return files, [(len(files), int(m[1]), int(m[2]), " qnmr".index(m[3] or " ")) for m in found], None
    borders = [int(x) for x in between]
    if len(files) > 4 or borders != sorted(set(borders)) or not all(3 <= b <= 31 for b in borders):
        sys.exit("networks and rising numbers of men (3 to 31) by turns, four networks at most")
    return files, [(len(files), a, b - 1, 0) for a, b in zip([2, *borders], [*borders, OD.MEN])], borders


def rows_for(rows, who, answers, count, rng):
    """`count` records, as many for each network, half of them at the ends of its span."""
    men = np.unpackbits(rows[:, :8], axis=1).sum(1)
    code = np.stack((rows[:, 8:24] & 15, rows[:, 8:24] >> 4), 2).reshape(len(rows), 32)
    queen, rook = (((code % 6 == kind) & (np.arange(32) < men[:, None])).any(1) for kind in (4, 3))
    part = np.array(who)[np.where(queen, 2, rook), men]
    out = []
    for i, (_, least, most, _) in enumerate(answers):
        own, n = rng.permutation(np.flatnonzero(part == i)), count // len(answers)
        edge = own[np.isin(men[own], (least, most))][: n // 2]
        out.append(np.concatenate((edge, own[~np.isin(own, edge)][: n - len(edge)])))
    print("positions for each network:", *map(len, out))
    take = np.concatenate(out)
    return rows[take], part[take]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("out")
    ap.add_argument("nets", nargs="+", metavar="NET [MEN NET ...] or NET SPAN ...")
    ap.add_argument("--scale", type=float, nargs="+", metavar="F")
    ap.add_argument("--lean", action="store_true", help="without the rows that no board can ask")
    ap.add_argument("--engine")
    ap.add_argument("--records", help="record file the 300 positions are drawn from")
    args = ap.parse_args()
    files, answers, borders = spans(args.nets)
    who = OD.who_answers(answers)
    scales = args.scale or [1.0] * len(files)
    if len(scales) != len(files):
        sys.exit("--scale needs a number for each network")
    data = [bytearray(to_full(open(f, "rb").read())) for f in files]
    fronts = [OD.read_front(b) for b in data]
    # Word 13 without the tables' bit and that of the rows of material.py, and the size without both.
    material = lambda b: b[57] << 8 & OD.HAS_MATERIAL and MT.FEATURES * (struct.unpack("<I", b[60:64])[0] or struct.unpack("<I", b[8:12])[0])
    shape = lambda b, f: (bytes(b[:20]), struct.unpack("<2I", b[56:64])[0] & ~(OD.HAS_TABLE | OD.HAS_MATERIAL), bytes(b[60:64]), len(b) - f.size - material(b))
    if any(shape(b, f) != shape(data[0], fronts[0]) for b, f in zip(data, fronts)) or any(f.answers and f.answers[0] != 1 for f in fronts) \
            or any(data[0][58:60]):
        sys.exit("the files are not single networks of one shape")
    for name, b, f in zip(files, data, fronts):
        clear_free_rows(name.rsplit("/", 1)[-1], b, f)
    for b, f in zip(data, scales):
        b[52:56] = struct.pack("<I", round(struct.unpack("<I", b[52:56])[0] * f))
    nets = [read(bytes(b)) for b in data]
    if borders is not None and all(f.heads == OD.OLD_HEADS for f in fronts) and len({material(b) for b in data}) == 1:
        # As before there were tables: the borders in the first header.
        data = [OD.front(b, f.king, f.heads) + b[f.size:] for b, f in zip(data, fronts)]
        word = struct.unpack("<I", data[0][56:60])[0] | sum(b << (16 + 5 * i) for i, b in enumerate(borders))
        data[0] = data[0][:56] + struct.pack("<I", word) + data[0][60:]
    else:
        data = [OD.front(b, f.king, f.heads, a) + b[f.size:] for b, f, a in zip(data, fronts, answers)]
    out = OD.together(data)
    if args.lean:
        out = make_lean(out)
    with open(args.out, "wb") as f:
        f.write(out)
    print(f"wrote {args.out}, {len(out):,} bytes")
    if args.engine:
        if not args.records:
            sys.exit("--engine needs --records")
        rows = np.memmap(args.records, np.uint8, "r").reshape(-1, T.RECORD)
        rng = np.random.default_rng(1)
        rows = np.array(rows[np.sort(rng.choice(len(rows), min(len(rows), 300_000), replace=False))])
        rows, part = rows_for(T.move_rights(rows, T.knows_rights(args.records)), who, answers, 300, rng)
        part = {bytes(r): i for r, i in zip(rows, part)}
        # `verify_against_engine` with the network the board chooses.
        T.integer_eval = lambda net, p, r: T.integer_eval_sparse(*nets[part[bytes(r)]], r)
        T.verify_against_engine(None, None, args.out, rows, args.engine)


if __name__ == "__main__":
    main()
