# Testing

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
tune` (see [CONTRIBUTING](../CONTRIBUTING.md)), then run e.g. `scripts/spsa.py --nodes 5000 --seed 17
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

## Matches on GitHub Actions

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

`--tc 40/12` plays 40 moves in 12 seconds, repeating, as the rating lists do
with 40 moves in 15 minutes. A node clock that has run out is not reported as
a loss on time: the debt is carried over into the next period. (On the
node clock fastchess itself is told 40 moves in 120 seconds, with a tenth of
the nodes a millisecond.)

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
