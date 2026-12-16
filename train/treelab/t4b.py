from t3 import *
import netio
# 1. trivial table on top of the production network, cross-validated on the truth set
raw,deep=L[:,0].astype(float),L[:,1].astype(float);c3=np.minimum(FL&7,4)*5+np.minimum((FL>>3)&7,4)
pc=np.zeros(20000,int);I=0
for n in M:
    pc[np.where(M[n])[0]]=S[n][2]
use=ok;e=np.clip(deep-raw,-800,800);pred=raw.copy();fold=np.random.default_rng(0).integers(0,5,20000)
for f in range(5):
    for k in range(25):
        a=use&(fold!=f)&(c3==k);b=(fold==f)&(c3==k)
        if a.sum()>20: pred[b]+=np.median(e[a])
show=lambda t,p:print(f'{t:34s}'+''.join(f' | {n} {np.mean((sg(p[M[n]]/400)-sg(deep[M[n]]/400))**2)*1e4:6.1f}' for n in M),flush=True)

# 2. production network, body frozen, new output heads
N=netio.net();KB=np.frombuffer(open('main/nets/MoruMori-1.nnue','rb').read(52)[20:52],np.uint8).astype(int);print('king buckets',KB.tolist())
def kb_of(R):
    stm=R[:,27]&1;w=R[:,28].astype(int);b=R[:,29].astype(int)^56
    f=lambda k:KB[((k^np.where((k&7)>=4,7,0))>>3)*4+((k^np.where((k&7)>=4,7,0))&7)]
    return np.where(stm==0,f(w),f(b)),np.where(stm==0,f(b),f(w))
def addkb(D,ku,kt):
    g=lambda X,k:np.where(X==768,3072,X.astype(np.int32)+768*k[:,None]);return [g(D[0],ku),g(D[1],kt)]+list(D[2:])
def fen_kb(F):
    out=np.zeros((len(F),32),np.uint8)
    for i,f in enumerate(F):
        b,s=f.split(' ')[:2];q=56;out[i,27]=s=='b'
        for ch in b:
            if ch=='/':q-=16
            elif ch.isdigit():q+=int(ch)
            else:
                if ch=='K':out[i,28]=q
                if ch=='k':out[i,29]=q
                q+=1
    return kb_of(out)
Fs=['']*20000
for k in range(5):Fs[k::5]=open(f'lab_data/l{k}.fen').read().split('\n')[:-1]
SP={n:addkb(ST[n],*fen_kb([Fs[i] for i in np.where(M[n])[0]])) for n in M}
class Prod(nn.Module):
    def __init__(s,tact=True):
        super().__init__();s.tact=tact
        s.emb=nn.Parameter(torch.tensor(np.concatenate([N['ft'],np.zeros((1,768),np.int16)]).astype(np.float32)/255),False)
        s.bias=nn.Parameter(torch.tensor(N['bias'].astype(np.float32)/255),False)
        s.out=nn.Linear(1536,8);s.out.weight.data=torch.tensor(N['ow'].astype(np.float32)/N['qb']);s.out.bias.data=torch.tensor(N['ob'].astype(np.float32)/(255*N['qb']))
        s.t=nn.Linear(1536,12);nn.init.zeros_(s.t.weight);nn.init.zeros_(s.t.bias)
    def hid(s,u,t):
        f=lambda i:s.emb[i].sum(1)+s.bias
        return torch.cat([f(u),f(t)],1).clamp(0,1)**2
    def forward(s,u,t,b):
        p=b&7;o=(b>>3)&7;e=(b>>6)&7;h=s.hid(u,t);r=s.out(h).gather(1,p[:,None])[:,0]
        if s.tact:T=s.t(h);r=r+T.gather(1,o[:,None])[:,0]+T.gather(1,(e+5)[:,None])[:,0]
        return r
def fit(D,tact,passes=3,bs=8192,lr=3e-4):
    torch.manual_seed(0);m=Prod(tact).to(dev);o=torch.optim.AdamW([p for p in m.parameters() if p.requires_grad],lr=lr,weight_decay=0.);n=len(D[0]);st=passes*(n//bs)
    sch=torch.optim.lr_scheduler.CosineAnnealingLR(o,st);T=[torch.from_numpy(np.ascontiguousarray(x)) for x in D];y=torch.sigmoid(T[3]/400)
    for _ in range(passes):
        P=torch.randperm(n)
        for i in range(0,n-bs+1,bs):
            j=P[i:i+bs];l=((torch.sigmoid(m(T[0][j].to(dev).long(),T[1][j].to(dev).long(),T[2][j].to(dev).long()))-y[j].to(dev))**2).mean();o.zero_grad();l.backward();o.step();sch.step()
    return m.eval()
