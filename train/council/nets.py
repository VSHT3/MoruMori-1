"""Several networks of ours, of any shape, answering for the same rows on the processor (nets.c)."""

import ctypes
import hashlib
import os
import platform
import subprocess
import tempfile
from pathlib import Path

import numpy as np

RECORD = 32
SOURCE = Path(__file__).with_name("nets.c")


def library():
    """nets.c compiled for this machine; built once per version of the source."""
    flags = ["-O3", "-march=native", "-ffast-math", "-shared", "-fPIC", "-pthread"]
    name = hashlib.sha256(SOURCE.read_bytes() + " ".join(flags + [platform.node(), platform.machine()]).encode()).hexdigest()[:16]
    folder = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "morumori"
    path = folder / f"nets-{name}.so"
    if not path.exists():
        folder.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=folder) as tmp:
            subprocess.run([os.environ.get("CC", "cc"), *flags, "-o", f"{tmp}/nets.so", str(SOURCE), "-lm"], check=True)
            os.replace(f"{tmp}/nets.so", path)
    lib = ctypes.CDLL(str(path))
    lib.net_load.restype = ctypes.c_void_p
    lib.net_load.argtypes = [ctypes.c_char_p]
    lib.net_free.argtypes = [ctypes.c_void_p]
    lib.net_facts.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    lib.nets_eval.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p, ctypes.c_long, ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
    lib.nets_eval.restype = None
    return lib


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while part := f.read(1 << 22):
            h.update(part)
    return h.hexdigest()


class Nets:
    def __init__(self, paths):
        self.paths = [str(p) for p in paths]
        self.names = [Path(p).stem for p in paths]
        self.sha256 = [sha256(p) for p in paths]
        self.lib = library()
        self.handles = (ctypes.c_void_p * len(paths))()
        for i, p in enumerate(self.paths):
            self.handles[i] = self.lib.net_load(p.encode())
            if not self.handles[i]:
                raise SystemExit(f"{p}: not a whole network of format 3 that nets.c can read")

    def facts(self):
        out = []
        for h in self.handles:
            f = (ctypes.c_int * 8)()
            self.lib.net_facts(h, f)
            out.append(f"{f[0]} wide, {f[1]} king buckets, threats {f[2]}" + (", pawn pairs" if f[3] else ""))
        return out

    def evaluate(self, rows, threads=1, exact=False):
        """[rows, nets] float32, centipawns, seen by the side to move. `exact`: the engine's own integers."""
        rows = np.ascontiguousarray(rows, np.uint8).reshape(-1, RECORD)
        out = np.empty((len(rows), len(self.paths)), np.float32)
        self.lib.nets_eval(self.handles, len(self.paths), rows.ctypes.data, len(rows), out.ctypes.data, threads, int(exact))
        return out
