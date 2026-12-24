"""Passed-pawn inputs (src/passers.rs), for train.py --passers, on top of the pawn pairs.

A passed pawn has no pawn of the other side in front of it on its own file or
the two next to it. Each has two features in each view: its square with that
of the viewer's king, and its square with that of the other king. The view is
the threats' (flipped for Black, mirrored when its king is on files e-h, no
king buckets), so the viewer's king has 32 squares: per colour of pawn (the
viewer's own first) 48 x 32 features with that king, then 48 x 64 with the
other, 9,216 in all.

In the trainer their rows follow the pawn pairs' in the threat table `th_w`,
found by threats.Finder after the pawn pairs of the same view; `features` is
the plain enumeration for one position.
"""

PAWN, KING = 0, 5
SIDE = 48 * (32 + 64)
FEATURES = 2 * SIDE
# Two for each of 16 pawns.
MAX_ACTIVE = 32


def passed(board):
    """The passed pawns of a board {square: piece code}, as (square, colour 0 White 1 Black)."""
    pawns = [(sq, piece // 6) for sq, piece in board.items() if piece % 6 == PAWN and 8 <= sq < 56]
    ahead = lambda sq, colour, t: t >> 3 > sq >> 3 if colour == 0 else t >> 3 < sq >> 3
    return [(sq, colour) for sq, colour in pawns
            if not any(c != colour and ahead(sq, colour, t) and abs((t & 7) - (sq & 7)) <= 1 for t, c in pawns)]


def index(persp, flip, sq, colour, side, king):
    """Feature of the passed pawn on sq with the king of `side` on `king` (absolute squares) for a view."""
    base = (colour ^ persp) * SIDE
    pawn, king = (sq ^ flip) - 8, king ^ flip
    if side == persp:
        return base + pawn * 32 + (king >> 3) * 4 + (king & 7)
    return base + 48 * 32 + pawn * 64 + king


def features(board, persp, king):
    """The active passed-pawn features of one view, plain Python (0..FEATURES)."""
    k = king ^ (persp * 56)
    flip = persp * 56 ^ (7 if (k & 7) >= 4 else 0)
    kings = {piece // 6: sq for sq, piece in board.items() if piece % 6 == KING}
    return [index(persp, flip, sq, colour, side, kings[side]) for sq, colour in passed(board) for side in (0, 1)]
