#!/usr/bin/env python3
"""Maps of its own for a network: which king bucket and which output layers it asks for a board.

    train/own_drawers.py IN.nnue OUT.nnue few many     # a file with two networks, a name for each
    train/own_drawers.py IN.pt OUT.pt few [--open]     # weights for a last stage, train.py --resume OUT.pt
    train/own_drawers.py IN.pt OUT.pt many --rights bucket|rows   # the same, and it learns to see the castling rights

A network that is asked about part of the game only never uses some of its
output layers. Maps of its own give all of them work. Every new set of output
layers (and every new king bucket) starts as a copy of the one that its boards
asked before, so the network says exactly what it said; then one last stage of
training lets the copies grow apart.

In a file the king buckets are bytes 20..52 of a network's header, and the
output layers stand in the table behind it with the boards that the network
answers for (docs/netformat.md, "Who answers"; src/answers.rs). In a .pt both
are the tensor "maps": train.py takes them from the weights it starts from, and
an older trainer refuses such weights.

--rights: a side that may still castle asks a king bucket of its own, which
`many` has free, since its kings never stand on the ranks of the last one
(those go to the bucket before it); or each right has a row of input weights.
The bucket starts as a copy of the one for d1 and e1 and the rows at zero. In
a file bytes 6 and 7 of the table say so, in a .pt the tensor "sees".
"""
import argparse
import struct
import sys
from pathlib import Path
from types import SimpleNamespace

HEADER, TABLE, HAS_TABLE = 64, 64, 1 << 12  # HAS_TABLE: in header word 13
MEN = 33  # 0 to 32
# Output layers by men, for a board without a queen and for one with at least
# one: four numbers of men share a set, as in every file without a table.
OLD_HEADS = [[min(max(men - 2, 0) // 4, 7) for men in range(MEN)]] * 2
# Boards by their heavy pieces: neither queen nor rook, a rook but no queen, a
# queen. For byte 4 of a table: its words, and which of these it means.
KINDS = [("", (0, 1, 2)), (" with a queen", (2,)), (" without a queen", (0, 1)),
         (" without queen and rook", (0,)), (" with a rook, without a queen", (1,))]
# train.py's layout for eight king buckets.
KING_8 = [0, 1, 2, 3] + [4, 4, 5, 5] + [6] * 8 + [7] * 16


def digits(without, queens):
    """Output layers for 2, 4, ..., 32 men without a queen on the board, then with one."""
    rows = [[int(c) for c in row.replace(" ", "")] for row in (without, queens)]
    assert all(len(row) == 16 for row in rows)
    return [[row[max(men - 2, 0) // 2] for men in range(MEN)] for row in rows]


def by_men(*least):
    """The same output layers with and without a queen: the least men of each set."""
    return [[sum(men >= a for a in least[1:]) for men in range(MEN)]] * 2


# name: (king buckets, output layers), chosen by what games and searches ask and
# by what a cut wins on held-out games: a little below ten men, nothing above
# (EXPERIMENTS.md, "Output layers of their own for the networks of a file"). A
# network that is asked about few or many men only answers for the others, whose
# rows it may learn too, with the nearest layers.
MAPS = {
    "few": (KING_8, by_men(2, 5, 6, 7, 8, 10, 14, 18)),
    # men:                   2 4  6 8  10 12  14 16  18 20  22 24 26 28 30 32
    "many": (KING_8, digits("00 00 00 00 00 003367",
                            "11 11 11 11 11 124567")),
    # Where queens choose the network: `few` with a queen on the board and
    # without, and of those without the boards that have no rook either.
    "few-with": (KING_8, by_men(2, 5, 6, 8, 10, 12, 14, 18)),
    "few-without": (KING_8, by_men(2, 5, 6, 7, 8, 10, 14, 18)),
    "few-bare": (KING_8, by_men(2, 4, 5, 6, 7, 10, 14, 18)),
}
# What each is asked about, where no file says it: least men, most men, number in `KINDS`.
ASKED = {"few": (2, 21, 0), "many": (22, 32, 0), "few-with": (2, 21, 1), "few-without": (2, 21, 2), "few-bare": (2, 21, 3)}


def describe(heads):
    """The output layers in words: which men, and whether queens count."""
    out = {}
    for men in range(2, MEN):
        a, b = heads[0][men], heads[1][men]
        for layers, queens in [(a, "")] if a == b else [(a, " without queens"), (b, " with")]:
            spans = out.setdefault((layers, queens), [])
            if spans and spans[-1][1] == men - 1:
                spans[-1][1] = men
            else:
                spans.append([men, men])
    return "; ".join(f"{layers}: {', '.join(f'{a}-{b}' for a, b in spans)}{queens}" for (layers, queens), spans in sorted(out.items()))


def front(header, king, heads, answers=None, rights=(0, 0)):
    """What stands before the weights: the 64 bytes of `header` with these king
    buckets and, if the output layers are not the old ones or `answers` = (networks in
    the file, least men, most men, number in `KINDS`) is given, the table behind it.
    `rights`: 1 + the king bucket of a side that may still castle, or 0; and 1 if
    rows of weights for the castling rights follow all others."""
    header = bytearray(header[:HEADER])
    header[20:52] = bytes(king)
    word = struct.unpack("<I", header[56:60])[0] & 0xFFFF & ~HAS_TABLE
    if answers is None and heads == OLD_HEADS and not any(rights):
        header[56:60] = struct.pack("<I", word)
        return bytes(header)
    header[56:60] = struct.pack("<I", word | HAS_TABLE)
    assert max(map(max, heads)) < 16
    # Version 1 wherever it can say it: one number for both kinds of board.
    by_queens = heads[0] != heads[1]
    both = [a | b << 4 for a, b in zip(*heads)] if by_queens else heads[0]
    count, least, most, kinds = answers or (1, 2, 32, 0)
    return bytes(header) + bytes([1 + by_queens, count, least, most, kinds, 0, *rights, *both]).ljust(TABLE, b"\0")


def read_front(net):
    """What the front of a network in a file says: size (bytes before the weights),
    king, heads, rights, and with a table answers as in `front`, else None."""
    word = struct.unpack("<I", net[56:60])[0]
    if not word & HAS_TABLE:
        return SimpleNamespace(size=HEADER, king=list(net[20:52]), heads=OLD_HEADS, answers=None, rights=(0, 0))
    table = net[HEADER: HEADER + TABLE]
    if len(table) != TABLE or table[0] not in (1, 2) or table[4] >= len(KINDS) or table[5] or table[7] > 1 or any(table[8 + MEN:]):
        sys.exit("a table behind the header that cannot be read")
    both = list(table[8: 8 + MEN])
    heads = [both, both] if table[0] == 1 else [[b & 15 for b in both], [b >> 4 for b in both]]
    return SimpleNamespace(size=HEADER + TABLE, king=list(net[20:52]), heads=heads, answers=tuple(table[1:5]), rights=tuple(table[6:8]))


def networks(data):
    """The networks of a file: [(bytes, their `read_front` with answers filled in)]."""
    if data[:4] != b"MGNA":
        sys.exit("not a network file")
    first = read_front(data)
    word = struct.unpack("<I", data[56:60])[0]
    borders = [2, *(word >> at & 31 for at in (16, 21, 26) if word >> at & 31), MEN]
    count = first.answers[0] if first.answers else len(borders) - 1
    if not count or len(data) % count:
        sys.exit(f"{len(data)} bytes are not {count} networks")
    size, out = len(data) // count, []
    for i in range(count):
        net = data[i * size: (i + 1) * size]
        own = read_front(net)
        own.answers = own.answers or (count, borders[i], borders[i + 1] - 1, 0)
        out.append((net, own))
    return out


def who_answers(answers):
    """[neither queen nor rook, a rook alone, a queen][men] -> which of these networks
    ([(count, least, most, number in `KINDS`)]); stops if a board has none or two."""
    words = [KINDS[i][0] for i in (3, 4, 1)]
    who = [[None] * MEN for _ in words]
    for i, (_, least, most, kinds) in enumerate(answers):
        for kind in KINDS[kinds][1]:
            for men in range(least, most + 1):
                if who[kind][men] is not None:
                    sys.exit(f"two networks answer for {men} men{words[kind]}")
                who[kind][men] = i
    for row, word in zip(who, words):
        if None in row[2:]:
            sys.exit(f"no network answers for {row.index(None, 2)} men{word}")
        row[:2] = [row[2]] * 2
    return who


def to_tensor(king, heads):
    """The maps as a .pt keeps them."""
    import torch
    return torch.tensor([*king, *heads[0], *heads[1]], dtype=torch.uint8)


def from_tensor(maps):
    maps = maps.tolist()
    return maps[:32], [maps[32: 32 + MEN], maps[32 + MEN:]]


def parents(old, new, count, name, forced):
    """For each of `count` buckets the old one it copies. `old` and `new` say for
    the same places which bucket they ask."""
    copies = list(range(count))
    for b in range(count):
        asked = [o for o, n in zip(old, new) if n == b]
        if len(set(asked)) > 1 and not forced:
            sys.exit(f"{name} {b} would take the place of {sorted(set(asked))}: not the same network (--not-same)")
        if asked:
            copies[b] = max(asked, key=asked.count)
    return copies


def copies(old_king, old_heads, name, answers, king_buckets, layers, forced):
    """The old king bucket and output layers that each new one of the map `name`
    copies, for a network with these `answers` (as in `front`)."""
    (king, heads), (_, least, most, kinds) = MAPS[name], answers
    if max(king) >= king_buckets or max(map(max, heads)) >= layers:
        sys.exit(f"the map '{name}' needs more king buckets or output layers than there are")
    boards = [(queen, men) for queen in sorted({kind // 2 for kind in KINDS[kinds][1]}) for men in range(least, most + 1)]
    from_king = parents(old_king, king, king_buckets, "king bucket", forced)
    from_head = parents([old_heads[q][m] for q, m in boards], [heads[q][m] for q, m in boards], layers, "output layers", forced)
    print(f"{name}, for {least} to {most} men{KINDS[kinds][0]}: output layers {describe(heads)}")
    print(f"  copies of {from_head}, king buckets of {from_king}")
    return from_king, from_head


def convert_file(data, names, forced):
    """The networks of a file (format 3), each with the map of its name."""
    nets = networks(data)
    if len(names) != len(nets):
        sys.exit(f"the file holds {len(nets)} network(s): a map for each, from {', '.join(MAPS)}")
    out = []
    for (net, own), name in zip(nets, names):
        version, hidden, inputs, layers = struct.unpack("<4I", net[4:20])
        if version != 3:
            sys.exit("not a network file of format 3")
        n1, layers = layers >> 16 or 16, layers & 0xFFFF
        king, head = copies(own.king, own.heads, name, own.answers, inputs, layers, forced)
        bucket = 768 * hidden
        size = n1 * hidden + 4 * n1 + 32 * 2 * n1 + 4 * 32 + 2 * 32 + 4  # HEAD_BYTES in src/nnue_sparse.rs
        a = own.size + inputs * bucket
        b = a + 2 * hidden
        out += [front(net, *MAPS[name], own.answers, own.rights), *(net[own.size + k * bucket: own.size + (k + 1) * bucket] for k in king), net[a:b],
                *(net[b + h * size: b + (h + 1) * size] for h in head), net[b + layers * size:]]
    return b"".join(out)


def convert_weights(state, name, asked, forced):
    """The weights of one network (a state_dict of train.SparseNet) with the map `name`."""
    import torch
    if "l1_w" not in state:
        sys.exit("needs the weights of a network of format 3 (--arch sparse)")
    layers = len(state["l3_b"])
    inputs = (len(state["ft_w"]) - 1) // 768
    if "maps" not in state and inputs != 8:
        sys.exit("needs eight king buckets")
    old = from_tensor(state["maps"]) if "maps" in state else (KING_8, OLD_HEADS)
    king, head = copies(*old, name, (1, *asked), inputs, layers, forced)
    out = dict(state)
    rows = state["ft_w"][: inputs * 768].reshape(inputs, 768, -1)
    out["ft_w"] = torch.cat((rows[king].reshape(inputs * 768, -1), state["ft_w"][inputs * 768:]))
    for part in ("l1_w", "l1_b", "l2_w", "l2_b", "l3_w", "l3_b", "score_w"):
        if part in state:
            t = state[part]
            out[part] = t.reshape(layers, -1)[head].reshape(t.shape).clone()
    out["maps"] = to_tensor(*MAPS[name])
    return out


def see_rights(state, form):
    """The weights of a network with maps of its own that from now on sees the castling rights, and says the same."""
    import torch
    king, heads = from_tensor(state["maps"])
    out, home = dict(state), king[3]  # d1 and, mirrored, e1
    if form == "rows":
        out["rt_w"], rights = torch.zeros(4, state["ft_w"].shape[1]), (0, 1)
    else:
        free = max(king)
        king = [min(b, free - 1) for b in king]
        rows = state["ft_w"][:-1].reshape(free + 1, 768, -1).clone()
        rows[free] = rows[home]
        out["ft_w"], rights = torch.cat((rows.reshape(-1, rows.shape[2]), state["ft_w"][-1:])), (free + 1, 0)
    out["maps"], out["sees"] = to_tensor(king, heads), torch.tensor(rights, dtype=torch.uint8)
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("source", help=".nnue, .pt or .ckpt")
    ap.add_argument("out")
    ap.add_argument("maps", nargs="+", choices=sorted(MAPS), metavar="MAP", help=", ".join(sorted(MAPS)))
    ap.add_argument("--open", action="store_true", help="with weights: output size back to 1, as before every last stage")
    ap.add_argument("--men", type=int, nargs=2, metavar=("LEAST", "MOST"),
                    help="with weights: the men the network will be asked about (few: 2 21, many: 22 32)")
    ap.add_argument("--not-same", action="store_true", help="allow a map that makes one bucket of several")
    ap.add_argument("--rights", choices=("bucket", "rows"), help="with weights: from now on it sees the castling rights")
    args = ap.parse_args()
    if Path(args.source).suffix == ".nnue":
        Path(args.out).write_bytes(convert_file(Path(args.source).read_bytes(), args.maps, args.not_same))
    else:
        import torch
        if len(args.maps) != 1:
            sys.exit("weights are one network: one map")
        state = torch.load(args.source, map_location="cpu")
        # Of a checkpoint only the network: the last stage has an optimizer of its own.
        state = convert_weights(state["net"] if "net" in state else state, args.maps[0], (*(args.men or ASKED[args.maps[0]][:2]), ASKED[args.maps[0]][2]),
                                args.not_same)
        if args.rights:
            state = see_rights(state, args.rights)
        if args.open:
            state["factor"] = torch.ones_like(state["factor"])
        torch.save(state, args.out)
    print(f"wrote {args.out}, {Path(args.out).stat().st_size:,} bytes")


if __name__ == "__main__":
    main()
