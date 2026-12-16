# The samples everything else reads: 40 roots from games, then 20,000 positions to label
# (4,000 from games, 4,000 one step beside, 12,000 from the search tree). Usage: sample.py roots | label | dense
import sys, numpy as np, recs, netio
R = recs.load('lab_data/g.bin'); sib = (R[:,27]&8)>0; quiet = (R[:,27]&2)==0
if sys.argv[1] == 'roots':
    sc = recs.score(R); pl = recs.ply(R); ok = np.where(~sib&(abs(sc)<250)&(pl>12)&(pl<110))[0]
    F = [recs.fen(R[i]) for i in np.random.default_rng(3).choice(ok,40,False)]
    open('lab_data/roots.fen','w').write('\n'.join(F)+'\n'); open('lab_data/roots10.fen','w').write('\n'.join(F[:10])+'\n')
elif sys.argv[1] == 'label':
    rng = np.random.default_rng(5); g = rng.choice(np.where(~sib&quiet)[0],4000,False); s = rng.choice(np.where(sib&quiet)[0],4000,False)
    F = open('lab_data/tree.bin.fen').read().split('\n')[:-1]; t = np.sort(rng.choice(len(F),12000,False)); np.save('lab_data/tidx.npy',t)
    L = [recs.fen(R[i]) for i in g]+[recs.fen(R[i]) for i in s]+[F[i] for i in t]
    for k in range(5): open(f'lab_data/l{k}.fen','w').write('\n'.join(L[k::5])+'\n')
else:
    hd,_ = netio.tree('lab_data/dense.bin'); F = open('lab_data/dense.bin.fen').read().split('\n'); rng = np.random.default_rng(2); T = []
    for r in range(10):
        I = np.where(hd[:,0]==r)[0]; T.append(np.sort(rng.choice(I[len(I)//5:],1000,False)))
    T = np.concatenate(T); np.save('lab_data/didx.npy',T)
    for k in range(5): open(f'lab_data/d{k}.fen','w').write('\n'.join(F[i] for i in T[k::5])+'\n')
