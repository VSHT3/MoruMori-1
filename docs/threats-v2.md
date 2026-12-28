# Threat inputs, version 2

Threat inputs as Stockfish, Reckless, PlentyChess and others have them. Every release
since 0.2.8 has them, since 0.2.9 with narrow rows (192 of the accumulator's
numbers, "Narrow threat rows" below); the bundled network is 1,024 wide, and
its 59,808 rows take 11.5 MB. `build.rs` builds the threat engine when the
bundled network has threat rows. `--features threats` is for speed tests
with a network without them: its rows are then made up.

The first sections are the design. The measurements after them are dated: they
were made on the 768 wide networks of that time, with rows 768 wide unless a
width is given. Results in games are in `EXPERIMENTS.md`.

Our earlier attempts are on `origin/experiment/threat-states`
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
| Speed, plain = 1 | 0.47-0.51 at 256; about 0.37 (i9-13900K, E-core) and 0.44 (M2) at 768 | 0.61 at 256 | 0.75-0.80 at 256, 0.667 at 768 | 0.61 at 768 (ARM and x86) |
| Judged at | 10+0.1 node clock | same | same | 60+0.6 node clock: +9.5 +/- 7.7 in the pilot, +26.3 +/- 15.8 at full size |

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

**Numbering** (the same as Stockfish's for the same view squares; how squares
are mirrored into the view and which of a mutual pair counts are ours). Let `a` be the attacker as the view sees it, 0-9 (own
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
rows (1.2 MB at 192 wide) and keeps the formula one lookup shorter. The
AVX-512 build puts the rows in an order of its own when it loads a file, so
that eight addresses are computed at once; the file does not change.

**Pawn pairs** (see "Pawn pairs" at the end): a separate family, two pawns
(any colours) on squares `a' < b'` of the view, ranks 2-7, at most one file
apart. 372 square pairs x 4 colour combinations = 1,488 features per view,
with their own int8 rows in the same accumulator. A network that has them
says so in its header, and `build.rs` then builds the engine for them.

## Change records

`threats::Delta`, 4 bytes, the same for both views. The list of changes is
an idea that Stockfish has too; the layout is ours, its reasons stand at the
type:

| Bits | Field |
|---|---|
| 0-5 | attacker's square (absolute) |
| 12-15 | attacker's piece code (colour x 6 + type, as `Position::board`) |
| 16-19 | target's piece code |
| 24-29 | target's square |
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

The AVX-512 build finds the same changes from the board as one byte vector
ordered by line and distance (`threats::rays`), a published technique
(87flowers.com) that Stockfish, Reckless, Viridithas and PlentyChess use too.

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
vector ordered by line and distance with a byte permute, then mask) was
tried on ARM (2026-12-18) and is slower there too; see "Change finding,
second round" under Speed.

## When a view is brought up to date

The per-ply entry (`nnue::Entry`) keeps, in the threat build, the change
list, both kings' squares after the move, a "bucket changed" flag per side
and, for such a move, the board before and after it.

- **At evaluation**, for each view that is not computed at this ply, walk
  back to the nearest computed ancestor. If a mirror change of that side
  lies on the way, rebuild (below). Otherwise compute every ply on the way
  from its parent (siblings reuse them): turn the ply's changes into this
  view's features (`threats::index`, without branches: a duplicate of a
  mutual pair gets a valid but skipped slot; when both views need the ply,
  both in one pass over the changes), add the ply's 1-2 added and
  1-2 removed piece rows, and apply all of them in one pass. The last ply
  is fused with the pairwise products the first layer reads.
- **Bucket change inside a half** (the king moves between king buckets but
  not across the d/e line): the threat part stays valid. new = old - (piece
  part of the old board in the old bucket) + (piece part of the new board in
  the new bucket) + the move's threat changes, both piece parts from the
  refresh cache. Past K, where no threat reaches, new is just the second
  piece part. So the old bucket's cache entry is not brought in line: the
  few rows it lacks go, K wide, into the list with the threat changes. Bench: 48k such steps against 15k refreshes. Turning them
  into refreshes instead cost 1.5% nps.
- **Mirror change** (or the root): rebuild = the refresh cache's piece part
  for this orientation (as before: only the pieces that differ from the
  cached board) plus every active threat of the board (12-17 rows on
  average) and every pawn pair. The view is rebuilt at the ply of the king
  move, from the position evaluated with the moves since then taken back,
  and goes on from there ply by ply. Rebuilt where it is evaluated, it was
  rebuilt again for every line through that king move whose plies the hash
  table had scores for: 77% of the rebuilds. Now 0.8% of evaluated views
  need one.
- Null move: no changes; kings' squares copied.

**One accumulator.** The threat rows are added into the piece
accumulator. The refresh cache keeps piece-only sums (it holds a board, and
a threat part cannot be brought in line with a board cheaply); everything
on the stack is piece + threat. Integer sums wrap (int16); the trained
network must keep `bias + 32 piece rows + active threat rows` inside int16
(see Trainer).

**Rows in memory.** 59,808 x K int8 for rows K wide (11.5 MB at 192, 46 MB at
768), after the format-3 head in the `Network` struct (on Linux on 2 MiB
pages like the
rest). On AVX2 every input row is stored with the middle 8-byte quarters of
every 32 bytes swapped (`sparse::stored`, the same order as `slot` gives
the first layer), so two rows can be added as one interleaved pair.

**The arithmetic of a ply** (`nnue_sparse.rs`, threat build): the
accumulator is processed a tile at a time (on AVX2 192 values, or 128 or 64
where that fits) held in registers while every row is added,
so the loops over rows run once per tile. The numbers below K and those above
it, which only piece rows reach, are cut into tiles apart. Rows go in pairs,
as in Stockfish since October 2026: NEON widens the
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
  bytes, plain order; 59,808 x K with header word 14 = K, see "Narrow
  threat rows") after the heads. `build.rs` reads the word and sets
  `cfg(threats)`; a plain build refuses such a file, a threat build a
  file without them (unless built with `--features threats`, where a file
  without rows gets made-up ones for speed tests, as in stage 1).


## Stage 2 results (2026-12-17)

**Exactness.** On an RTX 3070 Ti, a tiny run (one file, `--epochs 0.1`,
768 wide, 4 king buckets with a shared part, `v-lab2048` teacher at weight 1.0,
QAT, sparsity) and the pilot both end with "engine reproduces the network
exactly on 200 positions"; the GPU's threat features equal the plain
enumeration on the first 2,000 held-out positions at each start; no held-out
position had more than 96 threats for a side.

**Pilot `v-thr-lab100`**: v-lab100's recipe exactly (`--arch sparse --hidden
768 --king-buckets 4 --shared-inputs --qat 0.1 --sparsity 0.01 --epochs 8
--wdl 0.1 --teacher v-lab2048.pt --teacher-weight 1.0`, the same three
1,250-node files, `--chunk 40000000 --checkpoint-minutes 10 --seed 1`, the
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

**Trainer speed** (the same card, one CPU core, compiled and recorded step):
plain 1.71-1.78M positions/s, threats 0.70M at the start and 0.56-0.57M for
most of the run (2 h 57 min against 57 min for v-lab100). The threat
search (18 candidates x 32 pieces x 2 views per position, in int64) and the
59,808-row scatter of the gradient are the new cost; neither was optimised.

**Engine speed with the real networks**, bench, 7 alternating runs, medians:

| Machine | v-lab100 | v-thr-lab100 | Ratio |
|---|---|---|---|
| Mac (ARM) | 3.854M (3.59-3.91M) | 2.338M (1.90-2.42M) | 0.606 |
| i9-13900K (one busy core, load average 35) | 1.358M (1.23-1.39M) | 0.873M (0.77-0.89M) | 0.642 |

(The tiny pair on the i9 at load 25: 2.048M against 1.307M, 0.638.) In games
the pilot won: +9.52 +/- 7.65 against v-lab100, node clock 60+0.6, each build
at its own rate.

Build an engine for the network:

    MORUMORI_BUNDLE=nets/v-thr-lab100.nnue cargo build --release --target-dir target/thr
    target/thr/release/MoruMori-1 bench    # 1019208 nodes with the search of that day

## Deliberately left out

- **King buckets for threats, king attackers / targets, x-rays**: as in
  Stockfish and PlentyChess; Reckless measured the king removal as neutral, Monty found
  x-rays a loss.
- **Compacting the 6,496 never-firing slots**: table size only.

Left out at first and built since: a prefetch of the rows from the index pass
(AVX2 only), both views in one pass over the changes, and change finding,
rows and layers with AVX-512.

## Speed

Stage 1 measurements; later rounds below ("Change finding, second round",
"Row application, second round").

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
| i9-13900K (one busy core, load average 26), 768 | plain format 3 | 2.088M | 2.022 - 2.109M | 1 |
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
rows 320; complete 415. i9: 476 / 522 / 624 / 818. On the i9 `perf`
(threat build with the hot functions kept out of line): row application
35%, change finding 7.6%, indexing and row lists 8.3%, output layers 7%.

### Attempts (each against the build before it, same tree, medians)

| Attempt | Mac | i9 | Kept |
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
| Change finding by lanes with NEON (below) | 2.101 -> 2.043M (-2.8%) | not built | no (code in the reverted commit "threats: change finding by lanes (NEON)") |
| Changes found lazily, at the first evaluation through the ply (below) | 2.101 -> 2.026M (-3.6%) | | no |
| Mailbox read in place instead of copied; length counter in a register | 2.101 -> 2.063 / 2.067M (-1.8% / -1.6%) | | no |

The target of 0.80 is not reached: 0.61 on both machines. What is left, by
size: the rows themselves (about 2 x 8 threat rows per evaluation; at
768 x 1 byte each that is now near the load throughput of both cores), the
change finding at every move (7-8%), the indexing (8%), and about 5-9% of
bookkeeping that exists even with no threats (row lists of variable length
where the plain build has fixed ones, the threat enumeration at refreshes,
the two cache syncs of a kept bucket change).

### Change finding, second round (2026-12-18, pilot `v-thr-lab100`)

What `record` costs: a build that runs it twice per push (the second on
`black_box(prev)`) loses 3.4-6% of bench nps, about 30 ns per node on the
M2, with 0.92 pushes per node and 6.4 changes per push. Move mix in
`bench`: 65% quiet, 34% captures, 0.5% castling, 0.5% promotions.
Sampled with `record` kept out of line, it is 4-5% of the search thread's
time. With the plain twin at 3.305M and the threat build at 2.101M (15
alternating runs), the build stands at 0.636 of plain; even removing
change finding entirely would give a few percent.

Tried, each exact (bench 1019208, `deltas_match_lists`), none faster;
final table on the M2, 15 alternating runs each, medians (min - max):

| Build | Median nps | Min - max | Against the base | Ratio to plain |
|---|---|---|---|---|
| plain twin `v-lab100` | 3.305M | 3.000 - 3.446M | | 1 |
| base (bitboards, board copied) | 2.101M | 1.987 - 2.169M | 1 | 0.636 |
| lanes, NEON, 16 neighbours | 2.043M | 1.785 - 2.128M | 0.972 | 0.618 |
| lanes, NEON, 64 lanes | 2.047M | 1.956 - 2.137M | 0.974 | 0.619 |
| mailbox read in place | 2.063M | 1.887 - 2.146M | 0.982 | 0.624 |
| same, length in a register | 2.067M | 1.991 - 2.150M | 0.984 | 0.625 |
| lazy (changes found at evaluation) | 2.026M | 1.905 - 2.128M | 0.964 | 0.613 |

Earlier sessions agreed in direction but by less (lanes -0.8% and
in-place mailbox 0.0% over 31 runs; lazy -1.2% / -1.5% over 9-15 runs),
so the differences are about the size of the noise except for lazy.

- **Lanes (NEON).** The mailbox, held as codes XOR 12 (empty and off the
  board both zero) in four registers, gathered with `vqtbl4q_u8` into 64
  lanes: per direction (N, NE, E, SE, S, SW, W, NW) the seven squares by
  distance, then one knight square. Nearest piece per direction: the
  occupied bytes as a 64-bit lane `x`, `low = x & -x`, `(low << 8) - low`.
  The eight nearest pieces and the eight knight squares go into one
  16-byte vector with their squares and their lane geometry (line,
  diagonal, jump, next square up / down a diagonal for pawns); a lookup by
  piece code (`vqtbl1q_u8`) ANDed with the geometry gives which neighbours
  the piece attacks and which attack it, the discovered threats come from
  the nearest pieces of opposite directions. No bitboards, no slider
  tables, no branches on piece type. It writes the same changes as the
  bitboard code (test `lanes_equal_bitboards`, and the whole bench
  sequence of 937,239 pushes compared offline), but it is about 100
  vector instructions per step against far fewer scalar ones, and the
  four-register table lookups are not cheap on the M2. With 16-byte
  vectors the form does not pay; it is built for 64-byte permutes
  (AVX-512 VBMI). Not built for AVX2, where
  a 64-byte gather costs eight `pshufb` plus selects.
- **Lazy.** A third of the pushes are never evaluated (626,683 of 937,239
  in `bench`), so `push` kept the move and the pieces before it (136
  bytes) and `step` found the changes the first time a view went through
  the ply. Slower: the work moves from `push`, where it overlaps with move
  ordering and `make`, onto the evaluation's critical path, in front of
  the row loads that depend on it.
- **Scalar trims.** Reading the position's mailbox instead of copying it,
  and keeping the list length in a register instead of reloading it after
  every store: neutral to slightly slower in the engine. A
  hyperbola-quintessence slider reach (bit reversal) instead of the magic
  tables was 45% slower in an offline replay of the bench's pushes, and
  merging all of a move's sets into one write loop (one unpredictable loop
  exit per move) 30% slower there, so neither was built into the engine.
  Offline replays disagreed with the engine by up to 40% for the same
  code; only alternating engine benches decided.

Not measured: x86 (the codespace was in use by another task).

## What is checked, and what is open

- `--features threat-stats` adds the counters to `bench`.
- Tests (threat build): numbering dense and one-to-one, 59,808 features;
  changes equal full lists after every move; active features in range and
  equal to the indexed full list for both views and both mirrors;
  accumulators kept move by move (lazy, multi-ply, null moves, 1,888
  castling / en passant / promotions, 6,724 mirror changes, 29,206 bucket
  changes in 52,352 checks) equal plain sums of bias, piece rows and
  threat rows for both views, and the evaluation equals a fresh one. They
  pass on ARM (NEON) and on x86 (AVX2).
- Strength: the pilot `v-thr-lab100` won +9.52 +/- 7.65 over `v-lab100`
  (1,862 games) and the full-size student +26.29 +/- 15.83 over 0.2.7's
  network (384 games), node clock 60+0.6, each build at its own rate.
- Trainer speed: 1.10M positions/s without a teacher, 0.74M with one, on
  an A10 (see "Trainer speed"); 3.9M on an H100 with the teacher, plain
  5.95M.
- Speed with rows 768 wide: 0.644 of plain on x86, about 0.63-0.65 on ARM
  (see "Row application, second round"). What was left was mostly loading the
  rows; narrow rows and the AVX-512 kernels came after that.
- Open: fewer rows per evaluation.
- Measurement caveats: the Mac is shared with other work and was noisy;
  the i9 ran at load average 26.

## Row application, second round (2026-12-18, branch `speed/thr-apply`)

Three exact changes (threat bench 1,019,208 and plain 1,137,055 after
each; `cargo test --release --features threats` passes on NEON and AVX2):

- Row kernels without the per-call list of (rows, sign): a const-generic
  `same_sign` called once for the added and once for the removed rows
  (the list was read back from the stack every tile, 2.1% of samples).
  On AVX2 the last odd added row and the last odd removed row go as one
  pair, the removed one negated; that is exact only without -128 in a
  row, so loading now refuses -128 in piece and threat rows (the trainer
  writes -127..127).
- AVX2 tiles of twelve registers (192 values; 96 of each half when fused
  with the products): four passes over the row lists instead of six.
  NEON with 24 registers measured level and keeps 16.
- x86: two prefetches per threat row as soon as its index is known. On
  ARM level, so off there.

| Machine | Before | After | Plain | Ratio |
|---|---|---|---|---|
| x86 EPYC 7763 (idle codespace), 9 alternating runs, medians | 1.302M | 1.366M | 2.121M | 0.614 -> 0.644 |
| ARM M2, 9 runs, load average 11-13 (indicative) | 1.894M | 2.018M | 3.107M | 0.610 -> 0.650 |

Per change: kernels +1.7% ARM / +1.4% x86; tiles +3.6% x86 (9.0 -> 7.5 ns
a row in a microbenchmark); prefetch +1.5% x86.

Where the rest goes (zero threat rows, so the plain tree; ratio to plain,
ARM / x86): no changes recorded and no rows 0.90-0.94 / 0.956; changes
recorded 0.83 / 0.846; recorded and indexed 0.78 / 0.788; all threat rows
folded into 64 (L1) 0.656 / 0.656; complete about 0.60 / 0.591. A kernel
that only loads and adds bytes takes 65% of the real one's time on x86.

Tried and dropped (all exact): byte sums of rows before widening (ARM
-10% in the engine; x86 -2.4%, the sorting alone cost as much as the
kernel saved); skipping all-zero rows (none in bench); cancelling
add/remove pairs within a ply (0.09 per push); prefetching all lines,
or the other view's rows, or indexing both views first (ARM -4% to +0.6%,
x86 -0.8% to level); NEON `ld1 x4` loads (-8%); one loop padded to the
longer list (-3 to -20%); `cvtepi8` widening per row on x86 (-8%); a
49 KB index-offset table (-0.8%); one pass over the changes for both
views (ARM +0.9% / +1.1% then unreadable under load, x86 level).

## Trainer speed (2026-12-18, branch `speed/thr-trainer`)

Measured on an A10 / A10G (24 GB, torch 2.9.1, Triton 3.5.1), 20M
records of 1,250-node self-play, batch 16,384, `--arch sparse
--hidden 768 --king-buckets 4 --shared-inputs --threats`. The old and the
new tree ran in the same container with the same arguments.

**Where the time went** (one compiled, graph-recorded step, ms; the plain
step without threats is 7.8 ms, 2.09M positions/s):

| Part | Before | After |
|---|---|---|
| threat search (`Finder`) | 3.38 | 0.67 |
| threat rows, forward and backward, both sides | 8.17 | 4.89 |
| AdamW and clip of `th_w` (46M weights) | 5.21 | 3.78 |
| whole step | 24.0 (0.68M positions/s) | 16.6 (0.99M positions/s) |

**The trainer itself** (`train.py`, its own positions/s, steps 2,000 to the
end):

| Run | Before | After |
|---|---|---|
| no teacher, 2,594 steps (A10G) | 0.75-0.77M | 1.10M (+44%) |
| `--teacher v-lab2048.pt --teacher-weight 1.0 --qat 0.1 --sparsity 0.01` (the pilot's recipe), 4,151 steps, two rounds alternating (A10) | 0.53-0.56M | 0.73-0.74M (+34%) |

The old tree's 0.54M with the teacher is what the RTX 3070 Ti gave the
pilot (0.56-0.57M); the two cards have about the same memory bandwidth.

What changed:

- `threats.Finder` is one Triton kernel (`_find`): a program per position,
  a lane per (piece, candidate), the first piece on each line from the
  occupancy as a 64-bit set (lowest or highest set bit of `occupancy &
  ray`), both views from the same candidates (only the flip and the colours
  differ), int32 throughout, no intermediate tensors; the output is the old
  layout in int32. The Unpacker no longer cuts the held-out passes into
  slices of 16,384.
- `sparse_rows.add_rows`: both sides' threat rows added to their piece
  accumulators in one call. It stops at a row's first pad (the Finder packs
  the real indices first) instead of masking all 96 slots, writes no sum to
  be added afterwards, and the gradient is one table for both sides instead
  of two zeroed tables added together. The forward gives the same bits as
  `a + gather_sum(...)`.
- `sparse_rows.ClippedAdamW`: torch's fused AdamW for every parameter but
  `th_w`, whose update is a Triton kernel that computes exactly what torch's
  fused kernel computes (double where it uses double; the multiply-adds
  fused as nvcc fuses them, found by test: the other order differed in 0.4%
  of the first moments after one step) with the clip to 100/255 folded in.
  It is dense like before: weight decay and the moments' decay on every
  row, every step. It loads an optimizer state written by the old trainer,
  so a checkpoint of a run started before this change resumes.

**Equivalence.** Old and new `Finder` give identical tensors (both views,
order and padding, overflow flags) on 500,000 records, at width 96 (no
overflow) and at width 16 (185,741 positions cut); the start-up check
against the plain enumeration passes on 2,000 positions in every run.
`add_rows` forward equals the old sums bit for bit; the table gradient
differs only by the order of the atomic additions (max 5e-4 on entries up
to 280), as the old scatter's did from run to run. `ClippedAdamW` against
`torch.optim.AdamW(fused=True, capturable=True)` followed by `clamp_`: 30
steps with changing learning rates, a third of the rows without gradient,
weight decay 0.1 and 0: every parameter, first and second moment
identical. Training curves: the held-out loss of old and new runs differ
no more than two old runs do (0.005592 / 0.005600 old, 0.005592 / 0.005590
new; no teacher 0.004302 against 0.004301).

What is left, per step after the change: the `th_w` AdamW (3.8-4.0 ms, bound
by its double arithmetic, which a GeForce or A10 runs at 1/64 of the float
rate), the atomic additions of the row gradient (2.8 ms, 2 x 16,384 x 12.6
rows x 768), the row sums (1.2 ms), zeroing the 184 MB gradient (0.37 ms),
the search (0.57 ms).

Not done, as they change the training:
- A row-wise (lazy) AdamW for `th_w`, updating only the rows a batch
  touches, would save most of the 4 ms optimizer and the zeroing (about
  +25-30%), but skips the weight decay and the moments' decay of untouched
  rows: a different optimizer, to be judged by a trained network first.
- Float instead of double arithmetic in the update: about 2.2 ms instead of
  3.8 (memory bound), same formula, different last bits.
- A sorted, atomic-free gradient (deterministic) was considered: the most
  frequent features have thousands of positions a batch, so one program per
  row would be latency bound on them.

## Narrow threat rows (2026-12-18, branch `inputs/threats-half`)

What is left of the threat build's cost is loading the threat rows (about
2 x 8 a evaluation, 768 bytes each). The option here: threat rows K bytes
wide that add only to the first K numbers of each side's accumulator. The
head multiplies number j of a half by number j + HIDDEN/2, so with K =
HIDDEN/2 every product still has one factor that sees the threats, while
each threat row costs half the loads. Whether the network keeps its
accuracy is for a trained pilot to say (command below); this section is
the format, the exactness and the speed.

**Format.** Header word 14 (bytes 60-63) is K; 0 means HIDDEN, which is
what every file written before had there, and what the trainer still
writes for K = HIDDEN (such files stay byte for byte as they were). The
rows are 59,808 x K bytes. K must be a multiple of 64 and at most HIDDEN
(the engine's tiles then never straddle K). `build.rs` reads the word and
generates `THREAT_HIDDEN`; an engine loads only files of its own K. For a
`--features threats` build whose bundle has no threat rows (the made-up
rows of the speed tests), `MORUMORI_THREAT_HIDDEN=K` at build time sets
the width.

**Which numbers K counts.** The accumulator's own order, the one the
engine has, after `permute_for_sparsity`. That permutation moves number j
of the first half together with number j of the second, so the rows reach
the right numbers exactly when the permutation keeps {0..K} in place as a
set. It does for K = HIDDEN/2 and K = HIDDEN; for any other K the trainer
orders the pairs below c = K mod (HIDDEN/2) among themselves and those
from c on among themselves (c is a multiple of 64, so no block of four
products straddles it), and asserts the first K columns are still the
threat columns before it permutes `th_w`'s K columns with them.

**Engine.** `threat_weights` is `[[i8; THREAT_HIDDEN]; 59,808]`. The row
lists of a ply put the threat rows first, so the kernels get `(threat
rows added, threat rows removed)` and give the threat rows only to the
part of a tile below K: a half of a tile lies wholly on one side of K (the
tile sizes are chosen so), and a half above K takes only the piece rows.
At K = HIDDEN that test is a constant and the code is the old one. On AVX2
with K <= HIDDEN/2 the fused update takes the halves one after the other
(`SPLIT`): the first half in the 192-value tiles of `apply_rows` (two
passes over the threat rows instead of four), the second, which only
piece rows reach, fused with the products, the first factors read back.
On NEON that order measured 2.7% slower than the fused tiles (15
alternating runs), so NEON keeps them. The overflow check sums threat
weights only below K. Scalar, NEON and AVX2 all take K.

**Exactness.** Existing networks: `v-thr-lab100` bench 1,019,208 and
`ft027thr` 907,833 (ARM; the first also on x86), unchanged; plain
`v-lab100` 1,137,055; `cargo test --release` passes plain (default bundle)
and with `v-thr-lab100` bundled, on ARM, under Rosetta (AVX2, `-C
target-cpu=x86-64-v3`) and natively on x86. With made-up networks of K
= 384 (HIDDEN/2), 192, 320 and 576 (`v-lab100`'s shape, `random_network`
writes K-wide rows), every test passes on NEON and on AVX2 under Rosetta,
K = 384 also natively on x86: `threat_accumulators_are_exact` (52,352
checks; lazy and incremental accumulators equal plain sums of bias, piece
rows and threat rows into the first K numbers, evaluation equal to a
fresh one, across 6,724 mirror and 29,206 bucket changes) and the new
`row_kernels_keep_threat_rows_to_their_width` (both kernels, fused or
not, 0-4 threat and 0-3 piece rows each way, threat rows holding 127 past
K, which a kernel must never read). Three deliberate breaks of the
kernels (threat rows given to the upper half on NEON, piece rows dropped
from the second half of a split, a wrong product factor in the AVX2
split) each failed three tests. Run them with

    MORUMORI_BUNDLE=nets/v-lab100.nnue MORUMORI_THREAT_HIDDEN=384 \
        cargo test --release --features threats --target-dir target/k384
    # AVX2 on an ARM Mac (correctness only, not speed):
    MORUMORI_BUNDLE=nets/v-lab100.nnue MORUMORI_THREAT_HIDDEN=384 RUSTFLAGS="-C target-cpu=x86-64-v3" \
        cargo test --release --features threats --target x86_64-apple-darwin --target-dir target/x86k384 --no-run
    # then run the printed executable under arch -x86_64

Trainer side, checked on the CPU (no GPU here; Triton stubbed, `add_rows`
replaced by its reference sum, positions from a short `datagen`): for K =
384, 320, 576 and 768 with random weights the two forward paths agree,
threat rows change only the first K numbers, `permute_for_sparsity`
leaves the function as it was (under 1e-4), the export writes word 14 (0
for 768), and the K-built engine reproduces `integer_eval` exactly on 300
positions each; an engine of another K refuses the file ("network threat
rows are 384 wide, this build reads 768"). Not run: the Triton kernels.
`add_rows` takes the table's width from the table (programs past it only
copy, a mask cuts the one that straddles it; the gradient table is K
wide). The trainer now checks at start-up, with a random K-wide table,
that `add_rows` and its gradient equal `embedding_bag` on 4,096 held-out
positions (the network's own rows start at zero, so the old start-up
check says nothing about them).

**Speed** (`bench`, zero threat rows, so all three builds search the plain
tree, 1,137,055 nodes; `v-lab100`'s piece part; alternating runs, medians):

| Machine | Plain | K = 768 | K = 384 | 384 against 768 |
|---|---|---|---|---|
| Mac M2 (ARM), 9 runs, load average 9-10 | 1.606M | 0.946M (0.589) | 1.064M (**0.662**) | +12.4% |
| i9-13900K (x86, one busy core, load average 35), 9 runs | 2.067M | 1.311M (0.634) | 1.393M (**0.674**) | +6.3% |

Other sessions the same day: ARM +11.9% and +13.7% (0.584 -> 0.654, 0.581
-> 0.660), with pseudo-random rows instead of zeros +14.8% (0.586 ->
0.673, but then the trees differ); x86 +7.9% (15 runs, 0.620 -> 0.669).
x86 gains less, probably because its loop is limited by the shuffle port
and the per-row work as much as by the loads (the split order alone was
+4.1% there). K = 768 against the build
before this branch (same tree): x86 -0.3%, ARM -0.6% to -3.0% over three
sets of 9-15 runs, within the Mac's noise. Rosetta numbers are not speed
measurements and none are given.

In games K = 192 won: +12.69 +/- 7.05 over K = 768 (2,000 games, node clock
60+0.6, each build at its own rate); K = 384 was level (+1.74 +/- 6.76). 0.2.9
and the bundled network use 192.

**Training the pilot.** `v-thr-lab100`'s recipe plus `--threat-hidden 384`.
Build the checking engine first (any 768-wide format-3 network with 4 king
buckets as the bundle; the threat rows are made up and only the width
matters):

    MORUMORI_THREAT_HIDDEN=384 cargo build --release --features threats --target-dir target/thr384
    .venv/bin/python train/train.py --arch sparse --hidden 768 --king-buckets 4 --shared-inputs \
        --threats --threat-hidden 384 --qat 0.1 --sparsity 0.01 --epochs 8 --wdl 0.1 \
        --teacher nets/v-lab2048.pt --teacher-weight 1.0 \
        --data data/a.bin data/b.bin data/c.bin \
        --chunk 40000000 --checkpoint-minutes 10 --seed 1 --pin-data data/pin-reference.bin \
        --engine target/thr384/release/MoruMori-1 --out nets/v-thr384-lab100.nnue

It should end with "engine reproduces the network exactly on 200
positions"; then `MORUMORI_BUNDLE=nets/v-thr384-lab100.nnue cargo build
--release --target-dir target/thr384` builds its engine. Compare held-out
losses with `v-thr-lab100` (0.003780) and `v-lab100` (0.003875). Expected
trainer cost: the `th_w` table and its AdamW halve (the optimizer was 3.8
of 16.6 ms a step at 768), so the step should be faster too.

## Pawn pairs (2026-12-18, branch `inputs/pawn-pairs`)

The set is Pawnocchio's idea, as Stockfish and others use it; the numbering
is ours.

A second input family on top of the threats, the way some other engines
gained +1 to +13 Elo on top of theirs (Stockfish: 3.5% nps, +1 to +2 at
LTC). The first network with them, R = 2 on rows 768 wide, was no gain; from
0.2.9 on the rows are 192 wide, and there R = 5 paid (`EXPERIMENTS.md`).

**The network of 0.3.1** (0.3.2 has two and 0.3.3 three of the same shape, from later
runs: `HISTORY.md`) is `pp1024g8es`: 1,024 wide, eight king buckets, threat
and pawn-pair rows 192 wide, R = 5. It is one network trained from scratch (seed
1), not an average of several. Seven passes over 7.17 billion positions of our own
games, 6.72 billion from 0.2.7, 0.2.8 and 0.2.9 and 452 million from 0.3.0, dealt
out at random beforehand; then a last stage of one pass over the same rows.

- Target: 0.9 our labeller and 0.1 the game's result. The labels of the new games
  come from four copies of the labeller, each game from one that had not seen it.
- Rate in the seven passes: 2e-3 falling to 3e-6 for the inputs, 1.6e-3 to 2.4e-6
  for the layers after them. Last stage: 2e-4 to 3e-6 for all.
- Batch 16,384, weight decay 0.1, sparsity penalty 0.01, dead units refilled eight
  times in the seven passes and twice in the last stage (none dead at the end),
  rounding trained in over the last tenth of the passes and all of the last stage.

Two came before it, each trained from scratch as well:

- `pp1024g8s`, the first with these inputs, without games of 0.3.0. Its files hold
  7.75 billion records; 6.72 billion positions a pass are trained on, the rest are
  captures (993 million) and rows held out (40 million). The `s` in the name: the
  size of its output was matched to that of `n1024`, the network of 0.3.0, in each
  piece-count group (factors 0.972 to 1.009), which changes no order of moves
  inside a group.
- `pp1024g8ds`: 364 million positions from 0.3.0 on top, the rows dealt out at
  random where whole games used to lie together, and 0.4 of the rate, which began
  at 4e-3, for the layers after the inputs. `pp1024g8es` has 88 million positions
  more, and only its inputs learn slower: half the peak rate, while the layers
  after them keep their 1.6e-3.

What each won in games stands in `HISTORY.md` under 0.3.1.

**Feature set** (as designed, plus a rank limit). Two pawns, any colours,
both on ranks 2-7, at most one file apart and at most R ranks apart (R =
1-5; R = 5 is any two ranks of 2-7, the set as designed; R = 2 keeps pawns
side by side, chains, levers and doubled pawns up to two ranks apart).
Each side sees them with the
threats' orientation: flipped for Black, mirrored when its king is on files
e-h, no king buckets. The mirror costs nothing extra (a mirror change
rebuilds the threat part anyway); king buckets would end the kept bucket
change of "When a view is brought up to date" and split 1,488 rows four
ways. A feature is the pair of squares `a' < b'` of the view and the two
colours as the viewer sees them (0 own, 1 the opponent's):

    index = 4 x (number of the square pair, in order of a', then b') + 2 x colour on a' + colour on b'

Square pairs: per file the pairs at rank distance 1..R (6 - d each), per
two neighbouring files twice that plus the 6 side by side
(`pawn_pairs::square_pairs`):

| R | 1 | 2 | 3 | 4 | 5 (all) |
|---|---|---|---|---|---|
| square pairs | 152 | 240 | 306 | 350 | 372 |
| features | 608 | **960** | 1,224 | 1,400 | **1,488** |

(`pawn_pairs::FEATURES` for the build's R; the table is built at compile
time and asserts the count.) The numbering is dense and one-to-one for
every R, in all four orientations of both sides and for either order of
the two pawns in a change (`pawn_pairs::tests::numbering_is_dense_and_unique`
checks R = 1-5 in every build). The start position has 36 pairs per view
at R = 5, 14 at R <= 4; on 4,257 positions of a short `datagen` the mean
was 12.9 per view at R = 5 (most 36) and 7.3 at R = 2 (most 28), threats
13.0.

**Bound.** 16 pawns, at most 6 on a file, make at most 96 pairs (6, 6 and 4
pawns on three neighbouring files; `pawn_pairs::MAX_ACTIVE`). With p pawns
there are at most 6p pairs and at most 240 - 6p threats (8 per piece that
is neither king nor pawn, 2 per pawn), so a view never has more than 240
threats and pawn pairs together (`tests::most_pairs`, all file counts).
The overflow check keeps its form: bias + the 32 largest piece weights +
the 256 largest of the threat and pawn-pair weights together, per hidden
number (engine at load, trainer at export); the trainer clips pawn-pair
rows to 100/255 like the threat rows.

**File.** Bit 8 of header word 13: pawn pairs; bits 9-11: R, with 0
meaning 5 (all). So `0x102` = threat set 2 with pawn pairs at R = 5 (the
files written before R existed), `0x502` at R = 2. The 64-byte header has
no unused word (0 version, 1-3 shape, 4-11 king buckets, 12 output scale,
13 threat set, 14 K), so these are bits of word 13; files without them
are read exactly as before. The rows, FEATURES(R) x K bytes (K = header
word 14, as for the threat rows; 1.1 MB at 768 for R = 5, 0.7 MB for R =
2), follow the threat rows. `build.rs` sets `cfg(pawn_pairs)` from the bit,
or from `--features pawn-pairs` (which implies `threats`), and the
constant `PAIR_RANKS` from bits 9-11, or for made-up rows from
`MORUMORI_PAIR_RANKS` (default 5; a bundle with pawn pairs must agree), as
`MORUMORI_THREAT_HIDDEN` sets K. An engine refuses a file of another R
("network pawn pairs reach 2 ranks, this build reads 5"). An engine of this source without
pawn pairs refuses such a file ("the network has pawn-pair inputs: build
the engine with it bundled"), an older one too ("threat input set 258 is
unknown"); a pawn-pair engine refuses a file without the rows, except a
`--features pawn-pairs` build, which makes them up (below).

**Engine** (`src/pawn_pairs.rs`, `nnue_threats.rs`):
- Changes are recorded at `push`, apart from the threat `Delta`s: 2 bytes
  each (both squares, both colours, added or removed), at most 48 a move
  (15 + 14 + 14 pawns). The threat `Delta` indexing (per-code table plus an
  empty-board reach count) has no place for an order that depends on the
  view, and a separate list leaves the threat code of builds without pawn
  pairs as it was. `record` does nothing for a move that neither moves nor
  takes a pawn; otherwise: the moving pawn taken from its square, a pawn it
  takes (en passant included) or that another piece takes, then the pawn
  put on its new square unless it promotes. Each step pairs the pawn with
  the pawns on its file and the two next to it within R ranks (one mask).
- At evaluation each ply's pair changes are indexed for the view (`index`:
  an 8 KB table of square pairs and the colour order) and their rows go
  into the ply's threat-row lists: same width K, same kernels, no kernel
  changed. A rebuild adds every active pair (`pawn_pairs::active`); a kept
  bucket change carries them with the threat changes.
- `--features pawn-pairs` with a file without pawn-pair rows makes them up
  (pseudo-random -6..6, other seed than the threat rows);
  `MORUMORI_PAIR_ROWS=zero` makes them zeros, so that the build searches
  exactly the tree of the threat build. `--features threat-stats` also
  prints the pair changes per push.

**Exactness.**
- Existing networks unchanged: the bundled `nets/MoruMori-1.nnue` of this
  branch 1,094,977, `v-thr-lab100` 1,019,208, `ft027thr` 907,833, on ARM
  and under Rosetta (AVX2, `-C target-cpu=x86-64-v3`); `cargo test
  --release` passes plain, with `v-thr-lab100` and with `ft027thr` bundled,
  on both. With `--features pawn-pairs` and `v-thr-lab100` bundled: zero
  pair rows 1,019,208 (the threat tree) at R = 5 and R = 2, made-up rows
  1,043,565 (R = 5) and 895,304 (R = 2), on both.
- New tests (pawn-pair builds): `numbering_is_dense_and_unique`,
  `most_pairs`; `changes_match_lists` (55,046 moves of random play from the
  ten positions of `deltas_match_lists`, pawn captures, en passant and
  promotions favoured: the set kept from the changes equals the set listed
  from scratch after every move, never a pair added twice or removed when
  missing; at most 16 changes a move, 0.41 a move at R = 5 and 0.22 at
  R = 2); `active_features_in_range`.
  `threat_accumulators_are_exact` runs with pawn-pair rows in the made-up
  network (`random_network` writes them and the bits): 52,352 checks,
  123,878 pair changes at R = 5 (75,850 at R = 2), plain sums now include
  the pair rows. Two deliberate breaks (a rebuild missing a pair row; a ply
  dropping its removed pair rows) each made it fail. All pass for R = 5
  and R = 2 on NEON (K = 768, 384, and `v-thr-lab100` + made-up pair rows)
  and on AVX2 under Rosetta (the same six builds).

**Trainer** (`train/pawn_pairs.py`, `train.py --pawn-pairs`, needs
`--threats`):
- `--pair-ranks R` (1-5, default 5) sets the family; the export writes R
  in bits 9-11 (0 for 5), a teacher's R follows from its row count.
- The pawn-pair rows are rows FEATURES + 1 + i of `th_w`, after its padding
  row: one table, so they take the same `add_rows` (sums and gradient), the
  same `ClippedAdamW` kernel and clip and the same sparsity permutation of
  the first K columns, with no new code path in the step. They start at
  zero. The export splits them off (`pp_w`), writes them after the threat
  rows and sets the bit; `integer_eval` adds them.
- `threats.Finder` takes `pawn_pairs`: the same kernel, with a constexpr
  that adds a pass over lanes (piece j, piece c), a pair when both are
  pawns, j's square below c's, ranks 2-7, at most a file and R ranks apart
  (`pawn_pairs` is R, a constexpr of the kernel); each
  view's pairs follow its threats in the same slots. `--pair-width` (64)
  slots are added to `--threat-width` (96) and the overflow report counts
  the sum. A teacher with threat inputs gets its own `Unpacker` when its
  pawn pairs (or their R) differ from the student's (a teacher without threats reads
  only the piece part, as before).
- Start-up: the existing check of the card's features against the plain
  enumeration (`threats.features`, now with the pawn pairs) on the first
  2,000 held-out positions.

**CPU check** (no GPU here). Triton
replaced by a small numpy interpreter of the `tl` operations `_find` uses,
so the real kernel ran (64-bit sets as int64 as on the card): threats and
pawn pairs equal the plain enumeration on 2,000 positions at R = 5 and at
R = 2 (at most 26 pairs a view there); with pawn pairs
on, the threats are the same and the pairs follow them; a deliberate break
(colours swapped) failed it. `sparse_rows` replaced by the reference sum
as in "Narrow threat rows". With random weights at K = 768 and K = 384
for R = 2 and R = 5: the
two forward paths agree, pawn-pair rows change only the first K numbers
(and change 99-100 of 100 integer evaluations), the permutation leaves the
function as it was (under 1e-4), the gradient reaches the pair rows and not
the padding row, the export writes word 13 = 0x502 (R = 2) or 0x102
(R = 5) and word 14 (0 for 768), and an engine built for the shape (`--features pawn-pairs`, K by
`MORUMORI_THREAT_HIDDEN`, R by `MORUMORI_PAIR_RANKS`) reproduces
`integer_eval` exactly on 300 positions each, on NEON and on AVX2 under
Rosetta; an engine of R = 5 refuses the R = 2 file. Not run: the Triton
kernels on a card, the trainer's speed.

**Speed** (`bench`, ARM M2 shared with other work; alternating runs,
medians, min - max). With `v-thr-lab100`'s real threat rows (768), the
pawn-pair builds with zero pair rows search the same tree (1,019,208
nodes). First round (R = 5 only, load average 10-14):

| Build | Session 1 (9 runs) | Session 2 (9 runs) |
|---|---|---|
| threats | 929,934 (850,048 - 989,522) | 943,711 (871,117 - 966,990) |
| + pawn pairs R = 5, zero rows | 855,040 (823,269 - 887,811), **0.919** | 848,632 (784,006 - 884,729), **0.899** |
| + pawn pairs R = 5, made-up rows (1,043,565 nodes) | 863,878 (796,006 - 875,473), 0.929 | |

Second round, the three builds alternating (load average 9-10; session 2
ran them in the reverse order):

| Build | Session 1 (9 runs) | Session 2 (9 runs) |
|---|---|---|
| threats | 990,483 (932,486 - 1,043,201) | 1,009,116 (933,340 - 1,046,414) |
| + pawn pairs R = 5, zero rows | 894,042 (838,854 - 948,100), **0.903** | 901,953 (863,004 - 936,772), **0.894** |
| + pawn pairs R = 2, zero rows | 917,378 (888,585 - 945,461), **0.926** | 939,362 (904,354 - 966,990), **0.931** |

K = 384 (`v-lab100`'s piece part, zero threat and pair rows, the plain tree
of 1,137,055 nodes; 9 runs each): first round threats 1,047,976 (1,025,297
- 1,080,850), R = 5 986,170 (948,336 - 1,020,695), **0.941**; second round,
the three alternating: threats 1,061,676 (1,017,954 - 1,133,654), R = 5
1,004,465 (943,614 - 1,042,213) **0.946**, R = 2 1,008,921 (967,706 -
1,037,458) **0.950**. x86: not measured (no native x86 machine here;
Rosetta numbers are not speed).

Counts (`threat-stats`, `v-thr-lab100`, zero pair rows):

| | threats only | R = 5 | R = 2 |
|---|---|---|---|
| pair changes per push | | 1.81 | 1.11 |
| threat + pair rows per updated view | 7.65 | 9.94 (+2.29) | 9.09 (+1.44) |
| rows per rebuild (1.07% of views) | 12.7 | 27.8 | 20.8 |

So R = 2 removes 37% of the pair rows of a ply but only about a quarter of
the slowdown at 768 (0.90 -> 0.93; at 384 the two are within noise): pawn
pairs cost about 7% at 768 even at R = 2, against the 3.5% quoted for
Stockfish. In proportion to the rows R = 2 would stand near 0.94; the rest
is presumably work per pawn move and per view whatever R (recording,
indexing, the longer row lists), not measured separately.

Expected trainer cost, unmeasured: at R = 5 about as many pawn-pair rows
as threat rows per view, at R = 2 a little over half as many, so the row
sums and their gradient grow by that much; the pair rows are hot (most
positions of a batch touch the same few hundred), so the gradient's atomic
additions may contend. If they do, the pawn-pair part can be a dense
product instead (batch x FEATURES one-hot times the rows, about 18 GFLOP
forward at 768 for R = 5).
