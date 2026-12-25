#!/usr/bin/env python3
"""Write the labels of rows that shuffle.py --both made, in place: look-ahead score + what labellers correct on the own score.

    train/label_sum.py DIR LABELLER.pt [LABELLER.pt ...]

label = look-ahead + c x (mean answer of the labellers to the own score) - own score, one factor c for the folder
(fit_teacher_scale). The label takes the place of the own score, and the row is marked as labelled, so train.py
--prepared learns it as it is, without --teacher. A row that is marked already is left alone: an interrupted run goes on.
Writes DIR/LABELLED at the end. The look-ahead holds the course of the game, the labellers what a position promises;
a teacher without the course lost 17.7 +/- 10.4 (h7l0).
"""

import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import torch

import train as T

BATCH, READ = 1 << 14, 1 << 20


def main():
    folder, teachers = Path(sys.argv[1]), [T.load_teacher(p, "cuda") for p in sys.argv[2:]]
    unpack = T.Unpacker(teachers[0].king_buckets, "cuda", None)
    i2 = lambda rows, at: rows[:, at:at + 2].copy().view("<i2")[:, 0].astype(np.float32)

    @torch.no_grad()
    def answer(rows):
        """The labellers' mean on each row's own score, White's view, without the factor."""
        out = []
        for i in range(0, len(rows), BATCH):
            rec = torch.from_numpy(rows[i:i + BATCH]).cuda(non_blocking=True)
            us, them, bucket, score, _, _ = unpack(rec)
            v = sum(T.predict(t, us, them, bucket, score) for t in teachers) * (T.SCALE / len(teachers))
            out.append(torch.where((rec[:, 27] & 1) != 0, -v, v))
        return torch.cat(out).float().cpu().numpy()

    held = T.only_our_marks(np.fromfile(folder / "held.bin", np.uint8).reshape(-1, 32), folder / "held.bin")
    c = T.fit_teacher_scale(answer(held), i2(held, 24), 400.0)
    print(f"{len(teachers)} labellers, output x {c:.3f}", flush=True)
    files, total, moved = sorted(folder.glob("w*.bin")), 0, 0.0
    with ThreadPoolExecutor(1) as writer:
        for n, path in enumerate(files):
            rows = T.only_our_marks(np.fromfile(path, np.uint8).reshape(-1, 32), path)
            if not (rows[:, 27] & T.LABELLED_FLAG).any():
                own, course = i2(rows, 24), i2(rows, 30)
                fix = c * np.concatenate([answer(rows[i:i + READ]) for i in range(0, len(rows), READ)]) - own
                label = np.clip(np.rint(course + fix), -4000, 4000).astype("<i2")
                rows[:, 24:26] = label.view(np.uint8).reshape(-1, 2)
                rows[:, 27] |= T.LABELLED_FLAG
                moved += float((fix.astype(np.float64) ** 2).sum())
                tmp = path.with_suffix(".tmp")
                writer.submit(lambda a=rows, b=tmp, d=path: (a.tofile(b), b.replace(d))).result()
                total += len(rows)
            if n % 100 == 0:
                print(f"{n + 1} of {len(files)} files, {total:,} rows labelled", flush=True)
    (folder / "LABELLED").write_text(" ".join(sys.argv[2:]) + f"\n{total} rows, c {c:.4f}\n")
    print(f"done: {total:,} rows, correction {(moved / max(total, 1)) ** 0.5:.0f} cp rms", flush=True)


if __name__ == "__main__":
    main()
