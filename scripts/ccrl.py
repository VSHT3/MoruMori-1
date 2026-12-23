"""Prepare by default. Only `publish` puts the tested ZIP in the public releases repository."""
import argparse
import hashlib
import json
import os
import re
import subprocess
import tempfile
import tomllib
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED

ROOT = Path(__file__).resolve().parents[1]
PROJECT = 'VSHT3/MoruMori-1'
WORKFLOW = 'ccrl.yml'
ARTIFACT = 'ccrl-windows-avx2'
OUT = ROOT / 'data/ccrl'
PACKAGE = tomllib.loads((ROOT / 'Cargo.toml').read_text())['package']
NAME, VERSION = PACKAGE['name'], PACKAGE['version']
TITLE = f'{NAME} {VERSION}'
STEM = f'{NAME}-{VERSION}-windows-x64-avx2'
EXE = STEM + '.exe'
ZIP = STEM + '.zip'
NETWORK = ROOT / 'nets' / f'{NAME}.nnue'
CREDIT = 'Damián and Alex (Slovakia)'
DESCRIPTION = 'Official MoruMori-1 Windows binaries for chess engine testing'
FORUM = 'https://kirill-kryukov.com/chess/discussion-board/posting.php?mode=post&f=7'


def run(*args):
    return subprocess.check_output(args, text=True, encoding='utf-8').strip()


def check(condition, message):
    if not condition:
        raise SystemExit(message)


def verify_binary(binary):
    check(binary[:2] == b'MZ', 'Not a Windows executable')
    pe = int.from_bytes(binary[60:64], 'little')
    check(binary[pe:pe+6] == b'PE\x00\x00\x64\x86', 'Expected Windows x86-64')
    check(NETWORK.read_bytes() in binary, 'The checked-in network is not embedded')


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
    check(len(re.findall(r'^bestmove [a-h][1-8][a-h][1-8]$', output, re.M)) == 2,
          'Expected two UCI moves')
    check(not result.stderr and 'info string' not in output, result.stderr or output)


def package():
    executable = ROOT / 'target/x86_64-pc-windows-msvc/release' / f'{NAME}.exe'
    binary = executable.read_bytes()
    verify_binary(binary)
    smoke(executable)
    bench = run(executable, 'bench', '13').splitlines()[-1]
    print(bench)
    instructions = f'''{TITLE} — {CREDIT}
Windows x64 with AVX2. UCI engine, not a standalone board.
Extract the ZIP and select {EXE} in your chess GUI.
The neural network is embedded. No other downloads or opening book required.
Use Threads=1, Hash=256 MB, pondering off, EvalFile=<built-in>.
Remove any MORUMORI_NET environment override before starting.
AI-assisted development. Original engine and weights trained only on our self-play.
'''
    OUT.mkdir(parents=True, exist_ok=True)
    with ZipFile(OUT / ZIP, 'w', compression=ZIP_DEFLATED) as archive:
        archive.write(executable, EXE)
        archive.writestr('README.txt', instructions)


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
    with tempfile.TemporaryDirectory(dir=OUT) as tmp:
        run('gh', 'run', 'download', run_id, '-R', PROJECT, '-n', ARTIFACT, '-D', tmp)
        asset = Path(tmp) / ZIP
        with ZipFile(asset) as archive:
            check(sorted(archive.namelist()) == sorted([EXE, 'README.txt']), 'Unexpected ZIP contents')
            verify_binary(archive.read(EXE))
            check(archive.testzip() is None, 'Corrupt ZIP')
        asset.replace(OUT / ZIP)
    print(f'Build: https://github.com/{PROJECT}/actions/runs/{run_id}')
    return hashlib.sha256((OUT / ZIP).read_bytes()).hexdigest()


def draft(repo, digest):
    url = f'https://github.com/{repo}/releases/download/v{VERSION}/{ZIP}'
    subject = f'{TITLE} — CCRL 40/15 and Blitz testing request'
    body = f'''Hi, we’re Damián and Alex, both from Slovakia. Could you test {TITLE} for CCRL 40/15 and Blitz?

Engine: {TITLE}, UCI, written from scratch in Rust. Open source (GPL-3.0): https://github.com/{PROJECT}
Authors: Damián and Alex (Slovakia). AI-assisted: we wrote it with AI coding assistance.
Credit: no code or weights from other engines. The embedded neural network was trained only on games our own engine played against itself, with no third-party weights, no evaluations from other engines and no game databases (a larger network of our own, trained on the same self-play, served as its teacher).

Estimated strength: about 3,710 on the Blitz scale and 3,560 on 40/15 (± 10), one thread, from our own 1,800 games of a release candidate (the same search with an earlier network) at 60+0.6 (64 MB hash, our own openings) against PlentyChess 8.0.0, Reckless 0.9.0, Viridithas 20.0.0, Obsidian 16.0 and Stormphrax 8.0.0 at full strength; 0.2.9 came out 39 points lower on the same openings in the same run. Against these five our versions read about 50 points lower than against older engines rated 3,630-3,690. This is a local estimate, not a CCRL rating.

Windows x64 AVX2 download: {url}
SHA-256: {digest}

Extract the ZIP and load the .exe in a UCI GUI. The network is embedded; no external files, opening book or tablebases are used. UCI options: Hash, Threads, Move Overhead, EvalFile (leave it built-in), NodeTime (for our own tests, leave it at 0). Defaults: 1 thread, 256 MB hash; pondering is not supported.

Thanks for your time!
Damián and Alex'''
    (OUT / 'subject.txt').write_text(subject, encoding='utf-8')
    (OUT / 'post.txt').write_text(body, encoding='utf-8')
    print(subject, body, sep='\n\n')
    return url


def publish(repo, digest, url):
    # Never use the source repo, upload a checkout, or change any repo's visibility.
    existing = subprocess.run(['gh', 'repo', 'view', repo, '--json', 'description,visibility'],
                              capture_output=True, text=True)
    if existing.returncode:
        run('gh', 'repo', 'create', repo, '--public', '--add-readme', '--description', DESCRIPTION)
    else:
        info = json.loads(existing.stdout)
        check(info['visibility'] == 'PUBLIC' and info['description'] == DESCRIPTION,
              'Destination is not the dedicated public binaries repository.')
    tag = 'v' + VERSION
    releases = json.loads(run('gh', 'release', 'list', '-R', repo, '--json', 'tagName', '--limit', '100'))
    if not any(r['tagName'] == tag for r in releases):
        run('gh', 'release', 'create', tag, str(OUT / ZIP), '-R', repo, '--title', TITLE,
            '--notes', f'{CREDIT}. Windows x64 AVX2 UCI engine with embedded network. SHA-256: {digest}')
    with tempfile.TemporaryDirectory() as tmp:
        public = Path(tmp) / ZIP
        run('curl', '-fsSL', '--max-time', '60', '-o', str(public), url)
        check(hashlib.sha256(public.read_bytes()).hexdigest() == digest,
              'Public asset differs. Do not post or overwrite it; review the version.')
    print(f'Public ZIP verified. Submit subject.txt and post.txt at {FORUM}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', nargs='?', choices=['package', 'prepare', 'publish'], default='prepare')
    args = parser.parse_args()
    os.chdir(ROOT)
    if args.action == 'package':
        package()
        return
    sha = run('git', 'rev-parse', 'HEAD')
    check(not run('git', 'status', '--porcelain', '--untracked-files=no'), 'Use a clean checkout.')
    check(sha == run('gh', 'api', f'repos/{PROJECT}/commits/main', '-q', '.sha'), 'Pull main first.')
    owner = run('gh', 'api', 'user', '-q', '.login')
    repo = f'{owner}/MoruMori-1-releases'
    digest = get_package(sha)
    url = draft(repo, digest)
    if args.action == 'publish':
        publish(repo, digest, url)
    else:
        print('Preview only. The proposed public link is not live. Files:', OUT)


if __name__ == '__main__':
    main()
