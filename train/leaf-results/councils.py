"""councils.py: which councils of our nets know the results of LEAVES best (sizes matched by men, plain means)"""
src=open('leafres.py').read(); exec(src[:src.index("if __name__=='__main__':")]); import itertools
lp=done&(typ==0); gl=np.unique(g[lp],return_inverse=True)[1]; A={k:net(k) for k in 'pp1024g8s pp1024g8xs pp1024g8ds pp1024g8bs pp1024g8avgs res-h9 res-h7 res-h7s2 res-h7wr res-h7lt res-h7lh res-h7lhs2 res-h7sum res-h7summ res-h7pm res-h7l0 res-h7big res-h8 res-h5 res-h5s2 res-h3 res-h1 res-f1 res-f0 r0 r2 n1024 n1024-soups rv768-q rv768-n jp-headL o768s hl-f30 hl-base1p council-arm4 council-arm3 rl-v01a rl-c07a rl-c01a rl-c04a rl-c06a'.split() if os.path.exists('nets/%s.nnue'%k)}; np.savez(mem,**MEM)
ref=np.abs(A['pp1024g8s']); Z={k:v*np.array([ref[b8==b].mean()/np.abs(v[b8==b]).mean() for b in range(8)])[b8] for k,v in A.items()}; four=sum(Z[k] for k in G)/4
E0=[err(cur(four,lp),lp,i) for i in (0,1)]
def show(n,x): print('%-60s leaves %+6.1f +/- %-5.1f inside %+6.1f +/- %.1f'%(n,*ci(E0[0]-err(cur(x,lp),lp,0),gl),*ci(E0[1]-err(cur(x,lp),lp,1),gl)),flush=True)
print('against the mean of the four; plus = better')
print('one more beside the four (a fifth of the mean)')
for k in Z:
    if k not in G: show('four + '+k,(4*four+Z[k])/5)
six='pp1024g8xs pp1024g8ds pp1024g8bs res-h9 res-h7wr res-f1'.split(); show('arm 2, six',sum(Z[k] for k in six)/6)
m_=lambda t: sum(Z[k] for k in t.split())/len(t.split())
for t in ('pp1024g8xs pp1024g8ds res-f1 res-h9 pp1024g8bs','res-h7 res-h7s2 res-h7lh res-h7lhs2 res-h7sum','pp1024g8xs pp1024g8ds pp1024g8bs pp1024g8s n1024 o768s','pp1024g8xs pp1024g8ds pp1024g8bs pp1024g8s n1024 o768s jp-headL res-f1','pp1024g8xs pp1024g8ds pp1024g8bs pp1024g8s n1024 rv768-q o768s res-f0'): show(t,m_(t))
# greedy, chosen on half of the games, read on the other
h=(g*2654435761%2**32>>31).astype(int)
