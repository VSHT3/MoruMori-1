#!/usr/bin/env python3
"""Reads Rust's description of the PSP and writes one whose `std` compiles.

Rust's standard library has no part for this system, but one for a machine
without files, clock and threads that asks for nothing the program does not
bring along (`zkvm`). With that name the rest of the library builds as it is.
"""
import json
import sys

target = json.load(sys.stdin)
target.update({"os": "zkvm", "singlethread": True})
target.pop("metadata", None)
json.dump(target, sys.stdout, indent=1)
