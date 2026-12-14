# Version history

One entry per released version: what changed, how it was measured, and what
we learned, including the things that did not work. The version number lives
in `Cargo.toml`; every entry here has a git tag of the same name, so any old
version can be rebuilt (`git checkout v0.1.0 && cargo build --release`) and
played against a new one.

How to read the numbers: an Elo difference is only meaningful together with
its opponent, clock, number of games and error margin. Differences measured
under different conditions cannot be added up. None of these are ratings on
a public list.

## Releasing a version

1. Bump `version` in `Cargo.toml`, rebuild, run `cargo test --release`.
2. Measure against the previous version (`scripts/sprt.sh` or a fixed-length
   match) and against the frozen baseline (`scripts/elo.sh`).
3. Add an entry below with the bench count and the results.
4. Keep a copy of the network as `nets/archive/<version>.nnue` (not in git;
   the bundled one is recoverable from the tag) and of the binary under
   `engines/`.
5. Commit, `git tag v<version>`, push with `--tags`.

## Versions

### 0.1.0 (2026-12-14)

First complete engine, then the first network.

- Search and hand-written evaluation only (commit `d3ace00` and following).
  Bench 2904830.
- First network built in at `6564cb5`: (768 -> 256) x 2 -> 1 x 8, trained on
  10.5M positions from self-play of the hand-written evaluation at 5000
  nodes per move, result weight 0.5, 16 passes. Bench 2676690.
- Measured: a network trained the same way on the first 8.8M positions
  scored +72 +/- 44 Elo against the hand-written evaluation (200 games,
  3+0.03, one thread). The bundled 10.5M network was not matched separately.

## Experiments and lessons

Kept here so nobody has to repeat them. "Fixed nodes" means every move is
searched to a set number of nodes, so the result is independent of machine
load but blind to speed differences.

**More data helps a lot at this scale.** Same recipe, matched against the
hand-written evaluation at 3+0.03:

| Positions | Result | Games |
|---|---|---|
| 3.2M | -47 +/- 63 | 120 |
| 5.5M | +20 +/- 43 | 160 |
| 8.8M | +72 +/- 44 | 200 |

**Weight of the game result in the training target matters more than
anything else tried so far.** Four networks on the same 10.5M positions,
round robin, 30000 nodes per move, 900 games each:

| Result weight | Passes | Elo in the pool |
|---|---|---|
| 0.3 | 16 | +185 +/- 21 |
| 0.5 | 16 | +28 +/- 19 |
| 0.5 | 32 | -26 +/- 20 |
| 0.7 | 16 | -188 +/- 22 |

Leaning on the search score rather than the game result is far better with
this little data, and training twice as long made things worse (the
held-out loss rises too: 0.02187 -> 0.02229).

**Wider is better even with little data.** Held-out loss at 5.5M positions:
64 hidden 0.02302, 128 hidden 0.02272, 256 hidden 0.02218. Not yet matched.

**Round the output weights finely.** Storing them at a scale chosen per
network instead of a fixed 1/64 cut the loss caused by rounding from 0.6% to
under 0.2% of the held-out loss.

**A profile-guided build is free speed.** `scripts/pgo.sh`: 5.9% less CPU
time on bench 13, identical node count.

**Can the network tell when its own evaluation is unreliable?** Probe only,
nothing in the engine yet: a second linear output on the hidden layer,
trained to predict |search score - static evaluation|. On held-out positions
its prediction correlates 0.45 with the actual error, but |evaluation| alone
correlates 0.60, and among roughly balanced positions (|evaluation| < 150)
the correlation is 0.25. So there is a signal, but a weak one, and the
training data leaves out exactly the tactical positions where it should be
strongest. Parked until the data includes them.

**Measurements made before the project-only rule** (kept as history, not to
be repeated): against Stockfish limited to a stated rating at 5+0.05, the
hand-written evaluation scored 90% against "2400", 57.5% against "2800" and
31.9% against "3100" (80 games each); the first network scored 48% against
"2900" and 24.5% against "3190" (100 games each, on a heavily loaded
machine). The matches in the first two tables above also used a downloaded
opening set; later tests use `MoruMori-1 openings`.
