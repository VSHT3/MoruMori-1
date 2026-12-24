"""tbgames.py TBDIR MEN OURS PGN... : the most that sure values with MEN men or fewer could have won for our side (a regular expression on the
engine's name). A side loses a half point it could have kept, at the very most, if within the 12 plies before the game came to MEN men it
thought itself 1.5 pawns ahead and the truth at entry is a draw (or it thought itself safe above -1.5 and the truth is lost), or if it gave
a result away inside. Measuring only."""
import sys, re, collections, chess, chess.pgn, chess.syzygy
tb = chess.syzygy.open_tablebase(sys.argv[1]); men = int(sys.argv[2]); ours = re.compile(sys.argv[3])
EV = re.compile(r'([+-]?(?:M?\d+(?:\.\d+)?))/(\d+)'); C = collections.Counter(); mat = collections.Counter()
def num(c):
    m = EV.search(c)
    if not m: return None
    e = m.group(1); return (-30. if '-' in e else 30.) if 'M' in e else float(e)
def truth(b):
    if b.is_checkmate(): return -1
    if b.is_stalemate() or b.is_insufficient_material(): return 0
    w = tb.probe_wdl(b); return 0 if abs(w) < 2 else w // 2
def name(b): return b.board_fen()
for path in sys.argv[4:]:
    fh = open(path, encoding='utf-8', errors='replace')
    while True:
        g = chess.pgn.read_game(fh)
        if g is None: break
        r = {'1-0': 1, '0-1': -1, '1/2-1/2': 0}.get(g.headers['Result'])
        if r is None: continue
        mine = {True: bool(ours.search(g.headers['White'])), False: bool(ours.search(g.headers['Black']))}
        C['games'] += 1; C['sides'] += sum(mine.values()); b = g.board(); own = {True: [], False: []}; entered = None; ply = 0
        for node in g.mainline():
            x = num(' '.join(node.comments))
            if x is not None: own[b.turn].append((ply, x))
            b.push(node.move); ply += 1
            if chess.popcount(b.occupied) <= men and not b.castling_rights:
                t = truth(b); entered = t if b.turn else -t; break
        if entered is None: continue
        C['came there'] += 1
        for s in (True, False):
            if not mine[s]: continue
            t = entered if s else -entered; got = r if s else -r
            near = [x for p, x in own[s] if p >= ply - 12]
            if near and t <= 0 and max(near) >= 1.5: C['thought to win, not won at entry'] += 1 - t
            if near and t < 0 and max(near) > -1.5 and max(near) < 1.5: C['thought to hold, lost at entry'] += 1
            if got < t: C['given away inside'] += t - got
n = C['sides']; lost = C['thought to win, not won at entry'] + C['thought to hold, lost at entry'] + C['given away inside']
print(men, 'men', dict(C), 'at most %.2f Elo' % (347 * lost / n))
