# Version history

One entry per released version: what changed, how it was measured, and what
we learned, including the things that did not work. The version number lives
in `Cargo.toml`; every entry here has a git tag of the same name, so any old
version can be rebuilt (`git checkout v0.1.0 && cargo build --release`) and
played against a new one.

How to read the numbers: an Elo difference is only meaningful together with
its opponent, clock, number of games and error margin. Differences measured
under different conditions cannot be added up. None of these are ratings on
a public list.

## Releasing a version

1. Bump `version` in `Cargo.toml`, rebuild, run `cargo test --release`.
2. Measure against the previous version (`scripts/sprt.sh` or a fixed-length
   match) and against the frozen baseline (`scripts/elo.sh`).
3. Add an entry below with the bench count and the results. A strength
   estimate from `scripts/gauntlet.sh` goes in as the bold `**NNNN +/- M
   on the scale of the CCRL Blitz list and NNNN +/- M on that of the 40/15
   list**`, above a table of its matches (opponent with its Blitz and 40/15
   ratings, clock, games, wins, losses, draws, score, both scales) with
   brackets around the scale figures of any match it leaves out, as in
   0.2.3. The dashboard's headline reads exactly that.
4. Keep a copy of the network as `nets/archive/<version>.nnue` (not in git;
   the bundled one is recoverable from the tag) and of the binary under
   `engines/`.
5. Commit, `git tag v<version>`, push with `--tags`.
6. `gh release create v<version> --verify-tag --title "MoruMori-1 <version>"
   --notes-file <the entry>`: a release page in this private repository, so
   the versions can be read on GitHub. It carries no binary (builds are for
   the machine that plays; the tester's Windows build is `scripts/ccrl.py`,
   which publishes to a separate repository and only on request).

## Versions

### 0.2.3 (2026-12-14)

Same search, same network shape and recipe as 0.2.2. More data: 24M
positions made at half the node budget.

- Network: (768 -> 512) x 2 -> 1 x 8, trained on 70.0M positions: those
  of 0.2.2 plus 24M from self-play of 0.2.1 at 2500 nodes per move instead
  of 5000 (less the held-out games and the positions with a capture
  pending). Weight decay 0.1, look-ahead 0.9, output pinned at k = 170 as
  before (multiplied by 0.670). SHA-256
  `7ac39a97984a522f6ae60fc011e5001ea4f992c11b1fbf36dcc396b8bc5b1599`,
  output scale 191. Bench 2461426.
- Against 0.2.2 on the clock: **+33 +/- 16 Elo** (174 wins, 118 losses, 308
  draws; 600 games at 5+0.05, one thread, 64 MB hash, `openings` v1, eight
  games at a time on `nimue` with nothing else running).
- At 30000 nodes per move the same network was +48 over the 0.2.2 one, so
  about two thirds of a fixed-node gain arrived on the clock, as with 0.2.2
  (73 of 113). Same shape, same speed: nothing else differs.
- Strength estimate against Stockfish 19 limited to a stated rating, same
  conditions as before (200 games per level at 5+0.05, one thread, 64 MB
  hash, own openings, eight games at a time, nothing else running):

  | | against "3100" | against "3190" |
  |---|---|---|
  | 0.2.3 | 69.5% (116 wins, 38 losses, 46 draws): 3243 +/- 44 | 61.0% (97, 53, 50): 3268 +/- 37 |

  So about 3255 for 0.2.3 on that scale, where 0.2.2 measured 3260: no
  difference that this yardstick can see. Its margin with 400 games is
  about 28, the size of the gain itself, and the direct match (+33 +/- 16
  over 600 games) is the sharper instrument. From here on a release this
  small is not worth a Stockfish measurement of its own; measure every
  100 Elo or so.
- Against engines that have a CCRL rating, each at full strength
  (`scripts/gauntlet.sh`). Built from their authors' sources, and each
  build's bench equals the one its authors recorded (Stockfish 11
  5,156,767, Stockfish 10 3,939,338, Ethereal 12.00 5,132,900). One
  thread, 64 MB hash, own openings, eight games at a time on Nimue's fast
  cores with everything else moved to the slow ones. Ratings are those of
  the two lists as downloaded on 2026-12-14 (Blitz, 40/15):

  | Opponent | Clock | Games | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|---|---|
  | Stockfish 11 (3564, 3491) | 60+0.6 | 48 | 14, 11, 23 | 53.1% | 3586 | 3513 |
  | Stockfish 10 (3512, 3442) | 60+0.6 | 48 | 21, 4, 23 | 67.7% | 3641 | 3571 |
  | Ethereal 12.00 (3391, 3318) | 60+0.6 | 16, stopped early | 13, 3, 0 | 81.2% | (3646) | (3573) |
  | Ethereal 12.00 | 10+0.1 | 240 | 188, 10, 42 | 87.1% | (3723) | (3650) |

  The two Stockfish matches together: **3612 +/- 49 on the scale of the
  CCRL Blitz list and 3540 +/- 49 on that of the 40/15 list** (96 games; a
  local estimate, not a list rating). 60+0.6 on Nimue is close to the CCRL
  Blitz clock, 2'+1" on hardware about half as fast. The Ethereal rows are
  in brackets and not in the estimate: a score that lopsided measures
  little, and the 10+0.1 row shows how a fast clock stretches a lead.
  The figure from rating-limited Stockfish above is therefore not on the
  CCRL scale: at 5+0.05 that yardstick reads about 350 too low. It still
  compares our own versions with each other.
- The match used the 512-wide test binary loading this network; the
  release build gives the same node count with it, so it is the same
  player.
- Not in this version: a 768-wide network on the same data, +22 over this
  one at equal nodes but 8% slower, so about level on the clock for now.

### 0.2.2 (2026-12-14)

Same search. The network is twice as wide, has more data, and is trained
with weight decay and look-ahead targets.

- Network: (768 -> 512) x 2 -> 1 x 8, trained on 51.0M positions: the
  32.1M of 0.2.1 plus 24M from self-play of 0.2.1, half of them from games
  with random moves in the first 20 plies (less the held-out games and the
  positions with a capture pending). Weight decay 0.1 and look-ahead
  targets at 0.9 are new; learning rate, schedule, passes and result weight
  as in 0.2.1. Output multiplied by 0.646, which puts it at the same size
  as 0.2.1 (k = 170 on the reference file). SHA-256
  `bad42f54878daf9605db1150bc58cd39f8486926b363a1403f1b54b8d440b0c5`,
  output scale 198. Bench 2352076.
- Against 0.2.1 on the clock: **+73 +/- 24 Elo** (105 wins, 43 losses, 152
  draws; 300 games at 5+0.05, one thread, 64 MB hash, `openings` v1, eight
  games at a time on `nimue` with nothing else running).
- Strength estimate against Stockfish 19 limited to a stated rating, under
  the conditions used for 0.2.1 (200 games per level at 5+0.05, one thread,
  64 MB hash, own openings, eight games at a time, nothing else running):

  | | against "3100" | against "3190" |
  |---|---|---|
  | 0.2.2 | 72.5% (119 wins, 29 losses, 52 draws): 3268 +/- 41 | 58.8% (88, 53, 59): 3251 +/- 36 |

  So about 3260 for 0.2.2 on that scale, 45 above 0.2.1, where the direct
  match says 73. A local estimate with the caveats given under 0.2.1, not
  a CCRL rating.
- The wider network searches 13% fewer nodes per second (4.5M against
  5.3M; median of five bench runs each, same idle machine). The match above
  includes that cost. A first single measurement with another 512-wide
  network had said 6%: the bench tree differs from network to network, so
  one run of each is not a speed comparison.
- At 30000 nodes per move the same network was +113 over 0.2.1, and a
  256-wide network from the same recipe and data about +67. On the clock
  +73 is left of the +113. One 300-game match cannot say how much of the
  difference is real, but gains measured at a fixed, small number of nodes
  should be expected to shrink at the depths the clock allows; the clock
  match is the one that counts.
- The frozen hand-written evaluation was not played again: at 95% for
  0.2.1 it no longer measures anything.
- The match used the 512-wide test binary loading this network; the
  release build gives the same node count with it, so it is the same
  player.
- Not in this version: 24M more positions made at half the node budget,
  and networks 768 and 1024 wide, both trained or in training but not
  matched. The search is untouched.

### 0.2.1 (2026-12-14)

Same search, same network shape. The network is trained properly, on more
data, and its output has the size the search plays best with.

- Network: (768 -> 256) x 2 -> 1 x 8, trained on 32.1M positions (10.5M
  from self-play of the hand-written evaluation, 12.5M of 0.1.0, 12.0M of
  0.2.0, less the held-out games and the positions with a capture pending),
  learning rate 4e-3 on a cosine schedule instead of 1e-3 with constant
  decay, 16 passes, result weight 0.1. Output multiplied by 0.652 so that
  sigmoid(evaluation / 170) best predicts the held-out results. SHA-256
  `7fcc1ffdede1c062989c7e83a8f16d42533fe3074ed8f583d69df4a0302a35bd`,
  output scale 196. Bench 2787013.
- Against 0.2.0 on the clock: **+167 +/- 27 Elo** (160 wins, 26 losses, 114
  draws; 300 games at 5+0.05, one thread, 64 MB hash, `openings` v1, eight
  games at a time on `nimue` with nothing else running).
- Against the frozen hand-written evaluation (`scripts/elo.sh`): **+511 +/-
  67 Elo** (368 wins, 8 losses, 24 draws; 400 games at 1+0.01). At 95% this
  yardstick is nearly used up.
- First strength estimate against an outside engine since the rule allowing
  it (`AGENTS.md`): Stockfish 19 with `UCI_LimitStrength` and `UCI_Elo` set,
  200 games per cell at 5+0.05, one thread, 64 MB hash, own openings, eight
  games at a time, nothing else running. Score, then the rating it implies:

  | | against "3100" | against "3190" |
  |---|---|---|
  | 0.2.0 | 49.0% (67 wins, 71 losses, 62 draws): 3093 +/- 37 | 40.0% (51, 91, 58): 3120 +/- 39 |
  | 0.2.1 | 63.0% (93, 41, 66): 3192 +/- 38 | 57.3% (76, 47, 77): 3241 +/- 35 |

  So about 3105 for 0.2.0 and about 3215 for 0.2.1 on that scale. This is a
  local estimate, not a CCRL rating: one opponent, whose limited mode is
  calibrated at a much slower clock and weakens itself by playing
  deliberately worse moves now and then, which no ordinary engine does. Note
  the gain: 110 here against 167 in the direct match. Self-play overstates
  it, as expected.
- Where the gain comes from, at 30000 nodes per move (tables under
  "Experiments and lessons"): the training recipe about +100 on equal data,
  the extra 12M positions about +30, the size of the output about +50.
- The matches used the 0.2.0 binary loading this network; the release build
  gives the same node count with it, so it is the same player.
- Not in this version, trained but not yet matched: weight decay 0.1,
  look-ahead targets, data with random moves. The search is untouched.

### 0.2.0 (2026-12-14)

Same search, same network shape, much better network.

- Network: (768 -> 256) x 2 -> 1 x 8 as before, trained on 18.2M positions
  (10.5M from self-play of the hand-written evaluation, 7.7M from self-play
  of 0.1.0), result weight 0.1 instead of 0.5, 16 passes. SHA-256
  `28a93259ef279d9b5260c78cfce01c8281d5875a8f02c0b65c9f85d2bc5833e1`,
  output scale 128. Bench 2490796.
- Against 0.1.0 on the clock: **+200 +/- 34 Elo** (185 wins, 29 losses, 86
  draws; 300 games at 5+0.05, one thread, 32 MB hash, `openings` v1, eight
  games at a time on `nimue` with data generation stopped).
- Against the frozen hand-written evaluation (`scripts/elo.sh`): **+319 +/-
  37 Elo** (312 wins, 22 losses, 66 draws; 400 games at 1+0.01, same
  conditions).
- At 30000 nodes per move, in a round robin of five networks: this one +61,
  the 0.1.0 network -221 (margins about +/- 70, see the correction under
  "Experiments and lessons").
- The matches used a build of `e095721` with this network. The tagged commit
  also contains later changes that leave the node count unchanged (faster
  start-up, smaller workers, the trainer rewrite), so it is the same player.
- Not in this version: the eleven search ideas behind `f_*` switches are
  still off and untested, and the search constants are still untuned.

### 0.1.0 (2026-12-14)

First complete engine, then the first network.

- Search and hand-written evaluation only (commit `88d640c` and following).
  Bench 2904830.
- First network built in at `a3b3603`: (768 -> 256) x 2 -> 1 x 8, trained on
  10.5M positions from self-play of the hand-written evaluation at 5000
  nodes per move, result weight 0.5, 16 passes. Bench 2676690.
- Measured: a network trained the same way on the first 8.8M positions
  scored +72 +/- 44 Elo against the hand-written evaluation (200 games,
  3+0.03, one thread). The bundled 10.5M network was not matched separately.

## Experiments and lessons

Kept here so nobody has to repeat them. "Fixed nodes" means every move is
searched to a set number of nodes, so the result is independent of machine
load but blind to speed differences.

**Correction, 2026-12-14: the round robins below marked (*) were weaker
evidence than their margins say.** fastchess gives pairing number i of a
round robin the opening i mod (number of rounds). Those runs used 150
rounds with 6 pairings per round, or 100 rounds with 10, so every opening
kept returning to the same two networks, and at fixed nodes that replays
the same game. Each pair of networks really met on 25 openings (first two
tables) or 10 openings (third table and the passes/scale run), repeated 6
or 10 times. The true margins are about 2.4 and 3.2 times the printed ones:
roughly +/- 45 to 50 for the first two tables and +/- 60 to 70 for the
others. What survives that: result weight 0.3 beats 0.5 and 0.7 clearly,
and the 0.1.0 network is far behind every network trained with a low
result weight. What does not: any ordering among weights 0.0 to 0.2, the
gain from 10.5M to 18.2M positions, and 16 against 24 passes. The clock
results for 0.2.0 are unaffected (two players, and games on the clock never
repeat exactly), as is any match between just two players.
`scripts/nets.sh` now runs network round robins with a number of rounds
that has no common factor with the number of pairings, so every pair plays
every opening once. Corrected runs are further down.

**More data helps a lot at this scale.** Same recipe, matched against the
hand-written evaluation at 3+0.03:

| Positions | Result | Games |
|---|---|---|
| 3.2M | -47 +/- 63 | 120 |
| 5.5M | +20 +/- 43 | 160 |
| 8.8M | +72 +/- 44 | 200 |

**Weight of the game result in the training target matters more than
anything else tried so far.** Four networks on the same 10.5M positions,
round robin, 30000 nodes per move, 900 games each (*):

| Result weight | Passes | Elo in the pool |
|---|---|---|
| 0.3 | 16 | +185 +/- 21 |
| 0.5 | 16 | +28 +/- 19 |
| 0.5 | 32 | -26 +/- 20 |
| 0.7 | 16 | -188 +/- 22 |

Leaning on the search score rather than the game result is far better with
this little data, and training twice as long made things worse (the
held-out loss rises too: 0.02187 -> 0.02229).

Second round, lower weights, same 10.5M positions and conditions (900 games
each, positions from `MoruMori-1 openings`) (*):

| Result weight | Elo in the pool |
|---|---|
| 0.1 | +49 +/- 17 |
| 0.0 | +12 +/- 18 |
| 0.2 | +9 +/- 17 |
| 0.3 | -70 +/- 16 |

Third round, on 18.2M positions, with the best 10.5M network and the 0.1.0
network in the pool (800 games each) (*):

| Network | Elo in the pool |
|---|---|
| 18.2M, weight 0.0 | +66 +/- 23 |
| 18.2M, weight 0.1 (became 0.2.0) | +61 +/- 22 |
| 10.5M, weight 0.1 | +39 +/- 19 |
| 18.2M, weight 0.2 | +30 +/- 20 |
| 0.1.0 (10.5M, weight 0.5) | -221 +/- 26 |

So a low weight is right and 0.5 cost about 200 Elo (confirmed on the clock
by 0.2.0 against 0.1.0). Given the correction above, these tables do not
separate 0.0, 0.1 and 0.2 from each other, nor show what the extra seven
million positions were worth.

**Corrected runs (every pair of networks plays every opening once).**
All at 30000 nodes per move with `scripts/nets.sh`; "games" is per network.

Result weight, 18.2M positions, 906 games:

| Result weight | Elo in the pool |
|---|---|
| 0.1 | +42 +/- 17 |
| 0.0 | +30 +/- 17 |
| 0.2 | -2 +/- 18 |
| 0.3 | -71 +/- 18 |

The earlier conclusion stands: 0.0 to 0.1 is best and 0.3 is clearly worse.

Training recipe, 22.6M positions, result weight 0.1 unless noted, 808 games:

| Recipe | Held-out loss | Elo in the pool |
|---|---|---|
| rate 4e-3, cosine, 16 passes | 0.004831 | +40 +/- 19 |
| rate 4e-3, cosine, 32 passes | 0.004826 | +38 +/- 19 |
| rate 4e-3, cosine, 16 passes, result weight 0.0 | (other target) | +1 +/- 18 |
| rate 4e-3, falling by a constant factor, 16 passes | 0.004924 | -13 +/- 18 |
| rate 1e-3, falling by a constant factor, 16 passes (the 0.2.0 recipe) | 0.005149 | -67 +/- 19 |

**The learning rate was four times too low: about 100 Elo.** The network of
0.2.0 was simply under-trained. With too few steps at a useful rate, more
passes looked helpful (see below); at the right rate 16 passes are enough
and 32 add nothing. A cosine schedule, which stays high for longer, beats
the constant-factor decay by about 50. The trainer's defaults are now this
recipe. Other held-out losses from the same sweep, for the record (rate,
schedule, passes, batch if not 16384): 2e-3 exp 0.005021; 8e-3 exp
0.004855; 1.6e-2 exp 0.004948; 2e-3 exp 32 passes 0.004930; 1e-3 exp 32
passes 0.005006; 2e-3 exp batch 8192 0.004950; 4e-3 exp batch 8192
0.004854; 4e-3 exp 32 passes 0.004867; 2e-3 exp ending at 1e-5 0.004994;
1e-3 cosine 0.004943; 2e-3 cosine 0.004870; 8e-3 cosine 0.004871; 4e-3
cosine batch 8192 0.004826. Everything good lands near 0.00483: that is
what this data and this network size can give. Three seeds of the same
recipe differ by 0.3% in held-out loss, so smaller differences mean
nothing. Weight decay could not have mattered at the old rate (it shrank
weights by 3% over a whole run); at the new rate it is about twenty times
stronger and has not been tested separately.

Width, 18.2M positions, the old under-trained recipe, 800 games:

| Hidden | Elo in the pool at equal nodes |
|---|---|
| 512 | +38 +/- 18 |
| 256 | -2 +/- 18 |
| 128 | -36 +/- 19 |

But a 512-wide engine searches roughly 13% fewer nodes per second (rough
figure from a loaded machine), and with the new recipe the 512-wide
network's held-out loss is worse than the 256-wide one's (0.004946 against
0.004831), so part of its lead was only that wider networks suffer less
from under-training. Not adopted; to be repeated at equal time with the new
recipe.

**The size of the evaluation matters as much as its quality.** The search
compares the evaluation with margins in centipawns, so multiplying the
network's output by a constant changes the play. The 0.2.0 network, 808
games each:

| Output multiplied by | Elo in the pool |
|---|---|
| 0.70 | +76 +/- 20 |
| 0.85 | +56 +/- 19 |
| 1.00 | +33 +/- 19 |
| 1.20 | -42 +/- 20 |
| 1.45 | -127 +/- 21 |

The search constants were set while the hand-written evaluation was in use,
and the networks produce larger numbers than it did (the result weight in
training, the mix of data and even the learning rate all move the size).
That reinterprets earlier findings. Result weight, 10.5M positions, 800
games each: weight 0.1 +128 +/- 22; weight 0.5 with its output multiplied
by 0.57, which makes it the same size, +46 +/- 22; weight 0.5 as trained
-184 +/- 22. So of the 310 Elo between the first network's recipe and
weight 0.1, 230 were size and 80 the weight itself. From here on the size
is chosen by match and then held fixed (`train.py --normalise`,
`--output-scale`).

**More data, and data in mixed units.** Scores in the three data files are
in different units: sigmoid(score / k) predicts the game result best at
k = 141 for the hand-written evaluation's searches (gen0), 373 for the
first network's (gen1) and 216 for the second's (gen2). New recipe, 1010
games each:

| Trained on | Elo in the pool |
|---|---|
| gen0 + gen1 + gen2 (32.1M) | +45 +/- 18 |
| the same, each file rescaled to k = 215 | +39 +/- 17 |
| gen1 + gen2, rescaled (21.9M) | +37 +/- 17 |
| gen0 + gen1 (22.6M) | +13 +/- 16 |
| gen1 + gen2, as they are | -39 +/- 18 |
| gen2 alone (9.6M) | -96 +/- 18 |

Adding the 12M positions of 0.2.0 self-play is worth about +30. Rescaling
changes nothing when all three files are mixed and 76 Elo when only gen1
and gen2 are, which is again the size of the output rather than its
quality: unscaled gen1 pulls the network's numbers up.

**Regularisation, 32.1M positions, new recipe** (held-out loss; the first
2% of each file): weight decay 0 0.004534, 0.01 0.004497, 0.1 0.004457;
512 hidden 0.004541; four king buckets with a shared part 0.004964. More
decay helps, a bigger network still does not: the data is the limit.

**What a "5000-node" self-play search really costs.** The search finishes
the iteration in which it passes the budget, so the mean is 10,100 nodes
(depth 10.2), and 38% of searches use more than twice the budget. The hard
cap of eight times the budget is hit by 0.27% of searches. 7.8% of searches
are of positions in check, which are not recorded. In the 12M positions of
gen2, 11.6% have |score| > 1000 and 22% come from games that pass ply 200.

**How small should the output be?** The 0.2.1 network before rescaling
(its evaluation predicts held-out results best at k = 261), 1010 games each:

| Output multiplied by | k | Elo in the pool |
|---|---|---|
| 0.40 | 104 | -23 +/- 16 |
| 0.50 | 131 | +3 +/- 16 |
| 0.60 | 157 | +27 +/- 16 |
| 0.70 | 183 | +9 +/- 16 |
| 0.85 | 222 | +14 +/- 16 |
| 1.00 | 261 | -29 +/- 16 |

A broad top between k = 150 and 220. Pinned at 170 (`train.py --pin-scale`,
now the default), close to the hand-written evaluation's 141 that the
search constants grew up with. When the search is tuned, this is the size
it will be tuned for.

**With the size held fixed, what else matters in training?** All on the
32.1M positions of 0.2.1, every network rescaled to k = 170 on the same
reference positions, 30000 nodes per move. Earlier comparisons of this kind
mixed up quality and size; these do not.

Result weight (808 games each): 0.1 +55 +/- 18, 0.2 +31 +/- 19, 0.3 +14 +/-
18, 0.0 +11 +/- 18, 0.5 -115 +/- 20. So 0.1 it stays, and 0.5 is bad in its
own right, not only through the size of its numbers.

Noise from the random seed (1010 games each, in a pool with three other
networks): three trainings of the same recipe came out at -7, -10 and -12.
The seed is worth a few Elo at most; differences of 20 between recipes are
not seed noise.

Weight decay 0.1 instead of 0.01: +20 +/- 16 against the three seeds'
-10 in that pool, and +16 +/- 17 against -4 for the 0.2.1 network in
another (1010 games each). Twice about +25.

Loss shape (1010 games each, same pool as the second decay result): score
squashed with 250 instead of 400 centipawns per unit +1, with 600 -4;
positions beyond |1500| dropped instead of |4000| +4; error to the power
2.5 instead of 2 -14; the 0.2.1 network itself -4. Nothing there.

Look-ahead targets (see `--lookahead`; 1010 games each): decay 0.75 +6,
decay 0.5 +2, against the seeds' -10. Possibly +10 to +15; not established.

Weight decay sweep and look-ahead with decay (1414 games each, one pool):
decay 0.1 with look-ahead 0.9 +30 +/- 14; decay 0.1 (two seeds) +5 and -1;
decay 0.1 with look-ahead 0.75 +3; decay 0.05 0; look-ahead 0.9 alone -10;
the 0.2.1 network -12; decay 0.2 -17. Decay 0.05 to 0.1 is right, and over
four pools it has been worth +30, +20, +14 and +5 against the 0.2.1
recipe: about +15, less than it first looked. Look-ahead 0.9 with decay
is the best network of the pool, but 0.9 without decay and 0.75 with it
show nothing, so it wants repeating before it is believed.

**Generation 3: 12.0M positions from self-play of 0.2.1** (104,770 games,
34% White wins, 30% draws, 35% Black wins; scores predict results best at
k = 139). Decay 0.1, pinned, 1010 games each:

| Trained on | Hidden | Held-out loss | Elo in the pool |
|---|---|---|---|
| gen0 to gen3 (41.7M) | 512 | 0.004119 | +33 +/- 16 |
| gen0 to gen3 (41.7M) | 256 | 0.004201 | +8 +/- 17 |
| gen1 to gen3 (31.4M) | 256 | (other set) | +7 +/- 16 |
| gen0 to gen3, files rescaled to common units | 256 | (other targets) | +6 +/- 16 |
| gen0 to gen2 (32.1M) | 256 | | -24 +/- 16 |
| the 0.2.1 network (gen0 to gen2, decay 0.01) | 256 | | -29 +/- 16 |

Twelve million positions from the stronger engine add about 33 Elo at
equal nodes. The hand-written evaluation's 10.5M positions no longer
contribute anything, and rescaling the files to common units still does
not matter. And for the first time the wider network is ahead on both
counts, held-out loss and play (+25 at equal nodes; it searches fewer
nodes per second, so the clock has the last word).

**Look-ahead targets hold up on new data.** gen0 to gen3, decay 0.1,
pinned, 808 games each: look-ahead 0.9 +17 and +12 (two seeds), plain
targets -6 and -10 (two seeds), look-ahead 0.95 -12. About +22 for 0.9,
on top of the +28 it showed with decay on the older data. It needs the
decay: without it 0.9 did nothing. So the recipe is decay 0.1 with
look-ahead 0.9; 0.95 looks too far ahead.

**512 hidden on the clock: not yet.** Same data (41.7M) and recipe, 512
against 256 hidden at 5+0.05: +6 +/- 24 (71 wins, 66 losses, 163 draws; 300
games, nothing else running). It searches 6% fewer nodes per second (4.80M
against 5.12M on the bench) and was +25 at equal nodes, so the two
roughly cancel. To be repeated when there is more data.

**Exploration data is worth the same as plain data, and 256 hidden is
full.** The second 12M of generation 3 came from games with random moves
in the first 20 plies (`explore 20`; their results are not used). All
networks: decay 0.1, look-ahead 0.9, pinned; 1010 games each at 30000
nodes.

| network | positions | Elo |
|---|---|---|
| 512 hidden, gen0-3 + exploration | 51.0M | +50 +/- 16 |
| 256 hidden, gen1-3 + exploration | 40.7M | +11 |
| 256 hidden, gen0-3 + exploration | 51.0M | +3 |
| 256 hidden, gen0-2 + exploration | 41.4M | +1 |
| 256 hidden, gen0-2 + plain gen3 | 41.7M | -1 |
| 0.2.1 | 32.1M | -64 |

Swapping 12M plain positions for 12M exploration positions changes nothing
(+1 against -1), and adding both to a 256-wide network adds nothing either
(+3): at about 40M positions that network has no room left. The 512-wide
one does use them: +46 over 256 on the same 51M, where it was +25 on
41.7M. From here on more data only pays with a wider network.

**Width needs data, and cheap positions are worth as much as dear ones.**
Two round robins at 30000 nodes per move, 1010 games per network, all with
decay 0.1, look-ahead 0.9, pinned.

Widths on the same 51M positions:

| network | Elo |
|---|---|
| 512 hidden (the 0.2.2 network) | +25 +/- 17 |
| 512 hidden, another seed | +22 |
| 512 hidden without the hand-evaluation data | -6 |
| 1024 hidden | -9 |
| 768 hidden | -10 |
| 256 hidden (40.7M) | -22 |

With the 24M positions made at half the node budget (2500 instead of 5000
per move, so the same computing time as 12M ordinary ones):

| network | positions | Elo |
|---|---|---|
| 768 hidden, everything | 75M | +43 +/- 16 |
| 512 hidden, everything | 75M | +20 |
| 512 hidden, everything but the hand-evaluation data | 65M | +15 |
| 512 hidden, gen0-2 + the half-budget positions | 56M | -10 |
| 512 hidden, the 0.2.2 network | 51M | -28 |
| 512 hidden, gen0-2 + plain gen3 | 42M | -40 |

- More data still pays at 512 wide: 42M, 51M, 75M give -40, -28, +20.
- 768 hidden is 35 behind 512 on 51M positions and 22 ahead on 75M. At
  equal nodes, that is: it searches 8% fewer per second than 512 (bench
  medians on the idle machine: 256 wide 5.3M nps, 512 wide 4.5 to 4.6M,
  768 wide 4.2M, 1024 wide 3.8M), so on the clock the two are about level
  for now. The wider network becomes the choice as the data grows.
- 24M positions at 2500 nodes beat 12M at 5000 by 30 (-10 against -40),
  for the same computing time, and are no worse than 24M at 5000 (-28).
  Data is generated at 2500 nodes from here on; lower budgets are untested.
- Seeds differ by 3. Dropping the hand-evaluation data costs 31 on 51M
  and 5 on 75M: it stays in.

**Calibrating each phase of the game separately: no.** The same score
means very different chances depending on how many pieces are left: for
the 0.2.1 network, sigmoid(evaluation / k) fits held-out results best at
k = 863 with 2-5 pieces on the board, 334 with 6-9, then 230, 208, 201,
206, 191, 201 for the fuller boards. An extra pawn in a sparse ending is
worth far less than the number says. Multiplying each piece-count bucket's
output so that all fit the same k (smallest bucket x0.30, largest x1.36)
lost: -28 +/- 17 against +17 +/- 19 for the network as it is, with a half
measure (x0.55 to x1.17) at +11 +/- 19 in between (800 games each, 30000
nodes). The search wants the endings' numbers large, probably because
that is what drives it to convert an advantage rather than sit on it.
Code removed.

**Weight decay and look-ahead targets, 32.1M positions** (held-out loss,
then squared error against the result alone): decay 0.01 0.004497 /
0.083686; 0.1 0.004457 / 0.083765; 0.3 0.004737 / 0.084788; 1.0 0.005931 /
0.088298; 512 hidden with decay 0.3 0.004544 / 0.084199. Targets mixed
with the scores of the following positions of the game (`--lookahead`):
decay 0.5 0.004543 / 0.083303; 0.75 0.004705 / 0.082544. Looking ahead
predicts the result better and the position's own score worse, as it must;
whether it plays better is not known yet.

**Wider is better even with little data.** Held-out loss at 5.5M positions:
64 hidden 0.02302, 128 hidden 0.02272, 256 hidden 0.02218. Not yet matched.
At 18.2M positions and result weight 0.1: 128 hidden 0.006740, 256 hidden
0.006514, 512 hidden 0.006418. Doubling to 512 now buys only 1.5% of loss
and costs speed; not yet matched.

**King buckets need more data than we have.** Separate first-layer weights
depending on where the own king stands, 256 hidden, 18.2M positions (losses
on the new held-out set, see below):

| King buckets | Training loss | Held-out loss |
|---|---|---|
| 1 (0.2.0) | 0.00457 | 0.004898 |
| 4 | 0.00417 | 0.005028 |
| 8 | 0.00386 | 0.005210 |
| 4, with a shared part | 0.00388 | 0.004883 |
| 8, with a shared part | 0.00353 | 0.004986 |

Training loss falls and held-out loss rises: each bucket sees too few
positions. Writing each bucket's weights as a part common to all buckets
plus a difference (`--shared-inputs`; the exported file is unchanged in
format) removes most of the damage, and four buckets then break even. Not
matched. Worth repeating at 50M positions and more.

**More passes helped only because the learning rate was too low.** 18.2M
positions, weight 0.1, rate 1e-3, held-out loss after 8, 16 and 24 passes:
0.006777, 0.006514, 0.006429 (old held-out set), and the (flawed, see the
correction) round robin ranked them in that order. See the recipe table
above for what happens at the right rate.

**Training speed.** Computing both layers as dense matrix products instead
of per-position lookups made the trainer 2.9 times faster on the RTX 4090
(3.0M -> 8.6M positions/s at 256 hidden), with gradients identical to 1e-16.
A 16-pass run over 18M positions takes 35 seconds, so the GPU is nowhere
near being the bottleneck: generating games and playing test matches are.

**Held-out losses changed meaning at commit `96aec59`.** Before it the
held-out set was the tail of the last data file, afterwards the last 2% of
every file. The same network scores 0.006515 on the old set and 0.004898 on
the new one. Compare losses only within one of the two. From the commit after
`d0e0ef6` the held-out games are the first 2% of every file instead of the
last, so that the set stays the same while a file is still being written;
that changes the numbers once more, slightly.

**Round the output weights finely.** Storing them at a scale chosen per
network instead of a fixed 1/64 cut the loss caused by rounding from 0.6% to
under 0.2% of the held-out loss.

**Profile-guided builds improve speed without changing search, but measure per machine.**
`scripts/pgo.sh` was 5.9% faster on the v0.1.0 bench at Nimue, and the 0.2.0
build was 3.5% faster there. On the v0.2.3 M2 build, the first seven
alternating runs showed +7.1% at depth 13 and +5.6% at depth 15. A second
seven-run sample showed +2.1% at depth 13 and -1.5% at depth 15. Across both
samples the per-position moves, scores and nodes were identical, but the
speed gain did not reproduce consistently. Do not treat it as an Elo gain
or promote the M2 PGO binary on these measurements. Recheck on an idle
Nimue before using PGO as the release build. `scripts/pgo.sh` now selects
the `llvm-profdata` matching `rustc`; if the Rust component is absent,
install it with `rustup component add llvm-tools-preview`.

**Can the network tell when its own evaluation is unreliable?** Probe only,
nothing in the engine yet: a second linear output on the hidden layer,
trained to predict |search score - static evaluation|. On held-out positions
its prediction correlates 0.45 with the actual error, but |evaluation| alone
correlates 0.60, and among roughly balanced positions (|evaluation| < 150)
the correlation is 0.25. So there is a signal, but a weak one, and the
training data leaves out exactly the tactical positions where it should be
strongest. Parked until the data includes them.

**Rating-limited Stockfish at a fast clock is not the CCRL scale.** Until
2026-12-14 the only yardstick was Stockfish 19 with `UCI_Elo` at 5+0.05,
and it put 0.2.3 at 3255. Against Stockfish 10 and 11 at full strength and
a clock close to CCRL Blitz, the same build is at 3612 +/- 49 on the Blitz
scale (table in the 0.2.3 entry). The likely reason: the limited mode
weakens Stockfish by a wrong move now and then, which costs it the same at
any clock, while every ordinary engine loses depth as the clock gets
shorter, so at a fast clock the limited engine is far stronger than its
label. Three rules follow. Take the scale from `scripts/gauntlet.sh`, and
`scripts/strength.sh` only for one version against another. Pick opponents
we score between 25% and 75% against: the first choice (Stash 32 to 35,
Weiss 1.4 and 2.0, Ethereal 12.00) was made from the wrong estimate and is
too weak to measure with. And play 60+0.6: Ethereal 12.00 went from 87% at
10+0.1 to 81% in the 16 games played at 60+0.6, the direction expected,
though 16 games prove nothing by themselves.

**Recipe changes that other engines use, one at a time at 70M positions:
none helps.** The data and shape of the 0.2.3 network (gen0 to gen3, 3x,
3n; 512 wide), one change each, against the 0.2.3 network itself, which
the default recipe reproduces byte for byte. 30000 nodes per move, 1010
games each:

| Change | Against the default | Held-out error against the score |
|---|---|---|
| (default: result weight 0.1, peak rate 4e-3, no warm-up, all plies) | | 0.003794 |
| result weight 0.2 | -10 +/- 16 | 0.004474 |
| result weight 0.3 | -33 +/- 16 | 0.005388 |
| warm-up over the first 2% of the steps | +1 +/- 16 | 0.003806 |
| peak rate 2e-3, with that warm-up | +4 +/- 16 | 0.003804 |
| no positions before ply 16 | -3 +/- 16 | 0.003821 |

More weight on the game result costs strength in step with what it costs
in agreement with the search score, so 0.1 stays. Engines trained on a
billion positions report 0.3 to 0.5 as best; that is worth another look
past 300M, not before. The other three are inside the margin: nothing to
adopt, and nothing lost by leaving the trainer's options (`--warmup`,
`--min-ply`) off.

**Positions beside the game: +72 Elo for the same generating time (our own
idea, small scale).** A self-play game only visits positions that good play
reaches, while the search asks the network about positions one mistake
away from them all the time. `datagen ... siblings N` therefore takes, from
a game position, one step that the game did not take (drawn towards moves
the search thought nearly as good, `sibtemp`), follows the best replies
until the position is quiet, searches that position with its own small
budget (`sibnodes`, half the game's by default) and writes it after the
game's records with its own score and no result (flag bit 3). The game
itself is untouched.

Test on `caelestia`, 18 threads, network 0.2.2, 2500 nodes per move:
a plain run (20,525,340 positions at 4,776 a second) and a run with one
side position per game position at 1250 nodes (24,005,118 records at 5,880
a second: 12,121,447 of the games, 11,883,671 beside them). Four 256-wide
networks, default recipe, round robin at 30000 nodes, 3030 games each:

| Network | Data | Positions trained on | Elo in the pool |
|---|---|---|---|
| B | the run with side positions | 21.24M | +116 +/- 10 |
| C | plain, the same generating time (19,498,034 positions) | 15.45M | +21 +/- 10 |
| Bg | the game positions of B's run alone (`--no-siblings`) | 9.60M | -63 +/- 10 |
| A | plain, as many game positions as B's run has | 9.61M | -72 +/- 10 |

Head to head, B against C: **+71.9 +/- 11.9** (905 wins, 493 losses, 622
draws; 2020 games, 30000 nodes).

What it says. Bg and A agree, so the games of such a run are worth what
plain games are, and the gain is the side positions. Most of it is
quantity: a side position costs half a game position, is always quiet
(23% of game positions are dropped for a pending capture), so the same
time yields 1.37 times the usable positions, and going by A against C
(+93 for 1.61 times the positions) that alone is worth about 60. Whether
their kind adds to that is inside this test's margin. What is not known
yet: the size of the gain at 150M positions and 512 wide (data is worth
less per doubling there), at 1250 nodes per move, and for other ratios,
temperatures and budgets. The laptop spends the night of 2026-12-14 on
two such runs side by side (2500 and 1250 nodes, 9 threads each, network
r004 of the loop) so that the budgets can be compared at equal time.

**A 1250-node position is worth a little less than a 2500-node one, and
costs half.** From the loop's alternating segments, 512 wide, default
recipe: segments 1 and 3 (40.0M positions at 2500 nodes per move) against
segments 2 and 4 (40.0M at 1250). At 30000 nodes the half-budget network
scored **-17 +/- 16** (326 wins, 376 losses, 308 draws; 1010 games). The
generator made the 2500-node segments at 10,600 positions a second and the
1250-node ones at 22,200, so for the same time the half budget gives twice
the positions, and at this size twice the data has been worth far more
than 17 (rounds r001 to r004 of the loop: 1.76 times the data, +67). So
the cheaper position wins on the clock that matters, generating time. Not
a clean test: segment 3 was played by network r002 and segment 4 by r003,
and the equal-time comparison (80M against 40M) could not be run because
the machine was switched off for the night. The question of how far down
this goes is open: 72 minutes at 625 nodes were made on the laptop the
same night.

**The loop's first night: +67 over the 0.2.3 network in two and a half
hours.** `scripts/loop.sh`, 2026-12-14 from 21:30, stopped by hand at 23:49
because the desktop was switched off for the night. It generates 20M
positions at a time with the best network so far (30 threads, 2500 and
1250 nodes per move in turn), trains a 512-wide network from scratch on
everything (the 70.0M of 0.2.3, the laptop's 20.5M, and its own segments),
plays it against the best and against the 0.2.3 network (1010 games each
at 30000 nodes) and promotes it at +7 or more.

| Round | Positions | Held-out loss | Against the best before it | Against the 0.2.3 network | |
|---|---|---|---|---|---|
| r001 | 75.9M | 0.003941 | +4 +/- 16 | +4 +/- 16 | kept |
| r002 | 98.9M | 0.003757 | +36 +/- 16 | +36 +/- 16 | promoted |
| r003 | 117.9M | 0.003655 | +14 +/- 15 | +43 +/- 15 | promoted |
| r004 | 133.7M | 0.003572 | +13 +/- 15 | **+67 +/- 17** | promoted |
| r005 | 149.5M | 0.003542 | +7 +/- 15 | +62 +/- 15 | kept |

The best network is r004 (`nets/loop/best.nnue` on Nimue, SHA-256 starting
`f41bc9f66d1fe6e5`; not in git, not released: a release needs its match on
the clock, and by the two releases before it about two thirds of a
fixed-node gain arrives there). Four segments were completed, 80.0M
positions: 10,600 a second at 2500 nodes and 22,200 at 1250 with all
cores, less while the fast cores were lent to the strength matches. More
data kept paying at every step up to 134M; the last 16M added nothing
that 1010 games can see.

**Search switches at fixed nodes, first screens (2026-12-14/15, M2): two
leads, one rejected.** Each switch against the same tune build without it
(`392e33b` and `c78ab98`, which play identically with the new switches off;
the 0.2.3 network), 20,000 nodes per move, own v1 openings, adjudicated,
SPRT `0 10` (normalised) capped at 2,000 or 4,000 games. Fixed-node games
play the same on the M2 as on Nimue, but at these sizes the margins are
wide, so only a large effect shows. Damián stopped the queue after two
hours: the M2 is too slow for this; the rest is listed in `TODO.md`.

| Switch | Games | Elo | Reading |
|---|---|---|---|
| `f_eval_hist` (quiet history from the evaluation swing) | 520 | +28.8 +/- 23.7 | best lead, stopped early: test first |
| `f_cont_corr` (continuation correction history) | 4000 | +4.6 +/- 7.8 | leans positive |
| `f_nmp_cut` (null move only at cut nodes) | 1014 | +0.3 +/- 17.1 | nothing visible (stopped) |
| `f_piece_corr` (minor/major correction history) | 2000 | -0.2 +/- 11.2 | nothing visible |
| `f_fh_damp` (fail-high damping) | 2260 | -0.8 +/- 11.4 | nothing visible (stopped) |
| `f_prior_hist` (bonus for the opponent's last move when every reply failed low) | 1050 | -22.2 +/- 16.0 | rejected by the SPRT: leave off |

Stopped runs were scored from their PGNs. None of this changes a default.
Why the two leads (hunches, not results): `f_eval_hist` rewards a quiet
move whose evaluation swing favoured the mover, which teaches the history
tables at every node rather than only at cutoffs, and +28.8 is outside its
margin even at 520 games, though short runs often shrink. `f_cont_corr`
corrects the evaluation by the last two moves played, which the pawn and
non-pawn corrections cannot see; a few Elo is what such tables usually
bring, below what 4,000 games can tell from zero. `f_prior_hist` losing
clearly is the surprise: it is common practice elsewhere, and why it loses
here is not known.

**The same switches on Nimue at 30,000 nodes (2026-12-15): three pass
alone, and together they are worth no more than one.** Each switch against
the same tune build without it (`ea64d04`, bench 2461426, the 0.2.3
network), 30,000 nodes per move, own v1 openings, adjudicated, SPRT `0 10`
(normalised) capped at 2,000 games, 32 games at a time
(`scripts/screen.sh`). The whole list took 22 minutes: about 900 games a
minute.

| Switch | Games | Elo | Reading |
|---|---|---|---|
| `f_cutoff_cnt` (one ply more reduction when the child node has had more than three cutoffs) | 806 | +35.9 +/- 17.4 | H1 accepted |
| `f_eval_hist` (quiet history from the evaluation swing) | 958 | +29.8 +/- 15.3 | H1 accepted |
| `f_cont_corr` (continuation correction history) | 1534 | +19.7 +/- 12.1 | H1 accepted |
| `f_capt_fut` (futility pruning of captures) | 2000 | +4.0 +/- 11.1 | undecided |
| `f_pawn_hist` (pawn-structure history in quiet ordering) | 2000 | +3.7 +/- 10.6 | undecided |
| `f_rfp_ttpv` (no reverse futility at former PV nodes) | 2000 | +2.8 +/- 10.6 | undecided |
| `f_qs_exact` (exact bound from quiescence at PV nodes) | 2000 | +0.4 +/- 10.5 | undecided |
| `f_halfmove` (evaluation shrinks with the fifty-move counter) | 2000 | -0.5 +/- 11.1 | undecided |
| `f_tt_strict` (stricter depth for hash cutoffs) | 1668 | -11.9 +/- 12.1 | H0 accepted |
| `f_mat_scale` (evaluation shrinks with less material) | 1616 | -12.0 +/- 11.8 | H0 accepted |

The winners together, each combination against the build with all off:

| Switches on | Games | Elo | Reading |
|---|---|---|---|
| `f_eval_hist` + `f_cutoff_cnt` | 692 | +40.4 +/- 18.1 | H1 accepted |
| `f_eval_hist` + `f_cont_corr` | 824 | +34.7 +/- 16.9 | H1 accepted |
| all three | 942 | +30.7 +/- 15.7 | H1 accepted |
| `f_cont_corr` + `f_cutoff_cnt` | 1164 | +25.7 +/- 14.4 | H1 accepted |

No default is changed yet. What is measured: each of the three beats the
build without it, and every combination does too. What is not: that a
second or third adds anything to the first. All seven figures lie between
+20 and +40 with margins of 12 to 18, so they cannot be told apart, and an
SPRT stopped at H1 overstates its Elo. Which to keep needs matches of one
combination against another (all three against the best pair, the pair
against `f_eval_hist` alone), on the 0.2.4 network once it is in `main`.
`f_cont_corr` measured +4.6 +/- 7.8 on the M2 at 20,000 nodes and +19.7
+/- 12.1 here at 30,000: the two overlap only at their edges, so its size
is the least certain. All of this is at fixed nodes, which does not charge
`f_cont_corr` for its extra table lookups; the others cost nothing per
node. `f_prior_hist` is deleted (bench unchanged).

**The best pair made permanent (2026-12-15).** `f_eval_hist` and
`f_cutoff_cnt` are now part of the search, on the strength of the pair's
SPRT above (+40.4 +/- 18.1, 692 games, H1 against all switches off; each
alone also passed). Both cost nothing per node, so the fixed-node result
should hold on the clock. Bench 2461426 -> 1532713: the extra reductions
take 38% off the depth-13 tree. One side effect: with the hand-written
evaluation, king and queen against king is now first seen as a mate at
depth 21 (239,150 nodes) instead of 16 (118,745), so the unit test asks
for depth 22. `f_cont_corr` stays a switch: whether it adds anything to
the pair is the open question (all three measured +30.7 +/- 15.7).

**New switches on the M2 (2026-12-15, 30,000 nodes, same conditions as
Nimue's).** Damián had the M2 stop running matches during the second, to
keep its compute for other work.

| Switch | Games | Elo | Reading |
|---|---|---|---|
| `f_corr_unc` (futility margins grow by the correction applied; one ply less reduction per 16 cp of it) | 880 | -24.9 +/- 15.9 | H0 accepted: deleted |
| `f_hindsight` (one ply more after a deep reduction, one less after the mover clearly worsened) | 584 | +11.3 +/- 21.7 | stopped, undecided (scored from the log) |
| `f_post_lmr` (continuation history taught by the verification of a reduced search) | 0 | | not run |

`f_corr_unc` made the depth-13 tree 32% larger: wider margins and fewer
reductions cost more nodes than the uncertainty saved.

**Cheaper positions win at equal generating time, down to 625 nodes.**
Two tests on the laptop's files of the night of 2026-12-14, both 30000
nodes per move, round robins with every pair on every opening once
(2020 games per network).

625 nodes against 2500, network 0.2.2, 18 threads, 256 wide, default
recipe. Q is `data/exp/q625.bin` cut to the 4,082 seconds that network C's
plain data took (87.9M of its 92.5M records); B and C are the networks of
the side-position test above:

| Network | Data made in the same 68 minutes | Elo in the pool |
|---|---|---|
| Q: 625 nodes, no side positions | 87.9M records | +74.8 +/- 12.1 |
| B: 2500 nodes with side positions at 1250 | 24.0M | +11.5 +/- 12.1 |
| C: 2500 nodes, plain | 19.5M | -86.9 +/- 12.1 |

2500 against 1250 with side positions, network r004, 9 threads each,
running side by side for the same night (so equal time), 512 wide, each
network trained on its file alone:

| Network | Data | Elo in the pool |
|---|---|---|
| b: 1250 nodes, side positions at 625 (`night-b.bin`) | 155.2M records | +22.2 +/- 11.1 |
| r004 (the loop's best, 133.7M positions, for scale) | | -6.4 +/- 11.1 |
| a: 2500 nodes, side positions at 1250 (`night-a.bin`) | 74.0M records | -15.8 +/- 11.3 |

So at this scale quantity beats depth: 625 nodes gave about 160 over 2500
for the same machine time, and 1250 about 38 over 2500. One night of the
laptop at 1250 alone trains a network level with r004. Data is generated
at 625 nodes with side positions (at 312) from 2026-12-15 09:20 UTC on
Nimue and the laptop. Not known: 312 nodes, 625 with side positions
against without, and whether the trend turns at a billion positions; the
node budget is in every file name, so equal-time slices can be compared
again then.

**Networks on everything, and the first clock results of 2026-12-15.**
Trained on 377.3M positions (gen0-3, 3x, 3n, the loop's five segments,
the laptop's plain 20.5M, `sib.bin`, `night-a`, `night-b`), default
recipe: 512 wide held-out loss 0.003381, 768 wide 0.003292.

| Match | Clock | Games | W / L / D | Elo |
|---|---|---|---|---|
| r004 network, 0.2.3 binary, against 0.2.3 | 5+0.05 | 600 | 195 / 98 / 307 | +56.7 +/- 16.0 |
| 512 on everything against r004, both `9241204` | 30000 nodes | 1010 | 326 / 260 / 424 | +22.7 +/- 15.5 |
| `9241204` (f_eval_hist, f_cutoff_cnt on) with the 512 on everything, against 0.2.3 | 5+0.05 | 600 | 191 / 96 / 313 | +55.5 +/- 15.4 |

All on Nimue's fast cores (0,2,..,14), one thread, 64 MB, `openings` v1,
data generation on the slow cores only. The last row is about 40 below
what the parts predicted (r004's +57, two thirds of +23 for the network,
two thirds of the pair's +40 for the search). Checked and ruled out:
both binaries load the given network (identical `eval`); the new search
is not slower per node; transparent huge pages were already `always` on
Nimue; every other switch in `9241204` is off by default. A clock match of
the same r004 network with the new search against the old one is
running to settle it (after 80 games: -26 +/- 45).

Outside engines, measurement only (`AGENTS.md`), games kept out of
training: r004 on the 0.2.3 binary against Stockfish 11 at 60+0.6,
eight at a time on the fast cores: 120 games, 43 wins, 11 losses, 66
draws, 63.3%, +94.9 +/- 35.2, so about 3660 on the CCRL Blitz scale
(0.2.3 scored 53.1% in 48 games). For fun at 2+0.02: 1000 games, 732 /
82 / 186, 82.5%, +269 +/- 22: a fast clock stretches the lead, as before.

**Measurements made before the project-only rule** (kept as history; since
2026-12-14 outside engines are allowed again for strength estimates only,
see the 0.2.1 entry): against Stockfish limited to a stated rating at 5+0.05, the
hand-written evaluation scored 90% against "2400", 57.5% against "2800" and
31.9% against "3100" (80 games each); the first network scored 48% against
"2900" and 24.5% against "3190" (100 games each, on a heavily loaded
machine). The matches in the first two tables above also used a downloaded
opening set; later tests use `MoruMori-1 openings`.
