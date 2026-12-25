# MoruMori-1

[![Release](https://img.shields.io/github/v/release/VSHT3/MoruMori-1)](https://github.com/VSHT3/MoruMori-1/releases)
[![License](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)
![Language](https://img.shields.io/badge/written%20in-Rust-orange)
![Protocol](https://img.shields.io/badge/speaks-UCI-green)

We are Damián and Alexander, two friends from Slovakia, and this is our chess
engine. We started it on 14 December 2026, in Rust, from an empty folder. Most
of the code is written with AI coding assistants.

Its neural network is trained only on games the engine plays against itself, so
no human games and no games of other engines go into it. We want to reach the
top of the [CCRL](https://computerchess.org.uk/ccrl/404/) rating list one day.

## Look inside

[![The network of MoruMori-1 in 3D, with a chessboard on the left](galaxy/assets/preview.jpg)](https://morumori-1.vsht.workers.dev)

At [morumori-1.vsht.workers.dev](https://morumori-1.vsht.workers.dev) you can see
the network in 3D. Drag a piece and its score changes. The page also shows a real
search and the training of a small network. The code is in [`galaxy`](galaxy). To
run it yourself you need Node.js: `cd galaxy && npm start`.

## How good is it?

We tested an early build of version 0.3.1 in 1,800 games against five of the
strongest engines we could find: PlentyChess, Reckless, Viridithas, Obsidian and
Stormphrax. It won 196, drew 1,188 and lost 416. From that score we get a rating
of about **3715** on the CCRL Blitz list. CCRL has not tested this version yet.

Version 0.3.0 scored the same in that test. In 2,000 games against it another
early build of 0.3.1 won 571, drew 886 and lost 543, so that build was about as
strong. After that, 32,202 games chose 36 changes to how the engine searches.
With them, against the same engine without them: [[MATCH]].

New is also how well it works with chess apps: it can show several lines, think
while it is your turn, and cope with slow apps.

## Play against it

You need [Rust](https://rustup.rs) and git
([help for Windows, Mac and Linux](docs/using.md)).

```
git clone https://github.com/VSHT3/MoruMori-1
cd MoruMori-1
cargo build --release
./target/release/MoruMori-1 play
```

```
your move> e4

MoruMori-1 is thinking...
MoruMori-1 plays c5   (depth 21, evaluation +0.27, 1.7M positions)
```

Type `hint` if you are stuck and `undo` to take a move back. If you would
rather have a real board, add it to a chess app such as En Croissant, Cute
Chess or Arena. It plays Chess960 too. [All commands and options](docs/using.md)

## How it works

On one core of a laptop the engine searches about a million positions a second.
A small neural network gives each position a score, and the search goes deeper
into the moves that score best.

The first network was trained on games played with a simple evaluation we wrote
by hand. Later networks were trained on games of later versions.
[The longer version](docs/how-it-works.md)

We did not invent all of this ourselves. Many of the ideas come from other
open-source engines, among them Stockfish, Reckless, Obsidian, Alexandria,
PlentyChess, Viridithas, Stormphrax and Pawnocchio.

## Our two rules

1. **We build it ourselves.** We read a lot about other engines and use ideas
   from them. The code and the networks have to be our own, and training uses
   only the engine's own games.
2. **A change has to win.** The new version plays the old one, usually for
   thousands of games. Most changes fail, and we write those down too.

## Lend us a computer

We always need more games. If you have a spare computer, it can play some for
us. On macOS or Linux:

```
curl -fsSLO https://raw.githubusercontent.com/VSHT3/MoruMori-1/main/scripts/volunteer.sh
bash volunteer.sh setup yourname
bash ~/morumori-volunteer/volunteer.sh start 8h
```

On Windows 10 or 11, open PowerShell from the Start menu and copy these two lines
into it, the first with your name in place of `yourname`:

```
powershell -ExecutionPolicy Bypass -Command "cd ~; curl.exe -fsSLO https://raw.githubusercontent.com/VSHT3/MoruMori-1/main/scripts/volunteer.ps1; .\volunteer.ps1 setup yourname"
morumori-volunteer\volunteer.cmd start 8h
```

The script runs at low priority, pauses on battery and uploads nothing. When you
are done, `pack` in place of `start 8h` makes one file for you to send us, and
`status` and `stop` do what they say. Thank you!

## Read more

| | |
|---|---|
| [HISTORY.md](HISTORY.md) | every version, what we changed and what it gained |
| [EXPERIMENTS.md](EXPERIMENTS.md) | every idea we tested, also the ones that failed |
| [CONTRIBUTING.md](CONTRIBUTING.md) | if you want to change something, and how we decide |
| [docs/training.md](docs/training.md) | how to train a network yourself |
| [docs/testing.md](docs/testing.md) | how our matches work |
| [docs/dashboard.md](docs/dashboard.md) | the local stats page, with a board to play on |
| [docs/releasing.md](docs/releasing.md) | how a version gets to CCRL |

Licensed under the [GNU GPL v3](LICENSE).
