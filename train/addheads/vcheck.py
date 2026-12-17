import subprocess,sys; from solve import *
for n in ('Q','N0.3'):
    D=np.load(f'D_{n}.npy'); qb=N['qb']; W=np.clip(np.repeat(N['ow'].astype(int),5,0)+np.rint(D[:,:1536]*qb).astype(int),-127,127); B=np.repeat(N['ob'].astype(int),5)+np.rint(D[:,1536]*255*qb).astype(int)
    I=np.random.default_rng(0).choice(np.where(L_[:,0]!=32000)[0],1500,False)
    out=subprocess.run([f'../wt/target/{n}/release/MoruMori-1'],input=''.join(f'position fen {F_[i]}\neval\n' for i in I)+'quit\n',capture_output=True,text=True).stdout
    e=[l for l in out.split('\n') if l.startswith('network evaluation') or l.startswith('in check')]; assert len(e)==len(I)
    a=np.rint(HH[I,:1536]**.5*255).astype(int); k=KEY[I]; s=(a*a*W[k]).sum(1); p=(np.trunc(s/255)+B[k])*400; p=np.trunc(p/(255*qb)).astype(int)
    d=np.array([int(x.split()[2])-q for x,q in zip(e,p) if x.startswith('n')]); print(n,'engine - numpy integer arithmetic: max |diff|',abs(d).max(),'over',len(d),'heads',np.bincount(k%5))
