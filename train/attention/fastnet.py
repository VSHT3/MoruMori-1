"""fastnet.py: attention.py's net for labelling only, the same answers with less work: one lookup of the geometry instead of three, 32-bit numbers, squares without sorting; result head only (own score)"""
import torch,torch.nn as nn,torch.nn.functional as F,attention as P
class Fast(nn.Module):
    def __init__(s,n):
        super().__init__(); s.n=n; s.L,s.h=n.L,n.h; k=n.L*n.h; D=torch.bfloat16
        s.register_buffer('tab',torch.cat((n.fr.weight,n.tw.weight),1).to(D),False); s.register_buffer('pp',n.pp.weight.view(13,13,k).to(D),False); s.register_buffer('sq32',torch.arange(64,dtype=torch.int32),False); s.k=k
        for q in n.b: q.half_=None
    def tokens(s,r,T):
        t=s.n.tok; b=r[:,:8].int(); bits=((b[:,:,None]>>t.sh.int())&1).reshape(-1,64); m=bits.shape[0]; at=bits.cumsum(1,dtype=torch.int32)-1; n=at[:,-1]+1
        q=torch.zeros((m,T+1),dtype=torch.int32,device=r.device).scatter_(1,torch.where(bits.bool(),at,T).clamp(max=T).long(),s.sq32.expand(m,64))[:,:T]
        ok=torch.arange(T,device=r.device,dtype=torch.int32)[None]<n[:,None]; q=torch.where(ok,q,63)
        p=r[:,8:24].int(); c=torch.stack((p&15,p>>4),2).reshape(m,32)[:,:T]; bl=(r[:,27]&1).int(); c=torch.where(ok,(c+6*bl[:,None])%12,12)
        k=torch.where(bl==0,r[:,28],r[:,29]).int(); q=q^(56*bl[:,None])^(7*((k&7)>=4).int()[:,None]); one=torch.ones((),dtype=torch.int64,device=r.device); occ=torch.where(ok,one<<q.long(),0).sum(1)
        x=t.bt[q[:,:,None]*64+q[:,None,:]]&occ[:,None,None]; cl=(x!=0).int()+((x&(x-1))!=0).int()
        f,rk=q&7,q>>3; rel=(f[:,None,:]-f[:,:,None]+7)*15+(rk[:,None,:]-rk[:,:,None]+7); i=c[:,:,None]*675+rel*3+cl
        sc=(r[:,24].int()|(r[:,25].int()<<8)); sc=torch.where(sc>=32768,sc-65536,sc).float(); sc=torch.where(bl==1,-sc,sc); return c,q,ok,n.long(),i,sc,bl,r[:,30].long()
    def bias(s,i,c,ok,T):
        g=F.embedding(i,s.tab); b=g[...,:s.k]+g[...,s.k:].transpose(1,2)+s.pp[c[:,:,None].long(),c[:,None,:].long()]; b=b.masked_fill(~ok[:,None,:,None],-1e4)
        B=b.shape[0]; o=b.new_zeros((s.L,B,s.h,T+1,T+1)); return F.pad(b.permute(3,0,1,2),(1,0,1,0)).view(s.L,s.h,B,T+1,T+1).transpose(1,2)
    def forward(s,rec,T):
        n=s.n; c,q,ok,m,i,sc,bl,gen=s.tokens(rec,T); b=s.bias(i,c,ok,T); x=torch.cat((n.glob(m)[:,None],n.e(c*64+q)),1)
        for l,k in enumerate(n.b): x=k(x,b[l].to(x.dtype) if x.dtype!=b.dtype else b[l])
        x=n.n(x); y=x[:,1:]*ok[...,None]; z=F.silu(n.p(torch.cat((x[:,0],y.sum(1)/m.clamp(min=1)[:,None],(y*(c==5)[...,None]).sum(1),(y*(c==11)[...,None]).sum(1)),1))); v=n.v0(z)[:,0].float(); o=n.speak(z,v,sc,m,gen)[:,0]
        p=torch.sigmoid(o.double()); return torch.where(bl==1,1-p,p)
class Static(Fast):
    def forward(s,rec,T):
        n=s.n; c,q,ok,m,i,sc,bl,gen=s.tokens(rec,T); b=s.bias(i,c,ok,T); x=torch.cat((n.glob(m)[:,None],n.e(c*64+q)),1)
        for l,k in enumerate(n.b): x=k(x,b[l].to(x.dtype) if x.dtype!=b.dtype else b[l])
        x=n.n(x); y=x[:,1:]*ok[...,None]; z=F.silu(n.p(torch.cat((x[:,0],y.sum(1)/m.clamp(min=1)[:,None],(y*(c==5)[...,None]).sum(1),(y*(c==11)[...,None]).sum(1)),1))); v=n.v0(z)[:,0].float(); return torch.stack((v,n.speak(z,v,v*P.K,m,gen)[:,0]),1)
