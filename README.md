# MoruMori-1

A chess engine written from scratch in Rust: its own move generator, search,
evaluation network and network trainer, with no code or weights taken from
other engines. The network learns only from games MoruMori-1 plays against
itself. Many ideas in its search and network come from other open-source
engines, among them Stockfish, Reckless, Obsidian, Alexandria, PlentyChess,
Viridithas and Stormphrax.

Written by Damián and Alex (VSHT3), with AI coding assistance.
Licensed under the GNU GPL v3 (`LICENSE`).

## Project rules

- **Our own work.** No code or network weights from other engines, and no
  engine crates. Public ideas are studied, then implemented from scratch.
  New search code is compared with public engines before it is merged.
- **Our own data.** The network, its training and the search tuning use
  only MoruMori-1's own self-play games, openings it generates itself and
  networks of our own: no downloaded games or game databases, books,
  tablebases, outside weights or scores from other engines. A network of
  ours may teach another of ours (distillation), since its knowledge comes
  from the same self-play.
- **Outside tools measure only.** Other engines, tablebases and analysis
  programs may be used as opponents or to test and diagnose. What they
  produce (games, scores, logs) stays under `data/strength/` or a run
  directory of its own and never reaches the engine, the training data,
  tuning or the openings our matches play. A strength figure against them
  is a local estimate, stated with the opponent, its version, the clock and
  the number of games.
- **Changes are accepted on matches** between our own builds with paired
  openings, never on how a few positions look. A new search idea goes in
  behind an `f_<name>` switch (default 0) in `src/params.rs`, so the tune
  build plays the same binary with and without it. A fixed-node screen is
  only a first filter: a search change must also win on the node clock
  (`NodeTime`, each build at its own measured rate) and then on the real
  clock, because gains that help only shallow searches vanish on the clock.
  Decided switches are made unconditional or deleted; every measured idea
  goes into `EXPERIMENTS.md`, adopted or not.

## CCRL release

`python3 scripts/ccrl.py prepare` on a clean current `main` builds or retrieves
a GitHub Actions artifact and writes the Windows x64 AVX2 ZIP,
`subject.txt` and `post.txt` under `data/ccrl/`. Requires Python 3.11+ and
a current `gh` signed in with Actions access. The workflow is manual,
read-only and runs release tests, full perft, UCI clock/NNUE checks and
the benchmark on Windows. The artifact and preview link are not for
testers. If the artifact expires, prepare builds it again.

Besides the AVX2 executable, the one to hand in and to use when in doubt,
the workflow makes the same engine for processors with AVX-512, in a ZIP of
its own. Both pass the same steps on a runner that has the instructions; if
none could test the AVX-512 one, it is left out. Recipes for two more builds
stand in the script (`BUILDS`), switched off. On a processor without its
instructions an executable prints one line on its error output and exits
with code 1 (`src/cpu.rs`). A new network needs its size and bench in the script.

`python3 scripts/ccrl.py publish` uploads the tested ZIP to the signed-in
publisher's separate `MoruMori-1-releases` repository. It creates that
binary-only repository if needed and verifies the anonymous download
against the local SHA-256. One publisher per version. Never replace a
released asset; bump the version for a new build.

The script does **not** post to CCRL. After verifying the release, use
the generated title and body in a [new CCRL Public topic](https://kirill-kryukov.com/chess/discussion-board/posting.php?mode=post&f=7).
[Author checklist](https://kirill-kryukov.com/chess/discussion-board/viewtopic.php?t=11975)
· [Registration instructions](https://kirill-kryukov.com/chess/discussion-board/viewtopic.php?t=19069).
The authors are Damián and Alex, both Slovak. Disclose AI coding assistance.
Review the strength estimate and authorship before each submission.

## Local statistics

Run `python3 dashboard/server.py` with Python 3.11 or newer. It opens
http://127.0.0.1:8765/ in your browser. Stop with Ctrl+C. The page reads
the version from Cargo, refreshes results every second and checks the
public CCRL 40/15 and Blitz lists separately. Only the list downloads need
internet access. No game data is uploaded by the server.

The comparison shows the ranked CCRL entries by default. Choose **All
versions** to search older builds and hardware configurations. Stockfish
releases and human peaks have separate sources and scales; the charts
show only years covered by those records, not head-to-head results.

For local hardware numbers, build in release mode and run
`python3 dashboard/measure.py` when the computer is idle, then reload.
This runs a separate single-thread depth-13 benchmark and stores
`data/benchmark.json`. Otherwise the page labels the shared measurement
as a reference. Supported Macs report estimated whole-process power,
not neural-network-only power or training energy. The statistics never
start a search, poll a running engine or change its settings.

**Models** lists each `v*` tag with the results its HISTORY entry reports.
**Play** opens a board: play any released version, or pick two versions
to watch them play each other. While two versions play, a bar beside the
board shows who is ahead, as on chess.com: the score of the version that
is thinking, updated as each depth of its search finishes (between moves,
the score the last mover's search ended on), seen from White's side and
filled as White's expected score sigmoid(score / 170), the units in which
the scores of 0.2.1 and later predict results (`train.py --pin-scale`).
Older versions count in other units, so for them the fill is approximate.
Hovering over the bar shows the depth and score; the player cards show the
same live score.

Under the board, a graph of White's expected score move by move, and in
the move list chess.com-style labels with a count per player: live while
two versions play, and after the game when you play. A move is judged by
the engine that has to answer it: its search before the move (the one that
chose the move leading there) against its search after it, or the result,
so two versions that value positions differently never grade each other's
numbers. The expected score the mover lost gives the label: Best up to
0.01, Excellent 0.02, Good 0.05, Inaccuracy 0.10, Mistake 0.20, Blunder
above. Great: the answering engine finds itself at least 0.10 worse off
than it expected. Miss: losing at least 0.10 right after an opponent's
Mistake or Blunder. Brilliant: a sacrifice, a piece moved to where the
reply takes it with the material still not won back a move later, losing
at most 0.02, from a position not already won (0.9) into one not lost
(0.45). The first move, and an engine's move against you, have no such
pair of searches and get no label; there is no opening book, so no Book.
Moves make sounds as on chess.com (move, capture, castling, check,
promotion, game end), synthesised in the browser; **Sound on/off** beside
the board buttons remembers your choice. Under the move list, « ‹ › »
step through the game as on chess.com (also the arrow keys, Home and End,
a click on a move, or a click on the graph): the board, the bar and the
graph show that position while the game goes on, and a click on the board
returns to it.
Each version is built once from its tag
into `engines/` (needs `cargo`); the engines run only while a game is on,
and closing the board stops an engine-only game. Board games are not
recorded and never reach `data/` or training.

Run commands from the repository root. `datagen` logs each completed game
to `data/selfplay.csv` (Unix seconds, version, White result 0/1/2 for
loss/draw/win, positions saved). `play` records finished terminal games
separately. Training positions are not games. Old training binaries have
no reliable game boundaries. External UCI clients must supply match PGNs;
the engine cannot see a GUI's final result. Keep original logs in `data/`.

`python3 dashboard/snapshot.py` writes this computer's totals to
`results/<id>.json` (not tracked in git); copy other machines' snapshots
there to combine runs. Each computer replaces its own snapshot; the
dashboard uses live logs instead of that computer's snapshot. Keep
`data/source` with its logs. The training curve joins sources in order of
their first recorded game, not by elapsed time.

Run `scripts/elo.sh target/release/MoruMori-1 1+0.01 100` with fastchess
on PATH and a full Git checkout. On the first run it builds and caches
our hand evaluator from `5c6ce1e` (tag `baseline-5c6ce1e`) without a network. All match scripts
use paired colors and `MoruMori-1 openings`, which
generates 4,096 positions from scratch. No downloaded book is needed.

Elo change is 400 log10(score / (1 − score)), counting draws as half.
The **Latest test** and **Elo history** charts use the initial
hand-evaluator estimate (2,859 at 1+0.01, 30 historical games before the
project-only rule) plus measured change against that baseline: a rough
comparison, not a calibrated CCRL rating. The headline **Estimated Elo**
is the newest release measured with `scripts/gauntlet.sh` against
full-strength engines that have CCRL ratings, written in its HISTORY entry
as step 3 of "Releasing a version" there describes: the Blitz-scale
figure, with the 40/15 one beside it. The world rankings, the list
comparison and the Stockfish chart (CCRL 40/15 ratings) each use the
figure on their own list's scale. It is still a local estimate, not a
CCRL rating. Different clocks or baselines are not interchangeable. The
list comparison counts ranked entries above the estimate, not a published
rank. Self-play volume alone does not measure improvement.

Build on the machine that plays. For one game use `play threads N hash MB`
or the UCI equivalents. For throughput `datagen` defaults to all available
workers; `CONC` limits simultaneous matches. Don't oversubscribe memory
or threads. The PyTorch trainer needs CUDA and enough GPU memory for the
records and batches. Start with a batch smaller than the training set.

## Using it

```
cargo build --release
```

The binary is `target/release/MoruMori-1`. It is built for the CPU it is compiled
on (`target-cpu=native`, see `.cargo/config.toml`).

| Command | What it does |
|---|---|
| `MoruMori-1` | Speaks [UCI](https://www.chessprogramming.org/UCI) on standard input/output, for use in a chess GUI (Cute Chess, En Croissant, Arena, ...). |
| `MoruMori-1 play [white\|black] [time <secs>]` | Play against it in the terminal. Moves are typed as `e4`, `Nf3`, `O-O` or `e2e4`; `help` lists the other commands. |
| `MoruMori-1 bench [depth]` | Searches a fixed set of positions and prints the node total and speed. The node total changes whenever search behaviour changes. |
| `MoruMori-1 perft` | Move-generator self-test against known node counts. |
| `MoruMori-1 datagen <file> ...` | Plays self-play games and writes training positions (see below). |

UCI options: `Hash` (MB, default 256), `Threads` (default 1),
`Move Overhead` (ms, default 30), `EvalFile`
(a network file to use instead of the built-in one; `<none>` switches to the
hand-written evaluation) and `NodeTime`, for testing only: when set, the
engine counts that many nodes as one millisecond and keeps its own clock for
the game, so a match on the clock is immune to machine load. Leave it at 0.

## How it works

**Board and moves** (`src/position.rs`, `src/attacks.rs`). Bitboards, with
slider attacks looked up through PEXT (or magic multiplication on CPUs without
BMI2). Positions are small values that are copied rather than unmade. Move
generation is staged (captures and promotions, then quiet moves) and legality
is checked with pin and check masks.

**Search** (`src/search.rs`). Iterative-deepening principal variation search
with aspiration windows and a shared lock-free transposition table
(`src/tt.rs`), whose key also tells apart how near the fifty-move rule is.
Threads cooperate only through that table (Lazy SMP). The search counts
effort in 1/1024 of a ply: what is known about a node (its type, what the
hash table says, how its evaluation stands and has moved) and about a move
(its number, its history, the danger it enters or leaves, the position after
it) is added up. The sum decides how deep the first look goes and how deep a
second one; whether the move is searched at all follows from the same facts,
with those about the node counting less. The hash move is instead
measured against all others (singular extensions of up to three plies,
multi-cut, negative extensions). Whole nodes are cut by null move with
verification, reverse futility, razoring and ProbCut; single moves are left
out by move count, futility, history and exchange evaluation. Moves are
ordered by the hash move, exchange evaluation, a killer move, and butterfly,
pawn-structure, capture and continuation histories, with a table of its own
for the first plies. Static evaluations are adjusted by correction history
keyed on pawn structure, each side's pieces, minor pieces and kings, and the
last moves. On a clock with moves to go, the time is shared among two moves
more than are left, and one move takes at most three times its share and half
the clock.

**Evaluation** (`src/nnue.rs`, `src/nnue_sparse.rs` and `src/threats.rs`, with
`src/eval.rs` as the hand-written fallback used to bootstrap the first
network). An efficiently updatable neural network: each side's view of the
board is a set of piece-square features, mirrored so the viewer's king is on
the queenside half and chosen by one of eight king buckets, plus a feature
for every threat on the board (an attacker, its square, a target, its square;
`docs/threats-v2.md`) and one for every two pawns that stand on the same or
neighbouring files. The features are summed into an accumulator that
changes by a few additions per move (threats and pawn pairs reach only its first
192 of 1,024 numbers, which keeps them small and fast); the two halves of
each side's accumulator are multiplied pairwise and a small sparse head
(16 -> 32 -> 1, one per piece-count group) produces the score (`docs/netformat.md`). Accumulators sit on a per-ply stack and are
updated lazily, so nodes that are cut off before evaluating cost nothing.
The network's file header says whether it has threat inputs, and the build
follows it. A lone king that can be mated without pawns on the board is judged by
a short rule instead (`src/eval.rs`).

## Training the network

```
mkdir -p data nets
MoruMori-1 datagen data/gen.bin threads 30 nodes 5000 positions 40000000   # self-play games
uv venv .venv && uv pip install --python .venv/bin/python torch numpy
.venv/bin/python train/train.py --data data/gen.bin --out nets/new.nnue --arch sparse --hidden 1024 \
    --king-buckets 8 --shared-inputs --threats --threat-hidden 192 --sparsity 0.01 --qat 0.1 --revive 3
scripts/nets.sh old=nets/MoruMori-1.nnue new=nets/new.nnue                  # which is stronger?
```

The options up to `--threat-hidden` give the bundled network's shape
(`docs/netformat.md`). Without them the trainer writes the older, smaller
format 2, which needs an engine built for it (below).

`datagen` starts each game with a few random moves, then plays with a fixed
node budget per move and records every position where the side to move is
not in check, with the search score and the game result. Always give it a
`positions` limit; creating `<file>.stop` ends a run early. Positions whose
best move is a capture or promotion are marked and left out of training,
and `explore N` (off by default) plays a random move now and then so that
the games reach more unusual positions; such games are marked too and only
their scores are used.

`train/train.py` fits the network on a GPU (several million positions a
second), writes it in the engine's integer format and then checks that the
engine reproduces the trainer's integer arithmetic exactly on sample
positions. Several `--data` files are simply combined; the last 2% of each is
held out to measure the loss on games the training never saw. `HISTORY.md`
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

## Testing

`OPENINGS=v2` selects our own eight-ply, search-filtered opening set for
SPRT, SPSA and baseline matches. `OPENINGS=v3` keeps only positions one
side leads by 90 to 130 cp (10,000-node search), so fewer paired games end
drawn. `OPENING_COUNT` defaults to 8192 for both. The cache key includes
the generator build and network, so each new binary makes its own v2/v3
book; to reuse a book we generated, set `OPENINGS` to its EPD file
(absolute, or relative to the repository root). Keep the default v1 set
for comparisons with previous v1 matches. `scripts/sprt.sh` defaults to
`OPENINGS=v4`: one fixed file, `books/MoruMori-v4.epd`, whose positions one
side leads by 40 to 75 cp (30,000-node search), the range where a game tells
two builds apart best.

For reproducible search tuning on a busy machine, build with `--features
tune` as below, then run e.g. `scripts/spsa.py --nodes 5000 --seed 17
--only rfp_margin --state data/rfp.json`. Fixed-node runs exclude clock
parameters. Disabled experiments' weights are not tuned. Resume with
the same arguments, engine, network and opening set; use a new state file
for changed settings or a legacy checkpoint. Validate candidates on fresh
paired openings. Clock trials are still needed to measure speed effects.

`target/release/MoruMori-1 review <match.pgn> 150000` reviews our completed
annotated fastchess files, not arbitrary PGNs. It checks the candidate
(MoruMori-1, new or plus), screening the largest drop between successive
own evaluations per game (at least a pawn, starting within ±3 pawns).
It searches for another move and rechecks both children independently
at the given nodes per search. TSV rows show alternatives preferred by
at least 100 cp, from the mover's perspective. Game numbers are file order.
Repeat at a larger budget: these are leads, not proven blunders or training
labels. No analysis runs during a game.

```
cargo test --release                 # unit and consistency tests
cargo test --release -- --ignored    # full-depth perft
scripts/sprt.sh <new> <base>         # is a change an improvement? (needs fastchess)
scripts/elo.sh                       # Elo change vs our frozen hand evaluator
```

The tests include an exhaustive check that the hash-move validator accepts
exactly the moves the generator produces (all 65,536 encodings, over
thousands of positions), legality against make-move, incremental hashing
against recomputation, exchange evaluation, and forced-mate and draw
recognition. Search changes are accepted on match results (sequential
probability ratio test), not on intuition.

### Matches on GitHub Actions

`.github/workflows/match.yml` plays one match between two of our builds, on
the node clock unless told otherwise, on many free runners at once: each shard
(one job) builds both refs, checks their bench node counts, sets each side's
`NodeTime` from the median of seven interleaved `bench` runs, and plays
`pairs` game pairs on its own slice of `books/MoruMori-v4.epd` (shuffled by
the seed, `start=` per shard) with Fishtest adjudication. Start it and add the
shards up with `scripts/gha_match.py` (needs `gh` signed in with write
access):

```
scripts/gha_match.py dispatch --name fall-tm --new my-branch --base main \
    --new-bench NODES --base-bench NODES [--new-net nets/x.nnue] \
    [--tc 60+0.6] [--shards 20] [--pairs 50] [--threads 4 --real-clock]
        # prints the run id; NODES: what each ref's `bench` prints
scripts/gha_match.py watch RUN_ID --elo0 0 --elo1 10   # stops the run once the test has decided
scripts/gha_match.py combine RUN_ID [RUN_ID ...] --elo0 0 --elo1 10
scripts/gha_match.py stats 9 157 549 206 10      # Elo, nElo, LLR of a Ptnml(0-2)
```

A net is `-` (the one bundled at that ref), an https URL, or a local file,
which `dispatch` uploads to the `nets-test` prerelease. `combine` prints the
summed pentanomial, Elo and normalised Elo with 95% intervals and the SPRT
LLR exactly as fastchess's `model=normalized` computes them. Each shard's
artifact holds its PGN, the fastchess log and a `summary.json` (results,
rates, CPU, time losses). Shards of one run play disjoint openings while
`shards x pairs` is at most 8192; each run shuffles the book by its own
seed (the run id, unless `--seed` is given), so `combine` can add runs.

`watch` adds up the games of a running match (each shard publishes its log
after every tenth of its games) and cancels the run as soon as the SPRT has
decided; `shards x pairs` is then the longest length. Without `watch` a run
plays to its end. The Elo of a match stopped early leans towards its verdict
and is marked so: stop tests that decide something, play a match whose number
is published in full.

`--threads N` gives both sides N search threads and plays CPUs / N games at a
time (one with 4 threads). Use `--real-clock` with it: the node clock adds up
the nodes of all threads, so it does not notice when the main thread gets less
of the processor than its helpers. Under the real clock there is no `NodeTime`,
fastchess allows 100 ms past the end of the clock, time losses are in the
summary, and a shard plays in tenths, so that its log is published while no
game is running. `combine` refuses to add runs with different threads or
clocks. The bench, which uses one thread, still checks both builds. At 10+0.1
with 4 threads count about 35 seconds a game and at most 250 pairs a shard
(a job may last six hours):

```
scripts/gha_match.py dispatch --name vote-4t --new my-branch --base main \
    --new-bench NODES --base-bench NODES \
    --tc 10+0.1 --hash 128 --threads 4 --real-clock --shards 20 --pairs 100   # 4,000 games
```

Runners differ (several AMD EPYC and Intel Xeon models, 4 CPUs each); each
shard measures its own rates, so both sides of every game share one CPU.

## Contributing

1. `cargo test --release` must pass, and `MoruMori-1 perft` must print `ok` for
   every position if you touched move generation.
2. `MoruMori-1 bench` prints a node count that acts as a fingerprint of the
   search. A change meant only to speed things up or tidy the code must leave
   it unchanged; a change to search or evaluation will move it, and then
   needs a match: `scripts/sprt.sh <new-binary> <old-binary>`. Put the test
   result in the commit message.
3. Numbers in the search (margins, reductions, ...) live in `src/params.rs`.
   Building with `--features tune` turns each into a UCI option, so a new
   value, or a new idea behind an on/off parameter, can be tried against the
   same binary without rebuilding:

   ```
   cargo build --release --features tune --target-dir target/tune
   NEW_OPTS="option.rfp_margin=90" scripts/sprt.sh target/tune/release/MoruMori-1{,}
   scripts/spsa.py        # tune all of them at once by self-play
   ```
4. `MORUMORI_NET=<file>` (or `none`) picks the network for `bench`, `datagen`
   and `play`; under UCI use the `EvalFile` option.

### Lending a computer

The network learns from the engine's own games, so spare CPU time helps. On
macOS, Linux or Windows (inside WSL):

```
curl -fsSLO https://raw.githubusercontent.com/VSHT3/MoruMori-1/main/scripts/volunteer.sh
bash volunteer.sh setup yourname                  # builds the engine for your machine
bash ~/morumori-volunteer/volunteer.sh start 8h    # status, stop, pack
```

It plays at the lowest priority, pauses on battery and sends nothing by
itself: `pack` makes one file to hand to the authors. The script's header
explains the rest.
