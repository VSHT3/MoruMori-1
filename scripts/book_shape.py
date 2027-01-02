#!/usr/bin/env python3
"""What the positions of an opening book look like, counted: scripts/book_shape.py BOOK.epd ...

Per side: minor pieces that have left home, centre pawns (d, e) moved or gone,
castled kings; per position: plies, pawns gone and pieces gone, and how the
lines spread: different pawn skeletons, and the share of the commonest one.
Plies are read from the counters, where the lines have them. Only shows; no
book is made to fit these numbers.
"""
import collections
import sys


def look(fen):
    ranks, stm, rights = fen.split()[:3]
    fields = fen.split()
    board = {}
    for r, row in enumerate(ranks.split("/")):
        f = 0
        for ch in row:
            if ch.isdigit():
                f += int(ch)
            else:
                board["abcdefgh"[f] + str(8 - r)] = ch
                f += 1
    out = collections.Counter()
    for white in (True, False):
        own = (lambda c: c) if white else str.lower
        home, second = ("1", "2") if white else ("8", "7")
        at_home = sum(board.get(f + home) == own(p) for f, p in zip("bgcf", "NNBB"))
        out["minors out"] += sum(board_piece == own(p) for board_piece in board.values() for p in "NB") - at_home
        out["centre pawns"] += sum(board.get(f + second) != own("P") for f in "de")
        king = next(sq for sq, p in board.items() if p == own("K"))
        # On the wing with no rook of his between him and the corner.
        for wing, corner in (("gh", "fgh"), ("abc", "abc")):
            outer = [f for f in corner if (f > king[0] if wing == "gh" else f < king[0])]
            if king[0] in wing and king[1] == home and all(board.get(f + home) != own("R") for f in outer):
                out["castled"] += 1
    men = "".join(board.values())
    pawns = men.lower().count("p")
    out["pawns gone"] = 16 - pawns
    out["pieces gone"] = 16 - (len(men) - pawns)
    out["rights"] = 0 if rights == "-" else len(rights)
    plies = 2 * int(fields[5]) - 2 + (stm == "b") if len(fields) > 5 and fields[5].isdigit() else None
    return out, plies, tuple(sorted(sq + p for sq, p in board.items() if p in "Pp")), stm


for path in sys.argv[1:]:
    fens = [line.split(";")[0] for line in open(path) if line.strip()]
    looks = [look(f) for f in fens]
    n = len(looks)
    total = sum((out for out, *_ in looks), collections.Counter())
    plies = [p for _, p, *_ in looks if p is not None]
    skeletons = collections.Counter(s for _, _, s, _ in looks)
    print(f"{path}: {n} positions")
    print(f"  a side: minor pieces out {total['minors out'] / 2 / n:.2f}, centre pawns moved {total['centre pawns'] / 2 / n:.2f}, "
          f"castled {100 * total['castled'] / 2 / n:.1f}%, rights to castle {total['rights'] / 2 / n:.2f} of 2")
    print(f"  a position: pawns gone {total['pawns gone'] / n:.2f}, pieces gone {total['pieces gone'] / n:.2f}, "
          f"Black to move {100 * sum(l[3] == 'b' for l in looks) / n:.1f}%")
    if plies:
        print(f"  plies: mean {sum(plies) / n:.1f}, {min(plies)} to {max(plies)}")
    print(f"  pawn skeletons: {len(skeletons)} different, the commonest {100 * skeletons.most_common(1)[0][1] / n:.1f}%")
