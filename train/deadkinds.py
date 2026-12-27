"""deadkinds.py: rows whose look-ahead label calls a dead draw a win, told from the 32 bytes of the record alone.

Counted on our own self-play only (v035d, v031d, v033, v034 with its factors divided out), one vote a game, found on
one half of the games and confirmed on the other. No tablebase, no outside engine. DataInventor, 27 December 2026.

dead_kinds(data) -> uint8 per record:
  0  nothing known against the label
  1  WRONG BISHOP: king, one or more bishops of one shade and one or more pawns, all on the a-file or all on the h-file,
     no bishop of the shade of the promotion square, against the BARE king that stands on the promotion square or next
     to it. A draw by the rules, proved (prove.py): that king always has a move that keeps him there, or is stalemated.
  2  TWO KNIGHTS and nothing else against the bare king: mate cannot be forced.
  3  as 1, but the defender also has one or more pawns, all on the same rook file and in front of ours (blocked).
  4  as 1, but the defender has other pawns (no piece): mostly drawn, but some are really won. Not proved.
What to do: 1 and 2 get the final label 0, which is exact; 3 was drawn in all 329 games and is left out.
Simplest form, also right: leave out 1, 2 and 3:  use &= ~np.isin(dead_kinds(data), (1, 2, 3))
4 keeps its label: 7 to 20 of 100 games are won. Only bytes 0 to 11 are read: raw game files and dealt files alike.
Boards with more than 8 men count as 0 (the generator's own rule for 1, `dead_draw` in src/datagen.rs, has no such bound).
Do NOT widen 1 to a king further from the corner: beside the games those labels (about +1000) are right.
"""
import numpy as np

_two = lambda f: np.array([f(b & 15) + f(b >> 4) for b in range(256)], np.uint8)
_HEAVY, _BISHOP, _KNIGHT = _two(lambda c: c in (3, 4, 9, 10)), _two(lambda c: c in (2, 8)), _two(lambda c: c in (1, 7))


def dead_kinds(data):
    out = np.zeros(len(data), np.uint8)
    occ = np.ascontiguousarray(data[:, :8]).view("<u8")[:, 0]
    few = np.flatnonzero(np.bitwise_count(occ) <= 8)
    d = data[few, 8:12]  # unused places hold 0, a white pawn: harmless for these three
    some = lambda table: table[d[:, 0]] + table[d[:, 1]] + table[d[:, 2]] + table[d[:, 3]]
    few = few[(some(_HEAVY) == 0) & ((some(_BISHOP) > 0) | (some(_KNIGHT) == 2))]
    if len(few) == 0:
        return out
    d, occ = data[few], occ[few].copy()
    n = np.bitwise_count(occ).astype(int)
    code = np.stack((d[:, 8:12] & 15, d[:, 8:12] >> 4), axis=2).reshape(-1, 8).astype(int)
    code[np.arange(8) >= n[:, None]] = 15
    square = np.zeros((len(d), 8), int)
    for i in range(8):
        low = occ & (~occ + np.uint64(1))
        square[:, i] = np.where(occ != 0, np.bitwise_count(low - np.uint64(1)), 0)
        occ &= ~low
    file, rank = square & 7, square >> 3
    shade = (rank + file) & 1  # 1: the light squares
    for us, them, last_rank in ((0, 6, 7), (6, 0, 0)):
        count = lambda piece: (code == piece).sum(1)
        pawns, knights, bishops = count(us), count(us + 1), count(us + 2)
        their_pieces = sum(count(them + p) for p in (1, 2, 3, 4))
        bare = count(them) + their_pieces == 0
        out[few[bare & (knights == 2) & (pawns + bishops == 0)]] = 2
        for corner in (0, 7):  # the file of the pawns
            kind = (pawns > 0) & (bishops > 0) & (knights + their_pieces == 0)
            kind &= ~((code == us) & (file != corner)).any(1)
            kind &= ~((code == us + 2) & (shade == ((last_rank + corner) & 1))).any(1)
            away = np.maximum(abs(file - corner), abs(rank - last_rank))
            kind &= ((code == them + 5) & (away <= 1)).any(1)
            up = rank if us == 0 else 7 - rank
            blocked = ~((code == them) & (file != corner)).any(1)
            blocked &= np.where(code == them, up, 9).min(1) > np.where(code == us, up, -1).max(1)
            out[few[kind]] = np.where(bare[kind], 1, np.where(blocked[kind], 3, 4))
    return out
