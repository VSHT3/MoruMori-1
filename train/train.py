#!/usr/bin/env python3
"""Train MoruMori-1's evaluation network from self-play records.

    .venv/bin/python train/train.py --data data/gen0.bin --out nets/gen0.nnue

The records are the 32-byte ones written by `MoruMori-1 datagen` (layout in
src/datagen.rs). Everything, including unpacking the records into network
inputs, runs on the GPU. The network shape must match src/nnue.rs:

    (768 inputs x king buckets, mirrored) -> hidden, twice (one per side)
    -> squared clipped ReLU -> one output per piece-count bucket

or, with --head, through two small hidden layers to the output (HeadNet).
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


class Net(torch.nn.Module):
    def __init__(self, hidden, king_buckets, shared=False):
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

    def input_weights(self):
        """First-layer weights as the engine will have them: [bucket, input, hidden]."""
        w = self.ft_w[: self.n_inputs].view(self.n_buckets, 768, self.hidden)
        return w + self.ft_shared if self.shared else w

    def accumulate(self, idx):
        """One side's accumulator from its feature indices (padded to 32).

        All of a position's inputs lie in one king bucket, so the layer is the
        product of a 0/1 matrix (positions x 768) with that bucket's weights.
        On a GPU that is several times faster than summing looked-up rows,
        whose gradient is a scatter in which thousands of positions collide
        on the same few rows.
        """
        n = idx.shape[0]
        king = idx[:, 0] // 768  # the first entry is always a real piece
        local = torch.where(idx < self.n_inputs, idx - king[:, None] * 768, 768)
        x = torch.zeros(n, 769, device=idx.device, dtype=self.ft_w.dtype).scatter_(1, local, 1.0)[:, :768]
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
        pad = self.n_inputs
        table = torch.cat((self.input_weights().reshape(pad, self.hidden), self.ft_w[pad:]))
        a = F.embedding_bag(us, table, padding_idx=pad, mode="sum") + self.ft_b
        b = F.embedding_bag(them, table, padding_idx=pad, mode="sum") + self.ft_b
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

    def quantised(self):
        """Integer weights as the engine uses them, and the output scale QB."""
        # Two limits on the output scale: the weights must fit in 8 bits, and
        # the engine's 32-bit sum over both accumulators must not overflow
        # even with every activation at its maximum.
        w = self.out_w.detach().abs()
        qb = int(min(MAX_QB, 127 / w.max().item(), 0.99 * 2 ** 31 / QA ** 2 / w.sum(1).max().item()))
        q = lambda t, s: torch.round(t.detach().double() * s).cpu().numpy().astype(np.int64)
        ft_w, ft_b = q(self.input_weights().reshape(self.n_inputs, self.hidden), QA), q(self.ft_b, QA)
        out_w, out_b = q(self.out_w, qb), q(self.out_b, QA * qb)
        assert np.abs(ft_w).max() < 32768 and np.abs(ft_b).max() < 32768 and np.abs(out_w).max() <= 127
        assert QA * QA * int(np.abs(out_w).sum(1).max()) < 2 ** 31, "the engine's output sum could overflow"
        return ft_w, ft_b, out_w, out_b, qb

    def export(self, path):
        ft_w, ft_b, out_w, out_b, qb = self.quantised()
        header = bytearray(HEADER)
        header[0:4] = MAGIC
        header[4:20] = np.array(
            [VERSION, self.hidden, max(self.king_buckets) + 1, OUTPUT_BUCKETS], dtype="<u4"
        ).tobytes()
        header[20:52] = bytes(self.king_buckets)
        header[52:56] = np.array([qb], dtype="<u4").tobytes()
        with open(path, "wb") as f:
            f.write(header)
            for part in (ft_w, ft_b, out_w):
                f.write(part.astype("<i2").tobytes())
            f.write(out_b.astype("<i4").tobytes())


# Hidden layers between the accumulators and the output (--head, format
# version 3). Their integer arithmetic, mirrored by HeadNet.integer_eval, is
# that of src/nnue.rs: the accumulators clamped to 0..QA, multiplied half by
# half (or squared) and divided by 512 rounding to nearest, are the 8-bit
# inputs of the first layer, whose weights are stored in 128ths. Each hidden
# layer's sum is shifted to activations of 0..ACT standing for 0..1, clamped
# and squared.
HEAD_VERSION = 3
ACT = 127
SX = QA * QA / 512  # integer units per 1.0 of a first-layer input (127.002)
Q1, L1_SHIFT, L2_SHIFT, Q3 = 128, 7, 17, 256
# The second layer's weight scale makes its shifted sums come out in ACT-ths.
Q2 = ACT * 2 ** L2_SHIFT / SX ** 2
# Weight bounds: the first layer's are 8-bit integers. Measured on a 512-wide
# network: 128ths with this bound and rounded inputs halve the rounding error
# of 64ths and inputs rounded down (16.7 -> 8.6 cp mean); few weights reach it.
L1_CLIP, L2_CLIP = 127 / 128, 127 / 64


class HeadNet(Net):
    """Accumulators -> pairwise product (or square) -> l1 -> l2 -> 1, every
    layer after the accumulators chosen by piece count, each hidden layer a
    squared clipped ReLU."""

    def __init__(self, hidden, king_buckets, shared, l1, l2, pairwise):
        super().__init__(hidden, king_buckets, shared)
        assert hidden % 64 == 0 and l1 % 8 == 0, "--head needs hidden % 64 == 0 and a first layer of a multiple of 8"
        self.l1, self.l2, self.pairwise = l1, l2, pairwise
        n_in = hidden if pairwise else 2 * hidden
        ob = OUTPUT_BUCKETS
        layer = lambda rows, cols: torch.nn.Parameter(torch.empty(rows, cols).uniform_(-1, 1) / math.sqrt(cols))
        self.l1_w, self.l1_b = layer(ob * l1, n_in), torch.nn.Parameter(torch.zeros(ob * l1))
        self.l2_w, self.l2_b = layer(ob * l2, l1), torch.nn.Parameter(torch.zeros(ob * l2))
        # The last layer keeps the names of the single-layer output, so that
        # rescaling the output (--pin-scale) works the same.
        del self.out_w, self.out_b
        self.out_w, self.out_b = layer(ob, l2), torch.nn.Parameter(torch.zeros(ob))

    def side(self, a):
        """One side's inputs of the first hidden layer, in 0..1."""
        c = a.clamp(0, 1)
        h = self.hidden // 2
        return c[:, :h] * c[:, h:] if self.pairwise else c * c

    def head(self, x, bucket):
        """Every output bucket's sums at once, then each position's own."""
        n = x.shape[0]
        pick = lambda t, width: t.view(n, OUTPUT_BUCKETS, width).gather(
            1, bucket.view(n, 1, 1).expand(n, 1, width)).squeeze(1)
        h1 = pick(torch.addmm(self.l1_b, x, self.l1_w.t()), self.l1).clamp(0, 1) ** 2
        h2 = pick(torch.addmm(self.l2_b, h1, self.l2_w.t()), self.l2).clamp(0, 1) ** 2
        return (h2 * self.out_w[bucket]).sum(1) + self.out_b[bucket]

    def forward(self, us, them, bucket):
        return self.head(torch.cat((self.side(self.accumulate(us)), self.side(self.accumulate(them))), dim=1), bucket)

    def forward_by_lookup(self, us, them, bucket):
        pad = self.n_inputs
        table = torch.cat((self.input_weights().reshape(pad, self.hidden), self.ft_w[pad:]))
        a = F.embedding_bag(us, table, padding_idx=pad, mode="sum") + self.ft_b
        b = F.embedding_bag(them, table, padding_idx=pad, mode="sum") + self.ft_b
        x = torch.cat((self.side(a), self.side(b)), dim=1)
        w1 = self.l1_w.view(OUTPUT_BUCKETS, self.l1, -1)[bucket]
        h1 = (torch.bmm(w1, x[:, :, None]).squeeze(2) + self.l1_b.view(OUTPUT_BUCKETS, -1)[bucket]).clamp(0, 1) ** 2
        w2 = self.l2_w.view(OUTPUT_BUCKETS, self.l2, -1)[bucket]
        h2 = (torch.bmm(w2, h1[:, :, None]).squeeze(2) + self.l2_b.view(OUTPUT_BUCKETS, -1)[bucket]).clamp(0, 1) ** 2
        return (h2 * self.out_w[bucket]).sum(1) + self.out_b[bucket]

    @torch.no_grad()
    def clip(self):
        if self.shared:
            self.ft_shared.clamp_(-FT_CLIP, FT_CLIP)
            own = self.ft_w[: self.n_inputs].view(self.n_buckets, 768, self.hidden)
            own.copy_(torch.minimum(torch.maximum(own, -FT_CLIP - self.ft_shared), FT_CLIP - self.ft_shared))
        else:
            self.ft_w.clamp_(-FT_CLIP, FT_CLIP)
        self.l1_w.clamp_(-L1_CLIP, L1_CLIP)
        self.l2_w.clamp_(-L2_CLIP, L2_CLIP)

    def quantised(self):
        """Integer weights as the engine uses them; the last entry describes them."""
        q = lambda t, s: torch.round(t.detach().double() * s).cpu().numpy().astype(np.int64)
        ob = OUTPUT_BUCKETS
        ft_w, ft_b = q(self.input_weights().reshape(self.n_inputs, self.hidden), QA), q(self.ft_b, QA)
        # The engine shifts the sums right, which rounds down; half a unit
        # more in the bias makes it round to nearest.
        w1 = q(self.l1_w, Q1).reshape(ob, self.l1, -1)
        b1 = q(self.l1_b, SX * Q1).reshape(ob, self.l1) + (1 << L1_SHIFT - 1)
        w2 = q(self.l2_w, Q2).reshape(ob, self.l2, self.l1)
        b2 = q(self.l2_b, SX * SX * Q2).reshape(ob, self.l2) + (1 << L2_SHIFT - 1)
        w3, b3 = q(self.out_w, Q3), q(self.out_b, ACT * ACT * Q3)
        assert np.abs(ft_w).max() < 32768 and np.abs(ft_b).max() < 32768
        assert np.abs(w1).max() <= 127 and np.abs(w2).max() < 32768 and np.abs(w3).max() < 32768
        fits = lambda most, w, b: (most * np.abs(w).sum(-1) + np.abs(b)).max() < 2 ** 31
        assert fits(ACT, w1, b1) and fits(ACT * ACT, w2, b2) and fits(ACT * ACT, w3, b3), \
            "a hidden layer's sum could overflow the engine's 32 bits"
        return ft_w, ft_b, (w1, b1, w2, b2, w3, b3), None, f"{self.l1}x{self.l2} hidden layers"

    def export(self, path):
        ft_w, ft_b, (w1, b1, w2, b2, w3, b3), _, _ = self.quantised()
        header = bytearray(HEADER)
        header[0:4] = MAGIC
        header[4:20] = np.array(
            [HEAD_VERSION, self.hidden, max(self.king_buckets) + 1, OUTPUT_BUCKETS], dtype="<u4"
        ).tobytes()
        header[20:52] = bytes(self.king_buckets)
        header[56:64] = np.array([self.l1 | self.l2 << 16, int(self.pairwise)], dtype="<u4").tobytes()
        with open(path, "wb") as f:
            f.write(header)
            for part, kind in ((ft_w, "<i2"), (ft_b, "<i2"), (w1, "<i1"), (b1, "<i4"),
                               (w2, "<i2"), (b2, "<i4"), (w3, "<i2"), (b3, "<i4")):
                f.write(part.astype(kind).tobytes())

    @torch.no_grad()
    def group_for_sparsity(self, us, them, swaps=20000):
        """Reorder the accumulator's neurons, and the first layer's inputs with
        them, so that neurons often zero together share a group of four: the
        engine skips a group of four inputs only when all four are zero.
        Changes no evaluation, integer or floating point, only the order."""
        units = self.hidden // 2 if self.pairwise else self.hidden
        # Whether each unit's 8-bit input is non-zero, on these positions, as
        # one row of bits per unit.
        live = (torch.cat([self.side(self.accumulate(i)) for i in (us, them)]) * SX >= 0.5).cpu().numpy()
        bits = np.ascontiguousarray(np.packbits(live, axis=0).T)
        share = lambda order: live[:, order].reshape(live.shape[0], -1, 4).any(2).mean()
        before = share(np.arange(units))
        # Rarely active units together, then swaps between groups while they help.
        order = np.argsort(live.mean(0), kind="stable")
        cost = lambda g: int(np.bitwise_count(np.bitwise_or.reduce(bits[order[4 * g: 4 * g + 4]])).sum())
        rng = np.random.default_rng(0)
        for a, b in rng.integers(0, units, (swaps, 2)):
            if a // 4 == b // 4:
                continue
            old = cost(a // 4) + cost(b // 4)
            order[[a, b]] = order[[b, a]]
            if cost(a // 4) + cost(b // 4) >= old:
                order[[a, b]] = order[[b, a]]
        print(f"groups of four first-layer inputs that are not all zero: {before:.3f} before reordering, "
              f"{share(order):.3f} after")
        perm = torch.from_numpy(order).to(self.ft_w.device)
        cols = torch.cat((perm, perm + self.hidden // 2)) if self.pairwise else perm
        self.ft_w.data = self.ft_w.data[:, cols]
        self.ft_b.data = self.ft_b.data[cols]
        if self.shared:
            self.ft_shared.data = self.ft_shared.data[:, cols]
        self.l1_w.data = self.l1_w.data[:, torch.cat((perm, perm + units))]

    def integer_eval(self, quantised, rec):
        """The engine's exact integer arithmetic for one record, in plain Python."""
        ft_w, ft_b, (w1, b1, w2, b2, w3, b3), _, _ = quantised
        occ = int.from_bytes(bytes(rec[0:8]), "little")
        nibbles = [n for b in rec[8:24] for n in (int(b) & 15, int(b) >> 4)]
        pieces = [(nibbles[i], sq) for i, sq in enumerate(s for s in range(64) if occ >> s & 1)]
        stm, kings = int(rec[27]) & 1, (int(rec[28]), int(rec[29]))
        side = []
        for persp in (0, 1):
            k = kings[persp] ^ (persp * 56)
            mirror = 7 if (k & 7) >= 4 else 0
            k ^= mirror
            bucket = self.king_buckets[(k >> 3) * 4 + (k & 7)]
            a = ft_b.copy()
            for code, sq in pieces:
                a += ft_w[bucket * 768 + ((code // 6) ^ persp) * 384 + (code % 6) * 64 + (sq ^ (persp * 56) ^ mirror)]
            assert np.abs(a).max() < 32768, "accumulator would overflow 16 bits"
            a = np.clip(a, 0, QA)
            h = self.hidden // 2
            side.append(((a[:h] * a[h:] if self.pairwise else a * a) + 256) >> 9)
        x = np.concatenate((side[stm], side[stm ^ 1]))
        ob = min((len(pieces) - 2) // 4, OUTPUT_BUCKETS - 1)
        z1 = np.clip((w1[ob] @ x + b1[ob]) >> L1_SHIFT, 0, ACT) ** 2
        z2 = np.clip((w2[ob] @ z1 + b2[ob]) >> L2_SHIFT, 0, ACT) ** 2
        return trunc_div(int(w3[ob] @ z2 + b3[ob]) * SCALE, ACT * ACT * Q3)


class Unpacker:
    """Turns raw records into feature indices and training targets, on the GPU."""

    def __init__(self, king_buckets, device):
        self.kb = torch.tensor(king_buckets, device=device)
        self.pad = (max(king_buckets) + 1) * 768
        self.shifts = torch.arange(8, device=device).view(1, 1, 8)
        self.squares = torch.arange(64, device=device).view(1, 64)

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

        def view(king, flip, own):
            mirror = ((king & 7) >= 4).long() * 7
            k = king ^ mirror
            bucket = self.kb[(k >> 3) * 4 + (k & 7)]
            side = colour if own == 0 else 1 - colour
            idx = bucket[:, None] * 768 + side * 384 + kind * 64 + (sq ^ flip ^ mirror[:, None])
            return torch.where(valid, idx, self.pad)

        white, black = view(kw, 0, 0), view(kb, 56, 1)
        white_to_move = (stm == 0)[:, None]
        us = torch.where(white_to_move, white, black)
        them = torch.where(white_to_move, black, white)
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

    def __init__(self, pieces, rows, seed, device):
        self.pieces = pieces
        self.order = torch.Generator().manual_seed(seed)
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
                    order = torch.randperm(len(self.pieces), generator=self.order).tolist()
                    for g in range(0, len(order), self.MIX):
                        at = 0
                        group = [self.pieces[i] for i in order[g: g + self.MIX]]
                        for part in pool.map(lambda p: p[0].prepare(p[1], p[2]), group):
                            host[at: at + len(part)] = part
                            at += len(part)
                        self.ready.put(at)
                        self.free.get().synchronize()
        except BaseException as e:
            self.ready.put(e)

    def next(self):
        """The next load, on the card."""
        at = self.ready.get()
        if isinstance(at, BaseException):
            raise at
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
    if isinstance(net, HeadNet):
        return net.integer_eval(quantised, rec)
    ft_w, ft_b, out_w, out_b, qb = quantised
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
        for code, sq in pieces:
            a += ft_w[bucket * 768 + ((code // 6) ^ persp) * 384 + (code % 6) * 64 + (sq ^ (persp * 56) ^ mirror)]
        assert np.abs(a).max() < 32768, "accumulator would overflow 16 bits"
        acc.append(np.clip(a, 0, QA))
    ob = min((len(pieces) - 2) // 4, OUTPUT_BUCKETS - 1)
    h = net.hidden
    total = int((acc[stm] ** 2 * out_w[ob, :h]).sum() + (acc[stm ^ 1] ** 2 * out_w[ob, h:]).sum())
    return trunc_div((trunc_div(total, QA) + int(out_b[ob])) * SCALE, QA * qb)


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


def verify_against_engine(net, net_path, records, engine):
    """The engine must reproduce the integer evaluation exactly."""
    quantised = net.quantised()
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


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--data", nargs="+", required=True, help="record files")
    ap.add_argument("--out", required=True, help="network file to write")
    ap.add_argument("--hidden", type=int, default=256)
    ap.add_argument("--king-buckets", type=int, default=1, choices=sorted(king_bucket_layouts()))
    ap.add_argument("--head", metavar="L1xL2",
                    help="two hidden layers of these sizes between the accumulators and the output, "
                         "e.g. 16x32 (HeadNet, network format version 3); without it, one output layer")
    ap.add_argument("--pairwise", action="store_true",
                    help="with --head, multiply the two halves of each accumulator together on the way "
                         "into the first hidden layer instead of squaring every value")
    ap.add_argument("--shared-inputs", action="store_true",
                    help="with several king buckets, learn a part common to all of them (see Net)")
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
    ap.add_argument("--resume", help="checkpoint to continue from")
    ap.add_argument("--engine", default="target/release/MoruMori-1", help="binary used to verify the export; it must be built for this network shape "
                         "(\"none\" skips the check)")
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()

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
        train, loader = None, Loader(pieces, args.chunk, args.seed, device)
    print(f"{n:,} training positions, {n_val:,} held out ({extreme:,} dropped for extreme scores, "
          f"{noisy:,} with a capture pending" + (f", {skipped:,} before ply {args.min_ply}" if args.min_ply else "") + ")")

    layout = king_bucket_layouts()[args.king_buckets]
    if args.head:
        l1, l2 = (int(s) for s in args.head.split("x"))
        net = HeadNet(args.hidden, layout, args.shared_inputs, l1, l2, args.pairwise).to(device)
    else:
        net = Net(args.hidden, layout, args.shared_inputs).to(device)
    if args.resume:
        net.load_state_dict(torch.load(args.resume, map_location=device))
    unpack = Unpacker(layout, device)
    if n_val:
        with torch.no_grad():
            sample = unpack(val[:4096])[:3]
            gap = (net(*sample) - net.forward_by_lookup(*sample)).abs().max().item()
            assert gap < 1e-4, f"the two ways of computing the network disagree by {gap}"
    # Whether the training step is compiled and recorded as a CUDA graph (below).
    capture = not args.eager and net.n_buckets == 1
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

    def loss_on(rec, power=2.0):
        us, them, bucket, score, result, trusted = unpack(rec)
        k = args.sigmoid_scale
        weight = args.wdl * trusted
        target = (1 - weight) * torch.sigmoid(score / k) + weight * result
        error = torch.sigmoid(net(us, them, bucket) * (SCALE / k)) - target
        return (error ** 2).mean() if power == 2.0 else (error.abs() ** power).mean()

    @torch.no_grad()
    def validate():
        total = torch.zeros((), dtype=torch.float64, device=device)
        for i in range(0, n_val, 65536):
            chunk = val[i: i + 65536]
            total += loss_on(chunk).double() * len(chunk)
        return total.item() / max(n_val, 1)

    def batches():
        """Endless (records, indices of a batch among them) on the card, pass after pass."""
        while True:
            data = train if loader is None else loader.next()
            perm = torch.randperm(len(data), device=device)
            for i in range(len(data) // args.batch):
                yield data, perm[i * args.batch: (i + 1) * args.batch]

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
        loss = step_loss(batch, args.loss_power)
        opt.zero_grad(set_to_none=True)
        loss.backward()
        opt.step()
        net.clip()
        # Without its graph, which would otherwise live on into the next step.
        return loss.detach()

    def step_on_card(s):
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

    start, step, sampled, timed = time.time(), 0, 0, 0
    running = torch.zeros((), dtype=torch.float64, device=device)
    # Steps are queued at most this many ahead of the card. Waiting on an
    # event that blocks lets the thread sleep, instead of spinning in the
    # driver once its queue is full, and so leaves the core to the Loader.
    pace = [torch.cuda.Event(blocking=True) for _ in range(3)]
    per_epoch = n // args.batch
    if loader:
        print(f"more than --chunk {args.chunk:,}: read from disk in {len(loader.pieces)} pieces, "
              f"{Loader.MIX} at a time")
    print(f"{steps:,} steps of {args.batch:,} ({per_epoch:,} per pass), hidden {args.hidden}, "
          f"{args.king_buckets} king bucket(s){' with a shared part' if net.shared else ''}, result weight {args.wdl}"
          + (f", hidden layers {args.head}{' after pairwise products' if args.pairwise else ''}" if args.head else ""))
    for data, idx in batches():
        if step >= steps:
            break
        pace[step % len(pace)].synchronize()
        torch.index_select(data, 0, idx, out=batch)
        set_lr(step)
        loss = step_on_card(step)
        pace[step % len(pace)].record()
        if step % 50 == 0:
            running += loss.detach().double()
            sampled += 1
        step += 1
        if capture and step == 4:
            # Speeds from here on, without the compiling.
            print(f"step compiled and recorded in {time.time() - start:.0f} s", flush=True)
            start, timed = time.time(), step
        if step % 2000 == 0 or step == steps:
            rate = (step - timed) * args.batch / (time.time() - start)
            print(f"step {step:>7,}/{steps:,}  train {running.item() / max(sampled, 1):.6f}  held-out {validate():.6f}  "
                  f"lr {args.lr * lr_factor(step):.2e}  {rate / 1e6:.2f}M positions/s", flush=True)
            running.zero_()
            sampled = 0

    # Measured before any rescaling of the output: the loss of this run, and
    # two measures that mean the same whatever the settings of the run, squared
    # error against the search score alone and against the result alone.
    final_loss = validate()
    with torch.no_grad():
        against_score = against_result = 0.0
        for i in range(0, n_val, 65536):
            us, them, bucket, score, result, _ = unpack(val[i: i + 65536])
            p = torch.sigmoid(net(us, them, bucket))
            against_score += ((p - torch.sigmoid(score / SCALE)) ** 2).sum().item()
            against_result += ((p - result) ** 2).sum().item()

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
        for i in range(0, reference.shape[0], 65536):
            us, them, bucket, _, result, trusted = unpack(reference[i: i + 65536])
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
    if isinstance(net, HeadNet):
        net.group_for_sparsity(*unpack(reference[:65536])[:2])
    torch.save(net.state_dict(), out.with_suffix(".pt"))
    net.export(out)
    print(f"wrote {out} ({out.stat().st_size:,} bytes), held-out loss {final_loss:.6f}")
    print(f"held-out error against the score {against_score / max(n_val, 1):.6f}, "
          f"against the result {against_result / max(n_val, 1):.6f}")

    # How much does rounding to integers cost, and does the engine agree?
    sample = val[:: max(n_val // 400, 1)][:400]  # spread over every file's held-out games
    with torch.no_grad():
        us, them, bucket = unpack(sample)[:3]
        exact = (net(us, them, bucket) * SCALE).cpu().numpy()
    records = sample.cpu().numpy()
    quantised = net.quantised()
    rounded = np.array([integer_eval(net, quantised, r) for r in records])
    print(f"rounding error: mean {np.abs(exact - rounded).mean():.2f} cp, worst {np.abs(exact - rounded).max():.1f} cp "
          f"(output scale {quantised[4]})")
    if Path(args.engine).exists():
        verify_against_engine(net, out, records[:200], args.engine)
    else:
        print(f"{args.engine} not found: export not checked against the engine")


if __name__ == "__main__":
    main()
