# How it works

First in plain words, then the details for programmers, then a list of the
source files.

## In plain words

The engine does two things: it looks ahead, and it judges the positions that
it arrives at.

**Looking ahead.** It tries its moves, your replies, its replies to those, and
so on: first one move deep, then two, then three, until its time is up. Nobody
can follow every line, so it shares out its time. Moves that did well in
similar positions come first and are followed far. Moves that look poor get a
short look or none, and a short look that turns out better than expected is
repeated deeper. At the end of a line captures are played out, so that it does
not stop counting in the middle of an exchange. It remembers the positions it
has seen, because the same one often comes about by another order of moves.
That memory is the option `Hash`.

**Judging.** At the end of a line a small neural network gives the position a
score, in pawns: +1.00 is about as good as a pawn more. It sees where every
piece stands, which pieces attack which, and which pawns stand close together. On full boards it
also sees who may still castle.
There are three such networks: one for boards with 22 men or more, and for fewer men
one for boards with a queen and one for boards without. Each position asks only the
one that fits. With several threads, every second thread asks three others, which come from
another run of the training. They err in other places, and what one thread finds the others
read in the common memory.

**Learning.** The network learned from billions of positions out of games that
the engine played against itself. For each it was told how the game ended and
what a larger network of ours, too slow for playing, thinks of the position (that
one learned from the same kind of games). Its numbers were changed little by
little until its scores came close to both. All this happened before the
release: the engine does not learn while you play. It has no opening book and no
endgame tables.

**The clock.** With an increment it plans about a thirtieth of the time left for a
move with all pieces on the board, up to an eighteenth when few are left, and more
than half of the increment. When one move is clearly best it answers sooner; when
its opinion keeps changing it thinks longer.

## For programmers

**Board and moves** (`src/position.rs`, `src/attacks.rs`). Bitboards, with
slider attacks worked out line by line from tables of 9 KB. Positions are small
values that are copied rather than unmade. Move generation is staged (captures
and promotions, then quiet moves) and legality is checked with pin and check
masks.

**Search** (`src/search.rs`). Iterative-deepening principal variation search
with aspiration windows and a shared lock-free transposition table
(`src/tt.rs`), whose key also tells apart how near the fifty-move rule is.
Threads cooperate through that table (Lazy SMP), through a small one of tests of
the hash move and through one set of correction tables, which all of them teach and ask;
a lone thread has its own. The search counts
effort in 1/1024 of a ply: what is known about a node (its type, what the
hash table says, how its evaluation stands and has moved) and about a move
(its number, its history, the danger it enters or leaves, the position after
it) is added up. The sum decides how deep the first look goes and how deep a
second one; whether the move is searched at all follows from the same facts,
with those about the node counting less. The hash move is instead
measured against all others (singular extensions of up to three plies,
multi-cut, negative extensions). Whole nodes are cut by null move with
verification, reverse futility and ProbCut; single moves are left out by move
count, futility, history and exchange evaluation. Moves are ordered by the hash
move, exchange evaluation, and butterfly, pawn-structure, capture and
continuation histories, with a table of its own for the first plies. Static
evaluations are adjusted by correction history keyed on pawn structure, each
side's pieces, minor pieces and kings, and the last moves.

**Clock** (`Limits::budget` in `src/search.rs`). Without moves to go, the share
of a move is 1/22 of the clock and three quarters of the increment; the search
aims at 82% of it (`tm_soft`) and never takes more than four times the share or
60% of the clock, nor what would leave less than one and a half increments (or a
second without any) in reserve. With moves to go,
the time is shared among two moves more than are left, and one move takes at
most three times its share and half the clock. The target is then planned over
the moves that will probably come (`planned`, `portion`): searches with few men
end early and leave much of their targets, so a move may ask for some of that
now, without moves to go for 0.7 to 1.5 times the usual target (1.1 at most
without an increment). Between two depths the search
stops earlier or later than its share by how much of the effort the best move
already has and how far the score has travelled over the last depths. What the
chess app takes for itself on every move is measured and planned for
(`src/uci.rs`).

**Evaluation** (`src/nnue.rs`, `src/nnue_sparse.rs` and `src/threats.rs`, with
`src/eval.rs` as the hand-written fallback used to bootstrap the first
network). An efficiently updatable neural network: each side's view of the
board is a set of piece-square features, mirrored so the viewer's king is on
the queenside half and chosen by one of eight king buckets, plus a feature
for each threat (an attacker, its square, a target, its square; kings and some
other pairs are left out, see [threats-v2.md](threats-v2.md)) and one for every
two pawns that stand on the same or neighbouring files. The features are summed
into an accumulator that changes by a few additions per move (threats and pawn
pairs reach only its first 192 of 1,024 numbers, which keeps them small and
fast); the two halves of each side's accumulator are multiplied pairwise and a
small sparse head (16 -> 32 -> 1, one per piece-count group) produces the score
([netformat.md](netformat.md)). The bundled file holds three whole networks of this
kind. The number of men on the board, and below 22 men whether a queen is there, says
which one answers; near a border the search keeps the accumulators of both. A second file of
the same shape answers for the second thread, the fourth and so on; it is unpacked only when
there are several. Accumulators sit on a per-ply stack and are
updated lazily, so nodes that are cut off before evaluating cost nothing.
The network's file header says whether it has threat inputs, and the build
follows it. A lone king that can be mated without pawns on the board is judged by
a short rule instead (`src/eval.rs`).

## Where things are

| File | What is in it |
|---|---|
| `src/main.rs`, `src/uci.rs`, `src/play.rs` | the commands, the talk with a chess app, the game in the terminal |
| `src/types.rs`, `src/position.rs`, `src/attacks.rs` | squares and moves, the board and its moves, attack tables |
| `src/search.rs`, `src/params.rs`, `src/tt.rs` | the search, its numbers, the table of positions seen |
| `src/nnue.rs`, `src/nnue_sparse.rs` | the network: accumulators, and everything after them |
| `src/nnue_second.rs` | the second network, for every second helper thread |
| `src/threats.rs`, `src/pawn_pairs.rs`, `src/nnue_threats.rs` | the threat and pawn-pair inputs and how they are kept up to date |
| `src/eval.rs` | the hand-written evaluation |
| `src/datagen.rs`, `train/train.py` | self-play games for training, and the trainer |
| `src/relabel.rs`, `src/journal.rs` | searching recorded positions again, the log of finished games |
| `src/bench.rs`, `src/review.rs` | the fixed test search, the look for our own mistakes in a match |
| `src/cpu.rs` | the message on a processor that is too old for the build |
| `src/machine.rs` | machines with several memories: where each search thread belongs |
| `src/single.rs`, `src/web.rs`, `src/nnue_wasm.rs` | the engine without threads, in a web page, the network in WebAssembly |
| `src/library.rs`, `src/board.rs` | the engine inside an app, the board as apps and the web page ask for it |
| `src/tests.rs`, `src/chess960_tests.rs`, `tests/uci.rs` | the tests |
| `src/slow.rs` | the rules of chess a second time, simple and slow, for the tests to compare with |
| `build.rs` | builds the engine for the shape of the bundled network, and says who has the second one |

A good way in is `src/position.rs`, then `search` and `qsearch` in
`src/search.rs`. Before you change something: [CONTRIBUTING](../CONTRIBUTING.md).
