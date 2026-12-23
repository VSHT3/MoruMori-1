# How it works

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
