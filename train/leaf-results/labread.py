"""labread.py BASE NAMES: small nets on leaves played out (set one, and two when there) and on strong game rows"""
import sys; av=sys.argv[1:]; src=open('leafres.py').read(); exec(src[:src.index("if __name__=='__main__':")]); n=np.load('lab/h-n.npy'); lot=done&(typ==0); zz=np.load('ev-strong.npz'); R2,y2,g2=zz['R'],zz['y'],zz['g']; pc2=np.bitwise_count(R2[:,:8].copy().view('<u8')[:,0]).astype(int); bk2=np.minimum((pc2-2)//2,15); gl=np.unique(g[lot],return_inverse=True)[1]
def rd2(f): q=np.fromfile('lab/%s.last.f32'%f,'<f4',offset=4*int(n[0])).astype(float).clip(1e-6,1-1e-6); q=400*np.log(q/(1-q)); return q[:n[1]],q[n[1]:]
def E(k):
    k=k.split('+'); a=[rd2(x) for x in k]; return [np.mean(v,0) for v in zip(*[( err(cur(x,lot),lot,0),err(cur(x,lot),lot,1),(S(curve(z_,y2,bk2))-y2)**2) for x,z_ in a])]
b=E(av[0]); print('units better than',av[0],': leaves all | inside a tree | strong game rows')
for k in av[1:]: e=E(k); print('%-22s'%k,'%+6.1f +/- %-5.1f | %+6.1f +/- %-5.1f | %+6.1f +/- %.1f'%(*ci(b[0]-e[0],gl),*ci(b[1]-e[1],gl),*ci(b[2]-e[2],g2)),flush=True)
