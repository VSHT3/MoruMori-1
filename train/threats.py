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
The inputs, this set of pairs and the numbering are Stockfish's idea
(docs/threats-v2.md); the code and all that is trained on it are our own.

Two implementations: `Finder`, batched on the GPU from the 32-byte records,
and `features`, plain Python for one position (integer_eval_sparse, and the
check of the first against the second).

With --pawn-pairs the Finder also lists each view's pawn pairs
(pawn_pairs.py, at most --pair-ranks R ranks apart) after its threats, as rows
FEATURES + 1 + i of the same table, and with --passers its passed pawns
(passers.py) after those.
"""

import numpy as np
import torch
import triton
import triton.language as tl
from torch.library import triton_op, wrap_triton
from triton.language.extra import libdevice

import passers as PS
import pawn_pairs as PP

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


def features(board, persp, king, pawn_pairs=0, passers=False):
    """The active threat features of one view, plain Python; with pawn_pairs
    (their rank distance R, 1-5) also its pawn pairs, as rows FEATURES + 1 + i
    of the table."""
    flip = view_flip(persp, king)
    out = [i for i in (index(persp, flip, *t) for t in threats(board)) if i is not None]
    if pawn_pairs:
        out += [FEATURES + 1 + i for i in PP.features(board, persp, king, pawn_pairs)]
    if passers:
        first = FEATURES + 1 + PP.features_count(pawn_pairs)
        out += [first + i for i in PS.features(board, persp, king)]
    return out


def _signed(bits):
    """A 64-bit set as int64 (the square 63 is the sign bit)."""
    return bits - (1 << 64) if bits >> 63 else bits


def _ray_table():
    """Per square and direction (DIRS) the squares along it, as a bit set."""
    t = np.zeros((64, 8), dtype=np.int64)
    for sq in range(64):
        for d, step in enumerate(DIRS):
            t[sq, d] = _signed(_steps(sq, [step], True))
    return t


def _leaper_table():
    """Per square 8 knight squares, then 2 squares a white pawn hits, 2 a black pawn hits; 64 where none."""
    t = np.full((64, 12), 64, dtype=np.int32)
    for sq in range(64):
        for i, (df, dr) in enumerate(KNIGHT_STEPS + [(-1, 1), (1, 1), (-1, -1), (1, -1)]):
            f, r = (sq & 7) + df, (sq >> 3) + dr
            if 0 <= f < 8 and 0 <= r < 8:
                t[sq, i] = r * 8 + f
    return t


@triton.jit
def _find(SQ, CODE, VALID, KINGS, BOARD, RAY, LEAP, PATTERNS, BEFORES, PAIRS, PNUM, OUT, OVER, n, width,
          W: tl.constexpr, NONE: tl.constexpr, PAWN_PAIRS: tl.constexpr, PBASE: tl.constexpr,
          PASSERS: tl.constexpr, SBASE: tl.constexpr, CODES: tl.constexpr):
    """One position: its 32 pieces x 32 lanes (18 candidates used), both views.

    With PAWN_PAIRS = R (1-5) also every pair of pawns at most R ranks apart
    (lane: lower piece j, other piece c), listed after the threats as PBASE +
    its pawn-pair feature; 0: none. With PASSERS (needs PAWN_PAIRS) then a
    feature for every passed pawn (lane: the pawn), from SBASE on."""
    p = tl.program_id(0).to(tl.int64)
    one = tl.full([32], 1, tl.int64)
    piece = tl.arange(0, 32)
    psq = tl.minimum(tl.load(SQ + p * 32 + piece).to(tl.int64), 63)
    occ = tl.sum(tl.where(tl.load(VALID + p * 32 + piece) != 0, one << psq, 0), 0)
    lane = tl.arange(0, 1024)
    j = lane // 32
    c = lane % 32
    sq = tl.minimum(tl.load(SQ + p * 32 + j).to(tl.int32), 63)  # 64 or 63 where no piece
    valid = tl.load(VALID + p * 32 + j) != 0
    code = tl.load(CODE + p * 32 + j).to(tl.int32)
    # Candidates 0-7: the first piece along each line, from the occupancy as
    # a bit set (lowest set bit going up the board, highest going down).
    d = c & 7
    x = occ & tl.load(RAY + sq * 8 + d)
    up = (d == 0) | (d == 1) | (d == 4) | (d == 7)
    line = tl.where(up, libdevice.ffs(x) - 1, 63 - libdevice.clz(x))
    line = tl.where(x == 0, 64, line)
    # 8-15 the knight squares, 16-17 the pawn squares of the piece's colour.
    col = tl.where(c >= 16, c - 8 + 2 * (code >= 6).to(tl.int32), c - 8)
    leap = tl.load(LEAP + sq * 12 + col, mask=(c >= 8) & (c < 18), other=64)
    to = tl.where(c < 8, line, leap)
    target = tl.load(BOARD + p * 65 + to).to(tl.int32)
    atype = tl.where(valid, code % 6, 6)
    ttype = tl.where(target == 12, 6, target % 6)
    use = (((atype == 3) & (c < 4)) | ((atype == 2) & (c >= 4) & (c < 8)) | ((atype == 4) & (c < 8))
           | ((atype == 1) & (c >= 8) & (c < 16)) | ((atype == 0) & (c >= 16) & (c < 18)))
    # TARGETS: pawn 0b01010, knight and queen 0b11111, bishop and rook 0b01111.
    hits = tl.where(atype == 0, 10, tl.where((atype == 1) | (atype == 4), 31, tl.where(atype <= 3, 15, 0)))
    ok = use & valid & (ttype < 5) & (((hits >> ttype) & 1) != 0)
    to = tl.minimum(to, 63)
    if PAWN_PAIRS > 0:
        # Pieces are in ascending order of squares: the pair (j, c) once, j < c.
        sq2 = tl.minimum(tl.load(SQ + p * 32 + c).to(tl.int32), 63)
        code2 = tl.load(CODE + p * 32 + c).to(tl.int32)
        df = (sq & 7) - (sq2 & 7)
        pawns = (valid & (tl.load(VALID + p * 32 + c) != 0) & (code % 6 == 0) & (code2 % 6 == 0) & (sq < sq2)
                 & (sq >= 8) & (sq2 < 56) & (df <= 1) & (df >= -1) & ((sq2 >> 3) - (sq >> 3) <= PAWN_PAIRS))
    if PASSERS:
        # Piece j is stopped by piece c, both pawns, of two colours, c in front.
        front = tl.where(code < 6, (sq2 >> 3) > (sq >> 3), (sq2 >> 3) < (sq >> 3))
        stops = (valid & (tl.load(VALID + p * 32 + c) != 0) & (code % 6 == 0) & (code2 % 6 == 0)
                 & ((code < 6) != (code2 < 6)) & (df <= 1) & (df >= -1) & front)
        stopped = tl.max(tl.reshape(stops.to(tl.int32), [32, 32]), 1)
        man = tl.load(CODE + p * 32 + piece).to(tl.int32)
        man_sq = tl.minimum(tl.load(SQ + p * 32 + piece).to(tl.int32), 63)
        passed = ((tl.load(VALID + p * 32 + piece) != 0) & (man % 6 == 0) & (man_sq >= 8) & (man_sq < 56)
                  & (stopped == 0))
        # Its code (passers.py), the same for both views.
        white = man < 6
        guards = (valid & (tl.load(VALID + p * 32 + c) != 0) & (code % 6 == 0) & (code2 == code) & ((df == 1) | (df == -1))
                  & ((sq2 >> 3) == tl.where(code < 6, (sq >> 3) - 1, (sq >> 3) + 1)))
        guard = tl.max(tl.reshape(guards.to(tl.int32), [32, 32]), 1)
        there = tl.load(VALID + p * 32 + piece) != 0
        rooks_w = tl.sum(tl.where(there & (man == 3), one << psq, 0), 0)
        rooks_b = tl.sum(tl.where(there & (man == 9), one << psq, 0), 0)
        ahead = tl.load(RAY + man_sq * 8 + tl.where(white, 0, 2))
        behind = tl.load(RAY + man_sq * 8 + tl.where(white, 2, 0))
        stop = tl.load(BOARD + p * 65 + tl.where(white, tl.minimum(man_sq + 8, 63), tl.maximum(man_sq - 8, 0))).to(tl.int32)
        way = tl.where(stop != 12, tl.where((stop < 6) == white, 1, 2), tl.where((occ & ahead) == 0, 3, 0))
        mine = tl.where(white, rooks_w, rooks_b)
        theirs = tl.where(white, rooks_b, rooks_w)
        rooks = (((mine & behind) != 0).to(tl.int32) + 2 * ((theirs & behind) != 0).to(tl.int32)
                 + 4 * ((mine & ahead) != 0).to(tl.int32) + 8 * ((theirs & ahead) != 0).to(tl.int32))
        what = (way * 2 + guard) * 16 + rooks
    over = False
    w = tl.arange(0, W)
    for persp in tl.static_range(2):
        k = tl.load(KINGS + p * 2 + persp).to(tl.int32) ^ (persp * 56)
        flip = (persp * 56) ^ tl.where((k & 7) >= 4, 7, 0)
        ac = (code // 6) ^ persp
        a = ac * 5 + tl.minimum(atype, 4)
        v = ((target // 6) ^ persp) * 5 + tl.minimum(ttype, 4)
        f = sq ^ flip
        s = to ^ flip
        kd = tl.where(atype == 0, ac, atype + 1)
        keep = ok & ((atype != ttype) | (f < s))
        base = tl.load(PAIRS + a * 10 + v, mask=keep, other=0)
        before = tl.load(BEFORES + kd * 65 + f, mask=keep, other=0)
        reach = tl.load(PATTERNS + kd * 64 + f, mask=keep, other=0)
        idx = base + before + libdevice.popc(reach & ((tl.full([1024], 1, tl.int64) << s.to(tl.int64)) - 1))
        kept = keep.to(tl.int32)
        slot = tl.cumsum(kept, 0) - 1
        total = tl.sum(kept, 0)
        out = OUT + (persp * n + p) * width
        tl.store(out + slot, idx, mask=keep & (slot < width))
        if PAWN_PAIRS > 0:
            a2, b2 = sq ^ flip, sq2 ^ flip
            c2 = ((code2 // 6) ^ persp)
            colours = tl.where(a2 < b2, ac * 2 + c2, c2 * 2 + ac)
            num = tl.load(PNUM + tl.minimum(a2, b2) * 64 + tl.maximum(a2, b2), mask=pawns, other=0)
            listed = pawns.to(tl.int32)
            pslot = total + tl.cumsum(listed, 0) - 1
            tl.store(out + pslot, PBASE + num + colours, mask=pawns & (pslot < width))
            total += tl.sum(listed, 0)
        if PASSERS:
            count = passed.to(tl.int32)
            sslot = total + tl.cumsum(count, 0) - 1
            tl.store(out + sslot, SBASE + (((man // 6) ^ persp) * 48 + (man_sq ^ flip) - 8) * CODES + what,
                     mask=passed & (sslot < width))
            total += tl.sum(count, 0)
        tl.store(out + w, NONE, mask=(w >= total) & (w < width))
        over = over | (total > width)
    tl.store(OVER + p, over)


@triton_op("morumori::find_threats", mutates_args=())
def find_threats(sq: torch.Tensor, code: torch.Tensor, valid: torch.Tensor, kings: torch.Tensor,
                 board: torch.Tensor, ray: torch.Tensor, leap: torch.Tensor, patterns: torch.Tensor,
                 befores: torch.Tensor, pairs: torch.Tensor, pnum: torch.Tensor, width: int,
                 pawn_pairs: int, passers: bool) -> tuple[torch.Tensor, torch.Tensor]:
    n = sq.shape[0]
    out = torch.empty((2, n, width), dtype=torch.int32, device=sq.device)
    over = torch.empty(n, dtype=torch.bool, device=sq.device)
    if n:
        wrap_triton(_find)[(n,)](sq, code, valid, kings, board, ray, leap, patterns, befores, pairs, pnum, out, over,
                                 n, width, W=triton.next_power_of_2(width), NONE=FEATURES,
                                 PAWN_PAIRS=pawn_pairs, PBASE=FEATURES + 1, PASSERS=passers,
                                 SBASE=FEATURES + 1 + (PP.features_count(pawn_pairs) if pawn_pairs else 0),
                                 CODES=PS.CODES)
    return out, over


class Finder:
    """The threat features of a batch of positions for both views, on the GPU.

    One Triton kernel (`_find`), a program per position and a lane per piece
    and candidate: per piece the first piece on each of 8 lines (from the
    occupancy as a bit set), 8 knight squares and 2 pawn squares (18
    candidates); which of them are threats follows from the attacker's type
    and the target's. Both views come from the same candidates; only the
    flip of the squares and the colours differ. The features of a view are
    packed in the order of the pieces and candidates into `width` int32
    slots per position, padded at the end with FEATURES; `overflow` marks a
    position with more (its list is cut). Fixed shapes, no host round trip:
    it compiles and records with the training step.

    pawn_pairs: their rank distance R (1-5; 0 none): each view's pawn pairs
    follow its threats in the same slots, pawn-pair feature i as FEATURES + 1
    + i (a lane per pair of pieces). passers: the passed pawns follow those.
    """

    def __init__(self, device, width=64, pawn_pairs=0, passers=False):
        assert pawn_pairs or not passers, "passed pawns need the pawn pairs"
        self.passers = bool(passers)
        self.width = width
        self.pawn_pairs = int(pawn_pairs)
        self.pnum = torch.tensor(PP.number_table(self.pawn_pairs or PP.ALL_RANKS), dtype=torch.int32, device=device)
        self.ray = torch.from_numpy(_ray_table()).to(device)
        self.leap = torch.from_numpy(_leaper_table()).to(device)
        self.patterns = torch.tensor([[_signed(b) for b in row] for row in PATTERN], dtype=torch.int64, device=device)
        self.befores = torch.tensor(BEFORE, dtype=torch.int32, device=device)
        self.pairs = torch.tensor(PAIR_BASE, dtype=torch.int32, device=device)

    def __call__(self, sq, code, valid, kings):
        """sq, code, valid: [n, 32] piece squares (absolute), codes, which are real; kings [n, 2].

        Returns ([n, width] features of White's view, the same of Black's, overflow [n])."""
        n = sq.shape[0]
        board = torch.full((n, 65), EMPTY, dtype=torch.uint8, device=sq.device)
        board.scatter_(1, torch.where(valid, sq, 64), torch.where(valid, code, EMPTY).to(torch.uint8))
        out, over = find_threats(sq.contiguous(), code.contiguous(), valid.contiguous(), kings.contiguous(), board,
                                 self.ray, self.leap, self.patterns, self.befores, self.pairs, self.pnum,
                                 self.width, self.pawn_pairs, self.passers)
        return out[0], out[1], over
