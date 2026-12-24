"""answers.py NET.pt OUTDIR FILE...: answers for every quiet record of a file (own score read, result head), White's chance as uint16 1 + 65534 x p, 0 = none (capture pending, |score| > 4000, empty record); .own16 beside the name.
Whole pieces of the file lie on the card, are sorted there by men, and go through one recorded graph per size. GEN=n: every row's generation (else byte 30 as it is); START, FIRST: rows; OWN30=1: the own score lies in bytes 30-31 (a deal with both scores); TK: numbers a batch holds"""
import os,sys,time,queue,threading,numpy as np,torch; import attention as P,fastnet as X
torch.backends.cuda.matmul.allow_tf32=True; torch._dynamo.config.cache_size_limit=64; d='cuda'; TK=int(os.environ.get('TK','65536')); GEN=os.environ.get('GEN'); START=int(os.environ.get('START','0')); FIRST=int(os.environ.get('FIRST','0')); OWN30=bool(os.environ.get('OWN30')); SHARE=int(os.environ.get('PIECE','8000000')); CAPS=P.CAPS
net=P.load(sys.argv[1],d); fast=X.Fast(net).to(d); f=torch.compile(fast,dynamic=False) if not os.environ.get('EAGER') else fast; O=sys.argv[2]; os.makedirs(O,exist_ok=True); G={}; pool=None
def answer(x,T):
    with torch.autocast('cuda',torch.bfloat16,cache_enabled=False): p=f(x,T)
    return torch.where(torch.isfinite(p),(p*65534).round()+1,0).nan_to_num(0).to(torch.int32)
t0=time.time()
with torch.no_grad():
    for T in CAPS:
        M=TK//(T+1)//64*64; x=torch.zeros((M,32),dtype=torch.uint8,device=d); x[:,0]=7; x[:,29]=2; x[:,28]=0; x[:,8]=0x05+0x0b*0; x[:,30]=1
        for _ in range(3): answer(x,T)
        torch.cuda.synchronize(); g=torch.cuda.CUDAGraph()
        with torch.cuda.graph(g,pool=pool): y=answer(x,T)
        pool=pool or g.pool(); G[T]=(M,x,g,y)
print('recorded %d graphs in %.0f s, %.1f GB'%(len(G),time.time()-t0,torch.cuda.max_memory_allocated()/2**30),flush=True); capt=torch.tensor(CAPS,device=d); t0=time.time(); N=0
@torch.no_grad()
def piece(r):
    r=torch.from_numpy(r).pin_memory().to(d,non_blocking=True)
    if OWN30: r[:,24:26]=r[:,30:32].clone()   # rows of a deal with both scores: the look-ahead score at 24, the own one at 30
    if GEN: r[:,30]=int(GEN)
    n=torch.zeros(len(r),dtype=torch.int32,device=d)
    for a in range(0,len(r),1<<20): b=r[a:a+(1<<20),:8]; n[a:a+(1<<20)]=((b[:,:,None]>>torch.arange(8,device=d,dtype=torch.uint8))&1).sum((1,2),dtype=torch.int32)
    s=r[:,24].int()|(r[:,25].int()<<8); s=torch.where(s>=32768,s-65536,s); ok=(n>2)&((r[:,27]&2)==0)&(s.abs()<=4000); out=torch.zeros(len(r)+1,dtype=torch.int32,device=d); k=torch.searchsorted(capt,n); k=torch.where(ok,k,len(CAPS)); order=k.argsort(stable=True); c=torch.bincount(k,minlength=len(CAPS)+1).tolist(); a=0
    for T,m in zip(CAPS,c):
        M,x,g,y=G[T]
        for i in range(a,a+m,M):
            j=order[i:min(i+M,a+m)]; x[:len(j)]=r[j]; g.replay(); out[j]=y[:len(j)]
        a+=m
    return out[:-1].to(torch.int32).cpu().numpy().astype(np.uint16)
for fn in sys.argv[3:]:
    o=f'{O}/{os.path.basename(fn)[:-4]}'+(f'.from{START}' if START else '')+'.own16'
    if os.path.exists(o): continue
    rows=os.path.getsize(fn)//32; end=min(rows,START+FIRST) if FIRST else rows; q=queue.Queue(2)
    def read():
        fd=os.open(fn,os.O_RDONLY)
        for a in range(START,end,SHARE): m=min(SHARE,end-a); q.put(np.frombuffer(os.pread(fd,m*32,a*32),np.uint8).reshape(-1,32).copy()); os.posix_fadvise(fd,a*32,m*32,os.POSIX_FADV_DONTNEED)
        os.close(fd); q.put(None)
    threading.Thread(target=read,daemon=True).start(); w=o+'.tmp%d'%os.getpid(); z=0
    with open(w,'wb') as h:
        while (r:=q.get()) is not None: y=piece(r); h.write(y.tobytes()); z+=(y==0).sum(); N+=len(r); print('   %.0fM %.0fk/s'%(N/1e6,N/(time.time()-t0)/1e3),flush=True) if os.environ.get('TELL') else None
    os.rename(w,o); print(os.path.basename(fn),end-START,'no answer',z,'%.0fk/s'%(N/(time.time()-t0)/1e3),flush=True)
print('DONE',flush=True)
