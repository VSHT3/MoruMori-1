#!/usr/bin/env python3
"""Write a tuned last layer into a format-3 network file.

    scripts/bake_head.py IN.nnue OUT.nnue VALUES

VALUES is either the state file of a scripts/spsa.py run or a text file of
`name=value` (or `option.name=value`) entries separated by spaces or lines.
The entries used are the ones the tune build offers for the last layer of a
format-3 network (src/nnue_sparse.rs, `tune`): `l3w_<bucket>_<input>` is
added to that weight and `l3b_<bucket>`, times 256, to that bias. Values are
rounded to whole numbers, as the engine received them during the tune.

The result is checked by the caller: a normal build with OUT.nnue bundled
must give the bench of the tune build with IN.nnue and the same options.
"""

import json
import struct
import sys
from pathlib import Path

L1, L2, BIAS_UNIT = 16, 32, 256


def read_values(path):
    text = Path(path).read_text()
    try:
        state = json.loads(text)
        return {name: p["theta"] for name, p in state["params"].items()}
    except (ValueError, KeyError, TypeError):
        pairs = (item.split("=", 1) for item in text.split() if "=" in item)
        return {name.removeprefix("option."): float(value) for name, value in pairs}


def main():
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    source, target, values_path = sys.argv[1:]
    data = bytearray(Path(source).read_bytes())
    if data[:4] != b"MGNA" or struct.unpack_from("<I", data, 4)[0] != 3:
        sys.exit(f"{source}: not a format-3 network")
    hidden, input_buckets, output_buckets = struct.unpack_from("<3I", data, 8)
    head = L1 * hidden + 4 * L1 + L2 * 2 * L1 + 4 * L2 + 2 * L2 + 4
    body = input_buckets * 768 * hidden + 2 * hidden + output_buckets * head
    if not 20 <= len(data) - body <= 256:
        sys.exit(f"{source}: {len(data)} bytes do not fit {hidden} wide, {input_buckets} and {output_buckets} buckets")
    values = {name.lower(): round(value) for name, value in read_values(values_path).items()}
    changed = 0
    for bucket in range(output_buckets):
        end = len(data) - (output_buckets - 1 - bucket) * head
        weights, bias = end - 4 - 2 * L2, end - 4
        for i in range(L2):
            delta = values.get(f"l3w_{bucket}_{i}", 0)
            new = struct.unpack_from("<h", data, weights + 2 * i)[0] + delta
            if not -32768 <= new <= 32767:
                sys.exit(f"l3w_{bucket}_{i}: {new} does not fit 16 bits")
            struct.pack_into("<h", data, weights + 2 * i, new)
            changed += delta != 0
        delta = values.get(f"l3b_{bucket}", 0)
        struct.pack_into("<i", data, bias, struct.unpack_from("<i", data, bias)[0] + delta * BIAS_UNIT)
        changed += delta != 0
    Path(target).write_bytes(data)
    print(f"wrote {target}: {changed} of {output_buckets * (L2 + 1)} last-layer numbers changed")


if __name__ == "__main__":
    main()
