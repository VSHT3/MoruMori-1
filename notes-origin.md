# Where the numbers come from

Base: `b28f9a2` (bench 1247007). Counted on 2026-12-23 in our own self-play
from book v4, 300,000 nodes a move, one worker a side, tables warm. At
sampled nodes a forked copy of the process answered what another search
would have said there (branch `own/three-count`, `src/search/count.rs`).
Set A: 60 games (seeds 1000-1314), to derive. Set B: 45 other games (seeds
3000-3014, 3100-3114, 3300-3314), looked at once, after rule and numbers were fixed.
Errors are by game. The predictions and killing lines were written before
the results. No source, notes or formulas of another engine were used.

## ProbCut: depth of the confirming search (`probcut_look`, `probcut_sure`)

- Counted: each capture that passed quiescence, confirmed at every depth from
  1 to two less than the node, and the whole node searched at full depth.
  "Wrong": the proof holds, the full search stays below beta. "Cost": nodes
  of the proof, and of the full search where the proof fails.
- Form: on A the full search contradicted quiescence in 0.18% of the
  captures. It was wrong at leads up to 300 centipawns and hardly ever above
  (0.01%), with no clear trend by node depth. So the proof
  depends on the lead, not on the depth of the node.
- `probcut_look = 2` and `probcut_sure = 200`: of 84 simple forms the
  cheapest among those whose error on A was not above that of "four plies less"
  (0.070% against 0.077%). One ply, or none from a lead of 150, was cheaper and
  erred more. Chosen among many on A, so only B counts:

  | Set | nodes saved | wrong, rule | wrong, four plies less | change |
  |---|---|---|---|---|
  | A | 57.1 +/- 1.0% | 0.070% | 0.077% | -0.008 +/- 0.023 |
  | B | 59.0 +/- 1.2% | 0.051% | 0.037% | +0.014 +/- 0.017 |

- The saving is of these searches alone, 4.8% of all nodes. B does not
  exclude that the rule errs twice as often.
- `min(depth - 2)`: not counted. It keeps the proof shallower than the search
  of the capture it is to save, whatever tuning does to `probcut_look`.
- Whole iterations: 1,519 of them in 32 more games, finished with and without the
  rule: nodes -0.7 +/- 0.4%, same move as searches of 3,000,000 nodes
  +0.2 +/- 0.2%.

## A quiet move that needed a second look: no rule

- Counted: 105 games, about 1.7 million answers: does the move cut again at the next
  visit of the same position, of a node with the same grandparent, of one
  with the same previous move?
- At the same position yes (74% against 42% for late moves that held at
  once, both sets). At nodes with the same grandparent, which were to decide,
  36.8 +/- 0.5% against 36.5 +/- 1.7% on A and 36.2 +/- 0.5% against 33.7 +/- 0.9% on B.
- At equal history and depth, log odds against late moves that held at once:
  +0.112 +/- 0.066 on A (below the 2 standard errors asked for), +0.199
  +/- 0.039 on B. A lesson 75% larger, derived on A, was to bring the
  coefficient against all other moves to zero; on 30 held-back games
  +0.122 +/- 0.034 was left.

## The line of the hash move on a principal variation: no rule

- 24 to 27 times in a search of 300,000 nodes the hash move of a
  principal-variation node goes to quiescence before the iteration's depth.
- One ply more brings its score nearer to that of eight plies by 0.31 +/- 0.05
  centipawns (A and B alike), of an error of 5.2 and 5.6; the score moves by more than
  20 centipawns in 1.3% and 1.2%.
- Whole iterations: 1,825 of them in 40 games, finished with a least depth of 1, 2
  and 3 for that move: same move as searches of 3,000,000 nodes -0.05 +/- 0.21,
  +0.05 +/- 0.16 and -0.05 +/- 0.21%. Asked for were 2 standard errors.
