s=open('t6.py').read();exec(s[:s.index("report(fit(PQ,False)")])
P={}
for nm,f in (('random',key_rand),('mine',own_only)):
    m=fit(f(PQ),True);P[nm]={n:predict(m,f(SP[n])) for n in SP}
rng=np.random.default_rng(0)
for n in SP:
    y=sg(SP[n][3]/400.);d=((sg(P['mine'][n])-y)**2-(sg(P['random'][n])-y)**2)*1e4;b=[rng.choice(d,len(d)).mean() for _ in range(2000)]
    print(f'{n:11s} random {np.mean((sg(P["random"][n])-y)**2)*1e4:6.1f} mine {np.mean((sg(P["mine"][n])-y)**2)*1e4:6.1f} difference {d.mean():6.2f}  95% [{np.percentile(b,2.5):.2f}, {np.percentile(b,97.5):.2f}]')
