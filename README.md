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

Version 0.3.2 played 2,000 games against 0.3.1, one minute a game and 0.6 seconds more
for each move. It won 514, drew 1,140 and lost 346. That is about **29 Elo stronger**,
give or take 6.

What changed: 0.3.1 had one network for the whole game. 0.3.2 has two, one for boards
with 22 men or more and one for emptier ones, and asks the one that fits. Against the
same engine with one network that won 22 Elo, give or take 7 (2,000 games). 0.3.1 also
often had time left when a game was over. 0.3.2 plans its clock over the moves that
will probably come, and keeps a little back for a slow moment. It has six new rules
for which moves to look at and how far, and 51 of its numbers were tuned again in
games against itself.

Before it had the second network it played 2,000 games against 0.3.1: 451 won, 1,140
drawn, 409 lost, about 7 Elo stronger, give or take 6. After those games we also mended
a fault of ours: in some endings every move makes things worse, and there one of the
engine's checks had stopped working.

The finished version also played 2,744 games against 16 engines from the CCRL lists,
some of the strongest among them. The answer depends on who sits on the other side:

| Opponents | Games | Won, drawn, lost | On the CCRL Blitz scale |
|---|---|---|---|
| Five near the top: PlentyChess, Reckless, Viridithas, Obsidian, Stormphrax | 1,080 | 156, 751, 173 | about **3752** |
| Eight about as strong as we are, such as Quanticade, Hobbes, Igel and Berserk | 960 | 154, 661, 145 | about **3751** |
| Four a bit weaker: RubiChess, Stockfish 12, Seer, Koivisto | 704 | 314, 349, 41 | about **3799** |

Each number can be off by 11 to 18 points. 0.3.1 had 3737, 3742 and 3774 against the
same engines in games from the same openings. Over all games 0.3.2 has about 15 points
more, give or take 8: so it plays better against others too, and not only against our
own older version.

These are our own estimates: CCRL has tested neither version yet. On 24 December 2026
its 40/15 list had our version 0.2.7 at 3527, give or take 35.

Before that, 0.3.1 was about 33 Elo stronger than 0.3.0, give or take 6 (2,040
games, measured in a slightly different way). [HISTORY.md](HISTORY.md) says what each
version changed.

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
into the moves that score best. There are two such networks, one for full boards and
one for emptier ones.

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
