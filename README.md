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

Version 0.3.3 played 1,950 games against 0.3.2, one minute a game and 0.6 seconds more
for each move. It won 468, drew 1,138 and lost 344. That is about **22 Elo stronger**,
give or take 7. Against other engines less of it will show: the version before had won
29 against its own predecessor, and about half of that against others.

What changed: 0.3.2 had two networks, one for boards with 22 men or more and one for
emptier ones. 0.3.3 has three. It asks the first on full boards as before, and on emptier
ones there is one for boards with a queen and one for boards without. With nothing but
the new networks the engine won 12 Elo, give or take 7 (2,000 games). Then the one for full
boards learned to see who may still castle, which won another 7, give or take 7 (2,000
games, with a newer training). 131 numbers of the search were tuned again in games against
itself, and six rules are new in it.

0.3.3 also played 2,520 games against five engines from near the top of the CCRL Blitz
list, at the same clock. It won 405, drew 1,737 and lost 378. That is 50.5%: the first
time that a version of ours got more than half of the points against them. On the scale
of that list it makes about **3762**, give or take 8:

| Opponent | Its rating | Won, drawn, lost | Our score |
|---|---|---|---|
| PlentyChess 8.0.0 | 3773 | 71, 344, 89 | 48.2% |
| Reckless 0.9.0 | 3769 | 67, 341, 96 | 47.1% |
| Viridithas 20.0.0 | 3751 | 85, 351, 68 | 51.7% |
| Obsidian 16.0 | 3749 | 83, 356, 65 | 51.8% |
| Stormphrax 8.0.0 | 3747 | 99, 345, 60 | 53.9% |

0.3.2 had about 3752 against the same five, give or take 11. The give or take is the luck
of the games; which engines sit on the other side can move the number by about as much
again. These are our own estimates: CCRL has not tested these versions yet. On 24
December 2026 its 40/15 list had our version 0.2.7 at 3527, give or take 35.

Before that, 0.3.2 was about 29 Elo stronger than 0.3.1, give or take 6 (2,000 games).
[HISTORY.md](HISTORY.md) says what each version changed.

In a chess app the engine can show several lines, think while it is your turn, and
cope with apps that are slow. [Where it runs](docs/platforms.md)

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

MoruMori is thinking...
MoruMori plays c5   (depth 21, evaluation +0.27, 1.7M positions)
```

Type `hint` if you are stuck and `undo` to take a move back. If you would
rather have a real board, add it to a chess app such as En Croissant, Cute
Chess or Arena. It plays Chess960 too. [All commands and options](docs/using.md)

## How it works

On one core of a laptop the engine searches about a million positions a second.
A small neural network gives each position a score, and the search goes deeper
into the moves that score best. There are three such networks: one for full
boards, one for emptier ones with a queen and one for emptier ones without.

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
| [HISTORY.md](HISTORY.md) | every version, what we changed and what it gained |
| [EXPERIMENTS.md](EXPERIMENTS.md) | every idea we tested, also the ones that failed |
| [CONTRIBUTING.md](CONTRIBUTING.md) | if you want to change something, and how we decide |
| [docs/training.md](docs/training.md) | how to train a network yourself |
| [docs/testing.md](docs/testing.md) | how our matches work |
| [docs/dashboard.md](docs/dashboard.md) | the local stats page, with a board to play on |
| [docs/releasing.md](docs/releasing.md) | how a version gets to CCRL |

Licensed under the [GNU GPL v3](LICENSE).
