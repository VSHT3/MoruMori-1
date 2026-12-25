"""labmk.py NAME=WKEY ...: lab targets: council of four times the size by kind (W.pkl), size by men kept; and the common held-out file"""
exec(open('cure.py').read()); import pickle,sys
W=pickle.load(open('W.pkl','rb')); n=os.path.getsize('lab/k-rows.bin')//32; F=np.fromfile('lab/k-four.f32','<f4').astype(np.float64).clip(1e-6,1-1e-6); x=400*np.log(F/(1-F)); J=dict(a.split('=') for a in sys.argv[1:]); O={k:np.empty(n) for k in J}
R=np.memmap('lab/k-rows.bin',np.uint8,'r').reshape(-1,32); b8=np.empty(n,np.int8)
for i in range(0,n,1<<21):
    r=np.array(R[i:i+(1<<21)]); r.tofile('lab/t.bin'); s=Set('lab/t'); b8[i:i+len(r)]=s.b8; X=s.X(x[i:i+len(r)])
    for k,w in J.items(): O[k][i:i+len(r)]=x[i:i+len(r)]*np.clip(1+X@W[w],.3,1.6)
for k in J:
    f=np.array([np.abs(x[b8==b]).mean()/np.abs(O[k][b8==b]).mean() for b in range(8)]); z=S(O[k]*f[b8]/400); z.astype('<f4').tofile('lab/k-%s.f32'%k); print(k,'size by men given back',np.round(f,3),'moved %.1f units'%(1e5*((z-F)**2).mean()))
if not os.path.exists('lab/h.bin'):
    h=[np.fromfile('lab/judge.bin',np.uint8),np.fromfile('pl.bin',np.uint8),np.load('ev-strong.npz')['R'].ravel()]; np.concatenate(h).tofile('lab/h.bin'); m=sum(map(len,h))//32; np.full(m,.5,'<f4').tofile('lab/hT.f32'); np.save('lab/h-n.npy',np.array([len(a)//32 for a in h])); print([len(a)//32 for a in h])
