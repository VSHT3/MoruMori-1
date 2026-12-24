# Contributing

## Project rules

- **Our own work.** No code or network weights from other engines, and no
  engine crates. Public ideas are studied, then written in our own code.
  New search code is compared with public engines before it is merged.
- **Our own data.** The network, its training and the search tuning use
  only MoruMori-1's own self-play games, openings it generates itself and
  networks of our own: no downloaded games or game databases, books,
  tablebases, outside weights or scores from other engines. A network of
  ours may teach another of ours (distillation), since its knowledge comes
  from the same self-play.
- **Outside tools measure only.** Other engines, tablebases and analysis
  programs may be used as opponents or to test and diagnose. What they
  produce (games, scores, logs) stays under `data/strength/` or a run
  directory of its own and never reaches the engine, the training data,
  tuning or the openings our matches play. A strength figure against them
  is a local estimate, stated with the opponent, its version, the clock and
  the number of games.
- **Changes are accepted on matches** between our own builds with paired
  openings, never on how a few positions look. A new search idea goes in
  behind an `f_<name>` switch (default 0) in `src/params.rs`, so the tune
  build plays the same binary with and without it. A fixed-node screen is
  only a first filter: a search change must also win on the node clock
  (`NodeTime`, each build at its own measured rate) and then on the real
  clock, because gains that help only shallow searches vanish on the clock.
  Decided switches are made unconditional or deleted; every measured idea
  goes into `EXPERIMENTS.md`, adopted or not.

## Before you send a change

1. `cargo test --release` must pass, and `MoruMori-1 perft` must print `ok` for
   every position if you touched move generation.
2. `MoruMori-1 bench` prints a node count that acts as a fingerprint of the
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
   NEW_OPTS="option.rfp_margin=90" scripts/sprt.sh target/tune/release/MoruMori-1{,}
   scripts/spsa.py        # tune all of them at once by self-play
   ```
4. `MORUMORI_NET=<file>` (or `none`) picks the network for `bench`, `datagen`
   and `play`; under UCI use the `EvalFile` option.

The match scripts need [fastchess](https://github.com/Disservin/fastchess) on
`PATH`. How our matches work: [docs/testing.md](docs/testing.md). Which source
file holds what: [docs/how-it-works.md](docs/how-it-works.md#where-things-are).
