"""Prepare by default. Only `publish` puts the tested ZIPs on the version's GitHub release.

A list wants one build per entry, so the Windows executable has the AVX2 and the
AVX-512 build in it and takes the faster one the processor can run
(scripts/both.py), and so has the one for Linux. That and the file for 64-bit
ARM, which runs on Android phones and on ARM Linux, are left out if a step fails."""
import argparse
import hashlib
import json
import os
import re
import struct
import subprocess
import tempfile
import tomllib
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED

ROOT = Path(__file__).resolve().parents[1]
PROJECT = 'VSHT3/MoruMori-1'
WORKFLOW = 'ccrl.yml'
ARTIFACT = 'ccrl-windows-x64-1'
OUT = ROOT / 'data/ccrl'
MANIFEST = tomllib.loads((ROOT / 'Cargo.toml').read_text())
PACKAGE = MANIFEST['package']
NAME, VERSION = PACKAGE['name'], PACKAGE['version']
# As the engine names itself (src/uci.rs): with the "-1" the CCRL made "MoruMori 1.0.2.7" of 0.2.7.
TITLE = f'MoruMori {VERSION}'
NETWORK = ROOT / 'nets' / f'{NAME}.nnue'
# SHA-256 of the network file, and the node count of `bench 13` (the `Bench:` line
# of the commit being released): every package is checked against both.
NETWORK_SHA256 = '9eb061586246ebbeb9f87bd5fa86757c90544e0207442e55a5183e2837d8f03f'
# The helper threads' network, in the files for PCs if `default` in Cargo.toml names "helper".
# The bench has one thread and never asks it: only the SHA-256 shows that it is damaged.
HELPER = ROOT / 'nets' / f'{NAME}-helper.nnue'
HELPER_SHA256 = 'c363c395bfac5093be91ec657b4db8b9989e706ad39c6082477a897d72f754be'
WITH_HELPER = 'helper' in MANIFEST['features'].get('default', [])
BENCH = 1417921
# The version whose matches the post in `draft` tells of: who writes new figures there changes it.
FIGURES_OF = '0.3.3'

# Name, compiler flags, processors, and the number of runners that try the
# build (which processor a runner has is chance); with 0 it gets no file of its
# own. The first is the one to use when in doubt, and holds those in HALVES:
# x86-64-v3 = AVX2 plus popcnt, lzcnt, bmi1, bmi2, fma, which every AVX2
# processor has. AVX-VNNI is chosen as the engine runs (src/nnue_sparse.rs).
# Whether other flags or another profile are faster: scripts/recipes.py.
V3, V4 = '-C target-cpu=x86-64-v3 -C target-feature=+crt-static', '-C target-cpu=x86-64-v4 -C target-feature=+crt-static'
ANY = 'any processor with AVX2 (Intel from 2013, AMD from 2015)'
BUILDS = {
    'x64': (V3, ANY, 1),
    'avx2': (V3, ANY, 0),
    'avx512': (V4 + ',+avx512vnni,+avx512vbmi,+avx512vbmi2,+avx512bitalg',
               'AMD from Zen 4 (2022), Intel Ice Lake, Tiger Lake, Rocket Lake (2019-2021) and Xeon from 2021', 0),
}
HALVES = ['avx2', 'avx512']
WINDOWS = [build for build, (*_, runners) in BUILDS.items() if runners]
SAFE = 'x64'
# One static file for Android and Linux. The engine asks the processor for dot
# products as it runs (src/nnue_sparse.rs), so it is built for any ARMv8.
ARM, ARM_TARGET = 'arm64', 'aarch64-unknown-linux-musl'
BUILDS[ARM] = ('-C target-cpu=generic', 'Android phones and Linux on 64-bit ARM', 1)
# The Windows file's two builds for Linux, static, so that it runs on any.
LINUX, LINUX_TARGET = 'linux', 'x86_64-unknown-linux-musl'
BUILDS[LINUX] = (V3, f'Linux on {ANY}', 1)
SHIPPED = [*WINDOWS, LINUX, ARM]
UNIX = {ARM: ARM_TARGET, LINUX: LINUX_TARGET}
CREDIT = 'Damián and Alexander (Slovakia)'
FORUM = 'https://kirill-kryukov.com/chess/discussion-board/posting.php?mode=post&f=7'


def stem(build):
    system = {ARM: 'android-linux-arm64', LINUX: 'linux-x64', SAFE: 'windows-x64'}.get(build, f'windows-x64-{build}')
    return f'{NAME}-{VERSION}-{system}'


def exe_name(build):
    return stem(build) + ('' if build in UNIX else '.exe')


ZIP = stem(SAFE) + '.zip'


def run(*args):
    return subprocess.check_output(args, text=True, encoding='utf-8').strip()


def check(condition, message):
    if not condition:
        raise SystemExit(message)


def flags(build):
    """RUSTFLAGS of a build."""
    if build != ARM:
        return BUILDS[build][0]
    # Position independent, as Android's own tools make every executable; rustc
    # links a static one for this target at a fixed address. So the linker that comes
    # with Rust gets the start code for the other kind, which lies beside the
    # C library; the last flag is what rustc asks of other linkers for the
    # Cortex-A53, a processor of many older phones.
    crt = f"{run('rustc', '--print', 'sysroot')}/lib/rustlib/{ARM_TARGET}/lib/self-contained"
    link = ('-pie', '--no-dynamic-linker', '-ztext', '-zmax-page-size=65536', '--fix-cortex-a53-843419')
    return ' '.join([BUILDS[build][0], '-C linker=rust-lld -C link-self-contained=no', f'-L native={crt}',
                     f'-C link-arg={crt}/rcrt1.o', *(f'-C link-arg={a}' for a in link)])


def verify_elf(binary, build):
    """A static executable, for PCs at a fixed address (scripts/both.py), for ARM
    position independent, as Android demands, and for pages of up to 64 KB (phones have 4 or 16)."""
    kind, machine = struct.unpack_from('<HH', binary, 16)
    check(binary[:6] == b'\x7fELF\x02\x01' and machine == {ARM: 183, LINUX: 62}[build], 'Another kind of executable')
    check(kind == {ARM: 3, LINUX: 2}[build], 'Position independent or not, the wrong way round')
    offset, (size, count) = struct.unpack_from('<Q', binary, 32)[0], struct.unpack_from('<HH', binary, 54)
    for at in range(offset, offset + size * count, size):
        kind, _, start, address, _, length, _, align = struct.unpack_from('<IIQQQQQQ', binary, at)
        check(kind != 3, 'Wants a dynamic linker')
        check(kind != 1 or align >= (65536 if build == ARM else 4096) and (address - start) % align == 0, 'Not aligned for the pages')
        if kind == 2:
            tags = [struct.unpack_from('<q', binary, i)[0] for i in range(start, start + length, 16)]
            check(1 not in tags[:tags.index(0)], 'Wants a shared library')


def verify_binary(binary, build):
    networks = [(NETWORK, NETWORK_SHA256, 1)]
    if WITH_HELPER:
        networks.append((HELPER, HELPER_SHA256, int(build != ARM)))
    for file, digest, wanted in networks:
        network = file.read_bytes()
        check(hashlib.sha256(network).hexdigest() == digest,
              f'{file.name} is damaged or another network: if it is meant to be, update its SHA-256 (and BENCH)')
        held = binary.count(network)
        check(held == wanted, f'{file.name} is in the program {held} times, not {wanted}')
    if build in UNIX:
        verify_elf(binary, build)
        return
    check(binary[:2] == b'MZ', 'Not a Windows executable')
    pe = int.from_bytes(binary[60:64], 'little')
    check(binary[pe:pe+6] == b'PE\x00\x00\x64\x86', 'Expected Windows x86-64')


def smoke(executable):
    # Run away from the repository so the test cannot rely on a sidecar network.
    commands = '''uci
setoption name Threads value 1
setoption name Hash value 256
isready
ucinewgame
position startpos
eval
go wtime 5000 btime 5000 movestogo 40 depth 6
wait
position startpos moves e2e4
go wtime 5000 btime 5000 movestogo 1 depth 6
wait
quit
'''
    with tempfile.TemporaryDirectory() as work:
        env = os.environ.copy()
        env.pop('MORUMORI_NET', None)
        result = subprocess.run([executable], cwd=work, input=commands, capture_output=True,
                                env=env, encoding='utf-8', timeout=30, check=True)
    output = result.stdout
    print(output)
    for line in (f'id name {TITLE}', f'id author {CREDIT}', 'uciok', 'readyok'):
        check(line in output.splitlines(), f'Missing UCI response: {line}')
    check(re.search(r'network evaluation: -?\d+ cp', output), 'No embedded evaluation')
    check(len(re.findall(r'^bestmove [a-h][1-8][a-h][1-8]( ponder [a-h][1-8][a-h][1-8])?$', output, re.M)) == 2,
          'Expected two UCI moves')
    # Who builds on a Windows account that may lock pages hears of that, and it is no fault.
    faults = [line for line in output.splitlines() if 'info string' in line and not line.endswith('MB in large pages')]
    check(not result.stderr and not faults, result.stderr or output)


def runs_here(executable, sde=None):
    """Whether this processor has what the build needs, or, given Intel's SDE,
    a Nehalem of 2008. One that lacks it must get a refusal: one line on the
    error output, no UCI answer, exit code 1."""
    result = subprocess.run([*([sde, '-nhm', '--'] if sde else []), executable], input='uci\nquit\n', capture_output=True, encoding='utf-8', timeout=120)
    if result.returncode == 0:
        check('uciok' in result.stdout.splitlines(), result.stdout + result.stderr)
        return True
    lines = result.stderr.splitlines()
    print(result.returncode, result.stdout, *lines, sep='\n')
    check(result.returncode == 1 and not result.stdout and len(lines) == 1 and 'cannot run here' in lines[0],
          'Neither ran nor refused politely')
    return False


def bench(*command):
    line = run(*command, 'bench', '13').splitlines()[-1]
    check(line.split()[0] == str(BENCH), f'{line}, expected {BENCH} nodes')
    return int(line.split()[2])


def game(*command, threads=2):
    """What the bench does not reach: two threads, a new hash table, several
    lines, pondering, Chess960, two games in a row. An instruction the processor
    lacks ends the program in the middle, and the answers are not complete. Only
    the files for PCs come here, and their second thread has a network of its own."""
    commands = 'uci\n'
    for options, start in (({'Threads': threads, 'Hash': 64, 'MultiPV': 3, 'UCI_ShowWDL': 'true'}, 'startpos moves e2e4 e7e5'),
                           ({'Threads': 1, 'Hash': 8, 'MultiPV': 1, 'Ponder': 'true'}, 'fen 8/5pk1/6p1/1p1Rp2p/1P2P2P/2r3P1/5PK1/8 w - - 0 40'),
                           ({'Threads': threads, 'UCI_Chess960': 'true'}, 'fen bqnrkrnb/pppppppp/8/8/8/8/PPPPPPPP/BQNRKRNB w FDfd - 0 1')):
        commands += ''.join(f'setoption name {name} value {value}\n' for name, value in options.items())
        commands += f'ucinewgame\nisready\nposition {start}\n'
        for go in ('go depth 10', 'go wtime 20000 btime 20000 winc 200 binc 200', 'go ponder wtime 20000 btime 20000\nponderhit'):
            commands += f'{go}\nwait\n'
    result = subprocess.run([*command], input=commands + 'quit\n', capture_output=True, encoding='utf-8', timeout=900)
    answers = len(re.findall(r'^bestmove [a-h][1-8]', result.stdout, re.M))
    check(result.returncode == 0 and answers == 9 and not result.stderr,
          f'{command[-1]}: exit {result.returncode}, {answers} of 9 moves, {result.stderr or result.stdout[-500:]}')
    if WITH_HELPER and threads > 1:
        check('asks a second network' in result.stdout and 'refused' not in result.stdout,
              f'{command[-1]}: the helper threads have no network of their own')


def halves(executable, sde):
    """The bench and a few searches on an emulated Haswell and an Ice Lake, and
    that only the second one ran AVX-512."""
    for chip, wide in (('hsw', False), ('icl', True)):
        with tempfile.TemporaryDirectory() as tmp:
            log = Path(tmp) / 'mix'
            print(chip, bench(sde, f'-{chip}', '--', executable), 'nps')
            # On Linux the emulator crashes in itself when a thread nobody waits
            # for ends in a static program with musl (ten lines of Rust show
            # it). There the helpers play on the runner's own processor.
            game(sde, f'-{chip}', '--', executable, threads=2 if os.name == 'nt' else 1)
            run(sde, f'-{chip}', '-mix', '-omix', str(log), '--', executable, 'bench', '1')
            used = 'AVX512_VNNI_512' in log.read_text()
            check(used == wide, f'{chip}: AVX-512 used: {used}')
    game(executable)


def phones(executable):
    """The bench on an emulated old phone processor (Cortex-A53) and a newer one
    (A76), and that only the second one used dot products."""
    for cpu, dots in (('cortex-a53', False), ('cortex-a76', True)):
        qemu = ['qemu-aarch64', '-cpu', cpu]
        print(cpu, bench(*qemu, executable), 'nps')
        with tempfile.TemporaryDirectory() as tmp:
            log = Path(tmp) / 'code'
            run(*qemu, '-d', 'in_asm', '-D', str(log), executable, 'bench', '1')
            # The log has the code as bytes, four to an instruction: look for SDOT's.
            used = bool(re.search(r'^OBJD-T: (?:[0-9a-f]{8})*?[0-9a-f]{2}9[4-7][89][0-9a-f]4e', log.read_text(), re.M))
            check(used == dots, f'{cpu}: dot products used: {used}')


def speed(folder, rounds):
    """Speed of every build in the ZIPs under `folder` that runs here against the safe one, in turns."""
    for file in sorted(Path(folder).rglob('*.zip')):
        with ZipFile(file) as archive:
            archive.extractall(folder)
    found = {b: exe for b in WINDOWS for exe in [Path(folder).resolve() / (stem(b) + '.exe')]
             if exe.exists() and runs_here(exe)}
    nps = {b: [] for b in found}
    for i in range(int(rounds) + 1):
        order = list(found) if i % 2 else list(found)[::-1]
        for b in order:
            n = bench(found[b])
            if i:  # the first round only warms up
                nps[b].append(n)
    for b, values in nps.items():
        ratios = sorted(x / y for x, y in zip(values, nps[SAFE]))
        print(f'SPEED {b}: {sorted(values)[len(values) // 2]} nps, x{ratios[len(ratios) // 2]:.3f} of {SAFE} '
              f'(middle half {ratios[len(ratios) // 4]:.3f} to {ratios[-1 - len(ratios) // 4]:.3f}, {len(ratios)} rounds)')


def package(build):
    target, suffix = (UNIX[build], '') if build in UNIX else ('x86_64-pc-windows-msvc', '.exe')
    executable = ROOT / 'target' / target / 'release' / (NAME + suffix)
    binary = executable.read_bytes()
    verify_binary(binary, build)
    smoke(executable)
    print(bench(executable), 'nps')
    exe = exe_name(build)
    doubt = '' if build == SAFE else f'If it says that it cannot run, or when in doubt, use {stem(SAFE)}.exe.\n'
    what = f'Windows x64: for {BUILDS[build][1]}.\n{doubt}'
    how = f'Extract the ZIP and select {exe} in your chess GUI.'
    if build == ARM:
        what = f'One file for {BUILDS[ARM][1]}. It needs no other files.\n'
        how = f'''Extract the ZIP. Android: copy {exe} where your chess app
looks for engines (DroidFish: the folder DroidFish/uci) and choose it there.
Linux and Termux: chmod +x {exe}, then use it in your chess GUI.'''
    if build == LINUX:
        what = f'One file for {BUILDS[LINUX][1]}. It needs no other files.\n'
        how = f'Extract the ZIP, chmod +x {exe}, then use it in your chess GUI.'
    instructions = f'''{TITLE} — {CREDIT}
{what}UCI engine, not a standalone board.
{how}
The neural networks are embedded. No other downloads or opening book required.
Use Threads=1, Hash={'16 MB or more' if build == ARM else '256 MB'}, pondering off, EvalFile=<built-in>.
Free software under the GNU GPL, version 3 or later (LICENSE.txt). Source code: https://github.com/{PROJECT}/tree/v{VERSION}
AI-assisted development. Our own engine; many ideas come from other open-source engines (README). Weights trained only on our self-play.
'''
    OUT.mkdir(parents=True, exist_ok=True)
    with ZipFile(OUT / (stem(build) + '.zip'), 'w', compression=ZIP_DEFLATED) as archive:
        archive.write(executable, exe)
        archive.writestr('README.txt', instructions)
        archive.write(ROOT / 'LICENSE', 'LICENSE.txt')


def get_package(sha):
    runs = json.loads(run('gh', 'run', 'list', '-R', PROJECT, '-w', WORKFLOW,
                          '--commit', sha, '--branch', 'main', '--status', 'success',
                          '--json', 'databaseId', '--limit', '1'))
    run_id = None
    if runs:
        candidate = str(runs[0]['databaseId'])
        artifacts = json.loads(run('gh', 'api', f'repos/{PROJECT}/actions/runs/{candidate}/artifacts'))
        if any(a['name'] == ARTIFACT and not a['expired'] for a in artifacts['artifacts']):
            run_id = candidate
    if not run_id:
        dispatched = run('gh', 'workflow', 'run', WORKFLOW, '-R', PROJECT, '--ref', 'main')
        print(dispatched, flush=True)
        match = re.search(r'/actions/runs/(\d+)', dispatched)
        check(match, 'No run URL returned. Use current GitHub CLI and rerun after the build completes.')
        run_id = match[1]
        subprocess.run(['gh', 'run', 'watch', run_id, '-R', PROJECT, '--compact', '--exit-status'], check=True)
    actual = run('gh', 'run', 'view', run_id, '-R', PROJECT, '--json', 'headSha', '-q', '.headSha')
    check(actual == sha, 'main changed during preparation. Pull and prepare again.')
    OUT.mkdir(parents=True, exist_ok=True)
    digests = {}
    for build in SHIPPED:
        name = stem(build) + '.zip'
        (OUT / name).unlink(missing_ok=True)
        with tempfile.TemporaryDirectory(dir=OUT) as tmp:
            # Several runners may have tested the same build: any will do.
            subprocess.run(['gh', 'run', 'download', run_id, '-R', PROJECT, '-p', f'ccrl-*-{build}-[0-9]',
                            '-D', tmp], capture_output=build != SAFE)
            assets = sorted(Path(tmp).rglob(name))
            if not assets:
                check(build != SAFE, 'The run has no Windows package')
                print(f'{build}: left out, no runner of this build had what it needs and passed')
                continue
            with ZipFile(assets[0]) as archive:
                exe = exe_name(build)
                check(sorted(archive.namelist()) == sorted([exe, 'README.txt', 'LICENSE.txt']), 'Unexpected ZIP contents')
                verify_binary(archive.read(exe), build)
                check(archive.testzip() is None, 'Corrupt ZIP')
            assets[0].replace(OUT / name)
        digests[build] = hashlib.sha256((OUT / name).read_bytes()).hexdigest()
        print(f'{build}: {name}, SHA-256 {digests[build]}')
    print(f'Build: https://github.com/{PROJECT}/actions/runs/{run_id}')
    return digests


def draft(digest):
    complete()
    url = f'https://github.com/{PROJECT}/releases/download/v{VERSION}/{ZIP}'
    subject = f'{TITLE} — CCRL 40/15 and Blitz testing request'
    body = f'''Hi, we’re Damián and Alexander, both from Slovakia. Could you test {TITLE} for CCRL 40/15 and Blitz?

Engine: {TITLE}, UCI, written from scratch in Rust. Open source (GPL-3.0): https://github.com/{PROJECT}
Authors: Damián and Alexander (Slovakia). AI-assisted: we wrote it with AI coding assistance.
Credit: many search and network ideas come from other open-source engines, among them Stockfish, Reckless, Obsidian, Alexandria, PlentyChess, Viridithas, Stormphrax, Pawnocchio, Berserk, Caissa and Triumviratus. No code or weights from them; two old search rules that lie close to Stockfish's are named in HISTORY.md. The embedded neural networks (three{', and three more for searches with several threads' if WITH_HELPER else ''}) were trained only on games our own engine played against itself, with no third-party weights, no evaluations from other engines and no game databases (a larger network of our own, trained on the same self-play, served as their teacher).

Estimated strength: our own estimate for {TITLE} is about 3,762 ± 8 on the Blitz scale and 3,616 ± 8 on 40/15, one thread, from 2,520 games at 60+0.6 (64 MB hash, our openings) against PlentyChess 8.0.0, Reckless 0.9.0, Viridithas 20.0.0, Obsidian 16.0 and Stormphrax 8.0.0: 405 wins, 378 losses, 1,737 draws. 0.3.2 had 3,752 ± 11 and 3,607 ± 11 against the same five. They put 0.2.7 at 3,444 on 40/15; your list had it at 3,527 ± 35 on 24 December.

Against 0.3.2 it scored +22 ± 7 Elo in 1,950 games at 60+0.6 (468 wins, 344 losses, 1,138 draws); 0.3.2 had scored +29 ± 6 against 0.3.1 in a similar match, and +15 ± 8 of that showed against other engines. Each search thread has three networks: one for 22 or more men on the board, and for fewer men one with a queen on the board and one without; that scored +12 ± 7 against the same engine with the two of 0.3.2. The first also sees who may still castle. It keeps one and a half increments (one second without an increment) in hand for a slow moment.

Windows x64 download (one file for every processor with AVX2; on many newer ones it uses AVX-512): {url}
SHA-256: {digest}

Extract the ZIP and load the .exe in a UCI GUI. The networks are embedded; no external files, opening book or tablebases are used. UCI options: Hash, Threads, Move Overhead, MultiPV, Ponder, Clear Hash, UCI_ShowWDL, UCI_Chess960, EvalFile{' and HelperFile, a second network that only searches with several threads use (leave both built-in)' if WITH_HELPER else ' (leave it built-in)'}, NodeTime (for our own tests, leave it at 0). Defaults: 1 thread, 256 MB hash, ponder off.

The engine now calls itself {TITLE}. Version 0.2.7 still said “MoruMori-1 0.2.7”, which became “MoruMori 1.0.2.7” on your 40/15 list. Could you please list the new one as {TITLE} and keep the two together? Thank you for all the games of 0.2.7.

Thanks for your time!
Damián and Alexander'''
    (OUT / 'subject.txt').write_text(subject, encoding='utf-8')
    (OUT / 'post.txt').write_text(body, encoding='utf-8')
    print(subject, body, sep='\n\n')
    return url


def publish(digests, url):
    tag, digest = 'v' + VERSION, digests[SAFE]
    others = ''.join(f'\n- {stem(b)}.zip: for {BUILDS[b][1]}. SHA-256: {d}' for b, d in digests.items() if b != SAFE)
    others = others and f'\n\nThe same engine for other systems:{others}'
    releases = json.loads(run('gh', 'release', 'list', '-R', PROJECT, '--json', 'tagName', '--limit', '100'))
    if not any(r['tagName'] == tag for r in releases):
        run('gh', 'release', 'create', tag, '-R', PROJECT, '--verify-tag', '--title', TITLE,
            '--notes', f'{CREDIT}. {ZIP}: Windows x64 UCI engine with embedded networks, for processors with AVX2 or AVX-512. SHA-256: {digest}{others}')
    assets = json.loads(run('gh', 'release', 'view', tag, '-R', PROJECT, '--json', 'assets'))['assets']
    there = {asset['name'] for asset in assets}
    missing = [str(OUT / name) for name in (stem(b) + '.zip' for b in digests) if name not in there]
    if missing:
        run('gh', 'release', 'upload', tag, *missing, '-R', PROJECT)
    with tempfile.TemporaryDirectory() as tmp:
        public = Path(tmp) / ZIP
        run('curl', '-fsSL', '--max-time', '60', '-o', str(public), url)
        check(hashlib.sha256(public.read_bytes()).hexdigest() == digest,
              'Public asset differs. Do not post or overwrite it; review the version.')
    print(f'Public ZIP verified. Submit subject.txt and post.txt at {FORUM}')


def complete():
    """Refuse while a text still has a hole: a name in capitals (digits may follow)
    between double square brackets, or a name in brackets behind TODO, stands for a
    number we do not have yet. The figures of another version are no better than none."""
    check(FIGURES_OF == VERSION, f'The strength figures in the post are those of {FIGURES_OF}, not of {VERSION}: '
                                 'write the new ones in `draft` (scripts/ccrl.py) and change FIGURES_OF')
    holes = subprocess.run(['git', 'grep', '-InoE', r'\[\[[A-Z][A-Z0-9]*\]\]|TODO\([a-z-]+\)'], cwd=ROOT, capture_output=True, text=True, encoding='utf-8')
    # git says 1 when it found none; with 0 or a fault of its own nothing goes out.
    check(holes.returncode == 1, f'Not ready, numbers are still missing:\n{holes.stdout or holes.stderr}'.rstrip())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    # The workflow's own steps: plan, flags BUILD, runs EXE [SDE], halves EXE SDE, phones EXE,
    # package BUILD, speed FOLDER ROUNDS.
    parser.add_argument('action', nargs='?', default='prepare',
                        choices=['prepare', 'publish', 'plan', 'flags', 'runs', 'halves', 'phones', 'package', 'speed'])
    parser.add_argument('values', nargs='*')
    args = parser.parse_args()
    os.chdir(ROOT)
    if args.action == 'plan':
        print(json.dumps([{'build': b, 'try': i + 1} for b in WINDOWS for i in range(BUILDS[b][2])]))
        return
    if args.action == 'flags':
        print(flags(*args.values))
        return
    if args.action == 'runs':
        # Used as a condition: 0 it runs, 3 it refused as it should, 1 a fault.
        raise SystemExit(0 if runs_here(*args.values) else 3)
    if args.action in ('halves', 'phones', 'package', 'speed'):
        {'halves': halves, 'phones': phones, 'package': package, 'speed': speed}[args.action](*args.values)
        return
    complete()  # before the builds, and `draft` asks once more
    sha = run('git', 'rev-parse', 'HEAD')
    check(not run('git', 'status', '--porcelain', '--untracked-files=no'), 'Use a clean checkout.')
    check(sha == run('gh', 'api', f'repos/{PROJECT}/commits/main', '-q', '.sha'), 'Pull main first.')
    digests = get_package(sha)
    url = draft(digests[SAFE])
    if args.action == 'publish':
        publish(digests, url)
    else:
        print('Preview only. The proposed public link is not live. Files:', OUT)


if __name__ == '__main__':
    main()
