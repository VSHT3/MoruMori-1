"""Threat inputs, version 2 (docs/threats-v2.md, src/threats.rs), for train.py --threats.

A threat is (attacker, its square, target, its square) where the target stands
on a square the attacker reaches (a slider: up to the first piece on each
line). No kings either way; pawns hit only knights and rooks; bishops and rooks
do not hit queens. Each side sees them flipped (Black) and mirrored (its king on
files e-h) like the piece inputs, without king buckets. The numbering is the
engine's (src/threats.rs): per (attacker, target) pair as the viewer sees them a
block of slots, the attacker's square, the place of the target's square among
those the attacker reaches on an empty board. Of two pieces of one type that
attack each other only the threat from the lower square of the view counts.

Two implementations: `Finder`, batched on the GPU from the 32-byte records,
and `features`, plain Python for one position (integer_eval_sparse, and the
check of the first against the second).
"""

import numpy as np
import torch

PAWN, KNIGHT, BISHOP, ROOK, QUEEN, KING = range(6)
EMPTY = 12
# Target types each attacker type may hit (bit set over types).
TARGETS = [1 << KNIGHT | 1 << ROOK, 0b11111, 0b01111, 0b01111, 0b11111, 0]
# Directions: 0-3 orthogonal (N, E, S, W), 4-7 diagonal (NE, SE, SW, NW).
DIRS = [(0, 1), (1, 0), (0, -1), (-1, 0), (1, 1), (1, -1), (-1, -1), (-1, 1)]
KNIGHT_STEPS = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)]


def _steps(sq, deltas, slide):
    f, r = sq & 7, sq >> 3
    out = 0
    for df, dr in deltas:
        nf, nr = f + df, r + dr
        while 0 <= nf < 8 and 0 <= nr < 8:
            out |= 1 << (nr * 8 + nf)
            if not slide:
                break
            nf, nr = nf + df, nr + dr
    return out


# Reach on an empty board in the view's orientation, per kind: 0 own pawn (up,
# from ranks 2-7), 1 opponent's pawn (down), 2 knight, 3 bishop, 4 rook, 5 queen.
PATTERN = [[0] * 64 for _ in range(6)]
for _sq in range(64):
    if 8 <= _sq < 56:
        PATTERN[0][_sq] = _steps(_sq, [(-1, 1), (1, 1)], False)
        PATTERN[1][_sq] = _steps(_sq, [(-1, -1), (1, -1)], False)
    PATTERN[2][_sq] = _steps(_sq, KNIGHT_STEPS, False)
    PATTERN[3][_sq] = _steps(_sq, DIRS[4:], True)
    PATTERN[4][_sq] = _steps(_sq, DIRS[:4], True)
    PATTERN[5][_sq] = _steps(_sq, DIRS, True)
BEFORE = [[0] * 65 for _ in range(6)]
for _k in range(6):
    for _sq in range(64):
        BEFORE[_k][_sq + 1] = BEFORE[_k][_sq] + bin(PATTERN[_k][_sq]).count("1")


def kind(a):
    """Pattern kind of an attacker as the view sees it (0-9: own pawn..queen, then the opponent's)."""
    return a // 5 if a % 5 == 0 else a % 5 + 1


PAIR_BASE = [[-1] * 10 for _ in range(10)]
FEATURES = 0
for _a in range(10):
    for _v in range(10):
        if TARGETS[_a % 5] >> (_v % 5) & 1:
            PAIR_BASE[_a][_v] = FEATURES
            FEATURES += BEFORE[kind(_a)][64]
assert FEATURES == 59_808
# Every view has at most 8 threats per piece and 30 pieces that are not kings.
MAX_ACTIVE = 256


def index(persp, flip, attacker, frm, target, to):
    """Feature of a threat (piece codes colour * 6 + type, absolute squares) for a view, or None."""
    at, tt = attacker % 6, target % 6
    a = ((attacker // 6) ^ persp) * 5 + at
    v = ((target // 6) ^ persp) * 5 + tt
    f, s = frm ^ flip, to ^ flip
    if at == tt and f > s:
        return None
    k = kind(a)
    return PAIR_BASE[a][v] + BEFORE[k][f] + bin(PATTERN[k][f] & ((1 << s) - 1)).count("1")


def threats(board):
    """Every threat of a board {square: piece code}, as (attacker, from, target, to)."""
    out = []
    occ = 0
    for sq in board:
        occ |= 1 << sq
    for frm, piece in board.items():
        pt, colour = piece % 6, piece // 6
        if pt == KING:
            continue
        if pt == PAWN:
            reach = _steps(frm, [(-1, 1), (1, 1)] if colour == 0 else [(-1, -1), (1, -1)], False)
        elif pt == KNIGHT:
            reach = PATTERN[2][frm]
        else:
            reach = 0
            dirs = DIRS[:4] if pt == ROOK else DIRS[4:] if pt == BISHOP else DIRS
            for df, dr in dirs:
                f, r = (frm & 7) + df, (frm >> 3) + dr
                while 0 <= f < 8 and 0 <= r < 8:
                    reach |= 1 << (r * 8 + f)
                    if occ >> (r * 8 + f) & 1:
                        break
                    f, r = f + df, r + dr
        for to in range(64):
            if reach >> to & 1 and to in board and TARGETS[pt] >> (board[to] % 6) & 1:
                out.append((piece, frm, board[to], to))
    return out


def view_flip(persp, king):
    """The square XOR of a side's view; `king` is that side's king square (absolute)."""
    k = king ^ (persp * 56)
    return persp * 56 ^ (7 if (k & 7) >= 4 else 0)


def features(board, persp, king):
    """The active threat features of one view, plain Python."""
    flip = view_flip(persp, king)
    return [i for i in (index(persp, flip, *t) for t in threats(board)) if i is not None]


def _ray_table():
    """Per square and direction the squares along it, nearest first, 64 past the edge."""
    t = np.full((65, 8, 7), 64, dtype=np.int64)
    for sq in range(64):
        for d, (df, dr) in enumerate(DIRS):
            f, r = (sq & 7) + df, (sq >> 3) + dr
            i = 0
            while 0 <= f < 8 and 0 <= r < 8:
                t[sq, d, i] = r * 8 + f
                f, r, i = f + df, r + dr, i + 1
    return t


def _leaper_table():
    """Per square 8 knight squares, then 2 squares a white pawn hits, 2 a black pawn hits; 64 where none."""
    t = np.full((65, 12), 64, dtype=np.int64)
    for sq in range(64):
        for i, (df, dr) in enumerate(KNIGHT_STEPS + [(-1, 1), (1, 1), (-1, -1), (1, -1)]):
            f, r = (sq & 7) + df, (sq >> 3) + dr
            if 0 <= f < 8 and 0 <= r < 8:
                t[sq, i] = r * 8 + f
    return t


class Finder:
    """The threat features of a batch of positions for both views, on the GPU.

    Fixed shapes, so that it compiles and records with the training step: per
    piece the first piece on each of 8 lines, 8 knight squares and 2 pawn
    squares (18 candidates); which of them are threats follows from the
    attacker's type and the target's. The features of a view are packed into
    `width` slots per position, padded with FEATURES; `overflow` marks a
    position with more (its list is cut, so the trainer leaves it out).
    """

    def __init__(self, device, width=64):
        self.width = width
        self.rays = torch.from_numpy(_ray_table()).to(device)
        self.leap = torch.from_numpy(_leaper_table()).to(device)
        # Which candidate an attacker type uses: lines 0-3 rook/queen, 4-7
        # bishop/queen, 8-15 knight, 16-17 pawn (of the right colour, below).
        use = np.zeros((6, 18), dtype=bool)
        use[ROOK, :4] = use[BISHOP, 4:8] = use[QUEEN, :8] = True
        use[KNIGHT, 8:16] = use[PAWN, 16:18] = True
        self.use = torch.from_numpy(use).to(device)
        elig = np.array([[a < 6 and t < KING and bool(TARGETS[a] >> t & 1) for t in range(7)] for a in range(7)])
        self.elig = torch.from_numpy(elig).to(device)  # type 6 = empty
        self.pair_base = torch.tensor(PAIR_BASE, device=device)
        self.kind = torch.tensor([kind(a) for a in range(10)], device=device)
        self.before = torch.tensor(BEFORE, device=device)
        rank = np.zeros((6, 64, 64), dtype=np.int64)
        for k in range(6):
            for f in range(64):
                for s in range(64):
                    rank[k, f, s] = bin(PATTERN[k][f] & ((1 << s) - 1)).count("1")
        self.rank = torch.from_numpy(rank).to(device)

    def __call__(self, sq, code, valid, kings):
        """sq, code, valid: [n, 32] piece squares (absolute), codes, which are real; kings [n, 2].

        Returns ([n, width] features of White's view, the same of Black's, overflow [n])."""
        n = sq.shape[0]
        sq = torch.where(valid, sq, 64)
        code = torch.where(valid, code, EMPTY)
        board = torch.full((n, 65), EMPTY, dtype=code.dtype, device=sq.device)
        board.scatter_(1, sq, code)
        board[:, 64] = EMPTY
        # Lines: the first occupied square on each.
        line = self.rays[sq]  # [n, 32, 8, 7]
        occ = board.gather(1, line.view(n, -1)).view(line.shape) != EMPTY
        first = occ & (occ.long().cumsum(3) == 1)
        to_line = torch.where(first, line, 0).sum(3) + torch.where(first.any(3), 0, 64)
        leap = self.leap[sq]  # [n, 32, 12]
        white = code < 6
        pawn = torch.where(white[..., None], leap[..., 8:10], leap[..., 10:12])
        to = torch.cat((to_line, leap[..., :8], pawn), 2)  # [n, 32, 18]
        target = board.gather(1, to.view(n, -1)).view(to.shape)
        atype = torch.where(valid, code % 6, 6)
        ttype = torch.where(target == EMPTY, 6, target % 6)
        ok = self.use[atype.clamp(max=5)] & valid[..., None] & self.elig[atype[..., None], ttype]
        frm = sq.clamp(max=63)[..., None].expand_as(to)
        to = to.clamp(max=63)
        mutual = atype[..., None] == ttype
        outs = []
        for persp in (0, 1):
            k = kings[:, persp] ^ (persp * 56)
            flip = (persp * 56 ^ torch.where((k & 7) >= 4, 7, 0))[:, None, None]
            a = ((code // 6) ^ persp).clamp(max=1)[..., None] * 5 + atype.clamp(max=4)[..., None]
            v = ((target // 6) ^ persp).clamp(max=1) * 5 + ttype.clamp(max=4)
            f, s = frm ^ flip, to ^ flip
            kd = self.kind[a]
            idx = self.pair_base[a, v] + self.before[kd, f] + self.rank[kd, f, s]
            keep = (ok & (~mutual | (f < s))).view(n, -1)
            outs.append((idx.view(n, -1), keep))
        packed, over = [], torch.zeros(n, dtype=torch.bool, device=sq.device)
        for idx, keep in outs:
            slot = keep.long().cumsum(1) - 1
            over |= keep.sum(1) > self.width
            dest = torch.where(keep & (slot < self.width), slot, self.width)
            out = torch.full((n, self.width + 1), FEATURES, dtype=torch.long, device=sq.device)
            out.scatter_(1, dest, torch.where(keep, idx, FEATURES))
            packed.append(out[:, : self.width])
        return packed[0], packed[1], over
