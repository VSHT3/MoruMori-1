#!/usr/bin/env python3
"""How fast is the Windows file, and does another recipe make it faster?

  python3 scripts/recipes.py run [--machines 10] [--rounds 30] [--recipes today,plain,...]

builds the commit that is checked out once per recipe on a windows-2022
machine of GitHub's, measures all builds in turns on as many machines (each
pinned to one CPU), prints the table by kind of processor, and deletes its
throwaway branch (bench/recipes). With --linux N also on N Linux machines: the
Windows files there under Wine, the same source built for Linux, and that
again without huge pages. The other actions are steps of that workflow.

Two measures: `bench 13` (16 MB hash), and long searches with 256 MB from
positions of our own games, none of which the profiles have seen."""
import argparse
import ctypes
import hashlib
import json
import os
import random
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REPO, BRANCH = 'VSHT3/MoruMori-1', 'bench/recipes'
WINDOWS = os.name == 'nt'
TARGET = 'x86_64-pc-windows-msvc' if WINDOWS else 'x86_64-unknown-linux-gnu'
V3 = '-C target-cpu=x86-64-v3 -C target-feature=+crt-static' if WINDOWS else '-C target-cpu=x86-64-v3'
SDE = ('https://downloadmirror.intel.com/934942/sde-external-10.17.0-2026-12-02-win.tar.xz',
       '5a05e671bee9fbc9fd834078d014ff63f97915e13eab4d42ae8ba2c99dfe6f82')

# Recipe: the profile and the flags besides V3. The layers of the network
# exist twice, with and without AVX-VNNI, and a profile sees only the one the
# machine that made it has (the other kind is emulated). Profiles, all from an
# instrumented build:
#   plain  bench 13 and 15, a processor without AVX-VNNI
#   vnni   the same, one with it
#   both   the two added up: the recipe of .github/workflows/ccrl.yml for the
#          AVX2 half of its file (scripts/both.py)
#   games  long searches with 256 MB, with and without
LLVM = '-C llvm-args='
RECIPES = {
    'plain': ('plain', ''),
    'vnni': ('vnni', ''),
    'both': ('both', ''),
    'games': ('games', ''),
    'none': (None, ''),
    # The same code moved about: what chance does to a build.
    'chance': ('both', LLVM + '-align-all-functions=6'),
    'inline-more': ('both', LLVM + '-inline-threshold=1000'),
    'inline-less': ('both', LLVM + '-inline-threshold=100'),
    'no-cold-size': ('both', LLVM + '-pgso=false'),
    'jcc': ('both', LLVM + '-x86-branches-within-32B-boundaries'),
    'align-blocks': ('both', LLVM + '-align-all-nofallthru-blocks=5'),
    'cmov-kept': ('both', LLVM + '-x86-cmov-converter=false'),
    'tune-zen4': ('both', '-Z tune-cpu=znver4'),
    'tune-alder': ('both', '-Z tune-cpu=alderlake'),
}

PROFILE_POSITIONS = '''
2bqkbnr/rpppp1pp/2n5/p4p1P/8/2P1P3/PP1P1PP1/RNBQKBNR w KQk - 0 5
2r5/1b4r1/2p1p1pk/p3Q1Np/P2PPPpP/3N2K1/q7/4R3 b - - 10 39
1k5r/3R1R2/1pp5/8/1r4pP/6P1/P4K2/8 w - - 0 37
rnbqkbnr/3p1ppp/2p5/pp2p3/8/3PPP2/PPPQ2PP/RNB1KBNR w KQkq - 0 5
1k5r/4bp2/bp2pN2/p2pP2p/PP1P1K1R/3r4/3B1PP1/1R6 w - - 3 28
rnb1kb1r/pp1ppppp/1q5n/2p5/P1P5/5N2/1PQPPPPP/RNB1KB1R w KQkq - 0 5
r5k1/3b2p1/pp1p1Q1p/2pP1p2/8/1n3PPP/2P1B1K1/1N5R b - - 0 27
r7/3k1p2/p1p2np1/R7/8/1N5P/PP3K2/8 b - - 3 25
r2qkbnr/pb1ppppp/np6/2p5/5PP1/8/PPPPP2P/RNBQKBNR w KQkq - 0 5
5k1r/3Q4/2p2q2/1pb1p1pB/Pp4P1/1P2PP1p/4K2P/7R b - - 0 22
7r/3k4/5p2/1P1p3p/3B2p1/2N5/5P1b/4K1R1 w - - 0 27
'''.strip().splitlines()
POSITIONS = '''
r1bq1bnr/1pppkppp/2n1p3/p3P3/8/N2P4/PPP2PPP/R1BQKBNR w KQ - 0 5
3q1nk1/4p1b1/p2p3p/P1pP1P2/5Bn1/1rPQ4/6B1/R4RK1 w - - 1 26
1R3b2/5p1k/4p1p1/4P2p/2r4P/6P1/5P2/5K2 w - - 0 32
rnbqkbnr/pppp4/7p/3Pppp1/8/2P4N/PP2PPPP/RNBQKB1R w KQkq - 0 5
r4rk1/pp2b1p1/3qb2n/P2p3p/3Pp3/2N3PP/1PN1BP2/R2QK2R w KQ - 1 23
8/1R6/2p3pk/2Nb1p2/8/7N/r5BK/8 w - - 1 32
r1bqkbn1/pppppppr/2n5/7p/1P6/4PP1N/P1PP2PP/RNBQKB1R w KQq - 0 5
r4rk1/3pbn1p/nqp3p1/pp2PN2/5P2/P2PBQ2/1P4PP/R4RK1 b - - 0 16
8/3k1r1p/1p6/P1pp4/5n2/4R3/5P1P/R4K2 b - - 0 30
r1bqkbnr/p1ppp2p/1pn2p2/6p1/6PN/8/PPPPPP1P/RNBQKB1R w KQkq - 0 5
1k3qrb/1ppb4/p2pp3/n4p2/3P1P2/P1N1PN2/BPPQ2P1/1K5R w - - 3 22
1R3b2/5p1k/4p1p1/4P2p/2r4P/6P1/5P2/5K2 b - - 0 32
'''.strip().splitlines()


def sh(*args, **kw):
    print('+', *args, flush=True)
    subprocess.run([str(a) for a in args], check=True, **kw)


def processor():
    if WINDOWS:
        return subprocess.check_output(['powershell', '-Command', '(Get-CimInstance Win32_Processor).Name'], text=True).split('\n')[0].strip()
    return re.search(r'model name\s*: (.*)', Path('/proc/cpuinfo').read_text())[1].strip()


def has_vnni():
    """AVX-VNNI: CPUID leaf 7.1 eax bit 4, asked by a tiny Rust program."""
    with tempfile.TemporaryDirectory() as d:
        src, exe = Path(d) / 'v.rs', Path(d) / 'v.exe'
        src.write_text('fn main(){print!("{}", is_x86_feature_detected!("avxvnni"))}')
        subprocess.run(['rustc', '-o', exe, src], check=True)
        return subprocess.check_output([exe], text=True) == 'true'


class Engine:
    def __init__(self, command, hash_mb, **kw):
        self.p = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1, **kw)
        self.ask(f'setoption name Hash value {hash_mb}\nucinewgame\nisready', 'readyok')

    def ask(self, text, until):
        self.p.stdin.write(text + '\n')
        self.p.stdin.flush()
        last = ''
        for line in self.p.stdout:
            if line.startswith(until):
                return last
            last = line
        raise SystemExit(f'engine ended at {text!r}')

    def search(self, fen, nodes):
        """Nodes searched, and the seconds from the command to the move."""
        self.ask(f'position fen {fen}\nisready', 'readyok')
        start = time.perf_counter()
        last = self.ask(f'go nodes {nodes}', 'bestmove')
        return int(re.search(r' nodes (\d+)', last)[1]), time.perf_counter() - start

    def quit(self):
        self.p.stdin.write('quit\n')
        self.p.stdin.close()
        self.p.wait(30)


def emulator(work):
    name = Path(work) / 'sde.tar.xz'
    sh('curl', '-fsSL', '--retry', '3', '-o', name, SDE[0])
    assert hashlib.sha256(name.read_bytes()).hexdigest() == SDE[1]
    sh('7z', 'x', name, f'-o{work}')
    sh('7z', 'x', Path(work) / 'sde.tar', f'-o{work}/sde')
    return next(Path(work, 'sde').rglob('sde.exe'))


def build(args):
    out = Path('builds').resolve()
    out.mkdir(exist_ok=True)
    work = Path(tempfile.mkdtemp())
    os.chdir(ROOT)
    sh('rustup', 'component', 'add', 'llvm-tools')
    sysroot = subprocess.check_output(['rustc', '--print', 'sysroot'], text=True).strip()
    profdata = Path(sysroot, 'lib/rustlib', TARGET, 'bin', 'llvm-profdata' + '.exe' * WINDOWS)
    exe = 'MoruMori-1' + '.exe' * WINDOWS

    def cargo(name, flags):
        env = os.environ | {'RUSTFLAGS': f'{V3} {flags}'.strip()}
        if '-Z' in flags:
            env['RUSTC_BOOTSTRAP'] = '1'
        start = time.time()
        p = subprocess.run(['cargo', 'build', '--release', '--locked', '--target', TARGET, '--target-dir', work / name],
                           env=env, capture_output=True, text=True, encoding='utf-8')
        print(f'{name}: {time.time() - start:.0f} s', *p.stderr.splitlines()[-6 if p.returncode == 0 else -60:], sep='\n  ', flush=True)
        p.check_returncode()
        return work / name / TARGET / 'release' / exe

    names = args.recipes.split(',')
    profiles = {}
    vnni = has_vnni()
    sde = emulator(work) if WINDOWS else None
    print('builder:', processor(), 'AVX-VNNI' if vnni else 'no AVX-VNNI', flush=True)

    wanted = {RECIPES[n][0] for n in names} - {None}
    if wanted:
        raw = work / 'raw'
        gen = cargo('gen', f'-C profile-generate={raw}')
        kinds = {'vnni' if vnni else 'plain': []}
        if WINDOWS:
            kinds['plain' if vnni else 'vnni'] = [sde, '-hsw' if vnni else '-adl', '--']
        for kind, prefix in kinds.items():
            def env(what):
                return os.environ | {'LLVM_PROFILE_FILE': str(raw / f'{kind}-{what}' / '%m.profraw')}
            start = time.time()
            for depth in (13, 15):
                sh(*prefix, gen, 'bench', depth, env=env('bench'), stdout=subprocess.DEVNULL)
            print(f'{kind}: bench took {time.time() - start:.0f} s', flush=True)
            if 'games' in wanted:
                e = Engine([str(x) for x in [*prefix, gen]], 256, env=env('games'))
                for fen in PROFILE_POSITIONS:
                    e.search(fen, 200_000 if prefix else 3_000_000)
                e.quit()
                print(f'{kind}: with games {time.time() - start:.0f} s', flush=True)
        merge = {k: [raw / f'{k}-bench'] for k in kinds}
        merge['both'] = [raw / f'{k}-bench' for k in kinds]
        merge['games'] = [raw / f'{k}-games' for k in kinds]
        for name in wanted & set(merge):
            profiles[name] = work / f'{name}.profdata'
            sh(profdata, 'merge', '-o', profiles[name], *merge[name])

    def one(name):
        profile, flags = RECIPES[name]
        if profile and profile not in profiles:
            return  # on Linux: a kind of processor this one is not
        built = cargo(name, flags + (f' -C profile-use={profiles[profile]}' if profile else ''))
        shutil.copy(built, out / (name + ('.exe' if WINDOWS else '.linux')))
    with ThreadPoolExecutor(3) as pool:
        list(pool.map(one, names))


def measure(args):
    """All builds of a folder in turns, pinned to CPU 2. On Linux Windows files run under Wine."""
    folder = Path(args.folder).resolve()
    if WINDOWS:
        k = ctypes.windll.kernel32
        k.GetCurrentProcess.restype = ctypes.c_void_p
        assert k.SetProcessAffinityMask(ctypes.c_void_p(k.GetCurrentProcess()), ctypes.c_size_t(4))
        k.SetPriorityClass(ctypes.c_void_p(k.GetCurrentProcess()), 0x80)
        builds = {p.stem: ([str(p)], {}) for p in sorted(folder.glob('*.exe'))}
    else:
        os.sched_setaffinity(0, {2})
        builds = {f'{p.stem}-wine': (['wine', str(p)], {}) for p in sorted(folder.glob('*.exe'))}
        for p in sorted(folder.glob('*.linux')):
            p.chmod(0o755)
            builds[f'{p.stem}-linux'] = ([str(p)], {})
            if p.stem == 'both':
                # PR_SET_THP_DISABLE: 4 KB pages, as on Windows.
                small = lambda: ctypes.CDLL(None).prctl(41, 1, 0, 0, 0)
                builds['both-linux-small-pages'] = ([str(p)], {'preexec_fn': small})
    result = {'processor': processor(), 'system': sys.platform, 'bench': {b: [] for b in builds}, 'long': {b: [] for b in builds}, 'nodes': {}}
    print(result['processor'], flush=True)
    for i in range(args.rounds + 1):
        order = list(builds)
        random.Random(i // 2).shuffle(order)
        for name in order[::-1] if i % 2 else order:
            command, kw = builds[name]
            text = subprocess.run([*command, 'bench', '13'], capture_output=True, text=True, check=True, **kw).stdout.split()
            e = Engine(command, 256, stderr=subprocess.DEVNULL, **kw)
            runs = [e.search(POSITIONS[(3 * i + j) % len(POSITIONS)], args.nodes) for j in range(3)]
            e.quit()
            result['nodes'].setdefault(name, []).append([int(text[-4]), *(n for n, _ in runs)])
            if i:  # the first round only warms up
                result['bench'][name].append(int(text[-2]))
                result['long'][name].append(sum(n for n, _ in runs) / sum(t for _, t in runs))
        Path(args.out).write_text(json.dumps(result))
    table([result], args.base if args.base in builds else next(iter(builds)))


def interval(ratios, draws=2000):
    r = random.Random(1)
    m = sorted(statistics.median(r.choices(ratios, k=len(ratios))) for _ in range(draws))
    return statistics.median(ratios), m[draws // 40], m[-1 - draws // 40]


def table(results, base):
    """Speed over that of `base`, round by round: the median over all rounds
    of the machines of a kind, and the interval that holds it 95 times of 100."""
    kinds = {}
    for r in results:
        kinds.setdefault((r['processor'], r['system']), []).append(r)
    for (cpu, system), rs in sorted(kinds.items()):
        print(f'\n{cpu} ({system}), {len(rs)} machine(s); {base}: bench '
              f'{statistics.median(x for r in rs for x in r["bench"][base]) / 1e6:.3f}, long '
              f'{statistics.median(x for r in rs for x in r["long"][base]) / 1e6:.3f} million nodes a second')
        for name in rs[0]['bench']:
            line = f'  {name:24}'
            for what in ('bench', 'long'):
                m, lo, hi = interval([x / y for r in rs for x, y in zip(r[what][name], r[what][base])])
                line += f'  {what} {100 * m - 100:+6.2f}% [{100 * lo - 100:+.2f}, {100 * hi - 100:+.2f}]'
            print(line)
    # One number a machine, so that a machine's own luck counts as chance.
    print(f'\nAll {len(results)} machines, median of each')
    for name in results[0]['bench']:
        line = f'  {name:24}'
        for what in ('bench', 'long'):
            v = [statistics.median(x / y for x, y in zip(r[what][name], r[what][base])) for r in results if name in r[what]]
            e = 2.3 * statistics.stdev(v) / len(v) ** 0.5 if len(v) > 1 else float('nan')
            line += f'  {what} {100 * statistics.mean(v) - 100:+6.2f}% +/- {100 * e:.2f}'
        print(line)
    for r in results:
        same = {json.dumps(v) for n, v in r['nodes'].items() if not n.startswith('published')}
        if len(same) > 1:
            print('NOT THE SAME SEARCH', r['processor'], {n: v[0] for n, v in r['nodes'].items()})
    print('bench', sorted({v[0][0] for r in results for v in r['nodes'].values()}))


def report(args):
    results = [json.loads(f.read_text()) for f in sorted(Path(args.folder).rglob('result*.json'))]
    for system, base in (('win32', args.base), ('linux', args.base + '-linux')):
        if some := [r for r in results if r['system'] == system]:
            table(some, base)


def workflow(args):
    tool = 'python scripts/recipes.py'
    published = f'''
      - run: |
          gh run download {args.published} -R {REPO} -n ccrl-windows-x64-1 -D published
          cd published && 7z x *.zip && mv *.exe ../builds/published.exe
        env:
          GH_TOKEN: ${{{{ github.token }}}}''' if args.published else ''
    checkout = '''- uses: actions/checkout@v4
        with:
          persist-credentials: false'''
    text = f'''name: recipes
on: push
permissions:
  contents: read
  actions: read
defaults:
  run:
    shell: bash
jobs:
  build:
    runs-on: windows-2022
    timeout-minutes: 60
    steps:
      {checkout}
      - run: {tool} build --recipes {args.recipes}{published}
      - uses: actions/upload-artifact@v4
        with:
          name: builds-windows
          path: builds
          retention-days: 3
  windows:
    needs: build
    runs-on: windows-2022
    timeout-minutes: 90
    strategy:
      fail-fast: false
      matrix:
        machine: {list(range(args.machines))}
    steps:
      {checkout}
      - uses: actions/download-artifact@v4
        with:
          name: builds-windows
          path: builds
      - run: {tool} measure builds --rounds {args.rounds} --base {args.base} --out result.json
      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: result-windows-${{{{ matrix.machine }}}}
          path: result.json
          retention-days: 3
'''
    if args.linux:
        text += f'''  linux:
    needs: build
    runs-on: ubuntu-24.04
    timeout-minutes: 90
    strategy:
      fail-fast: false
      matrix:
        machine: {list(range(args.linux))}
    steps:
      {checkout}
      - uses: actions/download-artifact@v4
        with:
          name: builds-windows
          path: builds
      - run: |
          sudo apt-get update -q >/dev/null; sudo apt-get install -qy --no-install-recommends wine wine64 >/dev/null
          {tool} build --recipes both,none
          find builds -name '*.exe' ! -name both.exe ! -name none.exe -delete
          WINEDEBUG=-all wineboot -i; WINEDEBUG=-all {tool} measure builds --rounds {args.rounds} --base both-linux --out result.json
      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: result-linux-${{{{ matrix.machine }}}}
          path: result.json
          retention-days: 3
'''
    return text


def run(args):
    os.chdir(ROOT)
    out = Path(args.folder or 'data/recipes').resolve()
    url = f'https://github.com/{REPO}.git'
    with tempfile.TemporaryDirectory() as d:
        tree = Path(d) / 'tree'
        sh('git', 'worktree', 'add', '-q', '--detach', tree, 'HEAD')
        try:
            shutil.copy(__file__, tree / 'scripts/recipes.py')
            shutil.rmtree(tree / '.github/workflows')
            (tree / '.github/workflows').mkdir()
            (tree / '.github/workflows/recipes.yml').write_text(workflow(args))
            sh('git', '-C', tree, 'add', '-A')
            sh('git', '-C', tree, 'commit', '-qm', 'Recipes against each other (throwaway)')
            sha = subprocess.check_output(['git', '-C', tree, 'rev-parse', 'HEAD'], text=True).strip()
            sh('git', '-C', tree, 'push', '-qf', url, f'HEAD:refs/heads/{args.branch}')
        finally:
            sh('git', 'worktree', 'remove', '--force', tree)
    run_id = ''
    while not run_id:
        time.sleep(5)
        run_id = subprocess.check_output(['gh', 'run', 'list', '-R', REPO, '--commit', sha, '--json', 'databaseId',
                                          '-q', '.[0].databaseId'], text=True).strip()
    print(f'https://github.com/{REPO}/actions/runs/{run_id}', flush=True)
    status = ''
    while status != 'completed':
        time.sleep(30)
        status = subprocess.run(['gh', 'run', 'view', run_id, '-R', REPO, '--json', 'status', '-q', '.status'],
                                capture_output=True, text=True).stdout.strip()
    shutil.rmtree(out, ignore_errors=True)
    sh('gh', 'run', 'download', run_id, '-R', REPO, '-p', 'result-*', '-D', out)
    sh('git', 'push', '-q', url, f':refs/heads/{args.branch}')
    args.folder = out / '.'
    report(args)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('action', choices=['run', 'build', 'measure', 'report', 'workflow'])
    p.add_argument('folder', nargs='?')
    p.add_argument('--recipes', default=','.join(RECIPES))
    p.add_argument('--machines', type=int, default=10)
    p.add_argument('--linux', type=int, default=0)
    p.add_argument('--rounds', type=int, default=30)
    p.add_argument('--nodes', type=int, default=1_000_000, help='of each of the three long searches a round')
    p.add_argument('--base', default='both')
    p.add_argument('--published', help='number of a run of the workflow CCRL package: its AVX2 file joins as "published"')
    p.add_argument('--branch', default=BRANCH)
    p.add_argument('--out', default='result.json')
    args = p.parse_args()
    if args.action == 'workflow':
        print(workflow(args))
        return
    {'run': run, 'build': build, 'measure': measure, 'report': report}[args.action](args)


if __name__ == '__main__':
    main()
