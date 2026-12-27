"""The rows behind the pawn pairs' of a network that has bit 14 in header word 13: material, and the squares about the kings.

docs/netformat.md says what each means; src/kings.rs is the engine's side. Here they are found square by square in plain
Python, for the integer check (train.integer_accumulators) and for the lean form of a file. A board is {square: piece code}.
"""
import numpy as np

KINDS = 72
MATERIAL = KINDS * KINDS + 81
CODES = 36
AROUND = [(ahead, aside) for ahead in range(-2, 3) for aside in range(-2, 3) if (ahead, aside) != (0, 0)]
FEATURES = MATERIAL + 2 * len(AROUND) * CODES
PAWN, KNIGHT, BISHOP, ROOK, QUEEN, KING = range(6)
STRAIGHT, DIAGONAL = [(1, 0), (-1, 0), (0, 1), (0, -1)], [(1, 1), (1, -1), (-1, 1), (-1, -1)]
LEAPS = [(a, b) for a in (-2, -1, 1, 2) for b in (-2, -1, 1, 2) if abs(a) != abs(b)]
WAYS = {KNIGHT: LEAPS, BISHOP: DIAGONAL, ROOK: STRAIGHT, QUEEN: STRAIGHT + DIAGONAL, KING: STRAIGHT + DIAGONAL}


def attacked(board):
    """square -> the piece codes that attack it, each man as far as the first other."""
    out = {}
    for at, piece in board.items():
        kind = piece % 6
        for dr, df in WAYS.get(kind) or [(1 if piece < 6 else -1, side) for side in (-1, 1)]:
            r, f = (at >> 3) + dr, (at & 7) + df
            while 0 <= r < 8 and 0 <= f < 8:
                out.setdefault(r * 8 + f, []).append(piece)
                if kind not in (BISHOP, ROOK, QUEEN) or r * 8 + f in board:
                    break
                r, f = r + dr, f + df
    return out


def features(board, persp, king):
    """The active rows of one view, whose king stands on `king`."""
    mirrored = (king & 7) >= 4
    flip = persp * 56 ^ (7 if mirrored else 0)
    kinds, pawns = [], []
    for side in (persp, persp ^ 1):
        own = [(sq ^ flip, piece % 6) for sq, piece in board.items() if piece // 6 == side]
        count = lambda kind: sum(k == kind for _, k in own)
        shades = {(sq >> 3) + (sq & 7) & 1 for sq, k in own if k == BISHOP}  # 1: a light square of the view
        kinds.append(((min(count(KNIGHT), 2) * 4 + (1 in shades) + 2 * (0 in shades)) * 3 + min(count(ROOK), 2)) * 2 + min(count(QUEEN), 1))
        pawns.append(count(PAWN))
    out = [kinds[0] * KINDS + kinds[1], KINDS * KINDS + pawns[0] * 9 + pawns[1]]
    hit = attacked(board)
    for at, piece in board.items():
        if piece % 6 != KING:
            continue
        side = piece // 6
        for place, (ahead, aside) in enumerate(AROUND):
            r, f = (at >> 3) + (-ahead if side else ahead), (at & 7) + (-aside if mirrored else aside)
            if not (0 <= r < 8 and 0 <= f < 8):
                continue
            men = hit.get(r * 8 + f, [])
            foes = [p % 6 for p in men if p // 6 != side]
            if foes:
                guards = sum(p // 6 == side and p % 6 != KING for p in men)
                there = board.get(r * 8 + f)
                man = 0 if there is None else 1 if there // 6 == side else 2
                how = 2 * (len(foes) > 1) + (QUEEN in foes)
                out.append(MATERIAL + ((side ^ persp) * len(AROUND) + place) * CODES + how * 9 + min(guards, 2) * 3 + man)
    return out


def asked(boards):
    """Which rows some board of a network has, by the kinds of board it answers for (own_drawers.KINDS)."""
    kind = np.arange(KINDS)
    there = ((kind % 2 == 0) | (2 in boards)) & ((kind % 6 < 2) | (1 in boards or 2 in boards))
    rows = np.concatenate((np.outer(there, there).reshape(-1), np.ones(FEATURES - KINDS * KINDS, bool)))
    assert len(rows) == FEATURES
    return rows
