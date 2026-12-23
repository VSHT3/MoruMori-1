# MoruMori-1

[![Release](https://img.shields.io/github/v/release/VSHT3/MoruMori-1)](https://github.com/VSHT3/MoruMori-1/releases)
[![License](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)
![Language](https://img.shields.io/badge/written%20in-Rust-orange)
![Protocol](https://img.shields.io/badge/speaks-UCI-green)

We are Damián and Alexander, two friends from Slovakia, and this is our chess
engine. We started it on 14 December 2026, in Rust, from an empty folder. AI
coding assistants help us with a lot of the work.

We never showed it how people play. It has played millions of games against
itself and learned from those. We want to see it at the top of the
[CCRL](https://computerchess.org.uk/ccrl/404/) rating list one day.

## How good is it?

We let version 0.3.0 play 1,620 games against five of the strongest engines we
could find: PlentyChess, Reckless, Viridithas, Obsidian and Stormphrax. It lost
more games than it won, and most were draws. By our own math that makes it
about **3709** on the CCRL Blitz list. CCRL has not tested this version yet.

Our previous version was three days older. Against that one it won 360 games,
drew 473 and lost 175.

## Play against it

You need [Rust](https://rustup.rs) and git.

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
Chess or Arena. [All commands and options](docs/using.md)

## How it works

On one core of a laptop it looks at about a million positions a second and
spends most of them on the moves that look best so far. A small neural network
tells it who stands better in each position and by how much.

We did not invent all of this ourselves. Many of its ideas come from other
open-source engines, among them Stockfish, Reckless, Obsidian, Alexandria,
PlentyChess, Viridithas, Stormphrax and Pawnocchio.

We wrote a simple evaluation by hand for its very first games. The network
learned from those, played better games, and has been learning from its own
games ever since. [The longer version](docs/how-it-works.md)

## Our two rules

1. **We build it ourselves.** We read a lot about other engines and take ideas
   from anywhere. The code and the networks have to be ours, and it learns only
   from its own games.
2. **A change has to win.** We let the new version play the old one, usually for
   thousands of games. Most of our ideas lose. We write those down too.

## Lend us a computer

We can always use more games. If you have a computer with nothing to do, it can
play some for us, on macOS, Linux or Windows (inside WSL):

```
curl -fsSLO https://raw.githubusercontent.com/VSHT3/MoruMori-1/main/scripts/volunteer.sh
bash volunteer.sh setup yourname
bash ~/morumori-volunteer/volunteer.sh start 8h
```

Your own work always goes first, it pauses on battery, and it sends nothing by
itself. When you are done, `bash ~/morumori-volunteer/volunteer.sh pack` makes
one file for you to send us. Thank you!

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
