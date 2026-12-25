"""chkc.py: does curec (C, for the label files) say what cure.py (Python, for the counts) says?"""
exec(open('cure.py').read()); import pickle; W=pickle.load(open('W.pkl','rb')); k=sys.argv[1]; w=W[k]
def grid(w,f): M=np.zeros((14,10)); [M.__setitem__((i,slice(0,SZ[i])),w[off[i]:off[i]+SZ[i]]) for i in range(14)]; open(f,'w').writelines(' '.join('%.6f'%x for x in r)+'\n' for r in M)
grid(w,'Wchk.txt'); s=Set('pl'); c=np.rint(s.four()*8).astype('<i2'); open('chk.mean','wb').write(b'MMEAN001'.ljust(4096)+c.tobytes()); open('n1.txt','w').write('1\n'*8)
subprocess.run('head -c 4096 chk.mean | ./curec pl.bin chk.mean Wchk.txt chk.out n1.txt',shell=True,check=True); o=np.fromfile('chk.out','<i2',offset=4096); z=np.clip(np.rint(c*np.clip(1+s.X(c)@w,.3,1.6)),-32767,32767); print('rows',len(o),'largest difference',abs(o-z).max(),'factor outside .3..1.6: %.4f'%((np.abs(s.X(c)@w)>.6).mean()))
