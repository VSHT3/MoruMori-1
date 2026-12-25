"""seal.py: forecasts of matches by results on leaves; the factor comes from the 74 played pairs (ruler3), nothing else"""
import time; src=open('leafres.py').read(); exec(src[:src.index("if __name__=='__main__':")]); lp=done&(typ<2); SETS=[(net,lp,g)]
ALL=[l.split() for l in open('sealpairs.txt')]; el=.066 # Elo a unit, fitted within 25 Elo; .128 over all
print(time.strftime('%F %T'),'leaves',lp.sum()); gl=np.unique(g[lp],return_inverse=True)[1]; E={}
for a,b in ALL:
    try:
        for k in (a,b):
            if k not in E: E[k]=(err(cur(net(k),lp),lp,0),err(cur(net(k),lp),lp,1))
    except Exception as e: print('no',a,b,type(e).__name__); continue
    u=ci(E[b][0]-E[a][0],gl); v=ci(E[b][1]-E[a][1],gl); f=lambda x:np.sign(x)*min(abs(x)*.09,1e9); print('%-16s - %-16s leaves %+5.0f +/- %-4.0f inside %+5.0f +/- %-4.0f -> %+5.1f Elo (noise of the leaves +/- %.1f)'%(a,b,*u,*v,f(u[0]),.09*u[1]),flush=True)
np.savez(mem,**MEM)
