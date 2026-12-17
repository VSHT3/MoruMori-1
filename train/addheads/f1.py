from solve import *
NAMES="cheap_minor cheap_rook cheap_queen loose_pawn loose_minor loose_rook overload mob_n mob_b mob_r mob_q ring_units ring_pieces ring_weak chk_n chk_b chk_r chk_q pin_piece pin_pawn disc skewer pass_free pass_block pass_stop pawn_threat fork only_c escapes trapped pass_loose mate_net".split()
def F2(f,b):
    f=f.astype(np.float32)/4; ph=((b-3.5)/3.5)[:,None].astype(np.float32); return np.concatenate([f,f*ph,np.ones((len(f),1),np.float32),ph],1)
def sample(x,n,seed,noisy=False):
    R=np.memmap(f'lab_data/{x}.bin',dtype=np.uint8,mode='r');R=R[:len(R)//32*32].reshape(-1,32);f=np.memmap(x+'.feat',dtype=np.int8,mode='r').reshape(-1,64);fl=np.fromfile(f'lab_data/{x}.flags',np.uint8);m=min(len(R),len(fl))
    I=np.where((R[:m,27]&2)==0)[0] if not noisy else np.arange(m); I=I[(I//20000)%10!=9] if seed==0 else I[(I//20000)%10==9]
    I=np.sort(np.random.default_rng(seed).choice(I,min(n,len(I)),False)); r=np.array(R[I]); o=[]
    for i in range(0,len(I),16384):
        u,t,b,s=records(r[i:i+16384]); H=hidden(u,t); k=np.minimum(fl[I[i:i+16384]]&7,4); o.append((((H*OW[b]).sum(1)+OB[b]),(H*0+0)[:,:0],b,s,k,(r[i:i+16384,27]>>1)&1))
    p,_,b,s,k,nz=[np.concatenate(z) for z in zip(*o)]; return p,np.array(f[I]),b,s,k,nz
if __name__=='__main__':
    S=[sample(x,120000,0) for x in 'ABC']; p,f,b,s,k,nz=[np.concatenate(z) for z in zip(*S)]
    X=F2(f,b); y=sg(s/400); q=sg(p); w=q*(1-q); XW=X*w[:,None].astype(np.float32); Amat=(XW.T@XW).astype(float); g=XW.T@(y-q).astype(np.float32)
    ft=np.zeros((20000,64),np.int8)
    for j in range(5): ft[j::5]=np.fromfile(f'l{j}.feat',np.int8).reshape(-1,64)
    XT=F2(ft,Z['b'])
    print('train loss before %.2f'%(np.mean((y-q)**2)*1e4))
    for lam in (3,30,300):
        d=np.linalg.solve(Amat+lam*np.eye(len(g)),g.astype(float)); q2=sg(p+X@d)
        P=P0+400*(XT@d); yt=sg(L_[:,1]/400); AA=M_['game']|M_['beside']|M_['tree']; sc=np.arange(.8,1.6,.02); bb=sc[np.argmin([np.mean((sg(P[AA]*t/400)-yt[AA])**2) for t in sc])]
        print('lam',lam,'train after %.2f'%(np.mean((y-q2)**2)*1e4),' truth '+' '.join('%s %.1f'%(n,np.mean((sg(P[M_[n]]*bb/400)-yt[M_[n]])**2)*1e4) for n in M_),'scale %.2f'%bb)
    d=np.linalg.solve(Amat+30*np.eye(len(g)),g.astype(float))
    # usefulness of each fact: loss increase when it is removed (both its columns)
    C=np.linalg.inv(Amat+30*np.eye(len(g))); u=[]
    for j in range(64):
        J=[j,64+j]; u.append(d[J]@np.linalg.solve(C[np.ix_(J,J)],d[J])/len(y)*1e4)
    for j in np.argsort(u)[::-1][:24]: print(f"{('us ' if j<32 else 'them ')+NAMES[j%32]:18s} loss -{u[j]:.3f}  cp per unit: opening {100*(d[j]+d[64+j]):+.1f} endgame {100*(d[j]-d[64+j]):+.1f}")
