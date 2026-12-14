# Morgana

A chess engine written from scratch in Rust: its own move generator, search,
evaluation network and network trainer, with no code or weights taken from
other engines. The network learns only from games Morgana plays against
itself.

## Using it

```
cargo build --release
```

The binary is `target/release/morgana`. It is built for the CPU it is compiled
on (`target-cpu=native`, see `.cargo/config.toml`).

| Command | What it does |
|---|---|
| `morgana` | Speaks [UCI](https://www.chessprogramming.org/UCI) on standard input/output, for use in a chess GUI (Cute Chess, En Croissant, Arena, ...). |
| `morgana play [white\|black] [time <secs>]` | Play against it in the terminal. Moves are typed as `e4`, `Nf3`, `O-O` or `e2e4`; `help` lists the other commands. |
| `morgana bench [depth]` | Searches a fixed set of positions and prints the node total and speed. The node total changes whenever search behaviour changes. |
| `morgana perft` | Move-generator self-test against known node counts. |
| `morgana datagen <file> ...` | Plays self-play games and writes training positions (see below). |

UCI options: `Hash` (MB), `Threads`, `Move Overhead` (ms) and `EvalFile`
(a network file to use instead of the built-in one; `<none>` switches to the
hand-written evaluation).

## How it works

**Board and moves** (`src/position.rs`, `src/attacks.rs`). Bitboards, with
slider attacks looked up through PEXT (or magic multiplication on CPUs without
BMI2). Positions are small values that are copied rather than unmade. Move
generation is staged (captures and promotions, then quiet moves) and legality
is checked with pin and check masks.

**Search** (`src/search.rs`). Iterative-deepening principal variation search
with aspiration windows and a shared lock-free transposition table
(`src/tt.rs`). Threads cooperate only through that table (Lazy SMP). Move
ordering uses the hash move, static exchange evaluation, a killer move, and
butterfly, capture and continuation history tables. Pruning and reductions:
null move with verification, reverse futility, razoring, ProbCut, late move
reductions and pruning, futility, history and exchange pruning, singular
extensions with multi-cut and negative extensions, internal iterative
reductions. Static evaluations are adjusted by correction history keyed on
pawn structure and each side's non-pawn pieces.

**Evaluation** (`src/nnue.rs`, with `src/eval.rs` as the hand-written
fallback used to bootstrap the first network). An efficiently updatable
neural network: each side's view of the board is a set of piece-square
features, mirrored so the viewer's king is on the queenside half; the
features are summed into an accumulator that changes by a few additions per
move, and an output layer chosen by piece count produces the score.
Accumulators sit on a per-ply stack and are updated lazily, so nodes that are
cut off before evaluating cost nothing.

## Training the network

```
morgana datagen data/gen.bin threads 30 nodes 5000     # self-play games
uv venv .venv && uv pip install --python .venv/bin/python torch numpy
.venv/bin/python train/train.py --data data/gen.bin --out nets/new.nnue
```

`datagen` starts each game with a few random moves, then plays with a fixed
node budget per move and records quiet positions with the search score and
the game result. `train/train.py` fits the network on a GPU, writes it in the
engine's integer format and then checks that the engine reproduces the
trainer's integer arithmetic exactly on sample positions. A network placed at
`nets/morgana.nnue` is built into the binary.

## Testing

```
cargo test --release                 # unit and consistency tests
cargo test --release -- --ignored    # full-depth perft
scripts/sprt.sh <new> <base>         # is a change an improvement? (needs fastchess)
scripts/elo.sh                       # strength against rating-limited Stockfish
```

The tests include an exhaustive check that the hash-move validator accepts
exactly the moves the generator produces (all 65,536 encodings, over
thousands of positions), legality against make-move, incremental hashing
against recomputation, exchange evaluation, and forced-mate and draw
recognition. Search changes are accepted on match results (sequential
probability ratio test), not on intuition.

## Contributing

1. `cargo test --release` must pass, and `morgana perft` must print `ok` for
   every position if you touched move generation.
2. `morgana bench` prints a node count that acts as a fingerprint of the
   search. A change meant only to speed things up or tidy the code must leave
   it unchanged; a change to search or evaluation will move it, and then
   needs a match: `scripts/sprt.sh <new-binary> <old-binary>`. Put the test
   result in the commit message.
3. Numbers in the search (margins, reductions, ...) live in `src/params.rs`.
   Building with `--features tune` turns each into a UCI option, so a new
   value, or a new idea behind an on/off parameter, can be tried against the
   same binary without rebuilding:

   ```
   cargo build --release --features tune --target-dir target/tune
   NEW_OPTS="option.rfp_margin=90" scripts/sprt.sh target/tune/release/morgana{,}
   scripts/spsa.py        # tune all of them at once by self-play
   ```
4. `MORGANA_NET=<file>` (or `none`) picks the network for `bench`, `datagen`
   and `play`; under UCI use the `EvalFile` option.
