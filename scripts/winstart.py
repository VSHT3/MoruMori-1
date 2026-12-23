"""Start-up of the Windows executables: odd paths, wrong processors, a hash larger than the memory."""
import ctypes, os, shutil, subprocess, sys, time
from pathlib import Path

exes, sde, net = map(Path, sys.argv[1:])
sde = next(sde.rglob('sde.exe')).resolve()
print(subprocess.check_output(['powershell', '-Command', '(Get-CimInstance Win32_Processor).Name; (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory/1GB; "code page"; (Get-Culture).TextInfo.ANSICodePage'], text=True))


def talk(cmd, lines, timeout=120, cwd=None):
    data = b''.join((l if isinstance(l, bytes) else l.encode()) + b'\r\n' for l in lines)
    t = time.time()
    try:
        r = subprocess.run([str(c) for c in cmd], input=data, capture_output=True, timeout=timeout, cwd=cwd)
        out, err, code = r.stdout, r.stderr, r.returncode
    except subprocess.TimeoutExpired as e:
        out, err, code = e.stdout or b'', e.stderr or b'', 'TIMEOUT'
    out, err = out.decode('utf8', 'replace').splitlines(), err.decode('utf8', 'replace').splitlines()
    keep = [l for l in out if l.startswith(('info string', 'bestmove', 'readyok', 'uciok', 'id name'))]
    print(f'    exit {code if code == "TIMEOUT" else hex(code & 0xffffffff)} after {time.time() - t:.1f} s; out {keep}; err {err[:3]}', flush=True)
    return code, out, err


GO = ['position startpos', 'go depth 6', 'wait']
for exe in sorted(exes.resolve().rglob('*.exe')):
    print('==', exe.name, exe.stat().st_size)
    print('  processors:')
    runs = {}
    for name, flag in (('this one', None), ('Nehalem', '-nhm'), ('Haswell', '-hsw'), ('Skylake-X', '-skx'), ('Ice Lake', '-icl'), ('Zen 4-like SPR', '-spr')):
        print('   ', name)
        code, out, err = talk(([sde, flag, '--'] if flag else []) + [exe], ['uci', 'isready', 'position startpos', 'go depth 2', 'wait', 'quit'])
        runs[name] = code == 0
    if not runs['this one']:
        print('  this runner cannot run it: the rest is left out')
        continue
    folder = Path(os.environ['RUNNER_TEMP']) / 'Schach Übung žltý kôň'
    folder.mkdir(exist_ok=True)
    there = folder / ('Motor ä ' + exe.name)
    shutil.copy(exe, there)
    shutil.copy(net, folder / 'síeť é.nnue')
    print('  from a folder with spaces and umlauts, as the working directory too')
    talk([there], ['uci', 'isready', *GO, 'quit'], cwd=folder)
    print('  EvalFile there, UTF-8')
    talk([there], [f'setoption name EvalFile value {folder / "síeť é.nnue"}', 'isready', *GO, 'quit'])
    print('  EvalFile there, relative')
    talk([there], ['setoption name EvalFile value síeť é.nnue', 'isready', *GO, 'quit'], cwd=folder)
    print('  EvalFile in code page 1252')
    talk([there], ['setoption name EvalFile value C:\\Übung\\é.nnue'.encode('cp1252'), 'isready', *GO, 'quit'])
    print('  started by double click: no input at all, then closed')
    talk([there], [], timeout=20)
    for mb in (1024, 12000, 20000, 65536, 1048576, 99999999):
        print('  Hash', mb)
        talk([there], [f'setoption name Hash value {mb}', 'isready', *GO, 'quit'])
    print('  Hash 4096, then Threads 4, then a new game')
    talk([there], ['setoption name Hash value 4096', 'setoption name Threads value 4', 'ucinewgame', 'isready', *GO, 'quit'])
