# Network file format 3: sparse multi-layer network

The format of every release since 0.2.7. Engine: `src/nnue.rs` (accumulators,
shared with format 2) and `src/nnue_sparse.rs` (everything after them).
Trainer: `train/train.py --arch sparse` (`SparseNet`). Since 0.3.3 the bundled
file holds three networks, one for 22 men and more on the board and two for up to 21
men, with a queen and without, joined by `train/join_nets.py` in the lean form ("The
lean form" below): 41,646,560 bytes. In 0.3.2 there were two, for up to 21 men and for
more. Each is 1,024 wide with eight king buckets and threat rows 192 wide
(`docs/threats-v2.md`), with pawn-pair rows of the same width: in the full form
18,203,744 bytes, of which the threat rows are 11.5 MB, the pawn-pair rows 0.3 MB and
the piece rows 6.3 MB.

## Why

Format 2 is `768 x king buckets -> HIDDEN` per side, squared clipped ReLU,
one output per piece-count bucket. At 768 wide its evaluation is mostly the
L2 traffic of the 16-bit input-weight rows plus the arithmetic over the
accumulator (EvalSpeed2, `EXPERIMENTS.md`). Width bought strength until 768
(+18.6 at equal nodes over 512) and then stopped paying on the clock: 1024
was +18 at equal nodes and about 11% slower. (Those wide nets had many dead
units; the first in this format with all of them alive won on the clock,
`n1024` in `EXPERIMENTS.md`.) A deeper head in the old format
(`ArchHead`, December 15) cost about as much as the whole evaluation and lost
at equal compute. Every strong engine of the last two years changed the
format and the trainer together instead; this is our version of that.

## What the others do (read December 16, 2026)

| Engine | Inputs (per side) | FT out | FT weights | After the FT | Head | Out buckets |
|---|---|---|---|---|---|---|
| Stockfish (`nnue_architecture.h`, SFNNv10-ish) | king buckets + threats + pairs | 1024 | i16 (threats i8) | pairwise clipped product, `>> 9`, u8 | sparse L1 -> 32 (`find_nnz`), sqr-CReLU + CReLU, 64 -> 32, (64+64) -> 1, skip from L1 | 192 layer stacks |
| nnue-pytorch | as Stockfish | L1 | i16, scale 127 | pairwise | L1 -> L2 -> 32 -> 1, i8 weights scale 64 | 8 (piece count) |
| bullet `4_multi_layer` | 768 x 10 king buckets, mirrored, factoriser | 1024 | i16, QA 255 | CReLU, pairwise | 16 -> 32 -> 1, L1 i8 QB 64, rest float | 8 |
| Reckless | 768 x 10 king buckets + threats (i8) | 768 | i16 | pairwise, shift 9 | sparse L1 i8 -> 16, float 16 -> 32 -> 1 | 8 |
| Viridithas | 768 + threats + pawn tuples | 1024 | i16 | pairwise | 32 (sparse, i8), float 32x2 -> 32 -> 1 | 8 |
| PlentyChess | 768 x 12 king buckets + threats | 1024 | i16 | pairwise, shift 9 | sparse L1 i8 -> 16, float 16 -> 32 -> 1 | 8 |
| Obsidian | 768 x 13 king buckets | 1536 | i16 | pairwise | sparse L1 i8 (`nnzTable`) -> 16 -> 32 -> 1 | 8 |

Common to all of them: QA 255 for the accumulator, a pairwise product of
the two halves of each side's accumulator (half as many numbers, and a
product is zero whenever either factor is), a first layer of 16 or 32
outputs with 8-bit weights in 64ths that only visits the 4-byte blocks of
its input that are not zero, and a small head. Stockfish keeps every layer
in integers; the Rust engines run the layers after the first in floats.

## Design

```
768 x king buckets (mirrored) --i8 rows, QA 255--> HIDDEN i16 accumulator per side
  -> clamp 0..255 -> a[i] * a[i + HIDDEN/2], rounded / 512 -> HIDDEN/2 bytes, 0..127
  side to move's HIDDEN/2, then the other side's  (HIDDEN bytes)
  -> L1: HIDDEN -> 16, i8 weights in 64ths, only the non-zero 4-byte blocks
  -> [min(127, round(y^2 / 520192)), clamp(round(y / 64), 0, 127)]   (32 bytes)
  -> L2: 32 -> 32, i8 weights in 64ths -> clamp(round(y / 64), 0, 127)
  -> L3: 32 -> 1, i16 weights in 1024ths, + 16 x L1 output 15 (skip)
  -> x out_scale / 2^20 / 127 = centipawns
one L1/L2/L3 per piece-count bucket (8, as in format 2) or as the network's table says
```

Threat rows, where a network has them, add to the first numbers of the same
accumulators before the clamp.

### Castling rights

**A rook that may still castle stands a second time as a pawn of its own colour
on its own square** (idea and form: NetInventor, 2026-12-26). Those piece rows,
own pawns on the first rank of a view and the opponent's on its last, exist in every
file, and no pawn can use them. So there is no new header and no new size. In the
networks up to 0.3.2 they are zero, and those play node for node as before. The network for
22 men and more in 0.3.3 is the first that uses them.

- The row is turned and mirrored with the king and lies in its bucket like any
  other. Threats, pawn pairs, the number of men and the choice of the network
  know nothing of it. With 32 men and four rights a view has 36 piece rows.
- The engine reads them in builds with threat rows. Whether a network has any
  that are not zero is found once, as it is loaded (`Part::castles`); one that has
  none costs no work.
- No move brings a right back, so a move only takes rows away
  (`Position::castling_lost`): both of a side whose king goes, that of a rook that
  goes, that of a rook that is taken. The board does not show it, so the refresh
  cache keeps the rooks beside its board (`Cached::rooks`).
- In Chess960 it is the square of the rook that has the right.
- A row of training data says it in byte 26: bits 0 and 1 are the result, bit 2 (4)
  says that the rights are known, bits 4 to 7 are the rights in the engine's order
  (White towards h, White towards a, Black towards h, Black towards a). Files of
  games made with the generator of `data/frc` (from v032 on) have them in bits 4
  to 7 of byte 27; `train.py` moves them. Where a row does not say, a king on e1
  or e8 with a rook in the corner counts as a right.
- `train.py --no-rights` trains without the rows and sets them to zero: the control
  for a run on the same data.
- `train/join_nets.py` sets rows to zero that no training touched, for a refill of dead
  pairs leaves 1 or 2 of 255 in them, and the engine would read that as rights: always
  the 16 for pawns that nothing asks, and the four corners and the 12 between them if
  their largest weight is under 8. It says for each network whether it sees the rights.
  Whoever puts another fact into those 16 rows has to take them out there.

Choices and reasons:

- **8-bit input weights at the old scale (QA 255).** Halves the bytes per
  row, the L2 traffic that bounds the update. At 255ths, 0.34% of the 768
  network's weights exceeded 127 (EvalSpeed2), so training clips them to
  127/255 (`FT_CLIP_8`) instead of quantising coarser. The accumulator stays
  16 bits and the update, refresh cache and lazy bookkeeping are the same
  code as format 2 (`Weight` is `i8` instead of `i16`). The others keep
  16-bit rows; we can afford 8 because our weights were already that small.
- **Pairwise CReLU product** (every engine above). Rounded (`mulhrs` on
  AVX2, `vrshr` on NEON) rather than truncated, so the integer value is
  unbiased against the float the trainer uses.
- **Sparse L1 over non-zero 4-byte blocks.** A block's index goes into a
  list while the products are made (AVX2: `cmpgt` + `movemask` + a 256-entry
  table, as Stockfish's `find_nnz` and Obsidian's `nnzTable`; NEON: `vtst`
  and a 4-bit mask). L1 then does one broadcast and two `vpdpbusd` per
  listed block (with AVX-VNNI; `maddubs` + `madd` without VNNI, safe
  because every input byte is at most 127; NEON `sdot` with dotprod, else
  `smull` + pairwise adds), four blocks at a time into eight sums because a
  multiply-add waits five cycles for its sum. Processors with AVX-512
  (VBMI, VBMI2, VNNI, BITALG; `build.rs` names them) have kernels of their
  own when a network with threat rows is bundled. The trainer reorders the
  hidden numbers at export so that numbers that are zero together share a
  block (`permute_for_sparsity`, the idea of Stockfish's `ftperm.py`): the
  function is unchanged, the share of blocks to visit falls.
- **Head 16 -> 32 -> 1 with squared and plain clipped activations, and a
  skip from L1 to the output** (Stockfish's shape at our size). All integer,
  so every machine and every code path computes the same number and the
  bench node count does not depend on the CPU, as in format 2. Integer
  units: activations in 127ths, L1/L2 weights in 64ths (sums in 8128ths),
  L3 weights in 1024ths (output in 127 x 1024ths); the skip term is L1's
  last output times 16. The squared activation divides by 520192 = 8128 x
  64 exactly, so the float model's scales are all exactly 1.
- **Output size** (`--pin-scale`) is a multiplier in the header (word 12:
  centipawns per unit in 1024ths) rather than folded into weights, so pinning
  does not touch the 8-bit layers.
- **Quantisation-aware training** (`--qat FRACTION`): for the last part of
  the run the head computes with its weights and activations rounded as the
  engine rounds them (straight-through gradient). The input weights are
  already clipped to their range and their rounding is small.
- **Width.** See the measurements: the first layer's cost is the number of
  non-zero blocks, and the accumulator's is the width.

## King buckets and threats

- King buckets: as in format 2 (header bytes 20..52, `Unpacker`,
  `sparse_rows.py` in the trainer), only the row type is 8 bits, and each
  network of a file has its own.
- Threat inputs (`docs/threats-v2.md`): 59,808 features per view, each with a
  row of 8-bit weights that is summed into the same 16-bit accumulator as the
  piece rows. A row reaches only the first K numbers of the accumulator (192
  of 1,024 in the bundled network), so the layers after it do not change.
  Header word 13 says that a file has threat rows, word 14 how wide they are;
  they follow the format-3 body.

### The squares about the kings, and material

A network may have two more sets of rows, as wide as the threat rows and added
into the same numbers (idea and form: NextRun, 27 December 2026, trained with
`--ring 2 --material`). Bit 14 of its header word 13 says so; the 6,993 rows follow
its pawn-pair rows, which it must have. A file without them is what it was, and in
one file some networks may have them and others not ("Who answers"). The view is
that of the threats: turned round for Black, mirrored when the viewer's king is on
files e to h, no king buckets. In this order:

- **Material, 5,184 rows and 81.** A side's pieces have one of 72 kinds: 2 x (3 x (4 x
  knights + bishops) + rooks) + queens. Knights and rooks count up to 2 and queens
  up to 1, more as that many; bishops is 1 for one on a light square of the view, 2 for one
  on a dark square, 3 for both, 0 for none. The square a1 of the view is dark; turning
  the board round for Black changes every shade, mirroring it changes it once more. One row
  is active, 72 x own kind + the opponent's. Then one for the pawns, 9 x own number +
  the opponent's. So every view has exactly two of these rows.
- **The squares about the kings, 1,728 rows.** Of the five by five squares about each king,
  its own left out and only those on the board, each that the other side attacks has one
  row active: 36 x (24 x whose king + square) + 9 x how + 3 x guards + man.
  - whose king: 0 the viewer's, 1 the opponent's.
  - square: 0 to 23, from two ranks behind the king to two ahead of it, ahead
    being away from that king's own first rank, and in a rank from two files
    towards the a-file of the view to two towards its h-file.
  - how: 1 if a queen of the other side is among the attackers, and 2 more if there
    are at least two attackers. Its king counts as one.
  - guards: how many of the king's own side attack the square too, 0, 1, or 2 for
    more; the king does not count.
  - man: 0 if the square is empty, 1 if a man of the king's side stands there, 2 if one
    of the other's.

  A man attacks what it could take: a pawn its two squares ahead, whether anything is
  there or not, a slider up to the first man on the line, that one's square included.
  Pins, whose move it is and en passant do not matter. At most 48 are active.

The engine's side is `src/kings.rs`, the integer check's `train/kings.py`; the trainer's
own is `ring.py` (form 2) and `material.py` beside the copy of `train.py` that trains them.

## Who answers

A file may hold several networks of one shape, one whole network behind the
other. Which of them a board asks, and with which of its output layers it
answers, stands in tables. If bit 12 of header word 13 is set, a table of 64
bytes stands between a network's header and its weights. Every network of a file
has one or none has.

| Byte | Meaning |
|---|---|
| 0 | version of the table, 1 or 2 |
| 1 | networks in the file, the same in every table |
| 2, 3 | least and most men this network answers for, both included |
| 4 | heavy pieces: 0 any, 1 only with a queen on the board, 2 only without, 3 only without queen and rook, 4 only without a queen and with a rook |
| 5-7 | zero |
| 8-40 | the output layers for each number of men, 0 to 32 |
| 41-43 | zero |
| 44-47 | the bytes of this network in the file: always in the lean form (below); else where the networks differ in length, because some have the rows about the kings and others not; else zero |
| 48-63 | zero |

- "With a queen" means at least one, no matter whose, and so for rooks.
- Exactly one network answers for each number of men from 2 to 32, on each of
  the three kinds of board (a queen; a rook alone; neither). `build.rs` and the loader refuse any other file. The order of
  the networks means nothing.
- In version 2 the low four bits of bytes 8 to 40 are the output layers for a
  board without a queen, the high four bits those for a board with one. In
  version 1 the byte counts for both. Any other version is refused, and so is a
  number of output layers that the network does not have. What writes a file
  uses version 1 wherever it can say it.
- Without a table the output layers are (men - 2) / 4, and the borders between
  the networks are the least men of the second, third and fourth, in bits 16-20,
  21-25 and 26-30 of word 13 of the first header, 0 for none. A file with tables
  has zeros there.

The king bucket of a square stands in each network's own header, bytes 20 to 51
(a1, b1, c1, d1, a2, ...; the king of files e to h is mirrored, Black's board
turned round), so the networks of a file may differ in it too.

In the engine `src/answers.rs` reads all this, for `build.rs` and for the
loader. A file that is cut off or too long ends the build. A program that reads
its network from beside it (consoles, the hosted build) compares every header
and table with those it was built for. The build knows which network each board asks (`ANSWERS`). A file with
other borders is refused at run time, unless each of its networks takes whole
places of the build's: a build for three networks also plays a file with one, or
with the two that they were made from. Two things follow for the accumulators
(`src/nnue_threats.rs`):

- Queens and rooks come back by promotion, men do not. So the network can change back
  inside a line, and without a capture. `push_threats` marks a ply where the
  network after the move is another than before it.
- A king move that keeps its side of the board can change the bucket in one
  network and not in the other. So `step` asks the network that takes the step.
  A change of side means a rebuild in all of them.

`train/join_nets.py` joins networks. `train/own_drawers.py` gives a finished
network, or the weights that a last stage starts from, other output layers by
copying: the network says what it said until it is trained on. In the trainer
the maps are the tensor `maps` of the weights, and `train.py --resume` takes
them from there.

### The lean form: without the rows that no board can ask

Bit 13 of word 13, only together with bit 12 and with threat rows, says that a
network leaves out the rows of weights that no board can ask of it. All others follow
each other in their usual order. Such networks differ in length, so each table says
its own. All networks of a file have the form or none has. Programs that do not know
the bit refuse the file: every reader so far demanded that it is zero.

What is left out follows from the rules of chess and from the boards that the
table gives the network, never from the weights. So a later network of the same
shape and the same boards always fits, and has the same size.

- **Piece rows** (rows as in the full form: king bucket x 768 + 384 for the
  opponent's + 64 x type + square, as the view sees them):
  - the own king on files e to h (a view is mirrored so that it stands on a to d)
    and on squares that the header gives to another bucket: 480 of 6,144;
  - both sides' queens in a network that answers only for boards without one, both
    sides' rooks in one that answers only for boards without them: 128 for each
    bucket.
  - **The pawns on the first and the last rank stay, in every network**: castling
    rights stand in four of these 32 rows of a bucket, and the other 28 are kept
    free for facts to come.
- **Threat rows** (`docs/threats-v2.md`):
  - of two pieces of one type that attack each other the one on the lower square
    counts, so the rows for a target of the attacker's type on a lower square than
    the attacker's: 6,496 of 59,808;
  - targets that are pawns on the first or the last rank: 2,896;
  - every row with a queen, or a rook, as attacker or target in a network that has
    no such boards.
- **Material rows**, in a network that has them: those with a queen, or a rook, for boards
  without any. Of 5,184 there stay 1,296 without queens, 144 without both.
- **Pawn-pair rows, the rows about the kings, biases and layers** all stay.

| Network for | piece rows | threat rows | bytes |
|---|---|---|---|
| any boards, or those with a queen | 5,664 | 50,416 | 15,909,024 |
| boards without a queen | 4,640 | 24,208 | 9,828,512 |
| boards without queen and rook | 3,616 | 8,640 | 5,790,880 |

(with the table; in the full form 18,203,808). A file of three, for up to 21 men
with and without a queen and for 22 and more, has 41,646,560 bytes instead of
54,611,424. With material and the squares about the kings a network has 1,342,656 bytes
more, one for boards without a queen 596,160. What the engine says does not change by a point, nor does what it needs
in memory: there the missing rows are zeros, for the layout of the rows is part of
the speed.

`train.py` and `train/join_nets.py` write the full form, the latter with `--lean` this
one, after it has cleared the rows that no training touched. `train/lean_file.py IN OUT`
makes the lean one of it, reads that back and compares, and with `--engine` and
`--records` asks a build for both files about 100,000 boards; `--full` goes back.
The rule stands in `src/threats.rs` (`asked_squares`) and `src/nnue.rs`
(`piece_asked`), in `train/lean_file.py` and in `galaxy/src/net.js`. A build takes
both forms, whichever it was made with. Only the programs that read their network from
beside them (consoles, the hosted build) want exactly the file they were built for.

**For later: an entropy coder.** Measured on the file of three networks and not built:
rANS with tables of 12 bits, for each part of a file its own and for the rows by
kind of feature, makes 22,674,542 bytes of it (two networks 16,461,593, one 8,376,225; tables
of 11 bits: 22,833,568). gzip -9 makes 27.4 MB of the full form and 26.4 MB of the
lean one, so whoever loads a packed file gains little from the lean form alone.
Unpacking took 0.25 s on one thread of an Apple M-series processor and 0.07 s with a
thread for each network, against 0.10 s for a whole start of the engine with three.

## File format 3

64-byte header as format 2 (`MGNA`, version 3, `HIDDEN`, input buckets,
output buckets, king bucket map, word 12 = output scale in 1024ths of a
centipawn per unit; the high 16 bits of word 3 hold the first layer's
width L1, 16 or 32, 0 meaning 16; `train.py --l1`; word 13 = 2 if threat rows
follow, else 0; word 14 = their width K, a multiple of 64, 0 meaning
`HIDDEN`; bit 8 of word 13 is set if pawn-pair rows follow the threat rows,
bits 9-11 are their rank distance R, 0 meaning 5, bit 14 if the rows of "The squares about
the kings, and material" follow those; bits 12, 13 and 16-30: the
section above), then, if bit 12 is set, the table, then: input weights
`i8 [buckets x 768][HIDDEN]`, biases `i16 [HIDDEN]`, and for each output
bucket: L1 weights `i8 [L1][HIDDEN]`, L1 biases `i32 [L1]`, L2 weights
`i8 [32][2 L1]`, L2 biases
`i32 [32]`, L3 weights `i16 [32]`, L3 bias `i32`; then the threat rows
`i8 [59,808][K]`; the pawn-pair rows `i8 [1,488][K]` (fewer for R below
5, `docs/threats-v2.md`); last, material and the squares about the kings `i8 [6,993][K]`. The engine rearranges L1 and L2 into blocks of four inputs
at load. `build.rs` compiles for the format of the bundled network (cfg
`sparse_net`, and `threats` with threat rows); format 2 is untouched.

## Measurements

See `EXPERIMENTS.md` ("Network file format 3").
