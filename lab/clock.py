"""One engine plays itself with a GUI that adds a delay to every move; how low does the clock go?"""
import subprocess, sys, time, random, re
lag, over_ms, seed, base, inc = float(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]), float(sys.argv[4]), float(sys.argv[5]); cmd = sys.argv[6:]
p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
def w(s): p.stdin.write(s+'\n'); p.stdin.flush()
def until(k):
    while True:
        l = p.stdout.readline()
        if not l: raise SystemExit('engine gone')
        if l.startswith(k): return l
w('uci'); until('uciok'); w('setoption name Hash value 16'); w(f'setoption name Move Overhead value {over_ms}'); w('isready'); until('readyok'); w('ucinewgame')
clock = [base, base]; low = [base, base]; moves = [['d2d4','d7d5'],['e2e4','c7c5']][seed % 2]; nps = 0; under = 0; lost = False
random.seed(seed)
for ply in range(200):
    s = ply % 2
    w('position startpos' + (' moves ' + ' '.join(moves) if moves else ''))
    t = time.monotonic()
    w(f'go wtime {int(clock[0]*1000)} btime {int(clock[1]*1000)} winc {int(inc*1000)} binc {int(inc*1000)}')
    while True:
        l = p.stdout.readline()
        m = re.search(r' nps (\d+)', l)
        if m: nps = int(m[1])
        if l.startswith('bestmove'): break
    used = time.monotonic() - t + random.uniform(.5, 1.5) * lag
    clock[s] -= used
    low[s] = min(low[s], clock[s])
    if clock[s] < 0: lost = True; break
    clock[s] += inc
    mv = l.split()[1]
    if mv in ('0000', '(none)'): break
    moves.append(mv)
print(f'{base:.0f}+{inc} lag {lag} overhead {over_ms} seed {seed}: {ply+1} plies, lowest {min(low):.2f} s, {"LOST ON TIME" if lost else "ok"}, nps {nps}', flush=True)
w('quit')
