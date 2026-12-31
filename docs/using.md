# Using MoruMori-1

You need [Rust](https://rustup.rs) and git. On Windows the Rust installer also
asks for Microsoft's C++ build tools: let it install them. On a Mac run
`xcode-select --install` first. Linux needs a C compiler (Debian and Ubuntu:
`sudo apt install build-essential`).

```
git clone https://github.com/VSHT3/MoruMori-1
cd MoruMori-1
cargo build --release
```

The engine is then `target/release/MoruMori-1` (on Windows
`target\release\MoruMori-1.exe`). It is one file with its networks inside, so you
can copy it anywhere. It is built for the CPU it is compiled on
(`target-cpu=native`, see `.cargo/config.toml`) and may not start on an older
one. If the build stops because your Rust is too old, run `rustup update`. How to
build it for other systems and processors, and where it was tried:
[platforms](platforms.md).

On a 64-bit PC or Mac the file has about 85 MB, half of it for a second network that only
searches with several threads use. To leave that out, on a small computer for example,
build with `cargo build --release --no-default-features`: the file is half as large,
several threads need less memory, and with one thread it plays the same moves.

## In a chess app

Add the file as a new engine and choose UCI if the app asks for a protocol:

- **Cute Chess:** Tools, Settings, Engines, the plus button; pick the file with
  "Browse" and the protocol `uci`.
- **Arena:** Engines, Install New Engine, then the file.
- **En Croissant:** Engines, Add New, Local, then the file.

(The names may differ a little between versions of these apps.)

Then set `Hash` and `Threads` (below). For analysis give it as many threads as
the computer has cores to spare, and a quarter to half of the free memory.

## For testers

- For a match give every engine the same `Hash` and `Threads`, leave `Ponder`
  off, and play no more games at once than there are cores for all threads.
- It has no opening book and no endgame tablebases, so there is nothing to
  switch off. Use the openings and the adjudication of your app.
- It plays standard chess and Chess960 (`UCI_Chess960`), no other variant. Its
  network has learned from standard chess only.
- Besides `Hash` the engine takes 81 MB of memory with one thread, 179 MB with four and
  289 MB with sixteen (counted on Linux); 72 MB of it are the second network, which comes in
  with the second thread (`HelperFile`, below). A task manager then shows about 110 MB more
  than for 0.3.3, because it also counts pages of the program file, which the system can take
  back.
- `Move Overhead` can stay at 30. If it still loses on time, please open an
  issue with the time control and the app.
- On Windows it uses large memory pages if the account has the right to them (see
  below). Nobody has it by default, and without it nothing changes.

## Large pages on Windows

Windows can hand out memory in pages of 2 MB instead of 4 KB. The processor then
finds its way in the hash table faster. On three processors, two from AMD and one
from Intel, that gave 5 to 6% more positions a second with `Hash` at 64, 7 to 8%
at 256 and 10 to 17% at 1024. Nothing but the speed changes.

The engine uses such pages by itself if the account you play from has the right "Lock
pages in memory". Nobody has it by default. The safe way is to give it to an ordinary
account, one that is not an administrator: it gets this one right and no other.

1. As an administrator, press Windows+R, type `secpol.msc` and press Enter. Windows
   Home does not have this window.
2. Open "Local Policies", then "User Rights Assignment", and double-click "Lock
   pages in memory".
3. Choose "Add User or Group", type the name of the account you play from and
   confirm.
4. Sign out of that account and in again. No restart is needed. Then start the
   chess app as always.

When it worked, the engine says so before the first move, in the app's engine log:
`info string 336 MB in large pages`, for example, with `Hash` at 256 and one thread. That is the
hash table and about 80 MB of networks and other tables. If the number is smaller
than `Hash`, Windows did not have enough memory in one piece, and the hash table lies
on ordinary pages as before; soon after the PC was started that is least likely. If
it says nothing, the engine does not have the right.

**If you play from an administrator's account,** as the first one on a PC usually is,
the four steps are not enough: Windows gives this right to no program that such an
account starts the usual way, only to one started with a right click and "Run as
administrator". A program started that way has full rights on the computer, and so
does the engine that a chess app starts. This is optional. If you do not want that,
simply play without large pages: only the speed differs.

No other program can use this memory until the engine ends, so the engine always
leaves an eighth of the PC's memory alone. The right counts for every program of
that account. To take it back, remove the account from the same list.

## Commands

| Command | What it does |
|---|---|
| `MoruMori-1` | Speaks [UCI](https://www.chessprogramming.org/UCI) on standard input/output, for use in a chess GUI (Cute Chess, En Croissant, Arena, ...). |
| `MoruMori-1 play [white\|black] [time <secs>] [threads <n>] [hash <MB>] [fen <FEN>]` | Play against it in the terminal (see below). |
| `MoruMori-1 bench [depth]` | Searches a fixed set of positions and prints the node total and speed. The node total changes whenever search behaviour changes. |
| `MoruMori-1 perft` | Move-generator self-test against known node counts (up to a minute). |
| `MoruMori-1 review <match.pgn> [nodes]` | Looks for our own mistakes in a match we played (see [testing](testing.md)). |
| `MoruMori-1 version` | Prints the version. |
| `MoruMori-1 lines ...` | Prints opening lines that the engine chooses itself (see [testing](testing.md)). |
| `MoruMori-1 datagen <file> ...` | Plays self-play games and writes training positions (see [training](training.md)). |

### Playing in the terminal

You have White unless you say `black`. The engine thinks two seconds a move, with
half of the processor's threads and 256 MB of memory; `time`, `threads` and
`hash` change that. `fen` starts from another position and comes last.

Type a move as `e4`, `Nf3`, `O-O` or `e2e4`. The other words are `undo` (takes
back your move and the reply), `hint`, `new`, `flip` (turns the board), `time 5`
(five seconds a move from now on), `fen` (prints the position), `help` and
`quit`. The evaluation is in pawns and from White's side: +0.50 is half a pawn
for White, -0.50 half a pawn for Black.

## Options

UCI options, as a chess app shows them:

| Option | What it does |
|---|---|
| `Hash` | Memory for remembered positions, in MB (default 256, from 1 to 1048576). |
| `Clear Hash` | A button: forget everything seen so far. The game and its clock go on. |
| `Threads` | Processor threads to think with (default 1, at most 1024). On a machine with several NUMA nodes (Linux) or processor groups (Windows), a search with more threads than the largest of them has processors spreads its threads, its hash table and copies of the network over all; smaller ones are left to the system. `taskset` and `numactl --cpunodebind` are obeyed. |
| `MultiPV` | How many of the best moves to show, each with its score and line (default 1, at most 218). More lines cost depth, so leave it at 1 for games. |
| `Ponder` | Tells the engine that the app may let it think on the opponent's time. Nothing else changes: the app starts and ends that thinking. |
| `UCI_ShowWDL` | Shows beside every score how many of 1000 such games the side to move wins, draws and loses (`score cp 78 wdl 503 496 1`). The numbers come from 4,000 games of our own versions against each other at 60 seconds and 0.6 a move, by score and number of men; against other opponents or at other speeds more games are decided. For display only: the engine does not play by them. |
| `UCI_Chess960` | Plays Chess960 (Fischer random chess): the king and rooks castle from wherever they start, castling is written as the king taking its own rook (`f1h1`), and `KQkq` in a position mean the outermost rooks. Chess apps set it themselves (default off). Normal chess is the same with it, but for the way castling is written. |
| `Move Overhead` | Milliseconds kept back on every move for the app and the system (default 30, at most 5000). What a slow app takes beyond that, the engine measures during the game and plans with, so there is no need to raise it. |
| `EvalFile` | A network file to use instead of the built-in one; `<none>` switches to the hand-written evaluation. An app that remembers a file here goes on using it after an update; `<built-in>` gives the networks of the new version. |
| `HelperFile` | A second network, for searches with several threads. The files for Windows and Linux PCs have one, and so has what you build yourself on a 64-bit PC or Mac; the file for phones and ARM and the web page do not, and do not know this option. With several threads every second helper thread (the second thread, the fourth, ...) asks that network instead of the first one. Two networks err in different places, and what one finds the other reads in the hash table. `<built-in>` (default) is the partner of the built-in first network and of no other: if `EvalFile` names a file, all threads ask that file, unless a file is named here too, which must have the same shape. `<none>`: all threads ask the first network. Measured with four threads only: +6.3 ± 4.2 Elo in 4,000 games at 60 seconds and 0.6 a move. It takes about 72 MB of memory, from the moment `Threads` goes above 1 until it goes back; with one thread it changes nothing and is not in memory. It is ready with `readyok`; a program that sends `go` without `isready` after setting `Threads` loses about a tenth of a second of the clock once. |
| `NodeTime` | For testing only: when set, the engine counts that many nodes as one millisecond and keeps its own clock for the game, so a match on the clock is immune to machine load. Leave it at 0. |

## For programmers

What `go` understands: `depth`, `nodes` (of all threads together),
`movetime`, the clocks (`wtime`, `btime`, `winc`, `binc`, `movestogo`),
`infinite`, and

- `searchmoves <move> <move> ...` looks only at these moves,
- `mate <n>` goes on until it sees a mate in n moves or fewer, for either
  side. It cannot show that there is none: then it runs until `stop`, or
  until a depth, time or node limit given with it,
- `perft <depth>` counts the positions after that many plies, move by move,
- `ponder` thinks about the position after the reply that the engine expects
  (`bestmove e2e4 ponder e7e5`), while the opponent is still thinking. There
  is no answer and no time limit until `ponderhit` (the opponent played it;
  the clock starts now, and if the thinking so far was enough, the move comes
  at once) or `stop` (the opponent played something else).

Besides the UCI commands there are four words for work by hand: `d` shows the
board, its FEN and its key, `eval` the raw evaluation without a search,
`bench` runs the benchmark, and `wait` waits for the search to end, for
scripts that send everything at once.

## In a browser

`web/build.sh` builds a page to play on into `web/dist`: the engine as
WebAssembly, on one thread, with its own network. It needs Rust and, once,
`rustup target add wasm32-wasip1`. Then

```
cd web/dist && python3 -m http.server
```

and open <http://localhost:8000>. The browser loads about 26 MB the first time
and keeps it. Chrome and Firefox from 114 on and Safari from 16.4 on should do.
