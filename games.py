import os
S,N=(3,300000) if os.environ.get('LONG') else (8,150000)
os.makedirs('g',exist_ok=True); G=[l.strip().split(' moves ') for l in open('speed_games.txt') if l[0]!='#']
for k,(fen,mv) in enumerate(G):
    mv=mv.split(); o=['setoption name Hash value 64','isready','ucinewgame']
    for i in range(k%S,len(mv),S): o+=[f'position fen {fen} moves {" ".join(mv[:i])}' if i else f'position fen {fen}',f'go nodes {N}','wait']
    open(f'g/{k:03d}.uci','w').write('\n'.join(o+['quit','']))
