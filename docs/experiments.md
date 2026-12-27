# Ten experiments

We test every idea in games between the old and the new version, and most ideas
lose. Here are five that worked and five that did not. The full record, with every
idea we have measured, is in [EXPERIMENTS.md](../EXPERIMENTS.md).

The numbers are Elo points won or lost, with the margin of error. Each test had its
own opponent and clock, so they do not add up.

## Five that worked

| Idea | Elo | Games |
|---|---|---|
| **Care less about who won.** The network learns from a score for each position and from the result of the game. We cut the share of the result from a half to a tenth, and trained on more games. | +200 ± 34 | 300 |
| **Learn fast, slow down later.** Training started with bigger steps that shrank along a curve. This version also had more games and a fix to its output. | +167 ± 27 | 300 |
| **A wider network with more to learn from.** Its main layer went from 512 numbers to 768, and it learned from 377 million positions. | +72 ± 16 | 600 |
| **Finish on the newest games.** The last stage of training used only games of the newest version. | +50 ± 15 | 476 |
| **Three networks.** One is for full boards, one for emptier boards with a queen and one for emptier boards without. | +12 ± 7 | 2,000 |

## Five that failed

| Idea | Elo | Games |
|---|---|---|
| **Finish on results alone.** The last stage of training learned only from who won. | −21 ± 7 | 2,000 |
| **Ask an expert now and then.** A slower, better judge scored a few positions, and every position below them took over its correction. For the test, a short search of our own was the judge. | −298 ± 12 | 2,000 |
| **Give up on some moves sooner.** By our first count the new rule was cheap. Counted again after the match, it was wrong about 24 times as often as the old rule at depths 8 to 10. | −77 ± 5 | 4,000 |
| **An even wider network.** With 1,536 numbers in its main layer it searched about a fifth fewer positions a second. We stopped the test early. | −23 ± 11 | 908 |
| **The average of two networks.** It won 13 ± 6 when both sides could search the same number of positions. In a real game it runs at 69% of the speed, and that costs about 35. | −22, calculated | |

## What we learned from them

Quick tests can mislead. One change to the search won 43 ± 20 when each side could look
at 20,000 positions a move. On a real clock it won nothing (−0.1 ± 4.9).
