"""How much time a position costs two of our Android files, on a phone at the USB cable.

    scripts/phone_race.py OLD NEW [--minutes 10] [--hash 16 256] [--out FILE]

OLD and NEW are the files themselves or the ZIPs of a release. The phone: Developer options, USB
debugging on, unlocked, screen on, nothing else running. Needs adb and Python, installs nothing; what
it copies to /data/local/tmp is removed at the end.

Both files search the same recorded games (speed_games.txt), one side's moves in order and with the
table of the move before, the same nodes a move. They take turns: on a core of each kind and where the
system puts them, at every hash size; the order changes every round. Counted is the processor time
of the searches, not the start. Beside it stand the clock of the core (a hot phone slows down) and the
temperature. Every run is kept in --out."""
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
# "bestmove": time in ns, ticks used, core of the newest thread (the one that searches), its clock.
# The shell's own `read` starts no program; its numbers have 32 bits, so nothing is counted here.
RUN = '''
cd "${0%/*}" || exit 1
cpus=/sys/devices/system/cpu
at() {
  [ -n "$p" ] || p=$(pidof "$2")
  for t in /proc/$p/task/*; do :; done
  read -r stat < /proc/$p/stat || return
  read -r own < $t/stat || own=$stat
  set -- "$1" ${stat##*) }
  ticks="${13} ${14}"
  set -- "$1" ${own##*) }
  cpu=${38} khz=
  read -r khz < $cpus/cpu$cpu/cpufreq/scaling_cur_freq
  khz=${khz:-0}
  echo "$1 $(date +%s%N) $ticks $cpu $khz"
}
mask=$1 program=$2 input=$3 p=
[ "$mask" = - ] && set -- || set -- taskset "$mask"
"$@" ./$program < $input 2>&1 | while read -r word rest; do
  case $word in
    readyok) at ready $program ;;
    bestmove) at move $program ;;
  esac
done 2>/dev/null
true
'''

FACTS = '''
for p in ro.product.manufacturer ro.product.model ro.soc.manufacturer ro.soc.model ro.build.version.release; do
  echo "$p: $(getprop $p)"
done
echo "kernel $(uname -r), pages of $(getconf PAGE_SIZE) bytes"
echo "huge pages: $(cat /sys/kernel/mm/transparent_hugepage/enabled 2>&1)"
grep -m1 Features /proc/cpuinfo
grep -E 'MemTotal|MemAvailable' /proc/meminfo
echo "power saving: $(settings get global low_power 2>/dev/null)"
for c in /sys/devices/system/cpu/cpu[0-9]*; do
  echo "${c##*/} caches: $(cat $c/cache/index*/size 2>/dev/null | tr '\n' ' ')"
done
'''

CORES = '''
for c in $(ls -d /sys/devices/system/cpu/cpu[0-9]* | sed 's/.*cpu//' | sort -n); do
  part=$(sed -n "/^processor[[:space:]]*: $c\\$/,/^\\$/s/^CPU part[[:space:]]*: //p" /proc/cpuinfo)
  echo "core $c ${part:--} $(cat /sys/devices/system/cpu/cpu$c/cpufreq/cpuinfo_max_freq 2>/dev/null || echo 0)"
done
'''

HEAT = '''
echo "battery $(dumpsys battery | sed -n 's/^ *temperature: *//p')"
dumpsys thermalservice 2>/dev/null | sed -n -e 's/^Thermal Status: /status /p' -e '/Current temperatures from HAL/,/Current cooling/s/.*mValue=\\([0-9.]*\\).*mName=\\([A-Za-z0-9_-]*\\).*/\\2 \\1/p'
'''

EVENTS = ['cpu-cycles', 'instructions', 'raw-l1d-cache-refill', 'raw-l2d-cache-refill', 'raw-l3d-cache-refill',
          'raw-l2d-tlb-refill', 'raw-stall-backend-mem']
PARTS = {'0xd05': 'A55', '0xd0b': 'A76', '0xd41': 'A78', '0xd44': 'X1', '0xd46': 'A510', '0xd47': 'A710',
         '0xd48': 'X2', '0xd4d': 'A715', '0xd4e': 'X3', '0xd80': 'A520', '0xd81': 'A720', '0xd82': 'X4'}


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

    def heat(self):
        return ', '.join(self('shell', HEAT, check=False).split('\n')).strip(', ')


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


def commands(positions, nodes, megabytes, last='go nodes 20000\nwait\n'):
    """The input of a run. The last search only keeps the program alive while its numbers are read."""
    text = f'setoption name Threads value 1\nsetoption name Hash value {megabytes}\nucinewgame\nisready\n'
    return text + ''.join(f'{p}\ngo nodes {nodes}\nwait\n' for p in positions) + (last if positions else '') + 'quit\n'


def run(phone, mask, name, moves, nodes):
    """Nanoseconds of processor and of real time a node, mean MHz, and the cores it was on."""
    rows = [line.split() for line in phone('shell', f'sh {DIR}/run.sh {mask} {name} {DIR}/input').splitlines()]
    rows = [[r[0], *map(int, r[1:])] for r in rows if len(r) == 6 and r[0] in ('ready', 'move')]
    if len(rows) <= moves or rows[0][0] != 'ready':
        print(f'{name}: {len(rows)} of {moves + 1} readings')
        return None
    first, last = rows[0], rows[moves]
    total = nodes * moves
    return ((last[2] + last[3] - first[2] - first[3]) * 1e9 / TICKS / total, (last[1] - first[1]) / total,
            statistics.mean([r[5] for r in rows[1:moves + 1] if r[5]] or [math.nan]) / 1000, sorted({r[4] for r in rows[1:moves + 1]}))


def spread(logs):
    """Mean of paired log ratios in percent, and the margin (95%, Student's t)."""
    t = [0, 12.7, 4.30, 3.18, 2.78, 2.57, 2.45, 2.36, 2.31, 2.26]
    n = len(logs)
    margin = t[min(n - 1, 9)] * statistics.stdev(logs) / math.sqrt(n) if n > 1 else math.inf
    return 100 * (math.exp(statistics.mean(logs)) - 1), 100 * margin


def counters(phone, kinds, names, positions, speed, out):
    """Cache and address misses a node, by Android's own simpleperf, the start taken off."""
    if 'usage' not in phone('shell', 'simpleperf help stat 2>&1', check=False).lower():
        print('\nno simpleperf here: no counts of misses')
        return
    before = phone('shell', 'getprop security.perf_harden').strip()
    phone('shell', 'setprop security.perf_harden 0', check=False)
    print(f'\nA node, Hash 16, our own code (simpleperf): {", ".join(EVENTS)}')
    try:
        for label, mask in kinds:
            if mask == '-':
                continue
            nodes = round(speed[label] * 5 / len(positions))
            # Not every core counts every event.
            events = [e for e in EVENTS if f',{e}:u' in phone('shell', f'taskset {mask} simpleperf stat --csv -e {e}:u ls 2>&1', check=False)]
            for name in names:
                found = []
                for text in (commands(positions, nodes, 16, ''), commands([], 0, 16)):
                    phone.push(text, 'input')
                    shown = phone('shell', f"cd {DIR}; taskset {mask} simpleperf stat --csv -e {','.join(e + ':u' for e in events)} ./{name} < input 2>&1", check=False)
                    out.write(f'counters {label} {name}\n{shown}\n')
                    found.append({m[2]: int(m[1].replace(',', '')) for m in re.finditer(r'^([\d,]+?),([a-z][\w-]+):u', shown, re.M)})
                each = [(found[0][e] - found[1].get(e, 0)) / nodes / len(positions) if e in found[0] else math.nan for e in EVENTS]
                print(f'{label:12} {name}: ' + ' '.join(f'{x:9.2f}' for x in each), flush=True)
    finally:
        phone('shell', f'setprop security.perf_harden {before or 1}', check=False)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('builds', nargs=2)
    p.add_argument('--minutes', type=float, default=10)
    p.add_argument('--hash', type=int, nargs='+', default=[16, 256])
    p.add_argument('--seconds', type=float, default=6, help='of search in one run')
    p.add_argument('--out', type=Path, default=Path('phone-race.txt'))
    p.add_argument('--adb', default='adb')
    a = p.parse_args()
    phone, start = Phone(a.adb), time.monotonic()
    if phone('get-state', check=False).strip() != 'device':
        sys.exit('no phone: plug one in and allow USB debugging on its screen')
    names = ['old', 'new']
    logs, rates = {}, {}
    with tempfile.TemporaryDirectory() as folder, a.out.open('w') as out:
        try:
            phone('shell', f'rm -rf {DIR}; mkdir -p {DIR}')
            for name, path in zip(names, a.builds):
                file = program(path, folder)
                phone('push', str(file), f'{DIR}/{name}')
                print(f'{name}: {file.name}, {file.stat().st_size / 1e6:.1f} MB')
            phone('shell', f'chmod 755 {DIR}/old {DIR}/new')
            phone.push(RUN, 'run.sh')
            facts = phone('shell', FACTS, check=False)
            print(facts)
            out.write(facts)

            # One core of each kind, the slowest first, and the system's own choice.
            cores = [line.split()[1:] for line in phone('shell', CORES).splitlines() if line.startswith('core')]
            kinds = {}
            for core, part, top in cores:
                kinds.setdefault((int(top), part), int(core))
            kinds = [(f'{PARTS.get(part, part)}@{top / 1e6:.2f}', f'{1 << core:x}') for (top, part), core in sorted(kinds.items())]
            kinds.append(('its choice', '-'))
            games = seats()

            # So many nodes that a run lasts --seconds, and what lies on huge pages.
            speed = {}
            for label, mask in kinds:
                phone.push(commands(games[0][:3], 100000, 16), 'input')
                first = run(phone, mask, 'new', 3, 100000)
                if first is None:
                    print(f'{label}: the phone gives us no such core')
                    continue
                speed[label] = 1e9 / first[0]
                print(f'{label}: {speed[label] / 1e3:.0f} thousand nodes a second to begin with, on core {first[3]}')
            kinds = [k for k in kinds if k[0] in speed]
            for megabytes in a.hash:
                phone.push(commands(games[0][:3], 100000, megabytes), 'input')
                shown = phone('shell', f"cd {DIR}; ( sed '/^quit/d' input; sleep 6 ) | ./new >/dev/null & sleep 5; grep -E '^(Rss|AnonHugePages)' /proc/$(pidof new)/smaps_rollup; wait", check=False)
                print(f'new, Hash {megabytes}: ' + ', '.join(' '.join(line.split()) for line in shown.splitlines()))

            jobs = [(k, h) for k in kinds for h in a.hash if k[1] != '-' or h == a.hash[0]]
            longest, round_ = 0, 0
            reserve = 14 * (len(kinds) - 1) + 15
            while time.monotonic() - start + longest + reserve < 60 * a.minutes or round_ < 2:
                begun = time.monotonic()
                heat = phone.heat()
                print(f'round {round_ + 1}, after {begun - start:.0f} s: {heat}', flush=True)
                out.write(f'heat {round_} {heat}\n')
                positions = games[(1 + round_) % len(games)]
                for i, ((label, mask), megabytes) in enumerate(jobs if round_ % 2 == 0 else jobs[::-1]):
                    nodes = round(speed[label] * a.seconds / len(positions))
                    phone.push(commands(positions, nodes, megabytes), 'input')
                    took = {}
                    for name in names if (i + round_ // 2) % 2 == 0 else names[::-1]:
                        took[name] = run(phone, mask, name, len(positions), nodes)
                        out.write(f'run {round_} {label} {megabytes} {name} {len(positions)}x{nodes} {took[name]}\n')
                        out.flush()
                    if None in took.values():
                        print(f'{label}, Hash {megabytes}: a run did not finish')
                        continue
                    logs.setdefault((label, megabytes), []).append([math.log(took['new'][j] / took['old'][j]) for j in (0, 1, 2)])
                    rates.setdefault((label, megabytes), []).append((took['old'][0], took['new'][0], took['old'][2], took['new'][2]))
                round_ += 1
                longest = max(longest, time.monotonic() - begun)

            print(f'\n{round_} rounds. How much more time a node costs the new file, in percent')
            print(f'{"core":12} {"hash":>4} {"ns old":>7} {"ns new":>7} {"MHz old":>7} {"MHz new":>7}  {"processor time":>16}  {"in clock ticks":>16}')
            for (label, megabytes), pairs in logs.items():
                mean = [statistics.mean(column) for column in zip(*rates[label, megabytes])]
                cells = [spread([p[0] for p in pairs]), spread([p[0] + p[2] for p in pairs])]
                print(f'{label:12} {megabytes:4} {mean[0]:7.0f} {mean[1]:7.0f} {mean[2]:7.0f} {mean[3]:7.0f}  '
                      + '  '.join(f'{m:+6.1f} +/- {e:4.1f}'.rjust(16) for m, e in cells))
            print(f'heat at the end: {phone.heat()}')
            counters(phone, kinds, names, games[1], speed, out)
        finally:
            phone('shell', f'rm -rf {DIR}', check=False)
    print(f'{time.monotonic() - start:.0f} s; every run: {a.out}')


if __name__ == '__main__':
    main()
