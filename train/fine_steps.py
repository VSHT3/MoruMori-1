#!/usr/bin/env python3
"""The same network with finer steps after the first layer (docs/netformat.md, "Finer steps").

    python3 train/fine_steps.py nets/MoruMori-1.nnue nets/fine.nnue
    MORUMORI_BUNDLE=nets/fine.nnue cargo build --release --target-dir target/fine

The weights do not change, only bit 15 of header word 13, so a network of
which nothing but the .nnue is left can be tried too. --coarse clears the bit.
(Until 2026-12-25 it was bit 12, which other branches use for something else.)
"""
import argparse
import struct
from pathlib import Path

FINE_STEPS = 1 << 15
KNOWN_BITS = 0xFFF | FINE_STEPS

ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("source", type=Path)
ap.add_argument("out", type=Path)
ap.add_argument("--coarse", action="store_true", help="back to the coarse steps")
args = ap.parse_args()
net = bytearray(args.source.read_bytes())
if len(net) < 64 or net[:4] != b"MGNA" or struct.unpack_from("<I", net, 4)[0] != 3:
    raise SystemExit(f"{args.source} is not a format 3 network")
word = struct.unpack_from("<I", net, 56)[0]
if word & ~KNOWN_BITS:
    raise SystemExit(f"{args.source}: header word 13 is {word:#x}, and bits {word & ~KNOWN_BITS:#x} of it are not known here "
                     "(finer steps were bit 12 until 2026-12-25: start from the coarse file)")
struct.pack_into("<I", net, 56, word & ~FINE_STEPS if args.coarse else word | FINE_STEPS)
args.out.write_bytes(net)
print(f"{args.out}: header word 13 {word:#x} -> {struct.unpack_from('<I', net, 56)[0]:#x}")
