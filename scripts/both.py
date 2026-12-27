"""One executable with the AVX2 and the AVX-512 build in it (src/both.rs).

The engine is compiled twice as a library, each time with the flags that
scripts/ccrl.py names for that build, and both are linked behind a `main` that
asks the processor. They share the network, so the file is only about 1.5 MB
larger than one build.

    python3 scripts/both.py OUT [--target TRIPLE]
    ... --generate DIR    each run of OUT writes a profile to DIR; run it on a
                          processor of either kind (Intel's SDE emulates them)
    ... --use FILE        built with the merged profile of both
"""
import argparse
import json
import os
import subprocess
from pathlib import Path

import ccrl

WORK = ccrl.ROOT / 'target/both'


def build_script(flags, target):
    """What build.rs answers to these flags: the cfgs, and the variables the source reads."""
    command = ['cargo', 'check', '--release', '--locked', '--message-format=json', '--target-dir', WORK, *target]
    told = subprocess.check_output(command, cwd=ccrl.ROOT, env=os.environ | {'RUSTFLAGS': flags}, text=True)
    answer = [m for m in map(json.loads, told.splitlines()) if m['reason'] == 'build-script-executed'][-1]
    env = dict(answer['env'], OUT_DIR=answer['out_dir'], CARGO_PKG_NAME=ccrl.NAME, CARGO_PKG_VERSION=ccrl.VERSION)
    return [x for cfg in answer['cfgs'] for x in ('--cfg', cfg)], env


def build(out, target=(), profile=()):
    # As `[profile.release]` in Cargo.toml.
    # For Linux at a fixed address, so that the code names its tables by theirs:
    # 0.8% less time a node with AVX-512, 1.2% with AVX2, both with a profile (EXPERIMENTS.md).
    # Windows would need another linker for it and showed no gain; Android, whose
    # file is not made here, refuses such programs.
    place = ['-Crelocation-model=static'] if ccrl.LINUX_TARGET in target else []
    common = ['--edition', '2024', '-Copt-level=3', '-Ccodegen-units=1', '-Cpanic=abort', *place, *target, *profile]
    libraries = []
    for name in ccrl.HALVES:
        flags = ccrl.flags(name)
        cfgs, env = build_script(flags, target)
        # Only the first may refuse a processor (src/cpu.rs).
        cfgs += ['--cfg', 'passenger'] if libraries else []
        file = WORK / f'lib{name}.rlib'
        subprocess.run(['rustc', 'src/main.rs', '--crate-name', name, '--crate-type', 'rlib', '-Clinker-plugin-lto', '-Adead_code',
                        *common, *flags.split(), *cfgs, '-o', file], cwd=ccrl.ROOT, env=os.environ | env, check=True)
        libraries += ['--extern', f'{name}={file}']
    subprocess.run(['rustc', 'src/both.rs', '--crate-name', 'MoruMori_1', '-Clto=fat', '-Cstrip=debuginfo',
                    *common, *ccrl.flags(ccrl.SAFE).split(), *libraries, '-o', out], cwd=ccrl.ROOT, check=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('out', type=Path)
    parser.add_argument('--target')
    parser.add_argument('--generate', type=Path)
    parser.add_argument('--use', type=Path)
    args = parser.parse_args()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    steps = {'generate': args.generate, 'use': args.use}
    build(args.out.resolve(), ['--target', args.target] if args.target else [],
          [f'-Cprofile-{step}={path.resolve()}' for step, path in steps.items() if path])
