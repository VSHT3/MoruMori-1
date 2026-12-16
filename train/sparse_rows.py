"""Sums of weight rows picked by index, with their gradient, as two Triton kernels.

A king-bucketed first layer is a table of buckets x 768 rows of which each
position uses at most 32, all in one bucket. As a dense product (positions x
768 inputs of 0/1 times that bucket's rows) the positions must be split by
bucket, which needs the bucket counts on the host every step: the step can be
neither compiled nor recorded as a CUDA graph. Summing the picked rows
directly, and in the gradient adding each position's gradient to its rows
with atomic additions, has fixed shapes and the work of a single bucket.
torch's own embedding_bag does the same sum, but its gradient sorts the
indices and is several times slower here.

Index `pad` marks an empty slot: it is skipped, and its row gets no gradient.
The hidden width must be a multiple of BH.
"""

import torch
import triton
import triton.language as tl
from torch.library import triton_op, wrap_triton

BH = 256  # hidden numbers per program


@triton.jit
def _gather_sum(W, IDX, OUT, pad, H: tl.constexpr, M: tl.constexpr, BH: tl.constexpr):
    n = tl.program_id(0)
    h = tl.program_id(1) * BH + tl.arange(0, BH)
    acc = tl.zeros((BH,), dtype=tl.float32)
    for j in tl.static_range(M):
        i = tl.load(IDX + n * M + j)
        acc += tl.load(W + i.to(tl.int64) * H + h, mask=i != pad, other=0.0)
    tl.store(OUT + n.to(tl.int64) * H + h, acc)


@triton.jit
def _scatter_add(G, IDX, DW, pad, H: tl.constexpr, M: tl.constexpr, BH: tl.constexpr):
    n = tl.program_id(0)
    h = tl.program_id(1) * BH + tl.arange(0, BH)
    g = tl.load(G + n.to(tl.int64) * H + h)
    for j in tl.static_range(M):
        i = tl.load(IDX + n * M + j)
        tl.atomic_add(DW + i.to(tl.int64) * H + h, g, mask=(h < H) & (i != pad), sem="relaxed")


@triton_op("morumori::gather_sum", mutates_args=())
def gather_sum(table: torch.Tensor, idx: torch.Tensor, pad: int) -> torch.Tensor:
    """Row n of the result: the sum of table[idx[n, j]] over the j with idx[n, j] != pad."""
    n, m = idx.shape
    hidden = table.shape[1]
    out = torch.empty(n, hidden, device=table.device, dtype=table.dtype)
    wrap_triton(_gather_sum)[(n, hidden // BH)](table, idx, out, pad, hidden, m, BH)
    return out


@triton_op("morumori::scatter_add_rows", mutates_args=())
def scatter_add_rows(g: torch.Tensor, idx: torch.Tensor, rows: int, pad: int) -> torch.Tensor:
    n, m = idx.shape
    hidden = g.shape[1]
    dw = torch.zeros(rows, hidden, device=g.device, dtype=g.dtype)
    wrap_triton(_scatter_add)[(n, hidden // BH)](g, idx, dw, pad, hidden, m, BH)
    return dw


def _setup(ctx, inputs, output):
    table, idx, pad = inputs
    ctx.save_for_backward(idx)
    ctx.rows, ctx.pad = table.shape[0], pad


def _backward(ctx, g):
    (idx,) = ctx.saved_tensors
    return scatter_add_rows(g.contiguous(), idx, ctx.rows, ctx.pad), None, None


gather_sum.register_autograd(_backward, setup_context=_setup)
