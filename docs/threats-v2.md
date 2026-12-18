# Threat inputs, version 2

Branch `inputs/threats-v2`. Stage 1 of threat inputs done the way the engines
where they paid do them: the design, and the engine side built behind
`--features threats` with its speed measured. No network has been trained
for it; the threat rows are pseudo-random (see "Status" at the end).

Background: `docs/research/2026-12-17-architecture-gaps.md` (table in
section 0, "What our threat attempts did differently" in section 1); our
earlier attempts are on `origin/experiment/threat-states`
(`docs/threat-inputs.md`, `EXPERIMENTS.md`: Threat inputs, Lazy threat
changes, Piece states).

## Against our earlier attempts

| | Set 1 (`--threats`, 2026-12-16) | Set 2 | Piece states (set 3) | v2 (this) |
|---|---|---|---|---|
| Inputs | 75,040 pairs: every attacker incl. king, every non-king target, pawns on everything | set 1 without pawn targets | 4 x 768 per bucket (attacked / defended per piece) | 59,808 pairs, pruned set (below) |
| Accumulator | second accumulator, int8 rows | same | one, int16 rows | one, int8 rows in the int16 piece accumulator |
| Work at a move | every change and its features for both views, rows prefetched | same | attack maps per node | raw changes only (4 bytes each); features per view only when that view is evaluated |
| King move | rebuild of the threat part on a mirror change | same | refresh on any bucket change | refresh only on a mirror change; inside a half, old - old piece part + new piece part + changes |
| Width | 256 (768 estimated) | 256 | 256 and 768 | 768 measured, 512 and 384 measured for speed |
| Speed, plain = 1 | 0.47-0.51 at 256; about 0.37 (nimue E-core) and 0.44 (M2) at 768 | 0.61 at 256 | 0.75-0.80 at 256, 0.667 at 768 | 0.61 at 768 (ARM and x86) |
| Judged at | 10+0.1 node clock | same | same | not yet; to be judged at 60+0.6 |

What the earlier attempts taught and v2 keeps: pawn targets carry much of
the value (set 2 halved the fixed-node gain), so v2 keeps pawns as targets
but through the narrow pruned set; the lazy walk-back version of set 1 lost
its prefetch and gained nothing, so v2 records changes at the move, cheaply,
and indexes lazily (the part Reckless does that we did not).

## Feature set

A threat is (attacker, its square, target, its square) where the target
stands on a square the attacker reaches; a slider reaches up to and
including the first piece on each line (no x-rays). Kings are neither
attackers nor targets. Which target types each attacker type may have:

| Attacker | Targets (either colour) | Per colour of target |
|---|---|---|
| pawn | knight, rook | 2 |
| knight | pawn, knight, bishop, rook, queen | 5 |
| bishop | pawn, knight, bishop, rook | 4 |
| rook | pawn, knight, bishop, rook | 4 |
| queen | pawn, knight, bishop, rook, queen | 5 |

Pawn against pawn is left to the pawn-pair family (below). Bishops and rooks
do not target queens.

**Seen from a side.** Each side has its own view, as for the piece inputs:
squares are flipped vertically for Black (`sq ^ 56`) and mirrored
horizontally when that side's king stands on files e-h in its own view
(`sq ^ 7`). Pieces are "own" or "the opponent's". Threats have no king
buckets: only the mirror matters. Combined, `flip = 56 * side ^ (7 if
mirrored)` and every square of a feature is `sq ^ flip`.

**Numbering (ours).** Let `a` be the attacker as the view sees it, 0-9 (own
pawn, knight, bishop, rook, queen, then the opponent's), `t` the target the
same way, `kind(a)` its reach on an empty board in the view's orientation:
own pawn (two diagonal steps up, from ranks 2-7 only), opponent's pawn
(down), knight, bishop, rook, queen. `reach[k][sq]` is that set of squares
and `before[k][sq]` the total size of `reach[k]` over all squares below
`sq`. The pairs `(a, t)` that are features are numbered in order (attacker
first, then target), each pair owning a block of `before[kind(a)][64]`
slots starting at `base[a][t]`. Then

    index = base[a][t] + before[kind(a)][from'] + |reach[kind(a)][from'] ∩ {squares < to'}|

with `from' = from ^ flip`, `to' = to ^ flip`. Block sizes: pawn 84, knight
336, bishop 560, rook 896, queen 1,456. Count per view, own and
opponent's attackers alike (2 attacker colours x target kinds of both colours x block): pawns 2 x 4
x 84 = 672, knights 2 x 10 x 336 = 6,720, bishops 2 x 8 x 560 = 8,960,
rooks 2 x 8 x 896 = 14,336, queens 2 x 10 x 1,456 = 29,120: **59,808 features** (`threats::FEATURES`, checked at
compile time; the numbering is dense and one-to-one,
`threats::tests::numbering_is_dense_and_unique`).

**Pairs that always fire together.** Two pieces of one type attack each
other or neither (knight-knight, bishop-bishop, rook-rook, queen-queen,
either colours). Of the two features only the one whose attacker stands on
the lower square of the view (`from' < to'`) counts. The other slot of
each such pair never fires: 6,496 slots, so 53,312 features can fire per
view (the test counts them). Keeping the dense numbering costs 6,496 unused
rows (5 MB at 768 wide) and keeps the formula one lookup shorter; a
compacted numbering is possible later if table size matters.

**Pawn pairs (designed, not built).** A separate family: two pawns (any
colours) on squares `a' < b'` of the view, ranks 2-7, at most one file
apart. 372 square pairs x 4 colour combinations = 1,488 features per view,
with their own int8 rows in the same accumulator. They change only when a
pawn appears, disappears or moves (pawn moves, captures of pawns,
promotions, en passant), so the change list of a move is the pairs of each
such pawn with the pawns on its file and the two next to it: a scan of
three file masks. The delta format below has room for them (a pair is an
"attacker" pawn and a "target" pawn), and the per-view indexing can tell
them apart by the piece codes.

## Change records

`threats::Delta`, 4 bytes, the same for both views:

| Bits | Field |
|---|---|
| 0-5 | attacker's square (absolute) |
| 8-13 | target's square |
| 16-19 | target piece code (colour x 6 + type, as `Position::board`) |
| 20-23 | attacker piece code |
| 31 | 1 = the threat appeared, 0 = it disappeared |

A ply's list holds at most 108 changes (`MAX_DELTAS` = 112): a step that
puts or takes one piece changes at most 8 of its own threats, 20 on it (4
pawns, 8 knights, 8 sliders) and 8 seen through its square; en passant is
three such steps. Only pairs that are features in some view are recorded
(the eligibility above does not depend on the view); the mutual-pair rule
does, so it is applied when indexing.

## Finding the changes of a move

`threats::record(prev, mv)` runs at every `Accumulators::push` (the search
already calls it for every move made, null moves excepted). It copies the
board (pieces, colours, mailbox) and takes the move apart into steps, each
reading the board as it is at that moment:

- **put / take a piece on an empty square** (`Board::step`): with the
  slider reach from the square (`r`, `b`, one rook and one bishop lookup
  for the current occupancy):
  - the piece's own threats: its reach (pawn diagonals, knight jumps, `b`,
    `r` or both) on pieces of the types it may target;
  - threats on it: knights a knight's jump away, pawns of either colour on
    the squares that attack it (only if it is a knight or rook), bishops
    and queens in `b`, rooks and queens in `r` (bishops and rooks only if
    it is not a queen);
  - lines through the square: every slider in `b` / `r` of the right type
    sees, beyond the square, the first piece of `reach(sq) ∩ line(slider,
    sq)`; that threat exists exactly when the square is empty, so putting
    the piece removes it and taking it away adds it (if eligible).
  - a king has no threats of its own and none on it; only the lines through
    its square are scanned.
- **replace a piece** (`Board::replace`, captures): the occupancy does not
  change, so no line opens or closes: the old piece's own threats and the
  threats on it go, the new piece's come.

Per move: quiet `take(from)`, `put(to)`; capture `take(from)`,
`replace(captured -> piece, to)`; promotion the same with the promoted
piece; en passant `take(from)`, `take(captured pawn)`, `put(to)`; castling
`take(king)`, `take(rook)`, `put(king)`, `put(rook)`. Discovered attacks
through the vacated square come from the `take` step, blocked ones through
the occupied square from the `put` step. A threat may appear and disappear
within one move (a capture by a piece with a slider behind it: the slider
first sees the captured piece, then the capturer replaces it); about 4% of
the changes cancel that way in random play and are left in.

Tested against full lists (`threats::tests::deltas_match_lists`: 57,408
moves of random play from ten positions with castling, en passant,
promotions and king moves favoured; the set kept from the changes equals
the set listed from scratch after every move, never a double addition or
removal). Bench: 6.8 changes per move.

Tried and dropped: finding everything from the four lines through the
square (nearest piece each way from 8 direction masks, both directions
paired for the discovered threats), the form the research calls "all
threats through a changed square from the rays through it". Plain bitboard
code with branches per neighbour was slower than two slider lookups:
-5% nps on ARM, -11% on x86. The vector form PlentyChess, Stormphrax and
Caissa use (gather the 64 squares around the changed square into one byte
vector ordered by line and distance with a byte permute, then mask) is the
remaining candidate for this part.

## When a view is brought up to date

The per-ply entry (`nnue::Entry`) keeps, in the threat build, the change
list, both kings' squares after the move, a "bucket changed" flag per side
and, for such a move, the board before and after it.

- **At evaluation**, for each view that is not computed at this ply, walk
  back to the nearest computed ancestor. If a mirror change of that side
  lies on the way, rebuild (below). Otherwise compute every ply on the way
  from its parent (siblings reuse them): turn the ply's changes into this
  view's features (`threats::index`, without branches: a duplicate of a
  mutual pair gets a valid but skipped slot), add the ply's 1-2 added and
  1-2 removed piece rows, and apply all of them in one pass. The last ply
  is fused with the pairwise products the first layer reads.
- **Bucket change inside a half** (the king moves between king buckets but
  not across the d/e line): the threat part stays valid. new = old - (piece
  part of the old board in the old bucket) + (piece part of the new board in
  the new bucket) + the move's threat changes, both piece parts from the
  refresh cache. Bench: 48k such steps against 15k refreshes. Turning them
  into refreshes instead cost 1.5% nps.
- **Mirror change** (or the root): rebuild = the refresh cache's piece part
  for this orientation (as before: only the pieces that differ from the
  cached board) plus every active threat of the board (15-17 rows on
  average). 1% of evaluated views.
- Null move: no changes; kings' squares copied.

**One accumulator.** The threat rows are added into the piece
accumulator. The refresh cache keeps piece-only sums (it holds a board, and
a threat part cannot be brought in line with a board cheaply); everything
on the stack is piece + threat. Integer sums wrap (int16); the trained
network must keep `bias + 32 piece rows + active threat rows` inside int16
(see Trainer).

**Rows in memory.** 59,808 x HIDDEN int8 = 46 MB at 768 wide, after the
format-3 head in the `Network` struct (on Linux on 2 MiB pages like the
rest). On AVX2 every input row is stored with the middle 8-byte quarters of
every 32 bytes swapped (`sparse::stored`, the same order as `slot` gives
the first layer), so two rows can be added as one interleaved pair.

**The arithmetic of a ply** (`nnue_sparse.rs`, threat build): the
accumulator is processed a tile at a time (128 values, or 64 from each half
when fused with the products) held in registers while every row is added,
so the loops over rows run once per tile. Rows go in pairs: NEON widens the
sum or difference of two byte rows in one instruction (`vaddl`/`vsubl`);
AVX2 interleaves the bytes of two rows and sums them with a multiply-add
against ones (one shuffle per pair per 32 bytes instead of one per row per
16 bytes; the shuffle port limits this loop on x86), a lone row paired
with a row of zeros.

## Trainer (`train.py --threats`, stage 2)

`train/train.py` is the one of `experiment/labeller` (dd912b6: score
input, teachers, up to 16 king buckets) plus `--threats` for `--arch
sparse`. No data change: the 32-byte records hold the whole board.

- `train/threats.py` has the tables and index formula of the engine,
  written again in Python, a plain enumeration (`features`, used by
  `integer_eval_sparse`) and `Finder`, the batched search on the GPU with
  fixed shapes (it compiles and records with the step): per piece the
  first piece on each of the 8 lines (a cumulative sum over 7 squares
  along each), the 8 knight squares and the 2 pawn squares, 18 candidates;
  which are threats follows from the attacker's and the target's types.
  Each view's features are packed into `--threat-width` (96) slots padded
  with an index that has a zero row; positions with more would be cut (the
  trainer reports how many held-out ones have more; on random boards the
  most seen was 79). The first 2,000 held-out positions are checked
  against the plain enumeration at every start; the plain enumeration was
  checked against the engine's `threats::active` on 1,356 random views.
- `Unpacker` gives each side's inputs as (piece indices, threat indices);
  `accumulate` adds `gather_sum(th_w, threats)` to the piece sum before
  the pairwise product. A network without threat rows (a teacher such as
  `v-lab2048.pt`) reads only the piece part of the same inputs, so the
  teacher path is unchanged.
- Threat rows start at zero, are int8 in 255ths like the piece rows,
  take part in the sparsity permutation, and are clipped to 100/255: a
  view has at most 240 threats (30 pieces that are not kings, 8 each), so
  bias + 32 x 127 + 256 x 100 stays inside int16. The export asserts the
  exact worst case per hidden number (bias + its 32 largest piece weights
  + its 256 largest threat weights), and the engine checks the same when
  it loads a file.
- File: format 3, header word 13 = 2, the threat rows (59,808 x HIDDEN
  bytes, plain order) after the heads. `build.rs` reads the word and sets
  `cfg(threats)`; a plain build refuses such a file, a threat build a
  file without them (unless built with `--features threats`, where a file
  without rows gets made-up ones for speed tests, as in stage 1).


## Stage 2 results (2026-12-17)

**Exactness.** On vivien (RTX 3070 Ti), a tiny run (one file, `--epochs 0.1`,
768 wide, 4 king buckets with a shared part, `v-lab2048` teacher at weight 1.0,
QAT, sparsity) and the pilot both end with "engine reproduces the network
exactly on 200 positions"; the GPU's threat features equal the plain
enumeration on the first 2,000 held-out positions at each start; no held-out
position had more than 96 threats for a side.

**Pilot `v-thr-lab100`**: v-lab100's recipe exactly (`--arch sparse --hidden
768 --king-buckets 4 --shared-inputs --qat 0.1 --sparsity 0.01 --epochs 8
--wdl 0.1 --teacher v-lab2048.pt --teacher-weight 1.0`, the three
vivien-n1250 files, `--chunk 40000000 --checkpoint-minutes 10 --seed 1`, the
same pin file) plus `--threats`. Nothing else changed; chunk 40M fitted (7.4
of 8 GB).

| | v-lab100 | v-thr-lab100 |
|---|---|---|
| held-out loss | 0.003875 | 0.003780 (-2.5%) |
| error against the score | 0.003620 | 0.003560 (-1.7%) |
| error against the result | 0.074496 | 0.074406 |
| error against the teacher | 0.003294 | 0.003103 (-5.8%) |
| last training loss (against the teacher's target) | 0.005581 | 0.004943 |
| rounding error, mean / worst | 6.91 / 35.1 cp | 6.12 / 30.1 cp |
| blocks not zero after permutation | 0.312 | 0.273 |
| file | 2.5 MB | 48.4 MB |
| bench nodes | 1,137,055 | 1,019,208 |

**Trainer speed** (vivien, `taskset -c 15`, compiled and recorded step):
plain 1.71-1.78M positions/s, threats 0.70M at the start and 0.56-0.57M for
most of the run (2 h 57 min against 57 min for v-lab100). The threat
search (18 candidates x 32 pieces x 2 views per position, in int64) and the
59,808-row scatter of the gradient are the new cost; neither was optimised.

**Engine speed with the real networks**, bench, 7 alternating runs, medians:

| Machine | v-lab100 | v-thr-lab100 | Ratio |
|---|---|---|---|
| Mac (ARM) | 3.854M (3.59-3.91M) | 2.338M (1.90-2.42M) | 0.606 |
| nimue (`taskset -c 15 nice`, load average 35) | 1.358M (1.23-1.39M) | 0.873M (0.77-0.89M) | 0.642 |

(The tiny pair on nimue at load 25: 2.048M against 1.307M, 0.638.) Not
yet measured: strength. The decision belongs to games at 60+0.6, or the
node clock at each build's own rate, against v-lab100.

Build an engine for the network:

    MORUMORI_BUNDLE=nets/v-thr-lab100.nnue cargo build --release --target-dir target/thr
    target/thr/release/MoruMori-1 bench    # 1019208 nodes

Files: nimue `~/Documents/dev/chess-engine/nets/v-thr-lab100.{nnue,pt}`;
vivien `/root/thr2/runs/`, logs `/root/thr2/v-thr-lab100.log`,
`/root/thr2/stage.log`, script `/root/thr2/stage.sh`. vivien cannot ssh to
nimue (nimue's sshd listens on 2222, its firewall admits only 22, vivien has
no key); copy by pulling from nimue (`scp vivien:...`).

## Deliberately left out

- **King buckets for threats, king attackers / targets, x-rays**: as every
  engine above; Reckless measured the king removal as neutral, Monty found
  x-rays a loss.
- **Pawn pairs**: designed above, not built (the task allows it; they cost
  SF 3.5% nps and paid +1 to +2 at LTC only on top of threats).
- **Prefetching threat rows**: on the M-series a table squeezed to 1,024
  rows (all in cache) was only 1-3% faster; on nimue 3.6%. Memory is not
  where the time goes yet. Indices exist only at evaluation, so a prefetch
  would have to come from the index pass itself.
- **Both views in one pass**, **SIMD change finding**, **AVX-512**: later.
- **Compacting the 6,496 never-firing slots**: table size only.

## Speed

`bench` (depth 13, 24 positions), format-3 bundle `qs768kb4.nnue` for the
piece part in both builds. "Zero rows" (`MORUMORI_THREAT_ROWS=zero`)
writes zeros into every threat row: the threat build then searches exactly
the plain tree (1,085,982 nodes, a check of the bookkeeping) with the same
memory traffic, which is the fairest speed comparison; with the
pseudo-random rows the tree differs (1,524,584 nodes). Runs alternate
between the binaries; medians of 7.

| Machine | Build | Median nps | Min - max | Ratio |
|---|---|---|---|---|
| Mac (ARM, M-series), 768 | plain format 3 | 3.963M | 3.572 - 4.083M | 1 |
| | threats, random rows | 2.409M | 2.367 - 2.447M | **0.608** |
| | threats, zero rows | 2.424M | 2.239 - 2.446M | 0.612 |
| nimue (i9-13900K, `taskset -c 15 nice`, load average 26), 768 | plain format 3 | 2.088M | 2.022 - 2.109M | 1 |
| | threats, random rows | 1.268M | 1.228 - 1.274M | **0.607** |
| | threats, zero rows | 1.270M | 1.261 - 1.282M | 0.608 |

Narrower first layers (the 768 network cut to its first 256 / 192 pairs
of neurons, so the trees differ by width; zero threat rows, ratios to plain
768). The Mac was noisy during this run (spread up to 40%).

| Width | Plain, ARM | Threats, ARM | Plain, x86 | Threats, x86 |
|---|---|---|---|---|
| 768 | 1 | 0.63 | 1 | 0.61 |
| 512 | 0.99 | 0.63 | 1.00 | 0.63 |
| 384 | 1.01 | 0.69 | 1.03 | 0.67 |

Cutting the width buys little here: our plain evaluation is a small part of
a node (the plain build barely gets faster when narrowed), and most of the
threat cost is per row and per change, not per accumulator value.

Counts (bench, `--features threat-stats`, zero rows / random rows):

| | zero rows | random rows |
|---|---|---|
| threat changes recorded per move | 6.74 | 6.80 |
| plies brought up per updated view | 1.26 | 1.24 |
| threat rows per updated view | 8.15 | 8.04 |
| piece rows per updated view | 2.93 | 2.87 |
| evaluated views needing a refresh | 1.39% (17.2 threat rows each) | 0.95% (14.7) |
| bucket changes kept (no refresh) | 36,162 | 47,978 |

So an evaluation applies about 2 x 11 rows where the plain build applies
about 2 x 3.

**Where the time goes** (diagnostic builds, zero rows, same tree, before
the last two speed-ups; ns per node). Mac: plain 253; threat build with no
changes recorded and no threat rows 285; with changes and indices but no
rows 320; complete 415. nimue: 476 / 522 / 624 / 818. On nimue `perf`
(threat build with the hot functions kept out of line): row application
35%, change finding 7.6%, indexing and row lists 8.3%, output layers 7%.

### Attempts (each against the build before it, same tree, medians)

| Attempt | Mac | nimue | Kept |
|---|---|---|---|
| First complete version | 1.67-1.74M (0.42-0.44) | | |
| Do not zero a 1.5 KB scratch accumulator per ply (only the bucket-change path needs it) | without threat work 2.85 -> 3.15M | | yes |
| Rows added 16 values at a time with SIMD instead of a scalar tile copy | 1.83 -> 1.95M (+6%) | | yes |
| NEON: rows in pairs (`vsubl`/`vaddl`) | 1.95 -> 2.04M (+4.5%) | | yes |
| Register tiles (rows loop once per tile), fused with the products | 2.18 -> 2.43M (+11.6%) | 1.03 -> 1.22M (+19%) | yes |
| Feature lists without branches | 2.40 -> 2.47M (+2.7%) | | yes |
| AVX2: interleaved row pairs with multiply-add | | 1.223 -> 1.272M (+4%) | yes |
| Changes from the four lines through the square (8 direction masks) | 2.07 -> 1.96M (-5%) | 1.258 -> 1.125M (-11%) | no |
| Refresh on every bucket change instead of keeping the threat part | 2.06 -> 2.03M (-1.5%) | | no (kept the SF form) |
| Diagnostic: all threat rows folded into 1,024 (cache-resident) | +1-3% | +3.6% | diagnostic only |

The target of 0.80 is not reached: 0.61 on both machines. What is left, by
size: the rows themselves (about 2 x 8 threat rows per evaluation; at
768 x 1 byte each that is now near the load throughput of both cores), the
change finding at every move (7-8%), the indexing (8%), and about 5-9% of
bookkeeping that exists even with no threats (row lists of variable length
where the plain build has fixed ones, the threat enumeration at refreshes,
the two cache syncs of a kept bucket change).

## Speed work, 2026-12-18 (branch `speed/thr-infer`)

Network `v-thr-lab100` against `v-lab100`; every build searched bench
1,019,208 nodes and gave the same `eval` on 8,238 positions. One change
held: rows read as one stream (below). Everything else tried was neutral or
slower, and the reason is in the two tables that follow.

**Where the time goes.** `scripts/profsplit.py` (samply + atos, by chain of
inlined functions; Mac, bench 16): search and the rest 37%, row add/sub
25%, accumulator load/store and products 10%, change finding 7.5%, output
layers 7%, indexing and row lists 6%, refresh and bucket changes 4%, rest
of evaluate 2%, push 1%. A profile overstates what removing a part gains,
so the parts were also switched off one at a time in a build whose threat
rows are zeros (`--features threats`, `MORUMORI_THREAT_ROWS=zero`, plain
network: the same tree, 1,137,055 nodes, whatever is switched off):

| Per node | Mac M3, ns | nimue E-core, cycles (instructions) |
|---|---|---|
| plain build | 251 | 1942 (3150) |
| threat build with no change finding, no indexing, no threat rows, bucket changes as plain refreshes | 274 (+24) | 2173 (+231; 3755) |
| + bucket changes kept through the cache | 280 (+6) | 2252 (+79) |
| + change finding at every move | 309 (+24) | 2464 (+212; +318) |
| + indexing for both views | 325 (+17) | 2686 (+222; +496) |
| + the threat rows themselves | 409-412 (+86) | 3728 (+1042; +980) |

So of the 158 ns (1786 cycles) a node costs more than in the plain build,
the rows are 54% (58%), change finding 15% (12%), indexing 11% (12%), and
20% (17%) is machinery that the plain build does with fixed-shape code.
With no threat rows at all the ratio to plain would be 0.76 on the Mac.
Threat rows that touched only part of the accumulator (same tree, Mac):
512 of 768 columns 0.62, 384 0.64, 256 0.68, 128 0.70, none 0.76: a row's
cost is far from proportional to its width (its first cache lines cost
most).

**What a row costs.** A stand-alone copy of the NEON kernel on rows that
sit in the first-level cache: 6.2 ns a row for a fixed shape, which is the
throughput of four vector units (two operations per row per 16 bytes), and
84 ns for a ply of the bench's mix (8.35 rows, accumulator in and out
included); 106 ns when the rows come from the second-level cache. The
engine is within a quarter of that. In bench 33,480 of the 59,808 rows are
used, 4,000 of them (3 MB) for 83% of the uses and 8,000 for 94%. With all
rows folded into 1,024 the Mac is 5% faster, into 128 7%: that is all
memory has to give there. On the E-core the row loads were the hottest
instructions of the whole program, which the one change that held
addresses.

| Change (each against the build before it) | Mac nps | nimue E-core, cycles per node | Kept |
|---|---|---|---|
| Rows stored so that each is read as one stream (the two 64-value stretches of a step next to each other) instead of two streams 384 bytes apart | 2.510M -> 2.523M (+0.5%) | 3555 -> 3383 and 3534 -> 3385 (-4.5%), quartiles apart | yes (9ac58ea) |
| Change finding without branches on piece types, one loop per step with every change written and kept by a flag | -1% | -2.5 mispredictions and +271 instructions per node, cycles equal | no |
| Change finding only when a view at or below the ply is evaluated (67% of pushes), from a board kept at the push | 0.0% | -115 instructions per node, cycles +0.2% to +1.4% | no |
| The same with a pointer to the parent position instead of a copy | -1.2% | +0.2% | no |
| Indexing both views at the push (rows known early) | -0.5% | +2.1% | no |
| The same with the rows asked for from memory at the push: all 12 lines / 2 lines | -7% / -0.7% | +5.1% / +1.6% | no |
| Rows asked for when their indices are worked out, all lines / first line of each half | -2.7% / -0.2% | -0.9% / -0.3% | no |
| Both views' last ply listed and asked for before either is computed, none / all / 2 / 4 lines | -0.5 / -2.4 / +0.2 / 0.0% | +1.5 / +1.1 / -0.1 / +0.8% | no |
| The next step's lines of every row asked for inside the loop (after the one-stream layout) | -2.4% to -6.3% | +3% to +7% | no |
| Rows 64 bytes off a 128-byte boundary | | +0.4% | no |
| Rows in order of how often bench uses them (fewer pages), zero rows | 0.0% | | no |
| AVX2: small rows (no weight above 63) summed in pairs as bytes before the interleaving, four rows per interleaving | | +7.9% cycles, +590 instructions per node as written (the sign of a list stayed a branch per 32 bytes); not taken further | no |
| NEON kernel variants in the stand-alone copy: rows summed as bytes in groups bounded by their largest weights (5 groups for 8.35 rows) 96 ns against 84; one kernel per shape, 81 of them, chosen once 85.6; lists padded to equal length with a row of zeros 94-100 | | | no |

Why moving work does not pay (an inference from the rows above, not
measured directly): the search asks memory for the child's hash entry, then
pushes; whatever the push does runs while that entry is on its way, so
change finding at the push is nearly free and deferring it gains nothing.
Asking for rows early costs more than it saves on both machines: most rows
are in the second-level cache already, and a third of the pushes are never
evaluated.

**Ratio to plain**, before -> after this branch: Mac 0.636 -> 0.639 (3.948M
plain, 2.510M -> 2.523M); nimue E-core 28 by cycles per node 0.551 -> 0.575
(plain 1948, threats 3534 -> 3385; bench nps there 0.988M -> 1.042M against
1.53M-1.84M for plain, the core being shared with data generation). The
0.64 measured earlier on nimue was on a large core's second thread; on an
efficiency core the threat build was at 0.55.

**What would move it.** Not the inference code: the row arithmetic is at
the throughput of the vector units on the Mac, and the bookkeeping is 26%
of the extra cost with nothing in it that gave a measurable gain when
removed or moved. A design change is needed, and the tables say which:
fewer rows per evaluation (a smaller change list: 6.4 changes a move now),
or rows that feed a part of the accumulator only (256 columns: 0.68 on the
Mac, before any gain from smaller tables), or a narrower accumulator paid
for by the threat inputs (the plain cost falls too, so the ratio alone
does not show it). Still open in the code: the AVX2 byte sums done with the
sign fixed at compile time; the accumulator itself stored in the order it
is worked on (two streams fewer per step); the same one-stream layout for
the plain build's rows, which read two streams as well.

## Status and what is unfinished

Built and checked:
- `--features threats` (needs a format-3 bundle; `--features threat-stats`
  adds the counters to `bench`). Default builds untouched: bench 1,142,237
  and 1,085,982 with the format-3 bundle, `cargo test --release` passes in
  both.
- Tests (threat build): numbering dense and one-to-one, 59,808 features;
  changes equal full lists after every move; active features in range and
  equal to the indexed full list for both views and both mirrors;
  accumulators kept move by move (lazy, multi-ply, null moves, 1,888
  castling / en passant / promotions, 6,724 mirror changes, 29,206 bucket
  changes in 52,352 checks) equal plain sums of bias, piece rows and
  threat rows for both views, and the evaluation equals a fresh one. They
  pass on ARM (NEON) and on nimue (AVX2).

Unfinished:
- Strength of `v-thr-lab100`: no games played yet (stage 2 above).
- Trainer speed: 0.56M positions/s against 1.71M; the GPU threat search is
  unoptimised (int64 everywhere, one pass per view).
- Speed 0.61 of plain. Next candidates: SIMD change finding (byte-permute
  gather around the changed square), indexing both views in one pass,
  fixed-count kernels for the common row counts, AVX-512.
- Pawn pairs: designed only.
- Clock: the decision belongs at 60+0.6 (or the node clock at each
  build's own measured rate), after a network exists.
- Measurement caveats: the Mac is shared with other work and was noisy;
  nimue ran at load average 26 on the core-15 hyperthread. nimue's
  `~/.cargo/bin/cargo` does not exist there; the system `cargo` 1.100.1
  was used.
