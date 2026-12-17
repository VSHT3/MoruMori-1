import sys,struct; from common import *
def export(D,out):
    raw=open('main/nets/MoruMori-1.nnue','rb').read(); qb=N['qb']; body=raw[64:64+2*(N['IB']*768*768+768)]
    W=np.repeat(N['ow'].astype(np.int64),5,0)+np.rint(D[:,:1536]*qb).astype(np.int64); B=np.repeat(N['ob'].astype(np.int64),5)+np.rint(D[:,1536]*255*qb).astype(np.int64)
    clipped=(abs(W)>127).sum(); W=np.clip(W,-127,127); tot=255*255*abs(W).sum(1)+abs(B)
    h=bytearray(raw[:64]); struct.pack_into('<I',h,4+12,40); open(out,'wb').write(bytes(h)+body+W.astype('<i2').tobytes()+B.astype('<i4').tobytes())
    print(out,'clipped',clipped,'largest sum / limit %.3f'%(tot.max()/(2**31-1)),'head 0 same',all((W[p*5]==N['ow'][p]).all() for p in range(8)))
if __name__=='__main__':
    for a in sys.argv[1:]: export(np.load(f'D_{a}.npy'),f'{a}.nnue')
