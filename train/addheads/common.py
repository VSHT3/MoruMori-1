import numpy as np, netio
N=netio.net(); KB=np.frombuffer(open('main/nets/MoruMori-1.nnue','rb').read(52)[20:52],np.uint8).astype(int)
FT=np.concatenate([N['ft'],np.zeros((1,768),np.int16)]).astype(np.float32)/255; BIAS=N['bias'].astype(np.float32)/255
OW=N['ow'].astype(np.float32)/N['qb']; OB=N['ob'].astype(np.float32)/(255*N['qb'])
def feats(sq,code,valid,stm,kw,kb):
    def view(k,flip,own):
        mir=np.where((k&7)>=4,7,0); kk=(k^flip)^mir; col=code//6; side=col if own==0 else 1-col
        b=KB[(kk>>3)*4+(kk&7)]
        return np.where(valid,b[:,None]*768+side*384+(code%6)*64+(sq^flip^mir[:,None]),3072)
    w,b=view(kw,0,0),view(kb,56,1); wt=(stm==0)[:,None]
    return np.where(wt,w,b),np.where(wt,b,w),np.clip((valid.sum(1)-2)//4,0,7)
def records(R):
    n=len(R); bits=np.unpackbits(R[:,:8],axis=1,bitorder='little').astype(bool)
    sq=np.where(bits,np.arange(64),64); sq.sort(1); sq=sq[:,:32]; valid=sq<64; sq=np.minimum(sq,63)
    p=R[:,8:24]; code=np.stack([p&15,p>>4],2).reshape(n,32).astype(int); stm=R[:,27]&1
    sc=R[:,24:26].copy().view('<i2')[:,0].astype(np.float32); sc=np.where(stm==1,-sc,sc)
    return feats(sq,code,valid,stm,R[:,28].astype(int),R[:,29].astype(int))+(sc,)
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
    return feats(np.minimum(sq,63),code,sq<64,stm,k[:,0],k[:,1])
def hidden(u,t):
    def f(i):
        a=np.repeat(BIAS[None],len(i),0)
        for j in range(32):
            m=i[:,j]<3072
            if not m.any(): break
            a+=FT[i[:,j]]
        np.clip(a,0,1,out=a); return a*a
    return np.concatenate([f(u),f(t)],1)
sg=lambda x:1/(1+np.exp(-x))
def truth():
    L=np.load('lab_data/labels.npy');F=['']*20000;FL=np.zeros(20000,np.uint8)
    for k in range(5):
        F[k::5]=open(f'lab_data/l{k}.fen').read().split('\n')[:-1];FL[k::5]=np.fromfile(f'lab_data/l{k}.flags',np.uint8)
    kind=np.repeat([0,1,2],[4000,4000,12000]);ok=(L[:,0]!=32000)&(abs(L[:,1])<20000);q=ok&(L[:,2]==0)
    return F,L,FL,{'game':q&(kind==0),'beside':q&(kind==1),'tree':q&(kind==2),'noisy':ok&(kind==2)&(L[:,2]==1)}
