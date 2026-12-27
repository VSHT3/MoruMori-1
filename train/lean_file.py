#!/usr/bin/env python3
"""The lean form of a network file: without the rows of weights that no board can ask.

  train/lean_file.py IN.nnue OUT.nnue [--engine ENGINE --records FILE.bin [--boards 100000]]
  train/lean_file.py IN.nnue OUT.nnue --full

Which rows these are follows from the rules of chess and from the boards that
each network of the file answers for, never from the weights
(docs/netformat.md, "The lean form"; src/threats.rs and src/nnue.rs have the
same rule). So every later network of the shape fits, and the trainer goes on
writing the full form. --full makes that form again, with zeros in those rows.

With --engine, a build for this file's networks must say the same of both files
on so many boards from our own games (FILE.bin, 32-byte records), as many for
each network as there are. Castling rights are left out of these boards: the
rows they need are never left out of a file.
"""
import argparse
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np

import material as MT
import own_drawers as OD
from own_drawers import LENGTH

PAWN, KNIGHT, BISHOP, ROOK, QUEEN, KING = range(6)
TARGETS = {PAWN: (KNIGHT, ROOK), KNIGHT: (PAWN, KNIGHT, BISHOP, ROOK, QUEEN), BISHOP: (PAWN, KNIGHT, BISHOP, ROOK),
           ROOK: (PAWN, KNIGHT, BISHOP, ROOK), QUEEN: (PAWN, KNIGHT, BISHOP, ROOK, QUEEN)}
THREATS = 59808


def reach(piece, own, sq):
    """The squares that a piece on `sq` attacks on an empty board, in rising order."""
    straight, diagonal = [(0, 1), (0, -1), (1, 0), (-1, 0)], [(1, 1), (1, -1), (-1, 1), (-1, -1)]
    steps = {PAWN: [(-1, 1), (1, 1)] if own else [(-1, -1), (1, -1)], KNIGHT: [(a, b) for a in (-2, -1, 1, 2) for b in (-2, -1, 1, 2) if abs(a) != abs(b)],
             BISHOP: diagonal, ROOK: straight, QUEEN: straight + diagonal}[piece]
    out = []
    for df, dr in steps if piece != PAWN or 8 <= sq < 56 else []:
        f, r = sq % 8 + df, sq // 8 + dr
        while 0 <= f < 8 and 0 <= r < 8:
            out.append(8 * r + f)
            if piece in (PAWN, KNIGHT):
                break
            f, r = f + df, r + dr
    return sorted(out)


def asked(king, kinds):
    """(piece rows, threat rows) that some board has, for a network with these
    king buckets that answers for the boards of `kinds` (a number in OD.KINDS)."""
    boards = OD.KINDS[kinds][1]
    gone = {p for p, there in ((QUEEN, 2 in boards), (ROOK, 1 in boards or 2 in boards)) if not there}
    pieces = np.ones((max(king) + 1, 2, 6, 64), bool)
    pieces[:, :, sorted(gone)] = False
    pieces[:, 0, KING] = False
    for i, bucket in enumerate(king):
        pieces[bucket, 0, KING, i // 4 * 8 + i % 4] = True
    threats = []
    for a in range(10):
        for v in range(10):
            piece, target = a % 5, v % 5
            if target in TARGETS[piece]:
                threats += [not {piece, target} & gone and not (target == PAWN and not 8 <= to < 56) and not (piece == target and to < sq)
                            for sq in range(64) for to in reach(piece, a < 5, sq)]
    assert len(threats) == THREATS
    return pieces.reshape(-1), np.array(threats)


def shape(net):
    """(hidden, king buckets, bytes of biases and layers, threat row width)."""
    version, hidden, inputs, layers = struct.unpack("<4I", net[4:20])
    word, width = struct.unpack("<2I", net[56:64])
    if version != 3 or word & 0xFF != 2:
        sys.exit("only a network of format 3 with threat rows has a lean form")
    n1 = layers >> 16 or 16
    return hidden, inputs, 2 * hidden + (layers & 0xFFFF) * (n1 * hidden + 4 * n1 + 32 * 2 * n1 + 4 * 32 + 2 * 32 + 4), width or hidden


def rows_of(net, front):
    """The rows that the lean form of `net` has, those of pieces, of threats and of material.py; king buckets that no
    square asks count too."""
    inputs = shape(net)[1]
    pieces, threats = asked(front.king, front.answers[3])
    more = np.tile(np.concatenate((np.zeros(384, bool), pieces[384:768])), inputs - len(pieces) // 768)
    more.reshape(-1, 768)[:, :320] = pieces[:320]
    material = net[57] << 8 & OD.HAS_MATERIAL
    return np.concatenate((pieces, more)), threats, MT.asked(OD.KINDS[front.answers[3]][1]) if material else np.zeros(0, bool)


def split(net, size, pieces, threats, material):
    """(piece rows, biases and layers, threat rows, pawn-pair rows, rows of material.py) of a network with so many rows."""
    hidden, _, layers, width = shape(net)
    a = np.frombuffer(net, np.uint8, offset=size)
    ends = [*np.cumsum([pieces * hidden, layers, threats * width]), len(a) - material * width]
    if ends[3] < ends[2]:
        sys.exit("the network is cut off")
    rows, middle, more, pairs, last = np.split(a, ends)
    return rows.reshape(-1, hidden), middle, more.reshape(-1, width), pairs, last.reshape(-1, width)


def to_lean(net, answers):
    """The lean form of one network, which answers for these boards (as in OD.front)."""
    own = OD.read_front(net)
    own.answers = answers
    front = bytearray(OD.front(net, own.king, own.heads, answers))
    asks = rows_of(net, own)
    rows, middle, more, pairs, last = split(net, own.size, *map(len, asks))
    lost = [int(r[~a].any(1).sum()) for r, a in zip((rows, more, last), asks)]
    body = rows[asks[0]].tobytes() + middle.tobytes() + more[asks[1]].tobytes() + pairs.tobytes() + last[asks[2]].tobytes()
    front[57] |= OD.IS_LEAN >> 8
    front[LENGTH: LENGTH + 4] = struct.pack("<I", len(front) + len(body))
    print(f"  {answers[1]} to {answers[2]} men{OD.KINDS[answers[3]][0]}: "
          + ", ".join(f"{a.sum():,} of {len(a):,} {name} rows" for a, name in zip(asks, ("piece", "threat", "material")) if len(a))
          + f"; of those left out {', '.join(f'{n:,}' for n in lost)} were not zero")
    return bytes(front) + body


def to_full(net):
    """The full form of one network in the lean one; any other as it is."""
    own = OD.read_front(net)
    if not own.lean:
        return net
    asks = rows_of(net, own)
    rows, middle, more, pairs, last = split(net, own.size, *(a.sum() for a in asks))
    whole = [np.zeros((len(a), r.shape[1]), np.uint8) for r, a in zip((rows, more, last), asks)]
    for w, a, r in zip(whole, asks, (rows, more, last)):
        w[a] = r
    return OD.front(net, own.king, own.heads, own.answers) + whole[0].tobytes() + middle.tobytes() + whole[1].tobytes() + pairs.tobytes() + whole[2].tobytes()


def make_lean(data):
    """The lean form of a network file, read back and compared: nothing but the
    rows that no board can ask may be missing."""
    nets = OD.networks(data)
    lean = b"".join(to_lean(net, own.answers) for net, own in nets)
    for (net, own), (back, _) in zip(nets, OD.networks(lean)):
        asks = rows_of(net, own)
        counts = [len(a) for a in asks]
        for a, b, kept in zip(split(net, own.size, *counts), split(back, OD.HEADER + OD.TABLE, *counts), (asks[0], ..., asks[1], ..., asks[2])):
            assert np.array_equal(a[kept], b[kept]) and (kept is ... or not b[~kept].any())
    return lean


def boards(path, who, networks, count, rng):
    """`count` records of a file as FENs, without castling rights: as many for
    each network as there are; and how many each got."""
    rows = np.memmap(path, np.uint8, "r").reshape(-1, 32)
    rows = np.array(rows[np.sort(rng.choice(len(rows), min(len(rows), 20 * count), replace=False))])
    men = np.unpackbits(rows[:, :8], axis=1).sum(1)
    code = np.stack((rows[:, 8:24] & 15, rows[:, 8:24] >> 4), 2).reshape(len(rows), 32)
    queen, rook = (((code % 6 == kind) & (np.arange(32) < men[:, None])).any(1) for kind in (QUEEN, ROOK))
    part = np.array(who)[np.where(queen, 2, rook), men]
    order = rng.permutation(len(rows))
    # The first of each network by turns, until there are enough.
    turn = np.empty(len(rows), int)
    for i in range(networks):
        own = order[part[order] == i]
        turn[own] = np.arange(len(own))
    take = np.sort(np.argsort(turn, kind="stable")[:count])
    squares = np.unpackbits(rows[take, :8], axis=1, bitorder="little").reshape(-1, 64)
    board = np.full((len(take), 64), 12)
    board[squares == 1] = code[take][np.arange(32) < men[take][:, None]]
    out = []
    for places, black in zip(board, rows[take, 27] & 1):
        text = "/".join("".join("PNBRQKpnbrqk."[p] for p in places[8 * r: 8 * r + 8]) for r in range(7, -1, -1))
        for n in range(8, 0, -1):
            text = text.replace("." * n, str(n))
        out.append(f"{text} {'wb'[black]} - - 0 1")
    return out, np.bincount(part[take], minlength=networks)


def evaluations(engine, path, fens):
    script = f"setoption name EvalFile value {path}\n" + "".join(f"position fen {fen}\neval\n" for fen in fens) + "quit\n"
    out = subprocess.run([engine], input=script, capture_output=True, text=True).stdout.splitlines()
    got = [line for line in out if line.startswith("network evaluation:")]
    if len(got) != len(fens):
        sys.exit(f"{engine} gave {len(got)} evaluations for {len(fens)} boards with {path}: {out[:5]}")
    return got


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("source")
    ap.add_argument("out")
    ap.add_argument("--full", action="store_true", help="the other way")
    ap.add_argument("--engine")
    ap.add_argument("--records", help="record file of our own the boards are drawn from")
    ap.add_argument("--boards", type=int, default=100_000)
    args = ap.parse_args()
    if bool(args.engine) != bool(args.records):
        sys.exit("--engine and --records go together")
    data = Path(args.source).read_bytes()
    nets = OD.networks(data)  # in the full form, whichever the file has
    full = (OD.front(net, own.king, own.heads, own.answers) + net[own.size:] for net, own in nets)
    out = OD.together(list(full)) if args.full else make_lean(data)
    with tempfile.NamedTemporaryFile(dir=Path(args.out).resolve().parent, delete=False) as f:
        f.write(out)
    try:
        if args.engine:
            who = OD.who_answers([own.answers for _, own in nets])
            fens, each = boards(args.records, who, len(nets), args.boards, np.random.default_rng(1))
            before, after = (evaluations(args.engine, Path(p).resolve(), fens) for p in (args.source, f.name))
            bad = [(fen, a, b) for fen, a, b in zip(fens, before, after) if a != b]
            if bad:
                sys.exit(f"{len(bad)} of {len(fens)} boards have another evaluation, the first: {bad[0]}")
            print(f"the engine says the same of both files on {len(fens):,} boards, {' + '.join(f'{n:,}' for n in each)} for the networks")
        Path(f.name).chmod(0o644)
        Path(f.name).replace(args.out)
    finally:
        Path(f.name).unlink(missing_ok=True)
    print(f"wrote {args.out}, {len(out):,} bytes ({args.source}: {len(data):,})")


if __name__ == "__main__":
    main()
