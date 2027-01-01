# Training the network

```
mkdir -p data nets
target/release/MoruMori-1 datagen data/gen.bin threads 30 nodes 5000 positions 40000000   # self-play games
uv venv .venv && uv pip install --python .venv/bin/python torch numpy
.venv/bin/python train/train.py --data data/gen.bin --out nets/new.nnue --arch sparse --hidden 1024 \
    --king-buckets 8 --shared-inputs --threats --threat-hidden 192 --pawn-pairs --sparsity 0.01 --qat 0.1 --revive 3 \
    --pin-scale 100
scripts/nets.sh old=nets/MoruMori-1.nnue new=nets/new.nnue                  # which is stronger?
```

The options up to `--pawn-pairs` give the bundled network's shape
(`docs/netformat.md`). Without them the trainer writes the older, smaller
format 2, which needs an engine built for it (below).

`--pin-scale` sets the size of the finished network's numbers, which the
search's margins depend on. The trainer's own default, 170, is measured on a
file of ours that is not in the repository; on games made as above the same
size is about 100. Without either the trainer stops at once.

`datagen` starts each game with a few random moves, then plays with a fixed
node budget per move and records every position where the side to move is
not in check, with the search score and the game result. Always give it a
`positions` limit; creating `<file>.stop` ends a run early. Positions whose
best move is a capture or promotion are marked and left out of training,
and `explore N` (off by default) plays a random move now and then so that
the games reach more unusual positions; such games are marked too and only
their scores are used.

With `leafstart N`, one game in N starts from a position that one of our own
searches evaluated in the games before and that no game went to. Its first
record carries bit 3 of byte 27 without bit 2; `leaf_start` in `train.py`
finds it. All its records are trained on like any others.

With `lines N`, N games in a thousand start not from random moves but from an
opening line that our own search chose move by move (`src/lines.rs`), 12 to 20
plies long, now and then a few more. `<file>.starts` holds the key of the
position each of these games began at (8 bytes, little-endian). One line in
twenty is never played: a key that 20 divides belongs to exams. `lines N exam`
plays only those, so a network can be asked about games from lines it was not
trained on. (A training game may still pass through such a position.) No thread
begins two games alike.

With `until MEN N`, positions are written only while MEN or more men are on the
board; the rest of the game is played with N nodes a move, for the result alone.

With `thin N M`, one position of a game in N, by lot, is searched with the full
budget and trained on; the other moves are played with M nodes and their
positions marked, so that the trainer skips them. More games for the same nodes.

`.github/workflows/selfplay.yml` plays a line of `datagen` on many runners at
once, each with a seed of its own, checks every file (`scripts/selfplay_check.py`)
and hands it back; `scripts/selfplay_fetch.sh RUN_ID DIR` brings them home.

Some drawn endings the search takes for a lead: two knights, or bishops of the
wrong shade with rook pawns, against the bare king. `datagen` writes 0 as
their score, and the trainer reads 0 for them in files made before 2026-12-27
(`train/deadkinds.py`, which needs numpy 2.0 or newer).

`train/train.py` fits the network on an NVIDIA graphics card (it needs CUDA;
several million positions a second), writes it in the engine's integer format and then checks that the
engine reproduces the trainer's integer arithmetic exactly on sample
positions. Several `--data` files are simply combined; the first 2% of each, at
most 500,000 positions (`--held-out`), is kept out of training to measure the
loss on games the network never saw. `HISTORY.md`
records which settings have been tried and how they did.

A network placed at `nets/MoruMori-1.nnue` is built into the binary, and
the binary takes its format and shape (hidden size, king buckets, threat
rows) from that file. To try a network of another shape without replacing the
bundled one, here a small one of format 2:

```
.venv/bin/python train/train.py --data data/gen.bin --out nets/wide.nnue --hidden 512 --engine none
MORUMORI_BUNDLE=nets/wide.nnue cargo build --release --target-dir target/wide
# now that an engine of that shape exists, check it agrees with the trainer:
.venv/bin/python train/train.py --data data/gen.bin --out nets/wide.nnue --hidden 512 \
    --resume nets/wide.pt --epochs 0 --engine target/wide/release/MoruMori-1
scripts/nets.sh current=nets/MoruMori-1.nnue wide=@target/wide/release/MoruMori-1
```

`scripts/nets.sh` plays a round robin at a fixed number of nodes per move,
which is immune to machine load but blind to speed, so a wider network also
has to prove itself on the clock (`scripts/sprt.sh`).
