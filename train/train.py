#!/usr/bin/env python3
"""Train MoruMori-1's evaluation network from self-play records.

    .venv/bin/python train/train.py --data data/gen0.bin --out nets/gen0.nnue

The records are the 32-byte ones written by `MoruMori-1 datagen` (layout in
src/datagen.rs). Everything, including unpacking the records into network
inputs, runs on the GPU. The network shape must match src/nnue.rs:

    (768 inputs x king buckets, mirrored) -> hidden, twice (one per side)
    -> squared clipped ReLU -> one output per piece-count bucket

or, with --arch sparse, src/nnue_sparse.rs (file format 3, see SparseNet).
"""

import argparse
import fcntl
import json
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

import fates as FT
import grow
from sparse_rows import BH as SPARSE_BH, ClippedAdamW, add_rows, gather_sum
import pawn_pairs as PP
import threats as TH

RECORD = 32
NOISY_FLAG = 2  # in byte 27, see src/datagen.rs
EXPLORED_FLAG = 4
SIBLING_FLAG = 8    # a position beside a game, not of it (datagen `siblings`)
LABELLED_FLAG = 16  # set by the trainer: the score is a label already (--labelled)
QA, SCALE = 255, 400
OUTPUT_BUCKETS = 8
MAGIC, VERSION, HEADER = b"MGNA", 2, 64
# Feature weights are stored in 255ths as 16-bit integers; the sum of 32 of
# them could not overflow up to 4.0. 1.98 is the default of the trainer bullet.
FT_CLIP = 1.98
# Output weights are stored as integers of at most 127 in QB-ths, where QB is
# chosen at export to use that range fully. Bounding them keeps QB >= 128.
OUT_CLIP = 127 / 128
MAX_QB = 512
# --arch sparse (SparseNet, file format 3): input weights in 8 bits at the
# same scale, a first layer of L1 outputs and a second of L2, both with
# weights in 64ths; the last layer's weights are in 1024ths.
SPARSE_VERSION = 3
L1, L2 = 16, 32
FT_CLIP_8 = 127 / QA
HEAD_CLIP = 127 / 64
L3_CLIP = 32767 / 1024
# The engine squares a first-layer output y (in 8128ths) as (y^2 + 2^18) >> 19:
# y^2 times this in 127ths.
SQUARE_SCALE = 8128 ** 2 / 2 ** 19 / 127
# Threat rows are clipped harder than piece rows, so that no accumulator can
# leave 16 bits however many threats a position has: a view has at most 240
# (30 pieces that are not kings, 8 each), and 256 x 100 + 32 x 127 leaves room
# for any bias the engine accepts in practice (the export checks it exactly).
TH_CLIP = 100 / QA
# Header word 13 of a format 3 file: which threat inputs it has (0 none, 2 the
# set of docs/threats-v2.md, whose rows follow the head). Word 14: the width K
# of the threat rows, which add to the first K numbers of each side's
# accumulator (--threat-hidden); 0 means all of them, and is written for K =
# hidden so that such files stay as they were. Bit 8 of word 13
# (--pawn-pairs): the pawn-pair rows (pawn_pairs.py), as wide as the threat
# rows, follow those; bits 9-11 their rank distance R (--pair-ranks), 0 for
# 5 (any two ranks), so that R = 5 needs no bits.
THREAT_SET = 2
PAWN_PAIRS = 1 << 8


def king_bucket_layouts():
    """King bucket per square of the queenside half-board (a1, b1, c1, d1, a2, ...).

    16: one bucket per square of the first two ranks, pairs of files on ranks
    3 and 4, then pairs of files over ranks 5-6 and over ranks 7-8."""
    return {
        1: [0] * 32,
        4: [0, 0, 1, 1] + [2, 2, 2, 2] + [3] * 24,
        8: [0, 1, 2, 3] + [4, 4, 5, 5] + [6] * 8 + [7] * 16,
        16: list(range(8)) + [8, 8, 9, 9, 10, 10, 11, 11] + [12, 12, 13, 13] * 2 + [14, 14, 15, 15] * 2,
    }


class Net(torch.nn.Module):
    ft_clip = FT_CLIP
    qat_inputs = False  # --qat-inputs, SparseNet only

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
        # Several king buckets: sum the picked rows (sparse_rows) instead of
        # splitting the positions by bucket; see accumulate. Off for --eager.
        self.sparse = self.n_buckets > 1 and hidden % SPARSE_BH == 0
        bound = 1 / math.sqrt(2 * hidden)
        self.out_w = torch.nn.Parameter(torch.empty(OUTPUT_BUCKETS, 2 * hidden).uniform_(-bound, bound))
        self.out_b = torch.nn.Parameter(torch.zeros(OUTPUT_BUCKETS))

    def input_weights(self):
        """First-layer weights as the engine will have them: [bucket, input, hidden]."""
        w = self.ft_w[: self.n_inputs].view(self.n_buckets, 768, self.hidden)
        return w + self.ft_shared if self.shared else w

    def weight_table(self):
        """input_weights as one table of rows, with the padding row after them."""
        w = self.input_weights().reshape(self.n_inputs, self.hidden)
        return torch.cat((self.rounded(w, QA) if self.qat_inputs else w, self.ft_w[self.n_inputs:]))

    def threat_rows(self):
        """The threat table as the forward pass uses it (--qat-inputs)."""
        return self.rounded(self.th_w, QA) if self.qat_inputs else self.th_w

    def accumulate(self, idx):
        """One side's accumulator: piece features, and threat features if the network has them.

        With --threats a side's inputs are (piece indices, threat indices);
        a network without threat rows (a teacher, say) reads only the first.
        """
        if not isinstance(idx, tuple):
            return self.accumulate_pieces(idx)
        idx, threats = idx
        a = self.accumulate_pieces(idx)
        if getattr(self, "th_w", None) is None:
            return a
        if self.hidden % SPARSE_BH:
            return self.add_threat_sum(a, threats)
        return add_rows(a, a[:0], self.threat_rows(), threats.contiguous(), threats[:0], TH.FEATURES)[0]

    def add_threat_sum(self, a, threats):
        """a with the sum of the threat rows `threats` picks added to its first K columns (the rows' width)."""
        t = F.embedding_bag(threats, self.threat_rows(), padding_idx=TH.FEATURES, mode="sum")
        k = t.shape[1]
        return a + t if k == a.shape[1] else torch.cat((a[:, :k] + t, a[:, k:]), dim=1)

    def accumulate_pair(self, us, them):
        """accumulate(us), accumulate(them). The threat rows of both sides are
        added in one call (sparse_rows.add_rows), so that their gradient is one
        table and not two added together."""
        if not isinstance(us, tuple) or getattr(self, "th_w", None) is None or self.hidden % SPARSE_BH:
            return self.accumulate(us), self.accumulate(them)
        a, b = self.accumulate_pieces(us[0]), self.accumulate_pieces(them[0])
        return add_rows(a, b, self.threat_rows(), us[1].contiguous(), them[1].contiguous(), TH.FEATURES)

    def accumulate_pieces(self, idx):
        """One side's accumulator from its piece feature indices (padded to 32).

        All of a position's inputs lie in one king bucket, so the layer is the
        product of a 0/1 matrix (positions x 768) with that bucket's weights.
        On a GPU that is several times faster than summing looked-up rows,
        whose gradient is a scatter in which thousands of positions collide
        on the same few rows.
        """
        if self.sparse:
            # The bucket split below needs the host every step, so a bucketed
            # step could be neither compiled nor recorded; summing the rows
            # has fixed shapes and runs about 2.2 times as fast (768 hidden).
            return gather_sum(self.weight_table(), idx.contiguous(), self.n_inputs) + self.ft_b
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
        table = self.weight_table()
        a = F.embedding_bag(us, table, padding_idx=pad, mode="sum") + self.ft_b
        b = F.embedding_bag(them, table, padding_idx=pad, mode="sum") + self.ft_b
        x = torch.cat((a.clamp(0, 1) ** 2, b.clamp(0, 1) ** 2), dim=1)
        return (x * self.out_w[bucket]).sum(1) + self.out_b[bucket]

    @torch.no_grad()
    def clip_inputs(self):
        if self.shared:
            self.ft_shared.clamp_(-self.ft_clip, self.ft_clip)
            own = self.ft_w[: self.n_inputs].view(self.n_buckets, 768, self.hidden)
            own.copy_(torch.minimum(torch.maximum(own, -self.ft_clip - self.ft_shared), self.ft_clip - self.ft_shared))
        else:
            self.ft_w.clamp_(-self.ft_clip, self.ft_clip)

    @torch.no_grad()
    def clip(self):
        self.clip_inputs()
        self.out_w.clamp_(-OUT_CLIP, OUT_CLIP)

    @torch.no_grad()
    def scale_output(self, factor):
        self.out_w.mul_(factor)
        self.out_b.mul_(factor)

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

    def export(self, path, quantised=None):
        ft_w, ft_b, out_w, out_b, qb = quantised or self.quantised()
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


class SparseNet(Net):
    """File format 3 (src/nnue_sparse.rs), --arch sparse.

    The same first layer with weights that fit in 8 bits. Each side's
    accumulator, clamped to 0..1, is cut in halves multiplied pairwise, the
    side to move's first: hidden numbers in 0..1, most of them zero. Then per
    piece-count bucket a layer to L1, whose outputs go on squared and clamped
    and clamped (2 L1), a layer to L2, clamped, and one output, to which the
    first layer's last output is added directly. The engine computes all of
    it in integers (integer_eval_sparse); the scales are chosen so that each
    of those integers stands for exactly the float here, up to rounding.
    """
    ft_clip = FT_CLIP_8

    def __init__(self, hidden, king_buckets, shared=False, threats=False, threat_hidden=0, l1=L1, pawn_pairs=0):
        assert hidden % 64 == 0, "--arch sparse needs a hidden size that is a multiple of 64"
        assert l1 in (16, 32), "--l1 must be 16 or 32"
        super().__init__(hidden, king_buckets, shared)
        del self.out_w, self.out_b
        # --l1: the first layer's width after the products (header word 3, high half).
        self.n1 = l1
        # --threats: one row per threat feature (threats.py), summed into the
        # same accumulator as the piece rows, plus a padding row. They start
        # at zero, so the network starts as the piece network it would be.
        # --threat-hidden K: the rows are K wide and reach the accumulator's
        # first K numbers only (0: all of them). The head multiplies number j
        # of the first half by number j of the second, so with K = hidden / 2
        # every product still has one factor that sees the threats.
        self.threat_hidden = threat_hidden or hidden
        k = self.threat_hidden
        assert 0 < k <= hidden and k % 64 == 0, "--threat-hidden must be a multiple of 64, at most --hidden"
        # --pawn-pairs: the pawn-pair rows follow the padding row in the same
        # table (rows FEATURES + 1 + i), so that they take the same row sums,
        # clip and optimizer kernel; they also start at zero. pawn_pairs is
        # their rank distance R (1-5), 0 for none.
        assert threats or not pawn_pairs, "pawn pairs need the threat inputs"
        self.pawn_pairs = int(pawn_pairs)
        rows = TH.FEATURES + 1 + (PP.features_count(self.pawn_pairs) if pawn_pairs else 0)
        self.th_w = torch.nn.Parameter(torch.zeros(rows, k)) if threats else None

        def layer(outputs, inputs):
            bound = 1 / math.sqrt(inputs)
            return (torch.nn.Parameter(torch.empty(OUTPUT_BUCKETS * outputs, inputs).uniform_(-bound, bound)),
                    torch.nn.Parameter(torch.zeros(OUTPUT_BUCKETS * outputs)))

        self.l1_w, self.l1_b = layer(l1, hidden)
        self.l2_w, self.l2_b = layer(L2, 2 * l1)
        self.l3_w, self.l3_b = layer(1, L2)
        # What the output is multiplied by (--pin-scale): in the file, the
        # number of centipawns per unit.
        self.register_buffer("factor", torch.ones(()))
        # 1 from the step --qat switches it on: the layers after the inputs
        # compute with their weights and activations rounded as the engine
        # rounds them, while the gradient passes as if they were not.
        self.register_buffer("qat", torch.zeros(()), persistent=False)

    def rounded(self, t, scale):
        return t + self.qat * (torch.round(t * scale) / scale - t).detach()

    def head(self, a, b, bucket, activity=False, keep=None):
        h = self.hidden // 2
        a, b = a.clamp(0, 1), b.clamp(0, 1)
        x = self.rounded(torch.cat((a[:, :h] * a[:, h:], b[:, :h] * b[:, h:]), dim=1), 127)
        rows = torch.arange(len(x), device=x.device)
        # Every bucket's layer at once, then each position's own.
        w1, b1 = self.rounded(self.l1_w, 64), self.rounded(self.l1_b, 127 * 64)
        y1 = torch.addmm(b1, x, w1.t()).view(-1, OUTPUT_BUCKETS, self.n1)[rows, bucket]
        x2 = self.rounded(torch.cat(((y1 * y1 * SQUARE_SCALE).clamp(max=1), y1.clamp(0, 1)), dim=1), 127)
        w2, b2 = self.rounded(self.l2_w, 64), self.rounded(self.l2_b, 127 * 64)
        y2 = torch.addmm(b2, x2, w2.t()).view(-1, OUTPUT_BUCKETS, L2)[rows, bucket]
        w3 = self.rounded(self.l3_w, 1024).view(OUTPUT_BUCKETS, L2)[bucket]
        last = self.rounded(y2.clamp(0, 1), 127) * w3
        out = last.sum(1) + self.l3_b[bucket] + y1[:, -1]
        if keep is not None:
            # For --inside: the products, and the parts whose sum (and a constant) is the answer.
            keep["products"], keep["parts"] = x, torch.cat((last, y1[:, -1:]), dim=1)
        if activity:
            # The mean product: the engine's first layer costs in proportion
            # to the products that are not zero (--sparsity).
            return out * self.factor, x.mean()
        return out * self.factor

    def forward(self, us, them, bucket, activity=False, keep=None):
        return self.head(*self.accumulate_pair(us, them), bucket, activity, keep)

    def forward_by_lookup(self, us, them, bucket):
        pad = self.n_inputs
        table = self.weight_table()

        def side(idx):
            threats = None
            if isinstance(idx, tuple):
                idx, threats = idx
            a = F.embedding_bag(idx, table, padding_idx=pad, mode="sum") + self.ft_b
            if threats is not None and getattr(self, "th_w", None) is not None:
                a = self.add_threat_sum(a, threats)
            return a

        return self.head(side(us), side(them), bucket)

    @torch.no_grad()
    def permute_for_sparsity(self, records, unpack):
        """Reorders the hidden numbers so that those that are zero together share a block.

        The engine's first layer skips the blocks of four products that are
        all zero, and how many there are depends on which products share a
        block. The network computes the same function in any order (each
        number moves with its partner in the other half and with its column
        of the first layer), so the order is chosen greedily on `records`:
        each block is filled with the product most often zero together with
        those already in it. Returns the share of blocks not zero, before
        and after.

        Threat rows narrower than the accumulator (--threat-hidden K) reach
        its first K numbers, in the order the engine has them: the products
        j < c = K mod (hidden / 2) are then reordered among themselves and
        those from c on among themselves, so that the numbers the threat
        rows reach stay the first K (c is a multiple of 64, so no block of
        four straddles it). With K = hidden / 2 or hidden, c = 0: one
        order for all, as before.
        """
        h = self.hidden // 2
        parts = []
        for i in range(0, len(records), 8192):
            for idx in unpack(records[i: i + 8192])[:2]:
                a = self.accumulate(idx).clamp(0, 1)
                # The engine's product round(a * b / 512) in 255ths is zero below this.
                parts.append(a[:, :h] * a[:, h:] * (QA * QA) < 256)
        zero = torch.cat(parts).float()
        dense = lambda z: (z.view(len(z), -1, 4).amin(2) == 0).float().mean().item()
        before = dense(zero)
        cut = self.threat_hidden % h if self.th_w is not None else 0
        order = []
        for left in (list(range(cut)), list(range(cut, h))):
            while left:
                block = torch.ones(len(zero), device=zero.device)
                for _ in range(4):
                    pick = left[int((block @ zero[:, left]).argmax())]
                    block *= zero[:, pick]
                    order.append(pick)
                    left.remove(pick)
        perm = torch.tensor(order, device=zero.device)
        cols = torch.cat((perm, perm + h))
        self.ft_w.data = self.ft_w.data[:, cols].contiguous()
        if self.shared:
            self.ft_shared.data = self.ft_shared.data[:, cols].contiguous()
        self.ft_b.data = self.ft_b.data[cols].contiguous()
        self.l1_w.data = self.l1_w.data[:, cols].contiguous()
        if self.th_w is not None:
            k = self.threat_hidden
            assert sorted(cols[:k].tolist()) == list(range(k)), "the permutation moved threat columns"
            self.th_w.data = self.th_w.data[:, cols[:k]].contiguous()
        return before, dense(zero[:, perm])

    @torch.no_grad()
    def clip(self, threat_rows=True):
        """threat_rows=False: the optimizer clips them (sparse_rows.ClippedAdamW)."""
        self.clip_inputs()
        if self.th_w is not None and threat_rows:
            self.th_w.clamp_(-TH_CLIP, TH_CLIP)
        self.l1_w.clamp_(-HEAD_CLIP, HEAD_CLIP)
        self.l2_w.clamp_(-HEAD_CLIP, HEAD_CLIP)
        self.l3_w.clamp_(-L3_CLIP, L3_CLIP)

    @torch.no_grad()
    def scale_output(self, factor):
        self.factor.mul_(factor)

    def quantised(self):
        """Integer weights as the engine uses them, and its output scale."""
        q = lambda t, s: torch.round(t.detach().double() * s).cpu().numpy().astype(np.int64)
        n, h = OUTPUT_BUCKETS, self.hidden
        p = dict(
            ft_w=q(self.input_weights().reshape(self.n_inputs, h), QA), ft_b=q(self.ft_b, QA),
            l1_w=q(self.l1_w, 64).reshape(n, self.n1, h), l1_b=q(self.l1_b, 127 * 64).reshape(n, self.n1),
            l2_w=q(self.l2_w, 64).reshape(n, L2, 2 * self.n1), l2_b=q(self.l2_b, 127 * 64).reshape(n, L2),
            l3_w=q(self.l3_w, 1024).reshape(n, L2), l3_b=q(self.l3_b, 127 * 1024),
            scale=int(round(SCALE * self.factor.item() * 1024)))
        assert np.abs(p["ft_w"]).max() <= 127 and 32 * 127 + np.abs(p["ft_b"]).max() <= 32767
        assert max(np.abs(p[k]).max() for k in ("l1_w", "l2_w")) <= 127 and np.abs(p["l3_w"]).max() <= 32767
        assert max(np.abs(p[k]).max() for k in ("l1_b", "l2_b", "l3_b")) < 2 ** 28
        assert 1 <= p["scale"] <= 1 << 22
        if self.th_w is not None:
            p["th_w"] = q(self.th_w[: TH.FEATURES], QA)
            rows = p["th_w"]
            if self.pawn_pairs:
                p["pp_w"] = q(self.th_w[TH.FEATURES + 1:], QA)
                rows = np.concatenate((rows, p["pp_w"]))
            assert np.abs(rows).max() <= 127
            # No accumulator may leave 16 bits: per hidden number, its bias,
            # its 32 largest piece weights and its MAX_ACTIVE largest threat
            # and pawn-pair weights (a view has at most 240 threats and pawn
            # pairs together) must fit. The engine checks the same when it
            # loads the file.
            threat = np.zeros(h, dtype=np.int64)
            threat[: self.threat_hidden] = top_sum(rows, TH.MAX_ACTIVE)
            worst = (np.abs(p["ft_b"]) + top_sum(p["ft_w"], 32) + threat).max()
            assert worst <= 32767, f"threat rows could overflow an accumulator (worst case {worst})"
        return p

    def export(self, path, quantised=None):
        p = quantised or self.quantised()
        header = bytearray(HEADER)
        header[0:4] = MAGIC
        header[4:20] = np.array(
            [SPARSE_VERSION, self.hidden, max(self.king_buckets) + 1,
             OUTPUT_BUCKETS | (0 if self.n1 == 16 else self.n1 << 16)], dtype="<u4"
        ).tobytes()
        header[20:52] = bytes(self.king_buckets)
        header[52:56] = np.array([p["scale"]], dtype="<u4").tobytes()
        if "th_w" in p:
            width = 0 if self.threat_hidden == self.hidden else self.threat_hidden
            word13 = THREAT_SET
            if "pp_w" in p:
                ranks = self.pawn_pairs
                word13 |= PAWN_PAIRS | (0 if ranks == PP.ALL_RANKS else ranks << 9)
            header[56:64] = np.array([word13, width], dtype="<u4").tobytes()
        with open(path, "wb") as f:
            f.write(header)
            f.write(p["ft_w"].astype("i1").tobytes())
            f.write(p["ft_b"].astype("<i2").tobytes())
            for k in range(OUTPUT_BUCKETS):
                for name, kind in (("l1_w", "i1"), ("l1_b", "<i4"), ("l2_w", "i1"), ("l2_b", "<i4"),
                                   ("l3_w", "<i2"), ("l3_b", "<i4")):
                    f.write(p[name][k].astype(kind).tobytes())
            if "th_w" in p:
                f.write(p["th_w"].astype("i1").tobytes())
            if "pp_w" in p:
                f.write(p["pp_w"].astype("i1").tobytes())


def top_sum(w, k):
    """Per column, the sum of the k largest magnitudes of the integer table w."""
    a = np.abs(w)
    k = min(k, len(a))
    return np.partition(a, len(a) - k, axis=0)[len(a) - k:].sum(0)


ARCHS = {"single": Net, "sparse": SparseNet}


class Asides(torch.nn.Module):
    """What a network is asked in training besides its evaluation: linear answers read from its products.

    They reach the input rows through the products, are no part of the
    network and are not written to its file; a checkpoint keeps them.

    --inside: the labeller's answer in its parts, one set of outputs per
    piece-count bucket, as the labeller's own last layers are.
    --fate: for each man, seen from the side to move as the piece inputs are
    (768 kinds, colours and squares), whether it is captured soon.
    """

    def __init__(self, hidden, parts=0, fate=False):
        super().__init__()
        # From zero, so that the network starts as it would without them and
        # no random number is drawn for them.
        layer = lambda outputs: (torch.nn.Parameter(torch.zeros(outputs, hidden)), torch.nn.Parameter(torch.zeros(outputs)))
        self.parts = parts
        if parts:
            self.inside_w, self.inside_b = layer(OUTPUT_BUCKETS * parts)
        if fate:
            self.fate_w, self.fate_b = layer(768)

    def inside(self, products, bucket, parts):
        """The share of the labeller's parts, scaled to a variance of 1 in all, that the products do not tell."""
        rows = torch.arange(len(products), device=products.device)
        told = torch.addmm(self.inside_b, products, self.inside_w.t()).view(-1, OUTPUT_BUCKETS, self.parts)[rows, bucket]
        return ((told - parts) ** 2).sum(1).mean()

    def fate(self, products, pieces, pad, lost, known):
        """The cross-entropy of a man's fate, over the men that are not kings of the positions whose game is known."""
        there = pieces != pad
        man = torch.where(there, pieces % 768, 0)
        say = torch.addmm(self.fate_b, products, self.fate_w.t()).gather(1, man)
        asked = (there & (man // 64 % 6 != TH.KING)).float() * known[:, None]
        return (F.binary_cross_entropy_with_logits(say, lost, reduction="none") * asked).sum() / asked.sum().clamp(min=1)

    @torch.no_grad()
    def split(self, pairs, half, state):
        """After grow.fill_dead: the reader of a split product is shared between its two halves."""
        for name, w in self.named_parameters():
            if not name.endswith("_w"):
                continue
            moments = state.get(w)
            for slot, source in pairs:
                for a, b in ((slot, source), (slot + half, source + half)):
                    w[:, b] /= 2
                    w[:, a] = w[:, b]
                    if moments:
                        moments["exp_avg"][:, a], moments["exp_avg"][:, b] = 0, 0
                        moments["exp_avg_sq"][:, a] = moments["exp_avg_sq"][:, b]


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
    if "l1_w" in saved:
        th_w = saved.get("th_w")
        teacher = SparseNet(hidden, layout, "ft_shared" in saved, th_w is not None,
                            th_w.shape[1] if th_w is not None else 0, saved["l1_w"].shape[0] // OUTPUT_BUCKETS,
                            PP.ranks_of(th_w.shape[0] - TH.FEATURES - 1) if th_w is not None and th_w.shape[0] > TH.FEATURES + 1
                            else 0)
    else:
        teacher = Net(hidden, layout, "ft_shared" in saved)
    if "score_w" in saved:
        # A labeller (--score-input): it also reads the record's score.
        teacher.score_w = torch.nn.Parameter(torch.zeros(OUTPUT_BUCKETS))
    teacher.load_state_dict(saved)
    return teacher.to(device).requires_grad_(False)


def predict(model, us, them, bucket, score, **kw):
    """The model's output; for a labeller, plus its learned multiple of the record's score.

    A labeller (--score-input) is a network that never plays: it is trained
    to say how the game ended from the position and from what the search said
    about it, so that another network can learn from its answer (--teacher).
    The search knows the tactics, the network learns where the search's score
    is worth more or less than it says, and the result's noise averages out
    over the positions it has seen.
    """
    out = model(us, them, bucket, **kw)
    if getattr(model, "score_w", None) is None:
        return out
    extra = model.score_w[bucket] * (score / SCALE)
    return (out[0] + extra, out[1]) if isinstance(out, tuple) else out + extra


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


def side_aim(net_part, score, bucket, side):
    """What a labeller's answer is replaced by for a position beside the game (--side-aim), as the network's output.

    net_part: the labeller without its multiple of the score; score: the position's own search score; side: two rows of
    one number per piece-count group, for the one and for the other (in 1 / SCALE)."""
    return side[0][bucket] * net_part + side[1][bucket] * (score / SCALE)


class Unpacker:
    """Turns raw records into feature indices and training targets, on the GPU."""

    def __init__(self, king_buckets, device, threats=None):
        # threats: a threats.Finder; then each side's inputs are (pieces, threats).
        self.threats = threats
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
        if self.threats is not None:
            tw, tb, _ = self.threats(sq, code, valid, torch.stack((kw, r[:, 29]), 1))
            white, black = (white, tw), (black, tb)
            pick = lambda c, x, y: tuple(torch.where(c, p, q) for p, q in zip(x, y))
        else:
            pick = torch.where
        white_to_move = (stm == 0)[:, None]
        us = pick(white_to_move, white, black)
        them = pick(white_to_move, black, white)
        bucket = ((valid.sum(1) - 2) // 4).clamp(0, OUTPUT_BUCKETS - 1)
        flip = stm == 1
        score = torch.where(flip, -score, score)
        result = torch.where(flip, 1 - result, result)
        return us, them, bucket, score, result, trusted


def with_kings(rec):
    """Rows of train/shuffle.py --fates as plain ones, and which men are lost [n, 32].

    Their last four bytes hold the men's fates; the kings' squares that
    belong there are read from the piece codes, the ply is left 0."""
    sq, code, valid, _ = record_pieces(rec)
    king = lambda c: torch.where(valid & (code == c), sq, 0).sum(1).to(torch.uint8)
    bits = (rec[:, 28:32].long()[:, :, None] >> torch.arange(8, device=rec.device)) & 1
    none = torch.zeros_like(rec[:, 0])
    plain = torch.cat((rec[:, :28], torch.stack((king(TH.KING), king(6 + TH.KING), none, none), 1)), 1)
    return plain, bits.reshape(len(rec), 32).float()


def has_fates(path):
    """Whether a file's rows carry fates (train/shuffle.py --fates): it is told by its folder's FATES, and its first rows must agree."""
    said = (Path(path).parent / "FATES").exists()
    rec = torch.from_numpy(read_records(path, 0, 1000).copy())
    plain = bool((with_kings(rec)[0][:, 28:30] == rec[:, 28:30]).all())
    if len(rec) and plain == said:
        sys.exit(f"{path}: the bytes of the kings' squares {'hold them, though' if said else 'hold something else, and'} "
                 f"there is {'a' if said else 'no'} file FATES beside it")
    return said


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


SLICE = 16384  # held-out positions evaluated at a time: no more than a batch, or they decide how much of the card a run needs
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


GAME_RECORDS = 600  # more than a game writes (datagen's max_plies is 500)


def false_draws(data):
    """Positions of drawn games that ended with a lone king against pieces that force mate.

    Generation v028 often failed to mate with rook against king at its node
    budget: 1.3% of its games shuffled on to the fifty-move rule, 142,000
    positions of one file at a winning score with a drawn result. Forced
    means a rook or queen, or two minor pieces of which one is a bishop. The
    answer for a position needs the rest of its game in `data`.
    """
    n, beside = len(data), (data[:, 27] & SIBLING_FLAG) != 0
    ply = plies(data)
    rising = (ply[1:] > ply[:-1]) & (beside[1:] == beside[:-1])
    last = np.flatnonzero(np.r_[~rising, True])
    end = data[last]
    false = (end[:, 26] == 1) & ~beside[last]
    codes = np.stack((end[:, 8:24] & 15, end[:, 8:24] >> 4), axis=2).reshape(-1, 32)
    there = np.arange(32) < np.unpackbits(end[:, :8], axis=1).sum(1)[:, None]
    count = lambda code: ((codes == code) & there).sum(1)
    won = np.zeros(len(end), dtype=bool)
    for us, them in ((0, 6), (6, 0)):
        bare = ((codes // 6 == them // 6) & there).sum(1) == 1
        knights, bishops, majors = count(us + 1), count(us + 2), count(us + 3) + count(us + 4)
        won |= bare & ((majors > 0) | ((bishops > 0) & (bishops + knights > 1)))
    return np.repeat(false & won, np.diff(np.r_[-1, last]))


DRAW = 1 << 16  # records whose random numbers for --piece-mix are drawn together
SCANS = 6  # files gone through at once
SCAN = 1 << 22  # records read at a time when a file is gone through


def read_records(path, first, last):
    return np.fromfile(path, dtype=np.uint8, count=(last - first) * RECORD,
                       offset=first * RECORD).reshape(-1, RECORD)


def plies(data):
    return data[:, 30:32].copy().view("<u2")[:, 0].astype(np.int32)


def piece_counts(data):
    """How many pieces each record holds."""
    return np.bitwise_count(data[:, :8].copy().view("<u8")[:, 0])


def parse_piece_mix(text):
    """The 31 weights of --piece-mix, for 2 to 32 pieces: a list, or a file holding one."""
    if Path(text).is_file():
        text = " ".join(line.split("#")[0] for line in Path(text).read_text().splitlines())
    try:
        mix = [float(x) for x in text.replace(",", " ").split()]
    except ValueError:
        raise argparse.ArgumentTypeError(f"neither a file nor numbers: {text[:60]}")
    if len(mix) != 31 or not all(0 <= x < float("inf") for x in mix) or not sum(mix):
        raise argparse.ArgumentTypeError(f"needs 31 weights of 0 or more, for 2 to 32 pieces, not {len(mix)}")
    return mix


def piece_chances(have, mix):
    """The chance with which a record of each piece count (0 to 32) is kept, so
    that of `have` records those kept follow `mix`: 1 where the data has least
    for what is wanted, and less everywhere else."""
    want = np.r_[0.0, 0.0, mix]
    ratio = np.divide(want, have, out=np.zeros(33), where=have > 0)
    return ratio / ratio.max()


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
        # A file of --labelled is taken as it is: its scores are what is to be learned.
        self.labelled = str(path) in args.labelled
        self.targets = tempfile.TemporaryFile(dir=scratch) if args.lookahead and not self.labelled else None
        self.wrong = tempfile.TemporaryFile(dir=scratch) if not args.trust_results else None
        self.extreme = self.noisy = self.unusable = 0
        counts, early = [], []
        with ThreadPoolExecutor(Loader.THREADS) as pool:
            for extreme, noisy, kept, young, target, wrong in pool.map(lambda s: self.scan(*s), slices):
                self.extreme += extreme
                self.noisy += noisy
                counts.append(kept)
                early.append(young)
                if target is not None:
                    self.targets.write(target.tobytes())
                if wrong is not None:
                    self.unusable += int(wrong.sum())
                    self.wrong.write(wrong.tobytes())
        if self.targets is not None:
            self.targets.flush()
        if self.wrong is not None:
            self.wrong.flush()
        # Games are stored whole, so the start of a file is a set of games
        # the training never sees. Holding out part of every file keeps the
        # held-out set the same mixture as the training set, and taking it
        # from the start keeps it the same games while a file is still growing.
        # The held-out positions keep their own scores, so that their error
        # stays comparable between runs.
        kept = sum(counts)
        head = min(kept // 50, args.held_out)
        cum = np.cumsum(counts)
        # The slice in which the first trained position lies, and the record
        # where training starts: that of the kept position numbered `head`.
        where = int(np.searchsorted(cum, head, side="right"))
        self.start, held, early_before = self.rows, [], sum(early[:where])
        for i in range(min(where + 1, len(slices))):
            first, last = slices[i]
            data = self.marked(read_records(path, first, last), first)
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
        self.held = np.concatenate(held)[:head].copy() if held else np.empty((0, RECORD), np.uint8)
        self.skipped = sum(early) - early_before
        self.train = kept - head - self.skipped

    def scan(self, first, last):
        """Counts over records first..last, and their targets if looking ahead."""
        args, m = self.args, last - first
        beyond = GAME_RECORDS if self.wrong is not None else LOOK_TERMS if self.targets is not None else 0
        data = read_records(self.path, first, min(last + beyond, self.rows))
        quiet, score, steady, keep = self.classify(data)
        target = wrong = None
        if self.targets is not None:
            # The whole game is needed to look ahead, so this is done before
            # any position is dropped.
            target = look_ahead(score, plies(data), (data[:, 27] & EXPLORED_FLAG) != 0, args.lookahead,
                                args.sigmoid_scale, beside=(data[:, 27] & SIBLING_FLAG) != 0)[:m]
        if self.wrong is not None:
            wrong = false_draws(data)[:m]
        data, quiet, steady, keep = data[:m], quiet[:m], steady[:m], keep[:m]
        if wrong is not None:
            data[wrong, 27] |= EXPLORED_FLAG
            quiet, _, steady, keep = self.classify(data)
        early = int((keep & (plies(data) < args.min_ply)).sum()) if args.min_ply else 0
        return int((quiet & ~steady).sum()), int((~quiet).sum()), int(keep.sum()), early, target, wrong

    def marked(self, data, first):
        """`data`, records from `first` on, with false draws marked as games whose result says nothing."""
        if self.wrong is not None:
            wrong = np.frombuffer(os.pread(self.wrong.fileno(), len(data), first), dtype=bool)
            data[wrong, 27] |= EXPLORED_FLAG
        if self.labelled:
            data[:, 27] |= LABELLED_FLAG
        return data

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
        if args.score_input:
            # A labeller learns results: a position without one teaches it nothing.
            keep = keep & ((flags & EXPLORED_FLAG) == 0)
        return quiet, score, steady, keep

    def pieces(self, size):
        """The trained part of the file as (file, first record, end) pieces."""
        return [(self, first, min(first + size, self.rows)) for first in range(self.start, self.rows, size)]

    def prepare(self, first, last, turn=0):
        """The training records among records first..last, scores replaced by targets (the same in every pass)."""
        args = self.args
        data = self.marked(read_records(self.path, first, last), first)
        ahead = getattr(args, "fates", 0)
        if ahead:  # shuffle.py --fates: the men's fates go where the kings' squares and the ply were
            game = read_records(self.path, first, min(last + ahead, self.rows))
            lost = FT.fates(game, plies(game), ahead)[: last - first]
        _, target, _, keep = self.classify(data)
        if self.targets is not None:
            target = np.frombuffer(os.pread(self.targets.fileno(), (last - first) * 2, first * 2), dtype="<i2")
        if args.min_ply:
            keep &= plies(data) >= args.min_ply
        # Whole records at a time, which is faster than selecting rows.
        out = data.view(f"V{RECORD}").reshape(-1)[keep].view(np.uint8).reshape(-1, RECORD)
        if getattr(args, "both", False):  # shuffle.py --both: the own score stays, the look-ahead goes where the ply was
            out[:, 30:32] = target[keep].view(np.uint8).reshape(-1, 2)
        else:
            out[:, 24:26] = target[keep].view(np.uint8).reshape(-1, 2)
        if ahead:
            out[:, 28:32] = lost[keep]
        return out


class PreparedFile:
    """A file of rows as RecordFile.prepare gives them, shuffled beforehand (train/shuffle.py, --prepared).

    With --piece-mix only some rows of each pass are kept. How many rows have
    each piece count stands in the folder's pieces.json. The chances come from
    the counts of all files together, so that files whose rows were thinned by
    pieces when they were made are not thinned twice.
    """

    extreme = noisy = unusable = skipped = 0

    def __init__(self, path, index, mix, seed):
        self.path, self.index, self.seed, self.start, self.limit = path, index, seed, 0, None
        self.rows = self.train = Path(path).stat().st_size // RECORD
        self.held = np.empty((0, RECORD), np.uint8)
        if mix:
            self.have = np.array(json.loads((Path(path).parent / "pieces.json").read_text())[Path(path).name], np.int64)
            assert self.have.sum() == self.rows, f"{path}: not the file that pieces.json counted"

    pieces = RecordFile.pieces

    def keep_pieces(self, chances, passes):
        """From now on keep a row with the chance of its piece count.

        Each row has a fixed random number, the same however often it is read;
        every pass shifts them all by 1 / `passes` of the range. So a pass
        keeps other rows than the one before, the passes together use every
        row about equally often, and a resumed run keeps the same.
        """
        self.limit = np.ceil(chances * 2.0 ** 32).astype(np.uint64)
        self.shift = 2 ** 32 / max(passes, 1)

    def prepare(self, first, last, turn=0):
        data = read_records(self.path, first, last)
        if self.limit is None:
            return data
        number = np.empty(len(data), np.uint32)
        # A generator per block of the file, so that it does not matter in which pieces it is read.
        for block in range(first // DRAW, (last - 1) // DRAW + 1):
            i, j = max(first, block * DRAW), min(last, (block + 1) * DRAW)
            numbers = np.random.default_rng((self.seed, self.index, block)).integers(0, 2 ** 32, DRAW, np.uint32)
            number[i - first: j - first] = numbers[i - block * DRAW: j - block * DRAW]
        number += np.uint32(int(turn * self.shift) % 2 ** 32)
        keep = number < self.limit[piece_counts(data)]
        return data.view(f"V{RECORD}").reshape(-1)[keep].view(np.uint8).reshape(-1, RECORD)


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
        self.skip = self.turn = 0
        if start is not None:
            self.order.set_state(start[0])
            self.skip = start[1]
            self.turn = start[2] if len(start) > 2 else 0  # the number of the pass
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
                        for part in pool.map(lambda p: p[0].prepare(p[1], p[2], self.turn), group):
                            host[at: at + len(part)] = part
                            at += len(part)
                        self.ready.put((at, (state, g // self.MIX, self.turn)))
                        self.free.get().synchronize()
                    self.skip = 0
                    self.turn += 1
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


def integer_accumulators(net, ft_w, ft_b, rec, th_w=None, pp_w=None):
    """Both sides' accumulators as the engine has them, the side to move and the piece count."""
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
        if th_w is not None:
            # Rows of width K reach the first K numbers (--threat-hidden).
            for f in TH.features({sq: code for code, sq in pieces}, persp, kings[persp]):
                a[: th_w.shape[1]] += th_w[f]
        if pp_w is not None:
            # Pawn-pair rows, as wide as the threat rows.
            for f in PP.features({sq: code for code, sq in pieces}, persp, kings[persp], net.pawn_pairs):
                a[: pp_w.shape[1]] += pp_w[f]
        assert np.abs(a).max() < 32768, "accumulator would overflow 16 bits"
        acc.append(a)
    return acc, stm, len(pieces)


def integer_eval(net, quantised, rec):
    """The engine's exact integer arithmetic for one record, in plain Python."""
    if isinstance(net, SparseNet):
        return integer_eval_sparse(net, quantised, rec)
    ft_w, ft_b, out_w, out_b, qb = quantised
    acc, stm, n = integer_accumulators(net, ft_w, ft_b, rec)
    acc = [np.clip(a, 0, QA) for a in acc]
    ob = min((n - 2) // 4, OUTPUT_BUCKETS - 1)
    h = net.hidden
    total = int((acc[stm] ** 2 * out_w[ob, :h]).sum() + (acc[stm ^ 1] ** 2 * out_w[ob, h:]).sum())
    return trunc_div((trunc_div(total, QA) + int(out_b[ob])) * SCALE, QA * qb)


def integer_eval_sparse(net, p, rec):
    """src/nnue_sparse.rs for one record, in plain Python."""
    acc, stm, n = integer_accumulators(net, p["ft_w"], p["ft_b"], rec, p.get("th_w"), p.get("pp_w"))
    h = net.hidden // 2
    x = []
    for a in (acc[stm], acc[stm ^ 1]):
        a = np.clip(a, 0, QA)
        x.append((a[:h] * a[h:] + 256) >> 9)
    x = np.concatenate(x)
    ob = min((n - 2) // 4, OUTPUT_BUCKETS - 1)
    y1 = p["l1_w"][ob] @ x + p["l1_b"][ob]
    square = (np.clip(y1, -16383, 16383) ** 2 + (1 << 18)) >> 19
    x2 = np.concatenate((np.minimum(square, 127), np.clip((y1 + 32) >> 6, 0, 127)))
    y2 = p["l2_w"][ob] @ x2 + p["l2_b"][ob]
    total = int(np.clip((y2 + 32) >> 6, 0, 127) @ p["l3_w"][ob]) + int(p["l3_b"][ob]) + 16 * int(y1[-1])
    return trunc_div(total * p["scale"], 127 * 1024 * 1024)


def record_pieces(rec):
    """Unpacked like Unpacker: squares [n, 32] (64 where none), codes, which are real, king squares [n, 2]."""
    n = rec.shape[0]
    r = rec.long()
    bits = ((r[:, 0:8].unsqueeze(2) >> torch.arange(8, device=rec.device).view(1, 1, 8)) & 1).reshape(n, 64)
    sq = torch.where(bits.bool(), torch.arange(64, device=rec.device).view(1, 64), 64).sort(dim=1).values[:, :32]
    pcs = r[:, 8:24]
    code = torch.stack((pcs & 15, pcs >> 4), dim=2).reshape(n, 32)
    return sq, code, sq < 64, torch.stack((r[:, 28], r[:, 29]), 1)


def threat_overflow(finder, rec):
    return finder(*record_pieces(rec))[2]


def check_threats(finder, rec, device):
    """The GPU's threat features equal the plain enumeration (threats.features) on these records."""
    sq, code, valid, kings = record_pieces(rec)
    white, black, _ = finder(sq, code, valid, kings)
    for i, r in enumerate(rec.cpu().numpy()):
        occ = int.from_bytes(bytes(r[0:8]), "little")
        nibbles = [x for b in r[8:24] for x in (int(b) & 15, int(b) >> 4)]
        board = {s: nibbles[j] for j, s in enumerate(s for s in range(64) if occ >> s & 1)}
        for persp, got in ((0, white[i]), (1, black[i])):
            want = sorted(TH.features(board, persp, int(r[28 + persp]), finder.pawn_pairs))
            have = sorted(x for x in got.tolist() if x != TH.FEATURES)
            if want != have and len(want) <= finder.width:
                raise SystemExit(f"threat features differ from the plain enumeration on {record_fen(r)}, side {persp}")
    print(f"threat{' and pawn-pair' if finder.pawn_pairs else ''} features found on the card equal the plain "
          f"enumeration on {len(rec):,} positions")


def check_add_rows(net, us, them):
    """sparse_rows.add_rows, forward and table gradient, against embedding_bag on these inputs.

    The threat rows start at zero, so the comparison of the two forward
    paths at start-up says nothing about them: here the table is random and
    as wide as the network's (--threat-hidden K: its rows reach the first K
    columns only).
    """
    gen = torch.Generator(device=net.th_w.device).manual_seed(1)
    rand = lambda *shape: torch.randn(*shape, device=net.th_w.device, generator=gen)
    table = (rand(*net.th_w.shape) * 0.05).index_fill_(0, torch.tensor([TH.FEATURES], device=net.th_w.device), 0)
    table.requires_grad_(True)
    a, b = rand(len(us[1]), net.hidden), rand(len(them[1]), net.hidden)
    ga, gb = rand(*a.shape), rand(*b.shape)
    oa, ob = add_rows(a, b, table, us[1].contiguous(), them[1].contiguous(), TH.FEATURES)
    k = table.shape[1]
    ref = [torch.cat((x[:, :k] + F.embedding_bag(i, table, padding_idx=TH.FEATURES, mode="sum"), x[:, k:]), 1)
           for x, i in ((a, us[1]), (b, them[1]))]
    forward = max((oa - ref[0]).abs().max().item(), (ob - ref[1]).abs().max().item())
    grad, = torch.autograd.grad((oa * ga).sum() + (ob * gb).sum(), table)
    want, = torch.autograd.grad((ref[0] * ga).sum() + (ref[1] * gb).sum(), table)
    backward = (grad - want).abs().max().item()
    assert forward < 1e-4 and backward < 1e-2, f"add_rows differs from embedding_bag by {forward} (sums), {backward} (gradient)"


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
    ft_w, ft_b, out_w, out_b, qb = quantised
    h, device, n = net.hidden, records.device, 2 * net.hidden + 1
    table = torch.cat((torch.from_numpy(ft_w), torch.zeros(1, h, dtype=torch.int64))).to(device)
    ft_bias = torch.from_numpy(ft_b).to(device)
    # In the engine's units the output is (sum a^2 w / QA + b) / (QA qb), so
    # with x = (a^2 / QA for both sides, 1) it is x . (w, b) / (QA qb).
    gram = torch.zeros(OUTPUT_BUCKETS, n, n, dtype=torch.float64, device=device)
    cross = torch.zeros(OUTPUT_BUCKETS, n, dtype=torch.float64, device=device)
    for i in range(0, len(records), 2048):
        us, them, bucket = unpack(records[i: i + 2048])[:3]
        sides = [(table[idx].sum(1) + ft_bias).clamp(0, QA).double() ** 2 / QA for idx in (us, them)]
        x = torch.cat(sides + [torch.ones(len(us), 1, dtype=torch.float64, device=device)], 1)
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
    return ft_w, ft_b, out_w, out_b, qb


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
RESUME_FREE = ("resume", "checkpoint_minutes", "engine", "card_lock", "card_after")


def result_weight(step, steps, start, end, begin):
    """The weight of the game result at `step` of `steps`: `start`, and with
    `end` set, rising linearly from `start` at step `begin` x `steps` to `end`
    at the last step (steps - 1)."""
    if end is None:
        return start
    first = int(begin * steps)
    if step < first:
        return start
    return start + (end - start) * min(1.0, (step - first) / max(steps - 1 - first, 1))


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
    ap.add_argument("--arch", choices=sorted(ARCHS), default="single",
                    help="single: one output layer on squared accumulators (file format 2); sparse: 8-bit "
                         "input weights, pairwise products and a three-layer head (format 3, SparseNet); "
                         "the engine must be built with a network of the same format to check the export")
    ap.add_argument("--sparsity", type=float, default=0.0, metavar="W",
                    help="with --arch sparse, add W x the mean pairwise product to the training loss, "
                         "so that more of them are zero and the engine's first layer has less to do")
    ap.add_argument("--qat", type=float, default=0.0, metavar="FRACTION",
                    help="with --arch sparse, train the last FRACTION of the steps with the layers after "
                         "the inputs rounded as the engine rounds them (quantisation-aware training), so "
                         "that the exported network loses less to rounding")
    ap.add_argument("--threats", action="store_true",
                    help="with --arch sparse, threat inputs (docs/threats-v2.md): rows summed into the same "
                         "accumulator, starting at zero; the engine must be built with a threat network")
    ap.add_argument("--threat-width", type=int, default=96, metavar="N",
                    help="threat features per side kept for a position (the trainer reports how many have more)")
    ap.add_argument("--pawn-pairs", action="store_true",
                    help="with --threats, pawn-pair inputs (docs/threats-v2.md): two pawns at most a file apart, "
                         "1,488 rows per side at --pair-ranks 5 as wide as the threat rows, in the same table and accumulator")
    ap.add_argument("--pair-ranks", type=int, default=5, choices=range(1, 6), metavar="R",
                    help="with --pawn-pairs, pairs at most R ranks apart (1-5; 5: any two ranks of 2-7, 1,488 "
                         "features; 2: 960, pawns side by side, chains, levers and close doubled pawns)")
    ap.add_argument("--pair-width", type=int, default=64, metavar="N",
                    help="with --pawn-pairs, slots per side added to --threat-width for the pawn pairs (they "
                         "share the slots: what does not fit in the sum is cut and reported)")
    ap.add_argument("--threat-hidden", type=int, default=0, metavar="K",
                    help="with --threats, threat rows K wide that reach only the first K numbers of each side's "
                         "accumulator (a multiple of 64; 0: all of them). The head multiplies number j by number "
                         "j + hidden/2, so K = hidden/2 still reaches every product, with half the engine's "
                         "row loads (docs/threats-v2.md)")
    ap.add_argument("--l1", type=int, default=L1, choices=(16, 32),
                    help="with --arch sparse, the width of the first layer after the products (the engine "
                         "reads it from the header)")
    ap.add_argument("--qat-inputs", action="store_true",
                    help="with --qat, the first layer (piece and threat rows) computes with weights rounded to "
                         "the engine's 1/255 steps as well. Rounding them only at export moves the evaluation "
                         "by about 10 cp on average")
    ap.add_argument("--revive", type=int, default=0, metavar="N",
                    help="with --arch sparse, N times over the steps before --revive-until, fill the dead pairs "
                         "of hidden numbers (j and j + hidden/2, multiplied in the head) by splitting living "
                         "ones (grow.py). A pair dies when both its numbers stay at zero: it gets no gradient, "
                         "weight decay shrinks its weights to nothing and it never comes back. 0: never")
    ap.add_argument("--revive-until", type=float, default=0.6, metavar="FRACTION",
                    help="with --revive, the share of the steps over which the revivals are spread, so that "
                         "the revived pairs have the rest of the run to settle")
    ap.add_argument("--king-buckets", type=int, default=1, choices=sorted(king_bucket_layouts()))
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
    ap.add_argument("--wdl-end", type=float, metavar="W",
                    help="raise the result weight linearly from --wdl to W over the last part of the run "
                         "(from --wdl-from on). The held-out loss stays against the --wdl target, so it "
                         "remains comparable with other runs")
    ap.add_argument("--wdl-from", type=float, default=0.75, metavar="FRACTION",
                    help="with --wdl-end, the share of the steps after which the result weight starts to rise")
    ap.add_argument("--score-input", action="store_true",
                    help="train a labeller: the network's output plus a learned multiple (one per piece-count "
                         "bucket) of the record's score. It is not exported and cannot play; its .pt is for "
                         "--teacher. Meant with --wdl 1.0, so that it learns the result")
    ap.add_argument("--teacher", metavar="FILE[,FILE...]",
                    help="a network of our own (the .pt beside a .nnue, or a checkpoint) whose "
                         "evaluation, computed on each batch, is mixed into the search score as the "
                         "target: knowledge distillation from a wider network into a faster one. Its "
                         "output is first rescaled to the data's units on the held-out positions "
                         "(fit_teacher_scale). The held-out loss stays against the usual targets")
    ap.add_argument("--teacher-weight", type=float, default=0.5, metavar="W",
                    help="with --teacher, the score part of the target is (1 - W) x the search score "
                         "and W x the teacher; the result keeps its --wdl weight")
    ap.add_argument("--inside", type=float, default=0.0, metavar="W",
                    help="with a labeller as --teacher: the network's products must also tell, through a linear layer "
                         "of their own that is thrown away at the end, the 33 numbers whose sum is the labeller's own "
                         "part of its answer. Added to the loss: W x the share of them not told. The labeller says them "
                         "of the position alone, so they are free of the noise of the score that the target carries. "
                         "At 0.01 it pulls at a trained net's products 0.4 times as hard as the evaluation does")
    ap.add_argument("--fate", type=float, metavar="W",
                    help="with --prepared rows of train/shuffle.py --fates: the network's products must also tell, through "
                         "a linear layer of their own that is thrown away at the end, which men are captured in the next "
                         "plies of the game. Added to the loss: W x the cross-entropy of a man (1 pulls at a trained net's "
                         "products 0.4 times as hard as the evaluation does). 0: the same rows without it")
    ap.add_argument("--aside-until", type=float, default=0.9, metavar="FRACTION",
                    help="with --inside and --fate, the share of the steps after which they no longer count")
    ap.add_argument("--teacher-bucket-scale", metavar="S0,...,S7",
                    help="with --teacher: multiply the teacher's output by these, one per piece-count group "
                         "from 2-5 to 30-32 pieces, after it has been fitted to the scores. For targets as "
                         "stronger play would make them: what a score is worth in results moves with the "
                         "phase as the play gets stronger (EXPERIMENTS.md)")
    ap.add_argument("--max-score", type=int, default=4000, help="drop positions with a larger |score|")
    ap.add_argument("--no-siblings", action="store_true",
                    help="leave out the positions beside the games (datagen `siblings`), "
                         "to compare a data set with and without them")
    ap.add_argument("--keep-noisy", action="store_true",
                    help="also train on positions whose best move was a capture or promotion, "
                         "which are normally left out because their score is not a static one")
    ap.add_argument("--held-out", type=int, default=500_000, metavar="N",
                    help="positions held out of a file at most (a fiftieth of it if that is less). They stay on the "
                         "graphics card, so a list of many files needs a smaller N")
    ap.add_argument("--normalise", type=float, default=0.0, metavar="K",
                    help="rescale every file's scores so that sigmoid(score / K) best predicts that "
                         "file's game results, putting data labelled by different evaluations into "
                         "the same units; 0 leaves the scores as they are")
    ap.add_argument("--lookahead", type=float, default=0.9, metavar="DECAY",
                    help="mix each position's score with the scores of the positions that followed it "
                         "in its game, each counting DECAY times the one before (see look_ahead); "
                         "0 uses the position's own score only. 0.9 with --weight-decay 0.1 measured "
                         "+22 to +30 Elo over plain targets; without the decay it did nothing")
    ap.add_argument("--labelled", nargs="+", default=[], metavar="FILE",
                    help="those files of --data whose score field already holds what is to be learned (a "
                         "labeller's answer): no looking ahead and no --teacher for them, the rest as ever")
    ap.add_argument("--side-aim", metavar="FILE",
                    help="with a labeller as --teacher that learned from look-ahead scores: positions beside the game have only "
                         "their own search score, which it misreads, and no result, so they are taught smaller numbers than the "
                         "same positions in a game. FILE is a JSON object with 'net' and 'score', eight numbers each, one per "
                         "piece-count group: the aim of such a position is net x the labeller's own part + score x the score, "
                         "fitted to what positions of games are taught on average. Files of --labelled are not touched")
    ap.add_argument("--prepared", metavar="HELD",
                    help="the files of --data come from train/shuffle.py: rows with their targets, in random "
                         "order, taken as they are; HELD is its held.bin. --lookahead, --held-out, --max-score and "
                         "--labelled have done their work there already")
    ap.add_argument("--piece-mix", type=parse_piece_mix, metavar="W2,...,W32",
                    help="with --prepared, train on positions in these proportions by their number of pieces, 2 to "
                         "32: 31 numbers, or a file of them. Rows are dropped at random where there are too many, "
                         "others in each pass, and the files are read more often, so that the number of steps stays "
                         "that of --epochs passes without it. The held-out positions are not affected")
    ap.add_argument("--sigmoid-scale", type=float, default=SCALE,
                    help="centipawns per unit when scores are squashed for the loss; larger values "
                         "put more weight on getting big advantages right")
    ap.add_argument("--loss-scale", type=float, default=0.0, metavar="K",
                    help="compare evaluations and targets as sigmoid(x / K) in the loss (0: --sigmoid-scale). "
                         "Results fit the scores at K about 110; at 400 a won position's target is about 0.8 "
                         "and a fifth of the loss lies in positions that are decided. The look-ahead mix keeps "
                         "--sigmoid-scale. The loss grows, so --sparsity must grow with it")
    ap.add_argument("--trust-results", action="store_true",
                    help="use every recorded result, also those of drawn games that ended with a lone king "
                         "against mating material (false_draws); without it their results are not used, and a "
                         "labeller leaves their positions out")
    ap.add_argument("--loss-power", type=float, default=2.0,
                    help="exponent of the error in the training loss; above 2 concentrates on the "
                         "positions the network gets most wrong (held-out loss is always squared error)")
    ap.add_argument("--weight-decay", type=float, default=0.1,
                    help="AdamW weight decay: 0.1 gave the lowest held-out loss and the best play "
                         "of 0 to 1.0 (HISTORY.md)")
    ap.add_argument("--lr-head", type=float, default=1.0, metavar="M",
                    help="with --threats, the layers after the products (l1, l2, l3) learn at M times the "
                         "rate of the inputs. Their --weight-decay stays, so where a weight settles does not "
                         "move, only how far a step carries it")
    ap.add_argument("--beta1", type=float, default=0.9,
                    help="AdamW's first-moment decay (Motor measured +4 Elo from 0.95; not tried here before)")
    ap.add_argument("--over-weight", type=float, default=1.0, metavar="W",
                    help="weight, in the training loss, of the positions the network rates above their target "
                         "(1.0: none). Stockfish's trainer weighs those more (its qp_asymmetry); the held-out "
                         "loss stays plain squared error")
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
    ap.add_argument("--card-lock", metavar="FILE",
                    help="read the data files first, then queue for the card on this lock file (as `flock FILE` "
                         "does), so that a run can get ready while another trains; held until the end. "
                         "--resume may then name weights that the run before it has yet to write")
    ap.add_argument("--card-after", metavar="FILE",
                    help="with --card-lock: join the queue only once this file exists (whose turn it is)")
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()
    if args.piece_mix and not args.prepared:
        ap.error("--piece-mix needs --prepared (train/shuffle.py)")
    if args.card_after and not args.card_lock:
        ap.error("--card-after needs --card-lock")
    if not 0 <= args.wdl_from < 1:
        ap.error("--wdl-from is a share of the steps, from 0 up to (not including) 1")
    if args.revive < 0 or not 0 < args.revive_until <= 1:
        ap.error("--revive is a count (0: off) and --revive-until a share of the steps, above 0 and at most 1")

    # A checkpoint holds everything a run needs to go on exactly as if it had
    # not stopped: the network, the optimizer, the step (the learning rate
    # follows from it), the place in the stream of data with the random
    # state that shuffled it, and the settings and data it is valid for.
    checkpoint_path = Path(args.out).with_suffix(".ckpt")
    resumed = weights = None
    awaited = args.card_lock and args.resume and not Path(args.resume).exists()
    if args.resume and not awaited:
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
    # Every file is gone through once here (RecordFile), several at a time: one after the
    # other, a list of 1,600 files kept the card waiting for 20 minutes.
    if args.prepared:
        files = [PreparedFile(path, i, args.piece_mix, args.seed) for i, path in enumerate(args.data)]
        files[0].held = np.fromfile(args.prepared, dtype=np.uint8).reshape(-1, RECORD)
    else:
        with ThreadPoolExecutor(SCANS) as pool:
            files = list(pool.map(lambda path: RecordFile(path, args, Path(args.out).parent), args.data))
    if args.card_lock:
        print(f"files read; waiting for {args.card_lock}", flush=True)
        while args.card_after and not Path(args.card_after).exists():
            time.sleep(1)
        card = open(args.card_lock, "a")  # referenced until the process ends, and the lock with it
        fcntl.flock(card, fcntl.LOCK_EX)
        time.sleep(2)  # the run before gives up its lock a moment before its memory
        while awaited and not Path(args.resume).exists():
            time.sleep(1)
        if awaited:
            weights = torch.load(args.resume, map_location="cpu")
        print(f"the card is ours at {time.strftime('%H:%M:%S')}", flush=True)
    if len({has_fates(path) for path in args.data} | {args.fate is not None}) > 1:
        sys.exit("rows with fates (train/shuffle.py --fates) and --fate W go together; --fate 0 reads them and asks nothing")
    if args.fate is not None and not args.prepared:
        sys.exit("--fate needs --prepared")
    n = sum(f.train for f in files)
    epochs, chunk, load = args.epochs, args.chunk, args.chunk
    if args.piece_mix:
        if n <= args.chunk:
            sys.exit("--piece-mix needs more rows than --chunk")
        have = sum(f.have for f in files)
        chances = piece_chances(have, args.piece_mix)
        kept = have * chances
        share = kept.sum() / n
        epochs = args.epochs / share  # as many steps as without the mixture
        for f in files:
            f.keep_pieces(chances, epochs)
        chunk, load = int(args.chunk / share), int(args.chunk * 1.1)
        print(f"--piece-mix keeps {share:.4f} of {n:,} rows in each pass, others each time: {epochs:.2f} passes, "
              f"so rows of the piece counts most wanted are seen {epochs:.1f} times and not {args.epochs:g}")
        print("pieces: share of the data -> share kept (chance)")
        for c in range(2, 33):
            print(f"  {c:2d}: {100 * have[c] / n:6.3f}% -> {100 * kept[c] / kept.sum():6.3f}% ({chances[c]:.3f})")
        n = int(kept.sum())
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
        pieces = [p for f in files for p in f.pieces(max(chunk // Loader.MIX, 1))]
        train, loader = None, Loader(pieces, load, args.seed, device,
                                     resumed["position"]["load"] if resumed else None)
    print(f"{n:,} training positions, {n_val:,} held out ({extreme:,} dropped for extreme scores, "
          f"{noisy:,} with a capture pending, {sum(f.unusable for f in files):,} records of false draws" + (f", {skipped:,} before ply {args.min_ply}" if args.min_ply else "") + ")")

    layout = king_bucket_layouts()[args.king_buckets]
    if args.threats and args.arch != "sparse":
        sys.exit("--threats needs --arch sparse")
    if args.threat_hidden and not (args.threats and 0 < args.threat_hidden <= args.hidden and args.threat_hidden % 64 == 0):
        sys.exit("--threat-hidden needs --threats and a multiple of 64 no larger than --hidden")
    if args.l1 != L1 and args.arch != "sparse":
        sys.exit("--l1 needs --arch sparse")
    if args.qat_inputs and (args.arch != "sparse" or not args.qat):
        sys.exit("--qat-inputs needs --arch sparse and --qat")
    if args.revive and args.arch != "sparse":
        sys.exit("--revive needs --arch sparse: only its pairwise products can die")
    if args.pawn_pairs and not args.threats:
        sys.exit("--pawn-pairs needs --threats")
    # The pawn pairs' rank distance, 0 without them.
    pair_ranks = args.pair_ranks if args.pawn_pairs else 0
    net = (SparseNet(args.hidden, layout, args.shared_inputs, args.threats, args.threat_hidden, args.l1, pair_ranks)
           if args.arch == "sparse" else ARCHS[args.arch](args.hidden, layout, args.shared_inputs)).to(device)
    net.qat_inputs = args.qat_inputs
    if args.score_input:
        # sigmoid(score / 170) predicts results about best, so start near SCALE / 170.
        net.score_w = torch.nn.Parameter(torch.full((OUTPUT_BUCKETS,), 2.0, device=device))
    if resumed:
        net.load_state_dict(resumed["net"])
    elif weights is not None:
        net.load_state_dict(weights)
    # Slots per side for the threats, and with --pawn-pairs for the pawn pairs after them.
    find_width = args.threat_width + (args.pair_width if args.pawn_pairs else 0)
    finder = TH.Finder(device, find_width, pair_ranks) if args.threats else None
    unpack = Unpacker(layout, device, finder)
    if finder is not None and n_val:
        check_threats(finder, val[:2000], device)
        over = 0
        with torch.no_grad():
            for i in range(0, n_val, SLICE):
                over += int(threat_overflow(finder, val[i: i + SLICE]).sum())
        print(f"threat inputs: {TH.FEATURES:,} per side"
              + (f" and {PP.features_count(pair_ranks):,} pawn pairs (at most {pair_ranks} ranks apart)" if pair_ranks else "")
              + f"; {over:,} held-out positions have more than {find_width} for a side (their lists are cut)")
    if n_val:
        with torch.no_grad():
            sample = unpack(val[:4096])[:3]
            gap = (net(*sample) - net.forward_by_lookup(*sample)).abs().max().item()
            assert gap < 1e-4, f"the two ways of computing the network disagree by {gap}"
        if args.threats and not args.hidden % SPARSE_BH:
            check_add_rows(net, *sample[:2])
    teacher = teacher_unpack = None
    more = []
    teacher_c = 1.0
    if args.teacher:
        # Several, separated by commas: the mean of their answers, under one factor.
        teacher, *more = (load_teacher(path, device) for path in args.teacher.split(","))
        if any(m.king_buckets != teacher.king_buckets or m.hidden != teacher.hidden or getattr(m, "score_w", None) is None
               for m in more) or (more and (args.side_aim or getattr(teacher, "th_w", None) is not None)):
            sys.exit("several --teacher: labellers of one shape, without threat inputs and without --side-aim")
        # A teacher without threat inputs reads only the piece part of the
        # student's inputs; one with them needs its own when the student has
        # none, or when their pawn pairs differ (one without, or another R).
        teacher_threats = getattr(teacher, "th_w", None) is not None
        teacher_pairs = teacher.pawn_pairs if teacher_threats else 0
        if teacher.king_buckets != layout or (teacher_threats and (not args.threats or teacher_pairs != pair_ranks)):
            same = finder is not None and finder.pawn_pairs == teacher_pairs
            width = args.threat_width + (args.pair_width if teacher_pairs else 0)
            teacher_unpack = Unpacker(teacher.king_buckets, device,
                                      (finder if same else TH.Finder(device, width, teacher_pairs)) if teacher_threats else None)
    asides = None
    if args.inside and (not n_val or not isinstance(teacher, SparseNet)):
        sys.exit("--inside needs a --teacher of --arch sparse and held-out positions")
    if args.inside or args.fate:
        if args.arch != "sparse" or args.eager:
            sys.exit("--inside and --fate need --arch sparse and no --eager")
        asides = Asides(args.hidden, (L2 + 1) * (1 + len(more)) if args.inside else 0, bool(args.fate)).to(device)
        if resumed:
            asides.load_state_dict(resumed["asides"])
    # Whether the training step is compiled and recorded as a CUDA graph (below).
    if args.eager:
        # As before 2026-12-16: bucketed first layers by the bucket split.
        net.sparse = False
        if teacher is not None:
            for m in (teacher, *more):
                m.sparse = False
    # A bucket split (a width the row sums do not take) cannot be recorded.
    capture = not args.eager and all(m.n_buckets == 1 or m.sparse for m in (net, teacher, *more) if m is not None)
    if capture:
        # The learning rate lives on the card, so that a recorded step reads
        # the current one.
        lr = torch.tensor(args.lr, device=device)
        kw = dict(lr=lr, weight_decay=args.weight_decay, betas=(args.beta1, 0.999), fused=True, capturable=True)
        own = {}
        if args.lr_head != 1.0:
            if not args.threats:
                sys.exit("--lr-head needs --threats")
            lr_head = torch.tensor(args.lr * args.lr_head, device=device)
            own = {p: {"lr": lr_head} for name, p in net.named_parameters() if name.startswith(("l1_", "l2_", "l3_"))}
            if asides:
                own.update({p: {"lr": lr_head} for p in asides.parameters()})
        learned = [*net.parameters(), *(asides.parameters() if asides else ())]
        # The threat table is most of the weights: its update and clip in one kernel.
        opt = (ClippedAdamW(learned, net.th_w, TH_CLIP, own=own, **kw) if args.threats
               else torch.optim.AdamW(learned, **kw))
    else:
        if args.lr_head != 1.0:
            sys.exit("--lr-head needs a recorded step (no --eager)")
        lr = None
        opt = torch.optim.AdamW(net.parameters(), lr=args.lr, weight_decay=args.weight_decay,
                                betas=(args.beta1, 0.999), fused=None if args.eager else True)
    if resumed:
        opt.load_state_dict(resumed["opt"])
        if lr is not None:
            # Loading replaced the learning rate the recorded step must read.
            for group in opt.param_groups:
                group["lr"] = lr_head if any("lr" in own.get(p, {}) for p in group["params"]) else lr
        torch.set_rng_state(resumed["cpu_rng"])
    steps = int(epochs * n / args.batch)
    # --revive: the steps before which dead pairs are filled, the k-th at
    # int(until * steps * k / N).
    revive_at = {int(args.revive_until * steps * k / args.revive) for k in range(1, args.revive + 1)}
    floor = args.final_lr / args.lr

    # With --wdl-end the result weight changes every step, so it lives on the
    # card like the learning rate, for the recorded step to read.
    wdl = torch.tensor(args.wdl, device=device) if args.wdl_end is not None else None

    def wdl_at(s):
        return result_weight(s, steps, args.wdl, args.wdl_end, args.wdl_from)

    # On the card for the same reason: 1 while the asides count, then 0.
    aside_on = torch.ones((), device=device)
    aside_end = int(args.aside_until * steps)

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
            if args.lr_head != 1.0:
                lr_head.fill_(args.lr * args.lr_head * lr_factor(s))

    teacher_bucket = None  # --teacher-bucket-scale, set once the teacher's own scale is fitted
    beside_aim = None  # --side-aim, likewise

    inside_size = inside_mean = None  # --inside, per piece-count bucket: what the labeller's parts are multiplied by, and their means

    def teacher_eval(rec, inputs, score, keep=None):
        """The teacher's evaluation in the units of the data's scores. keep: a list, which gets each teacher's parts."""
        if teacher_unpack is not None:
            inputs = teacher_unpack(rec)[:3]
        kept = [None if keep is None else {} for _ in (teacher, *more)]
        if keep is not None:
            keep.extend(kept)
        part = teacher(*inputs) if keep is None else teacher(*inputs, keep=kept[0])
        out = part if getattr(teacher, "score_w", None) is None else part + teacher.score_w[inputs[2]] * (score / SCALE)
        for m, k in zip(more, kept[1:]):
            out = out + (predict(m, *inputs, score) if k is None else predict(m, *inputs, score, keep=k))
        out = out * (teacher_c * SCALE / (1 + len(more)))
        if teacher_bucket is not None:
            out = out * teacher_bucket[inputs[2]]
        if beside_aim is not None:
            own = side_aim(part, score, inputs[2], beside_aim) * SCALE
            out = torch.where((rec[:, 27] & SIBLING_FLAG) != 0, own, out)
        return out

    def loss_on(rec, power=2.0, teach=False, train=False, wdl=None):
        if train and args.fate is not None:
            rec, lost = with_kings(rec)
        us, them, bucket, score, result, trusted = unpack(rec)
        seen = {} if train and asides else None
        taught = [] if train and args.inside else None
        k = args.loss_scale or args.sigmoid_scale
        weight = (args.wdl if wdl is None else wdl) * trusted
        aim = torch.sigmoid(score / k)
        if teach:
            w = args.teacher_weight
            if args.labelled or args.prepared:
                w = w * ((rec[:, 27] & LABELLED_FLAG) == 0).float()
            aim = (1 - w) * aim + w * torch.sigmoid(teacher_eval(rec, (us, them, bucket), score, taught) / k)
        target = (1 - weight) * aim + weight * result
        penalty = 0.0
        if train and args.sparsity:
            out, activity = predict(net, us, them, bucket, score, activity=True, **({} if seen is None else {"keep": seen}))
            penalty = args.sparsity * activity
        else:
            out = predict(net, us, them, bucket, score, **({} if seen is None else {"keep": seen}))
        error = torch.sigmoid(out * (SCALE / k)) - target
        loss = error ** 2 if power == 2.0 else error.abs() ** power
        if train and args.over_weight != 1.0:
            loss = loss * torch.where(error > 0, args.over_weight, 1.0)
        if seen is not None:
            plain = loss.mean() + penalty
            total, told = plain, [plain]
            if args.inside:
                parts = (torch.cat([t["parts"] for t in taught], 1) - inside_mean[bucket]) * inside_size[bucket][:, None]
                told.append(asides.inside(seen["products"], bucket, parts))
                total = total + aside_on * args.inside * told[-1]
            if args.fate:
                known = trusted * ((rec[:, 27] & SIBLING_FLAG) == 0).float()
                told.append(asides.fate(seen["products"], us[0] if args.threats else us, unpack.pad, lost, known))
                total = total + aside_on * args.fate * told[-1]
            return total, torch.stack(told).detach()
        return loss.mean() + penalty

    if teacher is not None:
        with torch.no_grad():
            parts, scores = [], []
            for i in range(0, n_val, SLICE):
                chunk = val[i: i + SLICE]
                if args.labelled or args.prepared:
                    chunk = chunk[(chunk[:, 27] & LABELLED_FLAG) == 0]
                    if not len(chunk):
                        continue
                us, them, bucket, score = unpack(chunk)[:4]
                parts.append(teacher_eval(chunk, (us, them, bucket), score).cpu().numpy())
                scores.append(score.cpu().numpy())
        teacher_c = fit_teacher_scale(np.concatenate(parts), np.concatenate(scores), args.sigmoid_scale)
        del parts, scores
        if args.teacher_bucket_scale:
            factors = [float(x) for x in args.teacher_bucket_scale.split(",")]
            if len(factors) != OUTPUT_BUCKETS:
                raise SystemExit(f"--teacher-bucket-scale needs {OUTPUT_BUCKETS} numbers")
            teacher_bucket = torch.tensor(factors, device=device)
        if args.side_aim:
            with open(args.side_aim) as f:
                told = json.load(f)
            beside_aim = torch.tensor([told["net"], told["score"]], dtype=torch.float32, device=device)
            assert beside_aim.shape == (2, OUTPUT_BUCKETS) and getattr(teacher, "score_w", None) is not None, "--side-aim needs a labeller and 2 x 8 numbers"
            print(f"positions beside the game are taught by {args.side_aim}: net {told['net']}, score {told['score']}")
        # How well the teacher itself does on this run's held-out positions:
        # the loss the network being trained would have if it matched it.
        with torch.no_grad():
            total = 0.0
            for i in range(0, n_val, SLICE):
                chunk = val[i: i + SLICE]
                us, them, bucket, score, result, trusted = unpack(chunk)
                weight = args.wdl * trusted
                target = (1 - weight) * torch.sigmoid(score / args.sigmoid_scale) + weight * result
                p = torch.sigmoid(teacher_eval(chunk, (us, them, bucket), score) / args.sigmoid_scale)
                total += ((p - target) ** 2).sum().item()
        print(f"teacher {args.teacher}: hidden {teacher.hidden}, {teacher.n_buckets} king bucket(s), "
              f"weight {args.teacher_weight}; output x {teacher_c:.3f} matches the scores best; "
              f"held-out loss {total / max(n_val, 1):.6f}")

    if args.inside:
        # So that each bucket's parts have a mean of 0 and a variance of 1 in
        # all: what the aside costs is then the share of them it cannot tell.
        with torch.no_grad():
            parts, buckets = [], []
            for i in range(0, min(n_val, 64 * SLICE), SLICE):
                chunk = val[i: i + SLICE]
                us, them, bucket, score = unpack(chunk)[:4]
                kept = []
                teacher_eval(chunk, (us, them, bucket), score, kept)
                parts.append(torch.cat([t["parts"] for t in kept], 1))
                buckets.append(bucket)
            parts, buckets = torch.cat(parts), torch.cat(buckets)
            inside_size = torch.ones(OUTPUT_BUCKETS, device=device)
            inside_mean = torch.zeros(OUTPUT_BUCKETS, asides.parts, device=device)
            for b in range(OUTPUT_BUCKETS):
                if int((buckets == b).sum()) > 1:
                    inside_mean[b] = parts[buckets == b].mean(0)
                    inside_size[b] = parts[buckets == b].var(0).sum().clamp(min=1e-12) ** -0.5
            del parts, buckets
        print(f"--inside {args.inside:g} until step {aside_end:,}: the labeller's answer in {asides.parts} parts, multiplied by "
              + " ".join(f"{x:.2f}" for x in inside_size.tolist()))

    @torch.no_grad()
    def validate():
        total = torch.zeros((), dtype=torch.float64, device=device)
        for i in range(0, n_val, SLICE):
            chunk = val[i: i + SLICE]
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
    # minutes the first time and seconds once PyTorch has it cached. With
    # --eager, the bucket split of several king buckets depends on the data,
    # which is why --eager steps are neither compiled nor recorded.
    # Triton's present default, set so that it does not warn of a change.
    os.environ.setdefault("TRITON_DEFAULT_FP_FUSION", "1")
    step_loss = torch.compile(loss_on) if capture else loss_on
    graph, graph_loss = None, None
    side = torch.cuda.Stream() if capture else None

    def train_step():
        loss = step_loss(batch, args.loss_power, teacher is not None, True, wdl)
        told = None
        if asides:
            loss, told = loss
        opt.zero_grad(set_to_none=True)
        loss.backward()
        opt.step()
        net.clip(threat_rows=False) if isinstance(opt, ClippedAdamW) else net.clip()
        # Without its graph, which would otherwise live on into the next step.
        return loss.detach() if told is None else told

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

    def grow_state():
        """The live tensors of the SparseNet by name, as grow.py takes them."""
        return {**dict(net.named_parameters()), "factor": net.factor}

    def dead_count():
        """Dead pairs, and all pairs: a read, which changes no weight."""
        dead, deep = grow.dead_pairs(grow_state()), grow.dead_neurons(grow_state())
        return int(dead.sum()), len(dead), int(deep.sum()), len(deep)

    @torch.no_grad()
    def revive(s):
        """Fills the dead pairs before step s, in place on the live tensors, for the recorded step to read."""
        # The steps queued ahead (pace, the side stream) finish first.
        torch.cuda.synchronize()
        state = grow_state()
        # Seeded from the step, so that a resumed run splits the same pairs.
        pairs = grow.fill_dead(state, torch.Generator().manual_seed(args.seed * 1_000_003 + s))
        h = args.hidden // 2
        # The moments of the new columns: no momentum, and the source's
        # second moment so that their first steps are of its size; the
        # source's momentum goes too, as its function is now shared. Before
        # the first optimizer step there are none.
        for _, t in grow.split_columns(state):
            moments = opt.state.get(t)
            if not moments:
                continue
            m1, m2, width = moments["exp_avg"], moments["exp_avg_sq"], t.shape[-1]
            for slot, source in pairs:
                for a, b in ((slot, source), (slot + h, source + h)):
                    # Threat rows reach the first K hidden numbers only.
                    if a < width:
                        m1[..., a] = 0
                        m2[..., a] = m2[..., b]
                    if b < width:
                        m1[..., b] = 0
        if asides:
            asides.split(pairs, h, opt.state)
        neurons = grow.fill_dead_neurons(state, torch.Generator().manual_seed(args.seed * 1_000_003 + s))
        for t in (state["l2_w"], state["l2_b"], state["l3_w"]):
            moments = opt.state.get(t)
            if not moments:
                continue
            # One row (or number) per second-layer neuron of every bucket.
            m1, m2 = (moments[k].view(len(state["l2_b"]), -1) for k in ("exp_avg", "exp_avg_sq"))
            for a, b in neurons:
                m1[a], m1[b] = 0, 0
                m2[a] = m2[b]
        net.clip()
        print(f"step {s:,}: {len(pairs)} dead pairs of {h} and {len(neurons)} second-layer neurons filled", flush=True)

    start, step, sampled = time.time(), 0, 0
    running = torch.zeros((), dtype=torch.float64, device=device)
    if resumed:
        step, sampled = resumed["step"], resumed["sampled"]
        running.fill_(resumed["running"])
        print(f"resuming {args.resume} at step {step:,}")
    first = timed = step
    aside_sum, aside_steps = 0.0, 0  # since the last line printed (a resumed run starts them again)
    every = args.checkpoint_minutes * 60
    saved_at = time.time()

    def checkpoint():
        # The network is the plain module (only the loss function is
        # compiled), so its state_dict has the usual names.
        save_checkpoint(checkpoint_path, {
            "format": CHECKPOINT, "args": vars(args), "data": data_fingerprint(args.data),
            "step": step, "net": net.state_dict(), "opt": opt.state_dict(),
            "cpu_rng": torch.get_rng_state(), "position": dict(position),
            "running": running.item(), "sampled": sampled, **({"asides": asides.state_dict()} if asides else {})})

    # Steps are queued at most this many ahead of the card. Waiting on an
    # event that blocks lets the thread sleep, instead of spinning in the
    # driver once its queue is full, and so leaves the core to the Loader.
    pace = [torch.cuda.Event(blocking=True) for _ in range(3)]
    per_epoch = n // args.batch
    if loader:
        print(f"more than --chunk {args.chunk:,}: read from disk in {len(loader.pieces)} pieces, "
              f"{Loader.MIX} at a time")
    print(f"{steps:,} steps of {args.batch:,} ({per_epoch:,} per pass), {args.arch} hidden {args.hidden}, "
          f"{args.king_buckets} king bucket(s){' with a shared part' if net.shared else ''}, result weight {args.wdl}"
          + (f" -> {args.wdl_end} from step {int(args.wdl_from * steps):,}" if wdl is not None else "")
          + (f", dead pairs filled before step(s) {', '.join(f'{s:,}' for s in sorted(revive_at))}" if revive_at else ""))
    for data, idx in batches(*(resumed["position"]["rng"], resumed["position"]["done"]) if resumed else ()):
        if step >= steps:
            break
        # Before step `step` is trained, so that a checkpoint written at that
        # step (after the step before it) is from before the revival, and
        # a run resumed there revives once, as the interrupted one did.
        if step in revive_at:
            revive(step)
        pace[step % len(pace)].synchronize()
        torch.index_select(data, 0, idx, out=batch)
        set_lr(step)
        if wdl is not None:
            wdl.fill_(wdl_at(step))
        if isinstance(net, SparseNet) and args.qat and step >= (1 - args.qat) * steps:
            net.qat.fill_(1.0)
        if asides and step in (first, aside_end):
            aside_on.fill_(float(step < aside_end))
        loss = step_on_card(step - first)
        if asides:
            loss, told = loss[0], loss[1:]
            if step % 50 == 0:
                aside_sum, aside_steps = aside_sum + told.double(), aside_steps + 1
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
            # A pass over the held-out positions costs about a third of a step per
            # position: with tens of millions of them (billions of records),
            # measuring every 2,000 steps took a third of the run. Then it is
            # measured every 20,000 steps; reading the loss changes no weight.
            held = f"{validate():.6f}" if n_val <= 16_000_000 or step % 20000 == 0 or step == steps else "-"
            print(f"step {step:>7,}/{steps:,}  train {running.item() / max(sampled, 1):.6f}  held-out {held}  "
                  f"lr {args.lr * lr_factor(step):.2e}"
                  + (f"  result weight {wdl_at(step):.3f}" if wdl is not None else "")
                  + (f"  not told {' '.join(f'{x / aside_steps:.3f}' for x in aside_sum.tolist())}" if asides and aside_steps else "")
                  + f"  {rate / 1e6:.2f}M positions/s"
                  + ("  dead {}/{} {}/{}".format(*dead_count()) if isinstance(net, SparseNet) else ""), flush=True)
            running.zero_()
            aside_sum, aside_steps = 0.0, 0
            sampled = 0
        if every and (step == steps or time.time() - saved_at >= every):
            checkpoint()
            saved_at = time.time()

    if isinstance(net, SparseNet):
        print("dead pairs at the end: {}/{}, second-layer neurons {}/{}".format(*dead_count()))

    # Measured before any rescaling of the output: the loss of this run, and
    # two measures that mean the same whatever the settings of the run, squared
    # error against the search score alone and against the result alone.
    final_loss = validate()
    with torch.no_grad():
        against_score = against_result = against_teacher = 0.0
        for i in range(0, n_val, SLICE):
            chunk = val[i: i + SLICE]
            us, them, bucket, score, result, _ = unpack(chunk)
            p = torch.sigmoid(predict(net, us, them, bucket, score))
            against_score += ((p - torch.sigmoid(score / SCALE)) ** 2).sum().item()
            against_result += ((p - result) ** 2).sum().item()
            if teacher is not None:
                against_teacher += ((p - torch.sigmoid(teacher_eval(chunk, (us, them, bucket), score) / SCALE)) ** 2).sum().item()

    if args.score_input:
        # A labeller is judged by how well it tells the result, against what
        # the score says by itself at the scale that suits it best. It is not
        # exported: only its weights are kept, for --teacher.
        with torch.no_grad():
            scores, results = [], []
            for i in range(0, n_val, SLICE):
                _, _, _, score, result, _ = unpack(val[i: i + SLICE])
                scores.append(score.cpu().numpy())
                results.append(result.cpu().numpy())
        scores, results = np.concatenate(scores), np.concatenate(results)
        k0 = fit_scale(scores, results)
        alone = float(np.mean((1 / (1 + np.exp(-scores.astype(np.float64) / k0)) - results) ** 2))
        out = Path(args.out).with_suffix(".pt")
        torch.save(net.state_dict(), out)
        print(f"wrote {out} (a labeller: not exported), held-out loss {final_loss:.6f}")
        print(f"held-out error against the result {against_result / max(n_val, 1):.6f}; "
              f"the score alone at its best scale (k = {k0:.0f}) {alone:.6f}; "
              f"score weights {' '.join(f'{w:.2f}' for w in net.score_w.tolist())}")
        checkpoint_path.unlink(missing_ok=True)
        return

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
        for i in range(0, reference.shape[0], SLICE):
            us, them, bucket, _, result, trusted = unpack(reference[i: i + SLICE])
            evals.append((net(us, them, bucket) * SCALE)[trusted > 0].cpu().numpy())
            results.append(result[trusted > 0].cpu().numpy())
    own_k = fit_scale(np.concatenate(evals), np.concatenate(results)) if evals else SCALE
    factor = args.output_scale * (args.pin_scale / own_k if args.pin_scale else 1.0)
    print(f"on {where} the network's evaluation predicts results best at k = {own_k:.0f}"
          + (f"; output multiplied by {factor:.3f}" if factor != 1.0 else ""))
    if factor != 1.0:
        net.scale_output(factor)
    if isinstance(net, SparseNet) and n_val:
        before, after = net.permute_for_sparsity(val[:65536], unpack)
        print(f"hidden numbers reordered for the engine's sparse first layer: blocks not zero {before:.3f} -> {after:.3f}")
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    torch.save(net.state_dict(), out.with_suffix(".pt"))
    quantised = net.quantised()
    if args.output_rounding == "fit" and isinstance(net, SparseNet):
        print("--output-rounding fit is only for --arch single: rounded to nearest")
    elif args.output_rounding == "fit":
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
          f"(output scale {quantised['scale'] if isinstance(net, SparseNet) else quantised[4]})")
    if Path(args.engine).exists():
        verify_against_engine(net, quantised, out, records[:200], args.engine)
    else:
        print(f"{args.engine} not found: export not checked against the engine")
    # The network is written and checked: the run is no longer one to resume.
    checkpoint_path.unlink(missing_ok=True)


if __name__ == "__main__":
    main()
