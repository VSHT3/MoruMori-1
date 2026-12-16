# Threat inputs

Branch `experiment/threats`. A second set of network inputs that says which
piece attacks or defends which. Results are in `EXPERIMENTS.md`.

## What the others did

All four engines below start from the same idea, published by Monty
(jw1912, Viren6): one feature per pair of pieces in which the second stands
on a square the first attacks, oriented like the piece-square inputs, added
into the same first layer.

| Engine | Feature set | Width | Fixed nodes | Clock |
|---|---|---|---|---|
| Reckless ([5bc41e8](https://github.com/codedeliveryservice/Reckless/commit/5bc41e8)) | 66,864 threats + 768x10 king buckets, 8-bit threat weights | 384 (was 768) | +53.4 ± 2.4 | +4.2 ± 2.7 at 8+0.08 |
| PlentyChess ([#400](https://github.com/Yoshie2000/PlentyChess/pull/400), [#411](https://github.com/Yoshie2000/PlentyChess/pull/411)) | 79,856 threats + 768x12 | 640 (was 1792) | +45.5 ± 2.2 | −3.1 ± 2.9 at 8+0.08; 8-bit weights then +9.9 STC, +3.3 LTC |
| Stockfish SFNNv10 ([8e5392d7](https://github.com/official-stockfish/Stockfish/commit/8e5392d7)) | Full_Threats (now 59,808 after moving pawn-pawn pairs to PP_3Wide) + HalfKAv2_hm | 1024 | – | passed STC [0,2] and LTC [0.5,2.5]; about +14 at ARM LTC |
| Cinder ([#1158](https://github.com/brunocodutra/cinder/pull/1158)) | same encoding as Stockfish (59,808) plus pawn pairs | 1024 | not published | not published |

What they agree on, and what we take:

- **Kings are never targets.** Attacks on a king are checks, and positions
  in check are not in our data at all.
- **Pairs of the same type that attack each other count once** (two rooks on
  a file, two knights a knight's move apart, a white and a black pawn): the
  two features would always be on together. Kept: the one whose attacker
  stands on the lower square of the view.
- **Numbering by empty-board attack pattern**: a feature is the pair of
  piece kinds, the attacker's square, and the place of the target square in
  the attacker's empty-board pattern. Dense, so no wasted rows.
- **Orientation without king buckets**: flipped for Black, mirrored with the
  king's half of the board. Only a mirror change forces a rebuild.
- **8-bit weights.** The rows are the memory traffic; PlentyChess got +10 at
  STC from halving them. We store them as i8 from the start.

Where they differ: Stockfish and PlentyChess drop king attackers and limit
pawn targets to knights and rooks (Stockfish moved pawn-pawn pairs to a
separate set); Reckless keeps kings as attackers and lets pawns hit pawns,
knights and rooks; both drop bishop- and rook-on-queen pairs. Those choices
came from many tests on billions of positions; we do not have the data to
re-tune them, so we take the plainest complete version and let training
decide which pairs matter: every attacker type (pawn, knight, bishop, rook,
queen, king, both sides) on every non-king target (both sides).

## The feature set

- Attacker: 12 kinds as the viewer sees them (own or the opponent's pawn,
  knight, bishop, rook, queen, king). Target: 10 kinds (no kings).
- Attack patterns on the empty board, in the view's orientation: own pawns
  attack up the board, the opponent's down; pawns only on ranks 2-7. Summed
  over all squares: pawn 84, knight 336, bishop 560, rook 896, queen 1,456,
  king 420 target squares.
- Size: 10 targets x 2 sides x (84 + 336 + 560 + 896 + 1,456 + 420) =
  **75,040 features** per view, next to the 768 x buckets piece-square
  features. Header word 13 = 1 marks a network that has them; older files
  have 0 there and load exactly as before.
- A slider sees only the first piece on each line (no x-rays: Coda measured
  x-ray features as a loss once a bug was fixed). So a position has at most 8
  threats per piece, 256 in all; a typical middlegame position 40-70.
- Weights: one row of HIDDEN 8-bit weights per feature, at most 127 in
  255ths (|w| <= 0.498). 256 x 127 = 32,512 fits a 16-bit accumulator, so
  the threat sum is exact; the piece accumulator is exact as before; their
  sum goes through a saturating add, which gives the same value after the
  clamp to 0..255 as the true sum would. Size: 75,040 x HIDDEN bytes = 19 MB
  at 256 wide, 58 MB at 768.

## Accumulator updates

The piece accumulator is unchanged. Threats get a second accumulator per view
and ply, independent of the king bucket:

- Every ply keeps the sorted list of its board's threats (packed keys:
  attacker square, target square, both pieces). It is built only when the
  ply is evaluated: at most 32 attack lookups.
- To compute ply p, take the nearest ancestor that has a threat accumulator
  for that view. If it was computed in the same orientation, the change is
  the symmetric difference of the two sorted lists (a merge), and only those
  rows are added and subtracted. Otherwise (the king crossed the d/e line),
  it is rebuilt from zero: 40-70 rows.
- Diffing whole lists instead of deriving the change from the move (as
  Reckless and Stockfish do, with discovered and blocked slider lines) is
  simpler to get right and handles any distance between ancestor and child,
  so lazy evaluation keeps working: an unevaluated node costs nothing. A
  quiet move changes typically 6-20 threats.
- `tests::network_updates_are_exact` (built for a threat network) checks
  lazy, multi-ply and orientation-changing updates against a fresh
  computation; the trainer checks its GPU enumeration against a plain
  Python one, and the engine's `eval` against its integer arithmetic.

## Cost

Per evaluated node: listing the threats (about 32 magic lookups and a merge),
then roughly 10-20 row updates per view. At 256 wide the 19 MB of rows mostly
fit the 13900K's 36 MB L3; at 768 wide the 58 MB do not, and each row is 12
cache lines from memory. Expected nps cost before measuring: 15-25% at 256
wide, 30-45% at 768 wide; others report the same order (Reckless halved its
width to pay for it). The measured numbers are in `EXPERIMENTS.md`.

## What decides it

Fixed nodes is only a filter; others saw +45 to +53 there and −3 to +4 on a
short clock. The decision is the clock (or node clock with each build at its
measured rate) at equal width, then whether the gain survives at 768 wide
on the production data.
