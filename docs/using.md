# Using MoruMori-1

```
cargo build --release
```

The binary is `target/release/MoruMori-1`. It is built for the CPU it is compiled
on (`target-cpu=native`, see `.cargo/config.toml`).

| Command | What it does |
|---|---|
| `MoruMori-1` | Speaks [UCI](https://www.chessprogramming.org/UCI) on standard input/output, for use in a chess GUI (Cute Chess, En Croissant, Arena, ...). |
| `MoruMori-1 play [white\|black] [time <secs>]` | Play against it in the terminal. Moves are typed as `e4`, `Nf3`, `O-O` or `e2e4`; `help` lists the other commands. |
| `MoruMori-1 bench [depth]` | Searches a fixed set of positions and prints the node total and speed. The node total changes whenever search behaviour changes. |
| `MoruMori-1 perft` | Move-generator self-test against known node counts. |
| `MoruMori-1 datagen <file> ...` | Plays self-play games and writes training positions (see [training](training.md)). |

UCI options, as a chess app shows them:

| Option | What it does |
|---|---|
| `Hash` | Memory for remembered positions, in MB (default 256). |
| `Threads` | Processor threads to think with (default 1). |
| `MultiPV` | How many of the best moves to show, each with its score and line (default 1, at most 218). More lines cost depth, so leave it at 1 for games. |
| `Move Overhead` | Milliseconds kept back on every move for the app and the system (default 30). |
| `EvalFile` | A network file to use instead of the built-in one; `<none>` switches to the hand-written evaluation. |
| `NodeTime` | For testing only: when set, the engine counts that many nodes as one millisecond and keeps its own clock for the game, so a match on the clock is immune to machine load. Leave it at 0. |
