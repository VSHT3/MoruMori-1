#!/usr/bin/env python3
"""Train MoruMori-1's evaluation network from self-play records.

    .venv/bin/python train/train.py --data data/gen0.bin --out nets/gen0.nnue

The records are the 32-byte ones written by `MoruMori-1 datagen` (layout in
src/datagen.rs). Everything, including unpacking the records into network
inputs, runs on the GPU. The network shape must match src/nnue.rs:

    (768 inputs x king buckets, mirrored) -> hidden, twice (one per side)
    -> squared clipped ReLU -> one output per piece-count bucket
"""

import argparse
import math
import os
import queue
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import torch
import torch.nn.functional as F

RECORD = 32
NOISY_FLAG = 2  # in byte 27, see src/datagen.rs
EXPLORED_FLAG = 4
SIBLING_FLAG = 8    # a position beside a game, not of it (datagen `siblings`)
QA, SCALE = 255, 400
OUTPUT_BUCKETS = 8
MAGIC, VERSION, HEADER = b"MGNA", 2, 64
# Feature weights are stored in 255ths as 16-bit integers; this bound keeps
# the sum of 32 of them from overflowing.
FT_CLIP = 1.98
# Output weights are stored as integers of at most 127 in QB-ths, where QB is
# chosen at export to use that range fully. Bounding them keeps QB >= 128.
OUT_CLIP = 127 / 128
MAX_QB = 512


def king_bucket_layouts():
    """King bucket per square of the queenside half-board (a1, b1, c1, d1, a2, ...)."""
    return {
        1: [0] * 32,
        4: [0, 0, 1, 1] + [2, 2, 2, 2] + [3] * 24,
        8: [0, 1, 2, 3] + [4, 4, 5, 5] + [6] * 8 + [7] * 16,
    }

# Threat inputs (src/threats.rs): one feature per (attacker, its square,
# target, its square) seen from each side, kings never targets. 8-bit weights
# of at most 127 in 255ths, so that the at most 256 threats of a position
# cannot overflow the engine's 16-bit sum.
THREAT_FEATURES = 75_040
THREAT_CLIP = 127 / QA
KING = 5
# Input sets 3 and 4 (piece states): inputs per piece and square.
STATE_COUNT = {3: 4, 4: 8, 5: 4}
# Piece values for "attacked by a lesser piece" (set 4), by piece type.
VALUE = [1, 3, 3, 5, 9, 100]


def _line(sq, df, dr, slide):
    """Squares from `sq` in one direction, nearest first."""
    f, r, out = (sq & 7) + df, (sq >> 3) + dr, []
    while 0 <= f < 8 and 0 <= r < 8:
        out.append(r * 8 + f)
        if not slide:
            break
        f, r = f + df, r + dr
    return out


KNIGHT_STEPS = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)]
ORTHO = [(1, 0), (-1, 0), (0, 1), (0, -1)]
DIAG = [(1, 1), (1, -1), (-1, 1), (-1, -1)]


class ThreatTables:
    """The numbering of threat features, as in src/threats.rs, and the tables
    the GPU needs to find a position's threats.

    Kinds of attack pattern as the viewer sees them: 0 own pawn (up the
    board), 1 opponent pawn (down), 2-6 knight, bishop, rook, queen, king.
    A feature is PAIR_BASE[attacker, target] + the pattern squares of earlier
    squares + the place of the target square in the attacker's pattern.
    """

    def __init__(self):
        def bits(squares):
            return sum(1 << s for s in squares)
        pattern = [[0] * 64 for _ in range(7)]
        for sq in range(64):
            if 8 <= sq < 56:
                pattern[0][sq] = bits(s for d in [(-1, 1), (1, 1)] for s in _line(sq, *d, False))
                pattern[1][sq] = bits(s for d in [(-1, -1), (1, -1)] for s in _line(sq, *d, False))
            pattern[2][sq] = bits(s for d in KNIGHT_STEPS for s in _line(sq, *d, False))
            pattern[3][sq] = bits(s for d in DIAG for s in _line(sq, *d, True))
            pattern[4][sq] = bits(s for d in ORTHO for s in _line(sq, *d, True))
            pattern[5][sq] = pattern[3][sq] | pattern[4][sq]
            pattern[6][sq] = bits(s for d in ORTHO + DIAG for s in _line(sq, *d, False))
        before = [[0] * 65 for _ in range(7)]
        for k in range(7):
            for sq in range(64):
                before[k][sq + 1] = before[k][sq] + bin(pattern[k][sq]).count("1")
        kind = lambda a: a // 6 if a % 6 == 0 else a % 6 + 1
        idx = np.full((12, 10, 64, 64), -1, dtype=np.int64)
        base = 0
        for a in range(12):
            k = kind(a)
            for v in range(10):
                mutual = a % 6 == v % 5 and (a // 6 != v // 5 or a % 6 != 0)
                for frm in range(64):
                    pat = pattern[k][frm]
                    for to in range(64):
                        if pat >> to & 1 and not (mutual and frm > to):
                            idx[a, v, frm, to] = base + before[k][frm] + bin(pat & ((1 << to) - 1)).count("1")
                base += before[k][64]
        assert base == THREAT_FEATURES
        self.index = idx

    @staticmethod
    def lines(frm, code):
        """The lines a piece attacks along, nearest square first."""
        t = code % 6
        if t == 0:
            return [_line(frm, df, 1 if code < 6 else -1, False) for df in (-1, 1)]
        if t == 1:
            return [_line(frm, *d, False) for d in KNIGHT_STEPS]
        if t == KING:
            return [_line(frm, *d, False) for d in ORTHO + DIAG]
        dirs = {2: DIAG, 3: ORTHO, 4: ORTHO + DIAG}[t]
        return [_line(frm, *d, True) for d in dirs]

    def states(self, board, lesser=False):
        """Input sets 3 and 4 in plain Python: {square: state} of a board
        {square: piece code}, 1 if a piece of the opponent attacks it, plus 2
        if one of its own side does, plus (with `lesser`) 4 if a piece of the
        opponent worth less attacks it; 0 for kings."""
        out = dict.fromkeys(board, 0)
        for frm, code in board.items():
            for line in self.lines(frm, code):
                for to in line:
                    if to in board:
                        if board[to] % 6 != KING:
                            if board[to] // 6 == code // 6:
                                out[to] |= 2
                            else:
                                out[to] |= 1
                                if lesser and VALUE[code % 6] < VALUE[board[to] % 6]:
                                    out[to] |= 4
                        break
        return out

    def features(self, board, persp, flip, pawn_targets=True):
        """Plain-Python list of the threat features of a board {square: piece code}."""
        out = []
        for frm, code in board.items():
            t = code % 6
            for line in self.lines(frm, code):
                for to in line:
                    if to in board:
                        target = board[to]
                        if target % 6 != KING and (pawn_targets or target % 6 != 0):
                            a = ((code // 6) ^ persp) * 6 + t
                            v = ((target // 6) ^ persp) * 5 + target % 6
                            i = self.index[a, v, frm ^ flip, to ^ flip]
                            if i >= 0:
                                out.append(int(i))
                        break
        return out

    def gpu(self, device):
        """Tables for Unpacker: rays nearest square first (64 beyond the edge),
        leaper targets, which of those slots each piece code uses, and the
        feature index flattened."""
        rays = torch.full((64, 8, 7), 64, dtype=torch.long)
        leaps = torch.full((64, 20), 64, dtype=torch.long)
        for sq in range(64):
            for d, step in enumerate(ORTHO + DIAG):
                line = _line(sq, *step, True)
                rays[sq, d, :len(line)] = torch.tensor(line, dtype=torch.long)
            targets = ([s for d in KNIGHT_STEPS for s in _line(sq, *d, False)],
                       [s for d in ORTHO + DIAG for s in _line(sq, *d, False)],
                       [s for d in [(-1, 1), (1, 1)] for s in _line(sq, *d, False)],
                       [s for d in [(-1, -1), (1, -1)] for s in _line(sq, *d, False)])
            for start, squares in zip((0, 8, 16, 18), targets):
                leaps[sq, start: start + len(squares)] = torch.tensor(squares, dtype=torch.long)
        # Slots: 0-3 straight lines, 4-7 diagonals, 8-15 knight, 16-23 king,
        # 24-25 white pawn, 26-27 black pawn. Code 12 is no piece.
        slots = torch.zeros(13, 28, dtype=torch.bool)
        for code in range(12):
            t = code % 6
            slots[code, 0:4] = t in (3, 4)
            slots[code, 4:8] = t in (2, 4)
            slots[code, 8:16] = t == 1
            slots[code, 16:24] = t == KING
            slots[code, 24:26] = code == 0
            slots[code, 26:28] = code == 6
        return (rays.to(device), leaps.to(device), slots.to(device),
                torch.from_numpy(self.index.reshape(-1)).to(device))


_threat_tables = None


def threat_tables():
    global _threat_tables
    if _threat_tables is None:
        _threat_tables = ThreatTables()
    return _threat_tables


class Net(torch.nn.Module):
    def __init__(self, hidden, king_buckets, shared=False, threats=0, threat_width=0):
        super().__init__()
        self.hidden = hidden
        self.king_buckets = king_buckets
        self.n_buckets = max(king_buckets) + 1
        self.n_inputs = self.n_buckets * 768
        # One extra row that padding indices point at; it is never used.
        self.ft_w = torch.nn.Parameter(torch.empty(self.n_inputs + 1, hidden).uniform_(-0.1, 0.1))
        # With several king buckets each bucket sees only a fraction of the
        # data. Optionally every bucket's weights are a common part plus the
        # bucket's own difference from it, which starts at zero: what holds
        # wherever the king stands is then learned from all positions. The
        # exported network has the two added together, so the engine does
        # not know about it.
        self.shared = shared and self.n_buckets > 1
        if self.shared:
            self.ft_shared = torch.nn.Parameter(torch.empty(768, hidden).uniform_(-0.1, 0.1))
            with torch.no_grad():
                self.ft_w.zero_()
        self.ft_b = torch.nn.Parameter(torch.zeros(hidden))
        bound = 1 / math.sqrt(2 * hidden)
        self.out_w = torch.nn.Parameter(torch.empty(OUTPUT_BUCKETS, 2 * hidden).uniform_(-bound, bound))
        self.out_b = torch.nn.Parameter(torch.zeros(OUTPUT_BUCKETS))
        # Threat weights start at zero: the untrained network is the one
        # without them. One extra row for padding.
        # They may feed only the first `threat_width` accumulator values.
        self.threats = threats
        self.pair = threats in (1, 2)
        self.threat_width = threat_width or hidden
        if self.pair:
            self.ft_t = torch.nn.Parameter(torch.zeros(THREAT_FEATURES + 1, self.threat_width))
        # Input set 3: each piece's input also says whether the piece is
        # attacked by the opponent and whether it is defended (see
        # piece_states), 4 x 768 inputs per bucket in the engine. Trained as
        # the plain weights plus one difference per state, shared by the king
        # buckets and starting at zero.
        self.states = STATE_COUNT.get(threats, 1)
        self.n_features = self.n_inputs * self.states
        # Input set 5: the state differences are 8-bit rows of their own in
        # the engine (clipped like the threat weights), for the first
        # `threat_width` accumulator values.
        self.state_rows = threats == 5
        if self.states > 1:
            width = self.threat_width if self.state_rows else hidden
            self.ft_st = torch.nn.Parameter(torch.zeros(self.states - 1, 768, width))

    def state_differences(self):
        """The per-state differences over the whole accumulator: [states - 1, 768, hidden]."""
        return F.pad(self.ft_st, (0, self.hidden - self.ft_st.shape[2]))

    def input_weights(self):
        """First-layer weights as the engine will have them: [bucket, input, hidden]."""
        w = self.ft_w[: self.n_inputs].view(self.n_buckets, 768, self.hidden)
        w = w + self.ft_shared if self.shared else w
        if self.states > 1:
            w = torch.cat([w[:, None], w[:, None] + self.state_differences()[None]], 1).reshape(self.n_buckets, self.n_features // self.n_buckets, self.hidden)
        return w

    def accumulate(self, idx):
        """One side's accumulator from its feature indices (padded to 32).

        All of a position's inputs lie in one king bucket, so the layer is the
        product of a 0/1 matrix (positions x 768) with that bucket's weights.
        On a GPU that is several times faster than summing looked-up rows,
        whose gradient is a scatter in which thousands of positions collide
        on the same few rows. With threat inputs `idx` is a pair (piece
        features, threat features); the threats, 75,040 rows of which a
        position uses a few dozen, are looked up (see Unpacker.bags).
        """
        if isinstance(idx, tuple):
            pieces, (flat, offsets) = idx
            threats = F.embedding_bag(flat, self.ft_t, offsets, mode="sum")
            return self.accumulate(pieces) + F.pad(threats, (0, self.hidden - self.threat_width))
        n = idx.shape[0]
        per = 768 * self.states
        king = idx[:, 0] // per  # the first entry is always a real piece
        local = torch.where(idx < self.n_features, idx - king[:, None] * per, per)
        x = torch.zeros(n, per + 1, device=idx.device, dtype=self.ft_w.dtype).scatter_(1, local, 1.0)[:, :per]
        w = self.input_weights()
        if self.n_buckets == 1:
            return x @ w[0] + self.ft_b
        # One product per king bucket, over the positions that use it.
        order = torch.argsort(king)
        x = x[order]
        parts, start = [], 0
        for b, count in enumerate(torch.bincount(king, minlength=self.n_buckets).tolist()):
            if count:
                parts.append(x[start: start + count] @ w[b])
            start += count
        back = torch.empty_like(order)
        back[order] = torch.arange(n, device=idx.device)
        return torch.cat(parts)[back] + self.ft_b

    def forward(self, us, them, bucket):
        a, b = self.accumulate(us), self.accumulate(them)
        x = torch.cat((a.clamp(0, 1) ** 2, b.clamp(0, 1) ** 2), dim=1)
        # Every output bucket at once, then each position's own: again much
        # cheaper to differentiate than picking a row of weights per position.
        return torch.addmm(self.out_b, x, self.out_w.t()).gather(1, bucket[:, None]).squeeze(1)

    def forward_by_lookup(self, us, them, bucket):
        """The same function written the obvious way, to check `forward` against."""
        pad = self.n_features
        table = torch.cat((self.input_weights().reshape(pad, self.hidden), torch.zeros_like(self.ft_w[:1])))

        def side(idx):
            if isinstance(idx, tuple):
                flat, offsets = idx[1]
                threats = F.embedding_bag(flat, self.ft_t, offsets, mode="sum")
                return side(idx[0]) + F.pad(threats, (0, self.hidden - self.threat_width))
            return F.embedding_bag(idx, table, padding_idx=pad, mode="sum")
        a, b = side(us) + self.ft_b, side(them) + self.ft_b
        x = torch.cat((a.clamp(0, 1) ** 2, b.clamp(0, 1) ** 2), dim=1)
        return (x * self.out_w[bucket]).sum(1) + self.out_b[bucket]

    @torch.no_grad()
    def clip(self):
        if self.shared:
            self.ft_shared.clamp_(-FT_CLIP, FT_CLIP)
            own = self.ft_w[: self.n_inputs].view(self.n_buckets, 768, self.hidden)
            own.copy_(torch.minimum(torch.maximum(own, -FT_CLIP - self.ft_shared), FT_CLIP - self.ft_shared))
        else:
            self.ft_w.clamp_(-FT_CLIP, FT_CLIP)
        self.out_w.clamp_(-OUT_CLIP, OUT_CLIP)
        if self.pair:
            self.ft_t.clamp_(-THREAT_CLIP, THREAT_CLIP)
        if self.state_rows:
            self.ft_st.clamp_(-THREAT_CLIP, THREAT_CLIP)
        elif self.states > 1:
            # Each combined weight within the clip, in every bucket.
            w = self.ft_w[: self.n_inputs].view(self.n_buckets, 768, self.hidden)
            w = w + self.ft_shared if self.shared else w
            lo, hi = (-FT_CLIP - w).amax(0), (FT_CLIP - w).amin(0)
            self.ft_st.copy_(torch.minimum(torch.maximum(self.ft_st, lo), hi))

    def quantised(self):
        """Integer weights as the engine uses them, the output scale QB, and
        the 8-bit weights (threat rows, or with input set 5 the state rows;
        None without them). With set 5 the input rows are given combined,
        each the sum of its two integer parts, as the engine adds them."""
        # Two limits on the output scale: the weights must fit in 8 bits, and
        # the engine's 32-bit sum over both accumulators must not overflow
        # even with every activation at its maximum.
        w = self.out_w.detach().abs()
        qb = int(min(MAX_QB, 127 / w.max().item(), 0.99 * 2 ** 31 / QA ** 2 / w.sum(1).max().item()))
        q = lambda t, s: torch.round(t.detach().double() * s).cpu().numpy().astype(np.int64)
        ft_t = None
        if self.state_rows:
            base = self.ft_w[: self.n_inputs].view(self.n_buckets, 768, self.hidden)
            base = q(base + self.ft_shared if self.shared else base, QA)
            ft_t = q(self.ft_st, QA)
            assert np.abs(ft_t).max() <= 127
            full = np.pad(ft_t, ((0, 0), (0, 0), (0, self.hidden - ft_t.shape[2])))
            ft_w = np.concatenate([base[:, None], base[:, None] + full[None]], 1).reshape(self.n_features, self.hidden)
            ft_t = ft_t.reshape(-1, ft_t.shape[2])
        else:
            ft_w = q(self.input_weights().reshape(self.n_features, self.hidden), QA)
        ft_b = q(self.ft_b, QA)
        out_w, out_b = q(self.out_w, qb), q(self.out_b, QA * qb)
        assert np.abs(ft_w).max() < 32768 and np.abs(ft_b).max() < 32768 and np.abs(out_w).max() <= 127
        assert QA * QA * int(np.abs(out_w).sum(1).max()) < 2 ** 31, "the engine's output sum could overflow"
        if self.pair:
            ft_t = q(self.ft_t[:THREAT_FEATURES], QA)
            assert np.abs(ft_t).max() <= 127
        return ft_w, ft_b, out_w, out_b, qb, ft_t

    def export(self, path, quantised=None):
        ft_w, ft_b, out_w, out_b, qb, ft_t = quantised or self.quantised()
        header = bytearray(HEADER)
        header[0:4] = MAGIC
        header[4:20] = np.array(
            [VERSION, self.hidden, max(self.king_buckets) + 1, OUTPUT_BUCKETS], dtype="<u4"
        ).tobytes()
        header[20:52] = bytes(self.king_buckets)
        header[52:56] = np.array([qb], dtype="<u4").tobytes()
        # Word 13: the extra input sets, 1 and 2 threat pairs, 3-5 piece states.
        header[56:60] = np.array([self.threats], dtype="<u4").tobytes()
        # Word 14: accumulator values the 8-bit rows feed, 0 for all.
        eight = self.pair or self.state_rows
        header[60:64] = np.array([self.threat_width if eight and self.threat_width != self.hidden else 0], dtype="<u4").tobytes()
        if self.state_rows:
            # The plain rows only: the engine adds the state rows itself.
            ft_w = ft_w.reshape(self.n_buckets, self.states, 768, self.hidden)[:, 0].reshape(-1, self.hidden)
        with open(path, "wb") as f:
            f.write(header)
            for part in (ft_w, ft_b, out_w):
                f.write(part.astype("<i2").tobytes())
            f.write(out_b.astype("<i4").tobytes())
            if ft_t is not None:
                f.write(ft_t.astype("<i1").tobytes())


def load_teacher(path, device):
    """A finished network of ours (a .pt of weights or a checkpoint) to learn from, frozen.

    Its width and king buckets are read from its weights, so the teacher may
    be wider than, and bucketed differently from, the network being trained.
    """
    saved = torch.load(path, map_location="cpu")
    if isinstance(saved, dict) and saved.get("format") == CHECKPOINT:
        saved = saved["net"]
    hidden = saved["ft_w"].shape[1]
    layout = king_bucket_layouts()[(saved["ft_w"].shape[0] - 1) // 768]
    threats = (3 if saved["ft_st"].shape[0] == 3 else 4) if "ft_st" in saved else int("ft_t" in saved)
    teacher = Net(hidden, layout, "ft_shared" in saved, threats,
                  saved["ft_t"].shape[1] if "ft_t" in saved else 0)
    teacher.load_state_dict(saved)
    return teacher.to(device).requires_grad_(False)


def fit_teacher_scale(evals, score, k):
    """The c for which sigmoid(c * evals / k) best matches sigmoid(score / k).

    A finished network's output was multiplied to the pinned size
    (--pin-scale), so its centipawns are not those of the data's scores;
    c brings them back into the units the targets are in.
    """
    pick = subsample(len(score))
    t = 1 / (1 + np.exp(-score[pick].astype(np.float64) / k))
    evals = evals[pick].astype(np.float64)

    def loss(c):
        return float(np.mean((1 / (1 + np.exp(-c * evals / k)) - t) ** 2))

    best = min(np.geomspace(0.25, 4, 49), key=loss)
    for step in (1.02, 1.004, 1.001):
        best = min((best / step ** i for i in range(-5, 6)), key=loss)
    return float(best)


class Unpacker:
    """Turns raw records into feature indices and training targets, on the GPU."""

    def __init__(self, king_buckets, device, threats=False):
        self.kb = torch.tensor(king_buckets, device=device)
        self.per = 768 * STATE_COUNT.get(threats, 1)
        self.pad = (max(king_buckets) + 1) * self.per
        self.shifts = torch.arange(8, device=device).view(1, 1, 8)
        self.squares = torch.arange(64, device=device).view(1, 64)
        self.tables = threat_tables().gpu(device) if threats else None
        self.threats = threats in (1, 2)
        self.states = threats in STATE_COUNT
        self.lesser = threats == 4
        self.value = torch.tensor(VALUE * 2 + [0], device=device)
        self.pawn_targets = threats != 2
        # A few dozen elementwise steps over [positions, 32, 28] tables:
        # compiled, they become a few kernels instead of many passes.
        self.threat_views = torch.compile(self.threat_views, dynamic=False) if self.threats else None
        self.piece_states = torch.compile(self.piece_states, dynamic=False) if self.states else None

    def targets(self, sq, valid, code):
        """For each piece its 28 candidate targets (squares, 64 for none, and
        piece codes, 12 for none) and which of them it really attacks: the
        first piece on each of the eight lines from it, and the squares a
        knight, king or pawn of either colour would attack; which of them
        count depends on its type. Kings are never targets."""
        rays, leaps, slots, index = self.tables
        n = sq.shape[0]
        code = torch.where(valid, code, 12)
        board = torch.full((n, 65), 12, dtype=torch.long, device=sq.device)
        board.scatter_(1, torch.where(valid, sq, 64), code)
        board[:, 64] = 12
        line = rays[sq]  # [n, 32, 8, 7]
        hits = (board != 12).gather(1, line.reshape(n, -1)).reshape(line.shape)
        first = hits.int().argmax(-1, keepdim=True)
        nearest = torch.where(hits.any(-1), line.gather(-1, first).squeeze(-1), 64)
        target_sq = torch.cat((nearest, leaps[sq]), 2)  # [n, 32, 28]
        target = board.gather(1, target_sq.reshape(n, -1)).reshape(target_sq.shape)
        real = slots[code] & (target != 12) & (target % 6 != KING)
        return code, target_sq, target, real

    def piece_states(self, sq, valid, code):
        """Input sets 3 and 4: each piece's state, 1 if a piece of the
        opponent attacks it, plus 2 if one of its own side does, plus (set 4)
        4 if a piece of the opponent worth less attacks it; 0 for kings."""
        n = sq.shape[0]
        code, target_sq, target, real = self.targets(sq, valid, code)
        enemy = (target // 6) != (code // 6)[:, :, None]
        attacked = torch.zeros(n, 65, dtype=torch.long, device=sq.device)
        attacked.scatter_(1, torch.where(real & enemy, target_sq, 64).reshape(n, -1), 1)
        defended = torch.zeros(n, 65, dtype=torch.long, device=sq.device)
        defended.scatter_(1, torch.where(real & ~enemy, target_sq, 64).reshape(n, -1), 1)
        state = attacked.gather(1, sq) + 2 * defended.gather(1, sq)
        if self.lesser:
            value = self.value[code][:, :, None] < self.value[target]
            cheap = torch.zeros(n, 65, dtype=torch.long, device=sq.device)
            cheap.scatter_(1, torch.where(real & enemy & value, target_sq, 64).reshape(n, -1), 1)
            state = state + 4 * cheap.gather(1, sq)
        return torch.where(valid, state, 0)

    def threat_views(self, sq, valid, code, flips):
        """Threat features of each position for each view (flip per position),
        as [n, 896] with THREAT_FEATURES where there is none."""
        index = self.tables[3]
        n = sq.shape[0]
        code, target_sq, target, real = self.targets(sq, valid, code)
        if not self.pawn_targets:
            real &= target % 6 != 0
        target_sq = target_sq.clamp(max=63)
        out = []
        for persp, flip in enumerate(flips):
            a = (((code // 6) ^ persp) * 6 + code % 6).clamp(max=11)
            v = (((target // 6) ^ persp) * 5 + target % 6).clamp(max=9)
            frm = sq ^ flip[:, None]
            to = target_sq ^ flip[:, None, None]
            i = index[((a[:, :, None] * 10 + v) * 64 + frm[:, :, None]) * 64 + to]
            out.append(torch.where(real & (i >= 0), i, THREAT_FEATURES).reshape(n, -1))
        return out

    @staticmethod
    def bags(idx):
        """The real features of all rows in one list, and where each row's
        begin: a position has 20 threats on average and at most 256, so a
        padded table would be mostly padding."""
        real = idx < THREAT_FEATURES
        counts = real.sum(1)
        return idx[real], torch.cumsum(counts, 0) - counts

    def __call__(self, rec):
        n = rec.shape[0]
        r = rec.long()
        bits = ((r[:, 0:8].unsqueeze(2) >> self.shifts) & 1).reshape(n, 64)
        # Squares of the pieces in ascending order, 64 where there is none;
        # the piece codes are stored in the same order.
        sq = torch.where(bits.bool(), self.squares, 64).sort(dim=1).values[:, :32]
        valid = sq < 64
        sq = sq.clamp(max=63)
        pcs = r[:, 8:24]
        code = torch.stack((pcs & 15, pcs >> 4), dim=2).reshape(n, 32)
        colour, kind = code // 6, code % 6

        score = r[:, 24] | (r[:, 25] << 8)
        score = torch.where(score >= 32768, score - 65536, score).float()
        result = r[:, 26].float() / 2
        stm = r[:, 27] & 1
        # Games with random moves in them carry no usable result.
        trusted = ((r[:, 27] & EXPLORED_FLAG) == 0).float()
        kw, kb = r[:, 28], r[:, 29] ^ 56

        state = self.piece_states(sq, valid, code) if self.states else 0

        def view(king, flip, own):
            mirror = ((king & 7) >= 4).long() * 7
            k = king ^ mirror
            bucket = self.kb[(k >> 3) * 4 + (k & 7)]
            side = colour if own == 0 else 1 - colour
            idx = bucket[:, None] * self.per + state * 768 + side * 384 + kind * 64 + (sq ^ flip ^ mirror[:, None])
            return torch.where(valid, idx, self.pad), flip ^ mirror

        (white, w_flip), (black, b_flip) = view(kw, 0, 0), view(kb, 56, 1)
        white_to_move = (stm == 0)[:, None]
        us = torch.where(white_to_move, white, black)
        them = torch.where(white_to_move, black, white)
        if self.threats:
            w_threats, b_threats = self.threat_views(sq, valid, code, (w_flip, b_flip))
            us = (us, self.bags(torch.where(white_to_move, w_threats, b_threats)))
            them = (them, self.bags(torch.where(white_to_move, b_threats, w_threats)))
        bucket = ((valid.sum(1) - 2) // 4).clamp(0, OUTPUT_BUCKETS - 1)
        flip = stm == 1
        score = torch.where(flip, -score, score)
        result = torch.where(flip, 1 - result, result)
        return us, them, bucket, score, result, trusted


def subsample(n, limit=2_000_000):
    """Which of n positions fit_scale looks at: all, or a fixed sample of `limit`."""
    return np.random.default_rng(0).choice(n, limit, replace=False) if n > limit else slice(None)


def fit_scale(score, result):
    """The k for which sigmoid(score / k) best predicts the games' results.

    It measures the units a file's scores are in. Each generation of data is
    labelled by a different evaluation, and their centipawns are not the
    same size: the same advantage was called 140 by the hand-written
    evaluation, 375 by the first network and 215 by the second.
    """
    pick = subsample(len(score))
    score, result = score[pick].astype(np.float64), result[pick].astype(np.float64)

    def loss(k):
        return float(np.mean((1 / (1 + np.exp(-score / k)) - result) ** 2))

    grid = np.geomspace(30, 3000, 47)
    best = min(grid, key=loss)
    for step in (1.05, 1.01, 1.002):
        best = min((best / step ** i for i in range(-5, 6)), key=loss)
    return float(best)


LOOK_TERMS = 24  # positions look_ahead looks at after each one


def look_ahead(score, ply, own_only, decay, k, terms=LOOK_TERMS, beside=None):
    """Each position's score mixed with the scores its game reached afterwards.

    The records of a game follow each other in the file, so the score of the
    position a few moves later is known: it is the verdict of a search that
    started deeper in the line that was actually played. The mix is done on
    winning chances, sigmoid(score / k), with weights falling by `decay` per
    position: (1 - decay) for the position itself, (1 - decay) * decay for
    the next one, and so on, the rest going to the last one looked at. A game
    ends where the ply counter stops rising. Positions marked in `own_only`
    keep their own score (games with random moves in them, where what came
    later says nothing about what came before). Positions marked in `beside`
    follow their game in the file and belong to no line at all: where that
    mark changes a game ends too, so that no game looks into them.

    The answer for a position depends only on it and the `terms` records
    after it, so a file can be done a piece at a time (RecordFile).
    """
    n = len(score)
    rising = ply[1:] > ply[:-1]
    if beside is not None:
        rising &= beside[1:] == beside[:-1]
    # The last position of each one's game, and how many come after it there.
    end = np.where(np.r_[~rising, True], np.arange(n, dtype=np.int32), n)
    end = np.minimum.accumulate(end[::-1])[::-1]
    left = np.minimum(end - np.arange(n, dtype=np.int32), 255).astype(np.uint8)
    chance = np.zeros(n + terms, dtype=np.float32)
    chance[:n] = 1 / (1 + np.exp(-score.astype(np.float32) / k))
    at_end = chance[end]
    # Term t is the chance t positions later, or at the end of the game if
    # that comes first; added up in the same order and precision as ever.
    mixed = np.zeros(n, dtype=np.float32)
    for t in range(terms):
        mixed += (1 - decay) * decay ** t * np.where(left < t, at_end, chance[t: n + t])
    mixed += decay ** terms * np.where(left < terms, at_end, chance[terms: n + terms])
    mixed[own_only] = chance[:n][own_only]
    mixed = np.clip(mixed, 1e-4, 1 - 1e-4)
    return np.clip(np.rint(k * np.log(mixed / (1 - mixed))), -32767, 32767).astype("<i2")


SCAN = 1 << 22  # records read at a time when a file is gone through


def read_records(path, first, last):
    return np.fromfile(path, dtype=np.uint8, count=(last - first) * RECORD,
                       offset=first * RECORD).reshape(-1, RECORD)


def plies(data):
    return data[:, 30:32].copy().view("<u2")[:, 0].astype(np.int32)


class RecordFile:
    """One file of records, read a piece at a time and never held whole.

    Which positions are held out, which are trained on and towards what come
    out exactly as if the whole file were read at once. The file is gone
    through once, slice by slice, to count and to look ahead (each slice
    read together with the LOOK_TERMS records after it, which is all that
    looking ahead needs); the targets that gives are kept in a nameless
    scratch file in `scratch`, 2 bytes a record, so that later passes only
    read.
    """

    def __init__(self, path, args, scratch=None):
        self.path, self.args = path, args
        self.rows = Path(path).stat().st_size // RECORD
        self.factor = None
        slices = [(first, min(first + SCAN, self.rows)) for first in range(0, self.rows, SCAN)]
        if args.normalise:
            # Bring this file's scores into common units (see fit_scale).
            scores, results = [], []
            for first, last in slices:
                data = read_records(path, first, last)
                quiet, score, _, _ = self.classify(data)
                trusted = quiet & ((data[:, 27] & EXPLORED_FLAG) == 0) & (np.abs(score.astype(np.int32)) <= args.max_score)
                scores.append(score[trusted])
                results.append(data[trusted, 26])
            score, result = np.concatenate(scores), np.concatenate(results)
            del scores, results
            pick = subsample(len(score))
            k = fit_scale(score[pick], result[pick] / 2)
            del score, result
            self.factor = args.normalise / k
            print(f"{path}: scores predict results best at k = {k:.0f}, multiplied by {self.factor:.3f}")
        # Count what is kept, to know how much of the start is held out.
        self.targets = tempfile.TemporaryFile(dir=scratch) if args.lookahead else None
        self.extreme = self.noisy = 0
        counts, early = [], []
        with ThreadPoolExecutor(Loader.THREADS) as pool:
            for extreme, noisy, kept, young, target in pool.map(lambda s: self.scan(*s), slices):
                self.extreme += extreme
                self.noisy += noisy
                counts.append(kept)
                early.append(young)
                if target is not None:
                    self.targets.write(target.tobytes())
        if self.targets is not None:
            self.targets.flush()
        # Games are stored whole, so the start of a file is a set of games
        # the training never sees. Holding out part of every file keeps the
        # held-out set the same mixture as the training set, and taking it
        # from the start keeps it the same games while a file is still growing.
        # The held-out positions keep their own scores, so that their error
        # stays comparable between runs.
        kept = sum(counts)
        head = min(kept // 50, 500_000)
        cum = np.cumsum(counts)
        # The slice in which the first trained position lies, and the record
        # where training starts: that of the kept position numbered `head`.
        where = int(np.searchsorted(cum, head, side="right"))
        self.start, held, early_before = self.rows, [], sum(early[:where])
        for i in range(min(where + 1, len(slices))):
            first, last = slices[i]
            data = read_records(path, first, last)
            _, score, _, keep = self.classify(data)
            sel = np.flatnonzero(keep)
            data = data[sel]
            data[:, 24:26] = score[sel].view(np.uint8).reshape(-1, 2)
            held.append(data)
            if i == where:
                rank = head - (int(cum[i - 1]) if i else 0)
                self.start = first + int(sel[rank])
                if args.min_ply:
                    early_before += int((plies(data[:rank]) < args.min_ply).sum())
        self.held = np.concatenate(held)[:head] if held else np.empty((0, RECORD), np.uint8)
        self.skipped = sum(early) - early_before
        self.train = kept - head - self.skipped

    def scan(self, first, last):
        """Counts over records first..last, and their targets if looking ahead."""
        args, m = self.args, last - first
        data = read_records(self.path, first, min(last + LOOK_TERMS, self.rows) if args.lookahead else last)
        quiet, score, steady, keep = self.classify(data)
        target = None
        if args.lookahead:
            # The whole game is needed to look ahead, so this is done before
            # any position is dropped.
            target = look_ahead(score, plies(data), (data[:, 27] & EXPLORED_FLAG) != 0, args.lookahead,
                                args.sigmoid_scale, beside=(data[:, 27] & SIBLING_FLAG) != 0)[:m]
        data, quiet, steady, keep = data[:m], quiet[:m], steady[:m], keep[:m]
        early = int((keep & (plies(data) < args.min_ply)).sum()) if args.min_ply else 0
        return int((quiet & ~steady).sum()), int((~quiet).sum()), int(keep.sum()), early, target

    def classify(self, data):
        """Each record's score in this file's units, and which records are used."""
        args, flags = self.args, data[:, 27]
        # Positions whose best move was a capture or promotion are marked by
        # the generator and are not evaluation targets.
        quiet = (flags & NOISY_FLAG) == 0
        if args.keep_noisy:
            quiet[:] = True
        score = data[:, 24:26].copy().view("<i2")[:, 0]
        if self.factor is not None:
            score = np.clip(np.rint(score * self.factor), -32767, 32767).astype("<i2")
        steady = quiet & (np.abs(score.astype(np.int32)) <= args.max_score)
        keep = steady & ((flags & SIBLING_FLAG) == 0) if args.no_siblings else steady
        return quiet, score, steady, keep

    def pieces(self, size):
        """The trained part of the file as (file, first record, end) pieces."""
        return [(self, first, min(first + size, self.rows)) for first in range(self.start, self.rows, size)]

    def prepare(self, first, last):
        """The training records among records first..last, scores replaced by targets."""
        args = self.args
        data = read_records(self.path, first, last)
        _, target, _, keep = self.classify(data)
        if self.targets is not None:
            target = np.frombuffer(os.pread(self.targets.fileno(), (last - first) * 2, first * 2), dtype="<i2")
        if args.min_ply:
            keep &= plies(data) >= args.min_ply
        # Whole records at a time, which is faster than selecting rows.
        out = data.view(f"V{RECORD}").reshape(-1)[keep].view(np.uint8).reshape(-1, RECORD)
        out[:, 24:26] = target[keep].view(np.uint8).reshape(-1, 2)
        return out


class Loader:
    """Endless random loads of the training pieces, prepared in the background.

    Each pass over the data visits the pieces in a new random order, MIX of
    them at a time, so that a load holds positions from many files and
    games. One thread reads and prepares the next load into page-locked
    memory while the card trains on the current one; handing it over is a
    single asynchronous copy. Many small pieces rather than a few large ones
    keep each load, above all the last one, which gets the smallest steps,
    a fair sample of the whole.
    """

    MIX = 256  # pieces per load: at the default --chunk, reads of 16 MB
    THREADS = 2  # pieces prepared at once (numpy lets go of the interpreter lock)

    def __init__(self, pieces, rows, seed, device, start=None):
        self.pieces = pieces
        self.order = torch.Generator().manual_seed(seed)
        # The stream starts at the beginning, or at a load an earlier Loader
        # gave as `where`: the order's state at the start of that load's
        # pass and the load's place in the pass (for a resumed run).
        self.skip = 0
        if start is not None:
            self.order.set_state(start[0])
            self.skip = start[1]
        self.where = None
        self.host = torch.empty((rows, RECORD), dtype=torch.uint8, pin_memory=True)
        self.card = torch.empty((rows, RECORD), dtype=torch.uint8, device=device)
        self.ready, self.free = queue.Queue(1), queue.Queue(1)
        # The training thread needs the interpreter for a moment every step;
        # by default it would wait up to 5 ms for a preparing thread to let go.
        sys.setswitchinterval(1e-4)
        threading.Thread(target=self.run, daemon=True).start()

    def run(self):
        try:
            host = self.host.numpy()
            with ThreadPoolExecutor(self.THREADS) as pool:
                while True:
                    state = self.order.get_state()
                    order = torch.randperm(len(self.pieces), generator=self.order).tolist()
                    for g in range(self.skip * self.MIX, len(order), self.MIX):
                        at = 0
                        group = [self.pieces[i] for i in order[g: g + self.MIX]]
                        for part in pool.map(lambda p: p[0].prepare(p[1], p[2]), group):
                            host[at: at + len(part)] = part
                            at += len(part)
                        self.ready.put((at, (state, g // self.MIX)))
                        self.free.get().synchronize()
                    self.skip = 0
        except BaseException as e:
            self.ready.put((e, None))

    def next(self):
        """The next load, on the card."""
        at, where = self.ready.get()
        if isinstance(at, BaseException):
            raise at
        self.where = where
        # The card copy waits for the batches already queued from the last load.
        self.card[:at].copy_(self.host[:at], non_blocking=True)
        done = torch.cuda.Event()
        done.record()
        self.free.put(done)
        return self.card[:at]


def trunc_div(a, b):
    q = abs(a) // abs(b)
    return q if (a >= 0) == (b >= 0) else -q


def integer_eval(net, quantised, rec):
    """The engine's exact integer arithmetic for one record, in plain Python."""
    ft_w, ft_b, out_w, out_b, qb, ft_t = quantised
    occ = int.from_bytes(bytes(rec[0:8]), "little")
    nibbles = [n for b in rec[8:24] for n in (int(b) & 15, int(b) >> 4)]
    pieces = [(nibbles[i], sq) for i, sq in enumerate(s for s in range(64) if occ >> s & 1)]
    stm, kings = int(rec[27]) & 1, (int(rec[28]), int(rec[29]))
    acc = []
    for persp in (0, 1):
        k = kings[persp] ^ (persp * 56)
        mirror = 7 if (k & 7) >= 4 else 0
        k ^= mirror
        bucket = net.king_buckets[(k >> 3) * 4 + (k & 7)]
        a = ft_b.copy()
        states = threat_tables().states({sq: code for code, sq in pieces}, net.states == 8) if net.states > 1 else {}
        for code, sq in pieces:
            a += ft_w[bucket * 768 * net.states + states.get(sq, 0) * 768
                      + ((code // 6) ^ persp) * 384 + (code % 6) * 64 + (sq ^ (persp * 56) ^ mirror)]
        assert np.abs(a).max() < 32768, "accumulator would overflow 16 bits"
        if ft_t is not None and net.pair:
            # Kept apart in the engine and added before clamping; the sum
            # is the same.
            board = {sq: code for code, sq in pieces}
            for f in threat_tables().features(board, persp, persp * 56 ^ mirror, net.threats != 2):
                a[: net.threat_width] += ft_t[f]
        acc.append(np.clip(a, 0, QA))
    ob = min((len(pieces) - 2) // 4, OUTPUT_BUCKETS - 1)
    h = net.hidden
    total = int((acc[stm] ** 2 * out_w[ob, :h]).sum() + (acc[stm ^ 1] ** 2 * out_w[ob, h:]).sum())
    return trunc_div((trunc_div(total, QA) + int(out_b[ob])) * SCALE, QA * qb)


def calibration_records(files, count, seed, device):
    """About `count` training positions from random places in the files, on the card."""
    pieces = [p for f in files for p in f.pieces(1 << 16)]
    parts, have = [], 0
    for i in np.random.default_rng(seed).permutation(len(pieces)):
        f, first, last = pieces[i]
        parts.append(f.prepare(first, last))
        have += len(parts[-1])
        if have >= count:
            break
    return torch.from_numpy(np.concatenate(parts)[:count]).to(device)


@torch.no_grad()
def fit_output_rounding(net, quantised, records, unpack):
    """Output weights rounded up or down so that the integer network best matches the float one.

    Rounding every output weight to the nearest integer leaves errors that
    add up over all 2 x hidden terms, and since squared activations are never
    negative they do not even cancel on average: at 768 wide (output scale
    126) nearest rounding moved the evaluation by 6 cp on average, 2 cp of it
    one way, and cost 0.7-0.8% of held-out loss. Given the accumulators, which
    are rounded as before, the output is linear in these weights, so the best
    choice for a set of positions is an integer least-squares problem per
    output bucket. It is solved by coordinate descent on its normal
    equations, starting from nearest rounding, each weight kept to the
    integer just below or above its exact value (allowed to go further, a few
    weights of neurons that are rarely active moved far and made rare
    positions worse). The bias is fitted along with them. The target is the
    float network, so the fit also takes up the systematic part of the
    feature weights' rounding. The file format and the engine are unchanged.
    """
    ft_w, ft_b, out_w, out_b, qb, ft_t = quantised
    h, device, n = net.hidden, records.device, 2 * net.hidden + 1
    table = torch.cat((torch.from_numpy(ft_w), torch.zeros(1, h, dtype=torch.int64))).to(device)
    ft_bias = torch.from_numpy(ft_b).to(device)
    threat_table = None if ft_t is None or not net.pair else \
        torch.cat((torch.from_numpy(ft_t), torch.zeros(1, net.threat_width, dtype=torch.int64))).to(device)

    def accumulator(idx):
        if isinstance(idx, tuple):
            (flat, offsets), n = idx[1], len(idx[0])
            bag = torch.bucketize(torch.arange(len(flat), device=device), offsets, right=True) - 1
            threats = torch.zeros(n, net.threat_width, dtype=torch.int64, device=device).index_add_(0, bag, threat_table[flat])
            return table[idx[0]].sum(1) + F.pad(threats, (0, h - net.threat_width)) + ft_bias
        return table[idx].sum(1) + ft_bias
    # A few dozen threat rows per position: smaller pieces at a time.
    chunk = 2048 if ft_t is None else 256
    # In the engine's units the output is (sum a^2 w / QA + b) / (QA qb), so
    # with x = (a^2 / QA for both sides, 1) it is x . (w, b) / (QA qb).
    gram = torch.zeros(OUTPUT_BUCKETS, n, n, dtype=torch.float64, device=device)
    cross = torch.zeros(OUTPUT_BUCKETS, n, dtype=torch.float64, device=device)
    for i in range(0, len(records), chunk):
        us, them, bucket = unpack(records[i: i + chunk])[:3]
        sides = [accumulator(idx).clamp(0, QA).double() ** 2 / QA for idx in (us, them)]
        x = torch.cat(sides + [torch.ones(len(bucket), 1, dtype=torch.float64, device=device)], 1)
        target = net(us, them, bucket).double() * (QA * qb)
        for k in range(OUTPUT_BUCKETS):
            m = bucket == k
            gram[k] += x[m].t() @ x[m]
            cross[k] += x[m].t() @ target[m]
    out_w, out_b = out_w.copy(), out_b.copy()
    exact = net.out_w.detach().double().cpu().numpy() * qb
    for k in range(OUTPUT_BUCKETS):
        g, c = gram[k].cpu().numpy(), cross[k].cpu().numpy()
        w = np.r_[out_w[k], out_b[k]].astype(np.float64)
        lo = np.r_[np.clip(np.floor(exact[k]), -127, 127), -np.inf]
        hi = np.r_[np.clip(np.ceil(exact[k]), -127, 127), np.inf]
        slope = g @ w - c  # half the gradient of the squared error
        for _ in range(100):
            moved = False
            for j in np.flatnonzero(g.diagonal() > 0):
                step = np.clip(np.rint(w[j] - slope[j] / g[j, j]), lo[j], hi[j]) - w[j]
                if step:
                    w[j] += step
                    slope += step * g[j]
                    moved = True
            if not moved:
                break
        out_w[k], out_b[k] = w[:-1], w[-1]
    if QA * QA * int(np.abs(out_w).sum(1).max()) >= 2 ** 31:
        print("fitted output weights could overflow the engine's sum: kept nearest rounding")
        return quantised
    print(f"output weights fitted on {len(records):,} training positions: "
          f"{int((out_w != quantised[2]).sum()):,} of {out_w.size:,} rounded the other way")
    return ft_w, ft_b, out_w, out_b, qb, ft_t


def check_threat_features(unpack, records):
    """The GPU's threat features must be those of the plain-Python enumeration."""
    flat, offsets = (t.cpu().numpy() for t in unpack(records)[0][1])
    rows = np.split(flat, offsets[1:])
    for rec, row in zip(records.cpu().numpy(), rows):
        occ = int.from_bytes(bytes(rec[0:8]), "little")
        nibbles = [n for b in rec[8:24] for n in (int(b) & 15, int(b) >> 4)]
        board = {sq: nibbles[i] for i, sq in enumerate(s for s in range(64) if occ >> s & 1)}
        stm = int(rec[27]) & 1
        k = int(rec[28 + stm]) ^ (stm * 56)
        flip = stm * 56 ^ (7 if (k & 7) >= 4 else 0)
        expected = sorted(threat_tables().features(board, stm, flip, unpack.pawn_targets))
        got = sorted(int(x) for x in row if x < THREAT_FEATURES)
        if got != expected:
            raise SystemExit(f"threat features of {record_fen(rec)} differ: GPU {got}, Python {expected}")
    print(f"threat features found on the GPU match the plain enumeration on {len(rows)} positions")

def check_piece_states(unpack, records):
    """The GPU's piece states (input set 3) must be those of the plain-Python enumeration."""
    us = unpack(records)[0].cpu().numpy()
    for rec, row in zip(records.cpu().numpy(), us):
        occ = int.from_bytes(bytes(rec[0:8]), "little")
        nibbles = [n for b in rec[8:24] for n in (int(b) & 15, int(b) >> 4)]
        board = {sq: nibbles[i] for i, sq in enumerate(s for s in range(64) if occ >> s & 1)}
        states = threat_tables().states(board, unpack.lesser)
        expected = [states[sq] for sq in sorted(board)]
        got = [int(x) % unpack.per // 768 for x in row[: len(board)]]
        if got != expected:
            raise SystemExit(f"piece states of {record_fen(rec)} differ: GPU {got}, Python {expected}")
    print(f"piece states found on the GPU match the plain enumeration on {len(us)} positions")



def record_fen(rec):
    occ = int.from_bytes(bytes(rec[0:8]), "little")
    nibbles = [n for b in rec[8:24] for n in (int(b) & 15, int(b) >> 4)]
    board, i = {}, 0
    for sq in range(64):
        if occ >> sq & 1:
            board[sq] = "PNBRQKpnbrqk"[nibbles[i]]
            i += 1
    rows = []
    for rank in range(7, -1, -1):
        row, empty = "", 0
        for file in range(8):
            piece = board.get(rank * 8 + file)
            if piece is None:
                empty += 1
            else:
                row += (str(empty) if empty else "") + piece
                empty = 0
        rows.append(row + (str(empty) if empty else ""))
    return "/".join(rows) + (" w" if rec[27] & 1 == 0 else " b") + " - - 0 1"


def verify_against_engine(net, quantised, net_path, records, engine):
    """The engine must reproduce the integer evaluation exactly."""
    expected = [integer_eval(net, quantised, r) for r in records]
    script = f"setoption name EvalFile value {net_path}\n"
    for r in records:
        script += f"position fen {record_fen(r)}\neval\n"
    out = subprocess.run([engine], input=script + "quit\n", capture_output=True, text=True, timeout=120).stdout
    got = [int(line.split()[2]) for line in out.splitlines() if line.startswith("network evaluation:")]
    if got != expected:
        bad = [(record_fen(r), e, g) for r, e, g in zip(records, expected, got) if e != g]
        raise SystemExit(f"engine disagrees with the trainer on {len(bad)} of {len(expected)} positions "
                         f"(engine answered {len(got)}); first: {bad[:3]}\n{out[-400:]}")
    print(f"engine reproduces the network exactly on {len(expected)} positions")


CHECKPOINT = "morumori-train-1"  # format of the checkpoint files
# Arguments that may change when a run is resumed: they do not change what is trained.
RESUME_FREE = ("resume", "checkpoint_minutes", "engine")


def data_fingerprint(paths):
    """The record files as [path, size] pairs: a run resumes only on the same data."""
    return [[str(p), Path(p).stat().st_size] for p in paths]


def check_resumable(saved, path, args, defaults):
    """Refuses to continue a checkpoint with other data or other settings.

    A setting added after the checkpoint was written counts as having had
    its default then.
    """
    if saved["data"] != data_fingerprint(args.data):
        sys.exit(f"cannot resume {path}: it was trained on other data\n  then: "
                 + ", ".join(f"{p} ({s:,} bytes)" for p, s in saved["data"]) + "\n  now:  "
                 + ", ".join(f"{p} ({s:,} bytes)" for p, s in data_fingerprint(args.data)))
    then = {k: v for k, v in {**defaults, **saved["args"]}.items() if k not in RESUME_FREE}
    now = {k: v for k, v in vars(args).items() if k not in RESUME_FREE}
    changed = sorted(k for k in then.keys() | now.keys() if then.get(k) != now.get(k))
    if changed:
        sys.exit(f"cannot resume {path}: it was trained with other settings: "
                 + ", ".join(f"--{k.replace('_', '-')} {then.get(k)} (now {now.get(k)})" for k in changed))


def save_checkpoint(path, state):
    """Writes `state` to `path` whole or not at all: to a temporary file, then renamed over it."""
    tmp = path.with_name(path.name + ".tmp")
    with open(tmp, "wb") as f:
        torch.save(state, f)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--data", nargs="+", required=True, help="record files")
    ap.add_argument("--out", required=True, help="network file to write")
    ap.add_argument("--hidden", type=int, default=256)
    ap.add_argument("--king-buckets", type=int, default=1, choices=sorted(king_bucket_layouts()))
    ap.add_argument("--shared-inputs", action="store_true",
                    help="with several king buckets, learn a part common to all of them (see Net)")
    ap.add_argument("--threats", type=int, nargs="?", const=1, default=0, choices=(0, 1, 2, 3, 4, 5),
                    help="also give the network threat inputs (which piece attacks or defends which; "
                         "src/threats.rs, docs/threat-inputs.md): 1 all, 2 without pawns as targets, "
                         "3 instead each piece's input says whether it is attacked and whether defended, "
                         "4 also whether a piece worth less attacks it, 5 like 3 with the state "
                         "differences as 8-bit rows (on the first --threat-width values)")
    ap.add_argument("--threat-width", type=int, default=0,
                    help="accumulator values the threat inputs (or with --threats 5 the state rows) feed, from the first (default all)")
    ap.add_argument("--epochs", type=float, default=16, help="passes over the data")
    ap.add_argument("--batch", type=int, default=16384)
    ap.add_argument("--lr", type=float, default=4e-3)
    ap.add_argument("--final-lr", type=float, default=3e-6)
    ap.add_argument("--schedule", choices=("exp", "cosine"), default="cosine",
                    help="how the learning rate falls from --lr to --final-lr: by a constant factor "
                         "per step, or along half a cosine (stays high for longer)")
    ap.add_argument("--warmup", type=float, default=0.0, metavar="FRACTION",
                    help="raise the learning rate from nothing over this share of the steps "
                         "(0.02 is the first 2%%) before the schedule takes over")
    ap.add_argument("--min-ply", type=int, default=0,
                    help="do not train on positions before this ply of their game; "
                         "the held-out positions are not affected")
    ap.add_argument("--wdl", type=float, default=0.1, help="weight of the game result against the search score")
    ap.add_argument("--teacher", metavar="FILE",
                    help="a network of our own (the .pt beside a .nnue, or a checkpoint) whose "
                         "evaluation, computed on each batch, is mixed into the search score as the "
                         "target: knowledge distillation from a wider network into a faster one. Its "
                         "output is first rescaled to the data's units on the held-out positions "
                         "(fit_teacher_scale). The held-out loss stays against the usual targets")
    ap.add_argument("--teacher-weight", type=float, default=0.5, metavar="W",
                    help="with --teacher, the score part of the target is (1 - W) x the search score "
                         "and W x the teacher; the result keeps its --wdl weight")
    ap.add_argument("--max-score", type=int, default=4000, help="drop positions with a larger |score|")
    ap.add_argument("--no-siblings", action="store_true",
                    help="leave out the positions beside the games (datagen `siblings`), "
                         "to compare a data set with and without them")
    ap.add_argument("--keep-noisy", action="store_true",
                    help="also train on positions whose best move was a capture or promotion, "
                         "which are normally left out because their score is not a static one")
    ap.add_argument("--normalise", type=float, default=0.0, metavar="K",
                    help="rescale every file's scores so that sigmoid(score / K) best predicts that "
                         "file's game results, putting data labelled by different evaluations into "
                         "the same units; 0 leaves the scores as they are")
    ap.add_argument("--lookahead", type=float, default=0.9, metavar="DECAY",
                    help="mix each position's score with the scores of the positions that followed it "
                         "in its game, each counting DECAY times the one before (see look_ahead); "
                         "0 uses the position's own score only. 0.9 with --weight-decay 0.1 measured "
                         "+22 to +30 Elo over plain targets; without the decay it did nothing")
    ap.add_argument("--sigmoid-scale", type=float, default=SCALE,
                    help="centipawns per unit when scores are squashed for the loss; larger values "
                         "put more weight on getting big advantages right")
    ap.add_argument("--loss-power", type=float, default=2.0,
                    help="exponent of the error in the training loss; above 2 concentrates on the "
                         "positions the network gets most wrong (held-out loss is always squared error)")
    ap.add_argument("--weight-decay", type=float, default=0.1,
                    help="AdamW weight decay: 0.1 gave the lowest held-out loss and the best play "
                         "of 0 to 1.0 (HISTORY.md)")
    ap.add_argument("--pin-scale", type=float, default=170.0, metavar="K",
                    help="multiply the finished network's output so that sigmoid(evaluation / K) "
                         "best predicts the results of the games in --pin-data: gives every network "
                         "the same size of numbers, which the search's margins depend on. 170 is where "
                         "the search of 0.2.x plays best (HISTORY.md); 0 leaves the output as trained")
    ap.add_argument("--pin-data", default="data/pin-reference.bin",
                    help="positions on which --pin-scale measures the size; keep them the same from "
                         "one network to the next (default: the held-out positions of 0.2.1's training)")
    ap.add_argument("--output-scale", type=float, default=1.0,
                    help="multiply the finished network's output by this before export, "
                         "to study how the search responds to the scale of the evaluation")
    ap.add_argument("--output-rounding", choices=("fit", "nearest"), default="fit",
                    help="how the output weights are rounded to integers at export: each up or down so "
                         "that the integer network best matches the float one on training positions "
                         "(fit_output_rounding; halved the rounding error and removed the 0.8%% of "
                         "held-out loss it cost the 768-wide network), or each to the nearest integer")
    ap.add_argument("--fit-positions", type=int, default=2_000_000,
                    help="training positions --output-rounding fit is fitted on")
    ap.add_argument("--chunk", type=int, default=128_000_000, metavar="POSITIONS",
                    help="positions held on the graphics card at a time. With more training data "
                         "than this, the data stays on disk and each pass reads it a load of this "
                         "size at a time, made of random pieces of every file (see Loader), so the "
                         "size of the data is limited by neither RAM nor the card")
    ap.add_argument("--eager", action="store_true",
                    help="launch every step's kernels one by one with the unfused optimizer, as "
                         "before 2026-12-15: slower, and reproduces earlier networks bit for bit "
                         "(the default replays each step as one CUDA graph, results differ in the "
                         "last bits)")
    ap.add_argument("--resume", metavar="FILE",
                    help="a checkpoint (<out> with .ckpt for .nnue) continues its interrupted run from "
                         "the step it was written at, on the same data and settings; a .pt file of "
                         "weights starts from those weights")
    ap.add_argument("--checkpoint-minutes", type=float, default=5.0, metavar="M",
                    help="every M minutes and when the steps are done, save the whole state of the "
                         "training to <out> with .ckpt for .nnue, for --resume; deleted once the "
                         "network is written and checked. 0 saves none")
    ap.add_argument("--engine", default="target/release/MoruMori-1", help="binary used to verify the export; it must be built for this network shape "
                         "(\"none\" skips the check)")
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()

    # A checkpoint holds everything a run needs to go on exactly as if it had
    # not stopped: the network, the optimizer, the step (the learning rate
    # follows from it), the place in the stream of data with the random
    # state that shuffled it, and the settings and data it is valid for.
    checkpoint_path = Path(args.out).with_suffix(".ckpt")
    resumed = weights = None
    if args.resume:
        saved = torch.load(args.resume, map_location="cpu")
        if isinstance(saved, dict) and saved.get("format") == CHECKPOINT:
            check_resumable(saved, args.resume, args, {k: ap.get_default(k) for k in vars(args)})
            resumed = saved
        else:
            weights = saved
        del saved
    if checkpoint_path.exists() and not (resumed and Path(args.resume).resolve() == checkpoint_path.resolve()):
        sys.exit(f"{checkpoint_path} holds an interrupted run: continue it with --resume {checkpoint_path}, "
                 f"or delete it to start again")

    torch.manual_seed(args.seed)
    device = "cuda"
    # Full-precision products: the reduced-precision mode is under a tenth
    # faster here and perturbs every accumulator.
    torch.backends.cuda.matmul.allow_tf32 = False

    # Scratch files for the targets go beside the network, not to /tmp,
    # which may be memory.
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    files = [RecordFile(path, args, Path(args.out).parent) for path in args.data]
    n = sum(f.train for f in files)
    val = torch.from_numpy(np.concatenate([f.held for f in files])).to(device)
    for f in files:
        del f.held
    n_val = val.shape[0]
    extreme, noisy, skipped = (sum(getattr(f, a) for f in files) for a in ("extreme", "noisy", "skipped"))
    # Up to --chunk positions the whole set lives on the card and every pass
    # draws its batches from all of it. Beyond that it stays on disk, and the
    # passes go through it a load at a time (Loader).
    if n <= args.chunk:
        host, at = np.empty((n, RECORD), dtype=np.uint8), 0
        for f in files:
            for _, first, last in f.pieces(SCAN):
                part = f.prepare(first, last)
                host[at: at + len(part)] = part
                at += len(part)
        assert at == n, f"counted {n} training positions, found {at}"
        train, loader = torch.from_numpy(host).to(device), None
        del host
    else:
        pieces = [p for f in files for p in f.pieces(max(args.chunk // Loader.MIX, 1))]
        train, loader = None, Loader(pieces, args.chunk, args.seed, device,
                                     resumed["position"]["load"] if resumed else None)
    print(f"{n:,} training positions, {n_val:,} held out ({extreme:,} dropped for extreme scores, "
          f"{noisy:,} with a capture pending" + (f", {skipped:,} before ply {args.min_ply}" if args.min_ply else "") + ")")

    layout = king_bucket_layouts()[args.king_buckets]
    net = Net(args.hidden, layout, args.shared_inputs, args.threats, args.threat_width).to(device)
    if resumed:
        net.load_state_dict(resumed["net"])
    elif weights is not None:
        net.load_state_dict(weights)
    unpack = Unpacker(layout, device, args.threats)
    # Positions evaluated at a time outside training: threat inputs need
    # much more memory per position.
    span = 8192 if net.pair else 65536
    if net.pair and n_val:
        check_threat_features(unpack, val[:512])
    if net.states > 1 and n_val:
        check_piece_states(unpack, val[:512])
    if n_val:
        with torch.no_grad():
            sample = unpack(val[:4096])[:3]
            gap = (net(*sample) - net.forward_by_lookup(*sample)).abs().max().item()
            assert gap < 1e-4, f"the two ways of computing the network disagree by {gap}"
    teacher = teacher_unpack = None
    teacher_c = 1.0
    if args.teacher:
        teacher = load_teacher(args.teacher, device)
        if teacher.king_buckets != layout or teacher.threats != net.threats:
            teacher_unpack = Unpacker(teacher.king_buckets, device, teacher.threats)
    # Whether the training step is compiled and recorded as a CUDA graph (below).
    # Not with threat inputs: how many a batch has depends on the data.
    capture = (not args.eager and net.n_buckets == 1 and not net.threats
               and (teacher is None or (teacher.n_buckets == 1 and not teacher.threats)))
    if capture:
        # The learning rate lives on the card, so that a recorded step reads
        # the current one.
        lr = torch.tensor(args.lr, device=device)
        opt = torch.optim.AdamW(net.parameters(), lr=lr, weight_decay=args.weight_decay,
                                fused=True, capturable=True)
    else:
        lr = None
        opt = torch.optim.AdamW(net.parameters(), lr=args.lr, weight_decay=args.weight_decay,
                                fused=None if args.eager else True)
    if resumed:
        opt.load_state_dict(resumed["opt"])
        if lr is not None:
            # Loading replaced the learning rate the recorded step must read.
            opt.param_groups[0]["lr"] = lr
        torch.set_rng_state(resumed["cpu_rng"])
    steps = int(args.epochs * n / args.batch)
    floor = args.final_lr / args.lr

    warm = int(args.warmup * steps)

    def lr_factor(s):
        done = min(s, steps) / max(steps, 1)
        ramp = min(1.0, (s + 1) / warm) if warm else 1.0
        if args.schedule == "cosine":
            return ramp * (floor + (1 - floor) * 0.5 * (1 + math.cos(math.pi * done)))
        return ramp * floor ** done

    def set_lr(s):
        if lr is None:
            opt.param_groups[0]["lr"] = args.lr * lr_factor(s)
        else:
            lr.fill_(args.lr * lr_factor(s))

    def teacher_eval(rec, inputs):
        """The teacher's evaluation in the units of the data's scores."""
        if teacher_unpack is not None:
            inputs = teacher_unpack(rec)[:3]
        return teacher(*inputs) * (teacher_c * SCALE)

    def loss_on(rec, power=2.0, teach=False):
        us, them, bucket, score, result, trusted = unpack(rec)
        k = args.sigmoid_scale
        weight = args.wdl * trusted
        aim = torch.sigmoid(score / k)
        if teach:
            w = args.teacher_weight
            aim = (1 - w) * aim + w * torch.sigmoid(teacher_eval(rec, (us, them, bucket)) / k)
        target = (1 - weight) * aim + weight * result
        error = torch.sigmoid(net(us, them, bucket) * (SCALE / k)) - target
        return (error ** 2).mean() if power == 2.0 else (error.abs() ** power).mean()

    if teacher is not None:
        with torch.no_grad():
            parts, scores = [], []
            for i in range(0, n_val, span):
                chunk = val[i: i + span]
                us, them, bucket, score = unpack(chunk)[:4]
                parts.append(teacher_eval(chunk, (us, them, bucket)).cpu().numpy())
                scores.append(score.cpu().numpy())
        teacher_c = fit_teacher_scale(np.concatenate(parts), np.concatenate(scores), args.sigmoid_scale)
        del parts, scores
        # How well the teacher itself does on this run's held-out positions:
        # the loss the network being trained would have if it matched it.
        with torch.no_grad():
            total = 0.0
            for i in range(0, n_val, span):
                chunk = val[i: i + span]
                us, them, bucket, score, result, trusted = unpack(chunk)
                weight = args.wdl * trusted
                target = (1 - weight) * torch.sigmoid(score / args.sigmoid_scale) + weight * result
                p = torch.sigmoid(teacher_eval(chunk, (us, them, bucket)) / args.sigmoid_scale)
                total += ((p - target) ** 2).sum().item()
        print(f"teacher {args.teacher}: hidden {teacher.hidden}, {teacher.n_buckets} king bucket(s), "
              f"weight {args.teacher_weight}; output x {teacher_c:.3f} matches the scores best; "
              f"held-out loss {total / max(n_val, 1):.6f}")

    @torch.no_grad()
    def validate():
        total = torch.zeros((), dtype=torch.float64, device=device)
        for i in range(0, n_val, span):
            chunk = val[i: i + span]
            total += loss_on(chunk).double() * len(chunk)
        return total.item() / max(n_val, 1)

    # Where the stream of batches is: the card's random state from which the
    # current load (or pass) was shuffled, the Loader's place, and how many of
    # the load's batches have been taken. With it a resumed run draws exactly
    # the batches the interrupted one would have drawn.
    position = {"rng": None, "load": None, "done": 0}

    def batches(rng=None, skip=0):
        """Endless (records, indices of a batch among them) on the card, pass after pass."""
        while True:
            data = train if loader is None else loader.next()
            if rng is not None:
                torch.cuda.set_rng_state(rng)
                rng = None
            position["rng"], position["load"] = torch.cuda.get_rng_state(), loader and loader.where
            perm = torch.randperm(len(data), device=device)
            for i in range(skip, len(data) // args.batch):
                position["done"] = i + 1
                yield data, perm[i * args.batch: (i + 1) * args.batch]
            skip = 0

    batch = torch.empty((args.batch, RECORD), dtype=torch.uint8, device=device)

    # One step is a few hundred small kernels, too many for one Python thread
    # to launch as fast as the card runs them. So the step is recorded once as
    # a CUDA graph and replayed, after a few ordinary steps on a side stream
    # (which recording needs). Its loss and gradient are compiled first, which
    # joins the many small kernels of unpacking and the loss into a few: 40%
    # less card time per step for the 768-wide network. Compiling takes a few
    # minutes the first time and seconds once PyTorch has it cached. The
    # bucket split of several king buckets depends on the data, so that
    # shape is neither compiled nor recorded.
    # Triton's present default, set so that it does not warn of a change.
    os.environ.setdefault("TRITON_DEFAULT_FP_FUSION", "1")
    step_loss = torch.compile(loss_on) if capture else loss_on
    graph, graph_loss = None, None
    side = torch.cuda.Stream() if capture else None

    def train_step():
        loss = step_loss(batch, args.loss_power, teacher is not None)
        opt.zero_grad(set_to_none=True)
        loss.backward()
        opt.step()
        net.clip()
        # Without its graph, which would otherwise live on into the next step.
        return loss.detach()

    def step_on_card(s):
        """Step s of those of this process (a resumed run counts from 0 again)."""
        nonlocal graph, graph_loss
        if not capture:
            return train_step()
        if s < 3:
            side.wait_stream(torch.cuda.current_stream())
            with torch.cuda.stream(side):
                loss = train_step()
            torch.cuda.current_stream().wait_stream(side)
            return loss
        if graph is None:
            graph = torch.cuda.CUDAGraph()
            with torch.cuda.graph(graph):
                graph_loss = train_step()
        graph.replay()
        return graph_loss

    start, step, sampled = time.time(), 0, 0
    running = torch.zeros((), dtype=torch.float64, device=device)
    if resumed:
        step, sampled = resumed["step"], resumed["sampled"]
        running.fill_(resumed["running"])
        print(f"resuming {args.resume} at step {step:,}")
    first = timed = step
    every = args.checkpoint_minutes * 60
    saved_at = time.time()

    def checkpoint():
        # The network is the plain module (only the loss function is
        # compiled), so its state_dict has the usual names.
        save_checkpoint(checkpoint_path, {
            "format": CHECKPOINT, "args": vars(args), "data": data_fingerprint(args.data),
            "step": step, "net": net.state_dict(), "opt": opt.state_dict(),
            "cpu_rng": torch.get_rng_state(), "position": dict(position),
            "running": running.item(), "sampled": sampled})

    # Steps are queued at most this many ahead of the card. Waiting on an
    # event that blocks lets the thread sleep, instead of spinning in the
    # driver once its queue is full, and so leaves the core to the Loader.
    pace = [torch.cuda.Event(blocking=True) for _ in range(3)]
    per_epoch = n // args.batch
    if loader:
        print(f"more than --chunk {args.chunk:,}: read from disk in {len(loader.pieces)} pieces, "
              f"{Loader.MIX} at a time")
    print(f"{steps:,} steps of {args.batch:,} ({per_epoch:,} per pass), hidden {args.hidden}, "
          f"{args.king_buckets} king bucket(s){' with a shared part' if net.shared else ''}, result weight {args.wdl}")
    for data, idx in batches(*(resumed["position"]["rng"], resumed["position"]["done"]) if resumed else ()):
        if step >= steps:
            break
        pace[step % len(pace)].synchronize()
        torch.index_select(data, 0, idx, out=batch)
        set_lr(step)
        loss = step_on_card(step - first)
        pace[step % len(pace)].record()
        if step % 50 == 0:
            running += loss.detach().double()
            sampled += 1
        step += 1
        if capture and step - first == 4:
            # Speeds from here on, without the compiling.
            print(f"step compiled and recorded in {time.time() - start:.0f} s", flush=True)
            start, timed = time.time(), step
        if step % 2000 == 0 or step == steps:
            rate = (step - timed) * args.batch / (time.time() - start)
            print(f"step {step:>7,}/{steps:,}  train {running.item() / max(sampled, 1):.6f}  held-out {validate():.6f}  "
                  f"lr {args.lr * lr_factor(step):.2e}  {rate / 1e6:.2f}M positions/s", flush=True)
            running.zero_()
            sampled = 0
        if every and (step == steps or time.time() - saved_at >= every):
            checkpoint()
            saved_at = time.time()

    # Measured before any rescaling of the output: the loss of this run, and
    # two measures that mean the same whatever the settings of the run, squared
    # error against the search score alone and against the result alone.
    final_loss = validate()
    with torch.no_grad():
        against_score = against_result = against_teacher = 0.0
        for i in range(0, n_val, span):
            chunk = val[i: i + span]
            us, them, bucket, score, result, _ = unpack(chunk)
            p = torch.sigmoid(net(us, them, bucket))
            against_score += ((p - torch.sigmoid(score / SCALE)) ** 2).sum().item()
            against_result += ((p - result) ** 2).sum().item()
            if teacher is not None:
                against_teacher += ((p - torch.sigmoid(teacher_eval(chunk, (us, them, bucket)) / SCALE)) ** 2).sum().item()

    # The size of the network's numbers. The search compares the evaluation
    # with margins in centipawns, so the same network plays differently when
    # its output is multiplied by a constant, and what size training produces
    # depends on the data, the result weight and even the learning rate.
    # Measured as for the data (fit_scale): the k for which
    # sigmoid(evaluation / k) best predicts the results of a set of games.
    # The same network gives a different k on different games (345 on the
    # first network's self-play, 261 on the mix 0.2.1 was trained on), so
    # the set has to stay the same from one network to the next: a file of
    # positions kept for the purpose, or failing that this run's held-out
    # positions, which is only comparable between runs on the same data.
    reference, where = val, "this run's held-out positions"
    if Path(args.pin_data).is_file():
        raw = np.fromfile(args.pin_data, dtype=np.uint8)
        reference = torch.from_numpy(raw[: len(raw) // RECORD * RECORD].reshape(-1, RECORD)).to(device)
        where = args.pin_data
    elif args.pin_scale:
        print(f"warning: {args.pin_data} not found, so the output size is set on {where}")
    with torch.no_grad():
        evals, results = [], []
        for i in range(0, reference.shape[0], span):
            us, them, bucket, _, result, trusted = unpack(reference[i: i + span])
            evals.append((net(us, them, bucket) * SCALE)[trusted > 0].cpu().numpy())
            results.append(result[trusted > 0].cpu().numpy())
    own_k = fit_scale(np.concatenate(evals), np.concatenate(results)) if evals else SCALE
    factor = args.output_scale * (args.pin_scale / own_k if args.pin_scale else 1.0)
    print(f"on {where} the network's evaluation predicts results best at k = {own_k:.0f}"
          + (f"; output multiplied by {factor:.3f}" if factor != 1.0 else ""))
    if factor != 1.0:
        with torch.no_grad():
            net.out_w.mul_(factor)
            net.out_b.mul_(factor)
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    torch.save(net.state_dict(), out.with_suffix(".pt"))
    quantised = net.quantised()
    if args.output_rounding == "fit":
        calibration = calibration_records(files, args.fit_positions, args.seed, device)
        quantised = fit_output_rounding(net, quantised, calibration, unpack)
        del calibration
    net.export(out, quantised)
    print(f"wrote {out} ({out.stat().st_size:,} bytes), held-out loss {final_loss:.6f}")
    print(f"held-out error against the score {against_score / max(n_val, 1):.6f}, "
          f"against the result {against_result / max(n_val, 1):.6f}"
          + (f", against the teacher {against_teacher / max(n_val, 1):.6f}" if teacher is not None else ""))

    # How much does rounding to integers cost, and does the engine agree?
    sample = val[:: max(n_val // 400, 1)][:400]  # spread over every file's held-out games
    with torch.no_grad():
        us, them, bucket = unpack(sample)[:3]
        exact = (net(us, them, bucket) * SCALE).cpu().numpy()
    records = sample.cpu().numpy()
    rounded = np.array([integer_eval(net, quantised, r) for r in records])
    print(f"rounding error: mean {np.abs(exact - rounded).mean():.2f} cp, worst {np.abs(exact - rounded).max():.1f} cp "
          f"(output scale {quantised[4]})")
    if Path(args.engine).exists():
        verify_against_engine(net, quantised, out, records[:200], args.engine)
    else:
        print(f"{args.engine} not found: export not checked against the engine")
    # The network is written and checked: the run is no longer one to resume.
    checkpoint_path.unlink(missing_ok=True)


if __name__ == "__main__":
    main()
