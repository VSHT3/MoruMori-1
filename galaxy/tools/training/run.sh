#!/usr/bin/env bash
# The training run behind the page's scene Training: a small network (256 stars
# a side, no king buckets, no threats) on our own self-play, with a snapshot of
# the network at about 150 moments. Needs CUDA; takes a few minutes.
#
#   PY=.venv/bin/python tools/training/run.sh OUT record.bin ...
#
# Writes OUT/run.log and to OUT/raw the networks, snapshots.jsonl and data.json.
# The trainer is a copy of train/ with snapshots.patch; the original stays as it is.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
source=${TRAIN:-$here/../../../train}
out=$1
shift
mkdir -p "$out"
[[ ! -e $out/raw ]] || { echo "$out/raw is there already" >&2; exit 2; }
rm -rf "$out/train"
cp -r "$source" "$out/train"
patch -s "$out/train/train.py" "$here/snapshots.patch"

export OMP_NUM_THREADS=2
nice -n 15 "${PY:-python3}" "$out/train/train.py" --data "$@" --out "$out/final.nnue" \
  --arch sparse --hidden 256 --no-siblings --epochs 1 --warmup 0.02 --qat 0.1 \
  --batch "${BATCH:-16384}" --chunk 8000000 --held-out 20000 --pin-data none --engine none --checkpoint-minutes 0 \
  --snapshots "$out/raw" 2>&1 | tee "$out/run.log"

# How many games the records come from: a new one starts where the ply falls.
nice -n 15 "${PY:-python3}" - "$@" > "$out/raw/data.json" <<'END'
import json, sys
import numpy as np
games = 0
for path in sys.argv[1:]:
    records = np.memmap(path, dtype=np.uint8, mode="r").reshape(-1, 32)
    records = records[(records[:, 27] & 8) == 0, 30:32]  # without the positions beside the games
    ply = records.copy().view("<u2")[:, 0]
    games += int((ply[1:] <= ply[:-1]).sum()) + (len(ply) > 0)
print(json.dumps({"games": games}))
END
