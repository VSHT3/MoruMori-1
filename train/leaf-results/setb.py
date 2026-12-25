"""setb.py: the sealed candidates on set two (PS=b), and the kinds there"""
src=open('fit2.py').read(); exec(src[:src.index("\nif __name__=='__main__':")]); E0=[err(L,lot,i) for i in (0,1)]; gl=np.unique(g[lot],return_inverse=True)[1]
print('candidates, units off the council of four on set two: all | inside a tree')
for k in ('entries','held','held5','leaf1','leaf1p','prior1','every row','strong'): x=c*(1+Xc@W[k]); print('%-10s %+6.1f +/- %-5.1f | %+6.1f +/- %.1f'%(k,*ci(E0[0]-err(cur(x,lot),lot,0),gl),*ci(E0[1]-err(cur(x,lot),lot,1),gl)),flush=True)
ph=np.digitize(s.pc,[11,17,25])
for k in range(4):
    m=lot&(ph==k); h_=np.unique(g[m],return_inverse=True)[1]; print('  held5 by men, group',k,m.sum(),'%+.1f +/- %.1f'%ci(err(cur(c,m),m,0)-err(cur(c*(1+Xc@W['held5']),m),m,0),h_))
for a,b in (('council-arm3','council-arm4'),('council-arm4','council-arm0'),('res-h9','res-h5'),('res-h7wr','res-h7'),('jp-headL','rv768-q')):
    xa,xb=net(a),net(b); print('%-28s better by %+6.1f +/- %-5.1f | %+6.1f +/- %.1f'%(a+' - '+b,*ci(err(cur(xb,lot),lot,0)-err(cur(xa,lot),lot,0),gl),*ci(err(cur(xb,lot),lot,1)-err(cur(xa,lot),lot,1),gl)))
np.savez(mem,**MEM)
