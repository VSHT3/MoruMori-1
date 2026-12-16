# fit the heads on every quiet position made today, export a network file, check it
s=open('t6.py').read();exec(s[:s.index("report(fit(PQ,False)")])
import struct,subprocess
def src(x):
    r=np.fromfile(f'lab_data/{x}.bin',dtype=np.uint8);r=r[:len(r)//32*32].reshape(-1,32);f=np.fromfile(f'lab_data/{x}.flags',np.uint8)[:len(r)];k=(r[:,27]&2)==0;return r[k],f[k]
Rs,Fl=[np.concatenate(z) for z in zip(*[src(x) for x in 'ABC'])];print(len(Rs),'positions',flush=True)
o=[records(Rs[i:i+500000]) for i in range(0,len(Rs),500000)];D=[np.concatenate(x) for x in zip(*o)];D[2]=code(D[2],Fl);D=own_only(addkb(D,*kb_of(Rs)))
SO={n:own_only(SP[n]) for n in SP}
for tact in (False,True):
    m=fit(D,tact,passes=3);report(m,SO,'heads on 4M' if tact else 'no heads, 4M')
    W=m.out.weight.detach().cpu().numpy();B=m.out.bias.detach().cpu().numpy();T=m.t.weight.detach().cpu().numpy();TB=m.t.bias.detach().cpu().numpy()
    w=np.concatenate([[W[p]+(T[k]+T[5] if tact else 0) for k in range(5)] for p in range(8)]);b=np.concatenate([[B[p]+(TB[k]+TB[5] if tact else 0) for k in range(5)] for p in range(8)])
    # same size of numbers as 0.2.6 on quiet game positions, so the search margins still fit
    pr=predict(m,SO['game'])*400;rw=SO['game'][4].astype(float);g=abs(rw)<600;sl=(pr[g]@rw[g])/(pr[g]@pr[g]);print('scale to 0.2.6: x%.3f'%sl);w*=sl;b*=sl
    qb=int(min(1024,np.floor(127/abs(w).max())));wi=np.rint(w*qb).astype('<i2');bi=np.rint(b*255*qb).astype('<i4');print('qb',qb,'heaviest ok',255*255*abs(wi.astype(int)).sum(1).max()<2**31-1)
    raw=bytearray(open('main/nets/MoruMori-1.nnue','rb').read());body=raw[64:64+2*(N['IB']*768*768+768)];hdr=bytearray(raw[:64]);struct.pack_into('<I',hdr,4+4*3,40);struct.pack_into('<I',hdr,4+4*12,qb)
    open('lab_data/%s.nnue'%('tact' if tact else 'ctrl'),'wb').write(bytes(hdr)+bytes(body)+wi.tobytes()+bi.tobytes())
