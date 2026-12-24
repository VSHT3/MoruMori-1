"""A labeller that never plays: attention over the pieces of a position.

    rows.py OUT 0.24 14 FILES.list            rows for it: thin, dealt at random, with what the game did later
    attention.py --data OUT --out NET.pt --judge HELD.npz --rows 77e6
    answers.py NET.pt OUTDIR FILES...         its answers for whole record files (fastnet.py: the same net with less work)

It reads the board only; the search score joins in the last layers. One pass over rows of many games teaches it at once
the own score from the position alone, the chances 2 to 64 records later, the result given position and score, and
(--hind) the result given the look-ahead score as well. Records: EXPERIMENTS.md, "A labeller of attention over the pieces".
--judge: an .npz of held-out rows (R records, y result and own score for the side to move, g game, pc men, la look-ahead).
"""
import os,sys,time,math,glob,threading,queue,argparse,multiprocessing as mp,numpy as np,torch,torch.nn as nn,torch.nn.functional as F
K=105.; CAPS=[6,9,12,15,18,21,24,27,30,32]; H=[2,4,8,16,32,64]
def between():
    B=np.zeros((64,64),np.int64)
    for a in range(64):
        for b in range(64):
            dx,dy=(b&7)-(a&7),(b>>3)-(a>>3)
            if a!=b and (dx==0 or dy==0 or abs(dx)==abs(dy)):
                sx,sy=int(np.sign(dx)),int(np.sign(dy)); c=a+sx+8*sy; m=0
                while c!=b: m|=1<<c; c+=sx+8*sy
                B[a,b]=m-(1<<64) if m>>63 else m
    return torch.from_numpy(B).view(-1)
class Tokens(nn.Module):
    """records -> what the net reads: the board turned to the side to move and mirrored so that its king stands on files a to d"""
    def __init__(s): super().__init__(); s.register_buffer('sh',torch.arange(8).view(1,1,8),False); s.register_buffer('sq',torch.arange(64).view(1,64),False); s.register_buffer('bt',between(),False)
    def forward(s,r,T):
        """code * 64 + square, there or not, men, geometry of every pair, both codes of every pair, score, black to move, generation"""
        b=r[:,:8].int(); bits=((b[:,:,None]>>s.sh.int())&1).reshape(-1,64); m=bits.shape[0]; at=bits.cumsum(1,dtype=torch.int32)-1; n=at[:,-1]+1
        q=torch.zeros((m,T+1),dtype=torch.int32,device=r.device).scatter_(1,torch.where(bits.bool(),at,T).clamp(max=T).long(),s.sq.int().expand(m,64))[:,:T]; ok=torch.arange(T,device=r.device,dtype=torch.int32)[None]<n[:,None]; q=torch.where(ok,q,63)
        p=r[:,8:24].int(); c=torch.stack((p&15,p>>4),2).reshape(m,32)[:,:T]; bl=(r[:,27]&1).int(); c=torch.where(ok,(c+6*bl[:,None])%12,12)
        k=torch.where(bl==0,r[:,28],r[:,29]).int(); q=q^(56*bl[:,None])^(7*((k&7)>=4).int()[:,None]); occ=torch.where(ok,torch.ones((),dtype=torch.int64,device=r.device)<<q.long(),0).sum(1)
        x=s.bt[q[:,:,None]*64+q[:,None,:]]&occ[:,None,None]; cl=(x!=0).int()+((x&(x-1))!=0).int()   # men between the two: none (or no line), one, more
        f,rk=q&7,q>>3; rel=(f[:,None,:]-f[:,:,None]+7)*15+(rk[:,None,:]-rk[:,:,None]+7); i=c[:,:,None]*675+rel*3+cl; pp=c[:,:,None]*13+c[:,None,:]
        sc=r[:,24].int()|(r[:,25].int()<<8); sc=torch.where(sc>=32768,sc-65536,sc).float(); sc=torch.where(bl==1,-sc,sc); return (c*64+q).long(),ok,n.long(),i,pp,sc,bl,r[:,30].long()
class RMS(nn.Module):
    def __init__(s,d): super().__init__(); s.g=nn.Parameter(torch.ones(d))
    def forward(s,x): return F.rms_norm(x,(x.shape[-1],),eps=1e-6)*s.g
class Block(nn.Module):
    def __init__(s,d,h,r):
        super().__init__(); s.h=h; s.n1=RMS(d); s.n2=RMS(d); s.qkv=nn.Linear(d,3*d,bias=False); s.o=nn.Linear(d,d,bias=False); w=int(d*r); s.qn=nn.Parameter(torch.full((h,1,1),1.)); s.kn=nn.Parameter(torch.full((h,1,1),1.)); s.u=nn.Linear(d,2*w,bias=False); s.v=nn.Linear(w,d,bias=False); nn.init.zeros_(s.o.weight); nn.init.zeros_(s.v.weight)
    def forward(s,x,bias):
        b,t,d=x.shape; q,k,v=s.qkv(s.n1(x)).view(b,t,3,s.h,d//s.h).permute(2,0,3,1,4).unbind(0)
        e=d//s.h; q=F.rms_norm(q,(e,),eps=1e-6)*s.qn.to(q.dtype); k=F.rms_norm(k,(e,),eps=1e-6)*s.kn.to(k.dtype); x=x+s.o(F.scaled_dot_product_attention(q,k,v,attn_mask=bias).transpose(1,2).reshape(b,t,d)); a,g=s.u(s.n2(x)).chunk(2,-1); return x+s.v(a*F.silu(g))
class Prof(nn.Module):
    def __init__(s,d=256,L=8,h=8,r=2.,z=512,hind=False,pos=False):
        super().__init__(); s.cfg=dict(d=d,L=L,h=h,r=r,z=z,hind=hind,pos=pos); s.L,s.h=L,h; s.tok=Tokens(); s.e=nn.Embedding(13*64,d); s.glob=nn.Embedding(33,d); nn.init.normal_(s.e.weight,std=.5); nn.init.normal_(s.glob.weight,std=.5)
        s.fr=nn.Embedding(13*675,h*L); s.tw=nn.Embedding(13*675,h*L); s.pp=nn.Embedding(169,h*L); [nn.init.zeros_(m.weight) for m in (s.fr,s.tw,s.pp)]
        s.b=nn.ModuleList(Block(d,h,r) for _ in range(L)); s.n=RMS(d); s.p=nn.Linear(4*d,z); s.v0=nn.Linear(z,1); s.gen=nn.Embedding(6,16); s.f1=nn.Linear(z+16+7,z); s.f2=nn.Linear(z,z); s.f3=nn.Linear(z,8); s.a=nn.Embedding(8,8); nn.init.ones_(s.a.weight); nn.init.zeros_(s.f3.weight); nn.init.zeros_(s.f3.bias)
        s.r0=nn.Linear(z,1) if pos else None   # the result from the position alone: takes column 1 of the logits (td's old place)
        if hind: s.h1=nn.Linear(z+16+17,z); s.h2=nn.Linear(z,z); s.h3=nn.Linear(z,1); s.ha=nn.Embedding(8,2); nn.init.zeros_(s.h3.weight); nn.init.zeros_(s.h3.bias); s.ha.weight.data.copy_(torch.tensor([0.,1.]).expand(8,2))
    def compile_parts(s):
        for i in range(s.L): s.b[i].forward=torch.compile(s.b[i].forward,dynamic=True)
        s.front=torch.compile(s.front,dynamic=True)
    def front(s,i,pp,m,b,t,D):
        k=s.L*s.h; g=F.embedding(i,torch.cat((s.fr.weight,s.tw.weight),1).to(D)); q=g[...,:k]+g[...,k:].transpose(1,2)+F.embedding(pp,s.pp.weight.to(D)); q=F.pad(   # what x does to y, and y to x: the same number read the other way round
           q.permute(3,0,1,2),(1,0,1,0)); return q.masked_fill(~m[None,:,None,:],-1e4).view(s.L,s.h,b,t,t).transpose(1,2)
    def forward(s,rec,T,other=None,la=None):
        """logits, side to move's view: own score from the position alone; result, td, chance 2..64 records on. other: more scores (sets x rows, White's view) for the last layers to read in place of the row's own; then the logits are (1 + sets) x rows x 8. la: the look-ahead score (White's view) for the second set of last layers, which reads own score AND look-ahead: a third result, their logit"""
        with torch.no_grad(): i0,ok,n,i,pp,sc,bl,gen=s.tok(rec,T)
        b=len(n); m=F.pad(ok,(1,0),value=True); D=torch.bfloat16 if torch.is_autocast_enabled('cuda') or torch.is_autocast_enabled('cpu') else torch.float32; bias=s.front(i,pp,m,b,T+1,D)
        x=torch.cat((s.glob(n)[:,None],s.e(i0)),1)
        for l,k in enumerate(s.b): x=k(x,bias[l].to(x.dtype))
        x=s.n(x); y=x[:,1:]*ok[...,None]; c=i0>>6; z=F.silu(s.p(torch.cat((x[:,0],y.sum(1)/n.clamp(min=1)[:,None],(y*(c==5)[...,None]).sum(1),(y*(c==11)[...,None]).sum(1)),1))); v=s.v0(z)[:,0].float()
        if la is not None: return v,s.place(s.speak(z,v,sc,n,gen),z),s.hindsight(z,v,sc,torch.where(bl==1,-la,la),n,gen)
        if other is None: return v,s.place(s.speak(z,v,sc,n,gen),z)
        return v,torch.stack([s.speak(z,v,q,n,gen) for q in (sc,*torch.where(bl==1,-other,other))])
    def place(s,o,z): return o if s.r0 is None else torch.cat((o[:,:1],s.r0(z).float(),o[:,2:]),1)
    def feats(s,v,sc):
        t=sc/K; w=t.clamp(-15,15); g=(w-v.detach()).clamp(-8,8); fe=torch.stack((w/4,torch.tanh(w/4),torch.tanh(w/1.5),torch.tanh(w*2),g/2,torch.tanh(g*2),torch.tanh(w.abs()-1)),1); return w,fe
    def hindsight(s,z,v,sc,la,n,gen):
        w,a=s.feats(v,sc); u,b=s.feats(v,la); d=(u-w).clamp(-8,8); x=torch.cat((z,a.to(z.dtype),b.to(z.dtype),torch.stack((d/2,torch.tanh(d),torch.tanh(d*4)),1).to(z.dtype),s.gen(gen)),1)
        k=s.ha(((n-2)//4).clamp(0,7)).float(); return s.h3(F.silu(s.h2(F.silu(s.h1(x)))))[:,0].float()+k[:,0]*w+k[:,1]*u
    def speak(s,z,v,sc,n,gen):
        """the answers of the last layers, which read the trunk's summary z and a score"""
        w,fe=s.feats(v,sc)
        o=s.f3(F.silu(s.f2(F.silu(s.f1(torch.cat((z,fe.to(z.dtype),s.gen(gen)),1)))))).float()+s.a(((n-2)//4).clamp(0,7)).float()*w[:,None]
        return o
def targets(x,sc,bl):
    """x: rows of 42 bytes (record, 6 chances, left, over, look-ahead). side to move's view; own, result, result again (for the head that reads the position alone), 6 chances"""
    f=x[:,32:38].float()/255; r=x[:,26].float()/2; t=torch.cat((r[:,None],r[:,None],f),1); return torch.sigmoid(sc/K),torch.where(bl[:,None]==1,1-t,t)
def i16(x,k): q=x[:,k].int()|(x[:,k+1].int()<<8); return torch.where(q>=32768,q-65536,q).float()
def bare(x):
    """rows with kings and pawns only"""
    c=np.stack((x[:,8:24]&15,x[:,8:24]>>4),2).reshape(-1,32); there=np.arange(32)<np.bitwise_count(x[:,:8].copy().view('<u8')[:,0])[:,None]; return ~((c%6!=0)&(c%6!=5)&there).any(1)
class Rows:
    """micro-batches of rows with like piece counts, in random order, one bucket file after another"""
    def __init__(s,dirs,toks,seed,buckets=64,skip=0,repeat=1,few=1.):
        s.d,s.toks,s.seed,s.nb,s.skip,s.rep,s.few=dirs,toks,seed,buckets,skip,repeat,few; c=mp.get_context('spawn'); s.q=c.Queue(300); p=c.Process(target=s.run,daemon=True); s.p=p; p.start()
    def load(s,b):
        out=[]
        for f in sorted(glob.glob(f'{s.d}/b{b:02d}-w*.bin')):
            out.append(np.fromfile(f,np.uint8).reshape(-1,42))
        return np.concatenate(out)
    def run(s):
        try:
            rng=np.random.default_rng(s.seed); rest={}; cap=np.zeros(33,int); lo=0; count=0
            for c in CAPS: cap[lo:c+1]=c; lo=c+1
            for b in (b for _ in range(s.rep) for b in rng.permutation(s.nb)):
                # n>2: a few records of the files are empty, all bytes 0
                x=s.load(b); n=np.bitwise_count(x[:,:8].copy().view('<u8')[:,0]); u=rng.random(len(x)); q=np.where(n<=9,s.few,np.where(n<=12,(1+s.few)/2,1.)); i=np.flatnonzero(n<=12); q[i[bare(x[i])]]=1.; x=x[(u<q)&(n>2)]; x=x[rng.permutation(len(x))]; pc=cap[np.bitwise_count(x[:,:8].copy().view('<u8')[:,0])]; mb=[]
                for c in CAPS:
                    y=x[pc==c]; y=np.concatenate((rest[c],y)) if c in rest else y; M=s.toks//(c+1); n=len(y)//M
                    mb+=[(c,y[i*M:(i+1)*M]) for i in range(n)]; rest[c]=y[n*M:].copy()
                for i in rng.permutation(len(mb)):
                    count+=1
                    if count<=s.skip: continue
                    s.q.put((mb[i][0],np.ascontiguousarray(mb[i][1])))
            s.q.put(None)
        except BaseException as e: s.q.put(RuntimeError(repr(e)))
    def get(s):
        g=s.q.get()
        if isinstance(g,BaseException): raise g
        return g
def predict(net,R,dev,amp=torch.bfloat16,bs=4096,la=None):
    """net on records (32 bytes, byte 30 = generation): logits (n,9)"""
    pc=np.bitwise_count(np.ascontiguousarray(R[:,:8]).view('<u8')[:,0]); o=np.empty((len(R),9 if la is None else 10),np.float32); lo=0
    with torch.no_grad(),torch.autocast(dev.split(':')[0],amp):
        for c in CAPS:
            ix=np.flatnonzero((pc>lo)&(pc<=c)); lo=c
            for i in range(0,len(ix),bs): j=ix[i:i+bs]; a=net(torch.from_numpy(R[j]).to(dev),c,None,None if la is None else torch.from_numpy(la[j].astype(np.float32)).to(dev)); o[j]=torch.cat([q if q.dim()==2 else q[:,None] for q in a],1).float().cpu().numpy()
    return o
S=lambda x:1/(1+np.exp(-np.clip(x,-30,30)))
class Judge:
    """held-out games: how much comes off the own score's error against results (score curve by piece group and a straight fit of the answers, both fitted on the other half of the games)"""
    def __init__(s,path):
        z=np.load(path); s.R=z['R'].copy(); s.y=z['y']; s.own=z['own'].astype(float); s.g=np.unique(z['g'],return_inverse=True)[1]; s.pc=z['pc']; s.NG=s.g.max()+1; s.F=np.random.default_rng(4).integers(0,2,s.NG)[s.g]
        s.la=z['la'] if 'la' in z else None   # White's view
        if 'gen' in z: s.R[:,30]=z['gen']
        bk=np.minimum((s.pc-2)//4,7); c=np.clip(s.own,-2500,2500)/100; s.B=np.concatenate([np.stack([(bk==b)*1.,(bk==b)*np.clip(c,-1,1),(bk==b)*(np.clip(c,-3,3)-np.clip(c,-1,1)),(bk==b)*(c-np.clip(c,-3,3))],1) for b in range(8)],1); s.s=s.fit([])
    def fit(s,N):
        A=np.c_[tuple([s.B]+[S(v) for v in N]+[S(v)*(s.pc>=20) for v in N])] if N else s.B; p=np.zeros(len(s.y))
        for f in (0,1): a=s.F!=f; X=A[a]; p[~a]=A[~a]@np.linalg.solve(X.T@X+1e-3*np.eye(X.shape[1]),X.T@s.y[a])
        return p
    def curve(s,score):
        c=np.clip(score/K,-20,20); f=np.stack([np.tanh(c/k) for k in (.5,1,2,4,8)]+[np.abs(np.tanh(c)),np.ones(len(c))],1); x=s.pc/16-1; X=np.einsum('ni,nj->nij',f,np.stack([np.ones(len(c)),x,x*x,x**3],1)).reshape(len(c),-1); p=np.zeros(len(c))
        for q in (0,1): a=s.F!=q; A=X[a]; p[~a]=X[~a]@np.linalg.solve(A.T@A+1e-1*np.eye(A.shape[1]),A.T@s.y[a])
        return p
    def off(s,p,M=None):
        d=(s.y-s.s)**2-(s.y-p)**2; M=np.ones(len(d),bool) if M is None else M; q=np.bincount(s.g[M],d[M],s.NG); c=np.bincount(s.g[M],minlength=s.NG); m=q.sum()/c.sum(); return 1e5*m,1.96e5*np.sqrt(((q-m*c)**2).sum())/c.sum()
    def read(s,o):
        r={'res':[o[:,1]],'all':[o[:,i] for i in range(9)]}; t=[]
        for n,N in r.items(): p=s.fit(N); t.append('%s %.1f±%.1f'%(n,*s.off(p)))
        t.append('as it stands %.1f±%.1f'%s.off(S(o[:,1]))); p=s.fit([o[:,1]]); t.append('position alone %.1f±%.1f'%s.off(s.fit([o[:,2]]))) if o.shape[1]>9 else None; t.append('| by men 24+ %.0f 13-23 %.0f 12- %.0f'%tuple(s.off(p,M)[0] for M in (s.pc>=24,(s.pc>12)&(s.pc<24),s.pc<=12)))
        w=1/(1+np.exp(-s.own/K)); e=1e5*((S(o[:,0])-w)**2).mean(); 
        if o.shape[1]>9:
            w=np.where(s.R[:,27]&1,-1.,1.)*s.la; s0=s.s; s.s=s.curve(w); t.append('| hind over its look-ahead curve %.1f±%.1f, own head over the same %.1f±%.1f'%(*s.off(S(o[:,9])),*s.off(s.fit([o[:,1],w/K])))); s.s=s0
        return ' '.join(t)+' | to own score %.0f'%e
def main():
    ap=argparse.ArgumentParser(); A=ap.add_argument
    A('--data'); A('--out'); A('--judge',nargs='+',default=[]); A('--d',type=int,default=256); A('--L',type=int,default=8); A('--h',type=int,default=8); A('--r',type=float,default=2.); A('--z',type=int,default=512)
    A('--toks',type=int,default=65536); A('--acc',type=int,default=4); A('--lr',type=float,default=1e-3); A('--opt',default='muon'); A('--rows',type=float,default=0); A('--minutes',type=float,default=0); A('--buckets',type=int,default=64); A('--repeat',type=int,default=1); A('--seed',type=int,default=1)
    A('--w',default='1,.5,.2,.5',help='result, result from the position alone, each later chance, own score'); A('--hind',type=float,default=1.); A('--few',type=float,default=1.,help='share of the rows with 9 men or fewer that is kept (10 to 12: half-way)'); A('--distill',action='store_true',help='bytes 32-35: another net\'s answers with the own and with the look-ahead score (uint16, 1 + 65534 x chance, White\'s view)'); A('--no-compile',action='store_true'); A('--dev',default='cuda'); A('--ema',type=float,default=.9995); A('--save',type=float,default=10); A('--reads',type=int,default=12); A('--until',type=float,default=0,help='unix time at which the schedule must be over'); a=ap.parse_args()
    dev=a.dev; torch.manual_seed(a.seed); torch.backends.cuda.matmul.allow_tf32=True; torch._dynamo.config.cache_size_limit=64; t00=time.time()
    log=lambda *x: print('[%6.1f]'%((time.time()-t00)/60),*x,flush=True)
    wt_=[float(x) for x in a.w.split(',')]; net=Prof(a.d,a.L,a.h,a.r,a.z,a.hind>0,wt_[1]>0).to(dev); wt=[float(x) for x in a.w.split(',')]; WT=torch.tensor(wt[:2]+[wt[2]]*6,device=dev)
    mu,rest=[],[]
    for n,p in net.named_parameters(): (mu if p.ndim==2 and n.startswith('b.') and a.opt=='muon' else rest).append(p)
    dec=[p for p in rest if p.ndim==2 and p.shape[0]>32 and p.shape[1]>32]; nod=[p for p in rest if not any(p is q for q in dec)]
    opts=[torch.optim.AdamW([{'params':dec,'weight_decay':.02},{'params':nod,'weight_decay':0.}],lr=a.lr,betas=(.9,.98),fused=dev=='cuda')]+([torch.optim.Muon(mu,lr=a.lr,weight_decay=.02,momentum=.95,nesterov=True,adjust_lr_fn='match_rms_adamw')] if mu else [])
    ema={n:p.detach().clone() for n,p in net.named_parameters()}; step=0; seen=0; mbs=0; frac0=0.; ck=a.out+'.ckpt'
    if os.path.exists(ck):
        c=torch.load(ck,map_location=dev,weights_only=False); net.load_state_dict(c['net']); [o.load_state_dict(q) for o,q in zip(opts,c['opt'])]; ema=c['ema']; step,seen,mbs,frac0=c['step'],c['seen'],c['mbs'],c['frac']; log('resumed at step',step,'rows',seen)
    for o in opts:
        for G in o.param_groups: G['lr0']=a.lr
    log('weights %.2fM (muon %.2fM)'%(sum(p.numel() for p in net.parameters())/1e6,sum(p.numel() for p in mu)/1e6)); fwd=net
    if not a.no_compile: net.compile_parts()
    data=Rows(a.data,a.toks,a.seed,a.buckets,mbs,a.repeat,a.few); J=[(os.path.basename(j)[:-4],Judge(j)) for j in a.judge]
    total=a.rows or sum(os.path.getsize(f)//42 for b in range(a.buckets) for f in glob.glob(f'{a.data}/b{b:02d}-w*.bin'))*a.repeat*.999
    stream=torch.cuda.Stream() if dev=='cuda' else None; ahead=queue.Queue(8)
    def feed():
        try:
            while True:
                g=data.get()
                if g is None: ahead.put(None); return
                g=(g[0],torch.from_numpy(g[1])); ahead.put((g[0],g[1].pin_memory() if dev=='cuda' else g[1]))
        except BaseException as e: ahead.put(e)
    threading.Thread(target=feed,daemon=True).start()
    def get():
        g=ahead.get()
        if isinstance(g,BaseException): raise g
        return g if g is None else (g[0],g[1].to(dev,non_blocking=True))
    N0=a.toks*a.acc/20.; L=torch.zeros(10,device=dev); LN=0; t0=time.time(); seen0=seen; nxt=0; saved=time.time(); bad=0; gm=0.
    def swap():
        for n,p in net.named_parameters(): q=p.data.clone(); p.data.copy_(ema[n]); ema[n].copy_(q)
    def read(tag):
        swap(); net.eval()
        for n,j in J: log(tag,n,j.read(predict(net,j.R,dev,torch.bfloat16,la=j.la if a.hind else None)))
        net.train(); swap()
    def save(path,full):
        c={'cfg':net.cfg,'ema':ema}; 
        if full: c.update(net=net.state_dict(),opt=[o.state_dict() for o in opts],step=step,seen=seen,mbs=mbs,frac=frac)
        torch.save(c,path+'.tmp'); os.replace(path+'.tmp',path)
    frac=frac0; T1=time.time(); done=False
    while not done:
        # the share of the schedule done: by rows, or by the clock if there is one
        fr=seen/total
        if a.minutes: fr=max(fr,(time.time()-t00)/60/a.minutes)
        if a.until: fr=max(fr,frac0+(1-frac0)*(time.time()-T1)/max(a.until-T1,1))
        frac=max(frac,min(fr,1.)); lr=min(1,(step+1)/1000)*(.5+.5*math.cos(math.pi*frac))*.995+.005
        for o in opts:
            for G in o.param_groups: G['lr']=G['lr0']*lr
        for _ in range(a.acc):
            g=get()
            if g is None: done=True; break
            c,x=g; mbs+=1; seen+=len(x)
            with torch.no_grad(): sc=i16(x,24); la=i16(x,40); bl=x[:,27]&1; own,t=targets(x,torch.where(bl==1,-sc,sc),bl)
            with torch.autocast(dev,torch.bfloat16): v,o,h=fwd(x[:,:32],c,None,la) if a.hind else (*fwd(x[:,:32],c),None)
            if a.distill:
                u=(x[:,[32,34]].int()+256*x[:,[33,35]].int()-1).float()/65534; u=torch.where(bl[:,None]==1,1-u,u); t=torch.cat((u[:,:1],t[:,1:]),1); th=u[:,1]
            else: th=t[:,0]
            bce=F.binary_cross_entropy_with_logits; l=bce(o,t,reduction='none').sum(0); l=(l*WT).sum()+wt[3]*bce(v,own,reduction='sum')
            if h is not None: l=l+a.hind*bce(h,th,reduction='sum')
            l.div(N0).backward()
            with torch.no_grad(): e=((torch.sigmoid(o)-t)**2).sum(0); e0=((torch.sigmoid(v)-own)**2).sum()[None]; e1=((torch.sigmoid(h)-th)**2).sum()[None] if h is not None else e0*0; e=torch.cat((e0,e,e1)); fin=torch.isfinite(e).all(); L+=torch.where(fin,e,0*e.nan_to_num(0,0,0)); LN+=len(x)
        if done: break
        gn=float(torch.nn.utils.clip_grad_norm_(net.parameters(),1.)); gm=max(gm*.99,gn) if gn==gn else gm
        if not math.isfinite(gn):
            bad+=1; log('step',step,'gradient',gn,'left out;',[n for n,p in net.named_parameters() if p.grad is not None and not torch.isfinite(p.grad).all()][:6]) if bad<20 else None
            if bad>200: raise SystemExit('too many bad steps')
        for o in opts:
            if math.isfinite(gn): o.step()
            o.zero_grad(set_to_none=True)
        step+=1
        with torch.no_grad(): m=min(a.ema,1-1/(step+1)); torch._foreach_lerp_(list(ema.values()),[p.data for p in net.parameters()],1-m)
        if step in (10,50,200) or step%1000==0: q=(1e5*L/max(LN,1)).tolist(); log('step %d rows %.1fM %.2f lr %.4f %.1fk/s | own %.0f res %.0f pos %.0f hind %.0f +2 %.0f +16 %.0f +64 %.0f | grad %.2f bad %d'%(step,seen/1e6,frac,lr,(seen-seen0)/(time.time()-t0)/1e3,q[0],q[1],q[2],q[9],q[3],q[6],q[8],gm,bad)); L.zero_(); LN=0
        if step==200: t0=time.time(); seen0=seen
        if frac*a.reads>=nxt+1: nxt=int(frac*a.reads); read('%.2f'%frac)
        if time.time()-saved>a.save*60: save(ck,True); saved=time.time()
        if frac>=1: done=True
    save(a.out,False); read('END'); log('rows %.1fM, wrote %s'%(seen/1e6,a.out)); os.path.exists(ck) and os.remove(ck); data.p.terminate(); os._exit(0)
def load(path,dev='cuda'):
    c=torch.load(path,map_location='cpu',weights_only=False); n=Prof(**c['cfg']); n.load_state_dict(c['ema'],strict=False); return n.to(dev).eval().requires_grad_(False)
if __name__=='__main__': main()
