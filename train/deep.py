#!/usr/bin/env python3
"""A labeller of another kind: an attention network over the 64 squares.

    .venv/bin/python train/deep.py --data data/x.bin ... --out nets/deep-a.pt
    .venv/bin/python train/deep.py --data ... --out nets/deep-a.pt --compare nets/lab2048.pt
    .venv/bin/python train/deep.py --selftest data/x.bin

The labeller of train.py (--score-input) is a network of the playing kind,
2048 wide, that reads the position and the search's score and learns the
result of the game; the playing network then learns from its answer. In a
quiet position the score says little, so there the labeller has only the
position to go on, and a network of the playing kind sees a position as a
sum of piece-on-square terms. This one lets every square look at every
other square, several times over (the kind of network Leela plays with, and
what Stockfish's networks are taught by); it never plays, so it may be as
slow as the card allows. It reads the same records, holds out the same
positions and is judged the same way as train.py's labeller: squared error
against the result on the held-out positions, beside what the score alone
says at its best scale. Nothing from outside the project enters: the
positions, scores and results are our own self-play.

The data, the held-out positions and the look-ahead scores come from
train.py (RecordFile, Loader), so that the two kinds of labeller can be set
side by side on the same positions (--compare).
"""
import argparse
import math
import os
import sys
import time
from pathlib import Path

import numpy as np
import torch
import torch.nn.functional as F

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import train as T  # noqa: E402

FORMAT = "morumori-deep-1"


class Squares:
    """Raw records to what the network reads, on the card.

    The board is seen from the side to move: its own pieces are 1..6
    (pawn..king), the other side's 7..12, an empty square 0, and for Black to
    move the ranks are turned over, so that the mover always plays up the
    board. Score and result are the mover's.
    """

    def __init__(self, device):
        self.shifts = torch.arange(8, device=device).view(1, 1, 8)
        self.turn = torch.arange(64, device=device) ^ 56

    def __call__(self, rec):
        n = rec.shape[0]
        r = rec.long()
        bits = ((r[:, 0:8].unsqueeze(2) >> self.shifts) & 1).reshape(n, 64)
        # The piece codes are stored in ascending square order: the code of an
        # occupied square is the one numbered by the occupied squares before it.
        pcs = r[:, 8:24]
        code = torch.stack((pcs & 15, pcs >> 4), dim=2).reshape(n, 32)
        piece = torch.gather(code, 1, (bits.cumsum(1) - 1).clamp(min=0))
        stm = r[:, 27] & 1
        black = stm[:, None] == 1
        colour, kind = piece // 6, piece % 6
        board = torch.where(bits.bool(), 1 + kind + 6 * (colour ^ stm[:, None]), 0)
        board = torch.where(black, board[:, self.turn], board)
        score = r[:, 24] | (r[:, 25] << 8)
        score = torch.where(score >= 32768, score - 65536, score).float()
        result = r[:, 26].float() / 2
        trusted = ((r[:, 27] & T.EXPLORED_FLAG) == 0).float()
        score = torch.where(stm == 1, -score, score)
        result = torch.where(stm == 1, 1 - result, result)
        count = bits.sum(1)
        bucket = ((count - 2) // 4).clamp(0, T.OUTPUT_BUCKETS - 1)
        return board, bucket, score, result, trusted, count


class Block(torch.nn.Module):
    def __init__(self, width, heads, ratio):
        super().__init__()
        self.heads = heads
        self.norm1 = torch.nn.LayerNorm(width)
        self.qkv = torch.nn.Linear(width, 3 * width)
        self.proj = torch.nn.Linear(width, width)
        self.norm2 = torch.nn.LayerNorm(width)
        self.up = torch.nn.Linear(width, ratio * width)
        self.down = torch.nn.Linear(ratio * width, width)
        # What one square has to do with another does not depend on the
        # position (a rook's line, a knight's jump): a learned table per head.
        self.geometry = torch.nn.Parameter(torch.zeros(heads, 64, 64))

    def forward(self, x):
        n, t, d = x.shape
        q, k, v = self.qkv(self.norm1(x)).view(n, t, 3, self.heads, d // self.heads).permute(2, 0, 3, 1, 4)
        a = F.scaled_dot_product_attention(q, k, v, attn_mask=self.geometry.to(q.dtype))
        x = x + self.proj(a.transpose(1, 2).reshape(n, t, d))
        return x + self.down(F.gelu(self.up(self.norm2(x))))


class DeepNet(torch.nn.Module):
    """Squares -> `layers` rounds of attention -> one number (a logit of the mover's winning chance).

    With `score_input` it is a labeller: every square is also told the
    search's score, and the answer has the labeller's own term, a learned
    multiple of the score per piece-count group, so that it starts from what
    the score says and learns where to trust it.
    """

    def __init__(self, width=192, layers=6, heads=6, ratio=2, score_input=True):
        super().__init__()
        self.config = dict(width=width, layers=layers, heads=heads, ratio=ratio, score_input=score_input)
        self.piece = torch.nn.Embedding(13, width)
        self.place = torch.nn.Parameter(torch.zeros(64, width))
        torch.nn.init.normal_(self.place, std=0.02)
        self.score_in = torch.nn.Linear(2, width) if score_input else None
        self.blocks = torch.nn.ModuleList(Block(width, heads, ratio) for _ in range(layers))
        self.norm = torch.nn.LayerNorm(width)
        self.squeeze = torch.nn.Linear(width, 32)
        self.hidden = torch.nn.Linear(64 * 32, 256)
        self.out = torch.nn.Linear(256, 1)
        self.score_w = torch.nn.Parameter(torch.full((T.OUTPUT_BUCKETS,), 2.0)) if score_input else None

    def forward(self, board, bucket, score):
        x = self.piece(board) + self.place
        if self.score_in is not None:
            s = score / T.SCALE
            told = torch.stack((torch.sigmoid(s) - 0.5, (s / 8).clamp(-1, 1)), dim=1)
            x = x + self.score_in(told.to(x.dtype))[:, None, :]
        for block in self.blocks:
            x = block(x)
        x = F.gelu(self.squeeze(self.norm(x))).flatten(1)
        out = self.out(F.gelu(self.hidden(x)))[:, 0].float()
        if self.score_w is not None:
            out = out + self.score_w[bucket] * (score / T.SCALE)
        return out


def load_deep(path, device):
    saved = torch.load(path, map_location="cpu")
    if not (isinstance(saved, dict) and saved.get("format") == FORMAT):
        raise SystemExit(f"{path} is not a deep.py network")
    net = DeepNet(**saved["config"])
    net.load_state_dict(saved["net"])
    return net.to(device).requires_grad_(False).eval()


def held_looked_ahead(f):
    """A file's held-out records with the looked-ahead score in place of the stored one.

    train.py keeps the held-out positions' own scores, so that their error
    stays comparable between runs; a labeller is taught on, and later asked
    about, looked-ahead scores. These are the same records in the same order.
    """
    want, out, got = len(f.held), [], 0
    for first in range(0, f.rows, T.SCAN):
        if got >= want:
            break
        last = min(first + T.SCAN, f.rows)
        data = T.read_records(f.path, first, last)
        keep = f.classify(data)[3]
        sel = np.flatnonzero(keep)[: want - got]
        if len(sel):
            rows = data[sel]
            target = np.frombuffer(os.pread(f.targets.fileno(), (last - first) * 2, first * 2), dtype="<i2")[sel]
            rows[:, 24:26] = target.copy().view(np.uint8).reshape(-1, 2)
            out.append(rows)
            got += len(sel)
    rows = np.concatenate(out) if out else np.empty((0, T.RECORD), np.uint8)
    assert len(rows) == want and (rows[:, :24] == f.held[:, :24]).all(), f"{f.path}: held-out records do not line up"
    return rows


def label(args):
    """Copies of the data files with every record's score replaced by a deep.py network's answer.

    The network is asked as it was taught: the position and the looked-ahead
    score. The copy is ordinary data for train.py (--lookahead 0: the answer
    already looks ahead), so a student of this teacher is a plain run on the
    copies, result weight as usual.
    """
    device = args.device
    net = load_deep(args.net, device)
    model = net if args.no_compile or device != "cuda" else torch.compile(net)
    squares = Squares(device)
    out_dir = Path(args.label)
    out_dir.mkdir(parents=True, exist_ok=True)
    for path in args.data:
        rows = Path(path).stat().st_size // T.RECORD
        dest = out_dir / Path(path).name
        start, done = time.time(), 0
        with open(str(dest) + ".part", "wb") as out:
            for first in range(0, rows, T.SCAN):
                last = min(first + T.SCAN, rows)
                data = T.read_records(path, first, min(last + T.LOOK_TERMS, rows) if args.lookahead else last)
                if args.lookahead:
                    score = data[:, 24:26].copy().view("<i2")[:, 0]
                    flags = data[:, 27]
                    target = T.look_ahead(score, T.plies(data), (flags & T.EXPLORED_FLAG) != 0, args.lookahead,
                                          args.sigmoid_scale, beside=(flags & T.SIBLING_FLAG) != 0)[: last - first]
                    data = data[: last - first].copy()
                    data[:, 24:26] = target.view(np.uint8).reshape(-1, 2)
                card = torch.from_numpy(data).to(device)
                answers = []
                with torch.no_grad(), torch.autocast(device, dtype=torch.bfloat16, enabled=device == "cuda"):
                    for i in range(0, len(card), args.batch):
                        board, bucket, sc, _, _, _ = squares(card[i: i + args.batch])
                        logit = model(board, bucket, sc)
                        # back to White's point of view, in the units of the stored scores
                        white = torch.where((card[i: i + args.batch, 27] & 1) == 1, -logit, logit) * T.SCALE
                        answers.append(white.round().clamp(-32767, 32767).to(torch.int16).cpu().numpy())
                data[:, 24:26] = np.concatenate(answers).astype("<i2").view(np.uint8).reshape(-1, 2)
                out.write(data.tobytes())
                done += len(data)
        os.replace(str(dest) + ".part", dest)
        moves = Path(str(path) + ".moves")
        if moves.exists() and not Path(str(dest) + ".moves").exists():
            os.symlink(moves.resolve(), str(dest) + ".moves")
        print(f"{dest}: {done:,} records in {time.time() - start:.0f} s ({done / max(time.time() - start, 1e-9) / 1e3:.0f}k a second)", flush=True)


def selftest(path):
    """The squares this file reads from a record are those of train.py's FEN of it."""
    data = T.read_records(path, 0, 2000)
    board, bucket, score, result, trusted, count = (t.numpy() for t in Squares("cpu")(torch.from_numpy(data)))
    names = ".PNBRQKpnbrqk"
    for i, rec in enumerate(data):
        fen = T.record_fen(rec)
        rows, stm = fen.split()[0].split("/"), fen.split()[1]
        want = {}
        for rank, row in zip(range(7, -1, -1), rows):
            file = 0
            for ch in row:
                if ch.isdigit():
                    file += int(ch)
                else:
                    want[rank * 8 + file] = ch
                    file += 1
        for sq in range(64):
            ch = want.get(sq)
            if stm == "b":
                seen, ch = board[i, sq ^ 56], ch.swapcase() if ch else None
            else:
                seen = board[i, sq]
            assert names[seen] == (ch or "."), (i, fen, sq, names[seen], ch)
        assert count[i] == len(want) and bucket[i] == min(max((len(want) - 2) // 4, 0), 7)
    print(f"{len(data)} records of {path}: squares, side to move and piece counts agree with train.py's FEN")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--data", nargs="+")
    ap.add_argument("--out")
    ap.add_argument("--selftest", metavar="FILE")
    ap.add_argument("--width", type=int, default=192)
    ap.add_argument("--layers", type=int, default=6)
    ap.add_argument("--heads", type=int, default=6)
    ap.add_argument("--ratio", type=int, default=2)
    ap.add_argument("--no-score-input", action="store_true", help="the position only")
    ap.add_argument("--epochs", type=float, default=1.0)
    ap.add_argument("--positions", type=float, default=0, help="stop after this many training positions (0: --epochs)")
    ap.add_argument("--batch", type=int, default=4096)
    ap.add_argument("--lr", type=float, default=1e-3)
    ap.add_argument("--final-lr", type=float, default=1e-5)
    ap.add_argument("--warmup", type=int, default=1500, help="steps")
    ap.add_argument("--weight-decay", type=float, default=0.02)
    ap.add_argument("--wdl", type=float, default=1.0, help="weight of the result in the target (the rest is the score)")
    ap.add_argument("--siblings", action="store_true", help="also train on the positions beside the games (they carry no result)")
    ap.add_argument("--lookahead", type=float, default=0.9)
    ap.add_argument("--sigmoid-scale", type=float, default=T.SCALE)
    ap.add_argument("--max-score", type=int, default=4000)
    ap.add_argument("--chunk", type=int, default=64_000_000)
    ap.add_argument("--compare", nargs="*", default=[], metavar="PT", help="labellers of train.py (.pt) or of this file to "
                    "measure on the same held-out positions")
    ap.add_argument("--only-compare", action="store_true", help="train nothing: measure --compare and stop")
    ap.add_argument("--no-compile", action="store_true")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--device", default="cuda", help="cpu only to try the code on a few positions")
    ap.add_argument("--label", metavar="DIR", help="train nothing: write copies of --data into DIR with every score replaced "
                    "by the answer of the network --net (see label)")
    ap.add_argument("--net", metavar="PT", help="a network of this file, for --label")
    args = ap.parse_args()
    if args.selftest:
        return selftest(args.selftest)
    if args.label:
        return label(args)
    # What train.py's RecordFile reads from its own arguments.
    args.normalise, args.keep_noisy, args.min_ply, args.no_siblings = 0.0, False, 0, not args.siblings

    torch.manual_seed(args.seed)
    device = args.device
    torch.backends.cuda.matmul.allow_tf32 = True
    torch.backends.cudnn.allow_tf32 = True
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    files = [T.RecordFile(path, args, Path(args.out).parent) for path in args.data]
    n = sum(f.train for f in files)
    val = torch.from_numpy(np.concatenate([f.held for f in files])).to(device)
    n_val = val.shape[0]
    # The same positions as a student's teacher is asked about them (looked-ahead score); `val` keeps the stored one.
    val_ahead = torch.from_numpy(np.concatenate([held_looked_ahead(f) for f in files])).to(device) if args.lookahead else val
    print(f"{n:,} training positions, {n_val:,} held out", flush=True)
    squares = Squares(device)

    def groups(count, score):
        """The held-out positions by kind; the first is the one the games are decided in."""
        quiet = score.abs() <= 50
        return {"all": torch.ones_like(quiet), "25+ pieces, |score| <= 50": quiet & (count >= 25),
                "25+ pieces": count >= 25, "15-24 pieces": (count >= 15) & (count < 25), "2-14 pieces": count < 15,
                "|score| <= 50": quiet, "|score| > 50": ~quiet}

    @torch.no_grad()
    def measure(predict_logit, asked=None):
        """Squared error against the result over the held-out positions, by kind (of the stored score).

        `asked`: the records the predictor is given (default the stored scores;
        `val_ahead` for the looked-ahead ones).
        """
        sums, counts = {}, {}
        asked = val if asked is None else asked
        for i in range(0, n_val, 16384):
            chunk = asked[i: i + 16384]
            board, bucket, given, result, trusted, count = squares(chunk)
            score = given if asked is val else squares(val[i: i + 16384])[2]
            err = (torch.sigmoid(predict_logit(chunk, board, bucket, given)) - result) ** 2
            for name, mask in groups(count, score).items():
                sums[name] = sums.get(name, 0.0) + err[mask].sum().item()
                counts[name] = counts.get(name, 0) + int(mask.sum().item())
        return {name: sums[name] / max(counts[name], 1) for name in sums}, counts

    def show(label, errors):
        print(f"{label:28s} " + "  ".join(f"{errors[name]:.5f}" for name in errors), flush=True)

    # What the score alone says, at the scale that suits it best over all and
    # at the best scale of each kind: the bar any labeller has to clear.
    with torch.no_grad():
        parts = [squares(val[i: i + 65536]) for i in range(0, n_val, 65536)]
        v_score, v_result, v_count = (torch.cat([p[j] for p in parts]) for j in (2, 3, 5))
        del parts
    k0 = T.fit_scale(v_score.cpu().numpy(), v_result.cpu().numpy())
    base, counts = measure(lambda chunk, board, bucket, score: score / k0)
    print(f"{'held-out positions':28s} " + "  ".join(f"{name} ({counts[name]:,})" for name in base))
    show(f"score alone (k = {k0:.0f})", base)
    own = {}
    for name, mask in groups(v_count, v_score).items():
        s, r = v_score[mask].cpu().numpy(), v_result[mask].cpu().numpy()
        k = T.fit_scale(s, r) if len(s) > 1000 else k0
        own[name] = float(np.mean((1 / (1 + np.exp(-s.astype(np.float64) / k)) - r) ** 2)) if len(s) else 0.0
    show("score, own scale per kind", own)
    if args.lookahead:
        ahead = torch.cat([squares(val_ahead[i: i + 65536])[2] for i in range(0, n_val, 65536)])
        k1 = T.fit_scale(ahead.cpu().numpy(), v_result.cpu().numpy())
        show(f"looked-ahead score (k = {k1:.0f})", measure(lambda chunk, board, bucket, score: score / k1, val_ahead)[0])

    for path in args.compare:
        saved = torch.load(path, map_location="cpu")
        if isinstance(saved, dict) and saved.get("format") == FORMAT:
            other = load_deep(path, device)

            def logit(chunk, board, bucket, score):
                with torch.autocast(device, dtype=torch.bfloat16, enabled=device == "cuda"):
                    return other(board, bucket, score)
        else:
            other = T.load_teacher(path, device)
            unpack = T.Unpacker(other.king_buckets, device)

            def logit(chunk, board, bucket, score):
                us, them, b, s = unpack(chunk)[:4]
                return T.predict(other, us, them, b, s)

        show(Path(path).name, measure(logit)[0])
        if args.lookahead:
            show(Path(path).name + ", looked ahead", measure(logit, val_ahead)[0])
        del other, saved
    if args.only_compare:
        return

    net = DeepNet(args.width, args.layers, args.heads, args.ratio, not args.no_score_input).to(device)
    params = sum(p.numel() for p in net.parameters())
    steps = int((args.positions or args.epochs * n) / args.batch)
    print(f"attention network: {args.layers} layers of {args.width}, {args.heads} heads, {params / 1e6:.2f}M weights; "
          f"{steps:,} steps of {args.batch:,}", flush=True)
    decay = [p for name, p in net.named_parameters() if p.ndim >= 2 and "geometry" not in name and "place" not in name]
    rest = [p for name, p in net.named_parameters() if not (p.ndim >= 2 and "geometry" not in name and "place" not in name)]
    opt = torch.optim.AdamW([{"params": decay, "weight_decay": args.weight_decay}, {"params": rest, "weight_decay": 0.0}],
                            lr=args.lr, betas=(0.9, 0.98), fused=device == "cuda")
    model = net if args.no_compile or device != "cuda" else torch.compile(net)

    def lr_at(s):
        if s < args.warmup:
            return args.lr * (s + 1) / args.warmup
        done = (s - args.warmup) / max(steps - args.warmup, 1)
        return args.final_lr + (args.lr - args.final_lr) * 0.5 * (1 + math.cos(math.pi * min(done, 1.0)))

    if n <= args.chunk:
        host, at = np.empty((n, T.RECORD), dtype=np.uint8), 0
        for f in files:
            for _, first, last in f.pieces(T.SCAN):
                part = f.prepare(first, last)
                host[at: at + len(part)] = part
                at += len(part)
        train, loader = torch.from_numpy(host).to(device), None
        del host
    else:
        pieces = [p for f in files for p in f.pieces(max(args.chunk // T.Loader.MIX, 1))]
        train, loader = None, T.Loader(pieces, args.chunk, args.seed, device)

    def batches():
        while True:
            data = train if loader is None else loader.next()
            perm = torch.randperm(len(data), device=device)
            for i in range(len(data) // args.batch):
                yield data[perm[i * args.batch: (i + 1) * args.batch]]

    def validate(asked=None):
        net.eval()
        with torch.autocast(device, dtype=torch.bfloat16, enabled=device == "cuda"):
            errors, _ = measure(lambda chunk, board, bucket, score: model(board, bucket, score), asked)
        net.train()
        return errors

    def save():
        torch.save({"format": FORMAT, "config": net.config, "net": net.state_dict(), "args": vars(args)}, args.out)

    k = args.sigmoid_scale
    start, running, seen = time.time(), torch.zeros((), device=device), 0
    stream = batches()
    for step in range(steps):
        for group in opt.param_groups:
            group["lr"] = lr_at(step)
        board, bucket, score, result, trusted, _ = squares(next(stream))
        weight = args.wdl * trusted
        target = (1 - weight) * torch.sigmoid(score / k) + weight * result
        with torch.autocast(device, dtype=torch.bfloat16, enabled=device == "cuda"):
            out = model(board, bucket, score)
        loss = ((torch.sigmoid(out) - target) ** 2).mean()
        opt.zero_grad(set_to_none=True)
        loss.backward()
        torch.nn.utils.clip_grad_norm_(net.parameters(), 1.0)
        opt.step()
        running += loss.detach()
        seen += 1
        if step == 20:
            start, timed = time.time(), step  # after compiling
        if (step + 1) % 1000 == 0 or step + 1 == steps:
            rate = (step - timed) * args.batch / max(time.time() - start, 1e-9) if step > 20 else 0.0
            line = f"step {step + 1:>8,}/{steps:,}  train {running.item() / seen:.5f}  lr {lr_at(step):.2e}  {rate / 1e3:.1f}k positions/s"
            running.zero_()
            seen = 0
            if (step + 1) % 10000 == 0 or step + 1 == steps:
                errors = validate()
                line += "  held-out " + "  ".join(f"{errors[name]:.5f}" for name in errors)
                if args.lookahead:
                    errors = validate(val_ahead)
                    line += "  | looked ahead " + "  ".join(f"{errors[name]:.5f}" for name in errors)
                save()
            print(line, flush=True)
    show(Path(args.out).name, validate())
    if args.lookahead:
        show(Path(args.out).name + ", looked ahead", validate(val_ahead))
    save()
    print(f"wrote {args.out}")


if __name__ == "__main__":
    main()
