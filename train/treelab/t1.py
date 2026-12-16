from tr import *
S=truth();n=1200000
A=load(['lab_data/A.bin'],n);B=load(['lab_data/B.bin'],n);print(len(A[0]),len(B[0]),flush=True)
for seed in (0,1):
    for nm,D in (('A game+beside',A),('B game+tree',B)):
        t=time.time();m=train(D,128,8,seed);report(m,S,nm+' s%d'%seed);torch.save(m.state_dict(),f'lab_data/{nm[0]}{seed}.pt')
