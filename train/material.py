"""Material inputs, on top of the pawn pairs (docs/netformat.md, "Material"; the engine's side is src/material.rs).

What men each side has, as ONE row of a view for the pieces and one for the pawns, so that the network can know a kind
of ending as such (rook against bishop and knight, bishops on unlike squares) and need not find it in sums of single men.
A side's kind: knights 0-2 (more count as 2), bishops 0 none, 1 on light squares, 2 on dark ones, 3 both, rooks 0-2, a queen or none:
72 kinds. Rows: own kind x 72 + the other's, 5,184; then own pawns x 9 + the other's, 81. The view is the threats'
(flipped for Black, mirrored when its king is on files e-h), light and dark are those of the view.
Where a network is trained with them (--material) the two rows stand behind the pawn pairs' in `th_w` and take a
view's first two slots.
"""

import numpy as np

KINDS = 72
FEATURES = KINDS * KINDS + 81


def features(board, persp, king):
    """The two active rows of one view, plain Python, for a board {square: piece code}."""
    k = king ^ (persp * 56)
    flip = persp * 56 ^ (7 if (k & 7) >= 4 else 0)
    kind, pawns = [0, 0], [0, 0]
    for side in (0, 1):
        men = [(sq ^ flip, p % 6) for sq, p in board.items() if p // 6 == side ^ persp]
        many = lambda piece, top: min(top, sum(p == piece for _, p in men))
        shades = {(sq >> 3) + (sq & 7) & 1 for sq, p in men if p == 2}
        kind[side] = ((many(1, 2) * 4 + (1 in shades) + 2 * (0 in shades)) * 3 + many(3, 2)) * 2 + many(4, 1)
        pawns[side] = many(0, 8)
    return [kind[0] * KINDS + kind[1], KINDS * KINDS + pawns[0] * 9 + pawns[1]]


def rows(sq, code, valid, kings):
    """The same for a batch on the card: [2 views, n, 2]."""
    import torch
    sq, code = sq.long(), torch.where(valid, code.long(), 12)
    shade = ((sq >> 3) + (sq & 7)) & 1
    kind, pawns = [], []
    for side in (0, 1):
        n = lambda piece: (code == side * 6 + piece).sum(1)
        on = lambda s: ((code == side * 6 + 2) & (shade == s)).any(1).long()
        # kind for a view that keeps the shades of the board, and for one that turns them round
        rest = lambda b: ((n(1).clamp(max=2) * 4 + b) * 3 + n(3).clamp(max=2)) * 2 + n(4).clamp(max=1)
        kind.append((rest(on(1) + 2 * on(0)), rest(on(0) + 2 * on(1))))
        pawns.append(n(0).clamp(max=8))
    out = []
    for persp in (0, 1):
        # Flipping ranks turns light into dark, mirroring files does so again.
        turned = ((kings[:, persp].long() & 7) >= 4) ^ (persp == 1)
        own, other = (torch.where(turned, kind[s][1], kind[s][0]) for s in (persp, persp ^ 1))
        out.append(torch.stack((own * KINDS + other, KINDS * KINDS + pawns[persp] * 9 + pawns[persp ^ 1]), 1))
    return torch.stack(out)


def asked(boards):
    """Which rows some board of a network has, by the kinds of board it answers for (own_drawers.KINDS)."""
    kind = np.arange(KINDS)
    there = ((kind % 2 == 0) | (2 in boards)) & ((kind % 6 < 2) | (1 in boards or 2 in boards))
    return np.concatenate((np.outer(there, there).reshape(-1), np.ones(FEATURES - KINDS * KINDS, bool)))
