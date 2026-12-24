"""rows.py OUT P WORKERS LIST...: every quiet game row (results trusted, start of every file left out) of the record files named in the lists, with chance P, dealt at random to 64 buckets.
OUT/bNN-wWW.bin: 42 bytes a row = the 32-byte record (byte 30: generation) + chance (k = 105, White's view, 1/255ths) of the score 2, 4, 8, 16, 32, 64 records later in the game (the result where the game is over)
+ records left (sqrt * 12, capped) + 1 if the game is over within 16 + the look-ahead score (int16, White's view, as in train.py's targets)"""
import os,sys,time,numpy as np,multiprocessing as mp
sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'..')); import train as T
OUT,P,W=sys.argv[1],float(sys.argv[2]),int(sys.argv[3]); B=64; H=[2,4,8,16,32,64]; CH=4_000_000; OV=700; SKIP=30_000
GEN=['v027','v028','v029','v030-','v030b','v030c']
def gen(f):
    b=os.path.basename(f); return max([i for i,g in enumerate(GEN) if g in b],default=0)
def work(w,F,turn,q):
    rng=np.random.default_rng([77,w]); o=[open(f'{OUT}/b{b:02d}-w{w:02d}.bin','wb') for b in range(B)]; n=0; gm=0
    while True:
        with turn.get_lock(): i=turn.value; turn.value+=1
        if i>=len(F): break
        f=F[i]; rows=os.path.getsize(f)//32; fd=os.open(f,os.O_RDONLY); a=SKIP; G=gen(f)
        while a<rows:
            m=min(CH,rows-a); d=np.frombuffer(os.pread(fd,(m+OV)*32,a*32),np.uint8).reshape(-1,32); os.posix_fadvise(fd,a*32,m*32,os.POSIX_FADV_DONTNEED)
            be=(d[:,27]&8)!=0; p=T.plies(d); s=d[:,24:26].copy().view('<i2')[:,0]; st=np.r_[True,(p[1:]<=p[:-1])|(be[1:]!=be[:-1])]; f0=np.flatnonzero(st); g=np.cumsum(st)-1; end=np.r_[f0[1:]-1,len(d)-1][g]
            k=((d[:,27]&14)==0)&(np.abs(s.astype(np.int32))<=4000)&~T.false_draws(d)&(g>0); k[m:]=False; 
            if a+m<rows: k&=end<len(d)-1
            gm+=len(np.unique(g[k])) if rows<3e6 else 0
            k=np.flatnonzero(k); k=k[rng.random(len(k))<P]; k=k[rng.permutation(len(k))]
            e=end[k]; c=np.rint(255/(1+np.exp(-np.clip(s/105.,-30,30)))).astype(np.uint8); y=np.rint(d[:,26]*127.5).astype(np.uint8)
            x=np.empty((len(k),42),np.uint8); x[:,:32]=d[k]; x[:,30]=G; x[:,31]=0
            for j,h in enumerate(H): x[:,32+j]=np.where(k+h<=e,c[np.minimum(k+h,e)],y[k])
            x[:,38]=np.minimum(np.sqrt(e-k)*12,255); x[:,39]=(k+16>e); x[:,40:42]=T.look_ahead(s,p,(d[:,27]&4)!=0,.9,400.,beside=be)[k].astype('<i2')[:,None].view(np.uint8)
            cut=np.linspace(0,len(k),B+1).astype(int); r=rng.permutation(B)
            for b in range(B): o[r[b]].write(x[cut[b]:cut[b+1]].tobytes())
            n+=len(k); a+=m
        os.close(fd)
        if i%50==0: print(w,i,len(F),n,round(time.time()-t0),flush=True)
    [z.close() for z in o]; q.put(n)
if __name__=='__main__':
    t0=time.time(); os.makedirs(OUT); F=[f for l in sys.argv[4:] for f in open(l).read().split() if os.path.getsize(f)//32>200000]; F.sort(key=os.path.getsize,reverse=True)
    print(len(F),'files',sum(os.path.getsize(f) for f in F)/32e9,'G rows',flush=True); turn=mp.Value('q',0); q=mp.Queue(); P_=[mp.Process(target=work,args=(w,F,turn,q)) for w in range(W)]; [p.start() for p in P_]; tot=sum(q.get() for _ in P_); [p.join() for p in P_]; open(OUT+'/COMPLETE','w').write(str(tot)); print('done',tot,round(time.time()-t0),flush=True)
