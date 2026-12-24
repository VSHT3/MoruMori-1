"""Passed-pawn inputs (src/passers.rs), for train.py --passers, on top of the pawn pairs.

A passed pawn has no pawn of the other side in front of it on its own file or
the two next to it. Each has one feature in a view: its square and a code of
seven bits. The way (0-3): 1 a man of its own side in front of it, 2 one of the
other side, 3 every square to the last rank empty, 0 otherwise. The guard (0-1):
a pawn of its side guards it. The rooks on its file (0-15): 1 its side's behind
it, 2 the other's behind it, 4 and 8 before it. The view is the threats'
(flipped for Black, mirrored when its king is on files e-h, no king buckets).

    feature = ((colour, 0 the viewer's) x 48 + square' - 8) x 128 + (way x 2 + guard) x 16 + rooks

12,288 in all. In the trainer their rows follow the pawn pairs' in the threat
table `th_w`, found by threats.Finder after the pawn pairs of the same view;
`features` is the plain enumeration for one position.
"""

PAWN, ROOK = 0, 3
CODES = 4 * 2 * 16
FEATURES = 2 * 48 * CODES


def passed(board):
    """The passed pawns of a board {square: piece code}, as (square, colour 0 White 1 Black)."""
    pawns = [(sq, piece // 6) for sq, piece in board.items() if piece % 6 == PAWN and 8 <= sq < 56]
    ahead = lambda sq, colour, t: t >> 3 > sq >> 3 if colour == 0 else t >> 3 < sq >> 3
    return [(sq, colour) for sq, colour in pawns
            if not any(c != colour and ahead(sq, colour, t) and abs((t & 7) - (sq & 7)) <= 1 for t, c in pawns)]


def code(board, sq, colour):
    """The seven bits of the passed pawn of `colour` on sq."""
    up = 1 if colour == 0 else -1
    file, rank = sq & 7, sq >> 3
    ahead = [r * 8 + file for r in range(rank + up, 8 if up > 0 else -1, up)]
    behind = [r * 8 + file for r in range(rank - up, -1 if up > 0 else 8, -up)]
    if ahead[0] in board:
        way = 1 if board[ahead[0]] // 6 == colour else 2
    else:
        way = 0 if any(s in board for s in ahead) else 3
    guard = any(0 <= f < 8 and board.get((rank - up) * 8 + f) == colour * 6 + PAWN for f in (file - 1, file + 1))
    rook = lambda squares, c: any(board.get(s) == c * 6 + ROOK for s in squares)
    rooks = (rook(behind, colour) + 2 * rook(behind, 1 - colour) + 4 * rook(ahead, colour) + 8 * rook(ahead, 1 - colour))
    return (way * 2 + guard) * 16 + rooks


def features(board, persp, king):
    """The active passed-pawn features of one view, plain Python (0..FEATURES)."""
    k = king ^ (persp * 56)
    flip = persp * 56 ^ (7 if (k & 7) >= 4 else 0)
    return [((colour ^ persp) * 48 + (sq ^ flip) - 8) * CODES + code(board, sq, colour) for sq, colour in passed(board)]
