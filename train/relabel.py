#!/usr/bin/env python3
"""Works out the mean of several finished nets of ours for every quiet record of data files and lays it beside them (meanfile.py), for train.py --target-files.

  relabel.py --nets A.pt B.pt ... --scales SCALES.json --data FILE... | --list LIST [--suffix .mean] [--match none|phase]

--nets: finished .pt of any shape train.py knows (labellers cannot be used: they need a search score). SCALES.json is made at the first call from
--calibrate positions of the files and read by all later ones, so that every file has the same factors; it is refused for other nets.
--match none: the plain mean of the nets' evaluations in their own centipawns, as an engine that plays the mean computes it. phase: first every net's
mean |evaluation| in each piece-count group is brought to the first net's. Then one factor c for all brings the mean to the units of the scores, fitted as
train.py fits the scale of a teacher (--c gives it instead).
Finished target files whose source has not changed are skipped. A run that was stopped goes on inside the file (FILE.mean.part); give the same command."""
import argparse
import hashlib
import json
import os
import queue
import sys
import threading
import time

import numpy as np
import torch

import meanfile as MF
import threats as TH
import train as T

PIECE = 1 << 22  # records read, evaluated and written at a time


class Choir:
    """Several nets on one batch of records. Pieces and threats are found once; a net with other king buckets gets its piece indices from the first's."""

    def __init__(self, paths, device, width):
        self.nets = [T.load_teacher(p, device) for p in paths]
        for p, net in zip(paths, self.nets):
            assert getattr(net, "score_w", None) is None, f"{p} is a labeller: it needs a search score"
        self.kinds = {}  # pawn pairs (None: no threats) -> its unpacker, made for the first layout that asks
        for net in self.nets:
            pairs = net.pawn_pairs if getattr(net, "th_w", None) is not None else None
            if pairs is not None and pairs not in self.kinds:
                self.kinds[pairs] = T.Unpacker(net.king_buckets, device, TH.Finder(device, width + (32 if pairs else 0), pairs))
        if not self.kinds:
            self.kinds[None] = T.Unpacker(self.nets[0].king_buckets, device)
        self.layouts = {tuple(net.king_buckets): torch.tensor(net.king_buckets, device=device) for net in self.nets}

    def __call__(self, rec):
        """[nets, n] evaluations in centipawns for the side to move, and the piece-count groups."""
        ready = {k: u(rec) for k, u in self.kinds.items()}
        r = rec.long()
        kings = torch.stack((r[:, 28], r[:, 29] ^ 56), 1)
        kings = kings ^ (((kings & 7) >= 4).long() * 7)
        cell = (kings >> 3) * 4 + (kings & 7)
        white = ((r[:, 27] & 1) == 0)[:, None]
        first = next(iter(ready.values()))
        pieces = [x[0] if isinstance(x, tuple) else x for x in first[:2]]
        pad = next(iter(self.kinds.values())).pad
        local = [torch.where(x < pad, x % 768, -1) for x in pieces]
        sides = {}
        for layout, kb in self.layouts.items():
            b = kb[cell]
            own, other = torch.where(white, b[:, :1], b[:, 1:]), torch.where(white, b[:, 1:], b[:, :1])
            full = (max(layout) + 1) * 768
            sides[layout] = [torch.where(x >= 0, k * 768 + x, full) for x, k in zip(local, (own, other))]
        out = []
        for net in self.nets:
            us, them = sides[tuple(net.king_buckets)]
            if getattr(net, "th_w", None) is not None:
                u, t = ready[net.pawn_pairs][:2]
                us, them = (us, u[1]), (them, t[1])
            out.append(net(us, them, first[2]) * T.SCALE)
        return torch.stack(out), first[2]


class Live:
    """What the files would say, worked out on the spot (train.py --target-nets)."""

    def __init__(self, paths, scales, device, width):
        info = json.load(open(scales))
        nets = [{"file": os.path.basename(p), "sha": hashlib.sha256(open(p, "rb").read()).hexdigest()} for p in paths]
        assert info["nets"] == nets, f"{scales} was made for other nets, or in another order"
        self.choir, self.c = Choir(paths, device, width), info["c"]
        self.factor = torch.tensor(info["factors"], device=device, dtype=torch.float32) * (info["c"] / len(nets))

    def __call__(self, rec):
        ev, bucket = self.choir(rec)
        return (ev * self.factor[:, bucket]).sum(0)


def quiet(data):
    return (data[:, 27] & T.NOISY_FLAG) == 0


def calibrate(choir, files, count, match, c, device):
    per = max(count // len(files), 2000)
    parts = [d[quiet(d)] for d in (T.read_records(f, 0, min(per, os.path.getsize(f) // 32)) for f in files)]
    data = np.concatenate(parts)[:count]
    data = data[: len(data) // 65536 * 65536 or len(data)]
    ev, bk = [], []
    with torch.no_grad():
        for i in range(0, len(data), 65536):
            e, b = choir(torch.from_numpy(data[i: i + 65536]).to(device))
            ev.append(e.cpu().numpy()), bk.append(b.cpu().numpy())
    ev, bk = np.concatenate(ev, 1), np.concatenate(bk)
    factors = np.ones((len(ev), T.OUTPUT_BUCKETS))
    if match == "phase":
        for b in range(T.OUTPUT_BUCKETS):
            m = bk == b
            assert m.sum() > 1000, f"too few positions in piece-count group {b} to match sizes"
            factors[:, b] = np.abs(ev[0, m]).mean() / np.abs(ev[:, m]).mean(1)
    mean = (ev * factors[:, bk]).mean(0)
    score = data[:, 24:26].copy().view("<i2")[:, 0].astype(np.float32)
    score = np.where(data[:, 27] & 1, -score, score)
    keep = np.abs(score) <= 4000
    return factors.tolist(), c or T.fit_teacher_scale(mean[keep], score[keep], T.SCALE), int(len(data))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--nets", nargs="+", required=True)
    ap.add_argument("--scales", required=True)
    ap.add_argument("--data", nargs="+", default=[])
    ap.add_argument("--list")
    ap.add_argument("--suffix", default=".mean")
    ap.add_argument("--match", choices=("none", "phase"), default="none")
    ap.add_argument("--c", type=float)
    ap.add_argument("--calibrate", type=int, default=2_000_000)
    ap.add_argument("--batch", type=int, default=65536)
    ap.add_argument("--compile", action="store_true", help="faster on long lists, a minute or two to start; the last batch of a piece is filled up")
    ap.add_argument("--threat-width", type=int, default=96, help="as train.py: threats kept per side")
    args = ap.parse_args()
    files = args.data + (open(args.list).read().split() if args.list else [])
    assert files, "no files"
    torch.set_grad_enabled(False)
    torch.backends.cuda.matmul.allow_tf32 = False
    choir = Choir(args.nets, "cuda", args.threat_width)
    nets = [{"file": os.path.basename(p), "sha": hashlib.sha256(open(p, "rb").read()).hexdigest()} for p in args.nets]
    if os.path.exists(args.scales):
        info = json.load(open(args.scales))
        assert info["nets"] == nets and info["match"] == args.match and args.c in (None, info["c"]), f"{args.scales} was made for other nets or options"
    else:
        step = max(len(files) // 200, 1)
        factors, c, n = calibrate(choir, files[::step], args.calibrate, args.match, args.c, "cuda")
        info = dict(nets=nets, match=args.match, factors=factors, c=c, positions=n, unit=MF.UNIT, threat_width=args.threat_width)
        info["id"] = hashlib.sha256(json.dumps(info, sort_keys=True).encode()).hexdigest()[:16]
        with open(args.scales + ".tmp", "w") as f:
            json.dump(info, f, indent=1)
        os.rename(args.scales + ".tmp", args.scales)
    print(f"targets {info['id']}: {len(nets)} nets, match {info['match']}, output x {info['c']:.4f}", flush=True)
    factor = torch.tensor(info["factors"], device="cuda", dtype=torch.float32) * (info["c"] * MF.UNIT / len(nets))

    def answer(batch):
        ev, bucket = choir(batch)
        return (ev * factor[:, bucket]).sum(0).round().clamp(-32767, 32767).to(torch.int16)

    if args.compile:
        answer = torch.compile(answer)

    todo = []
    for f in dict.fromkeys(files):
        size, out = os.path.getsize(f), f + args.suffix
        if os.path.exists(out):
            h = MF.read_header(out)
            assert h["id"] == info["id"], f"{out} exists and comes from other nets or scales"
            if h["size"] == size:
                continue
            os.remove(out)  # the source has grown since
        todo.append((f, size, out))
    total = sum(s for _, s, _ in todo) // 32
    print(f"{len(files) - len(todo)} files finished before, {len(todo)} to do, {total:,} records", flush=True)
    work, answers = queue.Queue(3), queue.Queue(3)
    failed = []

    def read():
        try:
            for f, size, out in todo:
                part, rows, start = out + ".part", size // 32, 0
                head = dict(info, source=os.path.basename(f), size=size)
                if os.path.exists(part) and os.path.getsize(part) >= MF.HEADER and MF.read_header(part) == head:
                    start = (os.path.getsize(part) - MF.HEADER) // 2 // PIECE * PIECE
                else:
                    with open(part, "wb") as p:
                        MF.write_header(p, head)
                if start >= rows:
                    work.put((f, part, out, rows, rows, None, None))
                for a in range(start, rows, PIECE):
                    data = T.read_records(f, a, min(a + PIECE, rows))
                    keep = quiet(data)
                    rec = torch.from_numpy(data.view(f"V{T.RECORD}").reshape(-1)[keep].view(np.uint8).reshape(-1, T.RECORD))
                    work.put((f, part, out, a, rows, keep, rec.pin_memory()))
        except BaseException as e:
            failed.append(e)
        work.put(None)

    def write():
        try:
            while (item := answers.get()) is not None:
                part, out, a, rows, keep, v = item
                with open(part, "r+b") as p:
                    n = 0
                    if keep is not None:
                        full = np.full(len(keep), MF.EMPTY, dtype="<i2")
                        full[keep] = v
                        n = len(full)
                        p.seek(MF.HEADER + a * 2)
                        p.write(full.tobytes())
                    p.truncate(MF.HEADER + (a + n) * 2)
                if a + n >= rows:
                    os.rename(part, out)
        except BaseException as e:
            failed.append(e)
            while answers.get() is not None:
                pass

    threads = [threading.Thread(target=read, daemon=True), threading.Thread(target=write, daemon=True)]
    for t in threads:
        t.start()
    done, t0, shown = 0, time.time(), time.time()
    while (item := work.get()) is not None and not failed:
        f, part, out, a, rows, keep, rec = item
        v = None
        if rec is not None:
            card = rec.cuda(non_blocking=True)
            n = len(card)
            if args.compile and n % args.batch:  # one shape only
                card = torch.cat((card, card[:1].expand(args.batch - n % args.batch, -1)))
            v = torch.cat([answer(card[i: i + args.batch]) for i in range(0, len(card), args.batch)])[:n].cpu().numpy() if n else np.empty(0, "<i2")
            done += len(keep)
        answers.put((part, out, a, rows, keep, v))
        if time.time() - shown > 60:
            shown = time.time()
            rate = done / (shown - t0)
            print(f"{done:,} of {total:,} records, {rate / 1e6:.2f}M a second, {(total - done) / rate / 60:.0f} minutes left", flush=True)
    answers.put(None)
    threads[1].join()
    if failed:
        raise failed[0]
    print(f"done: {done:,} records in {time.time() - t0:.0f} s, {done / max(time.time() - t0, 1e-9) / 1e6:.2f}M a second", flush=True)


if __name__ == "__main__":
    main()
