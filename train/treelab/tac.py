from tr import *
class TNet(Net):
    """output weights = phase part + what I can win + what they can win"""
    def __init__(s,H):
        super().__init__(H);s.t=nn.Linear(2*H,12);nn.init.zeros_(s.t.weight);nn.init.zeros_(s.t.bias)
    def forward(s,u,t,b):
        p=b&7;o=(b>>3)&7;e=((b>>6)&7);h=s.hid(u,t);T=s.t(h)
        return s.out(h).gather(1,p[:,None])[:,0]+T.gather(1,o[:,None])[:,0]+T.gather(1,(e+5)[:,None])[:,0]
def code(phase,fl):
    o=fl&7;e=(fl>>3)&7;e=np.where((e>0)&((fl>>6)&1>0),np.minimum(e+1,5)+0,e)  # two or more targets count one step worse
    return (phase.astype(np.int16)|(o.astype(np.int16)<<3)|(e.astype(np.int16)<<6))
def trainT(D,H,passes,seed,cls):
    import tr;old=tr.Net;tr.Net=cls
    try:return tr.train(D,H,passes,seed)
    finally:tr.Net=old
