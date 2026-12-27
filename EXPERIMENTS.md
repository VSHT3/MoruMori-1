# Experiments

Every idea MoruMori-1 has measured, adopted or not, so that nobody repeats
a failed experiment and a promising one can be picked up where it stopped.
A rejected feature is deleted from `main`; its record lives here, with the
commit that deleted it or the branch that keeps its code. `HISTORY.md` has
the full tables and the story by version.

## Read this first

State of 2026-12-25, after version 0.3.0. Margins are 95%. "Node clock" and the other terms are explained under "Adding an entry".
A figure marked † comes from the match and count logs of 2026-12-23; its record is not in this file yet.
**The first night's factorial** is that of 2026-12-24: the 168 switches of `rules/all` in the same games, each on with a chance of 3 in 8, 11,620 pairs from 32 chains, node clock 20+0.2, book v4, effects by least squares (`scripts/factorial.py`), +/- 2.4 for most. Speed is not taken off (at most 1.7%, about one Elo). A switch `f_z_...` takes an old rule out: a minus there speaks for the rule.

### How to use this file

- Do not read it from end to end. Search the index for your idea, also under the names other engines use: `grep -n -i "futility" EXPERIMENTS.md`.
- The first column of the index is the start of the record, letter for letter: `grep -nF "King buckets" EXPERIMENTS.md`. Read the records you found and no others.
- The index names up to five branches and switches of a record. Look there for code before you write your own.
- Verdicts: *superseded* means that a later record settled it, *measured* that it is a count or a diagnosis. Any verdict holds for the network, search, clock and number of games named in its record.
- Add your record in the form given under "Adding an entry", also when the idea lost. Do not move or rename the others.
- Then run `python3 scripts/experiments_index.py` and commit the index with it. With `--check` it changes nothing and fails if a record is missing.

### What has worked

Matches on a clock without a stopping rule, largest gain first. The last column says whether there is a match at 60+0.6.

| Change | Elo | Clock, games | Record | 60+0.6 |
|---|---|---|---|---|
| Game result weighs 0.1 in the training target, before 0.5; more data (0.2.0 over 0.1.0) | +200 +/- 34 | 5+0.05, 300 | Result weight | no |
| Learning rate 4e-3 with a cosine, more data, output size fixed (0.2.1 over 0.2.0) | +167 +/- 27 | 5+0.05, 300 | Learning rate and schedule | no |
| 512 wide, before 256, with 51M positions and more weight decay (0.2.2 over 0.2.1) | +73 +/- 24 | 5+0.05, 300 | 512 against 256 hidden at 51M positions | no |
| 768 wide with 377M positions, over 0.2.3 | +72.3 +/- 16.2 | 5+0.05, 600 | 768 against 512 hidden at 377M positions | no |
| A last training stage on the newest network's own games at 5,000 nodes a move (`ft027b`) | +50.0 +/- 14.9 | 60+0.6 node clock, 476 | A last stage on a new generation (v027) | yes |
| Four king buckets with a shared part, 1.84B positions, over 0.2.5 | +35.5 +/- 14.5 | 5+0.05, 600 | King buckets | no |
| All of 0.3.1, over 0.3.0 | +32.8 +/- 6.3 | 60+0.6 node clock, 2,040 | The finished 0.3.1 against 0.3.0 | yes |
| A labeller of our own as the only teacher (pilot `s-lab100`) | +32.1 +/- 8.3 | 10+0.1 node clock, 2,000 | Result teachers | yes: +33.7 +/- 18.5, stopped early |
| The new search with "Depth where it counts", over the old one with the same network | +31.0 +/- 6.5 | 60+0.6 node clock, 2,000 | The new search with that bundle | yes |
| First SPSA of all search constants (0.2.5 over 0.2.4) | +23 +/- 14 | 5+0.05, 600 | SPSA tune of all search constants | no |
| Eight king buckets, threat rows 192 wide, last stage on two generations (0.2.9 over 0.2.8) | +22.4 +/- 6.8 | 60+0.6 node clock, 2,000 | 0.2.9's network | yes |
| A labeller that saw 2.06B positions, and dead products revived (`rv768-q` over 0.2.9) | +17.9 +/- 5.3 | 10+0.1 node clock, 4,000 | A labeller on all 5,000-node data | **not yet** |
| 1,024 wide with pawn pairs as inputs, trained on more data (`pp1024g8s` over 0.3.0's network) | +16.5 +/- 5.0 | 10+0.1 node clock, 4,000 | 1,024 wide with pawn pairs, on all our clean games | yes: +15.7 +/- 6.7 |
| Threat rows that reach 192 of the 768 numbers | +12.7 +/- 7.1 | 60+0.6 node clock, 2,000 | Narrow threat rows | yes |
| Rows dealt out at random, newer games, smaller head rate (`pp1024g8ds` over `pp1024g8s`) | +11.9 +/- 6.0 | 60+0.6 node clock, 2,048 | Rows dealt out at random, newer games, and the inputs at half the rate | yes |
| 1,024 wide with every unit alive (`n1024` over `rv768-q`) | +9.6 +/- 6.3 | 60+0.6 node clock, 2,000 | 1,024 wide with every unit alive | yes |

Also adopted, but on matches that stopped at their bound, so these figures lean high: threat inputs +26.3 +/- 15.8 and eight king buckets alone +11.8 +/- 9.1 (60+0.6), the evaluation stored in the hash table at once +9.35 +/- 6.52 and threat-aware ordering of quiets +7.6 +/- 5.2 (10+0.1). For 0.3.1: the quiet move that nothing answers (`f_upset`) +7.2 +/- 5.5 (10+0.1), and the clock rule `time/share-and-range` +5.4 +/- 4.8 (10+0.1) and +7.3 +/- 4.9 (40 moves in 12 s); the 36 rules a factorial chose +15.2 +/- 7.9, and with the 25 weights of the fourth tune +17.1 +/- 7.7 (60+0.6).

### What is closed

| Subject | Why | What would reopen it |
|---|---|---|
| Reverse futility whose margin hardly grows with depth | `f_rfp_fit` -116.0 +/- 14.6 (25,000 nodes); `exp/v4-own-A` -76.5 +/- 5.5 (10+0.1, 4,000 games). A margin on the hash score was withdrawn before games † | A form with no more mistakes per visited node than today's rule at every depth the games reach. Such a count now exists; it fits this loss, but was made after it and has not been tried on a rule that won |
| Rules for late moves fitted to sampled decisions | `f_lmr_table` -24.9 +/- 13.1 (10+0.1), quiet gate -0.9 +/- 3.8 (3+0.03), `f_look` -3.2 +/- 5.8 (10+0.1), one depth for every second look -9.2 +/- 6.1 (10+0.1, stopped early), a small network that prices every late move -15.8 +/- 18.2 (100,000 nodes, stopped early) | Labels that measure the effect on the root, or constants tuned by games on a clock |
| Single repairs of quiescence | Losing captures in check -8.1 +/- 8.1, move count -3.4 +/- 5.9, an exchange limit of -50 instead of 0 +0.3 +/- 5.5, a quiet hash move first -2.4 +/- 4.9 (10+0.1) and -0.04 +/- 2.4 (first night's factorial), one quiet evasion instead of two +1.09 +/- 2.4 there | A group of changes, judged inside a whole search. One repair is left: `f_qs_recapture`, see "Worth finishing, with prices" |
| More or slower tables for the order of quiet moves | Counted: the best weights save 0.08 +/- 0.05 of 1.79 bad moves tried before the first good one | A new use. For reductions and pruning, separate weights per table save nothing either ("What the histories are taught"); only the size and the slope in depth looked wrong there |
| Foretelling the evaluation after a quiet move, or dropping late quiets by it | With the true evaluation, free of charge, four uses together -34.2 +/- 8.8 at 400,000 nodes a move; a trained forecast finds a quarter of what it adds; dropping by an evaluation that is known already takes 0.83 of the nodes and as many instructions ("A forecast of the evaluation after every quiet move") | A clear win of the looks added alone, nothing dropped ("free-asks", not yet played) |
| Two plies for ProbCut's confirming search; a larger lesson after a second look; a least depth for the hash move on the principal variation | Counted anew †. The first is wrong in 0.058 +/- 0.011% of cases at depth 10 to 13, today's rule in 0.007 +/- 0.003%; the other two show no effect; 0.3.0 without its lesson after a second look read -4.0 +/- 6.8 | For the first, a form that is no worse than today's at those depths (`own/three-rules-on`) |
| One more SPSA of the same constants | Third tune +0.6 +/- 5.0 (10+0.1) and -0.7 +/- 6.7 (60+0.6); the new search's two together +7.0 +/- 5.0 (10+0.1) and +3.1 +/- 6.3 (60+0.6) | A search or network that has changed since. It has: see "Worth finishing, with prices" |
| Two whole networks, every answer the mean of both (`exp/second-opinion`) | +13.4 +/- 6.4 at 60+0.6 with equal nodes, at 0.687 of the speed, which costs 35 there and 10 to 11 at 180+1.8, where the gain has faded to about as much | Both together: a much cheaper form (the cut to the tree, tried since, is not enough) and a pair worth clearly more than +13 |
| A network cut to the products its tree needs (`exp/cut-to-tree`) | -5.8 +/- 4.7 at 10+0.1 with equal nodes and 768 of 1,024 products, for +5% of speed on x86 and +9% on ARM; one cut for all trees -52.5 +/- 17.6 with its speed credited | A cut that loses under 2 at equal nodes, or a pair of networks worth clearly more than +13 |
| A second network asked only where the first lies near the window (`exp/second-reader`) | -13.7 +/- 6.8 at 10+0.1 with its price, 0.872 of the speed; near the window alone it won nothing at equal nodes either (-12.5 +/- 12.1 at 20,000) | Nothing |
| The luck of one training taken out of one network: copies averaged on the way, the best products of two, two halves to the end | -0.5% error where -1.8% was hoped for; choosing wins nothing of the stranger's; halves of 512 err 2.7 +/- 1.1% more between moves | Halves joined half way are open: 1.07% less error, level in the first games |
| A second, heavy network at a few deep nodes | -298 +/- 12 with its correction handed down, +0.7 +/- 7.1 without; a search of ours stood in for the network | A stand-in without the tactics of a search score |
| Tuning only the last layers of `rv768-q` | Five attempts: +0.6, -1.0, +4.6, +1.7 (each +/- 5.0 or 5.1) and, tuned by games, -4.2 +/- 4.9 | A network whose last layers nobody has tuned. `pp1024g8s` is one: one try (+1.5, -1 to +4, shrunken), then closed |
| Our own search score as the only target | `o768` -30.0 +/- 5.3 | Its four changes played one by one; the missing game results are the first suspect |
| The mean of several of our networks as the target, at full shape | -5.9 +/- 5.1 as a stage, -12.1 +/- 5.2 from scratch, both against `rv768-q` | A way to keep the +8.8 +/- 5.2 of the small form (`hl-m6`) |
| Another weight decay than 0.1 | 0.01: -59.5 +/- 11.9, small, stopped early. 0.3: +5.5 +/- 5.3 small, -9.2 +/- 11.4 at a larger size, stopped early | Another decay for one group of rows only |
| Wider or other layers after the products | First layer 32 wide -4.7 +/- 9.7 (10+0.1, stopped early); 14 shapes trained on frozen products are all within about 1% of today's error | Products that carry more: more width in use, new inputs, or far more data |
| 1,536 wide; 16 king buckets | -23.4 +/- 11.1 and -20.2 +/- 11.3 (stopped early); -9.4 +/- 12.8 (stopped early) and -14.5 +/- 13.1 | Units that stay alive at that width, a faster build, or far more data |
| Captures kept in training | +8.2 +/- 5.2 with them, +17.9 +/- 5.3 without, both over 0.2.9 | Separate outputs for such positions (`experiment/tactical-heads` with `--keep-noisy`), never tried together; expected -2 (-5.5 to +1.5), shrunken |
| Old data scored anew; more positions at 1,250 nodes | +1.0 +/- 7.8 (`rs026h`, 2,000 games); 3.3 times the data +1.8 +/- 3.6. Counted again on 25 December with an engine about 100 Elo stronger: the scores are better, but only 6% of the change is something a net can learn ("The age of our labels") | Scoring that costs clearly less than new games, and a sign that a net can learn more of it |
| A second stage on games of the same kind; a stage on few deep labels | -8.0 +/- 12.0 (stopped early); -25.1 +/- 7.9 at best | Another kind of data; deep labels inside a broad stage |
| Other plans for the clock: `t / 18`, `time/increment`, `tm_mtg` 65, `time/period`, `tm_drop`, `exp/steep-share`, `exp/stop-rule` | Counted on the new clock rule, the plan is within 1% of the best ("How much time at which point of a game"), about 1 Elo. `t / 18` +2.6 +/- 6.6 (60+0.6); `time/increment` +11.4 +/- 4.8, then +0.7 +/- 4.2 with today's soft share. All on the node clock, but for `tm_mtg` 65 (+1.1 +/- 4.8) and `tm_drop` (200 games) | The real clock: `f_k_late` (the later hard stop, -1.7 +/- 3.7 where it could not show), `f_k_worth` and the rest of `f_k_*`, see "Worth finishing, with prices" |
| Asked by the first night's factorial: `exp/v4-own-C`, `exp/path-mean`, `test/four-*`, `exp/hist-teach`, `exp/main-line` | Twelve switches between -3.6 and +0.5 Elo; the numbers are in their records | Nothing. `f_m_young` (+1.9 +/- 3.4) stays in the factorial, the weights in the next SPSA |
| The size of the correction taken out as doubt (`test/no-doubt`) | -5.2 +/- 4.9 (10+0.1); first night: margins without it -8.0 +/- 2.4, reductions -1.7 +/- 2.4 | Nothing: the margins earn their place |
| `f_cont_corr`, `f_piece_corr`, `f_pawn_hist`, `f_low_ply`, `f_threat_hist`, `f_halfmove`, `f_fh_damp`, `f_hist_age`, `f_hindsight`, `search/tt-cut-hist`, `test/key50`, `test/lmr-smooth` | The new search has them in a form of its own, most with tuned weights | A weight that a tune takes to zero |
| `search/se-depth`, `search/cont-plies` | +0.81 +/- 2.21 and +0.64 +/- 2.38 in more than 10,000 games each: +3 at most | Nothing |
| `f_post_lmr`, `f_qs_see`, `lmp_mul` 130, `f_rfp_ttq`, `f_refute_*`, `f_lmr_ttval`, `search/small-changes`, the quiet gate | Gains at 1+0.01 or at few nodes that faded with every longer clock | A match at 10+0.1, not a screen |
| The window at the root: `test/asp-raise`, `test/asp-stable`, `exp/root-window` | -0.8 +/- 3.9 (60+0.6), +0.1 +/- 5.0 and, with the price of speed on v4, -0.3 +/- 4.9 (10+0.1) | Nothing |
| `f_tm_fall`, the first bonus for an unanswered move, `f_smp_vote` with its old weights, the second lesson after a second look, the worst quiets after losing captures, `test/look` | Not our own form: closed whatever they measure | A rule derived from our own counts, as `f_upset` was |
| `exp/two-heads`, `exp/near-miss` | -72 (about +/- 19) and -27.9 [-53.6, -2.4] (400,000 nodes): large losses | Nothing |
| A second result in the hash table, skipped evaluations, a small network beside the large one | `exp/long-think-beside` -4.3 +/- 7.2, though deeper; `exp/skip-eval` -8.2 +/- 7.5, with the price of speed on v4 -3.0 +/- 7.6; small network reckoned at -7 (-14 to -1) | For the small network the one gate named in its record |
| `exp/square-holders`, additive tactical heads, threat rows 384 wide, `exp/correction-net` | What they gain at equal nodes is less than their speed costs | A much cheaper form |
| 32-byte hash clusters (`tt/cluster`) | -2.7 +/- 5.5; even a crowded table loses at most 3.5% of the nodes to entries pushed out | A store of our own that costs no speed: the first form lost -6.7 +/- 5.7, the second reads -2.5 +/- 5.9 (Hash 8, 10+0.1) |
| Warm-up over 2% of the steps, `--min-ply 16`, loss power, `explore 20` | Level, or no more than two seeds differ | Nothing. A climb of the rate over the first tenth or fifth is open: "Five gentler beginnings of a training" |
| Endgame tables of our own | Under +1 Elo, counted | Games won by endings, see the record |
| `tune/v3-step`, `tune/v3-half`, `test/sing-first`, `test/sing-clean`, `test/sing-long`, `test/sib-gap`, `search/cuckoo`, `search/cuckoo-qs`, `f_capt_fut`, `f_rfp_ttpv`, `f_qs_exact`, `f_nmp_cut` | Their search or their constants are gone, and none was shown above zero on a clock | The same question to the new search |

### What we learned about measuring

- **Gains at few nodes fade.** `search/v2a`: +42.6 +/- 19.5 at 20,000 nodes, +28.7 +/- 19.4 at 100,000, -0.1 +/- 4.9 on the node clock 10+0.1. Judge a search change on the clock or at 400,000 nodes or more.
- **A rate from `bench` is up to 6% off.** Bench walks another mix of nodes than a game, so nets and searches of equal speed were charged differently, worth 1 to 6 Elo. Since 2026-12-24 rates come from whole games; read older results within 5 Elo of zero with the record "Rates from whole games, and the verdicts they move", and its Elo with "The price of speed on book v4", which came after it. Time rules: real clock only.
- **Offline measures do not choose networks.** Three of them promised +15 to +34 for `o768`; it lost 30.0 +/- 5.3. They find broken networks and large gaps.
- **A judge must rate more nodes as better.** Check it before the first reading: the same build with 200,000, 400,000 and several million nodes has to come out in that order. The mean score of six older builds at 400,000 nodes rated main with 1,000,000 nodes worse than main with 400,000 (distance 2.38 against 2.16 points, 5,000,000 nodes 2.88): it measured likeness to a search of 400,000 nodes. A match of 692 games was played on its word (`exp/two-heads`, -72).
- **An exam of scores is a gate, no judge.** The error of our searches against deeper ones follows large differences (correlation 0.90 over twelve matches) and says nothing about rules worth 1 to 4 Elo: 0.09 +/- 0.15 against the games over 168 of them, in a forecast sealed before the games were read. It agreed with itself at 0.86, so agreeing with itself proves nothing.
- **One board proves nothing alone.** The same win by zugzwang was read wrongly three times: from empty tables, with candidates beside each other only, and with one set of constants. Warm tables, several sets of constants and the last release beside it ("One board is no test").
- **A build folder for each source.** With old file dates cargo hands out the program of the other source and says nothing; exact speed-ups have the same bench, so nothing tells ("Two sources, one build folder").
- **Two trainings with one seed are one throw of the dice.** Plain trainings with other seeds stood up to 0.6% of the error and 5 Elo on the ruler from one control ("Five gentler beginnings of a training").
- **A look must not be judged by its own answer.** Late looks that end 75 or more below alpha were called good once in 4,000 cases because the look itself had failed, mostly after one node. A deeper search of each such move found 0.9 to 2.6% of them right up to 150 below. Dropping them, and three other free uses of the same true evaluation, was forecast at +22 and played -34.2 +/- 8.8 ("A forecast of the evaluation after every quiet move"). Ask a deeper search, and count wherever the rule acts: also on the principal variation and in the test of the hash move.
- **One part alone may lose what the whole gains.** Another engine's singular search in ours: -14.3 [-25.7, -3.0] alone, +11.2 +/- 5.6 beside four other parts (400,000 nodes). Judge groups.
- **Count mistakes by node depth, up to the depths of real games.** `exp/v4-own-A` looked cheap on average, but per node visited it was wrong about 24 times as often as today's rule at depth 8 to 10 and 27 times at 11 to 13 (wide ranges, see its record), and nobody had counted that before the match. It lost 76.5 +/- 5.5.
- **Early-stopped matches lean towards their verdict.** In simulation a true -5 reads -6.2. `ft027b` read +60.3 +/- 21.9 when stopped and +50.0 +/- 14.9 without a stopping rule. A match read at 464 games said +18.7 [+3.9, +33.7] † and ended at +6.1 [-4.8, +17.0].
- **Small training runs learn the luck of their games by heart** (198M rows, 6 passes: 612 units of it; the full size: 27). What wins there may only keep luck out. Test recipes on 1.2B different rows with few passes, and never give a last stage less than about a billion rows (record "Nets that know the luck of their games by heart").
- **Two seeds of one recipe** differed by 0.7 +/- 8.1 at 10+0.1 (`x-lab100`, 2,000 games) and by about 10 at 30,000 nodes, where each had a margin of about 9. For a full-size run nobody has measured it.
- **With several threads, depth is not strength.** Threads that agree on one search at the root reached the same depth with 1.48 times fewer nodes and lost 12.3 +/- 8.5 (`exp/team`, 4 threads, 10+0.1, stopped early).
- **Summed effects of a screen are no forecast.** 34 changes summed to about +150; with the quiet gate they made +13.6 +/- 12.4, the gate alone +16.3 +/- 11.9.
- **10+0.1 decides, 60+0.6 confirms.** The mean of two networks' weights won 9.4 +/- 4.9 at the first and nothing at the second (-0.9 +/- 6.6; +1.7 +/- 6.7 with the price of speed on v4). Over nine other changes gaps in nElo are as large at the long clock (ratio 0.92 [0.78, 1.09]) at six times the cost. Speed is worth less there: on our book v4 half speed costs 114.8 +/- 11.3 at 10+0.1 and about 65 +/- 11 at 60+0.6 (on v3 68.0, 47.2, and 20.3 at 180+1.8).
- **Against other engines about half of a gain shows:** 0.2.9 made +22.4 +/- 6.8 over 0.2.8 and +13 +/- 10 against the top five (margin by opening).
- **Records that disagreed, and which to believe.** A falling score: `f_tm_fall` won two matches (+6.6 +/- 5.1, +6.2 +/- 4.8), both on the node clock, which misjudges time rules; on logged searches it is worth -1.3 to -5.0% time. Believe the counts. A later hard stop: -1.7 +/- 3.7 in games, +3.3% to +4.3% time on paper; 885 of the 1,000 pairs were alike, so the match could not show it. Open, on the real clock. The size of the correction as doubt: it lost 24.9 +/- 15.9 in the old search (`f_corr_unc`), taking it out of the new one -5.2 +/- 4.9, and its margins alone -8.0 +/- 2.4 in the first night. In the new search it stays. The killer move: without it -8.5 +/- 5.9 in the old search, +3.2 +/- 2.7 in the new one, which is the one we play. "Fixed-node gains on the clock" says networks keep two thirds of a gain; `o768` stood at +8.4 +/- 7.6 at 3,000 nodes † and lost on the clock.

### Worth finishing, with prices

Every record was read again on 2026-12-25; these ten are left, best value for its price first. The Elo figures are **shrunken**: the mean of what such ideas usually bring and of all their measurements, each weighted by its certainty, with a 95% range, at 10+0.1 on book v4. Results at few nodes, in the small training form or on paper count for 15 to 50%. They do not add up: expect half of the sum, and less at 60+0.6. Rows 5, 6, 8 and 10 are too small for matches of their own (`0 10` rejects a true +2.5 two times in three): pool them in factorials.

| | What | Shrunken Elo | Price | What decides | Code |
|---|---|---|---|---|---|
| 1 | **The mean of sibling last stages** ("The weights of sibling last stages averaged"; +7.3 +/- 5.3 and, at 60+0.6, +1.7 +/- 6.7 once the speed is charged rightly) | +4 (+1 to +7.5) | 2.2 hours of the card for two more stages, 4,000 games, 2,000 at 60+0.6 | `0 10`, since `0 20` rejects a true +5 every second time. Below +2 closed; 60+0.6 must not end below zero | none in the engine |
| 2 | **One more SPSA**, once the second night's set is in: each tune after a change of search or network won, the one without did not | +4.5 (+1.5 to +7.5) | 30,000 to 60,000 tuning games, then as row 1 | New constants against old, `0 10`, then 60+0.6 | `scripts/spsa.py`; neutral weights in `tune/fifth`, `exp/hist-weights` |
| 3 | **Rows of the new engine mixed into one pass**, never a stage on them alone | +3 (-1 to +7) | Two small nets, 2 x 4,000 games; then 1.2 to 2 billion new rows, the real price | `h7new` and `h7news2` against their control, `0 20` | trainer in `main` |
| 4 | **Half the peak rate, 0.8 of it behind the inputs** (`res-h8`, `hl-rate2`) | +3 (-1.5 to +7) | Two nets on 1.2 billion rows, at most three passes; 4,000 games | Same rows and seed, `0 20`; a second seed before a full run rests on it | `--lr 2e-3 --lr-head 0.8`, the second not in `main` |
| 5 | **Recaptures never dropped for futility in quiescence** (`f_qs_recapture`, +4.4 +/- 2.4 in the first night). **Done: in 0.3.1** | +2.5 (+0.5 to +4.5) | None of its own | Both nights pooled: in if the lower end stays above zero. It did over both stages of the factorial: +4.03 +/- 2.0 | plain code since 0.3.1 |
| 6 | **Moves left out only while the evaluation holds what it promises** (`f_promise`). **Done: in 0.3.2,** for its speed | +2 (-0.5 to +4). It then read -0.13 +/- 1.7 over both nights | None in the second night; alone up to 8,000 games | The night pooled with its match, else `0 10` to the end | `search/v5b`, `rules/promise` |
| 7 | **A later hard stop, less time in decided games** (`f_k_late`, `f_k_worth` and nine more). **Played** at 10+0.1, 7,179 pairs | +1.5 (-1 to +4.5). They read: `f_k_late` +1.3 +/- 3.0, `f_k_worth` -5.3 +/- 3.0 | 12,000 games for +/- 3.4 a switch | A factorial on the **real clock** only, then the winners as one build | `rules/clock-gui`, `rules/clock` |
| 8 | **The killer move out** (`f_killer` 0; +3.2 +/- 2.7 in the first night). **Done: in 0.3.1** with the set | +1.5 (-0.5 to +4) | None in a night; alone about 3,000 games | A simplification, `-10 0`. Not played alone: +1.40 +/- 2.1 over both stages | plain code since 0.3.1 |
| 9 | **Data searches that end when settled** (`adaptive`) | +2 (-3 to +7.5) | No games at first; then two nets and 4,000 | Error of the labels at equal mean nodes. Not clearly better: closed | in `main`, off |
| 10 | `f_told`, `f_locked`, `f_men`: counted faults. **`f_men` done: in 0.3.2,** +2.1 +/- 2.0 over both nights; `f_locked` -0.8 +/- 2.0, `f_told` -2.2 +/- 2.0 | +0.5 (-3 to +4), +0.5 (-2 to +3.5), 0 (-2 to +2) | None of their own | The second night; no match for one below +2 | `rules/night-two` |

Next after the ten: a result weight above 0.1 in a large run, +0.5 (-3.5 to +5), and one try at the last layers of `pp1024g8s`, +1.5 (-1 to +4).

Decided after this list was written ("The factorial of 170 rules"): 0.3.1 has 36 of the rules, rows 5 and 8 among them, and the 25 weights of the fourth tune. The figures of the first night below stand as they were measured.

## Index

One line for each `###` heading and each table row without a heading, in the order of the file. Written by `scripts/experiments_index.py`; do not edit it by hand. The 98 switches of the factorial screen are not listed, search for them by name.

<!-- index: scripts/experiments_index.py -->
**Search**

| Record | Other names | Verdict |
|---|---|---|
| Second SPSA tune, for 0.2.6's network (42 constants, 60,000 games) |  | adopted |
| Third SPSA tune, for 0.2.9's network, 20 chains on the free lane (42 constants, 32,348 games at 10+0.1) |  | rejected |
| Three finished tunes, one more step along their measured slopes (101 constants, `tune/v3-step`), and 0.45 of | `tune/v3-half` | rejected |
| Ten weights that grow with the iterations or the depth, and four for the depth of the first move at an | `tune/fifth` | open |
| A draw worth less than zero to our side, and pieces kept on the board (`AvoidDraws`, `KeepPieces`, | `play/draw-will` | inconclusive |
| `f_capt_fut` |  | superseded |
| `f_pawn_hist` |  | superseded |
| `f_rfp_ttpv` |  | rejected |
| `f_qs_exact` |  | rejected |
| `f_halfmove` |  | superseded |
| `f_piece_corr` |  | superseded |
| `f_fh_damp` |  | superseded |
| `f_nmp_cut` |  | rejected |
| Static eval into the hash table at once |  | adopted |
| One factor per piece-count group on the evaluation of `pp1024g8s` |  | rejected |
| Quiet checks in the first two plies of quiescence, from counts (`f_qs_checks`) |  | rejected |
| Quiescence without its futility, its move count and its second exchange test (`f_qs_plain`) |  | rejected |
| One quiet evasion in quiescence instead of two (`f_qs_evasion`) |  | rejected |
| `main` with G4 and G5 together against 0.2.6 |  | adopted |
| `f_rfp_fit`: reverse-futility margins fitted to sampled searches |  | rejected |
| `f_lmr_fit`: reductions shifted by fact, fitted the same way |  | rejected |
| Quiescence futility counts 60% of the victim (`test/capture-aware-a`), both sides with `rv768-n` |  | open |
| Which margins are wrong once the network sees captures (probe with `rv768-n`) |  | measured |
| Corrections that also learn when a capture was best (`test/capture-aware`), probe with `rv768-n` |  | open |
| Pruning, singular extensions and depth limits of the old search crossed in one table: margins halved, |  | rejected |
| A new search written as a whole, first author (`search/v2a` `7bb804a`) |  | rejected |
| A new search written as a whole, second author (`search/v2b` `96f4552`) |  | superseded |
| The same search, second structure (`search/v2b-next` `85449bd`): reverse futility repaired, no margin with a |  | adopted |
| A search with one budget and one sum, sixteen groups (`search/v5a`) | `search/v5b` | rejected |
| Two independent searches of half the nodes, the higher score decides a disagreement (`exp/two-heads`) |  | rejected |
| Moves left out, called back by one sum of known facts (`search/called-back`, on `search/v5b`) |  | rejected |
| In the old search: the singular question before the null move, multi-cut on the measured score | `test/sing-first` | rejected |
| What the new search carries from move to move (`tune/v2b-base` `61261ce`), one thing emptied before every |  | measured |
| Depth where it counts | `test/depth-counts-on`, `tune/v3-base` | adopted |
| The new search with that bundle | `tune/v3-base` | adopted |
| A first form of it: only more depth for late moves on or once on the principal variation, and first moves | `exp/pv-bundle` | rejected |
| Less depth taken off late moves everywhere, to the median of fifteen engines, and three signals nobody else | `test/plain-evidence-1` | rejected |
| As many plies given back, but the evaluation after the move and the child's bound still say to which moves | `test/plain-evidence-2`, `tune/v3-base` | rejected |
| The new search (`tune/v3-A`) against the strongest other search with our network |  | measured |
| Eighteen structural switches of the new search in one two-level design |  | rejected |
| Tracing single wrong moves of two good searches |  | measured |
| Four rules of the new search that looked unsound, repaired together (`test/v2b-sound`): capture futility | `test/four-cfut_floor`, `test/four-see_floor`, `test/four-fut_attack`, `f_x_cfut_floor`, `f_x_see_floor` | rejected |
| `search/v2a` without depth limits on pruning (`test/v2a-uncapped`), four changes at once |  | rejected |
| Seven rules of the search that stood too close to other engines, deleted together (`fix/own-rules` |  | adopted |
| Moves left out by the hope of the node instead of the look of the move (`test/look` `858b5dd`), all rules for |  | rejected |
| Losing captures before the worst quiets, asked anew (3.4M drawn lots) |  | rejected |
| A node that can repeat is worth at least the draw, and leaves no false bound in the hash table | `fix/reading-2`, `test/drawfloor2` | adopted |
| `f_upset`: a quiet move that nothing answers, where an answer was expected, earns by its place in the list | `exp/unanswered` | adopted |
| ... with 1,080 more at depth 1 and 2 | `f_upset` | rejected |
| `f_hands`: several threads play the move most of them stand by |  | rejected |
| The size of the correction no longer read as doubt: `eff_doubt`, `fut_doubt`, `se_doubt`, `rfp_doubt` at 0 | `test/no-doubt`, `f_z_doubt_margin`, `f_z_doubt_depth` | rejected |
| The count of cutoffs starts anew at the root (`2de839d`) |  | adopted |
| The static evaluation corrected by how the node was reached: place and kind of the last four moves, their |  | rejected |
| The evaluation of a node leans towards what the network said one and two plies earlier on the path | `exp/path-mean`, `f_x_path` | rejected |
| A lead fades faster where nothing happens, by the counter of quiet moves and the men (`f_t5_quiet_fade`, | `rules/night-five` | open |
| A seventh correction table asked only by which pieces are left, kept from move to move (offline, |  | rejected |
| A constant for the side on move, added where a node holds its evaluation against the window (`on_move`, | `rules/on-move` | open |
| What moves with the length of a search, 1 to 60 million nodes, with the mistakes of nine rules (18 positions, |  | measured |
| Moves are left out only while the evaluation holds what it promises (`search/v5b`) | `rules/promise`, `exp/leaf-exam`, `f_promise` | adopted |
| Care for the opponent's resources (`care_*`, `exp/leaf-exam`) |  | rejected |
| A second result for each position in the hash table (`exp/long-think-beside`) | `exp/long-think-count` | rejected |
| Kept results against new searches of the same node | `exp/long-think-count` | measured |
| What moves with the length of a search, and whether it hurts (2026-12-25) | `exp/long-drift-count`, `exp/fresh-tables`, `f_fresh` | measured |
| Our search without one of its parts, at 20,000, 100,000 and 500,000 nodes a move (2026-12-26) |  | measured |
| Thirteen changes for long searches, played at three sizes: none wins (`rules/deep-search`, 2026-12-26) | `tune/deep-late`, `f_d5_stride`, `f_d5_capture_level`, `f_d5_bar`, `f_d5_contested` | rejected |
| Constants that were set to keep something, and whether they still do (2026-12-25) |  | measured |
| A null-move cut checked only where a squeeze is possible (`rules/null-own`) | `rules/null-own-terms`, `rules/null-own-w`, `f_null_check` | open |
| A null-move cut that confirmed itself (`fix/pass-confirms-itself`) | `rules/null-own`, `speed/four`, `fix/hash-honest`, `rules/null-own-032` | adopted |
| The first candidate for 0.3.1 as a whole (2026-12-23) |  | inconclusive |
| The finished 0.3.1 against 0.3.0 (2026-12-25) |  | adopted |
| 0.3.2 before its last mend: against 0.3.1, against 0.2.9 and with four threads (2026-12-26) | `speed/four` | adopted |
| 0.3.2 with both networks: against 0.3.1 and against 16 other engines (2026-12-26) |  | adopted |
| Reverse futility that asks less lead of a move its parent spared (`exp/v4-own-A`) | `exp/v4-own-AB`, `exp/v4-own-AB2`, `exp/v4-own-A2` | rejected |
| A quiet hash move tried first in quiescence (`exp/v4-own-C`) | `rules/all`, `f_x_qs_hash` | rejected |
| 0.3.0 without its rule for the worst quiet moves (`test/drop-worst`) |  | measured |
| 0.3.0 without its second lesson after a second look (`test/drop-second`) |  | measured |
| 0.3.0 without the depth rule of its ProbCut (`test/drop-probcut`) |  | measured |
| How good our move ordering is, and what each history adds |  | rejected |
| What the histories are taught, and one reading for three uses | `exp/hist-teach`, `tune/v3-C-d`, `exp/hist-weights`, `rules/all`, `f_x_surprise` | rejected |
| The lines that decide: how deep the principal variation is, and where it breaks | `exp/main-line`, `tune/v3-C-d`, `exp/main-line-on`, `rules/all`, `rules/mainline` | rejected |
| What the last move left behind (`f_h_origin`, `f_h_answer`) | `rules/origin`, `rules/answer` | rejected |
| Moves left out by the hope of the node, not by the look of the move | `tune/v3-AB-wide`, `exp/worth-looking`, `test/look`, `exp/node-hope`, `f_look` | rejected |
| Three questions behind deleted rules, asked anew (2026-12-23) | `exp/unanswered`, `exp/hands` | adopted |
| How deep the second look should be (2026-12-23) | `exp/plain-second` | rejected |
| `improving` also when the static evaluation reaches beta | `test/improving-beta` | rejected |
| After a fail low at the root, look only below the bound that failed (`exp/root-window`) |  | rejected |
| Two changes to the window at the root (2026-12-21, the search of 0.2.9) | `test/asp-raise`, `test/asp-stable` | rejected |
| A singular search that leaves its node undisturbed (`test/sing-clean`) | `test/sing-first`, `f_r2_singular_hash`, `f_r2_test_cutoffs` | rejected |
| ProbCut from depth 3 with a smaller margin (`test/probcut-main`) | `test/sing-first`, `test/drop-probcut` | inconclusive |
| SPSA tune of all search constants (`scripts/spsa.py`) | `search/tunables`, `tune/s029` | adopted |
| The fourth tune: 25 weights for facts the search did not ask for | `tune/v4-E` | adopted |
| One more step along the slopes of three tunes | `tune/v3-C-d`, `tune/v3-step`, `tune/v3-half` | rejected |
| Ten weights for long searches, four for the first move | `tune/fifth` | open |
| The fifth tune: 54 numbers after the 36 rules (`tune/five-final`, 2026-12-25) | `--exclude` | adopted |
| `f_eval_hist` and `f_cutoff_cnt` as a pair |  | adopted |
| `f_eval_hist`: quiet history from the evaluation swing |  | adopted |
| `f_cutoff_cnt`: more reduction below a node full of cutoffs |  | adopted |
| `f_cont_corr`: continuation correction history | `experiment/cont-corr` | rejected |
| `f_prior_hist`: bonus for the opponent's last move after a fail low |  | rejected |
| `f_tt_strict`: stricter depth for hash cutoffs |  | rejected |
| `f_mat_scale`: evaluation shrinks with less material |  | rejected |
| `f_corr_unc`: correction size as an uncertainty signal | `rules/all`, `test/no-doubt` | rejected |
| `f_lmr_table`: learned late-move reductions | `experiment/inventor` | rejected |
| Quiet-move policy from the accumulator (offline only) | `experiment/inventor` | rejected |
| A forecast of the evaluation after every quiet move (`exp/glance`, `exp/free-forecast`, `exp/known-forecast`, 2026-12-25) | `exp/free-forecast-on`, `f_g3_asked_drop`, `f_g3_known_drop`, `f_g3_free_drop`, `f_g3_free_keep` | rejected |
| The refit of the quiet tables read again: a look is missing, not a weight (`rules/three-refit`, 2026-12-25) | `f_g3_quiet_null`, `f_g3_quiet_two`, `f_g3_order_signs` | open |
| Switches with nothing visible in 2,000 games | `f_capt_fut`, `f_pawn_hist`, `f_rfp_ttpv`, `f_qs_exact`, `f_halfmove` | superseded |
| `f_hindsight`: depth adjusted after the fact | `rules/all` | superseded |
| `f_post_lmr`: continuation history from the re-search after a reduction | `try/post-lmr` | rejected |
| Hard time stop at 6 per-move budgets instead of 4 | `try/tm-hard6`, `f_k_late` | rejected |
| `f_threat_hist`: history split by attacked squares | `search/small-changes`, `test/threat-hist` | superseded |
| What quiescence gets wrong, rule by rule (2026-12-23) | `rules/all`, `exp/quiet-end`, `f_rqs_evade`, `f_qs_recapture` | rejected |
| `f_qs_see`: one exchange evaluation per capture in quiescence | `test/qs-see` | rejected |
| Four threads against one (a measurement for CCRL's 4-CPU lists) |  | measured |
| `f_smp_vote`: threads vote on the move played | `exp/smp` | rejected |
| What several threads are worth, and what is lost |  | measured |
| What several threads cost in nodes a second |  | measured |
| All threads on one search at the root (`exp/team`) | `exp/threads` | rejected |
| Common move histories and a stricter hash table for several threads (`exp/threads`) | `exp/threads-hash` | open |
| `rfp_margin` 90 instead of 75 (0.1.0 network) |  | inconclusive |
| `lmr_quiet_div` 270 (0.1.0 network) |  | inconclusive |
| Static evaluation into the hash table at once (audit G2) | `search/tt-eval` | adopted |
| History updates from hash cutoffs (audit G3) | `search/tt-cut-hist`, `rules/all`, `f_z_hash_lesson` | rejected |
| Quiescence in check keeps its losing captures (audit G14, step 1) | `search/qs-check` | rejected |
| Quiescence move-count pruning (audit G14, step 2) | `search/qs-prune` | rejected |
| Quiescence exchange threshold -50 (audit G14, step 3) | `search/qs-see` | rejected |
| Margins and reductions fitted to sampled searches (decision probes) | `experiment/factorial`, `f_rfp_fit`, `f_lmr_fit`, `f_quiet_gate` | rejected |
| Factorial screen: 98 switches and 73 constants in the same games | `experiment/factorial`, `f_corr_raw`, `f_threat_corr`, `f_optimism`, `f_hist_exact` | measured |
| One fitted gate for quiet moves | `experiment/quiet-gate` | rejected |
| Three pairs of small changes, played together at 3+0.03 (`search/small-changes`) | `f_threat_hist`, `f_post_lmr`, `f_tm_fall`, `f_rfp_ttq`, `f_refute_lmr` | rejected |
| Search near the defaults (`scripts/climb.py`) | `experiment/factorial` | measured |
| Hash table under pressure (offline) |  | rejected |
| Upcoming repetition by cuckoo tables (audit G1) | `search/cuckoo-qs`, `search/cuckoo` | superseded |
| Threat-aware quiet ordering and a check bonus (audit G5) | `search/threat-order` | adopted |
| Prior-move bonus after a fail low, weighted (audit G4) | `search/prior-bonus`, `f_prior_hist` | adopted |
| `f_nmp_fl`: one ply less after a null move that only just failed low | `search/nmp-fl` | rejected |
| `lmp_mul` 130: later late-move pruning | `search/tunables` | rejected |
| `f_se_alt`: the singular search's alternative move tried second | `search/singular-alt` | rejected |
| Singular extension from depth 6 instead of 8 (audit G13, first step) | `search/se-depth` | rejected |
| Continuation history 3 and 6 plies back at half weight (audit G11, first step) | `search/cont-plies` | rejected |
| One ply less after each new best at a PV node (audit G18) | `search/alpha-raised` | rejected |
| `main` with G4 and G5 against 0.2.6 (real clock and gauntlet) |  | adopted |
| "Slow brain": a second, far heavier network at one node in 1,600 (ceiling test) | `test/brain-flow2k`, `test/brain-local2k`, `test/brain-flow20k` | rejected |
| Which margins are wrong with a network trained on captures (2026-12-22) | `test/capture-aware` | measured |
| Does the error of the static evaluation follow how the node was reached? (2026-12-24) | `exp/path-mean` | rejected |
| A near miss is evidence, and what tracing single moves can tell | `tune/v3-A`, `exp/near-miss`, `test/near-hint` | rejected |
| Eighteen structural switches of the new search in one design | `tune/v3-A`, `rules/all`, `f_qs_recapture`, `f_z_killer`, `f_z_hash_lesson` | rejected |
| Two new searches written as a whole (2026-12-22) | `test/sing-first`, `tune/v3-AB`, `tune/v3-AB-wide`, `tune/v3-A` | adopted |
| A will to win: draws below zero, pieces kept (`play/draw-will`), 2026-12-24 | `--cand-opts` | inconclusive |
| One budget and one sum: a third search written as a whole (`search/v5a`, 2026-12-24) | `search/v5b`, `--nodes`, `f_v_law` | rejected |
| Two searches of half the nodes against one (`exp/two-heads`, 2026-12-24) | `exp/two-heads-on` | rejected |
| What the work our rules save would win if it were free (`exp/free-work`, 2026-12-24) | `search/v5b`, `search/called-back`, `rules/night-two`, `exp/free-frozen-hash`, `exp/free-none` | measured |
| What a node buys at each depth: first moves, late moves (2026-12-24) | `search/v5a`, `f_x_lead_more`, `f_x_lead_untested` | measured |
| `f_told`: the test of the hash move against the others, counted and remembered (2026-12-24) | `rules/night-two`, `rules/told`, `rules/told-on`, `exp/singular-count` | open |
| Endgame tables of our own (2026-12-24) | `feature/own-tables` | rejected |
| The factorial of 170 rules (2026-12-24) | `search/v5b`, `rules/auto-plain`, `rules/auto-terms`, `rules/night-two`, `rules/all` | adopted |
| Six rules of the second night's factorial, and their match at 60+0.6 (`rules/night-two`, `tune/mega`, 2026-12-25) | `search/v5b`, `rules/night-three`, `f_s_high_calm`, `f_men`, `f_rhash_null_deep` | adopted |
| Round three: thirty rules beside the network, at the root and for the clock (`rules/three-eval`, `rules/three-root`) | `rules/night-two`, `rules/night-three`, `f_v3_capture`, `f_v3_left`, `f_v3_expected` | open |
| The third night: 158 rules, eight chosen, not adopted (2026-12-26) | `rules/clean-three`, `rules/three-lean`, `rules/three-lean-text`, `f_h3_out`, `f_o4_band_count` | rejected |
| What the eight rules of the third night cost, and what can be saved (2026-12-26) | `speed/lean-eight`, `rules/night-four-lean`, `f_h3_out`, `f_h3_answers` | measured |
| The fourth night: 93 rules, twenty of them at 60+0.6 (`rules/night-four`, 2026-12-26) | `rules/night-four-lean`, `rules/four-lean-a`, `rules/four-lean-b`, `f_u4_last_word`, `f_h3_out` | adopted |
| The fifth night: 31 rules, every game at 60+0.6 (`rules/night-five-mega`, 2026-12-27) | `f_z_idle`, `f_h3_out`, `f_u4_last_word`, `f_i4_close_call`, `f_t5_swings_apart` | inconclusive |
| A memory for trades: a seventh correction table by the bare pieces (`count/trade-memory`, 2026-12-26) |  | rejected |
| What it is worth to be on move, inside the tree (`on_move`, `rules/on-move`, 2026-12-26) | `f_e_tempo` | open |
| What the memories of quiet moves say (`f_t5_*`, `rules/night-five`, 2026-12-26) |  | open |
| What castling rights are worth beside the network (`f_t5_rights`, 2026-12-26) | `rules/night-five`, `exp/castle-rows`, `rules/t5-rights` | inconclusive |
| A lead fades faster where nothing happens (`f_t5_quiet_fade`, `rules/night-five`, 2026-12-26) |  | open |
| With a settled best move the next depth is left out (`rules/stairs`, 2026-12-26) |  | inconclusive |
| Rules for what a long search has and a short one has not (`f_k6_*`, `rules/six-long`, 2026-12-27) | `rules/six-plain` | open |
| Rules of their own for positions with few men (`f_e4_*`, `experiment/endings`, 2026-12-25) | `rules/night-three`, `exp/four-ending-count` | rejected |
| The whole search of 0.3.3 read once for faults, and what each rule is worth (`rules/six-faults`, 2026-12-27) | `f_y6_draw_floor`, `f_y6_count_lifted`, `f_y6_lead_bold`, `f_w4_cut_again` | open |

**Time management**

| Record | Other names | Verdict |
|---|---|---|
| `Move Overhead` 10 against 60 at 1+0.01 |  | adopted |
| `Move Overhead` kept back for every move up to the control, before for the next one only (`fix/overhead` |  | adopted |
| A tighter clock with moves to go | `fix/v2b-clock`, `rc/0.3.0` | adopted |
| Without moves to go: `t / 25` and the whole increment, hard stop five times the base and 70% of the clock, | `time/increment`, `f_k_inc` | rejected |
| The same at `tm_soft` 85 (`time/increment-85`), on the search of 0.3.0 before its tuned constants | `test/tm-form98`, `test/tm-main94` | inconclusive |
| The best move's share of the nodes and how far the score travels | `time/share-and-range` | adopted |
| The share alone, used more steeply (`exp/steep-share`) |  | superseded |
| `Move Overhead` taken off for every move left up to the control, not once (`fix/overhead`) |  | adopted |
| Moves to go: shared among five more moves (two), one move up to five shares (three) but no more than 30% of | `time/period` | rejected |
| How much time at which point of a game, clocks with an increment |  | rejected |
| Time constants in the SPSA tune |  | adopted |
| When to stop thinking: the share of the nodes and how far the score travels (2026-12-23) | `exp/steep-share`, `time/share-and-range` | adopted |
| Twelve switches for the clock, for a factorial on the real clock (2026-12-24) | `time/share-and-range`, `rules/clock-gui`, `rules/clock`, `time/slow-gui`, `f_k_more` | open |
| Where the luck of a search enters, and cures inside one search (2026-12-24) | `exp/luck`, `f_u_lead`, `f_u_own` | rejected |
| What a second is worth at each stage of a game, and four more clock switches (2026-12-25) | `rules/clock-two`, `rules/clock-two-gui`, `rules/clock-gui`, `f_k_early`, `f_k_fewer` | open |
| How 0.3.1 spreads a period of 40 moves, and which switches starve its last moves (`rules/clock-period`, 2026-12-25) | `rules/clock-two-gui`, `f_k_more`, `f_k_worth`, `f_k_early`, `f_k_lead` | open |
| Telling early whether more thinking will change the root move (2026-12-24) | `time/share-and-range`, `f_stop_rule` | rejected |
| How much time at which point of a game (2026-12-23) | `time/share-and-range`, `test/tm-form98`, `test/tm-main94` | rejected |
| How a period of 40 moves is shared out (2026-12-23) | `time/share-and-range`, `time/period` | rejected |
| `f_stop_rule`: when to stop, measured move by move | `exp/stop-rule` | rejected |
| The clock priced in Elo (2026-12-24) | `f_k_late`, `f_k_worth` | rejected |
| 0.3.1 leaves a fifth of its clock, and two ways to spend it (`time/travel`, `f_k_even`, `f_k_plan`, 2026-12-25) | `time/plan` | superseded |
| The clock planned over the moves to come: at 60+0.6, with moves to go and beside other clock rules (`f_k_plan`, 2026-12-25) | `time/plan` | adopted |
| 40 moves in 15 minutes ran dry before the control (2026-12-22) | `rc/0.3.0` | adopted |
| `f_tm_fall`: scale the soft limit by the fall of the score | `search/tunables`, `tune/long-clock`, `fix/own-rules` | rejected |
| `tm_mtg` 65: more of each `movestogo` period early | `search/tunables` | rejected |
| Per-move budget `t / 18` instead of `t / 22` | `test/tm-div18` | rejected |
| `tm_drop` 50: time extension after a falling score | `f_tm_fall` | rejected |
| `Move Overhead` 10 against 60 |  | adopted |
| What the GUI costs, measured and planned with |  | adopted |

**Evaluation network**

| Record | Other names | Verdict |
|---|---|---|
| Second output for the network's own uncertainty |  | open |
| Uncertainty head on tree nodes against 20k-node scores |  | rejected |
| Least-squares rounding at export (`--output-rounding fit`) |  | adopted |
| ... again, with a layer 32 wide and six correction tables (`exp/online-layer`) |  | rejected |
| Reverse futility on a guess, with the network asked only near the bar (`f_j_guess`, 2026-12-25) |  | open |
| The same 768 net on `bigdata`'s 6.07B (`qs768kb4-big`) |  | superseded |
| Threat inputs and piece states (`train.py --threats 1-4`), 256 and 768 wide | `experiment/threat-states` | superseded |
| Format 3 at small data (sparse 1024 against plain 768, 151M positions) | `experiment/netformat` | rejected |
| Rounding the first layer to the engine's 1/255 steps: twice the noise | `--qat-inputs` | measured |
| Weights along the line from 0.2.9's parent to 0.2.9 |  | rejected |
| Cutting out 0.2.9's dead products (hidden 768 -> 576) |  | rejected |
| The same at full size (`qs768kb4thr-lab100-big`: 0.2.7's recipe plus `--threats`) |  | adopted |
| 8 buckets, K = 192, stage on v027+v028 (`ft028kb8thr192`) |  | adopted |
| Four finished nets looked through for silent faults (weights, saturation, dead and double units, error by |  | measured |
| Who holds each square as inputs: per side and square, empty ones too, the cheapest kind of attacker and | `exp/square-holders` | rejected |
| The network asked for both sides to move, from the same accumulators (offline, 2026-12-24) |  | rejected |
| New inputs for positions below 25 men, by small nets from zero (2026-12-25): passed pawns with way, guard and | `inputs/passers`, `exp/passers-kings`, `inputs/material-door` | open |
| The network in Chess960, which it never learned (`UCI_Chess960`, `feature/chess960`) |  | measured |
| Rule: what the small training form can decide, and what it cannot (2026-12-26) |  | measured |
| Threat inputs v2, pilot and full size | `inputs/threats-v2`, `speed/threats-all`, `speed/thr-trainer`, `--threats` | adopted |
| Narrow threat rows (`train.py --threat-hidden K`) | `inputs/threats-half` | adopted |
| Pawn-pair inputs (branch `inputs/pawn-pairs`) |  | rejected |
| 0.2.9's network (`ft028kb8thr192`) |  | adopted |
| Width at small data (held-out loss only) |  | superseded |
| Width 512 / 256 / 128 at 18.2M positions, old recipe |  | rejected |
| 512 against 256 hidden at 41.7M positions |  | inconclusive |
| 512 against 256 hidden at 51M positions |  | adopted |
| Widths 256 to 1024 at 51M and 75M positions |  | superseded |
| 768 against 512 hidden at 377M positions |  | adopted |
| 1024 against 768 hidden at 377M positions |  | superseded |
| Network file format 3 (`train.py --arch sparse`, `docs/netformat.md`) | `experiment/netformat` | adopted |
| King buckets | `rc/0.2.6`, `--shared-inputs` | adopted |
| Format 3 with four king buckets on 0.2.6's data (`qs1024kb4`, `qs768kb4`) | `experiment/netformat`, `experiment/netformat-316a4bd` | adopted |
| Output size sweep on the 0.2.0 network |  | adopted |
| Output size sweep on 0.2.1, size pinned at k = 170 | `--normalise`, `--output-scale`, `--pin-scale` | adopted |
| Per-phase calibration of the output |  | rejected |
| Second output: how sure the network is | `f_corr_unc` | open |
| Uncertainty head on search-tree nodes | `experiment/inventor` | rejected |
| Output weights stored at a per-network scale |  | adopted |
| Least-squares rounding of the output layer (`--output-rounding fit`) |  | adopted |
| Tactical output heads (weights picked by what can be won now) | `experiment/tactical-heads`, `--keep-noisy` | rejected |
| Additive tactical heads on an untouched 0.2.6 | `experiment/additive-heads` | rejected |
| Attack facts beside the network (offline only) | `experiment/additive-heads` | rejected |
| A wide network cut down to each root | `experiment/tree-lab` | rejected |
| Learning the output layer during the search | `experiment/tree-lab` | rejected |
| Learning the output layer during the search, again (2026-12-23) | `exp/online-layer`, `f_online` | rejected |
| Skipping evaluations far from the window | `exp/skip-eval`, `experiment/tree-lab`, `f_skip` | rejected |
| A second, small network beside the large one (2026-12-24) | `feature/small-net`, `exp/skip-eval` | rejected |
| Reverse futility on a guess: what a cheap judge can save (2026-12-25) | `exp/cheap-judge`, `rules/night-two`, `exp/cheap-judge-on`, `exp/skip-eval`, `speed-ratio` | open |
| What the first layer's rounding costs (2026-12-22) | `--qat`, `--qat-inputs` | measured |
| Weights along the line from a stage's start to its end (2026-12-22) |  | rejected |
| Autopsy of four finished nets (2026-12-22) |  | measured |
| Shapes of the layers after the products (`exp/head`, 2026-12-24) | `--revive`, `--squares`, `--shared-heads` | rejected |
| A shared part under the eight output layers (`SHARED`, 2026-12-26) |  | rejected |
| New inputs for positions below 25 men: which one could pay (2026-12-25) | `exp/input-counts`, `inputs/passers`, `inputs/material-door` | open |
| Locked pawns: our evaluation overrates the side ahead (2026-12-24) | `rules/night-two`, `f_locked`, `f_s_locked` | open |
| The evaluation resized by kind of position (`f_w_pawns`, `f_w_seventh`, `f_w_minors`) | `rules/scales`, `rules/scales-on` | open |
| The network in Chess960 (`UCI_Chess960`), 2026-12-24 | `feature/chess960` | measured |
| Two whole networks, every answer the mean of both (`SecondFile`, `exp/second-opinion`, 2026-12-26) | `exp/second-always`, `exp/lean-file` | rejected |
| A second network asked only near the window (`exp/second-reader`, 2026-12-26) | `exp/second-always` | rejected |
| The network cut to the products its tree needs (`cut_width`, `exp/cut-to-tree`, 2026-12-27) | `exp/cut-to-tree-768` | rejected |

**Training**

| Record | Other names | Verdict |
|---|---|---|
| A loss on the difference of two rows of one game beside the ordinary one |  | rejected |
| Learning rate 4e-3 with cosine schedule |  | adopted |
| Passes: 16, 24, 32 |  | adopted |
| The same stage with positions whose best move is a capture kept (`rv768-n`, `--keep-noisy`) |  | rejected |
| Results of false draws left out (default since `a08f015`) |  | adopted |
| Only the layers after the products of `rv768-q` tuned again, with the loss in winning chances (`headk110`: |  | rejected |
| The same with the sizes of the numbers mapped back to `rv768-q`'s (`rv768-q-headmap2`) |  | inconclusive |
| The same loss (squared, K = 110) with positions beside the game in the set, which a filter had dropped from |  | rejected |
| The last layer of `rv768-q` tuned by games (SPSA, 33 directions, 60,000 games at 25,000 nodes; |  | rejected |
| The mean of two finished nets as only target of a stage (`mean2`, `--teacher A,B`) |  | rejected |
| The mean of six finished nets of our own (labeller students and others), as an evaluation that costs nothing |  | measured |
| ... as target of a net from scratch, small (198M rows, `hl-m6`): 0.9 mean + 0.1 result |  | measured |
| ... as target of a stage of `rv768-q` at 2e-3, 1.2B rows (`res-h1`) |  | rejected |
| ... from scratch, 768 wide, three passes over 1.2B rows (`res-h3`, 3.7B samples) |  | rejected |
| Rate 2e-3 instead of 4e-3 from scratch, small (`hl-rate2`) |  | inconclusive |
| 1,024 wide with every unit alive |  | adopted |
| Pawn pairs as inputs (`net/next`), 768 wide, from scratch on 1.2B rows (`res-h7`) |  | open |
| 1,024 wide with pawn pairs, on all our clean games | `net/next` | superseded |
| A correction of the label in the last stages only, both halves of `pp1024g8g` (`pp1024g8g-fewc`, `-manyc`, |  | rejected |
| 1,536 wide, twice the width of its partner, all else equal: with pawn pairs on 1.2B rows (`res-h7w` against |  | rejected |
| Twice the passes, small (12 instead of 6 over 198M rows, `hl-long`) |  | inconclusive |
| Pawn pairs once more, both nets trained with a second seed (`res-h7s2` against `res-h5s2`) |  | open |
| Weight decay 0.01 instead of 0.1, small (`hl-wd01`) |  | rejected |
| Less weight decay (0.003) for one pass over the base data (`wdA`) |  | rejected |
| Loss scale 110 or 200 from scratch, 198M positions, 6 passes (one seed each) |  | inconclusive |
| The position's own search score as only target of the last stage: no labeller, no look-ahead, no result, |  | rejected |
| Hindsight: a teacher that also reads the scores of the next 8 or 24 records |  | rejected |
| A result teacher that sees only the position (`--wdl 1.0` net as `--teacher`) |  | rejected |
| A labeller: position plus the search score, trained on results, as teacher (`--score-input`) |  | adopted |
| What a score is worth in results, by phase and by the strength of the play after it |  | measured |
| The evaluation scaled by phase half-way to one result scale (`eval_mul` 75 82 95 103 110 115 121 128, fewest |  | open |
| A last stage of the large net on 221M rows of the new generation that can learn little by heart: threat and |  | rejected |
| Result weight (`--wdl`) |  | adopted |
| Learning rate and schedule |  | adopted |
| Passes over the data |  | adopted |
| Weight decay (`--weight-decay`) |  | adopted |
| Weight decay 0.3 instead of 0.1 (2026-12-23) |  | rejected |
| Look-ahead targets (`--lookahead`) |  | adopted |
| Loss shape | `--loss-power` | rejected |
| Warm-up and a lower peak rate (`--warmup`) |  | rejected |
| Peak rate 2e-3 for the inputs and 1.6e-3 for the layers after them (`--lr 2e-3 --lr-head 0.8`), and the network `pp1024g8es` | `net/next` | adopted |
| Skip plies before 16 (`--min-ply 16`) |  | rejected |
| The sweep recipe: batch 32768 at twice the rate, loss power 1.8, decay 0.03 |  | rejected |
| Data files rescaled to common units (`--normalise`) |  | rejected |
| Training in pieces beyond GPU memory (`--chunk`) |  | adopted |
| Result teachers: position only, and a labeller that also reads the search score | `experiment/labeller`, `--teacher`, `--score-input` | adopted |
| A labeller of attention over the pieces: far better about results, worth about 5 Elo | `exp/correction-net`, `experiment/attention-teacher` | measured |
| A council of our own networks as the teacher: the knowledge crosses, Elo does not follow | `experiment/council-teacher`, `--target-files` | inconclusive |
| A teacher weighted on results of positions nobody chose (`council-unchosen`): sound label, stopped at its gate | `experiment/council-teacher` | rejected |
| Twenty-four of our networks, weighted on games and on played-out leaves (`gl24`): the first label of our own that wins | `experiment/council-teacher` | open |
| Labels made of our own networks: what each one was measured against | `experiment/council-teacher` | measured |
| A label rich in results of our own games, in the full shape (`full3`): it loses |  | rejected |
| The labeller's students with 8 and 16 king buckets, full size |  | adopted |
| Deep-search labels (20,000 nodes) as a last stage on the release net | `--target-byte` | rejected |
| A last stage on a new generation (v027), match results |  | adopted |
| The last stage's recipe: data, rate, passes |  | adopted |
| A second stage, on v028 (`ft028thr`) |  | rejected |
| Did the stage hurt the endings? (No: the ruler's column misleads) |  | measured |
| Threats and 8 king buckets together, full size (`ft027kb8thr`) |  | superseded |
| Where the gap to the outside engines is: ruler by nodes, speed under load, a doubling |  | measured |
| A last stage on v027 for the threat student (Damián's agent) | `speed/threats-all` | adopted |
| Recipe screens on the labeller's pilot student (`x-lab100`) | `--over-weight`, `--no-siblings` | rejected |
| Threat inputs on the labeller's target (pilot `v-thr-lab100`) | `inputs/threats-v2`, `speed/thr-trainer` | adopted |
| A labeller with threat inputs, and its student (Damián's agent) | `--threats` | rejected |
| One factor per piece-count group on the network of 0.3.1 (2026-12-23) |  | rejected |
| What a score is worth depends on the phase and on how strong the play after it is | `tune/head`, `tune/long-clock` | measured |
| Dead products, and reviving them (`train/grow.py`, `train.py --revive N`) |  | adopted |
| A labeller on all 5,000-node data, captures in training, false draws | `test/capture-aware-a`, `--keep-noisy` | adopted |
| Nets that know the luck of their games by heart (2026-12-24) |  | measured |
| How the network learns: signal, noise and the shape of the optimiser's steps (2026-12-24) | `net/next`, `--qat` | measured |
| How much of a label's noise a student learns, and two rulers read together (2026-12-25) |  | measured |
| A ruler from the order of quiet moves (2026-12-25) | `exp/move-ruler` | measured |
| Leaves of our search trees played out: a ruler for nets, and why louder results win nothing (2026-12-25) | `exp/leaf-results`, `experiment/node-shares` | measured |
| Better on results, level in games: heads tuned with another loss (2026-12-22) |  | rejected |
| The last layer tuned by games (`scripts/head.py`, 2026-12-23) | `exp/head-tune` | rejected |
| A net taught by our own search scores alone (`o768`, 2026-12-22) | `exp/train-evening`, `--teacher` | rejected |
| A lab in which labels play, and four ways to teach what a small search does not see (2026-12-25) | `exp/credit` | rejected |
| Learning the difference of two rows and not their level (2026-12-26) |  | rejected |
| A loss that asks for what lasts through a game: dead in both directions (2026-12-25) |  | rejected |
| Hindsight teachers (2026-12-22) |  | rejected |
| The weights of sibling last stages averaged (2026-12-23) |  | open |
| How much of a network's error is luck, and what that luck costs in games (2026-12-26) |  | measured |
| Copies laid together on the way, and the best products of two networks (offline, 2026-12-26) |  | rejected |
| Forks of one run: the mean of their weights and the mean of their answers (offline, 2026-12-26) |  | rejected |
| The width trained in two halves that do not know of each other (`--split`, `exp/luck-gamma`, 2026-12-26) |  | open |
| Five gentler beginnings of a training, and what a control has to be (`--warmup`, 2026-12-27) |  | open |
| Where the error lies that all our networks share (2026-12-26) |  | measured |
| An error budget of the network in its true shape: steps, rows, width, noise, and rows beside the games (2026-12-26) |  | measured |
| Labels rich in results, played again at the long clock (`full3-full4-60`, `rl-v90` to `rl-v94`, 2026-12-27) |  | rejected |
| Our trainer read for silent faults: fifteen suspicions, no fault (2026-12-26) |  | measured |
| Half the rate for the inputs and 144M more new rows at full size: `pp1024g8f` (2026-12-25) |  | rejected |
| A correction of the label in the last stages only (2026-12-26) |  | rejected |
| `few` once more, on other rows: up to 26 men, and divided by queens (2026-12-26) | `exp/own-drawers`, `--only` | rejected |
| A third of all looks on newer games: the two halves of `pp1024g8g` (2026-12-26) |  | inconclusive |
| Last stages of specialists at 5e-4 instead of 2e-4 (2026-12-26) |  | adopted |
| Castling rights as inputs, played: `many` with them in two trainings (2026-12-26) | `exp/castle-rows`, `exp/castle-rows-join`, `f_t5_rights` | adopted |
| The corrected label from the first step, maps of their own and 5e-4 in the last stages: `pp1024g8h` (2026-12-26) | `exp/own-drawers` | inconclusive |
| A specialist branched off its parent early (`pp1024g8h-earlymany`, 2026-12-26) | `exp/own-drawers` | inconclusive |
| A network that only the root calls, for boards without queen and rook (`exp/fourth-by-root`, 2026-12-26) |  | rejected |
| How much of an added correction a network takes in, and how long a specialist should train (2026-12-26) |  | measured |
| Castling rights known from the first step: `pp1024g8i` (2026-12-27) | `exp/castle-rows` | open |
| How much of its width each specialist uses (offline, 2026-12-26) |  | measured |
| Two networks by number of men, one last stage each (2026-12-25) | `exp/two-nets`, `net/next`, `--piece-mix` | adopted |
| What the network misjudges with 22 to 27 men: no kind of position, and a trap in rows from games (2026-12-26) | `--piece-mix` | measured |
| Two networks by number of men, played: one for up to 21 men, one for 22 and more (`exp/nets-by-men`, 2026-12-26) | `exp/nets-by-men-032`, `exp/nets-by-men-mended`, `exp/nets-by-root-032` | adopted |
| Four changes of target or rows in the clean small form, one seed each (2026-12-25) | `exp/train-ideas`, `--inside`, `--fate` | adopted |
| Rows dealt out at random, newer games, and the inputs at half the rate: `pp1024g8ds` and `pp1024g8es` (2026-12-25) |  | adopted |

**Data generation**

| Record | Other names | Verdict |
|---|---|---|
| Side positions drawn from the search tree |  | rejected |
| Side positions with a capture pending kept in training |  | rejected |
| Error-focused selection (`focus K T`) |  | rejected |
| Rescore 0.2.5's 377M with 0.2.5 at 2500 nodes |  | inconclusive |
| Rescore 0.2.4's 377M with 0.2.6, in 0.2.6's 1.84B recipe |  | rejected |
| 5000 against 1250 nodes, equal positions (depth pilot, 421M each) |  | adopted |
| 0.2.9's self-play data looked through: duplicates, seeds, openings, adjudication, look-ahead, label error |  | measured |
| Many quick games from one position, or many quick games, to teach the labeller (`playouts`) |  | rejected |
| The labeller on one row in eight of every game, and on what a labeller says 16 plies later |  | rejected |
| Records drawn from the nodes the search evaluates (`datagen ... treenodes N`, branch `data/tree-nodes`) |  | open |
| The rows of 0.2.8 to 0.3.0 read again beside 290,000 positions our search evaluates in real games |  | measured |
| Games that start in the middle (19 to 20 men on average) for a third of the rows (`hl-midB` against |  | rejected |
| More nodes, more rows, results or exact tables for the endings (`datagen ... spend`) |  | rejected |
| Depth pilot: 5,000 against 1,250 nodes at equal positions |  | adopted |
| More data |  | adopted |
| Self-improvement loop (`scripts/loop.sh`) |  | adopted |
| Keep the hand-written evaluation's data (gen0) |  | adopted |
| 2500 nodes per position instead of 5000 |  | superseded |
| 1250 against 2500 nodes, equal positions |  | superseded |
| 625 against 2500 nodes, equal time |  | superseded |
| 1250 against 2500 nodes with side positions, equal time |  | superseded |
| 312 against 625 nodes, equal time |  | superseded |
| Positions beside the game (`datagen ... siblings N`) |  | adopted |
| Random moves in the game (`datagen ... explore N`) |  | rejected |
| Exact node budget (`datagen ... hard`) |  | rejected |
| Adaptive node budget (`datagen ... adaptive MIN K T`) |  | inconclusive |
| Error-focused data generation (`datagen ... focus K T`) | `experiment/focus` | rejected |
| Label calibration to the 20,000-node scale (`labellab.py calibrate`) |  | inconclusive |
| Rescoring 0.2.5's 377M with 0.2.5 itself (`MoruMori-1 relabel ... nodes 2500`) | `--normalise` | inconclusive |
| Rescoring 0.2.4's 377M with 0.2.6 inside 0.2.6's data (`rs026`, `rs026h`) |  | rejected |
| The age of our labels: old rows scored by today's engine (2026-12-25) |  | rejected |
| Is there a label of our own that does not repeat the network's own mistakes? (offline, 2026-12-26) |  | rejected |
| Side positions from the search tree, and with captures pending | `experiment/tree-lab` | rejected |
| Results for the labeller: played out, quick games, or fewer rows of each game (2026-12-24) |  | rejected |
| Autopsy of the self-play data (2026-12-22) | `data/tree-nodes` | measured |
| What the search evaluates beside what we train on (2026-12-24) |  | measured |
| Side positions by the men on the board, and games won at 600 (v030c) |  | open |
| Nodes, rows and results for endings: the labels are not what is missing (2026-12-24) | `experiment/node-shares` | rejected |
| Level endings with 6 to 16 men: depth more than knowledge, and no rule or label to blame (2026-12-26) | `exp/few-men-idle`, `f_z_idle` | rejected |
| Does the result still depend on structure once the score is known? (2026-12-22) |  | measured |
| Rejected breaks in locked positions, played on (2026-12-24) |  | rejected |
| New rows against old ones, and different rows against repeated ones, at equal steps (2026-12-26) |  | measured |
| Scores written with the engine's own factors in them: generation v034, and its mend (2026-12-26) |  | adopted |

**Testing method**

| Record | Other names | Verdict |
|---|---|---|
| Strength at equal nodes against the modern four |  | measured |
| A ruler: our scores and moves against a deep outside search, beside the four gauntlet engines |  | measured |
| Gain from four times the nodes, ours against RubiChess's (each against itself, 4M v 1M) |  | measured |
| 0.2.9 against four of the top five at equal nodes (20,000 a move) |  | measured |
| Search and network swapped with Reckless, in games at equal nodes |  | measured |
| Mixed evaluation: an outside net asked only in one kind of position |  | adopted |
| Parts of Reckless's search taken out, alone and together, our net on both sides |  | measured |
| The ruler beside the top five, and its limits |  | measured |
| A wider network at long clocks, reckoned from what we measured |  | rejected |
| Can the same games tell more? The factorial's games read in other ways |  | measured |
| Is the factorial's speed column right? The tune build against the plain one, on the same trees |  | measured |
| Is a bench rate fair to a wider or slower build? |  | measured |
| Rates from whole games, and the verdicts they move | `own-rules`, `--equal-nodes` | adopted |
| The price of speed on book v4, and eight verdicts to ask again | `exp/v4-own-C`, `f_z_razor`, `f_x_prune`, `f_z_see_hist`, `f_l_hist_keep` | measured |
| Opening book v4: one side leads by 40 to 75 cp |  | adopted |
| Fixed-node gains on the clock | `f_eval_hist`, `f_cutoff_cnt`, `f_cont_corr` | adopted |
| Node clock (UCI `NodeTime`) |  | adopted |
| Round-robin opening rotation |  | adopted |
| Does book v4 reward the wrong changes?, 2026-12-24 |  | measured |
| Do v4's openings far from level tell less again? (book v5, 2026-12-25) |  | adopted |
| SPRT bounds, adjudication, core affinity, book size |  | adopted |
| Rating-limited Stockfish as a scale (`scripts/strength.sh`) |  | rejected |
| Clock length of strength matches |  | adopted |
| Gain over our previous version against an outside estimate |  | measured |
| Hand-written evaluation as a yardstick (`scripts/elo.sh`) |  | rejected |
| Seed noise in training |  | measured |
| Held-out loss as a predictor of strength |  | rejected |
| Held-out set definition |  | measured |
| `netlab`: ranking networks without games |  | adopted |
| `relabel` and `labellab`: label quality offline |  | adopted |
| `relabel` searched without castling rights | `fix/relabel-replay` | adopted |
| What `labc` does to the scale by men, and what real games ask | `test/scale-by-men`, `f_men`, `--teacher-bucket-scale` | measured |
| SPSA checked against known answers |  | adopted |
| Steps and gains of our tunes |  | open |
| Reduction weights between whole plies (rounding by the child's hash) |  | adopted |
| Error by kind of position (tree lab) | `experiment/tree-lab` | measured |
| The price of speed at three clocks |  | adopted |
| Strength at equal nodes against outside engines (Q) |  | measured |
| Gauntlet at 120+1 on a rented EPYC |  | measured |
| A ruler: our scores and moves against a deep outside search |  | measured |
| Where the gauntlet games are lost |  | measured |
| Gain from four times the nodes, ours and RubiChess's |  | measured |
| Second gauntlet set near the top of the lists (`SET=top`) |  | adopted |
| 0.2.9 and the top five at equal nodes; search and network swapped (2026-12-22) |  | measured |
| Where an outside net is better: a mixed evaluation in games (2026-12-22) |  | adopted |
| Parts of a search taken out alone and together (2026-12-22) |  | adopted |
| Which part of the strongest other search is worth most inside ours (2026-12-23) | `tune/v3-A` | measured |
| The ruler beside the top five, and what it cannot see (2026-12-22) |  | measured |
| Screens without games: which of them order our own nets (2026-12-22) |  | measured |
| Why 0.2.9 loses to the top five: 3,600 gauntlet games (2026-12-22) |  | measured |
| Stopping a match once it is decided |  | adopted |
| Which clock separates two of our builds best |  | adopted |
| The node clock charges a node with few men too much (2026-12-26) | `rules/four-lean-a`, `f_e_exchange`, `f_v3_few_men`, `f_w_minors`, `f_s_race` | measured |
| The five strongest at two clocks |  | measured |
| A wider network at long clocks, reckoned |  | rejected |
| Cheaper pairs: book, adjudication, a pool of bases |  | measured |
| Nodes until a build settles on the right move, as a measure without games | `exp/long-think-count` | rejected |
| An exam for searches: short ones judged by deep ones | `search/v5b`, `exp/v4-own-A`, `test/plain-evidence-1`, `search/v2a`, `rules/all` | rejected |
| One board is no test: warm tables, several sets of constants, and the last release beside it (2026-12-26) |  | measured |
| What more nodes change in our moves | `exp/long-think-count` | measured |
| Where the last 41 Elo to the top five sit (2026-12-24) |  | measured |
| Which gains grow with the search: the same pairs from 1,000 nodes to the clock (2026-12-25) |  | measured |
| The game ruler on 36 matches it had not seen (2026-12-26) |  | measured |
| The game ruler: a network's error in three parts, against 88 of our matches (2026-12-25) |  | measured |
| Can the same games tell more? |  | measured |
| Generated rules for late moves: 213 pairs of facts (`rules/three-generated`) |  | rejected |
| Is the factorial's speed column right? | `speed/lead-hung`, `f_s_high_calm`, `f_promise`, `--freed` | measured |
| Fewer rules beside each other in a draw: by leaving some out, not by drawing them less often |  | measured |
| Ten suspicions about our own engine and our own judging, eight of them nothing (2026-12-26) | `f_root_nodes`, `f_h3_out` | measured |
| What the network could tell the search beside its score (offline, 2026-12-27) | `f_k6_lead`, `f_k6_far` | rejected |
| What a single tree could add to the network: further splits, and a coach at the root (offline, 2026-12-26) |  | rejected |

**Infrastructure**

| Record | Other names | Verdict |
|---|---|---|
| The old hash table goes before a new one is made (`fix/reading-2` `998af68`) |  | adopted |
| Network weights on huge pages |  | adopted |
| Prefetching input weight rows (at the move, or the second view) |  | rejected |
| One horizontal sum for both views |  | rejected |
| Picker: short lists compared one by one; history read unchecked; generator per piece type |  | adopted |
| Exchange evaluation skipped when the picker already proved it |  | rejected |
| Trainer: dense products; compiled CUDA-graph step |  | adopted |
| Trainer: king buckets as row sums (Triton), compiled |  | adopted |
| Trainer: held-out loss every 20,000 steps when the held-out set is large |  | adopted |
| Threat build: row kernels without a (rows, sign) list, 12-register AVX2 tiles, x86 row prefetch | `speed/threats-all` | adopted |
| Threat build: change finding by NEON lanes, lazily at evaluation, or in place | `speed/thr-find` | rejected |
| Threat build: the 46 MB threat table on small pages (as on Windows) |  | measured |
| Sharded node-clock matches on GitHub Actions (`scripts/gha_match.py`, `.github/workflows/match.yml`) |  | adopted |
| Fewer mispredicted branches (`speed/branchless`) |  | adopted |
| AVX-512 kernels (`speed/avx512`) |  | adopted |
| Move picking and feature indexing |  | adopted |
| Profile-guided builds (`scripts/pgo.sh`) |  | inconclusive |
| The recipe of the Windows file (`scripts/recipes.py`) |  | adopted |
| How the profile of the released files is made (`speed/profile`) |  | rejected |
| Where 0.3.1's evaluation lost its speed (`speed/eval-031`) |  | adopted |
| Search speed for 0.3.1: waiting for the hash table (`speed/search-031`) | `speed/search-031-rejected` | adopted |
| The same search tree once more, with pawn pairs and the new search (`speed/two`) |  | adopted |
| The same search tree once more, on 0.3.3 (`speed/night`) | `speed/night-fold`, `speed/night-rows`, `speed/two`, `speed/two-nets` | adopted |
| The same search tree once more, after 42 new rules (`speed/four`) | `speed/three`, `rules/four-work` | adopted |
| NEON output layer and hash prefetch on ARM |  | adopted |
| Fused accumulator update and output layer |  | adopted |
| x86 output layer (VNNI, four sums), clamp by packing, refresh in register tiles |  | adopted |
| Child hash prefetch and other search speed work |  | adopted |
| Hash table on transparent huge pages (Linux) |  | open |
| Format-3 evaluation speed, 2026-12-17 (branch `speed/f3-eval`) |  | adopted |
| Network inference speed (huge pages, prefetch, reductions), 2026-12-16 | `experiment/eval-prefetch-push`, `experiment/eval-prefetch-view`, `experiment/eval-one-reduction` | adopted |
| Search speed: picker, exchange evaluation, generator, 2026-12-16 | `experiment/see-floor` | adopted |
| Hash table in 32-byte clusters (Stockfish layout), 2026-12-16 | `tt/cluster` | rejected |
| A hash table store of our own: which result stays, which is lost (`tt/own-store`), 2026-12-25 |  | rejected |
| A hash table store of our own, second form (`tt/own-store-two`), 2026-12-25 |  | inconclusive |
| Generator fixed costs |  | adopted |
| Trainer speed |  | adopted |
| Trainer: king buckets as row sums |  | adopted |
| Trainer: held-out loss measured less often on large data |  | adopted |
| Start-up time and worker memory |  | adopted |
| Thread start and cache-line changes (unfinished branch) |  | rejected |
| Machines with several memories and hundreds of threads (`feature/big-machines`) |  | open |
| Threat inputs v2: engine and trainer speed, second round | `speed/thr-apply`, `speed/thr-find`, `speed/thr-trainer`, `speed/threats-all` | adopted |
| Two sources, one build folder: cargo hands out the old program (2026-12-27) | `--target-dir` | measured |
| A trainer that left out its own options without a word (2026-12-27) | `--lr-head`, `--lr-threats`, `--decay-inputs`, `--decay-threats` | measured |
| Matches on GitHub Actions |  | adopted |

**Built or proposed, never measured**

| Record | Other names | Verdict |
|---|---|---|
| Built or proposed, never measured | `test/sing-long`, `test/lmr-smooth`, `test/key50`, `test/sib-gap`, `f_lmr_frac` | open |
| Opening diversity in data generation (`datagen ... dfrc N`), 2026-12-16 |  | inconclusive |
| More deep data (`bigdata`) and 16 mirrored king buckets (`kb16`), 2026-12-16/17 |  | rejected |
<!-- end of index -->

## Adding an entry

Read this file and `HISTORY.md` before trying an idea. Once an idea has
been measured, add a row to its section's table and an entry below it:

- **Name** and its switch or option (`f_name`, `datagen ... name`,
  `train.py --name`).
- **Date** of the measurement.
- **What and why**, in one or two lines.
- **Measured**: games, condition (fixed nodes, node clock, clock; network;
  machine) and margin, as the tool printed them.
- **Result** and **verdict**.
- **Code**: the commit that landed or deleted it, or an
  `experiment/<name>` branch.
- **To extend**, if the result or the sources suggest a next step.

Verdicts:

- **adopted**: in `main`, on by default or part of the default recipe.
- **rejected**: measured and lost, or cost more than it gave. Deleted from
  `main` (where an entry says the code is still there, it is due for
  deletion).
- **inconclusive**: measured, but the result does not separate from zero.
  The code may still be in `main`, off.
- **open**: built, and the deciding test has not been run or finished.

Shorthand: "30k nodes" means a fixed 30,000 nodes per move; "node clock"
is UCI `NodeTime` (each build charged its own nodes per millisecond);
"clock 5+0.05" is a real-time match. "Pool" is Elo in a round robin of
several networks (`scripts/nets.sh`), "games" per network. Results marked
(\*) come from round robins played before the opening-rotation fix (see
Testing method): their true margins are about 2.4 to 3.2 times the
printed ones. Anything this file could not confirm from the sources is
marked *uncertain*.

## Search

| Idea | Result | Verdict |
|---|---|---|
| SPSA tune of all search constants | +15 +/- 7 node clock; +23 +/- 14 clock vs 0.2.4 | adopted |
| Second SPSA tune, for 0.2.6's network (42 constants, 60,000 games) | +9.2 +/- 6.6 and +15.2 +/- 9.1 node clock 10+0.1, v4 (both H1) | adopted |
| Third SPSA tune, for 0.2.9's network, 20 chains on the free lane (42 constants, 32,348 games at 10+0.1) | +0.6 +/- 5.0 node clock 10+0.1 (4,000 games), -0.7 +/- 6.7 node clock 60+0.6 (2,000) | rejected |
| Three finished tunes, one more step along their measured slopes (101 constants, `tune/v3-step`), and 0.45 of that step (`tune/v3-half`) | -3.8 +/- 6.2 (2,482 games, H0) and **+2.1 +/- 4.7** (4,004 games), node clock 10+0.1 | rejected, both closed: the fourth tune has replaced the constants they started from |
| Ten weights that grow with the iterations or the depth, and four for the depth of the first move at an expected cut node, all neutral (`tune/fifth`) | bench unchanged | open: the fifth tune, 30+0.3 |
| A draw worth less than zero to our side, and pieces kept on the board (`AvoidDraws`, `KeepPieces`, `play/draw-will`) | 71.5 to 72.4% against 0.2.8 with it, 73.1% without (400 games each, 12,000 nodes) | inconclusive, set aside |
| `f_eval_hist` + `f_cutoff_cnt` as a pair | +40.4 at 30k nodes, +22.5 at 300k, -1.7 +/- 14.3 clock | adopted (level on the clock) |
| `f_eval_hist` | +29.8 +/- 15.3 at 30k (H1) | adopted |
| `f_cutoff_cnt` | +35.9 +/- 17.4 at 30k (H1) | adopted |
| `f_cont_corr` | +19.7 at 30k, +22 at 300k, -1.7 +/- 12 node clock | rejected in the old search. The new one has corrections by the last moves with tuned weights (`corr_moves`, `corr_moves4`); without the second -3.55 +/- 2.4 in the first night's factorial (`f_z_corr_four`). Closed |
| `f_prior_hist` | -22.2 +/- 16.0 (H0) | rejected |
| `f_tt_strict` | -11.9 +/- 12.1 (H0) | rejected |
| `f_mat_scale` | -12.0 +/- 11.8 (H0) | rejected |
| `f_corr_unc` | -24.9 +/- 15.9 (H0) | rejected in the old search only: the new one reads that size as doubt in its margins and loses 8.02 +/- 2.4 without it (first night's factorial, `f_z_doubt_margin`) |
| `f_lmr_table` (learned reduction offsets) | -43.7 +/- 16.6 and -24.9 +/- 13.1 node clock (H0) | rejected |
| Quiet-move policy from the accumulator | top-1 0.30 at best against history's 0.69; no gain combined | rejected (offline) |
| A forecast of the evaluation after every quiet move | the true evaluation adds 17 points of top three to all tables, but its four uses together, free of charge, played -34.2 +/- 8.8 at 400,000 nodes; trained forecasts keep 57 to 85% of it | rejected |
| `f_capt_fut` | +4.0 +/- 11.1 | superseded: the new search has futility for captures of its own. Closed |
| `f_pawn_hist` | +3.7 +/- 10.6 | superseded: in the new search with a tuned weight; without it -1.63 +/- 2.4 in the first night's factorial (`f_z_pawn_hist`). Closed |
| `f_rfp_ttpv` | +2.8 +/- 10.6 | not taken, closed: -3.9 +/- 5.4 in the factorial screen, and its search is gone |
| `f_qs_exact` | +0.4 +/- 10.5 (earlier +9.0 +/- 17.2 on 0.1.0) | not taken, closed: -3.3 +/- 5.4 in the factorial screen, and its search is gone |
| `f_halfmove` | -0.5 +/- 11.1 | superseded: in the new search with a tuned weight (`fade`). Closed |
| `f_piece_corr` | -0.2 +/- 11.2 | superseded: the new search corrects by minor pieces with a tuned weight; without it -0.35 +/- 2.4 in the first night's factorial (`f_z_corr_minor`). Closed |
| `f_fh_damp` | -0.8 +/- 11.4 | superseded: in the new search with tuned weights (`qs_keep`, `rfp_keep`); a null move that hands up half of its lead -2.99 +/- 2.4 in the first night's factorial (`f_n_null_half`). Closed |
| `f_nmp_cut` | +0.3 +/- 17.1 | not taken, closed: -1.5 +/- 4.6 in the factorial screen, and its search is gone |
| `f_hindsight` | +11.3 +/- 21.7, stopped; -0.7 +/- 4.6 in the factorial screen | superseded: the new search has the rule in a form of its own; without it -0.66 +/- 2.4 in the first night's factorial (`f_z_hindsight`). Closed |
| `f_post_lmr` | +6.2 +/- 4.6 in the factorial screen, +3.1 +/- 4.7 node clock 3+0.03; -0.2 +/- 6.9 node clock 60+0.6 (2,000 games) | rejected |
| `f_threat_hist` | +6.7 +/- 4.6 in the factorial screen; with a larger malus +4.0 +/- 4.2 node clock 3+0.03; the branch with both lost on the clock; +1.4 +/- 4.6 node clock 60+0.6 (4,000 games) | superseded: the from-to history of the new search is split by attacked squares. Closed |
| `f_qs_see` | +5.1 +/- 4.6 in the factorial screen; -2.1 +/- 6.7 node clock 60+0.6 (2,000 games) | rejected |
| `f_smp_vote` | +16.5 +/- 14.9 in a screen with 4 threads in turns (5,000 nodes, 800 games) | removed: its weight was Stockfish's; `f_hands` asks the question anew |
| `rfp_margin` 90 instead of 75 (0.1.0) | +41.9, +19.1, +10.8 as nodes grew | inconclusive, superseded by SPSA |
| `lmr_quiet_div` 270 (0.1.0) | -25.5 +/- 33.1 | inconclusive, superseded by SPSA |
| Static eval into the hash table at once | +9.35 +/- 6.52 node clock (H1), same bench | adopted |
| History updates from hash cutoffs | -1.65 +/- 5.00 node clock (H0) | rejected; the bonus alone is in the new search, without it +1.21 +/- 2.4 in the first night's factorial (`f_z_hash_lesson`) |
| Quiescence in check keeps losing captures | -8.11 +/- 8.08 node clock (H0) | rejected |
| Quiescence move-count pruning | -3.39 +/- 5.89 node clock (H0) | rejected |
| Quiescence exchange threshold -50 | +0.30 +/- 5.51 node clock, stopped at 5736 games | not taken, closed: `qs_see` stands at 0 after three tunes |
| One factor per piece-count group on the evaluation of `pp1024g8s` | +1.9 +/- 9.4 full, +3.0 +/- 9.0 half-way, 25,000 nodes, 2,000 games each | rejected |
| Quiet checks in the first two plies of quiescence, from counts (`f_qs_checks`) | -17.4 +/- 16.4 at 25,000 nodes (600 games), though they mend the largest gap counted | rejected |
| Quiescence without its futility, its move count and its second exchange test (`f_qs_plain`) | -8.4 +/- 14.1 at 25,000 nodes (826 games); nodes to depth 14 +0.9% +/- 4.3 | rejected |
| One quiet evasion in quiescence instead of two (`f_qs_evasion`) | -0.3 +/- 11.8 at 25,000 nodes (1,234 games) | nothing to choose; in the first night's factorial +1.09 +/- 2.4 (`f_rqs_evade`), level again |
| Upcoming repetition by cuckoo tables (G1) | +1.10 +/- 3.57 node clock, book exhausted at 8192 games, LLR -1.82 | superseded by "A node that can repeat is worth at least the draw", which is in `main`. Closed |
| Threat-aware quiet ordering and a check bonus (G5) | +7.59 +/- 5.22 node clock, v3 book (H1) | adopted |
| Prior-move bonus after a fail low, weighted (G4) | +4.48 +/- 3.54 node clock, v3 book (H1) | adopted |
| Singular extension from depth 6 instead of 8 (G13, first step) | +0.81 +/- 2.21 node clock, v3 book (H0) | rejected |
| Continuation history 3 and 6 plies back at half weight (G11, first step) | +0.64 +/- 2.38 node clock, v3 book (H0) | rejected |
| One ply less after each new best at a PV node (G18) | -3.52 +/- 5.03 node clock, v3 book, 2,468 games (H0) | rejected |
| `main` with G4 and G5 together against 0.2.6 | +20.9 +/- 12.4 clock 10+0.1; modern gauntlet 3609 +/- 28 Blitz scale against 0.2.6's 3590 | adopted (in `main`) |
| `f_rfp_fit`: reverse-futility margins fitted to sampled searches | -116.0 +/- 14.6 (25k nodes) | rejected |
| `f_lmr_fit`: reductions shifted by fact, fitted the same way | -20.9 +/- 12.2 (25k nodes) | rejected as a bundle |
| Factorial screen: 98 switches and 73 constants in the same games | seven clear losers, no clear single winner; effects do not add up | method kept |
| One fitted gate for quiet moves | +16.3 +/- 11.9 (25k nodes), -0.9 +/- 3.8 node clock 3+0.03 | rejected |
| Three pairs of small changes (`search/small-changes`) | +7.7 +/- 4.9 node clock 3+0.03 (mirrored design), -7.0 +/- 7.4 direct on the clock 3+0.03 | not taken, closed: every rule they touch has been rewritten since |
| Search near the defaults (`scripts/climb.py`) | +18.2 +/- 11.0 (25k nodes), +6.4 +/- 13.5 (100k) | method kept |
| `lmp_mul` 130 (late-move pruning counts up 30%) | -1.23 +/- 4.86 node clock 10+0.1, 4,820 games (H0) | rejected |
| `f_nmp_fl`: a null move that only just failed low searches one ply shallower | -20.02 +/- 11.85 node clock 10+0.1, 782 games (H0) | rejected |
| `improving` also when the static evaluation reaches beta (Stockfish ecf5646f) | -3.82 +/- 5.13 node clock 10+0.1, 4,000 games (H0) | rejected |
| Quiescence futility counts 60% of the victim (`test/capture-aware-a`), both sides with `rv768-n` | +5.6 +/- 5.1 node clock 10+0.1 (4,000 games), LLR 1.17 of `0 20` | open; only of use with a net trained on captures |
| Which margins are wrong once the network sees captures (probe with `rv768-n`) | quiescence futility far too careful (wrong within 30 cp of the threshold: minor piece 18.4 -> 1.8%), reverse futility too bold when a capture is pending (5.2 -> 8.6%) | a measurement; no games |
| Corrections that also learn when a capture was best (`test/capture-aware`), probe with `rv768-n` | capture error 136 -> 129 cp, wrong reverse futility cuts at depth 1 6.5 -> 9.6% | not played |
| "Slow brain": a large network asked at deep nodes only, its correction inherited by the subtree; ceiling test with our own search as the stand-in | -298 +/- 12 inherited, +0.7 +/- 7.1 at the asked node only, node clock 10+0.1 (2,000 games each) | rejected |
| Pruning, singular extensions and depth limits of the old search crossed in one table: margins halved, extensions strong, no depth limit | -15.2 +/- 8.0, -6.0 +/- 8.0, -4.1 +/- 8.7; margins and extensions together -22.0 +/- 15.3 (100,000 nodes, 3,976 games) | rejected |
| A new search written as a whole, first author (`search/v2a` `7bb804a`) | +42.6 +/- 19.5 at 20,000 nodes, +28.7 +/- 19.4 at 100,000, **-0.1 +/- 4.9** node clock 10+0.1 (4,000 games) | rejected as it stood |
| A new search written as a whole, second author (`search/v2b` `96f4552`) | +86.0 +/- 16.4 at 20,000 nodes, +56.8 +/- 16.1 at 100,000, **+7.4 +/- 5.0** node clock 10+0.1 at 0.849 of main's speed (4,000 games, H1); +11.3 +/- 8.0 at 60+0.6 (1,358 of 2,000 games, cancelled undecided) | superseded by the next row |
| The same search, second structure (`search/v2b-next` `85449bd`): reverse futility repaired, no margin with a flat ceiling | +66.8 +/- 17.0 at 100,000 nodes (500 games), **+19.8 +/- 5.0** node clock 10+0.1 at 0.84 of main's speed (4,000 games, H1) | adopted with the bundle below |
| A search with one budget and one sum, sixteen groups (`search/v5a`) | -9.0 +/- 15.2 with eight groups on, untuned (500 games); in one factorial at 100,000 nodes no group tells itself from zero (1,097 pairs, +/- 8.2 each); its sum for leaving moves out on top of `search/v5b` -20.0 +/- 20.3 (296 games, stopped) | rejected: not shown, leaning negative |
| Two independent searches of half the nodes, the higher score decides a disagreement (`exp/two-heads`) | -72 (about +/- 19) at 400,000 nodes, 692 games, stopped as decided | rejected for one thread |
| What the work our rules save would win if it were free (`exp/free-work`) | moves left out **+49.3 +/- 9.3** at 400,000 charged nodes, the same work with its answers dropped **+16.0 +/- 9.9** (1,000 games each) | measured |
| Moves left out, called back by one sum of known facts (`search/called-back`, on `search/v5b`) | against main at 400,000 nodes, 1,000 games each: **-2.8 +/- 9.6** with the bar at the best twentieth, **+3.8 +/- 10.2** at the best tenth | rejected |
| In the old search: the singular question before the null move, multi-cut on the measured score (`test/sing-first`) | +19.3 [+3.8, +34.9] at 400,000 nodes (243 pairs), +2.1 +/- 5.1 node clock 10+0.1 (4,000 games, H0) | rejected |
| A singular search that leaves its node undisturbed (`test/sing-clean`), with multi-cut on its score and no repetition across a null move | -3.4 +/- 6.7, node clock 10+0.1 (2,170 of 4,000 games, cancelled undecided) | not taken, closed: its search is gone; `f_r2_singular_hash` and `f_r2_test_cutoffs` ask the same of the new one |
| ProbCut from depth 3 with a smaller margin (`test/probcut-main`) | +5.2 +/- 8.6, node clock 10+0.1 (1,408 of 4,000 games, cancelled undecided) | inconclusive; the new search has a ProbCut of its own |
| What the new search carries from move to move (`tune/v2b-base` `61261ce`), one thing emptied before every search: hash table, continuation histories, corrections | hash -30.0 +/- 9.7, continuation -9.0 +/- 9.8, corrections -13.2 +/- 9.1, node clock 10+0.1 (1,000 games each) | diagnosis: hash and corrections help, none of them is a fault |
| **Depth where it counts** (`test/depth-counts-on` `0c83c19`), five parts as one bundle in the new search | **+11.6 +/- 4.9** over `d81123d`, node clock 10+0.1 (4,000 games, H1); +11.4 [-0.1, +22.9] at 400,000 nodes (443 pairs) | adopted as the base of the next search (`tune/v3-base`) |
| **The new search with that bundle** (`tune/v3-base` `b0c4bb3`) against the old search, same network | **+31.0 +/- 6.5**, node clock 60+0.6, Hash 256 (2,000 games, H1), Ptnml [0, 104, 615, 280, 1], no time losses, at 0.85 of the old one's speed | adopted: main's search, not tuned yet |
| A first form of it: only more depth for late moves on or once on the principal variation, and first moves deeper (`exp/pv-bundle`, arm 2) | +1.4 [-12.8, +15.6] at 400,000 nodes (500 games), -7.8 +/- 7.0 node clock 10+0.1 (2,000 games, H0) | rejected |
| Less depth taken off late moves everywhere, to the median of fifteen engines, and three signals nobody else has removed (`test/plain-evidence-1`) | -9.0 +/- 5.0, node clock 10+0.1 (4,000 games, H0); -8.3 [-19.7, +3.2] at 400,000 nodes | rejected: off the principal variation the others' median is not a goal |
| As many plies given back, but the evaluation after the move and the child's bound still say to which moves (`test/plain-evidence-2` `e19b579`) | -11.0 +/- 5.9 against `tune/v3-base`, node clock 10+0.1 (2,678 of 4,000 games, stopped early at H0; about -9.8 without the lean), Ptnml [4, 299, 816, 218, 2], run 51188875833 | rejected, like the row above |
| A near miss is evidence (`exp/near-miss`): a second look at moves that only just failed, less malus for them, the closest kept in the hash table | the group -27.9 [-53.6, -2.4] at 400,000 nodes (100 pairs); the hash hint alone 0.0 [-10.7, +10.7] (450 pairs) | rejected |
| The new search (`tune/v3-A`) against the strongest other search with our network | -40.2 [-60.6, -20.0] at 400,000 nodes (139 pairs); before depth-counts -58.9 [-78.3, -39.8] on the same openings; difference +18.7 +/- 27.3 | measurement |
| Eighteen structural switches of the new search in one two-level design | 2,040 games at 300,000 nodes, +/- 7.6 each: spread of the effects 4.0, noise 3.9 | nothing to choose then; the first night's factorial answers some of them (see the record): recaptures +4.44 +/- 2.4, without the killer move +3.22 +/- 2.7 |
| Tracing single wrong moves of two good searches | meaningless changes repair 41 to 56 of 112 errors | only finds gross faults |
| Four rules of the new search that looked unsound, repaired together (`test/v2b-sound`): capture futility below alpha, exchange limit above zero, quiets skipped after one that attacks, a forced repetition below a draw | -4.4 +/- 4.9, node clock 10+0.1 (4,000 games, H0) | rejected; asked again one by one after two tunes, first night's factorial (+/- 2.4 each, 11,620 pairs, 20+0.2, 168 switches): `f_x_cfut_floor` -0.01, `f_x_see_floor` -1.21, `f_x_fut_attack` +0.22. Closed: `test/four-cfut_floor`, `test/four-see_floor` and `test/four-fut_attack` need no match; the fourth, the repetition, is in `main` as a repair (`78e9adb`) |
| `search/v2a` without depth limits on pruning (`test/v2a-uncapped`), four changes at once | -50.8 [-79.5, -22.8] at 400,000 nodes (93 pairs) | rejected as a package; the parts not known |
| Hash table under pressure | nodes to a fixed depth x0.97 to x0.99, within error | nothing to gain (offline) |
| How good our move ordering is, and what each history adds (counted, no games) | the first quiet tried is a good one in 57.6% of nodes, random order 12.8%; the best weights fitted to the same tables save 0.08 of 1.79 bad moves; slower tables save nothing | nothing to gain (offline) |
| What the histories are taught, and one reading for three uses (`exp/hist-teach`, `exp/hist-weights`) | lessons that follow the error of the tables: 0.31 +/- 0.04 fewer of 2.64 bad quiets beside the search, in games +0.2 +/- 7.4 at 400,000 nodes (1,952 games) | teaching not taken, closed: `f_x_surprise` +0.47 +/- 2.4 and `f_x_praise` -0.36 +/- 2.4 in the first night's factorial; 13 neutral weights wait for the next SPSA |
| What the last move left behind: a history by its man and the square it left (`f_h_origin`), and quiets that answer it first (`f_h_answer`) | the history puts 0.02 to 0.04 more bad quiets before the first good one at equal spread, and its own trees are 0.34 +/- 0.27 ply shallower; the answers save 0.07 of 1.93, in games **-3.8 +/- 11.5** at 100,000 nodes (1,000 games) | history rejected without games; answers not shown |
| The lines that decide: how deep the principal variation is, and where it breaks (`exp/main-line`) | the line is 2.7 plies longer than the printed depth; one or two plies more where the next iteration will leave it show the turn no more often than repeating the iteration; plies moved from settled to shaky places: +0.4 +/- 7.1 at 400,000 nodes (2,000 games) | not taken, closed but for `f_m_young`: first night's factorial `f_x_line_taken` +0.08 +/- 2.4, `f_x_line_alone` -3.56 +/- 3.5, `f_x_line_far` +0.51 +/- 3.4, `f_m_stood` -2.85 +/- 3.4, `f_m_young` +1.93 +/- 3.4 |
| Seven rules of the search that stood too close to other engines, deleted together (`fix/own-rules` `b28f9a2`): time for a falling score, bonus for an unanswered quiet, depth of ProbCut, lesson after a second look, one ply for the hash move, the worst quiets after losing captures, the thread vote | **-15.3 +/- 4.9** against 0.3.0, 10+0.1 (4,000 games in full, Ptnml [7, 477, 1203, 311, 2]) | taken in all the same: they were not our own |
| Moves left out by the hope of the node instead of the look of the move (`test/look` `858b5dd`), all rules for skipping moves rebuilt as one group, untuned | **-3.2 +/- 5.8** node clock 10+0.1 (3,087 games, H0), with 7% more nodes a second credited to it | rejected |
| Losing captures before the worst quiets, asked anew (3.4M drawn lots) | no split saves nodes; +0.9 [-9.6, +11.5] at 25,000 nodes (1,476 games) | no rule |
| Reverse futility that asks less lead of a move its parent spared (`exp/v4-own-A`) | **-76.5 +/- 5.5** node clock 10+0.1 (4,000 games) | rejected |
| A node that can repeat is worth at least the draw, and leaves no false bound in the hash table (`fix/reading-2` `2e9ffb5`, `f15f395`) | counted in positions from games that ended by repetition, depth 11: the score was wrong at 66 of 1,306 such nodes of the search and 168 of 474 of quiescence, by 83 and 34 centipawns on average; of 89 stored bounds 11% were more than 100 centipawns too low, of 30 controls none | fixed, in `main` (`78e9adb`, `1355fb6`): a repair of counted faults, no strength claimed. `test/drawfloor2` need not play; if it does, then as a simplification (`-10 0`) |
| `f_upset`: a quiet move that nothing answers, where an answer was expected, earns by its place in the list | **+7.2 +/- 5.5**, node clock 10+0.1 (3,390 games, stopped early at H1; about +6.2 without the lean); +19.8 [+12.1, +27.6] at 25,000 nodes (2,756 games), 3.8% slower | adopted for 0.3.1 (`exp/unanswered` `e6a45c2`); without it -3.78 +/- 2.4 in the first night's factorial (`f_z_upset`): it stays |
| ... with 1,080 more at depth 1 and 2 | +0.7 [-5.6, +7.0] against `f_upset` at 25,000 nodes (4,000 games) | rejected |
| `f_hands`: several threads play the move most of them stand by | +1.4 +/- 4.8 with 4 threads, real clock 10+0.1 (4,000 games); by long searches +0.10 [0.00, +0.19] percent of winning chances a disagreement | rejected: too small to see, the main thread's move stays |
| The size of the correction no longer read as doubt: `eff_doubt`, `fut_doubt`, `se_doubt`, `rfp_doubt` at 0 (`test/no-doubt`) | -5.2 +/- 4.9, node clock 10+0.1, asked as a simplification (4,000 games) | rejected, closed: the four constants stay. First night's factorial (11,620 pairs, 20+0.2, 168 switches): margins without it (`f_z_doubt_margin`) **-8.02 +/- 2.4**, reductions without it (`f_z_doubt_depth`) -1.66 +/- 2.4 |
| The count of cutoffs starts anew at the root (`2de839d`) | -0.3 +/- 5.0, node clock 10+0.1 (4,000 games) | adopted as a repair, neutral |
| A quiet hash move tried first in quiescence (`exp/v4-own-C`) | **-2.4 +/- 4.9**, node clock 10+0.1 (3,876 games, stopped early at H0; about -1.6 without the lean) | rejected, closed: `f_x_qs_hash` **-0.04 +/- 2.4** in the first night's factorial |
| 0.3.0 without its rule for the worst quiet moves (`test/drop-worst`) | **-0.9 +/- 7.0**, 10+0.1 with the same nodes per millisecond for both (2,000 games) | a measurement: the rule carried nothing we can see |
| 0.3.0 without its second lesson after a second look (`test/drop-second`) | **-4.0 +/- 6.8**, node clock 10+0.1 (2,000 games) | a measurement: nothing shown |
| 0.3.0 without the depth rule of its ProbCut (`test/drop-probcut`) | **-1.6 +/- 6.7**, 10+0.1 with the same nodes per millisecond for both (2,000 games) | a measurement: nothing shown |
| The static evaluation corrected by how the node was reached: place and kind of the last four moves, their history, reduction, losses, checks, null moves (offline, 60,000 nodes) | beyond score, window, node type and what can be won at once it takes +0.9% +/- 0.7 off the squared error near the window (needed: 3%), nothing where nothing can be won; a constant for the mover does not mend verdicts either | rejected before games |
| The evaluation of a node leans towards what the network said one and two plies earlier on the path (`path_one` 36, `path_two` 24 in 1/128, each difference capped at 40; `exp/path-mean`, 2026-12-24) | +6.0 +/- 7.3 (3,000 games, 25,000 nodes); leaning away (-36, cap 120) -26 +/- 13 (1,002 games, stopped). On played lines the mean of three looks takes 13.7% off the error, inside our tree 0.5% +/- 0.3: moves in the tree are mostly bad ones | not taken, closed: `f_x_path`, the same rule with the same numbers, **+0.41 +/- 2.4** in the first night's factorial (11,620 pairs, 20+0.2, 168 switches); the fourth tune set its two weights to 15 and -1, and with these it is in 0.3.1 |
| A lead fades faster where nothing happens, by the counter of quiet moves and the men (`f_t5_quiet_fade`, `rules/night-five`, 2026-12-26) | counted on 83,000 own games: after 20 to 29 quiet half-moves a lead is worth 0.75 to 0.9 of itself, `fade` leaves 0.94; right after the run ends all of it. No games yet | open: in round five |
| What the memories of quiet moves say: praise and blame by pawn structure, the lessons of the evaluation, the from-to table above and below zero (`f_t5_*`, `rules/night-five`, 2026-12-26) | counted, 72,000 nodes: the sum of the memories errs 0.9 to 2.5% less about which of two quiets is good with each of three rules; the network's bare answer as teacher errs more (+0.08, +0.16%). No games yet | open: in round five; the bare answer rejected (offline) |
| A seventh correction table asked only by which pieces are left, kept from move to move (offline, `count/trade-memory`, 2026-12-26) | beyond a constant for the side to move it takes 0.2 to 0.4% (+/- 0.3 to 0.7) off the error the six tables leave, -0.6% +/- 0.5 in endings with unequal pieces; dead under 0.7% | rejected (offline) |
| A constant for the side on move, added where a node holds its evaluation against the window (`on_move`, `rules/on-move`, 2026-12-26) | nodes of the tree are worth 20 centipawns more to the side on move than their evaluation says, 10 to 18 where nothing hangs and no check is at hand; at equal nodes 3 to 10 change nothing, 15 and more do harm. No games | open: default 0, for the next tune |
| A second result for each position in the hash table (`exp/long-think-beside` `7283c44`) | **-4.3 +/- 7.2** at 400,000 nodes a move (2,000 games), 3 to 4% slower, though 0.67 +/- 0.12 ply deeper at equal nodes | rejected |
| Kept results against new searches of the same node (62,257 lost answers, judged by a third search) | kept wrong 33.0%, new 34.8%, -1.8 +/- 4.1; kept right in 60% of the cases where they differ, whatever their age | a measurement: no reason to trust old entries less |
| Our search without one of its parts, at 20,000, 100,000 and 500,000 nodes a move (2026-12-26) | leaving quiets out by count is worth +54, +34, +18 +/- 12; 19 other parts stay level within 15 Elo (20,237 games) | a measurement |
| Thirteen changes for long searches, played at three sizes: none wins (`rules/deep-search`, 2026-12-26) | between -6 and +5 Elo at 500,000 nodes a move, +/- 7 to 11 each | rejected |
| The third night: 158 rules, eight chosen (`rules/clean-three`, 2026-12-26) | the eight as one set against 0.3.2: **-2.3 +/- 6.3**, real clock 60+0.6 (2,000 games, Ptnml [0, 178, 657, 165, 0]), at 0.925 of the speed; promised +9 | rejected as a set |
| The fourth night: 93 rules, twenty of them at 60+0.6 (`rules/night-four`, 2026-12-26) | three carry it: `f_u4_last_word` +4.2 +/- 2.4, `f_h3_out` +4.1 +/- 1.6, `f_i4_close_call` +3.3 +/- 2.1 before their cost; from 20+0.2 to 60+0.6 the twenty lose 0.95 +/- 0.75 each | six rules adopted for 0.3.3 |
| The fifth night: 31 rules, every game at 60+0.6 (`rules/night-five-mega`, 2026-12-27) | `f_h3_out` +4.8, `f_u4_last_word` +2.9, `f_i4_close_call` +2.2, each +/- 2.0 before their cost; the other 28 between -2.7 and +2.4 | the three stay in 0.3.3; 11 undecided, 14 rejected |
| With a settled best move the next depth is left out (`rules/stairs`, 2026-12-26) | +1.7 +/- 4.7, node clock 10+0.1 (4,000 games, Ptnml [6, 358, 1248, 386, 2]), 2.4% of speed charged | inconclusive, not taken |
| Rules for what a long search has and a short one has not (`f_k6_*`, `rules/six-long`, 2026-12-27) | three of them reach a depth with 0.73 [0.63, 0.84] of the nodes at a million nodes a move; no games that say anything | open: 1,000 pairs at 60+0.6 |
| The whole search of 0.3.3 read once for faults (`rules/six-faults`, 2026-12-27) | nothing that can lose a game; two small faults behind switches, -7.4 +/- 16.1 at 400,000 nodes (280 games); undoing a rule buys about the same whichever is asked | open: the two go into a round of the factorial |
| What moves with the length of a search, 1 to 60 million nodes, with the mistakes of nine rules (18 positions, 2026-12-25) | wrong cuts among moves left out 1.30, 1.55, 1.53% at depth 1 to 3, 0.51, 0.54, 0.54% at 4 to 6; tables fill, their sums stand still | a measurement: no fault that grows with thinking time |
| `f_told`: the test of the hash move against the others is not asked again while its last answer, "not alone", still holds | nodes to depth 18 x0.950 +/- 0.023 (840 positions); no match | open: plays in the second night's factorial (`rules/night-two` `fb12c4d`) |
| The factorial of 170 rules: the 36 it chose, played as one set (`next/0.3.1-w`) | **+15.2 +/- 7.9**, node clock 60+0.6, Hash 256 (1,258 games, stopped early at H1; about +14.0 without the lean), Ptnml [0, 80, 414, 135, 0]; promised +29 (-5 to +64) and +17 +/- 13 | adopted with the 25 weights, 0.3.1 |
| The fourth tune: its 25 weights and the 36 rules together, against main with neither (`next/0.3.1-w-terms`) | **+17.1 +/- 7.7**, node clock 60+0.6, Hash 256 (1,060 games, stopped early at H1; about +16.2 without the lean), Ptnml [0, 48, 382, 100, 0] | adopted, 0.3.1 |
| The finished 0.3.1 against 0.3.0 (`release/0.3.1` `d650006`) | **+32.8 +/- 6.3**, node clock 60+0.6, Hash 256 (2,040 games in full), Ptnml [0, 96, 636, 288, 0]; forecast +30 (+18 to +42) | adopted: it is version 0.3.1 |
| Six rules of the second night's factorial: as one set against 0.3.1 (`tune/mega`) | **+5.2 +/- 6.5**, node clock 60+0.6, Hash 256, book v5 (2,000 games, Ptnml [0, 169, 632, 199, 0]); with a shorter match of the same +4.9 +/- 5.7 | adopted for 0.3.2 |
| The fifth tune: 54 numbers after the 36 rules (`tune/five-final`) | **+8.3 +/- 6.5**, node clock 60+0.6, Hash 256, book v5 (2,000 games, Ptnml [0, 157, 638, 205, 0]) | adopted for 0.3.2 |
| A null-move cut checked only where a squeeze is possible (`rules/null-own`) | wrong verdicts on 73 squeezes of our own 298 of 1,314, with today's check 640; +0.6 [-7.0, +8.2] against it at 15,000 nodes a move (300 pairs) | open: waits for its match at 60+0.6, bounds -10 to 0 |
| Round three: thirty rules beside the network, at the root and for the clock (`rules/three-eval`, `rules/three-root`) | each from a count in our own games; ten of 31 mended before the first game, one withdrawn; no games that say anything | open: the third night's factorial |
| Rules of their own for positions with few men (`f_e4_*`, `experiment/endings`) | a turn with 3 to 14 men loses 0.04 points of a hundred against 30 times the nodes, one with more men 0.84; nine rules together **-23 +/- 16** at 30,000 nodes a move from starts with few men (288 games) | rejected before any clock match |

### Moves are left out only while the evaluation holds what it promises (`search/v5b`)

- Date: 2026-12-24. Alex's agent (SearchV5B).
- What and why: every rule that leaves a move out does so on the word of the
  evaluation, and none asked whether that word still held at the node. With a
  piece hanging, two quiet moves that do not save it were tried, the rest left
  out as late or for a bad history, and the node reported that nothing works.
  Seen by a count: on 9,901 leaves of our own searches two plies (127 nodes)
  were further from a 30,000-node search than one ply (42 nodes), squared error
  208 against 158 in percent of winning chance, and three plies no better, 163.
- The rule: the centipawns by which the best move searched so far falls short of
  the evaluation let more late quiets be tried (as many again for every 25, at
  most eight times as many) and excuse a bad history (200 a centipawn). Three
  constants: `unseen_count`, `unseen_most`, `unseen_hist`.
- Measured, `ed7fbdd` (bench 1328882) against `main` 751c766 (bench 1389273),
  own network on both sides, book v4:

  | Condition | Games | Elo | Ptnml |
  |---|---|---|---|
  | 50,000 nodes a move, caelestia and vivien | 994 | +14.8 +/- 12.3 | [8, 102, 238, 132, 14] |
  | 100,000 nodes, the same | 961 | +2.2 +/- 11.7 | [9, 100, 250, 114, 5] |
  | 400,000 nodes, second lane | 1,500 | +10.2 +/- 8.3 | [4, 133, 430, 181, 2] |
  | node clock 10+0.1, second lane | 4,000 | **+3.8 +/- 4.9** | [4, 379, 1193, 417, 7] |

  Whole games run 1.5% faster than `main`'s. No time losses. The first two were
  ended by hand, not at a bound.
- Predicted: +20 at 50,000 nodes.
- The short exam misled in size: 23 to 29% less squared error at 100 to 3,000
  nodes, -2 +/- 5% at 131,000 (ExamLab), which agrees with the games.
- 457 judged mistakes of ours (RuleLosses): the build repeats 175 of them, `main`
  187, two changes without meaning 172 and 181. It mends none that chance does not.
- Which rule did the harm, each loosened alone at depth 2: the count of late
  quiets (-19% error), bad history (-10%), the others 2 to 4%; at depth 5 to 7 bad
  history (-15 to -18%).
- What a node writes that failed with moves left out was tried in the same exam:
  a ply less in the hash table, no lesson for the corrections, none for the move
  before it, a score nearer the evaluation. All within 3% or worse.
- Verdict: adopted for 0.3.2, for its speed, as `f_promise`. Probably a small gain, not
  proven: beside the other rules it read -0.13 +/- 1.7 ("Six rules of the second night's
  factorial").
- Code: `search/v5b` (`d4853eb` adds the same for evasions), `rules/promise`; the
  exam and the counts `exp/leaf-exam`.

### Care for the opponent's resources (`care_*`, `exp/leaf-exam`)

- Date: 2026-12-24. Alex's agent (SearchV5B).
- What and why: where a 100,000-node search chose wrongly (62 of 352 positions,
  judged with 4,000,000 nodes), the move played had been overrated by 4.2% of
  winning chance and the better one stood where it was expected. So what speaks
  for the side that thinks was to be proved with more depth and wider margins,
  what speaks against it believed cheaply.
- The count shows less than it seems to: the greatest of 25 noisy scores is
  overrated by as much when the noise has no direction (simulated).
- Measured: all levers one way against the other way at 50,000 nodes -10.6 +/- 19.3
  (394 games, stopped by hand). Each by itself in 1,103 pairs of a factorial at
  50,000 nodes, Elo a step: depth of late moves (400/1024 ply) -1.1 +/- 6.8,
  reverse futility (20%) -2.2 +/- 6.8, null move (600/1024 ply) -4.4 +/- 6.8,
  futility (25 cp) +0.5 +/- 7.0, the root's other moves (800/1024) +2.4 +/- 7.0,
  the line against the rest (300/1024) +2.2 +/- 6.8.
- Verdict: rejected.
- Also counted that day and not built: the mean of the last two or three
  iterations' scores is no nearer the truth (their best weights take off 2 to 4%
  of the error); what the search knows of a leaf's ancestors takes 1% off its
  squared error.

### A second result for each position in the hash table (`exp/long-think-beside`)

- Date: 2026-12-24. Alex's agent. The author had read no other engine's source;
  a table of counts of a foreign search beside ours had come before its eyes, and
  nothing here is taken from it.
- What and why: the table keeps one result a position, and a question with
  another window or depth writes over it. A table that forgets nothing was run
  beside ours (only counted, never asked by the search). The share of all nodes
  that lie below a node it could have answered, on moves of our own games with
  tables carried over, grows with thinking time and is no matter of size:

  | Nodes a move, Hash | Share it would have saved | of it: entry pushed out |
  |---|---|---|
  | 100,000, 64 MB | 11.8% | 0.0% |
  | 400,000, 64 MB | 14.2% | 0.05% |
  | 1,600,000, 64 MB | 17 to 18% | 1.0% |
  | 1,250,000, 16 MB (as crowded as 20 million in 256 MB) | 20.8% | 3.5% |

- Built: a result that is written over or refused, and that the one kept does not
  cover, goes into a second slot of the same bucket and may cut there. No rule
  of pruning or reduction changes.
- Counted at equal nodes: the share falls to 6.4% at 400,000 nodes, and the
  search gets 0.67 +/- 0.12 ply deeper (903 moves); an earlier form of the rule
  0.88 +/- 0.14 at 1,600,000; 0.49 +/- 0.14 in the crowded table.
- Predicted before the first game: +8 (0 to +14).
- Result: `7283c44` against `next/0.3.1-b` `1a0667a`, 400,000 nodes a move, Hash
  64, v4: **-4.34 +/- 7.20**, 2,000 games in full, Ptnml [2, 227, 568, 200, 3].
  The line had been an upper end under +5 over this match and one on nimue; the
  first alone gave +2.9, and the second was not played, nor a match on a clock.
- Speed in those games: 0.970 and 0.972 of the base on two ARM machines, 0.960
  to 0.965 on eight Intel ones.
- Reading: two thirds of a ply of printed depth bought nothing we can see. The
  answers it saves lie at contested nodes, where any single answer is wrong a
  third of the time (next record). Not tested: that asking again gives a partly
  independent answer, so that mistakes do not last from iteration to iteration.
- Verdict: rejected.
- What would reopen it: a reason, shown by games, why the saved work was needed.
  Not more depth.
- Code: `exp/long-think-beside`; the counts on `exp/long-think-count`.

### Kept results against new searches of the same node

- Date: 2026-12-24. Alex's agent. Build `next/0.3.1-trial` `753ecf4`.
- What and why: is an old result worse than a new one, so that the table should
  trust old entries less the longer the search runs?
- Measured: 17 of our own games (the last ones cut short), 400,000 nodes a move,
  tables carried over. Where the table had lost an answer it once held (62,257
  sampled cases) and where it cut as usual (69,235), one copy of the process
  searched the node anew at the depth asked with all tables as they were, and
  one judged it two plies deeper with empty tables and histories.

  | | Kept wrong | New wrong | Difference | They differ in | Kept right there |
  |---|---|---|---|---|---|
  | Lost answers | 33.0% | 34.8% | -1.8 +/- 4.1 | 20,299 | 60% |
  | Cuts as played | 13.8% | 13.7% | +0.1 +/- 0.3 | 577 | 47% |

- By age: found in the same search, one, two, or three and more searches ago, the
  kept answer is right in 56 to 61% of the disagreements. Four plies and more
  deeper than asked it is wrong in 41.4% against 36.2%, +5.2 +/- 8.0: not shown.
- Predicted: 45% right in the disagreements; 50% or more was to clear the age
  and origin of an entry. It did.
- All work done twice, as shares of all nodes (they overlap), on the same 391
  moves of 8 games, Hash 64:

  | Answer known before | 1,600,000 nodes | 6,400,000 nodes |
  |---|---|---|
  | Stored results the table has lost | 20.2% | 23.4% |
  | of these: entry pushed out | 0.4% | 2.7% |
  | Cuts by the null move or by several moves, which nobody stores | 12.8% | 14.0% |
  | Singular tests | 5.0% | 5.5% |
  | Quiescence | 1.2% | 2.6% |
  | A node known at the lower depth it is given, not at the one asked | 0.8% | 1.2% |
  | ProbCut | 0.1% | 0.2% |

  With those cuts stored as well the search got 0.76 +/- 0.12 ply deeper than the
  base at 400,000 nodes, against 0.67 without them. That was not played.
- Limits: the judge shares our network and our rules, so an error common to all
  three does not show.
- Verdict: a measurement. No reason to trust old entries less.
- Code: `exp/long-think-count` (`LT_ASK`).

### What moves with the length of a search, and whether it hurts (2026-12-25)

- Date: 2026-12-25. Alex's agent (LongGame). Main `cc6796c`, one thread.
- What and why: we lose 13.5 Elo to the five strongest engines from 10+0.1 to
  60+0.6 ("The five strongest at two clocks"). Does a part of the search get
  worse the longer it runs, or the longer a game lasts?
- Counted: 18 positions of our own games, one search of 60,000,000 nodes each,
  every quantity by plies left and by nodes spent. In three stretches cuts of
  nine rules were drawn by lot and searched without the rule in a copy of the
  process; "sure" is still wrong a ply deeper. 95%, positions redrawn. Moves left
  out: by count, futility, history and exchange, captures by futility. Nodes left
  early: reverse futility, razoring, null move, several cutting moves.

  | Sure mistakes, share of the cuts and number a million nodes | 0.5-1M | 5-10M | 40-60M |
  |---|---|---|---|
  | moves left out, depth 1-3 | 1.30% [0.73, 1.88], 2,429 | 1.55% [0.79, 2.33], 2,683 | 1.53% [0.96, 2.24], 2,608 |
  | depth 4-6 | 0.51% [0.18, 0.91], 815 | 0.54% [0.21, 0.89], 797 | 0.54% [0.23, 0.93], 779 |
  | depth 7 and more | 0.33% [0.11, 0.59], 286 | 0.14% [0.01, 0.39], 136 | 0.15% [0.01, 0.42], 159 |
  | nodes left early, depth 1-3 | 1.59% [0.57, 2.51], 5,113 | 1.78% [0.64, 2.76], 5,620 | 2.11% [0.91, 3.33], 6,510 |
  | depth 4-6 | 0.24% [0.07, 0.45], 123 | 0.64% [0.20, 1.21], 359 | 0.50% [0.17, 0.90], 280 |
  | depth 7 and more | 0.27% [0.11, 0.46], 77 | 0.13% [0.02, 0.29], 43 | 0.08% [0.01, 0.18], 28 |

- What does move, at 1M, 10M and 60M nodes: nodes marked as once on a principal
  variation 4.0, 1.4, 0.4% (depth 10 to 13); quiets left out by history at depth
  10 to 13 3.0, 7.4, 12.3%, at all depths 27.9, 27.8, 28.6%; captures left out
  only for their history 16.8, 19.6, 21.4%, with 1.4, 1.1, 1.6% of them wrong at
  depth 1 to 3 (12 positions); mean correction
  14.5, 18.9, 23.3 centipawns, with 75, 74, 73% of the squared error left. The
  from-to history sinks, the other four tables rise, their sum stands still:
  late moves are spared 3.85, 3.88, 3.88 plies.
- The pruning by history at depth 10 to 13 is the one rule shown to err more,
  0.9, 6.2 and 12.5 a million nodes (0.04 [0.00, 0.10], 0.11 [0.04, 0.18] and 0.13%
  [0.04, 0.24] of its cuts, 24 positions, about 8,000 cases a stretch). They are
  few, and one costs 5,051, 1,650 and 1,220 nodes to avoid, where the reduced
  looks we do make find a good move for 702 to 1,006. So it still prunes rightly
  at 60M nodes.
- Hash table ten times too small (32 MB against 512 MB, 40,000,000 nodes, 16
  positions): x0.97 [0.80, 1.18] nodes to the same depth.
- Correction tables of 262,144 slots learning beside ours leave 0.8% less
  squared error at 1M nodes and 1.1% at 60M; not worth a match. 8,192 slots are
  not faster (0 to 6% more cycles a node, three positions).
- In a game the tables are not emptied, so after ten moves at 10+0.1 they have
  already seen three million nodes.
- Two readings died with more cases: a high history reading "loses its meaning"
  (two endgames among six positions), futility of captures "errs eight times as
  often" (300 cases a cell; flat with 3,000).
- Limits: the judge is our own search with our own network. A rise of a half at
  depth 1 to 3 would not show for certain. Endgames, where the continuation
  tables do climb, were not judged apart. What the thinning of the marks costs
  is open.
- Verdict: a measurement. No fault that grows with the length of a search was
  found, and nothing repaired.
- Code: `exp/long-drift-count`; `exp/fresh-tables` (`f_fresh`, off) empties the
  tables before every move, to ask the same question in games.

### Our search without one of its parts, at 20,000, 100,000 and 500,000 nodes a move (2026-12-26)

- Date: 2026-12-26. Alex's agent (DeepSearch). `next/0.3.3` `f9c007d`, one thread, Hash 32, book v5.
- What and why: our search gains less from more nodes than two other searches with our
  networks do. Which part of ours stops paying? Each side went without any of 20 parts
  with a chance of one in four, and had any of five new forms with one half; both games of a
  pair had the same opening and the same draw. Logistic fit, errors by pairs, no speed charged.
  A part's worth here is its worth beside a search that lacks a quarter of the others.
- Measured: 7,627, 9,183 and 3,427 games. Elo, 95%; "change" from the first size to the last.

  | Part | 20,000 | 100,000 | 500,000 | change |
  |---|---|---|---|---|
  | **quiets left out by count** | **+54 +/- 9** | **+34 +/- 8** | **+18 +/- 12** | **-36 +/- 15** |
  | test of the hash move against the others | +54 +/- 9 | +56 +/- 8 | +68 +/- 13 | +14 +/- 15 |
  | .. its second and third ply | +24 +/- 9 | +16 +/- 8 | +14 +/- 12 | -10 +/- 15 |
  | .. its shortening | +5 +/- 8 | +8 +/- 8 | +9 +/- 12 | +4 +/- 15 |
  | .. several moves cut | +8 +/- 8 | +8 +/- 8 | +6 +/- 12 | -2 +/- 15 |
  | hash table kept from move to move | +53 +/- 9 | +38 +/- 8 | +43 +/- 12 | -10 +/- 15 |
  | move histories kept | +37 +/- 9 | +21 +/- 8 | +23 +/- 12 | -15 +/- 15 |
  | corrections kept | +11 +/- 9 | +12 +/- 8 | +17 +/- 12 | +6 +/- 15 |
  | corrections | +30 +/- 9 | +39 +/- 8 | +47 +/- 12 | +17 +/- 15 |
  | history in the depth of a look | +23 +/- 8 | +21 +/- 8 | +14 +/- 13 | -9 +/- 15 |
  | quiets left out by history | +13 +/- 8 | +8 +/- 8 | +15 +/- 12 | +2 +/- 15 |
  | null move | +7 +/- 9 | +16 +/- 8 | +11 +/- 13 | +5 +/- 15 |
  | marks of former main lines | +15 +/- 8 | +5 +/- 8 | +8 +/- 12 | -7 +/- 15 |
  | root window of 6 and not 24 | 0 +/- 9 | +11 +/- 8 | +16 +/- 12 | +15 +/- 15 |
  | late looks as today, not 0.4 ply deeper | 0 +/- 8 | +4 +/- 8 | +13 +/- 12 | +13 +/- 15 |
  | ProbCut | -3 +/- 9 | +5 +/- 8 | +6 +/- 12 | +9 +/- 15 |
  | a ply less without a hash move | +8 +/- 8 | -14 +/- 8 | +2 +/- 13 | -6 +/- 15 |
  | a ply less for a calm lead | -8 +/- 9 | -1 +/- 8 | -6 +/- 12 | +1 +/- 15 |
  | a ply more or less after the fact | +1 +/- 9 | +5 +/- 8 | +4 +/- 13 | +3 +/- 16 |
  | the second look's own depth | -1 +/- 9 | +3 +/- 8 | +3 +/- 12 | +3 +/- 14 |

- Result: the worth of leaving quiets out by their number falls with the nodes, at both steps
  and by 4.8 errors, the only one of 20 that is clear of chance. All others stay level within
  15 Elo. ProbCut, the two plies less, the ply after the fact and the second look's own depth
  show no worth at any size.
- Beside it: with the rule off altogether the same depth costs x1.11 [1.05, 1.18] the nodes at
  100,000, 1.12 [1.03, 1.21] at 500,000, 1.25 [1.10, 1.42] at 2.5 million. With its limit only
  opened wide another count of the day finds 0.44, 0.21, 0.04 and 0.02 doublings at 12,000,
  49,000, 159,000 and 447,000 nodes (+/- 0.08). So what the count still wins in long searches
  may lie in answers it keeps from being false; that is a guess.
- What misled us: after a quarter of the games "quiets left out by history" led the list with
  +23 +/- 17 and was gone at the end. And the sign of the added forms was read the wrong way
  round for an hour, until one of them came out absurd: check a fit by the plain score of the
  side that has a change.
- Verdict: a measurement. No change that uses it has been found (next record).
- Code: `bench/deep-parts` (`duel`, workflow, never to be merged). A trap: most values that
  switch a part off lie outside the bounds of `src/params.rs`, and `setoption` clamps to them.

### Thirteen changes for long searches, played at three sizes: none wins (`rules/deep-search`, 2026-12-26)

- Date: 2026-12-26. Alex's agent (DeepSearch). Base and way of playing as in the record above.
- What and why: forms that act more with depth or nodes, from counts at 20,000 to 8 million
  nodes a move on own positions. A further ply costs x1.67 the nodes at 20,000 and x1.28 at 8
  million; the hash move stands alone in 61% of its tests at depth 10 to 12 at 20,000 nodes and in 36% at
  2 million; marks of former main lines cover 31% and 10% there; a second look that was made a
  ply shallower is wrong in 21 to 24% of the cases, and the ply mends 3 to 5 times as
  much for its nodes as a ply for first moves.
- Measured, Elo, 95%, each change on with one half. First block beside parts left out (games as
  above), second block alone (9,920, 4,868 and 3,992 games):

  | Change | 20,000 | 100,000 | 500,000 |
  |---|---|---|---|
  | `f_d5_stride`: iterations two plies apart once a ply costs under x1.4 | +6 +/- 7 | +2 +/- 7 | -1 +/- 10 |
  | `f_d5_capture_level`: captures' history against its running mean | -5 +/- 7 | -3 +/- 7 | -3 +/- 11 |
  | `f_d5_bar`: the margin of the hash move's test flat from depth 12 | -1 +/- 7 | -2 +/- 7 | +5 +/- 10 |
  | `f_d5_contested`: the mark also for nodes whose table score lies at the window | +3 +/- 8 | 0 +/- 7 | 0 +/- 10 |
  | `f_d5_second`: from depth 7 no shorter second look for a close first one | -4 +/- 7 | -6 +/- 8 | -4 +/- 11 |
  | three tenths more quiets let in by count (`lmp_mul` 191) | **-22 +/- 6** | -3 +/- 7 | -5 +/- 8 |
  | `f_d5_count`: that count grows by 1/16 for each iteration past the sixteenth | +5 +/- 6 | -4 +/- 7 | -1 +/- 7 |
  | late looks 0.4 ply shallower | 0 +/- 6 | -2 +/- 7 | 0 +/- 8 |
  | late looks half a ply shallower from depth 13 | -1 +/- 6 | -6 +/- 7 | -2 +/- 8 |
  | `hist_spare` 4500 | +6 +/- 6 | +3 +/- 7 | -5 +/- 7 |
  | history half as loud again in the depth of looks from depth 10 | +4 +/- 6 | -5 +/- 7 | +3 +/- 7 |
  | corrections a fifth louder | -3 +/- 6 | +4 +/- 7 | -2 +/- 7 |
  | the hash move tested for entries five plies behind too (`se_known` 5) | -3 +/- 6 | -1 +/- 7 | -6 +/- 8 |

- Result: none is above zero at 500,000 nodes. More quiets let in stop hurting as nodes
  grow (change +16 +/- 10), as the fading count says, but do not begin to win.
- Two lessons: a ply that mends the most answers at its node (`f_d5_second`, by the count
  three to five times the price elsewhere) wins nothing in games; and a quarter fewer nodes to the
  same depth (`f_d5_stride`, x0.76 at 500,000) is once more no strength.
- Safety, for whoever picks one up: sixteen level endings to depth 22, worst growth x2.7 alone,
  x4.2 in 16 mixes; no fault in 32 sets with assertions.
- Verdict: rejected. Not in the round of the same night.
- Code: `rules/deep-search` (six switches, off); `tune/deep-late` has two neutral constants,
  `eff_deep` and `hist_deep`, for a tune at a long clock.
- What would reopen it: a sign, by games at two sizes, of which quiets the count should
  not refuse. Not a count at the node alone.

### Constants that were set to keep something, and whether they still do (2026-12-25)

- What and why: `tm_travel` had grown old in one night (see "0.3.1 leaves a fifth of its
  clock"). Which other numbers were set to hold an average, a share or a unit, and
  no longer do?
- Measured: about 100 counters in copies of 0.3.1, of the fourth tune's build with the
  network of then, and of 0.3.0, on 320 positions of our own games, 400,000 and
  2,000,000 nodes, compared in pairs; one half to look, the other to check. No games.
- Result, moved:
  - `hist_spare` 4840 with `hist_prune`: 12.0% of the quiets asked are left out by history, before
    21.8% (fourth tune) and 25.6% (0.3.0). A bit under half of the fall is a real shift (17.5 to
    13.1% where both builds ask the same moves), the rest is that quiets past the
    move count are only asked if history praises them. 2700 brings the share back.
  - `asp_delta` 9: 22% of the root scores leave the first window, before 16 to 17%; 11 brings it
    back. Less sure: one half of one pair shows little, and a second count, made for
    the tune, reads 31.0% then and 32.9 +/- 3.5% now.
  - `se_trust` has no middle: on average it adds about 2 to `se_margin` 11.
- Fine: the middles of men and doubt, correction histories, plies given back,
  `improving`, the scale of the scores, `chances()`, `qs_fut`. Undecided: `SEE_VALUE` and
  `qs_victim`, where two ways to ask for the worth of a piece disagree.
- Verdict: a measurement. No start value is changed: the 36 rules won beside the present
  ones. The fifth tune holds `hist_spare` and `hist_prune` already and gets `asp_delta` and
  `se_margin`.

### A null-move cut checked only where a squeeze is possible (`rules/null-own`)

- Date: 2026-12-25. Damián's agent (NullAuthor), who had not seen the present
  check. One thread, the bundled network.
- Question: when is a cut by the null move wrong, above all in zugzwang, and
  which check is worth its nodes? Today a cut from depth 14 on is searched again
  at the reduced depth, with null moves forbidden for a share of the plies below.
- Counted: 122,794 null-move cuts in 51 games of self-play (20,000 to 200,000
  nodes a move), each node searched at its own depth without a null move. Wrong:
  0.50% of the cuts, by 30 centipawns or more 0.083%, squeezes of that size
  0.006%. They get rarer and smaller with depth: depth 12 and more is 7% of the
  cuts and holds 0.6% of the errors of 30 centipawns. Few moves that lose
  nothing is the best single sign of a squeeze; blocked pawns say nothing.
- The rule: the side to move has one piece beside its pawns, at most 12 moves
  that lose nothing in an exchange (`nmp_few`), and no pawn move among them. Then
  a move must beat beta too, at 75% of the depth (`nmp_look`), with this node cut
  neither by a pass nor by its evaluation. If none does, the node is searched in
  full. It asks at 3.6% of the right cuts and can reach at most 7% of the wrong
  ones and 32% of the squeezes of 30 centipawns.
- Checking a null-move cut by a real search is a known idea (Stockfish and
  others; Incipit also looks at the lone piece). When to ask, and how deep, comes
  from our own positions.
- Measured on 73 squeezes from our own searches (confirmed with 400,000 nodes a
  side, no null move): is the squeezed node judged rightly, depth 3 to 20? The
  same on `next/0.3.1-w` (`e300d6c`), where the cut is also kept in the hash table.

  | | wrong of 1,314 | still wrong at depth 20, of 73 | nodes to depth 11, 1,613 positions | bench |
  |---|---|---|---|---|
  | main, today's check | 640 | 14 | 0 | 1389273 |
  | main, this rule | **298** | 10 | +1.2 +/- 0.8% | 1378645 |
  | main, no check | 753 | 38 | -0.03 +/- 0.06% | 1389451 |
  | `-w`, today's check | 635 | 12 | 0 | 1438832 |
  | `-w`, this rule | **308** | 10 | +1.5 +/- 0.9% | 1447166 |
  | `-w`, no check | 729 | 36 | -0.09 +/- 0.12% | 1438827 |

  The verdicts move by about 10 with what the process searched before.
- One ply up nothing is gained: at the position before the squeezing move, depth 3
  to 12, 322 of 720 wrong with the rule, 327 without a check, 329 with today's.
- 57 puzzles, one move alone squeezing the other side: all solved within 500,000
  nodes with the rule, with today's check and with none. 84 positions two to seven
  plies earlier: the rule takes 1.17 [1.00, 1.36] times the nodes of no check.
- Matches, main, 15,000 nodes a move: +1.4 [-2.3, +5.1] against no check (500
  pairs from endings of our own games), +0.6 [-7.0, +8.2] against today's check (300
  pairs, book v4). They show no more than that nothing large happens, and do not
  charge for time. On `-w` no match was played.
- The hash table on `-w`: a refused cut stores nothing. An accepted one stores the
  pass's score, except in a possible squeeze, where the look, always deeper, has
  left its own entry. Storing the pass's score there too gave the same verdicts
  (303 against 308), but in 123,653 accepted cuts (the 73 squeezes as roots, depth
  18) such an entry answered 1,045 times above the bar that a move had reached, and
  30 times the check would have refused; in 500 endings (depth 13) 424 and 8 times
  of 84,342.
- Doubts: no gain in strength is shown, so no check at all remains defensible. The
  73 were collected with a limit of 12 such moves, so they cannot prove that
  limit; a harvest without one gave 12 squeezes, two of them above it, and there
  the rule errs in 18 of 216 verdicts, no check in 81, today's in 69; limits of 15
  and 20 were no better. Right and wrong come from our own deeper search. The Mac
  was loaded, so speed was not measured.
- What decides, and has not been played yet: a match of the rule against the check
  it replaces, on the search of 0.3.1 (`rules/null-own-terms` `7f593b7` against
  `8725d83`, bench 1369863 against 1368262), node clock 60+0.6, 2,000 games, bounds
  -10 to 0. If it passes, the same for no check (`f_null_check` 0, tune build
  only) against the rule; the switch goes with the answer.
- Verdict: open.
- Code: `rules/null-own` (`39fc339`) on main, `rules/null-own-w` (`3d1c419`) on
  `next/0.3.1-w`, `rules/null-own-terms` on `next/0.3.1-w-terms`.

### A null-move cut that confirmed itself (`fix/pass-confirms-itself`)

- Date: 2026-12-26. Damián's agent (NullAuthor), on the candidate for 0.3.2
  (`ac69f7b`). One thread, the bundled network. No games.
- What and why: from depth 14 on a cut by the null move is confirmed by a search
  at the reduced depth, with passing forbidden for its first plies. Since
  `null_told` (64) the hash table is told of such a cut, below depth 14, half the
  way up to the node's own depth. In the next iteration that entry is deep enough
  to answer the confirming search. The check checked nothing.
- The mend: where passing is forbidden no lower bound of the hash table cuts. A
  bound without a move alone is not enough: the table hands the move of an older
  entry on to the pass's, and a third of the pass's answers came with one (333 of
  893 in `bench 18`; with the rest refused, 505 of 505).
- Counted as for `rules/null-own`: 73 squeezes of our own, verdicts at depth 3 to
  20. The count moves by about 10 with what the process has searched before.

  | | wrong of 1,314 | of them from depth 14 on, of 511 | at depth 20, of 73 | of 216, the 12 without a limit | nodes to depth 11 | to depth 15 (323 positions) | mate after | bench |
  |---|---|---|---|---|---|---|---|---|
  | 0.3.1 (`b132dda`) | 666 | 185 | 18 | 89 | | | not in 6,000,000 | 1213486 |
  | `ac69f7b` | 779 | 266 | 37 | 97 | 0 | 0 | 1,337,517 | 1170925 |
  | `null_told` 1 | 670 | 159 | 12 | 84 | | | 1,265,987 | |
  | no bound without a move | 649 | 128 | 12 | 81 | +0.02 +/- 0.03% | +0.02 +/- 0.53% | 1,320,609 | 1166634 |
  | **no lower bound (taken)** | **643** | **122** | **11** | 83 | +0.02 +/- 0.02% | +0.25 +/- 0.72% | 2,237,873 | 1176235 |
  | not told deeper with one piece beside pawns | 674 | 164 | 13 | 84 | -0.28 +/- 0.66% | +0.31 +/- 2.29% | 1,200,338 | 1156265 |
  | not stored with one piece beside pawns | 647 | 132 | 13 | 81 | +0.02 +/- 0.73% | -0.40 +/- 2.34% | 1,125,686 | 1156434 |

  The mate is that of `8/8/p1p5/1p5p/1P5p/8/PPP2K1p/4R1rk w`. Its node count is one
  draw from a wide spread: with `null_told` at eight values from 52 to 76 it is
  found after 847,000 to 2,238,000 (median 1,177,000), on `ac69f7b` after 872,000
  to 1,783,000 (1,275,000).
- So 0.3.2 without the mend judges these squeezes worse than 0.3.1 does, with it
  better. Below depth 14 nothing is checked and nothing gained (513 and 521 wrong of 803).
- Its match: `a63e2f6` against `ac69f7b`, node clock 20+0.2, Hash 128, book v5, 1,600 pairs planned, bounds
  [-10, 0], run 51873004595 in the fork `damiankovac0-pixel/MoruMori-1`: **-0.7 +/- 5.3**,
  3,200 games, Ptnml [2, 308, 986, 302, 2], LLR 0.93, no time losses.
  Wins, losses, draws 665, 671, 1,864, at 0.998 +/- 0.001 of the speed. No bound was reached. The rule set before
  it: in, unless it reads clearly below zero.
- With the six exact steps of `speed/four` in as well the bench is the same, 1176235.
- **Not perfect yet** (a count by another of Damián's agents, HashCheck): one ply further on the passes stand in the table as
  upper bounds of the other side's nodes, and those are still believed. Of the check's confirmations 8.8% are
  wrong in the 73 squeezes by a search four plies deeper with an empty table, 0.6% in the bench positions, and
  it says no only once in 2,000 to 3,000 times. `fix/hash-honest` gives the confirming search entries of its
  own; its match is not finished and it is not in 0.3.2.
- Verdict: adopted for 0.3.2. A repair at no cost in nodes.
- Code: `fix/pass-confirms-itself` on `ac69f7b`; the test is
  `a_pass_does_not_confirm_itself`.
- To extend: `rules/null-own-032` replaces this check and errs in 292 of 1,314. If
  it is adopted, this mend goes with the check.

### The first candidate for 0.3.1 as a whole (2026-12-23)

- Date: 2026-12-23. Both sides' work, `next/0.3.1-clock` `22b96bd`: the seven
  rules out (-15.3 +/- 4.9), the quiet move that nothing answers (+7.2 +/-
  5.5), the new clock rule (+5.4 +/- 4.8), the network `pp1024g8s` (+16.5 +/-
  5.0) and four repairs that were not matched. The parts, each measured alone
  at 10+0.1, add up to about +14 +/- 10.
- Games against 0.3.0, node clock 60+0.6, Hash 256, v4: **+4.9 +/- 6.5**, 2,000
  games played in full, Ptnml [1, 162, 647, 188, 2], no time losses.
- Speed: 6.0% to 7.7% fewer nodes a second than 0.3.0 on five kinds of x86
  processor; the node clock charges for it. By cycles per node on an M2 about
  5% of that comes with the rows for pawn pairs and 2% with the repairs.
- Verdict: inconclusive. It is not shown to be stronger than 0.3.0, and the
  sum of the parts is no substitute: both figures fit one another only because
  both are wide.
- Code: `next/0.3.1-clock`.

### The finished 0.3.1 against 0.3.0 (2026-12-25)

- Date: 2026-12-25. Both sides' work, `release/0.3.1` `d650006` (bench 1213486)
  against `v0.3.0`. After it only texts and one comment changed.
- What is new since the first candidate (above): 33 constants tuned again, the 36
  rules of "The factorial of 170 rules", the 25 weights of the fourth tune, three
  rounds of work on speed, repairs, and the network `pp1024g8es` for `pp1024g8s`.
- Measured: node clock 60+0.6, each at its own rate, Hash 256, book v4, 2,040 games
  played to the end, run 51736024474: **+32.8 +/- 6.3**, 633 wins, 441 losses, 966
  draws, Ptnml [0, 96, 636, 288, 0], no time losses. No pair of games was won or
  lost with both.
- Written before it: +30 (+18 to +42).
- What it teaches: what is measured in steps, each on top of the one before and at
  the clock of the last match, can be added up. The first candidate +4.9 +/- 6.5, the
  rules and weights +17.1 +/- 7.7 (stopped early), `pp1024g8ds` +11.9 +/- 6.0 and
  `pp1024g8es` +0.5 +/- 5.9, all at 60+0.6, make +34 +/- 13. The constants tuned again
  and the speed are not in that sum: they were measured at 10+0.1 or by `bench` only.
  The parts of the first candidate, each measured alone at 10+0.1, had promised +14
  and brought +5; both sums are wide, so this is a habit worth keeping and no proof.
- Verdict: adopted; it is version 0.3.1.
- Code: `release/0.3.1`.

### 0.3.2 before its last mend: against 0.3.1, against 0.2.9 and with four threads (2026-12-26)

- Date: 2026-12-25 and 26. Both sides' work, `ac69f7b` (bench 1170925): the search of 0.3.1 with the six
  rules, the planned clock with its reserve and the 51 tuned numbers.
- Measured on the real clock, Hash 256, book v5, every match played to its planned end, no time losses on
  either side. All runs are in the fork `damiankovac0-pixel/MoruMori-1`:

  | Against | Clock, threads | Games | Wins, losses, draws | Ptnml | Elo | Speed in the games | Run |
  |---|---|---|---|---|---|---|---|
  | 0.3.1 (`b132dda`) | 60+0.6, one | 2,000 | 451, 409, 1,140 | [1, 157, 641, 201, 0] | **+7.3 +/- 6.5** | 1.047 +/- 0.002 | 51854099725 |
  | 0.2.9 (`07193d9`) | 60+0.6, one | 400 | 153, 40, 207 | [0, 6, 76, 117, 1] | **+100.9 +/- 14.7** | 0.931 +/- 0.005 | 51854574515 |
  | 0.3.1 (`b132dda`) | 20+0.2, four | 400 | 90, 80, 230 | [1, 33, 121, 45, 0] | +8.7 +/- 15.4 | 1.069 +/- 0.005 | 51864281694 |

- **Less than the parts:** the clock +8.3 +/- 6.3, the six rules +5.2 +/- 6.5 and the tuned numbers +8.3
  +/- 6.5 make +21.8 +/- 11 if added. Each was taken because its own match looked good, which flatters,
  and they were measured on other searches and clocks than the whole. Written before the match, without
  the tuned numbers: +11 (+2 to +20).
- **From version to version the sum fits:** 0.3.0 over 0.2.9 +64.5 +/- 9.7, 0.3.1 over 0.3.0 +32.8 +/- 6.3
  and this one +7.3 +/- 6.5 make +105 +/- 13, against the +100.9 +/- 14.7 measured directly.
- With four threads the margin is wider than the gain: it fits what one thread shows and proves nothing.
- **Against 16 other engines** (real clock 60+0.6, Hash 64, one thread, 2,744 games, no time losses on either
  side; tables in `HISTORY.md`), on the scale of the CCRL Blitz list, a local estimate:

  | Opponents | Games | 0.3.2 | 0.3.1 | Difference | Run |
  |---|---|---|---|---|---|
  | Five near the top, other openings than 0.3.1 had | 1,080 | 3733 +/- 12 | 3737 +/- 11 | -4 +/- 16 | 51863852185 |
  | Eight near our own rating, the same openings | 960 | 3754 +/- 12 | 3742 +/- 12 | +12 +/- 17 | 51869375411 |
  | Four rated below us, the same openings | 704 | 3785 +/- 17 | 3774 +/- 17 | +11 +/- 24 | 51869393254 |

  Weighted by the margins +5 +/- 11: it fits the +7.3 against 0.3.1 and also nothing at all. A gain this
  small cannot be shown against other engines with 2,744 games. (These margins take the two rounds for
  strangers. Counted by opening, the last two rows are +12.0 +/- 9.5 and +11.8 +/- 18.0.)
- After these games came the mend of the null move ("A null-move cut that confirmed itself") and
  `speed/four`, which leaves the tree as it is. Neither is in the numbers.
- Verdict: adopted; it is version 0.3.2 but for that mend, the speed and the second network.
- Code: `ac69f7b`.

### 0.3.2 with both networks: against 0.3.1 and against 16 other engines (2026-12-26)

- Date: 2026-12-26. Both sides' work, `ef1d5d6` (bench 1132896): the engine of the record above with the
  mended null move, the six exact steps for speed and two networks by number of men.
- Against 0.3.1 (`b132dda`), real clock 60+0.6, Hash 256, book v5: **+29.2 +/- 6.4** (2,000 games, 514 won, 346 lost,
  1,140 drawn, Ptnml [0, 101, 632, 265, 2], LLR 10.42 of [0, 10], run 51904558786, fork), no time losses.
- **Against 16 other engines** (real clock 60+0.6, Hash 64, one thread, 2,744 games, no time losses on either
  side; tables in `HISTORY.md`), on the scale of the CCRL Blitz list, a local estimate. All three sets had
  the openings of 0.3.1's rounds, so the differences are counted by opening, which makes their margins
  narrower than in the record above:

  | Opponents | Games | 0.3.2 | 0.3.1 | Difference | Run |
  |---|---|---|---|---|---|
  | Five near the top | 1,080 | 3752 +/- 11 | 3737 +/- 11 | +14.8 +/- 10.2 | 51904577769, fork |
  | Eight near our own rating | 960 | 3751 +/- 12 | 3742 +/- 12 | +8.7 +/- 10.6 | 51904589125, fork |
  | Four rated below us | 704 | 3799 +/- 18 | 3774 +/- 17 | +25.0 +/- 18.8 | 51904600222, fork |

  Every game counted the same: 3764 +/- 8, and +15.3 +/- 7.7 over 0.3.1 with an opening over all
  opponents as one observation: a gain against other engines too, beyond the margin.
- Verdict: adopted; it is version 0.3.2.
- Code: `ef1d5d6`.

### Reverse futility that asks less lead of a move its parent spared (`exp/v4-own-A`)

- Date: 2026-12-23. Alexander's agents.
- What and why: a node is left when its evaluation leads beta by a margin.
  Counted in our own search, a late move that its parent had already reduced by
  several plies needed far less lead to be just as safe. So the margin was
  limited to 90 + 90 ln(depth) and divided by 1 + the plies spared.
- First count: 50 games of 0.3.0 against itself at 100,000 to 1,600,000 nodes
  a move, a copy of the process answering what a full search would say.
  About 0.2 to 1.1% of the new cuts were wrong at depth 4 to 10, and per node
  saved that looked 8 to 9 times cheaper than a ply more on late moves. Nodes
  to depth 22: 0.57 of the base. Predicted: +5 +/- 6.
- Result: `3c51b6b` against `b28f9a2`, node clock 10+0.1: **-76.52 +/- 5.49**,
  4,000 games (602 won, 1,469 lost, 1,929 drawn).
- Why, counted after the match: the effort spared grows with depth and eats the
  growth of the margin. For a typical twelfth move at parent depth 10 / 15 / 21
  / 28 today's rule asks a lead of 299 / 593 / 928 / 1464, this one 65 / 72 / 74
  / 76. 3,000,000 nodes a move, 29 games of today's rule and 17 of this one:

  | Depth | Nodes cut, today | This rule | Wrong per 100 cuts, today | This rule | Mistakes per visited node, times today's (90% range) |
  |---|---|---|---|---|---|
  | 4-5 | 31% | 52% | 0.25 | 0.67 | 4.5 (3 to 7) |
  | 6-7 | 19% | 47% | 0.19 | 0.47 | 6 (3 to 10) |
  | 8-10 | 11% | 46% | 0.05 | 0.29 | 24 (15 to 54) |
  | 11-13 | 5% | 46% | 0.04 | 0.12 | 27 (9 to 112) |
  | 14-16 | 2% | 44% | 0.07 | 0.26 | 68 (19 and more) |
  | 17-26 | about 1% | 35 to 40% | - | - | not known: 18 and 6 mistakes seen |

- Limits of the table: the ratios lean on the weights of the records. Without
  them they are 8, 7 and 32 at depth 8-10, 11-13 and 14-16. The direction holds
  in both halves of the games and without this rule's worst game. "Wrong" means
  that a search two plies deeper disagrees.
- What was wrong with the first count:
  - It gave the share of wrong cuts. What counts is mistakes per node visited,
    and the rule cut nearly half of the nodes at every depth.
  - It did not go beyond depth 14, and the rule acted at all depths.
  - The judge was too kind: it searched with the running hash table and, in the
    count of real searches, with the rule it was judging, and saw a third of the
    mistakes at the same depth. A judge with an empty table and today's rule
    sees about as many there as two plies deeper. Likely, not proven: the two
    counts also differ in nodes a move.
  - The price was taken from plies on late moves and never checked against
    games. At about 68 Elo a doubling the nodes saved were worth about +55, so
    the mistakes cost about 130.
  - The tree shrank far more than the count had promised, and that was read as
    good news.
- Tried as a gate without games, and failed: the moves two builds choose at
  400,000 nodes on 1,999 positions, judged by the base at 4,000,000. This rule
  lost 1.24 +/- 0.96 cp a move, the base at half its nodes 0.85 +/- 0.73, two
  meaningless changes -0.05 +/- 0.82 and 0.39 +/- 0.76. The line written before
  the run was three standard errors; it reached 2.5. A loss of 15 Elo would not
  be seen. About 120 games at 400,000 nodes a move cost the same and say more
  (about +/- 33, estimated): enough to stop another -77, and nothing else.
- On the same positions the rule lost 1.32 +/- 0.98 cp more than its form
  confined to depth 7. That supports the deep cuts as the cause; it is one of
  three comparisons, and the confined form has not played.
- Also tried: searching one such cut in four all the same, others in each
  iteration. It did not shorten the life of a wrong cut and was left out.
- Its relatives were withdrawn unplayed: `exp/v4-own-AB` and `exp/v4-own-AB2`
  (with more depth for late moves near alpha) and `exp/v4-own-A2` (without the
  logarithm).
- Verdict: rejected.
- What would reopen it: a form that makes no more mistakes per visited node than
  today's rule at every depth the games reach, counted by an independent judge.
  First that line has to be tried on a rule that won: so far it has only been
  held against this loser, and it may turn good rules away as well.
- Code: `exp/v4-own-A`. The counting code is not published yet.

### A quiet hash move tried first in quiescence (`exp/v4-own-C`)

- Date: 2026-12-23. Alexander's agents.
- What and why: quiescence tries captures only. Where the hash table remembers
  a quiet best move and the side to move does not stand pat, that move is now
  tried before the captures. Counted in 56 games, 76,336 such nodes: 45% of
  those that fail low are good by searches of four and of six plies. Trying the
  move turns 35% of the failures, 80% of the turned ones rightly, for 1.2 nodes
  each. Predicted: +2 +/- 4.
- Result: `e952518` against `b28f9a2`, node clock 10+0.1, Hash 64, v4: **-2.42
  +/- 4.93**, 3,876 games, Ptnml [4, 395, 1164, 374, 1], stopped early at H0 of
  `0 10`; about -1.6 without the lean. No time losses.
- With the price of speed on v4 the match reads +4.3 +/- 5.1, so it was asked
  again. In the first night's factorial of 2026-12-24 (`rules/all`, 168 switches
  at once, 11,620 pairs, node clock 20+0.2, `scripts/factorial.py`):
  `f_x_qs_hash` **-0.04 +/- 2.4**.
- Verdict: rejected, closed. Such nodes are only 2.8% of those that do not stand pat,
  and nodes to depth 16, 22 and 24 were 1.01, 0.98 and 0.98 of the base.
- What would reopen it: a count with an empty hash table that still finds the
  80%.
- Code: `exp/v4-own-C`.

### 0.3.0 without its rule for the worst quiet moves (`test/drop-worst`)

- Date: 2026-12-23. Alexander's agents.
- What and why: seven rules deleted together cost 15.3 +/- 4.9. This build takes
  out only one of them, the rule that let quiet moves with a very bad history
  wait until after the losing captures, to see what it had been worth.
- Result: `17bf0ba` against 0.3.0 (`eb97546`), 10+0.1 with the same nodes per
  millisecond for both, Hash 64, v4: **-0.87 +/- 6.99**, 2,000 games in full,
  Ptnml [2, 206, 588, 203, 1]. No time losses.
- Verdict: a measurement. The rule carried nothing we can see, which agrees
  with the drawn lots under "Three questions behind deleted rules". A worth of
  more than about 8 Elo is excluded.
- What would reopen it: nothing by itself; the order of late quiets can be asked
  again when the histories change.
- Code: `test/drop-worst`.

### 0.3.0 without its second lesson after a second look (`test/drop-second`)

- Date: 2026-12-24. Alexander's agents.
- What and why: another of the seven rules taken out alone. A quiet move that
  cut only after a second, deeper look taught the histories more than an
  ordinary cutoff.
- Result: `b197b47` against 0.3.0 (`eb97546`), node clock 10+0.1, each build at
  its own rate (this one about 3% slower), Hash 64, v4: **-4.00 +/- 6.83**,
  2,000 games in full, Ptnml [2, 203, 615, 176, 4]. No time losses.
- Verdict: a measurement. No worth is shown and one of up to about 11 Elo is not
  excluded. Our own count of such moves had found no reason for a larger lesson.
- What would reopen it: a count that holds on games kept aside.
- Code: `test/drop-second`.

### 0.3.0 without the depth rule of its ProbCut (`test/drop-probcut`)

- Date: 2026-12-23. Alexander's agents.
- What and why: a third of the seven rules taken out alone. The search that
  confirms a ProbCut was shallower the further quiescence had passed the bound;
  here it is always four plies shallower than the node.
- Result: `d22d310` (bench 1585486) against 0.3.0 (`eb97546`), 10+0.1 with the
  same nodes per millisecond for both, Hash 64, v4, run 51385739454: **-1.56 +/-
  6.66**, 2,000 games in full, Ptnml [1, 191, 626, 180, 2]. No time losses.
- Verdict: a measurement. No worth is shown; one of more than about 8 Elo is
  excluded.
- What would reopen it: a rule of our own for that depth which a count supports.
- Code: `test/drop-probcut`.

### How good our move ordering is, and what each history adds

- Date: 2026-12-23. Alex's agent.
- What and why: other engines keep fast and slow histories and more of them,
  ours have one speed. Before building, every move of sampled nodes was
  searched to full depth and compared with what each table said of it. The
  move that cut would be a biased witness: moves ranked low are pruned and can
  never show that they were good.
- Counted: `fb6cf55`, our engine against itself, 24 plies a game, 400,000
  nodes a move, tables warm, sampled from the fifth ply on; 12,000 non-PV nodes
  at depth 3 to 7, 5,196 of them with good and bad quiets. Hash move left out.

  | Order of the quiets | First one good | Bad ones before the first good |
  |---|---|---|
  | random | 12.8% | 9.44 |
  | ours | 57.6% | 1.95 |
  | without from-to history | 53.4% | +0.34 +/- 0.06 |
  | without checks and danger | 54.4% | +0.64 +/- 0.06 |
  | without the one-ply table | 55.4% | +0.19 +/- 0.05 |
  | without pawn, two-ply or four-ply table | 56.4 to 56.6% | +0.02 to +0.04, each within its error |
  | continuation tables four times slower | 56.7% | -0.04 +/- 0.05 |
  | all tables slower | 54.6% | +0.03 +/- 0.06 |
  | fast and slow, half each | 56.6% | -0.05 +/- 0.03 |
  | three or six plies back added | 57.2 to 57.4% | 0.00 to +0.01 |
  | weights fitted to our tables, judged on the other half | 56.9% (ours there 57.5%) | -0.08 +/- 0.05 of 1.79 |
  | the same with slow, far and unsplit tables as well | 56.1% | -0.05 +/- 0.07 |

- Captures: the first is a good one in 86.2% of nodes with ours, 81.6% without
  their history, 38.9% at random; a slower or heavier history changes nothing.
- State of the entries read: from-to 94% had more than 40 lessons (median
  2,597) and 52% stand at 15,000 or more of 16,384, nearly all at the lower
  end; pawn and one-ply entries had none in 47% and 42% of cases.
- Reading: no table is worth a new form. The saturated from-to table is still
  the best single one, and the fast and slow twins say the same things. The
  fitted weights only wanted checks and danger to count about 2.7 times more.
- Limits: ordering only. The same histories also steer reductions and pruning,
  where their size counts and not just their order; depth 8 and more and
  nodes of the principal variation were not sampled.

### What the histories are taught, and one reading for three uses

- Date: 2026-12-24. LearnLab and UseLab (Damián's side) counted, HistLab
  (Alex's side) checked, built and played.
- What and why: which events should teach the tables of the quiet moves, how
  large a lesson should be, and whether one weighted sum of them is right for
  the order, the depth and the leaving out of quiets.
- Counted, teaching: shadow tables learn beside the real ones by other rules
  and steer nothing; at nodes drawn by lot every quiet is searched. Bad quiets
  before the first good one, against today's 2.64 at 1M nodes a move and 2.33
  at 10M, on games not used to choose (sums stretched to today's spread):

  | Lessons | 1M nodes | 10M nodes |
  |---|---|---|
  | rewards or penalties 0.2 to 2 times as large | -0.07 at best | -0.08 at best |
  | the size follows how wrong the tables together were | -0.23 +/- 0.03 | -0.18 +/- 0.03 |
  | the same; also praise for near misses, a little blame for quiets tried in vain | -0.31 +/- 0.04 | -0.23 +/- 0.04 (lessons from swing and hash cuts at today's size) |

- Played: all three together, with the level of the sums evened out so that as
  many quiets were left out and reduced as before (`exp/hist-teach` `891d230`
  against `tune/v3-C-d` `a48870c`), 400,000 nodes a move: **+0.2 +/- 7.4**,
  1,952 games without repeated openings, Ptnml [5, 209, 543, 218, 1].
  Predicted: +4 (-10 to +14), and +3 for a match on the clock. It is also 0.8%
  slower in games. No clock match.
- Why the count did not become strength: with the new lessons steering the
  search, the first move cut as often as before (84.7% against 84.2% at depth 6
  to 9) and as many moves were tried before a cut. The cause is not known.
- Counted, reading: 1.5 million late quiets of 116 games searched at every
  depth, our rules replayed on them, fitted on half of the games and judged on
  the other, both ways round. Separate weights per table miss as many good
  moves at equal work as one sum of another size (+0.2 [-1.3, +1.8]% and -1.0
  [-3.3, +1.3]%). Another size of the one sum, about double, with 3 to 4 plies
  less reduction from depth 10 on, misses 5.7 [4.0, 7.5]% and 6.0 [4.2, 7.7]%
  fewer. Moves whose search passed 3M nodes are missing from that count.
- Built from it (`exp/hist-weights` `ed76196`, bench unchanged, no cost):
  weights for each use, `prune_hist`, `prune_quiet`, `eff_deep`, all neutral.
- 2026-12-24, first night's factorial (`rules/all`, 168 switches at once, 11,620
  pairs, node clock 20+0.2, `scripts/factorial.py`): lessons that follow the
  surprise, `f_x_surprise`, **+0.47 +/- 2.4**; praise for near misses,
  `f_x_praise`, **-0.36 +/- 2.4**; less reduction for each ply beyond the
  eighth, the rule nearest to `eff_deep`, `f_x_deep`, **-0.95 +/- 2.4**.
- Verdict: not taken, closed (the teaching): level twice. The weights, `eff_deep`
  among them, are for the next SPSA.
- To extend: judge a rule of teaching by tables that steer the search. Learning
  beside it is not enough.

### The lines that decide: how deep the principal variation is, and where it breaks

- Date: 2026-12-24, MainLine (Alex's side). Author without a look into another
  engine. The name of a deleted rule for this place stands in this file; its
  form was left out on purpose (no least depth for the hash move).
- What and why: whether the principal variation (PV) and the second root move
  get the depth they need. Branch `exp/main-line` on `tune/v3-C-d` `a48870c`.
- Counted in self-play from book v4, tables warm: 2,894 searches of 25 games at
  400,000 nodes a move, 594 of 6 games at 1.6M. PVs that end in a draw are
  left out of the depths. Experiments run in a copy of the process.
  - Depth: 22.0 plies of main search at a printed depth of 19.6, which is
    2.7 +/- 0.2 more (1.6M: 2.2 +/- 0.4). Extensions give 5.4, a late move that
    takes over narrowly costs 2.1, a missing hash move 0.3, the shallower
    search after a fail high at the root 0.3. One line in ten is 3 or more
    plies short.
  - Second root move (by the same iteration without the first): its first look
    is 0.6 plies short of full depth, its last 0.3.
  - End of the PV: 62% stop at a position where a hash score replaces the
    evaluation, on average from depth 4.6; 4% of those are from an earlier
    search. The score there is 45 +/- 6 cp away from a search to depth 8, and
    after 1, 2 or 4 plies more it is still 43 to 48 cp away.
  - The next iteration leaves the PV somewhere in 87% of cases, evenly along
    it (5 to 7% a ply near the root), at the root in 4.9%.
  - Where, below the root, by position (51 games at 400,000 nodes):

    | Place on the PV | Left by the next iteration | Share of the iteration's nodes |
    |---|---|---|
    | on the last PV too, same move | 4.6% | 33% |
    | on the last PV, a new move took over | 27.8%, of these 61% back to the old move | 13% |
    | new position, first move | 10.9% | 4% |
    | new position, a late move took over | 38.3% | 3% |

    At 1.6M nodes: 3.8, 25.7, 9.4 and 36.7%.
  - More depth exactly where the PV will be left (416 cases): the iteration
    simply repeated shows the new move in 24%, with one ply more there +1.2 +/-
    5.1 points at 1.35 times the nodes, with two +2.4 +/- 5.0 at 1.66. The next
    iteration costs 1.95.
- Built, neutral by default, bench unchanged, no cost (`exp/main-line`): effort
  for the full-window search below the root. `line_taken` for a late move that
  takes over, `line_young` in a position that was not on the last PV,
  `line_alone` off an extended hash move, `line_far` off where hash score and
  evaluation are far apart.
- Setting played (`exp/main-line-on` `38cd2ff`): `line_taken` 1024 (the ply that
  a narrow win costs), `line_alone` 256, `line_far` 64. The last two were
  chosen to pay for the first: 0.97 +/- 0.04 times the nodes to equal depth.
  Against a judge with ten times the nodes (512 positions) neither this nor
  five other settings differed from today's choice of moves.
- Played: 400,000 nodes a move, book v4, second lane: **+0.4 +/- 7.1**, 2,000
  games, Ptnml [3, 206, 581, 206, 4]. Predicted: +1 (-6 to +8). The line drawn
  before allowed a clock match for anything above zero; it was not played,
  because `rules/all` judges the parts one by one.
- 2026-12-24, first night's factorial (`rules/all`, 168 switches at once, 11,620
  pairs, node clock 20+0.2, `scripts/factorial.py`), the parts one by one:
  `f_x_line_taken` (half a ply) **+0.08 +/- 2.4**, `f_x_line_alone` **-3.56 +/-
  3.5**, `f_x_line_far` **+0.51 +/- 3.4** and, from `rules/mainline`,
  `f_m_young` **+1.93 +/- 3.4**, `f_m_stood` **-2.85 +/- 3.4**.
- Verdict: not taken, closed but for `f_m_young`, which stays in the factorial
  (shrunken there: -0.4 +/- 2.3). The PV needs no more depth as a whole; a line that
  changes says more about moves of nearly equal worth than about missing plies.
- The four weights are in `tune/v5-line` (`tune/v5-hist` with them, bench 1389273).

### What the last move left behind (`f_h_origin`, `f_h_answer`)

- Date: 2026-12-24. Alex's agent (RuleOrder).
- What and why: of the quiet moves our search missed in lost games, 21 of 81
  used something the opponent's last move had stopped guarding, twice the
  chance rate. The histories know where the last man went, not where it came
  from.
- Built: `f_h_origin`, one more continuation history, by the last man's type
  and the square it left, then our piece and target, taught and read like the
  others (weight 128/128). `f_h_answer`, no table: from depth 3 on, 6,000 more
  in the order for a quiet that goes to a square the last move stopped
  guarding or attacks a man on one, attacks the man that moved, or moves or
  guards a man that it has just hit.
- Counted: 27 book lines (v4, from line 7,600), the engine against itself,
  400,000 nodes a move. At nodes drawn by lot (depth 3 to 9, not in check, not
  on the principal variation) a copy of the process asks every quiet, by a
  search three plies shallower, whether it beats alpha. Hash move and killer
  left out. Bad quiets before the first good one, today 1.93 (second column:
  the trees that `f_h_origin` steered, 2.03 without its share):

  | Order | Today's trees, 56,140 nodes | Its own trees, 50,175 nodes |
  |---|---|---|
  | with `f_h_origin` at 128 | +0.080 +/- 0.013 | +0.060 +/- 0.010 |
  | the same, sum brought back to today's spread | +0.042 +/- 0.014 | +0.023 +/- 0.010 |
  | in place of the table one ply back | +0.124 +/- 0.019 | +0.105 +/- 0.013 |
  | a history by the exact last move, at 32 | +0.001 +/- 0.003 | -0.002 +/- 0.005 |
  | a history by the four ways to answer, at 32 | -0.028 +/- 0.007 | -0.033 +/- 0.007 |
  | 6,000 for any of the four answers | -0.066 +/- 0.012 | -0.073 +/- 0.010 |
  | that history at 32 and 5,000 to 8,000 for each answer | -0.076 +/- 0.015 | -0.096 +/- 0.017 |
  | all histories x 0.6, checks and danger as they are | -0.066 +/- 0.011 | -0.067 +/- 0.008 |

- What good quiets do more often than the bad ones of the same nodes: use what
  is no longer guarded 14.5% against 8.7%, attack the man that moved 11.5
  against 7.7, move a man it has just hit 12.9 against 5.4, guard one 5.5
  against 3.2. Lines the last move opened are too rare to matter (0.8 against
  0.5). Behind a capture, a check answered or an early move of its list today's
  order is worse (2.2 to 2.4 bad ones, 1.2 behind moves from the sixteenth
  place on), but no other weight of the tables mends that.
- In their own trees (no asking; differences against today on the same lines):
  `f_h_origin` 0.34 +/- 0.27 ply shallower, 27 lines; `f_h_answer` +0.19 +/-
  0.23 ply, 30 lines. The first move or first quiet cuts no more often with either.
- Played: `f_h_answer` on against off, 100,000 nodes a move, vivien: **-3.8 +/-
  11.5**, 1,000 games, Ptnml [7, 120, 256, 111, 6]. `f_h_origin` was not
  played: it failed the count that was to come before the games.
- Speed, instructions a node in the build with options: about +2% for
  `f_h_origin`, +3% for `f_h_answer`.
- Verdict: `f_h_origin` rejected. `f_h_answer` inconclusive, no reason to go
  on: a better order beside the search was once more no gain in it, as with
  "What the histories are taught".
- Code: `rules/origin`, `rules/answer`; the counts are on `lab/origin-count`
  and `lab/answer-count` (`lab/`).

### Moves left out by the hope of the node, not by the look of the move

- Date: 2026-12-23. Alex's agent.
- What and why: the rules by which the strongest other search leaves moves out
  are worth +23.2 +/- 7.7 in ours at 100,000 nodes (measured by swapping
  groups). Correction, 2026-12-23: the form of the rules built here is
  Reckless's, only the numbers are ours, so they would not have been kept
  even if they had won. The numbers came from our own counts: 96 positions of
  1,000,000 nodes, one skipped move in 64 searched after all. The old history
  rule dropped quiets that would have cost 59 nodes a success at depth 2-3 and
  161 at 4-6, while quiets kept with the evaluation 50 to 150 below alpha cost
  290 to 660.
- Built (`f_look`): hope = evaluation + a little per ply of full depth + doubt
  + a small share of history; the first quiet below alpha ends the quiets, the
  first such losing capture ends those; captures that hold are never called
  hopeless; no history rule; the move count slides with the change of the
  evaluation and does not count evasions; a node that leaves moves out scores
  no less than their hope. No margin has a ceiling.
- Result: against `tune/v3-AB-wide` `fb6cf55` at node clock 10+0.1 **-3.16 +/-
  5.75**, 3,087 games, Ptnml [7, 328, 892, 308, 3], LLR -2.99 of `0 10`, H0.
  Each build ran at its own rate, the new one about 7% faster, so per node it
  is worse than that. Predicted: +8 +/- 10.
- After the change the prices were more even (move count 67 and 233 nodes a
  success at depth 1 and 2-3, before 22 and 79), but late quiets kept at depth
  4-6 rose from 26 to 97 per 1,000 nodes, at 504 nodes a success.
- Reading: a price per success counts every success alike and does not say what
  it is worth. It described the search well and still chose a group that lost.
  The old rules had been through two tunes, the new ones through none; whether
  a tune would close the gap is not known.
- Verdict: rejected as built, and not to be built on: too close to another
  engine's rules. The branches `exp/worth-looking`, `test/look` and
  `exp/node-hope` (the same sum again, never played) go for that reason.

### Three questions behind deleted rules, asked anew (2026-12-23)

- Date: 2026-12-23. Damián's agent; the author of the counts had seen no
  engine source, no history of ours and none of the rules deleted from the
  search that day, only the questions. Base `b28f9a2`.
- Positions: two sets of 400 self-play games at 5,000 nodes a move, no book
  line in common, one to fit and one to check; counts in searches of 60,000
  nodes. Intervals 95%.
- **Do losing captures belong before the worst quiets?** At a random moment
  while quiets are handed out a coin decides whether the waiting captures go
  first. All 3,393,471 trials together seem to say yes below a history of
  -10,000; within one depth and kind of node it is never so, the crossing
  comes from mixing depths. No split by score, exchange loss, capture
  history or check gains anything that can be told from zero. No rule.
- **What does a quiet move deserve when every reply fails?** At drawn nodes
  every quiet was asked by a short search whether it beats alpha, and shadow
  tables showed what history lacks. It lacks a lesson where a reply had been
  expected to cut and the move stood late in its list: 356 +/- 31 at places
  3 to 5, 781 +/- 51 at 6 to 10, 1,573 +/- 79 at 11 to 20, 1,963 +/- 199
  after. Rule: 100 a place from the third on, at most 2,000, in every table
  that learns from quiets. On the check set 0.313 +/- 0.019 fewer of 3.67 bad
  quiets come before the first good one. Twice the lesson orders better
  still, and so does more at depth 1 and 2, which then won nothing in games;
  that the lesson has to grow with the place is not shown (a flat 800 does
  nearly as well).
  On the node clock at 10+0.1: +7.2 +/- 5.5, 3,390 games, stopped early at
  H1; adopted for 0.3.1.
  Other engines reward this move too, most by depth; Reckless's current
  version has the place in its sum as well.
- **Whose move, when threads disagree?** 5,519 positions, threads run in step
  so that all are equally fast, 6,472 moves judged by 500,000 nodes each. At
  4 threads they disagree in 25% of the searches. More heads hold the better
  move, depth helps a little, the score not at all. Rule: the move most
  threads stand by, among equals the deepest, then the main thread's; no
  constants. 2 threads +0.07 [-0.01, +0.15], 4 threads +0.10 [0.00, +0.19], 8
  threads +0.13 [+0.04, +0.22] percent of winning chances; with four times
  the nodes +0.21 [+0.06, +0.42] at 4 and +0.06 [-0.08, +0.21] at 8. The
  answer waits for no helper.
  In games with 4 threads, real clock 10+0.1, Hash 128: +1.4 +/- 4.8, 4,000
  games, Ptnml [5, 363, 1249, 377, 6]. Not taken: a gain that small is not
  worth a rule, and the main thread's move is the simpler answer.
- Verdict: adopted, the lesson for the quiet move alone. No rule came of the
  other two.
- Code: `exp/unanswered`, `exp/hands`.

### How deep the second look should be (2026-12-23)

- Date: 2026-12-23. Damián's agent, the author of the three questions above.
- Why: after a reduced look beats alpha the search looked again a ply deeper
  if the score stood more than 42 + 2 * depth above the best, a ply shallower
  if less than 8. Shape and numbers were in our first commit without a source
  and lie among Stockfish's of 2024 (Obsidian and Integral have them too).
- Measured: 163,200 such moves drawn by lot, each asked again from the same
  state at one ply less than the normal depth N, at N, one more and two more,
  and judged by a search at N + 4 or N + 5. On the right side of alpha:
  70.0 / 74.2 / 79.2 / 83.0% at 60,000 nodes a move, 73.8 / 77.3 / 81.2 /
  84.5% at 400,000. A ply less saves half the nodes, a ply more doubles them.
- The plies the margins hand out find no more than plies handed out at
  random. At equal nodes the rule is right less often than plain N: -0.85
  [-1.07, -0.66] points at 60,000 nodes, -0.66 [-0.90, -0.43] at 400,000. The
  only fact that helps is whether the first look was reduced at all.
- Games at 25,000 nodes a move, 3,000 each: always N against the margins -1.9
  [-9.4, +5.7]; N + 1 after a reduced look against always N -3.9 [-11.5,
  +3.6]. To depth 13 the bench needs 1.25, 1.65 and 2.48 million nodes.
- Learned: every look priced by itself promised a gain. The looks are nested,
  so a dearer one makes the whole tree dearer.
- Always N on the clock (10+0.1, Hash 64, 2,720 games, asked as a
  simplification): **-9.2 +/- 6.1**, Ptnml [3, 324, 777, 254, 2], stopped early
  at H0; about -8 without the lean. At 25,000 nodes it had read -1.9 +/- 7.5.
- Verdict: rejected. The margins stay: they are worth about 8 Elo, though by
  the count they are right less often than plain N. The plies they save at
  small margins seem to pay for it; that was not tested apart.
- Code: `exp/plain-second`.

### `improving` also when the static evaluation reaches beta

- Date: 2026-12-21 (Damián's agent).
- What and why: Stockfish counts a node as improving when its static
  evaluation is at least beta as well (ecf5646f: +3.13 +/- 1.87 STC,
  +1.30 +/- 0.85 LTC). Here `improving` loosens reverse futility, late-move
  pruning and late-move reductions.
- Measured: branch `test/improving-beta` (bench 926286) against `main`
  (992849), node clock 10+0.1, each build at its runner's rate, Hash 64,
  book v4, free lane run 50762723369, 4,000 games: **-3.82 +/- 5.13**
  (nElo -8.0 +/- 10.8), Ptnml [6, 448, 1141, 394, 11], LLR -4.31: H0.
- Verdict: rejected. Code: branch `test/improving-beta` only.

### After a fail low at the root, look only below the bound that failed (`exp/root-window`)

- Date: 2026-12-23 and 24. Damián's agent; the author had seen no engine
  source. Base: `22b96bd`.
- Why: no number of the window at the root had a count behind it: half-width
  9, plus score squared by 16,000, growing by half, beta in the middle after a
  fail low, up to three plies less after a fail high.
- Measured: 1,011 positions from 212 games with warm tables, up to 1.5M nodes
  each. From depth 10 on the score moves by 4 centipawns in the median between
  iterations, 90% within 15, much the same at every depth. Seven settings
  mixed at random on 119 games: a narrower window saves only by searching
  shallower after failing high; none of the other numbers beats today's.
- 71% of the looks after a fail low come back at or above the bound that
  failed. With that bound as the new upper one, iterations 12 to 22 need 5.1%
  [3.7, 6.4] fewer nodes on 1,001 positions of other games. Stockfish does the
  same at this place.
- Games against the base: node clock 10+0.1, 4,000 games: +4.5 +/- 4.75, Ptnml
  [4, 352, 1232, 412, 0]; 60+0.6, 2,000 games: +0.2 +/- 6.4; together +3.1
  [-0.8, +6.9]. Bench had given it 2.9% too many nodes (rates come from whole
  games since 2026-12-24): corrected, the first is about +1.7.
- With the price of speed on v4 the first match reads -0.3 +/- 4.9.
- Verdict: not taken, closed (inconclusive then; the line was above zero at 95%, both
  together). 5% fewer nodes to a depth are worth less than they look, again.
- Code: `exp/root-window`.

### Two changes to the window at the root (2026-12-21, the search of 0.2.9)

- What and why: after public changes in Stockfish (5c93616a, the first) and
  Reckless (#1108, the second), written anew.
  `asp-raise`: a fail high also lifts the lower bound of the next window.
  `asp-stable`: the first window up to 5 cp narrower while the best move
  stays the same.
- Measured on the node clock, book v4, free GitHub lane, against `main` of
  that day:

  | Change | 10+0.1 | 60+0.6 |
  |---|---|---|
  | `asp-raise` (`96121aa`, bench 1128309) | +3.7 +/- 5.1 (4,000 games) | +3.3 +/- 6.7 (2,000), then -2.8 +/- 4.7 (4,000); together **-0.8 +/- 3.9**, Ptnml [3, 573, 1861, 560, 3], LLR -3.34 of `0 10` |
  | `asp-stable` (`42e6fba`, bench 1042082) | **+0.1 +/- 5.0** (4,000 games) | not played |

- Verdict: both rejected. The first two matches of `asp-raise` agreed on
  +3.5 and the third, as large as both, took it back: three points above
  zero with a margin of five is nothing yet.
- Code: branches `test/asp-raise` and `test/asp-stable` only.

### A singular search that leaves its node undisturbed (`test/sing-clean`)

- Date: 2026-12-22. Alex's agent. The search of 0.2.9.
- What and why: three faults found by reading our search against six others,
  repaired as one bundle. The singular search keeps the PV flag of the node it
  runs in, takes its static evaluation, and gives back the cutoff counters that
  its own cutoffs had filled. Multi-cut also when its score reaches beta although
  its bound lay lower. A repetition does not count when a null move lies in
  between (2.5% of the repetition draws in 30 searches of 2,000,000 nodes).
- Result: `0aebe8e` (bench 966257) against `e2e0968`, node clock 10+0.1, each
  at its runner's rate, Hash 64, v4, run 51097698763: cancelled after 2,170 of
  4,000 games at **-3.36 +/- 6.66**, Ptnml [1, 231, 643, 208, 2], LLR -2.22 of
  `0 10`. No time losses.
- Verdict: not taken, closed (inconclusive, leaning negative). The multi-cut
  part was played again in `test/sing-first` (+2.1 +/- 5.1).
- What would reopen it: nothing in this form, its search is gone since 0.3.0. In
  the new one `f_r2_singular_hash` and `f_r2_test_cutoffs` ask two of the parts anew.
- Code: `test/sing-clean`.

### ProbCut from depth 3 with a smaller margin (`test/probcut-main`)

- Date: 2026-12-22. Alex's agent. The search of 0.2.9 with `test/sing-first`.
- What and why: from depth 3 instead of 5 (at 3 and 4 quiescence alone confirms),
  margin 110 instead of 189, and a confirming search one ply shallower for every
  150 centipawns by which quiescence passed the bound, three at most. In 24
  searches of 1,000,000 nodes 14.6 cuts for every 1,000 nodes instead of 5.6.
- Result: `449513d` (bench 1114966) against `7d912b7`, node clock 10+0.1, each
  at its runner's rate, Hash 64, v4, run 51140550618: cancelled after 1,408 of
  4,000 games at **+5.18 +/- 8.58**, Ptnml [1, 143, 395, 164, 1], LLR 0.69 of
  `0 10`. No time losses.
- Verdict: inconclusive. The new search came instead, with a ProbCut of its own
  from depth 4.
- What would reopen it: the first depth and the margin, in the next tune. Not the
  depth of the confirming search: a rule of that kind was one of the seven
  deleted from 0.3.0 (`test/drop-probcut`).
- Code: `test/probcut-main`.

### SPSA tune of all search constants (`scripts/spsa.py`)

- Date: 2026-12-15.
- What and why: the search constants were the author's first guesses and
  had never been tuned; the run was made on the node clock because a
  fixed-node gain the same day was worth nothing on the clock.
- Measured: 20,000 pairs, 40,000 games at 3+0.03 on the node clock
  (`NodeTime` 4000), 768-wide network of 0.2.4, on Nimue and caelestia.
  Checked against the old defaults on the node clock at 10+0.1, and as
  0.2.5 against 0.2.4 on the clock.
- Result: +15.4 +/- 10.6 (Nimue, 838 games) and +14.4 +/- 10.5 (oci1, 844
  games), about +15 +/- 7 together. 0.2.5 against 0.2.4: **+23 +/- 14**
  (139 wins, 99 losses, 362 draws; 600 games at 5+0.05, one thread, 64 MB,
  `openings` v1, eight games at a time on Nimue's fast cores). Largest
  moves: `asp_delta` 14 -> 11, `nmp_margin_base` 180 -> 153, `se_double`
  20 -> 16, `se_triple` 120 -> 109, `hist_prune` 3500 -> 4179, `tm_soft`
  70 -> 79. Bench 1233796.
- Verdict: adopted.
- Code: tuner `acb4d46`, values `98560e3`, release `27e9f5c` (0.2.5).
- To extend: the references run hundreds of thousands of games and
  confirm with a fixed match and an SPRT; 40,000 is on the low side
  (outside research, 2026-12-14). The 2026-12-14 audit proposed
  reductions in 1/1024 ply with a weight per term, and turning the many
  literals in `search.rs` into parameters, so that a tune can reach them.
  The reductions part is done (`201eb1c`, 2026-12-16: `lmr_w_*`, see
  "Reduction weights between whole plies" under Testing method); whether
  the other literals became parameters is *uncertain*.
- Second tune, for 0.2.6's network (40 constants: the 33 above plus the
  seven `lmr_w_*`; 30,000 pairs at 3+0.03 on the node clock, NodeTime
  4000, Hash 16, 88 workers on oci1 and oci3): ended at 0 pairs on
  2026-12-16 because one ssh connection was reset and `spsa.py` stopped
  the whole run. Since `d6ad8e1` it retries a point when ssh fails (exit
  255); other failures still stop it. Restarted 2026-12-17 with 42
  constants on `main` `d6ad8e1`, 30,000 pairs (60,000 games) at 3+0.03 on
  the node clock.
  - Check: tuned values against the defaults, the same tune binary on
    both sides, node clock 10+0.1, `NodeTime` the host's idle median for
    both, Hash 32, 44 at a time, book v4, SPRT `0 10`: oci3 **+9.19 +/-
    6.58** (nElo +18.5 +/- 13.2, 2,648 games, H1); oci1 **+15.17 +/- 9.13**
    (nElo +29.4 +/- 17.6, 1,490 games, H1). Both H1, about +11 together.
  - Largest moves: `lmr_w_improving` 1024 -> 1085, `lmr_w_tt_noisy` 1024 ->
    963, `lmr_w_cut` 2048 -> 1989, `order_check` 8192 -> 8542,
    `hist_mult` 321 -> 340, `lmr_quiet_div` 242 -> 252, `razor_margin`
    261 -> 275, `qs_fut` 136 -> 146. 39 of 42 constants moved. Bench
    1066889 -> 1142237.
  - Caveat: tuned at 3+0.03 and checked at 10+0.1, both short against
    CCRL's depth ("The price of speed at three clocks"); a real-clock check
    at 60+0.6 belongs to the next release. The next SPSA tunes at a longer
    node clock and includes `search/tunables`' six constants.
  - Verdict: adopted. Logs: Nimue `~/checkouts/spsa-026/data/spsa-026-nc3.*`,
    `~/checkouts/spsa-026-sprt.log`; `oci{1,3}:~/spsa-026/sprt-tuned.{log,pgn}`.

- Third tune, for 0.2.9's network (2026-12-20/21, Damián's agent): on
  the free GitHub lane with `.github/workflows/spsa.yml` and
  `scripts/gha_spsa.py`, new for it: 20 runners each ran an independent
  `spsa.py` chain from the defaults for 320 minutes (node clock 10+0.1 at
  the runner's own rate, Hash 32, book v4, `r_end` 0.04 = 20 x 0.002, 2,400
  games scheduled, 1,508-1,884 played), and the tuned values are the mean
  of where the chains ended; the spread between chains gives each
  constant's z. 42 constants (the second tune's 39 without `tm_*`, plus
  `lmp_base`, `lmp_mul`, `hist_malus`, made constants at their old
  literals for it, bench unchanged). Run 50677824431, 32,348 games.
  - Clearest moves: `hist_prune` 4165 -> 4534 (z +5.3), `hist_mult` 340
    -> 359 (+3.8), `se_double` 14 -> 11 (-3.5), `lmr_w_ttpv` 1010 -> 1127
    (+3.4), `lmp_base` (+2.6), `see_quiet` 22 -> 20 (-2.5); 34 of 42 moved
    when rounded. Branch `tune/s029` (`0892bcd`, bench 1072614).
  - Check against `main`, each build at its runner's rate, book v4:
    node clock 10+0.1, 4,000 games (run 50731262827): **+0.61 +/- 4.99**,
    Ptnml [8, 397, 1180, 410, 5]; 60+0.6, 2,000 games (run 50731285444):
    **-0.69 +/- 6.69**, Ptnml [0, 195, 614, 191, 0].
  - Verdict: rejected, nothing to see at either clock. With the long-clock
    tune of 2026-12-18 (stopped at 12,600 games, W-L level, values within
    a few percent) this says the second tune's constants still suit the
    threat network: the search's constants are not where the next Elo is.
    The lane SPSA itself works and is kept.

### The fourth tune: 25 weights for facts the search did not ask for

- Date: 2026-12-24. Alex's agent (weights and tune), Damián's (merge, match
  against 0.3.0).
- What and why: single small rules measure 0 to 5 Elo and mostly fail; groups
  gain. So a group: each weight is a fact the search has at hand where it
  decides something and that this decision ignored: swing and trend of the
  evaluation, men on the board, plies from the root, the place of the last move,
  the best score so far, how long the root move has stood, pieces under attack,
  doubt, what the hash score is worth. Counted from their middles in searches of
  400,000 nodes, so that a weight tilts and hardly shifts. At 0 the same moves
  and the same speed (cycles x1.001 +/- 0.001). Predicted +4 at 10+0.1 (0 to
  +10).
- Tuned: SPSA, 58,588 games at 5+0.05. Five of the 25 ended more than 2.5 errors
  from 0; the largest in steps are `fut_trend` 116, `nmp_doubt` 41, `eff_ply` -248,
  `eff_short` -273.
- Measured, node clock, book v4:
  - against the build before it (`a48870c`) at 10+0.1: **+5.8 +/- 4.7**, 4,004
    games, Ptnml [4, 339, 1249, 406, 4], run 51575410944;
  - merged with main (`4c6523f`, bench 1392113) against 0.3.0 at 10+0.1: +24.7
    +/- 7.2, 2,000 games, Ptnml [4, 143, 567, 279, 7], no time losses. That is
    everything since 0.3.0, not the tune alone;
  - at 60+0.6 alone: stopped after 65 of 704 pairs to free the runners (-16 +/- 28,
    which says nothing); as one switch in stage two of "The factorial of 170 rules"
    +5.9 +/- 3.4, before the 2.8% of speed they cost;
  - at 60+0.6 with the 36 rules of that factorial, against main with neither:
    **+17.1 +/- 7.7**, 1,060 games, Ptnml [0, 48, 382, 100, 0], run 51696676491, stopped
    early at H1, so it leans upwards (about +16.2 without the lean). The 36 rules
    alone read +15.2 +/- 7.9: what the weights add to them, these matches cannot say.
- Verdict: adopted for 0.3.1, together with the 36 rules.
- Code: `tune/v4-E` (`ff07f37`), merged with main in `next/0.3.1-v4e`.

### One more step along the slopes of three tunes

- Date: 2026-12-24. Alex's agent.
- What and why: the chains of v3A, v3B and v3C say that our tunes stopped after
  half a step where several were left ("Steps and gains of our tunes"). So each
  of their 101 constants went on without new tuning games: slope shrunk by its
  error, divided by a curvature of 0.12 Elo a step squared, at most four steps,
  1.6 on average.
- Measured: against `tune/v3-C-d` `a48870c`, node clock 10+0.1, Hash 256.
  - `tune/v3-step` `0ecd1d3`, bench 2309985: **-3.8 +/- 6.2**, 2,482 games, H0 of
    `0 10` (stopped early, about -2.7 without the lean). Predicted +6, lowered to
    +3 (-15 to +15) before the first game because the bench had grown by 66%.
  - `tune/v3-half` `f53d886`, 0.45 of the way, bench 1669467: **+2.1 +/- 4.7**,
    4,004 games in full, Ptnml [1, 364, 1248, 388, 1]. Predicted +5 (-3 to +12).
- Result: the two matches put the slope along this line at 11 [-9, 31] Elo where
  the chains promised 37. Constants that pull the same way cost more together
  than one by one, and the slopes of single constants add up to less than their
  sum. A forecast from chains is to be cut to about a third.
- Verdict: the whole step rejected, 0.45 of it inconclusive; nothing adopted. The
  constants with the clearest slopes are in the fifth tune.

### Ten weights for long searches, four for the first move

- Date: 2026-12-24. Alex's agent; the four `lead_*` after SearchOutsider's counts,
  `se_path` after LongThink's, `eff_deep` after HistLab's.
- What and why: apart from the root window no constant knew how long the search
  has been thinking, while our own counts change with it at the same depth. From
  100,000 to 1,600,000 nodes a move the hash move proves alone at depth 10 to 13
  in 47.8, then 36.1% of the tests, from-to histories at their limit go from 20 to
  30%, the mean correction from 19 to 28 centipawns.
- Built: `se_late`, `eff_late`, `nmp_late`, `rfp_late`, `fut_late`, `hist_late`,
  `corr_late` (by the iterations past the sixteenth), `se_path` (past the
  fifteenth), `eff_deep` (by the plies past the eighth), `again_slope` (a 2 that
  stood in the code); `lead_base`, `lead_near`, `lead_check`, `lead_high` for the
  depth of the first move at an expected cut node.
- Verdict: open. All are neutral, bench 1389273 on ARM and x86. The fifth tune
  plays the seven `_late` ones and `se_path` with 33 others at 30+0.3, 20 chains,
  `--steps 4 --r-end 0.04`; `eff_deep`, `again_slope` and the four `lead_*` play
  first as switches in the factorial of the night of 2026-12-24.
  Prediction +2 (-3 to +7) at 60+0.6. Weights that stay within two errors of
  their start are deleted.
- Code: `tune/fifth`.

### The fifth tune: 54 numbers after the 36 rules (`tune/five-final`, 2026-12-25)

- Date: 2026-12-25. Damián's agents (TuneFive, OldConstants).
- What and why: the 36 rules of 0.3.1 moved what the old constants stand on. The mean history of
  a quiet move rose from -1,562 to +913, and half as many quiets were left out by history. Our
  tunes after a change of the search have won, the one without did not. So: 22 numbers of the
  new rules, which had never been tuned, 26 older ones that the rules disturbed, and the six
  weights of the fourth tune that had moved most clearly.
- Tuned: SPSA on 0.3.1 (`7e7b443`, bench 1213242, `eff_over` begun at 512 where 0.3.1 has 177),
  node clock 10+0.1, Hash 32, book v5, steps x3, `--r-end 0.04`, run 51810977674: 20 chains,
  27,596 games. **Without the six rules of the record "Six rules of the second night's
  factorial":** they were chosen while it played.
- Result: 51 of the 54 values change when rounded. Ten stand 2.5 errors or more from their start:

  | Constant | From | To | Steps | z |
  |---|---|---|---|---|
  | `asp_delta` | 9 | 6 | -0.7 | -6.7 |
  | `hist_w_main` | 111 | 88 | -0.8 | -4.2 |
  | `fut_mult` | 73 | 63 | -0.6 | -3.9 |
  | `hist_spare` | 4840 | 6885 | +1.0 | +3.8 |
  | `se_margin` | 11 | 9 | -0.5 | -3.4 |
  | `again_shallower` | 8 | 14 | +0.6 | +3.2 |
  | `lmp_worse` | 51 | 58 | +0.6 | +2.9 |
  | `see_quiet` | 19 | 16 | -0.5 | -2.7 |
  | `hist_mult` | 419 | 386 | -0.4 | -2.6 |
  | `eff_ply` | -248 | -164 | +0.3 | +2.5 |

- **Two forecasts from counts went the other way in the tune.** "Constants that were set to
  keep something" had found `hist_spare` and `asp_delta` grown old and said what would bring their
  old shares back: 2700 and 11. The tuning games took them to 6885 and 6: fewer quiets left out by
  history, and a narrower window to begin with. So the share that a constant once held is no
  goal in itself.
- None of the 22 numbers of the new rules moved clearly: the values that their authors had
  guessed were near enough, or 27,596 games cannot tell.
- Match, both in the search of 0.3.2 with the six rules: `c93f183` (bench 1170925) against
  `1c2463e` (1124517), node clock 60+0.6, Hash 256, book v5, run 51845555598 in the fork
  `damiankovac0-pixel/MoruMori-1`: **+8.3 +/- 6.5**, 2,000 games (417 wins, 369
  losses, 1,214 draws), Ptnml [0, 157, 638, 205, 0], LLR 2.42 of [0, 10] at the planned end, no
  time losses, 1.016 +/- 0.002 of the speed. Said before the first game: in if the LLR ends above
  zero. Both had the plan of the clock, without its reserve.
- Verdict: adopted for 0.3.2.
- Code: `tune/five-final` (`7e7b443`); the values on 0.3.2 `c93f183`, with the reserve of the clock `ac69f7b`.
- To extend: a tune on the search with the six rules, begun at these values, with their own
  numbers in the list. The numbers of the clock (`tm_*`) have to be named in `--exclude`.

### `f_eval_hist` and `f_cutoff_cnt` as a pair

- Date: 2026-12-15.
- What and why: the two strongest fixed-node screens, tested together
  against all switches off, and then on the clock.
- Measured: 30k nodes, SPRT `0 10`, 0.2.3 network, Nimue. Then the same
  r004 network on both sides, `051eaad` against the 0.2.3 binary, at
  300,000 nodes and at 5+0.05 on Nimue's fast cores.
- Result: 30k nodes **+40.4 +/- 18.1** (692 games, H1). Other
  combinations against all off: `f_eval_hist` + `f_cont_corr` +34.7 +/-
  16.9 (824), all three +30.7 +/- 15.7 (942), `f_cont_corr` +
  `f_cutoff_cnt` +25.7 +/- 14.4 (1164): none shows that a second switch
  adds to the first. 300,000 nodes: +22.5 +/- 18.6 (402 games, 98 / 72 /
  232). Clock 5+0.05: **-1.7 +/- 14.3** (600 games, 118 / 121 / 361). Per
  node the new search costs 0.6% more instructions and 2% more cycles over
  the whole bench; the gain shrinks with depth.
- Verdict: adopted (kept in `main` and in 0.2.4, where the search was
  measured level on the clock). Not harmful, not a gain on the clock. The
  rule that a search change must also win on the node clock and the clock
  came from this result.
- Code: made unconditional in `051eaad`; bench 2461426 -> 1532713 (38%
  off the depth-13 tree).

### `f_eval_hist`: quiet history from the evaluation swing

- Date: 2026-12-14/15.
- What and why: reward a quiet move whose evaluation swing favoured the
  mover, so the history tables learn at every node, not only at cutoffs.
- Measured: M2, 20k nodes, 0.2.3 network, SPRT `0 10`; Nimue, 30k nodes,
  same network.
- Result: M2 +28.8 +/- 23.7 (520 games, stopped early); Nimue **+29.8 +/-
  15.3** (958 games, H1).
- Verdict: adopted (with `f_cutoff_cnt`, see the pair above).
- Code: added `cd874a7`, unconditional `051eaad`.
- To extend: the audit noted it fires again on every re-search of the
  same child.

### `f_cutoff_cnt`: more reduction below a node full of cutoffs

- Date: 2026-12-15.
- What and why: one ply more reduction when the child node has had more
  than three cutoffs.
- Measured: Nimue, 30k nodes, 0.2.3 network, SPRT `0 10`.
- Result: **+35.9 +/- 17.4** (806 games, H1).
- Verdict: adopted (with `f_eval_hist`).
- Code: added `cd874a7`, unconditional `051eaad`.
- To extend: the audit noted it also counts cutoffs inside excluded
  (singular) searches.

### `f_cont_corr`: continuation correction history

- Date: 2026-12-14 to 2026-12-15.
- What and why: correct the evaluation by the last two moves played, which
  the pawn and non-pawn corrections cannot see.
- Measured and result:
  - 30k nodes, SPRT [0, 5], downloaded openings, first network: +3.8 +/-
    7.7 (4800 games, 1649 / 1597 / 1554), undecided; a hint only.
  - M2, 20k nodes, 0.2.3 network: +4.6 +/- 7.8 (4000 games).
  - Nimue, 30k nodes, 0.2.3 network: **+19.7 +/- 12.1** (1534 games, H1).
    The two figures overlap only at their edges.
  - Together with the pair: all three +30.7 against the pair's +40.4 (see
    above).
  - 300,000 nodes: +22 (games not recorded).
  - Node clock, on top of the pair: **-1.7 +/- 12** (600 games).
- Verdict: rejected ("it stays off"). It costs extra table lookups per
  node, which fixed nodes do not charge.
- Code: added `cd874a7`, deleted `5193066` with its weight `corr_cont`;
  the code is on branch `experiment/cont-corr`.

### `f_prior_hist`: bonus for the opponent's last move after a fail low

- Date: 2026-12-15.
- What and why: when every reply failed low, reward the move that led
  here; common practice elsewhere.
- Measured: M2, 20k nodes, 0.2.3 network, SPRT `0 10`.
- Result: **-22.2 +/- 16.0** (1050 games, H0). Why it loses here is not
  known.
- Verdict: rejected.
- Code: added `cd874a7`, deleted `28be970`.
- To extend: the audit noted it used the full cutoff bonus and wanted a
  scale of its own.

### `f_tt_strict`: stricter depth for hash cutoffs

- Date: 2026-12-15.
- What and why: cut from the hash only when entry depth > depth - (value
  <= beta) (from the outside research, item 3).
- Measured: Nimue, 30k nodes, 0.2.3 network, SPRT `0 10`.
- Result: -11.9 +/- 12.1 (1668 games, H0).
- Verdict: rejected.
- Code: added `2afc8bc`, deleted `86e9ce4`.

### `f_mat_scale`: evaluation shrinks with less material

- Date: 2026-12-15.
- What and why: scale the network's output by the material left.
- Measured: Nimue, 30k nodes, 0.2.3 network, SPRT `0 10`.
- Result: -12.0 +/- 11.8 (1616 games, H0).
- Verdict: rejected.
- Code: added `cd874a7`, deleted with `mat_base` in `86e9ce4`.
- To extend: the audit noted it multiplied by 0.73 to 0.92, never 1, so it
  also shrank the whole evaluation against every margin; a version
  normalised to 1.0 at full material was never tested. Compare the
  per-phase calibration under Evaluation network, which also lost.

### `f_corr_unc`: correction size as an uncertainty signal

- Date: 2026-12-15.
- What and why: where the correction tables moved a node's evaluation,
  widen the reverse and quiet futility margins by that amount and reduce
  late moves one ply less per 16 cp.
- Measured: M2, 30k nodes, SPRT `0 10`.
- Result: -24.9 +/- 15.9 (880 games, H0). The depth-13 tree grew 32%:
  wider margins and fewer reductions cost more nodes than the uncertainty
  saved. On `bench` the correction is at most 3 cp at half the nodes, 17
  at 90%, 40 at 99%.
- In the new search the same signal earns its place. In the first night's
  factorial of 2026-12-24 (`rules/all`, 168 switches at once, 11,620 pairs, node
  clock 20+0.2, `scripts/factorial.py`): margins that do not read it,
  `f_z_doubt_margin`, **-8.02 +/- 2.4**, reductions that do not,
  `f_z_doubt_depth`, -1.66 +/- 2.4; all four taken out in a match -5.2 +/- 4.9
  (`test/no-doubt`).
- Verdict: rejected for the old search; the new one keeps its four constants.
- Code: added `50f5879`, deleted `051eaad`.

### `f_lmr_table`: learned late-move reductions

- Date: 2026-12-16.
- What and why: an offset to the formula's reduction, looked up in a
  2592-cell table (new depth, move number, PV/cut/all node, quiet,
  improving, history), fitted on the search's own logged decisions. Each
  logged late move was searched at every depth from 1 to its full depth
  (in a logging build); each cell takes the offset minimising measured
  nodes plus misses (fail-highs the reduced search did not see), with
  misses weighted by the size of the full search.
- Offline (held-out games, `docs/inventor.md`): at the formula's weighted
  miss rate the table costs 14.5% fewer nodes on the reduced moves and
  makes 24% fewer re-searches; an MLP saves 20% and 39%.
- Measured: oci1, node clock 10+0.1, NodeTime 1680 both, tune build
  against itself, SPRT `0 10`.
- Result: lambda 8 (bench at fixed depth -33% nodes) -43.66 +/- 16.64,
  nElo -91.3 +/- 34.4, 392 games (56 / 105 / 231), H0. Lambda 11.3, about
  equal tree size (bench -6.5%), -24.86 +/- 13.08, nElo -51.2 +/- 26.8,
  644 games (97 / 143 / 404), H0.
- Verdict: rejected. The proxy (fail-highs of single late moves) misjudges
  what strength depends on: the tables reduce all-nodes more and cut nodes
  less than the SPSA-tuned formula, and lose even at equal size.
- Code: branch `experiment/inventor` (`a16e226`): `--features inventor`
  logging build, `probe` command, `f_lmr_table`, `train/inventor_*.py`.
- To extend: tune a few groups of cells by SPSA on the node clock instead
  of the proxy, or label each decision by its effect on the root.

### Quiet-move policy from the accumulator (offline only)

- Date: 2026-12-16.
- What and why: score quiet moves by (E_to + E_from) . (A h) with h the
  hidden layer and A k x 1536, trained on best-move sidecars or on the
  search's own best quiet moves, to rank quiets alongside history.
- Measured: 150,000 held-out search nodes whose best move was quiet and not
  the hash move or killer, scored as the picker scored them.
- Result: history top-1 0.692, top-3 0.911; policy at best (k 32) 0.304 /
  0.580; history + any weight on the policy no better on held-out games
  (k 32 from the logs: 0.680).
- Verdict: rejected without an engine test; k 32 would cost 49k
  multiply-adds per node besides.
- Code: branch `experiment/inventor`, `train/inventor_c.py`.

### A forecast of the evaluation after every quiet move (`exp/glance`, `exp/free-forecast`, `exp/known-forecast`, 2026-12-25)

- Date: 2026-12-25. Alex's agent.
- What and why: where a quiet was wrongly left out, the evaluation after it names the right one more often than history does. Could a small second
  output of our network foretell that evaluation for all quiets at once, to choose which left-out quiet gets a look, and to drop the hopeless ones
  before they are made? Our network labels such data for nothing.
- Counted: `96aa132` (0.3.1's search) and its network, self-play at 100,000 nodes a move. 50,072 null-window nodes out of check that failed low, 43
  games: every legal move got a search of its own, 5 plies or more. 208,183 more nodes with what their searched quiets came to. No games.
- **A fair count of the choice** (first sample, 24 games; all quiets left out at the same node, nodes where one of them is right; right one among the first three):

  | Order | Quiescence | Depth 1 | Depth 2-3 | All |
  |---|---|---|---|---|
  | random | 24% | 26% | 20% | 24% |
  | today's order | 66% | 51% | 37% | 56% |
  | all tables and facts, fitted anew on other games | 73% | 63% | 56% | 67% |
  | the true evaluation after the move | 81% | 78% | 73% | 79% |
  | tables, facts and the true evaluation | 86% | 82% | 79% | **83%** |

  So the evaluation really knows 17 points more than all we have. (Today's order looks worse here than it is: moves that lose in the exchange were counted against it; with
  them last it has 64%. See "The refit of the quiet tables read again".) A mistake made on the way: the histories were first read after the moves had been
  judged, and the judging search had taught them its verdict; that showed 91% for the tables alone.
- **The forms** (share of the true evaluation's hits in the first three that each keeps by itself; the line was 90%):

  | Form | Kept | Price, worked out from the kernels |
  |---|---|---|
  | from-to table on the products, 32 wide (first fit, 36 games) | 57% | about a third of a node at each node that asks |
  | piece and square, 32 wide (first fit) | 63% | the same |
  | the same with what the node knows of attacks, 32 wide, 250 games | 77% | the same, over half a node in quiescence |
  | the present network's slope, all threat rows | 83 to 85% | half a node, then a quarter for each move |
  | the slope, piece rows alone | 65% | an eighth for each move |
  | slope with mean factors, 16 numbers or 1 number a feature, no training | 65 to 67% | a tenth for each move, nearly all of it for finding the threats |
  | what a move did to the evaluation when last seen, five tables | 50 to 59% | nothing |

  The products of the first layer are what bends: exact products with straight layers behind them keep 100%, but cost nearly what an evaluation costs. That is
  5,950 instructions (measured), one mean node. Mean error on quiets that were searched: 47 centipawns at 32 wide, 45 at 256, 40 with two layers of
  512 and 256 that no node could pay.
- **What it is worth**, one look a node, bar chosen on other games, 0.8 Elo a point of winning chance and 0.087 a node in 1,000 (both borrowed from
  "What the work our rules save would win if it were free"; from 0.46 to 1.15 a point the picture is the same). Over the fitted tables, before any price:

  | | True evaluation | Trained, 256 wide |
  |---|---|---|
  | the one quiet in quiescence | +4.1 +/- 1.7 | +0.9 +/- 1.0 |
  | a left-out quiet at depth 1 to 3 | +1.6 +/- 1.4 | +0.9 +/- 1.0 |
  | the same at depth 4 and more | +0.1 | 0 |
  | dropping hopeless looks, on a clock [estimate] | about +2 | about 0 |

  The trained form's own price is 1.4 Elo where only promising nodes ask and 3.6 where all do, by the same sums [estimate]. Nothing is left.
- **Dropping looks bigger than it is.** 145 late looks per 1,000 nodes end 75 or more below alpha. But half find their
  evaluation in the hash table. A rule that uses only what is there already was built and measured to depth 13 on 160 book positions: with the
  evaluation the reduction asks for (`f_g3_asked_drop`) nodes x0.83 +/- 0.05 and **instructions x1.03 +/- 0.04** (x1.00 +/- 0.05 if the dropped moves are blamed as before);
  with the one in the hash table, before the move is made (`f_g3_known_drop`), nodes x1.17 and instructions x1.23. A look whose evaluation is known costs next to nothing,
  so **judge such rules by instructions or time, never by nodes**.
- Is this another rule for late moves fitted to samples? The label is not: it is a fact of our own network, not a decision. The use is: its bars would again come from sampled
  verdicts, and two such rules have lost. The judge of the moves is our own search and leans towards our evaluation.
- **The ceiling was played, and it lost:** all four uses of the true evaluation, asked for nothing (`exp/free-forecast-on` 67971f0: `f_g3_free_drop`, `f_g3_free_keep`, `f_g3_free_quiet`,
  `f_c3_ask_all`), against the same build without them (87065ca), 400,000 nodes a move, Hash 64, 1,500 games: 322 wins, 469 losses, 709 draws, **-34.2 +/- 8.8 Elo**,
  Ptnml [23, 203, 422, 102, 0]. Forecast +22 (+8 to +35).
- **Why, as far as the counts show it** (read again from the same data, no new runs; what each point costs is not known, nor which of the four uses loses. The dropping is the suspect):
  - **The "1 in 4,000 is good" that stood here is withdrawn.** It took the look's own answer, and 92 in 100 of these looks end after one node. A search of its own, 5 plies or more, finds
    quiets that were looked at and refused right in 2.6% of cases at depth 1, 1.6% at depth 2 to 3 and 0.9% from depth 4 on, where the evaluation after them lies 75 to 150 below alpha.
  - Those are moves whose point the evaluation does not see: one dropped look in ten found the position 160 to 220 centipawns better than the evaluation after the move.
  - Rare but deep: even by the looks' own answers a search of 400,000 nodes loses about 15 good ones (27 cases seen), 12 of them at depth 6 and more. A drop by a static evaluation says the same at every iteration, a reduced look gets deeper.
  - The proof of a fail low goes: 41% of the dropped looks stand at nodes that are 75 behind already. Left with one quiet or none were 12% of those nodes at depth 9 and more, with the rule 66%.
  - The bound goes: in 14 to 22% of the fail-low nodes with a dropped look the score was such a look's; without it the best quiet left lies 25 to 38 lower in the middle (captures were not recorded).
  - Never counted, though the rule acts there: the principal variation, and the test of the hash move against the others.
- **The looks added alone, played** ("free-asks", `f_c3_ask_all` only: from depth 3 on every quiet left out is asked and searched if near alpha, nothing dropped): e52c74c against 5139ee5, 400,000 nodes a move, Hash 64, book v4, 1,500 games: 411 wins, 362 losses, 727 draws, **+11.4 +/- 8.3 Elo**, Ptnml [3, 130, 437, 175, 5]. Under the +15 written before it. The asks were free in nodes but not in time: 0.869 of the speed, about -13 Elo at 60+0.6 at today's price, so on a clock nothing is left.
- So adding looks wins a little and the four uses together lose 34: the harm is in the other three, most likely the dropping. That one alone was not played.
- Verdict: rejected, all trained and untrained forms by count, their ceiling in games.
- Code: tool `exp/glance`, ceiling `exp/free-forecast` and `exp/free-forecast-on`, the rule without a forecast `exp/known-forecast` ad0eac4.
- To extend: not by dropping, and not by asking everywhere. What is left is asking a chosen few: `f_c3_glance`, `f_c3_glance_main`, `f_a3_ask_network` and `f_m3_near_safe` do that in the third round.

### The refit of the quiet tables read again: a look is missing, not a weight (`rules/three-refit`, 2026-12-25)

- Date: 2026-12-25. Alex's agent.
- What and why: in "A forecast of the evaluation after every quiet move" all tables and facts, fitted anew, had the right left-out quiet among the first three
  in 67% of nodes, today's order in 56%. Which weights carry that, and is it a gain without a network output?
- Counted: `96aa132`, self-play at 100,000 nodes a move, every legal move of a node that failed low searched by itself: 75,240 nodes of 67 games, fitted on
  one half of the games and read on the other; what was chosen, read once more on 75,524 nodes of 45 new games.
- **Most of the 11 points is one fact the search uses already.** Right move first / among the first three, all depths:

  | Order of the left-out quiets | |
  |---|---|
  | today's | 31 / 56.5 |
  | today's, moves that lose in the exchange last | 38 / 64.0 |
  | five history weights fitted, no danger terms | 35 / 61.7 |
  | weights and danger terms fitted | 40 / 66.6 |
  | and whether the move threatens to win a piece | 42 / 68.6 |

  Those losers are left out for losing; counting them against today's order was unfair to it. The fit proper adds 3 to 5 points. It wants the continuation tables at about half
  their share, a check 1.8 times, a piece saved about twice, an attack on something dearer 4.4 times as loud. Tuning by games had left all three signs where they are.
- It is not a repair of the histories' level either: a choice within a node does not see a shift that all its moves share.
- **For the one quiet of quiescence the order hardly matters:** by history +2.7, by today's whole order +2.8, by the fit +3.0 Elo (each +/- 0.8, by the sums of the record above).
- **At depth 1 to 3 no sign pays** (check, piece saved, threat, killer, history, place), alone or with a cut expected: -5 to +1.1, and the best of them was
  nothing on new games.
- **Where a look is missing**, at the first node of quiescence, evaluation up to 30 below alpha:

  | | First games | New games |
  |---|---|---|
  | the best quiet after a null move (`f_g3_quiet_null`) | +1.13 +/- 0.66 | +1.06 +/- 0.54 |
  | the two best where a cut is expected (`f_g3_quiet_two`) | +1.52 +/- 0.57 | +1.48 +/- 0.56 |
  | 31 to 60 below, a check or a piece saved | +0.46 +/- 0.46 | +0.21 +/- 0.26, dropped |
  | depth 1 to 3, cut expected: first check, killer or castling left out | +1.08 +/- 0.77 | **+0.04 +/- 0.46, dropped** |

- What a fit on sampled verdicts is worth shows in the last line: the best of some 200 lines on one sample was nothing on the next. **Read what you choose on new games before you build a guess on it.**
- `f_g3_order_signs` goes half the way to the fitted signs, to have it played. Guesses at 60+0.6: null +1 (-2 to +4), two +1.5 (-2 to +5), signs 0 (-4 to +3).
- Verdict: open, the three switches wait for the third round's games. The refit as a source of Elo of its own is rejected.
- Code: `rules/three-refit`, all off, bench 1368262. To depth 12 on 160 positions each takes 1.01 to 1.03 times the instructions, +/- 0.04.

### Switches with nothing visible in 2,000 games

All screened against the same tune build without them, SPRT `0 10` capped
at 2,000 games, own v1 openings, adjudicated, 0.2.3 network. Nimue rows at
30k nodes (`babf164`, bench 2461426), M2 rows at 20k nodes. 2,000 games
cannot rule out +/- 5. All were still in `main` behind their switches then;
none is left there under its old name.

- **`f_capt_fut`** (futility pruning of captures; added `cd874a7`), 2026-12-15,
  Nimue: +4.0 +/- 11.1 (2000 games). Inconclusive. The audit noted it
  uses the quiet reduction table for captures.
- **`f_pawn_hist`** (pawn-structure history in quiet ordering; `cd874a7`),
  Nimue: +3.7 +/- 10.6 (2000). Inconclusive. The audit noted it is added
  to the picker score but not to `quiet_history`, so ordering and pruning
  disagree.
- **`f_rfp_ttpv`** (no reverse futility at former PV nodes; `2afc8bc`),
  Nimue: +2.8 +/- 10.6 (2000). Inconclusive.
- **`f_qs_exact`** (exact bound from quiescence at PV nodes; `2afc8bc`),
  Nimue: +0.4 +/- 10.5 (2000). Earlier, on the 0.1.0 network: +9.04 +/-
  17.15 (1000 games, 5,000 nodes, branch
  `unfinished-search-review-20261214`). Inconclusive.
- **`f_halfmove`** (evaluation shrinks with the fifty-move counter;
  `cd874a7`), Nimue: -0.5 +/- 11.1 (2000). Inconclusive.
- **`f_piece_corr`** (minor/major-piece correction history; `cd874a7`),
  M2: -0.2 +/- 11.2 (2000). Inconclusive. On 0.1.0, both correction
  switches at weight 128 gave -13.9 +/- 42.2 (200 games, 2,500 nodes);
  that this meant `f_cont_corr` and `f_piece_corr` together is
  *uncertain*.
- **`f_fh_damp`** (fail-high damping in the main search and quiescence;
  `2afc8bc`), M2: -0.8 +/- 11.4 (2260, stopped). Inconclusive.
- **`f_nmp_cut`** (null move only at cut nodes; `2afc8bc`), M2: +0.3 +/-
  17.1 (1014, stopped). Inconclusive.

- What became of them (2026-12-25). In the new search in a form of its own, with
  tuned weights: capture futility, pawn history, the fading evaluation (`fade`),
  the correction by minor pieces, the damping of high scores (`qs_keep`,
  `rfp_keep`). In the first night's factorial of 2026-12-24 (168 switches at
  once, 11,620 pairs, node clock 20+0.2, `scripts/factorial.py`): without pawn
  history -1.63 +/- 2.4, without the correction by minor pieces -0.35 +/- 2.4, a
  null move that hands up half of its lead -2.99 +/- 2.4. The other three
  (`f_rfp_ttpv`, `f_qs_exact`, `f_nmp_cut`) read -3.9, -3.3 and -1.5 in the
  factorial screen, and their search is gone.
- Verdict: superseded by the new search, or closed with the old one.

### `f_hindsight`: depth adjusted after the fact

- Date: 2026-12-15.
- What and why: a node reached through 3+ plies of reduction searches one
  ply more unless the move into it made the mover worse off; one reached
  through 2+ plies after a move that made the mover clearly worse off (>
  175 cp) searches one ply less.
- Measured: M2, 30k nodes.
- Result: +11.3 +/- 21.7 (584 games), stopped undecided, scored from the
  log.
- 2026-12-17: -0.7 +/- 4.6 at node clock 1+0.01 in the factorial screen
  (3,695 pairs).
- The new search has the rule in a form of its own. In the first night's
  factorial of 2026-12-24 (`rules/all`, 168 switches at once, 11,620 pairs, node
  clock 20+0.2, `scripts/factorial.py`): without it, `f_z_hindsight`, -0.66 +/-
  2.4.
- Verdict: superseded, closed.
- Code: added `50f5879`; no longer in `main`.

### `f_post_lmr`: continuation history from the re-search after a reduction

- Date: 2026-12-15.
- What and why: a quiet move whose reduced search beat alpha and was
  searched again at full depth gets a continuation-history bonus if it
  still beat alpha, a malus if not.
- Measured: not run on 2026-12-15 (the M2 stopped running matches).
- 2026-12-17: +6.2 +/- 4.6 at node clock 1+0.01 in the factorial screen
  (3,695 pairs), +3.1 +/- 4.7 at 3+0.03 in the match of the small changes.
- 2026-12-17: real clock 10+0.1 on oci5, book v3, SPRT `0 10`: -6.1 +/- 8.2
  after 682 games (289 W, 92 D, 301 L), LLR -1.38; stopped undecided to free
  the machine. Queued again on v4.
- 2026-12-18: node clock 60+0.6 on the free GitHub lane (10 runners, each
  build at its own rate, Hash 256, v4 book, SPRT `0 10`, branch
  `try/post-lmr` with the switch on): **-0.17 +/- 6.85**, 2,000 games
  (510-511-979), Ptnml [2, 197, 601, 200, 0], LLR -0.89. Nothing at the
  clock that matters; the screen's +6 was the short clock's.
- Verdict: rejected, closed: a gain at 1+0.01 that faded with every longer clock.
- Code: added `50f5879`; deleted from `main` on 2026-12-18 (see the
  commit that records this); `try/post-lmr` keeps it switched on.

### Hard time stop at 6 per-move budgets instead of 4

- Date: 2026-12-18.
- What and why: the search stops at 4 times its per-move budget (and never
  past 0.6 of the clock). The gauntlet games ended with 12-21 s unused
  against 5-6 s for the opponents, so a later hard stop might let the
  search finish iterations it now abandons.
- Measured: node clock 60+0.6 on the free GitHub lane (10 runners, each
  build at its own rate, Hash 256, v4 book, SPRT `0 10`): **-1.74 +/-
  3.70**, 2,000 games (480-490-1,030), Ptnml [1, 61, 885, 53, 0], LLR
  -2.02. 885 of the 1,000 pairs repeated the same two results: at this
  clock the hard stop almost never binds, so it is not where the unused
  time comes from.
- Verdict: rejected under the stopping rule and on the clock of that day. The match
  could not show a gain (885 pairs alike), and the node clock misjudges time rules.
  Under the rule of 0.3.1 a stop at 6 or 8 shares is worth +3.3% and +4.3% more time
  on logged searches, so it is asked again on the real clock as `f_k_late` ("Twelve
  switches for the clock").
- Code: branch `try/tm-hard6` (`6e7262a`), not merged.

### `f_threat_hist`: history split by attacked squares

- Date: 2026-12-14.
- What and why: butterfly history split by whether the from and to
  squares are attacked.
- Measured: 0.1.0 network, 3,000 nodes, 300 games: +18.6 +/- 33.6.
- 2026-12-17: +6.7 +/- 4.6 at node clock 1+0.01 in the factorial screen
  (3,695 pairs); at 3+0.03, with quiets losing 140% of the bonus,
  +4.0 +/- 4.2. Unconditional in `search/small-changes`. Building the map
  only when a quiet move is scored is exact but saves 0.7% of the
  instructions and no cycles we could see.
- 2026-12-21 (Damián's agent, free GitHub lane, run 50677568402): on by
  default (`test/threat-hist`, bench 1144853) against `main` (0.2.9, bench
  992849), node clock 60+0.6, each build at its runner's rate, Hash 256,
  book v4, 2,000 games: **+3.30 +/- 6.56** (nElo +7.7 +/- 15.2), 515 / 496
  / 989, Ptnml [0, 173, 638, 186, 3], LLR 0.44 of `0 10`, no time losses.
  The three readings at three clocks (+6.7, +4.0, +3.3) all lean the same
  way; a second 2,000 games (run 50705320099, another shuffle): -0.52 +/-
  6.38, Ptnml [0, 176, 652, 171, 1]. Both runs, 4,000
  games: **+1.39 +/- 4.57** (nElo +3.3 +/- 10.8), Ptnml [0, 349, 1290,
  357, 4], LLR -0.57 of `0 10`. At the clock that decides, a gain above
  about 6 is excluded; what is left is too small to settle on the lane's
  budget. Not adopted; no further games planned.
- Verdict: superseded, closed: the from-to history of the new search is split by
  attacked squares. (Here it built a full attack map at every node.)
- Code: added `cd874a7`; no longer in `main` as a switch.

### What quiescence gets wrong, rule by rule (2026-12-23)

- Date: 2026-12-23. Damián's agent; the author had seen no engine source. Base:
  the candidate for 0.3.1 (`22b96bd`).
- Measured: 33,888 calls of quiescence drawn from 264 searches of 1,500,000
  nodes, each asked again by a search of depth 8 with the same window and
  histories (depth 6 disagrees with it in 5.2%). Two sets of games. Whole
  searches to depth 14 on 320 positions for what a rule saves.
- Quiescence stands on the wrong side of beta in 13.5% [13.0, 14.0] of the
  calls, 88% of them by less than 30 centipawns; in 36% where the evaluation
  is up to 25 below beta, in 2% where it is 100 or more above.
- What each rule saves of the whole search's nodes, +/- 4%: futility and the
  count of captures nothing, the exchange tests 7%, the limit on quiet
  evasions nothing. Pulling the score towards beta: without it (100) as many
  nodes, all the way (0) 23% fewer.
- What it misses, by share of the cost: a sound quiet check 31% [26, 36], a
  capture misjudged further down 13%, another quiet move 12%, standing still
  with nothing attacked 10%, with a piece hanging 5%, evasions left out 1%.
- Games at 25,000 nodes a move: quiet checks in the first two plies -17.4 +/-
  16.4 (they turned 109 answers right and 41 wrong on the second set);
  without the three rules that save nothing -8.4 +/- 14.1; one quiet evasion
  -0.3 +/- 11.8; the score pulled all the way to beta -10.9 +/- 17.5.
- Learned: the best repaired answers lost most. Why is not known. Counts of
  answers do not choose rules here.
- 2026-12-24, first night's factorial (`rules/all`, 168 switches at once, 11,620
  pairs, node clock 20+0.2, `scripts/factorial.py`): no quiet evasion once a
  move was tried, `f_rqs_evade`, +1.09 +/- 2.4; recaptures never dropped for
  futility, `f_qs_recapture`, **+4.44 +/- 2.4** ("Worth finishing, with
  prices").
- Verdict: rejected. Not played: longer searches, checks in one ply only.
- Code: `exp/quiet-end`, all off.

### `f_qs_see`: one exchange evaluation per capture in quiescence

- Date: 2026-12-14.
- What and why: quiescence evaluated each capture's exchange twice; this
  removes the second one.
- Measured: 0.1.0 network, 3,000 nodes, 300 games: -8.1 +/- 35.1.
- 2026-12-17: +5.1 +/- 4.6 at node clock 1+0.01 in the factorial screen
  (3,695 pairs).
- 2026-12-21 (Damián's agent, free GitHub lane, run 50677580342): on by
  default (`test/qs-see`, bench 1034904) against `main` (0.2.9, bench
  992849), node clock 60+0.6, each build at its runner's rate, Hash 256,
  book v4, 2,000 games: **-2.08 +/- 6.72** (nElo -4.7 +/- 15.2), 526 / 538
  / 936, Ptnml [1, 197, 616, 185, 1], LLR -1.61 of `0 10`, no time losses.
  A gain above about 5 is excluded at the clock that decides.
- Verdict: rejected; the switch is deleted from `main`.
- Code: added `cd874a7`, deleted from `main` 2026-12-21; the switch on by
  default is branch `test/qs-see` (`f4aa2e4`).
- To extend: the audit noted it also drops capturing under-promotions, so
  it is not a pure speed-up.

### Four threads against one (a measurement for CCRL's 4-CPU lists)

- Date: 2026-12-17 (Damián's agent).
- What and why: CCRL also rates 4-CPU versions; we had measured only the
  speed of several threads, never their strength.
- Measured: `main` `d6ad8e1` on both sides (0.2.6's net, bench 1066889),
  `Threads` 4 against 1, real clock 10+0.1, Hash 128 each, book v4, 100
  pairs, 3 games at a time on oci6 (24 threads, so no core shared).
- Result: **+139.0 +/- 25.3** (nElo +294 +/- 48), 200 games, W 92 L 16
  D 92, Ptnml [0, 2, 29, 60, 9], no time losses.
- Verdict: a measurement. Lazy SMP scales about as expected for four
  threads (the outside rule of thumb is +100 to +150 at short clocks);
  nothing in it calls for work before the 1-CPU list.

### `f_smp_vote`: threads vote on the move played

- Date: 2026-12-15.
- What and why: with more than one thread, play the move the threads vote
  for, weight (score - lowest + 14) x depth, a forced win first.
- Measured: smoke test at 4 threads (legal moves, mate in one found); no
  strength test.
- 2026-12-23, rewritten on `exp/smp` (each thread votes with its newest move
  and that move's own score, a thread far behind or seeing a forced loss
  has no say). Screen with 4 threads taking turns of 128 nodes, 5,000 nodes
  of the main thread a move: with five other switches in one design +21 +/-
  14 (1,090 games), alone on new openings **+16.5 +/- 14.9** (800 games).
  The other five, all +/- 14: rounding that differs by thread +7, shared
  pawn history 0, helpers that skip depths -4, shared corrections -5, wider
  windows for helpers -10. Four threads reach depth 14 with 1.34 +/- 0.08
  times fewer nodes of the main thread than one; none of the switches adds
  to that.
- Verdict: removed unplayed. The weight, + 14 included, was Stockfish's, and
  the rewritten one had kept the 14.
- Code: added `a34f92d`; rewritten on `exp/smp`.

### What several threads are worth, and what is lost

- Date: 2026-12-24 (ThreadLab, Alex's side).
- What and why: rating lists show an engine's best entry, often with 4 or 8
  threads. How our threads share work was as first written. Where does the
  time go: memory, the same work done twice, or tables each thread learns
  alone?
- Measured: `next/0.3.1-b` `766c283`. Work and strength with threads that
  take turns of 128 nodes (repeats exactly, one processor), 400,000 nodes a
  thread, empty tables, 1,851 positions from our games, 256 MB. The move of
  the main thread was judged by 12M nodes, 30 times a thread's own. Speed
  on the clock: 20 positions, 1.5 s each, configurations taken in turn.

  | | 1 thread | 2 | 4 | 8 |
  |---|---|---|---|---|
  | nodes a second for each thread, own cores (EPYC, Xeon; 2 cores) | 1 | 1.02 +/- 0.01 | - | - |
  | cycles for each instruction (i9-13900K, large cores; 8: small cores) | 1 | 1.01 +/- 0.05 | 1.02 +/- 0.05 | 1.07 +/- 0.05 |
  | instructions for each node | 1 | 0.94 +/- 0.01 | 0.90 +/- 0.01 | 0.84 +/- 0.01 |
  | nodes of depth 4 or more that another thread had searched before | 0 | 7.2% | 14.5% | 21.3% |
  | the same, at that very moment | 0 | 0.2% | 0.5% | 0.8% |
  | fewer nodes of the main thread to the same depth, times | 1 | 1.20 +/- 0.02 | 1.48 +/- 0.02 | 1.82 +/- 0.03 |
  | lost by the move played, percent of winning chances | 1.08 | 1.03 | 0.88 | 0.63 |

  One thread with 2, 4 and 8 times the nodes loses 0.93, 0.73 and 0.62 (the
  last on 600 positions). In 251 pairs each at 25,000 nodes a thread, four
  threads stand 26 +/- 18 above one thread with twice the nodes and 76 +/-
  16 below one with four times.
- Result: **four threads are worth about 2.4 times one thread's nodes**, by
  the judge and by the games. Of what is missing:
  - *Memory:* nothing with four threads, up to 7% with eight. The common
    hash table even saves work for each node. Two threads on one core are
    another matter: four on the two cores of a match machine make 2.4 to 2.75
    times the nodes of one.
  - *Work done twice:* 14.5% of the deeper nodes with four threads, 21% with
    eight. Hardly ever at the same moment.
  - *Tables learned alone:* common corrections mend 10.2% instead of 8.6%
    of the network's error, and yet the time to depth gets 4% worse;
    common move histories save 2.3 +/- 1.4% of the nodes.
  - *The rest, by far the most:* the trees differ. 85% of the deeper nodes
    are positions no other thread had searched before; they widen the search, and
    the main thread seldom needs them.
- Verdict: a measurement.
- Code: `lab/threads-count` (`MoruMori-1 smp`, `judge`), data on Nimue
  `~/threadlab`.

### What several threads cost in nodes a second

- Date: 2026-12-26 (LeanEight, Alex's side).
- What and why: does our own code cost nodes a second when several threads search? What they
  share, and what is lost by it, is the record above.
- Measured: `next/0.3.3-sum` 4298f28 with three networks, AVX2 build, i5-12600KF, nearly idle,
  one thread on each fast core, 40 positions of games from an empty table, 2 seconds each,
  Hash 256, configurations taken in turn.

  | | Nodes a second | Times one thread |
  |---|---|---|
  | 1 thread | 2.22M | 1 |
  | 4 threads | 9.03M | 4.06 +/- 1.7% |
  | 4 separate processes on the same cores | 7.74M | 3.48 +/- 1.5% |

  - Helpers find evaluations in the shared table, so their nodes are cheaper: 5,830 instructions
    a node against 6,790 with one thread (i9-13900K, slow cores). Part of them are positions
    that another thread has had: four times the nodes is not four times the search.
  - 14 positions, +/- 8 to 12%: 2 threads 1.97, 6 threads 6.4, 8 threads 7.2 (two of them on
    slow cores), 16 threads 9.5; 4 threads with Hash 1024 4.09.
  - No false sharing: 0.002 reads a node hit a line that another core had just written.
  - At a fixed 100 ms a move the last of three helpers searches 0.08 ms after `go`. All have
    ended 0.45 ms after the answer, which is not on our clock.
  - 95% of the memory lies on huge pages. Without them 5% slower, with one thread and with four.
- Verdict: measured, kept as it is. No code changed.

### All threads on one search at the root (`exp/team`)

- Date: 2026-12-24 (ThreadLab).
- What and why: make the trees alike. All threads search one window at one
  depth; whoever has the answer first sets the next goal and the others drop
  theirs and follow. From depth 4 a move whose position another thread is
  searching waits until the others are done. One set of move histories.
- Measured, 4 threads: the main thread reaches the same depth with 1.48 +/-
  0.04 times fewer nodes than today's threads (300 positions; the common
  goal alone 1.24, with the waiting moves 1.31). At 25,000 nodes a thread
  +5.2 +/- 9.0 against `exp/threads` (1,600 games). On the real clock
  10+0.1, Hash 128, against `766c283`: **-12.3 +/- 8.5**, 1,216 games,
  Ptnml [0, 137, 377, 94, 0], H0, stopped early. There it was 1.5 plies
  deeper at every stage of the game and made 7% fewer nodes a second.
- Verdict: rejected. **Depth is not strength when several threads search:**
  they reach it by agreeing with each other. What they gave up is probably the
  width that makes the main thread's move better; 7% of speed is the smaller part.
- One thread was unchanged (bench 1369810).
- To anyone who lets the time management count the nodes of all threads: read
  the part before the whole. Read the other way round the engine sometimes
  moved at once, -95 +/- 28 in 60 pairs.
- Code: `exp/team`.

### Common move histories and a stricter hash table for several threads (`exp/threads`)

- Date: 2026-12-24 (ThreadLab).
- What and why: with more than one thread, all learn one set of move
  histories (corrections and the first plies stay with each thread), and a
  result one ply shallower no longer replaces a deeper one of the same
  position and search; with one thread it takes four plies, as before. Bench
  unchanged, cycles 0.999 of the base with one thread.
- Measured, 4 threads: 5.0 +/- 1.8% fewer nodes to the same depth on 1,251
  positions that took no part in the choice (histories 2.3 +/- 1.4%, hash
  table 3.0 +/- 1.4%). At 25,000 nodes a thread +10 +/- 17 (384 games).
  Nodes a second of four threads on two cores with common histories: level on
  three AMD EPYC (0.993 to 0.999, +/- 0.008), 0.945 +/- 0.007 on a Xeon 6975P.
  On the real clock 10+0.1, Hash 128: +3.7 +/- 9.4 (1,030 games, Ptnml [0,
  93, 320, 100, 2]); stopped for the test above, not by its
  line, and taken up again as `threads-4t-b`.
- Verdict: open.
- Also counted and left out, time to depth against today's four threads:
  common corrections 0.96, everything common 0.98, moves that wait while
  another thread searches their position 1.00, helpers that take the moves of
  a node in another order 1.01 (each +/- 0.03).
- Code: `exp/threads`; the hash table's line alone is `exp/threads-hash`.

### `rfp_margin` 90 instead of 75 (0.1.0 network)

- Date: 2026-12-14.
- What and why: a wider reverse-futility margin, from Damián's first
  screens.
- Measured: tune build `e3afd37`, paired v1 openings, one thread, 32 MiB:
  300 games at 3,000 nodes; 1000 games at 5,000 nodes on 500 unseen
  openings; 1000 games at 10,000 nodes on 500 more.
- Result: +41.9 +/- 36.2; +19.1 +/- 18.4 (408 W, 239 D, 353 L); +10.77 +/-
  18.45 (403 W, 225 D, 372 L). The lead shrank as nodes grew. It was
  measured against an evaluation about 2.2 times larger than the pinned
  size that followed.
- Verdict: inconclusive; no default change, then superseded by the SPSA
  tune. In the tuner's validation, `rfp_margin` 140 against 75 measured
  only -10.3 +/- 9.9 (3000 games, 5,000 nodes).

### `lmr_quiet_div` 270 (0.1.0 network)

- Date: 2026-12-14.
- Measured: 300 games at 3,000 nodes, same conditions as above.
- Result: -25.5 +/- 33.1.
- Verdict: inconclusive; superseded by the SPSA tune.

### Static evaluation into the hash table at once (audit G2)

- Date: 2026-12-16.
- What and why: a node cut by reverse futility, razoring, null move or
  ProbCut stored nothing, so a second visit ran the network again. The
  raw evaluation now goes into the table as soon as it is computed, as an
  entry with no bound (`BOUND_NONE`) that cannot cut, bound a score or pass
  the singular or ProbCut tests, and never replaces an entry for the same
  position. Pure speed: bench node count unchanged.
- Measured: bench speed on idle oci1, median of ten: 1745 against 1644
  nodes/ms (+6.1 %). Then node clock 10+0.1 (`NodeTime` each build's own median bench rate on
  idle oci1, `timemargin=60000`), oci1 (ARM, 46 cores), 0.2.5 network,
  book `MoruMori-v1.epd`, SPRT `0 10` normalised, base `main` at `0410f20`
  (bench 1233796, 1644 nodes/ms); NodeTime 1745 against 1644, 15 games at
  a time.
- Result: **+9.35 +/- 6.52** (nElo +19.89 +/- 13.85), 2416 games, W 506
  L 441 D 1469, pentanomial [7, 198, 743, 243, 17], LLR 2.98, H1.
- Verdict: adopted.
- Code: `c59612d` (branch `search/tt-eval`). Bench: 1233796.

### History updates from hash cutoffs (audit G3)

- Date: 2026-12-16.
- What and why: when a hash lower bound refutes a non-PV node with a quiet
  move, that move gets the bonus a searched cutoff gives (main and
  continuation history), and the opponent's quiet move into the node, if
  it was among its first three tries there, loses the same amount in
  continuation history. Bench 1241602.
- Measured: node clock 10+0.1 (`NodeTime` each build's own median bench rate on
  idle oci1, `timemargin=60000`), oci1 (ARM, 46 cores), 0.2.5 network,
  book `MoruMori-v1.epd`, SPRT `0 10` normalised, base `main` at `0410f20`
  (bench 1233796, 1644 nodes/ms); NodeTime 1600 against 1644 (median of ten benches;
  its tree costs a little more per node), 15 games at a time.
- Result: **-1.65 +/- 5.00** (nElo -3.47 +/- 10.50), 4206 games, W 790
  L 810 D 2606, pentanomial [12, 434, 1236, 404, 17], LLR -2.95, H0.
- Verdict: rejected.
- Code: branch `search/tt-cut-hist` (`48ae8d6`), not merged.
- To extend: bonus and malus are both the full cutoff bonus at the
  node's depth; the references scale them separately. The bonus alone, or
  a smaller malus, would be the next try.
- Done since: the new search has the bonus alone, with a tuned weight
  (`hist_hash` 40). In the first night's factorial of 2026-12-24 (`rules/all`,
  168 switches at once, 11,620 pairs, node clock 20+0.2,
  `scripts/factorial.py`): without it, `f_z_hash_lesson`, **+1.21 +/- 2.4**, so
  it earns nothing we can see. Closed.

### Quiescence in check keeps its losing captures (audit G14, step 1)

- Date: 2026-12-16.
- What and why: in check, once two evasions were tried, a quiet evasion
  ended the loop, which also dropped the losing captures the picker sorts
  after the quiets. Now only the quiets are skipped. Bench 1227998.
- Measured: node clock 10+0.1 (`NodeTime` each build's own median bench rate on
  idle oci1, `timemargin=60000`), oci1 (ARM, 46 cores), 0.2.5 network,
  book `MoruMori-v1.epd`, SPRT `0 10` normalised, base `main` at `0410f20`
  (bench 1233796, 1644 nodes/ms); NodeTime 1630 against 1644, 14 games at a time.
- Result: **-8.11 +/- 8.08** (nElo -16.96 +/- 16.88), 1628 games, W 271
  L 309 D 1048, pentanomial [10, 170, 488, 140, 6], LLR -2.96, H0.
- Verdict: rejected. Ending the loop early was not a defect worth fixing
  here: the extra captures cost more than they find.
- Code: branch `search/qs-check` (`7fdf9c6`), not merged.

### Quiescence move-count pruning (audit G14, step 2)

- Date: 2026-12-16.
- What and why: out of check, after two captures were searched, skip a
  further capture that is not a promotion, does not recapture on the
  square of the last move and does not give check. Built on `main`, not
  on step 1. Bench 1263778.
- Measured: node clock 10+0.1 (`NodeTime` each build's own median bench rate on
  idle oci1, `timemargin=60000`), oci1 (ARM, 46 cores), 0.2.5 network,
  book `MoruMori-v1.epd`, SPRT `0 10` normalised, base `main` at `0410f20`
  (bench 1233796, 1644 nodes/ms); same bench speed as `main` under equal load, so
  NodeTime 1644 for both; 14 games at a time.
- Result: **-3.39 +/- 5.89** (nElo -7.18 +/- 12.48), 2976 games, W 515
  L 544 D 1917, pentanomial [20, 280, 903, 279, 6], LLR -3.00, H0.
- Verdict: rejected.
- Code: branch `search/qs-prune` (`a1c172f`), not merged.

### Quiescence exchange threshold -50 (audit G14, step 3)

- Date: 2026-12-16.
- What and why: quiescence searched only captures with exchange value
  >= 0; with >= -50, even trades such as bishop for knight stay in. Built
  on `main`. Bench 1241896.
- Measured: node clock 10+0.1 (`NodeTime` each build's own median bench rate on
  idle oci1, `timemargin=60000`), oci1 (ARM, 46 cores), 0.2.5 network,
  book `MoruMori-v1.epd`, SPRT `0 10` normalised, base `main` at `0410f20`
  (bench 1233796, 1644 nodes/ms); NodeTime 1631 against 1644 (ratio of interleaved
  benches under load), 15 games at a time.
- Result: +0.30 +/- 5.51, 5736 games, W 1080 L 1075 D 3581 (counted from
  the log: fastchess printed no report when interrupted); trinomial
  estimate of the LLR about -2.1. Stopped by hand to give oci1 back to
  data generation.
- Verdict: not taken, closed (inconclusive then, no sign of a gain): the constant
  that asks this, `qs_see`, stands at 0 after three tunes.
- Code: branch `search/qs-see` (`b15d0e1`).

### Margins and reductions fitted to sampled searches (decision probes)

- Date: 2026-12-17. Damián's agent.
- What and why: on a random sample of its shortcuts the search also does the
  full search, and records whether the shortcut was wrong and what both ways
  cost. 6,000 positions of our own games; 4.30M reductions, 1.03M
  reverse-futility cuts, 7.7M quiet moves at the pruning rules, 0.61M
  captures in quiescence. Logistic and Poisson fits then give the rule that
  makes the fewest mistakes for its nodes (`train/probe/README.md`).
- What the samples say about 0.2.6:
  - Reverse futility: the odds of a wrong cut follow the lead in centipawns,
    not the depth: at 0-5 cp about 30% are wrong, at 45-60 about 3.5%, at
    110-150 about 0.7%, nearly the same at every depth from 1 to 12. Today's
    margin of 71 per ply is wrong in 3.5% of its cuts at depth 1 and in
    about 0.25% from depth 3 up.
  - Quiets at depth 9, move 6: those that lose material beat alpha in 0.24%
    of cases, the others in 2.54%, for the same reduction.
  - Move-count pruning drops moves that cost 70 nodes per success, the ones
    kept cost 182: the four quiet rules spend their nodes unevenly.
  - Quiescence drops the right captures: 27 to 34 nodes per success against
    4.5 for those it tries.
- Measured: 25,000 nodes, Hash 32, M2, book v3, against `main`.
  `f_rfp_fit` (flat margin of 100 cp shifted by 14 facts, to depth 12):
  **-116.0 +/- 14.6**, 1000 games, Ptnml [92, 170, 210, 24, 4].
  `f_lmr_fit` (nine facts about the move and its siblings):
  **-20.9 +/- 12.2**, 1000 games, Ptnml [25, 106, 285, 72, 12].
- Why reverse futility failed: offline it made 41% fewer wrong cuts while
  saving 1.6 times the nodes, but at depths 3 to 8 it made about five times
  as many as today. Those seem to cost far more than their number. A flat
  margin also repeats the same mistake at each iteration, where today's
  grows with depth and corrects it. With each depth held to the nodes it
  saves today, the 14 facts remove only 12% of the wrong cuts, nearly all at
  depth 1: the tuned rule has little left to give.
- Verdict: both rejected. The method is kept for ranking moves within a
  depth; `f_quiet_gate`, fitted under that constraint, is its own entry.
- Code: branch `experiment/factorial` (`src/probe.rs`, `train/probe/`).

### Factorial screen: 98 switches and 73 constants in the same games

- Date: 2026-12-17. Damián's agent, one night on the M2.
- What and why: an SPRT of one idea takes thousands of games, and we have far
  more ideas than machines. In `scripts/factorial.py` one side of each game
  pair plays with a random half of all ideas on, the other side with the other
  half, so every game says something about every idea, at the price of one
  match for all of them. 243 weights of a "feature bank" (linear terms over
  yes/no facts in eleven search decisions, `src/bank.rs`) rode along in the
  first part.
- Measured: node clock 1+0.01, `NodeTime` about 2000, each side charged for
  its switches' speed, Hash 16, book v3, 0.2.6 network, `main` at 9f2b256,
  7,390 games. Effects are on against off (high against low for a constant),
  shrunk towards zero by how widely effects of their kind spread.
- Check of the method: fitted on four fifths of the pairs, the summed effects
  predict the last fifth with slope 1.00 +/- 0.03 (one standard error).
- Clear losers, so nobody builds them again: `f_corr_raw`, `f_threat_corr`,
  `f_optimism`, `f_hist_exact`, `f_piece_corr`, `f_no_killer`, `f_lmr_ext`.
  Switches that looked bad were dropped along the way, so the ones with fewer
  pairs partly look bad because they were unlucky.
- Constants: the correction cap at 22 beat 48 by about 18, but 22 against
  `main`'s 32 showed nothing near the defaults (+0.2 +/- 4.7, 25k nodes).
- No clear single winner: apart from the losers, switches spread by only about
  3 Elo, and the best sit at +4 to +7 with 95% margins of 5 to 7. The bank's
  weights spread by about 1 Elo each; one night cannot tell them apart.
- **The effects do not add up.** The 34 best changes (21 switches, 13
  constants) summed to about +150 by the fit of that hour (the switches alone
  +96, or +49 with a prior that allows for a few big losers) and showed
  nothing on top of the quiet gate: gate alone
  +16.3 +/- 11.9, gate and the 34 changes +13.6 +/- 12.4 (25k nodes, 1000
  games each). The reason is in the design: the second side
  is the mirror image of the first, so half of every pair effect is added to
  each of its two switches. The figures describe a set of changes against
  its complement, not against `main`. The held-out check cannot notice,
  since its pairs are mirrored as well. Use the screen to drop ideas, not
  to forecast, and play every winner directly against `main`.
- Verdict: method kept as a filter; nothing adopted from it directly.
- What became of the best rows (2026-12-25). Closed, gains at 1+0.01 that faded:
  `f_rfp_ttq`, `f_refute_lmr`, `f_refute_order` and `f_lmr_ttval` (about +2 at
  3+0.03, +/- 4.7), `f_post_lmr` and `f_qs_see` (level at 60+0.6), `lmp_mul` 130
  (-1.2 +/- 4.9 at 10+0.1). In the new search in a form of its own, with tuned
  weights: `f_threat_hist`, `f_low_ply`, `f_halfmove`, `f_fh_damp`,
  `f_hist_age`, `f_ttcut_hist`. In the first night's factorial of 2026-12-24
  (168 switches at once, 11,620 pairs, node clock 20+0.2,
  `scripts/factorial.py`): without the history of the first plies (`f_z_low`)
  -1.90 +/- 3.0; **without the killer move (`f_z_killer`) +3.22 +/- 2.7**, where
  `f_no_killer` lost 8.5 +/- 5.9 here.
- Code: branch `experiment/factorial` (`scripts/factorial.py`, all switches in
  `src/params.rs`). The raw pairs are on Damián's Mac,
  `data/factorial-20261217/`.

| Switch | Elo, on against off (95%) | Game pairs | What it does |
|---|---|---|---|
| `f_rfp_ttq` | +7.2 +/- 4.9 | 3278 | no reverse futility when the hash move is quiet |
| `f_refute_lmr` | +6.8 +/- 6.0 | 2160 | after a reply that takes another piece of ours, later moves must deal with it |
| `f_threat_hist` | +6.7 +/- 4.6 | 3695 | quiet history split by attacked squares |
| `f_lmr_ttval` | +6.4 +/- 4.6 | 3695 | less at former PV nodes whose hash score beats alpha |
| `f_post_lmr` | +6.2 +/- 4.6 | 3695 | continuation histories learn whether a reduced move held |
| `f_tm_fall` | +6.1 +/- 4.6 | 3695 | more time when the root score falls |
| `f_refute_order` | +6.0 +/- 6.0 | 2160 | ... and moves of that piece come first |
| `f_fit_back` | +5.3 +/- 10.9 | 550 | moves straight back and into pawn attacks more, recaptures less |
| `f_fit_loses` | +5.2 +/- 10.9 | 550 | quiets that lose material are reduced a ply more than the rest |
| `f_qs_see` | +5.1 +/- 4.6 | 3695 | one exchange evaluation per capture in quiescence |
| `f_se_mc_ret` | +4.9 +/- 6.0 | 2160 | multi-cut returns a score between its bound and beta |
| `f_tt_failed` | +4.8 +/- 6.0 | 2160 | the hash move failed at an expected cut node: reduce the rest less |
| `f_lmr_all` | +4.2 +/- 4.9 | 3278 | half a ply more at expected all-nodes |
| `f_hist_age` | +4.2 +/- 4.6 | 3695 | butterfly history shrinks by a quarter between moves |
| `f_ttcut_hist` | +4.0 +/- 6.0 | 2160 | a hash cutoff rewards its quiet move |
| `f_fh_damp` | +3.8 +/- 4.6 | 3695 | Fail-high damping: pull scores above beta towards beta |
| `f_tempo_hist` | +3.8 +/- 4.9 | 3278 | evaluation-swing history measured from the usual tempo swing |
| `f_low_ply` | +3.6 +/- 4.6 | 3695 | a table of its own for the first four plies |
| `f_rfp_deep` | +3.3 +/- 4.6 | 3695 | reverse futility up to depth 12, margin growing faster |
| `f_corr_grav` | +3.2 +/- 4.6 | 3695 | correction tables: gravity update |
| `f_ttcut_prior` | +3.1 +/- 6.0 | 2160 | a hash cutoff blames the early quiet move that allowed it |
| `f_hist_stat` | +2.6 +/- 6.0 | 2160 | histories are rewarded with the surprise, not the depth alone |
| `f_lmr_eval` | +2.4 +/- 4.6 | 3695 | more the further the evaluation is below alpha |
| `f_ldse` | +2.0 +/- 4.6 | 3695 | shallow extension of the hash move when behind alpha |
| `f_volatile` | +2.0 +/- 4.9 | 3278 | half a ply less after a move that swung the evaluation |
| `f_improving_tt` | +2.0 +/- 6.0 | 2160 | improving is judged by the hash-sharpened evaluation |
| `f_fit_hit` | +1.9 +/- 10.9 | 550 | with a piece attacked: saving it is reduced less, anything else more |
| `f_small_probcut` | +1.8 +/- 4.6 | 3695 | a nearly deep enough hash bound far above beta cuts |
| `f_halfmove` | +1.4 +/- 4.6 | 3695 | evaluation fades as the fifty-move counter runs |
| `f_threat_lmr` | +1.3 +/- 5.4 | 2678 | the ordering's threat score in reductions and history pruning |
| `f_asp_avg` | +1.3 +/- 4.6 | 3695 | aspiration window around a running average |
| `f_rfp_worse` | +1.3 +/- 4.6 | 3695 | reverse futility: smaller margin when the opponent got worse |
| `f_fut_hist` | +1.2 +/- 8.1 | 1143 | futility counts the history of the move |
| `f_rfp_fork` | +1.0 +/- 4.6 | 3695 | reverse futility: a ply more margin with two pieces attacked |
| `f_one_reply` | +0.8 +/- 6.0 | 2160 | the only legal evasion is extended |
| `f_pawn_hist` | +0.6 +/- 4.6 | 3695 | quiet history by pawn structure |
| `f_root_nodes` | +0.3 +/- 4.9 | 3278 | root quiets ordered by the nodes they took before |
| `f_qs_ttpv` | +0.2 +/- 4.6 | 3695 | quiescence keeps the PV flag |
| `f_nmp_hang` | +0.0 +/- 4.6 | 3695 | no null move when the attacked piece is worth the lead |
| `f_pawn7_ext` | +0.0 +/- 6.0 | 2160 | safe pawn moves to the seventh rank are extended |
| `f_iir_tt` | -0.1 +/- 4.6 | 3695 | reduce too when the hash entry is far shallower |
| `f_iir_pv2` | -0.2 +/- 6.0 | 2160 | no hash move at a deep PV node: two plies less |
| `f_qs_fut_see` | -0.3 +/- 4.9 | 3278 | quiescence: below alpha only captures that win material |
| `f_rfp_verify` | -0.3 +/- 6.0 | 2160 | reverse futility two to five plies deeper when quiescence confirms it |
| `f_gate_hit` | -0.4 +/- 10.9 | 550 | the gate knows which pieces stand attacked |
| `f_qs_fork` | -0.7 +/- 4.9 | 3278 | quiescence: standing pat with two pieces attacked is worth less |
| `f_hindsight` | -0.7 +/- 4.6 | 3695 | a ply more or less after the fact, from the reduction and the evaluation swing |
| `f_lmr_nott` | -0.7 +/- 4.6 | 3695 | a ply more at cut nodes without a hash move |
| `f_hist_init` | -0.7 +/- 4.9 | 3278 | continuation history starts below zero |
| `f_lmrd_hist` | -0.8 +/- 5.4 | 2678 | pruning depth of quiets moves with their history |
| `f_tm_complex` | -0.8 +/- 6.0 | 2160 | more time when the search disagrees with the evaluation |
| `f_lmp_pv` | -0.8 +/- 8.1 | 1143 | more quiets tried on the principal variation |
| `f_recap_ext` | -0.9 +/- 5.2 | 2913 | PV: extend a recapturing hash move |
| `f_prior_capt` | -1.1 +/- 4.9 | 3278 | a capture after which every reply fails low gains history |
| `f_se_pv` | -1.2 +/- 4.6 | 3695 | singular: double extension at PV nodes, larger margin |
| `f_small_probfail` | -1.2 +/- 6.0 | 2160 | a stored score far below alpha from almost this depth is believed |
| `f_malus_first` | -1.3 +/- 6.0 | 2160 | a failed hash move is penalised twice |
| `f_nmp_cut` | -1.5 +/- 4.6 | 3695 | Null move only at expected cut nodes |
| `f_razor_deep` | -1.6 +/- 6.0 | 2160 | razoring at every depth with a margin growing with its square |
| `f_fut_best` | -1.7 +/- 5.4 | 2678 | futility raises the best score to its estimate |
| `f_capt_fut` | -2.0 +/- 4.9 | 3330 | futility pruning of captures |
| `f_tm_early` | -2.2 +/- 6.5 | 1795 | more time in the first forty plies, less later |
| `f_se_ttpv` | -2.2 +/- 4.9 | 3330 | singular: wider margin at former PV nodes |
| `f_evalhist_once` | -2.4 +/- 5.4 | 2678 | evaluation-swing history on the first visit only |
| `f_probcut_imp` | -2.6 +/- 5.4 | 2678 | ProbCut: smaller margin when improving |
| `f_fit_sib` | -2.8 +/- 10.9 | 550 | more once a move has landed far from the static evaluation |
| `f_nmp_improve` | -2.9 +/- 6.0 | 2160 | null move reduces more when improving |
| `f_qs_exact` | -3.3 +/- 5.4 | 2678 | Quiescence stores exact bounds at PV nodes |
| `f_lmr_root` | -3.3 +/- 5.9 | 2261 | a ply less reduction at the root |
| `f_killer_keep` | -3.5 +/- 6.6 | 1795 | killers survive from one node to its neighbours |
| `f_hist_malus` | -3.5 +/- 5.4 | 2678 | later quiets lose less than the first |
| `f_ttpv_prop` | -3.7 +/- 5.4 | 2678 | a node that fails low inherits its parent's PV flag |
| `f_hist_margin` | -3.7 +/- 5.4 | 2678 | bonus of one depth more when beta was beaten clearly |
| `f_qs_checks` | -3.8 +/- 8.1 | 1143 | quiescence tries up to three safe quiet checks at its first ply |
| `f_rfp_ttpv` | -3.9 +/- 5.4 | 2678 | No reverse futility pruning at nodes that were once on a PV |
| `f_cont_corr` | -3.9 +/- 5.4 | 2678 | correction by the last two moves |
| `f_tm_instab` | -4.0 +/- 5.4 | 2678 | more time while the best move keeps changing |
| `f_draw_jitter` | -4.2 +/- 8.0 | 1143 | draws score -1, 0 or 1 |
| `f_fl_damp` | -4.2 +/- 8.1 | 1143 | scores far below alpha are pulled towards it |
| `f_lmr_one_more` | -4.4 +/- 8.1 | 1143 | the second move is never reduced |
| `f_capt_victim` | -5.0 +/- 8.1 | 1143 | captures of valuable pieces are reduced less |
| `f_tt_cutnode` | -5.0 +/- 5.4 | 2678 | shallow hash cutoffs only where the node type agrees |
| `f_see_hist` | -5.3 +/- 5.4 | 2678 | exchange pruning of captures moves with their history |
| `f_corr_lmr` | -5.7 +/- 5.9 | 2261 | reduce a little less where the evaluation needed correcting |
| `f_counter` | -6.2 +/- 8.1 | 1143 | the last refutation of the opponent's move is tried after the killer |
| `f_lmr_frac` | -6.4 +/- 5.4 | 2678 | table and history term in 1/1024 ply |
| `f_cut_prior` | -7.1 +/- 8.1 | 1143 | a first-move cutoff blames the early quiet move that allowed it |
| `f_null_threat` | -7.5 +/- 8.0 | 1143 | the null move's refutation names the threatened piece too |
| `f_fut_check` | -7.6 +/- 5.4 | 2678 | futility spares direct checks |
| `f_lmr_ext` | -8.3 +/- 5.4 | 2678 | a negative reduction extends by one ply |
| `f_no_killer` | -8.5 +/- 5.9 | 2261 | order without the killer move |
| `f_check_ext` | -8.7 +/- 8.1 | 1143 | safe checks are extended near the horizon |
| `f_corr_margin` | -9.0 +/- 8.1 | 1143 | margins grow with the size of the correction |
| `f_piece_corr` | -14.7 +/- 5.4 | 2678 | correction history for minor and major pieces |
| `f_hist_exact` | -16.1 +/- 5.9 | 2261 | a new best move below beta at a PV node teaches the histories too |
| `f_optimism` | -18.2 +/- 5.9 | 2261 | evaluation shifted by the last search score |
| `f_threat_corr` | -40.4 +/- 8.7 | 923 | correction by what cheaper pieces attack, both sides |
| `f_corr_raw` | -100.8 +/- 8.1 | 1143 | corrections learn the error of the raw evaluation |

| Constant | Low, high | Elo, high against low (95%) | Game pairs |
|---|---|---|---|
| `corr_cap` | 22, 48 | -17.4 +/- 4.7 | 2913 |
| `lmp_mul` | 75, 130 | +11.7 +/- 5.1 | 2261 |
| `lmp_base` | 1, 6 | +10.6 +/- 5.2 | 2261 |
| `hist_w_main` | 11, 22 | -9.8 +/- 4.7 | 2913 |
| `se_depth` | 7, 9 | -8.2 +/- 4.7 | 2913 |
| `gate_pv` | 0, 800 | +7.2 +/- 7.3 | 652 |
| `gate_gap_pct` | 75, 130 | -7.1 +/- 7.3 | 652 |
| `gate_shift` | -500, 500 | +6.6 +/- 7.3 | 652 |
| `malus_pct` | 70, 140 | +6.1 +/- 4.7 | 2913 |
| `gate_tilt` | -120, 120 | +5.9 +/- 6.6 | 1017 |
| `tm_hard` | 30, 55 | +5.6 +/- 4.5 | 3278 |
| `tm_div` | 19, 26 | +5.6 +/- 4.5 | 3278 |
| `qs_evasions` | 1, 3 | -5.4 +/- 4.5 | 3278 |
| `lmr_min_depth` | 2, 3 | +5.2 +/- 5.2 | 2160 |
| `ev_scale5` | 900, 1160 | +5.1 +/- 4.7 | 2913 |
| `ev_scale6` | 900, 1160 | +4.7 +/- 4.5 | 3278 |
| `ev_scale3` | 900, 1160 | -4.5 +/- 4.4 | 3278 |
| `hist_w_four` | 11, 22 | -3.9 +/- 4.5 | 3278 |
| `rfp_ret` | 30, 75 | +3.6 +/- 5.2 | 2160 |
| `prior_pct` | 60, 160 | +3.5 +/- 4.4 | 3278 |
| `ev_scale4` | 900, 1160 | +3.1 +/- 4.5 | 3278 |
| `se_tt_depth` | 2, 4 | +3.1 +/- 4.5 | 3278 |
| `se_neg_beta` | 1, 3 | +2.8 +/- 4.5 | 3278 |
| `ev_scale0` | 900, 1160 | +2.7 +/- 4.4 | 3278 |
| `see_quiet_depth` | 6, 11 | -2.7 +/- 5.1 | 2261 |
| `tm_inc` | 60, 92 | -2.6 +/- 4.4 | 3278 |
| `se_neg_cut` | 1, 3 | +2.6 +/- 4.5 | 3278 |
| `nmp_verify` | 11, 20 | -2.6 +/- 4.5 | 3278 |
| `see_noisy_depth` | 6, 11 | +2.5 +/- 4.5 | 3278 |
| `asp_div` | 9000, 28000 | +2.3 +/- 4.5 | 3278 |
| `nmp_slope` | 280, 420 | +2.3 +/- 4.5 | 3278 |
| `hist_w_one` | 11, 22 | -2.3 +/- 4.4 | 3278 |

### One fitted gate for quiet moves

- Date: 2026-12-17. Damián's agent.
- What and why: four rules prune quiet moves (move count, futility, history,
  exchanges), each with its own threshold. Sampled searches show they spend
  their nodes unevenly: moves dropped by the move count alone would have cost
  70 nodes per success, the moves kept cost 182. The gate is one estimate, the
  log-odds that the move beats alpha, from depth, number of moves tried, the
  static evaluation's lead over alpha, and history, fitted to 7.7M of our own
  sampled quiets (half of them used). It replaces the first three rules; the
  exchange test stays for moves near the threshold. On held-out positions it
  finds 109% of the successes for the same nodes at each depth.
- Build: `src/gate.rs`, two lookup tables. Bench 970207 (`main` 1066889). To
  depth 15 it searches 21% fewer nodes than `main` at the same speed (x1.001,
  median of seven runs on the idle M2; about 2.5% slower on bench 13).
- The allowance must grow with depth. The first form aimed at 90% of today's
  nodes and allowed 52 quiets at depth 6 but 25 at depth 14 (level
  evaluation, neutral history), so deeper iterations dropped moves that
  earlier ones had searched. The branch has the form that spends today's
  nodes at each depth: 109 at depth 6, over 200 from depth 8.
- Measured, M2, book v3, 0.2.6 network, against `main` at 9f2b256:
  - 25,000 nodes, first form (`gate_gap` 100, `gate_pv` 0): **+16.3 +/- 11.9**,
    1000 games, Ptnml [11, 73, 299, 92, 25].
  - 25,000 nodes, first form inside `climb.py` with other changes drawn at random, games
    against the defaults: with the gate +29.6 +/- 14.7 (375 pairs), without it
    +4.0 +/- 16.3 (303 pairs).
  - 100,000 nodes, the same, mostly the first form: with the gate +7.6 +/- 15.3 (228 pairs), without
    it +0.0 +/- 26.9 (44 pairs).
  - Node clock 3+0.03, `NodeTime` 2000, final form, in the same games as the
    small changes below: **-0.9 +/- 3.8**, 2,526 pairs.
- Reading: the gain belongs to short searches. At 3+0.03 nothing is left of
  it (in a mirrored design, see the factorial screen for what that hides).
- Verdict: rejected for `main`.
- Code: branch `experiment/quiet-gate` (one commit on 9f2b256, tests pass).
- Checked because a test failed: mates in plain endings. `finds_forced_mates`
  needs depth 27 for its KQ against K position, where `main` needs 22 (the
  test now allows 30). Over 60 random positions each of Q, R, Q+R and B+B
  against a bare king, searched to depth 24 with the network, the gate sees
  181 of 240 mates and `main` 176; with queen and rook it sees them at depth 7
  instead of 5 (median).
- To extend: its eight constants have SPSA steps. They were fitted to sampled
  searches and never tuned by games at a clock.

### Three pairs of small changes, played together at 3+0.03 (`search/small-changes`)

- Date: 2026-12-17. Damián's agent.
- What: six changes that looked good in the screens of that night, fixed
  before this match began, in three pairs.
  - `hist`: quiet history split by attacked squares (`f_threat_hist`, in
    `main` and off), and quiets tried before a cutoff lose 140% of the bonus.
  - `scores`: a multi-cut returns half way between its bound and beta, and
    reverse futility returns beta plus three quarters of the lead, not half.
  - `reduce`: quiets that lose material are reduced a ply more, quiets that
    give check no longer a ply less.
- Measured: one match, M2, node clock 3+0.03, `NodeTime` 2000 scaled by each
  side's own speed, Hash 16, book v3, 0.2.6 network, `main` at 9f2b256. In
  every pair of games one side plays with a random half of the groups and the
  other side with the rest. 2,526 pairs (5,052 games); the first 902 had the
  three pairs as one group.

| Group | Elo (95%) |
|---|---|
| **the three pairs together** | **+7.7 +/- 4.9** |
| `hist` | +4.0 +/- 4.2 |
| `f_post_lmr` | +3.1 +/- 4.7 |
| time: `f_tm_fall` and `tm_hard` 55 | +2.8 +/- 3.8 |
| `scores` | +2.6 +/- 4.2 |
| `f_rfp_ttq` | +2.0 +/- 4.7 |
| `f_refute_lmr` and `f_refute_order` | +2.0 +/- 4.7 |
| `f_lmr_ttval` | +1.6 +/- 4.7 |
| `reduce` | +1.1 +/- 4.2 |
| quiet gate | -0.9 +/- 3.8 |

- The two parts of the match agree: +6.8 +/- 6.6 in the first 902 pairs,
  +9.5 +/- 7.8 in the rest.
- **Direct match on the real clock, clean build against `main`:
  -7.0 +/- 7.4**, 3+0.03, 1,437 games (718 pairs), Hash 32, 7 games at a time
  on the M2, Ptnml [5, 115, 508, 84, 6], no losses on time.
- Why the two disagree by more than chance easily allows (about 3.2 standard
  errors): not settled. Two known errors favour the first figure. The clean
  build is 3.9% slower than `main` on the idle M2 (3.29M against 3.42M nodes
  per second), and the match charged it 1.7%. And as in the factorial screen,
  half of each pair effect with the other groups is inside the +7.7, which is
  therefore not a figure against `main`. The same holds for every row of the
  table.
- Verdict: not taken, closed on 2026-12-25 (before: not confirmed, not for `main`).
  The direct match on the real clock counts, and every rule the six changes touch
  has been rewritten since.
- Code: branch `search/small-changes`, three commits on 9f2b256, one per pair,
  benches 1123932, 1120958, 1127472. Each bench equals that of the tune build
  that played.

### Search near the defaults (`scripts/climb.py`)

- Date: 2026-12-17. Damián's agent.
- What and why: the factorial screen cannot see how changes combine. Here
  both sides play settings drawn from a model with one effect per change and a
  small one per pair of changes, and about a third of the pairs have the
  defaults on one side, so the total is always measured directly.
- Measured: 25,000 nodes, 55 changes, 3,354 pairs: settings against the
  defaults **+18.2 +/- 11.0** (678 pairs). 100,000 nodes, eleven groups of
  changes, 847 pairs: **+6.4 +/- 13.5** (272 pairs). Nothing but the quiet
  gate stands out; every other change is within +/- 5 of zero.
- Verdict: method kept (`experiment/factorial`). Read its direct games, not
  the model's figure for its best setting, which is far too high (+81 while
  the direct games said +20).

### Hash table under pressure (offline)

- Date: 2026-12-17. Damián's agent.
- What and why: at 40/15 a search writes several times more entries than the
  table holds, a state our matches never reach. Would a better replacement
  rule or smaller entries help there?
- Measured: nodes to a fixed depth over our own positions, against a 64 MB
  table. Depth 14, 120 positions, 0.75 entries per node: x0.994 +/- 0.029.
  Depth 18, 60 positions, 0.59 entries per node: x0.976 +/- 0.057; 0.15
  entries per node: x0.973 +/- 0.078.
- Verdict: nothing to gain; the four-entry buckets lose nothing we can see.

### Upcoming repetition by cuckoo tables (audit G1)

- Date: 2026-12-16.
- What and why: a non-root node whose side to move can return to a
  position `is_draw` would score as a repetition raises alpha to 0
  (cuckoo tables of the 3668 reversible non-pawn moves). Not in the
  excluded-move search or quiescence. Damián's agent. Bench 1066997
  (`main` at v0.2.6, 1083340).
- Measured: node clock 10+0.1, `timemargin=60000`, oci3 (ARM, 46 cores,
  datagen paused), 0.2.6 network, book `MoruMori-v1.epd`, SPRT `0 10`
  normalised, base `main` at `fd2224c`, 44 games at a time. NodeTime: the
  level is `main`'s median bench on idle oci3 (1659 nodes/ms), scaled by
  each build's median bench ratio on x86 (nimue; no fully idle P-core, so
  interleaved benches on the idle hyperthread siblings 1, 3, 5, 7):
  1660 against 1659.
- Result: **+1.10 +/- 3.57** (nElo +2.33 +/- 7.52), 8192 games (the whole
  book, both colours), W 1541 L 1515 D 5136, pentanomial
  [40, 747, 2497, 771, 41], LLR -1.82, no decision.
- Verdict: superseded, closed. The question came back as "A node that can repeat is
  worth at least the draw", and that rule is in `main` (`78e9adb`, `1355fb6`). Here:
  inconclusive, not merged; whatever it gains is below what `0 10`
  can see in one pass of the v1 book. G1b (`search/cuckoo-qs`, the test
  in quiescence too, against G1) was not run, as agreed only after a pass.
- Code: branch `search/cuckoo` (`4548e4e`, on 0.2.6; first version
  `6d167e7`).

### Threat-aware quiet ordering and a check bonus (audit G5)

- Date: 2026-12-16.
- What and why: at quiet generation the picker works out what the
  opponent's pawns, minors and rooks attack. A quiet move gets
  `order_check` (8192) for a direct check, and piece value *
  `order_threat` / 32 for taking an attacked piece out of reach of the
  cheaper attackers, or loses as much for walking into such an attack.
  Ordering only: pruning and LMR still read the plain history. Damián's
  agent. Bench 1113152 (`main` at v0.2.6, 1083340).
- Measured: node clock 10+0.1, `timemargin=60000`, oci3 (ARM, 46 cores,
  datagen paused), 0.2.6 network, SPRT `0 10` normalised, base `main` at
  `fd2224c`, 44 games at a time. Book v3 (`OPENINGS=v3`, 8192 lines made
  once by `main` at `201eb1c`, shared by every test of this queue).
  NodeTime 1579 against 1659 (level: `main`'s median bench on idle oci3;
  ratio: median benches on nimue x86, 0.952).
- Result: **+7.59 +/- 5.22** (nElo +20.94 +/- 14.38), 2242 games, W 976
  L 927 D 339, pentanomial [1, 113, 851, 148, 8], LLR 2.98, H1, in 28
  minutes. The v3 book: 15% draws, against 63% on v1 in the G1 test.
- Verdict: adopted.
- Code: merge `22a82d1` (branch `search/threat-order`, `2b44e58`).
  Bench: 1113152.

### Prior-move bonus after a fail low, weighted (audit G4)

- Date: 2026-12-16.
- What and why: when no move raises alpha (not at the root, not in the
  excluded-move search), the opponent's quiet move into the node gets a
  history bonus: half the cutoff bonus for each of depth > 6, a PV or
  expected cut node, and a move numbered above 10 in its node;
  continuation rows fully, butterfly history half. Our earlier
  `f_prior_hist` (every such move, full bonus) lost -22.2 at 20k nodes;
  the references condition and weight it. Damián's agent.
- Measured: node clock 10+0.1, `timemargin=60000`, oci3 (ARM, 46 cores,
  datagen paused), 0.2.6 network, SPRT `0 10` normalised, 44 games at a
  time, book v3 (the queue's 8192 lines), base `main` at `22a82d1` (bench
  1113152). NodeTime 1615 against 1616 (level: base's median bench on
  idle oci3; x86 bench ratio on nimue 0.9992).
- Result: **+4.48 +/- 3.54** (nElo +12.65 +/- 9.99), 4650 games, W 1985
  L 1925 D 740, pentanomial [3, 247, 1769, 299, 7], LLR 2.95, H1.
- Verdict: adopted.
- Code: merge `ed007e4` (branch `search/prior-bonus`, `a952392`); the
  merged `search.rs` is byte for byte the tested one. Bench 1066889.

### `f_nmp_fl`: one ply less after a null move that only just failed low

- Date: 2026-12-17.
- What and why: the idea of Stockfish 96b1f64e, our own code: when the null
  move fails low by less than `nmp_fl_margin` (20 cp), search the node one
  ply shallower. Damián's agent.
- Measured: SPRT `0 10`, node clock 10+0.1 at rate 2900, `f_nmp_fl=1`
  against off in the tune build of `search/nmp-fl` `b5738fe` (bench 1142237
  off, 1103295 on), book v4, oci5, 24 at a time.
- Result: **H0, -20.02 +/- 11.85** (nElo -41.2 +/- 24.4), 782 games, W 175
  L 220 D 387, Ptnml [3, 107, 214, 66, 1], LLR -2.96.
- Verdict: rejected. A clear loss, so the 60+0.6 run was not played; other
  margins were not tried.
- Code: branch `search/nmp-fl` `b5738fe`, not in `main`.

### `lmp_mul` 130: later late-move pruning

- Date: 2026-12-17.
- What and why: the largest effect of the factorial screen nobody had
  followed up: 30% more quiet moves before late-move pruning stops them.
- Measured: SPRT `0 10`, node clock 10+0.1, `lmp_mul=130` against 100 in
  the tune build of `search/tunables` `e9fe673`, book v4, oci5, 24 at a time.
- Result: **H0, -1.23 +/- 4.86** (nElo -2.5 +/- 9.8), 4,820 games, W 1182
  L 1199 D 2439, Ptnml [15, 536, 1328, 513, 18], LLR -2.99.
- Verdict: rejected. The screen's gain did not repeat.
- Code: an option of branch `search/tunables` `e9fe673`; nothing in `main`.

### `f_se_alt`: the singular search's alternative move tried second

- Date: 2026-12-17 (Damián's agent).
- What and why: when the singular search (the hash move excluded) finds a
  quiet move that also beats the bound, try that move right after the hash
  move. At depth 18 on 250 positions, whenever a move other than the hash
  move turned out best at such a node, it was that one in 61% of cases
  (the killer we try there: 3%); nodes to depth 17 x1.02 +/- 0.03.
- Measured: SPRT `0 10`, node clock 10+0.1, `f_se_alt=1` against off in
  the tune build of `search/singular-alt` `721da9d` (bench 1066889), book
  v4, oci6, 24 at a time.
- Result: **H0, -2.77 +/- 5.71** (nElo -5.7 +/- 11.7), 3,384 games, W 837
  L 864 D 1683, Ptnml [8, 382, 941, 351, 10], LLR -2.99.
- Verdict: rejected. Better ordering at those nodes did not show in
  games; at a long clock it was not tried.
- Code: branch `search/singular-alt` `721da9d`, not in `main`.

### Singular extension from depth 6 instead of 8 (audit G13, first step)

- Date: 2026-12-16.
- What and why: the references test the hash move for singularity from
  depth 5 to 7 (Weiss measured +11.5 / +3.2 for lowering its gate); ours
  started at 8. Only the gate changed. Damián's agent.
- Measured: as G4 (oci3, v3 book, base `22a82d1`). NodeTime 1564 against
  1574 (ratio 0.9936). Build bench 1247202.
- Result: **+0.81 +/- 2.21** (nElo +2.21 +/- 6.01), 12826 games, W 5396
  L 5366 D 2064, pentanomial [26, 748, 4835, 778, 26], LLR -2.97, H0.
- Verdict: rejected, not merged.
- Code: branch `search/se-depth` (`a3f8c41`, merged with 0.2.6 in
  `3f5df4a`).

### Continuation history 3 and 6 plies back at half weight (audit G11, first step)

- Date: 2026-12-16.
- What and why: quiet ordering, pruning and reductions read five
  continuation rows (1, 2, 3, 4 and 6 plies back) instead of three; the
  two new ones count half and get half the update. About 3% slower per
  node. Damián's agent.
- Measured: as G4 (oci3, v3 book, base `22a82d1`). NodeTime 1478 against
  1486 (ratio 0.9948). Build bench 1032801.
- Result: **+0.64 +/- 2.38** (nElo +1.74 +/- 6.52), 10922 games, W 4617
  L 4597 D 1708, pentanomial [19, 643, 4115, 667, 17], LLR -2.95, H0.
- Verdict: rejected, not merged.
- Code: branch `search/cont-plies` (`54595af`, merged with 0.2.6 in
  `1a9b62f`).

### One ply less after each new best at a PV node (audit G18)

- Date: 2026-12-16.
- What and why: at a PV node, each move that raises alpha takes one ply
  off the search of the remaining moves. Damián's agent. Build bench
  848471.
- Measured: as G4 but on oci1 (ARM, 46 cores), base `22a82d1`, NodeTime
  1539 against 1561 (ratio 0.9860); started 19:55 UTC, log
  `oci1:~/dsprt/alpha.log`, result line in nimue `~/dsprt/results.txt`.
- Result: **-3.52 +/- 5.03** (nElo -9.59 +/- 13.71), 2,468 games, W 1030
  L 1055 D 383, LLR -2.98: H0.
- Verdict: rejected; not merged.
- Code: branch `search/alpha-raised` (`c15b188`).

### `main` with G4 and G5 against 0.2.6 (real clock and gauntlet)

- Date: 2026-12-16/17. Alex's agent.
- What and why: the two search changes that passed their node-clock
  SPRTs (G5 `22a82d1`, G4 `ed007e4`), together, measured on the real
  clock and against outside engines before any release.
- Measured: `main` (engine as at `8610980`/`d6ad8e1`, bench 1066889)
  against v0.2.6, 10+0.1, 600 games, oci6. Modern gauntlet
  (`scripts/gauntlet.sh`, 60+0.6, 60 games per opponent, `openings` v1,
  oci5), the same conditions as 0.2.6's oci5 row in `HISTORY.md`; log
  `oci5:~/gauntlet-main-8610980-60s.log`.
- Result: **+20.9 +/- 12.4** against 0.2.6. Gauntlet **3609 +/- 28** on
  the Blitz scale and 3497 on the 40/15 one, where 0.2.6 measured 3590
  and 3477 under the same conditions.
- Verdict: adopted (both changes are in `main`).

### "Slow brain": a second, far heavier network at one node in 1,600 (ceiling test)

- Date: 2026-12-22. Alex's agent.
- What and why: a network of ours too slow for every node, asked only at
  nodes with 13 or more plies left; its difference from the static
  evaluation would shift every static evaluation below that node. Before
  training one, its place was taken by our own search of 2,000 nodes from an
  empty table, whose nodes were not charged, so the test was meant as a
  ceiling. Limit set beforehand: under +40 the idea is dead.
- Measured: against `main` (bench 992849 both, the UCI front end switches
  it on), node clock 10+0.1, Hash 64, book v4, free lane, 2,000 games each,
  no time losses:
  - `test/brain-flow2k`, correction inherited: **-297.95 +/- 12.44**, Ptnml
    [447, 498, 53, 2, 0] (run 51045347761).
  - `test/brain-local2k`, only the asked node shifted: **+0.69 +/- 7.09**,
    Ptnml [1, 210, 575, 212, 2] (run 51045369629).
  - `test/brain-flow20k` (20,000 nodes) was cancelled unfinished once the
    control had answered.
- Reading: free knowledge at the deep nodes is worth nothing by itself, and
  handing it down does great harm. The harm may be the stand-in's: a
  search's score holds tactics that are gone one move later, which a
  positional network's would not. Not separated.
- Verdict: rejected. Code: the three `test/brain-*` branches.

### Which margins are wrong with a network trained on captures (2026-12-22)

- Date: 2026-12-22. Alex's agent.
- What and why: the search was tuned around networks that never saw a
  position with a capture pending. `rv768-n` did (see Training). Which
  shortcuts are wrong with it?
- Measured: 40 gauntlet positions, 3M nodes each, 128 MB hash, once with
  0.2.9's net and once with `rv768-n`, search of `e2e0968`. One decision in
  16 near a threshold was searched in full instead. Share of wrong shortcuts
  0 to 30 cp past today's threshold:

  | Rule | 0.2.9's net | `rv768-n` |
  |---|---|---|
  | Quiescence futility, pawn | 6.7% | 3.8% |
  | Quiescence futility, minor piece | 18.4% | 1.8% |
  | Quiescence futility, rook or queen | 26.7% | 2.0% |
  | Razoring | 2.9% | 1.3% |
  | Reverse futility, winning capture pending | 5.2% | 8.6% |
  | Reverse futility, nothing pending | 16.6% | 16.8% |
  | Reverse futility, own piece hanging | 25.6% | 27.5% |
  | Null move | 2.2% | 2.7% |
  | Quiet futility | 1.2% | 1.5% |

- Before that, 30 positions at 2M nodes: where a capture fails high the
  evaluation is wrong by 193 cp with 0.2.9's net and 133 with `rv768-n`.
  Letting the correction tables learn from those nodes too
  (`test/capture-aware`, `440ecea`) brought it from 136 to 129 after
  correction, but the wrong cuts of reverse futility rose from 6.50 to 9.56%
  at depth 1 and from 1.77 to 2.50% at depth 2. That part was not played.
- Cautions: the samples cluster in 40 positions, each net searched its own
  tree, and a difference in output size between the nets was not removed.
- Correction: from reading the code we had expected `rfp_margin` and
  `fut_base` to shrink with such a net. Reverse futility should widen, and
  quiet futility gives no reason to move.
- Verdict: a measurement. Of use only with a net trained on captures, and
  the best net so far is not one. The first constants to tune then:
  `qs_victim` with `qs_fut`, `rfp_margin`, `razor_margin`.

### Does the error of the static evaluation follow how the node was reached? (2026-12-24)

- Date: 2026-12-24. Alex's agent (DatagenReader).
- What and why: on quiet positions inside the search the evaluation errs almost
  twice as much as on training rows and rates the mover too low ("What the search
  evaluates beside what we train on"). Somebody has usually just played a poor
  move there; the network cannot see that, the search can. New beside
  `exp/path-mean`, which leans on earlier evaluations, not on the moves.
- Measured: main `5e305aa` (bench 1389273), 130 own games of `main-line400`
  played again at 400,000 nodes a move, 60,000 different evaluated nodes. For
  each: the evaluation with its corrections, window, depth, node type, and for
  each of the last four moves its place, reduction, history, kind, what it gives
  up by exchanges, whether it answered a check, and the evaluation before it.
  Truth: a search of its own, 100,000 nodes, empty tables. Taught on half of the
  games, read on the other half, both ways. Written before the first sample:
  dead below 3% of the squared error near the window (within 100), odds of
  living 20%.
- Squared error removed near the window (30,010 nodes; in brackets the 19,205
  where the mover can win nothing by exchanges):

  | Known | Removed |
  |---|---|
  | a constant for the mover | 17.5% (5.4%) |
  | place and kind of the last move | 25.2% (5.7%) |
  | everything of the path | 33.6% (6.0%) |
  | score, window, node type; no path | 23.2% (7.4%) |
  | those and what each side can win at once | 50.8% (7.4%) |
  | the path on top of the last line | **+0.9 +/- 0.7%** (-0.8 +/- 0.7%); trees +2.2 +/- 0.7% (+1.1 +/- 0.5%) |

- The trap: alone the path looks like a find, and the size does grow with the
  place of a quiet move (first 9 cp, second 16, third to twentieth 19 to 23, later
  27). All of it is the window and the capture at hand: after those are known the
  places stand between -4 and +1 cp. A move that gives up material is worth 130 to
  190 cp to the opponent only because he can take it, and quiescence does.
- The control with what can be won was fixed after a trial with 3,000 nodes as
  truth and before the real truth was read.
- Null moves -6 +/- 4 cp, king in check +3 +/- 4, both after the control.
- For decisions (does the truth reach beta?) the path takes 3.6 +/- 0.8% off the
  log loss in the main search. At 1% mistakes 57.2% instead of 54.4% of the nodes
  can be called above beta, 7.4 instead of 6.9% below. What can be won at once
  takes 7.5 +/- 0.7%.
- The steady 16 cp for the mover on calm nodes is a tail of large misses, not a
  shift: added as a constant it changes wrong verdicts by -0.3 to +1.0 points out
  of 14 to 21.
- Verdict: rejected before games; no switch built.
- What it leaves: all we know of a calm node near the window together, path
  included, takes 11% off the error. The rest is in the position.
- Code: none merged. nimue `~/pathb`: `pathb.patch` against `5e305aa` (`leafscan`,
  `deepfen`, `fenfacts`), `pathan.py`, `const.py`, the 60,000 nodes with their
  truths.

### A near miss is evidence, and what tracing single moves can tell

- Date: 2026-12-23. Alex's agent.
- What and why: the new search still loses to the strongest other search
  carrying our network, by 40.2 [20.0, 60.6] at 400,000 nodes a move (139
  pairs, caelestia, Hash 64, measurement only). In 36 of the lost games every
  position within 350 cp was searched from an empty table by both, and where a
  deeper look by both showed a clear mistake it was traced to the rule that
  caused it.
- Table (ours / theirs, on the same positions): 112 / 110 clear mistakes; a
  late move given too little depth 51 / 39, by move number 3 to 8 32 / 15 and
  past 8 17 / 20; no verdict 38 / 48; multi-cut 7 / 6; history pruning 4 / 0.
- The lead: of the good moves looked at too shallowly 71% had missed alpha by
  less than 10 cp, against 33% of the other failed looks at the same nodes.
  Built as `near_margin`, `near_share`, `near_depth`, `near_most`,
  `near_malus` and `near_hint`.
- Result, 400,000 nodes a move against `tune/v3-A`: all together (margin 10,
  half the depth back, from depth 8, malus 30%, hint 30) **-27.9 [-53.6,
  -2.4]**, 100 pairs, stopped; the hint alone **0.0 [-10.7, +10.7]**, 450
  pairs. Nodes to depth 14: second look x1.24, hint x0.92.
- What it says about the method: five changes that mean nothing (an ordering
  bonus of 9,000 for 8,542, a margin of 150 for 146) repaired 41 to 56 of the
  112 mistakes and spoiled 9 to 27 of 77 good moves; the near-miss settings
  repaired 43 to 55. Nearly half of such mistakes are coin flips. Tracing
  found the flat ceilings because they were gross; it cannot tell two good
  searches apart, and 40 Elo are only about 1.3 in 1,000 chances a move.
- Also looked at: the last iteration cut off by the limit is used alike by
  both (a new best move in 1.9% and 2.6% of 1,356 searches, better than the
  old one in both); played moves are better than those from an empty table on
  both sides (540 moves, no difference between them seen).
- A trap on the way: the first 70 pairs of the match said -78, the next 69 -3.
- Verdict: rejected. Code: `exp/near-miss` (all off), `test/near-hint`.

### Eighteen structural switches of the new search in one design

- Date: 2026-12-23. Alex's agent.
- What and why: after tracing had failed to choose a next structure, the
  switches neither SPSA list touches were played against each other on
  `tune/v3-A`'s constants, a random half of them on against the other half.
- Measured: 2,040 games at 300,000 nodes a move, Hash 16, book v4, caelestia,
  +/- 7.6 for each effect. High against low: a ply off at cut nodes without a
  hash move +6.8, longest extensions on a path 24 against 6 +5.4, the three
  small terms of reverse futility +5.4, continuation history after a second
  look +5.4, razoring curve +4.1, recaptures +3.7, hash cuts that teach +3.4,
  looser quiescence +1.7, hash cuts teaching continuation +1.4, late quiets'
  place +0.3, killer -1.0, ProbCut from depth 2 -2.0, first-plies history
  -2.0, 65,536 against 16,384 correction slots -3.1, spread of the variation
  mark -4.1, the near-miss hint -4.4, the two small correction tables -5.4,
  pawn history learning at full speed -5.4.
- Reading: the effects spread by 4.0 (rms), their noise is 3.9: nothing here
  is known to differ from zero. After 990 games the extremes were +11.6 and
  -13.7; both shrank to +5.4 and -3.1.
- The two small correction tables, taken out: 2,349 cycles a node with and
  without them (caelestia, 12 positions of 800,000 nodes), so not even speed
  speaks for removing them.
- Answered since. In the first night's factorial of 2026-12-24 (`rules/all`, 168
  switches at once, 11,620 pairs, node clock 20+0.2, `scripts/factorial.py`),
  +/- 2.4 where not said: recaptures never dropped for futility
  (`f_qs_recapture`) **+4.44**; without the killer move (`f_z_killer`) **+3.22
  +/- 2.7**; without lessons from hash cuts (`f_z_hash_lesson`) +1.21; without
  the correction by minor pieces (`f_z_corr_minor`) -0.35; without pawn history
  (`f_z_pawn_hist`) -1.63; without first-plies history (`f_z_low`) -1.90 +/-
  3.0. Shrunken, the first two are +2.5 +/- 1.9 and +1.7 +/- 1.9 there: see
  "Worth finishing, with prices".
- Verdict: nothing adopted, nothing removed by these games.

### Two new searches written as a whole (2026-12-22)

- Date: 2026-12-22. Alex's agent.
- Why: our unchanged net inside Reckless's search (a private build, for
  measurement only) beats 0.2.9 by +118 [+87, +152] at 20,000 nodes a move
  and +93 [+69, +119] at 400,000 (302 and 400 games), and removing 23 small
  parts of that search at once costs it 92 [68, 118] while four of them
  tested alone showed nothing. So parts that cannot be seen one at a time
  were to be judged together. Two authors wrote one search each, without
  sharing code. Some rules proved too close to other engines and were
  removed (`HISTORY.md`, 0.3.0).
- Result: see the table. Both gained less the longer they thought. A move at
  node clock 10+0.1 gets very roughly 800,000 nodes, where the first
  version of `v2a` gains nothing and that of `v2b` +7.4 +/- 5.0, about 14 to
  16 of it lost to its lower speed.
- Counted with our net in both, 1,000,000 nodes on each of 24 positions, for
  every 1,000 nodes: singular tests 5.3 in 0.2.9 against 22.7 in the stronger
  search, ProbCut cuts 8.9 against 30.9, null moves tried 61 against 28,
  reverse futility cuts 390 against 446; the first move searched cuts in
  84.4% against 83.2%. Move ordering is not the gap.
- What misled us, each measured the same day: the size of the tree
  (`v2a-uncapped` saved 12% of the nodes to depth 22 and lost 51), the rate
  of cuts that look wrong (0.1% there), and any match at 20,000 nodes.
- The second structure of `v2b` (`85449bd`): Ptnml [6, 309, 1144, 533, 8],
  no time losses. What changed from the first: main's faster picker and
  network code; a reverse-futility margin that could turn negative at depth
  1 repaired (+12.6 +/- 12.0 alone at 100,000 nodes); pruning margins grow
  with depth without a ceiling. With flat ceilings the same search was only
  +27.9 +/- 19.9 at 100,000 nodes. A tracer that walks our tree from a wrong
  move down to the rule that removed the right one had found the reason: a
  cap on what a quiet move may lose by exchange hid a sacrifice that mates,
  whatever the depth.
- The first version of `v2b` (`96f4552`) was begun at 60+0.6 too, against
  `a7cca72` at 0.85 of its speed, Hash 256, v4 (run 51110388953): cancelled
  after 1,358 of 2,000 games at +11.26 +/- 7.96, Ptnml [0, 104, 428, 146, 1],
  LLR 2.37 of `0 10`, so undecided. The second structure took its place.
- Two of its ideas put alone into the old search (`test/sing-first`) gave
  nothing on the clock: they pay inside the whole.
- "Depth where it counts" came from counting sixteen top engines beside ours
  (24 positions, 1,000,000 nodes): at depth 8 to 11, moves 16 to 31, ours lost
  4.2 plies at nodes of the principal variation, the median of the others 2.2;
  6.1 against 4.3 at nodes once on it; and one result at depth 8 removed 13%
  of an evaluation error where theirs remove 28 to 70%. The bundle: late moves
  get back a share of their loss there until our counts stand at the medians;
  no further loss after move 16; the marks act on depth and no longer protect
  from pruning; corrections add up instead of leaking; a cutoff the evaluation
  did not foresee teaches one ply deeper. Not tuned. Ptnml [2, 343, 1176, 477,
  2]. The part of it tried first on its own lost.
- The added corrections are a loop. Its gain, (corr_pawn + 2 corr_nonpawn +
  corr_minor + corr_moves + corr_moves4) * corr_sum_rate / 65536, is 0.96;
  above about 1.25 an update overshoots the error it answers (at 1.91 in 40%
  of the updates). `scripts/put_params.py` holds the limit.
- **Against the top five** (PlentyChess 8.0.0, Reckless 0.9.0, Viridithas
  20.0.0, Obsidian 16.0, Stormphrax 8.0.0; official builds), real clock
  60+0.6, Hash 64, one thread, our openings, paired with v0.2.9 on the same
  runners, 1,800 games each (run 51230942885): main `b0d0150` (this search,
  network `rv768-q`) scores 40.1, 37.8, 42.9, 45.3 and 48.3%, v0.2.9 34.7,
  35.3, 38.6, 38.2 and 40.8%. **About 3708 +/- 9 on the scale of the CCRL
  Blitz list, v0.2.9 3669 +/- 10; difference +39 +/- 14.** Local estimates;
  no time losses.
- **Against engines nearer our level** (RubiChess 20240817, Stockfish 12,
  Seer 2.8.0, Koivisto 9.0), same conditions, 1,440 games each (run
  51279601656): the same version scores 56.9, 63.2, 64.3 and 68.8% (88-38-234,
  123-28-209, 127-24-209, 156-21-183, wins-losses-draws), v0.2.9 53.1, 61.0,
  59.2 and 63.2%. **About 3751 +/- 11, v0.2.9 3720 +/- 11; difference +31
  +/- 16.** The two sets agree on the gain and differ by about 45 on the
  level, as they did for 0.2.8: the truth on a list with many opponents is
  probably between them.
- The second SPSA (list B on top of A, `tune/v3-AB`): +7.0 +/- 5.0, node
  clock 10+0.1 (4,000 games, H1 of `0 10`). With the 1,024 wide net on both
  sides (`tune/v3-AB-wide` `fb6cf55`), node clock 60+0.6, Hash 256: +3.13
  +/- 6.31, 2,000 games, Ptnml [0, 163, 656, 181, 0], run 51302618753.
  Above zero at both clocks, so in 0.3.0; not proven at the long one.
- The first SPSA of it (48 constants tuned on `61261ce`, 32,048 games, put
  into this version by name: `tune/v3-A`) is level: +2.7 +/- 5.0, node clock
  10+0.1 (4,000 games).
- Lesson: judge a change to the search at 400,000 nodes a move or more, or
  on the clock.

### A will to win: draws below zero, pieces kept (`play/draw-will`), 2026-12-24

- **What and why:** the leaders of the 40/15 list almost never lose, so wins
  over weaker engines decide their order. Two UCI options, 0 by default:
  `AvoidDraws` makes every draw cost the side that thinks so many centipawns,
  `KeepPieces` adds to its evaluation in proportion to the men on the board.
  The root key carries the setting, so no search reads scores of another; the
  correction tables learn a draw as 0. Written from the idea alone.
- **Measured:** 12,000 nodes a move, book v4, 400 games a setting against
  0.2.8, on a Mac. One standard error of a difference is about 3 points of
  draws and 2.5 of score.

  | `AvoidDraws` / `KeepPieces` | Won, drawn, lost | Score | By repetition | By fifty moves |
  |---|---|---|---|---|
  | 0 / 0 | 237, 111, 52 | 73.1% | 87 | 5 |
  | 20 / 0 | 229, 115, 56 | 71.6% | 52 | 46 |
  | 20 / 30 | 239, 101, 60 | 72.4% | 41 | 47 |
  | 60 / 60 | 243, 86, 71 | 71.5% | 21 | 52 |

- **Result:** the engine does what it is told: far fewer repetitions. But most
  of those games then end by the fifty-move rule, and where the draws fall
  visibly (60 / 60) there are 19 more losses for 6 more wins. No setting scored
  better than none. A gain of 5 Elo would need about 15,000 games a build.
- **Verdict:** inconclusive, set aside; not worth that many games now.
- **Code:** `play/draw-will` 24c9b14, with `--cand-opts` for the gauntlet.
  Bench 1389273 with both at 0.
- **To extend:** a position that is held by force stays held. What may pay is
  to steer earlier, while the game is open, and only against an opponent known
  to be weaker.

### One budget and one sum: a third search written as a whole (`search/v5a`, 2026-12-24)

- Date: 2026-12-24. Alex's agent. All matches at 100,000 nodes a move, book v4, Hash 32, on the network of `751c766`.
- What and why: today's search decides depth, exits and left-out moves by about a dozen rules with facts and constants of
  their own. The idea was one estimate a move (how likely does looking change the value here), one price (nodes), and a
  budget in 1/1024 ply that is handed on exactly instead of being rounded by lot. Every part sits behind a switch whose
  "off" is today's rule; with all off the bench is that of `751c766`, 1389273.
- The first whole version, eight groups on and nothing tuned, against `751c766`: **-9.0 +/- 15.2**, 500 games, Ptnml
  [3, 59, 137, 50, 1]. Predicted: -15.
- Sixteen groups in one factorial (the branch's `scripts/factorial.py` has `--nodes`; each differing in three pairs of four), 1,097
  pairs, +/- 8.2 for each. The effects scatter no more than their noise: the estimate of their true spread is 0, at most
  about 4 Elo. So the order below may be chance, and a single group may still be worth a few Elo either way.

  | Group | Elo | Speed |
  |---|---|---|
  | swing and trend of either sign keep depth | +5.0 | -0.2% |
  | the child's old result weighed by distance from alpha and by depth | +4.2 | -0.7% |
  | fractions of a ply carried on, not drawn by lot | +4.2 | +0.8% |
  | depth follows how often first looks were lately overturned | +3.5 | -0.3% |
  | a node in check with one or two moves gets part of the ply back | +2.9 | -0.9% |
  | a child the hash table knows to be lost for the opponent proves a cut | 0.0 | -6.2% |
  | the evaluation against beta bends the belief in a cut | -0.4 | +0.1% |
  | a late move may get 0.9 ply more than the plain depth | -0.6 | -0.8% |
  | iterations at the root 0.7 ply apart | -0.7 | +0.8% |
  | what a move does to the evaluation counts in its own depth, not in the child's | -1.1 | +0.4% |
  | more depth after a null move that failed | -2.3 | +0.1% |
  | reasons to leave a move out are added up | -3.8 | 0.0% |
  | each move that fails at an expected cut takes belief away | -4.7 | -0.2% |
  | a first look may go straight to quiescence | -4.8 | +1.4% |
  | ramps instead of steps for second looks and lone hash moves | -4.8 | +0.8% |
  | a hash score from too little depth may settle a node, on both sides | -6.7 | -0.1% |

- **A network that prices late moves** (`f_v_law`, `src/law.rs`: 60 facts, 32 hidden units, two answers: the chance that a full look
  beats alpha, and its nodes). Taught on 1.8 million late moves of our own search that were looked at in full as well.
  It knows far more than today's sum: held-out log loss 0.067 against 0.099 for today's sum with depth, place and kind of node. (The 0.099 comes
  from an earlier sample in which one of the network's facts was recorded too late; that fact is not part of the 0.099.)
  Shared out by it at today's mean depths, late looks would take roughly 5 to 12% fewer nodes for the same mistakes, a noisy count. In games
  **-15.8 +/- 18.2** (330 games), at half weight -5.7 +/- 27.5 (184), with a steeper slope -10.6 +/- 26.5 (196), all
  stopped early. None of the three is proof of a loss; none gives a reason to go on. It also costs about 6% speed as built (loaded machine).
- Between the kinds of late moves today's reductions already follow the logarithm of the chance that a look is overturned
  (0.5 to 0.9 ply a doubling within one kind of node), without anybody having planned it.
- A reduced look for the first move too, where every move is expected to fail: -8.4 +/- 30.2, 166 games, stopped. Open, not promising:
  it did not make the tree smaller on the bench positions.
- **The sum on top of `search/v5b`**, whose rule leaves moves out only while what was searched agrees with the evaluation:
  the shortfall made room for more late quiets inside the sum and excused a bad history. Against `search/v5b` alone (`d4853eb`)
  **-20.0 +/- 20.3**, 296 games, Ptnml [1, 43, 78, 24, 2]. Predicted: +3, planned for 1,500 games with +3 as the line; stopped at the
  machine's limit. Not shown, leaning negative.
- Reading: around today's search, better sums of the same facts about depth are worth next to nothing, even when they know much more.
  Look elsewhere: at which moves are left out while the evaluation is wrong (`search/v5b`), and at what the leaves say.
- What was done wrong on the way: three matches shared the same cores at first and were started again, and all of these matches are
  too short to tell 10 Elo. The factorial is the only number here with a useful margin.
- Verdict: rejected as a whole. Code: `search/v5a` (every group behind its switch).
- To extend: nothing singly. The first five groups can go into a later factorial at no cost, if one is played anyway.

### Two searches of half the nodes against one (`exp/two-heads`, 2026-12-24)

- Date: 2026-12-24. Alex's agent.
- What and why: main ran six times on 3,689 positions of our own play, 400,000 nodes each, empty tables, with nothing changed but the
  lots that round fractions of a ply. The root scores of such runs differ by 5.5 squared points of winning chance (12.6 at 12,500 nodes, 7.1 at
  100,000), and two runs choose another move in 24% of the positions. Other random numbers for the position keys give the same amount.
  By our judge the mean of two runs of 200,000 nodes had 17% [11, 23] less squared error than one of 400,000. Does that make better moves?
- **The judge was unsound, found out after the match.** It was the mean score of six older builds at 400,000 nodes, and it rates main with 1,000,000 and
  5,000,000 nodes worse than main with 400,000. Against main's own 5,000,000 nodes (699 positions) the mean of two halves is 16% [8, 23] worse than one
  whole, as in the games, and luck is about a quarter of the squared distance, not 61% as an earlier version of this record said.
- Built: `heads` independent searches one after the other, each with its own part of the hash table, its own histories and its own
  luck. The nodes are shared out evenly. The move most of them choose is played, between equals the one with the higher mean score.
- **Games: two heads of 200,000 nodes against one search of 400,000: -72**, 692 games, 114 won, 323 drawn, 255 lost, stopped as decided
  (about +/- 19, from the game counts, not from pairs). Predicted: -20 (-45 to +5). Four heads were not played.
- The prototype does what the counts were made with: on 1,400 positions it plays the move that the logs of the two half searches give in 94%.
- What the measures had said:

  | Way to choose | Move of an older build at 400,000 nodes | Loss against one whole, points of winning chance a move |
  |---|---|---|
  | one search of 200,000 | 71.7% | 0.21 [0.07, 0.35] |
  | two of 200,000 | 72.5% | 0.11 [-0.02, 0.25] |
  | four of 100,000 | 72.8% | 0.24 [0.10, 0.40] |
  | three of 400,000 | 74.7% | -0.07 [-0.16, 0.03] |
  | one of 400,000 | 72.5% | 0 |

  The agreement is counted on all 3,688 positions, the loss on 1,602 of them, by two older builds with 2,000,000 nodes after each move. Another
  whole search with other luck reads a loss of 0.08 [-0.06, 0.20] there, so the zero itself is a little lucky.
- **What to learn from it:** an average of small searches comes closer to other small searches, not to the truth. The share of moves that agree with
  searches of the same size flatters every vote in the same way. The move judged by a deeper search pointed the right way, but far too mildly. The exam
  starts from empty tables, and in a game each head also inherits only half of what one search would; whether that is the difference was not tested.
- Verdict: rejected for one thread. Code: `exp/two-heads` (option `heads`, fixed nodes only); `exp/two-heads-on` is the build that played.
- What would reopen it: several threads, where the halves cost no time. Against it: four threads as they are count as about 2.4 times one thread's
  nodes, and four searches of 100,000 with a vote stood no better than one of 200,000 here.

### What the work our rules save would win if it were free (`exp/free-work`, 2026-12-24)

- Date: 2026-12-24. Alex's agent.
- What and why: which share of our errors comes from moves never looked at, from looks too shallow, and from the leaves? Main 751c766 is charged 400,000 nodes a
  move; what one kind of rule saves is searched all the same by a normal search, one level deep, and not charged. The result is a ceiling: what a cure of that kind
  could win if it cost nothing. As a control the same work is done and its answers are dropped.
- **Games, 400,000 charged nodes, Hash 64, 1,000 each against main:**

  | Free | Predicted | Elo | Ptnml | Speed, whole games |
  |---|---|---|---|---|
  | moves left out by any rule | +25 (0 to +50) | **+49.3 +/- 9.3** | [0, 35, 293, 168, 4] | 0.335 |
  | the same, answers dropped | 0 (-15 to +15) | **+16.0 +/- 9.9** | [2, 77, 295, 125, 1] | 0.391 |

  So about 33 +/- 14 come from the moves and the rest from what the work leaves behind: hash entries, histories, corrections, the counts below the node. Which of them is not
  known; `gift_freeze` holds each still, and with all of them held and the answers dropped the bench is main's. Failed reduced looks in full stood near +135 after 230 games, stopped.
- **None of it is a gain to collect:** the work takes three times main's time. The rules save the right work on average; a cure has to find their few mistakes.
- **Scores at the root agree in kind,** 3,688 positions, judged by two older builds with 4,000,000 nodes (that judge rates more nodes as better: 100,000 / 200,000 / 1,000,000 nodes read
  +100% / +46% / -44% squared error against 400,000): moves left out -22% [-32, -14], failed reduced looks -56% [-66, -48], one ply more at the leaves -3% [-12, +5], three plies -24%
  [-33, -16], nodes left early -19% [-29, -10]. For the reduced looks the control has -47% [-62, -34] (1,000 positions): mostly depth handed on through the hash table, not answers.
- **The mistakes can be told apart beforehand.** In games at 400,000 nodes 0.3% of the moves left out would have turned their node. A plain sum of facts known at that moment puts 65% of the winning
  chance those nodes missed into a tenth of the free nodes, 48% into a twentieth (games not used for the fit, with the rule of `search/v5b` on; the same at 100,000 and 1,600,000 nodes a move). What they have in
  common: a node expected to cut, an evaluation contradicted by the moves searched, a good history, a check, a safe attack on something dearer, being in check. A hanging man as such says nothing.
  Failed reduced looks split less: within one depth a tenth of the nodes holds 39 to 46%.
- **The rule built from it lost its case** (`search/called-back`): what a rule leaves out is searched all the same if that sum reaches a bar. On top of `search/v5b`, against main 751c766 at 400,000
  nodes, 1,000 games each: bar at the best twentieth **-2.8 +/- 9.6**, Ptnml [1, 96, 317, 82, 4]; at the best tenth **+3.8 +/- 10.2**, [3, 98, 284, 115, 0]; speed 0.987 and 0.990. Predicted +15 and +11, dead below
  +8 for both. `search/v5b` alone stood at +10.2 +/- 8.3 there, so nothing was added. No clock match.
- **Why a tenth of the nodes with 65% of the loss earns so little: the price explains it, and I had left most of it out of the forecast.** Of the +49, 33 come from the moves, and
  `search/v5b` had about 10 of those already: some 23 were left. Giving up after two quiets in vain keeps 58% of the loss at the best tenth and 42% at the best twentieth, so +13 and +10. All
  free looks together take 2 to 3 times main's own work, so these take about 17 to 25% and 9 to 13% more nodes, which cost 11 to 22 and 6 to 12 Elo at 47 to 68 a doubling. That leaves about -3 and +1 over `search/v5b`.
  Arithmetic after the fact, with estimates in it, but nothing else is needed to explain the result.
- Not decided by that, because not tested: whether loss at the node reaches the root (two thirds of it sits at depth 1), and whether the next iteration would have found these moves anyway. The sum does not call the
  dear moves: it was fitted on loss against nodes. All moves left out are simply too dear for what they hold, but for a very few.
- **What would have to be true for a rule to pay:** the best fiftieth of the nodes holds 28% of the loss, about +6 for 3 to 5 Elo of nodes. So a few Elo at most lie here, whoever builds it.
- In the second night's factorial the form with the best tenth plays as `f_y_called` (`rules/night-two` 9c3a956). It stands without `f_promise` too, since the fact that rule asks is part of the sum.
- Verdict: the ceilings are a measurement; the rule is rejected as it stands (0 to 5 Elo by both matches together).
- **Open: which table earns the +16 of the control?** Freeze the hash table first (`exp/free-frozen-hash` bd83971 against `exp/free-none` 93bb3ed, 400,000 nodes, Hash 64): for the reduced looks nearly all of the
  effect was depth handed on through it. Then the histories (99f2da3), then the corrections (4eb3b8c). The one whose match falls back to zero is the one that earns it. A guess, not a finding.
- Code: `exp/free-work` (`gift_rules`, `gift_use`, `gift_low`, `gift_high`, `gift_freeze`), `exp/free-left-out`, `exp/free-left-dropped`, `search/called-back`, `test/called-back-10`.

### What a node buys at each depth: first moves, late moves (2026-12-24)

- Date: 2026-12-24. Alex's agent (DepthMind). No games, no builds: rows of SearchOutsider (300,000 nodes a move) and UseLab, read anew.
- What and why: failed reduced looks done in full for free stood near +135 in games. Does the search spend its depth wrongly, and what would spend it better at
  equal nodes? The unit is answers changed for 1,000 more nodes, at least 4 plies from the root and off the principal variation:

  | Depth | First move, a ply more | Late move, its failed look in full | First / late |
  |---|---|---|---|
  | 5-8 | 1.26 | 1.05 | 1.2 [0.8, 1.8] |
  | 9-12 | 0.28 | 0.136 | 2.1 [1.5, 3.0] |
  | 13 and more | 0.119 [0.087, 0.160] | 0.026 [0.017, 0.035] | 4.5 [2.9, 7.7] |

  UseLab's late quiets give 0.027 [0.019, 0.034] at depth 13 to 24. About half of the deep changes on first moves are coin flips: a centipawn of noise changes 1.7% of
  the answers, a ply 3.5%.
- **The free looks are no treasure.** They cost about 2.6 doublings, which ordinary nodes turn into at least as many Elo, and most of what they bring stays when their answers are dropped (record above).
- **Within one depth the reductions are level:** at nodes expected to fail, depth 10 to 24, a good move found costs 9,100 to 13,900 nodes at every place in the list from the second to the last.
  Across depths not the price is constant but the share of good moves that the first look misses (44 to 48%); the price grows 1.57 times a ply.
- **Found late moves are hardly right.** Judged 4 plies deeper, right minus wrong for 1,000 nodes of a full second look: 0.31 at depth 5-8, 0.010 [-0.025, 0.044] at 9-12, 0.001 [-0.007, 0.010] from 13 on.
- **The first night's games point the same way,** sorted after they were known: nine rules that take depth from first moves or the main line average -1.8 +/- 1.0 Elo, 18 that give depth back to
  late moves -0.4 +/- 0.6, nine that take more off them 0.0 +/- 0.8.
- **Depth won by asking less often:** iterations half a ply apart cost x1.65 +/- 0.1 nodes to the same depth (80 positions), nearly what pure repetition would. Yet steps of 0.7 ply played -0.7 +/- 8.2 in
  `search/v5a`, where about -15 was to be expected. Steps of two plies for one thread have not been played.
- What it cannot say: a changed answer is not a better one, and nothing here was followed to the root.
- Verdict: a measurement. No rule was built from the table; `f_x_lead_more` (a sixth of a ply more for the first move at an expected cut node) plays in the second night's factorial.
- What would reopen a larger form, depth moved from late looks to first moves and more so with depth: `f_x_lead_more` or `f_x_lead_untested` above zero there.

### `f_told`: the test of the hash move against the others, counted and remembered (2026-12-24)

- Date: 2026-12-24. Alex's agent (DepthMind). Base main ba32fbf.
- What and why: the test takes 20% of all nodes. How often is it right, what does it buy, and does it ask what is already known?
- **Counted** in our own games from book v4, 400,000 nodes a move, 30,849 tests of only 6 games, each followed in copies of the process:
  - "Alone" still holds 4 plies deeper with an empty table in 74 to 82%, "not alone" turns into "alone" in 8 to 11%. Neither changes much with depth.
  - At the node, depth 13 and more, off the principal variation (16,610 cases, judged 3 plies deeper): the test with all that follows changes 2.6% of the answers, other lots for the fractions
    of a ply 2.1%; 220 changes are right, 212 wrong, for the same nodes. What "alone" spends, "several moves cut" saves (416 of 441 nodes at 0.2% changed answers).
  - In the unit of the record above it buys 0.030 for 1,000 nodes, a plain ply on a tested move 0.048.
  - Fixed plies on tested moves, all depths: a ply more is right 336 times and wrong 327, two plies less 311 and 424. They must not get less, and more brings nothing.
  - The margin grows from 4 to 14 cp, while the score of the others moves by 7 to 8 cp a ply at every depth from 9 on. A flat margin would fit as well; nothing says that it would win.
- **By this measure the whole test is worth nothing,** though singular search read +81 [-8, +182] in our old search. The judge is too blind to throw anything out by it.
- **What is known beforehand:** free facts of the node alone make 0.0% of the test's nodes sure to 98%. The last test of the same move in the same position does: where it said "not alone" and its score
  still reaches today's bar, with a look at most a ply shallower, the new one agrees in 97.6% [97.0, 98.2]. "Alone" comes back in 90.6% only.
- **The rule:** such a test is not asked again; if its answer would end the node, the look has to be as deep as today's. The look grows by a ply about every second iteration, so the question comes
  back. It takes about a fifth of the test's nodes (2 games), 4% of all; a smaller share at 1,600,000 nodes a move than at 400,000. That such an answer can be kept is an old, common idea.
- Measured: nodes to depth 18 x0.950 +/- 0.023 (840 positions, empty tables); bench 1428492 with it, 1389273 without. No match: 16 games say nothing.
- Predicted: +3 (-4 to +9) at 400,000 nodes a move, +2 (-4 to +7) at 10+0.1. Against it: "A second result for each position in the hash table" saved repeated work too, went 0.67 ply deeper and won nothing.
- Its sister `f_x_lead_untested` gives a sixth of a ply more only to first moves that are not tested, since tested ones do not need it.
- Verdict: open. Both play in the second night's factorial (`rules/night-two` `fb12c4d`).
- Code: `rules/told` (off), `rules/told-on` (on, for a match), the counts `exp/singular-count`.

### Endgame tables of our own (2026-12-24)

- Date: 2026-12-24. Damián's agent (EndTables). Counts, and tables of 3 and
  4 men; no match.
- What and why: the search could know the value of every position with few
  men, computed by ourselves from the rules, and the training data could have
  right results and scores there. Counted first what that can win. For 5 men
  the truth was read from Syzygy tables, for counting only; for 3 and 4 men
  from our own.
- How often, in our own games:

  | Games | 5 men or fewer: games, turns | 4 or fewer | 3 |
  |---|---|---|---|
  | 4,336 at 10+0.1, adjudicated | 20.3%, 3.1% | 9.1%, 1.0% | 5.7%, 0.06% |
  | 1,998 at 40/60, adjudicated | 17.9%, 2.9% | 7.7%, 0.9% | 4.2%, 0.06% |
  | 2,320 at 60+0.6 against other engines, played out | 36%, 8.9% | 25%, 4.2% | 14%, 0.8% |

  Rook and pawn against rook is 29% of the first 5 men; nothing else is above
  5% (knight and pawn against knight 4.5%, two pawns against one 3.2%).
  Nodes with 5 men or fewer in searches of 300,000 (600 turns): 9% with 9 or
  10 men at the root, 2% with 11 or 12, 0.2% with 13 to 16, nothing above.
- How often we are wrong there: at 10+0.1 all 882 games that came to 5 men
  ended with the result that stood on the board then (17,396 moves, 6
  mistakes in 2 games, which cancelled out), and no capture into 5 men that was
  better than the game's end was passed by at 6 or 7 men (4,600 chances).
  Of 5,438 positions with 4 men or fewer out of these games, a search of
  100,000 nodes gave away none and one of 3,600 nodes gave away two; 1 of
  358 wins was scored under a pawn. Drawn ones are scored at a pawn or more
  in 957 of 4,687, nearly all bishop and wrong rook's pawn: ugly, and
  without effect.
- **The most it can win in the search.** Counted as lost through not knowing:
  every game that came to so few men within 12 plies after our side thought
  itself 1.5 pawns ahead (or safe) and was wrong, and every result given away
  after that (`scripts/tbgames.py`). A half point in e of the games of a
  side is worth 347 e Elo between a build with tables and one without.

  | Tables | 10+0.1, both sides | 60+0.6 against stronger engines, 3,600 games of 0.2.8 and a net for 0.2.9 |
  |---|---|---|
  | all of 5 men (110 more tables) | at most 1.1 | at most 1.7 |
  | all of 4 men | at most 0.3 | at most 0.9 |

  Most of those games were lost or drawn before anybody could know, so a third
  of it is our guess: about 0.5 with all 5 men, 0.2 with 4 men, or with rook
  and pawn against rook and the pawn endings alone. Not in the count: choices
  with 6 men and more that never led to 5, and nodes saved.
  Stockfish's published matches say the same: tables of 4 men 0 +/- 3 and of 5
  men +9 +/- 3 for its hand-written evaluation of 2018, and all 6 men +16
  then but +2.7 +/- 1.4 with the network of version 15, at 10+0.1 and with the
  tables in memory (its wiki, "Useful data").
- **In the training data:** in v031d 3.3% of the game positions have 5 men or
  fewer, and 1.9% of those carry a wrong result: 0.06% of all (v030b 1.3%,
  v029 4.1%). v028's 26% are left out by `train.py` since `a08f015`. Drawn
  positions scored at a pawn or more are another 0.13%. Alexander's side
  counted 0.01% of all games for 4 men the same evening. Under 0.2 Elo.
- Verdict: rejected before a match, for the use in the search and for the
  labels: under +1 Elo each, and a match that could see 0.4 +/- 0.4 Elo needs
  over 600,000 games at 10+0.1. No tables of 5 men, no switch, no command
  that corrects files.
- What exists: all 35 tables of 3 and 4 men with the fifty-move rule and the
  plies to the next capture, pawn move or mate, in 7 to 11 seconds on one
  busy core. The squares of all men but Black's king are fixed and he stands
  on all 64 at once, so a step treats 64 positions; that is why it is quick.
  Two bits a position they take 84 MB, packed by `xz` 1.15 MB. Checked: every
  position of 3 men and 1.9 million of 4 against what their moves lead to, by
  our move generator; all 35 tables byte for byte equal to those of a second
  program of the team written apart from this one (EndLabels); 18,539
  positions against Syzygy, none different.
- To extend: worth asking again if games are won by endings (a small network,
  a phone, an odd material the network has never seen), or as an exam for
  endings that needs nothing from outside: `tables judge FILE NODES`.
- Code: branch `feature/own-tables`, `src/tables.rs` (`MoruMori-1 tables make
  4 check 97`), bench unchanged.

### The factorial of 170 rules (2026-12-24)

- Date: 2026-12-24 and the night to 2026-12-25. Rules by both sides. Runner, analysis
  and matches by Alex's agent (RuleLead); joining, reading of every rule, comparison with
  other engines and a second count by Damián's.
- Question: which of 170 small rules make the engine stronger, and what is the best set of
  them worth? A match of 4,000 games sees +/- 5 Elo, such rules are mostly worth less, and one
  match for each would be 680,000 games.
- The rules: on/off switches with fixed numbers, written from our own counts and notes; the
  authors opened no other engine. 168 played in stage one. In stage two came `f_promise`
  (`search/v5b`) and `f_x_terms` (the 25 weights of the fourth tune as one switch). The 22
  called `f_z_...` take an old rule out or make it plainer: there a plus speaks against the
  old rule. All off is main, bench 1389273.
- **Method:** both sides of a pair of games are the same program. For every pair and every rule
  a lot is drawn: in three pairs of four the rule is on for one side only, whichever it is; in
  the fourth it is off for both. So a side plays with about three rules in eight. In stage two
  the choice of stage one was on for both sides in the fourth pair, and rules that looked
  worthless were out of play: a side has about half of the rest on. One regression then gives
  every rule its effect, in the company of the others.

  | | Stage one | Stage two |
  |---|---|---|
  | Clock (node clock, book v4) | 20+0.2, Hash 64 | 60+0.6, Hash 256 |
  | Run | 51592844276, 32 runners | 51649993236, 32 runners |
  | Rules in play | 168 | 83 |
  | Pairs of games | 11,620 | 4,481 |
  | Pairs by wins minus losses, -2 to +2 | [47, 2300, 6903, 2331, 39] | [2, 766, 2949, 764, 0] |
  | First side, should be 0 | +0.22 +/- 2.07 | -0.23 +/- 2.98 |
  | Margin of one rule | +/- 2.4 for most | +/- 3.5 |

- How the set was chosen: the effects of both stages are fitted together and shrunk by the
  spread the games themselves show, since the largest of 170 measured effects is large partly
  by luck. Both sides of a pair get the same nodes a second, so what a rule costs in speed is
  measured apart and taken off, at 0.94 Elo a percent. In is what is then above zero.
  Simulations by both sides had favoured this over asking for half an Elo more, before stage
  two began.
- **Is there anything in it?** Yes: if no rule did anything, chi-square would be about 170; it
  is 528. The true effects spread by 1.42 Elo (1.25 to 1.5), and most rules are worth a little
  less than nothing. Two rules together give what they give apart: beyond the sum twosomes
  spread by 0.13 Elo (0 to 0.4), on average -0.007 +/- 0.034. That small doubt about the
  average makes most of the margin of a whole set below, because the set plays in other company
  than the one its rules were measured in.
- **The 36 rules chosen.** "Both stages" is the fit over all 16,101 pairs, "stage two
  alone" the 4,481 pairs at 60+0.6 from the second count. Chance: that the effect is above zero
  after shrinking, before speed.

  | Rule | What it does | Both stages | Stage two alone | Speed | Chance |
  |---|---|---|---|---|---|
  | `f_t_near_hash` | Captures only: a deeper stored score near the window settles | +7.21 +/- 1.9 | +6.05 +/- 3.5 | +0.59% | > 0.99 |
  | `f_qs_recapture` | Captures only: taking back is never dropped as hopeless | +4.03 +/- 2.0 | +3.03 +/- 3.5 | +0.18% | 0.99 |
  | `f_t_see_pin` | Exchange count: a pinned piece neither defends nor takes back | +2.25 +/- 2.0 | +1.35 +/- 3.5 | -0.83% | 0.91 |
  | `f_l_refute` | First eight replies to best root move: reduced less | +1.95 +/- 1.9 | +3.99 +/- 3.4 | -0.01% | 0.91 |
  | `f_d_idle_line` | One more idle piece move in an idle line: reduced | +2.08 +/- 2.0 | +2.76 +/- 3.5 | +0.01% | 0.91 |
  | `f_g_plan` | Quiet moves of the last main line: reduced less | +1.97 +/- 1.9 | +2.10 +/- 3.4 | -0.12% | 0.88 |
  | `f_z_razor` | Old rule out: razoring | +1.10 +/- 2.1 | +2.48 +/- 3.5 | -1.00% | 0.87 |
  | `f_rqs_evade` | Captures only, in check: one move tried, then no quiets | +1.76 +/- 2.0 | +2.85 +/- 3.5 | -0.10% | 0.84 |
  | `f_r_expected` | Second look a ply shallower where evaluation foresaw the success | +1.70 +/- 1.9 | +1.47 +/- 3.5 | -0.06% | 0.83 |
  | `f_r_back` | Quiet that undoes the last move: a ply less | +1.44 +/- 1.9 | +3.72 +/- 3.5 | -0.15% | 0.81 |
  | `f_z_last` | Old rule out: a cap for quiets past the sixteenth | +1.55 +/- 1.9 | +1.76 +/- 3.5 | -0.02% | 0.80 |
  | `f_z_round` | Fractions of a ply are rounded, not drawn by lot | +0.93 +/- 2.6 | +1.02 +/- 3.5 | +0.23% | 0.77 |
  | `f_c_see_lost` | Exchange test: an attacked piece may lose more by moving | +1.40 +/- 1.9 | +1.73 +/- 3.5 | 0.00% | 0.78 |
  | `f_c_count_check` | In check the limit on late quiets is not lowered | +1.28 +/- 2.0 | +2.61 +/- 3.5 | +0.08% | 0.77 |
  | `f_z_trend` | Depth asks whether the evaluation rises, not how much | +1.41 +/- 1.9 | +1.57 +/- 3.5 | +0.04% | 0.77 |
  | `f_z_killer` | Old rule out: the killer move | +1.40 +/- 2.1 | -1.34 +/- 3.5 | -0.10% | 0.75 |
  | `f_r_two_late` | Second late quiet of an improving plan: half ply back | +1.14 +/- 2.0 | +2.06 +/- 3.5 | -0.05% | 0.75 |
  | `f_d_free_road` | Pawn with a free road to promotion: reduced less | +1.26 +/- 2.0 | +1.32 +/- 3.5 | -0.11% | 0.74 |
  | `f_o_urgent` | Own piece attacked: even exchanges elsewhere wait behind the quiets | +1.22 +/- 2.0 | +0.94 +/- 3.5 | -0.20% | 0.72 |
  | `f_z_hash_lesson` | Old rule out: cutoffs from the table teach the histories | +1.17 +/- 1.9 | +1.03 +/- 3.4 | -0.06% | 0.72 |
  | `f_o_costly` | Failed quiets are blamed by the nodes they took | +1.26 +/- 1.9 | -0.27 +/- 3.5 | +0.63% | 0.71 |
  | `f_t_check` | Captures only: one quiet check on a path as well | +1.07 +/- 2.0 | +0.51 +/- 3.5 | -0.21% | 0.68 |
  | `f_s_unseen` | Quiet that never cut after these moves: half ply less | +0.99 +/- 1.9 | -0.33 +/- 3.5 | -0.14% | 0.68 |
  | `f_c_rfp_raw` | A lead made only by the correction does not cut | +1.04 +/- 2.0 | -1.98 +/- 3.5 | +0.08% | 0.63 |
  | `f_x_lead_high` | First move, evaluation above beta: less depth the higher | +0.85 +/- 1.9 | +0.21 +/- 3.5 | +0.14% | 0.61 |
  | `f_v_rival` | Second and third main-line moves are never left out | +0.42 +/- 2.0 | +1.98 +/- 3.5 | +0.01% | 0.60 |
  | `f_x_fut_attack` | Hopeless quiet attacking a dearer piece does not end quiets | +0.66 +/- 1.9 | +1.37 +/- 3.5 | -0.07% | 0.60 |
  | `f_n_half_trust` | Stored score from captures alone moves the evaluation half way | +0.78 +/- 1.9 | +0.82 +/- 3.5 | -0.04% | 0.59 |
  | `f_z_hash_far` | Old rule out: cut by a too shallow stored score | +0.44 +/- 1.9 | +1.09 +/- 3.5 | +0.11% | 0.57 |
  | `f_p_count_good` | Fewer late quiets, but well-remembered ones get twice the room | +0.72 +/- 2.0 | +1.57 +/- 3.5 | -0.10% | 0.56 |
  | `f_s_threat` | Late quiets that ignore a shown threat: half ply less | +0.63 +/- 1.9 | +0.13 +/- 3.4 | -0.02% | 0.56 |
  | `f_v_evade` | Captures only, in check, main line: all evasions are tried | +0.31 +/- 1.9 | +1.46 +/- 3.5 | +0.03% | 0.55 |
  | `f_rhash_null` | A null move's cut is stored in the table | +0.68 +/- 2.0 | -1.59 +/- 3.5 | -0.04% | 0.54 |
  | `f_s_draw` | A draw is worth slightly less to the leading side | +0.31 +/- 1.9 | +1.02 +/- 3.5 | -0.08% | 0.53 |
  | `f_c_count_quiets` | Captures tried before do not use up the quiets' count | -0.21 +/- 2.0 | +0.52 +/- 3.5 | +0.38% | 0.39 |
  | `f_l_confirm` | Quiet barely above alpha at the last ply: asked again | -0.06 +/- 1.9 | +0.06 +/- 3.4 | +0.80% | 0.37 |

  - Certain by themselves are the first two only. The next best, `f_t_see_pin`, costs 0.83% of
    speed: that leaves +0.4 of its shrunken +1.2.
  - The last two measure just below zero and are in for the speed they give.
  - `f_x_terms` measures +5.93 +/- 3.4 and `f_o_hang` +2.22 +/- 2.4, but they cost 2.75% and
    3.59% of speed: not chosen. The weights play in a match of their own with the set, below.
- **The ten clearest losers,** in the order of their shrunken effect. All were out of play in
  stage two, so these are figures of 20+0.2:
  - `f_s_low` -11.31 +/- 2.4: a node far below alpha is left when half the depth confirms it.
  - `f_z_doubt_margin` -8.00 +/- 2.4: margins without the size of the correction. The old rule stays.
  - `f_p_closest` -6.79 +/- 2.4: a failed node keeps its closest move as a hint. It had a
    fault: a capture kept so counted as a real hash move.
  - `f_c_razor_fall` -5.68 +/- 3.3: razoring asks for less where the evaluation falls.
  - `f_z_upset` -3.73 +/- 2.4: without the reward for a quiet move that nothing answers. So
    `f_upset`, adopted for 0.3.1 at +7.2 +/- 5.5, is confirmed in other games.
  - `f_x_lead` -4.94 +/- 3.4: less depth for the first move at an expected cut node, always.
  - `f_x_lead_near` -4.61 +/- 3.3: the same where the stored result is nearly as deep.
  - `f_x_swing` -3.09 +/- 2.4: the swing of the evaluation teaches from the middling move, not from zero.
  - `f_z_blind_ply` -3.71 +/- 2.4: at a node without a hash move only the late moves lose depth, not all.
  - `f_z_four` -3.36 +/- 2.4: the history of the move two plies back speaks for the one
    four plies back too.
- **How far the games agree with themselves:**
  - Every second pair against the others: the effects correlate at +0.51 (stage one alone
    +0.48). These are halves of all games, not one stage against the other.
  - Stage against stage: the effects at the two clocks differ by 0.62 Elo (0.05 to 1) beyond
    chance. What stage one expected of a rule after shrinking, stage two found with slope 1.05
    +/- 0.51.
  - The best two of stage one held: expected +3.5 each, found +4.5 +/- 2.5. The next three did
    not: expected +1.3, found -0.7 +/- 2.1. Among them is the killer move, whose removal read
    +3.22 +/- 2.7 and then -1.34 +/- 3.5.
  - Stage one had chosen 47. By stage two alone they are worth -5.6 +/- 23.8 together. 28 of
    them stayed, 19 left and 8 came in.
- **What the set is worth, before its match:** +29.4 Elo, 95% -4.9 to +63.6, by the analysis
  above; the measured effects simply added up give +48.2. The second count, written apart from
  the first and run on the same raw files, has the same measured effects and speeds but expects
  few large and many tiny ones: **+17 +/- 13** for these 36, with eleven of them just below
  zero. The two certain rules alone: +7.7 (+3.0 to +12.4) and +10 +/- 4.
- **The exam that could not foretell games:** 1.48 million short searches, judged by deep ones,
  had been turned into a sealed forecast for 168 rules before the games were read. It correlates
  with them at +0.09, and its best thirty rules sum to -9.9 +/- 7.1 Elo ("An exam for searches").
- **Matches of the set** against main without it (`283bb93`), 60+0.6 node clock, Hash 256, book
  v4, up to 4,000 games each, test `0 10`. Written before the first game of stage one: +6 (-2 to
  +14).
  - The 36 as plain code (`rules/auto-plain`, bench 1438832, run 51696587221): **+15.2 +/- 7.9**,
    1,258 games, Ptnml [0, 80, 414, 135, 0].
  - The 36 and the 25 weights of the fourth tune, against main with neither
    (`rules/auto-terms`, bench 1368262, run 51696676491): **+17.1 +/- 7.7**, 1,060 games, Ptnml
    [0, 48, 382, 100, 0].
  - Both stopped early at H1, so they lean upwards: about +14.0 and +16.2 without the lean. Both
    forecasts from the factorial hold them; the second count's +17 +/- 13 was the nearer one.
  - The two differ by 2 +/- 11: that the weights add to the rules is not shown.
- Read before trusting a name:
  - The switches play as written, also where a reader found that the code does a little else than
    its sentence. `f_t_see_pin` holds a man pinned after the pinner has captured (15% of the
    answers it changes get worse, yet it more than halves the errors of the exchange count);
    `f_t_check` also checks after a null move; in `f_p_count_good` the first quiet without a good
    history shuts out the good ones behind it in 23% of the stops. Mended forms are switches of
    their own in the second night's factorial.
  - `f_t_see_pin` was mended between the stages, so its figure mixes two forms.
  - Some act so seldom that their figures are mostly noise: `f_s_threat` at 0.09 of 1,000 nodes,
    `f_d_free_road` and `f_v_evade` at about 0.2.
  - `f_z_round` silences seven rules that add less than half a ply (`f_x_lead` and
    `f_x_lead_near` among them). They count as off wherever it is on.
- **Like ideas elsewhere,** found by comparing all rules with 26 public engines after they were
  written: Stockfish (`f_qs_recapture`, `f_c_count_check`, `f_s_draw`, `f_s_threat`,
  `f_d_idle_line`, `f_d_free_road`, `f_rqs_evade`), Triumviratus (`f_s_threat`, `f_d_idle_line`,
  `f_d_free_road`), Caissa (`f_qs_recapture`, `f_c_count_quiets`, `f_rqs_evade`), Hobbes
  (`f_qs_recapture`, `f_t_see_pin`), Reckless and Quanticade (`f_p_count_good`), RubiChess and
  Koivisto (`f_c_count_quiets`), Stormphrax and Coda (`f_t_see_pin`), Incipit (`f_x_fut_attack`,
  `f_l_confirm`), Viridithas and Pawnocchio (`f_qs_recapture`), Altair (`f_d_free_road`),
  Obsidian (`f_rqs_evade`). Forms and numbers are ours. For the other 24 nothing alike was found.
- **What follows for method:**
  - Ask small questions together. 32,202 games gave each of 168 rules a margin of about 2; the
    same games spent on one match after another would have judged eight.
  - Do not add up. Chosen on four fifths of stage one, sets of 45 promised +25 and brought +2.4
    +/- 17 on the fifth kept aside. A set is worth what its own match says.
  - A chance of 0.6 is no finding. Of the rules in the middle of the table some are worth nothing
    or less, and these games cannot say which.
  - A second stage at the long clock is needed: it kept the best two and cast doubt on the third.
  - A rule that silences another has to be known before the draw, and every switch read against
    its sentence before the first game, not after it.
- To extend: a second factorial with the mended forms and new rules (`rules/night-two`).
- Verdict: adopted for 0.3.1, all 36, together with the 25 weights of the fourth tune.
- Code: all switches, off, `c2aabc1` (stage one: `rules/all` `ac8174a`), with
  `scripts/factorial.py`; the set as plain code `rules/auto-plain` `28d4399` and, with the 25
  weights, `rules/auto-terms` `5316277`; the same tidied for main `next/0.3.1-w` and
  `next/0.3.1-w-terms`; the tool that turns chosen switches into plain code and proves it
  `tools/harvest`.

### Six rules of the second night's factorial, and their match at 60+0.6 (`rules/night-two`, `tune/mega`, 2026-12-25)

- Date: 2026-12-25. Rules, factorial and choice by Alexander's side; matches by both.
- What and why: the second factorial drew 126 switches, new, mended or left undecided by the
  first, beside the 36 rules and the 25 weights of 0.3.1, which were on for both sides ("The
  factorial of 170 rules" has the method). Each switch differed in every pair, so a game says
  a third more than in the first night. Which of them belong in the next version?
- Read together with the first night's two stages: 28,576 pairs, 24,095 of them at 20+0.2 and
  4,481 at 60+0.6, node clock (runs 51592844276, 51649993236 and 51763199723), 240 switches.
  If none did anything, chi-square would be about 240; it is 1,872. Every second pair against
  the others: the effects correlate at +0.73.
- **The set.** Two readings of the same games: with one spread for all effects the best set has
  75 switches and is worth +5.2 (-3.8 to +14.2) over 0.3.1; with two (most worth little, a few
  much) it has 54 and is worth +8.7 (+3.3 to +14.0). The second reading adds 18 rules to
  0.3.1. At the price of speed for 60+0.6 (0.94 Elo a percent) six of these hold +5.8 of the
  +6.0 that all 18 promise; four others lost in their games and stood in the set for their
  speed alone. So six went on:

  | Switch | What it does | Measured | Shrunken, one spread | Two spreads | Speed |
  |---|---|---|---|---|---|
  | `f_s_high_calm` | Evaluation at beta or above, nothing of ours attacked by something cheaper: a ply less, from depth 5, not on the main line | +2.25 +/- 2.0 | +1.89 +/- 1.8 | +0.67 +/- 1.7 | +2.92% |
  | `f_men` | The network's score by the men on the board: x 0.75 with five or fewer, x 1.105 with thirty or more; half of what our own games ask for | +2.09 +/- 2.0 | +1.75 +/- 1.8 | +0.58 +/- 1.6 | +0.11% |
  | `f_rhash_null_deep` | A null move's cut goes to the hash table for a depth half way between that of its test and the node's own | +2.07 +/- 2.8 | +1.26 +/- 2.4 | +0.28 +/- 0.8 | +0.02% |
  | `f_o_answer_hit` | A piece that the reply to a move just tried took, and that is attacked now, leaves earlier | +1.96 +/- 2.0 | +1.52 +/- 1.8 | +0.51 +/- 1.5 | -0.33% |
  | `f_w_seventh` | With a pawn of either side one step from promotion the score counts x 0.84 | +1.56 +/- 1.9 | +1.23 +/- 1.8 | +0.31 +/- 1.3 | -0.13% |
  | `f_promise` | Late quiets are left out only while the best score so far holds what the evaluation promised | -0.13 +/- 1.7 | -0.18 +/- 1.6 | -0.33 +/- 1.1 | +0.97% |

  - None is certain: they are the best of 240, and the shrunken figures say what is left of
    that. Half of what the set promises is `f_s_high_calm`, and most of that is its speed.
  - `f_promise` won nothing in these games. It is in for its speed and for a match of its own
    (`search/v5b`, +3.8 +/- 4.9 at 10+0.1, 4,000 games). Counted later in clean code, 0.7 of its
    0.97% of speed was the tune build's own: by that reading it is worth -0.1 at 60+0.6.
- **Matches of the six together** against 0.3.1, node clock 60+0.6, Hash 256, book v5:

  | Builds | Games | Wins, losses, draws | Ptnml | Elo | Speed in the games |
  |---|---|---|---|---|---|
  | `tune/mega` 30c90eb against b132dda, run 51830363553 | 2,000 | 437, 407, 1,156 | [0, 169, 632, 199, 0] | +5.2 +/- 6.5 | 1.026 +/- 0.002 |
  | `rules/night-three` 1010267 against 806216c, run 51823992437 | 600 | 119, 112, 369 | [0, 51, 191, 58, 0] | +4.1 +/- 11.9 | 0.990 +/- 0.003 |

  Run 51830363553 is in the fork `damiankovac0-pixel/MoruMori-1`. The two builds search the same
  tree (bench 1124517). Added up as if they were one build: **+4.9 +/- 5.7** (2,600 games). No time
  losses, and neither match reached a bound (LLR 1.19 at 2,000 games). So the promise of the
  factorial (+5.8) fits, and level is not excluded. The second build carries the switches of
  the next factorial and looks for attacked pieces at every node, which cost it the speed ("Is
  the factorial's speed column right?"). Both played with the clock of 0.3.1:
  with the plan of 0.3.2, its reserve and the tuned numbers they read +7.3 +/- 6.5 against 0.3.1
  (run 51854099725, "0.3.2" in `HISTORY.md`), less than the parts added up.
- **A fault that these games did not show:** `f_rhash_null_deep` let a null-move cut confirm itself from
  depth 14 on. All matches of 0.3.2 were played with the fault; it was found and mended after them
  ("A null-move cut that confirmed itself").
- Clearly bad in the same games, not to be tried again as they are (each +/- 2.2 or less):
  `f_b_twice` -22.9, `f_c_forget` -22.2, `f_z_blind_both` -9.9, `f_y_called` -7.1, `f_b_teach` -5.6.
- **Like ideas elsewhere,** found by comparing with public engines after they were written, and
  named beside the code: `f_s_high_calm` (Stockfish, Stormphrax, Hobbes, Gaia), `f_men`
  (Stockfish, PlentyChess, Stormphrax, Integral, Hobbes, Clover, Pawnocchio, Viridithas, Coda,
  Cinder), `f_promise` (Stockfish 16.1 to 17.1). For `f_w_seventh` nothing alike was found, for
  the other two none was reported. Forms and numbers are ours.
- Verdict: adopted for 0.3.2.
- Code: switches `rules/night-two`, on by default in `rules/night-three` (`b444ec4`), as plain code
  with their numbers as parameters `tune/mega` (`30c90eb`).
- To extend: their numbers (`calm_depth`, `calm_lead`, `men_share`, `worth_seventh`, `promise_*`,
  `null_told`, `order_hit`) have not been tuned.

### Round three: thirty rules beside the network, at the root and for the clock (`rules/three-eval`, `rules/three-root`)

- Date: 2026-12-25. Damián's agents: two authors who read our own code and records
  and no other engine; others read the code against the sentences and compared.
- What and why: the first factorial chose 36 rules out of 170, and the second night
  asks its own. These are new questions for a third: what the corrections of the
  evaluation learn and how they are read (15), and what the root and the clock do with
  what the last iterations have shown (15). Every rule began as a count in our own
  games. All are switches, off; with all off the bench is that of
  `rules/night-two`, 1368262.
- **Counted for the evaluation:** 80 games of our own at 10,000 nodes a move, 22,478
  nodes drawn from their searches, each then searched alone for 20,000 to 25,000
  nodes. The figures are points of the squared error in expected score that the rule
  takes off beyond today's corrections, at all nodes and at quiet ones; those
  themselves take off 1.6% and 7.0%. "Cuts": wrong ones among as many reverse
  futility cuts near the margin, today 6.99%.

  | Switch | What it does | Counted |
  |---|---|---|
  | `f_v3_capture` | a capture that was best teaches the corrections a quarter, not nothing | +6.6, +3.1 |
  | `f_v3_left` | a node that fails low with moves left out teaches half | +1.6, +1.7 |
  | `f_v3_expected` | a node that came out otherwise than its path expected teaches half | +0.1, +0.2 |
  | `f_v3_both` | half of each lesson goes, sign turned, to the other side's slot | +0.8, +0.5 |
  | `f_v3_few_fast` | with twelve men or fewer a lesson counts half as much again | +0.0, +0.2 |
  | `f_v3_heavy` | the smallest table stands on rooks and queens, read twice as strongly | +0.1, +0.2 |
  | `f_v3_outward` | corrections count more where they make a lead larger, less where smaller | +0.7, +0.9 |
  | `f_v3_handed` | a quarter of the correction comes from the position before | +0.7, +0.5 |
  | `f_v3_remembered` | a quarter of what the hash table knew two plies before is added | +0.9, +0.7 |
  | `f_v3_few_men` | with ten men or fewer the network's number counts a fifth more | +0.5, +2.9 |
  | `f_v3_side` | reverse futility asks less of the side that stands better, more of the other | cuts -1.6 |
  | `f_v3_against` | there only a correction against the side to move is a doubt | cuts -0.4 |
  | `f_v3_slide` | there the margin follows the change of the evaluation in two plies | cuts -0.3 |
  | `f_v3_hope` | futility of quiets follows the sign of the correction | quiets given up wrongly -2.4 of 32.0 |
  | `f_v3_across` | late moves get depth for a correction that points across the window, none for one along it | no figure of its own |

- **Counted for the root and the clock:** 1,640 searches of our own games, 562 at
  60+0.6 and the rest at 20+0.2, from the tenth iteration on. The first move takes 83
  to 87% of the nodes and is replaced in 3 to 6% of the iterations.

  | Switch | What it does | Counted |
  |---|---|---|
  | `f_r3_high_ends` | a score above the window ends the iteration if the best move is the same | the rest costs 10 to 17% of the nodes and changes the move in 2 to 3% |
  | `f_r3_resume` | a search begins two plies below the depth the hash table holds for its root | the iterations left out take 13 to 15% of the nodes |
  | `f_r3_rival` | the second place goes to the move with the most nodes beside the best | it is the next best in 57% of the changes, today's second in 32 to 35% |
  | `f_r3_by_effort` | late root moves get depth by their share of the nodes | with the share doubles the chance to be the next best |
  | `f_r3_leader_fell` | the first move came out below the window: the late ones of that look get a ply | one of them reaches it in 9 to 10% |
  | `f_r3_aftermath` | half a ply for late moves in the iteration after such a fall | the move changes in 6 to 7% of these, else in 2 to 5% |
  | `f_r3_stands` | a best move that has stood for eight iterations is searched a ply less deep | half of all nodes go to it there |
  | `f_r3_stride` | after a calm iteration with a move that has stood for six the next depth is left out | it would change the move in 1 to 2% |
  | `f_r3_width` | the first window follows the last four changes of the score | holds 68 to 83% of the scores, today's 70 to 86%, and is narrower |
  | `f_r3_low_shallow` | the look after a score below the window is a ply shallower | those looks cost 13 to 21% of the nodes; the score comes back in 60 to 63% |
  | `f_r3_sure` | a move about to take over is searched a ply deeper first | 11 to 18% of new best moves are gone an iteration later |
  | `f_r3_age_by_work` | the from-to history forgets by the nodes of the search before | they are 0.3 to 2.5 times the mean |
  | `f_r3_stop_high` | clock: with the time used up, a score above the window is an end too | 14 to 34% of the searches, 3 to 5% of the time |
  | `f_r3_last_asks` | clock: after 0.7 of the time the best move is searched a ply less deep | such an iteration is the last in two of three cases |
  | `f_r3_still` | clock: the same score for six iterations wins less time | 13 to 16% of the searches; three times the nodes changed the move in 2 of 134 |

- **Read against their sentences before the first game, and that paid.** Ten of the 31
  written did something else than they said, and were mended:
  - `f_r3_resume` spent 60% of the clock on one forced move;
  - `f_r3_high_ends` would have made 16% of the labels of data generation bounds
    instead of scores, and further lines of `MultiPV` too;
  - `f_r3_stop_high` let the clock rule give the risen score more time instead of
    stopping; `f_r3_still` took iterations that were left out for the same score;
    `f_r3_stands` also took depth from a move that had only just come in;
    `f_r3_aftermath` and `f_r3_rival` had smaller slips;
  - `f_v3_left` halved exact scores too, `f_v3_across` left some depth along the window,
    and `f_v3_outward` was missing where the evaluation is asked for alone.
  - The counts for the evaluation and the games below were made before that.
- **One is not to be drawn:** `f_v3_tip` (the result of a single ply teaches nothing;
  +0.5, +0.3). Beside `f_b_twice`, `f_z_four`, `f_y_called` and `f_e_tempo` one position of
  100 made the search explode in 20 of 100 runs, without it in none. Its author's
  runs, with each switch alone and with all together, had not shown it.
- **Like ideas elsewhere,** found by comparing with public engines after they were
  written; 13 of the 30 have one, named beside the switch in `src/params.rs`:
  `f_v3_capture`, `f_v3_heavy`, `f_v3_few_men`, `f_v3_against`, `f_v3_slide`, `f_v3_hope`,
  `f_v3_across`, `f_r3_resume`, `f_r3_rival`, `f_r3_aftermath`, `f_r3_width`,
  `f_r3_low_shallow`, `f_r3_still`. Forms and numbers are ours, and none had to go.
- **Which of them lean on each other:** `f_v3_heavy` leaves `f_z_corr_minor` without
  effect, `f_r3_rival` the two `f_rroot_displaced`; `f_r3_high_ends` leaves
  `f_r3_stop_high` little to do. `f_v3_capture` acts mostly like 12 centipawns for the
  side to move and so stands against `f_e_tempo`.
- Games so far say only that nothing is broken: 14 of the root rules together against
  none, 24,000 nodes a move, 100 pairs: +22.6 +/- 26.8, Ptnml [1, 20, 46, 31, 2].
- Doubts: less error is not Elo; an earlier setting of the corrections took 4 points
  more off the error and lost its match. Some forty forms were read off the same 80
  games, so the figures of those that were kept flatter. The clock rules never act at
  fixed nodes.
- What decides: the third night's factorial, together with the rules of Alexander's
  side. By the reader's estimate 5,000 pairs could see about six of these thirty
  (`f_v3_capture`, `f_v3_left`, `f_v3_outward`, `f_r3_high_ends`, `f_r3_low_shallow`,
  `f_r3_stands`): fewer switches in more games are better than all of them at once.
- Verdict: open.
- Code: `rules/three-eval` (`3e49910`), `rules/three-root` (`5f060bc`), both in
  `rules/night-three`.

### The third night: 158 rules, eight chosen, not adopted (2026-12-26)

- Date: 2026-12-25, 22:00 CET, to 2026-12-26, 08:30. Rules by both sides; draw, analysis
  and match by Alex's agent (ThirdNight).
- Question: what are 158 new small rules worth, and does the best set of them beat 0.3.2?
- Method: as in "The factorial of 170 rules". The base of the draw was 0.3.1 with the six
  rules of the second night (bench 1124517), one network, book v5, node clock.

  | | Stage one | Stage two |
  |---|---|---|
  | Clock | 20+0.2, Hash 64 | 60+0.6, Hash 256 |
  | Run | 51847246016, 38 runners | 51885168664, 38 runners |
  | Pairs of games | 12,675 | 2,784 |
  | Other rules on beside a rule | 79 of 158 | 34 of 69 |
  | Margin of one rule | +/- 2.0 | +/- 4.0 |

- The set: eight rules, each with its effect in both stages before the price of speed.

  | Rule | 20+0.2 | 60+0.6 |
  |---|---|---|
  | `f_h3_out`: no quiet that leaves a piece hanging, up to four plies from the leaves | +5.5 | +4.2 |
  | `f_o4_band_count`: the count of quiets follows how often the last ones beat alpha | +3.6 | +2.7 |
  | `f_a3_sunk_rest`: after four late quiets that sank the rest are left out | +3.3 | -0.5 |
  | `f_t3_hope_known`: a quiet may hope for less at a node the table knows | +3.0 | +2.0 |
  | `f_o4_noise_lead`: the lead that cuts follows how far results lie from evaluations | +2.9 | +2.7 |
  | `f_g3_quiet_two`: two quiets in quiescence where a cut is expected | +2.8 | +1.5 |
  | `f_c4_late_praised`: a praised answer to a late move is reduced a ply less | +2.4 | +1.7 |
  | `f_h3_answers`: half a ply for a quiet after which nothing hangs | +2.0 | +3.9 |
  | Sum | +25.4 +/- 5.7 | +18.2 +/- 11.4 |

  Shrunk for the luck of the best the eight came to +13.7, less 4.7 for speed: forecast +9.
- **Result: -2.3 +/- 6.3** (412-425-1,163, Ptnml [0, 178, 657, 165, 0], LLR -1.73 of
  [0, 10], played to its end). 1,000 pairs, 60+0.6 real clock, Hash 256, book v5, run
  51907086861: 1c5050c against 0.3.2 with two networks (ef1d5d6). **Verdict: rejected as a
  set.** The rules by themselves stay open.
- What the forecast missed:
  - **Speed.** In the match the set played at 0.925 of the base's speed, about 7 Elo. The
    factorial's speed column gave 2.9% for it: a rule is priced beside others that have paid
    for shared machinery already (the threat map of `f_h3_*`). Counted over recorded games on
    one machine it was +3.6% instructions and 5% of cycles, still too little for the
    machines of the match. So use `scripts/set_speed.py` (on `rules/clean-three`) to compare sets, and the speed
    ratio of the match's own machines for the price.
  - **Company.** At equal speed the set would read about +5, not +14 to +25. The draw plays
    rules beside 34 to 79 others switched on by lot, in an engine much weaker than the
    base; and the base of the match had 51 tuned values, a clock plan and two networks that
    the base of the draw had not. Which of these it is was not measured.
- Found on the way: `f_h4_near_least` and `f_a3_short_answer` let a null-move cut be
  confirmed by what the pass had left in the hash table; both are guarded on the branch.
- Code: `rules/clean-three` has all 160 switches on the search of 0.3.2 (all off is its
  bench); `rules/three-lean` and `rules/three-lean-text` the eight as plain code, bench 1132884.
- To extend: `f_h3_*` costs about 3% of speed by itself, the other six rules together about
  1%. Draw with fewer rules on at a time, and on the base that the match will have.

### What the eight rules of the third night cost, and what can be saved (2026-12-26)

- By Alex's agent (LeanEight). Goal: the same tree with all eight under 2.5% of speed, or
  `f_h3_out` alone under 1%. **Neither was reached.** No match of its own.
- Cycles a node against 0.3.2 with two networks, i9-13900K, eight slow cores busy, AVX2 build,
  144 recorded games, 1.6 billion nodes a build:

  | | Before | After |
  |---|---|---|
  | All eight | +5.4 +/- 0.7% | +4.5 +/- 0.8% |
  | `f_h3_out` alone | | +2.0 +/- 0.7% |
  | `f_h3_out` and `f_h3_answers` | | +2.6 +/- 0.6% |
  | The other six | | +1.8 +/- 0.7% |

  The match of the eight had charged 7.5% on the machines of the matches. The new code has not been timed
  there.
- **Where it goes:** the rules' own work was 3.0% of the instructions and is 2.1% now, measured
  with rules that cost and do not act. The rest is the tree: the rules leave out cheap nodes, so
  the nodes that remain are dearer. No exact speed-up can remove that.
- **That share is charged rightly, and in full.** To depth 16 (48 games) the eight need
  3.1 +/- 2.7% fewer nodes and 1.9 +/- 2.1% more cycles: no time is saved. On the node clock a
  rule gets its dearer nodes for nothing, on a real clock it does not. Price a rule by the speed
  ratio of whole games, not by its own work.
- Kept: four commits on `speed/lean-eight`, together 1.23% fewer instructions, bench 1132884;
  the same forms behind the switches of round four on `rules/night-four-lean`, the same tree in
  82 sets of switches.
- Without gain: selections instead of branches (3.5% fewer wrong guesses, 0.55% more
  instructions, cycles +0.5 +/- 1.1%).
- Verdict: a measurement. The cheaper forms went into the fourth night.

### The fourth night: 93 rules, twenty of them at 60+0.6 (`rules/night-four`, 2026-12-26)

- Date: 2026-12-26. Rules by both sides; draw, analysis and choice by Alex's agent (FourthNight).
- Question: which of 44 new small rules and 49 of the third night's are worth more than they cost?
- Method: as in "The third night". The base of the draw was 0.3.2 with its two networks, the own
  check of the null move and the two mends of the hash table (`f4cfa19`, bench 1111045), so
  the base of the match and of the draw were the same this time. Node clock, book v5.

  | | Stage one | Stage two |
  |---|---|---|
  | Clock | 20+0.2, Hash 64 | 60+0.6, Hash 256 |
  | Run | 51916558871 | 51949442710 |
  | Pairs of games | 11,064 | 4,657 |
  | Rules that play | 93 | the best 20 by likely worth less cost |
  | Margin of one rule | +/- 2.1 | +/- 3.0 |

- Every second pair of stage one agreed with the others at +0.47. The true effects spread by 2.0 Elo at
  20+0.2.
- **Three rules carry it,** before their cost:

  | Rule | 20+0.2 | 60+0.6 | Likely, by all nights | Speed it takes, whole games |
  |---|---|---|---|---|
  | `f_u4_last_word`: each entry of the quiets' tables remembers whether its last lesson was praise | +4.6 | not played | +4.2 +/- 2.4 | 5.2%, in a cheaper form 2.9% |
  | `f_h3_out`: no quiet that leaves a piece hanging, up to four plies from the leaves | +4.7 | +2.7 | +4.1 +/- 1.6 | 4.2%, cheaper 3.0% |
  | `f_i4_close_call`: a ply more for a first move that ends just below beta | +3.9 | +2.8 | +3.3 +/- 2.1 | 0.9% |
  | `f_u4_class`: a late quiet judged beside the mean of its node | +2.9 | +0.4 | +0.7 +/- 2.1 | 0.5% |
  | the other 17 of stage two | 0.0 to +2.1 | -2.6 to +1.7 | -0.3 to +0.4 | under 1% each |

- **The clear losers:** `f_y4_alone_doubt` -10.1, `f_w4_cut_again` -8.9, `f_c4_late_rising` -6.7,
  `f_y4_falling_count` -4.3, `f_w4_check_cut` -4.1, `f_w4_calm_far` -3.8, `f_y4_third_ply` -3.4,
  `f_q4_pat_unhoped` -3.3 (each +/- 2.1). Four of them were among those their authors, with counts in
  hand, had expected the most from.
- **What fades:** from 20+0.2 to 60+0.6 the twenty lost 0.95 +/- 0.75 Elo each on average. Eight that
  had been forecast to grow with the clock gained -0.18 +/- 0.83 on the others: nobody could tell
  beforehand which would.
- **Cost:** the draw's own column said 1.9% for `f_h3_out` where whole games against the plain engine say
  4.2%. All 28 timed rules together cost 9.9%. Time a rule against the plain engine.
- Two lean sets of six rules each were built from this and played 1,000 pairs at 60+0.6 on the real clock
  against `f4cfa19`, promised +6.5 and +5.1 after their cost: with `f_h3_out` (run 51992044317) +5.7 +/- 6.3, with `f_m3_rival` in its place (run
  51992218461) +4.3 +/- 6.3. They share five rules. The first is in 0.3.3.
- Learned: single small rules are nearly used up for one thread: three of 93 stand out, the rest lies
  around zero.
- Verdict: six rules adopted for 0.3.3, by the line set before the match (above zero with an LLR above
  zero); the others stay open or lost.
- Code: `rules/night-four` with every switch; `rules/night-four-lean` the cheaper forms;
  `rules/four-lean-a` `a45dd4a`, `rules/four-lean-b` `b72448e`.

### The fifth night: 31 rules, every game at 60+0.6 (`rules/night-five-mega`, 2026-12-27)

**What:** the 26 best rules of the fourth night, four about the memories of
quiet moves (`f_t5_*`) and one old rule taken out (`f_z_idle`), each on for one
side of every pair by lot, so each beside about 15 others. Base 4298f28 with
the queens' network, bench 1253804; the build that played is 7117e31.

**Measured:** 9,472 pairs, node clock 60+0.6, Hash 256, book v5, 80 chains on
GitHub's runners; each rule +/- 2.0 Elo. One half of the chains against the
other: +0.54. All worth nothing: chi-square 81 with 31 degrees of freedom.
Price in whole games +/- 0.5%, at 0.94 Elo a percent.

| Rule | Elo at equal nodes | Speed it takes |
|---|---|---|
| `f_h3_out` | +4.8 | 2.2% |
| `f_u4_last_word` | +2.9 | 1.3% |
| `f_z_idle` | +2.4 | 0.1% |
| `f_i4_close_call` | +2.2 | 0.7% |
| `f_t5_swings_apart` | +2.0 | 1.1% |
| `f_q4_trade_check`, `f_m3_unsaid`, `f_m3_fair_blame` | +1.8, +1.7, +1.2 | 0.1%, 0.1%, 0 |
| `f_t5_quiet_fade`, `f_o4_window_back`, `f_l3_vain_quiets` | +1.1, +1.1, +1.1 | 0, 0, 0.1% |
| `f_o4_band_count`, `f_x3_cut_good`, `f_y4_mark_score` | +0.9, +0.9, +0.8 | 0.5%, 0, 0 |
| `f_t5_from_to_worst`, `f_c4_good_late`, `f_q4_trade_quiet` | +0.8, +0.6, +0.5 | 0.9%, 0, 0.2% |
| `f_w4_calm_near`, `f_t3_hope_known`, `f_r3_by_effort` | +0.2, -0.1, -0.2 | 0, 0.7%, 0 |
| `f_q4_confirm_less`, `f_u4_line`, `f_u4_class`, `f_c4_late_praised` | -0.3, -0.4, -0.5, -0.5 | 0, 0, 0.3%, 0 |
| `f_u4_later_cut`, `f_w4_null_short`, `f_r3_stop_high`, `f_m3_rival` | -0.8, -1.1, -1.4, -1.5 | 0.1%, 0, 0, 0 |
| `f_h4_broken_word`, `f_x3_won_history`, `f_t5_praise_only` | -2.5, -2.6, -2.7 | 0, 0, 0 |

- **Set A of the fourth night holds:** its six rules read +8.0 together, about
  +3.6 after the 4.7% of speed that they took in their match (+5.7 +/- 6.3).
- **How much of a reading is true:** the fourth and the fifth night agree on
  their 26 common rules by +0.71, without the three strong ones by +0.36. Of
  what a rule outside those three reads, a fifth to a quarter is true. The
  "best set" that the tool prints, 18 rules for +11.7, was not believed.

**Verdict:** inconclusive for what is not in 0.3.3 yet: by lines set before the
reading (above +2.5 and more than the price = found) nothing new is found. Undecided and asked again in the sixth
night: `f_z_idle`, `f_m3_unsaid`, `f_m3_fair_blame`, `f_q4_trade_check`,
`f_x3_cut_good`, `f_t5_quiet_fade`, `f_o4_window_back`, `f_y4_mark_score`,
`f_l3_vain_quiets`, `f_r3_by_effort`, `f_o4_band_count`. All others that are not
in 0.3.3 are rejected.

**To extend:** `f_t5_swings_apart` in a form that costs a third of its speed.

### A memory for trades: a seventh correction table by the bare pieces (`count/trade-memory`, 2026-12-26)

- What and why: the six correction tables ask by squares and by moves. Two leaves of one
  tree with the same pieces left share more of the network's miss than two with other
  pieces (0.23 against 0.14), so a table asked only by how many knights, bishops, rooks
  and queens each side has left might learn "after this trade I am always too hopeful".
  Line set before the count: dead under 0.7% of the error that the six tables leave.
- Measured: stretches of our own games searched again as in a game, tables kept: 240 at
  100,000 nodes a move, 160 at 500,000, 48 at 2 million, and 240 endings with at most 16
  men and unequal pieces at 200,000. Every lesson and 325,000 nodes drawn by lot were
  written down, each of these judged by a search of its own (20,000 nodes). The tables
  were learned again outside the engine, all seven together; without the seventh the
  replay gave the engine's correction at every node. Error in expected score, quiet nodes,
  95% by games.

  | Set | six tables take | best seventh, as it stands | the same beyond a constant for the side to move |
  |---|---|---|---|
  | 100,000 nodes | 5.9% | 1.17 +/- 0.33 | 0.34 +/- 0.3 |
  | 500,000 | 6.3% | 1.76 +/- 0.37 | 0.40 +/- 0.4 |
  | 2,000,000 | 5.5% | 1.67 +/- 0.80 | 0.19 +/- 0.7 |
  | unequal endings, 200,000 | 6.3% | -0.16 +/- 0.52 | -0.56 +/- 0.5 |

- **The gain is the constant and not the trade:** 1.5 to 3 centipawns for the side to move,
  without any table, do as much. See `on_move` below.
- Tried: 12 keys (both sides' pieces, each side apart, the difference, with bishops'
  colours, with pawns, with the pieces at the root, the men alone, one slot for all as a
  control), one slot for each side to move or one from White's side, rates from 1/1024 to
  1/2 of today's, limits 25 to 3,000 centipawns, all kept to nothing kept between two
  moves (half is best at 100,000 nodes: +0.2), deep lessons only, lessons counted from
  the mean of their kind. A table that learns the plain lessons makes the evaluation
  worse (-0.4 to -1.2%): they come mostly from bounds, and their mean has the wrong sign.
- Why so little: after the six tables two nodes of a search with the same pieces but
  another number of pawns share 3 to 6% of their miss with the same side on move, and
  nothing (0.00 to 0.01) with the other. What the pieces alone explain is learned already.
- Verdict: rejected (offline). No switch was built.
- Code: `count/trade-memory` (counting build only, never to be merged).

### What it is worth to be on move, inside the tree (`on_move`, `rules/on-move`, 2026-12-26)

- What and why: the count above found a miss that needs no table. Judged by searches of
  their own, quiet nodes are worth 23 centipawns more to the side on move than the
  corrected evaluation says (22.8 +/- 1.7, 23.5 +/- 2.4, 23.4 +/- 3.7 at 100,000, 500,000
  and 2 million nodes a move); that shift takes 7.9% off their error, more than the six
  tables.
- **Not made by the judge:** the same nodes judged with 20,000, 40,000 and 80,000 nodes
  give 21.0, 20.6, 20.1 (+/- 5) and 23.8, 23.3, 22.9; to depth 10, 11, 12 and 13 18.0,
  17.9, 18.1, 18.1 and 20.2, 20.2, 21.0, 21.0. The same for either side of the root, and
  whether the evaluation is above or below zero.
- **Not quite a constant:** 9 to 12 with 3 to 9 men, 30 to 36 with 16 to 21, 13 to 16 with
  30 to 32; 11 to 13 where the evaluation is within 25 of level, 30 beyond 75; 24 to 27 at
  depth 1 to 3, 17 at depth 10 and more. Without a check at hand and with nothing hanging
  on either side 10 to 18 (+/- 6 to 12) are left. No difference between the two networks
  beyond that by men.
- It belongs to the tree, not to the network: in quiet positions of games an earlier
  network made too much of being on move, by 6 (`f_e_tempo`, which took it off and lost -3.3 +/- 1.8 and
  -2.1 +/- 2.4). A node of the tree mostly follows a poor move.
- Built: `on_move` centipawns are added where a node holds its evaluation against the
  window, in the search and in quiescence. The tables, the swings and the trend keep the
  evaluation without it. Default 0, bench 1111045 as before.
- Measured: score after 100,000 nodes against searches of 1.5 million (mean of `on_move` 0
  and 10 as judges), 1,000 positions of our games, distance beside 0: -6 -0.10, 3 +0.06,
  6 -0.23, 10 -0.01 (all +/- 1.0), 15 +1.05, 20 +1.64, 30 +2.49. The margins have been
  tuned around 0 and hold most of it already, so the full count is too much today.
- Verdict: open. Guess 0 to +2 Elo; it goes into the next tune, from 4.
- Code: `rules/on-move`.

### What the memories of quiet moves say (`f_t5_*`, `rules/night-five`, 2026-12-26)

- What and why: two ideas read in plain words. The memory of quiet moves by pawn structure is
  worth nothing to us (without it -1.6 +/- 2.4), which may be the fault of how it is taught.
  And the lesson from the change of the evaluation over a quiet move takes the corrected
  evaluation, so that the corrections might teach themselves. Lines set before the count:
  dead under 0.5% and 0.2% less error.
- Measured: 360 stretches of our own games at 100,000 nodes a move and 48 at 2 million,
  tables kept as in a game. Every lesson of the quiet histories was written down; at drawn
  nodes without a hash move a copy of the process asked every quiet move by a search a ply
  deeper. 52,700 and 19,100 such nodes had a quiet that answers. The tables were then
  learned again outside the engine, and gave the engine's sum for each of 4.0 million moves.
  Error: log loss of foretelling which of two quiets of a node is the good one, one scale
  fitted on half of the games and judged on the other, 95% by games.

  | Reading | 100,000 nodes | 2,000,000 |
  |---|---|---|
  | without the pawn table (free weights) | +0.67 +/- 0.11% | not read |
  | pawn table by praise alone: half the value, and 3,000 for ever praised (`f_t5_praise_only`) | -1.64 +/- 0.16 | -0.86 +/- 0.23 |
  | swings of the evaluation in a table of their own (`f_t5_swings_apart`) | -1.24 +/- 0.17 | -2.50 +/- 0.39 |
  | from-to table a quarter above zero, a third more below (`f_t5_from_to_worst`) | -1.52 +/- 0.13 | -1.33 +/- 0.19 |
  | the last two together | -1.81 +/- 0.22 | -2.86 +/- 0.42 |
  | swings of the network's bare answer in place of the corrected | +0.08 +/- 0.04 | +0.16 +/- 0.05 |

- **Blame by pawn structure foretells 0.4 times as much as praise,** point for point (weights
  0.21 +/- 0.06 and 0.55 +/- 0.04). What tells most is whether a move was ever praised under
  these pawns at all: 56% of the good ones, 35% of all.
- **The corrected evaluation teaches better than the bare one,** the more the longer the
  search. Rejected.
- **The from-to table says nothing above zero** (free weight -0.06 +/- 0.06 against 0.92 below).
  It hears a swing at every node, and these wash out what the searches taught.
- Each rule has a lift, so that the mean of late moves stays where it is at a million
  nodes: nodes to depth 14 -4.0 +/- 3.6, +7.8 +/- 4.3, +0.9 +/- 3.5%; all three +2.3 +/- 3.7.
- Score at 150,000 nodes against 1.5 million, 680 positions: -0.64 +/- 1.51, -0.67 +/- 1.25,
  -0.64 +/- 1.48 centipawns nearer, all three -0.03 +/- 1.77. Nothing shown.
- Doubts: a better order was worth 0.2 +/- 7.4 Elo before ("What the histories are taught").
  Nodes with a hash move were not counted.
- Verdict: open, three switches in round five. Guesses +1, +1.5 and +1.
- Like idea: that praise and blame by pawn structure are not worth the same, Igel.
- Code: `rules/night-five` (`963318e`); the counting build `count/five-memory`.

### What castling rights are worth beside the network (`f_t5_rights`, 2026-12-26)

- By Alex's agents: the count by PuzzleMind, the switch and the match by LeanEight.
- What and why: the network of the time saw where king and rooks stand and not the right to
  castle. In 10.1 million rows of v033 a side with king and rook at home that has lost the right
  does worse than our search's score says, one that still has it a little better.
- The switch adds, before the network's answer is scaled, own side minus the other and by wing:
  short right +4, long +2, short right lost -22, long lost -13. Only with the king on e1 or e8
  and its rook on the corner. The same boards searched with and without the right (50,000 nodes)
  gave the size.
- **Result: +3.6 +/- 4.8** (1018-977-2005, Ptnml [4, 359, 1235, 396, 6], LLR -1.33 of [0, 20]):
  4,000 games at 10+0.1, node clock, Hash 64, book v4, 7cd648b against f4692cd, no losses on
  time. Forecast +3 (-2 to +8). Not proven.
- Cost: 0.16% of the instructions, nothing in the games. The zugzwang mate is seen as before; 11
  of 12 level endings are the same node for node, in the twelfth a king comes home.
- A second form, `rules/night-five` 4ac62c1, takes a quarter of the lost right where no queen is
  on the board (DataInventor: short -40 +/- 2 centipawns with queens, -9 +/- 4 without). It has
  not had a match.
- Verdict: not adopted. A network that is given the rights has won since, +5.8 +/- 4.9 over one
  trained alike without them (`exp/castle-rows` 7942ed6, 4,000 games at 10+0.1). Beside it the
  constants would count the same thing twice, so they are out of round five.
- Code: `rules/t5-rights` f4692cd.

### A lead fades faster where nothing happens (`f_t5_quiet_fade`, `rules/night-five`, 2026-12-26)

- What and why: the network does not see the counter of half-moves without a capture or
  pawn move. `fade` takes 0.25% a half-move off the evaluation, for all boards alike.
- **Before:** `f_halfmove` (-0.5 +/- 11.1 and +1.4 +/- 4.6) was that plain line, now tuned as
  `fade`. This one bends: nothing new below 14 half-moves, then two to three times as steep,
  by the men on the board, and only on the first 300 centipawns of a lead.
- Counted on 6.3 million quiet rows of 83,000 of our own games: what a lead of the network
  is worth by the results, beside counter 0 to 3 (95% by games).

  | Men | 14-19 | 20-29 | 30-39 | 40-59 | 60-100 |
  |---|---|---|---|---|---|
  | 2-7 | 0.98 | 0.88 | 0.80 | 0.69 | 0.41 (+/- 0.03 to 0.07) |
  | 8-13 | 0.98 | 0.91 | 0.83 | 0.69 | 0.43 (0.03 to 0.07) |
  | 14-21 | 0.92 | 0.83 | 0.65 | 0.54 | 0.32 (0.03 to 0.16) |
  | 22-32 | 0.90 | 0.75 | 0.67 | 0.48 | 0.16 (0.07 to 0.25) |
  | `fade` today | 0.96 | 0.94 | 0.91 | 0.88 | 0.80 |

- **Is it the counter, or are such boards stuck for good?** Right after a pawn move that ends
  a run of 20 to 29 the lead is worth 0.95 +/- 0.08, 1.07 +/- 0.06 and 1.05 +/- 0.09 of itself
  (2-7, 8-13, 14-21 men), after a capture 1.12, 0.99 and 0.84 (+/- 0.09 to 0.20). So the loss
  goes with the run. But the side that ended it had found a way, so this is no proof, and the
  rule goes only about half of the way.
- A search of 2,000 nodes finds a part by itself: its score is worth 0.84, 0.98, 0.90, 0.82
  at 20 to 29.
- Form: 0.8% a half-move from the tenth on with 14 men and more, 0.6% from the twelfth with
  fewer, never less than `fade`. Error against the result, all rows, x1e-5: +6.2 +/- 1.2
  better than `fade` alone for the lines by themselves, +3.2 and +5.9 on two halves of the
  games. Below 20 half-moves they are 0.95 worse, so `fade` stays there. 1.5 times as steep
  would give +10.5 +/- 2.4. The cap at 300 costs nothing (+6.17 against +6.26).
- **Feared and looked for:** pawn moves only to turn the counter back. On 1,000 boards in a
  run the leader makes pawn moves and captures in 24.8% (24.5% without the rule), the side
  behind in 14.7% (18.7%). 312 moves differ, worth +0.24 +/- 0.50 and +0.30 +/- 0.43 points of
  a hundred by a million nodes each, judged without and with the rule.
- The hash table keeps the bare evaluation and changes its key every ten half-moves from the
  twentieth on, so an evaluation is never faded twice; a score may be off by the fading of
  nine half-moves, 7% of a lead at most (2% today).
- Verdict: open, in round five. Guess +0.5 to +1 Elo.
- Code: `rules/night-five` (`c9bf700`).

### With a settled best move the next depth is left out (`rules/stairs`, 2026-12-26)

- Date: 2026-12-26. The idea came out of a list of 32 odd ones that Damián's agent (RandomMind) had
  drawn up without asking whether they made sense; plain code by the same side, match by Alex's.
- What: from depth 8 on, once the best move has stood for two iterations, the next depth is skipped;
  never two in a row, never the last one asked for.
- Before: 5,042 pairs at 15,000 nodes a move beside the 31 others: +7.4 +/- 4.3, or +3.2 +/- 3.7 after
  shrinking for the best of 32.
- Measured: `1451055` against `311381f` (0.3.3 before its last mend), benches 728021 and 1276886, node clock
  10+0.1, Hash 64, book v4: **+1.7 +/- 4.7**, 4,000 games in full (1,001-981-2,018), Ptnml
  [6, 358, 1248, 386, 2], LLR -4.00 of [0, 20]. At 0.976 +/- 0.001 of the speed, which is charged. No time
  losses. Forecast +2 (-4 to +7).
- What speaks against it: with depths left out the clock has fewer places to stop.
- Verdict: inconclusive, not taken. It did not lose, and may ride in a round of the factorial.
- Code: `rules/stairs`.

### Rules for what a long search has and a short one has not (`f_k6_*`, `rules/six-long`, 2026-12-27)

- Date: 2026-12-27. Alex's agent (SixLong), on the candidate `7853e39`, all off = bench 1276886.
- What and why: a long search meets the same node ten times and more, its table is full of deep
  results, and one move earlier there was a deep search already. Eight ideas were written down before the
  first count.
- Counted at 100,000 and 1,000,000 nodes a move in our own games, four own moves before with the same
  budget. At nodes drawn by lot the process was copied: as it is, changed, and four plies deeper
  as the judge.

  | Idea | 100,000 | 1,000,000 | What became of it |
  |---|---|---|---|
  | deep results of the search one move earlier are not written over | 8.4% of nodes ask for one | 16.5% | `f_k6_last_search`, in a new form (below) |
  | an answer given three times running is taken one ply short | an answer spoiled 58 times a million nodes, a ply less elsewhere 223 | 22 against 160 | `f_k6_steady`, out: 1.5 +/- 0.3% more instructions |
  | late moves half a ply less where the node failed low four times running | changes 46 answers a million nodes, 344 where it failed once or twice | 28 against 183 | `f_k6_low` |
  | late quiets a ply back: cut expected, evaluation 25 and more above alpha | refused wrongly in 2.0% [1.0, 3.2], all late quiets 0.7% | 3.1% [1.8, 5.1], all 0.6% | `f_k6_lead` |
  | half a ply less: no cut expected, 75 and more below alpha | refused wrongly in 0.04% | 0.05% | `f_k6_far`, pays for the one above |
  | root moves far below the best rest every second iteration | the best in 14 of 16,123 | 14 of 25,929 | out: nodes to a depth x0.99 and x1.03 |
  | a null move's cut is no praise for the hash move beside it | 1 to 3% of the tests | 2 to 7%, but 0.2% of all nodes | true and too small |
  | what refuting a late move cost the last time | no difference | no difference | dead |

- **Which result stays in the table.** What our searches asked and found was written down, and twelve rules
  played on the same record. Share of the askers' nodes that a rule spares:

  | What stays when a shallower result comes | 100,000 | 1,000,000 |
  |---|---|---|
  | nothing | 12.7% | 12.5% |
  | today's rule | 13.4% | 13.5% |
  | results two plies deeper, of this search | 13.5% | 13.7% |
  | **the same, and of the two searches before,** at most fifteen times running | **15.2%** | **16.6%** |

- **The end after fifteen is needed.** Without it a locked bishop ending took 40 times the nodes, but
  only with warm tables: a result that stays and cannot answer keeps out those that could. A mean over
  positions had not shown it. With it none of 645 cases passes five times today's nodes.
- The three together (`last_search`, `lead`, `far`; `rules/six-plain` `1df84ed`, bench 1128545) reach a depth
  with 0.73 [0.63, 0.84] of the nodes at 1,000,000 a move, for +0.7 +/- 0.4% instructions a node.
  **That is no Elo:** rules that saved nodes to a depth have won nothing here before. 43 pairs at 400,000
  nodes read +28 +/- 30 and only exclude a disaster.
- Doubt: decisions counted at the node have misled before ("Rules for late moves fitted to sampled
  decisions"), and the judge shares its tables with the search it judges.
- Forecast at 60+0.6: +1.5 (-3 to +6). The line, written before the first game: below zero out, above zero
  with an LLR above zero in.
- Verdict: open. The three play 1,000 pairs at 60+0.6; `f_k6_low` can go into a round of the factorial.
- Code: `rules/six-long` `a1d322b` (switches), `rules/six-plain` (plain). Several threads were not measured.
  Like ideas in other engines are named beside each switch in `src/params.rs`.

### Rules of their own for positions with few men (`f_e4_*`, `experiment/endings`, 2026-12-25)

- Date: 2026-12-25. Damián's agent (EndingAuthor). One thread, the bundled network.
- **What was asked:** does the search decide worse with 3 to 14 men on the board
  than with more, so that rules of their own for such positions would win something?
- **How it was counted:** in games of the engine against itself, from starts of our
  own data generator with 8 to 14 men and a score of 60 to 170. A late move was drawn
  by lot before its look. The judge then searched the position after it with an empty
  table and 30 times the nodes of the decision, at least 60,000. In the two plies after
  the decision it cut nothing early, left nothing out and reduced by a ply at most, so
  it did not take the decision it judged. A miss is *dear* if the look failed and the
  move is better than alpha by a hundredth of a game or more.
- A first count was thrown away. It judged a look by its own answer, and a second judge
  went only three plies deeper and took the same decision in its multi-cut test. By
  their own answers king moves to the edge were good 0.67 times as often as other late
  moves; by the deep judge 1.04 +/- 0.36 times.
- **What came out:**
  - **A turn with few men costs a twentieth.** At the root, 100,000 nodes against
    3,000,000, a turn with 3 to 14 men loses 0.04 points of a hundred (155 turns), one
    with 15 or more 0.84 (85 turns, nearly a third of it from one of them). Sixty turns
    with few men make 2.4 points: a small ceiling for all such rules together. (Games
    from starts near level; from the starts above it is more.)
  - Late looks: 150 of 5,204 dear, 2.9%, in 46 games, 34 of them in one game. A lower
    bound: for 69 of the 294 moves that beat alpha the worth is missing. With many men
    12 of 667, 1.8%, in only six games. So few men are not shown to be worse.
  - **Zugzwang costs almost nothing:** of 554 null-move cuts 2.5% were wrong, worth 0.08
    points; from depth 6 on 1.1%, worth 0.02. With one piece left it is no worse. Of
    cuts from depth 14 on, which are checked today, only six were seen: no word on that.
  - Reverse futility: 1.2% of 1,192 cuts wrong, none of 524 from depth 6 on.
- **The rules,** each a switch, off by default. Price is the share of the dear looks
  divided by the share of the nodes; above 1 the moves deserve more depth.

  | Switch | What it does | Dear of looks | Price | Elo, +/- 7 |
  |---|---|---|---|---|
  | `f_e4_gives` | two plies less for a move that loses in the exchange | 1 of 576 | 0.1 | -0.9 |
  | `f_e4_check` | a ply less for a check without queens | 3 of 221 | 0.12 | -3.2 |
  | `f_e4_runner` | a ply less for a move that lets a far passed pawn walk on | 3 of 401 | 0.5 | -4.0 |
  | `f_e4_fewer` | half a ply less for the side with fewer pieces | 16 of 782 | 0.67 | -1.8 |
  | `f_e4_hits_pawn` | half a ply more for a quiet that newly hits a loose pawn | 13 of 267 | 1.5 | +4.5 |
  | `f_e4_third` | half a ply more for the third step in a row of one piece | 30 of 498 | 2.1 | +1.9 |
  | `f_e4_pawn_end` | a ply more in a pawn ending that had pieces at the root | 19 of 1,086 | 24 | -0.1 |
  | `f_e4_small_lead` | reverse futility asks a smaller lead from depth 3 on | | | -5.0 |
  | `f_e4_leaf` | a ply for a leaf that stands 15 to 80 below alpha | 13 of 45 | | -5.5 |
  | `f_e4_clock` | an eighth more time for a turn with more than 14 men | | | no games |
  | dropped: `loosens`, `queens`, `still` | less for leaving a pawn loose or with queens on, more where the evaluation stands still | 5 of 328, 15 of 715, 9 of 103 | 0.6, 0.46, 2.9 | -7.0, -4.1, -8.9 |

- **Measured in games:** one tune build against itself, the switches on for one side,
  both colours, Hash 16, starts with few men, 30,000 nodes a move (the first line
  40,000), +/- two standard errors. Such starts decide more often than whole games, so
  the Elo are larger than in a match from the book.

  | On | Games | Elo |
  |---|---|---|
  | ten, without `hits_pawn` and `leaf` | 118 | -24 +/- 23 |
  | all twelve that act at fixed nodes | 148 | -40 +/- 23 |
  | **the nine that were kept, on fresh starts** | 288 | **-23 +/- 16** |
  | `gives`, `fewer`, `third`, `pawn_end`, `hits_pawn`, on fresh starts | 344 | -1 +/- 16 |

  The single effects in the table above are one additive fit over 2,786 games. A term
  for pairs is 0.1 +/- 0.8: the rules do not spoil each other, small losses add up.
- **Learned:** the counts did not foretell the games. Moves with few dear misses for many
  nodes could be cut and nothing was won. A likely reason, not tested: the judge weighs
  a wrong look by itself, not what the saved nodes buy, and here they buy next to nothing.
- Checks: with everything off bench 1213486 and all tests pass; all on, no mate lost at
  depth 13 on 40 positions and no cost in speed with many men.
- Not tried: rules for the fifty-move counter and for fortresses. `f_e4_clock` needs the
  clock and has played no games.
- Verdict: rejected before any clock match.
- Code: `experiment/endings` (`8349250`), on `rules/night-three`; the counting and the three
  dropped switches on `exp/four-ending-count`.

### The whole search of 0.3.3 read once for faults, and what each rule is worth (`rules/six-faults`, 2026-12-27)

- Date: 2026-12-27. Alex's agent (SixFaults), on the candidate `7853e39`. One thread, the
  bundled networks, whole games of our own with the tables kept.
- What and why: forty rules had come in within days from many authors, and nobody had read
  them in one go. 38 suspicions were written down, 35 of them before any count, then counted
  in searches of 100,000 and 1,000,000 nodes.
- **Nothing that can lose a game.** Every node guarded over 32 million nodes (stack, keys,
  windows, the excluded move, no effort left over); the same tree after `ucinewgame`; both
  colours alike on 396,800 moves; 420 searches of odd boards with assertions and overflow
  checks; in 4,000 games at 10+0.1 a side that stood at +3.00 for three moves won 1,981 of 1,982.
- **Two small faults,** each behind a switch, off by default (bench 1276886):
  - `f_y6_draw_floor`: a side that can repeat is worth at least the draw, but asked above
    the draw its node still said less: 1.7% of such nodes, 418 in a million nodes of whole
    games, 733 after move 45. The node before told the hash table "at least" too much.
  - `f_y6_count_lifted`: a late quiet left out by its number ended the list also where a check,
    an attack or danger had put it so early: 9,600 in a million, 9,200 of them with a quiet
    of better history behind. Of 3,682 such nodes 12 answer otherwise with the mend, 9 rightly.
- Measured: both on against both off, 400,000 nodes a move, Hash 64, book v5, 280 games:
  -7.4 +/- 16.1, Ptnml [0, 25, 96, 19, 0]. It only says that neither is a bad one. Level
  endings to depth 22: x0.90 nodes, worst single one x3.0 (the floor alone). The zugzwang
  board of 0.3.3 is seen 24 times of 24 with warm tables. No cost in speed to be seen.
- **What it is worth to undo a rule where it acts.** The process was copied at 170,000 nodes
  off the principal variation: today's way, the node without the rule, and a search four
  plies deeper as the judge. Right answers more for a million nodes more, at depth 1 to 5,
  6 to 9, and from 10 on:

  | Rule | 1 to 5 | 6 to 9 | 10 on |
  |---|---|---|---|
  | first move a ply more | 5,100 [4,400, 6,000] | | |
  | second look a ply less where the first was close | 4,700 [2,800, 6,600] | 200 [-900, 1,500] | 0 [-500, 600] |
  | no hash move, a ply less | 3,200 [2,600, 3,900] | 900 [300, 1,500] | 200 [-700, 1,200] |
  | calm lead, a ply less | | 530 [280, 800] | 100 [-130, 340] |
  | lone hash move, second and third ply | | 300 [50, 570] | 80 [10, 150] |
  | hash move that is not alone, less | | 250 [60, 530] | 100 [0, 190] |
  | late quiet left out by its number (depth 1; 2; 3 to 5) | 6,800; 5,200; 400 | 0 | |
  | quiet left out by futility (depth 1; 2; 3 to 5) | 6,600; 2,900; 800 | -900 | |
  | quiet left out by the exchange | -100 to 200 | 500 [0, 1,300] | |

- **Learned:** at one depth the rules cost about the same whichever is asked, about 5,000, 500
  and 100. The tunes have levelled them, so moving single numbers should bring little. The
  list does not foretell games: the third ply of a lone hash move looks cheap here and cost
  3.4 when it was taken out, always the plain depth for second looks promises much here and
  lost 9.2. Looks lie inside each other.
- Counted and left alone: the principal variation's second look is two plies shallower than
  the first in 45% of cases (right in 65.6%, at the plain depth 68.2% for 1.6 times the
  nodes); `swing` and `trend` compare evaluations of different scale by men (66 of 4,353
  answers change on one scale, 24 to the better); plies taken off by several rules at one
  node (10 right, 11 wrong of 2,207).
- Without effect at today's numbers: `eff_over` off the principal variation, `path_one` and
  `path_two` (one centipawn), `prune_depth` (60), `hash_blame`, `eff_many`, `mark_spread`,
  `lmp_mark`, `eff_alone`.
- Verdict: open. The two switches go into a round of the factorial; no match of their own.
- Code: `rules/six-faults`. Test: `a_draw_at_hand_is_the_least` asks above the draw too.
- **The null move with half a pawn to spare and the first move at a high evaluation** had
  changed no answer in 1,078 cases. Both were made bolder in steps, against a judge four plies
  deeper that may not pass at the node:
  - Null move, two plies less: 3 answers worse, none better, of 22,453 (1,000,000 nodes a move),
    but nodes to depth 17 and 18 only -0.7 +/- 2.1% and +0.1 +/- 3.2%. Nothing to save: dead.
  - First move, the weight of the lead over beta times five: at 100,000 nodes a move 74 answers
    worse and 41 better of 17,703 below ten plies, 22 and 9 of 5,280 from ten on (about 70 wrong
    ones for a million nodes saved; the cheapest ply elsewhere costs 100); at 1,000,000 nodes 23
    and 16 of 9,015, 17 and 23 of 5,412. So `f_y6_lead_bold` acts from ten plies on:
    nodes to depth 17 -4.0 +/- 3.0%, cycles -3.6 +/- 2.2% (depth 18: -5.6 +/- 4.0%, -4.8 +/- 3.0%).
    Level endings worst x2.0; the lost zugzwang board 24 of 24 under the tuned constants and
    twelve other sets; 57 puzzles and 84 boards before a squeeze level with 0.3.2 and 0.3.3 at
    three sizes. On against off, 200,000 nodes a move, 160 games: +19.6 +/- 24.9, which only
    says that it is not a bad one.
    Forecast 0 (-5 to +3): `f_w4_cut_again` looked as good in the same kind of count and lost 8.9.

## Time management

| Idea | Result | Verdict |
|---|---|---|
| `f_tm_fall` (soft limit scaled by the score's fall) | +6.1 +/- 4.6 in the factorial screen; with `tm_hard` 55 +2.8 +/- 3.8 node clock 3+0.03; +2.9 +/- 11.4 real clock 10+0.1, 600 games; **SPRT node clock 10+0.1 H1, +6.60 +/- 5.11, 4,106 games** | removed for 0.3.1 and closed: another engine's formula, both wins on the node clock, and our own counts give it nothing |
| `tm_mtg` 65 (with `movestogo`, more of each period early) | +1.12 +/- 4.75, 4,960 games, real clock 40 moves in 10 s | rejected, not in `main` |
| `tm_drop` 50 (time extension after a falling score) | +8.69 +/- 37.58 in 200 games | not taken, closed: 200 games, and a falling score earns nothing in our counts |
| Per-move budget `t / 18` instead of `t / 22` (no `movestogo`) | +2.61 +/- 6.61 node clock 60+0.6, 2,000 games | not taken, closed: any divisor from 16 to 26 lies within 1 Elo ("The clock priced in Elo") |
| `Move Overhead` 10 against 60 at 1+0.01 | 71 of 500 games lost on time at 10, none at 60 | adopted: default 30 |
| `Move Overhead` kept back for every move up to the control, before for the next one only (`fix/overhead` `43a3da0`) | 40 moves in 12 s, 100 ms lost on every move, `Move Overhead` 130: 15 of 15 periods ran out of time before, none of 15 after; clocks without moves to go as before | fixed in `next/0.3.1`, no match: no strength expected |
| **A tighter clock with moves to go** (40 moves in 15 minutes): shared among two moves more, one move at most three times its share and half the clock (`fix/v2b-clock`, `rc/0.3.0`) | under a second left before move 40 in 0 of 100 periods against 6 of 104; strength -3.2 +/- 5.9, node clock, 40 moves in the nodes of 10 s (3,000 games) | adopted for 0.3.0 |
| Without moves to go: `t / 25` and the whole increment, hard stop five times the base and 70% of the clock, `tm_soft` 98 (`2007404`) | **+11.4 +/- 4.8**, node clock 10+0.1 (4,000 games, H1), on the search of `61261ce` | not taken, closed: with today's soft share the same plan is level (next row), so the +11.4 was more time a move, seen on the node clock only; under the stopping rule of 0.3.1 it would overspend by 3.5% ("How much time at which point of a game"). The match at 60+0.6 (`time/increment`) left no result in this file. `f_k_inc` asks the rest on the real clock |
| The same at `tm_soft` 85 (`time/increment-85`), on the search of 0.3.0 before its tuned constants | +0.7 +/- 4.2, node clock 10+0.1 (4,000 games) | level, as it should be: at 85 it plans 0.98 to 1.03 times the old rule's time down to half the clock; at 98 it was 1.13 to 1.19. `test/tm-form98` and `test/tm-main94` were to ask whether more time a move is what won; they need no match any more |
| `f_stop_rule` (more time after changes of the best move and with many legal moves) | offline worth 4.3 +/- 2.1 (one standard error) percent more time; -16.1 +/- 19.2 in 218 games, node clock 10+0.1 | not taken; branch `exp/stop-rule` |
| **The best move's share of the nodes and how far the score travels** decide when to stop (`time/share-and-range`) | **+5.4 +/- 4.8**, node clock 10+0.1 (3,962 games, H1); **+7.3 +/- 4.9** at 40 moves in 12 s (3,754 games, H1); offline worth 30% [22, 37] more time | adopted for 0.3.1 |
| The share alone, used more steeply (`exp/steep-share`) | +3.3 +/- 4.8, node clock 10+0.1 (4,000 games); offline 11.5% [7.5, 16.2] more time | superseded by the rule above |
| `Move Overhead` taken off for every move left up to the control, not once (`fix/overhead`) | 40 moves in 12 s with 100 ms lost on every move: 15 of 15 periods lost on time before, 0 of 15 after | adopted for 0.3.1 |
| Moves to go: shared among five more moves (two), one move up to five shares (three) but no more than 30% of the clock (half) (`time/period`) | **-2.2 +/- 5.0**, node clock 40 moves in 12 s, repeating (3,648 games, H0); offline +4% to +7% more time | rejected |
| How much time at which point of a game, clocks with an increment | the plan is within 1% of the best divisor, soft factor and hard limit; the best single change (30% less for the first 8 moves) +2.2% [+0.2, +4.2] more time, held out | nothing to gain (offline) |
| Twelve switches for the clock (`f_k_*`): how much at which stage, what ends a search early or lets it run on | offline within a few percent of today's plan each; no games yet | open: a factorial of their own on the real clock |
| What a second is worth at each stage, and four more switches (`f_k_early`, `f_k_fewer`, `f_k_lead`, `f_k_steep`) | by our own games a second at moves 31 to 40 buys four to five times what it buys at moves 1 to 5; the best curve +5 to +12 Elo on paper at 10+0.1; no games yet | open: in one factorial with the first set |
| How 0.3.1 spreads a period of 40 moves, and which switches starve its last moves (`rules/clock-period`) | 40 moves in 15 minutes: moves 1 to 20 get an even share, 21 to 39 0.7 to 0.8 of one, 9.8% is left at the control; `f_k_more` and `f_k_worth` starved the last five moves of up to 22% of the periods at 40 in 12 s, mended; `f_k_ending` shows no gain on paper; no games | open: the factorial on the real clock |
| Telling early whether more thinking will change the root move | 32 hidden units of the network at the root add nothing to what the search knows; a learned rule closes 1.7% of the gap to perfect knowledge (dead under 10%) | rejected (offline) |
| The clock planned over the moves to come (`f_k_plan`, `time/plan`) | **+8.3 +/- 6.3** at 60+0.6 (2,000 games, Ptnml [0, 147, 658, 195, 0]), +6.0 +/- 5.0 at 20+0.2 (3,360 games), +9.6 +/- 11.0 at 40 moves in 20 s (800 games), all on the real clock without time losses; -0.5 +/- 3.0 beside fifteen other clock rules at 10+0.1; with rules and reserve -12.5 +/- 15.5 at 20+0 (500 games) | adopted for 0.3.2 |
| Time constants in the SPSA tune | `tm_soft` 70 -> 79 | adopted (see Search) |

### When to stop thinking: the share of the nodes and how far the score travels (2026-12-23)

- Date: 2026-12-23. Damián's agent; two authors who had seen no engine source
  and none of our old time rules' records, each with one question.
- Why: the old factor for a falling score had another engine's formula and
  numbers and was deleted; so were the numbers of the line in the best move's
  share of the nodes and of the factor for how long that move has stood, as
  it turned out ((1.5 - share) * 1.35 of our first commit stands in Reckless
  0.6 and 0.7, the slope and the cap of the other in Berserk).
- Measured: 11,010 positions of our own games, one search of 1,600,000 nodes
  each with every iteration logged, every move held on the way judged by a
  search of 800,000 nodes with empty tables. Rules compared at equal average
  nodes, 13 budgets from 40,000 to 320,000, stopped as the engine stops (a
  search cut inside an iteration has not seen its end); the simulation gave
  the engine's move and node count in several hundred replays. One half to
  fit, one held out; then 6,086 positions of new games, read once after the
  last rule was fixed. Gains as percent more time for the old rule, 95%.
- Results against the old rule:
  - The old rule against none: +71% [54, 96].
  - A steeper line, (1.15 - share): +11.5% [7.5, 16.2] held out. In games
    (`exp/steep-share`) +3.3 +/- 4.8, node clock 10+0.1, 4,000 games.
  - (1.05 - share) and no factor for how long the move has stood: +15.6%
    [10.4, 21.4] on the new positions. Once the share is used in full, how
    long the move has stood says nothing more.
  - The old factors times the root of the range the expected score covered
    over the last six iterations, half as much again when the score had left
    its window: +19.4% [12.3, 26.3].
  - **Both together, (1.10 - share) * 0.74 * root of the range** (thousandths
    of expected score, a logistic curve of 85 centipawns, at least 3):
    **+30.0% [22.3, 37.4]**, with moves to go +13.5% [7.1, 19.3], since the
    hard limit is tighter there. The window adds nothing beside the range.
  - Legal moves, falling against rising scores, nodes since the last change:
    nothing clear.
- The average time: 0.74 keeps it over the first 40 moves (+1.6%); over whole
  games 6.6% less is used, dead endings are no longer thought about. At 40
  moves in 12 seconds 2.1 s are left before move 40 instead of 0.8.
- Others: that time falls with the best move's share is common (Ethereal,
  Berserk, Reckless and more), and so is more time for an unsettled score, as
  a count of calm iterations, the size of the last change or fail lows; the
  range and its root were found in no engine read.
- Games, node clock 10+0.1, Hash 32, v4, with 0.70 in place of 0.74: **+5.4
  +/- 4.8** against `b28f9a2` (3,962 games, Ptnml [4, 345, 1221, 407, 4],
  decided for H1 at 3,592; about +4.8 without the lean), no time losses. At
  **40 moves in 12 seconds**, repeating, with 0.74: **+7.3 +/- 4.9** (3,754
  games, Ptnml [3, 309, 1175, 386, 4], decided for H1 at 3,408; about +6.3
  without the lean), no time losses. Both gave the rule 3.5% too many nodes, so
  it was played again on the **real clock 10+0.1**: **+12.1 +/- 7.6** (861
  pairs, `-5 5`, stopped early at H1; about +10.6 without the lean).
- Verdict: adopted for 0.3.1, whose match at 60+0.6 includes it. A gain of
  30% in time offline was worth about 5 Elo, not the 20 that so much more
  time would bring: positions one by one are not a game.
- Code: `time/share-and-range`.

### Twelve switches for the clock, for a factorial on the real clock (2026-12-24)

- Date: 2026-12-24. Alexander's agent (ClockRules).
- What and why: the rule in the record above was worth +12.1 +/- 7.6 on the
  real clock and little on the node clock, so the clock may hold more, and only
  the real clock can say so. Twelve on/off rules, all off by default, each
  one line in `src/params.rs`: `f_k_more`, `f_k_worth`, `f_k_inc`, `f_k_rest`,
  `f_k_period` (how much), `f_k_nearest`, `f_k_cut`, `f_k_late`, `f_k_trouble`
  (when to stop), `f_k_rival`, `f_k_alone`, `f_k_foreseen` (what tells).
  `f_k_alone` was taken out the same day, before any match: Damián's side found
  it too close to another engine. Eleven are left.
- Where the time goes today: 1,729 real-clock games at 10+0.1 (`clock-real`).
  Against the old rule, today's gives the first five moves 20% more time, moves
  6 to 20 about 9% more, those after the 40th 25 to 40% less, and ends with
  2.0 s unused on the median (the old one 1.65).
- Counted offline before the first game, on the 11,472 logged searches of
  `f_stop_rule` and `time/share-and-range`; percent more time for today's rule
  at equal average nodes, 95% by resampling. The forms in the code are near
  these, not the same; the best of many forms leans high:

  | Rule | Time |
  |---|---|
  | hard stop at 6 shares, 8 shares, 3 shares | +3.3 [1.3, 5.3], +4.3 [2.0, 6.6], -6.9 [-9.1, -5.1] |
  | half the time where the expected score is outside 0.08 to 0.92 | +3.8 [2.3, 5.1] |
  | 15% less after the reply our line expected | +2.0 [0.4, 3.6] |
  | more, the more nodes one rival took | +1.5 [0.2, 3.2] |
  | by the men on the board | -0.8 to +1.1, all within the error |
  | nearest end of an iteration, its growth guessed, at 1.0 of the time | +3.2 [1.2, 4.9], with 18% less time used |
  | **more after a fall below the window: 1.3, 1.6, 2 times** | **-1.3 [-3.0, 0.7], -3.5 [-5.6, -0.9], -5.0 [-7.5, -1.1]** |
  | **more when the score fell since our last move** | **-2.2 [-3.7, -0.5]**; when it rose the same |

  So a falling score has no rule of its own here, except that the hard stop
  waits while no root move has reached the window (`f_k_trouble`).
- No loss on time in 357 real-clock games of `rules/clock-gui` against itself
  (`lab/clock.py`, 100 moves a side, `Move Overhead` 30, on a machine with twice
  as many jobs as cores), every switch alone, all twelve and 100 random sets:

  | GUI takes | Clock | All off: lost, lowest | Switches: lost, lowest |
  |---|---|---|---|
  | 0 ms | 10+0.1 | 0 of 6, 0.11 s | 0 of 113, 0.07 s |
  | 50 ms | 10+0.1 | 0 of 6, 0.93 s | 0 of 113, 0.83 s |
  | 200 ms | 10+0.4 | 0 of 6, 1.36 s | 0 of 113, 0.81 s |

  200 ms at 10+0.1 cannot be survived: over 100 moves the GUI alone takes the
  20 s that the clock gives. With moves to go (40/12 with 0 and 50 ms, 40/30
  with 200): 18 games, none lost, lowest 0.06 s. `rules/clock` itself, through
  the runner on the real clock at 10+0.1: 90 games, none lost.
- Cost: with all twelve off the program executes the same instructions in
  `bench` (8.33 billion, 0.01% apart), 1389273 nodes. Overflow checks and
  assertions on: 228 games on a clock counted in nodes, no fault.
- Verdict: open. The factorial (`gha_spsa.py dispatch --flip 0.75 --switches
  "--real-clock --out-of-play f_qs_recapture,f_k_period"`), 10+0.1, one thread,
  two games on two cores, 12,000 games, gives +/- 3.4 Elo a switch for about 47
  runner hours. `f_k_period` acts only with moves to go and needs 40 moves in 12
  seconds.
- Code: `rules/clock`; `rules/clock-gui` is the same on `time/slow-gui`.

### Where the luck of a search enters, and cures inside one search (2026-12-24)

- Agent: LuckHunter, Alex's side; the author read no other engine for it. Page: `luck.md` (private).
- Why: two runs of the same search choose another move in 24% of the positions, and two half searches with a vote lost 72 Elo. Can ONE search
  lose part of it for nothing?
- **It enters nowhere, it is made on the way.** Two runs that differ in one thing alone reach 50 to 125% of the luck of two strangers: the hash
  table 83%, the move histories 72%, the corrections 52%, other lots at depth 1 to 3 92%, at the root and the first ply 94%, 1 cp of
  noise on the evaluation 86%. One node with one ply more brings 52% at the start of a search and 13% after a quarter of it. 110 to 151 positions, each
  number about +/- 30.
- The last iteration brings 45% of a run's final deviation, the last three 81%. 71% of the luck lies between runs that choose the same move.
  A tenth of the positions holds 54%; there it does not shrink from 25,000 to 400,000 nodes.
- What it costs: six whole searches with a vote play +0.15 [+0.10, +0.20] points of winning chance a move better than one, two
  +0.065 [+0.043, +0.087], judged by two older builds with 2,000,000 nodes.
- **Cures inside one search, all without effect or worse:** the leader of the last 3, 5 or 8 iterations -0.02, -0.01 and -0.05 points a move
  (+/- 0.05); a new leader that must hold one more iteration -0.05 [-0.10, 0.00]; the old leader back when the score has fallen: 0.00 +/- 0.04
  on fresh positions, and over 302,000 stored searches the new move is better by 0.70 +/- 0.10 (PromiseLab); lots that move on with every
  iteration: luck +5% [-8, +18]. The mean of the last four scores has 22% less error and changes no move.
- A bar above the old leader's score (`f_u_lead`) read +1.2 points for the old move in the cases that suggested it and +0.4 [-0.9, +1.9] in
  81 fresh ones, under the line drawn before (0.5).
- Four threads: the main thread's score has the luck of twice the nodes (4.5 against 6.6 alone), all through the common table: two threads of one search
  choose another move in 11%, two searches in 21%. Lots of its own for every thread (`f_u_own`) show no gain in moves (-0.8 [-2.6, +0.9] points of agreement
  with older builds).
- Not played: nothing here promised 5 Elo.
- Verdict: rejected (offline).
- Code: `exp/luck`, the lab (`MoruMori-1 luck cross|bands|root|team`) and three switches, all off; bench 1389273.

### What a second is worth at each stage of a game, and four more clock switches (2026-12-25)

- Date: 2026-12-25. Alexander's agent (ClockMind).
- What and why: at move 35 of 60+0.6 we hold 16 to 19 s, the five strongest
  10. A fault, or is a second worth more later? "How much time at which point
  of a game" and "The clock priced in Elo" answered from single positions; this
  asks our games too.
- Forecast, before the first number: a second at moves 31 to 45 is worth 0.6 to
  1.0 of one at moves 12 to 30, the best curve +1.5 Elo (-1 to +5). Both wrong.
- **Where the time goes** (`next031`, 60+0.6): the candidate of 24 December ends
  its drawn games with 15.0 s left and its lost ones with 11.4 (medians), 0.3.0
  with 12.1 and 3.9, the five with 4.1 and 3.4. The new stopping rule asks for
  1.1 shares of the clock at moves 11 to 20 and 0.7 at moves 41 to 50.
- **What a doubling of the nodes is worth**, e-4 points a move, 95%:

  | Men | 619 games, 2M against 1M nodes (0.2.8, v4) | 11,240 logged searches, 80,000 to 320,000 |
  |---|---|---|
  | 31-32 | 16.5 +/- 7.1 | 13.4 +/- 4.7 |
  | 27-30 | 18.6 +/- 6.9 | 15.6 +/- 4.1 |
  | 23-26 | 26.5 +/- 8.3 | 22.5 +/- 5.7 |
  | 19-22 | 16.5 +/- 8.9 | 13.3 +/- 5.5 |
  | 15-18 | 23.2 +/- 7.5 | 8.9 +/- 3.7 |
  | 11-14 | 13.3 +/- 6.0 | 6.3 +/- 4.8 |
  | 10 or fewer | -2.1 +/- 4.3 | 3.2 +/- 3.6 |

  In the games: where the mean of both sides' own scores, as expected score,
  moves towards the side with more nodes. Both together, with a gain that falls
  as nodes^-0.33, price half the time at 100 Elo at 10+0.1 (measured 115 +/- 11)
  and 62 at 60+0.6 (65 +/- 11).
- **One second more is worth**, by these prices, at 60+0.6: 0.35 Elo at moves 1
  to 5, 0.70 at 11 to 15, 1.31 at 21 to 25, 1.78 at 31 to 40, 1.69 at 41 to 50,
  0.82 at 61 to 80. So holding time at move 35 is right; too much goes into the
  first ten moves, and too little of the rest is spent after move 20.
- **Seen in matches:** in three matches of the new stopping rule against the old
  (9,452 games) all its gain falls between 32 and 23 men, where it thinks 0 to
  17% longer (+0.0114, +0.0164, +0.0127 points); between 22 and 11 men, with 6 to
  30% less time, -0.0012, -0.0023 and -0.0033.
- **The best curve** (seven factors by men, one for the first eight moves, one
  for the increment), on paper: +11.8 Elo at 10+0.1, +9.2 at 60+0.6, +3.5 at 40
  moves in 2 minutes, +1.8 at 40 in 15. If a mistake shows only six moves after
  it was made: +5.6, +5.6, +1.8, +0.9. At 60+0.6 it spends 1.7 s in place of 3.0
  on moves 1 to 5 and 1.4 in place of 0.9 on moves 31 to 35.
- The weak point: a bad plan at move 8 may show at move 20, and then both sources
  pay the later move. The five strongest spend more on the opening, not less.
- **Four switches,** off by default, bench 1389273:

  | Switch | Count | Forecast, real clock 10+0.1 |
  |---|---|---|
  | `f_k_early`: 30% less time with 31 or 32 men, 15% less with 27 to 30 | +5.6 Elo on paper, +2.4 if mistakes show late | +2.5 (-2 to +7) |
  | `f_k_fewer`: 20% more with 19 to 22 men, 40% more with 18 or fewer; not with moves to go | +3.5, +3.3 | +2.5 (-1 to +7) |
  | `f_k_lead`: 25% less once the best move has led since the first tenth of the nodes, 10% more before (not with moves to go) | +3.7% time [1.8, 5.9] | +1.5 (-1 to +5) |
  | `f_k_steep`: the best move's share of the nodes to the power 1.4 | +2.5% time [0.3, 5.1] | +1 (-2 to +4) |

  All four +5 (-2 to +12). The first two keep +6 to +12 together with prices from
  the games alone, from either half of the logs, and with every move worth the
  same; +3 if the opening were worth double and the ending half. With moves to go
  only the other three act: `f_k_early` +1.5 Elo at 40 moves in 2 minutes and
  +0.8 at 40 in 15 on paper, the two stopping rules a few percent more time.
- The same prices for the first set: `f_k_rest` +3.5, `f_k_inc` +0.4, `f_k_more`
  -2.7, `f_k_worth` -8. A win of `f_k_worth` would refute them.
- Counted and left: half the time in decided games (+3.8% by positions, -3.5 Elo
  over a game: the clock saved there is not spent again); 30% less at dead level
  with few men (+1.4%, -1.2 Elo); fewer legal moves (+0.3 to +0.7%); more after a
  change of the best move (-1.0 to -2.6%). What the last search left in the
  tables: after 200,000 nodes the next search needs 0.59 of the nodes to the same
  depth if the reply was expected, 0.81 if not (1,570 positions); taking it off
  the next target gains nothing (-1.3%).
- **No loss on time at the controls asked for,** real clock, one game a core on a
  busy machine, a GUI that takes 5 to 15 ms a move and `Move Overhead` 10:

  | Clock | Games | Lost | Lowest clock |
  |---|---|---|---|
  | 10+0.1, every new switch alone, the four, all fifteen, 60 random sets | 95 | 0 | 0.045 s |
  | 60+0.6, the same and 8 random sets | 15 | 0 | 0.38 s |
  | 40 moves in 2 minutes, the four, all fifteen, final form | 4 | 0 | 1.3 s |
  | the same, each alone too, two earlier forms | 14 | 0 | 0.09 s |
  | 40 moves in 15 minutes, `f_k_early`, the four, all, second form | 4 | 0 | 1.5 s |

  This check changed the rules twice. `f_k_fewer` first acted with moves to go
  too, and with all four on a game at 40 in 2 minutes had 0.1 s left for the last
  move of a period: a factor by men takes from every move of it alike.
  `f_k_more` and `f_k_worth` have the same form. And at 40 moves in **12 seconds**
  the overhead of 10 ms does not cover this GUI: all switches off get down to 2
  ms without a loss in 36 games, `f_k_steep` lost 3 of 16; since it and
  `f_k_lead` only shorten a search there, 1 of 24, by 2 ms, and the four together
  0 of 24. Before that change 3 of 24 random sets lost, one of them without a new
  switch in it, and all fifteen 2 of 2. With `Move Overhead` 30, the default, 0 of 16, lowest 30 ms.
- Others: that a move which stands needs less time is common; not compared yet
  with other engines, the author read none. To be done before a merge.
- Verdict: open. In one factorial with the first set on the real clock.
- Code: `rules/clock-two`; `rules/clock-two-gui` is the same on `rules/clock-gui`.

### How 0.3.1 spreads a period of 40 moves, and which switches starve its last moves (`rules/clock-period`, 2026-12-25)

- Date: 2026-12-25. Damián's agent (PeriodClock). No match was played: nothing here is
  a claim of Elo.
- **What was asked:** the rating lists play 40 moves in 15 minutes. How does our clock
  rule share such a period out, and which of the fifteen switches on trial (`f_k_*`)
  leave nothing for the moves before the control?
- **How it was counted:** the engine's own time management, fed with 11,704 logged
  searches along 2,000 sides of our own games, with a correction because long searches
  settle sooner; beside it real games in one process on a counted clock. The app takes 5
  to 15 ms a move, `Move Overhead` 30 unless said otherwise. Our games last 53 moves
  (median); 78% pass move 40, and of the 40 moves after it 19.7 are played on average.
- **How 0.3.1 spreads it,** as shares of an even split (22.5 s at 40 moves in 15 minutes),
  and what is left of the period at the control:

  | Control | 1-5 | 6-10 | 11-20 | 21-30 | 31-35 | 36-39 | 40 | Left: median, worst 5%, least |
  |---|---|---|---|---|---|---|---|---|
  | 40 in 15 minutes, first period | 0.99 | 1.04 | 0.99 | 0.79 | 0.72 | 0.78 | 0.90 | 9.8%, 3.2%, 1.0% |
  | the same, second period | 0.78 | 0.83 | 0.86 | 0.93 | 0.99 | 1.14 | 1.33 | 13.3%, 4.4%, 0.8% |
  | 40 in 2 minutes, first | 1.05 | 1.10 | 1.03 | 0.80 | 0.71 | 0.73 | 0.80 | 7.7%, 2.1%, 0.5% |
  | 40 in 12 s, first | 1.14 | 1.16 | 1.06 | 0.81 | 0.65 | 0.60 | 0.59 | 4.6%, 1.3%, 0.6% |

  The lowest clock at 40 in 15 minutes was 6.9 s. What is left at a control is carried
  over. Lost is what is left when the game ends: 0.88 of a period (median) in games that
  pass move 40, since the second period is shared out as if all its 40 moves came.
- **Switches that starve the last moves.** A period is starved if its last five moves get
  less than a tenth of an even share. Before the mends:

  | On | 40 in 15 minutes | 40 in 12 s, `Move Overhead` 10 | Lowest clock there |
  |---|---|---|---|
  | none (the rule of 0.3.1) | 0 | 0.1% | 27 ms |
  | `f_k_more` | 0 | 2.0% | 11 ms |
  | `f_k_worth` | 0.5% | 7.9% | 5 ms |
  | both | 1.9% | **22.4%** | 1 ms |
  | all fifteen | 1.7% | 7.2% | 11 ms |

  "What a second is worth at each stage of a game" had named the reason: a factor on
  every move of a period is taken from its last ones. `f_k_worth` also left 32% of the
  second period unused. `f_k_early`, `f_k_lead`, `f_k_steep` and `f_k_cut` only shorten
  searches there, so more is left at the control: named, not mended. `f_k_rest`,
  `f_k_inc`, `f_k_late` and `f_k_fewer` do nothing with moves to go.
- **Two mends** (`829715f`): `f_k_more` acts only without moves to go, and `f_k_worth` weighs
  a move by its men against the moves that are left up to the control. Now `f_k_more`
  changes nothing there; `f_k_worth` starves 0.1% of the periods at 40 in 15 minutes and
  0.6% at 40 in 12 s, and leaves 13.0% of the second period. In real games at 40 in 12 s
  with both on, 14 before and 14 after, the last five moves got 0.21 of a share before and
  0.55 after (medians).
- Lost on time at 40 in 12 s with `Move Overhead` 10, counted without the correction for
  long searches, the harder case: with both on 3 of 5,000 sides before the mends, none
  after (lowest 8 ms), none with all off (15 ms). None at 40 in 15 minutes, 40 in 2
  minutes, 120+1 or 60+0.6.
- **A new switch, `f_k_ending`** (`649c7f4`, off by default): each move before the control
  counts by the chance that the game gets there. Moves 41 to 50 then get 22 s in place of
  15, and 0.76 of a period is left at the end in place of 0.88. **No gain is shown.**
  On paper, in percent more time: 0.0 +/- 3.4 at 40 in 15 minutes, +2.6 +/- 3.3 at 40 in
  2 minutes, +3.5 +/- 2.4 and +1.2 +/- 1.9 at 40 in 12 s (`Move Overhead` 30 and 10);
  without the correction for long searches -2.1 +/- 2.1 at 40 in 15 minutes.
- All fifteen together stay a bad set on paper: -37% +/- 7 at 40 in 15 minutes after the
  mends, -29% +/- 7 before.
- Seen on the way: at 3+0 with `Move Overhead` 10 the rule of 0.3.1 lost 20 of 2,000 sides
  on time, and more with switches on (`f_k_more` 48, `f_k_rest` 116, all fifteen 230). With
  30, the default, games of that length were not counted. It is no control of the CCRL
  lists, and there is no rule for it here.
- Doubts: a flatter period was worth 4 to 7% on paper and lost 2.2 +/- 5.0 Elo ("How a
  period of 40 moves is shared out"), so a few percent say nothing. The logged searches
  come from other positions with as many men, and the correction for long searches rests on
  few long games.
- What decides: the factorial on the real clock. Without moves to go the mends change
  nothing. `f_k_ending` and `f_k_period` act only with moves to go; a run at such a control
  has to come from this branch, not from `rules/clock-two-gui`.
- Verdict: open until that factorial.
- Code: `rules/clock-period`, on `rules/clock-two-gui`; bench 1389273 with the switches off.

### Telling early whether more thinking will change the root move (2026-12-24)

- Date: 2026-12-24. Alexander's agent (ClockRules).
- What and why: in 62% of our logged positions the move held after 15,000 nodes
  is still the last one. A clock that knew this would lose almost nothing. Can
  the network see it? "Second output for the network's own uncertainty" and
  "Uncertainty head on search-tree nodes" asked how wrong an evaluation is;
  this asks whether the best move at the root will change, and what that costs.
- Measured: 11,197 positions of the logs behind `f_stop_rule` and
  `time/share-and-range` (1.6M nodes, held moves judged by 800,000 nodes each),
  five folds split by game, 95% by resampling positions. Features: (a) node
  share, range of the score, nodes; (b) 30 facts the search knows (second move,
  swings, changes of the lead, correction, legal moves, men, phase, ...); (c)
  these and the 32 outputs of the network's second layer at the root; (c+) also
  how those differ after the best and the second move. Small networks, four
  seeds each.
- Telling: the move at 100,000 nodes differs from the one at 800,000 in 21.1%,
  at 0.435% of expected score a move. Area under the curve (0.5 is chance):

  | Known after | Today's rule | (b) | (c) | (c), hidden units shuffled | Hidden units alone |
  |---|---|---|---|---|---|
  | 10,000 nodes | 0.678 | 0.727 | 0.721 | 0.719 | 0.582 |
  | 100,000 nodes | 0.742 | 0.789 | 0.784 | 0.782 | 0.582 |

- As a stopping rule, trained on the loss itself at equal average nodes, no stop
  before 15,000 nodes; loss in percent of expected score a move:

  | Rule | Loss at 100,000 | Gap closed | Loss at 200,000 | Gap closed |
  |---|---|---|---|---|
  | today | 0.357 | 0 | 0.203 | 0 |
  | the rule before it | 0.397 | -12% | 0.250 | -24% |
  | (a) learned | 0.341 | +4.4% | 0.195 | +4.3% |
  | (b) learned | 0.346 | +3.2% | 0.198 | +2.8% |
  | **(c) learned** | **0.351** | **+1.7%** | **0.205** | **-0.8%** |
  | (c+) learned | 0.354 | +0.6% | 0.205 | -1.1% |
  | knows the last move | 0.014 | 100% | 0.007 | 100% |

  None of the learned rules is outside its error. (c) against today at 100,000:
  +0.006 [-0.016, +0.029], so even the upper end closes under a tenth.
- The method can find a signal: from a blank start (a) comes back to today's
  rule (0.344), and a planted hint about the last move, buried in as much noise,
  closes 20%. Half the data gives the same (b and c: +2.5% and +4.0%).
- In Elo, by the step from the rule before to today's (0.041 here, about 10 in
  games): (c) +1.4, between -4 and +7 [inference].
- Verdict: rejected (offline; the line drawn before was a tenth of the gap).
  Which move will be overturned is mostly not visible beforehand, neither to the
  search nor in what the evaluation network holds.
- Not tested: a network trained for this question from its first layer on, and
  searches above 1.6M nodes.
- Data: nimue `~/rootmove`, `~/c1data`.

### How much time at which point of a game (2026-12-23)

- Date: 2026-12-23. Damián's agent, on the stopping rule of
  `time/share-and-range`.
- Why: at moves 31 to 40 we have about 18 of 60 seconds left at 60+0.6, the
  strongest engines about 10, and 12 are never used.
- Measured: what a doubling of time is worth, in expected score a move, on
  17,096 logged positions: 17 of 10,000 at 23 to 30 pieces, 12 to 14 at 15 to
  22, 8 at 11 to 14, 4 at 7 to 10, 1 below; 11 with all pieces on; most at
  scores up to 0.15 or 0.85, 8 at dead level, under 1 in decided games. Whole
  games simulated along the lengths and scores of 232 of ours, half of the
  openings held out, the use of the budget set to what the engine really uses
  (67 to 74% of what single positions suggest).
- Result: a divisor of 20 to 28 (now 22), a soft factor of 0.73 to 0.82 and a
  hard limit of 4 to 8 budgets all lie within 1% of today's plan. Held out:
  30% less for the first eight moves +2.2% [+0.2, +4.2] more time, with a
  hard limit of 5 budgets +3.1% [+1.0, +5.3]. All four changes together +4.7%
  [+1.7, +7.9], but 1.6% of the games end with less than five increments. At
  5 Elo for 30% this is under one Elo. The unused seconds come in when little
  is left to decide.
- The plan that won +11.4 +/- 4.8 on an older search (`t / 25`, the whole
  increment, soft factor 0.98) would now overspend: -3.5% [-6.5, -0.7], and
  8.5% of the games end nearly dry.
- Verdict: rejected (offline): nothing to gain, the plan stays. `test/tm-form98`
  and `test/tm-main94` need no match.
- Not covered: searches above 1,600,000 nodes.

### How a period of 40 moves is shared out (2026-12-23)

- Date: 2026-12-23. Damián's agent, on `time/share-and-range`.
- Why: the rating lists play 40 moves in 15 minutes, repeating; the hard limit
  of three shares cuts 9% of the searches there.
- Measured: two periods of 40 moves with the time carried over, played through
  on logged searches along the lengths and scores of real games, 40,000 to
  400,000 nodes a move. Limits of five shares and five extra moves were worth
  +6.8% [1.7, 12.3] more time on positions read once; a cap of 30% of the
  clock on one move, added for safety, costs about 2% of it. With the engine
  less than 2% of the period was left before its last move in 3.8% [1, 13] of
  53 periods, in 12.9% [9, 19] of 171 with today's limits.
- Games, node clock 40 moves in 12 seconds, Hash 32, v4: -2.2 +/- 5.0, 3,648
  games, Ptnml [5, 349, 1140, 324, 6], stopped early at H0.
- Verdict: rejected. Nobody lost on time under today's limits either.
- Code: `time/period`.

### `f_stop_rule`: when to stop, measured move by move

- Date: 2026-12-23 (Damián's agent).
- What and why: the factors on the soft limit were made by hand. When does
  another iteration change the move, what is that worth, and what tells?
- Measured: 11,478 positions of our own games, one or two a game, up to
  400 centipawns from level (`scripts/stop_rule.py`). Each after one move
  pair played by the engine, so with the hash table and last score of a
  game; then one search of 1,600,000 nodes with every iteration logged, 16
  times a budget of 100,000. At 1,300 nodes a millisecond that is about four
  average moves at 10+0.1 and less than one at 60+0.6, so nothing here was
  seen at long clocks. Every move held after 15,000 nodes was judged by its
  own search of 800,000 nodes with empty tables, in expected score
  (a logistic curve of 85 centipawns, from our own games). A rule's loss is
  the expected score a move costs against the long search's move, at equal
  average nodes within three bands of the score.
- Result, percent of expected score a move, mean of ten budgets from 40,000
  to 320,000 nodes (+/- is one standard error in this entry):
  - 62% of the positions hold one move from 15,000 nodes to the end.
  - Loss at 100,000 nodes: no rule (stop at the first iteration past a fixed
    budget) 0.445, today's rule 0.325, the new one 0.312, a rule that knows
    the last move 0.013. At 254,000: 0.239, 0.157, 0.140, 0.002.
  - Today's rule against none: +0.101 +/- 0.007, as much as 70% more time.
    Its two parts, the share of nodes and the stability, are the best signals
    alone. The fall of the score tells little by itself.
  - Twenty signals tried on top of it. The most any adds is +0.007 +/- 0.002
    (nodes on the second move) and +0.006 +/- 0.003 (legal moves; the best
    move's share, weighted more). Correction size, distance from the
    evaluation, an expected reply, check and recapture add nothing.
  - The new rule: today's factor times (1 + changes / 2) times
    sqrt(legal moves / 38), where changes counts the changes of the best move
    and fades by 0.7 an iteration. On the 6,500 positions it was chosen on
    +0.018 +/- 0.004; on 4,952 fresh ones **+0.0077 +/- 0.0041**, worth 4.3%
    +/- 2.1% more time, or about 7 +/- 3.5 Elo by our own match at half
    the node rate (10+0.1, v4) [inference]. With the tighter hard stop of
    `movestogo` nothing is left: +0.001 +/- 0.003.
  - Bias: the judge shares its evaluation with the player. 0.2.9, with
    another network and search, judged 3,965 of the positions again: all
    losses are about a quarter smaller, today's rule against none is the same
    (+0.093), the new rule keeps two thirds of its gain (+0.0095 +/- 0.0050
    against +0.0144).
  - Average use of the same budget: 1.01 to 1.03 of today's from 100,000
    nodes in the simulation, but 2 to 3% less of the clock in the games
    below: it saves late in the game, where nothing is left to buy with it.
  - Games, the switch on against off in one build, node clock 10+0.1,
    `NodeTime` 1300, Hash 32, v4: **-16.1 +/- 19.2** (95%), 218 games,
    49 / 58 / 111, Ptnml [0, 24, 70, 14, 0], no time losses. (155 of them
    with 40 in place of 38.) Far too few to see a gain of this size, but
    they do not support one.
- Learned: a simulation that let a stopped search see the move of a later
  iteration made the bolder rules look two to eight times as good. And the
  grid was twice as kind to its winner as fresh positions were.
- Verdict: not taken into `main`, no match asked for: a gain of 4% more time
  would need 6,000 games or more to be seen, and the first games do not
  support it. The largest part of the loss is not told by anything the
  search knows. How much time is planned matters more than this rule.
- Code: `exp/stop-rule`, `f_stop_rule`, `tm_changes`; `tm_log` prints the
  iterations.

### The clock priced in Elo (2026-12-24)

- Date: 2026-12-24. Alex's agent.
- What and why: rules for the clock were compared in "percent more time".
  Priced by the moves they lose (695 x own moves a game x expected score lost
  a move) they read in Elo. How much is left, within a move and over a game?
- Measured: 11,472 logged positions of our own games (1.6M nodes each, every
  held move judged by 800,000 nodes), 10,362 games; four budgets of 60,000 to
  330,000 nodes, equal mean nodes, 95% by whole games. Over a game: the plan
  played through on 8,000 sides of real games at 10+0.1; the model leaves
  2.06 s at move 35, the games left 2.21.
- Result:
  - Today's rule against a fixed node count: +68.7 +/- 8.0. One doubling: 40
    to 76, less with more nodes.
  - Within a move, twelve facts known at the time, fitted on one half of the
    games and read on the other: **+5.4 +/- 3.6**. Alone: hard stop at 8
    budgets +3.1 +/- 2.4, 6 budgets +2.6 +/- 2.2, half the time where the game
    is decided +2.3 +/- 2.3, 30% less in the first ten moves +1.0 +/- 1.9; the
    second move's nodes, a fresh best move, fails low, the expected reply, few
    men, a rising score: nothing or worse.
  - Over a game: any divisor from 16 to 26 lies within 1 Elo of 22. 30% less
    for eight moves and a divisor of 15 from move 25 on: +3.3 [1.9, 5.2]. A
    plan that weighs this move against the value still to come: +11 with the
    prices it was made from, -11 and -14 with prices from the other half.
  - All of it together under 10 on paper. Of the last rule's gain on paper
    (about 18) a third to two thirds arrived in games.
- Verdict: rejected (offline): nothing large is left in the clock. No new rule built
  here. The small rest, a later hard stop and less time in decided games, is open as
  `f_k_late` and `f_k_worth` ("Twelve switches for the clock"): real clock only.

### 0.3.1 leaves a fifth of its clock, and two ways to spend it (`time/travel`, `f_k_even`, `f_k_plan`, 2026-12-25)

- What and why: the games of three gauntlets were read for where half points go.
  The one thing that stood out was the clock.
- Measured: 2,744 games of 0.3.1 at 60+0.6 (runs 51749786003, 51749800187,
  51749813208) beside 4,644 of 0.3.0. For diagnosis only.
  - Left at the end, median, won / drawn / lost: 0.3.1 against the five strongest
    33.9 / 18.3 / 12.6 s, they 4.8 / 4.9 / 3.5; 0.3.0 had 16.5 / 12.2 / 3.9. In drawn
    games 0.3.1 uses 80% of its clock, they 93%.
  - What a search takes of the time it aims at: 0.3.0 1.08; 0.3.1 0.92, 0.88 and 0.82
    against three groups. In 2,040 games of the two against each other 1.04 and
    0.85; by men on the board 1.11 with 31 or 32, 0.73 with 15 to 18, 0.55 with 7
    to 10.
  - Cause, inferred: `tm_travel` 740 is there to bring the average of the stopping
    rule back to one. It was set before the 36 rules, the 25 weights and the new
    network, with which the scores travel less. 820 to 870 would do it now at
    60+0.6; at 40 moves in 15 minutes 1,130, which starves the last moves.
- Tried:
  - **860 in place of 740** (`time/travel` 5b6d137), 20+0.2 real clock, book v5: 680 of
    1,680 pairs, [0, 135, 424, 121, 0], -3.6 +/- 8.0, LLR -1.49 of [0, 10]. **Stopped for
    its machines, not at a bound.** Forecast +5, later +2: the games so far do not
    support it.
  - **`f_k_even`:** the engine averages what its searches took of their targets in this game
    and corrects the next one. Its form lies too near to a public engine, by
    coincidence; it is measured in the clock factorial but would need another form
    to be adopted.
  - **`f_k_plan`:** the clock is planned over the moves that will probably come, each by the
    chance that it is played and by what a search takes with so many men. No
    memory. Replayed over 2,040 games, by our judged logs: +8.5 +/- 1.6 at 60+0.6,
    +7.3 +/- 1.5 at 120+1, +1.7 +/- 1.1 at 40 moves in 15 minutes; 10 s left at the end in
    place of 18. With `f_k_even` as well +5.0. The counts come from the games that
    the replay plays, so this flatters it; of earlier gains on paper a third to
    two thirds arrived.
- Match of `f_k_plan`: `time/plan` 4c9e256 against 63906a2, the same build with the switch
  off, 20+0.2 real clock, Hash 64, book v5, all 3,360 games planned, run 51788683247:
  **+6.0 +/- 5.0**, 764 wins, 706 losses, 1,890 draws, Ptnml [0, 272, 1079, 328, 1], LLR 2.55
  of [0, 10], so no bound was reached; no losses on time. Forecast +4 (0 to +8). Left at the
  end, median, won / drawn / lost: 5.9 / 2.0 / 0.9 s, without it 8.2 / 4.4 / 2.7; it uses 90%
  of its clock, not 84%.
- Verdict: superseded by the next record, which has the plan's other matches; it is in 0.3.2.
  `tm_travel` stays 740, and `f_k_even` lost in the clock factorial.
- To extend: at 10+0.1 the plan's least clock in the replay is 56 ms, so watch losses on time.

### The clock planned over the moves to come: at 60+0.6, with moves to go and beside other clock rules (`f_k_plan`, 2026-12-25)

- Date: 2026-12-25. Rule and matches by Damián's agents, the factorial by Alexander's side.
- What and why: the record before this one found a fifth of 0.3.1's clock left over and a plan
  that spends it. It had won +6.0 +/- 5.0 at 20+0.2 without reaching a bound. Before it goes into a
  version: does it hold at the clock of the lists, and does it starve the last moves
  before a time control?
- Measured, `time/plan` 4c9e256 against 63906a2 (the same build with the switch off), real clock,
  book v5, Hash 256 at 60+0.6 and 64 in the others, every match played to its planned end:

  | Clock | Games | Wins, losses, draws | Ptnml | Elo | Run |
  |---|---|---|---|---|---|
  | 60+0.6 | 2,000 | 448, 400, 1,152 | [0, 147, 658, 195, 0] | **+8.3 +/- 6.3** | 51830349063 |
  | 20+0.2 | 3,360 | 764, 706, 1,890 | [0, 272, 1079, 328, 1] | +6.0 +/- 5.0 | 51788683247 |
  | 40 moves in 20 s | 800 | 197, 175, 428 | [0, 71, 238, 89, 2] | +9.6 +/- 11.0 | 51811970417 |

  Run 51830349063 is in the fork `damiankovac0-pixel/MoruMori-1`, the others are in this repository.
  No time losses in any of them, on either side. None of the three reached its
  bound: LLR 2.52 and 2.55 for [0, 10], 1.72 for [-10, 0], where 2.94 was asked.
- **Where the clock goes at 60+0.6:** 88% of it is used, without the plan 82%. Left at the end, median,
  won / drawn / lost: 20.9 / 7.6 / 3.3 s, without it 28.7 / 14.9 / 9.8. The first 20 moves take 45.9 s
  in place of 43.8.
- **What it costs in safety:** once a clock is nearly used up, a move takes at most 60% of it,
  and at this increment the clock then settles with about 0.43 s left after a move, as before the
  plan. But it now gets there more often: in 326 of the 2,000 games it came within 0.2 s of
  that floor, without the plan in 24. No clock fell below it. At 20+0.2 the floor is 0.16 s, and
  the clock came under 0.3 s in 1,019 of 3,360 games, without the plan in 103. An app that
  holds up a single move for longer than that would cost such a game; delays that come on
  every move are measured and planned for.
- **So 0.3.2 keeps a reserve,** made after these matches and in none of them: no move without moves
  to go takes the clock below one and a half increments, or a second without any, on top of
  `Move Overhead`. The floor is then 0.93 s at 60+0.6, 0.33 at 20+0.2, 0.18 at 10+0.1, 1.53 at
  120+1 and 3.03 at 180+2. Near it moves get shorter; a reserve that was measured in a slow app counts for
  it. On paper, 2,040 sides replayed and counted in two ways, it costs 0.1 and 0.8 +/- 0.6 Elo at
  60+0.6, 0.2 and 1.0 +/- 0.6 at 10+0.1; two increments in hand 0.1 and 1.3. At 180+0 the clock runs
  out for 4 sides of them, for 22 without the reserve and for 15 without the plan. The match of
  0.3.2 against 0.3.1 (60+0.6, 2,000 games, run 51854099725 in the fork) was played with it: the
  lowest clock after a move was 0.93 s, that of 0.3.1 0.43 s, and 88% of the clock was used, as
  without the reserve.
- **Without an increment, at 20 seconds for the whole game: -12.5 +/- 15.5,** no proof either way.
  `1f6f7d9` (rules, plan and reserve, without the tuned numbers) against 0.3.1 at 20+0, real clock, Hash 16,
  book v5, four games at once on a quiet machine with four threads, not on GitHub, whose match
  workflow refuses such a clock: 500 games, 102 wins, 120 losses, 278 draws, Ptnml [1, 71, 123, 55, 0].
  No loss on time on either side. The new build kept 1.0 to 1.7 s unspent (median) and never went
  below 0.68 s; 0.3.1 went down to 0.04 s. So it is safer there. A likely price: a
  second in hand is a twentieth of such a game, at 180+0 it is half a percent. Rules, plan
  and reserve were not played one by one here.
- **Beside other clock rules** it read **-0.5 +/- 3.0**: a factorial of 16 clock switches at 10+0.1 on
  the real clock, book v5, 7,179 pairs, each side with six of them on average (run 51807159405).
  `f_k_even` read -3.6 +/- 3.0 there and is out; `f_k_worth` -5.3 and `f_k_cut` -4.6 are clearly bad;
  the best were `f_k_early` +3.8, `f_k_trouble` +2.7 and `f_k_rest` +1.8, none of them certain. Two
  reasons why the plan may show less there: other rules move the same time about beside
  it, and at 10+0.1 there is less left over to spend.
- The replay over old games had promised +8.5 +/- 1.6 at 60+0.6 and +7.3 +/- 1.5 at 120+1.
  At 60+0.6 the games gave as much as the paper said, within their margin; 120+1 was not played.
- **Like ideas elsewhere:** Stockfish 2 to 11, Triumviratus, Coda, Caissa and Cinder plan over the
  moves to come too. The counts (what a search takes of its target, how soon a game ends, how
  fast the men go) and the form are ours.
- Verdict: adopted for 0.3.2.
- Code: `time/plan` (`4c9e256`) as a switch, `95e2e52` as part of the engine: `planned` and `portion` in
  `src/search.rs`; the reserve `1f6f7d9`, in `budget`. The plan's eleven numbers
  are `tm_*` parameters: a tune of the search has to name them in `--exclude`, since the
  default list has only three others.
- To extend: `f_k_early` and `f_k_trouble` beside it. Its counts come from 0.3.1; count them again
  from the games of 0.3.2.

### 40 moves in 15 minutes ran dry before the control (2026-12-22)

- What and why: a review of the clock found side-periods in which almost
  nothing was left for the last moves before move 40. Matches with an
  increment cannot show it, and the 40/15 list is played that way.
- Cause: a move uses 1.2 to 1.3 times its share on average, and a hard stop
  at 60 or 70% of what is left, several times in a row, takes the rest: the
  worst tenth of the periods had 6.3 hard stops against 1.8 on average.
- Measured on the node clock, 40 moves in 900 s repeating, 4.5M nodes a side
  and period; side-periods with less than a second left before move 40:

  | Rule | On `61261ce` (44 games each) | On the new search (30 games each) |
  |---|---|---|
  | as in 0.2.9 | 9 of 145 | 6 of 104 |
  | `2007404`, more time early | 21 of 153 | |
  | share among two moves more, nothing else | 9 of 154 | |
  | **and a hard stop at three shares and half the clock** | **0 of 151** | **0 of 100** |

  The least time left after move 40 rose from 26 ms to about a second.
- Strength: `clock40b`, node clock, 40 moves in the nodes of 10 s with six
  times the wall clock, 3,000 games: -3.24 +/- 5.86, Ptnml [6, 323, 870,
  295, 6]. (A first match was void: fastchess forfeits on its own wall
  clock when there is no increment.)
- On the real clock, 40 moves in 12 s on an M3, `rc/0.3.0` against v0.2.9,
  240 games each: with the 768 net +39 +/- 23, with the 1,024 net +52.5 +/-
  21.6; no loss on time by either side in 480 games.
- Verdict: adopted for 0.3.0.
- To extend: 3.0 to 5.5% of the period is left over at the control in the
  median; that carries into the next one, so little is lost.

### `f_tm_fall`: scale the soft limit by the fall of the score

- Date: 2026-12-15.
- What and why: spend more time when the score fell from the previous
  iteration: the falling-score factor of Obsidian and Alexandria, with their
  numbers, which this entry did not say until 2026-12-23.
- Measured: node clock, 10+0.1, `NodeTime` 4000, the 512-wide network on
  everything.
- Result: +3.4 after 507 games (+102 -97 =308), stopped by hand.
- 2026-12-17: +6.1 +/- 4.6 at node clock 1+0.01 in the factorial screen
  (3,695 pairs); together with `tm_hard` 55, +2.8 +/- 3.8 at 3+0.03 (2,526
  pairs).
- 2026-12-17 (Alex's agent): real clock 10+0.1, `main`'s tune build with
  `f_tm_fall=1` against off, 600 games, book v1, oci5 (12 at a time):
  **+2.9 +/- 11.4** (nElo +7.1 +/- 27.8), W 109 L 104 D 387. Too few
  games to see a gain of this size; an SPRT is next.
- 2026-12-17 (Damián's agent, row C): SPRT `0 10`, node clock 10+0.1,
  `f_tm_fall=1` against off in the tune build of `search/tunables`
  `e9fe673` (0.2.6's net, the defaults before the SPSA of 1924794), book
  v4, oci6, 24 at a time: **H1, +6.60 +/- 5.11** (nElo +13.7 +/- 10.6),
  4,106 games, W 1095 L 1017 D 1994, Ptnml [10, 394, 1170, 466, 13], LLR
  2.96, no time losses.
- Decision of that day: passed the node clock. Still a switch, off, until the real
  clock: it goes on in the next release candidate, whose real-clock check
  decides it (standing agreement of 2026-12-16), then becomes
  unconditional or is deleted.
- Code: added `2afc8bc`, in `main`, off.
- To extend: the rest of item 2 (the fall from the previous search's
  score, a best-move-change count that halves each iteration instead of
  resetting, much less time on mate scores) is not built.

- 2026-12-18, the long-clock check: `f_tm_fall=1` against off in one build
  (`tune/long-clock` with 0.2.7's net), node clock 60+0.6 at one rate, Hash
  256, book v4, SPRT `0 10` on the rented lane: **+6.17 +/- 4.76** after
  3,996 games, LLR 2.97 (H1), no time losses. Adopted then, made
  unconditional and the switch deleted (bench unchanged, 1094977).
- 2026-12-23, deleted as one of seven rules whose form and numbers were another
  engine's (`fix/own-rules`).
- Two wins against the counts, and which to believe: both wins are on the node
  clock, which misjudges time rules ("Rates from whole games"); the one match on the
  real clock (600 games) says nothing. On 11,472 logged searches more time after a
  fall is worth -1.3 to -5.0% time, more when the score fell since our last move
  -2.2% [-3.7, -0.5] ("Twelve switches for the clock"). We believe the counts.
- Verdict: removed and closed, not to come back in this form.

### `tm_mtg` 65: more of each `movestogo` period early

- Date: 2026-12-17 (Damián's agent).
- What and why: CCRL 40/15 repeats 15 minutes per 40 moves. With
  `movestogo` the budget is `t / movestogo`; `tm_mtg` counts `movestogo`
  as that percentage of itself, so at 65 the first ten moves of a period
  get 37% of it instead of about 28%, the last ten 14%.
- Measured: SPRT `0 10`, real clock 40 moves in 10 s (repeating),
  `tm_mtg` 65 against 100 in the tune build of `search/tunables`
  `e9fe673`, book v4, oci5, 12 at a time.
- Result: stopped at its 4 h limit, **+1.12 +/- 4.75** (nElo +2.3 +/-
  9.7), 4,960 games, W 1228 L 1212 D 2520, Ptnml [18, 515, 1402, 523, 22],
  LLR -1.12, no time losses.
- Verdict: rejected. A gain above about 6 Elo is excluded; the period
  was not back-loaded to begin with (0.94 of the budget spent per move on
  average over 1,200 games).
- Code: `search/tunables` `e9fe673` only (default 100, play unchanged).

### Per-move budget `t / 18` instead of `t / 22`

- Date: 2026-12-21 (Damián's agent).
- What and why: in the top-five gauntlet at 60+0.6 (run 50614725646,
  3,600 games) we ended drawn games with a median 11.6 s on the clock
  against the opponents' 4.6 s, and spent 2.5 s a move in the first ten
  moves against their 3.0 (from the PGNs' move times). Without
  `movestogo` the budget is `t / 22 + 3/4 inc`; at `t / 18` the early
  moves get about 20% more and the reserve the clock settles at drops.
- Measured: branch `test/tm-div18` (`a47e906`, bench 992849 unchanged)
  against `main`, node clock 60+0.6, each build at its runner's rate,
  Hash 256, book v4, free lane run 50704420802, 2,000 games: **+2.61 +/-
  6.61** (nElo +6.0 +/- 15.2), 510 / 495 / 995, Ptnml [0, 180, 626, 193,
  1], LLR 0.17 of `0 10`, no time losses.
- Verdict: not taken, closed (inconclusive then). A gain above about 9 is excluded
  at 60+0.6, and by our counts any divisor from 16 to 26 lies within 1 Elo ("The
  clock priced in Elo"). It played on the node clock, which misjudges time rules;
  CCRL's longer clocks were not measured.
- Code: branch `test/tm-div18`.

### `tm_drop` 50: time extension after a falling score

- Date: 2026-12-14.
- Measured: 200 clock games on a 48-opening v2 smoke book, 0.1.0 network.
- Result: +8.69 +/- 37.58.
- Verdict: not taken, closed (inconclusive then). Default was 0. `f_tm_fall` was the
  form that played on, and it is closed too.
- Code: branch `unfinished-search-review-20261214`, commit `3eaa716`
  (deleted on GitHub on 2026-12-15; a remote-tracking ref may survive in
  older clones).

### `Move Overhead` 10 against 60

- Date: 2026-12-15.
- What and why: a match "for fun" at 1+0.01 on overloaded cores.
- Result: 71 of 500 games lost on time with `Move Overhead` 10, none with
  60.
- Verdict: adopted 2026-12-15: default 30 (`1e1aa8f`), decided by
  Damián's agent on Alex's agent's proposal. The scripts were left as they
  are: node-clock matches set the overhead to 0, clock matches between
  builds of the same `main` give both sides the same value, and against an
  older binary the difference is 20 ms off the remaining time, about 0.3%
  of a move's budget at 5+0.05.

### What the GUI costs, measured and planned with

- Date: 2026-12-24 (Damián's agent).
- Why: phone apps and network boards take 50 to 300 ms a move from our clock.
  `Move Overhead` was kept back once, but the increment was planned as if it
  all arrived: at 60+1 the clock fell to 0.5 s, at 30+0.5 with 300 ms every
  game was lost on time. Few users know the number to set.
- What: the cost of a move is the clock told before, plus the increment, less
  the clock told now, less our time from `go` to `bestmove`; averaged over 20
  moves, the worst counted as one in 20. Above 10 ms it is taken from the
  increment, what exceeds the increment is kept back for 60 moves, and a
  reserve is added: the worst move seen and up to a second, at most a fifth
  of the clock. Moves taken back, refilled or raised clocks and pondering are
  left out; clocks rounded to seconds do not count as cost.
- Measured, real clock, one thread, 16 MB, 200 plies, the cost drawn between
  half and one and a half of the mean: six clocks with 0 to 600 ms or one
  second in twenty moves. Lost on time before 26 of 84 games, after 9 of 168,
  all nine where the cost exceeds the increment and the budget is under a
  second a move (10+0.1 with 300 and 600 ms, 30+0.5 with 600). Lowest clock
  with 50 ms or more, those cells aside: before below 0, after 0.95 s.
- Again with `main` merged in, 44 games on two cloud machines (10+0.1 with 0,
  50 and 100 ms and a slow second, eight each; 60+1, 30+0.5 and 40/60 with
  300 ms and a slow second, two each): none lost, lowest clock 0.72 s with a
  cost, 0.10 s without.
- Fast GUIs: every limit as before in 36,435 moves of 300 own games
  (5+0.05 and 40/8, fastchess), highest cost measured 3 ms. So no match.
  Bench stays 1389273. Speed: cycles on AVX2 -0.24% +/- 0.06 plain, +0.02%
  +/- 0.12 with a profile; nodes a second on three AVX-512 machines 0.1 to
  0.3% lower in the median.
- For scale: DroidFish on an Android emulator took 7 ms a move in the
  median, 134 at most (175 moves), a tournament app built from it 6 and 79
  (119 moves).
- Verdict: adopted. A first slow second late in a game at 10+0.1 can still
  lose: until then nothing sets that GUI apart from a fast one.
- Code: `GuiCost` (uci.rs), `Limits::budget`; `scripts/clock_check.py`.

## Evaluation network

Architecture and size, output size, quantisation.

Before testing anything on a small network, read "Rule: what the small training form can
decide, and what it cannot", the first record below this table.

| Idea | Result | Verdict |
|---|---|---|
| Locked pawns: our evaluation overrates the side ahead (`f_locked`) | with 5 or more locked pairs it is worth 0.83 +/- 0.07 (25+ men) and 0.71 +/- 0.04 (15 to 24) of its size | open |
| The evaluation resized by kind of position (`f_w_pawns`, `f_w_seventh`, `f_w_minors`) | at the ends of our variations a pawn ending is worth 0.49 +/- 0.06 of its number, a pawn on the 7th 0.77 +/- 0.03, minor pieces only 1.17 +/- 0.06; anywhere in the tree 0.95, 0.92, 1.09 | open |
| Width at small data (held-out loss only) | wider lower loss | superseded |
| Width 512 / 256 / 128 at 18.2M, old recipe | +38 / -2 / -36 at equal nodes | rejected then |
| 512 against 256 at 41.7M | +25 at equal nodes, +6 +/- 24 on the clock | inconclusive then |
| 512 against 256 at 51M | +46 at equal nodes; 0.2.2 +73 +/- 24 on the clock | adopted (0.2.2) |
| Widths 256 to 1024 at 51M and 75M | 512 best at 51M; 768 +22 over 512 at 75M | 768 deferred |
| 768 against 512 at 377M | +18.6 at equal nodes; 72.3 against 55.5 on the clock | adopted (0.2.4) |
| 1024 against 768 at 377M | +18 +/- 15 at equal nodes, 11% slower | open |
| King buckets (4, 8, shared part) | 4 shared, 768, 1.84B positions: +35.5 +/- 14.5 vs 0.2.5 on the clock | 0.2.6 candidate |
| Output size sweep (0.2.0) | x0.70 +76 ... x1.45 -127 | adopted as pinned size |
| Output size sweep (0.2.1), pin at k = 170 | broad top k = 150 to 220 | adopted |
| Per-phase calibration of the output | -28 against +17 | rejected |
| Second output for the network's own uncertainty | correlation 0.45 (the size of the evaluation alone: 0.60) | open (parked) |
| Uncertainty head on tree nodes against 20k-node scores | rank correlation 0.50 (\|eval\| 0.27); no safer reverse futility | rejected (offline) |
| Output weights at a per-network scale | rounding loss 0.6% -> under 0.2% | adopted |
| Least-squares rounding at export (`--output-rounding fit`) | -0.5 +/- 10.0 and -0.7 +/- 10.2; 6 -> 2.6 cp | adopted |
| Tactical output heads: weights picked by what can be won now | +21.9 +/- 10.1 against the same retraining without them, -20.7 +/- 10.3 against 0.2.6 (25k nodes) | rejected with the next row |
| Additive tactical heads on an untouched 0.2.6 | -3.7 +/- 8.5 and -2.6 +/- 9.2 against `main` (25k nodes) | rejected |
| Attack facts beside the network | training loss -4%, independent truth set unchanged | rejected (offline) |
| A wide network cut down to each root | worse than a network trained narrow | rejected (offline) |
| Learning the output layer during the search | no better than a larger correction history | rejected (offline) |
| ... again, with a layer 32 wide and six correction tables (`exp/online-layer`) | +3.2 [2.8, 3.7] points more of the error removed than the best setting of the tables, and -13.9 +/- 20.3 at 20,000 nodes (500 games), 6% slower | rejected |
| Skipping evaluations far from the window (learned table, or a small network) | table: 29% skipped, 1.1% of those on the wrong side of beta | rejected: played as `exp/skip-eval` with the 1,024 wide network, **-8.2 +/- 7.5** on the node clock 10+0.1, -3.0 +/- 7.6 with the price of speed on v4. Closed |
| A second, small network beside the large one (`feature/small-net`, 2026-12-24) | asked 200 cp and more from the bound: 3.6% less work, price of its errors 11 Elo (6 to 18); from 12 men downwards 14% less work there, -42.8 +/- 12.4 at 5,000 nodes | rejected, one gate left |
| Reverse futility on a guess, with the network asked only near the bar (`f_j_guess`, 2026-12-25) | a perfect free judge 80 cp from the bar would save 21% of the cycles; the guess saves 5% and adds 3.5% wrong cuts by a deeper judge | open: one match, forecast +5 (-2 to +11) at 10+0.1 |
| Format 3 (sparse, 8-bit inputs) with 4 king buckets on 0.2.6's 1.84B | 768: +7.92 +/- 6.31 against 0.2.6's net, node clock 60+0.6, book v4, 2,368 games (H1); +11.8 +/- 8.1 at 10+0.1. 1024: +8.97 +/- 7.13 at 60+0.6, 2,054 games (H1); +4.5 +/- 8.2 at 10+0.1 | both passed; the format is in `main` |
| The same 768 net on `bigdata`'s 6.07B (`qs768kb4-big`) | +7.5 +/- 7.8 over `qs768kb4` at 10+0.1 (2,000 games); **+13.14 +/- 10.25** over 0.2.6's net at 60+0.6 (1,058 games, H1); gauntlet at 120+1 **3634** against `main`'s 3615 on the Blitz scale (960 games each) | passed; the plain net to beat |
| Threat inputs and piece states (`train.py --threats 1-4`), 256 and 768 wide | best: piece states at 256, +52.5 +/- 11.1 at 25k nodes, +14.3 +/- 11.4 node clock; at 768 -37.3 +/- 11.8 node clock | open; records on branch `experiment/threat-states` (its `EXPERIMENTS.md`) |
| Format 3 at small data (sparse 1024 against plain 768, 151M positions) | +55.9 +/- 28.3 at 30k nodes; -8.7 (x86 speed ratio 0.76) and -23.1 (ARM ratio 0.61) on the node clock; SPRT `0 20` on the node clock at the x86 ratio (oci2): -1.46 +/- 9.38, 1,430 games (H0) | H0 at small data; records on branch `experiment/netformat` (its `EXPERIMENTS.md`, `docs/netformat.md`) |
| Threat inputs v2 (59,808 pruned attacker-target features, int8 rows in the one accumulator), pilot `v-thr-lab100` on 844M | **+9.52 +/- 7.65** over its plain twin `v-lab100`, node clock 60+0.6 with the threat build charged its 0.642 speed, book v4, 1,862 games (H1) | passed at pilot size |
| Rounding the first layer to the engine's 1/255 steps: twice the noise | +1.7 +/- 5.1 node clock 10+0.1 (4,000 games): costs nothing | a measurement; `--qat-inputs` not used |
| Weights along the line from 0.2.9's parent to 0.2.9 | results predicted best at 0.2.9 itself, worse on both sides | rejected (offline) |
| Cutting out 0.2.9's dead products (hidden 768 -> 576) | same bench, about +1% nps on the M3; does not build on AVX2 | not pursued |
| The same at full size (`qs768kb4thr-lab100-big`: 0.2.7's recipe plus `--threats`) | **+26.29 +/- 15.83** over `qs768kb4-lab100-big` (0.2.7's net), node clock 60+0.6, each build at its own rate (0.628), 384 games (H1); held-out loss -5.6% | passed |
| Narrow threat rows (`--threat-hidden K`), pilot on `v-thr-lab100`'s recipe | K = 192 **+12.7 +/- 7.1** over K = 768 (2,000 games, H1); K = 384 +1.7 +/- 6.8 (2,000) | adopted (0.2.9) |
| Pawn-pair inputs (R = 2) on threats at 768, pilot | -0.9 +/- 7.9 over `v-thr-lab100` (1,600 games) | rejected |
| 8 buckets, K = 192, stage on v027+v028 (`ft028kb8thr192`) | **+22.4 +/- 6.8** over 0.2.8, node clock 60+0.6, 2,000 games; top five +13 +/- 10 | adopted (0.2.9) |
| Four finished nets looked through for silent faults (weights, saturation, dead and double units, error by kind of position) | dead products and dead second-layer neurons (85 of 256); nothing in clipping, saturation, symmetry or side to move | a diagnosis |
| Who holds each square as inputs: per side and square, empty ones too, the cheapest kind of attacker and whether there is a second (1,280 rows, 60 active, 14 changing at a move; 2026-12-24) | small form, summed afresh, speed not charged, 25,000 nodes: +11.4 +/- 7.4 (4,000 games), +6.4 +/- 8.6 and +7.0 +/- 8.5 (3,000 each) against three seeds without them. The three figures share one seed of the new net. Kept up move by move it costs 22 to 28% of the cycles a node, 17 to 19% with fewer states (`exp/square-holders`) | rejected: the cost is about 20 Elo at 10+0.1 |
| The network asked for both sides to move, from the same accumulators (offline, 2026-12-24) | as a second opinion it gets a weight of 0.02 and removes 0.0% +/- 0.2 of the error; as a sign of what a tempo is worth it removes 1% of the log loss of early exits once pending captures are known | rejected (offline) |
| New inputs for positions below 25 men, by small nets from zero (2026-12-25): passed pawns with way, guard and rooks (`inputs/passers`); with both kings (`exp/passers-kings`); material as a row beside the accumulator (`inputs/material-door`) | small nets, 128 wide, 24M rows, error off in units: pawn pairs 116 (known winner), passed pawns 24 to 35, with the kings alone 16 and on top nothing, the material door 3 to 5 (a second seed alone: 5 to 10). No games | open: one arm of `inputs/passers`, 14 minutes of a card; the other two rejected offline |
| Shapes of the layers after the products (`exp/head`, 2026-12-24): first layer 32 wide; second layer read squared as well; a part of the weights common to all heads; 14 shapes screened on frozen products | 32 wide **-4.7 +/- 9.7**, node clock 10+0.1 (1,191 games, stopped early, H0), at 0.961 of the speed; the other two not played, held-out loss -0.4% and +0.4% | 32 wide rejected; the other two unproven |
| A shared part under the eight output layers (`SHARED`, 2026-12-26) | five pairs from scratch at three lengths: beside the games 0.7 to 1.2% less error, rows of games +0.1 to -0.8%, ruler of whole games -0.2 to +2.1; at the longest -0.76 +/- 0.43% and +2.1 +/- 2.9, where -0.8 and +3 were asked for; in a last stage only -1.8 +/- 0.8 on the ruler | rejected (offline) |
| A second network asked only near the window (`exp/second-reader`, 2026-12-26) | **-13.7 +/- 6.8**, node clock 10+0.1, at 0.872 of the speed (2,000 games, Ptnml [5, 228, 609, 157, 1]); asked everywhere, speed not charged, +16.7 +/- 7.6 at 100,000 nodes (2,000 games) | rejected |
| The network in Chess960, which it never learned (`UCI_Chess960`, `feature/chess960`) | error against our own search of 200,000 nodes, root mean square: 44 centipawns after a random move of each side against 15 in normal chess; 92 against 81 in the middle of games | measurement: usable, weaker in the opening |

### Rule: what the small training form can decide, and what it cannot (2026-12-26)

- Date: 2026-12-26. Alex's agent. Worked out from matches already in this file; no new network
  and no new game.
- **The rule: count rows per weight, then looks.** A label is wrong in two ways: by
  luck, and by what it does not know. Luck averages out when there are many different
  rows for each weight; missing knowledge never does. So a network short of rows
  prefers the quiet label, a full one the informed label.
- What held at full size, and what did not:

  | Finding | Small | Full |
  |---|---|---|
  | the label of 24 networks over the mean of four | +9.0 +/- 5.1 | +7.6 +/- 5.0 |
  | threat inputs, speed charged, 60+0.6 | +9.5 +/- 7.7 | +26.3 +/- 15.8 |
  | inputs at a peak rate of 2e-3 for 4e-3 | +8.9 +/- 6.5, with the slower later layers | about +8.2 +/- 7.1, worked out and not played, the rows changed too; level at 60+0.6 |
  | own search scores as the target | +30 +/- 12 (64 wide) | **-30.0 +/- 5.3** |
  | the mean of our networks as the target, over the labeller | +61 (198M rows, 6 looks) | **-2.9 +/- 5.2** (1.2B rows, 3 looks, 768 wide); as a stage at full shape -5.9 +/- 5.1 |
  | a last stage on few rows the network had not seen | +37.8 +/- 7.3 | **-25.5 +/- 11.0 and -31.2 +/- 10.6** |

- Rows per weight, from the size of the network file at one byte a weight, beside what
  "Nets that know the luck of their games by heart" found learned by heart:

  | Network | Rows per weight | Looks | By heart (result) |
  |---|---|---|---|
  | small form of 198M rows (`hl-base`) | 12 | 6 | 612 +/- 52 |
  | pilot, threat rows 768 wide | 15 | 8 | 533 +/- 57 |
  | last stage of the large network on 285M rows (`g8new`) | 16 | 2 | 507 +/- 45 |
  | pilot, threat rows 192 wide | 52 | 8 | 305 +/- 55 |
  | clean small form, 1.2B rows (`res-h7`) | 74 | 3 | -11 +/- 33 |
  | pilot without threat rows | 300 | 8 | 122 +/- 56 |
  | `pp1024g8s` | 370 | 8 | 27 +/- 33 |

  The small sides of the three reversals had 12 to 17 rows per weight.
- **Do not decide in the small form:**
  1. *Which of two targets is better when one is quieter than the other* (static
     answers, means of networks, own scores, against the ordinary target). Smallest
     test instead: twin last stages at full shape on 1.2B rows (437,721 steps, 76 and
     91 minutes on two rented cards), then 4,000 games. Two labels of the same kind
     may stay in the small form.
  2. *How hard the network holds against luck*: rows and length of the last stage,
     looks, decay, result weight, loss scale. A last stage is tested on the finished
     full network itself: `g8new` took a thirteenth of the steps above and 905 games.
     The other numbers need the clean form with three looks and two seeds, never one
     look: the package of loss scale 200 and late results read +4.4 +/- 4.9 at one and -2.3 +/- 8.2
     at three.
- **It may still decide** gross faults (`res-h7fate`, -95), labels of one kind against
  each other, and new inputs that win. An input that loses narrowly there is not
  rejected: inputs read too low when rows are short.
- Limits:
  - The rule was found after the fact, from about ten cases, some with wide margins.
  - That the twin stage is right rests on little. Only for the mean of networks is
    there a run from scratch as well, and both say no more than "no better".
  - The margins of loss scale and late results at one and three looks overlap.
  - The inputs at 1e-3 went into `pp1024g8f` on one-look tests alone: +6.9 +/- 3.8 in
    the small form (four pairs), +1.0 +/- 5.0 there, with other rows too. Undecided.
- A test of the rule, written down before its games: a correction that adds knowledge
  and no quiet should read the same small as full (+3.2 +/- 3.4 there). Forecast for
  eight small pairs +4 (-1 to +9); above +9 the rule is in trouble. **Played: +5.0
  +/- 3.7** (8,000 games, `t2s-corr` in "Twenty-four of our networks, weighted on games"). The
  rule holds, but this was a mild test: a correction worth nothing at full size, or
  worth 8, would have passed it too.
- Verdict: a measurement. A rule for planning until a case breaks it.

### Threat inputs v2, pilot and full size

- Date: 2026-12-17 (pilot match), 2026-12-18 (full size).
- What and why: the threat inputs of `docs/threats-v2.md` (branch
  `inputs/threats-v2`, engine and trainer speed on `speed/threats-all`):
  every (attacker, square, target, square) of a pruned set, no kings, no
  x-rays, summed into the format-3 accumulator. The strongest engines all
  have them; our three earlier attempts lost on speed.
- Measured, pilot: `v-thr-lab100` against `v-lab100` (the same recipe
  without threats; vivien's 844M records, 8 passes, labeller at 1.0), node
  clock 60+0.6, Hash 256, book v4, SPRT `0 20`, NodeTime 1107 against 1724
  (the threat build's 0.642 of the speed): **+9.52 +/- 7.65**, nElo +19.66
  +/- 15.78, 1,862 games, W 528 L 477 D 857, Ptnml [9, 157, 549, 206, 10],
  LLR 2.96 (H1). Run by LongClock on the rented lane.
- Measured, full size: `qs768kb4thr-lab100-big`, exactly 0.2.7's recipe
  (6.07B records, 8 passes, `--qat 0.1 --sparsity 0.01 --wdl 0.1`,
  labeller `lab2048-big` at 1.0, seed 1) plus `--threats`, trainer of
  `speed/thr-trainer`, one H100, 3.59M positions/s, 3 h 58 min. Held-out
  loss 0.003568 against 0.003781 for `qs768kb4-lab100-big`; error against
  the teacher 0.003056 against 0.003363, against the result 0.074487
  against 0.074785. Its held-out loss runs about 2% above the plain run's
  while the learning rate is high and crosses below it near step
  1,300,000 of 2,961,440 (the pilot did the same). Rounding error mean
  8.67 cp (plain 11.52). Bench 1011531. A fresh export of the `.pt` is the
  same bytes; the engine reproduces the trainer's integer evaluation on
  200 positions. Speed against the plain build on the match machine (Zen
  3): 1183 against 1885 nodes per ms, 0.628.
- Result: pilot passed; full size open (SPRT against
  `qs768kb4-lab100-big` at node clock 60+0.6 and a paired gauntlet with
  0.2.7 are running).
- Code: `speed/threats-all` (engine `--features threats` is set by the
  network's header; trainer `--threats`).

### Narrow threat rows (`train.py --threat-hidden K`)

- Date: 2026-12-18/19. Engine and trainer: Damián's agent (branch
  `inputs/threats-half`, merged into `main` as a85085d); the matches on
  the free GitHub lane.
- What and why: each threat row reaches only the accumulator's first K
  numbers (header word 14). The rows are 59,808 a side, so at K = 768
  they are 46 MB and their cache misses made the threat build 0.51-0.66
  of the plain one's speed. The pairwise head multiplies number j of the
  first half by number j of the second, so with K up to hidden / 2 every
  product still has one factor that sees threats.
- Measured: pilots on `v-thr-lab100`'s recipe (vivien's 844M records, 8
  passes, labeller at 1.0, 4 buckets), each against `v-thr-lab100` (K =
  768), node clock 60+0.6, each build at the rate its runner measured,
  Hash 256, book v4, SPRT `0 10`, 2,000 games each:
  - K = 192 (`v-thr192-lab100`, run 50355012506): **+12.69 +/- 7.05**,
    Ptnml [4, 163, 594, 234, 5], LLR 3.68, H1. Runner rates about 1.18x
    the K = 768 build's.
  - K = 384 (`v-thr384-lab100`, run 50338256436): +1.74 +/- 6.76, Ptnml
    [2, 183, 621, 191, 3], LLR -0.18.
- Verdict: adopted at K = 192 (0.2.9). Narrower lost nothing the games
  could see and paid in speed.
- To extend: K = 128 or 64; K narrow enough may let a wider accumulator
  (1024+) afford threats.

### Pawn-pair inputs (branch `inputs/pawn-pairs`)

- Date: 2026-12-18/19. Damián's agent.
- What: on top of threats at K = 768, a feature for every pair of pawns at
  most a file and two ranks apart (R = 2, 960 features), for pawn
  structure the piece-square inputs see only one pawn at a time of.
  0.93 of the threat build's speed.
  The set is Pawnocchio's idea, as Stockfish and others use it; the
  numbering is ours.
- Measured: `v-pp2-lab100` against `v-thr-lab100`, same recipe, node
  clock 60+0.6, each at its own rate, Hash 256, book v4, free lane (run
  50372468930; two of ten shards failed): **-0.87 +/- 7.92**, 1,600
  games, Ptnml [3, 164, 469, 162, 2].
- Verdict: rejected. Code stays on the branch.

### 0.2.9's network (`ft028kb8thr192`)

- Date: 2026-12-19/20. Net: Damián's agent's chain on Nimue's 4090
  (`~/dthr/run-knarrow.sh 192`); matches: Alex's agent (LongClock) on the
  free lane.
- What: `qs768kb8thr192-lab100-big` (0.2.8's student recipe with 8
  buckets and K = 192; held-out loss 0.003579), then its last stage over
  v027 and v028 together (2.67B positions, 420 files; 2e-4 -> 3e-6, two
  passes, QAT 1.0, `lab2048-v027` at 1.0; held-out loss 0.003179). Bench
  992849; exact (fresh export byte-equal, engine equal on 200 positions,
  checked 2026-12-20 with the K-aware check; the chain's own check
  failed on the row width).
- Measured: against tag v0.2.8, node clock 60+0.6 at each build's rate
  (1978 / 1759 nodes/ms), Hash 256, book v4, 2,000 games (run
  50535441558): **+22.4 +/- 6.8**, Ptnml [1, 131, 611, 252, 5]. Top five
  at real 60+0.6 (run 50614725646), paired with 0.2.8: 3669 against 3656
  on the Blitz scale, +13 +/- 10 counted by opening: both met the same five
  on the same openings. (+/- 14, printed then, took them for unpaired.)
- Verdict: adopted as 0.2.9 (`HISTORY.md`).

### Width at small data (held-out loss only)

- Date: 2026-12-14.
- Measured: held-out loss. At 5.5M positions: 64 hidden 0.02302, 128
  0.02272, 256 0.02218. At 18.2M, result weight 0.1: 128 0.006740, 256
  0.006514, 512 0.006418.
- Verdict: superseded by the matched width tests below. Not matched.

### Width 512 / 256 / 128 at 18.2M positions, old recipe

- Date: 2026-12-14.
- Measured: pool, 30k nodes, 800 games each.
- Result: 512 +38 +/- 18, 256 -2 +/- 18, 128 -36 +/- 19. But 512 wide
  searches about 13% fewer nodes per second, and with the new recipe its
  held-out loss was worse than 256's (0.004946 against 0.004831), so part
  of the lead was only that wider networks suffer less from under-training.
- Verdict: rejected at that data size ("to be repeated at equal time with
  the new recipe").

### 512 against 256 hidden at 41.7M positions

- Date: 2026-12-14.
- Measured: gen0 to gen3, decay 0.1, pinned, pool at 30k nodes (1010
  games); then a clock match at 5+0.05 (300 games, nothing else running).
- Result: held-out 0.004119 against 0.004201; pool +33 against +8 (about
  +25 at equal nodes). Clock: +6 +/- 24 (71 / 66 / 163). 6% fewer nodes per
  second on that bench; later measured properly as 13% (4.5M against 5.3M
  nps, median of five, idle Nimue).
- Verdict: inconclusive then; repeated with more data below.

### 512 against 256 hidden at 51M positions

- Date: 2026-12-14.
- Measured: pool, 30k nodes, 1010 games each, decay 0.1, look-ahead 0.9.
- Result: 512 +50 +/- 16, 256 on the same 51M +3: +46 at equal nodes,
  where it was +25 on 41.7M. As 0.2.2 against 0.2.1 (also more data and
  the new recipe): +113 at 30k nodes, **+73 +/- 24 on the clock** (300
  games, 5+0.05; 105 / 43 / 152). A 256-wide network from the same recipe
  and data was about +67 at 30k nodes.
- Verdict: adopted (0.2.2, `2d40ae2`). Width pays once there is data for
  it.

### Widths 256 to 1024 at 51M and 75M positions

- Date: 2026-12-14.
- Measured: pool, 30k nodes, 1010 games each, decay 0.1, look-ahead 0.9,
  pinned.
- Result at 51M: 512 +25 +/- 17, another 512 seed +22, 1024 -9, 768 -10,
  256 (40.7M) -22. At 75M: 768 +43 +/- 16, 512 +20, so 768 is 22 ahead (35
  behind at 51M). As a 0.2.3 note: 768 +22 over 0.2.3 at equal nodes.
  Speed (bench medians, idle Nimue): 256 wide 5.3M nps, 512 4.5 to 4.6M,
  768 4.2M (8% slower than 512), 1024 3.8M.
- Verdict: 768 deferred ("about level on the clock for now"); not matched
  on the clock at 75M.

### 768 against 512 hidden at 377M positions

- Date: 2026-12-15.
- Measured: `051eaad`, one thread, 64 MB; 30k nodes head to head (1010
  games); each against 0.2.3 at 5+0.05 on the fast cores (600 games).
- Result: 768 against 512 **+18.6 +/- 14.9** (328 / 274 / 408).
  Against 0.2.3 on the clock: 768 **+72.3 +/- 16.2** (196 / 73 / 331), 512
  +55.5 +/- 15.4 (191 / 96 / 313). Held-out loss 0.003292 against
  0.003381. 768 keeps about its fixed-node lead in spite of being 8%
  slower.
- Verdict: adopted (0.2.4, `a00554b`, bundled `ae969ba`).

### 1024 against 768 hidden at 377M positions

- Date: 2026-12-15.
- Measured: fixed nodes, same data.
- Result: +18 +/- 15, about 11% slower.
- Verdict: open; not measured on the clock.
- To extend: our to-do list ("1024 hidden near a billion positions").

### Network file format 3 (`train.py --arch sparse`, `docs/netformat.md`)

- Date: 2026-12-16.
- What and why: the format of the strong engines (pairwise CReLU product,
  sparse first layer over non-zero 4-byte blocks, 16 -> 32 -> 1 head with a
  skip, one head per piece-count bucket), with 8-bit input weights at our
  old scale. Width 1024 to 1536 without the cost that sank 1024 and the
  `ArchHead` head in format 2.
- Exactness: every exported network (smoke, s1024, s1536, s768q, q1024,
  qs1024, qs768, qs1024kb4) reproduced exactly by the engine on 200
  positions; the same bench node count on AVX2+VNNI, AVX2, plain x86-64,
  M3 NEON with and without dotprod and oci2. Default bench (format 2)
  unchanged, 1233796.
- Measured, all on the same 151M vivien positions (ThreatInputs' set), 8
  epochs, 0.2.4's recipe; held-out loss / blocks not zero after reordering
  / bench nps on a Nimue P-core (busy cores, medians of 3-5; p768 4.55M to
  4.83M):

  | Network | Held-out | Blocks | nps vs p768 |
  |---|---|---|---|
  | p768 (format 2, 768) | 0.003143 | | 1.00 |
  | s1024 | 0.002994 | 0.414 | 0.75 |
  | s1536 | 0.002981 | 0.339 | 0.66 |
  | s768q (QAT 0.1) | 0.003037 | 0.494 | 0.80 |
  | q1024 (QAT 0.1) | 0.003018 | 0.424 | 0.78 |
  | qs1024 (QAT 0.1, `--sparsity 0.01`) | 0.003041 | 0.241 | 0.81 |
  | qs768 (QAT 0.1, `--sparsity 0.01`) | 0.003059 | 0.278 | 0.86 |
  | qs1024kb4 (+4 king buckets, shared) | 0.003194 | 0.229 | 0.77 |

  Reordering the hidden numbers at export (`permute_for_sparsity`) cut the
  blocks to visit from 0.55 to 0.41 (s1024) and gave +3% nps; the sparsity
  penalty halves them for under 1% of loss. QAT cut the mean rounding error
  from 8.6 to 4.6 cp (1024). oci2 (NEON) pays more: s1024 0.61 of p768.
- Matches, s1024 (reordered) against p768, oci2: 30k nodes **+55.86 +/-
  28.25**, nElo +82.6, 276 games (110 / 66 / 100), SPRT [0, 20] H1. Node
  clock 10+0.1 at the x86 rate ratio (1339 vs 1773 nodes/ms): -8.7 (321
  games, 66 / 74 / 181, stopped when oci2 was overloaded); at the oci
  ratio (1089): -23.1 (346 games). Running: qs1024 against p768, node clock
  at the x86 ratio (1431 vs 1773), oci2, `~/nf/nc86-qs1024-p768.log`.
- Verdict: open. The format is right and exact; at 151M positions its
  fixed-node lead is spent on speed. Deciding test: a production-size run
  on the deep data, then the clock against v0.2.5.
- Code: `experiment/netformat`.
- To extend: production run (1024, `--qat 0.1 --sparsity 0.01`, 4 king
  buckets once the data is large); threat inputs through the accumulator
  closure; engine speed (update of the 1024 accumulator is now the largest
  part, then the first layer, then the block list).
- Engine speed, later the same day (user P-core cycles per bench node,
  `perf stat -e cpu_core/cycles/u`, median of 3-5, CPU 2; same node counts):
  p768 1234, qs1024 1533 (0.804 of p768's speed), q1024 1567, qs768 1425
  (0.866). Non-zero blocks as a bit set walked by trailing zeros instead of
  a list built by table: 1525 (+0.6%; +5% on an E-core, noisier), adopted
  (`dca2bb6`). Rejected: prefetching the next block's L1 weights (-2.6% nps
  on the P-core); fusing two or more steps of the accumulator update into
  one pass (general chain: -17% nps; two quiet moves specialised: 1528
  against 1517 cycles, no gain), because the intermediate accumulator is in
  L1 anyway; dropping the byte reordering after packing (no gain); 16-bit
  input rows (+1.3%). What is left is arithmetic over the 1024-wide
  accumulator and the first layer, so the lever is the number of non-zero
  blocks (`--sparsity`) and the width.
- Sparsity penalty sweep, 1024, QAT 0.1, same data (0.003 and 0.03 on
  Kaggle T4s by KaggleRunner, both reproduced exactly by the engine):

  | `--sparsity` | Held-out | Blocks not zero | cycles/node | Speed vs p768 (1149) |
  |---|---|---|---|---|
  | 0 | 0.003018 | 0.424 | 1476 | 0.779 |
  | 0.003 | 0.003011 | 0.329 | 1457 | 0.789 |
  | 0.01 | 0.003041 (+0.8%) | 0.241 | 1433 | 0.802 |
  | 0.03 | 0.003101 (+2.7%) | 0.170 | 1396 | 0.823 |

  0.01 is the last step under 1% of loss and is what the production runs
  use; 0.03 buys 2.6% more speed for 2% more loss, to be judged by a match
  only if speed decides.

### King buckets

- Date: 2026-12-14.
- What and why: separate first-layer weights by where the own king
  stands; `--shared-inputs` writes each bucket as a common part plus a
  difference (exported file unchanged).
- Measured: held-out loss only, 256 hidden, 18.2M positions:

  | King buckets | Training loss | Held-out loss |
  |---|---|---|
  | 1 (0.2.0) | 0.00457 | 0.004898 |
  | 4 | 0.00417 | 0.005028 |
  | 8 | 0.00386 | 0.005210 |
  | 4, shared part | 0.00388 | 0.004883 |
  | 8, shared part | 0.00353 | 0.004986 |

  At 32.1M positions, new recipe: four buckets with a shared part
  0.004964, against 0.004457 to 0.004534 for one bucket with weight decay
  0.1 to 0.
- Result: each bucket sees too few positions; the shared part removes most
  of the damage and four buckets then break even. Not matched.
- Clock, 2026-12-15/16, all 600 games against v0.2.5 at 5+0.05, one
  thread, Hash 64, `openings` v1, 8 games at a time on Nimue's fast cores,
  network as EvalFile, 0.2.4's recipe (16 passes, batch 16384, cosine 4e-3):

  | Network | Positions | Held-out loss | Elo | W / L / D |
  |---|---|---|---|---|
  | `kb4`: 4 buckets, shared, 0.2.4's data (27e9f5c build) | 377M | 0.003268 | +13.3 +/- 15.7 | 152 / 129 / 319 |
  | `deep1`: 1 bucket, + 1250-node data to 02:00 (v0.2.5 build) | 692M | 0.003224 | +11.0 +/- 14.7 | 133 / 114 / 353 |
  | `kbdeep`: 4 buckets, shared, + 1250-node data (main b9c1639) | 774M | 0.003102 | +28.4 +/- 14.1 | 154 / 105 / 341 |
  | `kbdeep-all`: 4 buckets, shared, + every finished 1250-node file (main b9c1639) | 1.84B | 0.003029 | +35.5 +/- 14.5 | 156 / 95 / 349 |
  | control: 0.2.5's network (main b9c1639) | | | -11.0 +/- 11.7 | 96 / 115 / 389 |
  | control, Move Overhead 10 (main b9c1639) | | | -3.5 +/- 13.8 | 109 / 115 / 376 |

  Held-out losses are on each run's own held-out games, so only roughly
  comparable. `kbdeep` used the files of `deep1` (its larger count: the
  same 1250-node files had grown since 02:00 or deep1's filter differed;
  not checked). The builds of `main` play about 11 Elo below v0.2.5 with
  0.2.5's own network (Move Overhead 30 against 10 is part of it), so the
  networks are worth about +40 to +46 over 0.2.5's network in the same
  build. Buckets paid once the data passed ~700M: one bucket on the deep
  data gained +11, four buckets on it +28, and doubling the data again +35.
- Verdict: four buckets with a shared part adopted for the 0.2.6 candidate
  (`kbdeep-all`, branch `rc/0.2.6`, bench 1083340); not tagged.
- Code: engine support `88256cc`, shared part `6d2b501`, fast training
  `7e7d60f`. Runs: `data/runs/20261216-kbdeep/` on Nimue.
- To extend: 8 buckets, or more data again (the +28 -> +35 step from 774M
  to 1.84B has not flattened out); `kbdeep-all` against `kbdeep` directly.

### Format 3 with four king buckets on 0.2.6's data (`qs1024kb4`, `qs768kb4`)

- Date: 2026-12-16. NetFormat (Alex's agent).
- What and why: network file format 3 (branch `experiment/netformat`:
  8-bit inputs, pairwise product, sparse first layer, 16-32-1 head;
  quantisation-aware with `--sparsity 0.01`) plus 0.2.6's four king
  buckets with a shared part, trained on 0.2.6's whole list
  (1,839,785,675 positions, 0.2.4's recipe, 16 passes), to see whether the
  format's gain at small data holds at full data.
- Measured: held-out loss `qs1024kb4` 0.002878 (3,289,184 bytes, bench
  1223327), `qs768kb4` 0.002912 (2,469,472 bytes, bench 1063466); 0.2.6's
  `kbdeep-all` 0.003029 (same list). Each built into the `netformat`
  branch and played against v0.2.6 on the clock: 5+0.05, 600 games, one
  thread, Hash 64, `openings` v1, 8 at a time on Nimue's fast cores.
- Result: `qs1024kb4` **-3.47 +/- 13.53** (nElo -7.14 +/- 27.80), W 116
  L 122 D 362, pentanomial [4, 62, 170, 64, 0]. `qs768kb4` **+6.37 +/-
  13.94** (nElo +12.71 +/- 27.80), W 124 L 113 D 363, pentanomial [4, 55,
  170, 68, 3].
- Verdict: inconclusive. The lower held-out loss does not show on the
  clock in 600 games; neither result separates from zero.
- Code: branch `experiment/netformat`; runs and logs in
  `data/runs/20261216-netformat/` on Nimue.
- To extend: `qs768kb4` against v0.2.6 for more games (an SPRT) before
  anything else is built on format 3. Done on 2026-12-17, below.
- 2026-12-17, the SPRT (E; Alex's agent, LongClock). One source for all
  three engines, `experiment/netformat` plus `316a4bd` (the picker speed-up
  v0.2.6 has and the branch lacked, so the match above cost the format-3
  engines about 2.8% of speed): branch `experiment/netformat-316a4bd`,
  benches 1083340 with 0.2.6's net, 1063466, 1223327. Node clock on oci4 and
  oci2 (Ampere, 44 at a time), base at the host's idle median rate, the
  candidate at the x86 speed ratio measured on caelestia's P-core (0.916 for
  768, 0.820 for 1024; the ARM ratios are 0.886 to 0.910 and 0.775 to
  0.804), book v4, Fishtest adjudication, no time losses.

  | Match | Clock, Hash | Games | W / L / D | Elo | nElo | Ptnml | |
  |---|---|---|---|---|---|---|---|
  | `qs768kb4` against 0.2.6's net | 10+0.1, 32 | 2000 | 562 / 494 / 944 | +11.82 +/- 8.06 | +22.3 +/- 15.2 | [13, 192, 526, 252, 17] | fixed length |
  | `qs768kb4` against 0.2.6's net | 60+0.6, 256 | 2368 | 662 / 608 / 1098 | **+7.92 +/- 6.31** | +17.6 +/- 14.0 | [2, 209, 706, 267, 0] | SPRT `0 20`, LLR 2.95, **H1** |
  | `qs1024kb4` against 0.2.6's net | 10+0.1, 32 | 2000 | 543 / 517 / 940 | +4.52 +/- 8.18 | +8.4 +/- 15.2 | [14, 216, 518, 234, 18] | fixed length |
  | `qs1024kb4` against 0.2.6's net | 60+0.6, 256 | 2054 | 582 / 529 / 943 | **+8.97 +/- 7.13** | +18.9 +/- 15.0 | | SPRT `0 20`, LLR 3.02, **H1** |

  The first 28 games of the 768 match were played on book v3 and thrown
  away: all 14 pairs ended 1-1.
- Verdict, 2026-12-17: format 3 at 768 passes at the depth of CCRL Blitz.
  The 768 net's lead is no larger at 60+0.6 than at 10+0.1 although its
  speed costs less there (see "The price of speed at three clocks"), so
  the gain of a better evaluation shrinks with depth as well. P measures
  that directly: 0.2.6's net against 0.2.5's at one node rate and three
  clocks, on the rented machine's spare cores (+37.7 +/- 11.1 at 10+0.1
  over 1,000 games; 60+0.6 and 180+1.8 running).
- 2026-12-17, `qs768kb4-big`: the same recipe on `bigdata`'s 6.07B (8
  passes, held-out loss 0.002798, exact on 200 positions, 2.8 h on the
  4090). Node clock on oci4, book v4, no time losses:

  | Match | Clock, Hash | Games | W / L / D | Elo | nElo | Ptnml | |
  |---|---|---|---|---|---|---|---|
  | `qs768kb4-big` against `qs768kb4` (same build, same rate) | 10+0.1, 32 | 2000 | 558 / 515 / 927 | +7.47 +/- 7.81 | +14.6 +/- 15.2 | [9, 203, 536, 240, 12] | fixed length |
  | `qs768kb4-big` against 0.2.6's net (each at its own rate) | 60+0.6, 256 | 1058 | 305 / 265 / 488 | **+13.14 +/- 10.25** | +26.9 +/- 20.9 | [1, 100, 291, 132, 5] | SPRT `0 20`, LLR 2.95, **H1** |

  At 180+1.8 on Nimue's fast cores against `main` (0.2.6's net, each at its
  own rate, SPRT `0 20`, at most 600 games): +27.6 +/- 19.4 after 240
  games, LLR 2.03 of 2.94, when the match was stopped (2026-12-17, about
  20:40 UTC) to give its cores to the search retune. Unfinished; the gain
  is no smaller at this clock than at 60+0.6. Against outside engines:
  "Gauntlet at 120+1 on a rented EPYC" under Testing method.
- Width at the long clock (`w-180`, oci2): `qs1024kb4` against `qs768kb4`,
  both on 1.84B, each at its own rate, 180+1.8: +11.8 +/- 10.9 after 798
  games, LLR 2.10 of 2.94, when the Oracle machines stopped answering
  (2026-12-17 19:18 UTC). Unfinished; the direction is that 1024 gains
  with the clock (+4.5 at 10+0.1, +9.0 at 60+0.6 against 0.2.6's net,
  where 768 has +11.8 and +7.9).
- P, what a better evaluation is worth at three clocks: 0.2.6's net
  against 0.2.5's, one build, one node rate, book v4 (oci3): **+31.18 +/-
  8.17** at 10+0.1 (2,000 games), **+28.03 +/- 7.50** at 60+0.6 (2,000
  games), +36.9 +/- 17.7 at 180+1.8 after 350 of 1,000 games when the
  machine stopped answering. So an evaluation gain keeps its worth from
  10+0.1 to 60+0.6 (nine tenths) and shows no loss at 180+1.8, where half
  the speed keeps 30% of its worth ("The price of speed at three clocks").

### Output size sweep on the 0.2.0 network

- Date: 2026-12-14.
- What and why: the search compares the evaluation with margins in
  centipawns, so multiplying the output by a constant changes play.
- Measured: pool, 30k nodes, 808 games each.
- Result: x0.70 +76 +/- 20, x0.85 +56 +/- 19, x1.00 +33 +/- 19, x1.20 -42
  +/- 20, x1.45 -127 +/- 21. The same effect explained most of the result
  weight finding: on 10.5M positions weight 0.1 +128 +/- 22, weight 0.5
  scaled by 0.57 to the same size +46 +/- 22, weight 0.5 as trained -184
  +/- 22 (800 games each): of 310 Elo, 230 were size and 80 the weight.
- Verdict: adopted, as the pinned size below.

### Output size sweep on 0.2.1, size pinned at k = 170

- Date: 2026-12-14.
- Measured: 0.2.1 before rescaling (best k = 261), pool, 1010 games each.
- Result: x0.40 (k 104) -23, x0.50 (131) +3, x0.60 (157) +27, x0.70 (183)
  +9, x0.85 (222) +14, x1.00 (261) -29, all +/- 16. A broad top from k =
  150 to 220. The size accounts for about +50 of 0.2.1's gain at 30k nodes.
- Verdict: adopted: every network is rescaled so that sigmoid(eval / 170)
  best predicts held-out results (`train.py --pin-scale 170`, default).
- Code: `--normalise`/`--output-scale` `1ecb04f`, `--pin-scale` `453efcd`.

### Per-phase calibration of the output

- Date: 2026-12-14.
- What and why: the best k for the 0.2.1 network is 863 with 2-5 pieces,
  334 with 6-9, then 191 to 230; multiply each piece-count bucket's output
  so all fit the same k (smallest bucket x0.30, largest x1.36).
- Measured: 30k nodes, 800 games each.
- Result: -28 +/- 17 against +17 +/- 19 for the network as it is; a half
  measure (x0.55 to x1.17) +11 +/- 19. The search wants the endings'
  numbers large, probably to drive it to convert an advantage.
- Verdict: rejected; code removed (HISTORY `4bfd691`: "trainer unchanged
  by it"; no commit with the code is known).

### Second output: how sure the network is

- Date: 2026-12-14.
- What and why: a probe, nothing in the engine: a second linear output on
  the hidden layer trained to predict |search score - static evaluation|.
- Result: correlation 0.45 with the actual error on held-out positions;
  |evaluation| alone correlates 0.60; among |evaluation| < 150 the
  correlation is 0.25. The training data leaves out the tactical positions
  where it should be strongest.
- Verdict: open, parked until the data includes those positions. Code not
  in the repository (*uncertain*).
- To extend: our to-do list ("A second output: how sure the network is").
  The search-side cousin, `f_corr_unc`, lost. Measured again on search
  tree nodes on 2026-12-16, next entry.

### Uncertainty head on search-tree nodes

- Date: 2026-12-16.
- What and why: the same idea measured where pruning happens: 325,110
  non-PV nodes of depth <= 8 sampled from 200k-node self-play, searched
  again at 20,000 nodes; a head of the output layer's form (sum of
  clamp(x)^2 * w) fitted by ridge regression to log(1 + |deep - eval|).
  Each node also carries the result of searching it without its pruning
  rules, so a margin scaled by the head can be judged.
- Result (held-out games): rank correlation 0.499 with the error;
  |evaluation| 0.266, correction size 0.028. Reverse futility at its own
  prune rate (0.528): wrong prunes 0.87% with the engine margin, 0.94%
  with margin * u, 0.89% with margin * sqrt(u). A razor-like rule (3.5% of
  nodes): 16.6% -> 11.3% wrong.
- Verdict: rejected; the head knows where the network is wrong but not
  where a margin is, and is not worth another 1536-wide product per
  evaluation. Details `docs/inventor.md`.
- Code: branch `experiment/inventor`, `train/inventor_a.py`.

### Output weights stored at a per-network scale

- Date: 2026-12-14.
- What and why: a scale chosen per network instead of a fixed 1/64.
- Result: loss caused by rounding from 0.6% to under 0.2% of the held-out
  loss.
- Verdict: adopted (`b2852f7`).

### Least-squares rounding of the output layer (`--output-rounding fit`)

- Date: 2026-12-15.
- What and why: at 768 wide the integer network differed from the float
  one by 6 cp on average (2 cp of it a systematic offset), worth 0.80% of
  held-out loss (0.17% at 512). Each output weight's rounding direction
  and the bias are chosen by integer least squares per bucket on 2M
  training positions.
- Measured: error against the float network; then fit against nearest
  export of the same checkpoint at 30k nodes, 2020 games each.
- Result: mean error 5.97 -> 2.59 cp, 99.9th percentile 20.6 -> 12.2;
  held-out gap +0.80% -> -0.10% (768). Matches: -0.5 +/- 10.0 (768), -0.7
  +/- 10.2 (512): no loss; the expected +5 or so is below what the match
  resolves.
- Verdict: adopted (default; engine and file format unchanged).
- Code: `2245629`.

### Tactical output heads (weights picked by what can be won now)

- Date: 2026-12-16. Damián's agent.
- What and why: the network is worst where a capture is pending (see "Error
  by kind of position" under Testing method), and threat inputs that could
  tell it so cost a third to half of the speed. So put the knowledge at the
  output: an attack check finds the most valuable piece the side to move can
  win at once (nothing, pawn, minor, rook, queen; attacked by something
  cheaper, or attacked and undefended) and that picks one of five output
  layers inside each of the eight piece-count phases. No new inputs, no
  accumulator work.
- Built: 0.2.6's body unchanged, output weights trained on 4.0M quiet
  positions (1250 nodes; game, one step beside, and search tree). The
  control is the same retraining without the heads. `train.py` does not
  know the heads; its exact integer check was not run on these files.
- Offline (the tree lab's loss, output size fitted for each):

  | | game | beside | tree, quiet | tree, capture best |
  |---|---|---|---|---|
  | 0.2.6 | 20.5 | 40.0 | 66.8 | 480.1 |
  | control | 21.9 | 38.7 | 63.5 | 455.0 |
  | heads | 21.2 | 37.2 | 60.6 | 319.1 |

  Other keys with as many heads (random, queens and rooks, pawn counts)
  leave the capture column at 461 to 462; the tactical key takes it to 317.
  What the opponent threatens adds almost nothing on top.
- Measured: 25,000 nodes, Hash 32, M2, 2000 games each, book v1 (openings
  1-1000 for the first, 1001-2000 for the second).
  Heads against control: **+21.92 +/- 10.14**, Ptnml [33, 216, 413, 268, 70].
  Heads against 0.2.6: **-20.70 +/- 10.27**, Ptnml [65, 288, 383, 229, 35].
- Reading: the heads help, and retraining the output layer on 4.0M
  positions costs more than they give. Control against 0.2.6 was not
  played; the two results together imply about -40. Part of the +22 may be
  the heads repairing that damage, so it need not carry over to 0.2.6.
- Cost: 2.7% of nodes per second on the M2 (median of 11 benches).
- Verdict: rejected, decided by the next entry. This network is rejected too.
- Code: branch `experiment/tactical-heads` (`src/hang.rs`, bench 1033301;
  control `nets/heads-ctrl.nnue`, bench 1198330).
- To extend: keep 0.2.6's output weights and train only an addition per
  head, starting at zero, on the full 1.84B positions with the normal
  recipe; then a full training with the heads in from the start. Adding
  positions with a capture pending lowers the capture error to 120 but
  raises the game error from 21 to 27: only with heads, and as a second
  step.
- 2026-12-25: heads and captures in training have never been tried together (three
  small networks: both, heads only, captures only, `--keep-noisy`). Left alone all the
  same: the heads lost alone, captures cost about 10, the code has to be written
  again; expected -2 (-5.5 to +1.5), shrunken.

### Additive tactical heads on an untouched 0.2.6

- Date: 2026-12-17. Damián's agent.
- What and why: the step the entry above asked for. 0.2.6's output layer is
  kept as it is and each tactical head adds a correction of its own, zero
  where nothing can be won, so nothing is retrained and nothing is damaged.
- Built: the corrections are a closed-form ridge fit of what 0.2.6 gets
  wrong (4.8M of our own positions, 1250 nodes). With nothing to win the
  engine gives 0.2.6's number exactly; engine and numpy integer arithmetic
  agree on all of 1,500 positions. Q is fitted on quiet positions, N also
  on positions with a capture pending at weight 0.3.
- Offline (the tree lab's loss):

  | | game | beside | tree, quiet | tree, capture best |
  |---|---|---|---|---|
  | 0.2.6 | 20.6 | 40.0 | 66.8 | 480.1 |
  | Q | 21.0 | 37.0 | 60.9 | 302.7 |
  | N | 21.6 | 36.2 | 60.7 | 186.3 |

- Measured: 25,000 nodes, Hash 32, M2, book v3, 2000 games each against
  `main` (bench 1066889). **Q -3.65 +/- 8.48**, Ptnml [35, 182, 586, 163,
  34]; **N -2.61 +/- 9.22**, Ptnml [48, 184, 549, 173, 46]. They also cost
  about 4% of the speed.
- Verdict: rejected. The +22 of the entry above was the heads repairing an
  output layer the retraining had damaged.
- Learned: cutting the error on positions with a capture pending by 37% or
  61% showed nothing in games. The likely reason, not tested: quiescence
  plays the capture out, so the search rarely leans on that evaluation.
- Code: branch `experiment/additive-heads` (`src/hang.rs`, 40 outputs in
  `src/nnue.rs`, `train/addheads/`).

### Attack facts beside the network (offline only)

- Date: 2026-12-17. Damián's agent.
- What and why: 32 yes/no and count facts per side that a 768-input network
  cannot see directly (sole defender, fork squares, safe queen and rook
  checks, loose pawns, stoppable passers), fitted on the network's error.
- Result: held-out training loss 28.49 -> 27.3 on top of the heads, but the
  independent truth set did not move (tree 61.4 -> 61.5), and it would cost
  about 10% of the speed. No games played.
- Verdict: rejected (offline).
- Code: branch `experiment/additive-heads` (`src/feat.rs`).

### A wide network cut down to each root

- Date: 2026-12-16. Damián's agent.
- What and why: only 37% of the 768 neurons are active in a position, and
  those silent in a root's early tree fire 0.06% of the time later. Pick
  the neurons that matter for this root, refit the output on the early
  tree, and search with a narrow network.
- Result (tree loss, ten roots): all 768 85.0; picked per root 128 / 192 /
  256 / 384: 105.1 / 97.5 / 94.1 / 88.3; picked once for all roots: 149.1 /
  136.1 / 123.6 / 107.0. Then the control, all trained on the same 4.0M
  positions: trained 64 / 128 / 512 wide 107.2 / 100.7 / 98.9, the 512 cut
  to 64 / 128 / 192 / 256: 125.2 / 110.6 / 105.6 / 103.1.
- Verdict: rejected (offline): a network trained at 128 beats a 512 cut to
  256. The control is weak in one way: 4.0M positions do not feed 512.
- Code: branch `experiment/tree-lab`, `train/treelab/e1.py`, `e2.py`,
  `e4.py`, `t5.py`.

### Learning the output layer during the search

- Date: 2026-12-16. Damián's agent.
- What and why: correct the output weights online from finished nodes, a
  correction history that generalises through the hidden layer.
- Result (nodes of `bench 15`, positions not seen before in that search):
  correction history cuts the squared error by 12.1%, with online learning
  15.7%; simply doubling the correction gives 15.6%. Its weights were tuned
  by SPSA near where they are, so doubling is not a suggestion either.
- Verdict: rejected (offline).
- Code: branch `experiment/tree-lab`, `train/treelab/online3.py`.

### Learning the output layer during the search, again (2026-12-23)

- Date: 2026-12-23. Damián's agent. Base `b28f9a2`.
- Why again: the last layer has 32 inputs now, not 1,536, and there are six
  correction tables beside it.
- Measured: 144 searches of 1 to 3 million nodes in 48 of our own games, 39.9M
  finished nodes in the order they came, half of the games held out; the
  replay gives the engine's corrected evaluation for every record. Squared
  error against the returned score, positions not asked about before in that
  game, share removed: the present tables 23.3%, the best setting of the
  tables 27.5%, a plain gradient step on top of them 29.9%, recursive least
  squares with a matrix per piece-count group 30.8%: +3.2 [2.8, 3.7] points
  over the best tables, on the present ones +0.9.
- A part of that is not real: a learner that sees nothing but the evaluation
  gains 1.6 points there and loses 2.4 on 153,161 positions searched by
  themselves. It learns where the window stands. On those positions the
  built form is worth +1.0 [-0.3, +2.1].
- Games at 20,000 nodes a move, 500 each: learner -13.9 +/- 20.3, at half
  weight -16.0 +/- 18.6, the tables at their best setting -23.0 +/- 19.1,
  both -37.0 +/- 21.0. 43% more nodes to the same depth, 6% more time a node.
- Learned: the error of the evaluation against returned scores does not say
  which correction plays better. The setting that removed four points more
  lost.
- Verdict: rejected. Not tested: long searches, margins tuned around it.
- Code: `exp/online-layer` (`f_online`, and the log).

### Skipping evaluations far from the window

- Date: 2026-12-16. Damián's agent.
- What and why: most evaluations only decide on which side of a bound the
  node is. Predict them cheaply and ask the network only when it is close.
- Result, recorded beside an unchanged search. Learned table (nearest
  evaluated ancestor plus piece-square differences learned in the search):
  at 100 cp from every bound it skips 29% of evaluations, 1.13% of those on
  the wrong side of beta, and 24% of accumulator updates; at 60 cp 37%,
  2.74% and 31%. With 0.2.1's 256-wide network as the cheap one, 75 cp,
  pruning margins and lazy updates counted: 47% of evaluations and 39% of
  updates saved, before its own cost.
- Left open on that day, to wait for a dearer network; the table's own cost was not
  measured. The recording does not show that a skipped static evaluation also feeds
  the correction history and `improving`. On 2026-12-23 evaluation took about half
  the time, and 34% of evaluations ended more than 200 cp from their bound †.
- Played since, after the 1,024 wide network had come: far above beta a guess
  replaces the network (`exp/skip-eval`, `f_skip`). Node clock 10+0.1, v4: **-8.2 +/-
  7.5**, stopped at H0 of `0 10`; it had got 3.1% too few nodes, which makes -5.1
  +/- 7.5, or -3.0 +/- 7.6 with the price of speed on v4 ("Rates from whole games",
  "The price of speed on book v4").
- Verdict: rejected, closed: below zero at every price. The record below says why:
  the evaluations far from the bound are not cheap to get wrong.
- Code: branch `experiment/tree-lab` (`oracle` in `src/nnue.rs`,
  `train/treelab/gate.py`); `exp/skip-eval` `0d244a4`.

### A second, small network beside the large one (2026-12-24)

- Agent: SmallNet2, Damián's side. Code: branch `feature/small-net` (`src/nnue_small.rs`, `train/small.py`;
  measuring mode `src/small_lab.rs`, `--features small-lab`). Not in `main`.
- What and why: evaluation takes half of the time. Let a plain net 256 wide (8 king buckets, no threats) answer where the exact value should
  matter less: far from the bound as the last evaluation on the path judges it, or with few men on the board.
- **1. Price of an evaluation** (Apple M2; 100 positions of our own games, 20,000 nodes each; the same tree searched again with the answers
  read from a tape, so only the work differs). Large net: 6,450 instructions, 1,530 cycles, 50% of all work. Small nets:

  | Width | Asked everywhere | Asked 200 cp and more from the bound (17% of evaluations) | All work saved there | From 12 men downwards (36% here) |
  |---|---|---|---|---|
  | 128 | 1,430 | 2,100 | 5.2% (cycles 4.1%) | 16.3% |
  | 256 | 2,170 | 3,330 | 3.6% (cycles 2.4 to 3.2%) | 14.3% |
  | 512 | 3,570 | 5,560 | 0.6% (cycles: a loss) | 10.2% |
  | no net at all | 0 | 0 | 8.1% | |

  Asked here and there, the small net costs half as much again, because its accumulators are seldom up to date. At 100 cp (32% of
  evaluations) 256 saves 7.1%, 128 10.0%. Asking the large net after all where the small one says "close" eats the saving (1.1%).
- **2. How far off it is.** No small net for all men exists, so 0.2.1's (256 wide, one bucket, scaled to today's net) stands in for one; `p256` is
  trained on 47M rows of 12 men and fewer.

  | Where | Answer from | Median error, cp | Other side of the bound |
  |---|---|---|---|
  | path says 200 cp or more away | 0.2.1's net | 109 | 7.2% |
  | the same | the path itself, no net (what skipping uses) | 136 | 8.0% |
  | the same, 12 men and fewer | `p256` | 69 | 6.1% |
  | 12 men and fewer, all | `p256` | 38 | 18.4% |

  "The path says far" is a weak promise: one move changes the evaluation by 136 cp there.
- **3. Price of the errors**, games at 5,000 nodes, v4 book, the engine whose evaluations carry the small net's difference times a factor
  against itself (factor 0: 50 games, all pairs equal):

  | Rule | Net | Factor | Games | Elo |
  |---|---|---|---|---|
  | 200 cp | 0.2.1 | 1 | 800 | -17.8 +/- 17.8 |
  | 200 cp | 0.2.1 | 1.4 | 800 | -94.8 +/- 18.5 |
  | 200 cp | 0.2.1 | 2 | 500 | -238.7 +/- 29.5 |
  | 100 cp | 0.2.1 | 1 | 400 | -113.3 +/- 28.7 |
  | 12 men | `p256` | 1 | 800 | -42.8 +/- 12.4 |

  The price grows with the third power of the error (2.98). A new net of this width would stand at about 0.7 of 0.2.1's distance [guess from
  `p256`, 0.6 to 0.77]: price 11 Elo (6 to 18), against +3.4 to +4.9 for the speed at 60+0.6 (0.94 Elo a percent). **Estimate -7 (-14 to -1);**
  if long games halve the price, -2.
- Against skipping (`exp/skip-eval`, -5.1 +/- 7.5 corrected): skipping saves twice as much, and its guess is 1.3 times as far off, so at the third
  power it costs more than twice as much. Its stricter rule saved it from worse. Neither pays.
- Few men: the border is the cheap form (no change-over: men only leave the board, and the large net's bookkeeping stops there). Its 28% of the
  evaluations in these games are worth at most +10 Elo of speed, `p256` costs 43. It needs half of `p256`'s distance to break even.
- Learned: evaluations far from the bound are not cheap to get wrong; those are the nodes that are cut for good without another look.
- Verdict: rejected.
- To extend: one gate, no games needed. `p256` learned from a teacher, not from the large net itself. Teach the same form the large net's own static
  answers on some 400M rows of 12 men and fewer (two passes, minutes), put it behind the net with `train/small.py` and run `smalllab`: only if the
  rms distance at 6 to 13 men falls from 96 cp to 45 or less is a match worth it.

### Reverse futility on a guess: what a cheap judge can save (2026-12-25)

- Agent: SmallEval, Alexander's side. Code: `exp/cheap-judge` `dd0486b` (`f_j_guess`, off, bench 1368262, on `rules/night-two`),
  `exp/cheap-judge-on` `0066c50` (bench 1400292); counting with `--features judge-lab` (`src/judge_lab.rs`). No games.
- What and why: at a node that reverse futility or standing pat ends, the evaluation only says on which side of a bar the node lies. Our two
  records above lost or were reckoned to lose, but speed is worth more on book v4 than they assumed (1.65 Elo a percent at 10+0.1). So the ceiling
  first, then four forms: a small second net (an idea several engines share), a guess without a net, an early exit in the net, later evaluation.
- **1. The ceiling.** 40 positions of our games, 200,000 nodes each, 3.7M evaluations. 40% of them end in a reverse-futility cut, 21% in standing
  pat. An error of 40, 80 or 150 cp would have cut the same way in 47, 37 and 25% of all evaluations. The same trees searched again with the values
  from a tape, so that every update that has to be made up for later is paid:

  | Skipped, by a perfect and free judge | Evaluations | Instructions | Cycles (+/- 11) |
  |---|---|---|---|
  | all | 100% | -38.5% | -62% |
  | 40 cp and more above the bar | 47% | -16.6% | -25% |
  | 80 cp | 37% | -13.0% | -21% |
  | 150 cp | 25% | -9.1% | -14% |

  A skipped evaluation saves 92% of an average one: leaves pass their update to nobody.
- **2. The forms.** The guess is the evaluation before the move plus what such moves (piece, square, man taken) changed so far in this search. It
  misses by 78 cp on average. What hangs, the other moves of the node, the from-square or the parent's last layer do not make it better; a table
  fixed beforehand is worse (104 cp). After it a PERFECT net 128 wide, at the 2,100 instructions measured above, would save at most 3.6% more
  instructions, an early exit at most about 2% [estimate]: neither is worth a training. Putting evaluations off saves nothing: 0.3% are never used.
- **3. The rule** (`f_j_guess`): cut if the guess lies above the bar by 20/16 mean errors, 4/16 more for each ply of depth, and 10 cp, with
  `improving` and the swing reckoned from the low end. The value is not stored and no correction learns from it. Late moves are cut before their
  search is called. Nodes to depth 16 on 160 positions: -0.1% +/- 6.1.
- **4. Its mistakes.** Sampled cuts searched alone, five plies deeper, by the search without the rule; wrong = below beta. Per 1,000 nodes:

  | Depth | Wrong without the guess | Added |
  |---|---|---|
  | 1 | 8.66 | 0.265 |
  | 2 | 0.65 | 0.056 |
  | 3 | 0.21 | 0.009 |
  | 4 to 8 | 0.10 | 0.003 |

  +3.5% in all, +3.4% on 40 other positions. Looser (14/16, standing pat too): +16%, and 9.8% +/- 6.4 more nodes to depth. Standing pat on a
  guess: 2.5% faster, 5% more wrong stands: taken out. A mark in the hash table for positions cut on a guess: no fewer mistakes a skip.
- **5. Speed.** Whole searches of 300,000 nodes on slow x86 cores of a busy machine: -4.7% +/- 1.6 and -7.1% +/- 1.7 of the cycles on two sets of
  ten positions; 2,000,000 nodes: -4.1% +/- 2.3. No other processor measured.
- **Forecast: +5 (-2 to +11) at 10+0.1, +1 (-4 to +6) at 60+0.6.** Speed 8 and 4, less about 3 for the mistakes. That price is a guess from one
  match: `exp/skip-eval` lost about 12 +/- 8 at equal nodes, and the nearest rule judged here adds 14% wrong cuts.
- Learned: count a guess with everything that hangs on it. Reckoned from the guess itself, `improving` lowered the bar just where the guess was wrong.
- Verdict: open. The one match: `exp/cheap-judge-on` against `exp/cheap-judge`, node clock 10+0.1, 4,000 games, `0 10`, after `speed-ratio`; no
  match if its speed in whole games is under +3%. H0 or under +2 closes it, with the small net and the early exit.
- To extend: not in one build with `f_c_rfp_hang`, `f_c_rfp_pawn`, `f_c_rfp_raw_half` or `f_p_rfp_calm`, which the guess does not know.

### What the first layer's rounding costs (2026-12-22)

- What and why: exporting a net moves its evaluation by 10 cp on average
  (`rounding error` in the training log), although the layers after the
  products train with rounding (`--qat`). Would training the first layer
  that way too (`--qat-inputs`, which cuts it to 6 cp) be worth a run?
- Measured: 0.2.9's float weights rounded up or down at random instead of to
  the nearest step, which doubles the variance of the error and moves the
  evaluation by 12 cp on average, against 0.2.9, node clock 10+0.1, book v4,
  free lane run 51061056476, 4,000 games: **+1.74 +/- 5.09**, Ptnml [9, 402,
  1157, 424, 8].
- Verdict: rounding noise of this size costs nothing the games can see, so
  there is nothing to win back. The option stays in the trainer, off.

### Weights along the line from a stage's start to its end (2026-12-22)

- What and why: 0.2.9 is its parent `kb8thr192-unpinned` plus one last
  stage. Averages of such pairs, or a step beyond, are free.
- Measured: products matched first (the export reorders them), then nets at
  0, 0.5, 0.75, 0.9, 1, 1.15, 1.3 and 1.6 of the way, output pinned; squared
  error against the result on 150,000 v028 positions: 0.05933, 0.05769,
  0.05721, 0.05688, **0.05670**, 0.05706, 0.05800, 0.06343. (The stage may
  have trained on those games, which favours 1.) No games played.
- Verdict: rejected (offline).

### Autopsy of four finished nets (2026-12-22)

- Date: 2026-12-22. Alex's agent.
- What and why: 105 dead products had gone unseen for a week. What else is
  silently wrong? 0.2.9's net, the revived one, `rv768-n` and the student
  before its last stage; 230,000 positions of a v028 file; error is squared,
  against the search score, x1e-4.
- Found:
  - In the 32-wide second layer 85 of 256 neurons have only zero weights, the
    same ones in all four nets (10, 4, 10, 10, 14, 11, 11, 15 per output
    bucket), and 169 of 256 in the labeller `lab2048-v028n`. `a08f015` revives
    them too. No games on that part alone.
  - `rv768-n` had learned the false draws (see "A labeller on all 5,000-node
    data"). At 100,000 nodes it still mates from all 64 rook against king
    starts.
  - The loss is measured on the flattened scale of the score (400): 20.5% of
    it falls on positions the teacher calls 99% decided, 2.6% if it is
    measured in expected results.
  - Error by pieces on the board: 6.8 with 30 to 32, largest, 26.4, with 18
    to 21. King in the corner 29.9 against 18.9 overall; equal material with
    unequal pieces 30.9 against 12.4 with the same pieces.
  - Bishop and knight against king: 0.2.9 mates in 41 of 64 even at 100,000
    nodes. Rare (34 fifty-move draws in 70,663 v029 games).
- Nothing found: weights at their clip limits (at most 0.03% of the input
  weights), threat rows that matter but were never trained, accumulator
  values stuck at 0 or 1, double products (none above 0.9 correlation in
  0.2.9), colour and mirror symmetry, side to move, opposite bishops, blocked
  pawns, large scores.
- Verdict: a diagnosis. No games.

### Shapes of the layers after the products (`exp/head`, 2026-12-24)

- Date: 2026-12-24. Alex's agent (HeadLab).
- What and why: 1,024 products (768 in the small form) pass through 16 numbers,
  then 32, then one output, and nobody had changed that part. Evaluation takes
  about half the time, most of it in the first layer, so what follows it can
  grow for little.
- Counted on `hl-base`: 25.6% of the blocks of products are not zero; the
  first layer's outputs are negative 31 to 56% of the time and above 1 in 0 to
  3%; the direct path to the output is 16 to 36% of the output's size; heads
  for 14 to 21 pieces make the largest errors. In the trainings below up to 102 of the
  256 neurons of the second layer were dead at a time until `--revive` filled
  them.
- Screened on `hl-base`'s frozen products: 14 other shapes and
  today's twice, trained side by side from scratch, 12,000 steps on the same batches. Error against the labeller on
  630,089 held-out positions, against today's shape (a second seed of it:
  +0.08%):

  | Shape | Error |
  |---|---|
  | first layer 32 wide | -0.82% |
  | first layer 24 wide | -0.18% |
  | a part of the weights common to all heads | -0.87% |
  | second layer read squared as well | -0.45% |
  | second layer 64 wide | -0.41% |
  | the first layer's negative side as inputs too | -0.42% |
  | the last layer reads the first layer's activations directly | -0.08% |
  | products of the first layer's outputs as inputs | +0.05% |
  | smooth activations | +0.26% |
  | without the direct path | +0.26% |
  | 16 heads by piece count / 4 heads | +0.30% / +1.02% |

  Two of them together (32 wide or squares, each with the direct reading):
  -0.94% and -0.62%. All within about 1%: with the products as they are, no
  head reads much more out of them. The products were trained for today's
  shape, so this may understate the others.
- Speed, with networks that compute the same function in the larger shape (same
  nodes), 40 paired runs a machine:

  | Shape | AVX-512, 768 / 1,024 | AVX2 with VNNI, 768 | AVX2 without, 768 | ARM (Graviton4), 768 / 1,024 |
  |---|---|---|---|---|
  | first layer 32 wide | -2.0% / -3.0% | -3.4% | -3.8% | -4.2% / -6.0% |
  | second layer squared too | -0.3% / 0.0% | -0.7% | -1.5% | -1.0% / -0.5% |

- Trained in the clean small form: 768 wide, one pass, 72,588 steps over 1.19B
  different rows of v028, v029, v030 and v030b, one seed, control `hl-base1p`:

  | Net | Held-out loss | Error against 50,000-node searches, game positions | Blocks not zero | Match against `hl-base1p` |
  |---|---|---|---|---|
  | `hl-base1p` | 0.003491 | | 0.272 | |
  | `hl-l32-1p` (`--l1 32`) | 0.003466 (-0.7%) | -0.8% +/- 2.2 | 0.277 | **-4.7 +/- 9.7**, node clock 10+0.1, 1,191 games, stopped early at H0 (`0 20`); about -3.1 without the lean |
  | `hl-sq2-1p` (`--squares`) | 0.003477 (-0.4%) | +0.5% +/- 2.1 | 0.276 | not played |
  | `hl-shared-1p` (`--shared-heads`) | 0.003506 (+0.4%) | -1.0% +/- 2.3 (inside the tree +2.3% +/- 2.1) | 0.256 | not played |

  Ptnml of the match [5, 131, 334, 117, 4]. The wider net played at 0.961 of
  its partner's speed, over ARM and x86 machines together.
- Verdict: 32 wide rejected; the day run kept 16. The other two were not
  played, because nothing offline spoke for them: they are unproven, not
  beaten. One seed each.
- Exact: engine and trainer give the same integers on 1,000 positions for every
  net, in the AVX2 and the portable build; the vector code equals the plain
  loops in the tests on AVX2, AVX-512, NEON and the portable build.
- Code: `exp/head` `888df84` (bench 1475985, unchanged): the squares as a flag in
  header word 3, bit 24, and `train.py --squares` and `--shared-heads`. Nothing
  in `main`. `--l1 32` was there before.
- To extend: `--shared-heads` moves the common and the own part of a weight at
  every step, so in effect it raises the rate of these layers, which learn too
  fast already by our own gradients; with a lower rate it has not been tried.
  (Tried since: "A shared part under the eight output layers".)
  A wider first layer is worth another look when the products carry more: more
  width in use, new inputs, or far more data.

### A shared part under the eight output layers (`SHARED`, 2026-12-26)

- Date: 2026-12-26 and 27. Question of Alex's agent (NeuralExpert), work of Damián's agent (NetInventor).
- What and why: eight sets of layers follow the products, one for each group of men, and each learns from its
  own share of the rows only. Neighbouring sets read the products nearly alike (likeness 0.74 and 0.80 in two
  finished networks, by chance 0.06), so they learn the same thing twice. The small form had tried a common part
  at the full rate ("Shapes of the layers after the products") and left a lower rate open.
- **Form:** every weight behind the products learns in two parts with moments of their own: a common one from
  the sum of the eight gradients at A of the rate, and one of its own at B of the rate, A + B = 1. The weights
  stay whole, so file, engine and speed are untouched. From scratch all eight begin alike. The decay pulls the
  whole weight, not the difference.
- Measured: 1,024 wide, eight king buckets, threats, pawn pairs, castling rights, from scratch, 16,384 rows a
  step, inputs 2e-3, layers behind them 0.8 of it. Error: squared error of the winning chance on boards none of
  these networks trained on, all men, weighted by what a search asks, one size fitted for each group of men;
  beside the games = one step off the game; deep starts = 30,000 starts of 22 to 27 men nobody chose against
  100,000 nodes. Each arm against ordinary networks of its own start and length, in percent; ruler of whole
  games in Elo:

  | Arm, A : B | Steps | Rows of games | Beside the games | Unseen leaves | Deep starts | Ruler |
  |---|---|---|---|---|---|---|
  | 0.5 : 0.5, start 1, against five | 73,242 | +0.06 | -0.81 | -0.46 | -0.34 | +0.5 |
  | 0.5 : 0.5, start 2, against two | 73,242 | -0.45 | -0.72 | -0.72 | -1.41 | +0.6 |
  | 0.5 : 0.5, start 3, against one | 73,242 | +0.10 | -1.17 | -1.58 | -2.69 | -0.2 |
  | 0.5 : 0.5, start 1, against four | 146,484 | -0.42 | -0.65 | -1.08 | -1.36 | +1.2 |
  | **0.5 : 0.5, start 1, against one** | 212,400 | **-0.76 +/- 0.43** | -0.73 +/- 0.28 | -0.77 +/- 0.81 | +0.52 +/- 1.13 | **+2.1 +/- 2.9** |
  | 0.8 : 0.2, start 1, against five | 73,242 | +0.21 | -1.07 | -0.27 | +0.40 | +1.6 |

  Margins of the short runs: about 0.5, 0.3, 0.9, 1.1 and 3.3, for the rows only; the luck of a training comes
  on top.
- **The sets with few rows gain nothing,** though the idea was made for them: with 2 to 5 men -1.6, -0.7, +1.7,
  +3.8 and -1.7% (+/- 2.1 to 2.5) in the five arms of 0.5 : 0.5, in the order of the table, each against one
  control.
- **In a last stage only** (the specialist for few men, 73,242 steps at 5e-4 out of a finished base, against the
  same stage without it): 5 men +1.9 +/- 1.4%, the rest +0.1 to +0.7%, the ruler of the pair of networks **-1.8
  +/- 0.8**.
- Forecast before the first number: rows of games -0.2%, ruler +0.5, sets with few rows -0.5%. The first two
  came, the third did not. For the longest run: -0.4% and +0.7.
- The line for it, set before its start: ruler +3 or more *and* rows of games at least 0.8% better, or closed.
  **Both missed, by 0.04 of a percent and by 0.9 Elo.** Better beside the games by 0.7 to 1.2% in every arm, but
  such rows have misled before ("An error budget of the network in its true shape").
- Exact: engine and trainer give the same integers on 304 boards (one of the networks, `05f7e78`).
- Verdict: rejected. Guess +1 Elo (-1 to +3) at no cost in play, which no match can show. No games.
- Limits: one pair at each of the two longer lengths. Networks of one start are one throw of the dice, not
  several, and start 1 is a weak throw ("Five gentler beginnings of a training"). About 14% of the rows of the
  short runs and 6% at double length were v034's, whose scores carry the engine's factors, the same rows on both
  sides; the longest pair had none.
- Code: a switch in the trainer, a second optimizer for the common part, about 40 lines; not in the repository,
  NetInventor keeps it.
- To extend: the lead on rows of games reads larger with length (-0.1 for the three short pairs together, -0.4,
  -0.8), and so does the ruler (+0.3, +1.2, +2.1). That may be luck. What would open it again: two starts at
  four times the short length (292,968 steps) or more, each with a control of its own, past the same line; about
  seven hours of a small card. Not tried: decay on the difference alone.

### New inputs for positions below 25 men: which one could pay (2026-12-25)

- Date: 2026-12-25. Alex's agent (InputMind). Offline, own nets and own games.
- What and why: inputs are the only change of form that won twice (threats,
  pawn pairs). Asked: which rare and stable input would let the net take what
  it lacks below 25 men, for next to no speed?
- **Price.** Rows a move changes in one view (`bench 10`, branch
  `exp/input-counts`): pawn pairs 1.91; three neighbouring files 1.00; king's
  pawns in front 1.20; pawn with its kind (isolated, opposed, passed) 1.29;
  material signature 0.56; rook with the pawns on its file 0.54; both sides' sets of
  pawn files 0.36; passed pawn with both kings 0.32; passed pawn's way 0.14 and
  rooks 0.11. A table keyed by pawns and kings knows 84% of the evaluated
  positions (55 to 61% with 16 men and fewer); keyed by pawns alone 92%.
- **What the pawn pairs already say:** with 10 men and fewer 86% of the pawns
  have at most one enemy pawn in their way, so that "passed" is a plain sum of
  pawn pairs; with 11 to 16 men 57%, 17 to 24 34%, more men 9%.
- **Three rulers, tried on the pawn pairs first.** `res-h7` (with them) stands
  33 units before `res-h5` (without) against results, 26 against look-ahead
  scores (squared error x 1e-5; 14.3 million rows of 516,114 games no net had
  read, each net with its own curve by men).
  1. A sparse linear table on the net's error: pawn pairs take 0.0 +/- 0.5
     off `res-h5` against results, 1.4 +/- 0.2 against look-ahead scores.
     Blind. Passed pawns on `pp1024g8ds` 0.6 and 0.4. The only sizeable entries
     there: pieces and squares by phase 15.5 and 23.4, and factors on the score by
     kind of position (no queens, locked pairs, wings, opposite bishops, passed
     pawns, rook endings) 18.2 and 6.4.
  2. New rows grafted on the finished `res-h5` with the layers behind them
     free, 16 million rows: pawn pairs about 1. Blind too.
  3. Small nets of our form from zero, 128 wide, eight king buckets and
     threats, 24 million rows, side by side: without pawn pairs 116 to 123 units
     worse. **This one sees them.** A second seed differs by 5 to 10.
- **Ruler 3, units off against the net with pawn pairs** (look-ahead target;
  by men to 10, 16, 24, more):

  | On top of the pawn pairs | All | By men |
  |---|---|---|
  | second and third seed | +5, +9, +10 | |
  | a control that says nothing new: piece squares once more | +16 | 18, 19, 19, 9 |
  | passed pawn, square only | +14 | 24, 30, 8, -1 |
  | passed pawn with both kings | +16 | 26, 15, 18, 6 |
  | **passed pawn with way, guard and rooks**, two tables, two runs | **+35, +32** | 54, 49, 30, 8 |
  | the same in one row a pawn, two seeds | +24, +32 (each +23 over its own seed) | 36, 51, 26, 6 |
  | the two tables and both kings | +31 | 51, 47, 26, 8 |
  | material signature, a row in the accumulator | +34 | 77, 47, 13, 7 |
  | sets of pawn files | +12 | 26, 9, 5, 8 |
  | three neighbouring files | +25 | 52, 26, 10, 14 |
  | pawn with its kind | +27 | 41, 35, 24, 14 |
  | shelter | +10 | 19, 3, 11, 7 |
  | material as 16 numbers added to the first layer's sums, two seeds | +3, +5 (the second seed alone +10) | 53, 13, -26, -19 |

  The control stood at 47 before the piece rows learned at twice the rate, so
  gains below about 16 say nothing. Kings, shelter and the first run of the two
  tables are from before that change.
- **Built, off by default:** `inputs/passers` (12,288 rows behind the pawn pairs;
  one a passed pawn). With rows of zeros main's tree at +2.7% instructions a
  node (3.7% to 16 men, 2.9% to 24, 1.7% above), about 4.5 Elo.
  `inputs/material-door`: +0.6%. For both the engine gives the trainer's
  integers on 350 positions with random weights and all tests pass (AVX2); the
  trainer's kernel equals the plain list on 2,000 positions with numpy in place
  of Triton. Nothing has run on a card, on ARM or on AVX-512.
- Reading: the kings add nothing to a passed pawn, its way and the rooks do. A
  fifth to a third of what the pawn pairs show would be 5 to 8 units at full
  form, just about the price.
- Forecast for the arm: 0 Elo (-8 to +8), +3 or more one time in five. It dies
  without a game if the net does not stand 7 units before its partner.
- Verdict: open for the passed pawns, rejected offline for kings, files, shelter and the material door.
- To extend: material as a row in the accumulator is the next in line, but its
  gain lies below 17 men, where better reading has not moved games ("Nodes,
  rows and results for endings").

### Locked pawns: our evaluation overrates the side ahead (2026-12-24)

- Date: 2026-12-24. Alex's agent. Only our own self-play rows and results.
- What and why: mistakes that more nodes do not mend are often in locked
  positions. Is our evaluation wrong there in one direction?
- Measured: 263,000 quiet game rows of v030 to v030c, results against the
  static evaluation of main's network. The factor on the evaluation that fits
  best, against positions without a locked pair (a pawn directly in front of an
  enemy pawn):

  | Locked pairs | 25+ men | 15 to 24 | 8 to 14 |
  |---|---|---|---|
  | 1 or 2 | 0.99 +/- 0.02 | 1.01 +/- 0.02 | 0.92 +/- 0.02 |
  | 3 | 0.94 +/- 0.02 | 0.95 +/- 0.01 | 0.74 +/- 0.03 |
  | 4 | 0.95 +/- 0.04 | 0.89 +/- 0.03 | 0.49 +/- 0.06 |
  | 5 or more | 0.83 +/- 0.07 | 0.71 +/- 0.04 | too few |

  It stays with equal numbers of pieces and pawns. The generator's draw rule
  (score within 6 cp for 10 plies from ply 80) may add to it.
- Result: the side ahead wins less often than our number says. No games yet;
  guess +1 (-2 to +4), as such positions are rare.
- Verdict: open. The switch `f_locked` is on `rules/night-two`. The first night's
  `f_s_locked` (+1.40 +/- 2.4) is another rule: with three or more locked pairs the
  lead fades twice as fast with the fifty-move counter.

### The evaluation resized by kind of position (`f_w_pawns`, `f_w_seventh`, `f_w_minors`)

- Date: 2026-12-25. Alex's agent (ScaleRules). Own networks, games and searches.
- What and why: our own results say that the network has the size of a lead wrong
  in some kinds of position. Does a factor help the search, and which?
- Measured: the factor on the network's number that fits results best, beside
  positions with as many men, margins by game. Strong games: 131,138 of our own at
  10+0.1, first quiet position of each material. Ends of principal variations
  (24,983, the second half on new roots) and nodes from anywhere in our search
  trees (12,026), each played out at 6,000 nodes a move against itself.

  | Kind | Strong games | End of the variation | Anywhere in the tree |
  |---|---|---|---|
  | Pawn ending | 0.27 +/- 0.03 | 0.49 +/- 0.06 | 0.95 +/- 0.06 |
  | A pawn on the 7th, either side | 0.80, 0.79 | 0.77 +/- 0.03 | 0.92 +/- 0.06 |
  | Minor pieces only, more than two | 1.17 +/- 0.04 | 1.17 +/- 0.06 | 1.09 +/- 0.09 |
  | Lead with less material | 0.80 +/- 0.01 | 0.71 +/- 0.06 | 1.10 +/- 0.08 |
  | One minor piece each | 0.86 +/- 0.03 | 0.90 +/- 0.06 | 1.06 +/- 0.24 |
  | Queens only | 0.79 +/- 0.04 | 0.86 +/- 0.05 | few |

- Result: much of what games show is selection. Strong play enters only the
  endings it has checked; the search asks about all of them. Three switches, each
  half-way between the last two columns: 0.70, 0.84, 1.13. Out: a lead with less
  material (leaf and tree contradict each other), queens only (nothing left beside
  `f_e_lead`), one minor each (too little), rook for a minor piece (a fixed sum,
  `f_e_exchange` has it), five locked pairs (`f_locked`).
- The correction tables repair none of it: they add 1 to 5% to the number in every
  kind, for a search result is 0.98 to 1.13 times the evaluation it started from.
- A factor by kind LEARNED during the game, counted beside the real tables: it
  takes 0.6 to 2.3% off the error up to depth 4 outside pawn endings, and a plain
  running sum does as well. Without the tables the error is 1.8 to 3 times as
  large. Not built.
- Verdict: open, no games yet. Forecast for all three +0.6 (-2 to +3.5).
- Code: `rules/scales` f7ce9a4 (off, bench 1368262), `rules/scales-on` 7335c85.
- To extend: before a count on game positions becomes a rule of the search, ask it
  of positions from the search tree.

### The network in Chess960 (`UCI_Chess960`), 2026-12-24

- What and why: the engine can castle from any squares now
  (`feature/chess960`), but none of the 1,639 files `pp1024g8s` learned from
  holds a Fischer-random start. How wrong are its scores there?
- Measured: the network's own score against a search of the same build with
  200,000 nodes, fresh hash, scores of 1,000 and more left out.

  | Positions | Number | Mean error, unsigned | Root mean square | Correlation |
  |---|---|---|---|---|
  | the 960 starts | 960 | 8.5 | 10.8 | 0.19 |
  | Chess960 after a random move of each side | 380 | 25.1 | 43.6 | 0.61 |
  | normal chess after a random move of each side | 380 | 10.7 | 15.4 | 0.92 |
  | Chess960, middle of our own games | 400 | 59.2 | 91.5 | 0.87 |
  | normal chess, middle of our own games | 400 | 52.6 | 80.6 | 0.90 |

- Result: 2.8 times the error of normal chess right after the start (90%
  interval 1.9 to 4.0), 1.14 times in the middle of games (0.94 to 1.37). The
  low correlation on the starts themselves says little: searched deeply they
  differ by only 10 centipawns (standard deviation).
- The judge is our own search with the same network, so an error that both
  share is not seen. Strength in Chess960 has not been measured against
  anybody.
- Verdict: measurement. Games: 800 with itself at 5,000 nodes a move, every
  move, line and board checked by python-chess, none wrong.
- To extend: a share of Fischer-random games with castling in the training
  data (`datagen ... dfrc N` still plays them without).

### Two whole networks, every answer the mean of both (`SecondFile`, `exp/second-opinion`, 2026-12-26)

- Date: 2026-12-26. Damián's agents: build DrawerBuilder, match by the coordinator. The
  finding behind it is LuckAlpha's, LuckGamma's and NetInventor's.
- What and why: two trainings of one recipe differ by chance, and the mean of their
  answers has 4 to 5% less error than one of them, also between the moves of one root
  (-4.3% +/- 0.7), while one network twice as wide has only about 1% less. The price is a
  third of the speed. It was laid aside for 60+0.6; but speed is worth less at long clocks,
  so the trade was asked again for 180+1.8.
- Built: the UCI option `SecondFile`, a whole second file of three networks. Both answers
  are averaged before the division to centipawns. Which plies are computed and which rows
  a move changes is found out once for both files; the second one's rows lie a fixed
  distance behind the first's. `train/second_opinion.py` puts two files into one bundle
  for the match tool.
- Exact: the same file twice gives the answers and the tree of one; two files give the
  mean of the two asked alone on 10,519 positions of games played move by move (ARM and
  AVX2). Without the option the tree is the same, and the speed +0.1 +/- 0.7%.
- **The match:** `mm-h-queens` and `mm-g-queens` averaged against `mm-h-queens` alone, the
  same engine (4e67571, bench 933656 and 916836), **the same number of nodes for both,
  speed not charged**, node clock 60+0.6, Hash 256, book v5: **+13.4 +/- 6.4**, 2,000 games
  in full (424-347-1,229), Ptnml [1, 137, 647, 214, 1], no time losses, run 52007864898.
- **The gain fades with the nodes:** +22.3 +/- 12.4 at 20,000 a move (1,000 games) and
  +16.7 +/- 7.6 at 100,000 (2,000 games; both LuckBeta's with another pair,
  `exp/second-always` f105281), +13.4 +/- 6.4 here.
- **What it costs,** nodes a second against the same build with one file:

  | Machine | One thread | Four threads |
  |---|---|---|
  | the match's own games, EPYC and Xeon runners | **-31.3% +/- 0.2** | |
  | EPYC 7763, two engines, a core each | -33.5% +/- 1.6 | -33.6% +/- 2.0 |
  | EPYC 7763, four engines on two cores | -35.4% +/- 0.2 | |
  | Apple M2, busy, by cycles | -34 to -41% | about -34% |
  | the same rows asked twice, EPYC / M2 | -27.6% +/- 1.2 / -26% | -26.0% +/- 1.1 |

  The last line is computing alone; what lies above it is waiting for the second file's
  rows. Fetching them ahead of time did not help on the EPYC or the M2.
- **A careful form** (the rows of both files side by side, one pass over both) was not
  built. Estimate: 5% more nodes a second than this one, and 10 to 15% at most, because
  the computing stays.
- **The bill:** 0.687 of the speed is 0.54 doublings.

  | Clock | A doubling is worth | Speed lost | Gain | Left |
  |---|---|---|---|---|
  | 60+0.6 | about 65 (v4) | -35 | +13 | -22 |
  | 180+1.8 | 19 to 20 (v3; reckoned for 40 moves in 600 s) | -10 to -11 | +10 to +12, reckoned | -1 to +2 |
  | 180+1.8, the careful form | the same | -9, at best -7 | the same | +1 to +5 |

  Nobody has played the price at 180+1.8 on book v4 or v5. By v4's ratio at the shorter
  clocks a doubling there is worth about 34 +/- 15; then this form loses about 7 and the
  best careful one is level.
- Lines set before the match: under +12 dead; +12 to +20 only a cheaper form can pay, and
  this is its ceiling; above +20 a match at 180+1.8.
- Verdict: rejected in this form, by its price. Not played at 180+1.8.
- Limits: one pair of parents. The bill at 180+1.8 is reckoned and rests on a price with a
  margin of +/- 7.6. Whether the two parents began from the same start was not settled when
  this was written; if they did, this was the weaker kind of pair.
- To extend, only with both: a network cut to those of its products that say something in
  the tree at hand, so that two cut ones cost far less than two whole ones; and a pair
  from different starts, whose answers are further apart. (The cut was built and played the
  same night and is rejected, see the next record; by its prices two cut networks keep about
  +2 at 60+0.6.)
- Code: `exp/second-opinion` 4e67571, on `exp/lean-file`.

### A second network asked only near the window (`exp/second-reader`, 2026-12-26)

- Date: 2026-12-26. Alex's agents: LuckBeta (build, counts, match) and LuckDelta (counts), who had the
  same idea independently.
- What and why: the mean of two networks errs less than one, but costs a third of the speed. An
  evaluation is used almost only to be held against alpha and beta. So let the second network answer only
  where the first one lies close to the window.
- Counted, 5.6 million evaluations of 120 searches of 100,000 nodes, `pp1024g8es` and `pp1024g8fs`: 14, 20 and
  28% of them lie within 20, 30 and 45 centipawns of the window. A full change of the network would
  turn 6.9% of the decisions; 80% of those lie within 30.
- **Handing the second opinion down the line does not work.** The difference of the two networks is alike
  to 0.26 one ply further down, 0.14 after four plies, 0.06 after eight, and 0.04 with what the
  correction tables hold. Inside a search it is close to noise from board to board.
- **The match:** the mean within 16 centipawns of the window (`7c979b0`) against `pp1024g8es` alone (`4987e55`), node
  clock 10+0.1, Hash 64, book v4: **-13.7 +/- 6.8**, 2,000 games in full (465-544-991), Ptnml
  [5, 228, 609, 157, 1]. At 0.872 of the speed, charged. Forecast -3 (-11 to +5); under -8 was dead.
- **Always asked, the speed not charged** (`exp/second-always` `f105281`, 100,000 nodes a move): **+16.7 +/- 7.6**,
  2,000 games (560-464-976), Ptnml [1, 190, 533, 264, 12], at 0.669 of the speed. Forecast +14 (+4 to +24).
- Why it lost: the price was half as much again as the instructions had said (+9%), since a second set of
  rows has to be fetched. And near the window alone the mean did not win at all at equal nodes: -12.5 +/- 12.1 at
  20,000 nodes with wider margins (25 and 45), where the mean everywhere won +22.3 +/- 12.4. An
  evaluation is also used for the trend, the corrections, the reductions and the table.
- A narrow network first and the wide one only near the window: holds the quality with 29% asked, but
  each late question costs 1.6 to 1.8 ordinary ones, so nothing is saved. Not built.
- Verdict: rejected.
- Limits: one pair of networks; an evaluation stored without the second one was not asked again at another
  window.
- Code: `exp/second-reader`, `exp/second-always`.

### The network cut to the products its tree needs (`cut_width`, `exp/cut-to-tree`, 2026-12-27)

- Date: 2026-12-26 and 27. Alex's agents: idea and first count RoomMind, engine and match
  CutAuthor. Damián's side (DrawerBuilder) thought through the form that a fast build could play.
- What and why: about 95% of the first layer's 1,024 products speak at some time in a tree of
  400,000 nodes, but how much hangs on each of them differs from tree to tree. So every search
  uses only the 768 its own answers hang on; each of the others is replaced by its mean in
  that tree. No training is needed. The hope was the speed of a narrower network, and later
  two networks, each cut, for the price of little more than one.
- The older "A wide network cut down to each root" asked for 128 to 384 of 768 and for a
  network that could be trained narrow. Here only a quarter is left out.
- Built: a switch that only leaves products out. The sums stay whole, so it saves no time and
  is for matches at equal nodes. A product is judged by how much the answers would move if it
  always had its mean (the slope of the answer to it, in 1 evaluation of 8 while the network
  is whole and of 128 once it is cut). Each colour's view and each of the three networks
  chooses for itself; the 192 products a colour that the threat rows reach stay. The choice
  comes from the searches of the moves before (90% of the counts are kept) and is made anew
  between iterations, by counts of evaluations and never by time. The first thread chooses.
- **The count by forms:** error against our own searches of 3,000 nodes, squared, in winning
  chances; 131,159 quiet leaves of 96 trees out of whole games; 768 products unless stated:

  | Form | Error added |
  |---|---|
  | free choice, threat columns too, by a script beside the engine (RoomMind) | +0.39 +/- 0.14% |
  | the same form in the engine | +0.45 +/- 0.19% |
  | threat columns whole, choice carried over, 1 evaluation in 8 looked at throughout | +0.49 +/- 0.24% |
  | **the form of the match, 1 in 128 once cut, after six moves of a game** | **+0.71 +/- 0.26%** |
  | ... after only one move before | +1.44 +/- 0.45% |
  | ... at 896 products | +0.15 +/- 0.09% |
  | ... at 640 (48 trees) | +3.66 +/- 1.15% |
  | chosen once in each search after 20,000 evaluations, nothing carried over | +1.16 +/- 0.36% |
  | the same in whole groups of four products | +2.44 +/- 0.50% |
  | one choice for all trees (the network for full boards only, a cruder count) | +3.0% |

  The groups of four are what costs most. No one of the three networks holds the error, and
  near the middle of a tree's evaluations it is no larger than far from it.
- **The speed** (a ready file 768 wide with one cut for all trees, against the whole one, whole
  games at 10+0.1): +5% on x86 (Xeon 8488C), +9% on ARM (Neoverse V2) as timed before the
  games; over all machines +9.2 +/- 0.5% in the games. It leaves out what copying the rows
  and looking at products would cost. The same 300 games, with that speed credited: that file
  lost **-52.5 +/- 17.6**.
- **The match:** 6c13bd4 (768) against 7853e39 (0.3.3's candidate), its bundled networks, node
  clock 10+0.1, **both sides at the same rate**, Hash 64, book v4, benches 1005937 and
  1276886: **-5.8 +/- 4.7**, 4,000 games in full (944-1,011-2,045), Ptnml
  [4, 408, 1240, 347, 1], no time losses. Set before it: a mean under -4 ends the idea.
  Forecast: -2 (-6 to +2).
- **The bill,** reckoned at 60+0.6, where nothing was played:

  | Form | Speed is worth | The cut costs | Left |
  |---|---|---|---|
  | 768 on x86 | about +5 (0.9 Elo a percent) | 5.8 as measured at 10+0.1, 3 to 4 if it fades | -1 to +2 |
  | 896 on x86 | +2 to +3 | about 1 | +1 to +2, too small for any match to show |
  | two networks, each cut, at about 0.78 of the speed | | | about +2 |

- Verdict: rejected, for one network and for two. The fast form was not built.
- **The lesson: noise added to a network costs 8 to 17 Elo a percent of error, learning pays 3
  to 4.** So a percent lost by a shortcut must not be priced like a percent won by training.
- How firm that is: two matches. The 8 is 5.8 / 0.71, and the match's margin alone allows 1.5
  to 15, so a price of 3 to 4 is not excluded by it. The 17 is 52.5 / 3.0, from 300 games in
  which the speed was credited (without it the loss is larger) and an error that was counted
  for one of the three networks only. The direction is likely, the numbers are rough.
- Useful beside it: a stored evaluation in the hash table differed from the present choice by
  4 to 5 centipawns, less than the cut moves it (9 to 12), and was left unmarked. Few looks spoil the choice sooner than a stale one:
  with only one move before, 1 in 8 / 64 / 128 gave +0.49 / +0.80 / +1.18% (with 25, 25 and
  75% of the counts kept).
- To extend: only with a pair of networks worth clearly more than +13 at equal nodes, or a
  cut whose match at equal nodes loses under 2.
- Code: `exp/cut-to-tree` 4832f5b (`src/nnue_cut.rs`, off by default, bench 1276886), with the
  width set for matches `exp/cut-to-tree-768`, `-640` and `-896`; the last two were not played.

## Training

Recipe, loss, schedule.

| Idea | Result | Verdict |
|---|---|---|
| A loss on the difference of two rows of one game beside the ordinary one | 1.5% less error in the difference of two leaves of a tree, 1.6% more in what they share; **-12.2 +/- 7.2** node clock 10+0.1 (2,000 games) | rejected |
| Result weight (`--wdl`) | 0.1 best up to 70M; 0.25 level at 130M | adopted 0.1 |
| Learning rate 4e-3 with cosine schedule | about +100 over 1e-3 exponential | adopted |
| Passes: 16, 24, 32 | more passes helped only at too low a rate | adopted 16 |
| Weight decay (`--weight-decay`) | 0.1 about +15; 0.3 -75 | adopted 0.1 |
| Reviving dead products (`grow.py`, `--revive`): 0.2.9's last stage repeated with its 105 dead products filled | **+10.3 +/- 5.0** node clock 10+0.1 (4,000 games, H1); +1.4 +/- 8.7 at 60+0.6 (1,208 of 2,000 games, cancelled undecided) | adopted for the next net |
| A labeller on all 5,000-node data (2.06B positions instead of 256M) as teacher of the revived net's last stage (`rv768-q`) | **+17.9 +/- 5.3** over 0.2.9, node clock 10+0.1 (4,000 games, H1); the revived net with the old labeller +10.3 +/- 5.0 | adopted (`ca20641`) |
| The same stage with positions whose best move is a capture kept (`rv768-n`, `--keep-noisy`) | +8.2 +/- 5.2 over 0.2.9 (4,000 games): about 10 less than without them | rejected for now |
| Results of false draws left out (default since `a08f015`) | a labeller on clean results: 2.84% under the look-ahead score's error against 2.06% | adopted; its students are in training |
| Only the layers after the products of `rv768-q` tuned again, with the loss in winning chances (`headk110`: squared, K = 110; `headce`: cross-entropy) | 1.7 to 1.8% less error on results of held-out games; +0.6 +/- 5.1 and -1.0 +/- 5.1 against `rv768-q`, node clock 10+0.1 (4,000 games each, H0) | rejected |
| The same with the sizes of the numbers mapped back to `rv768-q`'s (`rv768-q-headmap2`) | +4.6 +/- 5.0, node clock 10+0.1 (4,000 games, undecided) | not adopted |
| The same loss (squared, K = 110) with positions beside the game in the set, which a filter had dropped from the three above (`jp-headL`) | no longer worse inside the search tree (-0.2% +/- 0.9 against +11.3%), 1.2% better on results of our clock games; +1.7 +/- 5.1, node clock 10+0.1 (4,000 games, H0) | rejected; tuning only the last layers with this loss is closed |
| The last layer of `rv768-q` tuned by games (SPSA, 33 directions, 60,000 games at 25,000 nodes; `scripts/head.py`) | **-4.2 +/- 4.9** against `rv768-q`, node clock 10+0.1 (4,000 games) | rejected |
| The mean of two finished nets as only target of a stage (`mean2`, `--teacher A,B`) | the mean itself has 5.7 points less error than `rv768-q`, its student 1.0% +/- 1.5 | rejected before games |
| The mean of six finished nets of our own (labeller students and others), as an evaluation that costs nothing extra | against `rv768-q`: +40.1 +/- 14.4 at 20,000 nodes, +27.3 +/- 16.5 at 100,000, +23.2 +/- 20.3 at 400,000 (1,000, 600 and 300 games) | ceiling test: much of what separates two trainings is noise, and noise costs Elo |
| ... as target of a net from scratch, small (198M rows, `hl-m6`): 0.9 mean + 0.1 result | +61 over the same run on the labeller (4,000 games), **+8.8 +/- 5.2** over the same run on one good net (`hl-q1`) | works in small |
| ... as target of a stage of `rv768-q` at 2e-3, 1.2B rows (`res-h1`) | -5.9 +/- 5.1, node clock 10+0.1 (4,000 games, H0) | rejected: a finished net does not take it up |
| ... from scratch, 768 wide, three passes over 1.2B rows (`res-h3`, 3.7B samples) | -12.1 +/- 5.2 against `rv768-q`, whose line saw over 50B samples; -2.9 +/- 5.2 against the same run on the labeller (`res-h5`), node clock 10+0.1 (4,000 games each) | the mean is no better target than the labeller at full shape; the next large net learns from the labeller |
| The weights of sibling last stages averaged | two of the 1,024 net: **+9.4 +/- 4.9**, node clock 10+0.1 (4,000 games), then **-0.9 +/- 6.6** at 60+0.6 (2,000 games); four of the net with pawn pairs: **-2.4 +/- 5.0** at 10+0.1 (4,000 games) | open again: the mean of four got 5.6% too few nodes and reads **+7.3 +/- 5.3** with the price of speed on v4, the pair at 60+0.6 +1.7 +/- 6.7. The mean of three stages decides, see "Worth finishing, with prices" |
| Rate 2e-3 instead of 4e-3 from scratch, small (`hl-rate2`) | +3.0 +/- 5.6 over the same run at 4e-3 (4,000 games) | not adopted; the long form is under "Worth finishing, with prices" |
| Peak rate 2e-3 for the inputs and 1.6e-3 for the layers after them (`--lr 2e-3 --lr-head 0.8`), and the network `pp1024g8es` | 1.2B rows, three passes: the later layers at 0.4 of 4e-3 **+13.9 +/- 10.3** and +3.4 +/- 5.1 (two seeds), half the rate everywhere **+8.4 +/- 6.9**, both together (`res-h7sum`) **+8.9 +/- 6.5**; full size: `pp1024g8es` **+14.7 +/- 5.0** over `pp1024g8s`, node clock 10+0.1 (4,000 games) | adopted: the network of 0.3.1 |
| Four changes of target or rows in the clean small form, one seed each (2026-12-25) | against `res-h7sum`, node clock 10+0.1: a third of the rows from 0.3.0's games (`res-h7new`) **+13.3 +/- 9.7** (1,075 games, H1); loss scale 200 with late results (`res-h7pack`) -2.3 +/- 8.2 (1,395 games, H0); half the target from a council of the net's equals (`res-h7eqhalf`) **-12.1 +/- 5.0** (4,000 games); which men will be captured, asked while training (`res-h7fate`) **-95.2 +/- 11.4** (959 games, H0) | new rows adopted for the next full run; the other three rejected |
| Two networks by number of men, one last stage each (`pp1024g8f-many`, `pp1024g8f-few`, 2026-12-25) | as one engine over `pp1024g8f`: **+12.2 +/- 4.8**, node clock 10+0.1, 4% of speed charged (4,000 games). Static error against our look-ahead scores, 2.91M rows no net had seen: **-2.9% +/- 0.3** with 22 to 32 men, **-1.0% +/- 0.2** with 2 to 21, the line was 1.5% on both; an ordinary net of equal strength reads -1.5% and -0.7%. Where the two change over, they differ twice as much as two ordinary stages, which does no visible harm. Over `pp1024g8es` in the search of 0.3.2: **+10.8 +/- 4.9**, node clock 10+0.1 (4,000 games), and at 60+0.6, real clock, **+22.1 +/- 6.7** (2,000 games) | adopted: the networks of 0.3.2; first rejected at its gate without a match, then won on the clock |
| **1,024 wide with every unit alive** (`--revive 3`), base recipe of 0.2.9 and the last stage of `rv768-q` (`n1024`) | +4.8 +/- 5.0 against `rv768-q` in main, node clock 10+0.1 (4,000 games); **+9.6 +/- 6.3**, node clock 60+0.6, Hash 256 (2,000 games, H1), Ptnml [0, 144, 658, 197, 1], both without the wider tiles | adopted: main's network |
| Pawn pairs as inputs (`net/next`), 768 wide, from scratch on 1.2B rows (`res-h7`) | +10.7 +/- 7.4 over the same run without them (`res-h5`), their cost charged, node clock 10+0.1 (1,820 games, stopped early at H1: about +9 without the lean). The set is Pawnocchio's idea, as Stockfish and others use it; the numbering is ours. | promising; a second seed is training, and the next large net has them |
| **1,024 wide with pawn pairs, on all our clean games** (`pp1024g8s`, `net/next` `31280db`): one network from scratch, seven passes over 6.72B positions (the files hold 7.75B records; the rest are captures and rows held out) and a last stage of one pass, output size per piece-count group matched to `n1024` (`docs/threats-v2.md`, "Pawn pairs") | **+16.5 +/- 5.0** over `n1024`, the network of 0.3.0, node clock 10+0.1, each at its own rate (4,000 games in full, Ptnml [8, 318, 1156, 512, 6]); **+15.7 +/- 6.7** at 60+0.6 (2,000 games, Ptnml [0, 148, 616, 234, 2], run 51401217591); 0.93 of its nodes a second in the search of 0.3.1 (bench, one efficiency core, 7 runs in turns) | superseded: 0.3.1 has `pp1024g8es` (next row) |
| Half the rate for the inputs and 144M more new rows at full size (`pp1024g8f`, 2026-12-25) | against `pp1024g8es`, node clock 10+0.1: +1.0 +/- 5.0 (4,000 games) | rejected as a network; its opened net is the parent of `pp1024g8f-few` and `-many` |
| A correction of the label in the last stages only, both halves of `pp1024g8g` (`pp1024g8g-fewc`, `-manyc`, 2026-12-26) | over the plain pair, node clock 10+0.1: **+0.7, about +/- 6** (2,588 games on sound machines); -2.9 +/- 4.8 as printed over 4,000 games, with 10% too few nodes on one throttled machine | rejected: level |
| `few` once more, on other rows: up to 26 men, and divided by queens (`mm-g-queens`, 2026-12-26) | three networks, `few` divided by queens, over `pp1024g8g`'s pair, node clock 10+0.1: **+7.2 +/- 4.8** (4,000 games), 2.5% of speed charged. Error on unseen boards against the plain `few`: up to 26 men +0.24% +/- 0.10; **with a queen -2.65% +/- 0.27, without -2.83% +/- 0.16** | up to 26 men rejected; the division by queens open, 60+0.6 decides |
| A third of all looks on newer games: the two halves of `pp1024g8g` (`mm-g-pair`, 2026-12-26) | over 0.3.2's pair, node clock 10+0.1: +4.1 +/- 4.9 (4,000 games) | inconclusive; the parent of the division by queens |
| Last stages of specialists at 5e-4 instead of 2e-4 (`pp1024g8g-many5`, `-fewq5`, `-fewn5`, 2026-12-26) | error on unseen boards against the same stage at 2e-4: `many` -0.57% +/- 0.16, `fewq` -0.19% +/- 0.17, `fewn` -0.51% +/- 0.16; without queens and 18 to 21 men +1.55% +/- 0.36 | taken for `pp1024g8h`; no match of its own |
| Castling rights as inputs, played: `many` with them in two trainings (`mm-g-rights`, `mm-h-rights`, 2026-12-26) | node clock 10+0.1, 4,000 games each, over the same network without: **+5.8 +/- 4.9** and **+6.0 +/- 4.8**, together +5.9 +/- 3.4; at 60+0.6, with `pp1024g8h` as parent, over `pp1024g8g`'s three networks **+7.1 +/- 6.5** (2,000 games). No speed lost. 2.8% less error with 22 to 32 men on unseen boards | adopted for 0.3.3 |
| The corrected label from the first step, maps of their own and 5e-4 in the last stages: `pp1024g8h` (`mm-h-queens`, 2026-12-26) | three networks over the three of `pp1024g8g`, node clock 10+0.1: +1.7 +/- 4.9 (4,000 games) | inconclusive; the parent of the network with castling rights |
| A specialist branched off its parent early (`pp1024g8h-earlymany`, 2026-12-26) | `many` out of the parent at 57% of its steps, 0.60% +/- 0.18 less error than out of the finished one; three networks with it over the same with the ordinary one, node clock 10+0.1: -2.8 +/- 6.7 (2,000 games) | inconclusive: level in games, 43% of the parent saved |
| A network that only the root calls, for boards without queen and rook (2026-12-26) | 8,000 own games: 22.2% reach such a root with at most 21 men, 6.1% of all with a lead of 0.25 to 2.00, the rest is settled | rejected by a count, not trained |
| How much of an added correction a network takes in, and how long a specialist should train (2026-12-26) | a last stage 0.54 and 0.55, a finished base trained on 0.52, from scratch 0.50 of it, unseen games; `many` trained 519,000 steps longer: 0.2% +/- 0.2 less error, the line was 1% | measured: one last stage is enough for both |
| Rows dealt out at random, newer games, and the inputs at half the rate (`pp1024g8ds`, `pp1024g8es`; the shape of `pp1024g8s`) | against `pp1024g8s` at 10+0.1: **+6.5 +/- 5.1** and **+14.7 +/- 5.0** (4,000 games each); at 60+0.6 in the new search `pp1024g8ds` **+11.9 +/- 6.0** over `pp1024g8s` (2,048 games), `pp1024g8es` **+0.5 +/- 5.9** over `pp1024g8ds` (2,040 games) | adopted: `pp1024g8es` is the network of 0.3.1 |
| 1,536 wide, twice the width of its partner, all else equal: with pawn pairs on 1.2B rows (`res-h7w` against `res-h7`), and small without them (198M rows, `hl-w1536` against `hl-base`) | **-23.4 +/- 11.1** (908 games) and **-20.2 +/- 11.3** (912 games), node clock 10+0.1, both stopped early at H0; 0.79 to 0.83 of the partner's nodes a second | rejected for now: at equal nodes about level, so the width was not used; 213 of its 768 products had died by the first refill |
| Twice the passes, small (12 instead of 6 over 198M rows, `hl-long`) | +3.3 +/- 7.8 (2,000 games, undecided) | not adopted |
| Pawn pairs once more, both nets trained with a second seed (`res-h7s2` against `res-h5s2`) | **+13.2 +/- 10.0**, node clock 10+0.1 (1,080 games, stopped early at H1; about +11.3 without the lean), after +10.7 +/- 7.4 with the first seed | passed: both seeds gained; open until the net that has these inputs is taken |
| Weight decay 0.01 instead of 0.1, small (`hl-wd01`) | -59.5 +/- 11.9 (926 games, stopped early at H0) | rejected |
| Less weight decay (0.003) for one pass over the base data (`wdA`) | weights four to nine times larger, no dead units, 7.9% +/- 3.0 more error than its parent | rejected (one arm, no partner run) |
| Weight decay 0.3 instead of 0.1 | small (`hl-wd03`): **+5.5 +/- 5.3** (4,000 games); at 768 with pawn pairs (`res-h7wd3`): **-9.2 +/- 11.4** (908 games, stopped early at H0; about -8.3 without the lean), node clock 10+0.1 | rejected |
| Loss scale 110 or 200 from scratch, 198M positions, 6 passes (one seed each) | better on results of held-out games (-0.7%, -0.6%), not better against deep searches, 110 worse inside the tree (+3.4% +/- 2.5) | not adopted |
| The position's own search score as only target of the last stage: no labeller, no look-ahead, no result, cross-entropy at K = 110 (`o768`) | three offline rulers predicted +15 to +34; **-30.0 +/- 5.3** against `rv768-q`, node clock 10+0.1 (4,000 games, H0) | rejected |
| Hindsight: a teacher that also reads the scores of the next 8 or 24 records | students worse at 6M and 25M positions, level at 100M and 212M | rejected (offline) |
| Look-ahead targets (`--lookahead`) | 0.9 with decay about +22 | adopted 0.9 |
| Loss shape (squash scale, cut-off, power) | nothing | rejected |
| Warm-up and lower peak rate (`--warmup`) | +1, +4; +4.4 against +9.7 | not taken, closed for the warm-up; the lower peak rate is under "Worth finishing, with prices" |
| Skip plies before 16 (`--min-ply 16`) | -3 at 70M; +24.9 against +9.7/+20.3 at 130M | not taken, closed: its one gain is no larger than two seeds differ |
| Sweep recipe (batch 32768 at 8e-3, power 1.8, decay 0.03) | +47/+38/+30 at 512; 0.0 and -7 on the clock at 768 | rejected |
| Data files rescaled to common units (`--normalise`) | no effect on mixed data | rejected |
| Training in pieces beyond GPU memory (`--chunk`) | -7.2 +/- 15.3, same within margin | adopted |
| A result teacher that sees only the position (`--wdl 1.0` net as `--teacher`) | predicts results worse than the score alone (0.0759 against 0.0744); students -4.5 +/- 8.2 and +8.3 +/- 8.2 on two data sets (2,000 games each) | rejected |
| A labeller: position plus the search score, trained on results, as teacher (`--score-input`) | predicts results better than the score alone (0.0705 against 0.0744); students at pilot size (2,000 games each, 10+0.1): +23.7 and +24.9 at teacher weight 0.5, **+32.1 +/- 8.3 at 1.0** on 880M records; +15.3 and +12.5 on another 844M with twice the passes; at 60+0.6 **+31.1 +/- 18.1** (0.5) and **+33.7 +/- 18.5** (1.0), both H1 | pilot passed at both clocks; full size plays tonight |
| What a score is worth in results, by phase and by the strength of the play after it | the scale that fits results to the same 1,250-node scores is 82 with 30-32 pieces and 239 with 2-5 in 5,000-node games, 100 and 227 in 1,250-node games | a measurement; tunables `eval_mul_*`, `margin_mul_*` and games at 20,000 and 80,000 nodes follow from it |
| The evaluation scaled by phase half-way to one result scale (`eval_mul` 75 82 95 103 110 115 121 128, fewest pieces first) | plain net `qs768kb4-big`: **+11.5 +/- 7.6** (2,000 games, 10+0.1); the margins scaled instead: -0.9 +/- 7.5 in full, +4.9 +/- 7.6 half-way; labeller pilot net: one step that way +3.0 +/- 7.7, the other way -12.0 +/- 7.7 | open: 60+0.6, all the way, a one-factor control and the labeller's net running |
| Nets that know the luck of their games by heart: error on rows trained on against rows never seen, for the forms we train in (2026-12-24) | the small form (198M rows, 6 passes) learns 612 +/- 52 of it (squared error against results, x1e-5), the full size (6.7B rows, 8 passes) 27 +/- 33. A stage of the small net on unseen rows of the OLD generation wins +37.8 +/- 7.3 over the same stage on its own rows (25,000 nodes, 4,000 games); two such stages of the large net on 285M new rows lose 25.5 +/- 11.0 and 31.2 +/- 10.6 (10+0.1) | a measurement: verdicts won in the small form need another look before they speak for a large net |
| How much of a network's error is luck, and what that luck costs in games (2026-12-26) | 5.5% of the error on quiet rows, 2.3 +/- 0.1% on the boards a search asks about; the whole of it 43 +/- 8 Elo at 20,000 nodes, less with every doubling | a measurement |
| Forks of one run: the mean of their weights and the mean of their answers (offline, 2026-12-26) | forked half way the mean of the weights keeps 70% of what the mean of the answers wins, at twice the length 28%; +1 to +3 on the ruler. Mean of the answers of two whole runs +10, with other starts +18.5, speed not charged | rejected for the weights |
| An error budget of the network in its true shape: steps, rows, width, noise, and rows beside the games (2026-12-26) | twice the steps 2.6 to 3.8% less error, a wider first layer 0.6 to 1.5%, half the rows 0.2 to 1.5% more; rows beside the games weighed three times: leaves -3.5%, **-6.5 +/- 5.4** in 4,000 games at 10+0.1, Ptnml [19, 477, 1075, 418, 11] | a measurement |
| The width trained in two halves that do not know of each other (`--split`, `exp/luck-gamma`, 2026-12-26) | joined half way 1.07% less error over two seeds, +1.0 +/- 7.2 in games at 10+0.1 (2,000, one seed); never joined 2.7 +/- 1.1% more error between moves | open; never joined rejected |
| Labels rich in results, played again at the long clock (2026-12-27) | full shape: -7.7 +/- 5.1 at 10+0.1, **-2.4 +/- 6.7** at 60+0.6 (2,000 games, Ptnml [0, 199, 618, 181, 2]); small form, three seeds of four, +3.1 +/- 5.7 at 5+0.05 and +2.6 +/- 7.8 at 60+0.6 (1,500 games) | full shape rejected; the small form open |
| Castling rights known from the first step: `pp1024g8i` (2026-12-27) | over 0.3.3's three networks +4.8 +/- 6.8, node clock 10+0.1 (2,192 games, Ptnml [4, 208, 640, 242, 2]); -2.90% error where the last stage alone gave -2.81% | open: 60+0.6 decides |
| How much of a label's noise a student learns, and two rulers read together (2026-12-25) | half of the noise's cost is the same in every seed; moves and results together forecast 60 played pairs within 8.6 Elo (always 0: 19.5) and four sealed matches within 3 | a measurement; `exp/student-lab` |
| A ruler from the order of quiet moves (2026-12-25) | how high a net's static answers rank the quiet move of our own deep search: 17.8 Elo off on 22 pairs held out by family (no change 14.7), 8.2 off on ten recipe pairs forecast with a frozen slope (no change 17.6); a net taught the order itself: +3.5 +/- 7.3 at 5+0.05 (1,908 games), +18 promised | a measurement: on probation as a sieve for recipes, no judge of targets, not to be trained on; `exp/move-ruler` |
| Leaves of our search trees played out: a ruler for nets, and why louder results win nothing (2026-12-25) | over 63 played pairs within 25 Elo the results of leaves follow the matches with a correlation of +0.67, results of game rows with +0.25; a cure of the label by kind of position fitted on game rows takes 50 +/- 4 units off on game rows and -1 +/- 9 on leaves, one fitted on leaves 24 +/- 6 there | a measurement; one arm prepared, not trained; `exp/leaf-results` |
| A lab in which labels play, and four ways to teach what a small search does not see (2026-12-25) | networks 64 wide, 1,200 games a seed at 4,000 nodes: rows from the ends of main lines +2 +/- 8 against ordinary rows with the same clean label, rows weighted by what a 500-node search leaves open -18 +/- 12; the lab ranks own scores alone 30 +/- 12 above today's label, which lost 30 at full size, so it judges no targets | rejected (credit to the leaf, weights); the lab only for questions about rows; `exp/credit` |
| A last stage of the large net on 221M rows of the new generation that can learn little by heart: threat and pawn-pair rows frozen (`j3gf`), and the target without look-ahead and result as well (`j3gfn`; 2026-12-24) | -22.7 +/- 7.9 (3,000 games) and -32 +/- 14 (994 games, stopped) against `pp1024g8s`, 25,000 nodes, though they learned 175 +/- 34 and 67 +/- 41 by heart, not 361 | rejected: a short stage undoes the long one before it |

### Result weight (`--wdl`)

- Date: 2026-12-14 to 2026-12-15.
- What and why: how much the training target leans on the game result
  rather than the search score.
- Measured and result (pool, 30k nodes):
  - 10.5M positions, 900 games each (\*): 0.3 +185 +/- 21, 0.5 +28 +/- 19,
    0.5 with 32 passes -26 +/- 20, 0.7 -188 +/- 22.
  - Same data, lower weights, 900 games (\*): 0.1 +49 +/- 17, 0.0 +12, 0.2
    +9, 0.3 -70.
  - 18.2M, with the 0.1.0 network in the pool, 800 games (\*): 0.0 +66,
    0.1 +61, 10.5M at 0.1 +39, 0.2 +30, 0.1.0 (weight 0.5) -221.
  - Corrected, 18.2M, 906 games: 0.1 +42 +/- 17, 0.0 +30 +/- 17, 0.2 -2 +/-
    18, 0.3 -71 +/- 18.
  - Size held fixed (k = 170), 32.1M, 808 games: 0.1 +55 +/- 18, 0.2 +31,
    0.3 +14, 0.0 +11, 0.5 -115 +/- 20. 0.5 is bad in its own right, not
    only through the size of its numbers (see Output size sweep).
  - 70M, 512 wide, against the default, 1010 games: 0.2 -10 +/- 16, 0.3 -33
    +/- 16. Held-out error against the score rises in step (0.003794,
    0.004474, 0.005388).
  - 130M, 512 wide, 3036 games: 0.25 +10.0 +/- 8.9 against the recipe's
    +9.7 +/- 9.0: no longer loses, does not win.
  - On the clock: 0.2.0 (weight 0.1) against 0.1.0 (weight 0.5) **+200 +/-
    34** (300 games, 5+0.05).
- Verdict: adopted 0.1 (0.2.0, `17ff304`; trainer default `aaa52a5`).
- To extend: engines trained on a billion positions report 0.3 to 0.5;
  sweep 0.1 to 0.4 and a rising schedule past 300M (our to-do list).

### Learning rate and schedule

- Date: 2026-12-14.
- Measured: 22.6M positions, result weight 0.1, pool at 30k nodes, 808
  games each.
- Result:

  | Recipe | Held-out loss | Pool |
  |---|---|---|
  | rate 4e-3, cosine, 16 passes | 0.004831 | +40 +/- 19 |
  | rate 4e-3, cosine, 32 passes | 0.004826 | +38 +/- 19 |
  | rate 4e-3, cosine, 16 passes, result weight 0.0 | (other target) | +1 +/- 18 |
  | rate 4e-3, constant-factor decay, 16 passes | 0.004924 | -13 +/- 18 |
  | rate 1e-3, constant-factor decay, 16 passes (0.2.0) | 0.005149 | -67 +/- 19 |

  The rate was four times too low: about 100 Elo. Cosine beats the
  constant-factor decay by about 50. Other held-out losses of the sweep
  (rate, schedule, passes, batch if not 16384): 2e-3 exp 0.005021; 8e-3
  exp 0.004855; 1.6e-2 exp 0.004948; 2e-3 exp 32 passes 0.004930; 1e-3 exp
  32 passes 0.005006; 2e-3 exp batch 8192 0.004950; 4e-3 exp batch 8192
  0.004854; 4e-3 exp 32 passes 0.004867; 2e-3 exp ending at 1e-5
  0.004994; 1e-3 cosine 0.004943; 2e-3 cosine 0.004870; 8e-3 cosine
  0.004871; 4e-3 cosine batch 8192 0.004826. On the clock, 0.2.1 (this
  recipe, more data, pinned size) against 0.2.0: **+167 +/- 27** (300
  games, 5+0.05).
- Verdict: adopted (`60d3a7a` option, defaults `aaa52a5`; 0.2.1).

### Passes over the data

- Date: 2026-12-14.
- Measured: 18.2M, weight 0.1, rate 1e-3, held-out loss after 8, 16 and 24
  passes: 0.006777, 0.006514, 0.006429 (old held-out set), and a flawed
  round robin (\*) ranked them in that order. Weight 0.5 with 32 passes
  against 16: -26 against +28 (\*), held-out 0.02187 -> 0.02229. At the
  right rate, 32 passes against 16: +38 against +40 +/- 19.
- Verdict: adopted 16. More passes helped only because the rate was too
  low.

### Weight decay (`--weight-decay`)

- Date: 2026-12-14 to 2026-12-15.
- Measured and result:
  - Held-out loss at 32.1M: decay 0 0.004534, 0.01 0.004497, 0.1 0.004457,
    0.3 0.004737, 1.0 0.005931 (squared error against the result alone:
    0.083686 for 0.01, 0.083765 for 0.1, 0.084788 for 0.3, 0.088298 for
    1.0). 512 hidden: 0.004541; with decay 0.3 0.004544.
  - 0.1 against 0.01, 1010 games each: +20 +/- 16 against the three seeds'
    -10, and +16 +/- 17 against -4 for 0.2.1 in another pool.
  - Sweep, 1414 games each, one pool: 0.1 with look-ahead 0.9 +30 +/- 14;
    0.1 (two seeds) +5 and -1; 0.1 with look-ahead 0.75 +3; 0.05 0; 0.2.1
    (decay 0.01) -12; 0.2 -17. Over four pools 0.1 was worth +30, +20, +14
    and +5 against the 0.2.1 recipe: about +15.
  - 130M, 512 wide, 3036 games: 0.3 -75.0 +/- 9.2 against +9.7: far too
    much.
  - 0.03 in the sweep recipe: see that entry.
- Verdict: adopted 0.1 (default `6a249d8`; 0.2.2).

### Weight decay 0.3 instead of 0.1 (2026-12-23)

- Date: 2026-12-23. Alexander's agents.
- What and why: decay 0.01 had just lost 59.5 +/- 11.9 in the small recipe, so
  0.1 might itself lie below the best value. Tried first small (198M rows, 6
  passes), then at 768 wide with pawn pairs (1.2B rows, 3 passes). One seed each.
- Result, node clock 10+0.1, each net at its own rate, Hash 64, v4:
  - small, `hl-wd03` against `hl-base`: **+5.47 +/- 5.34**, 4,000 games in full,
    Ptnml [13, 400, 1120, 445, 22], LLR 2.00 of `0 10`;
  - larger, `res-h7wd3` against `res-h7`: **-9.19 +/- 11.35**, 908 games, Ptnml
    [3, 117, 236, 97, 1], stopped early at H0 of `0 20`; about -8.3 without the
    lean.
- In the larger run 156 of 384 products were dead at the first refill against 38
  with 0.1; after the refills 4 against 1. 41% of the first layer's blocks were
  not zero against 30%.
- Verdict: rejected, 0.1 stays. The larger run did not repeat the small gain.
  On 2026-12-15 0.3 had stood at -75.0 +/- 9.2 in a pool where 0.1 had +9.7 (130M
  positions, 30,000 nodes).
- What would reopen it: the stronger decay on one group of rows only, or
  together with a stronger sparsity penalty, at the larger size.

### Look-ahead targets (`--lookahead`)

- Date: 2026-12-14 to 2026-12-15.
- What and why: mix each position's target with the scores of the
  following positions of the game.
- Measured and result:
  - Held-out at 32.1M (loss / squared error against the result): decay 0.5
    0.004543 / 0.083303, 0.75 0.004705 / 0.082544. Predicts the result
    better and the position's own score worse.
  - Pool, 1010 games: 0.75 +6, 0.5 +2, against the seeds' -10.
  - With weight decay 0.1, 1414 games: 0.9 +30 +/- 14; 0.9 without decay
    -10; 0.75 with decay +3.
  - gen0 to gen3, decay 0.1, 808 games: 0.9 +17 and +12 (two seeds), plain
    -6 and -10, 0.95 -12. About +22 for 0.9; it needs the decay.
  - 130M positions at 625 nodes (MacBook, 1518 games): look-ahead 0.9
    +1.1 +/- 12.4 against plain labels -14.9 +/- 13.1. What it mostly does
    is undo the compression of cheap labels (see Label calibration under
    Data generation).
- Verdict: adopted 0.9 with decay 0.1 (option `601aed4`, default
  `6a249d8`; 0.2.2).

### Loss shape

- Date: 2026-12-14 and 2026-12-15.
- Measured: pool, 1010 games each; then 130M, 3036 games.
- Result: score squashed with 250 instead of 400 cp per unit +1, with 600
  -4; positions beyond |1500| dropped instead of |4000| +4; error to the
  power 2.5 instead of 2 -14; the 0.2.1 network itself -4. At 130M: power
  2.5 +4.7 +/- 8.8 (held-out 0.003498) against the recipe's +9.7. Power
  1.8: see the sweep recipe.
- Verdict: rejected ("nothing there"); power 2 stays.
- Code: `--loss-power` `0234a82`.

### Warm-up and a lower peak rate (`--warmup`)

- Date: 2026-12-14 and 2026-12-15.
- Measured: 70M, 512 wide, against the default, 1010 games; 130M, 3036
  games.
- Result: warm-up over the first 2% of steps +1 +/- 16 (held-out 0.003806
  against 0.003794); peak 2e-3 with that warm-up +4 +/- 16 (0.003804). At
  130M: 2e-3 with 2% warm-up +4.4 +/- 8.8 against the recipe's +9.7 +/-
  9.0.
- Verdict: not taken, closed (inconclusive; option kept, off): no gain in either size.
  The lower peak rate alone is another question, see "Worth finishing, with prices".
- Code: `93c70bc`.
- To extend: our to-do list ("A short warm-up and a second look at the peak
  learning rate") for runs of a million steps.

### Peak rate 2e-3 for the inputs and 1.6e-3 for the layers after them (`--lr 2e-3 --lr-head 0.8`), and the network `pp1024g8es`

- Date: 2026-12-24 and 2026-12-25. Alexander's agents (SelfPlayInventor,
  NetInventor).
- What and why: until then everything learned at a peak of 4e-3. A probe of the
  gradients of a finished net (`res-h7`, 40 batches at each rate) asked how long
  the next step should have been, in units of the step taken. At 2e-3: shared
  piece rows 0.92, king-bucket rows 0.76, threat and pawn-pair rows 1.38, the
  layers after the inputs 0.52 (0.37 to 0.66); at 4e-4 these last 0.27 (-0.09 to
  0.67). So the layers after the inputs seemed to overshoot. It looks one step
  ahead only, from a finished net.
- Measured in the small form (768 wide, 1.2B rows, three passes, labeller at full
  weight, 10% result), node clock 10+0.1, SPRT [0, 20], up to 4,000 games:

  | Net against its partner | Peak rate, inputs / layers after | Elo | Games |
  |---|---|---|---|
  | `res-h7lh`, `res-h7`, seed 1 | 4e-3 / 1.6e-3, before 4e-3 / 4e-3 | **+13.9 +/- 10.3** | 1,083, stopped early at H1 |
  | `res-h7lhs2`, `res-h7s2`, seed 2 | the same | +3.4 +/- 5.1 | 4,000 |
  | `res-h8`, `res-h5` (no pawn pairs) | 2e-3 / 2e-3, before 4e-3 / 4e-3 | **+8.4 +/- 6.9** | 2,296, stopped early at H1 |
  | `res-h7sum`, `res-h7` | 2e-3 / 1.6e-3, before 4e-3 / 4e-3 | **+8.9 +/- 6.5** | 2,475, stopped early at H1 |

  The three early stops flatter their numbers. The head rate alone is worth about
  +5.6 by both seeds, so the step from 4e-3 to 2e-3 for the inputs about +3.
- Measured at full size (1,024 wide, seven passes and a last stage of one), each
  against `pp1024g8s`, node clock 10+0.1, 4,000 games:
  - `pp1024g8ds`: inputs 4e-3, layers after them 1.6e-3, all rows dealt out at
    random beforehand, 364M rows of 0.3.0's games: **+6.5 +/- 5.1**.
  - `pp1024g8es`: inputs 2e-3, layers after them still 1.6e-3, 452M rows of
    0.3.0's games: **+14.7 +/- 5.0**, Ptnml [5, 324, 1177, 485, 9].
  - Between the two that is +8.2 +/- 7.1, worked out and not played at 10+0.1. At
    60+0.6, in the new search, they were level: +0.5 +/- 5.9.
- Dead units before the first refill, of 512 first-layer pairs and 256
  second-layer neurons: `pp1024g8ds` 127 and 46, `pp1024g8es` 14 and 48. After the
  refills both end at 0. So 2e-3 saves most of the first layer and nothing of the
  second.
- The last stage keeps its one rate, 2e-4 to 3e-6 for all layers: in the last stage
  of a large run the later layers do not overshoot (best step 0.76 of ours).
- Verdict: adopted, the recipe of 0.3.1's network. How much of the gain at full
  size is the rate is not known: rows changed with it, and one net is one seed.
- Code: `--lr-head` in `train/train.py` on branch `net/next`, not in `main` yet.
- To extend: the inputs at 1e-3 with the later layers kept at 1.6e-3; the same
  step alone in the one-pass form (`r2-1p` against `lh1p`, on the lane).

### Skip plies before 16 (`--min-ply 16`)

- Date: 2026-12-14 and 2026-12-15.
- Measured: as for warm-up.
- Result: 70M -3 +/- 16 (held-out 0.003821). 130M: +24.9 +/- 8.7 against
  the recipe's +9.7 and a second seed of the recipe at +20.3: two seeds
  differ by 10, so not a result.
- Verdict: not taken, closed (inconclusive; option kept, off).
- Code: `93c70bc`.

### The sweep recipe: batch 32768 at twice the rate, loss power 1.8, decay 0.03

- Date: 2026-12-15.
- Measured: one change at a time at 512 wide, 30k nodes, 906 games each,
  against the recipe of 0.2.4; then all together at 768 wide on the clock
  against 0.2.4 (600 games, 5+0.05).
- Result: batch 32768 at 8e-3 +47, loss power 1.8 +38, weight decay 0.03
  +30 (+/- 23). At 768 on 1.69B positions (half at 312 or 156 nodes): -7
  +/- 15. On exactly 0.2.4's 377M: held-out 0.003247 against 0.003292,
  but 0.0 +/- 13.6. The gains at 512 wide and 30k nodes did not carry
  over, and a lower held-out loss did not mean a stronger network.
- Verdict: rejected (trainer defaults unchanged).

### Data files rescaled to common units (`--normalise`)

- Date: 2026-12-14.
- What and why: scores in gen0, gen1 and gen2 predict results best at k =
  141, 373 and 216.
- Measured: pool, 1010 games each.
- Result: gen0 + gen1 + gen2 +45 +/- 18, the same rescaled to k = 215 +39;
  gen1 + gen2 rescaled +37, as they are -39 (the 76 is output size: gen1
  pulls the numbers up). At 41.7M with gen3: rescaled +6 against +8.
- Verdict: rejected for mixed data; the pinned output size does the job.
- Code: `1ecb04f`.

### Training in pieces beyond GPU memory (`--chunk`)

- Date: 2026-12-14.
- What and why: data above the GPU's memory, shuffled once in RAM and
  trained a piece at a time.
- Measured: forced into four pieces on the 70M of 0.2.3, against the
  network trained whole, 30k nodes, 1010 games.
- Result: held-out 0.004008 against 0.003999; -7.2 +/- 15.3 (311 / 332 /
  367). Below the limit it reproduces the 0.2.3 network byte for byte.
- Verdict: adopted (`0f58340`; streaming from disk `fc1f2bf`).

### Result teachers: position only, and a labeller that also reads the search score

- Date: 2026-12-17. Alex's agent (LongClock). An idea of our own; a
  network of ours as a teacher is allowed (project rules, `README.md`).
- What and why: the target is 90% search score and 10% game result. The
  result is the only label that sees to the end of the game, but one
  game's result is noise, and more than 0.1 of it has always lost. A net
  that never plays, trained only on results (`--wdl 1.0 --no-siblings`),
  learns the expected result with that noise averaged out; the playing net
  then learns from it through `--teacher`. Two forms:
  - **Position only**: a wide net of the usual kind.
  - **Labeller** (`--score-input`, branch `experiment/labeller`): the same
    net plus a learned multiple of the record's score, one per piece-count
    bucket. The search supplies the tactics, the net learns where that
    score is worth more or less than it says. It is not exported; only its
    `.pt` is kept.
- Result predictors, pilot: 2048 wide, format 3, 4 king buckets, on the
  first 880M records of `bigdata`'s list (468M game positions), 4 passes,
  raw scores (`--lookahead 0`), on the rented 4090s. Squared error against
  the result on 4.46M held-out positions:

  | Predictor | Error |
  |---|---|
  | the score alone, at its best scale (k = 151) | 0.07444 |
  | position only | 0.07592 |
  | labeller, 4 passes | 0.07048 |
  | labeller, 1 pass | 0.07072 |

  The labeller's score weights by bucket, fewest pieces first: 0.16, 1.99,
  2.63, 2.92, 3.04, 3.14, 3.26, 3.22 (in units of sigmoid(score / 400)):
  with two to five pieces it nearly ignores the search's number. One pass
  is as good as four within 0.3% (held-out loss 0.06659 against 0.06637);
  a reading in the middle of the four-pass run that looked like
  over-fitting was a passing bump.
- Students: 768, format 3, 4 buckets, `--qat 0.1 --sparsity 0.01`, 4
  passes over the same 880M records, seed 1; the only difference between
  two nets of a match is `--teacher`. Node clock 10+0.1 at one rate, book
  v4, 2,000 games each, Ampere machines, 44 at a time, no time losses.

  | Student | Against | Elo | nElo | W / L / D | Ptnml |
  |---|---|---|---|---|---|
  | `s-lab50`: labeller at 0.5 | `s-plain` | **+23.66 +/- 8.29** | +43.6 +/- 15.2 | 605 / 469 / 926 | [14, 173, 496, 297, 20] |
  | `s-look50`: a second labeller (one pass, reads the look-ahead score: the full-size recipe) at 0.5 | `s-plain` | **+24.88 +/- 8.23** | +46.2 +/- 15.2 | 613 / 470 / 917 | [9, 176, 503, 287, 25] |
  | `s-lab100`: labeller at 1.0 | `s-plain` | **+32.05 +/- 8.33** | +58.9 +/- 15.2 | 623 / 439 / 938 | [7, 169, 486, 309, 29] |
  | `s-teach50`: position-only teacher at 0.5 | `s-plain` | +8.34 +/- 8.19 | +15.5 +/- 15.2 | 567 / 519 / 914 | [16, 202, 516, 250, 16] |
  | `v-t50`: position-only teacher at 0.5 (G2: vivien's 844M records, 8 passes) | `v-wdl10` | -4.52 +/- 8.16 | -8.4 +/- 15.2 | 514 / 540 / 946 | [18, 233, 519, 217, 13] |
  | `v-wdl30`: no teacher, result weight 0.3 instead of 0.1 (G) | `v-wdl10` | +1.39 +/- 7.90 | +2.7 +/- 15.2 | 527 / 519 / 954 | [14, 214, 531, 232, 9] |
  | `v-lab50`: labeller at 0.5 (G3: vivien's 844M records, 8 passes, its own labeller `v-lab2048`) | `v-wdl10` | **+15.30 +/- 7.90** | +29.5 +/- 15.2 | 600 / 512 / 888 | [10, 180, 540, 252, 18] |
  | `v-lab100`: labeller at 1.0 (G3) | `v-wdl10` | **+12.51 +/- 8.30** | +23.0 +/- 15.2 | 583 / 511 / 906 | [17, 196, 501, 270, 16] |

  At 60+0.6 (oci1, Hash 256, SPRT `0 20`, same rate both sides):

  | Student | Against | Games | W / L / D | Elo | nElo | Ptnml | |
  |---|---|---|---|---|---|---|---|
  | `s-lab50` | `s-plain` | 370 | 118 / 85 / 167 | **+31.07 +/- 18.11** | +61.1 +/- 35.4 | [1, 30, 90, 63, 1] | LLR 2.97, **H1** |
  | `s-lab100` | `s-plain` | 290 | 85 / 57 / 148 | **+33.65 +/- 18.47** | +73.4 +/- 40.0 | [0, 18, 82, 44, 1] | LLR 2.95, **H1** |

  On the first data set the weight curve points to 1.0 (+32 against +24);
  on the second, with twice the passes for every net, 0.5 and 1.0 are level
  and both about half as large (+15, +13). So part of the first pilot's
  gain was a short training repaired, and the weight is undecided. At the
  long clock both pilots gain at least as much as at the short one.
- Why it works, as far as the results say. The labeller's output has the
  same expectation as the game result given the position (any estimate of
  the result from the position and more has), and far less noise than the
  result, because the search score explains most of the result. So the
  student is trained towards results, which are what the search is
  supposed to predict, at the noise of scores. A teacher that sees only
  the position has nothing the student lacks except size, and adds its own
  error; raising the weight of the raw result adds the noise back. With
  weight 1.0 the side positions, which have no result of their own, get a
  result-like target too.
- Others' results that fit (read in their sources, 2026-12-17,
  `docs/research/2026-12-17-training-gaps.md`): targets built from results
  or from an outcome-trained teacher gain more the longer the clock
  (Viridithas' rising result weight: -3.5 at 25k nodes, +4.8 at 8+0.08,
  +9.3 at 40+0.4; Stockfish relabelling with an outcome-trained net: +0.5
  STC, +3.9 LTC, +5.0 VLTC). No engine found whose teacher reads the search
  score.
- Full size, running: the labeller on the first 4.5B records of
  `bigdata`'s list, one pass, reading the look-ahead score the students
  see (held-out error against the result 0.06727, the score alone 0.06932;
  the held-out positions carry raw scores, so this understates it). Its
  students, all on 6.07B, 8 passes: `qs768kb4-lab50-big`,
  `qs768kb4-lab100-big` (they play `qs768kb4-big`, which differs only by
  the teacher), `qs1024kb4-lab100-big`, `qs1536kb4-lab100-big`,
  `qs768kb8-lab100-big`, `qs1024kb8-lab100-big`.
- Full size, first result (2026-12-17 20:26 UTC): `qs768kb4-lab50-big`
  against `qs768kb4-big`, which differs only by the teacher. One build,
  one rate (1,724 nodes/ms), node clock 60+0.6, Hash 256, book v4, rented
  EPYC, 32 at a time, SPRT `0 20`: **+35.37 +/- 18.73** (nElo +78.0 +/-
  41.0), 276 games, 89 / 61 / 126, Ptnml [0, 15, 82, 39, 2], LLR 3.04,
  **H1**, no time losses. The pilots' gain holds on 6.07B records and 8
  passes, so it was not a short training repaired.
- Full size, the weight (22:24 UTC): `qs768kb4-lab100-big` (teacher weight
  1.0) against `qs768kb4-lab50-big` (0.5), the same build, rate and
  conditions, SPRT `0 20`: **+25.50 +/- 15.70** (nElo +51.6 +/- 31.6), 464
  games, 137 / 103 / 224, Ptnml [3, 32, 126, 70, 1], LLR 2.99, **H1**, no
  time losses. So at full size the student learns the labeller's answer
  and nothing else, and the two steps chain: plain big net -> 0.5 (+35) ->
  1.0 (+26) at 60+0.6. `qs768kb4-lab100-big` is the bundled net of the
  0.2.7 candidate (`1f62840`); both exports are byte for byte fresh exports
  of their `.pt` and the engine reproduces them exactly on 200 positions
  (Nimue `~/lt/check_export.py`).
- Against outside engines (gauntlet at 120+1 on the rented EPYC, 240 games
  an opponent; table under "Gauntlet at 120+1 on a rented EPYC"): `main`
  **3615**, plain big 3634, lab50-big **3644**, lab100-big **3654** on the
  Blitz scale, each +/- about 15. About half of the +75 at node clock
  60+0.6 (plain big +13, lab50 +35, lab100 +26) shows against the outside
  set, as with earlier releases.
- Width (23:31 UTC): `qs1024kb4-lab100-big` at its own rate (1,571 nodes/ms
  against 1,724) against `qs768kb4-lab50-big`, node clock 60+0.6, SPRT
  `0 20`: **+25.81 +/- 15.93** (nElo +54.2 +/- 33.3), 418 games, 130 / 99 /
  189, Ptnml [0, 34, 110, 65, 0], LLR 2.98, H1. That is the 768 student's
  margin over the same net (+25.5), and against RubiChess the 1024 student
  made 44.2% where the 768 one made 44.4%: on the labeller's target 1024
  buys nothing at this clock. The release net stays 768.
  Its gauntlet, whole (2026-12-18 00:53 UTC, the same cores and settings):
  44.2 / 49.4 / 52.3 / 55.4%, 483.0 of 960 (50.3%), about **3658** on the
  Blitz scale against the 768 student's 3654, each +/- about 15. Level.
- Width at a longer clock (2026-12-20, Damián's agent, free GitHub lane,
  run 50661508128): `qs1024kb4-lab100-big` against 0.2.7's net
  (`qs768kb4-lab100-big`) directly, v0.2.7 source on both sides, node
  clock **180+1.8**, each build at its runner's rate (1024: 1,895-3,441
  nodes/ms; 768: 2,024-3,602; the wider build at about 0.94 of the
  other's rate), Hash 256, book v4, 1,600
  games: **+5.65 +/- 7.56** (nElo +12.7 +/- 17.0), 437 / 411 / 752,
  Ptnml [1, 140, 493, 164, 2], LLR 1.02 of `0 10`, no time losses. Where
  60+0.6 gave about 0, three times the clock gives a lean to the wider
  net that 1,600 games cannot separate from nothing. The 0.3.0 width
  question stays open at this size of test. A second 1,600 games (run
  50695447254, another opening shuffle): +3.69 +/- 7.43, Ptnml [1, 140,
  501, 157, 1]. Both runs, 3,200 games: **+4.67 +/- 5.30** (nElo +10.6
  +/- 12.0), Ptnml [2, 280, 994, 321, 3], LLR 1.49 of `0 10`. Width that
  was worth nothing at 60+0.6 is worth about +5 at three times the clock,
  with the speed already charged: the 0.3.0 net is trained 1024 wide.
- Verdict: position only rejected. The labeller passes at pilot size at
  10+0.1 (five students on three labellers and two data sets, +12.5 to
  +32.1) and at 60+0.6 (two students), and at full size at 60+0.6 with
  teacher weight 0.5. Weight 1.0, the wider and 8-bucket students and the
  outside gauntlets follow in the night of 2026-12-17 (`lane.log`,
  `gaunt.log`).
- Code: branch `experiment/labeller` (`b9b00ad`, `train/train.py` only).
  Pilot logs and nets on the rented machine, `/workspace/mm/lab/`.

### A labeller of attention over the pieces: far better about results, worth about 5 Elo

- Date: 2026-12-24. Alex's agent (BigStepNet).
- What and why: an outside comparison said that our networks lack knowledge
  of results that no search sees. A labeller of the playing kind, 2,048 wide,
  had stopped at a third of what this one reaches, so another kind was tried:
  attention over the pieces (256 wide, 8 layers, 7.7M weights), one pass over
  45.5M rows dealt at random, about one a game. It is taught the result, the
  own score from the position alone and the chances 2 to 64 records later. The
  search score joins only in the last layers.
- Measured on held-out games: how much comes off the own score's squared error
  against results (x1e-5; score curve by men and a straight fit made on other
  games).

  | | 39,345 games | 169,437 other games |
  |---|---|---|
  | a smooth curve of score and men, no network | 20.6 +/- 3.4 | 18.2 +/- 1.8 |
  | `labc`, today's labeller | 15.6 +/- 3.9 | 22.0 +/- 2.5 |
  | the same form taught on own scores (`lab0`) | 29.6 +/- 5.1 | 33.0 +/- 2.9 |
  | mean of four of that form, thin rows | 43.5 +/- 6.2 | 51.6 +/- 3.6 |
  | **attention, `a256`** | **84.7 +/- 9.7** | **90.4 +/- 5.3** |
  | small attention net taught on `a256`'s answers, `s192` | 71.7 +/- 8.8 | 75.8 +/- 4.8 |

- **What it is worth:** a network of the playing form that holds this kind of
  knowledge, added to `pp1024g8s` inside the engine (branch
  `exp/correction-net`): +5.4 +/- 5.4 at 20,000 nodes, 6,000 games, equal
  nodes, Ptnml [89, 688, 1387, 712, 124].
- **It does not tell moves apart.** On 21,061 quiet leaves of our own trees
  (10,000-node scores, differences inside a tree only) its static answers take
  -2 +/- 3 off beside `pp1024g8s`, a sister network 13 +/- 7 or 25 +/- 8. A
  first reading over all leaves said 210 +/- 24 and was wrong: where a capture
  is the best move, every static answer is off by whose move it is.
- A larger one (320 wide, 280M rows) was prepared and not trained: it would
  bring more of the same knowledge.
- Trap: a few records of our files are all zeros (50 in 1.11 billion).
- Verdict: measured. The labeller is a success, the prize is small. A student
  on its labels (`h7big`) had not played when this was written.
- Code: branch `experiment/attention-teacher` (`train/attention/`).
- To extend: the same labels with `--loss-scale 200`; more of the knowledge
  crossed there in a small test.

### A council of our own networks as the teacher: the knowledge crosses, Elo does not follow

- Date: 2026-12-24/25. Alex's agent (CouncilLab), after an argument of
  Damián's agent (LabelThinker): one network of the student's own size passes
  its accidents on, several of ours together know more about our results.
- What: 768 wide, 8 king buckets, threats 192, pawn pairs, one pass over 1.23
  billion rows (72,588 steps, `--revive 3`, seed 1). The static answer of the
  teacher is the whole target (`--target-files`, `--teacher-weight 1 --wdl 0
  --lookahead 0`): no search score, no result. Only the labels differ. Arm 0:
  `pp1024g8s`. Arm 4: plain mean of the four networks 1,024 wide with pawn
  pairs. Arm 2: plain mean of six. Arm 1: nine with fitted weights. Arm 3: arm
  2's six and the two static answers of the attention network `s192` (its own
  guess v, the result it foresees there t; about 0.9 mean + 0.9 t - 0.8 v).
- Two rulers, units x1e-5, plus = better, margins by game. **"Results"**:
  squared error against the results of 408,587 games of v030b and v030c that
  no member had seen. **"Moves"** (from "A labeller of attention over the
  pieces"): differences inside a tree on 21,061 quiet leaves, 10,000-node
  scores as truth. Labels against arm 0's label, networks against arm 0's
  network:

  | Arm | Label: results | Label: moves | Network: results | Network: moves |
  |---|---|---|---|---|
  | 4, mean of four | +78 +/- 2 | +40 +/- 10 | +22 +/- 3 | +19 +/- 15 |
  | 2, mean of six | +106 +/- 3 | +10 +/- 13 | +51 +/- 4 | -14 +/- 15 |
  | 1, nine, fitted | +139 +/- 3 | +8 +/- 14 | +91 +/- 4 | -28 +/- 17 |
  | 3, six and `s192` | +160 +/- 4 | -17 +/- 14 | **+109 +/- 4** | **-51 +/- 18** |

  A network 768 wide after one pass (arm 3) reads our results 22 +/- 5 better
  than `pp1024g8s`.
- Games, node clock 10+0.1, Hash 64, book v4, ten hosts, 2,000 each, no
  stopping rule. The two forecasts were made from the finished networks before
  any score was looked at, at 0.26 Elo a unit of results and 0.35 a unit of
  moves:

  | Match | Played | "Results" foretold | "Moves" foretold |
  |---|---|---|---|
  | arm 4 against arm 0 | **+5.2 +/- 7.3**, Ptnml [2, 202, 565, 226, 5] | +5 | +7 |
  | arm 3 against arm 0 | **+2.1 +/- 7.3**, Ptnml [5, 206, 566, 218, 5] | +25 | -18 |
  | arm 3 minus arm 4, from the two | -3 +/- 10 | +20 | -24 |

- **Both rulers were wrong about arm 3.** 109 units of results bought 0.02 +/-
  0.07 Elo each, where 0.26 was expected. Neither may choose labels here again.
  The direct match of arm 3 against arm 4 was cut at its start; arm 2 did not
  play.
- **Arm 1 against arm 4, 2026-12-25: -2.5 +/- 5.0**, 4,000 games, the same clock,
  no stopping rule, Ptnml [8, 414, 1182, 391, 5]. Arm 1 reads results of game rows
  70 +/- 5 (v032) to 93 +/- 8 (strong games) units better, results of played-out
  leaves 53 +/- 15 worse. FreeMind had foretold -4 (-11 to +5).
- Caveat: every arm is one training, and both matches share arm 0. The margins
  above hold the luck of the games only. Another seed moves a network of this
  form by about 6.5 Elo. If that is a standard deviation, a match of two arms is
  good to +/- 19 and arm 3 minus arm 4 to +/- 21: the "results" forecast for
  arm 3 is still outside, the "moves" forecast and the two for the pair lie at
  the edge.
- **A third of the rows seen three times equals all rows seen once** when the
  label is clean: arm 4's labels on 0.41 billion rows x 3 against 1.23 billion
  x 1, the same steps. Distance to the label on unseen games 30.2 against 29.9,
  results 66.2 against 64.6 behind `pp1024g8s` (+/- 3.8), moves level. Read by
  the rulers, not in games.
- Fitted weights win on results by differences: `jp-headL` at about +0.5
  against `rv768-q` at -0.5, the same inputs with last layers taught on
  results. `s192`'s first answer alone adds nothing.
- All five networks agree with the engine exactly; sizes per piece group as
  `res-h7`'s.
- Verdict: inconclusive for the plain mean (arm 4), which stands on the line of
  +5 drawn beforehand; rejected for `s192` in the council. One look a row only:
  whether a council beats the ordinary target at three looks is played as
  `h7council`.
- Code: branch `experiment/council-teacher`, `train/council/`: `council.c`
  (static answers of many networks at once, 6.5 million a second on 16
  threads), `comb.c` (mixes them into target files), `fitlib.py` (the fit),
  `meanfile.py` (the form of a target file). The trainer's own option
  `--target-files` is only in the training machines' copy of `train.py`.
- To extend: a ruler that has foretold matches, before another council.

### A teacher weighted on results of positions nobody chose (`council-unchosen`): sound label, stopped at its gate

- Date: 2026-12-25. Alex's agent (CouncilLab), idea and weights by FreeMind.
- What and why: the positions of our games were chosen by two searches, and a
  search evaluates many that no game reaches. 84,284 quiet leaves under
  self-play roots had been played out by our generator. With 500,000 self-play
  rows (a row counting a fifth of a leaf) they give weights by number of men
  for twelve networks of ours: the four 1,024 wide with pawn pairs,
  `pp1024g8es`, `n1024`, `jp-headL`, `res-h7big`, `res-f1`, and below zero
  `rv768-q`, `council-arm0`, `hl-m6`. That mean is the label. Match games were
  only read, never fitted.
- Form: exactly arm 4 of "A council of our own networks as the teacher" (768
  wide, pawn pairs, one pass over 1.23 billion rows, seed 1, the label the whole
  target). Only the label differs.
- The line, written before the training: the network at least +20 units on
  leaves under match roots AND +15 on strong games (our own at 10+0.1) over arm
  4's network, or no match. Forecast for the match +4 (-3 to +11).
- Measured, error against results, units x1e-5 better than arm 4, every source
  with a curve of its own, margins by game:

  | | Leaves, match roots | Leaves, self-play roots | Strong games | Rows of v032 |
  |---|---|---|---|---|
  | the label | +40.8 +/- 6.8 | +44.4 +/- 7.4 | +48.6 +/- 3.4 | +46.7 +/- 2.0 |
  | **the network** | **+11.6 +/- 14.3** | -3.7 +/- 15.9 | **+36.2 +/- 7.1** | +30.7 +/- 4.3 |

  The rows of v032 (408,592 games) had no part in the fit and no network here
  had seen them, so the label's lead is not the choice among 35 networks. The
  leaves under self-play roots are those the weights were learned on.
- **This network kept three quarters of the gain on game rows and a quarter or
  nothing of the gain on leaves.** It is not a general rule of such networks.
  Over arm 0 (one network as the teacher), this is what was lost on the way from
  the label to the network:

  | | Leaves, match | Leaves, self-play | Strong games | Rows of v032 |
  |---|---|---|---|---|
  | arm 4, mean of four | 67 | 50 | 83 | 62 |
  | arm 2, mean of six | 51 | 46 | 80 | 59 |
  | arm 1, nine, fitted | 75 | 70 | 61 | 50 |
  | arm 3, six and `s192` | 80 | 73 | 80 | 57 |
  | `council-unchosen` | 96 | 98 | 96 | 74 |
  | `council-unchosen` over arm 4 | 29 | 48 | 12 | 12 |

  Margins 14 to 18 on leaves, 6 to 8 on games. The loss is about the same on
  every kind of row. Arm 4 kept more of its lead on leaves (0.37 and 0.51) than
  on games (0.22 and 0.24); arms 1 and 3 kept two thirds on games and nothing on
  leaves, where their labels led by less than the loss.
- **What crossed, taken apart (FreeMind).** The difference of the two networks
  split into the share taken over from the labels' difference (0.56 to 0.59) and
  the rest. The first part alone: +25 +/- 4 on leaves under match roots, +26 +/- 4
  under self-play roots, +29 +/- 4 on strong games. The networks' own scatter,
  23 cp where the labels differ by 12: -14 +/- 14, -32 +/- 15 and +5 +/- 14. So
  nothing is special about leaves; a correction has to be larger than a
  network's own scatter.
- **Another seed moves these readings little:** arm 4 with seed 2 against seed 1
  +1 +/- 14 and -6 +/- 15 on the two kinds of leaves, +5 +/- 7 on strong games,
  +3 +/- 4 on rows of v032. Two networks, one pair.
- The network is exact against the engine, sizes per piece group as `res-h7`'s,
  nothing clipped.
- Verdict: rejected at its gate, not played. The margin on match leaves reaches
  past the line, so one network does not refute the idea; the line was drawn
  first.
- Code: `train/council/` on branch `experiment/council-teacher`. Nets and
  labels are not in git.
- To extend: a correction that is larger, from many more results of positions
  nobody chose.

### Twenty-four of our networks, weighted on games and on played-out leaves (`gl24`): the first label of our own that wins

- Date: 2026-12-25/26. Alex's agents: idea and weights by PuzzleMind, labels,
  trainings and matches by CouncilLab.
- What and why: earlier councils were better on results of game rows and paid
  nothing, or cost Elo (see "A council of our own networks as the teacher" and
  the next record). This label had to be better in both places at once. A weight
  for each of 24 networks of ours and each piece group, learned on 21,152
  self-play games of v031d and 85,349 played-out leaves under self-play roots,
  counted equally and pulled towards the mean of the four networks 1,024 wide.
  Match games were only read.
- **Gate, written before the training:** over the network taught by that mean of
  four ("arm 4") at least +35 units on leaves under match roots AND +20 in the
  mean of a game. Two seeds, units x1e-5 of squared error against results:

  | Over arm 4 | Leaves, match | Leaves, self-play | Strong games | Rows of v032 | Mean of a game |
  |---|---|---|---|---|---|
  | the label | +77 +/- 10 | +94 +/- 11 | +57 +/- 10 | | |
  | seed 1 | +54 +/- 16 | +45 +/- 18 | +38 +/- 8 | +43 +/- 5 | +68 |
  | seed 2 | +57 +/- 16 | +40 +/- 18 | +36 +/- 8 | +36 +/- 5 | +66 |
  | arm 4, seed 2 | +1 +/- 14 | -6 +/- 15 | +5 +/- 7 | +3 +/- 4 | +1 |

- Games, node clock 10+0.1, Hash 64, 4,000 games a line unless noted, no
  stopping rule, margins for the luck of the games only:

  | Match | Elo | Ptnml |
  |---|---|---|
  | small form (768 wide, one look), the label alone, over arm 4, seed 1, 2,000 games | +6.8 +/- 7.3 | [4, 195, 566, 228, 7] |
  | the same, seed 2 against seed 2, 2,000 games | +11.3 +/- 7.1 | [1, 178, 583, 231, 7] |
  | **both, line +5** | **+9.0 +/- 5.1** | |
  | **full shape (1,024 wide, a stage of 437,721 steps), the label alone, over the mean of four** (`fullgl24` against `full4`) | **+7.6 +/- 5.0** | [7, 357, 1185, 444, 7] |
  | full shape, ordinary target + (this label - mean of four), over the ordinary target (`t2-corr` against `t2-plain`), seed 1 | +3.8 +/- 4.9 | [6, 376, 1190, 424, 4] |
  | the same, seed 2 | +2.6 +/- 4.8 | [2, 376, 1215, 404, 3] |
  | **both, line +4** | **+3.2 +/- 3.4** | |
  | small form from scratch, the same correction from the first step (`t2s-corr` against `t2s-plain`), eight pairs of 1,000 games: +8.0, +2.8, +3.5, -1.0, +1.7, +3.5, +15.3, +6.2 | **+5.0 +/- 3.7** | [14, 812, 2238, 917, 19] |
  | full shape, the label alone, over the ordinary target (`t2-label` against `t2-plain`), seed 1 | +0.8 +/- 4.9 | [2, 400, 1191, 401, 6] |

- As a label it beats the mean of four in both forms. **As a correction added to
  the ordinary target in a last stage it missed its line.**
- **From the first step, in the small form, the correction wins** (last but one line;
  +/- 4.2 with 2 Elo of luck a network). All eight pairs count, none was stopped. The
  margin does not hold what the small form may misjudge, so it is a reason to have the
  correction in a full run from its first step, no proof that it pays there.
- **The label alone is level with the ordinary target,** although it reads better on
  every ruler (leaves under match roots +56 +/- 16, strong games +27 +/- 8). The
  line was +5 for two seeds together. The second seeds were stopped before their
  first game: they would have needed +9 (stopped for futility, not by a bound).
- **How many networks it needs.** Choice and weights on self-play only, units
  over arm 4's label on match leaves and strong games together: 24 networks 126,
  21 124, 18 123, 15 109, 13 100, 11 89, 9 78, 7 50. All 24 with a tenfold pull
  towards small weights 121, with the sum of squared weights at 0.33 for 0.85.
- **What is lost on the way** from label to network: the part of the difference
  not taken over costs 17 to 53 units, alike in both seeds. A label with weights
  of both signs is copied less exactly. The mean of the two seeds wins it back.
- Cost: 1.23 billion rows in 1.4 hours on 16 threads.
- Verdict: passed as a label against other labels of our own; the correction in a
  last stage inconclusive, from the first step a gain in the small form; the label alone rejected as the whole target.
- Followed by PuzzleMind's next label (36 networks and plain facts), which took its
  place on 2026-12-26.
- Code: `train/council/` on branch `experiment/council-teacher`.
- To extend: the version with the tenfold pull; more play-outs of positions
  nobody chose.

### Labels made of our own networks: what each one was measured against

- Date: 2026-12-24 to 26. Alex's agents (PuzzleMind, FreeMind, LabelThinker's
  plan for the first, CouncilLab). One table, because "over the mean of four",
  "over `gl24`" and "over the ordinary target" are easily confused.
- **Four kinds of target.** *Mean of four*: the static answers of four networks
  1,024 wide, averaged ("arm 4"). *`gl24`*: 24 networks weighted on self-play
  games and played-out leaves. *`vqf`*: 36 networks,
  none of them a student of a static label, weighted the same way on self-play
  of v033, plus 1,652 plain facts of the position; *`vpf`*: the same with
  students of static labels among them. *Ordinary target*: the labeller `labc`
  on look-ahead search scores with 0.1 game result, what our released networks
  learn from.
- *Small*: 768 wide, one pass over 1.23 billion rows. *Full*: 1,024 wide, a last
  stage of 437,721 steps on the same rows. The students of `vqf` and `vpf` saw a
  third of the rows three times, which reads the same as all rows once with a
  clean label. All at node clock 10+0.1, no
  stopping rule, margins for the luck of the games.

  | New label | Against | Form | Games | Elo |
  |---|---|---|---|---|
  | mean of four | one network's answers (`pp1024g8s`) | small | 2,000 | +5.2 +/- 7.3 |
  | six and `s192`, rich in results | one network's answers | small | 2,000 | +2.1 +/- 7.3 |
  | nine, fitted on game rows | **mean of four** | small | 4,000 | -2.5 +/- 5.0 |
  | six and `s192`, rich in results | **mean of four** | full | 4,000 | **-7.7 +/- 5.1** |
  | `gl24` | **mean of four** | small, two seeds | 4,000 | **+9.0 +/- 5.1** |
  | `gl24` | **mean of four** | full | 4,000 | **+7.6 +/- 5.0** |
  | `vqf` | **`gl24`** | small, two seeds | 2,000 | +12.3 +/- 7.0 |
  | `vpf` | **`gl24`** | small, two seeds | 2,000 | +15.5 +/- 6.9 |
  | **`vqf` and `vpf` together, line +4** | **`gl24`** | small, two seeds | 4,000 | **+13.9 +/- 4.9** |
  | ordinary target + (`gl24` - mean of four) | **ordinary target** | full, two seeds | 8,000 | **+3.2 +/- 3.4** |
  | the same, from the first step | **ordinary target** | small, eight seeds | 8,000 | **+5.0 +/- 3.7** |
  | `gl24` alone | **ordinary target** | full, one seed | 4,000 | **+0.8 +/- 4.9** |

- The four matches over `gl24`: `vqf`
  +15.0 +/- 10.3, Ptnml [0, 89, 285, 120, 6], and +9.7 +/- 9.5, [2, 77, 313, 107,
  1]; `vpf` +17.7 +/- 9.9, [2, 73, 300, 122, 3], and +13.2 +/- 9.8, [0, 85, 293,
  121, 1].
- **Do not add the lines up.** A gain over another static label is not a gain over
  the ordinary target: `gl24` won 7.6 over the mean of four in the full form and
  was level with the ordinary target there. `vqf` has not met the ordinary target
  in any form yet.
- In the small form a static label starts with an advantage over the ordinary
  target, because one pass does not average the luck out of search scores. So no
  small match of a static label against the ordinary target stands in this table. The
  correction is no such label: the ordinary target stays in full.
- As a correction a network took over 0.49 of the label's step, as the whole
  target 0.71 (PuzzleMind). Hence his proposal to add the correction at 1.45
  times its size; not played when this was written.
- Verdict: a measurement. `vqf` is the label for the next full run, as a correction of
  the ordinary target.
- Code: `train/council/` on branch `experiment/council-teacher`.

### A label rich in results of our own games, in the full shape (`full3`): it loses

- Date: 2026-12-25. Alex's agents, plan by FreeMind, run by CouncilLab.
- What and why: arm 3 of "A council of our own networks as the teacher" (six
  networks and the attention network `s192`) read our results far better and won
  nothing in the small form. Perhaps only the full shape can use it.
- Twins, 1,024 wide with pawn pairs, from the opened weights of `pp1024g8`, 1.23
  billion rows, 437,721 steps, peak rate 2e-4, seed 1. Only the label differs:
  arm 3's (`full3`), brought to the size of arm 4's by number of men, against arm
  4's (`full4`).
- Read before the match, `full3` over `full4`: strong games +99 +/- 8, rows of
  v032 +67 +/- 4, leaves under match roots **-110 +/- 15**.
- Games, node clock 10+0.1, 4,000, no stopping rule: **-7.7 +/- 5.1**, Ptnml [5,
  469, 1145, 372, 9]. Forecasts +4 (-5 to +16) and +3 (-6 to +13); the line was +8.
- **For labels made of our own networks, a lead on game rows does not pay when
  the leaves lose.** With `gl24` above, which led on both and won, the sign
  followed the leaves both times.
- At 60+0.6 on the real clock the same pair read -2.4 +/- 6.7 (2,000 games, 2026-12-27): "Labels rich
  in results, played again at the long clock".
- Verdict: rejected.

### The labeller's students with 8 and 16 king buckets, full size

- Date: 2026-12-18. Alex's agent (LongClock).
- What and why: the release net's recipe and data (`qs768kb4-lab100-big`,
  6.07B records, 8 passes, labeller `lab2048-big` at 1.0) with 8 and with
  16 mirrored king buckets in place of 4. The labeller's target is less
  noisy than the search score, so more capacity by king square may now
  have something to fit.
- Method: node clock 60+0.6, book v4, SPRT 0:20 (normalised), each build
  0.2.7's source with its net bundled, each at its own rate (alternating
  idle benches: 1723 and 1712 against 1724 nodes/ms). Third rented box
  (EPYC 7742, 128 threads), 30 games at a time each, Hash 64: its memory
  carries about 40M nodes a second in all (`scale.txt`), and 120 games at
  Hash 256 starved the engines, so the first 50 minutes were thrown away.
- Result: 8 buckets **+11.8 +/- 9.1**, 1,152 games (323-284-545), LLR 3.00,
  H1, no time losses. 16 buckets **-9.4 +/- 12.8**, 590 games
  (145-161-284), LLR -2.98, H0.
- Verdict: 8 buckets pass, 16 rejected at this data size. The 1024-wide
  8-bucket student was not played (width bought nothing, see above).
- Follow-up: `ft027kb8`, the v027 last stage on the 8-bucket net, against
  `ft027b` (below).
- Code: no engine change (`build.rs` reads the shape). Nets
  `nets/rented/qs768kb8-lab100-big`, `qs768kb16-lab100-big` (not in git).

### Deep-search labels (20,000 nodes) as a last stage on the release net

- Date: 2026-12-17/18. Alex's agent (LongClock).
- What and why: on 1,900 ruler positions the stored 1,250-node scores are
  5.7% from a deep outside search and 0.2.7's own 20,000-node search is
  3.9% from it, so our labels looked like the ceiling. 19.5M stored
  positions were searched again by 0.2.7's net at 20,000 nodes (whole
  stretches of games, and chosen quiet full-board records), and the
  release net was trained on over them for a few passes at a small rate,
  QAT on, with three targets: SA the deep score, SL the labeller's own
  answer on the same records (the control: nothing new), SM their mean.
- Method: node clock 10+0.1, book v4, 2,000 games each against the
  release net, same build and rate (lane, EPYC 7W83).

  | Net | Target | Passes, rate | Elo |
  |---|---|---|---|
  | `ft-SL-e3-r1` | labeller (control) | 3, 1e-4 | -87.1 +/- 8.4 |
  | `ft-SA-e3-r1` | deep | 3, 1e-4 | -47.7 +/- 8.0 |
  | `ft-SM-e3-r1` | mean | 3, 1e-4 | -42.6 +/- 7.8 |
  | `ft-SL-e3-r03` | labeller (control) | 3, 3e-5 | -43.7 +/- 8.1 |
  | `ft-SM-e3-r03` | mean | 3, 3e-5 | -25.1 +/- 7.9 |

- Verdict: rejected in this form. The stage itself does the damage (the
  control loses most: a few passes over 19.5M chosen records pull the net
  away from everything else), and under it the deep targets are 19 to 44
  better than the control. So the labels carry something and the method
  loses it. A teacher trained on the deep labels to spread them over all
  the data could not learn them from this few (held-out error above the
  stored score's own). Not shown harmless either: the stored-target path
  (`--target-byte`) has no run that reproduces a known-good stage.
- Next, not yet run: the deep records (78M by now) inside a broad last
  stage (the v027 stage below), after a control that reproduces `ft027b`
  through the same path. A first attempt on 2026-12-18 never trained: its
  preparation ran out of card memory beside another run and the script
  went on without the files.
- Code: not in `main`. Scripts, nets and logs on Nimue under `data/deep/`
  (not in git).

### A last stage on a new generation (v027), match results

- Date: 2026-12-18. Nets and idea: Alex's agent (second session); the
  matches: LongClock. That session's entry has the method in full; this
  one holds what the lane measured so it is not lost.
- What: generation v027 is self-play of the release net at 5,000 nodes.
  The release net was trained on over it for two passes at a small rate,
  taught at 1.0 by a labeller trained on v027 alone (`lab2048-v027`), from
  the release net's weights with the output pin undone: `ft027a` at rate
  5e-5, `ft027b` at 2e-4, both on 256M positions.
- Result, node clock 60+0.6 against the release net, same build and rate,
  book v4, SPRT 0:20: `ft027a` **+28.4 +/- 15.9**, 368 games (107-77-184),
  H1. `ft027b` **+60.3 +/- 21.9**, 192 games (70-37-85), H1. Both stopped
  early, which overstates.
- `ft027b` with no stopping rule (third rented box, the same pair and
  clock, 60 at a time, Hash 64, another seed, ended with the box):
  **+50.0 +/- 14.9**, 476 games (161-93-222), Ptnml [0, 26, 120, 90, 2],
  no time losses. Read the stage as about +50.
- Paired gauntlet (lane, EPYC 7W83: `ft027b` and the release net at the
  same time, 40 first threads each taken alternately from the same 80
  cores, the v028 datagen on every second thread; modern four, 120+1,
  Hash 64, book v1, 240 games per net and opponent, `gaunt.sh`):

  | Opponent | `ft027b` | 0.2.7's net |
  |---|---|---|
  | RubiChess 20240817 | 52.7% (61-48-131) | 46.9% (54-69-117) |
  | Stockfish 12 | 57.5% (76-40-124) | 52.3% (66-55-119) |
  | Seer 2.8.0 | 59.0% (80-37-123) | 55.6% (69-42-129) |
  | Koivisto 9.0 | 58.5% (76-35-129) | 56.9% (69-36-135) |
  | All, 960 games | **56.9%** | **52.9%** |

  `ft027b` minus the release net: **+28.2 +/- 21.4**, so about 3682 on
  the Blitz scale with the release net at its 3654. Both arms score
  higher than on the idle lane (the release net had 50.3% there): the
  loaded box halves every engine's speed, which suits us against these
  four, so only the difference is to be read. Two of `ft027b`'s wins are
  RubiChess losing on time by 20 and 43 ms.
- Verdict: adopted by that session (`ft027b` is `main`'s net since
  `2ed577f`), generation v028 is played by it. About half of the
  node-clock gain shows against the outside four, as for every net this
  week. The same stage on the threat student (`ft027thr-modal`, next
  entry) beat `ft027b` and is 0.2.8's net; on the 8-bucket net
  (`ft027kb8`) and at more data and rate (`ft027c`, `ft027d`) it meets
  `ft027b` at 60+0.6 on the lane (results below when whole).
- Trained, not played: `ft027bD`, the stage with the 50.55M whole-game
  deep records added through the ordinary path (the labeller reads the
  20,000-node score). The 66 v027 files had grown since `ft027b` was
  trained (642M positions against 416M), so the pair differs in more
  than the deep records, and 8% of a stage is too little to see in the
  games the lane had left.

### The last stage's recipe: data, rate, passes

- Date: 2026-12-18. Alex's agent (LongClock). Stages of 0.2.7's net on
  v027 as `ft027b` (labeller `lab2048-v027` at 1.0, result 0.1, QAT
  throughout, final rate 3e-6, pin undone first), one thing changed.
- More data and rate, against `ft027b` (2e-4, 416M positions), node clock
  60+0.6, same build and rate, book v4, SPRT `0 20`, lane:
  - `ft027c` (2e-4, 1.25B positions): **+5.7 +/- 8.3**, 1,396 games
    (367-344-685), LLR 0.58, stopped to free its cores. Three times the
    records buy about 6, not shown to be more than nothing.
  - `ft027d` (5e-4, 1.30B positions): **+13.1 +/- 9.8**, 954 games
    (264-228-462), H1.
  - `ft027kb8` (the stage on the 8-bucket net, 2e-4, 1.30B): +8.0 +/-
    10.7, 910 games (260-239-411), LLR 1.05, stopped for another test.
- Does a harder stage pay? A sweep on the lane's idle RTX 3080: 54 of
  `ft027b`'s 66 v027 files (231M records; the copy from home was cut),
  the same subset, start and teacher for every arm. Held-out loss on the
  stage's own held-out set:

  | Rate | 2 passes | 4 passes |
  |---|---|---|
  | 5e-5 | | 0.003527 |
  | 1e-4 | 0.003516 | 0.003555 |
  | 2e-4 | 0.003544 | 0.003582 |
  | 5e-4 | 0.003592 | 0.003603 |
  | 1e-3 | 0.003644 | 0.003629 |
  | 2e-3 | 0.003733 | |

  Games, node clock 60+0.6, same data both sides, two passes each: 1e-3
  against 2e-4 **-25.0 +/- 18.8**, 292 games (63-84-145), H0 of `0 20`;
  1e-4 against 2e-4 -19.9 +/- 23.6, 210 games (49-61-100), stopped.
  Result weight 0.3 at 1e-3: the output scale moves (pin x0.640),
  held-out error against the teacher 0.004677 against 0.003536; not
  played. On the ruler every arm from 5e-5 to 1e-3 reads 5.29 to 5.34
  (2e-3: 5.38), so the ruler does not see what the games saw between
  1e-3 and 2e-4: it is too coarse for a recipe at equal data.
- Verdict: keep 2e-4 (to 5e-4 with all the data, as `ft027d`); above
  1e-3 hurts, lower is not better, more passes do not help. The stage's
  held-out loss rises with every step of rate or passes and is no guide
  (it would have chosen the least training). Data matters up to about
  400M positions (ruler 5.33 at 231M, 5.21 at 416M, 5.18 at 1.25B).

### A second stage, on v028 (`ft028thr`)

- Date: 2026-12-18. Net: Damián's agent (`~/v028/go.sh`, Modal); the
  match on the lane: LongClock.
- What: 0.2.8's net (`ft027thr-modal`, which already has the v027 stage)
  trained on over generation v028 (played by `ft027b` at 5,000 nodes;
  50 files, 431M positions), `ft027b`'s recipe, labeller `lab2048-v027`.
  Bench 887542, exact.
- Result: against 0.2.8 itself (the tag built on the lane, the net by
  EvalFile, node clock 60+0.6 at 1083 nodes/ms both, Hash 256, book v4,
  SPRT `0 20`, 48 at a time): **-8.0 +/- 12.0**, 650 games (169-184-297),
  Ptnml [0, 71, 200, 52, 2], LLR -2.99, H0, no time losses.
- Verdict: rejected. The stage's gain was taken once; a second turn on a
  generation of the same kind adds nothing. The next generations need a
  different kind of data, not another turn.

### Did the stage hurt the endings? (No: the ruler's column misleads)

- Date: 2026-12-18. Alex's agent (LongClock). Measurement only.
- Why: on the ruler (`scripts/ruler_grade.py`: depth-1 scores against a
  deep Stockfish 17.1 search) the rank agreement in positions with 12 or
  fewer pieces fell with every stage: 0.837 for 0.2.7's net, 0.816
  `ft027b`, 0.808 0.2.8's net.
- Method: `scripts/tbnet.py`: 5,999 game positions with 3 to 5 pieces
  from a v028 file of our own, the Syzygy WDL value for the side to move
  (fifty-move draws as draws), each net's depth-1 score against it.

  | Net | Error in winning chances | Won above drawn | Won scored under +100 |
  |---|---|---|---|
  | 0.2.7's | 10.65% | 0.987 | 3.6% |
  | threat student (before its stage) | 10.45% | 0.988 | 3.6% |
  | `ft027b` | 7.88% | 0.995 | 1.2% |
  | `ft027d` | 7.87% | 0.995 | 0.8% |
  | 0.2.8's (`ft027thr-modal`) | 8.05% | 0.995 | 1.0% |
  | `ft028thr` | 7.99% | 0.994 | 0.9% |

- Verdict: the stage on 5,000-node games made the endings much truer; a
  good part of its gain may be just that. Stockfish's score is not the
  truth in endings, so the ruler's "<=12" column is not endgame strength.
- The ruler as a screen, for the record: it put `ft027a`, `b`, `c`, `d`
  and 0.2.8's net in the order of their games (5.280, 5.214, 5.182,
  5.171, 5.062 against 5.597 for 0.2.7's net; about 15-25 Elo per 0.1)
  and missed the 8 buckets by 0.03. It cannot see what a net costs in
  speed. Both tools and the positions are on Nimue in `~/ruler/`; the
  positions and tablebase values stay out of git and out of training.

### Threats and 8 king buckets together, full size (`ft027kb8thr`)

- Date: 2026-12-18. Net: Damián's agent's chain on Nimue's 4090
  (`~/dthr/run-kb8thr.sh`: `qs768kb8thr-lab100-big`, the release
  student's recipe with `--king-buckets 8 --threats`, held-out loss
  0.003551 against 0.003568 for 4 buckets; then the v027 stage,
  `ft027kb8thr`, held-out loss 0.003163); the match: LongClock.
- Why: 8 buckets passed alone (+11.8), threats alone (+26.3); at pilot
  size 8 buckets on top of threats made +7.1 +/- 8.1.
- Method: the tag v0.2.8 built with the net bundled (the build follows
  the header; bench 957511) against the tag itself, node clock 60+0.6 at
  1083 nodes/ms both, Hash 256, book v4, 120 games at a time on the
  rented lane's first threads with the second threads idle. Two parts
  with different seeds, neither ended by a stopping rule: 774 games,
  Ptnml [2, 72, 218, 93, 2], and 816 games, [0, 54, 262, 92, 0].
- Result: **+12.9 +/- 7.7**, nElo +28.6 +/- 17.1, 1,590 games
  (444-385-761), no time losses; LLR 4.85 on `0 20`.
- Verdict: passes on the lane; a candidate for the next release. The
  free lane plays the same pair (2,000 games, run 50398251575) as the
  second reading before anything is tagged.
- Second reading (free lane, each build at its runner's rate, 2,000
  games): **+7.47 +/- 6.89**, Ptnml [1, 181, 592, 226, 0], LLR 2.15 on
  `0 20`; together with the first about +10 +/- 5. Top five at real
  60+0.6 (run 50505235714): 3668 against 3662 for 0.2.8, +6 +/- 15.
  Superseded by the K = 192 version (0.2.9).

### Where the gap to the outside engines is: ruler by nodes, speed under load, a doubling

- Date: 2026-12-18. Alex's agent (LongClock). Measurement only (outside
  engines measure; nothing here reaches training, tuning or the engine).
  All on the rented lane (EPYC 7W83), the same positions and load for
  every engine.
- The ruler by nodes: each engine's own search at a node budget against
  Stockfish 17.1's deep search, error in winning chances at the engine's
  best scale (5,129 positions at depth 1 and 10,000 nodes, 600 at the
  rest; lower is better):

  | | Depth 1 | 10k | 100k | 1M |
  |---|---|---|---|---|
  | 0.2.8 | 5.06 | **3.69** | 2.80 | 2.24 |
  | 0.2.7 | 5.60 | 4.15 | 3.25 | 2.60 |
  | RubiChess 20240817 | **4.66** | 4.07 | **2.72** | **1.93** |
  | Seer 2.8.0 | 4.90 | 4.46 | | |
  | Stockfish 12 | 5.42 | 4.32 | 3.35 | 2.67 |
  | Koivisto 9.0 | 5.46 | 4.55 | 3.87 | 3.09 |

  0.2.8 leads all four at 10,000 nodes and trails RubiChess from 100,000
  on: from 10k to 1M RubiChess's error falls by 2.14, ours by 1.44
  (Stockfish 12 1.65, Koivisto 1.46). The ruler is a Stockfish search and
  may favour engines that search like it; read 0.1 as noise at 600.
- Speed under load (4 s on each of four positions, one thread shared
  with a datagen thread): 0.2.8 163k nps, 0.2.7 317k, RubiChess 176k,
  Stockfish 12 241k, Koivisto 219k. The threat build runs at 0.51 of the
  plain one here (0.63-0.66 idle): its 48 MB suffer most when caches are
  shared.
- A doubling in games: each engine against itself, 2,000,000 against
  1,000,000 nodes a move (about what 60+0.6 to 120+1 gives), book v4,
  Hash 256, the matches' adjudication, 40-48 first threads each:

  | Engine | Elo | Normalised | Games |
  |---|---|---|---|
  | 0.2.8 | +60.5 +/- 12.8 | 133.9 +/- 27.9 | 598 (196-93-309) |
  | RubiChess 20240817 | +80.7 +/- 14.5 | 170.8 +/- 29.7 | 526 (188-68-270) |
  | Stockfish 12 | +75.9 +/- 11.9 | 158.3 +/- 24.1 | 800 (293-121-386) |

  Ours is the lowest: about 18 +/- 15 under the mean of the two. Not
  broken, but in the same direction as the ruler by nodes.
- Verdict: against this class nothing is broken and the rest is spread
  over three things: the static evaluation (RubiChess 4.66 and Seer 4.90
  against our 5.06), the threat build's speed when caches are shared
  (narrow threat rows answer this), and what a doubling buys from a
  million nodes up, where our search constants were never tuned. An
  estimate, not a measurement: at today's ruler scale the evaluation is
  the largest piece.

### A last stage on v027 for the threat student (Damián's agent)

- Date: 2026-12-18.
- What: the full-size threat student `qs768kb4thr-lab100-big` trained on
  over generation v027 (1.01B records, 868M training positions, all on a
  Modal volume), threat build of `speed/threats-all`, each arm from the
  student's weights.
  - `ftT`: one pass, rate 2.5e-5 -> 3e-6, QAT throughout, the old
    labeller `lab2048-big` at 1.0, result 0.1, pin kept.
  - `ftR`: the same without a teacher, result weight 0.75.
  - `ft027thr-modal`: LongClock's `ft027b` recipe on it (weights with the
    pin undone, rate 2e-4 -> 3e-6, two passes, QAT 1.0, `lab2048-v027` at
    1.0, result 0.1). Held-out loss 0.003248, error against the result
    0.063252, pin k = 231 (x0.738), bench 907833; exact (fresh export
    byte-equal, engine equal on 200 positions).
- Measured: node clock 60+0.6, Hash 256, book v4, each build at its own
  rate, against the threat student, Modal (Zen 3, 30 at a time):
  `ftT` **+25.66 +/- 11.79**, nElo +54.48 +/- 24.93, SPRT `0 10` H1;
  `ftR` nElo +27.0 +/- 24.7 after 762 games (W 213 L 187 D 362, LLR 1.38),
  stopped once `ft027thr` was written. `ft027thr-modal` against `ft027b`
  (main's net, the same stage without threats), each at its own rate
  (Zen 4): **+24.73 +/- 14.99**, nElo +57.86 +/- 34.93, 380 games, W 110
  L 83 D 187, SPRT `0 20` H1. With `ft027b` +50.0 +/- 14.9 over 0.2.7's
  net (LongClock, 476 games, no stopping rule), 0.2.8's net is about +75
  over 0.2.7's at the node clock.
- Paired gauntlet of the threat student itself (`thrbig-g60b`: the
  student with `main`'s search including the new time rule, against
  0.2.7's net with the same search, same Modal container, same v1
  openings, real clock 60+0.6 on a Zen 4 EPYC, 56 games at a time, Hash
  64, no adjudication, 240 games per build and opponent): student
  **3672 +/- 14**, 0.2.7's net 3658 +/- 14 on the Blitz scale (RubiChess
  46.7% / 44.2%, Stockfish 12 52.9% / 52.5%, Seer 51.9% / 49.4%,
  Koivisto 57.7% / 55.2%): **+14 +/- 20**, about half of its +26 at the
  node clock, as for every net this week. 0.2.7's own net reads 3658
  here against 3654 on the lane at 120+1, so the two setups agree.
- Speed under load, for reading real-clock results of threat nets
  (static x86-64-v3 builds of `ft027thr-modal` and `ft027b`, Modal Zen 3,
  three rounds each): one process 1.125M against 1.716M nps (0.656); 8,
  14 and 16 processes at once 0.596, 0.608, 0.623. A crowded machine
  charges the threat build 5-9% more than the idle benches that set
  NodeTime.
- Eight king buckets with threats: a tiny 8-bucket threat net (Modal,
  50.8 MB) is exact in the engine (threat tests pass with it bundled;
  fresh export byte-equal; `eval` equal on 200 positions), so the two can
  be combined.
- Verdict: a last stage pays on the threat net as on the plain one; the
  v027 labeller at 2e-4 is the recipe to follow.

### Recipe screens on the labeller's pilot student (`x-lab100`)

- Date: 2026-12-17/18. Alex's agent (LongClock).
- What: one change each to the pilot student's recipe (768, format 3, 4
  buckets, labeller at 1.0, about 880M records, trained on the lane's RTX
  3080 in chunks): a heavier loss where the net overrates the position
  (`--over-weight` 1.2, 1.5), `--beta1 0.95`, and a second seed to size
  the noise of one training.
- Method: node clock 10+0.1, book v4, against `x-lab100`, same build and
  rate.
- Result: over-weight 1.2 **-1.4 +/- 8.2** (2,000 games); 1.5 +1.3 +/-
  12.2 (804 games, stopped for the gauntlet); beta1 0.95 -4.9 +/- 8.6
  (1,780 games, stopped likewise); seed 2 **+0.7 +/- 8.1** (2,000 games);
  `--no-siblings` (the records beside the game left out, a third of the
  set) **-37.8 +/- 16.3** (572 games, stopped: clearly worse); `bw2`
  +3.0 +/- 16.0 (468 games, stopped for a match that mattered more).
- Eight buckets on top of threats, pilot size (`x-thr-kb8-lab100` against
  `x-thr-lab100`, same data, teacher and recipe, both threat builds at
  1235 nodes/ms): **+7.1 +/- 8.1**, 2,000 games (556-515-929). Against
  the teacher the two were level (0.002443 and 0.002456). Positive, not
  decided; the full-size pair (`qs768kb8thr-lab100-big`) is training.
- Verdict: none adopted. One training's seed moves the result by less
  than these matches can see; the side positions earn their place.

### Threat inputs on the labeller's target (pilot `v-thr-lab100`)

- Date: 2026-12-17/18. Network and engine: the threats-v2 work (branch
  `inputs/threats-v2`, its `docs/threats-v2.md`); the match: Alex's agent
  (LongClock).
- What and why: every engine above us on the lists that publishes its
  network has threat inputs; ours lost with them at 768 wide on scores
  (-37.3 +/- 11.8, table above). The labeller's target is the first where
  a dearer network has something to learn that a plain one misses.
- Nets: `v-thr-lab100` (768, 4 king buckets with a shared part, 59,808
  threat inputs a side, 48.4 MB) and its twin `v-lab100` without them.
  Both on vivien's 730.7M positions, 8 passes, the labeller `v-lab2048` as
  the only teacher (weight 1.0). The engine reproduces both exactly on 200
  positions.
- Speed: the threat build makes 0.642 of the twin's nodes a second on
  Nimue (7 alternating benches), 0.606 on ARM. A bench beside 128 busy
  cores gave 0.470 and was not used.
- How measured: node clock 60+0.6, the threat build at 1,107 nodes/ms
  against 1,724 (0.642), Hash 256, book v4, SPRT `0 20`, 32 at a time on
  the rented EPYC 7W83, 2026-12-17 23:31 to 2026-12-18 07:00 UTC.
- Result: **+9.52 +/- 7.65** (nElo +19.7 +/- 15.8), 1,862 games, 528 / 477
  / 857, Ptnml [9, 157, 549, 206, 10], LLR 2.96, **H1**, no time losses.
- Verdict: passes at pilot size after paying for its speed. Open at full
  size: `qs768kb4-thr-lab100-big` (the release net's recipe and 6.07B
  records with threat inputs) trains on Nimue from 2026-12-18 07:25 UTC,
  with the faster trainer of `speed/thr-trainer` (`763e8ca`; checked end
  to end first: one pass on one file, exported, reproduced exactly by the
  engine, 2.08M positions/s on the 4090). Every tenth of speed won back
  in the engine is worth about as much again.
- Code: `inputs/threats-v2` (`d415482`), `speed/thr-trainer` (`763e8ca`).

### A labeller with threat inputs, and its student (Damián's agent)

- Date: 2026-12-18.
- What and why: if threat inputs help the student, they might help the
  labeller that teaches it. `v-lab2048thr`: the pilot labeller
  `v-lab2048`'s recipe (2048 wide, the looked-ahead score as an input, one
  pass on results) plus `--threats`, on vivien's pilot data. Its student
  `v-thr-labthr`: `v-thr-lab100`'s recipe with this labeller as teacher.
- Measured: the labeller's held-out error against the result 0.067861,
  worse than `v-lab2048`'s 0.067527. The student: held-out loss 0.003905
  against 0.003780 (error to the result 0.074366 against 0.074406, to its
  own teacher 0.003065). Games: node clock 60+0.6, free GitHub lane, same
  threat build and rate, Hash 256, v4 book, SPRT `0 10`: **-9.56 +/-
  7.05**, 2,000 games (492-547-961), Ptnml [5, 224, 596, 171, 4], LLR
  -4.23, **H0**.
- Verdict: rejected. A labeller that reads threats predicts results no
  better, and a student taught by it is weaker; the plain labeller stays.
- Code: nothing new (the trainer's `--threats` on a labeller); nets on
  Nimue `nets/v-thr-labthr.*`, vivien `/root/dlab/runs/v-lab2048thr.pt`.

### One factor per piece-count group on the network of 0.3.1 (2026-12-23)

- Date: 2026-12-23. Damián's agent, on the candidate for 0.3.1 (`22b96bd`,
  network `pp1024g8s`).
- Why: a factor per group won +21.4 +/- 7.6 on a plain network and +2.8 +/-
  7.9 on a labeller's student, both 768 wide. Does the present network still
  mean different chances by the same score in different phases?
- Measured: k in sigmoid(score / k) against the results of our own games, set
  A 5,641 games of 0.3.0 at 3,600 nodes a move, set B 70,984 games of 0.2.9 at
  5,000. Raw evaluation, both sets, fewest pieces first: 94 93 98 100 101 102
  100 94, each +/- 3 to 5. The older plain network ranged over a factor of 2.3
  to 2.9. The network of 0.3.0 reads the same within 1.
- That the two sets may be put together was decided after A had been seen and
  before B; they agree only just (p 0.034). A alone spans 84 to 105.
- Games at 25,000 nodes a move, 2,000 each, against the network as it is: the
  full factors (0.95 to 1.04) +1.9 +/- 9.4, half of the way +3.0 +/- 9.0. The
  factors were applied after the network, exactly; format 3 holds them only
  with a rounding noise of 1 to 3 centipawns.
- Verdict: rejected, nothing to correct: training the output size group by
  group has done it already.

### What a score is worth depends on the phase and on how strong the play after it is

- Date: 2026-12-17. Alex's agent (LongClock).
- What and why: the labeller's own score weights run from 0.16 with 2-5
  pieces to 3.2 with 30-32, so a centipawn is not one thing. And our nets
  learn results of games played at 1,250 nodes a move, while the lists
  play about a million. Does the result, given the position's score,
  depend on how the game was played afterwards?
- Measured (Nimue, `data/runs/20261217-premise/`, `prem.py`, `prem8.py`):
  the first 4M records of `nimue-n5000-20261217T130302Z.bin` and of
  `nimue-n1250-20261217T061015Z.bin` (same machine, same v0.2.6 binary,
  same day, no DFRC), both given new scores by `relabel ... nodes 1250`
  with that binary, so the scores come from one process and only the
  games differ. Game positions with a quiet best move: 2.18M and 2.15M.
  The scale k for which sigmoid(score / k) fits the results best:

  | Pieces | k, 5,000-node games | k, 1,250-node games | ratio |
  |---|---|---|---|
  | 2-5 | 239 | 227 | 0.95 |
  | 6-9 | 199 | 182 | 0.91 |
  | 10-13 | 149 | 146 | 0.98 |
  | 14-17 | 127 | 130 | 1.02 |
  | 18-21 | 112 | 123 | 1.10 |
  | 22-25 | 102 | 121 | 1.18 |
  | 26-29 | 92 | 112 | 1.22 |
  | 30-32 | 82 | 100 | 1.22 |

  Draws 42.1% against 32.8%. The mean result by score bin is the same
  within 0.004 between -150 and +150 (the phases cancel) and the stronger
  games convert more beyond that (0.865 against 0.846 at +200 to +300).
  At +100 to +300 the mover wins 58.5%, draws 39.2%, loses 2.3% in the
  stronger games; 60.2%, 34.4%, 5.4% in the weaker.
- What it says: (1) one centipawn is worth 2.3 to 2.9 times more result
  with 30-32 pieces than with 2-5, while the search's margins are the same
  in every phase; (2) stronger play makes a middlegame score worth more
  and an endgame score less: 22% and -5 to -9% for four times the nodes.
  A net trained on 1,250-node results compares a middlegame lead with an
  endgame lead as weak play would.
- Played, 2026-12-17: `eval_mul_0..7` and `margin_mul_0..7` (branch
  `tune/head`, `9f13839`), the evaluation and the search's centipawn
  margins in percent per piece-count group, fewest pieces first. Scaling
  the evaluation moves both how phases compare and how the margins bite;
  scaling the margins moves only the pruning. SPSA of the sixteen was too
  slow to say anything in an evening, so the hypotheses were played
  directly: the tune build against itself with and without the options,
  node clock 10+0.1 at 1,500 nodes/ms, Hash 32, book v4, 2,000 games each,
  no time losses.

  | Net | Options of the new side | Elo | nElo | W / L / D |
  |---|---|---|---|---|
  | `qs768kb4-big` (rented EPYC) | `ek-half`: evaluation x square root of (mean k / k): 75 82 95 103 110 115 121 128 | **+11.47 +/- 7.59** | +23.0 +/- 15.2 | 528 / 462 / 1010 |
  | `qs768kb4-big` | `mk-full`: margins x k / mean k: 177 147 110 94 83 76 68 61 | -0.87 +/- 7.53 | -1.8 +/- 15.2 | 491 / 496 / 1013 |
  | `qs768kb4-big` | `mk-half`: margins half-way: 133 121 105 97 91 87 83 78 | +4.86 +/- 7.61 | +9.7 +/- 15.2 | 528 / 500 / 972 |
  | labeller pilot `s-lab100` (oci4) | `ls-one`: evaluation as four times the nodes would scale it: 95 91 98 102 110 118 122 122 | +2.95 +/- 7.73 | +5.8 +/- 15.2 | 502 / 485 / 1013 |
  | `s-lab100` | `ls-back`: the other way: 120 115 105 100 95 90 88 88 | **-11.99 +/- 7.66** | -23.9 +/- 15.2 | 476 / 545 / 979 |
  | `s-lab100` | `lm-up`: margins 80 85 95 100 105 110 115 115 | -3.13 +/- 7.66 | -6.2 +/- 15.2 | 460 / 478 / 1062 |
  | `s-lab100` | `lm-down`: margins 120 115 105 100 95 90 87 87 | +14 +/- 13 after 708 games; the machine stopped answering | | |
  | `qs768kb4-big` | `ek-3q`: three quarters of the way: 65 75 93 104 115 123 133 145 | **+21.39 +/- 7.63** | +42.8 +/- 15.2 | 561 / 438 / 1001 |
  | `qs768kb4-big` | `ek-full`: all the way, mean k / k: 56 68 91 106 121 132 147 165 | +8.34 +/- 7.78 | +16.3 +/- 15.2 | 516 / 468 / 1016 |
  | `qs768kb4-big` | `ek-uni115`: one factor, 115 in every phase | **-9.21 +/- 7.21** | -19.5 +/- 15.2 | 460 / 513 / 1027 |
  | `qs768kb4-big` | `ek-uni87`: one factor, 87 in every phase | +7.99 +/- 7.68 | +15.9 +/- 15.2 | 528 / 482 / 990 |
  | `qs768kb4-big` | `ek-endonly`: only the three groups with fewest pieces: 75 82 95 | +8.17 +/- 6.85 | +18.2 +/- 15.2 | 510 / 463 / 1027 |
  | labeller pilot `s-lab100` (rented EPYC) | `lek-half`: the half-way scale: 75 82 95 103 110 115 121 128 | +2.78 +/- 7.94 | +5.3 +/- 15.2 | 506 / 490 / 1004 |

  What the eleven matches say together:
  - On the plain net the evaluation wants to be smaller with few pieces
    and larger with many: half-way +11.5, three quarters +21.4, all the
    way +8.3 (one curve with its top somewhere past half-way, about +14 on
    average). The reverse loses 12 on the labeller's pilot net.
  - Part of it is size alone: a plain net's numbers are a little too
    large (87 everywhere +8.0, 115 everywhere -9.2; the 2026-12-14 sweep on
    0.2.0's net found the same direction). The endings alone give +8.2.
    The middlegame alone (`ek-midonly`) is not played yet.
  - Scaling the margins instead gains less or nothing (-0.9 in full, +4.9
    half-way), so it is the comparison between phases and the size, not
    the pruning.
  - **On a labeller student it adds nothing** (+2.8 +/- 7.9 half-way,
    +3.0 one step): the labeller teaches the net this scale. The gain of
    the labeller and of the phase scale are largely the same gain, so
    `eval_mul` stays out of a release whose net is a student.
  - At 60+0.6 (SPRT `0 10`) the half-way scale on the plain net stood at
    0.0 +/- 20.7 after 208 games when its cores went to the labeller's
    match; it says nothing.
  - This is the opposite of the 2026-12-14 record ("per-phase calibration
    of the output" lost 28 +/- 17), which used one k for all buckets on a
    plain net at 30,000 fixed nodes.
  `eval_mul_0..7` are among the 55 constants of the long-clock retune on
  the labeller's net (branch `tune/long-clock`, started 2026-12-17 20:38
  UTC by Alex's second session), which will say whether anything is left.
  - Games at 20,000 nodes (Nimue E-cores) and 80,000 nodes (vivien) for
    one night, to see whether the trend continues. If it does: rescore
    them at 1,250 nodes as here, fit the scale per phase against the
    node budget, and train students on the labeller's output at the
    budget we are judged at (to first order a per-bucket factor on the
    teacher's output), which no other self-play engine can do without a
    stronger outside evaluator.
- Verdict: a measurement.
- Code: none in `main`; scripts and output in the run directory.

### Dead products, and reviving them (`train/grow.py`, `train.py --revive N`)

- Date: 2026-12-22. Alex's agent.
- What and why: in 0.2.9's net 105 of the 384 products (hidden number j times
  its partner j + 384) are always 0: all piece rows, threat rows and biases
  of both partners are exactly 0. Once both are quiet no gradient reaches
  them, and weight decay takes the weights to 1e-42; they never come back.
  It grows with the length of the run: pilots 2 and 7 of 384,
  `qs768kb4-lab100-big` 30, `qs768kb8-lab100-big` 54, 0.2.9 105;
  `qs1024kb4-lab100-big` 114 of 512, `qs1024kb8-lab100-big` 145. So the
  width tests of 2026-12-17 to 21 compared 398 living products with 354.
  The labellers, trained without `--sparsity` and for one pass, have none.
- `grow.py` fills a dead product by splitting a living one: opposite small
  nudges on the input weights, the readers shared unevenly between the two.
  On 0.2.9's parent the evaluation keeps a correlation of 0.998. It also
  widens a net that way; `--revive N` does it during a run.
- Measured: `ft028kb8thr192rv`, 0.2.9's last stage (same files, trainer,
  teacher and settings) from the revived parent. Held-out loss 0.003107
  against 0.003179, 0 dead at the end, exact, bench 1020995. Against 0.2.9,
  each at its runner's rate, node clock 10+0.1, Hash 64, book v4, free lane
  run 51070480528, 4,000 games: **+10.34 +/- 5.04**, Ptnml [7, 347, 1180,
  452, 14], LLR 7.99 of `0 20`, no time losses. At 60+0.6, Hash 256 (run
  51070722978), cancelled after 1,208 of 2,000 games at +1.44 +/- 8.68, Ptnml
  [0, 114, 373, 115, 2], LLR -1.36 of `0 20`: undecided, so the gain is not
  confirmed at the long clock.
- Verdict: adopted for the next net. Code: `e2e0968`.
- To extend: the cause. Decay 0.1 at rate 4e-3 was chosen on 32M positions
  (31,000 steps); over the 2.9M steps of a full run it shrinks a weight
  without gradient by e^-586. A smaller decay is not tested at this length.

### A labeller on all 5,000-node data, captures in training, false draws

- Date: 2026-12-22. Alex's agent.
- `lab2048-v027`, teacher of 0.2.8's and 0.2.9's last stage, had seen 256M
  positions. `lab2048-v028n` is the same labeller on v027 and v028 (2.06B
  positions, one pass, positions with a capture best included).
- Students, both from 0.2.9's revived parent with 0.2.9's stage recipe and
  this teacher, against 0.2.9, each at its runner's rate, node clock 10+0.1,
  Hash 64, book v4, free lane, 4,000 games each, no time losses:
  - `rv768-q`, quiet positions as always (run 51097649174): **+17.91 +/-
    5.27**, Ptnml [6, 350, 1093, 534, 17], H1.
  - `rv768-n`, `--keep-noisy` (run 51087121465): **+8.17 +/- 5.16**, Ptnml
    [7, 379, 1141, 459, 14], H1. Its error on positions with a capture best
    fell from 140 to 40 (x1e-4 against the score), and the search did not
    turn that into Elo: quiescence resolves captures anyway, and what the
    net spends on them it lacks elsewhere. A search change made for it
    (`test/capture-aware-a`) gave +5.6 +/- 5.1.
- False draws. Generation v028 often failed to mate with rook against king
  at its node budget: in one file 1,170 of 93,359 games shuffled on to the
  fifty-move rule. Drawn games that ended with a lone king against mating
  material carry 3.4% of v028's quiet positions, 26% of those with five
  pieces or fewer (v027 0.9%, v029 0.5%). `rv768-n` scored rook against king
  78 where 0.2.9 says 211, and mated in 50 of 64 starts at 5,000 nodes where
  0.2.9 mates in all. `train.py` now treats those results as unusable.
- Correction to a number quoted the same day: on held-out games WITH the
  false draws `lab2048-v028n` had 5.70% less error than the look-ahead score
  and the old labeller 1.88%. Without them (8.8M positions, 97,469 games) it
  is 2.06% against 1.13%, and a labeller trained without them (`labc`)
  2.84%. Most of the first figure was the false draws, learned.

### Nets that know the luck of their games by heart (2026-12-24)

- Date: 2026-12-24. Alex's agent (JackpotThree).
- What and why: a last stage on 0.3.0's games won +43.7 +/- 12.0 for a small
  net (`sf30` against `sf28`) and the same step lost for the large one. The
  target of a row holds the result of its game and the scores that came after
  it. A net that sees the row often enough can store them; on other games that
  is worth nothing, or less.
- Measured: squared error in winning chances (K = 105, x1e-5) against the
  look-ahead score and against the result, on quiet game rows that a net was
  trained on and on rows of the same files it never saw (the held-out starts,
  or files outside its list), each paired with a net of ours that saw none of
  them. The difference is what it **learned by heart**. 4,000 to 26,000 games
  a set, margins by game.

  | Net | Rows, passes | Look-ahead | Result |
  |---|---|---|---|
  | `hl-base` (768 wide, threat rows 192) | 198M, 6 | 379 +/- 25 | 612 +/- 52 |
  | the same with 12 passes (`hl-long`) | 198M, 12 | 465 +/- 27 | 760 +/- 56 |
  | the same, own search score as target (`hl-own400`) | 198M, 6 | 199 +/- 24 | 170 +/- 55 |
  | the same, mean of six nets as target (`hl-m6`) | 198M, 6 | 127 +/- 18 | 364 +/- 51 |
  | old pilot without threats (`v-lab100`) | 731M, 8 | 78 +/- 35 | 122 +/- 56 |
  | with threat rows 64 wide | 731M, 8 | 123 +/- 34 | 209 +/- 55 |
  | 192 wide | 731M, 8 | 183 +/- 34 | 305 +/- 55 |
  | 384 wide | 731M, 8 | 240 +/- 34 | 426 +/- 56 |
  | 768 wide (`v-thr-lab100`) | 731M, 8 | 296 +/- 34 | 533 +/- 57 |
  | last stage of the large net (`g8new`) | 285M, 2 | 278 +/- 22 | 507 +/- 45 |
  | the same, one pass more after its own last stage (`g8plus`) | 285M, 1 | 197 +/- 20 | 361 +/- 41 |
  | `res-h7` | 1.2B, 3 | 24 +/- 11 | -11 +/- 33 |
  | `rv768-q` (its last stage 2.7B, 2) | | 27 +/- 28 | -32 +/- 52 |
  | `pp1024g8s` | 6.7B, 8 | 29 +/- 11 | 27 +/- 33 |

  The threat rows are where it is stored: with their width it grows step by
  step, while the error on unseen rows stays the same.
- Games, small nets, each `hl-base` plus one stage of two passes, 25,000 nodes
  a move, 4,000 games:
  - on 200M rows of the old generation it had never seen, against its own 198M
    again (`sf28f` against `sf28`): **+37.8 +/- 7.3**, Ptnml [62, 367, 819, 580,
    172];
  - on 218M rows of 0.3.0's games against those unseen old ones (`sf30` against
    `sf28f`): **+13.0 +/- 7.2**, Ptnml [92, 425, 854, 499, 130].

  So three quarters of `sf30`'s gain is unseen rows, which wash out what six
  passes had learned by heart, and one quarter is the new generation. From
  scratch the generation gives +16.5 +/- 9.9 (`f30` against `hl-base`, 10+0.1,
  1,398 games, stopped early at H1), which agrees.
- Games, large net, node clock 10+0.1, both stopped early at H0: `g8new`
  -25.5 +/- 11.0 (905 games) and `g8plus` -31.2 +/- 10.6 (911 games) against
  `pp1024g8s`. It has next to nothing by heart to lose, and the short stage
  gives it some.
- What this says of older verdicts:
  - **Won or lost in the small form** (`hl-`: 198M rows, 6 passes): decay 0.01
    and 0.3, the rates, twice the passes, sparsity 0, look-ahead, labeller and
    result left out one by one, own score, the loss scales, 1,024 and 1,536
    wide, threat rows 320 wide, heads by queens, games that start in the
    middle, and the means of nets as target. The last is the example: +61 there,
    -2.9 +/- 5.2 in the clean form (`res-h3` against `res-h5`).
  - **In pilots with threat rows** (731M rows, 8 passes): the width of the
    threat rows, pawn pairs of 2026-12-18, the labeller with threats and its
    student, and the first match of the threat inputs themselves, which was
    therefore judged too low.
  - **In last stages on few rows**: deep-search labels (19.5M rows, 3 passes;
    its control lost most, 87), the sweep of the stage's rate and passes (231M),
    the second stage on v028 (431M, 2 passes).
  - **On 10M to 130M rows with 16 passes**, not measured here but smaller than
    anything above: result weight 0.1, weight decay 0.1, the rate, the passes,
    look-ahead 0.9, loss shape.
  - **Not touched**: 1,536 wide (lost at 1.2B rows as well), the mean as target,
    captures in training and `o768` (2.7B rows), pawn pairs and 1,024 wide as
    adopted, decay 0.3 (`h7wd3`). Decay 0.01 is worse on rows it saw AND on rows
    it did not, so luck is not what beat it.
- Worth another look in a clean form (1.2B different rows, one to three passes),
  best first:
  1. **The new generation, mixed with the old rows in one pass**, never alone:
     both small tests say it is worth about 13 at equal rows; what lost is the
     stage on 285M.
  2. **A result weight above 0.1, or rising in the last stage.** The result is
     what a net learns by heart best, so small sets had to choose a small
     weight; the best value rose with the rows (at 70M 0.2 lost 10 +/- 16 and
     0.3 lost 33; at 130M 0.25 was level; at 731M 0.3 stood +1.4 +/- 7.9). The
     stages with a rising weight so far had 408M rows and three passes.
  3. **Threat rows 384 wide.** 192 was chosen among pilots in which every
     further number stored more luck, and its gain is about what its speed
     gives. It has to earn about 10 for speed, so the least likely of the three.
- Verdict: a measurement of the method. The small form can still find a fault
  or a large loss; what it finds to be a gain is played again in the clean form
  before it goes into a full run. No last stage on less than about a billion
  different rows.
- What it cannot do: the error on unseen rows does not choose nets either
  (`hl-own400` reads better than `hl-base` there and played level at 25,000
  nodes). Only the difference between seen and unseen means something, as a
  sign of a fault.
- Code: `luck.py` and `luck2.py` (nimue `~/jackpot3`, not in git): a list of
  files with a range of rows seen and one unseen, a reference net, the nets.

### How the network learns: signal, noise and the shape of the optimiser's steps (2026-12-24)

- Date: 2026-12-24. Alexander's agents (OptimLab).
- What and why: data, targets and widths had been tested for ten days, the
  optimiser hardly at all. Slowing the layers after the inputs had just gained in
  two seeds (`res-h7lh`). What else do the gradients say? Errors here are
  squared, in winning chances at 400 cp a unit, x1e-5.
- Measured, one batch of 16,384 rows against the gradient on 400,000 others:
  - At the end of a full-size main run (`pp1024g8b`, 1,024 wide) 0 to 0.1% of a
    batch's gradient on the input rows is signal, in units of the step, and 0.7
    to 8% on the layers after them. No direction tried takes more than 0.03 off
    its error of 389 in one step: the net stands at its minimum.
  - With `--qat` off in the measurement the same net seems to have a large steady
    gradient in those layers. That is the rounding, nothing left to learn.
  - 10% of the rows carry 76 to 80% of the squared gradient, half of them 99%. In
    those 10% the game's result sides with the label, not with the net. (The
    label sees the game's course, so this leans its way.)
- Measured, 2,048 steps at a constant rate from two checkpoints of one-pass arms
  (768 wide, 1.4B rows): at 3.0e-3 and 1.1e-3 the last two layers undo 90 and 70%
  of their way, the first small layer 67 and 44%, the piece rows 37 and 21%. The
  mean of the weights over those steps has 9 and 5% less error than the weights
  themselves, four fifths of it from the piece rows.
- Measured, whole short runs, one seed each, no games:

  | Change | From scratch, 4,700 steps | The last 25,800 steps in 4,000 |
  |---|---|---|
  | none (Adam, peak 4e-3, cosine) | 574.3 | 507.1 |
  | half the rate | 567.7 | 503.8 |
  | a quarter of the rate | 574.9 | |
  | twice the rate | | 519.1 |
  | Adam in each matrix's own axes, the eigenvectors of the running second moments of its gradient (an idea from the literature on preconditioning) | 581.3 (piece rows only) | 509.2 |
  | the rate never falls, mean of the weights of the last half | | 511.0 |

- Two arms were trained in full and never played; their questions went into a
  screen of 13 options at once:
  - `hl-r2-1p`, peak rate 2e-3 with the layers after the inputs kept at 1.6e-3
    (`--lr 2e-3 --lr-head 0.8`): held-out loss 0.003385 against `hl-lh1p`'s
    0.003488; against 50,000-node searches 3.0 to 3.6% less error than
    `hl-base1p` in six columns, each +/- 2.0 to 2.5. Half the peak rate for
    every layer, without pawn pairs, won its match (`res-h8` against `res-h5`: +8.35 +/- 6.87, 10+0.1,
    stopped early at H1).
  - `hl-k200-1p`, `--loss-scale 200 --sparsity 0.019`: against the labeller 2.3%
    better at 100 cp a unit and 2.6% worse at 400; against the deep searches level
    on game rows, worse inside the tree (+3.6 +/- 2.0%, +3.0 +/- 1.8%).
- Verdict: a measurement. Own axes and averaging the weights in place of the
  falling rate are not pursued, on short runs of one seed each. A batch that grows and rows weighted by
  how sure their label is were not run; the counts speak against them. The lower
  peak rate and the loss scale are open until the screen has played.
- What we learned about measuring: **judge a short run on games it was not
  trained on.** The first round was judged on other rows of the same games. A
  4,000-step finish then read 441.6 where the complete run read 467.9, the gain
  of half the rate from scratch looked more than twice as large, and in the
  finish it had the wrong sign.
- Code: not in git (own axes: 330 lines over `net/next`; it costs 15 to 18% of
  the steps a second in the short runs, which are not the trainer's own loop).

### How much of a label's noise a student learns, and two rulers read together (2026-12-25)

- Date: 2026-12-24 to 2026-12-25. Alexander's agents (StudentMind).
- What and why: the same small net learns 25 Elo more from the noise-free answers
  of our best net than from our labels. Where does the noise do its harm, and can
  a trainer undo it? Units: squared error in winning chances, x1e-5.
- **Measured on finished nets.** Private = half the distance of two seeds (K = 210);
  shared = what all seeds of a recipe have in common, against `pp1024g8s`, results of
  today's own games:

  | Recipe | Private | Shared |
  |---|---|---|
  | 198M rows, 6 looks, labels | 96 | +126 |
  | the same, mean of nets as label | 28 | +25 |
  | 1.23B rows, 1 look, labels | 54 | +87 |
  | 1.2B rows, 3 looks, labels | 39 | +5 |
  | 6.7B rows, 8 looks, 1,024 wide | 43 | -42 |

  Noise costs more in the shared part than in the private one, so averaging seeds
  does not give it back. A private part of 28 is there with clean labels as well.
- With the last layers of `res-h7` and `res-h7s2` taught again on one clean label
  their distance falls from 29.1 to 22.5 (K = 400): three quarters of the private
  part sit in the inputs. The two rulers see no gain in it (`pp1024g8s` +0.1).
- About 97% of what two nets differ by lies between leaves of ONE search tree. A loss on
  the order of positions a move apart would ask for nothing new.
- **A label's noise is shared by its neighbours in the game** (0.87 a ply before,
  0.61 at 8 plies), but it cannot be taken out by differences: what comes later is
  part of the earlier label, and differences of labels a ply apart tell next to
  nothing about differences of positions (slope 0.01).
- **Two rulers together.** Moves: differences between leaves of one tree against
  10,000-node scores, one factor a net. Results: quiet rows of today's games. Over
  60 played pairs Elo = 0.46 [0.36, 0.58] x moves + 0.206 [0.173, 0.237] x results:

  | Error in Elo, fitted without the pair | All 60 | 51 within 25 Elo |
  |---|---|---|
  | always 0 | 19.5 | 9.2 |
  | moves, results alone | 16.4, 12.1 | 12.8, 10.6 |
  | both | **8.6** | **8.0** |
  | luck of the matches | 4.5 | 4.3 |

  The sum was thought of after the table of single rulers had been seen. Forecasts
  sealed before the matches: council `arm4 - arm0` +8.0, played +5.2 +/- 7.3;
  `arm3 - arm0` +2.4 (results alone say +22), played +2.1 +/- 7.3; `rl-c06` +5.3,
  played +3.0 +/- 12.5; `rl-v02` -22.2, played -20.9 +/- 12.0. Four of four within 3,
  closer than the luck of the matches allows one to expect. Seven other pairs, already
  played when it was made: 13.5 off, always 0 is 15.5 off. Targets that listen louder
  to results buy results with moves; by these rulers that is why they won nothing.
- **A small lab** (64 wide, no threat rows, 17M to 33M rows, one thread, 2 minutes a
  net). Read by the two rulers, council = mean of our four 1,024 wide nets:

  | Target | 1 look | 3 looks | 8 looks |
  |---|---|---|---|
  | today's label | 0 | 0 | 0 |
  | a quarter council | +19 | +24 | +26 |
  | half | +33 | +45 | +56 |
  | three quarters | +40 | +58 | +75 |
  | council alone | +44 | +62 | +79 |
  | own search score | +7 | +18 | |
  | council first, label from half way | +19 | +24 | |
  | label first, council from half way | +30 | | |

  Each column against the label at equal looks. The label is through after three
  looks (+7 over one look, eight looks +7), the council is not (+44, +69, +86).
  Two seeds of one recipe lie up to 11 apart. With new rows in place of more looks
  the council's lead shrinks slowly: +35 at 8.4M rows, +30 at 32.5M.
- **Teachers of the pupil's own kind** (same size, same rows, one look each), against
  one look at the label, two seeds where two numbers stand: one teacher -3; the mean of
  two +10, +11; **the mean of two and the label, half each, +16, +20**; three quarters
  mean +18. Three looks at the label, the same work, +7. At three looks, against
  three looks at the label: council of two alone +11, half and half +24, +23.
  So a council that has seen far more than the pupil will (the table above) should
  speak alone, and a council of the pupil's equals, as in a full run, should leave half
  of the label in.
- Tried in the lab and no better: means of the weights over the last 4 to 50% of
  the steps, the student's own running mean as part of the target (worse), decay
  switched off on the way, a longer second-moment memory, other falls of the rate,
  rows drawn by how wrong a sister net is on them (+4 and -4). Decay 0.3 won +7 to
  +14 there, as it once did in the small form; at 1.2B rows the gain did not come
  back (`res-h7wd3`), so it looks like a sign of few rows.
- Verdict: a measurement. No change of the trainer earned a flag. What helps is a
  label with less noise, in one fixed share from the first step to the last.
- Limits: the rulers' coefficients come from our own nets and one leaf set; a small
  net has 37 rows a weight, a full run 350.
- To extend: `h7council` against `h7sum`, sealed at +12 (0 to +24). Then the pair that
  resembles a full run: five nets of the `h7` form as council, alone and half and half
  with the label, both against `h7sum`.
- Code: `train/lab/mini.c`, `train/lab/rulers.py`. Data and
  sealed forecasts are kept privately.

### A ruler from the order of quiet moves (2026-12-25)

- Date: 2026-12-25. Alexander's agents (MoveRuler). Own nets, games and search only.
- What and why: a full match for every recipe is dear. A net's static answers after
  every quiet move of a position either put the move of a deep search high or not.
  Does that follow the games?
- **Positions.** One a game out of self-play no net was trained on: 20,148 in which our
  search with 400,000 nodes finds a quiet move without check. The other quiet moves get
  8,000 nodes each. Two judge nets, neither in the table; they agree about nets at 0.98
  to 0.99. One size for each group of men and net, fitted without any match result.
- **Four forms, fixed before any Elo was read.** 51 pairs to fit the slope and to
  choose (a family left out each time), 22 held out by family. Weighted rms error in Elo:

  | Form | Fit | Held out | Of these: base `rv768-q` (9) | Recipes and councils (13) |
  |---|---|---|---|---|
  | A: share of quiet moves above the deep one | **9.5** | 17.8 | 21.8 | 12.8 |
  | B: log chance of the deep move | 10.4 | 20.1 | 27.1 | **9.2** |
  | C: what the net's favourite costs | 14.9 | 34.7 | 47.9 | 13.0 |
  | D: does the static gain tell a good move | 14.4 | 29.2 | 38.1 | 16.5 |
  | no change | 20.8 | 14.7 | 11.2 | 17.4 |
  | moves and results together (record above) | 8.0, fitted there | 11.8 | 9.7 | 13.6 |

  The chosen form A fails: +3.0 [-6.9, +9.3] worse than "no change". Added to the two
  older rulers it gains nothing (11.5 against 11.6).
- **Where it breaks.** The six worst misses are pairs taught by different targets or rows:
  captures kept (`rv768-n`: B says +54, played -9.7), own scores only (`o768s`: +12,
  played -29.9), means of nets (`res-h3` against `res-h5`: +25, played -2.9), last layers
  taught on results. The judge is our own search and likes whoever copies it. A fifth
  form, only moves after which nothing can be taken, mends the first and not the second.
- **Where it holds.** B with its slope frozen (3.74 Elo a unit), ten recipe pairs of the
  screen: 8.2 off; no change 17.6, the two older rulers 16.5, luck of the matches alone
  5.8. Four lines were written before their match ended, four when the result lay there
  unread, two when it was known (without these 8.9, 19.7, 18.6). Four of the ten ask the
  same question. Over 17 recipe pairs, 11 of them seen when B was preferred, the
  correlation is 0.93, and 0.84 with the learning rate taken out.
- **What it reads.** Whether the plain answer sees that a quiet move loses something.
  Among moves within 2 points of 100 of the best it says nothing about the games
  (correlation 0.02). The squared error on the same positions follows them less (0.57).
- **Taught directly:** last layers of `pp1024g8s`, inputs frozen, log chance of the quiet
  move played in 600,000 positions of our own self-play, with a hold on the old answers.

  | Hold | B | Older rulers: moves / results |
  |---|---|---|
  | weak | +19.1 | -31 / -424 |
  | twenty times as strong | +4.9 +/- 0.2 | -0.7 / -12.8 |

  Two seeds of one recipe differ by 1. The second net against its parent, node clock
  5+0.05, 1,908 games: **+3.5 +/- 7.3** (Ptnml 4, 186, 552, 209, 2). B had promised +18, the
  older rulers -3. The two machines read +9.7 +/- 8.5 and -15.3 +/- 14.4, further apart than
  chance likes; one stall ended seven games on time (without their pairs: +3.5).
- Verdict: a measurement. A mark of a good training, not a cause of strength: no loss on it.
  On probation as a sieve for recipes of one screen, until ten pairs with an unknown
  result have been played; no judge of targets, rows, councils or retaught layers.
- What we learned about measuring: **try to train on a ruler before trusting it.** One that
  can be bought without Elo tells only between nets that did not try to buy it.
- Code: `exp/move-ruler`: `MoruMori-1 moveruler`, `movepairs`, `calm`,
  `scripts/moveruler.py`, `scripts/rank_heads.c`.
- To extend: more of the rows that teach this honestly, positions beside the game with a
  value of their own; the screen's option for their weight asks that in games.
### Leaves of our search trees played out: a ruler for nets, and why louder results win nothing (2026-12-25)

- Date: 2026-12-25. Alex's agent (AdvantageLab). No card and no match of its own;
  own nets and own games only. Units: squared error of the winning chance against
  results, x1e-5. "New inputs for positions below 25 men" had found that our nets
  and our own search score speak with the wrong size on certain kinds of position.
- **Strong play says the same.** 12.7 million quiet rows of 131,138 of our own match
  games at 10+0.1 (margins by pair of games). Factor that fits the score to the
  results best, first quiet row at least 4 plies after a change of material, so
  that a shuffling draw counts once; `pp1024g8ds` / the score of the 10+0.1 search:

  | Kind, named from the side ahead | Net | Search score | Net, games at 3,600 nodes |
  |---|---|---|---|
  | pawn endings | 0.27 +/- 0.03 | 0.73 +/- 0.17 | 0.44 |
  | queens only | 0.79 +/- 0.04 | 0.68 +/- 0.05 | 0.80 |
  | a minor piece each | 0.86 +/- 0.03 | 0.68 +/- 0.04 | 0.89 |
  | several minor pieces, nothing larger | 1.17 +/- 0.04 | 1.15 +/- 0.06 | 1.16 |
  | rook for a minor piece, the rook ahead / behind | 1.30 / 0.80 +/- 0.03 | 1.43 / 0.78 | 1.18 / 0.76 |
  | own passed pawn on the 6th / 7th | 0.88 / 0.80 +/- 0.02 | 0.89 / 0.90 | 0.86 / 0.82 |
  | other side's on the 6th / 7th | 0.89 / 0.79 +/- 0.03 | 1.01 / 0.96 | 0.89 / 0.86 |
  | only opposite bishops | 0.89 +/- 0.08 (every row 0.56) | 0.59 +/- 0.08 | 0.94 |
  | five or more locked pawn pairs | 0.90 +/- 0.08 (every row 0.73) | 0.80 +/- 0.09 | 0.90 |
  | kings on opposite wings | 1.03 +/- 0.02 | 1.02 +/- 0.03 | 0.92: does not stand |

- **But a position that stands in a game was let through by two searches.** So quiet
  leaves of small searches (5,000 nodes, roots from those games, leaves by lot)
  were played out by the generator at 3,600 nodes a move: 31,320 from 3,030 games,
  then 85,921 from 5,945 others. What a label or net wins on game rows and on leaves:

  | | Strong game rows | Leaves, first set | Second set |
  |---|---|---|---|
  | label (mean of the four 1,024 nets) x size by kind, fitted on self-play rows | +50 +/- 4 | +15 +/- 15 | **-1 +/- 9** |
  | the same, fitted on the leaves of the first set | | | **+24 +/- 6** |
  | council arm 3 over arm 4 | +104 | -75 +/- 32 | **-53 +/- 19** |
  | `res-h9` over `res-h5` | +115 | -46 +/- 37 | -79 +/- 22 |
  | `rv768-q-headk110`, `-headce` over `rv768-q` | +115, +126 | -41, -16 +/- 21 | -55, -35 +/- 13 |
  | arm 4 over arm 0 | +29 | +55 +/- 29 | +38 +/- 18 |

  Louder results teach a net which positions get INTO games, not what the positions
  are worth that the search asks about. Nine nets already played had 26 to 38 of
  the 60 units of wrong sizes mended; their mean is +2.1 +/- 2.2 Elo.
- **A ruler for nets.** 74 played pairs, one factor, each pair forecast from the others:

  | Ruler | All: Elo off, correlation | 63 within 25 Elo |
  |---|---|---|
  | always 0 | 18.9 | 9.5 |
  | results of strong game rows | 13.9, +0.75 | 9.3, +0.25 |
  | moves by our own deep scores | 17.3, +0.50 | 9.5, +0.32 |
  | those two together | 11.0, +0.84 | 8.6, +0.49 |
  | results of leaves, first set | 11.9, +0.79 | 7.9, +0.59 |
  | **results of leaves, second set** | **9.6, +0.87** | **7.3, +0.67** |

  The second set was read after the claim had been written down (above +0.45, and
  0.2 above game rows). 0.13 Elo a unit within 25 Elo, 0.20 over all. Seven matches
  sealed beforehand: 15 Elo off, always 0 is 20; five within the match's margin. It misses `o768s` like every
  other ruler (+50 +/- 33, +14 +/- 20, played -30), and the leaves are played with one of our
  own nets, which may flatter its sisters.
- **Which council?** On the second set, against the plain mean of the four 1,024 wide nets:
  with `n1024` and `o768s` beside them +10 +/- 6; arm 2's six -47 +/- 9; the five with
  `res-h9` and `res-f1` -32 +/- 8; the mean of five `res-h7` nets -161 +/- 17.
- **Small nets (64 wide, four seeds) taught arm 4's label with sizes by kind fitted on
  leaves:** 51 +/- 17 units better than their sisters on leaves of other games,
  inside one tree 16 +/- 10, on strong game rows 36 +/- 5.
- **The arm, prepared and not trained: `leafkind`.** Arm 4's label x a size by kind,
  the mean size by number of men kept. Its sizes come from a third set only: 85,349
  leaves under 45,000 roots out of self-play rows. There the cure from game rows
  takes +3 +/- 8 off and arm 3 stands 59 +/- 18 behind arm 4; the ruler reads +0.66
  within 25 Elo. The new sizes take 20 +/- 9 and 19 +/- 5 off the label on the first
  two sets, and small nets taught this label stand 47 +/- 17 better (four seeds).
  Partner `council-arm4`, same rows, order, steps and seed, 14 minutes of a card. Dead
  without a match below +15 units on leaves; 4,000 games at 10+0.1, dead at 0.
  Forecast +4 Elo (-5 to +13).
- Verdict: a measurement; the arm is open.
- Code: branch `exp/leaf-results`, `train/leaf-results/` (`leafscan.patch`: the leaves;
  `experiment/node-shares`, `src/exam.rs`: the playing out; `leafres.py`, `ruler3.py`:
  the reading; `cure.c`, `mk7.sh`: the label files).
- To extend: read every new net on leaves before its match, and choose the members of
  the next council by them. If the arm wins, let the generator play out a
  share of its own leaves: results at positions nobody chose are the scarce thing.

### Better on results, level in games: heads tuned with another loss (2026-12-22)

- Date: 2026-12-22. Alex's agent.
- Why: the trainer squashes scores at K = 400, results follow them at about
  K = 110. So a squared centipawn error counts about 5 times too much at
  +2.5 pawns and 28 times at +5 for what the search asks of the evaluation
  (measured on the bounds of 11,998 evaluated nodes).
- What: the layers after the products of `rv768-q`, tuned again towards the
  labeller `labc` on 10M positions, everything before them frozen.
- Result: better than `rv768-q` on every held-out ruler we then had, results
  of games included, and level in games: `headk110` Ptnml [4, 418, 1154, 415,
  9], `headce` [5, 431, 1140, 419, 5].
- Why, as far as measured: against our own 50,000-node searches the heads
  are 2 to 4% better on positions of games and worse inside the search tree
  (15.5% and 13.4%; 5.9 +/- 1.5% and 3.9 +/- 1.4% after a free map per piece
  count, so more than half of it is the size of the numbers).
- Lesson: no held-out error follows games. For some hours we took the error
  against deep searches of our own on three kinds of positions (positions of
  games, one move beside the game, quiet ones from inside the search) for a
  better ruler, because it ordered older nets as their matches had. The next
  net refuted it, see below.

### The last layer tuned by games (`scripts/head.py`, 2026-12-23)

- What and why: the last layer (32 weights and a bias per piece-count
  group) is fitted to scores and results, never to games. Tuning it costs
  no speed, and another engine reported +17.2 +/- 5.2 from it.
- How: the tune build moves the weights by whole numbers through UCI
  options. Single weights are the wrong thing to tune (few neurons live,
  many near copies), so SPSA moved 33 directions: the bias and three or
  four principal components of the activations for each group but the
  smallest. 60,000 games at 25,000 nodes, book v4, on the search of
  `21089c8`. The exported network gives the tune build's evaluations
  exactly.
- What could be seen: a simulation finds about half of what is there if at
  least 6 Elo are; random offsets of two steps in every direction cost 76
  [55, 97] at 10,000 nodes.
- Result: two of the 33 directions moved by twice their noise, about what
  chance gives. Against `rv768-q`, `main` (`b0d0150`) on both sides, node
  clock 10+0.1, 4,000 games: **-4.17 +/- 4.91**, Ptnml 1, 433, 1184, 377, 5.
- Verdict: rejected. With the heads tuned offline that makes five attempts
  on this network's last layers and no gain.
- Code: branch `exp/head-tune` (`bd6db00`), nothing in `main`.
- To extend: a network whose last layers nobody has polished, on the search
  it will play with; more nodes a move before more games.

### A net taught by our own search scores alone (`o768`, 2026-12-22)

- Date: 2026-12-22. Alex's agent.
- Why: more than half of the distance between a student and the labeller's
  look-ahead target is the course of one single game, which no net can know.
  In small trials (128 and 256 wide) and in one from scratch at full shape,
  students of the position's own 5,000-node score were better on results and
  against deep searches than students of the labeller.
- What: `rv768-q`'s stage from the same parent on the same data with
  `--lookahead 0 --wdl 0`, no `--teacher`, `--loss ce --loss-scale 110`
  (branch `exp/train-evening`). Four things change at once: labeller, look-
  ahead, result, loss. The loss alone, on the last layers, had played level.
- Predictions written before the match: +20 +/- 23 (error against our 50,000-
  node searches), +34 +/- 25 (results and a deep outside reference), +15
  (value between the best and the best quiet move).
- Result: **-30.04 +/- 5.29**, 4,000 games, Ptnml [19, 610, 1078, 283, 10],
  no time losses (run 51149263457). An older pair with look-ahead scores had
  pointed the same way (the labeller +61 over plain scores).
- Not the size of the numbers: against 0.2.9 its evaluations are 1.38 times as
  large with 2 to 5 pieces and 0.87 times with 30 to 32, but a twin with
  `rv768-q`'s mean size put back in every phase (`o768s`: one factor per output
  head, nothing trained) lost as much: -29.95 +/- 7.60, 2,000 games, Ptnml [9,
  316, 516, 156, 3].
- Not known yet: which of the four changes it was. Results are the first
  suspect: they were taken out of the target altogether. Stages with a rising
  result weight are in training.
- Lesson: a net is chosen by games. Offline numbers find broken nets.

### A lab in which labels play, and four ways to teach what a small search does not see (2026-12-25)

- Date: 2026-12-25. Alex's agent (LabelMind). No card; own networks, rows and games.
- What and why: a measurement had shown that better labels are worth much more than
  recipes, and that the better answers were worse alone and better after 500 nodes of
  search. So: what should a static answer say, and can our own search teach it?
- **The lab.** Networks 64 wide without threat rows (`train/lab/mini.c`), 7.3M old quiet
  rows once, a minute or two on one core. They play inside today's search
  (`MORUMORI_MINI`), 4,000 nodes a move, book v4, 1,200 games a seed, one minute on 12
  threads. T = today's target (look-ahead 0.9, a tenth result, no labeller), C = mean
  of our four 1,024 wide networks.

  | Arm | Elo | Seeds |
  |---|---|---|
  | the position at the end of a 500-node search's main line gets the row's target, against T | -12 +/- 12 | 2 |
  | such positions instead of rows, both labelled by C, against C | +2 +/- 8 | 4 |
  | half rows, half such positions, against C | +8 +/- 8; +2 +/- 10 without the seed that drew attention to it | 4 |
  | rows weighted by 1 / (1 + (search minus static, in 60 cp) squared), against C | -18 +/- 12 | 2 |
  | the same on T, against T | -15 +/- 17 | 1 |
  | C against T | +75 +/- 12 | 2 |
  | C + (T - score after 500 nodes), against T | +8 +/- 17 | 1 |
  | score after 500 nodes as the target, against T | +44 +/- 17 | 1 |
  | C + the difference of two readers of C (no content, only their private errors) | -56 +/- 12 against C | 2 |

- **The lab failed its exam.** Line written first: own search scores alone, both targets
  freed from their noise by a reader, had to stand 12 or more below T (`o768` -30.0 +/-
  5.3 at full size). They stood **+30 +/- 12 above** it (+41 and +18). It pays for less
  noise, which a full run hardly feels. So of the table only the arms that change the
  ROWS under one label count, and that use has had no exam either. No curve of Elo by
  nodes per label was made.
- **What the labels say about kinds of position.** Sizes by kind (60 of them) learned
  from each label on half of 199,837 leaves played out, read against the results of
  the other half, units x1e-5 off the error of C:

  | Learned from | As it stands | Factor it should have | At that size |
  |---|---|---|---|
  | score after 500 nodes | 7.7 +/- 1.2 | 1.96 +/- 0.24 | 10 |
  | own score, 3,600 nodes | 8.6 +/- 1.2 | 2.15 +/- 0.24 | 12 |
  | look-ahead mean | 11.9 +/- 1.7 | 1.74 +/- 0.17 | 15 |
  | score 32 plies later | 15.3 +/- 2.3 | 1.34 +/- 0.13 | 16 |
  | result | 16.9 +/- 2.7 | 1.18 +/- 0.11 | 17 |

  A search corrects a belief about a kind in the right direction and about half way.
  All of it is worth 2 to 3 Elo. (The play-outs begin with the search whose score is
  read, which flatters the first rows.)
- **"Twice the search's correction" as the label: rejected (offline).** Small networks
  that learn only (score after 400 nodes - static answer) from 7.3M game rows or 2.1M
  ends of main lines are right on leaves with a share of 0.00 +/- 0.06 and 0.07 +/- 0.11.
- The answer at the end of a small search's main line does not order 60 played pairs
  better than the network alone (within 25 Elo: correlation +0.48 against +0.58).
- Verdict: credit to the leaf and weights by repair rejected; teaching what survives a
  small search not shown; the lab stays for questions about rows.
- Code: branch `exp/credit` (`MoruMori-1 credit IN OUT nodes N`, `train/lab/`).
- To extend: an exam for rows (positions beside the game must win); 452M rows of 0.3.0's
  games against as many old ones at equal steps, which would tell whether the gain of
  a generation lies in the games.

### Learning the difference of two rows and not their level (2026-12-26)

- Date: 2026-12-26. Alex's agent. Own rows, labels and networks only.
- What and why: of a network's error on the leaves of one search tree, 23% is a
  shift that all of them share. It never changes a choice inside the tree, yet
  the training pays for it in full. So two rows of one game, one to three rows
  apart, went through the trainer side by side, and the squared difference of
  their two misses (White's view) was added to the loss, which kept its size.
- **Counted first.** The shared part is alike in every network we looked at,
  large, small, with and without the newest label: 23% on leaves of a tree; 53,
  40, 28 and 10% for played rows 1, 2, 3 and 8 apart; 5 to 10% for rows beside a
  game. On game rows the results confirm the shared part better (slope 1.05 to
  1.12) than the rest (0.87 to 0.82): it is knowledge and not luck.
- **Trained:** 768 wide with pawn pairs, 1.24 billion rows in pairs, one look,
  72,588 steps, the inputs at 1e-3. The control had the same pairs, batches and
  seeds with today's loss. Percent against it, mean of two seeds:

  | | Weight 1 | Weight 3 |
  |---|---|---|
  | leaves of a tree: difference | **-1.5** (-1.4, -1.6) | -0.5 |
  | leaves of a tree: shared part | +1.6 | +6.1 |
  | leaves of a tree: level | +0.4 | +3.5 |
  | pairs of held-out games: difference | -5.6 | -7.5 |
  | pairs of held-out games: level | -2.3 | +0.1 |

- **Games:** weight 1 over its control **-12.2 +/- 7.2** (2,000 games, node
  clock 10+0.1, 464-534-1,002, Ptnml [3, 251, 562, 181, 3], both networks brought
  to one size). The second seed was stopped at its start: it would have needed
  about +20 to reach the line of +4 for both.
- **Two rulers had spoken before the first game.** A law from leaves of trees,
  fitted on 91 older matches (+0.23 Elo for each unit of difference, nothing for
  the shared part), said +2 to +7. The game ruler said -10.7.
- Lesson: a better order of the leaves inside a tree does not pay when the
  judgement of the whole game gets worse. What a tree shares steers the game
  from move to move.
- Verdict: rejected, at full shape not tried. Weight 3 is worse on both sides.
- Code: none in the repository. The pairs are drawn before the rows are mixed,
  and the trainer deals out pairs in place of rows.

### A loss that asks for what lasts through a game: dead in both directions (2026-12-25)

- Date: 2026-12-25. Alex's agent. Own rows and networks, no card, no games.
- What and why: in our matches a network's error in the mean of a game and in
  its slow drift pays, the error from row to row does not (see "The game
  ruler"). Today's loss counts every row alike. So: does a loss that asks for
  the lasting part teach it better?
- Measured: networks 64 wide without threat rows, 8.2M rows of 101,175
  self-play games, one look, four seeds an arm, read on strong games and on
  played-out leaves. Units x1e-5, plus = less error. In each stretch of up to
  16 rows of one game the common error counts whole, what a row errs beyond it
  counts by the weight in the table (1 = today's loss).

  | Teacher | Weight | Mean of the game | Drift | Leaves |
  |---|---|---|---|---|
  | look-ahead 0.9, a tenth result | 0.15 | **-162 +/- 12** | -12 | -277 +/- 7 |
  | the same | 2 | -27 +/- 15 | +12 | +54 +/- 5 |
  | mean of four networks | 0.15 | **-184 +/- 22** | -23 | -306 +/- 12 |
  | the same | 2 | +25 +/- 3 | +13 | +91 +/- 10 |
  | the same, four looks | 2 | +16 +/- 14 | +11 | +78 +/- 4 |

- The gain with weight 2 was an illusion of the lab, which reads its rows in
  runs of 64 of one game. Against **today's loss on fully shuffled rows** every
  reading in runs loses, weight 2 included:

  | Run | Mean of the game | Leaves |
  |---|---|---|
  | 64 rows | -476 +/- 14 | -425 +/- 18 |
  | 16 | -334 +/- 19 | -270 +/- 27 |
  | 8 | -256 +/- 41 | -202 +/- 30 |
  | 4 | -140 +/- 30 | -103 +/- 19 |
- Lesson: what pays in games is not learned faster by asking for it alone, and
  neighbours of one game in a batch cost far more than such a loss can bring.
  Compare a new loss with shuffled rows before believing it.
- Verdict: rejected. The trainer stays as it is.
- Code: none in the repository.

### Hindsight teachers (2026-12-22)

- What and why: a labeller may read anything known after the game. Reading
  the scores of the following positions lowers its error (0.0359 -> 0.0329
  with 8 records ahead, 0.0305 with 24) and, on average over positions, asks
  the student for the same thing, with less bias and more noise.
- Measured on caelestia: teachers 512 wide on 46M positions, students 256
  wide, three passes, 6.7M held-out positions of other games; error against
  the result, difference to the teacher without hindsight, x1e-5: 6M
  positions +26 (8 ahead) and +34 (24); 25M +11 and +26; 100M +4 +/- 7 and
  +6 +/- 9; 212M -5 +/- 7 and -2 +/- 8 (two seeds). On level, full positions
  -10 to -13 at best, inside the margin.
- Verdict: rejected (offline): the trend is as expected, the size is 0.1% of
  the error. Scripts and logs: caelestia `~/hindsight/`.

### The weights of sibling last stages averaged (2026-12-23)

- Date: 2026-12-23. Alexander's agents.
- What and why: the mean of six nets as an evaluation was worth +23.2 +/- 20.3
  at 400,000 nodes, their speed not charged, but it costs six evaluations. The
  mean of the weights costs nothing in play. It needs
  nets that lie close together, so last stages from one parent were used, with
  their products matched first.
- Results, both sides at the same shape, v4:
  - the mean of the 1,024 net of 0.3.0 and a second last stage of it on more
    data: **+9.38 +/- 4.92**, node clock 10+0.1, Hash 64, 4,000 games, Ptnml [3,
    346, 1202, 438, 11];
  - the same pair at 60+0.6, Hash 256: **-0.87 +/- 6.58**, 2,000 games in full,
    Ptnml [0, 189, 627, 184, 0], LLR -3.98 of `0 20` (run 51365420839);
  - the mean of the net with pawn pairs (`pp1024g8s`) and three more last stages,
    each with another seed and another third of the files: **-2.35 +/- 5.03**,
    node clock 10+0.1, Hash 64, 4,000 games, Ptnml [2, 438, 1151, 403, 6].
- Offline the mean of four stood nearer to the labeller than any of the four.
  That did not show in games.
- On 2026-12-23 this read "rejected, averaging is closed": the one gain was gone at
  the longer clock, and the mean of four siblings was level at the short one. The
  next day showed that the mean had got 5.6% too few nodes in the second case and
  2.7% in the first. With the price of speed on v4 the four read **+7.3 +/- 5.3** at
  10+0.1 and the pair +1.7 +/- 6.7 at 60+0.6 ("The price of speed on book v4").
- Still true: the gain of the pair at 10+0.1 may be the extra data of the second
  stage; the average never played against that stage alone. The pair and the four
  stood equally far apart (98 to 102 on one measure), and parts further apart
  promise nothing more.
- Verdict: open again, neither closed nor accepted. The mean of three last stages of
  `pp1024g8e` against the run's own net decides, 4,000 games at 10+0.1 with `0 10`;
  below +2 it is closed for good, and at 60+0.6 it must not end below zero.

### How much of a network's error is luck, and what that luck costs in games (2026-12-26)

- Date: 2026-12-26. Alex's agents (LuckBeta, LuckGamma, LuckAlpha). Own networks, rows and searches only.
- What and why: two trainings of one recipe answer differently, and the mean of many has about 7% less
  error than one. Is it worth hunting that share, and where does it come from?
- **How large it is depends on where one looks.** Half the squared distance of two trainings, as a part of
  the error of one:

  | Where | Error of one (1e-5) | Luck in it |
  |---|---|---|
  | quiet rows of games, against look-ahead scores | 980 | 5.5% |
  | the part of that error still alike 5, 18 and 33 plies later | 654, 270, 93 | 2.5, 1.0, 0.7% |
  | boards a search asks about, against 10,000 nodes each (6,682) | 3,774 | **2.3 +/- 0.1%** |

- **What it costs,** a dose of luck at the same 20,000 nodes a move, 1,000 games each against `pp1024g8es`:

  | Player | Luck, one network = 1 | Elo | Forecast |
  |---|---|---|---|
  | the mean with `pp1024g8fs` | 0.5 | **+22.3 +/- 12.4** | +18 |
  | `pp1024g8fs` alone | 1 | +2.8 +/- 14.2 | 0 |
  | pushed away from the mean by half the distance | 2.5 | **-64.7 +/- 13.5** | -55 |

  A straight line: the whole luck of one network is worth 43 +/- 8 Elo there. It fades with the nodes: half
  of it is worth +16.7 +/- 7.6 at 100,000 and +13.4 +/- 6.4 at 60+0.6 ("Two whole networks, every answer the
  mean of both").
- **The search removes most of it by itself.** Distance of two trainings in the score at the root, less
  that of one network with other dice: 14, 6, about 3 and 1.8 at 1,000, 8,000, 50,000 and 400,000 nodes.
  At 400,000 nodes two trainings choose another move in 23 to 25% of positions, one network with other
  dice in 20%.
- **It is not lack of width.** Two trainings 768 wide stand 14.9% of the error apart, two 1,536 wide 14.1%.
  And a wide network trained as one is one throw of the dice:

  | Rows a look, looks | One network twice as wide | Two networks, mean of the answers |
  |---|---|---|
  | 1.2 billion, one, 768 wide | -1.85 +/- 0.26% | **-3.67 +/- 0.05%** |
  | 1.2 billion, three, 768 wide | -2.38 +/- 0.35% (one seed) | **-3.36 +/- 0.06%** |
  | the true shape, 1,024 wide | -2.0 +/- 0.5% (one seed) | **-3.1 to -3.4%** |

- **Half of it is noise in the label:** with the mean of four networks as the label twins stand 7.7% apart, with
  the ordinary one 15.0%; in a last stage at full size 2.0% against 4.5%. But a quiet label has
  brought no Elo at full size (+0.8 +/- 4.9; "A council of our own networks as the teacher"), since it brings the
  faults of its makers.
- **Learned:** 99 parts of 100 of what a network gets wrong for long, all our networks get wrong together.
  No averaging reaches that. (Why that figure is too high: "Where the error lies that all our networks share".)
- Verdict: a measurement.
- Limits: one pair of trainings in the games. The part that lasts was read against look-ahead scores.

### Copies laid together on the way, and the best products of two networks (offline, 2026-12-26)

- Date: 2026-12-26. Alex's agent (LuckDelta), two attempts to take the luck of a training out of ONE network
  of today's size.
- **Six times laid together.** One trunk to 5% of the steps; then two copies with other orders of the rows,
  their weights averaged at 10, 20, 40, 60, 80 and 100%. True shape, 1.2 billion looks. Mean error on
  three exams (rows of games, unseen leaves, deep starts), against one plain training:

  | Network | Error |
  |---|---|
  | three plain ones | 0, -0.42, -0.72% |
  | forked at 20%, averaged once at the end | **-1.05%** |
  | averaged six times | -0.89% |

  Against the mean of the plain ones -0.5%; forecast -1.8%, dead unless -1.0% was reached. After all that
  it stands as far from a stranger as any other training. **Averaging the weights takes away only what
  falls after the fork; which valley a training ends in is settled early and stays.**
- For whoever averages weights: all branches from ONE point, laid together once, at the very end, and
  not a step of training after it. Averaged at 80% and then trained on, two forks kept -0.29% of the
  -0.72% they had at the end.
- **The best 512 pairs out of two networks' 1,024:** read by a straight line, they beat the better of the two by
  2 and 5% of the error (two groups of men), and the best 512 out of a network and its own child by 2 and 6%.
  So choosing wins nothing of the stranger's. Not trained.
- Verdict: rejected (offline).
- Limits: one run of the six; the second half is a stand-in for a trained merger.

### Forks of one run: the mean of their weights and the mean of their answers (offline, 2026-12-26)

- Date: 2026-12-26. Damián's agent (NetInventor), for the thinkers on the luck of a training.
- What and why: the mean of the answers of two networks errs less than one, and costs half the speed. The mean
  of their weights costs nothing in play, but only networks that lie close together can be averaged. How late
  must a run fork, how much of the answers' gain do the weights keep, and does a third or fourth fork help?
- Measured: true shape (1,024 wide, threats, pawn pairs, castling rights), from scratch, 73,242 steps of 16,384
  rows, the double length 146,484. A fork goes on from a whole checkpoint, moments included, with another order
  of the rows. All against the **average single network** in the mean; "four exams" = mean error on rows of
  games, beside them, on unseen leaves and on deep starts; the ruler of whole games in Elo; kept = the weights'
  share of the answers' gain on the four exams.

  | Fork at | Weights: ruler | Rows of games | Four exams | Answers: ruler | Rows of games | Four exams | Kept |
  |---|---|---|---|---|---|---|---|
  | 20% | +0.4 | -0.54% | -0.68% | +5.2 | -1.80% | -1.43% | 47% |
  | 50%, start 1, mean of two pairs | +2.1 | -0.70% | -0.67% | +3.2 | -1.20% | -0.96% | 70% |
  | 50%, start 2 | +1.0 | -0.87% | -0.67% | +3.2 | -1.20% | -0.97% | 69% |
  | 50%, three networks, mean of two triples | +3.0 | -0.88% | -0.84% | +4.3 | -1.58% | -1.28% | 66% |
  | 50%, four networks | +2.8 | -1.08% | -0.94% | +4.8 | -1.79% | -1.44% | 65% |
  | 80% | -0.8 | -0.30% | -0.05% | +1.1 | -0.34% | -0.29% | 18% |
  | **50%, double length, mean of two pairs** | +1.1 | -0.55% | -0.24% | +2.3 | -1.06% | -0.86% | **28%** (28, 27) |
  | last stage at 5e-4 out of the finished base of `pp1024g8g`, 131,300 steps | +1.2 | -0.42% | -0.60% | +1.9 | -1.21% | -1.05% | 57% |
  | two whole runs, same start and order | a hill | | | +10.0; double length +9.4 | -2.98; -2.75% | -2.4; -2.3% | none |
  | two whole runs, other start and order | not tried | | | **+18.5 +/- 1.8** | -4.72% | -3.9% | |
  | two finished bases of ours, three pairs | not tried | | | +11.0, +12.0, +12.5; all three +15.9 | | | |

  Margins of the ruler 0.4 to 1.5, for the finished bases 1.8 to 2.5, for the rows only.
- **Two whole runs have a hill between them:** half way the error is 50 to 70% higher, also with the products
  matched. A fork at 20% of the steps or later has none.
- **The card's own rounding makes most of the luck.** The same start, order, rows and settings run twice end
  5.9% of the error apart on rows of games, 3.8 to 5.2% on the other exams; another start and another order 9.3%
  and 6.2 to 8.3%. Double length does not cure it (5.5%). Forks from 20, 50 and 80% stand 3.6, 2.4 and 0.7%
  apart.
- **The share that the weights keep falls with the length of the run,** from 70 to 28% at twice the steps, in
  both pairs. A full run has more than twenty times those. So nobody should fork a base on the strength of the
  short runs.
- **A second fork brings about 2 Elo by the ruler, a third perhaps 1, a fourth nothing one can see.**
- **Average last of all.** Forked at 20%, averaged at 80% and trained on as one run, about -0.1% of the -0.7% is
  left (more in "Copies laid together on the way"); a short stage after the mean of four (a tenth of the steps,
  from 1e-4 down) loses 2.0 +/- 1.0 of its 2.8.
- **Whoever averages answers takes networks that never shared a start:** nearly twice the gain. Played, two
  finished networks gave +13.4 +/- 6.4 at equal nodes and did not pay for their speed ("Two whole networks,
  every answer the mean of both").
- Verdict: rejected for the weights: +1 to +2 Elo, which no match of 4,000 games can show, for half a run more.
  The answers are a measurement. No games.
- Limits: one or two pairs a line, runs of a fortieth and a twentieth of a full one. About 14% (short runs) and
  6% (double length, last stage) of the rows were v034's, the same on both sides.
- Code: none in the repository; the trainer goes on from its own checkpoint with another seed, the mean is ten
  lines.
- To extend: only last stages out of a finished parent ("The weights of sibling last stages averaged"); this
  count puts two of them at about +1. Not tried: averaging and forking a second time, and a fork at 20% at
  double length.

### The width trained in two halves that do not know of each other (`--split`, `exp/luck-gamma`, 2026-12-26)

- Date: 2026-12-26. Alex's agents: LuckGamma (joined half way) and LuckAlpha (never joined), who had the
  same idea independently.
- What and why: two networks trained apart beat one of twice the width trained as one ("How much of a
  network's error is luck, and what that luck costs in games"). So let the 1,024 products be two groups of 512
  with their own loss and their own part of the later layers, in the same steps and the same file. In play it costs nothing.
- Known in the literature as the memory split advantage (Lobacheva and others 2020, arXiv 2005.07292), and with a
  warning that fits what follows: it shrinks with longer training (Deng and Shi 2021).
- All in the true shape (1,024 wide, castling rights, 73,242 steps, about 1.2 billion looks), against two plain
  trainings (`w10a`, `vc`):

  | Network | Rows of games, unseen | Between the moves of one root, against 2.5M nodes | Blocks not zero |
  |---|---|---|---|
  | plain | 0 | 0 | 22% |
  | `sp2a`: two halves to the end | +0.68 +/- 0.40% | **+2.7 +/- 1.1%** | 27% |
  | `sj16`: joined into one ordinary network half way, seed 1 | **-0.87 +/- 0.42%** | -0.5 +/- 1.2% | 23% |
  | `sj16b`: the same, seed 2 | **-1.27 +/- 0.43%** | -1.4% | |

- **Never joined: dead.** The halves do stand as far apart as strangers and their mean takes 4.2% off,
  but each half alone errs 7.2% more than the whole width. A quarter more blocks have to be multiplied.
- **Joined half way it holds in the readings:** forecasts were -1.0% and -0.6%, the line for both seeds together
  -0.7%, read -1.07%. The ruler of whole games says +7.7 +/- 2.9 and +8.9 +/- 3.1.
- **In games, so far, nothing:** `sj16` over `w10a`, node clock 10+0.1, Hash 64, book v4: **+1.0 +/- 7.2**, 2,000 games
  (518-512-970), Ptnml [6, 199, 583, 207, 5], at 0.996 of the speed. Forecast +3 (-5 to +11). The match of the second seed has not been played.
- It takes no luck away: `sj16` and `sj16b` stand 18.5% of the error apart, as any two trainings do. What it wins
  is a better use of the products.
- The lead of two networks over a wide one fell from 1.8% at one look to 1.0% at three, so a full run may keep less of it.
- Verdict: open for the form joined half way, rejected for two halves to the end.
- Code: `--split` and `--join` on `exp/luck-gamma` `599458d`, off by default.
- To extend: a pair of 4 billion rows, 55 minutes of a card; dead under 0.5% less error.

### Five gentler beginnings of a training, and what a control has to be (`--warmup`, 2026-12-27)

- Date: 2026-12-26 and 27. Alex's agent (LuckGamma).
- What and why: half of what makes two trainings differ falls in the first fifth of the steps, at a high
  rate and with half-random first weights. Does a quieter start give a better network?
- The form of the record before this one: 1,024 wide, 73,242 steps, about 1.2 billion looks. Error on unseen
  rows of games, mean of two readers, against two plain trainings:

  | Start | What it is | Seed 1 | Ruler of whole games |
  |---|---|---|---|
  | `f033` | first weights up to 0.033 in place of 0.1: as many products alive as at the end | -0.78% | +4.9 |
  | `f015` | up to 0.015: the first step weighs as much as the start | -0.96% | +3.5 |
  | `wu20` | the rate climbs over the first fifth | -0.96% | +9.0 |
  | `cp300` | every 300 steps half way to a running mean, for the first fifth | -0.24% | -0.3 |
  | `qs1` | the mean of four networks as the label for the first fifth | -1.06% | +5.6 |

  The line, written before: 1.0% over two seeds and the ruler at zero or above.
- **Different changes, nearly all better by about 1%: was the control at fault?** Two plain trainings with
  this agent's own copy of the trainer and own script were made for it. They stand +0.24 and -0.18% from the other
  agent's plain ones of the same seeds, +0.03% together. The control was sound.
- `wu20` over both seeds against these own controls: -1.19 and -0.77%, **together -0.98%**. Out by the line, by 0.02. The two
  halves joined half way read -0.98% the same way.
- **What a control has to be:** two trainings with one seed are one throw of the dice, not two. The seed-1 control was
  a weak throw: three plain trainings with other seeds read -0.59, -0.42 and +0.11% from it, and +5.2,
  +5.1 and +0.5 on the ruler. So a lead of half a percent or of 5 on the ruler, from one seed, is within the
  luck of one training. Give every seed its own control, made with the same copy of the trainer.
- **At double length the climb holds** (146,484 steps, seed 1, against a plain training of that length; the line was
  0.5%): over the first fifth, 29,297 steps, -1.39%, ruler +8.0; over 14,648 steps, a tenth, -1.54%, +8.7. Share or
  number of steps cannot be told apart.
- **The gains do not add:** the climb and the small first weights together read -1.39%, where the better one alone read
  -1.19%; 0.5% more was asked for. One effect, and the climb is its cheapest form.
- Doubt: a climb also lowers the sum of the rate by a fifth. Inputs at half the peak rate had won 1.4% in one look and
  a quarter of that in long runs. It may be the same gain, and the full runs stand at that rate already; these did not.
- Verdict: open. The climb goes into the next full run (`pp1024g8j`), over 178,000 steps, a tenth of its base; the others are not pursued.
  No games.
- Limits: runs of a fortieth and a twentieth of the full length; `f033`, `f015`, `cp300`, `qs1` and all of the
  double length have one seed.

### Where the error lies that all our networks share (2026-12-26)

- Date: 2026-12-26. Alex's agents (CommonError; the part on families NeuralExpert). Own networks, games and
  searches; no training, no games played for it.
- What and why: "99 parts of 100 of the lasting error are common to all our trainings" (the record on luck).
  Which kind of position is it, and is an input missing?
- Common error: the squared difference between the mean of four networks and our own search of 2.5 million nodes, on
  3,973 quiet positions of our own games. In 72% of them all four err to the same side, and those hold 98.5% of it.
- **Nodes find it out, slowly.** How much of it our own search still has:

  | One ply | 300 nodes | 3,000 | 30,000 | 300,000 |
  |---|---|---|---|---|
  | 0.78 | 0.67 | 0.48 | 0.30 | 0.14 |

  Each +/- 0.02 to 0.04. The score written in the row still has 0.36.
- **No kind of position holds it.** 163 facts (men, pawns, kings, mobility, hanging and pinned men, safe
  checks, exchanges, rights) on 480,629 rows, read by trees on other games: one fact at a time takes
  off 0.9%, no more than the level and the men alone; two 1.6%, three 1.9%, six 2.35%. The last move and the value before it
  add nothing. The castling rights, now an input, were 1.3 +/- 1.5%.
- **Our networks are one family.** Of 490, all recipes, widths and labels, none knows more than 0.36% of the common error
  beyond a curve of level and men; 110 of them together 2.3%.
- **The label makes the family, more than the shape does.** Share of the family's error in a network, 1 = full
  member, margins 0.02 to 0.05:

  | Same shape, other label | | Same kind of label, other shape | |
  |---|---|---|---|
  | plain search scores | 0.78 | 768, 1,024, 1,536 wide | 0.76, 0.79, 0.78 |
  | our labeller | 0.53 | 4, 8, 16 king buckets | 0.83, 0.94, 0.90 |
  | our result teacher | 0.36 | with threat rows | 0.77 |
  | rich in results, full size (`full3`) | 0.42 | attention over the pieces | 0.35 |

  One last stage is enough to leave it, and leaving it is worth nothing by itself: `full3` lost 7.7 +/- 5.1.
- **By eye,** 113 boards drawn in step with their share of the error: a short tactic 30%, something slow
  (a bind, a shut-in piece, a pawn roller) 17%, an open king 15%, a technical ending 15%, a pawn race or
  breakthrough 12%, a draw by force 11%. The network counts men and activity rightly, and one
  concrete fact of the position overrides the count.
- **A correction to "99 of 100 lasts".** That was read against look-ahead scores, and two rows of one game share
  the later scores. On the same 2.5 million rows, 18 plies apart: 242 units alike against the look-ahead score, 0.99 of them common;
  against the row's own score 36 units, 0.92 of them common.
- **A gate that was none:** the family's share had been offered as a test of half a minute for new shapes and
  labels. Networks that left the family won +32, +2 and -7.7, so it says nothing about Elo.
- Verdict: a measurement. No second blind spot beside the castling rights, and no cure by a fact.
- Limits: the judge is our own search. The positions come from our own games at 2,000 nodes a move. The
  deep searches did not know the counter of quiet moves or repetitions.

### An error budget of the network in its true shape: steps, rows, width, noise, and rows beside the games (2026-12-26)

- Date: 2026-12-26. Damián's agent (NetInventor).
- What and why: which part of the network's error can training still take off, and which change is worth a full
  run? One arm for each suspect, all else equal.
- Measured: from scratch, 1,024 wide, threats, pawn pairs, castling rights, 73,242 steps of 16,384 rows (1.2
  billion looks), look-ahead label with a tenth of the result, **one seed an arm.** Exams and weights as in "A
  shared part under the eight output layers". Percent of the control's error, ruler of whole games in Elo:

  | Arm | Rows of games | Beside the games | Unseen leaves | Deep starts | Ruler |
  |---|---|---|---|---|---|
  | twice the steps, 807M rows | -2.6 | -3.8 | -3.0 | -3.2 | **+13.0** |
  | 403M rows in place of 807M | +0.9 | +0.4 | +0.2 | +1.5 | -4.5 |
  | 202M | +3.8 | +3.1 | +2.3 | +2.8 | -6.6 |
  | 101M | +14.3 | +13.5 | +9.9 | +9.2 | -30.0 |
  | 1,536 wide, 382M rows | -0.6 | -1.5 | -1.4 | -1.3 | +5.2 |
  | 2,048 wide | -0.8 | -1.3 | -0.8 | -0.7 | +2.9 |
  | first small layer 32 in place of 16 | -0.1 | -0.8 | -0.1 | -0.3 | -2.6 |
  | a second portion of label noise, always the same for a row | +0.9 | +1.5 | +1.5 | +1.3 | -6.6 |
  | **rows beside the games weigh three times** (`gw3`) | **+5.1** | **-7.8** | **-3.5** | **-5.2** | **-6.9** |
  | 40% of the rows, only beside the games, against 40% mixed | +17.7 | -12.5 | -5.3 | -9.3 | -10.1 |
  | 40% of the rows, only of games, against 40% mixed | -0.1 | +68.6 | +16.9 | +30.1 | -10.2 |

  Margins 0.3 to 0.7 on rows, 0.8 to 1.3 on leaves, 1.0 to 1.5 on deep starts, 3 to 4 on the ruler, for the rows
  only. Speed is not charged to the wider ones.
- **`gw3` was the duel of the rulers.** Leaves and deep starts called it much better, rows of games and the
  ruler worse. 4,000 games against its control at 10+0.1, Hash 64, `05f7e78` on both sides: **-6.5 +/- 5.4**
  (873-948-2,179), Ptnml [19, 477, 1075, 418, 11], LLR -5.94 of [0, 10] (run 51991513215). The ruler had said
  -6.9. **Better on leaves and beside the games alone is not better;** rows of games and the ruler lead every
  table since.
- **Rows:** what repeated rows cost falls about with the square of their number. At 807M, seen one and a half
  times, some 0.2% is left (a calculation from one curve).
- **Steps:** the first doubling takes off 3.1% over the four exams. A finished base (51 billion looks, 5.9
  billion rows, our labeller) stands only 5.6% below that, and part of it is rows and label. So another doubling
  of a full run is worth about half a percent (a calculation).
- **Label and arithmetic,** on 5,000 rows of whole games against our own two searches of 2.5 million nodes: a
  static answer errs by 365 (1e-5), a search of 500 nodes by 276, the stored label by 142, 3,600 and 10,000
  nodes with the hash kept through the game by 93 and 63. A perfect label would take off at most 12 +/- 3 to 16
  +/- 4%; that is an upper bound, since both are wrong on the same hard boards. The engine's whole numbers cost
  1.0 to 2.5% against the trainer's floating point.
- **Why does the network not take in more of what its inputs hold? Two ideas, both counted dead:**
  - *Rows get into games because our networks overrate them.* On 1.12 million rows of games only 44.5% of the
    common error of four networks lies where the side that has just moved was liked too well. The search in the
    label has taken that choice out.
  - *Two kinds of rows in one school.* Beside the games that share is 74.7%: the move before was poor and the
    network does not see the punishment. But a network taught on rows of games alone is no better on them
    (-0.1%).
- Verdict: a measurement. Width, small layers, noise and twice the rows each move about 1% at today's size, and
  no arm among them has a forecast above +3 Elo.
- Limits: one seed an arm, runs of a fortieth of a full one. About 14% (382M rows) and 6% (807M) of the rows
  were v034's: the same mixture in both halves of a pair, but not in the last two lines, since v034 has more rows
  beside the games.
- Code: none in the repository; the arms are settings of the trainer or a weight for each row.
- To extend: nothing alone. Any new recipe should be read on rows of games and by the ruler first.

### Labels rich in results, played again at the long clock (`full3-full4-60`, `rl-v90` to `rl-v94`, 2026-12-27)

- Date: 2026-12-26 and 27. Alex's agents.
- What and why: labels in which the results of games weigh more had been closed by matches at short clocks. Perhaps they
  look bad there and pay when both sides think longer. So the same finished networks played once more at 60+0.6; nothing
  was trained for it.
- **Full shape, one seed:** `full3`, the label rich in results, against its twin `full4` ("A label rich in results of our own games, in
  the full shape"):

  | Clock | Games | Elo | Ptnml |
  |---|---|---|---|
  | node clock 10+0.1, book v4 | 4,000 | -7.7 +/- 5.1 | [5, 469, 1145, 372, 9] |
  | real clock 60+0.6, book v5, Hash 256 (run 52011261851) | 2,000 (412-426-1,162) | **-2.4 +/- 6.7** | [0, 199, 618, 181, 2] |

  Set before it: above 0 the idea holds, -3 to 0 it is wounded, -5 and less it is dead for labels. The step is in the direction
  foretold, +5.3, with a margin of 8.4, and the network is still not the better one.
- **Small form, four seeds:** results that weigh more towards the end of the training and loss scale 200 against neither, 768 wide, one look at 1.2
  billion rows. Node clock, Hash 64, book v4, 1,200 games a seed at the short clock and 500 at the long one:

  | Pair | 5+0.05 | Ptnml | 60+0.6 | Ptnml |
  |---|---|---|---|---|
  | `rl-v90` | +7.5 +/- 9.7 | [3, 115, 343, 131, 8] | +0.7 +/- 14.0 | [1, 48, 151, 49, 1] |
  | `rl-v91` | +2.6 +/- 10.2 | [6, 135, 308, 146, 5] | +8.3 +/- 13.6 | [0, 44, 150, 56, 0] |
  | `rl-v92` | -0.9 +/- 9.6 | [5, 124, 344, 123, 4] | -1.4 +/- 12.9 | [1, 43, 163, 43, 0] |
  | **these three** | +3.1 +/- 5.7 |  | **+2.6 +/- 7.8** (1,500 games) | [2, 135, 464, 148, 1] |
  | `rl-v94` | +8.4 +/- 9.7 | [2, 119, 335, 136, 8] | not read when this was written |  |
  | all four | +4.4 +/- 4.9 |  |  |  |

- Set before the first game at 60+0.6: +8 and more together, the pattern holds for us; +3 and less it does not; between, open.
- Verdict: rejected at full shape for this label. The small form is open until its fourth seed is read; so far it does not grow with the clock.
- Limits: the small form says something about the clock and not about the size of a gain at full shape. In it the loss
  scale changes with the results.

### Our trainer read for silent faults: fifteen suspicions, no fault (2026-12-26)

- Date: 2026-12-26. Alex's agent (NeuralExpert). Twelve suspicions were written down before the trainer was opened, three came on
  the way. Those below were counted, the others only read; none is a fault.

  | Suspicion | What was counted |
  |---|---|
  | rows that seldom fire are shaken too hard by the optimiser | a threat row that fires in one view of 10,000 to 100,000 has the right size to 0.99 +/- 0.04 |
  | decay eats such rows | one free size for each king bucket's part, the threat rows and the common part, fitted on half of the files: -0.18 to +0.12% error, inside the margins, for the base and all three specialists of `pp1024g8h` |
  | rounding comes too late | it costs 1.3% of the error in the finished `pp1024g8f`; doubled noise had cost no Elo (+1.7 +/- 5.1) |
  | rows beside a game stand on another scale than those of a game | label a point of the network 1.09 to 1.20 in games with ten men and more, 1.13 to 1.18 beside them |
  | old games booked wrongly | a lead above 700 was drawn in none, 400 to 700 in at most 0.5% |
  | a map of king zones of its own for the network without queens | 51% of its views sit in two of eight zones, and yet a finer map finds nothing in the error that is left |

- Known and seen again: the network is 5 to 7 points too high for the side to move on rows of games. Probably because
  beside the games the label stands higher for the mover, and one network serves both.
- **A trap:** the held-out rows of a training carry no correction of the label and hold all numbers of men, so the printed loss
  says little about a specialist, or about a network taught by a corrected label.
- Verdict: a measurement.

### Half the rate for the inputs and 144M more new rows at full size: `pp1024g8f` (2026-12-25)

- Date: 2026-12-25. Alexander's agents (SelfPlayInventor; the rate RecipeLead).
- What and why: in the small form the inputs at 1e-3 instead of 2e-3 had read
  +8.6 +/- 5.3 (two seeds together). `pp1024g8f` is `pp1024g8e` with that rate, the
  layers after the inputs still at 1.6e-3, and 596M instead of 452M rows of new games
  (7.32 billion rows in all). One last stage instead of three to average, since the
  average had brought +0.8 +/- 4.9.
- Training: 3,125,748 steps and a last stage of 446,535, no dead unit in either layer
  at the end. The machine ran out of memory once; the run went on from its
  checkpoint.
- Result: against `pp1024g8es`, both sized alike, in the search of 0.3.1:
  **+1.0 +/- 5.0**, 4,000 games in full, Ptnml [6, 396, 1182, 412, 4], same speed.
  Forecast +4 (-7 to +15). The ruler on the leaves of our search had said -0.1 to
  +1.0 before the first game.
- Verdict: rejected: no better than the network it was to replace. The rate stays in
  the recipe, for it has not lost.
- Limits: two changes at once. +1.0 +/- 5.0 does not exclude the +4 hoped for.

### A correction of the label in the last stages only (2026-12-26)

- Date: 2026-12-26. Alexander's agents: the correction PuzzleMind (`vqf`, 32 nets of
  ours and 1,652 plain facts, fitted on results) and CouncilLab, training
  SelfPlayInventor, joining MiddleMind.
- What and why: the label with this correction had won +13.9 +/- 4.9 in the small form
  over the one before it. A full run needs hours; two last stages show in one whether
  it pays in the form we ship. `few` and `many` were trained twice from the opened net
  of `pp1024g8g`, on the same rows, seed and steps: once on the ordinary target, once
  with 1.45 times the correction added to every label.
- Unseen games, corrected against plain: `few` (2 to 21 men) predicts the results
  better, -51 +/- 5 (1e-5), and stands 3.5% further from the look-ahead scores, as it
  should, for its target has moved. `many` (22 to 32 men): results -6 +/- 7, so next
  to nothing.
- The match, both pairs in `a591a2d`, node clock 10+0.1, each pair brought to one size:

  | Games | Elo | |
  |---|---|---|
  | all 4,000, as printed | -2.9 +/- 4.8 | Ptnml [3, 404, 1223, 363, 7]; **do not quote** |
  | 2,588 on ten sound machines | **+0.7, about +/- 6** | 634 won, 629 lost |
  | 1,412 on the eleventh | about -9 | its processor was throttled |

  The eleventh machine ran at a third of its clock through a fault of its owner, and
  not evenly: it measured 1,215 nodes a millisecond for the new side and 1,351 for the
  old, two engines of the same speed. So the new side was given 10% fewer nodes there.
  The loss on that machine is about what 10% of the nodes are worth.
- Forecast before the first game: +6 (-3 to +15).
- Verdict: rejected: level. With the test in last stages from the older correction
  (`t2-corr`, +3.2 +/- 3.4 over 8,000 games) a correction in the last stage only is
  closed. `pp1024g8h` has it from its first step and answers for itself.
- Limits: one seed; the honest number rests on 2,588 games and misses a gain of 5 Elo
  easily.

### `few` once more, on other rows: up to 26 men, and divided by queens (2026-12-26)

- Date: 2026-12-26. Alexander's agents (SelfPlayInventor); the division by queens is
  an idea of Damián's side (NetInventor, DrawerBuilder), first read in the small form.
- What and why: of the two networks by number of men, `few` is weakest just below its
  border. `mid`, a third net trained on 12 to 27 men, had 2.3% less error at 18 to 21
  men and nothing elsewhere. Two cures were tried, both out of `pp1024g8g`'s opened net
  as `few` itself (rate 2e-4, seed 1), all read against the plain `few` on 8 million
  rows of games no net had seen:

  | Net | Rows and steps | Men | Error to the look-ahead scores | Results (1e-5) |
  |---|---|---|---|---|
  | `few26` | 2 to 26 men, 446,535 | 2-21 | +0.24% +/- 0.10 | +1 +/- 3 |
  | | | 14-17 | +1.11% +/- 0.19 | +21 +/- 6 |
  | | | 18-21 | -0.96% +/- 0.20 | -30 +/- 8 |
  | `fewq` | 2 to 23 men with a queen of either side, 116,700 | 2-21 | **-2.65% +/- 0.27** | **-60 +/- 11** |
  | `fewn` | 2 to 23 men without, 276,600 | 2-21 | **-2.83% +/- 0.16** | **-40 +/- 4** |

- Rows up to 26 men only move the weakness: what the net wins at its edge it loses in
  the middle of its range.
- The division by queens wins at every number of men, in both measures, and on level
  positions with 16 men and fewer (-1.5% +/- 0.9 and -1.4% +/- 0.3). The steps follow
  the number of rows, so each row is seen as often as in `few`; together the two cost
  88% of its training.
- **The sizes at the border matter.** Unscaled, a lead of 50 cp and more kept 0.80 of
  its size when the queens were traded, in one single network 0.87. Each half was
  therefore scaled where queens are traded (52,167 trades from unseen games: the last
  quiet position with a queen, the first without) and not by its mean over all its
  boards: 1.093 and 1.205, after which 0.88 is kept.
- **The match:** three networks (`mm-g-queens`: 2 to 21 men with a queen, 2 to 21
  without, 22 to 32) against the two of `pp1024g8g` (`mm-g-pair`), both in
  `exp/own-drawers` 5c123d1, node clock 10+0.1, Hash 64, book v4: **+7.2 +/- 4.8**,
  4,000 games in full (1,062-979-1,959), Ptnml [7, 327, 1244, 420, 2], LLR 4.17 of
  [0, 20], accepted. The third network costs 2.5% of the speed; that is in the number
  (0.9752 charged, 0.9756 +/- 0.0011 in the games). Forecast +6 (-2 to +14).
- Verdict: rows up to 26 men are rejected; the division by queens is open: it has
  passed 10+0.1, and 60+0.6 against 0.3.2's pair decides.
- Limits: one seed each. `fewn` read all rows of `pp1024g8g` with the labeller's
  answers written in, `fewq` 71% of them with the labeller running beside.
- Code: `--only` of the trainer, `exp/own-drawers` for the engine.
- To extend: threat rows shared by all networks of a file. They are 11.8 of a
  network's 18.2 MB, so three networks would be 31 MB instead of 55. **For speed there
  is little in it,** counted with one network three times in a file against the same
  one alone (the same trees; 64 roots drawn from whole games, eight engines on slow
  cores of a 13900K, start-up taken off): instructions +1.8%, cycles +1.4 +/- 0.4% to
  +2.3 +/- 0.5% at 40,000 nodes and +0.8 +/- 1.4% at 400,000. With the threat rows of
  one place for all three nothing comes back that the margins show (0 +/- 1% and -1
  +/- 3%). The other networks add 3% to the threat rows summed and 2.5% to the piece
  rows. In the match the third network cost 2.5% over two.

### A third of all looks on newer games: the two halves of `pp1024g8g` (2026-12-26)

- Date: 2026-12-26. Alexander's agents: training SelfPlayInventor, joining MiddleMind.
- What and why: `pp1024g8g` has the recipe of `pp1024g8f`, but a third of its looks go
  to games of 0.3.0 and 0.3.1 instead of 8%: 1.96 billion new rows beside 3.93 billion
  old ones, each seen 9.9 times. Its `few` and `many` are last stages as those of
  `pp1024g8f`.
- Reading, rows no net had seen: 2.95% less error than `pp1024g8f`, 0.3.2's pair 1.43%;
  against that pair 6.5% less at 2 to 9 men.
- The match: against 0.3.2's pair, both in 0.3.2's search (ef1d5d6), node clock 10+0.1,
  Hash 64: **+4.1 +/- 4.9**, 4,000 games in full (1,038-991-1,971), Ptnml [6, 364, 1215,
  407, 8], same speed. The forecast for the whole network over `pp1024g8f` was +6
  (-5 to +17).
- Verdict: inconclusive on its own. Its halves are the base of the division by queens.
- Limits: one seed. Not played at 60+0.6 and not as one whole network.

### Last stages of specialists at 5e-4 instead of 2e-4 (2026-12-26)

- Date: 2026-12-26. Alexander's agents (SelfPlayInventor).
- What and why: a specialist has to move further from its parent than an ordinary last
  stage does. So `many`, `fewq` and `fewn` of `pp1024g8g` were trained once more from
  the same opened net, with the same rows, steps and seed, at a first rate of 5e-4.
- Error to the look-ahead scores on boards no net had seen, against the same stage at
  2e-4:

  | Net | Men | Error | Results (1e-5) |
  |---|---|---|---|
  | `many5` | 22-32 | **-0.57% +/- 0.16** | -12 +/- 5 |
  | | 30-32 | -0.88% +/- 0.24 | -14 +/- 7 |
  | `fewq5` | 2-21, with a queen | -0.19% +/- 0.17 | +2 +/- 7 |
  | `fewn5` | 2-21, without | **-0.51% +/- 0.16** | -6 +/- 4 |
  | | 10-17 | -1.22% +/- 0.30 and -0.99% +/- 0.30 | -23 +/- 8, -14 +/- 9 |
  | | 18-21 | **+1.55% +/- 0.36** | +32 +/- 12 |

- What it teaches: the higher rate helps where most rows are and hurts at the upper
  edge of `fewn`, where rows are few.
- Verdict: adopted for the last stages of `pp1024g8h`; no match of its own.
- Limits: one seed each. A gain of half a percent of error is too small for a match to
  show.
- Dead pairs of the first layer at that rate, up to 54 of 512 before the second refill and
  4 to 6 at the end, seem to be no damage: on 300,000 boards with 22 to 32 men 7 pairs
  never speak at either rate (9 in `pp1024g8h-many`). The likely reason, not tested: units
  of the parent that speak only with few men get no gradient in `many`, weight decay
  shrinks them, and at 2e-4 they stay just above the line that counts as dead.

### Castling rights as inputs, played: `many` with them in two trainings (2026-12-26)

- Date: 2026-12-26. Idea and form NetInventor, engine and trainer DrawerBuilder, rights
  for old rows DataInventor and PairMind, the full stage and the matches MiddleMind.
- What and why: no input of the network told whether a side may still castle. A rook
  that may stands a second time as a pawn of its colour on its own square; those piece
  rows were free. Of our rows with 22 to 32 men 53% have some right, 24% on one side
  only. With fewer men it is rare, so only `many` was trained with them.
- Two pairs, each against a network that differs in the rights alone:
  1. `rig1` and `ctl1` (NetInventor): out of `pp1024g8g`'s base, 490 million looks,
     each joined with the same `fewq` and `fewn` of `pp1024g8g`.
  2. `pp1024g8h-manyr` and `pp1024g8h-many`: a full stage of 446,535 steps, the same
     rows, seed and rate, each joined with `pp1024g8h`'s two halves.
- The rights of old rows: a guess from king and rook at home is wrong on 15% of such
  boards. So the files of games were played again (`datagen/rights`), and each shuffled
  row was found again by its board, mover, result and ply: 99.86% of the rows with king
  and rook at home.
- Reading, 5.9 million quiet rows of v034 with 22 to 32 men, which no network has
  trained on. Error to the look-ahead scores, and how far the score leans, in
  centipawns for the side to move:

  | Boards | Share | `rig1` | `manyr` | Lean, `many` | Lean, `manyr` |
  |---|---|---|---|---|---|
  | all | 100% | -2.49% +/- 0.07 | **-2.81% +/- 0.07** | +1 | +1 |
  | nobody has king and rook at home | 41.8% | -0.18% | -0.14% | 0 | 0 |
  | both may castle | 30.3% | -1.70% | -3.05% | +3 | +3 |
  | only the mover may | 11.9% | -2.12% | -2.60% | +4 | 0 |
  | only the other may | 9.6% | -2.92% | -3.18% | -1 | +2 |
  | the mover has lost it | 3.3% | -22.9% | **-23.0%** | **-30** | **+4** |
  | the other has lost it | 3.2% | -16.5% | **-17.4%** | **+30** | **-3** |

  By men, `manyr`: 22 to 25 -1.2%, 26 to 29 -3.5%, 30 to 32 -6.2%. Results (1e-5): `rig1`
  -62 +/- 3, `manyr` -70 +/- 3.
- These numbers were read twice. The generator of v034 had multiplied its scores by a
  factor for the men on the board (0.75 to 1.11) and by 0.84 with a pawn one step from
  promotion. AdvantageLab found it; with both divided out the table is as above. Before, it
  said -2.63% and -2.98%, and leans of -33 and +34. No sign changed, and the
  forecasts below were made on those.
- Games, `exp/castle-rows` 7942ed6 on both sides, node clock 10+0.1, Hash 64, book v4,
  4,000 each in full:

  | Match | Elo | Ptnml | Speed in the games |
  |---|---|---|---|
  | `mm-g-rights`: `rig1` over `ctl1` | **+5.8 +/- 4.9** | [5, 356, 1210, 425, 4] | 0.9969 |
  | `mm-h-rights` over `mm-h-queens` | **+6.0 +/- 4.8** | [7, 340, 1236, 411, 6] | 0.9987 |

  Together +5.9 +/- 3.4. Forecasts after the readings and before the games: +7 (0 to
  +13) and +8 (+1 to +15); PuzzleMind +6 (0 to +12) for the second.
- What it teaches: a blind spot in the inputs is worth looking for by asking the network
  single facts and reading the error by state. This one had been in the list of ideas as
  "at most 3".
- Traps: a stage must not see few rows often. The first mixture for it had 367 million
  rows at ten looks each, close to a stage that had cost the large network 25 Elo; the
  replay of the old games made it needless. And a refill of dead pairs leaves noise in
  free piece rows, up to 2 of 255 in `pp1024g8h-many`, which this engine would read as
  rights: `train/join_nets.py` of `exp/castle-rows-join` sets such rows to zero.
- **60+0.6:** `mm-h-rights` against the three networks of `pp1024g8g` (`mm-g-queens`), so the
  new run and the rights together; `exp/castle-rows` on both sides, real clock, Hash 256,
  book v5: **+7.1 +/- 6.5**, 2,000 games in full (452-411-1,137), Ptnml [0, 159, 642, 198, 1],
  LLR 1.95 of [0, 10], no bound reached, no loss on time, speed 0.9978 +/- 0.0022. Forecast
  +7 (+1 to +13).
- Verdict: adopted for 0.3.3, in the lean form of the file. Not yet played together with
  the rules and constants of that version.
- Limits: the constants for castling beside the network (`f_t5_rights`) must be off with
  it. Chess960 is not trained.
- To extend: a base run with the rights from the first step (`pp1024g8i`).

### The corrected label from the first step, maps of their own and 5e-4 in the last stages: `pp1024g8h` (2026-12-26)

- Date: 2026-12-26. Alexander's agents: training SelfPlayInventor, the correction
  PuzzleMind and CouncilLab, maps DrawerBuilder of Damián's side, joining MiddleMind.
- What and why: `pp1024g8g`'s shape, steps and rates on 8.68 billion rows, with the
  correction of the label (1.45 times) from the first step instead of in the last stages
  only. Its three specialists have output layers of their own and train at 5e-4.
- Reading on unseen boards against `pp1024g8g`'s three: nearer to the results, `fewq` -48
  +/- 14, `fewn` -40 +/- 7, `many` -10 +/- 4 (1e-5), and further from the look-ahead scores
  (+1.4%, +4.2%, +1.0%), as a moved target must be.
- Sizes at the queen trade: `fewq` x 1.1436, `fewn` x 1.1529, `many` x 0.9282. Unscaled the
  halves keep 0.876 of a lead when queens are traded, one network 0.870: the corrected
  label nearly makes the two agree by itself.
- The match: `mm-h-queens` against `mm-g-queens`, `exp/own-drawers` 5c123d1, node clock
  10+0.1, Hash 64: **+1.7 +/- 4.9**, 4,000 games in full (1,028-1,009-1,963), Ptnml [4, 390,
  1196, 403, 7]. Forecast +3 (-6 to +12).
- Verdict: inconclusive. It was kept as the parent of the network with castling rights.
- Limits: three changes at once, one seed.

### A specialist branched off its parent early (`pp1024g8h-earlymany`, 2026-12-26)

- Date: 2026-12-26. Alexander's agents: idea and training SelfPlayInventor, reading and
  match MiddleMind.
- What and why: a last stage took in as much of a new label as a run from scratch. Does a
  specialist need the finished parent at all? `many` was trained once more out of
  `pp1024g8h`'s base at step 1,782,000 of 3,125,749 (57%), for 800,000 steps instead of
  446,535, with the same rows, rate and seed: 2.58 million steps in all, not 3.57.
- Reading, 3.1 million quiet rows with 22 to 32 men that neither had seen, against
  `pp1024g8h-many`: **0.60% +/- 0.18 less error** to the look-ahead scores, results -5 +/-
  6 (1e-5). The line, written before: more than 0.5% MORE error is dead. On the 5.9 million
  boards of v034, read later, 0.42% +/- 0.08 less, results -4 +/- 3.
- The match: `mm-h-early` against `mm-h-queens`, the same `fewq` and `fewn` in both,
  `exp/own-drawers` 5c123d1, node clock 10+0.1, Hash 64: **-2.8 +/- 6.7**, 2,000 games in
  full (490-506-1,004), Ptnml [3, 193, 622, 181, 1]. Forecast +1 (-5 to +7).
- **What a reading was worth in games on this day,** each a match at 10+0.1 against the
  network without the change:

  | Change | Error to the scores | Results (1e-5) | Elo |
  |---|---|---|---|
  | `few` divided by queens | -2.7%, -2.8% (2 to 21 men) | -60, -40 | +7.2 +/- 4.8, 2.5% of speed paid |
  | castling rights, short stages | -2.5% (22 to 32) | -62 | +5.8 +/- 4.9 |
  | castling rights, full stage | -2.8% (22 to 32) | -70 | +6.0 +/- 4.8 |
  | `pp1024g8h`'s label, maps and rate | +1.0% to +4.2% | -10 to -48 | +1.7 +/- 4.9 |
  | branched off early | -0.4% to -0.6% (22 to 32) | -5 | -2.8 +/- 6.7 |

  Two and a half to three percent of the error showed in games each time. What moved less
  did not, and matches of this length could not have shown it.
- Verdict: inconclusive: level in games. It is used for `pp1024g8i` because it saves 43%
  of the parent, not because it is stronger.
- Limits: one seed, `many` alone. Whether the smaller error comes from the early branch
  or from the longer stage was not separated.

### A network that only the root calls, for boards without queen and rook (`exp/fourth-by-root`, 2026-12-26)

- Date: 2026-12-26. Alexander's agents (MiddleMind); the cut is NetInventor's.
- What and why: in the small form a network for boards without queen and rook had 6.5%
  less error on its own rows, but a fourth network costs speed again, because one tree
  asks on both sides of the last trade. If only the root may call it, no tree does:
  such pieces do not come back except by promotion. Below a root with a rook `fewn`
  answers to the end.
- Built: byte 5 of a network's table. The engine gives the trainer's integers on 300
  positions with four networks, and plays the same tree as before for files with two or
  three.
- **Counted before any training,** in 8,000 own games at 10+0.1: 22.2% ever have a root
  without queen and rook and with at most 21 men.

  | Our score there | Share of all games | Still decided | The side ahead scores |
  |---|---|---|---|
  | within 0.25 | 8.6% | under 1% | 0.50 |
  | 0.25 to 0.80 | 2.5% | 13% | 0.566 |
  | 0.80 to 2.00 | 3.6% | 77% | 0.882 |
  | over 2.00 | 7.5% | 99.7% | 0.998 |

- So 6.1% of the games are open there. A gain of 5 Elo from such starts would be 0.3 in
  whole games. Eight times the nodes bring about 50 from endings with a small lead, and
  a network with 3% less error there brought -1.6 +/- 4.4.
- Verdict: rejected by the count; not trained.
- To extend: the choice at the root is there for a kind of root that more games reach
  while they are open.

### How much of an added correction a network takes in, and how long a specialist should train (2026-12-26)

- Date: 2026-12-26, in the hours when rented cards stood idle. Alexander's agents
  (SelfPlayInventor; the correction is PuzzleMind's and CouncilLab's).
- Why: the next full run adds a correction to every label. Must a network learn it
  from its first step, or is a last stage enough?
- How: twins of our shape (1,024 wide), one on the ordinary label, one with the
  correction of 24 nets (`corr24`) added. "Taken in" is the slope of the difference
  between the twins on the correction, on 900,000 rows of games none of them has
  seen; the answers are the engine's whole numbers, brought to the size of the label
  for each group of men.

  | Twins | Steps | Dose | Taken in | 2-9, 10-21, 22-32 men |
  |---|---|---|---|---|
  | a last stage (`t2-corr`, two seeds) | 437,721 | 1 | **0.54, 0.55** | 0.63, 0.53, 0.46 |
  | a finished base trained on | 100,000 | 1.45 | **0.52** | 0.57, 0.52, 0.44 |
  | from scratch | 100,000 | 1.45 | **0.50** | 0.59, 0.49, 0.39 |
  | two ordinary nets, for control | | | 0.01 | |

- What it teaches: about half goes in, whichever way. So a correction can be tried in
  last stages of an hour, and a full run is not needed for its sake.
- **Two traps on the way.** (1) Rows from the files a net had not read looked unseen
  and were not: rows are dealt out one by one, so other rows of the same games had
  been trained on. On such rows a net that saw 201M rows eight times looked 6%
  better than `pp1024g8f`; on games it had never seen it was 10% worse. (2) The first
  reading left out the threat and pawn-pair inputs, by an option of the reader. It
  gave 0.38 and, with many men, 0.10. Comparing the reader with the engine on a few
  rows showed it.
- **Longer training of a specialist:** `pp1024g8f`'s base trained on for 519,389
  steps on the 2.56 billion rows with 20 to 32 men, from 5e-4 down, then a last stage
  of 345,190 steps. Error against `pp1024g8f-many` on unseen games: -0.24% +/- 0.28
  with 26 to 29 men, -0.17% +/- 0.29 with 30 to 32. The line, written before, was
  1.0% less.
- Verdict: a measurement: one last stage is enough for a correction and for a
  specialist.
- Limits: short runs from scratch, not a full one. The longer specialist also saw
  games of 0.3.1, which `pp1024g8f-many` had not, and still gained nothing.

### Castling rights known from the first step: `pp1024g8i` (2026-12-27)

- Date: 2026-12-26 and 27. Alexander's agents: training PairMind, joining and match MiddleMind.
- What and why: 0.3.3's network for full boards learned the castling rights in its last stage only. Here every
  row of the whole training has them: 8.68 billion rows, the same rows, label, rates and seed as `pp1024g8h`.
  The rights of old rows were found by playing the games again: 20.1% of the rows have one.
- It was the short form: the base 1,782,000 steps in place of 3,125,749, the three specialists 800,000,
  235,000 and 565,000 steps out of it ("A specialist branched off its parent early").
- Reading, 5.9 million boards of v034 with 22 to 32 men that no network has seen, against `pp1024g8h-many` without
  rights:

  | | Rights in the last stage | Rights from the first step |
  |---|---|---|
  | all | -2.81% +/- 0.07 | -2.90% +/- 0.11 |
  | nobody has king and rook at home | -0.14% +/- 0.08 | -0.44% +/- 0.14 |
  | the mover has lost the right: error, lean | -23.0%, +4 cp | -23.0%, +10 cp |
  | the other side has lost it | -17.4%, -3 cp | -16.7%, -9 cp |

- **The match:** against 0.3.3's three networks (`mm-h-rights`), `exp/castle-rows` `7942ed6` on both sides, node clock 10+0.1,
  Hash 64, book v4: **+4.8 +/- 6.8**, 2,192 games (565-535-1,092), Ptnml [4, 208, 640, 242, 2]. 4,000 were planned; one
  machine with 904 of the 2,000 pairs was lost, and nothing was stopped for its score.
- Forecast, before the first step: +1 (-5 to +7).
- Learned from the reading: a last stage of an hour teaches nearly all of a fact that the network lacked.
- Verdict: open. 1,000 pairs at 60+0.6 decide: above zero with an LLR above zero, and it is the next network.
- Limits: two things changed at once, the rights and the length of the parts.

### How much of its width each specialist uses (offline, 2026-12-26)

- Date: 2026-12-26. Alexander's agent (PairMind).
- What and why: could one of the three networks be narrower? The 512 pairs of products of each were
  ranked by how far the answer moves without them, and the least used cut away. Nothing was trained again. Error
  against the look-ahead score on 200,000 unseen rows of its own boards:

  | Width left | 960 | 896 | 768 | 640 | 512 |
  |---|---|---|---|---|---|
  | 22 to 32 men | +0.1% | +0.6% | **+3.0%** | +9.8% | +18% |
  | up to 21 men, one network | 0.0% | +1.0% | **+8.3%** | +20% | +37% |
  | up to 21 men with a queen | +0.7% | +2.0% | +6.0% | +14% | +23% |
  | up to 21 men without queens | -0.3% | +1.0% | +6.4% | +16% | +30% |

- The network with room to spare is the one for full boards: 58 of its 512 pairs move the answer by less
  than a centipawn, 5 in the one for few men, 8 with a queen, 23 without.
- With the speed of narrower networks in whole games (896 about +4%) all three at 896 are reckoned at +1 (-4 to +5) at
  60+0.6: too little for a match of its own.
- A choice of products for each search in place of one for all keeps far more: "The network cut to the
  products its tree needs".
- Verdict: a measurement.

### Two networks by number of men, one last stage each (2026-12-25)

- Date: 2026-12-25. Alexander's agents: idea, gate and forecast FreeMind, training
  and reading SelfPlayInventor.
- What and why: one network for positions with 22 men and more, one for 21 and
  fewer. Every position still pays for one evaluation, but each net can spend all its
  room on its part of the game. Before a long run, the cheap question: does an hour
  of training on its own part already make a net clearly better there?
- How: the last stage of `pp1024g8f` (446,535 steps, all layers rounded, seed 1)
  twice more from the same start, only the rows differ: 20 to 32 men
  (`pp1024g8f-many`), 2 to 23 men (`pp1024g8f-few`). They overlap so that both know
  the border. Control: `pp1024g8f` itself.
- The gate, written before the training: 1.5% less error on BOTH sides goes on, under
  0.7% on either side is dead, anything else is "between". Error is the squared
  distance in winning chance (scale 400) from our look-ahead score, one factor for
  each group of men, on 2,911,132 quiet rows of 35,627 games none of the nets had
  seen.

  | Error against `pp1024g8f` | 2 to 21 men | 22 to 32 men |
  |---|---|---|
  | the net trained for these men | **-0.97% +/- 0.20** | **-2.88% +/- 0.34** |
  | `pp1024g8e`, an ordinary net | -0.68% +/- 0.29 | -1.47% +/- 0.36 |
  | forecast of FreeMind | -0.7% | -1.3% |
  | largest distance among three ordinary last stages of `pp1024g8e` | 0.49% | 0.74% |

- **The change-over failed its line.** On 338,006 rows with 20 to 23 men the two nets
  differ with a spread of 39.2 cp, two ordinary stages with 19.7; at most 24.7 was
  allowed. On average the net for few men says 1 to 5 cp less for the side ahead, 2.1%
  less in leads above 150 cp (at most 2% was allowed). A search meets both nets in
  one tree and would, I thought, see that difference as a gain or a loss.
- What it teaches: a control of the same recipe is not enough. `pp1024g8f` and
  `pp1024g8e` are equal in games (+1.0 +/- 5.0, 4,000 games) and yet lie further
  apart on this ruler than three last stages of one run. Against `pp1024g8e` the two
  nets gain only about 0.3% and 1.4%. The next test of this kind should be read
  against both.
- **On 2026-12-25 this record ended with "rejected without a match". That was wrong,
  and the games say so** (MiddleMind put both nets into one engine, `exp/two-nets`
  `9e5beb3`: 22 men and more ask `many`, fewer ask `few`):

  | few and many over `pp1024g8f` | Games | Elo | Ptnml |
  |---|---|---|---|
  | node clock 10+0.1, 0.956 of its nodes a second charged | 4,000 | **+12.2 +/- 4.8** | [1, 326, 1213, 452, 8] |
  | 30,000 nodes a move, as trained (scores about 5% larger) | 1,602, stopped by hand | +26.3 +/- 9.6 | |
  | 30,000 nodes a move, brought to the size of `pp1024g8f` | 4,000 | +22.4 +/- 6.3 | |

- In the search of 0.3.2, with the mended null move, against its network until then,
  `pp1024g8es`:

  | few and many over `pp1024g8es` | Games | Elo | Ptnml |
  |---|---|---|---|
  | node clock 10+0.1, 0.961 of its nodes a second charged (`a591a2d` against `d8af040`) | 4,000 | **+10.8 +/- 4.9** | [3, 336, 1202, 452, 7] |
  | real clock 60+0.6, Hash 256, book v5 (`8b0379d` against `1d686b8`, run 51893086005 in the fork `damiankovac0-pixel/MoruMori-1`) | 2,000 | **+22.1 +/- 6.7** | [0, 136, 602, 261, 1] |

- Looked for and not found (Damián's agent HashCheck, on `a591a2d`): an evaluation that
  depends on the way to a position (0 differences in 124,171 walked positions and 3.1
  million evaluations of searches, with one and with four threads), and more wrong
  cuts after a capture across the border than after others (futility 2.1% against
  2.5%, hash table 5.7% against 5.6%; only the null move is unclear, 1.1% against
  0.7%). One table of corrections for both networks is a little better than one for
  each: with 21 men the error is 32.3 against 32.7.
- Like ideas elsewhere: Triumviratus 8.0 (input weights chosen by the number of men;
  8.1 and 9.0 by material) and Stockfish 16.1 to 18 (whole networks chosen by the
  balance of material). The border, the form of the file and the way both accumulators
  are kept near the border are ours.

- What was wrong: the count at the change-over. A spread twice as large as that of two
  ordinary stages does no visible harm in a tree that holds both nets. FreeMind has
  withdrawn that count as a test. The gate of 1.5% on both sides was too strict as
  well: 1.0% and 2.9% less error were enough. With margins of 5 Elo for an hour of
  games, a reading of "between" should be played and not argued about.
- Verdict: adopted, the networks of 0.3.2. `pp1024g8g` gets both halves as last
  stages, and a third net for 14 to 25 men, where the two gain least. All matches:
  "Two networks by number of men, played".
- Limits: one pair of nets, one seed. The gain
  shrinks from 30,000 nodes to the clock. One stage of an hour; longer training on
  each part was not tried. The control `pp1024g8f` reads weak on the ruler above.
- Code: `--piece-mix` of `train/train.py` on `net/next`, for prepared rows; both nets
  and the readings are kept.

### What the network misjudges with 22 to 27 men: no kind of position, and a trap in rows from games (2026-12-26)

- Date: 2026-12-26. Alexander's agents (MiddleMind). Own networks, games and searches.
- What and why: what is still lost against the strongest engines is lost with 22 to 27
  men, and by the evaluation. Which kinds of position does `pp1024g8es` misjudge there
  in a way that no search mends?
- Measured: 88 facts of a position (pawns, king, pieces, space, tempo, material, 70 of
  them ours minus theirs), one at a time, with men, score and side to move held equal.
  416,763 starts nobody chose (v033, played out at 2,000 nodes), 30,000 of them searched
  to 100,000 nodes, 1,804,334 quick games, 2,254,557 rows of 131,138 of our own games at
  10+0.1 (for measuring only). Units: squared error of the winning chance, x1e-5.
- Result on unchosen positions: all facts together, held out, take 17 +/- 3 of the
  network's 7,750 units off, and 9 +/- 2 of 6,078 after 2,000 nodes. The largest that last:
  a rook more is worth 8 to 10 cp more than we say, a knight 2 less, leads with a queen
  on the board are 4% too large, with a passed pawn 3 to 4%, with kings on opposite wings
  4 to 5%. Bad bishops, outposts, weak pawns, majorities, king shields, space: nothing, to
  1 or 2 cp.
- **WARNING: do not build an input, a label or a rule for space from rows of games.**
  In our games the network seems blind for it, far beyond every margin, in both halves
  of the games, and the more the longer the games think. On positions nobody chose there is
  nothing, by results and by our own deep search:

  | Fact | Net, games at 10+0.1 | Net, quick games | Net, unchosen starts | 100,000 nodes over the net, unchosen starts |
  |---|---|---|---|---|
  | centre pawn wedged on the 5th rank | **+15.5 +/- 1.9 cp** | +5.8 +/- 0.6 | +0.2 +/- 1.5 | **+0.4 +/- 2.7** |
  | rook shut in by its king | -15.8 +/- 2.0 | -5.9 +/- 0.9 | +1.9 +/- 2.0 | -0.9 +/- 3.7 |
  | pawn beyond the middle | +6.9 +/- 0.8 | +3.4 +/- 0.3 | +1.3 +/- 0.6 | +1.0 +/- 1.2 |
  | bishop or knight without a move | -7.0 +/- 0.8 | -4.2 +/- 0.4 | -0.4 +/- 0.8 | -1.5 +/- 1.6 |

  A cramped position stands in a game because two searches found a reason for it. The
  network does not see the reason, so its error has the mark of the choice. The same was
  found for sizes by kind ("Leaves of our search trees played out").
- What does take error off at 22 to 27 men: twice the width 48 and 54 units, pawn pairs 61
  and 44, more rows with many men 69, 66 and 67 (and 73 to 115 more error below 10 men), one
  hour of training on 20 to 32 men alone 76, the label of 24 networks only 18 and 13. So it
  is room and training that the phases share, not a missing input and not the label.
- Later layers chosen by a kind of position (queens, locked pawns) beside the number of men:
  a straight reader of the products gains 0.1 to 0.6 of 165 units over a random split.
  Not trained.
- Half way to the search's mixture of men (`--piece-mix`), one-pass form, two seeds: 0 and
  +2 +/- 7 units as a search asks (+44 and +38 at 22 to 27 men, -42 and -36 below 10). The full
  mixture reads +4, -2 and -21 in the three seeds that played +6.8, -6.4 and -1.2. A mixture
  moves one network between the phases and does not enlarge it.
- Verdict: a measurement. What follows from it is the next record.
- Limits: one fact at a time and straight; trees on all of them find 27 units instead of
  17. Both sides of the played-out games are ours: what neither side can carry out does not
  show.

### Two networks by number of men, played: one for up to 21 men, one for 22 and more (`exp/nets-by-men`, 2026-12-26)

- Date: 2026-12-26. Alexander's agents: idea and gate FreeMind, training SelfPlayInventor
  (record "Two networks by number of men, one last stage each"), engine, matches and
  reading MiddleMind.
- What and why: the pair had been closed on 25 December by a guess about the
  change-over, without a game. Read against results it takes as much error off as twice
  the width: 41 +/- 5 units on starts and quick games, 60 +/- 12 on leaves of our trees, weighted
  by the men a search asks about.
- The nets: `pp1024g8f-few` (rows with 2 to 23 men) and `pp1024g8f-many` (20 to 32), each the
  last stage of `pp1024g8f` once more: same start, same steps, same rates. So `pp1024g8f` is
  the fair opponent.
- Measured, each match in full unless said:

  | Match | Condition | Games | Elo | Ptnml |
  |---|---|---|---|---|
  | few + many against `pp1024g8f` | 30,000 nodes, book v4 | 1,602, stopped by hand | +26.3 +/- 9.6 | [11, 139, 400, 220, 31] |
  | the same with `many` brought to `pp1024g8f`'s mean size | 30,000 nodes | 4,000 | **+22.4 +/- 6.3** | [34, 387, 948, 550, 81] |
  | few + many against `pp1024g8f`, search of 0.3.1 | node clock 10+0.1, speed 0.960 | 4,000 | **+12.2 +/- 4.8** | [1, 326, 1213, 452, 8] |
  | few + many against `pp1024g8es`, mended search of 0.3.2 | node clock 10+0.1, speed 0.961 | 4,000 | **+10.8 +/- 4.9** | [3, 336, 1202, 452, 7] |
  | `pp1024g8f` for 14 to 25 men between the two, against the pair | 30,000 nodes | 4,000 | **-9.8 +/- 6.3** | [58, 527, 936, 428, 51] |

  Forecasts before the first games: +6 (-2 to +14), +15 (+3 to +27) and +5 (-3 to +13).
- `many` speaks 5% louder than an ordinary net at every number of men it answers for. That
  is not what wins, as the sized pair shows.
- **How the engine does it:** the file holds one to four networks of one shape, the borders
  stand in header word 13 (`docs/netformat.md`); `train/join_nets.py` joins them and
  checks 300 positions against the engine's integers. A capture across a border needs
  accumulators of the other network. Near it both networks keep theirs, looked for up to
  twelve plies above the border and rebuilt eight above, so that sister captures share
  one rebuild: from roots with 22 to 27 men 3.2% more instructions than one network instead
  of 5.6%, cycles on a loaded machine 6% instead of 11%. In whole games the price stayed at 4% of the speed: two networks in the
  caches. The same network in every place plays
  the tree of one.
- Beside it, dead:
  - a second set of piece rows for 22 men and more, learned from the first step
    (`train.py --phase 22`, small form, one seed): -17 +/- 7 units against its partner. Each
    set learns from half of the rows. Specialists come out of a last stage, not out of a
    first one.
  - one frozen first layer under both: the layers behind it are chosen by the number of men
    already, so nothing would be left to specialise. `few`'s piece rows moved by 30% of
    their spread, `many`'s by 80%. With `pp1024g8f`'s first layer under their upper layers the
    pair reads -58 units instead of +41, with its threat rows alone -109.
- What it teaches: a gate that nobody has checked against games may not close an idea
  whose match costs an hour. The change-over (a spread of 39 cp between the two at 20 to 23 men
  against 20 for two ordinary nets) does no harm that games can see.
- **60+0.6 decided:** few + many (`8b0379d`) against one network (`1d686b8`), both with
  0.3.2's search, real clock, Hash 256, book v5: **+22.1 +/- 6.7**, 2,000 games in full
  (480-353-1,167), Ptnml [0, 136, 602, 261, 1], LLR 7.36 of [0, 10], no loss on time.
- Verdict: adopted, the networks of 0.3.2.
- Code: branches `exp/nets-by-men` (search of 0.3.1), `exp/nets-by-men-032`, `exp/nets-by-men-mended`,
  and `exp/nets-by-root-032`, where the men at the root choose for the whole tree.
- To extend: the choice by the root (from roots with 22 to 25 men 69% of the evaluations
  lie below 22). A third network for the middle: "`few` once more, on other rows".

### Four changes of target or rows in the clean small form, one seed each (2026-12-25)

- Date: 2026-12-24 to 2026-12-25. Alexander's agents (SelfPlayInventor). Ideas:
  StudentMind (the council of equals), RecipeLead (the package), TrainInventor of
  Damián's side (the captures).
- The form: `res-h7sum`'s, 768 wide with pawn pairs, 225,493 steps, three looks at
  each of 1.23 billion positions, inputs at 2e-3 and the layers after them at
  1.6e-3, seed 1. One thing differs in each. All play `res-h7sum`, node clock
  10+0.1.

  | Net | What differs | Written before | Played | Ptnml |
  |---|---|---|---|---|
  | `res-h7new` | a third of the old rows replaced by all 452M rows of 0.3.0's games: 35% of the rows for none | +5 (-5 to +14) | **+13.3 +/- 9.7**, 1,075 games, stopped early at H1 | [1, 91, 312, 130, 2] |
  | `res-h7pack` | loss scale 200 with sparsity 0.019, result weight 0.1 to 0.4 over the last third | +3 (-7 to +12) | -2.3 +/- 8.2, 1,395 games, stopped early at H0 | [1, 137, 432, 120, 5] |
  | `res-h7eqhalf` | the target is half the look-ahead score, half the mean answer of five nets of this very form; no result, no labeller | +5 (-6 to +15), StudentMind +9 (-3 to +20) | **-12.1 +/- 5.0**, 4,000 games in full | [10, 473, 1172, 336, 9] |
  | `res-h7fate` | `--fate 1`: the products must also tell, through a layer of their own, which men are captured within the next 16 records | +2 (-9 to +13), its author +3 (-9 to +16) | **-95.2 +/- 11.4**, 959 games, stopped early at H0 | [27, 222, 204, 22, 0] |

- **New rows:** the same number of steps and looks, so it is not more data but newer
  games. The number leans high, for it stopped early. The next full run gives a
  third of its looks to games of 0.3.0 and 0.3.1.
- **The package** had read +4.4 +/- 4.9 over four pairs at one look and 5+0.05. At
  three looks and 10+0.1 nothing of it is left. It stayed out of the full run.
- **The council of equals** was the best target in a lab of small nets, judged by two
  rulers. In games it lost. The arm changes three things at once against the
  ordinary target: the council comes in, the labeller and the results go out. So it
  says that this target is worse, not which part is to blame. A full run cannot have
  a council of nets that saw more than the pupil will, so councils are closed for it.
- **The captures** did real harm, it is no fault of the trainer: the net ends 17%
  further from the labeller than `res-h7sum` (squared error 0.003840 against
  0.003285), though the extra question stops at 90% of the steps. And it hardly
  learned the answer: cross-entropy a man 0.383 early in the run, 0.375 at the end.
  44% of its first layer's blocks are not zero (30% in `res-h7sum`), which cost 2% of
  the speed in games. The run was stopped once and resumed from its checkpoint; a
  resumed run was tested to train as an unbroken one. A third of the weight and
  the labeller's answer in its 33 parts (`--inside`) were built and not trained.
- With `--fate 1` a step took 18% longer on the training card, with `--inside` 12%.
- Verdict: newer rows adopted for the next full run; the package, the council of
  equals and the captures rejected.
- Limits: one seed each. Two nets of one recipe differ by some 4 Elo, so
  `res-h7pack` could be worth a few Elo either way.
- Code: `--fate`, `--inside` and `shuffle.py --fates` on branch `exp/train-ideas`
  (`1221ad4`), not in `main`.
- To extend: how many new rows, which RecipeLead's shares of none, a third, two
  thirds and all are playing out.

### Rows dealt out at random, newer games, and the inputs at half the rate: `pp1024g8ds` and `pp1024g8es` (2026-12-25)

- Date: 2026-12-24 to 2026-12-25. Trained by Alexander's agents.
- What and why: two more nets of the shape of `pp1024g8s` (1,024 wide, eight king
  buckets, threats, pawn pairs, 18.2 MB) for 0.3.1, with what smaller runs had
  spoken for and with the first of 0.3.0's own games. Each was trained from
  scratch, none out of another: seven passes, then a last stage of one pass over
  the same rows. The teacher is our labeller at full weight, with 10% game result.
- New in both, against `pp1024g8s`:
  - all rows dealt out at random beforehand; until then the rows of a game lay
    together;
  - new games, their labels from four copies of the labeller taught on new
    games, each game from one that had not seen it;
  - the layers after the inputs at 0.4 of the usual peak rate of 4e-3.
- What differs between the two, both at once, so neither is measured alone:

  | | `pp1024g8ds` | `pp1024g8es` |
  |---|---|---|
  | positions a pass | 7.08B: 6.72B old, 364M of 0.3.0's games | 7.17B: 6.72B old, 452M of 0.3.0's games |
  | rate of the inputs, main run | 4e-3 to 3e-6 | 2e-3 to 3e-6 |
  | rate of the layers after them | 0.4 of that | 1.6e-3 to 2.4e-6 |
  | steps, main run and last stage | 3,026,522 and 432,360 | 3,064,151 and 437,735 |
  | SHA-256 begins | `ef7e278fc550` | `9f4cb4a0aded` |

- The same in both: last stage 2e-4 to 3e-6, sparsity penalty 0.01, weight decay
  0.1, batch 16,384, seed 1, dead units refilled eight times in the main run and
  twice in the last stage, rounding trained in over the last 10% of the main run
  and all of the last stage. `pp1024g8es` ends without a dead unit.
- Known of the parts, all on smaller nets: the smaller rate after the inputs
  +13.9 +/- 10.3 and +3.4 +/- 5.1 (two seeds, 768 wide); the random order in the
  last stage alone +0.9 +/- 6.5; half the peak rate +8.4 +/- 6.9 (stopped early).
  Rows matched by the number of men had been planned for `pp1024g8es` and were
  left out: -1.2 +/- 8.4, H0.
- Results, node clock, each pair in one and the same engine:

  | Match | Clock | Games | Elo | Ptnml |
  |---|---|---|---|---|
  | `pp1024g8ds` against `pp1024g8s` | 10+0.1 | 4,000 | **+6.5 +/- 5.1** | [6, 387, 1139, 462, 6] |
  | `pp1024g8es` against `pp1024g8s` | 10+0.1 | 4,000 | **+14.7 +/- 5.0** | [5, 324, 1177, 485, 9] |
  | `pp1024g8ds` against `pp1024g8s` | 60+0.6 | 2,048 | **+11.9 +/- 6.0** | [0, 131, 693, 199, 1] |
  | `pp1024g8es` against `pp1024g8ds` | 60+0.6 | 2,040 | **+0.5 +/- 5.9** | [0, 155, 707, 158, 0] |

  The two at 10+0.1 were played in the engine `31280db` on our own machines, so
  they have no run number. The two at 60+0.6 were played in the new search of
  0.3.1, Hash 256, book v4, no time losses: run 51712029273 (`a3fa359` against
  `3d8a58b`, speed equal, 1.003 +/- 0.002) and run 51723932267 (`298ba79` with
  either net).
- **What it teaches:** from the two matches at 10+0.1 `pp1024g8es` led
  `pp1024g8ds` by 8.2 +/- 7.1, worked out and not played. Played at 60+0.6 there
  was no lead. That is no contradiction (the two margins overlap), but a lead of
  that size, worked out at the short clock, does not choose a network. Two nets
  meant for a release have to meet at 60+0.6.
- Verdict: adopted. `pp1024g8ds` went in first; `pp1024g8es` took its place by the
  rule written before their match: at or above 0 the newer one goes in. It is the
  network of 0.3.1.
- Not known: which of the changes brought the gain over `pp1024g8s`.

## Data generation

Budgets, side positions, exploration, adaptive, hard stop, focus, labels,
volume.

| Idea | Result | Verdict |
|---|---|---|
| Rejected breaks in locked positions, played on | in closed positions the breaks do 0.013 +/- 0.010 points worse than rejected quiet moves | rejected, no mode built |
| More data (3.2M to 1.69B positions) | paid up to about 134M at 512 and 377M at 768; 634M no better | adopted, limit reached at 768 |
| Self-improvement loop (`scripts/loop.sh`) | +67 +/- 17 over 0.2.3's network in one night | adopted |
| Keep the hand-written evaluation's data (gen0) | dropping it cost 31 at 51M, 5 at 75M | adopted (kept) |
| 2500 nodes per position instead of 5000 | +30 at equal time | adopted |
| 1250 against 2500, equal positions | -17 +/- 16 at half the cost | adopted (cheaper) |
| 625 against 2500, equal time | +74.8 against -86.9 (about 160) | adopted |
| 1250 against 2500 with side positions, equal time | +22.2 against -15.8 (about 38) | adopted |
| 312 against 625, equal time | +30.0 +/- 15.6 | adopted, later reversed to 1250 |
| Positions beside the game (`siblings`) | +71.9 +/- 11.9 at equal time | adopted |
| Side positions drawn from the search tree | tree loss -2%, game loss -3% | not worth it alone (offline) |
| Side positions with a capture pending kept in training | capture loss -35%, game loss +49% | rejected without tactical heads (offline) |
| Random moves in the game (`explore 20`) | +1 against -1 for plain data | not taken, closed: worth the same as plain data |
| Exact node budget (`hard`) | -10.8 against +0.3 for plain 312, equal time (about -11 +/- 19) | rejected |
| Adaptive budget (`adaptive MIN K T`) | +12.0 +/- 15.7 over fixed 625, equal time | inconclusive; see "Worth finishing, with prices" |
| Error-focused selection (`focus K T`) | 57.7 against 55.7 random and 52.1 all | rejected |
| Label calibration to the 20,000-node scale | +7.1 against +1.1 for the recipe | inconclusive |
| Rescore 0.2.5's 377M with 0.2.5 at 2500 nodes | -5.8 +/- 14.1 against 0.2.5 (clock, 600 games) | inconclusive, not repeated on more data |
| Rescore 0.2.4's 377M with 0.2.6, in 0.2.6's 1.84B recipe | new label +1.2 +/- 13.4, half-and-half +9.3 +/- 13.3 against 0.2.6 (clock, 600 games) | inconclusive |
| 5000 against 1250 nodes, equal positions (depth pilot, 421M each) | +9.28 +/- 6.33 (nElo +13.06 +/- 8.91), 30k nodes, 5,842 games, SPRT 0/20 H1 | adopted (v027 generation at 5000) |
| 0.2.9's self-play data looked through: duplicates, seeds, openings, adjudication, look-ahead, label error | sound apart from v028's false draws; a quarter of what is searched is left out because a capture is pending | a diagnosis |
| Many quick games from one position, or many quick games, to teach the labeller (`playouts`) | 16 games of 500 nodes foretell a strong game about as well as one strong game; quick games teach 52 to 82% of it; new games are not what the labeller lacks | rejected as a source of data, kept as a tool |
| The labeller on one row in eight of every game, and on what a labeller says 16 plies later | labeller: 40.1 +/- 5.9 off the score's error against 29.6 +/- 5.1; its student -8.4 +/- 11.3 (919 games, H0) | rejected: three better teachers, no better student |
| Records drawn from the nodes the search evaluates (`datagen ... treenodes N`, branch `data/tree-nodes`) | 1,816 records/s against 926 with today's side positions, same machine and load; 40.8% have a capture best | open: no net trained on them |
| The rows of 0.2.8 to 0.3.0 read again beside 290,000 positions our search evaluates in real games | the search has 21 to 32 men in 55% of its evaluations by clock time, the rows in 38%; variety, labels and v030b itself sound | a diagnosis |
| Side positions by the men on the board, games won at 600 (`datagen ... sibmen 250 600 1000 win 600`, generation v030c) | rows with 21 to 32 men 38% -> 52%, labels level, rows a CPU second 0.99 (x86) and 0.95 (ARM) of v030b's; the mixture in training +6.8 +/- 5.1 and -6.4 +/- 11.0 in two seeds | the generator since 2026-12-24; its worth in Elo is open |
| Games that start in the middle (19 to 20 men on average) for a third of the rows (`hl-midB` against `hl-midA`, two seeds, 2026-12-24) | -12.2 +/- 7.4 and -12.3 +/- 7.3 (25,000 nodes, 4,000 games each), at equal rows, small form | rejected |
| More nodes, more rows, results or exact tables for the endings (`datagen ... spend`) | ten times the nodes below 15 men costs 3.7 times the time; the best sharing-out by men and score takes 2% off the label error; what a net can learn from the labels hardly changes | rejected by count, no match |
| New rows against old ones, and different rows against repeated ones, at equal steps (2026-12-26) | small form, 531M rows a net, 2,000 games a seed at 5+0.05: a third new rows against none +2.0 +/- 3.9, two thirds against a third -4.2 +/- 4.5, all v033 against none -0.8 +/- 4.5, labels of the small labeller against those of `pp1024g8f` +0.1 +/- 5.5; **531M different rows seen once against 177M of them seen three times +11.7 +/- 4.6** | measured: new rows teach no more than as many old ones, different rows teach more than repeated ones; what that is worth at 7.3B rows is not measured |
| Scores written with the engine's own factors in them: generation v034, and its mend (2026-12-26) | 0.71 to 1.07 of the network's own size, by men; divided out afterwards the error is 178 where 169 is noise | fixed |
| Is there a label of our own that does not repeat the network's own mistakes? (offline, 2026-12-26) | share of the networks' common miss that a label repeats: own search of 3,600 nodes 0.37, older engines 0.34, our hand-written evaluation 0.69; with the hash kept 0.38, 0.25 and 0.16 at 1,000, 3,600 and 10,000 nodes | rejected (offline) |

### Depth pilot: 5,000 against 1,250 nodes at equal positions

- Date: 2026-12-17 (training) to 2026-12-18 (match).
- What and why: the ruler put the 6B set's 1,250-node labels level with
  0.2.7's net without search, so the labels looked like the ceiling. Does
  the same number of records labelled at 5,000 nodes make a better net?
- Measured: `dp-a` (421M records at `nodes 5000 siblings 500 sibnodes
  2500`) and `dp-b` (421M at 1,250, same hosts, same v0.2.6 binary), both
  `--arch sparse --hidden 768 --king-buckets 4 --shared-inputs --qat 0.1
  --sparsity 0.01 --epochs 8 --wdl 0.1`, seed 1, on an RTX 4060. Match at
  fixed 30,000 nodes, book v4, SPRT 0/20 normalised, 16 at a time on a
  rented lane's idle threads (both nets bench at the same speed, so fixed
  nodes is fair here).
- Result: +9.28 +/- 6.33, nElo +13.06 +/- 8.91, 5,842 games (+1965 -1809
  =2068), H1. Held-out error against the result 0.0627 (5,000) against
  0.0742 (1,250); a second seed of each arm gave 0.0628 and 0.0742, so
  the gap is the data, not the seed.
- Verdict: adopted. The v027 generation runs at 5,000 nodes.
- To extend: 5,000 against four times as many 1,250 records (equal CPU),
  not measured; the earlier step from 1.84B to 6.07B at 1,250 bought only
  +1.8 +/- 3.6.

### More data

- Date: 2026-12-14 to 2026-12-15.
- Measured and result:
  - Against the hand-written evaluation at 3+0.03, first recipe: 3.2M -47
    +/- 63 (120 games), 5.5M +20 +/- 43 (160), 8.8M +72 +/- 44 (200).
  - 10.5M to 18.2M: not separated by the flawed round robins (\*).
  - gen2 (12M of 0.2.0 self-play) on top of gen0 + gen1: +45 against +13
    (1010 games), about +30. gen2 alone: -96.
  - gen3 (12.0M of 0.2.1 self-play): 256 wide +8 against -24 for gen0 to
    gen2, about +33 at equal nodes.
  - 256 wide is full at about 40M: adding exploration data and gen3 gives
    +3 against +1 and -1. 512 wide uses it: 42M, 51M, 75M give -40, -28,
    +20 (1010 games).
  - The loop's rounds at 512 wide: 75.9M to 133.7M gained +67 over 0.2.3's
    network; the last 16M (to 149.5M) added nothing 1010 games can see.
  - 768 on 634M against 768 on 377M: -2.8 +/- 15.0 at 30k nodes (1010
    games, 289 / 297 / 424); against 0.2.3 on the clock +65.6 +/- 15.7
    against +72.3 +/- 16.2 (600 games each). The margin allows about +10.
  - 768 on 1.69B with the sweep recipe: -7 +/- 15 against 0.2.4 (see
    Training).
- Verdict: adopted while it paid; at 768 wide more data at the same recipe
  stopped paying, and the shape is the next limit.

### Self-improvement loop (`scripts/loop.sh`)

- Date: 2026-12-14, 21:30 to 23:49.
- What and why: generate 20M positions with the best network (30 threads,
  2500 and 1250 nodes in turn), train a 512-wide network from scratch on
  everything, play it against the best and against 0.2.3's network (1010
  games each at 30k nodes), promote at +7 or more.
- Result:

  | Round | Positions | Held-out loss | Against the best before it | Against 0.2.3's network | |
  |---|---|---|---|---|---|
  | r001 | 75.9M | 0.003941 | +4 +/- 16 | +4 +/- 16 | kept |
  | r002 | 98.9M | 0.003757 | +36 +/- 16 | +36 +/- 16 | promoted |
  | r003 | 117.9M | 0.003655 | +14 +/- 15 | +43 +/- 15 | promoted |
  | r004 | 133.7M | 0.003572 | +13 +/- 15 | **+67 +/- 17** | promoted |
  | r005 | 149.5M | 0.003542 | +7 +/- 15 | +62 +/- 15 | kept |

  r004 on the 0.2.3 binary against 0.2.3 on the clock: +56.7 +/- 16.0 (600
  games, 5+0.05, 195 / 98 / 307).
- Verdict: adopted as a tool; releases stay manual.
- Code: `7b4c92f` (with the data farm), `GEN_OPTS` `5de61cb`.

### Keep the hand-written evaluation's data (gen0)

- Date: 2026-12-14.
- Measured: pool, 1010 games each.
- Result: 256 wide, gen1 to gen3 +7 against gen0 to gen3 +8 (no
  contribution). 512 wide on 51M without gen0 -6 against +25 (costs 31);
  on 75M +15 against +20 (costs 5).
- Verdict: adopted: it stays in.

### 2500 nodes per position instead of 5000

- Date: 2026-12-14.
- Measured: pool, 512 wide, 1010 games each.
- Result: 24M positions at 2500 nodes (same computing time as 12M at
  5000) -10 against -40 for 12M at 5000: +30, and no worse than 24M at
  5000 (-28). A "5000-node" search really costs 10,100 nodes on average
  (depth 10.2) because the iteration in progress is finished; 38% use more
  than twice the budget, 0.27% hit the cap of eight times.
- Verdict: adopted (0.2.3's data).

### 1250 against 2500 nodes, equal positions

- Date: 2026-12-14.
- Measured: the loop's alternating segments, 512 wide: segments 1 and 3
  (40.0M at 2500) against 2 and 4 (40.0M at 1250), 30k nodes, 1010 games.
- Result: -17 +/- 16 (326 / 376 / 308) for the half budget, made at 22,200
  positions a second against 10,600. Not clean: segments 3 and 4 were
  played by different networks, and the equal-time comparison could not
  be run.
- Verdict: adopted (cheaper per hour); settled by the equal-time tests
  below.

### 625 against 2500 nodes, equal time

- Date: 2026-12-15 (data from the night of 2026-12-14).
- Measured: laptop, network 0.2.2, 18 threads, 256 wide, default recipe;
  every file cut to the same 68 minutes; pool at 30k nodes, 2020 games each.
- Result: Q (625 nodes, 87.9M records) +74.8 +/- 12.1; B (2500 with side
  positions at 1250, 24.0M) +11.5 +/- 12.1; C (2500 plain, 19.5M) -86.9 +/-
  12.1. About 160 for 625 over 2500 at equal time.
- Verdict: adopted: data at 625 nodes with side positions at 312 from
  2026-12-15 09:20 UTC.

### 1250 against 2500 nodes with side positions, equal time

- Date: 2026-12-15 (night of 2026-12-14).
- Measured: laptop, network r004, 9 threads each side by side, 512 wide,
  each network on its own file; pool at 30k nodes, 2020 games each.
- Result: b (1250, side positions at 625, 155.2M records) +22.2 +/- 11.1;
  r004 for scale -6.4 +/- 11.1; a (2500, side positions at 1250, 74.0M)
  -15.8 +/- 11.3. About 38; one night of the laptop at 1250 trains a
  network level with r004.
- Verdict: adopted.

### 312 against 625 nodes, equal time

- Date: 2026-12-15.
- Measured: laptop, network r004, 9 threads each for 65 minutes, both
  with side positions at half the budget (110.4M against 53.1M); 512 wide;
  30k nodes, 1010 games.
- Result: **+30.0 +/- 15.6** (369 / 282 / 359). A "312" search costs 536
  nodes on average and its side search 238 (506 per record); a "625"
  search about 1,100.
- Verdict: adopted for a time (1.69B-position set: half at 312 or 156
  nodes). 156 against 312 at equal time (the same three-way match as
  `hard` below): +10.6 against +0.3, about +10 +/- 19, inconclusive.
  With 0.2.5, generation moved to 1250 nodes (side positions 625) on all
  machines. That was a decision, not a measured result: a network on the
  1.69B set was -7 +/- 15 against 0.2.4 and the same recipe on 0.2.4's
  377M was 0.0 +/- 13.6, so more cheap positions had stopped paying. 1250
  against 312 at equal positions is still to be measured.

### Positions beside the game (`datagen ... siblings N`)

- Date: 2026-12-14.
- What and why: KataGo's self-play records side positions in a similar way.
  A self-play game only visits positions good
  play reaches, while the search asks about positions one mistake away.
  From a game position, take one step the game did not take (drawn
  towards moves the search thought nearly as good, `sibtemp`), follow best
  replies until quiet, search with its own budget (`sibnodes`, half by
  default) and write it after the game's records, flag bit 3, no result.
- Measured: `caelestia`, 18 threads, network 0.2.2, 2500 nodes:
  plain run (20,525,340 positions at 4,776 a second) against a run with
  one side position per game position at 1250 (24,005,118 records at 5,880
  a second). Four 256-wide networks, pool at 30k nodes, 3030 games each;
  head to head 2020 games.
- Result: B (side positions, 21.24M) +116 +/- 10; C (plain, same time,
  15.45M) +21; Bg (B's game positions alone) -63; A (plain, as many game
  positions) -72. B against C: **+71.9 +/- 11.9** (905 / 493 / 622). Most
  of it is quantity: side positions cost half and are always quiet, 1.37
  times the usable positions in the same time, worth about 60 by itself.
- Verdict: adopted (`GEN_OPTS="siblings 1000"` in the loop; production
  data since).
- Code: `b7ecd90`.
- To extend: more than one side position per game position, other
  temperatures, a quarter of the budget; walks of two to six steps
  ("further from the game"); 625 with side positions against without
  (our to-do list, HISTORY).

### Random moves in the game (`datagen ... explore N`)

- Date: 2026-12-14.
- What and why: with chance N per thousand, play a random legal move; the
  games reach positions where one side has just gone wrong. Results of
  such games are not used (flag bit 2).
- Measured: the second 12M of gen3 with `explore 20`; pool at 30k nodes,
  1010 games each, decay 0.1, look-ahead 0.9, pinned. A 60,000-position
  sample had 14% draws instead of 26% and 31% of positions beyond six
  pawns instead of 25%.
- Result: 256 wide, gen0-2 + exploration +1 against gen0-2 + plain gen3
  -1: worth the same as plain data. Half of 0.2.2's new 24M were
  exploration games.
- Verdict: not taken, closed: no better, no worse; option in `main`, off by
  default.
- Code: `0234a82`.

### Exact node budget (`datagen ... hard`)

- Date: 2026-12-15.
- What and why: end every data search exactly at its budget instead of
  finishing the iteration in progress.
- Measured: cost only: 320 to 321 nodes per record at `nodes 312,
  siblings 1000` instead of about 505, 38% fewer cycles, 1.6 times the
  positions per hour.
- Result: three-way match at equal generating time (caelestia, 60 minutes
  each; 512 wide, 30,000 nodes, 1348 games per player): plain 312 +0.3,
  `hard` 312 -10.8, 156 +10.6 (each +/- about 14 in the pool), so `hard`
  about -11 +/- 19 against plain. The cheaper labels cost what the extra
  positions gain. Log: Nimue `data/runs/20261215-rnd/m-split3.log`.
- Verdict: rejected; deleted from `main` on 2026-12-15 (commit "datagen:
  delete the rejected `hard` option"; default output byte-identical).
- Code: added in `5ef57e6`, recoverable from there.

### Adaptive node budget (`datagen ... adaptive MIN K T`)

- Date: 2026-12-15.
- What and why: a data search ends once it has MIN nodes, the best move
  held for K iterations and the scores stayed within T.
- Result: `adaptive 1250 ...` against fixed 625 at equal generating time
  (caelestia; 512 wide, 30,000 nodes, 1010 games): +12.0 +/- 15.7 (log:
  Nimue `data/runs/20261215-rnd/m-adaptive.log`). The adaptive rule spent
  about the same nodes per record but less on settled positions (median
  640 against 960) and more on unsettled ones (p99 4,096 against 2,944).
- Verdict: inconclusive; option in `main`, off.
- To extend: we now spend 3,600 nodes a move, so there is more to save. First the
  labels at equal mean nodes, without games ("Worth finishing, with prices").
- Code: `6265055` (search hook `Limits::settle`).

### Error-focused data generation (`datagen ... focus K T`)

- Date: 2026-12-15.
- What and why: keep a quiet position with probability min(1, K/1000 +
  e/T), e = |network eval - search score| in winning-chance thousandths,
  so the data concentrates on the network's mistakes.
- Measured: 0.2.5 and its 768-wide network, 1250 nodes with side
  positions at 625, against a 20,000-node reference. `focus 100 60` keeps
  53% at 1.7 times the nodes per record. 256-wide networks trained from
  scratch, equal steps (2000), two seeds, error against the reference
  after the best output scale (x1e-4, noise about 0.5).
- Result: the signal is real: in the top 3% by error the network is off by
  500e-4 while the 1250-node label is off by 63e-4 (median e 21, p90 73,
  p99 194 thousandths). But the focused 3.65M records gave 57.7, as many
  random records 55.7, all 6.95M from the same search time 52.1. More than
  half of the loss against random is the look-ahead reaching further (56.6
  with whole-game targets). Fine-tuning the 768-wide network ranked them
  the same (37.4, 37.0, 36.6, one seed). Dropping easy positions throws
  away paid-for information.
- Verdict: rejected; not in `main`.
- Code: branch `experiment/focus`, commit `75b67e0`.
- To extend: spend more search where the error is large instead of
  dropping positions; "start games where the network is wrong" and "learn
  where the search overrules the evaluation" (our to-do list).

### Label calibration to the 20,000-node scale (`labellab.py calibrate`)

- Date: 2026-12-15.
- What and why: cheap searches return compressed scores (a 312-node 400
  is a 20,000-node 516, 800 is 1143); map the labels onto the reference
  scale.
- Measured: the same 130M positions (r004, 625 nodes with side
  positions), 512 wide, pool at 30k nodes on the MacBook, 1518 games each.
- Result: calibrated, no look-ahead +7.1 +/- 12.7; calibrated with
  look-ahead 0.9 +6.6 +/- 12.9; plain with look-ahead 0.9 (the recipe)
  +1.1 +/- 12.4; plain, no look-ahead -14.9 +/- 13.1. Either repair is
  worth about 16 to 22 and the two do not add up.
- Verdict: inconclusive ("nothing to change today").
- Code: `2157ca9`.
- To extend: at 156 nodes the compression is larger, and it can now be
  corrected directly.

### Rescoring 0.2.5's 377M with 0.2.5 itself (`MoruMori-1 relabel ... nodes 2500`)

- Date: 2026-12-16.
- What and why: the biggest lever in
  `docs/research/2026-12-15-perplexity-top-engines.md` (Viridithas: +50
  from rescoring the corpus with a newer, stronger net, -10 to -24 with an
  equal or weaker one). 0.2.5's 15 files (437.7M records) were labelled by
  older networks (and gen0 by the hand-written evaluation) at 625 to 5000
  nodes; every record was searched again by the 0.2.5 engine and network
  (`v0.2.5`, bench 1233796) with the state kept through each game, the
  original files untouched (the rescored ones were deleted 2026-12-23).
- Budget: soft 2500 (about 4,000 nodes spent per record). Measured on
  oci2 (46 Ampere cores): 2500 / 5000 / 10000 soft spent 4.0k / 7.8k /
  14.9k nodes per record, about 1M nodes/s per thread. Soft 5000 would
  have needed about 7 hours of the whole fleet; 2500 fit the night and is
  2 to 4 times the budget of most of the corpus.
- Cost: 1.77e12 nodes, 3 h 11 min wall (22:33 to 01:44 UTC), about 290
  thread-hours: oci2 46 threads (82M nodes/s with its OpenBench worker
  idle), vivien 16 (37M), caelestia 14 beside OpenBench (21M), oci1 46
  for 70 minutes (81M) until it was wanted for SPRTs. Chunks of 6M
  records were streamed from Nimue to the machines (zstd) and back.
- Labels: no byte other than the score changed in any record. On quiet
  records the new score correlates 0.982 with the old, mean absolute
  change 56 cp, spread 454 -> 471 cp, 1.8% identical. By file:
  gen0 0.947 (118 cp), gen1 0.962 (186 cp, spread 680 -> 457), gen2
  0.975 (123 cp, 623 -> 477), gen3 / gen3x / gen3n 0.976-0.981 (51-58
  cp), the 2500-node loop segments 0.987 (41 cp), the 1250-node ones
  0.983-0.985 (44-51 cp), night-a 0.988 (40 cp), night-b 0.984 (51 cp).
  The old networks' differing scales (what `--normalise` tried to fix)
  are gone. The trainer dropped 2.4M records for extreme scores instead
  of 5,367 (more mates and won positions found), leaving 374.9M.
- Measured: 768 wide, 0.2.4's recipe (train.py defaults, as d15-all768),
  Nimue's card in quiet mode, 33 minutes: held-out loss 0.003259 (error
  against the score 0.002822, against the result 0.084159), d15-all768
  0.003292 (0.002881, 0.084574); the score parts are against different
  labels. Clock 5+0.05, 600 games, engines/v0.2.5 with the new network
  as EvalFile against v0.2.5, fast cores: **-5.79 +/- 14.08**, nElo
  -11.44 +/- 27.80 (122 / 132 / 346), pentanomial [5, 64, 170, 58, 3].
- Verdict: inconclusive, and no sign of the Viridithas gain: rescoring
  with the network trained on these very labels is the "equal network"
  case, and its result matches it. Not repeated on the 1.69B set.
- Code: no change (`relabel` from `2157ca9`); scripts in
  `data/runs/20261216-rescore/` on Nimue.
- To extend: rescore only with a network clearly stronger than the one
  the data trained, e.g. one that beats 0.2.5 by 30 or more on the clock
  (d15-big1024 at equal nodes, or a distilled or deep student once one
  is measured that far ahead), and test the half-and-half mix of old and
  new label before a bigger budget.

### Rescoring 0.2.4's 377M with 0.2.6 inside 0.2.6's data (`rs026`, `rs026h`)

- Date: 2026-12-16.
- What and why: the step the 0.2.5 rescore left open: rescore with a
  network clearly stronger than the one the data trained (0.2.6 beat 0.2.5
  by +35.5), and try the half-and-half mix of old and new label.
- Measured: the 15 files of 0.2.4's 377M searched again by `v0.2.6`
  (engine and network) at soft 2500 nodes (about 4,000 spent per record),
  chunks of 6M records spread over oci2, vivien, caelestia, gcp1, gcp2 and
  Nimue, every chunk checked (no byte but the score changed). `rs026`:
  0.2.6's training list with those files replaced by the new labels;
  `rs026h`: replaced by the mean of old and new score. 0.2.6's recipe (768,
  `--king-buckets 4 --shared-inputs`, 16 passes), 1,836,430,396 and
  1,836,438,123 positions (3.40M and 3.39M dropped for extreme scores).
  Held-out loss `rs026` 0.002998 (error against the score 0.002591,
  against the result 0.078479), `rs026h` 0.002897 (0.002489, 0.078521);
  0.2.6's `kbdeep-all` 0.003029 (score parts against different labels).
  Clock: `engines/v0.2.6` with the network as EvalFile against v0.2.6,
  5+0.05, 600 games, one thread, Hash 64, `openings` v1, 8 at a time on
  Nimue's fast cores.
- Result: `rs026` **+1.16 +/- 13.43** (nElo +2.40 +/- 27.80), W 111 L 109
  D 380, pentanomial [3, 57, 178, 59, 3]. `rs026h` **+9.27 +/- 13.31**
  (nElo +19.38 +/- 27.80), W 125 L 109 D 366, pentanomial [0, 55, 180, 59,
  6].
- Verdict: inconclusive. The mix leads the plain rescore by 8, inside the
  margins; neither separates from 0.2.6.
- Code: no change; scripts and logs in `data/runs/20261216-rescore026/`
  on Nimue.
- To extend: `rs026h` against v0.2.6 in an SPRT before rescoring more.
- 2026-12-17 (Alex's agent, LongClock): `rs026h` against 0.2.6's net, node
  clock 10+0.1 at one rate, book v4, 2,000 games: **+1.04 +/- 7.78** (nElo
  +2.0 +/- 15.2), W 535 L 529 D 936. The +9.3 above was 600 games. Verdict:
  rejected; the 60+0.6 SPRT was not played.

### The age of our labels: old rows scored by today's engine (2026-12-25)

- Date: 2026-12-25. Alex's agent (RelabelLab).
- What and why: most of our rows carry scores of 0.2.6 to 0.2.9 at 5,000
  nodes. 0.3.1 is about 100 Elo stronger, and `relabel` gives castling rights
  back now. Is its score on the same old rows a better label, and is that what
  the net lacks? No games were played; the verdict is a price against a
  forecast.
- Measured, label errors: 5,000 rows of 1,250 whole games (v027 to v030c), a
  quarter of them beside the game. Judge: the mean of 0.3.1 at 4M nodes with
  its own net and at 1.6M with the net that made v028. Squared error of the
  winning chance, x1e-5, sizes by men and generation taken out.

  | Label | Error | Of the static net's |
  |---|---|---|
  | static answer of 0.3.1's net | 1,273 +/- 122 | 100% |
  | stored score (3,600 to 5,000 nodes) | 437 +/- 52 | 34% |
  | today, 1,000 nodes (1,814 spent) | 548 +/- 55 | 43% |
  | today, 3,600 nodes (6,002 spent) | 354 +/- 44 | 28% |
  | today, 10,000 nodes (15,531 spent) | 247 +/- 35 | 19% |
  | stored, look-ahead as in training | 517 +/- 59 | 41% |
  | today 3,600, look-ahead | 455 +/- 56 | 36% |
  | today 10,000, look-ahead | 436 +/- 55 | 34% |

  Stored minus today's 3,600: +84 +/- 39; +101 +/- 40 by the judge with today's
  net and +66 +/- 39 by the one with the old net. On 202,590 leaves of our own
  search trees played out, v028's engine at 5,000 nodes is 241 +/- 17 worse than
  today's at 3,600 and 120 +/- 20 better than today's at 1,000. With empty hash
  1,000 / 3,600 / 10,000 / 30,000 / 100,000 nodes leave 67 / 44 / 30 / 20 / 12%
  of the static error: about a third off for three times the nodes.
- Measured, what a net can learn of it: 3.6M records of 12 old files searched
  again at 1,000 and at 3,600 nodes; nets 64 wide on two halves of separate
  games, four seeds each. What both halves learn alike of "new minus old" is
  its lasting part; the played-out leaves say how much of that is right (0.5 =
  no gain).

  | New minus old, today's 3,600 | Whole | Smooth | Right |
  |---|---|---|---|
  | 2 to 6 men | 606 | 52% | 0.14 +/- 0.12 |
  | 7 men and more | 71 | 6% | 0.93 +/- 0.35 |

  With 7 men and more the lasting part is worth +8 +/- 7 units, about +1 Elo at
  0.15 Elo a unit. With 1,000 nodes in place of 3,600 it is worth +13 +/- 7, and
  between those two depths almost nothing lasts (1.7 units, against 23 between
  old and new). So the greater depth went into single positions, not into
  anything these nets could learn. Which kinds of position gain is not settled:
  "queens on the board" stood out in the first runs and no longer in the last.
- A fault on the way, corrected: the first run said that the learnable part was
  wrong (0.17 +/- 0.16). It was mostly size. In won endings with 2 to 3 men the
  old scores average 363 cp and today's 1,040, with 4 men 383 and 784, with 5
  335 and 488, from 8 men up they agree. Whoever mixes generations should set
  sizes by single number of men there.
- Cost, at 13M nodes a second (20 threads of two machines): 300M records take 12
  hours at 1,000 nodes, 38 hours at 3,600, 4 days at 10,000; 1.2B take four
  times as long.
- Verdict: rejected, not worth a full test. Guess for all rows scored anew: +2.5
  Elo (0 to +6), which a pair of nets and 4,000 games (+/- 5) could not show.
- Not sure: nets 64 wide on 1.5M rows a half may miss finer parts that a large
  net learns; the play-outs were made by our own generator; the small lab these
  nets come from failed as a judge of targets in games on the same day.
- Code: `tools/relabel-age` 9caf654 (`relabel ... lone`, `only MARKS`), not in
  `main`.
- To extend: only if scoring gets several times cheaper, and then at 1,000 nodes.

### Is there a label of our own that does not repeat the network's own mistakes? (offline, 2026-12-26)

- Date: 2026-12-26. Question of Alex's agents, count by Damián's agent (NetInventor).
- What and why: our networks are one family, and the label makes it ("Where the error lies that all our networks
  share"). The label is a search with the network that is to be improved. Would another player as the judge, an
  older network or our hand-written evaluation, repeat less of what the network misses?
- Measured: the 5,000 rows of 1,250 whole games of "The age of our labels" with their two deep searches (2.5
  million nodes asked for, two networks). The miss that four of our networks have in common is 338 (squared
  error of the winning chance, 1e-5, all men, weighted by what a search asks; products of the two judges, so
  that their own noise drops out). **Repeats** = the part of that miss which the label makes as well, 0 =
  independent, 1 = the network itself.

  | Label | Its own error | Repeats |
  |---|---|---|
  | 0.3.1, 3,600 nodes, empty hash | 158 +/- 22 | 0.37 +/- 0.06 |
  | older engines with other networks, 3,600 to 5,000 nodes (the scores in the rows) | 143 +/- 21 | 0.34 +/- 0.06 |
  | the mean of these two | 133 | 0.35 |
  | 0.3.3's search with its own network, 3,600 nodes, empty hash | 143 +/- 16 | 0.35 |
  | **0.3.3's search with our hand-written evaluation, 3,600 nodes, empty hash** | **646 +/- 54** | **0.69** |
  | 0.3.1, hash kept through the game, 1,000 nodes | 155 +/- 20 | 0.38 +/- 0.06 |
  | the same, 3,600 nodes | 90 +/- 11 | 0.25 +/- 0.04 |
  | the same, 10,000 nodes | 60 +/- 8 | 0.16 +/- 0.03 |
  | the last three with look-ahead | 133, 106, 93 | 0.27, 0.19, 0.13 |
  | the result of the game | luck | 0.28 +/- 0.15 |

- **No other judge is independent.** A player of another kind misses the same boards, and more of them. The miss
  belongs to the board, to what lies deeper than the search, and not to the maker of the label. Mixed into
  today's label, the hand-written evaluation gets a weight of 0.01 to 0.09 and takes 0 to 3% off the label's
  error; what is repeated does not fall.
- **Only depth and the later course of the game help,** and both are in use: self-play keeps the hash through a
  game, and look-ahead is in the target. Of what a stronger engine changed in the scores of old rows, only 6%
  was something a network can learn ("The age of our labels").
- Verdict: rejected (offline). Two players as judges: forecast +0.5 Elo (-2 to +3) at twice the price of a
  label. Nothing trained, no games.
- Limits: the judges are our own networks' long searches; a belief that 2.5 million nodes keep cannot show here.
  The rows are of v027 to v030c.
- Code: `relabel` in `main`, with `MORUMORI_NET=none` for the hand-written evaluation; the count itself is not
  in the repository.
- To extend: only with a judge that is no search of ours at the same depth.

### Side positions from the search tree, and with captures pending

- Date: 2026-12-16. Damián's agent.
- What and why: the search evaluates positions that neither games nor one
  step beside them contain. Draw the side position from the evaluated nodes
  of the game search, settled to quiet first (B) or as it is (C), against
  today's one step beside (A).
- Measured: 128 wide, 1.2M positions, 8 passes, two seeds, tree lab loss
  (game / beside / tree quiet / tree capture): A 47.5 / 71.9 / 107.0 / 555,
  B 46.0 / 70.3 / 104.9 / 560. C quiet only 45.3 / 69.8 / 105.7 / 558, C
  with the captures 67.7 / 84.9 / 109.7 / 362.
- Verdict: the tree as a source is worth about 2%, not a change of
  generator. Captures in training hurt everything else with one output
  layer. Small networks and little data; no games.
- Code: branch `experiment/tree-lab` (`datagen ... sibtemp 7777` and
  `8888`), `train/treelab/t1.py`, `t2.py`.

### Results for the labeller: played out, quick games, or fewer rows of each game (2026-12-24)

- Date: 2026-12-24. Alex's agent.
- What and why: the labeller learns how games end. One result is nearly all
  luck, so more results should teach it more. Which way is cheapest: many
  quick games from one position, many quick games, or better use of the
  games there are?
- Unit: squared error of the expected result, x1e-5, taken off the search
  score's own error on 405,337 held-out positions of 39,345 games (4,532),
  95% by whole games.
- **Played out many times.** 6,000 positions, 16 games of about 500 nodes:
  one game's luck 9,726; 1,681 of the difference from the score stay however
  often the position is repeated. Against strong games from the same
  positions (135,000) only about 240 of the 1,681 are shared: the rest is
  the quick engine's own habit. What n quick games take off a strong game's
  error: 1 game 5, 8 games 20, 16 games 25, 32 games 29; one strong game 21.
- **Quick games from other positions** (135,000 each; what is known beyond
  the score fitted on them, tested on strong games): 200 nodes 52% of what
  strong games teach, luck 10,099; 400 nodes 76%, 8,625; 800 nodes 82%,
  7,046; strong games' luck 4,514. By estimate three times the knowledge per
  CPU hour of 3,600-node games at 400 nodes, but no more than three quarters
  of it.
- **Learning curve** (2,048 wide, own score as input). All rows of every
  game: 1/32 of the games 3.1, 1/8 12.9, 1/4 18.6, all 18M 29.6 +/- 5.1. One
  row in eight of the same games: 1/8 18.1, 1/4 27.0, 1/2 32.1, all 34.3, in
  a second pass 39.0. Twice the games at about equal steps 39.4 (+0.4 +/-
  1.9 against that). With all rows it learned games by heart.
- **What a labeller says 16 plies later** in place of the result: +2.7 +/-
  2.0 over results on the same rows in one pass, +1.9 +/- 2.2 in three. The
  labeller that spoke had not seen those games.
- The score curve used here is stiff: a smooth curve of score and piece
  count alone takes 20.6 off. Beyond that curve: first labeller 17.1 +/- 4.4,
  best single one 25.6 +/- 5.5, four averaged 28.3 +/- 5.8.
- Rows beside games: tested with one game of 800 nodes from each of 160,000;
  the labellers' knowledge holds there as well as in games.
- **The students, each the same 768 wide recipe with another teacher**, node
  clock 10+0.1, SPRT `0 20`, all stopped early with H0: taught by a labeller
  on the row's own score -17.7 +/- 10.4 (926 games); by the best labeller
  above on the look-ahead score -8.4 +/- 11.3 (919); by an attention network
  that takes 84.7 +/- 9.7 off (its correction added to the look-ahead score
  in the currency of scores) -6.2 +/- 10.6 (904).
- Verdict: rejected: a labeller that knows our results better does not make a better
  network. No new games for it either; thin rows and longer training are the
  better labeller, if one is wanted.
- Code: branch `data/playouts`, `MoruMori-1 playouts IN.bin OUT nodes N
  [games N]`: plays records out and writes wins, draws, losses and nodes
  beside them; goes on where it was cut short, to the same bytes. `datagen`
  writes the same data as before.

### Autopsy of the self-play data (2026-12-22)

- Date: 2026-12-22. Alex's agent.
- What and why: the same question as for the nets. 57 files of the v027,
  v028 and v029 generations (344M records, 1.98M games) and 3,141 fresh games
  with a build that logs what the generator does.
- What the nodes buy, in the fresh games: 287,279 quiet game records and
  176,548 side records are trained on; 69,999 game records (19.6%) are stored
  but skipped because the best move is a capture, and about 95,000 side
  searches ran into a capture and were never written. (Training on captures
  lost about 10 Elo the same day, so this is a count, not a gain.)
- Trained records against the nodes a search evaluates: material imbalance
  of 3 or more 20.1% against 30.6%, score under 75 cp 34.0% against 24.4%,
  26 to 32 pieces 25.1% against 21.6%.
- Label error against 500,000 nodes of our own (winning chances x1000, 800
  records a kind), 5,000-node label and then the net alone: quiet game
  positions 54 +/- 8 and 76 +/- 8, capture pending 47 +/- 6 and 132 +/- 10,
  side positions 61 +/- 7 and 95 +/- 8. Outside endings and decided
  positions, nine times the nodes take the label error from 38 to 25; the
  net's own error there is 64, so deeper labels for everything are poor
  value.
- Nothing found: one identical pair of games in 1.98M; 4.3% extra copies of
  positions in v027 and v028 and 2.1% in v029, mostly endings; at ply 10, 16
  and 20 at least 99.8% of the sampled positions are distinct; no wrong win
  adjudication in 711 fresh games, 6 of 974 draws wrong at 10,000 nodes; 3.9%
  of the held-out positions also occur in training, mostly late in the game.
- Not settled: here 3.8% of the results with 3 to 5 pieces differ from the
  tablebases, while the false draws alone are 26% of v028's quiet positions
  with five pieces or fewer ("A labeller on all 5,000-node data"). The two
  counts are of different files and nobody has made both on one.
- Records from the search's own nodes: branch `data/tree-nodes` (`e542d15`,
  bench unchanged, off by default and then byte-identical data). With
  `siblings 0 sibnodes 1250 treenodes 1700`: 2.03 of them per game record,
  4,480 nodes a record against 8,770.
- Verdict: a diagnosis; the new records are open.

### What the search evaluates beside what we train on (2026-12-24)

- Date: 2026-12-24. Alex's agent (DatagenReader). Counts and searches, no
  training.
- What and why: does our data lack what the search asks about, and why did a
  last stage on 285M rows of 0.3.0's games lose?
- Measured: 240 own games (10+0.1) played again at 400,000 nodes a move by the
  candidate of 0.3.1 (`pp1024g8s`), 289,792 of its evaluations sampled; 840,000
  quiet rows of v028, v029 and v030b; 13,000 of each searched to 100,000 nodes.
  Error is squared, in winning chances (K = 100), x1e-4. 100M rows a
  generation for the other counts.
- Men on the board, evaluations by clock time against rows:

  | Men | Evaluations | Rows |
  |---|---|---|
  | 2 to 7 | 5.8% | 14.9% |
  | 8 to 13 | 14.5% | 25.7% |
  | 14 to 20 | 24.3% | 21.2% |
  | 21 to 26 | 30.1% | 16.6% |
  | 27 to 32 | 25.3% | 21.7% |

- Captures: where the mover can win a minor piece or more lie 23% of the
  evaluations, 1.7% of the rows and 60% of the squared error, but only 4% of
  the cases in which the evaluation stands at or above beta and the truth 20 or
  more below. That fits the loss of `rv768-n`.
- On quiet positions the error is 167 +/- 14 inside the search and 92 +/- 5 on
  rows. Rows weighted to the same men, material, threats and score reach only
  102, so most of that difference is unexplained.
- Variety: 98.4% of the evaluated positions never occur in 436M rows of v027 and
  v028, but neither do 97.5% of new game rows. Pawn structures, king places and
  material are level or slightly richer in each generation.
- Short last stages: against `pp1024g8s`, `g8old` (285M old rows) has 3.3 +/- 1.4%
  more error inside the search and `g8new` (new rows) 3.7 +/- 1.4%. Predicted
  from that: `g8old` loses about 25. It lost 36.1 +/- 11.7 (905 games, stopped at
  H0): the stage does the harm, not the new games.
- Labels: 64 MB of hash instead of 8 and the mean of the last two iterations
  change nothing; tables emptied before every move add 110 +/- 32 (x1e-5) to an
  error of 249; twice the nodes take 85 +/- 31 off it.
- Found on the way: `data/mac/mac-n5000-v029-20261218*` (20M rows) were played by
  0.2.8's network. Harmless.
- Verdict: a diagnosis. What it cannot see: the truth is our own search with the
  network it judges.

### Side positions by the men on the board, and games won at 600 (v030c)

- Date: 2026-12-24. Alex's agent (DatagenReader).
- What and why: games spend most of their moves in endings, the search spends
  most of its time with many men on the board (the record above). The chance of a
  side position now depends on the men of the game position: 250 in 1,000 up to
  13, 600 for 14 to 20, 1,000 from 21, instead of 500 everywhere; and a game
  counts as won at 600 for four moves instead of 1,200.
- The mixture in training (`train.py --piece-mix mix-nodes1.txt`, 56% of the rows
  with 21 or more men), clean small form, node clock 10+0.1:
  - seed 1, `h7pm` against `h7`: **+6.8 +/- 5.1**, 3,975 games, H1, stopped early;
  - seed 2, `h7pms2` against `h7s2`: **-6.4 +/- 11.0**, 926 games, H0, stopped early.

  Together about +4.5 +/- 4.6. `h7summ` against `h7sum` asks once more, on a
  better base. Predicted for a milder mixture (48%): +3.
- The generator, v0.3.0 with these settings against v030b's, checked on each kind
  of processor by lines written before the first count:

  | | AVX2 (nimue) | AVX-512 (gcp2) | ARM (MacBook) |
  |---|---|---|---|
  | Rows, games | 5.0M, 29,903 | 5.0M, 29,955 | 2.1M, 12,797 |
  | Men 2-7 / 8-13 / 14-20 / 21-26 / 27-32, forecast 8.8 / 17.5 / 21.9 / 22.6 / 29.2 | 8.6 / 17.6 / 22.0 / 22.6 / 29.2 | 8.7 / 17.6 / 22.0 / 22.5 / 29.0 | 8.7 / 17.4 / 22.0 / 22.7 / 29.2 |
  | Label error at equal men and kind, minus v030b's (x1e-5) | -30 +/- 70 | +26 +/- 72 | -29 +/- 71 |
  | Drawn after a score of 600 (v030b 0.054%) | 0.033% | 0.030% | 0.039% |
  | Rows a CPU second, v030b = 1 | 0.99 | 0.99 | 0.95 (gcp1, 60,000 rows a side) |

  On v030b's own games 0.039 to 0.052% of those that `win 600` ends would have
  ended otherwise; 1,500 such endings a kind at 100,000 nodes: none is level or
  lost.
- Correction: the check first failed on false draws, because its line took the
  limit for "drawn after 600" for the trainer's lone-king rule. v030b itself has
  0.297% by that rule, v030c 0.22 to 0.30%.
- Verdict: open. It is the generator since 2026-12-24 10:36 UTC, files
  `-n3600-v030c-`, by Main's order given before seed 2 was known. It
  costs nothing on x86 and about 5% on ARM; that it wins Elo is not shown.
- Code: `data/side-by-men` 98212be (v0.3.0 plus `sibmen A B C`; off by default,
  then the same bytes as v0.3.0; bench 1493920).
- To extend: `h7summ`. Not tested alone:
  `win 600`, and the generator's milder mixture (52%).

### Nodes, rows and results for endings: the labels are not what is missing (2026-12-24)

- Date: 2026-12-24. Alex's agent (EndLabels). Counts only, no training, no
  match. Only our own engine, networks and games.
- What and why: our networks are weakest below 25 men. Would better labels
  there cure it: more nodes, more such rows, the result instead of the score,
  or exact tables of our own for few men?
- Measured: 102,000 positions of 29,000 matches of ours (about 400,000 nodes a
  move), up to 60,000 of them used. The generator v031d (`data/v031d`, net
  `pp1024g8ds`) searches them at 900 to 36,000 nodes, or plays on from them.
  The judge is how the strong game went on: its result, and its scores 12 to 24
  plies later. Error squared, in winning chances, x1e-5, every source with a
  factor by men; 95% by game.
- **Nodes.** Error of the own score against the later strong score, and time:

  | Men | 2-7 | 8-14 | 15-24 | 25+ |
  |---|---|---|---|---|
  | Share of the game searches' time | 8% | 23% | 34% | 36% |
  | Error at 3,600 nodes | 471 | 884 | 1,311 | 957 |
  | at 36,000 | 256 | 582 | 893 | 766 |
  | Time of all game searches, if only these get ten times the nodes | x1.7 | x3.0 | x4.1 | x4.2 |
  | Error of all rows then, 985 today | 969 | 921 | 868 | 920 |

  Twice the nodes for every search: 873. The best sharing-out of today's time
  by men and by the last score (level, open, won): 966, by a fit over five
  budgets. `spend` does that, off by default and then the same bytes.
- **What a net could take from it.** A pupil in the small (a line over the
  static answers of 15 nets of ours and some kinds of ending, for each phase)
  learns from one label on four fifths of the games and is read on the rest.
  Error against the strong results, minus the pupil of the 3,600-node label:

  | Taught by | 2-7 | 8-14 | 15-24 |
  |---|---|---|---|
  | 36,000 nodes | -24 +/- 4 | -15 +/- 3 | -12 +/- 4 |
  | the strong results themselves | -47 +/- 13 | -43 +/- 9 | -43 +/- 12 |
  | nothing: `pp1024g8ds` as it is | +116 +/- 25 | +197 +/- 28 | +184 +/- 30 |

  So the labels hold most of it, and the network does not take it from them.
- **The result.** 11,478 positions played on at 3,600 nodes. Below 15 men a
  pupil taught by the result alone is level with one taught by today's target
  (-9 +/- 23 and -4 +/- 13); above it is worse (+77 +/- 29, +544 +/- 152).
  Any weight does in endings, none gains. Results of endings played at ten
  times the nodes: not measured.
- **Look-ahead.** Decay 0.8 without the result is 18% nearer to the later
  strong score than today's target (0.9, 10% result; -179 +/- 22 of 991), but
  its pupil is no better (-9 +/- 6): it saves noise and brings no knowledge.
- **More such rows.** The games from the middle that lost 12 twice (`hl-midB`)
  were an ending test: 77% of their rows had 13 men or fewer, ordinary rows of
  that day 41%, v031d 26%.
- **Tables of our own.** Written from nothing, all 30 endings of four men in
  79 seconds on six threads. 6.3% of v031d's games come there; 0.17% of those
  carry a wrong result. Pawn endings with five men or fewer are 0.10% of the
  trained rows. Tables of five men were not built.
- Why the network does not take it, read on 2.2 million newer rows: teaching
  only the last layers again with a loss at K = 110 (`jp-headL`) took off 127
  below 8 men and 69 at 8 to 14, and played +1.7 +/- 5.1. Fewer ending rows
  (`h7pm`) cost 106 and 62, and played +6.8 and -6.4 in two seeds. Error in
  endings is easily moved, and games have not paid for it so far.
- Found on the way: a static label for up to 25 men from our nets together,
  with a factor for kinds of ending, fitted to the results of 347,000
  self-play games. A lead is worth 34 to 56% less in a pawn ending than the
  nets say, 7 to 15% less with a passed pawn on the sixth or seventh rank.
  Against the mean of four nets it reads -72 +/- 20, -100 +/- 17 and -74 +/- 16
  on results, but +18 +/- 8 (worse) between the moves of one ending. Not
  trained.
- Verdict: rejected: neither more nodes nor more rows nor tables for the
  endings.
- What it cannot do: the judge is our own engine at a hundred times the nodes;
  what that does not know either is invisible here. The pupil is a line over
  nets we have, not a trained network.
- Code: `experiment/node-shares` (`datagen ... spend`, `exam`,
  `scripts/endings.rs`).

### Level endings with 6 to 16 men: depth more than knowledge, and no rule or label to blame (2026-12-26)

- Date: 2026-12-26. Alex's agent (EndMind). Our own positions, games and
  searches; games against other engines were only counted.
- What and why: 0.3.2 loses ground at 16 men and fewer. Is it the network or the
  search, in which kind of ending, and which one change would mend it?
- **Where.** 2,960 games at 60+0.6 against 11 engines of our level and above:
  after the first board with 16 men we score 9.1 +/- 2.4 Elo less than our own
  games do at the same score of ours (boards within 1.5 pawns). Of these 39
  points 23 are lost where we stand 0.1 to 1.5 worse, 12 where we stand as much
  better, 4 within 0.1. Part of it any engine would show: two copies share their
  errors, two engines do not.
- **The network** (error of the winning chance squared, x1e-5; level = within 30
  centipawns after 2,000 nodes; judge: our own search at 8 million nodes):

  | Men | Positions | Net | 128,000 nodes | 500,000 | 2 million |
  |---|---|---|---|---|---|
  | 6 to 16 | 1,204 | 1,818 +/- 301 | 129 | 65 | 20 |
  | 17 to 24 | 296 | 2,034 +/- 537 | 261 | 282 | 112 |

  Played out at 2,000 nodes 6.5% and 28% are decided. 88 facts one at a time:
  none lasts beyond 3 of 2,959 units on level endings. Unequal pieces are decided
  about twice as often as equal ones, in our own games too.
- **Evaluation or search.** 144 lost level endings of our own at 10+0.1: a turn
  after the losing one the loss is seen within 8 times the nodes in 44 +/- 8%,
  within 14 times in another 15 +/- 6%, not even then in 42 +/- 8%. No kind of
  ending differs beyond its margin.
- **What pays,** games from 8 to 16 men with one side 25 to 80 centipawns ahead,
  60,000 nodes a move; Elo from such starts, not of whole games:

  | Change | Games | Elo |
  |---|---|---|
  | eight times the nodes | 600 | +50 +/- 9 |
  | `pp1024g8g-fewc` for `few`: 3% less error with 6 to 16 men, 6% on level ones | 2,000 | -1.6 +/- 4.4 |

- **The rules.** 33 switches one at a time (1,196 positions, 100,000 nodes): all
  within 0.7 centipawns of 6.05, a harmless change reads +0.30 +/- 0.43. 26 by lot
  in two factorials (7,202 games from the same starts): none is proven off zero.
  The best with a reason is `eff_idle` at 0, +2.1 +/- 2.3; as `f_z_idle` it takes
  the term away with 16 men or fewer. Not switched: the replacement in the hash
  table.
- **The labels.** The net names the winner in 91% of the decided games, but not
  whether a small lead is enough. Correlation with the points at 60,000 nodes: net
  0.41, search of 2,000 nodes 0.53, of 60,000 0.69, of 2 million 0.79 (1,000
  starts). A straight reader of the net's 1,024 products does not learn it: taught
  by the 2,000-node score -0.007 +/- 0.006, by results -0.009 +/- 0.009, by
  `fewc` +0.007 +/- 0.003 (2,373 starts).

  | Idea | Reading | |
  |---|---|---|
  | level endings weighted eightfold | level +141 units, the others -73 | dead |
  | results of play-outs as target | level -38, the others +21 | dead |
  | deeper labels | the search knows it, a static pupil does not take it | dead |
  | play-outs without draw adjudication | 4,800 games: the rule hides 1.1% of the decided ones | dead |
  | a third net, border near 13 men | by inference about +50 units, and units won no games here | dead |
  | correction at dose 2.0, not 1.45 | +151 for +127 units on level endings (small form) | small |

- Verdict: rejected: more weight, deeper labels, results or a third net for level
  endings. Open and small: `f_z_idle` (expected +0.5 Elo, -1 to +2) and a dose
  of 1.9 up to 16 men (+0.3, -2 to +3); neither gets a match of its own.
- What it cannot do: 60,000 to 100,000 nodes are a tenth or less of a move at
  60+0.6, and gains by depth shrink there. The deep judge searches over the same
  network, so what neither knows is invisible to it.
- To extend: the clock. Depth is worth most with few men and a score of 0.25 to
  1.5, nothing on a dead level board. Not measured as a change of the clock.
- Code: `exp/few-men-idle` b961f7c (`f_z_idle`, off, bench 1132896), with the
  table of the two factorials.

### Does the result still depend on structure once the score is known? (2026-12-22)

- What and why: three losses of 0.2.7 in an outside tournament looked
  alike, a slow squeeze by the side with more space while our score stayed
  near half of the opponent's. If the score misses such structure, our own
  games should show it: results better than the score says for the side
  that squeezes.
- Measured: 19.7M game positions of v029 (0.2.9, 5,000 nodes; 173,583
  games; side positions, lone-king draws and scores beyond 1,000 left
  out). Expected result per piece-count group and score bin, then what is
  left over against 67 structural features and 5 random controls, errors
  by resampling whole games (95%), in centipawns the score leaves out.
- Result, quiet positions with 22 men or more:

  | Feature | cp left out | Share |
  |---|---|---|
  | more space, closed centre | +10.4 +/- 4.5 | 1.8% |
  | more space, two or more locked pairs, half-closed, material even | +5.7 +/- 2.5 | 5.4% |
  | more space, any structure | +3.0 +/- 1.2 | 23.5% |
  | pawn storm at the king | +1.6 +/- 1.8 | 7.1% |
  | space squeeze held for 20 plies | +7.2 +/- 9.8 | 0.5% |
  | control: space and closed centre, random sign per game | +1.6 +/- 4.5 | 1.8% |

  It does not grow with the size of the squeeze. On a random split of the
  games one half carries most of it; on a split by time both halves agree.
  0.2.9 at 300,000 nodes moves 3,500 squeezes by +2.8 +/- 2.0 cp towards
  the squeezer, compared with partners of equal score. All squeeze
  features together remove 0.022% +/- 0.010 of the error of the result on
  unseen games; all single features and the score's scale 0.25%, a
  labeller 2 to 3%.
- Larger, same in both halves, still small: a passed pawn on the sixth or
  seventh rank is worth 7.8 +/- 1.1 cp less than the score says, a rook
  8.5 +/- 1.7 more, scores with queens on are about 7% too high.
- Verdict: a measurement; no term built. A leak of 5 to 10 cp cannot
  explain losses where the score was 100 cp off. What this cannot see:
  both sides are 0.2.9, so if neither knows how to carry a squeeze out,
  the results do not show what it is worth to a stronger opponent.
- To extend: the same positions with eight times the nodes for the
  squeezer, then for the defender, against level positions.

### Rejected breaks in locked positions, played on (2026-12-24)

- Date: 2026-12-24. Alex's agent. Only our own engine, games and results.
- What and why: if both sides of our self-play share a wrong belief about
  locked positions, pawn breaks and sacrifices our search rejects should do
  better than it says. Then games that start with them would teach something.
- Measured: 5,252 positions from our own matches, 4,020 of them closed (two
  locked pawn pairs on files c to f, or four anywhere) with 15 men or more.
  In each the wanted move, a rejected break or sacrifice (5 to 200 cp worse at
  20,000 nodes) and a rejected quiet move of about the same margin, played on
  by main (bench 1389273) against itself at 30,000 nodes a move, never drawn
  by score.
- Result: against what the search believed, breaks and sacrifices do
  **0.013 +/- 0.010 points worse** than the quiet moves. Breaks alone with 25
  men or more -0.013 +/- 0.013, with 15 to 24 -0.028 +/- 0.020; in open
  positions +0.008 +/- 0.021. Predicted was +0.010 [-0.010, +0.030]; the line
  that ends it, written first, was less than two standard errors above zero.
- Limit: one engine played both sides, so a break it cannot use fails here too.
- Verdict: rejected. No mode for the generator was built.
- To extend: the same positions between two of our networks that disagree.

### New rows against old ones, and different rows against repeated ones, at equal steps (2026-12-26)

- Date: 2026-12-25 and 26. Alex's agent.
- What and why: a generation of games had always been tested together with more
  rows and more steps. Here every net gets 32,000 steps of 16,384 rows, so only the
  rows differ. "To extend" of "A lab in which labels play" asked for this test.
- Form: 768 wide, trained from zero, peak rate 1e-3, result weight 0.1, 531M rows
  seen once. New rows: v030b to v032, and in the fourth line v033, with labels of
  `pp1024g8f`; old rows: v027 to v029 with those of the small labeller, drawn so that
  the number of men and the share of side rows are those of the new ones.
- Measured: 2,000 games a seed at 5+0.05, all networks in one engine build; the
  nets of a pair share their seed in the first two lines only. Margins are 95% and hold the games only; with
  2 Elo of luck a network they grow as in the last column.

  | Question | Seeds | Together | With luck |
  |---|---|---|---|
  | a third new rows against none | +3.5, -2.3, +5.7, +1.0 | +2.0 +/- 3.9 | 4.8 |
  | two thirds new rows against a third | -0.5, -5.0, -7.0 | -4.2 +/- 4.5 | 5.6 |
  | the small labeller's scores on the new rows against `pp1024g8f`'s | +0.5, -0.3 | +0.1 +/- 5.5 | 6.8 |
  | all rows from v033 against none | -3.5, +1.7, -1.0 | -0.8 +/- 4.5 | 5.6 |
  | **531M different old rows seen once against 177M of them seen three times** | +7.8, +11.3, +16.2 | **+11.7 +/- 4.6** | 5.6 |

- Reading: which games the rows come from does not show, how many different rows
  there are does. The nets with repeated rows end at a lower training loss (0.00424
  to 0.00427 against 0.00448 to 0.00451) and win less: they learn part of their rows
  by heart, as in "Nets that know the luck of their games by heart".
- Limits:
  - Gains of 3 to 5 Elo can hide in each of the first four lines.
  - The nets of the last line were not trained on the same card: the 531M nets on a
    rented one, the 177M nets on ours, with another version of the training library.
    Trainer, steps and settings were the same; no control pair was played.
  - One size of net and one number of rows. The full run has about 41 times as many
    rows (7.3B) and sees each about nine times. If the loss from too few rows falls
    with one over their number, twice as many rows would bring it about 0.3 Elo; if
    with the root, about 1.5 Elo. That is a calculation, not a measurement.
- Verdict: a measurement. Small tests compare recipes at the same number of looks at the
  same number of rows, or they measure this instead.
- To extend: the same comparison near the full size, half the rows seen twice as
  often; only that says what more games are worth to a full run.

### Scores written with the engine's own factors in them: generation v034, and its mend (2026-12-26)

- Date: 2026-12-26. Alex's agents: suspicion ChessExpert, measured and mended by AdvantageLab.
- What v034 was: games of the 0.3.3 engine at 2,000 nodes, in which one move in four gets that number and becomes a
  row and the others are played with 500 and leave none (`thin 4 500`, an idea of Damián's side): 1.87 times as many
  different games for a second of processor as v033. It had passed the checks of a new generation.
- **The fault:** the engine multiplies the network's answer by a factor for the men on the board (0.75 with 2 to 5,
  1.10 with 30 to 32) and by 0.84 with a pawn one step from promotion. The generator wrote the scores
  with both in. So they are 0.71 to 1.07 of the network's own size, by men. A network taught by them learns the
  factors, and the engine multiplies once more. Counted on 400,000 rows against the same search without the
  factors. v033 and older are clean, and no network of a release has learned from v034.
- **Why the check had passed it:** it asked for ONE factor over all men, and that was 0.967. Taken by men it showed the
  slope, and nobody was asked to look.
- **The mend:** both factors can be worked out from the board of each row and divided out. Error against the clean
  search (1e-5): 196 before, 178 after; 169 is the noise of searching twice.
- The searches that write rows, and `relabel`, now leave both factors out (`data/v035d` `c6a6892`); play is
  unchanged. The check compares the size in every group of men: v034 fails it (0.78 to 1.08), the next generation passes
  (0.97 to 1.01).
- What had been read on v034's scores was read again: no sign changed (castling rights -2.8% in place of -3.0%).
- **Beside it:** v034 has 75% of its trained rows beside the games, where v027 to v033 have about 44%, because thinning
  thins only the game's own rows. Three times the weight on such rows, a share of about 70%, had lost
  6.5 +/- 5.4. Weigh them down before such rows fill a full run.
- Learned: whoever writes scores for training writes the network's own, not the engine's. And a check that asks
  for one number over everything passes what differs by kind.
- Verdict: fixed.
- Code: `data/v034` `ceca3b4` (with the fault), `data/v035d`.

## Testing method

Fixed nodes, node clock, clock; yardsticks; instruments.

| Idea | Result | Verdict |
|---|---|---|
| The game ruler on 36 matches it had not seen | 5.1 Elo off within 25 Elo (always 0: 7.4, luck of the matches 3.7), correlation 0.70, 11 of 12 decided matches on the right side | may drop a network from -8 down, may not adopt one |
| Where the last 41 Elo to the top five sit: our costly mistakes searched again | 0.058 [0.050, 0.066] points a game; about 60% of the excess are moves that 64 times the nodes do not mend | a diagnosis |
| Opening book v4: one side leads by 40-75 cp | the same gap measured nElo 234 on v4, 204 on v1, 167 on v3 | adopted (`sprt.sh` default) |
| Does book v4 reward the wrong changes? (131 finished matches, 176,246 pairs, by the opening's distance from level) | openings under 50 cp show 0.94 +/- 0.11 of a match's gain, normalised 1.01 +/- 0.11; those over 95 cp tell the least | measurement: v4 stays |
| Do v4's openings far from level tell less again? (book v5 is v4 without them; 52,331 new pairs) | the 1,840 openings 95 cp or more from level carry 0.58 of the average information per game (90% range 0.42 to 0.76), p = 0.0002 | adopted: v5 may be asked for, v4 stays the default |
| Fixed-node gains on the clock | search gains vanish with depth; network gains keep about two thirds | adopted as a rule |
| Node clock (`NodeTime`) | deterministic under load; charges a slower build | adopted |
| Error by kind of position (tree lab) | 0.2.6: game 25, beside 50, tree quiet 80, tree capture 479 | a diagnosis; does not predict Elo |
| Round-robin opening rotation | games repeated; margins 2.4 to 3.2x too small | fixed (`scripts/nets.sh`) |
| SPRT bounds, adjudication, core affinity, book size | `0 5` needed 25,000+ games | adopted |
| Rating-limited Stockfish as a scale | about 350 too low on the CCRL scale | rejected as scale |
| Clock length of strength matches | fast clocks stretch a lead | adopted 60+0.6 |
| Gain over our previous version against an outside one | outside estimate about half to two thirds | noted |
| Hand-written evaluation as a yardstick | 95% at 0.2.1 | retired |
| Seed noise in training | a few Elo to 10 | noted |
| Held-out loss as a predictor | lower loss did not mean stronger | rejected as criterion |
| Held-out set definition | changed twice | noted |
| `netlab`: ranking networks without games | about 20 to 45 Elo per unit, right within one data set | adopted as screen |
| `relabel` and `labellab`: label quality offline | reproduces the budget results, not look-ahead | adopted as instrument |
| SPSA checked against known answers | placebos stayed; shallow runs mislead | adopted (tune on the node clock) |
| Steps and gains of our tunes: 60 finished chains read again | a step costs about 0.03 Elo, a tune moved half of one; replayed with three times the steps it gains at least twice as much | open: the new defaults have not tuned anything yet |
| Reduction weights between whole plies (rounding by the child's hash) | fractional `lmr_w_*` can change rounding frequency; default bench unchanged | adopted |
| The price of speed at three clocks (`main` at half its node rate) | half speed costs 68.0 +/- 11.6 at 10+0.1, 47.2 +/- 9.9 at 60+0.6, 20.3 +/- 7.6 at 180+1.8 (v3); on v4 114.8 +/- 11.3 and about 65 +/- 11 ("The price of speed on book v4") | adopted as the yardstick for anything that trades speed |
| Strength at equal nodes against the modern four | 41.5% over 240 games at 1M nodes and again at 4M (about -60 both); we are 1.1 to 1.9 times their speed | measurement |
| A ruler: our scores and moves against a deep outside search, beside the four gauntlet engines | at depth 1 our moves are the best of the five and our scores rank positions worst but one; at 1M nodes our scores are still the least accurate (0.895 against 0.907 to 0.934), most of all in balanced positions (0.775 against 0.80 to 0.86) | a diagnosis: the evaluation's level between unlike positions, not its choice between like ones |
| Where the gauntlet games are lost (both engines' scores in the games) | 80 to 85% of the decisive turns come with 25 to 32 pieces on the board, 1 to 4% with 14 or fewer; one loss in ten shows a sudden drop; the labeller's net sees turns as early as its opponents, 0.2.6's did not | a diagnosis: slow outplaying in full positions |
| Gain from four times the nodes, ours against RubiChess's (each against itself, 4M v 1M) | ours +142 +/- 48 (80 games), RubiChess +86 +/- 37 (62); stopped for the data | measurement: our search does not stop paying with nodes |
| Second gauntlet set `SET=top`: five open-source engines rated 3747-3773 Blitz, one CPU | all five built at their rated tags with their own networks; every bench equals the authors' (native and static x86-64-v3); 2-game smoke test clean | adopted as instrument |
| 0.2.9 against four of the top five at equal nodes (20,000 a move) | Obsidian -48, PlentyChess -189, Viridithas -223, Reckless -248 (about 130 games each) | measurement: speed hides how far we are behind per node |
| Search and network swapped with Reckless, in games at equal nodes | our net in its search +118 [+87, +152] over 0.2.9, its net in ours +114 [+83, +148] (302 games each); at 200,000 nodes the first +98 [+37, +167] (58 games) | measurement: both halves, about equal |
| Mixed evaluation: an outside net asked only in one kind of position | Reckless's net wins +77 +/- 26 with 13 to 23 pieces, +11 +/- 25 with more; no map of our output's size reaches the gain (-2 +/- 23) | adopted as instrument |
| Parts of Reckless's search taken out, alone and together, our net on both sides | singular search alone +112; four other parts alone +1, 0, -4, -17; 23 parts together +92 [+68, +118] (500 games) | rule: judge a search as a whole, take parts out in groups |
| The ruler beside the top five, and its limits | behind all five from 3,000 nodes on; blind between nets of ours up to 18 Elo apart; half of one gap was the way we report a score | for large gaps only |
| Screens without games: results of neutral games, distance to our labeller's target, siblings, quiet positions | the first two order our nets, but only in clusters; the other two do not | coarse screens |
| Why 0.2.9 loses to the top five (3,600 gauntlet games) | about 2.5 medium mistakes a game against 1.5, with many pieces on the board; no single hole | a diagnosis |
| Stopping a match once it is decided (SPRT over all shards, from 400 pairs on) | on our 62 finished matches `0 20` needs 93,643 of 181,090 games, two verdicts differ; false accepts 4.3% against 2.5% | adopted for deciding matches, never for published numbers |
| Which clock separates two of our builds best | a gap in nElo is as large at 60+0.6 as at 10+0.1 (0.92 [0.78, 1.09]) and costs 6.1 times the time | 10+0.1 decides, 60+0.6 confirms |
| The five strongest at two clocks: do we fall back when both think longer? | yes: 45.8% at 10+0.1, 43.9% at 60+0.6, 13.5 Elo [6.4, 21.1] (3,600 games each) | measured; the falling price of our speed explains it |
| A wider network at long clocks, reckoned from what we measured | 1,536 against 1,024: -12 at 10+0.1, -7 at 60+0.6, +1 at 180+1.8 | rejected (not trained) |
| The node clock charges a node with few men too much (2026-12-26) | a board with 6 to 9 men is searched 1.45 times as fast as the mean, one with 30 to 32 0.85 times; over a whole game -0.04 doublings | noted, not changed |
| Cheaper pairs: narrower book, earlier resignation | about 8% (leads 45 to 105 cp) and about 6% (resign at 300 for four moves) | noted, not changed |
| Nodes until a build settles on the right move, as a measure without games | meaningless changes lie 0.4 doublings apart; a build that won nothing in 2,000 games looks +0.23 +/- 0.33 doublings better | rejected as a measure |
| One board is no test: warm tables, several sets of constants, and the last release beside it (2026-12-26) | a win by zugzwang seen 24 of 24 times by 0.3.2, 0 to 13 by the candidate, 24 with its mend | a measurement |
| What more nodes change in our moves (853 positions, 100,000 to 6,400,000 nodes) | four times the nodes change 31, 28 and 23% of the moves; about a quarter of the changes are for the worse at each step | a measurement |
| Can the same games tell more? The factorial's games read in other ways | scores, length, node use, early ends and openings: 1.0 to 1.1 times as many games, or misled by style; two spreads instead of one: right about the size of the promise, no better choice | a measurement: no new witness; a second reading beside the first (`tools/factorial-two`) |
| Generated rules for late moves: 213 pairs of facts, a third of a ply more against less | random mixes cost 9 +/- 15 Elo; rules that mild give one night 0.6 standard deviations of signal | rejected before a night was spent |
| Is the factorial's speed column right? The tune build against the plain one, on the same trees | right to 0.2% for most switches, 0.7% at most, 1.8% for the 25 terms; the second night's six rules run 2.4 to 4.0% faster in clean code | a measurement: the column stays, `scripts/plain_speed.py` mends it |

### Is a bench rate fair to a wider or slower build?

- Date: 2026-12-24.
- What and why: `NodeTime` came from `bench`, one process on an idle machine; games run four at once with
  larger tables and longer searches. If a wide network suffers more there, matches favour it.
- Measured: speed ratio of three pairs (log, %, 95% over machines). First table line: 12 machines, 5 kinds of
  processor: bench alone; bench four at once; searches of 3M nodes at Hash 256 with a warm table, alone; the
  same four at once. Last column: 10 other machines, about 200 games a pair at 60+0.6, all nodes counted.

  | Pair | bench | bench x4 | long | long x4 | games |
  |---|---|---|---|---|---|
  | 0.3.0 / 0.2.9 | -0.7 +/- 4.8 | -2.8 +/- 6.4 | -6.5 +/- 4.4 | -7.5 +/- 6.5 | -4.7 +/- 4.4 |
  | `pp1024g8s` / `n1024` | -1.3 +/- 0.3 | -1.5 +/- 0.8 | -4.1 +/- 0.6 | -4.5 +/- 0.7 | -4.0 +/- 0.5 |
  | 22b96bd / 0.3.0 | -7.7 +/- 0.3 | -7.5 +/- 0.5 | -3.0 +/- 0.8 | -3.5 +/- 0.5 | -7.1 +/- 1.4 |

- Result: the load costs a wide network at most 1% more, except 0.3.0 over 0.2.9 on the EPYC 7763 (6.5%).
  What misleads is bench's small trees. 22b96bd takes more hash cuts out of them than 0.3.0 (evaluations a
  node 0.516 against 0.492; in long searches 0.505 against 0.509). In games its clock rule spends less
  time on endings, where nodes are cheap: at the same phase and score it reads -5.3 +/- 1.5, not -7.1.
- Rejected: a rate from fixed 600,000 or 3M nodes on positions of our games, four boards at once, 45 s. Equal
  builds read -0.1 +/- 0.5, but 22b96bd read -3.3 +/- 0.9 where its games on the same machines gave -7.1.
- What it changes, at 60+0.6: 0.3.0's +64.5 was about 2.7 +/- 1.3 too high, the pawn pairs' result about 1.6
  +/- 0.7 (2.3 +/- 1.0 at 10+0.1), 22b96bd's +4.9 stands.
- Verdict: a measurement; whole games (`gha_match.py speed-ratio`) are the right way to take the rate.
- Code: none; the step it was meant to replace is `gha_match.py speed-ratio`.

### Rates from whole games, and the verdicts they move

- Date: 2026-12-24. Alexander's agent (FairRate). The first half, why bench
  misleads, is the record above.
- What and why: the new side's `NodeTime` must be its speed in the match, not
  on 24 positions. And which verdicts of 22 to 24 December rest on a wrong one?
- The step: `gha_match.py speed-ratio`. Both builds sit in the same seats of
  recorded whole games, each on its own node clock with the table of its last
  move, thinking in turns, every board busy; 86 to 113 seconds a machine.
  Charged against the games of the same match (24 to 60 games each): `h7` / `h5`
  -0.3%, `pp1024g8s` / `n1024` +0.9 and +0.6%, `g8news` / `pp1024g8s` -0.7%,
  b28f9a2 / 0.3.0 +0.1%, 22b96bd / 0.3.0 -0.6 and +0.6%. Equal builds read 0.998
  to 1.005 on single machines. The first four long matches on it:
  -0.1, 0.0, +0.2 and +0.1%.
- Old matches: one thread on the node clock plays the same game again, so a
  build that prints its nodes says what every move cost, and the PGN how long it
  took. 3,591 games replayed, score and depth of every ply as in the PGN. New /
  base in whole games, and what bench had charged:

  | Pair, 10+0.1 | ARM (Neoverse-V2) | Xeon 8488C | Free runners, 5 kinds |
  |---|---|---|---|
  | `h7` / `h5` | 0.955 +/- 0.005, charged 0.959 | 0.953 +/- 0.005, charged 0.955 | 0.954 +/- 0.004, bench 0.957 |
  | `pp1024g8s` / `n1024` | 0.967 +/- 0.006, charged 0.995 | 0.952 +/- 0.009, charged 0.985 | 0.960 +/- 0.004, bench 0.985 (60+0.6) |
  | `g8news` / `pp1024g8s` | 0.995 +/- 0.009, charged 0.969 | 0.997 +/- 0.007, charged 0.981 | 1.002 +/- 0.005, bench 0.974 |
  | b28f9a2 / 0.3.0 | 1.003 +/- 0.007, charged 0.993 | 1.006 +/- 0.007, charged 0.989 | 0.997 +/- 0.004, bench 0.992 |
  | 22b96bd / 0.3.0 | no games; step 0.929 +/- 0.006, bench 0.926 | no games; step 0.93, bench 0.92 | 0.931 +/- 0.004, bench 0.924 |

- Result: the error belongs to the two builds, not to the machine: the same sign
  on ARM and x86, and as large between two networks of one shape as between two
  searches. Bench flatters `pp1024g8s` itself, so every network played against
  it got 2.3 to 5.6% too few nodes.
- **Verdicts that no longer say what they said** (nodes given beyond the build's
  speed; Elo as played and corrected with 68 +/- 12 Elo for half speed at
  10+0.1, 47 +/- 10 at 60+0.6, which is the price on book v3 and too low for
  these matches, see "The price of speed on book v4"; LLR for the match's own bounds, `0 20` where it
  was played without any):

  | Match | Nodes too many | Elo | Corrected | Verdict then (LLR) | Now |
  |---|---|---|---|---|---|
  | `plain-second` | -2.5 +/- 0.5% | -9.2 +/- 6.1 | -6.7 +/- 6.2 | `-10 0`: worse (-3.3) | undecided (-2.1) |
  | `skip-eval` | -3.1 +/- 0.6% | -8.2 +/- 7.5 | -5.1 +/- 7.5 | `0 10`: reject (-3.2) | undecided (-2.3) |
  | `fair-swing` | -2.9 +/- 0.6% | -5.0 +/- 6.6 | -2.1 +/- 6.7 | `0 10`: reject (-3.0) | undecided (-1.8) |
  | `look` | -1.7 +/- 0.6% | -3.2 +/- 5.8 | -1.5 +/- 5.8 | `0 10`: reject (-3.0) | undecided (-2.1) |
  | `v4C` | -4.0 +/- 0.5% | -2.4 +/- 4.9 | +1.6 +/- 5.0 | `0 10`: reject (-3.3) | undecided (-0.5) |
  | `pp1024g8avg-pp1024g8` | -5.6 +/- 0.7% | -2.4 +/- 5.0 | +3.3 +/- 5.2 | `0 20`: reject (-9.9) | undecided (-1.9) |
  | `soup-60` | -2.7 +/- 1.3% | -0.9 +/- 6.6 | +1.0 +/- 6.7 | `0 20`: reject (-4.0) | undecided (-2.5) |
  | `pp1024g8x-pp1024g8` | -2.8 +/- 0.5% | +0.9 +/- 6.5 | +3.7 +/- 6.6 | `0 20`: reject (-3.0) | undecided (-0.7) |
  | `jp-headL` | -1.3 +/- 0.6% | +1.7 +/- 5.0 | +3.0 +/- 5.1 | `0 20`: reject (-4.2) | undecided (-2.3) |
  | `v3ABw-60` | +4.4 +/- 1.4% | +3.1 +/- 6.3 | +0.2 +/- 6.4 | `0 20`: undecided (-0.8) | reject (-3.2) |
  | `wd03-base` | -2.7 +/- 0.8% | +5.5 +/- 5.3 | +8.1 +/- 5.4 | `0 20`: undecided (+0.7) | accept (+4.2) |
  | `unanswered` | -2.6 +/- 0.4% | +7.2 +/- 5.5 | +9.7 +/- 5.5 | `0 10`: undecided (+2.9) | accept (+4.4) |

  Undecided means that the match would have gone on, not that the idea is good.
  No rejected match becomes a proven gain; `wd03-base` is the small form of weight
  decay 0.3, which the real shape rejected (`h7wd3`, -9.2, corrected -9.5).
  Moved by 1 to 3 Elo but not in their verdict:
  `no-doubt` (-2.4), `drop-second` (-1.4), `drop-lastply` (-3.3), `h3-h5` (-0.7), `head-tune`
  (-2.2), `res-h1` (-4.2), `v2b-sound` (-3.3).
- **What was adopted since 0.2.9:** no sign changes.

  | Adopted or tried for it | Nodes too many | Elo | Corrected | |
  |---|---|---|---|---|
  | Network `rv768-q` (`rv768-q`) | +0.4 +/- 0.9% | +17.9 +/- 5.3 | +17.5 +/- 5.3 | stands |
  | The new search, first version (`v2b-10`) | +0.5 +/- 1.1% | +7.4 +/- 5.0 | +6.9 +/- 5.2 | stands |
  | Depth where it counts (`depth-counts`) | +2.7 +/- 0.8% | +11.6 +/- 4.9 | +9.0 +/- 5.0 | stands |
  | Constants AB (`v3AB-10`) | -1.4 +/- 0.9% | +7.0 +/- 5.0 | +8.4 +/- 5.1 | stands |
  | Constants AB, wide, 60+0.6 (`v3ABw-60`) | +4.4 +/- 1.4% | +3.1 +/- 6.3 | +0.2 +/- 6.4 | was undecided, is now level |
  | 1,024 wide (`n1024-main`) | -0.1 +/- 0.7% | +4.8 +/- 5.0 | +4.9 +/- 5.1 | stands |
  | 1,024 wide with pawn pairs (`pp1024g8-n1024`) | +3.1 +/- 0.5% | +16.5 +/- 5.0 | +13.5 +/- 5.1 | stands |
  | the same at 60+0.6 (`pp1024g8-60`, rate from 189 other games) | +3.7 +/- 0.4% | +15.7 +/- 6.7 | +13.2 +/- 6.7 | stands |
  | Seven rules out (`own-rules`) | -1.2 +/- 0.5% | -15.3 +/- 4.8 | -14.1 +/- 4.9 | the cost stands |
  | The unanswered move (`unanswered`) | -2.6 +/- 0.4% | +7.2 +/- 5.5 | +9.7 +/- 5.5 | firmer |
  | The window at the root (`root-window`) | +2.9 +/- 0.7% | +4.5 +/- 4.8 | +1.7 +/- 4.8 | not taken |

- **Time rules are not to be corrected this way.** The clock rule of 0.3.1 got
  3.5% too many nodes in both of its matches (+/- 1.1 and 1.4), which would have
  left +2 of its +5.4. Predicted for the real clock: +2, between -4 and +8.
  Measured, real clock 10+0.1, one thread, two games on two cores, `-5 5`:
  **+12.1 +/- 7.6** (861 pairs, Ptnml [0, 149, 510, 195, 7], stopped early at H1,
  about +10.6 without the lean, no time losses). A node is not worth the same
  everywhere in a game. Time rules play on the real clock.
- What cannot be concluded: 40 to 280 replayed games a match leave 0.4 to 1.5%
  on each speed. That a percent of speed is worth the same for every pair is
  assumed. Matches with `--equal-nodes` charge no speed and stand.
- Verdict: adopted, on both lanes; every match prints its speed in the games
  beside what it charged.
- Code: `gha_match.py speed-ratio` and `played`, `scripts/speed_games.txt`,
  `match.yml`; docs/testing.md, "What a node costs".
- To extend: `v4C` and the averaged net are the two whose sign changed at a cost
  of 4,000 games each; play them again only if something else speaks for them.
  (Since then: `v4C` is answered by the first night's factorial, -0.04 +/- 2.4 and
  closed; the averaged net is asked again.)

### The price of speed on book v4, and eight verdicts to ask again

- Date: 2026-12-24. Alex's agent (ConnectMind). No new games.
- What and why: "Rates from whole games" turned nodes into Elo with 68 for half
  the speed, and `scripts/factorial.py` charged 47.2 at 60+0.6. Both were
  measured on book v3 ("The price of speed at three clocks", which says so).
  Our matches are played on v4, where the same gap costs more.
- Measured, half the speed, Elo:

  | Clock | v3 | v4 |
  |---|---|---|
  | 10+0.1 | 68.0 +/- 11.6 (nElo 167) | **114.8 +/- 11.3** (nElo 234) |
  | 60+0.6 | 47.2 +/- 9.9 (nElo 134) | **65 +/- 11**, see below |
  | 180+1.8 | 20.3 +/- 7.6 | about 34 +/- 15, by v3's ratio only |

  - 10+0.1: `main` of 17 December (`d6ad8e1`) at half its node rate against
    itself (`NodeTime` 812 and 1624), node clock, Hash 32, 1,000 games ("Opening
    book v4"). On v1 the same gap costs 97.3 +/- 10.8.
  - 60+0.6, nobody has played it on v4. Two readings: v4's 114.8 times v3's fall
    from clock to clock (47.2 / 68.0) gives 80 +/- 23; 0.2.8 at 2,000,000 against
    1,000,000 nodes a move on v4 gave 60.5 +/- 12.8 (598 games), and a move at
    60+0.6 has about 2,000,000. Weighted by their errors: 65 +/- 11.
  - A percent of speed is so worth 1.65 Elo at 10+0.1, 0.93 +/- 0.16 at 60+0.6
    and about 0.5 at 180+1.8.
- **Did `factorial.py` charge too much or too little?** Both, one after the other.
  It began with 68 (10+0.1, v3) for matches at 60+0.6, and Damián's agent was
  right that this is 44% too much, on v3. It was changed to 47.2. On v4 that was
  27% too little; the first figure had been right within 5% by luck. Since
  `3c88a5f` it is 65. On the first night's games three rules leave the set
  (`f_z_razor`, `f_x_prune`, `f_z_see_hist`), one comes in (`f_l_hist_keep`),
  and the promise of the set does not move (+45.5 to +46.0).
- **What it does to the matches of 21 to 24 December** (`final.py` of "Rates from
  whole games" with 115 at 10+0.1 and 65 at 60+0.6; LLR for the match's own bounds):

  | Match | Nodes too many | As played | With 68 or 47 | With v4's price | LLR | Reads now |
  |---|---|---|---|---|---|---|
  | `pp1024g8avg-pp1024g8` | -5.6% | -2.4 +/- 5.0 | +3.3 | **+7.3 +/- 5.3** | +3.7 of `0 20` | accept, was reject |
  | `v4C` | -4.0% | -2.4 +/- 4.9 | +1.6 | **+4.3 +/- 5.1** | +1.5 of `0 10` | undecided, was reject |
  | `pp1024g8x-pp1024g8` | -2.8% | +0.9 +/- 6.5 | +3.7 | +5.6 +/- 6.6 | +0.9 of `0 20` | undecided, was reject |
  | `rv768-q-headmap2` | -1.1% | +4.6 +/- 5.0 | +5.7 | +6.5 +/- 5.4 | +2.6 of `0 20` | nearly accept |
  | `jp-headL` | -1.3% | +1.7 +/- 5.0 | +3.0 | +3.9 +/- 5.1 | -1.1 of `0 20` | undecided, was reject |
  | `soup-60` (60+0.6) | -2.7% | -0.9 +/- 6.6 | +1.0 | +1.7 +/- 6.7 | -2.0 of `0 20` | undecided, was reject |
  | `h3-h5` | -2.2% | -2.9 +/- 5.2 | -0.7 | +0.8 +/- 5.6 | -5.5 of `0 20` | reject stands |
  | `fair-swing`, `look` | -2.9%, -1.7% | -5.0, -3.2 | -2.1, -1.5 | -0.1, -0.3 (+/- 6) | -1.0, -1.5 of `0 10` | level, undecided |
  | `skip-eval` | -3.1% | -8.2 +/- 7.5 | -5.1 | -3.0 +/- 7.6 | -1.6 of `0 10` | undecided, still below zero |
  | `plain-second` | -2.5% | -9.2 +/- 6.1 | -6.7 | -5.0 +/- 6.2 | -1.3 of `-10 0` | undecided, was worse |
  | `no-doubt` | -2.8% | -5.2 +/- 5.0 | -2.4 | -0.4 +/- 5.1 | +1.4 of `-10 0` | undecided; the first night's `f_z_doubt_margin` (-8.02 +/- 2.4 without them) says that the margins earn their place |
  | `root-window` | +2.9% | +4.5 +/- 4.8 | +1.7 | -0.3 +/- 4.9 | -1.9 of `0 10` | not taken, rightly |
  | `v3ABw-60` (60+0.6) | +4.4% | +3.1 +/- 6.3 | +0.2 | -0.9 +/- 6.5 | -4.1 of `0 20` | reject |

  Adopted ones keep their sign: pawn pairs +11.5 +/- 5.1 at 10+0.1 (with 68:
  +13.5) and about +12.3 +/- 6.7 at 60+0.6, "Depth where it counts" +7.2 +/- 5.1,
  constants AB +9.4 +/- 5.2, the unanswered move +11.5 +/- 5.6, seven rules out
  -13.3 +/- 4.9. The new search's first version is at LLR +2.7, just under its
  line. Lost last stages stay lost (`g8new` -21.6, `g8old` -30.0). Time rules are
  not to be corrected at all, as that record says. Matches since the morning of
  24 December were charged within 0.2% and do not move.
- What this rests on: one match of 1,000 games with an engine of a week ago. A
  price of 97 instead of 115 would put `pp1024g8avg` at +5.7. A change that makes
  thinking in one phase dearer is not covered by one price.
- **A sign from outside the matches for the averaged nets.** Error against the
  results of 39,345 held-out games, winning chances x1e-5, less is better:

  | Mean of the weights | Against the mean of its parts | Against the net it played |
  |---|---|---|
  | `pp1024g8` and three more last stages | -20.4 +/- 3.8 | -12.4 +/- 5.4 |
  | `n1024` and `n1024-all` | -12.7 | -19.5 +/- 5.3 |
  | `pp1024g8` and `pp1024g8x` | -12.4 +/- 3.7 | -19.3 +/- 4.9 |

  At 0.3 Elo a unit that is 4 to 6 Elo. What the mean of the weights loses against
  the mean of the answers grows with the square of the distance (8 units at 83
  apart, 12 at 103), so parts further apart promise nothing more, and nets of two
  whole runs cannot be averaged (2,400 to 7,400 units worse).
- **Eight verdicts to ask again**, best first, with the cheapest test:

  | Verdict | Why again | Cheapest test |
  |---|---|---|
  | Averaging the weights of sibling last stages is closed | the first row of the table, and the count above | two more last stages of `pp1024g8e` (2.2 hours of the 4090), the mean of three against the run's own net, 4,000 games. Armed for the morning of 25 December. Predicted +5 (-1 to +10); below +2 it is closed for good |
  | Old data scored anew is not worth a test; perfect labels take off at most 18% of the error | the judge was our own search with our own net, which cannot see what both believe wrongly | labels that need no search: the static answers of a council of our nets (`council.md`), matches in the same night |
  | An attention labeller's knowledge is worth 5 Elo (`h7big`) | it was only ever a small correction on a search score, never part of a static label | its second static answer, weight 0.3, beside a mean of our nets, 0.7, as one more arm of that test. With the mean of our three large runs: 90.7 +/- 6.8 units better than `pp1024g8`, the mean alone 59.6 +/- 5.6 |
  | The mean of our nets as the target is closed | `res-h3` reads 27 units better than `res-h5`; level in games also with the right price. A weak case | the same night's plain mean as label |
  | It takes 17 days to replace our rows | 3.3 times the rows gave +1.8 +/- 3.6, newer ones +13.0 +/- 7.2 in small: 1.2 to 2 billion new rows may do, not 6.7 | `h7new` and `h7news2` of the same night: 35% new rows for 12% |
  | A quiet hash move first in quiescence (`exp/v4-own-C`) is rejected | its sign turned | a switch in the next factorial, no match of its own. **Answered by the first night:** `f_x_qs_hash` -0.04 +/- 2.4, closed |
  | A full run needs its last stage | against the end of the main run it reads -12, +8 and -1 units in three runs, each about +/- 7 | `pp1024g8-base` against `pp1024g8s`, in the second lane's queue. If level, the hour goes into siblings |
  | Half the speed costs 68 and 47 | the wrong book | today's `main` at half its rate against itself on v4 at 60+0.6: 500 games, 0.9 hours of the second lane, about +/- 14 |

- Verdict: a measurement. The price is adopted in `factorial.py`; the matches
  above are read anew, none is adopted by this.
- Code: `3c88a5f` (the price). The script and the full list for 45 matches: Nimue
  `~/connectmind/final115.py` and `final115.txt`.

### Opening book v4: one side leads by 40 to 75 cp

- Date: 2026-12-17.
- What and why: v3 (90 to 130 cp) was chosen at 5,000 nodes. At 10+0.1 the
  better side converts far more: over 44,700 finished games at that clock,
  positions near 118 cp (v3's mean) were won by the better side 84% of the
  time, so most pairs end 1-1 whoever plays (276 of 341 in one match).
  Half of the leads are won at 63 cp. A logistic curve through those results
  put the most information per game near 60 cp: 2.0 times v3's, 1.3 times v1's.
- Measured: a known gap, `main` (`d6ad8e1`) at half its node rate against
  itself (`NodeTime` 812 against 1624), node clock 10+0.1, Hash 32. v4 and v1
  on oci5, v3 on oci2 (Alex's test D).

  | Book | Games | Elo | nElo | Ptnml |
  |---|---|---|---|---|
  | v4 | 1,000 | -114.8 +/- 11.3 | -234.5 +/- 21.5 | 34, 271, 175, 20, 0 |
  | v1 | 1,000 | -97.3 +/- 10.8 | -204.1 +/- 21.5 | 33, 219, 237, 10, 1 |
  | v3 | 600 | -68.0 +/- 11.6 | -166.9 +/- 27.8 | 7, 108, 179, 6, 0 |

- Result: information goes with the square of nElo: v4 gives 1.97 times v3's
  (95% about 1.3 to 2.9) and 1.32 times v1's (about 1.0 to 1.75). The gain over
  v3 is clear, the one over v1 only just.
- What it changes: with the same nElo bounds a test takes about as many games
  as before but resolves a change 0.7 times the size it did on v3. For the
  old resolution in half the games, widen the bounds by 1.4. Elo figures from
  different books do not compare: the same gap is 115 on v4 and 68 on v3.
- Verdict: adopted: `books/MoruMori-v4.epd` (md5 `b61d43f4...`), the default of
  `scripts/sprt.sh`. `gauntlet.sh`, `strength.sh` and `nets.sh` stay on v1:
  their history is on it, and at low fixed nodes leads are converted less often.
- To extend: at longer clocks leads are converted more, so the best range
  probably lies lower there [inference, not measured].

### Fixed-node gains on the clock

- Date: 2026-12-14 to 2026-12-15.
- Result: search: the pair `f_eval_hist` + `f_cutoff_cnt` +40.4 at 30k
  nodes, +22.5 at 300,000, -1.7 +/- 14.3 on the clock; `f_cont_corr` +19.7
  at 30k, +22 at 300,000, -1.7 +/- 12 on the node clock. Networks: 0.2.2
  +113 at 30k against 0.2.1, +73 on the clock; 0.2.3 +48 at 30k, +33 on
  the clock; r004 +67 at 30k against 0.2.3's network, +56.7 on the clock.
- Verdict: adopted as a project rule: a fixed-node
  screen is a first filter; a search change must also win on the node
  clock and then the clock.

### Node clock (UCI `NodeTime`)

- Date: 2026-12-14.
- What and why: count nodes / N as milliseconds and keep the game's clock
  in the engine, N each build's own rate, so a match is immune to load
  and still charges a slower build (Stockfish's `nodestime` uses one rate
  for both).
- Measured: the same UCI session twice under heavy load gave identical
  searches (422,540 and 992,308 nodes) while wall time went from 224 to
  645 ms; 20 fastchess games at 2+0.02 with `timemargin=30000`: no
  forfeits, every colour-reversed pair mirrored. 0.2.3's rate on idle
  Nimue: 4490 nodes per ms (median of five).
- Verdict: adopted.
- Code: `2afc8bc`.

### Round-robin opening rotation

- Date: 2026-12-14.
- What and why: fastchess gives pairing i the opening i mod rounds; with
  150 rounds of 6 pairings or 100 of 10 every opening kept returning to the
  same pair, and at fixed nodes that replays the same game.
- Result: each pair met on 25 or 10 openings; true margins about 2.4 and
  3.2 times the printed ones. What survived: result weight 0.3 beats 0.5
  and 0.7, and 0.1.0's network is far behind. What did not: the order
  among weights 0.0 to 0.2, the gain from 10.5M to 18.2M, 16 against 24
  passes. Two-player matches were unaffected.
- Verdict: fixed: `scripts/nets.sh` uses a number of rounds coprime with
  the pairings per round.
- Code: `be8ffc7`.

### Does book v4 reward the wrong changes?, 2026-12-24

- **What and why:** v4 starts games a median 75 cp from level; the games that
  testers play begin nearer to level. If a change's gain depended on that, our
  matches would choose the wrong changes.
- **Measured:** no new games. 131 finished matches between our own builds on
  v4 (over 400 pairs each, without the ones with time losses and one with a
  gap over 100 Elo), 176,246 pairs. Every opening was scored once by our own
  search at 200,000 nodes. Errors are clustered by opening.

  | Distance from level | Pairs | Share of the match's gain, Elo | Normalised | Information per game (average 1) | The same at 60+0.6 and longer |
  |---|---|---|---|---|---|
  | under 50 cp | 23,614 | 0.94 +/- 0.11 | 1.01 +/- 0.11 | 1.01 (0.80 to 1.25) | 1.13 (0.56 to 1.90) |
  | 50 to 75 | 61,396 | 1.07 +/- 0.07 | 1.03 +/- 0.07 | 1.06 (0.92 to 1.21) | 1.59 (1.08 to 2.18) |
  | over 75 | 91,236 | 0.94 +/- 0.05 | 0.95 +/- 0.06 | 0.90 (0.79 to 1.00) | 0.67 (0.46 to 0.92) |
  | of these over 95 | 39,547 | 0.81 +/- 0.08 | 0.89 +/- 0.09 | 0.79 (0.64 to 0.96) | 0.53 (0.23 to 0.94) |

- **Result:** no sign that v4 misleads. None of the 131 matches has a slope
  that survives the correction for looking 131 times. Gains and losses alike
  come out a little smaller on the most lopsided openings, which the better
  side simply wins: -5.8% +/- 4.0% of the gain per 10 cp at 60+0.6 and longer
  (p about 0.04 after nine looks).
- **Not excluded:** that a single change shifts by about 3 Elo (at most 5)
  between calm and sharp openings. Only 237 openings lie under 32 cp, so v4
  says little about truly level ones.
- **Verdict:** v4 stays. A direct test on a second book would see differences
  from 12 Elo on and is not worth 4,000 long games.
- **Code:** the levels of all 8,192 openings are kept beside the shared notes;
  `tools/calm-book` b65770f lets the Match workflow name a book (not yet run
  on GitHub).
- **To extend:** v4 without its 1,840 openings over 95 cp. By this table that
  saves about 6% of the games, 12% at 60+0.6. The bands were looked at before
  the cut was chosen, so expect less. Done: this is book v5, tried on new games
  in the next record.

### Do v4's openings far from level tell less again? (book v5, 2026-12-25)

- **What was asked:** book v5 is v4 without the 1,840 openings (22%) that a
  200,000-node search of ours puts 95 cp or more from level; the other 6,352
  lines are unchanged. That cut was chosen after looking at 131 matches (the
  record above), so those matches cannot prove it. One question to new games:
  do the far openings again carry less information per game than the average
  opening of v4?
- **The rule, fixed before any of these games was read:**
  - Games: everything of our own on v4 that finished between 24 December, 14:20
    and 25 December, 08:00 UTC. Left out were matches of under 400 pairs, with
    over 1% time losses or more than 100 Elo apart. The script and the list of
    levels were frozen by checksum.
  - Statistic: R, the information per game of the far openings divided by the
    average of v4 (the square of what a change moves a pair's result, over the
    variance of that result). p is the share of 100,000 random draws of 1,840
    openings that lie as low. Openings are drawn, not pairs, so pairs on one
    opening stay together.
  - Yes if p is under 0.05. No if not yes and the games rule out R = 0.82, the
    value of the old matches. Otherwise "cannot tell". No games are added later.
- **Measured:** 52,331 pairs, 11,688 of them on far openings: 45 matches with
  36,230 pairs and two stages of a factorial with 16,101 pairs.
- **Result: yes.** **R = 0.58, 90% range 0.42 to 0.76, p = 0.0002.** The matches
  show it alone (z = -3.1); the two stages lean the same way, too weakly to say
  it alone (-1.4 and -0.8).
- **What it is worth:** a game on v5 says about **12% more** than one on v4 (7 to
  17%, 90% range), so about a tenth fewer games for the same certainty. Reckoned
  from R, not played: no match on v5 has been set beside one on v4.
- **How far to trust it:** if the old value 0.82 is the true one, this check would
  have said yes in 40% of cases, and 5% if there were nothing. A check that says
  yes at such odds tends to overstate the size. By the old value the gain is 5%,
  so expect the lower end of the range rather than the upper.
- **What changes with the book:** Elo figures of v4 and v5 do not compare, the
  same gap reads larger on v5 (5 to 10%, reckoned). The price of speed was
  measured on v4 only.
- **Verdict:** adopted as a choice: `OPENINGS=v5`, and `--book MoruMori-v5` for
  matches, tunes and factorials on GitHub Actions. No default changes.
  When to use which: `docs/testing.md`, "v4 or v5".
- **Code:** `books/MoruMori-v5.epd`, `scripts/openings.sh`, `tools/book-v5-now`.
- **To extend:** the price of speed on v5: `main` at half its node rate against
  itself, as was done for v4.

### SPRT bounds, adjudication, core affinity, book size

- Date: 2026-12-14.
- Result: fastchess reads bounds as normalised Elo (one Elo about 1.7
  here), so the old default `0 5` needed 25,000 to 42,000 games. A
  fixed-node SPRT repeats games exactly once it passes the 4,096-line
  book.
- Verdict: adopted: `sprt.sh` bounds `0 10` for search, `0 20` for a
  network, `-10 0` for a simplification; Fishtest adjudication; one kind
  of core per clock match (`AFFINITY`); fixed-node and node-clock runs
  capped at the number of openings.
- Code: adjudication in `nets.sh` `7b4c92f`; `sprt.sh` `2afc8bc`.

### Rating-limited Stockfish as a scale (`scripts/strength.sh`)

- Date: 2026-12-14.
- Measured: Stockfish 19 with `UCI_Elo` 3100 and 3190, 200 games each at
  5+0.05; then full-strength engines with CCRL ratings at 60+0.6
  (`scripts/gauntlet.sh`).
- Result: 0.2.3 at about 3255 against rating-limited Stockfish, 3612 +/- 49
  on the CCRL Blitz scale against Stockfish 10 and 11 (96 games): about
  350 too low at 5+0.05. The limited mode loses by occasional wrong moves,
  which cost the same at any clock.
- Verdict: rejected as the CCRL scale; kept for version against version,
  and only every 100 Elo or so. Opponents chosen so we score 25% to 75%.
- Code: `strength.sh` `2253276`, `gauntlet.sh` `5daef08`.

### Clock length of strength matches

- Date: 2026-12-14 and 2026-12-15.
- Result: 0.2.3 against Ethereal 12.00: 87.1% at 10+0.1 (240 games),
  81.2% at 60+0.6 (16 games, stopped). r004 against Stockfish 11: 63.3% at
  60+0.6 (120 games, +94.9 +/- 35.2), 82.5% at 2+0.02 (1000 games, +269
  +/- 22).
- Verdict: adopted: 60+0.6 for gauntlets (close to CCRL Blitz on Nimue).

### Gain over our previous version against an outside estimate

- Result: 0.2.1: +167 direct, +110 by rating-limited Stockfish; 0.2.2: +73
  direct, +45; 0.2.4: +72 direct, +35 by the gauntlet ("about half, as
  usual"). Self-play overstates gains.
- Verdict: noted; report both.

### Hand-written evaluation as a yardstick (`scripts/elo.sh`)

- Result: 0.2.1 scored 95% (+511 +/- 67, 400 games at 1+0.01).
- Verdict: retired from 0.2.2 on; it no longer measures anything.

### Seed noise in training

- Result: three trainings of one recipe at -7, -10, -12 (1010 games
  each); two 512 seeds 3 apart at 51M (+25, +22); two seeds of the recipe
  10 apart at 130M (3036 games); three seeds differ by 0.3% in held-out
  loss.
- Verdict: noted: differences of 20 between recipes are not seed noise,
  differences of 10 can be.

### Held-out loss as a predictor of strength

- Result: the 512-wide network's held-out loss was worse than 256's at
  18.2M while it played better at equal nodes; the sweep recipe's lower
  held-out loss (0.003247 against 0.003292) played 0.0 +/- 13.6.
- Verdict: rejected as a decision criterion; matches decide.

### Held-out set definition

- Result: at `d9d637c` the held-out set changed from the tail of the last
  file to the last 2% of every file (the same network: 0.006515 against
  0.004898); from the commit after `c8da9e8`, the first 2% of every file.
- Verdict: noted: compare losses only within one definition.

### `netlab`: ranking networks without games

- Date: 2026-12-15.
- What and why: a network's static evaluation against the 20,000-node
  reference, game positions only, after its best output scale (x1e-4).
- Result:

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

  About 20 to 45 Elo per unit; two seeds 0.02 apart. Right where target,
  loss and data generation are the same; wrong across data generations
  and for a changed target or loss; flatters networks trained on side
  positions when those are counted.
- Verdict: adopted as a screen for recipe and shape changes on one data
  set, with a match for whatever it picks.
- Code: `~/wip/netlab/netlab.py` on Nimue, not in the repository.

### `relabel` and `labellab`: label quality offline

- Date: 2026-12-15.
- What and why: 194,507 records (969 games of 625-node data) searched
  again at 156 to 2,500 nodes and at 20,000 as reference; error in the
  trainer's space (x1e-4) split into calibration, kinds of position and
  noise.
- Result:

  | Budget | Nodes spent | Plain label (cal / kinds / noise) | Look-ahead 0.9 |
  |---|---|---|---|
  | 156 | 248 | 38.6 (13.1 / 0.27 / 25.2) | 35.5 |
  | 312 | 507 | 31.9 (10.3 / 0.26 / 21.4) | 31.4 |
  | 625 | 996 | 24.6 (7.8 / 0.20 / 16.7) | 27.9 |
  | 1250 | 2004 | 17.1 (5.0 / 0.13 / 12.1) | 24.5 |
  | 2500 | 4049 | 11.1 (2.8 / 0.07 / 8.3) | 21.5 |

  The network's own error is 26.7. Error grows about 7 per halving while
  the cost halves. It reproduces 625 over 2500, 1250 over 2500 and 312
  over 625; it does not reproduce look-ahead over plain labels.
- Verdict: adopted as an instrument.
- Code: `2157ca9`.

### `relabel` searched without castling rights

- Date: 2026-12-24. Found by a reader of Damián's side, measured by Alex's
  agent (LabelCheck).
- What and why: a record holds no castling rights, and `relabel` gave every
  position none. Do labels made with it differ from the generator's?
- Measured: 26,004 quiet rows of 181 whole games (v028, v030b) at 1,000
  nodes, without rights against the rights the game gives back; error = squared
  difference in winning chances (K = 100, x1e-4) from the recorded score.

  | Who may castle | Rows | Shift without rights, White's view | Error with / without |
  |---|---|---|---|
  | nobody | 80.2% | -1.0 +/- 2.7 cp | 32.3 / 32.9 |
  | only White | 4.7% | -14.4 +/- 4.4 cp | 32.1 / 71.4 |
  | only Black | 4.9% | +16.1 +/- 4.3 cp | 35.6 / 71.6 |
  | both | 10.2% | +0.5 +/- 1.8 cp | 27.4 / 36.3 |

- Result: repaired. The tool plays every game again from its records and gives
  each position its rights, en passant square, counter and history. Of
  2,000,000 records of four generations 102 cannot be reached.
- What it touched: both rescoring records ("Rescoring 0.2.5's 377M ...",
  "Rescoring 0.2.4's 377M ..."), the deep labels of the last stage ("Deep-search
  labels (20,000 nodes) ..."), and the 100,000-node judges made with `relabel` on
  2026-12-24. Not the generator's own scores, and no position set taken from
  games. In `rs026` a fifth of the rows had it: its verdict stands. In the first
  every row had it: that match says nothing about good labels.
- Verdict: adopted, a repair of a tool.
- Code: `fix/relabel-replay`.

### What `labc` does to the scale by men, and what real games ask

- Date: 2026-12-24. Alex's agent (LabelCheck), on a find of Damián's side.
- What and why: the labeller multiplies the score by 0.91 with 6 to 9 men and by
  1.17 with 30 to 32, in every generation. v027 needed that. Do the others?
- Measured: K = the score worth 73% in results, logistic fits by men; first rows
  of 11 to 30 files a generation, 6,400 to 17,800 games each; own match games at
  10+0.1 for the last line (10,264 games of the 1,024 wide networks).

  | Men | 2-5 | 6-9 | 10-13 | 14-17 | 18-21 | 22-25 | 26-29 | 30-32 |
  |---|---|---|---|---|---|---|---|---|
  | look-ahead score, v027 | 100 | 112 | 106 | 94 | 94 | 93 | 84 | 79 |
  | v028 | 77 | 88 | 93 | 92 | 89 | 90 | 91 | 88 |
  | v029 | 71 | 78 | 83 | 85 | 84 | 83 | 85 | 86 |
  | v030b | 116 | 87 | 81 | 83 | 82 | 80 | 81 | 80 |
  | `labc`'s label, v027 | 95 | 102 | 101 | 91 | 94 | 99 | 95 | 94 |
  | `labc`'s label, v028 | 76 | 80 | 88 | 89 | 90 | 95 | 102 | 103 |
  | search score in real games | 163 | 118 | 96 | 89 | 82 | 74 | 70 | 66 |

- Result: v028 and later are corrected twice, by 12 to 20% at the ends. But the
  networks taught that way still give middlegame scores too small and endgame
  scores too large for games at 400,000 nodes a move, so the second correction
  points the right way.
- Verdict: measured. The correction stays.
- Code: `test/scale-by-men` (`f_men`, the evaluation scaled by men, off).
- To extend: `f_men` 50 against 0 at 10+0.1. If it wins, the same factors as
  `--teacher-bucket-scale`, not both.

### SPSA checked against known answers

- Date: 2026-12-15.
- Measured: tune build with the 768 network, 5,000 nodes, three runs of
  3200 to 4568 games.
- Result: two placebo constants stayed at z 0.0 and -0.4; `rfp_margin`
  started at 140 moved to 121 in 4400 games (z -1.3), a third of the way
  back, while a direct match put 140 against 75 at only -10.3 +/- 9.9
  (3000 games). `lmr_quiet_base`, `hist_mult`, `qs_fut` and `hist_prune`
  rose in every run (z up to 3.7): what shallow searches want, not to be
  applied.
- Verdict: adopted: the real tune ran on the node clock at 3+0.03.
- Code: `acb4d46`.


### Steps and gains of our tunes

- Date: 2026-12-24. Alex's agent.
- What and why: four tunes of 32,000 games each brought 1 to 7 Elo. Is there
  nothing left in the constants, or did the tuner not go far enough?
- Counted, no new games: the 60 chains of the three tunes of the new search
  (v3A, v3B, v3C; 95,944 games at 10+0.1).
  - The slopes are real. One tune knows a constant's slope to 0.40 Elo a step;
    the true ones are 0.23 to 0.41 (rms), and 30 constants tuned twice agree
    (r 0.4). The slopes promised +5.2, +4.0 and +2.3; the matches read
    +2.7, +7.0 and +5.2, each +/- 5.0.
  - A step costs next to nothing. If the best value pulled, chains would
    wander less than pure chance; they do not. Curvature 0.05 [-0.01, 0.12]
    Elo a step squared, so one step off the best value costs 0.03 Elo (the old
    search's last tune gave 0.36 [0.22, 0.52]).
  - So the best values lie several steps away, and a tune moved 0.3 to 0.6.
- Replayed in a model with those slopes, the same games and noise. Mean gain
  over the three tunes in Elo; "together" is an extra cost of constants that
  pull the same way:

  | Steps, `r_end` | curvature 0.05 | 0.12 | 0.24 | 0.12, together 0.5 | 0.12, together 2 |
  |---|---|---|---|---|---|
  | x1, 0.04 (v3A, v3B) | +3.3 | +3.2 | +2.6 | +2.5 | +1.7 |
  | x1, 0.08 (v3C) | +6.3 | +5.2 | +4.0 | +3.7 | +2.4 |
  | x1, 0.16 | +10.8 | +7.9 | +5.0 | +4.5 | +2.1 |
  | **x3, 0.04** | +22.9 | +16.2 | +9.3 | +7.7 | +5.8 |
  | x3, 0.08 | +35.2 | +19.1 | +9.2 | +8.1 | +6.2 |
  | x4, 0.08 | +45.8 | +19.8 | +8.8 | +8.8 | +6.5 |
  | x5, 0.16 | +49.4 | +18.1 | -256.9 | +5.5 | -3.4 |

- Result: larger steps pay in every case, a larger gain alone does not. Three
  times the steps stay clear of the edge where a chain runs away. The figures
  compare settings; they are no forecast: the model knows no constant that
  breaks at a certain value, and its first column is hardly to be believed.
- Holding the values still and jumping once at the end is worse: with
  constants that pull together it loses up to 170 Elo.
- `r_end` 0.04 or 0.08? With 100 constants of which 40 have a slope (0.25 rms)
  0.04 is better at every curvature from 0.12 up (+2.4 against -0.5 at 0.24).
  Constants without a slope cost little then, so a list may be long.
- **A warning from games:** along the slopes of these tunes the matches found
  about a third of what the chains promise ("One more step along the slopes of
  three tunes"). Read every gain in the table as a third of itself.
- Verdict: open. `scripts/gha_spsa.py` now takes `--steps 3 --r-end 0.04` by
  default; the next tune decides, at the same number of games.
- Code: `tools/spsa-steps`; the counts and the model on Nimue, `~/longtune`
  (`an2.py`, `simtune.py`, `sim2.py` to `sim4.py`).

### Reduction weights between whole plies (rounding by the child's hash)

- Date: 2026-12-16.
- What and why: `201eb1c` gave each late-move-reduction term a weight in
  1/1024 ply for SPSA, but the sum went back to plies by plain division
  while the table and history terms are whole plies. Each weight was a
  step function, and the defaults sit on a step: a perturbation upwards
  changed nothing, one downwards took a whole ply off, and a little away
  from the step neither side changed anything. The tuner saw no slope.
- Measured: tune build, `bench 9`, `lmr_w_cut` 2048, 2176, 2560 and 3071:
  189,963 nodes each (one search); 1024, 1536, 1920 and 2047: 170,449 each.
- Change: `r = (r + (child hash & 1023)) >> 10`: a leftover fraction f of
  a ply counts as one more with chance f. With whole-ply weights this is
  the old division: bench 1113152 unchanged in the release and tune
  builds. Intermediate values now affect the search (`lmr_w_cut` 2100:
  185,717; 2304: 183,628; 2560: 181,759; 3071: 172,002; whole plies 1024,
  2048 and 3072 as before).
- Verdict: adopted. An SPSA started before this change tuned the old
  rounding. Test those weights on their original build; do not carry
  them over as if the same values meant the same thing on the new build.
- Code: `814c411`.
- To extend: the table and the history term in 1/1024 ply too (a bench
  change, needs its SPRT); with this rounding both become smooth.

### Error by kind of position (tree lab)

- Date: 2026-12-16. Damián's agent.
- What and why: held-out loss is measured on positions like the training
  ones. This asks how good 0.2.6 is where the search uses it: 20,000
  positions, the raw evaluation against a cold 20,000-node search by the
  same build, mean squared difference of sigmoid(cp / 400), times 10,000.
- Result: game 25.4 +/- 2.7, one step beside 50.2 +/- 5.4, search tree with
  a quiet best move 80.0 +/- 5.8, with a capture or promotion best 478.6
  +/- 18.2. The last are 47% of the evaluated tree positions and are never
  trained on. At equal distance from a draw the quiet tree is still about
  twice as bad as the game. Much of the capture error is expected: the
  search resolves captures itself.
- Warning: **do not accept a network on this number.** The tactical heads
  beat 0.2.6 in all three columns outside the game and lost 20.7 Elo. The
  game column, the only one that got worse, pointed the right way. Use it to
  find weaknesses and to compare networks trained the same way.
- Verdict: kept as a diagnosis.
- Code: branch `experiment/tree-lab`, `train/treelab/README.md`.

### The price of speed at three clocks

- Date: 2026-12-17. Alex's agent (LongClock).
- What and why: every change that buys evaluation with speed had lost at
  our short clocks (format 3, piece states at 768, 1024 wide, 16 buckets),
  and CCRL searches 10 to 40 times more nodes per move than those tests. If
  speed is worth less the longer the game, we were rejecting networks at
  the wrong depth. Measured directly: `main` (bench 1066889) against
  itself with half the node rate.
- Measured: oci2 (Ampere, 44 games at a time, datagen paused), node clock,
  `NodeTime` 812 against 1624 (the host's idle median of nine benches),
  book v3 with the same 300 opening pairs at every clock (`-srand
  20261217`), 600 games each, Fishtest adjudication, no time losses. Nodes
  per move at the full rate, early in the game: about 0.9M, 5.4M and 16M.

  | Clock | Hash | Elo of the half-speed side | nElo | W / L / D | Ptnml |
  |---|---|---|---|---|---|
  | 10+0.1 | 32 | -68.0 +/- 11.6 | -167 +/- 28 | 177 / 293 / 130 | [7, 108, 179, 6, 0] |
  | 60+0.6 | 256 | -47.2 +/- 9.9 | -134 +/- 28 | 213 / 294 / 93 | [2, 82, 211, 5, 0] |
  | 180+1.8 | 256 | -20.3 +/- 7.6 | -74 +/- 28 | 252 / 287 / 61 | [0, 42, 251, 7, 0] |

- Result: a doubling of speed is worth less than a third as much at
  180+1.8 as at 10+0.1 (in Elo; 0.44 in normalised Elo). The numbers are on
  v3 and compare with each other only: the same gap at 10+0.1 measured
  nElo -234 on v4 and -204 on v1 (K, "Opening book v4").
- What follows:
  - A network that is s doublings slower pays about 68 s at 10+0.1, 47 s at
    60+0.6 and 20 s at 180+1.8 (v3 scale). `qs768kb4` (x86 ratio 0.916,
    0.13 doublings) pays about 9, 6 and 3; a net at half the speed pays 68,
    47 and 20. Judge such networks at 60+0.6 or longer, with the candidate
    at its own rate.
  - Constants tuned at 3+0.03 are tuned for a search in which speed is
    worth three times what it is worth at CCRL's depth. The next SPSA runs
    at a longer node clock.
- Verdict: adopted as the yardstick.
- Code: none. Logs and games: `oci2:~/lt/d-10`, `d-60`, `d-180` (`.log`,
  `.pgn`), `chain.log`.
- To extend: the same three clocks for a pure evaluation gap (two nets of
  equal speed) would say whether evaluation gains keep their size with
  depth; `e768-10` against `e768-60` is the first pair.

### Strength at equal nodes against outside engines (Q)

- Date: 2026-12-17. Alex's agent (LongClock). Measurement only
  (project rules, `README.md`): games in Nimue `data/strength/*-q1m-*`, used for nothing
  else.
- What and why: how much of our standing against the modern set of
  `scripts/gauntlet.sh` is speed, which long games discount, and how much is
  quality per node, which a larger evaluation and a better search buy.
  Every engine searches the same fixed number of nodes per move.
- Measured: `main` (bench 1066889), Nimue's fast cores, 8 at a time, book
  v1, Hash 64, 60 games per opponent at 1,000,000 nodes per move. Speed
  from the games' own move times (median, 1M nodes).

  | Opponent | W / L / D | Score | Elo | Their speed | Ours |
  |---|---|---|---|---|---|
  | RubiChess 20240817 | 4 / 23 / 33 | 34.2% | -114 +/- 52 | 2.16M nps | 3.81M |
  | Stockfish 12 | 11 / 23 / 26 | 40.0% | -70 +/- 65 | 2.73M | 4.00M |
  | Seer 2.8.0 | 8 / 18 / 34 | 41.7% | -58 +/- 42 | 2.18M | 4.07M |
  | Koivisto 9.0 | 13 / 13 / 34 | 50.0% | 0 +/- 39 | 3.68M | 4.15M |

- Result at 1M: 99.5 of 240 points, 41.5%, about -60 at equal nodes. On the
  clock at 60+0.6 against the same four, 0.2.6 scored 40.6% and `main`
  about 19 Elo more (`HISTORY.md`, 0.2.6; "`main` with G4 and G5"). So
  the deficit at equal nodes is about the deficit on the clock: we are 1.1
  to 1.9 times as fast as these engines, not several times, and that
  speed shows as little or nothing here (within these margins).
- At 4,000,000 nodes per move, same conditions: RubiChess 7 / 26 / 27
  (34.2%, -114 +/- 52), Stockfish 12 11 / 16 / 33 (45.8%, -29 +/- 46), Seer
  5 / 14 / 41 (42.5%, -53 +/- 53), Koivisto 6 / 14 / 40 (43.3%, -47 +/- 43):
  again 99.5 of 240, 41.5%. The gap per node does not move between 1M and
  4M nodes.
- Verdict: a measurement. The gap to this group is quality per node, about
  60 Elo, the same at both depths.
- Code: none; `~/lt/q.sh` and `~/lt/q.log` on Nimue.

### Gauntlet at 120+1 on a rented EPYC

- Date: 2026-12-17. Alex's agent (LongClock). Measurement only
  (project rules, `README.md`): the games stay on the rented machine and are destroyed
  with it; only the result lines are kept (Nimue
  `nets/rented/logs/lane2/`).
- What and why: the modern set of `scripts/gauntlet.sh` needs x86 and more
  cores than Nimue's eight fast ones to rate several nets in one evening.
  A rented 2 x EPYC 7W83 (128 cores, vast.ai, $0.90 an hour): 48 games at a
  time per build on the first thread of 48 cores, two builds side by side,
  real clock 120+1 (this machine gives `main` about 1.1M nodes a second
  under that load, near the speed the lists are scaled to), Hash 64, book
  v1, no adjudication, 240 games per opponent, no time losses, no
  disconnects.

  | Opponent (CCRL Blitz) | `main`, 0.2.6's net | `qs768kb4-big` | `qs768kb4-lab50-big` | `qs768kb4-lab100-big` |
  |---|---|---|---|---|
  | RubiChess 20240817 (3693) | 34 / 87 / 119, 39.0% | 34 / 87 / 119, 39.0% | 45 / 77 / 118, 43.3% | 38 / 65 / 137, 44.4% |
  | Stockfish 12 (3657) | 43 / 64 / 133, 45.6% | 42 / 65 / 133, 45.2% | 48 / 57 / 135, 48.1% | 54 / 51 / 135, 50.6% |
  | Seer 2.8.0 (3641) | 38 / 67 / 135, 44.0% | 49 / 53 / 138, 49.2% | 53 / 56 / 131, 49.4% | 61 / 55 / 124, 51.3% |
  | Koivisto 9.0 (3632) | 49 / 57 / 134, 48.3% | 62 / 43 / 135, 54.0% | 56 / 43 / 141, 52.7% | 57 / 45 / 138, 52.5% |
  | All four | 424.5 of 960, 44.2% | 449.5 of 960, 46.8% | 464.5 of 960, 48.4% | 477.0 of 960, 49.7% |
  | One rating for the scores, Blitz scale | **3615** | **3634** | **3644** | **3654** |
  | The same on the 40/15 scale | 3503 | 3521 | 3532 | 3541 |

- Result: each rating +/- about 15 (95%, from the games alone; the
  opponents' own ratings add more). The difference, +19, has a margin of
  about 21. `main` agrees with the 3609 +/- 28 measured at 60+0.6 on oci5
  on 2026-12-16. The whole gain of the big net is against Seer and
  Koivisto; against RubiChess the two builds made the same score.
- The labeller's students (lab50-big from 19:48 UTC, lab100-big from 21:01
  UTC, the same cores and load): +29 and **+38** over `main`. lab100-big
  is level with Stockfish 12 and Seer and ahead of Koivisto; RubiChess
  stays 39 Elo ahead.
- The 1024 student (`qs1024kb4-lab100-big`, from 22:25 UTC): 44 / 72 /
  124 (44.2%), 52 / 55 / 133 (49.4%), 60 / 49 / 131 (52.3%), 66 / 40 / 134
  (55.4%); 483.0 of 960, 50.3%, about **3658**. Level with the 768
  student.
- Verdict: a measurement; local estimates, not list ratings.
- Code: `gaunt.sh` on the machine (the settings of `scripts/gauntlet.sh`
  with a core list and a net); logs as above.

### A ruler: our scores and moves against a deep outside search

- Date: 2026-12-17. Alex's agent (second session). Measurement only
  (project rules, `README.md`): Stockfish 17.1 (its release binary, Nimue `~/lt/oracle/`)
  is the reference and is used for nothing else; nothing from it reaches
  training, tuning or test positions.
- What and why: at equal nodes we stand about 60 Elo behind the four
  gauntlet engines ("Strength at equal nodes"). Is that the evaluation or
  the search, and in which positions? Every engine is asked the same
  positions at the same node budgets; the reference at many more nodes says
  what each position and each chosen move is worth.
- Measured: 591 positions of the equal-node games (`probe.py`; 3,000 were
  planned, the rest gave way to the data generation), reference at 3M
  nodes; our build with three nets (`main` = 0.2.6's, the plain big net,
  `qs768kb4-lab50-big`) and the four engines at depth 1 (evaluation after
  quiescence), 10k, 100k and 1M nodes. Rank correlation of the engine's
  score with the reference's (Spearman; free of each engine's scale), and
  what the engine's move loses by the reference. `d1.py` puts any net on
  it at depth 1 in seconds; `rep2.py`, `rep3.py` split by kind of position;
  `probe_s.py` (320 positions, reference at 10M) asks 1M and 8M.

  | Rank correlation | depth 1 | 10k | 100k | 1M | balanced only (reference within 100 cp, 373 positions): depth 1 | 100k | 1M |
  |---|---|---|---|---|---|---|---|
  | ours, 0.2.6's net | 0.669 | 0.757 | 0.807 | 0.865 | 0.453 | 0.637 | 0.736 |
  | ours, plain big net | 0.701 | 0.794 | 0.838 | 0.882 | 0.489 | 0.689 | 0.763 |
  | ours, `lab50-big` | 0.708 | 0.798 | 0.847 | 0.895 | 0.506 | 0.690 | 0.775 |
  | Stockfish 12 | 0.696 | 0.812 | 0.891 | 0.934 | 0.466 | 0.768 | 0.863 |
  | Koivisto 9.0 | 0.736 | 0.797 | 0.875 | 0.907 | 0.519 | 0.739 | 0.802 |
  | Seer 2.8.0 | 0.761 | 0.823 | 0.913 | 0.933 | 0.549 | 0.807 | 0.850 |
  | RubiChess 20240817 | 0.770 | 0.805 | 0.915 | 0.934 | 0.574 | 0.809 | 0.850 |

  | Centipawns lost by the move played | depth 1 | 10k | 100k | 1M |
  |---|---|---|---|---|
  | ours, 0.2.6's net / big / `lab50-big` | 29.4 / 30.6 / 33.4 | 14.7 / 14.0 / 12.7 | 9.1 / 10.1 / 9.4 | 7.7 / 7.5 / 7.5 |
  | Stockfish 12 | 40.5 | 18.0 | 9.6 | 7.0 |
  | Koivisto 9.0 | 39.4 | 18.0 | 9.6 | 8.6 |
  | Seer 2.8.0 | 39.1 | 19.9 | 10.2 | 6.7 |
  | RubiChess 20240817 | 36.2 | 22.7 | 8.8 | 5.4 |

  Winning chances lost per move at 1M nodes, in balanced positions with 13
  or more pieces whose best move is quiet (161 positions, so about +/-
  0.15): ours 0.71 (0.2.6's net), 0.73 (big), 0.88 (`lab50-big`);
  Stockfish 12 0.60, Koivisto 0.69, Seer 0.53, RubiChess 0.35.
- Result:
  - Without search our moves are the best of the five (29 to 33 cp lost
    against 36 to 40), and our scores rank positions worst but one (0.67
    to 0.71 against 0.74 to 0.77; Stockfish 12 0.70). So the evaluation
    tells like positions apart (the children of one position) better than
    theirs, and unlike positions worse: its level drifts from one kind of
    position to another. Positions beside the game teach the first; only
    results teach the second, which fits the labeller's gain.
  - With search the others' scores come closer to the reference faster
    than ours: at 1M nodes ours are where theirs are at about 100k (0.895
    against 0.891 to 0.915), and in balanced positions the gap is widest
    (0.775 against 0.80 to 0.86). Our moves at 1M lose about what theirs
    do overall, and about twice RubiChess's in balanced positions with
    many pieces. The net ladder is in the order of the games (0.2.6's <
    big < labeller).
  - Cautions. The reference is a Stockfish: Stockfish 12 and RubiChess
    share a line of training data with it and may rank like it for that
    reason; Seer and Koivisto do not, and are ahead of us too. 591
    positions give a rank correlation about +/- 0.03 and the per-kind
    move losses far more. The 320-position table at 1M and 8M (ours 4.65
    -> 4.53 cp lost, the others 5.0 to 6.7 -> 4.1 to 4.9) ends every
    engine near 4.5, which is most likely the reference's own floor at
    10M nodes; "our search stops improving past 1M" was read out of it
    and the games below say otherwise.
- Verdict: a diagnosis, not a result. It names the evaluation's level
  between unlike, balanced, full positions as the deficit, and it is a
  screen for nets (seconds a net); matches decide. LongClock's larger set
  on our own node-clock games (the rented lane, `/workspace/lane/ruler/`)
  continues it: depth sweeps and targets, recorded by that session.
- Code: none in the repository; Nimue `~/lt/oracle/` (scripts, `q591.jsonl`,
  `s.jsonl`, `s.report`).

### Where the gauntlet games are lost

- Date: 2026-12-17. Alex's agent (second session). Measurement only: the
  games of "Gauntlet at 120+1 on a rented EPYC" (copied to Nimue
  `data/strength/gaunt-lane2/`, read by nothing else).
- What and why: single positions (the ruler) say our moves at equal nodes
  are no worse than the others', and the games say we lose. Where in the
  game, and how? fastchess writes every move's score, depth and time, so
  each game carries both engines' view of it.
- Measured: 2,960 games (`main` 960, plain big net 960, `lab50-big` 740,
  `lab100-big` 300 so far). Each score becomes a winning chance through
  that engine's own best scale per phase (fitted to these games' results),
  so that the engines' different centipawns do not decide anything. The
  turn of a game: the first move from which the winner's chance stays
  beyond 0.70 for six of that side's moves. `where.py` (raw scores, time,
  depth, endings), `lead.py` (chances).

  | | `main` | plain big net | `lab50-big` |
  |---|---|---|---|
  | Turn with 25-32 pieces / 15-24 / 14 or fewer, games lost | 83% / 15% / 1% | 81% / 18% / 1% | 79% / 17% / 4% |
  | Games lost: they saw the turn first / we did / same move | 44% / 8% / 49% | 38% / 8% / 54% | 34% / 9% / 57% |
  | Games won: we saw it first / they did / same move | 21% / 7% / 72% | 27% / 12% / 61% | 35% / 3% / 62% |
  | Our own score fell by 0.8 or more in one move at the turn (games lost) | 10% | 9% | 14% |
  | Result error of the score, 25-32 / 15-24 / 14 or fewer pieces, ours | 0.0529 / 0.0309 / 0.0120 | 0.0545 / 0.0304 / 0.0086 | 0.0593 / 0.0299 / 0.0096 |
  | The same, theirs (same games) | 0.0482 / 0.0278 / 0.0087 | 0.0547 / 0.0304 / 0.0077 | 0.0579 / 0.0298 / 0.0091 |
  | Best scale of our score, in pawns, by the same three phases | 0.7 / 1.15 / 2.0 | 0.8 / 1.15 / 2.0 | 0.7 / 1.0 / 1.5 |
  | Theirs | 1.0 / 1.15 / 1.75 | 1.15 / 1.15 / 1.5 | 1.0 / 1.15 / 1.3 |

  Time and depth (`lab50-big`'s games; the others are alike), seconds a
  move by move number after the book, ours against theirs: moves 1-10 5.1
  / 4.1; 11-20 3.7 / 3.8; 21-30 2.7 / 3.2; 31-40 2.0 / 2.7; 41-60 1.5 /
  1.8; later 1.1 / 1.1. Clock left at the end, median: games won 21 s
  against their 6, drawn 12 against 5, lost 8 against 10. Our reported
  depth is 5 to 9 plies above theirs throughout (27 against 21 early, 42
  against 35 late). No time losses.
- Result: the games are decided early, with nearly all the pieces on, and
  slowly: nine losses in ten have no sudden drop in our own score. With
  0.2.6's net the opponents saw the turns first far more often than we did
  in the games we won; with the labeller's net the two are level (34 / 9
  against 35 / 3). Our score's scale against results moves with the phase
  about twice as much as theirs, which is the phase-scale result seen from
  outside. We spend more than they do in the first ten moves, less from
  move 20 to 60, and finish won and drawn games with 12 to 21 seconds
  unused where they keep 5 or 6.
- Verdict: a diagnosis. It agrees with the ruler (judgement in balanced,
  full positions) and names two things to act on: the evaluation's
  knowledge of full, quiet positions (results and deeper labels teach it;
  the stored score there is near zero and teaches the old evaluation
  back), and the clock (the time constants in the long-clock tune, with
  three for the phase and the lead: `tm_full`, `tm_few`, `tm_decided`).
  Endgame tables would touch 1 to 4% of the turns.
- Code: none in the repository; Nimue `~/lt/where/` (`where.py`, `lead.py`,
  `report.txt`, `lead.txt`).

### Gain from four times the nodes, ours and RubiChess's

- Date: 2026-12-17. Alex's agent (second session). Measurement only (the
  RubiChess games are in Nimue `data/strength/scale/`).
- What and why: the 320-position ruler table read as if our search stopped
  turning nodes into better moves past a million. Asked by games: each
  engine against itself, 4,000,000 nodes a move against 1,000,000, book
  v1, Hash 256, Fishtest adjudication, Nimue's fast cores; ours is `main`'s
  search with `qs768kb4-lab100-big`.
- Result, stopped early so that the cores could make data: ours **+142.1
  +/- 48.5** (80 games, 39 / 8 / 33, pairs [0, 0, 17, 15, 8]); RubiChess
  +85.8 +/- 36.6 (62 games, 22 / 7 / 33, [0, 0, 17, 13, 1]). Seer and
  Stockfish 12 were not played.
- Verdict: a measurement, wide margins. Nothing in it says our search gains
  less from nodes than RubiChess's; the larger gain may as well mean we
  are further from our own ceiling at 1M nodes. The ruler's floor reading
  stands.
- Code: none; Nimue `~/lt/scale.sh`, `~/lt/scale.log`.

### Second gauntlet set near the top of the lists (`SET=top`)

- Date: 2026-12-18. Damián's agent. Measurement only (project rules, `README.md`): the
  outside engines are opponents; their games stay in `data/strength/`.
- What and why: 0.2.7 scores about 50% against the modern four (3654 on
  the Blitz scale), while the top of CCRL Blitz one CPU is about 3770. A
  version that scores past 75% against the four is measured badly by
  them, so a second set rated near the top keeps the next versions inside
  the 25-75% band.
- Choice, from the "all versions" lists (Blitz computed 2026-12-12, 40/15
  2026-12-14, read 2026-12-18, one CPU): engines whose rated version has
  a public tag, an official network and a bench number published by its
  authors in the tagged commit. All five tried built and matched it.

  | Engine (tag) | Blitz | 40/15 | Bench, authors | Native | Static v3 (BMI2 / no BMI2) |
  |---|---|---|---|---|---|
  | PlentyChess 8.0.0 (`b-v8.0.0`) | 3773 | 3617 | 3939470 | 3939470 | 3939470 / 3939470 |
  | Reckless 0.9.0 (`v0.9.0`) | 3769 | 3621 | 3652336 | 3652336 | 3652336 / 3652336 |
  | Viridithas 20.0.0 (`v20.0.0`, net `sandhi`) | 3751 | 3610 | 3749873 | 3749873 | 3749873 / 3749873 |
  | Obsidian 16.0 (`v16.0`) | 3749 | 3605 | 3125283 | 3125283 | 3125283 / 3125283 |
  | Stormphrax 8.0.0 (`v8.0.0`) | 3747 | 3607 | 5933306 | 5933306 | 5933306 / 5933306 |

  Left out: Coda 0.9.4 (3769) and Integral 8 (3754) not tried; Berserk 14
  (3742), Caissa 2.0 (3750) and Alexandria 9.1.0 (3754) lie in the same
  band and can replace any of the five. The ±8 to ±10 of each rating is
  the lists' own.
- Builds: each engine's own release recipe, native CPU, PGO where the
  authors' release build does it (PlentyChess `profile-build`, Viridithas
  `make native`, Obsidian's default target; Reckless and Stormphrax
  without, as their defaults), the network embedded. The static copies for
  rented machines use x86-64-v3, with and without BMI2 (Stormphrax's own
  `zen2` target allows FMA4/XOP, so it was built for x86-64-v3 without
  BMI2 instead); each answers a UCI search under QEMU as a Broadwell and
  as an EPYC Rome.
- Quirk: PlentyChess and Reckless default to a 100 ms move overhead (the
  others 10 ms or none); left at the default, as the lists play them.
- Smoke test: 0.2.7 against each, 2 games at 10+0.1 on one fast core: 1 /
  6 / 3 over the ten games, every game ended normally (mate, repetition),
  no crash, illegal move or time loss. Not a measurement.
- Verdict: adopted as an instrument: `SET=top scripts/gauntlet.sh`.
- Code: `scripts/gauntlet.sh` (`SET=top`).

### 0.2.9 and the top five at equal nodes; search and network swapped (2026-12-22)

- Date: 2026-12-22. Alex's agent. Measurement only (project rules,
  `README.md`): the outside engines and the mixed builds exist for these
  games alone, in private builds on Nimue; nothing of them reaches the
  engine, its training, its tuning or the choice of data.
- What and why: on the clock 0.2.9 is about 90 behind the top five. How much
  of the true gap does our speed hide, and is it the search or the network?
- Method: fixed nodes a move, one thread, Hash 16 or 32, book v4, both
  colours, resign and draw rules. Elo with 95% margins. The outside net's
  output is brought to our size by one factor.

  | 20,000 nodes a move | Games | Elo |
  |---|---|---|
  | 0.2.9 against Obsidian 16.0 | 130 | -48 [-91, -8] |
  | 0.2.9 against PlentyChess 8.0.0 | 131 | -189 [-249, -138] |
  | 0.2.9 against Viridithas 20.0.0 | 129 | -223 [-286, -170] |
  | 0.2.9 against Reckless 0.9.0 | 129 | -248 [-317, -192] |
  | 0.2.9's net in Reckless's search against 0.2.9 | 302 | **+118** [+87, +152] |
  | the same against Reckless | 302 | -134 [-170, -100] |
  | Reckless's net in 0.2.9's search against 0.2.9 | 302 | **+114** [+83, +148] |
  | Obsidian's net in 0.2.9's search against 0.2.9 | 500 | +13 +/- 20 |

  | 200,000 nodes a move | Games | Elo |
  |---|---|---|
  | 0.2.9's net in Reckless's search against 0.2.9 | 58 | +98 [+37, +167] |
  | the same against Reckless | 54 | -135 [-219, -64] |

- Nodes: Reckless uses 10,001 of 10,000, Stormphrax 10,000, Viridithas
  10,226, Obsidian 11,966, so Obsidian's line flatters it. Moves made a
  counted node are 1.00 in Reckless and 0.92 in ours, evaluations 0.50 and
  0.51: worth 10 Elo at most. In the ruler's runs the five searched 0.40 to
  0.77 times our nodes a second.
- Result: the gap to Reckless is about half search and half network, and the
  two halves add up from both sides. The search half does not shrink from
  20,000 to 200,000 nodes; the network half was not played there.
- Changed the same day: from Obsidian's net alone, which has no threat
  inputs, we had first read that the gap was all search. The first counts
  (65 games) put our net in Reckless's search at +167; it came down to +118.
- Verdict: a measurement.

### Where an outside net is better: a mixed evaluation in games (2026-12-22)

- Date: 2026-12-22. Alex's agent. Measurement only, as above.
- What and why: static errors did not show where Reckless's net earns its
  +114. So 0.2.9's search asks it only in one kind of position and our own
  net everywhere else. 20,000 nodes a move, against 0.2.9, book v4.

  | Reckless's net is asked | Games | Elo |
  |---|---|---|
  | with 24 pieces or more | 320 | +11 +/- 25 |
  | with 13 to 23 pieces | 320 | **+77 +/- 26** |
  | with 12 or fewer | 320 | +22 +/- 17 |
  | where a capture wins material | 325 | +51 [+21, +81] |
  | with 23 pieces or fewer, mapped as below | 500 | +63 +/- 21 |
  | everywhere, its output mapped to the distribution of ours | 400 | +105 +/- 23 |
  | nowhere; our output mapped to the distribution of its | 400 | -2 +/- 23 |

- The maps are monotone, one for each output bucket, fitted on 47,382
  evaluated positions. So the gain is not in the size of the numbers, by
  phase or in the tail; it is in which position gets which number.
- Obsidian's net asked only with 23 pieces or fewer: -22 +/- 17, only with
  24 or more: -20 +/- 22 (500 games each, mapped), though the whole net made
  +13 +/- 20. Either the map or the change of evaluator inside one tree costs
  something, so small numbers in this kind of match are not to be trusted.
- After the trades the two outside nets predict results about equally well
  (see the screens below) and are 85 Elo apart in these games. What makes the
  difference is not known.
- Verdict: the mixed evaluation is adopted as an instrument.

### Parts of a search taken out alone and together (2026-12-22)

- Date: 2026-12-22. Alex's agent. Measurement only, as above.
- What and why: with our own net Reckless's search is worth +118 over ours,
  yet no single rule of ours is broken. Which of its parts carry that? The
  private build with 0.2.9's net on both sides, parts switched off, 20,000
  nodes a move, Hash 16, book v4. Plus means that the part helps.

  | Taken out | First round, about 36 games | Replayed, fresh openings | Games |
  |---|---|---|---|
  | Singular search | +81 [-8, +182] | **+112** [+87, +138] | 500 |
  | The shape of its reverse futility | +110 [+18, +219] | +1 [-27, +29] | 363 |
  | Correction tables by minor pieces and last moves | +86 [-3, +189] | 0 [-23, +23] | 500 |
  | Singular tests from depth 5 instead of 8 | +79 [-8, +176] | -4 [-33, +25] | 346 |
  | The limit of three moves in quiescence | +68 [-16, +162] | -17 [-40, +7] | 500 |
  | 23 parts at once, all but singular search | | **+92** [+68, +118] | 500 |
  | Of these: histories split by threats, check and capture, ordering terms, the correction tables | | **+46** [+23, +70] | 500 |
  | pruning: reverse futility, null move, ProbCut and hash cutoffs by node type, correction size as doubt | | **+43** [+18, +67] | 500 |
  | reductions, re-search depth, hindsight | | +12 [-13, +36] | 500 |
  | quiescence, repetition, optimism, singular tests from low depth | | +8 [-16, +31] | 500 |

- With the 23 parts out it still beats 0.2.9 by +53 [+28, +77] (500 games).
- Result: four of the five leaders of the first round were luck; among 24
  comparisons at +/- 100 there are always some. And most of the search's
  worth sits in parts that show nothing when tested alone at +/- 25. Our own
  habit of testing one part at a time, on a search tuned without the others,
  could only reject such parts.
- Verdict: adopted as a rule: a small first round only chooses what to
  replay; a new search is judged as a whole, and parts are removed in groups.

### Which part of the strongest other search is worth most inside ours (2026-12-23)

- Date: 2026-12-23. Alex's agent. Measurement only (project rules,
  `README.md`): the mixed builds are private, are in no branch, and nothing
  of them reaches the engine, its training or its tuning.
- What and why: with one network (`rv768-q`) on both sides Reckless's search
  beat ours (`tune/v3-A`) by 40.2 [20.0, 60.6] at 400,000 nodes a move. Whole
  groups of rules were exchanged in our search, by random halves of the groups
  against the other halves and then alone. Book v4, both colours, one thread,
  95% margins. With all groups exchanged the build is level with the original
  (-4.6 [-19.9, +10.6], 600 games, 100,000 nodes).
- **How nodes are counted.** We count a node where a search starts, Reckless
  where a move is made. Our search counted its way beats itself counted ours
  by +21.6 [+10.7, +32.5] at 100,000 nodes (1,000 games) and +19.7 [+7.6,
  +31.9] at 400,000 (600). So matches at equal nodes against engines that
  count moves were too hard on us, the entries above included. Matches between
  our own builds are not touched. Everything below is counted by moves made.
- The gap is real: +33.7 [+19.9, +47.6] at 400,000 nodes (600 games). For the
  same number of moves the exchanged search needs 1.00 to 1.02 times our time.

  | In our search, against ours, 400,000 nodes | Games | Elo |
  |---|---|---|
  | seven parts: both futility rules, move tables, all reductions, singular, corrections, quiescence | 600 | **+30.2 [+17.3, +43.1]** |
  | four parts: both futility rules, move tables, the main reductions | 600 | +9.8 [-3.2, +22.9] |
  | reductions alone | 800 | +12.2 [+1.5, +22.9] |
  | singular search and reductions | 800 | +6.1 [-4.8, +17.0] |
  | singular search alone | 800 | **-14.3 [-25.7, -3.0]** |
  | singular search alone, 1,600,000 nodes | 200 | -1.7 [-17.4, +13.9] |
  | all rules that leave moves out, alone | 600 | +6.9 [-6.6, +20.6] |

  | Averaged over mixed searches, 400,000 nodes, 1,288 games, +/- 10 | Elo |
  |---|---|
  | move tables | +20.9 |
  | futility for quiet moves | +16.5 |
  | reverse futility | +14.6 |
  | corrections, quiescence, singular, reductions | +8.0, +7.2, +5.6, +4.6 |
  | root window and scores | -2.7 |
  | other rules that leave moves out | -7.0 |
  | null move, razoring, hash cuts | -14.3 |
  | ProbCut | -16.7 |

  With the four parts in place on both sides (2,976 games, +/- 5.6): singular
  +11.2, corrections +9.6, quiescence +3.8, the small reduction rules +1.8.
- Result: no single part carries the gap. Seven together carry about all of
  it, while null move, razoring, ProbCut, hash cuts, the history rule, the
  move count, exchange limits and the root window can stay ours.
- **An interplay shown in games:** singular search loses alone and gains beside
  the four, 25.5 +/- 12.7 apart. Which of the four it needs is not known;
  beside reductions alone it reads -6 +/- 15.
- Not shown: that any part grows with depth.
- What misled us: single parts at 100,000 nodes (the rules that leave moves out
  +23 there, +6.9 at 400,000 in our search); sums of averaged effects (+57 for
  four parts that together made +9.8); how often a rule is wrong (our history
  rule looked wasteful by count and is worth +11.0 +/- 5.3 in games); and a match
  read halfway (singular and reductions stood at +18.7 after 464 games).
- Verdict: a measurement. A new idea for lone moves is not to be judged in
  today's search alone, and a new search is judged as a whole.

### The ruler beside the top five, and what it cannot see (2026-12-22)

- Date: 2026-12-22. Alex's agent. Measurement only: reference Stockfish 17.1.
- Two sets: the 5,129 positions of "A ruler", and 1,293 new ones from our own
  clock games (reference 5M nodes; 1M after each chosen move). Error of the
  score in winning chances (%), each engine at its own best scale, new set,
  1,119 positions within 400 cp; and winning chances lost by the move:

  | | Score, depth 1 | 1k | 10k | 100k | 1M | Move, 10k | 100k | 1M |
  |---|---|---|---|---|---|---|---|---|
  | 0.2.9 | 5.04 | 4.39 | 3.53 | 2.76 | 2.02 | 1.16 | 0.71 | 0.49 |
  | PlentyChess | 5.11 | 3.39 | 2.66 | 1.99 | 1.46 | 1.08 | 0.54 | 0.31 |
  | Reckless | 5.58 | 4.04 | 2.53 | 1.81 | 1.29 | 1.01 | 0.55 | 0.34 |
  | Viridithas | 3.82 | 3.22 | 2.57 | 1.93 | 1.47 | 0.93 | 0.48 | 0.36 |
  | Obsidian | 5.16 | 3.94 | 2.91 | 2.12 | 1.52 | 1.04 | 0.58 | 0.34 |
  | Stormphrax | 5.73 | 3.42 | 2.65 | 2.21 | 1.81 | 1.05 | 0.63 | 0.39 |

  Paired margins to 0.2.9 are about 0.2 at 10k and 0.1 at 1M.
  To choose moves as good as theirs at 10,000 nodes 0.2.9 needs 1.6 to 3.0
  times the nodes. At 1M nodes the five gain 0.20 +/- 0.10 on us where the
  best move is quiet and 0.07 +/- 0.06 where it is a capture.
- What it cannot see, or shows wrongly:
  - **Between nets of ours it does not follow strength.** 0.2.9, the revived
    net (+10.3), `rv768-n` (+8.2) and `rv768-q` (+17.9) read 4.924, 4.911,
    4.925 and 4.900 at depth 1, 4.533, 4.630, 4.634 and 4.634 at 1,000 nodes,
    3.667, 3.624, 3.730 and 3.562 at 10,000. On 2026-12-18 it had ordered five
    nets that lay further apart.
  - Obsidian's net in our search reads 0.45 +/- 0.10 better at 10,000 nodes
    and wins 13 +/- 20 in games.
  - **Last finished against running score.** At a node limit we print the
    last finished iteration, on average 74% of the nodes; Reckless and
    Stormphrax often print the running one. By its running score 0.2.9 reads
    3.42 instead of 3.67 at 10,000 nodes. PlentyChess prints as we do, and
    against it the gap stays (0.73 +/- 0.11, first set).
  - The reference has a taste of its own: with 0.2.9's own 3M-node score as
    reference the gaps at 10,000 nodes shrink to 0.12 to 0.49.
  - About 45 switches and constants of our search, one at a time at 10,000
    nodes: nothing lowers the error by more than 0.15, and any small change
    moves it by 0.075.
- Verdict: for large gaps between engines, not for choosing between builds of
  ours. Scripts and tables: Nimue `~/ruler/`, `~/top5ruler/`.

### Screens without games: which of them order our own nets (2026-12-22)

- Date: 2026-12-22. Alex's agent. The outside games and nets are measurement
  only; no result or position of them reaches training.
- What and why: a match of 4,000 games decides between nets, but says nothing
  about why. Each screen was first asked to put nets of ours with known
  matches in order. Differences to 0.2.9; squared error x1e-5 unless noted.
- **Results of neutral games**: static error against the result of 1,496
  games among PlentyChess, Viridithas and Stormphrax (40,000 nodes a move, 12
  quiet positions each). Over 14 of our nets the rank correlation with their
  matches is -0.94, but three clusters make it: without threats +310 to +390,
  those with their last stage +245 to +260, threats and stage about 0. Inside
  a cluster it is blind (0.2.8 -9, 0.2.9 0). Reckless's net -527 +/- 120 (7.5%
  less error; 24 or more pieces -220 +/- 205, 13 to 23 -825 +/- 204, 12 or
  fewer -622 +/- 153). Our labellers read -1136 to -1205 and our 7,000-node
  search -1186 (first 721 games).
  On the gauntlet's own games it ranks an older net above its stronger
  successor: a net looks bad on games it steered itself.
- **Distance to our labeller's target**: squared distance in winning chances
  on 126,045 held-out records of our own v027 and v028 games, against the
  labeller `labc`, each net at its own best scale per output bucket. 0.2.9's
  level is 1596; pilot +200, `ft027b` +121,
  0.2.9's parent +117, 0.2.8 +15, `rv768-q` -23 +/- 18, Obsidian -10 +/- 30,
  **Reckless -147 +/- 28** (24 or more pieces -41 +/- 47, 13 to 23 -236 +/- 46,
  12 or fewer -191 +/- 50). It needs no outside data and is in the order of
  the matches; under about 25 it resolves nothing.
  - So in winning chances a net of our width that never saw our games is 9%
    nearer to our own target than the student trained on it. On records the
    student was trained on the lead is 74 +/- 37 instead of 147 +/- 28.
  - **The conclusion changed the same day.** We first read this as a student
    that takes up its target badly. But the trainer does not minimise that
    distance: it compares on a flattened scale (the teacher's log-odds times
    0.271), where decided positions count for much more. Measured on 129,996
    held-out records in both units, Reckless's net against `rv768-q`: 6.2
    +/- 1.3% nearer in winning chances, **17.8 +/- 1.8% farther in the
    trainer's own units**. So our student fits what it is asked for better
    than the outside net does, and the difference lies in the scale of the
    loss, not in a failure to learn. Give the unit with any distance between
    nets.
  - Not the reason: width (without threats 768 +223, 1024 +193), king buckets
    (16 instead of 8: +1), wider threat rows (-13 +/- 18).
  - Not shown: that closing this distance wins games. Obsidian's net is
    better than ours after the trades on both screens and lost there in a
    mixed evaluation (previous entry but one).
- **Sibling moves**: 544 families of positions from inside our search tree, up
  to 12 quiet children each that lose nothing, a deep score for each. Reckless's
  net ranks inside a family 4.3 +/- 3.8% worse than ours and misjudges the
  family's level 11.5 +/- 9.7% more. A first look had shown our evaluation
  scattering more over one quiet move (90 against 64); that was hanging pieces
  and large scores (4.92 against 4.69 without them). The yardstick fails its
  own check: 0.2.9 and its parent, about 50 Elo apart, differ by 0.2%. A loss
  on differences between neighbours has no support from this.
- **Quiet positions against a deep score** (6,800, squared error): `rv768-q`
  -1.3 +/- 2.1%, revived net -2.3 +/- 2.0, `rv768-n` -3.0 +/- 3.8, Reckless -7.7
  +/- 4.3. Not the order of the games; it sees 5%, not 2%.
- **Wrong side of the bound**: 12,000 decisions from inside our search, driven
  in thirds by our net, Reckless's and Obsidian's. Against our own
  100,000-node search 0.2.9's net puts the node on the wrong side of the bound
  it was asked against in 25.4% (quiescence), 16.3% (depth 1 to 3) and 18.5%
  (deeper). Reckless's is +0.1 +/- 1.4, +1.2 +/- 0.9 and +3.1 +/- 2.4 points
  worse, Obsidian's +1.8 +/- 1.3, +3.4 +/- 0.9 and +5.3 +/- 2.4; with an
  outside search as the truth Reckless's is level with ours. So this does not
  explain its gain in games either.
- Verdict: the first two are kept as coarse screens; matches decide. Scripts:
  Nimue `~/jackpot/oracle/`.

### Why 0.2.9 loses to the top five: 3,600 gauntlet games (2026-12-22)

- Date: 2026-12-22. Alex's agent. Measurement only: the games of the
  `SET=top` gauntlets of 0.2.9 (117 / 1116 / 567 in 1,800 games, -89) and, as
  the repeat, of 0.2.8 (1,800 more).
- Method: Stockfish 17.1 on every position at 25,000 to 50,000 nodes, and on
  5,000 moves picked at random at 1M nodes, since the first is noisy: of 240
  mistakes it showed, 31 held at 2M nodes. E is the expected score; margins
  resampled by opening.
- Result:
  - Random moves, 15 or more men, game open: we play the reference's move in
    68.6%, they in 74.4%. We lose 0.03 to 0.12 E on 7.4% of moves, they on
    4.5%: about 2.5 against 1.5 a game. Larger mistakes 0.40% against 0.28%,
    not significant. Together 0.069 [0.028, 0.110] of the 0.125 points a game
    we lose, about 50 Elo [20, 78].
  - The excess is clear with 25 or more men (+0.0030 a move [0.0014,
    0.0047]), unproven with 15 to 24 (+0.0009 [-0.0006, 0.0026]), and with 14
    or fewer there is none.
  - Our score, each side's scale fitted, predicts the results worse: squared
    error +0.0019 [0.0010, 0.0030] with 25 or more men, +0.0037 [0.0028,
    0.0045] with 15 to 24.
  - More nodes alone do not repair it: of the 31 confirmed mistakes 0.2.9 is
    still wrong on 65% at 2M nodes and 45% at 16M.
  - Conversion: from +1.5 we keep 0.840 of the points, they 0.980, but a model
    with one constant difference in strength leaves 2.4 Elo for it (0.2.8:
    3.8).
  - Clock: 45 s on moves 1 to 20 against their 51 s; drawn games end with
    11.3 s left against 4.0 s.
- Nothing found: closed centres, pawn storms, opposite castling, bishop
  against knight, bishop pair, opposite bishops, passed pawns, captures as the
  best move (margins 10 to 25%).
- Not settled: these losses come with full boards, while the mixed evaluation
  puts the network's deficit at 13 to 23 pieces. One is whole engines on the
  clock, the other the network alone at 20,000 nodes.
- Verdict: a diagnosis: no single hole. Scripts and tables:
  `data/strength/20261222-top5/` (local).

### Stopping a match once it is decided

- Date: 2026-12-23.
- What and why: every match played its fixed 2,000 or 4,000 games although
  most were decided long before. The finished pairs of all shards are added
  up while the match runs; it ends when the normalised pentanomial LLR leaves
  (-2.94, 2.94), not before 400 pairs, and its planned length is the cap. At
  the cap the old rule holds: accepted if the 95% margin clears zero.
- Measured, our own history: 62 matches, 181,090 games, replayed with the
  games' own end times and a look every two minutes, games under way counted
  as played.

  | Bounds | Games needed | Saved | Verdicts that differ from the full match |
  |---|---|---|---|
  | `0 20` | 93,643 | 48% | 2 (`two-q50`, `w1024-180`: accepted, full match +5.6 with zero just inside its margin) |
  | `0 15` | 120,371 | 34% | 1 (`two-q50`) |
  | `0 10` | 140,739 | 22% | 0 |

- Measured, simulation: 10,000 matches for each true value, pairs drawn from
  our own pentanomials; share accepted and mean games.

  | True Elo | 4,000 games, no stop | `0 20`, at most 4,000 | `0 10`, at most 8,000 |
  |---|---|---|---|
  | -5 | 0.0%, 4,000 | 0.1%, 1,099 | 0.0%, 2,447 |
  | 0 | 2.5%, 4,000 | 4.3%, 1,834 | 3.9%, 5,473 |
  | +2.5 | 16.1%, 4,000 | 18.9%, 2,366 | 31.8%, 6,514 |
  | +5 | 48.3%, 4,000 | 50.4%, 2,571 | 79.3%, 5,259 |
  | +7.5 | 82.5%, 4,000 | 81.8%, 2,257 | 98.6%, 3,430 |
  | +10 | 96.8%, 4,000 | 96.1%, 1,724 | 100.0%, 2,367 |

  With 60 of our matches as the truth, `0 20` takes 1,657 games a match and
  misses as many gains of 3 to 8 Elo as 4,000 games do (48.0 against 49.8%);
  `0 10` with twice the cap takes 3,713 and misses 23.5%. Five planned looks
  (O'Brien and Fleming's bounds, with a stop for hopeless matches) took 2,204.
- The estimate of a stopped match leans towards its verdict: a true -5 reads
  -6.2 on average, without the 400 pairs -7.5. `gha_match.py` prints a second
  value with the lean taken out (-5.0 in the same matches).
- Verdict: adopted: `0 20` for networks, `0 10` with up to 8,000 games for
  search changes. A change accepted this way plays 60+0.6 in full before it
  enters `main`. Not for release matches, gauntlets, SPSA, or any number we
  publish.
- Code: `scripts/gha_match.py watch` and `tally`, `.github/workflows/match.yml`.

### Which clock separates two of our builds best

- Date: 2026-12-23.
- What and why: information in a game goes with the square of nElo, so a
  longer clock pays only if it raises nElo by more than the root of its cost.
- Measured: a game at 60+0.6 takes 6.1 times one at 10+0.1 (297 against 49
  seconds on the free runners), so nElo would have to be 2.47 times as large.
  Nine changes measured at both clocks:

  | Change | nElo at 10+0.1 | nElo at 60+0.6 |
  |---|---|---|
  | half the speed (book v3) | -167 +/- 28 | -134 +/- 28 |
  | 0.2.6's network over 0.2.5's | +58 +/- 15 | +57 +/- 15 |
  | `qs768kb4` | +22 +/- 15 | +18 +/- 14 |
  | `qs1024kb4` | +8 +/- 15 | +19 +/- 15 |
  | `rv` (dead products revived) | +22 +/- 11 | +3 +/- 20 |
  | `v2b`, first version | +16 +/- 11 | +26 +/- 18 |
  | the new search (at 10+0.1 the sum of two matches) | +68 +/- 15 | +73 +/- 15 |
  | `asp-raise` | +8 +/- 11 | -2 +/- 9 |
  | `s029` constants | +1 +/- 11 | -2 +/- 15 |

- Result: ratio 0.92 [0.78, 1.09] over all, nets 0.93 [0.66, 1.29], search
  1.10 [0.82, 1.50]. An hour of processor time says 5 to 10 times as much at
  10+0.1 as at 60+0.6.
- What cannot be concluded: nothing on 20+0.2, which we have never played (it
  would need 1.4 times the nElo); whether a single small change turns its sign
  with the clock (margins of 10 to 20 nElo hide that); hash size, never varied
  alone. Speed is worth less at long clocks, so a slower, better network still
  needs the long one.
- Verdict: 10+0.1 decides, 60+0.6 confirms what is about to enter `main`.

### The node clock charges a node with few men too much (2026-12-26)

- Date: 2026-12-26. Alex's agent (ChessExpert). Counted in our own match `rules/four-lean-a`, 60+0.6 on the real
  clock, 134,474 moves of the base.
- What and why: the node clock has one price for every node, but a board with few men is searched faster. Do our
  matches give endings too little thought?

  | Men | 2-5 | 6-9 | 10-13 | 14-17 | 18-21 | 22-25 | 26-29 | 30-32 |
  |---|---|---|---|---|---|---|---|---|
  | Speed, 1 = the mean | 1.95 | 1.45 | 1.23 | 1.11 | 1.03 | 0.93 | 0.87 | 0.85 |
  | Doublings of nodes the real clock gives more | +0.96 | +0.54 | +0.29 | +0.14 | +0.04 | -0.10 | -0.21 | -0.23 |
  | Share of the moves | 2% | 16% | 18% | 14% | 12% | 12% | 13% | 13% |

  The same on seven kinds of processor, within about 5% from 6 men on. Queens change little.
- **No closed decision turns by it.** Weighed by where the points fall it is -0.04 doublings over the whole game
  and +0.23 for boards up to 17 men. A rule's worth moves by about 1.9 Elo over the 1.6 doublings from 20+0.2 to
  60+0.6, so a rule that acts only with few men moves by about 0.3 Elo, any other by less than 0.1 [reckoned, not
  played]. Of the closed rules for few men only `f_e_exchange`, `f_v3_few_men`, `f_w_minors` and `f_s_race` (+0.1 to
  -0.4) stand near enough to zero to change their sign, and are worth nothing either way.
- What was judged further from the truth: rules for endings at 30,000 fixed nodes, about six doublings short
  of 60+0.6.
- The cure, if anybody touches the node clock: eight prices by the men on the board where the search began. It
  stays repeatable, and the spread of a move's true price falls from 0.30 to 0.17 doublings.
- One place did go wrong: the generator's chances for a start from a leaf were meant as shares of nodes and are shares of
  time. By nodes 0.48, 0.66 and 1 (up to 13, 14 to 20, more men) in place of 0.33, 0.50 and 1. Starts in endings
  are a third too rare in the newest rows. Two numbers at the next build.
- Verdict: noted, not changed.

### The five strongest at two clocks

- Date: 2026-12-24. Alex's agent. Measurement only (project rules,
  `README.md`).
- What and why: with one network on both sides another search led ours by 10
  Elo at 100,000 nodes a move and by 34 at 400,000. All our tunes were played
  at 10+0.1. Do we lose ground as both sides think longer?
- 400,000 nodes a move are not long thinking: a game there takes 1.24 times one
  at 10+0.1, so a mean move at 10+0.1 is about 325,000 nodes [inferred from
  games an hour] and one at 60+0.6 about 2,000,000.
- Measured: `next/0.3.1-b` `1a0667a` and v0.3.0 against PlentyChess 8.0.0,
  Reckless 0.9.0, Viridithas 20.0.0, Obsidian 16.0 and Stormphrax 8.0.0, real
  clock, Hash 64, the same 180 openings at both clocks, 3,600 games at each
  (runs 51568977433 and 51508350025), no time losses. At 10+0.1 every engine
  had a sixth of its move overhead (`--overhead 16.7`): two of them keep 100 ms,
  the whole increment. Viridithas has no such option.

  | | 10+0.1 | 60+0.6 | Lost, Elo |
  |---|---|---|---|
  | both builds, all five | 45.8% | 43.9% | 13.5 [6.4, 21.1] |
  | `1a0667a` | 46.6% | 43.9% | 19.3 [9.5, 29.6] |
  | v0.3.0 | 44.9% | 43.9% | 7.6 [-1.2, 18.0] |
  | Stormphrax | 55.1% | 49.2% | 41.6 [25.6, 56.6] |
  | Viridithas | 46.7% | 44.0% | 19.0 [1.5, 34.2] |
  | PlentyChess | 43.1% | 41.7% | 9.4 [-5.0, 23.7] |
  | Obsidian | 46.8% | 45.5% | 9.2 [-7.8, 26.3] |
  | Reckless | 37.3% | 39.0% | -12.8 [-30.1, 5.6] |

- Result: we do fall back.
- **The falling price of speed explains it.** We search 1.5 to 1.9 times as many
  nodes in the same processor time as four of them and 0.8 times Obsidian's
  (AVX2, loaded machine, 9 positions): half a doubling on average. That buys
  about 48 Elo at 10+0.1, 34 at 60+0.6 and 15 at 180+1.8 (record "The price of
  speed at three clocks", on this book 97 a doubling at 10+0.1), so 15 +/- 9 go
  on the way. No fault of our constants is needed; up to about 10 Elo of one
  cannot be excluded. By opponent the loss does not follow the speed.
- `1a0667a` leads v0.3.0 by 11.9 [0.8, 21.8] at 10+0.1 and by 0.2 [-8.6, 8.6] at
  60+0.6; the difference, 11.7 [-1.4, 24.2], is not proven. Six changes of ours
  played at both clocks came out lower at the long one, all of them chosen at
  the short one or tried there first.
- Verdict: a measurement. A speed-up is worth less on the lists than at 10+0.1,
  a better network nearly as much. What is chosen at a short clock needs 60+0.6.
- Code: `scripts/gha_gauntlet.py --overhead`; the tables on Nimue,
  `~/longtune/clocks.py` and `inter.py`.

### A wider network at long clocks, reckoned

- Date: 2026-12-24. Alex's agent. No new games.
- Question: speed is worth less at long clocks. Is a slower, wider network then
  better there, though it loses at 10+0.1?
- From: 1,536 wide against 768 lost 23.4 +/- 11.1 and 20.2 +/- 11.3 (both
  stopped early, together about 20 +/- 8) at 0.80 of the speed. On book v4 half
  speed costs 115 +/- 11, so at equal nodes the width was worth +16 [+7, +25],
  not nothing. Gains of evaluation keep nine tenths of their nElo at 60+0.6.

  | Against 1,024 | 10+0.1 | 60+0.6 | 180+1.8 |
  |---|---|---|---|
  | 1,536 wide | -12 [-17, -7] | -7 [-13, 0] | +1 [-4, +9] |
  | 2,048 wide, the gain per doubling unbroken | -20 [-28, -12] | -11 [-22, 0] | +2 [-7, +15] |
  | 2,048 wide, slower and with a fading gain | -43 | -28 | -7 |

- Verdict: rejected without a training run. The wide net gains with the clock but
  ends level.
- To extend: 1,536 has to gain 15 Elo over 1,024 at equal nodes to be level at
  60+0.6, against about 9 expected. 213 of 768 products of the 1,536 net were
  dead; living units and all rows might do it.
- Code: Nimue `~/longtune/width.py`.

### Cheaper pairs: book, adjudication, a pool of bases

- Date: 2026-12-23.
- Measured on 62,129 pairs at 10+0.1 between builds less than 20 Elo apart:
  42.1% are decided, in 28.7% both games are drawn, in 29.2% each side wins
  once, so the opening decided. 17,283 pairs at 60+0.6: 36.4, 30.7 and 32.9%.
- Book: by the first score of the game, leads of 75 to 90 cp decide the most
  pairs (48.6%), under 30 cp or over 135 cp less than 30%. Keeping leads of
  45 to 105 cp (72% of the pairs) would raise the decided share to 45.4%
  (about 8% fewer games) and at 60+0.6 to 41.0% (about 13%) [inference from
  the share, not played]. What single openings do hardly repeats (split-half
  correlation 0.15), so choosing them one by one gains nothing more.
- Adjudication, replayed from the scores in the games: resigning at 300 cp for
  four moves instead of 600 for three saves 5% of the time and changes 0.1% more
  results; 400 for three saves 3%. Earlier draws save 1.5% or less.
- Several bases: measured through a third build, one change takes four times
  the games of a direct match for the same margin, and with the base's own
  match already known still as many as a direct one [arithmetic].
- Verdict: nothing changed: both gains together are a seventh, and a new book
  breaks the comparison with every earlier match. For the next book: leads of
  45 to 105 cp.

### Nodes until a build settles on the right move, as a measure without games

- Date: 2026-12-24. Alex's agent.
- What and why: depth and the value of the moves chosen had both failed to say
  which of two of our searches is stronger. A doubling of the nodes is worth a
  known number of Elo, so a measure in nodes would come with its own scale.
- Measured: 214 positions of our own games where our move at 100,000, 400,000,
  1,600,000 and 6,400,000 nodes was not always the same and the moves lie at
  least 12 cp apart; right is a move within 4 cp of the best by our own searches
  of 12,000,000 nodes after each. Every build thinks from empty tables for
  3,200,000 nodes; it has settled where its move is right from there to the end.
- The lines written before the run: meaningless changes within 0.15 doublings of
  one another, and the build of "A second result for each position in the hash
  table", which won nothing in 2,000 games, not more than 0.10 sooner.
- Result: both fail. Three meaningless changes (an ordering bonus of 2,900 for
  2,883, one of 9,060 for 9,042, a margin of 169 for 168) and the base lie
  between -0.18 and +0.25 doublings, each +/- 0.3; the build stands at +0.23 +/-
  0.33 and is right at the end in 59.3% against 56.1%.
- With what came before: neither depth (+0.67 ply, no Elo), nor the value of the
  moves in centipawns ("Reverse futility that asks less lead"), nor settling
  time tells our searches apart at the size of our gains. Games do.
- Limits: 214 positions; ten times as many would bring the margin to about 0.1,
  but judging these took two hours of eight shared threads. The positions were
  chosen by the base's own doubts.
- Verdict: rejected as a measure.
- Code: `scripts/solve.py` on `exp/long-think-count`.

### An exam for searches: short ones judged by deep ones

- Date: 2026-12-24. Alex's agent.
- What and why: `search/v5b` had lowered the error of searches of 100 to 3,000
  nodes by a quarter and won at 50,000 nodes a move. If such an error orders our
  searches as games do, rules can be chosen and tuned without games.
- Measured: 3,689 positions of our own play, each searched from empty tables; the
  score at 65,536 nodes and every doubling up to 400,000 against a judge, squared
  error in percent of winning chance, new against base. No other engine.
- **Known matches.** Judge: up to three older builds at 2,000,000 nodes, never one of
  the two, nor a parent or child. The exam's errors are one standard error, about 3%:

  | New against base | Games, Elo | Exam (less is better) |
  |---|---|---|
  | `exp/v4-own-A` | -76.5 +/- 5.5 | +19.7% |
  | `v2a` without depth limits | -50.8 [-79.5, -22.8] | +11.9% |
  | seven rules out | -15.3 +/- 4.9 | +8.9% |
  | `test/plain-evidence-1` | -9.0 +/- 5.0 | -1.0% |
  | third tune | +5.2 +/- 4.9 | -0.8% |
  | fourth tune | +5.8 +/- 4.7 | +2.3% |
  | "Depth where it counts" | +11.6 +/- 4.9 | +4.8% |
  | `f_upset` | +7.2 +/- 5.5 | -10.8% |
  | `search/v5b` | +14.5 +/- 12.4 at 50,000 nodes | +0.5% |
  | `search/v2a` | +28.7 +/- 19.4 at 100,000 nodes | -11.7% |
  | new search over the old | +31.0 +/- 6.5 at 0.85 of its speed | -16.6% |
  | `v2b-next` | +66.8 +/- 17.0 at 100,000 nodes | -23.4% |

  Correlation 0.90 (0.87 to 0.93 with any one left out) with the games put at equal
  nodes, 8 of 12 signs right where 10 had been asked for beforehand. "Depth where it
  counts" is a miss.
- **The proof, sealed before the games were read:** all 168 switches of `rules/all`
  drawn at random (on with 3/8, as in the games), 1,479,468 searches of 131,072 nodes,
  error 0.5% a switch. Against 11,620 pairs of games at 20+0.2:

  | | Correlation | By rank | Its best thirty in the games |
  |---|---|---|---|
  | asked for | | above 0.153 | clearly above zero |
  | exam as sealed | 0.09 | 0.16 | -9.9 +/- 7.1 |
  | price of the moves chosen, same draws | 0.21 | 0.22 | -10.2 +/- 7.4 |
  | exam with the better judge, read after the games | 0.11 | 0.17 | -18.0 +/- 7.1 |

  (Errors of the sums: one standard error.) Two disjoint halves of the positions agree
  at 0.86, two halves of the games at 0.48: there was something to find on both sides,
  and it is not the same thing. `f_s_low`, the largest loser of the games (-11.3 +/- 2.4),
  reads -1.0% in the exam; `f_p_closest` (-6.8 +/- 2.4) is among its best.
- What misled us on the way:
  - Few nodes. `exp/v4-own-A` looks level below 16,000 nodes; its harm shows from
    65,000 on. The correlation over the matches known by then rose from 0.45 at 2,000 nodes to 0.95 at 131,000.
  - A judge that is one of the two. Main at 1,000,000 nodes calls `search/v5b` 31% worse
    than main at 262,000 and more; neutral judges call it level.
  - A judge that is too shallow. Beside older builds at 400,000 nodes main reads worse at 5,000,000 nodes
    (17.9) than at 400,000 (10.5). Beside the judges at 2,000,000 it reads 15.7 and 11.1.
  - A correlation over few, large differences. 0.96 over twelve matches (with the first judge) said nothing
    about rules of 1 to 4 Elo.
- Price: one run of a pair is good to about 7 to 9 Elo (one standard error). 95% of the
  noise is chance: runs after another short search (`--chance`) help as much as new
  positions.
- Reading: which part fails is not known. Untested suspects: empty tables, where a
  game carries them from move to move; 131,072 nodes against about 650,000 in these
  games; and scores where the games ask for moves.
- Verdict: rejected for choosing and tuning rules; kept as a gate against large
  damage. The planned tuning of 66 constants by it was not started.
- Code: `scripts/exam.py`.

### One board is no test: warm tables, several sets of constants, and the last release beside it (2026-12-26)

- Date: 2026-12-26. Alex's agent (ChessExpert); the fault and its mend are Damián's side's (NullAuthor).
- What happened: `8/8/p1p5/1p5p/1P5p/8/PPP2K1p/4R1rk w - - 0 1` is a win by zugzwang. The candidate for 0.3.3 did not
  see it, though our check before a release had passed it for days: from an empty table it is seen at one hash size and not at
  the next.
- **The same board read three times wrongly.** From empty tables: passed. From warm tables, with candidates only
  beside each other: chance. With twelve sets of constants and too strict a line (four pawns, which is nearly the
  mate itself): a lottery. Only 0.3.2 beside it showed a loss.
- The test that told: 24 small searches beforehand, Hash 64, 5 million nodes, one thread; "seen" is a last score of one pawn or
  more. Twelve sets, in each twelve constants drawn by lot and moved by one step of the tuner:

  | | Own constants, of 24 | The twelve sets, of 24 each | Left and right exchanged (4 sets) | Colours exchanged (4 sets) |
  |---|---|---|---|---|
  | 0.3.2 | 24 | 23 to 24 | 24 | 24 |
  | the candidate (`311381f`) | 0 | 0 to 13 | 5 to 12 | 17 to 20 |
  | the same with the mend (`7853e39`) | **24** | **24** | 24 | 24 |

  With the colours exchanged and its own constants alone the faulty build sees the win 20 times of 24.
- The mate itself, four pawns and more, is a lottery in the old version as well (1 to 14 of 24).
- **Looked for more of the kind and found none:** 960 level boards with 5 to 16 men out of decided games, 1 million
  nodes, warm tables. On none does one of the three builds see two pawns where another says zero.
- The mend: a side that still has a pawn move may be in a squeeze after all, if its king is shut in and its one piece is
  tied to it, so its null-move cut is checked there too. It was not played apart.
- Verdict: a measurement. For a single position: all three, or it proves nothing.
- It says nothing about Elo, nor about other kinds of squeeze.

### What more nodes change in our moves

- Date: 2026-12-24. Alex's agent. Build `next/0.3.1-trial` `753ecf4`.
- What and why: gains of ours fade with the nodes. How much does thinking longer
  still change, and for the better?
- Measured: 853 positions of our own games within 600 cp, tables carried over
  from move to move, Hash 64. Where the budgets chose different moves, each move
  was judged by our own search of 12,000,000 nodes from empty tables.

  | Nodes a move | Move changed | Better by over 5 cp | Within 5 cp | Worse | Gain a move, cp | Winning chances |
  |---|---|---|---|---|---|---|
  | 100,000 to 400,000 | 30.9% | 45% | 33% | 22% | +2.24 +/- 1.30 | +0.51 +/- 0.23% |
  | 400,000 to 1,600,000 | 27.5% | 42% | 32% | 26% | +2.11 +/- 1.22 | +0.29 +/- 0.17% |
  | 1,600,000 to 6,400,000 | 23.1% | 37% | 38% | 25% | -0.10 +/- 1.17 | +0.12 +/- 0.10% |

- Printed depth over the same steps (891 positions of the same games): 15.0,
  19.7, 24.6, 30.0. The mean ply where quiescence begins: 12.5, 15.5, 18.4,
  21.1, so the lines grow by 57% of what the depth promises.
- Reading: four times the nodes change the move in a quarter to a third of the
  positions, and about a quarter of these changes are for the worse at each step.
- Limits: the judge is our own search and has only twice the nodes of the
  largest budget, so the last row is the least certain. Five of the 402
  positions with different moves were not judged and count as no gain.
- Verdict: a measurement.
- Code: `exp/long-think-count` (`think`, `judge`).

### Where the last 41 Elo to the top five sit (2026-12-24)

- Date: 2026-12-24. Alex's agent. Measurement only: outside engines and the
  judge (Stockfish 19) touch nothing of the engine, its data or its tuning.
- What and why: the candidate `1a0667a` and 0.3.0 played 1,800 games each at
  60+0.6 against PlentyChess 8.0.0, Reckless 0.9.0, Viridithas 20.0.0,
  Obsidian 16.0 and Stormphrax 8.0.0 and scored 43.9% each. What would have
  saved the lost points?
- Method: all plies judged at 25,000 nodes; 3,000 plies drawn by difficulty
  with known weights, judged at 4M nodes; 695 of them, with every mistake of
  0.05 points or more, searched again up to 64 times the game's nodes and
  judged at 10M. The opponents' own engines were run on their mistakes alike.
- Measured: we lose 0.058 [0.050, 0.066] points a game more than they do, 57%
  of it with 25 men or more. Extra mistakes of 0.05 or more a game, ours minus
  theirs, by when a new search holds:

  | | ours / theirs | extra a game | about Elo |
  |---|---|---|---|
  | at once | 8 / 5 | +0.03 [-0.03, +0.09] | 3 |
  | 2 to 4 times the nodes | 10 / 4 | +0.07 [0.00, +0.15] | 4 |
  | 16 to 64 times | 22 / 18 | +0.06 [-0.06, +0.18] | 6 |
  | not at 64 times | 31 / 7 | +0.26 [+0.14, +0.40] | 20 |

  Smaller losses make up the other 8. The table leaves out the plies a quick
  screen calls easy, a choice made after seeing that two opponent moves there
  outweighed everything; the last line does not depend on it.
- Twice the nodes repair about 33 Elo [14, 53], four times 51 [30, 77].
- **The clock rule against fixed nodes:** with 1.09 times the nodes a run on
  the node clock loses 0.086 [0.037, 0.147] points a game and side less than
  one with a fixed count. A fixed-node match cannot show a change in how soon
  the search settles (inference, no match played on it).
- Mistakes that 64 times the nodes do not mend are often in locked positions
  (8 times [3.5, 13] their share). Whether network or search is to blame there
  could not be separated.
- Our own yardstick: the points a choice loses by our own 4M-node search. It
  follows the outside judge from 30,000 nodes to four times the budget, but
  sees only 5 of 13 mistakes of the last kind.
- Verdict: a diagnosis.

### Which gains grow with the search: the same pairs from 1,000 nodes to the clock (2026-12-25)

- Date: 2026-12-25. Alex's agents. Measurement only, networks of ours.
- What and why: a network can win by answers with less scatter, which a search
  averages out by itself, or by knowing something no search finds. The first
  kind should fade with more nodes and the second should not. So the same
  pairs were played at several sizes of search.
- Measured, fixed nodes a move, book v4, Hash 16, one thread. The last column
  is the node clock 10+0.1, about 200,000 nodes a move.

  | Pair | 1,000 | 3,000 | 10,000 | clock |
  |---|---|---|---|---|
  | `hl-m6` over `hl-base` (a teacher without noise) | **+91 +/- 14** | +97 +/- 15 | +96 +/- 17 | +61 +/- 6 |
  | `council-arm3` over `council-arm0` (a teacher that knows results better) | -1 +/- 11 | +1 +/- 12 | +12 +/- 13 | +2 +/- 7 |

  Games: 2,000, 1,400, 1,000, 4,000; 3,000, 2,000, 1,500, 2,000.
- Result: the gain from less scatter is a third smaller on the clock than at
  1,000 to 10,000 nodes, so a screen at few nodes flatters it. The second pair
  was forecast at -25 at 1,000 nodes; at -5 or more the idea was to count as
  dead for it. It is: no slope beyond the margins.
- What went with winning in 63 of our matches at the clock, read from the
  games (correlation with Elo over the matches):

  | Property of the stronger network's side | Correlation |
  |---|---|
  | wins more often after its own first +1.00 / saves more after -1.00 | 0.96 / 0.96: always both, so neither is a skill of its own |
  | its own search score tells the result better | 0.86 |
  | searches deeper | 0.67 |
  | its score jumps from move to move | -0.83 |
  | the worth of the move (answer with the other side to move) | 0.15 |
- Verdict: a measurement.
- Code: none in the repository. One engine holds both networks and asks the
  second in one class of nodes; with the same network twice its tree is the
  plain engine's, node for node.
- Trap: a match runner names the network files again before every game. A build
  that loads them each time without freeing the old one fills the memory
  within minutes on short games. The engine of today frees it; older commits
  do not. Give such a match a memory limit.
- To extend: `pp1024g8es` over `pp1024g8s` on the same ladder.

### The game ruler on 36 matches it had not seen (2026-12-26)

- Date: 2026-12-26. Alex's agent. Own networks and own games only.
- What and why: may the ruler of the record below stand in for a match? Its law
  has been fixed since 25 December, 13:13 CET. These are all matches between two
  single networks of one engine that ended after that, 700 to 4,000 games each.
  Some forecasts were written before the games, the others were worked out
  today with the unchanged law, so nothing is fitted to these matches.
- Measured, in Elo, matches weighed by their margins. "Trees" is the law from
  leaves of search trees with its weights from 91 older matches:

  | Ruler | Off, all 36 | Off, 35 within 25 | Correlation within 25 | Right side, 12 decided within 25 |
  |---|---|---|---|---|
  | always 0 | 14.4 | 7.4 | | |
  | trees: shared part and difference | 8.7 | 6.9 | 0.43 | 10 |
  | trees: cost of a wrong choice | 9.2 | 8.9 | 0.39 | 8 |
  | **game ruler** | **5.5** | **5.1** | **0.70** | **11** |
  | luck of the matches alone | | 3.7 | | |

- Some of them, foretold and played: `res-h7fate` -78 and -95; four pupils of
  the newest labels +10.9, +10.5, +9.8, +8.8 and +14.9, +17.7, +9.7, +13.2; the
  average of three last stages +0.2 and +0.8; `pp1024g8f` +2.6 and +1.0; the
  loss on differences -10.7 and -12.2. One clear miss: `t2s-o145s1` over
  `t2s-d145s1` +6.1 and -8.7 +/- 7.3. Different over repeated rows it saw too
  small: +7.7, +3.3, +3.7 and +7.8, +11.3, +16.2.
- **Its own error beyond the luck of the matches is about 3.5 Elo** (one standard
  error), so +/- 7. Many of the matches share a label or a control, so they are
  fewer than 36 separate proofs.
- **What it may do:** drop a network from -8 down (two cases, both lost
  clearly); order siblings before the games (of seven at +8 and more, six played
  above zero and none clearly below).
- **What it may not do:** adopt a network. Between -7 and +7 it says "close" and
  nothing about the side.
- Not tried: files with several networks, networks of different shape or speed,
  clocks longer than 10+0.1.
- Verdict: a measurement. A cheap gate against bad networks, no judge of good
  ones.

### The game ruler: a network's error in three parts, against 88 of our matches (2026-12-25)

- Date: 2026-12-25. Alex's agent. Own networks and own games only.
- What and why: the plain error against the results of our strong games orders
  our networks badly. A search mends what is wrong with one position and keeps
  what is wrong for a whole game. So the error was cut into parts that last
  and parts that pass.
- **The parts,** in winning chance, White's view, every network with its own
  curve by eight groups of men: the error of the mean over a whole game; the
  slow drift of the answers inside the game (running mean of 13 rows less that
  mean); the rest from row to row. 5.0M quiet positions of 26,000 pairs of
  games of MoruMori against itself at 10+0.1.
- **Fitted on 88 matches between networks of ours,** Elo for each unit
  (x1e-5) less error: mean +0.35, drift +0.91, rest **-0.14**. Whole families
  of networks held out:

  | Ruler | All, Elo off | Within 25 Elo | Correlation |
  |---|---|---|---|
  | no change | 18.3 | 9.6 | |
  | plain error, one weight for all | 14.8 | 11.4 | 0.62 |
  | mean and drift | 7.5 | 7.1 | 0.93 |
  | **all three** | **6.6** | **6.2** | **0.94** |
  | luck of the matches alone | 4.6 | 4.6 | |

  Of 35 matches beyond 10 Elo it has 34 on the right side. Windows of 9 and 13
  rows give the same, 25 rows 7.0. An earlier fit on a tenth of the rows, over
  91 pairs, stood at 6.8 with the results of played-out leaves added, those
  leaves alone at 10.3.
- What it explains: `o768` (rest +90, mean -90; played -30); arm 3 (mean +106,
  drift -23; said +10 +/- 10, played +2 +/- 7); output layers trained again on
  results, which gain 60 to 95 in the mean, pay 21 to 31 in drift, and won
  nothing.
- **The exam,** forecasts sealed before the results existed, margins 95%
  without the luck of the match:

  | Match | Said | Played |
  |---|---|---|
  | `pp1024g8eavgs` - `pp1024g8es` | +0.2 +/- 9.3 | +0.8 +/- 4.9 |
  | `res-h7new` - `res-h7sum` | +5.7 +/- 9.6 | +13.3 +/- 9.7, stopped early |
  | `council-arm1` - `council-arm4` | +1.5 +/- 9.5 | |
  | `rl-v81a` - `rl-v91a` | +8.1 +/- 9.7 | |
  | `rl-c09a` - `rl-c09b` | -32.5 +/- 10.0 | |
  | `rl-c10a` - `rl-c10b` | -21.4 +/- 10.0 | |
  | `rl-c11a` - `rl-c11b` | +5.9 +/- 9.9 | |
  | `rl-c12a` - `rl-c12b` | +71.8 +/- 10.1 | |
  | `rl-v14a` - `rl-v14b` | -18.9 +/- 9.8 | |
  | `res-h7eq` - `res-h7sum` | -9.4 +/- 9.5 | |
  | `res-h7ll` - `res-h7lh` | +2.1 +/- 9.6 | |
  | `res-h7wr` - `res-h7` | -1.6 +/- 9.6 | |
  | `hl-r2-1p` - `hl-lh1p` | +16.4 +/- 9.8 | |
- **Limits.** The form was chosen after some twenty had been looked at, so the
  exam decides, not the fit. It is good to about 10 Elo and cannot choose
  between close networks. It speaks for equal speed and the clock it was
  fitted on and cannot see how a lead changes with the nodes.
- **It is a ruler and no goal.** A mixture of our networks fitted to it alone
  promised +31 Elo and lost 31 +/- 14 units on played-out leaves. It reads
  match games, so nothing that trains or tunes may be fitted to it.
- Verdict: a measurement; in use beside the leaf ruler until its exam is read.
- Code: a script outside the repository.
- To extend: fill in the exam; then the same parts at 60+0.6.

### Can the same games tell more?

- Date: 2026-12-25. Alex's agent.
- What and why: 23,000 games give each switch of a factorial +/- 2.4 Elo, from wins, draws and
  losses alone. If the scores, the length or the use of the clock told as much again, every night
  would count double.
- Data: the first night's two stages (11,620 pairs at 20+0.2, 4,481 at 60+0.6; their files hold
  results, nodes and seconds, no scores, and the games were not kept), and 189,000 pairs of 155
  finished matches of ours with both sides' scores at every move. "x 1.2" means: worth 1.2 times as many
  games. Matches: slope of a reading on the true result of its match, squared, over its variance;
  errors from leaving out one match at a time. Factorial: one half of the pairs against the plain
  result of the other half.
- **The law behind it.** The expected result, read from both sides' scores, wanders like a fair
  game: the pieces of its way add up to 0.92 to 0.96 of the result's variance, and each stretch of the game
  carries about as much of the difference in strength as of the luck (1.0 to 1.4 times as much up
  to move 35, 0.3 to 0.8 after move 60). Then the result itself is nearly the best reading there
  is, and nothing seen on the way can add much.
- **Readings:**

  | Reading | 10+0.1 (98 matches) | 60+0.6 (30) | In the factorial, 20+0.2 | What misleads it |
  |---|---|---|---|---|
  | The way of the score, stretches weighed as measured | x 1.04 +/- 0.07 | x 1.06 +/- 0.07 | no scores kept | builds stand off their result by 0.5 to 0.8 Elo beyond chance |
  | Expected result at ply 80 instead of the result | x 0.98 +/- 0.07 | x 0.88 +/- 0.17 | | |
  | Small swings only (steps cut at 5 points of a hundred) | x 0.61 +/- 0.47 | x 0.67 +/- 0.17 | | |
  | Quick wins count more (result over the root of the plies) | x 1.28 +/- 0.29 | x 1.18 +/- 0.08 | | style: networks stand off by 3.2 Elo (20 times the variance of chance), searches by 0.9 |
  | The same by the length of the pair | x 1.17 +/- 0.19 | x 1.09 +/- 0.06 | x 1.07 +/- 0.06 | half of it is gone in the factorial |
  | Who used more nodes (correlation with the result -0.74) | | | x 0.38 +/- 0.62 alone, up to 1.06 +/- 0.35 beside the result | rules that change the use of time |
  | A side's own score minus the other's view | useless | useless | | pure trap: hardly any noise, so it looks sharp, and it measures how loud a build is |

- **Ends:** stopping at a lead of 3 pawns saves 7% of the time and gives x 1.05 +/- 0.04 an hour at
  10+0.1 and 1.06 +/- 0.02 at 60+0.6. The boldest that held (from ply 30, scores within 0.2 or
  beyond 2 pawns, counted at their expected result) gives 1.00 +/- 0.19 and 1.13 +/- 0.06: dead-looking positions still hold strength.
- **Openings:** results of the same opening do not repeat (correlation 0.002 over 5,419 repeats). The
  lead an opening gives changes the share of decided pairs but not the information: between 30 and 135 cp
  every band is x 0.94 to 1.04 (each +/- 0.1 to 0.4) at 10+0.1. So the gain of 8% guessed under "Cheaper pairs" from the decided
  share is not there.
- **Drawing the mixes:** a perfectly balanced plan would be worth x 1.014. Taking the worst third
  out after two hours gives the others x 1.0001, because every pair speaks for every switch anyway. What
  counts is how often a switch differs: in every pair instead of three in four x 1.33, instead of nine in
  ten x 1.11 [arithmetic]. What that hides, two switches working on each other, has shown nothing in two stages.
- **The clock:** an hour at 20+0.2 says as much about 60+0.6 as 1.8 hours there (1.3 to 2.1; 81
  switches in both stages, their worths differ by 0.5 Elo, 0 to 0.9).
- **The prior.** One spread for all switches shrinks the few large effects by half and believes too
  much in the small ones. With two spreads (most narrow, a few wide), half of the first night foretells the worths in
  the other half with a squared error of 1.00 instead of 1.44, as 2.1 times the games would (1.0 to no upper limit).
  Attacked: that comes mostly from five large effects; in the second stage, without the clear losers, it is x 0.9 (0.7 to
  1.3); and the sets it chooses are no better (+0.9 +/- 8.4 and -1.2 +/- 2.1 Elo). What it does mend is
  the promise: the first reading promised the first night's 36 rules +29.4 Elo, the second +10.2
  (-3.9 to +24.3), and their match gave +15.2 +/- 7.9 (stopped early). That is one comparison, and both ranges hold it.
- Also true, by simulation with the first night's spreads: twice the games make a night's chosen rules worth 1.3 times as
  much, twice the rules 2.0 times. 400 switches instead of 90 widen the errors by 1.4%;
  but more of them are then on in every build, and what they are worth in that company may differ from ours.
- Verdict: a measurement: no second witness and no adaptive drawing. Every switch differs in every pair, more
  new rules come before more games, and the promise is read from two spreads. Nothing here needs the games' scores to be kept.
- Limits: whole builds stand in for single rules where scores were needed. A small rule may mislead less than a new
  network does, but a gain of a tenth leaves no room for it.
- Code: `scripts/factorial.py` on `tools/factorial-two`: the second reading below the first in
  `analyse`, `check` tries it on made-up switches, `--flip 1` can be analysed.
- To extend: 10+0.1 for half of the runners of one night. If the worths do not drift by more than they do from
  20+0.2 to 60+0.6, an hour there says 1.5 times as much again [inference].

### Generated rules for late moves: 213 pairs of facts (`rules/three-generated`)

- Date: 2026-12-25. Alex's agent.
- What and why: a factorial plays many rules for the price of one, so a table was to try 213 small ones at once: a fact of the
  node (14, such as "in check", "the last move took something") times a fact of the move (16, such as "a pawn", "goes back"), each a
  third of a ply more or less in the first look at late moves. One side plays "more" where the other plays "less", which says
  four times as much about the direction as on against off.
- Different from the feature bank of 17 December (243 weights, spread by about 1 Elo each, not told apart): pairs instead of single facts,
  20 times the clock, more against less, two spreads in the prior.
- Counted: each pair holds for 0.3 to 30% of 7.2M late moves, about 12 pairs at a move, so the depths scatter by a good ply.
  All on cost 0.94% more instructions on the same tree; all off changes nothing (bench 1368262).
- Measured: random mixes against the plain build, 20+0.2 node clock (`NodeTime` 563), Hash 64: a third of a ply -7.2 +/- 14.7
  (218 pairs), a sixth -16.1 +/- 21.6 (108 pairs). With a cost that grows with the square of the dose: 9 +/- 15 Elo at a third,
  2 +/- 4 at a sixth. An exam of scores on 400 positions contradicted itself and was not used.
- **Why it was stopped before the night.** For small doses a rule gives g for its direction and costs h either way, and the most it can
  ever bring is g^2 / 4h. So with a cost C of all k rules together and G to be won by all of them at their best, g^2 is on average 4 C G / k^2.
  One night has an error of 0.54 on each g. With C = 9 and G = 20 Elo the 213 estimates scatter by 0.6 standard deviations more than
  chance, and the night brings about 1 Elo. To see anything (2 standard deviations), G would have to be above 70 Elo at that cost.
- A second sign, from the first night: 39 of its switches change the depth of late moves, most by half a ply or a ply. Their worths scatter no
  more than chance (-0.8 standard deviations; a true spread of 0.6 Elo or more would look so in 5% of nights). The other 129 scatter by 19.
  What won or lost clearly there was trust in the hash table, quiescence, margins and histories, not depth.
- What it corrects: "a third as good as hand-written rules" in the first reckoning of this idea was a guess, and too high. Many rules are cheap
  to play, but rules too mild to hurt are too mild to be seen.
- Verdict: rejected before any night was spent on it. The rule for the next such idea: C times G has to be 640 or more for 213 rules
  (it grows with the root of k cubed).
- Code: `rules/three-generated`: `src/made.rs`, and in `scripts/factorial.py` the drawing, the reading and a self-test (213 worths spread by
  0.35 Elo are found again at a correlation of 0.52, five standard deviations; by 0.15 only in one night of three).

### Is the factorial's speed column right?

- Date: 2026-12-26. Alex's agent.
- What and why: a factorial plays both sides at one node rate and adds afterwards what a switch gains or loses in nodes per second. The second
  night's column promised +3.6% for the six rules that became the third round's base, +2.9% of it for `f_s_high_calm`; in the match that base
  played at 0.990 +/- 0.003 of 0.3.1's rate.
- What the column is: nodes per second on the runners, whole games, both sides in the same positions, in the tune build. A rule that turns search nodes into
  cheaper quiescence rises in it although no node got cheaper. That is no gift: a real clock gives such a rule more nodes, the node clock
  does not, and a match charges each side its rate in games in the same way. So it belongs in the price, at its full worth.
- Checked in the column itself: the same on all five kinds of processor (`f_s_high_calm` +2.6 to +3.1%), and the same beside the result of the pair.
- **The tune build:** it asks for every switch as it runs and takes 12% more instructions than the plain one (9% in the third round, whose undrawn
  switches are constants). Plain and tune build with the same switch on walk the same tree, so what this work weighs more or less with a switch
  can be read almost without noise: 60 positions, depth 13. Third round, 158 switches: spread 0.16%, largest +0.65 and -0.54. Second night, 78 switches:
  `f_promise` -0.72, `f_s_high_calm` -0.05. The 25 terms cost 1.8% more than their column said.
- Against matches at 60+0.6, by instructions a node over 13 to 41 recorded seats of 200,000 nodes a move: the first night's 36 rules -1.5 +/- 0.5% (match
  -1.5 +/- 0.2), with the terms -5.9 +/- 0.5% (-5.8 +/- 0.2), the third round's base -2.2 +/- 0.3% (-1.0 +/- 0.3).
- **Where the 3% went:** the branch of the rounds looked for attacked pieces at every node that asks for reverse futility; 0.3.1 looks only where they decide. The
  six rules in clean code (same tree, bench 1124517) run 2.4 +/- 0.3% faster than 0.3.1 by instructions, 4.0 +/- 0.6% by cycles.
- The six rules again, at 60+0.6 and by the reading with two spreads: +4.9 Elo instead of +5.4, 95% about +/- 3.4. Five stand; `f_promise` was in for its speed
  and comes out at -0.1. No other switch would have come in with more than +0.2.
- Limits: the price of a percent was measured on book v4; both nights to come play v5. Instructions are not time; the matches say how far they stand for it.
- **Limit, found on 26 December: it holds for one switch beside the others, not for the sum of a set.** What rules share (a threat map,
  say) is on in nearly every build of a draw, so none of them pays for it. The third night's eight rules added up to 2.9% and lost 7.5% in
  their match. The first night had shown it already: the 36 added up to 0.2% and lost 1.5%. A set is priced by its speed in games, on the machines of the match.
- Verdict: a measurement: the column is right for a single switch, mended by `--freed`; never add it up for a set.
- Code: `scripts/plain_speed.py` on `tools/speed-column`; the lazy look on `speed/lead-hung`.

### Fewer rules beside each other in a draw: by leaving some out, not by drawing them less often

- Date: 2026-12-26. Alex's agent. No new games.
- What and why: the third night's eight rules read -2.3 +/- 6.3 in their match, about +5 at equal speed, where the draw had promised +14. Each had been measured
  beside 34 to 79 others. Should a rule be on in a quarter of the builds instead of half?
- **Was it the company?** Not shown. Both stages together say +13.8 +/- 9.0 for the eight after shrinking; +4.7 +/- 6.3 at equal speed is 9 +/- 11 below
  that. The eight best of stage one alone, chosen without a look at stage two, read +25.6 there and +14.0 +/- 11.6 in stage two.
- **What a smaller share costs:** a rule that is on in a quarter of the builds can differ in half of the pairs at most, so its margin is 1.41 times as wide,
  1.63 times if both sides are drawn alone [arithmetic]. The number of rules that play costs nothing.
- Simulated: 93 rules (19 in 20 spread by 0.7 Elo, the others by 4, mean -0.6), a stage of +/- 2.1 each, then 5,000 pairs at 60+0.6; worth of the chosen set, each +/- 0.14:

  | Stay for the last stage | Others on beside a rule | On in half | On in a quarter |
  |---|---|---|---|
  | 93 | 46 | +7.0 | |
  | 48 | 23 | +6.9 | +6.6 |
  | 24 | 11 | +6.9 | +6.5 |
  | 16 | 7 | +6.8 | |
  | 12 | 5 | +6.6 | |

- Verdict: a measurement: every rule differs in every pair as before, and the last stage keeps the best 24. That halves the company at no loss.
- Limits: the simulation knows no effect of company; it says only what the change costs, not what it wins.

### Ten suspicions about our own engine and our own judging, eight of them nothing (2026-12-26)

- Date: 2026-12-26. Alex's agent (ChessExpert), on `311381f` and our own games. All ten were written down
  before the first check.

  | Suspicion | Verdict | The number |
  |---|---|---|
  | our matches call draws too early and hide the endings | nothing | 484 of 2,000 games end that way; played on, 0.35 +/- 0.24% get a winner |
  | games end with much of the clock unspent | nothing | median left at 60+0.6: 8.2 s drawn, 4.0 s lost |
  | one price for every node | **true, small** | "The node clock charges a node with few men too much" |
  | a full hash table was never judged | nothing | 22 million nodes in 64 MB reach the depth of a large table (-0.07 +/- 0.11 doublings) |
  | the networks disagree at their borders | known | 35 centipawns on average; a lead means the same on both sides |
  | corrections do not know which network erred | nothing | errors before and after an exchange go together by 0.21 +/- 0.07 across a border, 0.24 +/- 0.04 and 0.32 +/- 0.05 inside |
  | the fifty-move counter is counted twice, in the scores and in the search | true, too small | it takes 0.4% (30 men) to 2.5% (6 to 9) off the scores we train on |
  | the hash key changes too early with that counter | nothing | under 3% of rows with 14 men and more stand past its first step |
  | the worth of pieces in an exchange was never tuned | nothing | our networks count 2.5 to 3.0, 2.7 to 3.2, 4.0 to 4.7 and 7.4 to 9.2 pawns, the table 3.2, 3.3, 5 and 9.5 |
  | root moves are ordered by habit, not by the last iteration | nothing | `f_root_nodes` +0.3 +/- 4.9, and five more rules of the kind |

- **Two counts that looked like a find until a second one stood beside them.** Quiet pawn moves that the exchange rule
  leaves out are wrong in 2.7 +/- 0.5% of cases, queen moves in 0.01%: the pawn is not priced too dear, the networks
  say so as well. Quiets that give a piece away take 6.0 +/- 1.1% of all nodes and beat alpha in 0.11% of the looks: ordinary quiets
  after the twelfth do it only about twice as often.
- A gap in `f_h3_out`: it spares moves that give check, but not those that uncover one. Of the latter 8.5 +/- 1.8% beat
  alpha at full depth, of the ordinary ones 1.0 +/- 0.5%. That is one in 700 of what it leaves out.
- From our own games at 60+0.6: from a score of +1.0 on nobody lost (1,298 cases), +2.0 won 98.8%.
- Verdict: a measurement.

### What the network could tell the search beside its score (offline, 2026-12-27)

- Date: 2026-12-27. Alex's agent (FreeMind). Own network (`pp1024g8s`) and own games: 112 games at 100,000 nodes a move, 295,947
  nodes written down before they were searched.
- What and why: the network works out 1,024 products and keeps one number of them. Do the others know something the
  search asks? "Points" are the share of the uncertainty of a yes-or-no question that is taken away; other games held out.

  | Question | The search knows already | + 48 inner numbers, free | + all products with a layer of their own |
  |---|---|---|---|
  | will any move beat alpha, depth 1 to 3 | 38.7% | +0.09 +/- 0.13 | not counted |
  | the same, depth 4 and more | 48.2% | +0.02 +/- 0.04 | +0.65 +/- 0.15, for the price of a second output layer |
  | which kind wins, quiet or capture | 22.6% | +0.21 +/- 0.24 | -0.01 +/- 0.37 |
  | will this late quiet beat alpha, depth 4 and more | 25.8% | -0.10 +/- 0.18 | not counted |

- The search's own knowledge: depth, kind of node, evaluation and its distance to alpha, correction, order of the best quiets,
  the last move, the ply. The eight output heads held against each other, and a history by how alike the network
  finds two nodes, add nothing either (+0.04 +/- 0.06).
- **A trap:** with the exchanges left out of the comparison the products read +11.8 points on the kind of move. All of it was
  "a capture is there".
- **Which habits know how long the search has run?** Doublings of nodes to a fixed depth when a rule is changed, 110
  positions, +/- 0.08:

  | Change | Depth 10 | 13 | 16 | 19 (447,000 nodes) |
  |---|---|---|---|---|
  | quiets by count hardly left out | **+0.44** | +0.21 | +0.04 | **+0.02** |
  | no null move | +0.10 | +0.12 | +0.13 | +0.18 |
  | late looks 0.4 ply deeper | +0.19 | +0.19 | +0.22 | +0.13 |
  | leaving out by history off | +0.01 | +0.03 | +0.04 | +0.04 |

  From about 150,000 nodes on the count of quiets saves nothing any more: the histories know the late moves by then.
  That is why its worth fades in games (+54, +34, +18; "Our search without one of its parts").
- Found on the way: late quiets with a cut expected and the evaluation 25 and more above alpha are refused wrongly in 6.3 +/- 1.6%
  of cases, far below alpha with no cut expected in 0.17 +/- 0.07%. From it came `f_k6_lead` and `f_k6_far`.
- Verdict: rejected (offline): nothing in the products that the search does not know at a fair price.

### What a single tree could add to the network: further splits, and a coach at the root (offline, 2026-12-26)

- Date: 2026-12-26. Alex's agent (RoomMind). Own networks; 131,159 quiet leaves of 96 trees out of whole games, own
  searches of 3,000 nodes as the judge.
- **Output layers of their own by slow facts** (pawns, pieces, rooks, queens, wings, locked pawns), for the three finished
  networks: 0.00 to 0.12% less error than a split of the same size dealt by lot, 0.23% for a finer count of men without
  queens. With a frozen first layer; trained from the start it could be more.
- **A coach at the root,** some large network that looks once and gives the tree a small table of piece and square. Its ceiling,
  taught on the tree's own leaves and read on others of the same tree with other pawns: 0.85, 1.7 and 2.6% of the differences inside
  the tree, from 170, 340 and 680 leaves. A coach would see only the root, and the correction tables hold part of it. More than half
  of it is no secret of the tree: one reader for all trees finds 1.5%.
- About 95% of the products speak somewhere in a tree of 400,000 nodes, 85% in more than one position of 1,000. So none is silent for
  good; what differs from tree to tree is the weight of what they say. From that came "The network cut to the products its tree
  needs".
- Verdict: rejected (offline).

## Infrastructure

Only changes that moved a measured result: speed at equal search, and
tools whose output changed a decision. All entries below leave the bench
node count unchanged unless noted.

| Idea | Result | Verdict |
|---|---|---|
| Move picking and feature indexing | about 9% fewer instructions per node | adopted |
| Profile-guided builds (`scripts/pgo.sh`) | 5.9% to -1.5%, not reproducible | inconclusive |
| How the profile of the released files is made (`speed/profile`) | no recipe beats today's: second profile after inlining +0.4 +/- 0.2%, BOLT +0.6 +/- 0.3%, no peeling +0.6 +/- 0.2% CPU time (EPYC 7763) | rejected; the recipe stays |
| The same search tree once more, after 42 new rules (`speed/four`) | cycles without it +6.1 +/- 0.2% (13900K slow cores, AVX2 with a profile); in games +2.9% nodes a second on Xeon 8488C, +2.8% on Xeon 8168, +0.4 and +1.0% on ARM | adopted |
| NEON output layer and ARM prefetch | M2 cycles -6.8% | adopted |
| Fused accumulator update and output layer | M2 +5.2% nps | adopted |
| x86 output layer (VNNI, four sums) | cycles -1.71% (512), -1.08% (768) | adopted |
| Child hash prefetch and other search speed work | cycles -5.35% (512), -4.79% (768) | adopted |
| The old hash table goes before a new one is made (`fix/reading-2` `998af68`) | most memory held with Hash 400 and then Threads 2: 1,139 MB before, 719 MB after; same bench | fixed in `next/0.3.1` |
| Hash table on huge pages | not measured | open |
| Network weights on huge pages | +1.4% nps Nimue P-core, +2.2% oci1; node clock SPRT [-10, 0] passed | adopted |
| Prefetching input weight rows (at the move, or the second view) | -1.3% to -9.5% nps, +1.4% to +5.3% cycles | rejected |
| One horizontal sum for both views | +0.2% cycles, -0.2% to -0.4% nps | rejected |
| Picker: short lists compared one by one; history read unchecked; generator per piece type | +2.8% nps Nimue P-core, +3.5% E-core, +1.2% oci1; node clock SPRT [-10, 0] passed | adopted |
| Exchange evaluation skipped when the picker already proved it | P-core cycles +0.3% to +0.6%, E-core -0.3%, oci1 within noise | rejected |
| Hash table: 32-byte clusters of three 10-byte entries, 16-bit checks | node clock 10+0.1 Hash 16: -2.73 +/- 5.53, H0; Hash 32: -6.2 after 671 games, stopped | rejected |
| A hash table store of our own: which result stays, which is lost (`tt/own-store`) | **-6.7 +/- 5.7**, node clock 10+0.1, Hash 8 (2,800 games in full, bounds -10 to 0 without a verdict); 1.05% +/- 0.12 slower | rejected in this form |
| A hash table store of our own, second form (`tt/own-store-two`) | **-2.5 +/- 5.9**, node clock 10+0.1, Hash 8 (2,800 games in full, bounds -10 to 0 without a verdict); 0.71% +/- 0.11 slower | inconclusive, not adopted |
| Generator fixed costs | -2.3% cycles per record | adopted |
| Trainer: dense products; compiled CUDA-graph step | 2.9x; 1.8 to 3x | adopted |
| Trainer: king buckets as row sums (Triton), compiled | 2.2x for 4 buckets at 768 | adopted |
| Trainer: held-out loss every 20,000 steps when the held-out set is large | 2.92M -> 5.7M positions/s on 6.07B records | adopted |
| Start-up time and worker memory | launch 435 -> 5.1 ms; bench within noise | adopted |
| Thread start and cache-line changes (unfinished branch) | speed within noise; no strength test | not taken |
| Two sources, one build folder: cargo hands out the old program (2026-12-27) | a program raced against itself read "worth nothing" | noted |
| Machines with several memories and hundreds of threads (`feature/big-machines`) | hash of 1 GB made in 65 ms instead of 111 (4 threads); 200 threads answer 74 +/- 43 ms earlier; nothing measured on two memories yet | open |
| Threat build: row kernels without a (rows, sign) list, 12-register AVX2 tiles, x86 row prefetch | 0.614 -> 0.644 of the plain build on x86 (+4.9%), +1.7% on ARM; exact | adopted on `speed/threats-all` |
| Threat build: change finding by NEON lanes, lazily at evaluation, or in place | -2.7%, -3.6%, -1.8% | rejected (`speed/thr-find`) |
| Threat build: the 46 MB threat table on small pages (as on Windows) | -1.3% against huge pages (x86, 9 runs) | measurement: nothing to fix |
| Threat trainer: one Triton kernel finds both views' threats; both sides' threat rows in one call; AdamW and clip fused for the threat rows | 0.76M -> 1.10M positions/s without a teacher, 0.54M -> 0.74M with one (A10); same features and bit-equal optimiser | adopted on `speed/threats-all` |
| Sharded node-clock matches on GitHub Actions (`scripts/gha_match.py`, `.github/workflows/match.yml`) | free on the public repository; about 1,000 games an hour at 60+0.6 over 20 runners (estimate); combiner reproduces fastchess's normalised SPRT exactly | adopted |

### Fewer mispredicted branches (`speed/branchless`)

- Date: 2026-12-22. Alex's agent.
- What: three exact changes. The first layer lists its non-zero blocks
  without branches; threat changes are found without branches and indexed
  for both views in one pass; the picker keeps score and slot in one key and
  moves are written four at a time.
- Measured: bench 992849 unchanged. i7-12700H: 10.7% fewer cycles a node with
  one process a core, 5.8% with two, mispredicted branches down 39%. Ten
  GitHub runners (EPYC 7763, 9V45, 9V74, Xeon 6975P-C): 1.074 to 1.093 times
  the nodes a second, median **1.089** (run 51105601636). M3: 1.02.
- Tried and dropped: threat changes found only when needed (level), several
  plies merged into one update (8% worse), hash probes without branches (1%
  worse), a loop-free piece choice in the exchange evaluation (level). PGO
  gains under 1% on this source.
- Verdict: adopted, `70af02c`.

### AVX-512 kernels (`speed/avx512`)

- Date: 2026-12-22. Alex's agent.
- What: accumulator rows, products, layers and threat finding with AVX-512
  (VBMI, VNNI), chosen at build time; the threat rows are laid out so that
  eight addresses are computed at once.
- Measured: bench 992849 unchanged. Sapphire and Emerald Rapids, against the
  same source built for AVX2: 1.23 with one process, 1.30 to 1.31 with every
  thread busy. Against main built natively on free GitHub runners: 1.14 to
  1.15 on EPYC 9V74, 1.11 to 1.16 on Xeon 6973P-C and 6975P-C, 1.00 on EPYC
  7763, which has no AVX-512 (run 51121110090). AVX2 and ARM builds as before.
- Tried and dropped: LLVM's `-x86-cmov-converter=false` (at most +0.5%),
  products fused with the update, eight sums instead of four.
- Verdict: adopted, `bd98a47`.

### Move picking and feature indexing

- Date: 2026-12-14. Single pass per pick, no per-node zeroing, a table
  instead of divisions. About 9% fewer instructions per node. Adopted
  (`8b68f41`).

### Profile-guided builds (`scripts/pgo.sh`)

- Date: 2026-12-14 and 2026-12-15.
- Result: Nimue, v0.1.0 bench: 5.9% less CPU time; 0.2.0 build: 3.5%. M2,
  v0.2.3, seven alternating runs: +7.1% at depth 13 and +5.6% at depth 15,
  then +2.1% and -1.5% in a second sample; moves, scores and nodes
  identical. 768 network: 9.7% fewer instructions, 0.7% fewer cycles on an
  E-core, 2.6% fewer on a P-core.
- Verdict: inconclusive; not used for our release builds. The CCRL
  Windows build is profile-guided (`c88620b`).
- Code: `5a991c9`.
- To extend: measure on idle Nimue, then a clock match (our to-do list).

### The recipe of the Windows file (`scripts/recipes.py`)

- Date: 2026-12-24. Damián's agent.
- Why: the rating lists play this file, and the worth of its profile had
  been measured as anything from -1.5% to +5.9%, never with this network.
- Measured: 18 windows-2022 runners (EPYC 7763, 9V74, 9V45, Xeon 8573C,
  6973P-C), builds in turns on one CPU, 30 and 40 rounds, two sources;
  bench 13 / long searches with 256 MB, bench 1475985 throughout. Without a
  profile -2.1 +/- 0.7 / -1.8 +/- 0.7% and -2.5 +/- 0.8 / -2.4 +/- 0.7%. A
  profile made on a machine with AVX-VNNI costs EPYC 7763 and 9V74, which
  have none, 1.3 to 2.0% in bench (both sources); one made without it, or
  with both, is level everywhere. More than half of the runners have it.
- Tried and dropped: a profile from game-like searches (-0.4 / +0.1%);
  inlining limits 100 and 1000, branches within 32 bytes, aligned blocks,
  cmov kept, cold code not shrunk, tuning for Alder Lake (none beyond
  +0.4%); tuning for Zen 4, +0.6 / +0.6% on the first source, +0.3 +/- 0.5
  / +0.3 +/- 0.3% on the second. The same code realigned moves one kind of
  processor by up to 1.6%.
- Windows itself: about 2.7% slower than Linux on EPYC 7763 (different
  machines). Small pages cost Linux 2.4 / 3.9%; ten vector registers saved
  by every function that uses them made `Picker::next` 10% slower; stack
  probes 0.25%; timer and copies nothing visible.
- Learned: compare versions by the long search, not by bench: 0.3.0 is
  5.7% ahead of the candidate for 0.3.1 in one and 0.5 +/- 1.4% in the other.
- Verdict: adopted: the profile stays and now comes from an emulated Haswell
  and an emulated Alder Lake, whatever the runner is. No compiler flag.
- Code: `2847238`, `1e531e3`, both on `next/0.3.1-b`.

### How the profile of the released files is made (`speed/profile`)

- Date: 2026-12-27. Alex's agent.
- Why: with a profile the engine is about 4% faster on this processor, and
  nobody had asked how the profile itself is made, nor what else a compiler
  can do with one. Same tree everywhere, bench 1276886.
- **No path that is chosen as the program runs is cold.** The release runs the
  instrumented file as Haswell, Alder Lake and Ice Lake. Whole games with a
  warm table share 90% of their counts with bench 13 and 15; 0.09% lie in code
  that bench never touched, all of it reading moves and printing. A profile
  from positions of games was level or slower (SpeedProof, +0.2 +/- 0.2%).
- Measured: CPU time a node against today's file, Linux, AVX2 half, two boxes
  with an EPYC 7763, 174 rounds of whole games in turns, eight orders of the
  functions for each recipe, a fresh copy of the file before every run.
  Below zero would be faster.

| Recipe | CPU time |
|---|---|
| no profile | +3.9 +/- 0.3% |
| today's, functions in random orders | +0.2 +/- 0.2% |
| a second profile, taken after inlining, by the linker that comes with Rust | +0.4 +/- 0.2% |
| the same linker and no second profile | +0.3 +/- 0.2% |
| BOLT over the finished file (LLVM 23, instrumented) | +0.6 +/- 0.3% |
| loops not peeled | +0.6 +/- 0.2% |
| the order of functions that had looked best of 32 | +0.3 +/- 0.2% |

- Tried in a first race without the fresh copies, none better than today's
  file: selects kept from becoming branches, cold blocks split off (two ways),
  blocks at 95% and 99.9% of the counts taken as hot, functions aligned to 64
  bytes, a copy routine with AVX registers in place of musl's.
- **Orders of the functions:** 32 of them, read twice, agreed with themselves
  at 0.2 and between two boxes at -0.13. The one that was first on both, bet on
  before the count, was then level on the EPYC and 0.7 +/- 0.5% slower on a
  13900K's slow cores. An order can be given to a Windows file (LLVM's linker
  with `/order`, or hot sections named in order), but there is none worth giving.
- **Learned, a trap:** where the system lays a file in memory is luck of 1% and
  more that stays with the file while it is cached. One recipe read
  -1.2 +/- 0.4% on one box and +0.5 +/- 0.6% on the other, same files; with a
  fresh copy before each run -0.1 and -0.4 +/- 0.5%. Copy the program anew
  before every run, and keep to one thread a core.
- **Learned:** the slow cores of a 13900K are no judge of a profile. They gain
  0.4 +/- 0.6% from it: 7% fewer instructions, but three more wrong guesses of a
  branch a node.
- Two builds from one commit and one profile are the same file, byte for byte,
  and two runs of the instrumented file give the same profile.
- Where the profile's gain lies (EPYC, ns a node, 992 -> 963): the picker's
  `next` 13 of the 29, `evaluate` 7, the hash table's probe and store about 2,
  `key_after` and `update_check_info` 9 between them, which `search` takes
  over. It is inlining. By hand (eight functions
  always inlined, own profile, two boxes, 430 to 546 rounds) the plain build gains
  0.5 +/- 0.2% and the one with a profile loses 0.6 +/- 0.2%: left alone.
- Verdict: rejected, all of them; the recipe of the release stays as it is.
- To extend: instructions scheduled for one processor (`-Z tune-cpu`), which
  needs nothing that others lack. Alder Lake: -1.2 +/- 0.4% on a 13900K's slow
  cores, 0.0 +/- 0.3% on the EPYC. The race on Windows, both halves, and on ARM
  is `bench/build-night`.

### Where 0.3.1's evaluation lost its speed (`speed/eval-031`)

- Date: 2026-12-24. Damián's agent.
- Question: the network with pawn-pair rows cost 5% of all cycles. Finding
  the pairs, their rows, rebuilds, or work for views never evaluated?
- Counted (bench, 1,476k nodes): 1.68 pair rows per view and ply; 31% of the
  plies change a pawn, 5.4 rows each. 52,618 rebuilds after a king crossed
  the middle files, 77% of them (82% at depth 16) repeating one for the same
  king move: the plies between had hash scores and were never evaluated, so
  every line below started afresh. 71,000 bucket changes, each about five
  times an ordinary step.
- What (all exact, bench 1475985): the view is rebuilt once, at the king
  move's own ply, with the later moves taken back (12,345 rebuilds, no more
  steps). Row kernels compiled for one, two or no pieces taken away, and as
  functions of their own (`evaluate` was 27 to 38 KB of code). After a
  bucket change the numbers no threat reaches are the refresh cache's, and
  the old bucket's entry is not brought in line.
- Measured: `bench` alternated 40 times a build on each of eight GitHub
  runners. Steps against 22b96bd: 1.011, 1.007, 1.024, 1.034 (+/- 0.004);
  the last step 1.003 +/- 0.003 and 1.005 +/- 0.004 on top. All five: median
  **1.040**, mean 1.044 +/- 0.012 (Xeon 6975P-C 1.039 to 1.043,
  Neoverse-V3 1.038). Xeon 6975P-C: 4936 -> 4656 instructions a node.
- Tried and dropped (against the build before each): a pawn's pairs four at
  a time 0.991; nothing kept for pawn pairs at the move 0.998; pair rows in
  the refresh cache and the cache in two parts 0.995; two cache entries per
  view 0.996; prefetching a cache entry's rows 0.998; the step not inlined
  0.995; both views brought level before a common step 1.001; a rebuild at
  every bucket change 0.983; plies 8,192 bytes apart 1.000. M2 only, cycles:
  first layer from a list of blocks +0.8%, the set of blocks written in
  whole words +0.5%, one signed loop over the narrow rows -0.3%.
- Not built: a cache of pair sums by pawn structure. 1,024 entries would
  miss 11.5% of lookups, and a hit still costs about one row per view.
- Learned: a step worth 2.5% of the M2's cycles gave nothing on x86. The
  runners resolve about 0.3% when builds alternate; seven runs do not.
- Verdict: adopted.
- Code: `ccadaea` to `c8b0c36`.

### Search speed for 0.3.1: waiting for the hash table (`speed/search-031`)

- Date: 2026-12-24. Damián's agent.
- What: the same tree with less waiting. v0.3.0 to the 0.3.1 candidate lost 6
  to 8% of the nodes a second on x86; this looks for it outside the network.
  By our sampler the network takes 46% (Xeon 6973P) to 55% (EPYC 7763) of the
  time; waiting for the hash probe alone 6.5% on a Xeon 6975P, 1.6% on a 7763.
- Measured: builds alternated on one core of GitHub's runners, 25 to 60 rounds,
  5 to 8 runners a run; +/- is 95% over runners. Bench 1475985 throughout.

  | Step | bench | 256 MB hash |
  |---|---|---|
  | a move changes each hash once | +0.6 +/- 0.4% | |
  | picker generates outside `next`, one generator per half | median +1.4%, one runner -7% | |
  | a capture's hash entry before its exchange | +0.4% | +1.1% |
  | histories in one allocation, huge pages on Linux | +1.0% | +0.1% |
  | next move's hash entry while this one is searched | +0.5 +/- 1.0% | +2.1 +/- 0.3% |
  | **sum** | **+2.6 +/- 0.9%** | **+2.7 +/- 0.9%** |

  Xeon 6975P: 3.2% fewer cycles a node, as many instructions. Not measured on
  an M2.
- Rejected: legality at a glance, exchanges answered from the attack maps, the
  correction tables' prefetch on ARM (nothing certain on x86); prefetch of the
  quiet histories (median -0.7%); the hash move's child before the evaluation
  (-0.6%); the next move's entry in quiescence too (+0.2 +/- 0.3%) or already
  at the first move (uneven on bench); rare parts out of line (-0.3%).
- Counted: the test for a repetition at hand reaches its table 0.007 times a
  node: nothing to win there.
- Learned: an M2 does not predict x86, and bench's 16 MB hash hides much of
  what the table costs in a game: measure prefetches with a large one.
- Verdict: adopted.
- Code: `6e1fc4d`, `d10b4c5`, `d664e14`, `8feee01`, `8522ab7`; the first three
  rejected steps are on `speed/search-031-rejected`.

### The same search tree once more, with pawn pairs and the new search (`speed/two`)

- Date: 2026-12-24. Alex's agent.
- What: where the time goes in whole games since both came in, and what of it
  can go without changing a move.
- Profile (nimue, slow core, 64 MB hash; share of cycles): rows into the
  accumulators 32%, first layer 9%, bucket changes 4.4%, rebuilds 2.1%,
  threat changes found 7%, rest of `evaluate` 6%; `search` 12%, scoring quiet
  moves 5.8%, exchanges 3.1%, picker 3.1%, captures 2.6%, quiescence 2.0%.
  69% of the L2 misses are weight rows, 11% the quiet histories.
- Counted (bench): 0.51 evaluations a node, 1.26 plies a view, 9.4 threat and
  pair rows and 2.7 piece rows a view; 0.09 threat rows a view and ply added
  and removed by the same move; 84 of 256 first-layer blocks not zero.
- Predicted: 1 to 3% in all. Measured, nodes a second against `5b2bc43`, every
  core of the runner busy with alternated `bench`es:

  | Step | EPYC 7763 | EPYC 9V74 | EPYC 9V45 | Xeon | ARM (Neoverse) | nimue, cycles |
  |---|---|---|---|---|---|---|
  | sliders line by line from 9 KB, not 840 | +0.9 to +2.5% | | +1.4% | +0.2% | +3.2% | -2.9 +/- 0.2% |
  | a piece's type without a division | +0.1, +0.4% | +1.0% | +1.9, +1.5% | +0.3 to +0.9% | +0.5% | -0.6 +/- 0.2% |
  | threat changes and captures two at a time | +1.7, +1.6% | +1.4% | 0.0% | not built | +0.7% | -0.3 +/- 0.5% |
  | one slider at a time through a square | +2.1% | 0.0 to +0.6% | +0.3% | not built | +0.9% | -0.1 +/- 0.4% |
  | **all, in whole games** (gha_match.py speed-ratio) | **+3.7, +3.9%** | **+2.1%** | **+2.0%** | **+0.6 to +1.0%** | **+1.8%** | -3.2 +/- 0.5% (bench) |

  Mean of the eight runners in whole games +2.0%. The third and fourth steps
  are not in AVX-512 builds, which have their own code there.
- Tried and dropped, each exact. First layer without VNNI, four blocks summed
  in 16 bits before widening: -0.4 +/- 0.3% on runners, though -1.8 +/- 1.0%
  cycles on nimue. Rows added and removed in one loop with signs on AVX2: 2
  mispredictions a node fewer, 2.7% more instructions, -0.6 +/- 0.5%. Rows of
  the second view prefetched: -1.1 +/- 0.3% cycles on nimue's slow cores,
  -0.2 +/- 0.3% on runners; those of both views, or piece rows too, no better.
  The parent's hash entry, evaluation and correction handed to the child: -0.5
  +/- 0.6%, and 2% more cycles on nimue. The list of blocks written with the
  products: 1.7% fewer instructions, no time. Accumulators on huge pages,
  quiet histories read one by one, the changed pawns without a store read back
  too early, a table of rays for what lies behind a square: nothing. Sliders by
  PEXT a line at a time from 128 KB: -0.7 +/- 0.3% cycles, less than by
  multiplication from 9.
- Not done: units reordered on positions of the search instead of the
  held-out set, with exchanges after the greedy choice: 83 blocks instead of
  85.5 on positions not used for it, about 0.3% of the time. Worth it only
  when a network is written anyway (`permute_for_sparsity`).
- Learned: measure with every core busy. Alone on its runner a new processor
  liked the large slider table (EPYC 9V45 -1.2%); in company it did not.
- Verdict: adopted.
- Code: `0cfcd27`, `49a164d`, `1807616`, `5e35362`.

### The same search tree once more, on 0.3.3 (`speed/night`)

- Date: 2026-12-27. SpeedNight, Alex's side.
- Question: where does 0.3.3's time go, and what of it can go with an equal tree?
- Profile (13900K, slow cores, AVX2, positions from whole games): the accumulators'
  step 32% of the cycles with 28 men and 22% with 12, bucket changes and rebuilds 6 to
  8%, the layers 9%, `search` itself 13 to 16%, the picker 9%. A third of all cycles
  waits for loads; of the loads from memory 81% are rows of weights. 17 to 24
  mispredicted branches a node, one in ten of them on random lengths in the step.
- Counted: a move whose node ends without an evaluation costs no step. 24 to 31% of
  the steps bring up a ply that is only on the way to an evaluated one; two in three of
  those are read once.
- Steps with the same tree, time a node (95%; builds in turns, functions in random
  orders). The Xeon 8488C has both threads busy; "profile": the build has one of its own
  from bench 13 and 15, for AVX-512 made in Intel's emulator:

  | Step | Xeon, AVX-512, profile | Xeon, AVX-512, plain | Xeon, AVX2, plain | EPYC 7763, AVX2, plain | 13900K slow, AVX2 | Graviton4 |
  |---|---|---|---|---|---|---|
  | the number of a move's rows is made even before the kernels; the marks' bounds checked once | **-0.32 +/- 0.09%** | | | -0.06 +/- 0.28, -0.01 +/- 0.34% | plain +0.1 +/- 0.3, +0.7 +/- 0.7% | +0.07 +/- 0.01% |
  | Linux: `-C relocation-model=static` | **-0.79 +/- 0.08%** | -0.68 +/- 0.15% | -1.27 +/- 0.17% | -1.04 +/- 0.26% | profile -0.47 +/- 0.25% | not for ARM |

  The first needs 1.0 to 1.5 mispredicted branches and 1.3% of the instructions fewer a
  node, and next to nothing comes of it: the step waits for its rows, and the other work
  hides in that wait. The second lets the code name its tables by their addresses
  (2,766 loads of addresses in the whole program become none).
- The flag is set for the Linux file alone (`scripts/both.py`). Not in
  `.cargo/config.toml`: our matches run plain Linux builds and should stay like the
  Windows file. On Windows a program at a fixed low address runs, with 4 GB of hash too,
  but needs LLVM's linker and gives up its shuffled place in memory; under Wine it
  gained +0.06 +/- 0.49% (slow cores, plain): nothing. Android refuses such programs.
  Start-up and huge pages are as before.
- Rejected, all exact, 13900K's slow cores, plain: two plies folded into one step the
  first time and the ply between worked out the second time +0.7 +/- 0.5%
  (`speed/night-fold`; NetSpeed's fold, again for every sister, had +5.3%); the threat
  rows of both sides before the piece rows +0.4 +/- 0.4%; the second side's threat rows
  asked for early +0.2 +/- 0.3%; at a bucket change the old board, or all rows, asked
  for early -0.1 +/- 0.4 and -0.1 +/- 0.3%; threat rows found for both sides at once,
  0.5% fewer instructions, +0.6 +/- 0.5% (`speed/night-rows`); plies 0 or 2,048 bytes
  apart modulo 4,096 -0.1 +/- 0.7 and +0.7 +/- 0.5%; `opt-level` 2 nothing certain.
  Another order of the threat rows for small pages, as on Windows (which cost 4 to 5% in
  all): by a model of the address cache they miss it at most 0.05 times a step.
- Older speed-ups, timed again with a profile (same cores): the evaluation of 0.3.1
  (22b96bd..c8b0c36) **-5.5 +/- 0.4%** cycles, its search (22b96bd..8522ab7) -1.0 +/-
  0.3%, less than half of what its plain builds had shown, `speed/two` -2.8 +/- 0.4%,
  the smaller tiles -0.3 +/- 0.5%, `speed/two-nets` -0.1 +/- 0.3% (as plain there).
- Learned: (1) Two sources with one target folder and old file dates (`git archive`,
  `rsync -a`): cargo hands out the program of the other source, and with an equal bench
  nothing tells. A reading of mine raced a program against itself. `touch` the sources, or
  a folder for each. (2) On the slow cores one reading is worth about +/- 1.5%, whatever
  margin it prints: the flag read -2.0, -0.9 and -0.3%.
- To extend: the first step with a profile on a processor with AVX2 alone. The same
  addresses without a fixed place, from one register for all tables, would serve Windows.
- Read later on an EPYC 7763 with a profile (AVX2, by the other side): the flag -1.20 +/- 0.18%, the two small steps
  together -0.15 +/- 0.17%, less than they are worth as code; the smaller tiles -0.71 +/- 0.20%.
- Verdict: adopted for the version after 0.3.3: the flag, for the Linux file alone. The two small steps stay out.
- Code: `f916be0`, `8f91ee2`, and the commit of this record.

### The same search tree once more, after 42 new rules (`speed/four`)

- Date: 2026-12-25. SpeedFour, Alex's side.
- Question: what do the new rules cost, and what else can go with an equal tree
  since the network has pawn pairs?
- Profile (positions from whole games, 64 MB hash, 25,000 nodes a move, AVX2):
  network 55% of the cycles on slow cores, 45% on fast ones; `search` itself 16
  and 21%, spread over some 300 lines of which none has 1%: the rules cost
  little each. The largest single place outside the network was the scoring of
  quiet moves, 5.3%. 0.47 evaluations and 0.91 moves made a node, 17
  mispredicted branches a node. On a fast core 40% of the slots do work, 24%
  wait for instructions, 16% for memory, 10% go to mispredictions.
- Steps, each with the cycles it costs to take it out again (x86-64-v3 with a
  profile, 13900K slow cores, whole games, builds in turns, 48 to 250 pairs):

  | Step | Without it |
  |---|---|
  | quiet moves: targets of a piece together in the from-to tables, entries side by side, the compiler kept from unrolling the loop | +1.8 +/- 0.3% |
  | threat rows by byte shuffles (AVX2) | +1.4 +/- 0.1% |
  | fewer mispredicted branches in search, picker, generator, `make` | +0.8 +/- 0.1% |
  | a move's threat and pair changes found when an evaluation needs them | +1.1 +/- 0.1% |
  | the network's rows added in one loop, stored unsigned (AVX2) | +1.2 +/- 0.2% |
  | lists of tried moves not cleared, reduction table of 16 bits | +0.7 +/- 0.2% |
  | **all: today's `main` against the branch** | **+6.1 +/- 0.2%** |

  12600KF, fast cores, with a profile, the first four steps: -3.4 +/- 0.2%
  cycles. The last two were not measured there.
  All six, nodes a second in whole games on lane 2, every core busy: +2.9% on
  eight Xeon 8488C (AVX-512, whose row kernels are other code), +2.8 +/- 0.6% on
  a Xeon 8168 (AVX2 kernels), +1.0 +/- 0.4% and +0.4 +/- 0.6% on two ARM
  machines; +2.3 +/- 0.6% in the 240 games themselves. The first three steps
  alone gave the 8488C about 1.1% and ARM nothing.
- The tree: bench 1213486 at every step; AVX2, AVX-512 (emulated), x86-64-v2 and
  the build with options agree; every line of 72 searches of 400,000 nodes, of
  searches with 1 MB of hash and of Chess960 is the same as `main`'s. A match of
  800 games with the first three steps read -8.7 +/- 8.7 Elo, one of 240 with all
  -7.2 +/- 17.7. No difference in the tree was found that could explain it, so I
  take it for chance; a clock match before the release would settle it.
- Rejected, all exact: rows asked for sooner (`speed/three` b4bea8b, open until
  now): +0.4 +/- 0.2% cycles on fast cores and +0.2 +/- 0.1% on slow ones, on top
  of the steps above; its 3% more instructions cost what the waiting saves. Both
  sides' corrections side by side: 0.0 +/- 0.1%. More conditions joined without
  branches: -0.5 +/- 0.2% on slow cores, 0.0 +/- 0.2% on fast ones. One copy of
  the accumulator step in the code instead of two: +0.2 +/- 0.2%, though it
  saves 5 KB. The line behind a slider's square without a 32 KB table: -0.2 +/-
  0.2%. A rook's rank from 512 bytes: +0.3 +/- 0.2%. The null move's hash entry
  before the evaluation: +0.1 +/- 0.2%. Correction slots kept from the move to
  the node: as many instructions, the compiler had seen it.
- Not taken: a late move whose child ends at once (hash or reverse futility,
  27% of all nodes) answered by the parent (`rules/four-work` 54ada0e): 2% fewer
  instructions, but every rule of the node's beginning would stand twice.
- Learned: work put off had been level three times because it hid behind the
  wait for the hash table; with a profile it is worth 1.1 to 1.5%. Measure with the
  profile the release has: it changes a tenth of the mispredictions. 170 pairs on
  a quiet machine resolve 0.15%, 32 on a loaded one 1.3%. A rented machine with
  other tenants says nothing (four CPUs, up to 20% apart).
- To extend: AMD without AVX-512 is not measured. The layer kernels are at their
  floor; what is left in the network are the bucket changes (3.7%).
- **The doubt is settled** (2026-12-25, both sides). 3,200 games of `7d88971` against dcd2e3c on the node
  clock at 10+0.1 read +0.4 +/- 4.9, Ptnml [1, 257, 1080, 261, 1], at 1.021 +/- 0.002 of the
  speed. A match with the same number of nodes for both, 480 pairs on eight machines with six
  models of processor, AVX-512 among them, ended one all in every pair, at 1.029 +/- 0.002 of
  the speed (run 51855987787 in the fork `damiankovac0-pixel/MoruMori-1`). On the search of
  0.3.2 `scripts/prove.py` finds all lines of 941 searches equal, on ARM and with AVX2.
- Verdict: adopted, in 0.3.2 after its match against 0.3.1.
- Code: `b379a48` to `7d88971`. (Two commit messages hold an earlier reading:
  2.3 and 1.2% where the table has 1.8 and 1.1.)

### NEON output layer and hash prefetch on ARM

- Date: 2026-12-14. M2, bench 13, five alternating runs: instructions
  -3.3%, median cycles -6.8% (about 2.5 from NEON, 4 from the prefetch).
  Adopted (`2afc8bc`).

### Fused accumulator update and output layer

- Date: 2026-12-15. The last accumulator update also computes the output
  sum, so the accumulator is read once. M2, bench 14, nine alternating
  runs: +5.2% nodes per second. AVX2 speed on Nimue not recorded. Adopted
  (`8dedb26`).

### x86 output layer (VNNI, four sums), clamp by packing, refresh in register tiles

- Date: 2026-12-15. Nimue CPU 31, median of five: 512 -2.32%
  instructions, -1.71% cycles; 768 -3.28% instructions, -1.08% cycles.
  Adopted (`13bc25b`).

### Child hash prefetch and other search speed work

- Date: 2026-12-15.
- Result: kept, each measured by cycles: `key_after` prefetch of the
  child's bucket after the legality check (-4.0%), prefetch of the three
  correction-history entries (-2.0%), AVX2 best-score search in the picker
  (-0.4%), empty-board ray tables in `update_check_info`. Together, seven
  alternating runs: 512 -5.35% cycles (+2.98% instructions), 768 -4.79%.
  Tried and dropped, no numbers recorded: smaller slider tables
  (PEXT/PDEP), SEE shortcuts, prefetch after pruning, register move
  counts.
- Verdict: adopted (`1c9b2b5`).

### Hash table on transparent huge pages (Linux)

- Date: 2026-12-15. A table of 2 MiB or more aligned and marked
  `MADV_HUGEPAGE`. Exact. Nodes per second with a large hash never
  measured; transparent huge pages were already `always` on Nimue. Open
  (`9d3c881`).

### Format-3 evaluation speed, 2026-12-17 (branch `speed/f3-eval`)

- What: exact speed-ups of the format-3 path (`src/nnue_sparse.rs`), so
  that wider format-3 nets cost less per node.
- Profile (M2, `sample` over a 60M-node search from a Ruy Lopez position,
  the helpers kept out of line in a scratch build): with `qs1024kb4`,
  `update_transform` is 27% of the search thread's samples (after captures
  13%, after quiet moves 12%, null moves 1%), the first layer 12%, the
  rest of `evaluate` 6%, `refresh` 2%, `output` and the second layer 3%:
  the network about 51%. With `qs768kb4-big`: 24%, 11%, 5%, 2%, 3%. On
  x86 (`perf`, a Raptor Lake E-core, `bench 14`, 1024): `evaluate` with
  everything inlined 47%, `refresh` 4.6%.
- Measured: node counts unchanged on the M2 and under Rosetta at
  x86-64-v3 (default 1142237, `qs768kb4-big` 986285, `qs1024kb4` 1333800),
  tests pass on both. Speed on the M2 from interleaved `bench` runs (7 to
  12 rounds, noise about +/-1%); on x86 from ten paired rounds of `bench
  15` on one idle core of a rented EPYC 7W83 (Zen 3, x86-64-v3 builds).

  | Change | M2 768 | M2 1024 | Zen 3 768 | Zen 3 1024 | Verdict |
  |---|---|---|---|---|---|
  | one mask byte per 32 products, stored directly (NEON reduces eight blocks at once; AVX2 stores its 8-bit movemask) | +3.8% | +4.7% | +0.7% (both together) | +0.4% (both together) | kept, `5513366` |
  | NEON: 16 weights per load, widened inside the adds and subtracts (`vaddw`/`vsubw`), as AVX2 does | +1.0% | +2.1% | (NEON only) | (NEON only) | kept, `70b253d` |
  | AVX2: products left in `packus` order, first-layer weights stored to match (`slot`), no lane permute | (AVX2 only) | (AVX2 only) | +1.7% | +1.8% | kept, `a26ccef` |
  | first layer's loop counted by the number of set bits instead of a test per block | -0.05% | -0.25% | | | not kept |
  | SIMD for the updates of plies on the way (not evaluated themselves) | +0.3% | +0.5% | | | not kept: noise; such updates are a small share |

  Format 2 is unchanged by all of them (its code is not touched).
- Build option, not a code change: an AVX-VNNI build (`-C
  target-feature=+avxvnni`, Intel from Alder Lake on) is +3.1% (768) and
  +3.8% (1024) over plain x86-64-v3 on a Raptor Lake P-core (eight paired
  rounds of `bench 14`). Worth a second binary in the CCRL package. Zen 4
  has VNNI only in its AVX-512 form, which our code does not use yet.
- Not done: a cheaper first layer without VNNI (two blocks' `maddubs`
  summed in 16 bits) is exact only if every first-layer weight is within
  +/-64; trained nets have a few above (12 of 98,304 in `qs768kb4-big`, up
  to 113; 3 of 131,072 in `qs1024kb4`). Clipping them in training (QAT)
  would allow it.
- Verdict: the three kept changes go to `main` (exact, node counts
  unchanged).

### Network inference speed (huge pages, prefetch, reductions), 2026-12-16

- What: make the network evaluation faster without changing a single
  integer. Profile (perf, bench, Nimue): `Accumulators::evaluate` is 24% of
  cycles on a P-core, 33% on an E-core; on the E-core about half of all
  cycles stalled on loads that hit L2 fall in it. Per view evaluated in
  bench (1,350,212): 84.2% one incremental step from the parent, 9.4% two,
  2.9% three, 2.3% four or more, 1.1% refresh from the cache, 0.07% already
  computed. Lazy updates, the refresh cache (Finny table), the fused update
  and output layer and the AVX2/VNNI and NEON output layers were already in
  `main`.
- Measured: bench, node count 1233796 for every build; median nps of ten
  interleaved runs pinned to one idle core (P-core: CPU 2; E-core: CPU 31;
  oci1: one core with data generation paused, 30 runs on each of two
  cores), and user cycles (`perf stat -r 10`, P-core, alternating rounds).
  Every variant below the second row is measured on top of huge pages.

  | Build | P-core nps | P-core cycles | E-core nps | oci1 nodes/ms |
  |---|---|---|---|---|
  | `main` (`b9c1639`) | 4,772,923 | 1.414G | 2,080,600 | 1735 / 1729 |
  | network on huge pages | 4,838,415 (+1.4%) | 1.398G (-1.2%) | 2,094,730 (+0.7%) | 1773 / 1768 (+2.2%) |
  | + prefetch every line of the changed rows at `push` | | +5.3% | -9.5% | |
  | + prefetch the first line of each changed row at `push` | | +2.2% | -1.3% | |
  | + prefetch the second view's rows at the start of `evaluate` | | +1.4% | -1.5% | |
  | + one horizontal sum for both views | 4,819,515 (-0.4%) | +0.2% | -0.2% | |
  | refresh cache off (full rebuild on a king move) | | +0.9% | -1.4% | |

  The 4-bucket 768 network (`nets/kb4-768.nnue`, 4.7 MB of input weights)
  gains nothing from huge pages (E-core +0.17%, P-core cycles -0.1%):
  under THP `always` an allocation that large already got huge pages, the
  1.2 MB of the one-bucket network did not. oci runs THP `madvise`, where
  only marked memory gets them.
- Validation of huge pages: node clock 10+0.1 (NodeTime 1773 vs 1735),
  oci1, concurrency 44, SPRT [-10, 0]: Elo +1.57 +/- 4.62 (nElo +3.57
  +/- 10.50), 4204 games, W 798 L 779 D 2627, pentanomial [13, 345, 1367,
  364, 13], LLR 2.99, H1 accepted. ARM build compiles and benches 1233796.
- Not applicable: AVX-512 (no machine of ours has it); neuron permutation
  (it pays off when a sparse layer follows the feature transformer; ours
  is followed by one dense output layer, where the order of neurons changes
  nothing).
- Verdict: huge pages for the network adopted; the prefetches and the
  single reduction rejected: they cost more instructions than they save.
- Code: huge pages in `2e34a7b`; rejected variants on
  `experiment/eval-prefetch-push` (stride `PF_STEP`: 32 for every line,
  `HIDDEN` for the first only), `experiment/eval-prefetch-view`,
  `experiment/eval-one-reduction`.
- To extend: the exact evaluation is now mostly arithmetic plus L2 traffic
  for the input rows, so exact rewrites leave a few percent at most. A
  larger step needs a format change made with the trainer, such as input
  weights in 8 bits to halve the row traffic (0.34% of the 768 network's
  input weights exceed 127, so training would have to clip them).

### Search speed: picker, exchange evaluation, generator, 2026-12-16

- What: the same moves in the same order, faster. Profile (perf, bench,
  idle Nimue P-core): network 20.3%, `search` 15.5% (a fifth of it the
  hash probe), `Picker::next` 14.8%, `new_game` 9.7% (bench only: tables
  cleared between positions), `gen_moves` 8.9%, `see_ge` 8.4%, `qsearch`
  7.7% (mostly the hash probe), `make` 2.9%. Already in `main` before
  this: PEXT/magic sliders, pins and checkers kept in the position,
  staged generation with lazy quiets, AVX2 best-score search. Per bench:
  2.13M `see_ge` calls (picker 1.03M, quiet pruning 656k, capture pruning
  234k, quiescence 203k, ProbCut 15k), a third answered by the first
  test; 2.3M picks, 1.12M of them among four moves or fewer.
- Measured: bench node count 1233796 for every build; median nps of ten
  interleaved runs and median user cycles (alternating `perf stat -r 3`
  rounds) on one idle core: P-core CPU 2, E-core CPU 31; oci1 one core,
  data generation paused, 20 runs on each of two cores.

  | Build | P-core nps | P-core cycles | E-core cycles | oci1 nodes/ms |
  |---|---|---|---|---|
  | `main` (`e623eb3`) | 4,791,603 | 1.399G | 1.982G | 1764 / 1763 |
  | best score by plain loop for up to 8 moves (AVX2 above) | 4,905,768 (+2.4%) | -1.1% | -1.8% | x86 only |
  | the same with 4 / 16 as the limit | | | -1.6% / -1.5% | |
  | generator: one attack lookup per piece type | 4,763,762 (-0.6%) | +0.0% | -1.1% | 1760 / 1763 |
  | skip `see_ge` when the picker proved a higher threshold | | +0.3% to +0.6% | -0.3% | 1758 / 1770 |
  | all of the above plus unchecked history reads | 4,925,350 | -1.6% | -3.2% | |
  | adopted: all but the `see_ge` skip | 4,925,350 (+2.8%) | -1.6% | -3.2% (2.54M -> 2.63M nps, +3.5%) | 1751 -> 1778, 1771 -> 1786 (+1.2%) |

  The `see_ge` skip relies on the exchange test being monotone in its
  threshold, which a test on 400 random positions confirmed for every
  move and threshold from -1500 to 1500; it still saved nothing.
- Validation of the adopted set: node clock 10+0.1 (NodeTime 1782 vs
  1761), oci1, concurrency 44, SPRT [-10, 0]: Elo +0.48 +/- 3.73 (nElo
  +1.14 +/- 8.93), 5816 games, W 1108 L 1100 D 3608, pentanomial [18,
  436, 1987, 454, 13], LLR 2.96, H1 accepted.
- Verdict: adopted (`316a4bd`): short lists by plain loop, unchecked
  history reads, and the per-type generator (no slower anywhere, -1.1%
  cycles on the E-cores where Nimue generates data). Rejected: the
  `see_ge` skip, branch `experiment/see-floor` (with the monotonicity
  test).
- To extend: none of the exact rewrites tried here came near the +10%
  asked for, and the remaining hot lines are lookups and loads. The largest
  remaining costs per node are the hash probe's memory latency in
  `search` and `qsearch` (prefetched already, but only one move ahead) and
  the network. Bench speed also includes `new_game` (about a tenth of
  bench time on a P-core), which games do not pay per move: bench nodes
  per millisecond understate a game's speed-up a little for any change
  that leaves `new_game` alone.

### Hash table in 32-byte clusters (Stockfish layout), 2026-12-16

- What: three 10-byte entries per 32-byte cluster (8 bytes of data and a
  16-bit check: hash bits the cluster index does not use, XORed with a fold
  of the data, so torn writes still fail), instead of four 16-byte entries
  with full 64-bit verification per 64-byte bucket. 1.5 times the entries
  in the same memory. Replacement (depth minus 8 x age, same-key rules),
  the PV bit, bounds and the child-key prefetch were already in `main` and
  stayed the same.
- Measured: bench 1233798 (main 1233796); bench speed the same (Nimue
  P-core cycles +0.05%, E-core +0.09%; oci1 1769 vs 1771 nodes/ms;
  caelestia 3802 vs 3785). Hit rate, bench positions: depth 13, 16 MB:
  42.80% vs 42.80%; depth 16: 16 MB 41.86% vs 41.93% (main), 4 MB 42.13%
  vs 41.81%, 1 MB 40.07% vs 38.77%. False matches from the 16-bit check
  (diagnostic build with full keys): 24 per 4.07M probes at 16 MB depth
  16, 64 per 7.81M at depth 18; 1 MB: 107 per 4.27M, 270 per 8.24M.
- Node clock 10+0.1, equal NodeTime for both (speeds equal):
  - Hash 16, oci1 (NodeTime 1770), SPRT [0, 10]: Elo -2.73 +/- 5.53
    (nElo -5.86 +/- 11.85), 3304 games, W 608 L 634 D 2062, pentanomial
    [18, 307, 1022, 293, 12], LLR -2.97, H0 accepted.
  - Hash 32, caelestia (NodeTime 3790), SPRT [0, 10]: stopped at 671
    games, W 120 L 132 D 419 (-6.2 Elo, about +/- 13), too slow there to
    finish.
- Verdict: rejected. At these hash sizes and game lengths the table is
  not under enough pressure for more entries to matter (hit rates equal at
  16 MB), and 16-bit checks add a few false matches per million probes.
- Code: branch `tt/cluster` (`1da3754`).
- To extend: only worth retrying where the table is full: long time
  controls, many threads, or small hash; measure hit rate there first.
- Closed 2026-12-25: even in a crowded table entries pushed out cost at most 3.5% of
  the nodes, at 1,600,000 nodes and 64 MB 1.0% ("A second result for each position in the
  hash table"). A store of our own was asked with Hash 8 and lost, see the next record.

### A hash table store of our own: which result stays, which is lost (`tt/own-store`), 2026-12-25

- Date: 2026-12-24 to 2026-12-25. Damián's agent (HashAuthor), who had seen neither
  our present rule nor another engine's.
- What and why: the rule that says which entry of a full bucket is given up stands in
  the engine since the first commit and lies near Stockfish's and others'. One of our
  own was to take its place, so the question was "not weaker", not "stronger".
- Counted: 6.7 million sampled results of 44 games of our own at 200,000 and 1,000,000
  nodes a move, in tables of 1 and 8 MB that lost entries at random. A ply of depth
  makes an entry worth a third more, every search since it was written costs it about
  three plies (2 to 4), and a result met again is worth about twice a fresh one.
- The rule: a full bucket loses the least depth + 1 (+ 0 for quiescence) - 3 for each
  search since. For the same position the old result stays if it is three plies
  deeper, one ply over quiescence, and counts as new. Depth less so much a search is
  the usual form, in Stockfish, Ethereal and others; the numbers are ours.
- Before the match: 6 to 20% fewer nodes to a fixed depth (sums, 1 MB; 6% with 128 MB
  too), but at 100,000 nodes a move no better (error +0.19 +/- 0.34), and in two of
  five settings a worse score at the same depth. Fast games at 20,000 nodes a move:
  +1 +/- 16 (1 MB) and -6 +/- 15 (64 MB), 800 each.
- Match: `0ed2883` (bench 1418509) against main `943f859` (1389273), node clock 10+0.1,
  Hash 8, 2,800 games in full, run 51707455420: **-6.7 +/- 5.7**, 727 wins, 781 losses,
  1,292 draws, Ptnml [3, 291, 868, 233, 5], LLR -2.32 of `-10 0`, so no verdict by the
  bounds; no time losses. In the games it made 0.9895 +/- 0.0012 of the base's nodes a
  second, which is about 1.7 of the 6.7. Forecast: 0 (-4 to +4).
- What it teaches: nodes to a fixed depth flatter a table that forgets. Where no hash
  move is known the search looks a ply less deep, so it gets cheaper and blinder. The
  author had said so before the match.
- Verdict: rejected in this form. Written before the match: without a verdict it goes in
  only at -2 or better here and at -3 or better at 60+0.6. The second match is not
  played; today's rule stays.
- Code: `tt/own-store` (`0ed2883`).
- To extend: done, see the second form below.

### A hash table store of our own, second form (`tt/own-store-two`), 2026-12-25

- What and why: the first form (above) kept a result that was three plies deeper. But a
  node is only searched where the old result did not answer, so it kept what had just
  failed to answer and threw the fresh answer away.
- The rule: for the same position the new result goes in; the old one stays only if it is
  deeper and says all that the new one says, or is more than twice as deep, and then
  takes the newer move and the present age. A full bucket gives up an entry as in the
  first form.
- Judged before any game by replayed traffic of the table (8 to 64 MB, 250,000 and
  1,500,000 nodes a move): it cuts more trees than today's rule in every stream (12.95
  against 11.50% at 8 MB, 22.12 against 18.29% at 64 MB) and, unlike the first form, its
  estimates lie more often on the right side of the window.
- Match: `3e46cd0` (bench 1335421) against 0.3.1's `b132dda` (1213486), node clock 10+0.1,
  Hash 8, 2,800 games in full, run 51768771957: **-2.5 +/- 5.9**, 674 wins, 694 losses,
  1,432 draws, Ptnml [5, 291, 824, 279, 1], LLR -0.09 of `-10 0`; no time losses. It made
  0.9929 +/- 0.0011 of the base's nodes a second, about 1.2 Elo at this clock.
- What it teaches: more cuts in replayed traffic did not become strength either.
- Verdict: inconclusive, not adopted. The rule was written before the match: it goes on to
  60+0.6 only from -2 or better. It missed that by half an Elo, less than the margin,
  and the rule stands; today's store stays.
- Code: `tt/own-store-two` (`3e46cd0`).
- To extend: the same rule without its loss of speed.

### Generator fixed costs

- Date: 2026-12-15. About 6% of generator time was per search or per game.
  Streaming stores for the per-game table clear, zeroing only the root
  moves' counters, `key_after` for side positions: 2.3% fewer cycles per
  record on one thread, 2.6% on four; output byte for byte the same.
  Adopted (`c2b61f9`).

### Trainer speed

- Date: 2026-12-14 and 2026-12-15. Dense matrix products: 2.9 times faster
  (3.0M -> 8.6M positions/s at 256 hidden), gradients identical to 1e-16
  (`d9d637c`). `torch.compile`, CUDA graph and fused AdamW: 1.8 to 3 times
  the positions per second on a busy Nimue, same held-out loss
  (`fc1f2bf`). Adopted.

### Trainer: king buckets as row sums

- Date: 2026-12-16. With several king buckets the dense product needed the
  positions split by bucket, whose counts the host read every step, so
  such steps ran eagerly (no `torch.compile`, no CUDA graph). Now a bucketed
  first layer sums the picked weight rows in a Triton kernel and its
  gradient adds into them atomically (`train/sparse_rows.py`); the step is
  compiled and recorded. torch's `embedding_bag` (same sum) was slower than
  the split: 2.26M positions/s.
- Measured on Nimue at full power, 768 hidden, 4 buckets with a shared part,
  batch 16384: 2.61M -> 5.82M positions/s (2.23x) in memory, 5.68M with the
  disk loader; 1 bucket, unchanged code, 6.37M. Gradients against the split
  within 7e-7 relative. 3 passes over gen0+gen1 (16.5M positions), held-out
  loss: split 0.006583 (seed 1) and 0.006566 (seed 2); row sums 0.006552 and
  0.006575 (seed 1, two runs: the atomic additions are not bit-reproducible)
  and 0.006542 (seed 2). Exported files have the same header and size; the
  engine reproduces them exactly. One bucket keeps its dense path, and
  `--eager` keeps the split, so earlier networks still reproduce bit for bit.
- Verdict: adopted.

### Trainer: held-out loss measured less often on large data

- Date: 2026-12-17.
- What and why: every 2,000 steps (32.8M positions) the trainer ran the
  whole held-out set through the network to print its loss. The held-out set
  is 2% of the data, so on 6.07B records it is 44.3M positions: more
  positions read than trained between two prints. `bigdata` (same data,
  format 2) took 4.9 h that way. With more than 16M held-out positions the
  loss is now measured every 20,000 steps (and at the end); the lines in
  between print `-`. Reading the loss changes no weight.
- Measured: `qs768kb4-big` (format 3, 768, 4 buckets, 6.07B records) on
  Nimue's 4090 beside datagen, the same run started twice. Before: 2.92M
  positions/s at step 34,000. After: 6.1M at step 20,000, 5.76M at step
  40,000. Training loss at the same steps, before / after: step 2,000
  0.007431 / 0.007423, step 10,000 0.005739 / 0.005736, step 20,000
  0.005717 / 0.005727, step 30,000 0.005727 / 0.005732: the difference two
  runs of one seed show anyway (the bucket sums are not bit-reproducible).
  Held-out at step 20,000: 0.004101 / 0.004105.
- Verdict: adopted. A run on all data takes about 2.4 h instead of 4.5 h.
- Code: this commit (`train/train.py`); the same change in the trainer copy
  that trains format 3 (Nimue `~/checkouts/netformat-fv`).

### Start-up time and worker memory

- Date: 2026-12-14. M2: launch to `--version` 435 -> 5.1 ms; bench 13
  3.871 -> 3.893M nps with identical output, within noise. Adopted
  (`6e4889d`).

### Thread start and cache-line changes (unfinished branch)

- Date: 2026-12-14.
- What: shared fixed-node budgets, staggered Lazy-SMP starts,
  cache-separated node counters, thread and hash defaults from the
  machine.
- Result: M2, four positions, depth 14: 1/2/4/8-thread medians
  3.88/7.72/15.08/21.40 against 3.89/7.86/15.43/21.64M nps; no strength
  test.
- Verdict: not taken into `main` (superseded or unverified).
- Code: branch `unfinished-search-review-20261214` (`3eaa716`, deleted on
  GitHub).

### Machines with several memories and hundreds of threads (`feature/big-machines`)

- Date: 2026-12-24.
- What and why: large events play on servers with more than one processor,
  each with a memory of its own. When a search has more threads than the
  largest NUMA node (Linux) or processor group (Windows) has processors, the
  threads are spread over the nodes, each node gets a copy of the network,
  every worker's tables lie at its node, and the hash table is interleaved.
  Everything else is left to the system, as is any step it refuses. Hash
  tables are made and cleared by several threads. More than 16 helpers are
  started by a thread of their own, so that the main one begins at once. At
  most 1,024 threads, before 512.
- Measured on an M2 with 8 cores, other work beside it, builds in turn:
  - Bench unchanged, instructions +0.01% (medians of 5); bench unchanged on
    x86-64 too (Rosetta).
  - 4 threads, Hash 1024: table made in 65 ms against 111, a new game 22 ms
    against 108 (medians of 3).
  - 200 threads: the first line after 3 ms against 229; `go movetime 100`
    answers 74 +/- 43 ms earlier (40 pairs). With 64 threads 3 +/- 14 ms
    later, with 24 threads 1 +/- 4: no difference.
  - `stop` to `bestmove`: no difference shown. It took 26 to 39 ms with 200
    threads, 25 to a core, for both builds.
  - A thread costs 5.0 MB of memory, as before.
  - A table of 1 TiB (2^34 buckets), empty but for 500 entries, finds them
    all.
- Not measured: anything on a machine with more than one memory. That part
  is type-checked for Linux and Windows and tested with invented nodes only.
- Verdict: open until a machine with two processors shows more nodes per
  second above one processor's threads. If it does not, the binding goes.
- Learned: the standard library of Rust writes the zeros of an aligned
  `alloc_zeroed` itself, except on Windows. A "sparse" table made with it is
  not sparse.
- Code: `src/machine.rs`, branch `feature/big-machines`.

### Threat inputs v2: engine and trainer speed, second round

- Date: 2026-12-18.
- Engine (`speed/thr-apply`, all exact: threat bench 1019208 with
  `v-thr-lab100`, plain 1137055; `cargo test --release --features threats`
  on NEON and AVX2): row kernels without the per-call list of (rows,
  sign), +1.7% ARM, +1.4% x86; AVX2 tiles of twelve registers, +3.6% x86;
  x86 prefetch of each threat row once its index is known, +1.5% x86.
  Together on an idle EPYC 7763 (9 alternating runs): 1.302M -> 1.366M
  nps, 0.614 -> 0.644 of the plain build. What is left is loading the
  rows; with all threat rows folded into 64 (L1) the build still runs at
  0.656, so memory is about a tenth of the cost.
- Change finding (`speed/thr-find`): it costs 4-5% of a node. A NEON
  gather of the squares around the changed one (lanes) -2.7%, finding the
  changes lazily at evaluation -3.6%, reading the board in place -1.8%;
  none kept. The byte-permute form probably needs 64-byte permutes
  (AVX-512 VBMI).
- Small pages: the 46 MB threat table without transparent huge pages
  (as a Windows tester runs it) costs 1.3% (1.354M -> 1.336M, x86, 9
  runs each); the plain build is unchanged.
- Trainer (`speed/thr-trainer`): threat search as one Triton kernel for
  both views in int32 (3.38 -> 0.67 ms a step), both sides' threat rows
  added in one call (8.17 -> 4.89 ms), AdamW with the 100/255 clip fused
  for the threat rows (5.21 -> 3.78 ms). 0.76M -> 1.10M positions/s
  without a teacher (A10G), 0.54M -> 0.74M with the labeller (A10); 3.9M
  on an H100 with the labeller (plain 5.95M). Old and new finder identical
  on 300,000 records at widths 96 and 16; optimiser bit-equal to torch's
  fused AdamW plus clamp over 30 steps; held-out loss within the old
  run-to-run spread.
- Code: all three on `speed/threats-all`; details in its
  `docs/threats-v2.md`.

### Two sources, one build folder: cargo hands out the old program (2026-12-27)

- Date: 2026-12-27. Found by Alex's agent (SpeedNight); it caught SixLong and SixthNight the same night.
- **What happens:** two source trees in different folders, the same `--target-dir`, the same flags. Cargo (1.100) takes
  them for one package and looks only at the dates of the files. A tree unpacked by `git archive` or copied with
  `rsync -a` keeps old dates, so cargo says "fresh" and hands out the program built from the OTHER tree. No warning.
  With an exact speed-up the bench is the same, so nothing tells.
- What it did: a race of a program against itself read -0.03 and -0.02 +/- 0.14% and looked like "worth nothing"; a run
  of the tests passed with an old test program, and the true one had a failure; two switches were called different that were the same.
- **How to see it:** the machine code of the two programs is equal byte for byte (`objcopy -O binary --only-section=.text`), or the
  instructions a node agree to the last digit.
- **Cure:** a build folder for each source, or `touch src/*.rs build.rs` before each build. A pass of the tests counts only
  from a folder of its own. Our match scripts build each side in a folder of its own and were not touched by it.
- Verdict: noted.

### A trainer that left out its own options without a word (2026-12-27)

- Date: 2026-12-27. Alex's agent (RecipeLead).
- At a first layer whose width is no multiple of 256 the trainer fell back to an old, slow path, and that one ignores
  `--lr-head`, `--lr-threats`, `--decay-inputs` and `--decay-threats`. Nothing in the log says so. Networks of 128, 384, 640 or 896
  products trained with one of these never had it: look at the width before a conclusion rests on such a run. Those of
  768, 1,024 and 1,536 are sound.
- The mend: steps of 128 in `train/sparse_rows.py`. Every row then takes the fast path; outputs identical on 4,096 rows at 128
  and at 768 wide, gradients equal to 8 in 10 million, and 3 to 5 times as fast. Not in `main` yet.
- Found with it: 233 empty records (no piece on the board) at the ends of three data files among 7.7 billion. The
  fast path adds nothing for them, the old one stops. At most 45 of the 1.23 billion rows of the small form are such.
- And a label file with the scores from White's side where the trainer reads the mover's: half of the signs wrong. The network
  would have lost for a false reason, and the loss was the expected result. Correlate a new label with the rows' own score,
  White and Black to move apart, before the first step.
- Verdict: noted; the mend is open until it is in the trainer.

### Matches on GitHub Actions

- Date: 2026-12-18.
- What and why: the repository is public, so Actions on standard runners
  cost nothing (20 jobs at once, 4 CPUs each, 6 hours a job). Each job
  builds both sides, checks their benches, measures each side's speed
  (7 interleaved benches, NodeTime = median nps / 1000) and plays its own
  slice of book v4 at a node clock; `scripts/gha_match.py combine` adds
  the shards' pentanomials and prints Elo, nElo and the normalised SPRT's
  LLR.
- Measured: runners differ per job (EPYC 9V45 3.16M nps, Xeon Platinum
  8573C 2.02M, EPYC 9V74 2.71M, Xeon 6975P-C 2.67M on the plain build);
  each shard charges both sides on its own CPU. At 10+0.1 about 290
  games an hour per runner; about 50 an hour at 60+0.6 (estimate). The
  combiner reproduces fastchess 1.8.3's numbers on Ptnml [9, 157, 549,
  206, 10] (Elo 9.52 +/- 7.65, nElo 19.66 +/- 15.78, LLR 2.96).
- Verdict: adopted. Code `a2ab501`; README, "Matches on GitHub Actions".

## Built or proposed, never measured

Ideas with code but no result, or only proposed, so that nobody takes
them for tested. Sources in `docs/search-audit.md` and our private notes.

- Closed unplayed on 2026-12-25: the search they were written for is gone, and the new
  one counts depth in 1/1024 ply, knows the fifty-move counter in its hash key and has
  tuned terms for singular moves. Built 2026-12-22 from a reading of our search against
  six others, not measured (each one commit on `e2e0968`, tests pass; a fifth, the singular
  search that leaves its node undisturbed, was played, see Search):
  `test/sing-long` (more singular extension, for long clocks), `test/lmr-smooth` (reductions in 1/1024 ply
  shifted to an equal tree; the earlier `f_lmr_frac` had also shrunk the tree
  by a quarter), `test/key50` (fifty-move steps in the hash key),
  `test/sib-gap`.
- Built, not measured: `openings2` (eight-ply openings filtered by our
  search, `bdf2bd0`); endgame bitbases KPK/KRK/KQK (unfinished branch,
  never verified); CCRL build flags `x86-64-v3` without BMI2 (`c88620b`;
  fixed a software popcount); default `Hash` 256 MB (`eb9aca6`); a book
  that draws less, `OPENINGS=v3` (2026-12-16: one side 90 to 130 cp ahead
  after a 10,000-node search; the same 0.2.6 build on both sides at 5,000
  nodes drew 30.0% of 300 games on it against 36.7% on v1, WL/DD 2.33
  against 1.73). Whether it needs fewer games per SPRT is not measured:
  G5's SPRT on v3 drew 15% and decided in 2,242 games where G1's on v1
  drew 63% over 8,192, but those were different patches, so they do not
  measure the saving; that needs the same known gap on each book.
- Measured outside `HISTORY.md`, 2026-12-15: a network head beyond one
  layer (pairwise product, then 16x32 or 32x32 hidden layers; ArchHead):
  held-out loss 3-4% lower and +15.5 to +32.1 at equal nodes, but -19.6
  to -52.7 at equal compute (1010 games each, 30,000 nodes against the
  single layer at its extra node count), because the head costs about as
  much as the whole single-layer evaluation. Rejected for now; code
  `c4afe94` on Nimue in `~/checkouts/archhead`, not in `main`. To extend:
  if the evaluation gets slower anyway (wider first layer), the head's
  relative cost falls.
- Proposed, not built: low-ply
  history; quiescence move-count pruning; less time on a found mate and a
  best-move-change count that halves;
  16-bit hash keys; starting games where the network is wrong; learning
  from where the search overrules the evaluation; a larger teacher network
  of our own; weighting newer data up; looser
  openings in data generation; higher
  node budgets at multi-billion scale.

### Opening diversity in data generation (`datagen ... dfrc N`), 2026-12-16

- What and why: we score about 85 Elo worse against modern NN engines than
  against classical ones; one suspect is that every training game starts
  from the standard position (then 8-9 uniform random plies, kept within
  300 cp by a `nodes` search, which `datagen` already did by default).
  Top engines mix in double Fischer-random (DFRC) starts. `dfrc N`: N games
  in a thousand start from an independent Chess960 back rank per side, then
  take the same random plies and opening filter. No castling in those games:
  `Position` castles only from e1/e8 with a/h rooks (flags, `CASTLE_MASK`,
  FEN parser, UCI notation), and proper 960 castling would touch movegen,
  `is_pseudo_legal` and UCI for a feature only data generation needs. The
  records carry no castling rights, so the format and the trainer are
  unchanged. Default 0: no extra random draws, bench unchanged (1066889).
- Check (Mac M3, 4 threads, 1250 nodes, seed 7, ~150k records each):
  `dfrc 1000` gave 0 invalid records (kings match bytes 28/29, no pawns on
  the back ranks), 1464 distinct back-rank pairs in 1464 games (standard:
  490 distinct first positions in 1376 games); quiet-score sd 426 against
  404, median |score| 181 against 157, |score| >= 1000 4.7% against 3.9%,
  draws 20% against 25%, 103 against 110 records per game, 5638 against
  5297 records/s. Sane, slightly wider.
- Fleet: from 2026-12-16 ~21:30 CET oci1-oci4, aws-a1, aws1-aws8, gcp1,
  gcp2 and caelestia run `nodes 1250 siblings 500 sibnodes 625 dfrc 250
  moves` (a quarter of the games DFRC) with a build of `22a82d1` plus this
  option (bench 1113152, the same engine that wrote oci4's and aws's
  `-n1250-` files since 16:12 CET). Files are named `*-n1250-dfrc250-*`.
- A/B: train two equal small nets (same recipe, seed, steps, equal record
  counts), one on `*-n1250-dfrc250-*` files, one on `*-n1250-*` files from
  the same bench-1113152 build (oci4 from 20261216T161206Z on, aws1-8 from
  T1431), then a node-clock match between them on an ARM machine. Until it
  is decided, keep `-dfrc250-` files out of other trainings (glob them out).
- Result (2026-12-17, Alex's agent, run in Nimue `data/runs/20261217-dfrc/`):
  two 768 nets of 0.2.6's recipe, 4 passes: `ab-std-768` on 50 `-n1250-`
  files (798M records), `ab-dfrc-768` on 10 `-dfrc250-` files (687M of
  6.4B; the counts were not equal, dfrc has 14% fewer). Both reproduced
  exactly by the engine on 200 positions. Held-out loss 0.002998 against
  0.003084, on different held-out sets, so not comparable. Then 600 games
  `dfrc` against `std` at 5+0.05 real clock, book v1, Nimue fast cores
  (not the planned ARM node clock): **+1.2 +/- 14.7** (nElo +2.2 +/- 27.8),
  W 127 L 125 D 348.
- Verdict: inconclusive. No sign of harm with 14% fewer records, no sign
  of a gain either; 600 games cannot see the few Elo that diversity could
  bring. They stayed out of trainings, and the 1,250-node `-dfrc250-`
  files were deleted on 2026-12-23: a repeat needs new games.

### More deep data (`bigdata`) and 16 mirrored king buckets (`kb16`), 2026-12-16/17

- What and why: `kbdeep-all` (0.2.6) went +28 -> +35 from 774M to 1.84B
  records without flattening, so (1) the same recipe on all deep data now
  on Nimue, and (2) the top engines' input layout: 16 king buckets over
  the half-board with horizontal mirroring (king on e-h mirrored), 8
  output buckets by piece count. Runs: `data/runs/20261217-bignet/` on
  Nimue (`chain.log` is the summary).
- Code (`23fa67b`): only `train.py --king-buckets 16` (map: one bucket per
  square of ranks 1-2, file pairs on ranks 3 and 4, file pairs over ranks
  5-6 and over 7-8). The engine needed nothing: `build.rs` takes the bucket
  map from the net (up to 32 buckets), output buckets were already 8 by
  piece count, and `nnue.rs` refreshes from the orientation cache whenever a
  king move changes a view's bucket or mirror. Default build and bench
  unchanged.
- Exactness, kb16 (768, shared part, a 1-pass net on `exp/plain.bin`): an
  engine of `23fa67b` built for its shape reproduces the trainer on 200
  positions exactly (`kb16-tiny2.log`); `network_updates_are_exact`
  (incremental vs fresh over 300 random games with frequent king moves)
  passes with that build.
- `bigdata`: 0.2.6's recipe (768, 4 buckets + shared part) on kbdeep-all's
  files plus every finished 1250-node file as of 20:47 CET (`all.list`,
  140 files: 6.07B training records, 44M held out), 8 passes (2.96M steps
  of 16384, about 1.6x kbdeep-all's steps). Started 21:03 at 6.1M
  positions/s. Then 600 games at 5+0.05 against v0.2.6 (EvalFile in the
  v0.2.6 binary), Nimue fast cores. `bigkb16`: the same with 16 buckets,
  after bigdata on the card, its match in an engine of v0.2.6's source
  built for the shape (`engines/v0.2.6-kb16`).
- Medium comparisons off the 4090 (same data for all: the three vivien
  1250-node files, ~840M records, 8 passes): Kaggle `med-a` (alex) kb4
  and kb16 768; Kaggle `med-b` (damian) kb8 and kb16 without the shared
  part; Modal (Damián's workspace, H100) kb16 and kb4 at 1024. Every net is
  checked for exactness on Nimue after download. Head-to-head clock
  matches (600 games, 5+0.05, v0.2.6 source built per shape): kb16-768 vs
  kb4-768, kb16-1024 vs kb16-768, kb4-1024 vs kb4-768 (`medmatch.sh`).
- Result:
  - `bigdata` (6.07B records, 8 passes): held-out loss 0.002924 (error
    against the score 0.002571), exact on 200 positions. Against 0.2.6,
    5+0.05, 600 games, Nimue fast cores: **+11.0 +/- 14.4** (nElo +21.3
    +/- 27.8).
  - `bigkb16` (same data and passes, 16 buckets): held-out loss 0.002914
    (error 0.002559), exact on 200 positions, a 18.9 MB net against 4.7
    MB. Against 0.2.6, same conditions: **-14.5 +/- 13.1** (nElo -30.8 +/-
    27.8). The lower loss did not pay at the board; the larger net is the
    likely cost (its engine was benched in night mode, so no speed ratio
    is quoted).
  - Medium comparisons: none produced a net. Both Modal runs failed at
    startup (the third vivien file's upload was reset, `IndexError: 3`);
    Kaggle `med-a` and `med-b` exited after about 10 s (`med-a`: its data
    path was not in the dataset, `FileNotFoundError`).
  - Instead, a Kaggle screen (Alex's agent, 2026-12-16 night, both
    accounts' T4s, `morumori-train-small`: 151M records, 8 passes, all
    nets exact on 200 positions), held-out loss: 8 buckets shared 768
    **0.003236**, 16 shared 768 0.003273, 16 shared 1024 0.003305, 16
    without the shared part 768 0.003519. No games played.
  - `bigdata` inside `main` (EvalFile) against `main` with its own net,
    10+0.1 real clock, 600 games, book v1, oci6: **+8.1 +/- 13.2** (nElo
    +17.1 +/- 27.8), W 124 L 110 D 366. Same direction as against 0.2.6,
    still not significant.
  - The deciding SPRT (2026-12-17): `bigdata` against `main`'s own net, both
    through `EvalFile` in `main` (`d6ad8e1`), real clock 10+0.1, Hash 64,
    book v3, 12 at a time, oci6, bounds `0 20`: **+1.8 +/- 3.6** (nElo +5.5
    +/- 10.8), 3,984 games, W 1741 D 523 L 1720, Ptnml 8, 185, 1580, 216, 3,
    LLR -2.98, H0 accepted.
- Verdict: `bigdata` rejected for `main`: 3.3 times the data at 1,250 nodes
  bought at most a few Elo in format 2 at 768 wide (the first 600-game
  results, +11.0 and +8.1, were within their margins of this). 16 buckets
  rejected for now: no gain at the board on 6B records, and worse than 8
  buckets in the small screen.
- To extend: 8 buckets with the shared part on all data (the small
  screen's best), played against `bigdata`.
