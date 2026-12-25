"""Target files: beside NAME.bin a NAME.bin.mean with one number a record, what the mean of several finished nets of ours says of the position.

Written by relabel.py, read by train.py --target-files. Layout: a header of 4096 bytes (MAGIC, then JSON padded with spaces: the nets with their
sha256, the factors, the source's name and size in bytes), then one little-endian int16 a record in the source's order: the evaluation for the side
to move in the units of the data's scores (what --teacher gives after its scale is fitted), times UNIT; EMPTY for positions that were not
evaluated (a capture pending)."""
import json
import os

import numpy as np

MAGIC, HEADER, UNIT, EMPTY = b"MMEAN001", 4096, 8, -32768


def write_header(f, info):
    text = json.dumps(info).encode()
    assert len(MAGIC) + len(text) <= HEADER, "the header is too long"
    f.write(MAGIC + text.ljust(HEADER - len(MAGIC)))


def read_header(path):
    with open(path, "rb") as f:
        head = f.read(HEADER)
    assert len(head) == HEADER and head[:8] == MAGIC, f"{path} is not a target file"
    return json.loads(head[8:])


class MeanFile:
    def __init__(self, source, suffix, target_id=None):
        path = source + suffix
        info, size = read_header(path), os.path.getsize(source)
        assert info["size"] == size, f"{path} was made when {source} had {info['size']:,} bytes, now it has {size:,}"
        assert os.path.getsize(path) == HEADER + size // 32 * 2, f"{path} is not complete"
        assert target_id in (None, info["id"]), f"{path} comes from other nets or scales than the other target files"
        self.path, self.fd = path, os.open(path, os.O_RDONLY)

    def read(self, first, last):
        v = np.frombuffer(os.pread(self.fd, (last - first) * 2, HEADER + first * 2), dtype="<i2")
        assert len(v) == last - first, f"{self.path} ends early"
        return v
