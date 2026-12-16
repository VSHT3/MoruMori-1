import re
src=open('e2.py').read().split("R={}")[0];exec(src)
T=np.load('lab_data/didx.npy');L=np.zeros((10000,3),int)
for k in range(5): L[k::5]=np.loadtxt(f'lab_data/d{k}.out',dtype=int)
sg=lambda x:1/(1+np.exp(-np.clip(x,-3000,3000)/400.))
cal={}
for r in range(10):
    I=np.where(hd[:,ROOT]==r)[0];cal[r]=I[:len(I)//5][-6000:]
feat=lambda x,s,keep,m:np.concatenate([(x[:,keep]-m[keep])/65025*s[:,None],s[:,None],np.ones((len(s),1),np.float32)],1)
out={}
def test(c,te,k,tag,r):
    xc,wc=contrib(c);xt,wt=contrib(te);m=xc.mean(0);v=(xc*wc).var(0);keep=np.zeros(1536,bool)
    for p in (0,768): keep[p+np.argsort(-v[p:p+768])[:k]]=True
    f=lambda x,w:(x[:,keep]*w[:,keep]).sum(1)+(m[~keep]*w[:,~keep]).sum(1)+0
    sc=1-2*hd[c,STM].astype(np.float32);st=1-2*hd[te,STM].astype(np.float32)
    ob=lambda i:N['ob'][b[i]]*K*255
    Ec=hd[c,RAW]-ob(c);ok=abs(Ec)<1200
    w=ridge(feat(xc,sc,keep,m)[ok],(Ec-f(xc,wc))[ok],3e-4)
    return f(xt,wt)+feat(xt,st,keep,m)@w+ob(te)
for r in range(10):
    M=slice(r*1000,r*1000+1000);te=T[M];raw,deep,noisy=L[M].T;q=(noisy==0)&(raw!=32000)&(abs(deep)<20000)
    out.setdefault('full 768',[]).append([np.mean((sg(raw)-sg(deep))[q]**2)*1e4,0,0])
    oth=np.concatenate([cal[j][::8] for j in range(10) if j!=r])
    for k in (128,192,256,384):
        for tag,c in (('root',cal[r]),('global',oth)):
            p=test(c,te,k,tag,r);out.setdefault(f'{tag} {k}',[]).append([np.mean((sg(p)-sg(deep))[q]**2)*1e4,np.sqrt(np.mean((sg(p)-sg(raw))[q]**2*1e4)),np.median(abs(p-raw)[q])])
for k in out: print(f'{k:12s} loss vs truth %6.1f   distance from full net %4.1f (loss units^.5), median %4.1f cp'%tuple(np.mean(out[k],0)))
