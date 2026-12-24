# The local stats page

Run `python3 dashboard/server.py` with Python 3.11 or newer. It opens
http://127.0.0.1:8765/ in your browser. Stop with Ctrl+C. The page reads
the version from Cargo, refreshes results every second and checks the
public CCRL 40/15 and Blitz lists separately. Only the list downloads and
the Live view need internet access. No game data is uploaded by the server.

**Live** shows MoruMori-1's games on the CCRL testers' broadcast,
https://ccrl.live: the game being played with its clocks, evaluations and
lines, or the last one if none is on, then each tournament's table and our
finished games there, any of which opens on the board. The server asks the
site only while the view is open, at most every 5 seconds for the running
game and every minute for the tables, and reads each finished game once,
one every 5 seconds, so the first visit takes some minutes to fill in all
results. Finished games are kept in the system's temporary folder, and `≤`
before a clock means the move had already begun when the page first looked.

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
