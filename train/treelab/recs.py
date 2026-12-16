import numpy as np
PC="PNBRQKpnbrqk"
def load(p): return np.fromfile(p,dtype=np.uint8).reshape(-1,32)
def fen(r):
    occ=int.from_bytes(r[0:8].tobytes(),'little');b=['.']*64;i=0
    for sq in range(64):
        if occ>>sq&1:
            b[sq]=PC[(int(r[8+i//2])>>(4*(i&1)))&15];i+=1
    out=[]
    for rk in range(7,-1,-1):
        s='';e=0
        for c in b[rk*8:rk*8+8]:
            if c=='.':e+=1
            else:
                if e:s+=str(e);e=0
                s+=c
        out.append(s+(str(e) if e else ''))
    return '/'.join(out)+(' w' if not r[27]&1 else ' b')+' - - 0 1'
def score(R): return R[:,24:26].copy().view('<i2')[:,0].astype(int)
def ply(R): return R[:,30:32].copy().view('<u2')[:,0].astype(int)
