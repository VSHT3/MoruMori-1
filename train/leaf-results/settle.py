"""settle.py SET NAME=SCORE,KINDS...: factors by kind at ENTRY: only the first quiet row that comes 4 plies or more after the last change of material (one row for every material a game goes through), curve by men fitted on exactly these rows.
So a drawn game that shuffles for a hundred moves counts once, as the choice to enter it does. Beside it: the same rows weighed as today (all rows)."""
import sys,pickle; src=open('size2.py').read().split("if __name__")[0]; A=sys.argv[2:]; exec(src)
ply=np.array(R[:,30]).astype(int)+256*np.array(R[:,31]).astype(int); game=np.cumsum(np.r_[True,(ply[1:]<=ply[:-1])|(g[1:]!=g[:-1])])
c=np.stack((np.array(R[:,8:24])&15,np.array(R[:,8:24])>>4),2).reshape(-1,32); on=np.arange(32)<pc[:,None]; sig=np.zeros(n,np.int64)
W=np.array([1,9,9*9,9**3,9**4,0,9**5,9**6,9**7,9**8,9**9,0,0,0,0,0],np.int64)
for k in range(32): sig+=np.where(on[:,k],W[c[:,k]],0)
new=np.r_[True,(sig[1:]!=sig[:-1])|(game[1:]!=game[:-1])]; at=np.maximum.accumulate(np.where(new,np.arange(n),0)); GAP=int(__import__('os').environ.get('GAP','4')); held=(ply-ply[at]>=GAP); spell=np.cumsum(new); m=np.flatnonzero(held&OK); _,j=np.unique(spell[m],return_index=True); E=np.zeros(n,bool); E[m[j]]=True
np.save(D+'/entry.npy',E); print(E.sum(),'entries of',game.max(),'games; plies after the change %.1f'%(ply-ply[at])[E].mean())
out={}
for a in A:
    nm,z=a.split('='); s,k=z.split(','); K=np.fromfile(k,np.uint8).reshape(-1,16); L=base(s,E); np.save('%s/LE-%s.npy'%(D,nm),L.astype(np.float32))
    for i,(_,vs) in enumerate(FIELDS):
        for v in range(len(vs)):
            m=np.flatnonzero((K[:,i+1]==v)&E); out[nm,i+1,v]=fit(L,m) if len(m)>=300 else (np.nan,np.nan,np.nan,0,len(m))
pickle.dump(out,open(D+'/settle.pkl','wb')); names=[a.split('=')[0] for a in A]
for i,(F,vs) in enumerate(FIELDS):
    print('\n**%s** | entries, pairs |'%F,' | '.join(names))
    for v,w in enumerate(vs): r=[out[x,i+1,v] for x in names]; print('| %s | %d, %d | '%(w,r[0][4],r[0][3])+' | '.join('%.2f +/- %.2f (%.0f)'%q[:3] for q in r),flush=True)
