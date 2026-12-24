# Using MoruMori-1

```
cargo build --release
```

The binary is `target/release/MoruMori-1`. It is built for the CPU it is compiled
on (`target-cpu=native`, see `.cargo/config.toml`). How to build it for other
systems and processors, and where it was tried: [platforms](platforms.md).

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
| `Clear Hash` | A button: forget everything seen so far. The game and its clock go on. |
| `Threads` | Processor threads to think with (default 1). |
| `MultiPV` | How many of the best moves to show, each with its score and line (default 1, at most 218). More lines cost depth, so leave it at 1 for games. |
| `Ponder` | Tells the engine that the app may let it think on the opponent's time. Nothing else changes: the app starts and ends that thinking. |
| `UCI_ShowWDL` | Shows beside every score how many of 1000 such games the side to move wins, draws and loses (`score cp 78 wdl 503 496 1`). The numbers come from 4,000 games of our own versions against each other at 60 seconds and 0.6 a move, by score and number of men; against other opponents or at other speeds more games are decided. For display only: the engine does not play by them. |
| `Move Overhead` | Milliseconds kept back on every move for the app and the system (default 30). What a slow app takes beyond that, the engine measures during the game and plans with, so there is no need to raise it. |
| `EvalFile` | A network file to use instead of the built-in one; `<none>` switches to the hand-written evaluation. |
| `NodeTime` | For testing only: when set, the engine counts that many nodes as one millisecond and keeps its own clock for the game, so a match on the clock is immune to machine load. Leave it at 0. |

What `go` understands: `depth`, `nodes` (of all threads together),
`movetime`, the clocks (`wtime`, `btime`, `winc`, `binc`, `movestogo`),
`infinite`, and

- `searchmoves <move> <move> ...` looks only at these moves,
- `mate <n>` goes on until it sees a mate in n moves or fewer, for either
  side. It cannot show that there is none: then it runs until `stop`, or
  until a depth, time or node limit given with it,
- `perft <depth>` counts the positions after that many plies, move by move.
- `ponder` thinks about the position after the reply that the engine expects
  (`bestmove e2e4 ponder e7e5`), while the opponent is still thinking. There
  is no answer and no time limit until `ponderhit` (the opponent played it;
  the clock starts now, and if the thinking so far was enough, the move comes
  at once) or `stop` (the opponent played something else).

## In a browser

`web/build.sh` builds a page to play on into `web/dist`: the engine as
WebAssembly, on one thread, with its own network. It needs Rust and, once,
`rustup target add wasm32-wasip1`. Then

```
cd web/dist && python3 -m http.server
```

and open <http://localhost:8000>. The browser loads about 10 MB the first time
and keeps it. Chrome and Firefox from 114 on and Safari from 16.4 on should do.
