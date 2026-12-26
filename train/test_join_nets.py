#!/usr/bin/env python3
"""join_nets.py on networks with noise in rows that no training touched: python3 train/test_join_nets.py FILE.nnue

FILE holds one or more networks trained without castling rights. Taken apart and
joined again they have to give the same file whether or not there is noise in the
piece rows of pawns on the first and the last rank, with all rows and in the lean
form. Rows that a training did touch have to stay in both.
"""
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np

import join_nets as J
import own_drawers as OD


def join(out, files, spans, *more):
    sys.argv = ["join_nets.py", str(out), *(str(x) for pair in zip(files, spans) for x in pair), *more]
    J.main()
    return Path(out).read_bytes()


def piece_rows(net):
    hidden, inputs = np.frombuffer(net, "<u4", 2, 8)
    return np.frombuffer(net, np.int8, inputs * 768 * hidden, OD.HEADER + OD.TABLE).reshape(inputs, 768, hidden)


def main():
    nets = OD.networks(Path(sys.argv[1]).read_bytes())
    spans = [f"{least}-{most}{' qnmr'[kinds].strip()}" for _, least, most, kinds in (own.answers for _, own in nets)]
    alone = [bytearray(OD.front(net, own.king, own.heads, (1, 2, 32, 0)) + net[own.size:]) for net, own in nets]
    free = J.CORNERS + J.BETWEEN + J.NOBODYS
    assert sorted(free) == [*range(8), *range(56, 64), *range(384, 392), *range(440, 448)]
    assert not any(piece_rows(net)[:, free].any() for net in alone), "this file has no clean rows to begin with"
    rng = np.random.default_rng(3)
    with tempfile.TemporaryDirectory() as folder:
        folder = Path(folder)

        def files(name):
            paths = [folder / f"{name}{i}.nnue" for i in range(len(alone))]
            for path, net in zip(paths, alone):
                path.write_bytes(net)
            return paths
        forms = [(), ("--lean",)]
        clean = [join(folder / "clean", files("clean"), spans, *form) for form in forms]
        assert len(clean[1]) < len(clean[0])

        for net in alone:
            rows = piece_rows(net)
            rows[:, free] = rng.integers(1 - J.NOISE, J.NOISE, (len(rows), len(free), rows.shape[2]))
            rows[:, J.NOBODYS] *= 9
        noisy = files("noisy")
        for form, expected in zip(forms, clean):
            assert join(folder / "noisy", noisy, spans, *form) == expected, f"noise changes the file {form}"

        # The last network knows the rights: its corners stay as they are, the rest goes.
        rows = piece_rows(alone[-1])
        rows[:, J.CORNERS] = rng.integers(-21, 22, (len(rows), 4, rows.shape[2]))
        taught = files("taught")
        for form, expected in zip(forms, clean):
            joined = join(folder / "taught", taught, spans, *form)
            for i, ((a, _), (b, _)) in enumerate(zip(OD.networks(joined), OD.networks(expected))):
                a, b = piece_rows(a).copy(), piece_rows(b).copy()
                if i == len(nets) - 1:
                    assert np.array_equal(a[:, J.CORNERS], rows[:, J.CORNERS])
                    a[:, J.CORNERS] = 0
                assert np.array_equal(a, b), f"network {i} {form}"
    print(f"{len(nets)} networks: noise leaves no trace in either form, and trained corners stay")


if __name__ == "__main__":
    main()
