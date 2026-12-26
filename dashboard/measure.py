"""One manual release benchmark. The website never starts or samples an engine."""
import ctypes
import hashlib
import json
import os
import platform
import re
import resource
import struct
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
NET = ROOT / 'nets/MoruMori-1.nnue'
# Second layer of a format 3 network (L2 in src/nnue_sparse.rs) and threat features per view (src/threats.rs).
L2 = 32
THREATS = 59808
# Pawn-pair features per view by the rank distance R that they reach (src/pawn_pairs.rs).
PAWN_PAIRS = {1: 608, 2: 960, 3: 1224, 4: 1400, 5: 1488}


def network():
    if not NET.exists():
        return None
    raw = NET.read_bytes()
    magic, version, hidden, inputs, outputs = struct.unpack_from('<4s4I', raw)
    if magic != b'MGNA' or version not in (2, 3):
        raise ValueError('Unknown network format')
    features, networks = 0, 1
    if version == 2:
        # 16-bit input weights and biases, one 16-bit output layer per bucket, 32-bit output biases.
        weights = (768 * inputs + 1) * hidden + 2 * hidden * outputs
        size = 64 + weights * 2 + outputs * 4
        parameters, layers = weights + outputs, []
    else:
        # docs/netformat.md: 8-bit input weights, 16-bit biases, then per bucket
        # HIDDEN -> L1 -> L2 -> 1 (8-bit weights, 32-bit biases, 16-bit last layer),
        # then the 8-bit threat rows if header word 13 says so, word 14 wide, and
        # as wide the pawn-pair rows if its bit 8 is set (bits 9-11: R, 0 for 5).
        # Bits 16-30: men from which another network of the same shape, behind
        # this one, takes over; five for each. Or bit 12: 64 bytes behind each
        # header say who answers, the second of them how many networks there are.
        # Bit 13: rows that no board can ask are not in the file, and bytes 44 to
        # 47 of those 64 say how long each network is.
        L1, outputs = outputs >> 16 or 16, outputs & 0xffff
        threats, width = struct.unpack_from('<2I', raw, 56)
        table = 64 if threats >> 12 & 1 else 0
        networks = raw[65] if table else 1 + sum(threats >> bit & 31 > 0 for bit in (16, 21, 26))
        lean = threats >> 13 & 1
        threats &= 0xfff
        features = THREATS if threats else 0
        if threats >> 8 & 1:
            features += PAWN_PAIRS[threats >> 9 & 7 or 5]
        rows = features * (width or hidden)
        head = L1 * hidden + L1 + L2 * 2 * L1 + L2 + L2 + 1
        head_bytes = L1 * hidden + 4 * L1 + L2 * 2 * L1 + 4 * L2 + 2 * L2 + 4
        size = 64 + table + 768 * inputs * hidden + 2 * hidden + outputs * head_bytes + rows
        parameters, layers = 768 * inputs * hidden + hidden + outputs * head + rows, [L1, L2]
    whole, missing = size * networks, 0
    if version == 3 and lean:
        whole = 0
        for _ in range(networks):
            whole += struct.unpack_from('<I', raw, whole + 108)[0]
        missing = size * networks - whole  # weights of one byte each
    if len(raw) != whole:
        raise ValueError('Network size does not match its header')
    return dict(format=version, hidden=hidden, inputs=inputs * 768 + features, outputs=outputs, layers=layers,
                networks=networks, parameters=parameters * networks - missing, bytes=len(raw), sha=hashlib.sha256(raw).hexdigest()[:12])


def energy_reader():
    if sys.platform != 'darwin':
        return None
    # Darwin sys/resource.h, rusage_info_v6: 16-byte UUID then uint64 fields.
    # ri_energy_nj is the process energy estimate, not wall power or GPU power.
    info = (ctypes.c_uint64 * 64)()
    read = ctypes.CDLL(None).proc_pid_rusage

    def sample(pid):
        if read(pid, 6, ctypes.byref(info)) == 0:
            return info[42] / 1e9
    return sample


def main():
    os.chdir(ROOT)
    net = network()
    if not net:
        raise SystemExit('No team network installed.')
    executable = 'target/release/MoruMori-1'
    environment = dict(os.environ, MORUMORI_NET=str(NET))
    cpu = platform.processor() or platform.machine()
    if sys.platform == 'darwin':
        cpu = subprocess.check_output(['sysctl', '-n', 'machdep.cpu.brand_string'], text=True).strip()
    elif sys.platform == 'linux':
        for line in Path('/proc/cpuinfo').read_text().splitlines():
            if line.startswith('model name'):
                cpu = line.partition(':')[2].strip()
                break
    sample = energy_reader()
    joules = sample_time = None
    positions = 0
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    start = time.perf_counter()
    with subprocess.Popen([executable, 'bench', '13'], stdout=subprocess.PIPE,
                          text=True, env=environment) as process:
        for line in process.stdout:
            if ' cp ' in line:
                positions += 1
                if sample:
                    energy = sample(process.pid)
                    if energy:
                        joules = energy
                        sample_time = time.perf_counter() - start
        if process.wait():
            raise SystemExit('Engine benchmark failed.')
    elapsed = time.perf_counter() - start
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    nodes, nps = map(int, re.fullmatch(r'(\d+) nodes (\d+) nps', line.strip()).groups())
    result = dict(cpu=cpu, cores=os.cpu_count(), date=datetime.now(timezone.utc).isoformat(),
                  sha=net['sha'], depth=13, threads=1, positions=positions, nodes=nodes, nps=nps,
                  elapsed=round(elapsed, 3), cpu_seconds=round(after.ru_utime + after.ru_stime
                  - before.ru_utime - before.ru_stime, 3), watts=round(joules/sample_time, 2)
                  if sample_time else None, sample_seconds=round(sample_time, 3) if sample_time else None)
    path = ROOT / 'data/benchmark.json'
    path.parent.mkdir(exist_ok=True)
    temp = path.with_suffix('.tmp')
    temp.write_text(json.dumps(result, indent=2) + '\n')
    temp.replace(path)
    print(json.dumps(result, indent=2))


if __name__ == '__main__':
    main()
