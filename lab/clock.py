"""One engine plays itself with a GUI that adds a delay to every move; how low does the clock go?"""
import subprocess, sys, time, random, re
lag, base, inc = float(sys.argv[1]), float(sys.argv[2]), float(sys.argv[3]); cmd = sys.argv[4:]
p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
def w(s): p.stdin.write(s+'\n'); p.stdin.flush()
def until(k):
    while True:
        l = p.stdout.readline()
        if not l: raise SystemExit('engine gone')
        if l.startswith(k): return l
w('uci'); until('uciok'); w('setoption name Hash value 16'); w('isready'); until('readyok'); w('ucinewgame')
clock = [base, base]; low = [base, base]; moves = []; nps = 0; over = []
random.seed(lag)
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
    if clock[s] < 0: print(f'lag {lag}: LOST ON TIME at ply {ply}'); break
    clock[s] += inc
    mv = l.split()[1]
    if mv in ('0000', '(none)'): break
    moves.append(mv)
print(f'lag {lag} s, {base}+{inc}: {ply+1} plies, lowest clock {min(low):.2f} s, nps {nps}')
w('quit')
