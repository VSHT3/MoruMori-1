from tr import *
import netio
def q(p,n=None):return load([p],n)
D=[np.concatenate(x) for x in zip(q('lab_data/A.bin'),q('lab_data/B.bin'),q('lab_data/C.bin'))];print(len(D[0]),flush=True)
S=truth();nets={}
for H in (64,128,512):
    t=time.time();nets[H]=train(D,H,5,0);report(nets[H],S,f'{H} wide, {time.time()-t:.0f} s');torch.save(nets[H].state_dict(),f'lab_data/W{H}.pt')
hd,_=netio.tree('lab_data/dense.bin');F=open('lab_data/dense.bin.fen').read().split('\n');T=np.load('lab_data/didx.npy');L=np.zeros((10000,3),int)
for k in range(5):L[k::5]=np.loadtxt(f'lab_data/d{k}.out',dtype=int)
def hidden(m,X):
    with torch.no_grad():return np.concatenate([m.hid(torch.from_numpy(X[0][i:i+8192]).to(dev).long(),torch.from_numpy(X[1][i:i+8192]).to(dev).long()).cpu().numpy() for i in range(0,len(X[0]),8192)])
def ridge(X,y,l):
    A=(X.T@X).astype(np.float64);A[np.diag_indices_from(A)]+=l*np.trace(A)/len(A);return np.linalg.solve(A,X.T@y)
out={};m=nets[512];H=512;Wt=m.out.weight.detach().cpu().numpy();bt=m.out.bias.detach().cpu().numpy()
for r in range(10):
    I=np.where(hd[:,0]==r)[0];c=I[:len(I)//5][-8000:];te=T[r*1000:r*1000+1000];La=L[r*1000:r*1000+1000]
    g=(La[:,2]==0)&(La[:,0]!=32000)&(abs(La[:,1])<20000);te=te[g];y=sg(La[g,1]/400.)
    Xc,Xt=fens([F[i] for i in c]),fens([F[i] for i in te]);loss=lambda p:np.mean((sg(p)-y)**2)*1e4
    for h in nets:out.setdefault(f'trained {h} wide',[]).append(loss(predict(nets[h],Xt)))
    hc,ht=hidden(m,Xc),hidden(m,Xt)
    def white(h,X,idx):  # (white view, black view) order and signed weights
        s=hd[idx,2][:,None]==0;w=Wt[X[2].astype(int)];return np.where(s,h,np.roll(h,-H,1)),np.where(s,w,np.roll(w,-H,1))
    xc,wc=white(hc,Xc,c);xt,wt=white(ht,Xt,te);mu=xc.mean(0);v=(xc*wc).var(0);Ec=(xc*wc).sum(1);sc=1-2*hd[c,2].astype(np.float32);st=1-2*hd[te,2].astype(np.float32)
    for k in (64,128,192,256):
        kp=np.zeros(2*H,bool)
        for p in (0,H):kp[p+np.argsort(-v[p:p+H])[:k]]=True
        f=lambda x,w:(x[:,kp]*w[:,kp]).sum(1)+(mu[~kp]*w[:,~kp]).sum(1);A=lambda x,s:np.concatenate([(x[:,kp]-mu[kp])*s[:,None],s[:,None],np.ones((len(s),1),np.float32)],1)
        ok=abs(Ec)<3;w=ridge(A(xc,sc)[ok],(Ec-f(xc,wc))[ok],1e-3);out.setdefault(f'512 compiled to {k}',[]).append(loss(f(xt,wt)+A(xt,st)@w+bt[Xt[2].astype(int)]))
for k in out:print(f'{k:22s} loss vs truth {np.mean(out[k]):6.1f}')
