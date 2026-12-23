# MoruMori-1

[![Release](https://img.shields.io/github/v/release/VSHT3/MoruMori-1)](https://github.com/VSHT3/MoruMori-1/releases)
[![License](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)
![Language](https://img.shields.io/badge/written%20in-Rust-orange)
![Protocol](https://img.shields.io/badge/speaks-UCI-green)

A chess engine written from scratch in Rust. It learned chess by playing
millions of games against itself, and those are the only games it has ever
been trained on.

We are Damián and Alex, from Slovakia. We started it on 14 December 2026 and
build it with a lot of help from AI coding assistants.

## How strong is it?

Version 0.3.0 plays like an engine rated about **3709** on the
[CCRL Blitz list](https://computerchess.org.uk/ccrl/404/). That is our own
estimate, from 1,620 games against PlentyChess, Reckless, Viridithas, Obsidian
and Stormphrax. CCRL has not rated this version.

Three days earlier there was 0.2.9. In 1,008 games against it, 0.3.0 won 360,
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

`hint` asks it for advice and `undo` takes a move back. If you prefer a real
board, add the program to a chess app such as En Croissant, Cute Chess or
Arena. [More commands and options](docs/using.md)

## How it works

It looks ahead, about a million positions a second on one core of a laptop,
and spends most of that time on the lines that look most promising. At the end
of each line a small neural network says who is better and by how much.

Many ideas in its search and network come from other open-source engines, among
them Stockfish, Reckless, Obsidian, Alexandria, PlentyChess, Viridithas and
Stormphrax.

Its very first games were played with a simple hand-written evaluation. The
network learned from those, played better games, and has been learning from its
own games ever since.
[The longer version](docs/how-it-works.md)

## Our two rules

1. **We build it ourselves.** Ideas can come from anywhere. The code and the
   networks have to be ours, and the engine learns only from its own games.
2. **A change has to win.** The new version plays the old one, usually for
   thousands of games. Most ideas lose, and we write those down too.

## Lend us a computer

More games make a better network, so a computer with nothing to do can help.
On macOS, Linux or Windows (inside WSL):

```
curl -fsSLO https://raw.githubusercontent.com/VSHT3/MoruMori-1/main/scripts/volunteer.sh
bash volunteer.sh setup yourname
bash ~/morumori-volunteer/volunteer.sh start 8h
```

It gives way to everything else you do, pauses on battery and sends nothing by
itself. When you are done, `bash ~/morumori-volunteer/volunteer.sh pack` makes
one file for you to send us.

## Read more

| | |
|---|---|
| [HISTORY.md](HISTORY.md) | every version, what changed and what it gained |
| [EXPERIMENTS.md](EXPERIMENTS.md) | every idea we tested, including the ones that failed |
| [CONTRIBUTING.md](CONTRIBUTING.md) | how to change something and how we decide |
| [docs/training.md](docs/training.md) | train a network yourself |
| [docs/testing.md](docs/testing.md) | how our matches work |
| [docs/dashboard.md](docs/dashboard.md) | the local stats page, with a board to play on |
| [docs/releasing.md](docs/releasing.md) | how a version gets to CCRL |

Licensed under the [GNU GPL v3](LICENSE).
