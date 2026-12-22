"""train5 against train4 on real files: default identical; --piece-mix: distribution, coverage over passes, resume, held-out set, speed."""
import sys, os, time, importlib.util, numpy as np
from types import SimpleNamespace
H = os.path.expanduser("~/alive/"); C = os.path.expanduser("~/Documents/dev/chess-engine/")
def load(d):
    for k in ("grow", "sparse_rows", "threats"): sys.modules.pop(k, None)
    sys.path.insert(0, H + d); sp = importlib.util.spec_from_file_location(d, H + d + "/train.py"); m = importlib.util.module_from_spec(sp); sp.loader.exec_module(m); sys.path.pop(0); return m
A, B = load("train4"), load("train5"); L = [C + l.strip() for l in open(os.path.expanduser("~/dthr/ft028kb8thr192.list"))]; F = [L[i] for i in (3, 90, 230, 300)]
F = [f for f in F if os.path.getsize(f) < 5e8]; print([os.path.basename(f) for f in F])
base = dict(normalise=0.0, max_score=4000, keep_noisy=False, no_siblings=False, lookahead=0.9, sigmoid_scale=400.0, min_ply=0, trust_results=True, score_input=False, seed=1, piece_mix=None)
for case in ({}, {"trust_results": False}, {"keep_noisy": True, "min_ply": 16}):
    a, b = [M.RecordFile(F[0], SimpleNamespace(**{**base, **case})) for M in (A, B)]
    assert np.array_equal(a.held, b.held) and a.train == b.train and a.start == b.start
    for size in (500000, 77777): assert all(np.array_equal(p[0].prepare(p[1], p[2]), q[0].prepare(q[1], q[2])) for p, q in zip(a.pieces(size), b.pieces(size)))
    print("off: identical to train4", case or "", b.train)
mix = B.parse_piece_mix(sys.argv[1]); print("mix", [round(x, 3) for x in mix])
for case in ({}, {"min_ply": 16, "trust_results": False}):
    f0 = B.RecordFile(F[0], SimpleNamespace(**{**base, **case})); fs = [B.RecordFile(f, SimpleNamespace(**{**base, **case, "piece_mix": mix}), index=i) for i, f in enumerate(F)]
    assert np.array_equal(f0.held, fs[0].held) and f0.train == fs[0].train; have = sum(f.have for f in fs); assert have.sum() == sum(f.train for f in fs)
    ch = B.piece_chances(have, mix); share = (have * ch).sum() / have.sum(); E = 2 / share
    for f in fs: f.keep_pieces(ch, E)
    allr = np.concatenate([f.prepare(a, b) for f in fs[:1] for _, a, b in f.pieces(400000)]); alt = np.concatenate([f.prepare(a, b) for f in fs[:1] for _, a, b in f.pieces(123457)]); assert np.array_equal(allr, alt)
    got = np.zeros(33)
    for f in fs:
        for _, a, b in f.pieces(500000): got += np.bincount(B.piece_counts(f.prepare(a, b, 1)), minlength=33)
    w = np.r_[0, 0, mix] * (have > 0); w = w / w.sum(); z = (got / got.sum() - w) / np.sqrt(np.maximum(w, 1e-9) / got.sum())
    print(case, f"share kept {share:.4f}, expected {have.dot(ch):.0f}, got {got.sum():.0f}; largest gap to target {100 * np.abs(got / got.sum() - w).max():.3f} points, worst z {np.abs(z).max():.1f}")
    f = fs[0]; n = 400000; f.limit_save = f.limit; looks = np.zeros(n)
    d = B.read_records(f.path, f.start, f.start + n); T = int(np.ceil(E))
    for t in range(T): looks += f.drawn(d, f.start, t)
    pc = B.piece_counts(d); print(f"  {T} passes: looks at a record by pieces, min/mean/max:", {c: (int(looks[pc == c].min()), round(looks[pc == c].mean(), 2), int(looks[pc == c].max())) for c in (4, 8, 12, 18, 22, 26, 30, 32) if (pc == c).any()})
ps = [p for f in fs for p in f.pieces(500000)]; f.limit = f.limit_save
for nm, M, q in (("train4", A, [p for x in [A.RecordFile(x, SimpleNamespace(**base)) for x in F] for p in x.pieces(500000)]), ("train5 off", B, [p for x in [B.RecordFile(x, SimpleNamespace(**base)) for x in F] for p in x.pieces(500000)]), ("train5 mix", B, ps)):
    for rep in range(2):
        t = time.time(); r = k = 0
        for x, a, b in q: k += len(x.prepare(a, b)); r += b - a
        t = time.time() - t
    print(f"{nm}: one thread reads {r / t / 1e6:.1f}M records/s, delivers {k / t / 1e6:.1f}M/s")
