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

What the words in the results mean (more in `docs/testing.md`):

- `+/-` is the 95% margin. `60+0.6` is 60 seconds a game and 0.6 more a move.
- Ptnml: how many pairs of games (one opening, both colours) brought our side 0,
  1/2, 1, 1 1/2 and 2 points.
- Node clock: a build pays for the nodes it searches, at the speed measured for
  it, so other work on the machine does not disturb the match.
- H1, H0: a test that ends a match early had seen enough, for (H1) or against
  (H0) the change. Such a result leans towards its verdict; "without the lean"
  is our estimate of the figure with that taken off.
- Book v4: our own openings, in which one side already leads a little. Book v5: v4
  without the openings in which it leads too much.
- SPSA: a way to tune many numbers at once by games.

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
   --notes-file <the entry>`: a release page in this repository, so
   the versions can be read on GitHub. `scripts/ccrl.py publish` adds the
   tested ZIPs to it, only on request.

## Versions

### 0.3.5 (a draft, not released)

What the next version has so far. Nothing here is out yet, and the whole has not yet been
measured against 0.3.4 itself. The networks are those of 0.3.4; the search plays other moves
with one thread too, and the bench goes from 968910 to 1417921.

Against `54e284ae`, which has the steps for several threads below and plays as 0.3.4 with one,
at 60+0.6 on the real clock, no game lost on time:

| threads | Hash | book | games | wins | losses | draws | Ptnml | Elo | run |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 64 | v7 | 4,000 | 324 | 307 | 3,369 | [0, 191, 1601, 208, 0] | **+1.5 +/- 3.4** | 53124742320 |
| 1 | 64 | v5 | 2,000 | 380 | 368 | 1,252 | [0, 153, 682, 165, 0] | **+2.1 +/- 6.1** | 53124758681 |
| 4 | 256 | v7 | 3,950 | 261 | 239 | 3,450 | [0, 152, 1649, 174, 0] | **+1.9 +/- 3.1** | 53195066868 |

None of the three is beyond its margin. It searches 5.2 to 5.7% fewer positions a second,
which is in these results. In the last of them one machine of 80 was lost with its 25 pairs.
What came after the measured build (`4abe6138`) concerns only how apps tell the time.

**In so far, for the search with any number of threads:**

- **Thirty numbers of the search moved**, by the last tune and a night of games in which they
  were dealt by coin: +4.8 +/- 4.4 with four threads, +1.0 +/- 3.4 with one (60+0.6, real
  clock, book v5). Most of the lost speed comes with them.
- **How deep a late quiet move is searched goes by its place among the quiet moves.** Until
  now the captures before it counted too. What is left out altogether still goes by the place
  among all moves.
- **The search of captures no longer stores "at least" as "at most".** Where the table said
  that a position is worth at least so much and no move did better, the same score went back
  as a ceiling, over better results as well.
- **Exchanges count uncovered checks and promotions on the way.** After a move that uncovers a
  check only the king can take back, and a pawn that takes on its last rank becomes a queen.
  Held against fully legal exchanges over 1.57 million moves, the wrong answers for uncovered
  checks went from 30.4% to none.

**In so far, for the clock of apps:**

- After `ponderhit`, a search past the hard limit of its clock answers at once; it could take
  a whole new limit, up to 12.7 seconds at 60+0.6.
- `go infinite` with clock times beside it thinks until `stop`.
- An app that tells only the opponent's clock gets our moves at the pace of that clock, its
  increment with it, and his thinking is no longer taken for a delay of the app.
- The node clock goes on when each position comes as a bare FEN (`NodeTime`, for tests only).

**In so far, three things for more than one thread:**

- **The threads share what they learn about the network's mistakes** (Damián's side). The
  search notes how far the network's score was off for a kind of position, such as the same
  pawns or the same last moves, and mends the next one by it. Each thread did that for
  itself, though they mostly look at the same positions. Now all teach and ask one set of
  tables. Against 0.3.4, four threads, real clock 60+0.6, Hash 256, book v5: **+3.3 +/- 4.2**
  (4,000 games, 793 wins, 755 losses, 2,452 draws, Ptnml [0, 280, 1402, 318, 0], run
  52713427938, fork), no loss on time.
  - By the line set before the games it is in: an LLR above 0, and it is 1.17. The test itself
    asks 2.94 and was not passed: the worth lies between -1 and +7 Elo, most likely above
    zero. In an earlier trial, among other ideas and with the numbers of 0.3.3, it had read
    +5.8 +/- 3.0.
  - It searches 2.3 +/- 0.2% fewer positions a second there, which is in that result. The
    machines of this match have fewer real cores than threads. Other machines and other
    numbers of threads were not measured in games.
  - It takes 6 MB of memory more with four threads and 24 MB at the most. With one thread
    nothing changes.
  - Others have like ideas: Stockfish, which names Caissa as the first, Reckless,
    PlentyChess, Integral, Igel, Halogen, Stormphrax and Berserk.

- **The helpers search with nine numbers a little different** (Damián's side): mainly, they
  leave late quiet moves out by their number a little sooner and cut whole nodes with a little
  more care. The first thread keeps the numbers of 0.3.4. As one set among other ideas dealt
  into the same games, four threads, real clock 60+0.6, Hash 256, book v5: **+2.8 +/- 2.1**
  (8,338 pairs of games, runs 52777200180, fork, and 52778483997), with the 1.0% of speed that
  it costs in it. No match of its own over 0.3.4.
- **The tables that the threads share lie on huge pages** (Damián's side), as a thread's own
  do: 0.36 +/- 0.13% more positions a second with four threads in half of those games. Only on
  Linux was it measured.

And one step that leaves every move as it was:

- **A capture that takes back is one step** (Damián's side). A piece that lands and is taken
  at once no longer goes into the sums of the network and out again. Less time for a position
  in whole games: 0.31 +/- 0.17% on six x86 machines and 0.89 +/- 0.14% on two with ARM, each
  build with a profile (run 52708966597, fork). Like idea: Stockfish had one in 2025 and has
  removed it since.

**Tried for it and not taken** (each has its record in `EXPERIMENTS.md`), at 60+0.6 with one
thread where nothing else is said:

- Networks chosen from longer last stages: 0.52% less error where 0.6% was asked, no match.
- More time for a move, `tm_travel` 890 in place of 740: -2.3 +/- 4.4 (4,000 games).
- A repaired lesson for quiet moves with a tune around it: +1.3 +/- 3.1 (8,000 games).
- Seven more rules of the search and two of its rules left out, in long games at a fixed number
  of nodes, each less its price in time: no new rule reached the +1.5 that was asked, and
  neither could be left out for nothing.
- A coarser question for later moves behind a better one: -6.4 +/- 3.4 at 10+0.1 (8,000 games).

### 0.3.4 (2026-12-29)

The search was tuned once more, this time in long games, and searches with several threads
have a second set of networks, so that not all threads make the same mistakes. The engine is
also faster, and it has some repairs. With one thread the networks are those of 0.3.3.

**It reads 9.8 +/- 3.1 Elo above 0.3.3 with one thread and 9.7 +/- 4.3 with four.** That is
against ourselves. Against 18 engines of the CCRL Blitz list it scores 50.4% in 6,720 games
with one thread, about **3763 +/- 4 on the scale of the CCRL Blitz list and 3613 +/- 4 on
that of the 40/15 list**. 0.3.3 had 3760 and 3610 in the same games, so only about 3 of the
10 Elo show against others, and that is inside the margins.

- These games were read after the release (60+0.6, Hash 64, the published Linux file, run
  52545848720; no loss on time). The margins hold the chance of the games and that of the
  list's own numbers, not that the testers use other openings, clocks and machines.
- The same games had been played before by a build without a profile (run 52514229648): 50.2%,
  3761. We had written down beforehand that the published file counts.

**Download:** Assets, below, on the page of this version among the
[releases of MoruMori-1](https://github.com/VSHT3/MoruMori-1/releases).

**The whole version against 0.3.3** (bench 968910; 0.3.3 has 1276886), real clock 60+0.6, Hash
256, book v5, no loss on time:

- One thread: **+9.8 +/- 3.1** (8,000 games, 1,675 wins, 1,449 losses, 4,876 draws, Ptnml
  [0, 562, 2650, 788, 0], run 52422973555), the test was passed (LLR 12.5, asked 2.94). In
  these games it searched 6.1% more positions a second.
- Four threads: **+9.7 +/- 4.3** (4,000 games, 800 wins, 688 losses, 2,512 draws, Ptnml
  [0, 258, 1372, 370, 0], run 52464665452), passed too (LLR 6.5). The machines of this match
  have fewer real cores than threads.

What changes the moves, with one thread too:

- **The numbers of the search, tuned in long games** (the tune: Damián's side; the match was
  sent and read by Alexander's). 131 numbers were tuned together by SPSA, first at 20+0.2 and
  then at 60+0.6, and 116 of them moved. Real clock 60+0.6, one thread, Hash 256:
  **+6.9 +/- 3.1** (8,000 games, 1,655 wins, 1,496 losses, 4,849 draws, Ptnml
  [0, 585, 2672, 742, 1], LLR 7.9, run 52372615727). The new numbers also make the search 2.8%
  faster, which is in that result. The second half of the tune alone looked no better than
  chance in its own figures; only the match could tell.
- **A price of it.** In one ending where a pass must not be believed, the search now sees the
  truth from depth 6 on, before from depth 5. A harder one, a win by zugzwang that 0.3.3 found
  in 24 of 24 trials, is still found in 24 of 24.
- **A draw at hand.** A side that can bring back an earlier position can have a draw, so for
  that side the position is worth at least a draw. When the search asked whether it is worth
  more than that, the answer could still be a score below the draw, in 1.7% of such positions,
  and the hash table then remembered the move that had led there as better than it is. Now the
  answer is never below the draw. No match shows a gain, and we expect none: together with one
  more small repair, which is not in, it read -7.4 +/- 16.1 in 280 games at 400,000 nodes a
  move, which leaves open whether it gains or costs a little. With the numbers of 0.3.3 it
  moves the bench from 1276886 to 1270577.

One thing for more than one thread:

- **A second network for half of the threads.** Every second helper thread asks networks of
  another training run. They err in other places, and what one thread finds the others read in
  the common hash table. The same engine with against without, four threads, real clock
  60+0.6, Hash 256, book v5: **+6.3 +/- 4.2** (4,000 games, 806 wins, 734 losses, 2,460 draws,
  Ptnml [1, 266, 1393, 340, 0], run 52145608131, fork), and the test was passed (LLR 3.65).
  The 2% of speed that it costs is in that number. So it helps, by anything from 2 to 10 Elo.
  Before, with other networks for these threads, it had read +9.4 +/- 3.1 at 10+0.1, beside
  other ideas in one trial, and +4.3 +/- 6.1 in a match at 60+0.6 (2,000 games). Other numbers
  of threads were not measured.
  - With one thread nothing changes: the same moves, and the second network is not in memory.
    With more it takes about 72 MB, and a tenth of a second once, when `Threads` is set.
  - The files for PCs have about 85 MB instead of 43. The one for phones and ARM does not
    have it. Who builds the engine leaves it out with `--no-default-features`; the option
    is `HelperFile` ([docs/using.md](docs/using.md#options)).
  - Like idea: Triumviratus has helper threads that evaluate differently.

Steps that leave every move as it was:

- What the scores of all quiet moves share is read once and no longer for each move, with AVX2
  (Damián's side): 0.54 +/- 0.24% less time for a position in a build with a profile, as the
  files are released, and 0.35 +/- 0.28% in a plain one (EPYC 7763).
- The Linux file for PCs stands at a fixed address in memory, so that its code names its
  tables directly (Alexander's side). With a profile: 1.20 +/- 0.18% less time for a position
  on an EPYC 7763 with AVX2, 0.79 +/- 0.08% on a Xeon 8488C with AVX-512 and 0.47 +/- 0.25% on
  the slow cores of a 13900K. The files for Windows, for Android and for ARM Linux are built
  as before.

- The threat rows that a move adds are asked for as soon as both sides' rows are known, a
  moment before they are summed, with AVX2 (Alexander's side): 1.0 to 1.5% less time for a
  position on two Intel processors, and 0.8 to 0.9% on an EPYC 7B13, before a last repair that
  was timed on the Intel ones alone. We found it when we ported the engine to another
  programming language for a try. The AVX-512 build and the file for ARM do not do it.
- Some smaller ones (both sides): the hash table is asked without a guess for the right slot, a
  pass keeps no sums of its own, and the list of what a move changes is laid out anew.

And one that is for few people so far, because Windows gives nobody the right by itself:

- **Large pages on Windows** (written by Damián's side, timed by Alexander's). If your account
  has the right "Lock pages in memory", the hash table, the networks and what the threads
  remember now lie on pages of 2 MB, as they do on Linux. On three hosted machines that brought
  4.6, 7.7 and 17.3% more positions a second with one thread and Hash 64, 256 and 1024, and
  5.6, 6.9 and 10.3% with four threads. The engine then says `info string N MB in large
  pages`. Without the right nothing changes: 0.17 +/- 0.48% less time for a position. How to
  switch the right on: [docs/using.md](docs/using.md#large-pages-on-windows).

A repair for large hash tables on Linux (Alexander's side):

- Where the free memory lies in small pieces, as after days of work, Linux clears the room for
  every page of 2 MB that a program asks for. On a machine of ours a hash of 4 GB took 12 to 26
  seconds that way and one of 8 GB 12 to 31, and 16 GB with one thread was not ready after two
  minutes, so an app may have given up on the engine. It can touch the usual sizes too: of 16
  starts with the default of 256 MB the slowest took almost 9 seconds, and of 10 with 1 GB 18.
  Most took a fraction of a second. Now the engine waits 2 seconds for such pages and a quarter
  of a second more for each gigabyte, and takes the rest as it comes: at most 3.3 seconds in as
  many starts with 256 MB and 4.4 with 1 GB, about 4 for 4 GB and 4 to 8 for 8 GB. What is played
  is the same.

And two repairs of what a search answers when its time is up. No match was played for them; we
expect no Elo:

- When a second look at a position took back a new best move, a stop shortly after could still
  play that move. Now the engine stays with the move it had before. It is rare: 5 of 2,400
  searches that we stopped at chance numbers of positions.
- When the time is up and the best move holds with an even better score, the engine plays it
  without working out how much better. That score is a lower bound and now says so; before, it
  stood there as exact. About a quarter of the searches on a clock end like this.

**Not taken:**

- Guessing the evaluation of clear positions instead of asking the network: 4% faster, but
  -5.7 +/- 6.1 at 60+0.6 (2,000 games).
- A mend of how quiet moves are praised and blamed. Since 0.2.8 our networks see nearly every
  quiet move as a small loss, so the search blames nearly all of them. Measured against what
  a quiet usually loses it read -1.6 +/- 6.1 at 60+0.6, against the other quiets of the same
  position -1.4 +/- 5.9 (2,000 games each). The other numbers were tuned around the fault, we
  think, so it needs a tune of its own.
- Seventeen new rules, tried together in 102,000 games: none passed.
- Networks that knew the castling rights from their first step: +1.2 +/- 6.4 at 60+0.6 over
  those of 0.3.3 (2,000 games), level.
- A search that begins a few depths below where the last one of the game ended: before it had
  a guard it read +16.7 +/- 2.5 Elo at 10+0.1 on the node clock, but with it -6.1 +/- 6.2 at
  60+0.6 on the real one (1,950 games).

### 0.3.3 (2026-12-27)

Three networks instead of two: one for boards with 22 men and more, and for emptier
boards one as long as a queen is there and one when there is none. The one for full
boards now sees who may still castle. 131 numbers of the search were tuned again and six
rules are new in it, two more help several threads, and the shortcut that goes wrong
in zugzwang has a check of our own.

**It reads 22.1 +/- 6.7 Elo above 0.3.2 at 60+0.6.** That is against ourselves. Against five
engines from near the top of the CCRL Blitz list it scores 50.5% in 2,520 games, about
**3762 +/- 8 on the scale of the CCRL Blitz list and 3616 +/- 8 on that of the 40/15 list**.
By our own measurement that is 10 more than 0.3.2 had on the Blitz scale, and the first
version of ours above one half against them.

- **Three networks, chosen by men and queens** (the division by queens and the engine for
  it: Damián's side; training and networks: Alexander's side). Up to 21 men one network
  had to know boards with queens and boards without, and it was the weaker of the two in
  0.3.2. Now each kind has its own. It does not matter whose queen it is. Each position
  still pays for one evaluation.
  - In the matches of this point all three came from one training run on 5.89B positions of
    our own games (`pp1024g8g`). Those in this version come from the next run, see the
    next point. A third of its looks went to games of 0.3.0 and 0.3.1, in the run before
    only 8%. Its last stage was run three times: with the positions of 20 to 32
    men, with those of 2 to 23 men and a queen, and with those of 2 to 23 men without.
  - Against the two networks of 0.3.2, the same engine on both sides, real clock 60+0.6,
    Hash 256, book v5: **+11.8 +/- 6.5** (2,000 games, Ptnml [0, 147, 640, 211, 2], run
    51953738367, fork). The test was passed (LLR 3.76, asked 2.94).
  - Where that comes from, node clock 10+0.1, 4,000 games each: the division by queens
    alone **+7.2 +/- 4.8** (Ptnml [7, 327, 1244, 420, 2]), the new run with two networks
    against the two of 0.3.2 +4.1 +/- 4.9 (Ptnml [6, 364, 1215, 407, 8]).
  - When the last queen goes, another network takes over, and both have to mean the same
    by a lead. At first a lead kept 0.80 of its size there, in one single network it
    keeps 0.87. So both were sized at 52,167 queen trades of our own games, and now it
    keeps 0.88.
  - The price: the third network costs 2.5% of the speed, which all these results have
    in them. The engine needs about 18 MB more memory. The file has 41.6 MB, before 36.4: it
    leaves out rows of numbers that no board can ask for, such as those for queens in
    the network without queens. Whole it would have 54.6 MB. Older versions refuse this
    form. For a PSP or a 3DS the engine is built with fewer networks
    (`consoles/README.md`).
  - Others have like ideas. Caissa chooses the layers after the first by the number of
    pieces and by whether queens are there; Triumviratus 8.0 chooses its input weights by
    the number of men, 8.1 and 9.0 by material; Stockfish 16.1 to 18 choose a whole network
    by the balance of material. Three whole networks by men and queens, the form of the
    file and the way they are kept ready near a border are ours.
- **The network for full boards sees who may still castle** (engine: Damián's side;
  training: Alexander's side). Until now a king at home that may castle and one that may
  not looked the same to our networks. Now a rook that may still castle stands a second time on
  its square, as a pawn of its own colour. No real pawn can stand there, so the numbers
  for it lay unused, and the file does not grow.
  - Trained on the same positions in the same order, once with the rights and once
    without: with them the score is 3.0% nearer to its goal, on 5.9M positions with 22 to 32
    men that no network had seen. Where the side to move had lost the right, the old score
    leaned 33 centipawns to one side on average, the new one 1.
  - The three networks with it against the three from before, the same engine on both
    sides, real clock 60+0.6, Hash 256, book v5: **+7.1 +/- 6.5** (2,000 games, Ptnml
    [0, 159, 642, 198, 1], run 51996317722, fork). No bound was reached (LLR 1.95, asked
    2.94). It costs 0.2 +/- 0.2% of the speed.
  - That holds a new training run too (`pp1024g8h`, on 8.68B positions of our own
    games); all three networks of this version come from it. Apart from each other, 4,000
    games each at 10+0.1 on the node clock: the rights **+6.0 +/- 4.8** (Ptnml
    [7, 340, 1236, 411, 6]), the new run +1.7 +/- 4.9 (Ptnml [4, 390, 1196, 403, 7]).
- **131 numbers tuned again** (Alexander's side), our largest tune so far: 135 numbers of
  the search by SPSA, more than 80,000 games at 20+0.2 on the node clock.
  - The new values against the old ones, real clock 60+0.6, Hash 256, book v5:
    **+4.9 +/- 6.1** (2,004 games, Ptnml [0, 146, 685, 168, 3], five runs, fork). No bound was
    reached (LLR 1.17, asked 2.94); we had said before that they go in if it ends above
    zero with an LLR above zero. At 20+0.2, the clock they were tuned at, +8.9 +/- 4.6
    (4,144 games). So a small gain, and not a certain one.
  - Four numbers kept their old values. With the tuned ones a test that looks for the
    only good move had lost its margin in 3.7% of the cases, and a mate was missed.
- **Six new rules in the search** (Alexander's side), a small set out of a large test in
  which many rules played at once:
  - The memory of how quiet moves did hears the last lesson once more: whether a move was good
    or bad the last time counts beside how it did on the whole.
  - With two to four plies to go and an evaluation just below what is asked, the first move
    is searched a ply deeper.
  - Near the end of a line a quiet move with a good record is no longer left out only because
    many came before it, if nothing cheaper attacks a piece of ours and the evaluation is
    good.
  - A side that stands half a pawn better than asked has its pass checked a ply less deep.
  - When the time is up and the best move holds with an even better score, the engine plays
    it. Before, it first worked out how much better.
  - With at most four plies to go, a quiet move that leaves a piece hanging for nothing is
    not searched: in the last ply 1.2% of such moves turn out good, of the others 10%.
  - The six against the same engine without them, real clock 60+0.6, Hash 256, book v5:
    **+5.7 +/- 6.3** (2,000 games, Ptnml [0, 157, 653, 190, 0], run 51992044317). No bound
    was reached (LLR 1.45, asked 2.94); the rule set before it: in, if it ends above zero with
    an LLR above zero. The six cost 4.7% of the speed, which is in the result. It was played
    with the two networks of 0.3.2 and without the tuned numbers. The same set with another
    sixth rule read +4.3 +/- 6.3 and stays out.
  - Others have like ideas: Koivisto, Triumviratus, Hobbes, Quanticade, Stormphrax and
    Reckless for the second; Quanticade, Reckless, PlentyChess, Stormphrax and GaiaChess for
    the third; Stockfish for the fourth; Triumviratus for the sixth.
- **Two rules for several threads** (Damián's side). With one thread nothing changes.
  - Where the best-known move is tested against all others, one thread now does it for all:
    42 of 100 such tests need not be made again. Older versions of Stockfish have a like idea.
  - The first thread may take over a result from another one that is one ply less deep than it
    wants. What rests on it is noted as one ply less deep, so that the threads cannot talk each
    other into a depth that none has searched. Coda, Cinder and Ethereal have like ideas.
  - **Our best estimate is about +4 +/- 3 Elo** with four threads at a short clock, from two
    tests that do not say the same. Other numbers of threads and longer clocks are not measured.
  - Their match read **+7.7 +/- 4.1** (5,090 games with four threads, real clock 10+0.1,
    Hash 256, book v5, three networks on both sides), no time losses. They cost 4% of the
    speed, which is in the result. An earlier part of 1,490 games had been cut off because its
    machines were needed. The other 3,600 alone read +7.0 +/- 4.8 (796 wins, 724 losses, 2,080
    draws, Ptnml [1, 285, 1159, 351, 4], run 51997504441, fork) and passed the test (LLR 3.37,
    asked 2.94).
  - A second test read less: **+0.8 +/- 4.3** for the two together (8,826 games with four
    threads at 10+0.1, run 52012639933, fork). There 15 rules were dealt out at once, these two
    among them, time was counted in nodes, and what they cost in speed is taken off.
- **Zugzwang: a check of our own.** Under 0.3.2 we wrote that the check of the pass is not
  perfect yet. (The engine lets a side pass; if it stands well even then, the position is
  left. In zugzwang that is wrong, because there every move makes things worse.) The old
  check asked by depth. The new one asks where such a thing is possible: the side has one
  piece beside its pawns, at most twelve moves that lose nothing, and no pawn move
  among them. Then a real move has to show the same, at three quarters of the depth.
  - On our 73 positions, searched at every depth from 3 to 20:

    | | Wrong, of 1,314 | Wrong at depth 20, of 73 |
    |---|---|---|
    | 0.3.2 | 654 | 17 |
    | with the new check | 298 | 8 |
    | also with tuned numbers | 314 | 7 |

    All three with the networks of 0.3.2; the tuned numbers are those of an earlier stage
    of the tune. The count moves by about 10 from run to run. It was made before the new
    networks and the six rules came in.
  - On the way the new check had lost a win that 0.3.2 sees. In
    `8/8/p1p5/1p5p/1P5p/8/PPP2K1p/4R1rk w - - 0 1`, with 24 different small searches before it,
    0.3.2 sees 24 times within 5M nodes that Rf1 wins, and the new check did not once; the move
    it found every time. It had let every pawn move count as a way out. But where the
    king is shut in and the piece has one move at most, pawn moves only count down to
    the squeeze. Now it asks there too, and the win is seen 24 times of 24. This last step was
    not played apart; it plays in the match of the whole.
  - Beside that board 0.3.3 is level with 0.3.2, not better. 57 puzzles from our own searches,
    each four times with different small searches before it: 161 of 228 solved after 20,000
    nodes (0.3.2: 169) and 195 after 100,000 (200). 84 positions some moves
    before a squeeze: 146 of 336 (139) and 139 (142).
  - In games it is level: node clock 60+0.6, Hash 256, book v5, one network,
    **+1.0 +/- 6.6** (2,000 games, Ptnml [1, 181, 629, 189, 0], run 51873027574, fork).
    The rule before it: in, if it is not worse.
  - Checking such a pass by a real search is a known idea (Stockfish and others; Incipit
    also looks at the lone piece). When to ask and how deep comes from our own positions.
- **The hash table believes itself less.** The engine remembers what it found, and in two
  places it took its own guess for a proof. A score that was only the evaluation once more
  could sharpen that same evaluation, and a note "at most so good" could count as a word
  for a lead. We compared every place that writes with every place that reads: such
  answers were wrong in 31% and 46% of the cases, but only 120 times in a million
  positions. Level in games, as expected: node clock 20+0.2, Hash 128, book v5,
  **-0.2 +/- 5.2** (3,200 games, Ptnml [2, 297, 1003, 297, 1], run 51896028047, fork).
- **Speed:** with several networks the engine finds the same moves sooner, by better use of
  the processor's memory. In 800 games on eleven machines, with the two networks of 0.3.2,
  it looked at 2.4 +/- 0.3% more positions a second, on ARM servers 6%. The third
  network and the new numbers, whose positions cost a little more each, take it back:
  before the six rules this version ran at 0.966 of the speed of 0.3.2, and the rules cost a
  few percent more.
  - Built with a profile, as the files are released, 0.3.3 needs 7.3 +/- 0.4% more time for a
    position than 0.3.2. In the plain builds that our matches play it is 8.9 +/- 0.5%. The
    profile gives 0.3.3 1.4 +/- 0.4% more speed than it gives 0.3.2, so the match is, if
    anything, a little too hard on 0.3.3: that is reckoned, not played. Timed on an EPYC
    7763 under Linux; the Windows file was not timed.
  - There is one more step, for processors with AVX2: the half of the sums that
    only the pieces themselves change is brought up to date in smaller portions. The same
    moves in 0.8 +/- 0.2% less time on an EPYC 7763. A model of Intel's processors
    says a little faster from Skylake on and a little slower on Haswell and Broadwell; there
    it is not measured yet.
- **Chess960:** two boards that differ only in which of two rooks may still castle now count
  as different positions in the engine's memory. In normal chess nothing changes.
- Networks: `pp1024g8h-manyr`, `pp1024g8h-fewq` and `pp1024g8h-fewn` in one file, trained on
  8.68B positions of our own games.
  SHA-256 9eb061586246ebbeb9f87bd5fa86757c90544e0207442e55a5183e2837d8f03f.
- Bench 1276886 (991737 with the two networks of 0.3.2, 1170637 with the one of 0.3.1).
- Against 0.3.2 on the clock: **+22.1 +/- 6.7 Elo** (468 wins, 344 losses, 1138 draws;
  1950 games at 60+0.6, real clock, one thread, Hash 256, book v5, run 52045253077, fork),
  Ptnml [0, 130, 591, 254, 0], no time losses. The test was passed (LLR 7.25, asked 2.94).
  - Played by `66f965c`; after it only texts and one comment in the code changed.
  - 2,000 games were planned. One of the 40 machines lost contact with the server, and its
    50 games are missing. That had nothing to do with how they stood.
  - Both sides were built without a profile; the released files are built with one. In
    these games 0.3.3 looked at 0.924 +/- 0.002 times the positions of 0.3.2 a second, on
    seven kinds of processor. That price is in the result.
  - **What to expect elsewhere:** a gain against our own last version is not a gain on a
    list. About half of the last one showed against other engines at this clock. Near the
    top of the 40/15 list the ratings lie closer together than on the Blitz list, so there
    we reckon with about a third. That is a guess from one version, not a measurement.
- **The state before the castling rights, the six rules and the two for several threads:**
  +13.3 +/- 6.4 Elo against 0.3.2 (449 wins, 375 losses, 1108 draws; 1932 games at 60+0.6, real
  clock, Hash 256, book v5, run 51970544206, fork), Ptnml [0, 128, 636, 202, 0], no time
  losses. The test was passed (LLR 4.36, asked 2.94).
  - Played by `4298f28`.
  - 2,000 games were planned. Two of the 40 machines broke off while they sent in a
    report, not in a game; what they had played by then is counted.
  - **The parts fitted that whole:** networks +11.8, numbers +4.9, the new check +1.0
    and the hash table -0.2 make +17.5 +/- 12.2.
- **Against other engines** (`66f965c`, plain build, real clock 60+0.6, Hash 64, one thread,
  run 52073522607, 2,520 games, read an hour after the release, no time losses on either
  side; in brackets the ratings on the Blitz and the 40/15 list):

  | Five near the top | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|
  | PlentyChess 8.0.0 (3773, 3617) | 71, 89, 344 | 48.2% | 3761 | 3605 |
  | Reckless 0.9.0 (3769, 3621) | 67, 96, 341 | 47.1% | 3749 | 3601 |
  | Viridithas 20.0.0 (3751, 3610) | 85, 68, 351 | 51.7% | 3763 | 3622 |
  | Obsidian 16.0 (3749, 3605) | 83, 65, 356 | 51.8% | 3761 | 3617 |
  | Stormphrax 8.0.0 (3747, 3607) | 99, 60, 345 | 53.9% | 3774 | 3634 |

  About **3762 +/- 8** on the Blitz scale and **3616 +/- 8** on the 40/15 scale. These margins
  are the luck of the games alone; by how far the five disagree they are +/- 11 and +/- 17.
  Against the same five 0.3.2 had 3752 +/- 11 and 3607 +/- 11, 0.3.1 3737 +/- 11 and 3592
  +/- 11.
- Runs marked "fork" are in `damiankovac0-pixel/MoruMori-1` on GitHub, Damián's copy of
  this repository.
- **Not measured:** this version against weaker engines than these five, as a whole with
  more than one thread, in Chess960, and at any clock but 60+0.6.
- **Tried and not taken** (each has its record in `EXPERIMENTS.md`):
  - Less time for the first moves and more patience when no move looks good, the best two
    of sixteen clock rules in an earlier test: +0.5 +/- 5.5 (3,040 games at 20+0.2, real
    clock).
  - Thirteen changes for long searches, played at up to 500,000 positions a move: none
    reads above zero beyond its margin there.
  - Teaching a network the difference between two positions of a game beside their level:
    -12.2 +/- 7.2 (2,000 games).
  - Castling rights as four fixed numbers beside the network: +3.6 +/- 4.8 (4,000 games).
  - The network for few men trained on boards with up to 26 men: better at 18 to 21 men,
    worse at 14 to 17.
  - A fourth network for boards without queens and rooks, asked from the root on: only 6%
    of our games are still open when they get there. Not trained.
- What we learned:
  - Divide where the boards differ, not where a number does. More men at the border only
    moved the weak place; the division by queens won at every number of men.
  - A tune of many numbers at once promises more than it keeps. Six smaller tunes had
    promised 35 Elo together and won 30. This one promised 24 and won 8.8 +/- 5.4 in the
    engine it was made in.
  - The best of many is partly lucky, once more: two clock rules that had read +3.8 and
    +2.7 +/- 3.0 among sixteen won nothing in a match of their own.

### 0.3.2 (2026-12-26)

Two networks instead of one, the first for up to 21 men on the board, the second for
22 and more; six new rules in the search, 51 of its numbers tuned again, and a clock
that is planned over the moves that will probably come: 0.3.1 ended its games with
time left over. The engine now also runs in a web page and inside an app and, so far
only in emulators and virtual machines, on some very old computers.

**The finished version reads 29.2 +/- 6.4 Elo above 0.3.1 at 60+0.6.** The second
network and a mend came last. Without them, so still with the one network of 0.3.1,
this version read 7.3 +/- 6.5 Elo above 0.3.1.

Against 16 other engines the finished version reads about 3751 to 3799 on the scale of
the CCRL Blitz list, depending on who they are. That is +15 +/- 8 compared with 0.3.1
against the same engines: a gain against other engines too, beyond the margin. The
tables are below.

- **Two networks, chosen by the number of men** (idea, networks and engine: Alexander's
  side). A network has room for only so much, and the opening, the middle of the game
  and the endgame compete for it. So the file now holds two, each of the size and form
  of the one in 0.3.1: one is asked when 22 men or more are on the board, the other
  when there are up to 21. Each position still pays for one evaluation.
  - Both come from one training run on 7.31B positions of our own games
    (`pp1024g8f`). Only its last stage, about an hour on one graphics card, was run
    once for each: for the first with positions of 2 to 23 men, for the second with 20
    to 32. So both know the border.
  - Against their own parent, which had that last hour on all positions, node clock
    10+0.1: **+12.2 +/- 4.8** (4,000 games, Ptnml [1, 326, 1213, 452, 8]). The parent
    itself is level with the network of 0.3.1 (+1 +/- 5, 4,000 games).
  - Against the network of 0.3.1, both sides with the search of this version, node
    clock 10+0.1: **+10.8 +/- 4.9** (4,000 games, Ptnml [3, 336, 1202, 452, 7]).
  - The same at 60+0.6 on the real clock, Hash 256, book v5: **+22.1 +/- 6.7** (2,000
    games, Ptnml [0, 136, 602, 261, 1], run 51893086005, fork).
    The test was passed (LLR 7.36, asked 2.94); we had said before the first game that
    both networks go in if it ends above zero with an LLR above zero.
  - The price: the engine runs at 0.96 of its speed, because the processor's fast
    memory has to serve two networks; that is counted in all three results. The
    network file has 36.4 MB instead of 18.2, so every program is 18 MB larger, and
    the engine needs about 20 MB more memory. The first model of the PSP has no room
    for both (`consoles/README.md`).
  - Others have like ideas. Triumviratus 8.0 chooses its input weights by the number
    of men, 8.1 and 9.0 by material; Stockfish 16.1 to 18 choose a whole network by
    the balance of material. The border, the form of the file and the way both
    networks are kept ready near the border are ours.
  - **The matches of the parts below were played with one network, that of 0.3.1:** the
    clock, the six rules, the mend and the tuned numbers. So were the first match
    against 0.3.1 and the first round against 16 other engines (both `ac69f7b`), the
    match against 0.2.9 and the one with four threads.
- **Clock:** 0.3.1 used 80% of its time in the games it drew against the five
  strongest of its opponents, they 93%. We think this is why: with few men on the
  board one move is soon clearly the best and a search ends early, so the time kept
  for later was never needed. Now the time is planned over the moves that will
  probably come, each by the chance that it is played and by what a search takes
  with so many men, and a move may have from 0.7 to 1.5 times the target of before.
  Where a number of moves has to be made by a time control, it gets half of what the
  later ones will leave.
  - Real clock, book v5, against the same engine without the plan: **+8.3 +/- 6.3**
    at 60+0.6 (Hash 256, 2,000 games, Ptnml [0, 147, 658, 195, 0], run 51830349063,
    fork), +6.0 +/- 5.0 at 20+0.2 (Hash 64, 3,360 games, Ptnml [0, 272, 1079, 328,
    1], run 51788683247) and +9.6 +/- 11.0 at 40 moves in 20 seconds (Hash 64, 800
    games, Ptnml [0, 71, 238, 89, 2], run 51811970417). No time losses. None of the
    three reached the bound of its test (LLR 2.52, 2.55 and 1.72, asked 2.94).
  - At 10+0.1, beside fifteen other clock rules that were on and off by lot, it
    read -0.5 +/- 3.0 (7,179 pairs, run 51807159405). So we do not claim a gain
    for games that short.
  - **A reserve, added after these matches:** the plan ran its clock very low. At
    60+0.6 one game in six came down to about half a second after a move (the lowest
    was 0.43 s), before one in eighty; at 20+0.2 nearly one in three came under 0.3
    seconds, before one in thirty. One delay longer than that, in the app or on the
    computer, would have lost such a game. So this version keeps one and a half
    increments in hand, or a second where there is no increment. No move takes the
    clock below 0.93 s at 60+0.6, 0.33 s at 20+0.2 or 1.53 s at 120+1. On paper that
    costs 0.1 to 0.8 Elo at 60+0.6. The three matches above were played without the
    reserve, the match against 0.3.1 below with it: there the lowest clock of this
    version was 0.93 s, that of 0.3.1 0.43 s.
  - Without an increment it is safer (lowest clock 0.68 s, that of 0.3.1 0.04 s; no
    side lost on time), and with 20 seconds for the whole game it read 12.5 +/- 15.5
    Elo below 0.3.1, which proves nothing either way (real clock, Hash 16, 500 games,
    Ptnml [1, 71, 123, 55, 0], played by `1f6f7d9`, before the numbers were tuned).
  - Others plan in a like way: Stockfish 2 to 11, Triumviratus, Coda, Caissa and
    Cinder. The counts behind ours come from our own games.
- **Six new rules,** chosen as the 36 of 0.3.1 were, by games in which lots are
  drawn for which side plays with which rule (57,152 games so far, 240 ideas):
  - Where the evaluation is already good enough and no piece of ours is attacked
    by a cheaper one, the position is searched one ply less deep, from depth 5 on.
  - The network's score counts up to a tenth more with many men on the board and
    up to a quarter less with few: half of what the results of our own games ask for.
  - It counts a sixth less while a pawn of either side is one step from promotion.
  - The further the best move so far falls short of what the evaluation promised,
    the more of the late quiet moves are looked at (moves that take nothing and
    stand late in the list).
  - If the answer to a move just tried was to take a piece of ours, and that piece
    is attacked now, moves that save it are tried earlier.
  - If the engine could even pass and still stand well enough, it stops looking at
    the position there. It now remembers this as if it had looked deeper: half of the
    way from the depth of that test to the full one. From depth 14 on such a test is
    checked by a second search in which nobody may pass. That check no longer
    believes what is remembered as "at least so good", since it may come from a pass.
    The second half is the mend, described next.
  - **What they are worth:** none is certain by itself. The best two read +2.3 and
    +2.1 +/- 2.0, but they are the best of 240, and the best of so many are partly
    lucky. The fourth won nothing in these games (-0.1 +/- 1.7): it went in for its
    speed, most of which a later count did not find again, and because it read +3.8
    +/- 4.9 in a match of its own at 10+0.1.
  - All six in one match against 0.3.1, node clock 60+0.6, Hash 256, book v5:
    **+5.2 +/- 6.5** (2,000 games, Ptnml [0, 169, 632, 199, 0], run 51830363553,
    fork), and +4.1 +/- 11.9 in a shorter one (600 games, Ptnml [0, 51, 191, 58, 0],
    run 51823992437). Neither reached a bound. So probably a small gain, not a
    proven one.
  - Three resemble ideas of other engines: the first (Stockfish, Stormphrax,
    Hobbes, Gaia), the second (Stockfish, PlentyChess, Stormphrax, Integral,
    Hobbes, Clover, Pawnocchio, Viridithas, Coda, Cinder) and the fourth
    (Stockfish 16.1 to 17.1). Forms and numbers are ours. For the other three our
    comparison found none; two of them were compared in an earlier form.
- **A fault of ours, found after the final match and mended** (`a63e2f6`). There are
  positions, most of them endings, in which every move makes things worse and a side
  would gladly pass (zugzwang). The test of the sixth rule is wrong in them; that is
  why it is checked from depth 14 on. But the new rule wrote the answer of the pass
  into the hash table, deep enough for the check to find it there and take it as
  its own result. The pass confirmed itself, and the guard was gone.
  - Counted on 73 such positions of our own, searched at every depth from 3 to 20,
    1,314 verdicts:

    | | Wrong, all depths | Wrong at depth 20, of 73 |
    |---|---|---|
    | 0.3.1 | 666 | 18 |
    | `ac69f7b`, which played the final match | 779 | 37 |
    | 0.3.2 with the mend | 643 | 11 |

    So without it this version would have been worse in such endings than 0.3.1.
    The count moves by about 10 from run to run. Many verdicts are still wrong,
    most of them below depth 14, where nothing is checked.
  - It costs no more positions that we could measure: +0.25 +/- 0.72% to depth 15.
  - Against the version without it, node clock 20+0.2, Hash 128, book v5:
    **-0.7 +/- 5.3** (3,200 games, Ptnml [2, 308, 986, 302, 2], run 51873004595,
    fork), so level in games as far as one can see. No bound of the test (-10 and 0)
    was reached (LLR 0.93, asked 2.94). We had said before that it goes in unless
    it reads clearly below zero.
  - **The check is not perfect yet.** One ply further on the same passes stand in the
    hash table as "at most so good" for the other side, and those it still believes,
    so it can still agree with itself. On our 73 positions 8.8% of its confirmations
    are wrong, measured by a search four plies deeper, and it says no only about
    once in 2,000 times. A branch that gives the check entries of its own is
    being played; it is not in this version.
- **Numbers tuned again:** 54 numbers of the search by SPSA (27,596 games at 10+0.1,
  run 51810977674), on the search of 0.3.1, so without the six rules. The 51 new
  values against the old ones, both with the six rules and the plan, node clock
  60+0.6, Hash 256, book v5: **+8.3 +/- 6.5** (2,000 games, Ptnml [0, 157, 638,
  205, 0], run 51845555598, fork). No bound was reached (LLR 2.42, asked 2.94); we had
  said before the first game that they go in if it ends above zero. This version
  has the new values.
- **More places to play:** a web page (`web/`), an app for iPhone, iPad and watch
  (`apple/`), two old handhelds (`consoles/`), MS-DOS and old Windows (`retro/`) and a PC
  that starts from a stick without any system (`boot/`). `docs/platforms.md` lists
  34 systems, processors and browsers on which the engine of 24 December, before
  these changes, counted the same positions in the same test search. The rarer
  processors, the handhelds, DOS, old Windows and the stick were tried in emulators
  and virtual machines only, the app in Apple's simulator. The release has the same
  three files as 0.3.1, the rest you build yourself. A usual PC loses nothing by it
  that we could measure: with the new places the engine of that day ran at 0.997
  +/- 0.005 of its speed without them (160 games, run 51773392805).
- **Large machines:** up to 1,024 threads, before 512. Where the processors have
  memories of their own, the threads, the hash table and copies of the network are
  spread over them. Not measured: we have no such machine.
- **Speed:** six exact steps that find the same moves sooner (`7d88971`). They went in
  after the match against 0.3.1, so its result does not hold them. Proof: 480 pairs
  of games with equal nodes against the engine without them, on the search of 0.3.1,
  on eight machines with six models of processor, some with AVX-512. Every pair ended
  one all, and 2.9 +/- 0.2% more positions were looked at a second (run 51855987787,
  fork). On the search of this version 941 searches gave the same lines with and
  without them, on ARM and with AVX2.
  - Before these steps this version looked at 4.7 +/- 0.2% more positions a second than
    0.3.1, in the match against it. The two networks take about 4% again.
- Networks: `pp1024g8f-few` and `pp1024g8f-many` in one file, trained on 7.31B positions
  of our own games.
  SHA-256 77e7b203b3fe54bcc50616070ed076cd44743a6ea188646ed5a218951af59907.
- Bench 1132896 (1176235 with the network of 0.3.1, 1170925 also without the mend).
- Against 0.3.1 on the clock: **+29.2 +/- 6.4 Elo** (514 wins, 346
  losses, 1140 draws; 2000 games at 60+0.6, real clock, Hash 256, book
  v5, run 51904558786, fork), Ptnml [0, 101, 632, 265, 2], no time losses.
  The test was passed (LLR 10.42, asked 2.94).
  Played by `ef1d5d6`, with both networks and the mend.
- The version before the mend and with one network against 0.3.1: **+7.3 +/- 6.5 Elo**
  (451 wins, 409 losses, 1140 draws; 2000 games at 60+0.6, real clock, Hash 256, book
  v5, run 51854099725, fork), Ptnml [1, 157, 641, 201, 0], no time losses. All games
  that were planned are in; the bound of the test was not reached (LLR 2.01, asked
  2.94). **Played by `ac69f7b`.** After that match came the mend (`a63e2f6`) and the
  second network, which both change what the engine plays, the exact steps named under
  Speed (`7d88971`), which find the same moves sooner, texts and the version number.
  - **That is less than its parts.** In matches of their own the clock read +8.3,
    the six rules +5.2 and the tuned numbers +8.3: 21.8 if one adds them up, +/- 11.
    It is no surprise. Each part was taken because its own match looked good, and
    whoever picks what looks good picks some luck with it. The parts were also
    measured under other conditions: the clock on the search of 0.3.1, the rules with
    its clock, rules and numbers on the node clock. We claim the +7.3 and not the
    sum.
- Against 0.2.9 (`07193d9`): **+100.9 +/- 14.7 Elo** (153 wins, 40 losses, 207 draws; 400
  games at 60+0.6, real clock, Hash 256, book v5, run 51854574515, fork), Ptnml
  [0, 6, 76, 117, 1], no time losses. Played by `ac69f7b`.
- With four threads a side, against 0.3.1: +8.7 +/- 15.4 Elo (90 wins, 80 losses, 230
  draws; 400 games at 20+0.2, real clock, Hash 256, book v5, run 51864281694, fork),
  Ptnml [1, 33, 121, 45, 0], no time losses. Played by `ac69f7b`. The margin is wider than
  the gain: it fits the gain with one thread and does not prove one with four.
- **Against other engines, with both networks** (`ef1d5d6`, the finished version; in
  brackets their CCRL Blitz and 40/15 ratings, as `scripts/gha_gauntlet.py` has them;
  GitHub's free machines, real clock 60+0.6, Hash 64, one thread, our own openings,
  2,744 games, no time losses on either side). The same three sets as for 0.3.1, because
  the answer depends on the opponents, and the same openings:

  | Five near the top (run 51904577769, fork) | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|
  | PlentyChess 8.0.0 (3773, 3617) | 28, 38, 150 | 47.7% | 3757 | 3601 |
  | Reckless 0.9.0 (3769, 3621) | 24, 48, 144 | 44.4% | 3730 | 3582 |
  | Viridithas 20.0.0 (3751, 3610) | 31, 31, 154 | 50.0% | 3751 | 3610 |
  | Obsidian 16.0 (3749, 3605) | 36, 35, 145 | 50.2% | 3751 | 3607 |
  | Stormphrax 8.0.0 (3747, 3607) | 37, 21, 158 | 53.7% | 3773 | 3633 |

  **3752 +/- 11 on the scale of the CCRL Blitz list and 3607 +/- 11 on that
  of the 40/15 list** (1,080 games; a local estimate, not a list rating).

  | Eight near our own rating (run 51904589125, fork) | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|
  | Quanticade Phoenix 4.0 (3761, 3605) | 17, 17, 86 | 50.0% | 3761 | 3605 |
  | pawnocchio 2.0 (3759, not listed) | 13, 23, 84 | 45.8% | 3730 | |
  | Hobbes 4.0 (3759, 3610) | 13, 22, 85 | 46.2% | 3733 | 3584 |
  | Stormphrax 8.0.0 (3747, 3607) | 17, 20, 83 | 48.8% | 3738 | 3598 |
  | Igel 3.9.0 (3744, 3602) | 25, 14, 81 | 54.6% | 3776 | 3634 |
  | Incipit 0.6.0 (3743, not listed) | 22, 17, 81 | 52.1% | 3757 | |
  | Berserk 14 (3742, 3600) | 20, 20, 80 | 50.0% | 3742 | 3600 |
  | Halogen 16.0.0 (3723, 3592) | 27, 12, 81 | 56.2% | 3767 | 3636 |

  About 3751 +/- 12 on the Blitz scale (960 games) and 3609 +/- 14 on the
  40/15 scale (the 720 games against the six that are on that list).

  | Four rated below us (run 51904600222, fork) | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|
  | RubiChess 20240817 (3693, 3567) | 56, 15, 105 | 61.6% | 3775 | 3649 |
  | Stockfish 12 (3657, 3542) | 83, 6, 87 | 71.9% | 3820 | 3705 |
  | Seer 2.8.0 (3641, 3542) | 84, 7, 85 | 71.9% | 3804 | 3705 |
  | Koivisto 9.0 (3632, 3522) | 91, 13, 72 | 72.2% | 3797 | 3687 |

  About 3799 +/- 18 on the Blitz scale and 3686 +/- 18 on the 40/15 scale (704 games).
  The margins count the games only, not the uncertainty of the opponents' own ratings.

  Beside the round before it (the next point) and that of 0.3.1, on the Blitz scale:

  | Opponents | 0.3.1 | 0.3.2 before the mend, one network | 0.3.2, both networks |
  |---|---|---|---|
  | Five near the top | 3737 +/- 11 | 3733 +/- 12 | **3752 +/- 11** |
  | Eight near our own rating | 3742 +/- 12 | 3754 +/- 12 | **3751 +/- 12** |
  | Four rated below us | 3774 +/- 17 | 3785 +/- 17 | **3799 +/- 18** |
  | All, each game counted the same | 3748 +/- 8 | 3754 +/- 8 | **3764 +/- 8** |

  **Compared with 0.3.1,** which met the same engines on the same openings, counted by
  opening: +15 +/- 10 against the five strongest, +9 +/- 11 against the eight and
  +25 +/- 19 against the four. With each of the 2,744 games counted the same that makes
  **+15 +/- 8**: a gain against other engines too, beyond the margin.
- **The first round against the same engines, with one network** (`ac69f7b`, so before
  the mend; everything else as above, 2,744 games, no time losses on either side). Its
  first set had other openings than 0.3.1 had, the other two the same:

  | Five near the top (run 51863852185, fork) | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|
  | PlentyChess 8.0.0 (3773, 3617) | 28, 52, 136 | 44.4% | 3734 | 3578 |
  | Reckless 0.9.0 (3769, 3621) | 24, 51, 141 | 43.8% | 3725 | 3577 |
  | Viridithas 20.0.0 (3751, 3610) | 26, 41, 149 | 46.5% | 3727 | 3586 |
  | Obsidian 16.0 (3749, 3605) | 24, 36, 156 | 47.2% | 3730 | 3586 |
  | Stormphrax 8.0.0 (3747, 3607) | 31, 30, 155 | 50.2% | 3749 | 3609 |

  About 3733 +/- 12 on the Blitz scale and 3587 +/- 12 on the 40/15 scale (1,080
  games). 0.3.1 had 3737 +/- 11 and 3592 +/- 11.

  | Eight near our own rating (run 51869375411, fork) | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|
  | Quanticade Phoenix 4.0 (3761, 3605) | 17, 16, 87 | 50.4% | 3764 | 3608 |
  | pawnocchio 2.0 (3759, not listed) | 15, 16, 89 | 49.6% | 3756 | |
  | Hobbes 4.0 (3759, 3610) | 16, 20, 84 | 48.3% | 3747 | 3598 |
  | Stormphrax 8.0.0 (3747, 3607) | 17, 17, 86 | 50.0% | 3747 | 3607 |
  | Igel 3.9.0 (3744, 3602) | 24, 19, 77 | 52.1% | 3758 | 3616 |
  | Incipit 0.6.0 (3743, not listed) | 24, 11, 85 | 55.4% | 3781 | |
  | Berserk 14 (3742, 3600) | 19, 23, 78 | 48.3% | 3730 | 3588 |
  | Halogen 16.0.0 (3723, 3592) | 25, 17, 78 | 53.3% | 3746 | 3615 |

  About 3754 +/- 12 on the Blitz scale (960 games) and 3606 +/- 14 on the
  40/15 scale (the 720 games against the six that are on that list). 0.3.1
  had 3742 +/- 12 and 3603 +/- 14.

  | Four rated below us (run 51869393254, fork) | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|
  | RubiChess 20240817 (3693, 3567) | 67, 15, 94 | 64.8% | 3799 | 3673 |
  | Stockfish 12 (3657, 3542) | 66, 8, 102 | 66.5% | 3776 | 3661 |
  | Seer 2.8.0 (3641, 3542) | 72, 7, 97 | 68.5% | 3776 | 3677 |
  | Koivisto 9.0 (3632, 3522) | 82, 7, 87 | 71.3% | 3790 | 3680 |

  About 3785 +/- 17 on the Blitz scale and 3673 +/- 17 on the 40/15 scale (704 games).
  0.3.1 had 3774 +/- 17 and 3661 +/- 17.

  **Compared with 0.3.1,** on the Blitz scale: level against the five strongest
  (-4 +/- 16), a small plus against the others (+12 +/- 17 and +11 +/- 24, or +/- 10
  and +/- 18 if counted by opening, as in the round above). Weighted by the wider
  margins that makes +5 +/- 11: together no proof of a gain against other engines.
- Runs marked "fork" are in `damiankovac0-pixel/MoruMori-1` on GitHub, Damián's copy
  of this repository; the others are here.
- The two old rules that lie near Stockfish's (named under 0.3.1) are still in. Our
  own way to choose what the hash table gives up read -2.5 +/- 5.9 (node clock
  10+0.1, Hash 8, 2,800 games) and was not taken.
- **Not measured:** this version with more than four threads, in Chess960, at 40 moves
  in 15 minutes, in games longer than 60+0.6 and, without an increment, in any but
  games of 20 seconds a side; with both networks nothing with more than one thread.
- What we learned:
  - Look at the clock of finished games. That a fifth of it was left over stood in
    the game records; our tests on single positions were too noisy to show it. The
    same look at the new games showed how low the plan ran it.
  - A rule for the clock has to be played at the clock it is meant for. The plan
    read +8.3 +/- 6.3 at 60+0.6 alone and -0.5 +/- 3.0 at 10+0.1 among other clock
    rules. We do not know which of the two differences made it so.
  - A count is not a game. By our count 2700 would have brought one old constant of
    the pruning (`hist_spare`, 4840) back to the share of moves it once left out; the
    tuning games pulled it the other way, to 6885, and the set with that value
    read +8.3 +/- 6.5.
  - The two networks were dropped on 25 December without a match, by such a count:
    near the border they differ twice as much as two ordinary networks do, and we
    thought a search that meets both would suffer from it. The games do not mind.
  - Three parts that each read well alone came to less together. Only the match of
    the whole says what a version is worth.
  - Games did not show the fault of the pass: with it this version still read above
    0.3.1 at 60+0.6. It was found by counting verdicts in the positions the check is
    there for. A rule that writes into the hash table has to be read together with
    every check that reads from it.

### 0.3.1 (2026-12-25)

A network that sees pairs of pawns, a search without the seven rules that
were not ours and with new ones that 32,202 games chose, and an engine that
gets on with more chess apps. An early build was about level with 0.3.0. The
new rules and 25 new weights have since won 17.1 +/- 7.7 Elo at 60+0.6, in a
match that stopped early and so reads a little high. Last came a newer network,
taught by games of 0.3.0 as well: +14.7 +/- 5.0 at 10+0.1 over the one in those
builds. **The finished version is 32.8 +/- 6.3 Elo above 0.3.0 at 60+0.6.**
Against 16 other engines it reads about 3737 to 3774 on the scale of the CCRL Blitz
list, depending on who they are; the tables are below.

- **Search:** the seven rules named under 0.3.0 are gone. That cost 15.3
  +/- 4.9 Elo against 0.3.0 (node clock 10+0.1, 4,000 games, Ptnml [7, 477,
  1203, 311, 2]). One question behind them was asked again in our own games
  and has an answer of our own: at a node where a reply was expected to
  refute and none did, the quiet move that led there earns the more, the
  later it stood in its list. +7.2 +/- 5.5 (10+0.1, 3,390 games, stopped
  early at H1; about +6.2 without the lean). Others reward this move too.
  - 33 constants tuned again by SPSA (31,584 games at 10+0.1): +5.2 +/- 4.9
    against the values before (node clock 10+0.1, 4,004 games, Ptnml [1,
    377, 1188, 433, 3], run 51544022027). Not played at 60+0.6.
  - Then 25 new weights, for facts the search did not ask for before, such as
    the trend of the evaluation and the men on the board (SPSA, 58,588 games at
    5+0.05): +5.8 +/- 4.7 on top (node clock 10+0.1, 4,004 games, Ptnml [4,
    339, 1249, 406, 4], run 51575410944). In the games that chose the new rules
    they read +5.9 +/- 3.4 at 60+0.6, before the 2.8% of speed they cost there,
    about 2.6 Elo. They are in the match of the new rules below.
  - Not ours, and still in: after a reduced look beats alpha, two margins
    (42 + 2 a ply, and 8) decide whether the next look goes a ply deeper or
    shallower. Shape and numbers stood in our first commit without a source
    and lie among Stockfish's. Always looking at the normal depth instead
    lost 9.2 +/- 6.1 (10+0.1, 2,720 games, stopped early at H0). One of the new
    rules adds a fact of ours to it: a ply shallower too where the
    evaluation after the move had promised what the first look found.
  - The same holds for the rule that says which entry of the hash table is
    given up for a new one: it stands there since our first commit, and
    Stockfish and others have it so. Ours is being worked out from a
    measurement of what an entry still saves later.
- **New rules:** 36 changes to how the engine decides which moves to
  look at and how far: 29 new rules, and seven old ones taken out or made
  plainer. What they are about, with the number of each:
  - *The end of a line (6).* There the engine looks at captures only; it now
    believes a deeper look it has had before, never drops a move that takes
    back, and may try one quiet check.
  - *Pieces under attack (4).* A pinned piece no longer counts as a defender,
    and with a piece of its own attacked the engine looks for a way to save it
    before it looks at even exchanges elsewhere.
  - *Plans and threats (7).* A move that follows the plan of the best line,
    pushes a pawn with a free road or may refute the move about to be played
    is looked at further, one that undoes the last move, drifts or ignores a
    threat less far.
  - *What is not looked at (5).* The engine is mostly slower to leave moves
    out: the first rivals of its best line, for one, always get a look.
  - *What it remembers (6).* A result that rests on captures alone counts
    half, and a move that failed is blamed by the time it cost.
  - *Draws (1).* The side that stands better values a draw a little lower.
  - *Old rules (7).* The best known is the "killer move" (try first what
    refuted a neighbouring position): in these games we could measure no loss
    without any of the seven.
  - **How they were chosen:** 170 such ideas were built into one program as
    switches. Before every pair of games lots were drawn for which side plays
    with which of them, about three in eight at first; all results together
    then say what each is worth. 32,202 games: 11,620 pairs at 20+0.2, then
    4,481 at 60+0.6 around the best of the first night.
  - **Certain by themselves are two:** the earlier, deeper look that settles a
    position where only captures would be looked at, +7.2 +/- 1.9, and the
    move that takes back and is never dropped, +4.0 +/- 2.0.
  - **What the games cannot say:** each effect is known to about 2 Elo, and 30
    of the 36 lie between 0 and 2. Some of them are probably worth nothing, and
    we cannot tell which. Two are in for their speed only. Before the match the
    set promised +29 (-5 to +64) by our analysis and +17 +/- 13 by a second
    count of the same games.
  - **The match,** node clock 60+0.6, Hash 256, book v4, against the engine
    without them: **+15.2 +/- 7.9** (1,258 games, Ptnml [0, 80, 414, 135, 0],
    run 51696587221). With the 25 weights named under Search as well, which is
    the search of this version, against the engine with neither: **+17.1 +/-
    7.7** (1,060 games, Ptnml [0, 48, 382, 100, 0], run 51696676491). Both
    stopped early at H1, so they lean upwards: without the lean about +14.0
    and +16.2. What the weights add to the rules, two matches this short
    cannot say.
  - Thirteen of the 36 resemble ideas of other engines. All rules, the losers
    and whom to name are in `EXPERIMENTS.md`, "The factorial of 170 rules".
- Network: `pp1024g8es`, 1,024 wide with eight king buckets as in 0.3.0, and
  new inputs for pairs of pawns that stand on the same or on neighbouring
  files, 18.2 MB (`docs/threats-v2.md`, "Pawn pairs"). The set is Pawnocchio's
  idea, as Stockfish and others use it; the numbering is ours. It is one network
  trained on 7.17B positions of our own games, from scratch: 6.72B out of games
  of 0.2.7, 0.2.8 and 0.2.9 and 452M out of games of 0.3.0, seven passes and a
  last stage of one pass over the same rows. It was taught by our labeller at
  full weight, with 10% for the game's result.
  - **In games,** node clock: **+14.7 +/- 5.0** against `pp1024g8s` at 10+0.1
    (4,000 games, Ptnml [5, 324, 1177, 485, 9], both in the engine `31280db`),
    and level with `pp1024g8ds` at 60+0.6, both in the search of this version:
    +0.5 +/- 5.9 (2,040 games, Ptnml [0, 155, 707, 158, 0], run 51723932267).
    We had said before that match that at or above zero the newer one goes in.
  - Two came before it. All three were trained from scratch, none out of another.
    - `pp1024g8s` brought the new inputs and learned from the 6.72B older
      positions. Against the network of 0.3.0, node clock: +16.5 +/- 5.0 at
      10+0.1 (4,000 games, Ptnml [8, 318, 1156, 512, 6]) and **+15.7 +/- 6.7** at
      60+0.6 (2,000 games, Ptnml [0, 148, 616, 234, 2], run 51401217591); counted
      with the speed the two had in the games themselves, +11.5 and about +12.3.
      The matches of the new rules above and those of the earlier builds below
      were played with it.
    - `pp1024g8ds` added 364M positions out of games of 0.3.0, rows dealt out at
      random and a lower rate behind the inputs. Against `pp1024g8s`, node clock:
      +6.5 +/- 5.1 at 10+0.1 (4,000 games, Ptnml [6, 387, 1139, 462, 6]) and
      **+11.9 +/- 6.0** at 60+0.6 in the search of this version (2,048 games,
      Ptnml [0, 131, 693, 199, 1], run 51712029273).
  - `pp1024g8es` has 88M more new positions than `pp1024g8ds`, and its inputs
    learn at half the peak rate. Both came at once, so neither is measured alone.
  - SHA-256 9f4cb4a0adeda415e49b47befc9d7f0fb01f2170e037045cbdb14af90ef68d40.
- Bench 1213486 (1368262 with `pp1024g8s`, 1477748 with `pp1024g8ds`).
- **Clock:** the time for a move falls with the share of the search that its
  best move took, and grows with the root of the range the score covered in
  the last six iterations. Node clock: +5.4 +/- 4.8 at 10+0.1 (3,962 games)
  and +7.3 +/- 4.9 at 40 moves in 12 seconds (3,754 games). Real clock,
  10+0.1: +12.1 +/- 7.6 (861 pairs, Ptnml [0, 149, 510, 195, 7], stopped
  early at H1; about +10.6 without the lean, run 51569029322). No time
  losses in any of them.
- **Slow chess apps:** the engine measures what the app takes from its clock
  on every move and plans with it; nothing has to be set. With 0 to 600 ms
  lost a move, on six clocks, 26 of 84 games were lost on time before and 9
  of 168 now, all nine where the loss exceeds the increment and less than a
  second a move is left. With a fast app no limit changed in 36,435 moves.
  `Move Overhead` is now kept back for every move up to the time control: at
  40 moves in 12 s with 100 ms lost a move, 15 of 15 periods ran out before,
  0 of 15 now.
- **New for chess apps:** `MultiPV`, pondering (`Ponder`, `go ponder`,
  `ponderhit`), `go searchmoves`, `go mate`, `Clear Hash` and
  `UCI_ShowWDL`; `go nodes` counts the nodes of all threads
  (`docs/using.md`). The package has one file for Windows, one for Linux and
  one for Android phones and ARM Linux. The first two hold an AVX2 and an
  AVX-512 build and start the one that suits the processor.
- **Chess960:** the option `UCI_Chess960`. Positions may name the castling
  rooks by `KQkq` or by their files (`HAha`); castling is written as the king
  taking its own rook (`f1h1`) and read that way or as the king's move. All 960
  starts give the published move counts to depth 5. The network has never seen
  such a game: after a random move of each side it is 44 centipawns off our own
  deep search, in ordinary chess 15 (measured with `pp1024g8s`). How strong the
  engine is there we have not measured.
- Memory: the hash table is made when it is first needed. An app that asks
  for 16 MB gets 63 MB at the most instead of 307 at the start; with Hash 400
  and then Threads 2 it is 719 MB instead of 1,139.
- Fixed:
  - A position that can repeat was scored below the draw at 66 of 1,306 such
    nodes of the search and 168 of 474 of quiescence, and left false bounds
    in the hash table.
  - A mate was announced that the fifty-move rule prevents: in 42 of 2,500
    pawnless endings before, in none now.
  - An en passant square that nobody may use no longer hides a repetition.
  - `bestmove` does not wait for the helper threads, and a helper that the
    system refuses does not end the engine.
  - A chess app that crashed or was closed during a search took the engine
    with it, and the system reported a crash of the engine. It ends quietly
    now. A clock of 2^63 ms no longer overflows.
- The static exchange evaluation is written anew by an author who had seen
  neither the old one nor another engine's: ours lay too near Ethereal's.
  It gave the same answers with 0.5% fewer instructions; with the new rules it
  knows pins as well, so its answers differ now. Whose ideas stand in
  the kernels, the threat inputs, the head of the network and the hand-written
  evaluation is now said in the source.
- Speed: build `22b96bd` made 6.0 to 7.7% fewer nodes a second than 0.3.0 on
  five x86 processors (`bench`), most of it for the pairs of pawns. Three
  rounds of exact work won back 4.0% (median of eight runners, evaluation),
  2.6 +/- 0.9% (waiting for the hash table) and 2.0% (mean of eight runners in
  whole games, sliders and threats). The AVX2 build chooses AVX-VNNI as it
  runs, where the processor has it.
- **Against 0.3.0: +4.9 +/- 6.5 Elo** (571 wins, 543 losses, 886 draws; 2,000
  games at 60+0.6, node clock, each at its own rate, Hash 256, book v4, run
  51428533762), Ptnml [1, 162, 647, 188, 2], no time losses. Played by
  `22b96bd`, which has `pp1024g8s`, the new search and clock, but neither the
  new rules nor the constants tuned again nor the work on speed.
- Against 0.3.0 on the clock: **+32.8 +/- 6.3 Elo** (633 wins, 441 losses, 966
  draws; 2040 games at 60+0.6, node clock, each at its own rate, Hash 256, book
  v4, run 51736024474), Ptnml [0, 96, 636, 288, 0], no time losses. We had said
  +30 (+18 to +42) before it. Played by `d650006`, the final build; only texts
  changed after it.
- A later candidate, `4c6523f`, with both tunes and without the new rules:
  **+24.7 +/- 7.2** against 0.3.0 at 10+0.1 (594 wins, 452 losses, 954 draws;
  2,000 games, node clock, Ptnml [4, 143, 567, 279, 7], no time losses). Not
  played at 60+0.6, where our gains have often been smaller.
- **The finished version against other engines** (`d650006`; in brackets their
  CCRL Blitz and 40/15 ratings, as `scripts/gha_gauntlet.py` has them; GitHub's
  free machines, real clock 60+0.6, Hash 64, one thread, own openings, 2,744
  games, no time losses on either side). Three sets, because the answer
  depends on the opponents:

  | Five near the top (run 51749786003) | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|
  | PlentyChess 8.0.0 (3773, 3617) | 16, 46, 154 | 43.1% | 3724 | 3568 |
  | Reckless 0.9.0 (3769, 3621) | 24, 42, 150 | 45.8% | 3740 | 3592 |
  | Viridithas 20.0.0 (3751, 3610) | 27, 34, 155 | 48.4% | 3740 | 3599 |
  | Obsidian 16.0 (3749, 3605) | 22, 39, 155 | 46.1% | 3722 | 3578 |
  | Stormphrax 8.0.0 (3747, 3607) | 38, 29, 149 | 52.1% | 3761 | 3621 |

  **3737 +/- 11 on the scale of the CCRL Blitz list and 3592 +/- 11 on that
  of the 40/15 list** (1,080 games; a local estimate, not a list rating).
  0.3.0 had 3709 +/- 10 on the Blitz scale in its own run and 3715 +/- 9 in the
  one below.

  | Eight near our own rating (run 51749813208) | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|
  | Quanticade Phoenix 4.0 (3761, 3605) | 13, 17, 90 | 48.3% | 3749 | 3593 |
  | pawnocchio 2.0 (3759, not listed) | 12, 28, 80 | 43.3% | 3712 | |
  | Hobbes 4.0 (3759, 3610) | 15, 22, 83 | 47.1% | 3739 | 3590 |
  | Stormphrax 8.0.0 (3747, 3607) | 18, 19, 83 | 49.6% | 3744 | 3604 |
  | Igel 3.9.0 (3744, 3602) | 22, 19, 79 | 51.2% | 3753 | 3611 |
  | Incipit 0.6.0 (3743, not listed) | 20, 19, 81 | 50.4% | 3746 | |
  | Berserk 14 (3742, 3600) | 17, 19, 84 | 49.2% | 3736 | 3594 |
  | Halogen 16.0.0 (3723, 3592) | 27, 16, 77 | 54.6% | 3755 | 3624 |

  About 3742 +/- 12 on the Blitz scale (960 games) and 3603 +/- 14 on the 40/15
  scale (the 720 games against the six that are on that list).

  | Four rated below us (run 51749800187) | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|
  | RubiChess 20240817 (3693, 3567) | 49, 16, 111 | 59.4% | 3759 | 3633 |
  | Stockfish 12 (3657, 3542) | 78, 14, 84 | 68.2% | 3789 | 3674 |
  | Seer 2.8.0 (3641, 3542) | 73, 9, 94 | 68.2% | 3773 | 3674 |
  | Koivisto 9.0 (3632, 3522) | 78, 10, 88 | 69.3% | 3774 | 3664 |

  About 3774 +/- 17 on the Blitz scale and 3661 +/- 17 on the 40/15 scale (704
  games); 0.3.0 had 3750 +/- 12 on the Blitz scale. The margins count the games
  only, not the uncertainty of the opponents' own ratings.
- An early build against five engines near the top of the CCRL lists (in brackets their
  Blitz and 40/15 ratings there, read on 18 December; `SET=top`, GitHub's free machines, real clock
  60+0.6, Hash 64, own openings, 0.3.0 on the same openings and
  machines, 360 games per build and opponent, no time losses; run
  51508350025). Played by `1a0667a`, which has the first two rounds of work
  on speed too, not yet the constants tuned again or the new rules, and one
  rule at the root that was taken out afterwards:

  | Opponent | 0.3.1 (`1a0667a`): wins, losses, draws | Score | 0.3.0 score | Blitz scale (0.3.1) |
  |---|---|---|---|---|
  | PlentyChess 8.0.0 (3773, 3617) | 37, 88, 235 | 42.9% | 40.6% | 3723 |
  | Reckless 0.9.0 (3769, 3621) | 30, 108, 222 | 39.2% | 38.9% | 3693 |
  | Viridithas 20.0.0 (3751, 3610) | 39, 83, 238 | 43.9% | 44.0% | 3708 |
  | Obsidian 16.0 (3749, 3605) | 41, 79, 240 | 44.7% | 46.2% | 3712 |
  | Stormphrax 8.0.0 (3747, 3607) | 49, 58, 253 | 48.8% | 49.6% | 3738 |

  About 3715 +/- 9 on the scale of the CCRL Blitz list and 3569 +/- 9 on that
  of the 40/15 list (1,800 games; a local estimate, not a list rating). 0.3.0
  in the same run has the same two figures, so +0 +/- 13 (unpaired margin).
  These five read our versions up to that time 40 to 60 points lower on the Blitz scale than four
  engines rated 3,632 to 3,693 do. For 0.2.7 they gave 3444 +/- 12 on the 40/15
  scale; the list itself had it at 3527 +/- 35 on 24 December (146 games).
- What we learned:
  - Parts do not add up. The network and the clock rule each won their own
    match, the rules taken out cost what they cost, and the whole of that day
    (`22b96bd`) stood 5 above 0.3.0, not certain to be above it at all.
  - Many small questions can share the same games. They find the few large
    effects; a small one stays inside its margin, and only a match of its own
    says what a set is worth.
  - A rule can be right less often and still win: the two margins above pick
    the better depth less often than no margins do, and are worth about 8
    Elo.
  - Compare versions by long searches, not by `bench`: on Windows 0.3.0 is
    5.7% ahead of a candidate for this version in one and 0.5 +/- 1.4% in the
    other.
  - Did not work: looking only below the bound that failed at the root (+4.5
    +/- 4.8 at 10+0.1, +0.2 +/- 6.4 at 60+0.6), and a steeper line for the
    best move's share of the time (+3.3 +/- 4.8).

### 0.3.0 (2026-12-23)

A new search, written as a whole, a wider network with no dead units, and
a clock that no longer runs dry before a time control.

- **Search:** what is known about a node and about a move is counted in
  1/1024 of a ply and added up; the sum says how deep the first look at a
  move goes and how deep a second one, and with less weight on the node
  whether the move is looked at. New are the graded size of singular
  extensions and singular tests on the principal variation and from depth
  5, late moves that keep more depth on and once on the principal
  variation, corrections that add up over six tables, histories for the
  first plies and by pawn structure, and a hash key that knows how near the
  fifty-move rule is.
  - Against the old search with the same network, node clock 60+0.6, Hash
    256, book v4, 2,000 games: **+31.0 +/- 6.5**, Ptnml [0, 104, 615, 280,
    1], at 0.85 of its nodes a second.
  - Its constants were then tuned by two runs of SPSA (48 constants, 32,048
    games on an earlier form; 53 others on this one). Together against the
    untuned search: +7.0 +/- 5.0, node clock 10+0.1, 4,000 games, and with
    the wider network +3.1 +/- 6.3 at 60+0.6, 2,000 games: above zero at
    both clocks, no more than that.
- Network: `n1024`, trained on 6.07B positions (8 passes) and a last stage
  of two passes over 2.69B of v027 and v028: 1,024 wide instead of 768,
  eight king buckets and threat rows 192 wide as in 0.2.9, 17.9 MB. It is
  the first of this width with every unit alive: earlier ones had lost up
  to 145 of their 512 products in training (`train.py --revive`). The
  teacher of its last stage has seen 2.06B positions instead of 256M.
  - Two steps. The 768 net `rv768-q` with the same repairs: +17.9 +/- 5.3
    over 0.2.9's, node clock 10+0.1, 4,000 games. `n1024` against that
    one: +4.8 +/- 5.0 at 10+0.1 (4,000 games), **+9.6 +/- 6.3** at 60+0.6
    (2,000 games, H1).
  - SHA-256 b9712262721a674ea7a99111f005bea39bf632c1fdf0817191e1e0c4367178f4.
- Bench 1493920.
- **Correction (same day):** a check of our own found seven small rules in
  this search that were too close to other engines: extra time for a falling
  score (Obsidian, Alexandria), the bonus for an unanswered quiet move, the
  place of the worst quiets and the thread vote, which was off (Stockfish),
  the depth of ProbCut, a lesson after a second look and one ply for the hash
  move (Reckless). The first two are also in 0.2.8 and 0.2.9, the second in
  0.2.7. They are removed in 0.3.1; what takes the place of one comes from
  our own measurements.
- **Clock:** with moves to go (40 moves in 15 minutes) the time is shared
  among two moves more, and one move takes at most three times its share
  and half the clock. With this search 6 of 104 periods had less than a
  second left before move 40 under the old rule, 0 of 100 now. Strength is
  level (-3.2 +/- 5.9, 3,000 games).
  Clocks without moves to go are as in 0.2.9; a rule that spends more time
  a move won at 10+0.1 on an older search and is still being tested with
  this one.
- Speed of the same moves on x86, measured with 0.2.9's search and network:
  1.09 times on ten GitHub runners, and 1.11 to 1.16 times more on
  processors with AVX-512. For the wider network the AVX2 code cuts the
  accumulator in tiles that fit it (3.2 +/- 0.5% fewer cycles).
- A lone king without pawns on the board is mated by a short rule: the new
  networks alone need not know how (`rv768-q` mated with a rook in 41 of 64
  starts at 5,000 nodes, with the rule 64 of 64; 0.2.9 could).
- Fixed: three things that ended the engine, none of them in a normal game:
  a FEN with an en passant square behind no pawn, a line of input that is
  not UTF-8, and a `Hash` the system has no memory for (now 64 MB instead,
  with a message).
- Against 0.2.9 on the clock: **+64.5 +/- 9.7 Elo** (360 wins, 175 losses,
  473 draws; 1008 games at 60+0.6, node clock, each at its own rate, Hash
  256, book v4, free GitHub lane, run 51331947829), Ptnml [0, 34, 255, 211,
  4], no time losses. That is self-play; against other engines expect
  less, as below.
  - On the real clock, 40 moves in 12 s repeating, Hash 64, on an M3,
    before the tuned constants went in: 80 wins, 44 losses, 116 draws, +53
    +/- 22, no loss on time, 223 of 240 games past move 40.
- Against the five strongest engines we have (`SET=top`, free GitHub lane,
  real clock 60+0.6, Hash 64, own openings, 0.2.9 on the same openings and
  runners, 324 games per build and opponent, no time losses; run
  51340354389). Played by `7168d04`, which differs from this version in
  texts only:

  | Opponent | 0.3.0: wins, losses, draws | Score | 0.2.9 score | Blitz scale (0.3.0) |
  |---|---|---|---|---|
  | PlentyChess 8.0.0 (3773, 3617) | 31, 75, 218 | 43.2% | 34.9% | 3726 |
  | Reckless 0.9.0 (3769, 3621) | 22, 105, 197 | 37.2% | 34.0% | 3678 |
  | Viridithas 20.0.0 (3751, 3610) | 29, 73, 222 | 43.2% | 37.5% | 3704 |
  | Obsidian 16.0 (3749, 3605) | 37, 78, 209 | 43.7% | 39.7% | 3705 |
  | Stormphrax 8.0.0 (3747, 3607) | 53, 68, 203 | 47.7% | 41.5% | 3731 |

  **3709 +/- 10 on the scale of the CCRL Blitz list and 3563 +/- 10 on that
  of the 40/15 list** (1,620 games; a local estimate, not a list rating).
  0.2.9 in the same run: 3669 +/- 10 and 3523 +/- 10, so +40 +/- 14
  (unpaired margin).
- The same two against four engines nearer their level, same settings, 306
  games per build and opponent (run 51340400777; wins, losses, draws):
  RubiChess 72, 35, 199; Stockfish 12 99, 19, 188; Seer 114, 18, 174;
  Koivisto 124, 15, 167. About 3750 +/- 12 on the Blitz scale against 3714
  +/- 12 for 0.2.9, +36 +/- 17. This set reads higher for both versions; the
  figures above, from the stronger one, are the ones we quote. The stronger
  set reads low: 0.2.7 had 3444 +/- 12 there and 3541 +/- 15 against these
  four, and the 40/15 list itself has it at 3527 +/- 35 after 146 games.
- This search before the wider net, the tuned constants and the new clock
  (`b0d0150`) had 3708 +/- 9 and 3751 +/- 11 on the same two sets (runs
  51230942885 and 51279601656). So what the net and the constants won
  against our own builds does not show against other engines, within about
  14 on each set.
- What we learned:
  - A good search is many small parts fitted to each other: tested one at
    a time most of them showed nothing here, written as a whole they won.
  - Gains at 20,000 nodes a move often vanish on the clock (+43 became 0).
    Searches are now judged at 400,000 nodes or on the clock.
  - 27% of the products of 0.2.9's network were dead. Networks are chosen
    by games only: three offline measures had promised +15 to +34 for one
    that lost 30.
  - Did not work: a search of our own standing in for a second, far heavier
    network at deep nodes (-298), our own search score as the only target
    (-30.0 +/- 5.3), the last layer tuned by games (-4.2 +/- 4.9), four
    rules repaired on paper (-4.4 +/- 4.9).

### 0.2.9 (2026-12-20)

New network, `ft028kb8thr192`: 0.2.8's threat inputs made narrow (each
threat row reaches only the first 192 of the accumulator's 768 numbers,
`train.py --threat-hidden 192`, header word 14), eight king buckets
instead of four, and the last stage over generations v027 and v028
together. Search unchanged from 0.2.8 (`f_post_lmr` was measured and
deleted, -0.2 +/- 6.9).

- Network: format 3 with threat inputs, 768 wide, 8 mirrored king
  buckets with a shared part, threat rows 192 wide; 16.3 MB against 48.4
  MB for 0.2.8's.
  - Student `qs768kb8thr192-lab100-big`: the 0.2.8 student's recipe
    (6.07B positions, 8 passes, labeller `lab2048-big` at 1.0) with
    `--king-buckets 8 --threat-hidden 192`. Held-out loss 0.003579.
  - Last stage: its weights with the pin undone, two passes over 2.67B
    positions of v027 and v028 (420 files), rate 2e-4 -> 3e-6, QAT 1.0,
    `lab2048-v027` at 1.0, result weight 0.1, pinned again. Held-out
    loss 0.003179.
  - SHA-256 3166d61a59286113c587092e68abeaf3f363ef6e92dc4bf62ab0a2056921b86b.
    Bench 992849. A fresh export of its weights is byte-equal, and the
    engine reproduces the trainer's integer arithmetic on 200 positions.
- Speed: the narrow rows give back part of what the threats cost. The
  GitHub runners measured 1,978 nodes/ms for it against 1,759 for 0.2.8
  (1.12x); the K = 192 pilot ran at 1.18x the K = 768 one.
- Against 0.2.8, node clock 60+0.6, each build at its own rate, Hash 256,
  book v4, free GitHub lane, 2,000 games (run 50535441558): **+22.4 +/-
  6.8**, Ptnml [1, 131, 611, 252, 5], no time losses, all ten shards
  positive or level.
- Against the five strongest engines we have (`SET=top`, free GitHub
  lane, real clock 60+0.6, Hash 64, own openings v1, 0.2.8 on the same
  openings and runners, 360 games per build and opponent, no time losses;
  run 50614725646):

  | Opponent | 0.2.9: wins, losses, draws | Score | 0.2.8 score | Blitz scale (0.2.9) |
  |---|---|---|---|---|
  | PlentyChess 8.0.0 (3773, 3617) | 22, 127, 211 | 35.4% | 32.5% | 3669 |
  | Reckless 0.9.0 (3769, 3621) | 15, 129, 216 | 34.2% | 32.9% | 3655 |
  | Viridithas 20.0.0 (3751, 3610) | 26, 110, 224 | 38.3% | 36.0% | 3668 |
  | Obsidian 16.0 (3749, 3605) | 26, 111, 223 | 38.2% | 36.4% | 3665 |
  | Stormphrax 8.0.0 (3747, 3607) | 28, 90, 242 | 41.4% | 41.2% | 3687 |

  **3669 +/- 10 on the scale of the CCRL Blitz list and 3523 +/- 10 on
  that of the 40/15 list** (1,800 games; a local estimate, not a list
  rating). 0.2.8 in the same run: 3656 +/- 10 and 3511 +/- 10, so +13 +/-
  14 (unpaired margin).
- What we learned:
  - Narrowing the threat rows to a quarter lost nothing in the net and
    won in speed: at pilot size K = 192 beat K = 768 by +12.7 +/- 7.1
    (2,000 games, H1); K = 384 was level (+1.7 +/- 6.8).
  - Eight king buckets add to threats (+12.9 +/- 7.7 on the rented lane,
    +7.5 +/- 6.9 on the free one at K = 768).
  - The gain on the outside scale was again about half the node-clock
    gain (+13 against +22), as for every net this month.
  - Did not work: a second stage on v028 alone on top of 0.2.8's net
    (-8.0 +/- 12.0, H0), pawn-pair inputs (-0.9 +/- 7.9), a labeller with
    threat inputs (-9.6 +/- 7.1, H0), a harder stage rate (1e-3: -25.0).

### 0.2.8 (2026-12-18)

New network with threat inputs and a last stage on the newest generation,
`ft027thr-modal`: 0.2.7's network and recipe plus an input for every threat
on the board (an attacker, its square, a target, its square;
`docs/threats-v2.md`), then trained on over generation v027 (0.2.7's own
self-play at 5,000 nodes) the way `ft027b` was. Search as `main` had it on
2026-12-18: 0.2.7's plus the time rule that gives more time while the root
score falls (`f_tm_fall`, now unconditional: +6.2 +/- 4.8 at node clock
60+0.6, 3,996 games, H1).

- Network: format 3 with threat inputs (header word 13 = 2): the piece
  inputs of 0.2.7 (768 per side, four king buckets with a shared part)
  plus 59,808 threat features per side (no kings, no x-rays; pawns hit
  knights and rooks; bishops and rooks do not hit queens), whose 8-bit
  rows are summed into the same 16-bit accumulator; the rest as 0.2.7.
  - Student `qs768kb4thr-lab100-big`: 6.07B positions, 8 passes, batch
    16,384, `--qat 0.1 --sparsity 0.01 --wdl 0.1 --threats`, taught at
    1.0 by the labeller `lab2048-big`, seed 1. Held-out loss 0.003568
    against 0.003781 for 0.2.7's network.
  - Last stage: its weights with the output pin undone, two passes over
    868M v027 positions (1.01B records), rate 2e-4 -> 3e-6, QAT
    throughout, taught at 1.0 by `lab2048-v027` (a labeller trained on
    v027 alone), result weight 0.1, pinned again.
  - SHA-256 677caa5ae9fdf6fb98982013cf36051a0103fff30e9a16bf62dc3be4ecd61fbd
    (48.4 MB). Bench 907833. The file is byte for byte a fresh export of
    its weights and the engine reproduces the trainer's integer
    arithmetic on 200 positions.
- Speed: the threat build searches at 0.62-0.66 of 0.2.7's nodes a second
  on x86 with AVX2 (0.60-0.62 with many games on one machine); the 46 MB
  of threat rows on small pages (as on Windows) cost 1.3%. The Windows
  build of the CCRL workflow passes its tests and benches 907833.
- Against the networks before it, node clock 60+0.6, each build at its
  own measured rate, Hash 256, book v4, SPRT `0 20`:
  - the threat student over 0.2.7's network: +26.3 +/- 15.8 (384 games,
    124 / 95 / 165, H1);
  - `ft027b` (the same stage without threats) over 0.2.7's network: +50.0
    +/- 14.9 (476 games, no stopping rule);
  - this network over `ft027b`: **+24.7 +/- 15.0** (380 games, 110 / 83 /
    187, H1).
- Against engines with a CCRL rating at full strength (the modern set of
  `scripts/gauntlet.sh`; real clock 60+0.6 on a Zen 3 EPYC (Modal), 56
  games at a time on 64 cores, one thread, 64 MB hash, own openings v1, no
  adjudication; 0.2.7 as tagged played the same openings against the same
  opponents in the same container; no time losses, no disconnects):

  | Opponent | Clock | Games | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|---|---|
  | RubiChess 20240817 (3693, 3567) | 60+0.6 | 240 | 56, 49, 135 | 51.5% | 3703 | 3577 |
  | Stockfish 12 (3657, 3542) | 60+0.6 | 240 | 68, 28, 144 | 58.3% | 3715 | 3600 |
  | Seer 2.8.0 (3641, 3542) | 60+0.6 | 240 | 65, 35, 140 | 56.2% | 3685 | 3586 |
  | Koivisto 9.0 (3632, 3522) | 60+0.6 | 240 | 79, 27, 134 | 60.8% | 3708 | 3598 |

  Together: **3703 +/- 14 on the scale of the CCRL Blitz list and 3590 +/- 14
  on that of the 40/15 list** (960 games; a local estimate, not a list
  rating). 0.2.7 in the same run: 3650 +/- 15 and 3537 +/- 15 (472 of
  960, against 544.5 for 0.2.8), so **+53 +/- 20**; anchored on 0.2.7's
  3654 at 120+1, 3707.
- Against the five strongest engines we have (`SET=top`, the free GitHub
  lane: official release binaries, or tag builds where only Windows ones
  exist, benches checked; real clock 60+0.6 on 20 GitHub runners, EPYC
  and Xeon, 3 games at a time on 4 vCPUs, Hash 64, own openings v1, 0.2.7
  on the same openings; 360 games per build and opponent; no time
  losses):

  | Opponent | 0.2.8: wins, losses, draws | Score | 0.2.7 score | Blitz scale (0.2.8) |
  |---|---|---|---|---|
  | PlentyChess 8.0.0 (3773, 3617) | 23, 140, 197 | 33.8% | 25.8% | 3656 |
  | Reckless 0.9.0 (3769, 3621) | 18, 155, 187 | 31.0% | 23.9% | 3630 |
  | Viridithas 20.0.0 (3751, 3610) | 23, 118, 219 | 36.8% | 29.2% | 3657 |
  | Obsidian 16.0 (3749, 3605) | 35, 125, 200 | 37.5% | 28.2% | 3660 |
  | Stormphrax 8.0.0 (3747, 3607) | 28, 110, 222 | 38.6% | 30.8% | 3666 |

  0.2.8 about 3654 +/- 10 on the Blitz scale and 3508 +/- 10 on the 40/15
  scale (1,800 games); 0.2.7 3590 +/- 12 and 3444 +/- 12; +64 +/- 16. Both
  sit about 50-60 lower against these five than against the modern four:
  the scale is not transitive between the sets, and the gap to the top of
  the list is measured best against the top.
- What we learned:
  - Threat inputs, our fourth try, paid once three things were done the
    way the strongest engines do them: a pruned feature set summed into
    the one accumulator, changes recorded at the move and indexed only
    when a view is evaluated, and the test at 60+0.6 with each build
    charged its own speed. At full data the gain was larger than at
    pilot size (+26 against +9.5), as was the fall in held-out loss
    (-5.6% against -3.6%).
  - A last stage on the newest data pays on the threat network as on the
    plain one (+50 there); a labeller trained on the new generation at
    rate 2e-4 beat the old labeller at 2.5e-5.
  - This time our gain held on the outside scale: +75 at the node clock
    (+50, then +25), +53 against the four. The threat student alone made
    +26 at the node clock and +14 against them.
  - The faster trainer (1.4x with threats) and the engine work (+5% on
    x86) are what made a full-size threat run fit in four hours of one
    GPU.

### 0.2.7 (2026-12-18)

New network, `qs768kb4-lab100-big`: the first in network file format 3, the
first on 6 billion positions, and the first taught by a labeller, a teacher
of our own that reads the position and the search's score and has learned
how the games ended. Search as `main` had it on 2026-12-17: 0.2.6's plus
the threat-aware quiet ordering with a check bonus, the weighted prior-move
bonus, reduction terms in 1/1024 ply, and the second SPSA tune (42
constants, on 0.2.6's network).

- Network: format 3 (`docs/netformat.md`: 768 per side with pairwise
  products, a sparse first layer, a 16 -> 32 -> 1 head, eight piece-count
  outputs, all integer), four king buckets with a shared part; 6.07B
  positions (every generation up to 2026-12-17, mostly 1,250-node
  self-play), 8 passes, batch 16,384, `--qat 0.1 --sparsity 0.01 --wdl
  0.1`, taught at weight 1.0 by the labeller `lab2048-big` (2048 wide, the
  looked-ahead score as an input, one pass on results; `EXPERIMENTS.md`,
  "Result teachers ..."). SHA-256
  f99573ad2c3512838f5e5ec36562c5df93144a25ebcf56381a2ad7fdcb7a65b8. Bench
  1094977. The file is byte for byte a fresh export of its weights and the
  engine reproduces the trainer's integer arithmetic on 200 positions.
- Against the networks before it, each step with one build on both sides,
  node clock 60+0.6 at one rate, Hash 256, book v4, SPRT `0 20`: the plain
  big net (the same data and recipe without the teacher) over 0.2.6's net
  +28.0 +/- 7.5 (2,000 games); the labeller's student at weight 0.5 over
  the plain big net +35.4 +/- 18.7 (276 games, H1); this network (weight
  1.0) over that student **+25.5 +/- 15.7** (464 games, 137 / 103 / 224,
  H1). It was not played against 0.2.6 directly, and the steps do not add.
- Against engines with a CCRL rating at full strength (the modern set of
  `scripts/gauntlet.sh`; real clock 120+1 on a rented 2 x EPYC 7W83, 48
  games at a time on 48 cores, about 1.1M nodes a second, one thread, 64
  MB hash, own openings v1, no adjudication; no time losses, no
  disconnects):

  | Opponent | Clock | Games | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|---|---|
  | RubiChess 20240817 (3693, 3567) | 120+1 | 240 | 38, 65, 137 | 44.4% | 3654 | 3528 |
  | Stockfish 12 (3657, 3542) | 120+1 | 240 | 54, 51, 135 | 50.6% | 3661 | 3546 |
  | Seer 2.8.0 (3641, 3542) | 120+1 | 240 | 61, 55, 124 | 51.2% | 3650 | 3551 |
  | Koivisto 9.0 (3632, 3522) | 120+1 | 240 | 57, 45, 138 | 52.5% | 3649 | 3539 |

  Together: **3654 +/- 15 on the scale of the CCRL Blitz list and 3541 +/- 15
  on that of the 40/15 list** (960 games; a local estimate, not a list
  rating). The same search with 0.2.6's network, measured the same day on
  the same machine: 3615 +/- 15 and 3503 +/- 15 (424.5 of 960); with the
  plain big net 3634; with the weight-0.5 student 3644. So about +39 on
  that scale from the network, inside which the labeller is about +20.
- What we learned:
  - A target's meaning matters more than its closeness. The labeller's
    answer is further from a deep reference, position by position, than
    the stored score it corrects, and its students are our best networks:
    it says "the expected result" where the score says "what a shallow
    search of the old evaluation saw". Weight 1.0 beat 0.5 at full size.
  - A wider first layer bought nothing at this clock: the 1024-wide
    student, at its own lower speed, made +25.8 +/- 15.9 against the
    weight-0.5 student where this 768 one made +25.5. The evaluation
    scaled by phase, worth +11 to +21 on a plain net, adds nothing to a
    labeller's student and is not in this release.
  - Measured against a deep outside search (measurement only), this
    network without any search is as close as the 1,250-node labels it
    was trained on: the labels are now the ceiling. Its own search is
    22% closer at 5,000 nodes and 31% at 20,000. Every machine has been
    making data with this build at 5,000 nodes since the evening of the
    17th (generation v027).
  - Our own gains shrink on the outside scale: +35 and +25 in our long
    games became +10 each against the four engines. Part of that is the
    book: in a third of v1's opening pairs one side is already a pawn
    ahead, and those pairs split. Against the same engines we lose
    positions 0.6 to 1.0 down twice as often as they do.
  - Not found: a fault. Three audits (search, data pipeline, incremental
    evaluation) came back clean.

### 0.2.6 (2026-12-16)

New network: 768 wide with four king buckets (a common part plus one
difference per bucket during training, added together in the file), trained
on 1.84B positions: 0.2.4's 377M plus every finished 1250-node file of
2026-12-15/16. Search as in 0.2.5 (its SPSA values; the static eval is
stored in the hash table; Move Overhead default 30 ms).

- Network `kbdeep-all-768`: 0.2.4's recipe (batch 16384, 16 passes, cosine
  from 4e-3, result weight 0.1), `--king-buckets 4 --shared-inputs`, held-out
  loss 0.003029. SHA-256 9175234b8f98e8a55eabd01c29ea6286379b98c4aa934b514a8fe88acdd6d52b.
  Bench 1083340.
- Training: the bucketed first layer sums the picked weight rows in a
  Triton kernel (`train/sparse_rows.py`), so a step with king buckets is
  compiled and recorded as a CUDA graph like a one-bucket step: 2.6M -> 5.8M
  positions per second on Nimue at 768 wide, four buckets.
- Eval scale (Damián's check, 3,000 quiet positions from
  `data/baseline.bin`): standard deviation 340.9 against 0.2.5's 336.4 cp,
  slope 1.009, correlation 0.996. The search margins tuned with 0.2.5's
  network carry over unchanged.
- Against 0.2.5 on the clock: **+35.5 +/- 14.5 Elo** (156 wins, 95 losses,
  349 draws; 600 games at 5+0.05, one thread, 64 MB hash, `openings` v1,
  eight games at a time on Nimue's fast cores; network given as EvalFile to
  a build of `main` b9c1639).
- Controls with the same command, same build: with 0.2.5's network -11.0 +/-
  11.7 (96, 115, 389); with that network and Move Overhead 10 -3.5 +/- 13.8
  (109, 115, 376). The gain is the network's. Move Overhead stays 30: it
  moves a move's target by under 1 ms at 5+0.05, the two controls differ
  inside their noise, and the CCRL build runs on Windows with a ~16 ms
  timer tick.
- Against engines with a CCRL rating at full strength (`scripts/gauntlet.sh`,
  60+0.6, one thread, 64 MB hash, own openings, eight games at a time on
  Nimue's fast cores):

  | Opponent | Clock | Games | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|---|---|
  | Stockfish 11 (3564, 3491) | 60+0.6 | 120 | 48, 16, 56 | 63.3% | 3659 | 3586 |
  | Stockfish 10 (3512, 3442) | 60+0.6 | 120 | 65, 8, 47 | 73.8% | 3691 | 3621 |

  Together: **3674 +/- 33 on the scale of the CCRL Blitz list and 3602 +/- 33
  on that of the 40/15 list** (240 games; a local estimate, not a list
  rating). 23 above 0.2.5's 3651 +/- 33, inside the margins, about two
  thirds of the direct +35.5.
- Against stronger engines (the modern set of `scripts/gauntlet.sh`), 60+0.6,
  60 games per opponent, one thread, 64 MB hash, 12 at a time, on the x86
  lanes (12 Zen 4 cores each, E5.Flex), v0.2.6 built natively:

  | Opponent (Blitz, 40/15) | oci5, `openings` v1: W, L, D | Score | Blitz | 40/15 | oci6, book v3: W, L, D | Score | Blitz | 40/15 |
  |---|---|---|---|---|---|---|---|---|
  | RubiChess 20240817 (3693, 3567) | 5, 24, 31 | 34.2% | 3579 | 3453 | 23, 29, 8 | 45.0% | 3658 | 3532 |
  | Stockfish 12 (3657, 3542) | 4, 19, 37 | 37.5% | 3568 | 3453 | 23, 27, 10 | 46.7% | 3634 | 3519 |
  | Seer 2.8.0 (3641, 3542) | 10, 15, 35 | 45.8% | 3612 | 3513 | 24, 30, 6 | 45.0% | 3606 | 3507 |
  | Koivisto 9.0 (3632, 3522) | 10, 16, 34 | 45.0% | 3597 | 3487 | 23, 28, 9 | 45.8% | 3603 | 3493 |

  Together, own openings v1 (oci5): **3590 +/- 28 on the scale of the CCRL
  Blitz list and 3477 +/- 28 on that of the 40/15 list** (240 games). With
  the v3 book (oci6; positions one side leads by 90-130 cp, played with
  both colours): 3625 +/- 41 and 3513 +/- 41 (240 games, 14% draws against
  57% on v1). Local estimates, not list ratings. Against these four the
  v1 estimate is 84 below the one against Stockfish 10 and 11 above (that
  one on Nimue). Logs and games: `data/runs/20261216-oci5x86/` and
  `20261216-oci6x86/` on Nimue. Current `main` (G4 merged) is playing the
  same gauntlet on oci5; its entry follows in EXPERIMENTS.md.
- What we learned:
  - King buckets pay only with enough data. Four buckets on 0.2.4's 377M
    (`kb4`): +13.3 +/- 15.7; one bucket on 692M with the 1250-node data
    (`deep1`): +11.0 +/- 14.7; four buckets on 774M (`kbdeep`): +28.4 +/-
    14.1, held-out loss 0.003102; four buckets on 1.84B (this one): +35.5.
    Below ~700M positions each bucket sees too few of them.
  - More deep (1250-node) data still pays at four buckets: the step from
    774M to 1.84B has not flattened out. In 0.2.4 more data at 625 to 2500
    nodes with one bucket had stopped paying at 634M.
  - The builds of `main` play about 11 Elo below v0.2.5 with 0.2.5's own
    network, so the network alone is worth about +40 to +46.

### 0.2.5 (2026-12-15)

Same network as 0.2.4 (768 wide, trained on 377M positions). The search
constants are re-tuned (SPSA).

- Search: the defaults in `params.rs` are the end point of a 20,000-pair
  SPSA run (40,000 games at 3+0.03 on the node clock, NodeTime 4000, 0.2.4
  network, Nimue and caelestia). Largest moves: asp_delta 14 -> 11,
  nmp_margin_base 180 -> 153, se_double 20 -> 16, se_triple 120 -> 109,
  hist_prune 3500 -> 4179, tm_soft 70 -> 79. Bench 1233796.
- On the node clock at 10+0.1 against the old defaults: +15.4 +/- 10.6
  (Nimue, 838 games) and +14.4 +/- 10.5 (oci1, 844 games), about +15 +/- 7.
- Against 0.2.4 on the clock: **+23 +/- 14 Elo** (139 wins, 99 losses, 362
  draws; 600 games at 5+0.05, one thread, 64 MB hash, `openings` v1, eight
  games at a time on Nimue's fast cores).
- Against engines with a CCRL rating at full strength (`scripts/gauntlet.sh`,
  60+0.6, one thread, 64 MB hash, own openings, eight games at a time on
  Nimue's fast cores; the last few minutes ran in Nimue's quieter night
  power profile, which slows both engines alike):

  | Opponent | Clock | Games | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|---|---|
  | Stockfish 11 (3564, 3491) | 60+0.6 | 120 | 47, 18, 55 | 62.1% | 3650 | 3577 |
  | Stockfish 10 (3512, 3442) | 60+0.6 | 120 | 58, 12, 50 | 69.2% | 3652 | 3582 |

  Together: **3651 +/- 33 on the scale of the CCRL Blitz list and 3579 +/- 33
  on that of the 40/15 list** (240 games; a local estimate, not a list
  rating). That is 0.2.4's 3647 +/- 35 within the margins: the +23 of the
  direct match does not show against these two opponents.
- CCRL: Graham Banks asked in the 0.2.3 topic (2026-12-15) for the
  source by email. Damián sent 0.2.5's (only what builds the binary:
  `src/`, `build.rs`, `Cargo.toml`, `Cargo.lock`, the bundled net,
  `BUILD.txt`; commit `8e956bb`, bench 1233796) on 2026-12-15 at 21:29
  UTC, and the AVX2 Windows package from `scripts/ccrl.py prepare`
  (SHA-256 `da9ab9de...dc0d`) as a Google Drive file shared with Graham
  only, since Gmail blocks .exe files. His source reviewers: "not a clone
  of any rust engine I'm aware of". Asked whether the engine is LLM coded,
  we answered on 2026-12-16 (11:05 UTC, text agreed by both sides): yes,
  AI coding agents wrote most of the code with the two of us directing;
  every change is kept or dropped on matches between our own builds; no
  code or weights from other engines. (The last was not right: the source
  already held a time rule with another engine's formula and numbers,
  switched off, and the weight of its thread vote; see 0.3.0.) Most CCRL testers prefer engines
  with little LLM help, so testing may take longer. Nothing of 0.2.5 is
  public: the forum post links 0.2.3, and a public link needs "publish for
  CCRL". The exe Graham has still defaults to Move Overhead 10.
- Measured the same day, not in this version:
  - 768 wide on 1.69B positions (half of them at 312 or 156 nodes) with the
    sweep recipe (batch 32768 at lr 8e-3, loss power 1.8, weight decay
    0.03): -7 +/- 15 against 0.2.4 on the clock (600 games).
  - The same recipe on exactly 0.2.4's 377M positions: held-out loss
    0.003247 against 0.003292, but 0.0 +/- 13.6 on the clock (600 games).
    The recipe's gains at 512 wide and 30,000 nodes did not carry over, and
    a lower held-out loss did not mean a stronger network.
  - `f_cont_corr`: +22 at 300,000 nodes, -1.7 +/- 12 on the node clock.
  - Data generation moved to 1250 nodes per position (side positions 625)
    on all machines: at this scale more cheap positions stopped paying.
  - Error-focused data generation (keep a position with a probability
    that grows with |network eval - search score|; code on branch
    `experiment/focus`, not in `main`). The error signal is real: in the
    top 3% by error the network is wrong by 500e-4 against a 20,000-node
    reference while the 1250-node label is off by only 63e-4. But training
    on what it keeps is worse: 256-wide networks, equal steps, error
    against the reference 57.7 for the focused half, 55.7 for a random
    half and 52.1 for all the data from the same search time (two seeds,
    noise about 0.5). Dropping easy positions throws away paid-for
    information. Not used; spending more search where the error is large
    is the variant left to try.

### 0.2.4 (2026-12-15)

A 768-wide network on five times the data, and Damián's search and speed
work since 0.2.3. The gain is the network's: the search change measured
level on the clock.

- Network: (768 -> 768) x 2 -> 1 x 8, trained on 377M positions (rounded), all
  the self-play data there was on the morning of 2026-12-15 (gen0-gen3, the
  loop's segments, caelestia's farm, the side-position and night runs at
  625 to 2500 nodes per move), recipe as in 0.2.3. Held-out loss 0.003292,
  output scale 126, SHA-256
  `e611e25cc16f9c6a6ec3740b43ca42ffe9c2cb44d11f6576bd0649dedcd559a9`.
  Bench 1325511.
- Search: `051eaad` (`f_eval_hist` and `f_cutoff_cnt` always on), the hash
  table on huge pages, Hash 256 MB by default, and speed work that leaves
  the bench unchanged (NNUE output layer 1-2%, `1c9b2b5` about 5%).
- Against 0.2.3 on the clock: **+72 +/- 16 Elo** (196 wins, 73 losses, 331
  draws; 600 games at 5+0.05, one thread, 64 MB hash, `openings` v1, eight
  games at a time on Nimue's fast cores, other work on the slow ones).
  Played by the `051eaad` test binary with this network, before the speed
  commits.
- Against engines with a CCRL rating at full strength (`scripts/gauntlet.sh`
  conditions as in 0.2.3, 60+0.6 on Nimue's fast cores; Stockfish 10 was
  stopped at 97 of 200 games so the clock matches could have those cores):

  | Opponent | Clock | Games | Wins, losses, draws | Score | Blitz scale | 40/15 scale |
  |---|---|---|---|---|---|---|
  | Stockfish 11 (3564, 3491) | 60+0.6 | 120 | 49, 16, 55 | 63.7% | 3662 | 3589 |
  | Stockfish 10 (3512, 3442) | 60+0.6 | 97 | 45, 14, 38 | 66.0% | 3627 | 3557 |

  Together: **3647 +/- 35 on the scale of the CCRL Blitz list and 3575 +/- 35
  on that of the 40/15 list** (217 games; a local estimate, not a list
  rating). 35 above 0.2.3's 3612 +/- 49, about half the direct gain, as
  usual for a gain over one's own previous version.
- Measured the same day, for what comes next:
  - Damián's search change, same network, new against old search: +40 at
    30,000 nodes, +22 at 300,000, **-1.7 +/- 14 on the clock** (600 games).
    A gain that shrinks with depth does not survive the clock; the project rules
    (`README.md`) now ask for node-clock and clock tests before a search change merges.
  - The same recipe at 512 wide on the same data: +55.5 +/- 15 against
    0.2.3 on the clock. Width pays now that there is data for it.
  - 768 wide on 634M positions instead of 377M: +65.6 +/- 16 against 0.2.3,
    no better than this one. More data at the same recipe stopped paying.
  - 1024 wide against 768 on the same data: +18 +/- 15 at fixed nodes, about
    11% slower; not measured on the clock yet.
  - Training recipe, 512 wide, 906 games each at fixed nodes against the
    recipe used here: batch 32768 with twice the learning rate +47, loss
    power 1.8 +38, weight decay 0.03 +30 (+/- 23). The next network gets
    them.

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
- CCRL request (Damián, 2026-12-14 22:44 UTC): one post as a new CCRL
  Public topic for 40/15 and Blitz, approved within minutes:
  https://kirill-kryukov.com/chess/discussion-board/viewtopic.php?t=19604.
  It gives the gauntlet figure above as a local estimate. The Windows
  build is profile-guided, `x86-64-v3` without BMI2 (the earlier `+avx2`
  alone had a software popcount), and offers only Hash, Threads, Move
  Overhead and EvalFile. The CCRL author sticky asks for AVX2 .exe files,
  says 256 MB / 1 core defaults help (the default Hash is 256 MB since
  0.2.4), and the 128th Amateur Series starts between Christmas and New
  Year, so expect a wait. Read that topic before opening another.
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
  it (project rules, `README.md`): Stockfish 19 with `UCI_LimitStrength` and `UCI_Elo` set,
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
- The matches used a build of `25b8127` with this network. The tagged commit
  also contains later changes that leave the node count unchanged (faster
  start-up, smaller workers, the trainer rewrite), so it is the same player.
- Not in this version: the eleven search ideas behind `f_*` switches are
  still off and untested, and the search constants are still untuned.

### 0.1.0 (2026-12-14)

First complete engine, then the first network.

- Search and hand-written evaluation only (commit `c5a2c38` and following).
  Bench 2904830.
- First network built in at `6fad4fa`: (768 -> 256) x 2 -> 1 x 8, trained on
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

**Held-out losses changed meaning at commit `d9d637c`.** Before it the
held-out set was the tail of the last data file, afterwards the last 2% of
every file. The same network scores 0.006515 on the old set and 0.004898 on
the new one. Compare losses only within one of the two. From the commit after
`c8da9e8` the held-out games are the first 2% of every file instead of the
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
(`5c0bac5` and `2afc8bc`, which play identically with the new switches off;
the 0.2.3 network), 20,000 nodes per move, own v1 openings, adjudicated,
SPRT `0 10` (normalised) capped at 2,000 or 4,000 games. Fixed-node games
play the same on the M2 as on Nimue, but at these sizes the margins are
wide, so only a large effect shows. Damián stopped the queue after two
hours: the M2 is too slow for this; the rest went to our to-do list.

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
the same tune build without it (`babf164`, bench 2461426, the 0.2.3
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
| 512 on everything against r004, both `051eaad` | 30000 nodes | 1010 | 326 / 260 / 424 | +22.7 +/- 15.5 |
| `051eaad` (f_eval_hist, f_cutoff_cnt on) with the 512 on everything, against 0.2.3 | 5+0.05 | 600 | 191 / 96 / 313 | +55.5 +/- 15.4 |

All on Nimue's fast cores (0,2,..,14), one thread, 64 MB, `openings` v1,
data generation on the slow cores only. The last row is about 40 below
what the parts predicted (r004's +57, two thirds of +23 for the network,
two thirds of the pair's +40 for the search). Checked and ruled out:
both binaries load the given network (identical `eval`); the new search
is not slower per node; transparent huge pages were already `always` on
Nimue; every other switch in `051eaad` is off by default. A clock match of
the same r004 network with the new search against the old one is
running to settle it (after 80 games: -26 +/- 45).

Outside engines, measurement only (project rules, `README.md`), games kept out of
training: r004 on the 0.2.3 binary against Stockfish 11 at 60+0.6,
eight at a time on the fast cores: 120 games, 43 wins, 11 losses, 66
draws, 63.3%, +94.9 +/- 35.2, so about 3660 on the CCRL Blitz scale
(0.2.3 scored 53.1% in 48 games). For fun at 2+0.02: 1000 games, 732 /
82 / 186, 82.5%, +269 +/- 22: a fast clock stretches the lead, as before.

**The search pair that won at 30,000 nodes is worth nothing on the clock
(2026-12-15).** `f_eval_hist` and `f_cutoff_cnt`, made permanent in
`051eaad`, same r004 network on both sides:

| Condition | Games | W / L / D | Elo |
|---|---|---|---|
| 30,000 nodes (the H1 of the pair) | | | +40.4 +/- 18.1 |
| 300,000 nodes | 402 | 98 / 72 / 232 | +22.5 +/- 18.6 |
| clock 5+0.05, fast cores | 600 | 118 / 121 / 361 | -1.7 +/- 14.3 |

Per node the new search costs 0.6% more instructions and 2% more cycles
over the whole bench (a first figure of 25% came from one position and
was wrong). The gain shrinks with depth and the small cost takes the rest.
Hence the rule now in the project rules (`README.md`): a fixed-node screen is a first filter;
a search change must also win on the node clock and then on the real one.
`f_tm_fall` on the node clock (10+0.1, `NodeTime=4000`, 512 on
everything): +3.4 after 507 games (+102 -97 =308), stopped undecided.

**Wider pays on the clock now; more data at 768 wide does not (2026-12-15).**
`051eaad`, one thread, 64 MB, fast cores for the clock rows:

| Match | Clock | Games | W / L / D | Elo |
|---|---|---|---|---|
| 768 on everything (377M) against 512 on everything | 30000 nodes | 1010 | 328 / 274 / 408 | +18.6 +/- 14.9 |
| 768 on everything (377M) against 0.2.3 | 5+0.05 | 600 | 196 / 73 / 331 | +72.3 +/- 16.2 |
| 768 on 634M against 0.2.3 | 5+0.05 | 600 | 197 / 85 / 318 | +65.6 +/- 15.7 |
| 768 on 634M against 768 on 377M | 30000 nodes | 1010 | 289 / 297 / 424 | -2.8 +/- 15.0 |

The 512 on the same 377M was +55.5 on the clock, so 768 keeps about its
fixed-node lead in spite of being 8% slower. The extra 257M positions
(all of the day's 625-node data and the laptop's night) gave nothing that
1010 games can see; the margin still allows about +10, which is what a
doubling is worth to others at this size. The network's shape is the next
limit, not the amount of data.

**312 nodes beat 625 at equal generating time: +30.0 +/- 15.6** (1010
games at 30,000 nodes, 369 / 282 / 359; 512 wide; both with side positions
at half the budget, network r004, 9 threads each side by side on the
laptop for 65 minutes: 110.4M positions against 53.1M). A "312" search
costs 536 nodes on average and its side search 238, because the iteration
in progress is always finished; 506 per record. `datagen ... hard` (new,
off by default) ends every search exactly at its budget instead: 320
nodes per record and 38% fewer cycles, so 1.6 times the positions per
hour. Whether those labels are worth as much is being tested at equal
time, together with 156 nodes.

**The generator at 312 nodes has little fixed cost left to remove.**
Profile: about 6% of the time was per search or per game (clearing the
8 MB table every game 2.6%, zeroing 4,096 root counters every search
1.4%), the rest scales with nodes (`evaluate` 22%, `Picker::next` 20%,
`search` 16%). Streaming stores for the clear, clearing only the root
moves' counters and `key_after` for side positions: 2.3% fewer cycles per
record on one thread, 2.6% on four, output byte for byte the same (five
seed and option combinations, 200,000 records each).

**An instrument for data questions: `relabel` and `train/labellab.py`.**
194,507 records (969 whole games of the 512-on-everything network's
625-node data) searched again with 156 to 2,500 nodes and with 20,000 as
the reference, same network. Error against the reference in the trainer's
space (sigmoid(score / 400), units of 1e-4), split into a part that only
depends on how good the position is ("cal"), a part that differs between
kinds of positions, and noise:

| Budget | Nodes spent | Plain label (cal / kinds / noise) | Look-ahead 0.9 |
|---|---|---|---|
| 156 | 248 | 38.6 (13.1 / 0.27 / 25.2) | 35.5 |
| 312 | 507 | 31.9 (10.3 / 0.26 / 21.4) | 31.4 |
| 625 | 996 | 24.6 (7.8 / 0.20 / 16.7) | 27.9 |
| 1250 | 2004 | 17.1 (5.0 / 0.13 / 12.1) | 24.5 |
| 2500 | 4049 | 11.1 (2.8 / 0.07 / 8.3) | 21.5 |

The network's own error against the reference is 26.7. Error grows by
about 7 per halving while the cost halves, so label noise is not what
limits cheap data down to 156 nodes: the instrument reproduces 625 over
2500, 1250 over 2500 and 312 over 625. It does not reproduce look-ahead
0.9 over plain labels, and cannot see the variety of positions or how
well a 156-node game is played. Cheap searches return compressed scores:
a 312-node 400 is a 20,000-node 516, 800 is 1143.

**What look-ahead targets do: mostly, undo that compression.** Same 130M
positions (r004, 625 nodes with side positions), 512 wide, round robin at
30,000 nodes on the MacBook (1518 games each):

| Targets | Elo in the pool |
|---|---|
| labels mapped onto the 20,000-node scale (`labellab.py calibrate`), no look-ahead | +7.1 +/- 12.7 |
| the same with look-ahead 0.9 | +6.6 +/- 12.9 |
| plain labels, look-ahead 0.9 (the recipe) | +1.1 +/- 12.4 |
| plain labels, no look-ahead | -14.9 +/- 13.1 |

Either repair is worth about 16 to 22 over plain labels and the two do
not add up. Nothing to change today; at 156 nodes the compression is
larger, and it can now be corrected directly.

**Recipe sweep on 130M positions: the recipe stands.** Same data, 512
wide, one change each, round robin at 30,000 nodes, 3036 games each:

| Variant | Held-out loss | Elo in the pool |
|---|---|---|
| positions from ply 16 on (`--min-ply 16`) | 0.003403 (other set) | +24.9 +/- 8.7 |
| the recipe, seed 2 | | +20.3 +/- 8.9 |
| result weight 0.25 | (other target) | +10.0 +/- 8.9 |
| the recipe | 0.003390 | +9.7 +/- 9.0 |
| loss power 2.5 | 0.003498 | +4.7 +/- 8.8 |
| rate 2e-3 with 2% warm-up | 0.003423 | +4.4 +/- 8.8 |
| weight decay 0.3 | 0.003741 | -75.0 +/- 9.2 |

Two seeds of one recipe are 10 apart, so only weight decay 0.3 is a
result: far too much. Result weight 0.25 no longer loses to 0.1 as it did
on 18M to 32M positions, and does not win either.

**Ranking networks without games (`~/wip/netlab/netlab.py` on Nimue, not
yet in the repository).** A network's static evaluation against the
20,000-node reference above, game positions only, after the one output
scale that suits it best (units of 1e-4; the two seeds of the recipe are
0.02 apart):

| Known from matches | Instrument |
|---|---|
| 768 over 512, +18.6 | 30.57 against 31.53 |
| 312-node data over 625, +30 | 33.95 against 34.87 |
| night b over night a, +38 | 31.68 against 32.44 |
| 625 over side positions over plain 2500, +63 and +98 | 36.67, 38.07, 41.10 |
| weight decay 0.3, -85 | 36.82 against 32.57 |
| rate 2e-3 with warm-up, -5; ply 16, +5 to +15 | 32.93; 32.44 against 32.57 |
| r004 between night a and night b | 33.86, worse than both: wrong |
| result weight 0.25 level, loss power 2.5 -5 | 33.94 and 34.65: far too pessimistic |

About 20 to 45 Elo per unit. Right wherever the kind of target, the loss
and the generation of the data are the same; wrong across data
generations (the reference is the newest network's own search) and for a
changed target or loss. With side positions counted in, networks trained
on side positions look better than they play. So: a screen for recipe and
shape changes on one data set, with a match for whatever it picks.

**Rounding of the exported network (`--output-rounding fit`, now the
default).** The integer network differed from the trained one by 6 cp on
average at 768 wide (output weights are held near +/-127 for the fast
output layer, and the overflow bound lowers their scale as the layer
widens), worth 0.80% of held-out loss; 0.17% at 512. Squared activations
are never negative, so those rounding errors add up to an offset (-2.0 cp
at 768) and are not only noise. Choosing each output weight's rounding
direction and the bias by integer least squares per bucket, against the
float network on 2M training positions, brings the gap to -0.10% (mean
error 5.97 -> 2.59 cp, 99.9th percentile 20.6 -> 12.2). Engine and file
format unchanged. Fit against nearest export of the same checkpoint at
30,000 nodes, 2020 games each: -0.5 +/- 10.0 (768) and -0.7 +/- 10.2
(512): no loss; the expected +5 or so is below what the match resolves.

**A profile-guided build**, 768 network, over `bench`: 9.7% fewer
instructions, but 0.7% fewer cycles on an E-core and 2.6% fewer on a
P-core. Not adopted for now.

**The tuner (`scripts/spsa.py`) checked against known answers** before its
first real run: from the defaults with two placebo constants, the placebos
stayed at z 0.0 and -0.4; started from `rfp_margin` 140 it moved a third
of the way back in 4,400 games at 5,000 nodes (140 against 75 is only
-10.3 +/- 9.9 there, 3,000 games). `lmr_quiet_base`, `hist_mult`,
`qs_fut` and `hist_prune` rose in every run at 5,000 nodes: what shallow
searches want, not to be applied. The real run is on the node clock at
3+0.03 (`NodeTime=4000`), 33 constants including the three of time
management, 768 on everything, started 2026-12-15 12:00 UTC.

**Reviewing positions where our evaluation dropped (2026-12-14, Damián's
agent, 0.1.0).** `review` on the 60-game match of 0.1.0 against the
frozen hand evaluation (1+0.01) flagged 8 leads at 150k nodes per search
and 12 at 450k; five had the same alternative at both budgets, four of
them quiet moves. The selection is biased towards evaluation drops, so
these are neither labels nor proof of a quiet-move weakness. Kept for
diagnostics only, never for training:
`1k1rr3/1pp4p/2n5/pNPP1p2/8/P3q3/1PQ3P1/K2R1B2 w - - 2 27`, played d5c6
where both reviews preferred d5d6 (child scores from White's side at
450k: -645 against -132 cp).

**Measurements made before the project-only rule** (kept as history; since
2026-12-14 outside engines are allowed again for strength estimates only,
see the 0.2.1 entry): against Stockfish limited to a stated rating at 5+0.05, the
hand-written evaluation scored 90% against "2400", 57.5% against "2800" and
31.9% against "3100" (80 games each); the first network scored 48% against
"2900" and 24.5% against "3190" (100 games each, on a heavily loaded
machine). The matches in the first two tables above also used a downloaded
opening set; later tests use `MoruMori-1 openings`.
