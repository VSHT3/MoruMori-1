"""selfroots.py: roots for the leaves out of our SELF-PLAY rows (never match games): one row a game, each written as a game of one move so that leafscan searches it once"""
import sys,numpy as np,chess; from pairs2 import fen
I=__import__('os').environ.get('ROWS','rows/'); rng=np.random.default_rng(12); g=np.fromfile(I+'g.i32','<i4'); R=np.memmap(I+'rows.bin',np.uint8,'r').reshape(-1,32); own=np.fromfile(I+'a/own.i16','<i2')/8; k=rng.permutation(np.flatnonzero(abs(own)<1000)); _,i=np.unique(g[k],return_index=True); k=rng.permutation(k[i])[:int(sys.argv[1])]; o=open('tr/s.pgn','w'); n=0; K=[]
for j in k:
    f=fen(R[j]); b=chess.Board(f)
    if not b.is_valid(): continue
    m=next(iter(b.legal_moves),None)
    if m is None: continue
    w=b.turn; o.write('[Event "x"]\n[White "%s"]\n[Black "%s"]\n[Result "1/2-1/2"]\n[FEN "%s"]\n\n1. %s {x}\n\n'%('new' if w else 'old','old' if w else 'new',f,b.san(m))); K.append(j)
np.save('selfroot.npy',np.array(K)); print(len(K),'roots')
