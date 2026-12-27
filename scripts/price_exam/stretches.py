"""(needs the package `chess`) stretches.py OUT COUNT SEED PGN... : stretches of four own moves of one side, begun at a uniformly drawn own move of a game."""
import sys,random,chess.pgn,glob
out,count,seed=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]); r=random.Random(seed); files=sorted(f for g in sys.argv[4:] for f in glob.glob(g)); G=[]
for f in files:
    with open(f) as h:
        while (g:=chess.pgn.read_game(h)):
            m=[x.uci() for x in g.mainline_moves()]
            if len(m)>=20: G.append((g.board().fen(),m))
print(len(G),'games, plies',sum(len(m) for _,m in G)/len(G))
L=[]
for k,(f,m) in enumerate(G):
    for t in range(0,len(m)-6): L.append((k,t))
r.shuffle(L); L=L[:count]
with open(out,'w') as h:
    for i,(k,t) in enumerate(L): h.write(f's{i}\t{G[k][0]}\t{t}\t{" ".join(G[k][1][:t+6])}\n')
