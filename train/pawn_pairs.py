"""Pawn-pair inputs (docs/threats-v2.md, src/pawn_pairs.rs), for train.py --pawn-pairs.

A pawn pair is two pawns of any colours at most one file and at most R ranks
apart (--pair-ranks R, 1-5; 5 is any two ranks of 2-7). Each side sees it
flipped (Black) and mirrored (its king on files e-h) as the threats are,
without king buckets: the squares a' < b' of the view (ranks 2-7) and the
colours of the two pawns as the viewer sees them (0 own, 1 the opponent's).
For R = 5 372 square pairs x 4 colour combinations = 1,488 features, for
R = 2 240 x 4 = 960, numbered as the engine numbers them: 4 x the number of
the square pair (in the order of a', then b') + 2 x the colour on a' + the
colour on b'.

In the trainer the pawn-pair rows are rows FEATURES + 1 + i of the threat
table `th_w` (after its padding row), found by threats.Finder after the
threats of the same view; `features` is the plain enumeration for one
position (integer_eval_sparse, and the check of the Finder).
"""

PAWN = 0
MID = ((1 << 64) - 1) & ~0xFF & ~(0xFF << 56)  # ranks 2-7
ALL_RANKS = 5  # ranks 2-7 are at most 5 apart: every pair


def _near(sq, ranks):
    """Squares of ranks 2-7 at most one file and `ranks` ranks from sq (itself excepted), as a bit set."""
    if not 8 <= sq < 56:
        return 0
    out = 0
    for s in range(8, 56):
        if s != sq and abs((s & 7) - (sq & 7)) <= 1 and abs((s >> 3) - (sq >> 3)) <= ranks:
            out |= 1 << s
    return out


def square_pairs(ranks):
    """Pairs of squares per view: per file those 1..ranks apart, per two neighbouring files twice that plus 6."""
    same = sum(6 - d for d in range(1, ranks + 1))
    return 8 * same + 7 * (6 + 2 * same)


def features_count(ranks):
    return 4 * square_pairs(ranks)


assert [features_count(r) for r in range(1, 6)] == [608, 960, 1224, 1400, 1488]


def ranks_of(rows):
    """The rank distance whose feature count is `rows`."""
    (r,) = [r for r in range(1, 6) if features_count(r) == rows]
    return r


def _tables(ranks):
    near = [_near(sq, ranks) for sq in range(64)]
    # 4 x the number of each square pair (lower square first), both ways round; -1 where none.
    number = [[-1] * 64 for _ in range(64)]
    n = 0
    for a in range(64):
        for b in range(a + 1, 64):
            if near[a] >> b & 1:
                number[a][b] = number[b][a] = 4 * n
                n += 1
    assert n == square_pairs(ranks)
    return near, number


TABLES = {r: _tables(r) for r in range(1, 6)}
# At most 96 pairs in a view (16 pawns, at most 6 on a file); threats and
# pawn pairs together at most 240 (threats.MAX_ACTIVE covers both).
MAX_ACTIVE = 96


def number_table(ranks):
    return TABLES[ranks][1]


def index(persp, flip, a, colour_a, b, colour_b, ranks=ALL_RANKS):
    """Feature of the pawns on a and b (absolute squares, colours 0 White 1 Black) for a view."""
    a, b = a ^ flip, b ^ flip
    ca, cb = colour_a ^ persp, colour_b ^ persp
    colours = ca << 1 | cb if a < b else cb << 1 | ca
    base = TABLES[ranks][1][a][b]
    assert base >= 0
    return base + colours


def pairs(board, ranks=ALL_RANKS):
    """Every pawn pair of a board {square: piece code}, as (a, colour, b, colour) with a < b."""
    near = TABLES[ranks][0]
    pawns = sorted(sq for sq, piece in board.items() if piece % 6 == PAWN and MID >> sq & 1)
    return [(a, board[a] // 6, b, board[b] // 6) for i, a in enumerate(pawns) for b in pawns[i + 1:]
            if near[a] >> b & 1]


def features(board, persp, king, ranks=ALL_RANKS):
    """The active pawn-pair features of one view, plain Python (0..features_count(ranks))."""
    k = king ^ (persp * 56)
    flip = persp * 56 ^ (7 if (k & 7) >= 4 else 0)
    return [index(persp, flip, *p, ranks) for p in pairs(board, ranks)]
