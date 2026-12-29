# MoruMori-1

[![Release](https://img.shields.io/github/v/release/VSHT3/MoruMori-1)](https://github.com/VSHT3/MoruMori-1/releases)
[![License](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)
![Language](https://img.shields.io/badge/written%20in-Rust-orange)
![Protocol](https://img.shields.io/badge/speaks-UCI-green)

MoruMori is a chess engine written from scratch in Rust by Alexander and Damián,
two friends from Slovakia. We started it on 14 December 2026.

Its neural networks learn only from games the engine plays against itself: no
human games and no games of other engines. We want to reach the top of the
[CCRL](https://computerchess.org.uk/ccrl/404/) rating list one day.

**[Download it for Windows, Linux or Android](https://github.com/VSHT3/MoruMori-1/releases/latest)**
· [See its network in 3D](https://morumori-1.vsht.workers.dev)
· [Play against it](#play-against-it)

## Look inside

[![The network of MoruMori-1 in 3D, with a chessboard on the left](galaxy/assets/preview.jpg)](https://morumori-1.vsht.workers.dev)

At [morumori-1.vsht.workers.dev](https://morumori-1.vsht.workers.dev) you can see
the network in 3D. Drag a piece and its score changes. The page also shows a real
search and the training of a small network. The code is in [`galaxy`](galaxy). To
run it yourself you need Node.js: `cd galaxy && npm start`.

## How good is it?

CCRL, an independent group that tests chess engines, had version 0.2.7 at **3527**
(give or take 35) on its 40/15 list of 24 December 2026.

The newest version, 0.3.4, is about **3763** (give or take 4) on the scale of CCRL's
Blitz list. That is our own estimate, from 6,720 games with one thread against 18 engines
of that list, in which it scored 50.4%. These are the five strongest of them:

| Opponent | Its rating | Games | Our score |
|---|---|---|---|
| Stockfish 19 | 3793 | 336 | 43.8% |
| Triumviratus 8.0 | 3787 | 336 | 44.5% |
| Gaia 4.4.3 | 3780 | 336 | 47.0% |
| PlentyChess 8.0.0 | 3773 | 336 | 49.1% |
| Reckless 0.9.0 | 3770 | 336 | 49.1% |

0.3.3 had 3760 in the same games. In matches between the two, 0.3.4 is about 10 Elo ahead;
against other engines a gain is usually smaller.

The two lists have different scales. On the 40/15 scale our estimate for 0.3.4 is
3613. [HISTORY.md](HISTORY.md) has the results of every version and what changed.

## Play against it

[Download](https://github.com/VSHT3/MoruMori-1/releases/latest) the file for your
system, unzip it and add it to a chess app such as En Croissant, Cute Chess or
Arena. It can show several lines, think while it is your turn and play Chess960.
On Windows and Linux it needs a processor with AVX2 (Intel from 2013, AMD from
2015). [Where else it runs](docs/platforms.md)

Windows can run it 5 to 17% faster with large memory pages, which you have to allow
once. [Step by step](docs/using.md#large-pages-on-windows)

To play in the terminal, or on a Mac, build it yourself with
[Rust](https://rustup.rs) and git ([help for Windows, Mac and Linux](docs/using.md)):

```
git clone https://github.com/VSHT3/MoruMori-1
cd MoruMori-1
cargo build --release
./target/release/MoruMori-1 play
```

```
your move> e4

MoruMori is thinking...
MoruMori plays c5   (depth 21, evaluation +0.27, 1.7M positions)
```

Type `hint` if you are stuck and `undo` to take a move back.
[All commands and options](docs/using.md)

## How it works

On one core of a laptop the engine searches about a million positions a second.
A small neural network gives each position a score, and the search goes deeper
into the moves that score best. There are three such networks: one for full
boards, one for emptier ones with a queen and one for emptier ones without.
With several threads, every second thread asks another set of three, so that
not all of them make the same mistakes.

The first network was trained on games played with a simple evaluation we wrote
by hand. Later networks were trained on games of later versions.
[The longer version](docs/how-it-works.md)

We did not invent all of this ourselves. Many of the ideas come from other
open-source engines, among them Stockfish, Reckless, Obsidian, Alexandria,
PlentyChess, Viridithas, Stormphrax, Pawnocchio, Berserk, Caissa and Triumviratus.

## Our two rules

1. **We build it ourselves.** We read a lot about other engines and use ideas
   from them. The code and the networks have to be our own, and training uses
   only the engine's own games.
2. **A change has to win.** The new version plays the old one, usually for
   thousands of games. Most changes fail, and we write those down too.

## Lend us a computer

We always need more games. If you have a spare computer, it can play some for
us; you need no account. Copy the lines below **one at a time** and wait until
each is done. In the first, put a name of your own in place of
`yourname`: 2 to 24 characters, only letters without accents, digits and dashes.

**On macOS or Linux**, open the Terminal (macOS: Cmd+Space, type `Terminal`,
Enter):

```
curl -fsSLO https://raw.githubusercontent.com/VSHT3/MoruMori-1/main/scripts/volunteer.sh && bash volunteer.sh setup yourname
bash ~/morumori-volunteer/volunteer.sh start 8h
```

**On Windows 10 or 11**, open PowerShell from the Start menu (no admin rights
needed):

```
powershell -ExecutionPolicy Bypass -Command "cd ~; curl.exe -fsSLO https://raw.githubusercontent.com/VSHT3/MoruMori-1/main/scripts/volunteer.ps1; .\volunteer.ps1 setup yourname"
morumori-volunteer\volunteer.cmd start 8h
```

The first line takes a few minutes and ends with `ready`. If it asks to install
Rust, the language the engine is written in, answer `y`. If it says that
something is missing, do what it says and run the same line again.

The second line plays for 8 hours in the background; you can close the window.
In a window opened later, the same line with another last word does the rest:

| in place of `start 8h` | |
|---|---|
| `status` | is it playing, how much is made |
| `stop` | end now; `start 8h` goes on another day |
| `pack` | after `stop` or the 8 hours: put it all in one file and say where the file is; that file is what you send us |

The games run at the lowest priority and pause on battery, and nothing is sent
by itself. To remove it all, delete the folder `morumori-volunteer` in your home
folder. When we change the engine, run the first line again. Thank you!

## Read more

| | |
|---|---|
| [docs/experiments.md](docs/experiments.md) | five ideas that worked and five that failed |
| [HISTORY.md](HISTORY.md) | every version, what we changed and what it gained |
| [EXPERIMENTS.md](EXPERIMENTS.md) | every idea we tested, also the ones that failed |
| [CONTRIBUTING.md](CONTRIBUTING.md) | if you want to change something, and how we decide |
| [docs/training.md](docs/training.md) | how to train a network yourself |
| [docs/testing.md](docs/testing.md) | how our matches work |
| [docs/dashboard.md](docs/dashboard.md) | the local stats page, with a board to play on |
| [docs/releasing.md](docs/releasing.md) | how a version gets to CCRL |

Licensed under the [GNU GPL v3](LICENSE).
