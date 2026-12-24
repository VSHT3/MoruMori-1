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
from triton.language.extra import libdevice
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


# Threat rows (train.py --threats): a side has 10-20 threats on average in
# `width` (96) slots, its real indices first and the padding after them
# (threats.Finder packs them so). add_rows adds them to both sides' piece
# accumulators in one call: it stops at a row's first pad instead of going
# through every slot, writes no separate sum to be added afterwards, and its
# gradient is one table for both sides instead of two added together. Each
# result is a + (the rows' sum, in slot order), as a + gather_sum(...).
# The table may be narrower than the accumulators (train.py --threat-hidden K):
# its rows add to their first K columns, the rest pass through unchanged.


@triton.jit
def _count(IDX, r, pad, M: tl.constexpr, BM: tl.constexpr):
    m = tl.arange(0, BM)
    row = tl.load(IDX + r * M + m, mask=m < M, other=pad)
    return tl.sum((row != pad).to(tl.int32), 0)


@triton.jit
def _add_rows(A, B, W, IA, IB, OA, OB, na, pad, H: tl.constexpr, K: tl.constexpr, M: tl.constexpr,
              BM: tl.constexpr, BH: tl.constexpr):
    r = tl.program_id(0).to(tl.int64)
    first = tl.program_id(1) * BH
    h = first + tl.arange(0, BH)
    if r < na:
        x, idx, out = A, IA, OA
    else:
        r -= na
        x, idx, out = B, IB, OB
    acc = tl.zeros((BH,), dtype=tl.float32)
    if first < K:
        for j in range(_count(idx, r, pad, M, BM)):
            i = tl.load(idx + r * M + j)
            acc += tl.load(W + i.to(tl.int64) * K + h, mask=h < K, other=0.0)
    tl.store(out + r * H + h, tl.load(x + r * H + h) + acc)


@triton.jit
def _add_rows_grad(GA, GB, IA, IB, DW, na, pad, H: tl.constexpr, K: tl.constexpr, M: tl.constexpr,
                   BM: tl.constexpr, BH: tl.constexpr):
    r = tl.program_id(0).to(tl.int64)
    h = tl.program_id(1) * BH + tl.arange(0, BH)
    if r < na:
        g, idx = GA, IA
    else:
        r -= na
        g, idx = GB, IB
    gr = tl.load(g + r * H + h, mask=h < K, other=0.0)
    for j in range(_count(idx, r, pad, M, BM)):
        i = tl.load(idx + r * M + j)
        tl.atomic_add(DW + i.to(tl.int64) * K + h, gr, mask=h < K, sem="relaxed")


@triton_op("morumori::add_rows", mutates_args=())
def add_rows(a: torch.Tensor, b: torch.Tensor, table: torch.Tensor, ia: torch.Tensor, ib: torch.Tensor,
             pad: int) -> tuple[torch.Tensor, torch.Tensor]:
    """(a + the rows ia picks, b + the rows ib picks); index `pad` ends a row's list."""
    (na, m), nb = ia.shape, ib.shape[0]
    hidden, k = a.shape[1], table.shape[1]
    oa, ob = torch.empty_like(a), torch.empty_like(b)
    if na + nb:
        wrap_triton(_add_rows)[(na + nb, hidden // BH)](a, b, table, ia, ib, oa, ob, na, pad, hidden, k, m,
                                                       triton.next_power_of_2(m), BH)
    return oa, ob


@triton_op("morumori::add_rows_grad", mutates_args=())
def add_rows_grad(ga: torch.Tensor, gb: torch.Tensor, ia: torch.Tensor, ib: torch.Tensor, rows: int, width: int,
                  pad: int) -> torch.Tensor:
    (na, m), nb = ia.shape, ib.shape[0]
    hidden = ga.shape[1]
    dw = torch.zeros(rows, width, device=ga.device, dtype=ga.dtype)
    if na + nb:
        # Programs past the table's width would add nothing.
        wrap_triton(_add_rows_grad)[(na + nb, triton.cdiv(width, BH))](ga, gb, ia, ib, dw, na, pad, hidden, width, m,
                                                                      triton.next_power_of_2(m), BH)
    return dw


def _add_rows_setup(ctx, inputs, output):
    _, _, table, ia, ib, pad = inputs
    ctx.save_for_backward(ia, ib)
    ctx.rows, ctx.width, ctx.pad = table.shape[0], table.shape[1], pad


def _add_rows_backward(ctx, ga, gb):
    ia, ib = ctx.saved_tensors
    return ga, gb, add_rows_grad(ga.contiguous(), gb.contiguous(), ia, ib, ctx.rows, ctx.width, ctx.pad), None, None, None


add_rows.register_autograd(_add_rows_backward, setup_context=_add_rows_setup)


# The threat table (46M weights at 768 wide) made torch's fused AdamW and the
# clip after it a fifth of a --threats step. The kernel below is the same
# update, written as torch's fused kernel (torch 2.9, fused_adam_utils.cuh)
# computes it: in double where it computes in double, with the multiply-adds
# nvcc fuses fused the same way (another order differed in 0.4% of the first
# moments after one step), and the per-step numbers computed once instead of
# per thread. It gives the same bits as torch's (30 steps, every parameter
# and moment) and folds in the clip to [-clip, clip] train.py applies after
# every step: 3.9 ms against 5.2 on an A10, bound by its double arithmetic.


@triton.jit
def _adamw_scalars(STEP, LR, CONSTS, OUT):
    """The per-step numbers of the update, once: 1 - beta1^step, sqrt(1 - beta2^step), lr / the first."""
    beta1, beta2 = tl.load(CONSTS), tl.load(CONSTS + 1)
    step = tl.load(STEP).to(tl.float64)
    bc1 = (1 - libdevice.pow(beta1, step)).to(tl.float32)
    bc2_sqrt = libdevice.sqrt_rn(1 - libdevice.pow(beta2, step)).to(tl.float32)
    lr = tl.load(LR).to(tl.float64)
    tl.store(OUT, libdevice.div_rn(lr, bc1.to(tl.float64)).to(tl.float32))
    tl.store(OUT + 1, bc2_sqrt)


@triton.jit
def _adamw_clip(P, G, M1, M2, LR, SCALARS, CONSTS, clip, numel, BLOCK: tl.constexpr):
    off = tl.program_id(0).to(tl.int64) * BLOCK + tl.arange(0, BLOCK)
    mask = off < numel
    beta1, beta2 = tl.load(CONSTS), tl.load(CONSTS + 1)
    eps, wd = tl.load(CONSTS + 2), tl.load(CONSTS + 3)
    lr = tl.load(LR).to(tl.float64)
    step_size, bc2_sqrt = tl.load(SCALARS), tl.load(SCALARS + 1)
    p = tl.load(P + off, mask=mask)
    g = tl.load(G + off, mask=mask).to(tl.float64)
    m1 = tl.load(M1 + off, mask=mask).to(tl.float64)
    m2 = tl.load(M2 + off, mask=mask).to(tl.float64)
    # The products and sums as nvcc contracts torch's lines into fused multiply-adds.
    p = libdevice.fma(-(lr * wd), p.to(tl.float64), p.to(tl.float64)).to(tl.float32)
    m1 = libdevice.fma(beta1, m1, (1 - beta1) * g).to(tl.float32)
    m2 = libdevice.fma(beta2, m2, (1 - beta2) * g * g).to(tl.float32)
    denom = (tl.div_rn(tl.sqrt_rn(m2), bc2_sqrt).to(tl.float64) + eps).to(tl.float32)
    p = p - tl.div_rn(step_size * m1, denom)
    p = tl.minimum(tl.maximum(p, -clip), clip)
    tl.store(P + off, p, mask=mask)
    tl.store(M1 + off, m1, mask=mask)
    tl.store(M2 + off, m2, mask=mask)


class ClippedAdamW(torch.optim.AdamW):
    """torch's AdamW (fused, capturable) and, for the one parameter `big`, the
    same update by `_adamw_clip`, which also clamps it to [-clip, clip].

    Its state is AdamW's (step, exp_avg, exp_avg_sq per parameter), with `big`
    in a second group of its own; a state written by a plain AdamW over the
    same parameters (one group, in their own order) is loaded as well.
    """

    def __init__(self, params, big, clip, own=None, **kw):
        """own: {parameter: {"lr": tensor, "weight_decay": x}} for those that differ from the rest (either key may be missing)."""
        params, own = list(params), own or {}
        self.big_at = next(i for i, p in enumerate(params) if p is big)
        groups = [{"params": [p for p in params if p is not big and p not in own]}]
        groups += [{"params": [p], **own[p]} for p in params if p is not big and p in own]
        super().__init__(groups + [{"params": [big], **own.get(big, {})}], **kw)
        assert self.defaults["fused"] and self.defaults["capturable"] and torch.is_tensor(self.defaults["lr"])
        self.clip = clip
        self._consts()

    def _consts(self):
        group = self.param_groups[-1]
        self.consts = torch.tensor([*group["betas"], group["eps"], group["weight_decay"]],
                                   dtype=torch.float64, device=group["params"][0].device)
        self.scalars = torch.zeros(2, dtype=torch.float32, device=group["params"][0].device)

    def load_state_dict(self, state):
        if len(state["param_groups"]) == 1 and len(self.param_groups) == 2:
            (group,) = state["param_groups"]
            ids, k = group["params"], self.big_at
            where = {i: (len(ids) - 1 if q == k else q - (q > k)) for q, i in enumerate(ids)}
            state = {"state": {where[i]: v for i, v in state["state"].items()},
                     "param_groups": [{**group, "params": list(range(len(ids) - 1))},
                                      {**group, "params": [len(ids) - 1]}]}
        super().load_state_dict(state)
        self._consts()

    @torch.no_grad()
    def step(self):
        groups = self.param_groups
        self.param_groups = groups[:-1]
        try:
            super().step()
        finally:
            self.param_groups = groups
        group = groups[-1]
        (p,) = group["params"]
        if p.grad is None:
            return
        state = self.state[p]
        if not state:
            state["step"] = torch.zeros((), dtype=torch.float32, device=p.device)
            state["exp_avg"] = torch.zeros_like(p, memory_format=torch.preserve_format)
            state["exp_avg_sq"] = torch.zeros_like(p, memory_format=torch.preserve_format)
        state["step"] += 1
        _adamw_scalars[(1,)](state["step"], group["lr"], self.consts, self.scalars, num_warps=1)
        numel, block = p.numel(), 1024
        _adamw_clip[(triton.cdiv(numel, block),)](p, p.grad, state["exp_avg"], state["exp_avg_sq"], group["lr"],
                                                  self.scalars, self.consts, self.clip, numel, block,
                                                  enable_fp_fusion=False)
