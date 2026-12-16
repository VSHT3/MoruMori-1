import numpy as np,struct
def net(p='main/nets/MoruMori-1.nnue'):
    b=open(p,'rb').read();w=struct.unpack('<15I',b[4:64]);H,IB,OB=w[1],w[2],w[3];qb=w[12]
    a=np.frombuffer(b,'<i2',offset=64,count=IB*768*H+H+OB*2*H)
    return dict(H=H,IB=IB,OB=OB,qb=qb,ft=a[:IB*768*H].reshape(IB*768,H),bias=a[IB*768*H:IB*768*H+H],ow=a[-OB*2*H:].reshape(OB,2*H),ob=np.frombuffer(b,'<i4',offset=64+2*len(a),count=OB))
def tree(p):
    f=np.memmap(p,dtype=np.uint8,mode='r').reshape(-1,1568)
    return np.ascontiguousarray(f[:,:32]).view('<i4').reshape(-1,8).copy(),f[:,32:]
