# Search audit against the strongest open-source engines

Date: 2026-12-15. Code at `961814a` (0.2.5, bench 1233796). Research only:
nothing here was built or measured. Line numbers are `src/search.rs` unless
another file is named (T = `src/tt.rs`, P = `src/params.rs`).

The references were read to learn which techniques exist and what they were
measured to be worth; every description below is in our own words, and no
constant from another engine is meant to be copied (our values come from
SPSA). (Correction, 2026-12-23: that was not kept everywhere. The time factor
for a falling score had another engine's numbers, and some rules had another
engine's form; see `HISTORY.md`, 0.3.0.) Measured gains are quoted as Elo from the engine's own commit message:
Stockfish (SF) on fishtest (STC 10+0.1 / LTC 60+0.6, one thread), the
others on OpenBench (usually 8+0.08 / 40+0.4). Stockfish was 150 to 300
Elo above us when most of these landed, so its figures are a floor for us;
the OpenBench engines (Weiss, Berserk, Alexandria, Obsidian, Ethereal) were
roughly at our level or a little above. "Expected for us" is my own guess
from those numbers and is marked as such.

How each idea would be tested follows the project rules in `README.md`: an `f_<name>` switch,
default 0, in the tune build; bounds `0 10` (normalised); and on the node
clock, each side at its own nodes-per-ms rate measured with `bench` on an
idle machine (median of five), because the tune build and a switch that
costs time per node both change the rate:

```
NEW_OPTS="option.f_name=1 option.NodeTime=<rate with>" \
BASE_OPTS="option.NodeTime=<rate without>" EACH_OPTS="timemargin=60000" \
scripts/sprt.sh target/tune/release/MoruMori-1{,} 10+0.1
```

A fixed-node screen (`NODES=...`) is a first filter only for ideas that
cost nothing per node; given that the `f_eval_hist` + `f_cutoff_cnt` pair
went from +40 at 30k nodes to +22 at 300k to level on the clock, a screen
should run at 200k nodes or more, or be skipped in favour of the node clock.

## 1. Inventory of our search

### Node entry, draws, mate distance

| Feature | Where | Notes |
|---|---|---|
| Quiescence at depth <= 0 | 839-841 | |
| Stop check every 1024 nodes | 844-846, 615-626 | only worker 0 enforces limits |
| Draw: fifty moves, bare material, repetition | `is_draw` 641-663, called 857, 683 | repetition inside the tree counts once, from the game twice; draw score is a flat 0 |
| Upcoming repetition (cuckoo) | absent | |
| Mate distance pruning | 863-868 | not at root |

### Transposition table

| Feature | Where | Notes |
|---|---|---|
| Entry | T:78-109 | 16 bytes: full 64-bit key (xor-verified), move, score, raw static eval, depth (8 bits), bound, PV flag, 5-bit age |
| Bucket | T:12-16 | 4 entries per 64-byte line; index by multiply-shift T:171-174 |
| Probe | T:196-211 | stops at the first empty slot; age not refreshed on a hit |
| Replacement | T:225-266 | same key: keep the old entry if same search, new bound not exact and new depth + 4 + 2·pv <= old depth (move still patched in); else replace the lowest of depth − 8·age |
| Mate scores | T:111-132 | stored relative to the node |
| Huge pages, prefetch | T:32-58, T:176-194 | prefetch of the child before `make` 1068, after 977/1024/785 |
| Main-search cutoff | 875-885 | non-PV, `e.depth >= depth`, bound matches, `halfmove < 90`; no history update on the cutoff |
| QS cutoff | 692-703 | any stored depth, non-PV; no fifty-move guard |
| TT score refines eval | 900-907, 718-725 | |
| Static eval stored | 1278 (end of node), 731 (QS stand-pat, only without entry), 1038 (ProbCut) | nodes cut by RFP, null move or razoring before the end do not store their eval |
| TT-PV flag | 874 | `pv_node || e.pv`; lost inside the singular search (entry is `None` there, 872); QS stores `pv = false` (731, 825) |

### Static evaluation and correction history

| Feature | Where | Notes |
|---|---|---|
| Correction tables | 549-591 | pawn [side][pawn hash] and non-pawn [colour][side][hash], 16384 slots each; weights `corr_pawn`, `corr_nonpawn` (P:107-108) |
| Optional tables | `f_cont_corr` 568-572 (last two moves), `f_piece_corr` 560-566 (minor / major) | both off; see section 3 |
| Update | 593-613, called 1280-1288 | weighted moving average with weight min(depth+1, 16)/256, not a gravity update; skipped when the best move is a capture or the bound contradicts |
| Fifty-move scaling | `f_halfmove` 576-579 | off |
| Correction as uncertainty signal | none | `f_corr_unc` deleted |

### Pruning before the move loop (non-PV, not in check, no excluded move)

| Feature | Where | Notes |
|---|---|---|
| `improving` | 921-929 | eval vs two plies back (four if two is in check) |
| Eval-swing history (`f_eval_hist`, adopted) | 935-943 | |
| Hindsight depth adjust (`f_hindsight`) | 910-920 | off |
| Reverse futility | 947-954 | depth <= 8, margin `rfp_margin`·(depth − improving), returns (eval+beta)/2; `f_rfp_ttpv` off; no opponent-worsening term |
| Razoring | 957-962 | depth <= 3, margin `razor_margin`·depth, null-window QS |
| Null move | 965-1006 | depth >= 3, eval >= beta and static eval >= beta − 22·d + 153, non-pawn material, previous move not null; R = 5 + d/3 + min((eval−beta)/198, 3); verification with null move disabled to ply + 3/4·(d−R) at depth >= 14; mate scores clipped to beta; `f_nmp_cut` off |
| ProbCut | 1008-1043 | depth >= 5, beta + 192, skipped if a deep enough TT entry is below; captures with SEE >= margin − static eval; QS first, then depth − 4; stores depth − 3 and returns the raw score; no improving term |
| IIR | 1046-1049 | depth >= 4, no TT move, PV or cut node: one ply |

### Move loop pruning

| Feature | Where | Notes |
|---|---|---|
| Guard | 1077 | not root, best score not a loss, side has non-pawn material |
| Late move pruning | 1080-1083 | `tried >= (3 + d²) / (2 − improving)` skips all quiets |
| Futility (quiets) | 1084-1091 | static eval + 96 + 85·lmr_depth <= alpha, lmr_depth <= 8; skips all quiets; best score not raised |
| History pruning | 1092-1094 | lmr_depth <= 4, combined quiet history < −4179·depth |
| SEE pruning, quiets | 1095-1097 | −24·lmr_depth² |
| Capture futility (`f_capt_fut`) | 1100-1105 | off; uses the quiet reduction table |
| SEE pruning, captures | 1106-1108 | depth <= 8, −96·depth; capture history not used in the margin |

### Extensions

| Feature | Where | Notes |
|---|---|---|
| Singular | 1112-1151 | depth >= 8, TT depth >= depth − 3, bound not upper, ply < 2·root depth; s_beta = tt score − depth·15/16; search at (depth−1)/2 |
| Double / triple | 1135-1138 | non-PV only, margins `se_double`, `se_triple` (triple for quiets only), capped by `double_exts <= 8` |
| Multi-cut | 1139-1142 | returns s_beta when s_beta >= beta |
| Negative | 1143-1149 | −2 if tt score >= beta or cut node, −1 if tt score <= alpha |
| Check extension | none | checks only get −1 ply of LMR (1172) |
| LMR extension (reduced depth beyond new depth) | none | `d` is clamped to new_depth (1178) |

### Reductions (LMR, 1164-1196)

Table `lmr(quiet, depth, moves)` = base + ln d · ln m / div, whole plies
(33-43, P:88-91). Terms, all in whole plies: +1 not improving, +2 cut node,
−1 PV node, −1 TT-PV, −1 gives check, +1 quiet move when the TT move is
noisy, +1 when the child had more than three cutoffs (`f_cutoff_cnt`,
adopted), − history / 8518 (quiet) or / 6398 (capture). Not at depth 1, and
from the second move (third at root). After a reduced search beats alpha:
one ply deeper or shallower (1184-1185, `lmr_deeper`, `lmr_shallower`).
Post-LMR continuation update `f_post_lmr` (1188-1191) off. PVS re-search
1197-1199. No depth reduction for later moves after alpha has been raised.

### Move ordering (`Picker`, 200-434)

| Stage | Where | Score |
|---|---|---|
| TT move | 330-336 | |
| Captures / promotions | 337-374 | victim SEE value·16 + capture history [piece][to][victim] (188-198); queen promotion +16000, under-promotion −30000; those failing SEE >= −score/64 deferred |
| Killer | 375-385 | one per ply, cleared for the child only (930) |
| Quiets | 386-421 | main history [side][from attacked][to attacked][from-to] (threat split only with `f_threat_hist`) + continuation history at plies 1, 2, 4 (497-501); pawn history with `f_pawn_hist` (402-404, not in `quiet_history` 503-510) |
| Bad captures | 422-429 | |
| Not present | | counter move, low-ply history, continuation plies 3 / 6, bonus for checks, bonus for escaping an attack / malus for moving into one, threat-aware capture history |

History update (1252-1268): on a beta cutoff only; bonus
min(321·d − 239, 2347) for the best move, the same amount as malus for
every quiet tried before it (and every capture), gravity update 169-173.
Main + continuation (+ pawn) updated together (521-532). No update on a TT
cutoff, no bonus for the opponent's move after a fail low (`f_prior_hist`
deleted), malus not scaled separately.

### Quiescence (673-827)

TT cutoff at any depth (692-703); stand pat with TT refinement (705-736);
fail-high damping `f_fh_damp` off (727, 815); in check all evasions, but
after two tried a quiet evasion ends the loop, which also drops the losing
captures sorted after the quiets (755-759); captures: futility by victim
value with `qs_fut` = 136 (764-776), SEE >= 0 (778-780); no quiet checks,
no move-count pruning, no stalemate handling out of check; stores depth 0,
bound upper or lower (exact with `f_qs_exact`), PV flag false (818-825).

### Iterative deepening and aspiration (1349-1380)

Window from depth 4: delta 11 + score²/16000; on fail low beta moves to the
midpoint and the depth is restored; on fail high depth is reduced by up to
3; delta grows by half; full window past 1500. Root move order is the
normal picker (TT move first); no root-specific history.

### Time management (1319-1341, 1390-1414)

Per-move base t/22 (or t/movestogo) + ¾ inc; soft = base·79 %, hard =
min(4·base, 0.6·t); one legal move: stop after depth 1. After each
iteration the soft limit is scaled by (1.5 − best move's share of nodes,
cumulative over the search)·1.46 and by best-move stability (1.3 − 0.05 per
unchanged iteration, up to 10). Falling score (`f_tm_fall`) off. No decaying
best-move-change count, no score-stability term, no early stop on a found
mate, no recapture shortcut. `Move Overhead` default 10 ms (`uci.rs` 52,
238). Node clock `spent_ms` 628-636. Thread vote `f_smp_vote` 1506-1535.

## 2. Gaps against the reference engines

"Elo" is the reference's measurement (first number STC, second LTC);
"exp." is my estimate for us; effort S < 1 day, M a few days, L more.

| # | Technique (own words) | Who uses it | Measured | Exp. | Effort | Risk | Test |
|---|---|---|---|---|---|---|---|
| G1 | **Upcoming repetition**: before searching, detect (with a table of reversible single-move key differences, "cuckoo") that the side to move can repeat a position from the path; if so, alpha is at least the draw score | SF, Stormphrax, Viridithas, Alexandria, Obsidian, Berserk, Weiss | SF [91a7633](https://github.com/official-stockfish/Stockfish/commit/91a76331) +2.8 / +4.5 (2018); Weiss [073eda5](https://github.com/TerjeKir/weiss/commit/073eda5) +3.6 / +5.4, [fe8e513](https://github.com/TerjeKir/weiss/commit/fe8e513) +6.1 LTC; Berserk [f77ac3e](https://github.com/jhonnold/berserk/commit/f77ac3e) +2.0; Alexandria [f8bb75d](https://github.com/PGG106/Alexandria/commit/f8bb75d) +2.8 | +3..6 | M | wrong-key bugs give false draws; needs Zobrist tables from `position.rs` and the `keys` stack; SF later fixed it to the exact paper version ([6b78221](https://github.com/official-stockfish/Stockfish/commit/6b782211)) | node clock |
| G2 | **Store the static eval at once**: write an eval-only entry (no move, no bound) right after evaluating, so a node cut by RFP / null move and visited again skips the network | SF, Alexandria, Obsidian, Weiss, Ethereal, Berserk | Weiss [0ce05a9](https://github.com/TerjeKir/weiss/commit/0ce05a9) +5.9 / +4.3; Obsidian [997246d](https://github.com/gab8192/Obsidian/commit/997246d) +3.9 / +3.3; Alexandria [aef4819](https://github.com/PGG106/Alexandria/commit/aef4819) +3.9; Ethereal [7bf8ee0](https://github.com/AndyGrant/Ethereal/commit/7bf8ee0) +2.6 / +9.9 | +3..6 | S | an eval-only entry must never pass the singular test (1122 accepts any bound but upper, so bound 0 would pass) or ProbCut's skip test (1013) or the cutoff; it competes for slots | node clock (pure speed) |
| G3 | **History from TT cutoffs**: when a TT lower bound cuts, reward its quiet move in the histories; when the opponent's quiet move was one of its first few, penalise it in continuation history | SF, Weiss, Obsidian, Berserk | SF [8634710](https://github.com/official-stockfish/Stockfish/commit/86347100) +1.6 / +7.9 (2013), still ~2 Elo in SF 16's own estimate; Weiss [5168a50](https://github.com/TerjeKir/weiss/commit/5168a50) +4.6 / +1.6, [e13dda2](https://github.com/TerjeKir/weiss/commit/e13dda2) +2.5 / +3.3; Obsidian [8da3a3e](https://github.com/gab8192/Obsidian/commit/8da3a3e) +1.6 (malus part) | +2..5 | S | none beyond tuning the bonus | fixed nodes 300k, then node clock |
| G4 | **Bonus for the move that caused a fail low** (prior countermove): if every reply failed low, the opponent's last quiet move was good; reward it with its own, smaller, depth- and context-scaled bonus | SF, Alexandria, Obsidian, Berserk | SF [64656f8](https://github.com/official-stockfish/Stockfish/commit/64656f85) +1.1 / +1.4, [7395d56](https://github.com/official-stockfish/Stockfish/commit/7395d568) +1.2 / +1.4, [d275bf9](https://github.com/official-stockfish/Stockfish/commit/d275bf96) +1.5 / +1.5 | +2..4 | S | our first try lost (see section 3) | node clock |
| G5 | **Threat-aware quiet ordering**: bonus for moving a piece that a cheaper enemy piece attacks, malus for moving onto a square a cheaper piece attacks, bonus for safe quiet checks | SF, Stormphrax, Viridithas, Obsidian | SF [08e0f52](https://github.com/official-stockfish/Stockfish/commit/08e0f52b) +4.4 / +2.1 (escape), [65ece7d](https://github.com/official-stockfish/Stockfish/commit/65ece7d9) +1.5 / +1.2 (en prise), [dc0c441](https://github.com/official-stockfish/Stockfish/commit/dc0c441b) +1.0 LTC (checks); Obsidian [d8a0356](https://github.com/gab8192/Obsidian/commit/d8a0356) +1.6 | +4..8 | M | needs attacks per piece type and check squares at quiet generation; costs speed | node clock |
| G6 | **Threat-indexed histories**: butterfly and capture history split by whether from / to squares are attacked (our `f_threat_hist`, quiets only), computed only when quiets are generated | Ethereal, Berserk, Viridithas, Stormphrax, SF (captures) | Ethereal [341c43f](https://github.com/AndyGrant/Ethereal/commit/341c43f) +2.3 / +2.9, [b0e3d52](https://github.com/AndyGrant/Ethereal/commit/b0e3d52) +2.3 / +1.4 (captures); Berserk [716b009](https://github.com/jhonnold/berserk/commit/716b009) +3.3 / +2.6, [6df0179](https://github.com/jhonnold/berserk/commit/6df0179) +8.8 / +4.7 | +3..6 | S (built) | attack map at every node today (1052) | node clock |
| G7 | **Fractional reductions**: LMR in 1/1024 ply, one tunable weight per term, rounded once; add terms the references use (TT-PV node whose TT score is above alpha and deep enough, cut node without TT move, the move number, LMR extension of up to one or two plies when the reduction goes negative); then SPSA | SF, Berserk, Stormphrax, Viridithas, Obsidian | Berserk moved to 1/1024 ([ad9cc18](https://github.com/jhonnold/berserk/commit/ad9cc18), [d7e1f05](https://github.com/jhonnold/berserk/commit/d7e1f05)); SF LMR extension [6847be2](https://github.com/official-stockfish/Stockfish/commit/6847be2c) +0.9 / +1.7; no single clean figure | +5..15 with a retune (guess) | M (+ SPSA time) | bench-identical at defaults is possible; then a long node-clock SPSA | refactor bench-identical, then SPSA, then node clock 0 10 |
| G8 | **Hindsight depth adjustment** (`f_hindsight`, built) | SF, Alexandria, Stormphrax, Viridithas, Berserk | SF [5297ba0](https://github.com/official-stockfish/Stockfish/commit/5297ba0a) +2.2 / +1.1 (moving it earlier); Alexandria [915558d](https://github.com/PGG106/Alexandria/commit/915558d) +1.9 / +1.4, [bae8079](https://github.com/PGG106/Alexandria/commit/bae8079) +1.4 / +2.8 | +2..4 | S (built) | | node clock |
| G9 | **Post-LMR continuation update** (`f_post_lmr`, built) | SF since 2021 | part of SF's LMR for years; simplification [a75717e](https://github.com/official-stockfish/Stockfish/commit/a75717ed) shows it is load-bearing | +1..3 | S (built) | | node clock |
| G10 | **Pawn history, properly**: the pawn-structure history in `quiet_history` too (pruning and LMR), not only ordering | SF, Obsidian, Alexandria, Weiss | SF [b0658f0](https://github.com/official-stockfish/Stockfish/commit/b0658f09) +1.1 / +2.0; Obsidian [06d7965](https://github.com/gab8192/Obsidian/commit/06d7965) +3.7 for exactly this fix; Alexandria [09e38cc](https://github.com/PGG106/Alexandria/commit/09e38cc) +3.5 / +1.9 | +2..5 | S (built) | 1024·768 i16 = 1.5 MB table | node clock |
| G11 | **More continuation plies and low-ply history**: plies 3 and 6 at lower weight; a butterfly table for the first few plies | SF | SF [38e830a](https://github.com/official-stockfish/Stockfish/commit/38e830af) +1.1 / +2.4 (ply 3), [7701d0b](https://github.com/official-stockfish/Stockfish/commit/7701d0b3) +2.6 / +0.9, [7ac745a](https://github.com/official-stockfish/Stockfish/commit/7ac745a7) +1.0 / +2.7 (low ply) | +2..4 | S | a few more loads per quiet | node clock |
| G12 | **Correction history refinements**: gravity update instead of the moving average; continuation correction retested | SF, Alexandria, Berserk, Obsidian, Weiss | gravity: Berserk [f5033c4](https://github.com/jhonnold/berserk/commit/f5033c4) +2.7 / +3.4, Alexandria [10b37e8](https://github.com/PGG106/Alexandria/commit/10b37e8) +2.4 / +2.9; continuation: SF [6592b13](https://github.com/official-stockfish/Stockfish/commit/6592b13d) +0.8 / +1.6, Berserk [525dab9](https://github.com/jhonnold/berserk/commit/525dab9) +2.8 / +5.5, Alexandria [6d072d4](https://github.com/PGG106/Alexandria/commit/6d072d4) +2.6 / +5.5 | +2..5 | S | | node clock |
| G13 | **Singular extension reach**: lower depth gate (we use 8), wider margin at former-PV non-PV nodes, keep the TT-PV flag and the eval inside the excluded search | SF, Weiss, Berserk, Obsidian | Weiss [55edc99](https://github.com/TerjeKir/weiss/commit/55edc99) +11.5 / +3.2, [793528d](https://github.com/TerjeKir/weiss/commit/793528d) +2.3 / +2.4; SF [4e89864](https://github.com/official-stockfish/Stockfish/commit/4e898648) +0.9 / +1.8 | +2..5 | S | more nodes per singular test | node clock |
| G14 | **Quiescence pruning**: after two moves skip captures that neither check nor recapture; prune quiet evasions after the first; fix the in-check `break` that drops bad captures; SEE threshold slightly below zero; fifty-move guard on the QS cutoff | SF, Obsidian, Alexandria | SF [d5f86b6](https://github.com/official-stockfish/Stockfish/commit/d5f86b63) +0.9 / +3.7, [95d7369](https://github.com/official-stockfish/Stockfish/commit/95d7369e) +1.9 / +1.5; Obsidian [e0c2b3a](https://github.com/gab8192/Obsidian/commit/e0c2b3a) +1.6 | +2..5 | S | tactics at the horizon | node clock |
| G15 | **Time management by score and instability**: more time when the score falls (`f_tm_fall`), a best-move-change count that halves each iteration instead of resetting, less time when the score is stable | SF, Alexandria, Obsidian, Ethereal | SF [20484cc](https://github.com/official-stockfish/Stockfish/commit/20484ccd) +3.1 / +1.4; Alexandria [49391d7](https://github.com/PGG106/Alexandria/commit/49391d7) +4.2 / +4.0 (score stability), [8e3fc66](https://github.com/PGG106/Alexandria/commit/8e3fc66) +1.4 / +1.7, [a6fedca](https://github.com/PGG106/Alexandria/commit/a6fedca) +3.3 / +3.3; Ethereal TM rewrite [60f4d5c](https://github.com/AndyGrant/Ethereal/commit/60f4d5c) +9.9 / +9.7 | +3..8 | M | only the clock shows it | node clock, then real clock at 60+0.6 |
| G16 | **Fail-high softening**: return a score pulled towards beta from a failed-high node and QS stand pat (`f_fh_damp`) | SF, Berserk | SF [91a4cea](https://github.com/official-stockfish/Stockfish/commit/91a4cea4) +1.4 / +1.4; Berserk [d8baece](https://github.com/jhonnold/berserk/commit/d8baece) +5.1 / +3.4 (QS) | +1..3 | S (built) | | node clock |
| G17 | **Reverse futility refinements**: opponent-worsening term, larger depth range, skip at former-PV nodes (`f_rfp_ttpv`), capture-or-none TT move condition | SF | SF [1db969e](https://github.com/official-stockfish/Stockfish/commit/1db969e6) +1.3 / +0.9 | +1..3 | S | | node clock |
| G18 | **Shallower search after alpha is raised**: once a PV node has improved alpha, search the remaining moves a little shallower | SF | SF [9eb7b60](https://github.com/official-stockfish/Stockfish/commit/9eb7b607) +1.6 / +1.4 | +1..2 | S | | node clock |
| G19 | **ProbCut refinements**: margin smaller when improving, a shallower verification when improving, return a score shrunk towards beta; "small ProbCut" (return early when the TT holds a deep lower bound far above beta) | SF, Berserk | SF [81c1d31](https://github.com/official-stockfish/Stockfish/commit/81c1d310) +2.0 / +1.4 (margin by eval trend) | +1..3 | S | | node clock |
| G20 | **History bonus / malus shapes**: separate malus formula, bonus scaled with the number of moves searched, cheaper malus for later quiets | SF, Berserk, Weiss, Obsidian | Berserk [7451fd7](https://github.com/jhonnold/berserk/commit/7451fd7) +2.3 / +2.0; Weiss [e9f3621](https://github.com/TerjeKir/weiss/commit/e9f3621) +5.8 LTC | +1..3 | S | adds SPSA parameters | SPSA, then node clock |
| G21 | **IIR on more nodes**: also when the TT entry is much shallower than the search, and on cut nodes whose TT move came with an upper bound | SF, Ethereal, Alexandria | Ethereal [0850fdd](https://github.com/AndyGrant/Ethereal/commit/0850fdd) +2.9 / +3.3; SF [db147fe](https://github.com/official-stockfish/Stockfish/commit/db147fe2) +1.2 / +1.4 | +1..3 | S | | node clock |
| G22 | **Draw score jitter**: return 0 ± 1 from the node count instead of a flat 0 at repetitions, so the search does not lock onto a drawn line | SF | SF [97d2cc9](https://github.com/official-stockfish/Stockfish/commit/97d2cc9a) failed STC and LTC, passed only at very long TC (+2.5); [770c8d9](https://github.com/official-stockfish/Stockfish/commit/770c8d92) likewise (+2.0 at 120+1.2) | +0..2 | S | changes bench; gain only at long clocks | node clock, 40/15-like |
| G23 | **TT layout**: 10-byte entries with 16-bit keys, more per cache line; refresh age on a hit | SF, Berserk, Stormphrax | Berserk [ba9b551](https://github.com/jhonnold/berserk/commit/ba9b551) +0.8 (yellow); matters at long clocks with a full table | +0..3 (40/15) | M | key collisions; `is_pseudo_legal` already guards moves | node clock at 40/15-like depth |
| G24 | **Remove the killer** (simplification): SF and Stormphrax dropped killers once histories were rich | SF | SF [2343f71](https://github.com/official-stockfish/Stockfish/commit/2343f71f), [985b9fd](https://github.com/official-stockfish/Stockfish/commit/985b9fd7) non-regression | 0 (simpler) | S | | `-10 0` |

Not in the table because they are already there in a comparable form:
staged picker with capture history, continuation history, cutoff count,
eval-swing history, NMP verification, multi-cut, double / triple and
negative extensions, deeper / shallower re-search, correction by pawn and
non-pawn keys, mate distance pruning, aspiration with fail-high depth
reduction, node-share time scaling. Lazy-SMP refinements (shared histories,
thread voting) matter little: CCRL Blitz and 40/15 single-CPU lists play
one thread.

## 3. Earlier rejections that deserve a retest

Each of these was decided at fixed nodes only, on too few games, or with an
implementation flaw that our audit of 2026-12-14 15:15 had already pointed out.

| Experiment | Recorded result | Why it is not settled | Retest |
|---|---|---|---|
| `f_cont_corr` | +19.7 at 30k, +22 at 300k, −1.7 +/- 12 node clock | the node-clock test was 600 games: +/- 12 cannot reject +5, and the references measure +1.6 to +5.5 | node clock, SPRT `0 10` to the end, each side at its own rate (the 769×769 table costs cache) |
| `f_prior_hist` | −22.2 +/- 16.0, 20k nodes | used the full cutoff bonus; the references scale it down and condition it (G4) | rebuild with its own scaled bonus, node clock |
| `f_threat_hist` | +18.6 +/- 33.6, 300 games at 3,000 nodes on 0.1.0 | 300 games at 3,000 nodes on an old network says nothing; attack map built at every node | compute lazily, node clock (G6) |
| `f_qs_see` | −8.1 +/- 35.1, 300 games at 3,000 nodes | same; it also drops capturing under-promotions | fix, node clock |
| `f_pawn_hist` | +3.7 +/- 10.6, 30k nodes | not in `quiet_history`, so pruning and ordering disagree; Obsidian measured +3.7 for this exact fix | fix, node clock (G10) |
| `f_capt_fut` | +4.0 +/- 11.1, 30k nodes | uses the quiet reduction table for captures; SF counts it about 2 Elo | fix, node clock |
| `f_fh_damp`, `f_rfp_ttpv`, `f_qs_exact`, `f_halfmove`, `f_piece_corr`, `f_nmp_cut` | all within +/- 11 at 20-30k nodes (`f_nmp_cut` stopped at 1014 games) | 2,000 shallow games cannot see +/- 5; the first four have positive reference measurements (G16, G17, SF's fifty-move scaling, SF [60351b9](https://github.com/official-stockfish/Stockfish/commit/60351b9d) for minor / major) | node clock, one at a time, the ones with reference evidence first |
| `f_hindsight` | +11.3 +/- 21.7, 584 games, stopped | unfinished | node clock (G8) |
| `f_post_lmr` | never run | | node clock (G9) |
| `f_tm_fall` | +3.4 after 507 games, stopped | unfinished; time management needs the node clock or the clock | node clock to the end (G15) |
| `f_tt_strict` | −11.9 +/- 12.1, 30k nodes | lost at shallow fixed nodes; SF's version of the rule is said to scale with depth. Low priority | 300k nodes before anything else |
| `f_corr_unc` | −24.9 +/- 15.9, 30k nodes | a whole ply of reduction per 16 cp was far too strong (the tree grew 32 %); the references use a small weight | only after G7, as one SPSA-tuned term |

## 4. Ranked: the top 15 by expected Elo per effort

Estimates are mine (inferred from the measurements above, scaled for an
engine below the reference); each is decided only by its own node-clock
SPRT `0 10`.

| Rank | Item | Exp. Elo | Effort | Why this rank | Sources |
|---|---|---|---|---|---|
| 1 | G2 store the static eval at once | +3..6 | S | half a day, pure speed, four engines measured it | Weiss 0ce05a9, Obsidian 997246d, Alexandria aef4819, Ethereal 7bf8ee0 |
| 2 | G3 histories from TT cutoffs | +2..5 | S | a dozen lines; old, robust result | SF 86347100, Weiss 5168a50 / e13dda2, Obsidian 8da3a3e |
| 3 | Finish the built switches: `f_hindsight`, `f_post_lmr`, `f_pawn_hist` (fixed), `f_cont_corr` (G8, G9, G10, G12) | +2..4 each | S (test time only) | code exists; only the deciding node-clock runs are missing | SF 5297ba0a, Alexandria 915558d, Obsidian 06d7965, Berserk 525dab9 |
| 4 | G1 upcoming repetition | +3..6 | M | every reference has it; large at our level (Weiss +5 to +6) | SF 91a76331 / 6b782211, Weiss 073eda5 / fe8e513, Berserk f77ac3e, Alexandria f8bb75d |
| 5 | G6 threat-indexed histories, lazy | +3..6 | S | switch exists; make the map lazy, add captures | Ethereal 341c43f / b0e3d52, Berserk 716b009 / 6df0179 |
| 6 | G4 prior-move fail-low bonus, scaled | +2..4 | S | our loss came from a known flaw | SF 64656f85 / 7395d568 / d275bf96 |
| 7 | G15 time management by score fall and instability | +3..8 | M | the clock is where we play; the references' TM patches are among their biggest | SF 20484ccd, Alexandria 49391d7 / a6fedca, Ethereal 60f4d5c |
| 8 | G5 threat-aware quiet ordering and check bonus | +4..8 | M | the largest ordering gains SF had in recent years | SF 08e0f52b / 65ece7d9 / dc0c441b |
| 9 | G7 fractional LMR with weighted terms, then SPSA | +5..15 | M + tune | biggest single item, but it needs a long tune to pay off | SF search.cpp (1/1024 reductions), Berserk ad9cc18 / d7e1f05, SF 6847be2c |
| 10 | G11 continuation plies 3 / 6 and low-ply history | +2..4 | S | cheap table reads | SF 38e830af / 7701d0b3 / 7ac745a7 |
| 11 | G13 singular extension reach | +2..5 | S | gate and margin changes; Weiss gained much from lower depth | Weiss 55edc99 / 793528d, SF 4e898648 |
| 12 | G14 quiescence pruning and the in-check fix | +2..5 | S | fixes a real defect on the way | SF d5f86b63 / 95d7369e, Obsidian e0c2b3a |
| 13 | G12 gravity update for the correction tables | +2..4 | S | one function | Berserk f5033c4, Alexandria 10b37e8 |
| 14 | G16 + G17 retest fail-high softening and RFP refinements | +1..3 | S | built or nearly; references positive | SF 91a4cea4 / 1db969e6, Berserk d8baece |
| 15 | G21 + G18 more IIR, shallower after alpha raised | +1..3 | S | small, cheap | Ethereal 0850fdd, SF db147fe2 / 9eb7b607 |

Order of work that follows from this: the three S items that need no new
design (1, 2, 3) first, on the node clock; then G1 and G6; then the time
manager on the clock; G7 last, because its value comes from the tune that
follows it, and every earlier item adds terms the tune should see.

## Sources

- Stockfish `src/search.cpp`, `src/movepick.cpp`, `src/timeman.cpp` at
  master (2026-12-15) and at `sf_16` (whose comments carry the project's
  own per-feature Elo estimates); commit messages with fishtest links, at
  `https://github.com/official-stockfish/Stockfish/commit/<sha>`.
- OpenBench results in the commit messages of
  [Alexandria](https://github.com/PGG106/Alexandria),
  [Berserk](https://github.com/jhonnold/berserk),
  [Obsidian](https://github.com/gab8192/Obsidian),
  [Weiss](https://github.com/TerjeKir/weiss),
  [Ethereal](https://github.com/AndyGrant/Ethereal); feature presence read
  from the current search sources of those and of
  [Stormphrax](https://github.com/Ciekce/Stormphrax) and
  [Viridithas](https://github.com/cosmobobak/viridithas), whose commits do
  not carry results.
- Marcel van Kervink, "Detecting upcoming repetitions" (the cuckoo method),
  linked from SF 6b782211.
- Chess Programming Wiki, "Static Evaluation Correction History".
- Our `EXPERIMENTS.md`, `HISTORY.md` and our private research notes of
  2026-12-14.
