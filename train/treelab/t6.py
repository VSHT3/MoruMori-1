exec(open('t4b.py').read())
PQ=addkb(DQ,*kb_of(R[qI]))
def counts(u,kb=True):
    x=np.where(u>=3072,-1,u%768);t=x//64;own=lambda k:((x>=0)&(t==k)).sum(1)
    return own
def key_queens(D):  # queens and rooks on each side: as many heads as the tactical key
    c=counts(D[0]);o=np.minimum(c(4),1)*2+np.minimum(c(3),1)+0;e=np.minimum(c(10),1)*2+np.minimum(c(9),1)
    return [D[0],D[1],((D[2]&7)|(o<<3)|(e<<6)).astype(np.int16)]+list(D[3:])
def key_pawns(D):
    c=counts(D[0]);o=np.clip(c(0)//2,0,4);e=np.clip(c(6)//2,0,4)
    return [D[0],D[1],((D[2]&7)|(o<<3)|(e<<6)).astype(np.int16)]+list(D[3:])
def key_rand(D):
    g=np.random.default_rng(9);n=len(D[2]);return [D[0],D[1],((D[2]&7)|(g.integers(0,5,n)<<3)|(g.integers(0,6,n)<<6)).astype(np.int16)]+list(D[3:])
def own_only(D): return [D[0],D[1],(D[2]&63).astype(np.int16)]+list(D[3:])
def opp_only(D): return [D[0],D[1],(D[2]&(7|7<<6)).astype(np.int16)]+list(D[3:])
report(fit(PQ,False),SP,'no extra heads')
for nm,f in (('random key',key_rand),('queens and rooks',key_queens),('pawn counts',key_pawns),('mine to win only',own_only),('threatened only',opp_only),('tactical (both)',lambda D:D)):
    report(fit(f(PQ),True),{n:f(SP[n]) for n in SP},nm)
