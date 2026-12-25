"""gmap.py: which game does a root belong to: replay the games file and look the board up"""
import re,sys,numpy as np; from multiprocessing import Pool
sys.path.insert(0,'.'); from strong2 import rec,mv; import chess
def one(a):
    k,g=a; fen=re.search(r'\[FEN "([^"]+)"',g); M=mv.findall(g[g.rindex(']\n'):].replace('\n',' ')); b=chess.Board(fen.group(1),chess960=True); o={}
    try:
        for i,(san,_,_) in enumerate(M): o[rec(b,0,1)[:24].tobytes()+bytes([i&255,b.turn])]=k; b.push(b.parse_san(san))
    except ValueError: pass
    return o
if __name__=='__main__':
    G=open('tr/g.pgn').read().split('[Event ')[1:4101]; D={}
    with Pool(5) as p:
        for o in p.imap_unordered(one,list(enumerate(G)),50): D.update(o)
    R=np.fromfile('tr/leaf.bin.roots',np.uint8).reshape(-1,32); ply=R[:,30].astype(int)+256*R[:,31]
    g=np.array([D.get(r[:24].tobytes()+bytes([int(p)&255,1-(int(r[27])&1)]),-1) for r,p in zip(R,ply)]); print((g<0).mean(),'not found',len(np.unique(g)),'games'); np.save('rootgame.npy',g)
