import sys,time,numpy as np,torch,torch.nn as nn
dev='mps'
def feats(occ_sq,code,valid,stm,kw,kb):
    # same layout as the engine, one king bucket, mirrored
    def view(king,flip,own):
        mir=np.where((king&7)>=4,7,0);col=code//6;kind=code%6;side=col if own==0 else 1-col
        return np.where(valid,side*384+kind*64+(occ_sq^flip^mir[:,None]),768)
    w,b=view(kw,0,0),view(kb^56,56,1);wt=(stm==0)[:,None]
    n=valid.sum(1);bk=np.clip((n-2)//4,0,7)
    return np.where(wt,w,b).astype(np.int16),np.where(wt,b,w).astype(np.int16),bk.astype(np.int8)
def records(R):
    n=len(R);bits=np.unpackbits(R[:,:8],axis=1,bitorder='little').astype(bool)
    sq=np.where(bits,np.arange(64),64);sq.sort(1);sq=sq[:,:32];valid=sq<64;sq=np.minimum(sq,63)
    p=R[:,8:24];code=np.stack([p&15,p>>4],2).reshape(n,32).astype(int);stm=R[:,27]&1
    sc=R[:,24:26].copy().view('<i2')[:,0].astype(np.float32);sc=np.where(stm==1,-sc,sc)
    return feats(sq,code,valid,stm,R[:,28].astype(int),R[:,29].astype(int))+(sc.astype(np.float32),)
def load(paths,limit=None):
    out=[]
    for p in paths:
        R=np.fromfile(p,dtype=np.uint8);R=R[:len(R)//32*32].reshape(-1,32)
        R=R[(R[:,27]&2)==0]
        if limit:R=R[:limit]
        for i in range(0,len(R),500000):out.append(records(R[i:i+500000]))
    return [np.concatenate(x) for x in zip(*out)]
PI={c:i for i,c in enumerate("PNBRQKpnbrqk")}
def fens(F):
    n=len(F);sq=np.full((n,32),64);code=np.zeros((n,32),int);stm=np.zeros(n,int);k=np.zeros((n,2),int)
    for i,f in enumerate(F):
        b,s=f.split(' ')[:2];stm[i]=s=='b';a=[];q=56
        for c in b:
            if c=='/':q-=16
            elif c.isdigit():q+=int(c)
            else:
                a.append((q,PI[c]));q+=1
                if c=='K':k[i,0]=q-1
                if c=='k':k[i,1]=q-1
        for j,(x,y) in enumerate(a):sq[i,j]=x;code[i,j]=y
    v=sq<64;return feats(np.minimum(sq,63),code,v,stm,k[:,0],k[:,1])
class Net(nn.Module):
    def __init__(s,H):
        super().__init__();s.ft=nn.Linear(768,H);s.out=nn.Linear(2*H,8)
        nn.init.uniform_(s.ft.weight,-.05,.05);nn.init.constant_(s.ft.bias,.1);nn.init.normal_(s.out.weight,0,.5/np.sqrt(H));nn.init.zeros_(s.out.bias)
    def hid(s,u,t):
        def d(i):return torch.zeros(len(i),769,device=i.device).scatter_(1,i,1.)[:,:768]
        return torch.cat([s.ft(d(u)),s.ft(d(t))],1).clamp(0,1)**2
    def forward(s,u,t,b):return s.out(s.hid(u,t)).gather(1,b[:,None])[:,0]
def train(D,H,passes=12,seed=0,bs=8192,lr=4e-3,wd=.1,penalty=None):
    torch.manual_seed(seed);rng=np.random.default_rng(seed);m=Net(H).to(dev);n=len(D[0]);steps=passes*n//bs
    o=torch.optim.AdamW(m.parameters(),lr=lr,weight_decay=wd);sch=torch.optim.lr_scheduler.CosineAnnealingLR(o,steps)
    T=[torch.from_numpy(np.ascontiguousarray(x)) for x in D];y=torch.sigmoid(T[3]/400);k=0;t0=time.time()
    while k<steps:
        P=torch.from_numpy(rng.permutation(n))
        for i in range(0,n-bs+1,bs):
            j=P[i:i+bs];u,t,b=T[0][j].to(dev).long(),T[1][j].to(dev).long(),T[2][j].to(dev).long();yy=y[j].to(dev)
            l=((torch.sigmoid(m(u,t,b))-yy)**2).mean();o.zero_grad();l.backward();o.step();sch.step();k+=1
            if k%2000==0:print('   step',k,'/',steps,'loss %.2f'%(l.item()*1e4),'%.0f pos/s'%(k*bs/(time.time()-t0)),flush=True)
            if k>=steps:break
    return m.eval()
def predict(m,X):
    o=[]
    with torch.no_grad():
        for i in range(0,len(X[0]),8192):o.append(m(*[torch.from_numpy(np.ascontiguousarray(x[i:i+8192])).to(dev).long() for x in X[:3]]).cpu().numpy())
    return np.concatenate(o)
sg=lambda x:1/(1+np.exp(-x))
def truth():
    S={};L=np.load('lab_data/labels.npy');F=['']*20000
    for k in range(5):F[k::5]=open(f'lab_data/l{k}.fen').read().split('\n')[:-1]
    kind=np.repeat([0,1,2],[4000,4000,12000]);ok=(L[:,0]!=32000)&(abs(L[:,1])<20000);q=ok&(L[:,2]==0)
    for n,M in (('game',q&(kind==0)),('beside',q&(kind==1)),('tree',q&(kind==2)),('tree noisy',ok&(kind==2)&(L[:,2]==1))):
        I=np.where(M)[0];S[n]=fens([F[i] for i in I])+(L[I,1],L[I,0])
    return S
def report(m,S,tag):
    s=f'{tag:22s}'
    for n,X in S.items():
        p=predict(m,X);y=sg(X[3]/400.);s+=f' | {n} {np.mean((sg(p)-y)**2)*1e4:6.1f}'
    print(s,flush=True)
