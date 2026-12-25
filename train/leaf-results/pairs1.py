"""pairs1.py: leaves of small searches -> candidates for the choice test. PART 1: per root the leaves on which the cured label moves most, up and down. AdvantageLab"""
exec(open('cure.py').read()); import pickle
W=pickle.load(open('W.pkl','rb'))['entries']; L=np.fromfile('tr/leaf.bin',np.uint8).reshape(-1,48); RT=np.fromfile('tr/leaf.bin.roots',np.uint8).reshape(-1,32); print(len(L),'leaves',len(RT),'roots')
rid=L[:,40:44].copy().view('<u4')[:,0].astype(int); rs=RT[:,24:26].copy().view('<i2')[:,0].astype(float); raw=L[:,24:26].copy().view('<i2')[:,0].astype(float) # both White's view
k=(L[:,26]<2)&(abs(raw-rs[rid])<=250)&(abs(rs[rid])<1200)&(L[:,39]<60); L=L[k]; rid=rid[k]; print(len(L),'in play')
rec=L[:,:32].copy(); rec[:,26]=1; rec[:,27]&=1; rec.tofile('lv.bin')
A=' '.join('nets/%s.nnue=lv-%s.i16'%(n,n) for n in G); subprocess.run('./passcouncil 5 lv.bin 0 0 '+A,shell=True,check=True)
s=Set('lv'); es=Set('es'); x=s.four(); xe=es.four()
# the self-play curve, applied to the leaves
def curve2(xa,y,ba,xb,bb):
    a_=np.clip(xa/100,-15,15); b_=np.clip(xb/100,-15,15); O=np.empty(len(xb)); F=lambda a:np.stack([np.ones_like(a),a,a*np.minimum(abs(a),4)/4,a*np.minimum(abs(a),1.5)/1.5],1)
    for b in range(16):
        q=ba==b; r=bb==b
        X=F(a_[q]); w=np.array([0,1.,0,0])
        for _ in range(15): p=S(X@w); J=X*(p*(1-p))[:,None]; w-=np.clip(np.linalg.solve(J.T@J+1e-6*np.eye(4)*q.sum(),J.T@(p-y[q])),-1,1)
        O[r]=F(b_[r])@w
    return O
lg=curve2(xe,es.y,es.bk,x,s.bk); sg=np.where(s.R[:,27]&1,-1,1); p=S(lg); q=S(lg*(1+s.X(x)@W)); d=sg*(q-p); pw=np.where(sg>0,p,1-p); deep=rs[rid]; near=abs(sg*x-deep)<=200
np.savez('lv.npz',lg=lg*sg,d=d,pw=pw,rid=rid)
RG=np.load('rootgame.npy'); rng=np.random.default_rng(6); o=np.lexsort((d,rid)); r=rid[o]; st=np.flatnonzero(np.r_[True,r[1:]!=r[:-1]]); en=np.r_[st[1:],len(r)]; C=[];sc=[];ro=[]
for a,b in zip(st,en):
    z=o[a:b]; z=z[near[z]]
    if len(z)<4 or RG[r[a]]<0: continue
    C.append(z); sc.append(d[z[-1]]-d[z[0]]); ro.append(r[a])
sc=np.array(sc); ro=np.array(ro); gm=RG[ro]; print(len(C),'roots; widest gap inside a root, by tenths',np.round(np.quantile(sc,np.arange(0,1.01,.1)),3)); q=np.lexsort((-sc,gm)); f=np.r_[True,gm[q][1:]!=gm[q][:-1]]; rank=np.arange(len(q))-np.maximum.accumulate(np.where(f,np.arange(len(q)),0)); top=q[rank<8]
A=[np.c_[np.unique(np.r_[C[i][:4],C[i][-4:]]),] for i in top]; np.save('cand.npy',np.concatenate([np.c_[a,np.full(len(a),ro[i])] for a,i in zip(A,top)]))
p2=rng.permutation(len(C)); cnt={}; B=[]
for i in p2:
    if cnt.get(gm[i],0)<4: cnt[gm[i]]=cnt.get(gm[i],0)+1; z=rng.permutation(C[i])[:6]; B.append(np.c_[z,np.full(len(z),ro[i])])
B=np.concatenate(B); np.save('candr.npy',B); print(sum(map(len,A)),'candidates for pairs,',len(B),'by lot')
