"""Two whole network files in one, for an engine that plays by the mean of their answers.

  python3 train/second_opinion.py first.nnue second.nnue both.nnue
  MORUMORI_BUNDLE=both.nnue cargo build --release --target-dir target/both

The bundle is for the build alone (build.rs): 64 bytes that begin with MGNB and say
from byte 8 on how long the first file is, then both files as they are. The match
tool downloads one file a side, so it is also how a second opinion is played there
(`gha_match.py dispatch --new-net both.nnue`). Under UCI the option SecondFile
names any other file, or <none>."""
import sys

first, second = (open(path, "rb").read() for path in sys.argv[1:3])
for path, net in zip(sys.argv[1:3], (first, second)):
    if net[:4] != b"MGNA":
        sys.exit(f"{path} is not a network file")
with open(sys.argv[3], "wb") as out:
    out.write(b"MGNB" + bytes(4) + len(first).to_bytes(8, "little") + bytes(48) + first + second)
print(f"{sys.argv[3]}: {len(first)} + {len(second)} bytes")
