import struct,numpy as np
for n in ('ctrl','tact'):
    b=bytearray(open(f'lab_data/{n}.nnue','rb').read());qb=struct.unpack_from('<I',b,52)[0];o=64+2*(4*768*768+768)
    w=np.frombuffer(bytes(b[o:o+40*1536*2]),'<i2').reshape(40,1536).astype(float);bi=np.frombuffer(bytes(b[o+40*1536*2:]),'<i4').astype(float)
    f=min(1,0.985*(2**31-1)/(255*255*abs(w).sum(1).max()));q2=int(qb*f);f=q2/qb
    w2=np.rint(w*f).astype('<i2');struct.pack_into('<I',b,52,q2);b[o:]=w2.tobytes()+np.rint(bi*f).astype('<i4').tobytes()
    print(n,'qb',qb,'->',q2,'ok',255*255*abs(w2.astype(int)).sum(1).max()<2**31-1,'max',abs(w2).max());open(f'lab_data/{n}.nnue','wb').write(b)
