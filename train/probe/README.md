# Decision probes

Ask the search itself. On a random sample of the places where the search
takes a shortcut, it also does the full search, and writes down whether the
shortcut was wrong and how many nodes each way cost. Millions of such samples
are cheap, so the effect of a fact ("the move leaves a piece hanging") on the
odds of a mistake comes out with a small error.

    cargo build --release --features tune --target-dir target/tune
    target/tune/release/MoruMori-1 probe ROOTS.fen NODES OUT.rec KINDS [PART PARTS]

`ROOTS.fen`: positions of our own games, one per line. `KINDS`: 1 reduced
moves, 2 reverse futility, 3 quiet moves at the pruning rules, 4 captures in
quiescence. Records are described in `src/probe.rs`. Sampling is 1 in 64 up to
depth 3, 1 in 16 up to 6, 1 in 6 up to 9, 1 in 2 above: weight by it.

The scripts run in the directory that holds the records (`t0..3.rec` with
kinds 1 and 2, `q0..3.rec` with kind 3):

| Script | What it does |
|---|---|
| `lib.py` | reads records; logistic and Poisson fits with standard errors |
| `lmr.py` | best shift of the reduction per fact, in plies |
| `rfp.py` | shapes of the reverse-futility margin compared on held-out roots |
| `rfp_budget.py` | the same with each depth held to the nodes it saves today |
| `quiet.py`, `gate.py` | one fitted rule for pruning quiets (`f_quiet_gate`) |

**Hold every depth to its present node budget.** A probe counts a mistake at
depth 8 like one at depth 1. Games do not: the reverse-futility rule fitted
without this constraint made 41% fewer mistakes here for 1.6 times the nodes
saved, moved them from depth 1 to depths 3 to 8, and lost 116 Elo
(`EXPERIMENTS.md`). A probe ranks ideas within a depth; games decide.
