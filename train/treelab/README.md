# Tree lab: how good is the network where the search uses it?

Research scripts from 2026-12-16, kept as they were run. Results and
verdicts are in `EXPERIMENTS.md` on `main`; nothing here is meant to be
merged. The engine on this branch plays exactly like `main` did at
`510af07` (bench 1113152) but is slower, because it records things.

Engine commands (`src/plog.rs`):

- `lab ROOTS.fen NODES EVERY OUT`: search each root, write every EVERYth
  evaluated node (header, both accumulator halves, and `OUT.fen`), and
  print what the learned-table gate would have skipped.
- `label IN.fen NODES OUT`: per line the raw evaluation, the score of a
  cold NODES search, and whether the best move was a capture or promotion.
- `flags IN(.bin|.fen) OUT`: one byte per position, what each side can win.
- `datagen ... siblings 1000 sibtemp 7777`: the side position is a random
  evaluated node of the search tree, settled to quiet first; `8888` keeps
  the unsettled ones too, with the noisy flag set.

Layout the scripts expect, in one working folder: these files, `main/` (a
checkout, for its network) and `lab_data/`. Python needs numpy and torch;
`tr.py` is set to Apple's `mps`, change `dev` for CUDA.

1. `datagen lab_data/g.bin ...` (our games), then `sample.py roots`.
2. `lab lab_data/roots.fen 2000000 400 lab_data/tree.bin`, `sample.py label`,
   then `label lab_data/lK.fen 20000 lab_data/lK.out` for K = 0 to 4.
3. `e3.py`: error by kind of position.
4. `flags` on the `lK.fen` files and on the training files A (game and one
   step beside), B (`sibtemp 7777`) and C (`sibtemp 8888`).
5. `t1.py`, `t2.py`: what to train on. `t3.py`: output heads by what can be
   won. `t6.py`, `t7.py`: other keys and error bars. `t8.py`, then
   `fit_int32.py`: the two 40-head networks on `experiment/tactical-heads`.
6. `lab lab_data/roots10.fen 3000000 30 lab_data/dense.bin`, `sample.py
   dense`, `label` on `dK.fen`, then `e1.py`, `e2.py`, `e4.py`, `t5.py`: a
   network cut down for one root.
7. `gate.py` (a small network as the gate) and `online3.py` (learning the
   output layer during the search) read the logs written with `GATE_LOG=`
   and `NODE_LOG=`; the hook for `GATE_LOG` is no longer in the search.
