"""Games of the engine against itself, `lab/games.py OUT FIRST LAST THREADS NODES LOT OPTION=V ...`:
one line of the book a game, a process a side, tables kept through the game."""
import json, re, subprocess, sys, threading, queue, os
out, first, last, threads, nodes, lot = sys.argv[1], *map(int, sys.argv[2:7])
opts = [o.split('=') for o in sys.argv[7:]]
eng = os.environ['ENGINE']
book = [l.split(';')[0].strip() for l in open(os.environ['BOOK']) if l.strip()]
todo = queue.Queue()
for i in range(first, last): todo.put(i)
lock = threading.Lock()
def start(name):
    env = dict(os.environ, LAB_FILE=f'{out}.{name}.bin', LAB_LOT=str(lot))
    p = subprocess.Popen(['nice', '-n', '10', eng], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1, env=env)
    p.stdin.write('setoption name Hash value 32\n' + ''.join(f'setoption name {k} value {v}\n' for k, v in opts)); return p
def work():
    while True:
        try: i = todo.get_nowait()
        except queue.Empty: return
        fen = book[i]
        if len(fen.split()) == 4: fen += ' 0 1'
        two = [start(i), start(i)]
        moves, still, won, depths, labs = [], 0, 0, [], ['', '']
        for ply in range(160):
            p = two[ply % 2]
            p.stdin.write(f"position fen {fen}{' moves ' + ' '.join(moves) if moves else ''}\ngo nodes {nodes}\n")
            score, depth = 0, 0
            while True:
                l = p.stdout.readline()
                if l.startswith('info string lab'): labs[ply % 2] = l[15:].strip()
                m = re.search(r'info depth (\d+).* score (cp|mate) (-?\d+)', l)
                if m: depth, score = int(m[1]), int(m[3]) if m[2] == 'cp' else 9999
                if l.startswith('bestmove'): break
                if not l: raise SystemExit(f'game {i}: engine gone')
            b = l.split()[1]
            if len(b) < 4 or b == '0000': break
            moves.append(b); depths.append(depth)
            still = still + 1 if abs(score) <= 5 else 0; won = won + 1 if abs(score) >= 700 else 0
            if still >= 10 and ply > 40 or won >= 4: break
        for p in two: p.stdin.write('quit\n'); p.wait()
        with lock, open(out + '.jsonl', 'a') as f: f.write(json.dumps(dict(game=i, plies=len(moves), depths=depths, labs=[json.loads(x) for x in labs if x], score=score)) + '\n')
ts = [threading.Thread(target=work) for _ in range(threads)]
for t in ts: t.start()
for t in ts: t.join()
