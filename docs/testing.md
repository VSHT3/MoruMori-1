# Testing

The match scripts need [fastchess](https://github.com/Disservin/fastchess) on
`PATH`. All games start from openings the engine made itself; every opening is
played twice, with colours reversed. `OPENINGS` picks the set:

| `OPENINGS` | Positions |
|---|---|
| `v4` | One fixed file, `books/MoruMori-v4.epd`: one side leads by 40 to 75 cp (30,000-node search), the range where a game tells two builds apart best. The default of `scripts/sprt.sh`. |
| `v5` | One fixed file, `books/MoruMori-v5.epd`: v4 without the 1,840 openings that a 200,000-node search puts 95 cp or more from level. 6,352 lines, otherwise unchanged. |
| `v1` | 4,096 positions after four random plies, the same from every build. The default of the other scripts. |
| `v2` | Eight plies, filtered by a search. |
| `v3` | As v2, but one side leads by 90 to 130 cp (10,000-node search), so fewer games end drawn. |
| `frc` | One fixed file, `books/MoruMori-frc-v1.epd`, for Chess960: a drawn start and one random move of each side, neither side ahead by more than 60 cp (10,000-node search). |
| a file | Any EPD file we generated (absolute, or relative to the repository root). |

v2 and v3 hold `OPENING_COUNT` positions (default 8192). They depend on the
build and its network, so each new binary makes its own; name the file to use
one again.

### v4 or v5

v4 is the default of `scripts/sprt.sh` and of the matches, the tuner and the
factorial on GitHub Actions. v5 has to be asked for. A game on it says about 12%
more about the difference between two of our builds (7 to 17%, 90% range), so the
same certainty needs about a tenth fewer games
([EXPERIMENTS.md](../EXPERIMENTS.md), "Do v4's openings far from level tell less
again?").

| Use | For |
|---|---|
| v5 | A new question that stands alone: a match between two of our builds, a first factorial, a tune. A match can have at most 6,352 pairs; more would repeat openings and is refused. |
| v4 | Anything that is added to, or set beside, games already played on v4: more games for a match, a later stage of a factorial, a gain to be compared with an earlier one. Also matches of more than 6,352 pairs (v4 has 8,192). |
| v1 | Gauntlets against other engines: their history is on it. |

```
OPENINGS=v5 scripts/sprt.sh NEW BASE                     # on this machine
scripts/gha_match.py dispatch ... --book MoruMori-v5     # a match on Actions
scripts/gha_spsa.py dispatch ... --book MoruMori-v5      # a tune; with --flip 0.75 a factorial
```

- **Choose the book before the first game** and keep it to the end of the test.
- **Never compare Elo of two books.** The same gap reads larger on v5, by 5 to
  10% as we reckon it (not played), as it read 115 on v4 and 68 on v3. Name the
  book beside every figure. `gha_match.py combine`, `gha_spsa.py combine` and
  `factorial.py analyse` refuse to add up games of two books.
- **What speed costs was measured on v4** (half the speed: 114.8 +/- 11.3 Elo at
  10+0.1, about 65 +/- 11 at 60+0.6), and on v5 not at all. `factorial.py
  analyse` takes v4's price off on any book and says so when the games were on
  another. Where that decides whether a change is kept, play it on v4.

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
(one job) builds both refs, checks their bench node counts, measures each
side's `NodeTime` (see "What a node costs" below), and plays `pairs` game pairs on its own slice of the book (`books/MoruMori-v4.epd` for standard chess, `books/MoruMori-frc-v1.epd` for Chess960, unless `--book` names another; shuffled by
the seed, `start=` per shard) with Fishtest adjudication. Start it and add the
shards up with `scripts/gha_match.py` (needs `gh` signed in with write
access):

```
scripts/gha_match.py dispatch --name fall-tm --new my-branch --base main \
    --new-bench NODES --base-bench NODES [--new-net nets/x.nnue] \
    [--tc 60+0.6] [--shards 20] [--pairs 50] [--threads 4 [--base-threads 1]] [--real-clock] \
    [--book MoruMori-v5]   # a file of books/ at the branch of --ref; default v4
        # prints the run id; NODES: what each ref's `bench` prints
scripts/gha_match.py watch RUN_ID --elo0 0 --elo1 10   # stops the run once the test has decided
scripts/gha_match.py combine RUN_ID [RUN_ID ...] --elo0 0 --elo1 10
scripts/gha_match.py stats 9 157 549 206 10      # Elo, nElo, LLR of a Ptnml(0-2)
```

A net is `-` (the one bundled at that ref), an https URL, or a local file,
which `dispatch` uploads to the `nets-test` prerelease. `combine` prints the
summed pentanomial, Elo and normalised Elo with 95% intervals and the SPRT
LLR exactly as fastchess's `model=normalized` computes them. Each shard's
artifact holds its PGN, the fastchess log, a `setup.json` (what played: builds,
networks, book with its SHA-256, clock, rates; written before the first game, so a cancelled shard has
it too) and a `summary.json` (the same with results and time losses). Shards of one run play disjoint openings while
`shards x pairs` is at most the lines of the book (v4 and the Chess960 book: 8192, v5: 6352); each run shuffles the book by its own
seed (the run id, unless `--seed` is given), so `combine` can add runs. It
refuses runs that are not the same match (variant, book, builds, networks, clock,
threads, hash, way of measuring the rate) and a run named twice, and says so when games
ended by a crash, a stall or an illegal move, which fastchess counts as lost.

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

`--variant fischerandom` plays Chess960. Its book comes from the branch whose
workflow runs, so the candidate's may be older, but both builds must know
`UCI_Chess960` (0.3.1 and later). The candidate's rate is measured in
recorded games of standard chess here too; the line `Speed in the games`, which
`combine` prints, says whether it held.

`--threads N` gives both sides N search threads and plays CPUs / N games at a
time (one with 4 threads). Use `--real-clock` with it: the node clock adds up
the nodes of all threads, so it does not notice when the main thread gets less
of the processor than its helpers. Under the real clock there is no `NodeTime`,
fastchess allows 100 ms past the end of the clock, time losses are in the
summary, and a shard plays in tenths, so that its log is published while no
game is running. The bench, which uses one thread, still checks both builds.

Under the real clock no more games are played at once than there are physical
cores for (two on the free runners, with one thread), so that no two share one.
Changes of the time management are judged there, with one thread. At 10+0.1
with 4 threads count about 35 seconds a game and at most 250 pairs a shard
(a job may last six hours):

```
scripts/gha_match.py dispatch --name vote-4t --new my-branch --base main \
    --new-bench NODES --base-bench NODES \
    --tc 10+0.1 --hash 128 --threads 4 --real-clock --shards 20 --pairs 100   # 4,000 games
```

`--base-threads N` gives the baseline another number of threads than
`--threads`: one build against itself says what more cores give. A free runner has 4 CPUs on
two cores, so under the real clock four threads get there what two cores can do.
On the node clock each side is charged for the nodes of its threads as if each
had a core of its own, which is the machine of a rating list; the threads of one
search still run at once and equally fast, because one game is played at a time.
`--equal-nodes` belongs to it when both sides are one build: the rate is then the same
bench. The title says `4v1T`, and the line `Speed in the games` how many times the
nodes a second of one thread the runner's four really made:

```
scripts/gha_match.py dispatch --name four-v-one --new REF --base REF --new-bench NODES --base-bench NODES \
    --threads 4 --base-threads 1 --equal-nodes --tc 60+0.6 --hash 256 --shards 40 --pairs 12
```

`--engine NAME` puts an engine of `scripts/gha_gauntlet.py` in place of our two
builds and lets it play itself: how much more cores give it, to lay beside how
much they give ours. Real clock, standard chess, its own network and its own Move
Overhead; it is fetched or built once, checked by its bench, and every runner plays the
same file. Measurement only (CONTRIBUTING.md, project rules): its games stay in the
run's artifacts.

```
scripts/gha_match.py dispatch --name cores-reckless --engine Reckless-0.9.0 --threads 4 --base-threads 1 \
    --real-clock --book MoruMori-v5 --tc 60+0.6 --hash 256 --shards 40 --pairs 6
```

`--tc 8000000v1000000n` with `--real-clock` takes the clock away: `new` searches 8,000,000
nodes a move and `base` 1,000,000, one build (or one `--engine`) against itself. It says what
three doublings bring, and load cannot change it, so as many games play at once as there are CPUs:

```
scripts/gha_match.py dispatch --name eight-reckless --engine Reckless-0.9.0 --real-clock \
    --book MoruMori-v5 --tc 8000000v1000000n --hash 256 --shards 40 --pairs 12
```

### What a node costs

On the node clock a build pays for its nodes at its own rate, so a rate that is
1% too high is worth about 1.6 Elo at 10+0.1 and 0.9 at 60+0.6. Since 2026-12-24 the baseline's
rate is its median of seven `bench` runs, and the candidate's is that times how
fast it is beside the baseline **in whole games**: `gha_match.py speed-ratio`
gives both builds the same seats of recorded games (`scripts/speed_games.txt`),
each on its own node clock and with the table of its last move, thinking in
turns, with as many boards at once as the match plays games and the match's
hash. It takes under two minutes a machine; equal builds read 1.000 within
about 0.005 on one machine with four games at once, and the machines of a match
average out. The workflow does this, and so do the matches on our own machines;
`--rate bench` is the old way, each side by its own bench.

- `bench` searches 24 positions to a fixed depth. Another network or search
  walks another mix of nodes there, and between two builds that run equally
  fast in games it was off by 1 to 4%, once by 6%.
- Long searches of a fixed number of nodes are no cure: they miss that a build
  with another clock rule spends its time on other moves. The opening runs
  slower than the endgame, so 22b96bd read 0.965 of v0.3.0 there, 0.93 in games.
- **Judge a change of the time management on the real clock** (`--real-clock`).
  One rate for the whole game cannot charge more for the slow opening than for
  the fast endgame, so the two clocks play different games with a time rule,
  and no correction of the rate mends it: the rule of 0.3.1 got 3.5% more nodes
  than its time was worth, read +5.4 and +7.3 on the node clock, and still did
  no worse on the real one (+12.1 +/- 7.6, stopped early).
- Every match prints how fast the two were in its own games beside what they
  were charged: `Speed in the games: new / base 0.9356 +/- 0.0064; charged
  0.9295, -0.6%`. If the two are more than 1% apart, and more than the margin,
  correct the Elo by hand (on book v4 half the speed costs 115 +/- 11 Elo at
  10+0.1 and about 65 +/- 11 at 60+0.6) and look for the reason. `gha_match.py played PGN ...` gives the
  line for any PGNs written with nodes.

Runners differ (several AMD EPYC and Intel Xeon models, 4 CPUs each); each
shard measures its own rates, so both sides of every game share one CPU.

## The evaluation's error by number of men

```
scripts/error_table.py NET|ENGINE [NET|ENGINE ...] [--nodes N]
```

prints how far the raw evaluation of each network is from a much deeper score,
by the number of men on the board, with the offset for White and for Black to
move and the paired differences between the networks. It takes about two
seconds a network. With `--nodes N` a search of N nodes by each build gives
the score. A network of another shape than `target/release/MoruMori-1` needs its
own build (`MORUMORI_BUNDLE`): name that build, or `BUILD@NET`.

**It only measures; games decide.** The judge is an outside engine (Stockfish
19, 1,000,000 nodes, one thread, 256 MB of hash, a new game for each position,
no tablebases). So the positions and what is printed stay under
`data/strength/`, outside git, or in a folder of their own on another machine:
no trainer, tuner, opening book or engine file may ever read them. Without them
the script says so and ends; `--positions FILE` takes judged positions of your own.

The 1,828 positions were drawn once, blindly, from five finished 60+0.6 matches
between our own builds (0.2.7 to the search after 0.3.0): 400 each with 26-32,
20-25 and 14-19 men, 345 with 8-13, 283 with fewer, at most two of a game, never
in check, none the judge puts beyond 300 cp. They were judged once.

How far to trust it, tried on 42 pairs of our networks that had played each other:

- **Read the line "quiet"** (the judge's best move takes nothing). There the
  difference in mean error follows the Elo with a correlation of 0.78, on all
  positions 0.59: a network taught on captures (`rv768-n`) is 19 cp better on
  all, level on the quiet ones, and lost 10 Elo.
- **It sees about 15 Elo, not less.** The interval of a difference is about
  +/- 2.3 cp. It left out zero for 14 of the 42 pairs, and all 14 had the right
  sign. Of the 22 pairs 12 Elo or more apart 18 had it; `o768s` (-30) and
  `res-h7l0` (-18) looked no worse than what they lost to. On two halves of
  the positions 15 of those 22 kept their sign.
- The factor and the quiet line were chosen with these pairs in view, so expect
  a little less of a new network. Speed is not in it at all.
- `--nodes 1000` tells our networks apart hardly better than chance. At 20,000
  nodes 17 of 19 pairs 12 Elo or more apart had the right sign, but the interval
  left out zero for only 6 of 21 pairs (all 6 right).
- The judge errs too: at 8M nodes its score moves by 10 cp in the median, 26 in
  the mean (95 positions).

Mean error on the quiet positions, and what the networks won in games:

| Network | Raw evaluation | The whole build, 20,000 nodes | Elo of the network over the line above, node clock |
|---|---|---|---|
| 0.2.7 | 80.9 +/- 4.4 | 50.7 +/- 3.0 | |
| 0.2.9 | 65.6 +/- 3.7 | 39.0 +/- 2.3 | about +95 (single steps added up) |
| 0.3.0 (`n1024`) | 63.2 +/- 3.9 | 37.4 +/- 2.7 | about +25 (single steps added up) |
| `pp1024g8s` | 61.4 +/- 3.8 | 34.6 +/- 2.3 | +15.7 +/- 6.7 at 60+0.6 |

The order is that of the games, but the last step (1.8 cp, -0.5 to 4.0) is
within the margin of the raw evaluation.
