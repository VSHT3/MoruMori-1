"""Two arms of lab/games.py on the same lines: lab/trees.py ARM ARM"""
import json, sys, numpy as np
R = [{j['game']: j for j in map(json.loads, open(f'out/{a}.jsonl'))} for a in sys.argv[1:3]]
G = sorted(set(R[0]) & set(R[1]))
L = [np.array([np.sum(r[g]['labs'], 0) for g in G]).astype(float) for r in R]
def say(name, i, j):
    q = [l.sum(0)[:, i] / l.sum(0)[:, j] for l in L]
    k = [[(np.delete(l, g, 0).sum(0)[:, i] / np.delete(l, g, 0).sum(0)[:, j]) for g in range(len(G))] for l in L]
    d = np.array(k[1]) - np.array(k[0]); se = np.sqrt((len(G) - 1) * d.var(0))
    print(f'{name:36s}', q[0].round(4), q[1].round(4), 'difference', (q[1] - q[0]).round(4), '+/-', (1.96 * se).round(4))
print(len(G), 'lines; depth 1-2, 3-5, 6 and more')
say('cuts by the first move', 1, 0); say('new quiet cuts, first quiet', 3, 2); say('new quiet cuts, quiets before', 4, 2); say('all cuts, quiets before', 5, 0)
d = [np.mean(R[1][g]['depths'][:40]) - np.mean(R[0][g]['depths'][:40]) for g in G]
print('depth', np.mean([np.mean(R[0][g]['depths'][:40]) for g in G]).round(2), 'difference', np.mean(d).round(3), '+/-', (1.96 * np.std(d) / len(d) ** .5).round(3))
