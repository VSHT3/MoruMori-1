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
import subprocess
import time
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


def fit_scale(score, result):
    """The k for which sigmoid(score / k) best predicts the games' results.

    It measures the units a file's scores are in. Each generation of data is
    labelled by a different evaluation, and their centipawns are not the
    same size: the same advantage was called 140 by the hand-written
    evaluation, 375 by the first network and 215 by the second.
    """
    if len(score) > 2_000_000:
        pick = np.random.default_rng(0).choice(len(score), 2_000_000, replace=False)
        score, result = score[pick], result[pick]
    score, result = score.astype(np.float64), result.astype(np.float64)

    def loss(k):
        return float(np.mean((1 / (1 + np.exp(-score / k)) - result) ** 2))

    grid = np.geomspace(30, 3000, 47)
    best = min(grid, key=loss)
    for step in (1.05, 1.01, 1.002):
        best = min((best / step ** i for i in range(-5, 6)), key=loss)
    return float(best)


def look_ahead(score, ply, own_only, decay, k, terms=24, beside=None):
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
    """
    n = len(score)
    rising = ply[1:] > ply[:-1]
    if beside is not None:
        rising &= beside[1:] == beside[:-1]
    last = np.flatnonzero(np.r_[~rising, True])
    index = np.arange(n)
    end = last[np.searchsorted(last, index)]
    chance = 1 / (1 + np.exp(-score.astype(np.float32) / k))
    mixed = np.zeros(n, dtype=np.float32)
    for t in range(terms):
        mixed += (1 - decay) * decay ** t * chance[np.minimum(index + t, end)]
    mixed += decay ** terms * chance[np.minimum(index + terms, end)]
    mixed[own_only] = chance[own_only]
    mixed = np.clip(mixed, 1e-4, 1 - 1e-4)
    return np.clip(np.rint(k * np.log(mixed / (1 - mixed))), -32767, 32767).astype("<i2")


def trunc_div(a, b):
    q = abs(a) // abs(b)
    return q if (a >= 0) == (b >= 0) else -q


def integer_eval(net, quantised, rec):
    """The engine's exact integer arithmetic for one record, in plain Python."""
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
                         "than this, the data stays in RAM, is shuffled once, and is trained on one "
                         "piece at a time, so the size of the data is limited by RAM and not by the card")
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

    # One array for all training positions, sized for the case that every
    # record is kept: memory is only committed where something is written, and
    # collecting the files in a list and joining them would need it twice.
    rows = sum(Path(path).stat().st_size // RECORD for path in args.data)
    train_np = np.empty((rows, RECORD), dtype=np.uint8)
    n, held, extreme, noisy, skipped = 0, [], 0, 0, 0
    for path in args.data:
        raw = np.fromfile(path, dtype=np.uint8)
        data = raw[: len(raw) // RECORD * RECORD].reshape(-1, RECORD)
        # Positions whose best move was a capture or promotion are marked by
        # the generator and are not evaluation targets.
        quiet = (data[:, 27] & NOISY_FLAG) == 0
        if args.keep_noisy:
            quiet[:] = True
        explored = (data[:, 27] & EXPLORED_FLAG) != 0
        score = data[:, 24:26].copy().view("<i2")[:, 0]
        if args.normalise:
            # Bring this file's scores into common units (see fit_scale).
            trusted = quiet & ~explored & (np.abs(score.astype(np.int32)) <= args.max_score)
            k = fit_scale(score[trusted], data[trusted, 26] / 2)
            score = np.clip(np.rint(score * (args.normalise / k)), -32767, 32767).astype("<i2")
            print(f"{path}: scores predict results best at k = {k:.0f}, multiplied by {args.normalise / k:.3f}")
        # The whole game is needed to look ahead, so this comes before any
        # position is dropped.
        ahead = None
        ply = data[:, 30:32].copy().view("<u2")[:, 0].astype(np.int32) if args.lookahead or args.min_ply else None
        if args.lookahead:
            ahead = look_ahead(score, ply, explored, args.lookahead, args.sigmoid_scale,
                               beside=(data[:, 27] & SIBLING_FLAG) != 0)
        keep = quiet & (np.abs(score.astype(np.int32)) <= args.max_score)
        extreme += int((quiet & ~keep).sum())
        if args.no_siblings:
            keep &= (data[:, 27] & SIBLING_FLAG) == 0
        noisy += int((~quiet).sum())
        data = data[keep]
        data[:, 24:26] = score[keep].view(np.uint8).reshape(-1, 2)
        # Games are stored whole, so the start of a file is a set of games
        # the training never sees. Holding out part of every file keeps the
        # held-out set the same mixture as the training set, and taking it
        # from the start keeps it the same games while a file is still growing.
        head = min(len(data) // 50, 500_000)
        held.append(data[:head])
        if ahead is not None:
            # Only what is trained on is changed; the held-out positions keep
            # their own scores, so their error stays comparable between runs.
            data[head:, 24:26] = ahead[keep][head:].view(np.uint8).reshape(-1, 2)
        rest = data[head:]
        if args.min_ply:
            early = ply[keep][head:] < args.min_ply
            skipped += int(early.sum())
            rest = rest[~early]
        train_np[n: n + len(rest)] = rest
        n += len(rest)
        del raw, data
    train_np = train_np[:n]
    val = torch.from_numpy(np.concatenate(held)).to(device)
    del held
    n_val = val.shape[0]
    # Up to --chunk positions the whole set lives on the card and every pass
    # draws its batches from all of it. Beyond that the records are shuffled
    # once here, so that any stretch of the array is a fair sample of all
    # files and games, and the passes go through the array a piece at a time.
    if n <= args.chunk:
        train, pieces = torch.from_numpy(train_np).to(device), None
    else:
        np.random.default_rng(args.seed).shuffle(train_np.view(f"V{RECORD}").reshape(-1))
        train, pieces = None, [(i, min(i + args.chunk, n)) for i in range(0, n, args.chunk)]
    print(f"{n:,} training positions, {n_val:,} held out ({extreme:,} dropped for extreme scores, "
          f"{noisy:,} with a capture pending" + (f", {skipped:,} before ply {args.min_ply}" if args.min_ply else "") + ")")

    layout = king_bucket_layouts()[args.king_buckets]
    net = Net(args.hidden, layout, args.shared_inputs).to(device)
    if args.resume:
        net.load_state_dict(torch.load(args.resume, map_location=device))
    unpack = Unpacker(layout, device)
    with torch.no_grad():
        sample = unpack(torch.from_numpy(train_np[:4096]).to(device))[:3]
        gap = (net(*sample) - net.forward_by_lookup(*sample)).abs().max().item()
        assert gap < 1e-4, f"the two ways of computing the network disagree by {gap}"
    opt = torch.optim.AdamW(net.parameters(), lr=args.lr, weight_decay=args.weight_decay)
    steps = int(args.epochs * n / args.batch)
    floor = args.final_lr / args.lr

    warm = int(args.warmup * steps)

    def lr_factor(s):
        done = min(s, steps) / max(steps, 1)
        ramp = min(1.0, (s + 1) / warm) if warm else 1.0
        if args.schedule == "cosine":
            return ramp * (floor + (1 - floor) * 0.5 * (1 + math.cos(math.pi * done)))
        return ramp * floor ** done

    sched = torch.optim.lr_scheduler.LambdaLR(opt, lr_factor)

    def loss_on(rec, power=2.0):
        us, them, bucket, score, result, trusted = unpack(rec)
        k = args.sigmoid_scale
        weight = args.wdl * trusted
        target = (1 - weight) * torch.sigmoid(score / k) + weight * result
        error = torch.sigmoid(net(us, them, bucket) * (SCALE / k)) - target
        return (error ** 2).mean() if power == 2.0 else (error.abs() ** power).mean()

    @torch.no_grad()
    def validate():
        total = 0.0
        for i in range(0, n_val, 65536):
            chunk = val[i: i + 65536]
            total += loss_on(chunk).item() * len(chunk)
        return total / max(n_val, 1)

    def batches():
        """The batches of one pass over the training positions, on the card."""
        if pieces is None:
            perm = torch.randperm(n, device=device)
            for i in range(n // args.batch):
                yield train[perm[i * args.batch: (i + 1) * args.batch]]
            return
        for p in torch.randperm(len(pieces)).tolist():
            first, last = pieces[p]
            part = torch.from_numpy(train_np[first:last]).to(device)
            perm = torch.randperm(last - first, device=device)
            for i in range((last - first) // args.batch):
                yield part[perm[i * args.batch: (i + 1) * args.batch]]
            del part, perm

    start, step, running, sampled = time.time(), 0, 0.0, 0
    per_epoch = n // args.batch
    if pieces:
        print(f"more than --chunk {args.chunk:,}: shuffled once, trained in {len(pieces)} pieces")
    print(f"{steps:,} steps of {args.batch:,} ({per_epoch:,} per pass), hidden {args.hidden}, "
          f"{args.king_buckets} king bucket(s){' with a shared part' if net.shared else ''}, result weight {args.wdl}")
    while step < steps:
        for batch in batches():
            if step >= steps:
                break
            loss = loss_on(batch, args.loss_power)
            opt.zero_grad(set_to_none=True)
            loss.backward()
            opt.step()
            sched.step()
            net.clip()
            if step % 50 == 0:
                running += loss.item()
                sampled += 1
            step += 1
            if step % 2000 == 0 or step == steps:
                rate = step * args.batch / (time.time() - start)
                print(f"step {step:>7,}/{steps:,}  train {running / max(sampled, 1):.6f}  held-out {validate():.6f}  "
                      f"lr {sched.get_last_lr()[0]:.2e}  {rate / 1e6:.2f}M positions/s", flush=True)
                running, sampled = 0.0, 0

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
