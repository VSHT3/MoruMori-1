"""Reviving dead products of a --arch sparse network, and widening it.

A SparseNet of width W multiplies hidden number j by its partner j + W/2,
both clamped to 0..1. When both partners' inputs go quiet the pair gets no
gradient, weight decay shrinks its weights towards zero and it never comes
back. Here such a pair is filled again by splitting a living one in two:
the copy takes the source's input weights with a small nudge in one
direction and the source the same nudge in the other, and the readers in
the first layer after the products are shared between them, so the network
computes nearly the same function and training can pull the two apart.

Everything works on a dict of tensors named as in SparseNet.state_dict(),
in place (the tensors may be live parameters on a GPU), with plain torch.

    python train/grow.py IN.pt OUT.pt [--hidden W] [--seed 1] [--noise 0.1] [--unpin]
    python train/grow.py --count FILE.pt...
    python train/grow.py --selftest
"""
import argparse
import sys

import torch

# Below 0.5/255 a first-layer weight rounds to zero in the engine, so a
# pair whose weights are all smaller is as good as dead there.
DEAD = 1e-4

# Tensors whose last dimension is indexed by hidden number.
COLUMNS = ("ft_w", "ft_shared", "ft_b", "th_w", "l1_w")
# Of those, the ones with a padding row that no input uses: ft_w's is its last
# row, th_w's the one after the threat rows, which pawn-pair rows may follow
# (train.py --pawn-pairs).
PADDED = ("ft_w", "th_w")
THREATS = 59_808


def split_columns(state):
    """The entries of `state` whose last dimension is indexed by hidden number.

    th_w is K wide and its column j is hidden number j (j < K)."""
    return [(name, state[name]) for name in COLUMNS if state.get(name) is not None]


def rows(state, name):
    """The tensor without its padding row, as a view (th_w with pawn-pair rows: with it, all zeros)."""
    t = state[name]
    if name == "th_w" and len(t) > THREATS + 1:
        return t
    return t[:-1] if name in PADDED else t


def threat_width(state):
    th = state.get("th_w")
    return th.shape[1] if th is not None else 0


def cut(state):
    """Pairs below this have threat rows on the same halves as each other, and
    those from it on too (as in SparseNet.permute_for_sparsity), so a pair
    is only ever split into one of its own group."""
    return threat_width(state) % (state["ft_b"].shape[0] // 2)


@torch.no_grad()
def biggest(state):
    """Per hidden number, the largest |weight| that feeds it."""
    q = rows(state, "ft_w").abs().amax(0).float()
    if state.get("ft_shared") is not None:
        q = torch.maximum(q, state["ft_shared"].abs().amax(0).float())
    k = threat_width(state)
    if k:
        q[:k] = torch.maximum(q[:k], rows(state, "th_w").abs().amax(0).float())
    return torch.maximum(q, state["ft_b"].abs().float())


@torch.no_grad()
def dead_pairs(state):
    """bool [W/2]: pair j is dead when neither j nor j + W/2 has a weight of DEAD or more."""
    q = biggest(state)
    h = len(q) // 2
    return (q[:h] < DEAD) & (q[h:] < DEAD)


@torch.no_grad()
def importance(state, dead):
    """How much each pair matters: the size of what feeds its two numbers times what reads it.

    Dead pairs get -1."""
    ft_w = rows(state, "ft_w")
    w = ft_w.shape[1]
    h = w // 2
    full = ft_w.float().view(-1, 768, w)
    if state.get("ft_shared") is not None:
        full = full + state["ft_shared"].float()
    size = full.pow(2).mean((0, 1)).sqrt()
    k = threat_width(state)
    if k:
        size[:k] += rows(state, "th_w").float().pow(2).mean(0).sqrt()
    l1 = state["l1_w"].float()
    imp = size[:h] * size[h:] * (l1[:, :h].norm(dim=0) + l1[:, h:].norm(dim=0))
    imp[dead.to(imp.device)] = -1
    return imp.cpu()


def randn(shape, generator, like):
    # Drawn on the CPU, so that the same seed gives the same network on any device.
    return torch.randn(shape, generator=generator).to(like.device)


def rand(shape, generator, like):
    return torch.rand(shape, generator=generator).to(like.device)


@torch.no_grad()
def split(state, slots, sources, generator, noise, share=True):
    """Splits each pair sources[i] into itself and slots[i] (all distinct), for both halves.

    share=False: the slot takes no part of the source's readers. For a
    source from the other group, whose threat rows the slot cannot copy:
    the function stays the same, and the slot's product, not zero, still
    gets a gradient for readers of its own."""
    h = state["ft_b"].shape[0] // 2
    k = threat_width(state)
    nudged = "ft_shared" if state.get("ft_shared") is not None else "ft_w"
    copied = ["ft_b"] + (["ft_w"] if nudged == "ft_shared" else [])
    for off in (0, h):
        d = torch.tensor(slots) + off
        s = torch.tensor(sources) + off
        # Opposite nudges: the pair's two copies add up to the source's
        # weights, and their products to nearly the source's product.
        for name in (nudged, "th_w"):
            if state.get(name) is None:
                continue
            dn, sn = d, s
            if name == "th_w":
                # Only where both reach the threat rows; a slot without threat
                # columns (or a source without them) simply has none.
                reach = (s < k) & (d < k)
                assert not share or torch.equal(s < k, d < k), "a slot and its source differ in reaching the threat rows"
                dn, sn = d[reach], s[reach]
                if not len(sn):
                    continue
            t = rows(state, name)
            dn, sn = dn.to(t.device), sn.to(t.device)
            x = t[:, sn].float()
            e = randn(x.shape, generator, x) * x.std(0) * noise * (x != 0)
            t[:, dn] = (x - e).to(t.dtype)
            t[:, sn] = (x + e).to(t.dtype)
        for name in copied:
            t = rows(state, name)
            t[..., d.to(t.device)] = t[..., s.to(t.device)]
        # Readers shared unevenly, so that the two copies do not stay twins.
        t = state["l1_w"]
        dn, sn = d.to(t.device), s.to(t.device)
        x = t[:, sn].float()
        u = 0.3 + 0.4 * rand(x.shape, generator, x) if share else torch.zeros_like(x)
        t[:, dn] = (x * u).to(t.dtype)
        t[:, sn] = (x * (1 - u)).to(t.dtype)


@torch.no_grad()
def fill_dead(state, generator, noise=0.1):
    """Fills every dead pair by splitting a living one of its group; returns (slot, source) pairs in order.

    The most important living pairs are split first, each once before any
    twice; a source used again splits what it has become. A group with no
    living pair at all (the new pairs of a widened network whose threat
    rows were exactly half its width) takes sources from the other group,
    with split(share=False). Only a network with no living pair keeps its
    dead ones."""
    h = state["ft_b"].shape[0] // 2
    dead = dead_pairs(state).cpu()
    imp = importance(state, dead)
    c = cut(state)
    groups = ((0, c), (c, h))
    living = [[j for j in (lo + imp[lo:hi].argsort(descending=True)).tolist() if not dead[j]] for lo, hi in groups]
    done = []
    for i, (lo, hi) in enumerate(groups):
        slots = [j for j in range(lo, hi) if dead[j]]
        sources, share = living[i], True
        if not sources:
            sources, share = living[1 - i], False
        if not slots or not sources:
            continue
        for r in range(0, len(slots), len(sources)):
            d = slots[r: r + len(sources)]
            s = sources[: len(d)]
            split(state, d, s, generator, noise, share)
            done += zip(d, s)
    return done


@torch.no_grad()
def dead_neurons(state):
    """bool [buckets * 32]: second-layer neurons with no weight of DEAD or more.

    They are clamped at 0 from below, so they die the way pairs do."""
    return torch.maximum(state["l2_w"].abs().amax(1), state["l2_b"].abs()) < DEAD


@torch.no_grad()
def fill_dead_neurons(state, generator, noise=0.1):
    """Fills dead second-layer neurons by splitting living ones of the same output bucket.

    In place; returns (slot, source) rows of l2_w in order."""
    w, b, out = state["l2_w"], state["l2_b"], state["l3_w"]
    buckets, n = out.shape
    dead = dead_neurons(state).cpu()
    imp = w.float().norm(dim=1).cpu() * sum(t.float().abs().reshape(-1).cpu() for t in (out, state.get("l3_sq")) if t is not None)
    # Both readers of a neuron, where the last layer has squares too (train.py --squares).
    readers, done = [t.view(-1) for t in (out, state.get("l3_sq")) if t is not None], []
    for k in range(buckets):
        ids = range(k * n, k * n + n)
        slots, living = [i for i in ids if dead[i]], sorted((i for i in ids if not dead[i]), key=lambda i: -imp[i])
        if not living:
            continue
        for q, d in enumerate(slots):
            s = living[q % len(living)]
            x = w[s].float().clone()
            e = randn(x.shape, generator, x) * x.std() * noise * (x != 0)
            w[d], w[s] = (x - e).to(w.dtype), (x + e).to(w.dtype)
            b[d] = b[s]
            u = 0.3 + 0.4 * torch.rand((), generator=generator).item()
            for flat in readers:
                y = flat[s].item()
                flat[d], flat[s] = y * u, y * (1 - u)
            done.append((d, s))
    return done


@torch.no_grad()
def widen(state, hidden, generator, noise=0.1):
    """A new state of width `hidden`: the old pairs as they were, the new ones split from them.

    Old hidden number j < W/2 becomes j, j + W/2 becomes j + hidden/2. The
    threat rows keep reaching hidden numbers 0..K-1, which they can only do
    unchanged when all of those are in the first half (K <= W/2)."""
    w = state["ft_b"].shape[0]
    assert hidden % 64 == 0 and hidden > w, f"--hidden must be a multiple of 64 larger than {w}"
    ho, hn = w // 2, hidden // 2
    k = threat_width(state)
    assert k <= ho, (f"threat rows {k} wide reach both halves of a {w} wide network; widening would "
                     f"move hidden numbers {ho}..{k - 1} away from them (needs K <= {ho})")
    columns = dict(split_columns(state))
    old = torch.cat((torch.arange(ho), torch.arange(ho) + hn))
    new = {}
    for name, t in state.items():
        if name in columns and name != "th_w":
            n = t.new_zeros(*t.shape[:-1], hidden)
            n[..., old.to(t.device)] = t
            new[name] = n
        else:
            new[name] = t.clone()
    # The new pairs are zero everywhere, dead, and fill_dead fills them with the rest.
    fill_dead(new, generator, noise)
    return new


def load(path):
    saved = torch.load(path, map_location="cpu")
    if isinstance(saved, dict) and "net" in saved and "ft_w" not in saved:
        return saved["net"], True
    return saved, False


def selftest():
    g = torch.Generator().manual_seed(0)
    torch.manual_seed(0)
    buckets, w, n1, features = 2, 128, 16, 40

    def make(k):
        s = dict(ft_w=torch.randn(buckets * 768 + 1, w) * 0.02,
                 ft_shared=torch.randn(768, w) * 0.05,
                 ft_b=0.5 + 0.1 * torch.randn(w),
                 l1_w=torch.randn(8 * n1, w) * 0.1, l1_b=torch.randn(8 * n1) * 0.1,
                 l2_w=torch.randn(8 * 32, 2 * n1), l2_b=torch.zeros(8 * 32),
                 l3_w=torch.randn(8, 32), l3_b=torch.zeros(8), factor=torch.tensor(300.0))
        if k:
            s["th_w"] = torch.randn(features + 1, k) * 0.05
        h = w // 2
        dead = torch.randperm(h)[:10]
        for name, t in split_columns(s):
            for off in (0, h):
                cols = (dead + off)[dead + off < t.shape[-1]]
                t[..., cols] = 0
        return s, dead

    # Positions: per side a king bucket, 30 piece rows and 5 threat rows.
    n = 64
    sides = [(torch.randint(buckets, (n,)), torch.randint(768, (n, 30)), torch.randint(features, (n, 5)))
             for _ in range(2)]

    def forward(s):
        w = s["ft_b"].shape[0]
        h = w // 2
        ft = s["ft_w"][:-1].view(buckets, 768, w) + s["ft_shared"]
        x = []
        for bucket, pieces, threats in sides:
            a = ft[bucket[:, None], pieces].sum(1) + s["ft_b"]
            if s.get("th_w") is not None:
                t = s["th_w"][threats].sum(1)
                a = torch.cat((a[:, : t.shape[1]] + t, a[:, t.shape[1]:]), 1)
            a = a.clamp(0, 1)
            x.append(a[:, :h] * a[:, h:])
        return torch.cat(x, 1) @ s["l1_w"].t() + s["l1_b"]

    for k in (32, 64, 0):
        s, dead = make(k)
        assert int(dead_pairs(s).sum()) == 10
        pads = {name: s[name][-1].clone() for name in PADDED if name in s}
        before = forward(s)
        c = cut(s)
        done = fill_dead(s, g, noise=0)
        assert sorted(d for d, _ in done) == sorted(dead.tolist())
        assert all((d < c) == (src < c) for d, src in done), "a pair was split across groups"
        assert not dead_pairs(s).any()
        assert all(torch.equal(s[name][-1], p) for name, p in pads.items()), "a padding row changed"
        diff = (forward(s) - before).abs().max().item()
        assert diff < 1e-5, f"K={k}: fill_dead changed the output by {diff}"

        wide = widen(s, 192, g, noise=0)
        assert not dead_pairs(wide).any()
        # Old columns keep their padding where they moved to, new ones have zero.
        p, q = wide["ft_w"][-1], s["ft_w"][-1]
        assert torch.equal(p[:64], q[:64]) and torch.equal(p[96:160], q[64:]), "ft_w padding row changed"
        assert not p[64:96].any() and not p[160:].any(), "new ft_w columns have padding"
        if k:
            assert torch.equal(wide["th_w"][-1], s["th_w"][-1]), "th_w padding row changed"
        diff = (forward(wide) - before).abs().max().item()
        assert diff < 1e-5, f"K={k}: widen changed the output by {diff}"

        s, _ = make(k)
        fill_dead(s, g, noise=0.1)
        assert not dead_pairs(s).any()
        wide = widen(s, 256, g, noise=0.1)
        assert not dead_pairs(wide).any()
        print(f"K={k}: ok")
    print("selftest passed")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("files", nargs="*")
    ap.add_argument("--hidden", type=int, help="widen to this width (a larger multiple of 64)")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--noise", type=float, default=0.1)
    ap.add_argument("--unpin", action="store_true", help="set the output factor (--pin-scale) to 1")
    ap.add_argument("--count", action="store_true", help="print the dead pairs of each file")
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args()
    if args.selftest:
        return selftest()
    if args.count:
        for path in args.files:
            s, _ = load(path)
            print(f"{path}: {int(dead_pairs(s).sum())} dead pairs of {s['ft_b'].shape[0] // 2}, "
                  f"{int(dead_neurons(s).sum())} second-layer neurons of {len(s['l2_b'])}")
        return
    if len(args.files) != 2:
        ap.error("expected IN.pt OUT.pt")
    raw, checkpoint = load(args.files[0])
    if checkpoint:
        sys.exit(f"{args.files[0]} is a training checkpoint; give a .pt of weights")
    s = {k: v.float().clone() if v.is_floating_point() else v.clone() for k, v in raw.items()}
    g = torch.Generator().manual_seed(args.seed)
    before = int(dead_pairs(s).sum())
    filled = len(fill_dead(s, g, args.noise))
    neurons = len(fill_dead_neurons(s, g, args.noise))
    if args.hidden:
        added = args.hidden // 2 - s["ft_b"].shape[0] // 2
        s = widen(s, args.hidden, g, args.noise)
        filled += added
    if args.unpin:
        s["factor"] = torch.ones_like(s["factor"])
    after = int(dead_pairs(s).sum())
    torch.save({k: v.to(raw[k].dtype) for k, v in s.items()}, args.files[1])
    print(f"width {s['ft_b'].shape[0]}, dead before {before}, filled {filled}, dead after {after}; "
          f"second-layer neurons filled {neurons}")


if __name__ == "__main__":
    main()
