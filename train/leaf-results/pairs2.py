"""pairs2.py STEP: 'fen' cand.npy -> q.txt; 'pick' after exam at 600 nodes -> play.txt (two lines a pair, neighbours) and pair.npz"""
import sys,numpy as np
P_='PNBRQKpnbrqk'
def fen(r):
    occ=int.from_bytes(r[:8].tobytes(),'little'); B=[None]*64; i=0
    for s in range(64):
        if occ>>s&1: B[s]=P_[(r[8+i//2]>>(4*(i&1)))&15]; i+=1
    rows=[]
    for y in range(7,-1,-1):
        t='';e=0
        for x in range(8):
            c=B[y*8+x]
            if c: t+=(str(e) if e else '')+c; e=0
            else: e+=1
        rows.append(t+(str(e) if e else ''))
    c=''
    if B[4]=='K': c+=('K' if B[7]=='R' else '')+('Q' if B[0]=='R' else '')
    if B[60]=='k': c+=('k' if B[63]=='r' else '')+('q' if B[56]=='r' else '')
    return '/'.join(rows)+' '+('b' if r[27]&1 else 'w')+' '+(c or '-')+' - 0 1'
def rd(f):
    b=open(f,'rb').read(); o=0; D={}
    while o+8<=len(b):
        k=int.from_bytes(b[o+4:o+6],'little')
        if o+8+40*k>len(b): break
        D[int.from_bytes(b[o:o+4],'little')]=(k,b[o+6],b[o+8:o+48] if k else b''); o+=8+40*k
    return D
if __name__=='__main__':
    L=np.memmap('lv.bin',np.uint8,'r').reshape(-1,32); z=np.load('lv.npz'); RT=np.memmap('tr/leaf.bin.roots',np.uint8,'r').reshape(-1,32); game=np.load('rootgame.npy'); rng=np.random.default_rng(1)
    if sys.argv[1]=='fen':
        C=np.concatenate([np.load('cand.npy')[:,0],np.load('candr.npy')[:,0]]); u=np.unique(C); np.save('cu.npy',u); open('q.txt','w').writelines('60 %s\n'%fen(L[i]) for i in u); print(len(u),'candidates')
    else:
        u=np.load('cu.npy'); D=rd('q.out'); quiet=np.zeros(len(L),bool); quiet[u]=[i in D and D[i][0]==1 and (D[i][2][5]&3)==0 for i in range(len(u))]; print('quiet',quiet[u].mean()); seen=set()
        # by lot: three quiet leaves a tree, trees with at least two
        C=np.load('candr.npy'); C=C[quiet[C[:,0]]]; F=[]
        o=np.argsort(C[:,1],kind='stable'); C=C[o]; st=np.flatnonzero(np.r_[True,C[1:,1]!=C[:-1,1]]); en=np.r_[st[1:],len(C)]
        for a,b in zip(st,en):
            x=[]; loc=set()
            for i in C[a:b,0]:
                h=L[i].tobytes()[:28]
                if h in seen or len(x)>=3: continue
                seen.add(h); x.append(i)
            if len(x)>=2: F+=[(i,C[a,1],0) for i in x]
        nl=len(F)
        # the widest pairs
        C=np.load('cand.npy'); C=C[quiet[C[:,0]]]; d=z['d'][C[:,0]]; r=C[:,1]; o=np.lexsort((d,r)); C,d,r=C[o],d[o],r[o]; st=np.flatnonzero(np.r_[True,r[1:]!=r[:-1]]); en=np.r_[st[1:],len(r)]; k=en-st>=2; lo,hi=st[k],en[k]-1; gap=d[hi]-d[lo]; g=game[r[lo]]; o=np.argsort(-gap); cnt={}; n=int(sys.argv[2]); PR=[]
        for i in o:
            a,b=L[C[hi[i],0]].tobytes()[:28],L[C[lo[i],0]].tobytes()[:28]
            if cnt.get(g[i],0)>=3 or a in seen or b in seen: continue
            cnt[g[i]]=cnt.get(g[i],0)+1; seen|={a,b}; PR.append((C[hi[i],0],C[lo[i],0],r[lo[i]],gap[i]))
            if len(PR)>=n: break
        F+=[(int(p[j]),int(p[2]),1) for p in PR for j in (0,1)]; PR=np.array(PR)
        # roots as control
        q=(RT[:,27]&130)==0; v=RT[:,24:26].copy().view('<i2')[:,0]; q&=(abs(v)<1000)&(game>=0); j=rng.permutation(np.flatnonzero(q)); _,i=np.unique(game[j],return_index=True); a=j[i]; j=np.delete(j,i); _,i=np.unique(game[j],return_index=True); RR=np.r_[a,j[i]]; F+=[(int(i),int(i),2) for i in RR]
        F=np.array(F); per=rng.permutation(len(F)); F=F[per]; R=np.stack([np.array(RT[i]) if t==2 else np.array(L[i]) for i,_,t in F]); R[:,26]=1; R[:,27]&=1; R.tofile('pl.bin'); np.savez('play.npz',row=F[:,0],root=F[:,1],typ=F[:,2],game=game[F[:,1]],gap=PR[:,3]); open('play.txt','w').writelines('60 %s\n'%fen(x) for x in R); print(nl,'leaves by lot,',len(PR),'pairs (gap mean %.4f, least %.4f),'%(PR[:,3].mean(),PR[:,3].min()),len(RR),'roots;',len(F),'games to play')
