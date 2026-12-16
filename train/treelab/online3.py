import numpy as np
R=1536+32
f=np.memmap('node.bin',dtype=np.uint8,mode='r').reshape(-1,R)
hd=np.ascontiguousarray(f[:,:32]).view('<i4').reshape(-1,8).copy()
marks=np.where(hd[:,0]==-1)[0]
segs=[(marks[i]+1,marks[i+1] if i+1<len(marks) else len(hd)) for i in range(len(marks))]
segs=[s for s in segs if s[1]-s[0]>=500]
print('records',sum(b-a for a,b in segs),'searches',len(segs))
ENT,_,PCS,RAW,ST,BEST,DEP,BND=range(8)
C=300
clip=lambda v:np.clip(v,-C,C)
Phi=[(f[x:y,32:].astype(np.float32)/255)**2 for x,y in segs]
def run(lr,kind='feat'):
  Hs=[];Ps=[]
  for (x,y),phi in zip(segs,Phi):
    H=hd[x:y];L=len(H)
    if kind=='bias': phi=np.ones((L,1),np.float32)
    nrm=(phi*phi).sum(1)+1e-6
    D=np.zeros(phi.shape[1],np.float32);pred=np.zeros(L,np.float32)
    order=np.argsort(H[:,ENT],kind='stable');p=0
    t=clip(H[:,BEST]-H[:,ST]).astype(np.float32)
    w=lr*np.minimum(H[:,DEP]+1,16)/16
    for i in range(L+1):
      while p<L and H[order[p],ENT]<=i:
        j=order[p];pred[j]=D@phi[j];p+=1
      if i<L: D+=(w[i]*(t[i]-D@phi[i])/nrm[i])*phi[i]
    Hs.append(H);Ps.append(pred)
  return np.concatenate(Hs),np.concatenate(Ps)

import hashlib
new=[]
for x,y in segs:
  seen=set();ent=hd[x:y,ENT];order=np.argsort(ent,kind='stable');fl=np.zeros(y-x,bool)
  # first time this exact network input appears, in entry order; nodes still open count as seen
  for j in order:
    h=hashlib.blake2b(f[x+j,32:].tobytes(),digest_size=8).digest()
    if h not in seen: fl[j]=True;seen.add(h)
  new.append(fl)
new=np.concatenate(new)
seg=np.concatenate([np.full(y-x,i) for i,(x,y) in enumerate(segs)])
print('first visits',new.mean().round(3))

import struct
hdr=open('main/nets/MoruMori-1.nnue','rb').read(64);w=struct.unpack('<15I',hdr[4:64]);qb=w[12];print('hidden',w[1],'qb',qb,'one weight step = %.2f cp per unit activation'%(400/qb))
H=np.concatenate([hd[x:y] for x,y in segs]);err=(H[:,BEST]-H[:,RAW]).astype(float);cor=(H[:,ST]-H[:,RAW]).astype(float)
sq=lambda v:clip(v)**2
print('control: correction history rescaled, new positions, error cut')
for k in (1,1.5,2,2.5,3,4): print('  x%.1f -%.1f%%'%(k,100*(1-sq(err-k*cor)[new].mean()/sq(err)[new].mean())),end='')
print()
def go(lr,k=1.0,step=0,basis=None,frozen=False):
  Ps=[];mx=[]
  for (x,y),phi in zip(segs,Phi):
    h=hd[x:y];L=len(h)
    if basis is not None: phi=phi@basis
    nrm=(phi*phi).sum(1)+1e-6;D=np.zeros(phi.shape[1],np.float32);U=D;pred=np.zeros(L,np.float32)
    order=np.argsort(h[:,ENT],kind='stable');p=0
    t=clip(h[:,BEST]-h[:,RAW]-k*(h[:,ST]-h[:,RAW])).astype(np.float32);wt=lr*np.minimum(h[:,DEP]+1,16)/16
    for i in range(L+1):
      if step: U=np.round(D/step)*step
      else: U=D
      while p<L and h[order[p],ENT]<=i: j=order[p];pred[j]=U@phi[j];p+=1
      if i<L: D=D+(wt[i]*(t[i]-D@phi[i])/nrm[i])*phi[i]
    Ps.append(pred);mx.append((np.sqrt((D*D).mean()),abs(D).max()))
  P=np.concatenate(Ps);r=err-k*cor-P
  print('  new -%.1f%%  all -%.1f%%'%(100*(1-sq(r)[new].mean()/sq(err)[new].mean()),100*(1-sq(r).mean()/sq(err).mean())),' delta rms %.3f max %.2f'%tuple(np.mean(mx,0)))
for k in (0,1,2): print('online lr .1 on corrhist x',k,end='');go(.1,k)
q=400/qb
for st in (q,q/8,q/64): print('rounded to %.3f'%st,end='');go(.1,1,st)
rng=np.random.default_rng(1)
A=np.concatenate([p[rng.choice(len(p),min(len(p),600),False)] for p in Phi]);u,sv,vt=np.linalg.svd(A-0*A.mean(0),full_matrices=False)
for n in (16,32,64,128): print('only',n,'directions',end='');go(.1,1,0,vt[:n].T.astype(np.float32))
