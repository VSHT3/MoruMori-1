"""Pawn-pair inputs (docs/threats-v2.md, src/pawn_pairs.rs), for train.py --pawn-pairs.

A pawn pair is two pawns of any colours at most one file apart. Each side sees
it flipped (Black) and mirrored (its king on files e-h) as the threats are,
without king buckets: the squares a' < b' of the view (ranks 2-7) and the
colours of the two pawns as the viewer sees them (0 own, 1 the opponent's).
372 square pairs x 4 colour combinations = 1,488 features, numbered as the
engine numbers them: 4 x the number of the square pair (in the order of a',
then b') + 2 x the colour on a' + the colour on b'.

In the trainer the pawn-pair rows are rows FEATURES + 1 + i of the threat
table `th_w` (after its padding row), found by threats.Finder after the
threats of the same view; `features` is the plain enumeration for one
position (integer_eval_sparse, and the check of the Finder).
"""

PAWN = 0
MID = ((1 << 64) - 1) & ~0xFF & ~(0xFF << 56)  # ranks 2-7


def _near(sq):
    """Squares of ranks 2-7 at most one file from sq (itself excepted), as a bit set; 0 off ranks 2-7."""
    if not 8 <= sq < 56:
        return 0
    out = 0
    for s in range(8, 56):
        if s != sq and abs((s & 7) - (sq & 7)) <= 1:
            out |= 1 << s
    return out


NEAR = [_near(sq) for sq in range(64)]
# 4 x the number of each square pair (lower square first), both ways round; -1 where none.
NUMBER = [[-1] * 64 for _ in range(64)]
_next = 0
for _a in range(64):
    for _b in range(_a + 1, 64):
        if NEAR[_a] >> _b & 1:
            NUMBER[_a][_b] = NUMBER[_b][_a] = 4 * _next
            _next += 1
assert _next == 372
FEATURES = 4 * _next
assert FEATURES == 1_488
# At most 96 pairs in a view (16 pawns, at most 6 on a file); threats and
# pawn pairs together at most 240 (threats.MAX_ACTIVE covers both).
MAX_ACTIVE = 96


def index(persp, flip, a, colour_a, b, colour_b):
    """Feature of the pawns on a and b (absolute squares, colours 0 White 1 Black) for a view."""
    a, b = a ^ flip, b ^ flip
    ca, cb = colour_a ^ persp, colour_b ^ persp
    colours = ca << 1 | cb if a < b else cb << 1 | ca
    base = NUMBER[a][b]
    assert base >= 0
    return base + colours


def pairs(board):
    """Every pawn pair of a board {square: piece code}, as (a, colour, b, colour) with a < b."""
    pawns = sorted(sq for sq, piece in board.items() if piece % 6 == PAWN and MID >> sq & 1)
    return [(a, board[a] // 6, b, board[b] // 6) for i, a in enumerate(pawns) for b in pawns[i + 1:]
            if NEAR[a] >> b & 1]


def features(board, persp, king):
    """The active pawn-pair features of one view, plain Python (0..FEATURES)."""
    k = king ^ (persp * 56)
    flip = persp * 56 ^ (7 if (k & 7) >= 4 else 0)
    return [index(persp, flip, *p) for p in pairs(board)]
