"""How much time a position costs our Android files, on a phone at the USB cable.

    scripts/phone_race.py OLD NEW [MORE] [--rounds 4] [--hash 16 256] [--threads 1 4] [--cores] [--out FILE]

Each is a file or the ZIP of a release; the others are compared with the first. The phone: Developer
options, USB debugging on, unlocked, screen on, nothing else running. Needs adb and Python, installs
nothing and changes no setting; what it copies to /data/local/tmp is removed at the end. It stops when
the battery is at 42 degrees or under 25%.

All files search the same recorded games (speed_games.txt), one side's moves in order and with the
table of the move before, the same nodes a move, where the system puts them and with --cores also on
one core of each kind (one thread). Every round has another game, begins when the phone is as cool as
at the first, and turns the order of the files round. Counted are the searches, not the start: real
time a node, and with one thread the processor's time. Every run is kept in --out."""
import argparse
import math
import random
import re
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from zipfile import ZipFile

HERE = Path(__file__).resolve().parent
DIR = '/data/local/tmp/morumori-race'
TICKS = 100  # of a processor's time in a second, as Linux on ARM and x86 counts it

# One run on the phone: mask (or -), program, input. A line for the first "readyok" and for each
# "bestmove": time in seconds, ticks used, core of the newest thread (the one that searches), its clock
# and the highest clock allowed for each kind of core. Only what Android's shell (mksh) can do by
# itself, no other program; its numbers have 32 bits, so nothing is counted here.
RUN = '''
cd "${0%/*}" || exit 1
cpus=/sys/devices/system/cpu
at() {
  now=$EPOCHREALTIME
  for t in /proc/$p/task/*; do :; done
  read -r stat < /proc/$p/stat || return
  read -r own < $t/stat || own=$stat
  set -- "$1" ${stat##*) }
  ticks="${13} ${14}"
  set -- "$1" ${own##*) }
  cpu=${38} khz=
  read -r khz < $cpus/cpu$cpu/cpufreq/scaling_cur_freq
  khz=${khz:-0} caps=
  for c in $cpus/cpufreq/policy*/scaling_max_freq; do read -r cap < $c; caps=$caps,$cap; done
  echo "$1 $now $ticks $cpu $khz ${caps#,}"
}
mask=$1 program=$2 input=$3
[ "$mask" = - ] && pin= || pin="taskset $mask"
sh -c "echo pid \\$\\$; exec $pin ./$program" < $input 2>&1 | while read -r word rest; do
  case $word in
    pid) p=$rest ;;
    readyok) at ready ;;
    bestmove) at move ;;
  esac
done 2>/dev/null
true
'''

FACTS = '''
for p in ro.product.model ro.soc.model ro.build.version.release; do getprop $p; done
cat /proc/version /sys/kernel/mm/transparent_hugepage/enabled
'''

PARTS = {'0xd05': 'A55', '0xd0b': 'A76', '0xd41': 'A78', '0xd44': 'X1', '0xd46': 'A510', '0xd47': 'A710',
         '0xd48': 'X2', '0xd4d': 'A715', '0xd4e': 'X3', '0xd80': 'A520', '0xd81': 'A720', '0xd82': 'X4'}


class Tired(Exception):
    pass


class Phone:
    def __init__(self, adb):
        self.adb = adb

    def __call__(self, *args, check=True):
        r = subprocess.run([self.adb, *args], capture_output=True, text=True, timeout=300)
        if check and r.returncode:
            sys.exit(f"adb {args[0]}: {(r.stderr or r.stdout).strip()}")
        return r.stdout

    def push(self, text, name):
        with tempfile.NamedTemporaryFile('w', suffix='.txt') as f:
            f.write(text)
            f.flush()
            self('push', f.name, f'{DIR}/{name}')

    def spare(self):
        """Ends the race before it harms the phone's battery."""
        shown = self('shell', 'dumpsys battery')
        level, heat = (int(re.search(rf'^ *{word}: (\d+)', shown, re.M)[1]) for word in ('level', 'temperature'))
        if level < 25 or heat >= 420:
            raise Tired(f'stopped: battery at {level}%, {heat / 10} degrees')

    def heat(self):
        """Battery and sensors in degrees, and whether the phone says that it is too warm (0 = no)."""
        shown = self('shell', 'dumpsys battery', check=False)
        now = {'battery': int((re.search(r'^ *temperature: (\d+)', shown, re.M) or [0, 0])[1]) / 10}
        shown = self('shell', 'dumpsys thermalservice', check=False)
        now['status'] = int((re.search(r'Thermal Status: (\d+)', shown) or [0, 0])[1])
        for value, name in re.findall(r'mValue=([\d.]+), mType=\d+, mName=(AP|SKIN)\b', shown.split('Current temperatures from HAL')[-1]):
            now.setdefault(name, float(value))
        now['caps'] = '/'.join(str(int(k) // 1000) for k in self('shell', 'cat /sys/devices/system/cpu/cpufreq/policy*/scaling_max_freq', check=False).split())
        return now

    def cool(self, at, seconds):
        """Waits until the phone is as cool as `at`, half a degree more at most; what it was then."""
        end = time.monotonic() + seconds
        while True:
            now = self.heat()
            if at is None or all(now.get(k, 0) <= at.get(k, 0) + 0.5 for k in ('battery', 'SKIN')) or time.monotonic() > end:
                return now
            time.sleep(10)


def program(path, folder):
    """The engine: `path`, or the one file without an ending in that ZIP."""
    if not path.endswith('.zip'):
        return Path(path)
    with ZipFile(path) as z:
        name, = (n for n in z.namelist() if n not in ('README.txt', 'LICENSE.txt'))
        return Path(z.extract(name, folder))


def seats():
    """The moves of one side of our recorded games, each a list of `position` lines."""
    games = [line.split(' moves ') for line in (HERE / 'speed_games.txt').read_text().splitlines() if line[0] != '#']
    found = []
    for fen, moves in games:
        moves = moves.split()
        for side in (0, 1):
            plies = range(side, len(moves), 2)
            if 30 <= len(plies) <= 70:
                found.append([f"position fen {fen} moves {' '.join(moves[:ply])}" if ply else f'position fen {fen}' for ply in plies])
    random.Random(1).shuffle(found)
    return found


def commands(positions, nodes, megabytes, last='go nodes 20000\nwait\n', threads=1):
    """The input of a run. The last search only keeps the program alive while its numbers are read."""
    text = f'setoption name Threads value {threads}\nsetoption name Hash value {megabytes}\nucinewgame\nisready\n'
    return text + ''.join(f'{p}\ngo nodes {nodes}\nwait\n' for p in positions) + (last if positions else '') + 'quit\n'


def run(phone, mask, name, moves, nodes):
    """Nanoseconds of processor and of real time a node, mean MHz, the cores it was on, and the highest
    clocks the phone allowed its kinds of cores meanwhile, in kHz: a warm phone lowers them."""
    rows = [line.split() for line in phone('shell', f'sh {DIR}/run.sh {mask} {name} {DIR}/input').splitlines()]
    rows = [[r[0], float(r[1]) * 1e9, *map(int, r[2:6]), r[6]] for r in rows if len(r) == 7 and r[0] in ('ready', 'move')]
    if len(rows) <= moves or rows[0][0] != 'ready':
        print(f'{name}: {len(rows)} of {moves + 1} readings')
        return None
    first, last = rows[0], rows[moves]
    total = nodes * moves
    return ((last[2] + last[3] - first[2] - first[3]) * 1e9 / TICKS / total, (last[1] - first[1]) / total,
            statistics.mean([r[5] for r in rows[1:moves + 1] if r[5]] or [math.nan]) / 1000, sorted({r[4] for r in rows[1:moves + 1]}),
            sorted({r[6] for r in rows[:moves + 1]}))


def spread(logs):
    """Mean of paired log ratios in percent, and the margin (95%, Student's t)."""
    t = [0, 12.7, 4.30, 3.18, 2.78, 2.57, 2.45, 2.36, 2.31, 2.26]
    n = len(logs)
    margin = t[min(n - 1, 9)] * statistics.stdev(logs) / math.sqrt(n) if n > 1 else math.inf
    return 100 * (math.exp(statistics.mean(logs)) - 1), 100 * margin


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('builds', nargs='+')
    p.add_argument('--rounds', type=int, default=4)
    p.add_argument('--hash', type=int, nargs='+', default=[16, 256])
    p.add_argument('--threads', type=int, nargs='+', default=[1])
    p.add_argument('--cores', action='store_true', help='also a core of each kind')
    p.add_argument('--seconds', type=float, default=6, help='of search in one run')
    p.add_argument('--cool', type=int, default=300, help='seconds to wait at most for a cool phone')
    p.add_argument('--until', help='stop at this time, as 15:40')
    p.add_argument('--out', type=Path, default=Path('phone-race.txt'))
    p.add_argument('--adb', default='adb')
    a = p.parse_args()
    phone, start = Phone(a.adb), time.monotonic()
    if phone('get-state', check=False).strip() != 'device':
        sys.exit('no phone: plug one in and allow USB debugging on its screen')
    names = [f'engine{i}' for i in range(len(a.builds))]
    found = {}
    with tempfile.TemporaryDirectory() as folder, a.out.open('w') as out:
        def say(line):
            print(line, flush=True)
            out.write(line + '\n')
            out.flush()

        try:
            phone('shell', f'rm -rf {DIR}')
            for name, path in zip(names, a.builds):
                file = program(path, folder)
                file.chmod(0o755)
                phone('push', str(file), f'{DIR}/{name}')
                say(f'{name}: {file.name}, {file.stat().st_size / 1e6:.1f} MB')
            phone.push(RUN, 'run.sh')
            say(phone('shell', FACTS, check=False))

            # The system's own choice, and one core of each kind, the slowest first.
            kinds = [('its choice', '-')]
            if a.cores:
                cores = {}
                parts = re.findall(r'^CPU part\s*: (\w+)', phone('shell', 'cat /proc/cpuinfo'), re.M)
                tops = phone('shell', 'cat /sys/devices/system/cpu/cpu[0-9]*/cpufreq/cpuinfo_max_freq').split()
                for core, (part, top) in enumerate(zip(parts, tops)):
                    cores.setdefault((int(top), part), core)
                kinds += [(f'{PARTS.get(part, part)}@{top / 1e6:.2f}', f'{1 << core:x}') for (top, part), core in sorted(cores.items())]
            games = seats()
            jobs = [(k, h, t) for t in a.threads for h in a.hash for k in kinds if t == 1 or k[1] == '-']

            # So many nodes that a run lasts --seconds.
            speed = {}
            for (label, mask), megabytes, threads in jobs:
                phone.push(commands(games[0][:3], 100000 * threads, megabytes, threads=threads), 'input')
                first = run(phone, mask, names[0], 3, 100000 * threads)
                if first:
                    speed[label, megabytes, threads] = 1e9 / first[1]
                else:
                    say(f'{label}, Hash {megabytes}, {threads} threads: does not run')
            jobs = [job for job in jobs if (job[0][0], *job[1:]) in speed]

            cool = None
            try:
                for round_ in range(a.rounds):
                    now = phone.cool(cool, a.cool)
                    cool = cool or now
                    say(f'round {round_ + 1}, after {time.monotonic() - start:.0f} s: {now}')
                    positions = games[1 + round_]
                    for (label, mask), megabytes, threads in jobs[::-1 if round_ % 4 > 1 else 1]:
                        nodes = round(speed[label, megabytes, threads] * a.seconds / len(positions))
                        phone.push(commands(positions, nodes, megabytes, threads=threads), 'input')
                        phone.spare()
                        if a.until and time.strftime('%H:%M') >= a.until:
                            raise Tired(f'stopped: {a.until}')
                        took = {}
                        for name in names[::-1 if round_ % 2 else 1]:
                            took[name] = run(phone, mask, name, len(positions), nodes)
                            out.write(f'run {round_} {label} {megabytes} {threads} {name} {len(positions)}x{nodes} {took[name]}\n')
                            out.flush()
                        if None in took.values():
                            say(f'{label}, Hash {megabytes}, {threads} threads: a run did not finish')
                            continue
                        found.setdefault((label, megabytes, threads), []).append([took[name] for name in names])
                        say(f'{label}, Hash {megabytes}, {threads} threads: ' + ', '.join(f'{took[n][1]:.0f}' for n in names) + ' ns, clocks up to '
                            + ' or '.join(sorted({'/'.join(str(int(k) // 1000) for k in caps.split(',')) for n in names for caps in took[n][4]})))
            except (Tired, SystemExit, subprocess.TimeoutExpired) as e:
                say(str(e))

            say(f'\nTime a node over {names[0]}, in percent')
            say(f'{"core":12} {"hash":>4} {"threads":>7} {"rounds":>6} {"file":8} {"ns":>5} {"MHz":>5}  {"real time":>15}  {"processor time":>15}')
            for (label, megabytes, threads), rounds in found.items():
                for i, name in enumerate(names):
                    line = f'{label:12} {megabytes:4} {threads:7} {len(rounds):6} {name:8} {statistics.mean(r[i][1] for r in rounds):5.0f} {statistics.mean(r[i][2] for r in rounds):5.0f}'
                    if i:
                        for what in (1, 0) if threads == 1 else (1,):
                            m, e = spread([math.log(r[i][what] / r[0][what]) for r in rounds])
                            line += f'  {m:+6.1f} +/- {e:4.1f}'
                    say(line)
            say(f'heat at the end: {phone.heat()}')
        finally:
            phone('shell', f'rm -rf {DIR}', check=False)
    print(f'{time.monotonic() - start:.0f} s; every run: {a.out}')


if __name__ == '__main__':
    main()
